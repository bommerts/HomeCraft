use crate::gl::{self, fixed::*};
use crate::*;
use std::cell::RefCell;
use std::ffi::{CStr, CString};
use std::rc::Rc;

// Signed spacing in inches gives hatch direction. Concrete and block use both directions.
pub(crate) fn layer_hatching(material: &CStr) -> f64 {
    let key = material.to_bytes();
    if key.starts_with(b"block") || key.starts_with(b"concrete") {
        3.0
    } else if key.starts_with(b"brick") {
        1.5
    } else if key.starts_with(b"stone") || key == b"flagstone" {
        -2.25
    } else {
        0.0
    }
}

/// # Safety
/// A non-null name must be terminated and readable for the call.
#[no_mangle]
pub unsafe extern "C" fn wall_layer_hatch(material: *mut i8) -> f64 {
    if material.is_null() {
        return 0.0;
    }
    layer_hatching(unsafe { CStr::from_ptr(material) })
}

pub(crate) fn wall_width(t: PlanRef<'_>) -> f64 {
    t.field(c"layers")
        .children()
        .fold(0.0, |width, layer| width + layer.num(c"thickness"))
}

/// # Safety
/// A non-null wall type must remain readable during the calculation.
#[no_mangle]
pub unsafe extern "C" fn type_width(t: *mut Json) -> f64 {
    wall_width(unsafe { PlanRef::from_raw(t) })
}

#[no_mangle]
pub unsafe extern "C" fn wall_top(w: *mut Json, distance: f64) -> f64 {
    wall_height_at(PlanRef::from_raw(w), distance)
}

pub(crate) fn wall_height_at(w: PlanRef<'_>, distance: f64) -> f64 {
    let start: f64 = w.num(c"height");
    let end: f64 = w.number(c"heightB", start);
    return start
        + (end - start)
            * clamp(
                distance / fmax(0.001f64, length(w.direction())),
                0.0f64,
                1.0f64,
            );
}

unsafe fn wall_default(p: *mut Json, interior: bool) -> *mut Json {
    let types: *mut Json = get(p, c"wallTypes".as_ptr().cast_mut());
    let s: *mut Json = settings(p);
    let key: *mut i8 = if (interior as i32) != 0 {
        c"interiorWallType".as_ptr().cast_mut()
    } else {
        c"exteriorWallType".as_ptr().cast_mut()
    };
    let mut base: *mut Json = find_id(types, text(s, key));
    if base.is_null() {
        base = find_id(
            types,
            if (interior as i32) != 0 {
                c"interior-4".as_ptr().cast_mut()
            } else {
                c"siding-6".as_ptr().cast_mut()
            },
        );
    }
    if base.is_null() {
        {
            let mut i: i32 = 0;
            'cycle1: while i < count(types) {
                {
                    if (is(
                        at(types, i),
                        c"use".as_ptr().cast_mut(),
                        if (interior as i32) != 0 {
                            c"interior".as_ptr().cast_mut()
                        } else {
                            c"exterior".as_ptr().cast_mut()
                        },
                    ) as i32)
                        != 0
                        || (*text(at(types, i), c"use".as_ptr().cast_mut())) == 0
                        || (is(
                            at(types, i),
                            c"use".as_ptr().cast_mut(),
                            c"other".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                    {
                        base = at(types, i);
                        break 'cycle1;
                    }
                }
                i += 1;
            }
        }
    }
    if base.is_null() {
        base = at(types, 0);
    }
    if !base.is_null() && !is(s, key, id(base)) {
        setstr(s, key, id(base));
    }
    return base;
}

fn normalize_curve(mut wall: PlanEdit<'_>) {
    let item = wall.view();
    let curve = item.field(c"curve");
    if curve.is_null() {
        return;
    }
    let center = v(curve.number(c"cx", f64::NAN), curve.number(c"cy", f64::NAN));
    let radius = curve.num(c"r");
    if curve.id().is_empty()
        || radius <= 0.
        || !(center.x + center.y).is_finite()
        || fabs(dist(item.point(c"a"), center) - radius) >= 0.75
        || fabs(dist(item.point(c"b"), center) - radius) >= 0.75
    {
        wall.unset(c"curve");
    } else if curve.has(c"facet") && curve.num(c"facet") <= 0. {
        wall.field(c"curve").unset(c"facet");
    }
}

const MAX_CURVE_SEGMENTS: usize = 360;

#[derive(Clone, Copy)]
pub(crate) struct CurveSegment {
    pub(crate) row: i32,
    pub(crate) reverse: bool,
}

/// Saved facets can appear in any order and either direction. The positions
/// here are valid for this version of the wall list. No wall pointer is kept.
#[derive(Default)]
pub(crate) struct WallChain {
    pub(crate) center: V,
    pub(crate) sweep: f64,
    radius: f64,
    pub(crate) points: Vec<V>,
    pub(crate) parts: Vec<CurveSegment>,
}

impl WallChain {
    /// Preserve the native partial result for a disconnected curve, but
    /// only expose completed walks to the editor.
    fn trace(walls: PlanRef<'_>, wall: PlanRef<'_>) -> (Self, bool) {
        let curve = wall.field(c"curve");
        if curve.id().is_empty() {
            return (Self::default(), false);
        }
        let pieces: Vec<_> = walls
            .children()
            .enumerate()
            .filter(|(_, other)| {
                other.is(c"levelId", wall.text(c"levelId"))
                    && other.field(c"curve").is(c"id", curve.id())
            })
            .take(MAX_CURVE_SEGMENTS + 1)
            .map(|(row, other)| (row as i32, [other.point(c"a"), other.point(c"b")]))
            .collect();
        let n = pieces.len();
        if !(1..=MAX_CURVE_SEGMENTS).contains(&n) {
            return (Self::default(), false);
        }
        let touches = |q: V, ends: &[V; 2]| ends.iter().any(|&p| dist(q, p) < 0.01);
        let mut cursor = pieces[0].1[0];
        'start: for (row, ends) in &pieces {
            for &q in ends {
                if !pieces
                    .iter()
                    .any(|(other, points)| row != other && touches(q, points))
                {
                    cursor = q;
                    break 'start;
                }
            }
        }
        let center = v(curve.num(c"cx"), curve.num(c"cy"));
        let mut result = Self {
            center,
            radius: curve.num(c"r"),
            sweep: 0.,
            points: Vec::with_capacity(n + 1),
            parts: Vec::with_capacity(n),
        };
        result.points.push(cursor);
        let mut used = [false; MAX_CURVE_SEGMENTS];
        for _ in 0..n {
            let Some((i, &(row, ends))) = pieces
                .iter()
                .enumerate()
                .find(|(i, (_, ends))| !used[*i] && touches(cursor, ends))
            else {
                return (result, false);
            };
            used[i] = true;
            let reverse = dist(cursor, ends[1]) < 0.01;
            let next = ends[usize::from(!reverse)];
            let x = sub(cursor, center);
            let y = sub(next, center);
            result.sweep += atan2(cross(x, y), dot(x, y));
            result.parts.push(CurveSegment { row, reverse });
            result.points.push(next);
            cursor = next;
        }
        (result, true)
    }

    pub(crate) fn read(walls: PlanRef<'_>, wall: PlanRef<'_>) -> Option<Self> {
        let (chain, complete) = Self::trace(walls, wall);
        complete.then_some(chain)
    }

    pub(crate) fn end(&self, last: bool) -> Option<(i32, i32)> {
        let part = if last {
            self.parts.last()
        } else {
            self.parts.first()
        }?;
        Some((part.row, if last != part.reverse { 2 } else { 1 }))
    }
}

/// # Safety
/// Supply readable trees and room for one native result. Returned wall
/// addresses borrow the drawing and expire on removal or reload.
#[no_mangle]
pub unsafe extern "C" fn curve_chain(p: *mut Json, w: *mut Json, chain: *mut CurveChain) -> bool {
    if chain.is_null() {
        return false;
    }
    let (walls, wall) = unsafe { (PlanRef::from_raw(p).field(c"walls"), PlanRef::from_raw(w)) };
    let (path, complete) = WallChain::trace(walls, wall);
    let mut out = CurveChain {
        center: path.center,
        radius: path.radius,
        sweep: path.sweep,
        ..Default::default()
    };
    if complete {
        out.count = path.parts.len() as i32;
    }
    for (i, part) in path.parts.iter().enumerate() {
        out.parts[i] = walls.at(part.row).as_ptr().cast_mut();
        out.reverse[i] = part.reverse;
    }
    out.points[..path.points.len()].copy_from_slice(&path.points);
    // SAFETY: the input was read before the caller's output is initialized.
    unsafe { chain.write(out) };
    complete
}

#[test]
fn curve_chain_validates_count_connections_and_endpoint_direction() {
    let mut walls=json::Owned::from_bytes(br#"[{"levelId":"f","curve":{"id":"c","r":10},"a":{"x":10},"b":{"y":10}},{"levelId":"f","curve":{"id":"c","r":10},"a":{"x":-10},"b":{"y":10}}]"#).unwrap();
    let trace = |walls: &json::Owned| WallChain::read(walls.view(), walls.view().at(0));
    let chain = trace(&walls).unwrap();
    assert_eq!(chain.end(false), Some((0, 1)));
    assert_eq!(chain.end(true), Some((1, 1)));
    assert!((chain.sweep - std::f64::consts::PI).abs() < 1e-8);
    walls.edit().at(1).set_point(c"b", v(35., 35.));
    assert!(trace(&walls).is_none());
    for _ in 2..=MAX_CURVE_SEGMENTS {
        let next = walls.view().at(0).duplicate().unwrap();
        assert!(walls.edit().append_owned(next));
    }
    assert!(trace(&walls).is_none());
}

#[test]
fn curve_sampling_keeps_endpoints_and_rejects_an_invalid_radius() {
    let a = v(0., 0.);
    let b = v(240., 0.);
    let arc = WallArc::through(a, b, v(120., 120.), 0.5).unwrap();
    assert_eq!(arc.points.len(), 361);
    assert_eq!(arc.band(5.).len(), 722);
    assert_eq!(arc.points.last().unwrap().x, 240.);
    assert!(WallArc::through(a, b, v(80., 0.), 3.).is_none());
    assert!(WallArc::through(a, b, v(80., f64::INFINITY), 3.).is_none());
    assert!(WallArc::through(a, b, v(120., 120.), f64::NAN).is_none());
}

fn layered_wall(wall: PlanRef<'_>) -> bool {
    matches!(
        wall.text(c"kind").to_bytes(),
        b"" | b"wall" | b"interior" | b"exterior"
    )
}

pub(crate) fn wall_has_layers(plan: PlanRef<'_>, wall: PlanRef<'_>) -> bool {
    if [c"a", c"b", c"thickness"]
        .iter()
        .any(|key| wall.field(key).is_null())
        || !wall.field(c"n").is_null()
    {
        return false;
    }
    let kind = wall.text(c"typeId");
    if kind.is_empty() {
        layered_wall(wall)
    } else {
        !plan.field(c"wallTypes").find_id(kind).is_null()
    }
}

/// # Safety
/// Supply null or readable plan and wall nodes for this call.
#[no_mangle]
pub unsafe extern "C" fn has_wall_layers(p: *mut Json, wall: *mut Json) -> bool {
    wall_has_layers(unsafe { PlanRef::from_raw(p) }, unsafe {
        PlanRef::from_raw(wall)
    })
}

unsafe fn clean_types(types: *mut Json) {
    {
        let mut i: i32 = count(types) - 1;
        'cycle1: while i >= 0 {
            {
                let t: *mut Json = at(types, i);
                if (*t).kind != OBJECT {
                    remove_at(types, i);
                    {
                        i -= 1;
                        continue 'cycle1;
                    }
                }
                if (*id(t)) == 0 || find_id(types, id(t)) != t {
                    let mut name: [i8; 64] = [0; 64];
                    let mut k: i32 = i;
                    loop {
                        snprintf(
                            &raw mut name as *mut i8,
                            size_of::<[i8; 64]>(),
                            c"wt-%d".as_ptr().cast_mut(),
                            {
                                k += 1;
                                k
                            },
                        );
                        if find_id(types, &raw mut name as *mut i8).is_null() {
                            break;
                        }
                    }
                    setstr(t, c"id".as_ptr().cast_mut(), &raw mut name as *mut i8);
                }
                if !is(
                    t,
                    c"use".as_ptr().cast_mut(),
                    c"interior".as_ptr().cast_mut(),
                ) && !is(
                    t,
                    c"use".as_ptr().cast_mut(),
                    c"exterior".as_ptr().cast_mut(),
                ) && !is(
                    t,
                    c"use".as_ptr().cast_mut(),
                    c"foundation".as_ptr().cast_mut(),
                ) && !is(
                    t,
                    c"use".as_ptr().cast_mut(),
                    c"railing".as_ptr().cast_mut(),
                ) && !is(t, c"use".as_ptr().cast_mut(), c"other".as_ptr().cast_mut())
                {
                    unset(t, c"use".as_ptr().cast_mut());
                }
                if (*text(t, c"name".as_ptr().cast_mut())) == 0 {
                    setstr(
                        t,
                        c"name".as_ptr().cast_mut(),
                        c"Wall Type".as_ptr().cast_mut(),
                    );
                }
                let mut layers: *mut Json = get(t, c"layers".as_ptr().cast_mut());
                if layers.is_null() || (*layers).kind != ARRAY {
                    layers = put(t, c"layers".as_ptr().cast_mut(), node(ARRAY));
                }
                {
                    let mut j: i32 = count(layers) - 1;
                    while j >= 0 {
                        if (*at(layers, j)).kind != OBJECT {
                            remove_at(layers, j);
                        }
                        j -= 1;
                    }
                }
                if count(layers) == 0 {
                    let l: *mut Json = push(layers, node(OBJECT));
                    setnum(l, c"thickness".as_ptr().cast_mut(), 4.5f64);
                    setstr(l, c"name".as_ptr().cast_mut(), c"Wall".as_ptr().cast_mut());
                }
                {
                    let mut j: i32 = 0;
                    while j < count(layers) {
                        {
                            let l: *mut Json = at(layers, j);
                            if (*text(l, c"name".as_ptr().cast_mut())) == 0 {
                                setstr(
                                    l,
                                    c"name".as_ptr().cast_mut(),
                                    c"Layer".as_ptr().cast_mut(),
                                );
                            }
                            if (*text(l, c"material".as_ptr().cast_mut())) == 0 {
                                setstr(
                                    l,
                                    c"material".as_ptr().cast_mut(),
                                    c"default".as_ptr().cast_mut(),
                                );
                            }
                            if (number(l, c"thickness".as_ptr().cast_mut(), -1i32 as f64) < 0.0f64)
                            {
                                setnum(l, c"thickness".as_ptr().cast_mut(), 0.5f64);
                            }
                            if !is(
                                l,
                                c"role".as_ptr().cast_mut(),
                                c"cladding".as_ptr().cast_mut(),
                            ) && !is(
                                l,
                                c"role".as_ptr().cast_mut(),
                                c"framing".as_ptr().cast_mut(),
                            ) && !is(l, c"role".as_ptr().cast_mut(), c"air".as_ptr().cast_mut())
                            {
                                setstr(
                                    l,
                                    c"role".as_ptr().cast_mut(),
                                    c"standard".as_ptr().cast_mut(),
                                );
                            }
                            if !is(
                                l,
                                c"role".as_ptr().cast_mut(),
                                c"framing".as_ptr().cast_mut(),
                            ) {
                                unset(l, c"stud".as_ptr().cast_mut());
                                unset(l, c"spacing".as_ptr().cast_mut());
                            }
                        }
                        j += 1;
                    }
                }
                let index: f64 = num(t, c"main".as_ptr().cast_mut());
                if (get(t, c"main".as_ptr().cast_mut()).is_null()
                    || index < 0.0f64
                    || index >= (count(layers) as f64)
                    || floor(index) != index)
                {
                    setnum(t, c"main".as_ptr().cast_mut(), 0.0f64);
                }
            }
            i -= 1;
        }
    }
}

unsafe fn indoor(p: *mut Json, faces: *mut Faces, i: i32) -> bool {
    if i < 0 || i >= (*faces).n {
        return false;
    }
    let k: *mut i8 = room_kind(scene_library(), p, (*(*faces).room.offset(i as isize)).tag);
    return !(strcmp(k, c"exterior".as_ptr().cast_mut()) == 0)
        && !(strcmp(k, c"porch".as_ptr().cast_mut()) == 0);
}

unsafe fn wall_position(p: *mut Json, w: *mut Json, faces: *mut Faces, interior: *mut bool) -> i32 {
    let mut longest: f64 = 0.0f64;
    let mut sign: i32 = 0;
    let mut found: bool = false;
    (*interior) = true;
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*faces).edges {
            {
                let e: Stretch = *(*faces).edge.offset(i as isize);
                if e.wall != w {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                found = true;
                let left: bool = indoor(p, faces, e.left);
                let right: bool = indoor(p, faces, e.right);
                if (left as i32) != 0 && (right as i32) != 0 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                (*interior) = false;
                let len: f64 = dist(e.a, e.b);
                if (left as i32) != (right as i32) && len > longest + 1e-09f64 {
                    longest = len;
                    sign = if (left as i32) != 0 { (-1i32) } else { 1 };
                }
            }
            i += 1;
        }
    }
    if !found {
        let middle: V = mul(
            add(
                pt(w, c"a".as_ptr().cast_mut()),
                pt(w, c"b".as_ptr().cast_mut()),
            ),
            0.5f64,
        );
        let side: V = mul(
            perp(unit(vec(w))),
            num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64 + 3.0f64,
        );
        let left: bool = indoor(p, faces, room_at(faces, add(middle, side)));
        let right: bool = indoor(p, faces, room_at(faces, sub(middle, side)));
        (*interior) = (left as i32) != 0 && (right as i32) != 0;
        if (left as i32) != (right as i32) {
            sign = if (left as i32) != 0 { (-1i32) } else { 1 };
        }
    }
    return sign;
}

unsafe fn orient_layers(w: *mut Json, side: i32, interior: bool, fresh: bool) {
    if side != 0 {
        let name: *mut i8 = if side > 0 {
            c"left".as_ptr().cast_mut()
        } else {
            c"right".as_ptr().cast_mut()
        };
        if (fresh as i32) != 0 || !is(w, c"extSide".as_ptr().cast_mut(), name) {
            if side < 0 {
                setbool(w, c"reverseLayers".as_ptr().cast_mut(), true);
            } else {
                unset(w, c"reverseLayers".as_ptr().cast_mut());
            }
            setstr(w, c"extSide".as_ptr().cast_mut(), name);
        }
    } else if interior {
        unset(w, c"extSide".as_ptr().cast_mut());
    }
}

#[no_mangle]
pub unsafe extern "C" fn orient_wall_layers(p: *mut Json, w: *mut Json, faces: *mut Faces) {
    let mut interior: bool = false;
    let side: i32 = wall_position(p, w, faces, &raw mut interior);
    orient_layers(w, side, interior, true);
}

fn valid_alignment(o: PlanRef<'_>) -> bool {
    return (o.is(c"align", c"exterior") as i32) != 0
        || (o.is(c"align", c"interior") as i32) != 0
        || (o.is(c"align", c"center") as i32) != 0
        || (o.is(c"align", c"main-inside") as i32) != 0
        || (o.is(c"align", c"main-outside") as i32) != 0;
}

