//! Smart Macros: text that follows real objects. A live macro is a row of the
//! plan's ordinary text macros whose value is an expression, so every place
//! that shows `%name%` shows its current value. Nothing is stored but the
//! expression, and it is worked out again whenever text is shown.
use crate::*;
use std::{
    ffi::{CStr, CString},
    rc::Rc,
};

pub(crate) mod browse;
mod chief;
mod evaluate;
mod labels;
mod language;
mod objects;

pub(crate) use chief::{translate, Translated};
pub(crate) use labels::{Labels, Subject, Template};
pub(crate) use objects::{forget_facts, FactsMark, Session, View};

use evaluate::{check, Fault};
use language::MAX_SOURCE;
use objects::{offered, Kind, Property, World, PROPERTIES, SCHEDULES};

/// Marks a text macro row whose value is an expression.
pub(crate) const LIVE: &CStr = c"live";
/// The object chosen for one macro, as `{type, id}`.
pub(crate) const OBJECT: &CStr = c"object";
/// Starts a live expression while an import passes it along as text.
pub(crate) const LIVE_SIGN: &str = "\u{1}";

/// Why an expression cannot be saved, or None if it can.
pub(crate) fn problem(source: &str) -> Option<String> {
    language::read(source).and_then(|e| check(&e)).err()
}

/// Whether imported text is a live expression that can be saved.
pub(crate) fn live_source(text: &CStr) -> Option<&CStr> {
    let rest = text.to_bytes_with_nul().strip_prefix(LIVE_SIGN.as_bytes())?;
    let source = CStr::from_bytes_with_nul(rest).ok()?;
    let valid = source.to_str().is_ok_and(|s| problem(s).is_none());
    valid.then_some(source)
}

/// Text of one live macro row for a note, a label or a schedule.
pub(crate) fn live_text<'a>(
    plan: PlanRef<'a>,
    macros: PlanRef<'a>,
    level: &'a CStr,
    (note, bound): (PlanRef<'a>, PlanRef<'a>),
    row: PlanRef<'a>,
    session: Rc<Session>,
) -> String {
    let object = row.field(OBJECT);
    let world = World {
        plan,
        lib: catalog(),
        macros,
        level,
        note,
        bound: if object.is_null() { bound } else { object },
        fixed: None,
        session,
    };
    world.show(row.text(c"name"), row.text(c"value"))
}

/// A live macro in the text of a layout sheet. Other names are left alone.
pub(crate) fn sheet_value(plan: PlanRef<'_>, name: &[u8]) -> Option<String> {
    let macros = plan.settings().field(c"textMacros");
    let Some(row) = macros.children().find(|m| m.text(c"name").to_bytes() == name) else {
        return construction::token_text(plan, name);
    };
    if !row.flag(LIVE) {
        return None;
    }
    let none = (PlanRef::empty(), PlanRef::empty());
    Some(live_text(plan, macros, c"", none, row, Session::new()))
}

#[cfg(test)]
fn catalog<'a>() -> PlanRef<'a> {
    tests::catalog()
}

#[cfg(not(test))]
fn catalog<'a>() -> PlanRef<'a> {
    if rendering_copy() || editor_available() {
        // SAFETY: the scene keeps its catalog for as long as text is drawn.
        unsafe { PlanRef::from_raw(scene_library().data) }
    } else {
        PlanRef::empty()
    }
}

pub(crate) fn c_text(text: &str) -> CString {
    CString::new(text.replace('\0', "")).unwrap_or_default()
}

