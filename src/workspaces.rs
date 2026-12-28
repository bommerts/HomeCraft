//! Per-view toolbar buttons and named, machine-local workspaces.
//! The editor only handles IDs. A saved layout cannot inject native commands.
use super::*;

const BUTTON_LIMIT: usize = 160;
const SECTION_LIMIT: usize = 48;
const WORKSPACE_LIMIT: i32 = 16;
const WORKSPACE_BYTES: usize = 512 * 1024;
const FIELDS: &[&CStr] = &[
    c"toolbarButtons",
    c"toolbarArrangement",
    c"toolbarsHidden",
    c"toolbarConfig",
    c"toolbarMode",
    c"toolbarButtonSize",
    c"lastChildTools",
    c"showToolbars",
    c"sideWindows",
    c"showSidebar",
    c"showStatusBar",
    c"hotkeyPreset",
    c"hotkeys",
];

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn button_key(item: PlanRef<'_>) -> CString {
    if item.has(c"control") {
        CString::new(format!("@{}", item.text(c"control").to_string_lossy())).unwrap()
    } else if item.has(c"family") {
        item.text(c"family").to_owned()
    } else {
        item.as_text().to_owned()
    }
}

fn button_item(key: &CStr) -> json::Owned {
    let mut item = json::Owned::empty_object();
    if let Some(name) = key.to_bytes_with_nul().strip_prefix(b"@") {
        item.edit()
            .set_text(c"control", CStr::from_bytes_with_nul(name).unwrap());
    } else if key.to_bytes().starts_with(b"family.") {
        item.edit().set_text(c"family", key);
    } else {
        return json::Owned::text(key);
    }
    item
}

struct Section {
    id: CString,
    label: Vec<u16>,
    defaults: Vec<CString>,
    keys: Vec<CString>,
    visible: bool,
}

pub(super) struct ButtonLayout {
    key: CString,
    sections: Vec<Section>,
}

impl ButtonLayout {
    pub(super) fn read(
        library: PlanRef<'_>,
        prefs: PlanRef<'_>,
        layout: &ToolbarLayout<'_>,
    ) -> Self {
        let saved = prefs.field(c"toolbarButtons").field(&layout.key);
        let mut sections = vec![];
        for group in layout.sections().take(48) {
            let defaults: Vec<_> = group.field(c"items").children().map(button_key).collect();
            let row = saved.field(group.id());
            let mut keys = vec![];
            if row.kind() == ARRAY && row.count() <= SECTION_LIMIT as i32 {
                for field in row.children() {
                    let key = field.as_text();
                    let ok = defaults.iter().any(|entry| entry.as_c_str() == key)
                        || library
                            .property(c"toolbars.families")
                            .children()
                            .any(|f| f.is(c"family", key))
                        || (!key.is_empty()
                            && !library.field(c"actions").find_id(key).is_null()
                            && toolbar_command(library, key) != 0);
                    if !ok || keys.iter().any(|k: &CString| k.as_c_str() == key) {
                        keys.clear();
                        break;
                    }
                    keys.push(key.to_owned());
                }
            }
            if keys.is_empty() && !(row.kind() == ARRAY && row.count() == 0) {
                keys.clone_from(&defaults);
            }
            sections.push(Section {
                id: group.id().to_owned(),
                label: wide(&group.text(c"label").to_string_lossy()),
                defaults,
                keys,
                visible: !hidden_bar(prefs.field(c"toolbarsHidden"), group.id()),
            });
        }
        let mut result = Self {
            key: layout.key.clone(),
            sections,
        };
        if result.count() > BUTTON_LIMIT {
            for section in &mut result.sections {
                section.keys.clone_from(&section.defaults);
            }
        }
        result
    }

    fn count(&self) -> usize {
        self.sections.iter().map(|s| s.keys.len()).sum()
    }

    pub(super) fn build(&self, spec: PlanRef<'_>) -> Option<json::Owned> {
        let section = self
            .sections
            .iter()
            .find(|s| s.id.as_c_str() == spec.id())?;
        if section.keys.is_empty() {
            return None;
        }
        let mut result = spec.duplicate()?;
        if section.keys != section.defaults {
            let mut items = json::Owned::empty_array();
            for key in &section.keys {
                items.edit().append_owned(button_item(key));
            }
            result.edit().replace(c"items", items);
        }
        Some(result)
    }

