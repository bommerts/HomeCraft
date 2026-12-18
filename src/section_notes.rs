use crate::*;
use std::{cell::Cell, rc::Rc};
#[derive(Default)]
struct SectionEdit {
    tool: Cell<i32>,
    began: Cell<bool>,
    pressed: Cell<bool>,
    moving: Cell<bool>,
    a: Cell<V>,
    b: Cell<V>,
    down: Cell<V>,
    shift: Cell<V>,
    selection: Cell<*mut Json>,
}

thread_local! {
    static EDIT: Rc<SectionEdit> = Rc::default();
}

thread_local! {
    static VERTICES: std::cell::RefCell<Vec<V>> = const {std::cell::RefCell::new(Vec::new())};
}
const MAX_SECTION_POINTS: usize = 16_384;

#[no_mangle]
pub extern "C" fn section_mark_reset() {
    VERTICES.with_borrow_mut(Vec::clear);
}

unsafe fn scale_y() -> f64 {
    return fmax(
        1e-05f64,
        (app().height.get() as f64) / (1.04f64 * fmax(0.001f64, app().distance.get())),
    );
}

unsafe fn on_cut(p: V, z: f64) -> V {
    let axis: V = v(cos(app().yaw.get()), -sin(app().yaw.get()));
    let origin: V = pt(
        get(app().lens.get(), c"section".as_ptr().cast_mut()),
        c"a".as_ptr().cast_mut(),
    );
    return v(dot(sub(p, origin), axis), z);
}

#[no_mangle]
pub unsafe extern "C" fn section_vertex(p: V3) {
    if !app().printing.get()
        && VERTICES.with_borrow(|v| v.len() < MAX_SECTION_POINTS)
        && !get(app().lens.get(), c"section".as_ptr().cast_mut()).is_null()
    {
        let point = on_cut(v(p.x, p.z), p.y);
        VERTICES.with_borrow_mut(|points| {
            if points.len() < MAX_SECTION_POINTS {
                points.push(point);
            }
        });
    }
}

#[no_mangle]
pub unsafe extern "C" fn section_local(pixel: V) -> V {
    let center: V = on_cut(app().target.get(), app().eye.get());
    return add(
        center,
        mul(
            v(
                pixel.x - (app().width.get() as f64) * 0.5f64,
                (app().height.get() as f64) * 0.5f64 - pixel.y,
            ),
            1.0f64 / scale_y(),
        ),
    );
}

#[no_mangle]
pub unsafe extern "C" fn section_pixel(q: V) -> V {
    let delta: V = mul(
        sub(q, on_cut(app().target.get(), app().eye.get())),
        scale_y(),
    );
    return v(
        (app().width.get() as f64) * 0.5f64 + delta.x,
        (app().height.get() as f64) * 0.5f64 - delta.y,
    );
}

unsafe fn notes_for(cam: *mut Json) -> *mut Json {
    return get(cam, c"notes".as_ptr().cast_mut());
}

unsafe fn active() -> *mut Json {
    if app().view.get() == PLAN_VIEW
        || get(app().lens.get(), c"section".as_ptr().cast_mut()).is_null()
        || (app().printing.get() as i32) != 0
    {
        return null_mut::<Json>();
    }
    let c: *mut Json = current_camera();
    return if !get(c, c"section".as_ptr().cast_mut()).is_null() {
        c
    } else {
        null_mut::<Json>()
    };
}

// Undo can replace every note, so retain the selection by sorted ID.

unsafe fn clear_notes() {
    let edit = EDIT.with(Rc::clone);
    drop(edit.selection.get());
    edit.selection.set(null_mut::<Json>());
}

unsafe fn note_index(key: *mut i8) -> i32 {
    let edit = EDIT.with(Rc::clone);
    let mut lo: i32 = 0;
    let mut hi: i32 = count(edit.selection.get());
    while lo < hi {
        let k: i32 = (lo + hi) / 2;
        if strcmp(str(at(edit.selection.get(), k)), key) < 0 {
            lo = k + 1;
        } else {
            hi = k;
        }
    }
    return lo;
}

