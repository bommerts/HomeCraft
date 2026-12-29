//! Pairs the items of two drawings and lists what was added, removed and
//! changed. Items pair by ID. The rest pair by kind and shape, or by a name
//! that only one of them has, and only when there is no other good match.
use super::words::{self, clip, group_name, plain, sentence, sheet_name, string, Version, Words};
use crate::compare::{Mark, Outline};
use crate::redlines::count_text;
use crate::*;
use std::{
    collections::{HashMap, HashSet},
    ffi::{CStr, CString},
};

pub(super) const KINDS: [&str; 23] = [
    "Floors",
    "Walls",
    "Doors and windows",
    "Rooms",
    "Cabinets",
    "Objects",
    "Roofs and ceilings",
    "Stairs and railings",
    "Framing",
    "Foundation",
    "Decks and site",
    "Trim and counters",
    "Electrical and pipes",
    "Notes",
    "Dimensions",
    "CAD",
    "Schedules",
    "Cameras",
    "Pages",
    "Page items",
    "Title block and revisions",
    "Settings",
    "Types and materials",
];

fn kind_of(group: &CStr) -> usize {
    match group.to_bytes() {
        b"levels" => 0,
        b"walls" | b"wallRegions" => 1,
        b"openings" => 2,
        b"roomTags" | b"livingAreaLabels" => 3,
        b"objects" => 5,
        b"roofPlanes" | b"ceilingPlanes" | b"gableLines" | b"dormers" | b"skylights" => 6,
        b"stairs" => 7,
        b"framingLines" | b"framingMembers" | b"beams" => 8,
        b"foundation" | b"slabs" | b"piers" => 9,
        b"paved" | b"decks" | b"propertyLines" | b"fences" | b"terrainWalls" | b"terrain"
        | b"terrain.points" | b"terrain.lines" | b"terrain.modifiers" | b"terrain.breaks" => 10,
        b"moldingPolylines" | b"cornerTrims" | b"countertops" | b"backsplashes" => 11,
        b"wires" | b"mepRuns" => 12,
        b"annotations" => 13,
        b"dimensions" => 14,
        b"cadShapes" | b"cadBlocks" | b"cadBlockDefs" | b"cadImports" => 15,
        b"planSchedules" | b"scheduleSpecs" => 16,
        b"cameras" | b"walkPaths" | b"sunAngles" => 17,
        b"sheets" => 18,
        b"items" => 19,
        b"titleBlock" | b"revisions" | b"defaults" => 20,
        b"settings" => 21,
        _ => 22,
    }
}

/// How the drawing is shown, files kept beside it, prices, and other lists
/// that do not change what is drawn.
const LEFT_OUT: [&CStr; 24] = [
    c"layerSets",
    c"layers3d",
    c"layerLocks",
    c"activeLayerSet",
    c"framingOverview",
    c"framingRetained",
    c"rendering",
    c"renderBackdrops",
    c"renderViews",
    c"redlines",
    c"sunShadows",
    c"materialsLists",
    c"materialsListRows",
    c"costs",
    c"estimateSettings",
    c"lightSets",
    c"layoutImages",
    c"cadData",
    c"mepAuto",
    c"mepLayerSets",
    c"levels",
    c"undo",
    c"materials",
    c"objectLayers",
];

const DEFINITIONS: [&CStr; 5] = [
    c"wallTypes",
    c"customMaterials",
    c"cadBlockDefs",
    c"textures",
    c"userLayers",
];

/// Tools, views and lists of recent choices that are stored with a drawing.
const QUIET_SETTINGS: [&CStr; 22] = [
    c"recent",
    c"libraryBrowser",
    c"lock",
    c"current",
    c"displayGrid",
    c"grid",
    c"gridSnaps",
    c"angleSnaps",
    c"objectSnaps",
    c"snapRadius",
    c"resizeIncrement",
    c"cameraDefaults",
    c"framingAuto",
    c"autoRoof",
    c"autoMergeCollinearWalls",
    c"autoDoorThreshold",
    c"autoDimSig",
    c"bounces",
    c"samples",
    c"quality",
    c"technique",
    c"techniques",
];

/// Listed changes of one comparison. Two unrelated drawings can have more
/// than anyone will read.
pub(super) const LISTED: usize = 5000;
/// Compared pairs of one kind on one floor when matching by shape.
const TRIES: usize = 4_000_000;
/// Rows of one list that are compared.
const ROWS: usize = 200_000;
/// Floors, and sheets, that are compared. Each is checked against the others.
const PAGES: usize = 2048;
/// Settings that are compared. Each is looked up by name.
const SETTINGS: usize = 4096;
/// Sheet items are matched at this scale, so the limits suit both.
const PAPER: f64 = 48.;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum Place {
    Project,
    Floor(usize),
    Sheet(usize),
}

pub(super) struct Change {
    pub(super) mark: Mark,
    pub(super) kind: usize,
    pub(super) group: CString,
    pub(super) place: Place,
    /// The item in the older and the newer drawing. Empty where it has none.
    pub(super) ids: [CString; 2],
    pub(super) name: String,
    pub(super) words: String,
    /// Where it is on its floor or sheet, in both drawings.
    pub(super) boxes: [Option<(V, V)>; 2],
    /// Its ID changed, so it was matched by its shape or name.
    pub(super) by_shape: bool,
}

