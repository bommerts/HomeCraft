//! Property Inspector: every live value of one object, ready to turn into a
//! macro. The dialog edits a label and a macro book of its own. The plan
//! changes once, after Create Macro.
use crate::smart_macros::{
    browse::{
        add_to_text, is_note, live_draft, sample_text, schedules, slug, Entry, Format, Label,
        Place, Sort, Target, View, CASES, COLLECTIONS, MAX_LABEL, MAX_LISTED, MAX_PIECES,
        ROUNDING, TOPICS,
    },
    problem, Session,
};
use crate::*;
use std::{
    ffi::{CStr, CString},
    rc::Rc,
};

/// Most selected objects listed in the chooser.
const MAX_SELECTED: usize = 32;

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn lines(text: &str) -> Vec<u16> {
    wide(&text.replace('\r', "").replace('\n', "\r\n"))
}

fn c_text(text: &str) -> CString {
    CString::new(text.replace('\0', "")).unwrap_or_default()
}

/// One line of at most `limit` characters.
fn one_line(text: &str, limit: usize) -> String {
    let mut line: String = text
        .chars()
        .take(limit)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    if text.chars().nth(limit).is_some() {
        line.push_str("...");
    }
    line
}

fn read_text(w: DialogWindow<'_>, id: i32, limit: usize) -> String {
    let mut buffer = vec![0; limit + 2];
    let units = w.read_child(id, &mut buffer).unwrap_or_default();
    String::from_utf16_lossy(units).replace('\r', "")
}

fn fill_combo<'t>(w: DialogWindow<'_>, id: i32, labels: impl Iterator<Item = &'t str>, at: usize) {
    let labels: Vec<_> = labels.map(wide).collect();
    w.combo(id, labels.iter().map(Vec::as_slice), at as i32);
}

/// Objects and text that were selected when the dialog opened.
#[derive(Default)]
struct Picked {
    objects: Vec<Target>,
    notes: Vec<Target>,
    /// The plan with the selected rooms that have no saved tag yet.
    staged: Option<json::Owned>,
    rooms: Vec<CString>,
}

