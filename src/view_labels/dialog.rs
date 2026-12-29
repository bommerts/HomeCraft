//! The dialog that chooses which objects are labeled in each kind of view.
use super::*;
use crate::smart_macros::{c_text, clipped, insert_value, lines, wide_text};

const LIST: i32 = 11;
const SAMPLE: i32 = 12;
const MESSAGE: i32 = 17;
/// Controls of each view start here, ten numbers apart.
const FIRST: i32 = 20;
const ON: i32 = 0;
const TEMPLATE: i32 = 1;
const STARTS: i32 = 2;
const INSERT: i32 = 3;
const SHOWN: i32 = 4;
/// Text heights of the plan, elevation and section.
const HEIGHTS: i32 = 50;

const INIT: u32 = 272;
const COMMAND: u32 = 273;
const EDITED: u64 = 0x300;

/// The object shown in the previews, by its collection and ID.
type Sample = (&'static CStr, CString);

struct State {
    mark: PropertyMark,
    config: Config,
    before: Config,
    /// Objects that were selected when the dialog opened.
    picked: Vec<Sample>,
    generation: u32,
    row: usize,
}

fn control(view: View, part: i32) -> i32 {
    FIRST + view as i32 * 10 + part
}

fn view_title(view: View) -> &'static str {
    match view {
        View::Plan => "plans",
        View::Elevation => "elevations",
        View::Section => "sections",
    }
}

