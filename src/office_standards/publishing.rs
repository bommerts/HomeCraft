//! Chooses what goes from the project to the library, with a check for text
//! that names the project.
use super::*;

struct Line {
    kind: Kind,
    key: CString,
    item: Option<CString>,
    name: CString,
    /// The name it has in the library.
    office_name: CString,
    action: String,
    private: bool,
    /// The library has a version that this project never took.
    replaces: bool,
    on: bool,
}

pub(super) struct Form {
    lines: Vec<Line>,
    note: CString,
    template: Option<CString>,
    building: bool,
}

/// One project item with the content that will be saved.
pub(super) struct Item {
    pub(super) kind: Kind,
    /// None for a template made from the open drawing.
    pub(super) key: Option<CString>,
    id: Option<CString>,
    name: CString,
    content: json::Owned,
}

#[derive(Default)]
pub(super) struct Batch {
    pub(super) items: Vec<Item>,
    pub(super) private: Vec<String>,
    /// Macros added because a chosen item shows them.
    pub(super) extra: usize,
    /// The library template that the drawing would become a version of.
    pub(super) template: Option<String>,
    note: CString,
    /// What the library held when the items were chosen.
    known: HashSet<CString>,
}

impl Batch {
    /// Changes against this copy of the library. An item that somebody else
    /// has just added under the same name becomes its next version, but one
    /// that was there before is a different item and is left alone.
    pub(super) fn changes(&self, library: &Library) -> Option<Vec<Change>> {
        let change = |item: &Item| {
            let id = item.id.clone().filter(|id| !library.item(id).is_null()).or_else(|| {
                let other = library.named(item.kind, &item.name);
                (!other.is_null() && !self.known.contains(other.id())).then(|| other.id().to_owned())
            });
            Some(Change {
                id,
                action: Action::Publish {
                    kind: item.kind,
                    name: item.name.clone(),
                    note: self.note.clone(),
                    content: item.content.view().duplicate()?,
                },
            })
        };
        self.items.iter().map(change).collect()
    }
}

fn names_project(name: &CStr, words: &[String]) -> bool {
    let name = string(name).to_lowercase();
    words.iter().any(|word| name.contains(word))
}

impl Form {
    pub(super) fn new<'a>(
        from: Source<'_>,
        library: &Library,
        rows: impl Iterator<Item = (&'a Row, bool)>,
        words: &[String],
    ) -> Self {
        let lines = rows
            .filter_map(|(row, on)| {
                let key = row.key.clone()?;
                let private = names_project(&row.name, words)
                    || !words.is_empty()
                        && match row.kind {
                            // Packing thousands of details takes too long
                            // here. The whole item is checked on saving.
                            Kind::Detail => {
                                mentions(from.plan.field(c"cadBlockDefs").find_id(&key), words)
                            }
                            kind => mentions(extract(from, kind, &key)?.view(), words),
                        };
                let action = match row.status {
                    Status::ProjectOnly if !library.named(row.kind, &row.name).is_null() => {
                        "New item, renamed".to_owned()
                    }
                    Status::ProjectOnly => "New item".to_owned(),
                    Status::Behind => format!("Replaces newer version {}", row.version),
                    Status::Conflict => format!("Replaces version {}", row.version),
                    _ => format!("Version {}", row.version + 1.),
                };
                Some(Line {
                    kind: row.kind,
                    key,
                    item: row.item.clone(),
                    name: row.name.clone(),
                    office_name: row.office_name.clone(),
                    action,
                    private,
                    replaces: matches!(row.status, Status::Behind | Status::Conflict),
                    // An older copy must not replace a newer one by accident.
                    on: on && !private && row.status != Status::Behind,
                })
            })
            .collect();
        Self {
            lines,
            note: CString::default(),
            template: None,
            building: false,
        }
    }

    pub(super) unsafe fn run(self, owner: *mut c_void) -> Option<Self> {
        // SAFETY: resource 327 belongs to this handler.
        let (result, form) = unsafe { run_form(owner, 327, self, Self::message) };
        (result == 1).then_some(form)
    }

