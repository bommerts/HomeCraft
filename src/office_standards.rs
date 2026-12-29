//! Office Standards: a library file in a folder of the user's choice that
//! holds templates, details, macros and drawing standards. Projects take
//! items from it, see which ones changed, and choose what to keep.
use crate::*;
use crate::standards::{
    detail_library::{checked_pack, definition, package},
    detail_name, find_macro, hash_bytes, macro_list, owned_text, plural, publish, references, tell,
    transferable_macro, usable_detail, wide_text, Fingerprint, Transfer, HASH_START, MACRO_LIMIT,
};
use std::{
    collections::{HashMap, HashSet},
    ffi::{CStr, CString},
};

mod describe;
mod import;
mod items;
mod library;
mod publishing;
mod review;
mod sync;

use import::Import;
use items::{
    align_names, cleaned, designation, drawing_template, extract, is_title_value, meaning,
    mentions, project_words, put, shared_note, unusable, wall_assembly, Kind, Place, Source,
};
use library::{hash_text, Action, Change, Fault, Library, Refusal, NAME_BYTES, NOTE_BYTES};
use review::{review, Entry, History, Panes};
use sync::{
    apply, compare, link_published, shown_macros, Choice, Pick, Row, Status,
};

const TITLE: &str = "Office Standards";
const EXTENSION: &str = ".hcoffice";
const FILTER: &str = "HomeCraft Office Library (*.hcoffice)\0*.hcoffice\0";

fn string(text: &CStr) -> String {
    text.to_string_lossy().into_owned()
}

fn lower(text: &CStr) -> CString {
    owned_text(string(text).trim().to_lowercase())
}

fn same_name(a: &CStr, b: &CStr) -> bool {
    lower(a) == lower(b)
}

/// The name that has to be unique among items of one kind. Two macros can
/// differ by a capital letter only.
fn name_key(kind: Kind, name: &CStr) -> CString {
    if kind == Kind::Macro { name.to_owned() } else { lower(name) }
}

/// Shorten to a number of bytes without splitting a character.
fn clip_text(text: &CStr, limit: usize) -> CString {
    let text = string(text);
    let mut end = text.len().min(limit);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    owned_text(&text[..end])
}

/// A free name such as "Sill (2)". Macro names cannot hold spaces.
fn numbered(kind: Kind, name: &CStr, n: i32) -> CString {
    let limit = if kind == Kind::Macro { 240 } else { NAME_BYTES - 12 };
    let base = string(&clip_text(name, limit));
    owned_text(match kind {
        Kind::Macro => format!("{base}_{n}"),
        _ => format!("{base} ({n})"),
    })
}

/// # Safety
/// The editor's plan, catalogs and templates must stay unchanged while the
/// result is in use.
unsafe fn live_source<'a>() -> Source<'a> {
    unsafe {
        Source {
            stock: PlanRef::from_raw(scene_library().data),
            catalog: PlanRef::from_raw(app().catalog.get()),
            plan: PlanRef::from_raw(plan()),
            templates: PlanRef::from_raw(app().templates.get()),
        }
    }
}

unsafe fn ask(owner: *mut c_void, text: &str) -> bool {
    let (mut text, mut title) = (wide_text(text), wide_text(TITLE));
    unsafe { native_prompt(owner, text.as_mut_ptr(), title.as_mut_ptr(), 36) == 6 }
}

fn saved_path() -> Option<DrawingPath> {
    // SAFETY: the preferences belong to this thread and one text is copied.
    let text = unsafe { string(PlanRef::from_raw(app().prefs.get()).text(c"officeLibrary")) };
    let units: Vec<u16> = text.encode_utf16().collect();
    (!units.is_empty()).then(|| DrawingPath::new(&units))?
}

fn save_path(path: &DrawingPath) {
    let text = owned_text(String::from_utf16_lossy(path.units()));
    crate::toolbars::workspaces::save_changes(|mut prefs| {
        prefs.set_text(c"officeLibrary", &text);
    });
}

fn date_text(date: &CStr) -> String {
    string(date).chars().take(10).collect()
}

fn version_text(version: f64) -> String {
    if version > 0. { format!("{version}") } else { String::new() }
}

const SELECTION: u64 = 1;

const STATUS_FILTERS: [&str; 5] = [
    "Everything",
    "Needs attention",
    "Not in project",
    "Not in library",
    "In both",
];

