use crate::*;
use std::cell::{Cell, RefCell};
use std::ffi::{CStr, CString};
use std::rc::Rc;

/// A synchronous visit either builds an independent field table or applies
/// checked, owned edits. Neither case retains the caller's JSON pointers.
enum VisitMode {
    Collect(RefCell<json::Owned>),
    Apply(Vec<FieldChange>),
}

impl Default for VisitMode {
    fn default() -> Self {
        Self::Collect(RefCell::new(json::Owned::empty_object()))
    }
}

impl VisitMode {
    fn from_fields(fields: PlanRef<'_>, changes: PlanRef<'_>) -> Option<Self> {
        if fields.kind() != OBJECT {
            return None;
        }
        if changes.is_null() {
            return Some(Self::Collect(RefCell::new(fields.duplicate()?)));
        }
        Some(Self::Apply(property_changes(fields, changes)?))
    }

    fn collecting(&self) -> bool {
        matches!(self, Self::Collect(_))
    }

    fn no_fields(&self) -> bool {
        matches!(self, Self::Collect(table) if table.borrow().view().count() == 0)
    }

    fn clear_fields(&self) {
        if let Self::Collect(fields) = self {
            fields.replace(json::Owned::empty_object());
        }
    }

    fn into_table(self) -> Option<json::Owned> {
        match self {
            Self::Collect(table) => Some(table.into_inner()),
            Self::Apply(_) => None,
        }
    }

    fn layer(&self) -> Option<&CStr> {
        let Self::Apply(changes) = self else {
            return None;
        };
        changes
            .iter()
            .find(|change| change.key.as_c_str() == c"$layer")
            .map(|change| change.value.view().as_text())
    }

    fn needs_inspector(&self) -> bool {
        match self {
            Self::Collect(_) => true,
            Self::Apply(edits) => edits
                .iter()
                .any(|change| change.key.as_c_str() != c"$layer"),
        }
    }
}

#[derive(Default)]
struct Visit {
    mode: VisitMode,
    materials: Option<MaterialLists>,
    picker: RefCell<Option<InspectorChoices>>,
    surface_picker: RefCell<Option<InspectorChoices>>,
    first: Cell<bool>,
    visited: Cell<bool>,
    applied: Cell<bool>,
    failed: Cell<bool>,
}

thread_local! {
    static ACTIVE: RefCell<Option<Rc<Visit>>> = const { RefCell::new(None) };
}

fn current_visit() -> Option<Rc<Visit>> {
    ACTIVE.with_borrow(Clone::clone)
}

struct Registration;
impl Registration {
    fn enter(pass: &Rc<Visit>) -> Option<Self> {
        ACTIVE.with_borrow_mut(|slot| {
            if slot.is_some() {
                return None;
            }
            *slot = Some(Rc::clone(pass));
            Some(Self)
        })
    }
}

impl Drop for Registration {
    fn drop(&mut self) {
        ACTIVE.take();
    }
}

#[no_mangle]
pub extern "C" fn visiting_specs() -> bool {
    ACTIVE.with_borrow(Option::is_some)
}

/// A multiple selection shares one Rust-owned choice list. The list
/// expires with the visit and never borrows the original catalog.
pub(crate) fn finish_picker(
    library: PlanRef<'_>,
    catalog: PlanRef<'_>,
    drawing: PlanRef<'_>,
) -> InspectorChoices {
    let prepare = || InspectorChoices::new(material_choices(library, catalog, drawing));
    if let Some(pass) = current_visit() {
        return pass.picker.borrow_mut().get_or_insert_with(prepare).clone();
    }
    prepare()
}

type MaterialKey = (Option<CString>, Option<CString>);

#[derive(Default)]
struct MaterialLists(RefCell<std::collections::HashMap<MaterialKey, json::Owned>>);

impl MaterialLists {
    fn choices(&self, key: MaterialKey, build: impl FnOnce() -> json::Owned) -> *mut Json {
        if let Some(list) = self.0.borrow_mut().get_mut(&key) {
            return list.as_mut_ptr();
        }
        // Do not hold a borrow through list construction. If a nested
        // request won the race for this key, keep the list it handed out.
        let list = build();
        self.0.borrow_mut().entry(key).or_insert(list).as_mut_ptr()
    }

    fn owns(&self, row: *mut Json) -> bool {
        self.0
            .borrow()
            .values()
            .any(|list| list.view().as_ptr() == row)
    }
}

/// # Safety
/// The label and value are null or terminated. A selection visit lends
/// its list until the end of the visit. In all cases, pair this operation
/// with release_finish_choices while still in the same inspector.
#[no_mangle]
pub unsafe extern "C" fn finish_choices(label: *mut i8, value: *mut i8) -> *mut Json {
    if !editor_available() {
        return null_mut();
    }
    // SAFETY: the legacy strings and editor-owned catalog are stable
    // through this synchronous read. All values copied into rows are owned.
    let (label, value) = unsafe {
        (
            (!label.is_null()).then(|| CStr::from_ptr(label)),
            (!value.is_null()).then(|| CStr::from_ptr(value)),
        )
    };
    let prepare = || {
        let mut list = unsafe {
            material_choices(
                PlanRef::from_raw(scene_library().data),
                PlanRef::from_raw(app().catalog.get()),
                PlanRef::from_raw(plan()),
            )
        };
        if let Some(label) = label {
            let mut rows = list.edit();
            let mut row = rows.append_object();
            row.set_text(c"label", label);
            row.set_optional_text(c"id", value);
        }
        list
    };
    if let Some(pass) = current_visit() {
        if let Some(cache) = &pass.materials {
            return cache.choices(
                (label.map(CStr::to_owned), value.map(CStr::to_owned)),
                prepare,
            );
        }
    }
    prepare().into_raw()
}

/// # Safety
/// Release only the result from a matching finish_choices call, before the
/// owning inspector returns. Do not use the list afterwards.
#[no_mangle]
pub unsafe extern "C" fn release_finish_choices(list: *mut Json) {
    if current_visit().is_some_and(|pass| {
        pass.materials
            .as_ref()
            .is_some_and(|cache| cache.owns(list))
    }) {
        return;
    }
    // SAFETY: a list outside the active cache is exclusively caller-owned.
    unsafe { drop(list) };
}

pub(crate) fn finish_slot(kind: i32, path: &CStr) -> Option<&CStr> {
    if kind != CHOICE {
        return None;
    }
    CStr::from_bytes_with_nul(path.to_bytes_with_nul().strip_prefix(b"_finish.")?).ok()
}

pub(crate) fn surface_choices(
    library: PlanRef<'_>,
    catalog: PlanRef<'_>,
    drawing: PlanRef<'_>,
) -> InspectorChoices {
    let prepare = || {
        let mut items = material_choices(library, catalog, drawing);
        items
            .edit()
            .append_owned(named_choice(c"", c"Use default material"));
        InspectorChoices::new(items)
    };
    if let Some(pass) = current_visit() {
        return pass
            .surface_picker
            .borrow_mut()
            .get_or_insert_with(prepare)
            .clone();
    }
    prepare()
}

/// Take the original selections and a document identity into the dialog.
/// No finish or owner address is followed after the nested message loop.
struct SurfaceEdit {
    before: json::Owned,
    id: CString,
    document: DrawingMark,
    view: ViewMark,
    row: Option<DrawingRow>,
    materials: u64,
}

impl SurfaceEdit {
    fn prepare(
        lookup: SurfaceLookup<'_>,
        owner: PlanRef<'_>,
        slots: &[CString],
        mut draft: PlanEdit<'_>,
    ) -> Option<Self> {
        let document = DrawingMark::capture()?;
        if !document.matches(lookup.plan) {
            return None;
        }
        let row = entity_location(lookup.plan, owner).and_then(|(group, _)| {
            DrawingRow::capture(lookup.plan, group, owner.as_ptr().cast_mut())
        });
        let mut before = json::Owned::empty_object();
        for slot in slots {
            before
                .edit()
                .set_text(slot, lookup.override_for(owner, slot));
        }
        draft.replace(c"_finish", before.view().duplicate()?);
        Some(Self {
            before,
            id: owner.id().to_owned(),
            document,
            view: ViewMark::capture(),
            row,
            materials: lookup.plan.field(c"materials").stamp(0),
        })
    }

