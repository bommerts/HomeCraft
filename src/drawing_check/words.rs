//! Text on plans, details, sections and sheets: macros that did not
//! resolve, empty title block fields, and typed sheet references.
use super::engine::*;
use crate::*;
use std::{
    collections::{HashMap, HashSet},
    ffi::{CStr, CString},
};

/// Longer notes are left out. Sheets themselves print at most 4 KB.
const TEXT_LIMIT: usize = 16 * 1024;

#[derive(Clone, Copy)]
pub(super) enum Home<'a> {
    Plan,
    Detail(PlanRef<'a>),
    Section(PlanRef<'a>),
    Sheet(PlanRef<'a>),
    /// An item repeated on every sheet, read as it prints on this one.
    Master(PlanRef<'a>),
}

/// One piece of text and the row that holds it.
#[derive(Clone, Copy)]
pub(super) struct Words<'a> {
    pub(super) home: Home<'a>,
    pub(super) row: PlanRef<'a>,
    pub(super) text: &'a CStr,
}

impl<'a> Words<'a> {
    pub(super) fn place(&self, check: &Check<'_>) -> String {
        match self.home {
            Home::Plan => {
                let floor = check.floor(self.row.text(c"levelId"));
                if floor.is_empty() {
                    "Plan note".into()
                } else {
                    format!("{floor}, note")
                }
            }
            Home::Detail(def) => format!("CAD detail {}", string(def.text(c"name"))),
            Home::Section(camera) => format!("{}, section note", string(camera.text(c"name"))),
            Home::Sheet(sheet) => check.sheet_item(sheet, self.row),
            Home::Master(_) => format!("Master sheet, {}", string(sheet_item_label(self.row))),
        }
    }

    pub(super) fn target(&self) -> Target {
        match self.home {
            Home::Plan => object(c"annotations", self.row),
            Home::Detail(def) => Target::Detail(def.id().to_owned()),
            Home::Section(camera) => Target::Section(camera.id().to_owned()),
            Home::Sheet(sheet) => sheet_target(sheet, self.row),
            // The sheet editor opens the master sheet under an empty name.
            Home::Master(_) => Target::Sheet(c"".to_owned(), self.row.id().to_owned()),
        }
    }

    /// IDs that name this text for good.
    pub(super) fn ids(&self) -> [&'a CStr; 2] {
        let home = match self.home {
            Home::Plan => c"",
            Home::Master(_) => MASTER_SHEET,
            Home::Detail(row) | Home::Section(row) | Home::Sheet(row) => row.id(),
        };
        [home, self.row.id()]
    }
}

/// Every piece of text that can print. Details nobody placed are left out.
pub(super) fn collect<'a>(check: &mut Check<'a>) -> Vec<Words<'a>> {
    let mut out = vec![];
    let mut cut = false;
    let mut add = |home, row: PlanRef<'a>, text: &'a CStr| {
        if text.is_empty() {
            return;
        }
        if text.count_bytes() > TEXT_LIMIT || out.len() >= ROW_LIMIT {
            cut = true;
            return;
        }
        out.push(Words { home, row, text });
    };
    for note in check.rows(c"annotations") {
        add(Home::Plan, note, note.text(c"text"));
    }
    let mut pages = check.sheets();
    let layout = check.layout;
    let mut used: HashSet<&CStr> = check.rows(c"cadBlocks").map(|b| b.text(c"def")).collect();
    let master = layout.field(c"master").children().take(ROW_LIMIT);
    let repeated = pages.iter().copied().find(|p| !p.flag(c"noMaster"));
    if let Some(page) = repeated {
        for item in master.filter(|i| !is_hidden(layout, *i)) {
            used.insert(item.text(c"detailId"));
            for key in [c"text", c"sub"] {
                add(Home::Master(page), item, item.text(key));
            }
        }
    }
    for page in pages.drain(..) {
        for item in page.field(c"items").children().take(ROW_LIMIT) {
            if is_hidden(layout, item) {
                continue;
            }
            used.insert(item.text(c"detailId"));
            for key in [c"text", c"sub"] {
                add(Home::Sheet(page), item, item.text(key));
            }
        }
    }
    for def in check
        .rows(c"cadBlockDefs")
        .filter(|d| used.contains(d.id()))
    {
        for row in def.field(c"texts").children().take(ROW_LIMIT) {
            add(Home::Detail(def), row, row.text(c"text"));
        }
    }
    for camera in check.rows(c"cameras") {
        for row in camera.field(c"notes").children().take(ROW_LIMIT) {
            add(Home::Section(camera), row, row.text(c"text"));
        }
    }
    if cut {
        check.cut_short();
    }
    out
}

