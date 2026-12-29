use crate::*;
use std::{
    cell::{Cell, RefCell},
    collections::BTreeSet,
    ffi::{CStr, CString},
    rc::Rc,
};

const MAX_SECTION_POINTS: usize = 16_384;
const MAX_NOTES: usize = 4096;

thread_local! {
    static EDIT: SectionEdit = SectionEdit::default();
    static VERTICES: RefCell<Vec<V>> = const { RefCell::new(Vec::new()) };
}

#[derive(Default)]
struct SectionEdit {
    tool: Cell<i32>,
    gesture: Cell<Gesture>,
    generation: Cell<u64>,
    // Undo replaces all the rows. Keep the identifiers, never the rows.
    selection: RefCell<BTreeSet<CString>>,
}

#[derive(Clone, Copy, Default)]
enum Gesture {
    #[default]
    Idle,
    Text(Target),
    Line {
        target: Target,
        start: V,
        end: V,
        down: Option<V>,
    },
    Move {
        target: Target,
        down: V,
        shift: V,
    },
}

impl Gesture {
    fn target(self) -> Option<Target> {
        match self {
            Self::Idle => None,
            Self::Text(target) | Self::Line { target, .. } | Self::Move { target, .. } => {
                Some(target)
            }
        }
    }

    fn pressed(self) -> bool {
        matches!(
            self,
            Self::Text(_) | Self::Line { down: Some(_), .. } | Self::Move { .. }
        )
    }
}

impl SectionEdit {
    fn advance(&self) {
        self.generation.set(self.generation.get().wrapping_add(1));
        self.gesture.set(Gesture::Idle);
    }

    fn reset(&self) {
        self.advance();
        self.tool.set(0);
        self.selection.borrow_mut().clear();
    }

    fn highlight(&self, key: &CStr) {
        let mut selected = self.selection.borrow_mut();
        selected.clear();
        if !key.is_empty() {
            selected.insert(key.to_owned());
        }
    }

    fn toggle(&self, key: &CStr) {
        if key.is_empty() {
            return;
        }
        let mut selected = self.selection.borrow_mut();
        if !selected.remove(key) && selected.len() < MAX_NOTES {
            selected.insert(key.to_owned());
        }
    }

    fn picked(&self, notes: PlanRef<'_>) -> Option<i32> {
        let selected = self.selection.borrow();
        if selected.is_empty() {
            return None;
        }
        (0..notes.count()).find(|&i| selected.contains(notes.at(i).id()))
    }
}

#[derive(Clone, Copy)]
struct CutAxis {
    along: V,
    origin: V,
}

impl CutAxis {
    fn new(section: PlanRef<'_>, yaw: f64) -> Self {
        Self {
            along: v(cos(yaw), -sin(yaw)),
            origin: section.point(c"a"),
        }
    }
    fn project(self, p: V, height: f64) -> V {
        v(dot(sub(p, self.origin), self.along), height)
    }
}

#[derive(Clone, Copy)]
struct SectionTransform {
    center: V,
    origin: V,
    scale: f64,
}

impl SectionTransform {
    fn current(lens: PlanRef<'_>) -> Self {
        let axis = CutAxis::new(lens.field(c"section"), app().yaw.get());
        let width = f64::from(app().width.get());
        let height = f64::from(app().height.get());
        Self {
            center: axis.project(app().target.get(), app().eye.get()),
            origin: v(width * 0.5, height * 0.5),
            scale: fmax(1e-5, height / (1.04 * fmax(0.001, app().distance.get()))),
        }
    }
    fn local(self, pixel: V) -> V {
        add(
            self.center,
            mul(
                v(pixel.x - self.origin.x, self.origin.y - pixel.y),
                1. / self.scale,
            ),
        )
    }
    fn pixel(self, q: V) -> V {
        let delta = mul(sub(q, self.center), self.scale);
        v(self.origin.x + delta.x, self.origin.y - delta.y)
    }
}

#[no_mangle]
pub extern "C" fn section_mark_reset() {
    VERTICES.with_borrow_mut(Vec::clear);
}

pub(crate) fn mark_section_vertices(lens: PlanRef<'_>, yaw: f64, points: &[V3]) {
    let section = lens.field(c"section");
    if section.is_null() {
        return;
    }
    VERTICES.with_borrow_mut(|vertices| {
        let remaining = MAX_SECTION_POINTS.saturating_sub(vertices.len());
        if remaining > 0 {
            let axis = CutAxis::new(section, yaw);
            vertices.extend(
                points
                    .iter()
                    .take(remaining)
                    .map(|p| axis.project(v(p.x, p.z), p.y)),
            );
        }
    });
}

/// # Safety
/// Call while rendering with a readable active lens on the editor thread.
#[no_mangle]
pub unsafe extern "C" fn section_vertex(p: V3) {
    if editor_available() && !app().printing.get() {
        mark_section_vertices(
            unsafe { PlanRef::from_raw(app().lens.get()) },
            app().yaw.get(),
            &[p],
        );
    }
}

/// # Safety
/// The current lens is readable on the editor thread.
#[no_mangle]
pub unsafe extern "C" fn section_local(pixel: V) -> V {
    SectionTransform::current(unsafe { PlanRef::from_raw(app().lens.get()) }).local(pixel)
}

/// # Safety
/// The current lens is readable on the editor thread.
#[no_mangle]
pub unsafe extern "C" fn section_pixel(q: V) -> V {
    SectionTransform::current(unsafe { PlanRef::from_raw(app().lens.get()) }).pixel(q)
}

fn saved_camera<'a>(drawing: PlanRef<'a>, lens: PlanRef<'_>) -> PlanRef<'a> {
    if lens.id().is_empty() {
        PlanRef::empty()
    } else {
        drawing.field(c"cameras").find_id(lens.id())
    }
}