unsafe fn normalize_wall(
    p: *mut Json,
    w: *mut Json,
    f: *mut Faces,
    outer: *mut Json,
    inner: *mut Json,
    by_location: bool,
) {
    let types: *mut Json = get(p, c"wallTypes".as_ptr().cast_mut());
    let mut type_: *mut Json = find_id(types, text(w, c"typeId".as_ptr().cast_mut()));
    let layered: bool = layered_wall(PlanRef::from_raw(w));
    if !layered {
        unset(w, c"pony".as_ptr().cast_mut());
        if !get(w, c"typeAuto".as_ptr().cast_mut()).is_null()
            || type_.is_null()
            || (is(
                w,
                c"kind".as_ptr().cast_mut(),
                c"divider".as_ptr().cast_mut(),
            ) as i32)
                != 0
            || (is(
                w,
                c"kind".as_ptr().cast_mut(),
                c"slab-footing".as_ptr().cast_mut(),
            ) as i32)
                != 0
            || (is(
                w,
                c"kind".as_ptr().cast_mut(),
                c"railing".as_ptr().cast_mut(),
            ) as i32)
                != 0
            || (is(
                w,
                c"kind".as_ptr().cast_mut(),
                c"deck-railing".as_ptr().cast_mut(),
            ) as i32)
                != 0
        {
            unset(w, c"typeId".as_ptr().cast_mut());
            unset(w, c"typeAuto".as_ptr().cast_mut());
            unset(w, c"extSide".as_ptr().cast_mut());
            return;
        }
    }
    let mut interior: bool = false;
    let side: i32 = wall_position(p, w, f, &raw mut interior);
    let preferred: *mut Json = if (interior as i32) != 0 { inner } else { outer };
    let width: f64 = num(w, c"thickness".as_ptr().cast_mut());
    if (layered as i32) != 0
        && ((type_.is_null() && !get(w, c"typeId".as_ptr().cast_mut()).is_null())
            || (by_location as i32) != 0)
    {
        setstr(
            w,
            c"typeAuto".as_ptr().cast_mut(),
            c"position".as_ptr().cast_mut(),
        );
    }
    if type_.is_null() && get(w, c"typeAuto".as_ptr().cast_mut()).is_null() {
        if fabs(width - type_width(inner)) <= 0.001f64
            && fabs(type_width(outer) - type_width(inner)) > 0.001f64
        {
            setstr(
                w,
                c"typeAuto".as_ptr().cast_mut(),
                c"interior".as_ptr().cast_mut(),
            );
        } else if fabs(width - type_width(outer)) <= 0.001f64
            || fabs(width - type_width(preferred)) <= 0.001f64
        {
            setstr(
                w,
                c"typeAuto".as_ptr().cast_mut(),
                c"position".as_ptr().cast_mut(),
            );
        }
    }
    let mut fresh: bool = type_.is_null();
    if !get(w, c"typeAuto".as_ptr().cast_mut()).is_null() {
        let want: *mut Json = if (is(
            w,
            c"typeAuto".as_ptr().cast_mut(),
            c"interior".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            inner
        } else {
            (if (is(
                w,
                c"typeAuto".as_ptr().cast_mut(),
                c"exterior".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                outer
            } else {
                preferred
            })
        };
        if want != type_ {
            type_ = want;
            fresh = true;
        }
    }
    if type_.is_null() {
        type_ = preferred;
    }
    if !type_.is_null()
        && (!fresh || get(w, c"typeAuto".as_ptr().cast_mut()).is_null())
        && fabs(width - type_width(type_)) > 0.001f64
    {
        let sized: *mut Json = sized_wall_type(p, type_, width);
        if sized.is_null() {
            return;
        }
        type_ = sized;
        unset(w, c"typeAuto".as_ptr().cast_mut());
    }
    if !type_.is_null() {
        if !is(w, c"typeId".as_ptr().cast_mut(), id(type_)) {
            setstr(w, c"typeId".as_ptr().cast_mut(), id(type_));
        }
        let target: f64 = type_width(type_);
        if target > 0.0f64 && fabs(target - width) > 0.001f64 {
            setnum(w, c"thickness".as_ptr().cast_mut(), target);
        }
    }
    orient_layers(w, side, interior, false);
    let pony: *mut Json = get(w, c"pony".as_ptr().cast_mut());
    if !pony.is_null() && (*pony).kind != OBJECT {
        unset(w, c"pony".as_ptr().cast_mut());
    } else if !pony.is_null() {
        if find_id(types, text(pony, c"lowerTypeId".as_ptr().cast_mut())).is_null() {
            setstr(pony, c"lowerTypeId".as_ptr().cast_mut(), id(type_));
        }
        setnum(
            pony,
            c"height".as_ptr().cast_mut(),
            clamp(
                number(pony, c"height".as_ptr().cast_mut(), 36.0f64),
                1.0f64,
                fmax(1.0f64, num(w, c"height".as_ptr().cast_mut()) - 1.0f64),
            ),
        );
        if is(
            pony,
            c"align".as_ptr().cast_mut(),
            c"main".as_ptr().cast_mut(),
        ) {
            setstr(
                pony,
                c"align".as_ptr().cast_mut(),
                c"main-inside".as_ptr().cast_mut(),
            );
        }
        if !flag(pony, c"cap".as_ptr().cast_mut()) {
            unset(pony, c"cap".as_ptr().cast_mut());
        }
        if !valid_alignment(PlanRef::from_raw(pony)) {
            unset(pony, c"align".as_ptr().cast_mut());
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn normalize_wall_types(p: *mut Json, loading: bool, legacy: bool) {
    let mut types: *mut Json = get(p, c"wallTypes".as_ptr().cast_mut());
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let s: *mut Json = settings(p);
    {
        let mut j: i32 = 0;
        while j < count(walls) {
            normalize_curve(PlanEdit::from_raw(walls).at(j));
            j += 1;
        }
    }
    let supplied: bool = !types.is_null() && (*types).kind == ARRAY;
    if (loading as i32) != 0 && !supplied {
        types = null_mut::<Json>();
        {
            let mut i: i32 = 0;
            while i < count(walls) {
                {
                    let w: *mut Json = at(walls, i);
                    if layered_wall(PlanRef::from_raw(w)) {
                        unset(w, c"typeId".as_ptr().cast_mut());
                        unset(w, c"typeAuto".as_ptr().cast_mut());
                    }
                }
                i += 1;
            }
        }
    }
    if loading {
        let builtin: *mut Json = get(
            get(
                find_id(
                    get(scene_library().data, c"templates".as_ptr().cast_mut()),
                    c"blank".as_ptr().cast_mut(),
                ),
                c"plan".as_ptr().cast_mut(),
            ),
            c"wallTypes".as_ptr().cast_mut(),
        );
        if supplied {
            clean_types(types);
        }
        if (!supplied || count(types) == 0) && count(builtin) != 0 {
            types = put(p, c"wallTypes".as_ptr().cast_mut(), copy(builtin));
        }
        let glass: *mut Json = find_id(builtin, c"glass-wall".as_ptr().cast_mut());
        if !glass.is_null()
            && count(types) != 0
            && find_id(types, c"glass-wall".as_ptr().cast_mut()).is_null()
        {
            push(types, copy(glass));
        }
    }
    if types.is_null() || (*types).kind != ARRAY || count(types) == 0 {
        return;
    }
    let outer: *mut Json = wall_default(p, false);
    let inner: *mut Json = wall_default(p, true);
    if outer.is_null() || inner.is_null() {
        return;
    }
    if type_width(outer) > 0.001f64 {
        setnum(
            s,
            c"exteriorWallThickness".as_ptr().cast_mut(),
            type_width(outer),
        );
    }
    if type_width(inner) > 0.001f64 {
        setnum(
            s,
            c"interiorWallThickness".as_ptr().cast_mut(),
            type_width(inner),
        );
    }
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    {
        let mut k: i32 = 0;
        while k < count(levels) {
            {
                let level: *mut i8 = id(at(levels, k));
                let mut f: Faces = detect(p, level);
                if !f.limited {
                    {
                        let mut i: i32 = 0;
                        while i < count(walls) {
                            {
                                let w: *mut Json = at(walls, i);
                                if is(w, c"levelId".as_ptr().cast_mut(), level) {
                                    normalize_wall(
                                        p,
                                        w,
                                        &raw mut f,
                                        outer,
                                        inner,
                                        (loading as i32) != 0 && !legacy && !supplied,
                                    );
                                }
                            }
                            i += 1;
                        }
                    }
                }
                free_faces(&raw mut f);
            }
            k += 1;
        }
    }
}

fn main_face(type_: PlanRef<'_>, inside_layer: bool) -> f64 {
    let layers: PlanRef<'_> = type_.field(c"layers");
    let stop: i32 = (clamp(type_.num(c"main"), 0.0f64, (layers.count() - 1) as f64) as i32)
        + (inside_layer as i32);
    let mut offset: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        while i < stop {
            offset += fmax(0.0f64, layers.at(i).num(c"thickness"));
            i += 1;
        }
    }
    return offset;
}

/// # Safety
/// All non-null nodes must stay readable for this calculation.
#[no_mangle]
pub unsafe extern "C" fn pony_offset(p: *mut Json, w: *mut Json, lower: *mut Json) -> f64 {
    pony_shift(
        PlanRef::from_raw(p),
        PlanRef::from_raw(w),
        PlanRef::from_raw(lower),
    )
}

pub(crate) fn pony_shift(p: PlanRef<'_>, w: PlanRef<'_>, lower: PlanRef<'_>) -> f64 {
    let width = w.num(c"thickness");
    let size = wall_width(lower);
    if size <= 0.0 {
        return 0.0;
    }
    let upper = p.field(c"wallTypes").find_id(w.text(c"typeId"));
    let align = w.field(c"pony").text(c"align").to_bytes();
    let main_in = matches!(align, b"main-inside" | b"main");
    let main_out = align == b"main-outside";
    let setback = if (main_in || main_out) && !upper.is_null() {
        let full = wall_width(upper);
        main_face(upper, main_in) * (if full > 0.0 { width / full } else { 1.0 })
            - main_face(lower, main_in)
    } else if main_out || align == b"exterior" {
        0.0
    } else if align == b"center" {
        (width - size) * 0.5
    } else {
        width - size
    };
    let offset = (width - size) * 0.5 - setback;
    if w.flag(c"reverseLayers") {
        -offset
    } else {
        offset
    }
}

fn rounded(q: V) -> V {
    return v(
        round(q.x * 1000.0f64) / 1000.0f64,
        round(q.y * 1000.0f64) / 1000.0f64,
    );
}

unsafe fn pony_defaults(p: *mut Json, wall: *mut Json, height: f64, glass: bool) -> *mut Json {
    let s: *mut Json = settings(p);
    let types: *mut Json = get(p, c"wallTypes".as_ptr().cast_mut());
    let mut def: *mut Json = get(s, c"ponyDefaults".as_ptr().cast_mut());
    if def.is_null() {
        def = get(s, c"pony".as_ptr().cast_mut());
    }
    let exterior: bool =
        wall.is_null() || (*text(wall, c"extSide".as_ptr().cast_mut()) as i32) != 0;
    let mut lower: *mut Json = find_id(types, text(def, c"lowerTypeId".as_ptr().cast_mut()));
    if lower.is_null() {
        lower = find_id(types, c"stone-8".as_ptr().cast_mut());
    }
    if lower.is_null() {
        lower = wall_default(p, false);
    }
    if !exterior && !find_id(types, text(wall, c"typeId".as_ptr().cast_mut())).is_null() {
        lower = find_id(types, text(wall, c"typeId".as_ptr().cast_mut()));
    }
    if glass {
        lower = wall_default(p, true);
    }
    let out: *mut Json = node(OBJECT);
    let split: f64 = number(def, c"height".as_ptr().cast_mut(), 36.0f64);
    setnum(
        out,
        c"height".as_ptr().cast_mut(),
        fmin(
            fmax(1.0f64, height - 12.0f64),
            (if ((glass as i32) != 0 || split < 1.0f64) {
                36.0f64
            } else {
                split
            }),
        ),
    );
    setstr(
        out,
        c"lowerTypeId".as_ptr().cast_mut(),
        if !lower.is_null() {
            id(lower)
        } else {
            (if (glass as i32) != 0 {
                c"glass-wall".as_ptr().cast_mut()
            } else {
                c"stone-8".as_ptr().cast_mut()
            })
        },
    );
    let align: *mut i8 = if (glass as i32) != 0 {
        c"center".as_ptr().cast_mut()
    } else {
        (if (valid_alignment(PlanRef::from_raw(def)) as i32) != 0 {
            text(def, c"align".as_ptr().cast_mut())
        } else {
            c"main-inside".as_ptr().cast_mut()
        })
    };
    if !(strcmp(align, c"interior".as_ptr().cast_mut()) == 0) {
        setstr(out, c"align".as_ptr().cast_mut(), align);
    }
    if (glass as i32) != 0
        || ((exterior as i32) != 0 && (option(def, c"cap".as_ptr().cast_mut(), true) as i32) != 0)
    {
        setbool(out, c"cap".as_ptr().cast_mut(), true);
    }
    return out;
}

fn wall_preset_index(tool: i32, variant: i32) -> Option<usize> {
    match variant {
        PONY_WALL | CURVE_PONY => Some(5),
        GLASS_WALL => Some(6),
        GLASS_PONY => Some(7),
        SLAB_FOOTING => Some(8),
        DECK_RAIL => Some(9),
        DRAW_RAILING => Some(10),
        0 | CURVE_EXT..=CURVE_HALF => match tool {
            ROOM => Some(0),
            EXTERIOR..=FOUNDATION => Some((tool - EXTERIOR) as usize),
            _ => None,
        },
        _ => None,
    }
}

fn preset_slot(editor: &App, tool: i32, variant: i32) -> Option<&std::cell::Cell<WallPreset>> {
    editor
        .wall_preset
        .as_array_of_cells()
        .get(wall_preset_index(tool, variant)?)
}

/// # Safety
/// Native callers may access the returned slot only on the editor thread.
/// Do not keep a reference into the slot across callbacks or editor calls.
#[no_mangle]
pub unsafe extern "C" fn wall_preset(tool: i32, variant: i32) -> *mut WallPreset {
    if !editor_available() {
        return null_mut();
    }
    preset_slot(&app(), tool, variant).map_or(null_mut(), std::cell::Cell::as_ptr)
}

/// A tool reads one copy of its settings for both preview and placement.
#[derive(Clone, Copy)]
pub(crate) struct WallTool {
    tool: i32,
    variant: i32,
    pub(crate) preset: Option<WallPreset>,
}

impl WallTool {
    pub(crate) fn read(tool: i32, variant: i32) -> Self {
        Self {
            tool,
            variant,
            preset: if editor_available() {
                preset_slot(&app(), tool, variant).map(std::cell::Cell::get)
            } else {
                None
            },
        }
    }

    pub(crate) fn current() -> Self {
        if !editor_available() {
            return Self::read(0, 0);
        }
        Self::read(app().tool.get(), app().variant.get())
    }

    pub(crate) fn kind(self) -> i32 {
        match self.preset.map(|p| p.kind) {
            Some(kind) if kind != 0 => kind,
            _ if self.tool == ROOM => EXTERIOR,
            _ => self.tool,
        }
    }

    pub(crate) fn height(self, drawing: PlanRef<'_>, level: i32) -> f64 {
        if let Some(p) = self.preset.filter(|p| p.height > 0.) {
            return p.height;
        }
        match self.variant {
            SLAB_FOOTING => drawing.field(c"foundation").number(c"slabEdgeDepth", 20.),
            DECK_RAIL => 36.,
            DRAW_RAILING => drawing
                .settings()
                .field(c"stairs")
                .number(c"railHeight", 36.),
            _ if self.kind() == HALF_WALL => 36.,
            _ => drawing.field(c"levels").at(level).number(c"height", 96.),
        }
    }

    pub(crate) fn width(self, drawing: PlanRef<'_>) -> f64 {
        let foundation = drawing.field(c"foundation");
        match (self.preset, self.variant, self.kind()) {
            (Some(p), _, _) if p.width > 0. => p.width,
            (_, DECK_RAIL | DRAW_RAILING, _) => 3.5,
            (_, SLAB_FOOTING, _) => foundation.number(c"footingWidth", 16.),
            (_, _, DIVIDER) => 0.1,
            (_, _, HALF_WALL) => 4.5,
            (_, _, FOUNDATION) => foundation.number(c"wallThickness", 8.),
            (_, GLASS_WALL | GLASS_PONY, _) => {
                let width = wall_width(drawing.field(c"wallTypes").find_id(c"glass-wall"));
                if width > 0. {
                    width
                } else {
                    0.5
                }
            }
            (_, _, INTERIOR) => drawing.settings().number(c"interiorWallThickness", 4.5),
            _ => drawing.settings().number(c"exteriorWallThickness", 6.),
        }
    }
}

pub(crate) struct WallPresetEdit {
    drawing: DrawingMark,
    active: (i32, i32),
    tool: WallTool,
}

impl WallPresetEdit {
    pub(crate) fn begin(tool: WallTool) -> Option<Self> {
        let drawing = DrawingMark::capture()?;
        Some(Self {
            drawing,
            active: (app().tool.get(), app().variant.get()),
            tool,
        })
    }

    /// A nested command can change the tool, drawing or just the preset.
    /// Compare the original copy before writing to the live slot.
    pub(crate) fn commit(self, next: WallPreset) -> bool {
        if !self.drawing.current() || self.active != (app().tool.get(), app().variant.get()) {
            return false;
        }
        let editor = app();
        let Some(slot) = preset_slot(&editor, self.tool.tool, self.tool.variant) else {
            return false;
        };
        if Some(slot.get()) != self.tool.preset {
            return false;
        }
        slot.set(next);
        true
    }
}

#[no_mangle]
pub extern "C" fn drawing_kind(tool: i32, variant: i32) -> i32 {
    WallTool::read(tool, variant).kind()
}

/// # Safety
/// The active drawing, if present, must be readable during this call.
#[no_mangle]
pub unsafe extern "C" fn drawing_height(tool: i32, variant: i32) -> f64 {
    if !editor_available() {
        return 0.;
    }
    WallTool::read(tool, variant).height(unsafe { PlanRef::from_raw(plan()) }, app().level.get())
}

/// # Safety
/// The active drawing, if present, must be readable during this call.
#[no_mangle]
pub unsafe extern "C" fn drawing_width(tool: i32, variant: i32) -> f64 {
    if !editor_available() {
        return 0.;
    }
    WallTool::read(tool, variant).width(unsafe { PlanRef::from_raw(plan()) })
}

#[test]
fn wall_tools_validate_indices_and_keep_their_own_defaults() {
    for value in [i32::MIN, EXTERIOR - 1, ROOM + 1, i32::MAX] {
        assert_eq!(wall_preset_index(value, 0), None);
        assert_eq!(wall_preset_index(EXTERIOR, value), None);
    }
    assert_eq!(
        wall_preset_index(ROOM, 0),
        wall_preset_index(EXTERIOR, CURVE_EXT)
    );
    assert_eq!(wall_preset_index(FOUNDATION, CURVE_FOUND), Some(4));
    assert_eq!(wall_preset_index(EXTERIOR, CURVE_PONY), Some(5));
    let drawing = json::Owned::empty_object();
    with_test_editor(|| {
        let editor = app();
        let slot = preset_slot(&editor, ROOM, 0).unwrap();
        let original = slot.replace(WallPreset {
            width: 7.,
            height: 109.,
            ..WallPreset::default()
        });
        let snapshot = WallTool::read(EXTERIOR, CURVE_EXT);
        slot.set(WallPreset {
            kind: DIVIDER,
            ..WallPreset::default()
        });
        let room = WallTool::read(ROOM, 0);
        slot.set(original);
        assert_eq!(snapshot.width(drawing.view()), 7.);
        assert_eq!(snapshot.height(drawing.view(), i32::MAX), 109.);
        assert_eq!(room.kind(), DIVIDER);
        assert_eq!(room.width(drawing.view()), 0.1);
        assert_eq!(room.height(drawing.view(), -1), 96.);
    });
}

unsafe fn wall_attributes(
    mut tool: i32,
    variant: i32,
    width: *mut f64,
    kind: *mut *mut i8,
) -> *mut Json {
    let p: *mut Json = plan();
    let s: *mut Json = settings(p);
    let types: *mut Json = get(p, c"wallTypes".as_ptr().cast_mut());
    let glass: bool = variant == GLASS_WALL || variant == GLASS_PONY;
    let selected = WallTool::read(tool, variant);
    let drawing = PlanRef::from_raw(p);
    (*width) = selected.width(drawing);
    let height = selected.height(drawing, app().level.get());
    let preset = selected.preset.unwrap_or_default();
    tool = selected.kind();
    let interior: bool = tool == INTERIOR;
    (*kind) = c"wall".as_ptr().cast_mut();
    let attrs: *mut Json = node(OBJECT);
    if preset.height > 0. {
        setnum(attrs, c"height".as_ptr().cast_mut(), height);
    }
    if variant == SLAB_FOOTING {
        (*kind) = c"slab-footing".as_ptr().cast_mut();
        setnum(attrs, c"height".as_ptr().cast_mut(), height);
        setbool(attrs, c"noRoomDef".as_ptr().cast_mut(), true);
    } else if tool == DIVIDER {
        (*kind) = c"divider".as_ptr().cast_mut();
    } else if tool == HALF_WALL {
        (*kind) = c"railing".as_ptr().cast_mut();
        setnum(attrs, c"height".as_ptr().cast_mut(), height);
        setstr(
            ensure(attrs, c"railing".as_ptr().cast_mut(), OBJECT),
            c"style".as_ptr().cast_mut(),
            c"solid".as_ptr().cast_mut(),
        );
    } else if tool == FOUNDATION {
        (*kind) = c"foundation".as_ptr().cast_mut();
        if !find_id(types, c"foundation-8".as_ptr().cast_mut()).is_null() {
            setstr(
                attrs,
                c"typeId".as_ptr().cast_mut(),
                c"foundation-8".as_ptr().cast_mut(),
            );
        }
    } else {
        let type_id: *mut i8 = if (glass as i32) != 0 {
            c"glass-wall".as_ptr().cast_mut()
        } else {
            text(
                s,
                if (interior as i32) != 0 {
                    c"interiorWallType".as_ptr().cast_mut()
                } else {
                    c"exteriorWallType".as_ptr().cast_mut()
                },
            )
        };
        let mut type_: *mut Json = find_id(types, type_id);
        if !type_.is_null() {
            if preset.width > 0. {
                let fit: *mut Json = sized_wall_type(p, type_, *width);
                if !fit.is_null() {
                    type_ = fit;
                    (*width) = type_width(type_);
                }
            }
            setstr(attrs, c"typeId".as_ptr().cast_mut(), id(type_));
            if !glass && preset.width == 0. {
                setstr(
                    attrs,
                    c"typeAuto".as_ptr().cast_mut(),
                    if (interior as i32) != 0 {
                        c"interior".as_ptr().cast_mut()
                    } else {
                        c"exterior".as_ptr().cast_mut()
                    },
                );
            }
        }
        if variant == PONY_WALL || variant == CURVE_PONY || variant == GLASS_PONY {
            put(
                attrs,
                c"pony".as_ptr().cast_mut(),
                pony_defaults(p, null_mut::<Json>(), height, glass),
            );
        }
    }
    return attrs;
}

/* A point already on a junction stays there. Trim only a short extension
past the inside of a wall, never a free end reached from outside. */

#[no_mangle]
pub unsafe extern "C" fn trim_wall_end(start: V, end: V, width: f64) -> V {
    let walls: *mut Json = get(plan(), c"walls".as_ptr().cast_mut());
    let dir: V = sub(end, start);
    let mut best: V = end;
    let mut nearest: f64 = f64::INFINITY;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(walls) {
            {
                let w: *mut Json = at(walls, i);
                if !here(w) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let a: V = pt(w, c"a".as_ptr().cast_mut());
                let b: V = pt(w, c"b".as_ptr().cast_mut());
                let edge: V = sub(b, a);
                if dist(closest(end, a, b), end) < 0.5f64 {
                    return end;
                }
                let den: f64 = cross(dir, edge);
                if fabs(den) < 1e-09f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let t: f64 = cross(sub(a, start), edge) / den;
                let s: f64 = cross(sub(a, start), dir) / den;
                if t <= 0.0f64 || t >= 1.0f64 || s <= 0.0f64 || s >= 1.0f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let q: V = add(start, mul(dir, t));
                let d: f64 = dist(q, end);
                if d < nearest
                    && d < fmax(
                        1.0f64,
                        fmax(width, num(w, c"thickness".as_ptr().cast_mut())),
                    )
                {
                    best = rounded(q);
                    nearest = d;
                }
            }
            i += 1;
        }
    }
    return best;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct WallSpan {
    pub lo: f64,
    pub hi: f64,
}
fn covers_span(list: &mut [WallSpan], len: f64) -> bool {
    crt_sort(list, |a, b| compare_measure(a.lo, b.lo));
    let mut reach: f64 = 0.;
    for part in list {
        if part.lo > reach + 0.5 {
            break;
        }
        reach = reach.max(part.hi);
    }
    reach >= len - 0.5
}

fn covered_by_walls(walls: PlanRef<'_>, level: &std::ffi::CStr, a: V, b: V, divider: bool) -> bool {
    let len = dist(a, b);
    if len < 1. || walls.count() == 0 {
        return false;
    }
    let dir = unit(sub(b, a));
    let mut spans = Vec::new();
    for wall in walls.children() {
        if !wall.is(c"levelId", level) || (!divider && wall.is(c"kind", c"divider")) {
            continue;
        }
        let x = sub(wall.point(c"a"), a);
        let y = sub(wall.point(c"b"), a);
        if cross(x, dir).abs() >= 0.5 || cross(y, dir).abs() >= 0.5 {
            continue;
        }
        let (u, v) = (dot(x, dir), dot(y, dir));
        let lo = u.min(v).max(0.);
        let hi = u.max(v).min(len);
        if hi - lo >= 1. {
            spans.push(WallSpan { lo, hi });
        }
    }
    covers_span(&mut spans, len)
}

#[no_mangle]
pub unsafe extern "C" fn wall_covered(a: V, b: V, divider: bool) -> bool {
    covered_by_walls(
        PlanRef::from_raw(plan()).field(c"walls"),
        std::ffi::CStr::from_ptr(level_id()),
        a,
        b,
        divider,
    )
}

#[no_mangle]
pub unsafe extern "C" fn draw_wall(a: V, b: V, tool: i32, variant: i32) -> *mut Json {
    let mut width: f64 = 0.0;
    let mut kind: *mut i8 = null_mut::<i8>();
    let attrs: *mut Json = wall_attributes(tool, variant, &raw mut width, &raw mut kind);
    let w: *mut Json = wall_with(plan(), level_id(), a, b, width, kind, attrs);
    drop(attrs);
    return w;
}

pub(crate) struct WallArc {
    pub(crate) center: V,
    pub(crate) sweep: f64,
    pub(crate) points: Vec<V>,
}

impl WallArc {
    fn measure(a: V, b: V, through: V) -> Option<(V, f64)> {
        if dist(a, b) < 1. || fabs(cross(unit(sub(b, a)), sub(through, a))) < 0.5 {
            return None;
        }
        let (center, sweep) = arc_through(a, through, b)?;
        (center.x.is_finite() && center.y.is_finite() && sweep.is_finite())
            .then_some((center, sweep))
    }

    fn sample(a: V, b: V, center: V, sweep: f64, facet: f64) -> Option<Self> {
        let u = sub(a, center);
        if !facet.is_finite() || length(u) > 10_000_000. {
            return None;
        }
        let degrees = fabs(sweep) * 180. / std::f64::consts::PI;
        let count = ceil(degrees / clamp(facet, 0.5, 180.) - 1e-9) as usize;
        let mut n = count.clamp(1, MAX_CURVE_SEGMENTS);
        while n > 1 && 2. * length(u) * sin(fabs(sweep) * 0.5 / n as f64) < 1.002 {
            n -= 1;
        }
        let mut points = Vec::with_capacity(n + 1);
        points.push(a);
        for i in 1..n {
            points.push(rounded(add(center, rotate(u, sweep * i as f64 / n as f64))));
        }
        points.push(b);
        Some(Self {
            center,
            sweep,
            points,
        })
    }

    pub(crate) fn through(a: V, b: V, through: V, facet: f64) -> Option<Self> {
        let (center, sweep) = Self::measure(a, b, through)?;
        Self::sample(a, b, center, sweep, facet)
    }

    pub(crate) fn band(&self, width: f64) -> Vec<V> {
        let half = |p: V| mul(unit(sub(p, self.center)), width / 2.);
        self.points
            .iter()
            .map(|&p| add(p, half(p)))
            .chain(self.points.iter().rev().map(|&p| sub(p, half(p))))
            .collect()
    }
}

/// # Safety
/// The native record provides 361 points and one writable center.
/// A valid center is returned even if the resulting radius is too large.
#[no_mangle]
pub unsafe extern "C" fn arc_points(
    a: V,
    b: V,
    through: V,
    facet: f64,
    points: *mut V,
    center: *mut V,
) -> i32 {
    if points.is_null() || center.is_null() {
        return 0;
    }
    let Some((c, sweep)) = WallArc::measure(a, b, through) else {
        return 0;
    };
    unsafe { center.write(c) };
    let Some(arc) = WallArc::sample(a, b, c, sweep, facet) else {
        return 0;
    };
    // SAFETY: at most 360 segments and their shared endpoint.
    unsafe { points.copy_from_nonoverlapping(arc.points.as_ptr(), arc.points.len()) };
    (arc.points.len() - 1) as i32
}

/// # Safety
/// Run on the editor thread with a live wall list. Selection stores
/// borrowed identities until the next edit or drawing change.
#[no_mangle]
pub unsafe extern "C" fn select_curve(w: *mut Json) {
    if !editor_available() {
        return;
    }
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let walls = drawing.field(c"walls");
    let wall = walls.resolve_child(w);
    let curve = wall.field(c"curve").id();
    if curve.is_empty() {
        return;
    }
    let level = drawing.field(c"levels").at(app().level.get()).id();
    // SAFETY: selection changes do not dispatch or edit any wall.
    unsafe { select_one(w) };
    for row in walls.children() {
        if !row.same_node(wall) && row.is(c"levelId", level) && row.field(c"curve").is(c"id", curve)
        {
            unsafe { toggle_selection(row.as_ptr().cast_mut()) };
        }
    }
}

/// # Safety
/// The editor has exclusive access to the drawing throughout insertion.
#[no_mangle]
pub unsafe extern "C" fn build_curve(a: V, b: V, through: V, facet: f64, variant: i32) -> bool {
    if !editor_available() {
        return false;
    }
    let tool = match variant {
        CURVE_INT => INTERIOR,
        CURVE_FOUND => FOUNDATION,
        CURVE_HALF => HALF_WALL,
        _ => EXTERIOR,
    };
    let Some(arc) =
        WallArc::through(a, b, through, facet).filter(|arc| dist(a, arc.center) <= 100_000.)
    else {
        let straight = unsafe { draw_wall(a, b, tool, variant) };
        if !straight.is_null() {
            unsafe { select_one(straight) };
        }
        return !straight.is_null();
    };
    let mut width = 0.;
    let mut kind = null_mut();
    // SAFETY: the attributes are newly allocated and kind points to static text.
    let Some(mut attrs) =
        (unsafe { json::Owned::take_root(wall_attributes(tool, variant, &mut width, &mut kind)) })
    else {
        return false;
    };
    static SERIAL: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let ticks = GetTickCount64();
    let serial = SERIAL
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        .wrapping_add(1);
    let key = CString::new(format!("curve-{ticks}-{serial}")).expect("decimal values");
    {
        attrs.edit().replace_object(c"curve");
        let mut curve = attrs.edit().into_field(c"curve");
        curve.set_text(c"id", &key);
        curve.set_number(c"cx", arc.center.x);
        curve.set_number(c"cy", arc.center.y);
        curve.set_number(c"r", dist(a, arc.center));
        curve.set_number(c"facet", facet);
    }
    let mut first: *mut Json = null_mut();
    for pair in arc.points.windows(2) {
        // SAFETY: the insertion copies the borrowed attributes, and returns
        // a wall owned by the active plan or null for an invalid segment.
        let w = unsafe {
            wall_with(
                plan(),
                level_id(),
                pair[0],
                pair[1],
                width,
                kind,
                attrs.as_mut_ptr(),
            )
        };
        if w.is_null() {
            return false;
        }
        if first.is_null()
            && unsafe { PlanRef::from_raw(w) }
                .field(c"curve")
                .is(c"id", &key)
        {
            first = w;
        }
    }
    if first.is_null() {
        return false;
    }
    unsafe { select_curve(first) };
    true
}

#[no_mangle]
pub unsafe extern "C" fn build_polygon(center: V, sides: i32, by: *mut i8, size: f64) -> bool {
    if sides < 3 || sides > 64 || size < 1.0f64 || size > 100000.0f64 {
        return false;
    }
    let radius: f64 = if strcmp(by, c"side".as_ptr().cast_mut()) == 0 {
        (size / (2.0f64 * sin(3.141592653589793f64 / (sides as f64))))
    } else {
        (if strcmp(by, c"flat".as_ptr().cast_mut()) == 0 {
            (size / cos(3.141592653589793f64 / (sides as f64)))
        } else {
            size
        })
    };
    let mut q: [V; 64] = [V::default(); 64];
    {
        let mut i: i32 = 0;
        while i < sides {
            q[i as usize] = rounded(add(
                center,
                rotate(
                    v(radius, 0.0f64),
                    3.141592653589793f64 / 2.0f64
                        + 3.141592653589793f64 / (sides as f64)
                        + (2.0f64 * 3.141592653589793f64 * (i as f64)) / (sides as f64),
                ),
            ));
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < sides {
            if draw_wall(q[i as usize], q[((i + 1) % sides) as usize], EXTERIOR, 0).is_null() {
                return false;
            }
            i += 1;
        }
    }
    return true;
}

/* A loose end can meet another loose end, or meet a wall at a T.
Leave already joined endpoints and the centers of openings in place. */

pub(crate) fn wall_joint_at(walls: PlanRef<'_>, w: PlanRef<'_>, p: V) -> bool {
    let level = w.text(c"levelId");
    walls.children().any(|o| {
        !w.same_node(o)
            && o.is(c"levelId", level)
            && dist(p, closest(p, o.point(c"a"), o.point(c"b"))) < 0.5
    })
}

fn carried_on(walls: PlanRef<'_>, w: PlanRef<'_>, q: V) -> bool {
    let other = if dist(q, w.point(c"a")) < 0.01 {
        c"b"
    } else {
        c"a"
    };
    let u = unit(sub(q, w.point(other)));
    walls.children().any(|o| {
        if o.same_node(w) || !o.is(c"levelId", w.text(c"levelId")) {
            return false;
        }
        let a = o.point(c"a");
        let b = o.point(c"b");
        [(a, b), (b, a)].into_iter().any(|(start, end)| {
            if dist(q, start) >= 0.01 {
                return false;
            }
            let d = unit(sub(end, q));
            dot(u, d) > 0.0 && fabs(cross(u, d)) < 0.0001
        })
    })
}

unsafe fn along_wall(walls: *mut Json, wall: *mut Json, q: V) -> bool {
    let a: V = pt(wall, c"a".as_ptr().cast_mut());
    let b: V = pt(wall, c"b".as_ptr().cast_mut());
    if dist(q, a) < 1e-08f64 {
        return carried_on(PlanRef::from_raw(walls), PlanRef::from_raw(wall), a);
    }
    if dist(q, b) < 1e-08f64 {
        return carried_on(PlanRef::from_raw(walls), PlanRef::from_raw(wall), b);
    }
    return true;
}

unsafe fn end_fits(p: *mut Json, w: *mut Json, end: i32, point0: V, apply: bool) -> bool {
    let a: V = if end != 0 {
        pt(w, c"a".as_ptr().cast_mut())
    } else {
        point0
    };
    let b: V = if end != 0 {
        point0
    } else {
        pt(w, c"b".as_ptr().cast_mut())
    };
    let len: f64 = dist(a, b);
    if len < 1.0f64 {
        return false;
    }
    let ops: *mut Json = get(p, c"openings".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(ops) {
            {
                let o: *mut Json = at(ops, i);
                if !is(o, c"wallId".as_ptr().cast_mut(), id(w)) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let offset: f64 = dot(
                    sub(along(w, num(o, c"offset".as_ptr().cast_mut())), a),
                    unit(sub(b, a)),
                );
                let r: f64 = num(o, c"width".as_ptr().cast_mut()) * 0.5f64;
                if offset < r - 0.001f64 || offset + r > len + 0.001f64 {
                    return false;
                }
                if apply {
                    setnum(o, c"offset".as_ptr().cast_mut(), offset);
                }
            }
            i += 1;
        }
    }
    if apply {
        let u: V = unit(sub(b, a));
        let regions: *mut Json = get(p, c"wallRegions".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            'cycle2: while i < count(regions) {
                {
                    let r: *mut Json = at(regions, i);
                    if !is(r, c"wallId".as_ptr().cast_mut(), id(w)) {
                        {
                            i += 1;
                            continue 'cycle2;
                        }
                    }
                    if !flag(r, c"full".as_ptr().cast_mut())
                        || !get(r, c"from".as_ptr().cast_mut()).is_null()
                    {
                        setnum(
                            r,
                            c"s0".as_ptr().cast_mut(),
                            dot(sub(along(w, num(r, c"s0".as_ptr().cast_mut())), a), u),
                        );
                    }
                    if !flag(r, c"full".as_ptr().cast_mut())
                        || !get(r, c"to".as_ptr().cast_mut()).is_null()
                    {
                        setnum(
                            r,
                            c"s1".as_ptr().cast_mut(),
                            dot(sub(along(w, num(r, c"s1".as_ptr().cast_mut())), a), u),
                        );
                    }
                }
                i += 1;
            }
        }
        dim_transfer(p, w, w, a, u);
        setpt(
            w,
            if end != 0 {
                c"b".as_ptr().cast_mut()
            } else {
                c"a".as_ptr().cast_mut()
            },
            point0,
        );
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn repair_connections(p: *mut Json, level: *mut i8, tolerance: f64) -> i32 {
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let joins: *mut Json = node(ARRAY);
    let mut fixed: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(walls) {
            {
                let w: *mut Json = at(walls, i);
                if !is(w, c"levelId".as_ptr().cast_mut(), level)
                    || !get(w, c"curve".as_ptr().cast_mut()).is_null()
                    || (item_locked(w) as i32) != 0
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                {
                    let mut end: i32 = 0;
                    'cycle2: while end < 2 {
                        {
                            let pt0: V = pt(
                                w,
                                if end != 0 {
                                    c"b".as_ptr().cast_mut()
                                } else {
                                    c"a".as_ptr().cast_mut()
                                },
                            );
                            let opposite: V = pt(
                                w,
                                if end != 0 {
                                    c"a".as_ptr().cast_mut()
                                } else {
                                    c"b".as_ptr().cast_mut()
                                },
                            );
                            if wall_joint_at(PlanRef::from_raw(walls), PlanRef::from_raw(w), pt0) {
                                {
                                    end += 1;
                                    continue 'cycle2;
                                }
                            }
                            let reach: f64 =
                                fmax(tolerance, num(w, c"thickness".as_ptr().cast_mut()));
                            let mut best: f64 = reach + 0.0001f64;
                            let mut corner: *mut Json = null_mut::<Json>();
                            let mut other_end: i32 = 0;
                            let mut target: V = pt0;
                            {
                                let mut j: i32 = 0;
                                'cycle3: while j < count(walls) {
                                    {
                                        let o: *mut Json = at(walls, j);
                                        if o == w || !is(o, c"levelId".as_ptr().cast_mut(), level) {
                                            {
                                                j += 1;
                                                continue 'cycle3;
                                            }
                                        }
                                        let a: V = pt(o, c"a".as_ptr().cast_mut());
                                        let b: V = pt(o, c"b".as_ptr().cast_mut());
                                        let mut c: V = closest(pt0, a, b);
                                        if dist(pt0, c) > reach {
                                            {
                                                j += 1;
                                                continue 'cycle3;
                                            }
                                        }
                                        let u: V = vec(w);
                                        let v0: V = vec(o);
                                        let det: f64 = cross(u, v0);
                                        let crosses: bool =
                                            fabs(det) > 0.05f64 * length(u) * length(v0);
                                        let x: V = if (crosses as i32) != 0 {
                                            add(pt0, mul(u, cross(sub(a, pt0), v0) / det))
                                        } else {
                                            c
                                        };
                                        {
                                            let mut k: i32 = 0;
                                            'cycle4: while k < 2 {
                                                {
                                                    let q: V = if k != 0 { b } else { a };
                                                    let d: f64 = dist(pt0, q);
                                                    if d >= best
                                                        || (wall_joint_at(
                                                            PlanRef::from_raw(walls),
                                                            PlanRef::from_raw(o),
                                                            q,
                                                        )
                                                            as i32)
                                                            != 0
                                                    {
                                                        {
                                                            k += 1;
                                                            continue 'cycle4;
                                                        }
                                                    }
                                                    let meet: bool =
                                                        (get(o, c"curve".as_ptr().cast_mut())
                                                            .is_null()
                                                            && (crosses as i32) != 0
                                                            && dist(pt0, x) <= reach
                                                            && dist(q, x) <= reach
                                                            && !item_locked(o));
                                                    let pos: V = if (meet as i32) != 0 {
                                                        rounded(x)
                                                    } else {
                                                        q
                                                    };
                                                    if dist(pos, opposite) < 1.0f64 {
                                                        {
                                                            k += 1;
                                                            continue 'cycle4;
                                                        }
                                                    }
                                                    target = pos;
                                                    corner = (if (meet as i32) != 0 {
                                                        o
                                                    } else {
                                                        null_mut::<Json>()
                                                    });
                                                    other_end = k;
                                                    best = d;
                                                }
                                                k += 1;
                                            }
                                        }
                                        let projected: V = closest(x, a, b);
                                        if ((crosses as i32) != 0
                                            && dist(x, projected) < 0.01f64
                                            && (along_wall(walls, o, projected) as i32) != 0)
                                        {
                                            c = x;
                                        } else if !along_wall(walls, o, c) {
                                            {
                                                j += 1;
                                                continue 'cycle3;
                                            }
                                        }
                                        let d: f64 = dist(pt0, c);
                                        if d < best && dist(c, opposite) >= 1.0f64 {
                                            target = rounded(c);
                                            corner = null_mut::<Json>();
                                            best = d;
                                        }
                                    }
                                    j += 1;
                                }
                            }
                            if dist(target, pt0) < 0.001f64 && corner.is_null() {
                                {
                                    end += 1;
                                    continue 'cycle2;
                                }
                            }
                            if !end_fits(p, w, end, target, false)
                                || (!corner.is_null()
                                    && !end_fits(p, corner, other_end, target, false))
                            {
                                {
                                    end += 1;
                                    continue 'cycle2;
                                }
                            }
                            end_fits(p, w, end, target, true);
                            if !corner.is_null() {
                                end_fits(p, corner, other_end, target, true);
                            }
                            let mark: *mut Json = push(joins, point(target));
                            setstr(mark, c"id".as_ptr().cast_mut(), id(w));
                            fixed += 1;
                        }
                        end += 1;
                    }
                }
            }
            i += 1;
        }
    }
    if option(
        settings(p),
        c"autoMergeCollinearWalls".as_ptr().cast_mut(),
        true,
    ) {
        {
            let mut k: i32 = 0;
            'cycle5: while k < count(joins) {
                {
                    let mark: *mut Json = at(joins, k);
                    let w: *mut Json = find_id(walls, id(mark));
                    if w.is_null() {
                        {
                            k += 1;
                            continue 'cycle5;
                        }
                    }
                    let q: V = xy(mark);
                    {
                        let mut j: i32 = 0;
                        'cycle6: while j < count(walls) {
                            {
                                let other: *mut Json = at(walls, j);
                                if (other != w
                                    && (dist(pt(other, c"a".as_ptr().cast_mut()), q) < 0.01f64
                                        || dist(pt(other, c"b".as_ptr().cast_mut()), q) < 0.01f64)
                                    && !item_locked(other)
                                    && (join_wall(p, w, other) as i32) != 0)
                                {
                                    break 'cycle6;
                                }
                            }
                            j += 1;
                        }
                    }
                }
                k += 1;
            }
        }
    }
    drop(joins);
    return fixed;
}

