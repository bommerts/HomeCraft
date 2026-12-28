//! Only import recognized data. Never extract files, load extensions or run macro code.
use super::*;
use std::collections::{HashMap, HashSet};

#[path = "chief_workspace.rs"]
mod chief;
#[path = "workspace_keys.rs"]
mod keys;

#[derive(Default, Clone)]
struct Input {
    configuration: Option<(String, String)>,
    keys: Vec<(String, String)>,
    buttons: Vec<(String, String)>,
    notes: Vec<(String, String)>,
    skipped: Vec<String>,
    /// Keys that already do the same in HomeCraft and cannot be reassigned.
    fixed: Vec<String>,
    /// The shortcuts come from a Chief export, not from a list of names.
    native_keys: bool,
    /// How the user settled each shortcut conflict: true for its first option.
    choices: HashMap<String, bool>,
}
fn string(c: &CStr) -> String {
    c.to_string_lossy().into_owned()
}
fn norm(s: &str) -> String {
    s.trim()
        .trim_end_matches(['.', '…'])
        .replace('&', "")
        .to_lowercase()
}
fn csv(line: &str) -> Vec<String> {
    let sep = if line.contains('\t') { '\t' } else { ',' };
    let mut values = vec![String::new()];
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '"' {
            if quoted && chars.peek() == Some(&'"') {
                values.last_mut().unwrap().push('"');
                chars.next();
            } else {
                quoted = !quoted
            }
        } else if !quoted && c == sep {
            values.push(String::new())
        } else {
            values.last_mut().unwrap().push(c)
        }
    }
    if quoted {
        vec![]
    } else {
        values.into_iter().map(|v| v.trim().into()).collect()
    }
}
impl Input {
    fn read(&mut self, name: &str, text: &str) -> Result<(), &'static str> {
        let n = self.len();
        let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
        let text = text.trim_start_matches('\u{feff}');
        if text.trim().is_empty() || text.contains('\0') {
            self.skipped.push(format!("{name} (unsupported or empty)"));
            return Ok(());
        }
        if text.starts_with("Chief Toolbar File:") {
            self.chief_bar(name, text)?;
        } else if ext == "xml" {
            self.chief_keys(text)?;
        } else if text.trim_start().starts_with('{') {
            if let Some(json) = json::Owned::from_bytes(text.as_bytes()) {
                let x = json.view();
                for m in x.field(c"Macros").children() {
                    if self.len() >= 2048 {
                        return Err("Limit the import to 2,048 entries.");
                    }
                    let key = string(m.text(c"Name"));
                    match chief::macro_value(m) {
                        Ok(value) => self.notes.push((key, value)),
                        Err(reason) => self.skipped.push(format!("{key} ({reason})")),
                    }
                }
                for b in x.field(c"hotkeys").children() {
                    if let Some(k) = b.key() {
                        let keys = if b.kind() == ARRAY {
                            b.children()
                                .map(|v| string(v.as_text()))
                                .collect::<Vec<_>>()
                                .join("|")
                        } else {
                            string(b.as_text())
                        };
                        self.keys.push((string(k), keys))
                    }
                }
                for bars in x.field(c"toolbarButtons").children() {
                    // Keep the configuration/view qualification until matching.
                    for bar in bars.children() {
                        if let (Some(scope), Some(key)) = (bars.key(), bar.key()) {
                            for button in bar.children() {
                                self.buttons.push((
                                    format!("{}:{}", string(scope), string(key)),
                                    string(button.as_text()),
                                ))
                            }
                        }
                    }
                }
                for bar in x.field(c"toolbars").children() {
                    if let Some(k) = bar.key() {
                        for b in bar.children() {
                            self.buttons.push((string(k), string(b.as_text())))
                        }
                    }
                }
                for m in x
                    .field(c"textMacros")
                    .children()
                    .chain(x.settings().field(c"textMacros").children())
                {
                    let sign = if m.flag(crate::smart_macros::LIVE) {
                        crate::smart_macros::LIVE_SIGN
                    } else {
                        ""
                    };
                    let value = format!("{sign}{}", string(m.text(c"value")));
                    self.notes.push((string(m.text(c"name")), value))
                }
            }
        } else {
            let mut kind = match ext.as_str() {
                "toolbar" | "toolbars" => "toolbar",
                "macros" => "macro",
                _ => "hotkey",
            };
            let mut reverse = false;
            for line in text
                .lines()
                .map(str::trim)
                .filter(|s| !s.is_empty() && !s.starts_with('#'))
            {
                if self.len() > 2048 || line.len() > 8192 {
                    return Err("Limit imports to 2,048 rows with up to 8 KB each.");
                }
                let cells = csv(line);
                let (k, a, b) = match cells.as_slice() {
                    [a, b]
                        if norm(a) == "toolbar"
                            && matches!(&*norm(b), "command" | "tool" | "button") =>
                    {
                        kind = "toolbar";
                        continue;
                    }
                    [a, b] if norm(a) == "name" && norm(b) == "value" => {
                        kind = "macro";
                        continue;
                    }
                    [a, b]
                        if norm(a) == "command"
                            && matches!(&*norm(b), "keys" | "key" | "hotkey" | "shortcut") =>
                    {
                        continue
                    }
                    [a, b]
                        if norm(b) == "command"
                            && matches!(&*norm(a), "keys" | "key" | "hotkey" | "shortcut") =>
                    {
                        reverse = true;
                        continue;
                    }
                    [a, b] if reverse => (kind, b, a),
                    [a, b] => (kind, a, b),
                    [k, _, _] if norm(k) == "type" => continue,
                    [k, a, b] => (k.as_str(), a, b),
                    _ => {
                        self.skipped.push(format!("{name}: unrecognized row"));
                        continue;
                    }
                };
                let pair = (a.clone(), b.clone());
                match &*norm(k) {
                    "toolbar" => self.buttons.push(pair),
                    "macro" => self.notes.push(pair),
                    "hotkey" | "shortcut" => self.keys.push(pair),
                    _ => self.skipped.push(format!("{name}: {k}")),
                }
            }
        }
        if self.len() == n {
            self.skipped.push(format!("{name}: no supported settings"))
        }
        if self.len() > 2048 {
            return Err("Import up to 2,048 entries at a time.");
        }
        Ok(())
    }
    fn len(&self) -> usize {
        self.keys.len() + self.buttons.len() + self.notes.len() + self.skipped.len()
    }
}

