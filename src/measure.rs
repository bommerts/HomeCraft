use crate::*;
use std::ffi::CStr;

fn wall_gaps(
    p: PlanRef<'_>,
    w: PlanRef<'_>,
    reach: f64,
    zoom: f64,
    style: PlanRef<'_>,
) -> Vec<Clearance> {
    let u = unit(w.direction());
    let a = w.point(c"a");
    let normal = perp(u);
    let centers = style.is(c"tempWalls", c"centers");
    let edge = |wall: PlanRef<'_>| {
        if centers {
            0.
        } else {
            wall.num(c"thickness") * 0.5
        }
    };
    let half = edge(w);
    let limit = clamp(
        style.number(c"tempRowLimit", 1.),
        1.,
        (MAX_CLEARANCES / 2) as f64,
    ) as usize;
    let mut gaps: Vec<Clearance> = Vec::with_capacity(2 * limit);
    let walls = p.field(c"walls");
    for side in [-1., 1.] {
        // Keep only the closest distinct rows on this side, ordered by distance.
        let start = gaps.len();
        for t in walls.children() {
            if t.same_node(w)
                || !t.is(c"levelId", w.text(c"levelId"))
                || cross(u, unit(t.direction())).abs() > 0.0175
            {
                continue;
            }
            let diff = sub(t.point(c"a"), a);
            let d = side * dot(diff, normal) - half - edge(t);
            if d < 0.5 || d > reach {
                continue;
            }
            let ta = dot(diff, u);
            let tb = dot(sub(t.point(c"b"), a), u);
            let lo = fmax(0., fmin(ta, tb));
            let hi = fmin(length(w.direction()), fmax(ta, tb));
            if hi - lo < 1. {
                continue;
            }
            let mut k = start;
            while k < gaps.len() && gaps[k].value < d - 0.01 {
                k += 1
            }
            if k >= start + limit || gaps.get(k).is_some_and(|g| (g.value - d).abs() < 0.01) {
                continue;
            }
            if gaps.len() == start + limit {
                gaps.pop();
            }
            let x = add(w.along(lo + (hi - lo) * 0.3), mul(normal, half * side));
            gaps.insert(
                k,
                Clearance {
                    a: x,
                    b: add(x, mul(normal, d * side)),
                    value: d,
                    ..Default::default()
                },
            );
        }
        for (j, gap) in gaps[start..].iter_mut().enumerate() {
            gap.shift = mul(u, (j * 36) as f64 / fmax(0.02, zoom));
        }
    }
    gaps
}

fn opening_gaps(p: PlanRef<'_>, o: PlanRef<'_>, zoom: f64) -> Vec<Clearance> {
    let mut gaps = Vec::new();
    let walls = p.field(c"walls");
    let w = walls.find_id(o.text(c"wallId"));
    if w.is_null() {
        return gaps;
    }
    let u = unit(w.direction());
    let a = w.point(c"a");
    let n = mul(perp(u), -1.);
    let s = o.num(c"offset");
    let half = o.num(c"width") * 0.5;
    let s0 = s - half;
    let s1 = s + half;
    let Some([start, end]) = wall_run_positions(p, w, add(w.along(s), n)) else {
        return gaps;
    };
    let mut lo = dot(sub(start, a), u);
    let mut hi = dot(sub(end, a), u);
    for other in p.field(c"openings").children() {
        let t = walls.find_id(other.text(c"wallId"));
        if o.same_node(other)
            || t.is_null()
            || !t.is(c"levelId", w.text(c"levelId"))
            || dot(unit(t.direction()), u).abs() < 0.9999
        {
            continue;
        }
        let d = sub(t.along(other.num(c"offset")), a);
        if cross(d, u).abs() > 0.5 {
            continue;
        }
        let left = dot(d, u) - other.num(c"width") * 0.5;
        let right = dot(d, u) + other.num(c"width") * 0.5;
        if right <= s0 + 0.001 {
            lo = fmax(lo, right);
        }
        if left >= s1 - 0.001 {
            hi = fmin(hi, left);
        }
    }
    let shift = mul(n, 16. / fmax(0.02, zoom));
    let base = add(a, mul(n, w.num(c"thickness") * 0.5));
    for (from, to, value) in [(s0, lo, s0 - lo), (s1, hi, hi - s1)] {
        if value > 0.05 {
            gaps.push(Clearance {
                a: add(base, mul(u, from)),
                b: add(base, mul(u, to)),
                shift,
                value,
                ..Default::default()
            });
        }
    }
    gaps
}