const DEFAULT_FACE: &CStr = c"stone-ledgestone";

pub(crate) fn region_host<'a>(
    lib: PlanRef<'_>,
    drawing: PlanRef<'a>,
    level: i32,
    p: V,
    zoom: f64,
) -> PlanRef<'a> {
    let floor = drawing.field(c"levels").at(level).id();
    let mut best = PlanRef::empty();
    let mut distance = f64::INFINITY;
    let margin = 4. / fmax(0.01, zoom);
    for wall in drawing.field(c"walls").children() {
        if !wall.is(c"levelId", floor)
            || !is_region_wall(wall)
            || matches!(
                wall.text(c"kind").to_bytes(),
                b"slab-footing" | b"invisible"
            )
            || !item_visible(drawing, c"walls", wall, c"walls", false)
            || group_locked(lib, drawing, c"walls", wall)
        {
            continue;
        }
        let gap = dist(p, closest(p, wall.point(c"a"), wall.point(c"b")));
        if gap < distance && gap <= wall.num(c"thickness") * 0.5 + margin {
            best = wall;
            distance = gap;
        }
    }
    best
}

/// # Safety
/// The editor drawing and catalog must be live. The result is borrowed
/// from the active drawing and expires when the wall changes.
#[no_mangle]
pub unsafe extern "C" fn region_wall_at(p: V) -> *mut Json {
    region_host(
        unsafe { PlanRef::from_raw(app().lib.get().data) },
        unsafe { PlanRef::from_raw(plan()) },
        app().level.get(),
        p,
        tool_zoom(),
    )
    .as_ptr()
    .cast_mut()
}

fn can_cover(lib: PlanRef<'_>, drawing: PlanRef<'_>, wall: PlanRef<'_>) -> bool {
    is_region_wall(wall)
        && !group_locked(lib, drawing, c"walls", wall)
        && !drawing.field(c"layerLocks").flag(c"wall-regions")
}

pub(crate) fn covered_face(
    lib: PlanRef<'_>,
    drawing: PlanRef<'_>,
    wall: PlanRef<'_>,
    a: V,
    b: V,
    full: bool,
) -> Option<json::Owned> {
    if !can_cover(lib, drawing, wall) {
        return None;
    }
    let axis = unit(wall.direction());
    let len = length(wall.direction());
    let origin = wall.point(c"a");
    let x = dot(sub(a, origin), axis);
    let y = dot(sub(b, origin), axis);
    let (start, end) = if full {
        (0., len)
    } else {
        (clamp(fmin(x, y), 0., len), clamp(fmax(x, y), 0., len))
    };
    if end - start < 0.1 {
        return None;
    }
    let side = if cross(axis, sub(a, origin)) >= 0. {
        c"left"
    } else {
        c"right"
    };
    let mut draft = json::Owned::empty_object();
    let mut region = draft.edit();
    region.set_text(c"wallId", wall.id());
    region.set_text(c"side", side);
    region.set_number(c"s0", start);
    region.set_number(c"s1", end);
    region.set_flag(c"full", full);
    if full {
        extend_region(drawing.field(c"walls"), wall, &mut region, x);
    }
    let height = wall.num(c"height");
    region.set_number(c"y0", 0.);
    region.set_number(c"y1", if full { height } else { fmin(height, 36.) });
    Some(draft)
}

/// # Safety
/// Call on the editor thread with a live drawing and catalog. The caller
/// takes ownership of a non-null draft.
#[no_mangle]
pub unsafe extern "C" fn region_draft(w: *mut Json, a: V, b: V, full: bool) -> *mut Json {
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let wall = drawing.field(c"walls").resolve_child(w);
    covered_face(
        unsafe { PlanRef::from_raw(app().lib.get().data) },
        drawing,
        wall,
        a,
        b,
        full,
    )
    .map_or(null_mut(), json::Owned::into_raw)
}

#[derive(Clone, Copy)]
struct RegionChoice {
    index: i32,
    created: bool,
}

impl RegionChoice {
    fn row(self, drawing: PlanRef<'_>) -> *mut Json {
        drawing
            .field(c"wallRegions")
            .at(self.index)
            .as_ptr()
            .cast_mut()
    }
}

fn append_face(
    drawing: &mut PlanEdit<'_>,
    mut draft: json::Owned,
    material: &CStr,
) -> Option<RegionChoice> {
    let id = entity_name(b'w');
    draft.edit().set_text(c"id", &id);
    drawing.default_array(c"wallRegions");
    let mut rows = drawing.field(c"wallRegions");
    let index = rows.view().count();
    if !rows.append_owned(draft) {
        return None;
    }
    if !material.is_empty() && material != DEFAULT_FACE {
        if let Some(key) = paint_key(&id, c"face") {
            drawing.ensure_object(c"materials").set_text(&key, material);
        }
    }
    Some(RegionChoice {
        index,
        created: true,
    })
}

fn choose_face(
    lib: PlanRef<'_>,
    drawing: &mut PlanEdit<'_>,
    host: *mut Json,
    a: V,
    b: V,
    full: bool,
    material: &CStr,
) -> Option<RegionChoice> {
    let plan = drawing.view();
    let wall = plan.field(c"walls").resolve_child(host);
    let draft = covered_face(lib, plan, wall, a, b, full)?;
    if full {
        let x = dot(sub(a, wall.point(c"a")), unit(wall.direction()));
        let rows = plan.field(c"wallRegions");
        for index in 0..rows.count() {
            let row = rows.at(index);
            if row.is(c"wallId", wall.id())
                && row.flag(c"full")
                && row.is(c"side", draft.view().text(c"side"))
                && (!row.has(c"from") || x >= row.num(c"s0"))
                && (!row.has(c"to") || x <= row.num(c"s1"))
            {
                return (!group_locked(lib, plan, c"wallRegions", row)).then_some(RegionChoice {
                    index,
                    created: false,
                });
            }
        }
    }
    append_face(drawing, draft, material)
}

/// # Safety
/// The drawing is exclusively editable. A non-null material is terminated
/// and may be borrowed from the drawing. The drawing owns the result.
#[no_mangle]
pub unsafe extern "C" fn wall_region(
    w: *mut Json,
    a: V,
    b: V,
    full: bool,
    material_id: *mut i8,
) -> *mut Json {
    let material = if material_id.is_null() {
        None
    } else {
        Some(unsafe { CStr::from_ptr(material_id) }.to_owned())
    };
    let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
    let lib = unsafe { PlanRef::from_raw(app().lib.get().data) };
    choose_face(
        lib,
        &mut drawing,
        w,
        a,
        b,
        full,
        material.as_deref().unwrap_or(DEFAULT_FACE),
    )
    .map_or(null_mut(), |choice| choice.row(drawing.view()))
}

fn region_line(other: PlanRef<'_>, wall: PlanRef<'_>, axis: V) -> bool {
    is_region_wall(other)
        && other.is(c"levelId", wall.text(c"levelId"))
        && fabs(other.num(c"thickness") - wall.num(c"thickness")) < 0.01
        && fabs(dot(unit(other.direction()), axis)) > 0.9999
        && fabs(cross(axis, sub(other.point(c"a"), wall.point(c"a")))) < 0.5
}

fn continues_line(walls: PlanRef<'_>, wall: PlanRef<'_>, p: V, axis: V) -> bool {
    walls.children().any(|other| {
        !other.same_node(wall)
            && (dist(other.point(c"a"), p) < 0.01 || dist(other.point(c"b"), p) < 0.01)
            && region_line(other, wall, axis)
    })
}

fn eighth(x: f64) -> f64 {
    floor(x * 8. + 0.5) / 8.
}

fn face_sections(
    lib: PlanRef<'_>,
    drawing: PlanRef<'_>,
    wall: PlanRef<'_>,
    normal: V,
    start: V,
    end: V,
) -> Vec<json::Owned> {
    let mut sections = Vec::new();
    let bottom = fmax(0., fmin(start.y, end.y));
    let top = fmax(start.y, end.y);
    if !can_cover(lib, drawing, wall) || fabs(end.x - start.x) < 1. || top - bottom < 1. {
        return sections;
    }
    let axis = unit(wall.direction());
    let (p0, p1) = (wall.along(start.x), wall.along(end.x));
    let walls = drawing.field(c"walls");
    for row in walls.children() {
        if !region_line(row, wall, axis)
            || group_locked(lib, drawing, c"walls", row)
            || !item_visible(drawing, c"walls", row, c"walls", true)
        {
            continue;
        }
        let (a, b) = (row.point(c"a"), row.point(c"b"));
        let direction = unit(row.direction());
        let (x, y) = (dot(sub(p0, a), direction), dot(sub(p1, a), direction));
        let len = dist(a, b);
        let width = row.num(c"thickness");
        let (lo, hi) = (fmin(x, y), fmax(x, y));
        if hi < 0. || lo > len {
            continue;
        }
        let lo = fmax(
            lo,
            if continues_line(walls, row, a, axis) {
                0.
            } else {
                -width
            },
        );
        let hi = fmin(
            hi,
            len + if continues_line(walls, row, b, axis) {
                0.
            } else {
                width
            },
        );
        if hi - lo < 1. {
            continue;
        }
        let Some(mut draft) = covered_face(
            lib,
            drawing,
            row,
            add(row.along(lo), normal),
            add(row.along(hi), normal),
            false,
        ) else {
            continue;
        };
        let mut region = draft.edit();
        for (key, value) in [(c"s0", lo), (c"s1", hi), (c"y0", bottom), (c"y1", top)] {
            region.set_number(key, eighth(value));
        }
        sections.push(draft);
    }
    sections
}

/// # Safety
/// Active drawing, catalog and editor selection must belong to this thread.
unsafe fn apply_sections(host: *mut Json, normal: V, start: V, end: V, material: &CStr) -> i32 {
    let lib = unsafe { PlanRef::from_raw(app().lib.get().data) };
    let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
    let wall = drawing.view().field(c"walls").resolve_child(host);
    let drafts = face_sections(lib, drawing.view(), wall, normal, start, end);
    let mut added = 0;
    for draft in drafts {
        if let Some(choice) = append_face(&mut drawing, draft, material) {
            let row = choice.row(drawing.view());
            if added == 0 {
                unsafe { select_one(row) }
            } else {
                unsafe { toggle_selection(row) };
            }
            added += 1;
        }
    }
    added
}

/// # Safety
/// The editor drawing is editable and a non-null material is a terminated string.
#[no_mangle]
pub unsafe extern "C" fn region_rectangle(
    w: *mut Json,
    normal: V,
    start: V,
    end: V,
    material_id: *mut i8,
) -> i32 {
    let material = if material_id.is_null() {
        None
    } else {
        Some(unsafe { CStr::from_ptr(material_id) }.to_owned())
    };
    unsafe {
        apply_sections(
            w,
            normal,
            start,
            end,
            material.as_deref().unwrap_or(DEFAULT_FACE),
        )
    }
}

unsafe fn choose_editor_face(wall: *mut Json, a: V, b: V, full: bool) {
    let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
    let lib = unsafe { PlanRef::from_raw(app().lib.get().data) };
    if let Some(choice) = choose_face(lib, &mut drawing, wall, a, b, full, DEFAULT_FACE) {
        unsafe { select_one(choice.row(drawing.view())) };
        if choice.created {
            unsafe { changed(true) }
        } else {
            unsafe { update_ui() }
        }
    }
}