    fn write(&self, mut prefs: PlanEdit<'_>) {
        let mut changes = json::Owned::empty_object();
        for s in &self.sections {
            if s.keys != s.defaults {
                changes
                    .edit()
                    .set_strings(&s.id, s.keys.iter().map(CString::as_c_str));
            }
            if hidden_bar(prefs.view().field(c"toolbarsHidden"), &s.id) == s.visible {
                toggle_bar(prefs.reborrow(), &s.id);
            }
        }
        if changes.view().count() == 0 {
            prefs.field(c"toolbarButtons").unset(&self.key);
            if prefs.view().field(c"toolbarButtons").count() == 0 {
                prefs.unset(c"toolbarButtons");
            }
        } else {
            prefs
                .ensure_object(c"toolbarButtons")
                .replace(&self.key, changes);
        }
    }
}

struct Choice {
    key: CString,
    title: Vec<u16>,
    search: String,
}

impl Choice {
    fn new(key: &CStr, title: String, extra: &str) -> Self {
        Self {
            key: key.to_owned(),
            title: wide(&title),
            search: format!("{title} {extra}").to_lowercase(),
        }
    }
}

struct ToolbarForm {
    layout: ButtonLayout,
    choices: Vec<Choice>,
    shown: Vec<usize>,
    active: usize,
    title: Vec<u16>,
}

impl ToolbarForm {
    fn new(tables: Tables<'_>) -> Self {
        let Tables { library, prefs } = tables;
        let layout = ToolbarLayout::current(library, prefs);
        let layout = ButtonLayout::read(library, prefs, &layout);
        let mut choices = vec![];
        for a in library.field(c"actions").children() {
            if toolbar_command(library, a.id()) == 0 || a.text(c"label").is_empty() {
                continue;
            }
            let label = a.text(c"label").to_string_lossy();
            let menu = a.text(c"menu").to_string_lossy();
            let extra = [c"aliases", c"hint", c"search", c"path"]
                .map(|k| a.text(k).to_string_lossy())
                .join(" ");
            choices.push(Choice::new(a.id(), format!("{label}  ({menu})"), &extra));
        }
        for group in library.property(c"toolbars.families").children() {
            choices.push(Choice::new(
                group.text(c"family"),
                format!("{}  (tool group)", group.text(c"label").to_string_lossy()),
                "flyout palette",
            ));
        }
        for key in layout.sections.iter().flat_map(|s| &s.defaults) {
            if choices.iter().any(|c| c.key == *key) {
                continue;
            }
            let label = match key.to_bytes() {
                b"@search" => "Tool Search field",
                b"@viewTab" => "Select Current Tab",
                b"@planView" => "Saved Plan View",
                b"@floor" => "Current Floor",
                b"panel.layers" => "Active Layer Display Options",
                _ => key.to_str().unwrap_or_default(),
            };
            choices.push(Choice::new(key, label.into(), ""));
        }
        choices.sort_by(|a, b| a.search.cmp(&b.search));
        let view = match view_id().to_bytes() {
            b"plan" => "Plan",
            b"3d" => "3D",
            b"layout" => "Layout",
            _ => "Materials List",
        };
        let config = library
            .property(c"toolbars.configs")
            .find_id(config_id(prefs));
        let title = wide(&format!(
            "Customize Toolbars - {view} - {}",
            config.text(c"label").to_string_lossy()
        ));
        Self {
            layout,
            choices,
            active: 0,
            shown: vec![],
            title,
        }
    }

    fn section(&self) -> &Section {
        &self.layout.sections[self.active]
    }

    fn filter(&mut self, window: DialogWindow<'_>, list: TextList<'_>) {
        let mut buffer = [0; 256];
        let query =
            String::from_utf16_lossy(window.read_child(10, &mut buffer).unwrap_or_default())
                .to_lowercase();
        let section = &self.layout.sections[self.active];
        self.shown = self
            .choices
            .iter()
            .enumerate()
            .filter(|(_, c)| {
                (!c.key.to_bytes().starts_with(b"@") || section.defaults.contains(&c.key))
                    && query.split_whitespace().all(|s| c.search.contains(s))
            })
            .map(|(i, _)| i)
            .collect();
        list.refill(
            self.shown.iter().map(|&i| self.choices[i].title.as_slice()),
            1,
            Some(0),
        );
    }

