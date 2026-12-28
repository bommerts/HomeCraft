//! Fit imported shortcuts into a workspace draft. Built-in shortcuts give way
//! to an import. The user's own shortcuts only change if they choose that.
//! Nothing here edits the live preferences.
use super::*;
use crate::commands::{
    action_bindings, action_views, assign_keys, import_keys, key_command, view_names,
};

const VIEWS: usize = 4;
const LAYOUT_VIEW: u32 = 4;
/// Sequences run in the plan and 3D views.
const SEQUENCE_VIEWS: u32 = 3;

pub(super) struct Conflict {
    pub(super) id: String,
    title: String,
    options: [String; 2],
    /// The second option is a shortcut that the user set.
    mine: bool,
    /// Use the first option. None until the user has seen this conflict.
    first: Option<bool>,
}

#[derive(Clone)]
pub(super) enum Status {
    Ready(String),
    Conflict(String),
    Skipped(String),
}

pub(super) struct Assigned {
    pub(super) rows: Vec<Status>,
    pub(super) released: Vec<(String, String)>,
    pub(super) conflicts: Vec<Conflict>,
}

struct Entry {
    id: CString,
    command: i32,
    views: u32,
    /// Each shortcut, with the import row that it came from.
    keys: Vec<(CString, usize)>,
}

fn sequence(key: &CStr) -> bool {
    key.to_bytes().get(1) == Some(&b',')
}
fn same(a: &CStr, b: &CStr) -> bool {
    a.to_bytes().eq_ignore_ascii_case(b.to_bytes())
}
fn list(keys: &[CString]) -> String {
    if keys.is_empty() {
        return "no shortcut".into();
    }
    keys.iter().map(|k| string(k)).collect::<Vec<_>>().join(" or ")
}
pub(super) fn action_name(library: PlanRef, id: &CStr) -> String {
    let action = library.field(c"actions").find_id(id);
    let label = string(action.text(c"label"));
    if label.is_empty() {
        string(id)
    } else {
        label.trim_end_matches(['.', '\u{2026}']).to_owned()
    }
}

/// The action that gives a built-in shortcut to a command.
fn owner<'a>(library: PlanRef<'a>, prefs: PlanRef, command: i32, key: &CStr) -> Option<&'a CStr> {
    let mut fallback = None;
    for action in library.field(c"actions").children() {
        if crate::commands::command_for(library, action.id().to_bytes()) != command {
            continue;
        }
        if action_bindings(library, prefs, action.id())
            .iter()
            .any(|k| same(k, key))
        {
            return Some(action.id());
        }
        fallback.get_or_insert(action.id());
    }
    fallback
}

