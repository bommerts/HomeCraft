//! Drawing Inspector: problems worth fixing before a set is printed or
//! submitted. The engine module finds them. This one lists them, leads to
//! each, and remembers in the plan which ones to leave alone.
use crate::*;
use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
    ffi::{CStr, CString},
    time::Duration,
};

#[path = "drawing_check/engine.rs"]
mod engine;
#[path = "drawing_check/measure.rs"]
mod measure;
#[path = "drawing_check/references.rs"]
mod references;
#[path = "drawing_check/specs.rs"]
mod specs;
#[path = "drawing_check/tables.rs"]
mod tables;
#[path = "drawing_check/words.rs"]
mod words;
use engine::*;

/// Keys of ignored issues, each 16 hexadecimal digits.
const IGNORED: &CStr = c"ignoredChecks";
const IGNORED_LIMIT: usize = 1000;
const HEADINGS: [&CStr; 6] = [
    c"Severity",
    c"Category",
    c"Issue",
    c"Location",
    c"Details",
    c"Ignored",
];

#[derive(Default)]
struct Memory {
    severity: i32,
    category: i32,
    ignored: bool,
    selected: u64,
}

thread_local! {
    static MEMORY: RefCell<Memory> = RefCell::default();
    /// The last choice in the print and PDF dialogs, until HomeCraft closes.
    static BEFORE_OUTPUT: Cell<bool> = const { Cell::new(false) };
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().filter(|&c| c != 0).chain([0]).collect()
}

unsafe fn tell(text: &str) {
    unsafe { notice(wide(text).as_mut_ptr()) };
}

/// Files can be edited by hand, so anything but a key is skipped.
fn ignored_keys(plan: PlanRef<'_>) -> HashSet<u64> {
    let rows = plan.field(IGNORED).children().take(IGNORED_LIMIT);
    rows.filter_map(|row| {
        let text = row.as_text().to_str().ok()?;
        let hex = text.len() == 16 && text.bytes().all(|b| b.is_ascii_hexdigit());
        hex.then(|| u64::from_str_radix(text, 16).ok())?
    })
    .collect()
}

/// Add or remove one key. None if the list is full of issues that are still
/// there. Keys of issues that are gone make room when it is needed.
fn with_key(
    mut keys: HashSet<u64>,
    key: u64,
    ignore: bool,
    current: impl Fn(u64) -> bool,
) -> Option<HashSet<u64>> {
    if !ignore {
        keys.remove(&key);
        return Some(keys);
    }
    if keys.len() >= IGNORED_LIMIT {
        keys.retain(|k| current(*k));
    }
    if keys.len() >= IGNORED_LIMIT {
        return None;
    }
    keys.insert(key);
    Some(keys)
}

fn store_keys(plan: &mut PlanEdit<'_>, keys: &HashSet<u64>) {
    if keys.is_empty() {
        plan.unset(IGNORED);
        return;
    }
    let mut keys: Vec<_> = keys.iter().copied().collect();
    keys.sort_unstable();
    let text: Vec<CString> = keys.iter().map(|k| cstring(&format!("{k:016x}"))).collect();
    plan.set_strings(IGNORED, text.iter().map(CString::as_c_str));
}

/// Check the open drawing.
///
/// # Safety
/// Run on the editor thread with a live drawing and catalog.
unsafe fn check_drawing() -> Report {
    let _cursor = WaitCursor::enter();
    let unpriced = {
        // SAFETY: the caller owns the drawing, and the report is ours.
        let report = unsafe { json::Owned::take_root(estimate(plan(), null_mut())) };
        report.map_or(0., |r| r.view().num(c"missing"))
    };
    // SAFETY: nothing below edits the drawing, the catalog or preferences.
    let (library, plan, prefs) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(app().prefs.get()),
        )
    };
    let size = |layout: PlanRef<'_>, sheet: PlanRef<'_>, item: PlanRef<'_>| {
        // SAFETY: the layout belongs to the drawing above.
        unsafe { page_item_bounds(layout, sheet, item) }
    };
    engine::run(&Facts {
        library,
        plan,
        sum: sum_openings(prefs),
        today: local_calendar_date(),
        unpriced: unpriced.max(0.) as usize,
        size: &size,
        time: Duration::from_secs(5),
    })
}

