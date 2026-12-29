//! Shows both sides of each item before anything is changed, and the older
//! versions of one item.
use super::*;

pub(super) struct Entry {
    pub(super) name: CString,
    pub(super) kind: Kind,
    pub(super) status: &'static str,
    pub(super) before: Option<json::Owned>,
    pub(super) after: json::Owned,
    /// None until the user decides.
    pub(super) choice: Option<Choice>,
    /// Whether both versions can be kept.
    pub(super) both: bool,
}

/// Words for the two sides.
#[derive(Clone, Copy)]
pub(super) struct Panes {
    title: &'static str,
    before: &'static str,
    after: &'static str,
    take: &'static str,
    keep: &'static str,
    /// Shown as the choice in the list.
    taken: &'static str,
    kept: &'static str,
}

impl Panes {
    pub(super) const PROJECT: Self = Self {
        title: "Review Office Standards",
        before: "In this project",
        after: "In the office library",
        take: "Use &Office",
        keep: "Keep &Project",
        taken: "Use office",
        kept: "Keep project",
    };
    pub(super) const IMPORT: Self = Self {
        title: "Review Imported Macros",
        before: "In the office library",
        after: "In the imported file",
        take: "Use &Imported",
        keep: "&Keep Library",
        taken: "Use imported",
        kept: "Keep library",
    };

    fn choice(&self, choice: Option<Choice>) -> &'static str {
        match choice {
            None => "Choose",
            Some(Choice::Office) => self.taken,
            Some(Choice::Project) => self.kept,
            Some(Choice::Both) => "Keep both",
        }
    }
}

fn stock<'a>() -> PlanRef<'a> {
    // SAFETY: the catalog stays loaded while the modal dialog is open.
    unsafe { PlanRef::from_raw(scene_library().data) }
}

fn page(lines: &[String]) -> Vec<u16> {
    wide_text(&lines.join("\r\n"))
}

/// Draw a detail, or show words for anything else.
fn show_side(w: DialogWindow<'_>, picture: i32, words: i32, kind: Kind, side: Option<PlanRef<'_>>) {
    if kind == Kind::Detail && side.is_some() {
        w.hide_child(words);
        w.show_child(picture);
        w.invalidate_child(picture);
        return;
    }
    w.hide_child(picture);
    w.show_child(words);
    let lines = side.map(|side| describe::describe(stock(), kind, side));
    w.child_text(words, &page(&lines.unwrap_or_else(|| vec!["Not there yet.".into()])));
}

/// # Safety
/// The message is a WM_DRAWITEM of this dialog.
unsafe fn draw_side(w: DialogWindow<'_>, wp: u64, lp: i64, side: Option<PlanRef<'_>>) -> i64 {
    let Some(item) = (unsafe { w.draw_item(wp, lp) }) else {
        return 0;
    };
    let pack = side.unwrap_or(PlanRef::empty());
    // Only a checked pack is safe to draw.
    let pack = if checked_pack(pack) { pack } else { PlanRef::empty() };
    unsafe { preview_detail(item.hDC, item.rcItem, pack, definition(pack)) };
    1
}

struct Review {
    entries: Vec<Entry>,
    panes: Panes,
    shown: usize,
}

/// Ask for a choice for every entry. None if the user cancels.
///
/// # Safety
/// The owner is a live dialog of the editor thread.
pub(super) unsafe fn review(
    owner: *mut c_void,
    entries: Vec<Entry>,
    panes: Panes,
) -> Option<Vec<Choice>> {
    let state = Review {
        entries,
        panes,
        shown: 0,
    };
    // SAFETY: resource 326 belongs to this handler.
    let (result, state) = unsafe { run_form(owner, 326, state, Review::message) };
    let choices = state.entries.iter().map(|entry| entry.choice);
    (result == 1).then(|| choices.collect())?
}

