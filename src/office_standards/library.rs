//! The shared library file. Every item has a permanent ID and a version
//! number, and keeps a few older versions. A save reads the file again under
//! a lock, so a change made by somebody else is never lost.
use super::*;
use std::{
    ffi::OsString,
    fs::{File, OpenOptions},
    io::{ErrorKind, Read},
    os::windows::{ffi::OsStringExt, fs::OpenOptionsExt},
    path::PathBuf,
    sync::mpsc,
    time::{Duration, Instant},
};

const FORMAT: &CStr = c"HomeCraft office library";
const FILE_LIMIT: usize = 32 * 1024 * 1024;
pub(super) const ITEM_LIMIT: usize = 2000;
pub(super) const ITEM_BYTES: usize = 8 * 1024 * 1024;
/// Older versions kept for each item, and by the whole file.
pub(super) const OLD_VERSIONS: i32 = 5;
const OLD_BYTES: usize = 8 * 1024 * 1024;
pub(super) const NOTE_BYTES: usize = 500;
pub(super) const NAME_BYTES: usize = 400;
/// A shared folder that is switched off can take a long time to say so.
const ANSWER_TIME: Duration = Duration::from_secs(5);
const LOCK_TIME: Duration = Duration::from_secs(2);
/// A file that is being replaced also refuses access for a moment.
const SETTLE_TIME: Duration = Duration::from_millis(500);
/// Damaged files kept beside the library.
const KEPT_ASIDE: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Fault {
    Missing,
    Denied,
    Busy,
    Silent,
    TooLarge,
    Damaged,
    Newer,
    Exists,
    Full,
    ItemSize,
    Write,
}

impl Fault {
    pub(super) fn text(self) -> &'static str {
        match self {
            Self::Missing => "The office library was not found. Check that the folder or network drive is connected.",
            Self::Denied => "The office library folder is read-only or needs permission. Nothing was changed.",
            Self::Busy => "Someone else is saving the office library. Try again in a moment.",
            Self::Silent => "The office library folder did not answer. Check the network connection, then try again.",
            Self::TooLarge => "The office library is larger than 32 MB. It was left untouched.",
            Self::Damaged => "The office library is damaged or is not a HomeCraft office library. It was left untouched.",
            Self::Newer => "The office library was saved by a newer version of HomeCraft. Update HomeCraft to use it.",
            Self::Exists => "A file with this name already exists. Choose Open Library to use it, or enter a new name.",
            Self::Full => "The office library is full. It can hold 2,000 items and 32 MB. Remove some items first.",
            Self::ItemSize => "One item can use up to 8 MB. Reduce the number or size of its pictures.",
            Self::Write => "Could not save the office library. Check the folder and the free disk space. Nothing was changed.",
        }
    }
}

#[derive(Debug, PartialEq)]
pub(super) enum Refusal {
    Fault(Fault),
    /// Somebody else changed these items after they were read.
    Changed(Vec<CString>),
}

impl From<Fault> for Refusal {
    fn from(fault: Fault) -> Self {
        Self::Fault(fault)
    }
}

pub(super) enum Action {
    Publish {
        kind: Kind,
        name: CString,
        note: CString,
        content: json::Owned,
    },
    Remove,
}

pub(super) struct Change {
    /// None adds a new item.
    pub(super) id: Option<CString>,
    pub(super) action: Action,
}

/// Compared and stored as text, since numbers in the file hold 53 bits.
pub(super) fn hash_text(hash: u64) -> CString {
    owned_text(format!("{hash:016x}"))
}

pub(super) fn content_hash(content: PlanRef<'_>) -> CString {
    hash_text(Fingerprint::value(content, &[]))
}

fn sound(row: PlanRef<'_>) -> bool {
    let version = row.num(c"version");
    let content = row.field(c"content");
    (1.0..=1e9).contains(&version)
        && version.fract() == 0.
        && content.kind() == OBJECT
        && !row.text(c"name").is_empty()
        && row.text(c"name").count_bytes() <= NAME_BYTES
        && content_hash(content).as_c_str() == row.text(c"hash")
}

