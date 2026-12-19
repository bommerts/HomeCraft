use crate::*;
use std::ffi::CStr;

#[no_mangle]
pub extern "C" fn dim_tool(cmd: i32) -> bool {
    cmd == DIMENSION || (DIM_END..=DIM_TAPE).contains(&cmd)
}

fn tool_key(cmd: i32) -> &'static CStr {
    match cmd {
        DIM_END => c"end",
        DIM_POINTS => c"p2p",
        DIM_INTERIOR => c"interior",
        DIM_RUNNING => c"running",
        DIM_BASELINE => c"baseline",
        DIM_CENTERLINE => c"centerline",
        DIM_ANGLE => c"angular",
        _ => c"manual",
    }
}

struct DimensionTool<'a> {
    lib: PlanRef<'a>,
    drawing: PlanRef<'a>,
    level: &'a CStr,
    options: PlanRef<'a>,
    prefs: PlanRef<'a>,
    faces: FaceView<'a>,
    zoom: f64,
    snapping: bool,
}

/// # Safety
/// The active editor lends the plan, options and room graph during a
/// synchronous calculation. Finish reading before making any edits or
/// sending window messages. Only owned results may leave this scope.
unsafe fn tool_input<R>(read: impl FnOnce(DimensionTool<'_>) -> R) -> R {
    let editor = app();
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let prefs = unsafe { PlanRef::from_raw(editor.prefs.get()) };
    read(DimensionTool {
        lib: unsafe { PlanRef::from_raw(scene_library().data) },
        drawing,
        level: drawing.field(c"levels").at(editor.level.get()).id(),
        options: unsafe { PlanRef::from_raw(editor.tool_options.get()) },
        prefs,
        faces: unsafe { FaceView::from_raw(editor.faces.as_ptr()) },
        zoom: fmax(0.02, tool_zoom()),
        snapping: !keydown(17) && !keydown(83) && prefs.option(c"objectSnaps", true),
    })
}

fn pick_node(hit: DimensionHit) -> json::Owned {
    let mut point = owned_point(hit.p);
    if let Some(anchor) = hit.anchor {
        point.edit().replace(c"anchor", anchor);
    }
    point
}

impl DimensionTool<'_> {
    fn snap(&self, q: V) -> DimensionHit {
        let radius = clamp(self.prefs.number(c"snapRadius", 12.), 1., 80.) / self.zoom;
        dimension_snap(self.drawing, self.level, q, radius)
    }

    /// A stored point retains the reference picked with it even if Ctrl
    /// has since been released or the cursor is now over a third point.
    fn picked(&self, q: V, name: &CStr) -> DimensionHit {
        let pick = self.options.field(name);
        if !pick.is_null() && dist(pick.xy(), q) < 0.001 {
            DimensionHit::new(q, pick.field(c"anchor").duplicate(), false)
        } else if self.snapping {
            self.snap(q)
        } else {
            DimensionHit::new(q, None, false)
        }
    }

    fn saved_pick(&self, q: V, name: &CStr) -> json::Owned {
        let pick = self.options.field(name);
        if !pick.is_null() && dist(pick.xy(), q) < 0.001 {
            if let Some(saved) = pick.duplicate() {
                return saved;
            }
        }
        pick_node(self.picked(q, name))
    }

    fn cursor(&self, raw: V, position: V, kind: i32, enabled: bool) -> (json::Owned, Option<bool>) {
        if !enabled || !self.prefs.option(c"objectSnaps", true) {
            return (owned_point(position), None);
        }
        let aim = self.snap(raw);
        let special = matches!(
            aim.reference().text(c"k").to_bytes(),
            b"open" | b"wend" | b"obj" | b"cad"
        );
        if special
            && self.prefs.option(c"ends", true)
            && (dist(aim.p, raw) <= dist(position, raw) + 2.5 / self.zoom
                || matches!(kind, SNAP_NEAR | SNAP_PERP))
        {
            return (pick_node(aim), Some(self.prefs.option(c"showSnap", true)));
        }
        let mut close = dimension_snap(self.drawing, self.level, position, 0.01);
        close.p = position;
        (pick_node(close), None)
    }

    fn pair(&self, c: V) -> Option<json::Owned> {
        let hits = [c"a", c"b"].map(|name| self.picked(self.options.point(name), name));
        let [a, b] = hits.each_ref().map(|p| p.p);
        let delta = sub(b, a);
        let mut kind = self
            .drawing
            .settings()
            .field(c"dimStyle")
            .text(c"p2pOrientation");
        if kind.is_empty() || kind == c"auto" {
            let between_x = c.x > fmin(a.x, b.x) && c.x < fmax(a.x, b.x);
            let between_y = c.y > fmin(a.y, b.y) && c.y < fmax(a.y, b.y);
            kind = if delta.y.abs() < 0.5 {
                c"horizontal"
            } else if delta.x.abs() < 0.5 {
                c"vertical"
            } else if between_x && !between_y {
                c"horizontal"
            } else if between_y && !between_x {
                c"vertical"
            } else {
                c"aligned"
            };
        }
        let axis = match kind.to_bytes() {
            b"horizontal" => v(1., 0.),
            b"vertical" => v(0., 1.),
            _ => unit(delta),
        };
        if dot(axis, delta).abs() < 0.01 {
            return None;
        }
        let mut row = dimension_from_points(self.level, &hits, axis, c, c"p2p", false, true)?;
        row.edit().set_text(c"kind", kind);
        row.edit().unset(c"dir");
        row.edit()
            .set_number(c"offset", floor(dot(sub(c, a), perp(axis)) + 0.5));
        Some(row)
    }

    fn angle(&self, end: V) -> Option<json::Owned> {
        make_angle(
            self.level,
            [
                self.picked(self.options.point(c"a"), c"a"),
                self.picked(end, c"cursor"),
                self.picked(self.options.point(c"c"), c"c"),
            ],
        )
    }

    fn edge_near(&self, q: V) -> Option<(V, V)> {
        let mut best = 12. / self.zoom;
        let mut result = None;
        let mut test = |a: V, b: V| {
            if dist(a, b) < 0.1 {
                return;
            }
            let point = closest(q, a, b);
            let distance = dist(point, q);
            if distance < best {
                best = distance;
                result = Some((point, unit(sub(b, a))));
            }
        };
        let walls = self.drawing.field(c"walls");
        for w in walls.children() {
            if !w.is(c"levelId", self.level)
                || !item_visible(self.drawing, c"walls", w, c"walls", false)
                || !w.field(c"curve").is_null()
            {
                continue;
            }
            let [a, b, c, d] = WallSet::all(walls).outline(w);
            test(a, b);
            test(c, d);
        }
        for shape in self.drawing.field(c"cadShapes").children() {
            if !shape.is(c"levelId", self.level)
                || !item_visible(self.drawing, c"cadShapes", shape, c"cad", false)
                || !matches!(shape.text(c"kind").to_bytes(), b"line" | b"polyline")
            {
                continue;
            }
            let pts = shape.field(c"pts");
            let start = i32::from(!shape.flag(c"closed"));
            for i in start..pts.count() {
                let prev = if i == 0 { pts.count() - 1 } else { i - 1 };
                test(pts.at(prev).xy(), pts.at(i).xy());
            }
        }
        result
    }

    fn edge_angle(&self, from: V, to: V) -> Option<json::Owned> {
        let (a, u) = self.edge_near(from)?;
        let (b, z) = self.edge_near(to)?;
        let det = cross(u, z);
        if det.abs() < 1e-7 {
            return None;
        }
        let center = add(a, mul(u, cross(sub(b, a), z) / det));
        make_angle(
            self.level,
            [a, b, center].map(|p| DimensionHit::new(p, None, false)),
        )
    }

    fn draw(&self, cmd: i32, from: V, to: V) -> Vec<json::Owned> {
        let head = if self.options.field(c"a").is_null() {
            c"press"
        } else {
            c"a"
        };
        let start = self.picked(from, head);
        let end = self.picked(to, c"cursor");
        let (a, b) = (start.p, end.p);
        if dist(a, b) < 0.5 {
            return Vec::new();
        }
        let u = unit(sub(b, a));
        let style = dimension_defaults(self.lib, self.drawing);
        let s = style.view();
        let key = match cmd {
            DIM_END | DIM_CENTERLINE | DIM_INTERIOR => tool_key(cmd),
            _ => c"manual",
        };
        let loc = s.field(c"locate").field(key);
        let located = locate_dimensions(
            self.drawing,
            self.level,
            self.faces,
            a,
            b,
            loc,
            s.number(c"reach", 24.),
        );
        if located.limited {
            return Vec::new();
        }
        let mut found = DimensionHits::default();
        for pick in [&start, &end] {
            if pick.anchor.is_some() {
                found.push(pick.duplicate());
            }
        }
        for hit in located.items {
            found.push(hit);
        }
        if found.limited {
            return Vec::new();
        }
        found.sort(a, u, false);
        let points = if found.items.len() < 2 {
            vec![start, end]
        } else {
            found.items
        };
        let widths = loc.option(c"wallWidths", true);
        let [first, .., last] = points.as_slice() else {
            return Vec::new();
        };
        if cmd == DIM_BASELINE {
            let normal = perp(u);
            let side = points.iter().fold(0., |s, h| s + dot(sub(h.p, a), normal));
            let sign = if side > 0. { -1. } else { 1. };
            let spacing = s.number(c"baselineSep", 16.);
            return points
                .iter()
                .skip(1)
                .enumerate()
                .filter_map(|(i, h)| {
                    let delta = sign * i as f64 * spacing;
                    let line = add(a, mul(normal, delta));
                    dimension_from_points(
                        self.level,
                        [first, h],
                        u,
                        line,
                        c"baseline",
                        false,
                        widths,
                    )
                })
                .collect();
        }
        let row = if cmd == DIM_END {
            dimension_from_points(self.level, [first, last], u, a, c"end", false, widths)
        } else {
            let centers = cmd == DIM_CENTERLINE && s.option(c"autoCenter", true);
            dimension_from_points(self.level, &points, u, a, tool_key(cmd), centers, widths)
        };
        row.into_iter().collect()
    }

    fn preview(&self, cmd: i32, dragging: bool, start: V, q: V) -> Vec<json::Owned> {
        let o = self.options;
        if cmd == DIM_POINTS && !o.field(c"b").is_null() {
            return self.pair(q).into_iter().collect();
        }
        if cmd == DIM_ANGLE {
            if !o.field(c"a").is_null() {
                return self.angle(q).into_iter().collect();
            }
            if dragging {
                return self.edge_angle(start, q).into_iter().collect();
            }
        }
        let a = if !o.field(c"a").is_null() {
            o.point(c"a")
        } else if !o.field(c"c").is_null() {
            o.point(c"c")
        } else if dragging {
            start
        } else {
            return Vec::new();
        };
        if dist(a, q) <= 0.5 {
            return Vec::new();
        }
        if !matches!(cmd, DIM_TAPE | DIM_POINTS | DIM_ANGLE) {
            return self.draw(cmd, a, q);
        }
        let mut row = json::Owned::empty_object();
        row.edit().set_point(c"a", a);
        row.edit().set_point(c"b", q);
        row.edit().set_text(c"kind", c"aligned");
        row.edit().set_number(c"offset", 0.);
        vec![row]
    }
}