fn passes(filter: usize, row: &Row) -> bool {
    use Status::*;
    match filter {
        1 => matches!(row.status, Behind | Changed | Conflict | Review | Damaged),
        2 => row.key.is_none(),
        3 => row.status == ProjectOnly,
        4 => row.key.is_some() && row.item.is_some(),
        _ => true,
    }
}

struct Manager {
    mark: PropertyMark,
    /// Notes that were selected in the drawing when the command started.
    picked: Vec<CString>,
    place: Place,
    path: Option<DrawingPath>,
    library: Option<Library>,
    rows: Vec<Row>,
    shown: Vec<usize>,
    status: usize,
    kind: usize,
    search: String,
    layout: DialogFrame,
}

static ANCHORS: [DialogAnchor; 16] = {
    const fn at(id: i32, flags: i32) -> DialogAnchor {
        DialogAnchor { id, flags }
    }
    [
        at(13, GROW_X),
        at(30, MOVE_X),
        at(31, MOVE_X),
        at(12, GROW_X),
        at(14, GROW_X | GROW_Y),
        at(16, GROW_X | MOVE_Y),
        at(17, GROW_X | MOVE_Y),
        at(18, GROW_X | MOVE_Y),
        at(19, MOVE_Y),
        at(20, MOVE_Y),
        at(21, MOVE_Y),
        at(22, MOVE_Y),
        at(23, MOVE_Y),
        at(24, MOVE_Y),
        at(1, MOVE_X | MOVE_Y),
        at(2, MOVE_X | MOVE_Y),
    ]
};

impl Manager {
    fn message_line(&self, w: DialogWindow<'_>, text: &str) {
        w.child_text(18, &wide_text(text));
    }

    /// Close if the drawing is no longer the one the list was made from.
    unsafe fn current(&self, w: DialogWindow<'_>) -> bool {
        if unsafe { self.mark.current() } {
            return true;
        }
        unsafe { tell("The drawing changed. Open Office Standards again.") };
        w.end_with(2);
        false
    }

    /// Accept the drawing as it is after a change made from here.
    unsafe fn accept(&mut self, w: DialogWindow<'_>) {
        match unsafe { PropertyMark::capture() } {
            Some(mark) => self.mark = mark,
            None => w.end_with(2),
        }
    }

    unsafe fn load(&mut self, w: DialogWindow<'_>) {
        self.library = None;
        let Some(path) = self.path.clone() else {
            unsafe { self.rebuild(w) };
            self.message_line(w, "Open the office library, or make a new one in a shared folder.");
            return;
        };
        let mut loaded = Library::load(&path);
        if matches!(loaded, Err(Fault::Damaged)) && Library::has_copy(&path) {
            let question = "The office library is damaged. Use the copy from before the last save?\n\nThe damaged file is kept beside it.";
            if unsafe { ask(w.handle, question) } {
                loaded = Library::recover(&path);
            }
        }
        let message = loaded.as_ref().err().map(|fault| fault.text());
        self.library = loaded.ok();
        unsafe { self.rebuild(w) };
        if let Some(message) = message {
            self.message_line(w, message);
        }
    }

    unsafe fn rebuild(&mut self, w: DialogWindow<'_>) {
        self.rows = match &self.library {
            Some(library) => compare(unsafe { live_source() }, library, &self.picked),
            None => vec![],
        };
        let path = self.path.as_ref().map(|path| String::from_utf16_lossy(path.units()));
        w.child_text(13, &wide_text(&path.unwrap_or_else(|| "No library chosen".into())));
        unsafe { self.refill(w) };
    }

