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
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
pub unsafe fn publish_edit(ok: bool) {
    unsafe { publish_with_roof(ok, true) }
}

/// # Safety
/// As for publish_edit. Pass false only after reviewing a ceiling edit that
/// explicitly keeps the current roof and its openings unchanged.
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
pub(crate) unsafe fn publish_with_roof(ok: bool, update_roof: bool) {
    if !on_editor_thread() || spec_result(ok) || ASKING_HEIGHT.get() {
        return;
    }
    let label = app().action.get();
    if ok {
        // SAFETY: the prompt runs with nothing borrowed. The flag holds back
        // any edit that is published while it is showing.
        match scoped_value(&ASKING_HEIGHT, true, || unsafe { confirm_floor_height() }) {
            HeightDecision::Continue => {}
            HeightDecision::Superseded => return,
            HeightDecision::Cancel => {
                // SAFETY: the document belongs to this editor, and no view of its
                // drawing is alive while history restores it.
                unsafe { travel(app().doc.as_ptr(), 0) };
                app().clear_selection();
                // SAFETY: refreshes with nothing borrowed.
                unsafe { refresh() };
                return;
            }
        }
    }
    // SAFETY: the drawing is live. Only the address of the current floor
    // is kept, as an identity.
    let active = unsafe { PlanRef::from_raw(plan()) }
        .field(c"levels")
        .at(app().level.get())
        .as_ptr()
        .cast_mut();
    // SAFETY: the document belongs to this editor, no view of its drawing
    // is alive, and the label is a local copy.
    if !ok || !unsafe { commit_with_roof(app().doc.as_ptr(), fixed_cstr(&label), update_roof) } {
        if !ok {
            // SAFETY: the document belongs to this editor, and no view of its
            // drawing is alive while history restores it.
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
        // SAFETY: both run with nothing borrowed. The message is static
        // text, or text that the document keeps for its last error.
        unsafe {
            refresh();
            notice(message);
        }
        return;
    }
    // SAFETY: the drawing and the room list are live and only read while
    // the selection is reconciled. The refresh then runs with nothing
    // borrowed.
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
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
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
        // SAFETY: the drawing is live and only read while the rooms of
        // each floor are found. The editor then takes the new graph.
        let graph = refresh_levels(&editor, unsafe { PlanRef::from_raw(plan()) });
        // SAFETY: no control reads the old graph during this pass.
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
    #[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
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
    #[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
    pub(crate) unsafe fn edit_private(mut self, target: PlanEdit<'_>) -> bool {
        // SAFETY: the form owns everything it shows and has no owner.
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
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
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
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
pub unsafe extern "C" fn ask(form: *mut Form) -> bool {
    // Only the editor thread has the windows a dialog needs.
    if form.is_null() || !editor_available() {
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

/// Open the specification of the selection, or one of the other forms
/// that share this entry.
///
/// # Safety
/// Run on the editor thread with nothing borrowed from the drawing. Each
/// form runs a message loop.
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
unsafe fn properties(command: i32) {
    let editor = app();
    let _mode = TemporaryCell::new(
        &editor.spec_edit,
        command == SPEC && !editor.sel.get().is_null(),
    );
    // SAFETY: both forms find the selection through its live owners.
    unsafe {
        if command == SPEC && selection_count() > 1 {
            inspect_selection();
        } else {
            single_properties(command);
        }
    }
}

/// The open document: its root and the count of documents opened before
/// it. A reused address alone never names the same document.
fn document_identity() -> Option<(*mut Json, u32)> {
    DrawingMark::capture().map(|mark| (mark.root, mark.instance))
}

/// The turn a stair form names.
fn stair_turn(text: &CStr) -> Option<&'static CStr> {
    let text = text.to_bytes();
    if text.eq_ignore_ascii_case(b"left") {
        Some(c"left")
    } else if text.eq_ignore_ascii_case(b"right") {
        Some(c"right")
    } else {
        None
    }
}

/// Whether a stair can have this many risers.
fn riser_count_valid(risers: f64) -> bool {
    !(risers < 2.0 || risers > 512.0 || floor(risers) != risers)
}

/// Copy the stair values of the general form to the item: its turn and
/// whichever of the rise and the riser count was changed. A turn that is
/// neither left nor right is refused.
fn apply_stair_values(
    mut item: PlanEdit<'_>,
    form: &PropertyForm<'_>,
    values: PlanRef<'_>,
) -> bool {
    let mut ok = true;
    if values.has(c"turn") {
        match stair_turn(values.text(c"turn")) {
            Some(turn) => item.set_text(c"turn", turn),
            None => ok = false,
        }
    }
    for field in &form.fields {
        if field.target == PropertyTarget::Temporary
            && matches!(field.key.to_bytes(), b"rise" | b"risers")
        {
            if let Some(number) = field.changed {
                item.set_number(&field.key, number);
            }
        }
    }
    ok
}

/// Apply the values of the general form that are more than plain fields
/// of the item. Returns false when the result is not a valid item, so
/// that the whole edit is discarded.
///
/// # Safety
/// Run on the editor thread with exclusive access to the live drawing
/// `p`. The item `o` is null or a live row of it. Nothing here dispatches.
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
unsafe fn apply_specification(
    editor: &App,
    p: *mut Json,
    o: *mut Json,
    form: &PropertyForm<'_>,
    values: PlanRef<'_>,
) -> bool {
    // SAFETY: the item is null or live. Each view or edit of it ends
    // before the next begins. The two edits of the whole drawing find the
    // item again by address, and it is used afterwards only if it is
    // still a live row.
    unsafe {
        let mut ok = apply_stair_values(PlanEdit::from_raw(o), form, values);
        let item = PlanRef::from_raw(o);
        if item.has(c"risers")
            && item.num(c"risers") != stair_layout(p, o, None, null_mut()).risers as f64
        {
            ok = false;
        }
        if item.has(c"wallId") {
            let walls = PlanRef::from_raw(p).field(c"walls");
            let wall = walls.find_id(item.text(c"wallId")).as_ptr().cast_mut();
            let offset = item.num(c"offset");
            ok = position_saved_opening(PlanEdit::from_raw(p), wall, o, offset);
            if !pick_is_live(editor, o) {
                return ok;
            }
        }
        if values.has(c"length") {
            let item = PlanRef::from_raw(o);
            let end = item.along(values.num(c"length"));
            if item.has(c"thickness") {
                let start = item.point(c"a");
                ok = reposition_wall(
                    PlanEdit::from_raw(p),
                    PlanRef::from_raw(scene_library().data),
                    o,
                    start,
                    end,
                );
                if !pick_is_live(editor, o) {
                    return ok;
                }
            } else {
                PlanEdit::from_raw(o).set_point(c"b", end);
            }
        }
        if values.has(c"angle") {
            PlanEdit::from_raw(o).set_number(
                c"rotation",
                values.num(c"angle") * std::f64::consts::PI / 180.0,
            );
        }
        let item = PlanRef::from_raw(o);
        if item.has(c"risers") && !riser_count_valid(item.num(c"risers")) {
            ok = false;
        }
        ok
    }
}

/// Edit where the living area label sits. Returns whether it changed.
///
/// # Safety
/// Run on the editor thread while the selection is the live label of the
/// current floor, with nothing borrowed from the drawing.
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
unsafe fn edit_living_label(editor: &App) -> bool {
    let mut fields = [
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
    let mut ui = Inspector {
        title: wide_ptr!("Living Area Label"),
        target: editor.sel.get(),
        fields: fields.as_mut_ptr(),
        count: fields.len() as i32,
        owner: editor.main.get(),
        ..Default::default()
    };
    // SAFETY: the descriptor, its two fields and their static text live
    // through the call, and the target is the live label.
    unsafe { inspect_settings(&mut ui) }
}

/// # Safety
/// Run on the editor thread with nothing borrowed from the drawing. A
/// form runs a message loop, so the document and the selection are both
/// checked again before anything is written.
#[no_mangle]
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
pub unsafe extern "C" fn single_properties(command: i32) {
    if !editor_available() {
        return;
    }
    let editor = app();
    let item = || editor.sel.get();
    if command == SPEC && !item().is_null() {
        // SAFETY: the label is a live row, compared by address. Its form
        // edits it in place and the edit is published with nothing
        // borrowed.
        unsafe {
            if item() == living_label() {
                if edit_living_label(&editor) {
                    changed(true);
                }
                return;
            }
        }
        // SAFETY: each form compares the address with the live rows of
        // its own kind and never reads through it. One that opens runs a
        // message loop, so the address is read again for the next.
        let handled = unsafe {
            solar_specification(item())
                || walk_specification(item())
                || camera_specification(item())
                || edit_plan_schedule(item())
                || dim_specification(item())
                || note_spec(item())
                || cad_specification(item())
                || plant_specification(item())
                || site_specification(item())
                || mep_specification(item())
                || electrical_specification(item())
                || trim_specification(item())
                || corner_specification(item())
                || fixture_specification(item())
                || edit_cabinet(item())
                || edit_counter(item())
                || frame_specification(item())
                || deck_specification(item())
                || stair_specification(item())
                || wall_specification(item())
                || opening_specification(item())
                || room_specification(item(), -1)
                || foundation_specification(item())
                || roof_specification(item())
                || structure_spec(item())
        };
        if handled {
            return;
        }
    }
    let mut o = item();
    // SAFETY: the owners are only searched for the address.
    if !unsafe { pick_is_live(&editor, o) } {
        // An earlier command already removed the selected item.
        editor.clear_selection();
        if command == SPEC {
            return;
        }
        o = null_mut();
    }
    let p = plan();
    let document = document_identity();
    // SAFETY: the item is null or live. The form copies what it shows,
    // so nothing of the drawing is borrowed once it is built.
    let (mut f, mut scratch) = unsafe {
        property_fields(
            command,
            PlanRef::from_raw(o),
            PlanRef::from_raw(p).settings(),
            || stair_layout(p, o, None, null_mut()),
        )
    };
    // SAFETY: the form owns its values and has no owner window to keep.
    if !unsafe { f.show(null_mut()) } {
        return;
    }
    let uses_item = command != DEFAULTS && command != SAVE_CAMERA;
    // SAFETY: the owners are only searched for the address.
    if p != plan()
        || document != document_identity()
        || (command == SPEC && item() != o)
        || (uses_item && !unsafe { pick_is_live(&editor, o) })
    {
        return;
    }
    f.apply(PropertyTarget::Temporary, scratch.edit());
    // SAFETY: the same document is still open, so its root is live, and
    // the item is null or was found live just above. Each edit ends
    // before the next begins and nothing here dispatches.
    let ok = unsafe {
        if command == DEFAULTS {
            let mut drawing = PlanEdit::from_raw(p);
            let mut defaults = drawing.field(c"settings");
            f.apply(PropertyTarget::Defaults, defaults.reborrow());
            f.apply(PropertyTarget::Door, defaults.field(c"door"));
            f.apply(PropertyTarget::Window, defaults.field(c"window"));
        } else if uses_item {
            f.apply(PropertyTarget::Item, PlanEdit::from_raw(o));
        }
        if command == SAVE_CAMERA {
            let pose = CapturedView::capture();
            let mut drawing = PlanEdit::from_raw(p);
            let mut cam = drawing.append_entity(c"cameras", None);
            cam.set_text(c"name", scratch.view().text(c"name"));
            pose.write_to(cam);
            true
        } else if command == SPEC {
            apply_specification(&editor, p, o, &f, scratch.view())
        } else {
            true
        }
    };
    // SAFETY: the edit is complete and no view of the drawing is alive.
    unsafe { changed(ok) };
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
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
pub unsafe extern "C" fn translate(mut o: *mut Json, delta: V, handle: i32, dest: V) -> bool {
    if !on_editor_thread() || o.is_null() {
        return false;
    }
    let editor = app();
    // SAFETY: the label is a live row, compared by address. The caller
    // lends the item for editing.
    if o == unsafe { living_label() } {
        shift_living_label(unsafe { PlanEdit::from_raw(o) }, delta);
        return true;
    }
    // SAFETY: the caller lends a live item, and the drawing and the
    // catalog are live roots. These views are read only until the item
    // or the drawing is next edited.
    let (drawing, row, library) = unsafe {
        (
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(o),
            PlanRef::from_raw(scene_library().data),
        )
    };
    if row.has(c"position") && row.has(c"target") {
        let Some(change) =
            CameraMove::between(row, handle, sub(dest, delta), dest, editor.drag_shift.get())
        else {
            return false;
        };
        // SAFETY: the move owns only numbers, and the camera is live.
        unsafe { change.commit(o) };
        return true;
    }
    if row.has(c"from") && row.has(c"to") && drawing.field(c"wires").child_index(o).is_some() {
        let Some(bow) = wire_bow(library, drawing, row, dest) else {
            return false;
        };
        // SAFETY: the bow is a number, so no view of the wire is in use.
        unsafe { PlanEdit::from_raw(o) }.set_number(c"bow", bow);
        return true;
    }
    if row.has(c"a") && row.has(c"offset") && drawing.field(c"dimensions").child_index(o).is_some()
    {
        // SAFETY: the dimension is found again by address and edited
        // with no view of it in use.
        return unsafe { move_dimension(o, handle, delta, dest) };
    }
    if handle >= 100 {
        // SAFETY: the caller lends the item whose vertex moves.
        return unsafe { edit_ring_vertex(o, handle, dest) };
    }
    if o == editor.preview_member.get() {
        // SAFETY: the preview is live and selected. Storing it replaces
        // the selection, which is then found through its live owners.
        o = unsafe {
            if !selected(o) || !resolve_frame_edit() {
                return false;
            }
            live_selected(&editor)
        };
        if o.is_null() {
            return false;
        }
    }
    // Materializing a framing preview may have replaced the old row.
    // SAFETY: the item is the one the caller lent or the live selection.
    let (drawing, item) = unsafe { (PlanRef::from_raw(plan()), PlanRef::from_raw(o)) };
    match ItemShift::resolve(drawing, item, delta, handle, dest) {
        None => return false,
        Some(ItemShift::Wall(a, b)) => {
            // SAFETY: the shift owns only points. The wall is found again
            // by address during the exclusive edit of the drawing.
            return reposition_wall(unsafe { PlanEdit::from_raw(plan()) }, library, o, a, b);
        }
        Some(ItemShift::Detach) => {
            // SAFETY: no view of the item is in use while it is edited.
            unsafe {
                PlanEdit::from_raw(o).unset(c"wallId");
                translate_body(o, delta);
            }
            return true;
        }
        Some(ItemShift::Body) => {}
        // SAFETY: the shift owns its geometry, so the item is free to edit.
        Some(change) => return change.apply(unsafe { PlanEdit::from_raw(o) }),
    }
    // SAFETY: a temporary room label is known by its address alone. The
    // stored label that replaces it is a live row of the drawing.
    unsafe {
        if (delta.x != 0. || delta.y != 0.) && automatic_room(o) {
            o = stored_room(room_index(o));
            if o.is_null() {
                return false;
            }
        }
    }
    // SAFETY: the item is live, as lent or as just stored in the drawing.
    let (drawing, item) = unsafe { (PlanRef::from_raw(plan()), PlanRef::from_raw(o)) };
    if item.has(c"at")
        && drawing
            .field(c"roomTags")
            .find_id(item.id())
            .same_node(item)
    {
        // SAFETY: measure with the plan unchanged, then end all reads before editing.
        let change = unsafe { room_label_move(item, delta) };
        // SAFETY: the move owns its numbers, so the label is free to edit.
        change.apply(unsafe { PlanEdit::from_raw(o) });
        return true;
    }
    if item.has(c"baseA") && item.has(c"outline") {
        let t = Transform {
            delta,
            ..Default::default()
        };
        // SAFETY: the roof plane is a live row and no view of it is in
        // use while it and its children move.
        unsafe {
            mark_plane(plan(), o);
            transform_roof_children(o, t);
        }
    }
    // SAFETY: no view of the item is in use while it moves.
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

/// Add an item to the selection, or take it out again.
///
/// # Safety
/// Run on the editor thread. The address is only stored and compared.
#[no_mangle]
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
pub unsafe extern "C" fn toggle_selection(o: *mut Json) -> bool {
    if !editor_available() {
        return false;
    }
    let editor = app();
    editor.context_selection.set(false);
    editor.dim_extensions.set(false);
    if o.is_null() {
        return false;
    }
    if editor.sel.get().is_null() {
        // SAFETY: selecting stores the address and reads nothing.
        unsafe { select_one(o) };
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

/// Move the whole selection, or turn it a quarter about its middle.
///
/// # Safety
/// Run on the editor thread with nothing borrowed from the drawing. The
/// selection is measured and moved through its live owners.
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
unsafe fn move_selection(delta: V, turn: bool) -> bool {
    let angle = if turn {
        std::f64::consts::PI / 2.0
    } else {
        0.0
    };
    // SAFETY: measuring keeps no view, so the transform edits freely.
    unsafe {
        let bounds = selection_bounds();
        bounds.valid
            && transform_selection(delta, angle, mul(add(bounds.lo, bounds.hi), 0.5), false)
    }
}

/// Flip an item from the catalog. Nothing else has a mirror image.
fn toggle_mirror(mut item: PlanEdit<'_>) -> bool {
    if !item.view().has(c"catalogId") {
        return false;
    }
    let mirrored = item.view().flag(c"mirrored");
    item.set_flag(c"mirrored", !mirrored);
    true
}

/// The flag each toggle command flips.
fn toggle_key(command: i32) -> &'static CStr {
    match command {
        REVERSE_WALL => c"reverseLayers",
        ROOM_BOUNDARY => c"noRoomDef",
        HINGE => c"hingeAtB",
        _ => c"swingRight",
    }
}

/// Whether a toggle command applies to a row. The wall commands take a
/// straight wall, which must have layers to reverse. The door commands
/// take a door.
fn toggle_applies(command: i32, drawing: PlanRef<'_>, row: PlanRef<'_>) -> bool {
    if matches!(command, REVERSE_WALL | ROOM_BOUNDARY) {
        row.has(c"a")
            && row.has(c"thickness")
            && !row.has(c"n")
            && (command != REVERSE_WALL || wall_has_layers(drawing, row))
    } else {
        row.is(c"kind", c"door")
    }
}

/// Flip the flag of a toggle command on one row.
fn apply_toggle(command: i32, mut row: PlanEdit<'_>) {
    let key = toggle_key(command);
    if matches!(command, REVERSE_WALL | ROOM_BOUNDARY) {
        let on = row.view().flag(key);
        row.set_flag(key, !on);
    } else {
        reverse_opening(row, key, true);
    }
}

/// Make a saved layer set the active one.
fn activate_layer_set(mut drawing: PlanEdit<'_>, index: i32) -> bool {
    let set = drawing.view().field(c"layerSets").at(index);
    if set.is_null() {
        return false;
    }
    let key = set.id().to_owned();
    drawing.set_text(c"activeLayerSet", &key);
    true
}

/// The step an arrow key takes across the plan.
fn arrow_delta(key: i32, step: f64) -> V {
    match key {
        37 => v(-step, 0.0),
        38 => v(0.0, -step),
        39 => v(step, 0.0),
        40 => v(0.0, step),
        _ => v(0.0, 0.0),
    }
}

/// How far an arrow key pans the view while nothing is selected.
fn scroll_distance(prefs: PlanRef<'_>, metric: bool) -> f64 {
    let fallback = if metric { 300.0 / 25.4 } else { 12.0 };
    clamp(prefs.number(c"scrollDistance", fallback), 0.001, 12000.0)
}

/// The selected address, after dropping a selection that an earlier
/// command retired.
///
/// # Safety
/// Run on the editor thread with the drawing, the temporary room list
/// and the framing preview live.
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
unsafe fn checked_selection(editor: &App) -> *mut Json {
    // SAFETY: the owners are only searched for the address.
    let item = unsafe { live_selected(editor) };
    if item.is_null() && !editor.sel.get().is_null() {
        editor.clear_selection();
    }
    item
}

/// Flip a wall or door flag on every selected row it applies to. Returns
/// whether anything changed.
///
/// # Safety
/// Run on the editor thread with exclusive access to the drawing and
/// nothing borrowed from it.
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
unsafe fn toggle_selected(editor: &App, command: i32) -> bool {
    let mut edited = false;
    for i in 0..selection_count() {
        let target = selected_at(i);
        // SAFETY: the row is found live by its address before the lock
        // lookup or anything else reads it. A retired row is skipped.
        let applies = unsafe {
            read_scene(editor, |scene| {
                toggle_applies(command, scene.drawing, scene.row(target))
            }) && !item_locked(target)
        };
        if applies {
            // SAFETY: the row was found live just above and nothing has
            // run since. No view of it is in use.
            apply_toggle(command, unsafe { PlanEdit::from_raw(target) });
            edited = true;
        }
    }
    edited
}

/// Delete the current floor after asking. Returns whether to publish an
/// edit and whether it worked.
///
/// # Safety
/// Run on the editor thread with nothing borrowed from the drawing. The
/// prompt runs a message loop.
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
unsafe fn remove_current_floor(editor: &App) -> Option<bool> {
    let mark = DrawingMark::capture()?;
    let index = editor.level.get();
    // SAFETY: the drawing is live. Only two answers leave this read.
    let (stamp, foundation) = unsafe {
        let drawing = PlanRef::from_raw(plan());
        let levels = drawing.field(c"levels");
        if !removable_level(levels, index) {
            return None;
        }
        (
            drawing.stamp(0),
            drawing
                .field(c"foundation")
                .is(c"levelId", levels.at(index).id()),
        )
    };
    if foundation {
        // SAFETY: the foundation command asks and edits on its own, with
        // nothing borrowed here.
        unsafe { delete_foundation(false) };
        return None;
    }
    // SAFETY: the owner is this editor's window or null, and the text is
    // static. Nothing is borrowed while the prompt runs.
    let answer = unsafe {
        native_prompt(
            editor.main.get(),
            wide_ptr!("Delete this floor and the items on it?"),
            wide_ptr!("Delete Current Floor"),
            4 | 48 | 256,
        )
    };
    if answer != 6 {
        return None;
    }
    // The modal prompt can replace the document, change floors
    // or add items that were not part of the confirmation.
    // SAFETY: the open drawing is live, whichever one it now is.
    if !mark.current() || unsafe { PlanRef::from_raw(plan()) }.stamp(0) != stamp {
        return None;
    }
    // SAFETY: the same drawing is open and unchanged. It is edited
    // exclusively, and the catalog is a root apart from it.
    let ok = unsafe {
        remove_floor(
            PlanRef::from_raw(scene_library().data),
            PlanEdit::from_raw(plan()),
            index,
        )
    };
    editor.clear_selection();
    Some(ok)
}

/// Give the selected room, or the room under the pointer, one of the
/// listed room types.
///
/// # Safety
/// Run on the editor thread with exclusive access to the drawing and
/// nothing borrowed from it.
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
unsafe fn choose_room_type(editor: &App, index: i32) -> Option<bool> {
    // SAFETY: the list is copied out of the live catalog and drawing.
    let types = unsafe {
        read_scene(editor, |scene| {
            available_room_types(scene.library, scene.drawing)
        })
    };
    let kind = types.view().at(index);
    if kind.is_null() {
        return None;
    }
    // SAFETY: the selection is found through its live owners. A room
    // label that is not yet stored is known by its address alone, and
    // storing it yields a live row of the drawing. The type key is owned
    // by the copied list, which outlives the call that reads it.
    unsafe {
        let mut room = checked_selection(editor);
        let stored = read_scene(editor, |scene| {
            let row = scene.row(room);
            !row.is_null()
                && scene
                    .drawing
                    .field(c"roomTags")
                    .find_id(row.id())
                    .same_node(row)
        });
        if !stored {
            room = stored_room(if automatic_room(room) {
                room_index(room)
            } else {
                room_at(editor.faces.as_ptr(), editor.mouse.get())
            });
        }
        if room.is_null() {
            return None;
        }
        assign_room_type(room, kind.id().as_ptr().cast_mut());
        select_one(room);
    }
    Some(true)
}

/// An arrow key nudges the selection, or pans the view when nothing is
/// selected.
///
/// # Safety
/// Run on the editor thread with nothing borrowed from the drawing.
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
unsafe fn arrow_key(editor: &App, key: i32) -> Option<bool> {
    let coarse = keydown(VK_SHIFT);
    // SAFETY: the selection is found through its live owners.
    let item = unsafe { checked_selection(editor) };
    // SAFETY: the roots are live and only numbers and a test leave the read.
    let (step, scroll, foundation) = unsafe {
        read_scene(editor, |scene| {
            let metric = plan_units(scene.drawing) >= MM;
            (
                grid_step(scene.prefs, metric, coarse),
                scroll_distance(scene.prefs, metric),
                scene.drawing.field(c"foundation").as_ptr() == item.cast_const(),
            )
        })
    };
    let mut delta = arrow_delta(key, step);
    if item.is_null() {
        // SAFETY: the view is saved and repainted with nothing borrowed.
        unsafe {
            remember_zoom();
            editor
                .center
                .set(add(editor.center.get(), mul(unit(delta), scroll)));
            redraw();
        }
        return None;
    }
    if editor.selection_len() == 1 && foundation {
        return None;
    }
    if editor.view.get() != PLAN_VIEW {
        // SAFETY: the nudge reads the live view and preferences.
        delta = unsafe { model_nudge(key, coarse) };
        if length(delta) < 1e-6 {
            return None;
        }
    }
    // SAFETY: the item was found live above and nothing is borrowed
    // while the selection moves.
    Some(unsafe {
        if editor.selection_len() > 1 {
            move_selection(delta, false)
        } else {
            translate(item, delta, 0, v(0.0, 0.0))
        }
    })
}

/// Run one editing command. `None` means there is no edit to publish.
/// Otherwise the answer says whether the edit worked.
///
/// # Safety
/// Run on the editor thread with nothing borrowed from the drawing. Many
/// commands open dialogs or refresh the interface, so each one reads the
/// editor again and resolves the selection through its live owners.
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
unsafe fn run_edit_command(command: i32) -> Option<bool> {
    let editor = app();
    if matches!(command, DELETE_ITEM | CUT) {
        // SAFETY: the lock lookup finds each selected row through its
        // live owner. Storing a framing preview edits the drawing with
        // nothing borrowed here.
        unsafe {
            if removal_blocked() {
                status();
                return None;
            }
            if !resolve_frame_edit() {
                return Some(false);
            }
        }
    }
    let p = plan();
    // SAFETY: each arm hands over to one command with nothing borrowed
    // here. The drawing root is the open document, read on this thread
    // just above, and no arm keeps a view across a call that dispatches.
    unsafe {
        match command {
            CAD_TERRAIN | SITE_BUILD | SITE_SETUP | SITE_CLEAR | SITE_UNDO_POINT => {
                edit_terrain(command).then_some(true)
            }
            CAD_WALLS => convert_cad_walls().then_some(true),
            SPEC | DEFAULTS | SAVE_CAMERA => {
                properties(command);
                None
            }
            SELECT_ALL => {
                set_tool(SELECT_TOOL);
                select_region(v(-100000000.0, -100000000.0), v(100000000.0, 100000000.0));
                None
            }
            CUT | COPY_ITEM => {
                if !CopyAccess::capture().allows(command) || !copy_selection(command == CUT) {
                    return None;
                }
                if command == COPY_ITEM {
                    update_ui();
                    return None;
                }
                erase_selection();
                Some(true)
            }
            PASTE => {
                if PlanRef::from_raw(editor.clipboard.get()).flag(c"wallBand") {
                    crate::walls::paste_band();
                } else if !editor.clipboard.get().is_null() {
                    if editor.view.get() != PLAN_VIEW {
                        show_view(PLAN_VIEW);
                    }
                    edit_mode(POSITION_PASTE);
                }
                None
            }
            DELETE_ITEM => {
                if editor.sel.get().is_null() {
                    return None;
                }
                let foundation = PlanRef::from_raw(p).field(c"foundation").as_ptr();
                if selected(foundation.cast_mut()) {
                    delete_foundation(true);
                    return None;
                }
                erase_selection();
                Some(true)
            }
            ROTATE_ITEM => can_rotate_items().then(|| move_selection(v(0.0, 0.0), true)),
            MIRROR => {
                checked_selection(&editor);
                edit_selected(&editor, toggle_mirror)
                    .unwrap_or(false)
                    .then_some(true)
            }
            REVERSE_WALL | ROOM_BOUNDARY | HINGE | SWING => {
                toggle_selected(&editor, command).then_some(true)
            }
            REMOVE_LEVEL => remove_current_floor(&editor),
            SWAP_UP | SWAP_DOWN => {
                let level = editor.level.get();
                let next = level + if command == SWAP_UP { 1 } else { -1 };
                if !can_exchange_levels_for(PlanRef::from_raw(p), level, next) {
                    return None;
                }
                let ok = exchange_levels(p, level, next);
                if ok {
                    editor.level.set(next);
                }
                editor.clear_selection();
                Some(ok)
            }
            AUTO_DIM => {
                editor.clear_selection();
                Some(
                    automatic_dimensions(
                        PlanRef::from_raw(scene_library().data),
                        PlanEdit::from_raw(p),
                        editor.level.get(),
                        false,
                        PlanRef::empty(),
                    ) >= 0,
                )
            }
            _ if (LAYER_SETS..RECENT_PLAN).contains(&command) => {
                if !activate_layer_set(PlanEdit::from_raw(p), command - LAYER_SETS) {
                    return None;
                }
                editor.clear_selection();
                let switched = PlanViewSwitch::capture(PlanRef::from_raw(p));
                changed(true);
                switched.finish();
                None
            }
            _ if (WALL_TYPES..LAYER_SETS).contains(&command) => Some(assign_wall_type(
                PlanRef::from_raw(scene_library().data),
                PlanEdit::from_raw(p),
                command - WALL_TYPES,
                (0..selection_count()).map(|i| selected_at(i)),
            )),
            _ if (ROOM_TYPES..WALL_TYPES).contains(&command) => {
                choose_room_type(&editor, command - ROOM_TYPES)
            }
            _ if (UNITS_MENU..UNITS_MENU + 5).contains(&command) => {
                PlanEdit::from_raw(p)
                    .field(c"settings")
                    .field(c"unitDisplay")
                    .set_text(c"units", unit_name(command - UNITS_MENU));
                Some(true)
            }
            37..=40 => arrow_key(&editor, command),
            _ => None,
        }
    }
}

/// # Safety
/// Run on the editor thread with nothing borrowed from the drawing. A
/// command edits the drawing and its edit is then published, which
/// refreshes the interface.
#[no_mangle]
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
pub unsafe extern "C" fn edit_command(command: i32) {
    if !on_editor_thread() {
        return;
    }
    // SAFETY: the command runs with nothing borrowed, and its edit is
    // published only after it has finished.
    unsafe {
        if let Some(ok) = run_edit_command(command) {
            changed(ok);
        }
    }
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
            if name == b"annotations" && s.options.ends {
                if o.has(c"tip") {
                    snap_to(s, o.point(c"tip"), 0, false, SNAP_END);
                }
                for p in crate::annotations::leader_points(o.field(c"leaders")) {
                    snap_to(s, p, 0, false, SNAP_END);
                }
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
            } else if o.has(c"at") && (name != b"annotations" || s.options.ends) {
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

/// Give a new item its points: the two ends of a drag, the four corners
/// of the box they span, or three points of an arc that bows between
/// them. A circle keeps only its center.
fn append_points(mut item: PlanEdit<'_>, a: V, b: V, rect: bool, arc: bool) {
    let mut points = Vec::with_capacity(4);
    points.push(a);
    if rect {
        points.push(v(b.x, a.y));
    } else if arc {
        points.push(add(mul(add(a, b), 0.5), mul(perp(sub(b, a)), 0.25)));
    }
    if !item.view().is(c"kind", c"circle") {
        points.push(b);
    }
    if rect {
        points.push(v(a.x, b.y));
    }
    item.replace(c"pts", owned_ring(points));
    if rect {
        item.set_flag(c"closed", true);
    }
}

/// # Safety
/// The editor thread takes ownership of the detached options root or
/// null. The callback can borrow the point list only until it returns.
#[no_mangle]
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
pub unsafe extern "C" fn start_sketch(
    base: i32,
    cmd: i32,
    closed: bool,
    done: Option<SketchDone>,
    options: *mut Json,
) {
    // SAFETY: the caller hands over the detached root, or null.
    let options = unsafe { json::Owned::take_root(options) };
    if !editor_available() {
        // No other thread has a sketch to start. The options are released.
        return;
    }
    // SAFETY: the editor thread owns the sketch that this starts.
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
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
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
    // SAFETY: the run and site tools take the key by value and edit only
    // their own sketches.
    if unsafe { run_key(key) || site_key(key) } {
        return true;
    }
    match key {
        8 => {
            // SAFETY: the editor owns the detached sketch, which is not
            // null, and nothing else reads it during the edit.
            let points = unsafe { PlanEdit::from_raw(editor.sketch.get()) };
            if let Some(p) = previous_corner(points) {
                editor.start.set(p);
            } else {
                // SAFETY: the editor owns the gesture and nothing is borrowed.
                unsafe { cancel_drag() };
            }
            // SAFETY: refreshes with nothing borrowed.
            unsafe { redraw() };
        }
        // SAFETY: the editor owns the gesture and nothing is borrowed.
        27 => unsafe { cancel_drag() },
        13 => {
            let closed = editor.sketch_closed.get();
            // SAFETY: as for removing a corner.
            let pts = unsafe { PlanEdit::from_raw(editor.sketch.get()) };
            if pts.view().count() < sketch_minimum(closed) {
                return true;
            }
            if closed && !normalize_ring(pts) {
                // SAFETY: the message is static text and the edit of the
                // sketch has ended.
                unsafe {
                    notice(wide_ptr!("Use a closed shape with no crossing edges. Press Backspace to remove a corner."))
                };
                return true;
            }
            // A nested command may immediately start another sketch. The
            // active slot is empty before lending the old points to finish.
            // SAFETY: the editor owned the root it just gave up.
            let Some(mut completed) = (unsafe { json::Owned::take_root(editor.sketch.take()) })
            else {
                return true;
            };
            editor.clear_typed();
            // SAFETY: the callback was registered with this sketch and
            // borrows the points only until it returns.
            unsafe { finish(completed.as_mut_ptr()) };
            std::mem::drop(completed);
            // SAFETY: refreshes with nothing borrowed.
            unsafe { redraw() };
        }
        _ => return false,
    }
    true
}

/// # Safety
/// The editor owns the active sketch and its optional finish callback.
#[no_mangle]
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
pub unsafe extern "C" fn sketch_point(p: V) {
    if !editor_available() || app().sketch_done.get().is_none() {
        return;
    }
    let editor = app();
    if (COLD..=DUCT).contains(&editor.tool.get()) {
        // SAFETY: the run tool takes the point by value and edits only
        // its own sketch.
        unsafe { run_point(p, keydown(VK_SHIFT), keydown(VK_CONTROL)) };
        return;
    }
    // SAFETY: the editor owns the detached sketch, or it is null. The
    // view is last read before the sketch is edited or finished.
    let points = unsafe { PlanRef::from_raw(editor.sketch.get()) };
    match next_corner(points, p, editor.sketch_closed.get(), tool_zoom()) {
        SketchStep::Finish => {
            // SAFETY: the decision is made and the view is no longer read.
            unsafe { sketch_key(13) };
        }
        SketchStep::Ignore => {}
        SketchStep::Add => {
            if points.is_null() {
                editor.sketch.set(owned_ring([p]).into_raw());
            } else {
                // SAFETY: the sketch is not null, and its view is no
                // longer read.
                let mut sketch = unsafe { PlanEdit::from_raw(editor.sketch.get()) };
                if !sketch.append_owned(owned_point(p)) {
                    return;
                }
            }
            editor.start.set(p);
            // SAFETY: refreshes with nothing borrowed.
            unsafe { redraw() };
        }
    }
}

/// End a drag of a sketching tool: one more corner, a whole box, or a
/// two point line.
///
/// # Safety
/// Run on the editor thread while a sketch callback is registered. Each
/// step can finish the sketch and start another command, so the press is
/// checked again before the next step.
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
unsafe fn finish_sketch_line(a: V, b: V) {
    let editor = app();
    let closed = editor.sketch_closed.get();
    let dragged = dist(a, b) * tool_zoom() >= 4.;
    // SAFETY: each step takes its point by value and borrows the sketch
    // only while it runs.
    unsafe {
        if !editor.sketch.get().is_null() {
            sketch_point(b);
        } else if closed && (b.x - a.x).abs() > 0.01 && (b.y - a.y).abs() > 0.01 && dragged {
            editor.sketch.set(owned_ring(box_corners(a, b)).into_raw());
            sketch_key(13);
        } else {
            let mut press = PointerDispatch::current();
            sketch_point(a);
            press.sketch = editor.sketch.get();
            if !closed && dragged && press == PointerDispatch::current() {
                sketch_point(b);
                if press == PointerDispatch::current() {
                    sketch_key(13);
                }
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

/// What releasing a drag of the select tool does. The rules are tried in
/// the order listed here and the first that applies wins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SelectDrag {
    /// Too short to count, or a grip that does not apply to the selection.
    Idle,
    /// The selection was retired before the release.
    Stale,
    /// Nothing is selected, so the drag selects what it spans.
    Region,
    /// Move a sun arrow. The shadow it casts only repaints.
    Sun {
        own: bool,
    },
    Camera,
    Note,
    Cad,
    /// Turn the whole selection about its middle.
    RotateAll,
    RotateWall,
    /// Reshape the one selected item by the grip that was dragged.
    Shape,
    Copy,
    Wall,
    Opening,
    Run,
    Device,
    /// Move the selection: a cabinet that must fit, a dimension grip, or
    /// any other item.
    Body,
}

/// Decide what a release of the select tool does. Only the borrowed
/// views and copied editor values are read.
fn select_drag(editor: &App, scene: &Scene<'_>, copying: bool, a: V, b: V) -> SelectDrag {
    // Written this way so that a distance that is not a number is idle.
    if !(dist(a, b) * tool_zoom() >= 2.0) {
        return SelectDrag::Idle;
    }
    let selected = editor.sel.get();
    if selected.is_null() {
        return SelectDrag::Region;
    }
    let row = scene.row(selected);
    if row.is_null() {
        return SelectDrag::Stale;
    }
    let drawing = scene.drawing;
    let handle = editor.handle.get();
    let single = editor.selection_len() == 1;
    let alone = single && !copying;
    let sun = source_angle(drawing, selected);
    let listed = |group: &CStr| drawing.field(group).find_id(row.id()).same_node(row);
    if alone && !sun.is_null() {
        SelectDrag::Sun {
            own: sun.as_ptr() == selected.cast_const(),
        }
    } else if alone && row.has(c"position") && row.has(c"target") {
        SelectDrag::Camera
    } else if alone && movable_annotation(drawing, selected).is_some() {
        SelectDrag::Note
    } else if alone && selected_cad(drawing, editor.level.get(), row) {
        SelectDrag::Cad
    } else if handle > GRIP_MOVE && handle < GRIP_END {
        if handle == GRIP_ROTATE && !single {
            SelectDrag::RotateAll
        } else if handle == GRIP_ROTATE && row.has(c"thickness") && row.has(c"a") {
            SelectDrag::RotateWall
        } else if single {
            SelectDrag::Shape
        } else {
            SelectDrag::Idle
        }
    } else if copying && editor.copy_mode.get() != 0 {
        SelectDrag::Copy
    } else if single && row.has(c"a") && row.has(c"thickness") && listed(c"walls") {
        SelectDrag::Wall
    } else if single && row.has(c"wallId") && listed(c"openings") {
        SelectDrag::Opening
    } else if single && handle >= 100 && !run_definition(scene.library, row).is_null() {
        SelectDrag::Run
    } else if single
        && catalog_definition(scene.library, row)
            .field(c"electrical")
            .is(c"mount", c"wall")
        && !editor.drag_ctrl.get()
    {
        SelectDrag::Device
    } else {
        SelectDrag::Body
    }
}

/// How a finished gesture is reported once its edit is complete and no
/// view of the drawing is left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Finish {
    Nothing,
    Redraw,
    /// Publish the edit, or discard it when it failed.
    Changed(bool),
}

impl Finish {
    fn when(done: bool) -> Self {
        if done {
            Self::Changed(true)
        } else {
            Self::Nothing
        }
    }
}

/// Apply a drag to the selected CAD shape.
fn drag_cad_shape(
    mut drawing: PlanEdit<'_>,
    library: PlanRef<'_>,
    prefs: PlanRef<'_>,
    selected: *mut Json,
    drag: ShapeDrag,
) -> bool {
    let Some(index) = drawing.view().field(c"cadShapes").child_index(selected) else {
        return false;
    };
    let edit = CadDrag::new(
        library,
        drawing.view(),
        prefs,
        drawing.view().field(c"cadShapes").at(index),
        drag,
    );
    edit.apply(drawing.field(c"cadShapes").at(index))
}

/// Move a sun arrow, or change its length by its far grip.
fn drag_sun(mut drawing: PlanEdit<'_>, selected: *mut Json, a: V, b: V, handle: i32) -> bool {
    let (mut angles, settings) = drawing.field_with(c"sunAngles", c"settings");
    let Some(index) = angles.view().child_index(selected) else {
        return false;
    };
    move_sun(settings, angles.at(index), a, b, handle);
    true
}

/// Turn the selected wall about its middle by its rotate grip.
fn rotate_wall(
    drawing: PlanEdit<'_>,
    library: PlanRef<'_>,
    snap: RotationSnap,
    selected: *mut Json,
    a: V,
    b: V,
) -> bool {
    let wall = drawing.view().field(c"walls").resolve_child(selected);
    let rotation = wall_rotation(wall, a, b, snap);
    rotation.angle.abs() > 1e-8
        && WallMotion::Transform(rotation).apply(drawing, library, WallGroup::One(selected))
}

/// Move the selected wall, or stretch it by one of its end grips.
fn drag_wall(
    drawing: PlanEdit<'_>,
    library: PlanRef<'_>,
    selected: *mut Json,
    handle: i32,
    a: V,
    b: V,
) -> bool {
    let wall = drawing.view().field(c"walls").resolve_child(selected);
    wall_drag_motion(wall, handle, a, b).apply(drawing, library, WallGroup::One(selected))
}

/// Slide the selected door or window to the wall under the pointer.
fn drag_opening(mut drawing: PlanEdit<'_>, level: i32, selected: *mut Json, dest: V) -> bool {
    let view = drawing.view();
    let openings = view.field(c"openings");
    let Some(index) = openings.child_index(selected) else {
        return false;
    };
    let floor = view.field(c"levels").at(level);
    let Some(place) = dragged_opening(view, openings.at(index), floor.id(), dest, false) else {
        return false;
    };
    place.apply(drawing.field(c"openings").at(index));
    true
}

/// # Safety
/// Run on the editor thread with nothing borrowed from the drawing. Each
/// kind of drag finishes its edit before the result is published, so no
/// view is alive when the interface refreshes.
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
unsafe fn finish_selection_drag(a: V, b: V) {
    let editor = app();
    // SAFETY: every selected address is looked up in its live owner.
    if editor.selection_len() > 0 && unsafe { HeldSelection::read() }.is_none() {
        editor.clear_selection();
        editor.drag_copy.set(false);
        return;
    }
    let copying = editor.drag_copy.get();
    editor.drag_copy.set(false);
    // SAFETY: the roots are live and the decision only reads them.
    let step = unsafe { read_scene(&editor, |scene| select_drag(&editor, &scene, copying, a, b)) };
    let selected = editor.sel.get();
    let handle = editor.handle.get();
    let delta = sub(b, a);
    let (ctrl, shift) = (editor.drag_ctrl.get(), editor.drag_shift.get());
    let done = match step {
        SelectDrag::Idle => Finish::Nothing,
        SelectDrag::Stale => {
            editor.clear_selection();
            Finish::Nothing
        }
        SelectDrag::Region => {
            // SAFETY: the marquee reads the live drawing and replaces the
            // selection with nothing borrowed here.
            unsafe { select_region(a, b) };
            Finish::Nothing
        }
        SelectDrag::Sun { own: false } => Finish::Redraw,
        SelectDrag::Sun { own: true } => {
            // SAFETY: the drawing is edited exclusively, with nothing
            // borrowed from it here.
            unsafe { edit_scene(&editor, |plan, _, _| drag_sun(plan, selected, a, b, handle)) };
            Finish::Changed(true)
        }
        SelectDrag::Camera => {
            // SAFETY: the move is computed from a view of the live camera
            // that ends before the camera is edited.
            let moved = unsafe {
                let change = read_scene(&editor, |scene| {
                    CameraMove::between(scene.row(selected), handle, a, b, shift)
                });
                change.map(|change| change.commit(selected)).is_some()
            };
            if moved {
                Finish::Changed(true)
            } else {
                Finish::Redraw
            }
        }
        // SAFETY: in each of these the drawing is edited exclusively,
        // with nothing borrowed from it here, and the selected row is
        // found in it again by address.
        SelectDrag::Note => Finish::when(unsafe {
            edit_scene(&editor, |plan, _, _| {
                drag_annotation(plan, selected, handle, a, b, shift)
            })
        }),
        SelectDrag::Cad => {
            let drag = ShapeDrag {
                start: a,
                ..ShapeDrag::active(b)
            };
            // SAFETY: as for a note.
            Finish::when(unsafe {
                edit_scene(&editor, |plan, library, prefs| {
                    drag_cad_shape(plan, library, prefs, selected, drag)
                })
            })
        }
        SelectDrag::RotateAll => {
            // SAFETY: measuring reads the selection through its live
            // owners, and the turn edits the drawing with nothing borrowed.
            unsafe {
                let bounds = selection_bounds();
                let pivot = mul(add(bounds.lo, bounds.hi), 0.5);
                let angle = grip_angle(pivot, a, b, ctrl, shift);
                if bounds.valid && fabs(angle) > 1e-8 {
                    Finish::Changed(transform_selection(v(0.0, 0.0), angle, pivot, false))
                } else {
                    Finish::Nothing
                }
            }
        }
        // SAFETY: as for a note.
        SelectDrag::RotateWall => Finish::when(unsafe {
            edit_scene(&editor, |plan, library, prefs| {
                let snap = RotationSnap::new(prefs, ctrl, shift);
                rotate_wall(plan, library, snap, selected, a, b)
            })
        }),
        // SAFETY: the shape is found by address in the live drawing and
        // edited with nothing borrowed here.
        SelectDrag::Shape => Finish::when(unsafe { drag_selected_shape(b) }),
        SelectDrag::Copy => {
            let mode = editor.copy_mode.get();
            // SAFETY: the copy edits the drawing with nothing borrowed.
            let placed = unsafe { apply_transform(delta, 0.0, 1) };
            if placed && mode == MULTIPLE_COPY {
                editor.copy_mode.set(mode);
            }
            // SAFETY: the catalog is live. The label is copied out of it.
            let label = unsafe {
                read_scene(&editor, |scene| {
                    fixed_text(action_label(scene.library, mode))
                })
            };
            editor.action.set(label);
            Finish::Changed(placed)
        }
        // SAFETY: as for a note.
        SelectDrag::Wall => Finish::when(unsafe {
            edit_scene(&editor, |plan, library, _| {
                drag_wall(plan, library, selected, handle, a, b)
            })
        }),
        // SAFETY: as for a note.
        SelectDrag::Opening => Finish::when(unsafe {
            edit_scene(&editor, |plan, _, _| {
                drag_opening(plan, editor.level.get(), selected, b)
            })
        }),
        // SAFETY: the run is a live row. Its new route is computed before
        // the row is edited.
        SelectDrag::Run => Finish::when(unsafe { edit_run_handle(selected, handle, a, b, ctrl) }),
        SelectDrag::Device => {
            // SAFETY: the mount is computed from views that end before
            // the device, found again by address, is edited.
            Finish::when(unsafe {
                let mount = read_scene(&editor, |scene| device_move(scene.row(selected), b));
                mount
                    .and_then(|mount| edit_selected(&editor, |row| mount.apply(row)))
                    .is_some()
            })
        }
        // SAFETY: the selection was found live above and nothing is
        // borrowed while it moves.
        SelectDrag::Body => unsafe { move_selected(selected, handle, delta, b) },
    };
    // SAFETY: the edit is complete and no view of the drawing is alive.
    unsafe {
        match done {
            Finish::Nothing => {}
            Finish::Redraw => redraw(),
            Finish::Changed(ok) => changed(ok),
        }
    }
}

/// Move the selection by a drag of its body: a cabinet that has to fit
/// its run, one grip of a dimension, or any other item.
///
/// # Safety
/// Run on the editor thread with a live selection and nothing borrowed
/// from the drawing.
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
unsafe fn move_selected(selected: *mut Json, handle: i32, delta: V, dest: V) -> Finish {
    let editor = app();
    // SAFETY: the lookup reads the drawing, the catalog and the
    // preferences. Only an index and a position leave it.
    let kitchen = unsafe {
        selected_kitchen_move(
            SurfaceLookup::active(plan()),
            PlanRef::from_raw(editor.prefs.get()),
            delta,
        )
    };
    if let Some((index, moved)) = kitchen {
        if moved.fits {
            // SAFETY: the lookup matched this slot of the live drawing and
            // nothing has run since.
            unsafe { PlanEdit::from_raw(plan()) }
                .field(c"objects")
                .at(index)
                .set_xy(moved.position);
            return Finish::Changed(true);
        }
        // SAFETY: the message is static text and nothing is borrowed.
        unsafe {
            notice(wide_ptr!(
                "There is not enough room here. Hold Ctrl to move freely."
            ));
        }
        return Finish::Nothing;
    }
    let single = editor.selection_len() == 1;
    // SAFETY: the group is found by comparing the address with live rows.
    if single
        && (DIM_GRIP..=DIM_ADD_GRIP).contains(&handle)
        && unsafe { picked_group(selected) } == c"dimensions"
    {
        // SAFETY: the dimension is found by address and edited in place.
        return if unsafe { move_dimension(selected, handle, delta, dest) } {
            Finish::Changed(true)
        } else {
            Finish::Redraw
        };
    }
    // SAFETY: both moves resolve the selection through its live owners
    // and edit the drawing with nothing borrowed here.
    Finish::Changed(unsafe {
        if editor.selection_len() > 1 {
            move_selection(delta, false)
        } else {
            let grip = if handle == GRIP_MOVE { 0 } else { handle };
            translate(selected, delta, grip, dest)
        }
    })
}

/// Whether a drag is too small for a drawing tool to use.
fn drag_too_small(tool: i32, a: V, b: V) -> bool {
    if tool != STAIR && dist(a, b) < 1.0 {
        return true;
    }
    matches!(tool, ROOM | PATIO | DECK | RECT_TOOL | SITE_BOUNDARY)
        && (fabs(a.x - b.x) < 1.0 || fabs(a.y - b.y) < 1.0)
}

/// The four corners of the box a drag spans, in drawing order.
fn box_corners(a: V, b: V) -> [V; 4] {
    [a, v(b.x, a.y), b, v(a.x, b.y)]
}

/// The key of the floor that new items are filed under.
fn floor_key(drawing: PlanRef<'_>, level: i32) -> CString {
    drawing.field(c"levels").at(level).id().to_owned()
}

/// Outline the site with the box a drag spans.
fn draw_site_boundary(mut drawing: PlanEdit<'_>, site: PlanRef<'_>, a: V, b: V) {
    prepare_terrain(&mut drawing, site);
    drawing
        .field(c"terrain")
        .replace(c"perimeter", owned_ring(box_corners(a, b)));
}

/// Add an elevation line along a drag, or a hill or valley centered on
/// its start and reaching to its end.
fn draw_site_feature(
    mut drawing: PlanEdit<'_>,
    site: PlanRef<'_>,
    tool: i32,
    value: f64,
    a: V,
    b: V,
) {
    prepare_terrain(&mut drawing, site);
    let mut terrain = drawing.field(c"terrain");
    if tool == SITE_LINE {
        let mut line = terrain.append_entity(c"lines", None);
        line.set_number(c"z", value);
        append_points(line, a, b, false, false);
    } else {
        let mut feature = terrain.append_entity(c"modifiers", None);
        feature.set_text(
            c"kind",
            if tool == SITE_HILL {
                c"hill"
            } else {
                c"valley"
            },
        );
        feature.set_number(c"height", value);
        feature.set_point(c"c", a);
        feature.set_number(c"r", dist(a, b));
    }
}

/// Add a patio, a deck, a driveway or a sidewalk. The first two fill the
/// box a drag spans and the others follow the drag.
fn draw_surface(mut drawing: PlanEdit<'_>, level: i32, tool: i32, a: V, b: V) {
    let area = tool == PATIO || tool == DECK;
    let floor = floor_key(drawing.view(), level);
    let mut item = if tool == DECK {
        drawing.append_entity(c"decks", Some(&floor))
    } else {
        drawing.append_entity(c"paved", None)
    };
    item.set_text(
        c"kind",
        match tool {
            PATIO => c"patio",
            DECK => c"deck",
            DRIVE => c"driveway",
            _ => c"sidewalk",
        },
    );
    if tool != DECK {
        item.set_text(c"shape", if area { c"area" } else { c"line" });
        item.set_number(c"width", if tool == DRIVE { 144.0 } else { 48.0 });
        item.set_number(c"thickness", 4.0);
        item.set_text(c"material", c"concrete");
    }
    append_points(item, a, b, area, false);
}

/// Add an arrow from the start of a drag to its end.
fn draw_arrow(mut drawing: PlanEdit<'_>, level: i32, a: V, b: V) {
    let floor = floor_key(drawing.view(), level);
    let mut arrow = drawing.append_entity(c"annotations", Some(&floor));
    arrow.set_text(c"kind", c"arrow");
    arrow.set_text(c"head", c"arrow");
    append_points(arrow, a, b, false, false);
}

/// Add a beam of the current preset along a drag.
fn draw_beam(mut drawing: PlanEdit<'_>, level: i32, preset: BeamPreset, a: V, b: V) {
    let floor = floor_key(drawing.view(), level);
    apply_beam_preset(drawing.append_entity(c"beams", Some(&floor)), preset, a, b);
}

/// Add a stair from its prepared draft.
fn draw_stair(mut drawing: PlanEdit<'_>, level: i32, draft: json::Owned) {
    let floor = floor_key(drawing.view(), level);
    drawing.append_entity(c"stairs", Some(&floor)).merge(draft);
}

/// The plumbing or duct run each run tool draws.
fn run_kind(tool: i32) -> &'static CStr {
    [c"cold", c"hot", c"drain", c"supply-duct"][(tool - COLD) as usize]
}

/// Ask for the height of a new terrain feature. Nothing of the drawing
/// is shown or borrowed, so the answer is a plain number.
///
/// # Safety
/// Run on the editor thread with nothing borrowed from the drawing. The
/// dialog runs a message loop.
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
unsafe fn ask_site_value(tool: i32) -> Option<f64> {
    let line = tool == SITE_LINE;
    let (title, label): (&[u16], &[u16]) = match tool {
        SITE_LINE => (wide_str!("Elevation Line"), wide_str!("Elevation")),
        SITE_HILL => (wide_str!("Hill"), wide_str!("Height")),
        _ => (wide_str!("Valley"), wide_str!("Depth")),
    };
    let mut draft = json::Owned::empty_object();
    draft
        .edit()
        .set_number(c"value", if line { 0.0 } else { 48.0 });
    let mut form = PropertyForm::new(title);
    form.add(
        PropertyTarget::Item,
        draft.view(),
        c"value",
        label,
        if line { DISTANCE } else { POSITIVE },
    );
    // SAFETY: the draft is private to this call, so no dialog callback
    // can reach it.
    unsafe { form.edit_private(draft.edit()) }.then(|| draft.view().num(c"value"))
}

/// # Safety
/// Run on the editor thread with nothing borrowed from the drawing. Each
/// tool makes one exclusive edit of the drawing, which is then published.
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
unsafe fn finish_drawing(tool: i32, a: V, b: V) {
    let editor = app();
    if drag_too_small(tool, a, b) {
        return;
    }
    let level = editor.level.get();
    let ok = if (EXTERIOR..=ROOM).contains(&tool) {
        // SAFETY: each wall is placed by its own exclusive edit of the
        // drawing. Only the null test of the result is used.
        unsafe {
            if tool == ROOM {
                let corners = box_corners(a, b);
                let mut all = true;
                for i in 0..4 {
                    if draw_wall(corners[i], corners[(i + 1) % 4], EXTERIOR, 0).is_null() {
                        all = false;
                    }
                }
                all
            } else {
                !draw_wall(a, b, tool, editor.variant.get()).is_null()
            }
        }
    } else if tool == SITE_BOUNDARY {
        // SAFETY: the drawing is edited exclusively. The site defaults
        // belong to the catalog, a root apart from it.
        unsafe {
            edit_scene(&editor, |plan, library, _| {
                draw_site_boundary(plan, library.field(c"site"), a, b)
            });
        }
        true
    } else if matches!(tool, SITE_LINE | SITE_HILL | SITE_VALLEY) {
        let document = DrawingMark::capture().map(|mark| (mark.root, mark.instance));
        // SAFETY: nothing is borrowed while the dialog runs.
        let Some(value) = (unsafe { ask_site_value(tool) }) else {
            return;
        };
        // The dialog ran a message loop. Never add the answer to a
        // drawing that was opened while it was showing.
        if DrawingMark::capture().map(|mark| (mark.root, mark.instance)) != document {
            return;
        }
        // SAFETY: as for the site boundary.
        unsafe {
            edit_scene(&editor, |plan, library, _| {
                draw_site_feature(plan, library.field(c"site"), tool, value, a, b)
            });
        }
        true
    } else if tool == DIMENSION {
        // SAFETY: the rows are computed from the live drawing and owned.
        // One exclusive edit then inserts them.
        unsafe {
            let rows = dimension_rows(DIMENSION, a, b);
            let drawing = PlanEdit::from_raw(plan());
            let floor = floor_key(drawing.view(), level);
            insert_dimensions(drawing, &floor, rows);
        }
        true
    } else if tool == STAIR {
        let freehand = editor.drag_ctrl.get() || keydown(VK_CONTROL);
        // SAFETY: the draft is computed from the live drawing and owned.
        // One exclusive edit then adds it.
        unsafe {
            let Some(draft) = editor_stair_draft(a, b, freehand, editor.press_alt.get()) else {
                return;
            };
            draw_stair(PlanEdit::from_raw(plan()), level, draft);
        }
        true
    } else if tool == BEAM {
        if dist(a, b) < 6.0 {
            return;
        }
        // SAFETY: the drawing is edited exclusively.
        draw_beam(
            unsafe { PlanEdit::from_raw(plan()) },
            level,
            editor.beam_preset.get(),
            a,
            b,
        );
        true
    } else if (COLD..=DUCT).contains(&tool) {
        let mut points = owned_ring([a, b]);
        // SAFETY: the floor key is copied out before the drawing is
        // edited. The run reads the key, the kind and the points while it
        // is prepared and keeps none of them.
        unsafe {
            let floor = floor_key(PlanRef::from_raw(plan()), level);
            new_run(
                plan(),
                floor.as_ptr().cast_mut(),
                run_kind(tool).as_ptr().cast_mut(),
                points.as_mut_ptr(),
                false,
            );
        }
        true
    } else if (PATIO..=DECK).contains(&tool) {
        // SAFETY: the drawing is edited exclusively.
        draw_surface(unsafe { PlanEdit::from_raw(plan()) }, level, tool, a, b);
        true
    } else if tool == ARROW {
        // SAFETY: the drawing is edited exclusively.
        draw_arrow(unsafe { PlanEdit::from_raw(plan()) }, level, a, b);
        true
    } else {
        return;
    };
    editor.clear_selection();
    // SAFETY: the edit is complete and no view of the drawing is alive.
    unsafe { changed(ok) };
}

/// End a drag from `a` to `b` with the current tool.
///
/// # Safety
/// Run on the editor thread with nothing borrowed from the drawing.
/// Finishing a gesture edits the drawing and publishes the edit, which
/// refreshes the interface.
#[no_mangle]
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
pub unsafe extern "C" fn finish_line(a: V, b: V) {
    if !editor_available() {
        return;
    }
    let editor = app();
    if editor.sketch_done.get().is_some() {
        // SAFETY: the sketch belongs to this editor and nothing is borrowed.
        unsafe { finish_sketch_line(a, b) };
        return;
    }
    let tool = editor.tool.get();
    // SAFETY: a command tool takes both points by value and reports
    // whether it used them. The editor is read again after each.
    unsafe {
        if editor.variant.get() != 0 && extra_draw(a, b) {
            return;
        }
        if editor.variant.get() == 0 && (LINE_TOOL..=ARC_TOOL).contains(&tool) && cad_draw(a, b) {
            return;
        }
    }
    // SAFETY: nothing is borrowed from the drawing at this point.
    unsafe {
        if tool == SELECT_TOOL {
            finish_selection_drag(a, b);
        } else {
            finish_drawing(tool, a, b);
        }
    }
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
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
unsafe fn place_elevation(mark: DrawingMark, pos: V) {
    let view = ViewMark::capture();
    // SAFETY: only the value, position and validation data leave this read.
    let pick = ElevationEdit::capture(unsafe { PlanRef::from_raw(plan()) }, pos, tool_zoom());
    // SAFETY: the default is sampled from the live terrain and is a number.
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
        // SAFETY: the edit has ended and nothing is borrowed.
        unsafe {
            site_last_elevation(z);
            changed(true);
        }
    }
}

/// A new text note with its default wording, before the user edits it.
fn text_draft(level: &CStr, pos: V) -> json::Owned {
    let mut text = json::Owned::empty_object();
    let mut row = text.edit();
    row.set_text(c"id", &entity_name(b'a'));
    row.set_text(c"levelId", level);
    row.set_point(c"at", pos);
    row.set_text(c"kind", c"text");
    row.set_text(c"text", c"Text");
    row.set_number(c"size", 8.);
    text
}

/// Add a finished note to the drawing. Returns its place in the list.
fn add_annotation(mut drawing: PlanEdit<'_>, note: json::Owned) -> Option<i32> {
    drawing.default_array(c"annotations");
    let mut rows = drawing.field(c"annotations");
    let index = rows.view().count();
    rows.append_owned(note).then_some(index)
}

/// Cut the wall under a point in two. `None` means that no unlocked wall
/// is within reach, so there is no edit to publish.
fn break_wall(mut drawing: PlanEdit<'_>, library: PlanRef<'_>, pos: V, reach: f64) -> Option<bool> {
    let index = editor_wall_slot(drawing.view(), pos, reach)?;
    let wall = drawing.view().field(c"walls").at(index);
    if group_locked(library, drawing.view(), c"walls", wall) {
        return None;
    }
    Some(cut_wall(&mut drawing, index, pos))
}

/// Ask for the wording of a new text note and add it to the drawing.
/// Returns the new row, or null when nothing was added.
///
/// # Safety
/// As for place_at. The dialog edits only its private draft, and the
/// destination is found again once it has closed.
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
unsafe fn place_text(mark: DrawingMark, pos: V) -> *mut Json {
    let editor = app();
    let view = ViewMark::capture();
    // SAFETY: the drawing is live and the floor key is copied out of it.
    let level = floor_key(unsafe { PlanRef::from_raw(plan()) }, mark.level);
    let mut text = text_draft(&level, pos);
    let mut form = PropertyForm::new(wide_str!("Text Specification"));
    form.add(
        PropertyTarget::Item,
        text.view(),
        c"text",
        wide_str!("Text"),
        LABEL,
    );
    form.add(
        PropertyTarget::Item,
        text.view(),
        c"size",
        wide_str!("Text size"),
        POSITIVE,
    );
    // Only the detached draft can be edited or discarded by this
    // dialog. Reacquire the destination after every nested callback.
    // SAFETY: the draft is private to this call, and the drawing that is
    // open afterwards is live and only read for its floor key.
    if !unsafe { form.edit_private(text.edit()) }
        || !view.current()
        || !mark.current()
        || editor.tool.get() != TEXT_TOOL
        || floor_key(unsafe { PlanRef::from_raw(plan()) }, mark.level) != level
    {
        return null_mut();
    }
    // SAFETY: the same drawing is still open and is edited exclusively.
    // The address of the new row leaves only as an identity.
    unsafe {
        edit_scene(&editor, |mut plan, _, _| {
            match add_annotation(plan.reborrow(), text) {
                Some(index) => plan.field(c"annotations").at(index).as_mut_ptr(),
                None => null_mut(),
            }
        })
    }
}

/// # Safety
/// The editor owns the active document, its caches and window. No
/// outstanding drawing borrows may span this command or its dialogs.
#[no_mangle]
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
pub unsafe extern "C" fn place_at(pos: V) {
    let Some(mark) = DrawingMark::capture() else {
        return;
    };
    let editor = app();
    if opening_tool() {
        // SAFETY: the placement is computed from the live drawing and
        // owned. Placing it edits the drawing with nothing borrowed here,
        // and the message is static text.
        unsafe {
            let placement = OpeningTool::active().plan_placement(pos, None);
            if !PendingOpening::place(placement) {
                notice(wide_ptr!(
                    "Choose a clear section of an unlocked wall long enough for this opening."
                ));
            }
        }
        return;
    }
    // SAFETY: each tool takes the point by value and runs with nothing
    // borrowed from the drawing. A tool that opens a dialog checks the
    // document again before it writes, and a row that comes back is a
    // live row of this drawing.
    let item = unsafe {
        match editor.tool.get() {
            SITE_POINT => {
                place_elevation(mark, pos);
                return;
            }
            BREAK_TOOL => {
                // Hit testing and the cut are synchronous. No catalog or
                // drawing borrow survives into the change notification.
                let reach = fmax(14. / fmax(0.05, tool_zoom()), 8.);
                let cut = edit_scene(&editor, |plan, library, _| {
                    break_wall(plan, library, pos, reach)
                });
                if let Some(ok) = cut {
                    changed(ok);
                }
                return;
            }
            PLACE if !editor.item.get().is_null() => {
                if electrical_place(pos)
                    || !mark.current()
                    || editor.tool.get() != PLACE
                    || editor.item.get().is_null()
                {
                    return;
                }
                let row = place_item(pos);
                if row.is_null() || !mark.current() {
                    return;
                }
                row
            }
            PAINT_TOOL => {
                paint_click(pos);
                return;
            }
            TEXT_TOOL => {
                let row = place_text(mark, pos);
                if row.is_null() {
                    return;
                }
                row
            }
            WIRE => {
                wire_click(pos, keydown(VK_SHIFT));
                return;
            }
            _ => return,
        }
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
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
pub unsafe extern "C" fn cancel_drag() {
    if !editor_available() {
        return;
    }
    let editor = app();
    retire_press();
    clear_porch_drag();
    // SAFETY: the paint preview belongs to this editor.
    unsafe { clear_paint_hover() };
    clear_face_drag();
    if solar_drag(editor.drag_nav.get()) {
        // SAFETY: the preview render belongs to this editor.
        unsafe { cancel_render_preview() };
        editor.drag_nav.set(0);
    }
    // SAFETY: the editor owns its detached tool options, or they are
    // null, and nothing else reads them during this edit.
    cancel_tool_input(
        unsafe { PlanEdit::from_raw(editor.tool_options.get()) },
        editor.variant.get(),
        note_sketch(),
    );
    clear_drag_state(&editor);
    // Detach each owned root before reclaiming it. No tool or gesture
    // pointer is retained across the release notification.
    // SAFETY: the editor owned each root it just gave up.
    unsafe {
        std::mem::drop(json::Owned::take_root(editor.arc_track.take()));
        std::mem::drop(json::Owned::take_root(editor.sketch.take()));
        discard_walk_draft();
    }
    reset_wiring();
    release_editor_capture();
    // SAFETY: refreshes with nothing borrowed.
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

/// Modifier keys that steer a drag, sampled once for a pointer position.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct HeldKeys {
    ctrl: bool,
    shift: bool,
    /// S suspends object snaps.
    suspend: bool,
    alt: bool,
}

impl HeldKeys {
    /// The bits a mouse message carries, or else the live keyboard.
    fn read(keys: u64) -> Self {
        Self {
            ctrl: keys & MK_CONTROL != 0 || keydown(VK_CONTROL),
            shift: keys & MK_SHIFT != 0 || keydown(VK_SHIFT),
            suspend: keydown(KEY_S),
            alt: keydown(VK_MENU),
        }
    }
}

/// One snap query: the point and the flags of snap_position.
#[derive(Clone, Copy)]
struct SnapCall {
    point: V,
    drawing: bool,
    ctrl: bool,
    suspend: bool,
    shift: bool,
}

/// How the end of a drag follows one pointer position.
#[derive(Clone, Copy)]
enum DragEnd {
    /// A point that needs no query. The snap marker is hidden.
    At(V),
    /// The result of a query. Angles are measured from `anchor` when
    /// there is one, instead of from the start of the drag. A query for
    /// an offset is added to `origin`.
    Snap {
        anchor: Option<V>,
        call: SnapCall,
        origin: Option<V>,
    },
    /// An end of the selected wall, measured from its other end and
    /// then held on the walls it meets.
    WallEnd {
        anchor: V,
        far: bool,
        call: SnapCall,
    },
}

/// What one pointer position does to the gesture in progress.
#[derive(Clone, Copy)]
enum Motion {
    /// The selection was retired by an earlier command.
    Stale,
    /// The note tool follows the pointer itself.
    Note,
    /// The dimension tool reports where its line ends.
    Dimension,
    /// Follow the pointer and leave the recorded modifier keys alone.
    Free,
    /// Record the modifier keys, then place the end of the drag. A gable
    /// line is aligned with the roof edges afterwards.
    Drag { end: DragEnd, gable: bool },
}

// Leader grips are numbered across all leaders, but their angles are local
// to a single segment. The first bend starts at the actual text attachment.
fn leader_anchor(scene: &Scene<'_>, row: PlanRef<'_>, grip: i32, toward: V) -> Option<V> {
    if grip == GRIP_NOTE_TIP && row.has(c"at") {
        return Some(row.point(c"at"));
    }
    if grip >= LEADER_GRIP {
        let mut index = grip - LEADER_GRIP;
        for leader in row.field(c"leaders").children() {
            let pts = leader.field(c"pts");
            if index < pts.count() {
                return Some(if index == 0 {
                    NoteLayout::new(scene.library, scene.drawing, row).leader(toward)
                } else {
                    pts.at(index - 1).xy()
                });
            }
            index -= pts.count();
        }
    }
    let head_first = row.is(c"kind", c"arrow") || !row.text(c"arrowStart").is_empty();
    if (head_first || !row.text(c"arrowEnd").is_empty())
        && (100..DIM_GRIP).contains(&grip)
        && grip % 2 == 0
    {
        let pts = row.field(c"pts");
        let i = (grip - 100) / 2;
        if pts.count() > 1 && i < pts.count() {
            // At a bend prefer the segment on the tail side of the arrow.
            let next = i == 0 || (head_first && i + 1 < pts.count());
            return Some(pts.at(if next { i + 1 } else { i - 1 }).xy());
        }
    }
    None
}

/// Decide how a pointer position moves the current gesture. Only the
/// borrowed views and copied editor values are read, so nothing here can
/// edit the drawing or dispatch a message.
fn plan_motion(
    editor: &App,
    scene: &Scene<'_>,
    draft: PlanRef<'_>,
    raw: V,
    held: HeldKeys,
) -> Motion {
    let (tool, variant, mode) = (
        editor.tool.get(),
        editor.variant.get(),
        editor.edit_mode.get(),
    );
    let handle = editor.handle.get();
    let selecting = tool == SELECT_TOOL;
    let selected = editor.sel.get();
    // Only the select tool reads the selection.
    let row = if selecting {
        scene.row(selected)
    } else {
        PlanRef::empty()
    };
    if selecting && !selected.is_null() && row.is_null() {
        return Motion::Stale;
    }
    let plan_view = editor.view.get() == PLAN_VIEW;
    if plan_view && note_body(variant) && mode == 0 {
        return Motion::Note;
    }
    if plan_view && dim_tool(variant) && mode == 0 {
        return Motion::Dimension;
    }
    if mode == ZOOM_REGION || ((opening_tool() || variant == WALL_REGION) && mode == 0) {
        return Motion::Free;
    }
    let HeldKeys {
        ctrl,
        shift,
        suspend,
        alt,
    } = held;
    let start = editor.start.get();
    let single = editor.selection_len() == 1;
    let query = |point, drawing, suspend, shift| SnapCall {
        point,
        drawing,
        ctrl,
        suspend,
        shift,
    };
    let snapped = |anchor, call| DragEnd::Snap {
        anchor,
        call,
        origin: None,
    };
    let ended = |end| Motion::Drag { end, gable: false };
    let drawing_path = tool == WALK_PATH && mode == 0;
    let path = if drawing_path {
        draft
    } else if selecting && (100..DIM_GRIP).contains(&handle) && single {
        scene.drawing.field(c"walkPaths").resolve_child(selected)
    } else {
        PlanRef::empty()
    };
    if drawing_path || (path.has(c"points") && path.has(c"speed")) {
        let points = path.field(c"points");
        let neighbor = if drawing_path {
            points.at(points.count() - 1)
        } else if handle % 2 != 0 {
            PlanRef::empty()
        } else {
            let index = (handle - 100) / 2;
            points.at(if index != 0 { index - 1 } else { 1 })
        };
        let anchor = (!neighbor.is_null()).then(|| neighbor.xy());
        let constrain = anchor.is_some() && !shift;
        return ended(snapped(
            anchor,
            query(raw, constrain, drawing_path || suspend, false),
        ));
    }
    if (CAM_PLACE..=CAM_WALL).contains(&variant) && mode == 0 {
        let constrain = !shift && editor.drag.get() == 1;
        return ended(snapped(None, query(raw, constrain, true, false)));
    }
    if selecting
        && single
        && row.has(c"position")
        && row.has(c"target")
        && editor.drag.get() != 0
        && editor.marquee.get() == 0
    {
        let end = if handle == 1 || handle == 2 {
            let section = row.field(c"section");
            let anchor = if !section.is_null() {
                section.point(if handle == 1 { c"b" } else { c"a" })
            } else {
                camera_plan_point(row, if handle == 1 { c"target" } else { c"position" })
            };
            snapped(
                Some(anchor),
                query(raw, !shift, !section.is_null() || suspend, false),
            )
        } else if handle == GRIP_ROTATE {
            DragEnd::At(raw)
        } else {
            DragEnd::Snap {
                anchor: None,
                call: query(sub(raw, start), false, true, false),
                origin: Some(start),
            }
        };
        return ended(end);
    }
    let wall = selecting
        && single
        && row.has(c"a")
        && row.has(c"thickness")
        && scene
            .drawing
            .field(c"walls")
            .find_id(row.id())
            .same_node(row);
    let anchor = if selecting && single {
        leader_anchor(scene, row, handle, raw)
    } else {
        None
    };
    let end = if let Some(origin) = anchor {
        snapped(Some(origin), query(raw, true, suspend, shift))
    } else if selecting
        && (handle == GRIP_NOTE_TIP || handle >= LEADER_GRIP || handle == DIM_ADD_GRIP)
    {
        snapped(None, query(raw, false, suspend, shift))
    } else if wall && (handle == 1 || handle == 2) {
        DragEnd::WallEnd {
            anchor: row.point(if handle == 1 { c"b" } else { c"a" }),
            far: handle == 2,
            call: query(raw, true, suspend, shift),
        }
    } else if wall
        && (handle == 0 || handle == GRIP_MOVE)
        && editor.marquee.get() == 0
        && !editor.drag_copy.get()
    {
        let snap = WallSnap::new(scene.drawing, scene.prefs, tool_zoom(), ctrl, shift);
        DragEnd::At(add(start, snap.delta(row, sub(raw, start), alt)))
    } else if selecting
        && handle == GRIP_EDGE
        && row.is(c"kind", c"circle")
        && selected_cad(
            scene.drawing,
            editor.level.get(),
            scene.drawing.field(c"cadShapes").resolve_child(selected),
        )
    {
        snapped(None, query(raw, false, suspend, false))
    } else if selecting && handle == GRIP_SITE_REFERENCE {
        snapped(None, query(raw, false, suspend, false))
    } else if selecting
        && (handle == 0
            || handle >= DIM_LABEL_GRIP
            || (handle >= 100 && !run_definition(scene.library, row).is_null())
            || (GRIP_MOVE..GRIP_END).contains(&handle))
    {
        let on_grid = (handle == GRIP_MOVE || handle == 0)
            && editor.marquee.get() == 0
            && !selected.is_null()
            && (editor.selection_len() > 1 || editor.drag_copy.get())
            && !ctrl
            && scene.prefs.option(c"gridSnaps", true);
        DragEnd::At(if on_grid {
            let grid = grid_step(scene.prefs, plan_units(scene.drawing) >= MM, false);
            let delta = sub(raw, start);
            add(
                start,
                mul(v(round(delta.x / grid), round(delta.y / grid)), grid),
            )
        } else {
            raw
        })
    } else {
        let drawing = !selecting && !(tool == STAIR && editor.stair_kind.get() == 7);
        snapped(None, query(raw, drawing, suspend, shift))
    };
    Motion::Drag {
        end,
        gable: variant == GABLE_LINE,
    }
}

/// # Safety
/// Run on the editor thread while its drawing, catalog, preferences,
/// room graph, temporary selections and walk draft are live. The handler
/// borrows them only to decide, then queries snaps, which edit nothing.
#[no_mangle]
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
pub unsafe extern "C" fn pointer_motion(raw: V, keys: u64) {
    if !editor_available() {
        return;
    }
    let editor = app();
    let held = HeldKeys::read(keys);
    // SAFETY: every root is live on this thread and the decision only
    // reads them. The walk draft is a detached tree the editor owns. The
    // selection is found by address, so a retired one is never read.
    let motion = unsafe {
        read_scene(&editor, |scene| {
            let draft = PlanRef::from_raw(editor.draft_path.get());
            plan_motion(&editor, &scene, draft, raw, held)
        })
    };
    let (end, gable) = match motion {
        Motion::Stale => {
            // A previous command may already have removed the active item.
            editor.clear_selection();
            PointerDispatch::current().discard();
            return;
        }
        Motion::Note => {
            // SAFETY: the note tool reads its own options and keeps nothing.
            unsafe { note_motion(raw, keys) };
            return;
        }
        Motion::Dimension => {
            // SAFETY: the dimension tool reads its own options and the
            // live drawing, and returns a point.
            let end = unsafe { dim_motion(raw, keys) };
            editor.end.set(end);
            return;
        }
        Motion::Free => {
            editor.snap_active.set(false);
            editor.end.set(raw);
            return;
        }
        Motion::Drag { end, gable } => (end, gable),
    };
    editor.drag_ctrl.set(held.ctrl);
    editor.drag_shift.set(held.shift);
    // Angles are measured from the start of the gesture, which a query
    // may borrow for the neighboring point of the item being edited.
    let query = |anchor: Option<V>, call: SnapCall| {
        let keep = editor.start.get();
        if let Some(anchor) = anchor {
            editor.start.set(anchor);
        }
        // SAFETY: the query reads the live roots of this thread, edits
        // none of them and keeps no view after it returns.
        let found = unsafe {
            snap_position(
                call.point,
                call.drawing,
                call.ctrl,
                call.suspend,
                call.shift,
            )
        };
        editor.start.set(keep);
        found
    };
    match end {
        DragEnd::At(point) => {
            editor.snap_active.set(false);
            editor.end.set(point);
        }
        DragEnd::Snap {
            anchor,
            call,
            origin,
        } => {
            let found = query(anchor, call);
            editor
                .end
                .set(origin.map_or(found, |origin| add(origin, found)));
        }
        DragEnd::WallEnd { anchor, far, call } => {
            let target = query(Some(anchor), call);
            // SAFETY: the query edited nothing. The wall is found again
            // by address in the live list and only a point leaves the read.
            let joined = unsafe {
                read_scene(&editor, |scene| {
                    let walls = scene.drawing.field(c"walls");
                    let wall = walls.resolve_child(editor.sel.get());
                    (!wall.is_null())
                        .then(|| wall_target(walls, wall, far, target, held.ctrl, tool_zoom()))
                })
            };
            if let Some(point) = joined {
                editor.end.set(point);
            }
            if editor.snap_active.get() {
                editor.snapped.set(editor.end.get());
            }
        }
    }
    if gable {
        // SAFETY: the room graph belongs to this editor and is only read.
        let aligned =
            unsafe { gable_target(editor.start.get(), editor.end.get(), editor.drag_ctrl.get()) };
        editor.end.set(aligned);
        if editor.snap_active.get() {
            editor.snapped.set(editor.end.get());
        }
    }
}

/// The grid a drag is rounded to: the fine snap grid, or the coarser
/// display grid. Each has its own default and limits.
fn grid_step(prefs: PlanRef<'_>, metric: bool, coarse: bool) -> f64 {
    if coarse {
        let fallback = if metric { 1000.0 / 25.4 } else { 48.0 };
        clamp(prefs.number(c"displayGrid", fallback), 0.01, 12000.0)
    } else {
        let fallback = if metric { 10.0 / 25.4 } else { 1.0 };
        clamp(prefs.number(c"grid", fallback), 0.001, 12000.0)
    }
}

/// Whether a context click opens its menu. With the "twice" preference
/// the click that first selects an item only selects it.
fn context_menu_opens(mode: &CStr, newly_selected: bool) -> bool {
    mode != c"off" && !(newly_selected && mode == c"twice")
}

/// A right click that was neither a drag nor the end of an input.
///
/// # Safety
/// Run on the editor thread with nothing borrowed from the drawing.
/// Refreshing the interface and showing the popup both run message loops,
/// so the selection is checked again after each of them.
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
unsafe fn context_click() {
    let editor = app();
    let mouse = editor.mouse.get();
    // SAFETY: picking reads the live drawing and room graph. Each result
    // is an address that is only compared or stored as the selection.
    let mut hit = unsafe { pick_frame_member(mouse, pick(mouse)) };
    if hit.is_null() {
        // SAFETY: as above.
        hit = unsafe { room_at_point(mouse) };
    }
    let already_selected = !hit.is_null() && selected(hit);
    if !hit.is_null() {
        editor.have_click.set(true);
        editor.last_click.set(mouse);
        if !already_selected {
            // SAFETY: selecting stores the address. The curve lookup finds
            // the wall by address in the live list, and a hit that is not
            // a curved wall selects nothing more.
            unsafe {
                select_one(hit);
                select_curve(hit);
            }
            editor.context_selection.set(true);
        }
    }
    // SAFETY: the mark copies identities and stamps of live rows.
    let Some(target) = (unsafe { PropertyMark::capture() }) else {
        return;
    };
    // SAFETY: both refresh with nothing borrowed, and the mark is checked
    // against the live owners afterwards.
    unsafe {
        update_ui();
        redraw();
        if !target.current() {
            return;
        }
    }
    // SAFETY: the preferences are a live root. Only the answer is kept.
    let opens = context_menu_opens(
        unsafe { PlanRef::from_raw(editor.prefs.get()) }.text(c"contextMenus"),
        !hit.is_null() && !already_selected,
    );
    if !opens {
        // SAFETY: refreshes with nothing borrowed.
        unsafe { update_ui() };
        return;
    }
    let Some(menu) = ToolMenu::new() else {
        return;
    };
    if !hit.is_null() && !editor.sel.get().is_null() {
        // SAFETY: each query reads the selection through its live owners
        // and returns owned answers. Filling a menu dispatches nothing.
        unsafe {
            editing_commands(&menu);
            menu.separator();
            menu.command(
                COPY_ITEM,
                wide_str!("Copy"),
                CopyAccess::capture().allows(COPY_ITEM),
            );
            menu.command(ROTATE_ITEM, wide_str!("Rotate 90°"), can_rotate_items());
            menu.command(OBJECT_PROPERTIES, wide_str!("Property Inspector..."), true);
            if with_selected(|row| row.is(c"kind", c"text")) {
                menu.command(NOTE_ADD_LEADER, wide_str!("Add Leader"), true);
            }
        }
    } else {
        menu.command(FIT, wide_str!("Fill Window\tF6"), true);
        menu.command(FIT_BUILDING, wide_str!("Fill Window Building Only"), true);
        menu.command(
            ZOOM_BACK,
            wide_str!("Undo Zoom"),
            editor.zoom_count.get() != 0,
        );
    }
    // SAFETY: the room graph belongs to this editor and is only read.
    if unsafe { room_at(editor.faces.as_ptr(), editor.mouse.get()) } >= 0 {
        menu.command(DIM_AUTO_ROOM, wide_str!("Auto Room Dimensions"), true);
        if let Some(rooms) = ToolMenu::new() {
            // SAFETY: the list is copied out of the live catalog and plan.
            let types = unsafe {
                read_scene(&editor, |scene| {
                    available_room_types(scene.library, scene.drawing)
                })
            };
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
    let owner = editor.main.get();
    // SAFETY: Windows writes only the local point. The popup runs a
    // message loop with nothing borrowed, and the mark is checked before
    // and after it.
    unsafe {
        if GetCursorPos(&mut p) == 0 || !target.current() {
            return;
        }
        let cmd = menu.choose(owner, p);
        // Keep asynchronous WM_COMMAND delivery, but never post an action
        // chosen for a selection retired by the popup's nested message loop.
        if cmd > 0 && target.current() && owner == editor.main.get() {
            PostMessageW(owner, 273, cmd as u64, 0);
        }
    }
}

/// What losing the pressed button does to the gesture in progress. A
/// pending right press or a pan only gives up its capture. A right press
/// stays undecided until it moves past the tool's drag threshold, so
/// losing it must leave any drawing that preceded the press alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Abort {
    Idle,
    Release,
    Cancel,
}

fn abort_step(drag: i32) -> Abort {
    match drag {
        0 => Abort::Idle,
        2 | 4 => Abort::Release,
        _ => Abort::Cancel,
    }
}

/// # Safety
/// Run on the editor thread with nothing borrowed from the drawing.
/// Releasing capture and refreshing the interface can both dispatch.
#[no_mangle]
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
pub unsafe extern "C" fn abort_pointer() {
    if !editor_available() {
        return;
    }
    let editor = app();
    editor.chorded.set(false);
    match abort_step(editor.drag.get()) {
        Abort::Idle => return,
        Abort::Release => {
            editor.drag.set(0);
            retire_press();
            release_editor_capture();
        }
        // SAFETY: the editor owns the gesture and nothing is borrowed.
        Abort::Cancel => unsafe { cancel_drag() },
    }
    // SAFETY: both refresh with nothing borrowed.
    unsafe {
        update_ui();
        redraw();
    }
}

/// A second button cancels the gesture. The selection survives a drag
/// that had begun, a placement in progress and a wall being bent.
fn chord_keeps_selection(editor: &App) -> bool {
    (editor.drag.get() == 1
        && (editor.press_moved.get() || editor.press_button.get() == MK_RBUTTON))
        || editor.edit_mode.get() != 0
        || editor.copy_mode.get() != 0
        || editor.bending.get()
}

/// # Safety
/// Run on the editor thread with nothing borrowed from the drawing.
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
unsafe fn chord_cancel() {
    let editor = app();
    let keep = chord_keeps_selection(&editor);
    // SAFETY: the editor owns the gesture and nothing is borrowed.
    unsafe { cancel_drag() };
    if !keep {
        editor.clear_selection();
    }
    editor.chorded.set(true);
    // SAFETY: both refresh with nothing borrowed.
    unsafe {
        update_ui();
        redraw();
    }
}

/// Which handler follows the pointer while no button is held, or while
/// a click-to-click tool carries a draft between clicks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hover {
    Paste,
    Paint,
    Note,
    Dimension,
    CadEdit,
    Motion,
    CadDraw,
    Run,
    Site,
    /// No tool handler applies. Only the snap marker may follow.
    Marker,
    Nothing,
}

fn hover_action(editor: &App) -> Hover {
    let (t, variant) = (editor.tool.get(), editor.variant.get());
    let (drag, mode) = (editor.drag.get(), editor.edit_mode.get());
    let plan_view = editor.view.get() == PLAN_VIEW;
    if mode == POSITION_PASTE && drag == 0 {
        Hover::Paste
    } else if t == PAINT_TOOL && drag == 0 {
        Hover::Paint
    } else if (note_sketch()
        || note_body(variant)
        || variant == NOTE_POINT
        || variant == NOTE_MARK
        || variant == NOTE_LIST)
        && (drag == 0 || drag == DRAG_NOTE)
        && mode == 0
        && plan_view
    {
        Hover::Note
    } else if dim_tool(variant) && drag == 0 && mode == 0 && plan_view {
        Hover::Dimension
    } else if cad_picking() && drag == 0 {
        Hover::CadEdit
    } else if (t == WALK_PATH || variant == WALL_REGION) && drag == 0 && mode == 0 {
        Hover::Motion
    } else if cad_drawing() && (drag == 0 || drag == DRAG_CAD) {
        Hover::CadDraw
    } else if run_drawing() && (drag == 0 || drag == DRAG_RUN) {
        Hover::Run
    } else if site_sketch() && (drag == 0 || drag == DRAG_SITE) {
        Hover::Site
    } else if drag == 0 && !editor.chain.get() {
        Hover::Marker
    } else {
        Hover::Nothing
    }
}

/// Use the same live drawing state on mouse moves and on modifier
/// changes. A click-to-click tool can have a draft with no button down.
///
/// # Safety
/// Run on the editor thread with nothing borrowed from the drawing. Each
/// hover handler reads the live drawing and its own detached options.
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
unsafe fn tool_hover(pixel: V, keys: u64) {
    let editor = app();
    let mouse = editor.mouse.get();
    let action = hover_action(&editor);
    if action == Hover::Marker {
        editor.snap_active.set(false);
        // SAFETY: the preferences are a live root. Only the flag is kept.
        let shown = unsafe { PlanRef::from_raw(editor.prefs.get()) }.option(c"showSnap", true);
        if editor.tool.get() != SELECT_TOOL
            && !opening_tool()
            && editor.view.get() == PLAN_VIEW
            && shown
        {
            // SAFETY: the query reads the live roots and keeps no view.
            unsafe { snap(mouse, false) };
        }
        return;
    }
    // SAFETY: one handler runs for this position. It reads the editor by
    // value and the live drawing, edits no row and keeps no view.
    unsafe {
        match action {
            Hover::Paste => hover_paste(
                mouse,
                keys & MK_CONTROL != 0 || keydown(VK_CONTROL),
                keydown(KEY_S),
            ),
            Hover::Paint => {
                editor.snap_active.set(false);
                paint_motion(mouse, pixel);
            }
            Hover::Note => note_motion(mouse, keys),
            Hover::Dimension => editor.end.set(dim_motion(mouse, keys)),
            Hover::CadEdit => cad_edit_motion(mouse, keys),
            Hover::Motion => pointer_motion(mouse, keys),
            Hover::CadDraw => cad_hover(mouse, keys),
            Hover::Run => run_motion(mouse, keys),
            Hover::Site => site_motion(mouse, keys),
            Hover::Marker | Hover::Nothing => {}
        }
    }
}

/// How a change of the modifier keys refreshes the pointer feedback.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ModifierRefresh {
    Ignore,
    /// Move the drag to the pointer again, then refresh the hover.
    Drag,
    Hover,
}

fn modifier_refresh(editor: &App) -> ModifierRefresh {
    let drag = editor.drag.get();
    if editor.view.get() != PLAN_VIEW || editor.chorded.get() || matches!(drag, 2 | 3 | 4) {
        ModifierRefresh::Ignore
    } else if drag == 1 || editor.chain.get() {
        ModifierRefresh::Drag
    } else if drag == 0
        && editor.edit_mode.get() != POSITION_PASTE
        && (editor.tool.get() == SELECT_TOOL || opening_tool())
    {
        ModifierRefresh::Ignore
    } else {
        ModifierRefresh::Hover
    }
}

/// # Safety
/// Run on the editor thread with nothing borrowed from the drawing. The
/// refresh reads the live drawing and requests a repaint.
#[no_mangle]
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
pub unsafe extern "C" fn pointer_modifiers() {
    if !editor_available() {
        return;
    }
    let editor = app();
    let refresh = modifier_refresh(&editor);
    if refresh == ModifierRefresh::Ignore {
        return;
    }
    // SAFETY: each handler takes its input by value, reads the editor
    // again and keeps no view of the drawing.
    unsafe {
        if refresh == ModifierRefresh::Drag {
            pointer_motion(editor.mouse.get(), 0);
        }
        tool_hover(editor.last.get(), 0);
        status();
        redraw();
    }
}

fn wall_gesture() -> bool {
    let editor = app();
    drawing_wall()
        && editor.variant.get() != WALL_REGION
        && editor.variant.get() != WALL_HATCH
        && !editor.bending.get()
        && editor.sketch_done.get().is_none()
}

fn chain_tool() -> bool {
    wall_gesture() && !(CURVE_EXT..=CURVE_PONY).contains(&app().variant.get())
}

/// Whether a left press of a drawing tool may first drop a leftover
/// selection. The answer says whether only a wall counts as a hit.
fn deselect_scope(editor: &App) -> Option<bool> {
    if editor.sel.get().is_null() || editor.tool.get() == SELECT_TOOL || editor.chain.get() {
        return None;
    }
    let wall = wall_gesture();
    (wall || editor.context_selection.get()).then_some(wall)
}

/// Returns true when the press only dropped the selection.
///
/// # Safety
/// Run on the editor thread with nothing borrowed from the drawing.
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
unsafe fn end_selection() -> bool {
    let editor = app();
    let Some(wall) = deselect_scope(&editor) else {
        return false;
    };
    // SAFETY: the pick reads the live drawing. Only its null test is used.
    let missed = unsafe { pick_plan(editor.mouse.get(), wall, true) }.is_null();
    if !missed && wall {
        return false;
    }
    editor.clear_selection();
    // SAFETY: both refresh with nothing borrowed.
    unsafe {
        update_ui();
        redraw();
    }
    editor.deselected.set(missed);
    missed
}

/// Whether the wall about to be drawn starts or continues a chain.
fn chains_on(editor: &App, right: bool) -> bool {
    chain_tool()
        && (editor.chain.get()
            || editor.press_alt.get()
            || right
            || editor.variant.get() == DRAW_RAILING)
}

/// # Safety
/// Run on the editor thread with the press recorded and nothing borrowed.
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
unsafe fn start_wall_press(right: bool) {
    let editor = app();
    editor.chain_press.set(editor.chain.get());
    editor.chain_next.set(chains_on(&editor, right));
    let raw = world(editor.press_pixel.get());
    if editor.chain.get() {
        // SAFETY: motion reads the editor by value and keeps no view.
        unsafe { pointer_motion(raw, editor.press_keys.get()) };
        return;
    }
    editor.chain_placed.set(false);
    let held = HeldKeys::read(editor.press_keys.get());
    // SAFETY: the query reads the live roots and keeps no view.
    let start = unsafe { snap_position(raw, false, held.ctrl, held.suspend, held.shift) };
    editor.start.set(start);
    editor.chain_start.set(start);
    editor.end.set(start);
}

fn minimum_wall_length(width: f64) -> f64 {
    fmax(fmax(width / 2.0, 1.0), 4.0 / fmax(tool_zoom(), 0.01))
}

/// Whether the wall just placed ends its chain. A railing ends when it
/// returns to its start. Any other wall ends there or when it encloses a
/// new room, unless the preference to stop when connected is off.
fn chain_closed(railing: bool, looped: bool, enclosed: bool, stop: bool) -> bool {
    if railing {
        looped
    } else {
        (looped || enclosed) && stop
    }
}

/// Place the next wall of a chain, ending at `end`. A typed length is
/// exact and is refused with a message when it is too short.
///
/// # Safety
/// Run on the editor thread with nothing borrowed from the drawing.
/// Placing the wall edits the drawing and refreshes the interface.
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
unsafe fn chain_end(mut end: V, exact: bool) {
    let editor = app();
    let continuous = editor.chain.get() || editor.chain_next.get();
    let mut a = editor.start.get();
    let rooms = editor.faces.get().n;
    // SAFETY: the drawing is live and only the width leaves the read.
    let width = WallTool::current().width(unsafe { PlanRef::from_raw(plan()) });
    editor.clear_typed();
    // SAFETY: trimming reads the live wall list and returns a point.
    unsafe {
        if !editor.chain_placed.get() {
            a = trim_wall_end(end, a, width);
        }
        end = trim_wall_end(a, end, width);
    }
    let shortest = if exact {
        1.0
    } else {
        minimum_wall_length(width)
    };
    if dist(a, end) < shortest {
        editor.chain.set(continuous);
        editor.end.set(editor.start.get());
        if exact {
            // SAFETY: the message is static text and nothing is borrowed.
            unsafe { notice(wide_ptr!("Wall lengths must be at least one inch.")) };
        }
        return;
    }
    if !editor.chain_placed.get() {
        editor.chain_start.set(a);
    }
    // SAFETY: the coverage test reads the live wall list. Drawing the
    // wall edits the drawing with nothing borrowed here, and the status
    // control is a live window of this editor or null.
    unsafe {
        if !wall_covered(a, end, WallTool::current().kind() == DIVIDER) {
            editor.clear_selection();
            finish_line(a, end);
            if chain_tool() {
                editor.clear_selection();
            }
        } else if !editor.status.get().is_null() {
            SetWindowTextW(
                editor.status.get(),
                wide_ptr!("Another wall already covers that length."),
            );
        }
    }
    let looped = dist(editor.chain_start.get(), end) < 0.5;
    let enclosed = editor.faces.get().n > rooms;
    // SAFETY: the preferences are a live root. Only the flag is kept.
    let stop = unsafe { PlanRef::from_raw(editor.prefs.get()) }.option(c"stopWhenConnected", true);
    let closed = chain_closed(editor.variant.get() == DRAW_RAILING, looped, enclosed, stop);
    editor.chain.set(continuous && !closed);
    editor.chain_placed.set(editor.chain.get());
    editor.end.set(end);
    editor.start.set(end);
    // SAFETY: both refresh with nothing borrowed.
    unsafe {
        update_ui();
        redraw();
    }
}

/// What releasing the button of a wall tool does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WallRelease {
    /// Place the next wall of the chain in progress, or end the chain.
    Chain,
    /// Place the wall that was dragged out.
    Drag,
    /// Start a chain at the point that was clicked.
    Arm,
    /// Select or open the wall under a plain click.
    Click,
    Nothing,
}

fn wall_release_step(editor: &App, dragged: bool, right: bool) -> WallRelease {
    if editor.chain_press.get() || editor.chain.get() {
        WallRelease::Chain
    } else if dragged {
        WallRelease::Drag
    } else if right {
        WallRelease::Nothing
    } else if editor.chain_next.get() {
        WallRelease::Arm
    } else {
        WallRelease::Click
    }
}

/// What a plain click of a wall tool does with the wall under it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WallClick {
    /// A double click opens the wall.
    Open,
    Toggle,
    /// Replace the selection, or clear it when no wall was hit.
    Select,
    Ignore,
}

fn wall_click(double: bool, found: bool, already: bool, keys: u64) -> WallClick {
    if double && found {
        WallClick::Open
    } else if keys & MK_CONTROL != 0 {
        if found {
            WallClick::Toggle
        } else {
            WallClick::Ignore
        }
    } else if keys & MK_SHIFT != 0 {
        if found && !already {
            WallClick::Toggle
        } else {
            WallClick::Ignore
        }
    } else {
        WallClick::Select
    }
}

/// # Safety
/// Run on the editor thread after the press released its capture, with
/// nothing borrowed from the drawing. Placing a wall and opening one both
/// edit the drawing or dispatch.
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
unsafe fn wall_release(pixel: V, keys: u64, right: bool) {
    let editor = app();
    let dragged = dist(editor.press_pixel.get(), pixel) > f64::from(ui_px(6));
    let double = editor.double_wall.get();
    editor.double_wall.set(false);
    // SAFETY: each step hands over to one handler with nothing borrowed
    // and reads the editor again afterwards. A picked wall is an address
    // that is only compared, stored as the selection or found again in
    // the live wall list.
    unsafe {
        match wall_release_step(&editor, dragged, right) {
            WallRelease::Chain => {
                editor.suppress_double.set(true);
                pointer_motion(editor.mouse.get(), keys);
                if !dragged && dist(editor.start.get(), editor.end.get()) < 0.01 {
                    editor.chain.set(false);
                    editor.chain_placed.set(false);
                    editor.clear_typed();
                } else {
                    chain_end(editor.end.get(), false);
                }
            }
            WallRelease::Drag => {
                if chain_tool() {
                    chain_end(editor.end.get(), false);
                } else if dist(editor.start.get(), editor.end.get())
                    >= minimum_wall_length(WallTool::current().width(PlanRef::from_raw(plan())))
                {
                    editor.clear_selection();
                    finish_line(editor.start.get(), editor.end.get());
                }
            }
            WallRelease::Arm => {
                editor.chain.set(true);
                editor.end.set(editor.start.get());
                editor.clear_selection();
            }
            WallRelease::Click => {
                let wall = pick_plan(editor.mouse.get(), true, true);
                editor.have_click.set(true);
                editor.last_click.set(editor.mouse.get());
                match wall_click(double, !wall.is_null(), selected(wall), keys) {
                    WallClick::Open => {
                        select_one(wall);
                        properties(SPEC);
                    }
                    WallClick::Toggle => {
                        toggle_selection(wall);
                    }
                    WallClick::Select => {
                        select_one(wall);
                        select_curve(wall);
                    }
                    WallClick::Ignore => {}
                }
            }
            WallRelease::Nothing => {}
        }
        editor.chain_next.set(false);
        editor.chain_press.set(false);
        update_ui();
        redraw();
    }
}

#[no_mangle]
pub extern "C" fn screen_angle(a: V, b: V) -> f64 {
    let degrees = atan2(a.y - b.y, b.x - a.x) * 180.0 / std::f64::consts::PI;
    fmod(round((degrees + 360.0) * 1000.0) / 1000.0, 360.0)
}

/// End a wall press and give up the capture it holds.
///
/// # Safety
/// Run on the editor thread with nothing borrowed from the drawing.
/// Releasing capture can dispatch, so read the editor again afterwards.
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
unsafe fn release_wall_press() -> bool {
    let editor = app();
    editor.chain_press.set(false);
    editor.clear_typed();
    // SAFETY: the canvas is a window of this editor or null, and the
    // release is told which gesture it ends.
    unsafe { PointerDispatch::release(editor.canvas.get(), editor.drag.get()) }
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
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
pub(crate) unsafe fn input_location(cmd: i32, start: V, end: V) -> Option<(V, V)> {
    let source = PointerDispatch::current();
    // SAFETY: the preferences are a live root. The text is copied out.
    let preference = unsafe { PlanRef::from_raw(app().prefs.get()) }
        .text(c"walls.enterCoordinates")
        .to_owned();
    let initial = LocationEdit::new(cmd, start, end, Coordinates::read(&preference));
    let mut draft = initial.initial();
    // SAFETY: the drawing is live. The fields copy the text they show.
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
    // SAFETY: the dialog edits only the private draft, and its callback
    // reaches only the state registered for it above.
    let accepted = unsafe { fields.edit_using(title, &mut draft, options) };
    if PointerDispatch::current() != source {
        return None;
    }
    let edit = state.get();
    if !matches!(cmd, CAD_INPUT_LINE | CAD_INPUT_POINT) {
        // Remember the chosen wall entry mode even on Cancel. Preserve
        // changes made from another dialog while this window was open.
        // SAFETY: the preferences are a live root that the editor may
        // edit, and nothing else reads them here.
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
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
pub unsafe extern "C" fn enter_location(cmd: i32, a: *mut V, b: *mut V) -> bool {
    if !editor_available() || a.is_null() || b.is_null() {
        return false;
    }
    // SAFETY: the caller lends both points for reading, and they are
    // copied before the dialog runs.
    let Some((start, end)) = (unsafe { input_location(cmd, a.read(), b.read()) }) else {
        return false;
    };
    // SAFETY: the caller lends both points for writing for the whole call.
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

/// The end a coordinate entry starts from: the end of the drag, or a ten
/// foot run to the east while the drag has no length yet.
fn entry_end(start: V, end: V) -> V {
    if dist(start, end) < 0.5 {
        add(start, v(120.0, 0.0))
    } else {
        end
    }
}

/// # Safety
/// Run on the editor thread with nothing borrowed from the drawing. The
/// dialog runs a message loop, so the gesture is checked again after it.
#[no_mangle]
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
pub unsafe extern "C" fn wall_coordinates() -> bool {
    if !editor_available() {
        return false;
    }
    let editor = app();
    if !chain_tool() || (editor.drag.get() != 1 && !editor.chain.get()) {
        return false;
    }
    let start = editor.start.get();
    let end = entry_end(start, editor.end.get());
    // SAFETY: nothing is borrowed while the press gives up its capture.
    if !unsafe { release_wall_press() } {
        return true;
    }
    let source = PointerDispatch::current();
    // SAFETY: the dialog keeps no view of the drawing across dispatch.
    let next = unsafe { input_location(0, start, end) };
    if source != PointerDispatch::current() {
        return true;
    }
    if let Some((_, end)) = next.filter(|(a, b)| dist(*a, *b) > 1e-6) {
        // SAFETY: the gesture still belongs to this dispatch, and the
        // wall is placed with nothing borrowed.
        unsafe { chain_end(end, true) };
    }
    editor.chain_next.set(false);
    // SAFETY: refreshes with nothing borrowed.
    unsafe { redraw() };
    true
}

/// Where a typed length ends: along the drag, or due east while the drag
/// has no direction yet.
fn typed_end(start: V, end: V, length: f64) -> V {
    let direction = if dist(end, start) > 0.001 {
        unit(sub(end, start))
    } else {
        v(1.0, 0.0)
    };
    add(start, mul(direction, length))
}

/// # Safety
/// Run on the editor thread with nothing borrowed from the drawing. A
/// message box and a placed wall both dispatch.
#[no_mangle]
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
pub unsafe extern "C" fn typed_length() {
    if !editor_available() {
        return;
    }
    let editor = app();
    // SAFETY: the drawing is live and only its unit setting is read.
    let units = plan_units(unsafe { PlanRef::from_raw(plan()) });
    let entry = field_number(fixed_cstr(&editor.typed.get()), DISTANCE, units);
    let Some(length) = entry.filter(|&x| x > 0.0) else {
        editor.clear_typed();
        // SAFETY: the message is static text and nothing is borrowed.
        unsafe { notice(wide_ptr!("Enter a positive length, such as 12'6 or 3.2m.")) };
        return;
    };
    let end = typed_end(editor.start.get(), editor.end.get(), length);
    if chain_tool() {
        // SAFETY: nothing is borrowed while the press gives up its
        // capture, and the wall is placed only if the gesture survived.
        unsafe {
            if !release_wall_press() {
                return;
            }
            chain_end(end, true);
        }
        editor.chain_next.set(false);
    } else {
        // SAFETY: the editor owns the gesture, and the line is drawn with
        // nothing borrowed. The start is read again after the cancel.
        unsafe {
            cancel_drag();
            finish_line(editor.start.get(), end);
        }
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
    #[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
    unsafe fn read() -> Option<Self> {
        let editor = app();
        // SAFETY: the drawing is live, and each selected address is only
        // looked up in its owner.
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
    #[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
    pub(crate) unsafe fn capture() -> Option<Self> {
        if !on_editor_thread() {
            return None;
        }
        // SAFETY: every selected address is looked up in its live owner.
        let selection = unsafe { HeldSelection::read() }?;
        selection.drawing?;
        // SAFETY: the drawing is live and only its contents are hashed.
        let stamp = unsafe { PlanRef::from_raw(plan()) }.stamp(0);
        Some(Self {
            view: ViewMark::capture(),
            selection,
            stamp,
        })
    }

    /// # Safety
    /// The current editor's roots must be live. The old plan and selection
    /// may have been replaced or destroyed while a modal dialog was open.
    #[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
    pub(crate) unsafe fn current(&self) -> bool {
        // SAFETY: both reads look only at the drawing that is open now.
        // The old selection is compared by address and stamp, never read.
        self.selection.drawing.is_some_and(DrawingMark::current)
            && self.view.current()
            && unsafe { HeldSelection::read() }.as_ref() == Some(&self.selection)
            && unsafe { PlanRef::from_raw(plan()) }.stamp(0) == self.stamp
    }
}

/// # Safety
/// Run with a live desktop on the editing thread. Resolve the destination
/// again after a workspace switch or mouse capture notification.
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
pub unsafe fn switch_editor_floor(index: i32) {
    if !on_editor_thread() {
        return;
    }
    let editor = app();
    // SAFETY: the drawing is live. This view is last read before the
    // next call that can dispatch.
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let identity = drawing.field(c"levels").at(index).as_ptr().cast_mut();
    let Some(mut destination) = DrawingRow::capture(drawing, c"levels", identity) else {
        return;
    };
    if !workspace_active().is_null() {
        // SAFETY: the view changes with nothing borrowed.
        unsafe { show_view(PLAN_VIEW) };
        destination = destination.on_floor(editor.level.get());
        // SAFETY: the floor is found again in the drawing that is open now.
        if !workspace_active().is_null()
            || destination.locate(unsafe { PlanRef::from_raw(plan()) }) != Some(index)
        {
            return;
        }
    }
    let view = ViewMark::capture();
    // SAFETY: the editor owns the gesture and nothing is borrowed.
    unsafe { cancel_drag() };
    if !view.current() {
        return;
    }
    // SAFETY: the drawing that is open now is live. This view is last
    // read before the refresh below.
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
            // SAFETY: the walking cache is sampled for the live drawing
            // and only a height comes back.
            (unsafe { walking_height(drawing, floor, editor.target.get()) })
                - editor.walk_base.get()
        } else {
            floor.num(c"elevation") - old
        };
        editor.eye.update(|z| z + delta);
        editor.walk_base.update(|z| z + delta);
        // SAFETY: the lens is a detached tree that the editor owns, apart
        // from the drawing that supplies the floor key.
        unsafe { PlanEdit::from_raw(editor.lens.get()) }.set_text(c"levelId", floor.id());
        editor.camera_moved.set(true);
    }
    editor.clear_selection();
    let current = destination.on_floor(index);
    // SAFETY: the view of the drawing is no longer read, so the refresh
    // runs with nothing borrowed.
    unsafe { refresh_editor() };
    if !view.current() {
        return;
    }
    // SAFETY: the drawing that is open now is live. This view is last
    // read before the camera is fitted.
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    if current.locate(drawing) != Some(index) {
        return;
    }
    // SAFETY: the lens is a detached tree that the editor owns. It is
    // read, then edited, apart from the drawing that supplies the key.
    if editor.view.get() == FLOOR_VIEW
        && saved_lens(drawing, unsafe { PlanRef::from_raw(editor.lens.get()) }).is_null()
    {
        let id = drawing.field(c"levels").at(index).id();
        // SAFETY: as above. The view of the lens is no longer read.
        unsafe { PlanEdit::from_raw(editor.lens.get()) }.set_text(c"levelId", id);
        // SAFETY: the camera is fitted with nothing borrowed.
        unsafe {
            fit_overview();
            nav_reset();
        }
    }
    // SAFETY: the floor is found again in the drawing that is open now.
    if view.current() && current.locate(unsafe { PlanRef::from_raw(plan()) }) == Some(index) {
        let focus = if editor.view.get() == PLAN_VIEW {
            editor.canvas.get()
        } else {
            editor.gl.get()
        };
        if !focus.is_null() {
            // SAFETY: the window belongs to this editor, and nothing is
            // borrowed while focus moves.
            unsafe { SetFocus(focus) };
        }
    }
}

/// The floor, pan and zoom that a saved plan view can return to. The zoom
/// is stored for 96 dots per inch, so the view looks the same on another
/// display.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PlanPosition {
    pub(crate) level: CString,
    pub(crate) center: [f64; 2],
    pub(crate) zoom: f64,
}

impl PlanPosition {
    /// The position of the plan now, or none if it has no floor yet.
    pub(crate) fn capture(editor: &App, drawing: PlanRef<'_>) -> Option<Self> {
        let floor = drawing.field(c"levels").at(editor.level.get());
        Self {
            level: floor.id().to_owned(),
            center: [editor.center.get().x, editor.center.get().y],
            zoom: editor.zoom.get() * 96.0 / f64::from(ui_dpi()),
        }
        .checked()
    }

    /// The position stored with a layer set. A set without one, or with a
    /// damaged one, only changes the layers.
    pub(crate) fn read(set: PlanRef<'_>) -> Option<Self> {
        let saved = set.field(c"planPosition");
        let number = |key| saved.number(key, f64::NAN);
        Self {
            level: saved.text(c"levelId").to_owned(),
            center: [number(c"cx"), number(c"cy")],
            zoom: number(c"zoom"),
        }
        .checked()
    }

    fn checked(self) -> Option<Self> {
        let usable = !self.level.is_empty()
            && self.center.iter().all(|c| c.abs() <= 1e9)
            && self.zoom.is_finite()
            && self.zoom > 0.0;
        usable.then_some(self)
    }

    pub(crate) fn store(&self, mut set: PlanEdit<'_>) {
        set.replace_object(c"planPosition");
        let mut saved = set.field(c"planPosition");
        saved.set_text(c"levelId", &self.level);
        saved.set_number(c"cx", self.center[0]);
        saved.set_number(c"cy", self.center[1]);
        saved.set_number(c"zoom", self.zoom);
    }
}

/// A switch to another saved plan view. It is captured once the drawing
/// names the new view, and finished after that edit is published.
pub(crate) struct PlanViewSwitch {
    instance: u32,
    key: CString,
}

impl PlanViewSwitch {
    pub(crate) fn capture(drawing: PlanRef<'_>) -> Self {
        Self {
            instance: app().doc.get().instance,
            key: drawing.text(c"activeLayerSet").to_owned(),
        }
    }

    /// False if the edit was rejected, or if another drawing was opened or
    /// another view chosen since.
    fn current(&self, drawing: PlanRef<'_>) -> bool {
        on_editor_thread()
            && !drawing.is_null()
            && app().doc.get().instance == self.instance
            && drawing.is(c"activeLayerSet", &self.key)
    }

    /// Where the view is stored, and the row of its floor if that exists.
    fn target(&self, drawing: PlanRef<'_>) -> Option<(PlanPosition, Option<i32>)> {
        if !self.current(drawing) {
            return None;
        }
        let set = drawing.field(c"layerSets").find_id(&self.key);
        let position = PlanPosition::read(set)?;
        let floor = drawing.field(c"levels").id_index(&position.level);
        Some((position, floor))
    }

    /// Show the floor, pan and zoom stored with the view. Zoom Back returns
    /// to the earlier pan and zoom. The layers stay switched without moving
    /// the plan if the floor is gone.
    ///
    /// # Safety
    /// Run on the editor thread with nothing borrowed from the drawing.
    #[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
    pub(crate) unsafe fn finish(self) {
        // SAFETY: the open drawing is live, and only owned values and a
        // row number leave each of these reads.
        let target = || self.target(unsafe { PlanRef::from_raw(plan()) });
        let Some((_, floor)) = target() else {
            return;
        };
        if floor.is_none() {
            // SAFETY: the text is static and nothing is borrowed.
            unsafe {
                notice(wide_ptr!(
                    "The floor saved with this plan view no longer exists. The layers were switched, but the plan was not moved. Use Manage Saved Views to update or detach the saved position."
                ))
            };
            return;
        }
        let editor = app();
        let showing_plan = || editor.view.get() == PLAN_VIEW && view_active() == 0;
        if !showing_plan() {
            // SAFETY: the view changes with nothing borrowed.
            unsafe { show_view(PLAN_VIEW) };
        }
        // A view change can run other commands, so find the floor again.
        let Some((_, Some(index))) = target() else {
            return;
        };
        if !showing_plan() {
            return;
        }
        if index != editor.level.get() {
            // SAFETY: the floor changes with nothing borrowed.
            unsafe { switch_editor_floor(index) };
        }
        let Some((position, Some(index))) = target() else {
            return;
        };
        if !showing_plan() || index != editor.level.get() {
            return;
        }
        // SAFETY: the zoom history and its menu belong to this thread.
        unsafe { remember_zoom() };
        editor.center.set(v(position.center[0], position.center[1]));
        editor.zoom.set(clamp(
            position.zoom * f64::from(ui_dpi()) / 96.0,
            0.002,
            80.0,
        ));
        // SAFETY: only invalidates the live views of this editor.
        unsafe { redraw() };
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
        self.drag == DRAG_PORCH
            || (self.view == PLAN_VIEW
                && self.tool == SELECT_TOOL
                && self.mode == 0
                && matches!(self.drag, 1 | DRAG_CONNECTION))
    }

    /// # Safety
    /// The native window belongs to this editor thread. No borrowed
    /// drawing or message data may be held across the focus change.
    #[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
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
            // SAFETY: every selected address is looked up in its live owner.
            unsafe { HeldSelection::read() }
        } else {
            None
        };
        // SAFETY: the window belongs to this editor, and nothing is
        // borrowed while focus moves.
        unsafe { SetFocus(window) };
        if original != Self::current() {
            return false;
        }
        if selecting {
            // SAFETY: every selected address is looked up in its live owner.
            let current = unsafe { HeldSelection::read() };
            if current.is_none() {
                app().clear_selection();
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
    #[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
    pub(crate) unsafe fn acquire(window: *mut c_void) {
        let before = Self::current();
        if before.window != window || before.drag == 0 {
            return;
        }
        let held = if before.selection_drag() {
            // SAFETY: every selected address is looked up in its live owner.
            let Some(target) = (unsafe { HeldSelection::read() }) else {
                app().clear_selection();
                before.discard();
                return;
            };
            Some(target)
        } else {
            None
        };
        if !window.is_null() {
            // SAFETY: the window belongs to this editor. Taking capture
            // can dispatch, so the press is checked again afterwards.
            unsafe { SetCapture(window) };
            if PRESS_SEQUENCE.get() != before.sequence {
                return;
            }
            // SAFETY: only asks Windows which window holds the mouse.
            if before != Self::current() || unsafe { GetCapture() } != window {
                before.discard();
                return;
            }
            if let Some(target) = &held {
                // SAFETY: every selected address is looked up in its live owner.
                let current = unsafe { HeldSelection::read() };
                if current.is_none() {
                    app().clear_selection();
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
    #[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
    pub(crate) unsafe fn release(window: *mut c_void, drag: i32) -> bool {
        let before = Self::current();
        if before.window != window || before.drag != drag {
            return false;
        }
        let saved = HELD_SELECTION.take();
        let held = if before.selection_drag() {
            // SAFETY: every selected address is looked up in its live owner.
            let current = unsafe { HeldSelection::read() };
            if current.is_none() {
                app().clear_selection();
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
            // SAFETY: only asks Windows which window holds the mouse.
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
            // SAFETY: every selected address is looked up in its live owner.
            let current = unsafe { HeldSelection::read() };
            if current.is_none() {
                app().clear_selection();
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
        // SAFETY: only asks Windows which window holds the mouse.
        Self::current() == released && (window.is_null() || unsafe { GetCapture() }.is_null())
    }
}

/// Windows treats the handle as an opaque identity. Only release the
/// caller thread's capture if the requested editor surface still owns it.
fn release_if_owned(window: *mut c_void) {
    // SAFETY: only asks Windows which window holds the mouse.
    if !window.is_null() && unsafe { GetCapture() } == window {
        // SAFETY: this thread owns capture. No editor borrows or locks
        // are held while Windows delivers WM_CAPTURECHANGED.
        unsafe { ReleaseCapture() };
    }
}

fn release_editor_capture() {
    // SAFETY: only asks Windows which window holds the mouse.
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

/// The live roots a handler reads for one synchronous decision.
#[derive(Clone, Copy)]
struct Scene<'a> {
    drawing: PlanRef<'a>,
    library: PlanRef<'a>,
    prefs: PlanRef<'a>,
    references: PlanRef<'a>,
    preview: PlanRef<'a>,
}

impl<'a> Scene<'a> {
    /// The live row at an address, or an empty view. The address is
    /// compared with the rows of the three owners and never read.
    fn row(&self, identity: *mut Json) -> PlanRef<'a> {
        live_selection(self.drawing, self.references, self.preview, identity)
    }
}

/// Lend the live roots to one read. The reader can return only owned
/// answers, so no view outlives the call.
///
/// # Safety
/// Run on the editor thread while its drawing, catalog, preferences,
/// temporary room list and framing preview are live. The reader must not
/// edit any of them or dispatch a message.
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
unsafe fn read_scene<R>(editor: &App, read: impl for<'a> FnOnce(Scene<'a>) -> R) -> R {
    // SAFETY: each root is null or live for the whole read, which the
    // caller keeps free of edits and dispatch.
    let scene = unsafe {
        Scene {
            drawing: PlanRef::from_raw(plan()),
            library: PlanRef::from_raw(scene_library().data),
            prefs: PlanRef::from_raw(editor.prefs.get()),
            references: PlanRef::from_raw(editor.room_refs.get()),
            preview: PlanRef::from_raw(editor.preview_member.get()),
        }
    };
    read(scene)
}

/// Lend the drawing for one exclusive edit, with the catalog and the
/// preferences to read. The edit can return only owned answers.
///
/// # Safety
/// Run on the editor thread with exclusive access to the drawing and no
/// view of it alive. The catalog and the preferences are live roots apart
/// from it. The edit must not dispatch a message.
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
unsafe fn edit_scene<R>(
    editor: &App,
    edit: impl for<'a> FnOnce(PlanEdit<'a>, PlanRef<'a>, PlanRef<'a>) -> R,
) -> R {
    // SAFETY: the caller grants exclusive access to the drawing for the
    // edit, and the other two roots are null or live and apart from it.
    unsafe {
        edit(
            PlanEdit::from_raw(plan()),
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(editor.prefs.get()),
        )
    }
}

/// The selected address while it still names a live row, or else null.
///
/// # Safety
/// Run on the editor thread with the drawing, the temporary room list
/// and the framing preview live.
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
unsafe fn live_selected(editor: &App) -> *mut Json {
    let selected = editor.sel.get();
    // SAFETY: the owners are only searched for the address.
    if !selected.is_null() && unsafe { pick_is_live(editor, selected) } {
        selected
    } else {
        null_mut()
    }
}

/// Edit the selected row, if it is still live.
///
/// # Safety
/// Run on the editor thread with exclusive access to the drawing, the
/// temporary room list and the framing preview, and with no view of any
/// of them alive. The edit must not dispatch a message.
#[deny(unsafe_op_in_unsafe_fn, unused_unsafe)]
unsafe fn edit_selected<R>(editor: &App, edit: impl FnOnce(PlanEdit<'_>) -> R) -> Option<R> {
    // SAFETY: the owners are only searched for the address.
    let selected = unsafe { live_selected(editor) };
    if selected.is_null() {
        return None;
    }
    // SAFETY: the address was just found in a live owner, and the caller
    // grants exclusive access to that owner for the edit.
    Some(edit(unsafe { PlanEdit::from_raw(selected) }))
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
        // SAFETY: as above. The handler takes the pixel by value.
        unsafe { place_sky_body(pixel) };
        return;
    }
    // SAFETY: as above. The handler takes its input by value.
    if editor.view.get() != PLAN_VIEW
        && editor.variant.get() == WALL_REGION
        && unsafe { region_pointer(msg, pixel) }
    {
        return;
    }
    // SAFETY: as above. The handler takes its input by value.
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
        // SAFETY: this is the active camera on the editor thread.
        unsafe { constrain_overview() };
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
    if drag == DRAG_PORCH {
        unsafe {
            move_porch_drag(pixel);
            redraw();
        }
        editor.last.set(pixel);
        return;
    }
    if drag == 2 {
        if editor.view.get() == PLAN_VIEW {
            editor
                .center
                .set(sub(editor.center.get(), mul(diff, 1.0 / editor.zoom.get())));
        } else {
            // SAFETY: the camera moves with nothing borrowed.
            unsafe { nav_drag(2, diff) };
        }
    } else if drag == 3 {
        if dist(editor.start.get(), pixel) > f64::from(ui_px(4))
            || dist(editor.start.get(), editor.last.get()) > f64::from(ui_px(4))
        {
            // SAFETY: the camera moves with nothing borrowed.
            unsafe { nav_drag(3, diff) };
        }
    } else if drag == 1 || editor.chain.get() {
        // SAFETY: motion reads the editor by value and keeps no view.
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
        if drag == DRAG_PORCH {
            finish_porch_drag(pixel, dragged);
            return;
        }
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
        if t == SELECT_TOOL
            && msg == WM_LBUTTONDOWN
            && !ctrl()
            && !shift()
            && !walker_view()
            && editor.copy_mode.get() == 0
            && editor.variant.get() == 0
            && begin_porch_drag(pixel, false)
        {
            PointerDispatch::acquire(h);
            redraw();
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
        if follow_callout() {
            return;
        }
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
    if keys & (MK_SHIFT | MK_CONTROL) == 0 && editor.copy_mode.get() == 0 && !hit.is_null() {
        // A generated step is represented by its opening wall. Dragging the
        // landing must never translate the wall out of the porch perimeter.
        let wall = unsafe { PlanRef::from_raw(plan()) }
            .field(c"walls")
            .resolve_child(hit);
        if wall.field(c"deckRail").is(c"edge", c"steps") {
            unsafe {
                select_one(hit);
                if current_steps().is_some() {
                    if begin_porch_drag(editor.last.get(), true) {
                        PointerDispatch::acquire(h);
                    }
                    update_ui();
                    redraw();
                    return false;
                }
            }
        }
    }
    // Finish borrowing the selected object before capture can reenter.
    // SAFETY: the grip test reads the live selection and returns a number.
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
    fn leader_endpoints_obey_object_and_angle_snaps() {
        let plan = json::Owned::from_bytes(br#"{"levels":[{"id":"L"}],"annotations":[
            {"id":"n","levelId":"L","kind":"text","at":{"x":20},"leaders":[{"head":"dot","pts":[{"x":40,"y":30}]}]}]}"#).unwrap();
        let editor = drawing_editor(SELECT_TOOL);
        let mut view = scene(&editor, &plan);
        let point = search(&view, at(v(41., 31.)));
        assert_eq!(
            (point.point.x, point.point.y, point.kind),
            (40., 30., SNAP_END)
        );
        let prefs = json::Owned::from_bytes(br#"{"objectSnaps":false,"gridSnaps":false}"#).unwrap();
        view.prefs = prefs.view();
        editor.start.set(v(5., 30.));
        let mut request = at(v(41., 31.));
        request.drawing = true;
        assert_eq!(search(&view, request).point.y, 30.);
        request.ctrl = true;
        assert_eq!(search(&view, request).point.y, 31.);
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

#[cfg(test)]
mod handler_tests {
    use super::*;

    /// One thread can run several cases, so each starts from known state.
    fn fresh_editor(tool: i32) -> std::rc::Rc<App> {
        let editor = app();
        editor.clear_selection();
        editor.view.set(PLAN_VIEW);
        editor.tool.set(tool);
        editor.variant.set(0);
        editor.edit_mode.set(0);
        editor.handle.set(0);
        editor.drag.set(0);
        editor.drag_nav.set(0);
        editor.marquee.set(0);
        editor.press_button.set(0);
        editor.press_keys.set(0);
        editor.press_pixel.set(V::default());
        editor.press_moved.set(false);
        editor.press_alt.set(false);
        editor.chorded.set(false);
        editor.chain.set(false);
        editor.chain_next.set(false);
        editor.chain_press.set(false);
        editor.chain_placed.set(false);
        editor.double_wall.set(false);
        editor.bending.set(false);
        editor.sketch_done.set(None);
        editor.drag_copy.set(false);
        editor.drag_ctrl.set(false);
        editor.drag_shift.set(false);
        editor.printing.set(false);
        editor.dpi.set(96);
        editor.zoom.set(1.0);
        editor.zoom_count.set(0);
        editor.width.set(0);
        editor.height.set(0);
        editor.center.set(V::default());
        editor.start.set(V::default());
        editor.end.set(V::default());
        editor.level.set(0);
        editor
    }

    const HOUSE: &[u8] = br#"{"levels":[{"id":"L1","kind":"floor"}],
        "walls":[{"id":"w1","levelId":"L1","thickness":6,"a":{"x":0,"y":0},"b":{"x":120,"y":0}}],
        "openings":[{"id":"o1","levelId":"L1","wallId":"w1","offset":30,"width":36,"kind":"door"}],
        "cameras":[{"id":"c1","position":{"x":0,"y":60,"z":0},"target":{"x":100,"y":60,"z":0}}],
        "annotations":[{"id":"n1","levelId":"L1","kind":"text","at":{"x":5,"y":5}}],
        "sunAngles":[{"id":"s1","minutes":720,"at":{"x":0,"y":0},"length":100}],
        "objects":[{"id":"b1","levelId":"L1","x":10,"y":10},{"id":"b2","levelId":"L1","x":40,"y":10}]}"#;

    fn scene(plan: &json::Owned) -> Scene<'_> {
        Scene {
            drawing: plan.view(),
            library: PlanRef::empty(),
            prefs: PlanRef::empty(),
            references: PlanRef::empty(),
            preview: PlanRef::empty(),
        }
    }

    /// The address of one row, as the editor stores a selection.
    fn row(plan: &json::Owned, group: &CStr, index: i32) -> *mut Json {
        plan.view().field(group).at(index).as_ptr().cast_mut()
    }

    /// An address that names no row and must never be read.
    fn stale() -> *mut Json {
        std::ptr::dangling_mut()
    }

    fn pair(p: V) -> (f64, f64) {
        (p.x, p.y)
    }

    #[test]
    fn losing_the_button_only_cancels_a_gesture_that_had_begun() {
        assert_eq!(abort_step(0), Abort::Idle);
        assert_eq!(
            (abort_step(2), abort_step(4)),
            (Abort::Release, Abort::Release)
        );
        assert_eq!(
            (abort_step(1), abort_step(3)),
            (Abort::Cancel, Abort::Cancel)
        );

        let editor = fresh_editor(SELECT_TOOL);
        editor.chorded.set(true);
        // SAFETY: this thread's editor has no document or windows.
        unsafe { abort_pointer() };
        assert!(!editor.chorded.get());
        assert_eq!(editor.drag.get(), 0);

        // A pending right press gives up quietly and keeps the tool state.
        editor.drag.set(4);
        editor.handle.set(7);
        editor.chorded.set(true);
        // SAFETY: as above.
        unsafe { abort_pointer() };
        assert_eq!((editor.drag.get(), editor.handle.get()), (0, 7));
        assert!(!editor.chorded.get());

        // A drag that had begun is cancelled as a whole.
        editor.drag.set(1);
        editor.edit_mode.set(ZOOM_REGION);
        // SAFETY: as above.
        unsafe { abort_pointer() };
        assert_eq!(
            (
                editor.drag.get(),
                editor.handle.get(),
                editor.edit_mode.get()
            ),
            (0, 0, 0)
        );
    }

    #[test]
    fn a_chord_keeps_the_selection_only_for_work_in_progress() {
        let editor = fresh_editor(SELECT_TOOL);
        assert!(!chord_keeps_selection(&editor));
        editor.drag.set(1);
        assert!(!chord_keeps_selection(&editor));
        editor.press_moved.set(true);
        assert!(chord_keeps_selection(&editor));
        editor.press_moved.set(false);
        editor.press_button.set(MK_RBUTTON);
        assert!(chord_keeps_selection(&editor));
        editor.drag.set(0);
        assert!(!chord_keeps_selection(&editor));
        editor.bending.set(true);
        assert!(chord_keeps_selection(&editor));
        editor.bending.set(false);
        editor.copy_mode.set(MULTIPLE_COPY);
        assert!(chord_keeps_selection(&editor));
        editor.copy_mode.set(0);
        editor.edit_mode.set(POSITION_PASTE);
        assert!(chord_keeps_selection(&editor));

        // A plain click chord drops the selection, even a retired one,
        // and a drag that had moved keeps it. Neither reads the address.
        let editor = fresh_editor(SELECT_TOOL);
        editor.sel.set(stale());
        editor.drag.set(1);
        // SAFETY: this thread's editor has no document or windows.
        unsafe { chord_cancel() };
        assert!(editor.sel.get().is_null());
        assert!(editor.chorded.get());
        assert_eq!(editor.drag.get(), 0);

        editor.sel.set(stale());
        editor.drag.set(1);
        editor.press_moved.set(true);
        // SAFETY: as above.
        unsafe { chord_cancel() };
        assert_eq!(editor.sel.get(), stale());
        assert_eq!(editor.drag.get(), 0);
        editor.clear_selection();
        editor.press_moved.set(false);
        editor.chorded.set(false);
    }

    #[test]
    fn modifier_changes_refresh_only_what_follows_the_pointer() {
        let editor = fresh_editor(PATIO);
        assert_eq!(modifier_refresh(&editor), ModifierRefresh::Hover);
        editor.chorded.set(true);
        assert_eq!(modifier_refresh(&editor), ModifierRefresh::Ignore);
        editor.chorded.set(false);
        for drag in [2, 3, 4] {
            editor.drag.set(drag);
            assert_eq!(modifier_refresh(&editor), ModifierRefresh::Ignore);
        }
        editor.drag.set(1);
        assert_eq!(modifier_refresh(&editor), ModifierRefresh::Drag);
        editor.drag.set(0);
        editor.chain.set(true);
        assert_eq!(modifier_refresh(&editor), ModifierRefresh::Drag);
        editor.chain.set(false);
        editor.view.set(PLAN_VIEW + 1);
        assert_eq!(modifier_refresh(&editor), ModifierRefresh::Ignore);

        // The select tool has nothing to refresh until it places a paste.
        let editor = fresh_editor(SELECT_TOOL);
        assert_eq!(modifier_refresh(&editor), ModifierRefresh::Ignore);
        editor.edit_mode.set(POSITION_PASTE);
        assert_eq!(modifier_refresh(&editor), ModifierRefresh::Hover);
        editor.edit_mode.set(0);
    }

    #[test]
    fn one_hover_handler_is_chosen_for_each_tool_state() {
        let editor = fresh_editor(SELECT_TOOL);
        assert_eq!(hover_action(&editor), Hover::Marker);
        editor.drag.set(1);
        assert_eq!(hover_action(&editor), Hover::Nothing);
        editor.drag.set(0);
        editor.chain.set(true);
        assert_eq!(hover_action(&editor), Hover::Nothing);
        editor.chain.set(false);
        editor.edit_mode.set(POSITION_PASTE);
        assert_eq!(hover_action(&editor), Hover::Paste);
        editor.drag.set(1);
        assert_eq!(hover_action(&editor), Hover::Nothing);

        let editor = fresh_editor(PAINT_TOOL);
        assert_eq!(hover_action(&editor), Hover::Paint);
        let editor = fresh_editor(WALK_PATH);
        assert_eq!(hover_action(&editor), Hover::Motion);
        editor.edit_mode.set(ZOOM_REGION);
        assert_eq!(hover_action(&editor), Hover::Marker);
        editor.edit_mode.set(0);
    }

    #[test]
    fn wall_releases_follow_the_chain_then_the_drag_then_the_click() {
        let editor = fresh_editor(EXTERIOR);
        assert_eq!(wall_release_step(&editor, false, false), WallRelease::Click);
        assert_eq!(
            wall_release_step(&editor, false, true),
            WallRelease::Nothing
        );
        assert_eq!(wall_release_step(&editor, true, true), WallRelease::Drag);
        editor.chain_next.set(true);
        assert_eq!(wall_release_step(&editor, false, false), WallRelease::Arm);
        assert_eq!(
            wall_release_step(&editor, false, true),
            WallRelease::Nothing
        );
        assert_eq!(wall_release_step(&editor, true, false), WallRelease::Drag);
        editor.chain_press.set(true);
        assert_eq!(wall_release_step(&editor, true, false), WallRelease::Chain);
        editor.chain_press.set(false);
        editor.chain.set(true);
        assert_eq!(wall_release_step(&editor, false, true), WallRelease::Chain);
        editor.chain.set(false);
        editor.chain_next.set(false);

        assert_eq!(wall_click(true, true, false, 0), WallClick::Open);
        assert_eq!(wall_click(true, false, false, 0), WallClick::Select);
        assert_eq!(wall_click(false, true, true, MK_CONTROL), WallClick::Toggle);
        assert_eq!(
            wall_click(false, false, false, MK_CONTROL),
            WallClick::Ignore
        );
        assert_eq!(wall_click(false, true, false, MK_SHIFT), WallClick::Toggle);
        assert_eq!(wall_click(false, true, true, MK_SHIFT), WallClick::Ignore);
        assert_eq!(wall_click(false, false, false, MK_SHIFT), WallClick::Ignore);
        assert_eq!(wall_click(false, false, false, 0), WallClick::Select);

        // A railing ends only at its start. Other walls also end when
        // they enclose a room, unless that preference is off.
        assert!(chain_closed(true, true, false, false));
        assert!(!chain_closed(true, false, true, true));
        assert!(chain_closed(false, false, true, true));
        assert!(chain_closed(false, true, false, true));
        assert!(!chain_closed(false, true, true, false));
        assert!(!chain_closed(false, false, false, true));

        assert_eq!(minimum_wall_length(6.0), 4.0);
        assert_eq!(minimum_wall_length(20.0), 10.0);
        editor.zoom.set(0.001);
        assert!((minimum_wall_length(6.0) - 400.0).abs() < 1e-9);
        editor.zoom.set(1.0);

        // Screen angles run counterclockwise with up at ninety degrees.
        let origin = V::default();
        assert_eq!(screen_angle(origin, v(1.0, 0.0)), 0.0);
        assert_eq!(screen_angle(origin, v(0.0, -1.0)), 90.0);
        assert_eq!(screen_angle(origin, v(-1.0, 0.0)), 180.0);
        assert_eq!(screen_angle(origin, v(0.0, 1.0)), 270.0);
    }

    #[test]
    fn a_wall_press_arms_a_chain_and_a_click_starts_it() {
        let editor = fresh_editor(EXTERIOR);
        assert!(wall_gesture() && chain_tool());
        assert!(!chains_on(&editor, false));
        assert!(chains_on(&editor, true));
        editor.press_alt.set(true);
        assert!(chains_on(&editor, false));
        editor.press_alt.set(false);
        editor.variant.set(DRAW_RAILING);
        assert!(chains_on(&editor, false));
        editor.variant.set(0);
        editor.bending.set(true);
        assert!(!chains_on(&editor, true));
        editor.bending.set(false);
        assert!(!chains_on(&fresh_editor(PATIO), true));

        let editor = fresh_editor(EXTERIOR);
        editor.press_pixel.set(v(40.0, 30.0));
        // SAFETY: this thread's editor has no document or windows.
        unsafe { start_wall_press(true) };
        assert!(editor.chain_next.get() && !editor.chain_press.get());
        assert!(!editor.chain.get() && !editor.chain_placed.get());
        let start = editor.start.get();
        assert_eq!(pair(editor.end.get()), pair(start));
        assert_eq!(pair(editor.chain_start.get()), pair(start));

        // Releasing where it was pressed starts the chain at that point.
        editor.sel.set(stale());
        // SAFETY: as above. The retired selection is dropped, not read.
        unsafe { wall_release(v(40.0, 30.0), 0, false) };
        assert!(editor.chain.get());
        assert!(!editor.chain_next.get() && !editor.chain_press.get());
        assert!(editor.sel.get().is_null());
        assert_eq!(pair(editor.end.get()), pair(start));
        editor.chain.set(false);
    }

    #[test]
    fn a_leftover_selection_is_dropped_only_by_tools_that_ask() {
        let editor = fresh_editor(PATIO);
        assert_eq!(deselect_scope(&editor), None);
        editor.sel.set(stale());
        assert_eq!(deselect_scope(&editor), None);
        editor.context_selection.set(true);
        assert_eq!(deselect_scope(&editor), Some(false));
        editor.chain.set(true);
        assert_eq!(deselect_scope(&editor), None);
        editor.chain.set(false);
        editor.tool.set(SELECT_TOOL);
        assert_eq!(deselect_scope(&editor), None);
        editor.tool.set(EXTERIOR);
        editor.context_selection.set(false);
        assert_eq!(deselect_scope(&editor), Some(true));
        editor.clear_selection();

        assert!(!context_menu_opens(c"off", false));
        assert!(!context_menu_opens(c"twice", true));
        assert!(context_menu_opens(c"twice", false));
        assert!(context_menu_opens(c"", true));
    }

    #[test]
    fn pointer_motion_drops_a_retired_selection_without_reading_it() {
        let editor = fresh_editor(SELECT_TOOL);
        let plan = json::Owned::from_bytes(HOUSE).unwrap();
        editor.sel.set(stale());
        let motion = plan_motion(
            &editor,
            &scene(&plan),
            PlanRef::empty(),
            v(1.0, 2.0),
            HeldKeys::default(),
        );
        assert!(matches!(motion, Motion::Stale));

        editor.drag_ctrl.set(true);
        editor.end.set(v(9.0, 9.0));
        // SAFETY: this thread's editor has no document or windows. The
        // selection is an invalid address that may only be compared.
        unsafe { pointer_motion(v(1.0, 2.0), MK_SHIFT) };
        assert!(editor.sel.get().is_null());
        // Nothing of the drag was touched.
        assert!(editor.drag_ctrl.get() && !editor.drag_shift.get());
        assert_eq!(pair(editor.end.get()), (9.0, 9.0));

        // Another tool never looks at the selection at all.
        editor.tool.set(PATIO);
        editor.sel.set(stale());
        let motion = plan_motion(
            &editor,
            &scene(&plan),
            PlanRef::empty(),
            v(1.0, 2.0),
            HeldKeys::default(),
        );
        assert!(matches!(motion, Motion::Drag { .. }));
        editor.clear_selection();
        editor.drag_ctrl.set(false);
    }

    #[test]
    fn cad_arrow_bends_snap_toward_the_tail_without_splitting() {
        let plan = json::Owned::from_bytes(
            br#"{"cadShapes":[
            {"arrowStart":"dot","pts":[{},{"x":30},{"x":84,"y":21}]},
            {"arrowEnd":"arrow","pts":[{},{"x":30},{"x":84,"y":21}]}]}"#,
        )
        .unwrap();
        let view = scene(&plan);
        let anchor = |index| {
            leader_anchor(
                &view,
                plan.view().field(c"cadShapes").at(index),
                102,
                v(30., 22.),
            )
            .unwrap()
        };
        assert_eq!(pair(anchor(0)), (84., 21.));
        assert_eq!(pair(anchor(1)), (0., 0.));
    }

    #[test]
    fn moving_a_leader_uses_its_own_previous_point_and_retains_the_head() {
        let mut plan = json::Owned::from_bytes(
            br#"{"annotations":[{"id":"n","kind":"text","at":{},
            "leaders":[{"pts":[{}]},{"head":"dot","pts":[{"x":9,"y":20},{"x":19,"y":27}]}]}]}"#,
        )
        .unwrap();
        let note = plan.view().field(c"annotations").at(0);
        let id = note.as_ptr().cast_mut();
        let grip = LEADER_GRIP + 2;
        assert_eq!(
            pair(leader_anchor(&scene(&plan), note, grip, v(36., 21.)).unwrap()),
            (9., 20.)
        );
        assert!(drag_annotation(
            plan.edit(),
            id,
            grip,
            v(19., 27.),
            v(36., 20.),
            false
        ));
        let leader = plan
            .view()
            .field(c"annotations")
            .at(0)
            .field(c"leaders")
            .at(1);
        assert!(leader.is(c"head", c"dot"));
        assert_eq!(pair(leader.field(c"pts").at(1).xy()), (36., 20.));
    }

    #[test]
    fn motion_plans_the_end_of_each_kind_of_drag() {
        let plan = json::Owned::from_bytes(HOUSE).unwrap();
        let view = scene(&plan);
        let keys = HeldKeys::default();
        let raw = v(10.4, 3.6);
        let plan_at =
            |editor: &App, held: HeldKeys| plan_motion(editor, &view, PlanRef::empty(), raw, held);

        // A zoom box follows the pointer and records no modifier keys.
        let editor = fresh_editor(SELECT_TOOL);
        editor.edit_mode.set(ZOOM_REGION);
        assert!(matches!(plan_at(&editor, keys), Motion::Free));
        editor.edit_mode.set(0);

        // A drawing tool snaps as it draws, measured from the drag start.
        editor.tool.set(PATIO);
        let held = HeldKeys {
            ctrl: true,
            shift: true,
            ..keys
        };
        match plan_at(&editor, held) {
            Motion::Drag {
                end:
                    DragEnd::Snap {
                        anchor: None,
                        call,
                        origin: None,
                    },
                gable: false,
            } => {
                assert_eq!(pair(call.point), pair(raw));
                assert!(call.drawing && call.ctrl && call.shift && !call.suspend);
            }
            _ => panic!("a drawing tool snaps its end"),
        }

        // The far end of a wall is measured from its near end.
        editor.tool.set(SELECT_TOOL);
        editor.sel.set(row(&plan, c"walls", 0));
        editor.handle.set(2);
        match plan_at(&editor, keys) {
            Motion::Drag {
                end: DragEnd::WallEnd { anchor, far, call },
                gable: false,
            } => {
                assert_eq!(pair(anchor), (0.0, 0.0));
                assert!(far && call.drawing && !call.ctrl);
            }
            _ => panic!("a wall end is held on the walls it meets"),
        }
        editor.handle.set(1);
        match plan_at(&editor, keys) {
            Motion::Drag {
                end: DragEnd::WallEnd { anchor, far, .. },
                ..
            } => assert_eq!((pair(anchor), far), ((120.0, 0.0), false)),
            _ => panic!("a wall end is held on the walls it meets"),
        }

        // A camera end is measured from the other end, and its body moves
        // by a snapped offset from the start of the drag.
        editor.sel.set(row(&plan, c"cameras", 0));
        editor.drag.set(1);
        match plan_at(&editor, keys) {
            Motion::Drag {
                end:
                    DragEnd::Snap {
                        anchor: Some(anchor),
                        call,
                        origin: None,
                    },
                ..
            } => {
                assert_eq!(pair(anchor), (100.0, 0.0));
                assert!(call.drawing && !call.suspend);
            }
            _ => panic!("a camera end snaps from the other end"),
        }
        editor.handle.set(0);
        editor.start.set(v(2.0, 1.0));
        match plan_at(&editor, keys) {
            Motion::Drag {
                end:
                    DragEnd::Snap {
                        anchor: None,
                        call,
                        origin: Some(origin),
                    },
                ..
            } => {
                assert_eq!(pair(origin), (2.0, 1.0));
                assert_eq!(pair(call.point), (10.4 - 2.0, 3.6 - 1.0));
                assert!(!call.drawing && call.suspend);
            }
            _ => panic!("a camera body moves by an offset"),
        }
        editor.handle.set(GRIP_ROTATE);
        assert!(matches!(
            plan_at(&editor, keys),
            Motion::Drag {
                end: DragEnd::At(_),
                ..
            }
        ));
        editor.drag.set(0);
        editor.handle.set(0);
        editor.start.set(V::default());

        // Several items move together in whole grid steps, unless Ctrl
        // is held.
        editor.sel.set(row(&plan, c"objects", 0));
        assert!(editor.add_secondary(row(&plan, c"objects", 1)));
        match plan_at(&editor, keys) {
            Motion::Drag {
                end: DragEnd::At(end),
                ..
            } => assert_eq!(pair(end), (10.0, 4.0)),
            _ => panic!("a group move needs no snap query"),
        }
        match plan_at(&editor, HeldKeys { ctrl: true, ..keys }) {
            Motion::Drag {
                end: DragEnd::At(end),
                ..
            } => assert_eq!(pair(end), pair(raw)),
            _ => panic!("a group move needs no snap query"),
        }
        editor.clear_selection();

        // A walk path is constrained from its last point unless Shift is
        // held, and never snaps to objects while it is drawn.
        let draft =
            json::Owned::from_bytes(br#"{"speed":1,"points":[{"x":1,"y":2},{"x":30,"y":40}]}"#)
                .unwrap();
        editor.tool.set(WALK_PATH);
        for shift in [false, true] {
            let held = HeldKeys { shift, ..keys };
            match plan_motion(&editor, &view, draft.view(), raw, held) {
                Motion::Drag {
                    end:
                        DragEnd::Snap {
                            anchor: Some(anchor),
                            call,
                            origin: None,
                        },
                    gable: false,
                } => {
                    assert_eq!(pair(anchor), (30.0, 40.0));
                    assert_eq!(call.drawing, !shift);
                    assert!(call.suspend && !call.shift);
                }
                _ => panic!("a walk path snaps from its last point"),
            }
        }
        let keys = HeldKeys::read(MK_CONTROL | MK_SHIFT);
        assert!(keys.ctrl && keys.shift);
    }

    #[test]
    fn grids_and_arrow_steps_have_their_own_defaults_and_limits() {
        let none = PlanRef::empty();
        assert_eq!(grid_step(none, false, false), 1.0);
        assert_eq!(grid_step(none, true, false), 10.0 / 25.4);
        assert_eq!(grid_step(none, false, true), 48.0);
        assert_eq!(grid_step(none, true, true), 1000.0 / 25.4);
        assert_eq!(scroll_distance(none, false), 12.0);
        assert_eq!(scroll_distance(none, true), 300.0 / 25.4);
        let prefs =
            json::Owned::from_bytes(br#"{"grid":0.00001,"displayGrid":99999,"scrollDistance":0}"#)
                .unwrap();
        assert_eq!(grid_step(prefs.view(), false, false), 0.001);
        assert_eq!(grid_step(prefs.view(), false, true), 12000.0);
        assert_eq!(scroll_distance(prefs.view(), true), 0.001);

        assert_eq!(pair(arrow_delta(37, 2.0)), (-2.0, 0.0));
        assert_eq!(pair(arrow_delta(38, 2.0)), (0.0, -2.0));
        assert_eq!(pair(arrow_delta(39, 2.0)), (2.0, 0.0));
        assert_eq!(pair(arrow_delta(40, 2.0)), (0.0, 2.0));
        assert_eq!(pair(arrow_delta(41, 2.0)), (0.0, 0.0));

        // A typed length runs along the drag, or east before it has one.
        assert_eq!(pair(typed_end(v(1.0, 1.0), v(1.0, 5.0), 10.0)), (1.0, 11.0));
        assert_eq!(pair(typed_end(v(1.0, 1.0), v(1.0, 1.0), 10.0)), (11.0, 1.0));
        assert_eq!(pair(entry_end(v(1.0, 1.0), v(1.2, 1.0))), (121.0, 1.0));
        assert_eq!(pair(entry_end(v(1.0, 1.0), v(9.0, 1.0))), (9.0, 1.0));
    }

    #[test]
    fn appended_points_follow_the_shape_of_the_item() {
        let (a, b) = (v(0.0, 0.0), v(10.0, 4.0));
        let points = |item: &json::Owned| -> Vec<(f64, f64)> {
            item.view()
                .field(c"pts")
                .children()
                .map(|p| pair(p.xy()))
                .collect()
        };

        let mut line = json::Owned::empty_object();
        append_points(line.edit(), a, b, false, false);
        assert_eq!(points(&line), [(0.0, 0.0), (10.0, 4.0)]);
        assert!(!line.view().has(c"closed"));

        // A second call replaces the points instead of adding to them.
        let mut area = line;
        append_points(area.edit(), a, b, true, false);
        assert_eq!(
            points(&area),
            [(0.0, 0.0), (10.0, 0.0), (10.0, 4.0), (0.0, 4.0)]
        );
        assert!(area.view().flag(c"closed"));
        // The box wins when both shapes are asked for.
        let mut both = json::Owned::empty_object();
        append_points(both.edit(), a, b, true, true);
        assert_eq!(points(&both), points(&area));

        // An arc bows a quarter of its chord to one side of the middle.
        let mut arc = json::Owned::empty_object();
        append_points(arc.edit(), a, b, false, true);
        assert_eq!(arc.view().field(c"pts").count(), 3);
        let bow = sub(arc.view().field(c"pts").at(1).xy(), v(5.0, 2.0));
        assert!((dist(bow, V::default()) - dist(a, b) * 0.25).abs() < 1e-9);
        let chord = sub(b, a);
        assert!((bow.x * chord.x + bow.y * chord.y).abs() < 1e-9);
        assert_eq!(points(&arc)[0], (0.0, 0.0));
        assert_eq!(points(&arc)[2], (10.0, 4.0));
        assert!(!arc.view().has(c"closed"));

        // A circle keeps only its center.
        let mut circle = json::Owned::from_bytes(br#"{"kind":"circle"}"#).unwrap();
        append_points(circle.edit(), a, b, false, false);
        assert_eq!(points(&circle), [(0.0, 0.0)]);
    }

    #[test]
    fn drawing_tools_add_complete_items_to_the_drawing() {
        let (a, b) = (v(0.0, 0.0), v(60.0, 40.0));
        assert!(drag_too_small(PATIO, a, v(0.5, 0.5)));
        assert!(!drag_too_small(STAIR, a, v(0.5, 0.5)));
        assert!(drag_too_small(ROOM, a, v(60.0, 0.5)));
        assert!(drag_too_small(DECK, a, v(0.5, 60.0)));
        assert!(!drag_too_small(ARROW, a, v(60.0, 0.5)));
        assert!(!drag_too_small(ROOM, a, b));
        assert_eq!(
            box_corners(a, b).map(pair),
            [(0.0, 0.0), (60.0, 0.0), (60.0, 40.0), (0.0, 40.0)]
        );
        assert_eq!((run_kind(COLD), run_kind(DUCT)), (c"cold", c"supply-duct"));

        let mut plan = json::Owned::from_bytes(br#"{"levels":[{"id":"L1"},{"id":"L2"}]}"#).unwrap();
        assert_eq!(floor_key(plan.view(), 1).as_c_str(), c"L2");
        assert_eq!(floor_key(plan.view(), 9).as_c_str(), c"");

        draw_surface(plan.edit(), 1, PATIO, a, b);
        draw_surface(plan.edit(), 1, DRIVE, a, b);
        draw_surface(plan.edit(), 1, SIDEWALK, a, b);
        draw_surface(plan.edit(), 1, DECK, a, b);
        let paved = plan.view().field(c"paved");
        assert_eq!(paved.count(), 3);
        let patio = paved.at(0);
        assert!(patio.is(c"kind", c"patio") && patio.is(c"shape", c"area"));
        assert!(patio.is(c"material", c"concrete") && patio.flag(c"closed"));
        assert_eq!((patio.num(c"width"), patio.num(c"thickness")), (48.0, 4.0));
        assert_eq!(patio.field(c"pts").count(), 4);
        assert!(!patio.has(c"levelId") && !patio.id().is_empty());
        let drive = paved.at(1);
        assert!(drive.is(c"kind", c"driveway") && drive.is(c"shape", c"line"));
        assert_eq!(
            (drive.num(c"width"), drive.field(c"pts").count()),
            (144.0, 2)
        );
        assert!(!drive.has(c"closed"));
        assert!(paved.at(2).is(c"kind", c"sidewalk"));
        assert_eq!(paved.at(2).num(c"width"), 48.0);
        let deck = plan.view().field(c"decks").at(0);
        assert!(deck.is(c"kind", c"deck") && deck.is(c"levelId", c"L2"));
        assert!(deck.flag(c"closed") && !deck.has(c"shape") && !deck.has(c"width"));

        draw_arrow(plan.edit(), 0, a, b);
        let arrow = plan.view().field(c"annotations").at(0);
        assert!(arrow.is(c"kind", c"arrow") && arrow.is(c"head", c"arrow"));
        assert!(arrow.is(c"levelId", c"L1"));
        assert_eq!(pair(arrow.field(c"pts").at(1).xy()), (60.0, 40.0));

        // A text note starts with stock wording and is filed in order.
        let note = text_draft(c"L1", v(3.0, 4.0));
        assert!(note.view().is(c"kind", c"text") && note.view().is(c"text", c"Text"));
        assert!(note.view().is(c"levelId", c"L1") && !note.view().id().is_empty());
        assert_eq!(pair(note.view().point(c"at")), (3.0, 4.0));
        assert_eq!(note.view().num(c"size"), 8.0);
        assert_eq!(add_annotation(plan.edit(), note), Some(1));
        assert!(plan.view().field(c"annotations").at(1).is(c"text", c"Text"));
        let mut bare = json::Owned::empty_object();
        assert_eq!(add_annotation(bare.edit(), text_draft(c"", a)), Some(0));
    }

    #[test]
    fn site_tools_prepare_the_terrain_before_adding_to_it() {
        let (a, b) = (v(0.0, 0.0), v(30.0, 40.0));
        let mut plan = json::Owned::empty_object();
        draw_site_boundary(plan.edit(), PlanRef::empty(), a, b);
        let edge = plan.view().field(c"terrain").field(c"perimeter");
        assert_eq!(edge.count(), 4);
        assert_eq!(pair(edge.at(1).xy()), (30.0, 0.0));

        draw_site_feature(plan.edit(), PlanRef::empty(), SITE_LINE, 12.0, a, b);
        draw_site_feature(plan.edit(), PlanRef::empty(), SITE_HILL, 30.0, a, b);
        draw_site_feature(plan.edit(), PlanRef::empty(), SITE_VALLEY, 18.0, a, b);
        let terrain = plan.view().field(c"terrain");
        // The outline drawn first is still there.
        assert_eq!(terrain.field(c"perimeter").count(), 4);
        let line = terrain.field(c"lines").at(0);
        assert_eq!((line.num(c"z"), line.field(c"pts").count()), (12.0, 2));
        assert!(!line.has(c"closed"));
        let hill = terrain.field(c"modifiers").at(0);
        assert!(hill.is(c"kind", c"hill"));
        assert_eq!((hill.num(c"height"), hill.num(c"r")), (30.0, 50.0));
        assert_eq!(pair(hill.point(c"c")), (0.0, 0.0));
        let valley = terrain.field(c"modifiers").at(1);
        assert!(valley.is(c"kind", c"valley"));
        assert_eq!(valley.num(c"height"), 18.0);
    }

    #[test]
    fn releasing_the_select_tool_picks_one_rule_in_order() {
        let plan = json::Owned::from_bytes(HOUSE).unwrap();
        let view = scene(&plan);
        let editor = fresh_editor(SELECT_TOOL);
        let (a, b) = (v(0.0, 0.0), v(20.0, 0.0));
        let step = |copying: bool| select_drag(&editor, &view, copying, a, b);

        assert_eq!(
            select_drag(&editor, &view, false, a, v(1.0, 0.0)),
            SelectDrag::Idle
        );
        assert_eq!(
            select_drag(&editor, &view, false, a, v(f64::NAN, 0.0)),
            SelectDrag::Idle
        );
        assert_eq!(step(false), SelectDrag::Region);
        editor.sel.set(stale());
        assert_eq!(step(false), SelectDrag::Stale);

        editor.sel.set(row(&plan, c"sunAngles", 0));
        assert_eq!(step(false), SelectDrag::Sun { own: true });
        editor.sel.set(row(&plan, c"cameras", 0));
        assert_eq!(step(false), SelectDrag::Camera);
        editor.sel.set(row(&plan, c"annotations", 0));
        assert_eq!(step(false), SelectDrag::Note);
        editor.sel.set(row(&plan, c"openings", 0));
        assert_eq!(step(false), SelectDrag::Opening);
        editor.sel.set(row(&plan, c"objects", 0));
        assert_eq!(step(false), SelectDrag::Body);

        editor.sel.set(row(&plan, c"walls", 0));
        assert_eq!(step(false), SelectDrag::Wall);
        editor.handle.set(GRIP_ROTATE);
        assert_eq!(step(false), SelectDrag::RotateWall);
        editor.handle.set(GRIP_ROTATE + 1);
        assert_eq!(step(false), SelectDrag::Shape);

        // A copy never takes the single item rules, and needs a mode.
        editor.handle.set(0);
        editor.sel.set(row(&plan, c"cameras", 0));
        assert_eq!(step(true), SelectDrag::Body);
        editor.copy_mode.set(MULTIPLE_COPY);
        assert_eq!(step(true), SelectDrag::Copy);
        editor.copy_mode.set(0);

        // With several items only the rotate grip and a plain move apply.
        editor.sel.set(row(&plan, c"walls", 0));
        assert!(editor.add_secondary(row(&plan, c"objects", 0)));
        assert_eq!(step(false), SelectDrag::Body);
        editor.handle.set(GRIP_ROTATE);
        assert_eq!(step(false), SelectDrag::RotateAll);
        editor.handle.set(GRIP_ROTATE + 1);
        assert_eq!(step(false), SelectDrag::Idle);
        editor.handle.set(0);
        editor.clear_selection();

        assert_eq!(Finish::when(true), Finish::Changed(true));
        assert_eq!(Finish::when(false), Finish::Nothing);
    }

    #[test]
    fn drags_edit_the_row_they_find_again_by_address() {
        let mut plan = json::Owned::from_bytes(HOUSE).unwrap();
        let sun = row(&plan, c"sunAngles", 0);
        assert!(drag_sun(plan.edit(), sun, v(0.0, 0.0), v(7.0, -2.0), 0));
        let moved = plan.view().field(c"sunAngles").at(0);
        assert_eq!(pair(moved.point(c"at")), (7.0, -2.0));
        assert_eq!(moved.num(c"length"), 100.0);

        // An address that is not in the list edits nothing.
        let stamp = plan.view().stamp(0);
        assert!(!drag_sun(plan.edit(), stale(), v(0.0, 0.0), v(7.0, 7.0), 0));
        assert!(!drag_opening(plan.edit(), 0, stale(), v(60.0, 0.0)));
        let drag = ShapeDrag {
            handle: GRIP_ROTATE + 1,
            start: v(0.0, 0.0),
            dest: v(1.0, 1.0),
            ctrl: false,
            shift: false,
            zoom: 1.0,
        };
        assert!(!drag_cad_shape(
            plan.edit(),
            PlanRef::empty(),
            PlanRef::empty(),
            stale(),
            drag,
        ));
        assert_eq!(plan.view().stamp(0), stamp);
    }

    #[test]
    fn a_finished_drag_drops_a_retired_selection() {
        let editor = fresh_editor(SELECT_TOOL);
        editor.sel.set(stale());
        editor.drag_copy.set(true);
        // SAFETY: this thread's editor has no document or windows. The
        // selection is an invalid address that may only be compared.
        unsafe { finish_line(v(0.0, 0.0), v(50.0, 0.0)) };
        assert!(editor.sel.get().is_null());
        assert!(!editor.drag_copy.get());

        // The helpers that hand out the selection never yield it either.
        editor.sel.set(stale());
        // SAFETY: as above.
        unsafe {
            assert!(live_selected(&editor).is_null());
            assert!(edit_selected(&editor, |_| ()).is_none());
            assert_eq!(editor.sel.get(), stale());
            assert!(checked_selection(&editor).is_null());
        }
        assert!(editor.sel.get().is_null());
        // With nothing selected the copy mode is left alone.
        editor.copy_mode.set(MULTIPLE_COPY);
        // SAFETY: as above.
        assert!(unsafe { checked_selection(&editor) }.is_null());
        assert_eq!(editor.copy_mode.get(), MULTIPLE_COPY);
        editor.copy_mode.set(0);
    }

    #[test]
    fn commands_do_nothing_off_the_editor_thread_and_survive_a_retired_selection() {
        let editor = fresh_editor(SELECT_TOOL);
        editor.sel.set(stale());
        editor.center.set(v(5.0, 5.0));
        // SAFETY: no test thread is the editor thread until it attaches,
        // so each entry returns before it reads anything.
        unsafe {
            edit_command(MIRROR);
            edit_command(37);
            edit_command(REVERSE_WALL);
            assert!(!translate(stale(), v(1.0, 0.0), 0, V::default()));
            place_at(v(1.0, 1.0));
        }
        assert_eq!(editor.sel.get(), stale());
        assert_eq!(pair(editor.center.get()), (5.0, 5.0));

        with_test_editor(|| {
            // A wall or door toggle skips a row it cannot find.
            // SAFETY: this thread's editor has no document or windows.
            // The selection is an invalid address that is only compared.
            unsafe { edit_command(REVERSE_WALL) };
            assert_eq!(editor.sel.get(), stale());
            // SAFETY: as above.
            unsafe { edit_command(MIRROR) };
            assert!(editor.sel.get().is_null());

            // With the selection gone an arrow key pans the view instead.
            editor.sel.set(stale());
            // SAFETY: as above.
            unsafe { edit_command(37) };
            assert!(editor.sel.get().is_null());
            assert_eq!(pair(editor.center.get()), (5.0 - 12.0, 5.0));
        });
        editor.center.set(V::default());
        editor.zoom_count.set(0);
    }

    #[test]
    fn toggles_apply_only_to_the_rows_they_are_meant_for() {
        assert_eq!(toggle_key(REVERSE_WALL), c"reverseLayers");
        assert_eq!(toggle_key(ROOM_BOUNDARY), c"noRoomDef");
        assert_eq!(
            (toggle_key(HINGE), toggle_key(SWING)),
            (c"hingeAtB", c"swingRight")
        );

        let none = PlanRef::empty();
        let mut wall =
            json::Owned::from_bytes(br#"{"thickness":6,"a":{"x":0,"y":0},"b":{"x":9,"y":0}}"#)
                .unwrap();
        let profile = json::Owned::from_bytes(
            br#"{"thickness":6,"a":{"x":0,"y":0},"b":{"x":9,"y":0},"n":{"x":0,"y":1}}"#,
        )
        .unwrap();
        let mut door = json::Owned::from_bytes(
            br#"{"kind":"door","mulled":{"components":[{"kind":"door"},{"kind":"window"}]}}"#,
        )
        .unwrap();
        assert!(toggle_applies(ROOM_BOUNDARY, none, wall.view()));
        assert!(!toggle_applies(ROOM_BOUNDARY, none, profile.view()));
        assert!(!toggle_applies(ROOM_BOUNDARY, none, door.view()));
        assert_eq!(
            toggle_applies(REVERSE_WALL, none, wall.view()),
            wall_has_layers(none, wall.view())
        );
        assert!(!toggle_applies(REVERSE_WALL, none, profile.view()));
        assert!(toggle_applies(HINGE, none, door.view()));
        assert!(toggle_applies(SWING, none, door.view()));
        assert!(!toggle_applies(HINGE, none, wall.view()));
        // A retired row is an empty view, which nothing applies to.
        for command in [REVERSE_WALL, ROOM_BOUNDARY, HINGE, SWING] {
            assert!(!toggle_applies(command, none, none));
        }

        apply_toggle(ROOM_BOUNDARY, wall.edit());
        assert!(wall.view().flag(c"noRoomDef"));
        apply_toggle(ROOM_BOUNDARY, wall.edit());
        assert!(!wall.view().flag(c"noRoomDef"));
        apply_toggle(HINGE, door.edit());
        let parts = door.view().field(c"mulled").field(c"components");
        assert!(door.view().flag(c"hingeAtB") && parts.at(0).flag(c"hingeAtB"));
        assert!(!parts.at(1).has(c"hingeAtB"));

        let mut item = json::Owned::from_bytes(br#"{"catalogId":"sofa"}"#).unwrap();
        assert!(toggle_mirror(item.edit()) && item.view().flag(c"mirrored"));
        assert!(toggle_mirror(item.edit()) && !item.view().flag(c"mirrored"));
        assert!(!toggle_mirror(wall.edit()) && !wall.view().has(c"mirrored"));

        let mut plan =
            json::Owned::from_bytes(br#"{"layerSets":[{"id":"all"},{"id":"framing"}]}"#).unwrap();
        assert!(activate_layer_set(plan.edit(), 1));
        assert!(plan.view().is(c"activeLayerSet", c"framing"));
        assert!(!activate_layer_set(plan.edit(), 2));
        assert!(plan.view().is(c"activeLayerSet", c"framing"));
    }

    const VIEWS: &[u8] = br#"{"levels":[{"id":"L1"},{"id":"L2"}],"activeLayerSet":"placed",
        "layerSets":[{"id":"plain"},
        {"id":"placed","planPosition":{"levelId":"L2","cx":40,"cy":-7.5,"zoom":2}},
        {"id":"lost","planPosition":{"levelId":"gone","cx":1,"cy":1,"zoom":1}},
        {"id":"damaged","planPosition":{"levelId":"L2","cx":1,"zoom":0}}]}"#;

    #[test]
    fn a_plan_position_ignores_the_display_scale_and_rejects_damage() {
        let mut plan = json::Owned::from_bytes(VIEWS).unwrap();
        let editor = fresh_editor(SELECT_TOOL);
        editor.dpi.set(192);
        editor.level.set(1);
        editor.zoom.set(5.0);
        editor.center.set(v(3.0, 4.0));
        let position = PlanPosition::capture(&editor, plan.view()).unwrap();
        assert_eq!((position.level.as_c_str(), position.zoom), (c"L2", 2.5));
        position.store(plan.edit().field(c"layerSets").at(0));
        let sets = plan.view().field(c"layerSets");
        assert_eq!(PlanPosition::read(sets.at(0)), Some(position));
        assert!(PlanPosition::read(sets.at(3)).is_none());
        editor.level.set(9);
        assert!(PlanPosition::capture(&editor, plan.view()).is_none());
        editor.dpi.set(96);
        editor.level.set(0);
    }

    #[test]
    fn switching_a_connected_view_restores_it_and_records_the_old_zoom() {
        with_test_editor(|| {
            let mut plan = json::Owned::from_bytes(VIEWS).unwrap();
            let editor = fresh_editor(SELECT_TOOL);
            let doc = Document {
                plan: plan.as_mut_ptr(),
                ..editor.doc.get()
            };
            let _document = TemporaryCell::new(&editor.doc, doc);
            let camera = || (pair(editor.center.get()), editor.zoom.get());
            let switch = |plan: &mut json::Owned, index| {
                assert!(activate_layer_set(plan.edit(), index));
                PlanViewSwitch::capture(plan.view())
            };

            // A plain or damaged set leaves the view alone.
            for index in [0, 3] {
                // SAFETY: this thread owns the document and no view is held.
                unsafe { switch(&mut plan, index).finish() };
                assert_eq!((camera(), editor.level.get()), (((0.0, 0.0), 1.0), 0));
            }

            let placed = switch(&mut plan, 1);
            // SAFETY: as above.
            unsafe { placed.finish() };
            assert_eq!((camera(), editor.level.get()), (((40.0, -7.5), 2.0), 1));
            assert_eq!(editor.zoom_entries().len(), 1);
            assert!(editor.previous_zoom());
            assert_eq!(camera(), ((0.0, 0.0), 1.0));

            // Another drawing or another view retires the switch.
            let stale = switch(&mut plan, 1);
            editor.doc.set(Document {
                instance: doc.instance + 1,
                ..doc
            });
            // SAFETY: as above.
            unsafe { stale.finish() };
            editor.doc.set(doc);
            let stale = switch(&mut plan, 1);
            switch(&mut plan, 0);
            // SAFETY: as above.
            unsafe { stale.finish() };
            assert_eq!(camera(), ((0.0, 0.0), 1.0));

            // A missing floor has a position but no row to show.
            let lost = switch(&mut plan, 2);
            assert!(matches!(lost.target(plan.view()), Some((_, None))));
        });
        // The floor change made the temporary rooms of this plan current.
        // SAFETY: this thread's editor has no reader of them.
        unsafe { replace_editor_faces(&app(), None) };
        app().level.set(0);
    }

    #[test]
    fn toggling_the_selection_stores_addresses_without_reading_them() {
        let editor = fresh_editor(SELECT_TOOL);
        let [a, b] = [8, 16].map(std::ptr::without_provenance_mut::<Json>);
        editor.context_selection.set(true);
        // SAFETY: the addresses are only stored and compared.
        unsafe {
            assert!(!toggle_selection(null_mut()));
            assert!(!editor.context_selection.get());
            assert!(toggle_selection(a));
            assert!(toggle_selection(b));
            assert!(selected(a) && selected(b));
            assert_eq!(selection_count(), 2);
            assert!(toggle_selection(a));
        }
        assert_eq!((editor.sel.get(), selection_count()), (b, 1));
        editor.clear_selection();
    }

    #[test]
    fn stair_values_are_checked_before_they_reach_the_stair() {
        assert_eq!(stair_turn(c"LEFT"), Some(c"left"));
        assert_eq!(stair_turn(c"Right"), Some(c"right"));
        assert_eq!(stair_turn(c"up"), None);
        assert!(riser_count_valid(2.0) && riser_count_valid(512.0));
        assert!(!riser_count_valid(1.0) && !riser_count_valid(513.0));
        assert!(!riser_count_valid(12.5) && !riser_count_valid(f64::NAN));

        let mut form = PropertyForm::new(wide_str!("Stair"));
        let field = |target, key: &CStr, changed| PropertyField {
            target,
            key: key.to_owned(),
            label: vec![0],
            kind: REAL_VALUE,
            changed,
        };
        // Only a changed rise or riser count of the form itself is used.
        form.fields = vec![
            field(PropertyTarget::Temporary, c"risers", Some(14.0)),
            field(PropertyTarget::Temporary, c"rise", None),
            field(PropertyTarget::Temporary, c"length", Some(99.0)),
            field(PropertyTarget::Item, c"rise", Some(3.0)),
        ];
        let mut stair = json::Owned::from_bytes(br#"{"rise":7,"risers":12}"#).unwrap();
        let values = json::Owned::from_bytes(br#"{"turn":"LEFT"}"#).unwrap();
        assert!(apply_stair_values(stair.edit(), &form, values.view()));
        assert!(stair.view().is(c"turn", c"left"));
        assert_eq!(
            (stair.view().num(c"risers"), stair.view().num(c"rise")),
            (14.0, 7.0)
        );
        assert!(!stair.view().has(c"length"));

        // A turn that is neither side is refused and not written.
        let values = json::Owned::from_bytes(br#"{"turn":"up"}"#).unwrap();
        assert!(!apply_stair_values(stair.edit(), &form, values.view()));
        assert!(stair.view().is(c"turn", c"left"));
        let none = json::Owned::empty_object();
        form.fields[1].changed = Some(7.5);
        assert!(apply_stair_values(stair.edit(), &form, none.view()));
        assert_eq!(stair.view().num(c"rise"), 7.5);
    }
}
