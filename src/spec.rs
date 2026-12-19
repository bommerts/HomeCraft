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
    if dialog.fields.is_null()
        || dialog.target.is_null()
        || dialog.count <= 0
        || dialog.count.checked_add(MAX_TEXTURE_FIELDS).is_none()
    {
        return false;
    }
    // SAFETY: the ABI lends count initialized fields. Copy before adding
    // choices so the caller's descriptors never point into this dialog.
    let mut fields =
        unsafe { std::slice::from_raw_parts(dialog.fields, dialog.count as usize) }.to_vec();
    let lookup = unsafe { SurfaceLookup::active(plan()) };
    let choices = surface_choices(
        lookup.library,
        unsafe { PlanRef::from_raw(app().catalog.get()) },
        lookup.plan,
    );
    let mut slots = Vec::new();
    for field in &mut fields {
        if field.path.is_null() {
            return false;
        }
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

unsafe fn store_string(o: *mut Json, key: *mut i8, s: *mut u16) {
    let mut buf: [i8; 1024] = [0; 1024];
    if (WideCharToMultiByte(
        65001u32,
        0u32,
        s,
        -1i32,
        &raw mut buf as *mut i8,
        (size_of::<[i8; 1024]>() as i32),
        null_mut::<i8>(),
        null_mut::<i32>(),
    ) != 0)
    {
        setstr(o, key, &raw mut buf as *mut i8);
    }
}

unsafe fn effective(ui: *mut Inspector, f: *mut Setting) -> *mut Json {
    let mut v0: *mut Json = property((*ui).target, (*f).path);
    if v0.is_null() {
        v0 = property((*ui).defaults, (*f).path);
    }
    if !v0.is_null() {
        return copy(v0);
    }
    if (*f).type_ == LABEL || (*f).type_ == HEX_COLOR {
        return string_value(if !(*f).options.is_null() {
            (*f).options
        } else {
            c"".as_ptr().cast_mut()
        });
    }
    if (*f).type_ == CHOICE {
        if !(*f).items.is_null() && !(*f).options.is_null() {
            return string_value((*f).options);
        }
        let mut key: [i8; 512] = [0; 512];
        let mut label: [u16; 256] = [0; 256];
        return string_value(
            (if ((Choices::for_setting(&*f).write((*f).initial as i32, &mut key, &mut label)
                as i32)
                != 0)
            {
                (&raw mut key as *mut i8)
            } else {
                c"".as_ptr().cast_mut()
            }),
        );
    }
    let result: *mut Json = node(if (*f).type_ == CHECK_BOX {
        J_BOOL
    } else {
        NUMBER
    });
    (*result).number = (*f).initial;
    return result;
}

unsafe fn different(a: *mut Json, b: *mut Json) -> bool {
    return a.is_null()
        || b.is_null()
        || (*a).kind != (*b).kind
        || !(strcmp(str(a), str(b)) == 0)
        || fabs((*a).number - (*b).number) > 1e-08f64;
}

unsafe fn shareable(f: *mut Setting) -> bool {
    let mut actions: [*mut i8; 5] = [
        c"_editBody".as_ptr().cast_mut(),
        c"wire".as_ptr().cast_mut(),
        c"saveDefault".as_ptr().cast_mut(),
        c"_roomMoldings".as_ptr().cast_mut(),
        c"_roomCovers".as_ptr().cast_mut(),
    ];
    if (*f).type_ == READ_FIELD || (*f).type_ == ACTION_FIELD {
        return false;
    }
    {
        let mut k: i32 = 0;
        while (k < ((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32)) {
            if strcmp((*f).path, actions[k as usize]) == 0 {
                return false;
            }
            k += 1;
        }
    }
    return true;
}

unsafe fn choices(f: *mut Setting) -> *mut Json {
    let items: *mut Json = node(ARRAY);
    let mut label: [u16; 256] = [0; 256];
    let mut key: [i8; 512] = [0; 512];
    {
        let mut i: i32 = 0;
        while (i < 4096 && (Choices::for_setting(&*f).write(i, &mut key, &mut label) as i32) != 0) {
            {
                let it: *mut Json = push(items, node(OBJECT));
                setstr(it, c"id".as_ptr().cast_mut(), &raw mut key as *mut i8);
                store_string(it, c"label".as_ptr().cast_mut(), &raw mut label as *mut u16);
            }
            i += 1;
        }
    }
    return items;
}

unsafe fn collect_first(ui: *mut Inspector, fields: *mut Json) {
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*ui).count {
            {
                let f: *mut Setting = (*ui).fields.offset(i as isize);
                if !shareable(f) || !get(fields, (*f).path).is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let m: *mut Json = put(fields, (*f).path, node(OBJECT));
                store_string(m, c"page".as_ptr().cast_mut(), (*f).page);
                store_string(m, c"label".as_ptr().cast_mut(), (*f).label);
                setnum(m, c"type".as_ptr().cast_mut(), (*f).type_ as f64);
                setnum(m, c"initial".as_ptr().cast_mut(), (*f).initial);
                setnum(m, c"min".as_ptr().cast_mut(), (*f).min);
                setnum(m, c"max".as_ptr().cast_mut(), (*f).max);
                put(m, c"value".as_ptr().cast_mut(), effective(ui, f));
                if (*f).type_ == CHOICE {
                    put(m, c"items".as_ptr().cast_mut(), choices(f));
                }
            }
            i += 1;
        }
    }
}

