//! Compares the wanted pages with the layout, and decides what is added,
//! updated and kept. A page or drawing the user changed is never replaced.
//!
//! Every generated page and item carries a `set` mark with a stable role and
//! a print of its contents. When the print no longer matches, the user has
//! edited it. The mark also has the title and number that were generated, so
//! a new title or number is recognized on its own.
use super::pack::*;
use super::*;

pub(super) const MARK: &CStr = c"set";
pub(super) const RECORD: &CStr = c"sheetSet";
const ROLE_LIMIT: usize = 200;
const SEEN_LIMIT: usize = 1024;

/// A print of the contents, whatever the order of the fields. IDs and marks
/// are left out, and numbers are rounded past the precision of a file.
pub(super) fn print_of(value: PlanRef<'_>) -> u64 {
    fn mix(hash: u64, bytes: &[u8]) -> u64 {
        bytes.iter().fold(hash, |h, &b| {
            (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
        })
    }
    fn walk(value: PlanRef<'_>, depth: u32) -> u64 {
        let start = mix(0xcbf2_9ce4_8422_2325, &value.kind().to_le_bytes());
        if depth == 0 {
            return start;
        }
        // The editor may bring a title from its source up to date. A title
        // that the user typed is no longer marked as generated.
        let follows = value.kind() == OBJECT && value.flag(c"generatedTitle");
        match value.kind() {
            OBJECT => value
                .children()
                .filter_map(|row| Some((row.key()?, row)))
                .filter(|(key, row)| {
                    *key != MARK
                        && *key != c"id"
                        && !(follows && *key == c"title")
                        && !row.is_null()
                        && row.kind() != NIL
                })
                // Adding makes the order of the fields unimportant.
                .fold(start, |sum, (key, row)| {
                    let one = mix(
                        mix(start, key.to_bytes()),
                        &walk(row, depth - 1).to_le_bytes(),
                    );
                    sum.wrapping_add(one.rotate_left(17).wrapping_mul(0x9e37_79b9_7f4a_7c15))
                }),
            ARRAY => value.children().fold(start, |hash, row| {
                mix(hash, &walk(row, depth - 1).to_le_bytes())
            }),
            STRING => mix(start, value.as_text().to_bytes()),
            _ => {
                let number = value.scalar_number();
                let number = if number.is_finite() {
                    (number * 1e4).round() as i64
                } else {
                    0
                };
                mix(start, &number.to_le_bytes())
            }
        }
    }
    walk(value, 12)
}

fn same_item(a: PlanRef<'_>, b: PlanRef<'_>) -> bool {
    print_of(a) == print_of(b) && a.text(c"title") == b.text(c"title")
}

fn print_text(print: u64) -> CString {
    native(&format!("{print:016x}"))
}

/// The settings of a page that are part of the set, apart from its items.
fn page_print(sheet: PlanRef<'_>) -> u64 {
    let mut own = json::Owned::empty_object();
    for key in [
        c"paper",
        c"orientation",
        c"strip",
        c"noMaster",
        c"description",
        c"inTable",
    ] {
        if let Some(value) = sheet
            .field(key)
            .duplicate()
            .filter(|v| v.view().kind() != NIL)
        {
            own.edit().replace(key, value);
        }
    }
    print_of(own.view())
}

fn role_of(row: PlanRef<'_>) -> Option<String> {
    let role = row.field(MARK).text(c"role").to_bytes();
    if role.is_empty() || role.len() > ROLE_LIMIT {
        return None;
    }
    std::str::from_utf8(role).ok().map(str::to_owned)
}

/// Drop marks that this module could not have written.
pub(super) fn clean_marks(sheet: &mut PlanEdit<'_>) {
    let valid = |row: PlanRef<'_>| {
        let mark = row.field(MARK);
        mark.kind() == OBJECT
            && role_of(row).is_some()
            && mark.text(c"print").to_bytes().len() == 16
            && [c"name", c"number"]
                .iter()
                .all(|k| mark.text(k).to_bytes().len() <= 512)
    };
    if sheet.view().has(MARK)
        && (!valid(sheet.view())
            || Kind::of_role(
                sheet
                    .view()
                    .field(MARK)
                    .text(c"role")
                    .to_str()
                    .unwrap_or(""),
            )
            .is_none()
            || sheet.view().field(MARK).field(c"items").count() > SEEN_LIMIT as i32)
    {
        sheet.unset(MARK);
    }
    let marked = sheet.view().has(MARK);
    let mut items = sheet.field(c"items");
    for i in 0..items.view().count() {
        let row = items.view().at(i);
        // Items copied to another page belong to the user there.
        if row.has(MARK) && (!marked || !valid(row)) {
            items.at(i).unset(MARK);
        }
    }
}

pub(super) fn clean_record(layout: &mut PlanEdit<'_>) {
    let record = layout.view().field(RECORD);
    if record.is_null() {
        return;
    }
    if record.kind() != OBJECT {
        layout.unset(RECORD);
        return;
    }
    let recipe = Recipe::read(record.field(c"recipe")).write();
    let seen = read_seen(record);
    layout.replace(RECORD, record_of(recipe, &seen));
}

fn read_seen(record: PlanRef<'_>) -> Vec<String> {
    record
        .field(c"seen")
        .children()
        .take(SEEN_LIMIT)
        .filter(|row| row.as_text().to_bytes().len() <= ROLE_LIMIT)
        .filter_map(|row| row.as_text().to_str().ok())
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
        .collect()
}

fn record_of(recipe: json::Owned, seen: &[String]) -> json::Owned {
    let mut record = json::Owned::empty_object();
    let mut list = json::Owned::empty_array();
    for text in seen.iter().take(SEEN_LIMIT) {
        list.edit().append_owned(json::Owned::text(&native(text)));
    }
    record.edit().replace(c"recipe", recipe);
    record.edit().replace(c"seen", list);
    record
}

