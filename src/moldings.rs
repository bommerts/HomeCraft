use crate::*;
use std::ffi::{CStr, CString};

#[derive(Clone, Copy)]
struct Piece {
    a: V,
    b: V,
    n: V,
}

const MAX_RUN_PARTS: usize = 65_536;

#[derive(Default)]
struct Runs {
    pieces: Vec<Piece>,
    length: f64,
}

impl Runs {
    fn push(&mut self, a: V, b: V, n: V) {
        let len = dist(a, b);
        if len < 0.001 || self.pieces.len() >= MAX_RUN_PARTS {
            return;
        }
        self.pieces.push(Piece { a, b, n });
        self.length += len;
    }

    // Split at the first break so a run spanning the last and first edges
    // stays together. Preserve the first corner on unbroken loops.
    fn paths(mut self) -> Vec<(Vec<V>, bool)> {
        let n = self.pieces.len();
        if let Some(i) = self
            .pieces
            .iter()
            .enumerate()
            .position(|(i, piece)| dist(piece.b, self.pieces[(i + 1) % n].a) > 0.001)
        {
            self.pieces.rotate_left(i + 1);
        }
        let mut paths = Vec::new();
        let mut path = Vec::new();
        for (i, piece) in self.pieces.iter().enumerate() {
            if path.is_empty() {
                path.push(piece.a);
            }
            if i + 1 == n || dist(piece.b, self.pieces[i + 1].a) > 0.001 {
                let closed = path.len() >= 3 && dist(piece.b, path[0]) < 0.001;
                if !closed {
                    path.push(piece.b);
                }
                paths.push((std::mem::take(&mut path), closed));
            } else {
                path.push(piece.b);
            }
        }
        paths
    }

    fn custom(path: PlanRef<'_>) -> Self {
        let mut runs = Self::default();
        for edge in molding_edges(path).filter(|edge| !edge.hidden) {
            runs.push(edge.a, edge.b, edge.normal);
        }
        runs
    }
}

pub(crate) struct MoldingEdge {
    pub a: V,
    pub b: V,
    pub normal: V,
    pub hidden: bool,
}

/// Plan display, picking and the 3D sweep share the winding, closing edge
/// and skip rules. Open paths never acquire an extra closing segment.
pub(crate) fn molding_edges(path: PlanRef<'_>) -> impl Iterator<Item = MoldingEdge> + '_ {
    let outline = path.field(c"pts");
    let closed = path.flag(c"closed");
    let side = if (closed && ring_signed_area(outline) < 0.) != path.flag(c"flip") {
        -1.
    } else {
        1.
    };
    let n = outline.count();
    let skip = path.field(c"skip");
    let hidden = (skip.count() > 0).then(|| edge_mask(skip, n));
    (0..n - i32::from(!closed)).map(move |i| {
        let a = outline.at(i).xy();
        let b = outline.at((i + 1) % n).xy();
        let normal = mul(perp(unit(sub(b, a))), side);
        let hidden = hidden.as_ref().and_then(|flags| flags.get(i as usize)) == Some(&true);
        MoldingEdge {
            a,
            b,
            normal,
            hidden,
        }
    })
}

pub(crate) fn trim_depth(library: PlanRef, drawing: PlanRef, path: PlanRef) -> f64 {
    MoldingSource::new(library, drawing).depth(path)
}

#[derive(Clone, Default)]
struct Section {
    outline: Vec<V>,
    bottom: f64,
    top: f64,
    z: f64,
}

#[derive(Clone, Copy)]
enum Placement<'a> {
    Room { tag: PlanRef<'a>, ceiling: f64 },
    Path(f64),
}

impl<'a> TrimFloor<'a> {
    fn placement(&self, index: i32, fallback: f64) -> Placement<'a> {
        let tag = self
            .faces
            .room(index)
            .map(|room| self.drawing.field(c"roomTags").resolve_child(room.tag))
            .unwrap_or(PlanRef::empty());
        let ceiling = low_ceiling(self.drawing, self.faces, index, fallback);
        Placement::Room { tag, ceiling }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MoldingKind {
    Base,
    Chair,
    Crown,
}

impl MoldingKind {
    const ALL: [Self; 3] = [Self::Base, Self::Chair, Self::Crown];
    fn named(name: &CStr) -> Self {
        if name == c"crown" {
            Self::Crown
        } else if name == c"chair" {
            Self::Chair
        } else {
            Self::Base
        }
    }
    fn key(self) -> &'static CStr {
        match self {
            Self::Base => c"base",
            Self::Chair => c"chair",
            Self::Crown => c"crown",
        }
    }
    fn slot(self) -> &'static CStr {
        match self {
            Self::Base => c"base-molding",
            Self::Chair => c"chair-rail",
            Self::Crown => c"crown-molding",
        }
    }
    fn label(self) -> &'static CStr {
        match self {
            Self::Base => c"Base Molding",
            Self::Chair => c"Chair Rail",
            Self::Crown => c"Crown Molding",
        }
    }
    fn default_profile(self) -> &'static CStr {
        match self {
            Self::Base => c"base-colonial",
            Self::Chair => c"chair-rail",
            Self::Crown => c"crown-classic",
        }
    }
    fn item(self, profile: PlanRef, height: f64, offset: f64) -> json::Owned {
        let mut result = json::Owned::empty_object();
        let mut item = result.edit();
        item.set_text(c"profile", profile.id());
        item.set_text(c"type", self.key());
        item.set_number(
            c"height",
            if height > 0. {
                height
            } else {
                profile.num(c"size")
            },
        );
        item.set_number(c"vOffset", offset);
        result
    }
}

fn kind_index(item: PlanRef) -> i32 {
    MoldingKind::named(item.text(c"type")) as i32
}

unsafe fn trim_data(lib: Library) -> *mut Json {
    return get(lib.data, c"trim".as_ptr().cast_mut());
}

unsafe fn profile_by_id(lib: Library, key: *mut i8) -> *mut Json {
    return find_id(get(trim_data(lib), c"profiles".as_ptr().cast_mut()), key);
}

fn molding_defaults(library: PlanRef, drawing: PlanRef) -> json::Owned {
    let mut defaults = library
        .field(c"trim")
        .field(c"defaults")
        .duplicate()
        .unwrap_or_else(json::Owned::empty_object);
    defaults
        .edit()
        .merge_from(drawing.settings().field(c"moldings"));
    defaults
}

#[derive(Clone, Copy)]
struct MoldingSource<'a> {
    library: PlanRef<'a>,
    functions: PlanRef<'a>,
    drawing: PlanRef<'a>,
}

impl<'a> MoldingSource<'a> {
    fn new(library: PlanRef<'a>, drawing: PlanRef<'a>) -> Self {
        Self {
            library,
            functions: library,
            drawing,
        }
    }
    fn profile(self, id: &CStr) -> PlanRef<'a> {
        self.library.field(c"trim").field(c"profiles").find_id(id)
    }
    fn chair_height(self) -> f64 {
        self.drawing
            .settings()
            .field(c"moldings")
            .number(c"chairRailHeight", 34.)
    }
    fn validated(self, items: PlanRef) -> json::Owned {
        let mut result = json::Owned::empty_array();
        for item in items.children().filter(|item| item.kind() == OBJECT) {
            let kind = MoldingKind::named(item.text(c"type"));
            let mut profile = self.profile(item.text(c"profile"));
            if profile.is_null() {
                profile = self.profile(kind.default_profile());
            }
            if profile.is_null() {
                continue;
            }
            let default = if kind == MoldingKind::Chair {
                self.chair_height()
            } else {
                0.
            };
            let mut row = kind.item(
                profile,
                item.num(c"height"),
                item.number(c"vOffset", default),
            );
            let width = item.num(c"width");
            let offset = item.num(c"hOffset");
            if width > 0. {
                row.edit().set_number(c"width", width);
            }
            if offset != 0. {
                row.edit().set_number(c"hOffset", offset);
            }
            result.edit().append_owned(row);
        }
        result
    }

    fn by_type(self, room: PlanRef) -> json::Owned {
        let key = room.text(c"type");
        let key = if key.is_empty() { c"unspecified" } else { key };
        let edits = self.drawing.field(c"roomTypeEdits").field(key);
        let custom = edits.field(c"moldings");
        if custom.kind() == ARRAY {
            return self.validated(custom);
        }
        let types = self.library.field(c"rooms");
        let mut base = types.find_id(key);
        if base.is_null() && !edits.text(c"from").is_empty() {
            base = types.find_id(edits.text(c"from"));
        }
        let kind = RoomProfiles::new(self.library, self.functions, self.drawing).kind(room);
        let mut trim = edits.text(c"trim");
        if trim.is_empty() {
            trim = base.text(c"trim");
        }
        if kind == c"exterior" {
            trim = c"none";
        } else if kind == c"open-below" {
            trim = c"crown-only";
        } else if base.is_null() || !base.is(c"kind", kind) {
            if kind != c"interior" {
                trim = c"none";
            } else if trim.is_empty() || trim == c"none" {
                trim = c"standard";
            }
        } else if trim.is_empty() {
            trim = if kind == c"interior" {
                c"standard"
            } else {
                c"none"
            };
        }
        let formal = trim == c"formal";
        let standard = trim == c"standard";
        let dining = edits.option(c"chairRail", base.flag(c"chairRail"));
        let defaults = molding_defaults(self.library, self.drawing);
        let d = defaults.view();
        let mut result = json::Owned::empty_array();
        let base_on = formal || standard || trim == c"utility";
        let chair_on = formal
            && (d.is(c"chairRailIn", c"formal") || d.is(c"chairRailIn", c"dining") && dining);
        let crown_on = (formal || trim == c"crown-only") && !d.is(c"crownIn", c"none")
            || standard && d.is(c"crownIn", c"all");
        for (which, active, key) in [
            (MoldingKind::Base, base_on, c"baseProfile"),
            (MoldingKind::Chair, chair_on, c"chairRailProfile"),
            (MoldingKind::Crown, crown_on, c"crownProfile"),
        ] {
            if !active {
                continue;
            }
            let profile = self.profile(d.text(key));
            if profile.is_null() {
                continue;
            }
            let (height, offset) = match which {
                MoldingKind::Base => (d.num(c"baseHeight"), 0.),
                MoldingKind::Chair => (profile.num(c"size"), d.num(c"chairRailHeight")),
                MoldingKind::Crown => (d.num(c"crownHeight"), 0.),
            };
            let mut item = which.item(profile, height, offset);
            if which == MoldingKind::Base && d.num(c"baseWidth") > 0. {
                item.edit().set_number(c"width", d.num(c"baseWidth"));
            }
            result.edit().append_owned(item);
        }
        result
    }

    /// Legacy chair rail height was the mounting position. Its profile
    /// supplied the section height, unlike base and crown moldings.
    fn room(self, room: PlanRef) -> json::Owned {
        let own = room.field(c"moldingList");
        if own.kind() == ARRAY {
            return self.validated(own);
        }
        let old = room.field(c"moldings");
        if room.flag(c"foundationAuto") && room.is(c"name", c"Garage Slab") && old.is_null() {
            return json::Owned::empty_array();
        }
        let defaults = self.by_type(room);
        if old.kind() != OBJECT {
            return defaults;
        }
        let mut result = json::Owned::empty_array();
        for (kind, key) in MoldingKind::ALL
            .into_iter()
            .zip([c"base", c"chairRail", c"crown"])
        {
            let spec = old.field(key);
            if spec.is_null() {
                copy_courses(result.edit(), defaults.view(), kind);
                continue;
            }
            let profile = self.profile(spec.text(c"profile"));
            if profile.is_null() {
                continue;
            }
            let h = spec.num(c"height");
            let (height, offset) = if kind == MoldingKind::Chair {
                (
                    profile.num(c"size"),
                    if h == 0. { self.chair_height() } else { h },
                )
            } else {
                (h, 0.)
            };
            result
                .edit()
                .append_owned(kind.item(profile, height, offset));
        }
        result
    }

    fn chosen(self, tag: PlanRef, choices: PlanRef) -> json::Owned {
        let defaults = self.by_type(tag);
        let old = self.room(tag);
        let mut result = json::Owned::empty_array();
        for kind in MoldingKind::ALL {
            let key = choices.text(kind.key());
            if key == c"none" {
                continue;
            }
            let profile = self.profile(key);
            if !profile.is_null() && MoldingKind::named(profile.text(c"kind")) == kind {
                let fallback = if kind == MoldingKind::Chair {
                    self.chair_height()
                } else {
                    0.
                };
                let offset = old
                    .view()
                    .children()
                    .find(|row| MoldingKind::named(row.text(c"type")) == kind)
                    .map_or(fallback, |previous| previous.number(c"vOffset", fallback));
                result
                    .edit()
                    .append_owned(kind.item(profile, profile.num(c"size"), offset));
            } else {
                copy_courses(
                    result.edit(),
                    if key == c"default" {
                        defaults.view()
                    } else {
                        old.view()
                    },
                    kind,
                );
            }
        }
        result
    }
}

fn copy_courses(mut out: PlanEdit, rows: PlanRef, kind: MoldingKind) {
    for item in rows
        .children()
        .filter(|row| MoldingKind::named(row.text(c"type")) == kind)
    {
        if let Some(copy) = item.duplicate() {
            out.append_owned(copy);
        }
    }
}

pub(crate) fn room_trim(library: PlanRef, drawing: PlanRef, room: PlanRef) -> json::Owned {
    MoldingSource::new(library, drawing).room(room)
}

/// # Safety
/// The scene library and source trees are readable for this lookup.
/// The caller receives a new independent list to release with drop.
#[no_mangle]
pub unsafe extern "C" fn room_moldings(lib: Library, p: *mut Json, room: *mut Json) -> *mut Json {
    let (library, drawing, tag) = unsafe {
        (
            PlanRef::from_raw(lib.data),
            PlanRef::from_raw(p),
            PlanRef::from_raw(room),
        )
    };
    let functions = if library.is_null() {
        unsafe { PlanRef::from_raw(scene_library().data) }
    } else {
        library
    };
    MoldingSource {
        library,
        functions,
        drawing,
    }
    .room(tag)
    .into_raw()
}

pub(crate) fn migrate_trim(library: PlanRef, mut drawing: PlanEdit) {
    for i in 0..drawing.view().field(c"roomTags").count() {
        let tag = drawing.view().field(c"roomTags").at(i);
        let next = (tag.has(c"moldings") && !tag.has(c"moldingList"))
            .then(|| room_trim(library, drawing.view(), tag));
        let mut tags = drawing.field(c"roomTags");
        let mut tag = tags.at(i);
        if let Some(list) = next {
            tag.replace(c"moldingList", list);
        }
        tag.unset(c"moldings");
    }
    for i in 0..drawing.view().field(c"moldingPolylines").count() {
        let items = drawing
            .view()
            .field(c"moldingPolylines")
            .at(i)
            .field(c"items");
        if items.is_null() {
            continue;
        }
        let list = MoldingSource::new(library, drawing.view()).validated(items);
        drawing
            .field(c"moldingPolylines")
            .at(i)
            .replace(c"items", list);
    }
}

/// # Safety
/// The model is exclusively editable and the scene library is readable.
#[no_mangle]
pub unsafe extern "C" fn migrate_molding_lists(p: *mut Json) {
    let (library, drawing) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanEdit::from_raw(p),
        )
    };
    migrate_trim(library, drawing)
}

fn trim_wall(w: PlanRef<'_>) -> bool {
    return !w.is_null()
        && !w.is(c"kind", c"divider")
        && !w.is(c"kind", c"railing")
        && !w.is(c"kind", c"deck-railing")
        && !w.is(c"kind", c"slab-footing");
}

fn blocks_trim(library: PlanRef<'_>, item: PlanRef<'_>) -> bool {
    let props = item.field(c"props");
    if props.has(c"suppressRoomMoldings") {
        return props.flag(c"suppressRoomMoldings");
    }
    let category = catalog_definition(library, item)
        .text(c"category")
        .to_bytes();
    let has = |word: &str| category.windows(word.len()).any(|s| s == word.as_bytes());
    category
        .get(..8)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(b"cabinets"))
        && !has("Wall")
        && !has("Upper")
        && [
            "Base", "Full", "Tall", "Pantry", "Vanit", "Bath", "Island", "Utility",
        ]
        .into_iter()
        .any(has)
}

#[derive(Clone, Copy)]
struct TrimEdge<'a> {
    wall: PlanRef<'a>,
    a: V,
    b: V,
}

impl TrimEdge<'_> {
    fn touches(self, point: V) -> bool {
        dist(point, self.a) < 0.05 || dist(point, self.b) < 0.05
    }
    fn midpoint(self) -> V {
        mul(add(self.a, self.b), 0.5)
    }
}

/// Resolve wall identities against the current drawing once. A graph from
/// another drawing cannot turn a stale wall address into a reference.
struct TrimFloor<'a> {
    library: PlanRef<'a>,
    drawing: PlanRef<'a>,
    level: &'a CStr,
    faces: FaceView<'a>,
    edges: Vec<TrimEdge<'a>>,
    interior: Option<Vec<Vec<usize>>>,
}

impl<'a> TrimFloor<'a> {
    fn new(
        library: PlanRef<'a>,
        drawing: PlanRef<'a>,
        level: &'a CStr,
        faces: FaceView<'a>,
        group: bool,
    ) -> Self {
        let walls: std::collections::HashMap<_, _> = drawing
            .field(c"walls")
            .children()
            .map(|w| (w.as_ptr(), w))
            .collect();
        let edges: Vec<_> = faces
            .edges()
            .iter()
            .map(|e| TrimEdge {
                wall: walls
                    .get(&e.wall.cast_const())
                    .copied()
                    .unwrap_or(PlanRef::empty()),
                a: e.a,
                b: e.b,
            })
            .collect();
        // Keep drawing order for joined profiles and nested rooms.
        let interior = (group && faces.rooms().len() >= 2 && !edges.is_empty()).then(|| {
            let mut rooms = vec![Vec::new(); faces.rooms().len()];
            for (i, edge) in edges.iter().enumerate() {
                if trim_wall(edge.wall) {
                    if let Some(room) = rooms.get_mut(faces.room_at(edge.midpoint()) as usize) {
                        room.push(i);
                    }
                }
            }
            rooms
        });
        Self {
            library,
            drawing,
            level,
            faces,
            edges,
            interior,
        }
    }

    /// # Safety
    /// The scene's JSON trees and detection arrays must be live and
    /// immutable for the lifetime of this floor.
    unsafe fn from_scene(scene: &Scene, group: bool) -> Self {
        unsafe {
            Self::new(
                PlanRef::from_raw(scene.lib.data),
                PlanRef::from_raw(scene.plan),
                PlanRef::from_raw(scene.level).id(),
                FaceView::from_raw(scene.faces),
                group,
            )
        }
    }

    fn joined(&self, except: usize, p: V) -> bool {
        self.edges
            .iter()
            .enumerate()
            .any(|(i, e)| i != except && e.touches(p))
    }

    // Offset the two faces independently at a T in a free-standing partition.
    fn inner_end(&self, index: usize, point: V, inward: V, h: f64) -> V {
        let q = add(point, mul(perp(inward), h));
        let mut end = 0.;
        for (i, e) in self.edges.iter().enumerate() {
            if i == index || !trim_wall(e.wall) {
                continue;
            }
            let d = if dist(point, e.a) < 0.05 {
                unit(sub(e.b, e.a))
            } else if dist(point, e.b) < 0.05 {
                unit(sub(e.a, e.b))
            } else {
                continue;
            };
            let across = cross(inward, d) * if h < 0. { -1. } else { 1. };
            if across < 0.0001 {
                continue;
            }
            let thickness = e.wall.num(c"thickness");
            let stop = (dot(inward, d) * h.abs() + thickness * 0.5) / across;
            if stop > 0. && stop < 12. * fmax(h, thickness) {
                end = fmax(end, stop);
            }
        }
        add(q, mul(inward, end))
    }