    fn changes(&self, draft: PlanRef<'_>) -> Vec<(CString, CString)> {
        let clear = draft.flag(c"_clear");
        let finish = draft.field(c"_finish");
        self.before
            .view()
            .children()
            .filter_map(|prior| {
                let slot = prior.key()?;
                let selected = finish.field(slot);
                if selected.is_null() {
                    return None;
                }
                let name = if clear { c"" } else { selected.as_text() };
                (prior.as_text() != name).then(|| (slot.to_owned(), name.to_owned()))
            })
            .collect()
    }

    /// # Safety
    /// The draft is independent of the editor. Any failed install uses
    /// the normal undo path after releasing all borrows of the drawing.
    unsafe fn finish(self, accepted: bool, mut draft: PlanEdit<'_>) -> bool {
        let changes = self.changes(draft.view());
        draft.unset(c"_finish");
        draft.unset(c"_clear");
        if !accepted || !self.view.current() || !self.document.current() {
            return false;
        }
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        if self.row.is_some_and(|row| row.locate(drawing).is_none())
            || drawing.field(c"materials").stamp(0) != self.materials
        {
            return false;
        }
        if changes.is_empty() {
            return true;
        }
        let library = unsafe { PlanRef::from_raw(scene_library().data) };
        let catalog = unsafe { PlanRef::from_raw(app().catalog.get()) };
        let ok = {
            let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
            changes.iter().all(|(slot, name)| {
                apply_surface_choice(drawing.reborrow(), library, catalog, &self.id, slot, name)
            })
        };
        if !ok {
            unsafe {
                changed(false);
            }
        }
        ok
    }
}

/// # Safety
/// The editor lends the current document and catalog. The caller owns
/// the independent draft throughout the synchronous inspector.
pub(crate) unsafe fn edit_surface_fields(
    fields: &mut InspectorFields,
    title: &[u16],
    draft: &mut json::Owned,
    owner: PlanRef<'_>,
) -> bool {
    let lookup = unsafe { SurfaceLookup::active(plan()) };
    let choices = surface_choices(
        lookup.library,
        unsafe { PlanRef::from_raw(app().catalog.get()) },
        lookup.plan,
    );
    let slots = fields.surface_slots(&choices);
    let Some(edit) = SurfaceEdit::prepare(lookup, owner, &slots, draft.edit()) else {
        return false;
    };
    let ok = unsafe { fields.edit(title, draft) };
    unsafe { edit.finish(ok, draft.edit()) }
}

/// # Safety
/// The caller lends a complete descriptor and its terminated labels.
/// Its detached target must remain writable through the modal call. The
/// surface owner is read only before the inspector opens.
#[no_mangle]
pub unsafe extern "C" fn inspect_finishes(ui: *mut Inspector, owner: *mut Json) -> bool {
    if !editor_available() || ui.is_null() {
        return false;
    }
    let mut dialog = unsafe { ui.read() };
    // SAFETY: copy the table before adding choices. The caller's
    // descriptors must never point into this dialog.
    let Some(rows) = (unsafe { inspector_rows(&dialog) }) else {
        return false;
    };
    let mut fields = rows.to_vec();
    let lookup = unsafe { SurfaceLookup::active(plan()) };
    let choices = surface_choices(
        lookup.library,
        unsafe { PlanRef::from_raw(app().catalog.get()) },
        lookup.plan,
    );
    let mut slots = Vec::new();
    for field in &mut fields {
        let key = unsafe { CStr::from_ptr(field.path) };
        if let Some(slot) = finish_slot(field.type_, key) {
            field.items = choices.root();
            slots.push(slot.to_owned());
        }
    }
    let draft = dialog.target;
    let Some(edit) = SurfaceEdit::prepare(
        lookup,
        unsafe { PlanRef::from_raw(owner) },
        &slots,
        unsafe { PlanEdit::from_raw(draft) },
    ) else {
        return false;
    };
    dialog.fields = fields.as_mut_ptr();
    let ok = unsafe { inspect_settings(&mut dialog) };
    unsafe { edit.finish(ok, PlanEdit::from_raw(draft)) }
}

#[test]
fn surface_choices_compare_only_slots_from_the_active_form() {
    with_test_editor(|| {
        let plan =
            json::Owned::from_bytes(br#"{"walls":[{"id":"w"}],"materials":{"w:posts":"oak"}}"#)
                .unwrap();
        let editor = app();
        let _doc = TemporaryCell::new(
            &editor.doc,
            Document {
                plan: plan.view().as_ptr().cast_mut(),
                ..app().doc.get()
            },
        );
        let owner = plan.view().field(c"walls").at(0);
        let book = SurfaceLookup {
            plan: plan.view(),
            library: PlanRef::empty(),
            loaded: PlanRef::empty(),
        };
        let mut draft = json::Owned::empty_object();
        let edit = SurfaceEdit::prepare(
            book,
            owner,
            &[c"posts".to_owned(), c"beam".to_owned()],
            draft.edit(),
        )
        .unwrap();
        assert!(edit.changes(draft.view()).is_empty());
        draft.edit().field(c"_finish").set_text(c"beam", c"pine");
        draft.edit().field(c"_finish").set_text(c"other", c"ash");
        assert_eq!(
            edit.changes(draft.view()),
            [(c"beam".to_owned(), c"pine".to_owned())]
        );
        draft.edit().set_flag(c"_clear", true);
        assert_eq!(
            edit.changes(draft.view()),
            [(c"posts".to_owned(), c"".to_owned())]
        );
    });
}

#[no_mangle]
pub extern "C" fn spec_result(ok: bool) -> bool {
    let Some(pass) = current_visit() else {
        return false;
    };
    pass.applied.set(true);
    if !ok {
        pass.failed.set(true);
    }
    true
}

/// A row is borrowed only while comparing a single inspector. No label,
/// option list or path from the descriptor survives an edit to the target.
struct SharedField<'a> {
    page: &'a [u16],
    path: &'a CStr,
    label: Option<&'a [u16]>,
    kind: i32,
    initial: f64,
    min: f64,
    max: f64,
    options: Option<&'a CStr>,
    choices: Choices<'a>,
}

fn store_label(mut row: PlanEdit<'_>, key: &CStr, text: &[u16]) {
    let value = String::from_utf16_lossy(wide_content(text));
    // The native property format allows 1023 UTF-8 bytes plus a terminator.
    if value.len() < 1024 {
        if let Ok(value) = CString::new(value) {
            row.set_text(key, &value);
        }
    }
}

impl<'a> SharedField<'a> {
    /// # Safety
    /// Non-null descriptor sources must be readable and unchanged for 'a.
    /// Text must be terminated, and items must be a live JSON tree.
    unsafe fn read(f: &'a Setting) -> Option<Self> {
        if f.page.is_null() || f.path.is_null() {
            return None;
        }
        // SAFETY: only borrow the native descriptor's sources for this row.
        unsafe {
            Some(Self {
                page: wide_units(f.page),
                path: CStr::from_ptr(f.path),
                label: (!f.label.is_null()).then(|| wide_units(f.label)),
                kind: f.type_,
                initial: f.initial,
                min: f.min,
                max: f.max,
                options: (!f.options.is_null()).then(|| CStr::from_ptr(f.options)),
                choices: Choices::for_setting(f),
            })
        }
    }

    fn shareable(&self) -> bool {
        !matches!(self.kind, READ_FIELD | ACTION_FIELD)
            && ![
                c"_editBody",
                c"wire",
                c"saveDefault",
                c"_roomMoldings",
                c"_roomCovers",
            ]
            .contains(&self.path)
    }

    fn matches(&self, row: PlanRef<'_>) -> bool {
        if row.key() != Some(self.path) || row.num(c"type") as i32 != self.kind {
            return false;
        }
        let mut label = [0; 256];
        write_wide(&mut label, row.text(c"label"));
        self.label.unwrap_or_default() == wide_content(&label)
    }

    fn effective(&self, target: PlanRef<'_>, defaults: PlanRef<'_>) -> json::Owned {
        for source in [target, defaults] {
            if let Some(value) = source.property(self.path).duplicate() {
                return value;
            }
        }
        match self.kind {
            LABEL | HEX_COLOR => json::Owned::text(self.options.unwrap_or(c"")),
            CHOICE => {
                if let (Choices::Items(_), Some(value)) = (&self.choices, self.options) {
                    return json::Owned::text(value);
                }
                let mut key = [0; 512];
                self.choices
                    .write(self.initial as i32, &mut key, &mut [0; 256]);
                json::Owned::text(fixed_cstr(&key))
            }
            CHECK_BOX => json::Owned::boolean(self.initial != 0.),
            _ => json::Owned::number(self.initial),
        }
    }

