use crate::*;
use std::f64::consts::{PI, TAU};
use std::ffi::{CStr, CString};

const TRIMS: &CStr = c"cornerTrims";

#[derive(Clone, Copy)]
struct Corner {
    joint: V,
    p: V,
    a: V,
    b: V,
    na: V,
    nb: V,
    first: i32,
    second: i32,
    outside: bool,
    exterior: bool,
}

fn eligible(wall: PlanRef) -> bool {
    !wall.is_null() && matches!(wall.text(c"kind").to_bytes(), b"" | b"wall" | b"foundation")
}

fn intersect(a: V, u: V, b: V, d: V) -> Option<V> {
    let c = cross(u, d);
    if c.abs() < 1e-5 {
        return None;
    }
    Some(add(a, mul(u, cross(sub(b, a), d) / c)))
}

fn click_range() -> f64 {
    fmax(18., 24. / fmax(1e-6, tool_zoom()))
}

fn side(wall: PlanRef, normal: V) -> &'static CStr {
    if dot(perp(wall.direction()), normal) >= 0. {
        c"left"
    } else {
        c"right"
    }
}

fn is_end(w: PlanRef, q: V) -> bool {
    fmin(dist(q, w.point(c"a")), dist(q, w.point(c"b"))) <= 1.
}

#[derive(Clone, Copy)]
struct Span {
    a: V,
    b: V,
    wall: i32,
}

pub(crate) struct CornerGraph<'a> {
    walls: PlanRef<'a>,
    faces: FaceView<'a>,
    spans: Vec<Span>,
    max_width: f64,
}

impl<'a> CornerGraph<'a> {
    pub(crate) fn new(plan: PlanRef<'a>, faces: FaceView<'a>) -> Self {
        let walls = plan.field(c"walls");
        let indices: std::collections::HashMap<_, _> = walls
            .children()
            .enumerate()
            .map(|(i, w)| (w.as_ptr(), i as i32))
            .collect();
        let mut spans = Vec::new();
        let mut max_width = 0.;
        for edge in faces.edges() {
            // Only compare the detection graph's identity, never follow it.
            let Some(&index) = indices.get(&edge.wall.cast_const()) else {
                continue;
            };
            let wall = walls.at(index);
            max_width = fmax(max_width, wall.num(c"thickness"));
            if eligible(wall) {
                spans.push(Span {
                    a: edge.a,
                    b: edge.b,
                    wall: index,
                });
            }
        }
        Self {
            walls,
            faces,
            spans,
            max_width,
        }
    }

    // Each directed stretch starts one turn. The nearest counterclockwise
    // neighbor determines its corner, even midway along a continuous wall.
    fn turn(&self, index: usize, joint: V, other: V) -> Option<Corner> {
        let u = unit(sub(other, joint));
        let first = self.spans[index].wall;
        let mut angle = TAU;
        let mut next = None;
        for (j, t) in self.spans.iter().enumerate() {
            if j == index {
                continue;
            }
            let dir = if dist(t.a, joint) < 0.05 {
                unit(sub(t.b, joint))
            } else if dist(t.b, joint) < 0.05 {
                unit(sub(t.a, joint))
            } else {
                continue;
            };
            let mut a = cross(u, dir).atan2(dot(u, dir));
            if a <= 1e-7 {
                a += TAU;
            }
            if a < angle {
                angle = a;
                next = Some((dir, t.wall));
            }
        }
        let (d, second) = next?;
        if first == second || angle < PI / 18. || (PI - angle).abs() < PI / 18. {
            return None;
        }
        let na = perp(u);
        let nb = mul(perp(d), -1.);
        let t1 = self.walls.at(first).num(c"thickness");
        let t2 = self.walls.at(second).num(c"thickness");
        let p = intersect(
            add(joint, mul(na, t1 * 0.5)),
            u,
            add(joint, mul(nb, t2 * 0.5)),
            d,
        )?;
        if dist(p, joint) > 4. * fmax(t1, t2) + 1. {
            return None;
        }
        let exterior = self.faces.room_at(add(p, mul(unit(add(na, nb)), 2.))) < 0;
        Some(Corner {
            joint,
            p,
            a: u,
            b: d,
            na,
            nb,
            first,
            second,
            outside: angle > PI,
            exterior,
        })
    }

