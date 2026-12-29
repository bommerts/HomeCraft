//! The check engine. It only reads the plan it is given, so a check never
//! changes a drawing, and every rule can run on a small test plan.
use super::{measure, references, specs, tables, words};
use crate::*;
use std::{
    collections::{HashMap, HashSet},
    ffi::{CStr, CString},
    time::{Duration, Instant},
};

/// Findings kept for one rule, and for the whole report.
pub(super) const RULE_LIMIT: usize = 200;
pub(super) const ISSUE_LIMIT: usize = 2000;
/// Rows read from any one list of the plan.
pub(super) const ROW_LIMIT: usize = 20_000;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(super) enum Severity {
    Problem,
    Review,
}

impl Severity {
    pub(super) fn label(self) -> &'static str {
        ["Problem", "Review"][self as usize]
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(super) enum Category {
    References,
    Macros,
    TitleBlock,
    SheetLayout,
    Pictures,
    Schedules,
    Dimensions,
    Insulation,
    Materials,
    Redlines,
}

impl Category {
    pub(super) const ALL: [Category; 10] = [
        Self::References,
        Self::Macros,
        Self::TitleBlock,
        Self::SheetLayout,
        Self::Pictures,
        Self::Schedules,
        Self::Dimensions,
        Self::Insulation,
        Self::Materials,
        Self::Redlines,
    ];
    pub(super) fn label(self) -> &'static str {
        [
            "References",
            "Macros",
            "Title Block",
            "Sheet Layout",
            "Pictures",
            "Schedules",
            "Dimensions",
            "Insulation",
            "Materials",
            "Redlines",
        ][self as usize]
    }
}

/// Where Go To leads. Only IDs are kept, never addresses in the plan.
#[derive(Clone, PartialEq, Debug)]
pub(super) enum Target {
    /// One or more rows of the same plan list, on the floor of the first.
    Objects(&'static CStr, Vec<CString>),
    Floor(CString),
    Detail(CString),
    Section(CString),
    /// A sheet, and an item on it unless the ID is empty.
    Sheet(CString, CString),
    Redline(CString),
    WallTypes,
    Assemblies,
    Estimate,
    Nowhere,
}

#[derive(Clone, Debug)]
pub(super) struct Issue {
    pub(super) severity: Severity,
    pub(super) category: Category,
    pub(super) title: String,
    pub(super) place: String,
    pub(super) detail: String,
    pub(super) target: Target,
    /// Made from the rule and the IDs it is about, so that it stays the
    /// same while the wording, sizes and order of the drawing change.
    pub(super) key: u64,
}

/// What a check reads. Facts that need the running editor come from the
/// caller, so that the engine itself does not depend on it.
pub(super) struct Facts<'a> {
    pub(super) library: PlanRef<'a>,
    pub(super) plan: PlanRef<'a>,
    /// Whether identical openings share a schedule row.
    pub(super) sum: bool,
    pub(super) today: String,
    /// Estimate lines without a price.
    pub(super) unpriced: usize,
    /// The extent of an item on a sheet, in paper inches.
    pub(super) size: &'a dyn Fn(PlanRef<'_>, PlanRef<'_>, PlanRef<'_>) -> Bounds,
    pub(super) time: Duration,
}

pub(super) struct Report {
    pub(super) issues: Vec<Issue>,
    /// Some checks stopped early at a limit.
    pub(super) limited: bool,
}

pub(super) struct Check<'a> {
    pub(super) facts: &'a Facts<'a>,
    pub(super) plan: PlanRef<'a>,
    pub(super) layout: PlanRef<'a>,
    issues: Vec<Issue>,
    counts: HashMap<&'static str, usize>,
    seen: HashSet<u64>,
    end: Instant,
    limited: bool,
}

pub(super) fn string(text: &CStr) -> String {
    text.to_string_lossy().into_owned()
}

/// One line of at most `limit` characters.
pub(super) fn short(text: &str, limit: usize) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= limit {
        return line;
    }
    let mut cut: String = line.chars().take(limit).collect();
    cut.push_str("...");
    cut
}

pub(super) fn count_text(count: usize, one: &str) -> String {
    format!("{count} {one}{}", if count == 1 { "" } else { "s" })
}

pub(super) fn issue_key(rule: &str, ids: &[&CStr]) -> u64 {
    let hash = fnv64(14695981039346656037, rule.bytes());
    ids.iter().fold(hash, |h, id| {
        fnv64(h, id.to_bytes_with_nul().iter().copied())
    })
}