fn object_gaps(p: PlanRef<'_>, o: PlanRef<'_>, reach: f64) -> Vec<Clearance> {
    let walls = p.field(c"walls");
    let x = rotate(v(1., 0.), o.num(c"rotation"));
    let y = perp(x);
    let mut best = [reach + 1.; 4];
    let dir = [x, mul(x, -1.), y, mul(y, -1.)];
    let origin: [V; 4] = std::array::from_fn(|k| {
        let half = o.num(if k < 2 { c"width" } else { c"depth" }) * 0.5;
        let h = o.num(if k < 2 { c"depth" } else { c"width" }) * 0.25;
        add(
            o.xy(),
            sub(mul(dir[k], half), mul(if k < 2 { y } else { x }, h)),
        )
    });
    for wall in walls
        .children()
        .filter(|w| w.is(c"levelId", o.text(c"levelId")))
    {
        let q = WallSet::all(walls).outline(wall);
        for k in 0..4 {
            if contains(&q, sub(origin[k], mul(dir[k], 0.01))) {
                continue;
            }
            for (a, b) in q.iter().zip(q.iter().cycle().skip(1)) {
                let arm = sub(*b, *a);
                let delta = sub(*a, origin[k]);
                let det = cross(dir[k], arm);
                if det.abs() < 1e-9 {
                    continue;
                }
                let s = cross(delta, dir[k]) / det;
                let t = cross(delta, arm) / det;
                if t >= -0.01 && (-1e-6..=1. + 1e-6).contains(&s) && t < best[k] {
                    best[k] = t;
                }
            }
        }
    }
    (0..4)
        .filter(|&k| best[k] >= 0.05 && best[k] <= reach)
        .map(|k| Clearance {
            a: origin[k],
            b: add(origin[k], mul(dir[k], best[k])),
            value: best[k],
            ..Default::default()
        })
        .collect()
}

fn measured_item(p: PlanRef<'_>, id: *mut Json) -> Option<(&'static CStr, PlanRef<'_>)> {
    [c"walls", c"openings", c"objects", c"dimensions"]
        .into_iter()
        .find_map(|group| {
            let item = p.field(group).resolve_child(id);
            (!item.is_null()).then_some((group, item))
        })
}

/// Only compare the selection identity. A selection from a replaced drawing
/// must never be used to read the old object.
pub(crate) fn dimension_clearances(p: PlanRef<'_>, id: *mut Json, zoom: f64) -> Vec<Clearance> {
    let Some((group, item)) = measured_item(p, id) else {
        return Vec::new();
    };
    let style = p.settings().field(c"dimStyle");
    let reach = style.number(c"tempReach", 600.);
    let mut gaps = match group.to_bytes() {
        b"walls" => wall_gaps(p, item, reach, zoom, style),
        b"openings" => opening_gaps(p, item, zoom),
        b"objects" => object_gaps(p, item, reach),
        _ => Vec::new(),
    };
    for gap in &mut gaps {
        gap.label = fixed_text(&dimension_value(p, style.field(c"fmt"), gap.value));
    }
    gaps
}

/// # Safety
/// The drawing is readable during the calculation. The optional output
/// has room for MAX_CLEARANCES rows and does not overlap the drawing.
#[no_mangle]
pub unsafe extern "C" fn clearances(
    p: *mut Json,
    o: *mut Json,
    zoom: f64,
    out: *mut Clearance,
) -> i32 {
    if out.is_null() {
        return 0;
    }
    let gaps = dimension_clearances(unsafe { PlanRef::from_raw(p) }, o, zoom);
    let n = gaps.len().min(MAX_CLEARANCES as usize);
    // SAFETY: only the initialized prefix is copied to caller storage.
    unsafe { std::ptr::copy_nonoverlapping(gaps.as_ptr(), out, n) };
    n as i32
}