pub(crate) fn wide_text(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

pub(crate) fn clipped(text: &str, limit: usize) -> String {
    let mut out: String = text
        .chars()
        .take(limit)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    if text.chars().nth(limit).is_some() {
        out.push_str("...");
    }
    out
}

pub(crate) fn lines(text: &str) -> Vec<u16> {
    wide_text(&text.replace('\r', "").replace('\n', "\r\n"))
}

/// What was selected when the dialog opened. Rows are found again by ID.
#[derive(Default)]
struct Picked {
    /// Selected text that can hold a macro.
    note: Option<CString>,
    /// Selected objects a macro can describe.
    objects: Vec<(CString, CString)>,
    /// The object of an automatic label, by its collection and ID.
    label: Option<(&'static CStr, CString)>,
    /// The kind of drawing to preview for.
    view: View,
}

impl Picked {
    /// # Safety
    /// The editor thread owns the plan and its selection.
    unsafe fn read(plan: PlanRef<'_>) -> Self {
        let editor = app();
        let mut picked = Self::default();
        // SAFETY: the rows are only read before this function returns.
        for item in unsafe { selected_items(plan, &editor) }.unwrap_or_default() {
            let id = item.row.id();
            if item.source != SelectionOrigin::Stored || id.is_empty() {
                continue;
            }
            if item.group == c"annotations" {
                let holds_text = matches!(
                    item.row.text(c"kind").to_bytes(),
                    b"text" | b"note" | b"callout" | b"label"
                );
                if holds_text && picked.note.is_none() {
                    picked.note = Some(id.to_owned());
                }
            } else if picked.objects.len() < 32 {
                let kind = type_for_group(item.group);
                let mut target = json::Owned::empty_object();
                write_target(target.edit(), kind, id);
                if target_row(plan, target.view()).is_some() {
                    picked.objects.push((kind.to_owned(), id.to_owned()));
                }
            }
        }
        picked
    }

    fn note_row<'a>(&self, plan: PlanRef<'a>) -> PlanRef<'a> {
        match &self.note {
            Some(id) => plan.field(c"annotations").find_id(id),
            None => PlanRef::empty(),
        }
    }

    /// The text to preview with: the selected one, or a blank one attached
    /// to the first selected object.
    fn sample(&self, plan: PlanRef<'_>) -> json::Owned {
        let mut note = self
            .note_row(plan)
            .duplicate()
            .unwrap_or_else(json::Owned::empty_object);
        if let Some((kind, id)) = self.objects.first() {
            let mut edit = note.edit();
            edit.replace_object(c"target");
            write_target(edit.field(c"target"), kind, id);
        }
        note
    }
}

fn write_target(mut target: PlanEdit<'_>, kind: &CStr, id: &CStr) {
    target.set_text(c"type", kind);
    target.set_text(c"id", id);
}

/// A preview at the current floor. `run` gets the world around the macro.
///
/// # Safety
/// The editor thread owns the plan, which stays unchanged during the call.
unsafe fn preview<T>(
    picked: &Picked,
    macros: PlanRef<'_>,
    bound: PlanRef<'_>,
    run: impl FnOnce(&World<'_>) -> T,
) -> T {
    // SAFETY: no message is dispatched while this view is in use.
    let plan = unsafe { PlanRef::from_raw(plan()) };
    let sample = picked.sample(plan);
    let mut level = sample.view().text(c"levelId");
    if level.is_empty() {
        level = plan.field(c"levels").at(app().level.get()).id();
    }
    let mut world = World {
        plan,
        lib: catalog(),
        macros,
        level,
        note: sample.view(),
        bound,
        fixed: None,
        session: Session::in_view(picked.view),
    };
    if let Some((group, id)) = &picked.label {
        let row = plan.field(group).find_id(id);
        world.fixed = (!row.is_null()).then(|| world.thing(group, row));
    }
    run(&world)
}

fn explained(world: &World<'_>, name: &CStr, source: &CStr) -> String {
    match world.run(name, source).and_then(|value| world.words(&value)) {
        Ok(text) => text,
        Err(fault @ Fault::NeedsObject) => fault.explain(),
        Err(fault) => format!("{}\n{}", fault.marker(), fault.explain()),
    }
}

/// A short description such as "Wall: Interior 2x4".
fn titled<'a>(world: &World<'a>, thing: &objects::Thing<'a>) -> String {
    let name = world.display(thing).unwrap_or_default();
    clipped(&format!("{}: {name}", thing.kind.label()), 90)
}

fn described(world: &World<'_>, target: PlanRef<'_>) -> String {
    match world.linked(target) {
        Ok(thing) => titled(world, &thing),
        Err(_) => "Deleted object".into(),
    }
}

struct Manager {
    mark: PropertyMark,
    book: Option<MacroBook>,
    picked: Picked,
    generation: u32,
    /// Rows of the plan's macros that are live, in list order.
    rows: Vec<i32>,
    insert: Option<CString>,
}

