//! Differences between two drawings, matched by ID. Compare Drawing Revisions
//! and Renovation Overlay both read this list, so they always agree.
use crate::*;
use std::{
    collections::HashMap,
    ffi::{CStr, CString},
};

/// A floor picture with added, changed and removed items in color.
pub(crate) use crate::assistant::{frame as picture_frame, Mark, Sheet as FloorPicture};

#[derive(Debug)]
pub(crate) struct Difference {
    pub(crate) mark: Mark,
    /// The list that holds the item, such as `walls`.
    pub(crate) group: CString,
    pub(crate) id: CString,
    /// The floor of the item, or empty if it has none.
    pub(crate) level: CString,
    /// Names of the fields that differ, for a changed item.
    pub(crate) fields: Vec<CString>,
}

/// Lengths saved by different versions can differ in their last digits.
const TOLERANCE: f64 = 1e-4;

fn same(a: PlanRef<'_>, b: PlanRef<'_>) -> bool {
    if a.same_value(b) {
        return true;
    }
    if a.kind() != b.kind() {
        return false;
    }
    match a.kind() {
        NUMBER => (a.as_number(0.) - b.as_number(0.)).abs() <= TOLERANCE,
        ARRAY => a.count() == b.count() && a.children().zip(b.children()).all(|(a, b)| same(a, b)),
        OBJECT => {
            a.count() == b.count()
                && a.children().all(|x| x.key().is_some_and(|k| b.has(k) && same(x, b.field(k))))
        }
        _ => false,
    }
}

/// Names of the fields that differ between two versions of one item.
pub(crate) fn changed_fields(a: PlanRef<'_>, b: PlanRef<'_>) -> Vec<CString> {
    let mut names: Vec<CString> = vec![];
    for x in a.children() {
        if let Some(k) = x.key() {
            if !b.has(k) || !same(x, b.field(k)) {
                names.push(k.to_owned());
            }
        }
    }
    let added = b.children().filter_map(|x| x.key()).filter(|k| !a.has(k));
    names.extend(added.map(CStr::to_owned));
    names
}

/// Plan lines of one item. A point item, such as a note, has one point.
#[derive(Clone, Default)]
pub(crate) struct Outline {
    pub(crate) points: Vec<V>,
    pub(crate) closed: bool,
}

/// Finds the plan lines of stored items, without a live drawing.
pub(crate) struct Outlines<'a> {
    plan: PlanRef<'a>,
    walls: HashMap<&'a CStr, PlanRef<'a>>,
    objects: HashMap<&'a CStr, PlanRef<'a>>,
    roofs: HashMap<&'a CStr, PlanRef<'a>>,
}

impl<'a> Outlines<'a> {
    pub(crate) fn new(plan: PlanRef<'a>) -> Self {
        let index = |group| plan.field(group).children().map(|row| (row.id(), row)).collect();
        Self {
            plan,
            walls: index(c"walls"),
            objects: index(c"objects"),
            roofs: index(c"roofPlanes"),
        }
    }

    pub(crate) fn wall(&self, id: &CStr) -> Option<PlanRef<'a>> {
        self.walls.get(id).copied()
    }

    pub(crate) fn of(&self, group: &CStr, row: PlanRef<'_>) -> Outline {
        let ring = |points: &[V]| Outline {
            points: points.to_vec(),
            closed: true,
        };
        let path = |points: Vec<V>| Outline {
            points,
            closed: row.flag(c"closed"),
        };
        let mut found = match group.to_bytes() {
            b"walls" => path(vec![row.point(c"a"), row.point(c"b")]),
            b"openings" => self.on_wall(row, row.num(c"offset"), row.num(c"width")),
            b"wallRegions" => {
                let (a, b) = (row.num(c"s0"), row.num(c"s1"));
                self.on_wall(row, (a + b) / 2., b - a)
            }
            b"objects" => ring(&footprint_points(
                row.xy(),
                row.num(c"rotation"),
                row.num(c"width"),
                row.num(c"depth"),
            )),
            // A roof plane stores its own outline. A ceiling plane has a depth.
            b"ceilingPlanes" if row.has(c"up") => ring(&plane_outline(row)),
            b"skylights" => {
                let roof = self.roofs.get(row.text(c"planeId")).copied();
                ring(SkyOutline::read(row, roof.unwrap_or(PlanRef::empty())).points())
            }
            b"stairs" => {
                let b = stair_profile(self.plan, row).box_;
                if b.valid {
                    ring(&[b.lo, v(b.hi.x, b.lo.y), b.hi, v(b.lo.x, b.hi.y)])
                } else {
                    Outline::default()
                }
            }
            b"piers" => ring(PierOutline::read(row).points()),
            b"cameras" => {
                let section = row.field(c"section");
                path(if section.is_null() {
                    [c"position", c"target"].map(|key| camera_plan_point(row, key)).to_vec()
                } else {
                    vec![section.point(c"a"), section.point(c"b")]
                })
            }
            b"cadShapes" => {
                let shape = cad_polyline(row, 0);
                Outline {
                    points: shape.points,
                    closed: shape.closed,
                }
            }
            b"wires" => {
                let ends = [c"from", c"to"].map(|key| self.objects.get(row.text(key)));
                match ends {
                    [Some(from), Some(to)] => path(vec![from.xy(), to.xy()]),
                    _ => Outline::default(),
                }
            }
            b"framingMembers" => member_ends(row).map_or_else(Outline::default, |(a, b)| path(vec![a, b])),
            _ => Outline::default(),
        };
        if found.points.is_empty() {
            found = stored_points(group, row);
        }
        let fine = |p: &V| p.x.is_finite() && p.y.is_finite();
        if !found.points.iter().all(fine) {
            found.points.clear();
        }
        found
    }

    fn on_wall(&self, row: PlanRef<'_>, middle: f64, width: f64) -> Outline {
        let points = self.wall(row.text(c"wallId")).map(|wall| {
            let at = wall.along(middle);
            let half = mul(unit(wall.direction()), width / 2.);
            vec![sub(at, half), add(at, half)]
        });
        Outline {
            points: points.unwrap_or_default(),
            closed: false,
        }
    }
}