fn input(path: &DrawingPath) -> Result<Input, &'static str> {
    let mut result = Input::default();
    if path.has_extension(".zip") {
        let bytes = crate::floor_import::decode(path, 0).ok_or(
            "Cannot read this ZIP. Use a local archive up to 64 MB, with up to 512 files.",
        )?;
        let entries =
            json::Owned::from_bytes(&bytes).ok_or("This ZIP contains no readable entries.")?;
        let entries = entries.view();
        for ext in ["xml", "toolbar", "json"] {
            let choices: Vec<_> = entries
                .children()
                .filter(|f| {
                    let name = string(f.text(c"name")).to_ascii_lowercase();
                    !f.text(c"text").is_empty() && name.ends_with(&format!(".{ext}"))
                })
                .collect();
            let chosen = if choices.len() > 1 {
                let rows = choices
                    .iter()
                    .enumerate()
                    .map(|(i, row)| {
                        ListChoice::new(
                            row.text(c"name"),
                            c"Choose one version for this workspace.",
                            i as i32,
                            true,
                        )
                    })
                    .collect();
                let ix = unsafe {
                    ChoicePrompt::new(
                        wide_str!("Choose Workspace File"),
                        rows,
                        0,
                        wide_str!("Use File"),
                    )
                    .show(null_mut())
                };
                if ix < 0 {
                    return Ok(Input::default());
                }
                choices.get(ix as usize)
            } else {
                choices.first()
            };
            if let Some(f) = chosen {
                result.read(&string(f.text(c"name")), &string(f.text(c"text")))?;
            }
        }
        for f in entries.children() {
            let name = string(f.text(c"name"));
            if !f.text(c"text").is_empty()
                && matches!(
                    &*name.rsplit('.').next().unwrap_or("").to_lowercase(),
                    "xml" | "toolbar" | "json"
                )
            {
                continue;
            }
            result.read(&name, &string(f.text(c"text")))?;
        }
    } else {
        let bytes =
            read_bounded_file(path.units(), 4 * 1024 * 1024).ok_or("Choose a file up to 4 MB.")?;
        result.read(
            &String::from_utf16_lossy(path_leaf(path.units())),
            std::str::from_utf8(&bytes).map_err(|_| "Use a UTF-8 text export.")?,
        )?;
    }
    Ok(result)
}

