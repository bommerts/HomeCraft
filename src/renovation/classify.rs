//! What stays, goes, is new or is altered between the existing condition and
//! the proposed drawing. Walls match by position, so a split wall is still
//! the same wall. Other items match by ID, then by type and position.
use crate::compare::changed_fields;
use crate::*;
use std::{
    collections::{HashMap, HashSet},
    ffi::{CStr, CString},
};

/// Lists that are compared, with the name of one item.
pub(super) const GROUPS: [(&CStr, &str); 21] = [
    (c"walls", "Wall"),
    (c"openings", "Opening"),
    (c"objects", "Object"),
    (c"stairs", "Stairs"),
    (c"roofPlanes", "Roof plane"),
    (c"skylights", "Skylight"),
    (c"dormers", "Dormer"),
    (c"ceilingPlanes", "Ceiling plane"),
    (c"decks", "Deck"),
    (c"slabs", "Slab"),
    (c"piers", "Pier"),
    (c"beams", "Beam"),
    (c"countertops", "Countertop"),
    (c"backsplashes", "Backsplash"),
    (c"mepRuns", "Pipe or duct"),
    (c"wires", "Wire"),
    (c"fences", "Fence"),
    (c"paved", "Paving"),
    (c"terrainWalls", "Site wall"),
    (c"moldingPolylines", "Molding"),
    (c"cornerTrims", "Corner trim"),
];
const WALLS: usize = 0;
const OPENINGS: usize = 1;

/// Shorter pieces of wall come from joints, not from building work.
const SHORT: f64 = 1.5;
/// How far an item can be from its old place and still be the same one.
const NEAR: f64 = 1.;
/// An item that moved less than this did not move.
const STILL: f64 = 0.5;
/// Bounds the work on a damaged or hostile file.
const STEPS: usize = 30_000_000;
const SHAPE_POINTS: usize = 2000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum State {
    Demolish,
    New,
    Altered,
    Remain,
}

impl State {
    pub(super) const ALL: [Self; 4] = [Self::Demolish, Self::New, Self::Altered, Self::Remain];
    pub(super) fn key(self) -> &'static CStr {
        [c"demolish", c"new", c"altered", c"remain"][self as usize]
    }
    pub(super) fn label(self) -> &'static str {
        ["Demolish", "New", "Altered", "Existing to remain"][self as usize]
    }
    pub(super) fn read(key: &CStr) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.key() == key)
    }
}

/// Which drawings have the item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Side {
    Existing,
    Proposed,
    Both,
}

#[derive(Clone)]
pub(super) struct Shape {
    pub(super) points: Vec<V>,
    pub(super) closed: bool,
}

pub(super) struct Row {
    pub(super) group: usize,
    /// The ID that a choice made by hand is stored under.
    pub(super) id: CString,
    pub(super) floor: CString,
    pub(super) layer: CString,
    pub(super) name: String,
    pub(super) detail: String,
    pub(super) state: State,
    pub(super) side: Side,
    pub(super) by_hand: bool,
    /// Only a part of a wall. A choice made by hand covers all of it.
    pub(super) part: bool,
    /// Outlines to show as demolition, and as new or altered work.
    pub(super) old: Vec<Shape>,
    pub(super) work: Vec<Shape>,
}

impl Row {
    pub(super) fn bounds(&self) -> Bounds {
        let mut bounds = Bounds::default();
        for shape in self.old.iter().chain(&self.work) {
            shape.points.iter().for_each(|&p| grow(&mut bounds, p));
        }
        bounds
    }
    /// The states a person can choose for this item.
    pub(super) fn choices(&self) -> &'static [State] {
        match self.side {
            // The state it already has would also change the rest of the wall.
            Side::Existing if self.part => &[State::Remain],
            Side::Both if self.part => &[State::Demolish, State::Altered, State::Remain],
            Side::Existing => &[State::Demolish, State::Remain],
            Side::Proposed => &[State::New, State::Remain],
            Side::Both => &State::ALL,
        }
    }
}

/// Stretches along one wall, in inches from its start.
pub(super) type Pieces = Vec<(f64, f64)>;