/// Assign the shortcuts to the draft and report on every import row.
pub(super) fn assign(
    t: Tables,
    draft: &mut json::Owned,
    input: &Input,
    lookup: impl Fn(&str) -> Option<CString>,
) -> Assigned {
    let library = t.library;
    let label = |id: &CStr| action_name(library, id);
    let mut rows = vec![Status::Skipped(String::new()); input.keys.len()];
    let mut conflicts: Vec<Conflict> = vec![];
    let mut entries: Vec<Entry> = vec![];
    let mut index: HashMap<CString, usize> = HashMap::new();
    for (row, (name, raw)) in input.keys.iter().enumerate() {
        let skip = |text: &str| Status::Skipped(text.into());
        let Some(id) = lookup(name) else {
            rows[row] = skip(if chief::is_unmapped(name) {
                "HomeCraft has no matching command. Choose Map Tool to assign one."
            } else {
                "Unknown command. Choose Map Tool to assign one."
            });
            continue;
        };
        let Some(keys) = import_keys(&CString::new(raw.as_str()).unwrap_or_default()) else {
            rows[row] = skip("HomeCraft cannot use this key combination.");
            continue;
        };
        let at = *index.entry(id.clone()).or_insert_with(|| {
            entries.push(Entry {
                command: crate::commands::command_for(library, id.to_bytes()),
                views: action_views(library, &id),
                id,
                keys: vec![],
            });
            entries.len() - 1
        });
        let entry = &mut entries[at];
        let mut added = false;
        // Two source commands can do the same job here and share a key.
        rows[row] = Status::Ready("Another row assigns the same shortcut.".into());
        for key in keys {
            if entry.keys.iter().any(|(k, _)| *k == key) {
                continue;
            }
            if entry.keys.len() == 4 {
                rows[row] = skip("A command can have up to four shortcuts.");
                break;
            }
            entry.keys.push((key, row));
            added = true;
        }
        if added {
            rows[row] = Status::Ready(String::new());
        }
    }

    // Two imported commands that use the same key in the same view.
    let mut used: HashMap<CString, Vec<usize>> = HashMap::new();
    for at in 0..entries.len() {
        for (key, row) in entries[at].keys.clone() {
            let holders = used.entry(key.clone()).or_default();
            let mut keep = true;
            for &other in holders.iter() {
                if entries[other].views & entries[at].views == 0
                    || entries[other].command == entries[at].command
                {
                    continue;
                }
                let Some(pos) = entries[other].keys.iter().position(|(k, _)| *k == key) else {
                    continue;
                };
                let id = format!(
                    "{}|{}|{}",
                    string(&key),
                    string(&entries[other].id),
                    string(&entries[at].id)
                );
                let names = [label(&entries[other].id), label(&entries[at].id)];
                let first = input.choices.get(&id).copied();
                let kept = usize::from(first == Some(false));
                let loser = if kept == 1 {
                    entries[other].keys.remove(pos).1
                } else {
                    keep = false;
                    row
                };
                rows[loser] = if first.is_some() {
                    Status::Skipped(format!("You gave {} to {}.", string(&key), names[kept]))
                } else {
                    Status::Conflict(format!(
                        "{} is also imported for {}. Choose Continue to pick one.",
                        string(&key),
                        names[0]
                    ))
                };
                conflicts.push(Conflict {
                    id,
                    title: string(&key),
                    options: names.map(|n| format!("Imported: {n}")),
                    mine: false,
                    first,
                });
                if !keep {
                    break;
                }
            }
            if keep {
                holders.push(at);
            } else {
                entries[at].keys.retain(|(k, _)| *k != key);
            }
        }
    }

    // The same command already has a shortcut that the user set.
    let custom = t.prefs.field(c"hotkeys");
    for entry in &mut entries {
        let own = custom.field(&entry.id);
        if own.is_null() || entry.keys.is_empty() {
            continue;
        }
        let keys: Vec<_> = entry.keys.iter().map(|(k, _)| k.clone()).collect();
        let own: Vec<_> = own.children().map(|k| k.as_text().to_owned()).collect();
        if own.len() == keys.len() && own.iter().all(|a| keys.iter().any(|b| same(a, b))) {
            continue;
        }
        let name = label(&entry.id);
        let id = format!("own|{}|{}", string(&entry.id), list(&keys));
        let first = input.choices.get(&id).copied();
        if first != Some(true) {
            for (_, row) in entry.keys.drain(..) {
                rows[row] = if first.is_some() {
                    Status::Skipped(format!("Kept your shortcut: {}.", list(&own)))
                } else {
                    Status::Conflict(format!(
                        "Your shortcut for {name} is {}. Choose Continue to pick one.",
                        list(&own)
                    ))
                };
            }
        }
        conflicts.push(Conflict {
            id,
            options: [
                format!("Imported: {}", list(&keys)),
                format!("Keep mine: {}", list(&own)),
            ],
            title: name,
            mine: true,
            first,
        });
    }

    // The key belongs to another command that the user assigned.
    let mut removed: Vec<(CString, CString)> = vec![];
    for at in 0..entries.len() {
        for (key, row) in entries[at].keys.clone() {
            for held in custom.children() {
                let Some(other) = held.key() else { continue };
                let replaced = index.get(other).is_some_and(|&i| !entries[i].keys.is_empty());
                if replaced
                    || other == entries[at].id.as_c_str()
                    || action_views(library, other) & entries[at].views == 0
                    || crate::commands::command_for(library, other.to_bytes())
                        == entries[at].command
                    || !held.children().any(|k| same(k.as_text(), &key))
                {
                    continue;
                }
                let id = format!(
                    "mine|{}|{}|{}",
                    string(&key),
                    string(other),
                    string(&entries[at].id)
                );
                let first = input.choices.get(&id).copied();
                let name = label(other);
                conflicts.push(Conflict {
                    id,
                    title: string(&key),
                    options: [
                        format!("Imported: {}", label(&entries[at].id)),
                        format!("Keep mine: {name}"),
                    ],
                    mine: true,
                    first,
                });
                if first == Some(true) {
                    removed.push((other.to_owned(), key.clone()));
                    continue;
                }
                entries[at].keys.retain(|(k, _)| *k != key);
                rows[row] = if first.is_some() {
                    Status::Skipped(format!("Kept your shortcut for {name}."))
                } else {
                    Status::Conflict(format!(
                        "You use {} for {name}. Choose Continue to pick one.",
                        string(&key)
                    ))
                };
                break;
            }
        }
    }
    for (id, key) in removed {
        let keys: Vec<_> = action_bindings(library, draft.view(), &id)
            .into_iter()
            .filter(|k| !same(k, &key))
            .collect();
        assign_keys(draft.edit(), &id, &keys);
    }

    // An unchanged built-in shortcut keeps its extra keys and views.
    let built_in = |prefs: PlanRef, entry: &Entry| {
        let current = action_bindings(library, prefs, &entry.id);
        current.len() == entry.keys.len()
            && entry.keys.iter().all(|(key, _)| {
                current.iter().any(|k| same(k, key))
                    && (0..VIEWS)
                        .filter(|&v| entry.views & !LAYOUT_VIEW & (1 << v) != 0)
                        .all(|v| key_command(library, prefs, v, key) == entry.command)
            })
    };
    entries.retain(|e| !e.keys.is_empty());
    for entry in &entries {
        if !built_in(t.prefs, entry) {
            let keys: Vec<_> = entry.keys.iter().map(|(k, _)| k.clone()).collect();
            assign_keys(draft.edit(), &entry.id, &keys);
        }
    }
    if input.native_keys {
        for entry in &entries {
            companion(library, custom, draft, entry);
        }
    }

    let mut released: Vec<(String, String)> = vec![];
    for entry in &entries {
        for (key, row) in &entry.keys {
            let mut notes = vec![];
            let mut lost: Vec<(i32, u32)> = vec![];
            for view in (0..VIEWS).filter(|v| entry.views & (1 << v) != 0) {
                let old = key_command(library, t.prefs, view, key);
                if old != 0
                    && old != entry.command
                    && key_command(library, draft.view(), view, key) == entry.command
                {
                    match lost.iter_mut().find(|(cmd, _)| *cmd == old) {
                        Some((_, views)) => *views |= 1 << view,
                        None => lost.push((old, 1 << view)),
                    }
                }
            }
            for (command, views) in lost {
                let Some(id) = owner(library, t.prefs, command, key) else {
                    continue;
                };
                let name = label(id);
                let moved = entries
                    .iter()
                    .find(|e| e.id.as_c_str() == id)
                    .map(|e| {
                        let keys: Vec<_> = e.keys.iter().map(|(k, _)| k.clone()).collect();
                        format!(" It now uses {}.", list(&keys))
                    })
                    .unwrap_or_default();
                notes.push(format!("Replaces {name}."));
                released.push((
                    format!("Released: {}   {name}", string(key)),
                    format!(
                        "{} now runs {} in {}.{moved}",
                        string(key),
                        label(&entry.id),
                        string(&view_names(views))
                    ),
                ));
            }
            if sequence(key) {
                if entry.views & !SEQUENCE_VIEWS != 0 {
                    notes.push("Works in Plan and 3D.".into());
                }
                let bytes = key.to_bytes();
                for end in (1..bytes.len()).step_by(3) {
                    let start = CString::new(&bytes[..end]).unwrap();
                    let command = (0..2)
                        .filter(|v| entry.views & (1 << v) != 0)
                        .map(|v| key_command(library, draft.view(), v, &start))
                        .find(|&cmd| cmd != 0);
                    if let Some(id) =
                        command.and_then(|cmd| owner(library, draft.view(), cmd, &start))
                    {
                        notes.push(format!(
                            "{} alone still runs {} after a short pause.",
                            string(&start),
                            label(id)
                        ));
                    }
                }
            }
            if let (Status::Ready(text), false) = (&mut rows[*row], notes.is_empty()) {
                for note in notes {
                    if !text.is_empty() {
                        text.push(' ');
                    }
                    *text += &note;
                }
            }
        }
    }
    Assigned {
        rows,
        released,
        conflicts,
    }
}