unsafe fn marked(o: *mut Json) -> bool {
    let edit = EDIT.with(Rc::clone);
    return count(edit.selection.get()) != 0
        && (*id(o) as i32) != 0
        && strcmp(str(at(edit.selection.get(), note_index(id(o)))), id(o)) == 0;
}

unsafe fn toggle_note(o: *mut Json) {
    let edit = EDIT.with(Rc::clone);
    let key: *mut i8 = id(o);
    if (*key) == 0 {
        return;
    }
    let i: i32 = note_index(key);
    let n: i32 = count(edit.selection.get());
    if i < n && strcmp(str(at(edit.selection.get(), i)), key) == 0 {
        remove_at(edit.selection.get(), i);
        if n == 1 {
            clear_notes();
        }
        return;
    }
    if n >= 4096 {
        return;
    }
    if edit.selection.get().is_null() {
        edit.selection.set(node(ARRAY));
    }
    let entry: *mut Json = push(edit.selection.get(), string_value(key));
    let items: *mut *mut Json = (*edit.selection.get()).child;
    if i < n {
        memmove(
            items.offset(i as isize).offset(1isize) as *mut c_void,
            items.offset(i as isize) as *mut c_void,
            (((n - i) as usize) * size_of::<*mut Json>()),
        );
    }
    (*items.offset(i as isize)) = entry;
}

unsafe fn picked() -> *mut Json {
    let edit = EDIT.with(Rc::clone);
    if count(edit.selection.get()) == 0 {
        return null_mut::<Json>();
    }
    let notes: *mut Json = notes_for(active());
    {
        let mut i: i32 = 0;
        while i < count(notes) {
            if marked(at(notes, i)) {
                return at(notes, i);
            }
            i += 1;
        }
    }
    return null_mut::<Json>();
}

#[no_mangle]
pub unsafe extern "C" fn section_selected() -> bool {
    return (picked() != (null_mut::<c_void>() as *mut Json));
}

#[no_mangle]
pub unsafe extern "C" fn section_tool() -> i32 {
    let edit = EDIT.with(Rc::clone);
    return if !active().is_null() {
        edit.tool.get()
    } else {
        0
    };
}

#[no_mangle]
pub unsafe extern "C" fn section_reset() {
    let edit = EDIT.with(Rc::clone);
    edit.tool.set(0);
    edit.began.set({
        let value = {
            let value = false;
            edit.moving.set(value);
            value
        };
        edit.pressed.set(value);
        value
    });
    clear_notes();
    edit.shift.set(v(0.0f64, 0.0f64));
    VERTICES.with_borrow_mut(Vec::clear);
}