fn make_angle(level: &CStr, hits: [DimensionHit; 3]) -> Option<json::Owned> {
    let [a, b, c] = hits.each_ref().map(|p| p.p);
    if dist(c, a) < 0.5 || dist(c, b) < 0.5 {
        return None;
    }
    let mut draft = json::Owned::empty_object();
    let mut row = draft.edit();
    row.set_text(c"levelId", level);
    row.set_text(c"kind", c"angular");
    row.set_text(c"tool", c"angular");
    row.set_point(c"a", a);
    row.set_point(c"b", b);
    row.set_point(c"c", c);
    row.set_number(c"offset", dist(b, c));
    for (i, hit) in hits.into_iter().enumerate() {
        if hit.anchor.is_some() {
            set_dimension_option(&mut row, c"anchors", i as i32, hit.anchor);
        }
    }
    Some(draft)
}

unsafe fn keep_pick(dest: &CStr, source: &CStr, point: V) {
    let pick = unsafe { tool_input(|input| input.saved_pick(point, source)) };
    unsafe { PlanEdit::from_raw(app().tool_options.get()) }.replace(dest, pick);
}

/// # Safety
/// Use on the active editor thread during a dimension gesture.
#[no_mangle]
pub unsafe extern "C" fn dim_motion(raw: V, keys: u64) -> V {
    if !on_editor_thread() {
        return raw;
    }
    let editor = app();
    let options = unsafe { PlanRef::from_raw(editor.tool_options.get()) };
    let variant = editor.variant.get();
    if variant == DIM_POINTS && !options.field(c"b").is_null() {
        editor.snap_active.set(false);
        return raw;
    }
    let ctrl = keys & 8 != 0 || keydown(17);
    let shift = keys & 4 != 0 || keydown(16);
    let suspend = keydown(83);
    let mut first = options.field(if variant == DIM_ANGLE { c"c" } else { c"a" });
    if first.is_null() && editor.drag.get() == 1 {
        first = options.field(c"press");
    }
    let origin = (!first.is_null()).then(|| first.xy());
    let position = {
        let _start = origin.map(|xy| TemporaryCell::new(&editor.start, xy));
        unsafe { snap_position(raw, origin.is_some(), ctrl, suspend, shift) }
    };
    let (cursor, snap) = unsafe {
        tool_input(|input| input.cursor(raw, position, editor.snap_kind.get(), !ctrl && !suspend))
    };
    let q = cursor.view().xy();
    if let Some(show) = snap {
        editor.snapped.set(q);
        editor.snap_kind.set(SNAP_END);
        editor.snap_active.set(show);
    }
    unsafe { PlanEdit::from_raw(editor.tool_options.get()) }.replace(c"cursor", cursor);
    q
}

