use crate::*;
use std::ffi::CStr;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Space {
    Skip,
    Porch,
    Garage,
    Kitchen,
    Bath,
    Laundry,
    Closet,
    Hall,
    Dining,
    Bed,
    Living,
    Utility,
    General,
}

impl Space {
    fn wet(self) -> bool {
        matches!(
            self,
            Self::Bath | Self::Laundry | Self::Garage | Self::Utility
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fixture {
    Base,
    Sink,
    Tall,
    Fridge,
    Range,
    Dryer,
    Washer,
}

fn words(s: &CStr, keys: &[u8]) -> bool {
    keys.split(|&b| b == b'|')
        .filter(|word| !word.is_empty())
        .any(|word| {
            s.to_bytes()
                .windows(word.len())
                .any(|w| w.eq_ignore_ascii_case(word))
        })
}

fn usage(profiles: RoomProfiles<'_>, tag: PlanRef<'_>) -> Space {
    match profiles.kind(tag).to_bytes() {
        b"exterior" | b"open-below" | b"attic" => return Space::Skip,
        b"porch" => return Space::Porch,
        b"garage" => return Space::Garage,
        _ => {}
    }
    let choices: &[(Space, &[u8])] = &[
        (Space::Kitchen, b"kitchen"),
        (Space::Bath, b"bath|powder|toilet|shower|wc"),
        (Space::Laundry, b"laundry"),
        (Space::Closet, b"closet|pantry|wic|storage"),
        (Space::Hall, b"hall|corridor|foyer|entry|vestibule"),
        (Space::Dining, b"dining|nook|breakfast"),
        (Space::Bed, b"bed|primary|master|guest|nursery"),
        (Space::Living, b"living|family|great|den|media|rec|lounge"),
        (Space::Utility, b"utility|mechanical|furnace"),
    ];
    let name = profiles.room_name(tag);
    let key = tag.text(c"type");
    choices
        .iter()
        .find(|(_, keys)| words(key, keys) || words(name, keys))
        .map_or(Space::General, |&(space, _)| space)
}

fn fixture_kind(lib: PlanRef<'_>, row: PlanRef<'_>) -> Option<Fixture> {
    if row.num(c"elevation") > 8. {
        return None;
    }
    let key = row.text(c"catalogId");
    if words(key, b"fridge|refrigerator|freezer") {
        return Some(Fixture::Fridge);
    }
    if words(key, b"hood|microwave|dishwasher") {
        return None;
    }
    if cabinet_spec(lib, row).is_null() {
        return if words(key, b"-range|-oven") && !words(key, b"wood-stove") {
            Some(Fixture::Range)
        } else if words(key, b"dryer") {
            Some(Fixture::Dryer)
        } else if words(key, b"washer|washing-machine") {
            Some(Fixture::Washer)
        } else {
            None
        };
    }
    let h = row.num(c"height");
    if h > 60. {
        return Some(Fixture::Tall);
    }
    if !(24. ..=44.).contains(&h) {
        return None;
    }
    let sink = row.field(c"props").text(c"sink");
    Some(
        if words(key, b"sink|vanity") || (!sink.is_empty() && sink != c"none") {
            Fixture::Sink
        } else {
            Fixture::Base
        },
    )
}

fn valid_host(w: PlanRef<'_>) -> bool {
    !matches!(
        w.text(c"kind").to_bytes(),
        b"divider" | b"railing" | b"deck-railing" | b"slab-footing"
    )
}

/// Read the floor and all its candidate mounts from the same drawing.
/// Drafts own their fields, so no graph or row needs to survive insertion.
#[derive(Clone, Copy)]
struct DeviceSite<'a> {
    lib: PlanRef<'a>,
    drawing: PlanRef<'a>,
    level: PlanRef<'a>,
    cfg: PlanRef<'a>,
    faces: FaceView<'a>,
    rotation: f64,
}

#[derive(Clone, Copy, Default)]
struct Mount<'a> {
    wall: PlanRef<'a>,
    cab: PlanRef<'a>,
    point: V,
    n: V,
    distance: f64,
    x: f64,
    room: i32,
    exterior: bool,
}

impl Mount<'_> {
    fn side(self) -> f64 {
        if cross(self.wall.direction(), self.n) < 0. {
            -1.
        } else {
            1.
        }
    }
}

impl<'a> DeviceSite<'a> {
    fn new(
        lib: PlanRef<'a>,
        drawing: PlanRef<'a>,
        level: PlanRef<'a>,
        faces: FaceView<'a>,
        rotation: f64,
    ) -> Self {
        Self {
            lib,
            drawing,
            level,
            cfg: drawing.settings().field(c"electrical"),
            faces,
            rotation,
        }
    }