fn totals<'a>(issues: impl Iterator<Item = &'a Issue>) -> (usize, usize) {
    issues.fold((0, 0), |(problems, reviews), issue| match issue.severity {
        Severity::Problem => (problems + 1, reviews),
        Severity::Review => (problems, reviews + 1),
    })
}

fn totals_text((problems, reviews): (usize, usize)) -> String {
    let review = format!("{} to review", count_text(reviews, "item"));
    match (problems, reviews) {
        (0, _) => review,
        (_, 0) => count_text(problems, "problem"),
        _ => format!("{} and {review}", count_text(problems, "problem")),
    }
}

static ANCHORS: [DialogAnchor; 12] = {
    const fn at(id: i32, flags: i32) -> DialogAnchor {
        DialogAnchor { id, flags }
    }
    [
        at(14, GROW_X | GROW_Y),
        at(16, GROW_X | MOVE_Y),
        at(17, GROW_X | MOVE_Y),
        at(18, GROW_X | MOVE_Y),
        at(20, MOVE_Y),
        at(21, MOVE_Y),
        at(22, MOVE_Y),
        at(25, MOVE_Y),
        at(26, MOVE_Y),
        at(12, MOVE_X),
        at(1, MOVE_X | MOVE_Y),
        at(2, MOVE_X | MOVE_Y),
    ]
};

struct Inspection {
    mark: PropertyMark,
    report: Report,
    ignored: HashSet<u64>,
    memory: Memory,
    /// Positions in the report of the rows in the list.
    rows: Vec<usize>,
    layout: DialogFrame,
    go: Option<Target>,
}

impl Inspection {
    fn selected(&self) -> Option<&Issue> {
        let issues = self.rows.iter().map(|&i| &self.report.issues[i]);
        issues.into_iter().find(|i| i.key == self.memory.selected)
    }

    fn cells(&self, issue: &Issue) -> [CString; 6] {
        [
            cstring(issue.severity.label()),
            cstring(issue.category.label()),
            cstring(&issue.title),
            cstring(&issue.place),
            cstring(&issue.detail),
            cstring(if self.ignored.contains(&issue.key) {
                "Yes"
            } else {
                ""
            }),
        ]
    }

    unsafe fn refill(&mut self, w: DialogWindow<'_>) {
        let before = self
            .rows
            .iter()
            .position(|&i| self.report.issues[i].key == self.memory.selected)
            .unwrap_or(0);
        let category = usize::try_from(self.memory.category - 1)
            .ok()
            .and_then(|i| Category::ALL.get(i));
        self.rows = (0..self.report.issues.len())
            .filter(|&i| {
                let issue = &self.report.issues[i];
                let severity = match self.memory.severity {
                    1 => issue.severity == Severity::Problem,
                    2 => issue.severity == Severity::Review,
                    _ => true,
                };
                severity
                    && category.is_none_or(|c| *c == issue.category)
                    && (self.memory.ignored || !self.ignored.contains(&issue.key))
            })
            .collect();
        // SAFETY: resource 300 owns this standard list view.
        let Some(list) = (unsafe { ReportList::attach(w, 14) }) else {
            return;
        };
        let redraw = list.refill();
        for &i in &self.rows {
            let issue = &self.report.issues[i];
            let severity = if self.ignored.contains(&issue.key) {
                "Ignored"
            } else {
                issue.severity.label()
            };
            let cells = [severity, issue.category.label(), &issue.title, &issue.place].map(wide);
            list.insert(cells.each_ref().map(Vec::as_slice), 0);
        }
        std::mem::drop(redraw);
        let at = self
            .rows
            .iter()
            .position(|&i| self.report.issues[i].key == self.memory.selected)
            .unwrap_or_else(|| before.min(self.rows.len().saturating_sub(1)));
        self.memory.selected = self.rows.get(at).map_or(0, |&i| self.report.issues[i].key);
        if !self.rows.is_empty() {
            list.select(at as i32);
        }
        self.show_selection(w);
    }

