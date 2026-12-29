//! Compare Drawing Revisions: what changed between the open drawing and
//! another version of it. Both are compared as copies, so neither file is
//! changed. Revision clouds are only added when asked for.
use crate::compare::Mark;
use crate::redlines::{buffered, show_area, count_text, cursor_in, tell, wheel_factor, wide};
use crate::*;
use std::{
    cell::Cell,
    collections::HashSet,
    ffi::{CStr, CString},
};

mod changes;
mod clouds;
mod picture;
mod words;

use changes::{cstring, Change, Place, Report, KINDS};
use clouds::Area;
use picture::{Mode, Pictures, Spot};
use words::string;

const DRAW_TIMER: u64 = 1;
const COMPARE_AGAIN: i64 = 3;
const HEADINGS: [&CStr; 6] = [
    c"No.",
    c"Change",
    c"Type",
    c"Item",
    c"Where",
    c"What Changed",
];
const VIEWS: [&str; 4] = ["Overlay", "Older version", "Newer version", "Side by side"];

thread_local! {
    /// The view and zoom choice, kept while the program runs.
    static CHOICES: Cell<(Mode, bool)> = const { Cell::new((Mode::Overlay, true)) };
}

// Choosing the other version

/// A detached copy of another version, and what to call it.
struct Other {
    drawing: json::Owned,
    name: String,
}

/// Bring a detached drawing up to date like the open one, so a value that
/// an older version stored differently is not a change.
unsafe fn normalized(drawing: json::Owned) -> Option<json::Owned> {
    unsafe { PreviewDocument::load(drawing) }?
        .drawing()
        .duplicate()
}

unsafe fn read_other(path: &DrawingPath, name: String) -> Option<Other> {
    let _wait = unsafe { WaitCursor::enter() };
    let found = read_json_file(path.units()).filter(|d| d.view().field(c"levels").count() > 0);
    // SAFETY: the tree was just read and has no other owner.
    let drawing = found.and_then(|d| unsafe { normalized(d) });
    if drawing.is_none() {
        unsafe {
            tell("This file could not be read as a HomeCraft drawing. Choose a .house file of up to 32 MB.")
        };
    }
    drawing.map(|drawing| Other { drawing, name })
}

fn file_name(path: &DrawingPath) -> String {
    clip_name(&String::from_utf16_lossy(path_leaf(path.units())))
}

fn clip_name(name: &str) -> String {
    words::clip(name, 60)
}

/// Ask which version to compare with, until one can be read.
unsafe fn choose_other(owner: *mut c_void) -> Option<Other> {
    loop {
        let current = DrawingPath::current(&app());
        let kept = kept_copies(&current);
        let mut rows = vec![];
        if !current.is_empty() && current.exists() {
            let hint = c"What you changed since you last saved this drawing.";
            rows.push(ListChoice::new(c"Last saved copy", hint, 0, true));
        }
        let hint = c"Another version in a .house file. It is not changed.";
        rows.push(ListChoice::new(c"Choose a drawing file...", hint, 1, true));
        for (i, copy) in kept.iter().enumerate() {
            let label = if copy.recovery {
                cstring(&format!("{} (recovery copy)", string(&copy.label)))
            } else {
                copy.label.clone()
            };
            rows.push(ListChoice::new(&label, &copy.hint, 10 + i as i32, true));
        }
        let title = wide_str!("Compare Drawing Revisions");
        let choice = unsafe { ChoicePrompt::new(title, rows, 0, wide_str!("Compare")).show(owner) };
        let picked = match choice {
            0 => Some((current, "Last saved copy".to_owned())),
            1 => {
                let filter = "HomeCraft Plan (*.house)\0*.house\0JSON (*.json)\0*.json\0";
                let path = unsafe { choose_file(&[], false, "house", filter) };
                path.map(|path| {
                    let name = file_name(&path);
                    (path, name)
                })
            }
            i if i >= 10 => kept.into_iter().nth(i as usize - 10).map(|copy| {
                let name = clip_name(&string(&copy.label));
                (copy.path, name)
            }),
            _ => return None,
        };
        if let Some((path, name)) = picked {
            if let Some(other) = unsafe { read_other(&path, name) } {
                return Some(other);
            }
        }
    }
}

// The list