    fn lookup(self) -> SurfaceLookup<'a> {
        SurfaceLookup {
            library: self.lib,
            loaded: self.lib,
            plan: self.drawing,
        }
    }

    fn profiles(self) -> RoomProfiles<'a> {
        RoomProfiles::new(self.lib, self.lib, self.drawing)
    }

    fn tag(self, i: i32) -> PlanRef<'a> {
        self.faces
            .room(i)
            .map(|r| self.drawing.field(c"roomTags").resolve_child(r.tag))
            .unwrap_or_default()
    }

    fn slot(self, key: &CStr) -> PlanRef<'a> {
        socket_profile(self.lib, self.cfg, key)
    }

    fn catalog(self, key: &CStr) -> PlanRef<'a> {
        self.lib.field(c"items").field(key)
    }

    fn objects(self) -> impl Iterator<Item = PlanRef<'a>> {
        self.drawing
            .field(c"objects")
            .children()
            .filter(move |obj| obj.is(c"levelId", self.level.id()))
    }

    fn mount_near(self, p: V, radius: f64) -> Mount<'a> {
        let mut best = Mount {
            distance: radius,
            room: -1,
            ..Mount::default()
        };
        for wall in self.drawing.field(c"walls").children() {
            if !wall.is(c"levelId", self.level.id()) || !valid_host(wall) {
                continue;
            }
            let u = unit(wall.direction());
            let delta = sub(p, wall.point(c"a"));
            let x = dot(delta, u);
            let len = length(wall.direction());
            if x <= 0. || x >= len || len < 2. {
                continue;
            }
            let h = wall.num(c"thickness") * 0.5;
            let d = cross(u, delta);
            let gap = fabs(d) - h;
            if gap > best.distance {
                continue;
            }
            let x = clamp(round(x), 1., len - 1.);
            let n = mul(perp(u), if d < 0. { -1. } else { 1. });
            let point = add(wall.along(x), mul(n, h));
            let room = self.faces.room_at(add(point, mul(n, 6.)));
            let exterior = room < 0
                || matches!(
                    self.profiles().kind(self.tag(room)).to_bytes(),
                    b"exterior" | b"porch"
                );
            best = Mount {
                wall,
                point,
                n,
                distance: gap,
                x,
                room,
                exterior,
                ..Mount::default()
            };
        }
        best
    }

    fn counter_at(self, m: Mount<'_>) -> PlanRef<'a> {
        self.objects()
            .find(|&o| {
                if !matches!(
                    fixture_kind(self.lib, o),
                    Some(Fixture::Base | Fixture::Sink)
                ) {
                    return false;
                }
                let c = cabinet_dimensions(self.lookup(), o);
                let r = sub(m.point, sub(c.center, mul(c.d, c.depth * 0.5)));
                dot(c.d, m.n) > 0.9 && fabs(dot(r, c.d)) <= 4. && fabs(dot(r, c.u)) <= c.width * 0.5
            })
            .unwrap_or_default()
    }

    fn cabinet_side(self, p: V) -> Mount<'a> {
        let mut best = Mount {
            distance: 8.,
            ..Mount::default()
        };
        for cab in self
            .objects()
            .filter(|&o| !cabinet_spec(self.lib, o).is_null())
        {
            let c = cabinet_dimensions(self.lookup(), cab);
            for (n, width, depth) in [
                (c.u, c.depth, c.width),
                (mul(c.u, -1.), c.depth, c.width),
                (mul(c.d, -1.), c.width, c.depth),
            ] {
                let u = perp(n);
                let half = width * 0.5;
                let mid = add(c.center, mul(n, depth * 0.5));
                let d = sub(p, mid);
                let out = dot(d, n);
                if out < -1. || out > best.distance || fabs(dot(d, u)) > half || half < 3. {
                    continue;
                }
                let point = add(mid, mul(u, clamp(dot(d, u), 3. - half, half - 3.)));
                let probe = add(point, mul(n, 0.75));
                if !self.mount_near(probe, 1.5).wall.is_null() {
                    continue;
                }
                let blocked = self.objects().any(|other| {
                    if other.same_node(cab) || cabinet_spec(self.lib, other).is_null() {
                        return false;
                    }
                    let a = cabinet_dimensions(self.lookup(), other);
                    fabs(dot(sub(probe, a.center), a.u)) < a.width * 0.5
                        && fabs(dot(sub(probe, a.center), a.d)) < a.depth * 0.5
                });
                if !blocked {
                    best = Mount {
                        cab,
                        point,
                        n,
                        distance: out,
                        ..Mount::default()
                    };
                }
            }
        }
        best
    }

    fn conflict(self, m: Mount<'_>, item: PlanRef<'_>, center: f64) -> bool {
        self.drawing.field(c"openings").children().any(|o| {
            if !o.is(c"wallId", m.wall.id())
                || fabs(m.x - o.num(c"offset")) >= (item.num(c"width") + o.num(c"width")) * 0.5 + 1.
            {
                return false;
            }
            let h = item.num(c"height") * 0.5;
            !o.is(c"kind", c"window")
                || (center + h > o.num(c"sill") - 0.5
                    && center - h < o.num(c"sill") + o.num(c"height") + 0.5)
        })
    }

    fn drag(self, item: PlanRef<'_>, pos: V) -> Option<WallMount> {
        if !catalog_definition(self.lib, item)
            .field(c"electrical")
            .is(c"mount", c"wall")
        {
            return None;
        }
        let m = self.mount_near(pos, 36.);
        if m.wall.is_null()
            || self.conflict(m, item, item.num(c"elevation") + item.num(c"height") * 0.5)
        {
            return None;
        }
        Some(WallMount::read(item, m.wall, m.side(), m.x))
    }

    fn place(
        self,
        item: PlanRef<'_>,
        slot: Option<&CStr>,
        pos: V,
        rotation: f64,
        preview: bool,
    ) -> Option<json::Owned> {
        if item.is_null()
            || self.level.is_null()
            || self.drawing.field(c"layerLocks").flag(item.text(c"layer"))
        {
            return None;
        }
        let mut draft = if preview {
            // Electrical previews use the catalog elevation even on a wall.
            let mut draft = json::Owned::empty_object();
            let mut row = draft.edit();
            row.set_text(c"catalogId", item.id());
            row.set_text(c"levelId", self.level.id());
            row.set_xy(pos);
            row.set_number(c"rotation", rotation);
            for key in [c"width", c"depth", c"height", c"elevation"] {
                row.set_number(key, item.num(key));
            }
            if let Some(props) = item.field(c"defaultProps").duplicate() {
                row.replace(c"props", props);
            }
            draft
        } else {
            catalog_object(self.drawing, self.level, item, pos, rotation, false)?
        };
        if let Some(key) = slot {
            apply_device_defaults(draft.edit(), self.cfg, key);
        }
        Some(draft)
    }

    fn ceiling(self, q: V) -> f64 {
        let index = self.faces.room_at(q);
        let h = self.level.num(c"height");
        if index < 0 {
            return h;
        }
        let tag = self.tag(index);
        let spec = tag.field(c"ceiling");
        if spec.is(c"type", c"vaulted") || spec.is(c"type", c"cathedral") {
            return room_heights(self.lookup(), self.level, self.faces, q).clearance();
        }
        low_ceiling(self.drawing, self.faces, index, h) - floor_adjustment(tag)
    }

    fn offset(self, q: V) -> f64 {
        let index = self.faces.room_at(q);
        if index < 0 {
            return 0.;
        }
        room_base_offset(self.lib, self.drawing, self.level, self.tag(index))
    }

    fn free(
        self,
        item: PlanRef<'_>,
        slot: Option<&CStr>,
        q: V,
        rotation: f64,
        preview: bool,
    ) -> Option<json::Owned> {
        let mut draft = self.place(item, slot, q, rotation, preview)?;
        let height = draft.view().num(c"height");
        if item.is(c"id", c"el-added-light") {
            draft.edit().set_number(
                c"elevation",
                fmax(0., fmax(12., self.ceiling(q) - 12.) - height * 0.5),
            );
        } else if item.is(c"mount", c"ceiling") {
            draft
                .edit()
                .set_number(c"elevation", fmax(0., self.ceiling(q) - height));
        }
        Some(draft)
    }

    fn mounted(
        self,
        item: PlanRef<'_>,
        slot: Option<&CStr>,
        m: Mount<'_>,
        center: f64,
        preview: bool,
    ) -> Option<json::Owned> {
        if item.is_null() || (!m.wall.is_null() && self.conflict(m, item, center)) {
            return None;
        }
        let pos = add(m.point, mul(m.n, item.num(c"depth") * 0.5));
        let mut draft = self.place(item, slot, pos, atan2(-m.n.x, m.n.y), preview)?;
        if !m.wall.is_null() {
            mount_device(draft.edit(), m.wall, m.side(), m.x);
        }
        let h = draft.view().num(c"height") * 0.5;
        draft.edit().set_number(c"elevation", fmax(0., center - h));
        Some(draft)
    }

    fn device(
        self,
        q: V,
        cmd: i32,
        item: PlanRef<'_>,
        preview: bool,
        hit: Option<f64>,
    ) -> Option<json::Owned> {
        let specific = !(EL_OUTLET..=EL_ADD_LIGHT).contains(&cmd);
        if cmd == EL_ADD_LIGHT || (specific && !item.is(c"mount", c"wall")) {
            return self.free(item, None, q, self.rotation, preview);
        }
        let light = cmd == EL_LIGHT;
        let switch = cmd == EL_SWITCH;
        let radius = if hit.is_some() {
            6.
        } else if light {
            8.
        } else {
            14.
        };
        let mut m = self.mount_near(q, radius);
        if m.wall.is_null() && !light && !specific {
            m = self.cabinet_side(q);
        }
        if m.wall.is_null() && m.cab.is_null() {
            if specific {
                return self.free(item, None, q, self.rotation, preview);
            }
            if switch || hit.is_some() {
                return None;
            }
            let room = self.faces.room_at(q);
            let outside = room < 0 || self.profiles().kind(self.tag(room)) == c"exterior";
            let key = if light {
                if outside {
                    c"lightPath"
                } else {
                    c"lightCeiling"
                }
            } else if outside {
                return None;
            } else if cmd == EL_OUTLET && usage(self.profiles(), self.tag(room)) == Space::Garage {
                return self.free(
                    self.catalog(c"el-outlet-ceiling"),
                    None,
                    q,
                    self.rotation,
                    preview,
                );
            } else {
                c"outletFloor"
            };
            return self.free(self.slot(key), Some(key), q, self.rotation, preview);
        }
        let cab = if m.wall.is_null() {
            PlanRef::empty()
        } else {
            self.counter_at(m)
        };
        let space = if !m.wall.is_null() && m.room >= 0 {
            usage(self.profiles(), self.tag(m.room))
        } else {
            Space::General
        };
        let counter = !cab.is_null() && fixture_kind(self.lib, cab) != Some(Fixture::Sink);
        let slot = if specific {
            None
        } else {
            Some(match cmd {
                EL_SWITCH if m.exterior => c"switchExterior",
                EL_SWITCH => c"switch",
                EL_LIGHT if m.exterior => c"lightExterior",
                EL_LIGHT => c"lightWall",
                EL_220 => c"outlet220",
                _ if m.exterior => c"outletExterior",
                _ if counter || cmd == EL_GFCI || space.wet() => c"outletGfci",
                _ => c"outlet110",
            })
        };
        let item = slot.map_or(item, |key| self.slot(key));
        if item.is_null() {
            return None;
        }
        let h = item.num(c"height") * 0.5;
        let mut center = item
            .field(c"electrical")
            .number(c"center", item.num(c"elevation") + h);
        let click = hit.map(|z| z - self.level.num(c"elevation") - self.offset(q));
        let defaults = self.cfg.option(c"useDefaultHeights", true);
        if !m.cab.is_null() {
            let z = m.cab.num(c"elevation");
            let lo = z + h + 0.5;
            let hi = z + m.cab.num(c"height") - h - 0.5;
            center = z + if defaults {
                self.cfg.number(c"cabinetSide", 32.)
            } else {
                center
            };
            if let Some(height) = click.filter(|&height| fabs(height - center) > 8.) {
                center = height;
            }
            center = if hi < lo {
                (hi + lo) * 0.5
            } else {
                clamp(center, lo, hi)
            };
        } else {
            if !specific && !light && defaults {
                center = if counter {
                    let c = cabinet_dimensions(self.lookup(), cab);
                    c.z + c.height + c.thick + self.cfg.number(c"aboveCabinet", 6.)
                } else if switch {
                    self.cfg.number(c"switchHeight", 48.)
                } else if space == Space::Garage && cmd == EL_OUTLET {
                    self.cfg.number(c"garageHeight", 48.)
                } else {
                    self.cfg.number(c"outletHeight", 14.)
                };
            }
            if let Some(height) = click.filter(|&height| fabs(height - center) > 8.) {
                center = fmax(h + 0.5, height);
            }
        }
        self.mounted(item, slot, m, center, preview)
    }
}

