//! Placed schedules compared with the rows they would show now, and the
//! numbers in them. Schedules draw from the plan, so what can fall behind is
//! which rows, floors and rooms each copy was set up to show.
use super::engine::*;
use crate::*;
use std::{
    collections::{HashMap, HashSet},
    ffi::{CStr, CString},
};

/// Different schedules built for one check. Each reads the whole plan.
const TABLE_LIMIT: usize = 24;
const REVIEW: (Severity, Category) = (Severity::Review, Category::Schedules);
const PROBLEM: (Severity, Category) = (Severity::Problem, Category::Schedules);

/// One placed copy of a schedule.
struct Copy<'a> {
    row: PlanRef<'a>,
    sheet: Option<PlanRef<'a>>,
}

impl Copy<'_> {
    fn place(&self, check: &Check<'_>) -> String {
        match self.sheet {
            Some(sheet) => check.sheet_item(sheet, self.row),
            None => check.floor(self.row.text(c"levelId")),
        }
    }
    fn target(&self) -> Target {
        match self.sheet {
            Some(sheet) => sheet_target(sheet, self.row),
            None => object(c"planSchedules", self.row),
        }
    }
    fn ids(&self) -> [&CStr; 2] {
        [self.sheet.map_or(c"", |s| s.id()), self.row.id()]
    }
}

/// Copies that show the same table, perhaps a part each.
struct Group<'a> {
    key: &'a CStr,
    copies: Vec<Copy<'a>>,
}

fn groups<'a>(check: &mut Check<'a>) -> Vec<Group<'a>> {
    let mut copies: Vec<Copy<'a>> = check
        .rows(c"planSchedules")
        .map(|row| Copy { row, sheet: None })
        .collect();
    for sheet in check.sheets() {
        let items = sheet.field(c"items").children().take(ROW_LIMIT);
        copies.extend(
            items
                .filter(|i| i.is(c"kind", c"schedule") && !is_hidden(check.layout, *i))
                .map(|row| Copy {
                    row,
                    sheet: Some(sheet),
                }),
        );
    }
    let mut out: Vec<Group<'a>> = vec![];
    let mut index: HashMap<u64, usize> = HashMap::new();
    for copy in copies {
        let key = copy.row.text(c"scheduleId");
        let place = if copy.sheet.is_some() {
            c"sheet"
        } else {
            c"plan"
        };
        let similar = if copy.row.flag(c"sumSimilar") {
            c"1"
        } else {
            c"0"
        };
        let code = copy
            .row
            .field(c"spec")
            .stamp(issue_key("", &[key, place, similar]));
        let at = *index.entry(code).or_insert_with(|| {
            out.push(Group {
                key,
                copies: vec![],
            });
            out.len() - 1
        });
        out[at].copies.push(copy);
    }
    out
}

/// Rows that no copy shows, and rows that two copies show, counted from 1.
pub(super) fn coverage(parts: &[(i32, i32)], rows: i32) -> (Vec<(i32, i32)>, bool) {
    let mut parts: Vec<_> = parts
        .iter()
        .map(|&(a, b)| (a.clamp(0, rows), b.clamp(0, rows)))
        .filter(|p| p.0 < p.1)
        .collect();
    parts.sort_unstable();
    let (mut next, mut gaps, mut twice) = (0, vec![], false);
    for (a, b) in parts {
        if a > next {
            gaps.push((next + 1, a));
        }
        twice |= a < next;
        next = next.max(b);
    }
    if next < rows {
        gaps.push((next + 1, rows));
    }
    (gaps, twice)
}

fn range((from, to): (i32, i32)) -> String {
    if from == to {
        format!("row {from}")
    } else {
        format!("rows {from} to {to}")
    }
}

/// Filter names that match nothing in the unfiltered rows.
pub(super) fn unknown_names(rows: PlanRef<'_>, keys: [&CStr; 2], wanted: PlanRef<'_>) -> Vec<String> {
    if wanted.kind() != ARRAY || rows.count() == 0 {
        return vec![];
    }
    let known: HashSet<&CStr> = rows
        .children()
        .flat_map(|row| keys.map(|key| row.text(key)))
        .filter(|text| !text.is_empty())
        .collect();
    if known.is_empty() {
        return vec![];
    }
    wanted
        .children()
        .take(200)
        .map(|n| n.as_text())
        .filter(|n| !string(n).trim().is_empty() && !known.iter().any(|k| name_in(k, n)))
        .map(string)
        .collect()
}