fn mark_name(mark: Mark) -> &'static str {
    match mark {
        Mark::Added => "Added",
        Mark::Changed => "Changed",
        Mark::Removed => "Removed",
    }
}

const MARKS: [Mark; 3] = [Mark::Added, Mark::Changed, Mark::Removed];

#[derive(Default)]
struct Filter {
    mark: Option<Mark>,
    kind: Option<usize>,
    place: Option<Place>,
    search: String,
}

fn place_name(report: &Report, place: Place) -> &str {
    match place {
        Place::Project => "Whole drawing",
        Place::Floor(i) => report.floors.get(i).map_or("", |p| p.name.as_str()),
        Place::Sheet(i) => report.sheets.get(i).map_or("", |p| p.name.as_str()),
    }
}

impl Filter {
    fn passes(&self, report: &Report, c: &Change) -> bool {
        if self.mark.is_some_and(|m| m != c.mark)
            || self.kind.is_some_and(|k| k != c.kind)
            || self.place.is_some_and(|p| p != c.place)
        {
            return false;
        }
        let text = [
            c.name.as_str(),
            c.words.as_str(),
            KINDS[c.kind],
            place_name(report, c.place),
        ];
        let find = self.search.trim().to_lowercase();
        find.split_whitespace()
            .all(|word| text.iter().any(|t| t.to_lowercase().contains(word)))
    }
}

/// One line of the list, the export and the printed report.
fn cells(report: &Report, index: usize) -> [String; 6] {
    let c = &report.changes[index];
    [
        (index + 1).to_string(),
        format!("{} {}", picture::sign(c.mark), mark_name(c.mark)),
        KINDS[c.kind].to_owned(),
        c.name.clone(),
        place_name(report, c.place).to_owned(),
        c.words.clone(),
    ]
}

fn csv(report: &Report, rows: &[usize]) -> Option<Vec<u8>> {
    let mut out = "\u{feff}".as_bytes().to_vec();
    out.extend_from_slice(b"No.,Change,Type,Item,Where,What Changed\r\n");
    for &row in rows {
        let mut line = cells(report, row);
        // A spreadsheet reads a leading + or - as a formula.
        line[1] = mark_name(report.changes[row].mark).to_owned();
        for (i, cell) in line.iter().enumerate() {
            if i > 0 {
                out.push(b',');
            }
            csv_text(&mut out, &cstring(cell)).ok()?;
        }
        out.extend_from_slice(b"\r\n");
    }
    Some(out)
}

fn copied(report: &Report, rows: &[usize]) -> String {
    let mut out = HEADINGS.map(string).join("\t");
    for &row in rows {
        out.push_str("\r\n");
        out.push_str(&cells(report, row).join("\t"));
    }
    out
}

fn summary(report: &Report) -> String {
    let [added, changed, removed] = report.counts;
    let total = report.changes.len() + report.hidden;
    if total == 0 {
        return "No differences found.".to_owned();
    }
    let mut out = format!(
        "{}: {added} added, {changed} changed, {removed} removed.",
        count_text(total, "difference")
    );
    if report.hidden > 0 {
        out.push_str(&format!(" The list shows the first {}.", changes::LISTED));
    }
    out
}

// The dialog

/// Where Go To leads, looked up again after the dialog has closed.
struct Goal {
    place: Place,
    page: CString,
    group: CString,
    id: CString,
    area: Option<(V, V)>,
}

struct Viewer {
    mark: PropertyMark,
    other: String,
    /// The open drawing is the older of the two.
    swapped: bool,
    report: Report,
    filter: Filter,
    /// Places in the order of their combo box.
    places: Vec<Place>,
    kinds: Vec<usize>,
    rows: Vec<usize>,
    checked: HashSet<usize>,
    selected: Option<usize>,
    pictures: Pictures,
    zoom: bool,
    layout: DialogFrame,
    filling: bool,
    goal: Option<Goal>,
}

