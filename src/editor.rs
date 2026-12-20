use crate::*;
use std::ffi::{CStr, CString};

thread_local! {
    static ASKING_HEIGHT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Recover the active floor by identity after sorting. Check selection
/// identities against the surviving rows and the transient room list.
fn reconcile_edit(editor: &App, drawing: PlanRef<'_>, rooms: PlanRef<'_>, active: *mut Json) {
    if let Some(index) = drawing.field(c"levels").child_index(active) {
        editor.level.set(index);
    }
    let tags = rooms.field(c"roomTags");
    let lost = |id| stored_location(drawing, id).is_none() && tags.child_index(id).is_none();
    if !editor.sel.get().is_null() && lost(editor.sel.get()) {
        editor.clear_selection();
        return;
    }
    for j in (0..editor.secondary_count()).rev() {
        if lost(editor.others.as_array_of_cells()[j].get()) {
            editor.remove_secondary(j);
        }
    }
}

/// # Safety
/// The native host must supply a live editor and exclusively editable
/// drawing. Finish every drawing borrow before invoking another callback.
pub unsafe fn publish_edit(ok: bool) {
    if !on_editor_thread() || spec_result(ok) || ASKING_HEIGHT.get() {
        return;
    }
    let label = app().action.get();
    if ok {
        match scoped_value(&ASKING_HEIGHT, true, || unsafe { confirm_floor_height() }) {
            HeightDecision::Continue => {}
            HeightDecision::Superseded => return,
            HeightDecision::Cancel => {
                unsafe { travel(app().doc.as_ptr(), 0) };
                app().clear_selection();
                unsafe { refresh() };
                return;
            }
        }
    }
    let active = unsafe { PlanRef::from_raw(plan()) }
        .field(c"levels")
        .at(app().level.get())
        .as_ptr()
        .cast_mut();
    if !ok || !unsafe { commit_labeled(app().doc.as_ptr(), fixed_cstr(&label)) } {
        if !ok {
            unsafe { travel(app().doc.as_ptr(), 0) };
        }
        let error = app().doc.get().edit_error;
        let message = if ok && !error.is_null() {
            // The commit routine supplies terminated static UTF-16 text.
            error
        } else {
            wide_ptr!("The edit does not fit this plan. Check the dimensions, walls and openings.")
        };
        app().clear_selection();
        unsafe {
            refresh();
            notice(message);
        }
        return;
    }
    unsafe {
        reconcile_edit(
            &app(),
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(app().room_refs.get()),
            active,
        );
        clear_locked_selection();
        refresh();
    }
}

/// A control can request another refresh while its list or preview is
/// being filled. Finish the current notifications before replacing any
/// storage they might still read. Merge repeated requests in the same pass.
#[derive(Clone, Copy, PartialEq, Eq)]
enum RefreshPhase {
    Idle,
    Sending,
    Requested,
    FollowUp,
}

thread_local! {
    static REFRESH_PHASE: std::cell::Cell<RefreshPhase> = const { std::cell::Cell::new(RefreshPhase::Idle) };
}

fn refresh_passes(mut update: impl FnMut()) {
    use RefreshPhase::*;
    match REFRESH_PHASE.get() {
        Idle => scoped_value(&REFRESH_PHASE, Sending, || {
            update();
            if REFRESH_PHASE.get() == Requested {
                // One more pass catches nested requests. A control that
                // always requests refresh on fill must not recurse forever.
                REFRESH_PHASE.set(FollowUp);
                update();
            }
        }),
        Sending => REFRESH_PHASE.set(Requested),
        Requested | FollowUp => {}
    }
}

fn refresh_levels(editor: &App, drawing: PlanRef<'_>) -> DetectedFaces {
    if !editor.contains_item(editor.picked_owner.get()) {
        editor.picked_owner.set(null_mut());
    }
    let levels = drawing.field(c"levels");
    let index = editor.level.get().clamp(0, (levels.count() - 1).max(0));
    editor.level.set(index);
    let reference = editor.reference_level.get();
    let id = fixed_cstr(&reference);
    if reference[0] != 0 && (id.is_empty() || levels.find_id(id).is_null()) {
        editor.reference_level.set([0; 512]);
    }
    DetectedFaces::new(drawing, levels.at(index).id())
}

/// # Safety
/// Called by the native UI owner with a live drawing, editable preferences
/// and an owned room graph. The host may send nested Windows messages.
pub unsafe fn refresh_editor() {
    if !on_editor_thread() {
        return;
    }
    refresh_passes(|| {
        let _busy = EditorGuard::enter();
        clear_walk_world();
        invalidate_walk_map();
        // SAFETY: no native controls are filled until the editor has
        // finished replacing the current model's transient state.
        unsafe {
            sync_plan_display();
            clear_paint_hover();
            clear_room_references();
        }
        let editor = app();
        let graph = refresh_levels(&editor, unsafe { PlanRef::from_raw(plan()) });
        unsafe { replace_editor_faces(&editor, Some(graph)) };
        editor.rebuild.set(true);
        reset_wiring();
        // SAFETY: each callback sees the complete new graph. The busy
        // guard keeps commands and closing out until the pass finishes.
        unsafe {
            sync_device_placement();
            view_refresh();
            dock_refresh(true);
            update_ui();
            redraw();
        }
    })
}

#[test]
fn nested_refresh_never_retires_a_graph_while_controls_read_it() {
    let mut visits = Vec::new();
    refresh_passes(|| {
        visits.push(1);
        for _ in 0..3 {
            refresh_passes(|| panic!("nested refresh must be deferred"));
        }
        visits.push(2);
    });
    refresh_passes(|| visits.push(3));
    assert_eq!(visits, [1, 2, 1, 2, 3]);
}

pub(crate) fn grip_ends(item: PlanRef<'_>) -> Option<(V, V)> {
    if item.field(c"a").is_null() {
        member_ends(item)
    } else {
        Some((item.point(c"a"), item.point(c"b")))
    }
}

/// Identity of the drawing and floor that opened a modal tool. A reused
/// address alone cannot authorize a write after another document is loaded.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct DrawingMark {
    root: *mut Json,
    instance: u32,
    revision: u64,
    level: i32,
}

impl DrawingMark {
    pub(crate) fn capture() -> Option<Self> {
        if !on_editor_thread() {
            return None;
        }
        let editor = app();
        let doc = editor.doc.get();
        (!doc.plan.is_null()).then_some(Self {
            root: doc.plan,
            instance: doc.instance,
            revision: doc.revision,
            level: editor.level.get(),
        })
    }
    pub(crate) fn on_floor(self, level: i32) -> Self {
        Self { level, ..self }
    }
    pub(crate) fn current(self) -> bool {
        Self::capture() == Some(self)
    }
    pub(crate) fn same_drawing(self) -> bool {
        Self::capture().is_some_and(|now| {
            self.root == now.root && self.instance == now.instance && self.level == now.level
        })
    }
    pub(crate) fn matches(self, plan: PlanRef<'_>) -> bool {
        self.root == plan.as_ptr().cast_mut() && self.current()
    }
}

/// Compare the original row by identity only. Recover it from the live
/// drawing, then check for changes that did not advance undo history.
#[derive(Clone, Copy)]
pub(crate) struct DrawingRow {
    mark: DrawingMark,
    group: &'static CStr,
    identity: *mut Json,
    stamp: u64,
}

impl DrawingRow {
    pub(crate) fn capture(
        plan: PlanRef<'_>,
        group: &'static CStr,
        identity: *mut Json,
    ) -> Option<Self> {
        let mark = DrawingMark::capture()?;
        if !mark.matches(plan) {
            return None;
        }
        let item = plan.field(group).resolve_child(identity);
        (!item.is_null()).then(|| Self {
            mark,
            group,
            identity,
            stamp: item.stamp(0),
        })
    }

    /// A search may move to a specified floor. Still require the same
    /// document, revision, item and content after that transition.
    pub(crate) fn on_floor(self, level: i32) -> Self {
        Self {
            mark: self.mark.on_floor(level),
            ..self
        }
    }

    pub(crate) fn locate(self, plan: PlanRef<'_>) -> Option<i32> {
        if !self.mark.matches(plan) {
            return None;
        }
        let rows = plan.field(self.group);
        let index = rows.child_index(self.identity)?;
        (rows.at(index).stamp(0) == self.stamp).then_some(index)
    }
}

#[test]
fn edits_reject_changed_removed_or_replaced_drawing_rows() {
    with_test_editor(|| {
        let mut drawing =
            json::Owned::from_bytes(br#"{"objects":[{"id":"one"},{"id":"two"}]}"#).unwrap();
        let editor = app();
        let doc = Document {
            plan: drawing.as_mut_ptr(),
            ..editor.doc.get()
        };
        let _restore = TemporaryCell::new(&editor.doc, doc);
        let identity = drawing.view().field(c"objects").at(0).as_ptr().cast_mut();
        let row = DrawingRow::capture(drawing.view(), c"objects", identity).unwrap();
        drawing.edit().field(c"objects").swap_slots(0, 1);
        assert_eq!(row.locate(drawing.view()), Some(1));
        for other in [
            Document {
                instance: doc.instance + 1,
                ..doc
            },
            Document {
                revision: doc.revision + 1,
                ..doc
            },
        ] {
            editor.doc.set(other);
            assert_eq!(row.locate(drawing.view()), None);
        }
        editor.doc.set(doc);
        {
            let _other = TemporaryCell::new(&editor.level, editor.level.get() + 1);
            assert_eq!(row.locate(drawing.view()), None);
        }
        drawing
            .edit()
            .field(c"objects")
            .at(1)
            .set_number(c"depth", 3.);
        assert_eq!(row.locate(drawing.view()), None);
        let updated = DrawingRow::capture(drawing.view(), c"objects", identity).unwrap();
        drawing.edit().field(c"objects").remove(1);
        assert_eq!(updated.locate(drawing.view()), None);
    });
}

const SLOT_KEYS: [&CStr; 8] = [
    c"value0", c"value1", c"value2", c"value3", c"value4", c"value5", c"value6", c"value7",
];

/// Index the destination, never retain a pointer or mutable plan borrow
/// while the property inspector pumps messages.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum PropertyTarget {
    Item,
    Temporary,
    Defaults,
    Door,
    Window,
    Native(usize),
}

struct PropertyField {
    target: PropertyTarget,
    key: CString,
    label: Vec<u16>,
    kind: i32,
    changed: Option<f64>,
}

pub(crate) struct PropertyForm<'a> {
    pub(crate) title: &'a [u16],
    fields: Vec<PropertyField>,
    draft: json::Owned,
    accepted: bool,
}

fn terminated_label(text: &[u16]) -> Vec<u16> {
    let mut out: Vec<_> = text.iter().copied().take_while(|&ch| ch != 0).collect();
    out.push(0);
    out
}

fn same_value(old: PlanRef<'_>, value: PlanRef<'_>) -> bool {
    !old.is_null()
        && old.kind() == value.kind()
        && if value.kind() == STRING {
            old.as_text() == value.as_text()
        } else {
            old.scalar_number() == value.scalar_number()
        }
}

impl<'a> PropertyForm<'a> {
    pub(crate) fn new(title: &'a [u16]) -> Self {
        Self {
            title,
            fields: Vec::with_capacity(SLOT_KEYS.len()),
            draft: json::Owned::empty_object(),
            accepted: false,
        }
    }

    pub(crate) fn add(
        &mut self,
        target: PropertyTarget,
        source: PlanRef<'_>,
        key: &CStr,
        label: &[u16],
        kind: i32,
    ) {
        let Some(&slot) = SLOT_KEYS.get(self.fields.len()) else {
            return;
        };
        self.draft.edit().copy_value(slot, source.field(key));
        self.fields.push(PropertyField {
            target,
            key: key.to_owned(),
            label: terminated_label(label),
            kind,
            changed: None,
        });
    }

    /// # Safety
    /// Run on the editor thread. The optional owner remains a valid window
    /// until this synchronous modal call returns.
    pub(crate) unsafe fn show(&mut self, owner: *mut c_void) -> bool {
        self.accepted = false;
        if self.fields.is_empty() {
            return false;
        }
        let _guard = EditorGuard::enter();
        let mut title = terminated_label(self.title);
        let mut fields = Vec::with_capacity(self.fields.len());
        for (field, slot) in self.fields.iter_mut().zip(SLOT_KEYS) {
            field.changed = None;
            fields.push(Setting {
                page: wide_ptr!("General"),
                path: slot.as_ptr().cast_mut(),
                label: field.label.as_mut_ptr(),
                type_: field.kind,
                ..Setting::EMPTY
            });
        }
        let mut ui = Inspector {
            title: title.as_mut_ptr(),
            target: self.draft.as_mut_ptr(),
            fields: fields.as_mut_ptr(),
            count: fields.len() as i32,
            owner,
            ..Default::default()
        };
        // SAFETY: all entries, text and the independent draft live through
        // inspection. No mutable Rust reference to a source object escapes.
        self.accepted = unsafe { inspect_settings(&mut ui) };
        self.accepted
    }

    /// # Safety
    /// Only for a private draft which is not accessible to modal callbacks.
    /// Live drawing objects are reacquired after show returns instead.
    pub(crate) unsafe fn edit_private(mut self, target: PlanEdit<'_>) -> bool {
        if !unsafe { self.show(null_mut()) } {
            return false;
        }
        self.apply(PropertyTarget::Item, target);
        true
    }

    pub(crate) fn apply(&mut self, target: PropertyTarget, mut object: PlanEdit<'_>) {
        if !self.accepted {
            return;
        }
        for (field, slot) in self.fields.iter_mut().zip(SLOT_KEYS) {
            if field.target != target {
                continue;
            }
            let value = self.draft.view().field(slot);
            if !value.is_null() && !same_value(object.view().field(&field.key), value) {
                field.changed = Some(value.scalar_number());
                object.copy_value(&field.key, value);
            }
        }
    }
}

/// # Safety
/// The native caller supplies an initialized writable Form and lends each
/// label, key and object until the matching ask call has returned.
#[no_mangle]
pub unsafe extern "C" fn field(
    f: *mut Form,
    o: *mut Json,
    key: *mut i8,
    label: *mut u16,
    type_: i32,
) {
    if f.is_null() {
        return;
    }
    // SAFETY: only the counter and existing entries need to be initialized.
    let Ok(index) = usize::try_from(unsafe { (*f).n }) else {
        return;
    };
    if index < SLOT_KEYS.len() {
        // SAFETY: the index is in the eight-entry native array. Initialize
        // the entire slot, including the output flag, before publishing it.
        unsafe {
            (&raw mut (*f).fields[index]).write(Field {
                o,
                key,
                label,
                type_,
                ..Default::default()
            });
            (*f).n += 1;
        }
    }
}

/// # Safety
/// A valid native form, its destinations, window and terminated strings
/// must remain available through the synchronous dialog. Only this call
/// may update the destination fields until it returns.
#[no_mangle]
pub unsafe extern "C" fn ask(form: *mut Form) -> bool {
    if form.is_null() {
        return false;
    }
    // SAFETY: reject an invalid counter before accessing any fields.
    let Ok(n) = usize::try_from(unsafe { (*form).n }) else {
        return false;
    };
    if !(1..=SLOT_KEYS.len()).contains(&n) {
        return false;
    }
    // SAFETY: the title and owner belong to this synchronous native form.
    let (title, owner) = unsafe { (terminated_label(wide_units((*form).title)), (*form).owner) };
    let mut draft = PropertyForm::new(&title);
    let mut targets = Vec::with_capacity(n);
    for i in 0..n {
        // SAFETY: n is checked. Read only the caller's inputs, never the
        // unused slots or uninitialized output members of a C form.
        let (o, key, label, kind) = unsafe {
            let f = &raw mut (*form).fields[i];
            (*f).edited = false;
            ((*f).o, (*f).key, (*f).label, (*f).type_)
        };
        if key.is_null() || label.is_null() {
            return false;
        }
        // SAFETY: all three sources are borrowed only to copy this entry.
        unsafe {
            draft.add(
                PropertyTarget::Native(i),
                PlanRef::from_raw(o),
                CStr::from_ptr(key),
                wide_units(label),
                kind,
            );
        }
        targets.push(o);
    }
    // SAFETY: the caller keeps the owner's window alive while editing.
    if !unsafe { draft.show(owner) } {
        return false;
    }
    for (i, target) in targets.into_iter().enumerate() {
        // SAFETY: this call holds the sole edit of each target in turn.
        draft.apply(PropertyTarget::Native(i), unsafe {
            PlanEdit::from_raw(target)
        });
        if let Some(value) = draft.fields[i].changed {
            // SAFETY: the targets correspond one-to-one to the first n slots.
            unsafe {
                (*form).fields[i].value = value;
                (*form).fields[i].edited = true;
            }
        }
    }
    true
}

#[cfg(test)]
mod form_tests {
    use super::*;

    #[test]
    fn invalid_native_counts_cannot_escape_the_field_array() {
        for n in [i32::MIN, -1, 9, i32::MAX] {
            let mut form = Form {
                n,
                ..Default::default()
            };
            // SAFETY: no fields are present. An invalid count must be
            // rejected before inspecting pointers or opening the dialog.
            unsafe {
                field(&mut form, null_mut(), null_mut(), null_mut(), LABEL);
                assert!(!ask(&mut form));
            }
            assert_eq!(form.n, n);
        }
    }

    #[test]
    fn dialog_slots_own_their_values_and_apply_only_accepted_changes() {
        let mut model = json::Owned::empty_object();
        model.edit().set_number(c"width", 3.);
        model.edit().set_flag(c"shown", true);
        let mut props = PropertyForm::new(wide_str!("Draft"));
        props.add(
            PropertyTarget::Item,
            model.view(),
            c"width",
            wide_str!("Width"),
            DISTANCE,
        );
        props.add(
            PropertyTarget::Item,
            model.view(),
            c"shown",
            wide_str!("Show"),
            CHECK_BOX,
        );
        props.add(
            PropertyTarget::Temporary,
            model.view(),
            c"width",
            wide_str!("Preview"),
            DISTANCE,
        );
        for _ in 0..12 {
            props.add(
                PropertyTarget::Door,
                PlanRef::empty(),
                c"kind",
                wide_str!("Type"),
                LABEL,
            );
        }
        assert_eq!(props.fields.len(), 8);
        model.edit().set_number(c"width", 4.);
        assert_eq!(props.draft.view().num(c"value0"), 3.);
        props.draft.edit().set_number(c"value0", 7.);
        props.draft.edit().set_number(c"value2", 11.);
        props.apply(PropertyTarget::Item, model.edit());
        assert_eq!(model.view().num(c"width"), 4.);
        props.accepted = true;
        props.apply(PropertyTarget::Item, model.edit());
        assert_eq!(model.view().num(c"width"), 7.);
        assert!(model.view().flag(c"shown"));
        assert_eq!(props.fields[0].changed, Some(7.));
        assert_eq!(props.fields[1].changed, None);
        assert_eq!(props.fields[2].changed, None);
        let mut other = json::Owned::empty_object();
        props.apply(PropertyTarget::Temporary, other.edit());
        assert_eq!(other.view().num(c"width"), 11.);
    }
}

fn property_fields(
    command: i32,
    item: PlanRef<'_>,
    defaults: PlanRef<'_>,
    stairs: impl FnOnce() -> StairLayout,
) -> (PropertyForm<'static>, json::Owned) {
    let mut f = PropertyForm::new(wide_str!("Object Specification"));
    let mut scratch = json::Owned::empty_object();
    if command == DEFAULTS {
        f.title = wide_str!("Default Settings");
        f.add(
            PropertyTarget::Defaults,
            defaults,
            c"exteriorWallThickness",
            wide_str!("Exterior wall"),
            POSITIVE,
        );
        f.add(
            PropertyTarget::Defaults,
            defaults,
            c"interiorWallThickness",
            wide_str!("Interior wall"),
            POSITIVE,
        );
        f.add(
            PropertyTarget::Defaults,
            defaults,
            c"ceilingHeight",
            wide_str!("Ceiling height"),
            POSITIVE,
        );
        f.add(
            PropertyTarget::Defaults,
            defaults,
            c"floorThickness",
            wide_str!("Floor structure"),
            POSITIVE,
        );
        f.add(
            PropertyTarget::Door,
            defaults.field(c"door"),
            c"width",
            wide_str!("Door width"),
            POSITIVE,
        );
        f.add(
            PropertyTarget::Door,
            defaults.field(c"door"),
            c"height",
            wide_str!("Door height"),
            POSITIVE,
        );
        f.add(
            PropertyTarget::Window,
            defaults.field(c"window"),
            c"width",
            wide_str!("Window width"),
            POSITIVE,
        );
        f.add(
            PropertyTarget::Window,
            defaults.field(c"window"),
            c"height",
            wide_str!("Window height"),
            POSITIVE,
        );
    } else if command == SAVE_CAMERA {
        f.title = wide_str!("Save Camera");
        scratch.edit().set_text(c"name", c"Camera");
        f.add(
            PropertyTarget::Temporary,
            scratch.view(),
            c"name",
            wide_str!("View name"),
            LABEL,
        );
    } else if !item.field(c"wallId").is_null() {
        f.title = wide_str!("Door / Window Specification");
        f.add(
            PropertyTarget::Item,
            item,
            c"width",
            wide_str!("Width"),
            POSITIVE,
        );
        f.add(
            PropertyTarget::Item,
            item,
            c"height",
            wide_str!("Height"),
            POSITIVE,
        );
        f.add(
            PropertyTarget::Item,
            item,
            c"sill",
            wide_str!("Sill height"),
            DISTANCE,
        );
        f.add(
            PropertyTarget::Item,
            item,
            c"offset",
            wide_str!("Center from start"),
            POSITIVE,
        );
    } else if !item.field(c"a").is_null() {
        if !item.field(c"thickness").is_null() {
            f.title = wide_str!("Wall Specification");
            f.add(
                PropertyTarget::Item,
                item,
                c"thickness",
                wide_str!("Thickness"),
                POSITIVE,
            );
            f.add(
                PropertyTarget::Item,
                item,
                c"height",
                wide_str!("Height"),
                POSITIVE,
            );
        }
        if !item.field(c"depth").is_null() {
            f.add(
                PropertyTarget::Item,
                item,
                c"width",
                wide_str!("Width"),
                POSITIVE,
            );
            f.add(
                PropertyTarget::Item,
                item,
                c"depth",
                wide_str!("Depth"),
                POSITIVE,
            );
        }
        scratch
            .edit()
            .set_number(c"length", length(item.direction()));
        f.add(
            PropertyTarget::Temporary,
            scratch.view(),
            c"length",
            wide_str!("Length"),
            POSITIVE,
        );
        if !item.field(c"offset").is_null() {
            f.add(
                PropertyTarget::Item,
                item,
                c"offset",
                wide_str!("Offset"),
                DISTANCE,
            );
        }
    } else if !item.field(c"at").is_null() {
        let note: bool = !item.field(c"text").is_null();
        f.title = if note {
            wide_str!("Text Specification")
        } else {
            wide_str!("Room Specification")
        };
        f.add(
            PropertyTarget::Item,
            item,
            if note { c"text" } else { c"name" },
            if note {
                wide_str!("Text")
            } else {
                wide_str!("Room name")
            },
            LABEL,
        );
        if note {
            f.add(
                PropertyTarget::Item,
                item,
                c"size",
                wide_str!("Text size"),
                POSITIVE,
            );
        }
    } else if !item.field(c"x").is_null() {
        f.add(
            PropertyTarget::Item,
            item,
            c"label",
            wide_str!("Label"),
            LABEL,
        );
        f.add(
            PropertyTarget::Item,
            item,
            c"width",
            wide_str!("Width"),
            POSITIVE,
        );
        if !item.field(c"catalogId").is_null() {
            f.add(
                PropertyTarget::Item,
                item,
                c"depth",
                wide_str!("Depth"),
                POSITIVE,
            );
            f.add(
                PropertyTarget::Item,
                item,
                c"height",
                wide_str!("Height"),
                POSITIVE,
            );
            f.add(
                PropertyTarget::Item,
                item,
                c"elevation",
                wide_str!("Above floor"),
                DISTANCE,
            );
        } else if item.is(c"type", c"ramp") || item.is(c"type", c"landing") {
            f.title = if item.is(c"type", c"ramp") {
                wide_str!("Ramp Specification")
            } else {
                wide_str!("Landing Specification")
            };
            f.add(
                PropertyTarget::Item,
                item,
                c"length",
                wide_str!("Length"),
                POSITIVE,
            );
            scratch.edit().set_number(c"rise", stairs().rise);
            f.add(
                PropertyTarget::Temporary,
                scratch.view(),
                c"rise",
                wide_str!("Rise"),
                POSITIVE,
            );
        } else {
            f.title = wide_str!("Stair Specification");
            if item.is(c"type", c"spiral") {
                f.add(
                    PropertyTarget::Item,
                    item,
                    c"treadAngle",
                    wide_str!("Tread angle (degrees)"),
                    REAL_VALUE,
                );
            } else {
                f.add(
                    PropertyTarget::Item,
                    item,
                    c"tread",
                    wide_str!("Tread depth"),
                    POSITIVE,
                );
            }
            let stairs: StairLayout = stairs();
            scratch.edit().set_number(c"risers", stairs.risers as f64);
            scratch.edit().set_number(c"rise", stairs.rise);
            f.add(
                PropertyTarget::Temporary,
                scratch.view(),
                c"risers",
                wide_str!("Risers"),
                REAL_VALUE,
            );
            f.add(
                PropertyTarget::Temporary,
                scratch.view(),
                c"rise",
                wide_str!("Rise"),
                POSITIVE,
            );
            if !item.is(c"type", c"straight") {
                scratch.edit().set_text(
                    c"turn",
                    if item.is(c"turn", c"left") {
                        c"left"
                    } else {
                        c"right"
                    },
                );
                f.add(
                    PropertyTarget::Temporary,
                    scratch.view(),
                    c"turn",
                    wide_str!("Turn (left or right)"),
                    LABEL,
                );
                if item.is(c"type", c"spiral") || item.is(c"type", c"curved") {
                    f.add(
                        PropertyTarget::Item,
                        item,
                        c"innerRadius",
                        wide_str!("Inner radius"),
                        POSITIVE,
                    );
                } else if item.is(c"type", c"u") {
                    f.add(
                        PropertyTarget::Item,
                        item,
                        c"gap",
                        wide_str!("Gap"),
                        DISTANCE,
                    );
                } else {
                    f.add(
                        PropertyTarget::Item,
                        item,
                        c"split",
                        wide_str!("First flight risers"),
                        REAL_VALUE,
                    );
                }
            }
        }
        scratch.edit().set_number(
            c"angle",
            (item.num(c"rotation") * 180.0f64) / std::f64::consts::PI,
        );
        f.add(
            PropertyTarget::Temporary,
            scratch.view(),
            c"angle",
            wide_str!("Rotation (degrees)"),
            REAL_VALUE,
        );
        if f.fields.len() <= 6 {
            f.add(PropertyTarget::Item, item, c"x", wide_str!("X"), DISTANCE);
            f.add(PropertyTarget::Item, item, c"y", wide_str!("Y"), DISTANCE);
        }
    } else if !item.is_null() {
        f.add(
            PropertyTarget::Item,
            item,
            c"label",
            wide_str!("Label"),
            LABEL,
        );
        if !item.field(c"r").is_null() {
            f.add(
                PropertyTarget::Item,
                item,
                c"r",
                wide_str!("Radius"),
                POSITIVE,
            );
        }
        if !item.field(c"width").is_null() {
            f.add(
                PropertyTarget::Item,
                item,
                c"width",
                wide_str!("Width"),
                POSITIVE,
            );
        }
        if !item.field(c"size").is_null() {
            f.add(
                PropertyTarget::Item,
                item,
                c"size",
                wide_str!("Size"),
                POSITIVE,
            );
        }
        if !item.field(c"pitch").is_null() {
            f.add(
                PropertyTarget::Item,
                item,
                c"pitch",
                wide_str!("Rise per 12 inches"),
                REAL_VALUE,
            );
        }
    }
    (f, scratch)
}

unsafe fn properties(command: i32) {
    let editor = app();
    let _mode = TemporaryCell::new(
        &editor.spec_edit,
        command == SPEC && !editor.sel.get().is_null(),
    );
    if command == SPEC && selection_count() > 1 {
        inspect_selection();
    } else {
        single_properties(command);
    }
}