/// Everything the dialog needs, copied out of the drawing.
pub(super) struct Facts {
    pub(super) layout: json::Owned,
    pub(super) metric: bool,
    pub(super) level: CString,
    pub(super) layers: CString,
    pub(super) sources: Vec<Source>,
    /// Paper covered by every item of a generated page, by item ID.
    pub(super) boxes: HashMap<CString, Bounds>,
    /// Paper covered by the page template.
    pub(super) template: Vec<Bounds>,
    pub(super) heading: Option<CString>,
    pub(super) picture: Option<json::Owned>,
}

/// Choices made in the list. The key is a role, or "page:" and an ID.
#[derive(Default)]
pub(super) struct Tweaks {
    pub(super) checked: HashMap<String, bool>,
    pub(super) order: Vec<String>,
    pub(super) names: HashMap<String, String>,
    pub(super) numbers: HashMap<String, String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Action {
    Add,
    Update,
    Keep,
    /// Generated earlier, unchanged, and with nothing left to show.
    Remove,
}

pub(super) struct Row {
    pub(super) key: String,
    pub(super) kind: Option<Kind>,
    pub(super) action: Action,
    /// The action will be carried out.
    pub(super) on: bool,
    pub(super) number: String,
    pub(super) name: String,
    pub(super) contents: String,
    pub(super) scale: String,
    pub(super) review: Vec<String>,
    pub(super) detail: Vec<String>,
    /// Position in the layout now.
    index: Option<i32>,
    /// The page as it will be, or as it is.
    sheet: json::Owned,
    /// Title and number before the user's own.
    auto_name: String,
    auto_number: String,
    /// The user changed the drawings on this page.
    edited: bool,
    own_name: bool,
    own_number: bool,
    /// The number was typed in this dialog.
    typed: bool,
    changed: bool,
    pub(super) sets: Vec<CString>,
}

impl Row {
    /// The page is in the finished layout.
    pub(super) fn present(&self) -> bool {
        match self.action {
            Action::Add => self.on,
            Action::Remove => !self.on,
            _ => true,
        }
    }
    pub(super) fn act(&self) -> &'static str {
        match (self.action, self.on) {
            (Action::Add, true) => "Add",
            (Action::Add, false) => "Leave out",
            (Action::Update, true) => "Update",
            (Action::Remove, true) => "Remove",
            _ => "Keep",
        }
    }
}

pub(super) struct Set {
    pub(super) rows: Vec<Row>,
    pub(super) moved: bool,
    seen: Vec<String>,
}

impl Set {
    pub(super) fn count(&self, act: &str) -> usize {
        self.rows.iter().filter(|r| r.act() == act).count()
    }
    pub(super) fn pages(&self) -> usize {
        self.rows.iter().filter(|r| r.present()).count()
    }
    pub(super) fn changes(&self) -> bool {
        self.moved || self.rows.iter().any(|r| r.on)
    }
}

/// A page of the layout that this module made.
struct Known {
    index: i32,
    role: String,
    edited: bool,
    /// Sources it was made with, including those the user removed.
    sources: Vec<String>,
}

fn source_part(role: &str) -> &str {
    role.split('/').next().unwrap_or(role)
}

fn scan(layout: PlanRef<'_>) -> Vec<Known> {
    let mut known: Vec<Known> = Vec::new();
    for (index, sheet) in layout.field(c"sheets").children().enumerate() {
        let Some(role) = role_of(sheet).filter(|r| Kind::of_role(r).is_some()) else {
            continue;
        };
        if known.iter().any(|k| k.role == role) {
            continue;
        }
        let mark = sheet.field(MARK);
        let expected: Vec<&CStr> = mark
            .field(c"items")
            .children()
            .map(|r| r.as_text())
            .collect();
        let mut found = HashSet::new();
        let untouched = sheet.field(c"items").children().all(|item| {
            let own = item.field(MARK);
            found.insert(own.text(c"role"))
                && own.text(c"print") == print_text(print_of(item)).as_c_str()
        }) && found.len() == expected.len()
            && expected.iter().all(|role| found.contains(role))
            && mark.text(c"print") == print_text(page_print(sheet)).as_c_str();
        let mut sources: Vec<String> = Vec::new();
        for role in &expected {
            let id = source_part(role.to_str().unwrap_or("")).to_owned();
            if !sources.contains(&id) {
                sources.push(id);
            }
        }
        known.push(Known {
            index: index as i32,
            role,
            edited: !untouched,
            sources,
        });
    }
    known
}

fn in_group(role: &str, group: &str) -> bool {
    role.strip_prefix(group).is_some_and(|rest| {
        rest.is_empty()
            || rest
                .strip_prefix('#')
                .is_some_and(|n| n.parse::<u32>().is_ok())
    })
}

fn page_number(role: &str) -> u32 {
    role.rsplit_once('#')
        .and_then(|(_, n)| n.parse().ok())
        .unwrap_or(1)
}

fn page_role(group: &str, n: usize) -> String {
    if n == 0 {
        group.to_owned()
    } else {
        format!("{group}#{}", n + 1)
    }
}