    fn corners(&self, nearby: Option<(V, f64)>) -> Vec<Corner> {
        let mut list = Vec::new();
        for (i, e) in self.spans.iter().enumerate() {
            if dist(e.a, e.b) < 0.01 {
                continue;
            }
            for (joint, other) in [(e.a, e.b), (e.b, e.a)] {
                if nearby.is_some_and(|(p, r)| dist(joint, p) > r) {
                    continue;
                }
                if let Some(turn) = self.turn(i, joint, other) {
                    list.push(turn);
                }
            }
        }
        list
    }

    fn clicked(&self, pos: V, tolerance: f64) -> Option<Corner> {
        let candidates = self.corners(Some((pos, tolerance + 4. * self.max_width + 1.)));
        nearest(&candidates, pos, tolerance)
    }

    fn host(&self, item: PlanRef) -> Option<i32> {
        self.walls.id_index(item.text(c"wallId"))
    }

    fn resolve(&self, item: PlanRef, corners: &[Corner]) -> Option<Corner> {
        let host = self.host(item);
        if let Some(index) = host {
            let wall = self.walls.at(index);
            if wall.is(c"levelId", item.text(c"levelId")) && item.has(c"end") && item.has(c"side") {
                let joint = wall.point(item.text(c"end"));
                for &c in corners {
                    if dist(c.joint, joint) > 1. {
                        continue;
                    }
                    if (index == c.first && item.is(c"side", side(wall, c.na)))
                        || (index == c.second && item.is(c"side", side(wall, c.nb)))
                    {
                        return Some(c);
                    }
                }
            }
        }
        nearest(
            corners,
            item.point(c"at"),
            if host.is_some() { 6. } else { 24. },
        )
    }

    pub(crate) fn outline(&self, plan: PlanRef, item: PlanRef) -> Option<[V; 6]> {
        let near = self
            .host(item)
            .map(|i| (self.walls.at(i).point(item.text(c"end")), 1.));
        let c = self.resolve(item, &self.corners(near))?;
        let size = TrimSize::read(plan, item);
        c.section(size.width, size.width, size.thickness)
    }
}

fn nearest(list: &[Corner], p: V, mut tolerance: f64) -> Option<Corner> {
    let mut best = None;
    for &c in list {
        let d = dist(c.p, p);
        if d <= tolerance {
            best = Some(c);
            tolerance = d;
        }
    }
    best
}

struct Attachment {
    at: V,
    exterior: bool,
    wall: CString,
    end: &'static CStr,
    side: &'static CStr,
}

impl Attachment {
    fn write(&self, mut row: PlanEdit) {
        row.set_point(c"at", self.at);
        row.set_flag(c"exterior", self.exterior);
        row.set_text(c"wallId", &self.wall);
        row.set_text(c"end", self.end);
        row.set_text(c"side", self.side);
    }
}

impl Corner {
    fn attachment(self, walls: PlanRef) -> Attachment {
        let first = walls.at(self.first);
        let second = walls.at(self.second);
        let (wall, n) = if is_end(first, self.joint) || !is_end(second, self.joint) {
            (first, self.na)
        } else {
            (second, self.nb)
        };
        let end = if dist(self.joint, wall.point(c"a")) <= dist(self.joint, wall.point(c"b")) {
            c"a"
        } else {
            c"b"
        };
        let snap = |x: f64| (x * 1000.).round() * 0.001;
        Attachment {
            at: v(snap(self.p.x), snap(self.p.y)),
            exterior: self.exterior,
            wall: wall.id().to_owned(),
            end,
            side: side(wall, n),
        }
    }