static ANCHORS: [DialogAnchor; 20] = {
    const fn at(id: i32, flags: i32) -> DialogAnchor {
        DialogAnchor { id, flags }
    }
    [
        at(13, GROW_X),
        at(14, GROW_X | GROW_Y),
        at(15, MOVE_X | GROW_Y),
        at(16, MOVE_X),
        at(17, MOVE_X | MOVE_Y),
        at(18, MOVE_X | MOVE_Y),
        at(19, GROW_X | MOVE_Y),
        at(20, GROW_X | MOVE_Y),
        at(21, MOVE_Y),
        at(22, MOVE_Y),
        at(23, MOVE_Y),
        at(24, MOVE_Y),
        at(25, MOVE_Y),
        at(26, MOVE_Y),
        at(27, MOVE_Y),
        at(28, MOVE_Y),
        at(29, MOVE_X | MOVE_Y),
        at(31, MOVE_X),
        at(1, MOVE_X | MOVE_Y),
        at(2, MOVE_X | MOVE_Y),
    ]
};

fn library<'a>() -> PlanRef<'a> {
    // SAFETY: the catalog is loaded once and stays for the program's life.
    unsafe { PlanRef::from_raw(scene_library().data) }
}

/// Compare the older with the newer drawing. Lengths read in the units of
/// the open one.
fn compared(docs: &[json::Owned; 2], open: usize) -> Report {
    let open = docs[open].view();
    let sum = sum_openings(unsafe { PlanRef::from_raw(app().prefs.get()) });
    let [old, new] = docs
        .each_ref()
        .map(|d| words::Version::new(library(), d.view(), sum));
    let metric = plan_units(open) >= MM;
    changes::compare(&old, &new, LengthFormat::of(open), metric)
}

impl Viewer {
    /// Which version of a change belongs to the open drawing.
    fn open_side(&self) -> usize {
        usize::from(!self.swapped)
    }

    /// The floor or sheet that shows a change. Site items have no floor of
    /// their own, so the first floor shows them.
    fn shown_at(&self, c: &Change) -> Option<Place> {
        match c.place {
            Place::Project
                if c.boxes.iter().any(Option::is_some) && c.group.as_c_str() != c"items" =>
            {
                (!self.report.floors.is_empty()).then_some(Place::Floor(0))
            }
            Place::Project => None,
            place => Some(place),
        }
    }

    unsafe fn recompare(&mut self, w: DialogWindow<'_>) {
        let _wait = unsafe { WaitCursor::enter() };
        self.report = compared(&self.pictures.drawings, self.open_side());
        self.checked.clear();
        self.selected = None;
        self.filter.place = None;
        self.filter.kind = None;
        self.fill_filters(w);
        unsafe { self.refill(w) };
    }

    fn fill_filters(&mut self, w: DialogWindow<'_>) {
        let marks = ["All changes", "Added", "Changed", "Removed"].map(wide);
        let index = self
            .filter
            .mark
            .and_then(|m| MARKS.iter().position(|&x| x == m));
        w.combo(
            10,
            marks.iter().map(Vec::as_slice),
            index.map_or(0, |i| i as i32 + 1),
        );
        self.kinds = (0..KINDS.len())
            .filter(|&k| self.report.changes.iter().any(|c| c.kind == k))
            .collect();
        let mut names = vec![wide("All types")];
        names.extend(self.kinds.iter().map(|&k| {
            let count = self.report.changes.iter().filter(|c| c.kind == k).count();
            wide(&format!("{} ({count})", KINDS[k]))
        }));
        w.combo(11, names.iter().map(Vec::as_slice), 0);
        self.places = (0..self.report.floors.len()).map(Place::Floor).collect();
        self.places
            .extend((0..self.report.sheets.len()).map(Place::Sheet));
        self.places.push(Place::Project);
        let mut names = vec![wide("All floors and pages")];
        names.extend(self.places.iter().map(|&p| {
            let count = self.report.changes.iter().filter(|c| c.place == p).count();
            wide(&format!("{} ({count})", place_name(&self.report, p)))
        }));
        w.combo(12, names.iter().map(Vec::as_slice), 0);
    }

    unsafe fn refill(&mut self, w: DialogWindow<'_>) {
        self.rows = (0..self.report.changes.len())
            .filter(|&i| self.filter.passes(&self.report, &self.report.changes[i]))
            .collect();
        // SAFETY: resource 315 owns this standard list view.
        let Some(list) = (unsafe { ReportList::attach(w, 14) }) else {
            return;
        };
        self.filling = true;
        let redraw = list.refill();
        for (row, &i) in self.rows.iter().enumerate() {
            let cells =
                cells(&self.report, i).map(|s| wide(&s.chars().take(250).collect::<String>()));
            list.insert(cells.each_ref().map(Vec::as_slice), i as i64);
            if self.checked.contains(&i) {
                list.check_row(row as i32, true);
            }
        }
        std::mem::drop(redraw);
        let at = self
            .selected
            .and_then(|s| self.rows.iter().position(|&i| i == s))
            .unwrap_or(0);
        self.selected = self.rows.get(at).copied();
        if !self.rows.is_empty() {
            list.select(at as i32);
        }
        self.filling = false;
        unsafe { self.show_selection(w) };
    }