/// Unique titles for the pages of one group.
fn page_name(
    recipe: &Recipe,
    kind: Kind,
    sources: &[&Source],
    role: &str,
    on_page: &[&str],
) -> String {
    if !matches!(
        kind,
        Kind::Cover
            | Kind::Notes
            | Kind::Elevation
            | Kind::Section
            | Kind::Schedule
            | Kind::Detail
            | Kind::View
    ) {
        // One drawing gives the page its name, unless a template renamed it.
        let base = recipe.title(kind);
        let title = sources
            .iter()
            .find(|s| on_page.contains(&s.id.as_str()))
            .map(|s| s.title.to_string_lossy().into_owned());
        return match title {
            Some(title) if title != kind.info().title => title,
            _ => base.to_owned(),
        };
    }
    let base = recipe.title(kind);
    match role.rsplit_once('#') {
        Some((_, n)) => format!("{base} {n}"),
        None => base.to_owned(),
    }
}

fn describe(sheet: PlanRef<'_>) -> (String, String) {
    let mut names: Vec<String> = Vec::new();
    let mut details = 0;
    let mut scale: Option<CString> = None;
    let mut mixed = false;
    for item in sheet.field(c"items").children() {
        let title = clean_line(item.text(c"title"), 60);
        if is_detail(item) {
            details += 1;
        }
        let name = match item.text(c"kind").to_bytes() {
            b"plan" | b"elevation" | b"view3d" | b"schedule" | b"image" => title,
            b"table" if item.is(c"table", c"revisions") => "Revisions".to_owned(),
            b"table" => "Sheet index".to_owned(),
            _ => String::new(),
        };
        if !name.is_empty() && !names.contains(&name) {
            names.push(name);
        }
        if matches!(item.text(c"kind").to_bytes(), b"plan" | b"elevation") {
            let next = printed_scale(item);
            mixed |= scale.as_ref().is_some_and(|s| *s != next);
            scale = Some(next);
        }
    }
    let contents = if details > 2 {
        format!("{details} details")
    } else if names.is_empty() && sheet.field(c"items").count() > 0 {
        "Notes".to_owned()
    } else {
        names.join(", ")
    };
    let scale = match scale {
        Some(_) if mixed => "As noted".to_owned(),
        Some(scale) => scale.to_string_lossy().into_owned(),
        None => String::new(),
    };
    (contents, scale)
}

fn existing_row(layout: PlanRef<'_>, index: i32, known: Option<&Known>) -> Row {
    let sheet = layout.field(c"sheets").at(index);
    let mark = sheet.field(MARK);
    let (contents, scale) = describe(sheet);
    let name = sheet.text(c"name").to_string_lossy().into_owned();
    let number = sheet.text(c"number").to_string_lossy().into_owned();
    let auto_number = mark.text(c"number").to_string_lossy().into_owned();
    let auto_name = mark.text(c"name").to_string_lossy().into_owned();
    let own_number = if auto_number.is_empty() {
        sheet.flag(c"customNumber")
    } else {
        number != auto_number
    };
    let detail = match known {
        None => "This is your own page. It stays as it is.",
        Some(k) if k.edited => "You changed this page. Your changes stay.",
        Some(_) => "This page is up to date.",
    };
    Row {
        key: known.map_or_else(
            || format!("page:{}", sheet.id().to_string_lossy()),
            |k| k.role.clone(),
        ),
        kind: known.and_then(|k| Kind::of_role(&k.role)),
        action: Action::Keep,
        on: false,
        own_name: known.is_none() || name != auto_name,
        own_number: known.is_none() || own_number,
        number,
        name,
        contents,
        scale,
        review: Vec::new(),
        detail: vec![detail.to_owned()],
        index: Some(index),
        sheet: sheet.duplicate().unwrap_or_else(json::Owned::empty_object),
        auto_name,
        auto_number,
        edited: known.is_some_and(|k| k.edited),
        typed: false,
        changed: false,
        sets: Vec::new(),
    }
}

fn item_with_role<'a>(sheet: PlanRef<'a>, role: &CStr) -> Option<PlanRef<'a>> {
    sheet
        .field(c"items")
        .children()
        .find(|item| item.field(MARK).text(c"role") == role)
}

/// Mark an item with its role and what it contains now.
fn mark_item(item: &mut PlanEdit<'_>, role: &CStr) {
    let print = print_text(print_of(item.view()));
    let mut mark = item.ensure_object(MARK);
    mark.set_text(c"role", role);
    mark.set_text(c"print", &print);
}

struct Builder<'a> {
    facts: &'a mut Facts,
    recipe: &'a Recipe,
    known: Vec<Known>,
    seen: Vec<String>,
    stock: Paper,
    template_clear: bool,
}