fn active<'a>(drawing: PlanRef<'a>, lens: PlanRef<'_>) -> Option<PlanRef<'a>> {
    if app().view.get() == PLAN_VIEW || app().printing.get() || !lens.has(c"section") {
        return None;
    }
    let camera = saved_camera(drawing, lens);
    camera.has(c"section").then_some(camera)
}

/// A modal loop, a tool change or a mouse capture message can replace
/// either the active view or the entire drawing. Resolve this token from
/// the current drawing after every such call before committing anything.
#[derive(Clone, Copy)]
struct Target {
    camera: DrawingRow,
    lens: *mut Json,
    window: *mut c_void,
    generation: u64,
}

impl Target {
    fn capture(edit: &SectionEdit, drawing: PlanRef<'_>, camera: PlanRef<'_>) -> Option<Self> {
        Some(Self {
            camera: DrawingRow::capture(drawing, c"cameras", camera.as_ptr().cast_mut())?,
            lens: app().lens.get(),
            window: app().gl.get(),
            generation: edit.generation.get(),
        })
    }

    fn owns(self, edit: &SectionEdit) -> bool {
        self.generation == edit.generation.get()
            && app().lens.get() == self.lens
            && app().gl.get() == self.window
    }

    fn locate(self, edit: &SectionEdit, drawing: PlanRef<'_>, lens: PlanRef<'_>) -> Option<i32> {
        if !self.owns(edit) {
            return None;
        }
        let i = self.camera.locate(drawing)?;
        let row = drawing.field(c"cameras").at(i);
        row.same_node(active(drawing, lens)?).then_some(i)
    }

    /// # Safety
    /// Only check live editor-owned roots, never the stored identities.
    unsafe fn current(self, edit: &SectionEdit) -> bool {
        let (drawing, lens) = unsafe {
            (
                PlanRef::from_raw(plan()),
                PlanRef::from_raw(app().lens.get()),
            )
        };
        self.locate(edit, drawing, lens).is_some()
    }

