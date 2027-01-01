use crate::*;
use std::ffi::CStr;
const POINTS: [&CStr; 14] = [
    c"a",
    c"b",
    c"at",
    c"tip",
    c"baseA",
    c"baseB",
    c"start",
    c"end",
    c"center",
    c"origin",
    c"labelAt",
    c"refPoint",
    c"p",
    c"c",
];
const PATHS: [&CStr; 9] = [
    c"pts",
    c"mid",
    c"outline",
    c"points",
    c"polygon",
    c"vertices",
    c"path",
    c"breaks",
    c"perimeter",
];
/// These three annotations depend on editor caches. Defer the lookup
/// until the item has been classified, so reading an ordinary object
/// never borrows a graph that may need refreshing.
enum CachedLayout {
    LivingArea,
    Schedule,
    RoomLabel,
}

fn point_extent(points: impl IntoIterator<Item = V>) -> Bounds {
    let mut bounds = Bounds::default();
    for point in points {
        grow(&mut bounds, point);
    }
    bounds
}

fn centered_extent(center: V, radius: V) -> Bounds {
    point_extent([sub(center, radius), add(center, radius)])
}

fn item_extent(
    library: PlanRef<'_>,
    drawing: PlanRef<'_>,
    level: i32,
    row: PlanRef<'_>,
    cached: impl FnOnce(CachedLayout) -> Bounds,
) -> Bounds {
    if row.is_null() {
        return Bounds::default();
    }
    if drawing.field(c"terrain").same_node(row) {
        return site_extent(library, drawing, true);
    }
    if drawing.field(c"foundation").same_node(row) {
        return point_extent(
            footing_layout(library, drawing)
                .outlines
                .into_iter()
                .flatten(),
        );
    }
    let identity = row.as_ptr().cast_mut();
    let sun = source_angle(drawing, identity);
    if sun.same_node(row) {
        let r = fmax(12., row.num(c"length") * 1.4);
        return centered_extent(row.point(c"at"), v(r, r));
    }
    if !sun.is_null() {
        return point_extent(
            row.children()
                .flat_map(|ring| ring.children())
                .map(PlanRef::xy),
        );
    }
    let mut bounds = Bounds::default();
    if row.has(c"pts")
        && matches!(
            row.text(c"kind").to_bytes(),
            b"circle" | b"ellipse" | b"spline" | b"arc"
        )
    {
        include_shape(&mut bounds, row);
        return bounds;
    }
    if row.has(c"shape")
        && row.has(c"x")
        && drawing.field(c"piers").find_id(row.id()).same_node(row)
    {
        return point_extent(PierOutline::read(row).points().iter().copied());
    }
    let radius = row.num(c"r");
    if row.has(c"c") && radius > 0. {
        return centered_extent(row.point(c"c"), v(radius, radius));
    }
    if row.has(c"type")
        && row.has(c"width")
        && !drawing.field(c"stairs").find_id(row.id()).is_null()
    {
        return stair_profile(drawing, row).box_;
    }
    if row.has(c"center") && row.has(c"planeId") {
        let roof = roof_above(
            drawing,
            row.text(c"levelId"),
            row.point(c"center"),
            Some(row.text(c"planeId")),
        );
        if !roof.is_null() {
            return point_extent(SkyOutline::read(row, roof).points().iter().copied());
        }
    }
    if drawing
        .field(c"livingAreaLabels")
        .field(drawing.field(c"levels").at(level).id())
        .same_node(row)
    {
        return cached(CachedLayout::LivingArea);
    }
    if row.has(c"scheduleId") && row.has(c"at") {
        return cached(CachedLayout::Schedule);
    }
    if row.has(c"position") && row.has(c"target") {
        let section = row.field(c"section");
        return if section.is_null() {
            point_extent([c"position", c"target"].map(|key| camera_plan_point(row, key)))
        } else {
            point_extent([section.point(c"a"), section.point(c"b")])
        };
    }
    if row.has(c"offset")
        && row.has(c"a")
        && !row.has(c"wallId")
        && drawing.field(c"dimensions").child_index(identity).is_some()
    {
        return DimensionLayout::new(library, drawing, row).bounds();
    }
    if row.has(c"def") && row.has(c"at") {
        return block_extent(library, drawing, row);
    }
    if row.has(c"src") && !imported_source(drawing, row).is_null() {
        return import_extent(drawing, row);
    }
    if row.is(c"kind", c"text") && row.has(c"at") {
        return point_extent(NoteLayout::new(library, drawing, row).corners());
    }
    if let Some((a, b)) = member_ends(row) {
        return point_extent([a, b]);
    }
    let walls = drawing.field(c"walls");
    let wall = walls.find_id(row.text(c"wallId"));
    if !wall.is_null() && row.has(c"s0") && row.has(c"s1") {
        let off = mul(
            perp(unit(wall.direction())),
            region_side(row) as f64 * wall.num(c"thickness") * 0.5,
        );
        for span in region_on_wall(walls, wall, row) {
            grow(&mut bounds, add(wall.along(span.lo), off));
            grow(&mut bounds, add(wall.along(span.hi), off));
        }
        return bounds;
    }
    if !wall.is_null() && !row.has(c"n") && !row.has(c"at") {
        let center = wall.along(row.num(c"offset"));
        let half = mul(unit(wall.direction()), row.num(c"width") * 0.5);
        bounds = centered_extent(center, half);
    }
    if row.has(c"up") && row.has(c"depth") && row.has(c"a") {
        for corner in plane_outline(row) {
            grow(&mut bounds, corner);
        }
    }
    if row.has(c"at") && drawing.field(c"roomTags").find_id(row.id()).same_node(row) {
        return cached(CachedLayout::RoomLabel);
    }
    if row.has(c"x") && row.has(c"y") {
        for corner in footprint_points(
            row.xy(),
            row.num(c"rotation"),
            row.num(c"width"),
            row.num(c"depth"),
        ) {
            grow(&mut bounds, corner);
        }
    }
    let anchors = POINTS.map(|key| row.field(key));
    let paths = PATHS.into_iter().flat_map(|key| row.field(key).children());
    for point in anchors.into_iter().chain(paths) {
        if point.has(c"x") {
            grow(&mut bounds, point.xy());
        }
    }
    if row.has(c"from") && row.has(c"to") {
        let objects = drawing.field(c"objects");
        for key in [c"from", c"to"] {
            grow(&mut bounds, objects.find_id(row.text(key)).xy());
        }
    }
    bounds
}

/// # Safety
/// Measure against the current drawing on the editor thread. Its graph
/// and schedule cache must be available for these synchronous queries.
pub(crate) unsafe fn active_extent(
    library: PlanRef<'_>,
    drawing: PlanRef<'_>,
    row: PlanRef<'_>,
) -> Bounds {
    item_extent(
        library,
        drawing,
        app().level.get(),
        row,
        |kind| match kind {
            CachedLayout::LivingArea => unsafe { active_living_area() }
                .position
                .map(|pos| centered_extent(pos, v(31., 11.)))
                .unwrap_or_default(),
            CachedLayout::Schedule => unsafe { placed_bounds(drawing, row) },
            CachedLayout::RoomLabel => {
                let graph = unsafe { FaceView::from_raw(app().faces.as_ptr()) };
                let pos = graph
                    .rooms()
                    .iter()
                    .find(|room| room.tag == row.as_ptr().cast_mut())
                    .map_or_else(|| row.point(c"at"), |room| room.label);
                let spec = row.field(c"labelSpec");
                point_extent([if spec.flag(c"absolute") {
                    spec.xy()
                } else {
                    add(pos, spec.xy())
                }])
            }
        },
    )
}

/// # Safety
/// Supply a readable item or null, with the active drawing, graph,
/// schedule cache and catalog available on the editor thread.
#[no_mangle]
pub unsafe extern "C" fn item_bounds(o: *mut Json) -> Bounds {
    if o.is_null() || !editor_available() {
        return Bounds::default();
    }
    unsafe {
        active_extent(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(o),
        )
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SelectionOrigin {
    Stored,
    TemporaryRoom,
    FramingPreview,
}

#[derive(Clone, Copy)]
pub(crate) struct SelectedRow<'a> {
    pub(crate) source: SelectionOrigin,
    pub(crate) row: PlanRef<'a>,
    pub(crate) group: &'static CStr,
    pub(crate) index: i32,
}

impl<'a> SelectedRow<'a> {
    /// Resolve the address through a current owner. Never inspect a retired
    /// selection address, even to read an ID or test which tool produced it.
    pub(crate) fn resolve(
        drawing: PlanRef<'a>,
        temporary: PlanRef<'a>,
        preview: PlanRef<'a>,
        selected: *mut Json,
    ) -> Option<Self> {
        if selected.is_null() {
            return None;
        }
        if preview.as_ptr() == selected {
            return Some(Self {
                source: SelectionOrigin::FramingPreview,
                row: preview,
                group: c"framingMembers",
                index: -1,
            });
        }
        if let Some((group, index, row)) = stored_entity(drawing, selected) {
            return Some(Self {
                source: SelectionOrigin::Stored,
                row,
                group,
                index,
            });
        }
        let row = temporary.field(c"roomTags").resolve_child(selected);
        (!row.is_null()).then_some(Self {
            source: SelectionOrigin::TemporaryRoom,
            row,
            group: c"roomTags",
            index: -1,
        })
    }
}

/// Keep one slot per identity in selection order, including missing and
/// repeated rows. Measurements use valid rows even in a stale selection.
pub(crate) fn resolve_selection<'a>(
    drawing: PlanRef<'a>,
    temporary: PlanRef<'a>,
    preview: PlanRef<'a>,
    identities: &[*mut Json],
) -> Vec<Option<SelectedRow<'a>>> {
    let mut wanted: std::collections::HashMap<_, Option<SelectedRow<'a>>> = identities
        .iter()
        .copied()
        .filter(|id| !id.is_null())
        .map(|id| (id, None))
        .collect();
    let mut remaining = wanted.len();
    let mut accept = |entry: SelectedRow<'a>| {
        if let Some(slot) = wanted.get_mut(&entry.row.as_ptr().cast_mut()) {
            if slot.is_none() {
                *slot = Some(entry);
                remaining -= 1;
            }
        }
        remaining == 0
    };
    if !accept(SelectedRow {
        row: preview,
        source: SelectionOrigin::FramingPreview,
        group: c"framingMembers",
        index: -1,
    }) {
        visit_stored_rows(drawing, |group, index, row| {
            accept(SelectedRow {
                row,
                group,
                index,
                source: SelectionOrigin::Stored,
            })
        });
        for row in temporary.field(c"roomTags").children() {
            if accept(SelectedRow {
                row,
                group: c"roomTags",
                index: -1,
                source: SelectionOrigin::TemporaryRoom,
            }) {
                break;
            }
        }
    }
    identities
        .iter()
        .map(|id| wanted.get(id).copied().flatten())
        .collect()
}

/// # Safety
/// The editor's temporary room tags and framing preview must stay live
/// and unchanged while the result is borrowed. Never dispatch messages
/// or mutate the editor while using these rows.
pub(crate) unsafe fn selected_items<'a>(
    drawing: PlanRef<'a>,
    editor: &'a App,
) -> Option<Vec<SelectedRow<'a>>> {
    // Edits require every slot to resolve before changing any object.
    unsafe { selection_slots(drawing, editor) }
        .into_iter()
        .collect()
}

/// # Safety
/// Keep the drawing and both temporary owners alive until all returned
/// slots have been consumed, as for selected_items.
pub(crate) unsafe fn selection_slots<'a>(
    drawing: PlanRef<'a>,
    editor: &'a App,
) -> Vec<Option<SelectedRow<'a>>> {
    let (temporary, preview) = unsafe {
        (
            PlanRef::from_raw(editor.room_refs.get()),
            PlanRef::from_raw(editor.preview_member.get()),
        )
    };
    let len = editor.selection_len();
    let ids = (0..len).map(|i| editor.selection_at(i as i32));
    if len < 8 {
        ids.map(|id| SelectedRow::resolve(drawing, temporary, preview, id))
            .collect()
    } else {
        resolve_selection(drawing, temporary, preview, &ids.collect::<Vec<_>>())
    }
}

#[test]
fn each_selected_row_keeps_its_owner_slot_and_order() {
    let plan=json::Owned::from_bytes(br#"{"foundation":{"built":true},"walls":[{},{}],"levels":[{}],"terrain":{"points":[{},{}],"lines":[{}]},"livingAreaLabels":[{}],"sunShadows":[{}]}"#).unwrap();
    let drawing = plan.view();
    let temp = json::Owned::from_bytes(br#"{"roomTags":[{},{}]}"#).unwrap();
    let preview = json::Owned::empty_object();
    let mut ids = Vec::new();
    visit_stored_rows(drawing, |_, _, row| {
        ids.push(row.as_ptr().cast_mut());
        false
    });
    assert_eq!(ids.len(), 10);
    ids.reverse();
    ids.push(temp.view().field(c"roomTags").at(1).as_ptr().cast_mut());
    ids.push(preview.view().as_ptr().cast_mut());
    ids.push(ids[1]);
    let rows = resolve_selection(drawing, temp.view(), preview.view(), &ids);
    assert_eq!(ids.len(), rows.len());
    for (&identity, item) in ids.iter().zip(&rows) {
        let item = item.unwrap();
        let single = SelectedRow::resolve(drawing, temp.view(), preview.view(), identity).unwrap();
        assert_eq!(item.row.as_ptr(), identity);
        assert_eq!(item.group, single.group);
        assert_eq!(item.index, single.index);
        assert!(item.source == single.source);
    }
    ids.push(std::ptr::dangling_mut());
    let stale = resolve_selection(drawing, temp.view(), preview.view(), &ids);
    assert!(stale.last().unwrap().is_none());
    assert_eq!(stale.iter().flatten().count(), rows.len());
    assert!(stale.into_iter().collect::<Option<Vec<_>>>().is_none());
    ids[0] = null_mut();
    assert!(resolve_selection(drawing, temp.view(), preview.view(), &ids[..10])[0].is_none());
}

/// Temporary room labels and framing previews live alongside the drawing.
/// Recover the row through one of those owners before inspecting any fields.
pub(crate) fn live_selection<'a>(
    drawing: PlanRef<'a>,
    references: PlanRef<'a>,
    preview: PlanRef<'a>,
    identity: *mut Json,
) -> PlanRef<'a> {
    SelectedRow::resolve(drawing, references, preview, identity)
        .map_or_else(PlanRef::empty, |item| item.row)
}

