//! Dimensions: typed text that disagrees with the measured length, and
//! floors, exterior walls and rooms nobody dimensioned.
use super::engine::*;
use crate::*;
use std::{collections::HashSet, ffi::CStr};

/// A dimension point this close to a wall end or room edge measures it.
const REACH: f64 = 14.;
const SMALL_ROOM: f64 = 25. * 144.;

/// Words that say a typed length is not meant to be exact.
const LOOSE: [&str; 9] = [
    "verify", "+/-", "\u{b1}", "min", "max", "nts", "approx", "field", "varies",
];

/// A typed length, or None if the text is not clearly one.
pub(super) fn typed_length(text: &str, unit: i32) -> Option<f64> {
    let text = text.trim();
    let lower = text.to_lowercase();
    if LOOSE.iter().any(|word| lower.contains(word)) {
        return None;
    }
    // A bare number could be a note number.
    let marked = text.contains(['\'', '"', '\u{2019}', '\u{201d}'])
        || lower.ends_with("mm")
        || lower.ends_with("cm")
        || lower.ends_with('m')
        || lower.ends_with("in")
        || lower.ends_with("ft");
    // Metric plans in other units still often have millimeters typed on them.
    let bare = text.len() >= 3 && (unit == MM || unit > MM && text.contains('.'));
    if !marked && !bare {
        return None;
    }
    length_inches(text.as_bytes(), unit).filter(|x| x.is_finite() && *x > 0.)
}

fn overrides(check: &mut Check<'_>) {
    let (library, plan) = (check.facts.library, check.plan);
    let unit = plan_units(plan);
    for dim in check.rows(c"dimensions") {
        let angular = dim.is(c"kind", c"angular");
        let whole = string(dim.text(c"textOverride"));
        let typed_part = |seg: PlanRef<'_>| seg.flag(c"suppress");
        let segments = dim.field(c"exts").children().take(1000);
        let any = segments.into_iter().any(|e| typed_part(e.field(c"seg")));
        if (whole.is_empty() || whole.contains("<>")) && !any {
            continue;
        }
        if check.late() {
            return;
        }
        let layout = DimensionLayout::new(library, plan, dim);
        for text in layout.texts.iter().filter(|t| !t.secondary) {
            let seg = dim.field(c"exts").at(text.seg).field(c"seg");
            let ends = [c"lead", c"trail"].map(|key| string(seg.text(key)));
            let source = if seg.flag(c"suppress") {
                ends.concat()
            } else if ends
                .iter()
                .any(|e| LOOSE.iter().any(|w| e.to_lowercase().contains(w)))
            {
                continue;
            } else {
                whole.clone()
            };
            let (typed, tolerance) = if angular {
                let degrees = source.trim().trim_end_matches('\u{b0}').trim();
                (degrees.parse::<f64>().ok(), 0.5)
            } else {
                (typed_length(&source, unit), 0.51)
            };
            let Some(typed) = typed else {
                continue;
            };
            if (typed - text.raw).abs() <= tolerance + (text.value - text.raw).abs() {
                continue;
            }
            let measured = if angular {
                format!("{:.1}\u{b0}", text.raw)
            } else {
                dimension_text(plan, layout.style().field(c"fmt"), text.value)
            };
            check.add(
                ("dimension-text", &[dim.id()]),
                (Severity::Problem, Category::Dimensions),
                "Typed dimension does not match the drawing".into(),
                check.floor(dim.text(c"levelId")),
                format!("It prints {}, but measures {measured}.", short(&source, 60)),
                object(c"dimensions", dim),
            );
            break;
        }
    }
}

/// Points of every straight dimension on one floor, with its direction.
struct Points(Vec<(V, Vec<V>)>);

impl Points {
    fn read(plan: PlanRef<'_>, level: &CStr) -> Self {
        let dims = plan.field(c"dimensions").children().take(ROW_LIMIT);
        let mut directions: Vec<(V, Vec<V>)> = vec![];
        for dim in dims.filter(|d| d.is(c"levelId", level) && !d.is(c"kind", c"angular")) {
            let axis = dimension_axis(dim);
            let points = (0..dimension_count(dim).min(1000)).map(|i| dimension_point(dim, i));
            match directions
                .iter_mut()
                .find(|d| cross(d.0, axis).abs() < 0.02)
            {
                Some(found) => found.1.extend(points),
                None => directions.push((axis, points.collect())),
            }
        }
        Self(directions)
    }

    /// Whether dimensions along a direction reach both ends.
    fn cover(&self, axis: V, lo: f64, hi: f64) -> bool {
        self.0
            .iter()
            .filter(|d| cross(d.0, axis).abs() < 0.02)
            .any(|(_, points)| {
                let near = |end: f64| points.iter().any(|p| (dot(*p, axis) - end).abs() <= REACH);
                near(lo) && near(hi)
            })
    }
}

fn span(points: impl Iterator<Item = V>, axis: V) -> (f64, f64) {
    points.fold((f64::MAX, f64::MIN), |(lo, hi), p| {
        let x = dot(p, axis);
        (lo.min(x), hi.max(x))
    })
}