    fn list(&self) -> json::Owned {
        let mut items = json::Owned::empty_array();
        let mut key = [0; 512];
        let mut label = [0; 256];
        let mut list = items.edit();
        for i in 0..4096 {
            if !self.choices.write(i, &mut key, &mut label) {
                break;
            }
            let mut item = list.append_object();
            item.set_text(c"id", fixed_cstr(&key));
            store_label(item, c"label", &label);
        }
        items
    }

    fn collect(&self, fields: &mut PlanEdit<'_>, target: PlanRef<'_>, defaults: PlanRef<'_>) {
        if !self.shareable() || fields.view().has(self.path) {
            return;
        }
        let mut row = fields.ensure_object(self.path);
        store_label(row.reborrow(), c"page", self.page);
        if let Some(label) = self.label {
            store_label(row.reborrow(), c"label", label);
        }
        row.set_number(c"type", f64::from(self.kind));
        row.set_number(c"initial", self.initial);
        row.set_number(c"min", self.min);
        row.set_number(c"max", self.max);
        row.replace(c"value", self.effective(target, defaults));
        if self.kind == CHOICE {
            row.replace(c"items", self.list());
        }
    }

    fn intersect(&self, mut row: PlanEdit<'_>, target: PlanRef<'_>, defaults: PlanRef<'_>) -> bool {
        if !row.view().flag(c"mixed") {
            let value = self.effective(target, defaults);
            let a = row.view().field(c"value");
            let b = value.view();
            if a.is_null()
                || a.kind() != b.kind()
                || a.as_text() != b.as_text()
                || (a.scalar_number() - b.scalar_number()).abs() > 1e-8
            {
                row.set_flag(c"mixed", true);
            }
        }
        if self.min < self.max {
            let lo = row.view().num(c"min");
            let hi = row.view().num(c"max");
            if lo < hi && (self.min >= hi || self.max <= lo) {
                return false;
            }
            row.set_number(c"min", if lo < hi { lo.max(self.min) } else { self.min });
            row.set_number(c"max", if lo < hi { hi.min(self.max) } else { self.max });
        }
        if self.kind != CHOICE {
            return true;
        }
        let items = row.field(c"items");
        match &self.choices {
            Choices::Items(other) => intersect_choices(items, *other),
            _ => intersect_choices(items, self.list().view()),
        }
    }
}

fn common_fields(
    first: bool,
    mut fields: PlanEdit<'_>,
    rows: &[SharedField<'_>],
    target: PlanRef<'_>,
    defaults: PlanRef<'_>,
) {
    if first {
        for row in rows {
            row.collect(&mut fields, target, defaults);
        }
        return;
    }
    for i in (0..fields.view().count()).rev() {
        let item = fields.at(i);
        let field = rows.iter().find(|row| row.matches(item.view()));
        if !field.is_some_and(|row| row.intersect(item, target, defaults)) {
            fields.remove(i);
        }
    }
}

fn choice_key(item: PlanRef<'_>) -> &std::ffi::CStr {
    if item.kind() == STRING {
        item.as_text()
    } else {
        item.id()
    }
}

fn intersect_choices(mut items: PlanEdit<'_>, other: PlanRef<'_>) -> bool {
    let n = other.count().min(4096);
    if n <= 0 {
        return false;
    }
    let list = items.view();
    let prefix = list
        .children()
        .zip(other.children().take(n as usize))
        .take_while(|(left, right)| left.id() == choice_key(*right))
        .count();
    if prefix < list.count() as usize {
        let mut keys: Vec<_> = other.children().take(n as usize).map(choice_key).collect();
        keys.sort_unstable();
        let keep: Vec<_> = list
            .children()
            .enumerate()
            .map(|(i, o)| i < prefix || keys.binary_search(&o.id()).is_ok())
            .collect();
        items.retain_slots(&keep);
    }
    items.view().count() > 0
}

struct FieldChange {
    key: CString,
    label: [u16; 256],
    kind: i32,
    value: json::Owned,
}

impl FieldChange {
    fn read(fields: PlanRef<'_>, change: PlanRef<'_>) -> Option<Self> {
        let key = change.key()?;
        let field = fields.field(key);
        if !legal(field, change) {
            return None;
        }
        let mut label = [0; 256];
        write_wide(&mut label, field.text(c"label"));
        Some(Self {
            key: key.to_owned(),
            label,
            kind: field.num(c"type") as i32,
            value: change.duplicate()?,
        })
    }

    fn matches(&self, rows: &[SharedField<'_>]) -> bool {
        rows.iter().any(|row| {
            row.path == self.key.as_c_str()
                && row.kind == self.kind
                && row.label.unwrap_or_default() == wide_content(&self.label)
        })
    }
}

fn property_changes(fields: PlanRef<'_>, changes: PlanRef<'_>) -> Option<Vec<FieldChange>> {
    if fields.kind() != OBJECT || changes.kind() != OBJECT {
        return None;
    }
    changes
        .children()
        .map(|change| FieldChange::read(fields, change))
        .collect()
}

fn apply_fields(changes: &[FieldChange], mut target: PlanEdit<'_>) -> bool {
    changes
        .iter()
        .filter(|change| change.key.as_c_str() != c"$layer")
        .all(|change| target.replace_property(&change.key, change.value.view().duplicate()))
}

/// # Safety
/// The supplied table and descriptor sources must be readable until the
/// call returns. The inspector must own an exclusive, writable target.
pub(crate) unsafe fn visit_settings(ui: &Inspector, fields: &[Setting]) -> bool {
    let Some(pass) = current_visit() else {
        return false;
    };
    if pass.failed.get() || pass.visited.replace(true) {
        return false;
    }
    // SAFETY: the inspector lends these descriptor sources for this pass.
    let Some(rows) = fields
        .iter()
        .map(|row| unsafe { SharedField::read(row) })
        .collect::<Option<Vec<_>>>()
    else {
        pass.failed.set(true);
        return false;
    };
    match &pass.mode {
        VisitMode::Collect(fields) => {
            // Never enter an inspector while its output table is borrowed.
            let Ok(mut table) = fields.try_borrow_mut() else {
                pass.failed.set(true);
                return false;
            };
            // SAFETY: the descriptor sources are unchanged until we return.
            // common_fields copies values and cannot send window messages.
            unsafe {
                common_fields(
                    pass.first.get(),
                    table.edit(),
                    &rows,
                    PlanRef::from_raw(ui.target),
                    PlanRef::from_raw(ui.defaults),
                );
            }
            false
        }
        VisitMode::Apply(changes) => {
            // Resolve all names before changing any value in the target.
            let valid = changes
                .iter()
                .all(|change| change.key.as_c_str() == c"$layer" || change.matches(&rows));
            std::mem::drop(rows);
            // SAFETY: the caller owns the target. No choices, defaults or
            // descriptor labels are needed while it is being written.
            let ok = valid && apply_fields(changes, unsafe { PlanEdit::from_raw(ui.target) });
            if !ok {
                pass.failed.set(true);
            }
            ok
        }
    }
}

/// # Safety
/// Supply the same readable table and writable draft as inspect_settings.
#[no_mangle]
pub unsafe extern "C" fn visit_fields(ui: *mut Inspector) -> bool {
    if !visiting_specs() || ui.is_null() {
        return false;
    }
    // SAFETY: the native caller lends the descriptor and its fields for
    // this synchronous visit. Read the descriptor before editing its draft.
    let ui = unsafe { ui.read() };
    let Some(fields) = (unsafe { inspector_rows(&ui) }) else {
        return false;
    };
    unsafe { visit_settings(&ui, fields) }
}

#[derive(Clone, Copy)]
pub(crate) enum PropertySource<'a> {
    Defaults(&'a CStr),
    Placement(i32),
}

impl PropertySource<'_> {
    /// # Safety
    /// The editor thread must have an initialized drawing and tool state.
    /// The source key must remain valid for the entire synchronous command.
    unsafe fn run(self, mode: VisitMode) -> Option<VisitMode> {
        if !editor_available() || visiting_specs() {
            return None;
        }
        let pass = Rc::new(Visit {
            mode,
            first: Cell::new(true),
            ..Default::default()
        });
        let registration = Registration::enter(&pass)?;
        let _busy = EditorGuard::enter();
        // SAFETY: registration routes the inspector into our local pass.
        // No draft or table is borrowed while dispatching the command.
        unsafe {
            match self {
                Self::Defaults(key) => default_editor(key.as_ptr().cast_mut()),
                Self::Placement(cmd) => match cmd {
                    NEW_WALL_OPTIONS => {
                        wall_command(cmd);
                    }
                    NEW_OPENING_OPTIONS => {
                        opening_command(cmd);
                    }
                    NEW_BEAM_OPTIONS => {
                        structure_command(cmd);
                    }
                    NEW_DECK_OPTIONS => {
                        deck_command(cmd);
                    }
                    NEW_STAIR_OPTIONS => {
                        stair_command(cmd);
                    }
                    NEW_ROOF_OPTIONS => {
                        roof_command(cmd);
                    }
                    NEW_SITE_OPTIONS => {
                        site_command(cmd);
                    }
                    MAT_OPTIONS => {
                        painter_command(cmd);
                    }
                    _ => return None,
                },
            }
        }
        std::mem::drop(registration);
        let pass = Rc::try_unwrap(pass).ok()?;
        if !pass.visited.get() || pass.failed.get() {
            return None;
        }
        if !pass.mode.collecting() {
            match self {
                Self::Defaults(_) if !pass.applied.get() => return None,
                Self::Placement(NEW_SITE_OPTIONS) if pass.applied.get() => {
                    // SAFETY: the site command edits the active drawing.
                    unsafe { changed(true) };
                }
                _ => {}
            }
        }
        Some(pass.mode)
    }

    /// # Safety
    /// Run on the editor thread with the requested section available.
    pub(crate) unsafe fn collect(self) -> Option<json::Owned> {
        unsafe { self.run(VisitMode::default()) }?.into_table()
    }

    /// # Safety
    /// Run on the editor thread. The original fields and changes must be
    /// independent of the active plan and any windows the command updates.
    pub(crate) unsafe fn apply(self, fields: PlanRef<'_>, changes: PlanRef<'_>) -> bool {
        let Some(edits) = property_changes(fields, changes) else {
            return false;
        };
        unsafe { self.run(VisitMode::Apply(edits)) }.is_some()
    }

    /// # Safety
    /// A read pass needs an exclusive fields object until return. For an
    /// edit the caller lends both objects only until their values are copied.
    unsafe fn native_visit(self, fields: *mut Json, changes: *mut Json) -> bool {
        if !editor_available() || visiting_specs() || fields.is_null() {
            return false;
        }
        // SAFETY: snapshot existing entries before dispatch. A group of
        // default settings may share validators and one undo transaction.
        let Some(mode) = (unsafe {
            VisitMode::from_fields(PlanRef::from_raw(fields), PlanRef::from_raw(changes))
        }) else {
            return false;
        };
        let Some(result) = (unsafe { self.run(mode) }) else {
            return false;
        };
        if let Some(table) = result.into_table() {
            // SAFETY: a collection pass publishes to the supplied root only
            // after all temporary callbacks and borrowed rows have expired.
            return unsafe { PlanEdit::from_raw(fields) }.replace_contents(table);
        }
        true
    }
}

/// # Safety
/// Supply a terminated section key and a live fields object. For collection,
/// grant exclusive access to fields. Otherwise lend a readable edits object.
#[no_mangle]
pub unsafe extern "C" fn visit_defaults(
    key: *mut i8,
    fields: *mut Json,
    changes: *mut Json,
) -> bool {
    if key.is_null() {
        return false;
    }
    // SAFETY: own the key before invoking a section that may change defaults.
    let key = unsafe { CStr::from_ptr(key) }.to_owned();
    unsafe { PropertySource::Defaults(&key).native_visit(fields, changes) }
}

/// # Safety
/// The same field and change ownership rules as visit_defaults apply.
#[no_mangle]
pub unsafe extern "C" fn visit_placement(cmd: i32, fields: *mut Json, changes: *mut Json) -> bool {
    unsafe { PropertySource::Placement(cmd).native_visit(fields, changes) }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SourceRow {
    Stored,
    TemporaryRoom,
    FramingPreview,
}

#[derive(Clone, Copy)]
struct PropertyItem<'a> {
    source: SourceRow,
    row: PlanRef<'a>,
    group: &'static CStr,
    index: i32,
}

impl<'a> PropertyItem<'a> {
    /// Resolve the address through a current owner. Never inspect a retired
    /// selection address, even to read an ID or test which tool produced it.
    fn resolve(
        drawing: PlanRef<'a>,
        temporary: PlanRef<'a>,
        preview: PlanRef<'a>,
        selected: *mut Json,
    ) -> Option<Self> {
        if selected.is_null() {
            return None;
        }
        if preview.as_ptr() == selected {
            return Some(Self {
                source: SourceRow::FramingPreview,
                row: preview,
                group: c"framingMembers",
                index: -1,
            });
        }
        if let Some((group, index, row)) = stored_entity(drawing, selected) {
            return Some(Self {
                source: SourceRow::Stored,
                row,
                group,
                index,
            });
        }
        let row = temporary.field(c"roomTags").resolve_child(selected);
        (!row.is_null()).then_some(Self {
            source: SourceRow::TemporaryRoom,
            row,
            group: c"roomTags",
            index: -1,
        })
    }

    fn layer(self, library: PlanRef<'a>, drawing: PlanRef<'a>) -> Option<&'a CStr> {
        if self.row.id().is_empty() || type_for_group(self.group).is_empty() {
            return None;
        }
        if self.source == SourceRow::FramingPreview {
            return Some(c"framing");
        }
        let fallback = group_layer_name(library, drawing, self.group, self.row);
        Some(assigned_layer(drawing, self.group, self.row, Some(fallback)).unwrap_or(fallback))
    }
}