struct Review {
    draft: WorkspaceForm,
    rows: Vec<ListChoice>,
    notes: Vec<(CString, CString)>,
    changes: usize,
    conflicts: Vec<keys::Conflict>,
    released: usize,
}
impl Review {
    fn new(t: Tables, input: Input, drawing: PlanRef, view: &'static CStr) -> Self {
        let mut draft = WorkspaceForm::new(t.prefs);
        let mut rows = vec![];
        let mut changes = 0;
        let mut notes = vec![];
        let mut names: HashMap<String, Option<CString>> = HashMap::new();
        for a in t.library.field(c"actions").children() {
            for field in [c"label", c"toolbar"] {
                let name = norm(&string(a.text(field)));
                if !name.is_empty() {
                    let saved = names.entry(name).or_insert_with(|| Some(a.id().to_owned()));
                    if saved.as_deref() != Some(a.id()) {
                        *saved = None
                    }
                }
            }
        }
        let lookup = |name: &str| {
            let key = CString::new(name).ok()?;
            let id = if t.library.field(c"actions").find_id(&key).is_null() {
                names.get(&norm(name))?.clone()?
            } else {
                key
            };
            (toolbar_command(t.library, &id) > 0).then_some(id)
        };
        let mut report = |name: String, ok: bool, note: &str| {
            let state = if ok { "" } else { "   (skipped)" };
            let name = name.chars().take(160).collect::<String>() + state;
            let detail = format!("{}   {note}", if ok { "Ready" } else { "Skipped" });
            rows.push(ListChoice::new(
                &CString::new(name).unwrap_or_default(),
                &CString::new(detail).unwrap_or_default(),
                rows.len() as i32,
                true,
            ))
        };
        let shown = |name: &str| match lookup(name) {
            Some(id) => keys::action_name(t.library, &id),
            None => chief::title(name).to_owned(),
        };
        let assigned = keys::assign(t, &mut draft.current, &input, lookup);
        for ((name, keys), status) in input.keys.iter().zip(&assigned.rows) {
            let title = format!("{}   {keys}", shown(name));
            match status {
                keys::Status::Ready(note) => {
                    changes += 1;
                    report(title, true, format!("Keyboard shortcut. {note}").trim_end());
                }
                keys::Status::Conflict(note) => report(title + "   (conflict)", false, note),
                keys::Status::Skipped(note) => report(title, false, note),
            }
        }
        let native = input.configuration.is_some();
        if let Some((_, config)) = &input.configuration {
            draft
                .current
                .edit()
                .set_text(c"toolbarConfig", &CString::new(config.as_str()).unwrap());
        }
        let layout = if native {
            ToolbarLayout::new(t.library, config_id(draft.current.view()), c"plan")
        } else {
            ToolbarLayout::new(t.library, config_id(t.prefs), view)
        };
        let mut bars = ButtonLayout::read(t.library, draft.current.view(), &layout);
        let mut cameras = ButtonLayout::read(
            t.library,
            draft.current.view(),
            &ToolbarLayout::new(t.library, config_id(draft.current.view()), c"3d"),
        );
        let mut pages = ButtonLayout::read(
            t.library,
            draft.current.view(),
            &ToolbarLayout::new(t.library, config_id(draft.current.view()), c"layout"),
        );
        let mut materials = ButtonLayout::read(
            t.library,
            draft.current.view(),
            &ToolbarLayout::new(
                t.library,
                config_id(draft.current.view()),
                c"materials-list",
            ),
        );
        let mut touched = HashSet::new();
        for (name, label) in input.buttons {
            let bars = match name.as_str() {
                "pages" | "layoutViews" if native => &mut pages,
                "rendering" if native => &mut cameras,
                "materialsList" if native => &mut materials,
                _ => &mut bars,
            };
            let group = name
                .strip_prefix(&format!("{}:", string(&bars.key)))
                .unwrap_or(&name);
            let mut ok = false;
            let mut problem = if chief::is_unmapped(&label) {
                "HomeCraft has no matching tool. Choose Map Tool to assign one."
            } else {
                "Different view, or an unknown toolbar or tool."
            };
            let count = bars.count();
            if let Some(s) = bars.sections.iter_mut().find(|s| {
                string(&s.id) == group
                    || norm(&String::from_utf16_lossy(wide_content(&s.label))) == norm(group)
            }) {
                let key = CString::new(label.as_str()).unwrap_or_default();
                if let Some(id) = lookup(&label).or_else(|| {
                    (s.defaults.contains(&key)
                        || t.library
                            .property(c"toolbars.families")
                            .children()
                            .any(|g| g.is(c"family", &key)))
                    .then_some(key)
                }) {
                    let first = !touched.contains(&s.id);
                    problem = if !first && s.keys.contains(&id) {
                        "This tool is already on the toolbar."
                    } else {
                        "This toolbar is full."
                    };
                    if (count < BUTTON_LIMIT || first && !s.keys.is_empty())
                        && (first
                            || s.keys.len() < SECTION_LIMIT && !s.keys.contains(&id)
                            || id.to_bytes().starts_with(b"@"))
                    {
                        if first {
                            if native {
                                s.keys.retain(|key| key.to_bytes().starts_with(b"@"))
                            } else {
                                s.keys.clear();
                            }
                            touched.insert(s.id.clone());
                        }
                        // Built-in fields such as the saved view list stay in place.
                        if !s.keys.contains(&id) {
                            s.keys.push(id);
                        }
                        s.visible = true;
                        ok = true
                    }
                }
            }
            changes += usize::from(ok);
            report(
                format!("{name}   {}", shown(&label)),
                ok,
                if ok { "Toolbar button" } else { problem },
            );
        }
        if !touched.is_empty() {
            if native {
                if touched.contains(c"pages") || touched.contains(c"layoutViews") {
                    pages.write(draft.current.edit());
                }
                if touched.contains(c"rendering") {
                    cameras.write(draft.current.edit());
                }
                if touched.contains(c"materialsList") {
                    materials.write(draft.current.edit());
                }
            }
            // Shared toolbar visibility belongs to the active view.
            bars.write(draft.current.edit());
        }
        let mut existing: HashSet<_> = drawing
            .settings()
            .field(c"textMacros")
            .children()
            .map(|m| norm(&string(m.text(c"name"))))
            .collect();
        // Names the imported macros use but nobody defines yet.
        let defined: HashSet<_> = input
            .notes
            .iter()
            .map(|(name, _)| name.clone())
            .chain(
                drawing
                    .settings()
                    .field(c"textMacros")
                    .children()
                    .map(|m| string(m.text(c"name"))),
            )
            .chain(GLOBAL_MACROS.iter().map(|(name, _)| string(name)))
            .collect();
        for (name, value) in input.notes {
            let mut row = json::Owned::empty_object();
            let key = CString::new(name.as_str()).unwrap_or_default();
            let text = CString::new(value.as_str()).unwrap_or_default();
            row.edit().set_text(c"name", &key);
            row.edit().set_text(c"value", &text);
            let live = value.starts_with(crate::smart_macros::LIVE_SIGN);
            let blank = crate::standards::references(&text)
                .iter()
                .map(|used| string(used))
                .find(|used| !defined.contains(used));
            let ok = existing.len() < 1024
                && (!live || crate::smart_macros::live_source(&text).is_some())
                && crate::standards::transferable_macro(row.view())
                && existing.insert(norm(&name));
            if ok {
                notes.push((key, text))
            }
            let kind = if live {
                "Smart macro, follows the plan"
            } else {
                "Plan text macro"
            };
            let note = match blank {
                _ if !ok => "Reserved, existing or invalid text macro".to_owned(),
                Some(used) => format!("{kind}. Add a text macro named {used} for its missing part."),
                None => kind.to_owned(),
            };
            report(
                format!("{name}   {}", value.trim_start_matches(crate::smart_macros::LIVE_SIGN)),
                ok,
                &note,
            )
        }
        for skipped in input.skipped {
            report(
                skipped,
                false,
                "Skipped. This file, tool or expression needs manual conversion.",
            )
        }
        // These extra rows only inform. They have no import entry behind them.
        for name in input.fixed {
            report(name, true, "HomeCraft already uses this key for the same action.")
        }
        let released = assigned.released.len();
        for (name, note) in assigned.released {
            report(name, true, &note)
        }
        Self {
            draft,
            rows,
            changes,
            notes,
            conflicts: assigned.conflicts,
            released,
        }
    }
}