/// Names between percent signs. "5%to10%" is a pair of percentages.
pub(super) fn tokens(text: &[u8]) -> Vec<&[u8]> {
    let mut found = vec![];
    let mut i = 0;
    while i < text.len() {
        if text[i] == b'%' && (i == 0 || !text[i - 1].is_ascii_digit()) {
            if let Some(n) = notes::macro_token(&text[i..]) {
                found.push(&text[i + 1..=i + n]);
                i += n + 2;
                continue;
            }
        }
        i += 1;
    }
    found
}

/// A message that a live macro shows in place of its value.
pub(super) fn error_text(shown: &str, source: &str) -> Option<String> {
    let mut rest = shown;
    while let Some(at) = rest.find('[') {
        rest = &rest[at..];
        let Some(end) = rest.find(']') else {
            return None;
        };
        let mark = &rest[..=end];
        let inner = &mark[1..end];
        let known = matches!(
            inner,
            "no object" | "circular macro" | "macro too complex" | "macro error"
        ) || inner.starts_with("missing ")
            || inner.ends_with(" not available");
        if known && mark.len() <= 200 && !source.contains(mark) {
            return Some(inner.to_owned());
        }
        rest = &rest[1..];
    }
    None
}

fn shown_on_sheet(check: &Check<'_>, page: PlanRef<'_>, text: &CStr) -> CString {
    let plan = check.plan;
    let out = expand_sheet_text(
        text.to_bytes(),
        check.layout,
        page,
        check.facts.today.as_bytes(),
        &|name| smart_macros::sheet_value(plan, name),
    );
    fixed_cstr(&out).to_owned()
}

fn macros(check: &mut Check<'_>, texts: &[Words<'_>]) {
    const BAD: (Severity, Category) = (Severity::Problem, Category::Macros);
    let plan = check.plan;
    let custom: HashSet<&[u8]> = plan
        .settings()
        .field(c"textMacros")
        .children()
        .map(|m| m.text(c"name").to_bytes())
        .collect();
    for words in texts {
        if !notes::has_macro_token(words.text.to_bytes()) {
            continue;
        }
        if check.late() {
            return;
        }
        let shown = match words.home {
            Home::Sheet(page) | Home::Master(page) => shown_on_sheet(check, page, words.text),
            Home::Section(camera) => note_shown(plan, camera, words.row),
            Home::Plan | Home::Detail(_) => {
                notes::note_content(check.facts.library, plan, words.row)
            }
        };
        let [home, id] = words.ids();
        for name in tokens(shown.to_bytes()).into_iter().take(8) {
            let label = String::from_utf8_lossy(name).into_owned();
            let detail = match words.home {
                Home::Sheet(_) | Home::Master(_) if custom.contains(name) => {
                    "This text macro only works on plans, so the name itself prints. Type the text, or make it a live macro."
                }
                _ if name.starts_with(b"assembly.") => {
                    "There is no construction assembly field with this name, so the name itself prints. Copy the field again from Construction Assemblies."
                }
                _ => "There is no macro with this name, so the name itself prints.",
            };
            check.add(
                ("macro", &[home, id, &cstring(&label)]),
                BAD,
                format!("Macro %{label}% was not filled in"),
                words.place(check),
                detail.into(),
                words.target(),
            );
        }
        if let Some(message) = error_text(&string(&shown), &string(words.text)) {
            check.add(
                ("macro-error", &[home, id]),
                BAD,
                format!("Macro prints \"{}\"", short(&message, 60)),
                words.place(check),
                format!("Text: {}", short(&string(words.text), 160)),
                words.target(),
            );
        }
    }
}

/// Title block fields in the order they are filled in.
const FIELDS: [(&CStr, &str); 8] = [
    (c"project", "project name"),
    (c"company", "company name"),
    (c"designer", "designer"),
    (c"client", "client name"),
    (c"address", "project address"),
    (c"phone", "phone number"),
    (c"revision", "revision"),
    (c"notes", "notes"),
];