impl Manager {
    fn selected(&self, list: TextList<'_>) -> Option<i32> {
        let index = list.selected(self.generation, self.rows.len())?;
        self.rows.get(index).copied()
    }

    /// # Safety
    /// Called for messages of the open dialog on the editor thread.
    unsafe fn show_selected(&self, window: DialogWindow<'_>, list: TextList<'_>) {
        let Some(book) = &self.book else {
            return;
        };
        let macros = book.macros.view();
        let row = self.selected(list).map_or(PlanRef::empty(), |i| macros.at(i));
        let chosen = !row.is_null();
        let room = macros.count() < MAX_MACROS;
        let (value, shown, source) = if chosen {
            // SAFETY: the plan is only read until the texts are owned.
            unsafe {
                preview(&self.picked, macros, row.field(OBJECT), |world| {
                    let source = if !row.field(OBJECT).is_null() {
                        described(world, row.field(OBJECT))
                    } else if !self.picked.objects.is_empty() || self.picked.note.is_some() {
                        match world.subject() {
                            Ok(thing) => titled(world, &thing),
                            Err(_) => "The selected text points to no object".into(),
                        }
                    } else {
                        "The object each text points to".into()
                    };
                    (
                        row.text(c"value").to_string_lossy().into_owned(),
                        explained(world, row.text(c"name"), row.text(c"value")),
                        source,
                    )
                })
            }
        } else {
            (
                "Choose New to create a macro that follows an object, a schedule or the project."
                    .into(),
                String::new(),
                String::new(),
            )
        };
        window.enable_child(15, room);
        window.enable_child(16, chosen);
        window.enable_child(17, chosen && room);
        window.enable_child(18, chosen);
        window.enable_child(19, chosen && self.picked.note.is_some());
        window.child_text(12, &wide_text(&source));
        window.child_text(13, &lines(&value));
        window.child_text(14, &lines(&shown));
    }

    /// # Safety
    /// Called for messages of the open dialog on the editor thread.
    unsafe fn fill(&mut self, window: DialogWindow<'_>, list: TextList<'_>, selected: Option<i32>) {
        let Some(next) = self.generation.checked_add(1) else {
            window.end(false);
            return;
        };
        let Some(book) = &self.book else {
            return;
        };
        self.generation = next;
        let macros = book.macros.view();
        self.rows = (0..macros.count())
            .filter(|&i| macros.at(i).flag(LIVE))
            .collect();
        let labels: Vec<_> = self
            .rows
            .iter()
            .map(|&i| wide_text(&macros.at(i).text(c"name").to_string_lossy()))
            .collect();
        let selected = selected
            .and_then(|row| self.rows.iter().position(|&i| i == row))
            .or((!self.rows.is_empty()).then_some(0));
        if list
            .refill(labels.iter().map(Vec::as_slice), next, selected)
            .is_none()
        {
            window.end(false);
            return;
        }
        unsafe { self.show_selected(window, list) };
    }

    /// # Safety
    /// The book moves into the nested form until that form closes.
    unsafe fn edit(&mut self, window: DialogWindow<'_>, list: TextList<'_>, command: i32) {
        let selected = self.selected(list);
        let Some(mut draft) = self.book.as_ref().and_then(|b| b.draft(command, selected)) else {
            return;
        };
        draft.item.edit().set_flag(LIVE, true);
        let Some(book) = self.book.take() else {
            return;
        };
        let bound = draft.item.view().field(OBJECT).duplicate();
        let editor = Editor {
            book,
            draft,
            picked: std::mem::take(&mut self.picked),
            bound,
            saved: None,
        };
        let (result, editor) = unsafe { run_form(window.handle, 244, editor, Editor::message) };
        self.book = Some(editor.book);
        self.picked = editor.picked;
        if !window.is_live() {
            return;
        }
        if !unsafe { self.mark.current() } {
            window.end(false);
            return;
        }
        if result == 1 && editor.saved.is_some() {
            unsafe { self.fill(window, list, editor.saved) };
        }
    }