    fn show_selection(&self, w: DialogWindow<'_>) {
        let issue = self.selected();
        let words = match issue {
            Some(issue) => format!("{}\n{}", issue.title, issue.detail),
            None if self.report.issues.is_empty() => "Nothing was found.".into(),
            None => "Nothing to show with these choices.".into(),
        };
        w.child_text(16, &wide(&words.replace('\n', "\r\n")));
        let issues = self.report.issues.iter();
        let open = totals(issues.filter(|i| !self.ignored.contains(&i.key)));
        let mut line = if open == (0, 0) {
            "No issues found".to_owned()
        } else {
            totals_text(open)
        };
        let ignored = self
            .report
            .issues
            .iter()
            .filter(|i| self.ignored.contains(&i.key))
            .count();
        if ignored > 0 {
            line += &format!(", {ignored} ignored");
        }
        if self.report.limited {
            line += ". Some checks stopped early at their size or time limit";
        }
        w.child_text(17, &wide(&format!("{line}.")));
        let hidden = issue.is_some_and(|i| self.ignored.contains(&i.key));
        w.child_text(21, &wide(if hidden { "Rest&ore" } else { "&Ignore" }));
        w.enable_child(1, issue.is_some_and(|i| i.target != Target::Nowhere));
        w.enable_child(21, issue.is_some());
        for id in [22, 25, 26] {
            w.enable_child(id, !self.rows.is_empty());
        }
    }

    /// Ignore or restore the selected issue as one undo step.
    unsafe fn toggle(&mut self, w: DialogWindow<'_>) {
        let Some(key) = self.selected().map(|i| i.key) else {
            return;
        };
        if !unsafe { self.mark.current() } {
            unsafe { tell("The drawing changed. Open Drawing Inspector again.") };
            w.end_with(2);
            return;
        }
        let ignore = !self.ignored.contains(&key);
        let current: HashSet<u64> = self.report.issues.iter().map(|i| i.key).collect();
        // A report cut short does not prove that an issue is gone.
        let limited = self.report.limited;
        let keys = with_key(self.ignored.clone(), key, ignore, |k| {
            limited || current.contains(&k)
        });
        let Some(keys) = keys else {
            unsafe { tell("A plan can ignore 1000 issues. Restore one first.") };
            return;
        };
        let before = app().doc.get();
        store_keys(&mut unsafe { PlanEdit::from_raw(plan()) }, &keys);
        app().action.set(fixed_text(if ignore {
            c"Ignore Drawing Issue"
        } else {
            c"Restore Drawing Issue"
        }));
        unsafe { changed(true) };
        let after = app().doc.get();
        let saved = after.instance == before.instance
            && after.revision != before.revision
            && after.edit_error.is_null();
        let mark = unsafe { PropertyMark::capture() };
        let (true, Some(mark)) = (saved, mark) else {
            w.end_with(2);
            return;
        };
        self.mark = mark;
        self.ignored = keys;
        unsafe { self.refill(w) };
        let line = if ignore {
            "Ignored. Turn on Show ignored to see it again."
        } else {
            "Restored."
        };
        w.child_text(18, &wide(line));
    }

    unsafe fn refresh(&mut self, w: DialogWindow<'_>) {
        if !unsafe { self.mark.current() } {
            unsafe { tell("The drawing changed. Open Drawing Inspector again.") };
            w.end_with(2);
            return;
        }
        self.report = unsafe { check_drawing() };
        self.ignored = ignored_keys(unsafe { PlanRef::from_raw(plan()) });
        unsafe { self.refill(w) };
        w.child_text(18, wide_str!("Checked again."));
    }