/// # Safety
/// Called on the editor thread, with exclusive access to the drawing for
/// the move. The selection is checked by identity before reading any row.
#[no_mangle]
pub unsafe extern "C" fn move_clearance(o: *mut Json, u: V, current: f64, target: f64) -> bool {
    if !editor_available() || o.is_null() || !(0.0..=1_000_000.).contains(&target) {
        return false;
    }
    let delta = mul(u, current - target);
    if !delta.x.is_finite() || !delta.y.is_finite() {
        return false;
    }
    if length(delta) < 1e-6 {
        return true;
    }
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let Some((group, item)) = measured_item(drawing, o) else {
        return false;
    };
    if group == c"openings" {
        let wall = drawing.field(c"walls").find_id(item.text(c"wallId"));
        if wall.is_null() {
            return false;
        }
        let before = item.num(c"offset");
        let desired = before + dot(delta, unit(wall.direction()));
        let (lo, hi) = opening_range(drawing, wall, before);
        let half = item.num(c"width") * 0.5;
        if desired - half < lo || desired + half > hi {
            return false;
        }
        let Some(at) = opening_position(drawing, wall, item, desired) else {
            return false;
        };
        if (at.offset - desired).abs() >= 0.01 {
            return false;
        }
        at.apply(unsafe { PlanEdit::from_raw(o) });
        return true;
    }
    app().sel.get() == o
        && selection_count() == 1
        && unsafe { transform_selection(delta, 0., V::default(), false) }
}

// The field outlives a single input message. Store the row identity and
// original contents, never a borrow into the live drawing.
#[derive(Clone, Copy)]
struct DistanceEdit {
    field: *mut c_void,
    canvas: *mut c_void,
    ticket: u64,
    row: DrawingRow,
    group: &'static CStr,
    gap: Gap,
    initial: [u16; 80],
}

thread_local! {
    static DISTANCE_EDIT:std::cell::Cell<Option<DistanceEdit>>=const{std::cell::Cell::new(None)};
    static NEXT_FIELD:std::cell::Cell<u64>=const{std::cell::Cell::new(0)};
    static FINISHING:std::cell::Cell<bool>=const{std::cell::Cell::new(false)};
    static CREATING:std::cell::Cell<bool>=const{std::cell::Cell::new(false)};
    static POSITIONING:std::cell::Cell<bool>=const{std::cell::Cell::new(false)};
}

impl DistanceEdit {
    fn capture(drawing: PlanRef<'_>, lib: PlanRef<'_>, gap: Gap) -> Option<Self> {
        let selection = app().sel.get();
        let (group, item) = measured_item(drawing, selection)?;
        if group_locked(lib, drawing, group, item) {
            return None;
        }
        let row = DrawingRow::capture(drawing, group, selection)?;
        let ticket = NEXT_FIELD.get().checked_add(1)?;
        NEXT_FIELD.set(ticket);
        let mut initial = [0; 80];
        let value = dimension_value(
            drawing,
            drawing.settings().property(c"dimStyle.fmt"),
            gap.current,
        );
        write_wide(&mut initial, &value);
        Some(Self {
            field: null_mut(),
            canvas: app().canvas.get(),
            ticket,
            row,
            group,
            gap,
            initial,
        })
    }

    fn registered(&self) -> bool {
        DISTANCE_EDIT
            .get()
            .is_some_and(|e| e.field == self.field && e.ticket == self.ticket)
    }

    fn selected(&self, drawing: PlanRef<'_>, lib: PlanRef<'_>) -> bool {
        let Some(index) = self.row.locate(drawing) else {
            return false;
        };
        let item = drawing.field(self.group).at(index);
        self.canvas == app().canvas.get()
            && app().view.get() == PLAN_VIEW
            && app().tool.get() == SELECT_TOOL
            && selection_count() == 1
            && app().sel.get() == item.as_ptr().cast_mut()
            && !group_locked(lib, drawing, self.group, item)
    }

    /// The editor must be idle between synchronous native calls.
    unsafe fn still_selected(&self) -> bool {
        // SAFETY: look up the current drawing on each return from Windows.
        // No drawing or catalog reference survives this check.
        on_editor_thread()
            && unsafe {
                self.selected(
                    PlanRef::from_raw(plan()),
                    PlanRef::from_raw(scene_library().data),
                )
            }
    }

    unsafe fn live(&self) -> bool {
        self.registered() && unsafe { self.still_selected() }
    }

    /// Revoke first so a destructor or focus callback cannot close a second field.
    unsafe fn close(&self) -> bool {
        if !self.registered() {
            return false;
        }
        DISTANCE_EDIT.set(None);
        // SAFETY: only the registered child may be closed. WM_NCDESTROY
        // also clears its registration if the parent destroys it first.
        unsafe { DestroyWindow(self.field) != 0 }
    }
}