    /// # Safety
    /// Use with dialog 243 and its single-selection Unicode string list.
    unsafe fn message(&mut self, window: DialogWindow<'_>, msg: u32, wp: u64, _lp: i64) -> i64 {
        if !matches!(msg, 272 | 273) || !window.is_live() {
            return 0;
        }
        let Some(list) = (unsafe { TextList::attach(window, 11) }) else {
            window.end(false);
            return 1;
        };
        if msg == 272 {
            unsafe { self.fill(window, list, None) };
            return 1;
        }
        let mut command = (wp & 0xffff) as i32;
        let code = (wp >> 16) & 0xffff;
        if command == 11 && code == 2 {
            command = 16;
        }
        match command {
            1 | 2 => window.end(command == 1),
            9 => unsafe {
                native_prompt(
                    window.handle,
                    wide_ptr!("A smart macro shows a current value from the plan. Type %name% in text, a callout, a label or a leader note.\n\nA size such as width or layers comes from the object the text points to, or from one object you choose for the macro. Schedule values follow a mark, such as schedule(\"door\", \"D1\").width.\n\nExample: \"DOOR #{width} x #{height}\"\n\nIf an object is deleted, the text shows [missing object]."),
                    wide_ptr!("Help for Smart Macros"),
                    64,
                );
            },
            11 if code == 1 => unsafe { self.show_selected(window, list) },
            15..=17 => unsafe { self.edit(window, list, command) },
            18 => {
                if let (Some(row), Some(book)) = (self.selected(list), &mut self.book) {
                    book.macros.edit().remove(row);
                    book.dirty = true;
                    unsafe { self.fill(window, list, None) };
                }
            }
            19 => {
                let name = self.selected(list).zip(self.book.as_ref()).map(|(row, book)| {
                    book.macros.view().at(row).text(c"name").to_owned()
                });
                if name.is_some() && self.picked.note.is_some() {
                    self.insert = name;
                    window.end(true);
                }
            }
            _ => return 0,
        }
        1
    }
}

/// Functions offered in the editor, with the text each one inserts.
const EXAMPLES: [(&str, &str); 28] = [
    ("\"Text #{width}\"", "Text with a value inside"),
    ("width == 36 ? \"yes\" : \"no\"", "One of two values"),
    (
        "view == \"section\" ? thickness : type",
        "Different text in a plan, elevation or section",
    ),
    ("try(room, \"-\")", "Another value when the first is not available"),
    ("round(area)", "Round to a whole number, in square feet for areas"),
    ("round(width, \"in\")", "Whole inches, without a unit"),
    ("ceil(1.2)", "Round up"),
    ("floor(1.8)", "Round down"),
    ("feet_inches(width, 16)", "Feet and inches, to the nearest 1/16"),
    ("inches(width, 16)", "Inches, to the nearest 1/16"),
    ("fraction(width, 16)", "Inches without the mark"),
    ("format(width, \"mm\", 0)", "In mm, cm, m, in, ft, sq ft, sq m, cu ft or cu m"),
    ("plain(width)", "The number alone, in the units of the plan"),
    ("fixed(1.5, 2)", "A number with fixed decimals"),
    ("min(width, height)", "The smaller value"),
    ("max(width, height)", "The larger value"),
    ("upper(type)", "Capital letters"),
    ("lower(type)", "Small letters"),
    ("capitalize(type)", "First letter capital"),
    ("replace(type, \"a\", \"b\")", "Replace part of a text"),
    ("contains(type, \"Brick\")", "Whether a text has a word in it"),
    ("one_of(mark, \"D1\", \"D2\")", "Whether a value is in a list"),
    ("left(type, 3)", "The first characters"),
    ("join(layers, \"\\n\", \"- \")", "Wall layers, one per line"),
    ("layer(1).material", "Material of one wall layer, from the outside"),
    ("count(\"door\")", "How many a schedule lists"),
    ("total(\"room\", \"area\")", "Sum of one schedule column"),
    ("wall.framing", "A value of the wall a door or window is in"),
];

struct Editor {
    book: MacroBook,
    draft: MacroDraft,
    picked: Picked,
    bound: Option<json::Owned>,
    saved: Option<i32>,
}