    unsafe fn show_selection(&mut self, w: DialogWindow<'_>) {
        let change = self.selected.map(|i| &self.report.changes[i]);
        let place = change
            .and_then(|c| self.shown_at(c))
            .or(self.filter.place.filter(|p| *p != Place::Project))
            .or(self.pictures.place())
            .or((!self.report.floors.is_empty()).then_some(Place::Floor(0)));
        let page =
            place.and_then(|p| picture::page_of(p, &self.report.floors, &self.report.sheets));
        if place != self.pictures.place() {
            let _wait = unsafe { WaitCursor::enter() };
            // SAFETY: the dialog holds no borrow of the open drawing.
            unsafe { self.pictures.show(place, page) };
        }
        // Show where a moved item was as well as where it is now.
        let area = change.and_then(|c| match c.boxes {
            [Some((a, b)), Some((c, d))] => {
                Some((v(a.x.min(c.x), a.y.min(c.y)), v(b.x.max(d.x), b.y.max(d.y))))
            }
            [old, new] => new.or(old),
        });
        match (area, self.zoom, w.child_client(15)) {
            (Some(area), true, Some(r)) => {
                if let Some((_, pane, _)) = self.pictures.pane_at(v(0., 0.), r) {
                    self.pictures.focus(area, pane);
                }
            }
            (_, true, _) => self.pictures.whole(),
            _ => {}
        }
        let details = change.map_or_else(
            || "Select a change to see it in the picture.".to_owned(),
            |c| {
                let mut lines = vec![format!(
                    "{} {}: {}",
                    picture::sign(c.mark),
                    mark_name(c.mark),
                    c.name
                )];
                lines.push(format!(
                    "{}, {}",
                    KINDS[c.kind],
                    place_name(&self.report, c.place)
                ));
                lines.extend(c.words.split("; ").map(str::to_owned));
                if c.by_shape {
                    lines.push(
                        "Matched by shape or name. It has a new ID in the newer version."
                            .to_owned(),
                    );
                }
                lines.join("\r\n")
            },
        );
        w.child_text(18, &wide(&details));
        self.show_status(w);
        w.invalidate_child(15);
    }

    fn show_status(&self, w: DialogWindow<'_>) {
        let r = &self.report;
        w.child_text(19, &wide(&summary(r)));
        let line = if r.unrelated {
            "Almost nothing is the same in these drawings. They may be of different houses.".to_owned()
        } else {
            let checked = self.checked.len();
            let mut line = format!("Compared with: {}.", self.other);
            if checked > 0 {
                line = format!("{} checked. {line}", count_text(checked, "change"));
            }
            if r.by_shape > 0 {
                line.push_str(&format!(
                    " {} matched by shape or name.",
                    count_text(r.by_shape, "item")
                ));
            }
            line
        };
        w.child_text(20, &wide(&line));
        let any = !self.rows.is_empty();
        for id in [22, 23, 24, 25] {
            w.enable_child(id, any);
        }
        w.enable_child(1, self.goal_of(self.selected).is_some());
        w.enable_child(27, !self.areas().is_empty());
    }

    /// Changes to act on: the checked ones, or else the selected one.
    fn chosen(&self) -> Vec<usize> {
        if self.checked.is_empty() {
            return self.selected.into_iter().collect();
        }
        let mut list: Vec<_> = self.checked.iter().copied().collect();
        list.sort_unstable();
        list
    }

    /// The floor or page of the open drawing that a change is on.
    fn page_id(&self, place: Place) -> Option<&CStr> {
        let page = picture::page_of(place, &self.report.floors, &self.report.sheets)?;
        page.ids[self.open_side()].as_deref()
    }