fn title_block(check: &mut Check<'_>, texts: &[Words<'_>]) {
    const PROBLEM: (Severity, Category) = (Severity::Problem, Category::TitleBlock);
    const REVIEW: (Severity, Category) = (Severity::Review, Category::TitleBlock);
    let layout = check.layout;
    let title = layout.field(c"titleBlock");
    let blank = |key: &CStr| string(title.text(key)).trim().is_empty();
    let sheets = check.sheets();
    // Where each empty field was first seen in use.
    let mut empty: HashMap<&CStr, ((Severity, Category), Target, String)> = HashMap::new();
    for &sheet in &sheets {
        let frame = frame_of(layout, sheet);
        let grid = frame.right > 0. || frame.bottom > 0.;
        if !grid {
            continue;
        }
        let place = check.sheet(sheet);
        let mut need = |key, kind| {
            if blank(key) {
                let target = sheet_target(sheet, PlanRef::empty());
                empty.entry(key).or_insert((kind, target, place.clone()));
            }
        };
        need(c"project", PROBLEM);
        need(c"address", REVIEW);
        need(c"revision", REVIEW);
        if blank(c"company") {
            need(c"designer", PROBLEM);
        }
        for (key, what) in [(c"number", "number"), (c"name", "title")] {
            if string(sheet.text(key)).trim().is_empty() {
                check.add(
                    ("sheet-title", &[sheet.id(), key]),
                    PROBLEM,
                    format!("Sheet has no {what}"),
                    place.clone(),
                    format!("The title block prints an empty sheet {what}."),
                    sheet_target(sheet, PlanRef::empty()),
                );
            }
        }
    }
    for words in texts {
        if !matches!(words.home, Home::Sheet(_) | Home::Master(_)) {
            continue;
        }
        for name in tokens(words.text.to_bytes()) {
            let field = FIELDS
                .iter()
                .find(|f| name.eq_ignore_ascii_case(f.0.to_bytes()));
            let Some(&(key, _)) = field.filter(|f| blank(f.0)) else {
                continue;
            };
            let kind = if matches!(key.to_bytes(), b"phone" | b"revision" | b"notes") {
                REVIEW
            } else {
                PROBLEM
            };
            let place = words.place(check);
            empty.entry(key).or_insert((kind, words.target(), place));
        }
    }
    for (key, what) in FIELDS {
        if let Some((kind, target, place)) = empty.remove(key) {
            check.add(
                ("title-block", &[key]),
                kind,
                format!("Title block has no {what}"),
                place,
                "The sheets use this field, but it is empty. Fill it in under Title Block.".into(),
                target,
            );
        }
        // The title block prints its own fields without reading macros.
        for name in tokens(title.text(key).to_bytes()).into_iter().take(4) {
            let label = String::from_utf8_lossy(name).into_owned();
            if let Some(&sheet) = sheets.first() {
                check.add(
                    ("title-macro", &[key, &cstring(&label)]),
                    (Severity::Problem, Category::Macros),
                    format!("Macro %{label}% was not filled in"),
                    format!("Title block, {what}"),
                    "Title block fields do not use macros, so the name itself prints.".into(),
                    sheet_target(sheet, PlanRef::empty()),
                );
            }
        }
    }
}

/// A sheet number such as A1, A-101 or S5.02, without the hyphens.
pub(super) fn sheet_number(word: &str) -> Option<String> {
    let word = word.trim().to_ascii_uppercase();
    let letters = word.bytes().take_while(u8::is_ascii_uppercase).count();
    if !(1..=2).contains(&letters) || word.len() > 10 {
        return None;
    }
    let rest = word[letters..].trim_start_matches('-');
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    let after = &rest[digits..];
    let tail = after.strip_prefix(['.', '-']).unwrap_or(after);
    let good = (1..=3).contains(&digits)
        && (after.is_empty()
            || (tail.len() < after.len()
                && (1..=2).contains(&tail.len())
                && tail.bytes().all(|b| b.is_ascii_digit())));
    good.then(|| word.replace('-', ""))
}

/// Sheets named in text, as in "3/A5" or "see sheet A5".
pub(super) fn named_sheets(text: &str) -> Vec<(String, String)> {
    let mut found = vec![];
    let mut previous = "";
    for word in text.split(|c: char| c.is_whitespace() || "(),;:\"".contains(c)) {
        let word = word.trim_end_matches(['.', '-']);
        if word.is_empty() {
            continue;
        }
        let sheet = match word.split_once('/') {
            Some((number, sheet))
                if (1..=2).contains(&number.len())
                    && number.bytes().all(|b| b.is_ascii_digit()) =>
            {
                sheet_number(sheet)
            }
            Some(_) => None,
            None if ["sheet", "sht", "sht."]
                .iter()
                .any(|s| previous.eq_ignore_ascii_case(s)) =>
            {
                sheet_number(word)
            }
            None => None,
        };
        if let Some(sheet) = sheet {
            found.push((sheet, word.to_owned()));
        }
        previous = word;
    }
    found
}

fn typed_references(check: &mut Check<'_>, texts: &[Words<'_>]) {
    let known: HashSet<String> = check
        .layout
        .field(c"sheets")
        .children()
        .filter_map(|s| sheet_number(&string(s.text(c"number"))))
        .collect();
    // One numbered sheet says little about how the set is numbered.
    if known.len() < 2 {
        return;
    }
    for words in texts {
        for (sheet, typed) in named_sheets(&string(words.text)).into_iter().take(16) {
            if known.contains(&sheet) {
                continue;
            }
            let [home, id] = words.ids();
            check.add(
                ("typed-sheet", &[home, id, &cstring(&sheet)]),
                (Severity::Review, Category::References),
                format!("Text refers to {typed}, but there is no such sheet"),
                words.place(check),
                format!("Text: {}", short(&string(words.text), 160)),
                words.target(),
            );
        }
    }
}

pub(super) fn run(check: &mut Check<'_>, texts: &[Words<'_>]) {
    title_block(check, texts);
    typed_references(check, texts);
    macros(check, texts);
}