fn layer_field(
    mut fields: PlanEdit<'_>,
    library: PlanRef<'_>,
    drawing: PlanRef<'_>,
    selection: &[PropertyItem<'_>],
) {
    let Some((first, others)) = selection.split_first() else {
        return;
    };
    let Some(layer) = first.layer(library, drawing) else {
        return;
    };
    let mut mixed = false;
    for item in others {
        let Some(other) = item.layer(library, drawing) else {
            return;
        };
        mixed |= layer != other;
    }
    fields.replace_object(c"$layer");
    let mut row = fields.field(c"$layer");
    row.set_text(c"page", c"Layer");
    row.set_text(c"label", c"Display layer");
    row.set_number(c"type", f64::from(CHOICE));
    row.set_flag(c"mixed", mixed);
    row.set_text(c"value", layer);
    let mut items = row.ensure_array(c"items");
    let mut clear = items.append_object();
    clear.set_text(c"label", c"Use default layer");
    clear.set_text(c"id", c"");
    append_layer_choices(items, library, drawing, false);
}

/// # Safety
/// The drawing, temporary room references and preview must be the editor's
/// live, independent roots and stay readable throughout this borrow.
unsafe fn selected_items<'a>(
    drawing: PlanRef<'a>,
    editor: &'a App,
) -> Option<Vec<PropertyItem<'a>>> {
    // SAFETY: the caller keeps these roots live until selection reads end.
    let (temporary, preview) = unsafe {
        (
            PlanRef::from_raw(editor.room_refs.get()),
            PlanRef::from_raw(editor.preview_member.get()),
        )
    };
    (0..editor.selection_len())
        .map(|i| PropertyItem::resolve(drawing, temporary, preview, editor.selection_at(i as i32)))
        .collect()
}

fn legal(field: PlanRef<'_>, change: PlanRef<'_>) -> bool {
    if field.is_null() || change.is_null() {
        return false;
    }
    let kind = field.num(c"type") as i32;
    match kind {
        CHOICE => {
            change.kind() == STRING && !field.field(c"items").find_id(change.as_text()).is_null()
        }
        CHECK_BOX => change.kind() == J_BOOL,
        LABEL | HEX_COLOR => {
            change.kind() == STRING
                && change.as_text().to_bytes().len() < 4096
                && setting_value(change.as_text(), kind, FEET, 0., 0.).is_some()
        }
        _ => {
            let lo = field.num(c"min");
            let hi = field.num(c"max");
            let n = change.as_number(f64::NAN);
            let x = if kind == DEGREES { n.to_degrees() } else { n };
            x.is_finite()
                && x.abs() <= 10_000_000.
                && (kind != INTEGER || x.floor() == x)
                && (kind != POSITIVE || x > 0.)
                && (lo >= hi || (x >= lo - 1e-9 && x <= hi + 1e-9))
        }
    }
}