/// What the quantities need to know. IDs are those of each drawing.
#[derive(Default)]
pub(super) struct Sets {
    /// Existing items that are not part of the work and are left out.
    pub(super) ignored: HashSet<CString>,
    /// Existing items that go, or move somewhere else.
    pub(super) gone: HashSet<CString>,
    /// Proposed items that were marked to be demolished.
    pub(super) unbuilt: HashSet<CString>,
    /// Proposed items that were marked as already there.
    pub(super) present: HashSet<CString>,
    /// The parts of existing walls that stay.
    pub(super) kept: HashMap<CString, Pieces>,
    /// The parts of existing walls that count at all.
    pub(super) counted: HashMap<CString, Pieces>,
    /// The parts of proposed walls that were marked as already there.
    pub(super) found: HashMap<CString, Pieces>,
}

#[derive(Default)]
pub(super) struct Model {
    pub(super) rows: Vec<Row>,
    pub(super) sets: Sets,
    /// The drawings were too large to compare. The rows are incomplete.
    pub(super) limited: bool,
}

pub(super) type Choices = HashMap<CString, State>;

#[derive(Clone, Copy)]
struct Item<'a> {
    group: usize,
    row: PlanRef<'a>,
    floor: &'a CStr,
    host: PlanRef<'a>,
    at: V,
    size: V,
}

pub(super) fn by_id<'a>(list: PlanRef<'a>) -> HashMap<&'a CStr, PlanRef<'a>> {
    list.children().filter(|r| !r.id().is_empty()).map(|r| (r.id(), r)).collect()
}

fn usable(p: V) -> bool {
    p.x.abs() < 1e7 && p.y.abs() < 1e7
}

fn field_points(row: PlanRef<'_>) -> Vec<V> {
    let paths = [c"pts", c"outline", c"path", c"points"];
    let ends = [c"a", c"b", c"at", c"center"];
    let mut points: Vec<V> = paths
        .iter()
        .flat_map(|key| row.field(key).children())
        .chain(ends.iter().map(|key| row.field(key)))
        .filter(|p| p.has(c"x"))
        .map(PlanRef::xy)
        .collect();
    if row.has(c"x") && row.has(c"y") {
        points.push(row.xy());
    }
    points
}