/// A floor or a sheet, with its ID in each drawing that has it.
pub(super) struct Page {
    pub(super) name: String,
    pub(super) ids: [Option<CString>; 2],
}

#[derive(Default)]
pub(super) struct Report {
    pub(super) changes: Vec<Change>,
    pub(super) floors: Vec<Page>,
    pub(super) sheets: Vec<Page>,
    /// Changes past the limit of the list.
    pub(super) hidden: usize,
    /// All changes, listed or not: added, changed and removed.
    pub(super) counts: [usize; 3],
    pub(super) by_shape: usize,
    pub(super) unrelated: bool,
}

type Rows<'a> = Vec<PlanRef<'a>>;

fn rows<'a>(list: PlanRef<'a>) -> Rows<'a> {
    if list.kind() != ARRAY {
        return vec![];
    }
    let mut seen = HashSet::new();
    let fine =
        |row: &PlanRef<'a>| row.kind() == OBJECT && !row.id().is_empty() && seen.insert(row.id());
    list.children().take(ROWS).filter(fine).collect()
}

/// What an item is and where, for matching without an ID.
struct Shape {
    place: Option<usize>,
    kind: CString,
    name: CString,
    outline: Outline,
    lo: V,
    hi: V,
}

impl Shape {
    fn new(place: Option<usize>, row: PlanRef<'_>, outline: Outline) -> Self {
        let kind = [c"kind", c"role", c"catalogId", c"type"]
            .into_iter()
            .map(|key| row.text(key))
            .find(|text| !text.is_empty());
        let name = [c"text", c"name", c"title"]
            .into_iter()
            .map(|key| row.text(key))
            .find(|text| !text.is_empty());
        let (lo, hi) = extent(&outline.points).unwrap_or_default();
        Self {
            place,
            kind: kind.unwrap_or(c"").to_owned(),
            name: name.unwrap_or(c"").to_owned(),
            outline,
            lo,
            hi,
        }
    }
    fn middle(&self) -> V {
        mul(add(self.lo, self.hi), 0.5)
    }
    fn size(&self) -> f64 {
        dist(self.lo, self.hi)
    }
    fn segment(&self) -> Option<(V, V)> {
        match self.outline.points[..] {
            [a, b] if !self.outline.closed && dist(a, b) > 1. => Some((a, b)),
            _ => None,
        }
    }

    /// How far apart two items are, or None if they are not alike.
    fn distance(&self, other: &Self) -> Option<f64> {
        if self.outline.points.is_empty() || other.outline.points.is_empty() {
            return None;
        }
        let (a, b) = (self.size(), other.size());
        let shift = dist(self.middle(), other.middle());
        let reach = (a.max(b) * 0.25).clamp(6., 36.);
        let (small, large) = (a.min(b), a.max(b));
        let ends = match (self.segment(), other.segment()) {
            (Some(p), Some(q)) => Some((p, q)),
            (None, None) => None,
            _ => return None,
        };
        if let Some((p, q)) = ends {
            let (u, w) = (unit(sub(p.1, p.0)), unit(sub(q.1, q.0)));
            let parallel = cross(u, w).abs() < 0.035;
            // The same line made longer or shorter.
            let aside = cross(u, sub(q.0, p.0))
                .abs()
                .max(cross(u, sub(q.1, p.0)).abs());
            let along = |x: V| dot(u, sub(x, p.0));
            let (lo, hi) = (along(q.0).min(along(q.1)), along(q.0).max(along(q.1)));
            let shared = hi.min(dist(p.0, p.1)) - lo.max(0.);
            if parallel && aside < 6. && shared > 0.5 * small.max(1.) {
                return Some(aside + (large - small) * 0.25);
            }
            if !parallel {
                return None;
            }
        }
        let alike = large < 1. || small >= large * 0.5;
        (alike && shift <= reach).then_some(shift + (large - small) * 0.25)
    }

    /// Outlines that agree to a sixteenth, from whichever end they start.
    fn exact(&self) -> Option<(Vec<[i64; 2]>, bool)> {
        if self.outline.points.is_empty() {
            return None;
        }
        let round = |x: f64| (x * 16.).round() as i64;
        let mut points: Vec<_> = self
            .outline
            .points
            .iter()
            .map(|p| [round(p.x), round(p.y)])
            .collect();
        points.sort_unstable();
        Some((points, self.outline.closed))
    }
}

fn extent(points: &[V]) -> Option<(V, V)> {
    let first = *points.first()?;
    Some(points.iter().fold((first, first), |(lo, hi), p| {
        (
            v(lo.x.min(p.x), lo.y.min(p.y)),
            v(hi.x.max(p.x), hi.y.max(p.y)),
        )
    }))
}

#[derive(Clone, Copy)]
struct Pair {
    old: usize,
    new: usize,
    by_shape: bool,
    /// Matched by ID, or drawn exactly alike. A house that only has walls in
    /// about the same places does not count as the same house.
    sure: bool,
}