/// A private trial resolves stored rows by ID, preferring their original
/// slots. Temporary markers and generated members carry independent data.
struct TrialTarget {
    group: &'static CStr,
    index: i32,
    id: CString,
    curve: CString,
    detached: Option<json::Owned>,
}

impl TrialTarget {
    fn capture(item: PropertyItem<'_>) -> Option<Self> {
        let detached = match item.source {
            SourceRow::Stored => None,
            SourceRow::TemporaryRoom | SourceRow::FramingPreview => Some(item.row.duplicate()?),
        };
        let curve = if item.group == c"walls" {
            item.row.field(c"curve").id()
        } else {
            c""
        };
        Some(Self {
            group: item.group,
            index: item.index,
            id: item.row.id().to_owned(),
            curve: curve.to_owned(),
            detached,
        })
    }

    fn lookup<'a>(&self, drawing: PlanRef<'a>) -> PlanRef<'a> {
        if matches!(self.group.to_bytes(), b"terrain" | b"foundation") {
            return drawing.field(self.group);
        }
        let mut list = drawing.field(self.group);
        if list.is_null() {
            list = drawing.field(c"terrain").field(self.group);
        }
        let prior = list.at(self.index);
        if prior.is(c"id", &self.id) {
            prior
        } else {
            list.find_id(&self.id)
        }
    }

    /// # Safety
    /// The exclusive model belongs to the innermost trial. The editor
    /// owns its graph and has suspended the original selection stores.
    unsafe fn resolve(&mut self, mut model: PlanEdit<'_>, collecting: bool) -> Option<*mut Json> {
        if let Some(detached) = self.detached.take() {
            if self.group == c"framingMembers" {
                if collecting {
                    // The trial takes ownership. No writes to the original
                    // preview can result from displaying its properties.
                    if !app().preview_member.get().is_null() {
                        return None;
                    }
                    let member = detached.into_raw();
                    app().preview_member.set(member);
                    return Some(member);
                }
                // SAFETY: the source is an independent member snapshot.
                self.index = unsafe { retain_trial_member(&mut model, detached.view()) }?;
                let row = model.view().field(self.group).at(self.index);
                self.id = row.id().to_owned();
                return (!row.is_null()).then_some(row.as_ptr().cast_mut());
            }
            if self.lookup(model.view()).is_null() {
                // SAFETY: no views into the graph or model are live, and
                // the new tag is owned by this trial until publication.
                self.index = unsafe {
                    bind_trial_room(&mut *app().faces.as_ptr(), &mut model, detached.view())
                }?;
            }
        }
        let row = self.lookup(model.view());
        (!row.is_null()).then_some(row.as_ptr().cast_mut())
    }
}

struct SelectionTrial {
    model: json::Owned,
    targets: Vec<TrialTarget>,
    mode: VisitMode,
}

impl SelectionTrial {
    fn replacements(&self) -> Vec<*mut Json> {
        self.targets
            .iter()
            .map(|target| target.lookup(self.model.view()).as_ptr().cast_mut())
            .collect()
    }
}

/// # Safety
/// A trial requires the editor thread and exclusive access to editor
/// state. Its commands may change only the private drawing and selection.
unsafe fn visit_selection(mode: VisitMode) -> Option<SelectionTrial> {
    if !editor_available() || visiting_specs() || selection_count() == 0 {
        return None;
    }
    let editor = app();
    // Resolve every identity through its current owner before suspending
    // the editor. No reference into the original plan survives this block.
    let (mut model, mut targets) = unsafe {
        let original = PlanRef::from_raw(plan());
        let targets = selected_items(original, &editor)?
            .into_iter()
            .map(TrialTarget::capture)
            .collect::<Option<Vec<_>>>()?;
        (original.duplicate()?, targets)
    };
    let first_group = targets.first()?.group;
    let mut curves = std::collections::HashSet::new();
    let pass = Rc::new(Visit {
        mode,
        materials: Some(MaterialLists::default()),
        ..Default::default()
    });
    {
        // SAFETY: the drawing is detached and the guard drops all trial
        // resources before the drawing is returned, including on failure.
        let mut trial = unsafe { TrialDrawing::install(model.edit()) };
        editor.faces.set(unsafe { detect(plan(), level_id()) });
        editor.view.set(PLAN_VIEW);
        reset_wiring();
        let _registration = Registration::enter(&pass)?;
        let collecting = pass.mode.collecting();
        for (i, target) in targets.iter_mut().enumerate() {
            if collecting && i != 0 && (pass.mode.no_fields() || target.group != first_group) {
                pass.mode.clear_fields();
                break;
            }
            if !target.curve.is_empty() && !curves.insert(target.curve.clone()) {
                continue;
            }
            // SAFETY: the model edit ends before dispatching any property
            // code. The resulting identity is resolved again after edits.
            let item = unsafe { target.resolve(trial.edit(), collecting) }?;
            unsafe { select_one(item) };
            pass.first.set(i == 0);
            pass.visited.set(false);
            pass.applied.set(false);
            if let Some(layer) = pass.mode.layer() {
                // SAFETY: layer names are visit-owned and no item may be
                // removed during these synchronous map updates.
                unsafe {
                    if !target.curve.is_empty() {
                        select_curve(item);
                    }
                    for index in 0..selection_count() {
                        assign_layer(selected_at(index), layer.as_ptr().cast_mut());
                    }
                    select_one(item);
                }
            }
            if pass.mode.needs_inspector() {
                // SAFETY: the visit intercepts inspector commands before
                // opening a modal window. No model borrows span dispatch.
                unsafe { single_properties(SPEC) };
                if pass.failed.get() {
                    return None;
                }
                if collecting && !pass.visited.get() {
                    pass.mode.clear_fields();
                }
                if !collecting && (!pass.visited.get() || !pass.applied.get()) {
                    return None;
                }
            }
        }
    }
    let pass = Rc::try_unwrap(pass).ok()?;
    Some(SelectionTrial {
        model,
        targets,
        mode: pass.mode,
    })
}

/// # Safety
/// The editor owns the current drawing and selection for the entire pass.
pub(crate) unsafe fn selected_fields() -> json::Owned {
    // SAFETY: publication is delayed until the original editor is back.
    let Some(mut fields) = (unsafe { visit_selection(VisitMode::default()) })
        .and_then(|trial| trial.mode.into_table())
    else {
        return json::Owned::empty_object();
    };
    // SAFETY: the trial has restored the original drawing, including the
    // two temporary stores. No window calls occur while the views are live.
    let (drawing, library) = unsafe {
        (
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(scene_library().data),
        )
    };
    let editor = app();
    let Some(items) = (unsafe { selected_items(drawing, &editor) }) else {
        return json::Owned::empty_object();
    };
    if items.len() > 1 {
        fields.edit().unset(c"_retainAssembly");
    }
    layer_field(fields.edit(), library, drawing, &items);
    fields
}

/// # Safety
/// Inspect the active editor on its owning thread. The caller owns the result.
#[no_mangle]
pub unsafe extern "C" fn selection_fields() -> *mut Json {
    unsafe { selected_fields() }.into_raw()
}

/// A preview can differ from the inspector's editable property table.
/// Compound edits have their own validation and must never be written
/// back to the live selection just to produce a picture.
pub(crate) struct PropertyPreview {
    edits: Vec<FieldChange>,
    geometry: Option<json::Owned>,
    fixture: Option<FixtureChange>,
    moldings: [Option<json::Owned>; 2],
    gates: Option<json::Owned>,
    front: Option<json::Owned>,
}

impl PropertyPreview {
    pub(crate) fn read(fields: PlanRef<'_>, changes: PlanRef<'_>) -> Self {
        let geometry = changes.field(c"_roofGeometry").duplicate();
        let edits = changes
            .children()
            .filter_map(|value| {
                // Solved roof geometry already includes the dimensional edits.
                if geometry.is_some()
                    && value.kind() == NUMBER
                    && value.key() != Some(c"rafterDepth")
                {
                    return None;
                }
                FieldChange::read(fields, value)
            })
            .collect();
        let array = |key: &CStr| {
            let value = changes.field(key);
            if value.kind() == ARRAY {
                value.duplicate()
            } else {
                None
            }
        };
        Self {
            edits,
            geometry,
            fixture: changes
                .has(c"_fixtureSources")
                .then(|| FixtureChange::read(changes)),
            moldings: [array(c"items"), array(c"skip")],
            gates: array(c"gates"),
            front: array(c"props.face"),
        }
    }