    fn fill(&self, window: DialogWindow<'_>, list: TextList<'_>, index: usize) {
        let section = self.section();
        window.check(18, section.visible);
        let labels: Vec<_> = section
            .keys
            .iter()
            .map(|key| {
                self.choices
                    .iter()
                    .find(|c| c.key == *key)
                    .map(|c| c.title.clone())
                    .unwrap_or_else(|| wide(&key.to_string_lossy()))
            })
            .collect();
        list.refill(
            labels.iter().map(Vec::as_slice),
            2,
            Some(index.min(labels.len().saturating_sub(1))),
        );
    }

    fn selected(&self, list: TextList<'_>) -> Option<&Choice> {
        self.choices
            .get(*self.shown.get(list.selected(1, self.shown.len())?)?)
    }

    fn buttons(&self, w: DialogWindow<'_>, available: TextList<'_>, current: TextList<'_>) {
        let s = self.section();
        let i = current.selected(2, s.keys.len());
        let full = self.layout.count() >= BUTTON_LIMIT || s.keys.len() >= SECTION_LIMIT;
        let duplicate = self
            .selected(available)
            .is_some_and(|c| s.keys.contains(&c.key));
        w.enable_child(
            14,
            !full && !duplicate && self.selected(available).is_some(),
        );
        w.enable_child(15, i.is_some());
        w.enable_child(16, i.is_some_and(|n| n > 0));
        w.enable_child(17, i.is_some_and(|n| n + 1 < s.keys.len()));
        w.enable_child(
            19,
            (s.keys != s.defaults || !s.visible)
                && self.layout.count() - s.keys.len() + s.defaults.len() <= BUTTON_LIMIT,
        );
        let hint = if full {
            "This view holds up to 160 buttons, with up to 48 on each toolbar."
        } else if duplicate {
            "This command is already on the selected toolbar."
        } else if s.keys.is_empty() {
            "An empty toolbar stays hidden until you add a command or restore its defaults."
        } else {
            "Double-click to add or remove a command. Your changes apply to this view and configuration."
        };
        w.child_text(20, &wide(hint));
    }

    unsafe fn dispatch(&mut self, w: DialogWindow<'_>, msg: u32, wp: u64, _: i64) -> i64 {
        if !w.is_live() || !matches!(msg, 272 | 273) {
            return 0;
        }
        // SAFETY: resource 238 uses standard single-selection list boxes.
        let Some(available) = (unsafe { TextList::attach(w, 11) }) else {
            return 0;
        };
        let Some(current) = (unsafe { TextList::attach(w, 13) }) else {
            return 0;
        };
        if msg == 272 {
            w.title(&self.title);
            w.edit_limit(10, 255);
            unsafe {
                w.edit_cue(10, wide_str!("Find a command or tool group"));
            }
            w.combo(
                12,
                self.layout.sections.iter().map(|s| s.label.as_slice()),
                0,
            );
            self.filter(w, available);
            self.fill(w, current, 0);
            self.buttons(w, available, current);
            w.focus_edit(10, false);
            return 0;
        }
        let (id, notice) = ((wp & 65535) as i32, (wp >> 16) as i32);
        let index = current.selected(2, self.section().keys.len());
        match (id, notice) {
            (1 | 2, _) => {
                w.end(id == 1);
                return 1;
            }
            (10, 768) => self.filter(w, available),
            (12, 1) => {
                if let Some(i) = w
                    .combo_index(12)
                    .map(|v| v as usize)
                    .filter(|&i| i < self.layout.sections.len())
                {
                    self.active = i;
                    self.filter(w, available);
                    self.fill(w, current, 0);
                }
            }
            (11 | 13, 1) => {}
            (14, 0) | (11, 2) => {
                let Some(key) = self.selected(available).map(|c| c.key.clone()) else {
                    return 1;
                };
                if self.layout.count() >= BUTTON_LIMIT {
                    return 1;
                }
                let section = &mut self.layout.sections[self.active];
                if section.keys.len() < SECTION_LIMIT && !section.keys.contains(&key) {
                    section.keys.push(key);
                    section.visible = true;
                    self.fill(w, current, self.section().keys.len() - 1);
                }
            }
            (15..=17, 0) | (13, 2) => {
                let Some(i) = index else {
                    return 1;
                };
                let keys = &mut self.layout.sections[self.active].keys;
                let select = match id {
                    16 if i > 0 => {
                        keys.swap(i, i - 1);
                        i - 1
                    }
                    17 if i + 1 < keys.len() => {
                        keys.swap(i, i + 1);
                        i + 1
                    }
                    13 | 15 => {
                        keys.remove(i);
                        i
                    }
                    _ => return 1,
                };
                self.fill(w, current, select);
            }
            (18, 0) => self.layout.sections[self.active].visible = w.checked(18),
            (19, 0) if w.child_enabled(19) => {
                let section = &mut self.layout.sections[self.active];
                section.keys.clone_from(&section.defaults);
                section.visible = true;
                self.fill(w, current, 0);
            }
            _ => return 0,
        }
        self.buttons(w, available, current);
        1
    }
}