fn surface_device(
    lib: PlanRef<'_>,
    drawing: PlanRef<'_>,
    hit: &PaintHit,
    cmd: i32,
    rotation: f64,
) -> Option<json::Owned> {
    if !(EL_OUTLET..=EL_ADD_LIGHT).contains(&cmd) {
        return None;
    }
    let levels = drawing.field(c"levels");
    let mut level = levels.resolve_child(hit.level);
    if level.is_null() {
        return None;
    }
    let ceiling = hit.normal.y < -0.6;
    let floor = hit.normal.y > 0.6;
    if ceiling || floor {
        let mut best = f64::NEG_INFINITY;
        let top = hit.elevation + if ceiling { -1. } else { 1. };
        for l in levels.children() {
            let z = l.num(c"elevation");
            if z > best && z <= top {
                best = z;
                level = l;
            }
        }
    }
    let graph = DetectedFaces::new(drawing, level.id());
    let site = DeviceSite::new(lib, drawing, level, FaceView::detected(&graph), rotation);
    let n = v(hit.normal.x, hit.normal.z);
    let q = hit.at;
    if cmd == EL_ADD_LIGHT {
        let q = add(q, mul(n, 12.));
        let mut draft = site.free(site.catalog(c"el-added-light"), None, q, 0., false)?;
        let z = hit.elevation + hit.normal.y * 12.
            - level.num(c"elevation")
            - site.offset(q)
            - draft.view().num(c"height") * 0.5;
        draft.edit().set_number(c"elevation", fmax(0., z));
        return Some(draft);
    }
    if ceiling || floor {
        let i = site.faces.room_at(q);
        let inside = i >= 0 && site.profiles().kind(site.tag(i)) != c"exterior";
        let key = if cmd == EL_LIGHT {
            if inside {
                c"lightCeiling"
            } else {
                c"lightPath"
            }
        } else if cmd == EL_OUTLET && ceiling {
            return site.free(site.catalog(c"el-outlet-ceiling"), None, q, 0., false);
        } else if floor && inside && cmd != EL_SWITCH {
            c"outletFloor"
        } else {
            return None;
        };
        return site.free(site.slot(key), Some(key), q, 0., false);
    }
    site.device(
        add(q, mul(unit(n), 2.)),
        cmd,
        PlanRef::empty(),
        false,
        Some(hit.elevation),
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Barrier {
    Glazing,
    Doorway,
    Obstacle,
    Fixture(Fixture),
}

#[derive(Clone, Copy)]
struct Mark<'a> {
    lo: f64,
    hi: f64,
    z: f64,
    kind: Barrier,
    source: PlanRef<'a>,
}

struct Edge<'a> {
    wall: PlanRef<'a>,
    a: V,
    u: V,
    n: V,
    len: f64,
    marks: Vec<Mark<'a>>,
}

#[derive(Clone, Copy)]
struct Piece {
    edge: usize,
    lo: f64,
    hi: f64,
}

impl Piece {
    fn connects(self, next: Self, edges: &[Edge<'_>]) -> bool {
        self.hi >= edges[self.edge].len - 0.5
            && next.lo <= 0.5
            && next.edge == (self.edge + 1) % edges.len()
    }
}

impl<'a> Edge<'a> {
    fn new(wall: PlanRef<'a>, a: V, b: V) -> Self {
        let u = unit(sub(b, a));
        Self {
            wall,
            a,
            u,
            n: perp(u),
            len: dist(a, b),
            marks: Vec::new(),
        }
    }

    fn mark(&mut self, lo: f64, hi: f64, z: f64, kind: Barrier, source: PlanRef<'a>) {
        if hi < 0. || lo > self.len || hi - lo < 0.01 || self.marks.len() >= 32768 {
            return;
        }
        self.marks.push(Mark {
            lo,
            hi,
            z,
            kind,
            source,
        });
    }

    fn position(&self, s: f64) -> V {
        add(self.a, mul(self.u, s))
    }