fn region_point(wall: PlanRef<'_>, normal: V, base: f64, ray: (V3, V3), ortho: bool) -> Option<V> {
    if wall.is_null() {
        return None;
    }
    let (eye, dir) = ray;
    let origin = wall.point(c"a");
    let d = v(dir.x, dir.z);
    let e = v(eye.x, eye.z);
    let den = dot(normal, d);
    if fabs(den) < 1e-8 {
        return None;
    }
    let travel = (wall.num(c"thickness") * 0.5 + dot(sub(origin, e), normal)) / den;
    if !travel.is_finite() || travel < 0. && !ortho || fabs(travel) > 10_000_000. {
        return None;
    }
    let s = dot(sub(add(e, mul(d, travel)), origin), unit(wall.direction()));
    let height = (eye.y + dir.y * travel) - base;
    (s.is_finite() && height.is_finite()).then_some(v(s, height))
}

fn face_normal(wall: PlanRef<'_>, face: WallFace<'_>, hit: PaintHit, dir: V3) -> Option<V> {
    let normal = perp(unit(wall.direction()));
    let right = match face {
        WallFace::Region(region) => region.is(c"side", c"right"),
        WallFace::Opening => cross(wall.direction(), v(dir.x, dir.z)) >= 0.,
        WallFace::Surface => {
            let slot = fixed_cstr(&hit.slot).to_bytes();
            if fabs(dot(normal, v(hit.normal.x, hit.normal.z))) < 0.5 {
                return None;
            }
            if slot.starts_with(b"left") || slot == b"lower-left" {
                false
            } else if slot.starts_with(b"right") || slot == b"lower-right" {
                true
            } else {
                return None;
            }
        }
    };
    Some(if right { mul(normal, -1.) } else { normal })
}