    fn room_runs(&self, index: i32, bottom: f64, top: f64) -> Runs {
        let boundary = self.faces.boundary_edges(index);
        let corners = self.faces.corners(index);
        let n = boundary.len();
        if n < 3 || corners.len() != n {
            return Runs::default();
        }
        let mut builder = RunBuilder {
            floor: self,
            bottom,
            top,
            runs: Runs::default(),
            gaps: Vec::new(),
        };
        let mut bounded = vec![false; self.edges.len()];
        for (i, &half) in boundary.iter().enumerate() {
            let Some((_, start, end)) = self.faces.directed(half) else {
                continue;
            };
            let idx = half as usize / 2;
            let edge = self.edges[idx];
            bounded[idx] = true;
            let j = (i + 1) % n;
            let u = unit(sub(end, start));
            let thickness = edge.wall.num(c"thickness");
            let a = if boundary[(i + n - 1) % n] == half ^ 1 {
                add(start, mul(perp(u), thickness * 0.5))
            } else {
                corners[i]
            };
            let b = corners[j];
            builder.wall_piece(a, b, edge, false);
            if boundary[j] == half ^ 1 {
                builder.wall_piece(b, sub(b, mul(perp(u), thickness)), edge, true);
            }
        }
        let mut partition = |i: usize| {
            if bounded[i] {
                return;
            }
            let e = self.edges[i];
            let u = unit(sub(e.b, e.a));
            let back = mul(u, -1.);
            let h = e.wall.num(c"thickness") * 0.5;
            let q = [
                self.inner_end(i, e.a, u, h),
                self.inner_end(i, e.b, back, -h),
                self.inner_end(i, e.b, back, h),
                self.inner_end(i, e.a, u, -h),
            ];
            for (k, &a) in q.iter().enumerate() {
                let cap = k % 2 != 0;
                if cap && self.joined(i, if k == 1 { e.b } else { e.a }) {
                    continue;
                }
                let b = q[(k + 1) % 4];
                let probe = add(mul(add(a, b), 0.5), mul(perp(unit(sub(b, a))), 2.));
                if self.faces.room_at(probe) == index {
                    builder.wall_piece(a, b, e, cap);
                }
            }
        };
        if let Some(rooms) = &self.interior {
            for &i in &rooms[index as usize] {
                partition(i);
            }
        } else {
            for (i, e) in self.edges.iter().enumerate() {
                if !bounded[i] && trim_wall(e.wall) && self.faces.room_at(e.midpoint()) == index {
                    partition(i);
                }
            }
        }
        builder.runs
    }
}

struct RunBuilder<'f, 'a> {
    floor: &'f TrimFloor<'a>,
    bottom: f64,
    top: f64,
    runs: Runs,
    gaps: Vec<Range1>,
}

impl RunBuilder<'_, '_> {
    fn gap(&mut self, lo: f64, hi: f64, len: f64) {
        let lo = fmax(0., lo);
        let hi = fmin(len, hi);
        if hi <= lo || self.gaps.len() >= MAX_RUN_PARTS {
            return;
        }
        self.gaps.push(Range1 { lo, hi });
    }

    fn wall_piece(&mut self, a: V, b: V, edge: TrimEdge<'_>, end: bool) {
        let w = edge.wall;
        let len = dist(a, b);
        let origin = w.point(c"a");
        let s0 = dist(origin, edge.a);
        let s1 = dist(origin, edge.b);
        if len < 0.75
            || !trim_wall(w)
            || fmin(wall_height_at(w, s0), wall_height_at(w, s1)) < self.top - 0.01
        {
            return;
        }
        let u = unit(sub(b, a));
        let n = perp(u);
        self.gaps.clear();
        if !end {
            for o in self.floor.drawing.field(c"openings").children() {
                if !o.is(c"wallId", w.id()) {
                    continue;
                }
                let off = o.num(c"offset");
                if off < s0 - 0.5 || off > s1 + 0.5 {
                    continue;
                }
                let casing = o.field(c"casing");
                let width = if casing.option(c"interior", true) && !casing.is(c"style", c"none") {
                    casing.number(c"width", 3.5)
                } else {
                    0.
                };
                let sill = o.num(c"sill");
                let base = if o.is(c"kind", c"window") {
                    sill - width
                } else {
                    0.
                };
                if sill + o.num(c"height") + width <= self.bottom + 1e-6 || base >= self.top - 1e-6
                {
                    continue;
                }
                let x = dot(sub(w.along(off), a), u);
                let h = o.num(c"width") * 0.5 + width;
                self.gap(x - h, x + h, len);
            }
            for o in self.floor.drawing.field(c"objects").children() {
                let elev = o.num(c"elevation");
                if !o.is(c"levelId", self.floor.level)
                    || elev >= self.top - 1e-6
                    || elev + o.num(c"height") <= self.bottom + 1e-6
                    || !blocks_trim(self.floor.library, o)
                {
                    continue;
                }
                let mut local = Bounds::default();
                for point in
                    footprint_points(o.xy(), o.num(c"rotation"), o.num(c"width"), o.num(c"depth"))
                {
                    let delta = sub(point, a);
                    grow(&mut local, v(dot(delta, u), dot(delta, n)));
                }
                if local.lo.y <= 3. && local.hi.y >= 0.5 {
                    self.gap(local.lo.x, local.hi.x, len);
                }
            }
        }
        if self.gaps.len() > 1 {
            crt_sort(&mut self.gaps, |a, b| compare_measure(a.lo, b.lo));
        }
        let mut from = 0.;
        for gap in self.gaps.iter().chain([&Range1 { lo: len, hi: len }]) {
            if gap.lo - from >= 0.75 {
                self.runs
                    .push(add(a, mul(u, from)), add(a, mul(u, gap.lo)), n);
            }
            from = fmax(from, gap.hi);
        }
    }
}

fn band(c: PlanRef<'_>, floor_z: f64, ceiling: f64) -> Range1 {
    let a: f64 = floor_z + fmax(0.0f64, c.num(c"bottom"));
    let b: f64 = if c.num(c"height") > 0.0f64 {
        fmin(ceiling, a + c.num(c"height"))
    } else {
        (ceiling - fmax(0.0f64, c.num(c"toCeiling")))
    };
    return Range1 { lo: a, hi: b };
}

/// Crown molding and ceiling lights must clear both ends of a sloped wall.
/// Framing separately uses the height at the start of each stretch.
fn lowest_top<'a>(
    faces: FaceView<'_>,
    index: i32,
    fallback: f64,
    tag: PlanRef<'_>,
    resolve: impl Fn(*mut Json) -> PlanRef<'a>,
) -> f64 {
    let top = tag.field(c"ceiling").num(c"height");
    if top > 12. {
        return top;
    }
    let mut height = f64::INFINITY;
    for edge in faces.boundary(index) {
        let wall = resolve(edge.wall);
        if wall.is_null() {
            continue;
        }
        let origin = wall.point(c"a");
        let first = wall_height_at(wall, dist(origin, edge.a));
        let last = wall_height_at(wall, dist(origin, edge.b));
        height = fmin(height, fmin(first, last));
    }
    if height.is_finite() {
        height
    } else {
        fallback
    }
}

pub(crate) fn low_ceiling(
    drawing: PlanRef<'_>,
    faces: FaceView<'_>,
    index: i32,
    fallback: f64,
) -> f64 {
    let walls = drawing.field(c"walls");
    let Some(room) = faces.room(index) else {
        return fallback;
    };
    let tag = drawing.field(c"roomTags").resolve_child(room.tag);
    lowest_top(faces, index, fallback, tag, |id| walls.resolve_child(id))
}

/// # Safety
/// The detection graph and referenced tags and walls must stay live.
#[no_mangle]
pub unsafe extern "C" fn room_low_ceiling(f: *mut Faces, index: i32, fallback: f64) -> f64 {
    let faces = unsafe { FaceView::from_raw(f) };
    let Some(room) = faces.room(index) else {
        return fallback;
    };
    lowest_top(
        faces,
        index,
        fallback,
        unsafe { PlanRef::from_raw(room.tag) },
        |id| unsafe { PlanRef::from_raw(id) },
    )
}

impl MoldingSource<'_> {
    fn section(self, item: PlanRef<'_>, placement: Placement<'_>) -> Option<Section> {
        let profile = self.profile(item.text(c"profile"));
        let points = profile.field(c"pts");
        let size = profile.num(c"size");
        let height = item.number(c"height", size);
        if !(3..=64).contains(&points.count())
            || !size.is_finite()
            || size <= 0.
            || !height.is_finite()
            || height <= 0.
            || height > 1200.
        {
            return None;
        }
        let (floor, ceiling, coverings) = match placement {
            Placement::Room { tag, ceiling } => {
                (floor_adjustment(tag), ceiling, tag.field(c"wallCoverings"))
            }
            Placement::Path(z) => (z, z, PlanRef::empty()),
        };
        let crown = item.is(c"type", c"crown");
        let offset = item.number(
            c"vOffset",
            if item.is(c"type", c"chair") {
                self.chair_height()
            } else {
                0.
            },
        );
        let z = if crown {
            ceiling - offset
        } else {
            floor + offset
        };
        let sy = height / size;
        let sx = if item.num(c"width") > 0. && profile.num(c"depth") > 0. {
            item.num(c"width") / profile.num(c"depth")
        } else if profile.is(c"kind", c"crown") {
            sy
        } else {
            1.
        };
        let mut outline = Vec::with_capacity(points.count() as usize);
        let mut lo = f64::INFINITY;
        let mut hi = f64::NEG_INFINITY;
        for point in points.children() {
            let q = point.xy();
            let point = v(q.x * sx, q.y * sy);
            lo = fmin(lo, point.y);
            hi = fmax(hi, point.y);
            outline.push(point);
        }
        let bottom = z + if crown { lo - hi } else { 0. };
        let top = z + if crown { 0. } else { hi - lo };
        if matches!(placement, Placement::Room { .. })
            && (bottom < floor - 0.01 || top > ceiling + 0.01)
        {
            return None;
        }
        let mut projection = 0.;
        for cover in coverings.children() {
            let y = band(cover, floor, ceiling);
            if y.hi > bottom + 0.01 && y.lo < top - 0.01 {
                projection = fmax(projection, cover.number(c"thickness", 0.375));
            }
        }
        for p in &mut outline {
            p.x += projection + item.num(c"hOffset");
            p.y += z - if crown { hi } else { lo };
            if !p.x.is_finite() || !p.y.is_finite() {
                return None;
            }
        }
        Some(Section {
            outline,
            bottom,
            top,
            z,
        })
    }

    fn depth(self, path: PlanRef<'_>) -> f64 {
        let mut depth = 0.5;
        for item in path.field(c"items").children() {
            if let Some(x) = self.section(item, Placement::Path(path.num(c"height"))) {
                for point in x.outline {
                    depth = fmax(depth, point.x);
                }
            }
        }
        clamp(depth, 0.5, 1200.)
    }
}

impl Section {
    fn covering(y: Range1, thickness: f64) -> Self {
        Self {
            outline: vec![
                v(0., y.lo),
                v(thickness, y.lo),
                v(thickness, y.hi),
                v(0., y.hi),
            ],
            bottom: y.lo,
            top: y.hi,
            z: 0.,
        }
    }
}

/// # Safety
/// The path, drawing and library stay readable on the editor thread.
#[no_mangle]
pub unsafe extern "C" fn molding_depth(path: *mut Json) -> f64 {
    if path.is_null() {
        return 0.5;
    }
    let (source, path) = unsafe {
        (
            MoldingSource::new(
                PlanRef::from_raw(scene_library().data),
                PlanRef::from_raw(plan()),
            ),
            PlanRef::from_raw(path),
        )
    };
    source.depth(path)
}

fn miter(a: V, b: V) -> V {
    let d: f64 = 1.0f64 + dot(a, b);
    return if d > 0.03f64 {
        mul(add(a, b), 1.0f64 / d)
    } else {
        b
    };
}

fn section_point(p: V, m: V, profile: V, z: f64) -> V3 {
    let q: V = add(p, mul(m, profile.x));
    return V3 {
        x: q.x,
        y: z + profile.y,
        z: q.y,
    };
}

// Remove one ear at a time, retaining the winding used by the model exporter.
// Build once per profile, then reuse the cap for every break along the wall.
fn cap_triangles(outline: &[V]) -> Vec<[V; 3]> {
    let mut ring = outline.to_vec();
    let mut triangles = Vec::new();
    while ring.len() >= 3 {
        let n = ring.len();
        let mut clipped = false;
        for i in 0..n {
            let a = ring[(i + n - 1) % n];
            let b = ring[i];
            let c = ring[(i + 1) % n];
            if cross(sub(b, a), sub(c, a)) < 1e-10 {
                continue;
            }
            if (2..n - 1).any(|j| {
                let q = ring[(i + j) % n];
                cross(sub(b, a), sub(q, a)) >= -1e-9
                    && cross(sub(c, b), sub(q, b)) >= -1e-9
                    && cross(sub(a, c), sub(q, c)) >= -1e-9
            }) {
                continue;
            }
            triangles.push([a, b, c]);
            ring.remove(i);
            clipped = true;
            break;
        }
        if !clipped {
            break;
        }
    }
    triangles
}

fn sweep_molding(out: &mut SceneOutput<'_>, x: &Section, r: &Runs, z: f64, rgb: u32) {
    if r.pieces.is_empty() {
        return;
    }
    let caps = cap_triangles(&x.outline);
    let n = r.pieces.len();
    for (i, &a) in r.pieces.iter().enumerate() {
        let prev = r.pieces[(i + n - 1) % n];
        let next = r.pieces[(i + 1) % n];
        let start = dist(a.a, prev.b) > 0.001;
        let end = dist(a.b, next.a) > 0.001;
        let ma = if start { a.n } else { miter(a.n, prev.n) };
        let mb = if end { a.n } else { miter(a.n, next.n) };
        let flip = cross(sub(a.b, a.a), a.n) < 0.;
        for (cut, p, normal, reverse) in [(start, a.a, ma, flip), (end, a.b, mb, !flip)] {
            if !cut {
                continue;
            }
            for tri in &caps {
                let [first, mid, last] = tri.map(|q| section_point(p, normal, q, z));
                if reverse {
                    out.triangle(first, last, mid, rgb);
                } else {
                    out.triangle(first, mid, last, rgb);
                }
            }
        }
        for (j, &b) in x.outline.iter().enumerate() {
            let c = x.outline[(j + 1) % x.outline.len()];
            let q = section_point(a.a, ma, b, z);
            let w = section_point(a.b, mb, b, z);
            let e = section_point(a.b, mb, c, z);
            let t = section_point(a.a, ma, c, z);
            if flip {
                out.quad(q, t, e, w, rgb);
            } else {
                out.quad(q, w, e, t, rgb);
            }
        }
    }
}

#[derive(Clone, Copy)]
enum Course<'f, 'a> {
    Room {
        floor: &'f TrimFloor<'a>,
        index: i32,
        placement: Placement<'a>,
    },
    Path(PlanRef<'a>),
}

impl<'f, 'a> Course<'f, 'a> {
    fn room(floor: &'f TrimFloor<'a>, index: i32, height: f64) -> Self {
        Self::Room {
            floor,
            index,
            placement: floor.placement(index, height),
        }
    }
    fn placement(self) -> Placement<'a> {
        match self {
            Self::Room { placement, .. } => placement,
            Self::Path(line) => Placement::Path(line.num(c"height")),
        }
    }
    fn runs(self, section: &Section) -> Runs {
        match self {
            Self::Room { floor, index, .. } => floor.room_runs(index, section.bottom, section.top),
            Self::Path(line) => Runs::custom(line),
        }
    }
    fn owner(self) -> PlanRef<'a> {
        match self {
            Self::Room {
                placement: Placement::Room { tag, .. },
                ..
            } => tag,
            Self::Path(path) => path,
            _ => PlanRef::empty(),
        }
    }
    fn material(self, source: MoldingSource<'a>) -> &'a CStr {
        if let Self::Path(line) = self {
            let name = line.text(c"material");
            if !name.is_empty() {
                return name;
            }
        }
        let name = source
            .drawing
            .settings()
            .field(c"moldings")
            .text(c"material");
        if name.is_empty() {
            c"trim-white"
        } else {
            name
        }
    }
    fn run(
        self,
        source: MoldingSource<'a>,
        item: PlanRef<'_>,
        index: i32,
        z: f64,
        out: Option<&mut SceneOutput<'_>>,
    ) -> f64 {
        let Some(section) = source.section(item, self.placement()) else {
            return 0.;
        };
        let runs = self.runs(&section);
        if let Some(out) = out.filter(|_| !runs.pieces.is_empty()) {
            let key;
            let slot = match self {
                Self::Path(_) if index > 0 => {
                    key = std::ffi::CString::new(format!("molding-{index}")).expect("integer slot");
                    &key
                }
                Self::Path(_) => c"molding",
                Self::Room { .. } => MoldingKind::named(item.text(c"type")).slot(),
            };
            let rgb = out.molding_surface(index, slot, self.material(source), 16184297);
            sweep_molding(out, &section, &runs, z, rgb);
        }
        runs.length
    }
}

/// # Safety
/// All scene inputs and the optional line are readable for this pass. A
/// rendered owner must outlive the scene book. The triangle callback may
/// inspect the scene but must not mutate its drawing, arrays or sink.
#[no_mangle]
pub unsafe extern "C" fn molding_run(
    s: *mut Scene,
    item: *mut Json,
    index: i32,
    pl: *mut Json,
) -> f64 {
    if s.is_null() || item.is_null() {
        return 0.;
    }
    let (source, level, item, path, room, render) = unsafe {
        (
            MoldingSource::new(
                PlanRef::from_raw((*s).lib.data),
                PlanRef::from_raw((*s).plan),
            ),
            PlanRef::from_raw((*s).level),
            PlanRef::from_raw(item),
            PlanRef::from_raw(pl),
            (*s).room,
            !(*s).triangle.is_null(),
        )
    };
    let floor;
    let course = if path.is_null() {
        floor = unsafe { TrimFloor::from_scene(&*s, false) };
        Course::room(&floor, room, level.num(c"height"))
    } else {
        Course::Path(path)
    };
    // Material records may retain only an owner from the drawing.
    let owner = if path.is_null() {
        course.owner()
    } else {
        source.drawing.field(c"moldingPolylines").resolve_child(pl)
    };
    let mut output = render.then(|| unsafe { SceneOutput::bind(s, owner.as_ptr().cast_mut()) });
    course.run(
        source,
        item,
        index,
        level.num(c"elevation"),
        output.as_mut(),
    )
}

fn draw_room_courses(
    out: &mut SceneOutput<'_>,
    floor: &TrimFloor<'_>,
    index: i32,
    level: PlanRef<'_>,
) {
    let source = MoldingSource::new(floor.library, floor.drawing);
    let z = level.num(c"elevation");
    let course = Course::room(floor, index, level.num(c"height"));
    let Placement::Room { tag, ceiling } = course.placement() else {
        return;
    };
    let fz = floor_adjustment(tag);
    for (j, cover) in tag.field(c"wallCoverings").children().enumerate() {
        let y = band(cover, fz, ceiling);
        if y.hi - y.lo <= 0.05 {
            continue;
        }
        let x = Section::covering(y, clamp(cover.number(c"thickness", 0.375), 0.01, 36.));
        let runs = course.runs(&x);
        let key;
        let slot = if j == 0 {
            c"wall-covering"
        } else {
            key = std::ffi::CString::new(format!("wall-covering-{j}")).expect("integer slot");
            &key
        };
        let rgb = out.surface(slot, cover.text(c"material"), 14932937);
        sweep_molding(out, &x, &runs, z, rgb);
    }
    let list = room_trim(floor.library, floor.drawing, tag);
    for (i, item) in list.view().children().enumerate() {
        course.run(source, item, i as i32, z, Some(out));
    }
}

/// # Safety
/// The scene builder owns its writable scene and book. Drawing data, level,
/// faces and callback context stay live and stable until the pass returns.
#[no_mangle]
pub unsafe extern "C" fn molding_model(s: *mut Scene) {
    if s.is_null() || unsafe { (*s).faces.is_null() } {
        return;
    }
    let (source, level, render) = unsafe {
        (
            MoldingSource::new(
                PlanRef::from_raw((*s).lib.data),
                PlanRef::from_raw((*s).plan),
            ),
            PlanRef::from_raw((*s).level),
            !(*s).triangle.is_null(),
        )
    };
    if source.library.field(c"trim").is_null() {
        return;
    }
    if render && layer_visible(source.drawing, c"moldings", true) {
        let floor = unsafe { TrimFloor::from_scene(&*s, true) };
        let tags = source.drawing.field(c"roomTags");
        for (i, room) in floor.faces.rooms().iter().enumerate() {
            let owner = tags.resolve_child(room.tag);
            // Only a checked owner from the scene plan can enter the book.
            // There is no outstanding mutable scene reference during drawing.
            let mut out = unsafe {
                (*s).room = i as i32;
                SceneOutput::bind(s, owner.as_ptr().cast_mut())
            };
            draw_room_courses(&mut out, &floor, i as i32, level);
        }
    }
    unsafe { (*s).room = -1 };
    if !render {
        return;
    }
    let group = c"moldingPolylines";
    for path in source.drawing.field(group).children() {
        if !path.is(c"levelId", level.id())
            || !item_visible(source.drawing, group, path, c"moldings", true)
        {
            continue;
        }
        let mut out = unsafe { SceneOutput::bind(s, path.as_ptr().cast_mut()) };
        for (j, item) in path.field(c"items").children().enumerate() {
            Course::Path(path).run(
                source,
                item,
                j as i32,
                level.num(c"elevation"),
                Some(&mut out),
            );
        }
    }
}