    fn obstacles(&mut self, site: DeviceSite<'a>, span: &Stretch) {
        let lo = dist(self.wall.point(c"a"), span.a);
        let hi = dist(self.wall.point(c"a"), span.b);
        for o in site.drawing.field(c"openings").children() {
            let off = o.num(c"offset");
            if !o.is(c"wallId", self.wall.id()) || off < lo - 0.5 || off > hi + 0.5 {
                continue;
            }
            let center = dot(sub(self.wall.along(off), self.a), self.u);
            let half = o.num(c"width") * 0.5;
            let sill = o.num(c"sill");
            let kind = if !o.is(c"kind", c"window") {
                Barrier::Doorway
            } else if sill < 18. {
                Barrier::Obstacle
            } else {
                Barrier::Glazing
            };
            self.mark(center - half, center + half, sill, kind, o);
        }
        for o in site.objects() {
            let Some(kind) = fixture_kind(site.lib, o) else {
                continue;
            };
            let c = cabinet_dimensions(site.lookup(), o);
            let d = sub(c.center, self.a);
            let offset = dot(d, self.n);
            let x = dot(c.u, self.n);
            if fabs(x) >= 0.95 {
                let side = sub(d, mul(c.u, if x > 0. { 1. } else { -1. } * c.width * 0.5));
                if (-1. ..=4.).contains(&dot(side, self.n)) {
                    let mid = dot(side, self.u);
                    self.mark(
                        mid - c.depth * 0.5,
                        mid + c.depth * 0.5,
                        0.,
                        Barrier::Obstacle,
                        o,
                    );
                }
            }
            if fabs(dot(c.u, self.u)) < 0.95
                || dot(c.d, self.n) < 0.9
                || fabs(offset - dot(c.d, self.n) * c.depth * 0.5) > 4.
            {
                continue;
            }
            let mid = dot(d, self.u) - dot(c.d, self.u) * c.depth * 0.5;
            let x0 = fmax(0., mid - c.width * 0.5);
            let x1 = fmin(self.len, mid + c.width * 0.5);
            if x1 - x0 >= 1. {
                self.mark(x0, x1, c.z + c.height + c.thick, Barrier::Fixture(kind), o);
            }
        }
        crt_sort(&mut self.marks, |a, b| compare_measure(a.lo, b.lo));
    }

    fn usable(&self, edge: usize, pieces: &mut Vec<Piece>) {
        let mut append = |lo: f64, hi: f64| {
            if hi - lo > 0.5 && pieces.len() < 65536 {
                pieces.push(Piece { edge, lo, hi });
            }
        };
        let mut start = 0.;
        for m in &self.marks {
            if m.kind == Barrier::Glazing {
                continue;
            }
            append(start, fmin(m.lo, self.len));
            start = fmax(start, m.hi);
        }
        append(start, self.len);
    }

    fn clear_glass(&self, mut s: f64, mut height: f64, lo: f64, hi: f64) -> (f64, f64) {
        for m in &self.marks {
            if m.kind != Barrier::Glazing || m.z >= height + 3.5 || s < m.lo - 3.5 || s > m.hi + 3.5
            {
                continue;
            }
            let a = m.lo - 4.5;
            let b = m.hi + 4.5;
            if a >= lo && a <= hi && (b > hi || fabs(a - s) <= fabs(b - s)) {
                s = a;
            } else if b <= hi && b >= lo {
                s = b;
            } else {
                height = fmax(8.5, m.z - 4.5);
            }
        }
        (s, height)
    }
}

/// The batch is detached. Connections use indexes into the batch, never
/// addresses that might be invalidated as either collection grows.
#[derive(Default)]
struct DeviceBatch {
    items: Vec<json::Owned>,
    wires: Vec<(usize, usize)>,
}

impl DeviceBatch {
    fn full(&self) -> bool {
        self.items.len() >= 4096
    }

    fn push(&mut self, draft: Option<json::Owned>) -> Option<usize> {
        if self.full() {
            return None;
        }
        let index = self.items.len();
        self.items.push(draft?);
        Some(index)
    }

    fn install(self, lib: PlanRef<'_>, mut drawing: PlanEdit<'_>) -> i32 {
        if self.items.is_empty() {
            return 0;
        }
        drawing.default_array(c"objects");
        let mut objects = drawing.field(c"objects");
        let before = objects.view().count();
        let mut added = 0;
        for draft in self.items {
            if !objects.append_owned(draft) {
                break;
            }
            added += 1;
        }
        for (a, b) in self.wires {
            if a < added && b < added {
                add_connection(
                    lib,
                    drawing.reborrow(),
                    before + a as i32,
                    before + b as i32,
                );
            }
        }
        added as i32
    }
}

impl<'a> DeviceSite<'a> {
    fn perimeter(self, index: i32) -> Option<(Vec<Edge<'a>>, Vec<Piece>)> {
        let corners = self.faces.corners(index);
        let sides = self.faces.boundary_edges(index);
        if corners.len() < 3 || corners.len() != sides.len() {
            return None;
        }
        let first = corners
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| {
                compare_measure(round(a.x * 100.), round(b.x * 100.))
                    .then_with(|| compare_measure(a.y, b.y))
            })?
            .0;
        let mut edges = Vec::with_capacity(corners.len());
        let mut pieces = Vec::new();
        let walls = self.drawing.field(c"walls");
        for k in 0..corners.len() {
            let i = (first + k) % corners.len();
            let span = self.faces.directed(sides[i])?.0;
            let wall = walls.resolve_child(span.wall);
            if wall.is_null() {
                return None;
            }
            let mut edge = Edge::new(wall, corners[i], corners[(i + 1) % corners.len()]);
            if valid_host(wall) && edge.len >= 0.01 {
                edge.obstacles(self, span);
                edge.usable(k, &mut pieces);
            }
            edges.push(edge);
        }
        Some((edges, pieces))
    }

    fn existing_light(self, batch: &DeviceBatch, pos: V) -> bool {
        self.objects()
            .chain(batch.items.iter().map(|o| o.view()))
            .any(|o| {
                dist(o.xy(), pos) < 18.
                    && catalog_definition(self.lib, o).is(c"mount", c"ceiling")
                    && provides_light(self.lib, o)
            })
    }

    fn existing_outlet(self, pos: V, n: V) -> bool {
        self.objects().any(|o| {
            if !catalog_definition(self.lib, o)
                .field(c"electrical")
                .is(c"kind", c"outlet")
            {
                return false;
            }
            let f = rotate(v(0., 1.), o.num(c"rotation"));
            dot(n, f) > 0.5 && dist(pos, sub(o.xy(), mul(f, o.num(c"depth") * 0.5))) < 24.
        })
    }

    fn station(
        self,
        batch: &mut DeviceBatch,
        e: &Edge<'_>,
        x: f64,
        height: f64,
        key: &CStr,
    ) -> Option<usize> {
        if batch.full() {
            return None;
        }
        let point = e.position(x);
        let slot = (!key.to_bytes().starts_with(b"el-")).then_some(key);
        let item = if slot.is_some() {
            self.slot(key)
        } else {
            self.catalog(key)
        };
        if item.is_null()
            || (item.field(c"electrical").is(c"kind", c"outlet")
                && self.existing_outlet(point, e.n))
        {
            return None;
        }
        let m = Mount {
            wall: e.wall,
            point,
            n: e.n,
            x: dot(sub(point, e.wall.point(c"a")), unit(e.wall.direction())),
            ..Mount::default()
        };
        batch.push(self.mounted(item, slot, m, height, false))
    }

    fn counter_spots(self, batch: &mut DeviceBatch, e: &Edge<'_>, run: Mark<'_>, space: Space) {
        let length = run.hi - run.lo;
        if length < 12. {
            return;
        }
        let count = clamp(ceil(length / 48. - 1e-9), 1., 1024.) as i32;
        let key = if space.wet() || space == Space::Kitchen {
            c"outletGfci"
        } else {
            c"outlet110"
        };
        for i in 0..count {
            let mut x = run.lo + length * (i as f64 + 0.5) / count as f64;
            let h = run.z + self.cfg.number(c"aboveCabinet", 6.);
            for m in &e.marks {
                if m.kind != Barrier::Fixture(Fixture::Sink) {
                    continue;
                }
                let sink = (m.lo + m.hi) * 0.5;
                if fabs(x - sink) >= 12. {
                    continue;
                }
                let left = sink - 15. >= run.lo + 3.;
                let right = sink + 15. <= run.hi - 3.;
                if right && (x >= sink || !left) {
                    x = sink + 15.;
                } else if left {
                    x = sink - 15.;
                }
            }
            let (x, h) = e.clear_glass(x, h, run.lo + 3., run.hi - 3.);
            self.station(batch, e, x, h, key);
        }
    }