#[no_mangle]
pub unsafe extern "C" fn single_properties(command: i32) {
    if command == SPEC && !app().sel.get().is_null() && app().sel.get() == living_label() {
        let mut fields: [Setting; 2] = [
            Setting {
                page: wide_ptr!("Label"),
                path: c"dx".as_ptr().cast_mut(),
                label: wide_ptr!("Horizontal offset"),
                type_: DISTANCE,
                ..Default::default()
            },
            Setting {
                page: wide_ptr!("Label"),
                path: c"dy".as_ptr().cast_mut(),
                label: wide_ptr!("Vertical offset"),
                type_: DISTANCE,
                ..Default::default()
            },
        ];
        let mut ui: Inspector = Inspector {
            title: wide_ptr!("Living Area Label"),
            target: app().sel.get(),
            fields: &raw mut fields as *mut Setting,
            count: ((size_of::<[Setting; 2]>() / size_of::<Setting>()) as i32),
            owner: app().main.get(),
            ..Default::default()
        };
        if inspect_settings(&raw mut ui) {
            changed(true);
        }
        return;
    }
    if command == SPEC
        && !app().sel.get().is_null()
        && ((solar_specification(app().sel.get()) as i32) != 0
            || (walk_specification(app().sel.get()) as i32) != 0
            || (camera_specification(app().sel.get()) as i32) != 0
            || edit_plan_schedule(app().sel.get())
            || (dim_specification(app().sel.get()) as i32) != 0
            || (note_spec(app().sel.get()) as i32) != 0
            || (cad_specification(app().sel.get()) as i32) != 0
            || (plant_specification(app().sel.get()) as i32) != 0
            || (site_specification(app().sel.get()) as i32) != 0
            || (mep_specification(app().sel.get()) as i32) != 0
            || (electrical_specification(app().sel.get()) as i32) != 0
            || (trim_specification(app().sel.get()) as i32) != 0
            || (corner_specification(app().sel.get()) as i32) != 0
            || (fixture_specification(app().sel.get()) as i32) != 0
            || edit_cabinet(app().sel.get())
            || edit_counter(app().sel.get())
            || (frame_specification(app().sel.get()) as i32) != 0
            || (deck_specification(app().sel.get()) as i32) != 0
            || (stair_specification(app().sel.get()) as i32) != 0
            || (wall_specification(app().sel.get()) as i32) != 0
            || (opening_specification(app().sel.get()) as i32) != 0
            || (room_specification(app().sel.get(), -1i32) as i32) != 0
            || (foundation_specification(app().sel.get()) as i32) != 0
            || (roof_specification(app().sel.get()) as i32) != 0
            || (structure_spec(app().sel.get()) as i32) != 0)
    {
        return;
    }
    let o = app().sel.get();
    let p = plan();
    let (mut f, mut scratch) = property_fields(
        command,
        PlanRef::from_raw(o),
        PlanRef::from_raw(settings(p)),
        || stair_layout(p, o, None, null_mut()),
    );
    if !f.show(null_mut()) || p != plan() || (command == SPEC && app().sel.get() != o) {
        return;
    }
    f.apply(PropertyTarget::Temporary, scratch.edit());
    if command == DEFAULTS {
        let current = settings(p);
        f.apply(PropertyTarget::Defaults, PlanEdit::from_raw(current));
        let mut settings = PlanEdit::from_raw(current);
        f.apply(PropertyTarget::Door, settings.field(c"door"));
        f.apply(PropertyTarget::Window, settings.field(c"window"));
    } else if command != SAVE_CAMERA {
        f.apply(PropertyTarget::Item, PlanEdit::from_raw(o));
    }
    let mut ok: bool = true;
    if command == SAVE_CAMERA {
        let pose = unsafe { CapturedView::capture() };
        let mut drawing = unsafe { PlanEdit::from_raw(p) };
        let mut cam = drawing.append_entity(c"cameras", None);
        cam.set_text(c"name", scratch.view().text(c"name"));
        pose.write_to(cam);
    } else if command == SPEC {
        let values = scratch.view();
        if !values.field(c"turn").is_null() {
            let turn = values.text(c"turn").to_bytes();
            if turn.eq_ignore_ascii_case(b"left") {
                PlanEdit::from_raw(o).set_text(c"turn", c"left");
            } else if turn.eq_ignore_ascii_case(b"right") {
                PlanEdit::from_raw(o).set_text(c"turn", c"right");
            } else {
                ok = false;
            }
        }
        for field in &f.fields {
            if field.target == PropertyTarget::Temporary
                && matches!(field.key.to_bytes(), b"rise" | b"risers")
            {
                if let Some(number) = field.changed {
                    PlanEdit::from_raw(o).set_number(&field.key, number);
                }
            }
        }
        if (!get(o, c"risers".as_ptr().cast_mut()).is_null()
            && num(o, c"risers".as_ptr().cast_mut())
                != (stair_layout(p, o, None, null_mut::<c_void>()).risers as f64))
        {
            ok = false;
        }
        if !get(o, c"wallId".as_ptr().cast_mut()).is_null() {
            let item = PlanRef::from_raw(o);
            let w = PlanRef::from_raw(p)
                .field(c"walls")
                .find_id(item.text(c"wallId"))
                .as_ptr()
                .cast_mut();
            let offset = item.num(c"offset");
            ok = position_saved_opening(PlanEdit::from_raw(p), w, o, offset);
        }
        if !values.field(c"length").is_null() {
            let end: V = along(o, values.num(c"length"));
            if !get(o, c"thickness".as_ptr().cast_mut()).is_null() {
                let start = PlanRef::from_raw(o).point(c"a");
                ok = reposition_wall(
                    PlanEdit::from_raw(p),
                    PlanRef::from_raw(scene_library().data),
                    o,
                    start,
                    end,
                );
            } else {
                setpt(o, c"b".as_ptr().cast_mut(), end);
            }
        }
        if !values.field(c"angle").is_null() {
            PlanEdit::from_raw(o).set_number(
                c"rotation",
                (values.num(c"angle") * 3.141592653589793f64) / 180.0f64,
            );
        }
        if !get(o, c"risers".as_ptr().cast_mut()).is_null()
            && (num(o, c"risers".as_ptr().cast_mut()) < 2.0f64
                || num(o, c"risers".as_ptr().cast_mut()) > 512.0f64
                || floor(num(o, c"risers".as_ptr().cast_mut()))
                    != num(o, c"risers".as_ptr().cast_mut()))
        {
            ok = false;
        }
    }
    changed(ok);
}

/// A move calculated from immutable geometry. No endpoint, host or
/// framing reference crosses the edit of the item that supplied it.
pub(crate) enum ItemShift {
    Member(V, V),
    End(Box<MemberRecord>),
    Line {
        a: V,
        b: V,
        up: Option<V>,
        normal: Option<V>,
        mid: Option<V>,
    },
    Wall(V, V),
    Region(Option<(f64, f64)>),
    Opening(OpeningPosition),
    Detach,
    Body,
}

impl ItemShift {
    pub(crate) fn resolve(
        drawing: PlanRef<'_>,
        item: PlanRef<'_>,
        delta: V,
        handle: i32,
        dest: V,
    ) -> Option<Self> {
        if item.is_null() {
            return None;
        }
        if let Some((first, last)) = member_ends(item) {
            return if handle == 0 {
                Some(Self::Member(add(first, delta), add(last, delta)))
            } else {
                let change = FrameMember::read(drawing, item)?.move_end(handle == 1, dest)?;
                Some(Self::End(Box::new(change)))
            };
        }
        if item.has(c"a") {
            let (a, b) = (item.point(c"a"), item.point(c"b"));
            let (a, b) = match handle {
                1 => (dest, b),
                2 => (a, dest),
                _ => (add(a, delta), add(b, delta)),
            };
            let tilted = handle != 0 && item.has(c"depth") && item.has(c"up");
            let raised = item.has(c"n") && item.has(c"top");
            if (tilted || raised) && dist(a, b) < 1. {
                return None;
            }
            let orient = |flipped| mul(perp(unit(sub(b, a))), if flipped { -1. } else { 1. });
            let up = tilted.then(|| orient(dot(item.point(c"up"), perp(item.direction())) < 0.));
            let normal = raised.then(|| orient(cross(item.direction(), item.point(c"n")) < 0.));
            if !raised && item.has(c"thickness") {
                return Some(Self::Wall(a, b));
            }
            let mid = (!raised && handle == 0).then_some(delta);
            return Some(Self::Line {
                a,
                b,
                up,
                normal,
                mid,
            });
        }
        if !item.has(c"wallId") {
            return Some(Self::Body);
        }
        if item.has(c"at") {
            return Some(Self::Detach);
        }
        let wall = drawing.field(c"walls").find_id(item.text(c"wallId"));
        if wall.is_null() {
            return None;
        }
        let along = dot(delta, unit(wall.direction()));
        if item.has(c"s0") {
            if item.flag(c"full") {
                return Some(Self::Region(None));
            }
            let (a, b) = (item.num(c"s0"), item.num(c"s1"));
            let travel = clamp(along, fmin(0., -a), fmax(0., length(wall.direction()) - b));
            return Some(Self::Region(Some((a + travel, b + travel))));
        }
        let pos = item.num(c"offset");
        let (a, b) = wall_stretch_at(drawing, wall, pos);
        let desired = clamp(pos + along, a + 1e-6, b - 1e-6);
        opening_position(drawing, wall, item, desired).map(Self::Opening)
    }

    /// Wall motion and general transforms need their parent drawing.
    /// Only changes confined to this single row can be applied here.
    pub(crate) fn apply(self, mut item: PlanEdit<'_>) -> bool {
        match self {
            Self::Member(a, b) => set_member_ends(item, a, b),
            Self::End(change) => change.update(item),
            Self::Line {
                a,
                b,
                up,
                normal,
                mid,
            } => {
                if let Some(dir) = up {
                    item.set_point(c"up", dir);
                }
                if let Some(dir) = normal {
                    item.set_point(c"n", dir);
                }
                if let Some(delta) = mid {
                    let mut points = item.field(c"mid");
                    for i in 0..points.view().count() {
                        let mut point = points.at(i);
                        point.set_xy(add(point.view().xy(), delta));
                    }
                }
                item.set_point(c"a", a);
                item.set_point(c"b", b);
                if normal.is_some() {
                    item.unset(c"wallId");
                }
            }
            Self::Region(Some((a, b))) => {
                item.set_number(c"s0", a);
                item.set_number(c"s1", b);
            }
            Self::Region(None) => {}
            Self::Opening(position) => position.apply(item),
            Self::Body | Self::Wall(..) | Self::Detach => return false,
        }
        true
    }
}

pub(crate) fn shift_living_label(mut label: PlanEdit<'_>, delta: V) {
    for (key, value) in [(c"dx", delta.x), (c"dy", delta.y)] {
        label.set_number(key, label.view().num(key) + value);
    }
}

/// # Safety
/// Supply a live editable item on the editor thread. Detached preview
/// items are allowed. Geometry queries finish before the item or its
/// parent drawing is edited, including when a preview is materialized.
#[no_mangle]
pub unsafe extern "C" fn translate(mut o: *mut Json, delta: V, handle: i32, dest: V) -> bool {
    if !on_editor_thread() || o.is_null() {
        return false;
    }
    if o == unsafe { living_label() } {
        shift_living_label(unsafe { PlanEdit::from_raw(o) }, delta);
        return true;
    }
    let (drawing, row, library) = unsafe {
        (
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(o),
            PlanRef::from_raw(scene_library().data),
        )
    };
    if row.has(c"position") && row.has(c"target") {
        let Some(change) =
            CameraMove::between(row, handle, sub(dest, delta), dest, app().drag_shift.get())
        else {
            return false;
        };
        unsafe { change.commit(o) };
        return true;
    }
    if row.has(c"from") && row.has(c"to") && drawing.field(c"wires").child_index(o).is_some() {
        let Some(bow) = wire_bow(library, drawing, row, dest) else {
            return false;
        };
        unsafe { PlanEdit::from_raw(o) }.set_number(c"bow", bow);
        return true;
    }
    if row.has(c"a") && row.has(c"offset") && drawing.field(c"dimensions").child_index(o).is_some()
    {
        return unsafe { move_dimension(o, handle, delta, dest) };
    }
    if handle >= 100 {
        return unsafe { edit_ring_vertex(o, handle, dest) };
    }
    if o == app().preview_member.get() {
        if !selected(o) || !unsafe { resolve_frame_edit() } {
            return false;
        }
        o = app().sel.get();
    }
    // Materializing a framing preview may have replaced the old row.
    let (drawing, item) = unsafe { (PlanRef::from_raw(plan()), PlanRef::from_raw(o)) };
    match ItemShift::resolve(drawing, item, delta, handle, dest) {
        None => return false,
        Some(ItemShift::Wall(a, b)) => {
            return reposition_wall(unsafe { PlanEdit::from_raw(plan()) }, library, o, a, b)
        }
        Some(ItemShift::Detach) => {
            unsafe { PlanEdit::from_raw(o) }.unset(c"wallId");
            unsafe { translate_body(o, delta) };
            return true;
        }
        Some(ItemShift::Body) => {}
        Some(change) => return change.apply(unsafe { PlanEdit::from_raw(o) }),
    }
    if (delta.x != 0. || delta.y != 0.) && unsafe { automatic_room(o) } {
        o = unsafe { stored_room(room_index(o)) };
        if o.is_null() {
            return false;
        }
    }
    let (drawing, item) = unsafe { (PlanRef::from_raw(plan()), PlanRef::from_raw(o)) };
    if item.has(c"at")
        && drawing
            .field(c"roomTags")
            .find_id(item.id())
            .same_node(item)
    {
        // SAFETY: measure with the plan unchanged, then end all reads before editing.
        let change = unsafe { room_label_move(item, delta) };
        change.apply(unsafe { PlanEdit::from_raw(o) });
        return true;
    }
    if item.has(c"baseA") && item.has(c"outline") {
        let t = Transform {
            delta,
            ..Default::default()
        };
        unsafe {
            mark_plane(plan(), o);
            transform_roof_children(o, t);
        }
    }
    unsafe { translate_body(o, delta) };
    true
}

#[test]
fn moving_a_profile_preserves_its_side_and_rejects_a_collapsed_edge() {
    let mut edge = json::Owned::from_bytes(
        br#"{"a":{"x":0,"y":0},"b":{"x":10,"y":0},"n":{"x":0,"y":-1},"top":1,"wallId":"host"}"#,
    )
    .unwrap();
    let drag = |point| ItemShift::resolve(PlanRef::empty(), edge.view(), V::default(), 2, point);
    assert!(drag(v(0.3, 0.)).is_none());
    let shift = drag(v(0., 10.)).unwrap();
    assert!(edge.view().has(c"wallId"));
    assert!(shift.apply(edge.edit()));
    assert!(!edge.view().has(c"wallId"));
    assert_eq!(edge.view().point(c"n").x, 1.);
    assert_eq!(edge.view().point(c"b").y, 10.);
}

#[test]
fn host_limits_are_applied_before_mutating_a_wall_region() {
    let mut item = json::Owned::from_bytes(br#"{"wallId":"w","s0":3,"s1":8}"#).unwrap();
    let shift = {
        let plan = json::Owned::from_bytes(
            br#"{"walls":[{"id":"w","a":{"x":0,"y":0},"b":{"x":10,"y":0}}]}"#,
        )
        .unwrap();
        ItemShift::resolve(plan.view(), item.view(), v(999., 0.), 0, V::default()).unwrap()
    };
    assert!(shift.apply(item.edit()));
    assert_eq!(item.view().num(c"s0"), 5.);
    assert_eq!(item.view().num(c"s1"), 10.);
    assert!(
        ItemShift::resolve(PlanRef::empty(), item.view(), V::default(), 0, V::default()).is_none()
    );
}

#[no_mangle]
pub extern "C" fn selected(o: *mut Json) -> bool {
    if !editor_available() {
        return false;
    }
    app().contains_item(o)
}

#[no_mangle]
pub unsafe extern "C" fn toggle_selection(o: *mut Json) -> bool {
    let editor = app();
    editor.context_selection.set(false);
    editor.dim_extensions.set(false);
    if o.is_null() {
        return false;
    }
    if editor.sel.get().is_null() {
        select_one(o);
        return true;
    }
    editor.toggle_item(o)
}

#[test]
fn toggling_preserves_order_and_clears_unused_slots() {
    let [a, b, c, d] = [1, 2, 3, 4].map(std::ptr::without_provenance_mut::<Json>);
    let editor = app();
    editor.sel.set(a);
    editor.others_count.set(4095);
    assert!(!editor.toggle_item(d));
    editor.others_count.set(0);
    assert!(editor.toggle_item(b));
    assert!(editor.toggle_item(c));
    assert!(editor.toggle_item(b));
    assert_eq!(selected_at(1), c);
    assert!(editor.others.as_array_of_cells()[1].get().is_null());
    assert!(editor.toggle_item(d));
    assert!(editor.toggle_item(a));
    assert_eq!(
        (selected_at(0), selected_at(1), selection_count()),
        (d, c, 2)
    );
    assert!(editor.toggle_item(d));
    assert!(editor.toggle_item(c));
    assert!(editor.sel.get().is_null() && selection_count() == 0);
}

unsafe fn move_selection(delta: V, turn: bool) -> bool {
    let b: Bounds = selection_bounds();
    return (b.valid as i32) != 0
        && (transform_selection(
            delta,
            if (turn as i32) != 0 {
                (3.141592653589793f64 / 2.0f64)
            } else {
                0.0f64
            },
            mul(add(b.lo, b.hi), 0.5f64),
            false,
        ) as i32)
            != 0;
}

#[no_mangle]
pub unsafe extern "C" fn edit_command(command: i32) {
    if !on_editor_thread() {
        return;
    }
    if matches!(command, DELETE_ITEM | CUT) && unsafe { removal_blocked() } {
        status();
        return;
    }
    if (command == DELETE_ITEM || command == CUT) && !resolve_frame_edit() {
        changed(false);
        return;
    }
    let mut o: *mut Json = app().sel.get();
    let p: *mut Json = plan();
    let mut ok: bool = true;
    'cases2: {
        match command {
            CAD_TERRAIN | SITE_BUILD | SITE_SETUP | SITE_CLEAR | SITE_UNDO_POINT => {
                if !unsafe { edit_terrain(command) } {
                    return;
                }
            }
            CAD_WALLS => {
                if !convert_cad_walls() {
                    return;
                }
            }
            SPEC | DEFAULTS | SAVE_CAMERA => {
                properties(command);
                return;
            }
            SELECT_ALL => {
                set_tool(SELECT_TOOL);
                select_region(
                    v(-100000000.0f64, -100000000.0f64),
                    v(100000000.0f64, 100000000.0f64),
                );
                return;
            }
            CUT | COPY_ITEM => {
                if !CopyAccess::capture().allows(command) {
                    return;
                }
                if !copy_selection(command == CUT) {
                    return;
                }
                if command == COPY_ITEM {
                    update_ui();
                    return;
                }
                erase_selection();
            }
            PASTE => {
                if !app().clipboard.get().is_null() {
                    if app().view.get() != PLAN_VIEW {
                        show_view(PLAN_VIEW);
                    }
                    edit_mode(POSITION_PASTE);
                }
                return;
            }
            DELETE_ITEM => {
                if o.is_null() {
                    return;
                }
                if selected(get(p, c"foundation".as_ptr().cast_mut())) {
                    delete_foundation(true);
                    return;
                }
                erase_selection();
            }
            ROTATE_ITEM => {
                if !can_rotate_items() {
                    return;
                }
                ok = move_selection(v(0.0f64, 0.0f64), true);
            }
            MIRROR => {
                if get(o, c"catalogId".as_ptr().cast_mut()).is_null() {
                    return;
                }
                setbool(
                    o,
                    c"mirrored".as_ptr().cast_mut(),
                    !flag(o, c"mirrored".as_ptr().cast_mut()),
                );
            }
            REVERSE_WALL | ROOM_BOUNDARY | HINGE | SWING => {
                let key = match command {
                    REVERSE_WALL => c"reverseLayers",
                    ROOM_BOUNDARY => c"noRoomDef",
                    HINGE => c"hingeAtB",
                    _ => c"swingRight",
                };
                let wall: bool = command == REVERSE_WALL || command == ROOM_BOUNDARY;
                let mut edited: bool = false;
                {
                    let mut i: i32 = 0;
                    'cycle3: while i < selection_count() {
                        {
                            let target: *mut Json = selected_at(i);
                            if item_locked(target) {
                                {
                                    i += 1;
                                    continue 'cycle3;
                                }
                            }
                            if (if (wall as i32) != 0 {
                                ((get(target, c"a".as_ptr().cast_mut()).is_null()
                                    || get(target, c"thickness".as_ptr().cast_mut()).is_null()
                                    || !get(target, c"n".as_ptr().cast_mut()).is_null())
                                    as i32)
                            } else {
                                (!is(
                                    target,
                                    c"kind".as_ptr().cast_mut(),
                                    c"door".as_ptr().cast_mut(),
                                ) as i32)
                            }) != 0
                            {
                                {
                                    i += 1;
                                    continue 'cycle3;
                                }
                            }
                            if command == REVERSE_WALL && !has_wall_layers(p, target) {
                                {
                                    i += 1;
                                    continue 'cycle3;
                                }
                            }
                            if wall {
                                let mut wall = PlanEdit::from_raw(target);
                                wall.set_flag(key, !wall.view().flag(key));
                            } else {
                                reverse_opening(PlanEdit::from_raw(target), key, true);
                            }
                            edited = true;
                        }
                        i += 1;
                    }
                }
                if !edited {
                    return;
                }
                break 'cases2;
            }
            REMOVE_LEVEL => {
                let Some(mark) = DrawingMark::capture() else {
                    return;
                };
                let index = app().level.get();
                let drawing = PlanRef::from_raw(p);
                let levels = drawing.field(c"levels");
                if !removable_level(levels, index) {
                    return;
                }
                let stamp = drawing.stamp(0);
                if drawing
                    .field(c"foundation")
                    .is(c"levelId", levels.at(index).id())
                {
                    delete_foundation(false);
                    return;
                }
                if native_prompt(
                    app().main.get(),
                    wide_ptr!("Delete this floor and the items on it?"),
                    wide_ptr!("Delete Current Floor"),
                    ((4 | 48) | 256) as u32,
                ) != 6
                {
                    return;
                }
                // The modal prompt can replace the document, change floors
                // or add items that were not part of the confirmation.
                if !mark.current() || PlanRef::from_raw(plan()).stamp(0) != stamp {
                    return;
                }
                ok = remove_floor(
                    PlanRef::from_raw(scene_library().data),
                    PlanEdit::from_raw(plan()),
                    index,
                );
                select_one(null_mut::<Json>());
            }
            SWAP_UP | SWAP_DOWN => {
                let next: i32 = app().level.get() + (if command == SWAP_UP { 1 } else { (-1i32) });
                if !can_exchange_levels(p, app().level.get(), next) {
                    return;
                }
                ok = exchange_levels(p, app().level.get(), next);
                if ok {
                    app().level.set(next);
                }
                select_one(null_mut::<Json>());
                break 'cases2;
            }
            AUTO_DIM => {
                select_one(null_mut::<Json>());
                ok = automatic_dimensions(
                    PlanRef::from_raw(scene_library().data),
                    PlanEdit::from_raw(p),
                    app().level.get(),
                    false,
                    PlanRef::empty(),
                ) >= 0;
            }
            _ => {
                if command >= LAYER_SETS && command < RECENT_PLAN {
                    let set: *mut Json = at(
                        get(p, c"layerSets".as_ptr().cast_mut()),
                        command - LAYER_SETS,
                    );
                    if set.is_null() {
                        return;
                    }
                    setstr(p, c"activeLayerSet".as_ptr().cast_mut(), id(set));
                    select_one(null_mut::<Json>());
                } else if command >= WALL_TYPES && command < LAYER_SETS {
                    ok &= assign_wall_type(
                        PlanRef::from_raw(scene_library().data),
                        PlanEdit::from_raw(p),
                        command - WALL_TYPES,
                        (0..selection_count()).map(|i| selected_at(i)),
                    );
                } else if command >= ROOM_TYPES && command < WALL_TYPES {
                    let types: *mut Json = room_types();
                    let type_: *mut Json = at(types, command - ROOM_TYPES);
                    if type_.is_null() {
                        drop(types);
                        return;
                    }
                    if o.is_null() || find_id(get(p, c"roomTags".as_ptr().cast_mut()), id(o)) != o {
                        o = stored_room(if (automatic_room(o) as i32) != 0 {
                            room_index(o)
                        } else {
                            room_at(app().faces.as_ptr(), app().mouse.get())
                        });
                    }
                    if o.is_null() {
                        drop(types);
                        return;
                    }
                    assign_room_type(o, id(type_));
                    select_one(o);
                    drop(types);
                } else if command >= UNITS_MENU && command < UNITS_MENU + 5 {
                    setstr(
                        get(settings(p), c"unitDisplay".as_ptr().cast_mut()),
                        c"units".as_ptr().cast_mut(),
                        unit_name((command - UNITS_MENU)).as_ptr().cast_mut(),
                    );
                } else if command >= 37 && command <= 40 {
                    let step: f64 = if (keydown(16) as i32) != 0 {
                        clamp(
                            number(
                                app().prefs.get(),
                                c"displayGrid".as_ptr().cast_mut(),
                                if units(p) >= MM {
                                    (1000.0f64 / 25.4f64)
                                } else {
                                    48.0f64
                                },
                            ),
                            0.01f64,
                            12000.0f64,
                        )
                    } else {
                        clamp(
                            number(
                                app().prefs.get(),
                                c"grid".as_ptr().cast_mut(),
                                if units(p) >= MM {
                                    (10.0f64 / 25.4f64)
                                } else {
                                    1.0f64
                                },
                            ),
                            0.001f64,
                            12000.0f64,
                        )
                    };
                    let mut delta: V = v(
                        if command == 37 {
                            (-step)
                        } else {
                            (if command == 39 { step } else { 0.0f64 })
                        },
                        if command == 38 {
                            (-step)
                        } else {
                            (if command == 40 { step } else { 0.0f64 })
                        },
                    );
                    if o.is_null() {
                        remember_zoom();
                        app().center.set(add(
                            app().center.get(),
                            mul(
                                unit(delta),
                                clamp(
                                    number(
                                        app().prefs.get(),
                                        c"scrollDistance".as_ptr().cast_mut(),
                                        if units(p) >= MM {
                                            (300.0f64 / 25.4f64)
                                        } else {
                                            12.0f64
                                        },
                                    ),
                                    0.001f64,
                                    12000.0f64,
                                ),
                            ),
                        ));
                        redraw();
                        return;
                    }
                    if selection_count() == 1 && o == get(p, c"foundation".as_ptr().cast_mut()) {
                        return;
                    }
                    if app().view.get() != PLAN_VIEW {
                        delta = model_nudge(command, keydown(16));
                        if length(delta) < 1e-06f64 {
                            return;
                        }
                    }
                    ok = (if selection_count() > 1 {
                        (move_selection(delta, false) as i32)
                    } else {
                        (translate(o, delta, 0, v(0.0f64, 0.0f64)) as i32)
                    }) != 0;
                } else {
                    return;
                }
            }
        }
    }
    changed(ok);
}

#[derive(Copy, Clone, Default)]
struct SnapPiece {
    a: V,
    b: V,
    radius: f64,
    sweep: f64,
}

#[derive(Default)]
struct SnapOptions {
    ends: bool,
    midpoints: bool,
    centers: bool,
    quadrants: bool,
    perpendicular: bool,
    nearest: bool,
}

impl SnapOptions {
    fn read(prefs: PlanRef<'_>) -> Self {
        Self {
            ends: prefs.option(c"ends", true),
            midpoints: prefs.option(c"midpoints", true),
            centers: prefs.option(c"centers", true),
            quadrants: prefs.option(c"quadrants", true),
            perpendicular: prefs.option(c"perpendicular", true),
            nearest: prefs.option(c"nearest", true),
        }
    }
}