fn read_items(plan: PlanRef<'_>) -> Vec<Item<'_>> {
    let walls = by_id(plan.field(c"walls"));
    let mut items = vec![];
    for (group, (key, _)) in GROUPS.iter().enumerate() {
        for row in plan.field(key).children().filter(|r| !r.id().is_empty()) {
            let host = walls.get(row.text(c"wallId")).copied().unwrap_or_else(PlanRef::empty);
            if group == OPENINGS && host.is_null() {
                continue;
            }
            let own = row.text(c"levelId");
            let floor = if own.is_empty() { host.text(c"levelId") } else { own };
            let mut bounds = Bounds::default();
            if group == OPENINGS {
                grow(&mut bounds, host.along(row.num(c"offset")));
            } else {
                field_points(row).into_iter().for_each(|p| grow(&mut bounds, p));
            }
            let (mut at, mut size) = (V::default(), V::default());
            if bounds.valid {
                at = mul(add(bounds.lo, bounds.hi), 0.5);
                size = sub(bounds.hi, bounds.lo);
            }
            if usable(at) && usable(size) {
                items.push(Item { group, row, floor, host, at, size });
            }
        }
    }
    items
}

fn strip(wall: PlanRef<'_>, from: f64, to: f64) -> Shape {
    let side = mul(perp(unit(wall.direction())), wall.num(c"thickness").max(1.) / 2.);
    let (a, b) = (wall.along(from), wall.along(to));
    Shape {
        points: vec![add(a, side), add(b, side), sub(b, side), sub(a, side)],
        closed: true,
    }
}

/// The outline of an item on the floor plan.
fn shape(plan: PlanRef<'_>, item: &Item<'_>) -> Shape {
    let row = item.row;
    let closed = |points: &[V]| Shape { points: points.to_vec(), closed: true };
    let mut shape = match GROUPS[item.group].0.to_bytes() {
        b"walls" => strip(row, 0., length(row.direction())),
        b"openings" => {
            let (at, half) = (row.num(c"offset"), row.num(c"width") / 2.);
            strip(item.host, at - half, at + half)
        }
        b"stairs" => {
            let Bounds { lo, hi, .. } = stair_profile(plan, row).box_;
            closed(&[lo, v(hi.x, lo.y), hi, v(lo.x, hi.y)])
        }
        b"piers" => closed(PierOutline::read(row).points()),
        b"skylights" => {
            let roof = plan.field(c"roofPlanes").find_id(row.text(c"planeId"));
            closed(SkyOutline::read(row, roof).points())
        }
        b"wires" => {
            let objects = plan.field(c"objects");
            let mut points: Vec<V> = [c"from", c"to"]
                .iter()
                .map(|key| objects.find_id(row.text(key)))
                .filter(|o| !o.is_null())
                .map(PlanRef::xy)
                .collect();
            points.extend(field_points(row));
            Shape { points, closed: false }
        }
        group => {
            let path = [c"pts", c"outline", c"path"]
                .iter()
                .map(|key| row.field(key))
                .find(|list| list.count() > 1);
            if let Some(path) = path {
                let area = matches!(
                    group,
                    b"decks" | b"slabs" | b"paved" | b"roofPlanes" | b"ceilingPlanes" | b"countertops"
                );
                Shape {
                    points: path.children().take(SHAPE_POINTS).map(PlanRef::xy).collect(),
                    closed: area && path.count() > 2,
                }
            } else if row.has(c"up") && row.has(c"depth") && row.has(c"a") {
                closed(&plane_outline(row))
            } else if row.has(c"a") && row.has(c"b") {
                Shape {
                    points: vec![row.point(c"a"), row.point(c"b")],
                    closed: false,
                }
            } else if row.has(c"x") && row.num(c"width") > 0. && row.num(c"depth") > 0. {
                closed(&footprint_points(
                    row.xy(),
                    row.num(c"rotation"),
                    row.num(c"width"),
                    row.num(c"depth"),
                ))
            } else {
                closed(&footprint_points(item.at, 0., 6., 6.))
            }
        }
    };
    shape.points.retain(|&p| usable(p));
    shape
}

fn item_name(plan: PlanRef<'_>, library: PlanRef<'_>, item: &Item<'_>, length: f64) -> String {
    let row = item.row;
    let words = |text: &CStr| {
        let text = text.to_string_lossy();
        text.chars().filter(|c| !c.is_control()).take(80).collect::<String>()
    };
    let measure = |n: f64| plan_length_text(plan, n);
    match item.group {
        WALLS => format!("Wall {}", measure(length)),
        OPENINGS => {
            let kind = match row.text(c"kind").to_bytes() {
                b"window" => "Window",
                b"door" => "Door",
                _ => "Opening",
            };
            format!("{kind} {} x {}", measure(row.num(c"width")), measure(row.num(c"height")))
        }
        group => {
            let own = words(row.text(c"name"));
            if !own.is_empty() {
                return own;
            }
            let known = if row.has(c"catalogId") {
                words(catalog_definition(library, row).text(c"name"))
            } else {
                String::new()
            };
            if known.is_empty() { GROUPS[group].1.into() } else { known }
        }
    }
}

/// Fields that say where a label is or how an item is filed, not what it is.
fn cosmetic(key: &CStr) -> bool {
    let key = key.to_bytes();
    key.starts_with(b"label")
        || matches!(
            key,
            b"id" | b"levelId" | b"wallId" | b"offset" | b"x" | b"y" | b"at" | b"layer" | b"name"
                | b"note" | b"notes" | b"comment" | b"mark" | b"tag" | b"schedule" | b"scheduleId"
                | b"locked" | b"hidden" | b"group" | b"groupId" | b"typeAuto" | b"seq" | b"code"
        )
}

fn blank(value: PlanRef<'_>) -> bool {
    match value.kind() {
        NUMBER | J_BOOL => value.scalar_number() == 0.,
        STRING => value.as_text().is_empty(),
        ARRAY | OBJECT => value.count() == 0,
        _ => true,
    }
}

/// Changed fields that matter. A missing field equals an empty one.
fn differences(old: PlanRef<'_>, new: PlanRef<'_>) -> Vec<CString> {
    let mut fields = changed_fields(old, new);
    fields.retain(|key| !cosmetic(key) && !(blank(old.field(key)) && blank(new.field(key))));
    fields
}

fn say_fields(fields: &[CString], moved: bool, resized: bool) -> Vec<&'static str> {
    let mut words = vec![];
    let mut add = |word| {
        if !words.contains(&word) {
            words.push(word);
        }
    };
    for field in fields {
        match field.to_bytes() {
            b"pts" | b"outline" | b"path" | b"points" | b"a" | b"b" | b"baseA" | b"baseB"
            | b"center" => {
                if !moved || resized {
                    add("Shape changed")
                }
            }
            b"rotation" | b"up" => add("Turned"),
            b"width" | b"depth" | b"height" | b"length" | b"thickness" | b"sill" | b"rise"
            | b"pitch" | b"size" => add("Size changed"),
            b"catalogId" | b"typeId" | b"style" | b"kind" | b"type" | b"shape" => {
                add("Type changed")
            }
            b"material" | b"materials" | b"finish" | b"color" => add("Finish changed"),
            _ => add("Details changed"),
        }
    }
    words
}