impl State {
    fn info(&self) -> &'static ClassInfo {
        &CLASSES[self.row]
    }

    fn choice(&mut self, view: View) -> &mut Choice {
        &mut self.config.views[view as usize].rows[self.row]
    }

    /// Run with an object of the chosen kind: a selected one, or the first on
    /// this floor, or the first in the plan.
    ///
    /// # Safety
    /// The editor thread owns the plan, and `run` does not send messages.
    unsafe fn sample<T>(
        &self,
        view: View,
        run: impl FnOnce(&Labels<'_>, Option<(&Subject<'_>, &CStr)>) -> T,
    ) -> T {
        // SAFETY: the plan stays unchanged during this call.
        let plan = unsafe { PlanRef::from_raw(plan()) };
        let labels = Labels::new(plan, view);
        let info = self.info();
        let levels = plan.field(c"levels");
        let current = levels.at(app().level.get());
        // The text is worked out on the floor of the object, as in a drawing.
        let mut floor = current;
        let subject = if info.class == Class::Rooms {
            let mut rooms = labels.rooms(current.id());
            let chosen = rooms.iter().position(|room| self.chose(info, room.row()));
            if rooms.is_empty() {
                (floor, rooms) = levels
                    .children()
                    .map(|level| (level, labels.rooms(level.id())))
                    .find(|(_, rooms)| !rooms.is_empty())
                    .unwrap_or_default();
            }
            (!rooms.is_empty()).then(|| rooms.swap_remove(chosen.unwrap_or(0)))
        } else {
            let rows = || {
                plan.field(info.group())
                    .children()
                    .filter(|&row| info.holds(labels.library(), row))
            };
            let level = |row: PlanRef<'_>| {
                if info.class == Class::Floors {
                    return levels.find_id(row.id());
                }
                let host = plan.field(c"walls").find_id(row.text(c"wallId"));
                let owner = if host.is_null() { row } else { host };
                levels.find_id(owner.text(c"levelId"))
            };
            let row = rows()
                .find(|&row| self.chose(info, row))
                .or_else(|| rows().find(|&row| level(row).same_node(current)))
                .or_else(|| rows().next());
            floor = row.map_or(current, level);
            row.map(|row| labels.subject(info.group(), row))
        };
        let Some(subject) = subject else {
            return run(&labels, None);
        };
        run(&labels, Some((&subject, floor.id())))
    }

    fn chose(&self, info: &ClassInfo, row: PlanRef<'_>) -> bool {
        self.picked
            .iter()
            .any(|(group, id)| *group == info.group() && row.id() == id.as_c_str())
    }

    /// Show the text a template gives right now.
    ///
    /// # Safety
    /// Called for messages of the open form on the editor thread.
    unsafe fn preview(&self, window: DialogWindow<'_>, view: View) {
        let info = self.info();
        let choice = &self.config.views[view as usize].rows[self.row];
        let shown = if info.usual(view).is_none() {
            format!("Not labeled in {}.", view_title(view))
        } else {
            match Template::read(&choice.text) {
                Err(problem) => problem,
                // SAFETY: the text is owned before it goes to a control.
                Ok(template) => unsafe {
                    self.sample(view, |labels, sample| match sample {
                        None => format!("This plan has no {} yet.", info.none),
                        Some((subject, level)) => {
                            let text = labels.text(&template, subject, level);
                            if text.is_empty() {
                                "No label".into()
                            } else {
                                text.to_string()
                            }
                        }
                    })
                },
            }
        };
        window.child_text(control(view, SHOWN), &lines(&shown));
    }

    /// # Safety
    /// Called for messages of the open form on the editor thread.
    unsafe fn show_row(&self, window: DialogWindow<'_>) {
        let info = self.info();
        // SAFETY: the description is owned before it goes to a control.
        let sample = unsafe {
            self.sample(View::Plan, |labels, sample| {
                sample.map(|(subject, level)| labels.describe(subject, level))
            })
        };
        let sample = sample.map_or_else(
            || format!("This plan has no {} yet.", info.none),
            |name| format!("Preview of {name}"),
        );
        window.child_text(SAMPLE, &wide_text(&sample));
        for view in View::ALL {
            let choice = &self.config.views[view as usize].rows[self.row];
            let offered = info.usual(view).is_some();
            window.check(control(view, ON), offered && choice.on);
            window.child_text(control(view, TEMPLATE), &lines(&choice.text));
            for part in [ON, TEMPLATE, STARTS, INSERT] {
                window.enable_child(control(view, part), offered);
            }
            unsafe { self.preview(window, view) };
        }
    }

    fn list_labels(&self) -> Vec<Vec<u16>> {
        CLASSES
            .iter()
            .enumerate()
            .map(|(i, info)| {
                let on = self.config.views.iter().any(|style| style.rows[i].on);
                wide_text(&format!("{}{}", info.title, if on { " (on)" } else { "" }))
            })
            .collect()
    }

    fn fill(&mut self, window: DialogWindow<'_>, list: TextList<'_>) {
        self.generation = self.generation.wrapping_add(1).max(1);
        let labels = self.list_labels();
        let rows = labels.iter().map(Vec::as_slice);
        if list.refill(rows, self.generation, Some(self.row)).is_none() {
            window.end(false);
        }
    }

    /// Keep what was typed in one template.
    fn read_template(&mut self, window: DialogWindow<'_>, view: View) {
        if self.info().usual(view).is_none() {
            return;
        }
        let mut buffer = vec![0u16; config::MAX_TEMPLATE + 2];
        let units = window.read_child(control(view, TEMPLATE), &mut buffer);
        if let Some(units) = units {
            let text = String::from_utf16_lossy(units).replace("\r\n", "\n");
            self.choice(view).text = text.trim().to_owned();
        }
    }

    /// The first thing that keeps the choices from being used.
    fn problem(&mut self) -> Option<(View, usize, String)> {
        for view in View::ALL {
            for (i, info) in CLASSES.iter().enumerate() {
                let Some(usual) = info.usual(view) else {
                    continue;
                };
                let choice = &mut self.config.views[view as usize].rows[i];
                if choice.text.is_empty() {
                    choice.text = usual.to_owned();
                }
                let problem = if choice.text.len() > config::MAX_TEMPLATE {
                    Some("This text is too long.".to_owned())
                } else {
                    Template::read(&choice.text).err()
                };
                if let Some(problem) = problem {
                    let place = format!("{} in {}: {problem}", info.title, view_title(view));
                    return Some((view, i, place));
                }
            }
        }
        None
    }

    /// # Safety
    /// Called for messages of the open form on the editor thread.
    unsafe fn accept(&mut self, window: DialogWindow<'_>, list: TextList<'_>) {
        // SAFETY: only the units of the plan are read here.
        let units = plan_units(unsafe { PlanRef::from_raw(plan()) });
        for view in View::ALL {
            let id = HEIGHTS + view as i32;
            if !window.edit_modified(id) {
                continue;
            }
            let mut buffer = [0u16; 64];
            let size = window
                .read_child(id, &mut buffer)
                .and_then(|text| length_inches(String::from_utf16_lossy(text).as_bytes(), units))
                .filter(|&size| config::valid_size(size));
            let Some(size) = size else {
                window.child_text(
                    MESSAGE,
                    wide_str!("Enter a text height from 1 inch to 8 feet."),
                );
                window.focus_edit(id, true);
                return;
            };
            self.config.views[view as usize].size = size;
        }
        if let Some((view, row, problem)) = self.problem() {
            self.row = row;
            self.fill(window, list);
            unsafe { self.show_row(window) };
            window.child_text(MESSAGE, &wide_text(&problem));
            window.focus_edit(control(view, TEMPLATE), false);
            return;
        }
        window.end(true);
    }

    /// # Safety
    /// No view of the plan is held while the list is open.
    unsafe fn choose_start(&self, window: DialogWindow<'_>, view: View) -> Option<String> {
        let info = self.info();
        let usual = info.usual(view)?;
        let mut texts = vec![usual.to_owned()];
        let mut choices = vec![ListChoice::new(
            c"Usual label",
            &c_text(&clipped(usual, 90)),
            0,
            true,
        )];
        let mut add = |title: &str, text: String| {
            let hint = c_text(&clipped(&text, 90));
            choices.push(ListChoice::new(
                &c_text(title),
                &hint,
                texts.len() as i32,
                true,
            ));
            texts.push(text);
        };
        for &(title, text) in info.starts() {
            add(title, text.to_owned());
        }
        {
            // SAFETY: names are copied before the list opens.
            let plan = unsafe { PlanRef::from_raw(plan()) };
            let macros = plan.settings().field(c"textMacros");
            for row in macros.children().take(MAX_MACROS as usize) {
                let name = row.text(c"name");
                if valid_macro_name(name.to_bytes()) {
                    let name = name.to_string_lossy();
                    add(&format!("Macro: {name}"), format!("%{name}%"));
                }
            }
        }
        let prompt = ChoicePrompt::new(
            wide_str!("Label Templates"),
            choices,
            0,
            wide_str!("Choose"),
        );
        let index = usize::try_from(unsafe { prompt.show(window.handle) }).ok()?;
        texts.into_iter().nth(index)
    }

    /// # Safety
    /// Use with dialog 305 and its single-selection Unicode string list.
    unsafe fn message(&mut self, window: DialogWindow<'_>, msg: u32, wp: u64, _lp: i64) -> i64 {
        if !matches!(msg, INIT | COMMAND) || !window.is_live() {
            return 0;
        }
        let Some(list) = (unsafe { TextList::attach(window, LIST) }) else {
            window.end(false);
            return 1;
        };
        if msg == INIT {
            for view in View::ALL {
                window.edit_limit(control(view, TEMPLATE), config::MAX_TEMPLATE as u16);
                let id = HEIGHTS + view as i32;
                window.edit_limit(id, 40);
                // SAFETY: only the units of the plan are read here.
                let plan = unsafe { PlanRef::from_raw(plan()) };
                let size = plan_length_text(plan, self.config.views[view as usize].size);
                window.child_text(id, &wide_text(&size));
                window.mark_edited(id, false);
            }
            self.fill(window, list);
            unsafe { self.show_row(window) };
            return 1;
        }
        let command = (wp & 0xffff) as i32;
        let code = (wp >> 16) & 0xffff;
        match command {
            1 => unsafe { self.accept(window, list) },
            2 => window.end(false),
            9 => unsafe {
                native_prompt(
                    window.handle,
                    wide_ptr!("Labels follow the objects in the drawing. The same object can say one thing in a plan, another in an elevation and another in a section.\n\nTurn on a kind of object for a view, then keep the usual label, choose another template or write your own. A template is a Smart Macro expression, so it can use %name% and the value view.\n\nObjects on hidden layers get no label. In a plan, an object that already has a label attached to it is skipped. Hide the Text, Callouts & Labels layer to hide all of these labels.\n\nWalls, roofs and slabs with the same text get one label in an elevation or section."),
                    wide_ptr!("Help for Object Labels by View"),
                    64,
                );
            },
            LIST if code == 1 => {
                if let Some(row) = list.selected(self.generation, CLASSES.len()) {
                    self.row = row;
                    window.child_text(MESSAGE, wide_str!(""));
                    unsafe { self.show_row(window) };
                }
            }
            _ => {
                let part = command - FIRST;
                let view = usize::try_from(part.div_euclid(10))
                    .ok()
                    .and_then(|i| View::ALL.get(i).copied());
                let Some(view) = view else {
                    return 0;
                };
                if self.info().usual(view).is_none() {
                    return 0;
                }
                match part % 10 {
                    ON => {
                        self.choice(view).on = window.checked(command);
                        self.fill(window, list);
                    }
                    TEMPLATE if code == EDITED => {
                        self.read_template(window, view);
                        window.child_text(MESSAGE, wide_str!(""));
                        unsafe { self.preview(window, view) };
                    }
                    STARTS => {
                        let text = unsafe { self.choose_start(window, view) };
                        if let Some(text) = text.filter(|_| window.is_live()) {
                            window.child_text(control(view, TEMPLATE), &lines(&text));
                            self.choice(view).text = text;
                            unsafe { self.preview(window, view) };
                        }
                    }
                    INSERT => {
                        // SAFETY: the ID is owned before a list opens.
                        let sample = unsafe {
                            self.sample(view, |_, sample| {
                                sample
                                    .filter(|(subject, _)| !subject.row().id().is_empty())
                                    .map(|(subject, _)| {
                                        (subject.group(), subject.row().id().to_owned())
                                    })
                            })
                        };
                        let text = unsafe { insert_value(window, sample, view) };
                        if let Some(text) = text.filter(|_| window.is_live()) {
                            let id = control(view, TEMPLATE);
                            window.focus_edit(id, false);
                            unsafe { window.insert_text(id, &wide_text(&text)) };
                            self.read_template(window, view);
                            unsafe { self.preview(window, view) };
                        }
                    }
                    _ => return 0,
                }
            }
        }
        1
    }
}

