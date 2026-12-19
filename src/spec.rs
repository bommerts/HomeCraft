use crate::*;
use std::cell::{Cell, RefCell};
use std::ffi::{CStr, CString};
use std::rc::Rc;

// A visitor borrows the caller's JSON trees for a synchronous inspector pass.
// Callbacks share the flags, never a pointer into another function's stack.
#[derive(Default)]
struct Visit {
    fields: *mut Json,
    changes: *mut Json,
    materials: Option<RefCell<json::Owned>>,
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

// Batch visits are synchronous. All objects see the same material catalog,
// with an optional first-class choice for clearing a particular override.

#[no_mangle]
pub unsafe extern "C" fn finish_choices(label: *mut i8, value: *mut i8) -> *mut Json {
    let pass = current_visit();
    let cache = pass
        .as_ref()
        .and_then(|v| v.materials.as_ref())
        .map_or(null_mut(), |catalog| catalog.borrow_mut().as_mut_ptr());
    let key: *mut i8 = if !label.is_null() {
        label
    } else {
        c"".as_ptr().cast_mut()
    };
    let mut list: *mut Json = get(cache, key);
    if list.is_null() {
        list = material_list();
        if !label.is_null() {
            setstr(
                list_row(list, label, null_mut::<i8>()),
                c"id".as_ptr().cast_mut(),
                value,
            );
        }
        if !cache.is_null() {
            put(cache, key, list);
        }
    }
    return list;
}

#[no_mangle]
pub unsafe extern "C" fn release_finish_choices(list: *mut Json) {
    if current_visit().is_none_or(|pass| pass.materials.is_none()) {
        drop(list);
    }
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
    if pass.changes.is_null() {
        // SAFETY: the caller lends a separate fields object. No borrowed
        // labels or defaults are stored in the resulting description.
        unsafe {
            common_fields(
                pass.first.get(),
                PlanEdit::from_raw(pass.fields),
                &rows,
                PlanRef::from_raw(ui.target),
                PlanRef::from_raw(ui.defaults),
            );
        }
        return false;
    }
    // Check every field before assigning any value. Copy the edits so a
    // replacement cannot invalidate a later path, label or option list.
    let Some(changes) = (unsafe {
        property_changes(
            PlanRef::from_raw(pass.fields),
            PlanRef::from_raw(pass.changes),
        )
    }) else {
        pass.failed.set(true);
        return false;
    };
    let valid = changes
        .iter()
        .all(|change| change.key.as_c_str() == c"$layer" || change.matches(&rows));
    std::mem::drop(rows);
    if !valid || !apply_fields(&changes, unsafe { PlanEdit::from_raw(ui.target) }) {
        pass.failed.set(true);
        return false;
    }
    true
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

// A group of default settings can share the same inspectors and validators as
// individual edits. Let their caller commit the whole group in one undo step.

#[no_mangle]
pub unsafe extern "C" fn visit_defaults(
    key: *mut i8,
    fields: *mut Json,
    changes: *mut Json,
) -> bool {
    if visiting_specs() || fields.is_null() {
        return false;
    }
    {
        let mut i: i32 = 0;
        while i < count(changes) {
            {
                let change: *mut Json = at(changes, i);
                if !legal(
                    PlanRef::from_raw(get(fields, (*change).key)),
                    PlanRef::from_raw(change),
                ) {
                    return false;
                }
            }
            i += 1;
        }
    }
    let pass = Rc::new(Visit {
        fields,
        changes,
        first: Cell::new(true),
        ..Default::default()
    });
    let Some(registration) = Registration::enter(&pass) else {
        return false;
    };
    default_editor(key);
    std::mem::drop(registration);
    return pass.visited.get() && !pass.failed.get() && (changes.is_null() || pass.applied.get());
}

// These inspectors edit the next placement or painter, outside plan history.

#[no_mangle]
pub unsafe extern "C" fn visit_placement(cmd: i32, fields: *mut Json, changes: *mut Json) -> bool {
    if visiting_specs() || fields.is_null() {
        return false;
    }
    {
        let mut i: i32 = 0;
        while i < count(changes) {
            {
                let change: *mut Json = at(changes, i);
                if !legal(
                    PlanRef::from_raw(get(fields, (*change).key)),
                    PlanRef::from_raw(change),
                ) {
                    return false;
                }
            }
            i += 1;
        }
    }
    let pass = Rc::new(Visit {
        fields,
        changes,
        first: Cell::new(true),
        ..Default::default()
    });
    let Some(registration) = Registration::enter(&pass) else {
        return false;
    };
    'cases2: {
        match cmd {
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
            _ => {}
        }
    }
    std::mem::drop(registration);
    if cmd == NEW_SITE_OPTIONS && !changes.is_null() && pass.applied.get() && !pass.failed.get() {
        changed(true);
    }
    return pass.visited.get() && !pass.failed.get();
}

unsafe fn lookup(p: *mut Json, group: *mut i8, index: i32, o: *mut Json) -> *mut Json {
    if (*group) == 0 {
        return null_mut::<Json>();
    }
    if strcmp(group, c"terrain".as_ptr().cast_mut()) == 0
        || strcmp(group, c"foundation".as_ptr().cast_mut()) == 0
    {
        return get(p, group);
    }
    let mut list: *mut Json = get(p, group);
    if list.is_null() {
        list = get(get(p, c"terrain".as_ptr().cast_mut()), group);
    }
    let same: *mut Json = at(list, index);
    if !same.is_null() && (is(same, c"id".as_ptr().cast_mut(), id(o)) as i32) != 0 {
        return same;
    }
    if (automatic_room(o) as i32) != 0 && find_id(list, id(o)).is_null() {
        let k: i32 = room_at(app().faces.as_ptr(), pt(o, c"at".as_ptr().cast_mut()));
        if (k < 0 || !(*app().faces.get().room.offset(k as isize)).tag.is_null()) {
            return null_mut::<Json>();
        }
        return {
            let value = push(list, copy(o));
            (*app().faces.get().room.offset(k as isize)).tag = value;
            value
        };
    }
    return find_id(list, id(o));
}

unsafe fn layer_field(fields: *mut Json) {
    let key: *mut i8 = object_layer(plan(), app().sel.get(), default_layer(app().sel.get()));
    let mut mixed: bool = false;
    {
        let mut i: i32 = 0;
        while i < selection_count() {
            {
                let o: *mut Json = selected_at(i);
                let group: *mut i8 = if o == app().preview_member.get() {
                    c"framingMembers".as_ptr().cast_mut()
                } else {
                    entity_group(plan(), o)
                };
                if (*id(o)) == 0 || (*entity_type(group)) == 0 {
                    return;
                }
                if !(strcmp(key, object_layer(plan(), o, group_layer(group, o))) == 0) {
                    mixed = true;
                }
            }
            i += 1;
        }
    }
    let m: *mut Json = put(fields, c"$layer".as_ptr().cast_mut(), node(OBJECT));
    setstr(m, c"page".as_ptr().cast_mut(), c"Layer".as_ptr().cast_mut());
    setstr(
        m,
        c"label".as_ptr().cast_mut(),
        c"Display layer".as_ptr().cast_mut(),
    );
    setnum(m, c"type".as_ptr().cast_mut(), CHOICE as f64);
    setbool(m, c"mixed".as_ptr().cast_mut(), mixed);
    setstr(m, c"value".as_ptr().cast_mut(), key);
    let items: *mut Json = put(m, c"items".as_ptr().cast_mut(), node(ARRAY));
    setstr(
        list_row(
            items,
            c"Use default layer".as_ptr().cast_mut(),
            null_mut::<i8>(),
        ),
        c"id".as_ptr().cast_mut(),
        c"".as_ptr().cast_mut(),
    );
    layer_choices(items, false);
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

// A copy prevents rejected changes from leaving partial edits, even for tools
// that move attached walls, regenerate a roof, or edit several nested objects.

unsafe fn visit_selection(
    fields: *mut Json,
    changes: *mut Json,
    retained: *mut *mut Json,
) -> *mut Json {
    let n: i32 = selection_count();
    if n == 0 || visiting_specs() {
        return null_mut::<Json>();
    }
    let original = plan();
    let Some(mut owned_trial) = PlanRef::from_raw(original).duplicate() else {
        return null_mut();
    };
    let trial = owned_trial.as_mut_ptr();
    // SAFETY: the guard keeps the original resources suspended until the
    // private copy and its temporary editor caches are no longer in use.
    let saved = TrialDrawing::install(owned_trial.edit());
    let mut curves = std::collections::HashSet::new();
    app().faces.set(detect(trial, level_id()));
    app().view.set(PLAN_VIEW);
    reset_wiring();
    let pass = Rc::new(Visit {
        fields,
        changes,
        materials: Some(RefCell::new(json::Owned::empty_object())),
        ..Default::default()
    });
    // The editor snapshot also restores the original drawing on early exit.
    let Some(registration) = Registration::enter(&pass) else {
        return null_mut();
    };
    let has_edits: bool = count(changes)
        > (if !get(changes, c"$layer".as_ptr().cast_mut()).is_null() {
            1
        } else {
            0
        });
    let first_group: *mut i8 =
        if saved.original().sel.get() == saved.original().preview_member.get() {
            c"framingMembers".as_ptr().cast_mut()
        } else {
            entity_group(original, saved.original().sel.get())
        };
    {
        let mut i: i32 = 0;
        'cycle1: while i < n && !pass.failed.get() {
            {
                let before: *mut Json = if i != 0 {
                    saved.original().selection_at(i)
                } else {
                    saved.original().sel.get()
                };
                let mut index: i32 = -1i32;
                let live: bool = before == saved.original().preview_member.get();
                let group: *mut i8 = if (live as i32) != 0 {
                    c"framingMembers".as_ptr().cast_mut()
                } else {
                    entity_position(original, before, &raw mut index)
                };
                if changes.is_null()
                    && i != 0
                    && (count(fields) == 0 || !(strcmp(group, first_group) == 0))
                {
                    while count(fields) != 0 {
                        remove_at(fields, count(fields) - 1);
                    }
                    break 'cycle1;
                }
                let curve: *mut i8 = if strcmp(group, c"walls".as_ptr().cast_mut()) == 0 {
                    id(get(before, c"curve".as_ptr().cast_mut()))
                } else {
                    c"".as_ptr().cast_mut()
                };
                if *curve != 0 && !curves.insert(std::ffi::CStr::from_ptr(curve).to_owned()) {
                    i += 1;
                    continue 'cycle1;
                }
                let mut o: *mut Json = null_mut::<Json>();
                if (live as i32) != 0 && !changes.is_null() {
                    let mut m: Timber = Timber::default();
                    o = null_mut::<Json>();
                    if (read_timber(trial, before, &raw mut m) as i32) != 0 && !m.parent.is_null() {
                        m.source = null_mut::<Json>();
                        o = retain_timber(trial, &raw mut m);
                    }
                    if !retained.is_null() {
                        (*retained) = o;
                    }
                } else {
                    o = if (live as i32) != 0 {
                        before
                    } else {
                        lookup(trial, group, index, before)
                    };
                }
                if o.is_null() {
                    pass.failed.set(true);
                    break 'cycle1;
                }
                select_one(o);
                pass.first.set(i == 0);
                pass.visited.set(false);
                pass.applied.set(false);
                if !changes.is_null() && !get(changes, c"$layer".as_ptr().cast_mut()).is_null() {
                    if (*curve) != 0 {
                        select_curve(o);
                    }
                    {
                        let mut j: i32 = 0;
                        while j < selection_count() {
                            assign_layer(
                                selected_at(j),
                                text(changes, c"$layer".as_ptr().cast_mut()),
                            );
                            j += 1;
                        }
                    }
                    select_one(o);
                }
                if changes.is_null() || (has_edits as i32) != 0 {
                    single_properties(SPEC);
                    if changes.is_null() && !pass.visited.get() {
                        while count(fields) != 0 {
                            remove_at(fields, count(fields) - 1);
                        }
                    }
                    if !changes.is_null() && (!pass.visited.get() || !pass.applied.get()) {
                        pass.failed.set(true);
                    }
                }
            }
            i += 1;
        }
    }
    std::mem::drop(registration);
    std::mem::drop(saved);
    if pass.failed.get() {
        return null_mut();
    }
    owned_trial.into_raw()
}

#[no_mangle]
pub unsafe extern "C" fn selection_fields() -> *mut Json {
    let fields: *mut Json = node(OBJECT);
    if selection_count() == 0 {
        return fields;
    }
    let trial: *mut Json = visit_selection(fields, null_mut::<Json>(), null_mut::<*mut Json>());
    if trial.is_null() {
        drop(fields);
        return node(OBJECT);
    }
    drop(trial);
    if selection_count() > 1 {
        unset(fields, c"_retainAssembly".as_ptr().cast_mut());
    }
    layer_field(fields);
    return fields;
}

#[no_mangle]
pub unsafe extern "C" fn spec_model(fields: *mut Json, changes: *mut Json) -> *mut Json {
    let edits: *mut Json = node(OBJECT);
    let geometry: *mut Json = get(changes, c"_roofGeometry".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(changes) {
            {
                let item: *mut Json = at(changes, i);
                if !geometry.is_null()
                    && (*item).kind == NUMBER
                    && !(strcmp((*item).key, c"rafterDepth".as_ptr().cast_mut()) == 0)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if legal(
                    PlanRef::from_raw(get(fields, (*item).key)),
                    PlanRef::from_raw(item),
                ) {
                    put(edits, (*item).key, copy(item));
                }
            }
            i += 1;
        }
    }
    let result: *mut Json = if count(edits) != 0 {
        visit_selection(fields, edits, null_mut::<*mut Json>())
    } else {
        copy(plan())
    };
    if !result.is_null() && !geometry.is_null() && selection_count() == 1 {
        let plane: *mut Json = find_id(
            get(result, c"roofPlanes".as_ptr().cast_mut()),
            id(app().sel.get()),
        );
        if !plane.is_null() {
            merge_fields(plane, geometry);
            mark_plane(result, plane);
        }
    }
    if !result.is_null()
        && !get(changes, c"_fixtureSources".as_ptr().cast_mut()).is_null()
        && selection_count() == 1
        && (has_lights(app().sel.get()) as i32) != 0
    {
        let item: *mut Json = find_id(
            get(result, c"objects".as_ptr().cast_mut()),
            id(app().sel.get()),
        );
        if !item.is_null() {
            FixtureChange::read(PlanRef::from_raw(changes)).apply_sources(PlanEdit::from_raw(item));
        }
    }
    if !result.is_null()
        && selection_count() == 1
        && (!get(changes, c"items".as_ptr().cast_mut()).is_null()
            || !get(changes, c"skip".as_ptr().cast_mut()).is_null())
        && strcmp(
            entity_group(plan(), app().sel.get()),
            c"moldingPolylines".as_ptr().cast_mut(),
        ) == 0
    {
        let path: *mut Json = find_id(
            get(result, c"moldingPolylines".as_ptr().cast_mut()),
            id(app().sel.get()),
        );
        let mut keys: [*mut i8; 2] = [c"items".as_ptr().cast_mut(), c"skip".as_ptr().cast_mut()];
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[*mut i8; 2]>() / size_of::<*mut i8>()) as i32)) {
                {
                    let v0: *mut Json = get(changes, keys[i as usize]);
                    if !path.is_null() && !v0.is_null() && (*v0).kind == ARRAY {
                        put(path, keys[i as usize], copy(v0));
                    }
                }
                i += 1;
            }
        }
    }
    let gates: *mut Json = get(changes, c"gates".as_ptr().cast_mut());
    if !result.is_null()
        && !gates.is_null()
        && (*gates).kind == ARRAY
        && selection_count() == 1
        && strcmp(
            entity_group(plan(), app().sel.get()),
            c"fences".as_ptr().cast_mut(),
        ) == 0
    {
        let fence: *mut Json = find_id(
            get(result, c"fences".as_ptr().cast_mut()),
            id(app().sel.get()),
        );
        if !fence.is_null() {
            put(fence, c"gates".as_ptr().cast_mut(), copy(gates));
        }
    }
    let face: *mut Json = get(changes, c"props.face".as_ptr().cast_mut());
    if !result.is_null()
        && !face.is_null()
        && (*face).kind == ARRAY
        && selection_count() == 1
        && !cabinet_type(app().sel.get()).is_null()
    {
        let item: *mut Json = find_id(
            get(result, c"objects".as_ptr().cast_mut()),
            id(app().sel.get()),
        );
        if !item.is_null() {
            if count(face) != 0 {
                put(
                    ensure(item, c"props".as_ptr().cast_mut(), OBJECT),
                    c"face".as_ptr().cast_mut(),
                    copy(face),
                );
            } else {
                unset(
                    get(item, c"props".as_ptr().cast_mut()),
                    c"face".as_ptr().cast_mut(),
                );
            }
        }
    }
    drop(edits);
    return result;
}