struct Segment {
    item: usize,
    a: V,
    u: V,
    len: f64,
    thick: f64,
    lo: f64,
    hi: f64,
}

/// The walls of one floor, sorted by their left end.
#[derive(Default)]
struct WallLines {
    list: Vec<Segment>,
    longest: f64,
}

fn wall_lines<'a>(items: &[Item<'a>], skip: impl Fn(&Item<'a>) -> bool) -> HashMap<&'a CStr, WallLines> {
    let mut floors: HashMap<&CStr, WallLines> = HashMap::new();
    for (index, item) in items.iter().enumerate() {
        if item.group != WALLS || skip(item) {
            continue;
        }
        let (a, d) = (item.row.point(c"a"), item.row.direction());
        let (lo, hi) = (a.x.min(a.x + d.x), a.x.max(a.x + d.x));
        let floor = floors.entry(item.floor).or_default();
        floor.longest = floor.longest.max(hi - lo);
        floor.list.push(Segment {
            item: index,
            a,
            u: unit(d),
            len: length(d),
            thick: item.row.num(c"thickness"),
            lo,
            hi,
        });
    }
    for floor in floors.values_mut() {
        floor.list.sort_by(|a, b| a.lo.total_cmp(&b.lo));
    }
    floors
}

/// Stretches of a wall that other walls also stand on, with the other wall.
fn covered(wall: &Segment, others: &WallLines, steps: &mut usize) -> Vec<(f64, f64, usize)> {
    let reach = 12. + wall.thick;
    let first = others.list.partition_point(|o| o.lo < wall.lo - others.longest - reach);
    let mut out = vec![];
    for other in &others.list[first..] {
        if other.lo > wall.hi + reach || *steps == 0 {
            break;
        }
        *steps -= 1;
        if other.len < SHORT || dot(wall.u, other.u).abs() < 0.99 {
            continue;
        }
        // Position along the wall and distance beside it, for both ends.
        let place = |p: V| (dot(sub(p, wall.a), wall.u), cross(wall.u, sub(p, wall.a)));
        let mut ends = [place(other.a), place(add(other.a, mul(other.u, other.len)))];
        ends.sort_by(|a, b| a.0.total_cmp(&b.0));
        let [(t0, d0), (t1, d1)] = ends;
        let (from, to) = (t0.max(0.), t1.min(wall.len));
        if to - from < 0.01 {
            continue;
        }
        let beside = |t: f64| (d0 + (d1 - d0) * (t - t0) / (t1 - t0)).abs();
        // A thicker wall can keep one of its faces in place.
        let near = NEAR + (wall.thick - other.thick).abs() / 2.;
        if beside(from) <= near && beside(to) <= near {
            out.push((from, to, other.item));
        }
    }
    out
}

/// Join stretches, and divide a wall into what they cover and what they do not.
fn divide(mut parts: Vec<(f64, f64)>, len: f64) -> (Pieces, Pieces) {
    parts.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut inside: Pieces = vec![];
    for (from, to) in parts {
        let from = if from < SHORT { 0. } else { from };
        let to = if to > len - SHORT { len } else { to };
        match inside.last_mut() {
            Some(last) if from <= last.1 + SHORT => last.1 = last.1.max(to),
            _ => inside.push((from, to)),
        }
    }
    inside.retain(|(a, b)| b - a > SHORT);
    let mut outside = vec![];
    let mut at = 0.;
    for &(from, to) in inside.iter().chain([&(len, len)]) {
        if from - at > SHORT {
            outside.push((at, from));
        }
        at = to;
    }
    (inside, outside)
}

fn total(pieces: &[(f64, f64)]) -> f64 {
    pieces.iter().map(|(a, b)| b - a).sum()
}

pub(super) struct Drawings<'a> {
    pub(super) existing: PlanRef<'a>,
    /// The existing condition as saved, before this version updated it.
    pub(super) saved: PlanRef<'a>,
    pub(super) proposed: PlanRef<'a>,
    pub(super) library: PlanRef<'a>,
}