pub(crate) fn insert_dimensions(
    mut plan: PlanEdit<'_>,
    level: &CStr,
    rows: Vec<json::Owned>,
) -> std::ops::Range<i32> {
    let first = plan.view().field(c"dimensions").count();
    for row in rows {
        plan.append_entity(c"dimensions", Some(level)).merge(row);
    }
    first..plan.view().field(c"dimensions").count()
}

fn native_rows(rows: Vec<json::Owned>) -> *mut Json {
    let mut array = json::Owned::empty_array();
    for row in rows {
        array.edit().append_owned(row);
    }
    array.into_raw()
}

/// # Safety
/// The active drawing, room graph and tool settings must be readable
/// on the editor thread for the duration of the calculation.
pub(crate) unsafe fn dimension_rows(cmd: i32, from: V, to: V) -> Vec<json::Owned> {
    if !on_editor_thread() {
        return Vec::new();
    }
    unsafe { tool_input(|input| input.draw(cmd, from, to)) }
}

/// # Safety
/// Same as dimension_rows. The caller owns the returned row array.
#[no_mangle]
pub unsafe extern "C" fn drawn_dimensions(cmd: i32, from: V, to: V) -> *mut Json {
    native_rows(unsafe { dimension_rows(cmd, from, to) })
}

/// # Safety
/// The drawing and current tool state are readable on this editor thread.
pub(crate) unsafe fn preview_dimensions(q: V) -> Option<Vec<json::Owned>> {
    if !on_editor_thread() {
        return None;
    }
    let cmd = app().variant.get();
    if !dim_tool(cmd) {
        return None;
    }
    Some(unsafe {
        tool_input(|input| input.preview(cmd, app().drag.get() == 1, app().start.get(), q))
    })
}