    fn service_counter(
        self,
        batch: &mut DeviceBatch,
        corners: &[V],
        e: &Edge<'_>,
        space: Space,
        mut vanity: Option<&mut Vec<usize>>,
    ) -> bool {
        let mut any = false;
        let mut run: Option<Mark<'_>> = None;
        let mut finish =
            |batch: &mut DeviceBatch, run: Mark<'_>, vanity: Option<&mut Vec<usize>>| {
                if let Some(lights) = vanity {
                    if run.hi - run.lo >= 18. && lights.len() < 32 {
                        if let Some(index) =
                            self.station(batch, e, (run.lo + run.hi) * 0.5, 80., c"el-light-vanity")
                        {
                            lights.push(index);
                        }
                    }
                } else {
                    self.counter_spots(batch, e, run, space);
                    any |= run.hi - run.lo >= 12.;
                }
            };
        for &m in &e.marks {
            let Barrier::Fixture(kind) = m.kind else {
                continue;
            };
            if !matches!(kind, Fixture::Base | Fixture::Sink) {
                if vanity.is_some() {
                    continue;
                }
                let (height, key) = match kind {
                    Fixture::Fridge => (
                        44.,
                        if space == Space::Laundry {
                            c"outletGfci"
                        } else {
                            c"outlet110"
                        },
                    ),
                    Fixture::Range => (6., c"outlet220"),
                    Fixture::Dryer => (30., c"el-outlet-dryer"),
                    Fixture::Washer => (42., c"outletGfci"),
                    _ => continue,
                };
                self.station(batch, e, (m.lo + m.hi) * 0.5, height, key);
                continue;
            }
            if vanity.is_none() && kind == Fixture::Sink && !batch.full() {
                let pos = add(
                    e.position((m.lo + m.hi) * 0.5),
                    mul(e.n, m.source.num(c"depth") * 0.5),
                );
                if contains(corners, pos) && !self.existing_light(batch, pos) {
                    batch.push(self.free(
                        self.slot(c"lightSink"),
                        Some(c"lightSink"),
                        pos,
                        0.,
                        false,
                    ));
                }
            }
            if let Some(current) = run.as_mut() {
                if m.lo <= current.hi + 3. {
                    current.hi = fmax(m.hi, current.hi);
                    current.z = fmax(m.z, current.z);
                    continue;
                }
                finish(batch, *current, vanity.as_deref_mut());
            }
            run = Some(m);
        }
        if let Some(current) = run {
            finish(batch, current, vanity);
        }
        any
    }

    fn wall_outlets(
        self,
        batch: &mut DeviceBatch,
        corners: &[V],
        edges: &[Edge<'_>],
        pieces: &mut [Piece],
        space: Space,
    ) {
        if matches!(space, Space::Porch | Space::Closet | Space::Skip) {
            return;
        }
        let mut counter = false;
        for e in edges {
            counter |= self.service_counter(batch, corners, e, space, None);
        }
        if pieces.is_empty() || (space == Space::Bath && counter) {
            return;
        }
        let bounds = ring_bounds(corners);
        let size = sub(bounds.hi, bounds.lo);
        if space == Space::Hall && fmax(size.x, size.y) < 120. {
            return;
        }

        // Start just after a gap so a continuous run can turn a corner.
        let n = pieces.len();
        if let Some(i) = (0..n).find(|&i| !pieces[i].connects(pieces[(i + 1) % n], edges)) {
            pieces.rotate_left((i + 1) % n);
        }
        let mut runs = Vec::new();
        let mut start = 0;
        let mut length = 0.;
        for (i, p) in pieces.iter().enumerate() {
            length += p.hi - p.lo;
            if i + 1 == n || !p.connects(pieces[i + 1], edges) {
                runs.push((&pieces[start..=i], length));
                start = i + 1;
                length = 0.;
            }
        }
        let one = matches!(space, Space::Hall | Space::Bath);
        let best = if one {
            runs.iter().map(|(_, length)| *length).fold(0., fmax)
        } else {
            0.
        };
        for (run, length) in runs {
            if length < best || length < if space == Space::Bath { 12. } else { 24. } {
                continue;
            }
            let count = if one {
                1
            } else {
                clamp(ceil(length / 144. - 1e-9), 1., 2048.) as i32
            };
            let mut at = 0.;
            let mut j = 0;
            for k in 0..count {
                if batch.full() {
                    return;
                }
                let d = length * (k as f64 + 0.5) / count as f64;
                while j + 1 < run.len() && d > at + run[j].hi - run[j].lo + 1e-9 {
                    at += run[j].hi - run[j].lo;
                    j += 1;
                }
                let p = run[j];
                let e = &edges[p.edge];
                let lo = if p.lo < 0.5 { 6. } else { p.lo };
                let hi = if p.hi > e.len - 0.5 { e.len - 6. } else { p.hi };
                let x = if hi < lo {
                    (p.lo + p.hi) * 0.5
                } else {
                    clamp(p.lo + d - at, lo, hi)
                };
                let h = match space {
                    Space::Bath => 36. + self.cfg.number(c"aboveCabinet", 6.),
                    Space::Garage => self.cfg.number(c"garageHeight", 48.),
                    _ => self.cfg.number(c"outletHeight", 14.),
                };
                let (x, h) = e.clear_glass(x, h, p.lo + 3., p.hi - 3.);
                self.station(
                    batch,
                    e,
                    x,
                    h,
                    if space.wet() {
                        c"outletGfci"
                    } else {
                        c"outlet110"
                    },
                );
            }
            if one {
                break;
            }
        }
    }

    fn avoid_label(self, index: i32, label: V, point: V, radius: f64) -> V {
        let tag = self.tag(index);
        if tag.is_null()
            || !layer_visible(self.drawing, c"room-labels", false)
            || !tag.field(c"labelOptions").option(c"show", true)
        {
            return point;
        }
        let spec = tag.field(c"labelSpec");
        let label = if spec.flag(c"absolute") {
            spec.xy()
        } else {
            add(label, spec.xy())
        };
        let size = spec.number(
            c"size",
            self.drawing
                .settings()
                .field(c"roomLabels")
                .number(c"size", 9.),
        );
        let w = size
            * fmax(
                4.,
                self.profiles().room_name(tag).to_bytes().len() as f64 * 0.28,
            );
        let h = size * 1.4;
        if fabs(point.x - label.x) > w + radius || fabs(point.y - label.y) > h + radius {
            return point;
        }
        let corners = self.faces.corners(index);
        let span = ring_dimensions(corners);
        for i in 0..4 {
            let mut q = point;
            let sign = if i & 1 != 0 { -1. } else { 1. };
            if (span.x > span.y) == (i < 2) {
                q.x = round(label.x + sign * (w + radius + 3.));
            } else {
                q.y = round(label.y + sign * (h + radius + 3.));
            }
            if contains(corners, q) && edge_distance(corners, q) >= radius + 12. {
                return q;
            }
        }
        point
    }

    fn ceiling_lights(
        self,
        batch: &mut DeviceBatch,
        index: i32,
        room: &Room,
        space: Space,
    ) -> Vec<usize> {
        let mut spots = Vec::new();
        let key = match space {
            Space::Kitchen => {
                let corners = self.faces.corners(index);
                let b = ring_bounds(corners);
                let size = sub(b.hi, b.lo);
                let mut spacing = clamp(self.ceiling(room.label) * 0.65, 48., 84.);
                let (mut nx, mut ny) = (1, 1);
                for _ in 0..200 {
                    nx = clamp(round(size.x / spacing), 1., 1000.) as i32;
                    ny = clamp(round(size.y / spacing), 1., 1000.) as i32;
                    if nx * ny <= 16 {
                        break;
                    }
                    spacing *= 1.1;
                }
                'grid: for i in 0..nx {
                    for j in 0..ny {
                        let q = v(
                            round(b.lo.x + size.x * (i as f64 + 0.5) / nx as f64),
                            round(b.lo.y + size.y * (j as f64 + 0.5) / ny as f64),
                        );
                        if contains(corners, q) && edge_distance(corners, q) >= 16. {
                            spots.push(q);
                            if spots.len() == 16 {
                                break 'grid;
                            }
                        }
                    }
                }
                c"el-light-recessed-6"
            }
            Space::Dining => c"el-light-chandelier",
            Space::Bed if room.area >= 14400. => c"el-fan-light",
            Space::Living if room.area >= 21600. => c"el-fan-light",
            Space::Garage => c"el-light-panel",
            _ => c"el-light-flush",
        };
        let item = self.catalog(key);
        if spots.is_empty() {
            spots.push(v(round(room.label.x), round(room.label.y)));
        }
        let size = fmax(item.num(c"width"), item.num(c"depth"));
        if let [spot] = spots.as_mut_slice() {
            if size < 24. {
                *spot = self.avoid_label(index, room.label, *spot, size * 0.5 + 4.);
            }
        }
        let mut loads = Vec::new();
        for spot in spots {
            if batch.full() {
                break;
            }
            if let Some(i) = batch.push(self.free(item, None, spot, 0., false)) {
                loads.push(i);
            }
        }
        loads
    }

    fn room_lights(
        self,
        batch: &mut DeviceBatch,
        index: i32,
        room: &Room,
        edges: &[Edge<'_>],
        space: Space,
    ) {
        let corners = self.faces.corners(index);
        let mut has_switch = false;
        for o in self.objects().filter(|o| contains(corners, o.xy())) {
            let item = catalog_definition(self.lib, o);
            if provides_light(self.lib, o) && item.is(c"mount", c"ceiling") {
                return;
            }
            has_switch |= item.field(c"electrical").is(c"kind", c"switch");
        }
        let mut loads = self.ceiling_lights(batch, index, room, space);
        if space == Space::Bath {
            for e in edges {
                self.service_counter(batch, corners, e, space, Some(&mut loads));
            }
        }
        if loads.is_empty()
            || has_switch
            || !self.cfg.option(c"autoSwitches", true)
            || self.drawing.field(c"layerLocks").flag(c"electrical-wiring")
        {
            return;
        }

        // The two widest doorways take precedence, with actual doors first.
        let mut doors = Vec::with_capacity(2);
        for e in edges {
            for d in e.marks.iter().filter(|m| m.kind == Barrier::Doorway) {
                let rank = d.hi - d.lo
                    + if d.source.is(c"kind", c"door") {
                        1000000.
                    } else {
                        0.
                    };
                insert_ranked(&mut doors, 2, rank, (e, d));
            }
        }
        let mut switches = Vec::new();
        for (_, (e, d)) in doors {
            let high = (dot(e.wall.direction(), e.u) > 0.) != d.source.flag(c"hingeAtB");
            for end in [high, !high] {
                let x = if end { d.hi + 6. } else { d.lo - 6. };
                if x < 4.
                    || x > e.len - 4.
                    || e.marks
                        .iter()
                        .any(|m| m.kind != Barrier::Glazing && x > m.lo - 3. && x < m.hi + 3.)
                {
                    continue;
                }
                if let Some(i) = self.station(
                    batch,
                    e,
                    x,
                    self.cfg.number(c"switchHeight", 48.),
                    c"switch",
                ) {
                    switches.push(i);
                    break;
                }
            }
        }
        let Some(mut last) = switches.first().copied() else {
            return;
        };
        let anchor = |index: usize| connection_anchor(self.lib, batch.items[index].view());
        for i in 0..loads.len() {
            let pos = anchor(last);
            let mut closest = f64::INFINITY;
            let mut best = i;
            for (j, &load) in loads.iter().enumerate().skip(i) {
                let d = dist(pos, anchor(load));
                if d < closest {
                    best = j;
                    closest = d;
                }
            }
            loads.swap(i, best);
            batch.wires.push((last, loads[i]));
            last = loads[i];
        }
        if let Some(&second) = switches.get(1) {
            let pos = anchor(second);
            let mut best = loads[0];
            for &load in &loads[1..] {
                if dist(pos, anchor(load)) < dist(pos, anchor(best)) {
                    best = load;
                }
            }
            batch.wires.push((second, best));
        }
    }

    fn outside(self, batch: &mut DeviceBatch, direction: f64) {
        if batch.full() {
            return;
        }
        let walls = self.drawing.field(c"walls");
        let openings = self.drawing.field(c"openings");
        let mut score = f64::NEG_INFINITY;
        let mut best = V::default();
        let mut candidate = None;
        for e in self.faces.edges() {
            if (e.left < 0) == (e.right < 0) {
                continue;
            }
            let wall = walls.resolve_child(e.wall);
            let len = dist(e.a, e.b);
            if wall.is_null() || !valid_host(wall) || len < 36. {
                continue;
            }
            let n = mul(perp(unit(sub(e.b, e.a))), if e.left < 0 { 1. } else { -1. });
            let facing = n.y * direction;
            if facing < 0.5 {
                continue;
            }
            let start = dist(wall.point(c"a"), e.a);
            let mut rank = len + facing * 100.;
            if openings
                .children()
                .any(|o| door_on(o, wall, start, start + len))
            {
                rank += 2000.;
            }
            let mid = mul(add(e.a, e.b), 0.5);
            let mid = v(floor(mid.x * 100. + 0.5), floor(mid.y * 100. + 0.5));
            rank = -floor(-rank * 100. + 0.5);
            if rank > score
                || (rank == score && (mid.x < best.x || (mid.x == best.x && mid.y < best.y)))
            {
                score = rank;
                best = mid;
                candidate = Some((wall, n, start, start + len));
            }
        }
        let Some((wall, normal, lo, hi)) = candidate else {
            return;
        };
        let length = hi - lo;
        let margin = fmin(wall.num(c"thickness") * 0.5 + 12., length * 0.5);
        let mut doors = Vec::with_capacity(32);
        for o in openings.children().filter(|&o| door_on(o, wall, lo, hi)) {
            insert_ranked(&mut doors, 32, o.num(c"width"), o.num(c"offset"));
        }
        let near = doors
            .into_iter()
            .flat_map(|(width, offset)| [offset + width * 0.5 + 18., offset - width * 0.5 - 18.]);
        let fallback = (0..=16).map(|k| {
            let step = if k % 2 != 0 { 1 } else { -1 } * ((k + 1) / 2);
            (lo + hi) * 0.5 + step as f64 * length / 18.
        });
        for x in near.chain(fallback) {
            if x < lo + margin || x > hi - margin {
                continue;
            }
            let blocked = openings.children().any(|o| {
                o.is(c"wallId", wall.id())
                    && (!o.is(c"kind", c"window") || o.num(c"sill") < 20.)
                    && fabs(x - o.num(c"offset")) < o.num(c"width") * 0.5 + 12.
            });
            if blocked {
                continue;
            }
            let a = add(wall.point(c"a"), mul(normal, wall.num(c"thickness") * 0.5));
            let edge = Edge {
                wall,
                a,
                u: unit(wall.direction()),
                n: normal,
                len: length,
                marks: Vec::new(),
            };
            self.station(
                batch,
                &edge,
                x,
                self.cfg.number(c"outletHeight", 14.),
                c"outletExterior",
            );
            break;
        }
    }

    fn automatic(
        self,
        rooms: impl IntoIterator<Item = i32>,
        lights: bool,
        exterior: bool,
    ) -> DeviceBatch {
        let mut batch = DeviceBatch::default();
        for index in rooms {
            if batch.full() {
                break;
            }
            let Some(room) = self.faces.room(index) else {
                continue;
            };
            let space = usage(self.profiles(), self.tag(index));
            if space == Space::Skip {
                continue;
            }
            let Some((edges, mut pieces)) = self.perimeter(index) else {
                continue;
            };
            if lights {
                self.room_lights(&mut batch, index, room, &edges, space);
            } else {
                self.wall_outlets(
                    &mut batch,
                    self.faces.corners(index),
                    &edges,
                    &mut pieces,
                    space,
                );
            }
        }
        if !lights && exterior && self.level.same_node(first_site_floor(self.drawing)) {
            self.outside(&mut batch, 1.);
            self.outside(&mut batch, -1.);
        }
        batch
    }
}

