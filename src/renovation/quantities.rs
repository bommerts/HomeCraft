//! Material differences. The existing estimate runs for the existing
//! condition, for what stays of it, and for the proposed drawing. Demolition
//! is what the first has over the second, and purchases are what the third
//! has over the second. The net change compares the two full drawings, so it
//! also has the floor that a new wall stands on. No prices are involved.
use super::classify::{by_id, Model, Pieces, State, GROUPS};
use super::store::{CONTEXT, HOSTED};
use crate::*;
use std::{
    collections::{HashMap, HashSet},
    ffi::{CStr, CString},
};

#[derive(Debug, PartialEq)]
pub(super) struct Quantity {
    pub(super) category: String,
    pub(super) item: String,
    pub(super) unit: String,
    pub(super) removed: f64,
    pub(super) added: f64,
    pub(super) net: f64,
}

/// Copy the compared lists and the settings that quantities depend on.
pub(super) fn subset(plan: PlanRef<'_>, keep: impl Fn(&CStr) -> bool) -> json::Owned {
    let mut out = json::Owned::empty_object();
    for list in plan.children() {
        let Some(key) = list.key() else { continue };
        if CONTEXT.contains(&key) {
            out.edit().copy_value(key, list);
        } else if GROUPS.iter().any(|(group, _)| *group == key) {
            let mut rows = json::Owned::empty_array();
            for row in list.children().filter(|r| keep(r.id())) {
                if let Some(copy) = row.copy_as_item() {
                    rows.edit().append_owned(copy);
                }
            }
            out.edit().replace(key, rows);
        }
    }
    out
}

/// Cut walls into the given pieces and move what they hold along.
fn cut_walls(plan: &mut json::Owned, cuts: &HashMap<CString, Pieces>) {
    if cuts.is_empty() {
        return;
    }
    let piece_id = |id: &CStr, index: usize| {
        if index == 0 {
            return id.to_owned();
        }
        let mut name = id.to_bytes().to_vec();
        name.extend_from_slice(format!("~{index}").as_bytes());
        CString::new(name).unwrap_or_default()
    };
    let mut root = plan.edit();
    let mut walls = root.field(c"walls");
    let mut pieces = json::Owned::empty_array();
    for wall in walls.take_rows() {
        let Some(cut) = cuts.get(wall.view().id()) else {
            pieces.edit().append_owned(wall);
            continue;
        };
        for (index, &(from, to)) in cut.iter().enumerate() {
            let Some(mut part) = wall.view().copy_as_item() else { continue };
            let (a, b) = (wall.view().along(from), wall.view().along(to));
            let mut edit = part.edit();
            edit.set_text(c"id", &piece_id(wall.view().id(), index));
            edit.set_point(c"a", a);
            edit.set_point(c"b", b);
            pieces.edit().append_owned(part);
        }
    }
    walls.append_rows(pieces);
    for list in HOSTED {
        root.field(list).retain_edits(|mut row| {
            let Some(cut) = cuts.get(row.view().text(c"wallId")) else {
                return true;
            };
            let spans = row.view().has(c"s0") && row.view().has(c"s1");
            let (start, end) = if spans {
                (row.view().num(c"s0"), row.view().num(c"s1"))
            } else {
                let at = row.view().num(c"offset");
                (at, at)
            };
            let place = |&(_, &(a, b)): &(usize, &(f64, f64))| start.max(a) <= end.min(b);
            let Some((index, &(from, to))) = cut.iter().enumerate().find(place) else {
                return false;
            };
            let host = piece_id(row.view().text(c"wallId"), index);
            row.set_text(c"wallId", &host);
            if spans {
                row.set_number(c"s0", start.max(from) - from);
                row.set_number(c"s1", end.min(to) - from);
            } else {
                row.set_number(c"offset", start - from);
            }
            true
        });
    }
}

/// Leave out doors, windows and finishes whose wall is not there.
fn drop_orphans(plan: &mut json::Owned) {
    let walls: HashSet<CString> = by_id(plan.view().field(c"walls")).into_keys().map(CStr::to_owned).collect();
    for list in HOSTED {
        plan.edit().field(list).retain_rows(|row| {
            let host = row.text(c"wallId");
            host.is_empty() || walls.contains(host)
        });
    }
}