/// # Safety
/// Same as preview_dimensions. Release the returned tree after use.
#[no_mangle]
pub unsafe extern "C" fn dim_preview(q: V) -> *mut Json {
    unsafe { preview_dimensions(q) }.map_or(null_mut(), native_rows)
}

unsafe fn clear_dimension() {
    let mut options = unsafe { PlanEdit::from_raw(app().tool_options.get()) };
    for key in [c"a", c"b", c"c", c"start", c"cursor", c"press"] {
        options.unset(key);
    }
    app().snap_active.set(false);
    unsafe {
        redraw();
        status();
    }
}

/// Clearing the tool can dispatch editor messages. Only publish the
/// detached rows if the same tool and drawing are still current.
unsafe fn finish_dimension(rows: Vec<json::Owned>) {
    let Some(mark) = DrawingMark::capture() else {
        return;
    };
    let variant = app().variant.get();
    let options = app().tool_options.get();
    unsafe { clear_dimension() };
    if rows.is_empty()
        || !mark.current()
        || variant != app().variant.get()
        || options != app().tool_options.get()
    {
        return;
    }
    let level = unsafe { PlanRef::from_raw(plan()) }
        .field(c"levels")
        .at(app().level.get())
        .id()
        .to_owned();
    let added = insert_dimensions(unsafe { PlanEdit::from_raw(plan()) }, &level, rows);
    if added.is_empty() {
        return;
    }
    unsafe { select_one(null_mut()) };
    let dimensions = unsafe { PlanRef::from_raw(plan()) }.field(c"dimensions");
    for i in added.take(1 + app().others.as_array_of_cells().len()) {
        // SAFETY: selection changes only the editor's identity slots.
        unsafe { toggle_selection(dimensions.at(i).as_ptr().cast_mut()) };
    }
    unsafe { changed(true) };
}