    fn apply_details(self, mut model: PlanEdit<'_>, item: PropertyItem<'_>, library: PlanRef<'_>) {
        let group = item.group;
        let Some(index) = model.view().field(group).id_index(item.row.id()) else {
            return;
        };
        let mut list = model.field(group);
        let mut row = list.at(index);
        match group.to_bytes() {
            b"roofPlanes" => {
                if let Some(geometry) = self.geometry {
                    row.merge(geometry);
                    if mark_edited_plane(row) {
                        model.field(c"settings").set_flag(c"autoRoof", false);
                    }
                }
            }
            b"objects" => {
                if let Some(light) = self.fixture {
                    if provides_light(library, item.row) {
                        light.apply_sources(row.reborrow());
                    }
                }
                if let Some(front) = self.front {
                    if !cabinet_spec(library, item.row).is_null() {
                        if front.view().count() == 0 {
                            row.field(c"props").unset(c"face");
                        } else {
                            row.ensure_object(c"props").replace(c"face", front);
                        }
                    }
                }
            }
            b"moldingPolylines" => {
                for (key, value) in [c"items", c"skip"].into_iter().zip(self.moldings) {
                    if let Some(value) = value {
                        row.replace(key, value);
                    }
                }
            }
            b"fences" => {
                if let Some(gates) = self.gates {
                    row.replace(c"gates", gates);
                }
            }
            _ => {}
        }
    }

    /// # Safety
    /// Use the active editor with a live plan and catalog. The inspector
    /// must have released all borrows of its draft before starting a visit.
    pub(crate) unsafe fn model(mut self) -> Option<json::Owned> {
        if !editor_available() || visiting_specs() {
            return None;
        }
        let mut result = if self.edits.is_empty() {
            // SAFETY: no callbacks are made while copying the live drawing.
            unsafe { PlanRef::from_raw(plan()) }.duplicate()?
        } else {
            let mode = VisitMode::Apply(std::mem::take(&mut self.edits));
            unsafe { visit_selection(mode) }?.model
        };
        if selection_count() == 1 {
            let editor = app();
            // SAFETY: the original editor has been restored. Only the
            // independent result is edited during this final lookup.
            let (drawing, library) = unsafe {
                (
                    PlanRef::from_raw(plan()),
                    PlanRef::from_raw(scene_library().data),
                )
            };
            let items = unsafe { selected_items(drawing, &editor) }?;
            self.apply_details(result.edit(), *items.first()?, library);
        }
        Some(result)
    }
}

/// # Safety
/// The editor is initialized. Lend readable fields and changes for the
/// initial snapshot. Ownership of the returned model passes to the caller.
#[no_mangle]
pub unsafe extern "C" fn spec_model(fields: *mut Json, changes: *mut Json) -> *mut Json {
    if !editor_available() {
        return null_mut();
    }
    // SAFETY: copy the native trees before any inspector or drawing switch.
    let preview =
        unsafe { PropertyPreview::read(PlanRef::from_raw(fields), PlanRef::from_raw(changes)) };
    unsafe { preview.model() }.map_or(null_mut(), json::Owned::into_raw)
}

/// # Safety
/// The trial is complete, the original drawing is still current and the
/// editor has exclusive use of both. No modal calls can span the transfer.
unsafe fn publish_trial(trial: SelectionTrial, foundation: bool) {
    let replacements = trial.replacements();
    let level = foundation
        .then(|| support_level_index(trial.model.view()))
        .flatten();
    let editor = app();
    let old = editor.doc.get().plan;
    let cache = editor.doc.get().schedule_cache;
    // Transfer the complete tree before publishing any of its identities.
    let root = trial.model.into_raw();
    editor.doc.update(|mut doc| {
        doc.plan = root;
        doc.schedule_cache = null_mut();
        doc
    });
    if let Some(index) = level {
        editor.level.set(index);
    }
    editor.picked_owner.set(null_mut());
    reset_wiring();
    // SAFETY: all identities were re-resolved against the finished trial.
    // Original rows, the old room graph and any schedule cache remain
    // alive until nothing in the selection refers to them.
    unsafe {
        select_one(replacements.first().copied().unwrap_or_default());
        for &row in replacements.iter().skip(1).filter(|row| !row.is_null()) {
            toggle_selection(row);
        }
        free_faces(editor.faces.as_ptr());
        drop(cache);
        drop(old);
        changed(true);
    }
}

/// # Safety
/// The editor must own a live drawing. The fields and changes must be
/// independent, private snapshots through any confirmation dialog.
unsafe fn apply_edits(fields: PlanRef<'_>, changes: PlanRef<'_>) -> bool {
    if !on_editor_thread() || visiting_specs() || selection_count() == 0 {
        return false;
    }
    let Some(edits) = property_changes(fields, changes) else {
        return false;
    };
    if edits.is_empty() {
        return true;
    }
    let editor = app();
    let (lock, foundation, switch) = {
        // SAFETY: compare selection identity against current drawing rows.
        // Release all views before invoking the foundation prompt.
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        let primary = editor.sel.get();
        let roof = drawing.field(c"roofPlanes").resolve_child(primary);
        let lock = (changes.has(c"lock")
            && !roof.is_null()
            && drawing
                .field(c"roofPlanes")
                .find_id(roof.id())
                .same_node(roof))
        .then(|| fixed_text::<16>(changes.text(c"lock")));
        let foundation = selection_count() == 1 && drawing.field(c"foundation").as_ptr() == primary;
        let switch = if foundation {
            FoundationSwitch::check(drawing, changes)
        } else {
            FoundationSwitch::Direct
        };
        (lock, foundation, switch)
    };
    let store_lock = |lock| {
        editor.roof_preset.update(|mut preset| {
            preset.lock = lock;
            preset
        })
    };
    if let Some(lock) = lock.filter(|_| edits.len() == 1) {
        store_lock(lock);
        // SAFETY: the new setting is installed before notifying windows.
        unsafe {
            browser_refresh(P_PROPERTIES, true);
            update_ui();
        }
        return true;
    }
    if switch != FoundationSwitch::Direct {
        // SAFETY: a nested edit can invalidate the user's original choice.
        // Never apply an answer to a different drawing, selection or floor.
        let Some(mark) = (unsafe { PropertyMark::capture() }) else {
            return false;
        };
        if !unsafe { switch.confirm() } || !unsafe { mark.current() } {
            return false;
        }
    }
    // SAFETY: the visit owns all edits until the editor has been restored.
    let Some(trial) = (unsafe { visit_selection(VisitMode::Apply(edits)) }) else {
        return false;
    };
    if let Some(lock) = lock {
        store_lock(lock);
    }
    unsafe { publish_trial(trial, foundation) };
    true
}

/// # Safety
/// The editor owns its active selection. The caller transfers a private
/// tree of requested changes, independent of any inspector callbacks.
pub(crate) unsafe fn apply_selected_changes(changes: json::Owned) -> bool {
    if !on_editor_thread() || visiting_specs() || changes.view().kind() != OBJECT {
        return false;
    }
    let fields = unsafe { selected_fields() };
    unsafe { apply_edits(fields.view(), changes.view()) }
}

/// # Safety
/// The editor owns its current drawing. Changes must be a readable JSON
/// object for the initial snapshot. A successful edit can release the
/// previous drawing and all its children.
#[no_mangle]
pub unsafe extern "C" fn apply_selection_fields(changes: *mut Json) -> bool {
    if !on_editor_thread() {
        return false;
    }
    // SAFETY: the native caller may have supplied an object in the plan.
    let Some(edits) = (unsafe { PlanRef::from_raw(changes) }).duplicate() else {
        return false;
    };
    unsafe { apply_selected_changes(edits) }
}

/// Copy a dynamic field into a modal form. Both static and generated
/// pages use the original 256-unit display limit, including the terminator.
pub(crate) fn add_property(
    fields: &mut InspectorFields,
    row: PlanRef<'_>,
    page: &CStr,
    key: &CStr,
) {
    let mut section = [0; 256];
    let mut label = [0; 256];
    write_wide(&mut section, page);
    write_wide(&mut label, row.text(c"label"));
    let field = fields
        .add(&section, key, &label, row.num(c"type") as i32)
        .range(0., row.num(c"min"), row.num(c"max"));
    if let Some(items) = row.field(c"items").duplicate() {
        field.items(items);
    }
}