    fn section(self, a: f64, b: f64, t: f64) -> Option<[V; 6]> {
        if ![a, b, t].into_iter().all(|x| x > 0. && x.is_finite()) {
            return None;
        }
        let miter = intersect(
            add(self.p, mul(self.na, t)),
            self.a,
            add(self.p, mul(self.nb, t)),
            self.b,
        )?;
        if dist(self.p, miter) > t * 20. {
            return None;
        }
        let first = add(self.p, mul(self.a, a));
        let last = add(self.p, mul(self.b, b));
        Some([
            first,
            self.p,
            last,
            add(last, mul(self.nb, t)),
            miter,
            add(first, mul(self.na, t)),
        ])
    }

    fn extents(self, plan: PlanRef, level: PlanRef, item: PlanRef) -> Range1 {
        let top = |index| {
            let wall = plan.field(c"walls").at(index);
            wall_height_at(wall, dist(wall.point(c"a"), self.joint))
        };
        let platform = self.exterior && !plan.field(c"levels").at(0).same_node(level);
        let bottom = if platform {
            -level.num(c"floorThickness")
        } else {
            0.
        };
        Range1 {
            lo: item.number(c"bottom", bottom),
            hi: item.number(c"top", fmin(top(self.first), top(self.second))),
        }
    }
}

fn defaults(plan: PlanRef, quoin: bool) -> PlanRef {
    plan.settings()
        .field(if quoin { c"quoins" } else { c"cornerBoards" })
}

struct TrimSize {
    width: f64,
    thickness: f64,
    block: f64,
    gap: f64,
}
impl TrimSize {
    fn read(plan: PlanRef, item: PlanRef) -> Self {
        Self::for_kind(plan, item, item.is(c"kind", c"quoin"))
    }
    fn for_kind(plan: PlanRef, item: PlanRef, quoin: bool) -> Self {
        let settings = defaults(plan, quoin);
        let measure = |key: &CStr, n| item.number(key, settings.number(key, n));
        Self {
            width: measure(c"width", if quoin { 12. } else { 3.5 }),
            thickness: measure(c"thickness", if quoin { 1. } else { 0.75 }),
            block: measure(c"blockHeight", 8.),
            gap: fmax(0., measure(c"gap", 1.)),
        }
    }
}

fn remove_trim(plan: &mut PlanEdit, index: i32, active: bool) {
    let item = plan.view().field(TRIMS).at(index);
    let identity = item.as_ptr().cast_mut();
    if active && !identity.is_null() && selected(identity) {
        let editor = app();
        editor.context_selection.set(false);
        editor.dim_extensions.set(false);
        editor.toggle_item(identity);
    }
    if item.id().is_empty() {
        plan.field(TRIMS).remove(index);
    } else {
        erase_row(PlanRef::empty(), plan, TRIMS, index);
    }
}

pub(crate) fn repair_trim(library: PlanRef, mut plan: PlanEdit, migration: bool) {
    if migration && !library.field(c"trim").is_null() {
        migrate_trim(library, plan.reborrow());
    }
    let n = plan.view().field(TRIMS).count();
    if n == 0 {
        return;
    }
    let active =
        editor_available() && !rendering_copy() && app().doc.get().plan == plan.as_mut_ptr();
    for index in (0..n).rev() {
        let o = plan.view().field(TRIMS).at(index);
        if o.id().is_empty()
            || !o.has(c"at")
            || plan
                .view()
                .field(c"levels")
                .find_id(o.text(c"levelId"))
                .is_null()
        {
            remove_trim(&mut plan, index, active);
        }
    }
    for i in 0..plan.view().field(c"levels").count() {
        // Finish all geometry reads before editing tags or erasing rows.
        // Reverse order keeps each recorded slot valid after removals.
        let changes = {
            let drawing = plan.view();
            let level = drawing.field(c"levels").at(i).id();
            let rows = drawing.field(TRIMS);
            let indices: Vec<_> = (0..rows.count())
                .rev()
                .filter(|&j| rows.at(j).is(c"levelId", level))
                .collect();
            if indices.is_empty() {
                continue;
            }
            let faces = DetectedFaces::new(drawing, level);
            if faces.limited() {
                continue;
            }
            let graph = CornerGraph::new(drawing, FaceView::detected(&faces));
            let corners = graph.corners(None);
            indices
                .into_iter()
                .map(|j| {
                    let anchor = graph
                        .resolve(rows.at(j), &corners)
                        .map(|c| c.attachment(graph.walls));
                    (j, anchor)
                })
                .collect::<Vec<_>>()
        };
        for (index, anchor) in changes {
            if let Some(anchor) = anchor {
                let mut row = plan.field(TRIMS).into_at(index);
                if !row.view().is(c"kind", c"quoin") {
                    row.set_text(c"kind", c"board");
                }
                anchor.write(row);
            } else if !migration {
                remove_trim(&mut plan, index, active);
            }
        }
    }
}