fn tape_text(plan: PlanRef<'_>, a: V, b: V) -> std::ffi::CString {
    let d = sub(b, a);
    let fmt = plan.settings().property(c"dimStyle.fmt");
    let all = dimension_text(plan, fmt, length(d));
    let x = dimension_text(plan, fmt, fabs(d.x));
    let y = dimension_text(plan, fmt, fabs(d.y));
    let angle = fmod(360. + atan2(-d.y, d.x) * 180. / std::f64::consts::PI, 360.);
    std::ffi::CString::new(format!(
        "Distance {all}   ΔX {x}   ΔY {y}   Angle {angle:.1}°"
    ))
    .unwrap_or_default()
}

fn hint(
    cmd: i32,
    drawing: PlanRef<'_>,
    opts: PlanRef<'_>,
    dragging: bool,
    start: V,
    end: V,
    mouse: V,
) -> Option<Vec<u16>> {
    let first = !opts.field(c"a").is_null();
    let msg: &[u16] = match cmd {
        DIM_POINTS if !opts.field(c"b").is_null() => {
            wide_str!("Click to place the dimension line. Esc goes back.")
        }
        DIM_POINTS if first => wide_str!("Click the second point. Esc goes back."),
        DIM_POINTS => wide_str!("Pick two points, then click to position the line."),
        DIM_ANGLE if opts.field(c"c").is_null() => {
            wide_str!("Drag between straight edges or click the vertex and then both sides.")
        }
        DIM_ANGLE if first => wide_str!("Pick the second side of the angle."),
        DIM_ANGLE => wide_str!("Pick the first side of the angle."),
        DIM_TAPE if first || dragging || !opts.text(c"last").is_empty() => {
            let mut msg = vec![0; 384];
            if first || dragging {
                let a = if first { opts.point(c"a") } else { start };
                let b = if dragging {
                    end
                } else if !opts.field(c"cursor").is_null() {
                    opts.point(c"cursor")
                } else {
                    mouse
                };
                write_wide(&mut msg, &tape_text(drawing, a, b));
            } else {
                write_wide(&mut msg, opts.text(c"last"));
            }
            return Some(msg);
        }
        DIM_TAPE => wide_str!("Drag or click two points to measure without placing a dimension."),
        _ if first => wide_str!("Click the end of the measurement. Esc cancels."),
        DIM_END => {
            wide_str!("Click a wall to measure its run or draw across the features to measure.")
        }
        DIM_INTERIOR => {
            wide_str!("Click inside a room to measure both spans or draw across walls.")
        }
        _ => return None,
    };
    Some(msg.to_vec())
}