/// # Safety
/// Called on the editor thread with a plan open. No view of the plan is held
/// while a dialog is open, and the plan is checked again before one edit.
pub(crate) unsafe fn show() {
    if !on_editor_thread() || unsafe { plan() }.is_null() {
        return;
    }
    let Some(mark) = (unsafe { PropertyMark::capture() }) else {
        return;
    };
    let (config, picked) = {
        // SAFETY: nothing is dispatched while these views are in use.
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        let editor = app();
        let picked: Vec<Sample> = unsafe { selected_items(drawing, &editor) }
            .unwrap_or_default()
            .into_iter()
            .filter(|item| item.source == SelectionOrigin::Stored && !item.row.id().is_empty())
            .take(32)
            .filter_map(|item| Some((entity_group_name(item.group)?, item.row.id().to_owned())))
            .collect();
        (Config::read(drawing.settings()), picked)
    };
    // Open on the kind of the selected object.
    let row = {
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        let labels = Labels::new(drawing, View::Plan);
        picked.iter().find_map(|(group, id)| {
            let row = drawing.field(group).find_id(id);
            CLASSES
                .iter()
                .position(|info| info.group() == *group && info.holds(labels.library(), row))
        })
    };
    let state = State {
        mark,
        before: config.clone(),
        config,
        picked,
        generation: 0,
        row: row.unwrap_or(0),
    };
    // SAFETY: the state owns its data. Resource 305 matches the handler.
    let (result, state) = unsafe { run_form(app().main.get(), 305, state, State::message) };
    if result != 1 || state.config == state.before || !unsafe { state.mark.current() } {
        return;
    }
    // SAFETY: the plan is the one the dialog opened with, and no view of it
    // is held.
    let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
    state.config.write(drawing.field(c"settings"));
    app().action.set(fixed_text(c"Object Labels by View"));
    unsafe { changed(true) };
}