fn snapshot(prefs: PlanRef<'_>) -> json::Owned {
    let mut out = json::Owned::empty_object();
    for &name in FIELDS {
        out.edit().copy_field(prefs, name);
    }
    out
}

fn apply_snapshot(mut prefs: PlanEdit<'_>, settings: PlanRef<'_>) {
    for &name in FIELDS {
        if settings.has(name) {
            prefs.copy_field(settings, name);
        } else {
            prefs.unset(name);
        }
    }
}

struct WorkspaceForm {
    saved: json::Owned,
    current: json::Owned,
    apply: Option<json::Owned>,
    changed: bool,
}

impl WorkspaceForm {
    fn new(prefs: PlanRef<'_>) -> Self {
        let list = prefs.field(c"workspaces");
        let saved = if list.kind() == ARRAY && list.count() <= WORKSPACE_LIMIT {
            list.duplicate().unwrap()
        } else {
            json::Owned::empty_array()
        };
        Self {
            saved,
            current: snapshot(prefs),
            apply: None,
            changed: false,
        }
    }
    fn find(&self, name: &CStr) -> Option<i32> {
        let key = name.to_string_lossy().to_lowercase();
        (0..self.saved.view().count()).find(|&i| {
            self.saved
                .view()
                .at(i)
                .text(c"name")
                .to_string_lossy()
                .to_lowercase()
                == key
        })
    }
    fn save(&mut self, name: &CStr) -> Result<i32, &'static str> {
        if name.is_empty() || name.to_string_lossy().encode_utf16().count() > 64 {
            return Err("Enter a workspace name of up to 64 characters.");
        }
        let index = self.find(name);
        if index.is_none() && self.saved.view().count() >= WORKSPACE_LIMIT {
            return Err("You can keep 16 workspaces. Replace an existing one or delete one first.");
        }
        let mut copy = self.saved.view().duplicate().unwrap();
        let mut entry = json::Owned::empty_object();
        entry.edit().set_text(c"name", name);
        entry.edit().copy_value(c"settings", self.current.view());
        let i = if let Some(i) = index {
            copy.edit().exchange(i, entry);
            i
        } else {
            copy.edit().append_owned(entry);
            copy.view().count() - 1
        };
        if copy.view().encode_bounded(WORKSPACE_BYTES).is_none() {
            return Err(
                "Saved workspaces are limited to 512 KB. Delete an unused workspace first.",
            );
        }
        self.saved = copy;
        self.changed = true;
        Ok(i)
    }

    fn fill(&self, list: TextList<'_>, i: usize) {
        let names: Vec<_> = self
            .saved
            .view()
            .children()
            .map(|v| wide(&v.text(c"name").to_string_lossy()))
            .collect();
        list.refill(
            names.iter().map(Vec::as_slice),
            3,
            Some(i.min(names.len().saturating_sub(1))),
        );
    }

    unsafe fn dispatch(&mut self, w: DialogWindow<'_>, msg: u32, wp: u64, _: i64) -> i64 {
        if !w.is_live() || !matches!(msg, 272 | 273) {
            return 0;
        }
        // SAFETY: regular list box in resource 239. The modal registration
        // blocks recursive edits while a confirmation is open.
        let Some(list) = (unsafe { TextList::attach(w, 12) }) else {
            return 0;
        };
        let count = self.saved.view().count() as usize;
        if msg == 272 {
            w.edit_limit(10, 64);
            unsafe {
                w.edit_cue(10, wide_str!("For example, Construction documents"));
            }
            self.fill(list, 0);
            w.enable_child(1, count > 0);
            w.enable_child(13, count > 0);
            w.focus_edit(10, false);
            return 0;
        }
        let id = (wp & 65535) as i32;
        let notice = (wp >> 16) as i32;
        let index = list.selected(3, count).map(|v| v as i32);
        let confirm = |message: &str| {
            let mut text = wide(message);
            (unsafe {
                native_prompt(
                    w.handle,
                    text.as_mut_ptr(),
                    wide_ptr!("Workspaces"),
                    4 | 32 | 256,
                )
            }) == 6
                && w.is_live()
        };
        match (id, notice) {
            (2, _) => w.end(false),
            (12, 1) => {
                if let Some(i) = index {
                    w.child_text(
                        10,
                        &wide(&self.saved.view().at(i).text(c"name").to_string_lossy()),
                    );
                }
            }
            (11, 0) => {
                let mut buffer = [0; 65];
                let input =
                    String::from_utf16_lossy(w.read_child(10, &mut buffer).unwrap_or_default());
                let name = CString::new(input.trim()).unwrap_or_default();
                if self.find(&name).is_some()
                    && !confirm("Replace the saved workspace with the current settings?")
                {
                    return 1;
                }
                match self.save(&name) {
                    Ok(i) => {
                        self.fill(list, i as usize);
                        w.enable_child(1, true);
                        w.enable_child(13, true);
                        w.focus_edit(10, true);
                    }
                    Err(message) => {
                        let mut text = wide(message);
                        unsafe {
                            native_prompt(w.handle, text.as_mut_ptr(), wide_ptr!("Workspaces"), 48);
                        }
                    }
                }
            }
            (1, _) | (12, 2) => {
                if let Some(i) = index {
                    let settings = self.saved.view().at(i).field(c"settings");
                    if settings.kind() == OBJECT {
                        self.apply = settings.duplicate();
                        w.end(true);
                    }
                }
            }
            (13, 0) => {
                if let Some(i) = index {
                    if confirm("Delete this workspace? Your current settings will stay in place.") {
                        self.saved.edit().remove(i);
                        self.changed = true;
                        self.fill(list, i as usize);
                        w.child_text(10, wide_str!(""));
                        w.enable_child(1, count > 1);
                        w.enable_child(13, count > 1);
                    }
                }
            }
            _ => return 0,
        }
        1
    }
}

