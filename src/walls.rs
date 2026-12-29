use crate::gl;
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

fn default_wall(mut drawing: PlanEdit<'_>, interior: bool) -> Option<i32> {
    let (key, preferred, usage) = if interior {
        (c"interiorWallType", c"interior-4", c"interior")
    } else {
        (c"exteriorWallType", c"siding-6", c"exterior")
    };
    let types = drawing.view().field(c"wallTypes");
    if types.count() == 0 {
        return None;
    }
    let settings = drawing.view().settings();
    let row = types
        .id_index(settings.text(key))
        .or_else(|| types.id_index(preferred))
        .or_else(|| {
            (0..types.count()).find(|&index| {
                let label = types.at(index).text(c"use");
                label == usage || label.is_empty() || label == c"other"
            })
        })
        .unwrap_or(0);
    let id = types.at(row).id();
    if !settings.is(key, id) {
        let id = id.to_owned();
        drawing.field(c"settings").set_text(key, &id);
    }
    Some(row)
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

fn clean_types(mut types: PlanEdit<'_>) {
    for i in (0..types.view().count()).rev() {
        let original = types.view().at(i);
        if original.kind() != OBJECT {
            types.remove(i);
            continue;
        }
        if original.id().is_empty() || types.view().id_index(original.id()) != Some(i) {
            let mut next = i64::from(i) + 1;
            loop {
                let key = CString::new(format!("wt-{next}")).expect("decimal index");
                if types.view().find_id(&key).is_null() {
                    types.at(i).set_text(c"id", &key);
                    break;
                }
                next += 1;
            }
        }
        let mut row = types.at(i);
        if !matches!(
            row.view().text(c"use").to_bytes(),
            b"interior" | b"exterior" | b"foundation" | b"railing" | b"other"
        ) {
            row.unset(c"use");
        }
        if row.view().text(c"name").is_empty() {
            row.set_text(c"name", c"Wall Type");
        }
        if row.view().field(c"layers").kind() != ARRAY {
            row.replace(c"layers", json::Owned::empty_array());
        }
        let mut layers = row.field(c"layers");
        layers.retain_rows(|layer| layer.kind() == OBJECT);
        if layers.view().count() == 0 {
            let mut first = json::Owned::empty_object();
            first.edit().set_number(c"thickness", 4.5);
            first.edit().set_text(c"name", c"Wall");
            layers.append_owned(first);
        }
        let count = layers.view().count();
        for j in 0..count {
            let mut layer = layers.at(j);
            if layer.view().text(c"name").is_empty() {
                layer.set_text(c"name", c"Layer");
            }
            if layer.view().text(c"material").is_empty() {
                layer.set_text(c"material", c"default");
            }
            if layer.view().number(c"thickness", -1.) < 0. {
                layer.set_number(c"thickness", 0.5);
            }
            if !matches!(
                layer.view().text(c"role").to_bytes(),
                b"cladding" | b"framing" | b"air"
            ) {
                layer.set_text(c"role", c"standard");
            }
            if !layer.view().is(c"role", c"framing") {
                layer.unset(c"stud");
                layer.unset(c"spacing");
            }
        }
        let main = row.view().num(c"main");
        if !row.view().has(c"main")
            || !(0. ..f64::from(count)).contains(&main)
            || main.floor() != main
        {
            row.set_number(c"main", 0.);
        }
    }
}

#[test]
fn wall_type_cleanup_repairs_duplicates_without_conflicting_with_later_ids() {
    let mut list = json::Owned::from_bytes(br#"[{"id":"t"},0,{"id":"t","layers":[null,{"role":"framing","stud":3},{"thickness":-1,"role":"other","stud":4}],"main":1.5},{"id":"wt-3"}]"#).unwrap();
    clean_types(list.edit());
    let rows = list.view();
    assert_eq!(rows.count(), 3);
    assert_eq!(rows.at(0).id(), c"t");
    assert_eq!(rows.at(1).id(), c"wt-4");
    assert_eq!(rows.at(2).id(), c"wt-3");
    assert_eq!(rows.at(1).num(c"main"), 0.);
    let layers = rows.at(1).field(c"layers");
    assert_eq!(layers.count(), 2);
    assert_eq!(layers.at(0).num(c"stud"), 3.);
    assert!(!layers.at(1).has(c"stud"));
    assert_eq!(wall_width(rows.at(1)), 1.);
    assert_eq!(wall_width(rows.at(2)), 4.5);
}

#[derive(Clone, Copy)]
struct WallPosition {
    side: i32,
    interior: bool,
    longest: f64,
}

impl WallPosition {
    fn new() -> Self {
        Self {
            side: 0,
            interior: true,
            longest: 0.,
        }
    }

    fn include(&mut self, left: bool, right: bool, length: f64) {
        self.interior &= left && right;
        if left != right && length > self.longest + 1e-9 {
            self.longest = length;
            self.side = if left { -1 } else { 1 };
        }
    }

    fn orient(self, mut wall: PlanEdit<'_>, fresh: bool) {
        if self.side != 0 {
            let name = if self.side > 0 { c"left" } else { c"right" };
            if fresh || !wall.view().is(c"extSide", name) {
                if self.side < 0 {
                    wall.set_flag(c"reverseLayers", true);
                } else {
                    wall.unset(c"reverseLayers");
                }
                wall.set_text(c"extSide", name);
            }
        } else if self.interior {
            wall.unset(c"extSide");
        }
    }
}

/// A detected floor is independent of the drawing's wall type slots.
/// The graph holds opaque identities. Only the drawing resolves their data.
struct WallSides<'a> {
    faces: FaceView<'a>,
    indoor: Vec<bool>,
    positions: std::collections::HashMap<*mut Json, WallPosition>,
}

impl<'a> WallSides<'a> {
    fn new(library: PlanRef<'_>, plan: PlanRef<'_>, faces: FaceView<'a>) -> Self {
        let tags = plan.field(c"roomTags");
        let profiles = RoomProfiles::new(library, library, plan);
        let indoor = faces
            .rooms()
            .iter()
            .map(|room| {
                let kind = profiles.kind(tags.resolve_child(room.tag));
                kind != c"exterior" && kind != c"porch"
            })
            .collect();
        let mut result = Self {
            faces,
            indoor,
            positions: std::collections::HashMap::new(),
        };
        for edge in faces.edges() {
            let left = result.is_indoor(edge.left);
            let right = result.is_indoor(edge.right);
            result
                .positions
                .entry(edge.wall)
                .or_insert_with(WallPosition::new)
                .include(left, right, dist(edge.a, edge.b));
        }
        result
    }

    fn is_indoor(&self, index: i32) -> bool {
        usize::try_from(index)
            .ok()
            .and_then(|i| self.indoor.get(i))
            .copied()
            .unwrap_or(false)
    }

    fn at(&self, wall: PlanRef<'_>) -> WallPosition {
        if let Some(position) = self.positions.get(&wall.as_ptr().cast_mut()) {
            return *position;
        }
        let middle = mul(add(wall.point(c"a"), wall.point(c"b")), 0.5);
        let side = mul(
            perp(unit(wall.direction())),
            wall.num(c"thickness") * 0.5 + 3.,
        );
        let left = self.is_indoor(self.faces.room_at(add(middle, side)));
        let right = self.is_indoor(self.faces.room_at(sub(middle, side)));
        let mut position = WallPosition::new();
        position.include(left, right, 1.);
        position
    }
}

/// # Safety
/// The native graph must be null or live for this call. Read the plan
/// and library before editing w, which can be a child of the plan.
#[no_mangle]
pub unsafe extern "C" fn orient_wall_layers(p: *mut Json, w: *mut Json, faces: *mut Faces) {
    if w.is_null() || (!editor_available() && !rendering_copy()) {
        return;
    }
    let position = unsafe {
        WallSides::new(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
            FaceView::from_raw(faces),
        )
        .at(PlanRef::from_raw(w))
    };
    position.orient(unsafe { PlanEdit::from_raw(w) }, true);
}

fn valid_alignment(o: PlanRef<'_>) -> bool {
    matches!(
        o.text(c"align").to_bytes(),
        b"exterior" | b"interior" | b"center" | b"main-inside" | b"main-outside"
    )
}

struct WallDefaults {
    outer: i32,
    inner: i32,
    outside: f64,
    inside: f64,
    by_location: bool,
}

impl WallDefaults {
    fn resolve(mut drawing: PlanEdit<'_>, by_location: bool) -> Option<Self> {
        let outer = default_wall(drawing.reborrow(), false)?;
        let inner = default_wall(drawing.reborrow(), true)?;
        let types = drawing.view().field(c"wallTypes");
        let outside = wall_width(types.at(outer));
        let inside = wall_width(types.at(inner));
        let mut settings = drawing.field(c"settings");
        if outside > 0.001 {
            settings.set_number(c"exteriorWallThickness", outside);
        }
        if inside > 0.001 {
            settings.set_number(c"interiorWallThickness", inside);
        }
        Some(Self {
            outer,
            inner,
            outside,
            inside,
            by_location,
        })
    }

    fn pick(
        &self,
        types: PlanRef<'_>,
        mut row: PlanEdit<'_>,
        interior: bool,
    ) -> Option<(i32, bool)> {
        let original = types.id_index(row.view().text(c"typeId"));
        let layered = layered_wall(row.view());
        if !layered {
            row.unset(c"pony");
            if row.view().has(c"typeAuto")
                || original.is_none()
                || matches!(
                    row.view().text(c"kind").to_bytes(),
                    b"divider" | b"slab-footing" | b"railing" | b"deck-railing"
                )
            {
                row.unset(c"typeId");
                row.unset(c"typeAuto");
                row.unset(c"extSide");
                return None;
            }
        }
        let width = row.view().num(c"thickness");
        let preferred = if interior { self.inner } else { self.outer };
        if layered && ((original.is_none() && row.view().has(c"typeId")) || self.by_location) {
            row.set_text(c"typeAuto", c"position");
        }
        if original.is_none() && !row.view().has(c"typeAuto") {
            if (width - self.inside).abs() <= 0.001 && (self.outside - self.inside).abs() > 0.001 {
                row.set_text(c"typeAuto", c"interior");
            } else if (width - self.outside).abs() <= 0.001
                || (interior && (width - self.inside).abs() <= 0.001)
            {
                row.set_text(c"typeAuto", c"position");
            }
        }
        let auto = row.view().has(c"typeAuto");
        let chosen = if auto {
            match row.view().text(c"typeAuto").to_bytes() {
                b"interior" => self.inner,
                b"exterior" => self.outer,
                _ => preferred,
            }
        } else {
            original.unwrap_or(preferred)
        };
        let resize = (!auto || original == Some(chosen))
            && (width - wall_width(types.at(chosen))).abs() > 0.001;
        Some((chosen, resize))
    }

    fn fix_wall(&self, mut drawing: PlanEdit<'_>, index: i32, position: WallPosition) {
        let (mut walls, types) = drawing.field_with(c"walls", c"wallTypes");
        let width = walls.view().at(index).num(c"thickness");
        let Some((mut target, resize)) = self.pick(types, walls.at(index), position.interior)
        else {
            return;
        };
        if resize {
            let Some(new) = resize_wall_type(drawing.reborrow(), target, width) else {
                return;
            };
            target = new;
        }
        let (mut walls, types) = drawing.field_with(c"walls", c"wallTypes");
        let mut row = walls.at(index);
        if resize {
            row.unset(c"typeAuto");
        }
        let selected = types.at(target);
        if !row.view().is(c"typeId", selected.id()) {
            row.set_text(c"typeId", selected.id());
        }
        let thickness = wall_width(selected);
        if thickness > 0. && (thickness - width).abs() > 0.001 {
            row.set_number(c"thickness", thickness);
        }
        position.orient(row.reborrow(), false);
        normalize_pony(row, types, selected.id());
    }
}

fn normalize_pony(mut wall: PlanEdit<'_>, types: PlanRef<'_>, default: &CStr) {
    if !wall.view().has(c"pony") {
        return;
    }
    if wall.view().field(c"pony").kind() != OBJECT {
        wall.unset(c"pony");
        return;
    }
    let max_height = fmax(1., wall.view().num(c"height") - 1.);
    let mut pony = wall.field(c"pony");
    if types.find_id(pony.view().text(c"lowerTypeId")).is_null() {
        pony.set_text(c"lowerTypeId", default);
    }
    let height = pony.view().number(c"height", 36.);
    pony.set_number(c"height", clamp(height, 1., max_height));
    if pony.view().is(c"align", c"main") {
        pony.set_text(c"align", c"main-inside");
    }
    if !pony.view().flag(c"cap") {
        pony.unset(c"cap");
    }
    if !valid_alignment(pony.view()) {
        pony.unset(c"align");
    }
}

fn restore_wall_types(library: PlanRef<'_>, mut drawing: PlanEdit<'_>, supplied: bool) {
    let builtin = library
        .field(c"templates")
        .find_id(c"blank")
        .field(c"plan")
        .field(c"wallTypes");
    if supplied {
        clean_types(drawing.field(c"wallTypes"));
    }
    if (!supplied || drawing.view().field(c"wallTypes").count() == 0) && builtin.count() != 0 {
        if let Some(copy) = builtin.duplicate() {
            drawing.replace(c"wallTypes", copy);
        }
    }
    let mut types = drawing.field(c"wallTypes");
    if types.view().count() != 0 && types.view().find_id(c"glass-wall").is_null() {
        if let Some(glass) = builtin.find_id(c"glass-wall").copy_as_item() {
            types.append_owned(glass);
        }
    }
}

pub(crate) fn repair_wall_types(
    library: PlanRef<'_>,
    mut drawing: PlanEdit<'_>,
    loading: bool,
    legacy: bool,
) {
    let supplied = drawing.view().field(c"wallTypes").kind() == ARRAY;
    let mut walls = drawing.field(c"walls");
    for index in 0..walls.view().count() {
        let mut wall = walls.at(index);
        normalize_curve(wall.reborrow());
        if loading && !supplied && layered_wall(wall.view()) {
            wall.unset(c"typeId");
            wall.unset(c"typeAuto");
        }
    }
    if loading {
        restore_wall_types(library, drawing.reborrow(), supplied);
    }
    if drawing.view().field(c"wallTypes").kind() != ARRAY {
        return;
    }
    let Some(defaults) = WallDefaults::resolve(drawing.reborrow(), loading && !legacy && !supplied)
    else {
        return;
    };
    for floor in 0..drawing.view().field(c"levels").count() {
        let level = drawing.view().field(c"levels").at(floor).id().to_owned();
        let (graph, _) = detect_rooms(drawing.view(), &level);
        if graph.limited() {
            continue;
        }
        let positions = WallSides::new(library, drawing.view(), FaceView::detected(&graph));
        for index in 0..drawing.view().field(c"walls").count() {
            let wall = drawing.view().field(c"walls").at(index);
            if wall.is(c"levelId", &level) {
                let position = positions.at(wall);
                defaults.fix_wall(drawing.reborrow(), index, position);
            }
        }
    }
}

/// # Safety
/// The editable drawing must be separate from the live scene library.
#[no_mangle]
pub unsafe extern "C" fn normalize_wall_types(p: *mut Json, loading: bool, legacy: bool) {
    if !editor_available() && !rendering_copy() {
        return;
    }
    unsafe {
        repair_wall_types(
            PlanRef::from_raw(scene_library().data),
            PlanEdit::from_raw(p),
            loading,
            legacy,
        )
    }
}

struct WallTypeChoice {
    id: CString,
    width: f64,
}

impl WallTypeChoice {
    fn new(definition: PlanRef<'_>) -> Option<Self> {
        let width = wall_width(definition);
        (width > 0. && width <= 1000.).then(|| Self {
            id: definition.id().to_owned(),
            width,
        })
    }

    fn apply(&self, mut wall: PlanEdit<'_>) -> bool {
        if !wall.view().has(c"a")
            || !wall.view().has(c"thickness")
            || wall.view().is(c"kind", c"divider")
        {
            return false;
        }
        wall.set_number(c"thickness", self.width);
        wall.set_text(c"typeId", &self.id);
        wall.unset(c"typeAuto");
        true
    }
}

fn wall_orientation(library: PlanRef<'_>, drawing: PlanRef<'_>, wall: PlanRef<'_>) -> WallPosition {
    let (graph, _) = detect_rooms(drawing, wall.text(c"levelId"));
    WallSides::new(library, drawing, FaceView::detected(&graph)).at(wall)
}

pub(crate) fn assign_wall_type(
    library: PlanRef<'_>,
    mut drawing: PlanEdit<'_>,
    target: i32,
    selection: impl Iterator<Item = *mut Json>,
) -> bool {
    let Some(choice) = WallTypeChoice::new(drawing.view().field(c"wallTypes").at(target)) else {
        return false;
    };
    let mut ok = true;
    for identity in selection {
        let Some((group, index, item)) = stored_entity(drawing.view(), identity) else {
            continue;
        };
        if !item.has(c"thickness") {
            continue;
        }
        if group != c"walls" || !choice.apply(drawing.field(c"walls").at(index)) {
            ok = false;
            continue;
        }
        let position = wall_orientation(
            library,
            drawing.view(),
            drawing.view().field(c"walls").at(index),
        );
        position.orient(drawing.field(c"walls").at(index), true);
    }
    ok
}

/// # Safety
/// The supplied nodes must be readable. The caller must also have
/// exclusive access to w, which may be a child of p.
#[no_mangle]
pub unsafe extern "C" fn apply_wall_type(p: *mut Json, w: *mut Json, type_: *mut Json) -> bool {
    if !editor_available() && !rendering_copy() {
        return false;
    }
    let Some(choice) = WallTypeChoice::new(unsafe { PlanRef::from_raw(type_) }) else {
        return false;
    };
    if !choice.apply(unsafe { PlanEdit::from_raw(w) }) {
        return false;
    }
    // Reborrow the plan only after applying the new thickness, then release
    // the detected floor before editing the wall again.
    let position = unsafe {
        wall_orientation(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
            PlanRef::from_raw(w),
        )
    };
    position.orient(unsafe { PlanEdit::from_raw(w) }, true);
    true
}

#[test]
fn applying_types_ignores_removed_walls_and_checks_the_target_index() {
    let mut plan = json::Owned::from_bytes(br#"{"walls":[{"a":{},"b":{"x":100},"thickness":7},{"a":{},"thickness":3}],"wallTypes":[{"id":"t","layers":[{"thickness":8}]}]}"#).unwrap();
    let walls = plan.view().field(c"walls");
    let first = walls.at(0).as_ptr().cast_mut();
    let removed = walls.at(1).as_ptr().cast_mut();
    plan.edit().field(c"walls").remove(1);
    assert!(!assign_wall_type(
        PlanRef::empty(),
        plan.edit(),
        -1,
        [first].into_iter()
    ));
    assert_eq!(plan.view().field(c"walls").at(0).num(c"thickness"), 7.);
    assert!(assign_wall_type(
        PlanRef::empty(),
        plan.edit(),
        0,
        [removed, first].into_iter()
    ));
    assert_eq!(plan.view().field(c"walls").at(0).num(c"thickness"), 8.);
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

fn pony_defaults(
    mut drawing: PlanEdit<'_>,
    wall_index: Option<i32>,
    height: f64,
    glass: bool,
) -> json::Owned {
    let wall = wall_index
        .map(|i| drawing.view().field(c"walls").at(i))
        .unwrap_or_else(PlanRef::empty);
    let exterior = wall.is_null() || !wall.text(c"extSide").is_empty();
    let settings = drawing.view().settings();
    let key = if settings.has(c"ponyDefaults") {
        c"ponyDefaults"
    } else {
        c"pony"
    };
    let types = drawing.view().field(c"wallTypes");
    let own = (!exterior)
        .then(|| types.id_index(wall.text(c"typeId")))
        .flatten();
    let mut lower = types
        .id_index(settings.field(key).text(c"lowerTypeId"))
        .or_else(|| types.id_index(c"stone-8"))
        .or_else(|| default_wall(drawing.reborrow(), false));
    if glass {
        lower = default_wall(drawing.reborrow(), true);
    } else if own.is_some() {
        lower = own;
    }
    let defaults = drawing.view().settings().field(key);
    let split = defaults.number(c"height", 36.);
    let lower_id = lower
        .map(|index| drawing.view().field(c"wallTypes").at(index).id())
        .unwrap_or(if glass { c"glass-wall" } else { c"stone-8" });
    let mut out = json::Owned::empty_object();
    out.edit().set_number(
        c"height",
        fmin(
            fmax(1., height - 12.),
            if glass || split < 1. { 36. } else { split },
        ),
    );
    out.edit().set_text(c"lowerTypeId", lower_id);
    let align = if glass {
        c"center"
    } else if valid_alignment(defaults) {
        defaults.text(c"align")
    } else {
        c"main-inside"
    };
    if align != c"interior" {
        out.edit().set_text(c"align", align);
    }
    if glass || (exterior && defaults.option(c"cap", true)) {
        out.edit().set_flag(c"cap", true);
    }
    out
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

struct WallAttributes {
    width: f64,
    kind: &'static CStr,
    fields: json::Owned,
}

impl WallAttributes {
    fn prepare(mut drawing: PlanEdit<'_>, level: i32, tool: WallTool) -> Self {
        let mut width = tool.width(drawing.view());
        let height = tool.height(drawing.view(), level);
        let variant = tool.variant;
        let preset = tool.preset.unwrap_or_default();
        let mut fields = json::Owned::empty_object();
        let mut attrs = fields.edit();
        if preset.height > 0. {
            attrs.set_number(c"height", height);
        }
        let kind = match tool.kind() {
            _ if variant == SLAB_FOOTING => {
                attrs.set_number(c"height", height);
                attrs.set_flag(c"noRoomDef", true);
                c"slab-footing"
            }
            DIVIDER => c"divider",
            HALF_WALL => {
                attrs.set_number(c"height", height);
                attrs.ensure_object(c"railing").set_text(c"style", c"solid");
                c"railing"
            }
            FOUNDATION => {
                if !drawing
                    .view()
                    .field(c"wallTypes")
                    .find_id(c"foundation-8")
                    .is_null()
                {
                    attrs.set_text(c"typeId", c"foundation-8");
                }
                c"foundation"
            }
            base => {
                let glass = matches!(variant, GLASS_WALL | GLASS_PONY);
                let interior = base == INTERIOR;
                let type_id = if glass {
                    c"glass-wall"
                } else {
                    drawing.view().settings().text(if interior {
                        c"interiorWallType"
                    } else {
                        c"exteriorWallType"
                    })
                };
                if let Some(mut row) = drawing.view().field(c"wallTypes").id_index(type_id) {
                    if preset.width > 0. {
                        if let Some(fit) = resize_wall_type(drawing.reborrow(), row, width) {
                            row = fit;
                            width = wall_width(drawing.view().field(c"wallTypes").at(row));
                        }
                    }
                    attrs.set_text(c"typeId", drawing.view().field(c"wallTypes").at(row).id());
                    if !glass && preset.width == 0. {
                        attrs.set_text(
                            c"typeAuto",
                            if interior { c"interior" } else { c"exterior" },
                        );
                    }
                }
                if matches!(variant, PONY_WALL | CURVE_PONY | GLASS_PONY) {
                    attrs.replace(c"pony", pony_defaults(drawing, None, height, glass));
                }
                c"wall"
            }
        };
        Self {
            width,
            kind,
            fields,
        }
    }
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

/// # Safety
/// The editor thread owns the active drawing throughout insertion.
#[no_mangle]
pub unsafe extern "C" fn draw_wall(a: V, b: V, tool: i32, variant: i32) -> *mut Json {
    if !editor_available() {
        return null_mut();
    }
    // SAFETY: one drawing edit covers preparing the options and placement.
    let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
    let floor = app().level.get();
    let level = drawing.view().field(c"levels").at(floor).id().to_owned();
    let attributes =
        WallAttributes::prepare(drawing.reborrow(), floor, WallTool::read(tool, variant));
    let spec = WallSpec::new(&level, attributes.kind, attributes.width)
        .with_fields(attributes.fields.view());
    let Some(index) = spec.insert(&mut drawing, a, b) else {
        return null_mut();
    };
    drawing.field(c"walls").at(index).as_mut_ptr()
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
    let WallAttributes {
        width,
        kind,
        fields: mut attrs,
    } = WallAttributes::prepare(
        unsafe { PlanEdit::from_raw(plan()) },
        app().level.get(),
        WallTool::read(tool, variant),
    );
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
    // SAFETY: each facet borrows the same private option tree. No row
    // address is retained while the wall collection can still change.
    let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
    let level = drawing
        .view()
        .field(c"levels")
        .at(app().level.get())
        .id()
        .to_owned();
    let spec = WallSpec::new(&level, kind, width).with_fields(attrs.view());
    for pair in arc.points.windows(2) {
        if spec.insert(&mut drawing, pair[0], pair[1]).is_none() {
            return false;
        }
    }
    let walls = drawing.view().field(c"walls");
    let Some(index) = (0..walls.count()).find(|&i| {
        walls.at(i).is(c"levelId", &level) && walls.at(i).field(c"curve").is(c"id", &key)
    }) else {
        return false;
    };
    let first = drawing.field(c"walls").at(index).as_mut_ptr();
    // SAFETY: placement is complete and the selected row is live.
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

pub(crate) fn copy_band(plan: PlanRef<'_>, region: PlanRef<'_>) -> Option<json::Owned> {
    if region.is_null() {
        return None;
    }
    let mut clip = json::Owned::empty_object();
    let key = paint_key(region.id(), c"face")?;
    let finish = plan.field(c"materials").text(&key);
    let mut band = clip.edit();
    band.set_flag(c"wallBand", true);
    band.set_text(
        c"material",
        if finish.is_empty() {
            DEFAULT_FACE
        } else {
            finish
        },
    );
    band.set_text(c"side", region.text(c"side"));
    band.set_number(c"y0", region.num(c"y0").min(region.num(c"y1")));
    band.set_number(c"y1", region.num(c"y0").max(region.num(c"y1")));
    Some(clip)
}

// Resolve all hosts and validate the entire batch before appending any rows.
// Use ordinary partial regions so wall pieces clip them at openings and slopes.
fn apply_band(
    lib: PlanRef<'_>,
    mut drawing: PlanEdit<'_>,
    band: PlanRef<'_>,
    targets: &[(*mut Json, &'static CStr)],
) -> Option<Vec<RegionChoice>> {
    let (bottom, top) = (band.num(c"y0"), band.num(c"y1"));
    let material = band.text(c"material");
    if targets.is_empty()
        || material.is_empty()
        || !(bottom >= 0. && top <= 10000. && top - bottom >= 0.5)
    {
        return None;
    }
    let mut edits = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for &(id, side) in targets {
        if !seen.insert((id, side)) {
            continue;
        }
        let plan = drawing.view();
        let wall = plan.field(c"walls").resolve_child(id);
        let end = length(wall.direction());
        if end < 0.5
            || !can_cover(lib, plan, wall)
            || matches!(
                wall.text(c"kind").to_bytes(),
                b"invisible" | b"slab-footing"
            )
        {
            return None;
        }
        let mut existing = None;
        for (i, r) in plan.field(c"wallRegions").children().enumerate() {
            if !r.is(c"wallId", wall.id())
                || !r.is(c"side", side)
                || r.num(c"s1") <= 0.
                || r.num(c"s0") >= end
            {
                continue;
            }
            if !r.flag(c"full")
                && (r.num(c"y1").max(r.num(c"y0")) <= bottom
                    || r.num(c"y1").min(r.num(c"y0")) >= top)
            {
                continue;
            }
            // Repainting the same extent is safe. Do not cover a different
            // finish with coincident surfaces or remove part of it silently.
            if r.flag(c"full")
                || r.num(c"s0").abs() > 0.001
                || (r.num(c"s1") - end).abs() > 0.001
                || r.num(c"y0") != bottom
                || r.num(c"y1") != top
                || group_locked(lib, plan, c"wallRegions", r)
                || existing.is_some()
            {
                return None;
            }
            existing = Some((i as i32, paint_key(r.id(), c"face")?));
        }
        let mut draft = json::Owned::empty_object();
        draft.edit().set_text(c"wallId", wall.id());
        draft.edit().set_text(c"side", side);
        for (key, value) in [(c"s0", 0.), (c"s1", end), (c"y0", bottom), (c"y1", top)] {
            draft.edit().set_number(key, value);
        }
        edits.push((draft, existing));
    }
    // Append before repainting so a failed allocation cannot leave an
    // existing row changed without the caller detecting a partial append.
    edits.sort_by_key(|(_, existing)| existing.is_some());
    let mut rows = Vec::new();
    for (draft, existing) in edits {
        if let Some((index, key)) = existing {
            if material == DEFAULT_FACE {
                drawing.field(c"materials").unset(&key);
            } else {
                drawing.ensure_object(c"materials").set_text(&key, material);
            }
            rows.push(RegionChoice {
                index,
                created: false,
            });
        } else {
            rows.push(append_face(&mut drawing, draft, material)?);
        }
    }
    Some(rows)
}

unsafe fn finish_band(band: PlanRef<'_>, targets: &[(*mut Json, &'static CStr)]) {
    let lib = unsafe { PlanRef::from_raw(scene_library().data) };
    let material = band.text(c"material");
    if unsafe { catalog_material(plan(), material.as_ptr().cast_mut()) }.is_null() {
        unsafe {
            notice(wide_ptr!(
                "That finish is unavailable in this plan. Choose a material from the library."
            ))
        };
        return;
    }
    let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
    let count = drawing.view().field(c"wallRegions").count();
    let Some(rows) = apply_band(lib, drawing.reborrow(), band, targets) else {
        if drawing.view().field(c"wallRegions").count() != count {
            unsafe { changed(false) };
        } else {
            unsafe {
                notice(wide_ptr!("No band applied. Check for locked walls, overlapping regions or elevations less than 1/2 inch apart."))
            };
        }
        return;
    };
    for (i, choice) in rows.iter().enumerate() {
        let row = choice.row(drawing.view());
        if i == 0 {
            unsafe { select_one(row) }
        } else {
            unsafe { toggle_selection(row) };
        }
    }
    unsafe { changed(true) };
}

thread_local! {
    // One entry per currently selected wall, discarded on a drawing change.
    static PICKED_FACES: RefCell<Vec<(DrawingMark, *mut Json, &'static CStr)>> = const { RefCell::new(Vec::new()) };
}

pub(crate) fn remember_wall_face(id: *mut Json, hit: PaintHit, extend: bool) {
    PICKED_FACES.with_borrow_mut(|faces| {
        faces.retain(|(mark, wall, _)| {
            extend && mark.current() && *wall != id && app().contains_item(*wall)
        });
        if !app().contains_item(id) || id.is_null() {
            return;
        }
        let slot = fixed_cstr(&hit.slot).to_bytes();
        let side = if slot.starts_with(b"left") || slot == b"lower-left" {
            c"left"
        } else if slot.starts_with(b"right") || slot == b"lower-right" {
            c"right"
        } else {
            return;
        };
        if let Some(mark) = DrawingMark::capture() {
            faces.push((mark, id, side));
        }
    });
}

fn band_targets(drawing: PlanRef<'_>, side: &CStr) -> Vec<(*mut Json, &'static CStr)> {
    let mut targets = Vec::new();
    let editor = app();
    for i in 0..editor.selection_len() {
        let id = editor.selection_at(i as i32);
        let wall = drawing.field(c"walls").resolve_child(id);
        if wall.is_null() {
            continue;
        }
        let outside =
            wall.is(c"extSide", c"right") || (!wall.has(c"extSide") && wall.flag(c"reverseLayers"));
        let right = match side.to_bytes() {
            b"picked" => PICKED_FACES.with_borrow(|faces| {
                faces
                    .iter()
                    .find(|(mark, wall, _)| *wall == id && mark.current())
                    .map_or(outside, |(_, _, face)| *face == c"right")
            }),
            b"right" => true,
            b"left" | b"both" => false,
            b"inside" => !outside,
            _ => outside,
        };
        targets.push((id, if right { c"right" } else { c"left" }));
        if side == c"both" {
            targets.push((id, c"right"));
        }
    }
    targets
}

unsafe fn band_dialog(mut band: json::Owned) {
    let Some(mark) = (unsafe { PropertyMark::capture() }) else {
        return;
    };
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    if band_targets(drawing, c"outside").is_empty() {
        unsafe {
            notice(wide_ptr!(
                "Select one or more walls first. Use Shift to add walls to the selection."
            ))
        };
        return;
    }
    let mats = finish_picker(
        unsafe { PlanRef::from_raw(scene_library().data) },
        unsafe { PlanRef::from_raw(app().catalog.get()) },
        drawing,
    );
    let mut fields = InspectorFields::default();
    let picked = app().view.get() != PLAN_VIEW
        && PICKED_FACES.with_borrow(|faces| {
            faces
                .iter()
                .any(|(mark, id, _)| mark.current() && app().contains_item(*id))
        });
    if picked {
        band.edit().set_text(c"side", c"picked");
    }
    fields.add(wide_str!("Band"), c"side", wide_str!("Wall faces"), CHOICE)
        .options(if picked {
            c"picked=Picked faces (exterior if unset)|outside=Exterior side|inside=Interior side|left=Left|right=Right|both=Both sides"
        } else { c"outside=Exterior side|inside=Interior side|left=Left|right=Right|both=Both sides" });
    fields
        .add(
            wide_str!("Band"),
            c"y0",
            wide_str!("Bottom above floor"),
            DISTANCE,
        )
        .range(0., 0., 9999.);
    fields
        .add(
            wide_str!("Band"),
            c"y1",
            wide_str!("Top above floor"),
            DISTANCE,
        )
        .range(36., 0.5, 10000.);
    fields
        .add(
            wide_str!("Band"),
            c"material",
            wide_str!("Material"),
            CHOICE,
        )
        .shared_items(&mats);
    if unsafe { fields.edit(wide_str!("Apply Wall Material Band"), &mut band) && mark.current() } {
        let targets = band_targets(
            unsafe { PlanRef::from_raw(plan()) },
            band.view().text(c"side"),
        );
        unsafe { finish_band(band.view(), &targets) };
    }
}

pub(crate) unsafe fn paste_band() {
    let Some(band) = (unsafe { PlanRef::from_raw(app().clipboard.get()) }).duplicate() else {
        return;
    };
    if band_targets(unsafe { PlanRef::from_raw(plan()) }, c"outside").is_empty() {
        let base =
            if app().view.get() == PLAN_VIEW || walker_view() || app().view.get() == FRAME_VIEW {
                EXTERIOR
            } else {
                SELECT_TOOL
            };
        unsafe { begin_variant(base, WALL_REGION, Some(band)) };
    } else {
        unsafe { band_dialog(band) };
    }
}

unsafe fn stamp_band(id: *mut Json, point: V) -> bool {
    let options = unsafe { PlanRef::from_raw(app().tool_options.get()) };
    if !options.flag(c"wallBand") {
        return false;
    }
    let wall = unsafe { PlanRef::from_raw(plan()) }
        .field(c"walls")
        .resolve_child(id);
    let side = if cross(wall.direction(), sub(point, wall.point(c"a"))) >= 0. {
        c"left"
    } else {
        c"right"
    };
    if let Some(band) = options.duplicate() {
        unsafe { finish_band(band.view(), &[(id, side)]) };
    }
    true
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
        && !walker_view()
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
                let q = add(wall.along(drag.a.x), drag.normal);
                if unsafe { stamp_band(identity, q) } {
                    return true;
                }
                if distance <= 4. {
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
    gl::draw_layer(gl::Layer::Scene, |pass| {
        pass.wall_highlight(ink);
        pass.vertices(gl::Primitive::Quads, |out| {
            for p in vertices {
                out.point(p);
            }
        });
    });
}

#[test]
fn bands_copy_heights_clip_openings_and_preserve_hosts() {
    let mut plan = json::Owned::from_bytes(
        br#"{
        "levels":[{"id":"L","height":96}],
        "walls":[
          {"id":"a","levelId":"L","a":{},"b":{"x":180},"height":96,"thickness":6},
          {"id":"b","levelId":"L","a":{"y":100},"b":{"x":140,"y":100},"height":96,"thickness":6}],
        "openings":[
          {"id":"door","kind":"door","wallId":"a","offset":42,"width":36,"sill":0,"height":80},
          {"id":"win","kind":"window","wallId":"a","offset":120,"width":40,"sill":30,"height":42}],
        "materials":{"src:face":"brick-red"},
        "wallRegions":[{"id":"src","wallId":"b","side":"left","s0":0,"s1":40,"y0":12,"y1":48}]
    }"#,
    )
    .unwrap();
    let p = plan.view();
    let band = copy_band(p, p.field(c"wallRegions").at(0)).unwrap();
    let walls = p.field(c"walls");
    let stamp = walls.stamp(p.field(c"openings").stamp(0));
    let a = walls.at(0).as_ptr().cast_mut();
    let b = walls.at(1).as_ptr().cast_mut();
    let lib = PlanRef::empty();
    let targets = [(a, c"left"), (b, c"right"), (a, c"left")];
    assert!(apply_band(lib, plan.edit(), band.view(), &[(a, c"left"), (b, c"left")]).is_none());
    assert_eq!(plan.view().field(c"wallRegions").count(), 1);
    for _ in 0..2 {
        assert_eq!(
            apply_band(lib, plan.edit(), band.view(), &targets)
                .unwrap()
                .len(),
            2
        );
        assert_eq!(plan.view().field(c"wallRegions").count(), 3);
    }
    let p = plan.view();
    assert_eq!(
        stamp,
        p.field(c"walls").stamp(p.field(c"openings").stamp(0))
    );
    let row = p.field(c"wallRegions").at(1);
    assert_eq!((row.num(c"y0"), row.num(c"y1")), (12., 48.));
    assert!(p
        .field(c"materials")
        .is(&paint_key(row.id(), c"face").unwrap(), c"brick-red"));
    let mut graph = DetectedFaces::new(p, c"L");
    let area =
        unsafe { visible_region_area(Library::default(), p, row, graph.as_ptr_for_read(), &[]) };
    assert!(
        (area - (180. * 36. - 36. * 36. - 40. * 18.)).abs() < 0.01,
        "{area}"
    );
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

const REGION_INPUTS: [&CStr; 5] = [c"s0", c"s1", c"y0", c"y1", c"_width"];

fn region_middle(region: PlanRef<'_>) -> f64 {
    (region.num(c"s0") + region.num(c"s1")) * 0.5
}

/// A whole face follows its bounding junctions. A partial rectangle is
/// measured from the start of the wall and moves with its original width.
fn resolve_region(
    walls: PlanRef<'_>,
    wall: PlanRef<'_>,
    prior: PlanRef<'_>,
    anchor: &mut f64,
    mut next: PlanEdit<'_>,
) -> bool {
    let was = prior.flag(c"full");
    let length = length(wall.direction());
    if !was {
        *anchor = clamp(region_middle(prior), 0., length);
    }
    if next.view().flag(c"full") {
        if !was || !next.view().is(c"side", prior.text(c"side")) {
            extend_region(walls, wall, &mut next, *anchor);
            next.set_number(c"y0", 0.);
            next.set_number(c"y1", wall.num(c"height"));
        } else {
            for key in [c"s0", c"s1", c"from", c"to"] {
                if prior.has(key) {
                    next.copy_field(prior, key);
                } else {
                    next.unset(key);
                }
            }
        }
    } else {
        if was {
            let spans = region_on_wall(walls, wall, prior);
            next.set_number(c"s0", spans.first().map_or(0., |s| s.lo));
            next.set_number(c"s1", spans.last().map_or(length, |s| s.hi));
            next.set_number(c"y0", 0.);
            next.set_number(c"y1", wall.num(c"height"));
        } else {
            let current = next.view();
            let changed = |field: &CStr| (current.num(field) - prior.num(field)).abs() > 1e-7;
            let end = (!changed(c"s1") && (changed(c"s0") || changed(c"_width")))
                .then(|| current.num(c"s0") + current.num(c"_width"));
            let top = current.num(c"y1");
            let bottom = current.num(c"y0");
            let lower = changed(c"y1") && top < bottom + 1.;
            let raise = changed(c"y0") && bottom > top - 1.;
            if let Some(end) = end {
                next.set_number(c"s1", end);
            }
            if lower {
                next.set_number(c"y0", top - 1.);
            } else if raise {
                next.set_number(c"y1", bottom + 1.);
            }
        }
        next.unset(c"from");
        next.unset(c"to");
        let thickness = wall.num(c"thickness");
        let [start, end, bottom, top] =
            [c"s0", c"s1", c"y0", c"y1"].map(|key| next.view().num(key));
        if !(start >= -thickness - 0.001
            && end <= length + thickness + 0.001
            && end - start >= 0.5
            && bottom >= 0.
            && top <= 10000.
            && top - bottom >= 0.5)
        {
            return false;
        }
    }
    let width = next.view().num(c"s1") - next.view().num(c"s0");
    next.set_number(c"_width", width);
    true
}

#[test]
fn region_width_tracks_the_moving_start_but_respects_an_explicit_end() {
    let walls = json::Owned::from_bytes(
        br#"[{"id":"w","a":{"x":1},"b":{"x":201},"thickness":6,"height":96}]"#,
    )
    .unwrap();
    let rect =
        json::Owned::from_bytes(br#"{"s0":20,"s1":120,"_width":100,"y0":1,"y1":90}"#).unwrap();
    let mut anchor = 0.;
    let mut check = |next: &mut json::Owned| {
        resolve_region(
            walls.view(),
            walls.view().at(0),
            rect.view(),
            &mut anchor,
            next.edit(),
        )
    };
    let mut draft = rect.view().duplicate().unwrap();
    draft.edit().set_number(c"s0", 60.);
    assert!(check(&mut draft));
    assert_eq!(draft.view().num(c"s1"), 160.);
    draft.edit().set_number(c"s1", 166.);
    assert!(check(&mut draft));
    assert_eq!(draft.view().num(c"_width"), 106.);
    draft.edit().set_number(c"s1", 207.);
    assert!(!check(&mut draft));
    assert_eq!(anchor, 70.);
    assert_eq!(rect.view().num(c"s1"), 120.);
}

#[derive(Clone)]
struct RegionReadout {
    area: CString,
    facing: CString,
}

impl RegionReadout {
    /// # Safety
    /// The library must stay available to the 3D clipping routine. Build
    /// and release the entire detected graph before dispatching any message.
    unsafe fn measure(
        library: Library,
        drawing: PlanRef<'_>,
        wall: PlanRef<'_>,
        region: PlanRef<'_>,
    ) -> Self {
        let level = wall.text(c"levelId");
        let mut graph = DetectedFaces::new(drawing, level);
        let faces = graph.as_ptr_for_read();
        let rises = drawing
            .field(c"levels")
            .id_index(level)
            .map(|index| unsafe { WallRises::build(library, drawing, index, faces) })
            .unwrap_or_default();
        let area =
            unsafe { visible_region_area(library, drawing, region, faces, rises.for_wall(wall)) };
        let text = if plan_units(drawing) >= MM {
            format!("{:.2} m\u{b2}", area * 0.0254 * 0.0254)
        } else {
            format!("{:.1} sq ft", area / 144.)
        };
        let side = nearest_room(
            graph.edges(),
            wall.as_ptr().cast_mut(),
            region.is(c"side", c"left"),
            wall.along(region_middle(region)),
        );
        let name = match FaceView::detected(&graph).room(side) {
            None => c"outside",
            Some(room) => {
                let name = drawing
                    .field(c"roomTags")
                    .resolve_child(room.tag)
                    .text(c"name");
                if name.is_empty() {
                    c"the room"
                } else {
                    name
                }
            }
        };
        Self {
            area: CString::new(text).unwrap_or_default(),
            facing: bounded_label(&[c"Facing ", name], 383),
        }
    }
}

struct RegionProgress {
    previous: Rc<json::Owned>,
    anchor: f64,
    readout: Option<RegionReadout>,
}

struct RegionEditor {
    initial: json::Owned,
    host: DrawingRow,
    source: DrawingRow,
    progress: RefCell<RegionProgress>,
}

impl RegionEditor {
    fn wall<'a>(&self, drawing: PlanRef<'a>) -> Option<PlanRef<'a>> {
        let index = self.host.locate(drawing)?;
        self.source.locate(drawing)?;
        Some(drawing.field(c"walls").at(index))
    }

    /// # Safety
    /// The editor owns the scene library through this measurement.
    unsafe fn refresh(
        &self,
        drawing: PlanRef<'_>,
        mut next: json::Owned,
    ) -> Option<(Rc<json::Owned>, RegionReadout)> {
        let wall = self.wall(drawing)?;
        let mut state = self.progress.try_borrow_mut().ok()?;
        let prior = state.previous.clone();
        if !resolve_region(
            drawing.field(c"walls"),
            wall,
            prior.view(),
            &mut state.anchor,
            next.edit(),
        ) {
            return None;
        }
        if state.readout.is_none() || !same_data(prior.view(), next.view()) {
            state.readout = Some(unsafe {
                RegionReadout::measure(scene_library(), drawing, wall, next.view())
            });
        }
        state.previous = Rc::new(next);
        Some((state.previous.clone(), state.readout.clone()?))
    }
}

/// # Safety
/// Run on the registered editor thread. The changes address serves
/// only to verify the current inspector and never outlives the callback.
unsafe extern "C" fn region_changes(h: *mut c_void, changes: *mut Json, context: *mut c_void) {
    let Some(editor) = InspectorContext::<RegionEditor>::lookup(context) else {
        return;
    };
    let Some(update) = InspectorUpdate::for_edit(h, changes, context) else {
        return;
    };
    let initial = editor.initial.view();
    let Some(next) = update.draft(initial) else {
        return;
    };
    let result = unsafe { editor.refresh(PlanRef::from_raw(plan()), next) };
    let enabled = !editor.progress.borrow().previous.view().flag(c"full");
    if let Some((values, labels)) = result {
        update.validation(None);
        for key in REGION_INPUTS {
            update.sync(initial, values.view(), key);
        }
        update.readout(c"_area", &labels.area);
        update.readout(c"_facing", &labels.facing);
    } else {
        update.validation(Some(wide_str!(
            "Keep the rectangle on the wall with end after start and top above bottom."
        )));
        update.readout(c"_area", c"");
        update.refresh(c"_facing");
    }
    for key in REGION_INPUTS {
        update.enable(key, enabled);
    }
}

fn region_fields(plan: PlanRef<'_>, wall: PlanRef<'_>, mats: InspectorChoices) -> InspectorFields {
    let len = length(wall.direction());
    let th = wall.num(c"thickness");
    let label = CString::new(plan_length_text(plan, len).as_bytes()).unwrap_or_default();
    let mut fields = InspectorFields::default();
    fields.add(
        wide_str!("Region"),
        c"full",
        wide_str!("Whole face"),
        CHECK_BOX,
    );
    fields
        .add(wide_str!("Region"), c"side", wide_str!("Wall side"), CHOICE)
        .options(c"left=Left|right=Right");
    fields
        .add(wide_str!("Region"), c"s0", wide_str!("Start"), DISTANCE)
        .range(0., -th, len + th);
    fields
        .add(wide_str!("Region"), c"s1", wide_str!("End"), DISTANCE)
        .range(0., -th, len + th);
    fields
        .add(wide_str!("Region"), c"y0", wide_str!("Bottom"), DISTANCE)
        .range(0., 0., 9999.);
    fields
        .add(wide_str!("Region"), c"y1", wide_str!("Top"), DISTANCE)
        .range(0., 1., 10000.);
    fields
        .add(
            wide_str!("Region"),
            c"material",
            wide_str!("Material"),
            CHOICE,
        )
        .shared_items(&mats);
    fields
        .add(wide_str!("Region"), c"_width", wide_str!("Width"), POSITIVE)
        .range(0., 1., len + 2. * th);
    fields
        .add(wide_str!("Region"), c"_area", wide_str!("Area"), READ_FIELD)
        .options(c"");
    fields
        .add(
            wide_str!("Wall"),
            c"_wall",
            wide_str!("Wall length"),
            READ_FIELD,
        )
        .options(&label);
    fields
        .add(
            wide_str!("Wall"),
            c"_facing",
            wide_str!("Selected side"),
            READ_FIELD,
        )
        .options(c"");
    fields
        .add(
            wide_str!("Wall"),
            c"_openings",
            wide_str!("Area"),
            READ_FIELD,
        )
        .options(c"Excludes doors, windows and intersecting walls.");
    fields
}

struct RegionForm {
    editor: Rc<RegionEditor>,
    fields: InspectorFields,
    stamp: Option<u64>,
    material_key: CString,
}

impl RegionForm {
    fn prepare(
        library: PlanRef<'_>,
        catalog: PlanRef<'_>,
        plan: PlanRef<'_>,
        identity: *mut Json,
    ) -> Option<Self> {
        let source = DrawingRow::capture(plan, c"wallRegions", identity)?;
        let region = plan.field(c"wallRegions").resolve_child(identity);
        let wall = plan.field(c"walls").find_id(region.text(c"wallId"));
        if !is_region_wall(wall) {
            return None;
        }
        let host = DrawingRow::capture(plan, c"walls", wall.as_ptr().cast_mut())?;
        let material_key = bounded_label(&[region.id(), c":face"], 767);
        let material = plan.field(c"materials").text(&material_key);
        let mut initial = region.duplicate()?;
        initial.edit().set_text(
            c"material",
            if material.is_empty() {
                c"stone-ledgestone"
            } else {
                material
            },
        );
        initial
            .edit()
            .set_number(c"_width", (region.num(c"s1") - region.num(c"s0")).abs());
        let progress = RefCell::new(RegionProgress {
            previous: Rc::new(initial.view().duplicate()?),
            anchor: region_middle(region),
            readout: None,
        });
        let fields = region_fields(plan, wall, finish_picker(library, catalog, plan));
        let editor = Rc::new(RegionEditor {
            initial,
            host,
            source,
            progress,
        });
        let stamp = (!visiting_specs()).then(|| plan.stamp(0));
        Some(Self {
            editor,
            fields,
            stamp,
            material_key,
        })
    }

    /// # Safety
    /// Show the inspector on the editor thread. The ticket owns the
    /// callback context even if a nested window closes its parent.
    unsafe fn show(&mut self) -> Option<json::Owned> {
        let mut values = self.editor.initial.view().duplicate()?;
        let context = InspectorContext::register(self.editor.clone())?;
        let options = Inspector {
            context: context.token(),
            on_edit: Some(region_changes),
            ..Inspector::default()
        };
        if unsafe {
            self.fields
                .edit_using(wide_str!("Wall Material Region"), &mut values, options)
        } {
            Some(values)
        } else {
            None
        }
    }

    fn apply(self, mut drawing: PlanEdit<'_>, mut values: json::Owned) -> Option<bool> {
        let index = self.editor.source.locate(drawing.view())?;
        let wall = self.editor.wall(drawing.view())?;
        let progress = self.editor.progress.borrow();
        if let Some(stamp) = self.stamp {
            if drawing.view().stamp(0) != stamp {
                return None;
            }
            values = progress.previous.view().duplicate()?;
        } else {
            // A synchronous property visit supplies only the changed fields.
            let mut anchor = progress.anchor;
            if !resolve_region(
                drawing.view().field(c"walls"),
                wall,
                progress.previous.view(),
                &mut anchor,
                values.edit(),
            ) {
                return Some(false);
            }
        }
        let material = values.view().text(c"material");
        if material == c"stone-ledgestone" {
            drawing.field(c"materials").unset(&self.material_key);
        } else {
            drawing
                .ensure_object(c"materials")
                .set_text(&self.material_key, material);
        }
        values.edit().unset(c"material");
        values.edit().unset(c"_width");
        let mut region = drawing.field(c"wallRegions").into_at(index);
        region.unset(c"from");
        region.unset(c"to");
        region.merge(values);
        Some(true)
    }
}

/// # Safety
/// The current editor owns the drawing and catalogs. The region is
/// identified by address only, including after any nested message loop.
unsafe fn edit_region(identity: *mut Json) {
    let Some(mut form) = (unsafe {
        RegionForm::prepare(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(app().catalog.get()),
            PlanRef::from_raw(plan()),
            identity,
        )
    }) else {
        return;
    };
    let Some(values) = (unsafe { form.show() }) else {
        return;
    };
    if let Some(ok) = form.apply(unsafe { PlanEdit::from_raw(plan()) }, values) {
        unsafe { changed(ok) };
    }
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

fn wall_controls(
    plan: PlanRef<'_>,
    curved: bool,
    insulation: Option<&std::ffi::CStr>,
) -> InspectorFields {
    let types = plan
        .field(c"wallTypes")
        .duplicate()
        .map(InspectorChoices::new);
    let foundation = plan.field(c"foundation");
    let settings = plan.settings();
    let mut fields = InspectorFields::default();
    fields
        .add(
            wide_str!("General"),
            c"height",
            wide_str!("Height at start"),
            POSITIVE,
        )
        .range(96., 0.1, 10000.);
    fields.add(
        wide_str!("General"),
        c"sloped",
        wide_str!("Sloping top"),
        CHECK_BOX,
    );
    fields
        .add(
            wide_str!("General"),
            c"heightB",
            wide_str!("Height at end"),
            DISTANCE,
        )
        .range(96., 0., 10000.);
    fields
        .add(
            wide_str!("General"),
            c"thickness",
            wide_str!("Thickness"),
            POSITIVE,
        )
        .range(6., 0.01, 1000.);
    fields.add(
        wide_str!("General"),
        c"noRoomDef",
        wide_str!("No room definition"),
        CHECK_BOX,
    );
    fields
        .add(
            wide_str!("General"),
            c"hatch",
            wide_str!("Hatching"),
            CHOICE,
        )
        .options(c"=None|diagonal=Diagonal|cross=Crosshatch|dense=Dense diagonal");
    let field = fields.add(
        wide_str!("Wall type"),
        c"typeId",
        wide_str!("Wall type"),
        CHOICE,
    );
    if let Some(types) = &types {
        field.shared_items(types);
    }
    fields.add(
        wide_str!("Wall type"),
        c"reverseLayers",
        wide_str!("Reverse layers"),
        CHECK_BOX,
    );
    fields.add(
        wide_str!("Wall type"),
        c"split",
        wide_str!("Pony wall"),
        CHECK_BOX,
    );
    let field = fields.add(
        wide_str!("Wall type"),
        c"pony.lowerTypeId",
        wide_str!("Lower wall type"),
        CHOICE,
    );
    if let Some(types) = &types {
        field.shared_items(types);
    }
    fields
        .add(
            wide_str!("Wall type"),
            c"pony.height",
            wide_str!("Split above floor"),
            POSITIVE,
        )
        .range(36., 1., 10000.);
    fields.add(wide_str!("Wall type"),c"pony.align",wide_str!("Align faces"),CHOICE).options(c"interior=Interior|exterior=Exterior|center=Center|main-inside=Main layer inside|main-outside=Main layer outside");
    fields.add(
        wide_str!("Wall type"),
        c"pony.cap",
        wide_str!("Cap"),
        CHECK_BOX,
    );
    if let Some(text) = insulation {
        fields
            .add(
                wide_str!("Wall type"),
                c"_insulation",
                wide_str!("Insulation"),
                READ_FIELD,
            )
            .options(text);
    }
    fields.add(
        wide_str!("Structure"),
        c"bearing",
        wide_str!("Bearing wall"),
        CHECK_BOX,
    );
    fields.add(
        wide_str!("Structure"),
        c"retainFraming",
        wide_str!("Retain wall framing"),
        CHECK_BOX,
    );
    fields.add(
        wide_str!("Foundation"),
        c"bearingFooting",
        wide_str!("Bearing wall with footing"),
        CHECK_BOX,
    );
    fields
        .add(
            wide_str!("Foundation"),
            c"footing",
            wide_str!("Footing below foundation wall"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Foundation"),
            c"footingWidth",
            wide_str!("Footing width"),
            POSITIVE,
        )
        .range(foundation.number(c"footingWidth", 16.), 0.1, 1200.);
    fields
        .add(
            wide_str!("Foundation"),
            c"footingDepth",
            wide_str!("Footing depth"),
            POSITIVE,
        )
        .range(foundation.number(c"footingDepth", 8.), 0.1, 1200.);
    fields
        .add(
            wide_str!("Foundation"),
            c"footingAlign",
            wide_str!("Footing alignment"),
            CHOICE,
        )
        .options(c"=Offset|main=Main layer|outside=Outside face");
    fields
        .add(
            wide_str!("Foundation"),
            c"footingOffset",
            wide_str!("Offset toward interior"),
            DISTANCE,
        )
        .range(0., -1200., 1200.);
    fields
        .add(
            wide_str!("Foundation"),
            c"sillPlate",
            wide_str!("Treated sill plate"),
            CHECK_BOX,
        )
        .initial(foundation.option(c"sillPlate", true) as i32 as f64);
    fields
        .add(
            wide_str!("Foundation"),
            c"sillWidth",
            wide_str!("Plate width"),
            POSITIVE,
        )
        .range(5.5, 0.5, 48.);
    fields
        .add(
            wide_str!("Foundation"),
            c"sillHeight",
            wide_str!("Plate thickness"),
            DISTANCE,
        )
        .range(1.5, 0., 12.);
    fields
        .add(
            wide_str!("Foundation"),
            c"sillCount",
            wide_str!("Number of plates"),
            REAL_VALUE,
        )
        .range(1., 1., 4.);
    fields.add(
        wide_str!("Roof"),
        c"roof.gable",
        wide_str!("Full gable wall"),
        CHECK_BOX,
    );
    fields.add(
        wide_str!("Roof"),
        c"roof.dutch",
        wide_str!("Dutch gable"),
        CHECK_BOX,
    );
    fields.add(
        wide_str!("Roof"),
        c"roof.shedHigh",
        wide_str!("High shed wall"),
        CHECK_BOX,
    );
    fields
        .add(
            wide_str!("Roof"),
            c"roof.pitch",
            wide_str!("Pitch"),
            ROOF_PITCH,
        )
        .range(settings.number(c"roofPitch", 6.), 0., 120.);
    fields
        .add(
            wide_str!("Roof"),
            c"roof.overhang",
            wide_str!("Overhang"),
            DISTANCE,
        )
        .range(settings.number(c"eaveOverhang", 18.), 0., 1200.);
    fields
        .add(
            wide_str!("Roof"),
            c"roof.upperPitch",
            wide_str!("Upper pitch"),
            ROOF_PITCH,
        )
        .range(0., 0., 120.);
    fields
        .add(
            wide_str!("Roof"),
            c"roof.upperStart",
            wide_str!("Upper pitch starts at"),
            DISTANCE,
        )
        .range(120., 0., 12000.);
    fields.add(
        wide_str!("Roof"),
        c"roof.knee",
        wide_str!("Knee wall"),
        CHECK_BOX,
    );
    fields.add(
        wide_str!("Roof"),
        c"roof.extendDown",
        wide_str!("Extend slope downward"),
        CHECK_BOX,
    );
    fields.add(
        wide_str!("Roof"),
        c"roof.noFrieze",
        wide_str!("Hide frieze board"),
        CHECK_BOX,
    );
    fields.add(wide_str!("Roof"),c"roof.bayRoof",wide_str!("Bay window roof"),CHOICE).options(c"=Follow bay walls|existing=Use existing roof|extend=Extend over bay|rect=Rectangular roof");
    fields
        .add(
            wide_str!("Roof returns"),
            c"roof.roofReturn.style",
            wide_str!("Return on gable wall"),
            CHOICE,
        )
        .options(c"none=None|hip=Hip|gable=Gable|full=Full");
    fields
        .add(
            wide_str!("Roof returns"),
            c"roof.roofReturn.length",
            wide_str!("Length"),
            POSITIVE,
        )
        .range(24., 6., 1200.);
    fields
        .add(
            wide_str!("Roof returns"),
            c"roof.roofReturn.extend",
            wide_str!("Extra projection"),
            DISTANCE,
        )
        .range(0., 0., 1200.);
    fields
        .add(
            wide_str!("Roof returns"),
            c"roof.roofReturn.sloping",
            wide_str!("Sloping"),
            CHECK_BOX,
        )
        .initial(1.);
    fields.add(
        wide_str!("Roof returns"),
        c"roof.roofReturn.gutters",
        wide_str!("Include gutters"),
        CHECK_BOX,
    );
    fields
        .add(
            wide_str!("Roof returns"),
            c"roof.roofReturn.shadowBoards",
            wide_str!("Shadow boards"),
            CHECK_BOX,
        )
        .initial(settings.flag(c"roofShadowBoards") as i32 as f64);
    fields
        .add(
            wide_str!("Roof returns"),
            c"roof.roofReturn.ridgeCaps",
            wide_str!("Ridge caps"),
            CHECK_BOX,
        )
        .initial(settings.option(c"roofRidgeCaps", true) as i32 as f64);
    fields
        .add(
            wide_str!("Geometry"),
            if curved { c"curve.r" } else { c"length" },
            if curved {
                wide_str!("Radius")
            } else {
                wide_str!("Length")
            },
            POSITIVE,
        )
        .range(0., 1., 1000000.);
    fields
        .add(
            wide_str!("Geometry"),
            if curved { c"curve.facet" } else { c"angle" },
            if curved {
                wide_str!("Facet angle (degrees)")
            } else {
                wide_str!("Angle (degrees)")
            },
            if curved { REAL_VALUE } else { DEGREES },
        )
        .range(
            7.5,
            if curved { 0.5 } else { -360. },
            if curved { 180. } else { 360. },
        );
    if !curved {
        fields
            .add(
                wide_str!("Geometry"),
                c"lock",
                wide_str!("Keep fixed"),
                CHOICE,
            )
            .options(c"start=Start|center=Center|end=End");
    }
    fields
}

struct WallForm {
    source: DrawingRow,
    stamp: Option<u64>,
    curved: bool,
    draft: json::Owned,
    fields: InspectorFields,
}

impl WallForm {
    fn prepare(mut drawing: PlanEdit<'_>, identity: *mut Json) -> Option<Self> {
        let source = DrawingRow::capture(drawing.view(), c"walls", identity)?;
        let index = source.locate(drawing.view())?;
        let walls = drawing.view().field(c"walls");
        let wall = walls.at(index);
        if !wall.has(c"a") || !wall.has(c"thickness") || !walls.find_id(wall.id()).same_node(wall) {
            return None;
        }
        let curved = wall.has(c"curve");
        let height = wall.num(c"height");
        let d = wall.direction();
        let mut draft = wall.duplicate()?;
        let mut data = draft.edit();
        data.set_number(c"length", length(d));
        data.set_number(
            c"angle",
            fmod(
                std::f64::consts::TAU - atan2(d.y, d.x),
                std::f64::consts::TAU,
            ),
        );
        data.set_flag(c"split", wall.has(c"pony"));
        data.set_flag(c"sloped", wall.has(c"heightB"));
        if !data.view().has(c"pony") {
            data.replace(
                c"pony",
                pony_defaults(drawing.reborrow(), Some(index), height, false),
            );
        }
        data.default_number(c"heightB", height);
        if !data.view().has(c"typeId") {
            data.set_text(c"typeId", c"");
        }
        let kind = drawing
            .view()
            .field(c"wallTypes")
            .find_id(draft.view().text(c"typeId"));
        let insulation = crate::insulation::attached_summary(kind);
        let fields = wall_controls(drawing.view(), curved, insulation.as_deref());
        // A batch visit does not dispatch messages. An interactive resize
        // can depend on other segments, openings, rooms and dimensions.
        let stamp = (!visiting_specs()).then(|| drawing.view().stamp(0));
        Some(Self {
            source,
            stamp,
            curved,
            draft,
            fields,
        })
    }

    fn ready(&self, drawing: PlanRef<'_>) -> Option<i32> {
        let index = self.source.locate(drawing)?;
        if self
            .stamp
            .is_some_and(|initial| drawing.stamp(0) != initial)
        {
            return None;
        }
        Some(index)
    }

    fn clean_roof(&mut self) {
        let mut roof = self.draft.edit().into_field(c"roof");
        if roof.view().field(c"roofReturn").is(c"style", c"none") {
            roof.unset(c"roofReturn");
        }
        if roof.view().text(c"bayRoof").is_empty() {
            roof.unset(c"bayRoof");
        }
    }
}

enum WallShapeEdit {
    Unchanged,
    Arc(f64, f64),
    Straight(V, V),
}

impl WallShapeEdit {
    fn read(wall: PlanRef<'_>, values: PlanRef<'_>) -> Self {
        let curve = wall.field(c"curve");
        if !curve.is_null() {
            let next = values.field(c"curve");
            let radius = next.num(c"r");
            let facet = next.number(c"facet", 7.5);
            if (radius - curve.num(c"r")).abs() > 0.0001
                || (facet - curve.number(c"facet", 7.5)).abs() > 0.0001
            {
                return Self::Arc(radius, facet);
            }
        } else {
            let direction = wall.direction();
            let delta = rotate(v(values.num(c"length"), 0.), -values.num(c"angle"));
            let anchor = match values.text(c"lock").to_bytes() {
                b"end" => 1.,
                b"center" => 0.5,
                _ => 0.,
            };
            if dist(direction, delta) > 1e-6 {
                let start = add(wall.point(c"a"), mul(sub(direction, delta), anchor));
                return Self::Straight(start, add(start, delta));
            }
        }
        Self::Unchanged
    }
}

fn wall_dimensions(mut wall: PlanEdit<'_>, values: PlanRef<'_>, new_width: Option<f64>) {
    if let Some(width) = new_width {
        wall.set_text(c"typeId", values.text(c"typeId"));
        wall.set_number(c"thickness", width);
        wall.unset(c"typeAuto");
    } else if (values.num(c"thickness") - wall.view().num(c"thickness")).abs() > 1e-6 {
        wall.set_number(c"thickness", values.num(c"thickness"));
        wall.unset(c"typeAuto");
    }
    wall.set_number(c"height", values.num(c"height"));
    if values.flag(c"sloped") {
        wall.set_number(c"heightB", values.num(c"heightB"));
    } else {
        wall.unset(c"heightB");
    }
}

fn wall_details(mut wall: PlanEdit<'_>, values: PlanRef<'_>) {
    for key in [
        c"bearing",
        c"hatch",
        c"noRoomDef",
        c"reverseLayers",
        c"roof",
        c"lock",
        c"bearingFooting",
        c"footing",
        c"footingWidth",
        c"footingDepth",
        c"footingAlign",
        c"footingOffset",
        c"sillPlate",
        c"sillWidth",
        c"sillHeight",
        c"sillCount",
    ] {
        wall.copy_field(values, key);
    }
    if wall.view().text(c"hatch").is_empty() {
        wall.unset(c"hatch");
    }
    if values.flag(c"split") {
        wall.copy_field(values, c"pony");
    } else {
        wall.unset(c"pony");
    }
}

/// # Safety
/// Run on the editor thread while the live drawing and scene library
/// are exclusively available to the wall and framing operations.
unsafe fn commit_wall_form(mut form: WallForm) -> Option<bool> {
    form.clean_roof();
    let values = form.draft.view();
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let row = form.ready(drawing)?;
    let walls = drawing.field(c"walls");
    let wall = walls.at(row);
    let identity = wall.as_ptr().cast_mut();
    let shape = WallShapeEdit::read(wall, values);
    let new_width = if !values.is(c"typeId", wall.text(c"typeId")) {
        let width = wall_width(drawing.field(c"wallTypes").find_id(values.text(c"typeId")));
        if !(width.is_finite() && width > 0.) {
            return Some(false);
        }
        Some(width)
    } else {
        None
    };
    if values.flag(c"split") && values.field(c"pony").num(c"height") >= values.num(c"height") {
        return Some(false);
    }
    let rows = if form.curved {
        // Selection does not dispatch. Resolve all identities against the
        // current list before applying the same edit to the whole arc.
        unsafe { select_curve(identity) };
        (0..selection_count())
            .map(|i| walls.child_index(selected_at(i)))
            .collect::<Option<Vec<_>>>()?
    } else {
        vec![row]
    };
    if rows.is_empty() {
        return Some(false);
    }
    let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
    for index in rows {
        let mut part = drawing.field(c"walls").into_at(index);
        wall_dimensions(part.reborrow(), values, new_width);
        let retain = values.flag(c"retainFraming");
        if retain != part.view().flag(c"retainFraming") {
            let parent = part.view().as_ptr();
            if !unsafe { retain_assembly(&mut drawing, FRAME_WALL, parent, retain) } {
                return Some(false);
            }
        }
        wall_details(drawing.field(c"walls").at(index), values);
    }
    // The shape operations can replace whole walls. No row borrow or
    // array position is used again after this call.
    Some(match shape {
        WallShapeEdit::Unchanged => true,
        WallShapeEdit::Arc(radius, facet) => unsafe { revise_curve(identity, radius, facet) },
        WallShapeEdit::Straight(start, end) => {
            // SAFETY: the current document was checked above. The calculation
            // uses the scene library synchronously and cannot invoke the UI.
            let (drawing, library) = unsafe {
                (
                    PlanEdit::from_raw(plan()),
                    PlanRef::from_raw(scene_library().data),
                )
            };
            WallMotion::Stretch {
                ends: [start, end],
                merge: true,
            }
            .apply(drawing, library, WallGroup::One(identity))
        }
    })
}

/// # Safety
/// Run in the current editor. The supplied identity is never dereferenced.
/// Interactive calls may dispatch nested Windows commands.
#[no_mangle]
pub unsafe extern "C" fn wall_specification(w: *mut Json) -> bool {
    if !on_editor_thread() || w.is_null() {
        return false;
    }
    let _guard = EditorGuard::enter();
    let region = unsafe { PlanRef::from_raw(plan()) }
        .field(c"wallRegions")
        .resolve_child(w);
    if region.has(c"wallId") && region.has(c"s0") {
        unsafe { edit_region(w) };
        return true;
    }
    let Some(mut form) = WallForm::prepare(unsafe { PlanEdit::from_raw(plan()) }, w) else {
        return false;
    };
    let title: &[u16] = if form.curved {
        wide_str!("Curved Wall Specification")
    } else {
        wide_str!("Wall Specification")
    };
    if unsafe { form.fields.edit(title, &mut form.draft) } {
        if let Some(ok) = unsafe { commit_wall_form(form) } {
            unsafe { changed(ok) };
        }
    }
    true
}

#[test]
fn changing_wall_length_keeps_the_chosen_point_fixed() {
    let row = json::Owned::from_bytes(br#"{"a":{"x":10,"y":2},"b":{"x":30,"y":2}}"#).unwrap();
    let mut values = json::Owned::from_bytes(br#"{"length":12,"angle":0}"#).unwrap();
    for (key, start) in [(c"start", 10.), (c"center", 14.), (c"end", 18.)] {
        values.edit().set_text(c"lock", key);
        let WallShapeEdit::Straight(a, b) = WallShapeEdit::read(row.view(), values.view()) else {
            panic!("expected a resize");
        };
        assert_eq!((a.x, b.x, a.y, b.y), (start, start + 12., 2., 2.));
    }
}

// Only the modal registration owns a reference to this draft. A list selection
// is an index, never a pointer into an array that can be compacted or replaced.
struct TypeEditor {
    layout: DialogFrame,
    host: *mut c_void,
    list: *mut c_void,
    grid: *mut c_void,
    types: json::Owned,
    exterior: i32,
    interior: i32,
    usage: std::collections::HashMap<CString, usize>,
    pony: [CString; 2],
    /// Types that a construction assembly describes.
    described: Vec<CString>,
    index: i32,
    layer: i32,
    headline_dirty: bool,
    original_width: [u16; 80],
}

pub(crate) const TYPE_USES: [&CStr; 5] = [
    c"exterior",
    c"interior",
    c"foundation",
    c"railing",
    c"other",
];
pub(crate) const USE_LABELS: [&[u16]; 5] = [
    wide_str!("Exterior wall"),
    wide_str!("Interior wall"),
    wide_str!("Foundation wall"),
    wide_str!("Railing"),
    wide_str!("Other"),
];

pub(crate) const STUD_SIZES: [(&CStr, f64); 6] = [
    (c"2x3", 2.5),
    (c"2x4", 3.5),
    (c"2x6", 5.5),
    (c"2x8", 7.25),
    (c"2x10", 9.25),
    (c"2x12", 11.25),
];

pub(crate) fn type_title(types: PlanRef<'_>, edited: PlanRef<'_>, name: &CStr, duplicate: bool) -> CString {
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

pub(crate) fn default_layers(mut t: PlanEdit<'_>) {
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
        let described = types
            .children()
            .filter(|t| construction::has_type(plan, t.id()))
            .map(|t| t.id().to_owned())
            .collect();
        let pony = settings.field(c"ponyDefaults");
        Some(Self {
            types: types.duplicate()?,
            exterior,
            interior,
            usage,
            pony: [c"lowerTypeId", c"upperTypeId"].map(|name| pony.text(name).to_owned()),
            described,
            index: exterior,
            layer: 0,
            headline_dirty: false,
            original_width: [0; 80],
            layout: DialogFrame::default(),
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
            || self.described.iter().any(|id| id.as_c_str() == t.id())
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
        fit_walls(plan, self.types);
        true
    }
}

/// Replace the wall types, and give every wall and default its new width.
pub(crate) fn fit_walls(mut plan: PlanEdit<'_>, types: json::Owned) {
    let list = types.view();
    let mut settings = plan.ensure_object(c"settings");
    for (key, thickness) in [
        (c"exteriorWallType", c"exteriorWallThickness"),
        (c"interiorWallType", c"interiorWallThickness"),
    ] {
        let width = wall_width(list.find_id(settings.view().text(key)));
        if width > 0.0 {
            settings.set_number(thickness, width);
        }
    }
    let mut walls = plan.field(c"walls");
    for i in 0..walls.view().count() {
        let mut w = walls.at(i);
        let name = w.view().text(c"typeId");
        if name.is_empty() {
            continue;
        }
        let width = wall_width(list.find_id(name));
        if width > 0.0 && (width - w.view().num(c"thickness")).abs() > 1e-6 {
            w.set_number(c"thickness", width);
        }
    }
    plan.replace(c"wallTypes", types);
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

pub(crate) fn finish_layer(mut row: PlanEdit<'_>, other_width: f64) -> bool {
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
            let split = pony_defaults(
                unsafe { PlanEdit::from_raw(plan()) },
                None,
                height,
                tool.variant == GLASS_PONY,
            );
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

unsafe fn polygon_room_options() {
    let Some(mark) = (unsafe { PropertyMark::capture() }) else {
        return;
    };
    let mut keys = json::Owned::empty_object();
    keys.edit().set_flag(c"polygonRoom", true);
    let prefs = unsafe { PlanRef::from_raw(app().prefs.get()) };
    let guard = ProfileRevision::capture_fields(ProfileFile::Settings, prefs, keys.view());
    let mut draft = prefs
        .field(c"polygonRoom")
        .duplicate()
        .unwrap_or_else(json::Owned::empty_object);
    let page = wide_str!("Room");
    let mut fields = InspectorFields::default();
    fields
        .add(page, c"by", wide_str!("Define by"), CHOICE)
        .options(c"side=Side length|corner=Radius to corner|flat=Radius to side");
    fields
        .add(page, c"sides", wide_str!("Number of sides"), INTEGER)
        .range(6., 3., 64.);
    fields
        .add(page, c"size", wide_str!("Side length or radius"), POSITIVE)
        .range(120., 12., 100000.);
    if !unsafe { fields.edit(wide_str!("Polygon Shaped Room"), &mut draft) }
        || !unsafe { mark.current() && guard.current_fields(keys.view()) }
    {
        return;
    }
    unsafe { PlanEdit::from_raw(app().prefs.get()) }.copy_property(c"polygonRoom", draft.view());
    unsafe { preferences_save() };
    if unsafe { mark.current() } {
        unsafe { begin_variant(ROOM, POLYGON_ROOM, Some(draft)) };
    }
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
        begin_variant(base, cmd, None);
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
            WALL_BAND => {
                let mut band = json::Owned::empty_object();
                band.edit().set_text(c"side", c"outside");
                band.edit().set_text(c"material", DEFAULT_FACE);
                band.edit().set_number(c"y0", 0.);
                band.edit().set_number(c"y1", 36.);
                unsafe { band_dialog(band) };
            }
            WALL_REGION => {
                begin_variant(
                    if app().view.get() == PLAN_VIEW
                        || (walker_view() as i32) != 0
                        || app().view.get() == FRAME_VIEW
                    {
                        EXTERIOR
                    } else {
                        SELECT_TOOL
                    },
                    cmd,
                    None,
                );
            }
            WALL_HATCH | SLAB_FOOTING | PONY_WALL | GLASS_WALL | GLASS_PONY => {
                begin_variant(
                    if cmd == SLAB_FOOTING {
                        FOUNDATION
                    } else {
                        EXTERIOR
                    },
                    cmd,
                    None,
                );
            }
            POLYGON_ROOM => {
                unsafe { polygon_room_options() };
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
            if unsafe { stamp_band(wall.as_ptr().cast_mut(), a) } {
                return true;
            }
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
        // SAFETY: finish the wall edit before notifying the editor.
        let drawing = unsafe { PlanEdit::from_raw(plan()) };
        if let Some(index) = editor_wall_slot(drawing.view(), p, 18. / tool_zoom()) {
            let mut row = drawing.into_field(c"walls").into_at(index);
            if row.view().text(c"hatch").is_empty() {
                row.set_text(c"hatch", c"diagonal");
            } else {
                row.unset(c"hatch");
            }
            let selected = row.as_mut_ptr();
            select_one(selected);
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