impl Editor {
    fn target(&self) -> PlanRef<'_> {
        self.bound
            .as_ref()
            .map_or(PlanRef::empty(), |bound| bound.view())
    }

    fn source(window: DialogWindow<'_>) -> Option<CString> {
        let mut buffer = vec![0u16; 2 * MAX_SOURCE + 2];
        let units = window.read_child(16, &mut buffer)?;
        let text = String::from_utf16(units).ok()?;
        CString::new(text.replace("\r\n", "\n").trim()).ok()
    }

    /// # Safety
    /// Called for messages of the open form on the editor thread.
    unsafe fn refresh(&self, window: DialogWindow<'_>) {
        let source = Self::source(window).unwrap_or_default();
        let name = self.draft.item.view().text(c"name");
        // SAFETY: the plan is only read until the texts are owned.
        let (object, shown) = unsafe {
            preview(&self.picked, self.book.macros.view(), self.target(), |world| {
                let object = if self.bound.is_some() {
                    described(world, self.target())
                } else {
                    "The object the text points to".into()
                };
                let shown = match problem(&source.to_string_lossy()) {
                    _ if source.is_empty() => "Enter an expression or insert a value.".into(),
                    Some(problem) => problem,
                    None => explained(world, name, &source),
                };
                (object, shown)
            })
        };
        window.child_text(12, &wide_text(&object));
        window.child_text(14, &lines(&shown));
        window.child_text(17, wide_str!("Use quotes around fixed text and #{ } around a value inside it, as in \"DOOR #{width}\"."));
    }

    /// # Safety
    /// Called for messages of the open form on the editor thread.
    unsafe fn accept(&mut self, window: DialogWindow<'_>) {
        let mut units = [0u16; 258];
        let name = window
            .read_child(10, &mut units)
            .filter(|s| s.len() <= 256)
            .and_then(checked_macro_name);
        let error: Option<&[u16]> = match name.as_deref() {
            None => Some(wide_str!("Start with a letter or underscore. Use letters, numbers, dots and underscores, up to 255 characters.")),
            Some(name) if self.book.known(self.draft.index, name) => {
                Some(wide_str!("A macro already uses that name."))
            }
            _ => None,
        };
        if let Some(error) = error {
            window.child_text(17, error);
            window.focus_edit(10, true);
            return;
        }
        let Some(name) = name else {
            return;
        };
        let source = Self::source(window);
        let error = match &source {
            None => Some("This expression is too long or contains an invalid character.".into()),
            Some(source) => problem(&source.to_string_lossy()),
        };
        if let Some(error) = error {
            window.child_text(17, &wide_text(&error));
            window.focus_edit(16, false);
            return;
        }
        let mut item = self.draft.item.edit();
        item.set_flag(LIVE, true);
        match self.bound.as_ref().and_then(|b| b.view().duplicate()) {
            Some(bound) => item.replace(OBJECT, bound),
            None => item.unset(OBJECT),
        }
        // SAFETY: the plan is only read to prepare renamed references.
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        self.saved = self
            .book
            .save(drawing, &self.draft, &name, &source.unwrap_or_default());
        if self.saved.is_some() {
            window.end(true);
        } else {
            window.child_text(
                17,
                wide_str!("This name makes a reference too long. Try a shorter name."),
            );
        }
    }

    /// # Safety
    /// No view of the plan is held while the list is open.
    unsafe fn choose_object(&mut self, window: DialogWindow<'_>) {
        // SAFETY: the labels are owned before the list opens.
        let labels = unsafe {
            preview(&self.picked, PlanRef::empty(), PlanRef::empty(), |world| {
                self.picked
                    .objects
                    .iter()
                    .map(|(kind, id)| {
                        let mut target = json::Owned::empty_object();
                        write_target(target.edit(), kind, id);
                        described(world, target.view())
                    })
                    .collect::<Vec<_>>()
            })
        };
        let mut choices = vec![ListChoice::new(
            c"The object the text points to",
            c"Each text shows its own object",
            0,
            true,
        )];
        for (value, label) in (1..).zip(&labels) {
            choices.push(ListChoice::new(
                &c_text(label),
                c"Always this selected object",
                value,
                true,
            ));
        }
        if labels.is_empty() {
            choices.push(ListChoice::new(
                c"One chosen object",
                c"Select an object in the plan before opening Smart Macros",
                -1,
                false,
            ));
        }
        let prompt = ChoicePrompt::new(
            wide_str!("Choose Object"),
            choices,
            0,
            wide_str!("Choose"),
        );
        let index = unsafe { prompt.show(window.handle) };
        let Ok(index) = usize::try_from(index) else {
            return;
        };
        self.bound = index
            .checked_sub(1)
            .and_then(|i| self.picked.objects.get(i))
            .map(|(kind, id)| {
                let mut target = json::Owned::empty_object();
                write_target(target.edit(), kind, id);
                target
            });
    }

    fn chooser(&self) -> Chooser<'_> {
        Chooser {
            picked: &self.picked,
            macros: self.book.macros.view(),
            target: self.target(),
            own: self.draft.index,
        }
    }

    /// # Safety
    /// Use with dialog 244 on the editor thread.
    unsafe fn message(&mut self, window: DialogWindow<'_>, msg: u32, wp: u64, _lp: i64) -> i64 {
        if !matches!(msg, 272 | 273) || !window.is_live() {
            return 0;
        }
        if msg == 272 {
            window.title(if self.draft.index.is_some() {
                wide_str!("Edit Smart Macro")
            } else if self.draft.duplicate {
                wide_str!("Copy Smart Macro")
            } else {
                wide_str!("New Smart Macro")
            });
            window.edit_limit(10, 256);
            window.edit_limit(16, MAX_SOURCE as u16);
            let draft = self.draft.item.view();
            let name = wide_text(&draft.text(c"name").to_string_lossy());
            window.child_text(10, &name);
            window.child_text(16, &lines(&draft.text(c"value").to_string_lossy()));
            unsafe { self.refresh(window) };
            return 1;
        }
        let code = (wp >> 16) & 0xffff;
        match wp & 0xffff {
            1 => unsafe { self.accept(window) },
            2 => window.end(false),
            // Show the result as the expression is typed.
            16 if code == 0x300 => unsafe { self.refresh(window) },
            15 => {
                if let Some(text) = unsafe { self.chooser().choose_value(window) } {
                    if window.is_live() {
                        window.focus_edit(16, false);
                        unsafe {
                            window.insert_text(16, &wide_text(&text));
                            self.refresh(window);
                        }
                    }
                }
            }
            18 => {
                unsafe { self.choose_object(window) };
                if window.is_live() {
                    unsafe { self.refresh(window) };
                }
            }
            _ => return 0,
        }
        1
    }
}