/// # Safety
/// The caller lends an exclusive drawing and readable scene catalog.
#[no_mangle]
pub unsafe extern "C" fn normalize_trim(p: *mut Json, migration: bool) {
    if p.is_null() {
        return;
    }
    let library = if migration {
        unsafe { PlanRef::from_raw(scene_library().data) }
    } else {
        PlanRef::empty()
    };
    repair_trim(library, unsafe { PlanEdit::from_raw(p) }, migration);
}

#[derive(Default)]
pub(crate) struct PlacedTrim {
    pub count: i32,
    pub last: Option<i32>,
}

pub(crate) fn place_trims(
    mut plan: PlanEdit,
    level_index: i32,
    faces: FaceView,
    quoin: bool,
    pos: Option<V>,
) -> PlacedTrim {
    let mut result = PlacedTrim::default();
    let level = plan.view().field(c"levels").at(level_index);
    if level.is_null() {
        return result;
    }
    let level = level.id().to_owned();
    let kind = if quoin { c"quoin" } else { c"board" };
    let candidates = {
        let graph = CornerGraph::new(plan.view(), faces);
        let corners = if let Some(pos) = pos {
            graph.clicked(pos, click_range()).into_iter().collect()
        } else {
            let inner = defaults(plan.view(), quoin).flag(c"insideCorners");
            graph
                .corners(None)
                .into_iter()
                .filter(|c| c.exterior && (c.outside || inner))
                .collect::<Vec<_>>()
        };
        corners
            .into_iter()
            .map(|c| (c.p, c.attachment(graph.walls)))
            .collect::<Vec<_>>()
    };
    for (p, anchor) in candidates {
        let rows = plan.view().field(TRIMS);
        let found = rows.children().position(|item| {
            item.is(c"levelId", &level) && item.is(c"kind", kind) && dist(item.point(c"at"), p) < 1.
        });
        if let Some(index) = found {
            result.last = Some(index as i32);
            continue;
        }
        let index = rows.count();
        let mut row = plan.append_entity(TRIMS, Some(&level));
        if row.view().is_null() {
            break;
        }
        row.set_text(c"kind", kind);
        anchor.write(row);
        result.count += 1;
        result.last = Some(index);
    }
    result
}

/// # Safety
/// The drawing is exclusive, level is an identity, and the graph's
/// arrays stay live. Optional input and output slots must be valid.
#[no_mangle]
pub unsafe extern "C" fn place_corner_trims(
    p: *mut Json,
    level: *mut Json,
    faces: *mut Faces,
    quoin: bool,
    pos: *mut V,
    last: *mut *mut Json,
) -> i32 {
    let (mut drawing, graph, position) = unsafe {
        (
            PlanEdit::from_raw(p),
            FaceView::from_raw(faces),
            pos.as_ref().copied(),
        )
    };
    let result = drawing
        .view()
        .field(c"levels")
        .child_index(level)
        .map(|i| place_trims(drawing.reborrow(), i, graph, quoin, position))
        .unwrap_or_default();
    if !last.is_null() {
        let item = result
            .last
            .map_or(null_mut(), |i| drawing.field(TRIMS).at(i).as_mut_ptr());
        unsafe {
            last.write(item);
        }
    }
    result.count
}

pub(crate) fn preview_corner(
    drawing: PlanRef,
    faces: FaceView,
    quoin: bool,
    pos: V,
) -> Option<[V; 6]> {
    if !corner_tool() || drawing.field(c"layerLocks").flag(c"corner-trim") {
        return None;
    }
    let c = CornerGraph::new(drawing, faces).clicked(pos, click_range())?;
    let size = TrimSize::for_kind(drawing, PlanRef::empty(), quoin);
    c.section(size.width, size.width, size.thickness)
}