impl Builder<'_> {
    /// A drawing on another unchanged page of its group, before it moves.
    fn elsewhere(&self, group: &str, role: &CStr) -> Option<PlanRef<'_>> {
        let sheets = self.facts.layout.view().field(c"sheets");
        self.known
            .iter()
            .filter(|k| !k.edited && in_group(&k.role, group))
            .find_map(|k| item_with_role(sheets.at(k.index), role))
    }

    /// Turn placed drawings into a page. An unchanged page keeps its ID and
    /// the IDs of its items, which callouts and mark-ups refer to.
    fn sheet(&self, page: Page, role: &str, old: PlanRef<'_>) -> json::Owned {
        let mut sheet = old.duplicate().unwrap_or_else(json::Owned::empty_object);
        let mut fresh = self.recipe.page();
        for key in [c"strip", c"noMaster"] {
            if !fresh.view().has(key) {
                sheet.edit().unset(key);
            }
        }
        let group = role.split('#').next().unwrap_or(role);
        let mut roles = json::Owned::empty_array();
        {
            let mut items = fresh.edit().into_field(c"items");
            for (_, item) in &page.items {
                if let Some(copy) = item.view().duplicate() {
                    items.append_owned(copy);
                }
            }
            settle_items(&mut items, &self.facts.level, &self.facts.layers);
            for (i, (role, _)) in page.items.iter().enumerate() {
                let role = native(role);
                roles.edit().append_owned(json::Owned::text(&role));
                let mut item = items.at(i as i32);
                let before = item_with_role(old, &role).or_else(|| self.elsewhere(group, &role));
                if let Some(before) = before {
                    item.set_text(c"id", before.id());
                    // A detail keeps the number that callouts already show.
                    if before.is(c"detailId", item.view().text(c"detailId"))
                        && before.has(c"detailNumber")
                    {
                        item.set_text(c"detailNumber", before.text(c"detailNumber"));
                    }
                }
                mark_item(&mut item, &role);
            }
        }
        sheet.edit().merge(fresh);
        let print = print_text(page_print(sheet.view()));
        let mut mark = json::Owned::empty_object();
        mark.edit().set_text(c"role", &native(role));
        mark.edit().set_text(c"print", &print);
        mark.edit().replace(c"items", roles);
        for key in [c"name", c"number"] {
            let text = old.field(MARK).text(key);
            if !text.is_empty() {
                mark.edit().set_text(key, text);
            }
        }
        sheet.edit().replace(MARK, mark);
        sheet
    }

    fn row(
        &self,
        page: Page,
        role: String,
        name: String,
        at: Option<i32>,
        default_on: bool,
    ) -> Row {
        let kind = Kind::of_role(&role).unwrap_or(Kind::Cover);
        let old = at.map_or(PlanRef::empty(), |i| {
            self.facts.layout.view().field(c"sheets").at(i)
        });
        let review = page.review.clone();
        let sheet = self.sheet(page, &role, old);
        let (contents, scale) = describe(sheet.view());
        let mut row = match at {
            Some(i) => existing_row(
                self.facts.layout.view(),
                i,
                self.known.iter().find(|k| k.index == i),
            ),
            None => Row {
                key: role,
                kind: Some(kind),
                action: Action::Add,
                on: default_on,
                number: String::new(),
                name: name.clone(),
                contents: String::new(),
                scale: String::new(),
                review: Vec::new(),
                detail: vec![format!("New page with {}.", lower_list(&contents))],
                index: None,
                sheet: json::Owned::empty_object(),
                auto_name: String::new(),
                auto_number: String::new(),
                edited: false,
                own_name: false,
                own_number: false,
                typed: false,
                changed: true,
                sets: Vec::new(),
            },
        };
        if at.is_some() {
            let changes = differences(old, sheet.view());
            if !changes.is_empty() {
                row.changed = true;
                row.detail = changes;
            }
        }
        if row.changed {
            row.contents = contents;
            row.scale = scale;
            row.sheet = sheet;
        }
        row.review = review;
        if !self.template_clear {
            row.review
                .push("The page template may cover part of this page.".to_owned());
        }
        row.auto_name = name;
        row
    }

    /// Plan the pages for one group and add them to the rows.
    fn group(&mut self, group: &str, rows: &mut Vec<Row>) {
        let kind = Kind::of_role(group).unwrap_or(Kind::Cover);
        // Take the group out, so the pages can be packed while the rest of
        // the facts are read.
        let (mut mine, rest): (Vec<Source>, Vec<Source>) = std::mem::take(&mut self.facts.sources)
            .into_iter()
            .partition(|s| s.group() == group);
        self.facts.sources = rest;

        // A schedule split over an edited page and others stays complete.
        let mut fixed: Vec<usize> = (0..self.known.len())
            .filter(|&i| in_group(&self.known[i].role, group) && self.known[i].edited)
            .collect();
        loop {
            let more: Vec<usize> = (0..self.known.len())
                .filter(|&i| in_group(&self.known[i].role, group) && !fixed.contains(&i))
                .filter(|&i| {
                    let shares = |f: &usize| {
                        self.known[*f]
                            .sources
                            .iter()
                            .any(|s| self.known[i].sources.contains(s))
                    };
                    fixed.iter().any(shares)
                })
                .collect();
            if more.is_empty() {
                break;
            }
            fixed.extend(more);
        }
        let covered: HashSet<String> = fixed
            .iter()
            .flat_map(|&i| self.known[i].sources.iter().cloned())
            .collect();
        // Fill the pages in the order they were made, even if the user has
        // moved them since.
        let mut free: Vec<usize> = (0..self.known.len())
            .filter(|i| in_group(&self.known[*i].role, group) && !fixed.contains(i))
            .collect();
        free.sort_by_key(|&i| page_number(&self.known[i].role));
        let mut free = VecDeque::from(free);
        // Anything offered before and found on no page was left out or
        // removed on purpose.
        let absent = |s: &Source| {
            self.seen.contains(&s.known_as())
                && !self
                    .known
                    .iter()
                    .any(|k| in_group(&k.role, group) && k.sources.contains(&s.id))
        };
        let gone: HashSet<String> = mine
            .iter()
            .filter(|s| absent(s))
            .map(|s| s.id.clone())
            .collect();

        if !fixed.is_empty() {
            self.refresh(&fixed, &mut mine, kind, rows);
        }
        let mut taken: HashSet<String> = self
            .known
            .iter()
            .filter(|k| in_group(&k.role, group))
            .map(|k| k.role.clone())
            .collect();
        for left_out in [false, true] {
            let mut chosen: Vec<&mut Source> = mine
                .iter_mut()
                .filter(|s| !covered.contains(&s.id) && gone.contains(&s.id) == left_out)
                .collect();
            let pages = pack(&mut chosen, &self.stock);
            for page in pages {
                let slot = if left_out || page.items.is_empty() {
                    None
                } else {
                    free.pop_front()
                };
                let role = slot.map_or_else(
                    || {
                        (0..)
                            .map(|n| page_role(group, n))
                            .find(|role| !taken.contains(role))
                            .unwrap_or_default()
                    },
                    |i| self.known[i].role.clone(),
                );
                taken.insert(role.clone());
                let ids: Vec<&str> = page.items.iter().map(|(id, _)| source_part(id)).collect();
                let all: Vec<&Source> = mine.iter().collect();
                let name = page_name(self.recipe, kind, &all, &role, &ids);
                let sets: Vec<CString> = all
                    .iter()
                    .filter(|s| ids.contains(&s.id.as_str()))
                    .filter_map(|s| s.set.clone())
                    .collect();
                let mut row = self.row(
                    page,
                    role,
                    name,
                    slot.map(|i| self.known[i].index),
                    !left_out,
                );
                row.sets = sets;
                if left_out {
                    row.review.push(
                        "You removed this or left it out before. Check it to add it.".to_owned(),
                    );
                }
                rows.push(row);
            }
        }
        // Pages with nothing left to show are only removed on request.
        for i in free {
            let known = &self.known[i];
            let mut row = existing_row(self.facts.layout.view(), known.index, Some(known));
            row.action = Action::Remove;
            row.detail =
                vec!["Nothing in the plan needs this page now. Check it to remove it.".to_owned()];
            row.review.push("No longer needed.".to_owned());
            rows.push(row);
        }
        self.facts.sources.append(&mut mine);
    }

    /// Keep edited pages. Drawings the user did not touch may still be
    /// updated, when that covers nothing it did not cover before.
    fn refresh(&self, fixed: &[usize], mine: &mut [Source], kind: Kind, rows: &mut Vec<Row>) {
        let mut all: Vec<&mut Source> = mine.iter_mut().collect();
        let fresh = if matches!(kind, Kind::Schedule | Kind::Notes | Kind::Detail) {
            Vec::new()
        } else {
            pack(&mut all, &self.stock)
        };
        for &i in fixed {
            let known = &self.known[i];
            let mut row = existing_row(self.facts.layout.view(), known.index, Some(known));
            let wanted = self.recipe.page();
            let same_paper = [c"paper", c"orientation", c"strip"]
                .iter()
                .all(|key| wanted.view().text(key) == row.sheet.view().text(key));
            let page = fresh
                .iter()
                .find(|p| p.items.iter().any(|(id, _)| known.sources.contains(id)));
            if let Some(page) = page.filter(|_| same_paper) {
                self.refresh_items(&mut row, page);
            }
            rows.push(row);
        }
    }

    fn refresh_items(&self, row: &mut Row, page: &Page) {
        let caption = |b: Bounds, item: PlanRef<'_>| {
            let more = if item.flag(c"showTitle") && !item.is(c"kind", c"schedule") {
                0.4
            } else {
                0.
            };
            Bounds {
                hi: add(b.hi, v(0., more)),
                ..b
            }
        };
        let mut boxes: Vec<(CString, Bounds)> = row
            .sheet
            .view()
            .field(c"items")
            .children()
            .map(|item| {
                let id = item.id().to_owned();
                let known = self.facts.boxes.get(&id).copied();
                let own = box_at(item.xy(), v(item.num(c"w"), item.num(c"h")));
                (id, caption(known.unwrap_or(own), item))
            })
            .collect();
        let mut notes = Vec::new();
        for (role, wanted) in &page.items {
            let role = native(role);
            let Some(old) = item_with_role(row.sheet.view(), &role) else {
                continue;
            };
            if old.field(MARK).text(c"print") != print_text(print_of(old)).as_c_str() {
                continue;
            }
            let id = old.id().to_owned();
            let mut list = json::Owned::empty_array();
            if let Some(copy) = wanted.view().duplicate() {
                list.edit().append_owned(copy);
            }
            settle_items(&mut list.edit(), &self.facts.level, &self.facts.layers);
            let mut edit = list.edit();
            let mut next = edit.at(0);
            if same_item(next.view(), old) {
                continue;
            }
            let title = clean_line(next.view().text(c"title"), 60);
            let size = v(next.view().num(c"w"), next.view().num(c"h"));
            let place = caption(box_at(next.view().xy(), size), next.view());
            let before = boxes.iter().find(|b| b.0 == id).map_or(place, |b| b.1);
            let blocked = boxes
                .iter()
                .any(|b| b.0 != id && overlap(place, b.1) && !overlap(before, b.1));
            if blocked {
                row.review.push(format!(
                    "{title} changed, but an update would cover your work."
                ));
                continue;
            }
            notes.push(change_text(old, next.view(), &title));
            next.set_text(c"id", &id);
            mark_item(&mut next, &role);
            let index = row
                .sheet
                .view()
                .field(c"items")
                .children()
                .position(|item| item.id() == id.as_c_str());
            if let (Some(index), Some(next)) = (index, edit.take_slot(0)) {
                row.sheet
                    .edit()
                    .field(c"items")
                    .exchange(index as i32, next);
            }
            for b in &mut boxes {
                if b.0 == id {
                    b.1 = place;
                }
            }
        }
        if !notes.is_empty() {
            row.changed = true;
            (row.contents, row.scale) = describe(row.sheet.view());
            row.detail = vec!["You changed this page. Your changes stay.".to_owned()];
            row.detail.append(&mut notes);
        }
    }
}