/// The existing drawing, or only what stays of it.
pub(super) fn before(
    existing: PlanRef<'_>,
    proposed: PlanRef<'_>,
    model: &Model,
    remaining: bool,
) -> json::Owned {
    let sets = &model.sets;
    let mut out = subset(existing, |id| {
        !sets.ignored.contains(id) && !(remaining && sets.gone.contains(id))
    });
    let mut cuts = sets.counted.clone();
    if remaining {
        cuts.extend(sets.kept.iter().map(|(id, pieces)| (id.clone(), pieces.clone())));
    }
    cut_walls(&mut out, &cuts);
    // Items marked as already there count in both, so they add nothing.
    let mut found = subset(proposed, |id| {
        sets.present.contains(id) || sets.found.contains_key(id)
    });
    cut_walls(&mut found, &sets.found);
    for (group, _) in GROUPS {
        let rows = found.edit().field(group).take_rows();
        if rows.is_empty() {
            continue;
        }
        let used: HashSet<CString> =
            by_id(out.view().field(group)).into_keys().map(CStr::to_owned).collect();
        for mut row in rows {
            if used.contains(row.view().id()) {
                let mut id = row.view().id().to_bytes().to_vec();
                id.extend_from_slice(b"~found");
                row.edit().set_text(c"id", &CString::new(id).unwrap_or_default());
            }
            out.edit().ensure_array(group).append_owned(row);
        }
    }
    drop_orphans(&mut out);
    out
}

/// The three drawings to estimate: existing, what stays, and proposed.
pub(super) fn drawings(existing: PlanRef<'_>, proposed: PlanRef<'_>, model: &Model) -> [json::Owned; 3] {
    let mut after = subset(proposed, |id| !model.sets.unbuilt.contains(id));
    drop_orphans(&mut after);
    let before = |remaining| before(existing, proposed, model, remaining);
    [before(false), before(true), after]
}

/// Compare the rows of the three estimates, in the order they first appear.
/// What the proposed drawing has less of than what stays is demolition only
/// if items were altered. Otherwise new work covers it.
pub(super) fn compare(reports: [PlanRef<'_>; 3], altered: bool) -> Vec<Quantity> {
    type Key = [CString; 3];
    let mut order: Vec<Key> = vec![];
    let mut sums: HashMap<Key, [f64; 3]> = HashMap::new();
    for (index, report) in reports.into_iter().enumerate() {
        for row in report.field(c"rows").children() {
            let key = [c"category", c"description", c"unit"].map(|k| row.text(k).to_owned());
            let sum = sums.entry(key).or_insert_with_key(|key| {
                order.push(key.clone());
                [0.; 3]
            });
            let count = row.num(c"qty") + row.num(c"extra");
            if count.is_finite() {
                sum[index] += count;
            }
        }
    }
    let mut rows: Vec<_> = order
        .into_iter()
        .filter_map(|key| {
            let [existing, stays, proposed] = sums[&key];
            // Taking something out can need more of a material, such as the
            // drywall where a window was. That is a purchase, not demolition.
            let part = |n: f64| n.max(0.);
            let changed = if altered { part(stays - proposed) } else { 0. };
            let removed = part(existing - stays) + changed;
            let added = part(proposed - stays) + part(stays - existing);
            let net = proposed - existing;
            let [category, item, unit] = key.map(|s| s.to_string_lossy().into_owned());
            (removed >= 0.005 || added >= 0.005 || net.abs() >= 0.005)
                .then_some(Quantity { category, item, unit, removed, added, net })
        })
        .collect();
    let categories = cost_categories();
    let place = |name: &str| categories.iter().position(|c| c.to_bytes() == name.as_bytes());
    rows.sort_by_key(|row| place(&row.category).unwrap_or(categories.len()));
    rows
}

/// The differences, and whether an estimate reached its size limit.
///
/// # Safety
/// Run on the editor thread. The catalog and preferences stay unchanged.
pub(super) unsafe fn calculate(
    existing: PlanRef<'_>,
    proposed: PlanRef<'_>,
    model: &Model,
) -> (Vec<Quantity>, bool) {
    let reports = drawings(existing, proposed, model).map(|plan| {
        // SAFETY: the caller keeps the editor stable for this read.
        unsafe { catalog_report(plan.view()) }
    });
    let limited = reports.iter().any(|r| r.view().flag(c"limited"));
    let altered = model.rows.iter().any(|r| r.state == State::Altered);
    (compare(reports.each_ref().map(json::Owned::view), altered), limited)
}