fn sound_item(row: PlanRef<'_>) -> bool {
    (1..=64).contains(&row.id().count_bytes()) && sound(row)
}

fn path_buf(path: &DrawingPath) -> PathBuf {
    PathBuf::from(OsString::from_wide(path.units()))
}

/// Add an extension to the whole name, such as `Office.hcoffice.bak`.
fn beside(path: &DrawingPath, extension: &str) -> Option<DrawingPath> {
    let units: Vec<u16> = (path.units().iter().copied())
        .chain(extension.encode_utf16())
        .collect();
    DrawingPath::new(&units)
}

fn fault(error: &std::io::Error) -> Fault {
    const IN_USE: [i32; 2] = [32, 33];
    match error.raw_os_error() {
        Some(code) if IN_USE.contains(&code) => Fault::Busy,
        _ if error.kind() == ErrorKind::PermissionDenied => Fault::Denied,
        _ => Fault::Missing,
    }
}

/// Whether another try can help, after this long.
fn passing(fault: Fault, waited: Duration) -> bool {
    match fault {
        Fault::Busy => waited < LOCK_TIME,
        Fault::Denied => waited < SETTLE_TIME,
        _ => false,
    }
}

fn read_now(path: &PathBuf) -> Result<Vec<u8>, Fault> {
    let start = Instant::now();
    let file = loop {
        match File::open(path) {
            Ok(file) => break file,
            // A save on another computer holds the name for an instant.
            Err(e) if passing(fault(&e), start.elapsed()) => {
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) => return Err(fault(&e)),
        }
    };
    let mut bytes = vec![];
    file.take(FILE_LIMIT as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| fault(&e))?;
    if bytes.len() > FILE_LIMIT {
        return Err(Fault::TooLarge);
    }
    Ok(bytes)
}

/// Read on another thread and stop waiting if the folder does not answer.
fn read_bytes(path: &DrawingPath) -> Result<Vec<u8>, Fault> {
    let path = path_buf(path);
    let (send, receive) = mpsc::channel();
    std::thread::Builder::new()
        .spawn(move || send.send(read_now(&path)))
        .map_err(|_| Fault::Silent)?;
    receive.recv_timeout(ANSWER_TIME).unwrap_or(Err(Fault::Silent))
}