    fn listed(&self) -> impl Iterator<Item = [CString; 6]> + '_ {
        let rows = self.rows.iter().map(|&i| &self.report.issues[i]);
        rows.map(|issue| self.cells(issue))
    }

    fn csv(&self) -> Option<Vec<u8>> {
        let mut out = b"\xef\xbb\xbf".to_vec();
        for cells in std::iter::once(HEADINGS.map(CStr::to_owned)).chain(self.listed()) {
            for (i, cell) in cells.iter().enumerate() {
                if i > 0 {
                    out.push(b',');
                }
                csv_text(&mut out, cell).ok()?;
            }
            out.extend_from_slice(b"\r\n");
        }
        Some(out)
    }

    unsafe fn copy(&self, w: DialogWindow<'_>) {
        let mut lines = vec![HEADINGS.map(string).join("\t")];
        for cells in self.listed() {
            let cells = cells.map(|c| short(&string(&c), 4000));
            lines.push(cells.join("\t"));
        }
        let text = cstring(&lines.join("\r\n"));
        let ok = unsafe { copy_text(w.handle, text.as_ptr().cast_mut()) };
        w.child_text(
            18,
            &wide(if ok {
                "Copied."
            } else {
                "Could not copy the list."
            }),
        );
    }

    unsafe fn export(&self, w: DialogWindow<'_>) {
        let extension: Vec<_> = ".csv".encode_utf16().collect();
        let current = DrawingPath::current(&app());
        let name = export_name(&current, c"", c"Drawing Check", &extension).unwrap_or_default();
        let filter = "Spreadsheet (*.csv)\0*.csv\0";
        let Some(target) = (unsafe { choose_file(name.units(), true, "csv", filter) }) else {
            return;
        };
        let saved = self.csv().is_some_and(|bytes| {
            StagedFile::create(&target).is_some_and(|file| file.write_all(&bytes))
        });
        if saved {
            let line = format!("Exported {}.", count_text(self.rows.len(), "listed issue"));
            w.child_text(18, &wide(&line));
        } else {
            unsafe {
                tell("Could not save the list. Check that the file is not open and the folder is writable.")
            };
        }
    }

    unsafe fn print(&self, w: DialogWindow<'_>) {
        let mut lines = json::Owned::empty_array();
        for cells in self.listed() {
            let mut row = json::Owned::empty_array();
            for cell in &cells[..5] {
                row.edit()
                    .append_owned(json::Owned::text(&cstring(&short(&string(cell), 400))));
            }
            lines.edit().append_owned(row);
        }
        let title = wide_str!("Drawing Check");
        unsafe {
            crate::table::print_rows(
                w.handle,
                title,
                &HEADINGS[..5],
                lines.view(),
                PlanRef::empty(),
            )
        };
    }

    fn go_to(&mut self, w: DialogWindow<'_>) {
        let target = self.selected().map(|i| i.target.clone());
        if let Some(target) = target.filter(|t| *t != Target::Nowhere) {
            self.go = Some(target);
            w.end_with(1);
        }
    }

    /// # Safety
    /// Resource 300 dispatches its own messages to this handler.
    unsafe fn message(&mut self, w: DialogWindow<'_>, msg: u32, wp: u64, lp: i64) -> i64 {
        if !w.is_live() {
            return 0;
        }
        match msg {
            272 => {
                self.layout = unsafe { dialog_layout(w.handle, &ANCHORS) };
                // SAFETY: resource 300 owns this standard list view.
                let Some(list) = (unsafe { ReportList::attach(w, 14) }) else {
                    w.end_with(2);
                    return 0;
                };
                list.configure();
                list.single_selection(true);
                list.fixed_columns(
                    [
                        wide_str!("Severity"),
                        wide_str!("Category"),
                        wide_str!("Issue"),
                        wide_str!("Location"),
                    ],
                    [46, 62, 236, 150],
                    &[],
                );
                let severities = ["All issues", "Problems", "To review"].map(wide);
                w.combo(
                    10,
                    severities.iter().map(Vec::as_slice),
                    self.memory.severity,
                );
                let mut categories = vec![wide("All categories")];
                categories.extend(Category::ALL.iter().map(|c| wide(c.label())));
                w.combo(
                    11,
                    categories.iter().map(Vec::as_slice),
                    self.memory.category,
                );
                w.check(12, self.memory.ignored);
                unsafe { self.refill(w) };
                list.focus();
                0
            }
            5 | 36 => i64::from(unsafe { resize_dialog(w.handle, self.layout, msg, wp, lp) }),
            78 => {
                // SAFETY: the notification belongs to this dialog's list.
                let list = unsafe { ReportList::attach(w, 14) };
                let Some((list, event)) = list.and_then(|l| Some((l, unsafe { l.event(wp, lp) }?)))
                else {
                    return 0;
                };
                match event {
                    ReportEvent::Changed => {
                        let row = list.selected().and_then(|i| self.rows.get(i as usize));
                        if let Some(&i) = row {
                            let key = self.report.issues[i].key;
                            if key != self.memory.selected {
                                self.memory.selected = key;
                                self.show_selection(w);
                            }
                        }
                    }
                    ReportEvent::Click { twice: true, .. } => self.go_to(w),
                    _ => {}
                }
                0
            }
            273 => {
                match (wp as u16, (wp >> 16) as u16) {
                    (2, _) => w.end_with(2),
                    (1, _) => self.go_to(w),
                    (10, 1) => {
                        self.memory.severity = w.combo_index(10).unwrap_or(0);
                        unsafe { self.refill(w) };
                    }
                    (11, 1) => {
                        self.memory.category = w.combo_index(11).unwrap_or(0);
                        unsafe { self.refill(w) };
                    }
                    (12, 0) => {
                        self.memory.ignored = w.checked(12);
                        unsafe { self.refill(w) };
                    }
                    (20, 0) => unsafe { self.refresh(w) },
                    (21, 0) => unsafe { self.toggle(w) },
                    (22, 0) => unsafe { self.copy(w) },
                    (25, 0) => unsafe { self.export(w) },
                    (26, 0) => unsafe { self.print(w) },
                    _ => return 0,
                }
                1
            }
            _ => 0,
        }
    }
}