fn lower_list(contents: &str) -> &str {
    if contents.is_empty() {
        "no drawings"
    } else {
        contents
    }
}

fn change_text(old: PlanRef<'_>, new: PlanRef<'_>, title: &str) -> String {
    let scaled =
        |item: PlanRef<'_>| matches!(item.text(c"kind").to_bytes(), b"plan" | b"elevation");
    if scaled(old) && old.text(c"scale") != new.text(c"scale") {
        format!(
            "Update {title}: scale {} to {}.",
            printed_scale(old).to_string_lossy(),
            printed_scale(new).to_string_lossy()
        )
    } else {
        format!("Update {title}.")
    }
}

/// What an update of an unchanged page would do, in words.
fn differences(old: PlanRef<'_>, new: PlanRef<'_>) -> Vec<String> {
    let mut out = Vec::new();
    if page_print(old) != page_print(new) {
        let same = [c"paper", c"orientation"]
            .iter()
            .all(|k| old.text(k) == new.text(k));
        out.push(
            if same {
                "Change the title block."
            } else {
                "Change the paper."
            }
            .to_owned(),
        );
    }
    let name = |item: PlanRef<'_>| {
        let title = clean_line(item.text(c"title"), 60);
        if !title.is_empty() {
            return title;
        }
        match item.text(c"kind").to_bytes() {
            b"table" if item.is(c"table", c"revisions") => "Revisions".to_owned(),
            b"table" => "Sheet index".to_owned(),
            _ => "text".to_owned(),
        }
    };
    for item in new.field(c"items").children() {
        match item_with_role(old, item.field(MARK).text(c"role")) {
            None => out.push(format!("Add {}.", name(item))),
            Some(before) if !same_item(before, item) => {
                out.push(change_text(before, item, &name(item)));
            }
            _ => {}
        }
    }
    for item in old.field(c"items").children() {
        if item_with_role(new, item.field(MARK).text(c"role")).is_none() {
            out.push(format!("Remove {} from this page.", name(item)));
        }
    }
    out
}