fn door_on(o: PlanRef<'_>, wall: PlanRef<'_>, lo: f64, hi: f64) -> bool {
    o.is(c"wallId", wall.id()) && o.is(c"kind", c"door") && (lo..=hi).contains(&o.num(c"offset"))
}

fn insert_ranked<T>(list: &mut Vec<(f64, T)>, max: usize, rank: f64, item: T) {
    let i = list.partition_point(|(stored, _)| *stored >= rank);
    if i < max {
        if list.len() == max {
            list.pop();
        }
        list.insert(i, (rank, item));
    }
}

fn edge_distance(corners: &[V], q: V) -> f64 {
    corners
        .iter()
        .zip(corners.iter().cycle().skip(1))
        .map(|(&a, &b)| dist(q, closest(q, a, b)))
        .fold(f64::INFINITY, fmin)
}

/// # Safety
/// The editor, catalog and detection graph stay live on this thread, with
/// no intervening message dispatch. The closure cannot return a borrowed site.
unsafe fn with_device_site<T>(read: impl for<'a> FnOnce(DeviceSite<'a>) -> T) -> T {
    // SAFETY: read-only snapshot for one call. The level is resolved in
    // the same drawing as the candidate walls, cabinets and openings.
    let site = unsafe {
        let drawing = PlanRef::from_raw(plan());
        DeviceSite::new(
            PlanRef::from_raw(scene_library().data),
            drawing,
            drawing.field(c"levels").at(app().level.get()),
            FaceView::from_raw(app().faces.as_ptr()),
            app().placement_angle.get(),
        )
    };
    read(site)
}