/// Pair two lists. `shape` is only asked about rows whose IDs do not match.
fn pair_rows(
    old: &Rows<'_>,
    new: &Rows<'_>,
    trust: bool,
    shape: &dyn Fn(usize, usize) -> Shape,
) -> Vec<Pair> {
    let mut pairs = vec![];
    let mut taken = vec![false; new.len()];
    let mut left: Vec<usize> = (0..old.len()).collect();
    if trust {
        let index: HashMap<&CStr, usize> =
            new.iter().enumerate().map(|(i, r)| (r.id(), i)).collect();
        left.retain(|&i| {
            let Some(&j) = index.get(old[i].id()) else {
                return true;
            };
            taken[j] = true;
            pairs.push(Pair {
                old: i,
                new: j,
                by_shape: false,
                sure: true,
            });
            false
        });
    }
    let mut right: Vec<usize> = (0..new.len()).filter(|&j| !taken[j]).collect();
    if left.is_empty() || right.is_empty() {
        return pairs;
    }
    let old_shapes: HashMap<usize, Shape> = left.iter().map(|&i| (i, shape(0, i))).collect();
    let new_shapes: HashMap<usize, Shape> = right.iter().map(|&j| (j, shape(1, j))).collect();
    let mut join = |found: Vec<(usize, usize)>,
                    sure: bool,
                    left: &mut Vec<usize>,
                    right: &mut Vec<usize>| {
        let (a, b): (HashSet<_>, HashSet<_>) = found.iter().copied().unzip();
        left.retain(|i| !a.contains(i));
        right.retain(|j| !b.contains(j));
        pairs.extend(found.into_iter().map(|(old, new)| Pair {
            old,
            new,
            by_shape: true,
            sure,
        }));
    };

    // The same shape in the same place. Stacked copies pair in order.
    let mut same: HashMap<_, (Vec<usize>, Vec<usize>)> = HashMap::new();
    for (list, shapes, side) in [(&left, &old_shapes, 0), (&right, &new_shapes, 1)] {
        for &i in list {
            let s = &shapes[&i];
            if let Some(points) = s.exact() {
                let slot = same.entry((s.place, &s.kind, points)).or_default();
                if side == 0 { &mut slot.0 } else { &mut slot.1 }.push(i);
            }
        }
    }
    let mut found: Vec<_> = same
        .into_values()
        .filter(|(a, b)| a.len() == b.len())
        .flat_map(|(a, b)| a.into_iter().zip(b))
        .collect();
    found.sort_unstable();
    join(found, true, &mut left, &mut right);

    // Nearby and alike, if each is clearly the best match of the other.
    let mut lots: HashMap<_, (Vec<usize>, Vec<usize>)> = HashMap::new();
    for &i in &left {
        let s = &old_shapes[&i];
        lots.entry((s.place, &s.kind)).or_default().0.push(i);
    }
    for &j in &right {
        let s = &new_shapes[&j];
        lots.entry((s.place, &s.kind)).or_default().1.push(j);
    }
    let mut found = vec![];
    for (a, b) in lots.values() {
        if a.len().saturating_mul(b.len()) > TRIES {
            continue;
        }
        type Best = (f64, f64, usize);
        let mut best_old: HashMap<usize, Best> = HashMap::new();
        let mut best_new: HashMap<usize, Best> = HashMap::new();
        for &i in a {
            for &j in b {
                let Some(d) = old_shapes[&i].distance(&new_shapes[&j]) else {
                    continue;
                };
                for (map, me, them) in [(&mut best_old, i, j), (&mut best_new, j, i)] {
                    let best = map
                        .entry(me)
                        .or_insert((f64::INFINITY, f64::INFINITY, them));
                    if d < best.0 {
                        *best = (d, best.0, them);
                    } else if d < best.1 {
                        best.1 = d;
                    }
                }
            }
        }
        let clear = |best: &Best| best.1 > best.0 * 1.5 + 1.;
        for (&i, best) in &best_old {
            let back = &best_new[&best.2];
            if back.2 == i && clear(best) && clear(back) {
                found.push((i, best.2));
            }
        }
    }
    found.sort_unstable();
    join(found, false, &mut left, &mut right);

    // The only item with these words on either side.
    let mut named: HashMap<_, (Vec<usize>, Vec<usize>)> = HashMap::new();
    for &i in &left {
        let s = &old_shapes[&i];
        if !s.name.is_empty() {
            named
                .entry((s.place, &s.kind, &s.name))
                .or_default()
                .0
                .push(i);
        }
    }
    for &j in &right {
        let s = &new_shapes[&j];
        if !s.name.is_empty() {
            named
                .entry((s.place, &s.kind, &s.name))
                .or_default()
                .1
                .push(j);
        }
    }
    let mut found: Vec<_> = named
        .into_values()
        .filter(|(a, b)| a.len() == 1 && b.len() == 1)
        .map(|(a, b)| (a[0], b[0]))
        .collect();
    found.sort_unstable();
    join(found, false, &mut left, &mut right);
    pairs
}

fn page_rows<'a>(list: PlanRef<'a>) -> Rows<'a> {
    let mut found = rows(list);
    found.truncate(PAGES);
    found
}