/// Chooses text for an expression from what the plan can show.
struct Chooser<'c> {
    picked: &'c Picked,
    /// Owned by the open form, never part of the plan itself.
    macros: PlanRef<'c>,
    target: PlanRef<'c>,
    /// The macro being edited, which cannot use itself.
    own: Option<i32>,
}

impl Chooser<'_> {
    /// Text for the expression, chosen from what the plan can show.
    ///
    /// # Safety
    /// No view of the plan is held while a list is open.
    unsafe fn choose_value(&self, window: DialogWindow<'_>) -> Option<String> {
        let groups = [
            (c"Object property", c"Size, framing, layers, room and more"),
            (c"Schedule value", c"One row by its mark, or a count"),
            (c"Project information", c"Client, address, designer and more"),
            (c"Function", c"Rounding, units, text and choices"),
            (c"Another macro", c"Use the value of a saved macro"),
        ];
        let choices = (0..)
            .zip(groups)
            .map(|(i, (title, hint))| ListChoice::new(title, hint, i, true))
            .collect();
        let group = unsafe { ask(window, wide_str!("Insert Value"), choices) }?;
        match group {
            0 => unsafe { self.choose_property(window) },
            1 => unsafe { self.choose_schedule(window) },
            2 => {
                let (choices, names) = unsafe {
                    preview(self.picked, PlanRef::empty(), PlanRef::empty(), |world| {
                        listed(world, Some(&world.project()), offered(Kind::Project))
                    })
                };
                let i = unsafe { ask(window, wide_str!("Project Information"), choices) }?;
                names.get(i).map(|name| format!("project.{name}"))
            }
            3 => {
                let choices = (0..)
                    .zip(EXAMPLES)
                    .map(|(i, (example, hint))| {
                        ListChoice::new(&c_text(example), &c_text(hint), i, true)
                    })
                    .collect();
                let i = unsafe { ask(window, wide_str!("Insert Function"), choices) }?;
                EXAMPLES.get(i).map(|(example, _)| (*example).to_owned())
            }
            _ => {
                let mut names = Vec::new();
                let mut choices = Vec::new();
                for (i, row) in self.macros.children().enumerate() {
                    let name = row.text(c"name");
                    if self.own == Some(i as i32) || !valid_macro_name(name.to_bytes()) {
                        continue;
                    }
                    let hint = clipped(&row.text(c"value").to_string_lossy(), 90);
                    choices.push(ListChoice::new(name, &c_text(&hint), names.len() as i32, true));
                    names.push(name.to_string_lossy().into_owned());
                }
                if names.is_empty() {
                    unsafe { notice(wide_ptr!("This plan has no other macros yet.")) };
                    return None;
                }
                let i = unsafe { ask(window, wide_str!("Insert Macro"), choices) }?;
                names.get(i).map(|name| format!("%{name}%"))
            }
        }
    }

    /// # Safety
    /// No view of the plan is held while the list is open.
    unsafe fn choose_property(&self, window: DialogWindow<'_>) -> Option<String> {
        // SAFETY: every label is owned before the list opens.
        let (choices, names) = unsafe {
            preview(
                self.picked,
                self.macros,
                self.target,
                |world| match world.subject() {
                    Ok(thing) => listed(world, Some(&thing), offered(thing.kind)),
                    Err(_) => listed(
                        world,
                        None,
                        PROPERTIES.iter().filter(|p| {
                            !offered(Kind::Project).any(|q| q == *p) || p.name == "name"
                        }),
                    ),
                },
            )
        };
        let i = unsafe { ask(window, wide_str!("Object Property"), choices) }?;
        names.get(i).map(|&name| {
            // A list needs to say how its items are joined.
            if name == "layers" {
                "join(layers, \"\\n\", \"- \")".to_owned()
            } else {
                name.to_owned()
            }
        })
    }

    /// # Safety
    /// No view of the plan is held while a list is open.
    unsafe fn choose_schedule(&self, window: DialogWindow<'_>) -> Option<String> {
        let none = PlanRef::empty();
        // SAFETY: every label is owned before each list opens.
        let choices = unsafe {
            preview(self.picked, none, none, |world| {
                (0..)
                    .zip(SCHEDULES)
                    .map(|(i, (_, key, label))| {
                        let rows = world.rows(key).unwrap_or(0.);
                        let hint = format!("{rows} {}", if rows == 1. { "row" } else { "rows" });
                        ListChoice::new(&c_text(label), &c_text(&hint), i, true)
                    })
                    .collect()
            })
        };
        let i = unsafe { ask(window, wide_str!("Schedule"), choices) }?;
        let (short, key, _) = *SCHEDULES.get(i)?;
        let marks = unsafe { preview(self.picked, none, none, |world| world.marks(key)) };
        let mut choices = vec![ListChoice::new(
            c"How many",
            c"The total quantity in this schedule",
            0,
            true,
        )];
        for (value, (mark, hint)) in (1..).zip(&marks) {
            let hint = clipped(hint, 90);
            choices.push(ListChoice::new(&c_text(mark), &c_text(&hint), value, true));
        }
        let i = unsafe { ask(window, wide_str!("Schedule Row"), choices) }?;
        let Some((mark, _)) = i.checked_sub(1).and_then(|i| marks.get(i)) else {
            return Some(format!("count(\"{short}\")"));
        };
        let columns = unsafe {
            preview(self.picked, none, none, |world| world.columns(key, mark))
        };
        let choices = (0..)
            .zip(&columns)
            .map(|(i, (name, value))| {
                ListChoice::new(&c_text(name), &c_text(&clipped(value, 90)), i, true)
            })
            .collect();
        let i = unsafe { ask(window, wide_str!("Schedule Value"), choices) }?;
        let (column, _) = columns.get(i)?;
        let mark = language::Expr::text(mark.as_str()).source();
        Some(format!("schedule(\"{short}\", {mark}).{column}"))
    }
}