pub(crate) struct TrimOrder<'a> {
    kind: MoldingKind,
    profile: PlanRef<'a>,
    height: f64,
    length: f64,
    rooms: usize,
    key: CString,
    pub(crate) code: CString,
    pub(crate) label: CString,
}

impl<'a> TrimOrder<'a> {
    fn new(kind: MoldingKind, profile: PlanRef<'a>, height: f64, key: CString) -> Self {
        let size = CString::new(significant_text(height, 3)).expect("decimal height");
        let label = bounded_label(
            &[
                kind.label(),
                c"   ",
                profile.text(c"label"),
                c"   ",
                &size,
                c" in",
            ],
            255,
        );
        let code = if (height - profile.num(c"size")).abs() > 1e-6 {
            let n = CString::new(significant_text(height, 8)).expect("decimal height");
            bounded_label(&[c"trim-", profile.id(), c"-", &n], 255)
        } else {
            bounded_label(&[c"trim-", profile.id()], 255)
        };
        Self {
            kind,
            profile,
            height,
            length: 0.,
            rooms: 0,
            key,
            code,
            label,
        }
    }

    pub(crate) fn unit_cost(&self) -> f64 {
        self.profile.num(c"unitCost")
    }

    fn order_feet(inches: f64) -> f64 {
        ((inches / 12.) * 1.1 - 1e-6).ceil()
    }
    fn order(&self) -> f64 {
        Self::order_feet(self.length)
    }
    fn sticks(&self) -> f64 {
        (self.order() / 16.).ceil()
    }
    fn cost(&self) -> f64 {
        self.order() * self.unit_cost()
    }

    /// Selected rooms share rounding with the rest of the building.
    pub(crate) fn quantity(&self, all: &[TrimOrder<'_>]) -> f64 {
        if let Some(total) = all
            .iter()
            .find(|t| t.code == self.code && t.label == self.label)
        {
            return total.order() - Self::order_feet(fmax(0., total.length - self.length));
        }
        self.order()
    }

    pub(crate) fn hint(&self) -> CString {
        let hint = CString::new(format!(
            "{:.1} ft in {} rooms or paths. Order {:.0} ft ({:.0} x 16 ft) with 10% waste. ${:.2}",
            self.length / 12.,
            self.rooms,
            self.order(),
            self.sticks(),
            self.cost()
        ))
        .expect("order description");
        bounded_label(&[&hint], 199)
    }

    fn write(&self, mut row: PlanEdit) {
        row.set_text(c"label", &self.label);
        row.set_text(c"id", &self.key);
        row.set_text(c"profile", self.profile.id());
        row.set_text(c"code", &self.code);
        row.set_text(c"type", self.kind.key());
        row.set_number(c"height", self.height);
        row.set_number(c"unitCost", self.unit_cost());
        row.set_number(c"length", self.length);
        row.set_number(c"rooms", self.rooms as f64);
        row.set_number(c"order", self.order());
        row.set_number(c"sticks", self.sticks());
        row.set_number(c"cost", self.cost());
        row.set_text(c"hint", &self.hint());
    }

    fn cells(&self, plan: PlanRef) -> json::Owned {
        let label = self.profile.text(c"label");
        let name = if (self.height - self.profile.num(c"size")).abs() > 1e-6 {
            let size =
                CString::new(plan_length_text(plan, self.height).as_bytes()).unwrap_or_default();
            bounded_label(&[label, c" at ", &size], 255)
        } else {
            bounded_label(&[label], 255)
        };
        let mut cells = json::Owned::empty_array();
        let mut row = cells.edit();
        row.append_owned(json::Owned::text(self.kind.label()));
        row.append_owned(json::Owned::text(&name));
        for cell in [
            self.rooms.to_string(),
            plan_length_text(plan, self.length.round()).into_owned(),
            format!("{:.0} lf", self.order()),
            format!("{:.0}", self.sticks()),
            format!("${:.2}", self.cost()),
        ] {
            let text = CString::new(cell).unwrap_or_default();
            row.append_owned(json::Owned::text(&bounded_label(&[&text], 255)));
        }
        cells
    }
}

#[derive(Default)]
struct Orders<'a> {
    by_key: std::collections::HashMap<CString, usize>,
    rows: Vec<TrimOrder<'a>>,
}

impl<'a> Orders<'a> {
    fn tally(&mut self, source: MoldingSource<'a>, course: Course<'_, '_>, items: PlanRef) {
        // Additional copies in the same room increase length only.
        let mut counted = std::collections::HashSet::new();
        for (j, item) in items.children().enumerate() {
            let profile = source.profile(item.text(c"profile"));
            if profile.is_null() {
                continue;
            }
            let len = course.run(source, item, j as i32, 0., None);
            if len <= 0. {
                continue;
            }
            let kind = MoldingKind::named(item.text(c"type"));
            let h = (item.number(c"height", profile.num(c"size")) * 8.).round() / 8.;
            let height = CString::new(format!("{h:.3}")).expect("decimal height");
            let key = bounded_label(&[kind.key(), c"|", profile.id(), c"|", &height], 159);
            let i = if let Some(&i) = self.by_key.get(&key) {
                i
            } else {
                let i = self.rows.len();
                self.by_key.insert(key.clone(), i);
                self.rows.push(TrimOrder::new(kind, profile, h, key));
                i
            };
            self.rows[i].length += len;
            if counted.insert(i) {
                self.rows[i].rooms += 1;
            }
        }
    }
}

pub(crate) fn trim_orders<'a>(
    library: PlanRef<'a>,
    drawing: PlanRef<'a>,
    level: Option<&CStr>,
    scope: PlanRef<'_>,
) -> Vec<TrimOrder<'a>> {
    let mut orders = Orders::default();
    let source = MoldingSource::new(library, drawing);
    let lines = drawing.field(c"moldingPolylines");
    let tags = drawing.field(c"roomTags");
    let refs = scope.field(c"refs");
    for story in drawing.field(c"levels").children() {
        if level.is_some_and(|id| story.id() != id) {
            continue;
        }
        let faces = DetectedFaces::new(drawing, story.id());
        let graph = FaceView::detected(&faces);
        let floor = TrimFloor::new(library, drawing, story.id(), graph, true);
        for (j, room) in graph.rooms().iter().enumerate() {
            let index = j as i32;
            let tag = tags.resolve_child(room.tag);
            let id = tag.id();
            if !scope.is_null()
                && (id.is_empty() || !scope.is(c"roomId", id) && refs.find_id(id).is_null())
                && !selected_perimeter(drawing, scope, graph, index)
            {
                continue;
            }
            let list = source.room(tag);
            orders.tally(
                source,
                Course::room(&floor, index, story.num(c"height")),
                list.view(),
            );
        }
        for path in lines.children() {
            if path.is(c"levelId", story.id())
                && (scope.is_null() || !refs.find_id(path.id()).is_null())
            {
                orders.tally(source, Course::Path(path), path.field(c"items"));
            }
        }
    }
    orders.rows.sort_by(|a, b| {
        (a.kind as i32)
            .cmp(&(b.kind as i32))
            .then_with(|| a.profile.id().cmp(b.profile.id()))
            .then_with(|| compare_measure(a.height, b.height))
    });
    orders.rows
}

fn trim_table(library: PlanRef, drawing: PlanRef) -> json::Owned {
    let headers = [
        c"Molding",
        c"Profile",
        c"Rooms",
        c"Length",
        c"Order (+10%)",
        c"16 ft pieces",
        c"Cost",
    ];
    let mut table = report_data(c"Molding Report", headers, 2);
    let mut rows = table.edit().into_field(c"rows");
    for order in trim_orders(library, drawing, None, PlanRef::empty()) {
        rows.append_owned(order.cells(drawing));
    }
    table
}

/// # Safety
/// The plan and current library stay readable. The caller owns the result.
#[no_mangle]
pub unsafe extern "C" fn molding_report(p: *mut Json) -> *mut Json {
    unsafe { molding_totals(p, null_mut(), null_mut()) }
}

/// # Safety
/// The plan and current library stay readable. The caller owns the result.
#[no_mangle]
pub unsafe extern "C" fn molding_table(p: *mut Json) -> *mut Json {
    let (library, drawing) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
        )
    };
    trim_table(library, drawing).into_raw()
}

/// # Safety
/// The plan, optional scope and library stay readable and the optional
/// level ID is terminated. The caller owns the independent result.
#[no_mangle]
pub unsafe extern "C" fn molding_totals(
    p: *mut Json,
    level: *mut i8,
    scope: *mut Json,
) -> *mut Json {
    let (library, drawing, level, scope) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
            (!level.is_null()).then(|| CStr::from_ptr(level)),
            PlanRef::from_raw(scope),
        )
    };
    let mut rows = json::Owned::empty_array();
    for order in trim_orders(library, drawing, level, scope) {
        order.write(rows.edit().append_object());
    }
    rows.into_raw()
}

const PATHS: &CStr = c"moldingPolylines";

fn add_path(
    mut drawing: PlanEdit,
    level: &CStr,
    points: json::Owned,
    closed: bool,
    height: f64,
    item: Option<json::Owned>,
    flip: bool,
) -> Option<i32> {
    let index = drawing.view().field(PATHS).count();
    let mut path = drawing.append_entity(PATHS, Some(level));
    if path.view().is_null() {
        return None;
    }
    path.set_number(c"height", height);
    path.replace(c"pts", points);
    path.set_flag(c"closed", closed);
    let mut list = path.require_array(c"items");
    if let Some(item) = item {
        list.append_owned(item);
    }
    if flip {
        path.set_flag(c"flip", true);
    }
    Some(index)
}

/// Room conversion may create many separate paths. Resolve all fragments
/// before changing the drawing or removing the course from the room.
struct RoomPaths {
    paths: json::Owned,
    remaining: Option<json::Owned>,
    level: CString,
}

impl RoomPaths {
    fn prepare(
        source: MoldingSource,
        level: PlanRef,
        graph: FaceView,
        index: i32,
        height: f64,
        choice: i32,
    ) -> Option<Self> {
        let drawing = source.drawing;
        let room = graph.room(index)?;
        let tag = drawing.field(c"roomTags").resolve_child(room.tag);
        let paths = drawing.field(PATHS);
        if level.is_null()
            || !height.is_finite()
            || (!paths.is_null() && paths.kind() != ARRAY)
            || (!room.tag.is_null() && tag.is_null())
        {
            return None;
        }
        let mut list = source.room(tag);
        let floor = TrimFloor::new(source.library, drawing, level.id(), graph, false);
        if graph.boundary_edges(index).iter().any(|&half| {
            graph.directed(half).is_none() || floor.edges[half as usize / 2].wall.is_null()
        }) {
            return None;
        }
        let z = floor_adjustment(tag) + height;
        let (bottom, top, item) = if choice < 0 {
            (z, z + 1., None)
        } else {
            let tags = drawing.field(c"roomTags");
            if !tags.is_null() && tags.kind() != ARRAY {
                return None;
            }
            let section = source.section(
                list.view().at(choice),
                floor.placement(index, level.num(c"height")),
            )?;
            let mut item = list.edit().take_slot(choice)?;
            item.edit().set_number(c"vOffset", 0.);
            (section.bottom, section.top, Some(item))
        };
        let parts = floor.room_runs(index, bottom, top).paths();
        if parts.is_empty()
            || (paths.count() as usize).checked_add(parts.len())? > i32::MAX as usize / 2
        {
            return None;
        }
        let mut draft = json::Owned::empty_object();
        for (points, closed) in parts {
            let q = owned_ring(points);
            let flip = closed && ring_signed_area(q.view()) < 0.;
            let copy = match item.as_ref() {
                Some(v) => Some(v.view().duplicate()?),
                None => None,
            };
            add_path(draft.edit(), level.id(), q, closed, z, copy, flip)?;
        }
        let mut paths = json::Owned::empty_array();
        if !draft.edit().field(PATHS).swap_contents(&mut paths) {
            return None;
        }
        Some(Self {
            paths,
            remaining: item.map(|_| list),
            level: level.id().to_owned(),
        })
    }

    /// # Safety
    /// The detection data and drawing are exclusively writable and are
    /// the same ones supplied to prepare. No graph borrow may overlap.
    unsafe fn apply(
        self,
        mut drawing: PlanEdit,
        faces: *mut Faces,
        index: i32,
    ) -> Option<std::ops::Range<i32>> {
        let target = if self.remaining.is_some() {
            Some(unsafe { bind_room(faces, index, &self.level, &mut drawing) }?)
        } else {
            None
        };
        let mut paths = drawing.require_array(PATHS);
        let first = paths.view().count();
        paths.append_rows(self.paths);
        let end = paths.view().count();
        if first == end {
            return None;
        }
        if let (Some(row), Some(list)) = (target, self.remaining) {
            let mut tag = drawing.field(c"roomTags").into_at(row);
            tag.replace(c"moldingList", list);
            tag.unset(c"moldings");
        }
        Some(first..end)
    }
}

/// # Safety
/// The caller owns exclusive drawing and graph access. The optional
/// level must refer to this drawing. Returned paths belong to the drawing.
#[no_mangle]
pub unsafe extern "C" fn molding_room_path(
    p: *mut Json,
    l: *mut Json,
    faces: *mut Faces,
    index: i32,
    height: f64,
    choice: i32,
) -> *mut Json {
    let (library, drawing, faces_view) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
            FaceView::from_raw(faces),
        )
    };
    let level = drawing.field(c"levels").resolve_child(l);
    let Some(batch) = RoomPaths::prepare(
        MoldingSource::new(library, drawing),
        level,
        faces_view,
        index,
        height,
        choice,
    ) else {
        return null_mut();
    };
    // SAFETY: all views of the graph and drawing ended above. No messages
    // or callbacks occur between preparing and installing these paths.
    let mut drawing = unsafe { PlanEdit::from_raw(p) };
    let Some(added) = (unsafe { batch.apply(drawing.reborrow(), faces, index) }) else {
        return null_mut();
    };
    drawing.field(PATHS).at(added.start).as_mut_ptr()
}

fn profile_kind(pr: PlanRef) -> i32 {
    MoldingKind::named(pr.text(c"kind")) as i32
}

fn replace_profiles(
    source: MoldingSource,
    owner: PlanRef,
    index: i32,
    profile: PlanRef,
    all: bool,
) -> Option<(&'static CStr, json::Owned, i32)> {
    if owner.is_null() || profile.is_null() {
        return None;
    }
    let (field, mut list) = if owner.has(c"pts") {
        (c"items", owner.field(c"items").duplicate()?)
    } else {
        (c"moldingList", source.room(owner))
    };
    let mut count = 0;
    for i in 0..list.view().count() {
        let mut rows = list.edit();
        let mut item = rows.at(i);
        if if all {
            kind_index(item.view()) != profile_kind(profile)
        } else {
            i != index
        } {
            continue;
        }
        if item.view().is(c"profile", profile.id())
            && (item.view().num(c"height") - profile.num(c"size")).abs() < 1e-9
        {
            continue;
        }
        item.set_text(c"profile", profile.id());
        item.set_number(c"height", profile.num(c"size"));
        item.unset(c"width");
        count += 1;
    }
    (count > 0).then_some((field, list, count))
}

/// # Safety
/// The owner is writable and the other inputs readable. Prepare all
/// replacements before writing. The profile may belong to the owner.
#[no_mangle]
pub unsafe extern "C" fn replace_moldings(
    p: *mut Json,
    o: *mut Json,
    index: i32,
    pr: *mut Json,
    all: bool,
) -> i32 {
    let (library, drawing, owner, profile) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
            PlanRef::from_raw(o),
            PlanRef::from_raw(pr),
        )
    };
    let Some((key, list, n)) = replace_profiles(
        MoldingSource::new(library, drawing),
        owner,
        index,
        profile,
        all,
    ) else {
        return 0;
    };
    let mut edit = unsafe { PlanEdit::from_raw(o) };
    edit.replace(key, list);
    edit.unset(c"moldings");
    n
}