/// Pair floors or sheets by ID, then by number and name, then by order.
fn pair_pages(old: &Rows<'_>, new: &Rows<'_>, trust: bool, in_order: bool) -> Vec<Pair> {
    let mut pairs = vec![];
    let mut used = (HashSet::new(), HashSet::new());
    let words = |row: PlanRef<'_>| (row.text(c"number").to_owned(), row.text(c"name").to_owned());
    for pass in 0..4 {
        for (i, a) in old.iter().enumerate() {
            if used.0.contains(&i) {
                continue;
            }
            let (number, name) = words(*a);
            let alike = |b: PlanRef<'_>| match pass {
                0 => trust && a.id() == b.id(),
                1 => {
                    (!name.is_empty() || !number.is_empty())
                        && words(b) == (number.clone(), name.clone())
                }
                2 => !number.is_empty() && b.text(c"number") == number.as_c_str(),
                _ => !name.is_empty() && b.text(c"name") == name.as_c_str(),
            };
            let free = |j: &usize| !used.1.contains(j);
            let mut found = (0..new.len()).filter(free).filter(|&j| alike(new[j]));
            if let (Some(j), None) = (found.next(), found.next()) {
                pairs.push((i, j));
                used.0.insert(i);
                used.1.insert(j);
            }
        }
    }
    if in_order {
        let left = (0..old.len()).filter(|i| !used.0.contains(i));
        let right = (0..new.len()).filter(|j| !used.1.contains(j));
        // Leftover floors only pair if none was added or removed.
        if old.len() == new.len() {
            pairs.extend(left.zip(right));
        }
    }
    let pair = |(i, j): (usize, usize)| Pair {
        old: i,
        new: j,
        by_shape: old[i].id() != new[j].id(),
        sure: true,
    };
    pairs.sort_by_key(|p| p.1);
    pairs.into_iter().map(pair).collect()
}

/// Rows with the same ID in two unrelated drawings are not the same item.
/// Check whether matching IDs are also in about the same places.
fn ids_agree(before: &Version<'_>, after: &Version<'_>) -> bool {
    let project = |v: &Version<'_>| v.plan.text(c"ifcProjectId").to_owned();
    let (a, b) = (project(before), project(after));
    if !a.is_empty() && a == b {
        return true;
    }
    let (mut both, mut close) = (0, 0);
    for group in [
        c"walls",
        c"openings",
        c"objects",
        c"roofPlanes",
        c"cadShapes",
        c"annotations",
    ] {
        let old = rows(before.plan.field(group));
        let index: HashMap<&CStr, PlanRef<'_>> = old.iter().map(|r| (r.id(), *r)).collect();
        for row in rows(after.plan.field(group)).into_iter().take(5000) {
            let Some(&was) = index.get(row.id()) else {
                continue;
            };
            let a = Shape::new(None, was, before.outlines.of(group, was));
            let b = Shape::new(None, row, after.outlines.of(group, row));
            both += 1;
            close += usize::from(a.distance(&b).is_some());
        }
    }
    both < 5 || close * 5 >= both
}

struct Differ<'c, 'a> {
    sides: [&'c Version<'a>; 2],
    ids: HashMap<CString, CString>,
    floors: [HashMap<CString, usize>; 2],
    trust: bool,
    format: LengthFormat,
    metric: bool,
    report: Report,
    /// Items surely on both sides, for judging whether the files are related.
    matched: usize,
    totals: [usize; 2],
}

