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

#[repr(C)]
#[derive(Copy, Clone)]
struct DistanceEdit {
    pub field: *mut c_void,
    pub plan: *mut Json,
    pub object: *mut Json,
    pub revision: u64,
    pub at: V,
    pub direction: V,
    pub current: f64,
    pub resize: bool,
    pub initial: [u16; 80],
}
impl Default for DistanceEdit {
    fn default() -> Self {
        Self {
            field: null_mut(),
            plan: null_mut(),
            object: null_mut(),
            revision: 0,
            at: Default::default(),
            direction: Default::default(),
            current: 0.0,
            resize: false,
            initial: [0; 80],
        }
    }
}

thread_local! {
    static DISTANCE_EDIT: std::cell::Cell<DistanceEdit> = std::cell::Cell::default();
    static FINISHING: std::cell::Cell<bool> = const {std::cell::Cell::new(false)};
    static CREATING: std::cell::Cell<bool> = const {std::cell::Cell::new(false)};
}

fn still_current(edit: &DistanceEdit) -> bool {
    return app().view.get() == PLAN_VIEW
        && plan() == edit.plan
        && app().doc.get().revision == edit.revision
        && !app().sel.get().is_null()
        && app().sel.get() == edit.object
        && selection_count() == 1
        && app().tool.get() == SELECT_TOOL;
}

#[no_mangle]
pub unsafe extern "C" fn position_measure() {
    let edit = DISTANCE_EDIT.get();
    if edit.field.is_null() {
        return;
    }
    if !still_current(&edit) {
        finish_measure(false, false);
        return;
    }
    let q: V = screen(edit.at);
    let width: i32 = fmin(ui_px(160) as f64, fmax(app().width.get() as f64, 1.0f64)) as i32;
    let height: i32 = ui_px(25);
    let x: i32 = clamp(
        q.x - (width as f64) * 0.5f64,
        0.0f64,
        fmax(0.0f64, (app().width.get() - width) as f64),
    ) as i32;
    let y: i32 = clamp(
        q.y - (height as f64) * 0.5f64,
        0.0f64,
        fmax(0.0f64, (app().height.get() - height) as f64),
    ) as i32;
    let mut r: tagRECT = tagRECT::default();
    GetWindowRect(edit.field, &raw mut r);
    MapWindowPoints(
        null_mut::<c_void>(),
        app().canvas.get(),
        &raw mut r as *mut tagPOINT,
        2u32,
    );
    if r.left != x || r.top != y || r.right - x != width || r.bottom - y != height {
        SetWindowPos(edit.field, null_mut::<c_void>(), x, y, width, height, 16u32);
    }
}

unsafe fn ask_gap(at0: V, dir: V, current: f64, resize_wall: bool) -> bool {
    if CREATING.get() || FINISHING.get() {
        return false;
    }
    scoped_value(&CREATING, true, || {
        create_measure(at0, dir, current, resize_wall)
    })
}