struct CommonProperties {
    form: InspectorFields,
    defaults: json::Owned,
    mixed: json::Owned,
}

impl CommonProperties {
    fn read(fields: PlanRef<'_>) -> Option<Self> {
        let mut form = InspectorFields::default();
        let mut defaults = json::Owned::empty_object();
        let mut mixed = json::Owned::empty_object();
        for row in fields.children() {
            let key = row.key()?;
            add_property(&mut form, row, row.text(c"page"), key);
            defaults.edit().copy_property(key, row.field(c"value"));
            if row.flag(c"mixed") {
                mixed.edit().set_flag(key, true);
            }
        }
        Some(Self {
            form,
            defaults,
            mixed,
        })
    }
}

/// # Safety
/// Call from the editor thread with the current document initialized.
/// Inspector inputs are kept independent of the live selection.
#[no_mangle]
pub unsafe extern "C" fn inspect_selection() {
    if !on_editor_thread() || visiting_specs() {
        return;
    }
    // SAFETY: resolve the initial selection before opening a modal dialog.
    let Some(mark) = (unsafe { PropertyMark::capture() }) else {
        return;
    };
    let mut fields = unsafe { selected_fields() };
    if fields.view().count() == 0 {
        unsafe { notice(wide_ptr!("This selection has no common settings.")) };
        return;
    }
    let Some(mut common) = CommonProperties::read(fields.view()) else {
        return;
    };
    let mut changes = json::Owned::empty_object();
    let title: Vec<_> = format!("Object Specification ({} selected)", selection_count())
        .encode_utf16()
        .collect();
    let options = Inspector {
        defaults: common.defaults.as_mut_ptr(),
        mixed: common.mixed.as_mut_ptr(),
        preview_fields: fields.as_mut_ptr(),
        ..Default::default()
    };
    // SAFETY: the modal call borrows only local, owned data. The original
    // drawing may have been replaced by the time the dialog returns.
    if !unsafe { common.form.edit_using(&title, &mut changes, options) } {
        return;
    }
    if !unsafe { mark.current() } {
        unsafe {
            notice(wide_ptr!(
                "The drawing or selection changed. The earlier edits were not applied."
            ))
        };
    } else if !unsafe { apply_edits(fields.view(), changes.view()) } {
        unsafe {
            notice(wide_ptr!(
                "One or more objects cannot accept these settings. The selection is unchanged."
            ))
        };
    }
}

#[test]
fn visit_is_scoped_and_does_not_allow_a_second_owner() {
    let pass = Rc::new(Visit::default());
    assert!(!visiting_specs());
    let registration = Registration::enter(&pass).unwrap();
    assert!(Registration::enter(&Rc::new(Visit::default())).is_none());
    assert!(visiting_specs());
    assert!(
        std::thread::spawn(|| !visiting_specs() && !spec_result(true))
            .join()
            .unwrap()
    );
    assert!(spec_result(false));
    assert!(spec_result(true));
    assert!(pass.applied.get() && pass.failed.get());
    std::mem::drop(registration);
    assert!(!visiting_specs());
    assert!(!spec_result(false));
}

#[cfg(test)]
mod shared_fields {
    use super::*;