/// Lists drawn as thin lines in a floor picture, under its walls and objects.
const LINES: [&CStr; 14] = [
    c"paved",
    c"decks",
    c"slabs",
    c"piers",
    c"beams",
    c"framingMembers",
    c"roofPlanes",
    c"skylights",
    c"stairs",
    c"countertops",
    c"wires",
    c"mepRuns",
    c"cadShapes",
    c"dimensions",
];
/// Enough for a detailed floor, and still quick to draw.
const LINE_ROWS: usize = 20_000;

/// Roofs, stairs, CAD and other plan lines of one floor, with their IDs.
pub(crate) fn floor_lines<'a>(plan: PlanRef<'a>, level: &CStr) -> Vec<(&'a CStr, Outline)> {
    let outlines = Outlines::new(plan);
    let mut out = vec![];
    for group in LINES {
        let rows = plan.field(group).children().filter(|r| r.is(c"levelId", level));
        for row in rows.take(LINE_ROWS) {
            let line = outlines.of(group, row);
            if line.points.len() > 1 {
                out.push((row.id(), line));
            }
        }
    }
    out
}

/// The points a row stores itself, whichever way it stores them.
fn stored_points(group: &CStr, row: PlanRef<'_>) -> Outline {
    let radius = row.num(c"r");
    if row.has(c"c") && radius > 0. {
        let at = row.point(c"c");
        let side = |i: i32| add(at, rotate(v(radius, 0.), f64::from(i) * std::f64::consts::TAU / 24.));
        return Outline {
            points: (0..24).map(side).collect(),
            closed: true,
        };
    }
    for key in [c"pts", c"points", c"outline", c"polygon", c"vertices", c"path"] {
        let points: Vec<V> = row
            .field(key)
            .children()
            .filter(|p| p.has(c"x"))
            .take(65_536)
            .map(PlanRef::xy)
            .collect();
        if !points.is_empty() {
            let area = matches!(
                group.to_bytes(),
                b"slabs" | b"decks" | b"paved" | b"countertops" | b"modifiers" | b"roofPlanes"
            );
            return Outline {
                points,
                closed: area || row.flag(c"closed"),
            };
        }
    }
    for (a, b) in [(c"a", c"b"), (c"at", c"tip"), (c"start", c"end")] {
        if row.has(a) {
            let mut points = vec![row.point(a)];
            points.extend(row.has(b).then(|| row.point(b)));
            return Outline {
                points,
                closed: false,
            };
        }
    }
    let at = [c"center", c"origin", c"c", c"p"].into_iter().find(|key| row.has(key));
    let at = at.map(|key| row.point(key)).or_else(|| row.has(c"x").then(|| row.xy()));
    Outline {
        points: at.into_iter().collect(),
        closed: false,
    }
}

fn level_of(plan: PlanRef<'_>, group: &CStr, row: PlanRef<'_>) -> CString {
    let level = if group == c"levels" {
        row.id()
    } else if row.text(c"levelId").is_empty() && !row.text(c"wallId").is_empty() {
        plan.field(c"walls").find_id(row.text(c"wallId")).text(c"levelId")
    } else {
        row.text(c"levelId")
    };
    level.to_owned()
}