    unsafe fn refill(&mut self, w: DialogWindow<'_>) {
        // SAFETY: resource 325 owns this standard list view.
        let Some(list) = (unsafe { ReportList::attach(w, 14) }) else {
            return;
        };
        let search = self.search.trim().to_lowercase();
        let kind = self.kind.checked_sub(1).and_then(|i| Kind::ALL.get(i)).copied();
        self.shown = (0..self.rows.len())
            .filter(|&i| {
                let row = &self.rows[i];
                passes(self.status, row)
                    && kind.is_none_or(|kind| kind == row.kind)
                    && (string(&row.name).to_lowercase().contains(&search)
                        || string(&row.office_name).to_lowercase().contains(&search))
            })
            .collect();
        let redraw = list.refill();
        for &i in &self.shown {
            let row = &self.rows[i];
            let cells = [
                string(&row.name),
                row.kind.label().to_owned(),
                row.status.label().to_owned(),
                row.used.map(version_text).unwrap_or_default(),
                version_text(row.version),
                date_text(&row.date),
                string(&row.note),
            ]
            .map(|text| wide_text(&text.replace(['\r', '\n', '\t'], " ")));
            list.insert(cells.each_ref().map(Vec::as_slice), i as i64);
        }
        std::mem::drop(redraw);
        if !self.shown.is_empty() {
            list.select(0);
        }
        unsafe { self.show_selection(w) };
        self.show_totals(w);
    }

    fn show_totals(&self, w: DialogWindow<'_>) {
        let count = |status| self.rows.iter().filter(|row| row.status == status).count();
        let parts: Vec<String> = Status::ALL
            .into_iter()
            .map(|status| (count(status), status.label().to_lowercase()))
            .filter(|(n, _)| *n > 0)
            .map(|(n, label)| format!("{n} {label}"))
            .collect();
        w.child_text(17, &wide_text(&parts.join(", ")));
        let offers = self.rows.iter().any(|row| all_updates(row.status));
        w.enable_child(19, offers);
        w.enable_child(20, self.library.is_some());
        w.enable_child(23, self.library.is_some());
        w.enable_child(24, self.path.is_some());
        self.message_line(w, "");
    }

    unsafe fn selected(&self, w: DialogWindow<'_>) -> Vec<usize> {
        // SAFETY: resource 325 owns this standard list view.
        let list = unsafe { ReportList::attach(w, 14) };
        let rows = list.into_iter().flat_map(|list| list.selections());
        rows.filter_map(|row| self.shown.get(row as usize).copied()).collect()
    }

    unsafe fn show_selection(&self, w: DialogWindow<'_>) {
        let chosen = unsafe { self.selected(w) };
        let rows: Vec<&Row> = chosen.iter().map(|&i| &self.rows[i]).collect();
        let text = match rows[..] {
            [row] => self.explain(row),
            [] => String::new(),
            _ => format!("{} selected.", plural(rows.len(), "item")),
        };
        w.child_text(16, &wide_text(&text.replace('\n', "\r\n")));
        w.enable_child(1, rows.iter().any(|row| row.status.offers()));
        w.enable_child(21, matches!(rows[..], [row] if row.item.is_some() && row.status != Status::Damaged));
        w.enable_child(22, rows.iter().any(|row| row.item.is_some()));
    }

    fn explain(&self, row: &Row) -> String {
        let mut lines = vec![match row.status {
            Status::Current => "The project has the office version.".to_owned(),
            Status::Match => "The project already has the same content. It is not linked, so updates are found by name.".into(),
            Status::Behind => "The office library has a newer version.".into(),
            Status::Changed => "This item was changed in the project. The office version is the same as before.".into(),
            Status::Conflict => "The project and the office library have different versions. Review them to choose.".into(),
            Status::OfficeOnly => "The project does not have this item yet.".into(),
            Status::ProjectOnly => "The office library does not have this item yet.".into(),
            Status::Damaged => "This library entry is damaged and cannot be used. It can be removed.".into(),
            Status::Review => {
                let item = row.item.as_ref().and_then(|id| {
                    let item = self.library.as_ref()?.item(id);
                    unusable(row.kind, item.text(c"name"), item.field(c"content"))
                });
                format!("{}.", item.unwrap_or("This item needs to be checked"))
            }
        }];
        if !same_name(&row.name, &row.office_name) && !row.office_name.is_empty() {
            lines.push(format!("Its name in the library is {}.", string(&row.office_name)));
        }
        if !row.note.is_empty() {
            lines.push(format!("Last change: {}", string(&row.note)));
        }
        lines.join("\n")
    }

