//! The Renovation Overlay window and its material quantities. Each command
//! edits a private copy and commits it as one undo step, after checking that
//! the drawing is still the same one.
use super::classify::{classify, Choices, Drawings, Row, Side, State, GROUPS};
use super::quantities::{calculate, Quantity};
use super::store::{match_floors, pack, set_choice, View, BASE, FIELD};
use super::{compared, forget, Comparison, FOCUS};
use crate::*;
use std::{
    cell::Cell,
    ffi::{CStr, CString, OsString},
    os::windows::ffi::OsStringExt,
    path::Path,
    rc::Rc,
    time::Instant,
};

const TITLE: &str = "Renovation Overlay";
const FILTERS: [&str; 6] =
    ["All work", "Demolition", "New", "Altered", "Existing to remain", "Marked by hand"];

thread_local! {
    static FILTER: Cell<usize> = const { Cell::new(0) };
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().filter(|&c| c != 0).chain([0]).collect()
}

fn c_text(text: &str) -> CString {
    CString::new(text.replace('\0', "")).unwrap_or_default()
}

fn string(text: &CStr) -> String {
    text.to_string_lossy().into_owned()
}

fn count_text(count: usize, one: &str) -> String {
    format!("{count} {one}{}", if count == 1 { "" } else { "s" })
}

unsafe fn tell(text: &str) {
    unsafe { notice(wide(text).as_mut_ptr()) };
}

unsafe fn ask(owner: *mut c_void, text: &str, style: u32) -> bool {
    let (mut text, mut title) = (wide(text), wide(TITLE));
    matches!(
        unsafe { native_prompt(owner, text.as_mut_ptr(), title.as_mut_ptr(), style) },
        1 | 6
    )
}

/// Rows of text as a spreadsheet, or with tabs for the clipboard.
fn table(rows: &[Vec<String>], tabs: bool) -> Vec<u8> {
    let mut out = if tabs { vec![] } else { "\u{feff}".as_bytes().to_vec() };
    for row in rows {
        for (i, cell) in row.iter().enumerate() {
            if tabs {
                out.extend_from_slice(if i > 0 { b"\t" } else { b"" });
                out.extend_from_slice(cell.replace(['\t', '\r', '\n'], " ").as_bytes());
            } else {
                out.extend_from_slice(if i > 0 { b"," } else { b"" });
                // Writing to memory cannot fail.
                let _ = csv_text(&mut out, &c_text(cell));
            }
        }
        out.extend_from_slice(b"\r\n");
    }
    out
}

unsafe fn copy_table(w: DialogWindow<'_>, rows: &[Vec<String>]) -> bool {
    let text = CString::new(table(rows, true)).unwrap_or_default();
    unsafe { copy_text(w.handle, text.as_ptr().cast_mut()) }
}

/// Save a table. None if the person canceled.
unsafe fn export_table(suffix: &CStr, rows: &[Vec<String>]) -> Option<bool> {
    let extension: Vec<_> = ".csv".encode_utf16().collect();
    let current = DrawingPath::current(&app());
    let name = export_name(&current, c"", suffix, &extension).unwrap_or_default();
    let filter = "Spreadsheet (*.csv)\0*.csv\0";
    let target = unsafe { choose_file(name.units(), true, "csv", filter) }?;
    let file = StagedFile::create(&target);
    Some(file.is_some_and(|file| file.write_all(&table(rows, false))))
}

/// Copy or export a table and say how it went under the list.
unsafe fn deliver(w: DialogWindow<'_>, copy: bool, suffix: &CStr, rows: &[Vec<String>]) {
    let count = count_text(rows.len() - 1, "row");
    let done = if copy {
        Some(unsafe { copy_table(w, rows) })
    } else {
        unsafe { export_table(suffix, rows) }
    };
    match done {
        Some(true) => {
            let word = if copy { "Copied" } else { "Exported" };
            w.child_text(17, &wide(&format!("{word} {count}.")));
        }
        Some(false) if copy => unsafe { tell("Could not copy the list. Try again.") },
        Some(false) => unsafe {
            tell("Could not save the list. Check that the file is not open and the folder is writable.")
        },
        None => {}
    }
}