#[no_mangle]
pub unsafe extern "C" fn section_escape() -> bool {
    let edit = EDIT.with(Rc::clone);
    if edit.tool.get() == 0
        && !edit.began.get()
        && !edit.pressed.get()
        && !edit.moving.get()
        && count(edit.selection.get()) == 0
    {
        return false;
    }
    if (edit.began.get() as i32) != 0
        || (edit.moving.get() as i32) != 0
        || (edit.pressed.get() as i32) != 0
    {
        edit.began.set({
            let value = {
                let value = false;
                edit.pressed.set(value);
                value
            };
            edit.moving.set(value);
            value
        });
        edit.shift.set(v(0.0f64, 0.0f64));
    } else {
        edit.tool.set(0);
        clear_notes();
    }
    if !app().gl.get().is_null() && GetCapture() == app().gl.get() {
        ReleaseCapture();
    }
    update_ui();
    redraw();
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn section_note(
    cam: *mut Json,
    tool: i32,
    a: V,
    b: V,
    label: *mut i8,
) -> *mut Json {
    if (get(cam, c"section".as_ptr().cast_mut()).is_null()
        || count(notes_for(cam)) >= 4096
        || !(fpclassify(2, 1, -1i32, -2i32, 0, (a.x + a.y + b.x + b.y) as f64) <= 0))
    {
        return null_mut::<Json>();
    }
    if ((if tool == TEXT_TOOL {
        ((label.is_null() || (*label) == 0 || strlen(label) > 4096usize) as i32)
    } else {
        ((dist(a, b) < 0.25f64) as i32)
    }) != 0)
    {
        return null_mut::<Json>();
    }
    if ensure(cam, c"notes".as_ptr().cast_mut(), ARRAY).is_null() {
        return null_mut::<Json>();
    }
    let note: *mut Json = create(cam, c"notes".as_ptr().cast_mut(), null_mut::<i8>());
    setstr(
        note,
        c"kind".as_ptr().cast_mut(),
        if tool == TEXT_TOOL {
            c"text".as_ptr().cast_mut()
        } else {
            (if tool == DIMENSION {
                c"dim".as_ptr().cast_mut()
            } else {
                c"line".as_ptr().cast_mut()
            })
        },
    );
    setpt(note, c"a".as_ptr().cast_mut(), a);
    if tool == TEXT_TOOL {
        setstr(note, c"text".as_ptr().cast_mut(), label);
    } else {
        setpt(note, c"b".as_ptr().cast_mut(), b);
    }
    return note;
}

#[no_mangle]
pub unsafe extern "C" fn section_hit(cam: *mut Json, q: V, mut tolerance: f64) -> *mut Json {
    let notes: *mut Json = notes_for(cam);
    let mut best: *mut Json = null_mut::<Json>();
    {
        let mut i: i32 = 0;
        while i < count(notes) {
            {
                let o: *mut Json = at(notes, i);
                let a: V = pt(o, c"a".as_ptr().cast_mut());
                let b: V = pt(o, c"b".as_ptr().cast_mut());
                let mut d: f64 = dist(q, closest(q, a, b));
                if is(o, c"kind".as_ptr().cast_mut(), c"text".as_ptr().cast_mut()) {
                    let mut s: *mut i8 = text(o, c"text".as_ptr().cast_mut());
                    let mut width: f64 = 1.0f64;
                    let mut height: f64 = 8.0f64;
                    'cycle2: while (*s) != 0 {
                        let span: usize = strcspn(s, c"\n".as_ptr().cast_mut());
                        if span != 0 {
                            width = fmax(
                                width,
                                (MultiByteToWideChar(
                                    65001u32,
                                    0u32,
                                    s,
                                    span as i32,
                                    null_mut::<u16>(),
                                    0,
                                ) as f64),
                            );
                        }
                        {
                            let place = &raw mut s;
                            *place = (*place).offset(span as isize);
                            *place
                        };
                        if (*s) == 0 {
                            break 'cycle2;
                        }
                        s = s.add(1);
                        height += 9.6f64;
                    }
                    d = hypot(
                        fmax(0.0f64, fabs(q.x - a.x) - width * 2.24f64),
                        fmax(0.0f64, fabs(q.y - a.y - height * 0.5f64) - height * 0.5f64),
                    );
                } else if is(o, c"kind".as_ptr().cast_mut(), c"dim".as_ptr().cast_mut()) {
                    d = fmin(d, fmax(0.0f64, dist(mul(add(a, b), 0.5f64), q) - 6.0f64));
                }
                if d <= tolerance {
                    tolerance = d;
                    best = o;
                }
            }
            i += 1;
        }
    }
    return best;
}

unsafe fn nearest_point(cam: *mut Json, q: V, free_angle: bool) -> V {
    let edit = EDIT.with(Rc::clone);
    let mut minimum: f64 = 10.0f64 / scale_y();
    let mut best: V = v(round(q.x), round(q.y));
    let notes: *mut Json = notes_for(cam);
    let mut consider = |point| {
        let distance = dist(q, point);
        if distance < minimum {
            best = point;
            minimum = distance;
        }
    };
    // The last vertex drawn wins a tie. No native callbacks run with a borrow.
    VERTICES.with_borrow(|points| points.iter().rev().copied().for_each(&mut consider));
    for i in 0..count(notes) {
        let note = at(notes, i);
        consider(pt(note, c"a".as_ptr().cast_mut()));
        if !get(note, c"b".as_ptr().cast_mut()).is_null() {
            consider(pt(note, c"b".as_ptr().cast_mut()));
        }
    }
    if (edit.began.get() as i32) != 0 && !free_angle {
        let dx: f64 = fabs(best.x - edit.a.get().x);
        let dy: f64 = fabs(best.y - edit.a.get().y);
        if dy <= dx * 0.2f64 {
            best.y = edit.a.get().y;
        } else if dx <= dy * 0.2f64 {
            best.x = edit.a.get().x;
        }
    }
    return best;
}