/// Held while the file is replaced. Windows removes it when it is closed,
/// even if the program or the connection fails.
struct Lock(#[allow(dead_code)] File);

impl Lock {
    fn take(path: &DrawingPath) -> Result<Self, Fault> {
        const WRITE_AND_DELETE: u32 = 0x4000_0000 | 0x0001_0000;
        const DELETE_ON_CLOSE: u32 = 0x0400_0000;
        let name = path_buf(&beside(path, ".lock").ok_or(Fault::Write)?);
        let start = Instant::now();
        loop {
            let file = OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(false)
                .access_mode(WRITE_AND_DELETE)
                .share_mode(0)
                .custom_flags(DELETE_ON_CLOSE)
                .open(&name);
            match file {
                Ok(file) => return Ok(Self(file)),
                Err(e) if passing(fault(&e), start.elapsed()) => {
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(e) => return Err(fault(&e)),
            }
        }
    }
}

/// Replace a file at once. The caller holds the lock.
fn write_file(path: &DrawingPath, bytes: &[u8]) -> Result<(), Fault> {
    if std::fs::metadata(path_buf(path)).is_ok_and(|file| file.permissions().readonly()) {
        return Err(Fault::Denied);
    }
    // Somebody who is reading the file can block the move for a moment.
    for _ in 0..10 {
        // Under the lock, a file with this name was left by a crash.
        if let Some(stage) = staged_path(path) {
            let _ = std::fs::remove_file(path_buf(&stage));
        }
        if StagedFile::create(path).is_some_and(|file| file.write_all(bytes)) {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Err(Fault::Write)
}

/// Remove unfinished files of any computer that stopped during a save. The
/// caller holds the lock, so nobody is writing one now.
fn sweep(path: &DrawingPath) {
    let path = path_buf(path);
    let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else {
        return;
    };
    let name = name.to_string_lossy();
    for file in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let other = file.file_name();
        let other = other.to_string_lossy();
        let process = (other.strip_prefix(&*name))
            .map(|rest| rest.strip_prefix(".bak").unwrap_or(rest))
            .and_then(|rest| rest.strip_prefix('.')?.strip_suffix(".tmp"));
        if process.is_some_and(|id| !id.is_empty() && id.bytes().all(|c| c.is_ascii_digit())) {
            let _ = std::fs::remove_file(file.path());
        }
    }
}

pub(super) struct Library {
    pub(super) path: DrawingPath,
    data: json::Owned,
    /// False for rows that cannot be trusted. They stay in the file.
    sound: Vec<bool>,
}

impl Library {
    fn parse(path: &DrawingPath, bytes: &[u8]) -> Result<Self, Fault> {
        let data = json::Owned::from_bytes(bytes).ok_or(Fault::Damaged)?;
        let root = data.view();
        if !root.is(c"format", FORMAT) {
            return Err(Fault::Damaged);
        }
        if root.num(c"version") > 1. {
            return Err(Fault::Newer);
        }
        let items = root.field(c"items");
        if root.num(c"version") != 1.
            || items.kind() != ARRAY
            || items.count() as usize > ITEM_LIMIT
        {
            return Err(Fault::Damaged);
        }
        let mut seen = HashSet::new();
        let sound = items
            .children()
            .map(|row| sound_item(row) && seen.insert(row.id().to_owned()))
            .collect();
        Ok(Self {
            path: path.clone(),
            data,
            sound,
        })
    }

    pub(super) fn load(path: &DrawingPath) -> Result<Self, Fault> {
        Self::parse(path, &read_bytes(path)?)
    }

    pub(super) fn create(path: &DrawingPath) -> Result<Self, Fault> {
        let _lock = Lock::take(path)?;
        if path.exists() {
            return Err(Fault::Exists);
        }
        let mut data = json::Owned::empty_object();
        let mut root = data.edit();
        root.set_text(c"format", FORMAT);
        root.set_number(c"version", 1.);
        root.replace(c"items", json::Owned::empty_array());
        let bytes = root.view().encode_bounded(FILE_LIMIT).ok_or(Fault::Write)?;
        write_file(path, bytes.as_bytes())?;
        Self::parse(path, bytes.as_bytes())
    }

    /// Put the copy from before the last save back. The damaged file is kept
    /// under another name.
    pub(super) fn recover(path: &DrawingPath) -> Result<Self, Fault> {
        let _lock = Lock::take(path)?;
        let damaged = read_bytes(path)?;
        match Self::parse(path, &damaged) {
            Err(Fault::Damaged) => {}
            // Somebody else has repaired it, and may have saved more since.
            other => return other,
        }
        let copy = beside(path, ".bak").ok_or(Fault::Write)?;
        let bytes = read_bytes(&copy)?;
        let library = Self::parse(path, &bytes)?;
        // Copy it first, so that the library is never missing.
        let names: Vec<_> =
            (1..=KEPT_ASIDE).filter_map(|n| beside(path, &format!(".damaged{n}"))).collect();
        let saved = |name: &&DrawingPath| {
            std::fs::metadata(path_buf(name)).and_then(|file| file.modified()).ok()
        };
        let aside = (names.iter().find(|name| !name.exists()))
            .or_else(|| names.iter().min_by_key(saved))
            .ok_or(Fault::Write)?;
        write_file(aside, &damaged)?;
        write_file(path, &bytes)?;
        Ok(library)
    }

    pub(super) fn has_copy(path: &DrawingPath) -> bool {
        beside(path, ".bak").is_some_and(|copy| Self::load(&copy).is_ok())
    }

    pub(super) fn items(&self) -> PlanRef<'_> {
        self.data.view().field(c"items")
    }

    pub(super) fn is_sound(&self, index: usize) -> bool {
        self.sound.get(index) == Some(&true)
    }

    /// An item that can be used. Damaged ones are not found.
    pub(super) fn item(&self, id: &CStr) -> PlanRef<'_> {
        self.items()
            .children()
            .zip(&self.sound)
            .find(|(row, sound)| **sound && row.id() == id)
            .map_or(PlanRef::empty(), |(row, _)| row)
    }

    pub(super) fn named(&self, kind: Kind, name: &CStr) -> PlanRef<'_> {
        let wanted = name_key(kind, name);
        self.items()
            .children()
            .zip(&self.sound)
            .find(|(row, sound)| {
                **sound && row.is(c"kind", kind.key()) && name_key(kind, row.text(c"name")) == wanted
            })
            .map_or(PlanRef::empty(), |(row, _)| row)
    }

    /// Older versions of an item that can still be used, newest first.
    pub(super) fn older(item: PlanRef<'_>) -> Vec<PlanRef<'_>> {
        let mut rows: Vec<_> = item.field(c"old").children().filter(|r| sound(*r)).collect();
        rows.sort_by(|a, b| b.num(c"version").total_cmp(&a.num(c"version")));
        rows.truncate(OLD_VERSIONS as usize);
        rows
    }

    /// Names of the changed items that are no longer as this copy has them.
    fn clashes(&self, now: &Self, changes: &[Change]) -> Vec<CString> {
        let same = |a: PlanRef<'_>, b: PlanRef<'_>| {
            a.num(c"version") == b.num(c"version") && a.text(c"hash") == b.text(c"hash")
        };
        (changes.iter())
            .filter_map(|change| match (&change.id, &change.action) {
                (Some(id), _) => {
                    let (was, is) = (self.any(id), now.any(id));
                    let stale = is.is_null() || !same(was, is);
                    stale.then(|| was.text(c"name").to_owned())
                }
                (None, Action::Publish { kind, name, .. }) => {
                    let (was, is) = (self.named(*kind, name), now.named(*kind, name));
                    let stale = !is.is_null() && was.id() != is.id();
                    stale.then(|| name.clone())
                }
                (None, Action::Remove) => None,
            })
            .collect()
    }

    /// Any row with this ID, even a damaged one, so that it can be removed.
    fn any(&self, id: &CStr) -> PlanRef<'_> {
        self.items().find_id(id)
    }

    /// Save every change or none. If somebody else changed one of the items,
    /// this copy is brought up to date and nothing is written. Returns the
    /// IDs of the published items, in order.
    pub(super) fn commit(&mut self, mut changes: Vec<Change>) -> Result<Vec<CString>, Refusal> {
        for change in &mut changes {
            if let Action::Publish { content, .. } = &mut change.action {
                // Hash and compare what a reader of the file will see.
                *content = (content.view().encode_bounded(ITEM_BYTES))
                    .and_then(|bytes| json::Owned::from_bytes(bytes.as_bytes()))
                    .ok_or(Fault::ItemSize)?;
            }
        }
        let _lock = Lock::take(&self.path)?;
        sweep(&self.path);
        let before = read_bytes(&self.path)?;
        let now = Self::parse(&self.path, &before)?;
        let clashes = self.clashes(&now, &changes);
        if !clashes.is_empty() {
            *self = now;
            return Err(Refusal::Changed(clashes));
        }
        let mut next = now.data.view().duplicate().ok_or(Fault::Write)?;
        let mut touched = vec![];
        for change in changes {
            let mut items = next.edit().into_field(c"items");
            let at = change.id.as_ref().and_then(|id| items.view().id_index(id));
            match change.action {
                Action::Remove => items.remove(at.ok_or(Fault::Write)?),
                Action::Publish {
                    kind,
                    name,
                    note,
                    content,
                } => touched.push(publish(items, at, kind, &name, &note, content)?),
            }
        }
        let bytes = prune_and_encode(&mut next)?;
        // Read the new file back the way another computer will.
        let next = Self::parse(&self.path, &bytes)?;
        if touched.iter().any(|id| next.item(id).is_null()) {
            return Err(Fault::Write.into());
        }
        let copy = beside(&self.path, ".bak").ok_or(Fault::Write)?;
        write_file(&copy, &before)?;
        write_file(&self.path, &bytes)?;
        *self = next;
        Ok(touched)
    }
}