    pub(super) fn collect(
        self,
        from: Source<'_>,
        library: &Library,
        words: &[String],
    ) -> Result<Batch, String> {
        let mut batch = Batch {
            note: self.note,
            known: library.items().children().map(|row| row.id().to_owned()).collect(),
            ..Batch::default()
        };
        if let Some(name) = self.template {
            let content = drawing_template(from, self.building)
                .ok_or("The drawing could not be made into a template.")?;
            let same = library.named(Kind::Template, &name);
            batch.template = (!same.is_null()).then(|| string(same.text(c"name")));
            batch.items.push(Item {
                kind: Kind::Template,
                key: None,
                id: batch.template.is_some().then(|| same.id().to_owned()),
                name,
                content,
            });
        }
        // Two project items can be linked to one library item.
        let mut taken = HashSet::new();
        for line in self.lines.into_iter().filter(|line| line.on) {
            let content = extract(from, line.kind, &line.key)
                .ok_or_else(|| format!("'{}' could not be read.", string(&line.name)))?;
            // A linked item keeps its office name, whatever this project
            // calls its own copy.
            let name = if line.item.is_some() { line.office_name } else { line.name };
            batch.items.push(Item {
                kind: line.kind,
                key: Some(line.key),
                id: line.item.filter(|id| taken.insert(id.clone())),
                name,
                content,
            });
        }
        // Add the macros that the chosen items show, and that those show.
        let mut next = 0;
        while next < batch.items.len() {
            let item = &batch.items[next];
            next += 1;
            for name in shown_macros(item.kind, item.content.view()) {
                let chosen = |item: &Item| item.kind == Kind::Macro && item.key.as_ref() == Some(&name);
                if designation(&name)
                    || batch.items.iter().any(chosen)
                    || !library.named(Kind::Macro, &name).is_null()
                {
                    continue;
                }
                let row = find_macro(macro_list(from.plan), &name);
                let content = extract(from, Kind::Macro, &name);
                if let (Some(_), Some(content)) = (row.filter(|r| transferable_macro(*r)), content) {
                    batch.extra += 1;
                    batch.items.push(Item {
                        kind: Kind::Macro,
                        key: Some(name.clone()),
                        id: None,
                        name,
                        content,
                    });
                }
            }
        }
        for item in &batch.items {
            if names_project(&item.name, words) || mentions(item.content.view(), words) {
                batch.private.push(string(&item.name));
            }
        }
        Ok(batch)
    }

    fn show_state(&self, w: DialogWindow<'_>) {
        let count = self.lines.iter().filter(|line| line.on).count();
        let template = w.checked(13);
        w.enable_child(14, template);
        w.enable_child(15, template);
        w.enable_child(1, count > 0 || template);
        w.child_text(17, &wide_text(&format!("{} chosen.", plural(count, "item"))));
    }

    /// # Safety
    /// Resource 327 dispatches its own messages to this handler.
    unsafe fn message(&mut self, w: DialogWindow<'_>, msg: u32, wp: u64, lp: i64) -> i64 {
        if !w.is_live() {
            return 0;
        }
        // SAFETY: resource 327 owns this standard list view.
        let Some(list) = (unsafe { ReportList::attach(w, 10) }) else {
            return 0;
        };
        match msg {
            272 => {
                list.checked_columns(
                    [
                        wide_str!("Item"),
                        wide_str!("Type"),
                        wide_str!("Library"),
                        wide_str!("Check"),
                    ],
                    [160, 78, 98, 96],
                    &[],
                );
                for (i, line) in self.lines.iter().enumerate() {
                    let check = if line.private { "Names this project" } else { "" };
                    let cells = [&string(&line.name), line.kind.label(), &line.action, check]
                        .map(wide_text);
                    list.insert(cells.each_ref().map(Vec::as_slice), i as i64);
                    list.check_row(i as i32, line.on);
                }
                w.edit_limit(12, 400);
                w.edit_limit(14, 100);
                self.show_state(w);
                0
            }
            78 if wp == 10 => {
                // SAFETY: the list names the kind of its own notification.
                let event = unsafe { list.event(wp, lp) };
                if matches!(event, Some(ReportEvent::Changed)) {
                    for (i, line) in self.lines.iter_mut().enumerate() {
                        line.on = list.row_checked(i as i32);
                    }
                    self.show_state(w);
                }
                0
            }
            273 => match (wp as u16, (wp >> 16) as u16) {
                (2, _) => {
                    w.end_with(2);
                    1
                }
                (13, 0) => {
                    self.show_state(w);
                    1
                }
                (18 | 19, 0) => {
                    for (i, line) in self.lines.iter_mut().enumerate() {
                        line.on = wp as u16 == 18 && !line.private && !line.replaces;
                        list.check_row(i as i32, line.on);
                    }
                    self.show_state(w);
                    1
                }
                (1, _) => {
                    let mut buffer = [0; 512];
                    let read = |id, buffer: &mut [u16]| {
                        let text = w.read_child(id, buffer).unwrap_or_default();
                        owned_text(String::from_utf16_lossy(text).trim())
                    };
                    for (i, line) in self.lines.iter_mut().enumerate() {
                        line.on = list.row_checked(i as i32);
                    }
                    self.note = read(12, &mut buffer);
                    self.building = w.checked(15);
                    self.template = w.checked(13).then(|| read(14, &mut buffer));
                    if self.template.as_ref().is_some_and(|name| name.is_empty()) {
                        unsafe { tell("Enter a name for the template.") };
                        w.focus_edit(14, true);
                    } else {
                        w.end_with(1);
                    }
                    1
                }
                _ => 0,
            },
            _ => 0,
        }
    }
}