/// # Safety
/// The active plan and tool settings are readable. The status bar
/// borrows the returned message until the next hint on this thread.
#[no_mangle]
pub unsafe extern "C" fn dim_hint() -> *mut u16 {
    thread_local! {static BUFFER:std::cell::Cell<[u16;384]>=const{std::cell::Cell::new([0;384])};}
    if !on_editor_thread() {
        return null_mut();
    }
    let editor = app();
    let Some(text) = hint(
        editor.variant.get(),
        unsafe { PlanRef::from_raw(plan()) },
        unsafe { PlanRef::from_raw(editor.tool_options.get()) },
        editor.drag.get() == 1,
        editor.start.get(),
        editor.end.get(),
        editor.mouse.get(),
    ) else {
        return null_mut();
    };
    let mut msg = [0u16; 384];
    let n = text.len().min(msg.len() - 1);
    msg[..n].copy_from_slice(&text[..n]);
    BUFFER.with(|buffer| {
        buffer.set(msg);
        buffer.as_ptr().cast()
    })
}

unsafe fn finish_single(row: Option<json::Owned>) {
    if let Some(row) = row {
        unsafe { finish_dimension(vec![row]) };
    }
}

#[no_mangle]
pub unsafe extern "C" fn dim_click(q: V) -> bool {
    if !on_editor_thread() {
        return false;
    }
    let editor = app();
    let cmd = editor.variant.get();
    if !dim_tool(cmd) {
        return false;
    }
    if cmd == DIM_POINTS
        && !unsafe { PlanRef::from_raw(editor.tool_options.get()) }
            .field(c"b")
            .is_null()
    {
        let row = unsafe { tool_input(|input| input.pair(q)) };
        unsafe { finish_single(row) };
        return true;
    }
    let keys = if editor.press_button.get() == 1 {
        editor.press_keys.get()
    } else {
        0
    };
    let b = unsafe { dim_motion(q, keys) };
    let o = unsafe { PlanRef::from_raw(editor.tool_options.get()) };
    if cmd == DIM_ANGLE && !o.field(c"c").is_null() {
        if dist(o.point(c"c"), b) < 0.5 {
            return true;
        }
        if o.field(c"a").is_null() {
            unsafe {
                keep_pick(c"a", c"cursor", b);
                redraw();
                status();
            }
        } else {
            let row = unsafe { tool_input(|input| input.angle(b)) };
            unsafe { finish_single(row) };
        }
        return true;
    }
    if !o.field(c"a").is_null() {
        let a = o.point(c"a");
        if dist(a, b) >= 0.5 {
            unsafe { dim_draw(a, b) };
        }
        return true;
    }
    unsafe { PlanEdit::from_raw(editor.tool_options.get()) }.set_point(c"start", q);
    unsafe { keep_pick(c"press", c"cursor", b) };
    false
}

