//! Reads the text macros of a Chief Architect export into the library.
//! Nothing in a file is ever run. Macros are compared by what they say, so
//! the same one in several exports is only added once.
use super::*;

pub(super) const SOURCE: &CStr = c"source";
/// Keys of the original macro inside `source`.
const TEXT: &CStr = c"text";
const EVAL: &CStr = c"eval";
const LONGEST: usize = 256 * 1024;
/// More than any real export has, and more than a library can hold.
const FILE_ROWS: i32 = 8000;

#[derive(Debug, Default, PartialEq, Eq, Clone, Copy)]
pub(super) struct Counts {
    pub(super) read: usize,
    pub(super) added: usize,
    pub(super) same: usize,
    pub(super) differ: usize,
    /// Kept as text, but not usable until somebody rewrites them.
    pub(super) manual: usize,
    /// Project values, or macros without a usable name.
    pub(super) left_out: usize,
}

pub(super) struct Incoming {
    pub(super) name: CString,
    pub(super) content: json::Owned,
}

/// A macro that differs from one with the same name.
pub(super) struct Clash {
    pub(super) incoming: Incoming,
    /// The library item, or None if an earlier file in this import had it.
    pub(super) item: Option<CString>,
    pub(super) current: json::Owned,
}

#[derive(Default)]
pub(super) struct Import {
    pub(super) counts: Counts,
    pub(super) fresh: Vec<Incoming>,
    pub(super) clashes: Vec<Clash>,
}

fn read_macro(row: PlanRef<'_>) -> Option<Incoming> {
    let name = row.text(c"Name");
    let value = row.field(c"Value");
    if !valid_macro_name(name.to_bytes())
        || name.count_bytes() > NAME_BYTES
        || value.kind() != STRING
        || value.as_text().count_bytes() > LONGEST
    {
        return None;
    }
    let eval = row.flag(c"ShouldEval");
    let mut content = json::Owned::empty_object();
    let mut edit = content.edit();
    match smart_macros::translate(value.as_text().to_str().ok()?, eval) {
        Ok(smart_macros::Translated::Live(source)) => {
            edit.set_text(c"value", &owned_text(source));
            edit.set_flag(smart_macros::LIVE, true);
        }
        Ok(smart_macros::Translated::Text(text)) => edit.set_text(c"value", &owned_text(text)),
        Ok(smart_macros::Translated::Manual(..)) | Err(_) => {}
    }
    // Text that was not changed is not kept twice.
    if eval || edit.view().text(c"value") != value.as_text() || !edit.view().has(c"value") {
        let mut source = json::Owned::empty_object();
        source.edit().set_text(TEXT, value.as_text());
        source.edit().set_flag(EVAL, eval);
        edit.replace(SOURCE, source);
    }
    Some(Incoming {
        name: name.to_owned(),
        content,
    })
}

/// Compare the originals, since two of them can read the same here.
fn same(a: PlanRef<'_>, b: PlanRef<'_>) -> bool {
    let original = |content: PlanRef<'_>| {
        let source = content.field(SOURCE);
        if source.kind() == OBJECT {
            return Some((source.text(TEXT).to_owned(), source.flag(EVAL)));
        }
        // A live macro written here has no original.
        (!content.flag(smart_macros::LIVE)).then(|| (content.text(c"value").to_owned(), false))
    };
    match (original(a), original(b)) {
        (Some(a), Some(b)) => a == b,
        _ => {
            a.text(c"value") == b.text(c"value")
                && a.flag(smart_macros::LIVE) == b.flag(smart_macros::LIVE)
        }
    }
}

impl Import {
    /// Add one export. None if the file is not one.
    pub(super) fn read(&mut self, library: &Library, file: PlanRef<'_>) -> Option<()> {
        let rows = file.field(c"Macros");
        if rows.kind() != ARRAY || rows.count() > FILE_ROWS {
            return None;
        }
        for row in rows.children() {
            self.counts.read += 1;
            let incoming = read_macro(row).filter(|new| !designation(&new.name));
            let Some(incoming) = incoming else {
                self.counts.left_out += 1;
                continue;
            };
            let office = library.named(Kind::Macro, &incoming.name);
            let earlier = self.fresh.iter().find(|other| other.name == incoming.name);
            let content = incoming.content.view();
            let current = match (office.is_null(), earlier) {
                (false, _) => office.field(c"content"),
                (true, Some(earlier)) => earlier.content.view(),
                (true, None) => {
                    self.counts.added += 1;
                    self.counts.manual += usize::from(!content.has(c"value"));
                    self.fresh.push(incoming);
                    continue;
                }
            };
            let known = || {
                self.clashes.iter().any(|clash| {
                    clash.incoming.name == incoming.name
                        && same(clash.incoming.content.view(), content)
                })
            };
            if same(current, content) || known() {
                self.counts.same += 1;
                continue;
            }
            self.counts.differ += 1;
            let item = (!office.is_null()).then(|| office.id().to_owned());
            let current = current.duplicate()?;
            self.clashes.push(Clash {
                incoming,
                item,
                current,
            });
        }
        Some(())
    }

    /// Plain text under a name that usually holds something about one job.
    pub(super) fn private_names(&self) -> Vec<String> {
        const WORDS: [&str; 9] = [
            "client", "customer", "owner", "address", "phone", "email", "job_name", "project_name",
            "contact",
        ];
        let rows = self.fresh.iter().chain(self.clashes.iter().map(|clash| &clash.incoming));
        rows.filter(|row| {
            let name = string(&row.name).to_lowercase();
            let content = row.content.view();
            !content.flag(smart_macros::LIVE)
                && !content.field(SOURCE).flag(EVAL)
                && !content.text(c"value").is_empty()
                && !content.text(c"value").to_bytes().contains(&b'%')
                && WORDS.iter().any(|word| name.contains(word))
        })
        .map(|row| string(&row.name))
        .collect()
    }

    pub(super) fn drop_names(&mut self, names: &[String]) {
        let keep = |row: &Incoming| !names.contains(&string(&row.name));
        self.fresh.retain(keep);
        self.clashes.retain(|clash| keep(&clash.incoming));
    }

    /// Changes for the library, using one choice for each clash.
    pub(super) fn changes(self, choices: &[Choice], note: &CStr) -> Vec<Change> {
        let publish = |id, incoming: Incoming| Change {
            id,
            action: Action::Publish {
                kind: Kind::Macro,
                name: incoming.name,
                note: note.to_owned(),
                content: incoming.content,
            },
        };
        let mut fresh: Vec<Option<Incoming>> = self.fresh.into_iter().map(Some).collect();
        let mut later = vec![];
        for (clash, choice) in self.clashes.into_iter().zip(choices) {
            match (choice, clash.item) {
                (Choice::Project, _) => {}
                (Choice::Both, _) => {
                    // A number makes the name free, now or in the library.
                    let mut incoming = clash.incoming;
                    incoming.name = numbered(Kind::Macro, &incoming.name, 2);
                    later.push(publish(None, incoming));
                }
                (Choice::Office, Some(id)) => later.push(publish(Some(id), clash.incoming)),
                (Choice::Office, None) => {
                    let name = clash.incoming.name.clone();
                    let other = fresh.iter_mut().find(|row| {
                        row.as_ref().is_some_and(|row| row.name == name)
                    });
                    if let Some(other) = other {
                        *other = Some(clash.incoming);
                    }
                }
            }
        }
        let mut changes: Vec<_> =
            fresh.into_iter().flatten().map(|row| publish(None, row)).collect();
        changes.extend(later);
        changes
    }
}