static ANCHORS: [DialogAnchor; 11] = {
    const fn at(id: i32, flags: i32) -> DialogAnchor {
        DialogAnchor { id, flags }
    }
    [
        at(16, GROW_X),
        at(14, GROW_X | GROW_Y),
        at(17, GROW_X | MOVE_Y),
        at(20, 0),
        at(23, MOVE_Y),
        at(24, MOVE_Y),
        at(25, MOVE_Y),
        at(26, MOVE_Y),
        at(27, 0),
        at(1, MOVE_X | MOVE_Y),
        at(2, MOVE_X | MOVE_Y),
    ]
};

struct Manager {
    mark: PropertyMark,
    overlay: json::Owned,
    work: Option<Rc<Comparison>>,
    /// Floor IDs and names, in order.
    floors: Vec<(CString, String)>,
    floor: Option<CString>,
    filter: usize,
    rows: Vec<usize>,
    selected: Option<(CString, State)>,
    layout: DialogFrame,
    go: bool,
}

impl Manager {
    fn all(&self) -> &[Row] {
        self.work.as_ref().map_or(&[], |w| &w.model.rows)
    }

    fn row(&self) -> Option<&Row> {
        let (id, state) = self.selected.as_ref()?;
        let mut rows = self.rows.iter().map(|&i| &self.all()[i]);
        rows.find(|r| r.id == *id && r.state == *state)
    }

    fn floor_name(&self, id: &CStr) -> String {
        let known = self.floors.iter().find(|(floor, _)| floor.as_c_str() == id);
        known.map_or("As-built only".into(), |(_, name)| name.clone())
    }

    /// Read the comparison again after the drawing changed.
    ///
    /// # Safety
    /// Run on the editor thread with no plan edit in progress.
    unsafe fn read(&mut self) {
        let _wait = WaitCursor::enter();
        // SAFETY: the plan is only read here, and no messages run.
        let plan = unsafe { PlanRef::from_raw(plan()) };
        self.overlay = plan.field(FIELD).duplicate().unwrap_or_else(json::Owned::empty_object);
        // SAFETY: as above.
        self.work = unsafe { compared() };
    }

    /// Replace what the plan keeps about the renovation, as one undo step.
    unsafe fn commit(
        &mut self,
        w: DialogWindow<'_>,
        name: &CStr,
        overlay: Option<json::Owned>,
        base: Option<json::Owned>,
    ) -> bool {
        // The dialog's own controls take focus, but the drawing, floor and
        // selection must be the ones it opened with.
        if !unsafe { self.mark.current() } {
            unsafe { tell("The drawing changed. Open Renovation Overlay again.") };
            w.end_with(2);
            return false;
        }
        let before = app().doc.get();
        {
            // SAFETY: the mark shows that this is the same live plan.
            let mut plan = unsafe { PlanEdit::from_raw(plan()) };
            match overlay {
                Some(overlay) => {
                    plan.replace(FIELD, overlay);
                    if let Some(base) = base {
                        plan.replace(BASE, base);
                    }
                }
                None => {
                    plan.unset(FIELD);
                    plan.unset(BASE);
                }
            }
        }
        app().action.set(fixed_text(name));
        unsafe { changed(true) };
        let after = app().doc.get();
        let saved = after.instance == before.instance
            && after.revision != before.revision
            && after.edit_error.is_null();
        let (true, Some(mark)) = (saved, unsafe { PropertyMark::capture() }) else {
            w.end_with(2);
            return false;
        };
        self.mark = mark;
        unsafe {
            self.read();
            self.refresh(w);
        }
        true
    }

    /// Change the small settings and keep the existing condition.
    unsafe fn change(
        &mut self,
        w: DialogWindow<'_>,
        name: &CStr,
        edit: impl FnOnce(&mut json::Owned) -> bool,
    ) {
        let Some(mut draft) = self.overlay.view().duplicate() else {
            return;
        };
        if edit(&mut draft) {
            unsafe { self.commit(w, name, Some(draft), None) };
        } else {
            unsafe { tell("This drawing already has the most items marked by hand.") };
        }
    }

    /// Settings for a new existing condition. Choices made by hand belong to
    /// the old one.
    fn fresh(&self, source: &str) -> Option<json::Owned> {
        let mut overlay = self.overlay.view().duplicate()?;
        let mut edit = overlay.edit();
        edit.unset(c"items");
        edit.set_text(c"date", &c_text(&local_calendar_date()));
        let source = c_text(source);
        // A text without a value cannot be saved, so leave the field out.
        if source.is_empty() {
            edit.unset(c"source");
        } else {
            edit.set_text(c"source", &source);
        }
        if View::read(edit.view()) == View::Off {
            edit.set_text(c"view", View::Combined.key());
        }
        Some(overlay)
    }