/// # Safety
/// Call with a live editor and current item on the editor thread.
pub(crate) unsafe fn editor_device(pos: V, preview: bool) -> Option<json::Owned> {
    let item = unsafe { PlanRef::from_raw(app().item.get()) };
    unsafe { with_device_site(|site| site.device(pos, app().variant.get(), item, preview, None)) }
}

/// # Safety
/// Call on the editor thread with stable room buffers and item.
pub(crate) unsafe fn device_move(item: PlanRef<'_>, pos: V) -> Option<WallMount> {
    unsafe { with_device_site(|site| site.drag(item, pos)) }
}

/// # Safety
/// The device is readable and exclusively editable after the query. It
/// may belong to the active drawing. Run on the editor thread.
#[no_mangle]
pub unsafe extern "C" fn drag_device(o: *mut Json, pos: V) -> bool {
    let Some(mount) = (unsafe { device_move(PlanRef::from_raw(o), pos) }) else {
        return false;
    };
    mount.apply(unsafe { PlanEdit::from_raw(o) });
    true
}

pub(crate) fn install_device(mut drawing: PlanEdit<'_>, draft: json::Owned) -> *mut Json {
    let Some(i) = add_object(drawing.reborrow(), draft) else {
        return null_mut();
    };
    drawing.field(c"objects").at(i).as_mut_ptr()
}

/// # Safety
/// Inputs are live or null, with a readable room graph and scene library.
/// For placement the drawing must be editable after the site query.
/// Previews return a detached owner. Placed devices belong to the drawing.
#[no_mangle]
pub unsafe extern "C" fn device_at(
    p: *mut Json,
    level: *mut Json,
    faces: *mut Faces,
    q: V,
    cmd: i32,
    item: *mut Json,
    preview: bool,
) -> *mut Json {
    if p.is_null() || level.is_null() || faces.is_null() {
        return null_mut();
    }
    let draft = unsafe {
        let site = DeviceSite::new(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
            PlanRef::from_raw(level),
            FaceView::from_raw(faces),
            app().placement_angle.get(),
        );
        site.device(q, cmd, PlanRef::from_raw(item), preview, None)
    };
    let Some(draft) = draft else {
        return null_mut();
    };
    if preview {
        draft.into_raw()
    } else {
        install_device(unsafe { PlanEdit::from_raw(p) }, draft)
    }
}

/// # Safety
/// On the editor thread with a stable room graph and an editable plan.
/// A click targets one room. Floor commands prefer any selected rooms.
pub(crate) unsafe fn automatic_devices(clicked: Option<i32>, lights: bool) -> i32 {
    let batch = unsafe {
        with_device_site(|site| {
            if site.level.is_null() {
                return DeviceBatch::default();
            }
            if let Some(i) = clicked {
                return site.automatic([i], lights, false);
            }
            let rooms = 0..site.faces.rooms().len() as i32;
            let selected: Vec<_> = rooms.clone().filter(|&i| room_selected(i)).collect();
            if selected.is_empty() {
                site.automatic(rooms, lights, !lights)
            } else {
                site.automatic(selected, lights, false)
            }
        })
    };
    // SAFETY: the batch owns its devices. There has been no message dispatch.
    unsafe {
        batch.install(
            PlanRef::from_raw(scene_library().data),
            PlanEdit::from_raw(plan()),
        )
    }
}

/// # Safety
/// The graph, drawing, level and active library must remain readable on
/// the editor thread. The drawing must be editable on completion.
#[no_mangle]
pub unsafe extern "C" fn auto_devices(
    p: *mut Json,
    level: *mut Json,
    faces: *mut Faces,
    room: i32,
    lights: bool,
    exterior: bool,
) -> i32 {
    if p.is_null() || faces.is_null() || level.is_null() {
        return 0;
    }
    let lib = unsafe { PlanRef::from_raw(scene_library().data) };
    let batch = unsafe {
        let site = DeviceSite::new(
            lib,
            PlanRef::from_raw(p),
            PlanRef::from_raw(level),
            FaceView::from_raw(faces),
            0.,
        );
        let rooms = site.faces.rooms().iter().enumerate().filter_map(|(i, r)| {
            let i = i as i32;
            let include = match room {
                -3 => false,
                -2 if faces == app().faces.as_ptr() => room_selected(i),
                -2 => selected(r.tag),
                n => n < 0 || i == n,
            };
            include.then_some(i)
        });
        site.automatic(rooms, lights, exterior)
    };
    batch.install(lib, unsafe { PlanEdit::from_raw(p) })
}