/// # Safety
/// Only the editor may measure its active selection. All owners, including
/// temporary rooms and previews, stay live until the traversal finishes.
unsafe fn measure_selection(mut visit: impl FnMut(PlanRef<'_>, Bounds)) -> Bounds {
    let mut bounds = Bounds::default();
    let count = selection_count();
    if count == 0 {
        return bounds;
    }
    let (drawing, library) = unsafe {
        (
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(scene_library().data),
        )
    };
    let editor = app();
    // SAFETY: measurement and its consumer only read this editor.
    for slot in unsafe { selection_slots(drawing, &editor) } {
        let row = slot.map_or_else(PlanRef::empty, |item| item.row);
        let current = unsafe { active_extent(library, drawing, row) };
        if current.valid {
            grow(&mut bounds, current.lo);
            grow(&mut bounds, current.hi);
        }
        visit(row, current);
    }
    bounds
}

/// # Safety
/// The editor's drawing, graph and caches must be live and available
/// throughout the query.
#[no_mangle]
pub unsafe extern "C" fn selection_bounds() -> Bounds {
    unsafe { measure_selection(|_, _| {}) }
}

fn middle(b: Bounds) -> V {
    return mul(add(b.lo, b.hi), 0.5f64);
}

fn direction(mut p: V, t: Transform) -> V {
    if t.reflect {
        p.y = -p.y;
    }
    rotate(p, if t.reflect { 2. * t.angle } else { t.angle })
}

#[no_mangle]
pub extern "C" fn mapped(p: V, t: Transform) -> V {
    add(add(t.center, t.delta), direction(sub(p, t.center), t))
}

fn transform_point(mut point: PlanEdit<'_>, t: Transform) {
    if point.view().has(c"x") && point.view().has(c"y") {
        point.set_xy(mapped(point.view().xy(), t));
    }
}

fn transform_path(mut points: PlanEdit<'_>, t: Transform) {
    for i in 0..points.view().count() {
        transform_point(points.at(i), t);
    }
}

fn transform_camera(mut item: PlanEdit<'_>, t: Transform) {
    for (key, end) in [(c"position", c"a"), (c"target", c"b")] {
        let q = mapped(camera_plan_point(item.view(), key), t);
        let height = item.view().field(key).num(c"y");
        set_camera_point(&mut item, key, q, height);
        transform_point(item.field(c"section").field(end), t);
    }
    if t.reflect && item.view().has(c"section") {
        let mut section = item.field(c"section");
        section.set_number(c"look", -section.view().num(c"look"));
        let mut notes = item.field(c"notes");
        for i in 0..notes.view().count() {
            let mut note = notes.at(i);
            for key in [c"a", c"b"] {
                let mut q = note.field(key);
                if !q.view().is_null() {
                    q.set_number(c"x", -q.view().num(c"x"));
                }
            }
        }
    }
    item.unset(c"auto");
}

fn transform_walk(mut item: PlanEdit<'_>, t: Transform) {
    transform_point(item.field(c"focus"), t);
    if t.reflect {
        let mut points = item.field(c"points");
        for i in 0..points.view().count() {
            let mut point = points.at(i);
            let mut key = point.field(c"key");
            if key.view().has(c"angle") {
                key.set_number(c"angle", -key.view().num(c"angle"));
            }
        }
    }
}

fn transform_member(mut item: PlanEdit<'_>, t: Transform, start: V, end: V) {
    set_member_ends(item.reborrow(), mapped(start, t), mapped(end, t));
    let mut geometry = item.field(c"g");
    let x = geometry.view().at(8);
    let y = geometry.view().at(10);
    if x.kind() == NUMBER && y.kind() == NUMBER {
        let axis = direction(v(x.scalar_number(), y.scalar_number()), t);
        geometry.at(8).update_scalar(axis.x);
        geometry.at(10).update_scalar(axis.y);
    }
}

/// Transform the geometry shared by plan items. Paths and cutouts stay
/// borrowed from their owning item, including both supported ring formats.
pub(crate) fn transform_geometry(mut item: PlanEdit<'_>, t: Transform) {
    if item.view().field(c"labelSpec").flag(c"absolute") {
        transform_point(item.field(c"labelSpec"), t);
    }
    transform_point(item.reborrow(), t);
    if item.view().has(c"curve") {
        let mut curve = item.field(c"curve");
        let c = mapped(v(curve.view().num(c"cx"), curve.view().num(c"cy")), t);
        curve.set_number(c"cx", c.x);
        curve.set_number(c"cy", c.y);
    }
    for key in POINTS {
        transform_point(item.field(key), t);
    }
    let mut leaders = item.field(c"leaders");
    for i in 0..leaders.view().count() {
        transform_path(leaders.at(i).field(c"pts"), t);
    }
    for key in PATHS {
        transform_path(item.field(key), t);
    }
    for key in [c"holes", c"cutouts"] {
        let mut rings = item.field(key);
        for i in 0..rings.view().count() {
            let ring = rings.at(i);
            let points = if ring.view().kind() == OBJECT {
                ring.into_field(c"pts")
            } else {
                ring
            };
            transform_path(points, t);
        }
    }
    for key in [c"n", c"up"] {
        if item.view().field(key).has(c"x") {
            item.set_point(key, direction(item.view().point(key), t));
        }
    }
}

fn transform_measurement(mut item: PlanEdit<'_>, t: Transform) {
    let o = item.view();
    if !o.has(c"offset") || !o.has(c"a") || o.has(c"wallId") {
        return;
    }
    match o.text(c"kind").to_bytes() {
        b"linear" | b"horizontal" | b"vertical" => {
            let axis = direction(dimension_axis(o), t);
            item.set_text(c"kind", c"linear");
            item.set_number(c"dir", atan2(axis.y, axis.x));
        }
        b"angular" | b"aligned" => {}
        _ => return,
    }
    let mut extensions = item.field(c"exts");
    for i in 0..extensions.view().count() {
        let mut ext = extensions.at(i);
        let mut seg = ext.field(c"seg");
        let label = seg.view();
        if label.has(c"dx") || label.has(c"dy") {
            let diff = direction(v(label.num(c"dx"), label.num(c"dy")), t);
            seg.set_number(c"dx", diff.x);
            seg.set_number(c"dy", diff.y);
        }
        if seg.view().has(c"angle") {
            let angle = seg.view().num(c"angle");
            seg.set_number(
                c"angle",
                if t.reflect {
                    2. * t.angle - angle
                } else {
                    angle + t.angle
                },
            );
        }
    }
    detach_automatic_dimension(item);
}

fn orient_item(mut item: PlanEdit<'_>, t: Transform, imported: bool) {
    let o = item.view();
    let block = o.has(c"def") && o.has(c"at");
    let note = o.has(c"at") && o.is(c"kind", c"text");
    let ellipse = o.is(c"kind", c"ellipse");
    let key = if ellipse {
        c"rot"
    } else if block || note {
        c"angle"
    } else {
        c"rotation"
    };
    let object = o.has(c"catalogId");
    if o.has(key) || object || ellipse || block || note {
        let angle = o.num(key);
        let next = if t.reflect {
            2. * t.angle - angle + if object { std::f64::consts::PI } else { 0. }
        } else {
            angle + t.angle
        };
        item.set_number(key, next);
    }
    if !t.reflect {
        return;
    }
    if block {
        item.set_number(c"sy", -item.view().number(c"sy", 1.));
    }
    if imported {
        item.set_flag(c"mirrorY", !item.view().flag(c"mirrorY"));
    }
    if object {
        item.set_flag(c"mirrored", !item.view().flag(c"mirrored"));
    }
    if item.view().has(c"thickness") && item.view().has(c"a") && !item.view().has(c"n") {
        item.set_flag(c"reverseLayers", !item.view().flag(c"reverseLayers"));
    }
    if item.view().has(c"bulge") {
        item.set_number(c"bulge", -item.view().num(c"bulge"));
    }
    let o = item.view();
    if o.has(c"offset") && !o.has(c"wallId") && !o.is(c"kind", c"angular") {
        item.set_number(c"offset", -o.num(c"offset"));
    }
}

/// Resolve links to the drawing before taking the exclusive item edit.
#[derive(Default)]
pub(crate) struct ItemTransform {
    run: bool,
    imported: bool,
}

impl ItemTransform {
    pub(crate) fn resolve(lib: PlanRef<'_>, plan: PlanRef<'_>, item: PlanRef<'_>) -> Self {
        Self {
            run: item.has(c"pts") && !run_definition(lib, item).is_null(),
            imported: item.has(c"src") && !imported_source(plan, item).is_null(),
        }
    }

    pub(crate) fn apply(self, mut item: PlanEdit<'_>, t: Transform) {
        if self.run {
            item.unset(c"startAt");
            item.unset(c"endAt");
        }
        if item.view().has(c"position") && item.view().has(c"target") {
            transform_camera(item, t);
            return;
        }
        if item.view().has(c"points") && item.view().has(c"speed") {
            transform_walk(item.reborrow(), t);
        }
        if let Some((start, end)) = member_ends(item.view()) {
            transform_member(item, t, start, end);
            return;
        }
        transform_geometry(item.reborrow(), t);
        if t.reflect || t.angle != 0. {
            transform_measurement(item.reborrow(), t);
            orient_item(item, t, self.imported);
        }
    }
}

/// # Safety
/// The item is writable. If it belongs to the active drawing, the
/// drawing and its terrain cache must be available on this thread.
#[no_mangle]
pub unsafe extern "C" fn transform_item(o: *mut Json, t: Transform) {
    if o.is_null() {
        return;
    }
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let item = unsafe { PlanRef::from_raw(o) };
    if item.same_node(drawing.field(c"terrain")) {
        // An automatic perimeter belongs to the survey cache. Copy it
        // into the item before the transform so the cache stays unchanged.
        let boundary = unsafe { PlanRef::from_raw(site_perimeter(o)) };
        if boundary.is_null() {
            return;
        }
        let automatic = if boundary.same_node(item.field(c"perimeter")) {
            None
        } else {
            boundary.duplicate()
        };
        let mut terrain = unsafe { PlanEdit::from_raw(o) };
        if let Some(ring) = automatic {
            terrain.replace(c"perimeter", ring);
        }
        transform_path(terrain.field(c"perimeter"), t);
        return;
    }
    let input = ItemTransform::resolve(
        unsafe { PlanRef::from_raw(scene_library().data) },
        drawing,
        item,
    );
    input.apply(unsafe { PlanEdit::from_raw(o) }, t);
}

#[no_mangle]
pub unsafe extern "C" fn translate_body(o: *mut Json, delta: V) {
    unsafe {
        transform_item(
            o,
            Transform {
                delta,
                ..Default::default()
            },
        )
    };
}

pub(crate) fn move_roof_children(
    mut drawing: PlanEdit<'_>,
    plane_id: &CStr,
    t: Transform,
    is_selected: impl Fn(*mut Json) -> bool,
) {
    for group in [c"skylights", c"dormers"] {
        let mut list = drawing.field(group);
        for i in 0..list.view().count() {
            let mut child = list.at(i);
            if child.view().is(c"planeId", plane_id) && !is_selected(child.as_mut_ptr()) {
                ItemTransform::default().apply(child, t);
            }
        }
    }
}

/// # Safety
/// The active plan must be editable. Use the plane as an identity
/// only and copy its ID before mutating any dependent items.
#[no_mangle]
pub unsafe extern "C" fn transform_roof_children(plane: *mut Json, t: Transform) {
    if !on_editor_thread() {
        return;
    }
    let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
    let planes = drawing.view().field(c"roofPlanes");
    let source = planes.resolve_child(plane);
    if source.is_null() || !planes.find_id(source.id()).same_node(source) {
        return;
    }
    let id = source.id().to_owned();
    move_roof_children(drawing.reborrow(), &id, t, |row| selected(row));
}

#[no_mangle]
pub unsafe extern "C" fn transform_selection(
    delta: V,
    angle: f64,
    center: V,
    reflect: bool,
) -> bool {
    if (app().sel.get().is_null()
        || !(fpclassify(
            2,
            1,
            -1i32,
            -2i32,
            0,
            (delta.x + delta.y + angle + center.x + center.y) as f64,
        ) <= 0)
        || !resolve_frame_edit())
    {
        return false;
    }
    let p: *mut Json = plan();
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let ops: *mut Json = get(p, c"openings".as_ptr().cast_mut());
    let t: Transform = Transform {
        delta: delta,
        center: center,
        angle: angle,
        reflect: reflect,
    };
    let mut with_walls: bool = false;
    let living = selected(living_label())
        .then(|| active_living_area().position)
        .flatten();
    {
        let mut i: i32 = 0;
        'cycle1: while i < selection_count() {
            if find_id(walls, id(selected_at(i))) == selected_at(i) {
                with_walls = true;
                break 'cycle1;
            }
            i += 1;
        }
    }
    if with_walls
        && !WallMotion::Transform(t).apply(
            PlanEdit::from_raw(p),
            PlanRef::from_raw(scene_library().data),
            WallGroup::Selected,
        )
    {
        return false;
    }
    if with_walls {
        move_enclosed_tags(
            PlanEdit::from_raw(p),
            PlanRef::from_raw(scene_library().data),
            FaceView::from_raw(app().faces.as_ptr().cast_const()),
            t,
        );
    }
    {
        let mut i: i32 = 0;
        'cycle2: while i < selection_count() {
            {
                let mut o: *mut Json = selected_at(i);
                let w: *mut Json = if !get(o, c"n".as_ptr().cast_mut()).is_null()
                    || !get(o, c"at".as_ptr().cast_mut()).is_null()
                {
                    null_mut::<Json>()
                } else {
                    host(p, o)
                };
                if automatic_room(o) {
                    if selection_count() > 1 || (delta.x == 0.0 && delta.y == 0.0 && angle == 0.0) {
                        {
                            i += 1;
                            continue 'cycle2;
                        }
                    }
                    o = stored_room(room_index(o));
                    if o.is_null() {
                        return false;
                    }
                }
                if o == get(p, c"foundation".as_ptr().cast_mut()) {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                if o == living_label() {
                    if let Some(living) = living.filter(|_| !with_walls) {
                        translate(o, sub(mapped(living, t), living), 0, v(0.0f64, 0.0f64));
                    }
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                if !get(o, c"wallId".as_ptr().cast_mut()).is_null()
                    && !get(o, c"at".as_ptr().cast_mut()).is_null()
                    && !selected(host(p, o))
                {
                    unset(o, c"wallId".as_ptr().cast_mut());
                }
                if !get(o, c"baseA".as_ptr().cast_mut()).is_null()
                    && !get(o, c"outline".as_ptr().cast_mut()).is_null()
                {
                    if !with_walls {
                        mark_plane(p, o);
                    }
                    transform_roof_children(o, t);
                }
                if !w.is_null() {
                    if !selected(w) {
                        let q: V = along(w, num(o, c"offset".as_ptr().cast_mut()));
                        if !translate(o, sub(mapped(q, t), q), 0, v(0.0f64, 0.0f64)) {
                            return false;
                        }
                    }
                } else if !get(o, c"at".as_ptr().cast_mut()).is_null()
                    && selection_count() == 1
                    && find_id(get(p, c"roomTags".as_ptr().cast_mut()), id(o)) == o
                {
                    let change = room_label_move(PlanRef::from_raw(o), delta);
                    change.apply(PlanEdit::from_raw(o));
                    let spec: *mut Json = get(o, c"labelSpec".as_ptr().cast_mut());
                    if angle != 0.0 {
                        setnum(
                            spec,
                            c"angle".as_ptr().cast_mut(),
                            num(spec, c"angle".as_ptr().cast_mut())
                                + (angle * 180.0f64) / 3.141592653589793f64,
                        );
                    }
                } else {
                    if (with_walls as i32) != 0
                        && !get(o, c"a".as_ptr().cast_mut()).is_null()
                        && !get(o, c"thickness".as_ptr().cast_mut()).is_null()
                        && find_id(walls, id(o)) == o
                    {
                        {
                            i += 1;
                            continue 'cycle2;
                        }
                    }
                    transform_item(o, t);
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle3: while i < count(ops) {
            {
                let o: *mut Json = at(ops, i);
                let w: *mut Json = host(p, o);
                if w.is_null() || !here(w) {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                if num(o, c"offset".as_ptr().cast_mut())
                    < num(o, c"width".as_ptr().cast_mut()) * 0.5f64 - 0.01f64
                    || num(o, c"offset".as_ptr().cast_mut())
                        + num(o, c"width".as_ptr().cast_mut()) * 0.5f64
                        > length(vec(w)) + 0.01f64
                {
                    return false;
                }
                if (reflect as i32) != 0 && (selected(w) as i32) != 0 {
                    reverse_opening(PlanEdit::from_raw(o), c"swingRight", false);
                }
            }
            i += 1;
        }
    }
    return true;
}

/// Appending a batch does not reorder existing rows. Keep its storage
/// location instead of pointers into the drawing or the editor's selection.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct PlacedRow {
    pub(crate) group: &'static CStr,
    pub(crate) index: i32,
}

impl PlacedRow {
    pub(crate) fn view(self, drawing: PlanRef<'_>) -> PlanRef<'_> {
        let parent = if terrain_group(self.group) {
            drawing.field(c"terrain")
        } else {
            drawing
        };
        parent.field(self.group).at(self.index)
    }

    pub(crate) fn edit(self, drawing: PlanEdit<'_>) -> PlanEdit<'_> {
        let parent = if terrain_group(self.group) {
            drawing.into_field(c"terrain")
        } else {
            drawing
        };
        parent.into_field(self.group).into_at(self.index)
    }

    fn rotate(self, drawing: &mut PlanEdit<'_>, library: PlanRef<'_>, t: Transform) {
        let row = self.view(drawing.view());
        if !row.has(c"wallId") || row.has(c"n") || row.has(c"at") {
            let input = ItemTransform::resolve(library, drawing.view(), row);
            input.apply(self.edit(drawing.reborrow()), t);
        }
    }
}

/// # Safety
/// The editor owns this drawing and none of the new items can be
/// removed until selection publication completes.
pub(crate) unsafe fn select_placed(rows: &[PlacedRow]) -> bool {
    let Some((first, rest)) = rows.split_first() else {
        return true;
    };
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    if rows.len() > 4096 || rows.iter().any(|row| row.view(drawing).is_null()) {
        return false;
    }
    let identity = |row: &PlacedRow| row.view(drawing).as_ptr().cast_mut();
    // SAFETY: each checked identity is still owned by the active drawing.
    unsafe { select_one(identity(first)) };
    rest.iter().all(|row| app().add_secondary(identity(row)))
}

fn prepare_replicas(mut clip: PlanEdit<'_>, copies: usize) -> Option<usize> {
    if !(1..=200).contains(&copies) {
        return None;
    }
    for key in [
        c"textures",
        c"customMaterials",
        c"cadBlockDefs",
        c"cadData",
        c"userLayers",
        c"wallTypes",
        c"settings",
    ] {
        clip.unset(key);
    }
    let count: usize = DRAWING_GROUPS
        .iter()
        .map(|group| clip.view().field(group).count() as usize)
        .sum();
    let total = count.checked_mul(copies)?;
    if !(1..=4096).contains(&total) {
        return None;
    }
    clip.view().encode_bounded((32 * 1024 * 1024) / copies)?;
    Some(total)
}

/// # Safety
/// Run on the owner thread with a live drawing and its selection stores.
/// A failed clipboard capture can dispatch a notice. No state is restored
/// over changes made by a nested command.
#[no_mangle]
pub unsafe extern "C" fn apply_transform(delta: V, angle: f64, copies: i32) -> bool {
    if !editor_available() || !(0..=200).contains(&copies) {
        return false;
    }
    let bounds = unsafe { selection_bounds() };
    if !bounds.valid {
        return false;
    }
    let center = middle(bounds);
    if copies == 0 {
        return unsafe { transform_selection(delta, angle, center, false) };
    }

    // Keep the real clipboard and its paste outline installed throughout.
    let Some(mut clip) = (unsafe { copied_selection(false) }) else {
        return false;
    };
    let Some(total) = prepare_replicas(clip.edit(), copies as usize) else {
        return false;
    };
    let mut created = Vec::with_capacity(total);
    for i in 1..=copies {
        let shift = mul(delta, f64::from(i));
        // SAFETY: the private source is separate from the current drawing.
        let Some(rows) = (unsafe { paste_entities(clip.edit(), shift, false) }) else {
            return false;
        };
        let start = created.len();
        if rows.len() > 4096 - start {
            return false;
        }
        created.extend(rows);
        if angle != 0. {
            let t = Transform {
                center: add(center, shift),
                angle: angle * f64::from(i),
                ..Default::default()
            };
            // SAFETY: all selection borrows ended and the pasted rows are live.
            let (mut drawing, library) = unsafe {
                (
                    PlanEdit::from_raw(plan()),
                    PlanRef::from_raw(scene_library().data),
                )
            };
            for row in &created[start..] {
                row.rotate(&mut drawing, library, t);
            }
        }
    }
    if !created.is_empty() {
        if !unsafe { select_placed(&created) } {
            return false;
        }
        // SAFETY: the selection above belongs to this drawing. Joining walls
        // can change row numbers, so never reuse the saved rows afterwards.
        let (drawing, library) = unsafe {
            (
                PlanEdit::from_raw(plan()),
                PlanRef::from_raw(scene_library().data),
            )
        };
        WallMotion::Paste.apply(drawing, library, WallGroup::Selected);
    }
    true
}

#[test]
fn replication_counts_attached_rows_and_skips_shared_definitions() {
    let mut clip = json::Owned::from_bytes(br#"{"walls":[{},{}],"objects":[{}],"terrain.lines":[{}],"customMaterials":[{}],"settings":{}}"#).unwrap();
    assert_eq!(prepare_replicas(clip.edit(), 0), None);
    assert_eq!(prepare_replicas(clip.edit(), 201), None);
    assert_eq!(prepare_replicas(clip.edit(), 200), Some(800));
    assert!(!clip.view().has(c"customMaterials") && !clip.view().has(c"settings"));
    for _ in 0..17 {
        clip.edit().ensure_array(c"openings").append_object();
    }
    assert_eq!(prepare_replicas(clip.edit(), 200), None);
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Position {
    pub o: *mut Json,
    pub coordinate: f64,
}
fn align_coordinate(bounds: Bounds, how: usize) -> f64 {
    let c = middle(bounds);
    [
        bounds.lo.x,
        bounds.hi.x,
        bounds.lo.y,
        bounds.hi.y,
        c.x,
        c.y,
        c.x,
        c.y,
    ][how]
}

fn align_positions(
    positions: &mut [Position],
    bounds: Bounds,
    how: usize,
    mut move_item: impl FnMut(*mut Json, V) -> bool,
) -> bool {
    if positions.len() < 2 || how > 7 {
        return false;
    }
    if how >= 6 {
        crt_sort(positions, |a, b| {
            compare_measure(a.coordinate, b.coordinate)
        });
    }
    let first = positions[0].coordinate;
    let last = positions.len() - 1;
    let span = positions[last].coordinate - first;
    let target = align_coordinate(bounds, how);
    for (i, item) in positions.iter().enumerate() {
        let goal = if how < 6 {
            target
        } else {
            first + span * i as f64 / last as f64
        };
        let d = goal - item.coordinate;
        let delta = if matches!(how, 0 | 1 | 4 | 6) {
            v(d, 0.0)
        } else {
            v(0.0, d)
        };
        if d.abs() > 1e-7 && !move_item(item.o, delta) {
            return false;
        }
    }
    true
}

#[no_mangle]
pub unsafe extern "C" fn align_items(how: i32) -> bool {
    let n = selection_count();
    if n < 2 || !(0..=7).contains(&how) {
        return false;
    }
    let mut positions = Vec::with_capacity(n as usize);
    let bounds = unsafe {
        measure_selection(|row, r| {
            if !r.valid {
                return;
            }
            positions.push(Position {
                o: row.as_ptr().cast_mut(),
                coordinate: align_coordinate(r, how as usize),
            });
        })
    };
    if positions.len() != n as usize {
        return false;
    }
    align_positions(&mut positions, bounds, how as usize, |o, d| {
        translate(o, d, 0, v(0., 0.))
    })
}

fn edit_prompt(
    mode: i32,
    step: i32,
    key: &std::ffi::CStr,
    library: PlanRef<'_>,
    drawing: PlanRef<'_>,
) -> [u16; 384] {
    match mode {
        LAYER_PICK => {
            return utf16::<384>("Pick the source layer from an object");
        }
        LAYER_PAINT => {
            let label = if key.is_empty() {
                c"Default layer"
            } else {
                layer_caption(library, drawing, key)
            };
            let mut name = [0; 256];
            write_wide(&mut name, label);
            let mut text = utf16::<384>("Click objects to move them to ");
            let start = wide_content(&text).len();
            write_units(&mut text[start..], &name);
            append_wide(&mut text, ". Esc finishes");
            return text;
        }
        ADD_BREAK => {
            return utf16::<384>("Click the point to insert a break");
        }
        POSITION_PASTE => {
            return utf16::<384>("Click the new center for the copy. Esc finishes");
        }
        POINT_MOVE => {
            return if step != 0 {
                utf16::<384>("Click the destination")
            } else {
                utf16::<384>("Click a reference point to move from")
            };
        }
        CENTER_ITEM => {
            return utf16::<384>("Click a wall to center the selection along it");
        }
        PARALLEL_ITEM => {
            return utf16::<384>("Click a wall or line to make the selection parallel");
        }
        REFLECT_ITEM => {
            return utf16::<384>("Click a wall or line to reflect across");
        }
        ZOOM_REGION => {
            return utf16::<384>(
                "Drag a box or click a point to zoom in. Esc returns to the previous tool",
            );
        }
        PAN_TOOL => {
            return utf16::<384>("Drag to pan. Esc finishes");
        }
        _ => {
            return utf16::<384>("Select Objects");
        }
    }
}

/// # Safety
/// Read the current editor trees before dispatching more window messages.
pub(crate) unsafe fn current_edit_hint() -> [u16; 384] {
    let editor = app();
    unsafe {
        edit_prompt(
            editor.edit_mode.get(),
            editor.edit_step.get(),
            fixed_cstr(&editor.picked_layer.get()),
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
        )
    }
}

/// # Safety
/// The result is read-only and valid through the next call on this thread.
#[no_mangle]
pub unsafe extern "C" fn edit_hint() -> *mut u16 {
    thread_local! {static BUFFER:std::cell::Cell<[u16;384]>=const{std::cell::Cell::new([0;384])};}
    let hint = unsafe { current_edit_hint() };
    BUFFER.with(|buffer| {
        buffer.set(hint);
        buffer.as_ptr().cast()
    })
}

#[test]
fn picked_layer_hint_is_owned_through_a_change_of_layer() {
    let hint = {
        let tree =
            json::Owned::from_bytes(br#"{"userLayers":[{"id":"g","name":"Garden"}]}"#).unwrap();
        edit_prompt(LAYER_PAINT, 0, c"user:g", tree.view(), tree.view())
    };
    assert_eq!(
        wide_content(&hint),
        wide_content(wide_str!(
            "Click objects to move them to Garden. Esc finishes"
        ))
    );
}

#[no_mangle]
pub unsafe extern "C" fn hover_paste(p: V, ctrl: bool, suspend: bool) {
    let snapped: V = snap_position(p, false, ctrl, suspend, false);
    let mut delta: V = sub(snapped, middle(app().paste.get().box_));
    if !ctrl && (option(app().prefs.get(), c"gridSnaps".as_ptr().cast_mut(), true) as i32) != 0 {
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
        delta = mul(
            v(
                floor(delta.x / grid + 0.5f64),
                floor(delta.y / grid + 0.5f64),
            ),
            grid,
        );
    }
    {
        let value = delta;
        app().paste.update(|mut state| {
            state.delta = value;
            state
        });
    };
    {
        let value = true;
        app().paste.update(|mut state| {
            state.placed = value;
            state
        });
    };
}

unsafe fn center_on_wall(w: *mut Json, p: V) {
    let axis: V = unit(vec(w));
    let along0: f64 = dot(sub(p, pt(w, c"a".as_ptr().cast_mut())), axis);
    let (lo, hi) = unsafe {
        wall_stretch_at(
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(w),
            along0 + 1e-6,
        )
    };
    let target: f64 = (lo + hi) / 2.0f64;
    // Opening placement and the group transform temporarily use different
    // selections. Save the original order before changing the active group.
    let saved: Vec<_> = (0..selection_count()).map(|i| selected_at(i)).collect();
    let Some((&first, rest)) = saved.split_first() else {
        return;
    };
    let mut others = 0;
    let mut ok = true;
    let mut edited = false;
    for &o in &saved {
        if item_locked(o) {
            continue;
        }
        let item = PlanRef::from_raw(o);
        let opening = [c"wallId", c"offset", c"width"]
            .into_iter()
            .all(|key| !item.field(key).is_null());
        if opening {
            let offset = item.num(c"offset");
            if host(plan(), o) == w && (lo..=hi).contains(&offset) {
                let Some(at) = opening_position(
                    PlanRef::from_raw(plan()),
                    PlanRef::from_raw(w),
                    item,
                    target,
                ) else {
                    ok = false;
                    break;
                };
                at.apply(PlanEdit::from_raw(o));
                edited = true;
            }
        } else {
            if others == 0 {
                app().sel.set(o);
            } else {
                app().others.as_array_of_cells()[others - 1].set(o);
            }
            others += 1;
        }
    }
    if ok && others > 0 {
        app().others_count.set((others - 1) as i32);
        let b = selection_bounds();
        if b.valid {
            let shift = target - dot(sub(middle(b), pt(w, c"a".as_ptr().cast_mut())), axis);
            ok = transform_selection(mul(axis, shift), 0.0, middle(b), false);
            edited = true;
        }
    }
    app().sel.set(first);
    app().others_count.set(rest.len() as i32);
    for (cell, &item) in app().others.as_array_of_cells().iter().zip(rest) {
        cell.set(item);
    }
    edit_mode(0);
    if (edited as i32) != 0 || !ok {
        changed(ok);
    }
}

#[no_mangle]
pub unsafe extern "C" fn edit_click(p: V) -> bool {
    let mode: i32 = app().edit_mode.get();
    if mode == 0 || mode == PAN_TOOL || mode == ZOOM_REGION {
        return false;
    }
    if mode == POSITION_PASTE {
        hover_paste(
            p,
            (app().press_keys.get() & 8u64) != 0 || (keydown(17) as i32) != 0,
            keydown(83),
        );
        let shift: V = app().paste.get().delta;
        edit_mode(0);
        if !app().clipboard.get().is_null() {
            snprintf(
                app().action.as_ptr().cast::<i8>(),
                size_of::<[i8; 128]>(),
                c"Paste".as_ptr().cast_mut(),
            );
            changed(paste_selection(shift));
        }
        return true;
    }
    let mut o: *mut Json = pick(p);
    let mut ok: bool = true;
    if matches!(mode, LAYER_PICK | LAYER_PAINT) {
        unsafe { pick_or_paint_layer(o, mode == LAYER_PICK) };
        return true;
    }
    if mode == CENTER_ITEM {
        let w: *mut Json =
            nearest_wall(p, 24.0f64 / fmax(0.002f64, tool_zoom()), null_mut::<Json>());
        if !w.is_null() {
            center_on_wall(w, p);
        }
        return true;
    }
    if mode == ADD_BREAK {
        if o.is_null() {
            o = app().sel.get();
        }
        if o.is_null()
            || (item_locked(o) as i32) != 0
            || !object_visible(plan(), o, default_layer(o), false)
        {
            return true;
        }
        if !get(o, c"thickness".as_ptr().cast_mut()).is_null()
            && !get(o, c"a".as_ptr().cast_mut()).is_null()
            && get(o, c"n".as_ptr().cast_mut()).is_null()
        {
            // SAFETY: the split runs synchronously against the current drawing.
            let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
            let index = drawing.view().field(c"walls").child_index(o);
            ok = index.is_some_and(|i| cut_wall(&mut drawing, i, p));
        } else {
            if !split_path_at(PlanEdit::from_raw(o), p) {
                return true;
            }
        }
    } else if mode == POINT_MOVE {
        if app().edit_step.get() == 0 {
            app().edit_start.set(p);
            app().edit_step.set(1);
            update_ui();
            return true;
        }
        ok = transform_selection(
            sub(p, app().edit_start.get()),
            0.0f64,
            v(0.0f64, 0.0f64),
            false,
        );
    } else {
        if get(o, c"a".as_ptr().cast_mut()).is_null() || get(o, c"b".as_ptr().cast_mut()).is_null()
        {
            o = nearest_wall(
                p,
                24.0f64 / tool_zoom(),
                if mode == PARALLEL_ITEM {
                    app().sel.get()
                } else {
                    null_mut::<Json>()
                },
            );
        }
        if o.is_null() || (mode == PARALLEL_ITEM && o == app().sel.get()) {
            return true;
        }
        let a: V = pt(o, c"a".as_ptr().cast_mut());
        let b: V = pt(o, c"b".as_ptr().cast_mut());
        let axis: V = unit(sub(b, a));
        let center: V = middle(selection_bounds());
        let theta: f64 = atan2(axis.y, axis.x);
        if mode == REFLECT_ITEM {
            ok = transform_selection(v(0.0f64, 0.0f64), theta, a, true);
        } else if mode == PARALLEL_ITEM {
            let u: V = vec(app().sel.get());
            let r: f64 = if !get(app().sel.get(), c"a".as_ptr().cast_mut()).is_null() {
                atan2(u.y, u.x)
            } else {
                num(app().sel.get(), c"rotation".as_ptr().cast_mut())
            };
            let turn: f64 = (theta - r)
                + floor((r - theta) / (3.141592653589793f64 / 2.0f64) + 0.5f64)
                    * (3.141592653589793f64 / 2.0f64);
            if fabs(turn) < 1e-06f64 {
                edit_mode(0);
                return true;
            }
            ok = transform_selection(v(0.0f64, 0.0f64), turn, center, false);
        } else {
            return false;
        }
    }
    edit_mode(0);
    changed(ok);
    return true;
}

pub(crate) fn rotation_available(
    drawing: PlanRef<'_>,
    level: i32,
    rows: &[Option<SelectedRow<'_>>],
) -> bool {
    let floor = drawing.field(c"levels").at(level).id();
    let label = drawing.field(c"livingAreaLabels").field(floor);
    rows.iter().flatten().any(|item| {
        let row = item.row;
        row.kind() == OBJECT
            && !row.same_node(label)
            && !row.same_node(drawing.field(c"foundation"))
            && !row.has(c"planeId")
            && !row.has(c"scheduleId")
            && (!row.has(c"wallId") || row.has(c"n") || row.has(c"at"))
            && (row.text(c"from").is_empty() || row.text(c"to").is_empty())
            && source_angle(drawing, row.as_ptr().cast_mut()).is_null()
    })
}

/// # Safety
/// The drawing and room and framing stores must remain readable. A stale
/// selection slot never authorizes rotation or supplies any geometry.
#[no_mangle]
pub unsafe extern "C" fn can_rotate_items() -> bool {
    if !editor_available() {
        return false;
    }
    let editor = app();
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let rows = unsafe { selection_slots(drawing, &editor) };
    rotation_available(drawing, editor.level.get(), &rows)
}

struct TransformOptions {
    rotate: bool,
    copy: bool,
}

const TURNS: [(&CStr, &[u16], &CStr); 3] = [
    (c"_turn90", wide_str!("Quarter turn"), c"90°"),
    (c"_turn180", wide_str!("Half turn"), c"180°"),
    (c"_turn270", wide_str!("Three-quarter turn"), c"270°"),
];

fn transform_fields() -> InspectorFields {
    let page = wide_str!("Transform");
    let mut fields = InspectorFields::default();
    fields.add(page, c"dx", wide_str!("Move horizontally"), DISTANCE);
    fields.add(page, c"dy", wide_str!("Move vertically"), DISTANCE);
    fields
        .add(
            page,
            c"angle",
            wide_str!("Clockwise angle (degrees)"),
            DEGREES,
        )
        .range(0., -36000., 36000.);
    fields
        .add(
            page,
            c"copies",
            wide_str!("Copies (0 moves selection)"),
            INTEGER,
        )
        .range(0., 0., 200.);
    for (key, title, degrees) in TURNS {
        fields.add(page, key, title, ACTION_FIELD).options(degrees);
    }
    fields
        .add(
            page,
            c"_note",
            wide_str!("Each copy starts from"),
            READ_FIELD,
        )
        .options(c"The previous copy's position and angle");
    fields
}

/// # Safety
/// The inspector dispatches on its owning thread. All three incoming
/// identities must match the live registration before handling an action.
unsafe extern "C" fn transform_changes(h: *mut c_void, changes: *mut Json, context: *mut c_void) {
    let Some(allowed) = InspectorContext::<TransformOptions>::lookup(context) else {
        return;
    };
    let Some(update) = InspectorUpdate::for_edit(h, changes, context) else {
        return;
    };
    update.enable(c"angle", allowed.rotate);
    update.enable(c"copies", allowed.copy);
    for (i, (key, _, _)) in TURNS.into_iter().enumerate() {
        update.enable(key, allowed.rotate);
        if allowed.rotate
            && update.edit(|mut draft| {
                if !draft.view().flag(key) {
                    return false;
                }
                draft.set_number(c"angle", (i + 1) as f64 * std::f64::consts::PI / 2.);
                true
            }) == Some(true)
        {
            update.refresh(c"angle");
        }
    }
}

/// # Safety
/// The current editor owns the drawing, selection stores and parent
/// window. Do not apply the result if a nested message changed the targets.
unsafe fn transform_dialog() {
    let Some(mark) = (unsafe { PropertyMark::capture() }) else {
        return;
    };
    let editor = app();
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let rows = unsafe { selection_slots(drawing, &editor) };
    let allowed = std::rc::Rc::new(TransformOptions {
        rotate: rotation_available(drawing, editor.level.get(), &rows),
        copy: CopyAccess::check(drawing, editor.level.get(), &rows).copy,
    });
    let Some(context) = InspectorContext::register(allowed.clone()) else {
        return;
    };
    let mut data = json::Owned::empty_object();
    let options = Inspector {
        context: context.token(),
        on_edit: Some(transform_changes),
        ..Default::default()
    };
    if !unsafe {
        transform_fields().edit_using(wide_str!("Transform and Replicate"), &mut data, options)
    } || !unsafe { mark.current() }
    {
        return;
    }
    let data = data.view();
    let copies = if allowed.copy {
        data.num(c"copies") as i32
    } else {
        0
    };
    let angle = if allowed.rotate {
        data.num(c"angle")
    } else {
        0.
    };
    let delta = v(data.num(c"dx"), data.num(c"dy"));
    if !(0..=200).contains(&copies) || i64::from(copies) * i64::from(selection_count()) > 4096 {
        unsafe {
            notice(wide_ptr!(
                "Use fewer copies. The resulting selection can contain up to 4,096 items."
            ))
        };
    } else if copies != 0 || angle != 0. || delta.x != 0. || delta.y != 0. {
        let ok = unsafe { apply_transform(delta, angle, copies) };
        unsafe { changed(ok) };
    }
}

#[test]
fn rotation_requires_an_eligible_item_owned_by_the_current_editor() {
    with_test_editor(|| {
        let mut plan =
            json::Owned::from_bytes(br#"{"openings":[{"wallId":"w"}],"walls":[{"id":"w"}]}"#)
                .unwrap();
        let editor = app();
        let _doc = TemporaryCell::new(
            &editor.doc,
            Document {
                plan: plan.as_mut_ptr(),
                ..editor.doc.get()
            },
        );
        let _sel = TemporaryCell::new(&editor.sel, std::ptr::without_provenance_mut(7));
        let _rest = TemporaryCell::new(&editor.others_count, 0);
        // SAFETY: this test owns the drawing and the selection stores.
        assert!(!unsafe { can_rotate_items() });
        editor
            .sel
            .set(plan.view().field(c"openings").at(0).as_ptr().cast_mut());
        assert!(!unsafe { can_rotate_items() });
        editor
            .sel
            .set(plan.view().field(c"walls").at(0).as_ptr().cast_mut());
        assert!(unsafe { can_rotate_items() });
    });
}

#[no_mangle]
pub unsafe extern "C" fn selection_command(cmd: i32) -> bool {
    'cases1: {
        match cmd {
            NEXT_HIT => {
                if selection_count() != 1 {
                    return true;
                }
                let next_hit: *mut Json = pick_next(
                    if (app().have_click.get() as i32) != 0 {
                        app().last_click.get()
                    } else {
                        app().mouse.get()
                    },
                    app().sel.get(),
                );
                if !next_hit.is_null() {
                    select_one(next_hit);
                }
                update_ui();
                redraw();
            }
            ZOOM_REGION | PAN_TOOL | LAYER_PICK => {
                edit_mode(cmd);
            }
            ALIGN_ITEMS => {
                if selection_count() < 2 {
                    notice(wide_ptr!("Select two or more objects."));
                    return true;
                }
                let names: [*mut i8; 8] = [
                    c"Align left edges".as_ptr().cast_mut(),
                    c"Align right edges".as_ptr().cast_mut(),
                    c"Align top edges".as_ptr().cast_mut(),
                    c"Align bottom edges".as_ptr().cast_mut(),
                    c"Center horizontally".as_ptr().cast_mut(),
                    c"Center vertically".as_ptr().cast_mut(),
                    c"Distribute horizontally".as_ptr().cast_mut(),
                    c"Distribute vertically".as_ptr().cast_mut(),
                ];
                let rows: *mut Json = node(ARRAY);
                {
                    let mut i: i32 = 0;
                    while (i < ((size_of::<[*mut i8; 8]>() / size_of::<*mut i8>()) as i32)) {
                        list_row(rows, names[i as usize], c"".as_ptr().cast_mut());
                        i += 1;
                    }
                }
                let n: i32 = ChoicePrompt::read(
                    wide_str!("Align and Distribute"),
                    PlanRef::from_raw(rows),
                    0,
                    wide_str!("Apply"),
                )
                .show(null_mut::<c_void>());
                drop(rows);
                if n >= 0 {
                    changed(align_items(n));
                }
                break 'cases1;
            }
            TRANSFORM => {
                if !app().sel.get().is_null()
                    && (selection_count() > 1
                        || app().sel.get() != get(plan(), c"foundation".as_ptr().cast_mut()))
                {
                    transform_dialog();
                }
            }
            COPY_IN_PLACE => {
                if CopyAccess::capture().in_place && (copy_selection(false) as i32) != 0 {
                    changed(paste_selection(v(0.0f64, 0.0f64)));
                }
            }
            DUPLICATE_ITEM => {
                if CopyAccess::capture().copy {
                    changed(apply_transform(v(24.0f64, 24.0f64), 0.0f64, 1));
                }
            }
            PASTE_HOLD => {
                if PlanRef::from_raw(app().clipboard.get()).flag(c"wallBand") {
                    crate::walls::paste_band();
                    return true;
                }
                if app().edit_mode.get() == POSITION_PASTE {
                    edit_mode(0);
                }
                if !app().clipboard.get().is_null() {
                    changed(paste_selection(v(0.0f64, 0.0f64)));
                }
            }
            MULTIPLE_COPY | COPY_POSITION => {
                if !app().sel.get().is_null() {
                    let next: i32 = if app().copy_mode.get() == cmd { 0 } else { cmd };
                    set_tool(SELECT_TOOL);
                    app().copy_mode.set(next);
                    update_ui();
                    redraw();
                }
            }
            POSITION_PASTE => {
                if PlanRef::from_raw(app().clipboard.get()).flag(c"wallBand") {
                    crate::walls::paste_band();
                } else if !app().clipboard.get().is_null() {
                    edit_mode(POSITION_PASTE);
                }
            }
            POINT_MOVE | CENTER_ITEM | PARALLEL_ITEM | REFLECT_ITEM | ADD_BREAK => {
                if !app().sel.get().is_null() || cmd == ADD_BREAK {
                    edit_mode(cmd);
                }
            }
            _ => {
                return false;
            }
        }
    }
    return true;
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PathKind {
    Walk,
    Cad,
    Roof,
    Terrain,
    Molding,
    Shape,
}

#[derive(Clone, Copy)]
struct PathSpec {
    kind: PathKind,
    open: bool,
    run: bool,
    site: bool,
    cad_midpoints: bool,
    available: bool,
}

impl PathSpec {
    fn describe(o: PlanRef<'_>, group: &std::ffi::CStr, run: bool) -> Self {
        let mut kind = PathKind::Shape;
        let mut available = false;
        let walk = !o.field(c"points").is_null() && !o.field(c"speed").is_null();
        let site = site_path_group(group);
        let closed = o.flag(c"closed");
        let name = o.text(c"kind").to_bytes();
        let open = if walk {
            !closed
        } else if name == b"arrow" {
            true
        } else if group == c"cadShapes" && !o.field(c"pts").is_null() {
            !closed
        } else {
            site_open_path(o, group)
                || (!closed && matches!(group.to_bytes(), b"moldingPolylines" | b"mepRuns"))
        };
        if !o.field(c"baseA").is_null()
            && o.field(c"dormerId").is_null()
            && (3..=2048).contains(&o.field(c"outline").count())
        {
            kind = PathKind::Roof;
            available = true;
        } else if walk && (2..=4096).contains(&o.field(c"points").count()) {
            kind = PathKind::Walk;
            available = true;
        } else if group == c"terrain" {
            kind = PathKind::Terrain;
            available = true;
        } else {
            let n = o.field(c"pts").count();
            if (2..=2048).contains(&n) {
                kind = match group.to_bytes() {
                    b"cadShapes" => PathKind::Cad,
                    b"moldingPolylines" => PathKind::Molding,
                    _ => PathKind::Shape,
                };
                available = site
                    || matches!(name, b"arrow" | b"cloud")
                    || matches!(
                        group.to_bytes(),
                        b"cadShapes" | b"moldingPolylines" | b"mepRuns"
                    )
                    || (n >= 3 && matches!(group.to_bytes(), b"countertops" | b"slabs"));
            }
        }
        Self {
            kind,
            open,
            run,
            site,
            available,
            cad_midpoints: !matches!(name, b"arc" | b"line" | b"spline"),
        }
    }

    fn key(self) -> &'static std::ffi::CStr {
        match self.kind {
            PathKind::Walk => c"points",
            PathKind::Roof => c"outline",
            PathKind::Terrain => c"perimeter",
            _ => c"pts",
        }
    }

    fn grip(self, points: PlanRef<'_>, q: V, zoom: f64, radius: i32, cad: bool) -> i32 {
        let n = points.count();
        let spacing = midpoint_spacing(self.run, self.site);
        for mid in [false, true] {
            if mid && cad && !self.cad_midpoints {
                break;
            }
            for i in 0..n {
                let a = points.at(i).xy();
                let center = if mid {
                    if self.open && i + 1 == n {
                        break;
                    }
                    let b = points.at((i + 1) % n).xy();
                    if dist(a, b) * zoom < spacing {
                        continue;
                    }
                    mul(add(a, b), 0.5)
                } else {
                    a
                };
                if dist(q, center) * zoom < f64::from(radius) + if mid { 2.0 } else { 4.0 } {
                    return i
                        .checked_mul(2)
                        .and_then(|base| base.checked_add(100 + i32::from(mid)))
                        .unwrap_or(0);
                }
            }
        }
        0
    }
}

#[derive(Default)]
pub(crate) struct PathHandles {
    pub(crate) points: Vec<V>,
    pub(crate) open: bool,
    pub(crate) run: bool,
    pub(crate) site: bool,
}

fn midpoint_spacing(run: bool, site: bool) -> f64 {
    if run {
        36.
    } else if site {
        28.
    } else {
        22.
    }
}

impl PathHandles {
    pub(crate) fn spacing(&self) -> f64 {
        midpoint_spacing(self.run, self.site)
    }
}

/// # Safety
/// Called by the editor with a live object. Only site_perimeter may
/// manufacture a temporary boundary. Complete that operation before taking
/// the short read borrow passed to the consumer.
unsafe fn read_path<T>(object: PlanRef<'_>, read: impl FnOnce(PathSpec, PlanRef<'_>) -> T) -> T {
    let (drawing, library) = unsafe {
        (
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(scene_library().data),
        )
    };
    let group = entity_location(drawing, object).map_or(c"", |(key, _)| key);
    let run = !object.is_null() && !run_definition(library, object).is_null();
    let info = PathSpec::describe(object, group, run);
    let points = if !info.available {
        PlanRef::empty()
    } else if info.kind == PathKind::Terrain {
        let shape = unsafe { PlanRef::from_raw(site_perimeter(object.as_ptr().cast_mut())) };
        if (2..=2048).contains(&shape.count()) {
            shape
        } else {
            PlanRef::empty()
        }
    } else {
        object.field(info.key())
    };
    read(info, points)
}

/// # Safety
/// The active drawing and terrain cache must stay live while copying
/// the vertices. The returned coordinates are independent of the cache.
pub(crate) unsafe fn selected_handles(object: PlanRef<'_>) -> PathHandles {
    unsafe {
        read_path(object, |info, list| PathHandles {
            points: list.children().map(PlanRef::xy).collect(),
            open: info.open,
            run: info.run,
            site: info.site,
        })
    }
}

/// # Safety
/// The object and current plan must be live on the editor thread.
#[no_mangle]
pub unsafe extern "C" fn open_edit_path(o: *mut Json) -> bool {
    // SAFETY: no mutation occurs during classification.
    let object = unsafe { PlanRef::from_raw(o) };
    let group = entity_location(unsafe { PlanRef::from_raw(plan()) }, object)
        .map_or(c"", |(group, _)| group);
    PathSpec::describe(object, group, false).open
}

/// # Safety
/// The returned array is borrowed from the object or the terrain cache.
/// The caller must finish reading it before further editor operations.
#[no_mangle]
pub unsafe extern "C" fn editable_ring(o: *mut Json) -> *mut Json {
    unsafe { read_path(PlanRef::from_raw(o), |_, list| list.as_ptr().cast_mut()) }
}

/// # Safety
/// Called on the UI thread with the current live selection.
pub(crate) unsafe fn selected_grip(o: *mut Json, q: V) -> i32 {
    let cad = unsafe { cad_selected(o) };
    let radius = unsafe { handle_radius() };
    let zoom = tool_zoom();
    unsafe {
        read_path(PlanRef::from_raw(o), |info, points| {
            info.grip(points, q, zoom, radius, cad)
        })
    }
}

/// # Safety
/// The selection and point list must be live on the UI thread.
#[no_mangle]
pub unsafe extern "C" fn ring_grip(pts: *mut Json, q: V) -> i32 {
    if pts.is_null() || !on_editor_thread() {
        return 0;
    }
    let o = app().sel.get();
    // SAFETY: classify without touching the automatic terrain boundary, since
    // the input may already point to the cache produced by editable_ring.
    let object = unsafe { PlanRef::from_raw(o) };
    let group = entity_location(unsafe { PlanRef::from_raw(plan()) }, object)
        .map_or(c"", |(group, _)| group);
    let info = PathSpec::describe(object, group, !unsafe { run_info(o) }.is_null());
    unsafe {
        info.grip(
            PlanRef::from_raw(pts),
            q,
            tool_zoom(),
            handle_radius(),
            cad_selected(o),
        )
    }
}

#[derive(Clone, Copy)]
struct VertexEdit {
    index: i32,
    split: bool,
    dest: V,
}

/// Vertex handles use even codes for points and odd codes for edges.
/// Reject invalid or stale indices before an editor operation starts.
pub(crate) fn vertex_handle(handle: i32, count: i32) -> Option<(i32, bool)> {
    let code = handle.checked_sub(100).filter(|&n| n >= 0)?;
    let index = code / 2;
    (index < count).then_some((index, code % 2 == 1))
}

impl VertexEdit {
    fn decode(handle: i32, dest: V, count: i32) -> Option<Self> {
        let (index, split) = vertex_handle(handle, count)?;
        (dest.x + dest.y)
            .is_finite()
            .then_some(Self { index, split, dest })
    }

    fn draft(self, info: PathSpec, points: PlanRef<'_>, arc: bool) -> Option<json::Owned> {
        let i = self.index;
        if points.kind() != ARRAY
            || !(0..points.count()).contains(&i)
            || (self.split && info.open && i + 1 == points.count())
        {
            return None;
        }
        let mut edited = points.duplicate()?;
        if self.split {
            if !edited.edit().insert_owned(i + 1, owned_point(self.dest)) {
                return None;
            }
        } else {
            edited.edit().at(i).set_xy(self.dest);
        }
        let list = edited.view();
        let n = list.count();
        let point = |k| list.at(k).xy();
        match info.kind {
            PathKind::Walk => {
                if n > 4096 {
                    return None;
                }
                for j in i32::from(info.open)..n {
                    if dist(point(j), point(if j == 0 { n - 1 } else { j - 1 })) < 0.5 {
                        return None;
                    }
                }
            }
            PathKind::Cad if arc => {
                if self.split || n < 3 {
                    return None;
                }
                arc_through(point(0), point(1), point(2))?;
            }
            PathKind::Cad => (),
            _ if info.open => {
                if (1..n).any(|j| dist(point(j), point(j - 1)) < 0.05) {
                    return None;
                }
            }
            _ => {
                // Validate a coordinate copy so clockwise rings keep their
                // original order and their per-edge flags remain aligned.
                if !(3..=2048).contains(&n) {
                    return None;
                }
                let mut vertices: Vec<_> = list.children().map(PlanRef::xy).collect();
                if outline_area(&vertices) < 0.0 {
                    vertices.reverse();
                }
                if !simple_outline(&vertices) {
                    return None;
                }
            }
        }
        Some(edited)
    }

    fn apply(self, mut object: PlanEdit<'_>, info: PathSpec, draft: json::Owned) {
        if info.kind == PathKind::Cad {
            if self.split && object.view().is(c"kind", c"line") {
                object.set_text(c"kind", c"polyline");
            }
            object.unset(c"box");
            object.unset(c"rect");
        } else if info.kind != PathKind::Walk && self.split {
            let key = if info.kind == PathKind::Molding {
                c"skip"
            } else {
                c"waterfall"
            };
            let mut ends = object.field(key);
            let mut duplicate = false;
            let index = f64::from(self.index);
            for j in 0..ends.view().count() {
                let point = ends.view().at(j);
                if point.kind() != NUMBER {
                    continue;
                }
                let value = point.scalar_number();
                if value > index {
                    ends.at(j).update_scalar(value + 1.0);
                } else if value == index {
                    duplicate = true;
                }
            }
            if duplicate {
                ends.append_owned(json::Owned::number(index + 1.0));
            }
        }
        object.replace(info.key(), draft);
    }
}

/// Use the same vertex decoder as a committed edit, but write only
/// to the preview. The path and its timing keys remain untouched.
pub(crate) fn dragged_walk(
    library: PlanRef<'_>,
    drawing: PlanRef<'_>,
    path: PlanRef<'_>,
    drag: ShapeDrag,
) -> Option<json::Owned> {
    let info = PathSpec::describe(path, c"walkPaths", false);
    if !info.available || info.kind != PathKind::Walk {
        return None;
    }
    let mut draft = path.duplicate()?;
    if drag.handle < 100 {
        ItemTransform::resolve(library, drawing, path).apply(
            draft.edit(),
            Transform {
                delta: sub(drag.dest, drag.start),
                ..Default::default()
            },
        );
    } else {
        let points = path.field(info.key());
        let edit = VertexEdit::decode(drag.handle, drag.dest, points.count())?;
        let next = edit.draft(info, points, false)?;
        edit.apply(draft.edit(), info, next);
    }
    Some(draft)
}

#[test]
fn walk_drag_rejects_stale_handles_and_keeps_the_original_key_points() {
    let path =
        json::Owned::from_bytes(br#"{"speed":2,"points":[{"x":0,"y":0},{"x":24,"y":0}]}"#).unwrap();
    let before = path.view().stamp(0);
    let preview = |handle, dest| {
        dragged_walk(
            PlanRef::empty(),
            PlanRef::empty(),
            path.view(),
            ShapeDrag {
                start: v(0., 0.),
                dest,
                handle,
                shift: false,
                ctrl: false,
                zoom: 1.,
            },
        )
    };
    let split = preview(101, v(12., 5.)).unwrap();
    assert_eq!(split.view().field(c"points").count(), 3);
    assert_eq!(split.view().field(c"points").at(1).xy().y, 5.);
    assert!(preview(104, v(6., 8.)).is_none());
    assert!(preview(102, v(0.125, 0.)).is_none());
    let moved = preview(0, v(5., 8.)).unwrap();
    assert_eq!(moved.view().field(c"points").at(0).xy().x, 5.);
    assert_eq!(path.view().stamp(0), before);
}

/// # Safety
/// Supply the current editable object on the editor thread or a detached
/// copy used to draw a preview. The geometry is never borrowed across edits.
#[no_mangle]
pub unsafe extern "C" fn edit_ring_vertex(o: *mut Json, handle: i32, dest: V) -> bool {
    if handle < 100 || o.is_null() || !on_editor_thread() {
        return false;
    }
    // SAFETY: the current editor owns the document, library and optional
    // terrain cache. Only a detached copy leaves this read pass.
    let arc = unsafe { PlanRef::from_raw(o) }.is(c"kind", c"arc");
    let change = unsafe {
        read_path(PlanRef::from_raw(o), |info, points| {
            let edit = VertexEdit::decode(handle, dest, points.count())?;
            let draft = if info.run {
                None
            } else {
                Some(edit.draft(info, points, arc)?)
            };
            Some((info, edit, draft))
        })
    };
    let Some((info, edit, draft)) = change else {
        return false;
    };
    let Some(draft) = draft else {
        // SAFETY: run handles belong to the active utility editor.
        return unsafe {
            edit_run_handle(o, handle, app().start.get(), dest, app().drag_ctrl.get())
        };
    };
    if info.kind == PathKind::Roof {
        unsafe { mark_plane(plan(), o) };
    }
    edit.apply(unsafe { PlanEdit::from_raw(o) }, info, draft);
    true
}

fn split_path_at(mut object: PlanEdit<'_>, p: V) -> bool {
    let pts = object.view().field(c"pts");
    let n = pts.count();
    if n < 2 || object.view().is(c"kind", c"arc") {
        return false;
    }
    let mut best = 1e12;
    let mut found = None;
    for i in 1..n + i32::from(object.view().flag(c"closed")) {
        let a = pts.at(i - 1).xy();
        let b = pts.at(i % n).xy();
        let q = closest(p, a, b);
        let distance = dist(p, q);
        if distance < best && dist(a, q) > 0.001 && dist(b, q) > 0.001 {
            best = distance;
            found = Some((i, q));
        }
    }
    let Some((index, q)) = found else {
        return false;
    };
    if !object.field(c"pts").insert_owned(index, owned_point(q)) {
        return false;
    }
    if object.view().is(c"kind", c"line") {
        object.set_text(c"kind", c"polyline");
    }
    object.unset(c"rect");
    object.unset(c"box");
    true
}

#[derive(Clone, Copy)]
struct Subject<'a> {
    object: PlanRef<'a>,
    kind: &'a CStr,
    exterior: bool,
    copy: bool,
    movable: bool,
    reflect: bool,
}

impl<'a> Subject<'a> {
    fn new(group: &'a CStr, object: PlanRef<'a>, exterior: bool) -> Self {
        let kind = kind_for_object(group, object);
        let reflect = group == c"annotations"
            || matches!(
                kind.to_bytes(),
                b"dimension"
                    | b"cad"
                    | b"cad-import"
                    | b"cad-block"
                    | b"countertop"
                    | b"molding-polyline"
                    | b"corner-trim"
                    | b"framing-line"
                    | b"framing-member"
            );
        let movable = !matches!(kind.to_bytes(), b"wire" | b"foundation");
        let copy = movable
            && !matches!(
                kind.to_bytes(),
                b"wall-region" | b"living-area" | b"terrain"
            );
        Self {
            object,
            kind,
            exterior,
            copy,
            movable,
            reflect,
        }
    }

    fn native(self) -> *mut Json {
        self.object.as_ptr().cast_mut()
    }
}

fn roof_normal(
    faces: FaceView<'_>,
    wall: PlanRef<'_>,
    offset: f64,
    building: impl Fn(&Room) -> bool,
) -> Option<V> {
    if wall.is_null() {
        return None;
    }
    let position = (offset >= 0.).then(|| wall.along(offset));
    for edge in faces.edges() {
        if edge.wall != wall.as_ptr().cast_mut() {
            continue;
        }
        if position.is_some_and(|q| dist(q, closest(q, edge.a, edge.b)) > 0.01) {
            continue;
        }
        let [left, right] =
            [edge.left, edge.right].map(|index| faces.room(index).is_some_and(&building));
        if left != right {
            return Some(mul(
                perp(unit(sub(edge.b, edge.a))),
                if left { -1. } else { 1. },
            ));
        }
    }
    None
}

/// Resolve face tags against the current owners. Replacing a room tag
/// between detection and a roof operation must not leave a dangling read.
pub(crate) struct RoofSides<'a> {
    graph: FaceView<'a>,
    level: &'a CStr,
    profiles: RoomProfiles<'a>,
    stored: PlanRef<'a>,
    temporary: PlanRef<'a>,
}

impl<'a> RoofSides<'a> {
    pub(crate) fn new(
        library: PlanRef<'a>,
        drawing: PlanRef<'a>,
        temporary: PlanRef<'a>,
        graph: FaceView<'a>,
        level: i32,
    ) -> Self {
        Self {
            graph,
            level: drawing.field(c"levels").at(level).id(),
            profiles: RoomProfiles::new(library, library, drawing),
            stored: drawing.field(c"roomTags"),
            temporary: temporary.field(c"roomTags"),
        }
    }

    pub(crate) fn here(&self, wall: PlanRef<'_>) -> bool {
        !wall.is_null() && wall.is(c"levelId", self.level)
    }

    pub(crate) fn normal(&self, wall: PlanRef<'_>, offset: f64) -> Option<V> {
        if !self.here(wall) {
            return None;
        }
        roof_normal(self.graph, wall, offset, |room| {
            let tag = self.stored.resolve_child(room.tag);
            let tag = if tag.is_null() {
                self.temporary.resolve_child(room.tag)
            } else {
                tag
            };
            building_kind(self.profiles.kind(tag))
        })
    }
}

/// # Safety
/// Keep the detected face arrays, room stores and current plan available
/// for this short query. Room tags and walls are only compared by identity.
unsafe fn current_roof_normal(identity: *mut Json, offset: f64) -> Option<V> {
    let editor = app();
    let (drawing, library, temporary, graph) = unsafe {
        (
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(editor.room_refs.get()),
            FaceView::from_raw(editor.faces.as_ptr()),
        )
    };
    let wall = drawing.field(c"walls").resolve_child(identity);
    RoofSides::new(library, drawing, temporary, graph, editor.level.get()).normal(wall, offset)
}

/// # Safety
/// Supply an editor wall identity and, if requested, space for a
/// single direction. The active face graph must remain unchanged.
#[no_mangle]
pub unsafe extern "C" fn roof_edge(w: *mut Json, offset: f64, outside: *mut V) -> bool {
    if !editor_available() {
        return false;
    }
    let Some(normal) = (unsafe { current_roof_normal(w, offset) }) else {
        return false;
    };
    if !outside.is_null() {
        unsafe { outside.write(normal) }
    }
    true
}

/// # Safety
/// The editor's face graph belongs to this drawing and remains readable
/// while computing the exterior sides of walls and openings.
unsafe fn describe<'a>(drawing: PlanRef<'a>, selected: SelectedRow<'a>) -> Subject<'a> {
    let group = selected.group;
    let object = selected.row;
    let exterior = match kind_for_object(group, object).to_bytes() {
        b"wall" => current_roof_normal(object.as_ptr().cast_mut(), -1.).is_some(),
        b"opening" => {
            let wall = drawing.field(c"walls").find_id(object.text(c"wallId"));
            current_roof_normal(wall.as_ptr().cast_mut(), object.num(c"offset")).is_some()
                && !wall.field(c"roof").flag(c"gable")
        }
        _ => false,
    };
    Subject::new(group, object, exterior)
}

#[derive(Clone, Copy)]
pub(crate) struct SelectionAction<'a> {
    pub definition: PlanRef<'a>,
    pub cmd: i32,
    pub band: i32,
    pub enabled: bool,
    pub checked: bool,
}

impl SelectionAction<'_> {
    fn native(self) -> EditAction {
        EditAction {
            definition: self.definition.as_ptr().cast_mut(),
            cmd: self.cmd,
            band: self.band,
            enabled: self.enabled,
            checked: self.checked,
        }
    }
}

fn paint_action(a: &mut SelectionAction<'_>, opts: PlanRef<'_>, tool: i32, variant: i32) -> bool {
    if tool != PAINT_TOOL || variant == PAINT_PICK {
        return false;
    }
    let adjust = variant == PAINT_EDIT;
    match a.cmd {
        MAT_COMPONENT..=MAT_WHOLE => {
            let mut scope = opts.text(if adjust { c"adjustScope" } else { c"scope" });
            if scope.is_empty() {
                scope = if adjust { c"plan" } else { c"component" };
            }
            let scopes = [c"component", c"object", c"room", c"floor", c"plan"];
            a.checked = scopes[(a.cmd - MAT_COMPONENT) as usize] == scope;
        }
        MAT_MATCH => a.checked = opts.option(c"match", true),
        _ if adjust => return false,
        MAT_DUPLICATE | MAT_RESTORE => {
            let pick = opts.field(c"material");
            let cleared = !pick.is_null() && pick.kind() == NIL;
            if a.cmd == MAT_DUPLICATE {
                a.enabled = !cleared
            } else {
                a.checked = cleared
            }
        }
        MAT_BLEND => a.checked = opts.flag(c"blend"),
        _ => {}
    }
    true
}

fn matching_types(def: PlanRef<'_>, subjects: &[Subject<'_>]) -> bool {
    let types = def.field(c"types");
    !subjects.is_empty()
        && (subjects.len() == 1 || !def.flag(c"single"))
        && (types.is_null()
            || subjects
                .iter()
                .all(|s| types.children().any(|t| t.as_text() == s.kind)))
}

fn cad_action(a: &mut SelectionAction<'_>, subjects: &[Subject<'_>]) -> bool {
    if a.cmd == CAD_JOIN_CHAINS && subjects.len() < 2 {
        return false;
    }
    a.checked = a.cmd == CAD_CLOSE;
    subjects.iter().all(|s| {
        let item = s.object;
        let kind = item.text(c"kind").to_bytes();
        match a.cmd {
            CAD_CLOSE => {
                a.checked &= item.flag(c"closed");
                matches!(kind, b"polyline" | b"spline") && item.field(c"pts").count() >= 3
            }
            CAD_LINE_ARC => matches!(kind, b"line" | b"arc"),
            CAD_SIMPLIFY => kind == b"polyline",
            CAD_OFFSET => matches!(
                kind,
                b"line" | b"polyline" | b"arc" | b"circle" | b"ellipse"
            ),
            CAD_JOIN_CHAINS => kind == b"line" || (kind == b"polyline" && !item.flag(c"closed")),
            _ => false,
        }
    })
}

fn drawing_action(
    a: &mut SelectionAction<'_>,
    subjects: &[Subject<'_>],
    drawing: PlanRef<'_>,
    profiles: RoomProfiles<'_>,
) -> Option<bool> {
    let first = subjects.first()?.object;
    let n = subjects.len();
    let cmd = a.cmd;
    Some(match cmd {
        ADD_BREAK | PARALLEL_ITEM | POINT_MOVE | CENTER_ITEM | COPY_POSITION | MULTIPLE_COPY
        | TRANSFORM | REFLECT_ITEM | ALIGN_ITEMS => {
            if cmd == REFLECT_ITEM {
                a.enabled = subjects.iter().all(|s| s.reflect);
                true
            } else if cmd == COPY_POSITION || cmd == MULTIPLE_COPY {
                subjects.iter().any(|s| s.copy)
            } else {
                subjects.iter().filter(|s| s.movable).take(2).count()
                    > usize::from(cmd == ALIGN_ITEMS)
            }
        }
        HINGE | SWING => subjects.iter().any(|s| s.object.is(c"kind", c"door")),
        DIM_EXTENSIONS | DIM_TEXT | DIM_MARK => !first.is(c"kind", c"angular"),
        SUN_CLEAR => {
            let shadows = drawing.field(c"sunShadows");
            a.enabled = subjects
                .iter()
                .any(|s| !shadows.field(s.object.id()).is_null());
            true
        }
        ADD_STAIR_BREAK | REMOVE_STAIR_BREAK => {
            !subjects
                .iter()
                .any(|s| matches!(s.object.text(c"type").to_bytes(), b"landing" | b"ramp"))
                && subjects
                    .iter()
                    .any(|s| s.object.option(c"breakline", true) == (cmd == REMOVE_STAIR_BREAK))
        }
        EXPLODE_UNIT => !first.field(c"mulled").is_null(),
        MOLD_ROOM_PATH => profiles.kind(first) != c"exterior",
        EL_RESET_BOW => {
            a.enabled = subjects.iter().any(|s| !s.object.field(c"bow").is_null());
            true
        }
        CAD_BREAK => matches!(
            first.text(c"kind").to_bytes(),
            b"line" | b"polyline" | b"arc" | b"circle"
        ),
        CAD_JOIN | CAD_FILLET | CAD_CHAMFER | CAD_SET_RADIUS => first.is(c"kind", c"line"),
        CAD_MAKE_BLOCK => n >= 2,
        CAD_CLOSE | CAD_LINE_ARC | CAD_SIMPLIFY | CAD_OFFSET | CAD_JOIN_CHAINS => {
            cad_action(a, subjects)
        }
        CAM_PATH => first.is(c"kind", c"perspective"),
        SITE_DEL_REF => {
            a.enabled = !first.field(c"refPoint").is_null();
            true
        }
        GABLE_WINDOW => {
            !drawing.field(c"layerLocks").flag(c"roof-gable-lines")
                && subjects.iter().any(|s| s.exterior)
        }
        GABLE_WALLS | HIP_WALLS => {
            let mut show = false;
            a.checked = cmd == GABLE_WALLS;
            for s in subjects.iter().filter(|s| s.exterior) {
                let roof = s.object.field(c"roof");
                a.checked &= roof.flag(c"gable");
                show |= cmd != HIP_WALLS
                    || roof.flag(c"gable")
                    || roof.flag(c"dutch")
                    || roof.flag(c"shedHigh");
            }
            show
        }
        REPLACE_LIBRARY => subjects.iter().all(|s| s.kind == subjects[0].kind),
        _ => return None,
    })
}

/// # Safety
/// The drawing and each subject must be live in the current editor.
/// The legacy geometry and layer queries here do not dispatch messages,
/// transfer the input, or replace anything in the borrowed trees.
unsafe fn editor_action(
    library: PlanRef<'_>,
    a: &mut SelectionAction<'_>,
    subjects: &[Subject<'_>],
    drawing: PlanRef<'_>,
) -> bool {
    let Some(&first) = subjects.first() else {
        return false;
    };
    let cmd = a.cmd;
    let p = drawing.as_ptr().cast_mut();
    let item = first.native();
    match cmd {
        PASTE_HOLD => {
            let clip = unsafe { PlanRef::from_raw(app().clipboard.get()) };
            a.enabled = !clip.is_null() && !clip.flag(c"wallBand");
        }
        MAKE_WELL => a.enabled = needs_stairwell(p, item, stair_layout(p, item, None, null_mut())),
        OPEN_2D | CLOSE_2D | OPEN_3D | CLOSE_3D => {
            let three = cmd >= OPEN_3D;
            let open = matches!(cmd, OPEN_2D | OPEN_3D);
            let key = if three { c"showOpen3d" } else { c"showOpen2d" };
            let mut show = false;
            a.enabled = false;
            let rules = OpeningRules::new(library, drawing);
            for subject in subjects {
                if !rules.operable(subject.object, three) {
                    continue;
                }
                show = true;
                a.enabled |= rules.details(subject.object).view().flag(key) != open;
            }
            return show;
        }
        MAKE_UNIT => {
            if subjects.len() < 2 {
                return false;
            }
            a.enabled = can_mull();
        }
        EL_TO_GFCI | EL_TO_110 => {
            let mut change = false;
            for s in subjects {
                let device = PlanRef::from_raw(device_meta(s.native()));
                if !device.is(c"kind", c"outlet")
                    || !device.is(c"mount", c"wall")
                    || !device.field(c"circuit").is_null()
                {
                    return false;
                }
                change |= convertible_outlet(s.native(), cmd == EL_TO_GFCI);
            }
            return change;
        }
        EL_ON | EL_OFF | EL_BRIGHTNESS | EL_LIGHT_SET => {
            return subjects.iter().any(|s| {
                has_lights(s.native())
                    && (matches!(cmd, EL_BRIGHTNESS | EL_LIGHT_SET)
                        || light_state(p, s.native(), null_mut()) == (cmd == EL_OFF))
            })
        }
        EL_SET_DEFAULT => {
            return subjects.len() == 1
                && (first.kind == c"wire" || !device_slot(item, false).is_null())
        }
        CAB_OPEN_DOORS | CAB_CLOSE_DOORS | CAB_OPEN_DRAWERS | CAB_CLOSE_DRAWERS | CAB_GENERATE => {
            let opening = matches!(cmd, CAB_OPEN_DOORS | CAB_OPEN_DRAWERS);
            let field = if cmd <= CAB_CLOSE_DOORS {
                c"openDoors"
            } else {
                c"openDrawers"
            };
            a.enabled = cmd == CAB_GENERATE;
            for s in subjects {
                let spec = cabinet_spec(library, s.object);
                if spec.is_null() || group_locked(library, drawing, c"objects", s.object) {
                    return false;
                }
                if cmd == CAB_GENERATE {
                    if !cabinet_shape(spec, s.object).top {
                        return false;
                    }
                } else if !has_fronts(spec) {
                    return false;
                }
                a.enabled |= s.object.field(c"props").flag(field) != opening;
            }
        }
        CAB_SET_DEFAULT => return cabinet_spec(library, first.object).flag(c"standard"),
        WALK_PREVIEW => a.checked = walk_panel_path() == item,
        WALK_KEY_ADD => {
            a.enabled = !item_locked(item);
            a.checked = app().variant.get() == cmd
                && PlanRef::from_raw(app().tool_options.get()).is(c"id", first.object.id());
        }
        WALK_KEY_DELETE => {
            a.enabled = !item_locked(item)
                && first
                    .object
                    .field(c"points")
                    .at(app().picked_frame.get())
                    .field(c"key")
                    .count()
                    > 0;
        }
        REVERSE_WALL => {
            return subjects
                .iter()
                .any(|s| wall_has_layers(drawing, s.object) && !item_locked(s.native()))
        }
        REMOVE_GABLE => {
            return drawing.field(c"gableLines").children().any(|line| {
                !item_locked(line.as_ptr().cast_mut())
                    && !entry_planes_locked(library, drawing, line)
                    && subjects.iter().any(|s| covers_opening(line, s.object.id()))
            })
        }
        FRAME_SELECTED => {
            a.enabled = subjects.iter().any(|s| {
                if s.kind == c"room" {
                    let level = drawing
                        .field(c"levels")
                        .find_id(s.object.text(c"levelId"))
                        .as_ptr()
                        .cast_mut();
                    !level.is_null()
                        && (!frame_retained(p, FRAME_FLOOR, level)
                            || !frame_retained(p, FRAME_CEILING, level))
                } else {
                    !frame_retained(
                        p,
                        if s.kind == c"wall" {
                            FRAME_WALL
                        } else {
                            FRAME_ROOF
                        },
                        s.native(),
                    )
                }
            });
        }
        FRAME_PARENT => a.enabled = subjects.iter().any(|s| rebuildable_parent(p, s.native())),
        _ => {}
    }
    true
}

/// # Safety
/// The editor thread must keep its selection, face graph and plan fixed for
/// this query. Results borrow only the supplied command catalog.
pub(crate) unsafe fn selection_actions(
    library: PlanRef<'_>,
    capacity: usize,
) -> Vec<SelectionAction<'_>> {
    if capacity == 0 || !editor_available() || !workspace_active().is_null() || walker_view() {
        return Vec::new();
    }
    let count = selection_count();
    if count == 0 && app().tool.get() != PAINT_TOOL {
        return Vec::new();
    }
    let drawing = PlanRef::from_raw(plan());
    let profiles = RoomProfiles::new(library, library, drawing);
    let editor = app();
    // SAFETY: actions only inspect the live selection. A missing row
    // invalidates the command set before any action can be enabled.
    let Some(rows) = (unsafe { selected_items(drawing, &editor) }) else {
        return Vec::new();
    };
    let subjects: Vec<_> = rows
        .into_iter()
        .map(|item| unsafe { describe(drawing, item) })
        .collect();
    let view = if app().view.get() == PLAN_VIEW {
        c"plan"
    } else {
        c"3d"
    };
    let mut result = Vec::new();
    for definition in library.field(c"editBar").children() {
        if !definition.field(c"view").is_null() && !definition.is(c"view", view) {
            continue;
        }
        let cmd = command_for(library, definition.id().to_bytes());
        if cmd == 0 {
            continue;
        }
        let mut item = SelectionAction {
            definition,
            cmd,
            band: definition.num(c"band") as i32,
            enabled: true,
            checked: false,
        };
        let show = if definition.flag(c"empty") {
            paint_action(
                &mut item,
                PlanRef::from_raw(app().prefs.get()).field(c"materials"),
                app().tool.get(),
                app().variant.get(),
            )
        } else if matching_types(definition, &subjects) {
            item.checked = app().edit_mode.get() == cmd
                || app().variant.get() == cmd
                || app().copy_mode.get() == cmd;
            drawing_action(&mut item, &subjects, drawing, profiles)
                .unwrap_or_else(|| editor_action(library, &mut item, &subjects, drawing))
        } else {
            false
        };
        if show {
            item.cmd = match cmd {
                EL_ON => EL_SELECTION_ON,
                EL_OFF => EL_SELECTION_OFF,
                other => other,
            };
            result.push(item);
            if result.len() == capacity {
                break;
            }
        }
    }
    result
}

/// # Safety
/// Supply space for capacity native actions on the editor thread. The
/// returned definitions are borrowed until the command catalog is released.
#[no_mangle]
pub unsafe extern "C" fn edit_actions(out: *mut EditAction, capacity: i32) -> i32 {
    if out.is_null() || capacity <= 0 || !editor_available() {
        return 0;
    }
    let actions =
        unsafe { selection_actions(PlanRef::from_raw(scene_library().data), capacity as usize) };
    for (i, action) in actions.iter().enumerate() {
        // SAFETY: the query stops at capacity. Do not read the caller's
        // potentially uninitialized buffer or touch any unused tail.
        unsafe { out.add(i).write(action.native()) };
    }
    actions.len() as i32
}

#[derive(Clone, Copy)]
struct GripScale {
    zoom: f64,
    radius: i32,
}

impl PlanGrips {
    // Add handles in priority order. A small symbol must still expose
    // its move and rotation handles even when the corners overlap.
    fn add_handle(&mut self, scale: GripScale, code: i32, point: V) {
        let Ok(index) = usize::try_from(self.n) else {
            return;
        };
        if self.handles().any(|(other, pos)| {
            other != GRIP_ROTATE && dist(pos, point) * scale.zoom < f64::from(2 * scale.radius + 1)
        }) {
            return;
        }
        if let (Some(slot), Some(id)) = (self.at.get_mut(index), self.code.get_mut(index)) {
            *slot = point;
            *id = code;
            self.n += 1;
        }
    }
}

#[test]
fn handle_builder_keeps_priority_and_respects_both_limits() {
    let scale = GripScale {
        zoom: 1.,
        radius: 4,
    };
    let mut g = PlanGrips::default();
    g.add_handle(scale, GRIP_ROTATE, v(0., 0.));
    g.add_handle(scale, GRIP_MOVE, v(0., 0.));
    g.add_handle(scale, GRIP_EDGE, v(8., 0.));
    assert_eq!(g.n, 2);
    for i in 1..=20 {
        g.add_handle(scale, GRIP_EDGE, v(9. * f64::from(i), 0.));
    }
    assert_eq!(g.handles().count(), g.at.len());
    assert_eq!(g.at[11].x, 90.);
    for n in [i32::MIN, -1, i32::MAX] {
        g.n = n;
        g.add_handle(scale, GRIP_MOVE, v(-42., 0.));
        assert_eq!(g.n, n);
        assert_eq!(g.at[0].x, 0.);
    }
}

fn rotate_grip(plan: PlanRef<'_>, prefs: PlanRef<'_>, wall: PlanRef<'_>, mid: V, scale: f64) -> V {
    let u = unit(wall.direction());
    let normal = perp(u);
    let zoom = fmax(0.01, scale);
    let reach = wall.num(c"thickness") * 0.5 + 18. / zoom;
    let home = sub(mid, mul(normal, reach));
    if !prefs.option(c"temporaryDimensions", true) {
        return home;
    }
    let dims = dimension_clearances(plan, wall.as_ptr().cast_mut(), scale);
    let tolerance = (grip_radius(prefs) + 5) as f64;
    let mut best = f64::INFINITY;
    let mut pick = home;
    let mut offsets = vec![-reach, reach + (12. + tolerance) / zoom];
    for gap in &dims {
        let a = add(gap.a, gap.shift);
        let b = add(gap.b, gap.shift);
        let label = fixed_cstr(&gap.label).to_bytes().len() as f64 * 3.6;
        for pt in [mul(add(a, b), 0.5), a] {
            let out = dot(sub(pt, mid), normal);
            offsets.push(
                (out.abs() + (tolerance + 10. + label * normal.x.abs()) / zoom).copysign(out),
            );
        }
    }
    for k in -3..=3 {
        let x = (18 * k) as f64 / zoom;
        if x.abs() >= length(wall.direction()) * 0.5 {
            continue;
        }
        for &off in &offsets {
            let q = add(add(mid, mul(u, x)), mul(normal, off));
            let distance = dist(home, q);
            if distance >= best {
                continue;
            }
            let blocked = dims.iter().any(|gap| {
                let a = add(gap.a, gap.shift);
                let b = add(gap.b, gap.shift);
                let diff = mul(sub(q, mul(add(a, b), 0.5)), zoom);
                let width = fixed_cstr(&gap.label).to_bytes().len() as f64 * 3.6;
                (diff.x.abs() < width + 4. + tolerance && diff.y.abs() < 8. + tolerance)
                    || dist(q, closest(q, a, b)) * zoom < 4. + tolerance
            });
            if !blocked {
                pick = q;
                best = distance
            }
        }
    }
    pick
}

fn stair_grips(g: &mut PlanGrips, scale: GripScale, drawing: PlanRef<'_>, row: PlanRef<'_>) {
    let h = stair_profile(drawing, row);
    let angle = row.num(c"rotation");
    let width = row.num(c"width");
    let left = row.is(c"turn", c"left");
    let kind = row.text(c"type").to_bytes();
    let center = middle(h.local);
    let to_world = |point| add(row.xy(), rotate(point, angle));
    g.center = to_world(center);
    g.add_handle(
        scale,
        GRIP_ROTATE,
        to_world(v(center.x, h.local.hi.y + 24.)),
    );
    let handle = if matches!(kind, b"l" | b"u" | b"winder") {
        let half = if h.flights[0] != 0 {
            f64::from(h.flights[0]) * h.tread * 0.5
        } else {
            width * 0.5
        };
        to_world(v(0., -half))
    } else {
        g.center
    };
    g.add_handle(scale, GRIP_MOVE, handle);
    match kind {
        b"landing" => {
            g.add_handle(scale, GRIP_CORNER, to_world(v(width / 2., -h.tread / 2.)));
            return;
        }
        b"spiral" | b"curved" => {
            g.add_handle(scale, GRIP_EDGE + 1, h.bottom[usize::from(left)]);
            return;
        }
        b"u" => {
            if h.flights[0] != 0 {
                g.add_handle(scale, GRIP_EDGE, to_world(v(0., h.local.lo.y)));
            }
        }
        _ if matches!(kind, b"straight" | b"ramp") || h.flights[1] != 0 => {
            g.add_handle(scale, GRIP_EDGE, mul(add(h.top[0], h.top[1]), 0.5));
        }
        _ => {}
    }
    let offset = if h.flights[0] != 0 {
        f64::from(h.flights[0]) * h.tread / 4.
    } else {
        12.
    };
    let sign = if left && !matches!(kind, b"straight" | b"ramp") {
        -1.
    } else {
        1.
    };
    g.add_handle(
        scale,
        GRIP_EDGE + 1,
        to_world(v(sign * width * 0.5, -offset)),
    );
}

fn camera_handles(g: &mut PlanGrips, scale: GripScale, row: PlanRef<'_>) {
    let section = row.field(c"section");
    if !section.is_null() {
        let a = section.point(c"a");
        let b = section.point(c"b");
        g.center = mul(add(a, b), 0.5);
        g.add_handle(scale, GRIP_MOVE, g.center);
        if row.is(c"view", c"section") {
            g.add_handle(scale, 1, a);
            g.add_handle(scale, 2, b);
        }
    } else if row.is(c"view", c"camera") {
        let a = camera_plan_point(row, c"position");
        let b = camera_plan_point(row, c"target");
        let u = unit(sub(b, a));
        g.center = a;
        let mut reach = 30. * camera_symbol_scale(scale.zoom);
        if fabs(reach - dist(a, b)) * scale.zoom < f64::from(2 * scale.radius + 8) {
            reach += 18. / fmax(0.01, scale.zoom);
        }
        g.add_handle(scale, GRIP_ROTATE, add(a, mul(u, reach)));
        g.add_handle(scale, 2, b);
        g.add_handle(scale, GRIP_MOVE, a);
    }
}

fn object_handles(
    g: &mut PlanGrips,
    scale: GripScale,
    library: PlanRef<'_>,
    drawing: PlanRef<'_>,
    row: PlanRef<'_>,
) {
    let angle = row.num(c"rotation");
    let normal = perp(rotate(v(1., 0.), angle));
    let width = row.num(c"width");
    let depth = row.num(c"depth");
    g.center = row.xy();
    let metadata = catalog_definition(library, row).field(c"electrical");
    let connect = connectable(library, row);
    let mounted = metadata.is(c"mount", c"wall");
    let zoom = fmax(0.05, scale.zoom);
    if connect && !drawing.field(c"layerLocks").flag(c"electrical-wiring") {
        let pad = 14. / zoom;
        let pos = if mounted {
            add(connection_anchor(library, row), mul(normal, 5. + pad))
        } else {
            add(g.center, mul(normal, fmax(width, depth) * 0.5 + 4. + pad))
        };
        g.add_handle(scale, GRIP_CONNECT, pos);
    }
    if mounted {
        return;
    }
    let sign = if connect { -1. } else { 1. };
    g.add_handle(
        scale,
        GRIP_ROTATE,
        add(g.center, mul(normal, sign * (depth / 2. + 6. + 18. / zoom))),
    );
    if !metadata.is_null() && fmax(width, depth) < 20. {
        return;
    }
    g.add_handle(scale, GRIP_MOVE, g.center);
    let corners = footprint_points(g.center, angle, width, depth);
    for (i, &corner) in corners.iter().enumerate() {
        g.add_handle(scale, GRIP_CORNER + i as i32, corner);
    }
    for (i, (&a, &b)) in corners
        .iter()
        .zip(corners.iter().cycle().skip(1))
        .enumerate()
    {
        g.add_handle(scale, GRIP_EDGE + i as i32, mul(add(a, b), 0.5));
    }
}

fn item_handles<'a>(
    library: PlanRef<'_>,
    drawing: PlanRef<'_>,
    prefs: PlanRef<'_>,
    level: i32,
    scale: GripScale,
    row: PlanRef<'a>,
) -> GripView<'a> {
    let mut result = GripView::default();
    if row.is_null() || drawing.field(c"foundation").same_node(row) {
        return result;
    }
    let g = &mut result.grips;
    let identity = row.as_ptr().cast_mut();
    let belongs = |group| drawing.field(group).child_index(identity).is_some();
    let kind = row.text(c"kind").to_bytes();
    let reach = 18. / fmax(0.002, scale.zoom);
    result.wire = row.has(c"from") && row.has(c"to");
    if source_angle(drawing, identity).same_node(row) {
        g.center = row.point(c"at");
        g.add_handle(scale, GRIP_MOVE, g.center);
        g.add_handle(scale, 1, sun_tip(drawing.settings(), row));
    } else if row.has(c"position") && row.has(c"target") {
        camera_handles(g, scale, row);
    } else if movable_annotation(drawing, identity).is_some() {
        g.center = row.point(c"at");
        match kind {
            b"north" => {
                let pointer = rotate(
                    v(0., -0.66 * row.number(c"size", 48.)),
                    drawing.settings().num(c"northAngle") * std::f64::consts::PI / 180.,
                );
                g.add_handle(scale, GRIP_ROTATE, add(g.center, pointer));
            }
            b"callout" | b"note" => g.add_handle(scale, GRIP_NOTE_TIP, row.point(c"tip")),
            b"text" => {
                result.leaders = row.field(c"leaders");
                if row.flag(c"rich") && row.has(c"width") {
                    let note = NoteLayout::new(library, drawing, row);
                    g.add_handle(
                        scale,
                        GRIP_NOTE_WIDTH,
                        note.location(note.left + note.width, note.height * 0.5),
                    );
                }
            }
            _ => {}
        }
    } else if matches!(kind, b"circle" | b"ellipse" | b"point") && selected_cad(drawing, level, row)
    {
        g.center = row.field(c"pts").at(0).xy();
        g.add_handle(scale, GRIP_MOVE, g.center);
        if kind == b"circle" {
            g.add_handle(scale, GRIP_EDGE, add(g.center, v(row.num(c"r"), 0.)));
        } else if kind == b"ellipse" {
            let axis = |x, y| add(g.center, rotate(v(x, y), row.num(c"rot")));
            let ry = row.num(c"ry");
            let points = [
                axis(row.num(c"rx"), 0.),
                axis(0., ry),
                axis(0., -ry - reach),
            ];
            for (code, p) in [GRIP_EDGE, GRIP_EDGE + 1, GRIP_ROTATE]
                .into_iter()
                .zip(points)
            {
                g.add_handle(scale, code, p);
            }
        }
    } else if let Some(q) = row
        .has(c"src")
        .then(|| imported_outline(drawing, row))
        .flatten()
    {
        g.center = mul(add(q[0], q[2]), 0.5);
        g.add_handle(scale, GRIP_MOVE, g.center);
        let edge = mul(add(q[0], q[1]), 0.5);
        let offset = if row.flag(c"mirrorY") { 26. } else { -26. };
        let out = rotate(v(0., offset / fmax(0.02, scale.zoom)), row.num(c"rotation"));
        g.add_handle(scale, GRIP_ROTATE, add(edge, out));
        if dist(q[2], q[0]) > 0.001 {
            g.add_handle(scale, GRIP_EDGE, q[2]);
        }
    } else if row.has(c"def") && row.has(c"at") && belongs(c"cadBlocks") {
        g.center = row.point(c"at");
        g.add_handle(scale, GRIP_MOVE, g.center);
        if let Some(q) = block_outline(library, drawing, row) {
            let edge = mul(add(q[0], q[1]), 0.5);
            let out = rotate(
                v(0., copysign(-reach, -row.number(c"sy", 1.))),
                row.num(c"angle"),
            );
            g.add_handle(scale, GRIP_ROTATE, add(edge, out));
        }
    } else if row.field(c"gates").count() != 0 && row.has(c"pts") && belongs(c"fences") {
        result.fence = row;
    } else if drawing.field(c"terrain").same_node(row) {
        if row.has(c"refPoint") && !row.flag(c"cleared") {
            g.add_handle(scale, GRIP_SITE_REFERENCE, row.point(c"refPoint"));
        }
    } else if row.has(c"c")
        && row.has(c"r")
        && drawing
            .field(c"terrain")
            .field(c"modifiers")
            .child_index(identity)
            .is_some()
    {
        g.center = row.point(c"c");
        g.add_handle(scale, GRIP_SITE_RADIUS, add(g.center, v(row.num(c"r"), 0.)));
    } else if result.wire && belongs(c"wires") {
        if !group_locked(library, drawing, c"wires", row) {
            if let Some(shape) = WireShape::read(library, drawing, row) {
                g.center = shape.midpoint();
                g.add_handle(scale, GRIP_MOVE, g.center);
            }
        }
    } else if row.has(c"type") && drawing.field(c"stairs").find_id(row.id()).same_node(row) {
        stair_grips(g, scale, drawing, row);
    } else if row.has(c"catalogId") && row.has(c"x") {
        object_handles(g, scale, library, drawing, row);
    } else if row.has(c"wallId") && row.has(c"width") && row.has(c"offset") && !row.has(c"at") {
        let wall = drawing.field(c"walls").find_id(row.text(c"wallId"));
        if !wall.is_null() {
            g.center = wall.along(row.num(c"offset"));
            g.add_handle(scale, GRIP_MOVE, g.center);
            if let Some(pos) = DoorSwing::grip(OpeningRules::new(library, drawing), row, wall) {
                g.add_handle(scale, GRIP_SWING, pos);
            }
            if !row.has(c"mulled") {
                let half = mul(unit(wall.direction()), 0.5 * row.num(c"width"));
                g.add_handle(scale, GRIP_JAMB_A, sub(g.center, half));
                g.add_handle(scale, GRIP_JAMB_B, add(g.center, half));
            }
        }
    } else if row.has(c"a") && row.has(c"b") && !row.has(c"offset") {
        g.center = mul(add(row.point(c"a"), row.point(c"b")), 0.5);
        if row.has(c"thickness") && drawing.field(c"walls").find_id(row.id()).same_node(row) {
            g.add_handle(
                scale,
                GRIP_ROTATE,
                rotate_grip(drawing, prefs, row, g.center, scale.zoom),
            );
        }
        g.add_handle(scale, GRIP_MOVE, g.center);
    }
    result
}

fn multiple_handles(
    drawing: PlanRef<'_>,
    row: PlanRef<'_>,
    scale: GripScale,
    bounds: Bounds,
    can_rotate: bool,
    count: i32,
    is_selected: impl Fn(*mut Json) -> bool,
) -> GripView<'static> {
    let mut result = GripView::default();
    let g = &mut result.grips;
    g.box_ = bounds;
    if !bounds.valid {
        return result;
    }
    g.center = middle(bounds);
    result.wire = row.has(c"from") && row.has(c"to");
    if can_rotate {
        let position = v(g.center.x, bounds.lo.y - 18. / fmax(0.002, scale.zoom));
        g.add_handle(scale, GRIP_ROTATE, position);
    }
    g.add_handle(scale, GRIP_MOVE, g.center);
    let walls = drawing.field(c"walls");
    if let Some(chain) = WallChain::read(walls, row) {
        if chain.parts.len() == count as usize
            && chain
                .parts
                .iter()
                .all(|part| is_selected(walls.at(part.row).as_ptr().cast_mut()))
        {
            if let (Some(&a), Some(&b)) = (chain.points.first(), chain.points.last()) {
                g.add_handle(scale, GRIP_CURVE_A, a);
                g.add_handle(scale, GRIP_CURVE_B, b);
            }
        }
    }
    result
}

/// # Safety
/// Read the current editor selection without changing it, dispatching
/// messages or invalidating any of its owners until the callback returns.
pub(crate) unsafe fn with_selected<R>(read: impl FnOnce(PlanRef<'_>) -> R) -> R {
    if !editor_available() || app().sel.get().is_null() {
        return read(PlanRef::empty());
    }
    let row = unsafe {
        live_selection(
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(app().room_refs.get()),
            PlanRef::from_raw(app().preview_member.get()),
            app().sel.get(),
        )
    };
    read(row)
}

/// # Safety
/// The drawing, catalog, preferences and any temporary selections stay
/// live on this thread for the full input or paint operation. The consumer
/// may query and paint handles but must not edit or pump messages.
pub(crate) unsafe fn with_grips<R>(read: impl FnOnce(GripView<'_>, PlanRef<'_>) -> R) -> R {
    if !editor_available() {
        return read(GripView::default(), PlanRef::empty());
    }
    let prefs = unsafe { PlanRef::from_raw(app().prefs.get()) };
    let n = selection_count();
    if n == 0
        || app().printing.get()
        || app().tool.get() != SELECT_TOOL
        || app().edit_mode.get() != 0
    {
        return read(GripView::default(), prefs);
    }
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let scale = GripScale {
        zoom: tool_zoom(),
        radius: grip_radius(prefs),
    };
    let library = unsafe { PlanRef::from_raw(scene_library().data) };
    unsafe {
        with_selected(|row| {
            let handles = if row.is_null() {
                GripView::default()
            } else if n == 1 {
                if let Some(steps) = current_steps() {
                    let mut handles = GripView::default();
                    handles.grips.center = steps.grip();
                    handles.grips.add_handle(scale, GRIP_MOVE, steps.grip());
                    handles
                } else {
                    item_handles(library, drawing, prefs, app().level.get(), scale, row)
                }
            } else {
                let mut complete = true;
                let mut can_rotate = false;
                let wires = drawing.field(c"wires");
                let bounds = measure_selection(|item, _| {
                    complete &= !item.is_null();
                    can_rotate |= !item.has(c"wallId")
                        && wires.child_index(item.as_ptr().cast_mut()).is_none();
                });
                if complete {
                    multiple_handles(drawing, row, scale, bounds, can_rotate, n, |id| {
                        selected(id)
                    })
                } else {
                    GripView::default()
                }
            };
            read(handles, prefs)
        })
    }
}

/// # Safety
/// Query the active editor on its owning thread. The returned fence and
/// leader addresses expire when the underlying selection is edited.
#[no_mangle]
pub unsafe extern "C" fn plan_grips() -> PlanGrips {
    unsafe {
        with_grips(|view, _| PlanGrips {
            leaders: view.leaders.as_ptr().cast_mut(),
            fence: view.fence.as_ptr().cast_mut(),
            ..view.grips
        })
    }
}

impl PlanGrips {
    /// Read no more than the inline storage even for a malformed ABI count.
    pub(crate) fn handles(&self) -> impl Iterator<Item = (i32, V)> + '_ {
        self.code
            .iter()
            .copied()
            .zip(self.at.iter().copied())
            .take(usize::try_from(self.n).unwrap_or(0))
    }

    pub(crate) fn cursor(&self, code: i32, dimension: PlanRef<'_>) -> SystemCursor {
        if (DIM_GRIP..=DIM_ADD_GRIP).contains(&code) {
            if code < DIM_LABEL_GRIP || code == DIM_ADD_GRIP {
                return SystemCursor::Cross;
            }
            if code < DIM_ROTATE_GRIP {
                return SystemCursor::Move;
            }
            if code < DIM_GAP_GRIP {
                return SystemCursor::Hand;
            }
            let axis = dimension_axis(dimension);
            return resize_cursor(if code < DIM_EXTEND_LOW {
                perp(axis)
            } else {
                axis
            });
        }
        match code {
            1 | 2 | GRIP_NOTE_TIP | GRIP_CONNECT | GRIP_CURVE_A | GRIP_CURVE_B => {
                SystemCursor::Cross
            }
            GRIP_NOTE_WIDTH => SystemCursor::Horizontal,
            GRIP_MOVE | GRIP_SITE_REFERENCE | GRIP_SITE_GATE => SystemCursor::Move,
            GRIP_SWING | GRIP_ROTATE => SystemCursor::Hand,
            _ if code >= LEADER_GRIP => SystemCursor::Cross,
            _ => self
                .handles()
                .find(|&(id, _)| id == code)
                .map_or(SystemCursor::Arrow, |(_, point)| {
                    resize_cursor(sub(point, self.center))
                }),
        }
    }
}

fn resize_cursor(direction: V) -> SystemCursor {
    let sector =
        floor(atan2(direction.y, direction.x) * 4. / std::f64::consts::PI + 0.5 + 4.) as i32 & 3;
    match sector {
        0 => SystemCursor::Horizontal,
        1 => SystemCursor::NorthWest,
        2 => SystemCursor::Vertical,
        _ => SystemCursor::NorthEast,
    }
}

/// A native grip record also borrows the selected object's fence and note
/// leaders. Keep those views local to the input dispatch, never a drag.
#[derive(Default)]
pub(crate) struct GripView<'a> {
    pub(crate) grips: PlanGrips,
    leaders: PlanRef<'a>,
    fence: PlanRef<'a>,
    pub(crate) wire: bool,
}

impl<'a> GripView<'a> {
    /// # Safety
    /// A native caller lends its initialized handle record and any
    /// auxiliary trees during a single synchronous hit test.
    unsafe fn read(grips: &'a PlanGrips) -> Self {
        Self {
            grips: *grips,
            leaders: unsafe { PlanRef::from_raw(grips.leaders) },
            fence: unsafe { PlanRef::from_raw(grips.fence) },
            wire: false,
        }
    }

    pub(crate) fn leader_points(&self) -> impl Iterator<Item = V> + '_ {
        self.leaders
            .children()
            .flat_map(|leader| leader.field(c"pts").children())
            .map(PlanRef::xy)
    }

    pub(crate) fn handles(&self) -> impl Iterator<Item = (i32, V)> + '_ {
        let gates = 0..self.fence.field(c"gates").count();
        self.grips
            .handles()
            .chain(gates.map(|i| (GRIP_SITE_GATE, gate_point(self.fence, i))))
    }

    fn hit(&self, q: V, prefs: PlanRef<'_>, zoom: f64) -> i32 {
        let mut best = f64::from(grip_radius(prefs)) + 3.5;
        for (index, point) in self.leader_points().enumerate() {
            if dist(q, point) * zoom <= best {
                return i32::try_from(index)
                    .ok()
                    .and_then(|n| LEADER_GRIP.checked_add(n))
                    .unwrap_or(0);
            }
        }
        if !self.fence.is_null() && nearest_gate(self.fence, q, gate_radius(prefs, zoom)).is_some()
        {
            return GRIP_SITE_GATE;
        }
        let mut hit = 0;
        for (code, point) in self.grips.handles() {
            let difference = sub(point, q);
            let distance = difference.x.abs().max(difference.y.abs()) * zoom;
            if distance <= best {
                best = distance;
                hit = code;
            }
        }
        hit
    }
}