/// Floors shown on sheets, or every floor of a plan without sheets.
fn floors<'a>(check: &Check<'a>) -> Vec<PlanRef<'a>> {
    let mut shown = HashSet::new();
    let sheets = check.sheets();
    for sheet in &sheets {
        for item in sheet.field(c"items").children().take(ROW_LIMIT) {
            if item.is(c"kind", c"plan") && !is_detail(item) && !is_hidden(check.layout, item) {
                let saved = follows_plan(item)
                    .then(|| SavedPlanView::read(check.plan, item.text(c"layerSetId")))
                    .flatten();
                shown.insert(saved.map_or_else(|| item.text(c"levelId").to_owned(), |s| s.level));
            }
        }
    }
    let levels = check.plan.field(c"levels").children().take(200);
    levels
        .filter(|l| sheets.is_empty() || shown.contains(l.id()))
        .collect()
}

fn missing(check: &mut Check<'_>, level: PlanRef<'_>) {
    const REVIEW: (Severity, Category) = (Severity::Review, Category::Dimensions);
    let (library, plan) = (check.facts.library, check.plan);
    let faces = DetectedFaces::new(plan, level.id());
    if faces.limited() {
        check.cut_short();
        return;
    }
    if faces.rooms().is_empty() {
        return;
    }
    let name = string(level.text(c"name"));
    let points = Points::read(plan, level.id());
    if points.0.is_empty() {
        check.add(
            ("floor-dimensions", &[level.id()]),
            REVIEW,
            "Floor has no dimensions".into(),
            name,
            "None of its walls or rooms are dimensioned.".into(),
            Target::Floor(level.id().to_owned()),
        );
        return;
    }
    let mut seen = HashSet::new();
    let mut total = 0;
    let mut bare = vec![];
    for edge in faces.edges() {
        // SAFETY: detection borrows walls of this plan, which stays
        // unchanged while it is checked.
        let wall = unsafe { PlanRef::from_raw(edge.wall) };
        if exterior_edge(wall, *edge) == 0 || !seen.insert(wall.id()) {
            continue;
        }
        let (a, b) = (wall.point(c"a"), wall.point(c"b"));
        // Curved walls are dimensioned by radius, and short ones by eye.
        if dist(a, b) < 24. || wall.has(c"curve") {
            continue;
        }
        total += 1;
        let axis = unit(sub(b, a));
        let (lo, hi) = span([a, b].into_iter(), axis);
        if !points.cover(axis, lo, hi) {
            bare.push(wall.id().to_owned());
        }
    }
    if !bare.is_empty() {
        let count = bare.len();
        bare.truncate(50);
        check.add(
            ("wall-dimensions", &[level.id()]),
            REVIEW,
            format!(
                "{count} of {} without dimensions",
                count_text(total, "exterior wall")
            ),
            name.clone(),
            "No dimension line reaches both ends of these walls. Go To selects them.".into(),
            Target::Objects(c"walls", bare),
        );
    }
    let (mut names, mut tags) = (vec![], vec![]);
    let mut count = 0;
    let profiles = RoomProfiles::new(library, library, plan);
    for (i, room) in faces.rooms().iter().enumerate() {
        if check.late() {
            return;
        }
        let corners = faces.corners(i);
        if room.area < SMALL_ROOM || corners.len() < 3 {
            continue;
        }
        // SAFETY: a room tag is a row of this unchanged plan, or null.
        let tag = unsafe { PlanRef::from_raw(room.tag) };
        if !tag.is_null()
            && room_caption_text(library, plan, tag, room, corners, false).has_dimensions()
        {
            continue;
        }
        let longest = (0..corners.len())
            .map(|k| sub(corners[(k + 1) % corners.len()], corners[k]))
            .max_by(|a, b| length(*a).total_cmp(&length(*b)));
        let axis = unit(longest.unwrap_or(v(1., 0.)));
        let covered = [axis, perp(axis)].into_iter().all(|axis| {
            let (lo, hi) = span(corners.iter().copied(), axis);
            points.cover(axis, lo, hi)
        });
        if !covered {
            count += 1;
            if !tag.is_null() {
                names.push(string(profiles.room_name(tag)));
                tags.push(tag.id().to_owned());
            }
        }
    }
    if count > 0 {
        names.truncate(12);
        tags.truncate(50);
        let detail = if names.is_empty() {
            "No dimension lines reach across these rooms both ways.".to_owned()
        } else {
            format!(
                "No dimension lines reach across both ways: {}.",
                names.join(", ")
            )
        };
        let target = if tags.is_empty() {
            Target::Floor(level.id().to_owned())
        } else {
            Target::Objects(c"roomTags", tags)
        };
        check.add(
            ("room-dimensions", &[level.id()]),
            REVIEW,
            format!("{} without dimensions", count_text(count, "room")),
            name,
            detail,
            target,
        );
    }
}

pub(super) fn run(check: &mut Check<'_>) {
    overrides(check);
    for level in floors(check) {
        if check.late() {
            return;
        }
        missing(check, level);
    }
}