fn describe_version(mut row: PlanEdit<'_>, name: &CStr, note: &CStr, content: json::Owned) {
    let hash = content_hash(content.view());
    row.set_text(c"name", name);
    row.set_text(c"date", &timestamp());
    if note.is_empty() {
        row.unset(c"note");
    } else {
        row.set_text(c"note", note);
    }
    row.set_text(c"hash", &hash);
    row.replace(c"content", content);
}

/// Add an item, or a new version of one. Returns its ID.
fn publish(
    mut items: PlanEdit<'_>,
    at: Option<i32>,
    kind: Kind,
    name: &CStr,
    note: &CStr,
    content: json::Owned,
) -> Result<CString, Fault> {
    let name = clip_text(name, NAME_BYTES);
    let note = clip_text(note, NOTE_BYTES);
    let Some(at) = at else {
        if items.view().count() as usize >= ITEM_LIMIT {
            return Err(Fault::Full);
        }
        let id = owned_text(crate::ifc::uuid_text(crate::ifc::new_guid().ok_or(Fault::Write)?));
        let used: HashSet<CString> = (items.view().children())
            .filter(|row| row.is(c"kind", kind.key()))
            .map(|row| name_key(kind, row.text(c"name")))
            .collect();
        let mut free = name.clone();
        let mut n = 2;
        while used.contains(&name_key(kind, &free)) {
            free = numbered(kind, &name, n);
            n += 1;
        }
        let mut row = items.append_object();
        row.set_text(c"id", &id);
        row.set_text(c"kind", kind.key());
        row.set_number(c"version", 1.);
        describe_version(row, &free, &note, content);
        return Ok(id);
    };
    let mut row = items.at(at);
    let id = row.view().id().to_owned();
    if row.view().is(c"hash", &content_hash(content.view())) && row.view().is(c"name", &name) {
        return Ok(id);
    }
    let mut old = json::Owned::empty_object();
    for key in [c"version", c"name", c"date", c"note", c"hash", c"content"] {
        if row.view().has(key) {
            old.edit().copy_field(row.view(), key);
        }
    }
    row.ensure_array(c"old").append_owned(old);
    let version = row.view().num(c"version") + 1.;
    row.set_number(c"version", version);
    describe_version(row, &name, &note, content);
    Ok(id)
}