/// Only the requested fields are replaced. Window placement and other
/// preferences may have changed independently while the form was open.
pub(crate) fn save_changes(edit: impl FnOnce(PlanEdit<'_>)) -> bool {
    let Some(Some(mut draft)) = (unsafe { read_tables(|t| t.prefs.duplicate()) }) else {
        return false;
    };
    edit(draft.edit());
    if !persist_preferences(draft.view()) {
        return false;
    }
    // SAFETY: the write is synchronous and no dialog or editor borrow is live.
    unsafe { edit_prefs(|mut prefs, _| prefs.replace_contents(draft)).unwrap_or(false) }
}

pub(super) fn customize(cmd: i32) {
    if !on_editor_thread() || preferences_active() {
        return;
    }
    let _guard = EditorGuard::enter();
    let mut fields = json::Owned::empty_object();
    for &name in FIELDS.iter().chain([c"workspaces"].iter()) {
        fields.edit().set_flag(name, true);
    }
    // SAFETY: forms own the data they display. The revision only retains
    // identity and hashes and never borrows the live preferences.
    let Some(revision) = (unsafe {
        read_tables(|t| {
            ProfileRevision::capture_fields(ProfileFile::Settings, t.prefs, fields.view())
        })
    }) else {
        return;
    };
    let current = || unsafe { revision.current_fields(fields.view()) };
    let saved = if cmd == CUSTOM_TOOLBARS {
        let Some(edit) = (unsafe { read_tables(ToolbarForm::new) }) else {
            return;
        };
        if edit.layout.sections.is_empty() {
            return;
        }
        let (ok, edit) = unsafe { run_form(app().main.get(), 238, edit, ToolbarForm::dispatch) };
        if ok != 1 {
            return;
        }
        current() && save_changes(|prefs| edit.layout.write(prefs))
    } else {
        let Some(edit) = (unsafe { read_tables(|t| WorkspaceForm::new(t.prefs)) }) else {
            return;
        };
        let (result, edit) =
            unsafe { run_form(app().main.get(), 239, edit, WorkspaceForm::dispatch) };
        if result < 0 || (!edit.changed && edit.apply.is_none()) {
            return;
        }
        current()
            && save_changes(|mut prefs| {
                if let Some(settings) = edit.apply {
                    apply_snapshot(prefs.reborrow(), settings.view());
                }
                if edit.changed {
                    if edit.saved.view().count() > 0 {
                        prefs.replace(c"workspaces", edit.saved);
                    } else {
                        prefs.unset(c"workspaces");
                    }
                }
            })
    };
    if !editor_available() {
        return;
    }
    if !saved {
        unsafe {
            notice(wide_ptr!(
                "Could not save these settings. Check the profile size or reopen the editor if the settings changed."
            ));
        }
        return;
    }
    unsafe {
        preferences_apply();
        arrange_windows();
        update_ui();
        redraw();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toolbar_edits_round_trip_without_changing_other_views_or_losing_controls() {
        let library = json::Owned::from_bytes(include_bytes!("../native/library.json")).unwrap();
        let mut prefs = json::Owned::empty_object();
        let plan = ToolbarLayout::new(library.view(), c"default", c"plan");
        let camera = ToolbarLayout::new(library.view(), c"default", c"3d");
        let mut layout = ButtonLayout::read(library.view(), prefs.view(), &plan);
        let original = layout.sections[0].keys.clone();
        layout.sections[0].keys.remove(1);
        layout.sections[0]
            .keys
            .insert(0, c"cad.detailManagement".to_owned());
        layout.sections[0].keys.swap(1, 2);
        layout.sections[1].visible = false;
        layout.write(prefs.edit());
        let next = ButtonLayout::read(library.view(), prefs.view(), &plan);
        assert_eq!(next.sections[0].keys, layout.sections[0].keys);
        assert!(!next.sections[1].visible);
        let group = next.build(plan.sections().next().unwrap()).unwrap();
        assert_eq!(
            group.view().field(c"items").at(0).as_text(),
            c"cad.detailManagement"
        );
        assert_eq!(
            ButtonLayout::read(library.view(), prefs.view(), &camera).sections[0].keys,
            original
        );
        for key in [c"@floor", c"family.wall", c"file.save"] {
            assert_eq!(button_key(button_item(key).view()), key);
        }
        layout.sections[0].keys = original;
        layout.write(prefs.edit());
        assert!(!prefs.view().has(c"toolbarButtons"));
    }

    #[test]
    fn workspace_restore_is_scoped_bounded_and_case_insensitive() {
        let mut prefs = json::Owned::from_bytes(
            br#"{"toolbarConfig":"extended","sideWindows":{"v":1},"hotkeys":{"wall":["K"]},
                 "recentFiles":["secret"],"workspaces":[]}"#,
        )
        .unwrap();
        let mut form = WorkspaceForm::new(prefs.view());
        assert!(
            !form.current.view().has(c"recentFiles") && !form.current.view().has(c"workspaces")
        );
        assert_eq!(form.save(c"Office"), Ok(0));
        assert_eq!(form.save(c"OFFICE"), Ok(0));
        for i in 1..WORKSPACE_LIMIT {
            assert_eq!(form.save(&CString::new(i.to_string()).unwrap()), Ok(i));
        }
        assert!(form.save(c"Overflow").is_err());
        prefs.edit().unset(c"hotkeys");
        prefs.edit().set_flag(c"showSidebar", false);
        apply_snapshot(prefs.edit(), form.saved.view().at(0).field(c"settings"));
        assert_eq!(prefs.view().field(c"recentFiles").count(), 1);
        assert!(!prefs.view().has(c"showSidebar"));
        assert_eq!(prefs.view().property(c"hotkeys.wall").at(0).as_text(), c"K");
        assert_eq!(prefs.view().property(c"sideWindows.v").scalar_number(), 1.);
    }
}

#[path = "workspace_import.rs"]
mod transfer;

struct GuideRow {
    key: CString,
    title: Vec<u16>,
    info: Vec<u16>,
    search: String,
    groups: Vec<usize>,
    cmd: i32,
}

struct Guide {
    groups: Vec<Vec<u16>>,
    rows: Vec<GuideRow>,
    shown: Vec<usize>,
    chosen: Option<usize>,
}

fn advice(id: &CStr) -> &'static str {
    match id.to_bytes(){
        b"wall"|b"interior-wall"=>"Click the first corner, then the next. Continue along the room outline. Press Esc to finish.",
        b"door"|b"window"=>"Choose a wall, then click where the opening belongs. Open the placed item to adjust its size.",
        b"cad.detailBrowser"=>"Save a section to My Details, open another plan and drag the saved section into it.",
        b"cad.toWalls"=>"Select line pairs or centerlines. Check the wall thickness and corner joins in the preview.",
        b"file.trace"=>"Choose a scan or PDF. Click the ends of a known dimension, enter inches and review the traced walls.",
        b"materials.edit"|b"paint-adjust"=>"Click a surface in a view to edit its finish. Double-click a library material to edit a plan copy.",
        b"customize.toolbars"=>"Find Detail Browser, choose a toolbar, click Add and move it into position.",
        b"customize.workspaces"=>"Name your current setup, then click Save Current. Choose Use to restore a saved setup.",
        b"library.personal"=>"Right-click a library item and save a copy here. Placed items remain independent.",
        b"paint"=>"Choose a finish in Materials, then click a surface. Check the paint scope before applying.",
        _=>""
    }
}