    fn areas(&self) -> Vec<Area> {
        let open = self.open_side();
        let area = |i: usize| {
            let c = &self.report.changes[i];
            let place = self.shown_at(c)?;
            let (lo, hi) = c.boxes[open].or(c.boxes[1 - open])?;
            Some(Area {
                sheet: matches!(place, Place::Sheet(_)),
                id: self.page_id(place)?.to_owned(),
                lo,
                hi,
            })
        };
        self.chosen().into_iter().filter_map(area).collect()
    }

    fn goal_of(&self, index: Option<usize>) -> Option<Goal> {
        let c = &self.report.changes[index?];
        let place = self.shown_at(c)?;
        let open = self.open_side();
        Some(Goal {
            place,
            page: self.page_id(place)?.to_owned(),
            group: c.group.clone(),
            id: c.ids[open].clone(),
            area: c.boxes[open].or(c.boxes[1 - open]),
        })
    }

    fn spots(&self) -> Vec<Spot> {
        let place = self.pictures.place();
        let rows = self.rows.iter().copied();
        rows.filter(|&i| {
            let c = &self.report.changes[i];
            place.is_some() && self.shown_at(c) == place
        })
        .map(|i| {
            let c = &self.report.changes[i];
            Spot {
                number: i + 1,
                mark: c.mark,
                boxes: c.boxes,
                selected: self.selected == Some(i),
            }
        })
        .collect()
    }

    /// Select the change under the pointer, or move there while zoomed in.
    unsafe fn click(&mut self, w: DialogWindow<'_>) {
        let Some((at, r)) = cursor_in(w, 15) else {
            return;
        };
        let Some((at, pane, side)) = self.pictures.pane_at(at, r) else {
            return;
        };
        let Some(point) = self.pictures.point_at(at, pane) else {
            return;
        };
        let reach = 5. / self.pictures.scale(pane).max(1e-9);
        let hit = self
            .spots()
            .into_iter()
            .filter_map(|s| {
                let (lo, hi) = match side {
                    Some(side) => s.boxes[side],
                    None => s.boxes[1].or(s.boxes[0]),
                }?;
                let inside = point.x >= lo.x - reach
                    && point.x <= hi.x + reach
                    && point.y >= lo.y - reach
                    && point.y <= hi.y + reach;
                inside.then(|| ((hi.x - lo.x) * (hi.y - lo.y), s.number - 1))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, index)) = hit {
            let row = self.rows.iter().position(|&i| i == index);
            // SAFETY: resource 315 owns this standard list view.
            if let (Some(row), Some(list)) = (row, unsafe { ReportList::attach(w, 14) }) {
                // Stay at this zoom. The change is already in view.
                let zoom = std::mem::replace(&mut self.zoom, false);
                self.selected = Some(index);
                self.filling = true;
                list.select(row as i32);
                self.filling = false;
                unsafe { self.show_selection(w) };
                self.zoom = zoom;
            }
        } else if self.pictures.camera.zoom > 1. {
            let k = self.pictures.scale(pane);
            self.pictures.camera.center = self.pictures.camera.from_view(at, k, pane);
            w.invalidate_child(15);
        }
    }

    unsafe fn add_clouds(&mut self, w: DialogWindow<'_>) {
        let areas = clouds::merged(self.areas());
        let (mut fields, mut form) = {
            let drawing = unsafe { PlanRef::from_raw(plan()) };
            clouds::form(drawing)
        };
        let options = Inspector {
            owner: w.handle,
            ..Inspector::default()
        };
        if !unsafe { fields.edit_using(wide_str!("Add Revision Clouds"), &mut form, options) } {
            return;
        }
        // The form can take a while. The drawing must still be the same one.
        if !unsafe { self.mark.current() } {
            unsafe { tell("The drawing changed. Compare it again.") };
            return w.end_with(2);
        }
        let draft = {
            let drawing = unsafe { PlanRef::from_raw(plan()) };
            clouds::prepare(library(), drawing, &areas, form.view())
        };
        let draft = match draft {
            Ok(draft) => draft,
            Err(message) => return unsafe { tell(&message) },
        };
        let before = app().doc.get();
        if !clouds::install(library(), unsafe { PlanEdit::from_raw(plan()) }, draft) {
            return unsafe { tell("The pages could not be updated. The drawing was not changed.") };
        }
        app().action.set(fixed_text(c"Add Revision Clouds"));
        unsafe { changed(true) };
        let after = app().doc.get();
        let saved = after.instance == before.instance
            && after.revision != before.revision
            && after.edit_error.is_null();
        let mark = unsafe { PropertyMark::capture() };
        let (true, Some(mark)) = (saved, mark) else {
            return w.end_with(2);
        };
        self.mark = mark;
        self.checked.clear();
        unsafe { self.refill(w) };
        let line = format!("Added {}.", count_text(areas.len(), "revision cloud"));
        w.child_text(20, &wide(&line));
    }