/// Drop the oldest versions that do not fit, then encode the file.
fn prune_and_encode(data: &mut json::Owned) -> Result<Vec<u8>, Fault> {
    let mut old: Vec<(CString, i32, i32, usize)> = vec![];
    let mut items = data.edit().into_field(c"items");
    for i in 0..items.view().count() {
        let mut item = items.at(i);
        if item.view().field(c"old").kind() != ARRAY {
            item.unset(c"old");
            continue;
        }
        let mut rows = item.field(c"old");
        while rows.view().count() > OLD_VERSIONS {
            rows.remove(0);
        }
        for (k, row) in rows.view().children().enumerate() {
            let size = row.encode_bounded(FILE_LIMIT).map_or(FILE_LIMIT, |e| e.as_bytes().len());
            old.push((row.text(c"date").to_owned(), i, k as i32, size));
        }
    }
    old.sort();
    let mut total: usize = old.iter().map(|row| row.3).sum();
    let mut gone = 0;
    let drop_until = |data: &mut json::Owned, gone: &mut usize, limit: usize, total: &mut usize| {
        while *total > limit && *gone < old.len() {
            let (_, item, _, size) = &old[*gone];
            // The versions of one item are in order, so its first is oldest.
            data.edit().into_field(c"items").into_at(*item).into_field(c"old").remove(0);
            *total -= size;
            *gone += 1;
        }
    };
    drop_until(data, &mut gone, OLD_BYTES, &mut total);
    loop {
        if let Some(bytes) = data.view().encode_bounded(FILE_LIMIT) {
            return Ok(bytes.as_bytes().to_vec());
        }
        if total == 0 {
            return Err(Fault::Full);
        }
        let limit = total / 2;
        drop_until(data, &mut gone, limit, &mut total);
    }
}