impl Picked {
    /// # Safety
    /// The editor thread owns the plan and its selection.
    unsafe fn read(plan: PlanRef<'_>) -> Self {
        let editor = app();
        let mut picked = Self::default();
        let mut tags = Vec::new();
        // SAFETY: the rows are only read before this function returns.
        for item in unsafe { selected_items(plan, &editor) }.unwrap_or_default() {
            let id = item.row.id();
            if id.is_empty() || picked.objects.len() + picked.notes.len() >= MAX_SELECTED {
                continue;
            }
            let target = (type_for_group(item.group).to_owned(), id.to_owned());
            match item.source {
                SelectionOrigin::Stored if item.group == c"annotations" => {
                    if is_note(item.row) {
                        picked.notes.push(target);
                    }
                }
                SelectionOrigin::Stored => picked.objects.push(target),
                SelectionOrigin::TemporaryRoom => {
                    tags.extend(item.row.duplicate());
                    picked.rooms.push(id.to_owned());
                    picked.objects.push(target);
                }
                SelectionOrigin::FramingPreview => {}
            }
        }
        if !tags.is_empty() {
            picked.staged = plan.duplicate();
            if let Some(staged) = &mut picked.staged {
                let mut edit = staged.edit();
                let mut rows = edit.ensure_array(c"roomTags");
                for tag in tags {
                    rows.append_owned(tag);
                }
            }
        }
        picked
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Destination {
    Nowhere,
    Text,
    NewLabel,
}

struct Browser {
    mark: PropertyMark,
    /// None if the plan already has too many macros to edit.
    book: Option<MacroBook>,
    picked: Picked,
    level: CString,
    session: Rc<Session>,
    places: Vec<(Place, String)>,
    place: usize,
    entries: Vec<Entry>,
    /// Entries in the list, by row.
    shown: Vec<usize>,
    label: Label,
    used: Vec<usize>,
    generation: u32,
    /// The inserted property whose format is shown.
    piece: Option<usize>,
    suggested: String,
    /// Describe whatever the text points to, not one object.
    any: bool,
    destinations: Vec<Destination>,
    destination: Destination,
    /// Name of the finished macro and what the text should point to.
    done: Option<(CString, Option<Target>)>,
}

impl Browser {
    fn new(mark: PropertyMark, plan: PlanRef<'_>, picked: Picked, level: CString) -> Self {
        let mut browser = Self {
            mark,
            book: MacroBook::read(plan),
            picked,
            level,
            session: Session::new(),
            places: Vec::new(),
            place: 0,
            entries: Vec::new(),
            shown: Vec::new(),
            label: Label::default(),
            used: Vec::new(),
            generation: 0,
            piece: None,
            suggested: String::new(),
            any: false,
            destinations: Vec::new(),
            destination: Destination::Nowhere,
            done: None,
        };
        browser.read_places(plan);
        browser
    }

    /// Selected objects with what belongs to them, then the project.
    fn read_places(&mut self, live: PlanRef<'_>) {
        let notes = self.picked.notes.clone();
        let pointed = notes.iter().filter_map(|(_, id)| {
            let note = live.field(c"annotations").find_id(id);
            self.view(live, note, PlanRef::empty()).pointed()
        });
        let mut roots = self.picked.objects.clone();
        for target in pointed.collect::<Vec<_>>().into_iter().chain(notes) {
            if !roots.contains(&target) {
                roots.push(target);
            }
        }
        for target in roots {
            self.add_place(live, Place::Object(target));
        }
        self.add_place(live, Place::Project);
        self.place = 0;
        self.read_entries(live);
    }

    /// Add an object and its links ahead of the project, and select it.
    fn add_place(&mut self, live: PlanRef<'_>, place: Place) {
        if let Some(at) = self.places.iter().position(|(p, _)| *p == place) {
            self.place = at;
            return;
        }
        let none = PlanRef::empty();
        let view = self.view(live, none, none);
        let mut added = Vec::new();
        if let Place::Object(target) = &place {
            for link in view.links(target) {
                if self.places.iter().all(|(p, _)| *p != link) {
                    let title = format!("    {}", view.title(&link));
                    added.push((link, title));
                }
            }
        }
        added.insert(0, (place.clone(), view.title(&place)));
        let end = self.places.len()
            - usize::from(self.places.last().is_some_and(|(p, _)| *p == Place::Project));
        self.places.splice(end..end, added);
        self.place = end;
    }

    fn view<'a>(&'a self, live: PlanRef<'a>, note: PlanRef<'a>, bound: PlanRef<'a>) -> View<'a> {
        let plan = self.picked.staged.as_ref().map_or(live, |plan| plan.view());
        let macros = self
            .book
            .as_ref()
            .map_or(PlanRef::empty(), |book| book.macros.view());
        View::new(plan, macros, &self.level, note, bound, &self.session)
    }

    fn read_entries(&mut self, live: PlanRef<'_>) -> Option<String> {
        let none = PlanRef::empty();
        let result = self.view(live, none, none).entries(&self.places[self.place].0);
        match result {
            Ok(entries) => {
                self.entries = entries;
                None
            }
            Err(reason) => {
                self.entries.clear();
                Some(reason)
            }
        }
    }

    /// The object the macro describes, if it describes one.
    fn followed(&self) -> Option<&Target> {
        self.label.main()
    }

    /// The object a new label would point to.
    fn labeled(&self) -> Option<&Target> {
        self.followed().or_else(|| self.places[self.place].0.root())
    }

    fn can_follow_any(&self) -> bool {
        // A label cannot point to a note.
        self.followed().is_some_and(|(kind, _)| kind.as_c_str() != c"annotation")
    }

    /// Whether the macro describes whatever object a text points to.
    fn follows_any(&self) -> bool {
        self.any && self.can_follow_any()
    }

    fn suggestion(&self) -> String {
        let used = &self.used;
        let first = used.first().map(|&i| &self.label.pieces[i]);
        let subject = match first.map(|p| &p.place) {
            Some(place) => match place {
                Place::Row(short, mark) => format!("{short} {mark}"),
                Place::Project => "project".into(),
                place => self
                    .places
                    .iter()
                    .find(|(p, _)| p == place)
                    .and_then(|(_, title)| title.split(':').next())
                    .unwrap_or("object")
                    .to_owned(),
            },
            None => "macro".into(),
        };
        let detail = match first {
            Some(piece) if used.len() == 1 => piece.name.as_str(),
            _ => "label",
        };
        let mut base = slug(&format!("{subject} {detail}"));
        if !valid_macro_name(base.as_bytes()) {
            base = format!("macro_{base}");
        }
        let known = |name: &str| {
            self.book.as_ref().is_some_and(|book| book.known(None, &c_text(name)))
        };
        let mut name = base.clone();
        let mut n = 2;
        while known(&name) {
            name = format!("{base}_{n}");
            n += 1;
        }
        name
    }
}

/// Everything below handles the messages of dialog 345.
impl Browser {
    /// # Safety
    /// Called for messages of the open dialog on the editor thread. The view
    /// of the plan must not be used after a call that can dispatch messages.
    unsafe fn live<'a>(&self) -> PlanRef<'a> {
        // SAFETY: the caller keeps this view short.
        unsafe { PlanRef::from_raw(plan()) }
    }

    fn status(&self, w: DialogWindow<'_>, text: &str) {
        w.child_text(16, &wide(text));
    }

    unsafe fn show_places(&mut self, w: DialogWindow<'_>) {
        fill_combo(w, 10, self.places.iter().map(|(_, title)| title.as_str()), self.place);
        // SAFETY: the plan is read before any control changes.
        let reason = self.read_entries(unsafe { self.live() });
        unsafe { self.show_entries(w) };
        self.show_targets(w);
        if let Some(reason) = reason {
            self.status(w, &reason);
        }
    }

    unsafe fn show_entries(&mut self, w: DialogWindow<'_>) {
        // SAFETY: resource 345 owns this standard list view.
        let Some(list) = (unsafe { ReportList::attach(w, 14) }) else {
            return;
        };
        let words = read_text(w, 11, 100);
        let all = w.checked(12);
        let mut shown: Vec<_> = (0..self.entries.len())
            .filter(|&i| {
                let entry = &self.entries[i];
                (all || entry.value.is_some()) && entry.matches(&words)
            })
            .collect();
        // Rows stay in catalog order inside each group.
        shown.sort_by_key(|&i| self.entries[i].topic);
        self.shown = shown;
        let redraw = list.refill();
        list.group_view(true);
        let mut group = None;
        for (row, &i) in self.shown.iter().enumerate() {
            let entry = &self.entries[i];
            let id = entry.topic as i32 + 1;
            if group != Some(id) {
                group = Some(id);
                list.group(id, &wide(TOPICS[entry.topic]));
            }
            let row = row as i32;
            if list.insert_row(row, &wide(&entry.label), group) != Some(row) {
                break;
            }
            let value = match &entry.value {
                Some(value) if value.is_empty() => "Blank".into(),
                Some(value) => one_line(value, 200),
                None => "Not available for this object".into(),
            };
            list.set_cell(row, 1, &wide(&value));
            list.set_cell(row, 2, &wide(entry.unit));
        }
        std::mem::drop(redraw);
        if !self.shown.is_empty() {
            list.select(0);
        }
        unsafe { self.show_buttons(w) };
        if self.shown.is_empty() && !words.trim().is_empty() {
            self.status(w, "No property matches the search.");
        } else {
            self.status(w, "");
        }
    }

    unsafe fn selected(&self, w: DialogWindow<'_>) -> Option<&Entry> {
        // SAFETY: as in show_entries.
        let row = unsafe { ReportList::attach(w, 14) }?.selected()?;
        self.shown.get(usize::try_from(row).ok()?).map(|&i| &self.entries[i])
    }

    unsafe fn show_buttons(&self, w: DialogWindow<'_>) {
        let usable = unsafe { self.selected(w) }.is_some_and(|entry| entry.value.is_some());
        w.enable_child(17, usable && self.book.is_some());
        w.enable_child(18, usable);
    }

    /// Fill the choices of what to describe and where to place it.
    fn show_targets(&mut self, w: DialogWindow<'_>) {
        let title = |target: &Target| {
            let place = Place::Object(target.clone());
            let found = self.places.iter().find(|(p, _)| *p == place);
            found.map_or("this object", |(_, title)| title.trim()).to_owned()
        };
        let any = self.follows_any();
        match self.followed() {
            Some(target) => {
                let fixed = format!("Always {}", title(target));
                let labels = [fixed.as_str(), "Whatever object the text points to"];
                let count = 1 + usize::from(self.can_follow_any());
                fill_combo(w, 30, labels.into_iter().take(count), usize::from(any));
            }
            None => fill_combo(w, 30, ["The project or a schedule"].into_iter(), 0),
        }
        w.enable_child(30, self.can_follow_any());
        let mut choices = vec![(Destination::Nowhere, "Only create the macro".to_owned())];
        if !self.picked.notes.is_empty() {
            choices.push((Destination::Text, "Add it to the selected text".into()));
        }
        // SAFETY: called for a dialog message, and the plan is only read
        // until the answer is known.
        let live = unsafe { self.live() };
        let view = self.view(live, PlanRef::empty(), PlanRef::empty());
        if let Some(target) = self.labeled().filter(|target| view.can_label(target)) {
            choices.push((
                Destination::NewLabel,
                format!("Place a new label on {}", title(target)),
            ));
        }
        let at = choices.iter().position(|(d, _)| *d == self.destination).unwrap_or(0);
        fill_combo(w, 31, choices.iter().map(|(_, label)| label.as_str()), at);
        self.destination = choices[at].0;
        self.destinations = choices.into_iter().map(|(d, _)| d).collect();
    }

    unsafe fn show_preview(&self, w: DialogWindow<'_>) {
        let shown = if self.label.text.is_empty() {
            "Insert a property, or type some text.".into()
        } else {
            let note = sample_text(self.followed());
            let target = note.view().field(c"target");
            let bound = if self.follows_any() { PlanRef::empty() } else { target };
            // SAFETY: the plan is only read until the text is owned.
            let view = self.view(unsafe { self.live() }, note.view(), bound);
            view.preview(c"", &self.label.source())
        };
        w.child_text(28, &lines(&shown));
    }

    /// The text changed, by typing or by inserting a property.
    unsafe fn text_changed(&mut self, w: DialogWindow<'_>) {
        self.label.text = read_text(w, 15, 2 * MAX_LABEL);
        let used = self.label.used();
        if used != self.used || self.piece.is_some_and(|i| !used.contains(&i)) {
            self.used = used;
            unsafe { self.show_pieces(w) };
        }
        unsafe { self.show_preview(w) };
        self.status(w, "");
    }

    unsafe fn show_pieces(&mut self, w: DialogWindow<'_>) {
        if self.piece.is_none_or(|i| !self.used.contains(&i)) {
            self.piece = self.used.first().copied();
        }
        // SAFETY: resource 345 has a plain list of strings here.
        if let Some(list) = unsafe { TextList::attach(w, 19) } {
            self.generation = self.generation.wrapping_add(1) & 0x7fff_ffff;
            let labels: Vec<_> = self
                .used
                .iter()
                .map(|&i| wide(self.label.pieces[i].token.trim_matches(['[', ']'])))
                .collect();
            let at = self.used.iter().position(|&i| Some(i) == self.piece);
            list.refill(labels.iter().map(Vec::as_slice), self.generation, at);
        }
        self.show_format(w);
        self.show_targets(w);
        let suggestion = self.suggestion();
        if read_text(w, 29, 256) == self.suggested {
            w.child_text(29, &wide(&suggestion));
            self.suggested = suggestion;
        }
    }

    /// Fill the format controls for the selected property.
    fn show_format(&self, w: DialogWindow<'_>) {
        let piece = self.piece.and_then(|i| self.label.pieces.get(i));
        let blank = Format::default();
        let (sort, format) = piece.map_or((Sort::Words, &blank), |p| (p.sort, &p.format));
        let shapes = Format::shapes(sort);
        let at = shapes.iter().position(|(_, s)| *s == format.shape).unwrap_or(0);
        fill_combo(w, 20, shapes.iter().map(|(label, _)| *label), at);
        let precisions = format.precisions();
        let at = precisions.iter().position(|(_, p)| *p == format.precision).unwrap_or(0);
        if precisions.is_empty() {
            fill_combo(w, 21, ["As the plan shows it"].into_iter(), 0);
        } else {
            fill_combo(w, 21, precisions.iter().map(|(label, _)| *label), at);
        }
        fill_combo(w, 22, ROUNDING.into_iter(), format.rounding);
        fill_combo(w, 23, CASES.into_iter(), format.case);
        w.child_text(24, &wide(&format.before));
        w.child_text(25, &wide(&format.after));
        w.check(26, format.unit);
        w.check(27, format.optional);
        let on = piece.is_some();
        w.enable_child(20, on && shapes.len() > 1);
        w.enable_child(21, on && !precisions.is_empty());
        w.enable_child(22, on && !precisions.is_empty());
        w.enable_child(23, on && sort.has_case());
        w.enable_child(24, on);
        w.enable_child(25, on);
        w.enable_child(26, on && format.has_unit(sort));
        w.enable_child(27, on);
        w.child_text(
            33,
            &match piece {
                Some(piece) => wide(&format!("How to show {}", piece.token)),
                None => wide("Select an inserted property to choose how it is shown."),
            },
        );
    }

    /// Take one format control into the selected property.
    unsafe fn format_changed(&mut self, w: DialogWindow<'_>, id: i32) {
        let Some(piece) = self.piece.and_then(|i| self.label.pieces.get_mut(i)) else {
            return;
        };
        let format = &mut piece.format;
        let index = w.combo_index(id).unwrap_or(0) as usize;
        match id {
            20 => {
                if let Some(&(_, shape)) = Format::shapes(piece.sort).get(index) {
                    format.reshape(shape);
                }
            }
            21 => {
                if let Some(&(_, precision)) = format.precisions().get(index) {
                    format.precision = precision;
                }
            }
            22 => format.rounding = index,
            23 => format.case = index,
            24 => format.before = read_text(w, 24, 200),
            25 => format.after = read_text(w, 25, 200),
            26 => format.unit = w.checked(26),
            _ => format.optional = w.checked(27),
        }
        if id == 20 {
            self.show_format(w);
        }
        unsafe { self.show_preview(w) };
    }

    unsafe fn insert(&mut self, w: DialogWindow<'_>) {
        // SAFETY: as in show_entries.
        let row = unsafe { ReportList::attach(w, 14) }.and_then(|list| list.selected());
        let entry = row
            .and_then(|row| self.shown.get(usize::try_from(row).ok()?))
            .map(|&i| &self.entries[i]);
        let Some(entry) = entry.filter(|_| self.book.is_some()) else {
            return;
        };
        if entry.value.is_none() {
            self.status(w, "This object has no value for that property.");
            return;
        }
        let (place, title) = &self.places[self.place];
        // Name the object in front of a property that is not from the main one.
        let main = self.label.main();
        let other = main.is_some_and(|main| *place != Place::Object(main.clone()))
            || !matches!(place, Place::Object(_));
        let of = other.then(|| title.trim().split(':').next().unwrap_or_default());
        self.label.text = read_text(w, 15, 2 * MAX_LABEL);
        let Some(token) = self.label.add(place.clone(), entry, of).map(wide) else {
            self.status(w, &format!("One macro can show up to {MAX_PIECES} properties."));
            return;
        };
        // SAFETY: control 15 is a standard edit box, which copies the text.
        unsafe { w.insert_text(15, &token) };
        let added = self.label.pieces.len() - 1;
        self.piece = Some(added);
        unsafe { self.text_changed(w) };
        if !self.used.contains(&added) {
            self.status(w, "The text is too long for another property.");
        }
    }

    unsafe fn copy_value(&self, w: DialogWindow<'_>) {
        let value = unsafe { self.selected(w) }.and_then(|entry| entry.value.as_deref());
        let Some(block) = value.and_then(|value| ClipboardBlock::text(&c_text(value))) else {
            return;
        };
        // SAFETY: the owner is this open dialog.
        let copied = unsafe { block.give_to(w.handle) };
        self.status(
            w,
            if copied {
                "Value copied."
            } else {
                "The value could not be copied."
            },
        );
    }

    /// Pick any object, schedule row or the project from lists.
    ///
    /// # Safety
    /// No view of the plan is held while a list is open.
    unsafe fn choose(&self, w: DialogWindow<'_>) -> Option<Place> {
        let none = PlanRef::empty();
        let (choices, groups) = {
            // SAFETY: the plan is only read until the labels are owned.
            let view = self.view(unsafe { self.live() }, none, none);
            let mut choices = Vec::new();
            let mut groups = Vec::new();
            for (i, (label, _)) in COLLECTIONS.iter().enumerate() {
                let places = view.listed(i);
                let hint = match places.len() {
                    0 => "None in this plan".into(),
                    1 => "1 in this plan".into(),
                    n if n > MAX_LISTED => format!("More than {MAX_LISTED} in this plan"),
                    n => format!("{n} in this plan"),
                };
                choices.push(ListChoice::new(label, &c_text(&hint), i as i32, !places.is_empty()));
                groups.push(places);
            }
            let next = groups.len() as i32;
            choices.push(ListChoice::new(c"Schedule row", c"One row by its mark", next, true));
            choices.push(ListChoice::new(c"Project", c"Client, address and more", next + 1, true));
            (choices, groups)
        };
        let group = unsafe { ask(w, wide_str!("Choose Object"), choices) }?;
        if group > groups.len() {
            return Some(Place::Project);
        }
        let Some(places) = groups.get(group) else {
            return unsafe { self.choose_row(w) };
        };
        let choices = {
            // SAFETY: as above.
            let view = self.view(unsafe { self.live() }, none, none);
            let levels = unsafe { self.live() }.field(c"levels");
            let mut choices: Vec<_> = (0..)
                .zip(places.iter().take(MAX_LISTED))
                .map(|(i, place)| {
                    let floor = place.root().and_then(|target| view.floor_of(target));
                    let floor = floor.map_or(c"", |id| levels.find_id(&id).text(c"name"));
                    ListChoice::new(&c_text(&view.title(place)), floor, i, true)
                })
                .collect();
            if places.len() > MAX_LISTED {
                choices.push(ListChoice::new(
                    c"More objects are not listed",
                    c"Select one in the plan before opening Property Inspector",
                    -1,
                    false,
                ));
            }
            choices
        };
        let i = unsafe { ask(w, wide_str!("Choose Object"), choices) }?;
        places.get(i).cloned()
    }

    unsafe fn choose_row(&self, w: DialogWindow<'_>) -> Option<Place> {
        let none = PlanRef::empty();
        let choices = (0..)
            .zip(schedules())
            .map(|(i, (_, label))| ListChoice::new(&c_text(label), c"", i, true))
            .collect();
        let i = unsafe { ask(w, wide_str!("Schedule"), choices) }?;
        let (short, _) = schedules().nth(i)?;
        // SAFETY: the plan is only read until the marks are owned.
        let marks = self.view(unsafe { self.live() }, none, none).schedule_marks(short);
        if marks.is_empty() {
            self.status(w, "This schedule has no rows with a mark.");
            return None;
        }
        let choices = (0..)
            .zip(&marks)
            .map(|(i, (mark, hint))| {
                ListChoice::new(&c_text(mark), &c_text(&one_line(hint, 90)), i, true)
            })
            .collect();
        let i = unsafe { ask(w, wide_str!("Schedule Row"), choices) }?;
        marks.get(i).map(|(mark, _)| Place::Row(short, mark.clone()))
    }

    /// Check everything, then put the macro in the draft of the macro list.
    unsafe fn accept(&mut self, w: DialogWindow<'_>) {
        self.label.text = read_text(w, 15, 2 * MAX_LABEL);
        self.used = self.label.used();
        let fail = |id: i32, text: &str| {
            w.child_text(16, &wide(text));
            w.focus_edit(id, id == 29);
        };
        if self.used.is_empty() {
            return fail(15, "Insert at least one property first.");
        }
        if self.label.text.encode_utf16().count() > MAX_LABEL {
            return fail(15, "The text is too long.");
        }
        let mut units = [0u16; 258];
        let name = w
            .read_child(29, &mut units)
            .filter(|s| s.len() <= 256)
            .and_then(checked_macro_name);
        let Some(name) = name else {
            return fail(29, "Start the name with a letter or underscore. Use letters, numbers, dots and underscores, up to 255 characters.");
        };
        let any = self.follows_any();
        let Some(book) = &mut self.book else {
            return fail(29, "This plan exceeds the 1,024 macro limit.");
        };
        if book.known(None, &name) {
            return fail(29, "A macro already uses that name.");
        }
        let source = self.label.source();
        if let Some(problem) = problem(&source) {
            return fail(15, &problem);
        }
        let main = self.label.main().cloned();
        // SAFETY: the plan is only read before the dialog closes.
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        if self.destination == Destination::Text {
            let Some((_, id)) = self.picked.notes.first() else {
                return fail(15, "The selected text is gone.");
            };
            // The text would have to contain itself.
            let own = |i: &usize| {
                let piece = &self.label.pieces[*i];
                piece.name == "name" && piece.place.root().is_some_and(|(_, root)| root == id)
            };
            if self.used.iter().any(own) {
                return fail(15, "This text cannot show itself. Place the macro in another text.");
            }
            let text = drawing.field(c"annotations").find_id(id).text(c"text");
            if text.to_bytes().len() + name.as_bytes().len() + 3 > NOTE_MAX_TEXT as usize {
                return fail(15, "The selected text is too long to add a macro.");
            }
        }
        let saved = live_draft(book, main.as_ref().filter(|_| !any))
            .and_then(|draft| book.save(drawing, &draft, &name, &c_text(&source)));
        if saved.is_none() {
            return fail(29, "This plan already has 1,024 macros.");
        }
        self.done = Some((name, main.filter(|_| any)));
        w.end(true);
    }

    /// # Safety
    /// Use with dialog 345 on the editor thread.
    unsafe fn message(&mut self, w: DialogWindow<'_>, msg: u32, wp: u64, lp: i64) -> i64 {
        if !matches!(msg, 78 | 272 | 273) || !w.is_live() {
            return 0;
        }
        // SAFETY: resource 345 owns this standard list view.
        let Some(list) = (unsafe { ReportList::attach(w, 14) }) else {
            w.end(false);
            return 0;
        };
        match msg {
            272 => {
                list.configure();
                list.fixed_columns(
                    [wide_str!("Property"), wide_str!("Value"), wide_str!("Unit")],
                    [104, 134, 40],
                    &[],
                );
                w.edit_limit(11, 100);
                w.edit_limit(15, MAX_LABEL as u16);
                w.edit_limit(24, 200);
                w.edit_limit(25, 200);
                w.edit_limit(29, 256);
                unsafe {
                    w.edit_cue(11, wide_str!("Search properties"));
                    self.show_places(w);
                    self.show_pieces(w);
                    self.show_preview(w);
                }
                if self.book.is_none() {
                    w.enable_child(1, false);
                    self.status(w, "This plan exceeds the 1,024 macro editor limit.");
                } else if self.places.len() == 1 {
                    self.status(w, "Choose an object, or select one in the plan first.");
                }
                return 1;
            }
            78 => {
                // SAFETY: Windows is dispatching this notification.
                match unsafe { list.event(wp, lp) } {
                    Some(ReportEvent::Changed) => unsafe { self.show_buttons(w) },
                    Some(
                        ReportEvent::Return
                        | ReportEvent::Click { twice: true, .. }
                        // The Insert key.
                        | ReportEvent::Key(45),
                    ) => unsafe { self.insert(w) },
                    _ => return 0,
                }
                return 1;
            }
            _ => {}
        }
        let (id, code) = ((wp & 0xffff) as i32, (wp >> 16) & 0xffff);
        match (id, code) {
            (1, _) => unsafe { self.accept(w) },
            (2, _) => w.end(false),
            (9, _) => unsafe {
                native_prompt(
                    w.handle,
                    wide_ptr!("Pick an object to see every value the plan knows about it. Double-click a property, or press Insert, to add it to the text. Type any words you like between the properties.\n\nSelect an inserted property to choose its format. \"Show nothing if missing\" also hides the words before and after it.\n\nCreate Macro makes a smart macro that always shows the current values. It can keep describing this object, or describe whatever object each text points to. Values from other objects, schedules and the project stay with them.\n\nIf an object is deleted, the text shows [missing object]."),
                    wide_ptr!("Help for Property Inspector"),
                    64,
                );
            },
            (10, 1) => {
                let index = w.combo_index(10).unwrap_or(0) as usize;
                if index < self.places.len() && index != self.place {
                    self.place = index;
                    unsafe { self.show_places(w) };
                }
            }
            (11, 768) | (12, 0) => unsafe { self.show_entries(w) },
            (13, 0) => {
                let place = unsafe { self.choose(w) };
                if !w.is_live() {
                    return 1;
                }
                // Another window could have changed the plan meanwhile.
                if !unsafe { self.mark.current() } {
                    w.end(false);
                    return 1;
                }
                if let Some(place) = place {
                    // SAFETY: the plan is read before any control changes.
                    self.add_place(unsafe { self.live() }, place);
                    unsafe { self.show_places(w) };
                }
            }
            (15, 768) => unsafe { self.text_changed(w) },
            // Enter creates the macro only while its name or text is edited.
            (29, 256) => w.default_button(1),
            (29, 512) => w.default_button(17),
            (17, 0) => unsafe { self.insert(w) },
            (18, 0) => unsafe { self.copy_value(w) },
            (19, 1) => {
                // SAFETY: as in show_pieces.
                let list = unsafe { TextList::attach(w, 19) };
                let row = list.and_then(|l| l.selected(self.generation, self.used.len()));
                if let Some(row) = row {
                    self.piece = Some(self.used[row]);
                    self.show_format(w);
                }
            }
            (20..=23, 1) | (24 | 25, 768) | (26 | 27, 0) => unsafe { self.format_changed(w, id) },
            (30, 1) => {
                self.any = w.combo_index(30) == Some(1);
                unsafe { self.show_preview(w) };
            }
            (31, 1) => {
                let index = w.combo_index(31).unwrap_or(0) as usize;
                self.destination = self
                    .destinations
                    .get(index)
                    .copied()
                    .unwrap_or(Destination::Nowhere);
            }
            _ => return 0,
        }
        1
    }
}

/// # Safety
/// The owner is the open dialog. Every label is owned by the choices.
unsafe fn ask(w: DialogWindow<'_>, title: &[u16], choices: Vec<ListChoice>) -> Option<usize> {
    if !w.is_live() {
        return None;
    }
    let prompt = ChoicePrompt::new(title, choices, 0, wide_str!("Choose"));
    usize::try_from(unsafe { prompt.show(w.handle) }).ok()
}

/// Save the tags of rooms that had none, so a macro can keep pointing at
/// them. The plan has been checked and is about to change anyway.
///
/// # Safety
/// The editor thread owns the plan, with no view of it held.
unsafe fn store_rooms(ids: &[CString]) -> bool {
    ids.iter().all(|id| {
        // SAFETY: the temporary tag is only an identity for the lookup.
        unsafe {
            let tags = PlanRef::from_raw(app().room_refs.get()).field(c"roomTags");
            let index = room_index(tags.find_id(id).as_ptr().cast_mut());
            index >= 0 && !stored_room(index).is_null()
        }
    })
}

/// Place a label beside an object, with an arrow to it, and select it.
///
/// # Safety
/// The editor thread owns the plan, with no view of it held.
unsafe fn place_label(target: &Target, floor: Option<&CStr>, name: &CStr) -> bool {
    let draft = {
        // SAFETY: the plan is only read until the draft is detached.
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        let link = sample_text(Some(target));
        let row = linked_item(drawing, link.view());
        if row.is_null() {
            return false;
        }
        let tip = unsafe { label_tip(plan(), link.view().as_ptr().cast_mut()) };
        let at = add(tip, v(36., -36.));
        unsafe { AnnotationDraft::read(NOTE_LABEL, tip, at, PlanRef::empty(), row) }
    };
    // SAFETY: the new row is only an address to select.
    let note = draft.map_or(null_mut(), |draft| unsafe { draft.install() });
    // SAFETY: nothing else borrows the plan.
    let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
    let mut notes = drawing.field(c"annotations");
    let Some(index) = notes.view().child_index(note) else {
        return false;
    };
    let mut row = notes.at(index);
    row.set_text(c"text", &c_text(&format!("%{}%", name.to_string_lossy())));
    let here = floor.is_none_or(|floor| row.view().is(c"levelId", floor));
    if let Some(floor) = floor {
        row.set_text(c"levelId", floor);
    }
    if here {
        unsafe { select_one(note) };
    }
    true
}

/// # Safety
/// Called on the editor thread with a plan open. No view of the plan is held
/// while a dialog is open, and the plan is checked again before one edit.
pub(crate) unsafe fn show() {
    let Some(mark) = (unsafe { PropertyMark::capture() }) else {
        return;
    };
    let browser = {
        // SAFETY: nothing is dispatched while this view is in use.
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        let level = drawing.field(c"levels").at(app().level.get()).id().to_owned();
        Browser::new(mark, drawing, unsafe { Picked::read(drawing) }, level)
    };
    let (result, mut browser) =
        unsafe { run_form(app().main.get(), 345, browser, Browser::message) };
    if result != 1 || !unsafe { browser.mark.current() } {
        return;
    }
    let (Some((name, link)), Some(book)) = (browser.done.take(), browser.book.take()) else {
        return;
    };
    let label = browser.labeled().cloned();
    let floor = {
        let none = PlanRef::empty();
        // SAFETY: the plan is only read until the ID is owned.
        let view = browser.view(unsafe { browser.live() }, none, none);
        label.as_ref().and_then(|target| view.floor_of(target))
    };
    let used: Vec<_> = browser
        .picked
        .rooms
        .iter()
        .filter(|id| {
            let is = |target: &Target| target.1 == **id;
            let read = |&i: &usize| browser.label.pieces[i].place.root().is_some_and(is);
            browser.used.iter().any(read)
                || (browser.destination == Destination::NewLabel && label.as_ref().is_some_and(is))
        })
        .cloned()
        .collect();
    let stored = unsafe { store_rooms(&used) };
    if !stored || !book.commit(unsafe { PlanEdit::from_raw(plan()) }) {
        unsafe { notice(wide_ptr!("The plan's macros could not be changed.")) };
        return;
    }
    let placed = match browser.destination {
        Destination::Nowhere => true,
        Destination::Text => browser.picked.notes.first().is_some_and(|(_, note)| {
            add_to_text(unsafe { PlanEdit::from_raw(plan()) }, note, &name, link.as_ref())
        }),
        Destination::NewLabel => label
            .is_some_and(|target| unsafe { place_label(&target, floor.as_deref(), &name) }),
    };
    app().action.set(fixed_text(c"Create Macro"));
    unsafe { changed(true) };
    if !placed {
        unsafe { notice(wide_ptr!("The macro was created, but its text could not be placed.")) };
    }
}

#[cfg(test)]
mod tests;