/// Give a layout's own drawing tool the same key. It never displaces a
/// shortcut that was imported or set by the user.
fn companion(library: PlanRef, custom: PlanRef, draft: &mut json::Owned, entry: &Entry) {
    let Some(id) = chief::companion(&entry.id) else {
        return;
    };
    let views = action_views(library, id);
    if !custom.field(id).is_null() || !draft.view().field(c"hotkeys").field(id).is_null() {
        return;
    }
    let mut keys = vec![];
    for (key, _) in &entry.keys {
        let taken = draft.view().field(c"hotkeys").children().any(|held| {
            held.key().is_some_and(|other| {
                other != entry.id.as_c_str() && action_views(library, other) & views != 0
            }) && held.children().any(|k| same(k.as_text(), key))
        });
        if !taken && (!sequence(key) || views & SEQUENCE_VIEWS != 0) {
            keys.push(key.clone());
        }
    }
    let current = action_bindings(library, draft.view(), id);
    if !keys.is_empty() && keys != current {
        assign_keys(draft.edit(), id, &keys);
    }
}

struct ConflictForm {
    rows: Vec<Conflict>,
    active: usize,
}

impl ConflictForm {
    fn fill(&self, w: DialogWindow<'_>, list: TextList<'_>) {
        let labels: Vec<_> = self
            .rows
            .iter()
            .map(|r| {
                let choice = &r.options[usize::from(r.first == Some(false))];
                wide(&format!("{}   {choice}", r.title))
            })
            .collect();
        list.refill(labels.iter().map(Vec::as_slice), 4, Some(self.active));
        self.show(w);
    }
    fn show(&self, w: DialogWindow<'_>) {
        let row = &self.rows[self.active];
        for (i, option) in row.options.iter().enumerate() {
            let id = 11 + i as i32;
            w.child_text(id, &wide(&option.replace('&', "&&")));
            w.check(id, (row.first == Some(true)) == (i == 0));
        }
    }
    unsafe fn dispatch(&mut self, w: DialogWindow<'_>, msg: u32, wp: u64, _: i64) -> i64 {
        if !w.is_live() || !matches!(msg, 272 | 273) {
            return 0;
        }
        // SAFETY: resource 257 has a standard single-selection list box.
        let Some(list) = (unsafe { TextList::attach(w, 10) }) else {
            return 0;
        };
        if msg == 272 {
            let mine = self.rows.iter().any(|r| r.mine);
            w.enable_child(13, mine);
            w.enable_child(14, mine);
            self.fill(w, list);
            w.focus_child(10);
            return 0;
        }
        match ((wp & 65535) as i32, (wp >> 16) as i32) {
            (id @ (1 | 2), _) => w.end(id == 1),
            (10, 1) => {
                if let Some(i) = list.selected(4, self.rows.len()) {
                    self.active = i;
                    self.show(w);
                }
            }
            (id @ (11 | 12), 0) => {
                let first = Some(id == 11);
                if self.rows[self.active].first != first {
                    self.rows[self.active].first = first;
                    self.fill(w, list);
                }
            }
            (id @ (13 | 14), 0) => {
                for row in self.rows.iter_mut().filter(|r| r.mine) {
                    row.first = Some(id == 13);
                }
                self.fill(w, list);
            }
            _ => return 0,
        }
        1
    }
}