impl Review {
    fn side(&self, after: bool) -> Option<PlanRef<'_>> {
        let entry = self.entries.get(self.shown)?;
        if after {
            return Some(entry.after.view());
        }
        entry.before.as_ref().map(json::Owned::view)
    }

    fn show(&mut self, w: DialogWindow<'_>, index: usize) {
        self.shown = index;
        let Some(entry) = self.entries.get(index) else {
            return;
        };
        let (before, after) = (self.side(false), self.side(true));
        show_side(w, 10, 22, entry.kind, before);
        show_side(w, 11, 23, entry.kind, after);
        let lines = match (before, after) {
            (None, _) => vec!["This item will be added.".to_owned()],
            (Some(before), Some(after)) => {
                let words = |side| describe::describe(stock(), entry.kind, side);
                let mut lines = describe::differences(&words(before), &words(after));
                if lines.is_empty() && meaning(stock(), entry.kind, before) == meaning(stock(), entry.kind, after) {
                    lines.push("Both sides are the same.".into());
                } else if lines.is_empty() {
                    lines.push("The lines, pictures or finishes are different.".into());
                }
                lines
            }
            _ => vec![],
        };
        w.child_text(14, &page(&lines));
    }

    fn show_choices(&self, w: DialogWindow<'_>, list: ReportList<'_>) {
        let open = self.entries.iter().filter(|entry| entry.choice.is_none()).count();
        w.enable_child(1, open == 0);
        let chosen: Vec<_> =
            list.selections().filter_map(|i| self.entries.get(i as usize)).collect();
        w.enable_child(15, !chosen.is_empty());
        w.enable_child(16, chosen.iter().any(|entry| entry.before.is_some()));
        w.enable_child(17, chosen.iter().any(|entry| entry.both));
        let text = match open {
            0 => "Apply uses the choices in the list.".to_owned(),
            1 => "1 item still needs a choice.".to_owned(),
            _ => format!("{open} items still need a choice."),
        };
        w.child_text(19, &wide_text(&text));
    }

    fn choose(&mut self, list: ReportList<'_>, choice: Choice) {
        let chosen: Vec<_> = list.selections().collect();
        for row in chosen {
            let Some(entry) = self.entries.get_mut(row as usize) else {
                continue;
            };
            let allowed = match choice {
                Choice::Office => true,
                Choice::Project => entry.before.is_some(),
                Choice::Both => entry.both,
            };
            if allowed {
                entry.choice = Some(choice);
                list.set_cell(row, 3, &wide_text(self.panes.choice(entry.choice)));
            }
        }
    }

    /// # Safety
    /// Resource 326 dispatches its own messages to this handler.
    unsafe fn message(&mut self, w: DialogWindow<'_>, msg: u32, wp: u64, lp: i64) -> i64 {
        if !w.is_live() {
            return 0;
        }
        if msg == 43 {
            return match wp {
                10 | 11 => unsafe { draw_side(w, wp, lp, self.side(wp == 11)) },
                _ => 0,
            };
        }
        // SAFETY: resource 326 owns this standard list view.
        let Some(list) = (unsafe { ReportList::attach(w, 12) }) else {
            return 0;
        };
        match msg {
            272 => {
                list.configure();
                list.fixed_columns(
                    [
                        wide_str!("Item"),
                        wide_str!("Type"),
                        wide_str!("Status"),
                        wide_str!("Choice"),
                    ],
                    [112, 66, 72, 56],
                    &[],
                );
                w.title(&wide_text(self.panes.title));
                for (id, text) in [
                    (20, self.panes.before),
                    (21, self.panes.after),
                    (15, self.panes.take),
                    (16, self.panes.keep),
                ] {
                    w.child_text(id, &wide_text(text));
                }
                for (i, entry) in self.entries.iter().enumerate() {
                    let cells = [
                        &string(&entry.name),
                        entry.kind.label(),
                        entry.status,
                        self.panes.choice(entry.choice),
                    ]
                    .map(wide_text);
                    list.insert(cells.each_ref().map(Vec::as_slice), i as i64);
                }
                // Start with the first item that needs an answer.
                let first = self.entries.iter().position(|entry| entry.choice.is_none());
                let first = first.unwrap_or(0);
                list.select(first as i32);
                self.show(w, first);
                self.show_choices(w, list);
                list.focus();
                0
            }
            78 => {
                // SAFETY: the list names the kind of its own notification.
                if let Some(ReportEvent::Changed) = unsafe { list.event(wp, lp) } {
                    w.restart_timer(SELECTION, 20);
                }
                0
            }
            275 if wp == SELECTION => {
                w.stop_timer(SELECTION);
                let focus = list.focused().filter(|row| list.selections().any(|i| i == *row));
                if let Some(row) = focus.or_else(|| list.selected()) {
                    if row as usize != self.shown {
                        self.show(w, row as usize);
                    }
                }
                self.show_choices(w, list);
                1
            }
            273 => {
                match wp as u16 {
                    1 if self.entries.iter().all(|entry| entry.choice.is_some()) => w.end_with(1),
                    2 => w.end_with(2),
                    15 => self.choose(list, Choice::Office),
                    16 => self.choose(list, Choice::Project),
                    17 => self.choose(list, Choice::Both),
                    18 => {
                        list.mark_all(true);
                        list.focus();
                    }
                    _ => return 0,
                }
                if w.is_live() {
                    self.show_choices(w, list);
                }
                1
            }
            _ => 0,
        }
    }
}