#[no_mangle]
pub unsafe extern "C" fn dim_draw(a: V, b: V) -> bool {
    if !on_editor_thread() {
        return false;
    }
    let editor = app();
    let cmd = editor.variant.get();
    if !dim_tool(cmd) {
        return false;
    }
    let opts = unsafe { PlanRef::from_raw(editor.tool_options.get()) };
    let started = !opts.field(c"start").is_null();
    let first = opts.field(c"a").is_null();
    let raw = if started { opts.point(c"start") } else { a };
    let movement = if started {
        dist(raw, editor.mouse.get())
    } else {
        dist(a, b)
    };
    let click = movement * fmax(0.02, tool_zoom()) <= 6. && first && editor.typed.get()[0] == 0;
    unsafe { PlanEdit::from_raw(editor.tool_options.get()) }.unset(c"start");
    if cmd == DIM_ANGLE {
        let row = if click {
            None
        } else {
            unsafe { tool_input(|input| input.edge_angle(raw, b)) }
        };
        if let Some(row) = row {
            unsafe { finish_dimension(vec![row]) };
        } else {
            unsafe { keep_pick(c"c", c"press", a) };
            if !click {
                unsafe { keep_pick(c"a", c"cursor", b) };
            }
            unsafe { PlanEdit::from_raw(editor.tool_options.get()) }.unset(c"press");
            unsafe {
                redraw();
                status();
            }
        }
        return true;
    }
    if click && cmd == DIM_END {
        let wall = unsafe { nearest_wall(raw, 12. / fmax(tool_zoom(), 0.02), null_mut()) };
        let result = unsafe {
            tool_input(|input| {
                let w = input.drawing.field(c"walls").resolve_child(wall);
                end_dimension(input.drawing, Some(input.faces), w, raw)
            })
        };
        if let Some(row) = result {
            unsafe { finish_dimension(vec![row]) };
            return true;
        }
    }
    if click && cmd == DIM_INTERIOR {
        let rows = unsafe {
            tool_input(|input| {
                let room = input.faces.room_at(raw);
                if room < 0 {
                    return None;
                }
                let walls = input.drawing.field(c"walls");
                Some(
                    [v(1., 0.), v(0., 1.)]
                        .into_iter()
                        .filter_map(|axis| {
                            room_span(input.level, input.faces, room, raw, axis, |wall| {
                                walls.resolve_child(wall)
                            })
                        })
                        .collect(),
                )
            })
        };
        if let Some(rows) = rows {
            unsafe { finish_dimension(rows) };
            return true;
        }
    }
    if click || cmd == DIM_POINTS {
        if first {
            unsafe { keep_pick(c"a", c"press", a) };
        }
        if !click && dist(a, b) >= 0.5 {
            unsafe { keep_pick(c"b", c"cursor", b) };
        }
        unsafe { PlanEdit::from_raw(editor.tool_options.get()) }.unset(c"press");
        unsafe {
            status();
            redraw();
        }
        return true;
    }
    if cmd == DIM_TAPE {
        let text = tape_text(unsafe { PlanRef::from_raw(plan()) }, a, b);
        unsafe { PlanEdit::from_raw(editor.tool_options.get()) }.set_text(c"last", &text);
        unsafe { clear_dimension() };
        return true;
    }
    let rows = unsafe { dimension_rows(cmd, a, b) };
    unsafe { finish_dimension(rows) };
    true
}

#[no_mangle]
pub unsafe extern "C" fn dim_key(key: i32) -> bool {
    if !on_editor_thread()
        || !dim_tool(app().variant.get())
        || app().drag.get() != 0
        || !matches!(key, 27 | 8)
    {
        return false;
    }
    let mut options = unsafe { PlanEdit::from_raw(app().tool_options.get()) };
    let Some(key) = [c"b", c"a", c"c"]
        .into_iter()
        .find(|key| !options.view().field(key).is_null())
    else {
        return false;
    };
    for name in [key, c"cursor", c"press"] {
        options.unset(name);
    }
    app().snap_active.set(false);
    unsafe {
        redraw();
        status();
    }
    true
}

unsafe fn removable_dimension(p: *mut Json, o: *mut Json, level: *mut i8, automatic: bool) -> bool {
    if !is(o, c"levelId".as_ptr().cast_mut(), level)
        || ((automatic as i32) != 0 && !flag(o, c"auto".as_ptr().cast_mut()))
    {
        return false;
    }
    let layer: *mut i8 = object_layer(p, o, dim_layer(p, o));
    return !flag(get(p, c"layerLocks".as_ptr().cast_mut()), layer)
        && ((automatic as i32) != 0 || (visible(p, layer, false) as i32) != 0);
}