struct Work<'a> {
    from: Drawings<'a>,
    choices: &'a Choices,
    saved: Vec<Option<HashMap<&'a CStr, PlanRef<'a>>>>,
    model: Model,
}

impl<'a> Work<'a> {
    fn choice(&self, item: &Item<'_>) -> Option<State> {
        self.choices.get(item.row.id()).copied()
    }

    /// An item saved just now can lack values that opening a plan fills in.
    fn differences(&mut self, old: &Item<'a>, new: &Item<'a>) -> Vec<CString> {
        let fields = differences(old.row, new.row);
        if fields.is_empty() {
            return fields;
        }
        let list = self.from.saved.field(GROUPS[old.group].0);
        let saved = self.saved[old.group].get_or_insert_with(|| by_id(list));
        match saved.get(old.row.id()) {
            Some(&row) if differences(row, new.row).is_empty() => vec![],
            _ => fields,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn add(
        &mut self,
        item: &Item<'a>,
        side: Side,
        state: State,
        by_hand: bool,
        detail: String,
        length: f64,
        old: Vec<Shape>,
        work: Vec<Shape>,
    ) {
        let plan = if side == Side::Existing { self.from.existing } else { self.from.proposed };
        let (group, row) = (GROUPS[item.group].0, item.row);
        let usual = group_layer_name(self.from.library, plan, group, row);
        let layer = assigned_layer(self.from.proposed, group, row, Some(usual)).unwrap_or(usual);
        self.model.rows.push(Row {
            group: item.group,
            id: row.id().to_owned(),
            floor: item.floor.to_owned(),
            layer: layer.to_owned(),
            name: item_name(plan, self.from.library, item, length),
            detail,
            state,
            side,
            by_hand,
            part: false,
            old,
            work,
        });
    }

    /// The row just added covers only a part of its wall.
    fn mark_part(&mut self) {
        if let Some(row) = self.model.rows.last_mut() {
            row.part = true;
        }
    }

    fn pair(&mut self, old: &Item<'a>, new: &Item<'a>) {
        let choice = self.choice(new).or_else(|| self.choice(old));
        let (mut words, mut moved) = (vec![], false);
        if choice.is_none_or(|c| c == State::Altered) {
            let distance = dist(old.at, new.at);
            moved = distance > STILL || old.floor != new.floor;
            if old.floor != new.floor {
                words.push("Moved to another floor".to_string());
            } else if moved {
                words.push(format!("Moved {}", plan_length_text(self.from.proposed, distance)));
            }
            let resized = dist(old.size, new.size) > STILL;
            let fields = self.differences(old, new);
            words.extend(say_fields(&fields, moved, resized).into_iter().map(String::from));
        }
        let state = choice.unwrap_or(if words.is_empty() { State::Remain } else { State::Altered });
        let ids = (old.row.id().to_owned(), new.row.id().to_owned());
        let (mut before, mut after) = (vec![], vec![]);
        match state {
            State::Remain => {}
            State::Demolish => {
                before.push(shape(self.from.existing, old));
                self.model.sets.gone.insert(ids.0);
                self.model.sets.unbuilt.insert(ids.1);
            }
            State::New => {
                before.push(shape(self.from.existing, old));
                after.push(shape(self.from.proposed, new));
                words.push("Replaced with new".into());
                self.model.sets.gone.insert(ids.0);
            }
            State::Altered => {
                after.push(shape(self.from.proposed, new));
                if moved {
                    before.push(shape(self.from.existing, old));
                    self.model.sets.gone.insert(ids.0);
                }
            }
        }
        self.add(new, Side::Both, state, choice.is_some(), words.join(", "), 0., before, after);
    }

    fn single(&mut self, item: &Item<'a>, side: Side) {
        let usual = if side == Side::Existing { State::Demolish } else { State::New };
        let choice = self.choice(item).filter(|c| [usual, State::Remain].contains(c));
        let state = choice.unwrap_or(usual);
        let id = item.row.id().to_owned();
        let (mut before, mut after, mut detail) = (vec![], vec![], "");
        let sets = &mut self.model.sets;
        match (state, side) {
            (State::Remain, Side::Existing) => {
                detail = "Not in the proposed drawing";
                sets.ignored.insert(id);
            }
            (State::Remain, _) => {
                detail = "Not in the existing condition";
                sets.present.insert(id);
            }
            (_, Side::Existing) => {
                sets.gone.insert(id);
                before.push(shape(self.from.existing, item));
            }
            _ => after.push(shape(self.from.proposed, item)),
        }
        self.add(item, side, state, choice.is_some(), detail.into(), 0., before, after);
    }

    fn walls(&mut self, old: &[Item<'a>], new: &[Item<'a>], steps: &mut usize) {
        // Replacing or removing a wall by hand means it is not the same wall.
        let replaced = |c: Option<State>| matches!(c, Some(State::Demolish | State::New));
        let choices = self.choices;
        let skip = |item: &Item<'_>| replaced(choices.get(item.row.id()).copied());
        let (before, after) = (wall_lines(old, |_| false), wall_lines(new, |_| false));
        let (old_lines, new_lines) = (wall_lines(old, skip), wall_lines(new, skip));
        // Proposed walls marked to go are listed instead of what they stand on.
        let marked = wall_lines(new, |item| {
            choices.get(item.row.id()) != Some(&State::Demolish)
        });
        let none = WallLines::default();
        let mut whole: HashMap<&CStr, usize> = HashMap::new();
        for (floor, lines) in &before {
            let others = new_lines.get(floor).unwrap_or(&none);
            for wall in lines.list.iter().filter(|w| w.len >= SHORT) {
                let item = &old[wall.item];
                let id = item.row.id();
                let choice = self.choice(item);
                let parts = if replaced(choice) { vec![] } else { covered(wall, others, steps) };
                let (kept, lost) = divide(parts.iter().map(|p| (p.0, p.1)).collect(), wall.len);
                if lost.is_empty() {
                    continue;
                }
                if choice == Some(State::Remain) {
                    let part = !kept.is_empty();
                    if kept.is_empty() {
                        self.model.sets.ignored.insert(id.to_owned());
                    } else {
                        self.model.sets.counted.insert(id.to_owned(), kept);
                    }
                    let detail = "Not in the proposed drawing".to_string();
                    self.add(item, Side::Existing, State::Remain, true, detail, total(&lost), vec![], vec![]);
                    if part {
                        self.mark_part();
                    }
                    continue;
                }
                let over = covered(wall, marked.get(floor).unwrap_or(&none), steps);
                let same = over.iter().any(|&(_, _, i)| new[i].row.id() == id);
                let (_, unlisted) = divide(over.iter().map(|p| (p.0, p.1)).collect(), wall.len);
                let listed = !same
                    && lost.iter().all(|&(a, b)| {
                        unlisted.iter().all(|&(from, to)| b.min(to) - a.max(from) <= SHORT)
                    });
                if kept.is_empty() {
                    if listed {
                        self.model.sets.gone.insert(id.to_owned());
                    } else {
                        whole.insert(id, wall.item);
                    }
                    continue;
                }
                if listed {
                    self.model.sets.kept.insert(id.to_owned(), kept);
                    continue;
                }
                let detail = format!("Part of {}", plan_length_text(self.from.existing, wall.len));
                let shapes = lost.iter().map(|&(a, b)| strip(item.row, a, b)).collect();
                self.add(item, Side::Existing, State::Demolish, false, detail, total(&lost), shapes, vec![]);
                self.mark_part();
                self.model.sets.kept.insert(id.to_owned(), kept);
            }
        }
        for (floor, lines) in &after {
            let others = old_lines.get(floor).unwrap_or(&none);
            for wall in lines.list.iter().filter(|w| w.len >= SHORT) {
                let item = &new[wall.item];
                let id = item.row.id();
                let choice = self.choice(item);
                let parts = if replaced(choice) { vec![] } else { covered(wall, others, steps) };
                let (kept, added) = divide(parts.iter().map(|p| (p.0, p.1)).collect(), wall.len);
                let all = || vec![strip(item.row, 0., wall.len)];
                // The same wall somewhere else, or replaced where it was.
                let before = if kept.is_empty() { whole.remove(id) } else { None };
                if let Some(before) = before {
                    let old = &old[before];
                    let was = vec![strip(old.row, 0., length(old.row.direction()))];
                    self.model.sets.gone.insert(id.to_owned());
                    let (state, detail, work) = match choice {
                        Some(State::Demolish) => {
                            self.model.sets.unbuilt.insert(id.to_owned());
                            (State::Demolish, String::new(), vec![])
                        }
                        Some(State::New) => (State::New, "Replaced with new".into(), all()),
                        _ => (State::Altered, "Moved".into(), all()),
                    };
                    self.add(item, Side::Both, state, choice.is_some(), detail, wall.len, was, work);
                    continue;
                }
                if choice == Some(State::Demolish) {
                    // The existing wall below it is listed on its own.
                    self.model.sets.unbuilt.insert(id.to_owned());
                    self.add(item, Side::Both, State::Demolish, true, String::new(), wall.len, all(), vec![]);
                    continue;
                }
                if choice == Some(State::Remain) {
                    if !added.is_empty() {
                        self.model.sets.found.insert(id.to_owned(), added);
                    }
                    let side = if kept.is_empty() { Side::Proposed } else { Side::Both };
                    self.add(item, side, State::Remain, true, String::new(), wall.len, vec![], vec![]);
                    continue;
                }
                if kept.is_empty() {
                    let (by_hand, side) = match choice {
                        Some(State::New) => (true, Side::Both),
                        _ => (false, Side::Proposed),
                    };
                    self.add(item, side, State::New, by_hand, String::new(), wall.len, vec![], all());
                    continue;
                }
                if !added.is_empty() {
                    let detail = format!("Part of {}", plan_length_text(self.from.proposed, wall.len));
                    let shapes = added.iter().map(|&(a, b)| strip(item.row, a, b)).collect();
                    self.add(item, Side::Both, State::New, false, detail, total(&added), vec![], shapes);
                    self.mark_part();
                }
                let host = parts.iter().max_by(|a, b| (a.1 - a.0).total_cmp(&(b.1 - b.0)));
                let words = host.map_or(vec![], |&(_, _, i)| self.wall_changes(&old[i], item));
                let altered = choice == Some(State::Altered) || !words.is_empty();
                if altered || added.is_empty() {
                    let (state, work) = if altered {
                        let shapes = kept.iter().map(|&(a, b)| strip(item.row, a, b)).collect();
                        (State::Altered, shapes)
                    } else {
                        (State::Remain, vec![])
                    };
                    let detail = words.join(", ");
                    self.add(item, Side::Both, state, choice.is_some(), detail, total(&kept), vec![], work);
                }
            }
        }
        for index in whole.into_values() {
            let item = &old[index];
            let length = length(item.row.direction());
            let by_hand = self.choice(item).is_some();
            let shapes = vec![strip(item.row, 0., length)];
            self.model.sets.gone.insert(item.row.id().to_owned());
            self.add(item, Side::Existing, State::Demolish, by_hand, String::new(), length, shapes, vec![]);
        }
    }

    fn wall_changes(&mut self, old: &Item<'a>, new: &Item<'a>) -> Vec<&'static str> {
        let same_way = dot(old.row.direction(), new.row.direction()) > 0.;
        let mut fields = self.differences(old, new);
        if old.row.id() != new.row.id() || !same_way {
            // The two sides or the inner parts of a split wall can differ.
            let basic = [c"thickness", c"height", c"typeId", c"kind"];
            fields.retain(|key| basic.contains(&key.as_c_str()));
        }
        fields.retain(|key| !matches!(key.to_bytes(), b"a" | b"b"));
        say_fields(&fields, false, false)
    }

    fn others(&mut self, old: &[Item<'a>], new: &[Item<'a>], steps: &mut usize) {
        let index: HashMap<_, _> = old
            .iter()
            .enumerate()
            .filter(|(_, item)| item.group != WALLS)
            .map(|(i, item)| ((item.group, item.row.id()), i))
            .collect();
        let mut used = vec![false; old.len()];
        let mut pairs: Vec<Option<usize>> = vec![None; new.len()];
        for (item, pair) in new.iter().zip(&mut pairs) {
            *pair = index.get(&(item.group, item.row.id())).copied().filter(|&i| !used[i]);
            if let Some(i) = *pair {
                used[i] = true;
            }
        }
        // An imported as-built drawing or a copied item has other IDs.
        let cell = |item: &Item<'_>, dx: i64, dy: i64| {
            let [x, y] = [item.at.x, item.at.y].map(|n| (n / (4. * NEAR)).floor() as i64);
            (item.group, item.floor.to_owned(), x + dx, y + dy)
        };
        let mut cells: HashMap<_, Vec<usize>> = HashMap::new();
        for (i, item) in old.iter().enumerate() {
            if item.group != WALLS && !used[i] {
                cells.entry(cell(item, 0, 0)).or_default().push(i);
            }
        }
        for (item, pair) in new.iter().zip(&mut pairs) {
            if item.group == WALLS || pair.is_some() || cells.is_empty() {
                continue;
            }
            let mut best: Option<(f64, usize)> = None;
            for (dx, dy) in (-1..=1).flat_map(|x| (-1..=1).map(move |y| (x, y))) {
                for &i in cells.get(&cell(item, dx, dy)).into_iter().flatten() {
                    if *steps == 0 {
                        break;
                    }
                    *steps -= 1;
                    let kinds = [c"catalogId", c"kind", c"type", c"shape"];
                    let same = kinds.iter().all(|k| old[i].row.text(k) == item.row.text(k));
                    let away = dist(old[i].at, item.at) + dist(old[i].size, item.size);
                    if same && !used[i] && away <= NEAR && best.is_none_or(|(d, _)| away < d) {
                        best = Some((away, i));
                    }
                }
            }
            if let Some((_, i)) = best {
                used[i] = true;
                *pair = Some(i);
            }
        }
        for (item, pair) in new.iter().zip(pairs).filter(|(item, _)| item.group != WALLS) {
            match pair {
                Some(i) => self.pair(&old[i], item),
                None => self.single(item, Side::Proposed),
            }
        }
        for (item, _) in old.iter().zip(used).filter(|(item, used)| item.group != WALLS && !used) {
            self.single(item, Side::Existing);
        }
    }
}

pub(super) fn classify(from: Drawings<'_>, choices: &Choices) -> Model {
    let (old, new) = (read_items(from.existing), read_items(from.proposed));
    let floors = by_order(from.proposed);
    let mut steps = STEPS;
    let mut work = Work {
        from,
        choices,
        saved: GROUPS.iter().map(|_| None).collect(),
        model: Model::default(),
    };
    work.walls(&old, &new, &mut steps);
    work.others(&old, &new, &mut steps);
    let mut model = work.model;
    model.limited = steps == 0;
    model.rows.sort_by(|a, b| {
        let key = |r: &Row| (r.state as usize, floors.get(&r.floor).copied(), r.group);
        key(a).cmp(&key(b)).then_with(|| a.name.cmp(&b.name)).then_with(|| a.id.cmp(&b.id))
    });
    model
}

fn by_order(plan: PlanRef<'_>) -> HashMap<CString, usize> {
    let levels = plan.field(c"levels").children().enumerate();
    levels.map(|(i, level)| (level.id().to_owned(), i)).collect()
}