fn group(check: &mut Check<'_>, group: &Group<'_>) {
    let Some(first) = group.copies.first() else {
        return;
    };
    let (library, plan, sum) = (check.facts.library, check.plan, check.facts.sum);
    let def = library.field(c"schedules").find_id(group.key);
    if def.is_null() {
        for copy in &group.copies {
            check.add(
                ("schedule-missing", &copy.ids()),
                PROBLEM,
                "Schedule type is not available".into(),
                copy.place(check),
                "Nothing is drawn here. Choose another schedule or delete it.".into(),
                copy.target(),
            );
        }
        return;
    }
    let title = string(def.text(c"title"));
    let table = placed_table_in(library, plan, first.row, sum);
    let table = table.item().view();
    let rows = table.field(c"rows").count();
    let mut report = |rule, kind, title: String, detail: String| {
        check.add(
            (rule, &first.ids()),
            kind,
            title,
            first.place(check),
            detail,
            first.target(),
        );
    };
    if rows == 0 {
        report(
            "schedule-empty",
            REVIEW,
            format!("{title} has no rows"),
            "Nothing in the plan matches it now. Check its floor and room filters, or delete it."
                .into(),
        );
    } else if table.flag(c"limited") {
        report(
            "schedule-limit",
            REVIEW,
            format!("{title} is cut short"),
            "It has more rows or text than one schedule can show. Split it by floor or room."
                .into(),
        );
    }
    let split = |c: &Copy<'_>| c.row.num(c"rowFrom") > 0. || c.row.has(c"rowTo");
    if first.sheet.is_some() && rows > 0 && group.copies.iter().all(split) {
        let parts: Vec<_> = group
            .copies
            .iter()
            .map(|c| {
                let end = c.row.number(c"rowTo", f64::from(rows));
                (c.row.num(c"rowFrom") as i32, end as i32)
            })
            .collect();
        let (gaps, twice) = coverage(&parts, rows);
        if !gaps.is_empty() {
            let missing: Vec<_> = gaps.into_iter().take(6).map(range).collect();
            // One part alone can be meant that way.
            report(
                "schedule-rows",
                if parts.len() > 1 { PROBLEM } else { REVIEW },
                format!("{title} is missing rows on the sheets"),
                format!(
                    "The schedule now has {rows} rows, but the parts on the sheets leave out {}. Place it again or change the row range.",
                    missing.join(", ")
                ),
            );
        }
        if twice {
            report(
                "schedule-twice",
                REVIEW,
                format!("{title} repeats rows"),
                "Two parts on the sheets show some of the same rows. Check their row ranges."
                    .into(),
            );
        }
    }
    let mut spec = first.row.field(c"spec");
    if spec.is_null() {
        spec = plan.field(c"scheduleSpecs").field(group.key);
    }
    if spec.field(c"floors").kind() == ARRAY || spec.field(c"rooms").kind() == ARRAY {
        let (all, _) = schedule_rows_in(library, plan, group.key, sum);
        let all = all.item().view();
        let mut lost = unknown_names(all, [c"floor", c"level"], spec.field(c"floors"));
        lost.extend(unknown_names(
            all,
            [c"room", c"location"],
            spec.field(c"rooms"),
        ));
        if !lost.is_empty() {
            lost.truncate(8);
            report(
                "schedule-filter",
                REVIEW,
                format!("{title} is filtered by a name that is not in use"),
                format!(
                    "Nothing matches: {}. A floor or room may have been renamed.",
                    lost.join(", ")
                ),
            );
        }
    }
    let kind = match group.key.to_bytes() {
        b"door-schedule" => c"door",
        b"window-schedule" => c"window",
        _ => return,
    };
    if rows == 0 || !spec.has(c"prefix") && !spec.has(c"start") {
        return;
    }
    // Labels on the plan are numbered by the drawing's own settings.
    let labels = plan.settings().field(c"scheduleLabels").field(kind);
    let default = if kind == c"door" { c"D" } else { c"W" };
    let prefix = if labels.has(c"prefix") {
        labels.text(c"prefix")
    } else {
        default
    };
    let start = |row: PlanRef<'_>| row.number(c"start", 1.).round();
    if spec.text(c"prefix") != prefix || start(spec) != start(labels) {
        report(
            "schedule-marks",
            REVIEW,
            format!("{title} is numbered differently from the plan"),
            format!(
                "It starts at {}{}, while {} labels on the plan start at {}{}.",
                string(spec.text(c"prefix")),
                start(spec),
                string(kind),
                string(prefix),
                start(labels)
            ),
        );
    }
}