/// Show the plan view on a floor. False if the editor could not.
unsafe fn open_floor(level: &CStr) -> bool {
    unsafe { show_view(PLAN_VIEW) };
    // The view change can run other commands. Look the floor up again.
    let levels = unsafe { PlanRef::from_raw(plan()) }.field(c"levels");
    let Some(index) = levels.id_index(level) else {
        return false;
    };
    if app().view.get() != PLAN_VIEW {
        return false;
    }
    if index != app().level.get() {
        unsafe { switch_editor_floor(index) };
    }
    app().level.get() == index
}

/// The floor of a row, or of the wall that holds it.
fn floor_of<'a>(drawing: PlanRef<'a>, row: PlanRef<'a>) -> &'a CStr {
    if row.has(c"levelId") {
        return row.text(c"levelId");
    }
    let wall = drawing.field(c"walls").find_id(row.text(c"wallId"));
    wall.text(c"levelId")
}

unsafe fn show_objects(group: &'static CStr, ids: &[CString]) {
    let level = {
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        let row = drawing.field(group).find_id(ids.first().map_or(c"", |i| i));
        floor_of(drawing, row).to_owned()
    };
    if !unsafe { open_floor(&level) } {
        return;
    }
    unsafe { set_tool(SELECT_TOOL) };
    let rows: Vec<PlacedRow> = {
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        let library = unsafe { PlanRef::from_raw(scene_library().data) };
        let list = drawing.field(group);
        // One schedule row can hold openings on several floors. Selecting
        // the ones on hidden floors would put them at risk.
        ids.iter()
            .filter_map(|id| list.id_index(id))
            .filter(|&index| floor_of(drawing, list.at(index)) == level.as_c_str())
            .filter(|&index| !group_locked(library, drawing, group, list.at(index)))
            .map(|index| PlacedRow { group, index })
            .collect()
    };
    if !rows.is_empty() && unsafe { select_placed(&rows) } {
        unsafe { zoom_to_selection() };
    }
    unsafe {
        update_ui();
        redraw();
    }
}