/// # Safety
/// Consume fresh handles and their borrowed views during this mouse event
/// on the owning editor thread, before capture or any selection change.
pub(crate) unsafe fn handle_at(q: V) -> i32 {
    let code = unsafe { with_grips(|view, prefs| view.hit(q, prefs, tool_zoom())) };
    if code == 0 && selection_count() == 1 {
        unsafe { selected_dimension_handle(q) }
    } else {
        code
    }
}

/// # Safety
/// Call on the owning editor thread with the active selection, plan,
/// catalog and preferences live for this synchronous input event.
pub unsafe fn selection_cursor(q: V) -> Option<SystemCursor> {
    if !on_editor_thread() {
        return None;
    }
    let (grips, hit) = unsafe {
        with_grips(|view, prefs| {
            let hit = if app().drag.get() != 0 {
                app().handle.get()
            } else {
                view.hit(q, prefs, tool_zoom())
            };
            (view.grips, hit)
        })
    };
    let code = if hit == 0 && app().drag.get() == 0 && selection_count() == 1 {
        unsafe { selected_dimension_handle(q) }
    } else {
        hit
    };
    if !(1..GRIP_END).contains(&code)
        && code < LEADER_GRIP
        && !(DIM_GRIP..=DIM_ADD_GRIP).contains(&code)
    {
        return None;
    }
    let dimension = if (DIM_GAP_GRIP..DIM_ADD_GRIP).contains(&code) {
        unsafe { PlanRef::from_raw(plan()) }
            .field(c"dimensions")
            .resolve_child(app().sel.get())
    } else {
        PlanRef::empty()
    };
    Some(grips.cursor(code, dimension))
}