impl Guide {
    fn read(t: Tables) -> Self {
        let keys = ShortcutMap::new(t.library, t.prefs, shortcut_context());
        let layout = ToolbarLayout::current(t.library, t.prefs);
        let bars = ButtonLayout::read(t.library, t.prefs, &layout);
        let mut groups = vec![wide("All commands")];
        groups.extend(bars.sections.iter().map(|s| s.label.clone()));
        let mut rows = vec![];
        for a in t.library.field(c"actions").children() {
            let id = a.id();
            let cmd = toolbar_command(t.library, id);
            let label = a.text(c"label").to_string_lossy();
            let button = a.text(c"toolbar").to_string_lossy();
            let name = if button.is_empty() || button == label {
                label.to_string()
            } else {
                format!("{button} ({label})")
            };
            let mut locations = Vec::new();
            let mut member = vec![];
            let families: Vec<_> = t
                .library
                .property(c"toolbars.families")
                .children()
                .filter(|f| f.field(c"children").children().any(|c| c.as_text() == id))
                .collect();
            for (i, s) in bars.sections.iter().enumerate() {
                if let Some(pos) = s
                    .keys
                    .iter()
                    .position(|k| k.as_c_str() == id || families.iter().any(|f| f.is(c"family", k)))
                {
                    locations.push(format!(
                        "{} #{}{}",
                        String::from_utf16_lossy(wide_content(&s.label)),
                        pos + 1,
                        if s.visible { "" } else { " (hidden)" }
                    ));
                    member.push(i + 1);
                }
            }
            let group = families
                .iter()
                .map(|f| f.text(c"label").to_string_lossy())
                .collect::<Vec<_>>()
                .join(", ");
            let hot = keys.caption(a).to_string_lossy();
            let tip = a.text(c"hint").to_string_lossy();
            let mut path = a.text(c"path").to_string_lossy();
            if path.is_empty() {
                path = a.text(c"menu").to_string_lossy()
            }
            let mut info = format!(
                "{}\nShortcut   {}\nViews   {}\n",
                path,
                if hot.is_empty() { "Unassigned" } else { &hot },
                crate::commands::command_views(a).to_string_lossy()
            );
            if !locations.is_empty() {
                info += &format!("Toolbar   {}\n", locations.join(", "))
            }
            if !group.is_empty() {
                info += &format!("Group   {group}\n")
            }
            if !tip.is_empty() {
                info += &format!("\n{tip}\n")
            }
            let detail = advice(id);
            if !detail.is_empty() {
                info += &format!("\n{detail}")
            } else if a.flag(c"edit") {
                info+="\nSelect a compatible item first, then choose this command from its edit toolbar."
            } else if a.is(c"category", c"tool") {
                info+="\nChoose the tool, follow the prompt in the status bar and press Esc to finish."
            } else if tip.is_empty() {
                info += &format!("\nChoose {name} from {path}. Use Tool Search to find it by name.")
            }
            let search = format!(
                "{} {} {} {} {}",
                name,
                info,
                id.to_string_lossy(),
                a.text(c"aliases").to_string_lossy(),
                a.text(c"toolbar").to_string_lossy()
            )
            .to_lowercase();
            rows.push(GuideRow {
                key: id.into(),
                title: wide(&name),
                info: wide(&info),
                search,
                groups: member,
                cmd,
            });
        }
        rows.sort_by(|a, b| a.search.cmp(&b.search));
        Self {
            groups,
            rows,
            shown: vec![],
            chosen: None,
        }
    }