/// Lead to what an issue is about.
///
/// # Safety
/// Run on the editor thread, after the dialog closed, with no borrow of the
/// drawing. Every step can run other commands.
unsafe fn visit(target: Target) {
    let command = |id: i32| {
        // SAFETY: the command travels to the main window as a number.
        unsafe { SendMessageW(app().main.get(), 273, id as u64, 0) };
    };
    match target {
        Target::Objects(group, ids) => unsafe { show_objects(group, &ids) },
        Target::Floor(level) => {
            if unsafe { open_floor(&level) } {
                unsafe { fit_plan() };
            }
        }
        Target::Detail(id) => {
            let next = {
                let drawing = unsafe { PlanRef::from_raw(plan()) };
                let mut placed = drawing.field(c"cadBlocks").children();
                let sheets = drawing.property(c"layout.sheets");
                placed
                    .find(|b| b.text(c"def") == id.as_c_str())
                    .map(|b| object(c"cadBlocks", b))
                    .or_else(|| {
                        sheets.children().find_map(|sheet| {
                            let mut items = sheet.field(c"items").children();
                            let item = items.find(|i| i.text(c"detailId") == id.as_c_str())?;
                            Some(sheet_target(sheet, item))
                        })
                    })
            };
            match next {
                Some(Target::Objects(group, ids)) => unsafe { show_objects(group, &ids) },
                Some(Target::Sheet(sheet, item)) => unsafe { show_item(&sheet, &item) },
                _ => unsafe { manage_details() },
            }
        }
        Target::Section(id) => {
            let cameras = unsafe { PlanRef::from_raw(plan()) }.field(c"cameras");
            let camera = cameras.find_id(&id).as_ptr().cast_mut();
            if !camera.is_null() {
                unsafe { open_camera(camera) };
            }
        }
        Target::Sheet(sheet, item) => unsafe { show_item(&sheet, &item) },
        Target::Redline(id) => {
            // The page may have no link, or one to a sheet that was deleted.
            if !unsafe { crate::redlines::visit(vec![id]) } {
                unsafe { crate::redlines::show() };
            }
        }
        Target::WallTypes => command(WALL_TYPES_EDIT),
        Target::Assemblies => command(ASSEMBLIES),
        Target::Estimate => command(ESTIMATE),
        Target::Nowhere => {}
    }
}

unsafe fn show_item(sheet: &CStr, item: &CStr) {
    if unsafe { open_sheet_key(sheet) } && !item.is_empty() {
        unsafe { show_sheet_item(item) };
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
    let inspection = Inspection {
        mark,
        report: unsafe { check_drawing() },
        ignored: ignored_keys(unsafe { PlanRef::from_raw(plan()) }),
        memory: MEMORY.take(),
        rows: vec![],
        layout: DialogFrame::default(),
        go: None,
    };
    // SAFETY: the state owns its data. Resource 300 matches the handler.
    let (_, inspection) =
        unsafe { run_form(app().main.get(), 300, inspection, Inspection::message) };
    MEMORY.set(inspection.memory);
    if let Some(target) = inspection.go {
        unsafe { visit(target) };
    }
}

/// Offer the check in the print and PDF dialogs for sheets.
pub(crate) fn output_field(fields: &mut InspectorFields, draft: &mut PlanEdit<'_>) {
    draft.set_flag(c"check", BEFORE_OUTPUT.get());
    fields.add(
        wide_str!("Output"),
        c"check",
        wide_str!("Check the drawing first"),
        CHECK_BOX,
    );
}

/// Run the check if it was asked for. It only speaks up when something was
/// found. False stops the output, and opens the list if nothing is in front.
///
/// # Safety
/// Run on the editor thread with a live owner and no borrow of the drawing.
pub(crate) unsafe fn allow_output(owner: *mut c_void, choice: PlanRef<'_>) -> bool {
    let asked = choice.flag(c"check");
    BEFORE_OUTPUT.set(asked);
    if !asked {
        return true;
    }
    let report = unsafe { check_drawing() };
    let ignored = ignored_keys(unsafe { PlanRef::from_raw(plan()) });
    let found = totals(report.issues.iter().filter(|i| !ignored.contains(&i.key)));
    if found == (0, 0) {
        return true;
    }
    let mut text = wide(&format!(
        "Drawing Inspector found {}. Continue anyway?",
        totals_text(found)
    ));
    let title = wide_ptr!("Drawing Inspector");
    if unsafe { native_prompt(owner, text.as_mut_ptr(), title, 36) } == 6 {
        return true;
    }
    let main = app().main.get();
    if unsafe { IsWindowEnabled(main) } != 0 {
        // SAFETY: posted as a number, to run once this output has unwound.
        unsafe { PostMessageW(main, 273, DRAWING_INSPECTOR as u64, 0) };
    }
    false
}

#[cfg(test)]
#[path = "drawing_check/tests.rs"]
pub(crate) mod tests;