    fn has_base(&self) -> bool {
        !self.overlay.view().text(c"date").is_empty()
    }

    unsafe fn use_current(&mut self, w: DialogWindow<'_>) {
        let question = "Replace the existing condition with the drawing as it is now?\n\nItems marked by hand are cleared.";
        if self.has_base() && !unsafe { ask(w.handle, question, 36) } {
            return;
        }
        // SAFETY: the plan is only read until the copy is made.
        let base = pack(unsafe { PlanRef::from_raw(plan()) });
        let (Some(base), Some(overlay)) = (base, self.fresh("")) else {
            unsafe { tell("This drawing is too large to keep an existing condition in the same plan.") };
            return;
        };
        unsafe { self.commit(w, c"Set Existing Condition", Some(overlay), Some(base)) };
    }

    unsafe fn import(&mut self, w: DialogWindow<'_>) {
        let filter = "HomeCraft plans (*.house)\0*.house\0";
        let Some(path) = (unsafe { choose_file(&[], false, "house", filter) }) else {
            return;
        };
        let name = {
            let path = OsString::from_wide(path.units());
            Path::new(&path).file_name().unwrap_or_default().to_string_lossy().into_owned()
        };
        let read = {
            let _wait = WaitCursor::enter();
            // SAFETY: the loaded file is detached, and the catalog is live.
            read_json_file(path.units())
                .and_then(|file| unsafe { PreviewDocument::load(file) })
                .and_then(|doc| doc.drawing().duplicate())
        };
        let Some(mut existing) = read else {
            unsafe { tell("Could not read this plan. Choose a HomeCraft .house file.") };
            return;
        };
        let (base, message) = {
            let _wait = WaitCursor::enter();
            // SAFETY: the open plan is only read, with no messages.
            let (open, library) = unsafe {
                (PlanRef::from_raw(plan()), PlanRef::from_raw(scene_library().data))
            };
            let missing = match_floors(&mut existing, open);
            let from = Drawings {
                existing: existing.view(),
                saved: existing.view(),
                proposed: open,
                library,
            };
            let model = classify(from, &Choices::new());
            let same = model
                .rows
                .iter()
                .filter(|r| r.group == 0 && r.side == Side::Both)
                .count();
            let walls = existing.view().field(c"walls").count().max(0) as usize;
            let mut message = format!(
                "{name}\n\n{}, {}. {} of the open drawing {} in the same place.\n",
                count_text(existing.view().field(c"levels").count().max(0) as usize, "floor"),
                count_text(walls, "wall"),
                count_text(same, "wall"),
                if same == 1 { "is" } else { "are" },
            );
            if missing > 0 {
                message += &format!(
                    "\n{} {} no floor with the same name or height in the open drawing. Its items show only in the list.\n",
                    count_text(missing, "floor"),
                    if missing == 1 { "has" } else { "have" },
                );
            }
            if same == 0 && walls > 0 {
                message += "\nReview: no walls line up. Check that both drawings start from the same point.\n";
            }
            if self.has_base() {
                message += "\nThis replaces the existing condition and clears items marked by hand.\n";
            }
            (pack(existing.view()), message + "\nUse it as the existing condition?")
        };
        let (Some(base), Some(overlay)) = (base, self.fresh(&name)) else {
            unsafe { tell("This plan is too large to keep as an existing condition.") };
            return;
        };
        if unsafe { ask(w.handle, &message, 36) } {
            unsafe { self.commit(w, c"Import Existing Condition", Some(overlay), Some(base)) };
        }
    }

    unsafe fn clear(&mut self, w: DialogWindow<'_>) {
        let question = "Clear the existing condition?\n\nThe drawing itself does not change.";
        if unsafe { ask(w.handle, question, 36) }
            && unsafe { self.commit(w, c"Clear Existing Condition", None, None) }
        {
            forget();
        }
    }