/// Add new pages beside the generated pages that are already there.
fn arrange(existing: Vec<Row>, new: Vec<Row>, recipe: &Recipe, wanted: &[String]) -> Vec<Row> {
    let mut rows = existing;
    let rank = |row: &Row| row.kind.map(|k| recipe.rank(k));
    for row in new {
        let mine = rank(&row);
        let before = rows.iter().position(|r| r.kind.is_some() && rank(r) > mine);
        let after = rows
            .iter()
            .rposition(|r| r.kind.is_some() && rank(r) <= mine);
        let at = match (after, before) {
            (Some(i), _) => i + 1,
            (None, Some(i)) => i,
            _ => rows.len(),
        };
        rows.insert(at, row);
    }
    if wanted.is_empty() {
        return rows;
    }
    // A page that was not there when the user set the order follows the
    // page it would normally follow.
    let mut places = Vec::with_capacity(rows.len());
    let mut last = (0, 0);
    for row in &rows {
        last = match wanted.iter().position(|key| *key == row.key) {
            Some(i) => (i + 1, 0),
            None => (last.0, last.1 + 1),
        };
        places.push(last);
    }
    let mut order: Vec<usize> = (0..rows.len()).collect();
    order.sort_by_key(|&i| places[i]);
    let mut slots: Vec<Option<Row>> = rows.into_iter().map(Some).collect();
    order.into_iter().filter_map(|i| slots[i].take()).collect()
}

/// Decide what each row does, then give every page its number.
fn settle(rows: &mut [Row], recipe: &Recipe, tweaks: &Tweaks) {
    // An existing page that the user left out keeps its title and number.
    let left_alone = |row: &Row| {
        row.index.is_some()
            && (row.action == Action::Remove || tweaks.checked.get(&row.key) == Some(&false))
    };
    for row in rows.iter_mut() {
        let typed = tweaks.names.get(&row.key);
        let name = match typed {
            Some(name) => Some(name.clone()),
            None if row.own_name || row.auto_name.is_empty() => None,
            None => Some(row.auto_name.clone()),
        };
        if let Some(name) = name.filter(|name| *name != row.name) {
            if row.index.is_some() {
                row.detail.push(format!("Rename to \"{name}\"."));
            }
            row.changed = true;
            if !left_alone(row) {
                row.name = name;
            }
        }
        row.typed = tweaks.numbers.contains_key(&row.key);
        let wants = tweaks.checked.get(&row.key).copied();
        match row.action {
            Action::Add => {
                // A page is left out when nothing fits on this paper.
                let empty =
                    row.sheet.view().field(c"items").count() == 0 && row.kind != Some(Kind::Cover);
                row.on = !empty && wants.unwrap_or(row.on);
            }
            Action::Remove => row.on = wants.unwrap_or(false),
            _ if row.changed => {
                row.action = Action::Update;
                row.on = wants.unwrap_or(true);
            }
            _ => {}
        }
    }
    // Pages without a number of their own follow their position.
    let positional = |row: &Row| row.index.is_some() && !row.sheet.view().flag(c"customNumber");
    // Numbers that must stay are taken before any new one is chosen.
    let mut used: HashSet<String> = HashSet::new();
    for row in rows.iter().filter(|r| r.present()) {
        if row.typed && !left_alone(row) {
            used.insert(tweaks.numbers[&row.key].to_uppercase());
        } else if (row.own_number && !positional(row)) || left_alone(row) {
            used.insert(row.number.to_uppercase());
        }
    }
    let total = rows.len();
    let mut position = 0;
    let mut counters: HashMap<(&str, u32), u32> = HashMap::new();
    for row in rows.iter_mut() {
        if !row.present() {
            if row.action == Action::Add {
                row.number.clear();
            }
            continue;
        }
        position += 1;
        let before = row.number.clone();
        let alone = left_alone(row);
        let number = if row.typed {
            tweaks.numbers[&row.key].clone()
        } else if row.own_number || alone {
            if !positional(row) {
                continue;
            }
            let letters: String = before
                .chars()
                .take_while(char::is_ascii_alphabetic)
                .collect();
            let letters = if letters.is_empty() {
                "A".to_owned()
            } else {
                letters
            };
            // The layout numbers this page itself, whatever is chosen here.
            row.number = format!("{letters}-{position}");
            continue;
        } else {
            row.auto_number.clear();
            let next = automatic_number(recipe, row.kind, position, total, &used, &mut counters);
            if next != format!("A-{position}") || recipe.numbering != 0 {
                row.auto_number.clone_from(&next);
            }
            used.insert(next.to_uppercase());
            next
        };
        if row.index.is_some() && number != before {
            let text = format!("Page number {before} becomes {number}.");
            row.detail.push(text);
            // Numbers that follow the position are not a change to the page.
            if row.typed || !row.auto_number.is_empty() || !positional(row) {
                row.changed = true;
                row.action = Action::Update;
                row.on = !alone;
            }
        }
        if !alone {
            row.number = number;
        }
    }
}