/// # Safety
/// The hit and drawing must be readable or null, with a live catalog.
/// The caller permits inserting the resulting device into the drawing.
#[no_mangle]
pub unsafe extern "C" fn electrical_surface(
    p: *mut Json,
    hit: *mut PaintHit,
    cmd: i32,
) -> *mut Json {
    let Some(hit) = (unsafe { hit.as_ref() }) else {
        return null_mut();
    };
    let draft = unsafe {
        surface_device(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(p),
            hit,
            cmd,
            app().placement_angle.get(),
        )
    };
    let Some(draft) = draft else {
        return null_mut();
    };
    install_device(unsafe { PlanEdit::from_raw(p) }, draft)
}

/// # Safety
/// The window, scene and editable drawing are live on the editor thread.
#[no_mangle]
pub unsafe extern "C" fn device_3d(x: i32, y: i32, walk_switch: bool) -> bool {
    let Some(hit) = (unsafe { surface_pick(x, y) }) else {
        return false;
    };
    let lib = unsafe { PlanRef::from_raw(scene_library().data) };
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    if walk_switch {
        let row = drawing.field(c"objects").resolve_child(hit.owner);
        if hit.distance > 150.
            || row.is_null()
            || !catalog_definition(lib, row)
                .field(c"electrical")
                .is(c"kind", c"switch")
        {
            return false;
        }
        let change = SwitchChange::new(lib, drawing, row);
        if let Some(change) = change {
            change.apply(unsafe { PlanEdit::from_raw(plan()) });
            unsafe {
                changed(true);
            }
        } else {
            unsafe {
                notice(wide_ptr!("Connect a light to this switch first."));
            }
        }
        return true;
    }
    let draft = surface_device(
        lib,
        drawing,
        &hit,
        app().variant.get(),
        app().placement_angle.get(),
    );
    let o = draft.map_or(null_mut(), |draft| {
        install_device(unsafe { PlanEdit::from_raw(plan()) }, draft)
    });
    // SAFETY: selection receives the newly inserted live row. No site
    // references are used after selection or any subsequent notification.
    unsafe {
        if !o.is_null() {
            select_one(o);
            changed(true);
        } else {
            notice(wide_ptr!("This device does not fit on that surface."));
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_preview_keeps_its_preset_after_the_source_trees_are_gone() {
        let preview = {
            let lib=json::Owned::from_bytes(br#"{"items":{"lamp":{"id":"lamp","layer":"electrical","width":8,"height":4,"depth":7,"mount":"ceiling","defaultProps":{"a":1,"b":2}}}}"#).unwrap();
            let mut drawing=json::Owned::from_bytes(br#"{"levels":[{"id":"one","height":104}],"settings":{"electrical":{"library":{"lightPath":"lamp"},"libraryProps":{"lightPath":{"b":7}}}}}"#).unwrap();
            let graph = DetectedFaces::new(drawing.view(), c"one");
            let build = |plan: PlanRef<'_>| {
                let site = DeviceSite::new(
                    lib.view(),
                    plan,
                    plan.field(c"levels").at(0),
                    FaceView::detected(&graph),
                    0.25,
                );
                site.device(v(4., 8.), EL_LIGHT, PlanRef::empty(), true, None)
            };
            let preview = build(drawing.view()).unwrap();
            assert!(!drawing.view().has(c"objects"));
            drawing
                .edit()
                .ensure_object(c"layerLocks")
                .set_flag(c"electrical", true);
            assert!(build(drawing.view()).is_none());
            preview
        };
        let row = preview.view();
        assert!(!row.has(c"id"));
        assert_eq!(row.text(c"levelId"), c"one");
        assert_eq!(row.num(c"elevation"), 100.);
        assert_eq!(row.num(c"rotation"), 0.25);
        assert_eq!(row.field(c"props").num(c"a"), 1.);
        assert_eq!(row.field(c"props").num(c"b"), 7.);
    }

    #[test]
    fn removed_surface_floor_is_rejected_before_choosing_a_nearby_level() {
        let mut plan = json::Owned::from_bytes(
            br#"{"levels":[{"id":"first","elevation":0},{"id":"gone","elevation":96}]}"#,
        )
        .unwrap();
        let lib = json::Owned::from_bytes(
            br#"{"items":{"el-added-light":{"id":"el-added-light","height":8}}}"#,
        )
        .unwrap();
        let hit = PaintHit {
            level: plan.edit().field(c"levels").at(1).as_mut_ptr(),
            normal: V3 {
                x: 0.,
                y: -1.,
                z: 0.,
            },
            elevation: 192.,
            ..Default::default()
        };
        assert!(surface_device(lib.view(), plan.view(), &hit, EL_ADD_LIGHT, 0.).is_some());
        plan.edit().field(c"levels").remove(1);
        assert!(surface_device(lib.view(), plan.view(), &hit, EL_ADD_LIGHT, 0.).is_none());
    }

    #[test]
    fn batch_connections_only_address_successfully_installed_devices() {
        let lib = json::Owned::from_bytes(br#"{"items":{"lamp":{"electrical":{}}}}"#).unwrap();
        let mut plan = json::Owned::from_bytes(
            br#"{"objects":[{"id":"before","catalogId":"lamp","levelId":"f"}]}"#,
        )
        .unwrap();
        let mut batch = DeviceBatch::default();
        assert_eq!(batch.push(None), None);
        for i in 0..4096 {
            let mut draft = plan.view().field(c"objects").at(0).duplicate().unwrap();
            draft
                .edit()
                .set_text(c"id", &std::ffi::CString::new(i.to_string()).unwrap());
            assert_eq!(batch.push(Some(draft)), Some(i));
        }
        assert!(batch.push(Some(json::Owned::empty_object())).is_none());
        batch.wires = vec![(0, 4095), (4096, 1), (0, usize::MAX)];
        assert_eq!(batch.install(lib.view(), plan.edit()), 4096);
        let wires = plan.view().field(c"wires");
        assert_eq!(wires.count(), 1);
        assert_eq!(wires.at(0).text(c"from"), c"0");
        assert_eq!(wires.at(0).text(c"to"), c"4095");
    }

    #[test]
    fn glazing_moves_an_outlet_sideways_before_lowering_it() {
        let mut edge = Edge::new(PlanRef::empty(), v(0., 0.), v(100., 0.));
        edge.mark(32., 68., 28., Barrier::Glazing, PlanRef::empty());
        assert_eq!(edge.clear_glass(50., 40., 10., 90.), (27.5, 40.));
        assert_eq!(edge.clear_glass(51., 40., 10., 90.), (72.5, 40.));
        assert_eq!(edge.clear_glass(50., 40., 30., 70.), (50., 23.5));
        assert_eq!(edge.clear_glass(50., 14., 10., 90.), (50., 14.));
    }

    #[test]
    fn equally_wide_doors_keep_their_order_at_the_limit() {
        let mut doors = Vec::new();
        for i in 0..64 {
            insert_ranked(&mut doors, 32, 36., i);
        }
        insert_ranked(&mut doors, 32, 42., 64);
        assert_eq!(doors.len(), 32);
        assert_eq!(doors[0], (42., 64));
        assert_eq!(doors[1], (36., 0));
        assert_eq!(doors[31], (36., 30));
    }
}