/// One saved version of an item.
struct Version {
    number: f64,
    date: String,
    note: String,
    content: json::Owned,
    usable: bool,
}

pub(super) struct History {
    name: CString,
    kind: Kind,
    versions: Vec<Version>,
    shown: usize,
}

impl History {
    /// Returns whether to restore, and the chosen version number.
    ///
    /// # Safety
    /// The owner is a live dialog of the editor thread.
    pub(super) unsafe fn run(
        owner: *mut c_void,
        item: PlanRef<'_>,
        kind: Kind,
    ) -> Option<(bool, f64)> {
        let versions = (std::iter::once(item).chain(Library::older(item)))
            .filter_map(|row| {
                let content = row.field(c"content").duplicate()?;
                let usable = unusable(kind, row.text(c"name"), content.view()).is_none();
                Some(Version {
                    number: row.num(c"version"),
                    date: date_text(row.text(c"date")),
                    note: string(row.text(c"note")),
                    content,
                    usable,
                })
            })
            .collect();
        let state = Self {
            name: item.text(c"name").to_owned(),
            kind,
            versions,
            shown: 0,
        };
        // SAFETY: resource 328 belongs to this handler.
        let (result, state) = unsafe { run_form(owner, 328, state, Self::message) };
        let version = state.versions.get(state.shown)?.number;
        match result {
            1 => Some((false, version)),
            3 => Some((true, version)),
            _ => None,
        }
    }

    fn show(&mut self, w: DialogWindow<'_>, index: usize) {
        let Some(version) = self.versions.get(index) else {
            return;
        };
        self.shown = index;
        show_side(w, 11, 23, self.kind, Some(version.content.view()));
        let words = |row: &Version| describe::describe(stock(), self.kind, row.content.view());
        let lines = if index == 0 {
            vec!["This is the current version.".to_owned()]
        } else {
            let mut lines = describe::differences(&words(version), &words(&self.versions[0]));
            lines.insert(0, "Changes since this version:".into());
            lines
        };
        w.child_text(14, &page(&lines));
        w.enable_child(15, index > 0);
        w.enable_child(1, version.usable);
    }

    /// # Safety
    /// Resource 328 dispatches its own messages to this handler.
    unsafe fn message(&mut self, w: DialogWindow<'_>, msg: u32, wp: u64, lp: i64) -> i64 {
        if !w.is_live() {
            return 0;
        }
        if msg == 43 {
            let side = self.versions.get(self.shown).map(|row| row.content.view());
            return if wp == 11 { unsafe { draw_side(w, wp, lp, side) } } else { 0 };
        }
        // SAFETY: resource 328 owns this standard list view.
        let Some(list) = (unsafe { ReportList::attach(w, 10) }) else {
            return 0;
        };
        match msg {
            272 => {
                list.configure();
                list.single_selection(true);
                list.fixed_columns(
                    [wide_str!("Version"), wide_str!("Date"), wide_str!("Change Note")],
                    [36, 52, 140],
                    &[0],
                );
                let title = format!("{}: {}", self.kind.label(), string(&self.name));
                w.child_text(20, &wide_text(&title));
                for (i, row) in self.versions.iter().enumerate() {
                    let cells = [&version_text(row.number), &row.date, &row.note]
                        .map(|text| wide_text(text));
                    list.insert(cells.each_ref().map(Vec::as_slice), i as i64);
                }
                list.select(0);
                self.show(w, 0);
                list.focus();
                0
            }
            78 => {
                // SAFETY: the list names the kind of its own notification.
                if let Some(ReportEvent::Changed) = unsafe { list.event(wp, lp) } {
                    if let Some(row) = list.selected().filter(|row| *row as usize != self.shown) {
                        self.show(w, row as usize);
                    }
                }
                0
            }
            273 => {
                match wp as u16 {
                    1 | 2 => w.end_with(wp as u16 as i64),
                    15 if self.shown > 0 => w.end_with(3),
                    _ => return 0,
                }
                1
            }
            _ => 0,
        }
    }
}
