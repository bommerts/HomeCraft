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
#[no_mangle]
pub unsafe extern "C" fn item_bounds(o: *mut Json) -> Bounds {
    let mut b: Bounds = Bounds::default();
    if o.is_null() {
        return b;
    }
    if o == get(plan(), c"terrain".as_ptr().cast_mut()) {
        return site_perimeter_bounds(plan());
    }
    if o == get(plan(), c"foundation".as_ptr().cast_mut()) {
        let layout = footing_layout(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
        );
        for point in layout.outlines.into_iter().flatten() {
            grow(&mut b, point);
        }
        return b;
    }
    let sun: *mut Json = solar_source(o);
    if sun == o {
        let r: f64 = fmax(12.0f64, num(o, c"length".as_ptr().cast_mut()) * 1.4f64);
        include(&raw mut b, sub(pt(o, c"at".as_ptr().cast_mut()), v(r, r)));
        include(&raw mut b, add(pt(o, c"at".as_ptr().cast_mut()), v(r, r)));
        return b;
    }
    if !sun.is_null() {
        {
            let mut i: i32 = 0;
            while i < count(o) {
                {
                    let loop_: *mut Json = at(o, i);
                    {
                        let mut j: i32 = 0;
                        while j < count(loop_) {
                            include(&raw mut b, xy(at(loop_, j)));
                            j += 1;
                        }
                    }
                }
                i += 1;
            }
        }
        return b;
    }
    if !get(o, c"pts".as_ptr().cast_mut()).is_null()
        && ((is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"circle".as_ptr().cast_mut(),
        ) as i32)
            != 0
            || (is(
                o,
                c"kind".as_ptr().cast_mut(),
                c"ellipse".as_ptr().cast_mut(),
            ) as i32)
                != 0
            || (is(
                o,
                c"kind".as_ptr().cast_mut(),
                c"spline".as_ptr().cast_mut(),
            ) as i32)
                != 0
            || (is(o, c"kind".as_ptr().cast_mut(), c"arc".as_ptr().cast_mut()) as i32) != 0)
    {
        include_cad(&raw mut b, o);
        return b;
    }
    if !get(o, c"shape".as_ptr().cast_mut()).is_null()
        && !get(o, c"x".as_ptr().cast_mut()).is_null()
        && find_id(get(plan(), c"piers".as_ptr().cast_mut()), id(o)) == o
    {
        for &point in PierOutline::read(PlanRef::from_raw(o)).points() {
            grow(&mut b, point);
        }
        return b;
    }
    if !get(o, c"c".as_ptr().cast_mut()).is_null() && num(o, c"r".as_ptr().cast_mut()) > 0.0f64 {
        let r: V = v(
            num(o, c"r".as_ptr().cast_mut()),
            num(o, c"r".as_ptr().cast_mut()),
        );
        include(&raw mut b, sub(pt(o, c"c".as_ptr().cast_mut()), r));
        include(&raw mut b, add(pt(o, c"c".as_ptr().cast_mut()), r));
        return b;
    }
    if !get(o, c"type".as_ptr().cast_mut()).is_null()
        && !get(o, c"width".as_ptr().cast_mut()).is_null()
        && !find_id(get(plan(), c"stairs".as_ptr().cast_mut()), id(o)).is_null()
    {
        return stair_layout(plan(), o, None, null_mut::<c_void>()).box_;
    }
    if !get(o, c"center".as_ptr().cast_mut()).is_null()
        && !get(o, c"planeId".as_ptr().cast_mut()).is_null()
    {
        let r: *mut Json = roof_at(
            plan(),
            text(o, c"levelId".as_ptr().cast_mut()),
            pt(o, c"center".as_ptr().cast_mut()),
            text(o, c"planeId".as_ptr().cast_mut()),
        );
        if !r.is_null() {
            let mut q: [V; 24] = [V::default(); 24];
            let n: i32 = sky_outline(o, r, &raw mut q as *mut V);
            {
                let mut i: i32 = 0;
                while i < n {
                    include(&raw mut b, q[i as usize]);
                    i += 1;
                }
            }
            return b;
        }
    }
    if o == living_label() {
        let mut at0: V = V::default();
        let mut area: f64 = 0.0;
        if living_area(&raw mut at0, &raw mut area) {
            include(&raw mut b, sub(at0, v(31.0f64, 11.0f64)));
            include(&raw mut b, add(at0, v(31.0f64, 11.0f64)));
        }
        return b;
    }
    if !get(o, c"scheduleId".as_ptr().cast_mut()).is_null()
        && !get(o, c"at".as_ptr().cast_mut()).is_null()
    {
        return schedule_bounds(plan(), o);
    }
    if !get(o, c"position".as_ptr().cast_mut()).is_null()
        && !get(o, c"target".as_ptr().cast_mut()).is_null()
    {
        let s: *mut Json = get(o, c"section".as_ptr().cast_mut());
        include(
            &raw mut b,
            if !s.is_null() {
                pt(s, c"a".as_ptr().cast_mut())
            } else {
                camera_xz(o, c"position".as_ptr().cast_mut())
            },
        );
        include(
            &raw mut b,
            if !s.is_null() {
                pt(s, c"b".as_ptr().cast_mut())
            } else {
                camera_xz(o, c"target".as_ptr().cast_mut())
            },
        );
        return b;
    }
    if !get(o, c"offset".as_ptr().cast_mut()).is_null()
        && !get(o, c"a".as_ptr().cast_mut()).is_null()
        && get(o, c"wallId".as_ptr().cast_mut()).is_null()
        && strcmp(entity_group(plan(), o), c"dimensions".as_ptr().cast_mut()) == 0
    {
        return DimensionLayout::new(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(o),
        )
        .bounds();
    }
    if !get(o, c"def".as_ptr().cast_mut()).is_null() && !get(o, c"at".as_ptr().cast_mut()).is_null()
    {
        return block_extent(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(o),
        );
    }
    let drawing = PlanRef::from_raw(plan());
    let row = PlanRef::from_raw(o);
    if row.has(c"src") && !imported_source(drawing, row).is_null() {
        return import_extent(drawing, row);
    }
    if (is(o, c"kind".as_ptr().cast_mut(), c"text".as_ptr().cast_mut()) as i32) != 0
        && !get(o, c"at".as_ptr().cast_mut()).is_null()
    {
        let layout = NoteLayout::new(
            PlanRef::from_raw(app().lib.get().data),
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(o),
        );
        for corner in layout.corners() {
            grow(&mut b, corner);
        }
        return b;
    }
    if let Some((a0, b0)) = member_ends(unsafe { PlanRef::from_raw(o) }) {
        include(&raw mut b, a0);
        include(&raw mut b, b0);
        return b;
    }
    let w: *mut Json = host(plan(), o);
    if !w.is_null()
        && !get(o, c"s0".as_ptr().cast_mut()).is_null()
        && !get(o, c"s1".as_ptr().cast_mut()).is_null()
    {
        let wall = PlanRef::from_raw(w);
        let region = PlanRef::from_raw(o);
        let off = mul(
            perp(unit(wall.direction())),
            region_side(region) as f64 * wall.num(c"thickness") * 0.5,
        );
        for span in region_on_wall(PlanRef::from_raw(plan()).field(c"walls"), wall, region) {
            include(&raw mut b, add(wall.along(span.lo), off));
            include(&raw mut b, add(wall.along(span.hi), off));
        }
        return b;
    }
    if !w.is_null()
        && get(o, c"n".as_ptr().cast_mut()).is_null()
        && get(o, c"at".as_ptr().cast_mut()).is_null()
    {
        let c: V = along(w, num(o, c"offset".as_ptr().cast_mut()));
        let r: V = mul(unit(vec(w)), num(o, c"width".as_ptr().cast_mut()) * 0.5f64);
        include(&raw mut b, sub(c, r));
        include(&raw mut b, add(c, r));
    }
    if !get(o, c"up".as_ptr().cast_mut()).is_null()
        && !get(o, c"depth".as_ptr().cast_mut()).is_null()
        && !get(o, c"a".as_ptr().cast_mut()).is_null()
    {
        for corner in plane_outline(PlanRef::from_raw(o)) {
            include(&mut b, corner);
        }
    }
    if !get(o, c"at".as_ptr().cast_mut()).is_null()
        && find_id(get(plan(), c"roomTags".as_ptr().cast_mut()), id(o)) == o
    {
        let spec: *mut Json = get(o, c"labelSpec".as_ptr().cast_mut());
        let mut pos: V = pt(o, c"at".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            'cycle10: while i < app().faces.get().n {
                if (*app().faces.get().room.offset(i as isize)).tag == o {
                    pos = (*app().faces.get().room.offset(i as isize)).label;
                    break 'cycle10;
                }
                i += 1;
            }
        }
        include(
            &raw mut b,
            if (flag(spec, c"absolute".as_ptr().cast_mut()) as i32) != 0 {
                xy(spec)
            } else {
                add(pos, xy(spec))
            },
        );
        return b;
    }
    if !get(o, c"x".as_ptr().cast_mut()).is_null() && !get(o, c"y".as_ptr().cast_mut()).is_null() {
        let mut corners: [V; 4] = [V::default(); 4];
        footprint(
            xy(o),
            num(o, c"rotation".as_ptr().cast_mut()),
            num(o, c"width".as_ptr().cast_mut()),
            num(o, c"depth".as_ptr().cast_mut()),
            &raw mut corners as *mut V,
        );
        {
            let mut k: i32 = 0;
            while k < 4 {
                include(&raw mut b, corners[k as usize]);
                k += 1;
            }
        }
    }
    {
        let mut j: i32 = 0;
        while (j < ((size_of::<[*mut i8; 14]>() / size_of::<*mut i8>()) as i32)) {
            {
                let value: *mut Json = get(o, POINTS[j as usize].as_ptr().cast_mut());
                if !get(value, c"x".as_ptr().cast_mut()).is_null() {
                    include(&raw mut b, xy(value));
                }
            }
            j += 1;
        }
    }
    {
        let mut j: i32 = 0;
        while (j < ((size_of::<[*mut i8; 9]>() / size_of::<*mut i8>()) as i32)) {
            {
                let a: *mut Json = get(o, PATHS[j as usize].as_ptr().cast_mut());
                {
                    let mut i: i32 = 0;
                    while i < count(a) {
                        if !get(at(a, i), c"x".as_ptr().cast_mut()).is_null() {
                            include(&raw mut b, xy(at(a, i)));
                        }
                        i += 1;
                    }
                }
            }
            j += 1;
        }
    }
    if !get(o, c"from".as_ptr().cast_mut()).is_null()
        && !get(o, c"to".as_ptr().cast_mut()).is_null()
    {
        let objects: *mut Json = get(plan(), c"objects".as_ptr().cast_mut());
        include(
            &raw mut b,
            xy(find_id(objects, text(o, c"from".as_ptr().cast_mut()))),
        );
        include(
            &raw mut b,
            xy(find_id(objects, text(o, c"to".as_ptr().cast_mut()))),
        );
    }
    return b;
}