    unsafe fn update(&mut self, w: DialogWindow<'_>, chosen: &[usize]) {
        if !unsafe { self.current(w) } {
            return;
        }
        let Some(library) = &self.library else {
            return;
        };
        let from = unsafe { live_source() };
        let mut rows = vec![];
        let mut entries = vec![];
        for row in chosen.iter().map(|&i| &self.rows[i]).filter(|row| row.status.offers()) {
            let Some(id) = &row.item else { continue };
            let content = library.item(id).field(c"content");
            let Some(after) = content.duplicate() else { continue };
            entries.push(Entry {
                name: row.name.clone(),
                kind: row.kind,
                status: row.status.label(),
                before: row.key.as_ref().and_then(|key| extract(from, row.kind, key)),
                after,
                choice: match row.status {
                    Status::Changed => Some(Choice::Project),
                    Status::Conflict => None,
                    _ => Some(Choice::Office),
                },
                both: row.key.is_some() && !row.kind.single() && !wall_assembly(row.kind, content),
            });
            rows.push((row.kind, row.key.clone(), id.clone()));
        }
        if entries.is_empty() {
            return;
        }
        let Some(choices) = (unsafe { review(w.handle, entries, Panes::PROJECT) }) else {
            return;
        };
        let picks: Vec<Pick> = (rows.into_iter().zip(choices))
            .map(|((kind, key, item), choice)| Pick {
                kind,
                key,
                item,
                choice,
                version: None,
            })
            .collect();
        unsafe { self.apply(w, &picks) };
    }

    unsafe fn apply(&mut self, w: DialogWindow<'_>, picks: &[Pick]) {
        if !unsafe { self.current(w) } {
            return;
        }
        let Some(library) = &self.library else {
            return;
        };
        let result = unsafe { apply(library, picks, &self.place) };
        unsafe {
            self.accept(w);
            self.rebuild(w);
        }
        match result {
            Ok(done) => {
                let mut parts = vec![];
                if done.used > 0 {
                    parts.push(format!("Added or updated {}.", plural(done.used, "item")));
                }
                if done.extra > 0 {
                    parts.push(format!("This includes {} that other items show.", plural(done.extra, "macro")));
                }
                if done.templates > 0 {
                    parts.push(format!("Saved {} in My Templates.", plural(done.templates, "template")));
                }
                if done.kept > 0 {
                    parts.push(format!("Kept {} as it is in the project.", plural(done.kept, "item")));
                }
                self.message_line(w, &parts.join(" "));
            }
            Err(message) => unsafe { tell(&message) },
        }
    }

    /// Save changes to the library. If somebody else got there first, show
    /// their work and ask before adding another version on top.
    unsafe fn commit(
        &mut self,
        w: DialogWindow<'_>,
        again: bool,
        make: impl Fn(&Library) -> Option<Vec<Change>>,
    ) -> Option<Vec<CString>> {
        for _ in 0..3 {
            let library = self.library.as_mut()?;
            let changes = make(library)?;
            match library.commit(changes) {
                Ok(ids) => return Some(ids),
                Err(Refusal::Fault(fault)) => {
                    unsafe { tell(fault.text()) };
                    return None;
                }
                Err(Refusal::Changed(_)) if !again => {
                    unsafe {
                        self.rebuild(w);
                        tell("Someone else changed the library while you were choosing. The newest copy was loaded. Import the files again.");
                    }
                    return None;
                }
                Err(Refusal::Changed(names)) => {
                    let mut list: Vec<String> = names.iter().take(8).map(|n| string(n)).collect();
                    if names.len() > 8 {
                        list.push(format!("and {} more", names.len() - 8));
                    }
                    let question = format!(
                        "Someone else changed these items after you opened the library:\n\n{}\n\nSave your change on top? Their version stays in History, except for items you remove.",
                        list.join("\n")
                    );
                    if !unsafe { ask(w.handle, &question) } {
                        unsafe { self.rebuild(w) };
                        self.message_line(w, "The newest library was loaded. Nothing was saved.");
                        return None;
                    }
                }
            }
        }
        unsafe { tell(Fault::Busy.text()) };
        None
    }