unsafe fn highlight(o: *mut Json) {
    let edit = EDIT.with(Rc::clone);
    clear_notes();
    if !o.is_null() {
        toggle_note(o);
    }
    select_one(null_mut::<Json>());
    edit.shift.set(v(0.0f64, 0.0f64));
}

unsafe fn modified() {
    changed(true);
    if active().is_null() {
        section_reset();
    }
    update_ui();
    redraw();
}

unsafe fn input_section_text(note: *mut Json) -> bool {
    let draft: *mut Json = node(OBJECT);
    setstr(
        draft,
        c"kind".as_ptr().cast_mut(),
        c"section-text".as_ptr().cast_mut(),
    );
    setstr(
        draft,
        c"text".as_ptr().cast_mut(),
        text(note, c"text".as_ptr().cast_mut()),
    );
    let ok: bool = edit_note_text(app().main.get(), draft, false);
    if ok {
        setstr(
            note,
            c"text".as_ptr().cast_mut(),
            trim_field(draft, c"text".as_ptr().cast_mut()),
        );
    }
    drop(draft);
    return ok;
}

unsafe fn section_text(cam: *mut Json, original: *mut Json, pos: V) {
    let draft: *mut Json = if !original.is_null() {
        copy(original)
    } else {
        node(OBJECT)
    };
    if (input_section_text(draft) as i32) != 0
        && !(strcmp(
            text(draft, c"text".as_ptr().cast_mut()),
            text(original, c"text".as_ptr().cast_mut()),
        ) == 0)
    {
        let mut note: *mut Json = original;
        if original.is_null() {
            note = section_note(
                cam,
                TEXT_TOOL,
                pos,
                pos,
                text(draft, c"text".as_ptr().cast_mut()),
            );
        } else {
            setstr(
                note,
                c"text".as_ptr().cast_mut(),
                text(draft, c"text".as_ptr().cast_mut()),
            );
        }
        if !note.is_null() {
            highlight(note);
            modified();
        }
    }
    drop(draft);
}

#[repr(C)]
#[derive(Copy, Clone)]
struct NoteEditor {
    pub ui: Inspector,
    pub length: [i8; 64],
}
impl Default for NoteEditor {
    fn default() -> Self {
        Self {
            ui: Default::default(),
            length: [0; 64],
        }
    }
}

unsafe extern "C" fn section_measure(h: *mut c_void, changes: *mut Json, context: *mut c_void) {
    let editor: *mut NoteEditor = context as *mut NoteEditor;
    let ui: *mut Inspector = &raw mut (*editor).ui;
    let draft: *mut Json = inspector_draft((*ui).target, changes);
    let n: f64 = length(vec(draft));
    (*ui).validation_error = if n < 0.25f64 {
        wide_ptr!("Move the endpoints at least a quarter inch apart.")
    } else {
        null_mut::<u16>()
    };
    plan_length(&raw mut (*editor).length as *mut i8, n, plan());
    refresh_inspector_field(h, c"_length".as_ptr().cast_mut());
    drop(draft);
}