impl<'a> Check<'a> {
    /// Record one finding. The same rule and IDs are only listed once.
    pub(super) fn add(
        &mut self,
        (rule, ids): (&'static str, &[&CStr]),
        (severity, category): (Severity, Category),
        title: String,
        place: String,
        detail: String,
        target: Target,
    ) {
        let key = issue_key(rule, ids);
        let count = self.counts.entry(rule).or_default();
        if self.seen.contains(&key) {
            return;
        }
        if *count >= RULE_LIMIT || self.issues.len() >= ISSUE_LIMIT {
            self.limited = true;
            return;
        }
        *count += 1;
        self.seen.insert(key);
        self.issues.push(Issue {
            severity,
            category,
            title,
            place,
            detail,
            target,
            key,
        });
    }

    /// True once the time for this check is used up.
    pub(super) fn late(&mut self) -> bool {
        let late = Instant::now() >= self.end;
        self.limited |= late;
        late
    }

    pub(super) fn cut_short(&mut self) {
        self.limited = true;
    }

    /// The rows of a plan list, up to the row limit.
    pub(super) fn rows(&mut self, key: &CStr) -> impl Iterator<Item = PlanRef<'a>> {
        let list = self.plan.field(key);
        self.limited |= list.count().max(0) as usize > ROW_LIMIT;
        list.children().take(ROW_LIMIT)
    }

    /// Sheets that print, which are the ones with something on them.
    pub(super) fn sheets(&self) -> Vec<PlanRef<'a>> {
        self.layout
            .field(c"sheets")
            .children()
            .take(128)
            .filter(|s| s.field(c"items").count() > 0)
            .collect()
    }

    pub(super) fn floor(&self, level: &CStr) -> String {
        string(self.plan.field(c"levels").find_id(level).text(c"name"))
    }

    pub(super) fn sheet(&self, sheet: PlanRef<'_>) -> String {
        if sheet.is(c"id", MASTER_SHEET) {
            return "Master sheet".into();
        }
        let number = string(sheet.text(c"number"));
        if !number.trim().is_empty() {
            return format!("Sheet {}", number.trim());
        }
        let index = self.layout.field(c"sheets").id_index(sheet.id());
        format!("Sheet in position {}", index.map_or(0, |i| i + 1))
    }

    pub(super) fn sheet_item(&self, sheet: PlanRef<'_>, item: PlanRef<'_>) -> String {
        format!("{}, {}", self.sheet(sheet), string(sheet_item_label(item)))
    }
}

/// The page that holds the items repeated on every sheet.
pub(super) const MASTER_SHEET: &CStr = c"__master__";

pub(super) fn sheet_target(sheet: PlanRef<'_>, item: PlanRef<'_>) -> Target {
    // The sheet editor opens the master sheet under an empty name.
    let sheet = if sheet.is(c"id", MASTER_SHEET) {
        c""
    } else {
        sheet.id()
    };
    Target::Sheet(sheet.to_owned(), item.id().to_owned())
}

pub(super) fn object(group: &'static CStr, row: PlanRef<'_>) -> Target {
    Target::Objects(group, vec![row.id().to_owned()])
}

fn redlines(check: &mut Check<'_>) {
    for file in check.plan.property(c"redlines.files").children().take(256) {
        let mut pages: Vec<(i32, usize, &CStr)> = vec![];
        for row in file.field(c"marks").children().take(ROW_LIMIT) {
            if !crate::redlines::is_open(row) {
                continue;
            }
            let page = row.num(c"page").clamp(0., 1e6) as i32;
            match pages.iter_mut().find(|p| p.0 == page) {
                Some(found) => found.1 += 1,
                None => pages.push((page, 1, row.id())),
            }
        }
        for (page, count, first) in pages {
            let number = cstring(&page.to_string());
            check.add(
                ("redline", &[file.id(), &number]),
                (Severity::Review, Category::Redlines),
                format!("{} not finished", count_text(count, "redline")),
                format!("{}, page {}", string(file.text(c"name")), page + 1),
                "These reviewer markups are still open or in progress. Mark them done in Redline Manager when they are handled.".into(),
                Target::Redline(first.to_owned()),
            );
        }
    }
}

fn prices(check: &mut Check<'_>) {
    let count = check.facts.unpriced;
    if count > 0 {
        check.add(
            ("price", &[]),
            (Severity::Review, Category::Materials),
            format!("{} without a price", count_text(count, "material")),
            "Cost estimate".into(),
            "The estimate total leaves these out. Add prices if you use the estimate.".into(),
            Target::Estimate,
        );
    }
}

pub(super) fn cstring(text: &str) -> CString {
    CString::new(text.replace('\0', "")).unwrap_or_default()
}

pub(super) fn run(facts: &Facts<'_>) -> Report {
    let mut check = Check {
        facts,
        plan: facts.plan,
        layout: facts.plan.field(c"layout"),
        issues: vec![],
        counts: HashMap::new(),
        seen: HashSet::new(),
        end: Instant::now() + facts.time,
        limited: false,
    };
    // Quick rules first, so that a very large plan still gets them all.
    references::run(&mut check);
    redlines(&mut check);
    prices(&mut check);
    let texts = words::collect(&mut check);
    words::run(&mut check, &texts);
    specs::run(&mut check, &texts);
    tables::run(&mut check);
    measure::run(&mut check);
    let mut issues = check.issues;
    issues.sort_by_key(|i| (i.severity, i.category));
    Report {
        issues,
        limited: check.limited,
    }
}