    unsafe fn dispatch(&mut self, w: DialogWindow, msg: u32, wp: u64, lp: i64) -> i64 {
        if !w.is_live() {
            return 0;
        }
        if msg == 43 && wp == 13 {
            if let Some(item) = unsafe { w.draw_item(wp, lp) } {
                if let Some(mut dc) = unsafe { gdi::SavedDc::save(item.hDC) } {
                    dc.fill(item.rcItem, unsafe { GetSysColor(15) });
                }
                if let Some(i) = self.chosen {
                    unsafe {
                        draw_action_icon(item.hDC, 2, 2, self.rows[i].key.as_ptr().cast_mut())
                    }
                }
                return 1;
            }
        }
        if !matches!(msg, 272 | 273) {
            return 0;
        }
        let Some(list) = (unsafe { TextList::attach(w, 12) }) else {
            return 0;
        };
        let (id, notice) = (wp & 65535, wp >> 16);
        if msg == 272 {
            w.combo(11, self.groups.iter().map(Vec::as_slice), 0);
            unsafe { w.edit_cue(10, wide_str!("Find a tool, shortcut or menu")) }
            w.edit_limit(10, 255);
        } else if id == 2 {
            w.end(false);
            return 1;
        } else if id == 1 || (id == 12 && notice == 2) || (id == 13 && notice == 0) {
            if self.chosen.is_some_and(|i| {
                self.rows[i].cmd > 0 && self.rows[i].cmd != TOOL_GUIDE && enabled(self.rows[i].cmd)
            }) {
                w.end(true)
            }
            return 1;
        }
        if msg == 272 || matches!((id, notice), (11, 1) | (10, 768)) {
            let mut buf = [0; 256];
            let text = String::from_utf16_lossy(w.read_child(10, &mut buf).unwrap_or_default())
                .to_lowercase();
            let group = w.combo_index(11).unwrap_or(0) as usize;
            self.shown = self
                .rows
                .iter()
                .enumerate()
                .filter_map(|(i, row)| {
                    ((group == 0 || row.groups.contains(&group))
                        && text.split_whitespace().all(|s| row.search.contains(s)))
                    .then_some(i)
                })
                .collect();
            list.refill(
                self.shown.iter().map(|i| self.rows[*i].title.as_slice()),
                1,
                Some(0),
            );
        }
        self.chosen = list
            .selected(1, self.shown.len())
            .and_then(|i| self.shown.get(i).copied());
        let row = self.chosen.map(|i| &self.rows[i]);
        w.child_text(
            14,
            row.map_or(&wide_str!("No matches")[..], |r| r.title.as_slice()),
        );
        w.child_text(15, row.map_or(&[0][..], |r| r.info.as_slice()));
        w.enable_child(
            1,
            row.is_some_and(|r| r.cmd > 0 && r.cmd != TOOL_GUIDE && enabled(r.cmd)),
        );
        w.invalidate_child(13);
        if msg == 272 {
            w.focus_edit(10, false);
            return 0;
        }
        1
    }
}

pub(super) fn additional(cmd: i32) {
    if !on_editor_thread() || preferences_active() {
        return;
    }
    if cmd == IMPORT_WORKSPACE {
        unsafe { transfer::show() };
        return;
    }
    let Some(guide) = (unsafe { read_tables(Guide::read) }) else {
        return;
    };
    let (ok, guide) = unsafe { run_form(app().main.get(), 241, guide, Guide::dispatch) };
    if ok == 1 {
        if let Some(i) = guide.chosen {
            let cmd = guide.rows[i].cmd;
            if cmd > 0 && cmd != TOOL_GUIDE && enabled(cmd) {
                run_toolbar(cmd)
            }
        }
    }
}