/// # Safety
/// The active editor drawing and detection graph are readable. A non-null
/// output points to six writable vertices, separate from the inputs.
#[no_mangle]
pub unsafe extern "C" fn corner_preview(pos: V, q: *mut V) -> bool {
    if q.is_null() || !editor_available() {
        return false;
    }
    let (drawing, faces) = unsafe {
        (
            PlanRef::from_raw(plan()),
            FaceView::from_raw(app().faces.as_ptr()),
        )
    };
    let Some(points) = preview_corner(drawing, faces, app().variant.get() == TRIM_QUOIN, pos)
    else {
        return false;
    };
    unsafe {
        q.cast::<[V; 6]>().write(points);
    }
    true
}

/// # Safety
/// The drawing, trim and graph are readable and stable. A non-null
/// output points to six writable vertices, separate from the inputs.
#[no_mangle]
pub unsafe extern "C" fn corner_outline(
    p: *mut Json,
    o: *mut Json,
    f: *mut Faces,
    q: *mut V,
) -> bool {
    if q.is_null() || o.is_null() {
        return false;
    }
    let (plan, item, faces) = unsafe {
        (
            PlanRef::from_raw(p),
            PlanRef::from_raw(o),
            FaceView::from_raw(f),
        )
    };
    let Some(points) = CornerGraph::new(plan, faces).outline(plan, item) else {
        return false;
    };
    unsafe {
        q.cast::<[V; 6]>().write(points);
    }
    true
}

pub(crate) fn corner_quantities(
    plan: PlanRef,
    level: PlanRef,
    faces: FaceView,
    mut rows: PlanEdit,
    scope: PlanRef,
) {
    let items = plan.field(TRIMS);
    if items.count() == 0 {
        return;
    }
    let graph = CornerGraph::new(plan, faces);
    let corners = graph.corners(None);
    let mut board = 0.;
    let mut blocks = 0.;
    for item in items.children() {
        if !item.is(c"levelId", level.id())
            || (!scope.is_null() && scope.field(c"refs").find_id(item.id()).is_null())
        {
            continue;
        }
        let Some(c) = graph.resolve(item, &corners) else {
            continue;
        };
        let Range1 { lo, hi } = c.extents(plan, level, item);
        if hi - lo <= 0.25 {
            continue;
        }
        if item.is(c"kind", c"quoin") {
            let size = TrimSize::read(plan, item);
            if size.block > 0.01 {
                blocks += clamp(
                    ((hi - lo + size.gap + 1e-6) / (size.block + size.gap)).floor(),
                    0.,
                    500.,
                );
            }
        } else {
            board += (hi - lo) / 6.;
        }
    }
    for (code, label, unit, amount, cost) in [
        (
            c"trim-corner-board",
            c"Corner boards",
            c"lf",
            board * 1.1,
            2.4,
        ),
        (c"trim-quoin", c"Quoin blocks", c"ea", blocks, 18.),
    ] {
        if let Some(mut row) = add_quantity(&mut rows, c"Exterior Trim", code, label, unit, amount)
        {
            row.set_number(c"unitCost", cost);
        }
    }
}

/// # Safety
/// The caller lends a readable drawing, level, graph and optional scope,
/// and an exclusive, independent output object.
#[no_mangle]
pub unsafe extern "C" fn corner_costs(
    p: *mut Json,
    level: *mut Json,
    f: *mut Faces,
    rows: *mut Json,
    scope: *mut Json,
) {
    unsafe {
        corner_quantities(
            PlanRef::from_raw(p),
            PlanRef::from_raw(level),
            FaceView::from_raw(f),
            PlanEdit::from_raw(rows),
            PlanRef::from_raw(scope),
        );
    }
}