unsafe extern "C" fn distance_events(
    h: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    sid: u64,
    ticket: u64,
) -> i64 {
    if msg == 130 {
        if DISTANCE_EDIT
            .get()
            .is_some_and(|e| e.field == h && e.ticket == ticket)
        {
            DISTANCE_EDIT.set(None)
        }
        // SAFETY: this callback belongs to this control and subclass ID.
        unsafe {
            RemoveWindowSubclass(h, distance_events, sid);
        }
    }
    unsafe { DefSubclassProc(h, msg, wp, lp) }
}

fn distance_bounds(at: V) -> (i32, i32, i32, i32) {
    let q = screen(at);
    let width = ui_px(160).min(app().width.get().max(1));
    let height = ui_px(25);
    let x = clamp(
        q.x - width as f64 * 0.5,
        0.,
        app().width.get().saturating_sub(width).max(0) as f64,
    ) as i32;
    let y = clamp(
        q.y - height as f64 * 0.5,
        0.,
        app().height.get().saturating_sub(height).max(0) as f64,
    ) as i32;
    (x, y, width, height)
}

/// # Safety
/// The editor thread is between drawing edits and owns the active canvas.
#[no_mangle]
pub unsafe extern "C" fn position_measure() {
    if !on_editor_thread() || POSITIONING.get() || FINISHING.get() {
        return;
    }
    let Some(edit) = DISTANCE_EDIT.get() else {
        return;
    };
    scoped_value(&POSITIONING, true, || {
        if !unsafe { edit.still_selected() } {
            unsafe {
                edit.close();
            }
            return;
        }
        let (x, y, width, height) = distance_bounds(edit.gap.at);
        let mut r = tagRECT::default();
        // SAFETY: the registered edit and its parent are live. RECT stores
        // the two adjacent POINTs accepted by MapWindowPoints.
        unsafe {
            if GetWindowRect(edit.field, &mut r) == 0 {
                return;
            }
            MapWindowPoints(null_mut(), edit.canvas, (&raw mut r).cast(), 2);
        }
        if (
            r.left,
            r.top,
            r.right.saturating_sub(r.left),
            r.bottom.saturating_sub(r.top),
        ) != (x, y, width, height)
            && unsafe { edit.live() }
        {
            unsafe {
                SetWindowPos(edit.field, null_mut(), x, y, width, height, 16);
                if !edit.live() {
                    edit.close();
                }
            }
        }
    })
}

unsafe fn ask_gap(gap: Gap) -> bool {
    if CREATING.get() || FINISHING.get() || !on_editor_thread() {
        return false;
    }
    // SAFETY: capture the selected row before even closing a previous
    // input, which can synchronously run a focus or destruction callback.
    let Some(edit) = (unsafe {
        DistanceEdit::capture(
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(scene_library().data),
            gap,
        )
    }) else {
        return false;
    };
    scoped_value(&CREATING, true, || unsafe { create_measure(edit) })
}

unsafe fn create_measure(mut edit: DistanceEdit) -> bool {
    unsafe {
        finish_measure(false, false);
    }
    if edit.canvas.is_null()
        || !unsafe { edit.still_selected() }
        || unsafe { IsWindow(edit.canvas) } == 0
    {
        return false;
    }
    // SAFETY: initial is a bounded, terminated buffer, copied by the edit
    // control during creation. Nothing in the drawing is borrowed.
    let h = unsafe {
        CreateWindowExW(
            512,
            wide_ptr!("EDIT"),
            edit.initial.as_mut_ptr(),
            1073741824 | 1 | 128,
            0,
            0,
            1,
            1,
            edit.canvas,
            1i64 as *mut c_void,
            app().instance.get(),
            null_mut(),
        )
    };
    if h.is_null() {
        return false;
    }
    if unsafe { GetParent(h) } != edit.canvas {
        return false;
    }
    edit.field = h;
    // SAFETY: Windows stores a unique number, never an address of Rust state.
    if !unsafe { edit.still_selected() }
        || unsafe { SetWindowSubclass(h, distance_events, 1, edit.ticket) } == 0
    {
        unsafe {
            DestroyWindow(h);
        }
        return false;
    }
    DISTANCE_EDIT.set(Some(edit));
    if unsafe { configure_measure(edit) } {
        return true;
    }
    unsafe {
        edit.close();
    }
    false
}