    fn field(path: &'static CStr, kind: i32) -> SharedField<'static> {
        SharedField {
            page: wide_content(wide_str!("Dimensions")),
            path,
            label: Some(wide_content(wide_str!("Height"))),
            kind,
            initial: 0.,
            min: 0.,
            max: 0.,
            options: None,
            choices: Choices::Empty,
        }
    }

    #[test]
    fn preserves_first_labels_and_intersects_lists_ranges_and_default_values() {
        let mut fields = json::Owned::empty_object();
        let mut height = field(c"props.height", POSITIVE);
        height.min = 2.;
        height.max = 100.;
        let mut kind = field(c"unit", CHOICE);
        kind.choices = Choices::Text(c"m=Metric|yd=Yards|ft=Feet");
        let mut first = [
            height,
            kind,
            field(c"_roomCovers", LABEL),
            field(c"only", LABEL),
        ];
        let defaults = json::Owned::from_bytes(br#"{"props":{"height":30}}"#).unwrap();
        common_fields(
            true,
            fields.edit(),
            &first,
            PlanRef::empty(),
            defaults.view(),
        );
        assert_eq!(fields.view().count(), 3);
        assert_eq!(fields.view().field(c"props.height").num(c"value"), 30.);
        first[0].min = 1.;
        first[0].max = 84.;
        first[1].choices = Choices::Text(c"ft=Foot|m=Metres");
        let other = json::Owned::from_bytes(br#"{"props":{"height":32},"unit":"m"}"#).unwrap();
        common_fields(
            false,
            fields.edit(),
            &first[..2],
            other.view(),
            PlanRef::empty(),
        );
        assert_eq!(fields.view().count(), 2);
        let n = fields.view().field(c"props.height");
        assert!(n.flag(c"mixed"));
        assert_eq!((n.num(c"min"), n.num(c"max")), (2., 84.));
        let unit = fields.view().field(c"unit");
        assert!(!unit.flag(c"mixed"));
        let list = unit.field(c"items");
        assert_eq!(list.count(), 2);
        assert_eq!(list.at(0).text(c"label"), c"Metric");
        assert_eq!(list.at(1).id(), c"ft");
        first[0].min = 84.;
        first[0].max = 120.;
        first[1].label = Some(wide_content(wide_str!("Units")));
        common_fields(false, fields.edit(), &first, other.view(), PlanRef::empty());
        assert_eq!(fields.view().count(), 0);
    }

    #[test]
    fn validated_edits_own_their_paths_and_values_and_reject_invalid_inputs() {
        let mut fields = json::Owned::empty_object();
        let mut count = field(c"props.count", INTEGER);
        count.min = 1.;
        count.max = 5.;
        let mut unit = field(c"unit", CHOICE);
        unit.choices = Choices::Text(c"a|b");
        let rows = [count, unit, field(c"angle", DEGREES)];
        common_fields(
            true,
            fields.edit(),
            &rows,
            PlanRef::empty(),
            PlanRef::empty(),
        );
        for input in [
            r#"{"unit":"c"}"#,
            r#"{"props.count":4.1}"#,
            r#"{"props.count":6}"#,
            r#"{"props.count":null}"#,
            r#"{"angle":1e7}"#,
            r#"{"angle":true}"#,
            r#"{"other":3}"#,
            r#"[3]"#,
        ] {
            let invalid = json::Owned::from_bytes(input.as_bytes()).unwrap();
            assert!(
                property_changes(fields.view(), invalid.view()).is_none(),
                "{input}"
            );
        }
        let changes = json::Owned::from_bytes(br#"{"props.count":3,"unit":"b"}"#).unwrap();
        let edits = property_changes(fields.view(), changes.view()).unwrap();
        std::mem::drop((changes, fields));
        assert!(edits.iter().all(|change| change.matches(&rows)));
        assert!(!edits[1].matches(&rows[..1]));
        let mut target = json::Owned::empty_object();
        assert!(apply_fields(&edits, target.edit()));
        assert_eq!(target.view().field(c"props").num(c"count"), 3.);
        assert_eq!(target.view().text(c"unit"), c"b");
    }

    #[test]
    fn reject_bad_native_tables_before_accessing_fields() {
        let mut draft = json::Owned::empty_object();
        let mut row = Setting::EMPTY;
        let mut ui = Inspector {
            target: draft.as_mut_ptr(),
            fields: &mut row,
            count: 1,
            ..Default::default()
        };
        // SAFETY: the single row is initialized. Invalid counts and null
        // pointers must be rejected before forming a slice of that size.
        unsafe {
            assert!(inspector_rows(&ui).is_none());
            ui.count = -1;
            assert!(inspector_rows(&ui).is_none());
            ui.count = i32::MAX;
            assert!(inspector_rows(&ui).is_none());
            ui.count = 1;
            ui.fields = null_mut();
            assert!(inspector_rows(&ui).is_none());
        }
    }
}

#[test]
fn material_list_reentry_preserves_earlier_borrows_and_distinguishes_clear_values() {
    let lists = MaterialLists::default();
    let key = (Some(c"Default".to_owned()), Some(c"one".to_owned()));
    let mut nested = null_mut();
    let outer = lists.choices(key.clone(), || {
        nested = lists.choices(key.clone(), json::Owned::empty_array);
        assert!(lists.owns(nested));
        json::Owned::empty_array()
    });
    let other = lists.choices(
        (key.0.clone(), Some(c"two".to_owned())),
        json::Owned::empty_array,
    );
    assert_eq!(outer, nested);
    assert_ne!(outer, other);
    assert_eq!(lists.choices(key, || unreachable!()), nested);
    assert!(lists.owns(nested) && lists.owns(other));
}

#[test]
fn property_visit_uses_a_private_table_and_rejects_a_mismatched_second_field() {
    let mut source = json::Owned::empty_object();
    let a = Setting {
        path: c"a".as_ptr().cast_mut(),
        page: wide_ptr!("Group"),
        label: wide_ptr!("First"),
        type_: INTEGER,
        ..Setting::EMPTY
    };
    let mut b = Setting {
        path: c"b".as_ptr().cast_mut(),
        page: wide_ptr!("Group"),
        label: wide_ptr!("Second"),
        type_: INTEGER,
        ..Setting::EMPTY
    };
    let collect = Rc::new(Visit {
        first: Cell::new(true),
        ..Default::default()
    });
    let active = Registration::enter(&collect).unwrap();
    let mut ui = Inspector {
        target: source.as_mut_ptr(),
        ..Default::default()
    };
    // SAFETY: the descriptors point to static strings and the target
    // remains exclusive for each visit.
    unsafe {
        assert!(!visit_settings(&ui, &[a, b]));
    }
    assert!(collect.visited.get() && !collect.failed.get());
    std::mem::drop(active);
    let fields = Rc::try_unwrap(collect)
        .ok()
        .unwrap()
        .mode
        .into_table()
        .unwrap();
    let changes = json::Owned::from_bytes(br#"{"a":1,"b":2}"#).unwrap();
    let mode = VisitMode::from_fields(fields.view(), changes.view()).unwrap();
    std::mem::drop((fields, changes));
    let pass = Rc::new(Visit {
        mode,
        ..Default::default()
    });
    let _registered = Registration::enter(&pass).unwrap();
    b.label = wide_ptr!("Different");
    ui.target = source.as_mut_ptr();
    unsafe {
        assert!(!visit_settings(&ui, &[a, b]));
    }
    assert!(pass.failed.get());
    assert_eq!(source.view().count(), 0);
}

#[test]
fn layer_field_only_reads_items_from_known_selection_owners() {
    let drawing = json::Owned::from_bytes(br#"{"walls":[{"id":"a"},{"id":"b"}],"objectLayers":{"wall:b":"user:red"},"userLayers":[{"id":"red","name":"Red"}]}"#).unwrap();
    let temp = json::Owned::from_bytes(br#"{"roomTags":[{"id":"temporary"}]}"#).unwrap();
    let preview = json::Owned::from_bytes(br#"{"id":"beam"}"#).unwrap();
    let lookup =
        |identity| PropertyItem::resolve(drawing.view(), temp.view(), preview.view(), identity);
    assert!(lookup(std::ptr::dangling_mut()).is_none());
    assert!(lookup(null_mut()).is_none());
    let room = lookup(temp.view().field(c"roomTags").at(0).as_ptr().cast_mut()).unwrap();
    assert_eq!(room.group, c"roomTags");
    assert!(room.source == SourceRow::TemporaryRoom);
    let timber = lookup(preview.view().as_ptr().cast_mut()).unwrap();
    assert_eq!(
        timber.layer(PlanRef::empty(), drawing.view()),
        Some(c"framing")
    );
    let selection =
        [0, 1].map(|i| lookup(drawing.view().field(c"walls").at(i).as_ptr().cast_mut()).unwrap());
    assert_eq!(selection[1].index, 1);
    let mut fields = json::Owned::empty_object();
    layer_field(fields.edit(), PlanRef::empty(), drawing.view(), &selection);
    let row = fields.view().field(c"$layer");
    assert!(row.flag(c"mixed"));
    assert_eq!(row.field(c"items").at(0).id(), c"");
    assert_eq!(row.field(c"items").at(1).id(), c"user:red");
}

#[test]
fn trial_targets_follow_moved_rows_without_using_a_removed_slot() {
    let drawing = json::Owned::from_bytes(
        br#"{"walls":[{"id":"a"},{"id":"b"}],"terrain":{"points":[{"id":"p"}]}}"#,
    )
    .unwrap();
    let mut model = drawing.view().duplicate().unwrap();
    let capture = |row: PlanRef<'_>| {
        let item = PropertyItem::resolve(
            drawing.view(),
            PlanRef::empty(),
            PlanRef::empty(),
            row.as_ptr().cast_mut(),
        )
        .unwrap();
        TrialTarget::capture(item).unwrap()
    };
    let wall = capture(drawing.view().field(c"walls").at(1));
    let point = capture(drawing.view().field(c"terrain").field(c"points").at(0));
    std::mem::drop(drawing);
    assert_eq!(point.lookup(model.view()).id(), c"p");
    model.edit().field(c"walls").remove(0);
    assert_eq!(wall.lookup(model.view()).id(), c"b");
    model.edit().field(c"walls").at(0).set_text(c"id", c"new");
    assert!(wall.lookup(model.view()).is_null());
}

#[test]
fn preview_extras_only_change_the_selected_collection_and_keep_other_fields() {
    let source = json::Owned::from_bytes(br#"{"settings":{"autoRoof":true},"roofPlanes":[{"id":"same","auto":true,"eave":4}],"fences":[{"id":"same","gates":[]}],"moldingPolylines":[{"id":"same","items":[]}],"objects":[{"id":"same","catalogId":"base","props":{"face":[1]}}]}"#).unwrap();
    let catalog = json::Owned::from_bytes(br#"{"cabinets":{"types":{"base":{}}}}"#).unwrap();
    let changes = json::Owned::from_bytes(
        br#"{"_roofGeometry":{"pitch":6},"gates":[1,2],"props.face":[],"items":[3],"skip":[1]}"#,
    )
    .unwrap();
    for group in [c"roofPlanes", c"fences", c"moldingPolylines", c"objects"] {
        let item = source.view().field(group).at(0);
        let selected = PropertyItem::resolve(
            source.view(),
            PlanRef::empty(),
            PlanRef::empty(),
            item.as_ptr().cast_mut(),
        )
        .unwrap();
        let mut trial = source.view().duplicate().unwrap();
        let request = PropertyPreview::read(PlanRef::empty(), changes.view());
        request.apply_details(trial.edit(), selected, catalog.view());
        for name in [c"roofPlanes", c"fences", c"moldingPolylines", c"objects"] {
            assert_eq!(
                source
                    .view()
                    .field(name)
                    .same_value(trial.view().field(name)),
                name != group
            );
        }
        let row = trial.view().field(group).at(0);
        assert_eq!(
            trial.view().settings().flag(c"autoRoof"),
            group != c"roofPlanes"
        );
        match group.to_bytes() {
            b"roofPlanes" => {
                assert!(row.flag(c"edited") && !row.flag(c"auto"));
                assert_eq!(row.num(c"eave"), 4.);
                assert_eq!(row.num(c"pitch"), 6.);
            }
            b"objects" => assert!(!row.field(c"props").has(c"face")),
            b"moldingPolylines" => assert!(row.has(c"skip") && row.field(c"items").count() == 1),
            b"fences" => assert_eq!(row.field(c"gates").count(), 2),
            _ => unreachable!(),
        }
    }
}

#[test]
fn solved_roof_dimensions_keep_the_separate_rafter_depth_edit() {
    let mut fields = json::Owned::from_bytes(br#"{"pitch":{},"rafterDepth":{}}"#).unwrap();
    for name in [c"pitch", c"rafterDepth"] {
        fields
            .edit()
            .field(name)
            .set_number(c"type", f64::from(DISTANCE));
    }
    let changes =
        json::Owned::from_bytes(br#"{"pitch":8,"rafterDepth":5,"_roofGeometry":{"pitch":10}}"#)
            .unwrap();
    let preview = PropertyPreview::read(fields.view(), changes.view());
    std::mem::drop((fields, changes));
    assert_eq!(preview.edits.len(), 1);
    assert_eq!(preview.edits[0].key.as_c_str(), c"rafterDepth");
    assert_eq!(preview.geometry.unwrap().view().num(c"pitch"), 10.);
}