#[derive(Default)]
struct Snap {
    input: V,
    best: V,
    start: V,
    dir: V,
    zoom: f64,
    precision: f64,
    radius: f64,
    priority: i32,
    kind: i32,
    ray: bool,
    objects: bool,
    intersections: bool,
    constrained: bool,
    options: SnapOptions,
    pieces: Vec<SnapPiece>,
}

fn crossing(a: V, axis: V, p: V, end: V) -> Option<(f64, V)> {
    let segment = sub(end, p);
    let delta = sub(p, a);
    let det = cross(axis, segment);
    if det.abs() < 1e-8 {
        return None;
    }
    let t = cross(delta, axis) / det;
    if !(-1e-7..=1.0 + 1e-7).contains(&t) {
        return None;
    }
    let along = cross(delta, segment) / det;
    (along > 1e-6).then(|| (along, add(a, mul(axis, along))))
}

fn snap_to(s: &mut Snap, p: V, priority: i32, join: bool, kind: i32) {
    if s.priority < priority {
        return;
    }
    let delta = dist(p, s.input);
    if !join && (!s.objects || delta >= s.radius) {
        return;
    }
    if s.ray && !join {
        let d = sub(p, s.start);
        if dot(s.dir, d) <= 0.0 || cross(s.dir, d).abs() > 1.0 / 16.0 {
            return;
        }
    }
    if s.priority == priority {
        if delta >= s.precision {
            return;
        }
        if priority == 1
            && delta > s.precision - 2.5 / s.zoom
            && matches!(kind, SNAP_MID | SNAP_QUAD)
            && matches!(s.kind, SNAP_END | SNAP_CENTER | SNAP_CROSS)
        {
            return;
        }
    }
    s.best = p;
    s.kind = kind;
    s.priority = priority;
    s.precision = delta;
}

fn snap_candidate(s: &mut Snap, p: V, priority: i32, join: bool) {
    snap_to(s, p, priority, join, SNAP_END);
}

fn within_arc(p: SnapPiece, hit: V) -> bool {
    use std::f64::consts::TAU;
    if p.sweep.abs() >= TAU - 1e-9 {
        return true;
    }
    let u = sub(p.b, p.a);
    let w = sub(hit, p.a);
    let mut angle = atan2(cross(u, w), dot(u, w));
    if angle * p.sweep < 0.0 && angle.abs() > 1e-9 {
        angle += if p.sweep > 0.0 { TAU } else { -TAU };
    }
    angle.abs() <= p.sweep.abs() + 1e-8
}

fn snap_crossings(s: &mut Snap, mut p: SnapPiece, mut other: SnapPiece) {
    if p.radius == 0.0 && other.radius == 0.0 {
        if let Some((t, hit)) = crossing(p.a, sub(p.b, p.a), other.a, other.b) {
            if t <= 1.0 + 1e-8 {
                snap_to(s, hit, 1, false, SNAP_CROSS);
            }
        }
        return;
    }
    if p.radius == 0.0 {
        std::mem::swap(&mut p, &mut other);
    }
    let (mid, normal) = if other.radius != 0.0 {
        let d = dist(other.a, p.a);
        if d < 1e-8
            || d > p.radius + other.radius + 1e-8
            || d < (p.radius - other.radius).abs() - 1e-8
        {
            return;
        }
        let u = mul(sub(other.a, p.a), 1.0 / d);
        let t = ((p.radius - other.radius) * (p.radius + other.radius) + d * d) / (2.0 * d);
        (
            add(p.a, mul(u, t)),
            mul(perp(u), sqrt(fmax(0.0, p.radius * p.radius - t * t))),
        )
    } else {
        let ab = sub(other.b, other.a);
        let len = length(ab);
        if len < 1e-8 {
            return;
        }
        let u = mul(ab, 1.0 / len);
        let mid = add(other.a, mul(u, dot(sub(p.a, other.a), u)));
        let d = dist(p.a, mid);
        if d > p.radius + 1e-8 {
            return;
        }
        (
            mid,
            mul(u, sqrt(fmax(0.0, (p.radius - d) * (p.radius + d)))),
        )
    };
    for x in [add(mid, normal), sub(mid, normal)] {
        let on_other = if other.radius != 0.0 {
            within_arc(other, x)
        } else {
            dist(x, closest(x, other.a, other.b)) < 1e-6
        };
        if within_arc(p, x) && on_other {
            snap_to(s, x, 1, false, SNAP_CROSS);
        }
        if length(normal) < 1e-8 {
            break;
        }
    }
}

impl Snap {
    // Bound the number of pairwise intersections considered during a mouse move.
    const LIMIT: usize = 160;

    /// For sampled curves, only compare against earlier shapes. Segments
    /// within the current curve must not snap to one another.
    fn near_piece(&mut self, p: SnapPiece, prior: usize) {
        if !self.intersections {
            return;
        }
        for i in 0..prior.min(self.pieces.len()) {
            let other = self.pieces[i];
            snap_crossings(self, p, other);
        }
        if self.pieces.len() < Self::LIMIT {
            if self.pieces.is_empty() {
                self.pieces.reserve_exact(Self::LIMIT);
            }
            self.pieces.push(p);
        }
    }
}

fn snap_segment(s: &mut Snap, a: V, b: V, join: f64, drawing: bool) {
    if dist(a, b) < 1e-7 {
        return;
    }
    let wall = join > 0.0;
    for p in [a, b] {
        if wall && drawing && dist(p, s.start) < 1e-6 {
            continue;
        }
        let near_end = wall && dist(p, s.input) <= join;
        if near_end || s.options.ends {
            snap_candidate(s, p, if wall { 0 } else { 1 }, near_end);
        }
    }
    let nearest = closest(s.input, a, b);
    let distance = dist(nearest, s.input);
    if distance > fmax(join, s.radius) {
        return;
    }
    let meet = wall && distance <= join;
    if s.objects {
        if s.options.midpoints {
            snap_to(s, mul(add(a, b), 0.5), 1, false, SNAP_MID);
        }
        if drawing && s.options.perpendicular {
            let ab = sub(b, a);
            let t = dot(sub(s.start, a), ab) / dot(ab, ab);
            let q = add(a, mul(ab, t));
            if (0.0..=1.0).contains(&t) && dist(s.start, q) >= 0.5 {
                snap_to(s, q, 2, false, SNAP_PERP);
            }
        }
        s.near_piece(
            SnapPiece {
                a,
                b,
                ..Default::default()
            },
            s.pieces.len(),
        );
    }
    if !meet && !s.options.nearest {
        return;
    }
    let kind = if wall { SNAP_CROSS } else { SNAP_NEAR };
    if s.ray || s.constrained || (meet && drawing) {
        if let Some((_, p)) = crossing(s.start, s.dir, a, b) {
            snap_to(s, p, 3, meet, kind);
        }
    } else {
        snap_to(s, nearest, 3, meet, kind);
    }
}

fn snap_curve_segments(s: &mut Snap, path: &CadPolyline, drawing: bool) {
    let prior = s.pieces.len();
    for (a, b) in path.segments() {
        let q = closest(s.input, a, b);
        if dist(s.input, q) > s.radius {
            continue;
        }
        if s.options.nearest {
            snap_to(s, q, 3, false, SNAP_NEAR);
        }
        if drawing && s.options.perpendicular {
            let u = sub(b, a);
            let t = dot(sub(s.start, a), u) / fmax(1e-10, dot(u, u));
            let foot = add(a, mul(u, t));
            if (0.0..=1.0).contains(&t) && dist(foot, s.start) >= 0.5 {
                snap_to(s, foot, 2, false, SNAP_PERP);
            }
        }
        s.near_piece(
            SnapPiece {
                a,
                b,
                ..Default::default()
            },
            prior,
        );
    }
}

fn snap_stretched(s: &mut Snap, block: PlanRef<'_>, part: PlanRef<'_>, drawing: bool) {
    let mut path = cad_polyline(part, 192);
    if path.points.is_empty() {
        return;
    }
    let transform = |p| transform_block(block, p);
    for point in &mut path.points {
        *point = transform(*point);
    }
    let pts = part.field(c"pts");
    let a = pts.at(0).xy();
    if part.is(c"kind", c"arc") {
        if s.options.ends {
            snap_candidate(s, path.points[0], 1, false);
            snap_candidate(s, path.points[path.points.len() - 1], 1, false);
        }
        if let Some((c, sweep)) = arc_through(a, pts.at(1).xy(), pts.at(2).xy()) {
            if s.options.midpoints {
                let mid = add(c, rotate(sub(a, c), sweep * 0.5));
                snap_to(s, transform(mid), 1, false, SNAP_MID);
            }
            if s.options.centers {
                snap_to(s, transform(c), 1, false, SNAP_CENTER);
            }
        }
    } else {
        if s.options.centers {
            snap_to(s, transform(a), 1, false, SNAP_CENTER);
        }
        if s.options.quadrants {
            for j in 0..4 {
                let r = part.num(if j % 2 != 0 { c"ry" } else { c"rx" });
                let angle = part.num(c"rot") + f64::from(j) * std::f64::consts::PI * 0.5;
                let q = add(a, rotate(v(r, 0.0), angle));
                snap_to(s, transform(q), 1, false, SNAP_QUAD);
            }
        }
    }
    snap_curve_segments(s, &path, drawing);
}

fn snap_cad(s: &mut Snap, shape: PlanRef<'_>, drawing: bool, curves: bool) {
    use std::f64::consts::{PI, TAU};
    let pts = shape.field(c"pts");
    let n = pts.count();
    if n == 0 {
        return;
    }
    let kind = shape.text(c"kind").to_bytes();
    if matches!(kind, b"arc" | b"circle" | b"ellipse" | b"spline") != curves {
        return;
    }
    let a = pts.at(0).xy();
    let b = pts.at(n - 1).xy();
    let perpendicular = drawing && s.options.perpendicular;
    if !curves {
        if n == 1 {
            snap_candidate(s, a, 1, false);
        }
        if n == 2 && shape.flag(c"infinite") && dist(a, b) > 1e-6 {
            let u = unit(sub(b, a));
            let p = add(a, mul(u, dot(sub(s.input, a), u)));
            if s.options.nearest {
                snap_to(s, p, 3, false, SNAP_NEAR);
            }
            let foot = add(a, mul(u, dot(sub(s.start, a), u)));
            if perpendicular && dist(s.start, foot) >= 0.5 {
                snap_to(s, foot, 2, false, SNAP_PERP);
            }
            if dist(s.input, p) < s.radius && dist(s.input, closest(s.input, a, b)) >= s.radius {
                let span = mul(u, s.radius * 2.0);
                s.near_piece(
                    SnapPiece {
                        a: sub(p, span),
                        b: add(p, span),
                        ..Default::default()
                    },
                    s.pieces.len(),
                );
            }
        }
        let mut prev = if shape.flag(c"closed") { Some(b) } else { None };
        for point in pts.children() {
            let p = point.xy();
            if let Some(last) = prev {
                snap_segment(s, last, p, 0.0, drawing);
            }
            prev = Some(p);
        }
        return;
    }

    let arc = kind == b"arc";
    let (center, sweep) = if arc {
        if s.options.ends {
            snap_candidate(s, a, 1, false);
            snap_candidate(s, b, 1, false);
        }
        if n != 3 {
            return;
        }
        let Some((c, angle)) = arc_through(a, pts.at(1).xy(), b) else {
            return;
        };
        if s.options.midpoints {
            snap_to(
                s,
                add(c, rotate(sub(a, c), angle * 0.5)),
                1,
                false,
                SNAP_MID,
            );
        }
        (c, angle)
    } else {
        (a, TAU)
    };

    if kind == b"spline" {
        if s.options.ends {
            for p in pts.children() {
                snap_candidate(s, p.xy(), 1, false);
            }
        }
    } else {
        if s.options.centers {
            snap_to(s, center, 1, false, SNAP_CENTER);
        }
        let rx = if arc {
            dist(a, center)
        } else {
            shape.number(c"rx", shape.num(c"r"))
        };
        let ry = shape.number(c"ry", rx);
        let d = dist(s.input, center);
        if d > fmax(rx, ry) + s.radius || d < fmin(rx, ry) - s.radius || rx <= 0.0 || ry <= 0.0 {
            return;
        }
        if !arc && s.options.quadrants {
            for i in 0..4 {
                let radius = if i % 2 != 0 { ry } else { rx };
                let offset = rotate(v(radius, 0.0), shape.num(c"rot") + f64::from(i) * PI / 2.0);
                snap_to(s, add(center, offset), 1, false, SNAP_QUAD);
            }
        }
        if arc || kind == b"circle" {
            let piece = SnapPiece {
                a: center,
                b: a,
                radius: rx,
                sweep,
            };
            for (enabled, origin, priority, mode) in [
                (s.options.nearest, s.input, 3, SNAP_NEAR),
                (perpendicular, s.start, 2, SNAP_PERP),
            ] {
                let radial = sub(origin, center);
                if !enabled || length(radial) < 1e-8 {
                    continue;
                }
                let u = mul(unit(radial), rx);
                let mut q = add(center, u);
                if mode == SNAP_PERP && !within_arc(piece, q) {
                    q = sub(center, u);
                }
                if within_arc(piece, q) && (mode == SNAP_NEAR || dist(q, s.start) >= 0.5) {
                    snap_to(s, q, priority, false, mode);
                }
            }
            s.near_piece(piece, s.pieces.len());
            return;
        }
    }
    if kind == b"ellipse" && !shape.flag(c"oval") && s.intersections {
        for i in 0..s.pieces.len() {
            let p = s.pieces[i];
            if p.radius == 0.0 {
                line_hits(shape, p.a, p.b, false, 2, |hit| {
                    snap_to(s, hit, 1, false, SNAP_CROSS)
                });
            }
        }
    }
    snap_curve_segments(s, &cad_polyline(shape, 128), drawing);
}

fn snap_import(s: &mut Snap, geometry: ImportedGeometry<'_>, fill: bool, left: &mut usize) -> bool {
    if *left == 0 {
        return false;
    }
    match geometry {
        ImportedGeometry::Path {
            points,
            hatch: None,
        } if !fill => {
            for &point in points.iter().take(*left) {
                snap_candidate(s, point, 1, false);
                *left -= 1;
            }
        }
        ImportedGeometry::Point { center, .. } => {
            snap_candidate(s, center, 1, false);
            *left -= 1;
        }
        ImportedGeometry::Curve {
            center,
            radius,
            angle,
            sweep,
            full,
        } => {
            if s.options.centers {
                snap_to(s, center, 1, false, SNAP_CENTER);
                *left -= 1;
            }
            if !full {
                for a in [angle, angle + sweep].into_iter().take(*left) {
                    snap_candidate(s, add(center, rotate(v(radius, 0.), a)), 1, false);
                    *left -= 1;
                }
            }
        }
        _ => {}
    }
    *left != 0
}

fn snap_drawing(
    s: &mut Snap,
    drawing: bool,
    plan: PlanRef<'_>,
    lib: PlanRef<'_>,
    level: &CStr,
    selecting: bool,
) {
    let eligible = |o: &PlanRef<'_>| {
        o.is(c"levelId", level) && !(selecting && selected(o.as_ptr().cast_mut()))
    };
    let visible = |group: &CStr, o: PlanRef<'_>| {
        item_visible(plan, group, o, group_layer_name(lib, plan, group, o), false)
    };
    let mut left = IMPORT_SNAP_LIMIT as usize;
    let mut budget = IMPORT_DRAW_LIMIT;
    for imported in plan.field(c"cadImports").children().filter(eligible) {
        if !visit_drawing(plan, imported, true, Some(&mut budget), |shape| {
            snap_import(s, shape.geometry, shape.fill, &mut left)
        }) {
            break;
        }
    }
    for curves in [false, true] {
        for shape in plan.field(c"cadShapes").children().filter(eligible) {
            if visible(c"cadShapes", shape) {
                snap_cad(s, shape, drawing, curves);
            }
        }
    }
    for block in plan.field(c"cadBlocks").children().filter(eligible) {
        if !visible(c"cadBlocks", block) {
            continue;
        }
        if s.options.centers {
            snap_to(s, block.point(c"at"), 1, false, SNAP_CENTER);
        }
        let def = plan.field(c"cadBlockDefs").find_id(block.text(c"def"));
        for curves in [false, true] {
            for part in def.field(c"shapes").children() {
                if matches!(
                    part.text(c"kind").to_bytes(),
                    b"arc" | b"circle" | b"ellipse" | b"spline"
                ) != curves
                {
                    continue;
                }
                if stretched_part(block, part) {
                    snap_stretched(s, block, part, drawing);
                } else if let Some(shape) = placed_shape(block, part) {
                    snap_cad(s, shape.view(), drawing, curves);
                }
            }
        }
        for text in def.field(c"texts").children() {
            snap_candidate(s, transform_block(block, text.point(c"at")), 1, false);
        }
    }
}

fn snap_ring(s: &mut Snap, vertices: &[V], drawing: bool) {
    for (&a, &b) in vertices.iter().zip(vertices.iter().cycle().skip(1)) {
        snap_segment(s, a, b, 0.0, drawing);
    }
}

/// Plan lists that contribute ordinary object snaps, in search order.
const FEATURE_GROUPS: [&CStr; 12] = [
    c"objects",
    c"openings",
    c"dimensions",
    c"annotations",
    c"mepRuns",
    c"slabs",
    c"decks",
    c"stairs",
    c"countertops",
    c"backsplashes",
    c"beams",
    c"framingLines",
];

/// Site lists searched on the site floor, in order: the path of the list,
/// the group that owns its rows and the layer of a row with no override.
const SITE_GROUPS: [(&CStr, &CStr, &CStr); 8] = [
    (c"propertyLines", c"propertyLines", c"site"),
    (c"terrainWalls", c"terrainWalls", c"site"),
    (c"fences", c"fences", c"site"),
    (c"paved", c"paved", c"site"),
    (c"terrain.lines", c"lines", c"terrain"),
    (c"terrain.breaks", c"breaks", c"terrain"),
    (c"terrain.modifiers", c"modifiers", c"terrain"),
    (c"terrain.points", c"points", c"terrain"),
];

/// Everything one snap query reads, borrowed for a single synchronous
/// search. Rows are views into live trees. The selection is compared by
/// identity, and its fields are read only through a live owner.
struct SnapScene<'a> {
    editor: &'a App,
    plan: PlanRef<'a>,
    lib: PlanRef<'a>,
    prefs: PlanRef<'a>,
    /// Temporary CAD points kept by the editor outside the drawing.
    points: PlanRef<'a>,
    /// The primary selected row, or empty when it has been retired.
    selection: PlanRef<'a>,
}

impl<'a> SnapScene<'a> {
    fn floor(&self) -> PlanRef<'a> {
        self.plan.field(c"levels").at(self.editor.level.get())
    }

    /// An item being dragged with the select tool must not snap to itself.
    fn skips(&self, row: PlanRef<'_>) -> bool {
        self.editor.tool.get() == SELECT_TOOL && self.editor.contains_item(row.as_ptr().cast_mut())
    }

    fn shows(&self, group: &CStr, row: PlanRef<'_>) -> bool {
        let layer = group_layer_name(self.lib, self.plan, group, row);
        item_visible(self.plan, group, row, layer, false)
    }
}

fn snap_features(s: &mut Snap, drawing: bool, scene: &SnapScene<'_>, level: &CStr) {
    let plan = scene.plan;
    let walls = plan.field(c"walls");
    for group in FEATURE_GROUPS {
        let name = group.to_bytes();
        for o in plan.field(group).children() {
            let wall = if name == b"openings" {
                walls.find_id(o.text(c"wallId"))
            } else {
                PlanRef::empty()
            };
            let owner = if wall.is_null() { o } else { wall };
            if !owner.is(c"levelId", level) || scene.skips(o) || scene.skips(wall) {
                continue;
            }
            if !scene.shows(group, o) {
                continue;
            }
            if name == b"stairs" {
                let flight = stair_profile(plan, o);
                if !flight.box_.valid {
                    continue;
                }
                snap_segment(s, flight.bottom[0], flight.bottom[1], 0.0, drawing);
                snap_segment(s, flight.top[0], flight.top[1], 0.0, drawing);
                if o.is(c"type", c"landing") {
                    for side in 0..2 {
                        snap_segment(s, flight.bottom[side], flight.top[side], 0.0, drawing);
                    }
                }
                continue;
            }
            if name == b"framingLines" && o.is(c"kind", c"reference-marker") {
                if s.options.ends {
                    snap_candidate(s, o.point(c"a"), 1, false);
                }
                continue;
            }
            if name == b"objects" && !cabinet_spec(scene.lib, o).is_null() {
                let lookup = SurfaceLookup {
                    plan,
                    library: scene.lib,
                    loaded: scene.lib,
                };
                let outline = cabinet_boundary(lookup, o, false);
                snap_ring(s, outline.corners(), drawing);
                if s.options.centers {
                    snap_to(s, o.xy(), 1, false, SNAP_CENTER);
                }
                continue;
            }
            let pts = if o.has(c"pts") {
                o.field(c"pts")
            } else {
                o.field(c"points")
            };
            let n = pts.count();
            if n == 1 {
                if s.options.centers {
                    snap_to(s, pts.at(0).xy(), 1, false, SNAP_CENTER);
                }
            } else if n > 1 {
                for j in 1..n {
                    snap_segment(s, pts.at(j - 1).xy(), pts.at(j).xy(), 0.0, drawing);
                }
                if o.flag(c"closed") || matches!(name, b"slabs" | b"decks" | b"countertops") {
                    snap_segment(s, pts.at(n - 1).xy(), pts.at(0).xy(), 0.0, drawing);
                }
            } else if o.has(c"a") && o.has(c"b") {
                snap_segment(s, o.point(c"a"), o.point(c"b"), 0.0, drawing);
            } else if o.has(c"x") || !wall.is_null() {
                let hosted = !wall.is_null();
                let center = if hosted {
                    wall.along(o.num(c"offset"))
                } else {
                    o.xy()
                };
                if s.options.centers {
                    snap_to(s, center, 1, false, SNAP_CENTER);
                }
                let across = wall.direction();
                let corners = footprint_points(
                    center,
                    if hosted {
                        atan2(across.y, across.x)
                    } else {
                        o.num(c"rotation")
                    },
                    o.num(c"width"),
                    if hosted {
                        wall.num(c"thickness")
                    } else {
                        o.num(c"depth")
                    },
                );
                snap_ring(s, &corners, drawing);
            } else if o.has(c"at") {
                snap_candidate(s, o.point(c"at"), 1, false);
            }
        }
    }
}

fn drawing_wall() -> bool {
    return app().tool.get() >= EXTERIOR && app().tool.get() <= FOUNDATION;
}

#[derive(Clone, Copy)]
struct SnapRequest {
    point: V,
    drawing: bool,
    ctrl: bool,
    suspend: bool,
    shift: bool,
}

/// What one query publishes to the editor. An early exit reports no
/// marker, which leaves the last marker position where it was.
#[derive(Clone, Copy)]
struct SnapOutcome {
    point: V,
    kind: i32,
    active: bool,
    marker: Option<V>,
}

impl SnapOutcome {
    fn plain(point: V) -> Self {
        Self {
            point,
            kind: SNAP_END,
            active: false,
            marker: None,
        }
    }
}

/// Decide the snapped position from borrowed views alone. Candidates are
/// offered in a fixed order, and an equally close later one never wins.
/// The two lookups need the room graph and the terrain cache. Each runs
/// at most once, at its place in that order.
fn snap_search<'a>(
    scene: &SnapScene<'a>,
    request: SnapRequest,
    plane_edge: impl FnOnce(V, bool) -> Option<V>,
    perimeter: impl FnOnce(PlanRef<'a>) -> PlanRef<'a>,
) -> SnapOutcome {
    let SnapRequest {
        point: p,
        drawing,
        ctrl,
        suspend,
        shift,
    } = request;
    let editor = scene.editor;
    let (plan, prefs, selection) = (scene.plan, scene.prefs, scene.selection);
    let (tool, variant, handle) = (editor.tool.get(), editor.variant.get(), editor.handle.get());
    let selecting = tool == SELECT_TOOL;
    let editing = selecting
        && (handle == 1 || handle == 2)
        && selection.has(c"thickness")
        && selection.has(c"a");
    let wall = (EXTERIOR..=FOUNDATION).contains(&tool) || editing;
    if ctrl && !wall {
        return SnapOutcome::plain(p);
    }
    let objects = !ctrl && !suspend && prefs.option(c"objectSnaps", true);
    if objects
        && (variant == ROOF_PLANE
            || variant == CEILING_PLANE
            || (selecting && handle >= 100 && selection.has(c"outline") && selection.has(c"baseA")))
    {
        if let Some(edge) = plane_edge(p, variant == CEILING_PLANE) {
            return SnapOutcome {
                point: edge,
                kind: SNAP_END,
                active: prefs.option(c"showSnap", true),
                marker: Some(edge),
            };
        }
    }
    let grid_on = !ctrl && prefs.option(c"gridSnaps", true);
    let grid = clamp(
        prefs.number(
            c"grid",
            if plan_units(plan) >= MM {
                10.0 / 25.4
            } else {
                1.0
            },
        ),
        0.001,
        12000.0,
    );
    let angled = drawing
        && !ctrl
        && prefs.option(c"angleSnaps", true)
        && (site_sketch()
            || variant == CAD_STRETCH
            || ![ROOM, RECT_TOOL, PATIO, DECK, SITE_BOUNDARY, CIRCLE_TOOL].contains(&tool));
    let mut q = if grid_on {
        mul(v(round(p.x / grid), round(p.y / grid)), grid)
    } else {
        p
    };
    if [DORMER, FLOAT_DORMER, SKY_LIGHT, ROOF_HOLE].contains(&variant) {
        return SnapOutcome::plain(q);
    }
    let start = editor.start.get();
    let d = sub(p, start);
    let mut axis = unit(d);
    if angled {
        let degrees = if shift {
            45.0
        } else {
            clamp(prefs.number(c"angleStep", 15.0), 0.01, 180.0)
        };
        let step = (degrees * std::f64::consts::PI) / 180.0;
        axis = rotate(v(1.0, 0.0), round(atan2(d.y, d.x) / step) * step);
        let len = length(d);
        q = add(
            start,
            mul(
                axis,
                if grid_on {
                    round(len / grid) * grid
                } else {
                    len
                },
            ),
        );
        if fabs(q.x - round(q.x)) < 1e-06 {
            q.x = round(q.x);
        }
        if fabs(q.y - round(q.y)) < 1e-06 {
            q.y = round(q.y);
        }
    }
    let zoom = tool_zoom();
    let mut s = Snap {
        options: SnapOptions::read(prefs),
        start,
        zoom,
        input: p,
        best: q,
        dir: axis,
        radius: clamp(prefs.number(c"snapRadius", 12.0), 1.0, 80.0) / fmax(0.002, zoom),
        priority: 4,
        ray: wall && angled,
        objects,
        intersections: prefs.option(c"intersections", true),
        constrained: angled && dim_tool(variant),
        ..Snap::default()
    };
    if (CAM_PLACE..=CAM_WALL).contains(&variant) {
        return SnapOutcome::plain(q);
    }
    if !s.objects && !wall {
        return SnapOutcome::plain(q);
    }
    let floor = scene.floor();
    let level = floor.id();
    if s.objects {
        for point in scene.points.children() {
            if point.is(c"levelId", level) {
                snap_to(&mut s, point.xy(), 0, false, SNAP_QUAD);
            }
        }
    }
    let thickness = if editing {
        fmax(1.0, selection.num(c"thickness"))
    } else if wall {
        fmax(1.0, WallTool::current().width(plan))
    } else {
        0.0
    };
    let faces =
        !wall && (cad_drawing() || dim_tool(variant) || note_body(variant) || variant == CAD_POINT);
    let walls = if editor.edit_mode.get() == POSITION_PASTE {
        PlanRef::empty()
    } else {
        plan.field(c"walls")
    };
    for w in walls.children() {
        if !w.is(c"levelId", level) || !scene.shows(c"walls", w) || scene.skips(w) {
            continue;
        }
        let (a, b) = (w.point(c"a"), w.point(c"b"));
        if faces {
            let u = mul(perp(unit(w.direction())), w.num(c"thickness") * 0.5);
            for side in [-1.0, 1.0] {
                let offset = mul(u, side);
                snap_segment(&mut s, add(a, offset), add(b, offset), 0.0, drawing);
            }
        }
        let join = if wall {
            fmax(thickness, w.num(c"thickness"))
        } else {
            0.0
        };
        snap_segment(&mut s, a, b, join, drawing);
    }
    if s.objects && floor.same_node(first_site_floor(plan)) {
        for (path, group, layer) in SITE_GROUPS {
            for o in plan.property(path).children() {
                if scene.skips(o) || !item_visible(plan, group, o, layer, false) {
                    continue;
                }
                for point in o.field(c"pts").children() {
                    snap_candidate(&mut s, point.xy(), 0, false);
                }
                if o.has(c"p") {
                    snap_candidate(&mut s, o.point(c"p"), 0, false);
                }
            }
        }
        let terrain = plan.field(c"terrain");
        if !terrain.is_null() && layer_visible(plan, c"terrain", false) && !scene.skips(terrain) {
            for point in perimeter(terrain).children() {
                snap_candidate(&mut s, point.xy(), 0, false);
            }
        }
    }
    if s.objects && s.priority > 0 {
        snap_drawing(&mut s, drawing, plan, scene.lib, level, selecting);
        snap_features(&mut s, drawing, scene, level);
    }
    SnapOutcome {
        point: s.best,
        kind: s.kind,
        active: s.priority < 4 && prefs.option(c"showSnap", true),
        marker: Some(s.best),
    }
}