    unsafe fn mark_as(&mut self, w: DialogWindow<'_>) {
        let Some(row) = self.row() else { return };
        let (id, choices) = (row.id.clone(), row.choices());
        let hints = [
            c"Comes out, and is not in the finished house",
            c"Built or bought new, even if it replaces the same thing",
            c"Stays with changes",
            c"Stays as it is, with no work",
        ];
        let mut entries = vec![ListChoice::new(c"Automatic", c"Compare the two drawings", 0, true)];
        entries.extend(choices.iter().enumerate().map(|(i, &state)| {
            ListChoice::new(&c_text(state.label()), hints[state as usize], i as i32 + 1, true)
        }));
        let at = choices.iter().position(|&s| row.by_hand && s == row.state);
        let first = at.map_or(0, |i| i as i32 + 1);
        let prompt = ChoicePrompt::new(wide_str!("Mark As"), entries, first, wide_str!("OK"));
        let chosen = unsafe { prompt.show(w.handle) };
        if chosen < 0 || chosen == first {
            return;
        }
        let state = usize::try_from(chosen - 1).ok().and_then(|i| choices.get(i)).copied();
        if let Some(state) = state {
            self.selected = Some((id.clone(), state));
        }
        unsafe {
            self.change(w, c"Mark Renovation Work", |draft| set_choice(draft, &id, state));
        }
    }

    unsafe fn quantities(&mut self, w: DialogWindow<'_>) {
        let Some(work) = self.work.clone() else { return };
        let (rows, limited) = {
            let _wait = WaitCursor::enter();
            // SAFETY: the open plan stays unchanged through the estimate.
            unsafe { calculate(work.existing.plan.view(), PlanRef::from_raw(plan()), &work.model) }
        };
        let list = Quantities { rows, limited, shown: vec![], layout: DialogFrame::default() };
        // SAFETY: the list owns its data, and resource 341 matches it.
        unsafe { run_form(w.handle, 341, list, Quantities::message) };
    }

    fn cells(&self, row: &Row) -> [String; 5] {
        [
            row.state.label().into(),
            row.name.clone(),
            self.floor_name(&row.floor),
            row.detail.clone(),
            if row.by_hand { "By hand" } else { "Automatic" }.into(),
        ]
    }

    fn export_rows(&self) -> Vec<Vec<String>> {
        let head = ["Work", "Item", "Kind", "Floor", "Details", "Set By"];
        let mut rows = vec![head.map(String::from).to_vec()];
        rows.extend(self.rows.iter().map(|&i| {
            let row = &self.all()[i];
            let [work, item, floor, detail, by] = self.cells(row);
            vec![work, item, GROUPS[row.group].1.into(), floor, detail, by]
        }));
        rows
    }

    /// # Safety
    /// Called for messages of the open dialog on the editor thread.
    unsafe fn refresh(&mut self, w: DialogWindow<'_>) {
        let overlay = self.overlay.view();
        let (source, date) = (string(overlay.text(c"source")), string(overlay.text(c"date")));
        let readable = self.work.is_some();
        let limited = self.work.as_ref().is_some_and(|c| c.model.limited);
        let status = if !self.has_base() {
            "Choose what is there now. Changes you draw afterwards are the proposed work.".into()
        } else if !readable {
            "The existing condition in this plan could not be read. Set it again or clear it.".into()
        } else if limited {
            "These drawings are too large to compare. No work is shown.".into()
        } else if source.is_empty() {
            format!("Existing condition: this drawing as of {date}")
        } else {
            format!("Existing condition: {source}, imported {date}")
        };
        w.child_text(16, &wide(&status));
        let ready = readable && !limited;
        let views = View::ALL.map(|v| wide(v.label()));
        w.combo(10, views.iter().map(Vec::as_slice), View::read(overlay) as i32);
        w.check(27, overlay.flag(c"sheets"));
        w.check(28, overlay.flag(c"print"));
        for id in [10, 11, 12, 24, 27, 28] {
            w.enable_child(id, ready);
        }
        w.enable_child(22, self.has_base());
        unsafe { self.refill(w) };
    }