fn draw_corner(
    out: &mut SceneOutput<'_>,
    lookup: SurfaceLookup,
    level: PlanRef,
    item: PlanRef,
    c: Corner,
) {
    let Range1 { lo, hi } = c.extents(lookup.plan, level, item);
    if hi - lo <= 0.25 {
        return;
    }
    let z = level.num(c"elevation");
    let quoin = item.is(c"kind", c"quoin");
    let size = TrimSize::read(lookup.plan, item);
    let mut material = item.text(c"material");
    if material.is_empty() {
        material = if quoin {
            let wall = lookup.plan.field(c"walls").at(c.first);
            lookup.default_for(wall, side(wall, c.na))
        } else {
            c"trim-white"
        };
    }
    let rgb = out.surface(c"trim", material, if quoin { 11971225 } else { 16381679 });
    let mut board = |a, b, bottom, top| {
        if top <= bottom {
            return;
        }
        if let Some(points) = c.section(a, b, size.thickness) {
            out.sheet(&SheetProfile::new(&points), top, top - bottom, rgb);
        }
    };
    if !quoin {
        board(size.width, size.width, z + lo, z + hi);
        return;
    }
    let d = defaults(lookup.plan, true);
    let mut style = item.text(c"style");
    if style.is_empty() {
        style = d.text(c"style");
    }
    if style.is_empty() {
        style = c"staggered";
    }
    if size.block <= 0.01 {
        return;
    }
    let swap = item.option(c"swap", d.flag(c"swap"));
    for j in 0..500 {
        let y = lo + j as f64 * (size.block + size.gap);
        if y + size.block > hi + 1e-6 {
            break;
        }
        let odd = (j % 2 == 1) != swap;
        let (mut a, mut b) = (size.width, size.width);
        if style == c"staggered" {
            if odd {
                a *= 0.5;
            } else {
                b *= 0.5;
            }
        } else if style == c"mirrored" && odd {
            a *= 0.5;
            b *= 0.5;
        }
        board(a, b, z + y, z + y + size.block);
    }
}

/// # Safety
/// The active scene, its exclusive material book and triangle callback
/// context stay live. The callback leaves the input drawing, detection
/// graph, library, level and sink unchanged.
#[no_mangle]
pub unsafe extern "C" fn corner_model(s: *mut Scene) {
    if s.is_null() {
        return;
    }
    let (lookup, level, faces) = unsafe {
        (
            SurfaceLookup::read((*s).lib, (*s).plan),
            PlanRef::from_raw((*s).level),
            FaceView::from_raw((*s).faces),
        )
    };
    let items = lookup.plan.field(TRIMS);
    if items.count() == 0 {
        return;
    }
    let graph = CornerGraph::new(lookup.plan, faces);
    let corners = graph.corners(None);
    for item in items.children() {
        if !item.is(c"levelId", level.id())
            || !item_visible(lookup.plan, TRIMS, item, c"corner-trim", true)
        {
            continue;
        }
        let Some(c) = graph.resolve(item, &corners) else {
            continue;
        };
        // SAFETY: the owner is from the scene drawing and remains valid
        // for the material book. No scene reference crosses a callback.
        let mut out = unsafe { SceneOutput::bind(s, item.as_ptr().cast_mut()) };
        draw_corner(&mut out, lookup, level, item, c);
    }
}