unsafe fn profile_rows(none: bool) -> *mut Json {
    let out: *mut Json = node(ARRAY);
    let profiles: *mut Json = get(trim_data(scene_library()), c"profiles".as_ptr().cast_mut());
    if none {
        setstr(
            list_row(out, c"None".as_ptr().cast_mut(), null_mut::<i8>()),
            c"id".as_ptr().cast_mut(),
            c"none".as_ptr().cast_mut(),
        );
    }
    {
        let mut i: i32 = 0;
        while i < count(profiles) {
            {
                let pr: *mut Json = at(profiles, i);
                let row: *mut Json = list_row(
                    out,
                    text(pr, c"label".as_ptr().cast_mut()),
                    text(pr, c"folder".as_ptr().cast_mut()),
                );
                setstr(row, c"id".as_ptr().cast_mut(), id(pr));
            }
            i += 1;
        }
    }
    return out;
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct ProfilePicker {
    pub layout: DialogLayout,
    pub profiles: *mut Json,
    pub choice: *mut Json,
    pub grid: *mut c_void,
    pub filling: bool,
}
thread_local! {static LAST_PROFILE:std::cell::Cell<[i8;128]>=const {std::cell::Cell::new([0;128])};}
unsafe fn trim_section(item: *mut Json, covering: bool) -> Section {
    let item = PlanRef::from_raw(item);
    if !covering {
        return MoldingSource::new(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
        )
        .section(item, Placement::Path(0.))
        .unwrap_or_default();
    }
    let y = band(
        item,
        0.,
        fmax(12., PlanRef::from_raw(floor_data()).number(c"height", 96.)),
    );
    if y.hi <= y.lo || !(y.hi + y.lo).is_finite() {
        return Section::default();
    }
    Section::covering(y, clamp(item.number(c"thickness", 0.375), 0.01, 120.))
}

unsafe fn profile_shape(
    dc: *mut c_void,
    mut r: tagRECT,
    list: *mut Json,
    index: i32,
    item: *mut Json,
    covering: bool,
) {
    theme_fill(dc, &raw mut r, ui_colors().field);
    if item.is_null() {
        return;
    }
    let selected0: Section = trim_section(item, covering);
    if selected0.outline.len() < 3 {
        return;
    }
    let state: i32 = SaveDC(dc);
    IntersectClipRect(dc, r.left, r.top, r.right, r.bottom);
    let mut b: Bounds = Bounds::default();
    let n: i32 = count(list);
    let crown: bool = is(
        item,
        c"type".as_ptr().cast_mut(),
        c"crown".as_ptr().cast_mut(),
    );
    {
        let mut pass: i32 = 0;
        while pass < 2 {
            {
                let mut origin: V = v(0.0f64, 0.0f64);
                let mut scale: f64 = 1.0f64;
                if pass != 0 {
                    let margin: f64 = fmax(
                        4.0f64,
                        fmin((r.right - r.left) as f64, (r.bottom - r.top) as f64) * 0.09f64,
                    );
                    let sw: f64 = (((r.right - r.left) as f64) - 2.0f64 * margin)
                        / fmax(0.01f64, b.hi.x - b.lo.x);
                    let sh: f64 = (((r.bottom - r.top) as f64) - 2.0f64 * margin)
                        / fmax(0.01f64, b.hi.y - b.lo.y);
                    scale = fmax(0.01f64, fmin(sw, sh));
                    origin = v(
                        (((r.left + r.right) as f64) - scale * (b.lo.x + b.hi.x)) * 0.5f64,
                        (((r.top + r.bottom) as f64) + scale * (b.lo.y + b.hi.y)) * 0.5f64,
                    );
                    SelectObject(dc, GetStockObject(19));
                    SelectObject(dc, GetStockObject(18));
                    SetDCPenColor(dc, ui_colors().border);
                    let x: i32 = round(clamp(origin.x, -1000000.0f64, 1000000.0f64)) as i32;
                    MoveToEx(dc, x, r.top, null_mut::<tagPOINT>());
                    LineTo(dc, x, r.bottom);
                }
                {
                    let mut i: i32 = 0;
                    'cycle2: while i <= n {
                        {
                            let active: bool = i == n;
                            let m: *mut Json = if (active as i32) != 0 {
                                item
                            } else {
                                at(list, i)
                            };
                            if !active
                                && (i == index
                                    || (!covering
                                        && (is(
                                            m,
                                            c"type".as_ptr().cast_mut(),
                                            c"crown".as_ptr().cast_mut(),
                                        ) as i32)
                                            != (crown as i32)))
                            {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            let mut s: Section = if (active as i32) != 0 {
                                selected0.clone()
                            } else {
                                trim_section(m, covering)
                            };
                            if s.outline.len() < 3 {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            if !covering
                                && !active
                                && (s.bottom > selected0.top + 6.0f64
                                    || s.top < selected0.bottom - 6.0f64)
                            {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            if pass == 0 {
                                {
                                    let mut j: i32 = 0;
                                    while j < s.outline.len() as i32 {
                                        include(&raw mut b, s.outline[j as usize]);
                                        j += 1;
                                    }
                                }
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            let mut q: [tagPOINT; 64] = [tagPOINT::default(); 64];
                            {
                                let mut j: i32 = 0;
                                while j < s.outline.len() as i32 {
                                    {
                                        q[j as usize].x =
                                            round(origin.x + scale * s.outline[j as usize].x)
                                                as i32;
                                        q[j as usize].y =
                                            round(origin.y - scale * s.outline[j as usize].y)
                                                as i32;
                                    }
                                    j += 1;
                                }
                            }
                            SetDCPenColor(
                                dc,
                                if (active as i32) != 0 {
                                    ui_colors().accent
                                } else {
                                    ui_colors().muted
                                },
                            );
                            SetDCBrushColor(
                                dc,
                                if (active as i32) != 0 {
                                    ui_colors().pressed
                                } else {
                                    ui_colors().raised
                                },
                            );
                            Polygon(dc, &raw mut q as *mut tagPOINT, s.outline.len() as i32);
                        }
                        i += 1;
                    }
                }
            }
            pass += 1;
        }
    }
    RestoreDC(dc, state);
}

unsafe fn trim_length(out: *mut u16, x: f64) {
    let mut value: [i8; 64] = [0; 64];
    plan_length(&raw mut value as *mut i8, x, plan());
    wide(out, 96, &raw mut value as *mut i8);
}

unsafe fn select_profile(h: *mut c_void, d: *mut ProfilePicker) {
    let row: i32 = (SendMessageW(
        (*d).grid,
        (4096 + 12) as u32,
        -1i32 as u64,
        (((((((2u64 & 65535u64) as u16) as u32) | ((((0u64 & 65535u64) as u16) as u32) << 16))
            as i32) as u32) as i64),
    ) as i32);
    let mut item: tagLVITEMW = tagLVITEMW {
        mask: 4u32,
        iItem: row,
        ..Default::default()
    };
    (*d).choice = (if row >= 0
        && (SendMessageW((*d).grid, (4096 + 75) as u32, 0u64, &raw mut item as i64) as i32) != 0
    {
        at((*d).profiles, item.lParam as i32)
    } else {
        null_mut::<Json>()
    });
    EnableWindow(
        GetDlgItem(h, 1),
        (((*d).choice != (null_mut::<c_void>() as *mut Json)) as i32),
    );
    let mut message: [u16; 520] = [
        83u16, 101, 108, 101, 99, 116, 32, 97, 32, 112, 114, 111, 102, 105, 108, 101, 46, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];
    if !(*d).choice.is_null() {
        let mut height: [u16; 96] = [0; 96];
        let mut width: [u16; 96] = [0; 96];
        let mut name: [u16; 256] = [0; 256];
        trim_length(
            &raw mut height as *mut u16,
            num((*d).choice, c"size".as_ptr().cast_mut()),
        );
        trim_length(
            &raw mut width as *mut u16,
            num((*d).choice, c"depth".as_ptr().cast_mut()),
        );
        write_wide(&mut name, PlanRef::from_raw((*d).choice).text(c"label"));
        swprintf(
            &raw mut message as *mut u16,
            (((size_of::<[u16; 520]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("%ls\r\n%ls high, %ls deep"),
            &raw mut name as *mut u16,
            &raw mut height as *mut u16,
            &raw mut width as *mut u16,
        );
    }
    SetDlgItemTextW(h, 12, &raw mut message as *mut u16);
}

unsafe fn profile_folder(h: *mut c_void, d: *mut ProfilePicker) {
    let folders: *mut c_void = GetDlgItem(h, 11);
    let list: *mut c_void = (*d).grid;
    let group: i32 = (SendMessageW(folders, 392u32, 0u64, 0i64) as u32) as i32;
    let first: *mut Json = (if group > 0 {
        at(
            (*d).profiles,
            ((SendMessageW(folders, 409u32, group as u64, 0i64) as u64) as i64) as i32,
        )
    } else {
        null_mut::<Json>()
    });
    (*d).filling = true;
    SendMessageW(list, 11u32, 0u64, 0i64);
    (SendMessageW(list, (4096 + 9) as u32, 0u64, 0i64) as i32);
    let mut current: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count((*d).profiles) {
            {
                let pr: *mut Json = at((*d).profiles, i);
                if !first.is_null()
                    && !is(
                        pr,
                        c"folder".as_ptr().cast_mut(),
                        text(first, c"folder".as_ptr().cast_mut()),
                    )
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut name: [u16; 256] = [0; 256];
                write_wide(&mut name, PlanRef::from_raw(pr).text(c"label"));
                let mut item: tagLVITEMW = tagLVITEMW {
                    mask: ((1 | 2) | 4) as u32,
                    iItem: SendMessageW(list, (4096 + 4) as u32, 0u64, 0i64) as i32,
                    pszText: &raw mut name as *mut u16,
                    iImage: i,
                    lParam: i as i64,
                    ..Default::default()
                };
                let pos: i32 =
                    SendMessageW(list, (4096 + 77) as u32, 0u64, &raw mut item as i64) as i32;
                if pr == (*d).choice && pos >= 0 {
                    current = pos;
                }
            }
            i += 1;
        }
    }
    {
        let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
        _macro_lvi.stateMask = (2 | 1) as u32;
        _macro_lvi.state = (2 | 1) as u32;
        SendMessageW(
            list,
            (4096 + 43) as u32,
            current as u64,
            &raw mut _macro_lvi as i64,
        );
    }
    (SendMessageW(
        list,
        (4096 + 19) as u32,
        current as u64,
        (((((((0u64 & 65535u64) as u16) as u32) | ((((0u64 & 65535u64) as u16) as u32) << 16))
            as i32) as u32) as i64),
    ) as i32);
    SendMessageW(list, 11u32, 1u64, 0i64);
    (*d).filling = false;
    select_profile(h, d);
    InvalidateRect(list, null_mut::<tagRECT>(), 1);
}

unsafe fn profile_tiles(h: *mut c_void, d: *mut ProfilePicker) {
    let folders: *mut c_void = GetDlgItem(h, 11);
    let list: *mut c_void = (*d).grid;
    let dc: *mut c_void = GetDC(h);
    let back: *mut c_void = CreateCompatibleDC(dc);
    let size: i32 = MulDiv(72, GetDeviceCaps(dc, 90), 96);
    let bitmap: *mut c_void = CreateCompatibleBitmap(dc, size, size);
    let old: *mut c_void = SelectObject(back, bitmap);
    let images: *mut c_void = ImageList_Create(size, size, 24u32, count((*d).profiles), 1);
    ((SendMessageW(folders, 384u32, 0u64, wide_ptr!("All profiles") as i64) as u32) as i32);
    let mut current: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < count((*d).profiles) {
            {
                let pr: *mut Json = at((*d).profiles, i);
                let mut folder: [u16; 128] = [0; 128];
                write_wide(&mut folder, PlanRef::from_raw(pr).text(c"folder"));
                let mut pos: i32 = (SendMessageW(
                    folders,
                    418u32,
                    -1i32 as u64,
                    (&raw mut folder as *mut u16) as i64,
                ) as u32) as i32;
                if pos < 0 {
                    pos = (SendMessageW(folders, 384u32, 0u64, (&raw mut folder as *mut u16) as i64)
                        as u32) as i32;
                    ((SendMessageW(folders, 410u32, pos as u64, i as i64) as u32) as i32);
                }
                if pr == (*d).choice {
                    current = pos;
                }
                let profile = PlanRef::from_raw(pr);
                let mut m = MoldingKind::named(profile.text(c"kind")).item(
                    profile,
                    profile.num(c"size"),
                    0.,
                );
                profile_shape(
                    back,
                    tagRECT {
                        left: 0,
                        top: 0,
                        right: size,
                        bottom: size,
                    },
                    null_mut::<Json>(),
                    -1i32,
                    m.as_mut_ptr(),
                    false,
                );
                if !images.is_null() {
                    ImageList_Add(images, bitmap, null_mut::<c_void>());
                }
            }
            i += 1;
        }
    }
    SelectObject(back, old);
    DeleteObject(bitmap);
    DeleteDC(back);
    ReleaseDC(h, dc);
    (SendMessageW(list, (4096 + 54) as u32, 0u64, (65536 | 16384) as i64) as u32);
    (SendMessageW(list, (4096 + 3) as u32, 0u64, images as i64) as *mut c_void);
    (SendMessageW(
        list,
        (4096 + 53) as u32,
        0u64,
        (((((((((size * 17) / 10) as u64) & 65535u64) as u16) as u32)
            | (((((((size * 16) / 10) as u64) & 65535u64) as u16) as u32) << 16)) as i32)
            as i64),
    ) as u32);
    ((SendMessageW(folders, 390u32, current as u64, 0i64) as u32) as i32);
    profile_folder(h, d);
}

unsafe extern "C" fn profile_dialog(h: *mut c_void, msg: u32, wp: u64, lp: i64) -> i64 {
    let mut d: *mut ProfilePicker = (GetWindowLongPtrW(
        h,
        ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
    ) as *mut ProfilePicker);
    if msg == 272u32 {
        static anchors: [DialogAnchor; 5] = [
            DialogAnchor {
                id: 10,
                flags: GROW_X | GROW_Y,
            },
            DialogAnchor {
                id: 11,
                flags: GROW_Y,
            },
            DialogAnchor {
                id: 12,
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
        d = lp as *mut ProfilePicker;
        SetWindowLongPtrW(
            h,
            ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
            lp,
        );
        (*d).grid = GetDlgItem(h, 10);
        (*d).filling = true;
        (*d).layout = dialog_layout(h, &anchors);
        profile_tiles(h, d);
        SetFocus((*d).grid);
        return 0i64;
    }
    if d.is_null() {
        return 0i64;
    }
    if resize_dialog(h, (*d).layout, msg, wp, lp) {
        return 1i64;
    }
    if msg == 78u32 && wp == 10u64 && !(*d).filling {
        let header: *mut tagNMHDR = lp as *mut tagNMHDR;
        if (*header).code == (-101i32 as u32) {
            select_profile(h, d);
        }
        if (*header).code == (-3i32 as u32)
            && (*(header as *mut tagNMITEMACTIVATE)).iItem >= 0
            && !(*d).choice.is_null()
        {
            EndDialog(h, 1i64);
        }
    }
    if msg == 273u32 {
        if (((wp & 65535u64) as u16) as i32) == 11 && ((((wp >> 16) & 65535u64) as u16) as i32) == 1
        {
            profile_folder(h, d);
            return 1i64;
        }
        if (((wp & 65535u64) as u16) as i32) == 2
            || ((((wp & 65535u64) as u16) as i32) == 1 && !(*d).choice.is_null())
        {
            EndDialog(h, (((((wp & 65535u64) as u16) as i32) == 1) as i32) as i64);
            return 1i64;
        }
    }
    return 0i64;
}

unsafe fn pick_profile(owner: *mut c_void, key: *mut i8) -> *mut Json {
    let mut last_profile = LAST_PROFILE.get();
    let mut d: ProfilePicker = ProfilePicker {
        profiles: get(trim_data(scene_library()), c"profiles".as_ptr().cast_mut()),
        choice: profile_by_id(
            scene_library(),
            if !key.is_null() {
                key
            } else {
                last_profile.as_mut_ptr()
            },
        ),
        ..Default::default()
    };
    if native_dialog(
        app().instance.get(),
        (225u16 as u64) as *mut u16,
        owner,
        profile_dialog,
        &raw mut d as i64,
    ) != 1i64
        || d.choice.is_null()
    {
        return null_mut::<Json>();
    }
    LAST_PROFILE.set(fixed_text(PlanRef::from_raw(d.choice).text(c"id")));
    return d.choice;
}

unsafe fn choose_profile() -> *mut Json {
    return pick_profile(app().main.get(), null_mut::<i8>());
}

#[no_mangle]
pub unsafe extern "C" fn molding_default_page(page: *mut u16) {
    let p: *mut Json = plan();
    let draft = molding_defaults(
        PlanRef::from_raw(scene_library().data),
        PlanRef::from_raw(p),
    )
    .into_raw();
    let profiles: *mut Json = profile_rows(true);
    let materials: *mut Json = finish_choices(null_mut::<i8>(), null_mut::<i8>());
    let base: *mut Json = get(settings(p), c"cornerBoards".as_ptr().cast_mut());
    let quoins: *mut Json = get(settings(p), c"quoins".as_ptr().cast_mut());
    put(
        draft,
        c"boards".as_ptr().cast_mut(),
        copy(get(
            trim_data(scene_library()),
            c"board".as_ptr().cast_mut(),
        )),
    );
    put(
        draft,
        c"quoins".as_ptr().cast_mut(),
        copy(get(
            trim_data(scene_library()),
            c"quoin".as_ptr().cast_mut(),
        )),
    );
    merge_fields(get(draft, c"boards".as_ptr().cast_mut()), base);
    merge_fields(get(draft, c"quoins".as_ptr().cast_mut()), quoins);
    let mut f: [Setting; 20] = [
        Setting {
            page: wide_ptr!("Moldings"),
            path: c"baseProfile".as_ptr().cast_mut(),
            label: wide_ptr!("Base profile"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: profiles,
        },
        Setting {
            page: wide_ptr!("Moldings"),
            path: c"baseHeight".as_ptr().cast_mut(),
            label: wide_ptr!("Base height"),
            type_: POSITIVE,
            initial: 5.25f64,
            min: 0.01f64,
            max: 120.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Moldings"),
            path: c"baseWidth".as_ptr().cast_mut(),
            label: wide_ptr!("Base projection (0 = profile)"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 48.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Moldings"),
            path: c"crownProfile".as_ptr().cast_mut(),
            label: wide_ptr!("Crown profile"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: profiles,
        },
        Setting {
            page: wide_ptr!("Moldings"),
            path: c"crownHeight".as_ptr().cast_mut(),
            label: wide_ptr!("Crown height"),
            type_: POSITIVE,
            initial: 5.25f64,
            min: 0.01f64,
            max: 120.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Moldings"),
            path: c"crownIn".as_ptr().cast_mut(),
            label: wide_ptr!("Crown in"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"none=None|formal=Formal rooms|all=All finished rooms"
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Moldings"),
            path: c"chairRailProfile".as_ptr().cast_mut(),
            label: wide_ptr!("Chair rail profile"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: profiles,
        },
        Setting {
            page: wide_ptr!("Moldings"),
            path: c"chairRailHeight".as_ptr().cast_mut(),
            label: wide_ptr!("Chair rail above floor"),
            type_: DISTANCE,
            initial: 34.0f64,
            min: 0.0f64,
            max: 200.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Moldings"),
            path: c"chairRailIn".as_ptr().cast_mut(),
            label: wide_ptr!("Chair rails in"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"none=None|dining=Dining rooms|formal=Formal rooms"
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Finish"),
            path: c"material".as_ptr().cast_mut(),
            label: wide_ptr!("Default material"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: materials,
        },
        Setting {
            page: wide_ptr!("Corner boards"),
            path: c"boards.width".as_ptr().cast_mut(),
            label: wide_ptr!("Width"),
            type_: POSITIVE,
            initial: 3.5f64,
            min: 0.5f64,
            max: 48.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Corner boards"),
            path: c"boards.thickness".as_ptr().cast_mut(),
            label: wide_ptr!("Thickness"),
            type_: POSITIVE,
            initial: 0.75f64,
            min: 0.05f64,
            max: 12.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Corner boards"),
            path: c"boards.insideCorners".as_ptr().cast_mut(),
            label: wide_ptr!("Include inside corners"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Quoins"),
            path: c"quoins.width".as_ptr().cast_mut(),
            label: wide_ptr!("Width"),
            type_: POSITIVE,
            initial: 12.0f64,
            min: 1.0f64,
            max: 96.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Quoins"),
            path: c"quoins.thickness".as_ptr().cast_mut(),
            label: wide_ptr!("Thickness"),
            type_: POSITIVE,
            initial: 1.0f64,
            min: 0.05f64,
            max: 24.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Quoins"),
            path: c"quoins.blockHeight".as_ptr().cast_mut(),
            label: wide_ptr!("Block height"),
            type_: POSITIVE,
            initial: 8.0f64,
            min: 0.5f64,
            max: 120.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Quoins"),
            path: c"quoins.gap".as_ptr().cast_mut(),
            label: wide_ptr!("Spacing"),
            type_: DISTANCE,
            initial: 1.0f64,
            min: 0.0f64,
            max: 120.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Quoins"),
            path: c"quoins.style".as_ptr().cast_mut(),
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
            path: c"quoins.swap".as_ptr().cast_mut(),
            label: wide_ptr!("Swap sides"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Quoins"),
            path: c"quoins.insideCorners".as_ptr().cast_mut(),
            label: wide_ptr!("Include inside corners"),
            type_: CHECK_BOX,
            ..Default::default()
        },
    ];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Molding Defaults"),
        target: draft,
        fields: &raw mut f as *mut Setting,
        count: ((size_of::<[Setting; 20]>() / size_of::<Setting>()) as i32),
        owner: null_mut::<c_void>(),
        initial_page: page,
        ..Default::default()
    };
    if inspect_settings(&raw mut ui) {
        put(
            settings(p),
            c"cornerBoards".as_ptr().cast_mut(),
            copy(get(draft, c"boards".as_ptr().cast_mut())),
        );
        put(
            settings(p),
            c"quoins".as_ptr().cast_mut(),
            copy(get(draft, c"quoins".as_ptr().cast_mut())),
        );
        unset(draft, c"boards".as_ptr().cast_mut());
        unset(draft, c"quoins".as_ptr().cast_mut());
        put(settings(p), c"moldings".as_ptr().cast_mut(), copy(draft));
        let m: *mut i8 = text(draft, c"material".as_ptr().cast_mut());
        changed(
            strncmp(m, c"user:".as_ptr().cast_mut(), 5usize) != 0
                || (catalog_install(p, catalog_material(p, m)) as i32) != 0,
        );
    }
    drop(draft);
    drop(profiles);
    release_finish_choices(materials);
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct TrimEditor {
    pub layout: DialogLayout,
    pub h: *mut c_void,
    pub grid: *mut c_void,
    pub items: *mut Json,
    pub index: i32,
    pub covering: bool,
    pub path: bool,
    pub loading: bool,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct TrimItem {
    pub editor: *mut TrimEditor,
    pub item: *mut Json,
    pub type_: i32,
}
unsafe extern "C" fn preview_trim(
    dc: *mut c_void,
    r: tagRECT,
    item: *mut Json,
    context: *mut c_void,
) {
    let d: *mut TrimEditor = (*(context as *mut TrimItem)).editor;
    profile_shape(dc, r, (*d).items, (*d).index, item, (*d).covering);
}

unsafe extern "C" fn adjust_trim(h: *mut c_void, edits: *mut Json, context: *mut c_void) {
    let t: *mut TrimItem = context as *mut TrimItem;
    if (*(*t).editor).covering {
        enable_inspector_field(
            h,
            c"toCeiling".as_ptr().cast_mut(),
            number(
                edits,
                c"height".as_ptr().cast_mut(),
                num((*t).item, c"height".as_ptr().cast_mut()),
            ) == 0.0f64,
        );
        return;
    }
    if flag(edits, c"_library".as_ptr().cast_mut()) {
        unset(edits, c"_library".as_ptr().cast_mut());
        let pr: *mut Json = pick_profile(
            h,
            text(
                if !get(edits, c"profile".as_ptr().cast_mut()).is_null() {
                    edits
                } else {
                    (*t).item
                },
                c"profile".as_ptr().cast_mut(),
            ),
        );
        if !pr.is_null() {
            setstr(edits, c"profile".as_ptr().cast_mut(), id(pr));
            setnum(edits, c"width".as_ptr().cast_mut(), 0.0f64);
            setnum(
                edits,
                c"height".as_ptr().cast_mut(),
                num(pr, c"size".as_ptr().cast_mut()),
            );
            refresh_inspector_field(h, c"profile".as_ptr().cast_mut());
            refresh_inspector_field(h, c"height".as_ptr().cast_mut());
            refresh_inspector_field(h, c"width".as_ptr().cast_mut());
        }
    }
    let k: i32 = kind_index(PlanRef::from_raw(
        if !get(edits, c"type".as_ptr().cast_mut()).is_null() {
            edits
        } else {
            (*t).item
        },
    ));
    if k != (*t).type_ {
        setnum(
            edits,
            c"vOffset".as_ptr().cast_mut(),
            if k == 1 && !(*(*t).editor).path {
                number(
                    get(settings(plan()), c"moldings".as_ptr().cast_mut()),
                    c"chairRailHeight".as_ptr().cast_mut(),
                    34.0f64,
                )
            } else {
                0.0f64
            },
        );
        (*t).type_ = k;
        refresh_inspector_field(h, c"vOffset".as_ptr().cast_mut());
    }
}

unsafe fn trim_options(d: *mut TrimEditor, item: *mut Json) -> bool {
    let rows: *mut Json = if ((*d).covering as i32) != 0 {
        material_list()
    } else {
        profile_rows(false)
    };
    let mut profile: [Setting; 7] = [
        Setting {
            page: wide_ptr!("Molding"),
            path: c"profile".as_ptr().cast_mut(),
            label: wide_ptr!("Profile"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: rows,
        },
        Setting {
            page: wide_ptr!("Molding"),
            path: c"type".as_ptr().cast_mut(),
            label: wide_ptr!("Type"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"base=Base molding|chair=Chair rail|crown=Crown molding"
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Molding"),
            path: c"height".as_ptr().cast_mut(),
            label: wide_ptr!("Height"),
            type_: POSITIVE,
            initial: 3.5f64,
            min: 0.01f64,
            max: 600.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Molding"),
            path: c"width".as_ptr().cast_mut(),
            label: wide_ptr!("Projection (0 = profile)"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 96.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Molding"),
            path: c"vOffset".as_ptr().cast_mut(),
            label: wide_ptr!("Vertical offset"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -600i32 as f64,
            max: 600.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Molding"),
            path: c"hOffset".as_ptr().cast_mut(),
            label: wide_ptr!("Horizontal offset"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -120i32 as f64,
            max: 120.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Molding"),
            path: c"_library".as_ptr().cast_mut(),
            label: wide_ptr!("Profile library"),
            type_: ACTION_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"Browse...".as_ptr().cast_mut(),
            ..Default::default()
        },
    ];
    let mut wall: [Setting; 6] = [
        Setting {
            page: wide_ptr!("Wall covering"),
            path: c"name".as_ptr().cast_mut(),
            label: wide_ptr!("Name"),
            type_: LABEL,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Wall covering"),
            path: c"material".as_ptr().cast_mut(),
            label: wide_ptr!("Material"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: rows,
        },
        Setting {
            page: wide_ptr!("Wall covering"),
            path: c"bottom".as_ptr().cast_mut(),
            label: wide_ptr!("Bottom above floor"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 1200.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Wall covering"),
            path: c"height".as_ptr().cast_mut(),
            label: wide_ptr!("Height (0 = to ceiling)"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 1200.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Wall covering"),
            path: c"toCeiling".as_ptr().cast_mut(),
            label: wide_ptr!("Gap below ceiling"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 1200.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Wall covering"),
            path: c"thickness".as_ptr().cast_mut(),
            label: wide_ptr!("Thickness"),
            type_: POSITIVE,
            initial: 0.375f64,
            min: 0.01f64,
            max: 36.0f64,
            ..Default::default()
        },
    ];
    let mut t: TrimItem = TrimItem {
        editor: d,
        item: item,
        type_: kind_index(PlanRef::from_raw(item)),
    };
    let mut ui: Inspector = Inspector {
        title: if ((*d).covering as i32) != 0 {
            wide_ptr!("Wall Covering")
        } else {
            wide_ptr!("Molding")
        },
        target: item,
        fields: if ((*d).covering as i32) != 0 {
            (&raw mut wall as *mut Setting)
        } else {
            (&raw mut profile as *mut Setting)
        },
        count: (if ((*d).covering as i32) != 0 {
            ((size_of::<[Setting; 6]>() / size_of::<Setting>()) as i32)
        } else {
            ((size_of::<[Setting; 7]>() / size_of::<Setting>()) as i32)
        }),
        owner: (*d).h,
        diagram: Some(preview_trim),
        context: &raw mut t as *mut c_void,
        on_edit: Some(adjust_trim),
        ..Default::default()
    };
    let ok: bool = inspect_settings(&raw mut ui);
    drop(rows);
    if ok {
        if ((*d).covering as i32) != 0 && num(item, c"height".as_ptr().cast_mut()) == 0.0f64 {
            unset(item, c"height".as_ptr().cast_mut());
        }
        if !(*d).covering && num(item, c"width".as_ptr().cast_mut()) == 0.0f64 {
            unset(item, c"width".as_ptr().cast_mut());
        }
        if !(*d).covering && num(item, c"hOffset".as_ptr().cast_mut()) == 0.0f64 {
            unset(item, c"hOffset".as_ptr().cast_mut());
        }
    }
    return ok;
}

unsafe fn trim_columns(d: *mut TrimEditor) {
    let molding: [&[u16]; 5] = [
        wide_str!("Type"),
        wide_str!("Profile"),
        wide_str!("Height"),
        wide_str!("V. offset"),
        wide_str!("H. offset"),
    ];
    let wall: [&[u16]; 5] = [
        wide_str!("Covering"),
        wide_str!("Material"),
        wide_str!("Bottom"),
        wide_str!("Height"),
        wide_str!("Thickness"),
    ];
    let widths: [i32; 5] = [21, 31, 15, 16, 17];
    list_columns(
        (*d).grid,
        if (*d).covering { wall } else { molding },
        widths,
    );
}

unsafe fn trim_update(d: *mut TrimEditor) {
    if (*d).loading {
        return;
    }
    let n: i32 = count((*d).items);
    (*d).index = (SendMessageW(
        (*d).grid,
        (4096 + 12) as u32,
        -1i32 as u64,
        (((((((2u64 & 65535u64) as u16) as u32) | ((((0u64 & 65535u64) as u16) as u32) << 16))
            as i32) as u32) as i64),
    ) as i32);
    let item: *mut Json = at((*d).items, (*d).index);
    let can: bool = (item != (null_mut::<c_void>() as *mut Json));
    let add: bool = n < 128;
    let mut state: [bool; 7] = [
        add,
        can,
        (can as i32) != 0 && (add as i32) != 0,
        can,
        can,
        (can as i32) != 0 && (*d).index > 0,
        ((can as i32) != 0 && (*d).index + 1 < n),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[bool; 7]>() / size_of::<bool>()) as i32)) {
            EnableWindow(GetDlgItem((*d).h, 12 + i), state[i as usize] as i32);
            i += 1;
        }
    }
    let mut details: [u16; 1024] = [
        83u16, 101, 108, 101, 99, 116, 32, 97, 110, 32, 105, 116, 101, 109, 32, 111, 114, 32, 99,
        104, 111, 111, 115, 101, 32, 65, 100, 100, 32, 78, 101, 119, 46, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];
    if !item.is_null() {
        let mut name: [u16; 256] = [0; 256];
        let mut size: [u16; 96] = [0; 96];
        let mut width: [u16; 96] = [0; 96];
        let mut offset: [u16; 96] = [0; 96];
        let mut base: [u16; 96] = [0; 96];
        let mut section0: Section = trim_section(item, (*d).covering);
        let mut depth: f64 = 0.0f64;
        {
            let mut i: i32 = 0;
            while i < section0.outline.len() as i32 {
                depth = fmax(
                    depth,
                    section0.outline[i as usize].x - num(item, c"hOffset".as_ptr().cast_mut()),
                );
                i += 1;
            }
        }
        trim_length(&raw mut width as *mut u16, depth);
        trim_length(&raw mut size as *mut u16, section0.top - section0.bottom);
        if (*d).covering {
            write_wide(&mut name, PlanRef::from_raw(item).text(c"name"));
            trim_length(
                &raw mut base as *mut u16,
                num(item, c"bottom".as_ptr().cast_mut()),
            );
            trim_length(
                &raw mut offset as *mut u16,
                number(item, c"toCeiling".as_ptr().cast_mut(), 0.0f64),
            );
            swprintf(  &raw mut details  as *mut u16 , (((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32) as usize), wide_ptr!("%ls\r\nBottom above floor    %ls\r\nHeight    %ls\r\n%ls    %ls\r\nThickness    %ls"),   &raw mut name  as *mut u16 ,   &raw mut base  as *mut u16 ,   &raw mut size  as *mut u16 ,  if  num(item, c"height".as_ptr().cast_mut()) > 0.0f64  { wide_ptr!("Fixed height") } else { wide_ptr!("Gap below ceiling") } ,  if  num(item, c"height".as_ptr().cast_mut()) > 0.0f64  { wide_ptr!("") } else { ( &raw mut offset  as *mut u16) } ,   &raw mut width  as *mut u16 );
        } else {
            write_wide(
                &mut name,
                PlanRef::from_raw(profile_by_id(
                    scene_library(),
                    text(item, c"profile".as_ptr().cast_mut()),
                ))
                .text(c"label"),
            );
            trim_length(
                &raw mut offset as *mut u16,
                num(item, c"vOffset".as_ptr().cast_mut()),
            );
            trim_length(
                &raw mut base as *mut u16,
                num(item, c"hOffset".as_ptr().cast_mut()),
            );
            swprintf(  &raw mut details  as *mut u16 , (((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32) as usize), wide_ptr!("%ls\r\nHeight    %ls\r\nProjection    %ls\r\n%ls    %ls\r\nHorizontal offset    %ls"),   &raw mut name  as *mut u16 ,   &raw mut size  as *mut u16 ,   &raw mut width  as *mut u16 ,  if  ((*d).path as i32) != 0  { wide_ptr!("Offset from path") } else { (if  (is(item, c"type".as_ptr().cast_mut(), c"crown".as_ptr().cast_mut()) as i32) != 0  { wide_ptr!("Offset from ceiling") } else { wide_ptr!("Offset from floor") }) } ,   &raw mut offset  as *mut u16 ,   &raw mut base  as *mut u16 );
        }
    }
    SetDlgItemTextW((*d).h, 20, &raw mut details as *mut u16);
    let mut status: [u16; 96] = [0; 96];
    swprintf(
        &raw mut status as *mut u16,
        (((size_of::<[u16; 96]>() / size_of::<u16>()) as i32) as usize),
        wide_ptr!("%d %ls%ls"),
        n,
        if ((*d).covering as i32) != 0 {
            wide_ptr!("wall covering")
        } else {
            wide_ptr!("molding")
        },
        if n == 1 {
            wide_ptr!("")
        } else {
            wide_ptr!("s")
        },
    );
    SetDlgItemTextW((*d).h, 21, &raw mut status as *mut u16);
    InvalidateRect(GetDlgItem((*d).h, 19), null_mut::<tagRECT>(), 0);
}

unsafe fn trim_reload(d: *mut TrimEditor, mut focus: i32) {
    (*d).loading = true;
    let list: *mut c_void = (*d).grid;
    SendMessageW(list, 11u32, 0u64, 0i64);
    (SendMessageW(list, (4096 + 9) as u32, 0u64, 0i64) as i32);
    {
        let mut i: i32 = 0;
        while i < count((*d).items) {
            {
                let item: *mut Json = at((*d).items, i);
                let mut type_: [u16; 256] = [0; 256];
                let mut name: [u16; 256] = [0; 256];
                let mut a: [u16; 96] = [0; 96];
                let mut b: [u16; 96] = [0; 96];
                let mut c: [u16; 96] = [0; 96];
                if (*d).covering {
                    let material0: *mut Json =
                        catalog_material(plan(), text(item, c"material".as_ptr().cast_mut()));
                    write_wide(&mut type_, PlanRef::from_raw(item).text(c"name"));
                    wide_source(
                        &mut name,
                        if (*text(material0, c"name".as_ptr().cast_mut()) as i32) != 0 {
                            text(material0, c"name".as_ptr().cast_mut())
                        } else {
                            text(item, c"material".as_ptr().cast_mut())
                        },
                    );
                    trim_length(
                        &raw mut a as *mut u16,
                        num(item, c"bottom".as_ptr().cast_mut()),
                    );
                    if num(item, c"height".as_ptr().cast_mut()) > 0.0f64 {
                        trim_length(
                            &raw mut b as *mut u16,
                            num(item, c"height".as_ptr().cast_mut()),
                        );
                    } else {
                        wcscpy(&raw mut b as *mut u16, wide_ptr!("To ceiling"));
                    }
                    trim_length(
                        &raw mut c as *mut u16,
                        number(item, c"thickness".as_ptr().cast_mut(), 0.375f64),
                    );
                } else {
                    let pr: *mut Json =
                        profile_by_id(scene_library(), text(item, c"profile".as_ptr().cast_mut()));
                    wide_source(
                        &mut type_,
                        MoldingKind::named(PlanRef::from_raw(item).text(c"type"))
                            .label()
                            .as_ptr()
                            .cast_mut(),
                    );
                    wide_source(
                        &mut name,
                        if !pr.is_null() {
                            text(pr, c"label".as_ptr().cast_mut())
                        } else {
                            text(item, c"profile".as_ptr().cast_mut())
                        },
                    );
                    trim_length(
                        &raw mut a as *mut u16,
                        num(item, c"height".as_ptr().cast_mut()),
                    );
                    trim_length(
                        &raw mut b as *mut u16,
                        num(item, c"vOffset".as_ptr().cast_mut()),
                    );
                    trim_length(
                        &raw mut c as *mut u16,
                        num(item, c"hOffset".as_ptr().cast_mut()),
                    );
                }
                let cells: [&[u16]; 5] = [&type_, &name, &a, &b, &c];
                insert_report_row(list, cells);
            }
            i += 1;
        }
    }
    if count((*d).items) != 0 {
        focus = clamp(focus as f64, 0.0f64, (count((*d).items) - 1) as f64) as i32;
        {
            let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
            _macro_lvi.stateMask = (2 | 1) as u32;
            _macro_lvi.state = (2 | 1) as u32;
            SendMessageW(
                list,
                (4096 + 43) as u32,
                focus as u64,
                &raw mut _macro_lvi as i64,
            );
        }
        (SendMessageW(list, (4096 + 67) as u32, 0u64, focus as i64) as i32);
        (SendMessageW(
            list,
            (4096 + 19) as u32,
            focus as u64,
            (((((((0u64 & 65535u64) as u16) as u32) | ((((0u64 & 65535u64) as u16) as u32) << 16))
                as i32) as u32) as i64),
        ) as i32);
    }
    SendMessageW(list, 11u32, 1u64, 0i64);
    InvalidateRect(list, null_mut::<tagRECT>(), 1);
    (*d).loading = false;
    trim_update(d);
}

unsafe fn choose_covering(owner: *mut c_void) -> *mut Json {
    let rows: *mut Json = get(trim_data(scene_library()), c"coverings".as_ptr().cast_mut());
    let k: i32 = ChoicePrompt::read(
        wide_str!("Wall Coverings"),
        PlanRef::from_raw(rows),
        0,
        wide_str!("Use"),
    )
    .show(owner);
    return copy(get(at(rows, k), c"covering".as_ptr().cast_mut()));
}

unsafe fn trim_action(d: *mut TrimEditor, cmd: i32) {
    let h: *mut c_void = (*d).h;
    if cmd < 12 || cmd > 18 || IsWindowEnabled(GetDlgItem(h, cmd)) == 0 {
        return;
    }
    let mut k: i32 = (*d).index;
    let list: *mut Json = (*d).items;
    let item: *mut Json = at(list, k);
    if cmd != 12 && item.is_null() {
        return;
    }
    if cmd == 12 {
        let mut course: *mut Json = null_mut::<Json>();
        if (*d).covering {
            course = choose_covering(h);
        } else {
            let pr: *mut Json = pick_profile(h, null_mut::<i8>());
            if !pr.is_null() {
                let kind: i32 = profile_kind(PlanRef::from_raw(pr));
                let offset: f64 = if kind == 1 && !(*d).path {
                    number(
                        get(settings(plan()), c"moldings".as_ptr().cast_mut()),
                        c"chairRailHeight".as_ptr().cast_mut(),
                        34.0f64,
                    )
                } else {
                    0.0f64
                };
                let profile = PlanRef::from_raw(pr);
                course = MoldingKind::named(profile.text(c"kind"))
                    .item(profile, profile.num(c"size"), offset)
                    .into_raw();
            }
        }
        if course.is_null() {
            return;
        }
        k = count(list);
        push(list, course);
    } else if cmd == 13 {
        if !trim_options(d, item) {
            return;
        }
    } else if cmd == 14 {
        k = count(list);
        push(list, copy(item));
    } else if cmd == 15 {
        if (*d).covering {
            let next: *mut Json = choose_covering(h);
            if next.is_null() {
                return;
            }
            drop(item);
            (*(*list).child.offset(k as isize)) = next;
        } else {
            let pr: *mut Json = pick_profile(h, text(item, c"profile".as_ptr().cast_mut()));
            if pr.is_null() {
                return;
            }
            setstr(item, c"profile".as_ptr().cast_mut(), id(pr));
            setnum(
                item,
                c"height".as_ptr().cast_mut(),
                num(pr, c"size".as_ptr().cast_mut()),
            );
            unset(item, c"width".as_ptr().cast_mut());
        }
    } else if cmd == 16 {
        remove_at(list, k);
        if k != 0 {
            k -= 1;
        }
    } else {
        let dest: i32 = k + (if cmd == 17 { (-1i32) } else { 1 });
        if at(list, dest).is_null() {
            return;
        }
        (*(*list).child.offset(k as isize)) = *(*list).child.offset(dest as isize);
        (*(*list).child.offset(dest as isize)) = item;
        k = dest;
    }
    trim_reload(d, k);
}

unsafe extern "C" fn trim_dialog(h: *mut c_void, msg: u32, wp: u64, lp: i64) -> i64 {
    let mut d: *mut TrimEditor = (GetWindowLongPtrW(
        h,
        ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
    ) as *mut TrimEditor);
    if msg == 272u32 {
        static anchors: [DialogAnchor; 13] = [
            DialogAnchor {
                id: 10,
                flags: GROW_X | GROW_Y,
            },
            DialogAnchor {
                id: 12,
                flags: MOVE_X,
            },
            DialogAnchor {
                id: 13,
                flags: MOVE_X,
            },
            DialogAnchor {
                id: 14,
                flags: MOVE_X,
            },
            DialogAnchor {
                id: 15,
                flags: MOVE_X,
            },
            DialogAnchor {
                id: 16,
                flags: MOVE_X,
            },
            DialogAnchor {
                id: 17,
                flags: MOVE_X,
            },
            DialogAnchor {
                id: 18,
                flags: MOVE_X,
            },
            DialogAnchor {
                id: 19,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 20,
                flags: GROW_X | MOVE_Y,
            },
            DialogAnchor {
                id: 21,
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
        d = lp as *mut TrimEditor;
        SetWindowLongPtrW(
            h,
            ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
            lp,
        );
        (*d).h = h;
        (*d).grid = GetDlgItem(h, 10);
        (*d).loading = true;
        if (*d).covering {
            SetWindowTextW(h, wide_ptr!("Wall Coverings"));
        }
        (*d).layout = dialog_layout(h, &anchors);
        (SendMessageW(
            (*d).grid,
            (4096 + 54) as u32,
            0u64,
            (((1 | 32) | 16384) | 65536) as i64,
        ) as u32);
        trim_columns(d);
        trim_reload(d, 0);
        SetFocus((*d).grid);
        return 0i64;
    }
    if d.is_null() {
        return 0i64;
    }
    if resize_dialog(h, (*d).layout, msg, wp, lp) {
        if msg == 5u32 {
            trim_columns(d);
        }
        return 1i64;
    }
    if msg == 43u32 && wp == 19u64 {
        let item: *mut tagDRAWITEMSTRUCT = lp as *mut tagDRAWITEMSTRUCT;
        profile_shape(
            (*item).hDC,
            (*item).rcItem,
            (*d).items,
            (*d).index,
            at((*d).items, (*d).index),
            (*d).covering,
        );
        return 1i64;
    }
    if msg == 78u32 && wp == 10u64 && !(*d).loading {
        let n: *mut tagNMHDR = lp as *mut tagNMHDR;
        if (*n).code == (-101i32 as u32) {
            trim_update(d);
        }
        if (*n).code == (-3i32 as u32) && (*(n as *mut tagNMITEMACTIVATE)).iItem >= 0 {
            trim_action(d, 13);
        }
        if (*n).code == (-155i32 as u32) {
            let key: u16 = (*(n as *mut tagLVKEYDOWN)).wVKey;
            if (key as i32) == 46 {
                trim_action(d, 16);
            }
            if (key as i32) == 45 {
                trim_action(d, 12);
            }
        }
        return 0i64;
    }
    if msg != 273u32 {
        return 0i64;
    }
    let cmd: i32 = ((wp & 65535u64) as u16) as i32;
    if cmd == 1 || cmd == 2 {
        EndDialog(h, ((cmd == 1) as i32) as i64);
        return 1i64;
    }
    trim_action(d, cmd);
    return 1i64;
}

unsafe fn trim_list(owner: *mut c_void, list: *mut Json, covering: bool, path: bool) -> bool {
    if list.is_null() || (*list).kind != ARRAY {
        return false;
    }
    let mut d: TrimEditor = TrimEditor {
        items: copy(list),
        covering: covering,
        path: path,
        ..Default::default()
    };
    let ok: bool = native_dialog(
        app().instance.get(),
        (226u16 as u64) as *mut u16,
        owner,
        trim_dialog,
        &raw mut d as i64,
    ) == 1i64;
    if ok {
        let temp: Json = *list;
        (*list) = *d.items;
        (*d.items) = temp;
    }
    drop(d.items);
    return ok;
}

#[no_mangle]
pub unsafe extern "C" fn edit_molding_list(list: *mut Json, covering: bool) -> bool {
    return trim_list(app().main.get(), list, covering, false);
}

unsafe fn selected_room() -> i32 {
    {
        let mut i: i32 = 0;
        while i < selection_count() {
            {
                let index: i32 = room_index(selected_at(i));
                if can_trim(index) {
                    return index;
                }
            }
            i += 1;
        }
    }
    return if selection_count() != 0 {
        (-1i32)
    } else {
        room_at(app().faces.as_ptr(), app().mouse.get())
    };
}

fn can_edit_trim(library: PlanRef, drawing: PlanRef, faces: FaceView, index: i32) -> bool {
    let Some(room) = faces.room(index) else {
        return false;
    };
    let tag = drawing.field(c"roomTags").resolve_child(room.tag);
    let locks = drawing.field(c"layerLocks");
    (room.tag.is_null() || !tag.is_null())
        && !locks.flag(c"rooms")
        && !locks.flag(c"moldings")
        && !group_locked(library, drawing, c"roomTags", tag)
}

/// # Safety
/// The editor's room graph, drawing and library stay readable.
unsafe fn can_trim(index: i32) -> bool {
    if !editor_available() {
        return false;
    }
    unsafe {
        can_edit_trim(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
            FaceView::from_raw(app().faces.as_ptr()),
            index,
        )
    }
}

#[no_mangle]
pub unsafe extern "C" fn can_trim_rooms() -> bool {
    return selection_count() != 0 && selected_room() >= 0;
}

#[no_mangle]
pub unsafe extern "C" fn apply_room_moldings(choices: *mut Json) -> bool {
    let mut edit: bool = false;
    let mut any: bool = false;
    {
        let mut k: i32 = 0;
        'cycle1: while k < 3 {
            {
                let key: *mut i8 = text(
                    choices,
                    MoldingKind::ALL[k as usize].key().as_ptr().cast_mut(),
                );
                if (*key) == 0 || strcmp(key, c"keep".as_ptr().cast_mut()) == 0 {
                    {
                        k += 1;
                        continue 'cycle1;
                    }
                }
                let pr: *mut Json = profile_by_id(scene_library(), key);
                if !(strcmp(key, c"none".as_ptr().cast_mut()) == 0)
                    && !(strcmp(key, c"default".as_ptr().cast_mut()) == 0)
                    && (pr.is_null() || profile_kind(PlanRef::from_raw(pr)) != k)
                {
                    return false;
                }
                edit = true;
            }
            k += 1;
        }
    }
    if !choices.is_null() && !edit && !flag(choices, c"_individual".as_ptr().cast_mut()) {
        return false;
    }
    let n: i32 = selection_count();
    {
        let mut i: i32 = 0;
        'cycle2: while i < (if n != 0 { n } else { 1 }) {
            {
                let index: i32 = room_index(if n != 0 {
                    selected_at(i)
                } else {
                    null_mut::<Json>()
                });
                if !can_trim(index) {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let mut tag: *mut Json = (*app().faces.get().room.offset(index as isize)).tag;
                if choices.is_null() {
                    if get(tag, c"moldingList".as_ptr().cast_mut()).is_null()
                        && get(tag, c"moldings".as_ptr().cast_mut()).is_null()
                    {
                        {
                            i += 1;
                            continue 'cycle2;
                        }
                    }
                    unset(tag, c"moldingList".as_ptr().cast_mut());
                } else {
                    let list = MoldingSource::new(
                        PlanRef::from_raw(scene_library().data),
                        PlanRef::from_raw(plan()),
                    )
                    .chosen(PlanRef::from_raw(tag), PlanRef::from_raw(choices))
                    .into_raw();
                    if (flag(choices, c"_individual".as_ptr().cast_mut()) as i32) != 0
                        && !edit_molding_list(list, false)
                    {
                        drop(list);
                        {
                            i += 1;
                            continue 'cycle2;
                        }
                    }
                    tag = stored_room(index);
                    put(tag, c"moldingList".as_ptr().cast_mut(), list);
                }
                unset(tag, c"moldings".as_ptr().cast_mut());
                any = true;
            }
            i += 1;
        }
    }
    return any;
}

unsafe fn rooms_dialog(index: i32, covers: bool, reset: bool) {
    if !can_trim(index) {
        notice(wide_ptr!("Select an unlocked room first."));
        return;
    }
    if reset {
        if apply_room_moldings(null_mut::<Json>()) {
            changed(true);
        }
        return;
    }
    let n: i32 = selection_count();
    let mut rooms: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < n {
            if can_trim(room_index(selected_at(i))) {
                rooms += 1;
            }
            i += 1;
        }
    }
    if covers {
        let mut list: *mut Json = copy(get(
            (*app().faces.get().room.offset(index as isize)).tag,
            c"wallCoverings".as_ptr().cast_mut(),
        ));
        if list.is_null() {
            list = node(ARRAY);
        }
        if edit_molding_list(list, true) {
            {
                let mut i: i32 = 0;
                while i < (if n != 0 { n } else { 1 }) {
                    {
                        let r: i32 = if n != 0 {
                            room_index(selected_at(i))
                        } else {
                            index
                        };
                        if can_trim(r) {
                            let tag: *mut Json = stored_room(r);
                            if count(list) != 0 {
                                put(tag, c"wallCoverings".as_ptr().cast_mut(), copy(list));
                            } else {
                                unset(tag, c"wallCoverings".as_ptr().cast_mut());
                            }
                        }
                    }
                    i += 1;
                }
            }
            changed(true);
        }
        drop(list);
        return;
    }
    let form: *mut Json = node(OBJECT);
    let profiles: *mut Json = get(trim_data(scene_library()), c"profiles".as_ptr().cast_mut());
    let mut labels: [*mut u16; 3] = [
        wide_ptr!("Base molding"),
        wide_ptr!("Chair rail"),
        wide_ptr!("Crown molding"),
    ];
    let mut f: [Setting; 4] = [Setting::default(); 4];
    let mut rows: [*mut Json; 3] = [null_mut::<Json>(); 3];
    {
        let mut k: i32 = 0;
        while k < 3 {
            {
                rows[k as usize] = node(ARRAY);
                setstr(
                    list_row(
                        rows[k as usize],
                        c"No change".as_ptr().cast_mut(),
                        null_mut::<i8>(),
                    ),
                    c"id".as_ptr().cast_mut(),
                    c"keep".as_ptr().cast_mut(),
                );
                setstr(
                    list_row(
                        rows[k as usize],
                        c"Room type default".as_ptr().cast_mut(),
                        null_mut::<i8>(),
                    ),
                    c"id".as_ptr().cast_mut(),
                    c"default".as_ptr().cast_mut(),
                );
                setstr(
                    list_row(
                        rows[k as usize],
                        c"None".as_ptr().cast_mut(),
                        null_mut::<i8>(),
                    ),
                    c"id".as_ptr().cast_mut(),
                    c"none".as_ptr().cast_mut(),
                );
                {
                    let mut j: i32 = 0;
                    while j < count(profiles) {
                        {
                            let pr: *mut Json = at(profiles, j);
                            if profile_kind(PlanRef::from_raw(pr)) == k {
                                setstr(
                                    list_row(
                                        rows[k as usize],
                                        text(pr, c"label".as_ptr().cast_mut()),
                                        null_mut::<i8>(),
                                    ),
                                    c"id".as_ptr().cast_mut(),
                                    id(pr),
                                );
                            }
                        }
                        j += 1;
                    }
                }
                setstr(
                    form,
                    MoldingKind::ALL[k as usize].key().as_ptr().cast_mut(),
                    c"keep".as_ptr().cast_mut(),
                );
                f[k as usize] = Setting {
                    page: wide_ptr!("Moldings"),
                    path: MoldingKind::ALL[k as usize].key().as_ptr().cast_mut(),
                    label: labels[k as usize],
                    type_: CHOICE,
                    initial: 0.0f64,
                    min: 0.0f64,
                    max: 0.0f64,
                    options: null_mut::<i8>(),
                    items: rows[k as usize],
                };
            }
            k += 1;
        }
    }
    f[3] = Setting {
        page: wide_ptr!("Moldings"),
        path: c"_individual".as_ptr().cast_mut(),
        label: wide_ptr!("Edit individual moldings"),
        type_: CHECK_BOX,
        ..Default::default()
    };
    let mut title: [u16; 96] = [
        82u16, 111, 111, 109, 32, 77, 111, 108, 100, 105, 110, 103, 115, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];
    if rooms > 1 {
        swprintf_s(
            &raw mut title as *mut u16,
            (((size_of::<[u16; 96]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("Moldings of %d Rooms"),
            rooms,
        );
    }
    let mut ui: Inspector = Inspector {
        title: &raw mut title as *mut u16,
        target: form,
        fields: &raw mut f as *mut Setting,
        count: if rooms > 1 { 3 } else { 4 },
        ..Default::default()
    };
    if (inspect_settings(&raw mut ui) as i32) != 0 && (apply_room_moldings(form) as i32) != 0 {
        changed(true);
    }
    {
        let mut k: i32 = 0;
        while k < 3 {
            drop(rows[k as usize]);
            k += 1;
        }
    }
    drop(form);
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct EdgeSelection {
    pub layout: DialogLayout,
    pub points: *mut Json,
    pub grid: *mut c_void,
    pub n: i32,
    pub hidden: *mut bool,
    pub busy: bool,
}
fn edge_length(points: PlanRef<'_>, k: i32) -> f64 {
    if k < 0 || k >= points.count() {
        return 0.0f64;
    }
    let a: V = points.at(k).xy();
    let b: V = points.at((k + 1) % points.count()).xy();
    return dist(a, b);
}

fn edge_count(points: PlanRef<'_>, closed: bool) -> i32 {
    let n: i32 = points.count();
    return (if n < 2 {
        0
    } else {
        (if (closed as i32) != 0 && n >= 3 {
            n
        } else {
            (n - 1)
        })
    });
}

unsafe fn edge_text(points: *mut Json, hidden: *mut bool, n: i32, out: *mut i8) {
    let mut shown: i32 = 0;
    let mut total: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        while i < n {
            if !(*hidden.offset(i as isize)) {
                shown += 1;
                total += edge_length(PlanRef::from_raw(points), i);
            }
            i += 1;
        }
    }
    let mut length0: [i8; 64] = [0; 64];
    plan_length(&raw mut length0 as *mut i8, total, plan());
    snprintf(
        out,
        128usize,
        c"%d of %d edges, %s".as_ptr().cast_mut(),
        shown,
        n,
        &raw mut length0 as *mut i8,
    );
}

unsafe fn draw_edges(e: *mut EdgeSelection, dc: *mut c_void, mut r: tagRECT) {
    theme_fill(dc, &raw mut r, ui_colors().field);
    let mut b: Bounds = Bounds::default();
    let points: *mut Json = (*e).points;
    {
        let mut i: i32 = 0;
        while i < count(points) {
            include(&raw mut b, xy(at(points, i)));
            i += 1;
        }
    }
    if !b.valid {
        return;
    }
    let saved: i32 = SaveDC(dc);
    let selected0: i32 = (SendMessageW(
        (*e).grid,
        (4096 + 12) as u32,
        -1i32 as u64,
        (((((((2u64 & 65535u64) as u16) as u32) | ((((0u64 & 65535u64) as u16) as u32) << 16))
            as i32) as u32) as i64),
    ) as i32);
    let scale: f64 = fmin(
        (((r.right - r.left) as f64) - 44.0f64) / fmax(1.0f64, b.hi.x - b.lo.x),
        (((r.bottom - r.top) as f64) - 44.0f64) / fmax(1.0f64, b.hi.y - b.lo.y),
    );
    let mid: V = mul(add(b.lo, b.hi), 0.5f64);
    let center: V = v(
        ((r.left + r.right) as f64) * 0.5f64,
        ((r.bottom + r.top) as f64) * 0.5f64,
    );
    IntersectClipRect(dc, r.left, r.top, r.right, r.bottom);
    let hidden: *mut c_void = CreatePen(2, 1, ui_colors().muted);
    let normal: *mut c_void = CreatePen(0, 2, ui_colors().text);
    let active: *mut c_void = CreatePen(0, 4, ui_colors().accent);
    SelectObject(
        dc,
        SendMessageW((*e).grid, 49u32, 0u64, 0i64) as *mut c_void,
    );
    SetBkMode(dc, 1);
    {
        let mut k: i32 = 0;
        'cycle2: while k <= (*e).n {
            {
                let last: bool = k == (*e).n;
                let i: i32 = if (last as i32) != 0 { selected0 } else { k };
                if i < 0 || i >= (*e).n || (!last && i == selected0) {
                    {
                        k += 1;
                        continue 'cycle2;
                    }
                }
                let a: V = add(center, mul(sub(xy(at(points, i)), mid), scale));
                let b0: V = add(
                    center,
                    mul(sub(xy(at(points, (i + 1) % count(points))), mid), scale),
                );
                SelectObject(
                    dc,
                    if (last as i32) != 0 {
                        active
                    } else {
                        (if (*(*e).hidden.offset(i as isize) as i32) != 0 {
                            hidden
                        } else {
                            normal
                        })
                    },
                );
                MoveToEx(
                    dc,
                    round(a.x) as i32,
                    round(a.y) as i32,
                    null_mut::<tagPOINT>(),
                );
                LineTo(dc, round(b0.x) as i32, round(b0.y) as i32);
                if ((last as i32) != 0 || ((*e).n <= 40 && dist(a, b0) > 34.0f64)) {
                    SetTextColor(
                        dc,
                        if (last as i32) != 0 {
                            ui_colors().accent
                        } else {
                            ui_colors().muted
                        },
                    );
                    let mut name: [u16; 32] = [0; 32];
                    swprintf(
                        &raw mut name as *mut u16,
                        (((size_of::<[u16; 32]>() / size_of::<u16>()) as i32) as usize),
                        wide_ptr!("%d"),
                        i + 1,
                    );
                    let pos: V = add(
                        mul(add(a, b0), 0.5f64),
                        mul(perp(unit(sub(b0, a))), 13.0f64),
                    );
                    let mut box_: tagRECT = tagRECT {
                        left: (pos.x as i32) - 34,
                        top: (pos.y as i32) - 10,
                        right: (pos.x as i32) + 34,
                        bottom: (pos.y as i32) + 10,
                    };
                    DrawTextW(
                        dc,
                        &raw mut name as *mut u16,
                        -1i32,
                        &raw mut box_,
                        (((1 | 32) | 4) | 2048) as u32,
                    );
                }
            }
            k += 1;
        }
    }
    RestoreDC(dc, saved);
    DeleteObject(active);
    DeleteObject(normal);
    DeleteObject(hidden);
}

unsafe fn edge_update(h: *mut c_void, e: *mut EdgeSelection) {
    let mut text0: [i8; 128] = [0; 128];
    let mut label: [u16; 128] = [0; 128];
    edge_text((*e).points, (*e).hidden, (*e).n, &raw mut text0 as *mut i8);
    write_wide(&mut label, fixed_cstr(&text0));
    SetDlgItemTextW(h, 14, &raw mut label as *mut u16);
    InvalidateRect(GetDlgItem(h, 11), null_mut::<tagRECT>(), 0);
}

unsafe fn edge_columns(list: *mut c_void) {
    let columns: [&[u16]; 2] = [wide_str!("Edge"), wide_str!("Length")];
    let widths: [i32; 2] = [44, 56];
    list_columns(list, columns, widths);
}

unsafe extern "C" fn edge_dialog(h: *mut c_void, msg: u32, wp: u64, lp: i64) -> i64 {
    let mut e: *mut EdgeSelection = (GetWindowLongPtrW(
        h,
        ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
    ) as *mut EdgeSelection);
    if msg == 272u32 {
        static anchors: [DialogAnchor; 7] = [
            DialogAnchor {
                id: 10,
                flags: GROW_Y,
            },
            DialogAnchor {
                id: 11,
                flags: GROW_X | GROW_Y,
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
                flags: MOVE_Y | GROW_X,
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
        e = lp as *mut EdgeSelection;
        SetWindowLongPtrW(
            h,
            ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
            lp,
        );
        let list: *mut c_void = {
            let value = GetDlgItem(h, 10);
            (*e).grid = value;
            value
        };
        (*e).busy = true;
        (*e).layout = dialog_layout(h, &anchors);
        (SendMessageW(
            list,
            (4096 + 54) as u32,
            0u64,
            (((32 | 4) | 16384) | 65536) as i64,
        ) as u32);
        edge_columns(list);
        SendMessageW(list, (4096 + 47) as u32, (*e).n as u64, 0i64);
        {
            let mut i: i32 = 0;
            while i < (*e).n {
                {
                    let mut name: [u16; 24] = [0; 24];
                    let mut length0: [u16; 96] = [0; 96];
                    swprintf(
                        &raw mut name as *mut u16,
                        (((size_of::<[u16; 24]>() / size_of::<u16>()) as i32) as usize),
                        wide_ptr!("%d"),
                        i + 1,
                    );
                    trim_length(
                        &raw mut length0 as *mut u16,
                        edge_length(PlanRef::from_raw((*e).points), i),
                    );
                    let cells: [&[u16]; 2] = [&name, &length0];
                    insert_report_row(list, cells);
                    {
                        let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
                        _macro_lvi.stateMask = 61440u32;
                        _macro_lvi.state = (((if !(*(*e).hidden.offset(i as isize)) {
                            2
                        } else {
                            1
                        }) << 12) as u32);
                        SendMessageW(
                            list,
                            (4096 + 43) as u32,
                            i as u64,
                            &raw mut _macro_lvi as i64,
                        );
                    }
                }
                i += 1;
            }
        }
        {
            let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
            _macro_lvi.stateMask = (2 | 1) as u32;
            _macro_lvi.state = (2 | 1) as u32;
            SendMessageW(list, (4096 + 43) as u32, 0u64, &raw mut _macro_lvi as i64);
        }
        (*e).busy = false;
        edge_update(h, e);
        return 1i64;
    }
    if e.is_null() {
        return 0i64;
    }
    if resize_dialog(h, (*e).layout, msg, wp, lp) {
        if msg == 5u32 {
            edge_columns((*e).grid);
        }
        return 1i64;
    }
    if msg == 43u32 && wp == 11u64 {
        let di: *mut tagDRAWITEMSTRUCT = lp as *mut tagDRAWITEMSTRUCT;
        draw_edges(e, (*di).hDC, (*di).rcItem);
        return 1i64;
    }
    if msg == 78u32 && wp == 10u64 && !(*e).busy {
        let v0: *mut tagNMLISTVIEW = lp as *mut tagNMLISTVIEW;
        if ((*v0).hdr.code == (-101i32 as u32)
            && ((*v0).uChanged & 8u32) != 0
            && (*v0).iItem >= 0
            && (*v0).iItem < (*e).n)
        {
            (*(*e).hidden.offset((*v0).iItem as isize)) =
                ((SendMessageW((*e).grid, (4096 + 44) as u32, (*v0).iItem as u64, 61440i64)
                    as u32)
                    >> 12)
                    - 1u32
                    == 0u32;
            edge_update(h, e);
        }
    }
    if msg != 273u32 {
        return 0i64;
    }
    let cmd: i32 = ((wp & 65535u64) as u16) as i32;
    if cmd == 1 || cmd == 2 {
        EndDialog(h, ((cmd == 1) as i32) as i64);
        return 1i64;
    }
    if cmd == 12 || cmd == 13 {
        (*e).busy = true;
        {
            let mut i: i32 = 0;
            while i < (*e).n {
                {
                    (*(*e).hidden.offset(i as isize)) = cmd == 13;
                    {
                        let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
                        _macro_lvi.stateMask = 61440u32;
                        _macro_lvi.state = (((if cmd == 12 { 2 } else { 1 }) << 12) as u32);
                        SendMessageW(
                            (*e).grid,
                            (4096 + 43) as u32,
                            i as u64,
                            &raw mut _macro_lvi as i64,
                        );
                    }
                }
                i += 1;
            }
        }
        (*e).busy = false;
        edge_update(h, e);
        return 1i64;
    }
    return 0i64;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct PathOptions {
    pub draft: *mut Json,
    pub summary: [i8; 128],
    pub courses: [i8; 96],
}
impl Default for PathOptions {
    fn default() -> Self {
        Self {
            draft: null_mut(),
            summary: [0; 128],
            courses: [0; 96],
        }
    }
}

unsafe fn path_summary(p: *mut PathOptions, changes: *mut Json) {
    let pts: *mut Json = get((*p).draft, c"pts".as_ptr().cast_mut());
    let skip: *mut Json = get(
        if !get(changes, c"skip".as_ptr().cast_mut()).is_null() {
            changes
        } else {
            (*p).draft
        },
        c"skip".as_ptr().cast_mut(),
    );
    let n: i32 = edge_count(
        PlanRef::from_raw(pts),
        option(
            changes,
            c"closed".as_ptr().cast_mut(),
            flag((*p).draft, c"closed".as_ptr().cast_mut()),
        ),
    );
    let hidden: *mut bool = edge_flags(skip, n);
    edge_text(pts, hidden, n, &raw mut (*p).summary as *mut i8);
    free(hidden as *mut c_void);
    let size: i32 = count(get(
        if !get(changes, c"items".as_ptr().cast_mut()).is_null() {
            changes
        } else {
            (*p).draft
        },
        c"items".as_ptr().cast_mut(),
    ));
    snprintf(
        &raw mut (*p).courses as *mut i8,
        size_of::<[i8; 96]>(),
        c"%d molding%s".as_ptr().cast_mut(),
        size,
        if size == 1 {
            c"".as_ptr().cast_mut()
        } else {
            c"s".as_ptr().cast_mut()
        },
    );
}

unsafe extern "C" fn path_edited(h: *mut c_void, edits: *mut Json, context: *mut c_void) {
    let p: *mut PathOptions = context as *mut PathOptions;
    let draft: *mut Json = (*p).draft;
    if flag(edits, c"_profiles".as_ptr().cast_mut()) {
        unset(edits, c"_profiles".as_ptr().cast_mut());
        let mut items: *mut Json = copy(get(
            if !get(edits, c"items".as_ptr().cast_mut()).is_null() {
                edits
            } else {
                draft
            },
            c"items".as_ptr().cast_mut(),
        ));
        if items.is_null() {
            items = node(ARRAY);
        }
        if trim_list(h, items, false, true) {
            put(edits, c"items".as_ptr().cast_mut(), items);
        } else {
            drop(items);
        }
    }
    if flag(edits, c"_edges".as_ptr().cast_mut()) {
        unset(edits, c"_edges".as_ptr().cast_mut());
        let pts: *mut Json = get(draft, c"pts".as_ptr().cast_mut());
        let n: i32 = edge_count(
            PlanRef::from_raw(pts),
            option(
                edits,
                c"closed".as_ptr().cast_mut(),
                flag(draft, c"closed".as_ptr().cast_mut()),
            ),
        );
        let mut e: EdgeSelection = EdgeSelection {
            points: pts,
            n: n,
            hidden: edge_flags(
                get(
                    if !get(edits, c"skip".as_ptr().cast_mut()).is_null() {
                        edits
                    } else {
                        draft
                    },
                    c"skip".as_ptr().cast_mut(),
                ),
                n,
            ),
            ..Default::default()
        };
        if native_dialog(
            app().instance.get(),
            (227u16 as u64) as *mut u16,
            h,
            edge_dialog,
            &raw mut e as i64,
        ) == 1i64
        {
            let skip: *mut Json = put(edits, c"skip".as_ptr().cast_mut(), node(ARRAY));
            {
                let mut i: i32 = 0;
                while i < n {
                    if *e.hidden.offset(i as isize) {
                        push_number(skip, i as f64);
                    }
                    i += 1;
                }
            }
        }
        free(e.hidden as *mut c_void);
    }
    if flag(edits, c"_allEdges".as_ptr().cast_mut()) {
        unset(edits, c"_allEdges".as_ptr().cast_mut());
        put(edits, c"skip".as_ptr().cast_mut(), node(ARRAY));
    }
    path_summary(p, edits);
    refresh_inspector_field(h, c"_length".as_ptr().cast_mut());
    refresh_inspector_field(h, c"_courses".as_ptr().cast_mut());
    enable_inspector_field(
        h,
        c"_allEdges".as_ptr().cast_mut(),
        count(get(
            if !get(edits, c"skip".as_ptr().cast_mut()).is_null() {
                edits
            } else {
                draft
            },
            c"skip".as_ptr().cast_mut(),
        )) > 0,
    );
}

#[no_mangle]
pub unsafe extern "C" fn trim_specification(o: *mut Json) -> bool {
    if o.is_null()
        || !(strcmp(
            entity_group(plan(), o),
            c"moldingPolylines".as_ptr().cast_mut(),
        ) == 0)
    {
        return false;
    }
    let draft: *mut Json = copy(o);
    let materials: *mut Json = finish_choices(
        c"Use molding default".as_ptr().cast_mut(),
        c"".as_ptr().cast_mut(),
    );
    if get(draft, c"material".as_ptr().cast_mut()).is_null() {
        setstr(
            draft,
            c"material".as_ptr().cast_mut(),
            c"".as_ptr().cast_mut(),
        );
    }
    let mut context: PathOptions = PathOptions {
        draft: draft,
        ..Default::default()
    };
    path_summary(&raw mut context, null_mut::<Json>());
    let mut f: [Setting; 9] = [
        Setting {
            page: wide_ptr!("Path"),
            path: c"height".as_ptr().cast_mut(),
            label: wide_ptr!("Height above floor"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -1200i32 as f64,
            max: 1200.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Path"),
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
            page: wide_ptr!("Path"),
            path: c"flip".as_ptr().cast_mut(),
            label: wide_ptr!("Reverse profile side"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Path"),
            path: c"_length".as_ptr().cast_mut(),
            label: wide_ptr!("Molding length"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut context.summary as *mut i8,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Path"),
            path: c"_edges".as_ptr().cast_mut(),
            label: wide_ptr!("Edges"),
            type_: ACTION_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"Choose Edges...".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Path"),
            path: c"_allEdges".as_ptr().cast_mut(),
            label: wide_ptr!("Visibility"),
            type_: ACTION_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"Molding on Every Edge".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Path"),
            path: c"_courses".as_ptr().cast_mut(),
            label: wide_ptr!("Profiles"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut context.courses as *mut i8,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Path"),
            path: c"_profiles".as_ptr().cast_mut(),
            label: wide_ptr!("Moldings"),
            type_: ACTION_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"Edit Moldings...".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Path"),
            path: c"closed".as_ptr().cast_mut(),
            label: wide_ptr!("Closed path"),
            type_: CHECK_BOX,
            ..Default::default()
        },
    ];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Molding Polyline"),
        target: draft,
        fields: &raw mut f as *mut Setting,
        count: (((size_of::<[Setting; 9]>() / size_of::<Setting>()) as i32)
            - ((count(get(o, c"pts".as_ptr().cast_mut())) < 3) as i32)),
        context: &raw mut context as *mut c_void,
        on_edit: Some(path_edited),
        ..Default::default()
    };
    if inspect_settings(&raw mut ui) {
        merge_fields(o, draft);
        if count(get(o, c"skip".as_ptr().cast_mut())) == 0 {
            unset(o, c"skip".as_ptr().cast_mut());
        }
        let m: *mut i8 = text(draft, c"material".as_ptr().cast_mut());
        if (*m) == 0 {
            unset(o, c"material".as_ptr().cast_mut());
        }
        changed(
            strncmp(m, c"user:".as_ptr().cast_mut(), 5usize) != 0
                || (catalog_install(plan(), catalog_material(plan(), m)) as i32) != 0,
        );
    }
    drop(draft);
    release_finish_choices(materials);
    return true;
}

struct MoldingChoice {
    options: InspectorChoices,
    current: std::cell::Cell<i32>,
}

impl MoldingChoice {
    fn select(&self, mut changes: PlanEdit) -> bool {
        if !changes.view().has(c"source") {
            return false;
        }
        let id = changes.view().text(c"source");
        let Some(Some((choice, height))) = self.options.find(id, |row| {
            if row.is_null() {
                return None;
            }
            Some((
                row.number(c"source", -1.) as i32,
                row.has(c"height").then(|| row.num(c"height")),
            ))
        }) else {
            return false;
        };
        if self.current.replace(choice) == choice {
            return false;
        }
        if let Some(height) = height {
            changes.set_number(c"height", height);
            return true;
        }
        false
    }
}

unsafe extern "C" fn conversion_height(h: *mut c_void, edits: *mut Json, token: *mut c_void) {
    let Some(state) = InspectorContext::<MoldingChoice>::lookup(token) else {
        return;
    };
    let Some(ui) = InspectorUpdate::for_edit(h, edits, token) else {
        return;
    };
    if ui.edit(|changes| state.select(changes)) == Some(true) {
        ui.refresh(c"height");
    }
}

fn trim_obstacles(drawing: PlanRef) -> u64 {
    [
        c"openings",
        c"objects",
        PATHS,
        c"layerLocks",
        c"objectLayers",
    ]
    .into_iter()
    .fold(0, |seed, key| drawing.field(key).stamp(seed))
}

struct ConversionDialog {
    target: RoomTarget,
    obstacles: u64,
    choices: std::rc::Rc<MoldingChoice>,
    draft: json::Owned,
}

impl ConversionDialog {
    fn prepare(source: MoldingSource, level: PlanRef, faces: FaceView, index: i32) -> Option<Self> {
        let target = RoomTarget::capture(source.drawing, faces, index)?;
        let floor = TrimFloor::new(source.library, source.drawing, level.id(), faces, false);
        let course = Course::room(&floor, index, level.num(c"height"));
        let tag = course.owner();
        let mut rows = json::Owned::empty_array();
        let list = source.room(tag);
        for (i, item) in list.view().children().enumerate() {
            let Some(x) = source.section(item, course.placement()) else {
                continue;
            };
            if course.runs(&x).pieces.is_empty() {
                continue;
            }
            let kind = MoldingKind::named(item.text(c"type")).label();
            let name = source.profile(item.text(c"profile")).text(c"label");
            let label = bounded_label(&[kind, c" - ", name], 255);
            let key = CString::new(i.to_string()).expect("course index");
            let mut option = named_choice(&key, &label);
            option
                .edit()
                .set_number(c"height", x.z - floor_adjustment(tag));
            option.edit().set_number(c"source", i as f64);
            rows.edit().append_owned(option);
        }
        rows.edit()
            .append_owned(named_choice(c"blank", c"Blank molding"));
        let first = rows.view().at(0);
        let mut draft = json::Owned::empty_object();
        draft.edit().set_text(c"source", first.id());
        draft.edit().set_number(c"height", first.num(c"height"));
        let current = std::cell::Cell::new(first.number(c"source", -1.) as i32);
        let choices = std::rc::Rc::new(MoldingChoice {
            options: InspectorChoices::new(rows),
            current,
        });
        Some(Self {
            target,
            obstacles: trim_obstacles(source.drawing),
            choices,
            draft,
        })
    }

    /// # Safety
    /// Run on the editor thread with an active drawing. No drawing view
    /// is retained while the inspector or one of its callbacks runs.
    unsafe fn edit(mut self) -> Option<(i32, f64)> {
        let mut fields = InspectorFields::default();
        let page = wide_str!("Convert Molding");
        fields
            .add(page, c"source", wide_str!("Convert molding"), CHOICE)
            .shared_items(&self.choices.options);
        fields
            .add(
                page,
                c"height",
                wide_str!("Height above room floor"),
                DISTANCE,
            )
            .range(0., -600., 1200.);
        let token = InspectorContext::register(self.choices.clone())?;
        let ui = Inspector {
            context: token.token(),
            on_edit: Some(conversion_height),
            ..Default::default()
        };
        if !unsafe {
            fields.edit_using(wide_str!("Make Room Molding Polyline"), &mut self.draft, ui)
        } || !unsafe { self.target.current() }
            || self.obstacles != trim_obstacles(unsafe { PlanRef::from_raw(plan()) })
        {
            return None;
        }
        let chosen = self
            .choices
            .options
            .find(self.draft.view().text(c"source"), |row| {
                (!row.is_null()).then(|| row.number(c"source", -1.) as i32)
            })??;
        Some((chosen, self.draft.view().num(c"height")))
    }
}

unsafe fn convert_room(idx: i32) {
    if !unsafe { can_trim(idx) } {
        notice(wide_ptr!(
            "Select an unlocked room and check the Rooms and Moldings layers."
        ));
        return;
    }
    let dialog = unsafe {
        ConversionDialog::prepare(
            MoldingSource::new(
                PlanRef::from_raw(scene_library().data),
                PlanRef::from_raw(plan()),
            ),
            PlanRef::from_raw(floor_data()),
            FaceView::from_raw(app().faces.as_ptr()),
            idx,
        )
    };
    let Some((choice, height)) = dialog.and_then(|d| unsafe { d.edit() }) else {
        return;
    };
    if !unsafe { can_trim(idx) } {
        return;
    }
    let faces = app().faces.as_ptr();
    let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
    let level = drawing.view().field(c"levels").at(app().level.get());
    let data = unsafe { PlanRef::from_raw(scene_library().data) };
    let batch = RoomPaths::prepare(
        MoldingSource::new(data, drawing.view()),
        level,
        unsafe { FaceView::from_raw(faces) },
        idx,
        height,
        choice,
    );
    let Some(added) =
        batch.and_then(|batch| unsafe { batch.apply(drawing.reborrow(), faces, idx) })
    else {
        notice(wide_ptr!("No visible molding runs at this height."));
        return;
    };
    let mut paths = drawing.field(PATHS);
    for (i, row) in added.enumerate() {
        let path = paths.at(row).as_mut_ptr();
        if i == 0 {
            unsafe { select_one(path) };
        } else {
            unsafe { toggle_selection(path) };
        }
    }
    unsafe { changed(true) };
}

fn draw_path(
    mut drawing: PlanEdit,
    library: PlanRef,
    options: PlanRef,
    level_slot: i32,
    a: V,
    b: V,
    closed: bool,
) -> Option<i32> {
    if drawing.view().field(c"layerLocks").flag(c"moldings") {
        return None;
    }
    let level = drawing.view().field(c"levels").at(level_slot);
    if level.is_null() || ![a.x, a.y, b.x, b.y].iter().all(|x| x.is_finite()) {
        return None;
    }
    let level = level.id().to_owned();
    let points = if closed {
        if (a.x - b.x).abs() < 1. || (a.y - b.y).abs() < 1. {
            return None;
        }
        let (x0, x1) = (fmin(a.x, b.x), fmax(a.x, b.x));
        let (y0, y1) = (fmin(a.y, b.y), fmax(a.y, b.y));
        owned_ring([v(x0, y0), v(x1, y0), v(x1, y1), v(x0, y1)])
    } else {
        if dist(a, b) < 1. {
            return None;
        }
        owned_ring([a, b])
    };
    let name = options.text(c"profile");
    let profile = MoldingSource::new(library, drawing.view()).profile(if name.is_empty() {
        c"board-1x4"
    } else {
        name
    });
    let item = MoldingKind::named(profile.text(c"kind")).item(profile, profile.num(c"size"), 0.);
    add_path(
        drawing.reborrow(),
        &level,
        points,
        closed,
        0.,
        Some(item),
        false,
    )
}

/// # Safety
/// The editor owns an editable drawing and independent tool options.
#[no_mangle]
pub unsafe extern "C" fn molding_draw(a: V, b: V) -> bool {
    if !editor_available() {
        return false;
    }
    let closed = match app().variant.get() {
        MOLD_PATH => true,
        MOLD_LINE => false,
        _ => return false,
    };
    let (mut drawing, library, options) = unsafe {
        (
            PlanEdit::from_raw(plan()),
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(app().tool_options.get()),
        )
    };
    if let Some(index) = draw_path(
        drawing.reborrow(),
        library,
        options,
        app().level.get(),
        a,
        b,
        closed,
    ) {
        let path = drawing.field(PATHS).at(index).as_mut_ptr();
        unsafe {
            select_one(path);
            changed(true);
        }
    }
    true
}

#[derive(Clone, Copy)]
enum TrimPlace {
    Row { group: &'static CStr, index: i32 },
    EmptyRoom { center: V, active: Option<i32> },
}

impl TrimPlace {
    fn room(drawing: PlanRef, room: &Room, active: Option<i32>) -> Option<Self> {
        if room.tag.is_null() {
            Some(Self::EmptyRoom {
                center: room.label,
                active,
            })
        } else {
            Some(Self::Row {
                group: c"roomTags",
                index: drawing.field(c"roomTags").child_index(room.tag)?,
            })
        }
    }

    fn item(self, drawing: PlanRef) -> PlanRef {
        match self {
            Self::Row { group, index } => drawing.field(group).at(index),
            Self::EmptyRoom { .. } => PlanRef::empty(),
        }
    }

    fn group(self) -> &'static CStr {
        match self {
            Self::Row { group, .. } => group,
            Self::EmptyRoom { .. } => c"roomTags",
        }
    }

    fn path(self) -> bool {
        self.group() == PATHS
    }

    fn editable(self, source: MoldingSource, visible: bool) -> bool {
        let locks = source.drawing.field(c"layerLocks");
        if locks.flag(c"moldings") || (!self.path() && locks.flag(c"rooms")) {
            return false;
        }
        let item = self.item(source.drawing);
        if matches!(self, Self::Row { .. }) && item.is_null() {
            return false;
        }
        if visible
            && !item_visible(
                source.drawing,
                self.group(),
                item,
                if self.path() { c"moldings" } else { c"rooms" },
                false,
            )
        {
            return false;
        }
        !group_locked(source.library, source.drawing, self.group(), item)
    }

    fn hit(drawing: PlanRef, level: PlanRef, hit: PaintHit) -> Option<Self> {
        if !hit.owner.is_null() {
            for group in [PATHS, c"roomTags"] {
                let rows = drawing.field(group);
                if let Some(index) = rows.child_index(hit.owner) {
                    return rows
                        .at(index)
                        .is(c"levelId", level.id())
                        .then_some(Self::Row { group, index });
                }
            }
            return None;
        }
        let index = usize::try_from(hit.room).ok()?;
        let graph = DetectedFaces::new(drawing, level.id());
        Self::room(drawing, graph.rooms().get(index)?, None)
    }

    fn replacement(
        self,
        source: MoldingSource,
        profile: PlanRef,
        index: i32,
        all: bool,
        visible: bool,
    ) -> Option<ProfileChange> {
        if !self.editable(source, visible) {
            return None;
        }
        let empty;
        let owner = match self {
            Self::EmptyRoom { .. } => {
                empty = json::Owned::empty_object();
                empty.view()
            }
            Self::Row { .. } => self.item(source.drawing),
        };
        let (key, items, _) = replace_profiles(source, owner, index, profile, all)?;
        Some(ProfileChange {
            target: self,
            key,
            items,
        })
    }
}

struct ProfileChange {
    target: TrimPlace,
    key: &'static CStr,
    items: json::Owned,
}
impl ProfileChange {
    /// # Safety
    /// The editor owns the same drawing and room graph used to prepare
    /// this change, without any intervening message dispatch.
    unsafe fn install(self, level: &CStr) -> bool {
        let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
        let mut target = match self.target {
            TrimPlace::Row { group, index } => drawing.field(group).into_at(index),
            TrimPlace::EmptyRoom {
                active: Some(index),
                ..
            } => {
                let Some(slot) =
                    (unsafe { bind_room(app().faces.as_ptr(), index, level, &mut drawing) })
                else {
                    return false;
                };
                drawing.field(c"roomTags").into_at(slot)
            }
            TrimPlace::EmptyRoom {
                center,
                active: None,
            } => {
                let mut room = drawing.append_entity(c"roomTags", Some(level));
                room.set_point(c"at", center);
                room
            }
        };
        if target.view().is_null() {
            return false;
        }
        target.replace(self.key, self.items);
        target.unset(c"moldings");
        let owner = target.as_mut_ptr();
        unsafe {
            select_one(owner);
            changed(true);
        }
        true
    }
}

fn replacement_prompt(
    source: MoldingSource,
    place: TrimPlace,
    profile: PlanRef,
    selected: i32,
) -> Option<ChoicePrompt> {
    let item = place.item(source.drawing);
    let owned;
    let list = if place.path() {
        item.field(c"items")
    } else {
        owned = source.room(item);
        owned.view()
    };
    if list.count() == 0 {
        return None;
    }
    let kind = MoldingKind::named(profile.text(c"kind"));
    let mut entries = vec![ListChoice::new(
        c"All profiles of the same type",
        kind.label(),
        0,
        true,
    )];
    for (i, item) in list.children().enumerate() {
        let label = source.profile(item.text(c"profile")).text(c"label");
        let [height, offset] = [c"height", c"vOffset"].map(|key| {
            CString::new(plan_length_text(source.drawing, item.num(key)).as_bytes())
                .unwrap_or_default()
        });
        let hint = bounded_label(
            &[
                MoldingKind::named(item.text(c"type")).label(),
                c", height ",
                &height,
                c", offset ",
                &offset,
            ],
            219,
        );
        entries.push(ListChoice::new(label, &hint, (i + 1) as i32, true));
    }
    Some(ChoicePrompt::new(
        wide_str!("Replace Moldings"),
        entries,
        selected,
        wide_str!("Replace"),
    ))
}

enum ReplaceTarget {
    Path(DrawingRow, ViewMark),
    Room(RoomTarget, i32),
}

impl ReplaceTarget {
    fn capture(drawing: PlanRef, faces: FaceView, place: TrimPlace, room: i32) -> Option<Self> {
        Some(if place.path() {
            Self::Path(
                DrawingRow::capture(drawing, PATHS, place.item(drawing).as_ptr().cast_mut())?,
                ViewMark::capture(),
            )
        } else {
            Self::Room(RoomTarget::capture(drawing, faces, room)?, room)
        })
    }

    /// # Safety
    /// Re-read live room data only on the owning editor thread after
    /// dispatch has completed. No address from the old graph is followed.
    unsafe fn resolve(self, drawing: PlanRef) -> Option<TrimPlace> {
        match self {
            Self::Path(row, view) if view.current() => Some(TrimPlace::Row {
                group: PATHS,
                index: row.locate(drawing)?,
            }),
            Self::Room(target, index) if unsafe { target.current() } => {
                let graph = unsafe { FaceView::from_raw(app().faces.as_ptr()) };
                TrimPlace::room(drawing, graph.room(index)?, Some(index))
            }
            _ => None,
        }
    }
}

/// # Safety
/// The editor owns the active drawing and scene configuration. Hit
/// identities are compared against live rows before any dereference.
#[no_mangle]
pub unsafe extern "C" fn molding_hit(hit: PaintHit) -> bool {
    if !editor_available() || hit.molding < 1 {
        return false;
    }
    let (drawing, library, options) = unsafe {
        (
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(app().tool_options.get()),
        )
    };
    let source = MoldingSource::new(library, drawing);
    let level = drawing.field(c"levels").resolve_child(hit.level);
    let profile = source.profile(options.text(c"profile"));
    if level.is_null() || profile.is_null() {
        return false;
    }
    let Some(place) = TrimPlace::hit(drawing, level, hit) else {
        return false;
    };
    let Some(change) = place.replacement(source, profile, hit.molding - 1, false, false) else {
        return false;
    };
    let level = level.id().to_owned();
    unsafe { change.install(&level) }
}

struct ReplaceChoice {
    target: ReplaceTarget,
    profile: CString,
    prompt: ChoicePrompt,
}

enum Replacement {
    Ready(ProfileChange, CString),
    Choose(ReplaceChoice),
}

fn replacement_at(
    source: MoldingSource,
    faces: FaceView,
    level: PlanRef,
    profile: PlanRef,
    line: *mut Json,
    pos: V,
    choose: bool,
) -> Result<Replacement, &'static [u16]> {
    let no_hit: &[u16] = wide_str!("Click inside a room or on a molding path.");
    if profile.is_null() || level.is_null() {
        return Err(no_hit);
    }
    let room = if line.is_null() {
        faces.room_at(pos)
    } else {
        -1
    };
    let place = if line.is_null() {
        TrimPlace::room(source.drawing, faces.room(room).ok_or(no_hit)?, Some(room))
            .ok_or(no_hit)?
    } else {
        let index = source
            .drawing
            .field(PATHS)
            .child_index(line)
            .ok_or(no_hit)?;
        TrimPlace::Row {
            group: PATHS,
            index,
        }
    };
    if !place.editable(source, true) {
        return Err(wide_str!("Choose a visible, unlocked room or molding."));
    }
    let selected =
        i32::from(place.path() && place.item(source.drawing).field(c"items").count() == 1);
    if choose {
        let target = ReplaceTarget::capture(source.drawing, faces, place, room).ok_or(no_hit)?;
        let prompt = replacement_prompt(source, place, profile, selected)
            .ok_or(wide_str!("This room or path has no moldings.").as_slice())?;
        return Ok(Replacement::Choose(ReplaceChoice {
            target,
            profile: profile.id().to_owned(),
            prompt,
        }));
    }
    let change = place
        .replacement(source, profile, selected - 1, selected == 0, true)
        .ok_or(NO_MATCH)?;
    Ok(Replacement::Ready(change, level.id().to_owned()))
}

const NO_MATCH: &[u16] =
    wide_str!("No matching moldings need replacement. Shift-click to choose a profile.");

/// # Safety
/// Called on the active editor thread. The prompt holds copied choices,
/// never a live room, item, level or profile borrow.
unsafe fn choose_replacement(
    choice: ReplaceChoice,
) -> Result<Option<(ProfileChange, CString)>, &'static [u16]> {
    let selected = unsafe { choice.prompt.show(null_mut()) };
    if selected < 0 || !editor_available() || app().variant.get() != MOLD_REPLACE {
        return Ok(None);
    }
    let (drawing, library, options, level) = unsafe {
        (
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(app().tool_options.get()),
            PlanRef::from_raw(floor_data()),
        )
    };
    let Some(place) = (unsafe { choice.target.resolve(drawing) }) else {
        return Ok(None);
    };
    if !options.is(c"profile", &choice.profile) || level.is_null() {
        return Ok(None);
    }
    let source = MoldingSource::new(library, drawing);
    let profile = source.profile(&choice.profile);
    let change = place
        .replacement(source, profile, selected - 1, selected == 0, true)
        .ok_or(NO_MATCH)?;
    Ok(Some((change, level.id().to_owned())))
}

/// # Safety
/// Run with editor-thread access to the drawing, tools and status control.
#[no_mangle]
pub unsafe extern "C" fn molding_click(pos: V) -> bool {
    if !editor_available() {
        return false;
    }
    if corner_tool() {
        if layer_locked(c"corner-trim".as_ptr().cast_mut()) {
            status();
            return true;
        }
        let (mut drawing, graph) = unsafe {
            (
                PlanEdit::from_raw(plan()),
                FaceView::from_raw(app().faces.as_ptr()),
            )
        };
        let placed = place_trims(
            drawing.reborrow(),
            app().level.get(),
            graph,
            app().variant.get() == TRIM_QUOIN,
            Some(pos),
        );
        if let Some(index) = placed.last {
            let owner = drawing.field(c"cornerTrims").at(index).as_mut_ptr();
            unsafe {
                select_one(owner);
            }
            if placed.count > 0 {
                unsafe {
                    changed(true);
                }
            } else {
                unsafe {
                    redraw();
                }
            }
        } else {
            notice(wide_ptr!("Click near the intersection of two walls."));
        }
        return true;
    }
    if app().variant.get() != MOLD_REPLACE {
        return false;
    }
    let choose = unsafe { keydown(16) };
    let line = unsafe { pick_molding(pos) };
    let next = unsafe {
        let source = MoldingSource::new(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
        );
        let profile = source.profile(PlanRef::from_raw(app().tool_options.get()).text(c"profile"));
        replacement_at(
            source,
            FaceView::from_raw(app().faces.as_ptr()),
            PlanRef::from_raw(floor_data()),
            profile,
            line,
            pos,
            choose,
        )
    };
    let choice = next.and_then(|request| match request {
        Replacement::Ready(change, level) => Ok(Some((change, level))),
        Replacement::Choose(prompt) => unsafe { choose_replacement(prompt) },
    });
    let message = match choice {
        Ok(Some((change, level))) => {
            if unsafe { change.install(&level) } {
                None
            } else {
                Some(NO_MATCH)
            }
        }
        Ok(_) => None,
        Err(message) => Some(message),
    };
    if let Some(message) = message {
        let status = app().status.get();
        if !status.is_null() {
            unsafe {
                SetWindowTextW(status, message.as_ptr().cast_mut());
            }
        }
    }
    true
}

#[no_mangle]
pub unsafe extern "C" fn molding_command(cmd: i32) -> bool {
    if !editor_available() || cmd < TRIM_BOARDS || cmd > MOLD_COVERINGS {
        return false;
    }
    if cmd == MOLD_DEFAULTS {
        molding_default_page(null_mut::<u16>());
    } else if cmd == MOLD_ROOMS || cmd == MOLD_RESET || cmd == MOLD_COVERINGS {
        rooms_dialog(selected_room(), cmd == MOLD_COVERINGS, cmd == MOLD_RESET);
    } else if cmd == MOLD_ROOM_PATH {
        convert_room(selected_room());
    } else if cmd == MOLD_REPORT {
        let mut table = trim_table(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
        );
        if table.view().field(c"rows").count() > 0 {
            show_report(table.as_mut_ptr());
        } else {
            notice(wide_ptr!("No moldings on this plan."));
        }
    } else if cmd == TRIM_BOARDS || cmd == TRIM_QUOINS {
        if layer_locked(c"corner-trim".as_ptr().cast_mut()) {
            return true;
        }
        let placed = place_trims(
            PlanEdit::from_raw(plan()),
            app().level.get(),
            FaceView::from_raw(app().faces.as_ptr()),
            cmd == TRIM_QUOINS,
            None,
        );
        if placed.count > 0 {
            changed(true);
        } else {
            notice(wide_ptr!("No untrimmed exterior corners found."));
        }
    } else if cmd == TRIM_BOARD || cmd == TRIM_QUOIN {
        if app().view.get() != PLAN_VIEW {
            show_view(PLAN_VIEW);
        }
        start_variant(SELECT_TOOL, cmd, null_mut::<Json>());
    } else if cmd == MOLD_REPLACE || cmd == MOLD_LINE || cmd == MOLD_PATH {
        let pr: *mut Json = choose_profile();
        if !pr.is_null() {
            let options: *mut Json = node(OBJECT);
            setstr(options, c"profile".as_ptr().cast_mut(), id(pr));
            if cmd == MOLD_PATH {
                start_variant(RECT_TOOL, cmd, options);
            } else {
                start_variant(
                    if cmd == MOLD_LINE {
                        LINE_TOOL
                    } else {
                        SELECT_TOOL
                    },
                    cmd,
                    options,
                );
            }
        }
    }
    return true;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_break_across_the_first_edge_preserves_the_run_order() {
        let mut r = Runs::default();
        let n = v(0., 1.);
        for (a, b) in [(2., 4.), (8., 10.), (0., 2.)] {
            r.push(v(a, 0.), v(b, 0.), n);
        }
        assert_eq!(r.length, 6.);
        let paths = r.paths();
        assert_eq!(paths.len(), 2);
        assert!(!paths[0].1 && !paths[1].1);
        assert_eq!(
            paths[0].0.iter().map(|p| p.x).collect::<Vec<_>>(),
            [8., 10.]
        );
        assert_eq!(
            paths[1].0.iter().map(|p| p.x).collect::<Vec<_>>(),
            [0., 2., 4.]
        );
        assert!(Runs::default().paths().is_empty());
    }

    #[test]
    fn custom_runs_skip_only_valid_edge_numbers_and_join_the_last_corner() {
        let mut line=json::Owned::from_bytes(br#"{"closed":true,"pts":[{"x":0,"y":0},{"x":3,"y":0},{"x":3,"y":4}],"skip":[-1,1,1,1.5,"2",3,null]}"#).unwrap();
        let r = Runs::custom(line.view());
        assert_eq!(r.length, 8.);
        assert_eq!(r.pieces.len(), 2);
        assert_eq!(r.pieces[0].n.y, 1.);
        line.edit().unset(c"skip");
        line.edit().set_flag(c"flip", true);
        let r = Runs::custom(line.view());
        assert_eq!(r.length, 12.);
        assert_eq!(r.pieces[0].n.y, -1.);
        let p = r.paths();
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].0.len(), 3);
        assert!(p[0].1);
    }

    #[test]
    fn stale_wall_identities_are_ignored_after_a_plan_change() {
        let original = json::Owned::from_bytes(
            br#"{"walls":[
            {"levelId":"L","a":{},"b":{"x":200},"height":96,"thickness":6},
            {"levelId":"L","a":{"x":200},"b":{"x":200,"y":100},"height":96,"thickness":6},
            {"levelId":"L","a":{"x":200,"y":100},"b":{"y":100},"height":96,"thickness":6},
            {"levelId":"L","a":{"y":100},"b":{},"height":96,"thickness":6}
        ]}"#,
        )
        .unwrap();
        let faces = DetectedFaces::new(original.view(), c"L");
        let make = |p| TrimFloor::new(PlanRef::empty(), p, c"L", FaceView::detected(&faces), true);
        let floor = make(original.view());
        assert_eq!(floor.room_runs(0, 0., 4.).length, 576.);
        assert!(floor.room_runs(-1, 0., 4.).pieces.is_empty());
        assert!(floor.room_runs(1, 0., 4.).pieces.is_empty());
        let other = json::Owned::empty_object();
        let stale = make(other.view());
        assert!(stale.room_runs(0, 0., 4.).pieces.is_empty());
        let level = json::Owned::from_bytes(br#"{"id":"L","height":96}"#).unwrap();
        assert!(RoomPaths::prepare(
            MoldingSource::new(PlanRef::empty(), other.view()),
            level.view(),
            FaceView::detected(&faces),
            0,
            12.,
            -1
        )
        .is_none());
        let built = RoomPaths::prepare(
            MoldingSource::new(PlanRef::empty(), original.view()),
            level.view(),
            FaceView::detected(&faces),
            0,
            12.,
            -1,
        )
        .unwrap();
        assert_eq!(built.paths.view().count(), 1);
        assert!(built.paths.view().at(0).flag(c"closed"));
        assert!(original.view().field(PATHS).is_null());
    }

    #[test]
    fn drawing_a_path_checks_storage_locks_and_finite_coordinates() {
        let mut plan =
            json::Owned::from_bytes(br#"{"levels":[{"id":"L"}],"moldingPolylines":"bad"}"#)
                .unwrap();
        let draw = |plan: &mut json::Owned, q: V| {
            draw_path(
                plan.edit(),
                PlanRef::empty(),
                PlanRef::empty(),
                0,
                v(0., 0.),
                q,
                true,
            )
        };
        let before = plan.view().stamp(0);
        assert!(draw(&mut plan, v(4., 4.)).is_none());
        assert_eq!(plan.view().stamp(0), before);
        plan.edit().unset(PATHS);
        plan.edit().replace_object(c"layerLocks");
        plan.edit().field(c"layerLocks").set_flag(c"moldings", true);
        assert!(draw(&mut plan, v(4., 4.)).is_none());
        plan.edit().unset(c"layerLocks");
        assert!(draw(&mut plan, v(f64::NAN, 4.)).is_none());
        assert!(draw(&mut plan, v(4., 0.5)).is_none());
        assert_eq!(draw(&mut plan, v(4., 4.)), Some(0));
        let path = plan.view().field(PATHS).at(0);
        assert_eq!(path.field(c"pts").count(), 4);
        assert!(path.flag(c"closed"));
        assert_eq!(path.field(c"items").count(), 1);
    }

    #[test]
    fn run_limit_excludes_tiny_segments_and_extra_lengths() {
        let mut runs = Runs::default();
        runs.push(v(0., 0.), v(0., 0.0005), v(1., 0.));
        for _ in 0..MAX_RUN_PARTS + 2 {
            runs.push(v(0., 0.), v(1., 0.), v(0., 1.));
        }
        assert_eq!(runs.length, MAX_RUN_PARTS as f64);
        assert_eq!(runs.pieces.len(), MAX_RUN_PARTS);
    }

    #[test]
    fn concave_caps_end_without_reading_a_removed_corner() {
        let outline = [
            v(0., 0.),
            v(4., 0.),
            v(4., 2.),
            v(2., 2.),
            v(2., 4.),
            v(0., 4.),
        ];
        let triangles = cap_triangles(&outline);
        assert_eq!(triangles.len(), 4);
        let area: f64 = triangles
            .iter()
            .map(|[a, b, c]| cross(sub(*b, *a), sub(*c, *a)) * 0.5)
            .sum();
        assert_eq!(area, 12.);
        assert!(cap_triangles(&[v(1., 1.); 64]).is_empty());
        assert!(cap_triangles(&[]).is_empty());
    }

    #[test]
    fn triangle_sink_can_measure_another_course_without_disturbing_the_scene() {
        struct Probe {
            scene: *const Scene,
            seen: usize,
            changed: bool,
            inner: f64,
        }
        unsafe extern "C" fn inspect(ctx: *mut c_void, _: V3, _: V3, _: V3, _: u32) {
            // SAFETY: the test supplies this context for the synchronous
            // pass. The nested measurement has no sink or material book.
            let probe = unsafe { &mut *ctx.cast::<Probe>() };
            let mut nested = unsafe { *probe.scene };
            probe.changed |= nested.molding != 42;
            probe.seen += 1;
            if probe.seen == 1 {
                nested.triangle = Triangle::default();
                nested.book = null_mut();
                nested.user = null_mut();
                let path = unsafe { PlanRef::from_raw(nested.plan) }
                    .field(c"moldingPolylines")
                    .at(1);
                let item = path.field(c"items").at(0);
                probe.inner = unsafe {
                    molding_run(
                        &raw mut nested,
                        item.as_ptr().cast_mut(),
                        0,
                        path.as_ptr().cast_mut(),
                    )
                };
            }
        }

        let mut library=json::Owned::from_bytes(br#"{"trim":{"profiles":[{"id":"square","size":2,"depth":1,"pts":[{},{"x":1},{"x":1,"y":2},{"y":2}]}]}}"#).unwrap();
        let mut drawing = json::Owned::from_bytes(
            br#"{"moldingPolylines":[
            {"id":"first","pts":[{},{"x":11}],"items":[{},{"profile":"square"}]},
            {"id":"second","pts":[{},{"x":3,"y":4}],"items":[{"profile":"square"}]}
        ]}"#,
        )
        .unwrap();
        let mut book = SceneBook::default();
        let mut probe = Probe {
            scene: std::ptr::null(),
            seen: 0,
            changed: false,
            inner: 0.,
        };
        let mut scene = Scene {
            lib: Library {
                data: library.as_mut_ptr(),
                ..Default::default()
            },
            plan: drawing.as_mut_ptr(),
            room: -1,
            molding: 42,
            book: book.as_mut_ptr(),
            triangle: Triangle::new(inspect),
            user: (&raw mut probe).cast(),
            ..Default::default()
        };
        let path = drawing.view().field(c"moldingPolylines").at(0);
        let item = path.field(c"items").at(1);
        let ptr = &raw mut scene;
        probe.scene = ptr;
        // SAFETY: drawing, library, book and context outlive the pass, and
        // both items are read through their own drawing.
        let length =
            unsafe { molding_run(ptr, item.as_ptr().cast_mut(), 1, path.as_ptr().cast_mut()) };
        assert_eq!(length, 11.);
        assert_eq!(probe.inner, 5.);
        assert_eq!(probe.seen, 12);
        assert!(!probe.changed);
        assert_eq!(scene.molding, 42);
        let finishes = book.table().finishes;
        assert_eq!(finishes.len(), 1);
        assert_eq!(finishes[0].owner, path.as_ptr().cast_mut());
        assert_eq!(finishes[0].molding, 2);
        assert_eq!(fixed_cstr(&finishes[0].slot), c"molding-1");
    }

    #[test]
    fn trim_orders_count_each_path_once_and_share_rounding() {
        let lib=json::Owned::from_bytes(br#"{"trim":{"profiles":[{"id":"stock","label":"Stock","size":2,"unitCost":1.25,"pts":[{},{"x":1},{"y":2}]}]}}"#).unwrap();
        let plan=json::Owned::from_bytes(br#"{"levels":[{"id":"A"},{"id":"B"}],"moldingPolylines":[
            {"id":"one","levelId":"A","pts":[{},{"x":10}],"items":[{"profile":"stock"},{"profile":"stock"}]},
            {"id":"two","levelId":"B","pts":[{},{"x":10}],"items":[{"profile":"stock"},{"profile":"missing"}]}
        ]}"#).unwrap();
        let scope = json::Owned::from_bytes(br#"{"refs":[{"id":"one"}]}"#).unwrap();
        let all = trim_orders(lib.view(), plan.view(), None, PlanRef::empty());
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].label.as_c_str(), c"Base Molding   Stock   2 in");
        assert_eq!(all[0].length, 30.);
        assert_eq!(all[0].rooms, 2);
        assert_eq!(all[0].order(), 3.);
        assert_eq!(all[0].cost(), 3.75);
        let sel = trim_orders(lib.view(), plan.view(), None, scope.view());
        assert_eq!(sel[0].length, 20.);
        assert_eq!(sel[0].rooms, 1);
        assert_eq!(sel[0].quantity(&all), 2.);
        assert!(trim_orders(lib.view(), plan.view(), Some(c"B"), scope.view()).is_empty());
        let mut first = TrimOrder::new(all[0].kind, all[0].profile, 2., all[0].key.clone());
        first.length = 1.;
        assert_eq!(first.order(), 1.);
        assert_eq!(first.quantity(&all), 0.);
    }
}