fn automatic_number(
    recipe: &Recipe,
    kind: Option<Kind>,
    position: usize,
    total: usize,
    used: &HashSet<String>,
    counters: &mut HashMap<(&'static str, u32), u32>,
) -> String {
    match recipe.numbering {
        0 => std::iter::once(position)
            .chain(total + 1..)
            .map(|n| format!("A-{n}"))
            .find(|n| !used.contains(n)),
        1 => (position..)
            .map(|n| format!("A{n}"))
            .find(|n| !used.contains(n)),
        _ => {
            let series = kind.unwrap_or(Kind::Cover).info().series;
            let count = counters.entry(series).or_default();
            (*count + 1..)
                .map(|n| (n, format!("{}-{}{n:02}", series.0, series.1)))
                .find(|(_, number)| !used.contains(number))
                .map(|(n, number)| {
                    *count = n;
                    number
                })
        }
    }
    .unwrap_or_default()
}

/// Work out the whole set. The layout itself is not changed.
pub(super) fn compose(facts: &mut Facts, recipe: &Recipe, tweaks: &Tweaks) -> Set {
    let page = recipe.page();
    let frame = frame_of(facts.layout.view(), page.view());
    let area = area_of(facts.layout.view(), page.view());
    let (area, template_clear) = if recipe.template {
        clear_area(area, &facts.template)
    } else {
        (area, true)
    };
    let stock = Paper {
        area,
        font: table_font(frame),
        metric: facts.metric,
    };
    let known = scan(facts.layout.view());
    let mut seen = read_seen(facts.layout.view().field(RECORD));
    let mut groups: Vec<String> = Vec::new();
    for source in &facts.sources {
        let wanted = recipe.on(source.kind)
            && (source.kind != Kind::Schedule
                || recipe.wants_schedule(source.item.view().text(c"scheduleId")));
        if wanted && !groups.contains(&source.group()) {
            groups.push(source.group());
        }
    }
    // Pages of a group whose last drawing is gone are still looked at.
    for page in &known {
        let kind = Kind::of_role(&page.role).unwrap_or(Kind::Cover);
        let group = page.role.split('#').next().unwrap_or(&page.role).to_owned();
        if kind != Kind::Cover && recipe.on(kind) && !groups.contains(&group) {
            groups.push(group);
        }
    }
    // Schedules that are switched off wait outside the set. One that is on
    // a page already stays there.
    let (mine, waiting): (Vec<Source>, Vec<Source>) = std::mem::take(&mut facts.sources)
        .into_iter()
        .partition(|s| {
            s.kind != Kind::Schedule
                || recipe.wants_schedule(s.item.view().text(c"scheduleId"))
                || known
                    .iter()
                    .any(|k| in_group(&k.role, "schedule") && k.sources.contains(&s.id))
        });
    facts.sources = mine;
    let offered: Vec<String> = facts
        .sources
        .iter()
        .filter(|s| recipe.on(s.kind))
        .map(Source::known_as)
        .collect();

    let mut rows = Vec::new();
    let mut builder = Builder {
        facts,
        recipe,
        known,
        seen: seen.clone(),
        stock,
        template_clear,
    };
    for group in &groups {
        builder.group(group, &mut rows);
    }
    let has_drawings = !builder.facts.sources.is_empty();
    let cover_known = builder.known.iter().position(|k| k.role == "cover");
    let cover_free = cover_known.is_none_or(|i| !builder.known[i].edited);
    let cover_gone = cover_known.is_none() && builder.seen.iter().any(|s| s == "cover:index");
    let with_cover = recipe.on(Kind::Cover) && cover_free && has_drawings;
    if with_cover {
        // Its contents wait until the other pages have their numbers.
        let name = recipe.title(Kind::Cover).to_owned();
        rows.push(match cover_known.map(|i| &builder.known[i]) {
            Some(known) => Row {
                auto_name: name,
                ..existing_row(builder.facts.layout.view(), known.index, Some(known))
            },
            None => builder.row(Page::default(), "cover".to_owned(), name, None, !cover_gone),
        });
    }
    // Every other page of the layout stays.
    let layout_pages = builder.facts.layout.view().field(c"sheets").count();
    for index in 0..layout_pages {
        if !rows.iter().any(|r| r.index == Some(index)) {
            let known = builder.known.iter().find(|k| k.index == index);
            rows.push(existing_row(builder.facts.layout.view(), index, known));
        }
    }
    let (mut old, mut new): (Vec<Row>, Vec<Row>) =
        rows.into_iter().partition(|r| r.index.is_some());
    old.sort_by_key(|r| r.index);
    new.sort_by_key(|r| r.kind.map(|k| recipe.rank(k)));
    let mut rows = arrange(old, new, recipe, &tweaks.order);
    settle(&mut rows, recipe, tweaks);
    if with_cover {
        if let Some(at) = rows.iter().position(|r| r.key == "cover") {
            let pages = index_of(&rows, builder.facts.layout.view());
            let cover = Cover {
                heading: builder.facts.heading.as_deref(),
                address: !builder
                    .facts
                    .layout
                    .view()
                    .field(c"titleBlock")
                    .text(c"address")
                    .is_empty(),
                picture: builder.facts.picture.as_ref(),
                revisions: recipe.revisions,
            };
            let page = cover_page(&cover, pages.view(), &builder.stock);
            let made = builder.row(
                page,
                "cover".to_owned(),
                recipe.title(Kind::Cover).to_owned(),
                cover_known.map(|i| builder.known[i].index),
                true,
            );
            let row = &mut rows[at];
            row.review.extend(made.review);
            if cover_gone {
                row.review
                    .push("You removed this or left it out before. Check it to add it.".to_owned());
            }
            row.contents = made.contents;
            row.scale = made.scale;
            if row.index.is_none() {
                row.detail = made.detail;
                row.sheet = made.sheet;
            } else if made.changed {
                let mut detail = made.detail;
                detail.extend(row.detail.iter().skip(1).cloned());
                row.detail = detail;
                row.sheet = made.sheet;
                row.action = Action::Update;
                row.changed = true;
                row.on = tweaks.checked.get("cover") != Some(&false);
            }
        }
    }
    // Remember everything that was offered, so a page removed later does not
    // come back by itself.
    let mut remember = offered;
    if with_cover {
        remember.push("cover:index".to_owned());
    }
    for source in remember {
        if !seen.contains(&source) {
            seen.push(source);
        }
    }
    let excess = seen.len().saturating_sub(SEEN_LIMIT);
    seen.drain(..excess);
    builder.facts.sources.extend(waiting);
    sort_sources(&mut builder.facts.sources);
    let positions: Vec<i32> = rows
        .iter()
        .filter(|r| r.present())
        .filter_map(|r| r.index)
        .collect();
    Set {
        moved: !positions.is_sorted(),
        rows,
        seen,
    }
}

/// Packing takes the groups apart. Put them back in the order of the plan.
fn sort_sources(sources: &mut [Source]) {
    sources.sort_by_key(|s| s.order);
}

/// A layout with only the titles and numbers of the finished set.
fn index_of(rows: &[Row], layout: PlanRef<'_>) -> json::Owned {
    let mut out = json::Owned::empty_object();
    for key in [c"titleBlock", c"revisions"] {
        if let Some(value) = layout.field(key).duplicate() {
            out.edit().replace(key, value);
        }
    }
    let mut root = out.edit();
    let mut sheets = root.ensure_array(c"sheets");
    for row in rows.iter().filter(|r| r.present()) {
        let mut sheet = sheets.append_object();
        sheet.set_text(c"number", &native(&row.number));
        sheet.set_text(c"name", &native(&row.name));
        sheet.set_text(c"description", row.sheet.view().text(c"description"));
        if row.sheet.view().has(c"inTable") {
            sheet.set_flag(c"inTable", row.sheet.view().flag(c"inTable"));
        }
    }
    out
}

/// The finished layout, ready to install. Pages that are kept are copied
/// whole. The caller has checked the number of pages. Also returns the ID of
/// the first page that changed.
pub(super) fn finished(
    facts: &Facts,
    set: &Set,
    recipe: &Recipe,
) -> Option<(json::Owned, Option<CString>)> {
    let mut first = None;
    let mut layout = facts.layout.view().duplicate()?;
    let mut sheets = json::Owned::empty_array();
    let mut next = next_detail_number(facts.layout.view())
        .to_str()
        .ok()
        .and_then(|n| n.parse::<u32>().ok())
        .unwrap_or(1);
    for row in set.rows.iter().filter(|r| r.present()) {
        let original = row
            .index
            .map(|i| facts.layout.view().field(c"sheets").at(i));
        let source = match original {
            Some(old) if !row.on || row.action == Action::Remove => old,
            _ => row.sheet.view(),
        };
        let mut sheet = source.duplicate()?;
        if row.on && row.action != Action::Remove {
            finish_sheet(&mut sheet.edit(), row, &mut next);
            first.get_or_insert_with(|| sheet.view().id().to_owned());
        }
        sheets.edit().append_owned(sheet);
    }
    layout.edit().replace(c"sheets", sheets);
    layout
        .edit()
        .replace(RECORD, record_of(recipe.write(), &set.seen));
    Some((layout, first))
}

fn finish_sheet(sheet: &mut PlanEdit<'_>, row: &Row, next: &mut u32) {
    if sheet.view().id().is_empty() {
        sheet.set_text(c"id", &entity_name(b's'));
    }
    sheet.set_text(c"name", &native(&row.name));
    let generated = sheet.view().has(MARK);
    let number = native(&row.number);
    if row.typed || (!row.own_number && !row.auto_number.is_empty()) {
        sheet.set_text(c"number", &number);
        sheet.set_flag(c"customNumber", true);
    } else if !row.own_number {
        sheet.set_text(c"number", &number);
        sheet.unset(c"customNumber");
    }
    if !generated {
        return;
    }
    let mut mark = sheet.field(MARK);
    mark.set_text(c"name", &native(&row.auto_name));
    if row.auto_number.is_empty() {
        mark.unset(c"number");
    } else {
        mark.set_text(c"number", &native(&row.auto_number));
    }
    if row.edited {
        return;
    }
    let mut items = sheet.field(c"items");
    for i in 0..items.view().count() {
        let item = items.view().at(i);
        if is_detail(item) && item.text(c"detailNumber").is_empty() {
            let role = item.field(MARK).text(c"role").to_owned();
            let mut item = items.at(i);
            item.set_text(c"detailNumber", &native(&next.to_string()));
            mark_item(&mut item, &role);
            *next += 1;
        }
    }
}