/// Each native call can dispatch a notification. Require the same registration
/// and drawing before using the handle again, even after setting the focus.
unsafe fn configure_measure(edit: DistanceEdit) -> bool {
    let h = edit.field;
    unsafe {
        theme_control(h);
    }
    if !unsafe { edit.live() } {
        return false;
    }
    unsafe {
        SendMessageW(h, 48, app().font.get() as u64, 0);
    }
    if !unsafe { edit.live() } {
        return false;
    }
    unsafe {
        SendMessageW(h, 197, 120, 0);
    }
    if !unsafe { edit.live() } {
        return false;
    }
    unsafe {
        position_measure();
    }
    if !unsafe { edit.live() } {
        return false;
    }
    unsafe {
        ShowWindow(h, 8);
    }
    if !unsafe { edit.live() } {
        return false;
    }
    unsafe {
        SetFocus(h);
    }
    if !unsafe { edit.live() } {
        return false;
    }
    unsafe {
        SendMessageW(h, 177, 0, -1);
    }
    if !unsafe { edit.live() } {
        return false;
    }
    if !app().status.get().is_null() {
        let message = if edit.gap.resize {
            wide_ptr!("New wall length. Enter applies, Esc cancels.")
        } else {
            wide_ptr!("New distance. Enter moves the selection, Esc cancels.")
        };
        unsafe {
            SetWindowTextW(app().status.get(), message);
        }
    }
    unsafe { edit.live() }
}

/// # Safety
/// Called on the editor thread between drawing edits. Applying a value can
/// update the selection, record undo history and notify the main window.
#[no_mangle]
pub unsafe extern "C" fn finish_measure(apply: bool, retry: bool) -> bool {
    if !on_editor_thread() || FINISHING.get() {
        return true;
    }
    let Some(edit) = DISTANCE_EDIT.get() else {
        return true;
    };
    scoped_value(&FINISHING, true, || unsafe {
        complete_measure(edit, apply && !CREATING.get(), retry)
    })
}

fn read_distance(data: &[u16], edit: &DistanceEdit, unit: i32) -> Result<Option<f64>, ()> {
    if wide_content(data) == wide_content(&edit.initial) {
        return Ok(None);
    }
    let value = windows_input(data)
        .and_then(|s| setting_number(&s, DISTANCE, unit, 0., 1_000_000.))
        .ok_or(())?;
    if edit.gap.resize && value <= 1. {
        return Err(());
    }
    Ok(((value - edit.gap.current).abs() > 1e-6).then_some(value))
}

unsafe fn complete_measure(edit: DistanceEdit, apply: bool, retry: bool) -> bool {
    let h = edit.field;
    let mut result = Ok(None);
    if apply && unsafe { edit.live() } {
        let mut data = [0u16; 128];
        // SAFETY: the control accepts 120 characters, leaving room for NUL.
        unsafe {
            GetWindowTextW(h, data.as_mut_ptr(), data.len() as i32);
        }
        if !unsafe { edit.live() } {
            unsafe {
                edit.close();
            }
            return false;
        }
        result = read_distance(
            &data,
            &edit,
            plan_units(unsafe { PlanRef::from_raw(plan()) }),
        );
        if result.is_err() && retry {
            unsafe {
                SendMessageW(h, 177, 0, -1);
            }
            if unsafe { edit.live() } && !app().status.get().is_null() {
                unsafe {
                    SetWindowTextW(
                        app().status.get(),
                        wide_ptr!("Enter a valid distance, or press Esc to cancel."),
                    );
                }
            }
            if !unsafe { edit.live() } {
                unsafe {
                    edit.close();
                }
            }
            return false;
        }
    }
    let focus = unsafe { GetFocus() } == h;
    if !unsafe { edit.close() } {
        return false;
    }
    if focus && app().canvas.get() == edit.canvas {
        unsafe {
            SetFocus(edit.canvas);
        }
    }
    let mut valid = result.is_ok();
    if let Ok(Some(target)) = result {
        // Destruction and focus can both switch drawings or change the row.
        if !unsafe { edit.still_selected() } {
            return false;
        }
        let gap = edit.gap;
        app().action.set(fixed_text(if gap.resize {
            c"Change wall length"
        } else {
            c"Move by dimension"
        }));
        let item = app().sel.get();
        valid = if gap.resize {
            unsafe { resize_dimension(plan(), item, target, true) }
        } else {
            unsafe { move_clearance(item, gap.direction, gap.current, target) }
        };
        unsafe {
            changed(valid);
        }
    }
    unsafe {
        status();
    }
    if !valid && !app().status.get().is_null() {
        unsafe {
            SetWindowTextW(
                app().status.get(),
                wide_ptr!("That distance could not be applied."),
            );
        }
    }
    unsafe {
        redraw();
    }
    valid
}