#[no_mangle]
pub unsafe extern "C" fn corner_specification(o: *mut Json) -> bool {
    if o.is_null() || !(strcmp(entity_group(plan(), o), c"cornerTrims".as_ptr().cast_mut()) == 0) {
        return false;
    }
    let quoin: bool = is(o, c"kind".as_ptr().cast_mut(), c"quoin".as_ptr().cast_mut());
    let p: *mut Json = plan();
    let l: *mut Json = floor_data();
    let materials: *mut Json = finish_choices(null_mut::<i8>(), null_mut::<i8>());
    let draft: *mut Json = copy(o);
    let def: *mut Json = copy(get(
        get(scene_library().data, c"trim".as_ptr().cast_mut()),
        if (quoin as i32) != 0 {
            c"quoin".as_ptr().cast_mut()
        } else {
            c"board".as_ptr().cast_mut()
        },
    ));
    let drawing = PlanRef::from_raw(p);
    PlanEdit::from_raw(def).merge_from(defaults(drawing, quoin));
    let graph = CornerGraph::new(drawing, FaceView::from_raw(app().faces.as_ptr()));
    let item = PlanRef::from_raw(o);
    let level = PlanRef::from_raw(l);
    let Range1 { lo, hi } = graph
        .resolve(item, &graph.corners(None))
        .map(|c| c.extents(drawing, level, item))
        .unwrap_or(Range1 {
            lo: 0.,
            hi: level.num(c"height"),
        });
    setbool(
        draft,
        c"autoTop".as_ptr().cast_mut(),
        get(o, c"top".as_ptr().cast_mut()).is_null(),
    );
    setbool(
        draft,
        c"autoBottom".as_ptr().cast_mut(),
        get(o, c"bottom".as_ptr().cast_mut()).is_null(),
    );
    let mut f: [Setting; 12] = [
        Setting {
            page: wide_ptr!("Size and position"),
            path: c"width".as_ptr().cast_mut(),
            label: wide_ptr!("Width"),
            type_: POSITIVE,
            initial: if (quoin as i32) != 0 { 12.0f64 } else { 3.5f64 },
            min: 0.5f64,
            max: 96.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Size and position"),
            path: c"thickness".as_ptr().cast_mut(),
            label: wide_ptr!("Thickness"),
            type_: POSITIVE,
            initial: if (quoin as i32) != 0 { 1.0f64 } else { 0.75f64 },
            min: 0.01f64,
            max: 24.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Size and position"),
            path: c"autoTop".as_ptr().cast_mut(),
            label: wide_ptr!("Follow wall height"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Size and position"),
            path: c"top".as_ptr().cast_mut(),
            label: wide_ptr!("Top"),
            type_: DISTANCE,
            initial: hi,
            min: -1200i32 as f64,
            max: 2400.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Size and position"),
            path: c"autoBottom".as_ptr().cast_mut(),
            label: wide_ptr!("Follow floor"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Size and position"),
            path: c"bottom".as_ptr().cast_mut(),
            label: wide_ptr!("Bottom"),
            type_: DISTANCE,
            initial: lo,
            min: -1200i32 as f64,
            max: 2400.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Size and position"),
            path: c"material".as_ptr().cast_mut(),
            label: wide_ptr!("Material"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: materials,
        },
        Setting {
            page: wide_ptr!("Size and position"),
            path: c"reset".as_ptr().cast_mut(),
            label: wide_ptr!("Use plan defaults"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Quoins"),
            path: c"blockHeight".as_ptr().cast_mut(),
            label: wide_ptr!("Block height"),
            type_: POSITIVE,
            initial: 8.0f64,
            min: 0.5f64,
            max: 120.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Quoins"),
            path: c"gap".as_ptr().cast_mut(),
            label: wide_ptr!("Spacing"),
            type_: DISTANCE,
            initial: 1.0f64,
            min: 0.0f64,
            max: 120.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Quoins"),
            path: c"style".as_ptr().cast_mut(),
            label: wide_ptr!("Style"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"uniform=Uniform|staggered=Staggered|mirrored=Mirrored"
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Quoins"),
            path: c"swap".as_ptr().cast_mut(),
            label: wide_ptr!("Swap sides"),
            type_: CHECK_BOX,
            ..Default::default()
        },
    ];
    let mut ui: Inspector = Inspector {
        title: if (quoin as i32) != 0 {
            wide_ptr!("Quoin Specification")
        } else {
            wide_ptr!("Corner Board Specification")
        },
        target: draft,
        fields: &raw mut f as *mut Setting,
        count: (if (quoin as i32) != 0 {
            ((size_of::<[Setting; 12]>() / size_of::<Setting>()) as i32)
        } else {
            8
        }),
        defaults: def,
        ..Default::default()
    };
    if inspect_settings(&raw mut ui) {
        let reset: bool = flag(draft, c"reset".as_ptr().cast_mut());
        let top: bool = flag(draft, c"autoTop".as_ptr().cast_mut());
        let bottom: bool = flag(draft, c"autoBottom".as_ptr().cast_mut());
        unset(draft, c"reset".as_ptr().cast_mut());
        unset(draft, c"autoTop".as_ptr().cast_mut());
        unset(draft, c"autoBottom".as_ptr().cast_mut());
        if !top && get(draft, c"top".as_ptr().cast_mut()).is_null() {
            setnum(draft, c"top".as_ptr().cast_mut(), hi);
        }
        if !bottom && get(draft, c"bottom".as_ptr().cast_mut()).is_null() {
            setnum(draft, c"bottom".as_ptr().cast_mut(), lo);
        }
        if !reset
            && !top
            && !bottom
            && num(draft, c"top".as_ptr().cast_mut())
                <= num(draft, c"bottom".as_ptr().cast_mut()) + 0.25f64
        {
            notice(wide_ptr!("The top must be above the bottom."));
        } else {
            merge_fields(o, draft);
            if reset {
                {
                    let mut i: i32 = 0;
                    while (i < ((size_of::<[Setting; 12]>() / size_of::<Setting>()) as i32)) {
                        unset(o, f[i as usize].path);
                        i += 1;
                    }
                }
            }
            if top {
                unset(o, c"top".as_ptr().cast_mut());
            }
            if bottom {
                unset(o, c"bottom".as_ptr().cast_mut());
            }
            changed(true);
        }
    }
    drop(draft);
    release_finish_choices(materials);
    drop(def);
    return true;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drawing() -> json::Owned {
        json::Owned::from_bytes(
            br#"{"levels":[{"id":"L","height":96}],"walls":[
            {"id":"s","levelId":"L","a":{},"b":{"x":200},"height":96,"thickness":6},
            {"id":"e","levelId":"L","a":{"x":200},"b":{"x":200,"y":100},"height":96,"thickness":6},
            {"id":"n","levelId":"L","a":{"x":200,"y":100},"b":{"y":100},"height":96,"thickness":6},
            {"id":"w","levelId":"L","a":{"y":100},"b":{},"height":96,"thickness":6}
        ]}"#,
        )
        .unwrap()
    }

    #[test]
    fn placement_rejects_foreign_edges_and_missing_floors() {
        let original = drawing();
        let mut plan = drawing();
        let other = DetectedFaces::new(original.view(), c"L");
        let graph = FaceView::detected(&other);
        assert_eq!(place_trims(plan.edit(), 0, graph, false, None).count, 0);
        assert!(plan.view().field(TRIMS).is_null());
        let faces = DetectedFaces::new(plan.view(), c"L");
        let graph = FaceView::detected(&faces);
        assert_eq!(place_trims(plan.edit(), -1, graph, false, None).count, 0);
        assert_eq!(place_trims(plan.edit(), 0, graph, false, None).count, 4);
        assert_eq!(place_trims(plan.edit(), 0, graph, false, None).count, 0);
        let geometry = CornerGraph::new(plan.view(), graph);
        for item in plan.view().field(TRIMS).children() {
            let shape = geometry.outline(plan.view(), item).unwrap();
            assert_eq!(shape.len(), 6);
            assert!(shape.iter().all(|v| v.x.is_finite() && v.y.is_finite()));
        }
    }

    #[test]
    fn migration_keeps_unresolved_anchors_until_normal_cleanup() {
        let mut plan = drawing();
        plan.edit().replace(TRIMS,json::Owned::from_bytes(br#"[{},{"id":"bad","levelId":"B","at":{}},{"id":"orphan","levelId":"L","at":{"x":900}},{"id":"ok","levelId":"L","at":{"x":-3,"y":-3}}]"#).unwrap());
        repair_trim(PlanRef::empty(), plan.edit(), true);
        assert_eq!(plan.view().field(TRIMS).count(), 2);
        repair_trim(PlanRef::empty(), plan.edit(), false);
        let rows = plan.view().field(TRIMS);
        assert_eq!(rows.count(), 1);
        assert_eq!(rows.at(0).id(), c"ok");
        assert!(rows.at(0).is(c"kind", c"board"));
        assert!(rows.at(0).flag(c"exterior"));
    }
}