    /// # Safety
    /// As `refresh`.
    unsafe fn refill(&mut self, w: DialogWindow<'_>) {
        let before = self.row().map(|r| (r.id.clone(), r.state));
        let limited = self.work.as_ref().is_some_and(|c| c.model.limited);
        let passes = |row: &Row| {
            self.floor.as_ref().is_none_or(|f| *f == row.floor)
                && match self.filter {
                    0 => row.state != State::Remain,
                    5 => row.by_hand,
                    n => row.state == State::ALL[n - 1],
                }
        };
        let rows: Vec<usize> = (0..self.all().len())
            .filter(|&i| !limited && passes(&self.all()[i]))
            .collect();
        self.rows = rows;
        // SAFETY: resource 340 owns this standard list view.
        let Some(report) = (unsafe { ReportList::attach(w, 14) }) else {
            return;
        };
        let redraw = report.refill();
        for &i in &self.rows {
            let cells = self.cells(&self.all()[i]).map(|s| wide(&s));
            report.insert(cells.each_ref().map(Vec::as_slice), 0);
        }
        std::mem::drop(redraw);
        let wanted = self.selected.take().or(before);
        let find = |exact: bool| {
            let (id, state) = wanted.as_ref()?;
            self.rows.iter().position(|&i| {
                let row = &self.all()[i];
                row.id == *id && (!exact || row.state == *state)
            })
        };
        let at = find(true).or_else(|| find(false)).or((!self.rows.is_empty()).then_some(0));
        self.selected = at.map(|i| &self.all()[self.rows[i]]).map(|r| (r.id.clone(), r.state));
        if let Some(at) = at {
            report.select(at as i32);
        }
        let count = |state| self.all().iter().filter(|r| r.state == state).count();
        let summary = if self.work.is_none() || limited {
            String::new()
        } else if self.all().iter().all(|r| r.state == State::Remain) {
            "Nothing has changed yet. Draw the proposed work, then come back to see it here.".into()
        } else {
            format!(
                "{} to demolish, {} new, {} altered, {} existing to remain. {} listed.",
                count(State::Demolish),
                count(State::New),
                count(State::Altered),
                count(State::Remain),
                self.rows.len(),
            )
        };
        w.child_text(17, &wide(&summary));
        self.show_selection(w);
    }

    fn show_selection(&self, w: DialogWindow<'_>) {
        let row = self.row();
        w.enable_child(23, row.is_some());
        let here = |r: &Row| self.floors.iter().any(|(floor, _)| *floor == r.floor);
        w.enable_child(1, row.is_some_and(here));
        for id in [25, 26] {
            w.enable_child(id, !self.rows.is_empty());
        }
    }

    /// # Safety
    /// Resource 340 dispatches its own messages to this handler.
    unsafe fn message(&mut self, w: DialogWindow<'_>, msg: u32, wp: u64, lp: i64) -> i64 {
        if !w.is_live() {
            return 0;
        }
        match msg {
            272 => {
                self.layout = unsafe { dialog_layout(w.handle, &ANCHORS) };
                // SAFETY: resource 340 owns this standard list view.
                let Some(report) = (unsafe { ReportList::attach(w, 14) }) else {
                    w.end_with(2);
                    return 0;
                };
                report.configure();
                report.single_selection(true);
                report.fixed_columns(
                    [
                        wide_str!("Work"),
                        wide_str!("Item"),
                        wide_str!("Floor"),
                        wide_str!("Details"),
                        wide_str!("Set By"),
                    ],
                    [84, 190, 100, 156, 56],
                    &[],
                );
                let filters = FILTERS.map(wide);
                w.combo(11, filters.iter().map(Vec::as_slice), self.filter as i32);
                let mut floors = vec![wide("All floors")];
                floors.extend(self.floors.iter().map(|(_, name)| wide(name)));
                w.combo(12, floors.iter().map(Vec::as_slice), 0);
                unsafe {
                    self.read();
                    self.refresh(w);
                }
                if self.has_base() {
                    report.focus();
                } else {
                    w.focus_child(20);
                }
                0
            }
            5 | 36 => i64::from(unsafe { resize_dialog(w.handle, self.layout, msg, wp, lp) }),
            78 => {
                // SAFETY: the notification belongs to this dialog's list.
                let list = unsafe { ReportList::attach(w, 14) };
                let Some((list, event)) =
                    list.and_then(|l| Some((l, unsafe { l.event(wp, lp) }?)))
                else {
                    return 0;
                };
                match event {
                    ReportEvent::Changed => {
                        let index = list.selected().and_then(|i| self.rows.get(i as usize));
                        if let Some(&index) = index {
                            let row = &self.all()[index];
                            self.selected = Some((row.id.clone(), row.state));
                            self.show_selection(w);
                        }
                    }
                    ReportEvent::Click { twice: true, .. } => self.go_to(w),
                    _ => {}
                }
                0
            }
            273 => unsafe { self.command(w, wp as u16, (wp >> 16) as u16) },
            _ => 0,
        }
    }