    unsafe fn export(&mut self, w: DialogWindow<'_>) {
        let extension: Vec<_> = ".csv".encode_utf16().collect();
        let current = DrawingPath::current(&app());
        let name = export_name(&current, c"", c"Changes", &extension).unwrap_or_default();
        let filter = "Spreadsheet (*.csv)\0*.csv\0";
        let Some(target) = (unsafe { choose_file(name.units(), true, "csv", filter) }) else {
            return;
        };
        let saved = csv(&self.report, &self.rows).is_some_and(|bytes| {
            StagedFile::create(&target).is_some_and(|file| file.write_all(&bytes))
        });
        if saved {
            let line = format!("Exported {}.", count_text(self.rows.len(), "listed change"));
            w.child_text(20, &wide(&line));
        } else {
            unsafe {
                tell("Could not save the list of changes. Check that the file is not open and the folder is writable.")
            };
        }
    }

    unsafe fn copy(&mut self, w: DialogWindow<'_>) {
        let text = cstring(&copied(&self.report, &self.rows));
        let block = gdi::ClipboardBlock::text(&text);
        let done = block.is_some_and(|block| unsafe { block.give_to(w.handle) });
        let line = if done {
            format!("Copied {}.", count_text(self.rows.len(), "listed change"))
        } else {
            "The list could not be copied. Try again.".to_owned()
        };
        w.child_text(20, &wide(&line));
    }

    unsafe fn print(&mut self, w: DialogWindow<'_>) {
        let mut lines = json::Owned::empty_array();
        for &row in &self.rows {
            let mut line = json::Owned::empty_array();
            for cell in cells(&self.report, row) {
                line.edit().append_owned(json::Owned::text(&cstring(&cell)));
            }
            lines.edit().append_owned(line);
        }
        unsafe {
            crate::table::print_rows(
                w.handle,
                wide_str!("Drawing Changes"),
                &HEADINGS,
                lines.view(),
                PlanRef::empty(),
            )
        };
    }

    /// Draw a rough picture now and the exact one once input stops.
    fn hurry(&mut self, w: DialogWindow<'_>) {
        // SAFETY: this only looks up the live dialog's state.
        self.pictures.hurried =
            unsafe { IsWindowVisible(w.handle) } != 0 && w.restart_timer(DRAW_TIMER, 120);
        w.invalidate_child(15);
    }