unsafe fn note_properties(o: *mut Json) {
    if o.is_null() {
        return;
    }
    let mut f: [Setting; 4] = [
        Setting {
            page: wide_ptr!("Position"),
            path: c"a.x".as_ptr().cast_mut(),
            label: wide_ptr!("Start X"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -10000000.0f64,
            max: 10000000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Position"),
            path: c"a.y".as_ptr().cast_mut(),
            label: wide_ptr!("Start elevation"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -10000000.0f64,
            max: 10000000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Position"),
            path: c"b.x".as_ptr().cast_mut(),
            label: wide_ptr!("End X"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -10000000.0f64,
            max: 10000000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Position"),
            path: c"b.y".as_ptr().cast_mut(),
            label: wide_ptr!("End elevation"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -10000000.0f64,
            max: 10000000.0f64,
            ..Default::default()
        },
    ];
    let mut fields: [Setting; 5] = [Setting::default(); 5];
    memcpy(
        (&raw mut fields as *mut Setting) as *mut c_void,
        (&raw mut f as *mut Setting) as *mut c_void,
        size_of::<[Setting; 4]>(),
    );
    let mut editor: NoteEditor = NoteEditor::default();
    fields[4] = Setting {
        page: wide_ptr!("Position"),
        path: c"_length".as_ptr().cast_mut(),
        label: wide_ptr!("Length"),
        type_: READ_FIELD,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: &raw mut editor.length as *mut i8,
        ..Default::default()
    };
    let label: bool = is(o, c"kind".as_ptr().cast_mut(), c"text".as_ptr().cast_mut());
    if label {
        fields[2] = Setting {
            page: wide_ptr!("Position"),
            path: c"_edit".as_ptr().cast_mut(),
            label: wide_ptr!("Edit text after OK"),
            type_: CHECK_BOX,
            ..Default::default()
        };
    }
    let draft: *mut Json = copy(o);
    editor.ui = Inspector {
        title: wide_ptr!("Section Annotation"),
        target: draft,
        fields: &raw mut fields as *mut Setting,
        count: if (label as i32) != 0 { 3 } else { 5 },
        ..Default::default()
    };
    editor.ui.context = &raw mut editor as *mut c_void;
    if !label {
        editor.ui.on_edit = Some(section_measure);
    }
    if inspect_settings(&raw mut editor.ui) {
        if (label as i32) != 0
            && (flag(draft, c"_edit".as_ptr().cast_mut()) as i32) != 0
            && !input_section_text(draft)
        {
            drop(draft);
            return;
        }
        unset(draft, c"_edit".as_ptr().cast_mut());
        if json_stamp(0u64, draft) != json_stamp(0u64, o) {
            merge_fields(o, draft);
            modified();
        }
    }
    drop(draft);
}

#[no_mangle]
pub unsafe extern "C" fn section_command(cmd: i32) -> bool {
    let edit = EDIT.with(Rc::clone);
    let cam: *mut Json = active();
    if cam.is_null() {
        return false;
    }
    let o: *mut Json = picked();
    if cmd == DELETE_ITEM && !o.is_null() {
        let a: *mut Json = notes_for(cam);
        {
            let mut i: i32 = count(a) - 1;
            while i >= 0 {
                if marked(at(a, i)) {
                    remove_at(a, i);
                }
                i -= 1;
            }
        }
        clear_notes();
        if count(a) == 0 {
            unset(cam, c"notes".as_ptr().cast_mut());
        }
        modified();
        return true;
    }
    if cmd == SPEC && !o.is_null() {
        if count(edit.selection.get()) == 1 {
            note_properties(o);
        } else {
            notice(wide_ptr!("Select one annotation to edit its position."));
        }
        return true;
    }
    if cmd == SELECT_TOOL {
        edit.tool.set(0);
        edit.began.set(false);
        return false;
    }
    let tool: i32 = if cmd == DIMENSION || cmd == DIM_END {
        DIMENSION
    } else {
        (if cmd == TEXT_TOOL || cmd == NOTE_CALLOUT || cmd == NOTE_LABEL {
            TEXT_TOOL
        } else {
            (if cmd == LINE_TOOL || cmd == CAD_POLY {
                LINE_TOOL
            } else {
                0
            })
        })
    };
    if tool == 0 {
        return false;
    }
    set_tool(SELECT_TOOL);
    edit.tool.set(tool);
    edit.began.set(false);
    highlight(null_mut::<Json>());
    update_ui();
    redraw();
    return true;
}

unsafe fn finish_note(cam: *mut Json) {
    let edit = EDIT.with(Rc::clone);
    edit.began.set({
        let value = false;
        edit.pressed.set(value);
        value
    });
    if dist(edit.a.get(), edit.b.get()) < 0.25f64 {
        return;
    }
    let o: *mut Json = section_note(
        cam,
        edit.tool.get(),
        edit.a.get(),
        edit.b.get(),
        null_mut::<i8>(),
    );
    if !o.is_null() {
        highlight(o);
        modified();
    }
}

#[no_mangle]
pub unsafe extern "C" fn section_pointer(msg: u32, keys: u64, pixel: V) -> bool {
    let edit = EDIT.with(Rc::clone);
    let cam: *mut Json = active();
    if cam.is_null()
        || app().tool.get() != SELECT_TOOL
        || app().click_nav.get() != 0
        || (solar_drag(app().mouse_nav.get()) as i32) != 0
    {
        return false;
    }
    let q: V = section_local(pixel);
    if msg == 516u32 && edit.tool.get() != 0 {
        return section_escape();
    }
    if msg == 512u32 {
        if edit.moving.get() {
            let delta: V = sub(q, edit.down.get());
            edit.shift.set(if length(delta) * scale_y() >= 3.0f64 {
                v(round(delta.x), round(delta.y))
            } else {
                v(0.0f64, 0.0f64)
            });
        } else if edit.began.get() {
            edit.b.set(nearest_point(cam, q, (keys & 4u64) != 0u64));
        } else {
            return false;
        }
        redraw();
        return true;
    }
    if msg == 514u32 && ((edit.pressed.get() as i32) != 0 || (edit.moving.get() as i32) != 0) {
        let moving: bool = edit.moving.get();
        edit.pressed.set({
            let value = false;
            edit.moving.set(value);
            value
        });
        if !app().gl.get().is_null() && GetCapture() == app().gl.get() {
            ReleaseCapture();
        }
        if moving {
            let o: *mut Json = picked();
            if !o.is_null() && length(edit.shift.get()) > 0.01f64 {
                setpt(
                    o,
                    c"a".as_ptr().cast_mut(),
                    add(pt(o, c"a".as_ptr().cast_mut()), edit.shift.get()),
                );
                if !get(o, c"b".as_ptr().cast_mut()).is_null() {
                    setpt(
                        o,
                        c"b".as_ptr().cast_mut(),
                        add(pt(o, c"b".as_ptr().cast_mut()), edit.shift.get()),
                    );
                }
                edit.shift.set(v(0.0f64, 0.0f64));
                modified();
            }
        } else if edit.tool.get() == TEXT_TOOL {
            section_text(cam, null_mut::<Json>(), nearest_point(cam, q, true));
        } else if (edit.began.get() as i32) != 0 && dist(edit.down.get(), q) * scale_y() >= 4.0f64 {
            edit.b.set(nearest_point(cam, q, (keys & 4u64) != 0u64));
            finish_note(cam);
        }
        return true;
    }
    if msg != 513u32 && msg != 515u32 {
        return false;
    }
    if msg == 515u32 && edit.tool.get() != 0 {
        return true;
    }
    edit.down.set(q);
    if edit.tool.get() == TEXT_TOOL {
        edit.pressed.set(true);
        if !app().gl.get().is_null() {
            SetCapture(app().gl.get());
        }
        return true;
    }
    if edit.tool.get() != 0 {
        edit.b.set(nearest_point(cam, q, (keys & 4u64) != 0u64));
        if edit.began.get() {
            finish_note(cam);
        } else {
            edit.a.set(edit.b.get());
            edit.began.set({
                let value = true;
                edit.pressed.set(value);
                value
            });
            if !app().gl.get().is_null() {
                SetCapture(app().gl.get());
            }
        }
        return true;
    }
    let hit: *mut Json = section_hit(cam, q, 6.0f64 / scale_y());
    if !hit.is_null() && (keys & ((4 | 8) as u64)) != 0 {
        toggle_note(hit);
        select_one(null_mut::<Json>());
        update_ui();
        redraw();
        return true;
    }
    if !hit.is_null() || count(edit.selection.get()) != 0 {
        highlight(hit);
        update_ui();
        redraw();
    }
    if hit.is_null() {
        return false;
    }
    if msg == 515u32 {
        if is(
            hit,
            c"kind".as_ptr().cast_mut(),
            c"text".as_ptr().cast_mut(),
        ) {
            section_text(cam, hit, pt(hit, c"a".as_ptr().cast_mut()));
        } else {
            note_properties(hit);
        }
    } else {
        edit.moving.set(true);
        if !app().gl.get().is_null() {
            SetCapture(app().gl.get());
        }
    }
    return true;
}

fn coord(n: f64) -> i32 {
    return clamp(round(n), -8000000i32 as f64, 8000000.0f64) as i32;
}

unsafe fn stroke(dc: *mut c_void, a: V, b: V) {
    MoveToEx(dc, coord(a.x), coord(a.y), null_mut::<tagPOINT>());
    LineTo(dc, coord(b.x), coord(b.y));
}

unsafe fn print_text(dc: *mut c_void, mut q: V, s: *mut i8, height: f64, mut angle: f64, ink: u32) {
    let mut buf: [u16; 4097] = [0; 4097];
    wide(
        &raw mut buf as *mut u16,
        ((size_of::<[u16; 4097]>() / size_of::<u16>()) as i32),
        s,
    );
    if (*(&raw mut buf as *mut u16)) == 0 {
        return;
    }
    if angle > 3.141592653589793f64 / 2.0f64 {
        angle -= 3.141592653589793f64;
    }
    if angle < (-3.141592653589793f64) / 2.0f64 {
        angle += 3.141592653589793f64;
    }
    let rotation: i32 = coord(((-angle) * 1800.0f64) / 3.141592653589793f64);
    let size: i32 = coord(clamp(height, 6.0f64, 1024.0f64));
    let font: *mut c_void = CreateFontW(
        -size,
        0,
        rotation,
        rotation,
        400,
        0u32,
        0u32,
        0u32,
        1u32,
        0u32,
        0u32,
        4u32,
        0u32,
        wide_ptr!("Segoe UI"),
    );
    let old: *mut c_void = SelectObject(dc, font);
    SetTextColor(dc, ink);
    SetTextAlign(dc, (6 | 24) as u32);
    let mut end: *mut u16 =
        (&raw mut buf as *mut u16).offset(wcslen(&raw mut buf as *mut u16) as isize);
    'cycle1: loop {
        let mut line: *mut u16 = end;
        while line > (&raw mut buf as *mut u16)
            && (*line.offset(-1i32 as isize) as i32) != (10u16 as i32)
        {
            line = line.sub(1);
        }
        let mut n: i32 = end.offset_from(line) as i32;
        if n != 0 && (*line.offset((n - 1) as isize) as i32) == (13u16 as i32) {
            n -= 1;
        }
        if n != 0 {
            TextOutW(dc, coord(q.x), coord(q.y), line, n);
        }
        if line == (&raw mut buf as *mut u16) {
            break 'cycle1;
        }
        end = line.offset(-1isize);
        q.y -= height * 1.2f64;
    }
    SelectObject(dc, old);
    DeleteObject(font);
}

unsafe fn draw_mark(dc: *mut c_void, tool: i32, a: V, b: V, s: *mut i8, mut ink: u32) {
    let start: V = section_pixel(a);
    let end: V = section_pixel(b);
    if ink == 0 {
        ink = ((((1u8 as i32) | (((1u8 as u16) as i32) << 8)) as u32) | ((1u8 as u32) << 16));
    }
    let scale: f64 = scale_y();
    if tool == TEXT_TOOL {
        print_text(dc, start, s, 8.0f64 * scale, 0.0f64, ink);
        return;
    }
    let pen: *mut c_void = CreatePen(0, coord(clamp(0.65f64 * scale, 1.0f64, 10.0f64)), ink);
    let old: *mut c_void = SelectObject(dc, pen);
    stroke(dc, start, end);
    if tool == DIMENSION {
        let d: V = unit(sub(end, start));
        let tick: V = mul(
            rotate(d, (-3.141592653589793f64) / 4.0f64),
            fmax(3.0f64, scale * 4.0f64),
        );
        stroke(dc, sub(start, tick), add(start, tick));
        stroke(dc, sub(end, tick), add(end, tick));
        let mut text0: [i8; 64] = [0; 64];
        plan_length(&raw mut text0 as *mut i8, dist(a, b), plan());
        let mid: V = mul(add(start, end), 0.5f64);
        let at0: V = add(
            mid,
            mul(
                perp(d),
                ((if d.x >= 0.0f64 { (-1i32) } else { 1 }) as f64) * fmax(3.0f64, scale * 1.5f64),
            ),
        );
        print_text(
            dc,
            at0,
            &raw mut text0 as *mut i8,
            6.0f64 * scale,
            atan2(d.y, d.x),
            ink,
        );
    }
    SelectObject(dc, old);
    DeleteObject(pen);
}

#[no_mangle]
pub unsafe extern "C" fn section_overlay() {
    let edit = EDIT.with(Rc::clone);
    if get(app().lens.get(), c"section".as_ptr().cast_mut()).is_null()
        || app().width.get() < 1
        || app().height.get() < 1
    {
        return;
    }
    let mut cam: *mut Json = current_camera();
    if cam.is_null() {
        cam = app().lens.get();
    }
    let notes: *mut Json = notes_for(cam);
    let preview: bool = !app().printing.get() && (edit.began.get() as i32) != 0;
    if (count(notes) == 0 && !preview)
        || (app().width.get() as usize) * (app().height.get() as usize)
            > ((if (app().image_output.get() as i32) != 0 {
                (8192u32 * 8192u32)
            } else {
                16777216u32
            }) as usize)
    {
        return;
    }
    let (width, height) = (app().width.get(), app().height.get());
    if let Some(surface) = MemorySurface::dib(width, height) {
        let dc = surface.dc();
        SetBkMode(dc, 1);
        let palette: PlanPalette = drawing_colors(
            (if (app().printing.get() as i32) != 0 {
                null_mut::<Json>()
            } else {
                app().prefs.get()
            }),
        );
        let ink: u32 = (if (palette.dark as i32) != 0 {
            ((((242u8 as i32) | (((242u8 as u16) as i32) << 8)) as u32) | ((242u8 as u32) << 16))
        } else {
            ((((17u8 as i32) | (((17u8 as u16) as i32) << 8)) as u32) | ((17u8 as u32) << 16))
        });
        {
            let mut i: i32 = 0;
            while i < count(notes) {
                {
                    let o: *mut Json = at(notes, i);
                    let selected0: bool = !app().printing.get() && (marked(o) as i32) != 0;
                    let shift: V = if (selected0 as i32) != 0 {
                        edit.shift.get()
                    } else {
                        v(0.0f64, 0.0f64)
                    };
                    draw_mark(
                        dc,
                        if (is(o, c"kind".as_ptr().cast_mut(), c"text".as_ptr().cast_mut()) as i32)
                            != 0
                        {
                            TEXT_TOOL
                        } else {
                            (if (is(o, c"kind".as_ptr().cast_mut(), c"dim".as_ptr().cast_mut())
                                as i32)
                                != 0
                            {
                                DIMENSION
                            } else {
                                LINE_TOOL
                            })
                        },
                        add(pt(o, c"a".as_ptr().cast_mut()), shift),
                        add(pt(o, c"b".as_ptr().cast_mut()), shift),
                        text(o, c"text".as_ptr().cast_mut()),
                        if (selected0 as i32) != 0 {
                            palette.line
                        } else {
                            ink
                        },
                    );
                }
                i += 1;
            }
        }
        if preview {
            draw_mark(
                dc,
                edit.tool.get(),
                edit.a.get(),
                edit.b.get(),
                c"".as_ptr().cast_mut(),
                palette.line,
            );
        }
        let mut bitmap = surface.finish();
        // SAFETY: no drawing DC remains selected into this bitmap.
        if let Some(pixels) = unsafe { bitmap.pixels_mut() } {
            overlay_image(pixels, width, height, 0, 0);
        }
    }
}