    fn go_to(&mut self, w: DialogWindow<'_>) {
        if w.child_enabled(1) {
            self.go = true;
            w.end_with(1);
        }
    }

    unsafe fn command(&mut self, w: DialogWindow<'_>, id: u16, code: u16) -> i64 {
        match (id, code) {
            (2, _) => w.end_with(2),
            (1, _) => self.go_to(w),
            (10, 1) => {
                let index = w.combo_index(10).unwrap_or(0) as usize;
                let view = View::ALL.get(index).copied().unwrap_or_default();
                if view != View::read(self.overlay.view()) {
                    unsafe {
                        self.change(w, c"Change Renovation View", |draft| {
                            draft.edit().set_text(c"view", view.key());
                            true
                        });
                    }
                }
            }
            (11, 1) => {
                self.filter = (w.combo_index(11).unwrap_or(0) as usize).min(FILTERS.len() - 1);
                unsafe { self.refill(w) };
            }
            (12, 1) => {
                let index = w.combo_index(12).unwrap_or(0) as usize;
                let floor = index.checked_sub(1).and_then(|i| self.floors.get(i));
                self.floor = floor.map(|(id, _)| id.clone());
                unsafe { self.refill(w) };
            }
            (20, 0) => unsafe { self.use_current(w) },
            (21, 0) => unsafe { self.import(w) },
            (22, 0) => unsafe { self.clear(w) },
            (23, 0) => unsafe { self.mark_as(w) },
            (24, 0) => unsafe { self.quantities(w) },
            (25 | 26, 0) => unsafe { deliver(w, id == 26, c"Renovation Work", &self.export_rows()) },
            (27 | 28, 0) => {
                let on = w.checked(i32::from(id));
                let key = if id == 27 { c"sheets" } else { c"print" };
                unsafe {
                    self.change(w, c"Change Renovation View", |draft| {
                        if on {
                            draft.edit().set_flag(key, true);
                        } else {
                            draft.edit().unset(key);
                        }
                        true
                    });
                }
            }
            _ => return 0,
        }
        1
    }
}

const QUANTITY_FILTERS: [&str; 3] = ["All differences", "Demolition", "Purchase"];

struct Quantities {
    rows: Vec<Quantity>,
    limited: bool,
    shown: Vec<usize>,
    layout: DialogFrame,
}

static QUANTITY_ANCHORS: [DialogAnchor; 5] = {
    const fn at(id: i32, flags: i32) -> DialogAnchor {
        DialogAnchor { id, flags }
    }
    [
        at(14, GROW_X | GROW_Y),
        at(17, GROW_X | MOVE_Y),
        at(26, MOVE_Y),
        at(25, MOVE_Y),
        at(2, MOVE_X | MOVE_Y),
    ]
};