/// # Safety
/// Call on the editor thread while its drawing, catalog, preferences,
/// room graph and temporary selections are live. The query edits none of
/// them, dispatches no message and keeps no view after it returns.
#[no_mangle]
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
pub unsafe extern "C" fn snap_position(
    p: V,
    drawing: bool,
    ctrl: bool,
    suspend: bool,
    shift: bool,
) -> V {
    if !editor_available() {
        // No other thread has an editor to query or a marker to move.
        return p;
    }
    let editor = app();
    editor.snap_active.set(false);
    editor.snap_kind.set(SNAP_END);
    // Only an end or plane grip of the select tool reads the selection.
    let grip = editor.tool.get() == SELECT_TOOL && editor.handle.get() != 0;
    // SAFETY: the editor thread owns these roots for this synchronous
    // query, which edits and releases nothing. The selection is found by
    // address in a live owner, so a retired address is never read.
    let scene = unsafe {
        let plan = PlanRef::from_raw(plan());
        SnapScene {
            editor: &editor,
            plan,
            lib: PlanRef::from_raw(scene_library().data),
            prefs: PlanRef::from_raw(editor.prefs.get()),
            points: PlanRef::from_raw(editor.cad_points.get()),
            selection: if grip {
                live_selection(
                    plan,
                    PlanRef::from_raw(editor.room_refs.get()),
                    PlanRef::from_raw(editor.preview_member.get()),
                    editor.sel.get(),
                )
            } else {
                PlanRef::empty()
            },
        }
    };
    let request = SnapRequest {
        point: p,
        drawing,
        ctrl,
        suspend,
        shift,
    };
    let outcome = snap_search(
        &scene,
        request,
        // SAFETY: the room graph belongs to this editor and is only read.
        |point, ceiling| unsafe { plane_snap_target(point, ceiling) },
        // SAFETY: the terrain is a live row of this drawing. An automatic
        // outline lives in the terrain cache, apart from the drawing, and
        // is read before anything else can reset that cache.
        |terrain| unsafe { PlanRef::from_raw(site_perimeter(terrain.as_ptr().cast_mut())) },
    );
    editor.snap_kind.set(outcome.kind);
    editor.snap_active.set(outcome.active);
    if let Some(marker) = outcome.marker {
        editor.snapped.set(marker);
    }
    outcome.point
}

/// # Safety
/// As for snap_position, with the modifier keys read from the keyboard.
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
unsafe fn snap(p: V, drawing: bool) -> V {
    // SAFETY: the caller upholds the contract of the query itself.
    unsafe {
        snap_position(
            p,
            drawing,
            keydown(VK_CONTROL),
            keydown(KEY_S),
            keydown(VK_SHIFT),
        )
    }
}

unsafe fn append_points(o: *mut Json, a: V, b: V, rect: bool, arc: bool) {
    let pts: *mut Json = put(o, c"pts".as_ptr().cast_mut(), node(ARRAY));
    push(pts, point(a));
    if rect {
        push(pts, point(v(b.x, a.y)));
    } else if arc {
        push(
            pts,
            point(add(mul(add(a, b), 0.5f64), mul(perp(sub(b, a)), 0.25f64))),
        );
    }
    if !is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"circle".as_ptr().cast_mut(),
    ) {
        push(pts, point(b));
    }
    if rect {
        push(pts, point(v(a.x, b.y)));
        setbool(o, c"closed".as_ptr().cast_mut(), true);
    }
}