/// # Safety
/// Lend the initialized record, its optional fence and leader trees and
/// the editor's current preferences for this synchronous hit test.
#[no_mangle]
pub unsafe extern "C" fn grip_hit(g: *mut PlanGrips, q: V) -> i32 {
    if !editor_available() {
        return 0;
    }
    let Some(grips) = (unsafe { g.as_ref() }) else {
        return 0;
    };
    let (view, prefs) = unsafe { (GripView::read(grips), PlanRef::from_raw(app().prefs.get())) };
    view.hit(q, prefs, tool_zoom())
}

/// # Safety
/// Lend a readable grip record and, for dimension handles, the current
/// selection on the editor thread. Return a resource number, never text.
#[no_mangle]
pub unsafe extern "C" fn grip_cursor(g: *mut PlanGrips, code: i32) -> *mut u16 {
    if !editor_available() {
        return SystemCursor::Arrow.resource();
    }
    let Some(grips) = (unsafe { g.as_ref() }) else {
        return SystemCursor::Arrow.resource();
    };
    let dimension = if (DIM_GAP_GRIP..DIM_ADD_GRIP).contains(&code) {
        unsafe { PlanRef::from_raw(plan()) }
            .field(c"dimensions")
            .resolve_child(app().sel.get())
    } else {
        PlanRef::empty()
    };
    grips.cursor(code, dimension).resource()
}