/// Let the user settle every conflict. The user's own shortcuts are kept
/// unless they pick the imported one. False if they cancel.
pub(super) unsafe fn resolve(mut rows: Vec<Conflict>, choices: &mut HashMap<String, bool>) -> bool {
    let active = rows.iter().position(|r| r.first.is_none()).unwrap_or(0);
    if rows.is_empty() {
        return true;
    }
    for row in &mut rows {
        row.first.get_or_insert(!row.mine);
    }
    let form = ConflictForm { rows, active };
    let (ok, form) = unsafe { run_form(app().main.get(), 257, form, ConflictForm::dispatch) };
    if ok != 1 {
        return false;
    }
    choices.extend(form.rows.into_iter().map(|r| (r.id, r.first == Some(true))));
    true
}

impl Conflict {
    pub(super) fn undecided(&self) -> bool {
        self.first.is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAN: usize = 0;
    const MODEL: usize = 1;
    const LAYOUT: usize = 2;

    fn library() -> json::Owned {
        json::Owned::from_bytes(include_bytes!("../native/library.json")).unwrap()
    }
    fn chief(rows: &[(u32, &str)]) -> Input {
        let body: String = rows
            .iter()
            .map(|(id, key)| {
                format!("<command><id>{id}</id><keyCodes>{key}</keyCodes></command>")
            })
            .collect();
        let mut input = Input::default();
        input
            .read("keys.xml", &format!("<UserHotkeys>{body}</UserHotkeys>"))
            .unwrap();
        input
    }
    fn prefs(text: &str) -> json::Owned {
        json::Owned::from_bytes(text.as_bytes()).unwrap()
    }
    fn review(library: &json::Owned, prefs: &json::Owned, input: &Input) -> Review {
        let empty = json::Owned::empty_object();
        let tables = Tables {
            library: library.view(),
            prefs: prefs.view(),
        };
        Review::new(tables, input.clone(), empty.view(), c"plan")
    }
    /// Save the draft as a workspace, then use it like the Workspaces dialog.
    fn activate(prefs: &mut json::Owned, mut review: Review) {
        let i = review.draft.save(c"Imported").unwrap();
        let settings = review.draft.saved.view().at(i).field(c"settings");
        apply_snapshot(prefs.edit(), settings);
    }

    #[test]
    fn imported_keys_run_the_right_commands_in_each_view() {
        let lib = library();
        let mut live = prefs("{}");
        let input = chief(&[
            (21000, "Ctrl+F"),
            (683, "Ctrl+0"),
            (394, "Shift+G"),
            (757, "D, M"),
            (360, "W, A"),
            (240, "Shift+M"),
            (20056, "Shift+M"),
            (202, "L"),
            (492, "L"),
            (404, "F6"),
            (20151, "Esc"),
            (99999, "G"),
        ]);
        let result = review(&lib, &live, &input);
        assert_eq!((result.changes, result.conflicts.len()), (10, 0));
        // Build Foundation and the orthographic overview gave up their keys.
        assert_eq!(result.released, 2);
        assert_eq!(live.view().count(), 0);
        activate(&mut live, result);
        let run = |view, key: &CStr| key_command(lib.view(), live.view(), view, key);
        let id = |name: &str| crate::commands::command_for(lib.view(), name.as_bytes());
        for view in 0..VIEWS {
            assert_eq!(run(view, c"Ctrl+F"), id("edit.findReplace"));
            assert_eq!(run(view, c"Ctrl+0"), id("foundation.build"));
            assert_eq!(run(view, c"Shift+G"), id("cameras.floorOverview"));
        }
        assert_eq!(run(PLAN, c"D, M"), id("dim-point-to-point"));
        assert_eq!(run(PLAN, c"W, A"), id("wall"));
        assert_eq!((run(MODEL, c"D, M"), run(PLAN, c"D, X")), (0, 0));
        // The same key works for different commands in different views.
        assert_eq!(run(PLAN, c"Shift+M"), id("levels.down"));
        assert_eq!(run(LAYOUT, c"Shift+M"), id("layout.nextSheet"));
        assert_eq!(run(PLAN, c"L"), id("cad-line"));
        assert_eq!(run(MODEL, c"L"), id("view3d.moveLeft"));
        assert_eq!(run(LAYOUT, c"L"), id("layout.draw.line"));
        assert_eq!(run(LAYOUT, c"F6"), id("layout.fitSheet"));
        assert_eq!(run(PLAN, c"Shift+Q"), 0);
        // Unrelated defaults stay, including the extra keys of a shared one.
        assert_eq!(run(PLAN, c"Ctrl+S"), id("file.save"));
        assert_eq!(run(PLAN, c"PageDown"), id("levels.down"));
    }

    #[test]
    fn your_own_shortcuts_change_only_if_you_choose_that() {
        let lib = library();
        let live = prefs(r#"{"hotkeys":{"door":["Ctrl+J","F11"],"wall":["K"]}}"#);
        let before = live.view().stamp(0);
        let mut input = chief(&[(21000, "Ctrl+J"), (360, "W, A"), (341, "F11")]);
        let result = review(&lib, &live, &input);
        assert_eq!((result.changes, result.conflicts.len()), (0, 3));
        assert!(result.conflicts.iter().all(|c| c.mine && c.undecided()));
        let id = |name: &str| crate::commands::command_for(lib.view(), name.as_bytes());
        let ids: Vec<_> = result.conflicts.iter().map(|c| c.id.clone()).collect();
        for (first, count) in [(false, 0), (true, 3)] {
            input.choices = ids.iter().map(|id| (id.clone(), first)).collect();
            let result = review(&lib, &live, &input);
            assert_eq!(result.changes, count);
            assert!(!result.conflicts.iter().any(Conflict::undecided));
            let mut used = live.view().duplicate().unwrap();
            activate(&mut used, result);
            let run = |key: &CStr| key_command(lib.view(), used.view(), PLAN, key);
            let door = id("door");
            let expected = if first {
                (id("edit.findReplace"), id("window"), id("wall"), id("cad-circle"))
            } else {
                (door, door, 0, id("wall"))
            };
            assert_eq!(
                (run(c"Ctrl+J"), run(c"F11"), run(c"W, A"), run(c"K")),
                expected
            );
        }
        assert_eq!(live.view().stamp(0), before);
    }

    #[test]
    fn two_imported_commands_cannot_share_a_key() {
        let lib = library();
        let live = prefs("{}");
        let mut input = chief(&[(360, "F11"), (335, "F11"), (335, "F10"), (341, "Num+*")]);
        let result = review(&lib, &live, &input);
        assert_eq!((result.changes, result.conflicts.len()), (2, 1));
        assert!(!result.conflicts[0].mine);
        let id = result.conflicts[0].id.clone();
        for (first, name) in [(true, "wall"), (false, "door")] {
            input.choices.insert(id.clone(), first);
            let result = review(&lib, &live, &input);
            assert_eq!(result.changes, 2);
            let mut used = prefs("{}");
            activate(&mut used, result);
            assert_eq!(
                key_command(lib.view(), used.view(), PLAN, c"F11"),
                crate::commands::command_for(lib.view(), name.as_bytes())
            );
            assert_eq!(
                key_command(lib.view(), used.view(), PLAN, c"F10"),
                crate::commands::command_for(lib.view(), b"door")
            );
        }
    }

    #[test]
    fn sequences_explain_the_single_key_they_delay() {
        let lib = library();
        let mut draft = json::Owned::empty_object();
        let live = prefs("{}");
        let input = chief(&[(360, "W, A"), (21000, "E, F")]);
        let tables = Tables {
            library: lib.view(),
            prefs: live.view(),
        };
        let result = assign(tables, &mut draft, &input, |name| CString::new(name).ok());
        let Status::Ready(note) = &result.rows[0] else {
            panic!("not ready");
        };
        assert!(note.contains("W alone still runs Draw Line"), "{note}");
        let Status::Ready(note) = &result.rows[1] else {
            panic!("not ready");
        };
        assert!(note.contains("Works in Plan and 3D"), "{note}");
    }
}