/// # Safety
/// The editor thread takes ownership of the detached options root or
/// null. The callback can borrow the point list only until it returns.
#[no_mangle]
pub unsafe extern "C" fn start_sketch(
    base: i32,
    cmd: i32,
    closed: bool,
    done: Option<SketchDone>,
    options: *mut Json,
) {
    let options = unsafe { json::Owned::take_root(options) };
    unsafe { begin_sketch(base, cmd, closed, done, options) };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SketchStep {
    Add,
    Finish,
    Ignore,
}

fn next_corner(pts: PlanRef<'_>, p: V, closed: bool, zoom: f64) -> SketchStep {
    let n = pts.count();
    if n >= 3 && closed && dist(pts.at(0).xy(), p) * zoom <= 8. {
        SketchStep::Finish
    } else if n >= 1024 || (n != 0 && dist(pts.at(n - 1).xy(), p) < 0.01) {
        SketchStep::Ignore
    } else {
        SketchStep::Add
    }
}

pub(crate) fn sketch_position(p: V) -> V {
    v((p.x * 1000.).round() / 1000., (p.y * 1000.).round() / 1000.)
}

pub(crate) fn sketch_minimum(closed: bool) -> i32 {
    if closed {
        3
    } else {
        2
    }
}

pub(crate) fn previous_corner(mut points: PlanEdit<'_>) -> Option<V> {
    let n = points.view().count();
    if n <= 0 {
        return None;
    }
    points.remove(n - 1);
    (n > 1).then(|| points.view().at(n - 2).xy())
}

/// # Safety
/// Run on the editor thread with a live sketch callback. The callback
/// borrows the detached list only for the duration of this invocation.
#[no_mangle]
pub unsafe extern "C" fn sketch_key(key: i32) -> bool {
    if !editor_available() {
        return false;
    }
    let editor = app();
    let Some(finish) = editor.sketch_done.get() else {
        return false;
    };
    if editor.sketch.get().is_null() {
        return false;
    }
    if unsafe { run_key(key) || site_key(key) } {
        return true;
    }
    match key {
        8 => {
            let points = unsafe { PlanEdit::from_raw(editor.sketch.get()) };
            if let Some(p) = previous_corner(points) {
                editor.start.set(p);
            } else {
                unsafe { cancel_drag() };
            }
            unsafe { redraw() };
        }
        27 => unsafe { cancel_drag() },
        13 => {
            let closed = editor.sketch_closed.get();
            let pts = unsafe { PlanEdit::from_raw(editor.sketch.get()) };
            if pts.view().count() < sketch_minimum(closed) {
                return true;
            }
            if closed && !normalize_ring(pts) {
                unsafe {
                    notice(wide_ptr!("Use a closed shape with no crossing edges. Press Backspace to remove a corner."))
                };
                return true;
            }
            // A nested command may immediately start another sketch. The
            // active slot is empty before lending the old points to finish.
            let Some(mut completed) = (unsafe { json::Owned::take_root(editor.sketch.take()) })
            else {
                return true;
            };
            editor.clear_typed();
            unsafe { finish(completed.as_mut_ptr()) };
            std::mem::drop(completed);
            unsafe { redraw() };
        }
        _ => return false,
    }
    true
}

/// # Safety
/// The editor owns the active sketch and its optional finish callback.
#[no_mangle]
pub unsafe extern "C" fn sketch_point(p: V) {
    if !editor_available() || app().sketch_done.get().is_none() {
        return;
    }
    let editor = app();
    if (COLD..=DUCT).contains(&editor.tool.get()) {
        unsafe { run_point(p, keydown(16), keydown(17)) };
        return;
    }
    let points = unsafe { PlanRef::from_raw(editor.sketch.get()) };
    match next_corner(points, p, editor.sketch_closed.get(), tool_zoom()) {
        SketchStep::Finish => {
            unsafe { sketch_key(13) };
        }
        SketchStep::Ignore => {}
        SketchStep::Add => {
            if points.is_null() {
                editor.sketch.set(owned_ring([p]).into_raw());
            } else if !unsafe { PlanEdit::from_raw(editor.sketch.get()) }
                .append_owned(owned_point(p))
            {
                return;
            }
            editor.start.set(p);
            unsafe { redraw() };
        }
    }
}

unsafe fn finish_sketch_line(a: V, b: V) {
    let editor = app();
    let closed = editor.sketch_closed.get();
    let dragged = dist(a, b) * tool_zoom() >= 4.;
    if !editor.sketch.get().is_null() {
        unsafe { sketch_point(b) };
    } else if closed && (b.x - a.x).abs() > 0.01 && (b.y - a.y).abs() > 0.01 && dragged {
        let points = owned_ring([a, v(b.x, a.y), b, v(a.x, b.y)]);
        editor.sketch.set(points.into_raw());
        unsafe { sketch_key(13) };
    } else {
        let mut press = PointerDispatch::current();
        unsafe { sketch_point(a) };
        press.sketch = editor.sketch.get();
        if !closed && dragged && press == PointerDispatch::current() {
            unsafe { sketch_point(b) };
            if press == PointerDispatch::current() {
                unsafe { sketch_key(13) };
            }
        }
    }
}

#[test]
fn sketch_cap_allows_closure_and_removing_a_corner_recovers_the_endpoint() {
    let mut pts = owned_ring((0..1024).map(|i| v(30. * i as f64, 2.)));
    assert_eq!(
        next_corner(pts.view(), v(8., 2.), true, 1.),
        SketchStep::Finish
    );
    assert_eq!(
        next_corner(pts.view(), v(9., 2.), true, 1.),
        SketchStep::Ignore
    );
    let last = previous_corner(pts.edit()).unwrap();
    assert_eq!(last.x, 1022. * 30.);
    assert_eq!(next_corner(pts.view(), last, false, 1.), SketchStep::Ignore);
    assert_eq!(
        next_corner(pts.view(), v(9., 2.), true, 1.),
        SketchStep::Add
    );
}

#[no_mangle]
pub unsafe extern "C" fn finish_line(a: V, b: V) {
    if !editor_available() {
        return;
    }
    if app().sketch_done.get().is_some() {
        unsafe { finish_sketch_line(a, b) };
        return;
    }
    let t: i32 = app().tool.get();
    if app().variant.get() != 0 && (extra_draw(a, b) as i32) != 0 {
        return;
    }
    if (app().variant.get() == 0 && t >= LINE_TOOL && t <= ARC_TOOL && (cad_draw(a, b) as i32) != 0)
    {
        return;
    }
    let p: *mut Json = plan();
    let mut o: *mut Json = null_mut::<Json>();
    let l: *mut i8 = level_id();
    let mut ok: bool = true;
    if t == SELECT_TOOL {
        if selection_count() > 0 && unsafe { HeldSelection::read() }.is_none() {
            unsafe { select_one(null_mut()) };
            app().drag_copy.set(false);
            return;
        }
        let copying: bool = app().drag_copy.get();
        app().drag_copy.set(false);
        if dist(a, b) * tool_zoom() >= 2.0f64 {
            if app().sel.get().is_null() {
                select_region(a, b);
            } else if !copying && selection_count() == 1 && !solar_source(app().sel.get()).is_null()
            {
                if solar_source(app().sel.get()) == app().sel.get() {
                    solar_move(app().sel.get(), a, b, app().handle.get());
                    changed(true);
                } else {
                    redraw();
                }
            } else if !copying
                && selection_count() == 1
                && !get(app().sel.get(), c"position".as_ptr().cast_mut()).is_null()
                && !get(app().sel.get(), c"target".as_ptr().cast_mut()).is_null()
            {
                if let Some(change) = CameraMove::between(
                    PlanRef::from_raw(app().sel.get()),
                    app().handle.get(),
                    a,
                    b,
                    app().drag_shift.get(),
                ) {
                    change.commit(app().sel.get());
                    changed(true);
                } else {
                    redraw();
                }
            } else if !copying
                && selection_count() == 1
                && movable_annotation(PlanRef::from_raw(plan()), app().sel.get()).is_some()
            {
                if drag_annotation(
                    PlanEdit::from_raw(plan()),
                    app().sel.get(),
                    app().handle.get(),
                    a,
                    b,
                    app().drag_shift.get(),
                ) {
                    changed(true);
                }
            } else if !copying
                && selection_count() == 1
                && with_selected(|row| selected_cad(PlanRef::from_raw(p), app().level.get(), row))
            {
                let mut drawing = PlanEdit::from_raw(p);
                let Some(index) = drawing
                    .view()
                    .field(c"cadShapes")
                    .child_index(app().sel.get())
                else {
                    return;
                };
                let drag = ShapeDrag {
                    start: a,
                    ..ShapeDrag::active(b)
                };
                let edit = CadDrag::new(
                    PlanRef::from_raw(scene_library().data),
                    drawing.view(),
                    PlanRef::from_raw(app().prefs.get()),
                    drawing.view().field(c"cadShapes").at(index),
                    drag,
                );
                if edit.apply(drawing.field(c"cadShapes").at(index)) {
                    changed(true);
                }
            } else if app().handle.get() > GRIP_MOVE && app().handle.get() < GRIP_END {
                if app().handle.get() == GRIP_ROTATE && selection_count() > 1 {
                    let box_: Bounds = selection_bounds();
                    let pivot: V = mul(add(box_.lo, box_.hi), 0.5f64);
                    let angle: f64 =
                        grip_angle(pivot, a, b, app().drag_ctrl.get(), app().drag_shift.get());
                    if (box_.valid as i32) != 0 && fabs(angle) > 1e-08f64 {
                        changed(transform_selection(v(0.0f64, 0.0f64), angle, pivot, false));
                    }
                } else if app().handle.get() == GRIP_ROTATE
                    && !get(app().sel.get(), c"thickness".as_ptr().cast_mut()).is_null()
                    && !get(app().sel.get(), c"a".as_ptr().cast_mut()).is_null()
                {
                    let key = app().sel.get();
                    let wall = PlanRef::from_raw(p).field(c"walls").resolve_child(key);
                    let snap = RotationSnap::new(
                        PlanRef::from_raw(app().prefs.get()),
                        app().drag_ctrl.get(),
                        app().drag_shift.get(),
                    );
                    let rotation = wall_rotation(wall, a, b, snap);
                    if rotation.angle.abs() > 1e-8
                        && WallMotion::Transform(rotation).apply(
                            PlanEdit::from_raw(p),
                            PlanRef::from_raw(scene_library().data),
                            WallGroup::One(key),
                        )
                    {
                        changed(true);
                    }
                } else if selection_count() == 1 && drag_selected_shape(b) {
                    changed(true);
                }
            } else if (copying as i32) != 0 && app().copy_mode.get() != 0 {
                let mode: i32 = app().copy_mode.get();
                let placed: bool = apply_transform(sub(b, a), 0.0f64, 1);
                if (placed as i32) != 0 && mode == MULTIPLE_COPY {
                    app().copy_mode.set(mode);
                }
                snprintf(
                    app().action.as_ptr().cast::<i8>(),
                    size_of::<[i8; 128]>(),
                    c"%s".as_ptr().cast_mut(),
                    action_name(mode),
                );
                changed(placed);
            } else if selection_count() == 1
                && !get(app().sel.get(), c"a".as_ptr().cast_mut()).is_null()
                && !get(app().sel.get(), c"thickness".as_ptr().cast_mut()).is_null()
                && find_id(get(p, c"walls".as_ptr().cast_mut()), id(app().sel.get()))
                    == app().sel.get()
            {
                let key = app().sel.get();
                let wall = PlanRef::from_raw(p).field(c"walls").resolve_child(key);
                let motion = wall_drag_motion(wall, app().handle.get(), a, b);
                if motion.apply(
                    PlanEdit::from_raw(p),
                    PlanRef::from_raw(scene_library().data),
                    WallGroup::One(key),
                ) {
                    changed(true);
                }
            } else if selection_count() == 1
                && !get(app().sel.get(), c"wallId".as_ptr().cast_mut()).is_null()
                && find_id(get(p, c"openings".as_ptr().cast_mut()), id(app().sel.get()))
                    == app().sel.get()
            {
                let drawing = PlanRef::from_raw(p);
                let opening = drawing.field(c"openings").resolve_child(app().sel.get());
                let floor = drawing.field(c"levels").at(app().level.get());
                if let Some(at) = dragged_opening(drawing, opening, floor.id(), b, false) {
                    at.apply(PlanEdit::from_raw(app().sel.get()));
                    changed(true);
                }
            } else if selection_count() == 1
                && app().handle.get() >= 100
                && !run_info(app().sel.get()).is_null()
            {
                if edit_run_handle(
                    app().sel.get(),
                    app().handle.get(),
                    a,
                    b,
                    app().drag_ctrl.get(),
                ) {
                    changed(true);
                }
            } else if selection_count() == 1
                && (is(
                    device_meta(app().sel.get()),
                    c"mount".as_ptr().cast_mut(),
                    c"wall".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                && !app().drag_ctrl.get()
            {
                let row = app().sel.get();
                if let Some(mount) = device_move(PlanRef::from_raw(row), b) {
                    mount.apply(PlanEdit::from_raw(row));
                    changed(true);
                }
            } else if let Some((index, moved)) = selected_kitchen_move(
                SurfaceLookup::active(p),
                PlanRef::from_raw(app().prefs.get()),
                sub(b, a),
            ) {
                if moved.fits {
                    // The lookup matched this active slot with no intervening callbacks.
                    PlanEdit::from_raw(p)
                        .field(c"objects")
                        .at(index)
                        .set_xy(moved.position);
                    changed(true);
                } else {
                    notice(wide_ptr!(
                        "There is not enough room here. Hold Ctrl to move freely."
                    ));
                }
            } else if selection_count() == 1
                && app().handle.get() >= DIM_GRIP
                && app().handle.get() <= DIM_ADD_GRIP
                && strcmp(
                    entity_group(p, app().sel.get()),
                    c"dimensions".as_ptr().cast_mut(),
                ) == 0
            {
                if move_dimension(app().sel.get(), app().handle.get(), sub(b, a), b) {
                    changed(true);
                } else {
                    redraw();
                }
            } else {
                changed(
                    (if selection_count() > 1 {
                        (move_selection(sub(b, a), false) as i32)
                    } else {
                        (translate(
                            app().sel.get(),
                            sub(b, a),
                            if app().handle.get() == GRIP_MOVE {
                                0
                            } else {
                                app().handle.get()
                            },
                            b,
                        ) as i32)
                    }) != 0,
                );
            }
        }
        return;
    }
    if t != STAIR && dist(a, b) < 1.0f64 {
        return;
    }
    if t == ROOM || t == PATIO || t == DECK || t == RECT_TOOL || t == SITE_BOUNDARY {
        if fabs(a.x - b.x) < 1.0f64 || fabs(a.y - b.y) < 1.0f64 {
            return;
        }
    }
    if t >= EXTERIOR && t <= ROOM {
        if t == ROOM {
            let q: [V; 4] = [a, v(b.x, a.y), b, v(a.x, b.y)];
            {
                let mut i: i32 = 0;
                while i < 4 {
                    if draw_wall(q[i as usize], q[((i + 1) % 4) as usize], EXTERIOR, 0).is_null() {
                        ok = false;
                    }
                    i += 1;
                }
            }
        } else {
            ok = (draw_wall(a, b, t, app().variant.get()) != (null_mut::<c_void>() as *mut Json));
        }
    } else if t == SITE_BOUNDARY {
        let pts: *mut Json = put(
            terrain_edit(),
            c"perimeter".as_ptr().cast_mut(),
            node(ARRAY),
        );
        push(pts, point(a));
        push(pts, point(v(b.x, a.y)));
        push(pts, point(b));
        push(pts, point(v(a.x, b.y)));
    } else if t == SITE_LINE || t == SITE_HILL || t == SITE_VALLEY {
        let line: bool = t == SITE_LINE;
        let draft: *mut Json = node(OBJECT);
        let mut f = PropertyForm::new(if line {
            wide_str!("Elevation Line")
        } else {
            (if t == SITE_HILL {
                wide_str!("Hill")
            } else {
                wide_str!("Valley")
            })
        });
        setnum(
            draft,
            c"value".as_ptr().cast_mut(),
            (if (line as i32) != 0 { 0 } else { 48 }) as f64,
        );
        f.add(
            PropertyTarget::Item,
            PlanRef::from_raw(draft),
            c"value",
            if line {
                wide_str!("Elevation")
            } else {
                (if t == SITE_HILL {
                    wide_str!("Height")
                } else {
                    wide_str!("Depth")
                })
            },
            if line { DISTANCE } else { POSITIVE },
        );
        if !f.edit_private(PlanEdit::from_raw(draft)) {
            drop(draft);
            return;
        }
        let site: *mut Json = terrain_edit();
        o = create(
            site,
            if (line as i32) != 0 {
                c"lines".as_ptr().cast_mut()
            } else {
                c"modifiers".as_ptr().cast_mut()
            },
            null_mut::<i8>(),
        );
        if line {
            setnum(
                o,
                c"z".as_ptr().cast_mut(),
                num(draft, c"value".as_ptr().cast_mut()),
            );
            append_points(o, a, b, false, false);
        } else {
            setstr(
                o,
                c"kind".as_ptr().cast_mut(),
                if t == SITE_HILL {
                    c"hill".as_ptr().cast_mut()
                } else {
                    c"valley".as_ptr().cast_mut()
                },
            );
            setnum(
                o,
                c"height".as_ptr().cast_mut(),
                num(draft, c"value".as_ptr().cast_mut()),
            );
            setpt(o, c"c".as_ptr().cast_mut(), a);
            setnum(o, c"r".as_ptr().cast_mut(), dist(a, b));
        }
        drop(draft);
    } else if t == DIMENSION {
        let rows = unsafe { dimension_rows(DIMENSION, a, b) };
        let level = unsafe { PlanRef::from_raw(p) }
            .field(c"levels")
            .at(app().level.get())
            .id()
            .to_owned();
        insert_dimensions(unsafe { PlanEdit::from_raw(p) }, &level, rows);
    } else if t == STAIR {
        let Some(draft) = editor_stair_draft(
            a,
            b,
            app().drag_ctrl.get() || keydown(17),
            app().press_alt.get(),
        ) else {
            return;
        };
        let floor = PlanRef::from_raw(p)
            .field(c"levels")
            .at(app().level.get())
            .id()
            .to_owned();
        PlanEdit::from_raw(p)
            .append_entity(c"stairs", Some(&floor))
            .merge(draft);
    } else if t == BEAM {
        if dist(a, b) < 6.0f64 {
            return;
        }
        o = create(p, c"beams".as_ptr().cast_mut(), l);
        apply_beam_preset(PlanEdit::from_raw(o), app().beam_preset.get(), a, b);
    } else if t >= COLD && t <= DUCT {
        let kinds: [*mut i8; 4] = [
            c"cold".as_ptr().cast_mut(),
            c"hot".as_ptr().cast_mut(),
            c"drain".as_ptr().cast_mut(),
            c"supply-duct".as_ptr().cast_mut(),
        ];
        let pts: *mut Json = node(ARRAY);
        push(pts, point(a));
        push(pts, point(b));
        o = new_run(p, l, kinds[(t - COLD) as usize], pts, false);
        drop(pts);
    } else if t >= PATIO && t <= DECK {
        let area: bool = t == PATIO || t == DECK;
        o = create(
            p,
            if t == DECK {
                c"decks".as_ptr().cast_mut()
            } else {
                c"paved".as_ptr().cast_mut()
            },
            if t == DECK { l } else { null_mut::<i8>() },
        );
        setstr(
            o,
            c"kind".as_ptr().cast_mut(),
            if t == PATIO {
                c"patio".as_ptr().cast_mut()
            } else {
                (if t == DECK {
                    c"deck".as_ptr().cast_mut()
                } else {
                    (if t == DRIVE {
                        c"driveway".as_ptr().cast_mut()
                    } else {
                        c"sidewalk".as_ptr().cast_mut()
                    })
                })
            },
        );
        if t != DECK {
            setstr(
                o,
                c"shape".as_ptr().cast_mut(),
                if (area as i32) != 0 {
                    c"area".as_ptr().cast_mut()
                } else {
                    c"line".as_ptr().cast_mut()
                },
            );
            setnum(
                o,
                c"width".as_ptr().cast_mut(),
                (if t == DRIVE { 144 } else { 48 }) as f64,
            );
            setnum(o, c"thickness".as_ptr().cast_mut(), 4.0f64);
            setstr(
                o,
                c"material".as_ptr().cast_mut(),
                c"concrete".as_ptr().cast_mut(),
            );
        }
        append_points(o, a, b, area, false);
    } else if t == ARROW {
        o = create(p, c"annotations".as_ptr().cast_mut(), l);
        setstr(o, c"kind".as_ptr().cast_mut(), c"arrow".as_ptr().cast_mut());
        setstr(o, c"head".as_ptr().cast_mut(), c"arrow".as_ptr().cast_mut());
        append_points(o, a, b, false, false);
    } else {
        return;
    }
    select_one(null_mut::<Json>());
    changed(ok);
}

/// Track the last point within the pick radius, as in the original
/// tool. A changed terrain invalidates both a pick and a pending insert.
struct ElevationEdit {
    position: V,
    stamp: u64,
    index: Option<i32>,
    height: Option<f64>,
}
impl ElevationEdit {
    fn capture(drawing: PlanRef, position: V, zoom: f64) -> Self {
        let terrain = drawing.field(c"terrain");
        let points = terrain.field(c"points");
        let index = (0..points.count())
            .rev()
            .find(|&i| dist(points.at(i).point(c"p"), position) * zoom <= 8.);
        Self {
            position,
            stamp: terrain.stamp(0),
            index,
            height: index.map(|i| points.at(i).num(c"z")),
        }
    }

    fn apply(self, mut drawing: PlanEdit, site: PlanRef, z: f64) -> bool {
        let terrain = drawing.view().field(c"terrain");
        let points = terrain.field(c"points");
        if !z.is_finite()
            || self.stamp != terrain.stamp(0)
            || !matches!(points.kind(), NIL | ARRAY)
            || self.index.is_some_and(|i| points.at(i).kind() != OBJECT)
        {
            return false;
        }
        prepare_terrain(&mut drawing, site);
        let mut terrain = drawing.field(c"terrain");
        let mut point = match self.index {
            Some(index) => terrain.into_field(c"points").into_at(index),
            None => {
                let mut row = terrain.append_entity(c"points", None);
                row.set_point(c"p", self.position);
                row
            }
        };
        if point.view().is_null() {
            return false;
        }
        point.set_number(c"z", z);
        true
    }
}

#[test]
fn terrain_picks_use_the_last_hit_and_reject_changed_destinations() {
    let mut drawing = json::Owned::from_bytes(
        br#"{"terrain":{"points":[{"p":{"x":1,"y":2},"z":0},{"p":{"x":4,"y":2},"z":6}]}}"#,
    )
    .unwrap();
    let site = PlanRef::empty();
    let edit = ElevationEdit::capture(drawing.view(), v(1., 2.), 2.);
    assert_eq!(edit.height, Some(6.));
    let insert = ElevationEdit::capture(drawing.view(), v(10., 2.), 2.);
    assert_eq!(insert.height, None);
    assert!(edit.apply(drawing.edit(), site, 45.));
    let stamp = drawing.view().stamp(0);
    assert!(!insert.apply(drawing.edit(), site, 25.));
    assert_eq!(stamp, drawing.view().stamp(0));
    let points = drawing.view().field(c"terrain").field(c"points");
    assert_eq!(points.at(0).num(c"z"), 0.);
    assert_eq!(points.at(1).num(c"z"), 45.);
    let pick = ElevationEdit::capture(drawing.view(), v(1., 2.), 2.);
    drawing.edit().unset(c"terrain");
    assert!(!pick.apply(drawing.edit(), site, 4.));
    assert!(!drawing.view().has(c"terrain"));
}

/// # Safety
/// This is the current editor's placement command. Finish each read
/// of the drawing or its cache before dispatching a dialog or update.
unsafe fn place_elevation(mark: DrawingMark, pos: V) {
    let view = ViewMark::capture();
    // SAFETY: only the value, position and validation data leave this read.
    let pick = ElevationEdit::capture(unsafe { PlanRef::from_raw(plan()) }, pos, tool_zoom());
    let z = pick
        .height
        .unwrap_or_else(|| unsafe { site_default_elevation(pos) });
    let mut draft = json::Owned::empty_object();
    draft.edit().set_number(c"z", z);
    let mut form = PropertyForm::new(wide_str!("Elevation Point"));
    form.add(
        PropertyTarget::Item,
        draft.view(),
        c"z",
        wide_str!("Elevation"),
        DISTANCE,
    );
    // SAFETY: the private draft remains alive even if a nested command
    // changes the document or removes its terrain while the dialog is up.
    if !unsafe { form.edit_private(draft.edit()) }
        || !mark.current()
        || !view.current()
        || app().tool.get() != SITE_POINT
    {
        return;
    }
    let z = draft.view().num(c"z");
    // SAFETY: the plan and the read-only catalog are separate. The edit
    // ends before changing the cache or notifying the application.
    let (drawing, site) = unsafe {
        (
            PlanEdit::from_raw(plan()),
            PlanRef::from_raw(scene_library().data).field(c"site"),
        )
    };
    if pick.apply(drawing, site, z) {
        unsafe {
            site_last_elevation(z);
            changed(true);
        }
    }
}

/// # Safety
/// The editor owns the active document, its caches and window. No
/// outstanding drawing borrows may span this command or its dialogs.
#[no_mangle]
pub unsafe extern "C" fn place_at(pos: V) {
    let Some(mark) = DrawingMark::capture() else {
        return;
    };
    if opening_tool() {
        let placement = unsafe { OpeningTool::active() }.plan_placement(pos, None);
        if !unsafe { PendingOpening::place(placement) } {
            unsafe {
                notice(wide_ptr!(
                    "Choose a clear section of an unlocked wall long enough for this opening."
                ))
            };
        }
        return;
    }
    let item = match app().tool.get() {
        SITE_POINT => {
            unsafe { place_elevation(mark, pos) };
            return;
        }
        BREAK_TOOL => {
            // SAFETY: hit testing and the cut are synchronous. No catalog
            // or drawing borrow survives into the change notification.
            let (mut drawing, lib) = unsafe {
                (
                    PlanEdit::from_raw(plan()),
                    PlanRef::from_raw(scene_library().data),
                )
            };
            let Some(index) =
                editor_wall_slot(drawing.view(), pos, fmax(14. / fmax(0.05, tool_zoom()), 8.))
            else {
                return;
            };
            if group_locked(
                lib,
                drawing.view(),
                c"walls",
                drawing.view().field(c"walls").at(index),
            ) {
                return;
            }
            let ok = cut_wall(&mut drawing, index, pos);
            unsafe { changed(ok) };
            return;
        }
        PLACE if !app().item.get().is_null() => {
            if unsafe { electrical_place(pos) }
                || !mark.current()
                || app().tool.get() != PLACE
                || app().item.get().is_null()
            {
                return;
            }
            let row = unsafe { place_item(pos) };
            if row.is_null() || !mark.current() {
                return;
            }
            row
        }
        PAINT_TOOL => {
            unsafe { paint_click(pos) };
            return;
        }
        TEXT_TOOL => {
            let view = ViewMark::capture();
            let level = unsafe { PlanRef::from_raw(plan()) }
                .field(c"levels")
                .at(mark.level)
                .id()
                .to_owned();
            let mut text = json::Owned::empty_object();
            let mut row = text.edit();
            row.set_text(c"id", &entity_name(b'a'));
            row.set_text(c"levelId", &level);
            row.set_point(c"at", pos);
            row.set_text(c"kind", c"text");
            row.set_text(c"text", c"Text");
            row.set_number(c"size", 8.);
            let mut form = PropertyForm::new(wide_str!("Text Specification"));
            form.add(
                PropertyTarget::Item,
                row.view(),
                c"text",
                wide_str!("Text"),
                LABEL,
            );
            form.add(
                PropertyTarget::Item,
                row.view(),
                c"size",
                wide_str!("Text size"),
                POSITIVE,
            );
            // Only the detached draft can be edited or discarded by this
            // dialog. Reacquire the destination after every nested callback.
            if !unsafe { form.edit_private(row) }
                || !view.current()
                || !mark.current()
                || app().tool.get() != TEXT_TOOL
                || unsafe { PlanRef::from_raw(plan()) }
                    .field(c"levels")
                    .at(mark.level)
                    .id()
                    != level.as_c_str()
            {
                return;
            }
            let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
            drawing.default_array(c"annotations");
            let mut rows = drawing.field(c"annotations");
            let index = rows.view().count();
            if !rows.append_owned(text) {
                return;
            }
            rows.at(index).as_mut_ptr()
        }
        WIRE => {
            unsafe { wire_click(pos, keydown(16)) };
            return;
        }
        _ => return,
    };
    // SAFETY: the new row belongs to this drawing and is no longer borrowed.
    unsafe {
        select_one(item);
        changed(true);
    }
}

fn cancel_tool_input(mut options: PlanEdit<'_>, variant: i32, note: bool) {
    if dim_tool(variant) {
        for key in [c"a", c"b", c"c", c"cursor", c"press", c"start"] {
            options.unset(key);
        }
    }
    if note || note_body(variant) {
        for key in [
            c"attach", c"press", c"from", c"room", c"group", c"target", c"a", c"second",
        ] {
            options.unset(key);
        }
    }
    if variant == CAD_STRETCH {
        options.unset(c"a");
        options.unset(c"b");
    }
    if variant == ARC_TOOL {
        options.unset(c"clicks");
    }
}

fn clear_drag_state(editor: &App) {
    editor.press_button.set(0);
    editor.chorded.set(false);
    editor.chain_press.set(false);
    editor.chain_next.set(false);
    editor.chain_placed.set(false);
    editor.suppress_double.set(false);
    editor.deselected.set(false);
    editor.double_wall.set(false);
    editor.model_hover.set(false);
    editor.alternate_camera.set(false);
    editor.bending.set(false);
    editor.resume_tool.set(false);
    editor.paste.update(|mut state| {
        state.placed = false;
        state
    });
    editor.marquee.set(0);
    editor.copy_mode.set(0);
    editor.edit_step.set(0);
    editor.edit_mode.set(0);
    editor.drag_copy.set(false);
    editor.drag_shift.set(false);
    editor.drag_ctrl.set(false);
    editor.snap_active.set(false);
    editor.drag.set(0);
    editor.chain.set(false);
    editor.clear_typed();
    editor.handle.set(0);
}

/// # Safety
/// The editor thread owns the gesture and its detached scratch trees.
/// Release capture last, as a window procedure may start another gesture.
#[no_mangle]
pub unsafe extern "C" fn cancel_drag() {
    if !editor_available() {
        return;
    }
    let editor = app();
    retire_press();
    unsafe { clear_paint_hover() };
    clear_face_drag();
    if solar_drag(editor.drag_nav.get()) {
        unsafe { cancel_render_preview() };
        editor.drag_nav.set(0);
    }
    cancel_tool_input(
        unsafe { PlanEdit::from_raw(editor.tool_options.get()) },
        editor.variant.get(),
        note_sketch(),
    );
    clear_drag_state(&editor);
    // Detach each owned root before reclaiming it. No tool or gesture
    // pointer is retained across the release notification.
    unsafe {
        std::mem::drop(json::Owned::take_root(editor.arc_track.take()));
        std::mem::drop(json::Owned::take_root(editor.sketch.take()));
        discard_walk_draft();
    }
    reset_wiring();
    release_editor_capture();
    unsafe { redraw() };
}

#[test]
fn cancelling_tool_input_keeps_persistent_options() {
    let mut options =
        json::Owned::from_bytes(br#"{"a":1,"b":2,"press":3,"clicks":4,"width":5}"#).unwrap();
    cancel_tool_input(options.edit(), CAD_STRETCH, false);
    assert!(!options.view().has(c"a") && !options.view().has(c"b"));
    assert!(options.view().has(c"press") && options.view().has(c"clicks"));
    cancel_tool_input(options.edit(), NOTE_CLOUD, true);
    assert!(!options.view().has(c"press"));
    cancel_tool_input(options.edit(), ARC_TOOL, false);
    assert_eq!(options.view().count(), 1);
    assert_eq!(options.view().num(c"width"), 5.);
}

#[no_mangle]
pub unsafe extern "C" fn pointer_motion(raw: V, keys: u64) {
    if !editor_available() {
        return;
    }
    if app().tool.get() == SELECT_TOOL
        && !app().sel.get().is_null()
        && unsafe { with_selected(|row| row.is_null()) }
    {
        // A previous command may already have removed the active item.
        unsafe { select_one(null_mut()) };
        PointerDispatch::current().discard();
        return;
    }
    if app().view.get() == PLAN_VIEW
        && (note_body(app().variant.get()) as i32) != 0
        && app().edit_mode.get() == 0
    {
        note_motion(raw, keys);
        return;
    }
    if app().view.get() == PLAN_VIEW
        && (dim_tool(app().variant.get()) as i32) != 0
        && app().edit_mode.get() == 0
    {
        app().end.set(dim_motion(raw, keys));
        return;
    }
    if app().edit_mode.get() == ZOOM_REGION
        || (((opening_tool() as i32) != 0 || app().variant.get() == WALL_REGION)
            && app().edit_mode.get() == 0)
    {
        app().snap_active.set(false);
        app().end.set(raw);
        return;
    }
    app()
        .drag_ctrl
        .set((keys & 8u64) != 0u64 || (keydown(17) as i32) != 0);
    app()
        .drag_shift
        .set((keys & 4u64) != 0u64 || (keydown(16) as i32) != 0);
    let drawing_path: bool = app().tool.get() == WALK_PATH && app().edit_mode.get() == 0;
    let path = if drawing_path {
        unsafe { PlanRef::from_raw(app().draft_path.get()) }
    } else if app().tool.get() == SELECT_TOOL
        && (100..DIM_GRIP).contains(&app().handle.get())
        && app().selection_len() == 1
    {
        unsafe { PlanRef::from_raw(plan()) }
            .field(c"walkPaths")
            .resolve_child(app().sel.get())
    } else {
        PlanRef::empty()
    };
    if drawing_path || (path.has(c"points") && path.has(c"speed")) {
        let points = path.field(c"points");
        let anchor = if drawing_path {
            points.at(points.count() - 1)
        } else if app().handle.get() % 2 != 0 {
            PlanRef::empty()
        } else {
            let index = (app().handle.get() - 100) / 2;
            points.at(if index != 0 { index - 1 } else { 1 })
        };
        let keep = app().start.get();
        if !anchor.is_null() {
            app().start.set(anchor.xy());
        }
        let constrain = !anchor.is_null() && !app().drag_shift.get();
        app().end.set(snap_position(
            raw,
            constrain,
            app().drag_ctrl.get(),
            drawing_path || keydown(83),
            false,
        ));
        app().start.set(keep);
        return;
    }
    if app().variant.get() >= CAM_PLACE
        && app().variant.get() <= CAM_WALL
        && app().edit_mode.get() == 0
    {
        app().end.set(snap_position(
            raw,
            !app().drag_shift.get() && app().drag.get() == 1,
            app().drag_ctrl.get(),
            true,
            false,
        ));
        return;
    }
    if app().tool.get() == SELECT_TOOL
        && selection_count() == 1
        && !get(app().sel.get(), c"position".as_ptr().cast_mut()).is_null()
        && !get(app().sel.get(), c"target".as_ptr().cast_mut()).is_null()
        && app().drag.get() != 0
        && app().marquee.get() == 0
    {
        app().snap_active.set(false);
        if app().handle.get() == 1 || app().handle.get() == 2 {
            let s: *mut Json = get(app().sel.get(), c"section".as_ptr().cast_mut());
            let keep: V = app().start.get();
            app().start.set(if !s.is_null() {
                pt(
                    s,
                    if app().handle.get() == 1 {
                        c"b".as_ptr().cast_mut()
                    } else {
                        c"a".as_ptr().cast_mut()
                    },
                )
            } else {
                camera_xz(
                    app().sel.get(),
                    if app().handle.get() == 1 {
                        c"target".as_ptr().cast_mut()
                    } else {
                        c"position".as_ptr().cast_mut()
                    },
                )
            });
            app().end.set(snap_position(
                raw,
                !app().drag_shift.get(),
                app().drag_ctrl.get(),
                (s != (null_mut::<c_void>() as *mut Json) || (keydown(83) as i32) != 0),
                false,
            ));
            app().start.set(keep);
        } else if app().handle.get() == GRIP_ROTATE {
            app().end.set(raw);
        } else {
            app().end.set(add(
                app().start.get(),
                snap_position(
                    sub(raw, app().start.get()),
                    false,
                    app().drag_ctrl.get(),
                    true,
                    false,
                ),
            ));
        }
        return;
    }
    let wall: bool = app().tool.get() == SELECT_TOOL
        && selection_count() == 1
        && !get(app().sel.get(), c"a".as_ptr().cast_mut()).is_null()
        && !get(app().sel.get(), c"thickness".as_ptr().cast_mut()).is_null()
        && find_id(
            get(plan(), c"walls".as_ptr().cast_mut()),
            id(app().sel.get()),
        ) == app().sel.get();
    if app().tool.get() == SELECT_TOOL
        && (app().handle.get() == GRIP_NOTE_TIP
            || app().handle.get() >= LEADER_GRIP
            || app().handle.get() == DIM_ADD_GRIP)
    {
        app().end.set(snap_position(
            raw,
            false,
            app().drag_ctrl.get(),
            keydown(83),
            app().drag_shift.get(),
        ));
    } else if (wall as i32) != 0 && (app().handle.get() == 1 || app().handle.get() == 2) {
        let original: V = app().start.get();
        app().start.set(pt(
            app().sel.get(),
            if app().handle.get() == 1 {
                c"b".as_ptr().cast_mut()
            } else {
                c"a".as_ptr().cast_mut()
            },
        ));
        let target: V = snap_position(
            raw,
            true,
            app().drag_ctrl.get(),
            keydown(83),
            app().drag_shift.get(),
        );
        app().start.set(original);
        let walls = PlanRef::from_raw(plan()).field(c"walls");
        let selected = walls.resolve_child(app().sel.get());
        if !selected.is_null() {
            app().end.set(wall_target(
                walls,
                selected,
                app().handle.get() == 2,
                target,
                app().drag_ctrl.get(),
                tool_zoom(),
            ));
        }
        if app().snap_active.get() {
            app().snapped.set(app().end.get());
        }
    } else if (wall as i32) != 0
        && (app().handle.get() == 0 || app().handle.get() == GRIP_MOVE)
        && app().marquee.get() == 0
        && !app().drag_copy.get()
    {
        app().snap_active.set(false);
        let drawing = PlanRef::from_raw(plan());
        let wall = drawing.field(c"walls").resolve_child(app().sel.get());
        let snap = WallSnap::new(
            drawing,
            PlanRef::from_raw(app().prefs.get()),
            tool_zoom(),
            app().drag_ctrl.get(),
            app().drag_shift.get(),
        );
        let start = app().start.get();
        app()
            .end
            .set(add(start, snap.delta(wall, sub(raw, start), keydown(18))));
    } else if app().tool.get() == SELECT_TOOL
        && app().handle.get() == GRIP_EDGE
        && (is(
            app().sel.get(),
            c"kind".as_ptr().cast_mut(),
            c"circle".as_ptr().cast_mut(),
        ) as i32)
            != 0
        && (cad_selected(app().sel.get()) as i32) != 0
    {
        app().end.set(snap_position(
            raw,
            false,
            app().drag_ctrl.get(),
            keydown(83),
            false,
        ));
    } else if app().tool.get() == SELECT_TOOL && app().handle.get() == GRIP_SITE_REFERENCE {
        app().end.set(snap_position(
            raw,
            false,
            app().drag_ctrl.get(),
            keydown(83),
            false,
        ));
    } else if app().tool.get() == SELECT_TOOL
        && (app().handle.get() == 0
            || app().handle.get() >= DIM_LABEL_GRIP
            || (app().handle.get() >= 100 && !run_info(app().sel.get()).is_null())
            || (app().handle.get() >= GRIP_MOVE && app().handle.get() < GRIP_END))
    {
        app().end.set(raw);
        app().snap_active.set(false);
        if (app().handle.get() == GRIP_MOVE || app().handle.get() == 0)
            && app().marquee.get() == 0
            && !app().sel.get().is_null()
            && (selection_count() > 1 || (app().drag_copy.get() as i32) != 0)
            && !app().drag_ctrl.get()
            && (option(app().prefs.get(), c"gridSnaps".as_ptr().cast_mut(), true) as i32) != 0
        {
            let grid: f64 = clamp(
                number(
                    app().prefs.get(),
                    c"grid".as_ptr().cast_mut(),
                    if units(plan()) >= MM {
                        (10.0f64 / 25.4f64)
                    } else {
                        1.0f64
                    },
                ),
                0.001f64,
                12000.0f64,
            );
            let delta: V = sub(raw, app().start.get());
            app().end.set(add(
                app().start.get(),
                mul(v(round(delta.x / grid), round(delta.y / grid)), grid),
            ));
        }
    } else {
        app().end.set(snap_position(
            raw,
            app().tool.get() != SELECT_TOOL
                && !(app().tool.get() == STAIR && app().stair_kind.get() == 7),
            app().drag_ctrl.get(),
            keydown(83),
            app().drag_shift.get(),
        ));
    }
    if app().variant.get() == GABLE_LINE {
        app().end.set(gable_target(
            app().start.get(),
            app().end.get(),
            app().drag_ctrl.get(),
        ));
        if app().snap_active.get() {
            app().snapped.set(app().end.get());
        }
    }
}

unsafe fn context_click() {
    let mut hit: *mut Json = pick_frame_member(app().mouse.get(), pick(app().mouse.get()));
    if hit.is_null() {
        hit = room_at_point(app().mouse.get());
    }
    let already_selected: bool = !hit.is_null() && (selected(hit) as i32) != 0;
    if !hit.is_null() {
        app().have_click.set(true);
        app().last_click.set(app().mouse.get());
        if !already_selected {
            select_one(hit);
            if !get(hit, c"curve".as_ptr().cast_mut()).is_null() {
                select_curve(hit);
            }
            app().context_selection.set(true);
        }
    }
    let Some(target) = PropertyMark::capture() else {
        return;
    };
    update_ui();
    redraw();
    if !target.current() {
        return;
    }
    let mode = PlanRef::from_raw(app().prefs.get()).text(c"contextMenus");
    if mode == c"off" || !hit.is_null() && !already_selected && mode == c"twice" {
        update_ui();
        return;
    }
    let Some(menu) = ToolMenu::new() else {
        return;
    };
    if !hit.is_null() && !app().sel.get().is_null() {
        editing_commands(&menu);
        menu.separator();
        menu.command(COPY_ITEM, wide_str!("Copy"), CopyAccess::capture().copy);
        menu.command(ROTATE_ITEM, wide_str!("Rotate 90°"), can_rotate_items());
        if PlanRef::from_raw(app().sel.get()).is(c"kind", c"text") {
            menu.command(NOTE_ADD_LEADER, wide_str!("Add Leader"), true);
        }
    } else {
        menu.command(FIT, wide_str!("Fill Window\tF6"), true);
        menu.command(FIT_BUILDING, wide_str!("Fill Window Building Only"), true);
        menu.command(
            ZOOM_BACK,
            wide_str!("Undo Zoom"),
            app().zoom_count.get() != 0,
        );
    }
    if room_at(app().faces.as_ptr(), app().mouse.get()) >= 0 {
        menu.command(DIM_AUTO_ROOM, wide_str!("Auto Room Dimensions"), true);
        if let Some(rooms) = ToolMenu::new() {
            let types = available_room_types(
                PlanRef::from_raw(scene_library().data),
                PlanRef::from_raw(plan()),
            );
            for (i, entry) in types
                .view()
                .children()
                .take((WALL_TYPES - ROOM_TYPES) as usize)
                .enumerate()
            {
                let mut label = [0; 128];
                write_wide(&mut label, entry.text(c"label"));
                rooms.command(ROOM_TYPES + i as i32, &label, true);
            }
            menu.submenu(rooms, wide_str!("Room Type"));
        }
    }
    let mut p = tagPOINT::default();
    let owner = app().main.get();
    if GetCursorPos(&mut p) == 0 || !target.current() {
        return;
    }
    let cmd = menu.choose(owner, p);
    // Keep asynchronous WM_COMMAND delivery, but never post an action
    // chosen for a selection retired by the popup's nested message loop.
    if cmd > 0 && target.current() && owner == app().main.get() {
        PostMessageW(owner, 273, cmd as u64, 0);
    }
}

/* A right press stays undecided until it moves past the tool's drag threshold.
Losing it must leave any drawing that preceded the press alone. */

#[no_mangle]
pub unsafe extern "C" fn abort_pointer() {
    app().chorded.set(false);
    if app().drag.get() == 0 {
        return;
    }
    if app().drag.get() == 4 || app().drag.get() == 2 {
        app().drag.set(0);
        retire_press();
        release_editor_capture();
    } else {
        cancel_drag();
    }
    update_ui();
    redraw();
}

unsafe fn chord_cancel() {
    let keep: bool = (app().drag.get() == 1
        && ((app().press_moved.get() as i32) != 0 || app().press_button.get() == 2u32))
        || app().edit_mode.get() != 0
        || app().copy_mode.get() != 0
        || (app().bending.get() as i32) != 0;
    cancel_drag();
    if !keep {
        select_one(null_mut::<Json>());
    }
    app().chorded.set(true);
    update_ui();
    redraw();
}

/* Use the same live drawing state on mouse moves and on modifier changes.
A click-to-click tool can have a draft even when no button is down. */

unsafe fn tool_hover(pixel: V, keys: u64) {
    let t: i32 = app().tool.get();
    if app().edit_mode.get() == POSITION_PASTE && app().drag.get() == 0 {
        hover_paste(
            app().mouse.get(),
            (keys & 8u64) != 0 || (keydown(17) as i32) != 0,
            keydown(83),
        );
    } else if t == PAINT_TOOL && app().drag.get() == 0 {
        app().snap_active.set(false);
        paint_motion(app().mouse.get(), pixel);
    } else if ((note_sketch() as i32) != 0
        || (note_body(app().variant.get()) as i32) != 0
        || app().variant.get() == NOTE_POINT
        || app().variant.get() == NOTE_MARK
        || app().variant.get() == NOTE_LIST)
        && (app().drag.get() == 0 || app().drag.get() == DRAG_NOTE)
        && app().edit_mode.get() == 0
        && app().view.get() == PLAN_VIEW
    {
        note_motion(app().mouse.get(), keys);
    } else if (dim_tool(app().variant.get()) as i32) != 0
        && app().drag.get() == 0
        && app().edit_mode.get() == 0
        && app().view.get() == PLAN_VIEW
    {
        app().end.set(dim_motion(app().mouse.get(), keys));
    } else if (cad_picking() as i32) != 0 && app().drag.get() == 0 {
        cad_edit_motion(app().mouse.get(), keys);
    } else if (t == WALK_PATH || app().variant.get() == WALL_REGION)
        && app().drag.get() == 0
        && app().edit_mode.get() == 0
    {
        pointer_motion(app().mouse.get(), keys);
    } else if (cad_drawing() as i32) != 0 && (app().drag.get() == 0 || app().drag.get() == DRAG_CAD)
    {
        cad_hover(app().mouse.get(), keys);
    } else if (run_drawing() as i32) != 0 && (app().drag.get() == 0 || app().drag.get() == DRAG_RUN)
    {
        run_motion(app().mouse.get(), keys);
    } else if (site_sketch() as i32) != 0
        && (app().drag.get() == 0 || app().drag.get() == DRAG_SITE)
    {
        site_motion(app().mouse.get(), keys);
    } else if app().drag.get() == 0 && !app().chain.get() {
        app().snap_active.set(false);
        if t != SELECT_TOOL
            && !opening_tool()
            && app().view.get() == PLAN_VIEW
            && (option(app().prefs.get(), c"showSnap".as_ptr().cast_mut(), true) as i32) != 0
        {
            snap(app().mouse.get(), false);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn pointer_modifiers() {
    if app().view.get() != PLAN_VIEW
        || (app().chorded.get() as i32) != 0
        || app().drag.get() == 2
        || app().drag.get() == 3
        || app().drag.get() == 4
    {
        return;
    }
    if app().drag.get() == 1 || (app().chain.get() as i32) != 0 {
        pointer_motion(app().mouse.get(), 0u64);
    } else if app().drag.get() == 0
        && app().edit_mode.get() != POSITION_PASTE
        && (app().tool.get() == SELECT_TOOL || (opening_tool() as i32) != 0)
    {
        return;
    }
    tool_hover(app().last.get(), 0u64);
    status();
    redraw();
}

fn wall_gesture() -> bool {
    return (drawing_wall() as i32) != 0
        && app().variant.get() != WALL_REGION
        && app().variant.get() != WALL_HATCH
        && !app().bending.get()
        && app().sketch_done.get().is_none();
}

fn chain_tool() -> bool {
    return ((wall_gesture() as i32) != 0
        && !(app().variant.get() >= CURVE_EXT && app().variant.get() <= CURVE_PONY));
}

unsafe fn end_selection() -> bool {
    if app().sel.get().is_null()
        || app().tool.get() == SELECT_TOOL
        || (app().chain.get() as i32) != 0
    {
        return false;
    }
    let wall: bool = wall_gesture();
    if !wall && !app().context_selection.get() {
        return false;
    }
    let hit: *mut Json = pick_plan(app().mouse.get(), wall, true);
    if !hit.is_null() && (wall as i32) != 0 {
        return false;
    }
    select_one(null_mut::<Json>());
    update_ui();
    redraw();
    app().deselected.set(hit.is_null());
    return hit.is_null();
}

unsafe fn start_wall_press(right: bool) {
    app().chain_press.set(app().chain.get());
    app().chain_next.set(
        (chain_tool() as i32) != 0
            && ((app().chain.get() as i32) != 0
                || (app().press_alt.get() as i32) != 0
                || (right as i32) != 0
                || app().variant.get() == DRAW_RAILING),
    );
    let raw: V = world(app().press_pixel.get());
    if !app().chain.get() {
        app().chain_placed.set(false);
        app().start.set(snap_position(
            raw,
            false,
            (app().press_keys.get() & 8u64) != 0 || (keydown(17) as i32) != 0,
            keydown(83),
            (app().press_keys.get() & 4u64) != 0 || (keydown(16) as i32) != 0,
        ));
        app().chain_start.set(app().start.get());
        app().end.set(app().start.get());
    } else {
        pointer_motion(raw, app().press_keys.get());
    }
}

fn minimum_wall_length(width: f64) -> f64 {
    return fmax(
        fmax(width / 2.0f64, 1.0f64),
        4.0f64 / fmax(tool_zoom(), 0.01f64),
    );
}

unsafe fn chain_end(mut end: V, exact: bool) {
    let continuous: bool = (app().chain.get() as i32) != 0 || (app().chain_next.get() as i32) != 0;
    let mut a: V = app().start.get();
    let rooms: i32 = app().faces.get().n;
    let width: f64 = WallTool::current().width(PlanRef::from_raw(plan()));
    app().clear_typed();
    if !app().chain_placed.get() {
        a = trim_wall_end(end, a, width);
    }
    end = trim_wall_end(a, end, width);
    if (dist(a, end)
        < (if (exact as i32) != 0 {
            1.0f64
        } else {
            minimum_wall_length(width)
        }))
    {
        app().chain.set(continuous);
        app().end.set(app().start.get());
        if exact {
            notice(wide_ptr!("Wall lengths must be at least one inch."));
        }
        return;
    }
    if !app().chain_placed.get() {
        app().chain_start.set(a);
    }
    if !wall_covered(a, end, WallTool::current().kind() == DIVIDER) {
        select_one(null_mut::<Json>());
        finish_line(a, end);
        if chain_tool() {
            select_one(null_mut::<Json>());
        }
    } else if !app().status.get().is_null() {
        SetWindowTextW(
            app().status.get(),
            wide_ptr!("Another wall already covers that length."),
        );
    }
    let loop_: bool = dist(app().chain_start.get(), end) < 0.5f64;
    let closed: bool = (if app().variant.get() == DRAW_RAILING {
        (loop_ as i32)
    } else {
        ((((loop_ as i32) != 0 || app().faces.get().n > rooms)
            && (option(
                app().prefs.get(),
                c"stopWhenConnected".as_ptr().cast_mut(),
                true,
            ) as i32)
                != 0) as i32)
    }) != 0;
    app().chain.set((continuous as i32) != 0 && !closed);
    app().chain_placed.set(app().chain.get());
    app().start.set({
        let value = end;
        app().end.set(value);
        value
    });
    update_ui();
    redraw();
}

unsafe fn wall_release(pixel: V, keys: u64, right: bool) {
    let dragged: bool = dist(app().press_pixel.get(), pixel) > (ui_px(6) as f64);
    let dbl: bool = app().double_wall.get();
    app().double_wall.set(false);
    if (app().chain_press.get() as i32) != 0 || (app().chain.get() as i32) != 0 {
        app().suppress_double.set(true);
        pointer_motion(app().mouse.get(), keys);
        if !dragged && dist(app().start.get(), app().end.get()) < 0.01f64 {
            app().chain.set(false);
            app().chain_placed.set(false);
            app().clear_typed();
        } else {
            chain_end(app().end.get(), false);
        }
    } else if dragged {
        if chain_tool() {
            chain_end(app().end.get(), false);
        } else if dist(app().start.get(), app().end.get())
            >= minimum_wall_length(WallTool::current().width(PlanRef::from_raw(plan())))
        {
            select_one(null_mut::<Json>());
            finish_line(app().start.get(), app().end.get());
        }
    } else if !right && (app().chain_next.get() as i32) != 0 {
        app().chain.set(true);
        app().end.set(app().start.get());
        select_one(null_mut::<Json>());
    } else if !right {
        let w: *mut Json = pick_plan(app().mouse.get(), true, true);
        app().have_click.set(true);
        app().last_click.set(app().mouse.get());
        if (dbl as i32) != 0 && !w.is_null() {
            select_one(w);
            properties(SPEC);
        } else if (keys & 8u64) != 0 {
            if !w.is_null() {
                toggle_selection(w);
            }
        } else if (keys & 4u64) != 0 {
            if !w.is_null() && !selected(w) {
                toggle_selection(w);
            }
        } else {
            select_one(w);
            if !get(w, c"curve".as_ptr().cast_mut()).is_null() {
                select_curve(w);
            }
        }
    }
    app().chain_press.set({
        let value = false;
        app().chain_next.set(value);
        value
    });
    update_ui();
    redraw();
}

#[no_mangle]
pub extern "C" fn screen_angle(a: V, b: V) -> f64 {
    let degrees: f64 = (atan2(a.y - b.y, b.x - a.x) * 180.0f64) / 3.141592653589793f64;
    return fmod(
        round((degrees + 360.0f64) * 1000.0f64) / 1000.0f64,
        360.0f64,
    );
}

unsafe fn release_wall_press() -> bool {
    app().chain_press.set(false);
    app().clear_typed();
    unsafe { PointerDispatch::release(app().canvas.get(), app().drag.get()) }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Coordinates {
    Polar,
    Absolute,
    Relative,
}

const COORDINATE_PAIRS: [(Coordinates, [&CStr; 2]); 3] = [
    (Coordinates::Polar, [c"distance", c"angle"]),
    (Coordinates::Absolute, [c"x", c"y"]),
    (Coordinates::Relative, [c"dx", c"dy"]),
];

impl Coordinates {
    fn read(name: &CStr) -> Self {
        match name.to_bytes() {
            b"absolute" => Self::Absolute,
            b"relative" => Self::Relative,
            _ => Self::Polar,
        }
    }

    fn key(self) -> &'static CStr {
        match self {
            Self::Polar => c"polar",
            Self::Absolute => c"absolute",
            Self::Relative => c"relative",
        }
    }

    fn point(self, start: V, [x, y]: [f64; 2]) -> V {
        match self {
            Self::Polar => add(start, rotate(v(x, 0.), -y * std::f64::consts::PI / 180.)),
            Self::Absolute => v(x, y),
            Self::Relative => add(start, v(x, y)),
        }
    }

    fn values(self, start: V, end: V) -> [f64; 2] {
        let delta = sub(end, start);
        match self {
            Self::Polar => [length(delta), screen_angle(start, end)],
            Self::Absolute => [end.x, end.y],
            Self::Relative => [delta.x, delta.y],
        }
    }
}

#[derive(Clone, Copy)]
struct LocationEdit {
    start: V,
    end: V,
    mode: Coordinates,
    line: bool,
    values: [[f64; 2]; 3],
}

impl LocationEdit {
    fn new(cmd: i32, start: V, end: V, preference: Coordinates) -> Self {
        let mode = match cmd {
            CAD_INPUT_LINE => Coordinates::Polar,
            CAD_INPUT_POINT => Coordinates::Absolute,
            _ => preference,
        };
        Self {
            start,
            end,
            mode,
            line: cmd == CAD_INPUT_LINE,
            values: COORDINATE_PAIRS.map(|(kind, _)| kind.values(start, end)),
        }
    }

    fn initial(self) -> json::Owned {
        let mut values = json::Owned::empty_object();
        values.edit().set_text(c"mode", self.mode.key());
        for ((_, keys), pair) in COORDINATE_PAIRS.into_iter().zip(self.values) {
            for (key, value) in keys.into_iter().zip(pair) {
                values.edit().set_number(key, value);
            }
        }
        values
    }

    fn update(&mut self, mut changes: PlanEdit<'_>) -> [[bool; 2]; 3] {
        let inputs = changes.view();
        let previous = self.mode;
        if !inputs.text(c"mode").is_empty() {
            self.mode = Coordinates::read(inputs.text(c"mode"));
        }
        let start = v(
            inputs.number(c"sx", self.start.x),
            inputs.number(c"sy", self.start.y),
        );
        // Interpret any pending input using the mode that displayed it.
        // Preserve the user's exact pair while the other two are derived.
        for ((kind, keys), pair) in COORDINATE_PAIRS.into_iter().zip(&mut self.values) {
            if kind != previous {
                continue;
            }
            let next = [
                inputs.number(keys[0], pair[0]),
                inputs.number(keys[1], pair[1]),
            ];
            if dist(start, self.start) > 1e-9
                || (next[0] - pair[0]).abs() > 1e-10
                || (next[1] - pair[1]).abs() > 1e-10
            {
                self.start = start;
                self.end = kind.point(start, next);
            }
            *pair = next;
        }

        std::array::from_fn(|i| {
            let (kind, keys) = COORDINATE_PAIRS[i];
            let prior = self.values[i];
            if kind != previous {
                self.values[i] = kind.values(start, self.end);
            }
            std::array::from_fn(|j| {
                let value = self.values[i][j];
                changes.set_number(keys[j], value);
                if kind == previous {
                    self.mode != previous
                } else {
                    (prior[j] - value).abs() > 1e-9
                }
            })
        })
    }

    fn error(self) -> Option<&'static [u16]> {
        if !self.end.x.is_finite()
            || !self.end.y.is_finite()
            || self.end.x.abs() > 1e7
            || self.end.y.abs() > 1e7
        {
            Some(wide_str!(
                "The end point is outside the supported drawing area."
            ))
        } else if self.line && dist(self.end, self.start) < 0.1 - 1e-8 {
            Some(wide_str!("Enter a line at least 0.1 inch long."))
        } else {
            None
        }
    }

    fn result(self) -> (V, V) {
        let end = if self.mode == Coordinates::Polar {
            v(
                floor(self.end.x * 1000. + 0.5) / 1000.,
                floor(self.end.y * 1000. + 0.5) / 1000.,
            )
        } else {
            self.end
        };
        (self.start, end)
    }
}

extern "C" fn location_changed(h: *mut c_void, changes: *mut Json, context: *mut c_void) {
    let Some(state) = InspectorContext::<std::cell::Cell<LocationEdit>>::lookup(context) else {
        return;
    };
    let Some(ui) = InspectorUpdate::for_edit(h, changes, context) else {
        return;
    };
    let mut edit = state.get();
    let Some(refresh) = ui.edit(|fields| edit.update(fields)) else {
        return;
    };
    state.set(edit);
    // Publish the complete result before enabling controls can send messages.
    ui.validation(edit.error());
    for ((kind, keys), flags) in COORDINATE_PAIRS.into_iter().zip(refresh) {
        for (key, update) in keys.into_iter().zip(flags) {
            ui.enable(key, kind == edit.mode);
            if update {
                ui.refresh(key);
            }
        }
    }
}

fn coordinate_fields(cmd: i32, drawing: PlanRef<'_>, start: V) -> InspectorFields {
    let (page, x_label, y_label): (&[u16], &[u16], &[u16]) = match cmd {
        CAD_INPUT_LINE => (
            wide_str!("Line"),
            wide_str!("Start X"),
            wide_str!("Start Y"),
        ),
        CAD_INPUT_POINT => (
            wide_str!("Coordinate"),
            wide_str!("Current X"),
            wide_str!("Current Y"),
        ),
        _ => (
            wide_str!("Location"),
            wide_str!("Start X"),
            wide_str!("Start Y"),
        ),
    };
    let mut fields = InspectorFields::default();
    fields
        .add(page, c"mode", wide_str!("Use"), CHOICE)
        .options(c"polar=Distance and angle|absolute=Absolute position|relative=From start");
    fields
        .add(page, c"distance", wide_str!("Distance"), DISTANCE)
        .range(0., 0., 1e7);
    fields
        .add(page, c"angle", wide_str!("Angle from east"), ANGLE_VALUE)
        .range(0., -360., 360.);
    let fields_xy: [(&CStr, &[u16]); 4] = [
        (c"x", wide_str!("Absolute X")),
        (c"y", wide_str!("Absolute Y")),
        (c"dx", wide_str!("X from start")),
        (c"dy", wide_str!("Y from start")),
    ];
    for (key, label) in fields_xy {
        fields.add(page, key, label, DISTANCE).range(0., -1e7, 1e7);
    }
    for (key, label, value) in [(c"sx", x_label, start.x), (c"sy", y_label, start.y)] {
        let kind = if cmd == CAD_INPUT_LINE {
            DISTANCE
        } else {
            READ_FIELD
        };
        let field = fields.add(page, key, label, kind).range(value, -1e7, 1e7);
        if kind == READ_FIELD {
            let length =
                CString::new(plan_length_text(drawing, value).as_bytes()).unwrap_or_default();
            field.options(&length);
        }
    }
    fields
}

/// # Safety
/// Called from the UI thread with live editor preferences and catalog.
/// No drawing borrow or address into a dialog descriptor crosses dispatch.
pub(crate) unsafe fn input_location(cmd: i32, start: V, end: V) -> Option<(V, V)> {
    let source = PointerDispatch::current();
    let preference = unsafe { PlanRef::from_raw(app().prefs.get()) }
        .text(c"walls.enterCoordinates")
        .to_owned();
    let initial = LocationEdit::new(cmd, start, end, Coordinates::read(&preference));
    let mut draft = initial.initial();
    let mut fields = coordinate_fields(cmd, unsafe { PlanRef::from_raw(plan()) }, start);
    let state = std::rc::Rc::new(std::cell::Cell::new(initial));
    let context = InspectorContext::register(state.clone())?;
    let title: &[u16] = match cmd {
        CAD_INPUT_LINE => wide_str!("New CAD Line"),
        CAD_INPUT_POINT => wide_str!("New CAD Point"),
        _ => wide_str!("Enter Coordinates"),
    };
    let options = Inspector {
        context: context.token(),
        on_edit: Some(location_changed),
        ..Default::default()
    };
    let accepted = unsafe { fields.edit_using(title, &mut draft, options) };
    if PointerDispatch::current() != source {
        return None;
    }
    let edit = state.get();
    if !matches!(cmd, CAD_INPUT_LINE | CAD_INPUT_POINT) {
        // Remember the chosen wall entry mode even on Cancel. Preserve
        // changes made from another dialog while this window was open.
        let mut prefs = unsafe { PlanEdit::from_raw(app().prefs.get()) };
        if prefs.view().text(c"walls.enterCoordinates") == preference.as_c_str() {
            prefs.set_text(c"walls.enterCoordinates", edit.mode.key());
        }
    }
    (accepted && edit.error().is_none()).then(|| edit.result())
}

/// # Safety
/// The non-null points are readable and writable for the whole modal
/// call. They must not belong to replaceable drawing or dialog storage.
#[no_mangle]
pub unsafe extern "C" fn enter_location(cmd: i32, a: *mut V, b: *mut V) -> bool {
    if !editor_available() || a.is_null() || b.is_null() {
        return false;
    }
    let Some((start, end)) = (unsafe { input_location(cmd, a.read(), b.read()) }) else {
        return false;
    };
    unsafe {
        a.write(start);
        b.write(end);
    }
    true
}

#[test]
fn pending_coordinate_changes_use_the_previous_mode_before_switching() {
    let mut edit = LocationEdit::new(
        CAD_INPUT_LINE,
        v(60., -12.),
        v(180., -12.),
        Coordinates::Relative,
    );
    let mut changes = json::Owned::from_bytes(
        br#"{"mode":"relative","sx":50,"sy":36,"distance":100,"angle":180}"#,
    )
    .unwrap();
    edit.update(changes.edit());
    assert_eq!(edit.end.x, -50.);
    assert!((edit.end.y - 36.).abs() < 1e-9);
    assert_eq!(changes.view().num(c"dx"), -100.);
    changes.edit().set_number(c"dx", 0.);
    edit.update(changes.edit());
    assert!(edit.error().is_some());
    changes.edit().set_number(c"dy", 84.);
    edit.update(changes.edit());
    assert!(edit.error().is_none());
    assert_eq!(changes.view().num(c"angle"), 270.);
    assert_eq!(edit.result().1.y, 120.);
}

#[no_mangle]
pub unsafe extern "C" fn wall_coordinates() -> bool {
    if !chain_tool() || (app().drag.get() != 1 && !app().chain.get()) {
        return false;
    }
    let start: V = app().start.get();
    let mut b: V = app().end.get();
    if dist(start, b) < 0.5f64 {
        b = add(start, v(120.0f64, 0.0f64));
    }
    if !release_wall_press() {
        return true;
    }
    let source = PointerDispatch::current();
    let next = input_location(0, start, b);
    if source != PointerDispatch::current() {
        return true;
    }
    if let Some((_, end)) = next.filter(|(a, b)| dist(*a, *b) > 1e-6) {
        chain_end(end, true);
    }
    app().chain_next.set(false);
    redraw();
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn typed_length() {
    let entry = field_number(fixed_cstr(&app().typed.get()), DISTANCE, units(plan()));
    let Some(len) = entry.filter(|&x| x > 0.0) else {
        app().clear_typed();
        notice(wide_ptr!("Enter a positive length, such as 12'6 or 3.2m."));
        return;
    };
    let dir: V = if dist(app().end.get(), app().start.get()) > 0.001f64 {
        unit(sub(app().end.get(), app().start.get()))
    } else {
        v(1.0f64, 0.0f64)
    };
    let end: V = add(app().start.get(), mul(dir, len));
    if chain_tool() {
        if !release_wall_press() {
            return;
        }
        chain_end(end, true);
        app().chain_next.set(false);
    } else {
        cancel_drag();
        finish_line(app().start.get(), end);
    }
}

// Windows sends focus and capture notifications synchronously. Remember
// identities and content, never borrows, while another handler can edit the
// scene. Each new press or cancellation retires the previous dispatch.
thread_local! {
    static PRESS_SEQUENCE: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    static HELD_SELECTION: std::cell::Cell<Option<HeldSelection>> = const { std::cell::Cell::new(None) };
}

fn retire_press() {
    PRESS_SEQUENCE.set(PRESS_SEQUENCE.get().wrapping_add(1));
    HELD_SELECTION.set(None);
}

#[derive(PartialEq, Eq)]
struct HeldSelection {
    drawing: Option<DrawingMark>,
    rows: Vec<(*mut Json, u64)>,
}

impl HeldSelection {
    /// # Safety
    /// The editor thread owns the active drawing and preview roots. The
    /// selection itself may be stale, so find each row via its owner.
    unsafe fn read() -> Option<Self> {
        let editor = app();
        let rows = unsafe { selected_items(PlanRef::from_raw(plan()), &editor) }?
            .into_iter()
            .map(|item| (item.row.as_ptr().cast_mut(), item.row.stamp(0)))
            .collect();
        Some(Self {
            drawing: DrawingMark::capture(),
            rows,
        })
    }
}

/// Identity and contents of the editor that opened a property dialog.
/// A nested native callback can change the selection or edit a draft
/// without creating a new history entry. Check both before publishing.
pub(crate) struct PropertyMark {
    view: ViewMark,
    selection: HeldSelection,
    stamp: u64,
}

impl PropertyMark {
    /// # Safety
    /// Run on the editor thread while its plan and temporary stores are
    /// readable. The selection itself is validated through those stores.
    pub(crate) unsafe fn capture() -> Option<Self> {
        if !on_editor_thread() {
            return None;
        }
        let selection = unsafe { HeldSelection::read() }?;
        selection.drawing?;
        Some(Self {
            view: ViewMark::capture(),
            selection,
            stamp: unsafe { PlanRef::from_raw(plan()) }.stamp(0),
        })
    }

    /// # Safety
    /// The current editor's roots must be live. The old plan and selection
    /// may have been replaced or destroyed while a modal dialog was open.
    pub(crate) unsafe fn current(&self) -> bool {
        self.selection.drawing.is_some_and(DrawingMark::current)
            && self.view.current()
            && unsafe { HeldSelection::read() }.as_ref() == Some(&self.selection)
            && unsafe { PlanRef::from_raw(plan()) }.stamp(0) == self.stamp
    }
}

/// # Safety
/// Run with a live desktop on the editing thread. Resolve the destination
/// again after a workspace switch or mouse capture notification.
pub unsafe fn switch_editor_floor(index: i32) {
    if !on_editor_thread() {
        return;
    }
    let editor = app();
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let identity = drawing.field(c"levels").at(index).as_ptr().cast_mut();
    let Some(mut destination) = DrawingRow::capture(drawing, c"levels", identity) else {
        return;
    };
    if !workspace_active().is_null() {
        unsafe { show_view(PLAN_VIEW) };
        destination = destination.on_floor(editor.level.get());
        if !workspace_active().is_null()
            || destination.locate(unsafe { PlanRef::from_raw(plan()) }) != Some(index)
        {
            return;
        }
    }
    let view = ViewMark::capture();
    unsafe { cancel_drag() };
    if !view.current() {
        return;
    }
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    if destination.locate(drawing) != Some(index) {
        return;
    }
    let levels = drawing.field(c"levels");
    let old = levels.at(editor.level.get()).num(c"elevation");
    let floor = levels.at(index);
    editor.level.set(index);
    if editor.view.get() == WALK_VIEW && !walk_playing() {
        let delta = if walker_view() {
            (unsafe { walking_height(drawing, floor, editor.target.get()) })
                - editor.walk_base.get()
        } else {
            floor.num(c"elevation") - old
        };
        editor.eye.update(|z| z + delta);
        editor.walk_base.update(|z| z + delta);
        unsafe { PlanEdit::from_raw(editor.lens.get()) }.set_text(c"levelId", floor.id());
        editor.camera_moved.set(true);
    }
    editor.clear_selection();
    let current = destination.on_floor(index);
    unsafe { refresh_editor() };
    if !view.current() {
        return;
    }
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    if current.locate(drawing) != Some(index) {
        return;
    }
    if editor.view.get() == FLOOR_VIEW
        && saved_lens(drawing, unsafe { PlanRef::from_raw(editor.lens.get()) }).is_null()
    {
        let id = drawing.field(c"levels").at(index).id();
        unsafe { PlanEdit::from_raw(editor.lens.get()) }.set_text(c"levelId", id);
        unsafe {
            fit_overview();
            nav_reset();
        }
    }
    if view.current() && current.locate(unsafe { PlanRef::from_raw(plan()) }) == Some(index) {
        let focus = if editor.view.get() == PLAN_VIEW {
            editor.canvas.get()
        } else {
            editor.gl.get()
        };
        if !focus.is_null() {
            unsafe { SetFocus(focus) };
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct PointerDispatch {
    tool_generation: u64,
    sequence: u64,
    mark: Option<DrawingMark>,
    window: *mut c_void,
    view: i32,
    tool: i32,
    variant: i32,
    mode: i32,
    drag: i32,
    handle: i32,
    button: u32,
    sketch: *mut Json,
    options: *mut Json,
    wire: *mut Json,
}

impl PointerDispatch {
    pub(crate) fn current() -> Self {
        let editor = app();
        let view = editor.view.get();
        Self {
            tool_generation: tool_generation(),
            sequence: PRESS_SEQUENCE.get(),
            mark: DrawingMark::capture(),
            window: if view == PLAN_VIEW {
                editor.canvas.get()
            } else {
                editor.gl.get()
            },
            view,
            tool: editor.tool.get(),
            variant: editor.variant.get(),
            mode: editor.edit_mode.get(),
            drag: editor.drag.get(),
            handle: editor.handle.get(),
            button: editor.press_button.get(),
            sketch: editor.sketch.get(),
            options: editor.tool_options.get(),
            wire: editor.wire_press.get(),
        }
    }

    fn selection_drag(self) -> bool {
        self.view == PLAN_VIEW
            && self.tool == SELECT_TOOL
            && self.mode == 0
            && matches!(self.drag, 1 | DRAG_CONNECTION)
    }

    /// # Safety
    /// The native window belongs to this editor thread. No borrowed
    /// drawing or message data may be held across the focus change.
    unsafe fn focus(window: *mut c_void) -> bool {
        let original = Self::current();
        if window != original.window {
            return false;
        }
        if window.is_null() {
            return true;
        }
        let selecting = original.view == PLAN_VIEW && original.tool == SELECT_TOOL;
        let prior = if selecting {
            unsafe { HeldSelection::read() }
        } else {
            None
        };
        unsafe { SetFocus(window) };
        if original != Self::current() {
            return false;
        }
        if selecting {
            let current = unsafe { HeldSelection::read() };
            if current.is_none() {
                unsafe { select_one(null_mut()) };
                return false;
            }
            if prior != current {
                return false;
            }
        }
        true
    }

    /// # Safety
    /// The editor thread owns both views. The operation can dispatch a
    /// notification to the previous owner, including a nested mouse press.
    pub(crate) unsafe fn acquire(window: *mut c_void) {
        let before = Self::current();
        if before.window != window || before.drag == 0 {
            return;
        }
        let held = if before.selection_drag() {
            let Some(target) = (unsafe { HeldSelection::read() }) else {
                unsafe { select_one(null_mut()) };
                before.discard();
                return;
            };
            Some(target)
        } else {
            None
        };
        if !window.is_null() {
            unsafe { SetCapture(window) };
            if PRESS_SEQUENCE.get() != before.sequence {
                return;
            }
            if before != Self::current() || unsafe { GetCapture() } != window {
                before.discard();
                return;
            }
            if let Some(target) = &held {
                let current = unsafe { HeldSelection::read() };
                if current.is_none() {
                    unsafe { select_one(null_mut()) };
                }
                if current.as_ref() != Some(target) {
                    before.discard();
                    return;
                }
            }
        }
        HELD_SELECTION.set(held);
    }

    fn discard(self) {
        // A nested press owns its own capture, even on the same window.
        if self.sequence != PRESS_SEQUENCE.get() || app().drag.get() != self.drag {
            return;
        }
        retire_press();
        app().drag.set(0);
        app().press_button.set(0);
        app().handle.set(0);
        app().drag_copy.set(false);
        if self.drag == DRAG_CONNECTION {
            reset_wiring();
        }
        release_if_owned(self.window);
    }

    /// # Safety
    /// Retire the old drag before notifying Windows. The active editor
    /// and its roots must be available again on return from the callback.
    pub(crate) unsafe fn release(window: *mut c_void, drag: i32) -> bool {
        let before = Self::current();
        if before.window != window || before.drag != drag {
            return false;
        }
        let saved = HELD_SELECTION.take();
        let held = if before.selection_drag() {
            let current = unsafe { HeldSelection::read() };
            if current.is_none() {
                unsafe { select_one(null_mut()) };
            }
            if current.is_none() || (saved.is_some() && current != saved) {
                before.discard();
                return false;
            }
            current
        } else {
            None
        };
        if !window.is_null() {
            let owner = unsafe { GetCapture() };
            if !owner.is_null() && owner != window {
                before.discard();
                return false;
            }
        }
        app().drag.set(0);
        let released = Self { drag: 0, ..before };
        if !window.is_null() {
            release_if_owned(window);
            if PRESS_SEQUENCE.get() != before.sequence || app().drag.get() != 0 {
                return false;
            }
        }
        if held.is_some() {
            let current = unsafe { HeldSelection::read() };
            if current.is_none() {
                unsafe { select_one(null_mut()) };
            }
            if current != held {
                app().drag_copy.set(false);
                app().handle.set(0);
                if drag == DRAG_CONNECTION {
                    reset_wiring();
                }
                return false;
            }
        }
        Self::current() == released && (window.is_null() || unsafe { GetCapture() }.is_null())
    }
}

/// Windows treats the handle as an opaque identity. Only release the
/// caller thread's capture if the requested editor surface still owns it.
fn release_if_owned(window: *mut c_void) {
    if !window.is_null() && unsafe { GetCapture() } == window {
        // SAFETY: this thread owns capture. No editor borrows or locks
        // are held while Windows delivers WM_CAPTURECHANGED.
        unsafe { ReleaseCapture() };
    }
}

fn release_editor_capture() {
    let owner = unsafe { GetCapture() };
    if owner == app().canvas.get() || owner == app().gl.get() {
        release_if_owned(owner);
    }
}

// Mouse messages, button bits and keys that reach the editor views.
const WM_MOUSEMOVE: u32 = 512;
const WM_LBUTTONDOWN: u32 = 513;
const WM_LBUTTONUP: u32 = 514;
const WM_LBUTTONDBLCLK: u32 = 515;
const WM_RBUTTONDOWN: u32 = 516;
const WM_RBUTTONUP: u32 = 517;
const WM_MBUTTONDOWN: u32 = 519;
const WM_MBUTTONUP: u32 = 520;
const WM_MOUSEWHEEL: u32 = 522;
const MK_LBUTTON: u32 = 1;
const MK_RBUTTON: u32 = 2;
const MK_MBUTTON: u32 = 16;
const MK_SHIFT: u64 = 4;
const MK_CONTROL: u64 = 8;
const VK_SHIFT: i32 = 16;
const VK_CONTROL: i32 = 17;
const VK_MENU: i32 = 18;
const KEY_S: i32 = 83;

/// One decoded mouse message. A move or a double click names the left
/// button, as the gesture code has always assumed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PointerInput {
    msg: u32,
    keys: u64,
    /// The button this message is about.
    button: u32,
    /// Every button held, including one that is just going down.
    buttons: u32,
    down: bool,
    up: bool,
}

impl PointerInput {
    fn decode(msg: u32, keys: u64) -> Self {
        let down = matches!(
            msg,
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_RBUTTONDOWN | WM_MBUTTONDOWN
        );
        let up = matches!(msg, WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP);
        let button = match msg {
            WM_RBUTTONDOWN | WM_RBUTTONUP => MK_RBUTTON,
            WM_MBUTTONDOWN | WM_MBUTTONUP => MK_MBUTTON,
            _ => MK_LBUTTON,
        };
        let mut buttons = keys as u32 & (MK_LBUTTON | MK_RBUTTON | MK_MBUTTON);
        if down {
            buttons |= button;
        }
        Self {
            msg,
            keys,
            button,
            buttons,
            down,
            up,
        }
    }

    /// More than one button is held. With none held there is no chord.
    /// The former `buttons & (buttons - 1)` overflowed on that case.
    fn chord(self) -> bool {
        self.buttons.count_ones() > 1
    }

    fn ctrl(self) -> bool {
        self.keys & MK_CONTROL != 0
    }

    fn shift(self) -> bool {
        self.keys & MK_SHIFT != 0
    }
}

/// Zoom ratio of one wheel message: 15 percent for each signed detent.
fn wheel_factor(keys: u64) -> f64 {
    let delta = (keys >> 16) as u16 as i16;
    pow(1.15, f64::from(delta) / 120.0)
}

/// Releasing a zoom box either doubles the scale at a click or fits the box.
#[derive(Clone, Copy, Debug, PartialEq)]
enum RegionZoom {
    Closer(f64),
    Fit(f64),
}

fn region_zoom(extent: V, scale: f64, zoom: f64, width: i32, height: i32) -> RegionZoom {
    if fabs(extent.x) * scale < 6.0 || fabs(extent.y) * scale < 6.0 {
        RegionZoom::Closer(clamp(zoom * 2.0, 0.002, 80.0))
    } else {
        RegionZoom::Fit(clamp(
            fmin(
                f64::from(width) / fabs(extent.x),
                f64::from(height) / fabs(extent.y),
            ),
            0.002,
            80.0,
        ))
    }
}

/// A drag too short to draw anything selects the item under the pointer.
/// Tools that take a single click as their own input never do.
fn short_drag_selects(tool: i32, variant: i32, sketching: bool, length: f64) -> bool {
    !sketching
        && tool != SELECT_TOOL
        && tool != STAIR
        && length < 0.5
        && !(COUNTER_DRAW..=SPLASH_DRAW).contains(&variant)
        && ![
            WALL_REGION,
            SKY_LIGHT,
            ROOF_HOLE,
            ROOF_PLANE,
            CEILING_PLANE,
            GABLE_LINE,
            LINE_TOOL,
            CAD_ARROW,
            CAD_GUIDE,
            ARC_TOOL,
            CAM_WALL,
        ]
        .contains(&variant)
        && !site_shape_tool(variant)
        && !note_body(variant)
        && !dim_tool(variant)
}

/// Index of the stored point nearest the pointer. The first wins a tie.
fn nearest_point(points: PlanRef<'_>, target: V) -> Option<i32> {
    let mut best = f64::INFINITY;
    let mut index = None;
    for (i, point) in (0..).zip(points.children()) {
        let gap = dist(point.xy(), target);
        if gap < best {
            best = gap;
            index = Some(i);
        }
    }
    index
}

/// # Safety
/// The editor owns its detached tool options. A handler may replace the
/// root, so the view ends with this call and is never kept across one.
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
unsafe fn read_tool_options<R>(editor: &App, read: impl FnOnce(PlanRef<'_>) -> R) -> R {
    // SAFETY: the root is null or live, and nothing runs during the read.
    read(unsafe { PlanRef::from_raw(editor.tool_options.get()) })
}

/// # Safety
/// The editor owns its detached sketch. Only the count leaves this call.
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
unsafe fn sketch_count(editor: &App) -> i32 {
    // SAFETY: the root is null or live, and nothing runs during the read.
    unsafe { PlanRef::from_raw(editor.sketch.get()) }.count()
}

/// Name of the group that owns a picked row. The address is compared
/// with live rows and never read, so a retired one names no group.
///
/// # Safety
/// Run on the editor thread with a live drawing and temporary room list.
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
unsafe fn picked_group(hit: *mut Json) -> &'static CStr {
    // SAFETY: the lookup returns one of its own static group names.
    unsafe { CStr::from_ptr(entity_group(plan(), hit)) }
}

/// True while a picked address still names a row of the drawing, a
/// temporary room label or the framing preview. Null picks nothing.
///
/// # Safety
/// Run on the editor thread with those three owners live.
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
unsafe fn pick_is_live(editor: &App, hit: *mut Json) -> bool {
    // SAFETY: the owners are only searched for the address.
    hit.is_null()
        || !unsafe {
            live_selection(
                PlanRef::from_raw(plan()),
                PlanRef::from_raw(editor.room_refs.get()),
                PlanRef::from_raw(editor.preview_member.get()),
                hit,
            )
        }
        .is_null()
}

/// # Safety
/// The editor thread owns the active views and document. Native calls can
/// synchronously dispatch messages and change either before returning.
/// Every stage reads the editor by value and resolves rows again after
/// such a call. No view of the drawing is held across one.
#[no_mangle]
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
pub unsafe extern "C" fn process_pointer(msg: u32, keys: u64, pos: i64) {
    if !editor_available() {
        return;
    }
    let editor = app();
    let h = PointerDispatch::current().window;
    let point = tagPOINT::from_message(pos);
    let pixel = v(f64::from(point.x), f64::from(point.y));
    // SAFETY: each handler below runs on the editor thread with the live
    // document, borrows nothing from this frame and may reenter it.
    if editor.view.get() != PLAN_VIEW
        && msg == WM_LBUTTONDOWN
        && solar_drag(editor.mouse_nav.get())
        && (keys & MK_CONTROL != 0 || keydown(VK_CONTROL))
    {
        unsafe { place_sky_body(pixel) };
        return;
    }
    if editor.view.get() != PLAN_VIEW
        && editor.variant.get() == WALL_REGION
        && unsafe { region_pointer(msg, pixel) }
    {
        return;
    }
    if editor.view.get() != PLAN_VIEW && unsafe { section_pointer(msg, keys, pixel) } {
        return;
    }
    if msg == WM_MOUSEWHEEL {
        // SAFETY: the window is the live view of this editor, or null.
        unsafe { wheel_zoom(&editor, h, point, keys) };
        return;
    }
    editor.mouse.set(world(pixel));
    let t = editor.tool.get();
    let input = PointerInput::decode(msg, keys);
    if input.chord() && (editor.drag.get() != 0 || input.down) {
        if !editor.chorded.get() {
            // SAFETY: nothing is borrowed while the gesture is cancelled.
            unsafe { chord_cancel() };
        }
        return;
    }
    if editor.chorded.get() {
        if input.buttons == 0 || input.down {
            editor.chorded.set(false);
        }
        if !input.down {
            return;
        }
    }
    if editor.drag.get() != 0
        && (input.down || (msg == WM_MOUSEMOVE && input.buttons & editor.press_button.get() == 0))
    {
        // SAFETY: nothing is borrowed while the gesture is cancelled.
        unsafe { abort_pointer() };
        // Cancelling releases capture and refreshes the interface. Either
        // can run another handler. Go on only for the same view and tool.
        if PointerDispatch::current().window != h || editor.tool.get() != t {
            return;
        }
    }
    if input.down {
        retire_press();
        if msg == WM_LBUTTONDBLCLK && editor.deselected.get() {
            editor.deselected.set(false);
            return;
        }
        if msg != WM_LBUTTONDBLCLK {
            editor.suppress_double.set(false);
        }
        editor.deselected.set(false);
        editor.press_pixel.set(pixel);
        editor.press_button.set(input.button);
        editor.press_keys.set(keys);
        editor.press_moved.set(false);
        editor.press_alt.set(keydown(VK_MENU));
        if msg == WM_RBUTTONDOWN && editor.view.get() == PLAN_VIEW {
            // SAFETY: the press state above is complete and held by value.
            unsafe { right_press(&editor, h, t, pixel) };
            return;
        }
    } else if input.up && editor.drag.get() != 0 && editor.press_button.get() != input.button {
        // SAFETY: nothing is borrowed while the gesture is cancelled.
        unsafe { chord_cancel() };
        return;
    }
    if editor.drag.get() != 0 && dist(pixel, editor.press_pixel.get()) > f64::from(ui_px(3)) {
        editor.press_moved.set(true);
    }
    // SAFETY: each stage receives the message by value and reads the
    // editor again after every call that can dispatch.
    unsafe {
        if editor.drag.get() == 4 && !pending_right(&editor, h, input, t, pixel) {
            return;
        }
        if msg == WM_MOUSEMOVE {
            pointer_move(&editor, t, pixel, keys);
        } else if input.up {
            pointer_release(&editor, h, input, t, pixel);
        } else {
            pointer_press(&editor, h, input, t, pixel);
        }
    }
}

/// # Safety
/// `window` is the live view that received the wheel message, or null.
/// Run on the editor thread, which a redraw request may reenter.
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
unsafe fn wheel_zoom(editor: &App, window: *mut c_void, mut cursor: tagPOINT, keys: u64) {
    // SAFETY: Windows checks the handle and writes only this local point.
    unsafe { ScreenToClient(window, &raw mut cursor) };
    let at = v(f64::from(cursor.x), f64::from(cursor.y));
    let before = world(at);
    let factor = wheel_factor(keys);
    if editor.view.get() == PLAN_VIEW {
        let now = GetTickCount64();
        if editor.wheel_tick.get() == 0 || now.wrapping_sub(editor.wheel_tick.get()) > 600 {
            // SAFETY: the zoom history and menu belong to this thread.
            unsafe { remember_zoom() };
        }
        editor.wheel_tick.set(now);
        editor
            .zoom
            .set(clamp(editor.zoom.get() * factor, 0.002, 80.0));
        editor
            .center
            .set(add(editor.center.get(), sub(before, world(at))));
    } else if editor.view.get() == WALK_VIEW {
        // SAFETY: the walk camera belongs to this thread.
        unsafe { move_camera(if factor > 1.0 { 87 } else { 83 }) };
    } else {
        editor
            .distance
            .set(clamp(editor.distance.get() / factor, 6.0, 10000000.0));
        editor.camera_moved.set(true);
    }
    // SAFETY: only invalidates the live views of this editor.
    unsafe { redraw() };
}

/// A right press in the plan either ends the current input or waits to
/// become a drag or a context click.
///
/// # Safety
/// Run on the editor thread with the press already recorded. Taking focus
/// or capture can dispatch, so nothing is borrowed here.
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
unsafe fn right_press(editor: &App, h: *mut c_void, t: i32, pixel: V) {
    // SAFETY: the dispatch checks the editor again after taking focus.
    if !unsafe { PointerDispatch::focus(h) } {
        return;
    }
    if cad_picking() {
        // SAFETY: the tool change owns its own reentry checks.
        unsafe { set_tool(SELECT_TOOL) };
        return;
    }
    let variant = editor.variant.get();
    if t == WIRE
        || run_drawing()
        || dim_tool(variant)
        || note_body(variant)
        || variant == NOTE_LEADER
    {
        // SAFETY: both run with no editor data borrowed.
        unsafe {
            cancel_drag();
            update_ui();
        }
        return;
    }
    // SAFETY: both read and change only editor state on this thread.
    if unsafe { plane_pending() } {
        unsafe { tool_escape(false) };
        return;
    }
    editor.drag.set(4);
    editor.last.set(pixel);
    // SAFETY: the dispatch checks the editor again after taking capture.
    unsafe { PointerDispatch::acquire(h) };
}

/// A right press that is not yet a drag or a context click. Returns true
/// once it has become a drawing drag for the caller to carry on with.
///
/// # Safety
/// Run on the editor thread during a pending right press. The handlers
/// can dispatch, so nothing is borrowed across them.
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
unsafe fn pending_right(
    editor: &App,
    h: *mut c_void,
    input: PointerInput,
    t: i32,
    pixel: V,
) -> bool {
    let camera = (CAM_PLACE..=CAM_WALL).contains(&editor.variant.get());
    let draws = (camera || chain_tool()) && editor.edit_mode.get() == 0;
    if draws && dist(pixel, editor.press_pixel.get()) > f64::from(ui_px(if camera { 4 } else { 6 }))
    {
        // SAFETY: the snap query and the wall press read live state only.
        // Selection and motion take the editor by value.
        unsafe {
            if camera {
                editor.alternate_camera.set(true);
                editor
                    .start
                    .set(snap(world(editor.press_pixel.get()), false));
            } else {
                start_wall_press(true);
            }
            select_one(null_mut());
            editor.drag.set(1);
            pointer_motion(editor.mouse.get(), input.keys);
        }
        return true;
    }
    if input.msg != WM_RBUTTONUP {
        return false;
    }
    // SAFETY: the dispatch verifies the same tool, view and drawing after
    // capture has been released, so `t` is still the active tool below.
    if !unsafe { PointerDispatch::release(h, 4) } {
        return false;
    }
    if !draws && editor.press_moved.get() {
        return false;
    }
    let variant = editor.variant.get();
    // SAFETY: each branch hands over to one handler with nothing borrowed.
    // The option test finishes before that handler starts.
    unsafe {
        if editor.edit_mode.get() != 0 {
            edit_mode(0);
        } else if cad_drawing()
            && (!editor.sketch.get().is_null()
                || !editor.arc_track.get().is_null()
                || (variant == CAD_STRETCH && read_tool_options(editor, |o| o.has(c"a"))))
        {
            cad_finish();
        } else if editor.sketch_done.get().is_some() && !editor.sketch.get().is_null() {
            sketch_key(13);
        } else if t == WALK_PATH && !editor.draft_path.get().is_null() {
            media_command(WALK_PATH);
        } else if editor.chain.get()
            && (t == ROOM
                || t == BEAM
                || frame_tool()
                || variant == MOLD_LINE
                || variant == MOLD_PATH)
        {
            cancel_drag();
        } else if editor.chain.get() {
            wall_release(pixel, input.keys, true);
        } else {
            context_click();
        }
    }
    false
}

/// # Safety
/// Run on the editor thread for a mouse move. Hover handlers read the
/// live drawing and may request a redraw.
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
unsafe fn pointer_move(editor: &App, t: i32, pixel: V, keys: u64) {
    let diff = sub(pixel, editor.last.get());
    if camera_placement(editor.tool.get()) {
        editor.model_pixel.set(pixel);
        editor.model_hover.set(true);
    }
    let drag = editor.drag.get();
    // SAFETY: navigation and drag motion take their inputs by value.
    if drag == 2 {
        if editor.view.get() == PLAN_VIEW {
            editor
                .center
                .set(sub(editor.center.get(), mul(diff, 1.0 / editor.zoom.get())));
        } else {
            unsafe { nav_drag(2, diff) };
        }
    } else if drag == 3 {
        if dist(editor.start.get(), pixel) > f64::from(ui_px(4))
            || dist(editor.start.get(), editor.last.get()) > f64::from(ui_px(4))
        {
            unsafe { nav_drag(3, diff) };
        }
    } else if drag == 1 || editor.chain.get() {
        unsafe { pointer_motion(editor.mouse.get(), keys) };
    }
    editor.last.set(pixel);
    let marker = editor.snap_active.get();
    editor.corner_hover.set(corner_tool());
    // SAFETY: hover reads the live editor and keeps nothing.
    unsafe { tool_hover(pixel, keys) };
    let variant = editor.variant.get();
    if editor.model_hover.get()
        || editor.bending.get()
        || editor.drag.get() != 0
        || editor.chain.get()
        || t == PLACE
        || t == STAIR
        || t == WIRE
        || variant == EL_AUTO_OUTLET
        || variant == WALL_REGION
        || opening_tool()
        || variant == FRAME_REF
        || editor.edit_mode.get() == POSITION_PASTE
        || !editor.draft_path.get().is_null()
        || !editor.sketch.get().is_null()
        || !editor.arc_track.get().is_null()
        || dim_tool(variant)
        || note_body(variant)
        || variant == NOTE_POINT
        || variant == NOTE_MARK
        || variant == NOTE_LIST
        || variant == CAM_WALL
        || variant == CAD_INSERT_BLOCK
        || variant == WALK_KEY_ADD
        // SAFETY: a read of editor state on its own thread.
        || unsafe { plane_pending() }
        || roof_placement()
        || editor.crosshairs.get()
        || marker
        || editor.snap_active.get()
        || editor.corner_hover.get()
        || (t == PAINT_TOOL && editor.view.get() == PLAN_VIEW)
    {
        // SAFETY: only invalidates the live views of this editor.
        unsafe { redraw() };
    }
    // SAFETY: the status line reads the live editor and keeps nothing.
    unsafe { status() };
}

/// # Safety
/// Run on the editor thread for a button release. Every handler can edit
/// the drawing or dispatch, so rows are named by address and resolved
/// again by whichever handler reads them.
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
unsafe fn pointer_release(editor: &App, h: *mut c_void, input: PointerInput, t: i32, pixel: V) {
    let (msg, keys) = (input.msg, input.keys);
    let drag = editor.drag.get();
    if drag == 0 {
        return;
    }
    if drag == 1
        && editor.marquee.get() == 0
        && editor.edit_mode.get() != ZOOM_REGION
        && (editor.press_moved.get()
            || editor.chain_press.get()
            || editor.tool.get() == SELECT_TOOL
            || t == STAIR)
    {
        // SAFETY: motion reads the editor by value. It drops a stale
        // selection and its drag, which the release below then refuses.
        unsafe { pointer_motion(editor.mouse.get(), keys) };
    }
    // SAFETY: the dispatch verifies the same tool, view, drawing and
    // selection after capture has been released.
    if !unsafe { PointerDispatch::release(h, drag) } {
        return;
    }
    let dragged = dist(editor.press_pixel.get(), pixel) > f64::from(ui_px(6));
    // SAFETY: each finished gesture hands over to one handler with
    // nothing borrowed. Counts and flags are read between those calls.
    unsafe {
        if drag == DRAG_NOTE {
            note_release(editor.mouse.get(), keys, dragged);
            return;
        }
        if drag == DRAG_CAD {
            cad_release(editor.mouse.get(), keys, dragged);
            return;
        }
        if drag == DRAG_SITE {
            if !editor.sketch.get().is_null() && dragged {
                let n = sketch_count(editor);
                site_vertex(editor.mouse.get(), keys);
                if sketch_count(editor) > n
                    && (editor.variant.get() == DRIVE || editor.variant.get() == SIDEWALK)
                {
                    sketch_key(13);
                }
            }
            status();
            redraw();
            return;
        }
        if drag == DRAG_RUN {
            if editor.press_moved.get() {
                run_click(editor.mouse.get(), keys);
            }
            redraw();
            return;
        }
        if drag == DRAG_CONNECTION {
            wire_release(
                editor.mouse.get(),
                (keys | editor.press_keys.get()) & MK_SHIFT != 0 || keydown(VK_SHIFT),
                editor.handle.get() == GRIP_CONNECT,
            );
            editor.handle.set(0);
            return;
        }
        if drag == 3 && solar_drag(editor.drag_nav.get()) {
            nav_release();
            return;
        }
        if drag == 3 && msg == WM_LBUTTONUP && dist(pixel, editor.start.get()) > f64::from(ui_px(4))
        {
            nav_release();
        }
        if drag == 3
            && msg == WM_LBUTTONUP
            && editor.view.get() != PLAN_VIEW
            && dist(pixel, editor.start.get()) <= f64::from(ui_px(4))
        {
            let (x, y) = (pixel.x as i32, pixel.y as i32);
            if nav_click(x, y) {
                return;
            }
            if (EL_OUTLET..=EL_ADD_LIGHT).contains(&editor.variant.get()) {
                device_3d(x, y, false);
                return;
            }
            if camera_placement(editor.tool.get()) {
                model_place(pixel, false);
                return;
            }
            if walker_view() && editor.tool.get() == SELECT_TOOL && editor.variant.get() == 0 {
                if !device_3d(x, y, true) {
                    walker_lock();
                }
                return;
            }
            if editor.variant.get() == MOLD_REPLACE {
                if let Some(hit) = surface_pick(x, y) {
                    molding_hit(hit);
                }
                return;
            }
            if editor.tool.get() == SELECT_TOOL && editor.variant.get() == 0 && !walker_view() {
                model_selection(x, y, input.shift() || input.ctrl());
                return;
            }
        }
        if drag == 1 && (editor.marquee.get() != 0 || editor.edit_mode.get() == ZOOM_REGION) {
            if editor.edit_mode.get() == ZOOM_REGION {
                let extent = sub(editor.mouse.get(), editor.start.get());
                remember_zoom();
                let (width, height) = (editor.width.get(), editor.height.get());
                match region_zoom(extent, tool_zoom(), editor.zoom.get(), width, height) {
                    RegionZoom::Closer(zoom) => {
                        editor.zoom.set(zoom);
                        editor.center.set(add(
                            editor.center.get(),
                            sub(editor.mouse.get(), world(pixel)),
                        ));
                    }
                    RegionZoom::Fit(zoom) => {
                        editor
                            .center
                            .set(mul(add(editor.start.get(), editor.mouse.get()), 0.5));
                        editor.zoom.set(zoom);
                    }
                }
                edit_mode(0);
            } else if !editor.press_moved.get() {
                // The pick is an address. Selection compares and stores
                // it, and every later reader finds it through its owner.
                let mut hit = pick(editor.start.get());
                if hit.is_null() {
                    hit = room_at_point(editor.start.get());
                }
                if editor.marquee.get() == 3 {
                    select_one(hit);
                } else if !hit.is_null() && (editor.marquee.get() == 2 || !selected(hit)) {
                    toggle_selection(hit);
                }
            } else {
                marquee_select(
                    editor.start.get(),
                    editor.mouse.get(),
                    if editor.marquee.get() == 3 {
                        0
                    } else {
                        editor.marquee.get()
                    },
                );
            }
            editor.marquee.set(0);
            update_ui();
            redraw();
            return;
        }
        if drag == 1 && wall_gesture() {
            wall_release(pixel, keys, msg == WM_RBUTTONUP);
            return;
        }
        if drag == 1 && opening_tool() {
            // The candidate ends as owned data before the drawing is edited.
            let placement =
                OpeningTool::active().plan_placement(editor.start.get(), Some(editor.end.get()));
            if !PendingOpening::place(placement) {
                notice(wide_ptr!(
                    "Choose a clear section of an unlocked wall long enough for this opening."
                ));
            }
            redraw();
            return;
        }
        if drag == 1 {
            if t == SELECT_TOOL && !editor.press_moved.get() {
                editor.drag_copy.set(false);
                let handle = editor.handle.get();
                if (DIM_LABEL_GRIP..DIM_ROTATE_GRIP).contains(&handle)
                    && measure_click(editor.start.get())
                {
                    return;
                }
                redraw();
                return;
            }
            let end = editor.end.get();
            let variant = editor.variant.get();
            if (frame_tool() || variant == MOLD_LINE || variant == MOLD_PATH)
                && dist(pixel, editor.press_pixel.get()) < f64::from(ui_px(6))
            {
                editor.chain.set(true);
                status();
                redraw();
                return;
            }
            let start = editor.start.get();
            if variant == 0
                && ((t == BEAM && dist(start, end) < 12.0)
                    || (t == ROOM
                        && (fabs(start.x - end.x) < 12.0 || fabs(start.y - end.y) < 12.0)))
            {
                editor.chain.set(true);
                status();
                redraw();
                return;
            }
            let sketching = editor.sketch_done.get().is_some();
            if short_drag_selects(t, variant, sketching, dist(start, end)) {
                select_one(pick(editor.mouse.get()));
                update_ui();
            } else {
                finish_line(start, end);
            }
            editor.alternate_camera.set(false);
            editor.chain.set(false);
            editor.end.set(end);
            editor.start.set(end);
            editor.clear_typed();
        }
        redraw();
    }
}

/// Start a gesture for one of the four press messages.
///
/// # Safety
/// Run on the editor thread with the press recorded. Tool handlers can
/// edit the drawing, open a dialog or dispatch, so every editor value is
/// read again after each one and no view of the drawing is kept.
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
unsafe fn pointer_press(editor: &App, h: *mut c_void, input: PointerInput, t: i32, pixel: V) {
    let (msg, keys) = (input.msg, input.keys);
    let ctrl = || input.ctrl() || keydown(VK_CONTROL);
    let shift = || input.shift() || keydown(VK_SHIFT);
    let plan_view = || editor.view.get() == PLAN_VIEW;
    // Start and end both move to the same point, end first.
    let anchor = |point: V| {
        editor.end.set(point);
        editor.start.set(point);
    };
    // SAFETY: the dispatch checks the editor again after taking focus,
    // so `t` is the active tool from here on.
    if !unsafe { PointerDispatch::focus(h) } {
        return;
    }
    editor.last.set(pixel);
    // SAFETY: each tool below hands over to its own handlers with nothing
    // borrowed. Detached options are read between those calls.
    unsafe {
        if ((t == BEAM && editor.variant.get() == 0)
            || frame_tool()
            || editor.variant.get() == MOLD_LINE
            || editor.variant.get() == MOLD_PATH)
            && plan_view()
            && editor.chain.get()
            && msg == WM_LBUTTONDOWN
        {
            pointer_motion(editor.mouse.get(), keys);
            editor.chain.set(false);
            editor.clear_typed();
            finish_line(editor.start.get(), editor.end.get());
            status();
            redraw();
            return;
        }
        if t == ROOM
            && editor.variant.get() == 0
            && plan_view()
            && editor.chain.get()
            && msg == WM_LBUTTONDOWN
        {
            let a = editor.start.get();
            let b = snap(editor.mouse.get(), false);
            editor.chain.set(false);
            if fabs(a.x - b.x) >= 12.0 && fabs(a.y - b.y) >= 12.0 {
                finish_line(a, b);
            }
            redraw();
            return;
        }
        if msg == WM_LBUTTONDOWN && editor.edit_mode.get() == 0 && plan_view() && end_selection() {
            return;
        }
        if msg == WM_LBUTTONDOWN && editor.edit_mode.get() != 0 {
            if edit_click(editor.mouse.get()) {
                return;
            }
            if editor.edit_mode.get() == PAN_TOOL || editor.edit_mode.get() == ZOOM_REGION {
                remember_zoom();
                editor.drag.set(if editor.edit_mode.get() == PAN_TOOL {
                    2
                } else {
                    1
                });
                anchor(editor.mouse.get());
                PointerDispatch::acquire(h);
                return;
            }
        }
        if t == PAINT_TOOL && msg == WM_LBUTTONDOWN {
            if !plan_view() {
                paint_model_hit(pixel.x as i32, pixel.y as i32);
            } else {
                paint_click(editor.mouse.get());
            }
            return;
        }
        if msg == WM_MBUTTONDOWN || !plan_view() {
            if msg == WM_LBUTTONDBLCLK
                && !walker_view()
                && editor.tool.get() == SELECT_TOOL
                && editor.variant.get() == 0
            {
                if model_selection(pixel.x as i32, pixel.y as i32, false) {
                    properties(SPEC);
                }
                return;
            }
            if plan_view() {
                remember_zoom();
            }
            if !plan_view() {
                nav_press(msg);
                editor.start.set(pixel);
            }
            editor.drag.set(if msg == WM_MBUTTONDOWN { 2 } else { 3 });
            PointerDispatch::acquire(h);
            return;
        }
        if note_sketch() {
            if msg == WM_LBUTTONDBLCLK
                && editor.variant.get() == NOTE_LEADER
                && !editor.sketch.get().is_null()
            {
                note_press(editor.mouse.get(), keys);
            } else if msg == WM_LBUTTONDBLCLK {
                sketch_key(13);
            } else if msg == WM_LBUTTONDOWN {
                note_press(editor.mouse.get(), keys);
            }
            return;
        }
        if note_body(editor.variant.get()) {
            if (msg == WM_LBUTTONDOWN
                || (msg == WM_LBUTTONDBLCLK && read_tool_options(editor, |o| o.has(c"a"))))
                && !note_click(editor.mouse.get())
            {
                // The click may have replaced the options. Read them now.
                anchor(read_tool_options(editor, |o| o.point(c"from")));
                select_one(null_mut());
                editor.drag.set(1);
                PointerDispatch::acquire(h);
                redraw();
            }
            return;
        }
        if dim_tool(editor.variant.get()) {
            if msg == WM_LBUTTONDOWN && !dim_click(editor.mouse.get()) {
                // The click may have replaced the options. Read them now.
                anchor(read_tool_options(editor, |o| o.point(c"press")));
                select_one(null_mut());
                editor.drag.set(1);
                PointerDispatch::acquire(h);
                redraw();
            }
            return;
        }
        if cad_drawing() {
            if msg == WM_LBUTTONDBLCLK && editor.variant.get() != ARC_TOOL {
                cad_finish();
            } else if msg == WM_LBUTTONDOWN {
                cad_press(editor.mouse.get(), keys);
            }
            return;
        }
        if run_drawing() {
            if msg == WM_LBUTTONDBLCLK {
                cancel_drag();
                status();
            } else if msg == WM_LBUTTONDOWN {
                let first = editor.sketch.get().is_null();
                run_click(editor.mouse.get(), keys);
                if first && !editor.sketch.get().is_null() {
                    editor.drag.set(DRAG_RUN);
                    PointerDispatch::acquire(h);
                }
            }
            return;
        }
        if site_sketch() {
            if msg == WM_LBUTTONDBLCLK {
                sketch_key(13);
            } else if msg == WM_LBUTTONDOWN {
                site_vertex(editor.mouse.get(), keys);
                if !editor.sketch.get().is_null() {
                    editor.drag.set(DRAG_SITE);
                    PointerDispatch::acquire(h);
                }
            }
            status();
            redraw();
            return;
        }
        if editor.sketch_done.get().is_some() && !editor.sketch.get().is_null() {
            if msg == WM_LBUTTONDBLCLK || msg == WM_RBUTTONDOWN {
                sketch_key(13);
                return;
            }
            if msg == WM_LBUTTONDOWN {
                sketch_point(snap(editor.mouse.get(), true));
                return;
            }
        }
        if editor.variant.get() == GABLE_LINE && msg == WM_LBUTTONDOWN {
            editor.drag_ctrl.set(ctrl());
        }
        if editor.variant.get() != 0 && msg == WM_LBUTTONDOWN {
            let variant = editor.variant.get();
            let at = if plane_pending()
                || variant == DORMER
                || variant == FLOAT_DORMER
                || variant == FRAME_REF
            {
                snap_position(editor.mouse.get(), false, ctrl(), keydown(KEY_S), false)
            } else {
                editor.mouse.get()
            };
            if extra_click(at) {
                return;
            }
        }
        if t == WALK_PATH {
            if msg == WM_LBUTTONDOWN {
                pointer_motion(editor.mouse.get(), keys);
                let n = draft_point_count();
                if n == 0
                    || !editor.walk_click_valid.get()
                    || dist(editor.mouse.get(), editor.last_walk_click.get()) * tool_zoom() >= 8.0
                {
                    walk_click(editor.end.get());
                    if draft_point_count() > n {
                        editor.last_walk_click.set(editor.mouse.get());
                        editor.walk_click_valid.set(true);
                    }
                }
            } else if msg == WM_LBUTTONDBLCLK && draft_point_count() >= 2 {
                media_command(WALK_PATH);
            }
            return;
        }
        if msg == WM_LBUTTONDBLCLK {
            if !wall_gesture() {
                open_double_click(editor);
                return;
            }
            if editor.chain.get() || editor.suppress_double.get() {
                cancel_drag();
                return;
            }
            // The release reads this to open the wall it lands on.
            editor.double_wall.set(true);
        }
        if opening_tool() {
            // The candidate borrows the drawing. It becomes owned data, or
            // is dropped, before the drawing is edited or capture changes.
            let candidate = OpeningTool::active().plan_candidate(editor.mouse.get(), None);
            if candidate.wall.is_null() {
                return;
            }
            if !candidate.can_drag() {
                if !PendingOpening::place(candidate.pending()) {
                    notice(wide_ptr!(
                        "Choose a clear section of an unlocked wall long enough for this opening."
                    ));
                }
                return;
            }
            std::mem::drop(candidate);
            anchor(editor.mouse.get());
            editor.snap_active.set(false);
            editor.drag.set(1);
            PointerDispatch::acquire(h);
            redraw();
            return;
        }
        if t == WIRE {
            editor.handle.set(0);
            wire_click(editor.mouse.get(), shift());
            if !editor.wire_press.get().is_null() {
                editor.drag.set(DRAG_CONNECTION);
                PointerDispatch::acquire(h);
            }
            return;
        }
        if t == PLACE || t == PAINT_TOOL || t == TEXT_TOOL || t == BREAK_TOOL || t == SITE_POINT {
            place_at(editor.mouse.get());
            return;
        }
        editor.handle.set(0);
        if t == SELECT_TOOL {
            if !select_press(editor, h, keys) {
                return;
            }
        } else if wall_gesture() {
            start_wall_press(false);
        } else if editor.variant.get() == WALL_REGION {
            editor.snap_active.set(false);
            editor.start.set(editor.mouse.get());
            select_one(null_mut());
        } else {
            if t == STAIR {
                editor.drag_ctrl.set(ctrl());
            }
            editor.start.set(snap_position(
                editor.mouse.get(),
                false,
                ctrl(),
                keydown(KEY_S),
                shift(),
            ));
            select_one(null_mut());
        }
        if !wall_gesture() {
            editor.end.set(editor.start.get());
        }
        editor.drag.set(1);
        PointerDispatch::acquire(h);
        redraw();
    }
}

/// A double click outside the wall tools selects what it hits and opens
/// that item, or the room under the pointer.
///
/// # Safety
/// Run on the editor thread. The selection is read through its live
/// owner straight after the pick, before any dialog can retire it.
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
unsafe fn open_double_click(editor: &App) {
    // SAFETY: cancelling and picking borrow nothing from this frame. The
    // inline note editor receives the address that was just resolved.
    unsafe {
        cancel_drag();
        select_one(pick_frame_member(
            editor.mouse.get(),
            pick(editor.mouse.get()),
        ));
        if with_selected(|row| row.is(c"kind", c"text")) && note_inline(editor.sel.get()) {
            return;
        }
        if editor.sel.get().is_null()
            && room_specification(
                null_mut(),
                room_at(editor.faces.as_ptr(), editor.mouse.get()),
            )
        {
            return;
        }
        properties(SPEC);
    }
}

/// Left press with the select tool. Returns true when the press goes on
/// to become an ordinary drag of the selection.
///
/// # Safety
/// Run on the editor thread straight after the view took focus. A pick
/// is only an address: it is compared, stored as the selection or found
/// again in a live owner, and never read after a call that can dispatch.
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
unsafe fn select_press(editor: &App, h: *mut c_void, keys: u64) -> bool {
    let anchor = |point: V| {
        editor.end.set(point);
        editor.start.set(point);
    };
    // SAFETY: picking and grip tests read the live editor and return
    // values or addresses. Nothing here dispatches.
    let mut hit = unsafe { pick(editor.mouse.get()) };
    editor.last_click.set(editor.mouse.get());
    editor.have_click.set(true);
    // Finish borrowing the selected object before capture can reenter.
    let mut special = unsafe { handle_at(editor.mouse.get()) };
    if special == 0 && selection_count() == 1 {
        // SAFETY: the row was just found in a live owner and is used at
        // once, before anything else runs.
        unsafe {
            let row = with_selected(|row| row.as_ptr().cast_mut());
            if row.is_null() {
                select_one(null_mut());
            } else {
                special = selected_grip(row, editor.mouse.get());
            }
        }
    }
    if special == GRIP_CONNECT {
        reset_wiring();
        let source = editor.sel.get();
        editor.wire.set(source);
        editor.wire_press.set(source);
        editor.wire_first.set(source);
        editor.handle.set(GRIP_CONNECT);
        editor.drag.set(DRAG_CONNECTION);
        // SAFETY: the dispatch checks the editor again after capture.
        unsafe {
            PointerDispatch::acquire(h);
            redraw();
        }
        return false;
    }
    if special == GRIP_CURVE_A || special == GRIP_CURVE_B {
        let end = {
            // SAFETY: the wall list is live and read before the selection
            // changes. Only an address and a grip code leave this block.
            let walls = unsafe { PlanRef::from_raw(plan()) }.field(c"walls");
            let wall = walls.resolve_child(editor.sel.get());
            WallChain::read(walls, wall)
                .and_then(|chain| chain.end(special == GRIP_CURVE_B))
                .map(|(row, code)| (walls.at(row).as_ptr().cast_mut(), code))
        };
        let Some((row, code)) = end else {
            return false;
        };
        // SAFETY: the address was resolved from the live list above.
        unsafe { select_one(row) };
        special = code;
    }
    if special == 0 && keys & (MK_SHIFT | MK_CONTROL) != 0 {
        editor
            .marquee
            .set(if keys & MK_CONTROL != 0 { 2 } else { 1 });
        editor.drag.set(1);
        anchor(editor.mouse.get());
        // SAFETY: the dispatch checks the editor again after capture.
        unsafe { PointerDispatch::acquire(h) };
        return false;
    }
    if editor.copy_mode.get() != 0 && (selected(hit) || special == GRIP_MOVE) {
        editor.drag_copy.set(true);
        anchor(editor.mouse.get());
        editor.drag.set(1);
        // SAFETY: the dispatch checks the editor again after capture.
        unsafe {
            PointerDispatch::acquire(h);
            redraw();
        }
        return false;
    }
    // SAFETY: the group lookup compares addresses only.
    let on_object =
        !hit.is_null() && hit == editor.sel.get() && unsafe { picked_group(hit) } == c"objects";
    if special == 0 && !on_object {
        let before = PointerDispatch::current();
        // SAFETY: nothing is borrowed while the dimension prompt runs.
        if unsafe { measure_click(editor.mouse.get()) } {
            return false;
        }
        // A declined prompt ran a message loop. Carry on only with the
        // same tool, view and drawing, and with a pick that still exists.
        // SAFETY: the liveness test compares addresses only.
        if PointerDispatch::current() != before || !unsafe { pick_is_live(editor, hit) } {
            return false;
        }
    }
    editor.handle.set(special);
    // SAFETY: the grip ends are copied out of the live selection.
    let grips = unsafe { with_selected(grip_ends) };
    if let Some((grip_a, grip_b)) = grips.filter(|_| {
        editor.handle.get() == 0 && !editor.dim_extensions.get() && selection_count() == 1
    }) {
        // SAFETY: reads the handle size from live preferences.
        let reach = f64::from(unsafe { handle_radius() } + 4);
        if dist(editor.mouse.get(), grip_a) * tool_zoom() < reach {
            editor.handle.set(1);
        } else if dist(editor.mouse.get(), grip_b) * tool_zoom() < reach {
            editor.handle.set(2);
        }
    }
    if editor.handle.get() == 0 && (!selected(hit) || selection_count() == 1) {
        // SAFETY: the pick is null or live, as established above.
        hit = unsafe { pick_frame_member(editor.mouse.get(), hit) };
    }
    if editor.handle.get() == 0 && (selection_count() <= 1 || !selected(hit)) && !hit.is_null() {
        let corner = {
            // SAFETY: both trees are live and only read. The wall leaves
            // this block as an address.
            let (drawing, library) = unsafe {
                (
                    PlanRef::from_raw(plan()),
                    PlanRef::from_raw(scene_library().data),
                )
            };
            wall_corner(
                drawing,
                library,
                editor.level.get(),
                hit,
                editor.mouse.get(),
                tool_zoom(),
            )
            .map(|(wall, corner)| (wall.as_ptr().cast_mut(), corner))
        };
        if let Some((wall, corner)) = corner {
            hit = wall;
            // SAFETY: the address was resolved from the live list above.
            unsafe { select_one(hit) };
            editor.handle.set(corner);
        }
    }
    // SAFETY: the room label test and the selection take the pick as an
    // address and find its row themselves.
    unsafe {
        if editor.handle.get() == 0
            && (hit.is_null()
                || (picked_group(hit) == c"roomTags" && !hit_room_label(hit, editor.mouse.get())))
        {
            editor.marquee.set(3);
        } else if editor.handle.get() == 0 && (!selected(hit) || selection_count() == 1) {
            select_one(hit);
        }
    }
    // SAFETY: the drawing is live. The pick is looked up in the wall list
    // and the foundation is compared by address. Neither view is kept.
    let (curved, foundation) = unsafe {
        let drawing = PlanRef::from_raw(plan());
        (
            drawing.field(c"walls").resolve_child(hit).has(c"curve"),
            drawing.field(c"foundation").as_ptr().cast_mut(),
        )
    };
    if editor.handle.get() == 0 && curved {
        // SAFETY: selecting the curve resolves the wall again by address.
        unsafe { select_curve(hit) };
    }
    if editor.handle.get() == 0 && !hit.is_null() && hit == foundation && selection_count() == 1 {
        // SAFETY: both refresh with nothing borrowed.
        unsafe {
            update_ui();
            redraw();
        }
        return false;
    }
    if selection_count() == 1 {
        let mouse = editor.mouse.get();
        // SAFETY: the selected path is found in its live owner and only
        // an index leaves the read.
        let frame = unsafe {
            with_selected(|row| {
                if row.has(c"speed") {
                    nearest_point(row.field(c"points"), mouse)
                } else {
                    None
                }
            })
        };
        if let Some(index) = frame {
            editor.picked_frame.set(index);
        }
    }
    editor.start.set(editor.mouse.get());
    // SAFETY: both refresh with nothing borrowed.
    unsafe {
        update_ui();
        redraw();
    }
    true
}

#[cfg(test)]
mod snap_tests {
    use super::*;

    fn query() -> Snap {
        Snap {
            input: v(0.1, 0.0),
            objects: true,
            intersections: true,
            priority: 4,
            zoom: 1.0,
            radius: 5.0,
            ..Snap::default()
        }
    }

    #[test]
    fn crossing_respects_the_ray_and_segment_ends() {
        let a = v(0.0, 0.0);
        let dir = v(1.0, 0.0);
        let (t, p) = crossing(a, dir, v(2.0, -2.0), v(2.0, 0.0)).unwrap();
        assert_eq!((t, p.x, p.y), (2.0, 2.0, 0.0));
        assert!(crossing(a, dir, v(-2.0, -1.0), v(-2.0, 1.0)).is_none());
        assert!(crossing(a, dir, v(1.0, 1.0), v(2.0, 1.0)).is_none());
    }

    #[test]
    fn sampled_curves_ignore_self_intersections_and_keep_a_fixed_budget() {
        let mut snap = query();
        let path = CadPolyline {
            points: vec![v(-1.0, -1.0), v(1.0, 1.0), v(-1.0, 1.0), v(1.0, -1.0)],
            closed: false,
        };
        snap_curve_segments(&mut snap, &path, false);
        assert_eq!(snap.priority, 4);
        snap_segment(&mut snap, v(-2.0, 0.0), v(2.0, 0.0), 0.0, false);
        assert_eq!(snap.kind, SNAP_CROSS);
        assert_eq!(dist(snap.best, v(0.0, 0.0)), 0.0);
        for _ in 0..200 {
            snap.near_piece(SnapPiece::default(), 0);
        }
        assert_eq!(snap.pieces.len(), 160);
    }

    #[test]
    fn import_budget_can_stop_between_arc_endpoints() {
        let mut snap = query();
        let e = ImportedGeometry::Curve {
            center: V::default(),
            radius: 1.,
            angle: 0.,
            sweep: std::f64::consts::PI,
            full: false,
        };
        let mut left = 1;
        assert!(!snap_import(&mut snap, e, false, &mut left));
        assert_eq!(left, 0);
        assert_eq!(snap.best.x, 1.0);
        assert!(!snap_import(&mut snap, e, false, &mut left));
        assert_eq!(left, 0);
    }
}

#[cfg(test)]
mod pointer_tests {
    use super::*;

    /// One thread can run several cases, so each starts from known state.
    fn plan_editor() -> std::rc::Rc<App> {
        let editor = app();
        editor.clear_selection();
        editor.view.set(PLAN_VIEW);
        editor.tool.set(SELECT_TOOL);
        editor.variant.set(0);
        editor.edit_mode.set(0);
        editor.handle.set(0);
        editor.drag.set(0);
        editor.press_button.set(0);
        editor.chorded.set(false);
        editor.chain.set(false);
        editor.printing.set(false);
        editor.dpi.set(96);
        editor.zoom.set(1.0);
        editor.center.set(V::default());
        editor.start.set(V::default());
        editor.width.set(0);
        editor.height.set(0);
        editor.level.set(0);
        editor.wheel_tick.set(0);
        editor.zoom_count.set(0);
        editor
    }

    #[test]
    fn a_move_with_no_button_is_not_a_chord() {
        let plain = PointerInput::decode(WM_MOUSEMOVE, 0);
        assert_eq!(
            (plain.button, plain.buttons, plain.down, plain.up),
            (MK_LBUTTON, 0, false, false)
        );
        assert!(!plain.chord());
        let modified = PointerInput::decode(WM_MOUSEMOVE, MK_SHIFT | MK_CONTROL);
        assert_eq!(modified.buttons, 0);
        assert!(modified.shift() && modified.ctrl() && !modified.chord());
    }

    #[test]
    fn a_press_counts_its_own_button_and_chords_match_the_wrapping_test() {
        let right = PointerInput::decode(WM_RBUTTONDOWN, 0);
        assert_eq!((right.button, right.buttons), (MK_RBUTTON, MK_RBUTTON));
        assert!(right.down && !right.up && !right.chord());
        assert!(PointerInput::decode(WM_RBUTTONDOWN, u64::from(MK_LBUTTON)).chord());
        let double = PointerInput::decode(WM_LBUTTONDBLCLK, 0);
        assert!(double.down && double.button == MK_LBUTTON);
        let middle = PointerInput::decode(WM_MBUTTONUP, 0);
        assert_eq!((middle.button, middle.buttons), (MK_MBUTTON, 0));
        assert!(middle.up && !middle.down && !middle.chord());
        // A release build wrapped the subtraction. Every state must agree
        // with that result, including no buttons at all.
        for keys in 0..32u64 {
            for msg in [WM_MOUSEMOVE, WM_LBUTTONDOWN, WM_RBUTTONUP, WM_MBUTTONDOWN] {
                let input = PointerInput::decode(msg, keys);
                let wrapped = input.buttons & input.buttons.wrapping_sub(1) != 0;
                assert_eq!(input.chord(), wrapped, "message {msg} keys {keys}");
            }
        }
    }

    #[test]
    fn wheel_detents_are_signed_and_ignore_the_key_bits() {
        let forward = wheel_factor(120 << 16 | MK_CONTROL);
        assert!((forward - 1.15).abs() < 1e-12);
        let back = wheel_factor(u64::from(-120i16 as u16) << 16);
        assert!((back * 1.15 - 1.0).abs() < 1e-12);
        assert_eq!(wheel_factor(MK_SHIFT), 1.0);
        // Only the high word of the low half carries the rotation.
        assert_eq!(wheel_factor(1 << 32 | 240 << 16), wheel_factor(240 << 16));
    }

    #[test]
    fn a_zoom_box_fits_and_a_click_doubles_within_the_limits() {
        assert_eq!(
            region_zoom(v(3.0, 100.0), 1.0, 1.5, 800, 600),
            RegionZoom::Closer(3.0)
        );
        assert_eq!(
            region_zoom(v(-200.0, 1.0), 4.0, 60.0, 800, 600),
            RegionZoom::Closer(80.0)
        );
        // The same box is large enough once it spans six pixels.
        assert_eq!(
            region_zoom(v(-200.0, 2.0), 4.0, 60.0, 800, 600),
            RegionZoom::Fit(4.0)
        );
        assert_eq!(
            region_zoom(v(-200.0, 100.0), 1.0, 1.5, 800, 600),
            RegionZoom::Fit(4.0)
        );
    }

    #[test]
    fn only_a_short_drag_of_a_drawing_tool_selects() {
        assert!(short_drag_selects(PLACE, 0, false, 0.25));
        assert!(!short_drag_selects(PLACE, 0, false, 0.5));
        assert!(!short_drag_selects(PLACE, 0, true, 0.25));
        assert!(!short_drag_selects(SELECT_TOOL, 0, false, 0.0));
        assert!(!short_drag_selects(STAIR, 0, false, 0.0));
        for variant in [COUNTER_DRAW, SPLASH_DRAW, WALL_REGION, LINE_TOOL, CAM_WALL] {
            assert!(!short_drag_selects(PLACE, variant, false, 0.0));
        }
        assert!(!short_drag_selects(PLACE, 0, false, f64::NAN));
    }

    #[test]
    fn the_first_of_two_equally_near_path_points_is_picked() {
        let path =
            json::Owned::from_bytes(br#"{"points":[{"x":9},{"x":-2},{"x":2},{"x":2,"y":0}]}"#)
                .unwrap();
        let points = path.view().field(c"points");
        assert_eq!(nearest_point(points, V::default()), Some(1));
        assert_eq!(nearest_point(points, v(8.0, 0.0)), Some(0));
        assert_eq!(nearest_point(PlanRef::empty(), V::default()), None);
    }

    #[test]
    fn a_plain_move_ends_a_chord_and_starts_no_gesture() {
        let editor = plan_editor();
        editor.chorded.set(true);
        editor.center.set(v(5.0, -3.0));
        // SAFETY: this thread's editor has no document or windows, and
        // the message returns before any tool handler runs.
        unsafe { process_pointer(WM_MOUSEMOVE, 0, 0) };
        assert!(!editor.chorded.get());
        assert_eq!((editor.drag.get(), editor.press_button.get()), (0, 0));
        let mouse = editor.mouse.get();
        assert_eq!((mouse.x, mouse.y), (5.0, -3.0));

        // The chord lasts while a button is still held.
        editor.chorded.set(true);
        let held = tagPOINT { x: -20, y: 7 }.message_bits();
        // SAFETY: as above.
        unsafe { process_pointer(WM_MOUSEMOVE, u64::from(MK_LBUTTON), held) };
        assert!(editor.chorded.get());
        assert_eq!(editor.drag.get(), 0);
        let mouse = editor.mouse.get();
        assert_eq!((mouse.x, mouse.y), (-15.0, 4.0));
        editor.chorded.set(false);
    }

    #[test]
    fn the_wheel_zooms_the_plan_about_the_pointer_and_records_history() {
        let editor = plan_editor();
        // SAFETY: with no window the cursor conversion fails harmlessly
        // and the redraw request has nothing to invalidate.
        unsafe { process_pointer(WM_MOUSEWHEEL, 120 << 16, 0) };
        assert!((editor.zoom.get() - 1.15).abs() < 1e-12);
        let center = editor.center.get();
        assert_eq!((center.x, center.y), (0.0, 0.0));
        assert_eq!(editor.zoom_entries().len(), 1);
        assert_ne!(editor.wheel_tick.get(), 0);
        assert_eq!(editor.drag.get(), 0);
        editor.zoom.set(1.0);
        editor.zoom_count.set(0);
        editor.wheel_tick.set(0);
    }
}

#[cfg(test)]
mod snap_scene_tests {
    use super::*;

    fn drawing_editor(tool: i32) -> std::rc::Rc<App> {
        let editor = app();
        editor.clear_selection();
        editor.tool.set(tool);
        editor.variant.set(0);
        editor.edit_mode.set(0);
        editor.handle.set(0);
        editor.printing.set(false);
        editor.dpi.set(96);
        editor.zoom.set(1.0);
        editor.start.set(V::default());
        editor.level.set(0);
        editor
    }

    fn scene<'a>(editor: &'a App, plan: &'a json::Owned) -> SnapScene<'a> {
        SnapScene {
            editor,
            plan: plan.view(),
            lib: PlanRef::empty(),
            prefs: PlanRef::empty(),
            points: PlanRef::empty(),
            selection: PlanRef::empty(),
        }
    }

    fn at(point: V) -> SnapRequest {
        SnapRequest {
            point,
            drawing: false,
            ctrl: false,
            suspend: false,
            shift: false,
        }
    }

    fn search(scene: &SnapScene<'_>, request: SnapRequest) -> SnapOutcome {
        snap_search(
            scene,
            request,
            |_, _| None,
            |terrain| terrain.field(c"perimeter"),
        )
    }

    #[test]
    fn walls_are_offered_in_plan_order_and_an_equal_later_end_never_wins() {
        let plan = json::Owned::from_bytes(
            br#"{"levels":[{"id":"L1"},{"id":"L2"}],"walls":[
            {"id":"w1","levelId":"L1","thickness":6,"a":{"x":10,"y":0},"b":{"x":10,"y":50}},
            {"id":"w2","levelId":"L1","thickness":6,"a":{"x":-10,"y":0},"b":{"x":-10,"y":50}},
            {"id":"w3","levelId":"L2","thickness":6,"a":{"x":1,"y":0},"b":{"x":1,"y":50}}]}"#,
        )
        .unwrap();
        let editor = drawing_editor(PLACE);
        let found = search(&scene(&editor, &plan), at(V::default()));
        assert_eq!((found.point.x, found.point.y), (10.0, 0.0));
        assert_eq!((found.kind, found.active), (SNAP_END, true));
        assert_eq!(found.marker.map(|m| (m.x, m.y)), Some((10.0, 0.0)));

        // The select tool never snaps an item to itself. The selection is
        // only compared by address.
        editor.tool.set(SELECT_TOOL);
        let first = plan.view().field(c"walls").at(0).as_ptr().cast_mut();
        editor.sel.set(first);
        let other = search(&scene(&editor, &plan), at(V::default()));
        assert_eq!((other.point.x, other.point.y), (-10.0, 0.0));
        editor.clear_selection();
    }

    #[test]
    fn hosted_openings_and_objects_snap_only_on_the_active_floor() {
        let plan = json::Owned::from_bytes(
            br#"{"levels":[{"id":"L1"},{"id":"L2"}],
            "walls":[{"id":"w","levelId":"L1","thickness":6,"a":{"x":0,"y":100},"b":{"x":100,"y":100}}],
            "openings":[{"id":"o","wallId":"w","offset":40,"width":30}],
            "objects":[
            {"id":"t","levelId":"L1","x":200,"y":200,"width":20,"depth":10,"rotation":0},
            {"id":"u","levelId":"L2","x":300.5,"y":300.5,"width":20,"depth":10}]}"#,
        )
        .unwrap();
        let editor = drawing_editor(PLACE);
        let view = scene(&editor, &plan);
        // An opening has no position of its own. Its host wall supplies
        // the floor, the center and the footprint.
        let opening = search(&view, at(v(40.0, 100.5)));
        assert_eq!((opening.point.x, opening.point.y), (40.0, 100.0));
        assert_eq!(opening.kind, SNAP_CENTER);
        let object = search(&view, at(v(200.4, 200.0)));
        assert_eq!((object.point.x, object.point.y), (200.0, 200.0));
        assert_eq!(object.kind, SNAP_CENTER);
        let upstairs = search(&view, at(v(300.4, 300.4)));
        assert_eq!((upstairs.point.x, upstairs.point.y), (300.0, 300.0));
        assert!(!upstairs.active);
    }

    #[test]
    fn early_exits_report_no_marker_and_a_plane_edge_reports_its_own() {
        let plan = json::Owned::from_bytes(br#"{"levels":[{"id":"L1"}]}"#).unwrap();
        let editor = drawing_editor(PLACE);
        let view = scene(&editor, &plan);
        let free = search(
            &view,
            SnapRequest {
                ctrl: true,
                ..at(v(3.4, 7.6))
            },
        );
        assert_eq!((free.point.x, free.point.y), (3.4, 7.6));
        assert!(free.marker.is_none() && !free.active);

        editor.variant.set(ROOF_PLANE);
        let edge = snap_search(
            &view,
            at(v(3.4, 7.6)),
            |_, ceiling| (!ceiling).then_some(v(7.0, 8.0)),
            |terrain| terrain,
        );
        assert_eq!((edge.point.x, edge.point.y), (7.0, 8.0));
        assert_eq!(edge.marker.map(|m| (m.x, m.y)), Some((7.0, 8.0)));
        assert!(edge.active);
        editor.variant.set(0);
    }

    #[test]
    fn a_retired_selection_is_compared_but_never_read() {
        let editor = drawing_editor(SELECT_TOOL);
        editor.handle.set(1);
        editor.sel.set(std::ptr::dangling_mut());
        // SAFETY: this thread's editor has no drawing. The selection is an
        // invalid address on purpose, which the query may only compare.
        let q = unsafe { snap_position(v(3.4, 7.6), false, false, false, false) };
        assert_eq!((q.x, q.y), (3.0, 8.0));
        let marker = editor.snapped.get();
        assert_eq!((marker.x, marker.y), (3.0, 8.0));
        assert!(!editor.snap_active.get());
        editor.clear_selection();
        editor.handle.set(0);
    }
}