    /// # Safety
    /// Resource 315 dispatches its own messages to this handler.
    unsafe fn message(&mut self, w: DialogWindow<'_>, msg: u32, wp: u64, lp: i64) -> i64 {
        if !w.is_live() {
            return 0;
        }
        match msg {
            272 => {
                self.layout = unsafe { dialog_layout(w.handle, &ANCHORS) };
                // SAFETY: resource 315 owns this standard list view.
                let Some(list) = (unsafe { ReportList::attach(w, 14) }) else {
                    w.end_with(2);
                    return 0;
                };
                list.single_selection(true);
                list.checked_columns(
                    [
                        wide_str!("No."),
                        wide_str!("Change"),
                        wide_str!("Type"),
                        wide_str!("Item"),
                        wide_str!("Where"),
                        wide_str!("What Changed"),
                    ],
                    [32, 44, 74, 74, 58, 108],
                    &[],
                );
                w.edit_limit(13, 100);
                unsafe { w.edit_cue(13, wide_str!("Search changes")) };
                let views = VIEWS.map(wide);
                let view = Mode::ALL
                    .iter()
                    .position(|&m| m == self.pictures.mode)
                    .unwrap_or(0);
                w.combo(16, views.iter().map(Vec::as_slice), view as i32);
                w.check(26, self.swapped);
                w.check(28, self.zoom);
                self.fill_filters(w);
                unsafe { self.refill(w) };
                list.focus();
                0
            }
            5 | 36 => {
                let done = unsafe { resize_dialog(w.handle, self.layout, msg, wp, lp) };
                if msg == 5 {
                    self.hurry(w);
                }
                i64::from(done)
            }
            43 if wp == 15 || wp == 17 => {
                let Some(item) = (unsafe { w.draw_item(wp, lp) }) else {
                    return 0;
                };
                if wp == 17 {
                    // SAFETY: the control is live and answers with its font.
                    let font = unsafe { SendMessageW(item.hwndItem, 49, 0, 0) };
                    buffered(item.hDC, item.rcItem, |dc, r| picture::legend(dc, r, font));
                } else {
                    let spots = self.spots();
                    let open = "Open drawing";
                    let names = if self.swapped {
                        [open, &self.other]
                    } else {
                        [&self.other, open]
                    };
                    let pictures = &mut self.pictures;
                    buffered(item.hDC, item.rcItem, |dc, r| {
                        let empty = "There is nothing to show on this floor or page.";
                        // SAFETY: painting runs with no edit in progress.
                        unsafe { pictures.paint(dc, r, &spots, names, empty) }
                    });
                }
                1
            }
            78 => {
                // SAFETY: the notification belongs to this dialog's list.
                let list = unsafe { ReportList::attach(w, 14) };
                let Some((list, event)) = list.and_then(|l| Some((l, unsafe { l.event(wp, lp) }?)))
                else {
                    return 0;
                };
                match event {
                    ReportEvent::Changed if !self.filling => {
                        // SAFETY: the sender and the notification were checked.
                        if let Some((row, _, Some(on))) = unsafe { list.state_change(lp) } {
                            if let Some(&index) = self.rows.get(row as usize) {
                                if on {
                                    self.checked.insert(index);
                                } else {
                                    self.checked.remove(&index);
                                }
                                self.show_status(w);
                            }
                        }
                        let index = list
                            .selected()
                            .and_then(|i| self.rows.get(i as usize))
                            .copied();
                        if index.is_some() && index != self.selected {
                            self.selected = index;
                            unsafe { self.show_selection(w) };
                        }
                    }
                    ReportEvent::Click { twice: true, .. } => self.go_to(w),
                    _ => {}
                }
                0
            }
            275 => {
                w.stop_timer(DRAW_TIMER);
                self.pictures.hurried = false;
                w.invalidate_child(15);
                1
            }
            522 => {
                let (Some((at, r)), Some(size)) = (cursor_in(w, 15), self.pictures.size()) else {
                    return 0;
                };
                if let Some((at, pane, _)) = self.pictures.pane_at(at, r) {
                    self.pictures
                        .camera
                        .zoom_at(at, size, pane, wheel_factor(wp));
                    self.hurry(w);
                }
                1
            }
            273 => unsafe { self.command(w, wp as u16, (wp >> 16) as u16) },
            _ => 0,
        }
    }

    fn go_to(&mut self, w: DialogWindow<'_>) {
        self.goal = self.goal_of(self.selected);
        if self.goal.is_some() {
            w.end_with(1);
        }
    }

    unsafe fn command(&mut self, w: DialogWindow<'_>, id: u16, code: u16) -> i64 {
        let picked = |id: i32| w.combo_index(id).unwrap_or(0).max(0) as usize;
        match (id, code) {
            (2, _) => w.end_with(2),
            (1, _) => self.go_to(w),
            // The combo boxes and the search box narrow the list.
            (10, 1) => {
                self.filter.mark = picked(10)
                    .checked_sub(1)
                    .and_then(|i| MARKS.get(i))
                    .copied();
                unsafe { self.refill(w) };
            }
            (11, 1) => {
                self.filter.kind = picked(11)
                    .checked_sub(1)
                    .and_then(|i| self.kinds.get(i))
                    .copied();
                unsafe { self.refill(w) };
            }
            (12, 1) => {
                self.filter.place = picked(12)
                    .checked_sub(1)
                    .and_then(|i| self.places.get(i))
                    .copied();
                unsafe { self.refill(w) };
            }
            (13, 768) => {
                let mut buffer = [0; 128];
                let words = w.read_child(13, &mut buffer).unwrap_or_default();
                self.filter.search = String::from_utf16_lossy(words);
                unsafe { self.refill(w) };
            }
            (16, 1) => {
                self.pictures.mode = Mode::ALL.get(picked(16)).copied().unwrap_or_default();
                w.invalidate_child(15);
            }
            (15, 0) => unsafe { self.click(w) },
            (21, 0) => w.end_with(COMPARE_AGAIN),
            (22, 0) => {
                let all = self.rows.iter().all(|i| self.checked.contains(i));
                for i in &self.rows {
                    if all {
                        self.checked.remove(i);
                    } else {
                        self.checked.insert(*i);
                    }
                }
                unsafe { self.refill(w) };
            }
            (23, 0) => unsafe { self.export(w) },
            (24, 0) => unsafe { self.copy(w) },
            (25, 0) => unsafe { self.print(w) },
            (26, 0) => {
                self.swapped = w.checked(26);
                self.pictures.swap();
                // Floors can be in another order now, so start over.
                unsafe { self.pictures.show(None, None) };
                unsafe { self.recompare(w) };
            }
            (27, 0) => unsafe { self.add_clouds(w) },
            (28, 0) => {
                self.zoom = w.checked(28);
                unsafe { self.show_selection(w) };
            }
            (29, 0) => {
                self.pictures.whole();
                w.invalidate_child(15);
            }
            _ => return 0,
        }
        1
    }
}