/// Compare every top-level list whose rows have IDs. Order does not matter.
/// `skip` names lists to leave out. Added items come from `after`, and
/// removed items from `before`.
pub(crate) fn compare(before: PlanRef<'_>, after: PlanRef<'_>, skip: &[&CStr]) -> Vec<Difference> {
    let mut groups: Vec<&CStr> = vec![];
    for list in after.children().chain(before.children()) {
        if let Some(k) = list.key() {
            if list.kind() == ARRAY && !groups.contains(&k) && !skip.contains(&k) {
                groups.push(k);
            }
        }
    }
    let mut out = vec![];
    for group in groups {
        let (old, new) = (before.field(group), after.field(group));
        let index = |list: PlanRef<'_>| -> HashMap<CString, i32> {
            let ids = list.children().enumerate().filter(|(_, r)| !r.id().is_empty());
            ids.map(|(i, r)| (r.id().to_owned(), i as i32)).collect()
        };
        let (old_rows, new_rows) = (index(old), index(new));
        let mut add = |mark, plan, row: PlanRef<'_>, fields| {
            out.push(Difference {
                mark,
                group: group.to_owned(),
                id: row.id().to_owned(),
                level: level_of(plan, group, row),
                fields,
            })
        };
        for row in new.children().filter(|r| !r.id().is_empty()) {
            match old_rows.get(row.id()) {
                None => add(Mark::Added, after, row, vec![]),
                Some(&i) => {
                    let fields = changed_fields(old.at(i), row);
                    if !fields.is_empty() {
                        add(Mark::Changed, after, row, fields);
                    }
                }
            }
        }
        for row in old.children().filter(|r| !r.id().is_empty()) {
            if !new_rows.contains_key(row.id()) {
                add(Mark::Removed, before, row, vec![]);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(text: &str) -> json::Owned {
        json::Owned::from_bytes(text.as_bytes()).unwrap()
    }

    #[test]
    fn items_match_by_id_and_small_rounding_is_ignored() {
        let a = plan(r#"{"walls":[{"id":"a","levelId":"1","h":96},{"id":"b","levelId":"1"},{"id":"c","h":1}],"openings":[{"id":"o","wallId":"b"}],"notes":[{"id":"n"}]}"#);
        let b = plan(r#"{"notes":[],"walls":[{"id":"c","h":1.00001},{"id":"a","levelId":"1","h":100,"x":1},{"id":"d"}],"openings":[]}"#);
        let list = compare(a.view(), b.view(), &[c"notes"]);
        let seen: Vec<_> = list.iter().map(|d| (d.mark, d.id.to_str().unwrap())).collect();
        assert_eq!(
            seen,
            [
                (Mark::Changed, "a"),
                (Mark::Added, "d"),
                (Mark::Removed, "b"),
                (Mark::Removed, "o"),
            ]
        );
        assert_eq!(list[0].fields, [c"h".to_owned(), c"x".to_owned()]);
        assert_eq!(list[3].level.as_c_str(), c"1");
        assert!(compare(a.view(), a.view(), &[]).is_empty());
    }

    #[test]
    fn outlines_follow_walls_and_cover_other_plan_lines() {
        let p = plan(
            r#"{"walls":[{"id":"w","levelId":"1","a":{"x":0,"y":0},"b":{"x":100,"y":0}}],
"openings":[{"id":"o","wallId":"w","offset":50,"width":20},{"id":"lost","wallId":"none","offset":5,"width":2}],
"cadShapes":[{"id":"c","levelId":"1","kind":"polyline","pts":[{"x":1,"y":2},{"x":3,"y":4}]},{"id":"other","levelId":"2","pts":[{"x":1,"y":2},{"x":3,"y":4}]}],
"decks":[{"id":"d","levelId":"1","pts":[{"x":0,"y":0},{"x":9,"y":0},{"x":9,"y":9}]}],
"annotations":[{"id":"n","at":{"x":7,"y":8}}],"cameras":[{"id":"k"}]}"#,
        );
        let lines = Outlines::new(p.view());
        let points = |group: &CStr, i| -> Vec<[f64; 2]> {
            let found = lines.of(group, p.view().field(group).at(i));
            found.points.iter().map(|p| [p.x, p.y]).collect()
        };
        assert_eq!(points(c"openings", 0), [[40., 0.], [60., 0.]]);
        assert!(points(c"openings", 1).is_empty());
        assert_eq!(points(c"annotations", 0), [[7., 8.]]);
        let floor: Vec<_> = floor_lines(p.view(), c"1").into_iter().map(|(id, l)| (id, l.closed)).collect();
        assert_eq!(floor, [(c"d", true), (c"c", false)]);
    }
}