/// Choose a value for the template of an automatic label. `label` is the
/// object shown in the preview, by its collection and ID.
///
/// # Safety
/// The window is an open form on the editor thread, and no view of the plan
/// is held.
pub(crate) unsafe fn insert_value(
    window: DialogWindow<'_>,
    label: Option<(&'static CStr, CString)>,
    view: View,
) -> Option<String> {
    // SAFETY: the copy is complete before a list opens.
    let macros = unsafe { PlanRef::from_raw(plan()) }
        .settings()
        .field(c"textMacros")
        .duplicate()
        .unwrap_or_else(json::Owned::empty_array);
    let picked = Picked {
        label,
        view,
        ..Default::default()
    };
    let chooser = Chooser {
        picked: &picked,
        macros: macros.view(),
        target: PlanRef::empty(),
        own: None,
    };
    unsafe { chooser.choose_value(window) }
}

/// # Safety
/// The owner is the open form. Every label is owned by the choices.
unsafe fn ask(window: DialogWindow<'_>, title: &[u16], choices: Vec<ListChoice>) -> Option<usize> {
    if !window.is_live() {
        return None;
    }
    let prompt = ChoicePrompt::new(title, choices, 0, wide_str!("Insert"));
    usize::try_from(unsafe { prompt.show(window.handle) }).ok()
}

/// Choices for properties, each with its present value.
fn listed<'p>(
    world: &World<'_>,
    thing: Option<&objects::Thing<'_>>,
    properties: impl Iterator<Item = &'p Property>,
) -> (Vec<ListChoice>, Vec<&'p str>) {
    let mut choices = Vec::new();
    let mut names = Vec::new();
    for property in properties {
        let hint = match thing {
            Some(thing) => match world
                .property(thing, property.name)
                .and_then(|value| world.words(&value))
            {
                Ok(value) if value.is_empty() => "Blank".into(),
                Ok(value) => clipped(&value, 90),
                Err(_) => continue,
            },
            None => property.name.to_owned(),
        };
        choices.push(ListChoice::new(
            &c_text(property.label),
            &c_text(&hint),
            names.len() as i32,
            true,
        ));
        names.push(property.name);
    }
    (choices, names)
}