/// # Safety
/// The optional input is an initialized message from the editor's queue.
/// Any embedded pointers must remain valid for synchronous dispatch.
#[no_mangle]
pub unsafe extern "C" fn measure_input(m: *mut tagMSG) -> bool {
    if !on_editor_thread() || m.is_null() || FINISHING.get() || CREATING.get() {
        return false;
    }
    let Some(edit) = DISTANCE_EDIT.get() else {
        return false;
    };
    if !unsafe { edit.live() } {
        unsafe {
            finish_measure(false, false);
        }
        return false;
    }
    // SAFETY: copy before dispatch so a nested input loop cannot change
    // the message being interpreted here.
    let mut msg = unsafe { m.read() };
    if msg.hwnd == edit.field {
        if msg.message == 256 && matches!(msg.wParam, 9 | 13 | 27) {
            unsafe {
                finish_measure(msg.wParam != 27, true);
            }
            return true;
        }
        if msg.message == 522 {
            return false;
        }
        unsafe {
            TranslateMessage(&mut msg);
        }
        if unsafe { edit.live() } {
            unsafe {
                DispatchMessageW(&mut msg);
            }
        }
        return true;
    }
    if unsafe { GetFocus() } != edit.field || matches!(msg.message, 513 | 516 | 519 | 161) {
        unsafe {
            finish_measure(true, false);
        }
    }
    false
}

fn anchor_matches(a: PlanRef<'_>, item: PlanRef<'_>, group: &CStr) -> bool {
    match group.to_bytes() {
        b"walls" => a.is(c"w", item.id()),
        b"objects" => a.is(c"k", c"obj") && a.is(c"o", item.id()),
        b"openings" => a.is(c"k", c"open") && a.is(c"o", item.id()),
        _ => false,
    }
}

#[derive(Clone, Copy)]
struct Gap {
    at: V,
    direction: V,
    current: f64,
    resize: bool,
}

fn picked_gap(
    lib: PlanRef<'_>,
    p: PlanRef<'_>,
    prefs: PlanRef<'_>,
    selection: *mut Json,
    level: &CStr,
    q: V,
    zoom: f64,
    can_resize: impl Fn() -> bool,
) -> Option<Gap> {
    let (group, sel) = measured_item(p, selection)?;
    if prefs.option(c"temporaryDimensions", true) {
        for gap in dimension_clearances(p, selection, zoom) {
            let a = add(gap.a, gap.shift);
            let b = add(gap.b, gap.shift);
            let at = mul(add(a, b), 0.5);
            let d = mul(sub(q, at), zoom);
            if (d.x.abs() < 4. * fixed_cstr(&gap.label).to_bytes().len() as f64 + 5.
                && d.y.abs() < 13.)
                || dist(q, closest(q, a, b)) * zoom <= 4.
            {
                return Some(Gap {
                    at,
                    direction: unit(sub(b, a)),
                    current: gap.value,
                    resize: false,
                });
            }
        }
    }
    for d in p.field(c"dimensions").children() {
        let anchors = d.field(c"anchors");
        if !d.is(c"levelId", level)
            || anchors.is_null()
            || d.is(c"kind", c"angular")
            || !item_visible(p, c"dimensions", d, dimension_layer(p, d), false)
        {
            continue;
        }
        let layout = DimensionLayout::new(lib, p, d);
        let size = layout.size * zoom;
        for label in layout.texts.iter().filter(|l| !l.secondary) {
            let delta = rotate(mul(sub(q, label.center), zoom), -label.angle);
            let width = fixed_cstr(&label.value_text).to_bytes().len() as f64 * size * 0.3;
            if delta.x.abs() > fmax(width, 10.) + 4. || delta.y.abs() > fmax(size * 0.7, 7.) + 3. {
                continue;
            }
            if d.same_node(sel) {
                if !can_resize() {
                    continue;
                }
                return Some(Gap {
                    at: label.center,
                    direction: V::default(),
                    current: label.raw,
                    resize: true,
                });
            }
            let left = anchor_matches(anchors.at(label.from), sel, group);
            let right = anchor_matches(anchors.at(label.to), sel, group);
            if left == right {
                continue;
            }
            if group == c"walls" && dot(unit(sel.direction()), layout.u).abs() > 0.1 {
                continue;
            }
            if group == c"openings" {
                let wall = p.field(c"walls").find_id(sel.text(c"wallId"));
                if dot(unit(wall.direction()), layout.u).abs() < 0.9 {
                    continue;
                }
            }
            return Some(Gap {
                at: label.center,
                direction: mul(layout.u, if left { 1. } else { -1. }),
                current: label.raw,
                resize: false,
            });
        }
    }
    None
}