#[derive(Clone, Copy)]
struct FaceDrag {
    wall: DrawingRow,
    window: *mut c_void,
    view: i32,
    variant: i32,
}
impl FaceDrag {
    fn resolve(self, drawing: PlanRef<'_>) -> Option<PlanRef<'_>> {
        if app().gl.get() != self.window
            || app().view.get() != self.view
            || app().variant.get() != self.variant
        {
            return None;
        }
        Some(drawing.field(c"walls").at(self.wall.locate(drawing)?))
    }
}

thread_local! {
    static ACTIVE_FACE:std::cell::Cell<Option<FaceDrag>>=const{std::cell::Cell::new(None)};
}

pub(crate) fn clear_face_drag() {
    ACTIVE_FACE.set(None);
    app().region_drag.update(|mut drag| {
        drag.wall = null_mut();
        drag
    });
}

unsafe fn region_start(pixel: V) -> bool {
    let Some(hit) = (unsafe { surface_pick(pixel.x as i32, pixel.y as i32) }) else {
        return false;
    };
    let Some(ray) = (unsafe { camera_ray(pixel) }) else {
        return false;
    };
    let editor = app();
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let lib = unsafe { PlanRef::from_raw(editor.lib.get().data) };
    let Some((wall, face)) = picked_wall(drawing, hit.owner) else {
        return false;
    };
    if !can_cover(lib, drawing, wall) {
        return false;
    }
    let Some(normal) = face_normal(wall, face, hit, ray.1) else {
        return false;
    };
    let level = drawing.field(c"levels").resolve_child(hit.level);
    if level.is_null() {
        return false;
    }
    let base = level.num(c"elevation");
    let Some(a) = region_point(wall, normal, base, ray, unsafe { orthographic_view() }) else {
        return false;
    };
    let wall = wall.as_ptr().cast_mut();
    let Some(row) = DrawingRow::capture(drawing, c"walls", wall) else {
        return false;
    };
    let target = FaceDrag {
        wall: row,
        window: editor.gl.get(),
        view: editor.view.get(),
        variant: editor.variant.get(),
    };
    ACTIVE_FACE.set(Some(target));
    editor.region_drag.set(AppPart3 {
        wall,
        a,
        b: a,
        normal,
        base,
    });
    editor.start.set(pixel);
    editor.end.set(pixel);
    editor.drag.set(5);
    if !target.window.is_null() {
        // Capture may synchronously notify the previous owner. Publish the
        // complete drag first and make no further edits in this call.
        unsafe { SetCapture(target.window) };
    }
    true
}

/// # Safety
/// Dispatch on the editor thread with a live view and drawing.
#[no_mangle]
pub unsafe extern "C" fn region_pointer(msg: u32, pixel: V) -> bool {
    if !on_editor_thread() {
        return false;
    }
    let editor = app();
    if msg == 513
        && editor.drag.get() == 0
        && editor.click_nav.get() == 0
        && !unsafe { walker_view() }
        && editor.view.get() != FRAME_VIEW
    {
        return unsafe { region_start(pixel) };
    }
    if editor.drag.get() != 5 {
        return false;
    }
    if matches!(msg, 516 | 31) {
        unsafe { cancel_drag() };
        return true;
    }
    if !matches!(msg, 512 | 514) {
        return true;
    }
    let Some(target) = ACTIVE_FACE.get() else {
        unsafe { cancel_drag() };
        return true;
    };
    let mut drag = editor.region_drag.get();
    let distance = dist(editor.start.get(), pixel);
    let ray = unsafe { camera_ray(pixel) };
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let Some(wall) = target
        .resolve(drawing)
        .filter(|wall| wall.as_ptr() == drag.wall)
    else {
        unsafe { cancel_drag() };
        return true;
    };
    let end = ray.and_then(|ray| {
        region_point(wall, drag.normal, drag.base, ray, unsafe {
            orthographic_view()
        })
    });
    editor.end.set(pixel);
    if let Some(b) = end {
        drag.b = b;
        editor.region_drag.set(drag);
    }
    if msg == 514 {
        editor.drag.set(0);
        clear_face_drag();
        if !target.window.is_null() && unsafe { GetCapture() } == target.window {
            unsafe { ReleaseCapture() };
        }
        // WM_CAPTURECHANGED can run arbitrary editor commands, including
        // loading a document and beginning another drag. Resolve again.
        if end.is_some() && editor.drag.get() == 0 && ACTIVE_FACE.get().is_none() {
            let current = unsafe { PlanRef::from_raw(plan()) };
            if let Some(wall) = target.resolve(current) {
                let identity = wall.as_ptr().cast_mut();
                if distance <= 4. {
                    let q = add(wall.along(drag.a.x), drag.normal);
                    unsafe { choose_editor_face(identity, q, q, true) };
                } else if unsafe {
                    apply_sections(identity, drag.normal, drag.a, drag.b, DEFAULT_FACE)
                } != 0
                {
                    unsafe { changed(true) };
                }
            }
        }
    }
    unsafe { redraw() };
    true
}

fn region_vertices(drawing: PlanRef<'_>, drag: AppPart3, start: V, end: V) -> Option<[V3; 4]> {
    let wall = drawing.field(c"walls").resolve_child(drag.wall);
    if wall.is_null() || dist(start, end) <= 4. {
        return None;
    }
    let (a, b) = (drag.a, drag.b);
    let y0 = drag.base + fmax(0., fmin(a.y, b.y));
    let y1 = drag.base + fmax(a.y, b.y);
    if y1 <= y0 {
        return None;
    }
    let offset = mul(drag.normal, wall.num(c"thickness") * 0.5 + 0.3);
    let p = add(wall.along(a.x), offset);
    let q = add(wall.along(b.x), offset);
    Some([(p, y0), (q, y0), (q, y1), (p, y1)].map(|(v, y)| V3 { x: v.x, y, z: v.y }))
}

/// # Safety
/// The editor lends its drawing and preferences until the vertices and
/// color have been copied. No tree access survives into the GL commands.
#[no_mangle]
pub unsafe extern "C" fn region_preview() {
    if !on_editor_thread() {
        return;
    }
    let editor = app();
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    if ACTIVE_FACE.get().is_some_and(|target| {
        target
            .resolve(drawing)
            .is_none_or(|wall| wall.as_ptr() != editor.region_drag.get().wall)
    }) {
        return;
    }
    let Some(vertices) = region_vertices(
        drawing,
        editor.region_drag.get(),
        editor.start.get(),
        editor.end.get(),
    ) else {
        return;
    };
    let ink = plan_palette(unsafe { PlanRef::from_raw(editor.prefs.get()) }).line;
    gl::draw_layer(gl::Layer::Scene, || {
        glDisable(2929);
        glDisable(2896);
        glDisable(3553);
        glDisable(2884);
        glEnable(3042);
        glBlendFunc(770, 771);
        glColor4ub(ink as u8, (ink >> 8) as u8, (ink >> 16) as u8, 90);
        glBegin(7);
        for p in vertices {
            glVertex3d(p.x, p.y, p.z)
        }
        glEnd();
    });
}

#[test]
fn removed_walls_do_not_produce_region_previews() {
    let mut plan =
        json::Owned::from_bytes(br#"{"walls":[{"a":{},"b":{"x":60},"thickness":6}]}"#).unwrap();
    let drag = AppPart3 {
        wall: plan.view().field(c"walls").at(0).as_ptr().cast_mut(),
        a: v(5., -8.),
        b: v(50., 30.),
        normal: v(0., 1.),
        base: 8.,
    };
    let points = region_vertices(plan.view(), drag, v(0., 0.), v(60., 40.)).unwrap();
    assert_eq!(
        [
            points[0].x,
            points[0].y,
            points[0].z,
            points[2].x,
            points[2].y
        ],
        [5., 8., 3.3, 50., 38.]
    );
    plan.edit().field(c"walls").remove(0);
    assert!(region_vertices(plan.view(), drag, v(0., 0.), v(60., 40.)).is_none());
}

#[repr(C)]
#[derive(Copy, Clone)]
struct RegionEdit {
    pub ui: Inspector,
    pub wall: *mut Json,
    pub previous: *mut Json,
    pub faces: Faces,
    pub profiles: Profiles,
    pub anchor: f64,
    pub area: [i8; 80],
    pub length: [i8; 64],
    pub facing: [i8; 384],
}
unsafe fn region_value_changed(v0: *mut Json, prior: *mut Json, field: *mut i8) -> bool {
    return fabs(num(v0, field) - num(prior, field)) > 1e-07f64;
}

/* A whole face is attached to its bounding T-junctions, while a
rectangle is measured from the start of its host wall. */

unsafe fn resolve_region(edit: *mut RegionEdit, r: *mut Json) -> bool {
    let prior: *mut Json = (*edit).previous;
    let w: *mut Json = (*edit).wall;
    let was: bool = flag(prior, c"full".as_ptr().cast_mut());
    let full: bool = flag(r, c"full".as_ptr().cast_mut());
    let other: bool = !is(
        r,
        c"side".as_ptr().cast_mut(),
        text(prior, c"side".as_ptr().cast_mut()),
    );
    let len: f64 = length(vec(w));
    if !was {
        (*edit).anchor = clamp(
            (num(prior, c"s0".as_ptr().cast_mut()) + num(prior, c"s1".as_ptr().cast_mut()))
                * 0.5f64,
            0.0f64,
            len,
        );
    }
    if full {
        if !was || (other as i32) != 0 {
            extend_region(
                PlanRef::from_raw(get(plan(), c"walls".as_ptr().cast_mut())),
                PlanRef::from_raw(w),
                &mut PlanEdit::from_raw(r),
                (*edit).anchor,
            );
            setnum(r, c"y0".as_ptr().cast_mut(), 0.0f64);
            setnum(
                r,
                c"y1".as_ptr().cast_mut(),
                num(w, c"height".as_ptr().cast_mut()),
            );
        } else {
            let mut bounds: [*mut i8; 4] = [
                c"s0".as_ptr().cast_mut(),
                c"s1".as_ptr().cast_mut(),
                c"from".as_ptr().cast_mut(),
                c"to".as_ptr().cast_mut(),
            ];
            {
                let mut i: i32 = 0;
                while (i < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
                    {
                        let key: *mut i8 = bounds[i as usize];
                        if !get(prior, key).is_null() {
                            put(r, key, copy(get(prior, key)));
                        } else {
                            unset(r, key);
                        }
                    }
                    i += 1;
                }
            }
        }
    } else {
        if was {
            let spans = region_on_wall(
                PlanRef::from_raw(plan()).field(c"walls"),
                PlanRef::from_raw(w),
                PlanRef::from_raw(prior),
            );
            setnum(
                r,
                c"s0".as_ptr().cast_mut(),
                spans.first().map_or(0.0, |s| s.lo),
            );
            setnum(
                r,
                c"s1".as_ptr().cast_mut(),
                spans.last().map_or(len, |s| s.hi),
            );
            setnum(r, c"y0".as_ptr().cast_mut(), 0.0f64);
            setnum(
                r,
                c"y1".as_ptr().cast_mut(),
                num(w, c"height".as_ptr().cast_mut()),
            );
        } else {
            let end: bool = region_value_changed(r, prior, c"s1".as_ptr().cast_mut());
            if !end
                && ((region_value_changed(r, prior, c"s0".as_ptr().cast_mut()) as i32) != 0
                    || (region_value_changed(r, prior, c"_width".as_ptr().cast_mut()) as i32) != 0)
            {
                setnum(
                    r,
                    c"s1".as_ptr().cast_mut(),
                    num(r, c"s0".as_ptr().cast_mut()) + num(r, c"_width".as_ptr().cast_mut()),
                );
            }
            if ((region_value_changed(r, prior, c"y1".as_ptr().cast_mut()) as i32) != 0
                && num(r, c"y1".as_ptr().cast_mut()) < num(r, c"y0".as_ptr().cast_mut()) + 1.0f64)
            {
                setnum(
                    r,
                    c"y0".as_ptr().cast_mut(),
                    num(r, c"y1".as_ptr().cast_mut()) - 1.0f64,
                );
            } else if (region_value_changed(r, prior, c"y0".as_ptr().cast_mut()) as i32) != 0
                && num(r, c"y0".as_ptr().cast_mut()) > num(r, c"y1".as_ptr().cast_mut()) - 1.0f64
            {
                setnum(
                    r,
                    c"y1".as_ptr().cast_mut(),
                    num(r, c"y0".as_ptr().cast_mut()) + 1.0f64,
                );
            }
        }
        unset(r, c"from".as_ptr().cast_mut());
        unset(r, c"to".as_ptr().cast_mut());
        let th: f64 = num(w, c"thickness".as_ptr().cast_mut());
        if num(r, c"s0".as_ptr().cast_mut()) < (-th) - 0.001f64
            || num(r, c"s1".as_ptr().cast_mut()) > len + th + 0.001f64
            || num(r, c"s1".as_ptr().cast_mut()) - num(r, c"s0".as_ptr().cast_mut()) < 0.5f64
            || num(r, c"y0".as_ptr().cast_mut()) < 0.0f64
            || num(r, c"y1".as_ptr().cast_mut()) > 10000.0f64
            || num(r, c"y1".as_ptr().cast_mut()) - num(r, c"y0".as_ptr().cast_mut()) < 0.5f64
        {
            return false;
        }
    }
    setnum(
        r,
        c"_width".as_ptr().cast_mut(),
        num(r, c"s1".as_ptr().cast_mut()) - num(r, c"s0".as_ptr().cast_mut()),
    );
    return true;
}

unsafe extern "C" fn region_changes(h: *mut c_void, changes: *mut Json, context: *mut c_void) {
    let e: *mut RegionEdit = context as *mut RegionEdit;
    let w: *mut Json = (*e).wall;
    let r: *mut Json = inspector_draft((*e).ui.target, changes);
    let mut keys: [*mut i8; 5] = [
        c"s0".as_ptr().cast_mut(),
        c"s1".as_ptr().cast_mut(),
        c"y0".as_ptr().cast_mut(),
        c"y1".as_ptr().cast_mut(),
        c"_width".as_ptr().cast_mut(),
    ];
    let ok: bool = resolve_region(e, r);
    (*e).ui.validation_error = (if (ok as i32) != 0 {
        null_mut::<u16>()
    } else {
        wide_ptr!("Keep the rectangle on the wall with end after start and top above bottom.")
    });
    if ok {
        drop((*e).previous);
        (*e).previous = r;
        {
            let mut k: i32 = 0;
            while (k < ((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32)) {
                sync_inspector_field(h, (*e).ui.target, changes, r, keys[k as usize]);
                k += 1;
            }
        }
        let area: f64 = wall_region_area(
            scene_library(),
            plan(),
            r,
            &raw mut (*e).faces,
            wall_profile((*e).profiles, w),
        );
        if units(plan()) >= MM {
            snprintf(
                &raw mut (*e).area as *mut i8,
                size_of::<[i8; 80]>(),
                c"%.2f m\xc2\xb2".as_ptr().cast_mut(),
                area * 0.0254f64 * 0.0254f64,
            );
        } else {
            snprintf(
                &raw mut (*e).area as *mut i8,
                size_of::<[i8; 80]>(),
                c"%.1f sq ft".as_ptr().cast_mut(),
                area / 144.0f64,
            );
        }
        let mid: f64 =
            (num(r, c"s0".as_ptr().cast_mut()) + num(r, c"s1".as_ptr().cast_mut())) * 0.5f64;
        let side: i32 = side_room(
            &raw mut (*e).faces,
            w,
            is(r, c"side".as_ptr().cast_mut(), c"left".as_ptr().cast_mut()),
            along(w, mid),
        );
        let name: *mut i8 = if side >= 0 {
            text(
                (*(*e).faces.room.offset(side as isize)).tag,
                c"name".as_ptr().cast_mut(),
            )
        } else {
            c"".as_ptr().cast_mut()
        };
        snprintf(
            &raw mut (*e).facing as *mut i8,
            size_of::<[i8; 384]>(),
            c"Facing %s".as_ptr().cast_mut(),
            (if side < 0 {
                c"outside".as_ptr().cast_mut()
            } else {
                (if (*name as i32) != 0 {
                    name
                } else {
                    c"the room".as_ptr().cast_mut()
                })
            }),
        );
    } else {
        (*e).area[0] = 0 as i8;
        drop(r);
    }
    {
        let mut k: i32 = 0;
        while (k < ((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32)) {
            enable_inspector_field(
                h,
                keys[k as usize],
                !flag((*e).previous, c"full".as_ptr().cast_mut()),
            );
            k += 1;
        }
    }
    refresh_inspector_field(h, c"_area".as_ptr().cast_mut());
    refresh_inspector_field(h, c"_facing".as_ptr().cast_mut());
}

unsafe fn edit_region(o: *mut Json) {
    let p: *mut Json = plan();
    let w: *mut Json = host(p, o);
    if !carries_region(w) {
        return;
    }
    let mats: *mut Json = finish_choices(null_mut::<i8>(), null_mut::<i8>());
    let values: *mut Json = copy(o);
    let mut key: [i8; 768] = [0; 768];
    snprintf(
        &raw mut key as *mut i8,
        size_of::<[i8; 768]>(),
        c"%s:face".as_ptr().cast_mut(),
        id(o),
    );
    let material: *mut i8 = text(
        get(p, c"materials".as_ptr().cast_mut()),
        &raw mut key as *mut i8,
    );
    setstr(
        values,
        c"material".as_ptr().cast_mut(),
        if (*material as i32) != 0 {
            material
        } else {
            c"stone-ledgestone".as_ptr().cast_mut()
        },
    );
    let len: f64 = length(vec(w));
    let th: f64 = num(w, c"thickness".as_ptr().cast_mut());
    setnum(
        values,
        c"_width".as_ptr().cast_mut(),
        fabs(num(o, c"s1".as_ptr().cast_mut()) - num(o, c"s0".as_ptr().cast_mut())),
    );
    let mut edit: RegionEdit = RegionEdit {
        wall: w,
        previous: copy(values),
        anchor: (num(o, c"s0".as_ptr().cast_mut()) + num(o, c"s1".as_ptr().cast_mut())) * 0.5f64,
        ..zeroed()
    };
    plan_length(&raw mut edit.length as *mut i8, len, p);
    if !visiting_specs() {
        edit.faces = detect(p, text(w, c"levelId".as_ptr().cast_mut()));
        let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            'cycle1: while i < count(levels) {
                if is(w, c"levelId".as_ptr().cast_mut(), id(at(levels, i))) {
                    edit.profiles = build_wall_profiles(scene_library(), p, i, &raw mut edit.faces);
                    break 'cycle1;
                }
                i += 1;
            }
        }
    }
    let mut f: [Setting; 12] = [
        Setting {
            page: wide_ptr!("Region"),
            path: c"full".as_ptr().cast_mut(),
            label: wide_ptr!("Whole face"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Region"),
            path: c"side".as_ptr().cast_mut(),
            label: wide_ptr!("Wall side"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"left=Left|right=Right".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Region"),
            path: c"s0".as_ptr().cast_mut(),
            label: wide_ptr!("Start"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -th,
            max: len + th,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Region"),
            path: c"s1".as_ptr().cast_mut(),
            label: wide_ptr!("End"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -th,
            max: len + th,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Region"),
            path: c"y0".as_ptr().cast_mut(),
            label: wide_ptr!("Bottom"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 9999.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Region"),
            path: c"y1".as_ptr().cast_mut(),
            label: wide_ptr!("Top"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: 1.0f64,
            max: 10000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Region"),
            path: c"material".as_ptr().cast_mut(),
            label: wide_ptr!("Material"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: mats,
        },
        Setting {
            page: wide_ptr!("Region"),
            path: c"_width".as_ptr().cast_mut(),
            label: wide_ptr!("Width"),
            type_: POSITIVE,
            initial: 0.0f64,
            min: 1.0f64,
            max: len + 2.0f64 * th,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Region"),
            path: c"_area".as_ptr().cast_mut(),
            label: wide_ptr!("Area"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut edit.area as *mut i8,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Wall"),
            path: c"_wall".as_ptr().cast_mut(),
            label: wide_ptr!("Wall length"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut edit.length as *mut i8,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Wall"),
            path: c"_facing".as_ptr().cast_mut(),
            label: wide_ptr!("Selected side"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut edit.facing as *mut i8,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Wall"),
            path: c"_openings".as_ptr().cast_mut(),
            label: wide_ptr!("Area"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"Excludes doors, windows and intersecting walls."
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        },
    ];
    edit.ui = Inspector {
        title: wide_ptr!("Wall Material Region"),
        target: values,
        fields: &raw mut f as *mut Setting,
        count: ((size_of::<[Setting; 12]>() / size_of::<Setting>()) as i32),
        ..Default::default()
    };
    edit.ui.context = &raw mut edit as *mut c_void;
    edit.ui.on_edit = Some(region_changes);
    if inspect_settings(&raw mut edit.ui) {
        let next: *mut Json = if (visiting_specs() as i32) != 0 {
            values
        } else {
            edit.previous
        };
        let ok: bool = !visiting_specs() || (resolve_region(&raw mut edit, values) as i32) != 0;
        if ok {
            if is(
                next,
                c"material".as_ptr().cast_mut(),
                c"stone-ledgestone".as_ptr().cast_mut(),
            ) {
                unset(
                    get(p, c"materials".as_ptr().cast_mut()),
                    &raw mut key as *mut i8,
                );
            } else {
                setstr(
                    ensure(p, c"materials".as_ptr().cast_mut(), OBJECT),
                    &raw mut key as *mut i8,
                    text(next, c"material".as_ptr().cast_mut()),
                );
            }
            unset(next, c"material".as_ptr().cast_mut());
            unset(next, c"_width".as_ptr().cast_mut());
            unset(o, c"from".as_ptr().cast_mut());
            unset(o, c"to".as_ptr().cast_mut());
            merge_fields(o, next);
        }
        changed(ok);
    }
    free(edit.profiles.items as *mut c_void);
    free_faces(&raw mut edit.faces);
    drop(edit.previous);
    drop(values);
    release_finish_choices(mats);
}

#[test]
fn shrinking_a_wall_checks_vertical_and_horizontal_opening_overlap_first() {
    let mut drawing=json::Owned::from_bytes(br#"{"walls":[{"id":"w","a":{"x":0,"y":0},"b":{"x":100,"y":0}}],"openings":[{"wallId":"w","offset":30,"width":20,"height":48},{"wallId":"w","offset":60,"width":20,"height":48}],"wallRegions":[{"wallId":"w","s0":30,"s1":60}],"dimensions":[{"anchors":[{"k":"wpt","w":"w","s":50},{"k":"end","w":"w","s":10}]}]}"#).unwrap();
    let measure = |draft: &mut FacetOffsets, plan: PlanRef<'_>| {
        draft.collect(plan, plan.field(c"walls").at(0), 50.)
    };
    let before = drawing.view().stamp(0);
    assert!(!measure(&mut FacetOffsets::default(), drawing.view()));
    assert_eq!(before, drawing.view().stamp(0));
    drawing
        .edit()
        .field(c"openings")
        .at(1)
        .set_number(c"sill", 48.);
    let mut draft = FacetOffsets::default();
    assert!(measure(&mut draft, drawing.view()));
    draft.apply(drawing.edit());
    let plan = drawing.view();
    assert_eq!(plan.field(c"openings").at(0).num(c"offset"), 15.);
    assert_eq!(plan.field(c"openings").at(1).num(c"offset"), 30.);
    assert_eq!(plan.field(c"wallRegions").at(0).num(c"s1"), 30.);
    let anchors = plan.field(c"dimensions").at(0).field(c"anchors");
    assert_eq!(anchors.at(0).num(c"s"), 25.);
    assert_eq!(anchors.at(1).num(c"s"), 10.);
}

#[test]
fn protected_facets_are_not_removed_to_reach_the_requested_count() {
    let drawing=json::Owned::from_bytes(br#"{"walls":[{"levelId":"f","curve":{"id":"c","r":10},"a":{"x":10},"b":{"y":10},"id":"w1"},{"levelId":"f","curve":{"id":"c","r":10},"a":{"x":-10},"b":{"y":10},"id":"w2","retainFraming":true}],"materials":{"w1:left@kitchen:1":"paint"}}"#).unwrap();
    let walls = drawing.view().field(c"walls");
    let wall = walls.at(0);
    let id = wall.as_ptr().cast_mut();
    assert!(curve_required(drawing.view(), wall));
    assert!(CurveRevision::prepare(drawing.view(), id, 10., 180.).is_none());
    assert!(CurveRevision::prepare(drawing.view(), id, 10., 90.).is_some());
    let retired = wall.duplicate().unwrap();
    assert!(
        CurveRevision::prepare(drawing.view(), retired.view().as_ptr().cast_mut(), 10., 90.)
            .is_none()
    );
}

fn curve_required(drawing: PlanRef<'_>, wall: PlanRef<'_>) -> bool {
    wall.flag(c"retainFraming")
        || painted_wall(drawing, wall)
        || [c"openings", c"cornerTrims", c"objects", c"framingMembers"]
            .into_iter()
            .any(|key| {
                drawing
                    .field(key)
                    .children()
                    .any(|row| row.is(c"wallId", wall.id()))
            })
        || drawing.field(c"dimensions").children().any(|dimension| {
            dimension
                .field(c"anchors")
                .children()
                .any(|anchor| anchor.is(c"w", wall.id()))
        })
}

/// Collect the exact offsets to publish only after every changed facet
/// passes clearance and vertical overlap checks.
#[derive(Default)]
struct FacetOffsets {
    openings: Vec<(i32, f64)>,
    regions: Vec<(i32, &'static CStr, f64)>,
    anchors: Vec<(i32, i32, f64)>,
}

impl FacetOffsets {
    fn collect(&mut self, drawing: PlanRef<'_>, wall: PlanRef<'_>, len: f64) -> bool {
        let scale = len / fmax(0.001, length(wall.direction()));
        let openings = drawing.field(c"openings");
        for (i, o) in openings.children().enumerate() {
            if !o.is(c"wallId", wall.id()) {
                continue;
            }
            let offset = o.num(c"offset") * scale;
            let r = o.num(c"width") * 0.5;
            if offset < r || offset + r > len {
                return false;
            }
            if scale < 1.
                && openings.children().take(i).any(|prior| {
                    prior.is(c"wallId", wall.id())
                        && o.num(c"sill") < prior.num(c"sill") + prior.num(c"height")
                        && prior.num(c"sill") < o.num(c"sill") + o.num(c"height")
                        && fabs(prior.num(c"offset") * scale - offset)
                            < r + prior.num(c"width") * 0.5
                })
            {
                return false;
            }
            self.openings.push((i as i32, offset));
        }
        for (i, region) in drawing.field(c"wallRegions").children().enumerate() {
            if region.is(c"wallId", wall.id()) {
                for field in [c"s0", c"s1"] {
                    if region.has(field) {
                        self.regions
                            .push((i as i32, field, region.num(field) * scale));
                    }
                }
            }
        }
        for (i, dim) in drawing.field(c"dimensions").children().enumerate() {
            for (k, anchor) in dim.field(c"anchors").children().enumerate() {
                if anchor.is(c"w", wall.id()) && anchor.is(c"k", c"wpt") {
                    self.anchors
                        .push((i as i32, k as i32, anchor.num(c"s") * scale));
                }
            }
        }
        true
    }

    fn apply(self, mut drawing: PlanEdit<'_>) {
        for (i, value) in self.openings {
            drawing
                .field(c"openings")
                .at(i)
                .set_number(c"offset", value);
        }
        for (i, key, value) in self.regions {
            drawing.field(c"wallRegions").at(i).set_number(key, value);
        }
        for (i, k, value) in self.anchors {
            drawing
                .field(c"dimensions")
                .at(i)
                .field(c"anchors")
                .at(k)
                .set_number(c"s", value);
        }
    }
}

/// Extend a curve from its last facet. The copy has a new ID, keeps its
/// layer and finishes and does not share IFC or retained framing identity.
fn extend_curve(drawing: &mut PlanEdit<'_>, source: i32) -> i32 {
    let walls = drawing.view().field(c"walls");
    let index = walls.count();
    let prototype = walls.at(source);
    let name = prototype.id().to_owned();
    let layer = assigned_layer(drawing.view(), c"walls", prototype, None).map(CStr::to_owned);
    let level = prototype.text(c"levelId").to_owned();
    let mut fields = prototype.duplicate().expect("checked curve segment");
    let mut row = drawing.append_entity(c"walls", Some(&level));
    for key in [c"id", c"ifcGuid", c"retainFraming"] {
        fields.edit().unset(key);
    }
    row.merge(fields);
    let new = row.view().id().to_owned();
    copy_paint(drawing.field(c"materials"), &name, &new);
    if let Some(layer) = layer {
        set_row_layer(drawing, c"walls", index, Some(&layer));
    }
    index
}

struct CurveRevision {
    arc: WallArc,
    radius: f64,
    facet: f64,
    keep: Vec<CurveSegment>,
    remove: Vec<i32>,
    offsets: FacetOffsets,
}

impl CurveRevision {
    fn prepare(
        drawing: PlanRef<'_>,
        candidate: *mut Json,
        radius: f64,
        facet: f64,
    ) -> Option<Self> {
        if !(radius + facet).is_finite() || radius <= 0. || radius > 1_000_000. {
            return None;
        }
        let walls = drawing.field(c"walls");
        if walls.kind() != ARRAY {
            return None;
        }
        let wall = walls.resolve_child(candidate);
        let chain = WallChain::read(walls, wall)?;
        if fabs(chain.sweep) < 1e-7 {
            return None;
        }
        let a = *chain.points.first()?;
        let b = *chain.points.last()?;
        let half = dist(a, b) * 0.5;
        if half > radius + 0.001 || half < 0.5 {
            return None;
        }
        let radius = fmax(half, radius);
        let h = sqrt(fmax(0., radius * radius - half * half));
        let sag = if fabs(chain.sweep) > std::f64::consts::PI + 1e-6 {
            radius + h
        } else {
            half * half / (radius + h)
        };
        let bend = add(
            mul(add(a, b), 0.5),
            mul(perp(unit(sub(b, a))), copysign(sag, -chain.sweep)),
        );
        let facet = clamp(facet, 0.5, 180.);
        let arc = WallArc::through(a, b, bend, facet)?;
        let n = chain.parts.len();
        let count = arc.points.len() - 1;
        if walls.count().checked_add(count.saturating_sub(n) as i32)? > i32::MAX / 2 {
            return None;
        }
        let required: Vec<bool> = chain
            .parts
            .iter()
            .map(|part| count >= n || curve_required(drawing, walls.at(part.row)))
            .collect();
        let mut optional = count.checked_sub(required.iter().filter(|&&needed| needed).count())?;
        let mut keep = Vec::with_capacity(n.min(count));
        let mut remove = Vec::new();
        for (part, needed) in chain.parts.into_iter().zip(required) {
            if needed {
                keep.push(part);
            } else if optional > 0 {
                optional -= 1;
                keep.push(part);
            } else {
                remove.push(part.row);
            }
        }
        let mut offsets = FacetOffsets::default();
        for (part, ends) in keep.iter().zip(arc.points.windows(2)) {
            if !offsets.collect(drawing, walls.at(part.row), dist(ends[0], ends[1])) {
                return None;
            }
        }
        Some(Self {
            arc,
            radius,
            facet,
            keep,
            remove,
            offsets,
        })
    }

    /// Indices are relative to the validated list. Do not dispatch or
    /// change the drawing between preparation and this edit.
    fn apply(mut self, lib: PlanRef<'_>, mut drawing: PlanEdit<'_>) -> i32 {
        self.offsets.apply(drawing.reborrow());
        let mut first = self.keep[0].row;
        for (i, ends) in self.arc.points.windows(2).enumerate() {
            let segment = if let Some(&old) = self.keep.get(i) {
                old
            } else {
                let last = self.keep[self.keep.len() - 1];
                CurveSegment {
                    row: extend_curve(&mut drawing, last.row),
                    reverse: last.reverse,
                }
            };
            let mut wall = drawing.field(c"walls").into_at(segment.row);
            let mut curve = wall.field(c"curve");
            curve.set_number(c"cx", self.arc.center.x);
            curve.set_number(c"cy", self.arc.center.y);
            curve.set_number(c"r", self.radius);
            curve.set_number(c"facet", self.facet);
            wall.set_point(if segment.reverse { c"b" } else { c"a" }, ends[0]);
            wall.set_point(if segment.reverse { c"a" } else { c"b" }, ends[1]);
        }
        // Original indices stay valid when higher slots leave first.
        self.remove.sort_unstable_by(|a, b| b.cmp(a));
        for index in self.remove {
            erase_row(lib, &mut drawing, c"walls", index);
            if index < first {
                first -= 1;
            }
        }
        first
    }
}

/// # Safety
/// Run on the editor thread with exclusive access to the active drawing.
/// The input serves only as an identity and can refer to a retired wall.
#[no_mangle]
pub unsafe extern "C" fn revise_curve(w: *mut Json, radius: f64, facet: f64) -> bool {
    if !editor_available() {
        return false;
    }
    let lib = unsafe { PlanRef::from_raw(scene_library().data) };
    let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
    let Some(edit) = CurveRevision::prepare(drawing.view(), w, radius, facet) else {
        return false;
    };
    // SAFETY: selection is cleared before removal. No callbacks occur until
    // the validated drawing edit is complete and the new list is in place.
    unsafe { select_one(null_mut()) };
    let first = edit.apply(lib, drawing.reborrow());
    let row = drawing.field(c"walls").at(first).as_mut_ptr();
    unsafe { select_curve(row) };
    true
}

#[no_mangle]
pub unsafe extern "C" fn wall_specification(w: *mut Json) -> bool {
    if w.is_null() {
        return false;
    }
    if !get(w, c"wallId".as_ptr().cast_mut()).is_null()
        && !get(w, c"s0".as_ptr().cast_mut()).is_null()
    {
        edit_region(w);
        return true;
    }
    if get(w, c"a".as_ptr().cast_mut()).is_null()
        || get(w, c"thickness".as_ptr().cast_mut()).is_null()
        || find_id(get(plan(), c"walls".as_ptr().cast_mut()), id(w)) != w
    {
        return false;
    }
    let types: *mut Json = get(plan(), c"wallTypes".as_ptr().cast_mut());
    let data: *mut Json = copy(w);
    let curve: *mut Json = get(w, c"curve".as_ptr().cast_mut());
    setnum(data, c"length".as_ptr().cast_mut(), length(vec(w)));
    setnum(
        data,
        c"angle".as_ptr().cast_mut(),
        fmod(
            2.0f64 * 3.141592653589793f64 - atan2(vec(w).y, vec(w).x),
            2.0f64 * 3.141592653589793f64,
        ),
    );
    setbool(
        data,
        c"split".as_ptr().cast_mut(),
        (get(w, c"pony".as_ptr().cast_mut()) != (null_mut::<c_void>() as *mut Json)),
    );
    setbool(
        data,
        c"sloped".as_ptr().cast_mut(),
        (get(w, c"heightB".as_ptr().cast_mut()) != (null_mut::<c_void>() as *mut Json)),
    );
    let height: f64 = num(w, c"height".as_ptr().cast_mut());
    if get(data, c"pony".as_ptr().cast_mut()).is_null() {
        put(
            data,
            c"pony".as_ptr().cast_mut(),
            pony_defaults(plan(), w, height, false),
        );
    }
    if get(data, c"heightB".as_ptr().cast_mut()).is_null() {
        setnum(data, c"heightB".as_ptr().cast_mut(), height);
    }
    if get(data, c"typeId".as_ptr().cast_mut()).is_null() {
        setstr(data, c"typeId".as_ptr().cast_mut(), c"".as_ptr().cast_mut());
    }
    let mut f: [Setting; 46] = [Setting { page: wide_ptr!("General"), path: c"height".as_ptr().cast_mut(), label: wide_ptr!("Height at start"), type_: POSITIVE, initial: 96.0f64, min: 0.1f64, max: 10000.0f64, ..Default::default() }, Setting { page: wide_ptr!("General"), path: c"sloped".as_ptr().cast_mut(), label: wide_ptr!("Sloping top"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("General"), path: c"heightB".as_ptr().cast_mut(), label: wide_ptr!("Height at end"), type_: DISTANCE, initial: 96.0f64, min: 0.0f64, max: 10000.0f64, ..Default::default() }, Setting { page: wide_ptr!("General"), path: c"thickness".as_ptr().cast_mut(), label: wide_ptr!("Thickness"), type_: POSITIVE, initial: 6.0f64, min: 0.01f64, max: 1000.0f64, ..Default::default() }, Setting { page: wide_ptr!("General"), path: c"noRoomDef".as_ptr().cast_mut(), label: wide_ptr!("No room definition"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("General"), path: c"hatch".as_ptr().cast_mut(), label: wide_ptr!("Hatching"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"=None|diagonal=Diagonal|cross=Crosshatch|dense=Dense diagonal".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Wall type"), path: c"typeId".as_ptr().cast_mut(), label: wide_ptr!("Wall type"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: null_mut::<i8>(), items: types }, Setting { page: wide_ptr!("Wall type"), path: c"reverseLayers".as_ptr().cast_mut(), label: wide_ptr!("Reverse layers"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Wall type"), path: c"split".as_ptr().cast_mut(), label: wide_ptr!("Pony wall"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Wall type"), path: c"pony.lowerTypeId".as_ptr().cast_mut(), label: wide_ptr!("Lower wall type"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: null_mut::<i8>(), items: types }, Setting { page: wide_ptr!("Wall type"), path: c"pony.height".as_ptr().cast_mut(), label: wide_ptr!("Split above floor"), type_: POSITIVE, initial: 36.0f64, min: 1.0f64, max: 10000.0f64, ..Default::default() }, Setting { page: wide_ptr!("Wall type"), path: c"pony.align".as_ptr().cast_mut(), label: wide_ptr!("Align faces"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"interior=Interior|exterior=Exterior|center=Center|main-inside=Main layer inside|main-outside=Main layer outside".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Wall type"), path: c"pony.cap".as_ptr().cast_mut(), label: wide_ptr!("Cap"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Structure"), path: c"bearing".as_ptr().cast_mut(), label: wide_ptr!("Bearing wall"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Structure"), path: c"retainFraming".as_ptr().cast_mut(), label: wide_ptr!("Retain wall framing"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Foundation"), path: c"bearingFooting".as_ptr().cast_mut(), label: wide_ptr!("Bearing wall with footing"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Foundation"), path: c"footing".as_ptr().cast_mut(), label: wide_ptr!("Footing below foundation wall"), type_: CHECK_BOX, initial: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Foundation"), path: c"footingWidth".as_ptr().cast_mut(), label: wide_ptr!("Footing width"), type_: POSITIVE, initial: number(get(plan(), c"foundation".as_ptr().cast_mut()), c"footingWidth".as_ptr().cast_mut(), 16.0f64), min: 0.1f64, max: 1200.0f64, ..Default::default() }, Setting { page: wide_ptr!("Foundation"), path: c"footingDepth".as_ptr().cast_mut(), label: wide_ptr!("Footing depth"), type_: POSITIVE, initial: number(get(plan(), c"foundation".as_ptr().cast_mut()), c"footingDepth".as_ptr().cast_mut(), 8.0f64), min: 0.1f64, max: 1200.0f64, ..Default::default() }, Setting { page: wide_ptr!("Foundation"), path: c"footingAlign".as_ptr().cast_mut(), label: wide_ptr!("Footing alignment"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"=Offset|main=Main layer|outside=Outside face".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Foundation"), path: c"footingOffset".as_ptr().cast_mut(), label: wide_ptr!("Offset toward interior"), type_: DISTANCE, initial: 0.0f64, min:   -1200i32  as f64 , max: 1200.0f64, ..Default::default() }, Setting { page: wide_ptr!("Foundation"), path: c"sillPlate".as_ptr().cast_mut(), label: wide_ptr!("Treated sill plate"), type_: CHECK_BOX, initial:  option(get(plan(), c"foundation".as_ptr().cast_mut()), c"sillPlate".as_ptr().cast_mut(), true) as i32 as f64 , ..Default::default() }, Setting { page: wide_ptr!("Foundation"), path: c"sillWidth".as_ptr().cast_mut(), label: wide_ptr!("Plate width"), type_: POSITIVE, initial: 5.5f64, min: 0.5f64, max: 48.0f64, ..Default::default() }, Setting { page: wide_ptr!("Foundation"), path: c"sillHeight".as_ptr().cast_mut(), label: wide_ptr!("Plate thickness"), type_: DISTANCE, initial: 1.5f64, min: 0.0f64, max: 12.0f64, ..Default::default() }, Setting { page: wide_ptr!("Foundation"), path: c"sillCount".as_ptr().cast_mut(), label: wide_ptr!("Number of plates"), type_: REAL_VALUE, initial: 1.0f64, min: 1.0f64, max: 4.0f64, ..Default::default() }, Setting { page: wide_ptr!("Roof"), path: c"roof.gable".as_ptr().cast_mut(), label: wide_ptr!("Full gable wall"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Roof"), path: c"roof.dutch".as_ptr().cast_mut(), label: wide_ptr!("Dutch gable"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Roof"), path: c"roof.shedHigh".as_ptr().cast_mut(), label: wide_ptr!("High shed wall"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Roof"), path: c"roof.pitch".as_ptr().cast_mut(), label: wide_ptr!("Pitch"), type_: ROOF_PITCH, initial: number(settings(plan()), c"roofPitch".as_ptr().cast_mut(), 6.0f64), min: 0.0f64, max: 120.0f64, ..Default::default() }, Setting { page: wide_ptr!("Roof"), path: c"roof.overhang".as_ptr().cast_mut(), label: wide_ptr!("Overhang"), type_: DISTANCE, initial: number(settings(plan()), c"eaveOverhang".as_ptr().cast_mut(), 18.0f64), min: 0.0f64, max: 1200.0f64, ..Default::default() }, Setting { page: wide_ptr!("Roof"), path: c"roof.upperPitch".as_ptr().cast_mut(), label: wide_ptr!("Upper pitch"), type_: ROOF_PITCH, initial: 0.0f64, min: 0.0f64, max: 120.0f64, ..Default::default() }, Setting { page: wide_ptr!("Roof"), path: c"roof.upperStart".as_ptr().cast_mut(), label: wide_ptr!("Upper pitch starts at"), type_: DISTANCE, initial: 120.0f64, min: 0.0f64, max: 12000.0f64, ..Default::default() }, Setting { page: wide_ptr!("Roof"), path: c"roof.knee".as_ptr().cast_mut(), label: wide_ptr!("Knee wall"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Roof"), path: c"roof.extendDown".as_ptr().cast_mut(), label: wide_ptr!("Extend slope downward"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Roof"), path: c"roof.noFrieze".as_ptr().cast_mut(), label: wide_ptr!("Hide frieze board"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Roof"), path: c"roof.bayRoof".as_ptr().cast_mut(), label: wide_ptr!("Bay window roof"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"=Follow bay walls|existing=Use existing roof|extend=Extend over bay|rect=Rectangular roof".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Roof returns"), path: c"roof.roofReturn.style".as_ptr().cast_mut(), label: wide_ptr!("Return on gable wall"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"none=None|hip=Hip|gable=Gable|full=Full".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Roof returns"), path: c"roof.roofReturn.length".as_ptr().cast_mut(), label: wide_ptr!("Length"), type_: POSITIVE, initial: 24.0f64, min: 6.0f64, max: 1200.0f64, ..Default::default() }, Setting { page: wide_ptr!("Roof returns"), path: c"roof.roofReturn.extend".as_ptr().cast_mut(), label: wide_ptr!("Extra projection"), type_: DISTANCE, initial: 0.0f64, min: 0.0f64, max: 1200.0f64, ..Default::default() }, Setting { page: wide_ptr!("Roof returns"), path: c"roof.roofReturn.sloping".as_ptr().cast_mut(), label: wide_ptr!("Sloping"), type_: CHECK_BOX, initial: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Roof returns"), path: c"roof.roofReturn.gutters".as_ptr().cast_mut(), label: wide_ptr!("Include gutters"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Roof returns"), path: c"roof.roofReturn.shadowBoards".as_ptr().cast_mut(), label: wide_ptr!("Shadow boards"), type_: CHECK_BOX, initial:  flag(settings(plan()), c"roofShadowBoards".as_ptr().cast_mut()) as i32 as f64 , ..Default::default() }, Setting { page: wide_ptr!("Roof returns"), path: c"roof.roofReturn.ridgeCaps".as_ptr().cast_mut(), label: wide_ptr!("Ridge caps"), type_: CHECK_BOX, initial:  option(settings(plan()), c"roofRidgeCaps".as_ptr().cast_mut(), true) as i32 as f64 , ..Default::default() }, Setting { page: wide_ptr!("Geometry"), path:  if ! curve .is_null() { c"curve.r".as_ptr().cast_mut() } else { c"length".as_ptr().cast_mut() } , label:  if ! curve .is_null() { wide_ptr!("Radius") } else { wide_ptr!("Length") } , type_: POSITIVE, initial: 0.0f64, min: 1.0f64, max: 1000000.0f64, ..Default::default() }, Setting { page: wide_ptr!("Geometry"), path:  if ! curve .is_null() { c"curve.facet".as_ptr().cast_mut() } else { c"angle".as_ptr().cast_mut() } , label:  if ! curve .is_null() { wide_ptr!("Facet angle (degrees)") } else { wide_ptr!("Angle (degrees)") } , type_:  if ! curve .is_null() { REAL_VALUE } else { DEGREES } , initial: 7.5f64, min:  if ! curve .is_null() { 0.5f64 } else { ( -360i32  as f64) } , max:  (if ! curve .is_null() { 180 } else { 360 }) as f64 , ..Default::default() }, Setting { page: wide_ptr!("Geometry"), path: c"lock".as_ptr().cast_mut(), label: wide_ptr!("Keep fixed"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"start=Start|center=Center|end=End".as_ptr().cast_mut(), ..Default::default() }];
    let mut ui: Inspector = Inspector {
        title: if !curve.is_null() {
            wide_ptr!("Curved Wall Specification")
        } else {
            wide_ptr!("Wall Specification")
        },
        target: data,
        fields: &raw mut f as *mut Setting,
        count: (((size_of::<[Setting; 46]>() / size_of::<Setting>()) as i32)
            - (if !curve.is_null() { 1 } else { 0 })),
        ..Default::default()
    };
    if inspect_settings(&raw mut ui) {
        let mut ok: bool = true;
        let roof: *mut Json = get(data, c"roof".as_ptr().cast_mut());
        if is(
            get(roof, c"roofReturn".as_ptr().cast_mut()),
            c"style".as_ptr().cast_mut(),
            c"none".as_ptr().cast_mut(),
        ) {
            unset(roof, c"roofReturn".as_ptr().cast_mut());
        }
        if (*text(roof, c"bayRoof".as_ptr().cast_mut())) == 0 {
            unset(roof, c"bayRoof".as_ptr().cast_mut());
        }
        if !curve.is_null() {
            select_curve(w);
        }
        let n: i32 = if !curve.is_null() {
            selection_count()
        } else {
            1
        };
        let new_type: bool = !is(
            data,
            c"typeId".as_ptr().cast_mut(),
            text(w, c"typeId".as_ptr().cast_mut()),
        );
        {
            let mut i: i32 = 0;
            'cycle1: while i < n {
                {
                    let part: *mut Json = if !curve.is_null() { selected_at(i) } else { w };
                    if new_type {
                        let type_: *mut Json =
                            find_id(types, text(data, c"typeId".as_ptr().cast_mut()));
                        if type_.is_null() || type_width(type_) <= 0.0f64 {
                            ok = false;
                            break 'cycle1;
                        }
                        setstr(part, c"typeId".as_ptr().cast_mut(), id(type_));
                        setnum(part, c"thickness".as_ptr().cast_mut(), type_width(type_));
                        unset(part, c"typeAuto".as_ptr().cast_mut());
                    } else if fabs(
                        num(data, c"thickness".as_ptr().cast_mut())
                            - num(part, c"thickness".as_ptr().cast_mut()),
                    ) > 1e-06f64
                    {
                        setnum(
                            part,
                            c"thickness".as_ptr().cast_mut(),
                            num(data, c"thickness".as_ptr().cast_mut()),
                        );
                        unset(part, c"typeAuto".as_ptr().cast_mut());
                    }
                    setnum(
                        part,
                        c"height".as_ptr().cast_mut(),
                        num(data, c"height".as_ptr().cast_mut()),
                    );
                    if flag(data, c"sloped".as_ptr().cast_mut()) {
                        setnum(
                            part,
                            c"heightB".as_ptr().cast_mut(),
                            num(data, c"heightB".as_ptr().cast_mut()),
                        );
                    } else {
                        unset(part, c"heightB".as_ptr().cast_mut());
                    }
                    if (flag(data, c"retainFraming".as_ptr().cast_mut()) as i32)
                        != (flag(part, c"retainFraming".as_ptr().cast_mut()) as i32)
                        && !retain_frame(
                            plan(),
                            FRAME_WALL,
                            part,
                            flag(data, c"retainFraming".as_ptr().cast_mut()),
                        )
                    {
                        ok = false;
                        break 'cycle1;
                    }
                    let mut keys: [*mut i8; 16] = [
                        c"bearing".as_ptr().cast_mut(),
                        c"hatch".as_ptr().cast_mut(),
                        c"noRoomDef".as_ptr().cast_mut(),
                        c"reverseLayers".as_ptr().cast_mut(),
                        c"roof".as_ptr().cast_mut(),
                        c"lock".as_ptr().cast_mut(),
                        c"bearingFooting".as_ptr().cast_mut(),
                        c"footing".as_ptr().cast_mut(),
                        c"footingWidth".as_ptr().cast_mut(),
                        c"footingDepth".as_ptr().cast_mut(),
                        c"footingAlign".as_ptr().cast_mut(),
                        c"footingOffset".as_ptr().cast_mut(),
                        c"sillPlate".as_ptr().cast_mut(),
                        c"sillWidth".as_ptr().cast_mut(),
                        c"sillHeight".as_ptr().cast_mut(),
                        c"sillCount".as_ptr().cast_mut(),
                    ];
                    {
                        let mut k: i32 = 0;
                        while (k < ((size_of::<[*mut i8; 16]>() / size_of::<*mut i8>()) as i32)) {
                            if !get(data, keys[k as usize]).is_null() {
                                put(part, keys[k as usize], copy(get(data, keys[k as usize])));
                            }
                            k += 1;
                        }
                    }
                    if (*text(part, c"hatch".as_ptr().cast_mut())) == 0 {
                        unset(part, c"hatch".as_ptr().cast_mut());
                    }
                    if flag(data, c"split".as_ptr().cast_mut()) {
                        let pony: *mut Json = copy(get(data, c"pony".as_ptr().cast_mut()));
                        if num(pony, c"height".as_ptr().cast_mut())
                            >= num(part, c"height".as_ptr().cast_mut())
                        {
                            ok = false;
                        }
                        put(part, c"pony".as_ptr().cast_mut(), pony);
                    } else {
                        unset(part, c"pony".as_ptr().cast_mut());
                    }
                }
                i += 1;
            }
        }
        if (ok as i32) != 0 && !curve.is_null() {
            let c: *mut Json = get(data, c"curve".as_ptr().cast_mut());
            let r: f64 = num(c, c"r".as_ptr().cast_mut());
            let facet: f64 = number(c, c"facet".as_ptr().cast_mut(), 7.5f64);
            if fabs(r - num(curve, c"r".as_ptr().cast_mut())) > 0.0001f64
                || fabs(facet - number(curve, c"facet".as_ptr().cast_mut(), 7.5f64)) > 0.0001f64
            {
                ok = revise_curve(w, r, facet);
            }
        } else if ok {
            let mut a: V = pt(w, c"a".as_ptr().cast_mut());
            let d: V = vec(w);
            let delta: V = rotate(
                v(num(data, c"length".as_ptr().cast_mut()), 0.0f64),
                -num(data, c"angle".as_ptr().cast_mut()),
            );
            let anchor: f64 = if (is(
                data,
                c"lock".as_ptr().cast_mut(),
                c"end".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                1.0f64
            } else {
                (if (is(
                    data,
                    c"lock".as_ptr().cast_mut(),
                    c"center".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                {
                    0.5f64
                } else {
                    0.0f64
                })
            };
            a = add(a, mul(sub(d, delta), anchor));
            if dist(d, delta) > 1e-06f64 {
                ok = stretch_wall(
                    plan(),
                    w,
                    a,
                    add(a, delta),
                    true,
                    None,
                    null_mut::<c_void>(),
                );
            }
        }
        changed(ok);
    }
    drop(data);
    return true;
}

// Only the modal registration owns a reference to this draft. A list selection
// is an index, never a pointer into an array that can be compacted or replaced.
struct TypeEditor {
    layout: DialogLayout,
    host: *mut c_void,
    list: *mut c_void,
    grid: *mut c_void,
    types: json::Owned,
    exterior: i32,
    interior: i32,
    usage: std::collections::HashMap<CString, usize>,
    pony: [CString; 2],
    index: i32,
    layer: i32,
    headline_dirty: bool,
    original_width: [u16; 80],
}

const TYPE_USES: [&CStr; 5] = [
    c"exterior",
    c"interior",
    c"foundation",
    c"railing",
    c"other",
];
const USE_LABELS: [&[u16]; 5] = [
    wide_str!("Exterior wall"),
    wide_str!("Interior wall"),
    wide_str!("Foundation wall"),
    wide_str!("Railing"),
    wide_str!("Other"),
];

const STUD_SIZES: [(&CStr, f64); 6] = [
    (c"2x3", 2.5),
    (c"2x4", 3.5),
    (c"2x6", 5.5),
    (c"2x8", 7.25),
    (c"2x10", 9.25),
    (c"2x12", 11.25),
];

fn type_title(types: PlanRef<'_>, edited: PlanRef<'_>, name: &CStr, duplicate: bool) -> CString {
    let mut base = [0; 400];
    write_wide(&mut base, name);
    let mut root = wide_content(&base).to_vec();
    if root.is_empty() {
        root.extend("New Wall Type".encode_utf16());
    }
    if duplicate {
        if root.last() == Some(&u16::from(b')')) {
            if let Some(mut i) = root.iter().rposition(|&ch| ch == u16::from(b'(')) {
                while i > 0 && wide_space(root[i - 1]) {
                    i -= 1;
                }
                if i != 0 {
                    root.truncate(i);
                }
            }
        }
        root.extend(" Copy".encode_utf16());
    }
    let mut candidate = root.clone();
    let mut number = 1;
    while types.children().any(|other| {
        if other.same_node(edited) {
            return false;
        }
        let mut test = [0; 512];
        write_wide(&mut test, other.text(c"name"));
        same_windows_text(&candidate, &test)
    }) {
        number += 1;
        candidate.truncate(root.len());
        candidate.extend(format!(" {number}").encode_utf16());
    }
    // The bounded input stopped at the first zero and the suffix has none.
    CString::new(String::from_utf16_lossy(&candidate)).unwrap_or_default()
}

fn default_layers(mut t: PlanEdit<'_>) {
    t.set_text(c"use", c"interior");
    t.set_number(c"main", 1.0);
    t.default_array(c"layers");
    let mut layers = t.field(c"layers");
    for stud in [false, true, false] {
        let mut l = layers.append_object();
        l.set_text(c"name", if stud { c"2x4 Studs" } else { c"Drywall" });
        l.set_text(c"role", if stud { c"framing" } else { c"standard" });
        l.set_text(c"material", if stud { c"lumber-spf" } else { c"drywall" });
        l.set_number(c"thickness", if stud { 3.5 } else { 0.5 });
        if stud {
            l.set_text(c"stud", c"2x4");
            l.set_number(c"spacing", 16.0);
        }
    }
}

impl TypeEditor {
    fn new(plan: PlanRef<'_>) -> Option<Self> {
        let types = plan.field(c"wallTypes");
        if types.kind() != ARRAY || types.count() == 0 {
            return None;
        }
        let settings = plan.settings();
        let find = |key| {
            types
                .children()
                .position(|t| t.id() == settings.text(key))
                .map(|i| i as i32)
        };
        let exterior = find(c"exteriorWallType").unwrap_or(0);
        let interior = find(c"interiorWallType").unwrap_or(exterior);
        let mut usage = std::collections::HashMap::new();
        for wall in plan.field(c"walls").children() {
            let main = wall.text(c"typeId");
            let lower = wall.field(c"pony").text(c"lowerTypeId");
            if !main.is_empty() {
                *usage.entry(main.to_owned()).or_default() += 1;
            }
            if !lower.is_empty() && lower != main {
                *usage.entry(lower.to_owned()).or_default() += 1;
            }
        }
        let pony = settings.field(c"ponyDefaults");
        Some(Self {
            types: types.duplicate()?,
            exterior,
            interior,
            usage,
            pony: [c"lowerTypeId", c"upperTypeId"].map(|name| pony.text(name).to_owned()),
            index: exterior,
            layer: 0,
            headline_dirty: false,
            original_width: [0; 80],
            layout: DialogLayout::default(),
            host: null_mut(),
            list: null_mut(),
            grid: null_mut(),
        })
    }

    fn current(&self) -> PlanRef<'_> {
        self.types.view().at(self.index)
    }

    fn layers(&self) -> PlanRef<'_> {
        self.current().field(c"layers")
    }

    fn uses(&self, t: PlanRef<'_>) -> usize {
        self.usage.get(t.id()).copied().unwrap_or(0)
    }

    fn used(&self, index: i32) -> bool {
        let t = self.types.view().at(index);
        t.is_null()
            || index == self.exterior
            || index == self.interior
            || self.uses(t) > 0
            || self.pony.iter().any(|id| id.as_c_str() == t.id())
    }

    fn create(&mut self, copy: bool) {
        let types = self.types.view();
        if types.count() >= MAX_WALL_TYPES {
            return;
        }
        let mut draft = if copy {
            let Some(t) = self.current().duplicate() else {
                return;
            };
            t
        } else {
            json::Owned::empty_object()
        };
        let title = type_title(types, PlanRef::empty(), draft.view().text(c"name"), copy);
        draft.edit().set_text(c"id", &entity_name(b'w'));
        draft.edit().set_text(c"name", &title);
        if !copy {
            default_layers(draft.edit());
        }
        if self.types.edit().append_owned(draft) {
            self.index = self.types.view().count() - 1;
        }
    }

    fn removals(&self, bulk: bool) -> Option<(Vec<bool>, Vec<u16>)> {
        let types = self.types.view();
        let keep: Vec<_> = (0..types.count())
            .map(|i| (!bulk && i != self.index) || self.used(i))
            .collect();
        let n = keep.iter().filter(|&&k| !k).count();
        if n == 0 || n >= keep.len() {
            return None;
        }
        let mut prompt = Vec::new();
        let mut name = [0; 512];
        if bulk {
            let plural = if n == 1 { "" } else { "s" };
            prompt.extend(format!("Delete {n} unused wall type{plural}?").encode_utf16());
            for (i, &retained) in keep.iter().enumerate() {
                if retained {
                    continue;
                }
                write_wide(&mut name, types.at(i as i32).text(c"name"));
                let row = wide_content(&name);
                if prompt.len() + row.len() + 16 >= 2048 || i > 36 {
                    prompt.extend("\n...".encode_utf16());
                    break;
                }
                prompt.push(10);
                prompt.extend_from_slice(row);
            }
        } else {
            write_wide(&mut name, self.current().text(c"name"));
            prompt.extend("Delete the wall type \"".encode_utf16());
            prompt.extend_from_slice(wide_content(&name));
            prompt.extend("\"?".encode_utf16());
        }
        prompt.push(0);
        Some((keep, prompt))
    }

    fn retain(&mut self, keep: &[bool]) {
        if keep.len() != self.types.view().count() as usize
            || keep
                .iter()
                .enumerate()
                .any(|(i, &keep)| !keep && self.used(i as i32))
        {
            return;
        }
        let remap = |index: i32| {
            let i = index as usize;
            if keep.get(i) == Some(&true) {
                keep[..i].iter().filter(|&&v| v).count() as i32
            } else {
                0
            }
        };
        self.index = remap(self.index);
        self.exterior = remap(self.exterior);
        self.interior = remap(self.interior);
        self.types.edit().retain_slots(keep);
    }

    fn apply(self, mut plan: PlanEdit<'_>) -> bool {
        let types = self.types.view();
        let exterior = types.at(self.exterior);
        let interior = types.at(self.interior);
        let settings = plan.view().settings();
        if exterior.is_null()
            || interior.is_null()
            || (types.stamp(0) == plan.view().field(c"wallTypes").stamp(0)
                && settings.is(c"exteriorWallType", exterior.id())
                && settings.is(c"interiorWallType", interior.id()))
        {
            return false;
        }
        let mut settings = plan.field(c"settings");
        settings.set_text(c"exteriorWallType", exterior.id());
        settings.set_text(c"interiorWallType", interior.id());
        settings.set_number(c"exteriorWallThickness", wall_width(exterior));
        settings.set_number(c"interiorWallThickness", wall_width(interior));
        let mut walls = plan.field(c"walls");
        for i in 0..walls.view().count() {
            let mut w = walls.at(i);
            let name = w.view().text(c"typeId");
            if name.is_empty() {
                continue;
            }
            let width = wall_width(types.find_id(name));
            if width > 0.0 && (width - w.view().num(c"thickness")).abs() > 1e-6 {
                w.set_number(c"thickness", width);
            }
        }
        plan.replace(c"wallTypes", self.types);
        true
    }
}

fn field_text(display: &[u16]) -> Option<CString> {
    let text = wide_content(display);
    let first = text.iter().position(|&c| !wide_space(c))?;
    let last = text.iter().rposition(|&c| !wide_space(c))?;
    CString::new(String::from_utf16(&text[first..=last]).ok()?).ok()
}

impl TypeEditor {
    fn read_headline(
        &mut self,
        name: &[u16],
        width: &[u16],
        kind: i32,
        units: i32,
    ) -> Result<(), (i32, &'static [u16])> {
        let t = self.current();
        let main = t.num(c"main") as i32;
        let middle = self.layers().at(main);
        if middle.is_null() {
            return Err((
                18,
                wide_str!("Keep one main layer at least 1/16 inch thick."),
            ));
        }
        let name = field_text(name)
            .ok_or((16, wide_str!("Enter a name for this wall type.").as_slice()))?;
        let title = (!t.is(c"name", &name)).then(|| type_title(self.types.view(), t, &name, false));
        let new_width = if wide_content(width) == wide_content(&self.original_width) {
            None
        } else {
            let total = field_text(width)
                .and_then(|s| field_number(&s, POSITIVE, units))
                .filter(|&x| x > 0.0 && x <= 1200.0)
                .ok_or((
                    18,
                    wide_str!("Enter a total thickness between 1/16 inch and 100 feet.").as_slice(),
                ))?;
            let adjusted = (middle.num(c"thickness") + total) - wall_width(t);
            if !adjusted.is_finite() || adjusted < 0.0625 - 1e-7 {
                return Err((
                    18,
                    wide_str!("This thickness leaves less than 1/16 inch for the main layer."),
                ));
            }
            Some((adjusted * 10000.0).round() * 0.0001)
        };
        let mut types = self.types.edit();
        let mut t = types.at(self.index);
        if let Some(adjusted) = new_width {
            t.field(c"layers")
                .at(main)
                .set_number(c"thickness", adjusted);
        }
        if let Some(title) = title {
            t.set_text(c"name", &title);
        }
        if let Some(&usage) = TYPE_USES.get(kind as usize) {
            if usage != c"other" || !t.view().field(c"use").is_null() {
                t.set_text(c"use", usage);
            }
        }
        self.headline_dirty = false;
        Ok(())
    }
}

unsafe fn read_type(d: &mut TypeEditor, window: DialogWindow<'_>) -> bool {
    if !d.headline_dirty {
        return true;
    }
    let h = window.handle;
    let mut name = [0; 512];
    let mut width = [0; 256];
    // SAFETY: both buffers are local, with capacities in UTF-16 units.
    unsafe { GetDlgItemTextW(h, 16, name.as_mut_ptr(), name.len() as i32) };
    if !window.is_live() {
        return false;
    }
    unsafe { GetDlgItemTextW(h, 18, width.as_mut_ptr(), width.len() as i32) };
    if !window.is_live() {
        return false;
    }
    let kind = unsafe { SendDlgItemMessageW(h, 17, 327, 0, 0) } as i32;
    if !window.is_live() {
        return false;
    }
    let units = plan_units(unsafe { PlanRef::from_raw(plan()) });
    if let Err((child, reason)) = d.read_headline(&name, &width, kind, units) {
        // SAFETY: each validation error uses a static terminated string.
        unsafe { SetDlgItemTextW(h, 31, reason.as_ptr().cast_mut()) };
        if window.is_live() {
            unsafe { SetFocus(GetDlgItem(h, child)) };
        }
        if window.is_live() {
            unsafe { SendDlgItemMessageW(h, child, 177, 0, -1) };
        }
        return false;
    }
    true
}

fn layer_buttons_enabled(t: PlanRef<'_>, k: i32) -> [bool; 7] {
    let layers = t.field(c"layers");
    let n = layers.count();
    let layer = layers.at(k);
    let valid = !layer.is_null();
    [
        valid,
        valid && t.num(c"main") != f64::from(k) && layer.num(c"thickness") >= 0.0625,
        valid && k > 0,
        valid && k + 1 < n,
        valid && n < 64,
        valid && n > 1,
        n < 64,
    ]
}

unsafe fn layer_buttons(d: &TypeEditor, window: DialogWindow<'_>) {
    let h = window.handle;
    for (i, enabled) in layer_buttons_enabled(d.current(), d.layer)
        .into_iter()
        .enumerate()
    {
        if !window.is_live() {
            return;
        }
        unsafe { EnableWindow(GetDlgItem(h, 23 + i as i32), i32::from(enabled)) };
    }
    if window.is_live() {
        unsafe { InvalidateRect(GetDlgItem(h, 30), null_mut(), 0) };
    }
}

fn layer_cells(
    l: PlanRef<'_>,
    main: bool,
    plan: PlanRef<'_>,
    library: PlanRef<'_>,
) -> [Vec<u16>; 7] {
    let role = l.text(c"role");
    let air = role == c"air";
    let thickness = plan_length_text(plan, l.num(c"thickness"));
    let mut name = [0; 1024];
    let mut material = [0; 1024];
    write_wide(&mut name, l.text(c"name"));
    if !air {
        let id = l.text(c"material");
        let def = material_named(library, plan, id);
        write_wide(
            &mut material,
            if def.is_null() { id } else { def.text(c"name") },
        );
    }
    let role_label = match role.to_bytes() {
        b"air" => "Air gap",
        b"framing" => "Framing",
        b"cladding" => "Cladding",
        _ => "Standard",
    };
    let stud = if role == c"framing" {
        let mut size = [0; 64];
        write_wide(&mut size, l.text(c"stud"));
        format!(
            "{} @ {}",
            String::from_utf16_lossy(wide_content(&size)),
            plan_length_text(plan, l.number(c"spacing", 16.0))
        )
    } else {
        String::new()
    };
    let insulation = if air {
        ""
    } else if l.flag(c"insulation") {
        "Yes"
    } else {
        "No"
    };
    let label = |s: &str| s.encode_utf16().chain([0]).collect();
    [
        label(if main { "Yes" } else { "" }),
        name[..=wide_content(&name).len()].to_vec(),
        label(&thickness),
        material[..=wide_content(&material).len()].to_vec(),
        label(role_label),
        label(&stud),
        label(insulation),
    ]
}

unsafe fn select_layer(d: &TypeEditor, window: DialogWindow<'_>) {
    if !window.is_live() || d.layers().at(d.layer).is_null() {
        return;
    }
    let mut item = tagLVITEMW {
        stateMask: 3,
        state: 3,
        ..Default::default()
    };
    // SAFETY: the list reads the state immediately and never stores its address.
    unsafe { SendMessageW(d.grid, 4096 + 43, d.layer as u64, (&raw mut item) as i64) };
    if window.is_live() {
        unsafe { SendMessageW(d.grid, 4096 + 19, d.layer as u64, 0) };
    }
}

unsafe fn fill_layers(d: &mut TypeEditor, window: DialogWindow<'_>) {
    let grid = d.grid;
    let main = d.current().num(c"main");
    if !window.is_live() {
        return;
    }
    unsafe { SendMessageW(grid, 11, 0, 0) };
    if !window.is_live() {
        return;
    }
    unsafe { SendMessageW(grid, 4096 + 9, 0, 0) };
    for (i, layer) in d.layers().children().enumerate() {
        if !window.is_live() {
            return;
        }
        // SAFETY: the plan and catalog are only read while preparing owned cells.
        let cells = unsafe {
            layer_cells(
                layer,
                main == i as f64,
                PlanRef::from_raw(plan()),
                PlanRef::from_raw(scene_library().data),
            )
        };
        unsafe { insert_report_row(grid, cells.each_ref().map(Vec::as_slice)) };
    }
    d.layer = d.layer.clamp(0, (d.layers().count() - 1).max(0));
    unsafe { select_layer(d, window) };
    if window.is_live() {
        unsafe { SendMessageW(grid, 11, 1, 0) };
    }
    if window.is_live() {
        unsafe {
            InvalidateRect(grid, null_mut(), 1);
            layer_buttons(d, window);
        }
    }
}

impl TypeEditor {
    fn labels(&self, plan: PlanRef<'_>) -> Vec<Vec<u16>> {
        self.types
            .view()
            .children()
            .enumerate()
            .map(|(i, t)| {
                let mut name = [0; 512];
                write_wide(&mut name, t.text(c"name"));
                let mut label = wide_content(&name).to_vec();
                label.extend("  ".encode_utf16());
                label.extend(plan_length_text(plan, wall_width(t)).encode_utf16());
                if i as i32 == self.exterior {
                    label.extend("  (ext.)".encode_utf16());
                }
                if i as i32 == self.interior {
                    label.extend("  (int.)".encode_utf16());
                }
                label.push(0);
                label
            })
            .collect()
    }
}

unsafe fn list_extent(list: *mut c_void, font: *mut c_void, labels: &[Vec<u16>]) -> i32 {
    // SAFETY: only measure the strings here. No messages are sent while the
    // window DC is borrowed or while its original font is displaced.
    let Some(dc) = (unsafe { ClientDc::acquire(list) }) else {
        return 0;
    };
    let Some(_saved) = (unsafe { SavedDc::save(dc.raw()) }) else {
        return 0;
    };
    if !font.is_null() {
        unsafe { SelectObject(dc.raw(), font) };
    }
    let mut extent = 0;
    for label in labels {
        let mut size = tagSIZE::default();
        let Ok(n) = i32::try_from(wide_content(label).len()) else {
            continue;
        };
        if unsafe { GetTextExtentPoint32W(dc.raw(), label.as_ptr().cast_mut(), n, &mut size) } != 0
        {
            extent = extent.max(size.cx);
        }
    }
    extent
}

unsafe fn show_type(d: &mut TypeEditor, window: DialogWindow<'_>, reset_layer: bool) {
    if !window.is_live() {
        return;
    }
    let h = window.handle;
    let list = d.list;
    let top = unsafe { SendMessageW(list, 398, 0, 0) } as i32;
    if !window.is_live() {
        return;
    }
    let font = unsafe { SendMessageW(list, 49, 0, 0) } as *mut c_void;
    if !window.is_live() {
        return;
    }
    // SAFETY: no borrow of the active plan spans a control notification.
    let labels = d.labels(unsafe { PlanRef::from_raw(plan()) });
    let extent = unsafe { list_extent(list, font, &labels) };
    let n = d.types.view().count();
    unsafe { SendMessageW(list, 11, 0, 0) };
    if !window.is_live() {
        return;
    }
    unsafe { SendMessageW(list, 388, 0, 0) };
    for label in labels {
        if !window.is_live() {
            return;
        }
        // SAFETY: the list copies this terminated label synchronously.
        unsafe { SendMessageW(list, 384, 0, label.as_ptr() as i64) };
    }
    for (msg, wp) in [
        (404, extent.saturating_add(12)),
        (407, top.clamp(0, (n - 1).max(0))),
        (390, d.index),
        (11, 1),
    ] {
        if !window.is_live() {
            return;
        }
        unsafe { SendMessageW(list, msg, wp as u64, 0) };
    }
    if !window.is_live() {
        return;
    }
    unsafe { InvalidateRect(list, null_mut(), 1) };
    let t = d.current();
    let mut name = [0; 512];
    write_wide(&mut name, t.text(c"name"));
    let use_ = TYPE_USES
        .iter()
        .position(|usage| t.is(c"use", usage))
        .unwrap_or(TYPE_USES.len() - 1);
    let used = d.uses(t);
    let usage: Vec<_> = format!(
        "Used by {used} wall{} in this plan.",
        if used == 1 { "" } else { "s" }
    )
    .encode_utf16()
    .chain([0])
    .collect();
    let exterior = d.index == d.exterior;
    let interior = d.index == d.interior;
    let length = plan_length_text(unsafe { PlanRef::from_raw(plan()) }, wall_width(t));
    let main = t.num(c"main") as i32;
    d.original_width.fill(0);
    append_wide(&mut d.original_width, &length);
    let titles: [(i32, &[u16]); 6] = [
        (16, &name), (18, &d.original_width), (20, &usage),
        (21, if exterior { wide_str!("Exterior default") } else { wide_str!("Set as exterior default") }),
        (22, if interior { wide_str!("Interior default") } else { wide_str!("Set as interior default") }),
        (31, wide_str!("Changing the total thickness adjusts the main layer. Double-click a layer to edit it.")),
    ];
    for (id, text) in titles {
        if !window.is_live() {
            return;
        }
        // SAFETY: these labels remain terminated and live through each message.
        unsafe { SetDlgItemTextW(h, id, text.as_ptr().cast_mut()) };
    }
    if !window.is_live() {
        return;
    }
    unsafe { SendDlgItemMessageW(h, 17, 334, use_ as u64, 0) };
    for (id, enabled) in [
        (21, !exterior),
        (22, !interior),
        (12, n < MAX_WALL_TYPES),
        (13, n < MAX_WALL_TYPES),
        (14, n > 1 && !d.used(d.index)),
        (15, (0..n).any(|i| !d.used(i))),
    ] {
        if !window.is_live() {
            return;
        }
        unsafe { EnableWindow(GetDlgItem(h, id), i32::from(enabled)) };
    }
    if reset_layer {
        d.layer = main;
    }
    unsafe { fill_layers(d, window) };
    d.headline_dirty = false;
}

fn nearest_stud(depth: f64) -> usize {
    let mut best = 0;
    for (index, &(_, size)) in STUD_SIZES.iter().enumerate().skip(1) {
        if (size - depth).abs() < (STUD_SIZES[best].1 - depth).abs() {
            best = index;
        }
    }
    best
}

struct LayerEdit {
    initial: json::Owned,
    previous: CString,
}

#[derive(Default, Debug, PartialEq)]
struct LayerControls {
    framed: bool,
    air: bool,
    depth_changed: bool,
    name_changed: bool,
}

impl LayerEdit {
    fn update(&mut self, mut changes: PlanEdit<'_>) -> LayerControls {
        let base = self.initial.view();
        let effective = |name| {
            let change = changes.view().field(name);
            if change.is_null() {
                base.text(name)
            } else {
                change.as_text()
            }
        };
        let role = effective(c"role");
        let mut controls = LayerControls {
            framed: role == c"framing",
            air: role == c"air",
            ..Default::default()
        };
        let stud = changes.view().text(c"stud");
        if !controls.framed || stud.is_empty() || stud == self.previous.as_c_str() {
            return controls;
        }
        let Some(&(next, depth)) = STUD_SIZES.iter().find(|(name, _)| *name == stud) else {
            return controls;
        };
        let name = effective(c"name");
        let caption = if self.previous.is_empty() {
            None
        } else {
            name.to_bytes()
                .strip_prefix(self.previous.as_bytes())
                .and_then(|suffix| {
                    let mut text = next.to_bytes().to_vec();
                    text.extend_from_slice(suffix);
                    CString::new(text).ok()
                })
        };
        self.previous = next.to_owned();
        changes.set_number(c"thickness", depth);
        controls.depth_changed = true;
        if let Some(title) = caption {
            changes.set_text(c"name", &title);
            controls.name_changed = true;
        }
        controls
    }
}

/// # Safety
/// Only the synchronous Wall Layer inspector calls this function. Its
/// context is the LayerEdit below and its change tree is editable here.
unsafe extern "C" fn layer_controls(h: *mut c_void, changes: *mut Json, context: *mut c_void) {
    if context.is_null() || changes.is_null() || !on_editor_thread() {
        return;
    }
    // SAFETY: inspect_settings prevents nested edit callbacks for this
    // form. End both borrows before asking Windows to refresh any fields.
    let controls =
        unsafe { (&mut *context.cast::<LayerEdit>()).update(PlanEdit::from_raw(changes)) };
    unsafe {
        enable_inspector_field(h, c"material".as_ptr().cast_mut(), !controls.air);
        enable_inspector_field(h, c"insulation".as_ptr().cast_mut(), !controls.air);
        enable_inspector_field(h, c"stud".as_ptr().cast_mut(), controls.framed);
        enable_inspector_field(h, c"spacing".as_ptr().cast_mut(), controls.framed);
        if controls.depth_changed {
            refresh_inspector_field(h, c"thickness".as_ptr().cast_mut());
        }
        if controls.name_changed {
            refresh_inspector_field(h, c"name".as_ptr().cast_mut());
        }
    }
}

fn new_layer() -> json::Owned {
    let mut layer = json::Owned::empty_object();
    let mut row = layer.edit();
    row.set_text(c"name", c"New Layer");
    row.set_text(c"role", c"standard");
    row.set_number(c"thickness", 0.5);
    row.set_text(c"material", c"drywall");
    layer
}

fn finish_layer(mut row: PlanEdit<'_>, other_width: f64) -> bool {
    let thickness = row.view().num(c"thickness");
    let total = other_width + thickness;
    if !(0.0625..=1200.0).contains(&total)
        || row
            .view()
            .text(c"name")
            .to_bytes()
            .iter()
            .all(|b| matches!(b, b' ' | b'\t' | b'\r' | b'\n'))
    {
        return false;
    }
    if row.view().is(c"role", c"framing") {
        if row.view().text(c"stud").is_empty() {
            row.set_text(c"stud", STUD_SIZES[nearest_stud(thickness)].0);
        }
        if row.view().num(c"spacing") <= 0.0 {
            row.set_number(c"spacing", 16.0);
        }
    } else {
        row.unset(c"stud");
        row.unset(c"spacing");
    }
    if !row.view().flag(c"insulation") || row.view().is(c"role", c"air") {
        row.unset(c"insulation");
    }
    true
}

unsafe fn edit_type_layer(d: &mut TypeEditor, window: DialogWindow<'_>, add: bool) {
    let layers = d.layers();
    let n = layers.count();
    let mut draft = if add {
        if n >= 64 {
            return;
        }
        new_layer()
    } else {
        let Some(copy) = layers.at(d.layer).duplicate() else {
            return;
        };
        copy
    };
    let other_width = wall_width(d.current())
        - if add {
            0.0
        } else {
            draft.view().num(c"thickness")
        };
    let main = !add && d.current().num(c"main") == f64::from(d.layer);
    // SAFETY: material_list returns a detached choice list. Keep it alive
    // together with the settings and the draft for the whole modal session.
    let Some(mut sources) = (unsafe { json::Owned::take_root(material_list()) }) else {
        return;
    };
    if sources.view().find_id(c"default").is_null() {
        let mut rows = sources.edit();
        let mut row = rows.append_object();
        row.set_text(c"label", c"Default");
        row.set_text(c"hint", c"");
        row.set_text(c"id", c"default");
    }
    let Some(initial) = draft.view().duplicate() else {
        return;
    };
    let mut edit = LayerEdit {
        initial,
        previous: draft.view().text(c"stud").to_owned(),
    };
    let sizes = nearest_stud(draft.view().num(c"thickness"));
    let mut fields = [
        Setting {
            path: c"name".as_ptr().cast_mut(),
            label: wide_ptr!("Name"),
            type_: LABEL,
            ..Setting::EMPTY
        },
        Setting {
            path: c"thickness".as_ptr().cast_mut(),
            label: wide_ptr!("Thickness"),
            type_: if main { POSITIVE } else { DISTANCE },
            initial: 0.5,
            min: if main { 0.0625 } else { 0.0 },
            max: 1200.0,
            ..Setting::EMPTY
        },
        Setting {
            path: c"role".as_ptr().cast_mut(),
            label: wide_ptr!("Role"),
            type_: CHOICE,
            options: c"standard=Standard|framing=Framing|cladding=Cladding|air=Air gap"
                .as_ptr()
                .cast_mut(),
            ..Setting::EMPTY
        },
        Setting {
            path: c"material".as_ptr().cast_mut(),
            label: wide_ptr!("Material"),
            type_: CHOICE,
            items: sources.as_mut_ptr(),
            ..Setting::EMPTY
        },
        Setting {
            path: c"stud".as_ptr().cast_mut(),
            label: wide_ptr!("Stud size"),
            type_: CHOICE,
            initial: sizes as f64,
            options: c"2x3|2x4|2x6|2x8|2x10|2x12".as_ptr().cast_mut(),
            ..Setting::EMPTY
        },
        Setting {
            path: c"spacing".as_ptr().cast_mut(),
            label: wide_ptr!("Stud spacing"),
            type_: POSITIVE,
            initial: 16.0,
            min: 1.0,
            max: 240.0,
            ..Setting::EMPTY
        },
        Setting {
            path: c"insulation".as_ptr().cast_mut(),
            label: wide_ptr!("Insulated"),
            type_: CHECK_BOX,
            ..Setting::EMPTY
        },
    ];
    for field in &mut fields {
        field.page = wide_ptr!("Layer");
    }
    while window.is_live() {
        let mut ui = Inspector {
            title: wide_ptr!("Wall Layer"),
            target: draft.as_mut_ptr(),
            fields: fields.as_mut_ptr(),
            count: fields.len() as i32,
            owner: window.handle,
            context: (&raw mut edit).cast(),
            on_edit: Some(layer_controls),
            ..Default::default()
        };
        // SAFETY: the inspector borrows its isolated working copy, choices,
        // descriptors and context synchronously. No parent array slot escapes.
        if !unsafe { inspect_settings(&mut ui) } || !window.is_live() {
            return;
        }
        if !finish_layer(draft.edit(), other_width) {
            unsafe {
                native_prompt(window.handle, wide_ptr!("Enter a layer name and keep the total thickness between 1/16 inch and 100 feet."), wide_ptr!("Wall Layer"), 48)
            };
            let Some(initial) = draft.view().duplicate() else {
                return;
            };
            edit.initial = initial;
            continue;
        }
        let mut types = d.types.edit();
        let mut t = types.at(d.index);
        let mut layers = t.field(c"layers");
        if add {
            if layers.append_owned(draft) {
                d.layer = n;
            }
        } else {
            layers.exchange(d.layer, draft);
        }
        break;
    }
}

#[derive(Debug, PartialEq)]
enum LayerError {
    TooThick,
    MissingMain,
}

impl TypeEditor {
    fn adjust_layer(&mut self, cmd: i32) -> Result<(), LayerError> {
        let k = self.layer;
        let t = self.current();
        let mut main = t.num(c"main") as i32;
        let layers = self.layers();
        let n = layers.count();
        let layer = layers.at(k);
        if layer.is_null() {
            return Ok(());
        }
        match cmd {
            24 if layer.num(c"thickness") >= 0.0625 => main = k,
            25 | 26 => {
                let to = if cmd == 25 { k - 1 } else { k + 1 };
                if !self
                    .types
                    .edit()
                    .at(self.index)
                    .field(c"layers")
                    .swap_slots(k, to)
                {
                    return Ok(());
                }
                if main == k {
                    main = to;
                } else if main == to {
                    main = k;
                }
                self.layer = to;
            }
            27 if n < 64 => {
                if wall_width(t) + layer.num(c"thickness") > 1200.0 {
                    return Err(LayerError::TooThick);
                }
                let Some(clone) = layer.duplicate() else {
                    return Ok(());
                };
                if !self
                    .types
                    .edit()
                    .at(self.index)
                    .field(c"layers")
                    .insert_owned(k + 1, clone)
                {
                    return Ok(());
                }
                if main > k {
                    main += 1;
                }
                self.layer = k + 1;
            }
            28 if n > 1 => {
                if main == k {
                    let mut best = -1.0;
                    for (i, candidate) in layers.children().enumerate() {
                        let thickness = candidate.num(c"thickness");
                        if i as i32 == k || thickness < 0.0625 {
                            continue;
                        }
                        let score = thickness
                            + if candidate.is(c"role", c"framing") {
                                1000.0
                            } else {
                                0.0
                            };
                        if score > best {
                            best = score;
                            main = i as i32;
                        }
                    }
                    if best < 0.0 {
                        return Err(LayerError::MissingMain);
                    }
                }
                self.types.edit().at(self.index).field(c"layers").remove(k);
                if main > k {
                    main -= 1;
                }
                self.layer = self.layer.min(n - 2);
            }
            _ => return Ok(()),
        }
        self.types
            .edit()
            .at(self.index)
            .set_number(c"main", f64::from(main));
        Ok(())
    }
}

unsafe fn type_command(d: &mut TypeEditor, window: DialogWindow<'_>, cmd: i32) {
    let h = window.handle;
    if cmd == 2 {
        unsafe { EndDialog(h, 2) };
        return;
    }
    let sel = unsafe { SendMessageW(d.list, 392, 0, 0) } as i32;
    if !window.is_live() {
        return;
    }
    if !unsafe { read_type(d, window) } {
        if window.is_live() {
            unsafe { SendMessageW(d.list, 390, d.index as u64, 0) };
        }
        return;
    }
    match cmd {
        1 => {
            unsafe { EndDialog(h, 1) };
            return;
        }
        11 if !d.types.view().at(sel).is_null() => d.index = sel,
        12 | 13 => d.create(cmd == 13),
        14 | 15 => {
            if let Some((keep, mut prompt)) = d.removals(cmd == 15) {
                // SAFETY: prompt owns its text. The exclusive modal handler
                // rejects nested edits, so the mask still names these rows.
                if unsafe {
                    native_prompt(h, prompt.as_mut_ptr(), wide_ptr!("Delete"), 4 | 32 | 256)
                } == 6
                    && window.is_live()
                {
                    d.retain(&keep);
                }
            }
        }
        21 => d.exterior = d.index,
        22 => d.interior = d.index,
        23 | 29 => unsafe { edit_type_layer(d, window, cmd == 29) },
        24..=28 => {
            if let Err(err) = d.adjust_layer(cmd) {
                let message = match err {
                    LayerError::TooThick => {
                        wide_ptr!("Copying this layer would make the wall thicker than 100 feet.")
                    }
                    LayerError::MissingMain => {
                        wide_ptr!("Keep one main layer at least 1/16 inch thick.")
                    }
                };
                unsafe { native_prompt(h, message, wide_ptr!("Wall Types"), 48) };
            }
        }
        _ => (),
    }
    unsafe { show_type(d, window, (11..=15).contains(&cmd)) };
    if window.is_live() && matches!(cmd, 12 | 13) {
        unsafe { SetFocus(GetDlgItem(h, 16)) };
        if window.is_live() {
            unsafe { SendDlgItemMessageW(h, 16, 177, 0, -1) };
        }
    }
}

unsafe fn type_segment(dc: *mut c_void, x0: i32, y0: i32, x1: i32, y1: i32) {
    MoveToEx(dc, x0, y0, null_mut::<tagPOINT>());
    LineTo(dc, x1, y1);
}

unsafe fn preview_layer(dc: *mut c_void, mut r: tagRECT, layer: PlanRef<'_>, scale: f64) {
    if r.bottom <= r.top {
        return;
    }
    let mat = layer.text(c"material");
    let air = layer.is(c"role", c"air");
    let c = plan_color(scene_library(), plan(), mat.as_ptr().cast_mut(), 14868438);
    let fill: u32 = (if (air as i32) != 0 {
        ui_colors().field
    } else {
        ((((((c >> 16) as u8) as i32) | ((((((c >> 8) & 255u32) as u8) as u16) as i32) << 8))
            as u32)
            | ((((c & 255u32) as u8) as u32) << 16))
    });
    theme_fill(dc, &raw mut r, fill);
    let hatch = layer_hatching(mat);
    if !air && hatch != 0.0 {
        let Some(_saved) = SavedDc::save(dc) else {
            return;
        };
        IntersectClipRect(dc, r.left, r.top, r.right, r.bottom);
        SetDCPenColor(
            dc,
            blend_color(
                fill,
                ((((60u8 as i32) | (((50u8 as u16) as i32) << 8)) as u32) | ((40u8 as u32) << 16)),
                0.55f64,
            ),
        );
        let step: i32 = fmax(4.0f64, round(fabs(hatch) * scale)) as i32;
        let dy: i32 = r.bottom - r.top;
        {
            let mut x: i32 = r.left - dy;
            while x < r.right {
                {
                    if hatch > 0.0f64 {
                        type_segment(dc, x, r.bottom, x + dy, r.top);
                    }
                    if hatch < 0.0f64 || hatch == 3.0f64 {
                        type_segment(dc, x, r.top, x + dy, r.bottom);
                    }
                }
                x += step;
            }
        }
    }
    if !layer.is(c"role", c"framing") {
        return;
    }
    let stud: i32 = fmax(2.0f64, round(1.5f64 * scale)) as i32;
    let space: f64 = clamp(
        layer.number(c"spacing", 16.0) * scale,
        (stud + 2) as f64,
        100000.0f64,
    );
    {
        let mut a: f64 = (r.left as f64) + space * 0.5f64;
        'cycle2: while (a < ((r.right - stud) as f64)) {
            {
                let x: i32 = round(a) as i32;
                SetDCPenColor(
                    dc,
                    ((((109u8 as i32) | (((98u8 as u16) as i32) << 8)) as u32)
                        | ((82u8 as u32) << 16)),
                );
                SetDCBrushColor(
                    dc,
                    ((((221u8 as i32) | (((197u8 as u16) as i32) << 8)) as u32)
                        | ((153u8 as u32) << 16)),
                );
                Rectangle(dc, x, r.top, x + stud, r.bottom);
                type_segment(dc, x, r.top, x + stud, r.bottom - 1);
                type_segment(dc, x, r.bottom - 1, x + stud, r.top);
                if !layer.flag(c"insulation") {
                    {
                        a += space;
                        continue 'cycle2;
                    }
                }
                let left: f64 = (x + stud + 2) as f64;
                let right: f64 = fmin((a + space) - 2.0f64, (r.right as f64) - 2.0f64);
                let b: f64 = fmin(
                    (right - left) * 0.3f64,
                    ((r.bottom - r.top) as f64) * 0.5f64 - 1.5f64,
                );
                let mid: f64 = ((r.top + r.bottom) as f64) * 0.5f64;
                if b < 1.5f64 {
                    {
                        a += space;
                        continue 'cycle2;
                    }
                }
                SetDCPenColor(
                    dc,
                    ((((201u8 as i32) | (((116u8 as u16) as i32) << 8)) as u32)
                        | ((106u8 as u32) << 16)),
                );
                MoveToEx(
                    dc,
                    round(left + b) as i32,
                    round(mid + b) as i32,
                    null_mut::<tagPOINT>(),
                );
                {
                    let mut t: f64 = 0.25f64;
                    while t * b * 0.18f64 <= right - left - 2.0f64 * b {
                        LineTo(
                            dc,
                            round(left + b * ((1.0f64 + 0.18f64 * t) - sin(t))) as i32,
                            round(mid + b * cos(t)) as i32,
                        );
                        t += 0.25f64;
                    }
                }
            }
            a += space;
        }
    }
}

unsafe fn preview_bounds(d: &TypeEditor, mut r: tagRECT) -> (tagRECT, f64) {
    let total = wall_width(d.current());
    let mut pad = tagRECT {
        left: 4,
        top: 13,
        right: 72,
        bottom: 13,
    };
    unsafe { MapDialogRect(d.host, &mut pad) };
    r.left += pad.left;
    r.right -= pad.right;
    r.top += pad.top;
    r.bottom -= pad.bottom;
    let scale = if total.is_finite() && total > 0.0 {
        (f64::from(r.bottom - r.top) / total).clamp(0.0, f64::from(pad.top.max(0)) * 0.7)
    } else {
        0.0
    };
    r.bottom = r.top
        + if scale > 0.0 {
            (scale * total).round() as i32
        } else {
            0
        };
    (r, scale)
}

unsafe fn draw_type_preview(d: &TypeEditor, window: DialogWindow<'_>, item: tagDRAWITEMSTRUCT) {
    let dc = item.hDC;
    if dc.is_null() {
        return;
    }
    let mut area = item.rcItem;
    theme_fill(dc, &mut area, ui_colors().raised);
    let (r, scale) = preview_bounds(d, area);
    if scale <= 0.0 || r.right <= r.left {
        return;
    }
    let font = SendMessageW(d.list, 49, 0, 0) as *mut c_void;
    if !window.is_live() {
        return;
    }
    // SAFETY: this DC belongs to WM_DRAWITEM. No messages are sent until
    // the saved state (including the list font and clip) has been restored.
    let Some(_saved) = SavedDc::save(dc) else {
        return;
    };
    SelectObject(dc, GetStockObject(19));
    SelectObject(dc, GetStockObject(18));
    SelectObject(dc, font);
    SetBkMode(dc, 1);
    SetTextColor(dc, ui_colors().text);
    let mut top: tagRECT = tagRECT {
        left: r.left,
        top: area.top,
        right: r.right,
        bottom: r.top,
    };
    let mut bottom: tagRECT = tagRECT {
        left: r.left,
        top: r.bottom,
        right: r.right,
        bottom: area.bottom,
    };
    DrawTextW(
        dc,
        wide_ptr!("EXTERIOR"),
        -1i32,
        &raw mut top,
        ((0 | 4) | 32) as u32,
    );
    DrawTextW(
        dc,
        wide_ptr!("INTERIOR"),
        -1i32,
        &raw mut bottom,
        ((0 | 0) | 32) as u32,
    );
    let mut y: f64 = r.top as f64;
    let main = d.current().num(c"main");
    let mut selected0 = tagRECT::default();
    for (i, layer) in d.layers().children().enumerate() {
        let mut strip = tagRECT {
            left: r.left,
            top: y.round() as i32,
            right: r.right,
            bottom: 0,
        };
        y += layer.num(c"thickness") * scale;
        strip.bottom = y.round() as i32;
        preview_layer(dc, strip, layer, scale);
        if i as i32 == d.layer {
            selected0 = strip;
        }
        SetDCBrushColor(dc, 74 | (71 << 8) | (64 << 16));
        FrameRect(dc, &mut strip, GetStockObject(18));
        if i as f64 == main {
            InflateRect(&mut strip, -1, -1);
            if strip.bottom > strip.top {
                FrameRect(dc, &mut strip, GetStockObject(18));
            }
        }
    }
    SetDCBrushColor(dc, ui_colors().accent);
    if selected0.bottom > selected0.top {
        FrameRect(dc, &raw mut selected0, GetStockObject(18));
        selected0.left -= 4;
        selected0.right = selected0.left + 4;
        FillRect(dc, &raw mut selected0, GetStockObject(18));
    }
    SetDCPenColor(dc, ui_colors().accent);
    let x: i32 = r.right + 18;
    type_segment(dc, x, r.top, x, r.bottom);
    {
        let mut i: i32 = 0;
        while i < 2 {
            {
                let end: i32 = if i != 0 { r.top } else { r.bottom };
                type_segment(dc, r.right + 4, end, x + 6, end);
                type_segment(dc, x - 4, end + 4, x + 4, end - 4);
            }
            i += 1;
        }
    }
    let mut label: tagRECT = tagRECT {
        left: x + 10,
        top: r.top - 16,
        right: area.right - 2,
        bottom: r.bottom + 16,
    };
    SetTextColor(dc, ui_colors().accent);
    DrawTextW(
        dc,
        d.original_width.as_ptr().cast_mut(),
        -1i32,
        &raw mut label,
        (((0 | 4) | 32) | 32768) as u32,
    );
}

unsafe fn type_columns(grid: *mut c_void) {
    let titles: [&[u16]; 7] = [
        wide_str!("Main"),
        wide_str!("Layer"),
        wide_str!("Thickness"),
        wide_str!("Material"),
        wide_str!("Role"),
        wide_str!("Studs"),
        wide_str!("Insulated"),
    ];
    let widths: [i32; 7] = [7, 21, 13, 20, 12, 16, 11];
    list_columns(grid, titles, widths);
}

// The preview forwards coordinates only. A subclass may outlive its parent
// handler, so it never carries a Rust pointer or a reference to the model.
const LAYER_CLICK: u32 = 0x8000 + 330;

unsafe extern "C" fn preview_click(
    child: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    id: u64,
    _data: u64,
) -> i64 {
    // SAFETY: this procedure is installed only on the preview child. The
    // parent receives plain scalars and routes them through its live ticket.
    if matches!(msg, 513 | 515) {
        let parent = unsafe { GetParent(child) };
        if !parent.is_null() && unsafe { SendMessageW(parent, LAYER_CLICK, msg.into(), lp) } != 0 {
            return 0;
        }
    } else if msg == 130 {
        unsafe { RemoveWindowSubclass(child, preview_click, id) };
    }
    unsafe { DefSubclassProc(child, msg, wp, lp) }
}

fn layer_at(layers: PlanRef<'_>, mut depth: f64) -> Option<i32> {
    if depth < 0.0 || !depth.is_finite() {
        return None;
    }
    for (i, l) in layers.children().enumerate() {
        depth -= l.num(c"thickness");
        if depth < 0.0 {
            return Some(i as i32);
        }
    }
    None
}

unsafe fn click_layer(d: &mut TypeEditor, window: DialogWindow<'_>, msg: u64, lp: i64) -> i64 {
    let mut bounds = tagRECT::default();
    if unsafe { GetClientRect(GetDlgItem(window.handle, 30), &mut bounds) } == 0 {
        return 0;
    }
    let (r, scale) = unsafe { preview_bounds(d, bounds) };
    let x = i32::from(lp as i16);
    let y = i32::from((lp >> 16) as i16);
    if scale <= 0.0 || !(r.left..r.right).contains(&x) || !(r.top..r.bottom).contains(&y) {
        return 0;
    }
    let Some(k) = layer_at(d.layers(), (f64::from(y - r.top) + 0.5) / scale) else {
        return 0;
    };
    d.layer = k;
    unsafe {
        select_layer(d, window);
        layer_buttons(d, window);
    }
    if window.is_live() {
        unsafe { SetFocus(d.grid) };
    }
    if window.is_live() && msg == 515 {
        unsafe { type_command(d, window, 23) };
    }
    1
}

unsafe fn types_message(
    d: &mut TypeEditor,
    window: DialogWindow<'_>,
    msg: u32,
    wp: u64,
    lp: i64,
) -> i64 {
    let h = window.handle;
    if msg == 272 {
        static ANCHORS: [DialogAnchor; 17] = [
            DialogAnchor {
                id: 11,
                flags: GROW_Y,
            },
            DialogAnchor {
                id: 12,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 13,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 14,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 15,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 10,
                flags: GROW_X | GROW_Y,
            },
            DialogAnchor {
                id: 23,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 24,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 25,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 26,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 27,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 28,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 29,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 30,
                flags: GROW_X | MOVE_Y,
            },
            DialogAnchor {
                id: 31,
                flags: GROW_X | MOVE_Y,
            },
            DialogAnchor {
                id: 1,
                flags: MOVE_X | MOVE_Y,
            },
            DialogAnchor {
                id: 2,
                flags: MOVE_X | MOVE_Y,
            },
        ];
        // SAFETY: these are the children of the Wall Types resource. Only
        // the static anchors and the subclass code persist after initialization.
        unsafe {
            d.host = h;
            d.list = GetDlgItem(h, 11);
            d.grid = GetDlgItem(h, 10);
            d.layout = dialog_layout(h, &ANCHORS);
            if !window.is_live() {
                return 0;
            }
            SetWindowSubclass(GetDlgItem(h, 30), preview_click, 1, 0);
            SendDlgItemMessageW(h, 16, 197, 380, 0);
            if !window.is_live() {
                return 0;
            }
            SendDlgItemMessageW(h, 18, 197, 100, 0);
            for label in USE_LABELS {
                if !window.is_live() {
                    return 0;
                }
                SendDlgItemMessageW(h, 17, 323, 0, label.as_ptr() as i64);
            }
            if !window.is_live() {
                return 0;
            }
            SendMessageW(d.grid, 4096 + 54, 0, 32 | 65536 | 1);
            if !window.is_live() {
                return 0;
            }
            type_columns(d.grid);
            show_type(d, window, true);
            if window.is_live() {
                SetFocus(d.list);
            }
        }
        return 0;
    }
    if unsafe { resize_dialog(h, d.layout, msg, wp, lp) } {
        if msg == 5 && window.is_live() {
            unsafe { type_columns(d.grid) };
        }
        return 1;
    }
    if !window.is_live() {
        return 0;
    }
    if msg == LAYER_CLICK {
        return unsafe { click_layer(d, window, wp, lp) };
    }
    if msg == 43 && wp == 30 && lp != 0 {
        // SAFETY: WM_DRAWITEM gives the parent a live drawing record.
        let item = unsafe { (lp as *const tagDRAWITEMSTRUCT).read() };
        if item.hwndItem == unsafe { GetDlgItem(h, 30) } {
            unsafe { draw_type_preview(d, window, item) };
            return 1;
        }
    }
    if msg == 78 && wp == 10 && lp != 0 {
        // SAFETY: the list sends a notification header, with additional
        // fields only for the matching NM_DBLCLK or LVN_KEYDOWN message.
        let header = unsafe { (lp as *const tagNMHDR).read() };
        if header.hwndFrom != d.grid {
            return 0;
        }
        match header.code as i32 {
            -101 => {
                let k = unsafe { SendMessageW(d.grid, 4096 + 12, u64::MAX, 2) } as i32;
                if window.is_live() && !d.layers().at(k).is_null() {
                    d.layer = k;
                    unsafe { layer_buttons(d, window) };
                }
            }
            -4 => unsafe { type_command(d, window, 23) },
            -3 if unsafe { (*(lp as *const tagNMITEMACTIVATE)).iItem } >= 0 => unsafe {
                type_command(d, window, 23)
            },
            -155 if unsafe { (*(lp as *const tagLVKEYDOWN)).wVKey } == 46 => unsafe {
                type_command(d, window, 28)
            },
            _ => return 0,
        }
        return 1;
    }
    if msg != 273 {
        return 0;
    }
    let cmd = i32::from(wp as u16);
    let event = (wp >> 16) as u16;
    match (cmd, event) {
        (16 | 18, 768) | (17, 1) => {
            d.headline_dirty = true;
            unsafe {
                SetDlgItemTextW(
                    h,
                    31,
                    wide_ptr!("Click Apply or OK to use the name, use and total thickness."),
                )
            };
        }
        (11, 1) | (1 | 2 | 12..=15 | 19 | 21..=29, 0) => unsafe { type_command(d, window, cmd) },
        _ => return 0,
    }
    1
}

fn wall_sources(plan: PlanRef<'_>) -> u64 {
    [
        plan.field(c"wallTypes"),
        plan.field(c"walls"),
        plan.settings().field(c"ponyDefaults"),
        plan.settings().field(c"exteriorWallType"),
        plan.settings().field(c"interiorWallType"),
    ]
    .into_iter()
    .fold(0, |stamp, tree| tree.stamp(stamp))
}

unsafe fn edit_wall_types() {
    if !on_editor_thread() {
        return;
    }
    let _guard = EditorGuard::enter();
    let instance = app().doc.get().instance;
    let source = plan();
    // SAFETY: make an independent draft. Only an identity and value stamp
    // survive the modal call, never a view into the editor's live tree.
    let (draft, stamp) = {
        let p = unsafe { PlanRef::from_raw(source) };
        let Some(draft) = TypeEditor::new(p) else {
            return;
        };
        (draft, wall_sources(p))
    };
    let editor = Rc::new(RefCell::new(draft));
    let callback = editor.clone();
    // SAFETY: the ticket pins the callback on this UI thread. Ignore
    // nested commands while a row edit or a prompt is in progress.
    let accepted = unsafe {
        run_dialog(app().main.get(), 223, move |window, msg, wp, lp| {
            if !window.is_live() {
                return 0;
            }
            let Ok(mut state) = callback.try_borrow_mut() else {
                return i64::from(msg == 273 || msg == LAYER_CLICK);
            };
            types_message(&mut state, window, msg, wp, lp)
        })
    };
    if accepted != 1 || app().doc.get().instance != instance || plan() != source {
        return;
    }
    let Ok(editor) = Rc::try_unwrap(editor) else {
        return;
    };
    // SAFETY: reacquire the current tree and reject stale drafts. No Windows
    // calls occur between this validation and the last plan edit.
    let live = unsafe { PlanEdit::from_raw(plan()) };
    if wall_sources(live.view()) == stamp && editor.into_inner().apply(live) {
        unsafe { changed(true) };
    }
}

struct NewWall {
    current: i32,
    width: f64,
    height: f64,
    can_change_kind: bool,
    interior: bool,
    draft: json::Owned,
    fields: InspectorFields,
    title: &'static [u16],
}

impl NewWall {
    fn prepare(tool: WallTool, width: f64, height: f64, info: Option<&CStr>) -> Self {
        let current = tool.kind();
        let slab = tool.variant == SLAB_FOOTING;
        let can_change_kind = matches!(tool.tool, EXTERIOR | INTERIOR | ROOM)
            && matches!(tool.variant, 0 | CURVE_INT | CURVE_EXT);
        let mut draft = json::Owned::empty_object();
        draft.edit().set_number(c"width", width);
        draft.edit().set_number(c"height", height);
        draft.edit().set_text(
            c"kind",
            match current {
                DIVIDER => c"divider",
                HALF_WALL => c"railing",
                FOUNDATION => c"foundation",
                _ => c"wall",
            },
        );
        let page = wide_str!("New wall");
        let mut fields = InspectorFields::default();
        fields
            .add(
                page,
                c"width",
                if slab {
                    wide_str!("Width")
                } else {
                    wide_str!("Thickness")
                },
                POSITIVE,
            )
            .range(0., 0.01, 1200.);
        fields
            .add(
                page,
                c"height",
                if slab {
                    wide_str!("Depth")
                } else {
                    wide_str!("Height")
                },
                POSITIVE,
            )
            .range(0., 1., 12000.);
        fields.add(page, c"defaults", wide_str!("Use plan defaults"), CHECK_BOX);
        if can_change_kind {
            fields
                .add(page, c"kind", wide_str!("Kind"), CHOICE)
                .options(c"wall=Wall|divider=Room divider|railing=Half wall|foundation=Foundation");
        } else if let Some(info) = info {
            fields
                .add(page, c"info", wide_str!("Lower wall"), READ_FIELD)
                .options(info);
        }
        let title: &'static [u16] = if slab {
            wide_str!("New Slab Footings")
        } else if info.is_some() {
            wide_str!("New Pony Walls")
        } else {
            wide_str!("New Walls")
        };
        Self {
            current,
            width,
            height,
            can_change_kind,
            interior: tool.tool == INTERIOR,
            draft,
            fields,
            title,
        }
    }

    fn finish(&self, mut preset: WallPreset) -> WallPreset {
        let values = self.draft.view();
        if values.flag(c"defaults") {
            return WallPreset::default();
        }
        if self.can_change_kind {
            let kind = match values.text(c"kind").to_bytes() {
                b"divider" => DIVIDER,
                b"railing" => HALF_WALL,
                b"foundation" => FOUNDATION,
                _ if self.interior => INTERIOR,
                _ => EXTERIOR,
            };
            if kind != self.current {
                preset = WallPreset {
                    kind,
                    ..WallPreset::default()
                };
            }
        }
        if (self.width - values.num(c"width")).abs() > 0.0001 {
            preset.width = values.num(c"width");
        }
        if (self.height - values.num(c"height")).abs() > 0.0001 {
            preset.height = values.num(c"height");
        }
        preset
    }
}

/// # Safety
/// The editor thread must have exclusive use of its drawing until dispatch.
unsafe fn edit_new_wall(reset: bool) {
    if !on_editor_thread() {
        return;
    }
    let tool = WallTool::current();
    if tool.variant == DRAW_RAILING {
        unsafe { edit_railing_preset(reset) };
        return;
    }
    let (Some(original), Some(edit)) = (tool.preset, WallPresetEdit::begin(tool)) else {
        return;
    };
    let _guard = EditorGuard::enter();
    let next = if reset {
        WallPreset::default()
    } else {
        let (width, height) = {
            let drawing = unsafe { PlanRef::from_raw(plan()) };
            (tool.width(drawing), tool.height(drawing, app().level.get()))
        };
        let info = if matches!(tool.variant, PONY_WALL | CURVE_PONY | GLASS_PONY) {
            // Construct defaults before opening the window. Only owned text
            // and the draft survive the message loop.
            let Some(split) = (unsafe {
                json::Owned::take_root(pony_defaults(
                    plan(),
                    null_mut(),
                    height,
                    tool.variant == GLASS_PONY,
                ))
            }) else {
                return;
            };
            let drawing = unsafe { PlanRef::from_raw(plan()) };
            let size =
                CString::new(plan_length_text(drawing, split.view().num(c"height")).as_bytes())
                    .unwrap_or_default();
            let lower = drawing
                .field(c"wallTypes")
                .find_id(split.view().text(c"lowerTypeId"));
            Some(bounded_label(
                &[lower.text(c"name"), c" below ", &size],
                511,
            ))
        } else {
            None
        };
        let mut form = NewWall::prepare(tool, width, height, info.as_deref());
        if !unsafe { form.fields.edit(form.title, &mut form.draft) } {
            return;
        }
        form.finish(original)
    };
    if edit.commit(next) {
        unsafe {
            dock_refresh(true);
            update_ui();
            redraw();
        }
    }
}

#[test]
fn new_wall_kind_resets_only_the_unchanged_dimensions() {
    let saved = WallPreset {
        width: 12.,
        height: 102.,
        ..WallPreset::default()
    };
    let tool = WallTool {
        tool: INTERIOR,
        variant: CURVE_INT,
        preset: Some(saved),
    };
    let mut form = NewWall::prepare(tool, saved.width, saved.height, None);
    assert!(form.finish(saved) == saved);
    form.draft.edit().set_text(c"kind", c"railing");
    form.draft.edit().set_number(c"height", 42.);
    let next = form.finish(saved);
    assert_eq!((next.kind, next.width, next.height), (HALF_WALL, 0., 42.));
    form.draft.edit().set_flag(c"defaults", true);
    assert!(form.finish(saved) == WallPreset::default());
}

#[no_mangle]
pub unsafe extern "C" fn wall_command(cmd: i32) -> bool {
    if cmd == NEW_WALL_OPTIONS || cmd == RESET_WALL_OPTIONS {
        edit_new_wall(cmd == RESET_WALL_OPTIONS);
        return true;
    }
    if cmd >= CURVE_EXT && cmd <= CURVE_PONY {
        let base: i32 = if cmd == CURVE_FOUND {
            FOUNDATION
        } else {
            (if cmd == CURVE_HALF {
                HALF_WALL
            } else {
                (if cmd == CURVE_INT { INTERIOR } else { EXTERIOR })
            })
        };
        start_variant(base, cmd, null_mut::<Json>());
        return true;
    }
    'cases1: {
        match cmd {
            FIX_WALLS => {
                select_one(null_mut::<Json>());
                if repair_connections(plan(), level_id(), 6.0f64) != 0 {
                    changed(true);
                } else {
                    notice(wide_ptr!("No loose wall ends within joining distance."));
                }
            }
            WALL_TYPES_EDIT => {
                edit_wall_types();
            }
            WALL_REGION => {
                start_variant(
                    if app().view.get() == PLAN_VIEW
                        || (walker_view() as i32) != 0
                        || app().view.get() == FRAME_VIEW
                    {
                        EXTERIOR
                    } else {
                        SELECT_TOOL
                    },
                    cmd,
                    null_mut::<Json>(),
                );
            }
            WALL_HATCH | SLAB_FOOTING | PONY_WALL | GLASS_WALL | GLASS_PONY => {
                start_variant(
                    if cmd == SLAB_FOOTING {
                        FOUNDATION
                    } else {
                        EXTERIOR
                    },
                    cmd,
                    null_mut::<Json>(),
                );
            }
            POLYGON_ROOM => {
                let data: *mut Json =
                    if !get(app().prefs.get(), c"polygonRoom".as_ptr().cast_mut()).is_null() {
                        copy(get(app().prefs.get(), c"polygonRoom".as_ptr().cast_mut()))
                    } else {
                        node(OBJECT)
                    };
                let mut fields: [Setting; 3] = [
                    Setting {
                        page: wide_ptr!("Room"),
                        path: c"by".as_ptr().cast_mut(),
                        label: wide_ptr!("Define by"),
                        type_: CHOICE,
                        initial: 0.0f64,
                        min: 0.0f64,
                        max: 0.0f64,
                        options: c"side=Side length|corner=Radius to corner|flat=Radius to side"
                            .as_ptr()
                            .cast_mut(),
                        ..Default::default()
                    },
                    Setting {
                        page: wide_ptr!("Room"),
                        path: c"sides".as_ptr().cast_mut(),
                        label: wide_ptr!("Number of sides"),
                        type_: INTEGER,
                        initial: 6.0f64,
                        min: 3.0f64,
                        max: 64.0f64,
                        ..Default::default()
                    },
                    Setting {
                        page: wide_ptr!("Room"),
                        path: c"size".as_ptr().cast_mut(),
                        label: wide_ptr!("Side length or radius"),
                        type_: POSITIVE,
                        initial: 120.0f64,
                        min: 12.0f64,
                        max: 100000.0f64,
                        ..Default::default()
                    },
                ];
                let mut ui: Inspector = Inspector {
                    title: wide_ptr!("Polygon Shaped Room"),
                    target: data,
                    fields: &raw mut fields as *mut Setting,
                    count: ((size_of::<[Setting; 3]>() / size_of::<Setting>()) as i32),
                    ..Default::default()
                };
                if inspect_settings(&raw mut ui) {
                    put(
                        app().prefs.get(),
                        c"polygonRoom".as_ptr().cast_mut(),
                        copy(data),
                    );
                    preferences_save();
                    start_variant(ROOM, cmd, data);
                } else {
                    drop(data);
                }
                break 'cases1;
            }
            _ => {
                return false;
            }
        }
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn wall_draw(a: V, b: V) -> bool {
    if app().variant.get() >= CURVE_EXT && app().variant.get() <= CURVE_PONY {
        app().bending.set(true);
        app().bend_a.set(a);
        app().bend_b.set(b);
        app().chain.set(false);
        status();
        redraw();
        return true;
    }
    if app().variant.get() == WALL_REGION {
        let drawing = PlanRef::from_raw(plan());
        let wall = region_host(
            PlanRef::from_raw(app().lib.get().data),
            drawing,
            app().level.get(),
            a,
            tool_zoom(),
        );
        if !wall.is_null() {
            choose_editor_face(
                wall.as_ptr().cast_mut(),
                a,
                b,
                dist(a, b) * tool_zoom() < 4.,
            );
        }
        return true;
    }
    return false;
}

#[no_mangle]
pub unsafe extern "C" fn wall_click(p: V) -> bool {
    if ((app().bending.get() as i32) != 0
        && app().variant.get() >= CURVE_EXT
        && app().variant.get() <= CURVE_PONY)
    {
        let a: V = app().bend_a.get();
        let b: V = app().bend_b.get();
        app().bending.set(false);
        changed(build_curve(a, b, p, 7.5f64, app().variant.get()));
        return true;
    }
    if app().variant.get() == WALL_HATCH {
        let w: *mut Json = nearest_wall(p, 18.0f64 / tool_zoom(), null_mut::<Json>());
        if !w.is_null() {
            if (*text(w, c"hatch".as_ptr().cast_mut())) != 0 {
                unset(w, c"hatch".as_ptr().cast_mut());
            } else {
                setstr(
                    w,
                    c"hatch".as_ptr().cast_mut(),
                    c"diagonal".as_ptr().cast_mut(),
                );
            }
            select_one(w);
            changed(true);
        }
        return true;
    }
    if app().variant.get() == POLYGON_ROOM {
        let o: *mut Json = app().tool_options.get();
        let sides: i32 = clamp(
            number(o, c"sides".as_ptr().cast_mut(), 6.0f64),
            3.0f64,
            64.0f64,
        ) as i32;
        changed(build_polygon(
            p,
            sides,
            if (*text(o, c"by".as_ptr().cast_mut()) as i32) != 0 {
                text(o, c"by".as_ptr().cast_mut())
            } else {
                c"side".as_ptr().cast_mut()
            },
            number(o, c"size".as_ptr().cast_mut(), 120.0f64),
        ));
        return true;
    }
    return false;
}

#[cfg(test)]
mod wall_editor_tests {
    use super::*;

    fn plan_fixture() -> json::Owned {
        json::Owned::from_bytes(br#"{
            "settings":{"exteriorWallType":"ext","interiorWallType":"int","ponyDefaults":{"lowerTypeId":"base"}},
            "wallTypes":[{"id":"unused"},{"id":"ext","name":"Brick (8 in)","main":1,"layers":[
                {"name":"Finish","thickness":0.5},
                {"name":"2x4 Studs","role":"framing","thickness":3.5},
                {"name":"Board","thickness":1.0}]},
                {"id":"int"},{"id":"upper"},{"id":"base"},{"id":"a","name":"BRICK COPY"},
                {"id":"b","name":"Brick Copy 2"}],
            "walls":[{"typeId":"upper","pony":{"lowerTypeId":"upper"}},
                {"typeId":"ext","pony":{"lowerTypeId":"upper"},"thickness":5}]
        }"#).unwrap()
    }

    #[test]
    fn used_rows_survive_compaction_and_retain_their_defaults() {
        let plan = plan_fixture();
        let mut d = TypeEditor::new(plan.view()).unwrap();
        std::mem::drop(plan);
        assert_eq!(d.uses(d.types.view().at(3)), 2);
        let (keep, prompt) = d.removals(true).unwrap();
        assert_eq!(keep, [false, true, true, true, true, false, false]);
        assert!(String::from_utf16(wide_content(&prompt))
            .unwrap()
            .starts_with("Delete 3 unused wall types?"));
        d.retain(&[false; 7]);
        assert_eq!(d.types.view().count(), 7);
        d.retain(&keep);
        assert_eq!((d.index, d.exterior, d.interior), (0, 0, 1));
        assert_eq!(d.current().id(), c"ext");
        assert!(d.removals(true).is_none());
    }

    #[test]
    fn duplicate_suffixes_keep_full_unicode_names_and_skip_collisions() {
        let plan = plan_fixture();
        let mut d = TypeEditor::new(plan.view()).unwrap();
        d.create(true);
        assert_eq!(d.current().text(c"name"), c"Brick Copy 3");
        assert_eq!(wall_width(d.current()), 5.0);
        let title = "🏠".repeat(199) + "A";
        let copy = type_title(
            PlanRef::empty(),
            PlanRef::empty(),
            &CString::new(title.as_str()).unwrap(),
            true,
        );
        assert_eq!(copy.to_str().unwrap(), format!("{title} Copy"));
        let original = d.current().text(c"name");
        assert_eq!(
            type_title(d.types.view(), d.current(), original, false).as_c_str(),
            original
        );
    }

    #[test]
    fn layer_reordering_respects_main_selection_and_bounds() {
        let mut d = TypeEditor::new(plan_fixture().view()).unwrap();
        let stamp = d.types.view().stamp(0);
        d.adjust_layer(25).unwrap();
        assert_eq!(d.types.view().stamp(0), stamp);
        d.adjust_layer(27).unwrap();
        assert_eq!((d.layer, d.current().num(c"main")), (1, 2.0));
        d.adjust_layer(26).unwrap();
        assert_eq!((d.layer, d.current().num(c"main")), (2, 1.0));
        d.adjust_layer(28).unwrap();
        assert_eq!(d.types.view().stamp(0), stamp);
        d.layer = -1;
        for cmd in 24..=28 {
            d.adjust_layer(cmd).unwrap();
        }
        assert_eq!(d.types.view().stamp(0), stamp);
        assert_eq!(layer_at(d.layers(), 0.5), Some(1));
        assert_eq!(layer_at(d.layers(), 5.0), None);
        assert_eq!(layer_at(d.layers(), -0.5), None);
        assert_eq!(layer_at(d.layers(), f64::NAN), None);
    }

    #[test]
    fn invalid_width_does_not_apply_other_headline_changes() {
        let mut plan = plan_fixture();
        let mut d = TypeEditor::new(plan.view()).unwrap();
        let before = d.types.view().stamp(0);
        let title = wide_str!("  Studio  ");
        assert!(d
            .read_headline(title, wide_str!("1/2 in"), 2, FEET)
            .is_err());
        assert!(d
            .read_headline(&[0xd800, 0], wide_str!("5"), 2, FEET)
            .is_err());
        assert_eq!(d.types.view().stamp(0), before);
        d.read_headline(title, wide_str!("8 1/2 in"), 2, FEET)
            .unwrap();
        assert_eq!(d.current().text(c"name"), c"Studio");
        assert_eq!(d.current().text(c"use"), c"foundation");
        assert_eq!(wall_width(d.current()), 8.5);
        assert_eq!(plan.view().field(c"wallTypes").stamp(0), before);
        assert!(d.apply(plan.edit()));
        assert_eq!(plan.view().settings().num(c"exteriorWallThickness"), 8.5);
        assert_eq!(plan.view().field(c"walls").at(1).num(c"thickness"), 8.5);
    }

    #[test]
    fn layer_defaults_and_stud_edits_keep_custom_names() {
        let mut editor = TypeEditor::new(plan_fixture().view()).unwrap();
        editor.create(false);
        assert_eq!(wall_width(editor.current()), 4.5);
        let mut edit = LayerEdit {
            initial: editor.layers().at(1).duplicate().unwrap(),
            previous: c"2x4".to_owned(),
        };
        let mut changes = json::Owned::empty_object();
        changes.edit().set_text(c"stud", c"2x6");
        assert!(edit.update(changes.edit()).name_changed);
        assert_eq!(changes.view().text(c"name"), c"2x6 Studs");
        assert_eq!(changes.view().num(c"thickness"), 5.5);
        changes.edit().set_text(c"name", c"Workshop");
        changes.edit().set_text(c"stud", c"2x8");
        assert!(!edit.update(changes.edit()).name_changed);
        changes.edit().set_text(c"role", c"air");
        changes.edit().set_flag(c"insulation", true);
        assert!(finish_layer(changes.edit(), 1.0));
        assert_eq!(changes.view().text(c"name"), c"Workshop");
        assert!(changes.view().field(c"stud").is_null());
        assert!(changes.view().field(c"insulation").is_null());
    }
}

#[cfg(test)]
mod coverage_tests {
    use super::*;
    #[test]
    fn coverage_preserves_half_inch_tolerance() {
        let mut spans = [WallSpan { lo: 6.5, hi: 9.5 }, WallSpan { lo: 0.5, hi: 6.0 }];
        assert!(covers_span(&mut spans, 10.0));
        spans[1].lo += 0.001;
        assert!(!covers_span(&mut spans, 10.0));
    }
}