    unsafe fn publish(&mut self, w: DialogWindow<'_>) {
        if !unsafe { self.current(w) } {
            return;
        }
        let from = unsafe { live_source() };
        let mut chosen = unsafe { self.selected(w) };
        chosen.retain(|&i| self.rows[i].status.publishes());
        let first = chosen.clone();
        if chosen.is_empty() || chosen.len() == 1 {
            // One row is always selected, so offer the others as well.
            chosen = (0..self.rows.len()).filter(|&i| self.rows[i].status.publishes()).collect();
        }
        let rows = chosen.iter().map(|&i| (&self.rows[i], first.contains(&i)));
        let words = project_words(from.plan);
        let Some(library) = &self.library else {
            return;
        };
        let form = publishing::Form::new(from, library, rows, &words);
        let Some(plan) = (unsafe { form.run(w.handle) }) else {
            return;
        };
        if !unsafe { self.current(w) } {
            return;
        }
        let from = unsafe { live_source() };
        let Some(library) = &self.library else {
            return;
        };
        let batch = match plan.collect(from, library, &words) {
            Ok(batch) => batch,
            Err(message) => {
                unsafe { tell(&message) };
                return;
            }
        };
        if batch.items.is_empty() {
            return;
        }
        if let Some(name) = &batch.template {
            let question = format!(
                "The office library already has a template named {name}. Save this drawing as its next version?"
            );
            if !unsafe { ask(w.handle, &question) } {
                return;
            }
        }
        if !batch.private.is_empty() {
            let mut names = batch.private.clone();
            names.truncate(8);
            let question = format!(
                "These items contain this project's name, number, client or address:\n\n{}\n\nPublish them to the office library anyway?",
                names.join("\n")
            );
            if !unsafe { ask(w.handle, &question) } {
                return;
            }
        }
        let ids = unsafe { self.commit(w, true, |library| batch.changes(library)) };
        let Some(ids) = ids else {
            return;
        };
        if !unsafe { self.current(w) } {
            return;
        }
        let links: Vec<_> = (batch.items.iter().zip(&ids))
            .filter_map(|(item, id)| Some((item.kind, item.key.clone()?, id.clone())))
            .collect();
        if let Some(library) = &self.library {
            unsafe { link_published(library, &links) };
        }
        unsafe {
            self.accept(w);
            self.rebuild(w);
        }
        let mut text = format!("Published {}.", plural(ids.len(), "item"));
        if batch.extra > 0 {
            text += &format!(" This includes {} that other items show.", plural(batch.extra, "macro"));
        }
        self.message_line(w, &text);
    }

    unsafe fn history(&mut self, w: DialogWindow<'_>) {
        if !unsafe { self.current(w) } {
            return;
        }
        let chosen = unsafe { self.selected(w) };
        let (Some(library), [row]) = (&self.library, &chosen[..]) else {
            return;
        };
        let row = &self.rows[*row];
        let Some(id) = row.item.clone() else {
            return;
        };
        let (kind, key) = (row.kind, row.key.clone());
        let Some((restore, version)) = (unsafe { History::run(w.handle, library.item(&id), kind) })
        else {
            return;
        };
        if !restore {
            let pick = Pick {
                kind,
                key,
                item: id,
                choice: Choice::Office,
                version: Some(version),
            };
            unsafe { self.apply(w, &[pick]) };
            return;
        }
        let make = |library: &Library| {
            let item = library.item(&id);
            let old = Library::older(item).into_iter().find(|row| row.num(c"version") == version);
            let old = old?;
            Some(vec![Change {
                id: Some(id.clone()),
                action: Action::Publish {
                    kind,
                    name: item.text(c"name").to_owned(),
                    note: owned_text(format!("Restored version {version}")),
                    content: old.field(c"content").duplicate()?,
                },
            }])
        };
        if unsafe { self.commit(w, true, make) }.is_some() {
            unsafe { self.rebuild(w) };
            self.message_line(w, &format!("Version {version} is the current version again."));
        }
    }

    unsafe fn remove(&mut self, w: DialogWindow<'_>) {
        let ids: Vec<CString> = unsafe { self.selected(w) }
            .into_iter()
            .filter_map(|i| self.rows[i].item.clone())
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        if ids.is_empty() {
            return;
        }
        let question = format!(
            "Remove {} and older versions from the office library for everyone? Projects keep the copies they have.",
            plural(ids.len(), "item")
        );
        if !unsafe { ask(w.handle, &question) } {
            return;
        }
        let make = |library: &Library| {
            // Somebody else may have removed some of them already.
            let rows = ids.iter().filter(|id| !library.items().find_id(id).is_null());
            let change = |id: &CString| Change {
                id: Some(id.clone()),
                action: Action::Remove,
            };
            Some(rows.map(change).collect())
        };
        if unsafe { self.commit(w, true, make) }.is_some() {
            unsafe { self.rebuild(w) };
            self.message_line(w, &format!("Removed {} from the library.", plural(ids.len(), "item")));
        }
    }