/// Add a macro to the end of a text, and link the text to an object if the
/// macro needs one and the text points to nothing yet.
fn insert_reference(
    mut drawing: PlanEdit<'_>,
    note: &CStr,
    name: &CStr,
    object: Option<&(CString, CString)>,
) -> bool {
    let mut notes = drawing.field(c"annotations");
    let Some(index) = notes.view().id_index(note) else {
        return false;
    };
    let mut row = notes.at(index);
    let old = row.view().text(c"text").to_bytes();
    let mut text = old.to_vec();
    if text.last().is_some_and(|c| !c.is_ascii_whitespace()) {
        text.push(b' ');
    }
    text.push(b'%');
    text.extend_from_slice(name.to_bytes());
    text.push(b'%');
    if text.len() > NOTE_MAX_TEXT as usize {
        return false;
    }
    let text = CString::new(text).unwrap_or_default();
    row.set_text(c"text", &text);
    if let Some((kind, id)) = object {
        row.replace_object(c"target");
        write_target(row.field(c"target"), kind, id);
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
    let (book, picked) = {
        // SAFETY: nothing is dispatched while this view is in use.
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        (MacroBook::read(drawing), unsafe { Picked::read(drawing) })
    };
    let Some(book) = book else {
        unsafe { notice(wide_ptr!("This plan exceeds the 1,024 macro editor limit.")) };
        return;
    };
    let manager = Manager {
        mark,
        book: Some(book),
        picked,
        generation: 0,
        rows: Vec::new(),
        insert: None,
    };
    let (result, manager) = unsafe { run_form(app().main.get(), 243, manager, Manager::message) };
    if result != 1 || !unsafe { manager.mark.current() } {
        return;
    }
    let Some(book) = manager.book else {
        return;
    };
    let mut done = false;
    if book.dirty {
        done = book.commit(unsafe { PlanEdit::from_raw(plan()) });
        if !done {
            unsafe { notice(wide_ptr!("The plan's macros could not be changed.")) };
            return;
        }
    }
    if let (Some(name), Some(note)) = (manager.insert, manager.picked.note) {
        let object = manager.picked.objects.first();
        let drawing = unsafe { PlanEdit::from_raw(plan()) };
        if insert_reference(drawing, &note, &name, object) {
            done = true;
        } else {
            unsafe { notice(wide_ptr!("This text is too long to add a macro.")) };
        }
    }
    if done {
        app().action.set(fixed_text(c"Smart Macros"));
        unsafe { changed(true) };
    }
}

#[cfg(test)]
mod tests;