/// The number of a row, which some schedules keep as text.
fn mark(row: PlanRef<'_>) -> Option<CString> {
    let key = [c"mark", c"no"].into_iter().find(|key| row.has(key))?;
    Some(if row.field(key).kind() == NUMBER {
        cstring(&row.num(key).to_string())
    } else {
        row.text(key).to_owned()
    })
}

/// What a row is about, to tell a shared number from a repeated row.
fn subject(row: PlanRef<'_>) -> u64 {
    [c"size", c"description", c"note", c"name", c"type"]
        .into_iter()
        .fold(0, |h, key| row.field(key).stamp(h))
}

fn row_target(row: PlanRef<'_>, copy: &Copy<'_>) -> Target {
    let refs: Vec<CString> = row
        .field(c"refs")
        .children()
        .take(50)
        .map(|r| r.as_text().to_owned())
        .collect();
    if refs.is_empty() {
        copy.target()
    } else {
        Target::Objects(c"openings", refs)
    }
}

/// Missing and repeated numbers in the schedules that were placed.
fn marks(check: &mut Check<'_>, groups: &[Group<'_>]) {
    let (library, plan) = (check.facts.library, check.plan);
    let mut done: HashMap<&CStr, HashSet<CString>> = HashMap::new();
    for group in groups {
        let Some(copy) = group.copies.first() else {
            continue;
        };
        let def = library.field(c"schedules").find_id(group.key);
        if def.is_null() || done.contains_key(group.key) || done.len() >= TABLE_LIMIT {
            continue;
        }
        if check.late() {
            return;
        }
        let title = string(def.text(c"title"));
        let is_assembly = group.key.to_bytes().ends_with(b"assembly-schedule");
        let records = schedule_records(library, plan, group.key, check.facts.sum);
        let mut used: HashMap<CString, PlanRef<'_>> = HashMap::new();
        let mut blank = vec![];
        for row in records.view().children() {
            let Some(mark) = mark(row) else {
                continue;
            };
            if string(&mark).trim().is_empty() {
                // Layers are listed under their assembly without a mark.
                if row.has(c"type") && is_assembly && row.text(c"type").is_empty() {
                    continue;
                }
                blank.push(row);
            } else if let Some(other) = used.get(&mark) {
                if subject(*other) != subject(row) {
                    check.add(
                        ("mark-twice", &[group.key, &mark]),
                        PROBLEM,
                        format!("Number {} is used twice", string(&mark)),
                        title.clone(),
                        "Two different rows of this schedule have the same number.".into(),
                        row_target(row, copy),
                    );
                }
            } else {
                used.insert(mark, row);
            }
        }
        if let Some(&row) = blank.first() {
            check.add(
                ("mark-missing", &[group.key]),
                PROBLEM,
                format!(
                    "{} without a number",
                    count_text(blank.len(), "schedule row")
                ),
                title,
                "Give these a number so notes and labels can refer to them.".into(),
                row_target(row, copy),
            );
        }
        let used = used.into_keys().collect();
        done.insert(group.key, used);
    }
    if let (Some(doors), Some(windows)) = (done.get(c"door-schedule"), done.get(c"window-schedule"))
    {
        let shared = doors.iter().filter(|m| windows.contains(*m)).min();
        if let Some(shared) = shared {
            check.add(
                ("mark-shared", &[]),
                REVIEW,
                "Doors and windows use the same numbers".into(),
                "Door and window schedules".into(),
                format!(
                    "Both have a {}. Give doors and windows a different prefix.",
                    string(shared)
                ),
                Target::Nowhere,
            );
        }
    }
}

pub(super) fn run(check: &mut Check<'_>) {
    let found = groups(check);
    if found.len() > TABLE_LIMIT {
        check.cut_short();
    }
    for item in found.iter().take(TABLE_LIMIT) {
        if check.late() {
            return;
        }
        group(check, item);
    }
    marks(check, &found);
}