    unsafe fn import(&mut self, w: DialogWindow<'_>) {
        let paths = unsafe { choose_files("json", "Text Macro Export (*.json)\0*.json\0") };
        let Some(library) = self.library.as_ref().filter(|_| !paths.is_empty()) else {
            return;
        };
        let mut import = Import::default();
        for path in &paths {
            let read = read_json_file(path.units());
            if read.and_then(|file| import.read(library, file.view())).is_none() {
                let name = String::from_utf16_lossy(path_leaf(path.units()));
                unsafe {
                    tell(&format!("{name} is not a text macro export, or it is too large. Nothing was imported."))
                };
                return;
            }
        }
        let private = import.private_names();
        if !private.is_empty() {
            let question = format!(
                "These macros may hold client or project details:\n\n{}\n\nImport them as well?",
                private.iter().take(8).cloned().collect::<Vec<_>>().join("\n")
            );
            if !unsafe { ask(w.handle, &question) } {
                import.drop_names(&private);
            }
        }
        let counts = import.counts;
        let mut choices = vec![];
        if !import.clashes.is_empty() {
            let entries: Option<Vec<Entry>> = (import.clashes.iter())
                .map(|clash| {
                    Some(Entry {
                        name: clash.incoming.name.clone(),
                        kind: Kind::Macro,
                        status: Status::Conflict.label(),
                        before: Some(clash.current.view().duplicate()?),
                        after: clash.incoming.content.view().duplicate()?,
                        choice: None,
                        both: true,
                    })
                })
                .collect();
            let Some(entries) = entries else { return };
            let Some(chosen) = (unsafe { review(w.handle, entries, Panes::IMPORT) }) else {
                return;
            };
            choices = chosen;
        }
        let changes = import.changes(&choices, c"Imported text macros");
        let saved = changes.is_empty() || {
            let pending = std::cell::RefCell::new(Some(changes));
            // If somebody else saves first, the files are compared again.
            unsafe { self.commit(w, false, |_| pending.take()) }.is_some()
        };
        if !saved {
            return;
        }
        unsafe { self.rebuild(w) };
        let mut text = format!(
            "Read {}: {} new, {} already there, {} different.",
            plural(counts.read, "macro"),
            counts.added,
            counts.same,
            counts.differ
        );
        if counts.manual > 0 {
            text += &format!(" {} must be rewritten by hand.", counts.manual);
        }
        if counts.left_out > 0 {
            text += &format!(" {} left out.", counts.left_out);
        }
        self.message_line(w, &text);
    }

    unsafe fn choose(&mut self, w: DialogWindow<'_>, new: bool) {
        let suggested: Vec<u16> = "Office Library.hcoffice".encode_utf16().collect();
        let suggested = if new { &suggested[..] } else { &[] };
        let path = unsafe { choose_file(suggested, new, "hcoffice", FILTER) };
        let Some(path) = path else {
            return;
        };
        if !path.has_extension(EXTENSION) {
            unsafe { tell("Choose a HomeCraft office library, which ends in .hcoffice.") };
            return;
        }
        if new {
            if let Err(fault) = Library::create(&path) {
                unsafe { tell(fault.text()) };
                return;
            }
        }
        save_path(&path);
        self.path = Some(path);
        unsafe { self.load(w) };
    }