/// # Safety
/// Called by the active editor thread with a live canvas, drawing and catalog.
#[no_mangle]
pub unsafe extern "C" fn measure_click(q: V) -> bool {
    if !editor_available() || app().tool.get() != SELECT_TOOL || selection_count() != 1 {
        return false;
    }
    let p = plan();
    let selection = app().sel.get();
    // SAFETY: all editor trees are read only until the pick has been copied.
    // The resize query with apply=false only checks the selected dimension.
    let hit = unsafe {
        let drawing = PlanRef::from_raw(p);
        picked_gap(
            PlanRef::from_raw(scene_library().data),
            drawing,
            PlanRef::from_raw(app().prefs.get()),
            selection,
            drawing.field(c"levels").at(app().level.get()).id(),
            q,
            tool_zoom(),
            || resize_dimension(p, selection, 0., false),
        )
    };
    hit.is_some_and(|g| unsafe { ask_gap(g) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wall_rows_are_nearest_first_on_each_side_and_skip_duplicates() {
        let plan = json::Owned::from_bytes(
            br#"{"settings":{"dimStyle":{"tempRowLimit":80}},"walls":[
            {"levelId":"1","a":{"x":0},"b":{"x":100}},
            {"levelId":"1","a":{"y":75},"b":{"x":100,"y":75}},
            {"levelId":"1","a":{"y":50},"b":{"x":100,"y":50}},
            {"levelId":"1","a":{"y":50.005},"b":{"x":100,"y":50.005}},
            {"levelId":"1","a":{"y":45},"b":{"x":100,"y":45}},
            {"levelId":"1","a":{"y":30},"b":{"x":100,"y":30}},
            {"levelId":"1","a":{"y":70},"b":{"x":100,"y":70}},
            {"levelId":"1","a":{"y":-12},"b":{"x":100,"y":-12}},
            {"levelId":"2","a":{"y":-8},"b":{"x":100,"y":-8}}]}"#,
        )
        .unwrap();
        let p = plan.view();
        let id = p.field(c"walls").at(0).as_ptr().cast_mut();
        let rows = dimension_clearances(p, id, 2.);
        assert_eq!(
            rows.iter().map(|g| g.value).collect::<Vec<_>>(),
            [12., 30., 45., 50., 70.]
        );
        assert_eq!(rows[4].shift.x, 54.);
        assert!(rows.iter().all(|g| !fixed_cstr(&g.label).is_empty()));
        let q = mul(add(rows[1].a, rows[1].b), 0.5);
        let hit = picked_gap(
            PlanRef::empty(),
            p,
            PlanRef::empty(),
            id,
            c"1",
            q,
            2.,
            || panic!(),
        )
        .unwrap();
        assert_eq!(hit.current, 30.);
    }

    #[test]
    fn detached_items_and_openings_without_hosts_have_no_measurements() {
        let old = json::Owned::empty_object();
        let plan = json::Owned::from_bytes(br#"{"openings":[{"wallId":"gone"}]}"#).unwrap();
        let p = plan.view();
        let orphan = p.field(c"openings").at(0).as_ptr().cast_mut();
        for id in [old.view().as_ptr().cast_mut(), orphan, null_mut()] {
            assert!(dimension_clearances(p, id, 1.).is_empty());
            assert!(picked_gap(
                PlanRef::empty(),
                p,
                PlanRef::empty(),
                id,
                c"",
                v(0., 0.),
                1.,
                || panic!()
            )
            .is_none());
        }
    }
}
