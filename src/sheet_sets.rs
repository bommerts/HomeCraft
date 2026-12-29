//! Generate Sheet Set: a complete set of pages from a project template.
//!
//! `sources` reads and measures the plan once. `compose` decides which pages
//! are added, updated and kept, using `pack` to place the drawings. The
//! dialog only changes the recipe and the list, and works on a copy. The
//! plan is changed once, when the user applies the finished list.
#![warn(unused)]
mod compose;
mod pack;
mod recipe;
mod sources;
#[cfg(test)]
mod tests;

use crate::*;
use compose::*;
use recipe::*;
// These names also exist in the crate.
use recipe::{Kind, KINDS, NUMBERING, SCHEDULES};
use std::collections::{HashMap, HashSet, VecDeque};
use std::ffi::{CStr, CString};

/// Width of a paragraph of general notes, in inches.
const NOTE_WIDTH: f64 = 6.5;
const TITLE: &[u16] = wide_str!("Generate Sheet Set");

fn native(text: &str) -> CString {
    CString::new(text.replace('\0', "")).unwrap_or_default()
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// Check the marks on a page read from a file.
pub(crate) fn clean_marks(sheet: &mut PlanEdit<'_>) {
    compose::clean_marks(sheet);
}

/// Check the recipe that a layout was made with.
pub(crate) fn clean_record(layout: &mut PlanEdit<'_>) {
    compose::clean_record(layout);
}

/// # Safety
/// Run on the editor thread with no borrow of the drawing.
unsafe fn tell(text: &str) {
    let mut text = wide(text);
    // SAFETY: the text is terminated and outlives the message.
    unsafe { notice(text.as_mut_ptr()) };
}

/// In the order of the shared list of sizes.
const PAPER_NAMES: [&str; 10] = [
    "Letter (8.5 x 11)",
    "Legal (8.5 x 14)",
    "Tabloid (11 x 17)",
    "ARCH C (18 x 24)",
    "ARCH D (24 x 36)",
    "ARCH E (36 x 48)",
    "A4",
    "A3",
    "A2",
    "A1",
];

const PICK: i32 = 10;
const SAVE: i32 = 11;
const DELETE: i32 = 12;
const PAPER: i32 = 13;
const ORIENTATION: i32 = 14;
const NUMBERS: i32 = 15;
const STRIP: i32 = 16;
const PAGE_TEMPLATE: i32 = 17;
const INCLUDE: i32 = 18;
const LIST: i32 = 19;
const UP: i32 = 20;
const DOWN: i32 = 21;
const RENAME: i32 = 22;
const DETAIL: i32 = 23;
const SUMMARY: i32 = 24;

struct Planner {
    facts: Facts,
    recipe: Recipe,
    tweaks: Tweaks,
    set: Set,
    templates: Templates,
    /// Recipes in the list before the saved ones.
    built_in: Vec<(&'static str, Recipe)>,
    chosen: usize,
    selected: usize,
    /// Keys of the rows in the list, to update it without moving it.
    shown: Vec<String>,
}

impl Planner {
    fn new(mut facts: Facts, templates: Templates) -> Self {
        let mut built_in = vec![("Standard set", Recipe::default())];
        if facts.metric {
            if let Some(size) = paper_position(c"a1") {
                built_in[0].1.paper = size;
            }
        }
        let record = facts.layout.view().field(RECORD);
        if record.kind() == OBJECT {
            built_in.insert(
                0,
                (
                    "Last used in this plan",
                    Recipe::read(record.field(c"recipe")),
                ),
            );
        }
        let recipe = built_in[0].1.clone();
        let tweaks = Tweaks::default();
        let set = compose(&mut facts, &recipe, &tweaks);
        Self {
            facts,
            recipe,
            tweaks,
            set,
            templates,
            built_in,
            chosen: 0,
            selected: 0,
            shown: Vec::new(),
        }
    }

    fn compose(&mut self) {
        let _cursor = WaitCursor::enter();
        self.set = compose(&mut self.facts, &self.recipe, &self.tweaks);
        self.selected = self.selected.min(self.set.rows.len().saturating_sub(1));
    }

    fn ready(&self) -> bool {
        self.set.changes() && self.set.pages() <= MAX_SHEETS as usize
    }

    fn summary(&self) -> String {
        let pages = self.set.pages();
        if self.facts.sources.is_empty() {
            return "This plan has nothing to put on pages yet. Draw walls or add CAD details first.".to_owned();
        }
        if pages > MAX_SHEETS as usize {
            return format!("This makes {pages} pages. A layout holds {MAX_SHEETS}. Uncheck some pages or use larger paper.");
        }
        let count = |act| self.set.count(act);
        let mut text = format!(
            "{} to add, {} to update, {} to keep",
            count("Add"),
            count("Update"),
            count("Keep")
        );
        if count("Remove") > 0 {
            text += &format!(", {} to remove", count("Remove"));
        }
        let review = self
            .set
            .rows
            .iter()
            .filter(|r| r.present() && !r.review.is_empty())
            .count();
        if review > 0 {
            text += &format!(". {review} to review");
        }
        text + "."
    }

    fn detail(&self) -> String {
        let Some(row) = self.set.rows.get(self.selected) else {
            return String::new();
        };
        let review = row.review.iter().map(|r| format!("Review: {r}"));
        review
            .chain(row.detail.iter().cloned())
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn cells(row: &Row) -> [Vec<u16>; 6] {
        let act = row.act();
        let act = if row.review.is_empty() {
            act.to_owned()
        } else {
            format!("{act} (review)")
        };
        [&act, &row.number, &row.name, &row.contents, &row.scale]
            .map(|s| wide(s))
            .into_iter()
            .chain([wide(
                row.review
                    .first()
                    .or(row.detail.first())
                    .map_or("", String::as_str),
            )])
            .collect::<Vec<_>>()
            .try_into()
            .unwrap_or_default()
    }

    fn fill(&mut self, w: DialogWindow<'_>, list: ReportList<'_>) {
        let keys: Vec<String> = self.set.rows.iter().map(|r| r.key.clone()).collect();
        if keys == self.shown {
            for (i, row) in self.set.rows.iter().enumerate() {
                for (column, cell) in Self::cells(row).iter().enumerate() {
                    list.set_cell(i as i32, column as i32, cell);
                }
                list.check_row(i as i32, row.on);
            }
        } else {
            let Some(redraw) = list.refill() else { return };
            for (i, row) in self.set.rows.iter().enumerate() {
                let cells = Self::cells(row);
                let at = list.insert(std::array::from_fn::<&[u16], 6, _>(|c| &cells[c]), i as i64);
                if let Some(at) = at {
                    list.check_row(at, row.on);
                }
            }
            std::mem::drop(redraw);
            self.shown = keys;
            list.select(self.selected as i32);
        }
        self.show_state(w);
    }

    fn show_state(&self, w: DialogWindow<'_>) {
        let rows = self.set.rows.len();
        w.child_text(DETAIL, &wide(&self.detail()));
        w.child_text(SUMMARY, &wide(&self.summary()));
        w.enable_child(UP, self.selected > 0 && self.selected < rows);
        w.enable_child(DOWN, self.selected + 1 < rows);
        w.enable_child(RENAME, self.selected < rows);
        w.enable_child(DELETE, self.chosen >= self.built_in.len());
        w.enable_child(1, self.ready());
    }

    fn show_templates(&self, w: DialogWindow<'_>) {
        let names: Vec<Vec<u16>> = self
            .built_in
            .iter()
            .map(|(name, _)| wide(name))
            .chain(self.templates.rows.iter().map(|(name, _)| wide(name)))
            .collect();
        w.combo(PICK, names.iter().map(Vec::as_slice), self.chosen as i32);
    }

    fn show_recipe(&self, w: DialogWindow<'_>) {
        w.select_combo(PAPER, self.recipe.paper as i32);
        w.select_combo(ORIENTATION, i32::from(self.recipe.portrait));
        w.select_combo(NUMBERS, self.recipe.numbering as i32);
        w.select_combo(STRIP, self.recipe.strip as i32);
        w.check(PAGE_TEMPLATE, self.recipe.template);
    }

    fn start(&mut self, w: DialogWindow<'_>, list: ReportList<'_>) {
        let papers = PAPER_NAMES.map(wide);
        w.combo(PAPER, papers.iter().map(Vec::as_slice), 0);
        w.combo(
            ORIENTATION,
            [wide_str!("Landscape").as_slice(), wide_str!("Portrait")],
            0,
        );
        let names = NUMBERING.map(|(_, name)| wide(name));
        w.combo(NUMBERS, names.iter().map(Vec::as_slice), 0);
        let names = STRIP_NAMES.map(|(_, name)| wide(name));
        w.combo(STRIP, names.iter().map(Vec::as_slice), 0);
        self.show_templates(w);
        self.show_recipe(w);
        list.configure();
        list.checked_columns(
            [
                wide_str!("Action"),
                wide_str!("Number"),
                wide_str!("Title"),
                wide_str!("Contents"),
                wide_str!("Scale"),
                wide_str!("Notes"),
            ],
            [76, 44, 122, 150, 66, 148],
            &[],
        );
        self.fill(w, list);
    }

    /// Read the choices above the list. True if any of them changed.
    fn read_choices(&mut self, w: DialogWindow<'_>) -> bool {
        let pick = |id, count: usize, now: usize| {
            w.combo_index(id)
                .and_then(|i| usize::try_from(i).ok())
                .filter(|&i| i < count)
                .unwrap_or(now)
        };
        let mut next = self.recipe.clone();
        next.paper = pick(PAPER, paper.len(), next.paper);
        next.portrait = pick(ORIENTATION, 2, usize::from(next.portrait)) == 1;
        next.numbering = pick(NUMBERS, NUMBERING.len(), next.numbering);
        next.strip = pick(STRIP, STRIP_NAMES.len(), next.strip);
        next.template = w.checked(PAGE_TEMPLATE);
        let changed = next != self.recipe;
        self.recipe = next;
        changed
    }

    /// The recipe with the order and titles from the list.
    fn finished_recipe(&self, titles: bool) -> Recipe {
        let mut out = self.recipe.clone();
        if !self.tweaks.order.is_empty() {
            let mut order: Vec<Kind> = Vec::new();
            for kind in self.set.rows.iter().filter_map(|r| r.kind) {
                if !order.contains(&kind) {
                    order.push(kind);
                }
            }
            // Kinds without a page stay behind the one they followed.
            for (i, &kind) in self.recipe.order.iter().enumerate() {
                if !order.contains(&kind) {
                    let before = self.recipe.order[..i].iter().rev();
                    let at = before
                        .filter_map(|k| order.iter().position(|o| o == k))
                        .next()
                        .map_or(0, |at| at + 1);
                    order.insert(at, kind);
                }
            }
            out.order = order;
        }
        if titles {
            for row in &self.set.rows {
                let Some(kind) = row
                    .kind
                    .filter(|k| native(&row.key).as_c_str() == k.info().key)
                else {
                    continue;
                };
                if let Some(name) = self.tweaks.names.get(&row.key) {
                    out.set_title(kind, name);
                }
            }
        }
        out
    }

    fn choose_template(&mut self, w: DialogWindow<'_>, list: ReportList<'_>) {
        let Some(index) = w.combo_index(PICK).and_then(|i| usize::try_from(i).ok()) else {
            return;
        };
        let saved = index.checked_sub(self.built_in.len());
        let recipe = match saved {
            None => self.built_in.get(index).map(|(_, recipe)| recipe),
            Some(i) => self.templates.rows.get(i).map(|(_, recipe)| recipe),
        };
        let Some(recipe) = recipe.cloned() else {
            return;
        };
        self.chosen = index;
        self.recipe = recipe;
        self.tweaks = Tweaks::default();
        self.show_recipe(w);
        self.compose();
        self.fill(w, list);
    }

    fn move_row(&mut self, w: DialogWindow<'_>, list: ReportList<'_>, down: bool) {
        let from = self.selected;
        let to = if down { from + 1 } else { from.wrapping_sub(1) };
        let mut order: Vec<String> = self.set.rows.iter().map(|r| r.key.clone()).collect();
        if from >= order.len() || to >= order.len() {
            return;
        }
        order.swap(from, to);
        self.tweaks.order = order;
        self.selected = to;
        self.compose();
        self.fill(w, list);
        if let Some(focus) = [if down { DOWN } else { UP }, LIST]
            .into_iter()
            .find(|&id| {
                id == LIST
                    || (if down {
                        to + 1 < self.set.rows.len()
                    } else {
                        to > 0
                    })
            })
        {
            w.focus_child(focus);
        }
    }

    /// # Safety
    /// The live dialog owns the form.
    unsafe fn rename(&mut self, w: DialogWindow<'_>, list: ReportList<'_>) {
        let Some(row) = self.set.rows.get(self.selected) else {
            return;
        };
        let key = row.key.clone();
        let (name, number) = (row.name.clone(), row.number.clone());
        let mut draft = json::Owned::empty_object();
        draft.edit().set_text(c"name", &native(&name));
        draft.edit().set_text(c"number", &native(&number));
        let mut fields = InspectorFields::default();
        let page = wide_str!("Page");
        fields.add(page, c"name", wide_str!("Title"), LABEL);
        fields.add(page, c"number", wide_str!("Number"), LABEL);
        fields
            .add(page, c"_help", wide_str!("Automatic"), READ_FIELD)
            .options(c"Clear a field to use the automatic text.");
        let options = Inspector {
            owner: w.handle,
            ..Default::default()
        };
        // SAFETY: the inspector is lent only this private draft.
        if !unsafe { fields.edit_using(wide_str!("Rename Page"), &mut draft, options) }
            || !w.is_live()
        {
            return;
        }
        let entries = [
            (&mut self.tweaks.names, c"name", name, 80),
            (&mut self.tweaks.numbers, c"number", number, 24),
        ];
        for (edits, field, before, limit) in entries {
            let text = clean_line(draft.view().text(field), limit);
            if text.is_empty() {
                edits.remove(&key);
            } else if text != before {
                edits.insert(key.clone(), text);
            }
        }
        // The page may have been left out before. A new name wants it.
        if self.tweaks.checked.get(&key) == Some(&false) {
            self.tweaks.checked.remove(&key);
        }
        self.compose();
        self.fill(w, list);
    }

    /// # Safety
    /// The live dialog owns the form.
    unsafe fn include(&mut self, w: DialogWindow<'_>, list: ReportList<'_>) {
        let mut draft = json::Owned::empty_object();
        let mut fields = InspectorFields::default();
        let page = wide_str!("Pages");
        for (entry, on) in KINDS.iter().zip(self.recipe.kinds) {
            fields.add(page, entry.key, &wide(entry.label), CHECK_BOX);
            draft.edit().set_flag(entry.key, on);
        }
        fields.add(
            page,
            c"revisions",
            wide_str!("Revision table on the cover"),
            CHECK_BOX,
        );
        draft.edit().set_flag(c"revisions", self.recipe.revisions);
        let page = wide_str!("Schedules");
        let keys = SCHEDULES.map(|(key, ..)| native(&format!("list_{}", key.to_string_lossy())));
        for ((key, entry), on) in keys.iter().zip(SCHEDULES).zip(self.recipe.schedules) {
            fields.add(page, key, &wide(entry.2), CHECK_BOX);
            draft.edit().set_flag(key, on);
        }
        fields
            .add(page, c"_help", wide_str!("Empty lists"), READ_FIELD)
            .options(c"Pages and schedules with nothing to show are left out.");
        let options = Inspector {
            owner: w.handle,
            ..Default::default()
        };
        // SAFETY: the inspector is lent only this private draft.
        if !unsafe { fields.edit_using(wide_str!("Include in Sheet Set"), &mut draft, options) }
            || !w.is_live()
        {
            return;
        }
        for (entry, on) in KINDS.iter().zip(&mut self.recipe.kinds) {
            *on = draft.view().flag(entry.key);
        }
        for (key, on) in keys.iter().zip(&mut self.recipe.schedules) {
            *on = draft.view().flag(key);
        }
        self.recipe.revisions = draft.view().flag(c"revisions");
        self.compose();
        self.fill(w, list);
    }

    /// # Safety
    /// The live dialog owns the message.
    unsafe fn say(w: DialogWindow<'_>, text: &str, flags: u32) -> i32 {
        let (mut text, mut title) = (wide(text), wide_content(TITLE).to_vec());
        title.push(0);
        // SAFETY: both texts are terminated and outlive the message.
        unsafe { native_prompt(w.handle, text.as_mut_ptr(), title.as_mut_ptr(), flags) }
    }

    /// # Safety
    /// The live dialog owns the forms and messages.
    unsafe fn save_template(&mut self, w: DialogWindow<'_>) {
        let current = self
            .chosen
            .checked_sub(self.built_in.len())
            .and_then(|i| self.templates.rows.get(i));
        let mut draft = json::Owned::empty_object();
        let name = current.map_or("", |(name, _)| name);
        draft.edit().set_text(c"name", &native(name));
        let mut fields = InspectorFields::default();
        fields.add(wide_str!("Template"), c"name", wide_str!("Name"), LABEL);
        let options = Inspector {
            owner: w.handle,
            ..Default::default()
        };
        // SAFETY: the inspector is lent only this private draft.
        if !unsafe { fields.edit_using(wide_str!("Save Sheet Set Template"), &mut draft, options) }
            || !w.is_live()
        {
            return;
        }
        let name = clean_line(draft.view().text(c"name"), NAME_LIMIT);
        let taken = self
            .built_in
            .iter()
            .any(|(b, _)| b.eq_ignore_ascii_case(&name));
        // SAFETY: the dialog is live for each message, and is checked after.
        unsafe {
            if name.is_empty() || taken {
                Self::say(w, "Type another name for the template.", 48);
                return;
            }
            if self.templates.find(&name).is_some() {
                let question = format!("Replace the template \"{name}\"?");
                if Self::say(w, &question, 4 | 32 | 256) != 6 || !w.is_live() {
                    return;
                }
            }
            let mut next = self.templates.clone();
            let saved = next
                .put(&name, self.finished_recipe(true))
                .and_then(|at| next.save().map(|()| at));
            match saved {
                Ok(at) => {
                    self.templates = next;
                    self.chosen = self.built_in.len() + at;
                    self.show_templates(w);
                    self.show_state(w);
                }
                Err(message) => {
                    Self::say(w, message, 48);
                }
            }
        }
    }

    /// # Safety
    /// The live dialog owns the messages.
    unsafe fn delete_template(&mut self, w: DialogWindow<'_>) {
        let Some(at) = self.chosen.checked_sub(self.built_in.len()) else {
            return;
        };
        let Some((name, _)) = self.templates.rows.get(at) else {
            return;
        };
        let question = format!("Delete the template \"{name}\"? Pages made with it stay.");
        // SAFETY: the dialog is live, and is checked after the message.
        unsafe {
            if Self::say(w, &question, 4 | 32 | 256) != 6 || !w.is_live() {
                return;
            }
            let mut next = self.templates.clone();
            next.rows.remove(at);
            match next.save() {
                Ok(()) => {
                    self.templates = next;
                    self.chosen = 0;
                    self.show_templates(w);
                    self.show_state(w);
                }
                Err(message) => {
                    Self::say(w, message, 48);
                }
            }
        }
    }

    /// # Safety
    /// Windows supplies the notification from the list.
    unsafe fn notified(&mut self, w: DialogWindow<'_>, list: ReportList<'_>, wp: u64, lp: i64) {
        // SAFETY: passed on from the caller.
        match unsafe { list.event(wp, lp) } {
            Some(ReportEvent::Changed) => {
                // SAFETY: the event is a state change of this list.
                let Some((row, _, checked)) = (unsafe { list.state_change(lp) }) else {
                    return;
                };
                if let (Some(on), Some(entry)) = (checked, self.set.rows.get(row as usize)) {
                    if on != entry.on {
                        if entry.action != Action::Keep {
                            self.tweaks.checked.insert(entry.key.clone(), on);
                            self.compose();
                        }
                        self.fill(w, list);
                    }
                }
                if let Some(selected) = list.selected() {
                    self.selected = selected as usize;
                    self.show_state(w);
                }
            }
            // SAFETY: the dialog is live.
            Some(ReportEvent::Click {
                column,
                twice: true,
                ..
            }) if column > 0 => unsafe { self.rename(w, list) },
            _ => {}
        }
    }

    unsafe fn dispatch(&mut self, w: DialogWindow<'_>, msg: u32, wp: u64, lp: i64) -> i64 {
        if !w.is_live() || !matches!(msg, 272 | 273 | 78) {
            return 0;
        }
        // SAFETY: resource 330 has a standard list view with this ID.
        let Some(list) = (unsafe { ReportList::attach(w, LIST) }) else {
            return 0;
        };
        if msg == 272 {
            self.start(w, list);
            return 1;
        }
        // SAFETY: the dialog is live, and Windows supplies the message.
        unsafe {
            if msg == 78 {
                self.notified(w, list, wp, lp);
                return 0;
            }
            match ((wp & 65535) as i32, wp >> 16) {
                (1, _) => {
                    if self.ready() {
                        w.end(true);
                    }
                }
                (2, _) => w.end(false),
                (PICK, 1) => self.choose_template(w, list),
                (PAPER | ORIENTATION | NUMBERS | STRIP, 1) | (PAGE_TEMPLATE, 0) => {
                    if self.read_choices(w) {
                        self.compose();
                        self.fill(w, list);
                    }
                }
                (SAVE, 0) => self.save_template(w),
                (DELETE, 0) => self.delete_template(w),
                (INCLUDE, 0) => self.include(w, list),
                (UP, 0) => self.move_row(w, list, false),
                (DOWN, 0) => self.move_row(w, list, true),
                (RENAME, 0) => self.rename(w, list),
                _ => return 0,
            }
        }
        1
    }
}

/// Preview a set of pages for this plan and add it as one step that can be
/// undone. Pages that the user made or changed are kept.
///
/// # Safety
/// Run on the editor thread with no borrow of the drawing.
pub(crate) unsafe fn show() {
    if visiting_specs() || !on_editor_thread() {
        return;
    }
    // SAFETY: the editor thread owns the live document.
    let Some(mark) = (unsafe { PropertyMark::capture() }) else {
        return;
    };
    let facts = {
        let _busy = EditorGuard::enter();
        let _cursor = WaitCursor::enter();
        // SAFETY: the plan is only read, and no dialog runs meanwhile.
        unsafe { sources::gather() }
    };
    let Some(facts) = facts else {
        // SAFETY: nothing of the drawing is borrowed.
        unsafe { tell("This project's layout data is incomplete.") };
        return;
    };
    let templates = Templates::load().unwrap_or_else(|message| {
        // SAFETY: as above.
        unsafe { tell(message) };
        Templates {
            locked: true,
            ..Templates::default()
        }
    });
    let planner = Planner::new(facts, templates);
    let (answer, planner) = {
        let _busy = EditorGuard::enter();
        // SAFETY: a live main window owns this form, which holds only copies.
        unsafe { run_form(app().main.get(), 330, planner, Planner::dispatch) }
    };
    // SAFETY: only the document that is open now is read.
    if answer != 1 || !unsafe { mark.current() } {
        return;
    }
    let recipe = planner.finished_recipe(false);
    let Some((layout, first)) = finished(&planner.facts, &planner.set, &recipe) else {
        return;
    };
    let sets: Vec<CString> = planner
        .set
        .rows
        .iter()
        .filter(|row| row.on)
        .flat_map(|row| row.sets.iter().cloned())
        .collect();
    // SAFETY: the document was checked after the dialog. Each edit ends
    // before the commit refreshes the editor.
    let committed = unsafe {
        let library = PlanRef::from_raw(scene_library().data);
        sources::add_layer_sets(&mut PlanEdit::from_raw(plan()), library, &sets);
        install_layout(PlanEdit::from_raw(plan()), library, layout)
            && commit_labeled(app().doc.as_ptr(), c"Generate Sheet Set")
    };
    if !committed {
        app().clear_selection();
        // SAFETY: nothing of the drawing is borrowed.
        unsafe {
            refresh();
            tell("The sheet set could not be added to this layout.");
        }
        return;
    }
    let saved = DrawingMark::capture();
    // SAFETY: only the owned page ID is used after the refresh.
    unsafe { refresh() };
    let Some(key) = first else { return };
    if saved.is_some_and(DrawingMark::current)
        && !unsafe { open_sheet_key(&key) }
        && saved.is_some_and(DrawingMark::current)
    {
        // SAFETY: as above.
        unsafe { tell("The sheet set was saved. Close an unused tab to open the layout.") };
    }
}