unsafe fn apply_edits(fields: *mut Json, changes: *mut Json) -> bool {
    if changes.is_null() || (*changes).kind != OBJECT || selection_count() == 0 {
        return false;
    }
    if count(changes) == 0 {
        return true;
    }
    {
        let mut i: i32 = 0;
        while i < count(changes) {
            {
                let item: *mut Json = at(changes, i);
                if !legal(
                    PlanRef::from_raw(get(fields, (*item).key)),
                    PlanRef::from_raw(item),
                ) {
                    return false;
                }
            }
            i += 1;
        }
    }
    let roof_lock: bool = !get(changes, c"lock".as_ptr().cast_mut()).is_null()
        && find_id(
            get(plan(), c"roofPlanes".as_ptr().cast_mut()),
            id(app().sel.get()),
        ) == app().sel.get();
    if (roof_lock as i32) != 0 && count(changes) == 1 {
        snprintf(
            &raw mut (*app().roof_preset.as_ptr()).lock as *mut i8,
            size_of::<[i8; 16]>(),
            c"%s".as_ptr().cast_mut(),
            text(changes, c"lock".as_ptr().cast_mut()),
        );
        browser_refresh(P_PROPERTIES, true);
        update_ui();
        return true;
    }
    let foundation: bool =
        selection_count() == 1 && app().sel.get() == get(plan(), c"foundation".as_ptr().cast_mut());
    if (foundation as i32) != 0 && !foundation_switch_allowed(plan(), changes) {
        return false;
    }
    let mut retained: *mut Json = null_mut::<Json>();
    let trial: *mut Json = visit_selection(fields, changes, &raw mut retained);
    if trial.is_null() {
        return false;
    }
    if roof_lock {
        snprintf(
            &raw mut (*app().roof_preset.as_ptr()).lock as *mut i8,
            size_of::<[i8; 16]>(),
            c"%s".as_ptr().cast_mut(),
            text(changes, c"lock".as_ptr().cast_mut()),
        );
    }
    let old: *mut Json = plan();
    // Selecting the first replacement clears the rest of the old selection.
    // Resolve every item against the trial plan before changing any selection.
    let mut replacements = Vec::with_capacity(selection_count() as usize);
    for i in 0..selection_count() {
        let before = selected_at(i);
        let mut index = 0;
        let group = entity_position(old, before, &raw mut index);
        replacements.push(if before == app().preview_member.get() {
            retained
        } else {
            lookup(trial, group, index, before)
        });
    }
    if let Some((&first, others)) = replacements.split_first() {
        select_one(first);
        for &item in others {
            if !item.is_null() {
                toggle_selection(item);
            }
        }
    }
    {
        let value = trial;
        app().doc.update(|mut state| {
            state.plan = value;
            state
        });
    };
    if foundation {
        let levels: *mut Json = get(trial, c"levels".as_ptr().cast_mut());
        let l: *mut Json = foundation_level(trial);
        {
            let mut i: i32 = 0;
            while i < count(levels) {
                if at(levels, i) == l {
                    app().level.set(i);
                }
                i += 1;
            }
        }
    }
    reset_wiring();
    free_faces(app().faces.as_ptr());
    drop(old);
    changed(true);
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn apply_selection_fields(changes: *mut Json) -> bool {
    let fields: *mut Json = selection_fields();
    let ok: bool = apply_edits(fields, changes);
    drop(fields);
    return ok;
}

#[no_mangle]
pub unsafe extern "C" fn inspect_selection() {
    let fields: *mut Json = selection_fields();
    if count(fields) == 0 {
        notice(wide_ptr!("This selection has no common settings."));
        drop(fields);
        return;
    }
    let n: i32 = count(fields);
    let f: *mut Setting =
        (resize(null_mut::<c_void>(), (size_of::<Setting>() * (n as usize))) as *mut Setting);
    let names: *mut [[u16; 256]; 2] = (resize(
        null_mut::<c_void>(),
        (size_of::<[[u16; 256]; 2]>() * (n as usize)),
    ) as *mut [[u16; 256]; 2]);
    let changes: *mut Json = node(OBJECT);
    let defaults: *mut Json = node(OBJECT);
    let mixed: *mut Json = node(OBJECT);
    {
        let mut i: i32 = 0;
        while i < count(fields) {
            {
                let m: *mut Json = at(fields, i);
                wide(
                    (names.offset(i as isize) as *mut [u16; 256]).offset(0isize) as *mut u16,
                    256,
                    text(m, c"page".as_ptr().cast_mut()),
                );
                wide(
                    (names.offset(i as isize) as *mut [u16; 256]).offset(1isize) as *mut u16,
                    256,
                    text(m, c"label".as_ptr().cast_mut()),
                );
                (*f.offset(i as isize)) = Setting {
                    page: (names.offset(i as isize) as *mut [u16; 256]).offset(0isize) as *mut u16,
                    path: (*m).key,
                    label: (names.offset(i as isize) as *mut [u16; 256]).offset(1isize) as *mut u16,
                    type_: num(m, c"type".as_ptr().cast_mut()) as i32,
                    initial: 0.0f64,
                    min: num(m, c"min".as_ptr().cast_mut()),
                    max: num(m, c"max".as_ptr().cast_mut()),
                    options: null_mut::<i8>(),
                    items: get(m, c"items".as_ptr().cast_mut()),
                };
                assign_property(
                    defaults,
                    (*m).key,
                    copy(get(m, c"value".as_ptr().cast_mut())),
                );
                if flag(m, c"mixed".as_ptr().cast_mut()) {
                    setbool(mixed, (*m).key, true);
                }
            }
            i += 1;
        }
    }
    let mut title: [u16; 100] = [0; 100];
    swprintf(
        &raw mut title as *mut u16,
        (((size_of::<[u16; 100]>() / size_of::<u16>()) as i32) as usize),
        wide_ptr!("Object Specification (%d selected)"),
        selection_count(),
    );
    let mut ui: Inspector = Inspector {
        title: &raw mut title as *mut u16,
        target: changes,
        fields: f,
        count: n,
        defaults: defaults,
        mixed: mixed,
        preview_fields: fields,
        ..Default::default()
    };
    if (inspect_settings(&raw mut ui) as i32) != 0 && !apply_edits(fields, changes) {
        notice(wide_ptr!(
            "One or more objects cannot accept these settings. The selection is unchanged."
        ));
    }
    drop(defaults);
    drop(changes);
    drop(mixed);
    drop(fields);
    free(f as *mut c_void);
    free(names as *mut c_void);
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