unsafe fn run() -> Result<(), &'static str> {
    let Some(mark) = (unsafe { PropertyMark::capture() }) else {
        return Ok(());
    };
    let Some(path) = (unsafe {
        choose_file(
            &[],
            false,
            "zip",
            "Workspace data\0*.zip;*.xml;*.csv;*.tsv;*.json;*.hotkeys;*.toolbar;*.toolbars;*.macros\0",
        )
    }) else {
        return Ok(());
    };
    let mut data = input(&path)?;
    if !unsafe { mark.current() } {
        return Ok(());
    }
    let mut selected = 0;
    let (mut review, stamp) = loop {
        if data.len() == 0 {
            return Ok(());
        }
        let mut review = unsafe {
            read_tables(|t| Review::new(t, data.clone(), PlanRef::from_raw(plan()), view_id()))
        }
        .ok_or("No workspace is available.")?;
        let stamp = unsafe { PlanRef::from_raw(app().prefs.get()) }
            .field(c"workspaces")
            .stamp(0);
        let ask = ChoicePrompt::new(
            wide_str!("Review Workspace Import"),
            std::mem::take(&mut review.rows),
            selected,
            wide_str!("Continue"),
        );
        let (i, action) = unsafe {
            ask.show_actions(
                null_mut(),
                Some([wide_str!("Map Tool..."), wide_str!("Skip Row")]),
            )
        };
        if i < 0 || !unsafe { mark.current() } {
            return Ok(());
        }
        if action == ChoiceButton::Primary {
            if !review.conflicts.iter().any(keys::Conflict::undecided) {
                break (review, stamp);
            }
            // Show the outcome in the review before anything is saved.
            unsafe { keys::resolve(review.conflicts, &mut data.choices) };
            if !unsafe { mark.current() } {
                return Ok(());
            }
            continue;
        }
        let index = i as usize;
        let a = data.keys.len();
        let b = a + data.buttons.len();
        if action == ChoiceButton::Right {
            if index < a {
                data.keys.remove(index);
            } else if index < b {
                data.buttons.remove(index - a);
            } else if index < b + data.notes.len() {
                data.notes.remove(index - b);
            } else if index < data.len() {
                data.skipped.remove(index - b - data.notes.len());
            }
            selected = i.min(data.len() as i32 - 1);
            continue;
        }
        if index >= b {
            unsafe { notice(wide_ptr!("Choose a shortcut or toolbar button to map.")) };
            selected = i;
            continue;
        }
        let (rows, ids) = unsafe {
            read_tables(|t| {
                let mut rows = Vec::new();
                let mut ids = Vec::new();
                for item in t.library.field(c"actions").children() {
                    if toolbar_command(t.library, item.id()) <= 0 {
                        continue;
                    }
                    rows.push(ListChoice::new(
                        item.text(c"label"),
                        item.text(c"path"),
                        ids.len() as i32,
                        true,
                    ));
                    ids.push(string(item.id()));
                }
                (rows, ids)
            })
        }
        .ok_or("Commands unavailable.")?;
        let id = unsafe {
            ChoicePrompt::new(
                wide_str!("Map to HomeCraft Command"),
                rows,
                0,
                wide_str!("Assign"),
            )
            .show(null_mut())
        };
        if !unsafe { mark.current() } {
            return Ok(());
        }
        if let Some(key) = ids.get(id as usize) {
            if index < a {
                data.keys[index].0 = key.clone()
            } else {
                data.buttons[index - a].1 = key.clone()
            }
        }
        selected = i;
    };
    if review.changes == 0 && review.notes.is_empty() {
        return Err("No supported changes. Use a CSV or JSON export with HomeCraft command names.");
    }
    let title = data
        .configuration
        .as_ref()
        .and_then(|(file, _)| file.rsplit_once('.'))
        .map(|(base, _)| base.chars().take(24).collect::<String>())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Imported".to_string());
    let mut name = CString::new(title.as_str()).unwrap_or_default();
    let mut i = 1;
    while review.draft.find(&name).is_some() {
        i += 1;
        name = CString::new(format!("{title} {i}")).unwrap();
    }
    let mut msg = String::new();
    if review.changes > 0 {
        review.draft.save(&name)?;
        let entries = if review.changes == 1 {
            "entry"
        } else {
            "entries"
        };
        msg += &format!(
            "Save {} workspace {entries} as '{}'? Use Customize > Workspaces to switch to it.\n\n",
            review.changes,
            string(&name)
        );
        if review.released > 0 {
            msg += &format!(
                "{} existing shortcut assignments change in this workspace. Your current shortcuts stay the same until you use it.\n\n",
                review.released
            );
        }
    }
    if !review.notes.is_empty() {
        msg += &format!(
            "Add {} text macros to the current plan? No scripts will run.",
            review.notes.len()
        );
    }
    if unsafe {
        native_prompt(
            app().main.get(),
            wide(&msg).as_mut_ptr(),
            wide_ptr!("Import Workspace"),
            36,
        )
    } != 6
        || !unsafe { mark.current() }
    {
        return Ok(());
    }
    if review.changes > 0
        && (unsafe { PlanRef::from_raw(app().prefs.get()) }
            .field(c"workspaces")
            .stamp(0)
            != stamp
            || !save_changes(|mut prefs| prefs.replace(c"workspaces", review.draft.saved)))
    {
        return Err("Could not save this workspace. Check for other edits or profile limits.");
    }
    if !review.notes.is_empty() {
        if !crate::standards::set_macros(unsafe { PlanEdit::from_raw(plan()) }, &review.notes) {
            return Err("Could not add the macros. Check the plan's macro limit.");
        }
        app().action.set(fixed_text(c"Import text macros"));
        unsafe { changed(true) }
    }
    Ok(())
}
pub(super) unsafe fn show() {
    if let Err(message) = unsafe { run() } {
        unsafe { notice(wide(message).as_mut_ptr()) }
    }
}

#[test]
fn mixed_export_recognizes_names_and_preserves_quoted_values() {
    let mut data = Input::default();
    data.read("set.csv","Type,Name,Value\nhotkey,Wall,Ctrl+Shift+F9\nmacro,detail,\"Brick, 4 in.\"\ntoolbar,File,file.open").unwrap();
    assert_eq!(data.notes[0].1, "Brick, 4 in.");
    data.read(
        "extra.json",
        r#"{"hotkeys":{"file.open":["Ctrl+O"]},"toolbars":{"Edit":["edit.undo"]}}"#,
    )
    .unwrap();
    assert_eq!(data.keys.len(), 2);
    assert_eq!(data.buttons.len(), 2);
    data.read("plan.plan", "").unwrap();
    assert_eq!(data.skipped.len(), 1);
}