#[no_mangle]
pub unsafe extern "C" fn selection_bounds() -> Bounds {
    let mut b: Bounds = Bounds::default();
    {
        let mut i: i32 = 0;
        while i < selection_count() {
            {
                let a: Bounds = item_bounds(selected_at(i));
                if a.valid {
                    include(&raw mut b, a.lo);
                    include(&raw mut b, a.hi);
                }
            }
            i += 1;
        }
    }
    return b;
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

fn move_roof_children(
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
    let mut living: V = V::default();
    let mut area: f64 = 0.0;
    let move_label: bool = (selected(living_label()) as i32) != 0
        && (living_area(&raw mut living, &raw mut area) as i32) != 0;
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
    if ((with_walls as i32) != 0 && !shift_walls(t, None, null_mut::<c_void>())) {
        return false;
    }
    if with_walls {
        follow_room_walls(t);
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
                    if !with_walls && (move_label as i32) != 0 {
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
                    move_room_label(o, o, delta);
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

#[no_mangle]
pub unsafe extern "C" fn apply_transform(delta: V, angle: f64, copies: i32) -> bool {
    let b: Bounds = selection_bounds();
    if !b.valid || copies < 0 || copies > 200 {
        return false;
    }
    let center: V = middle(b);
    if copies == 0 {
        return transform_selection(delta, angle, center, false);
    }
    let clip: *mut Json = app().clipboard.get();
    app().clipboard.set(selection_clip(false));
    if app().clipboard.get().is_null() {
        app().clipboard.set(clip);
        return false;
    }
    let mut resources: [*mut i8; 7] = [
        c"textures".as_ptr().cast_mut(),
        c"customMaterials".as_ptr().cast_mut(),
        c"cadBlockDefs".as_ptr().cast_mut(),
        c"cadData".as_ptr().cast_mut(),
        c"userLayers".as_ptr().cast_mut(),
        c"wallTypes".as_ptr().cast_mut(),
        c"settings".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 7]>() / size_of::<*mut i8>()) as i32)) {
            unset(app().clipboard.get(), resources[i as usize]);
            i += 1;
        }
    }
    let mut total: i32 = 0;
    let mut n: i32 = 0;
    {
        let mut i: i32 = 0;
        while !object_group_name(i).is_null() {
            n += count(get(app().clipboard.get(), object_group_name(i)));
            i += 1;
        }
    }
    let mut ok: bool = (n > 0
        && n * copies <= ((size_of::<[*mut Json; 4095]>() / size_of::<*mut Json>()) as i32) + 1);
    let payload: *mut i8 = encode(app().clipboard.get());
    if payload.is_null()
        || strlen(payload) * (copies as usize) > (((32u32 * 1024u32 * 1024u32) as u64) as usize)
    {
        ok = false;
    }
    free(payload as *mut c_void);
    let created: *mut *mut Json = (resize(
        null_mut::<c_void>(),
        (((((size_of::<[*mut Json; 4095]>() / size_of::<*mut Json>()) as i32) + 1) as usize)
            * size_of::<*mut Json>()),
    ) as *mut *mut Json);
    {
        let mut i: i32 = 1;
        while ((ok as i32) != 0 && i <= copies) {
            {
                let shift: V = mul(delta, i as f64);
                ok = paste_copy(shift);
                if (ok as i32) != 0 && angle != 0.0 {
                    let t: Transform = Transform {
                        delta: v(0.0f64, 0.0f64),
                        center: add(center, shift),
                        angle: angle * (i as f64),
                        reflect: false,
                    };
                    {
                        let mut k: i32 = 0;
                        while k < selection_count() {
                            {
                                let o: *mut Json = selected_at(k);
                                if get(o, c"wallId".as_ptr().cast_mut()).is_null()
                                    || !get(o, c"n".as_ptr().cast_mut()).is_null()
                                    || !get(o, c"at".as_ptr().cast_mut()).is_null()
                                {
                                    transform_item(o, t);
                                }
                            }
                            k += 1;
                        }
                    }
                }
                {
                    let mut k: i32 = 0;
                    while ((ok as i32) != 0 && k < selection_count()) {
                        {
                            if (total
                                >= ((size_of::<[*mut Json; 4095]>() / size_of::<*mut Json>())
                                    as i32)
                                    + 1)
                            {
                                ok = false;
                            } else {
                                (*created.offset({
                                    let old = total;
                                    total += 1;
                                    old
                                } as isize)) = selected_at(k);
                            }
                        }
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
    drop(app().clipboard.get());
    app().clipboard.set(clip);
    if (ok as i32) != 0 && total > 0 {
        select_one(*created.offset(0isize));
        {
            let mut i: i32 = 1;
            while i < total {
                app().add_secondary(*created.offset(i as isize));
                i += 1;
            }
        }
        merge_pasted_walls();
    }
    free(created as *mut c_void);
    return ok;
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
    let bounds = selection_bounds();
    let mut positions = Vec::with_capacity(n as usize);
    for i in 0..n {
        let o = selected_at(i);
        let r = item_bounds(o);
        if !r.valid {
            return false;
        }
        positions.push(Position {
            o,
            coordinate: align_coordinate(r, how as usize),
        });
    }
    align_positions(&mut positions, bounds, how as usize, |o, d| {
        translate(o, d, 0, v(0., 0.))
    })
}

#[no_mangle]
pub unsafe extern "C" fn edit_hint() -> *mut u16 {
    'cases1: {
        match app().edit_mode.get() {
            LAYER_PICK => {
                return wide_ptr!("Pick the source layer from an object");
            }
            LAYER_PAINT => {
                // The native status bar reads this until the next hint on its UI thread.
                thread_local! {static BUFFER: std::cell::Cell<[u16;384]>=const {std::cell::Cell::new([0;384])};}
                let mut hint = [0u16; 384];
                let mut name: [u16; 256] = [0; 256];
                wide_source(
                    &mut name,
                    if (*(app().picked_layer.as_ptr().cast::<i8>()) as i32) != 0 {
                        layer_display_name(app().picked_layer.as_ptr().cast::<i8>())
                    } else {
                        c"Default layer".as_ptr().cast_mut()
                    },
                );
                swprintf(
                    &raw mut hint as *mut u16,
                    (((size_of::<[u16; 384]>() / size_of::<u16>()) as i32) as usize),
                    wide_ptr!("Click objects to move them to %ls. Esc finishes"),
                    &raw mut name as *mut u16,
                );
                return BUFFER.with(|buffer| {
                    buffer.set(hint);
                    buffer.as_ptr().cast()
                });
            }
            ADD_BREAK => {
                return wide_ptr!("Click the point to insert a break");
            }
            POSITION_PASTE => {
                return wide_ptr!("Click the new center for the copy. Esc finishes");
            }
            POINT_MOVE => {
                return if app().edit_step.get() != 0 {
                    wide_ptr!("Click the destination")
                } else {
                    wide_ptr!("Click a reference point to move from")
                };
            }
            CENTER_ITEM => {
                return wide_ptr!("Click a wall to center the selection along it");
            }
            PARALLEL_ITEM => {
                return wide_ptr!("Click a wall or line to make the selection parallel");
            }
            REFLECT_ITEM => {
                return wide_ptr!("Click a wall or line to reflect across");
            }
            ZOOM_REGION => {
                return wide_ptr!(
                    "Drag a box or click a point to zoom in. Esc returns to the previous tool"
                );
            }
            PAN_TOOL => {
                return wide_ptr!("Drag to pan. Esc finishes");
            }
            _ => {
                return wide_ptr!("Select Objects");
            }
        }
    }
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
    if mode == LAYER_PICK {
        if !o.is_null() {
            snprintf(
                app().picked_layer.as_ptr().cast::<i8>(),
                size_of::<[i8; 512]>(),
                c"%s".as_ptr().cast_mut(),
                object_layer(plan(), o, default_layer(o)),
            );
            edit_mode(LAYER_PAINT);
        }
        return true;
    }
    if mode == LAYER_PAINT {
        if !o.is_null() && !item_locked(o) {
            let dest: *mut i8 = if (*(app().picked_layer.as_ptr().cast::<i8>()) as i32) != 0 {
                (app().picked_layer.as_ptr().cast::<i8>())
            } else {
                default_layer(o)
            };
            if strcmp(object_layer(plan(), o, default_layer(o)), dest) == 0 {
                return true;
            }
            assign_layer(o, app().picked_layer.as_ptr().cast::<i8>());
            clear_locked_selection();
            changed(true);
        }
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
            ok = split_wall(plan(), o, p);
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

#[no_mangle]
pub unsafe extern "C" fn can_rotate_items() -> bool {
    let label: *mut Json = living_label();
    {
        let mut i: i32 = 0;
        'cycle1: while i < selection_count() {
            {
                let o: *mut Json = selected_at(i);
                if o.is_null()
                    || (*o).kind != OBJECT
                    || o == label
                    || o == get(plan(), c"foundation".as_ptr().cast_mut())
                    || !get(o, c"planeId".as_ptr().cast_mut()).is_null()
                    || !get(o, c"scheduleId".as_ptr().cast_mut()).is_null()
                    || (!get(o, c"wallId".as_ptr().cast_mut()).is_null()
                        && get(o, c"n".as_ptr().cast_mut()).is_null()
                        && get(o, c"at".as_ptr().cast_mut()).is_null())
                    || ((*text(o, c"from".as_ptr().cast_mut()) as i32) != 0
                        && (*text(o, c"to".as_ptr().cast_mut()) as i32) != 0)
                    || !solar_source(o).is_null()
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                return true;
            }
            i += 1;
        }
    }
    return false;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct TransformOptions {
    pub rotate: bool,
    pub copy: bool,
}
unsafe extern "C" fn transform_changes(h: *mut c_void, changes: *mut Json, context: *mut c_void) {
    let allowed: *mut TransformOptions = context as *mut TransformOptions;
    let mut steps: [*mut i8; 3] = [
        c"_turn90".as_ptr().cast_mut(),
        c"_turn180".as_ptr().cast_mut(),
        c"_turn270".as_ptr().cast_mut(),
    ];
    enable_inspector_field(h, c"angle".as_ptr().cast_mut(), (*allowed).rotate);
    enable_inspector_field(h, c"copies".as_ptr().cast_mut(), (*allowed).copy);
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 3]>() / size_of::<*mut i8>()) as i32)) {
            {
                enable_inspector_field(h, steps[i as usize], (*allowed).rotate);
                if ((*allowed).rotate as i32) != 0 && (flag(changes, steps[i as usize]) as i32) != 0
                {
                    setnum(
                        changes,
                        c"angle".as_ptr().cast_mut(),
                        (((i + 1) as f64) * 3.141592653589793f64) / 2.0f64,
                    );
                    refresh_inspector_field(h, c"angle".as_ptr().cast_mut());
                }
            }
            i += 1;
        }
    }
}

unsafe fn transform_dialog() {
    let mut f: [Setting; 8] = [
        Setting {
            page: wide_ptr!("Transform"),
            path: c"dx".as_ptr().cast_mut(),
            label: wide_ptr!("Move horizontally"),
            type_: DISTANCE,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Transform"),
            path: c"dy".as_ptr().cast_mut(),
            label: wide_ptr!("Move vertically"),
            type_: DISTANCE,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Transform"),
            path: c"angle".as_ptr().cast_mut(),
            label: wide_ptr!("Clockwise angle (degrees)"),
            type_: DEGREES,
            initial: 0.0f64,
            min: -36000i32 as f64,
            max: 36000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Transform"),
            path: c"copies".as_ptr().cast_mut(),
            label: wide_ptr!("Copies (0 moves selection)"),
            type_: INTEGER,
            initial: 0.0f64,
            min: 0.0f64,
            max: 200.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Transform"),
            path: c"_turn90".as_ptr().cast_mut(),
            label: wide_ptr!("Quarter turn"),
            type_: ACTION_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"90\xc2\xb0".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Transform"),
            path: c"_turn180".as_ptr().cast_mut(),
            label: wide_ptr!("Half turn"),
            type_: ACTION_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"180\xc2\xb0".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Transform"),
            path: c"_turn270".as_ptr().cast_mut(),
            label: wide_ptr!("Three-quarter turn"),
            type_: ACTION_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"270\xc2\xb0".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Transform"),
            path: c"_note".as_ptr().cast_mut(),
            label: wide_ptr!("Each copy starts from"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"The previous copy's position and angle"
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        },
    ];
    let data: *mut Json = node(OBJECT);
    let mut allowed: TransformOptions = TransformOptions {
        rotate: can_rotate_items(),
        copy: can_copy_items(COPY_ITEM),
    };
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Transform and Replicate"),
        target: data,
        fields: &raw mut f as *mut Setting,
        count: ((size_of::<[Setting; 8]>() / size_of::<Setting>()) as i32),
        ..Default::default()
    };
    ui.context = &raw mut allowed as *mut c_void;
    ui.on_edit = Some(transform_changes);
    if inspect_settings(&raw mut ui) {
        let n: i32 = if (allowed.copy as i32) != 0 {
            (num(data, c"copies".as_ptr().cast_mut()) as i32)
        } else {
            0
        };
        let angle: f64 = if (allowed.rotate as i32) != 0 {
            num(data, c"angle".as_ptr().cast_mut())
        } else {
            0.0f64
        };
        let delta: V = v(
            num(data, c"dx".as_ptr().cast_mut()),
            num(data, c"dy".as_ptr().cast_mut()),
        );
        if n != 0 && n * selection_count() > 4096 {
            notice(wide_ptr!(
                "Use fewer copies. The resulting selection can contain up to 4,096 items."
            ));
        } else if n != 0 || angle != 0.0 || delta.x != 0.0 || delta.y != 0.0 {
            changed(apply_transform(delta, angle, n));
        }
    }
    drop(data);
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
                let mut names: [*mut i8; 8] = [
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
                if (can_copy_items(COPY_IN_PLACE) as i32) != 0
                    && (copy_selection(false) as i32) != 0
                {
                    changed(paste_selection(v(0.0f64, 0.0f64)));
                }
            }
            DUPLICATE_ITEM => {
                if can_copy_items(COPY_ITEM) {
                    changed(apply_transform(v(24.0f64, 24.0f64), 0.0f64, 1));
                }
            }
            PASTE_HOLD => {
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
                if !app().clipboard.get().is_null() {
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
        let spacing = if self.run {
            36.0
        } else if self.site {
            28.0
        } else {
            22.0
        };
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

pub(crate) struct PathHandles {
    pub(crate) points: Vec<V>,
    pub(crate) open: bool,
    pub(crate) run: bool,
    pub(crate) site: bool,
}

impl Default for PathHandles {
    fn default() -> Self {
        Self {
            points: Vec::new(),
            open: false,
            run: false,
            site: false,
        }
    }
}

/// # Safety
/// Called by the editor with a live object. Only site_perimeter may
/// manufacture a temporary boundary. Complete that operation before taking
/// the short read borrow passed to the consumer.
unsafe fn read_path<T>(o: *mut Json, read: impl FnOnce(PathSpec, PlanRef<'_>) -> T) -> T {
    let info = unsafe {
        let object = PlanRef::from_raw(o);
        let group = entity_location(PlanRef::from_raw(plan()), object).map_or(c"", |(key, _)| key);
        let run = !object.is_null()
            && !run_definition(PlanRef::from_raw(scene_library().data), object).is_null();
        PathSpec::describe(object, group, run)
    };
    let points = if !info.available {
        PlanRef::empty()
    } else if info.kind == PathKind::Terrain {
        let shape = unsafe { PlanRef::from_raw(site_perimeter(o)) };
        if (2..=2048).contains(&shape.count()) {
            shape
        } else {
            PlanRef::empty()
        }
    } else {
        unsafe { PlanRef::from_raw(o) }.field(info.key())
    };
    read(info, points)
}

/// # Safety
/// The selection must be readable for this short copy on the editor thread.
pub(crate) unsafe fn selected_handles(o: *mut Json) -> PathHandles {
    unsafe {
        read_path(o, |info, list| PathHandles {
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
    unsafe { read_path(o, |_, list| list.as_ptr().cast_mut()) }
}

/// # Safety
/// Called on the UI thread with the current live selection.
pub(crate) unsafe fn selected_grip(o: *mut Json, q: V) -> i32 {
    let cad = unsafe { cad_selected(o) };
    let radius = unsafe { handle_radius() };
    let zoom = tool_zoom();
    unsafe { read_path(o, |info, points| info.grip(points, q, zoom, radius, cad)) }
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

impl VertexEdit {
    fn decode(handle: i32, dest: V, count: i32) -> Option<Self> {
        let code = handle.checked_sub(100).filter(|&n| n >= 0)?;
        let index = code / 2;
        (index < count && (dest.x + dest.y).is_finite()).then_some(Self {
            index,
            split: code % 2 == 1,
            dest,
        })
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
        read_path(o, |info, points| {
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

/// # Safety
/// The active face graph and all its room tags must remain valid on this
/// thread. The calculation never sends messages or changes the selection.
unsafe fn current_roof_normal(wall: PlanRef<'_>, offset: f64) -> Option<V> {
    if wall.is_null() || !here(wall.as_ptr().cast_mut()) {
        return None;
    }
    let faces = app().faces.get();
    let library = PlanRef::from_raw(scene_library().data);
    let profiles = RoomProfiles::new(library, library, PlanRef::from_raw(plan()));
    roof_normal(FaceView::from_raw(&faces), wall, offset, |room| {
        // SAFETY: room tags belong to this live graph.
        building_kind(profiles.kind(unsafe { PlanRef::from_raw(room.tag) }))
    })
}

/// # Safety
/// Supply a live editor wall (or null) and, if requested, space for a
/// single direction. The active face graph must remain unchanged.
#[no_mangle]
pub unsafe extern "C" fn roof_edge(w: *mut Json, offset: f64, outside: *mut V) -> bool {
    if !editor_available() {
        return false;
    }
    let Some(normal) = (unsafe { current_roof_normal(PlanRef::from_raw(w), offset) }) else {
        return false;
    };
    if !outside.is_null() {
        unsafe { outside.write(normal) }
    }
    true
}

unsafe fn describe<'a>(drawing: PlanRef<'a>, object: PlanRef<'a>) -> Subject<'a> {
    let raw = object.as_ptr().cast_mut();
    let group = if raw == app().preview_member.get() {
        c"framingMembers"
    } else if let Some((group, _)) = entity_location(drawing, object) {
        group
    } else if !raw.is_null() && on_editor_thread() && automatic_room(raw) {
        c"roomTags"
    } else {
        c""
    };
    let exterior = match kind_for_object(group, object).to_bytes() {
        b"wall" => current_roof_normal(object, -1.).is_some(),
        b"opening" => {
            let wall = drawing.field(c"walls").find_id(object.text(c"wallId"));
            current_roof_normal(wall, object.num(c"offset")).is_some()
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
        PASTE_HOLD => a.enabled = !app().clipboard.get().is_null(),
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
                let o = s.native();
                if cabinet_type(o).is_null() || item_locked(o) {
                    return false;
                }
                if cmd == CAB_GENERATE {
                    if !cabinet(p, o).top {
                        return false;
                    }
                } else if !cabinet_has_fronts(o) {
                    return false;
                }
                a.enabled |= s.object.field(c"props").flag(field) != opening;
            }
        }
        CAB_SET_DEFAULT => return PlanRef::from_raw(cabinet_type(item)).flag(c"standard"),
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
    let subjects: Vec<_> = (0..count)
        .map(|i| describe(drawing, PlanRef::from_raw(selected_at(i))))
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

/* Add in order of priority so a small symbol never hides its move or rotation grip. */

unsafe fn add_grip(g: *mut PlanGrips, code: i32, q: V) {
    if ((*g).n >= ((size_of::<[i32; 12]>() / size_of::<i32>()) as i32)) {
        return;
    }
    {
        let mut i: i32 = 0;
        while i < (*g).n {
            if ((*g).code[i as usize] != GRIP_ROTATE
                && dist((*g).at[i as usize], q) * tool_zoom() < ((handle_radius() * 2 + 1) as f64))
            {
                return;
            }
            i += 1;
        }
    }
    (*g).at[(*g).n as usize] = q;
    (*g).code[{
        let old = (*g).n;
        (*g).n += 1;
        old
    } as usize] = code;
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

unsafe fn stair_grips(g: *mut PlanGrips, o: *mut Json) {
    let mut h: StairLayout = stair_layout(plan(), o, None, null_mut::<c_void>());
    let angle: f64 = num(o, c"rotation".as_ptr().cast_mut());
    let width: f64 = num(o, c"width".as_ptr().cast_mut());
    let mut sign: f64 =
        (if (is(o, c"turn".as_ptr().cast_mut(), c"left".as_ptr().cast_mut()) as i32) != 0 {
            (-1i32)
        } else {
            1
        }) as f64;
    let center: V = middle(h.local);
    let origin: V = xy(o);
    (*g).center = add(origin, rotate(center, angle));
    add_grip(
        g,
        GRIP_ROTATE,
        add(origin, rotate(v(center.x, h.local.hi.y + 24.0f64), angle)),
    );
    let mut handle: V = (*g).center;
    if (is(o, c"type".as_ptr().cast_mut(), c"l".as_ptr().cast_mut()) as i32) != 0
        || (is(o, c"type".as_ptr().cast_mut(), c"u".as_ptr().cast_mut()) as i32) != 0
        || (is(
            o,
            c"type".as_ptr().cast_mut(),
            c"winder".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        handle = add(
            origin,
            rotate(
                v(
                    0.0f64,
                    -(if h.flights[0] != 0 {
                        ((h.flights[0] as f64) * h.tread * 0.5f64)
                    } else {
                        (width * 0.5f64)
                    }),
                ),
                angle,
            ),
        );
    }
    add_grip(g, GRIP_MOVE, handle);
    if is(
        o,
        c"type".as_ptr().cast_mut(),
        c"landing".as_ptr().cast_mut(),
    ) {
        add_grip(
            g,
            GRIP_CORNER,
            add(
                origin,
                rotate(v(width / 2.0f64, (-h.tread) / 2.0f64), angle),
            ),
        );
        return;
    }
    if (is(
        o,
        c"type".as_ptr().cast_mut(),
        c"spiral".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(
            o,
            c"type".as_ptr().cast_mut(),
            c"curved".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        add_grip(
            g,
            GRIP_EDGE + 1,
            h.bottom[(if sign < 0.0f64 { 1 } else { 0 }) as usize],
        );
        return;
    }
    if (is(
        o,
        c"type".as_ptr().cast_mut(),
        c"straight".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(o, c"type".as_ptr().cast_mut(), c"ramp".as_ptr().cast_mut()) as i32) != 0
    {
        sign = 1.0f64;
        add_grip(g, GRIP_EDGE, mul(add(h.top[0], h.top[1]), 0.5f64));
    } else if is(o, c"type".as_ptr().cast_mut(), c"u".as_ptr().cast_mut()) {
        if h.flights[0] != 0 {
            add_grip(
                g,
                GRIP_EDGE,
                add(origin, rotate(v(0.0f64, h.local.lo.y), angle)),
            );
        }
    } else if h.flights[1] != 0 {
        add_grip(g, GRIP_EDGE, mul(add(h.top[0], h.top[1]), 0.5f64));
    }
    let offset: f64 = if h.flights[0] != 0 {
        (((h.flights[0] as f64) * h.tread) / 4.0f64)
    } else {
        12.0f64
    };
    add_grip(
        g,
        GRIP_EDGE + 1,
        add(origin, rotate(v(sign * width * 0.5f64, -offset), angle)),
    );
}

unsafe fn drag_stair(o: *mut Json, grip: i32, dest: V, ctrl: bool, shift: bool) -> bool {
    let mut h: StairLayout = stair_layout(plan(), o, None, null_mut::<c_void>());
    let angle: f64 = num(o, c"rotation".as_ptr().cast_mut());
    let w: f64 = num(o, c"width".as_ptr().cast_mut());
    let origin: V = xy(o);
    let local: V = rotate(sub(dest, origin), -angle);
    if grip == GRIP_ROTATE {
        let center: V = add(origin, rotate(middle(h.local), angle));
        let delta: f64 = grip_angle(
            center,
            app().start.get(),
            dest,
            (ctrl as i32) != 0 || (shift as i32) != 0,
            false,
        );
        if fabs(delta) < 1e-08f64 {
            return false;
        }
        setxy(o, add(center, rotate(sub(origin, center), delta)));
        setnum(
            o,
            c"rotation".as_ptr().cast_mut(),
            remainder(angle + delta, 2.0f64 * 3.141592653589793f64),
        );
    } else if grip == GRIP_CORNER
        && (is(
            o,
            c"type".as_ptr().cast_mut(),
            c"landing".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        let fixed: V = v((-w) * 0.5f64, h.tread * 0.5f64);
        let width: f64 = clamp(round(local.x - fixed.x), 12.0f64, 240.0f64);
        let len: f64 = clamp(round(fixed.y - local.y), 12.0f64, 1200.0f64);
        setnum(o, c"width".as_ptr().cast_mut(), width);
        setnum(o, c"length".as_ptr().cast_mut(), len);
        setxy(
            o,
            add(
                origin,
                rotate(add(fixed, v(width * 0.5f64, (-len) * 0.5f64)), angle),
            ),
        );
    } else if grip == GRIP_EDGE + 1 {
        if (is(
            o,
            c"type".as_ptr().cast_mut(),
            c"spiral".as_ptr().cast_mut(),
        ) as i32)
            != 0
            || (is(
                o,
                c"type".as_ptr().cast_mut(),
                c"curved".as_ptr().cast_mut(),
            ) as i32)
                != 0
        {
            let inner: f64 = number(
                o,
                c"innerRadius".as_ptr().cast_mut(),
                if (is(
                    o,
                    c"type".as_ptr().cast_mut(),
                    c"spiral".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                {
                    2.25f64
                } else {
                    48.0f64
                },
            );
            setnum(
                o,
                c"width".as_ptr().cast_mut(),
                clamp(round(length(local) - inner), 12.0f64, 240.0f64),
            );
        } else {
            let sign: f64 =
                (if (is(o, c"turn".as_ptr().cast_mut(), c"left".as_ptr().cast_mut()) as i32) != 0
                    && !is(
                        o,
                        c"type".as_ptr().cast_mut(),
                        c"straight".as_ptr().cast_mut(),
                    )
                    && !is(o, c"type".as_ptr().cast_mut(), c"ramp".as_ptr().cast_mut())
                {
                    (-1i32)
                } else {
                    1
                }) as f64;
            let width: f64 = clamp(round(sign * local.x + w / 2.0f64), 18.0f64, 240.0f64);
            setnum(o, c"width".as_ptr().cast_mut(), width);
            setxy(
                o,
                add(
                    origin,
                    rotate(v((sign * (width - w)) / 2.0f64, 0.0f64), angle),
                ),
            );
        }
    } else if grip == GRIP_EDGE {
        let run: f64 = fmax(12.0f64, round(-local.y));
        if is(o, c"type".as_ptr().cast_mut(), c"ramp".as_ptr().cast_mut()) {
            setnum(o, c"length".as_ptr().cast_mut(), fmin(run, 1200.0f64));
        } else if is(
            o,
            c"type".as_ptr().cast_mut(),
            c"straight".as_ptr().cast_mut(),
        ) {
            fit_stair_run(plan(), o, run, false);
        } else {
            let u: bool = is(o, c"type".as_ptr().cast_mut(), c"u".as_ptr().cast_mut());
            let m: i32 = h.flights[(if (u as i32) != 0 { 0 } else { 1 }) as usize];
            if m < 1 {
                return false;
            }
            let t: f64 = (if (u as i32) != 0 {
                ((-local.y) - w)
            } else {
                (fabs(local.x) - w / 2.0f64)
            }) / (m as f64);
            setnum(
                o,
                c"tread".as_ptr().cast_mut(),
                round(clamp(t, 6.0f64, 20.0f64) * 16.0f64) / 16.0f64,
            );
        }
    } else {
        return false;
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn plan_grips() -> PlanGrips {
    let mut g: PlanGrips = PlanGrips::default();
    let o: *mut Json = app().sel.get();
    if o.is_null()
        || (app().printing.get() as i32) != 0
        || app().tool.get() != SELECT_TOOL
        || app().edit_mode.get() != 0
        || (selection_count() == 1 && o == get(plan(), c"foundation".as_ptr().cast_mut()))
    {
        return g;
    }
    let n: i32 = selection_count();
    if n > 1 {
        g.box_ = selection_bounds();
        if !g.box_.valid {
            return g;
        }
        g.center = middle(g.box_);
        {
            let mut i: i32 = 0;
            'cycle1: while i < n {
                {
                    let a: *mut Json = selected_at(i);
                    if get(a, c"wallId".as_ptr().cast_mut()).is_null()
                        && !(strcmp(entity_group(plan(), a), c"wires".as_ptr().cast_mut()) == 0)
                    {
                        add_grip(
                            &raw mut g,
                            GRIP_ROTATE,
                            v(
                                g.center.x,
                                g.box_.lo.y - 18.0f64 / fmax(0.002f64, tool_zoom()),
                            ),
                        );
                        break 'cycle1;
                    }
                }
                i += 1;
            }
        }
        add_grip(&raw mut g, GRIP_MOVE, g.center);
        if !get(o, c"curve".as_ptr().cast_mut()).is_null() {
            let mut curve: CurveChain = CurveChain::default();
            if (curve_chain(plan(), o, &raw mut curve) as i32) != 0 && curve.count == n {
                let mut whole: bool = true;
                {
                    let mut i: i32 = 0;
                    while i < n {
                        if !selected(curve.parts[i as usize]) {
                            whole = false;
                        }
                        i += 1;
                    }
                }
                if whole {
                    add_grip(&raw mut g, GRIP_CURVE_A, curve.points[0]);
                    add_grip(&raw mut g, GRIP_CURVE_B, curve.points[n as usize]);
                }
            }
        }
    } else if solar_source(o) == o {
        g.center = pt(o, c"at".as_ptr().cast_mut());
        add_grip(&raw mut g, GRIP_MOVE, g.center);
        add_grip(&raw mut g, 1, solar_head(o));
    } else if !get(o, c"position".as_ptr().cast_mut()).is_null()
        && !get(o, c"target".as_ptr().cast_mut()).is_null()
    {
        let s: *mut Json = get(o, c"section".as_ptr().cast_mut());
        if !s.is_null() {
            g.center = mul(
                add(
                    pt(s, c"a".as_ptr().cast_mut()),
                    pt(s, c"b".as_ptr().cast_mut()),
                ),
                0.5f64,
            );
            add_grip(&raw mut g, GRIP_MOVE, g.center);
            if is(
                o,
                c"view".as_ptr().cast_mut(),
                c"section".as_ptr().cast_mut(),
            ) {
                add_grip(&raw mut g, 1, pt(s, c"a".as_ptr().cast_mut()));
                add_grip(&raw mut g, 2, pt(s, c"b".as_ptr().cast_mut()));
            }
        } else if is(
            o,
            c"view".as_ptr().cast_mut(),
            c"camera".as_ptr().cast_mut(),
        ) {
            let a: V = camera_xz(o, c"position".as_ptr().cast_mut());
            let b: V = camera_xz(o, c"target".as_ptr().cast_mut());
            let u: V = unit(sub(b, a));
            g.center = a;
            let mut reach: f64 = 30.0f64 * camera_scale();
            if (fabs(reach - dist(a, b)) * tool_zoom() < ((2 * handle_radius() + 8) as f64)) {
                reach += 18.0f64 / fmax(0.01f64, tool_zoom());
            }
            add_grip(&raw mut g, GRIP_ROTATE, add(a, mul(u, reach)));
            add_grip(&raw mut g, 2, b);
            add_grip(&raw mut g, GRIP_MOVE, a);
        }
    } else if movable_note(o) {
        g.center = pt(o, c"at".as_ptr().cast_mut());
        if is(o, c"kind".as_ptr().cast_mut(), c"north".as_ptr().cast_mut()) {
            let pointer: V = rotate(
                v(
                    0.0f64,
                    (-0.66f64) * number(o, c"size".as_ptr().cast_mut(), 48.0f64),
                ),
                (num(settings(plan()), c"northAngle".as_ptr().cast_mut()) * 3.141592653589793f64)
                    / 180.0f64,
            );
            add_grip(&raw mut g, GRIP_ROTATE, add(g.center, pointer));
        } else if (is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"callout".as_ptr().cast_mut(),
        ) as i32)
            != 0
            || (is(o, c"kind".as_ptr().cast_mut(), c"note".as_ptr().cast_mut()) as i32) != 0
        {
            add_grip(&raw mut g, GRIP_NOTE_TIP, pt(o, c"tip".as_ptr().cast_mut()));
        } else if is(o, c"kind".as_ptr().cast_mut(), c"text".as_ptr().cast_mut()) {
            g.leaders = get(o, c"leaders".as_ptr().cast_mut());
            if (flag(o, c"rich".as_ptr().cast_mut()) as i32) != 0
                && !get(o, c"width".as_ptr().cast_mut()).is_null()
            {
                let b = NoteLayout::new(
                    PlanRef::from_raw(app().lib.get().data),
                    PlanRef::from_raw(plan()),
                    PlanRef::from_raw(o),
                );
                add_grip(
                    &raw mut g,
                    GRIP_NOTE_WIDTH,
                    b.location(b.left + b.width, b.height * 0.5),
                );
            }
        }
    } else if ((is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"circle".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"ellipse".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (is(o, c"kind".as_ptr().cast_mut(), c"point".as_ptr().cast_mut()) as i32) != 0)
        && (cad_selected(o) as i32) != 0
    {
        g.center = xy(at(get(o, c"pts".as_ptr().cast_mut()), 0));
        add_grip(&raw mut g, GRIP_MOVE, g.center);
        if is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"circle".as_ptr().cast_mut(),
        ) {
            add_grip(
                &raw mut g,
                GRIP_EDGE,
                add(g.center, v(num(o, c"r".as_ptr().cast_mut()), 0.0f64)),
            );
        } else if is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"ellipse".as_ptr().cast_mut(),
        ) {
            let angle: f64 = num(o, c"rot".as_ptr().cast_mut());
            add_grip(
                &raw mut g,
                GRIP_EDGE,
                add(
                    g.center,
                    rotate(v(num(o, c"rx".as_ptr().cast_mut()), 0.0f64), angle),
                ),
            );
            add_grip(
                &raw mut g,
                GRIP_EDGE + 1,
                add(
                    g.center,
                    rotate(v(0.0f64, num(o, c"ry".as_ptr().cast_mut())), angle),
                ),
            );
            add_grip(
                &raw mut g,
                GRIP_ROTATE,
                add(
                    g.center,
                    rotate(
                        v(
                            0.0f64,
                            (-num(o, c"ry".as_ptr().cast_mut()))
                                - 18.0f64 / fmax(0.002f64, tool_zoom()),
                        ),
                        angle,
                    ),
                ),
            );
        }
    } else if !get(o, c"src".as_ptr().cast_mut()).is_null() && !cad_source_data(plan(), o).is_null()
    {
        let mut q: [V; 4] = [V::default(); 4];
        if import_outline(plan(), o, &raw mut q as *mut V) {
            g.center = mul(add(q[0], q[2]), 0.5f64);
            add_grip(&raw mut g, GRIP_MOVE, g.center);
            let edge: V = mul(add(q[0], q[1]), 0.5f64);
            let out: V = rotate(
                v(
                    0.0f64,
                    ((if (flag(o, c"mirrorY".as_ptr().cast_mut()) as i32) != 0 {
                        26
                    } else {
                        (-26i32)
                    }) as f64)
                        / fmax(0.02f64, tool_zoom()),
                ),
                num(o, c"rotation".as_ptr().cast_mut()),
            );
            add_grip(&raw mut g, GRIP_ROTATE, add(edge, out));
            if dist(q[2], q[0]) > 0.001f64 {
                add_grip(&raw mut g, GRIP_EDGE, q[2]);
            }
        }
    } else if !get(o, c"def".as_ptr().cast_mut()).is_null()
        && !get(o, c"at".as_ptr().cast_mut()).is_null()
        && strcmp(entity_group(plan(), o), c"cadBlocks".as_ptr().cast_mut()) == 0
    {
        g.center = pt(o, c"at".as_ptr().cast_mut());
        add_grip(&raw mut g, GRIP_MOVE, g.center);
        if let Some(q) = block_outline(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(o),
        ) {
            let edge: V = mul(add(q[0], q[1]), 0.5f64);
            let outward: V = rotate(
                v(
                    0.0f64,
                    copysign(
                        (-18i32 as f64) / fmax(0.002f64, tool_zoom()),
                        -number(o, c"sy".as_ptr().cast_mut(), 1.0f64),
                    ),
                ),
                num(o, c"angle".as_ptr().cast_mut()),
            );
            add_grip(&raw mut g, GRIP_ROTATE, add(edge, outward));
        }
    } else if count(get(o, c"gates".as_ptr().cast_mut())) != 0
        && !get(o, c"pts".as_ptr().cast_mut()).is_null()
        && strcmp(entity_group(plan(), o), c"fences".as_ptr().cast_mut()) == 0
    {
        g.fence = o;
    } else if o == get(plan(), c"terrain".as_ptr().cast_mut()) {
        if !get(o, c"refPoint".as_ptr().cast_mut()).is_null()
            && !flag(o, c"cleared".as_ptr().cast_mut())
        {
            add_grip(
                &raw mut g,
                GRIP_SITE_REFERENCE,
                pt(o, c"refPoint".as_ptr().cast_mut()),
            );
        }
    } else if !get(o, c"c".as_ptr().cast_mut()).is_null()
        && !get(o, c"r".as_ptr().cast_mut()).is_null()
        && strcmp(entity_group(plan(), o), c"modifiers".as_ptr().cast_mut()) == 0
    {
        g.center = pt(o, c"c".as_ptr().cast_mut());
        add_grip(
            &raw mut g,
            GRIP_SITE_RADIUS,
            add(g.center, v(num(o, c"r".as_ptr().cast_mut()), 0.0f64)),
        );
    } else if !get(o, c"from".as_ptr().cast_mut()).is_null()
        && !get(o, c"to".as_ptr().cast_mut()).is_null()
        && strcmp(entity_group(plan(), o), c"wires".as_ptr().cast_mut()) == 0
    {
        if !item_locked(o) {
            if let Some(shape) = WireShape::read(
                PlanRef::from_raw(scene_library().data),
                PlanRef::from_raw(plan()),
                PlanRef::from_raw(o),
            ) {
                g.center = shape.midpoint();
                add_grip(&mut g, GRIP_MOVE, g.center);
            }
        }
    } else if !get(o, c"type".as_ptr().cast_mut()).is_null()
        && find_id(get(plan(), c"stairs".as_ptr().cast_mut()), id(o)) == o
    {
        stair_grips(&raw mut g, o);
    } else if !get(o, c"catalogId".as_ptr().cast_mut()).is_null()
        && !get(o, c"x".as_ptr().cast_mut()).is_null()
    {
        let mut corners: [V; 4] = [V::default(); 4];
        let u: V = rotate(v(1.0f64, 0.0f64), num(o, c"rotation".as_ptr().cast_mut()));
        let d: V = perp(u);
        let w: f64 = num(o, c"width".as_ptr().cast_mut());
        let depth: f64 = num(o, c"depth".as_ptr().cast_mut());
        g.center = xy(o);
        footprint(
            g.center,
            num(o, c"rotation".as_ptr().cast_mut()),
            w,
            depth,
            &raw mut corners as *mut V,
        );
        let electrical: bool = (device_meta(o) != (null_mut::<c_void>() as *mut Json));
        let connect: bool = device_connectable(o);
        let wall: bool = (electrical as i32) != 0
            && (is(
                device_meta(o),
                c"mount".as_ptr().cast_mut(),
                c"wall".as_ptr().cast_mut(),
            ) as i32)
                != 0;
        if (connect as i32) != 0 && !layer_locked(c"electrical-wiring".as_ptr().cast_mut()) {
            let pad: f64 = 14.0f64 / fmax(0.05f64, tool_zoom());
            let pos: V = if (wall as i32) != 0 {
                add(device_anchor(o), mul(d, 5.0f64 + pad))
            } else {
                add(g.center, mul(d, fmax(w, depth) * 0.5f64 + 4.0f64 + pad))
            };
            add_grip(&raw mut g, GRIP_CONNECT, pos);
        }
        if wall {
            return g;
        }
        add_grip(
            &raw mut g,
            GRIP_ROTATE,
            add(
                g.center,
                mul(
                    d,
                    ((if (connect as i32) != 0 { (-1i32) } else { 1 }) as f64)
                        * (depth / 2.0f64 + 6.0f64 + 18.0f64 / fmax(0.05f64, tool_zoom())),
                ),
            ),
        );
        if ((electrical as i32) != 0 && fmax(w, depth) < 20.0f64) {
            return g;
        }
        add_grip(&raw mut g, GRIP_MOVE, g.center);
        {
            let mut i: i32 = 0;
            while i < 4 {
                add_grip(&raw mut g, GRIP_CORNER + i, corners[i as usize]);
                i += 1;
            }
        }
        {
            let mut i: i32 = 0;
            while i < 4 {
                add_grip(
                    &raw mut g,
                    GRIP_EDGE + i,
                    mul(
                        add(corners[i as usize], corners[((i + 1) % 4) as usize]),
                        0.5f64,
                    ),
                );
                i += 1;
            }
        }
    } else if !get(o, c"wallId".as_ptr().cast_mut()).is_null()
        && !get(o, c"width".as_ptr().cast_mut()).is_null()
        && !get(o, c"offset".as_ptr().cast_mut()).is_null()
        && get(o, c"at".as_ptr().cast_mut()).is_null()
    {
        let w: *mut Json = host(plan(), o);
        if w.is_null() {
            return g;
        }
        let u: V = unit(vec(w));
        let mut swing: V = V::default();
        let width: f64 = num(o, c"width".as_ptr().cast_mut());
        g.center = along(w, num(o, c"offset".as_ptr().cast_mut()));
        add_grip(&raw mut g, GRIP_MOVE, g.center);
        if swing_grip(o, w, &raw mut swing) {
            add_grip(&raw mut g, GRIP_SWING, swing);
        }
        if get(o, c"mulled".as_ptr().cast_mut()).is_null() {
            add_grip(
                &raw mut g,
                GRIP_JAMB_A,
                sub(g.center, mul(u, 0.5f64 * width)),
            );
            add_grip(
                &raw mut g,
                GRIP_JAMB_B,
                add(g.center, mul(u, 0.5f64 * width)),
            );
        }
    } else if !get(o, c"a".as_ptr().cast_mut()).is_null()
        && !get(o, c"b".as_ptr().cast_mut()).is_null()
        && get(o, c"offset".as_ptr().cast_mut()).is_null()
    {
        g.center = mul(
            add(
                pt(o, c"a".as_ptr().cast_mut()),
                pt(o, c"b".as_ptr().cast_mut()),
            ),
            0.5f64,
        );
        if !get(o, c"thickness".as_ptr().cast_mut()).is_null()
            && find_id(get(plan(), c"walls".as_ptr().cast_mut()), id(o)) == o
        {
            add_grip(
                &raw mut g,
                GRIP_ROTATE,
                rotate_grip(
                    PlanRef::from_raw(plan()),
                    PlanRef::from_raw(app().prefs.get()),
                    PlanRef::from_raw(o),
                    g.center,
                    tool_zoom(),
                ),
            );
        }
        add_grip(&raw mut g, GRIP_MOVE, g.center);
    }
    return g;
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
struct GripView<'a> {
    grips: &'a PlanGrips,
    leaders: PlanRef<'a>,
    fence: PlanRef<'a>,
}

impl<'a> GripView<'a> {
    /// # Safety
    /// Use a freshly generated record or a native record whose two
    /// optional trees remain readable for this borrow.
    unsafe fn read(grips: &'a PlanGrips) -> Self {
        Self {
            grips,
            leaders: unsafe { PlanRef::from_raw(grips.leaders) },
            fence: unsafe { PlanRef::from_raw(grips.fence) },
        }
    }

    fn hit(&self, q: V, prefs: PlanRef<'_>, zoom: f64) -> i32 {
        let mut best = f64::from(grip_radius(prefs)) + 3.5;
        let leaders = self
            .leaders
            .children()
            .flat_map(|leader| leader.field(c"pts").children());
        for (index, point) in leaders.enumerate() {
            if dist(q, point.xy()) * zoom <= best {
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
/// Call during a mouse event with a freshly generated record. The
/// selection, its nested lists and the editor preferences are live.
pub(crate) unsafe fn handle_at(grips: &PlanGrips, q: V) -> i32 {
    let (view, prefs) = unsafe { (GripView::read(grips), PlanRef::from_raw(app().prefs.get())) };
    let code = view.hit(q, prefs, tool_zoom());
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
    let grips = unsafe { plan_grips() };
    let code = if app().drag.get() != 0 {
        app().handle.get()
    } else {
        unsafe { handle_at(&grips, q) }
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
        unsafe { PlanRef::from_raw(app().sel.get()) }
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
        grips: &grips,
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

#[no_mangle]
pub unsafe extern "C" fn snap_rotation(angle: f64, ctrl: bool, shift: bool) -> f64 {
    if (ctrl as i32) != 0
        || (!shift && !option(app().prefs.get(), c"angleSnaps".as_ptr().cast_mut(), true))
    {
        return remainder(angle, 2.0f64 * 3.141592653589793f64);
    }
    let step: f64 = ((if (shift as i32) != 0 {
        45.0f64
    } else {
        clamp(
            number(app().prefs.get(), c"angleStep".as_ptr().cast_mut(), 15.0f64),
            0.01f64,
            180.0f64,
        )
    }) * 3.141592653589793f64)
        / 180.0f64;
    return remainder(
        floor(angle / step + 0.5f64) * step,
        2.0f64 * 3.141592653589793f64,
    );
}

#[no_mangle]
pub unsafe extern "C" fn grip_angle(center: V, start: V, dest: V, ctrl: bool, shift: bool) -> f64 {
    let a: V = sub(start, center);
    let b: V = sub(dest, center);
    if length(a) < 1e-08f64 || length(b) < 1e-08f64 {
        return 0.0f64;
    }
    return snap_rotation(atan2(cross(a, b), dot(a, b)), ctrl, shift);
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

#[no_mangle]
pub unsafe extern "C" fn drag_shape(
    o: *mut Json,
    grip: i32,
    dest: V,
    ctrl: bool,
    shift: bool,
) -> bool {
    if (o.is_null() || !(fpclassify(2, 1, -1i32, -2i32, 0, (dest.x + dest.y) as f64) <= 0)) {
        return false;
    }
    if !get(o, c"src".as_ptr().cast_mut()).is_null() && !cad_source_data(plan(), o).is_null() {
        return resize_import(o, grip, app().start.get(), dest, shift);
    }
    if grip == GRIP_ROTATE
        && !get(o, c"def".as_ptr().cast_mut()).is_null()
        && !get(o, c"at".as_ptr().cast_mut()).is_null()
    {
        let angle: f64 = grip_angle(
            pt(o, c"at".as_ptr().cast_mut()),
            app().start.get(),
            dest,
            ctrl,
            shift,
        );
        setnum(
            o,
            c"angle".as_ptr().cast_mut(),
            remainder(
                num(o, c"angle".as_ptr().cast_mut()) + angle,
                2.0f64 * 3.141592653589793f64,
            ),
        );
        return true;
    }
    if grip == GRIP_SITE_REFERENCE && !get(o, c"refPoint".as_ptr().cast_mut()).is_null() {
        setpt(o, c"refPoint".as_ptr().cast_mut(), dest);
        return true;
    }
    if grip == GRIP_SITE_GATE {
        let radius = gate_radius(PlanRef::from_raw(app().prefs.get()), tool_zoom());
        return relocate_gate(PlanEdit::from_raw(o), app().start.get(), dest, radius).is_some();
    }
    if grip == GRIP_SITE_RADIUS
        && !get(o, c"c".as_ptr().cast_mut()).is_null()
        && !get(o, c"r".as_ptr().cast_mut()).is_null()
    {
        setnum(
            o,
            c"r".as_ptr().cast_mut(),
            clamp(
                round(dist(dest, pt(o, c"c".as_ptr().cast_mut()))),
                6.0f64,
                1000000.0f64,
            ),
        );
        return true;
    }
    if !get(o, c"type".as_ptr().cast_mut()).is_null()
        && !find_id(get(plan(), c"stairs".as_ptr().cast_mut()), id(o)).is_null()
    {
        return drag_stair(o, grip, dest, ctrl, shift);
    }
    if grip == GRIP_SWING || grip == GRIP_JAMB_A || grip == GRIP_JAMB_B {
        let w: *mut Json = host(plan(), o);
        if w.is_null() {
            return false;
        }
        if grip != GRIP_SWING {
            let Some((offset, width)) = (unsafe {
                resized_jamb(
                    PlanRef::from_raw(plan()),
                    PlanRef::from_raw(o),
                    PlanRef::from_raw(w),
                    grip,
                    dest,
                )
            }) else {
                return false;
            };
            let mut opening = unsafe { PlanEdit::from_raw(o) };
            opening.set_number(c"offset", offset);
            opening.set_number(c"width", width);
            return true;
        }
        let swing = unsafe {
            DoorSwing::read(
                OpeningRules::new(
                    PlanRef::from_raw(scene_library().data),
                    PlanRef::from_raw(plan()),
                ),
                PlanRef::from_raw(o),
                PlanRef::from_raw(w),
            )
        };
        return swing.is_some_and(|s| s.drag(unsafe { PlanEdit::from_raw(o) }, dest));
    }
    if get(o, c"catalogId".as_ptr().cast_mut()).is_null()
        || get(o, c"x".as_ptr().cast_mut()).is_null()
    {
        return false;
    }
    if grip == GRIP_ROTATE {
        let dir: V = sub(dest, xy(o));
        if length(dir) < 1e-08f64 {
            return false;
        }
        let angle: f64 = atan2(dir.y, dir.x)
            + (if (device_connectable(o) as i32) != 0 {
                (3.141592653589793f64 / 2.0f64)
            } else {
                ((-3.141592653589793f64) / 2.0f64)
            });
        setnum(
            o,
            c"rotation".as_ptr().cast_mut(),
            snap_rotation(angle, ctrl, shift),
        );
        return true;
    }
    if grip < GRIP_CORNER || grip >= GRIP_END {
        return false;
    }
    let mut signs: [[i32; 2]; 8] = [
        [-1i32, -1i32],
        [1, -1i32],
        [1, 1],
        [-1i32, 1],
        [0, -1i32],
        [1, 0],
        [0, 1],
        [-1i32, 0],
    ];
    let sx: i32 = *((&raw mut signs as *mut [i32; 2]).offset((grip - GRIP_CORNER) as isize)
        as *mut i32)
        .offset(0isize);
    let sy: i32 = *((&raw mut signs as *mut [i32; 2]).offset((grip - GRIP_CORNER) as isize)
        as *mut i32)
        .offset(1isize);
    let u: V = rotate(v(1.0f64, 0.0f64), num(o, c"rotation".as_ptr().cast_mut()));
    let d: V = perp(u);
    let mut w: f64 = num(o, c"width".as_ptr().cast_mut());
    let mut h: f64 = num(o, c"depth".as_ptr().cast_mut());
    let fixed: V = sub(
        xy(o),
        add(
            mul(u, (sx as f64) * w * 0.5f64),
            mul(d, (sy as f64) * h * 0.5f64),
        ),
    );
    let delta: V = sub(dest, fixed);
    let options: *mut Json = get(settings(plan()), c"cabinets".as_ptr().cast_mut());
    let stepped: bool = grip >= GRIP_EDGE
        && !cabinet_type(o).is_null()
        && (flag(options, c"useResizeIncrement".as_ptr().cast_mut()) as i32) != 0;
    let step: f64 = if (stepped as i32) != 0 {
        clamp(
            number(options, c"resizeIncrement".as_ptr().cast_mut(), 3.0f64),
            0.0625f64,
            120.0f64,
        )
    } else {
        1.0f64
    };
    let min_width: f64 = if (stepped as i32) != 0 {
        fmax(
            step,
            clamp(
                number(options, c"minWidth".as_ptr().cast_mut(), 9.0f64),
                0.0625f64,
                120.0f64,
            ),
        )
    } else {
        1.0f64
    };
    if sx != 0 {
        w = clamp(
            floor(((sx as f64) * dot(delta, u)) / step + 0.5f64) * step,
            min_width,
            100000.0f64,
        );
    }
    if sy != 0 {
        h = clamp(
            floor(((sy as f64) * dot(delta, d)) / step + 0.5f64) * step,
            step,
            100000.0f64,
        );
    }
    setnum(o, c"width".as_ptr().cast_mut(), w);
    setnum(o, c"depth".as_ptr().cast_mut(), h);
    setxy(
        o,
        add(
            fixed,
            add(
                mul(u, (sx as f64) * w * 0.5f64),
                mul(d, (sy as f64) * h * 0.5f64),
            ),
        ),
    );
    return true;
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