unsafe fn create_measure(at0: V, dir: V, current: f64, resize_wall: bool) -> bool {
    if app().canvas.get().is_null()
        || IsWindow(app().canvas.get()) == 0
        || app().sel.get().is_null()
        || (item_locked(app().sel.get()) as i32) != 0
    {
        return false;
    }
    finish_measure(false, false);
    let drawing = PlanRef::from_raw(plan());
    let value = dimension_value(
        drawing,
        drawing.settings().property(c"dimStyle.fmt"),
        current,
    );
    let mut edit = DistanceEdit {
        field: null_mut::<c_void>(),
        plan: plan(),
        object: app().sel.get(),
        revision: app().doc.get().revision,
        at: at0,
        direction: dir,
        current: current,
        resize: resize_wall,
        ..Default::default()
    };
    write_wide(&mut edit.initial, &value);
    let h: *mut c_void = CreateWindowExW(
        512u32,
        wide_ptr!("EDIT"),
        edit.initial.as_mut_ptr(),
        ((1073741824 | 1) | 128) as u32,
        0,
        0,
        1,
        1,
        app().canvas.get(),
        1i64 as *mut c_void,
        app().instance.get(),
        null_mut::<c_void>(),
    );
    if h.is_null() {
        return false;
    }
    if !still_current(&edit) {
        DestroyWindow(h);
        return false;
    }
    edit.field = h;
    DISTANCE_EDIT.set(edit);
    theme_control(h);
    SendMessageW(h, 48u32, app().font.get() as u64, 0i64);
    SendMessageW(h, 197u32, 120u64, 0i64);
    position_measure();
    if DISTANCE_EDIT.get().field != h {
        return false;
    }
    ShowWindow(h, 8);
    SetFocus(h);
    SendMessageW(h, 177u32, 0u64, -1i32 as i64);
    if !app().status.get().is_null() {
        SetWindowTextW(
            app().status.get(),
            if (resize_wall as i32) != 0 {
                wide_ptr!("New wall length. Enter applies, Esc cancels.")
            } else {
                wide_ptr!("New distance. Enter moves the selection, Esc cancels.")
            },
        );
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn finish_measure(apply: bool, retry: bool) -> bool {
    if FINISHING.get() {
        return true;
    }
    scoped_value(&FINISHING, true, || complete_measure(apply, retry))
}

unsafe fn complete_measure(apply: bool, retry: bool) -> bool {
    let mut edit = DISTANCE_EDIT.get();
    let h: *mut c_void = edit.field;
    if h.is_null() {
        return true;
    }
    let mut valid: bool = true;
    let mut change: bool = false;
    let mut target: f64 = edit.current;
    if (apply as i32) != 0
        && IsWindow(h) != 0
        && (still_current(&edit) as i32) != 0
        && !item_locked(app().sel.get())
    {
        let mut data: [u16; 128] = [0; 128];
        GetWindowTextW(h, data.as_mut_ptr(), data.len() as i32);
        if wide_content(&data) != wide_content(&edit.initial) {
            let input = windows_input(&data)
                .and_then(|s| setting_number(&s, DISTANCE, units(plan()), 0.0, 1000000.0));
            valid = input.is_some_and(|x| !edit.resize || x > 1.0);
            if let Some(x) = input {
                target = x;
                change = valid && (x - edit.current).abs() > 1e-6;
            }
        }
        if !valid && (retry as i32) != 0 {
            SendMessageW(h, 177u32, 0u64, -1i32 as i64);
            if !app().status.get().is_null() {
                SetWindowTextW(
                    app().status.get(),
                    wide_ptr!("Enter a valid distance, or press Esc to cancel."),
                );
            }
            return false;
        }
    }
    // Remove the owner before DestroyWindow can send focus notifications.
    let prior = DISTANCE_EDIT.take();
    let focus: bool = GetFocus() == h;
    if IsWindow(h) != 0 {
        DestroyWindow(h);
    }
    if (focus as i32) != 0 && !app().canvas.get().is_null() {
        SetFocus(app().canvas.get());
    }
    if change && !still_current(&prior) {
        return false;
    }
    if change {
        snprintf(
            app().action.as_ptr().cast::<i8>(),
            size_of::<[i8; 128]>(),
            c"%s".as_ptr().cast_mut(),
            if (prior.resize as i32) != 0 {
                c"Change wall length".as_ptr().cast_mut()
            } else {
                c"Move by dimension".as_ptr().cast_mut()
            },
        );
        let ok: bool = (if (prior.resize as i32) != 0 {
            (resize_dimension(plan(), app().sel.get(), target, true) as i32)
        } else {
            (move_clearance(app().sel.get(), prior.direction, prior.current, target) as i32)
        }) != 0;
        changed(ok);
        valid = ok;
    }
    status();
    if !valid && !app().status.get().is_null() {
        SetWindowTextW(
            app().status.get(),
            wide_ptr!("That distance could not be applied."),
        );
    }
    redraw();
    return valid;
}

#[no_mangle]
pub unsafe extern "C" fn measure_input(m: *mut tagMSG) -> bool {
    let edit = DISTANCE_EDIT.get();
    if edit.field.is_null() {
        return false;
    }
    if IsWindow(edit.field) == 0 || !still_current(&edit) {
        finish_measure(false, false);
        return false;
    }
    if (*m).hwnd == edit.field {
        if (*m).message == 256u32
            && ((*m).wParam == 13u64 || (*m).wParam == 27u64 || (*m).wParam == 9u64)
        {
            finish_measure((*m).wParam != 27u64, true);
            return true;
        }
        if (*m).message == 522u32 {
            return false;
        }
        TranslateMessage(m);
        DispatchMessageW(m);
        return true;
    }
    if GetFocus() != edit.field
        || (*m).message == 513u32
        || (*m).message == 516u32
        || (*m).message == 519u32
        || (*m).message == 161u32
    {
        finish_measure(true, false);
    }
    return false;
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
    hit.is_some_and(|g| unsafe { ask_gap(g.at, g.direction, g.current, g.resize) })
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