#[no_mangle]
pub unsafe extern "C" fn can_remove_dimensions(automatic: bool) -> bool {
    let p: *mut Json = plan();
    let list: *mut Json = get(p, c"dimensions".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(list) {
            if removable_dimension(p, at(list, i), level_id(), automatic) {
                return true;
            }
            i += 1;
        }
    }
    return false;
}

#[no_mangle]
pub unsafe extern "C" fn remove_dimensions(p: *mut Json, level: *mut i8, automatic: bool) -> i32 {
    let list: *mut Json = get(p, c"dimensions".as_ptr().cast_mut());
    let mut n: i32 = 0;
    {
        let mut i: i32 = count(list) - 1;
        'cycle1: while i >= 0 {
            {
                let o: *mut Json = at(list, i);
                if !removable_dimension(p, o, level, automatic) {
                    {
                        i -= 1;
                        continue 'cycle1;
                    }
                }
                clear_layer(p, o);
                remove_at(list, i);
                n += 1;
            }
            i -= 1;
        }
    }
    return n;
}

#[no_mangle]
pub unsafe extern "C" fn dim_command(cmd: i32) -> bool {
    if dim_tool(cmd) {
        start_variant(DIMENSION, cmd, node(OBJECT));
    } else if cmd == DIM_AUTO_INSIDE || cmd == DIM_AUTO_ROOM {
        let mut where_: *mut Json = null_mut::<Json>();
        if cmd == DIM_AUTO_ROOM {
            where_ = node(ARRAY);
            {
                let mut i: i32 = 0;
                while i < app().faces.get().n {
                    {
                        let r: *mut Room = app().faces.get().room.offset(i as isize);
                        if room_selected(i) {
                            setstr(
                                push(where_, point((*r).label)),
                                c"room".as_ptr().cast_mut(),
                                id((*r).tag),
                            );
                        }
                    }
                    i += 1;
                }
            }
            if count(where_) == 0 {
                let i: i32 = room_at(app().faces.as_ptr(), app().mouse.get());
                if i < 0 {
                    drop(where_);
                    notice(wide_ptr!("Select a room or point inside one first."));
                    return true;
                }
                let r: *mut Room = app().faces.get().room.offset(i as isize);
                setstr(
                    push(where_, point((*r).label)),
                    c"room".as_ptr().cast_mut(),
                    id((*r).tag),
                );
            }
        }
        let n: i32 = auto_dimensions(plan(), level_id(), true, where_);
        drop(where_);
        if n >= 0 {
            select_one(null_mut::<Json>());
            changed(true);
        } else {
            notice(wide_ptr!(
                "This floor is too complex for automatic dimensions."
            ));
        }
    } else if cmd == DIM_DELETE_AUTO || cmd == DIM_DELETE_SHOWN {
        if !can_remove_dimensions(cmd == DIM_DELETE_AUTO) {
            return true;
        }
        if   cmd == DIM_DELETE_SHOWN  &&  native_prompt( app().main.get(), wide_ptr!("Delete the visible dimensions on this floor? Dimensions on hidden or locked layers will be kept."), wide_ptr!("Delete Dimensions"),  (1 | 48) as u32 ) != 1   {
return true;
}
        select_one(null_mut::<Json>());
        if remove_dimensions(plan(), level_id(), cmd == DIM_DELETE_AUTO) != 0 {
            changed(true);
        } else {
            update_ui();
        }
    } else if cmd == DIM_TEMP {
        setbool(
            app().prefs.get(),
            c"temporaryDimensions".as_ptr().cast_mut(),
            !option(
                app().prefs.get(),
                c"temporaryDimensions".as_ptr().cast_mut(),
                true,
            ),
        );
        preferences_save();
        update_ui();
        redraw();
    } else {
        return dim_edit_command(cmd);
    }
    return true;
}