unsafe fn matching(ui: *mut Inspector, m: *mut Json) -> *mut Setting {
    let mut label: [u16; 256] = [0; 256];
    write_wide(&mut label, PlanRef::from_raw(m).text(c"label"));
    {
        let mut i: i32 = 0;
        while i < (*ui).count {
            {
                let f: *mut Setting = (*ui).fields.offset(i as isize);
                if strcmp((*m).key, (*f).path) == 0
                    && (*f).type_ == (num(m, c"type".as_ptr().cast_mut()) as i32)
                    && wcscmp((*f).label, &raw mut label as *mut u16) == 0
                {
                    return f;
                }
            }
            i += 1;
        }
    }
    return null_mut::<Setting>();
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

unsafe fn common_choices(items: *mut Json, field0: *mut Setting) -> bool {
    let owned: *mut Json = if !(*field0).items.is_null() {
        null_mut::<Json>()
    } else {
        choices(field0)
    };
    let other: *mut Json = if !owned.is_null() {
        owned
    } else {
        (*field0).items
    };
    let result = intersect_choices(PlanEdit::from_raw(items), PlanRef::from_raw(other));
    drop(owned);
    result
}

unsafe fn intersect(m: *mut Json, ui: *mut Inspector) -> bool {
    let f: *mut Setting = matching(ui, m);
    if f.is_null() {
        return false;
    }
    if !flag(m, c"mixed".as_ptr().cast_mut()) {
        let val: *mut Json = effective(ui, f);
        if different(get(m, c"value".as_ptr().cast_mut()), val) {
            setbool(m, c"mixed".as_ptr().cast_mut(), true);
        }
        drop(val);
    }
    if (*f).min < (*f).max {
        let lo: f64 = num(m, c"min".as_ptr().cast_mut());
        let hi: f64 = num(m, c"max".as_ptr().cast_mut());
        if lo < hi && ((*f).min >= hi || (*f).max <= lo) {
            return false;
        }
        setnum(
            m,
            c"min".as_ptr().cast_mut(),
            if lo < hi {
                fmax(lo, (*f).min)
            } else {
                (*f).min
            },
        );
        setnum(
            m,
            c"max".as_ptr().cast_mut(),
            if lo < hi {
                fmin(hi, (*f).max)
            } else {
                (*f).max
            },
        );
    }
    return (*f).type_ != CHOICE
        || (common_choices(get(m, c"items".as_ptr().cast_mut()), f) as i32) != 0;
}

#[no_mangle]
pub unsafe extern "C" fn visit_fields(ui: *mut Inspector) -> bool {
    let Some(pass) = current_visit() else {
        return false;
    };
    if ui.is_null() || pass.failed.get() || pass.visited.replace(true) {
        return false;
    }
    if !pass.changes.is_null() {
        {
            let mut i: i32 = 0;
            'cycle1: while i < count(pass.changes) {
                {
                    let change: *mut Json = at(pass.changes, i);
                    if strcmp((*change).key, c"$layer".as_ptr().cast_mut()) == 0 {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    let m: *mut Json = get(pass.fields, (*change).key);
                    if m.is_null()
                        || matching(ui, m).is_null()
                        || !assign_property((*ui).target, (*change).key, copy(change))
                    {
                        pass.failed.set(true);
                        return false;
                    }
                }
                i += 1;
            }
        }
        return true;
    }
    if pass.first.get() {
        collect_first(ui, pass.fields);
    } else {
        {
            let mut i: i32 = count(pass.fields) - 1;
            while i >= 0 {
                if !intersect(at(pass.fields, i), ui) {
                    remove_at(pass.fields, i);
                }
                i -= 1;
            }
        }
    }
    return false;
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
                if !legal(get(fields, (*change).key), change) {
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
                if !legal(get(fields, (*change).key), change) {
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

unsafe fn legal(m: *mut Json, change: *mut Json) -> bool {
    if m.is_null() {
        return false;
    }
    let type_: i32 = num(m, c"type".as_ptr().cast_mut()) as i32;
    if type_ == CHOICE {
        return (*change).kind == STRING
            && !find_id(get(m, c"items".as_ptr().cast_mut()), str(change)).is_null();
    }
    if type_ == CHECK_BOX {
        return (*change).kind == J_BOOL;
    }
    if type_ == LABEL || type_ == HEX_COLOR {
        if (*change).kind != STRING || strlen(str(change)) >= 4096usize {
            return false;
        }
        return setting_value(PlanRef::from_raw(change).as_text(), type_, FEET, 0.0, 0.0).is_some();
    }
    let lo: f64 = num(m, c"min".as_ptr().cast_mut());
    let hi: f64 = num(m, c"max".as_ptr().cast_mut());
    let x: f64 = (*change).number
        * (if type_ == DEGREES {
            (180.0f64 / 3.141592653589793f64)
        } else {
            1.0f64
        });
    return ((*change).kind == NUMBER
        && fpclassify(2, 1, -1i32, -2i32, 0, x as f64) <= 0
        && fabs(x) <= 10000000.0f64
        && (type_ != INTEGER || floor(x) == x)
        && (type_ != POSITIVE || x > 0.0f64)
        && (lo >= hi || (x >= lo - 1e-09f64 && x <= hi + 1e-09f64)));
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
    let saved = EditorSnapshot::save();
    let original: *mut Json = plan();
    let trial: *mut Json = copy(original);
    let curves: *mut Json = node(OBJECT);
    {
        let value = trial;
        app().doc.update(|mut state| {
            state.plan = value;
            state
        });
    };
    {
        let value = null_mut::<Json>();
        app().doc.update(|mut state| {
            state.schedule_cache = value;
            state
        });
    };
    {
        let value = null_mut::<TerrainCache>();
        app().doc.update(|mut state| {
            state.terrain_cache = value;
            state
        });
    };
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
        free_faces(app().faces.as_ptr());
        drop(curves);
        drop(trial);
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
                if (*curve as i32) != 0 && !get(curves, curve).is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if (*curve) != 0 {
                    setbool(curves, curve, true);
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
    drop(curves);
    free_faces(app().faces.as_ptr());
    drop(app().doc.get().schedule_cache);
    std::mem::drop(saved);
    if pass.failed.get() {
        drop(trial);
        return null_mut::<Json>();
    }
    return trial;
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
                if legal(get(fields, (*item).key), item) {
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
                if !legal(get(fields, (*item).key), item) {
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