    /// # Safety
    /// The current drawing is editable on this thread. The operation
    /// must complete synchronously without invoking editor callbacks.
    unsafe fn apply<R>(
        self,
        edit: &SectionEdit,
        apply: impl FnOnce(PlanEdit<'_>) -> R,
    ) -> Option<R> {
        let index = {
            let (drawing, lens) = unsafe {
                (
                    PlanRef::from_raw(plan()),
                    PlanRef::from_raw(app().lens.get()),
                )
            };
            self.locate(edit, drawing, lens)?
        };
        let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
        Some(apply(drawing.field(c"cameras").at(index)))
    }
}

pub(crate) fn note_selected(drawing: PlanRef<'_>, lens: PlanRef<'_>) -> bool {
    EDIT.with(|edit| {
        !edit.selection.borrow().is_empty()
            && active(drawing, lens)
                .is_some_and(|camera| edit.picked(camera.field(c"notes")).is_some())
    })
}

/// # Safety
/// Read only the live drawing and lens on the editor thread.
#[no_mangle]
pub unsafe extern "C" fn section_selected() -> bool {
    if !editor_available() {
        return false;
    }
    unsafe {
        note_selected(
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(app().lens.get()),
        )
    }
}

/// # Safety
/// Read only the live drawing and lens on the editor thread.
#[no_mangle]
pub unsafe extern "C" fn section_tool() -> i32 {
    if !editor_available() {
        return 0;
    }
    let tool = EDIT.with(|edit| edit.tool.get());
    if tool == 0 {
        return 0;
    }
    let camera = unsafe {
        active(
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(app().lens.get()),
        )
    };
    if camera.is_some() {
        tool
    } else {
        0
    }
}

#[no_mangle]
pub extern "C" fn section_reset() {
    EDIT.with(SectionEdit::reset);
    section_mark_reset();
}

fn new_note(mut camera: PlanEdit<'_>, tool: i32, a: V, b: V, label: &CStr) -> Option<i32> {
    let notes = camera.view().field(c"notes");
    let index = notes.count();
    if !camera.view().has(c"section")
        || !matches!(notes.kind(), NIL | ARRAY)
        || index >= MAX_NOTES as i32
        || !(a.x + a.y + b.x + b.y).is_finite()
    {
        return None;
    }
    let kind = if tool == TEXT_TOOL {
        if label.is_empty() || label.to_bytes().len() > 4096 {
            return None;
        }
        c"text"
    } else {
        if dist(a, b) < 0.25 {
            return None;
        }
        if tool == DIMENSION {
            c"dim"
        } else {
            c"line"
        }
    };
    if notes.kind() == NIL {
        camera.replace(c"notes", json::Owned::empty_array());
    }
    let mut note = camera.append_entity(c"notes", None);
    if note.view().is_null() {
        return None;
    }
    note.set_text(c"kind", kind);
    note.set_point(c"a", a);
    if tool == TEXT_TOOL {
        note.set_text(c"text", label);
    } else {
        note.set_point(c"b", b);
    }
    Some(index)
}

/// # Safety
/// Lend an editable camera and a terminated label for text. Copy the
/// label first because it may refer to a field of the camera itself.
/// The returned note is owned by the camera.
#[no_mangle]
pub unsafe extern "C" fn section_note(
    cam: *mut Json,
    tool: i32,
    a: V,
    b: V,
    label: *mut i8,
) -> *mut Json {
    let label = if tool == TEXT_TOOL && !label.is_null() {
        unsafe { CStr::from_ptr(label) }.to_owned()
    } else {
        CString::default()
    };
    let mut camera = unsafe { PlanEdit::from_raw(cam) };
    let Some(index) = new_note(camera.reborrow(), tool, a, b, &label) else {
        return null_mut();
    };
    camera.field(c"notes").at(index).as_mut_ptr()
}

/// Text of a note as the drawing shows it, with macros worked out for an
/// elevation or a section.
pub(crate) fn note_shown(drawing: PlanRef<'_>, camera: PlanRef<'_>, note: PlanRef<'_>) -> CString {
    let text = note.text(c"text");
    if !text.to_bytes().contains(&b'%') {
        return text.to_owned();
    }
    let _view = view_labels::camera_view(drawing, camera).enter();
    let macros = drawing.settings().field(c"textMacros");
    expanded_with(drawing, camera.text(c"levelId"), text, macros)
}

fn plain_note(note: PlanRef<'_>) -> CString {
    note.text(c"text").to_owned()
}

/// Width and height of the text of a note.
fn text_extent(text: &CStr) -> V {
    let mut width = 1usize;
    let mut height = 8.;
    let mut count = 0;
    for ch in windows_units(text) {
        if ch == 10 {
            height += 9.6;
            count = 0;
        } else {
            count += 1;
            width = width.max(count);
        }
    }
    v(width as f64 * 4.48, height)
}

/// Boxes around the text notes, moved by `shift` along the view.
fn note_boxes(
    drawing: PlanRef<'_>,
    camera: PlanRef<'_>,
    notes: PlanRef<'_>,
    shift: V,
) -> Vec<FrameLabelBox> {
    notes
        .children()
        .take(MAX_NOTES)
        .filter(|note| note.is(c"kind", c"text"))
        .map(|note| {
            let size = text_extent(&note_shown(drawing, camera, note));
            FrameLabelBox {
                center: add(add(note.point(c"a"), shift), v(0., size.y * 0.5)),
                axis: v(1., 0.),
                half_width: size.x * 0.5,
                half_height: size.y * 0.5,
                wall: false,
            }
        })
        .collect()
}

fn hit_note(
    notes: PlanRef<'_>,
    q: V,
    mut tolerance: f64,
    shown: impl Fn(PlanRef<'_>) -> CString,
) -> Option<i32> {
    let mut best = None;
    for i in 0..notes.count() {
        let note = notes.at(i);
        let a = note.point(c"a");
        let b = note.point(c"b");
        let distance = if note.is(c"kind", c"text") {
            let size = text_extent(&shown(note));
            hypot(
                fmax(0., fabs(q.x - a.x) - size.x * 0.5),
                fmax(0., fabs(q.y - a.y - size.y * 0.5) - size.y * 0.5),
            )
        } else {
            let d = dist(q, closest(q, a, b));
            if note.is(c"kind", c"dim") {
                fmin(d, fmax(0., dist(mul(add(a, b), 0.5), q) - 6.))
            } else {
                d
            }
        };
        if distance <= tolerance {
            tolerance = distance;
            best = Some(i);
        }
    }
    best
}

/// # Safety
/// The camera is readable. A returned note belongs to that camera.
#[no_mangle]
pub unsafe extern "C" fn section_hit(cam: *mut Json, q: V, tolerance: f64) -> *mut Json {
    let notes = unsafe { PlanRef::from_raw(cam) }.field(c"notes");
    hit_note(notes, q, tolerance, plain_note)
        .map_or(null_mut(), |i| notes.at(i).as_ptr().cast_mut())
}

fn nearest(notes: PlanRef<'_>, q: V, scale: f64, align: Option<V>) -> V {
    let mut minimum = 10. / scale;
    let mut best = v(round(q.x), round(q.y));
    let mut consider = |point| {
        let distance = dist(q, point);
        if distance < minimum {
            best = point;
            minimum = distance;
        }
    };
    // The last vertex drawn wins a tie. No callback runs under the borrow.
    VERTICES.with_borrow(|points| points.iter().rev().copied().for_each(&mut consider));
    for note in notes.children() {
        consider(note.point(c"a"));
        if note.has(c"b") {
            consider(note.point(c"b"));
        }
    }
    if let Some(start) = align {
        let dx = fabs(best.x - start.x);
        let dy = fabs(best.y - start.y);
        if dy <= dx * 0.2 {
            best.y = start.y;
        } else if dx <= dy * 0.2 {
            best.x = start.x;
        }
    }
    best
}

/// # Safety
/// Run only on the thread that owns the editor and the capture window.
unsafe fn release_pointer(window: *mut c_void) {
    if !window.is_null() && unsafe { GetCapture() } == window {
        unsafe { ReleaseCapture() };
    }
}

/// # Safety
/// A tool may change the drawing or another tool while focus and capture
/// are being restored. Keep no live borrows into the drawing during that call.
#[no_mangle]
pub unsafe extern "C" fn section_escape() -> bool {
    if !editor_available() {
        return false;
    }
    let cancelled = EDIT.with(|edit| {
        if !matches!(edit.gesture.get(), Gesture::Idle) {
            edit.advance();
        } else if edit.tool.get() != 0 || !edit.selection.borrow().is_empty() {
            edit.reset();
        } else {
            return false;
        }
        true
    });
    if cancelled {
        unsafe {
            release_pointer(app().gl.get());
            update_ui();
            redraw();
        }
    }
    cancelled
}

/// # Safety
/// Called after a complete edit, with no active plan borrows.
unsafe fn modified() {
    unsafe { changed(true) };
    if unsafe {
        active(
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(app().lens.get()),
        )
    }
    .is_none()
    {
        section_reset();
    }
    unsafe {
        update_ui();
        redraw();
    }
}

fn move_picked(mut camera: PlanEdit<'_>, edit: &SectionEdit, delta: V) -> bool {
    let mut notes = camera.field(c"notes");
    let Some(index) = edit.picked(notes.view()) else {
        return false;
    };
    let mut note = notes.at(index);
    for key in [c"a", c"b"] {
        if key == c"a" || note.view().has(key) {
            note.set_point(key, add(note.view().point(key), delta));
        }
    }
    true
}

fn delete_picked(mut camera: PlanEdit<'_>, edit: &SectionEdit) {
    let selected = edit.selection.borrow();
    camera
        .field(c"notes")
        .retain_rows(|note| !selected.contains(note.id()));
    if camera.view().field(c"notes").count() == 0 {
        camera.unset(c"notes");
    }
}

/// # Safety
/// The editor's main window is a valid modal owner or null. The dialog
/// receives its own copy, even when editing an existing annotation.
unsafe fn input_text(initial: &CStr) -> Option<CString> {
    let mut draft = json::Owned::empty_object();
    draft.edit().set_text(c"kind", c"section-text");
    draft.edit().set_text(c"text", initial);
    if !unsafe { edit_note_text(app().main.get(), draft.as_mut_ptr(), false) } {
        return None;
    }
    Some(trimmed_name(draft.view().text(c"text")))
}

/// # Safety
/// The editor thread owns both the drawing and the modal dialog loop.
unsafe fn section_text(
    edit: &SectionEdit,
    target: Target,
    original: Option<(i32, CString)>,
    pos: V,
) {
    let initial = original.as_ref().map_or(c"", |(_, text)| text.as_c_str());
    let Some(text) = (unsafe { input_text(initial) }) else {
        return;
    };
    if text.as_c_str() == initial {
        return;
    }
    let key = unsafe {
        target.apply(edit, |mut camera| {
            let index = if let Some((index, _)) = original {
                camera.field(c"notes").at(index).set_text(c"text", &text);
                index
            } else {
                new_note(camera.reborrow(), TEXT_TOOL, pos, pos, &text)?
            };
            Some(camera.view().field(c"notes").at(index).id().to_owned())
        })
    }
    .flatten();
    if let Some(key) = key {
        edit.highlight(&key);
        unsafe {
            select_one(null_mut());
            modified();
        }
    }
}

struct MeasureNote {
    initial: json::Owned,
    target: Target,
}

/// # Safety
/// The inspector dispatches this callback while its registration is live.
/// An expired registration cannot access the draft or the readout.
unsafe extern "C" fn section_measure(h: *mut c_void, changes: *mut Json, context: *mut c_void) {
    let Some(ui) = InspectorUpdate::for_edit(h, changes, context) else {
        return;
    };
    let Some(state) = InspectorContext::<MeasureNote>::lookup(context) else {
        return;
    };
    if !EDIT.with(|edit| unsafe { state.target.current(edit) }) {
        return;
    }
    let Some(draft) = ui.draft(state.initial.view()) else {
        return;
    };
    let n = length(draft.view().direction());
    ui.validation((n < 0.25).then_some(wide_str!(
        "Move the endpoints at least a quarter inch apart."
    )));
    let label = plan_length_text(unsafe { PlanRef::from_raw(plan()) }, n);
    if let Ok(text) = CString::new(label.as_bytes()) {
        ui.readout(c"_length", &text);
    }
}

fn note_fields(label: bool) -> InspectorFields {
    let mut fields = InspectorFields::default();
    let page = wide_str!("Position");
    let coords: [(&CStr, &[u16]); 4] = [
        (c"a.x", wide_str!("Start X")),
        (c"a.y", wide_str!("Start elevation")),
        (c"b.x", wide_str!("End X")),
        (c"b.y", wide_str!("End elevation")),
    ];
    for (key, caption) in coords.into_iter().take(if label { 2 } else { 4 }) {
        fields
            .add(page, key, caption, DISTANCE)
            .range(0., -1e7, 1e7);
    }
    if label {
        fields.add(page, c"_edit", wide_str!("Edit text after OK"), CHECK_BOX);
    } else {
        fields
            .add(page, c"_length", wide_str!("Length"), READ_FIELD)
            .options(c"");
    }
    fields
}

/// # Safety
/// Called from the editor with a private copy of the note. Each modal
/// boundary is followed by a fresh check of the view and saved camera.
unsafe fn note_properties(edit: &SectionEdit, target: Target, index: i32, mut draft: json::Owned) {
    let initial_stamp = draft.view().stamp(0);
    let label = draft.view().is(c"kind", c"text");
    let mut fields = note_fields(label);
    let title = wide_str!("Section Annotation");
    let accepted = if label {
        unsafe { fields.edit(title, &mut draft) }
    } else {
        let Some(initial) = draft.view().duplicate() else {
            return;
        };
        let Some(ticket) = InspectorContext::register(Rc::new(MeasureNote { initial, target }))
        else {
            return;
        };
        let ui = Inspector {
            context: ticket.token(),
            on_edit: Some(section_measure),
            ..Inspector::default()
        };
        unsafe { fields.edit_using(title, &mut draft, ui) }
    };
    if !accepted || !unsafe { target.current(edit) } {
        return;
    }
    if label && draft.view().flag(c"_edit") {
        let Some(text) = (unsafe { input_text(draft.view().text(c"text")) }) else {
            return;
        };
        draft.edit().set_text(c"text", &text);
    }
    draft.edit().unset(c"_edit");
    if draft.view().stamp(0) == initial_stamp {
        return;
    }
    if unsafe {
        target.apply(edit, |mut camera| {
            camera.field(c"notes").at(index).merge(draft)
        })
    }
    .is_some()
    {
        unsafe { modified() };
    }
}

/// # Safety
/// Run on the editor thread with the active drawing, lens and window.
#[no_mangle]
pub unsafe extern "C" fn section_command(cmd: i32) -> bool {
    if !editor_available() {
        return false;
    }
    EDIT.with(|edit| unsafe { command(edit, cmd) })
}

/// # Safety
/// The drawing and lens are live at entry. Reacquire them after any
/// command or Windows message that can dispatch another edit.
unsafe fn command(edit: &SectionEdit, cmd: i32) -> bool {
    let (drawing, lens) = unsafe {
        (
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(app().lens.get()),
        )
    };
    let Some(camera) = active(drawing, lens) else {
        return false;
    };
    if cmd == SELECT_TOOL {
        edit.advance();
        edit.tool.set(0);
        return false;
    }
    if matches!(cmd, DELETE_ITEM | SPEC) {
        let notes = camera.field(c"notes");
        let Some(index) = edit.picked(notes) else {
            return false;
        };
        edit.advance();
        let Some(target) = Target::capture(edit, drawing, camera) else {
            return false;
        };
        if cmd == DELETE_ITEM {
            if unsafe { target.apply(edit, |camera| delete_picked(camera, edit)) }.is_some() {
                edit.selection.borrow_mut().clear();
                unsafe { modified() };
            }
        } else if edit.selection.borrow().len() != 1 {
            unsafe {
                notice(wide_ptr!("Select one annotation to edit its position."));
            }
        } else if let Some(draft) = notes.at(index).duplicate() {
            unsafe { note_properties(edit, target, index, draft) };
        }
        return true;
    }
    let tool = match cmd {
        DIMENSION | DIM_END => DIMENSION,
        TEXT_TOOL | NOTE_CALLOUT | NOTE_LABEL => TEXT_TOOL,
        LINE_TOOL | CAD_POLY => LINE_TOOL,
        _ => return false,
    };
    edit.advance();
    let Some(target) = Target::capture(edit, drawing, camera) else {
        return false;
    };
    unsafe { set_tool(SELECT_TOOL) };
    if unsafe { target.current(edit) } {
        edit.tool.set(tool);
        edit.highlight(c"");
        unsafe {
            update_ui();
            redraw();
        }
    }
    true
}

/// WM_CAPTURECHANGED, WM_CANCELMODE and focus loss cancel a held drag.
/// A deliberate release first takes the gesture out of the editor, so
/// the nested capture notification cannot cancel a completed click.
pub fn section_capture_lost(window: *mut c_void) -> bool {
    EDIT.with(|edit| {
        let gesture = edit.gesture.get();
        if gesture.pressed() && gesture.target().is_some_and(|t| t.window == window) {
            edit.advance();
            return true;
        }
        false
    })
}

fn ready() -> bool {
    app().tool.get() == SELECT_TOOL
        && app().click_nav.get() == 0
        && !solar_drag(app().mouse_nav.get())
}

/// # Safety
/// The window belongs to the current editor. SetCapture may invoke
/// another handler before returning, including one that cancels us.
unsafe fn begin(edit: &SectionEdit, gesture: Gesture) {
    let Some(target) = gesture.target() else {
        return;
    };
    edit.gesture.set(gesture);
    if target.window.is_null() {
        return;
    }
    unsafe { SetCapture(target.window) };
    if edit.generation.get() != target.generation || !edit.gesture.get().pressed() {
        return;
    }
    if !ready() || unsafe { GetCapture() } != target.window || !unsafe { target.current(edit) } {
        edit.advance();
        unsafe { release_pointer(target.window) };
    }
}

/// # Safety
/// The caller owns the editor drawing. Validate the saved target before
/// editing. Do not retain the inserted row through notification.
unsafe fn finish_line(edit: &SectionEdit, target: Target, start: V, end: V) {
    edit.gesture.set(Gesture::Idle);
    let key = unsafe {
        target.apply(edit, |mut camera| {
            let i = new_note(camera.reborrow(), edit.tool.get(), start, end, c"")?;
            Some(camera.view().field(c"notes").at(i).id().to_owned())
        })
    }
    .flatten();
    if let Some(key) = key {
        edit.highlight(&key);
        unsafe {
            select_one(null_mut());
            modified();
        }
    }
}

fn drag_preview(edit: &SectionEdit, notes: PlanRef<'_>, q: V, scale: f64, free: bool) -> bool {
    match edit.gesture.get() {
        Gesture::Move { target, down, .. } => {
            let delta = sub(q, down);
            let shift = if length(delta) * scale >= 3. {
                v(round(delta.x), round(delta.y))
            } else {
                V::default()
            };
            edit.gesture.set(Gesture::Move {
                target,
                down,
                shift,
            });
        }
        Gesture::Line {
            target,
            start,
            down,
            ..
        } => {
            let end = nearest(notes, q, scale, (!free).then_some(start));
            edit.gesture.set(Gesture::Line {
                target,
                start,
                end,
                down,
            });
        }
        _ => return false,
    }
    true
}

/// # Safety
/// Run on the editor thread with access to its capture window. The
/// release can dispatch commands, including a change of drawing.
unsafe fn end_pointer(edit: &SectionEdit, pixel: V, free: bool) -> bool {
    if !edit.gesture.get().pressed() {
        return false;
    }
    let gesture = edit.gesture.take();
    let Some(target) = gesture.target() else {
        return false;
    };
    unsafe { release_pointer(target.window) };
    if !ready() {
        return true;
    }
    let (drawing, lens) = unsafe {
        (
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(app().lens.get()),
        )
    };
    let Some(index) = target.locate(edit, drawing, lens) else {
        return true;
    };
    let notes = drawing.field(c"cameras").at(index).field(c"notes");
    let view = SectionTransform::current(lens);
    let q = view.local(pixel);
    match gesture {
        Gesture::Move { shift, .. } => {
            if length(shift) > 0.01
                && unsafe { target.apply(edit, |camera| move_picked(camera, edit, shift)) }
                    == Some(true)
            {
                unsafe { modified() };
            }
        }
        Gesture::Text(_) => {
            let position = nearest(notes, q, view.scale, None);
            unsafe { section_text(edit, target, None, position) };
        }
        Gesture::Line {
            start,
            end,
            down: Some(down),
            ..
        } => {
            if dist(down, q) * view.scale >= 4. {
                let last = nearest(notes, q, view.scale, (!free).then_some(start));
                unsafe { finish_line(edit, target, start, last) };
            } else {
                // A short click leaves the first end in place for the
                // second click, but no longer owns mouse capture.
                edit.gesture.set(Gesture::Line {
                    target,
                    start,
                    end,
                    down: None,
                });
            }
        }
        _ => (),
    }
    true
}

/// # Safety
/// Handle a pointer message on the active editor thread. All tree reads
/// end before dispatching a dialog, capture change or UI notification.
unsafe fn pointer(edit: &SectionEdit, msg: u32, keys: u64, pixel: V) -> bool {
    let free = keys & 4 != 0;
    if msg == 514 {
        return unsafe { end_pointer(edit, pixel, free) };
    }
    if !ready() {
        return false;
    }
    let (drawing, lens) = unsafe {
        (
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(app().lens.get()),
        )
    };
    let Some(camera) = active(drawing, lens) else {
        return false;
    };
    let view = SectionTransform::current(lens);
    let notes = camera.field(c"notes");
    let q = view.local(pixel);
    let tool = edit.tool.get();
    match msg {
        516 if tool != 0 => return unsafe { section_escape() },
        512 => {
            if !drag_preview(edit, notes, q, view.scale, free) {
                return false;
            }
            unsafe { redraw() };
            return true;
        }
        515 if tool != 0 => return true,
        513 | 515 => (),
        _ => return false,
    }
    if let Gesture::Line { target, start, .. } = edit.gesture.get() {
        let end = nearest(notes, q, view.scale, (!free).then_some(start));
        unsafe { finish_line(edit, target, start, end) };
        return true;
    }
    edit.advance();
    let Some(target) = Target::capture(edit, drawing, camera) else {
        return false;
    };
    if tool == TEXT_TOOL {
        unsafe { begin(edit, Gesture::Text(target)) };
        return true;
    }
    if tool != 0 {
        let start = nearest(notes, q, view.scale, None);
        unsafe {
            begin(
                edit,
                Gesture::Line {
                    target,
                    start,
                    end: start,
                    down: Some(q),
                },
            )
        };
        return true;
    }
    let shown = |note: PlanRef<'_>| note_shown(drawing, camera, note);
    let Some(index) = hit_note(notes, q, 6. / view.scale, shown) else {
        if !edit.selection.borrow().is_empty() {
            edit.highlight(c"");
            unsafe {
                update_ui();
                redraw();
            }
        }
        return false;
    };
    let hit = notes.at(index);
    if keys & (4 | 8) != 0 {
        edit.toggle(hit.id());
        unsafe {
            select_one(null_mut());
            update_ui();
            redraw();
        }
        return true;
    }
    edit.highlight(hit.id());
    let draft = if msg == 515 { hit.duplicate() } else { None };
    unsafe {
        select_one(null_mut());
        update_ui();
        redraw();
    }
    if !ready() || !unsafe { target.current(edit) } {
        return true;
    }
    if let Some(note) = draft {
        if note.view().is(c"kind", c"text") {
            let pos = note.view().point(c"a");
            let text = note.view().text(c"text").to_owned();
            unsafe { section_text(edit, target, Some((index, text)), pos) };
        } else {
            unsafe { note_properties(edit, target, index, note) };
        }
    } else {
        unsafe {
            begin(
                edit,
                Gesture::Move {
                    target,
                    down: q,
                    shift: V::default(),
                },
            )
        };
    }
    true
}

/// # Safety
/// Run on the owning editor thread with the active drawing and lens
/// available to the pointer dispatcher.
#[no_mangle]
pub unsafe extern "C" fn section_pointer(msg: u32, keys: u64, pixel: V) -> bool {
    if !editor_available() {
        return false;
    }
    EDIT.with(|edit| unsafe { pointer(edit, msg, keys, pixel) })
}

fn coord(n: f64) -> i32 {
    clamp(round(n), -8_000_000., 8_000_000.) as i32
}
fn pixel_point(p: V) -> tagPOINT {
    tagPOINT {
        x: coord(p.x),
        y: coord(p.y),
    }
}

fn print_text(
    canvas: &mut SurfaceDrawing<'_>,
    mut q: V,
    text: &CStr,
    height: f64,
    mut angle: f64,
    ink: u32,
) {
    let mut buf = [0u16; 4097];
    write_wide(&mut buf, text);
    let lines = wide_content(&buf);
    if lines.is_empty() {
        return;
    }
    let pi = std::f64::consts::PI;
    if angle > pi / 2. {
        angle -= pi;
    }
    if angle < -pi / 2. {
        angle += pi;
    }
    let rotation = coord(-angle * 1800. / pi);
    let size = coord(clamp(height, 6., 1024.));
    let Some(font) = UiFont::new(-size, rotation, 400, false, false, 4) else {
        return;
    };
    let Some(mut run) = canvas.text(&font) else {
        return;
    };
    run.style(ink, 6 | 24, None);
    for line in lines.rsplit(|&unit| unit == 10) {
        let line = line.strip_suffix(&[13]).unwrap_or(line);
        if !line.is_empty() {
            run.draw(pixel_point(q), line);
        }
        q.y -= height * 1.2;
    }
}

struct MarkCanvas<'a, 'dc> {
    canvas: &'a mut SurfaceDrawing<'dc>,
    drawing: PlanRef<'a>,
    camera: PlanRef<'a>,
    view: SectionTransform,
}

impl MarkCanvas<'_, '_> {
    fn draw(&mut self, tool: i32, a: V, b: V, text: &CStr, ink: u32) {
        let start = self.view.pixel(a);
        let end = self.view.pixel(b);
        let ink = if ink == 0 { 0x010101 } else { ink };
        let scale = self.view.scale;
        if tool == TEXT_TOOL {
            print_text(self.canvas, start, text, 8. * scale, 0., ink);
            return;
        }
        let d = unit(sub(end, start));
        let Some(pen) = Pen::solid(coord(clamp(0.65 * scale, 1., 10.)), ink) else {
            return;
        };
        {
            let Some(stroke) = self.canvas.pen(&pen) else {
                return;
            };
            stroke.line(&[pixel_point(start), pixel_point(end)]);
            if tool != DIMENSION {
                return;
            }
            let tick = mul(
                rotate(d, -std::f64::consts::FRAC_PI_4),
                fmax(3., scale * 4.),
            );
            for p in [start, end] {
                stroke.line(&[pixel_point(sub(p, tick)), pixel_point(add(p, tick))]);
            }
        }
        let label = plan_length_text(self.drawing, dist(a, b));
        let Ok(label) = CString::new(label.as_bytes()) else {
            return;
        };
        let mid = mul(add(start, end), 0.5);
        let side = if d.x >= 0. { -1. } else { 1. };
        let at = add(mid, mul(perp(d), side * fmax(3., scale * 1.5)));
        print_text(self.canvas, at, &label, 6. * scale, atan2(d.y, d.x), ink);
    }

    /// Automatic object labels, in the ink of the section notes. They stand
    /// on paper, since the materials behind them can be any color.
    fn labels(
        &mut self,
        labels: &[view_labels::ViewLabel],
        shift: V,
        palette: PlanPalette,
        output: bool,
    ) {
        let ink = if palette.dark { 0xf2f2f2 } else { 0x111111 };
        // Black would be left out of the overlay.
        let behind = palette.background.max(0x010101);
        let scale = self.view.scale;
        for label in labels {
            let height = label.size * scale;
            if !output && height < view_labels::LEAST_PIXELS {
                continue;
            }
            if let Some(ends) = label.lead {
                let [a, b] = ends.map(|p| pixel_point(self.view.pixel(add(p, shift))));
                if let Some(pen) = Pen::solid(coord(clamp(0.4 * scale, 1., 6.)), ink) {
                    if let Some(stroke) = self.canvas.pen(&pen) {
                        stroke.line(&[a, b]);
                    }
                }
            }
            for (at, line) in label.rows(-1.) {
                let mut at = self.view.pixel(add(at, shift));
                let half = mul(v(paper_width(line, false, false) + 0.3, 1.25), height * 0.5);
                let [a, b] = [sub(at, half), add(at, half)].map(pixel_point);
                let row = tagRECT {
                    left: a.x,
                    top: a.y,
                    right: b.x,
                    bottom: b.y,
                };
                if !line.is_empty() {
                    self.canvas.fill(row, behind);
                }
                // Text stands on its base line.
                at.y += height * 0.35;
                print_text(self.canvas, at, line, height, 0., ink);
            }
        }
    }

    fn paint(
        &mut self,
        notes: PlanRef<'_>,
        edit: &SectionEdit,
        printing: bool,
        palette: PlanPalette,
    ) {
        let ink = if palette.dark { 0xf2f2f2 } else { 0x111111 };
        let gesture = edit.gesture.get();
        let offset = match gesture {
            Gesture::Move { shift, .. } => shift,
            _ => V::default(),
        };
        for note in notes.children() {
            let selected = !printing && edit.selection.borrow().contains(note.id());
            let shift = if selected { offset } else { V::default() };
            let tool = match note.text(c"kind").to_bytes() {
                b"text" => TEXT_TOOL,
                b"dim" => DIMENSION,
                _ => LINE_TOOL,
            };
            self.draw(
                tool,
                add(note.point(c"a"), shift),
                add(note.point(c"b"), shift),
                &note_shown(self.drawing, self.camera, note),
                if selected { palette.line } else { ink },
            );
        }
        if !printing {
            if let Gesture::Line { start, end, .. } = gesture {
                self.draw(edit.tool.get(), start, end, c"", palette.line);
            }
        }
    }
}

/// # Safety
/// The frame owns the active lens, drawing, preferences and GL context
/// on this thread. The bitmap stays private until all GDI objects have
/// been deselected and its drawing surface is closed.
#[no_mangle]
pub unsafe extern "C" fn section_overlay() {
    if !editor_available() {
        return;
    }
    let (width, height) = (app().width.get(), app().height.get());
    let limit = if app().image_output.get() {
        8192 * 8192
    } else {
        16_777_216
    };
    if !gl::pixel_count(width, height).is_some_and(|n| n <= limit) {
        return;
    }
    let lens = unsafe { PlanRef::from_raw(app().lens.get()) };
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let cam = saved_camera(drawing, lens);
    let camera = if cam.is_null() { lens } else { cam };
    // Only a view with a section line has notes, but any level view that is
    // drawn to scale can have automatic labels.
    let notes = if lens.has(c"section") {
        camera.field(c"notes")
    } else {
        PlanRef::empty()
    };
    let yaw = app().yaw.get();
    let axis = CutAxis::new(lens.field(c"section"), yaw);
    // A preview of one object has no labels, and neither does a tilted view
    // or a framing view, which leaves out walls and openings.
    let flat = app().preview_hosts.get().is_null()
        && app().view.get() != FRAME_VIEW
        && fabs(app().pitch.get()) < 1e-3
        && unsafe { orthographic_view() };
    // The view shows labels from the start of the section line.
    let shift = v(-dot(axis.origin, axis.along), 0.);
    let labels = if flat && view_labels::shows_sight_labels(drawing) {
        let taken = note_boxes(drawing, camera, notes, mul(shift, -1.));
        unsafe { view_labels::live_labels(drawing, lens, axis.along, &taken) }
    } else {
        Rc::default()
    };
    let printing = app().printing.get();
    let preview = !printing && lens.has(c"section") && EDIT.with(|edit| matches!(edit.gesture.get(), Gesture::Line { .. }));
    if notes.count() == 0 && labels.is_empty() && !preview {
        return;
    }
    let Some(mut surface) = MemorySurface::dib(width, height) else {
        return;
    };
    {
        let Some(mut canvas) = surface.drawing() else {
            return;
        };
        canvas.transparent();
        let prefs = if printing {
            PlanRef::empty()
        } else {
            unsafe { PlanRef::from_raw(app().prefs.get()) }
        };
        let palette = plan_palette(prefs);
        let mut marks = MarkCanvas {
            canvas: &mut canvas,
            drawing,
            camera,
            view: SectionTransform::current(lens),
        };
        let output = printing || app().image_output.get();
        marks.labels(&labels, shift, palette, output);
        EDIT.with(|edit| marks.paint(notes, edit, printing, palette));
    }
    let mut bitmap = surface.finish();
    // SAFETY: the private DC has released the bitmap.
    if let Some(pixels) = unsafe { bitmap.pixels_mut() } {
        overlay_image(pixels, width, height, 0, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn section() -> json::Owned {
        json::Owned::from_bytes(br#"{"section":{"a":{"x":0,"y":0},"b":{"x":100,"y":0}}}"#).unwrap()
    }

    #[test]
    fn note_creation_checks_limits_before_touching_the_camera() {
        let mut camera = section();
        let a = v(0., 0.);
        let label = CString::new(vec![b'x'; 4097]).unwrap();
        assert!(new_note(camera.edit(), TEXT_TOOL, a, a, &label).is_none());
        assert!(new_note(camera.edit(), TEXT_TOOL, a, a, c"").is_none());
        assert!(new_note(camera.edit(), LINE_TOOL, a, v(0.24, 0.), c"").is_none());
        assert!(new_note(camera.edit(), DIMENSION, a, v(f64::NAN, 0.), c"").is_none());
        assert!(!camera.view().has(c"notes"));
        assert_eq!(
            new_note(camera.edit(), TEXT_TOOL, a, a, &label.as_c_str()[1..]),
            Some(0)
        );
        assert_eq!(
            new_note(camera.edit(), DIMENSION, a, v(0.25, 0.), c""),
            Some(1)
        );
        camera.edit().set_text(c"notes", c"wrong type");
        assert!(new_note(camera.edit(), LINE_TOOL, a, v(10., 0.), c"").is_none());
        assert!(camera.view().is(c"notes", c"wrong type"));
    }

    #[test]
    fn selection_follows_ids_after_reordering_and_clears_the_last_note() {
        let mut camera = section();
        let edit = SectionEdit::default();
        for (i, key) in [c"b", c"a", c"c"].into_iter().enumerate() {
            let index =
                new_note(camera.edit(), TEXT_TOOL, v(i as f64, 0.), V::default(), key).unwrap();
            camera.edit().field(c"notes").at(index).set_text(c"id", key);
        }
        edit.toggle(c"c");
        edit.toggle(c"a");
        edit.toggle(c"b");
        edit.toggle(c"a");
        edit.toggle(c"");
        assert_eq!(edit.selection.borrow().len(), 2);
        let mut restored = camera.view().duplicate().unwrap();
        restored.edit().field(c"notes").reverse_rows();
        std::mem::drop(camera);
        assert_eq!(edit.picked(restored.view().field(c"notes")), Some(0));
        delete_picked(restored.edit(), &edit);
        assert_eq!(restored.view().field(c"notes").count(), 1);
        assert_eq!(restored.view().field(c"notes").at(0).id(), c"a");
        assert_eq!(edit.picked(restored.view().field(c"notes")), None);
        edit.highlight(c"a");
        delete_picked(restored.edit(), &edit);
        assert!(!restored.view().has(c"notes"));
    }

    #[test]
    fn hit_width_counts_utf16_units_and_the_last_tied_note_wins() {
        let mut camera = section();
        for i in 0..2 {
            assert_eq!(
                new_note(
                    camera.edit(),
                    TEXT_TOOL,
                    V::default(),
                    V::default(),
                    c"\xF0\x9F\x8C\x90\nX"
                ),
                Some(i)
            );
        }
        let notes = camera.view().field(c"notes");
        assert_eq!(hit_note(notes, v(4.45, 17.5), 0., plain_note), Some(1));
        assert_eq!(hit_note(notes, v(4.5, 17.5), 0., plain_note), None);
        assert_eq!(hit_note(notes, v(0., 17.65), 0., plain_note), None);
        assert_eq!(hit_note(notes, v(0., 10.), -1., plain_note), None);
    }

    #[test]
    fn projection_and_snapping_use_bounded_owned_vertices() {
        let camera = section();
        let transform = SectionTransform {
            center: v(12., 18.),
            origin: v(320., 180.),
            scale: 2.,
        };
        let p = v(5., 7.5);
        assert_eq!(dist(transform.local(transform.pixel(p)), p), 0.);
        section_mark_reset();
        let mut points = vec![
            V3 {
                x: 800.,
                y: 800.,
                z: 0.
            };
            MAX_SECTION_POINTS + 1
        ];
        points[MAX_SECTION_POINTS - 2] = V3 {
            x: -3.,
            y: 40.,
            z: 1.,
        };
        points[MAX_SECTION_POINTS - 1] = V3 {
            x: 3.,
            y: 40.,
            z: 1.,
        };
        points[MAX_SECTION_POINTS] = V3 {
            x: 0.,
            y: 40.,
            z: 1.,
        };
        mark_section_vertices(camera.view(), 0., &points);
        assert_eq!(VERTICES.with_borrow(Vec::len), MAX_SECTION_POINTS);
        let snapped = nearest(PlanRef::empty(), v(0., 40.), 2., Some(v(-35., 42.)));
        assert_eq!(dist(snapped, v(3., 42.)), 0.);
        section_mark_reset();
        assert_eq!(VERTICES.with_borrow(Vec::len), 0);
    }

    #[test]
    fn selection_cap_allows_removal_and_reuse() {
        let edit = SectionEdit::default();
        for n in 1..=MAX_NOTES {
            edit.toggle(&CString::new(n.to_string()).unwrap());
        }
        edit.toggle(c"extra");
        assert_eq!(edit.selection.borrow().len(), MAX_NOTES);
        assert!(!edit.selection.borrow().contains(c"extra"));
        edit.toggle(c"1");
        edit.toggle(c"extra");
        assert!(edit.selection.borrow().contains(c"extra"));
        edit.reset();
        assert!(edit.selection.borrow().is_empty());
    }
}