impl<'a> Differ<'_, 'a> {
    fn floor_of(&self, side: usize, row: PlanRef<'_>) -> Option<usize> {
        let version = self.sides[side];
        let mut level = row.text(c"levelId");
        if level.is_empty() {
            let wall = version.outlines.wall(row.text(c"wallId"));
            let roof = || {
                let id = row.text(c"planeId");
                (!id.is_empty()).then(|| version.plan.field(c"roofPlanes").find_id(id))
            };
            level = wall.or_else(roof).map_or(c"", |host| host.text(c"levelId"));
        }
        self.floors[side].get(level).copied()
    }

    fn words(&self, limit: f64) -> Words<'_, 'a> {
        Words {
            before: self.sides[0],
            after: self.sides[1],
            ids: &self.ids,
            format: self.format,
            metric: self.metric,
            limit,
        }
    }

    fn push(&mut self, change: Change) {
        let slot = match change.mark {
            Mark::Added => 0,
            Mark::Changed => 1,
            Mark::Removed => 2,
        };
        self.report.counts[slot] += 1;
        if self.report.changes.len() >= LISTED {
            self.report.hidden += 1;
            return;
        }
        self.report.by_shape += usize::from(change.by_shape);
        self.report.changes.push(change);
    }

    /// Where an item is drawn, including the whole of a note or dimension.
    fn location(&self, side: usize, group: &CStr, row: PlanRef<'_>) -> Option<(V, V)> {
        let version = self.sides[side];
        if group == c"items" {
            let far = add(row.xy(), v(row.num(c"w"), row.num(c"h")));
            return extent(&[row.xy(), far]);
        }
        if group == c"annotations" && row.is(c"kind", c"text") {
            return extent(&NoteLayout::new(version.library, version.plan, row).corners());
        }
        if group == c"dimensions" {
            let b = DimensionLayout::new(version.library, version.plan, row).bounds();
            return b.valid.then_some((b.lo, b.hi));
        }
        extent(&version.outlines.of(group, row).points)
    }

    fn kind(&self, side: usize, group: &CStr, row: PlanRef<'_>) -> usize {
        let cabinet = group == c"objects" && !cabinet_spec(self.sides[side].library, row).is_null();
        if cabinet {
            4
        } else {
            kind_of(group)
        }
    }

    /// Pair one list, and remember which IDs its items have now.
    fn pair(&mut self, group: &CStr, lists: &[Rows<'a>; 2]) -> Vec<Pair> {
        let on_sheet = group == c"items";
        let shape = |side: usize, i: usize| {
            let row = lists[side][i];
            let outline = if on_sheet {
                let at = mul(row.xy(), PAPER);
                let far = add(at, mul(v(row.num(c"w"), row.num(c"h")), PAPER));
                Outline {
                    points: vec![at, v(far.x, at.y), far, v(at.x, far.y)],
                    closed: true,
                }
            } else {
                self.sides[side].outlines.of(group, row)
            };
            Shape::new(self.floor_of(side, row), row, outline)
        };
        let pairs = pair_rows(&lists[0], &lists[1], self.trust, &shape);
        for p in &pairs {
            remember(&mut self.ids, lists[0][p.old], lists[1][p.new]);
        }
        pairs
    }

    /// Compare one list. `place` fixes the sheet of a sheet item.
    fn list(
        &mut self,
        group: &CStr,
        lists: &[Rows<'a>; 2],
        pairs: &[Pair],
        place: Option<Place>,
        extra: &mut HashMap<CString, Vec<String>>,
    ) {
        // Every drawing has the same standard schedules and settings, so only
        // items that are drawn say whether two of them are related.
        if (1..=15).contains(&kind_of(group)) {
            self.matched += pairs.iter().filter(|p| p.sure).count();
            self.totals[0] += lists[0].len();
            self.totals[1] += lists[1].len();
        }
        let mut used = [vec![false; lists[0].len()], vec![false; lists[1].len()]];
        let limit = if group == c"items" {
            words::PAPER_NEAR
        } else {
            words::NEAR
        };
        for p in pairs {
            used[0][p.old] = true;
            used[1][p.new] = true;
            let (a, b) = (lists[0][p.old], lists[1][p.new]);
            let mut found = self.words(limit).item(group, a, b);
            found.extend(extra.remove(b.id()).unwrap_or_default());
            if found.is_empty() {
                continue;
            }
            let change = Change {
                mark: Mark::Changed,
                kind: self.kind(1, group, b),
                group: group.to_owned(),
                place: place.unwrap_or_else(|| self.place(1, b)),
                ids: [a.id().to_owned(), b.id().to_owned()],
                name: self.sides[1].name(group, b),
                words: sentence(&found),
                boxes: [self.location(0, group, a), self.location(1, group, b)],
                by_shape: p.by_shape,
            };
            self.push(change);
        }
        // Definitions come and go with the items that use them. Those items
        // are listed, and a definition by itself draws nothing.
        if DEFINITIONS.contains(&group) {
            return;
        }
        for (side, mark) in [(1, Mark::Added), (0, Mark::Removed)] {
            let rest = lists[side]
                .iter()
                .zip(&used[side])
                .filter(|(_, used)| !**used);
            let rest: Vec<_> = rest.map(|(row, _)| *row).collect();
            self.single(side, mark, group, &rest, place);
        }
    }

    fn place(&self, side: usize, row: PlanRef<'_>) -> Place {
        self.floor_of(side, row)
            .map_or(Place::Project, Place::Floor)
    }

    /// Items on one side only. Many on one floor become a single row.
    fn single(
        &mut self,
        side: usize,
        mark: Mark,
        group: &CStr,
        rows: &[PlanRef<'a>],
        place: Option<Place>,
    ) {
        let limit = if group == c"framingMembers" { 12 } else { 300 };
        let mut lots: Vec<(Place, Vec<PlanRef<'a>>)> = vec![];
        for &row in rows {
            let place = place.unwrap_or_else(|| self.place(side, row));
            // A floor that is itself new or gone is listed once.
            if let Place::Floor(floor) = place {
                if self.report.floors[floor].ids[1 - side].is_none() {
                    continue;
                }
            }
            match lots.iter_mut().find(|(at, _)| *at == place) {
                Some((_, lot)) => lot.push(row),
                None => lots.push((place, vec![row])),
            }
        }
        let blank = |id: &CStr| {
            let mut ids = [CString::default(), CString::default()];
            ids[side] = id.to_owned();
            ids
        };
        let verb = if mark == Mark::Added {
            "added"
        } else {
            "removed"
        };
        for (place, lot) in lots {
            let mut boxes = [None, None];
            if lot.len() > limit {
                let mut all: Vec<V> = vec![];
                for row in &lot {
                    all.extend(
                        self.location(side, group, *row)
                            .into_iter()
                            .flat_map(|(a, b)| [a, b]),
                    );
                }
                boxes[side] = extent(&all);
                self.push(Change {
                    mark,
                    kind: kind_of(group),
                    group: group.to_owned(),
                    place,
                    ids: blank(c""),
                    name: group_name(group).to_owned(),
                    words: format!("{} {verb}", many(lot.len(), group_name(group))),
                    boxes,
                    by_shape: false,
                });
                continue;
            }
            for row in lot {
                boxes[side] = self.location(side, group, row);
                let change = Change {
                    mark,
                    kind: self.kind(side, group, row),
                    group: group.to_owned(),
                    place,
                    ids: blank(row.id()),
                    name: self.sides[side].name(group, row),
                    words: self.about(side, group, row),
                    boxes,
                    by_shape: false,
                };
                self.push(change);
            }
        }
    }

    /// The size of an added or removed item, so it can be recognized.
    fn about(&self, side: usize, group: &CStr, row: PlanRef<'_>) -> String {
        let length = |x: f64| self.format.text(x).into_owned();
        let size = |a: &CStr, b: &CStr| {
            let (w, d) = (row.num(a), row.num(b));
            if w > 0. && d > 0. {
                format!("{} x {}", length(w), length(d))
            } else {
                String::new()
            }
        };
        let words = match group.to_bytes() {
            b"objects" => size(c"width", c"depth"),
            b"openings" => size(c"width", c"height"),
            _ => match self.sides[side].outlines.of(group, row) {
                Outline {
                    points,
                    closed: false,
                } if points.len() == 2 => {
                    format!("{} long", length(dist(points[0], points[1])))
                }
                _ => String::new(),
            },
        };
        if !words.is_empty() {
            return words;
        }
        let verb = if side == 1 { "added" } else { "removed" };
        verb.to_owned()
    }

    /// Compare an object of the drawing that has no ID, such as its
    /// foundation or title block.
    fn single_object(
        &mut self,
        group: &CStr,
        name: &str,
        a: PlanRef<'a>,
        b: PlanRef<'a>,
        skip: &[&CStr],
    ) {
        let mut found = vec![];
        self.words(words::NEAR)
            .fields("", a, b, 0, &|key| skip.contains(&key), &mut found);
        if found.is_empty() {
            return;
        }
        let empty = |x: PlanRef<'_>| x.count() == 0;
        let (mark, words) = match (empty(a), empty(b)) {
            (true, false) => (Mark::Added, "added".to_owned()),
            (false, true) => (Mark::Removed, "removed".to_owned()),
            _ => (Mark::Changed, sentence(&found)),
        };
        self.push(Change {
            mark,
            kind: kind_of(group),
            group: group.to_owned(),
            place: Place::Project,
            ids: Default::default(),
            name: name.to_owned(),
            words,
            boxes: [None, None],
            by_shape: false,
        });
    }

    /// Finishes and layers are stored beside the items they belong to. Say
    /// what changed under the item, by its ID in the newer drawing.
    fn attached(&self) -> HashMap<CString, Vec<String>> {
        let mut out: HashMap<CString, Vec<String>> = HashMap::new();
        let [old, new] = self.sides;
        let parts = |key: &CStr, first: bool| {
            let key = string(key);
            let parts = if first {
                key.split_once(':')
            } else {
                key.rsplit_once(':')
            };
            let (a, b) = parts?;
            Some(if first {
                (b.to_owned(), a.to_owned())
            } else {
                (a.to_owned(), b.to_owned())
            })
        };
        for (group, first) in [(c"materials", false), (c"objectLayers", true)] {
            let table = |version: &Version<'a>, side: usize| {
                let mut out = HashMap::new();
                for row in version.plan.field(group).children().take(ROWS) {
                    let Some((owner, slot)) = row.key().and_then(|key| parts(key, first)) else {
                        continue;
                    };
                    let mut owner = cstring(&owner);
                    if side == 0 {
                        owner = self.ids.get(&owner).cloned().unwrap_or(owner);
                    }
                    out.insert((owner, slot), row.as_text().to_owned());
                }
                out
            };
            let (a, b) = (table(old, 0), table(new, 1));
            let mut keys: Vec<_> = a.keys().chain(b.keys()).collect();
            keys.sort();
            keys.dedup();
            for key in keys {
                let (x, y) = (a.get(key), b.get(key));
                let same = x == y || x.is_some_and(|x| self.ids.get(x) == y);
                if same {
                    continue;
                }
                let name = |version: &Version<'a>, id: Option<&CString>| {
                    let id = id.filter(|id| !id.is_empty());
                    if first {
                        id.map(|id| {
                            let row =
                                version
                                    .plan
                                    .field(c"userLayers")
                                    .find_id(id.to_str().map_or(c"", |s| {
                                        // Own layers are stored with a prefix.
                                        let at = s.find(':').map_or(0, |i| i + 1);
                                        &id.as_c_str()[at..]
                                    }));
                            clip(&string(row.text(c"name")), 60)
                        })
                    } else {
                        id.map(|id| version.material(id))
                    }
                };
                let (was, now) = (name(old, x), name(new, y));
                let label = if first {
                    "layer".to_owned()
                } else {
                    let slot = key.1.split('@').next().unwrap_or_default();
                    format!("{} material", plain(slot))
                };
                let words = match (was, now) {
                    (Some(a), Some(b)) if a == b || a.is_empty() || b.is_empty() => {
                        format!("{label} changed")
                    }
                    (Some(a), Some(b)) => format!("{label} {a} to {b}"),
                    (None, Some(b)) if !b.is_empty() => format!("{label} set to {b}"),
                    (Some(a), None) if !a.is_empty() => {
                        format!("{label} back to standard, was {a}")
                    }
                    _ => format!("{label} changed"),
                };
                out.entry(key.0.clone()).or_default().push(words);
            }
        }
        out
    }
}

fn many(count: usize, one: &str) -> String {
    let one = if one.starts_with("CAD") {
        one.to_owned()
    } else {
        one.to_lowercase()
    };
    match one.as_str() {
        "backsplash" => format!("{count} backsplashes"),
        "pipe or duct" => format!("{count} pipes or ducts"),
        "construction assembly" => format!("{count} construction assemblies"),
        "framing" => format!("{count} framing members"),
        "stairs" | "paving" | "wiring" | "corner trim" => format!("{count} {one} items"),
        _ => format!("{count} {one}s"),
    }
}

pub(super) fn cstring(text: &str) -> CString {
    CString::new(text.replace('\0', "")).unwrap_or_default()
}

/// List what changed from the first drawing to the second. Neither is edited.
pub(super) fn compare(
    before: &Version<'_>,
    after: &Version<'_>,
    format: LengthFormat,
    metric: bool,
) -> Report {
    let trust = ids_agree(before, after);
    let mut d = Differ {
        sides: [before, after],
        ids: HashMap::new(),
        floors: Default::default(),
        trust,
        format,
        metric,
        report: Report::default(),
        matched: 0,
        totals: [0, 0],
    };
    let plans = [before.plan, after.plan];
    let mut none = HashMap::new();

    let levels = plans.map(|p| page_rows(p.field(c"levels")));
    let pairs = pair_pages(&levels[0], &levels[1], trust, true);
    let (floors, floor_pairs) = pages(&levels, &pairs, |row| clip(&string(row.text(c"name")), 60));
    for (i, page) in floors.iter().enumerate() {
        for side in 0..2 {
            if let Some(id) = &page.ids[side] {
                d.floors[side].insert(id.clone(), i);
            }
        }
    }
    d.report.floors = floors;
    // References to floors, walls and types are followed when comparing.
    for p in &pairs {
        remember(&mut d.ids, levels[0][p.old], levels[1][p.new]);
    }

    let layouts = plans.map(|p| p.field(c"layout"));
    let sheets = layouts.map(|l| page_rows(l.field(c"sheets")));
    let sheet_pairs = pair_pages(&sheets[0], &sheets[1], trust, false);
    let (pages_list, sheet_slots) = pages(&sheets, &sheet_pairs, sheet_name);
    d.report.sheets = pages_list;
    for p in &sheet_pairs {
        remember(&mut d.ids, sheets[0][p.old], sheets[1][p.new]);
    }

    page_changes(&mut d, c"levels", &levels, &floor_pairs, Place::Floor);

    // Walls go first: openings and dimensions refer to them. Types go before
    // walls. Definitions go before what is placed from them.
    let mut groups: Vec<CString> = [
        c"wallTypes",
        c"customMaterials",
        c"cadBlockDefs",
        c"walls",
        c"roofPlanes",
    ]
    .map(CStr::to_owned)
    .to_vec();
    for plan in plans {
        for list in plan.children() {
            let Some(key) = list.key() else { continue };
            if list.kind() == ARRAY
                && !LEFT_OUT.contains(&key)
                && !groups.iter().any(|g| g.as_c_str() == key)
            {
                groups.push(key.to_owned());
            }
        }
    }
    // Pair every list first, so a finish is listed under its new owner.
    let mut lists: Vec<(CString, [Rows<'_>; 2])> = groups
        .into_iter()
        .map(|g| (g.clone(), plans.map(|p| rows(p.field(&g)))))
        .collect();
    for key in [c"points", c"lines", c"modifiers", c"breaks"] {
        let name = cstring(&format!("terrain.{}", string(key)));
        lists.push((name, plans.map(|p| rows(p.field(c"terrain").field(key)))));
    }
    let pairs: Vec<_> = lists.iter().map(|(group, l)| d.pair(group, l)).collect();
    let mut extra = d.attached();
    for ((group, l), pairs) in lists.iter().zip(&pairs) {
        d.list(group, l, pairs, None, &mut extra);
    }
    // What is left belongs to rooms without a name, or to added and
    // removed items, which are listed already.
    let known: HashSet<CString> = d
        .report
        .changes
        .iter()
        .flat_map(|c| c.ids.clone())
        .collect();
    let owners: HashSet<&CStr> = lists
        .iter()
        .flat_map(|(_, l)| l.iter().flatten().map(|row| row.id()))
        .collect();
    let loose = extra
        .keys()
        .filter(|id| !known.contains(*id) && !owners.contains(id.as_c_str()))
        .count();
    if loose > 0 {
        d.push(Change {
            mark: Mark::Changed,
            kind: 22,
            group: c"materials".to_owned(),
            place: Place::Project,
            ids: Default::default(),
            name: "Finishes".to_owned(),
            words: format!("changed on {}", count_text(loose, "surface")),
            boxes: [None, None],
            by_shape: false,
        });
    }

    let field = |key: &CStr| plans.map(|p| p.field(key));
    let [a, b] = field(c"foundation");
    d.single_object(c"foundation", "Foundation", a, b, &[]);
    let [a, b] = field(c"terrain");
    d.single_object(
        c"terrain",
        "Terrain",
        a,
        b,
        &[c"points", c"lines", c"modifiers", c"breaks"],
    );
    let units = plans.map(|p| p.text(c"units"));
    if units[0] != units[1] {
        setting(
            &mut d,
            "Units",
            &[format!("{} to {}", string(units[0]), string(units[1]))],
        );
    }
    let [a, b] = plans.map(PlanRef::settings);
    let mut keys: Vec<&CStr> = a
        .children()
        .chain(b.children())
        .filter_map(PlanRef::key)
        .take(SETTINGS)
        .collect();
    keys.sort_unstable();
    keys.dedup();
    for key in keys {
        if QUIET_SETTINGS.contains(&key) || words::ignored(key) {
            continue;
        }
        let mut found = vec![];
        d.words(words::NEAR)
            .field("", key, a.field(key), b.field(key), 0, &mut found);
        // Its templates are code, which says little in a list.
        if key == c"viewLabels" && !found.is_empty() {
            found = vec!["changed".to_owned()];
        }
        let name = words::label(&string(key));
        for line in &mut found {
            if let Some(rest) = line.strip_prefix(&name) {
                *line = rest.trim_start_matches([':', ' ']).to_owned();
            }
        }
        if !found.is_empty() {
            let mut title = name.clone();
            if let Some(first) = title.get_mut(..1) {
                first.make_ascii_uppercase();
            }
            setting(&mut d, &title, &found);
        }
    }

    page_changes(&mut d, c"sheets", &sheets, &sheet_slots, Place::Sheet);
    for (i, slots) in sheet_slots.iter().enumerate() {
        if let [Some(a), Some(b)] = *slots {
            let l = [sheets[0][a], sheets[1][b]].map(|s| rows(s.field(c"items")));
            let pairs = d.pair(c"items", &l);
            d.list(c"items", &l, &pairs, Some(Place::Sheet(i)), &mut none);
        }
    }
    for (key, group) in [(c"master", c"items"), (c"revisions", c"revisions")] {
        let l = layouts.map(|l| rows(l.field(key)));
        let pairs = d.pair(group, &l);
        d.list(group, &l, &pairs, Some(Place::Project), &mut none);
    }
    for (key, name) in [
        (c"titleBlock", "Title block"),
        (c"defaults", "Page defaults"),
    ] {
        let [a, b] = layouts.map(|l| l.field(key));
        d.single_object(key, name, a, b, &[]);
    }

    let small = d.totals[0].min(d.totals[1]);
    d.report.unrelated = small >= 5 && d.matched * 10 < small;
    let place = |p: Place| match p {
        Place::Floor(i) => (0, i),
        Place::Sheet(i) => (1, i),
        Place::Project => (2, 0),
    };
    d.report.changes.sort_by_key(|c| (place(c.place), c.kind));
    d.report
}

fn setting(d: &mut Differ<'_, '_>, name: &str, words: &[String]) {
    d.push(Change {
        mark: Mark::Changed,
        kind: 21,
        group: c"settings".to_owned(),
        place: Place::Project,
        ids: Default::default(),
        name: name.to_owned(),
        words: sentence(words),
        boxes: [None, None],
        by_shape: false,
    });
}

fn remember(ids: &mut HashMap<CString, CString>, old: PlanRef<'_>, new: PlanRef<'_>) {
    if old.id() != new.id() {
        ids.insert(old.id().to_owned(), new.id().to_owned());
    }
}

/// The row of one page in each drawing.
type Slots = Vec<[Option<usize>; 2]>;

/// Pages of the newer drawing in their order, then those only in the older.
fn pages(
    lists: &[Rows<'_>; 2],
    pairs: &[Pair],
    name: impl Fn(PlanRef<'_>) -> String,
) -> (Vec<Page>, Slots) {
    let [old, new] = lists;
    let mut slots: Slots = (0..new.len())
        .map(|j| [pairs.iter().find(|p| p.new == j).map(|p| p.old), Some(j)])
        .collect();
    slots.extend(
        (0..old.len())
            .filter(|&i| !pairs.iter().any(|p| p.old == i))
            .map(|i| [Some(i), None]),
    );
    let made = slots.iter().map(|&[a, b]| {
        let rows = [a.map(|i| old[i]), b.map(|j| new[j])];
        Page {
            name: name(rows[1].or(rows[0]).unwrap_or(PlanRef::empty())),
            ids: rows.map(|r| r.map(|r| r.id().to_owned())),
        }
    });
    (made.collect(), slots)
}

/// Floors and sheets themselves. One that is new or gone is one row.
fn page_changes(
    d: &mut Differ<'_, '_>,
    group: &CStr,
    lists: &[Rows<'_>; 2],
    slots: &Slots,
    place: fn(usize) -> Place,
) {
    for (i, &[a, b]) in slots.iter().enumerate() {
        let (side, row) = match (a, b) {
            (_, Some(j)) => (1, lists[1][j]),
            (Some(i), None) => (0, lists[0][i]),
            _ => continue,
        };
        let (mark, words) = match (a, b) {
            (Some(x), Some(y)) => {
                let found = d.words(words::NEAR).item(group, lists[0][x], lists[1][y]);
                if found.is_empty() {
                    continue;
                }
                (Mark::Changed, sentence(&found))
            }
            _ => {
                let count = if group == c"sheets" {
                    row.field(c"items").count() as usize
                } else {
                    let plan = d.sides[side].plan;
                    let on = |r: &PlanRef<'_>| r.is(c"levelId", row.id());
                    plan.children()
                        .filter(|list| list.kind() == ARRAY)
                        .map(|list| list.children().filter(on).count())
                        .sum()
                };
                let (mark, verb) = if side == 1 {
                    (Mark::Added, "added")
                } else {
                    (Mark::Removed, "removed")
                };
                (mark, format!("{verb} with {}", count_text(count, "item")))
            }
        };
        let ids = [a.map(|x| lists[0][x]), b.map(|y| lists[1][y])];
        d.push(Change {
            mark,
            kind: kind_of(group),
            group: group.to_owned(),
            place: place(i),
            ids: ids.map(|r| r.map_or_else(CString::default, |r| r.id().to_owned())),
            name: d.sides[side].name(group, row),
            words,
            boxes: [None, None],
            by_shape: false,
        });
    }
}