/// Open the floor or page, select the item if it is there, and center it.
unsafe fn visit(goal: &Goal) {
    if matches!(goal.place, Place::Sheet(_)) {
        if unsafe { open_sheet_key(&goal.page) } {
            if let Some((a, b)) = goal.area {
                unsafe { center_sheet(a, b) };
            }
        }
        return;
    }
    let area = goal.area.or_else(|| {
        // A floor as a whole: fit the walls on it.
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        let mut b = Bounds::default();
        for wall in drawing
            .field(c"walls")
            .children()
            .filter(|w| w.is(c"levelId", &goal.page))
        {
            grow(&mut b, wall.point(c"a"));
            grow(&mut b, wall.point(c"b"));
        }
        b.valid.then_some((b.lo, b.hi))
    });
    let (lo, hi) = area.unwrap_or_default();
    if !unsafe { show_area(&goal.page, lo, hi) } || goal.id.is_empty() {
        return;
    }
    let row = {
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        let list = drawing.property(&goal.group);
        let row = list.find_id(&goal.id);
        let free = goal.group.as_c_str() != c"levels" && !row.is_null();
        (free && !group_locked(library(), drawing, &goal.group, row))
            .then(|| row.as_ptr().cast_mut())
    };
    if let Some(row) = row {
        unsafe {
            select_one(row);
            redraw();
            update_ui();
        }
    }
}

/// # Safety
/// Run as a desktop command on the editor thread, with a live drawing and
/// no outstanding borrows of it.
pub(crate) unsafe fn show() {
    if !on_editor_thread() || unsafe { plan() }.is_null() {
        return;
    }
    loop {
        let Some(mark) = (unsafe { PropertyMark::capture() }) else {
            return;
        };
        let owner = app().main.get();
        let Some(other) = (unsafe { choose_other(owner) }) else {
            return;
        };
        if !unsafe { mark.current() } {
            return unsafe { tell("The drawing changed. Compare it again.") };
        }
        let wait = unsafe { WaitCursor::enter() };
        let open = unsafe { PlanRef::from_raw(plan()) }.duplicate();
        // SAFETY: the copy has no other owner.
        let Some(open) = open.and_then(|d| unsafe { normalized(d) }) else {
            return unsafe { tell("There is not enough memory to compare these drawings.") };
        };
        let docs = [other.drawing, open];
        let (mode, zoom) = CHOICES.get();
        let viewer = Viewer {
            report: compared(&docs, 1),
            mark,
            other: other.name,
            swapped: false,
            filter: Filter::default(),
            places: vec![],
            kinds: vec![],
            rows: vec![],
            checked: HashSet::new(),
            selected: None,
            pictures: Pictures::new(docs, mode),
            zoom,
            layout: DialogFrame::default(),
            filling: false,
            goal: None,
        };
        std::mem::drop(wait);
        // SAFETY: the viewer owns its data. Resource 315 matches the handler.
        let (code, viewer) = unsafe { run_form(owner, 315, viewer, Viewer::message) };
        CHOICES.set((viewer.pictures.mode, viewer.zoom));
        if code != COMPARE_AGAIN {
            if let Some(goal) = &viewer.goal {
                unsafe { visit(goal) };
            }
            return;
        }
    }
}

#[cfg(test)]
mod tests;