    /// # Safety
    /// Resource 325 dispatches its own messages to this handler.
    unsafe fn message(&mut self, w: DialogWindow<'_>, msg: u32, wp: u64, lp: i64) -> i64 {
        if !w.is_live() {
            return 0;
        }
        match msg {
            272 => {
                self.layout = unsafe { dialog_layout(w.handle, &ANCHORS) };
                // SAFETY: resource 325 owns this standard list view.
                let Some(list) = (unsafe { ReportList::attach(w, 14) }) else {
                    w.end_with(2);
                    return 0;
                };
                list.configure();
                list.fixed_columns(
                    [
                        wide_str!("Item"),
                        wide_str!("Type"),
                        wide_str!("Status"),
                        wide_str!("Used"),
                        wide_str!("Office"),
                        wide_str!("Date"),
                        wide_str!("Change Note"),
                    ],
                    [170, 76, 78, 30, 32, 50, 150],
                    &[3, 4],
                );
                w.edit_limit(12, 100);
                unsafe { w.edit_cue(12, wide_str!("Search names")) };
                let filters = STATUS_FILTERS.map(wide_text);
                w.combo(10, filters.iter().map(Vec::as_slice), 0);
                let mut kinds = vec![wide_text("All types")];
                kinds.extend(Kind::ALL.iter().map(|kind| wide_text(kind.label())));
                w.combo(11, kinds.iter().map(Vec::as_slice), 0);
                unsafe { self.load(w) };
                list.focus();
                0
            }
            5 | 36 => i64::from(unsafe { resize_dialog(w.handle, self.layout, msg, wp, lp) }),
            78 => {
                // SAFETY: the notification belongs to this dialog's list.
                let event = unsafe { ReportList::attach(w, 14).and_then(|l| l.event(wp, lp)) };
                match event {
                    // Selecting many rows sends one message for each.
                    Some(ReportEvent::Changed) => {
                        w.restart_timer(SELECTION, 20);
                    }
                    Some(ReportEvent::Click { twice: true, .. }) => {
                        let chosen = unsafe { self.selected(w) };
                        unsafe { self.update(w, &chosen) };
                    }
                    _ => {}
                }
                0
            }
            275 if wp == SELECTION => {
                w.stop_timer(SELECTION);
                unsafe { self.show_selection(w) };
                1
            }
            273 => unsafe { self.command(w, wp as u16, (wp >> 16) as u16) },
            _ => 0,
        }
    }

    unsafe fn command(&mut self, w: DialogWindow<'_>, id: u16, code: u16) -> i64 {
        match (id, code) {
            (2, _) => w.end_with(2),
            (1, _) => {
                let chosen = unsafe { self.selected(w) };
                unsafe { self.update(w, &chosen) };
            }
            (10, 1) => {
                self.status = w.combo_index(10).unwrap_or(0).max(0) as usize;
                unsafe { self.refill(w) };
            }
            (11, 1) => {
                self.kind = w.combo_index(11).unwrap_or(0).max(0) as usize;
                unsafe { self.refill(w) };
            }
            (12, 768) => {
                let mut buffer = [0; 128];
                let words = w.read_child(12, &mut buffer).unwrap_or_default();
                self.search = String::from_utf16_lossy(words);
                unsafe { self.refill(w) };
            }
            (19, 0) => {
                let chosen: Vec<usize> =
                    (0..self.rows.len()).filter(|&i| all_updates(self.rows[i].status)).collect();
                unsafe { self.update(w, &chosen) };
            }
            (20, 0) => unsafe { self.publish(w) },
            (21, 0) => unsafe { self.history(w) },
            (22, 0) => unsafe { self.remove(w) },
            (23, 0) => unsafe { self.import(w) },
            (24, 0) => {
                if unsafe { self.current(w) } {
                    unsafe { self.load(w) };
                }
            }
            (30, 0) => unsafe { self.choose(w, false) },
            (31, 0) => unsafe { self.choose(w, true) },
            _ => return 0,
        }
        1
    }
}

/// Update All brings in new versions, but does not add unused items.
fn all_updates(status: Status) -> bool {
    matches!(status, Status::Behind | Status::Conflict)
}

/// Selected notes, by ID.
unsafe fn selected_notes(drawing: PlanRef<'_>) -> Vec<CString> {
    let editor = app();
    // SAFETY: the rows are only read before this function returns.
    let rows = unsafe { selected_items(drawing, &editor) }.unwrap_or_default();
    rows.iter()
        .filter(|item| item.source == SelectionOrigin::Stored && item.group == c"annotations")
        .filter(|item| shared_note(item.row))
        .map(|item| item.row.id().to_owned())
        .filter(|id| !id.is_empty())
        .collect()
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
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let manager = Manager {
        mark,
        picked: unsafe { selected_notes(drawing) },
        place: Place {
            level: drawing.field(c"levels").at(app().level.get()).id().to_owned(),
            at: app().center.get(),
        },
        path: saved_path(),
        library: None,
        rows: vec![],
        shown: vec![],
        status: 0,
        kind: 0,
        search: String::new(),
        layout: DialogFrame::default(),
    };
    // SAFETY: the manager owns its data. Resource 325 matches the handler.
    unsafe { run_form(app().main.get(), 325, manager, Manager::message) };
}

#[cfg(test)]
mod tests;