#[test]
fn grip_hit_checks_inline_capacity_and_keeps_leader_priority() {
    let mut grips = PlanGrips {
        n: i32::MAX,
        ..Default::default()
    };
    grips.code[0] = GRIP_MOVE;
    grips.code[11] = GRIP_ROTATE;
    assert_eq!(grips.handles().count(), 12);
    let leaders =
        json::Owned::from_bytes(br#"[{"pts":[{"x":-90,"y":-90}]},{"pts":[{"x":0,"y":0}]}]"#)
            .unwrap();
    let mut view = GripView {
        grips,
        wire: false,
        leaders: leaders.view(),
        fence: PlanRef::empty(),
    };
    assert_eq!(view.hit(v(0., 0.), PlanRef::empty(), 1.), LEADER_GRIP + 1);
    view.leaders = PlanRef::empty();
    assert_eq!(view.hit(v(0., 0.), PlanRef::empty(), 1.), GRIP_ROTATE);
    grips.n = -1;
    assert_eq!(grips.handles().count(), 0);
    assert_eq!(
        grips.cursor(GRIP_CORNER, PlanRef::empty()),
        SystemCursor::Arrow
    );
}

#[test]
fn resize_cursor_matches_direction_and_is_symmetric() {
    for (v0, cursor) in [
        (v(1., 0.), SystemCursor::Horizontal),
        (v(1., 1.), SystemCursor::NorthWest),
        (v(0., 1.), SystemCursor::Vertical),
        (v(-1., 1.), SystemCursor::NorthEast),
    ] {
        assert_eq!(resize_cursor(v0), cursor);
        assert_eq!(resize_cursor(mul(v0, -1.)), cursor);
    }
}

#[derive(Clone, Copy)]
pub(crate) struct RotationSnap {
    step: Option<f64>,
}

impl RotationSnap {
    pub(crate) fn new(prefs: PlanRef<'_>, ctrl: bool, shift: bool) -> Self {
        let step = if ctrl || (!shift && !prefs.option(c"angleSnaps", true)) {
            None
        } else {
            let degrees = if shift {
                45.
            } else {
                clamp(prefs.number(c"angleStep", 15.), 0.01, 180.)
            };
            Some(degrees * std::f64::consts::PI / 180.)
        };
        Self { step }
    }

    pub(crate) fn angle(self, angle: f64) -> f64 {
        let result = self
            .step
            .map_or(angle, |step| floor(angle / step + 0.5) * step);
        remainder(result, std::f64::consts::TAU)
    }

    pub(crate) fn delta(self, center: V, start: V, dest: V) -> f64 {
        let a = sub(start, center);
        let b = sub(dest, center);
        if length(a) < 1e-8 || length(b) < 1e-8 {
            return 0.;
        }
        self.angle(atan2(cross(a, b), dot(a, b)))
    }
}

/// # Safety
/// Any active editor preferences must be readable on this thread.
#[no_mangle]
pub unsafe extern "C" fn snap_rotation(angle: f64, ctrl: bool, shift: bool) -> f64 {
    if !editor_available() {
        return 0.;
    }
    let prefs = unsafe { PlanRef::from_raw(app().prefs.get()) };
    RotationSnap::new(prefs, ctrl, shift).angle(angle)
}

/// # Safety
/// Any active editor preferences must be readable on this thread.
#[no_mangle]
pub unsafe extern "C" fn grip_angle(center: V, start: V, dest: V, ctrl: bool, shift: bool) -> f64 {
    if !editor_available() {
        return 0.;
    }
    let prefs = unsafe { PlanRef::from_raw(app().prefs.get()) };
    RotationSnap::new(prefs, ctrl, shift).delta(center, start, dest)
}

fn resized_jamb(
    p: PlanRef<'_>,
    o: PlanRef<'_>,
    w: PlanRef<'_>,
    grip: i32,
    dest: V,
) -> Option<(f64, f64)> {
    if o.has(c"mulled") || !dest.x.is_finite() || !dest.y.is_finite() {
        return None;
    }
    let pos = o.num(c"offset");
    let width = o.num(c"width");
    let (first, last) = wall_stretch_at(p, w, pos);
    let margin = fmin(w.num(c"thickness") / 2. + 1., (last - first) / 4.);
    let mut lo = first + margin;
    let mut hi = last - margin;
    let h = w.num(c"height");
    let rise = w.number(c"heightB", h) - h;
    if rise.abs() > 1e-6 {
        let limit = (o.num(c"sill") + o.num(c"height") - h) * length(w.direction()) / rise;
        if rise > 0. {
            lo = fmax(lo, limit)
        } else {
            hi = fmin(hi, limit)
        }
    }
    for other in p.field(c"openings").children() {
        if !other.is(c"wallId", w.id()) || other.id() == o.id() {
            continue;
        }
        let x = other.num(c"offset");
        let r = other.num(c"width") * 0.5 + 2.;
        if x < pos {
            lo = fmax(lo, x + r)
        } else {
            hi = fmin(hi, x - r)
        }
    }
    let fixed = pos + if grip == GRIP_JAMB_A { 0.5 } else { -0.5 } * width;
    if hi <= lo || fixed < lo - 1e-5 || fixed > hi + 1e-5 {
        return None;
    }
    let x = dot(sub(dest, w.point(c"a")), unit(w.direction()));
    let end = first + floor(x - first + 0.5);
    let end = if x >= fixed {
        clamp(end, fmin(fixed + 12., hi), hi)
    } else {
        clamp(end, lo, fmax(lo, fixed - 12.))
    };
    let width = (end - fixed).abs();
    (width >= 1.).then_some(((end + fixed) * 0.5, width))
}

/// Compute the complete edit while the drawing is read-only. Only after
/// that borrow ends do we apply it to the original row or a preview copy.
pub(crate) enum ShapeChange {
    Number(&'static CStr, f64),
    RotateStair {
        at: V,
        angle: f64,
    },
    StairWidth {
        width: f64,
        at: V,
    },
    Resize {
        width: f64,
        second: &'static CStr,
        size: f64,
        at: V,
    },
    Jamb {
        offset: f64,
        width: f64,
    },
    Swing(DoorSwing, V),
    Gate {
        start: V,
        end: V,
        radius: f64,
    },
    Reference(V),
    Import {
        outline: [V; 4],
        drag: ShapeDrag,
    },
}

impl ShapeChange {
    pub(crate) fn apply(self, mut row: PlanEdit<'_>) -> bool {
        match self {
            Self::Number(key, x) => row.set_number(key, x),
            Self::RotateStair { at, angle } => {
                row.set_xy(at);
                row.set_number(c"rotation", angle);
            }
            Self::StairWidth { width, at } => {
                row.set_number(c"width", width);
                row.set_xy(at);
            }
            Self::Resize {
                width,
                second,
                size,
                at,
            } => {
                row.set_number(c"width", width);
                row.set_number(second, size);
                row.set_xy(at);
            }
            Self::Jamb { offset, width } => {
                row.set_number(c"offset", offset);
                row.set_number(c"width", width);
            }
            Self::Swing(swing, pos) => return swing.drag(row, pos),
            Self::Gate { start, end, radius } => {
                return relocate_gate(row, start, end, radius).is_some()
            }
            Self::Reference(at) => row.set_point(c"refPoint", at),
            Self::Import { outline, drag } => {
                return resize_placed(
                    &mut row,
                    outline,
                    drag.handle,
                    drag.start,
                    drag.dest,
                    drag.shift,
                )
            }
        }
        true
    }
}

#[derive(Clone, Copy)]
pub(crate) struct ShapeDrag {
    pub(crate) handle: i32,
    pub(crate) start: V,
    pub(crate) dest: V,
    pub(crate) ctrl: bool,
    pub(crate) shift: bool,
    pub(crate) zoom: f64,
}

impl ShapeDrag {
    fn stair(
        self,
        drawing: PlanRef<'_>,
        prefs: PlanRef<'_>,
        row: PlanRef<'_>,
    ) -> Option<ShapeChange> {
        let h = stair_profile(drawing, row);
        let angle = row.num(c"rotation");
        let w = row.num(c"width");
        let origin = row.xy();
        let local = rotate(sub(self.dest, origin), -angle);
        let kind = row.text(c"type").to_bytes();
        if self.handle == GRIP_ROTATE {
            let center = add(origin, rotate(middle(h.local), angle));
            let delta = RotationSnap::new(prefs, self.ctrl || self.shift, false)
                .delta(center, self.start, self.dest);
            if fabs(delta) < 1e-8 {
                return None;
            }
            return Some(ShapeChange::RotateStair {
                at: add(center, rotate(sub(origin, center), delta)),
                angle: remainder(angle + delta, std::f64::consts::TAU),
            });
        }
        if self.handle == GRIP_CORNER && kind == b"landing" {
            let fixed = v(-w * 0.5, h.tread * 0.5);
            let width = clamp(round(local.x - fixed.x), 12., 240.);
            let size = clamp(round(fixed.y - local.y), 12., 1200.);
            let at = add(
                origin,
                rotate(add(fixed, v(width * 0.5, -size * 0.5)), angle),
            );
            return Some(ShapeChange::Resize {
                width,
                second: c"length",
                size,
                at,
            });
        }
        if self.handle == GRIP_EDGE + 1 {
            if matches!(kind, b"spiral" | b"curved") {
                let inner = row.number(c"innerRadius", if kind == b"spiral" { 2.25 } else { 48. });
                return Some(ShapeChange::Number(
                    c"width",
                    clamp(round(length(local) - inner), 12., 240.),
                ));
            }
            let sign = if row.is(c"turn", c"left") && !matches!(kind, b"straight" | b"ramp") {
                -1.
            } else {
                1.
            };
            let width = clamp(round(sign * local.x + w / 2.), 18., 240.);
            let at = add(origin, rotate(v(sign * (width - w) / 2., 0.), angle));
            return Some(ShapeChange::StairWidth { width, at });
        }
        if self.handle != GRIP_EDGE {
            return None;
        }
        let run = fmax(12., round(-local.y));
        let (key, value) = match kind {
            b"ramp" => (c"length", fmin(run, 1200.)),
            b"straight" => fitted_stair(drawing, row, run, false),
            _ => {
                let u = kind == b"u";
                let count = h.flights[usize::from(!u)];
                if count < 1 {
                    return None;
                }
                let tread = if u {
                    -local.y - w
                } else {
                    fabs(local.x) - w / 2.
                } / f64::from(count);
                (c"tread", round(clamp(tread, 6., 20.) * 16.) / 16.)
            }
        };
        Some(ShapeChange::Number(key, value))
    }

    fn object(
        self,
        library: PlanRef<'_>,
        drawing: PlanRef<'_>,
        row: PlanRef<'_>,
        snap: RotationSnap,
    ) -> Option<ShapeChange> {
        if !row.has(c"catalogId") || !row.has(c"x") {
            return None;
        }
        if self.handle == GRIP_ROTATE {
            let dir = sub(self.dest, row.xy());
            if length(dir) < 1e-8 {
                return None;
            }
            let offset = if connectable(library, row) {
                std::f64::consts::FRAC_PI_2
            } else {
                -std::f64::consts::FRAC_PI_2
            };
            return Some(ShapeChange::Number(
                c"rotation",
                snap.angle(atan2(dir.y, dir.x) + offset),
            ));
        }
        // The four corners precede the four edge midpoints in the native record.
        const SIGNS: [(f64, f64); 8] = [
            (-1., -1.),
            (1., -1.),
            (1., 1.),
            (-1., 1.),
            (0., -1.),
            (1., 0.),
            (0., 1.),
            (-1., 0.),
        ];
        let index = usize::try_from(self.handle.checked_sub(GRIP_CORNER)?).ok()?;
        let &(sx, sy) = SIGNS.get(index)?;
        let axis = rotate(v(1., 0.), row.num(c"rotation"));
        let normal = perp(axis);
        let mut width = row.num(c"width");
        let mut depth = row.num(c"depth");
        let half = |w, d| add(mul(axis, sx * w * 0.5), mul(normal, sy * d * 0.5));
        let fixed = sub(row.xy(), half(width, depth));
        let delta = sub(self.dest, fixed);
        let options = drawing.settings().field(c"cabinets");
        let (step, min_width) = if self.handle >= GRIP_EDGE
            && !cabinet_spec(library, row).is_null()
            && options.flag(c"useResizeIncrement")
        {
            let step = clamp(options.number(c"resizeIncrement", 3.), 0.0625, 120.);
            let min_width = fmax(step, clamp(options.number(c"minWidth", 9.), 0.0625, 120.));
            (step, min_width)
        } else {
            (1., 1.)
        };
        if sx != 0. {
            width = clamp(
                floor(sx * dot(delta, axis) / step + 0.5) * step,
                min_width,
                100000.,
            );
        }
        if sy != 0. {
            depth = clamp(
                floor(sy * dot(delta, normal) / step + 0.5) * step,
                step,
                100000.,
            );
        }
        Some(ShapeChange::Resize {
            width,
            second: c"depth",
            size: depth,
            at: add(fixed, half(width, depth)),
        })
    }

    pub(crate) fn prepare(
        self,
        library: PlanRef<'_>,
        drawing: PlanRef<'_>,
        prefs: PlanRef<'_>,
        row: PlanRef<'_>,
    ) -> Option<ShapeChange> {
        if row.is_null() || !(self.dest.x + self.dest.y).is_finite() {
            return None;
        }
        if row.has(c"src") {
            if let Some(outline) = imported_outline(drawing, row) {
                return Some(ShapeChange::Import {
                    outline,
                    drag: self,
                });
            }
        }
        let snap = RotationSnap::new(prefs, self.ctrl, self.shift);
        match self.handle {
            GRIP_ROTATE if row.has(c"def") && row.has(c"at") => {
                let delta = snap.delta(row.point(c"at"), self.start, self.dest);
                return Some(ShapeChange::Number(
                    c"angle",
                    remainder(row.num(c"angle") + delta, std::f64::consts::TAU),
                ));
            }
            GRIP_SITE_REFERENCE if row.has(c"refPoint") => {
                return Some(ShapeChange::Reference(self.dest))
            }
            GRIP_SITE_GATE => {
                return Some(ShapeChange::Gate {
                    start: self.start,
                    end: self.dest,
                    radius: gate_radius(prefs, self.zoom),
                })
            }
            GRIP_SITE_RADIUS if row.has(c"c") && row.has(c"r") => {
                return Some(ShapeChange::Number(
                    c"r",
                    clamp(round(dist(self.dest, row.point(c"c"))), 6., 1e6),
                ));
            }
            _ => {}
        }
        if row.has(c"type") && !drawing.field(c"stairs").find_id(row.id()).is_null() {
            return self.stair(drawing, prefs, row);
        }
        if matches!(self.handle, GRIP_SWING | GRIP_JAMB_A | GRIP_JAMB_B) {
            let wall = drawing.field(c"walls").find_id(row.text(c"wallId"));
            if wall.is_null() {
                return None;
            }
            if self.handle == GRIP_SWING {
                let swing = DoorSwing::read(OpeningRules::new(library, drawing), row, wall)?;
                return Some(ShapeChange::Swing(swing, self.dest));
            }
            let (offset, width) = resized_jamb(drawing, row, wall, self.handle, self.dest)?;
            return Some(ShapeChange::Jamb { offset, width });
        }
        self.object(library, drawing, row, snap)
    }

    pub(crate) fn active(dest: V) -> Self {
        Self {
            handle: app().handle.get(),
            start: app().start.get(),
            dest,
            ctrl: app().drag_ctrl.get(),
            shift: app().drag_shift.get(),
            zoom: tool_zoom(),
        }
    }
}

/// # Safety
/// Use only on the editor thread with an editable selection, live catalog
/// and preferences. No callbacks run while resolving or applying this edit.
pub(crate) unsafe fn drag_selected_shape(dest: V) -> bool {
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let library = unsafe { PlanRef::from_raw(scene_library().data) };
    let prefs = unsafe { PlanRef::from_raw(app().prefs.get()) };
    let Some((_, _, row)) = stored_entity(drawing, app().sel.get()) else {
        return false;
    };
    let Some(change) = ShapeDrag::active(dest).prepare(library, drawing, prefs, row) else {
        return false;
    };
    // SAFETY: the selected row still belongs to this drawing. The change
    // holds no references to it and the read phase is over.
    change.apply(unsafe { PlanEdit::from_raw(row.as_ptr().cast_mut()) })
}

/// # Safety
/// Supply a live editable item or detached preview. Its drawing, catalog
/// and preferences must be readable until the edit is prepared.
#[no_mangle]
pub unsafe extern "C" fn drag_shape(
    o: *mut Json,
    grip: i32,
    dest: V,
    ctrl: bool,
    shift: bool,
) -> bool {
    if o.is_null() || !editor_available() {
        return false;
    }
    let drag = ShapeDrag {
        handle: grip,
        start: app().start.get(),
        dest,
        ctrl,
        shift,
        zoom: tool_zoom(),
    };
    let change = unsafe {
        drag.prepare(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(app().prefs.get()),
            PlanRef::from_raw(o),
        )
    };
    change.is_some_and(|change| change.apply(unsafe { PlanEdit::from_raw(o) }))
}

#[test]
fn shape_drag_is_detached_from_both_input_trees() {
    let change = {
        let prefs = json::Owned::from_bytes(br#"{"angleStep":45}"#).unwrap();
        let drawing = json::Owned::from_bytes(
            br#"{"objects":[{"x":100,"y":100,"catalogId":"a","width":40,"depth":30}]}"#,
        )
        .unwrap();
        let row = drawing.view().field(c"objects").at(0);
        let drag = ShapeDrag {
            handle: GRIP_CORNER + 2,
            start: v(120., 115.),
            dest: v(130., 135.),
            ctrl: false,
            shift: false,
            zoom: 2.,
        };
        let change = drag
            .prepare(PlanRef::empty(), drawing.view(), prefs.view(), row)
            .unwrap();
        assert_eq!(row.num(c"width"), 40.);
        change
    };
    let mut draft = json::Owned::empty_object();
    assert!(change.apply(draft.edit()));
    let row = draft.view();
    assert_eq!((row.num(c"width"), row.num(c"depth")), (50., 50.));
    assert_eq!((row.xy().x, row.xy().y), (105., 110.));
}

#[cfg(test)]
mod vertex_tests {
    use super::*;
    #[test]
    fn invalid_handles_and_nonfinite_input_are_rejected_before_editing() {
        for handle in [i32::MIN, -1, 0, 99, 108, i32::MAX] {
            assert!(VertexEdit::decode(handle, v(1.0, 2.0), 4).is_none());
        }
        assert!(VertexEdit::decode(100, v(1.0, f64::NAN), 3).is_none());
        assert!(VertexEdit::decode(101, v(f64::INFINITY, 2.0), 3).is_none());
    }

    #[test]
    fn closed_outline_preserves_winding_and_remaps_split_edge_labels() {
        let mut shape = json::Owned::from_bytes(br#"{"pts":[{"x":0,"y":0},{"x":0,"y":50},{"x":50,"y":50},{"x":50,"y":0}],"waterfall":[0,2]}"#).unwrap();
        let info = PathSpec::describe(shape.view(), c"countertops", false);
        let points = shape.view().field(c"pts");
        let edit = VertexEdit::decode(101, v(0.0, 25.0), 4).unwrap();
        let draft = edit.draft(info, points, false).unwrap();
        assert_eq!(points.count(), 4);
        edit.apply(shape.edit(), info, draft);
        let list = shape.view().field(c"pts");
        assert_eq!(list.at(1).num(c"y"), 25.0);
        assert!(outline_area(&list.children().map(PlanRef::xy).collect::<Vec<_>>()) < 0.0);
        assert_eq!(
            shape
                .view()
                .field(c"waterfall")
                .children()
                .map(PlanRef::scalar_number)
                .collect::<Vec<_>>(),
            [0.0, 3.0, 1.0]
        );
        let before = shape.view().stamp(0);
        assert!(VertexEdit::decode(100, v(50., 50.), 5)
            .unwrap()
            .draft(info, list, false)
            .is_none());
        assert_eq!(shape.view().stamp(0), before);
    }

    #[test]
    fn open_paths_ignore_the_closing_edge_and_nearby_repeated_points() {
        let path =
            json::Owned::from_bytes(br#"{"points":[{"x":0},{"x":50},{"x":100,"y":50}],"speed":1}"#)
                .unwrap();
        let info = PathSpec::describe(path.view(), c"walks", false);
        let points = path.view().field(info.key());
        assert!(info.open && info.available);
        assert_eq!(info.grip(points, v(25., 0.), 1., 4, false), 101);
        assert_eq!(info.grip(points, v(50., 25.), 1., 4, false), 0);
        assert!(VertexEdit::decode(105, v(20., 20.), 3)
            .unwrap()
            .draft(info, points, false)
            .is_none());
        assert!(VertexEdit::decode(101, v(0.1, 0.), 3)
            .unwrap()
            .draft(info, points, false)
            .is_none());
    }

    #[test]
    fn cad_breaks_preserve_metadata_and_reject_degenerate_arcs() {
        let mut line = json::Owned::from_bytes(
            br#"{"kind":"line","rect":true,"pts":[{"x":10,"i":1},{"x":50,"i":2}]}"#,
        )
        .unwrap();
        assert!(!split_path_at(line.edit(), v(10., 0.)));
        assert!(split_path_at(line.edit(), v(25., 15.)));
        assert!(line.view().is(c"kind", c"polyline"));
        assert!(line.view().field(c"rect").is_null());
        let points = line.view().field(c"pts");
        assert_eq!(points.at(2).num(c"i"), 2.0);
        assert_eq!(points.at(1).num(c"x"), 25.0);
        let info = PathSpec::describe(line.view(), c"cadShapes", false);
        for handle in [101, 102] {
            let edit = VertexEdit::decode(handle, v(30., 0.), 3).unwrap();
            assert!(edit.draft(info, points, true).is_none());
        }
    }
}

#[cfg(test)]
mod alignment_tests {
    use super::*;
    #[test]
    fn distribution_moves_only_the_middle_item_and_honors_failure() {
        let mut positions = [20., 0., 3.].map(|coordinate| Position {
            o: null_mut(),
            coordinate,
        });
        let mut shifts = Vec::new();
        assert!(align_positions(
            &mut positions,
            Bounds::default(),
            6,
            |_, d| {
                shifts.push((d.x, d.y));
                true
            }
        ));
        assert_eq!(shifts, [(7., 0.)]);
        assert!(!align_positions(
            &mut positions,
            Bounds::default(),
            7,
            |_, _| false
        ));
    }
}

#[cfg(test)]
mod selection_action_tests {
    use super::*;

    fn action(cmd: i32) -> SelectionAction<'static> {
        SelectionAction {
            definition: PlanRef::empty(),
            cmd,
            band: 0,
            enabled: true,
            checked: false,
        }
    }

    #[test]
    fn paint_default_differs_from_a_cleared_material() {
        let mut prefs = json::Owned::empty_object();
        let mut a = action(MAT_DUPLICATE);
        assert!(paint_action(&mut a, prefs.view(), PAINT_TOOL, 0));
        assert!(a.enabled);
        prefs.edit().set_null(c"material");
        assert!(paint_action(&mut a, prefs.view(), PAINT_TOOL, 0));
        assert!(!a.enabled);
        a.cmd = MAT_RESTORE;
        assert!(paint_action(&mut a, prefs.view(), PAINT_TOOL, 0));
        assert!(a.checked);
        assert!(!paint_action(&mut a, prefs.view(), PAINT_TOOL, PAINT_EDIT));
        a.cmd = MAT_WHOLE;
        assert!(paint_action(&mut a, prefs.view(), PAINT_TOOL, PAINT_EDIT));
        assert!(a.checked);
        assert!(!paint_action(&mut a, prefs.view(), PAINT_TOOL, PAINT_PICK));
    }

    #[test]
    fn selection_requires_all_types_and_tracks_closed_and_open_shapes() {
        let selection=json::Owned::from_bytes(br#"[{"kind":"polyline","pts":[1,2,3],"closed":true},{"kind":"spline","pts":[4,5,6]},{"kind":"cloud"}]"#).unwrap();
        let rows = selection.view();
        let one = Subject::new(c"cadShapes", rows.at(0), false);
        let two = Subject::new(c"cadShapes", rows.at(1), false);
        let cloud = Subject::new(c"annotations", rows.at(2), false);
        assert_eq!(cloud.kind, c"revision-cloud");
        assert!(cloud.reflect);
        let def = json::Owned::from_bytes(br#"{"types":["cad"]}"#).unwrap();
        assert!(!matching_types(def.view(), &[]));
        assert!(matching_types(def.view(), &[one, two]));
        assert!(!matching_types(def.view(), &[one, two, cloud]));
        let mut a = action(CAD_CLOSE);
        assert!(cad_action(&mut a, &[one]));
        assert!(a.checked);
        assert!(cad_action(&mut a, &[one, two]));
        assert!(!a.checked);
        a.cmd = CAD_JOIN_CHAINS;
        assert!(!cad_action(&mut a, &[one, two]));
    }

    #[test]
    fn invalid_room_indexes_never_escape_the_face_graph() {
        let wall = json::Owned::from_bytes(br#"{"a":{"x":0,"y":0},"b":{"x":20,"y":0}}"#).unwrap();
        let mut ring = [v(0., 0.), v(10., 0.), v(10., 10.)];
        let mut sides = [0, 0, 0];
        let mut room = Room {
            p: ring.as_mut_ptr(),
            n: 3,
            label: v(5., 3.),
            area: 50.,
            tag: null_mut(),
            edges: sides.as_mut_ptr(),
            standard_area: 50.,
            bounds: ring_bounds(&ring),
        };
        let mut edge = Stretch {
            a: ring[0],
            b: ring[1],
            wall: wall.as_ptr().cast_mut(),
            left: i32::MAX,
            right: i32::MIN,
        };
        let graph = Faces {
            room: &mut room,
            n: 1,
            edge: &raw mut edge,
            edges: 1,
            ..Default::default()
        };
        let normal = |graph: &Faces, offset| {
            // SAFETY: these stack-backed room and edge slices are only read during this call.
            roof_normal(
                unsafe { FaceView::from_raw(graph) },
                wall.view(),
                offset,
                |_| true,
            )
        };
        assert!(normal(&graph, -1.).is_none());
        edge.left = 0;
        assert!(normal(&graph, 15.).is_none());
        assert!(dist(normal(&graph, 5.).unwrap(), v(0., -1.)) < 1e-9);
        edge.right = 0;
        assert!(normal(&graph, 5.).is_none());
        edge.left = -1;
        assert!(dist(normal(&graph, 5.).unwrap(), v(0., 1.)) < 1e-9);
        let rooms = json::Owned::from_bytes(br#"{"roomTags":[{"type":"porch"}]}"#).unwrap();
        // Supply a live face array with an identity outside either tag store.
        // No attempt to read through this retired identity is valid.
        room.tag = std::ptr::dangling_mut();
        let graph = Faces {
            room: &raw mut room,
            ..graph
        };
        let side = |graph: &Faces, temporary| {
            // SAFETY: both graph arrays and this room's ring are live above.
            let faces = unsafe { FaceView::from_raw(graph) };
            RoofSides::new(PlanRef::empty(), PlanRef::empty(), temporary, faces, 0)
                .normal(wall.view(), 5.)
        };
        assert!(side(&graph, rooms.view()).is_some());
        room.tag = rooms.view().field(c"roomTags").at(0).as_ptr().cast_mut();
        let graph = Faces {
            room: &raw mut room,
            ..graph
        };
        assert!(side(&graph, rooms.view()).is_none());
    }
}

#[cfg(test)]
mod transform_tests {
    use super::*;

    #[test]
    fn reflected_camera_keeps_elevation_and_reverses_section_and_notes() {
        let mut camera = json::Owned::from_bytes(
            br#"{
            "auto":true,
            "position":{"x":1,"y":8,"z":5},"target":{"x":3,"y":4,"z":-3},
            "section":{"look":-1,"a":{"x":12,"y":4},"b":{"x":10,"y":1}},
            "notes":[{"a":{"x":3,"y":2}},{}]
        }"#,
        )
        .unwrap();
        let motion = Transform {
            reflect: true,
            delta: v(1., 4.),
            ..Default::default()
        };
        ItemTransform::default().apply(camera.edit(), motion);
        let row = camera.view();
        assert!(!row.has(c"auto"));
        assert_eq!(camera_plan_point(row, c"position").y, -1.);
        assert_eq!(camera_plan_point(row, c"target").x, 4.);
        assert_eq!(row.field(c"position").num(c"y"), 8.);
        assert_eq!(row.field(c"target").num(c"y"), 4.);
        assert_eq!(row.field(c"section").point(c"a").y, 0.);
        assert_eq!(row.field(c"section").num(c"look"), 1.);
        assert_eq!(row.field(c"notes").at(0).point(c"a").x, -3.);
        assert_eq!(row.field(c"notes").at(1).count(), 0);
    }

    #[test]
    fn paths_transform_only_complete_coordinates_in_either_ring_format() {
        let mut item = json::Owned::from_bytes(
            br#"{
            "holes":[[{"x":1,"y":5},{"x":17}],null,{"unknown":true}],
            "cutouts":[{"pts":[{"x":2,"y":3}]}],"leaders":[{"pts":[{"x":-6,"y":-9}]}]
        }"#,
        )
        .unwrap();
        let t = Transform {
            delta: v(7., 3.),
            ..Default::default()
        };
        transform_geometry(item.edit(), t);
        let row = item.view();
        assert_eq!(row.field(c"holes").at(0).at(0).xy().x, 8.);
        let partial = row.field(c"holes").at(0).at(1);
        assert_eq!(partial.num(c"x"), 17.);
        assert!(!partial.has(c"y"));
        assert_eq!(row.field(c"cutouts").at(0).field(c"pts").at(0).xy().y, 6.);
        assert_eq!(row.field(c"leaders").at(0).field(c"pts").at(0).xy().y, -6.);
    }

    #[test]
    fn roof_child_moves_once_and_selected_items_are_left_to_the_selection() {
        let mut drawing=json::Owned::from_bytes(br#"{
            "skylights":[{"planeId":"top","center":{"x":1,"y":2}},{"planeId":"bottom","center":{"x":2,"y":3}}],
            "dormers":[{"planeId":"top","at":{"x":3,"y":4}}]
        }"#).unwrap();
        let selected = drawing.view().field(c"dormers").at(0).as_ptr().cast_mut();
        let t = Transform {
            delta: v(20., 10.),
            ..Default::default()
        };
        move_roof_children(drawing.edit(), c"top", t, |p| p == selected);
        let sky = drawing.view().field(c"skylights");
        assert_eq!(sky.at(0).point(c"center").x, 21.);
        assert_eq!(sky.at(1).point(c"center").x, 2.);
        assert_eq!(drawing.view().field(c"dormers").at(0).point(c"at").x, 3.);
    }
}