/// Two decimals at most, and nothing for zero.
fn amount(n: f64) -> String {
    let text = format!("{n:.2}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if matches!(text, "0" | "-0") { String::new() } else { text.into() }
}

impl Quantities {
    fn cells(row: &Quantity) -> [String; 6] {
        let net = amount(row.net);
        [
            row.category.clone(),
            row.item.clone(),
            row.unit.clone(),
            amount(row.removed),
            amount(row.added),
            if net.is_empty() { "0".into() } else { net },
        ]
    }

    /// # Safety
    /// Called for messages of the open dialog on the editor thread.
    unsafe fn refill(&mut self, w: DialogWindow<'_>) {
        let filter = w.combo_index(11).unwrap_or(0);
        self.shown = (0..self.rows.len())
            .filter(|&i| match filter {
                1 => self.rows[i].removed >= 0.005,
                2 => self.rows[i].added >= 0.005,
                _ => true,
            })
            .collect();
        // SAFETY: resource 341 owns this standard list view.
        let Some(report) = (unsafe { ReportList::attach(w, 14) }) else {
            return;
        };
        let redraw = report.refill();
        for &i in &self.shown {
            let cells = Self::cells(&self.rows[i]).map(|s| wide(&s));
            report.insert(cells.each_ref().map(Vec::as_slice), 0);
        }
        std::mem::drop(redraw);
        let note = if self.limited {
            "Review: the material list reached its size limit, so some materials are missing here."
        } else if self.rows.is_empty() {
            "The two drawings need the same materials."
        } else {
            "Moved items count as both demolition and purchase. Mark one as Existing to remain if it will be reused. Terrain, patching and disposal are not included."
        };
        w.child_text(17, &wide(note));
        for id in [25, 26] {
            w.enable_child(id, !self.shown.is_empty());
        }
    }

    /// # Safety
    /// Resource 341 dispatches its own messages to this handler.
    unsafe fn message(&mut self, w: DialogWindow<'_>, msg: u32, wp: u64, lp: i64) -> i64 {
        if !w.is_live() {
            return 0;
        }
        match msg {
            272 => {
                self.layout = unsafe { dialog_layout(w.handle, &QUANTITY_ANCHORS) };
                // SAFETY: resource 341 owns this standard list view.
                let Some(report) = (unsafe { ReportList::attach(w, 14) }) else {
                    w.end_with(2);
                    return 0;
                };
                report.configure();
                report.single_selection(true);
                report.fixed_columns(
                    [
                        wide_str!("Category"),
                        wide_str!("Item"),
                        wide_str!("Unit"),
                        wide_str!("Demolition"),
                        wide_str!("Purchase"),
                        wide_str!("Net Change"),
                    ],
                    [88, 224, 36, 58, 58, 60],
                    &[3, 4, 5],
                );
                let filters = QUANTITY_FILTERS.map(wide);
                w.combo(11, filters.iter().map(Vec::as_slice), 0);
                unsafe { self.refill(w) };
                report.focus();
                0
            }
            5 | 36 => i64::from(unsafe { resize_dialog(w.handle, self.layout, msg, wp, lp) }),
            273 => {
                match (wp as u16, (wp >> 16) as u16) {
                    (1 | 2, _) => w.end_with(2),
                    (11, 1) => unsafe { self.refill(w) },
                    (id @ (25 | 26), 0) => {
                        let head = ["Category", "Item", "Unit", "Demolition", "Purchase", "Net Change"];
                        let mut rows = vec![head.map(String::from).to_vec()];
                        rows.extend(self.shown.iter().map(|&i| Self::cells(&self.rows[i]).to_vec()));
                        unsafe { deliver(w, id == 26, c"Renovation Quantities", &rows) };
                    }
                    _ => return 0,
                }
                1
            }
            _ => 0,
        }
    }
}

/// # Safety
/// Run on the editor thread with no borrow of the drawing.
pub(crate) unsafe fn show() {
    if !on_editor_thread() || unsafe { plan() }.is_null() {
        return;
    }
    let Some(mark) = (unsafe { PropertyMark::capture() }) else {
        return;
    };
    // SAFETY: the plan is only read until the names are copied.
    let floors = unsafe { PlanRef::from_raw(plan()) }
        .field(c"levels")
        .children()
        .map(|l| (l.id().to_owned(), string(l.text(c"name"))))
        .collect();
    let manager = Manager {
        mark,
        overlay: json::Owned::empty_object(),
        work: None,
        floors,
        floor: None,
        filter: FILTER.get(),
        rows: vec![],
        selected: None,
        layout: DialogFrame::default(),
        go: false,
    };
    // SAFETY: the manager owns its data. Resource 340 matches the handler.
    let (_, manager) = unsafe { run_form(app().main.get(), 340, manager, Manager::message) };
    FILTER.set(manager.filter);
    let Some(row) = manager.row().filter(|_| manager.go) else {
        return;
    };
    FOCUS.set(Some((row.id.clone(), Instant::now())));
    let mut bounds = row.bounds();
    // SAFETY: no borrow of the plan is alive while the view changes. The
    // selected row is looked up in the plan that is open afterwards.
    unsafe {
        if !bounds.valid {
            // An item that stays as it is has no outline of its own yet.
            let plan = PlanRef::from_raw(plan());
            let item = plan.field(GROUPS[row.group].0).find_id(&row.id);
            let library = PlanRef::from_raw(scene_library().data);
            bounds = active_extent(library, plan, item);
        }
        if !bounds.valid || !redlines::show_area(&row.floor, bounds.lo, bounds.hi) {
            return;
        }
        let item = PlanRef::from_raw(plan()).field(GROUPS[row.group].0).find_id(&row.id);
        if row.side != Side::Existing && !item.is_null() {
            select_one(item.as_ptr().cast_mut());
            redraw();
            update_ui();
        }
    }
}
