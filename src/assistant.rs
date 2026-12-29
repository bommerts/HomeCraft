//! Review Assistant Changes. A local design assistant can read a drawing only
//! after it is shared here, and can only leave proposals in a private folder.
//! Nothing is applied until it is accepted in the review dialog.
use crate::floor_import::{only, units_of, wide};
use crate::*;
use std::collections::{HashMap, HashSet};
use std::ffi::{CStr, CString};
use std::path::{Path, PathBuf};

#[path = "assistant_server.rs"]
mod server;
#[cfg(test)]
#[path = "assistant_tests.rs"]
mod tests;
pub use server::serve_design_agent;

const SHARE_LIMIT: usize = 8 * 1024 * 1024;
const SET_LIMIT: usize = 2 * 1024 * 1024;
const HISTORY_LIMIT: usize = 256 * 1024;
const ITEM_LIMIT: usize = 20_000;
const CHANGE_LIMIT: usize = 100;
const HISTORY_ROWS: i32 = 20;
const HOUR: f64 = 3600.;
const SHARE_HOURS: f64 = 24.;
const PROPOSAL_HOURS: f64 = 24. * 7.;
const EXTENT: f64 = 120_000.;

fn text(s: &CStr) -> String {
    s.to_string_lossy().into_owned()
}
fn key(s: &str) -> CString {
    CString::new(s.replace('\0', "")).unwrap_or_default()
}
fn clip(s: &str, n: usize) -> String {
    let mut out: String = s
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(n + 1)
        .collect();
    if out.chars().count() > n {
        out.pop();
        out.push_str("...");
    }
    out
}
fn now() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0., |d| d.as_secs() as f64)
}
fn hash(parts: &[&[u8]]) -> String {
    let mut h = 0xcbf29ce484222325u64;
    for part in parts {
        for &b in part.iter().chain(&[255]) {
            h = (h ^ u64::from(b)).wrapping_mul(0x100000001b3);
        }
    }
    format!("{h:016x}")
}

/// The app and the server share these files, and a virus scanner can hold a
/// new one for a moment. Try again briefly before reporting a failure.
fn patiently(mut attempt: impl FnMut() -> bool) -> bool {
    (0..8).any(|i| {
        if i > 0 {
            std::thread::sleep(std::time::Duration::from_millis(15 << i.min(4)));
        }
        attempt()
    })
}
/// Replace a private file in one step, or leave the old one as it was. Each
/// try has its own temporary name, since a held one would block the next.
pub(crate) fn save_private(path: &Path, data: PlanRef, limit: usize) -> bool {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let Some(bytes) = data.encode_bounded(limit) else {
        return false;
    };
    let mut stages: Vec<PathBuf> = vec![];
    let saved = path
        .parent()
        .is_some_and(|d| std::fs::create_dir_all(d).is_ok())
        && patiently(|| {
            let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let mut name = path.as_os_str().to_owned();
            name.push(format!(".{}-{n}.tmp", std::process::id()));
            let stage = PathBuf::from(name);
            let written = std::fs::File::create_new(&stage).and_then(|mut file| {
                use std::io::Write;
                file.write_all(bytes.as_bytes())?;
                file.sync_all()
            });
            let done = written.and_then(|()| std::fs::rename(&stage, path)).is_ok();
            if !done {
                stages.push(stage);
            }
            done
        });
    for stage in stages {
        let _ = std::fs::remove_file(stage);
    }
    saved
}
fn remove(path: &Path) -> bool {
    patiently(|| std::fs::remove_file(path).is_ok() || !path.exists())
}

/// The private, per-user folder used to exchange files with the server mode.
struct Folder(PathBuf);
impl Folder {
    fn user() -> Option<Self> {
        let root = PathBuf::from(std::env::var_os("LOCALAPPDATA").filter(|s| !s.is_empty())?);
        root.is_absolute().then(|| Self(root.join("HomeCraft")))
    }
    fn latest(&self) -> PathBuf {
        self.0.join("Latest.hcplan")
    }
    fn shared(&self) -> PathBuf {
        self.0.join("Assistant").join("shared.json")
    }
    fn changes(&self) -> PathBuf {
        self.0.join("Assistant").join("changes.json")
    }
    fn history(&self) -> PathBuf {
        self.0.join("Assistant").join("history.json")
    }
    /// Read a dated file. An expired or damaged one is removed.
    fn dated(&self, path: &Path, limit: usize) -> Option<json::Owned> {
        let mut bytes = vec![];
        let read = |bytes: &mut Vec<u8>| {
            use std::io::Read;
            bytes.clear();
            std::fs::File::open(path)?
                .take(limit as u64 + 1)
                .read_to_end(bytes)
        };
        if !patiently(|| !path.exists() || read(&mut bytes).is_ok()) || !path.is_file() {
            return None;
        }
        let whole = Some(&bytes).filter(|b| b.len() <= limit);
        let file = whole.and_then(|b| json::Owned::from_bytes(b)).filter(|j| {
            let j = j.view();
            let age = now() - j.num(c"created");
            j.num(c"format") == 1. && age >= -HOUR && now() < j.num(c"expires")
        });
        if file.is_none() {
            remove(path);
        }
        file
    }
    /// Drop expired files and anything a failed write left behind.
    fn clean(&self) {
        self.dated(&self.shared(), SHARE_LIMIT);
        self.dated(&self.changes(), SET_LIMIT);
        let old = |path: &Path, hours: f64| {
            std::fs::metadata(path)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.elapsed().ok())
                .is_some_and(|age| age.as_secs_f64() > hours * HOUR)
        };
        if old(&self.latest(), 24. * 30.) {
            let _ = std::fs::remove_file(self.latest());
        }
        for folder in [self.0.clone(), self.0.join("Assistant")] {
            for entry in std::fs::read_dir(folder)
                .into_iter()
                .flatten()
                .flatten()
                .take(1000)
            {
                let path = entry.path();
                let name = entry.file_name().to_string_lossy().into_owned();
                let ours = [self.latest(), self.shared(), self.changes(), self.history()]
                    .iter()
                    .filter_map(|p| p.file_name()?.to_str())
                    .any(|p| name.starts_with(&format!("{p}.")));
                if ours && name.ends_with(".tmp") && old(&path, 1.) {
                    let _ = std::fs::remove_file(path);
                }
            }
        }
    }
    fn record(&self, entry: json::Owned) {
        let path = self.history();
        let mut all = read_bounded_json(&units_of(&path), HISTORY_LIMIT)
            .filter(|j| j.view().field(c"results").kind() == ARRAY)
            .unwrap_or_else(json::Owned::empty_object);
        all.edit().default_array(c"results");
        all.edit().field(c"results").append_owned(entry);
        while all.view().field(c"results").count() > HISTORY_ROWS {
            all.edit().field(c"results").remove(0);
        }
        while !save_private(&path, all.view(), HISTORY_LIMIT)
            && all.view().field(c"results").count() > 1
        {
            all.edit().field(c"results").remove(0);
        }
    }
}
/// Remove expired shared drawings and proposals when the app starts.
pub fn clean_assistant_files() {
    if let Some(folder) = Folder::user() {
        folder.clean();
    }
}
/// The staged floor plan offered by Create Floor Plan.
pub(crate) fn latest_plan() -> Option<PathBuf> {
    Folder::user().map(|f| f.latest())
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Wall,
    Opening,
    Room,
    Object,
    Note,
}
const KINDS: [Kind; 5] = [
    Kind::Wall,
    Kind::Opening,
    Kind::Room,
    Kind::Object,
    Kind::Note,
];
impl Kind {
    fn group(self) -> &'static CStr {
        match self {
            Self::Wall => c"walls",
            Self::Opening => c"openings",
            Self::Room => c"roomTags",
            Self::Object => c"objects",
            Self::Note => c"annotations",
        }
    }
    fn name(self) -> &'static str {
        match self {
            Self::Wall => "wall",
            Self::Opening => "opening",
            Self::Room => "room",
            Self::Object => "object",
            Self::Note => "note",
        }
    }
    fn letter(self) -> char {
        match self {
            Self::Wall => 'W',
            Self::Opening => 'D',
            Self::Room => 'R',
            Self::Object => 'F',
            Self::Note => 'T',
        }
    }
    fn holds(self, row: PlanRef) -> bool {
        self != Self::Note || row.is(c"kind", c"text")
    }
    fn fields(self) -> &'static [Field] {
        match self {
            Self::Wall => &WALL_FIELDS,
            Self::Opening => &OPENING_FIELDS,
            Self::Room => &ROOM_FIELDS,
            Self::Object => &OBJECT_FIELDS,
            Self::Note => &NOTE_FIELDS,
        }
    }
}

/// One editable property. Text fields have a length limit in `max`.
struct Field {
    key: &'static CStr,
    label: &'static str,
    unit: &'static str,
    min: f64,
    max: f64,
}
const fn field(
    key: &'static CStr,
    label: &'static str,
    unit: &'static str,
    min: f64,
    max: f64,
) -> Field {
    Field {
        key,
        label,
        unit,
        min,
        max,
    }
}
const WALL_FIELDS: [Field; 7] = [
    field(c"x1", "start X", "in", -EXTENT, EXTENT),
    field(c"y1", "start Y", "in", -EXTENT, EXTENT),
    field(c"x2", "end X", "in", -EXTENT, EXTENT),
    field(c"y2", "end Y", "in", -EXTENT, EXTENT),
    field(c"thickness", "thickness", "in", 1., 48.),
    field(c"height", "height", "in", 12., 600.),
    field(c"type", "type", "", 1., 160.),
];
const OPENING_FIELDS: [Field; 5] = [
    field(c"offset", "distance along wall", "in", 0., EXTENT),
    field(c"width", "width", "in", 6., 360.),
    field(c"height", "height", "in", 6., 240.),
    field(c"sill", "sill height", "in", 0., 240.),
    field(c"style", "style", "", 1., 160.),
];
const ROOM_FIELDS: [Field; 2] = [
    field(c"name", "name", "", 1., 80.),
    field(c"type", "type", "", 1., 160.),
];
const OBJECT_FIELDS: [Field; 7] = [
    field(c"x", "X", "in", -EXTENT, EXTENT),
    field(c"y", "Y", "in", -EXTENT, EXTENT),
    field(c"rotation", "rotation", "deg", -360., 360.),
    field(c"width", "width", "in", 0.25, 1200.),
    field(c"depth", "depth", "in", 0.25, 1200.),
    field(c"height", "height", "in", 0.25, 1200.),
    field(c"elevation", "height above floor", "in", -600., 1200.),
];
const NOTE_FIELDS: [Field; 4] = [
    field(c"x", "X", "in", -EXTENT, EXTENT),
    field(c"y", "Y", "in", -EXTENT, EXTENT),
    field(c"size", "text size", "in", 1., 48.),
    field(c"text", "text", "", 1., 1000.),
];

fn find(plan: PlanRef, id: &str) -> Option<(Kind, i32)> {
    let id = key(id);
    if id.is_empty() {
        return None;
    }
    KINDS.into_iter().find_map(|k| {
        let row = plan.field(k.group()).id_index(&id)?;
        k.holds(plan.field(k.group()).at(row)).then_some((k, row))
    })
}

/// A detected room. Rooms without a saved label are addressed by floor and
/// position, for example `floor-1@144.0,96.0`.
struct Space {
    level: CString,
    faces: DetectedFaces,
    index: usize,
    tag: Option<i32>,
}
impl Space {
    fn find(plan: PlanRef, id: &str) -> Option<Self> {
        let tags = plan.field(c"roomTags");
        let row = tags.id_index(&key(id));
        let (level, at) = if let Some(row) = row {
            let tag = tags.at(row);
            (tag.text(c"levelId").to_owned(), tag.point(c"at"))
        } else {
            let (level, at) = id.rsplit_once('@')?;
            let (x, y) = at.split_once(',')?;
            let at = v(x.trim().parse().ok()?, y.trim().parse().ok()?);
            if !(at.x.abs() <= EXTENT && at.y.abs() <= EXTENT) {
                return None;
            }
            (key(level), at)
        };
        if plan.field(c"levels").find_id(&level).is_null() {
            return None;
        }
        let faces = DetectedFaces::new(plan, &level);
        let named = row.map(|r| tags.at(r).as_ptr().cast_mut());
        let index = faces
            .rooms()
            .iter()
            .position(|r| Some(r.tag) == named)
            .or_else(|| faces.room_at(at))?;
        let tag = row.or_else(|| tags.child_index(faces.rooms()[index].tag));
        Some(Self {
            level,
            faces,
            index,
            tag,
        })
    }
    fn stamp(&self) -> String {
        ring_stamp(self.faces.corners(self.index))
    }
    /// The saved label of this room, created with the detected position.
    fn label(&self, plan: &mut PlanEdit) -> i32 {
        if let Some(row) = self.tag {
            return row;
        }
        let row = plan.view().field(c"roomTags").count();
        let mut tag = plan
            .reborrow()
            .into_new_entity(c"roomTags", Some(&self.level));
        tag.set_point(c"at", self.faces.rooms()[self.index].label);
        row
    }
}
fn ring_stamp(ring: &[V]) -> String {
    // The first corner can change with the wall order.
    let mut corners: Vec<_> = ring
        .iter()
        .map(|p| ((p.x * 16.).round() as i64, (p.y * 16.).round() as i64))
        .collect();
    corners.sort_unstable();
    hash(&[format!("{corners:?}").as_bytes()])
}
pub(crate) fn space_id(plan: PlanRef, level: &CStr, room: &Room) -> String {
    let tag = plan.field(c"roomTags").resolve_child(room.tag);
    if tag.is_null() {
        format!(
            "{}@{:.1},{:.1}",
            text(level),
            room.label.x,
            room.label.y
        )
    } else {
        text(tag.id())
    }
}

/// The part of a drawing that the assistant may see. Names of files, title
/// blocks, pictures, prices and layouts are never copied.
struct Doc {
    plan: json::Owned,
    stamps: HashMap<String, String>,
    locked: HashSet<String>,
    fingerprint: String,
}
impl Doc {
    fn capture(plan: PlanRef, library: PlanRef, floor: Option<&CStr>) -> Result<Self, String> {
        let mut out = json::Owned::empty_object();
        let mut root = out.edit();
        root.copy_field(plan, c"units");
        let settings = plan.settings();
        let mut saved = root.ensure_object(c"settings");
        for name in [
            c"unitDisplay",
            c"ceilingHeight",
            c"interiorWallType",
            c"exteriorWallType",
            c"openingDefaults",
            c"autoMergeCollinearWalls",
        ] {
            saved.copy_field(settings, name);
        }
        let limit = || format!("This drawing has over {ITEM_LIMIT} items. Share one floor instead.");
        let mut total = 0usize;
        let mut owners: HashMap<String, Vec<u8>> = HashMap::new();
        let mut locked = HashSet::new();
        let mut levels = HashSet::new();
        root.default_array(c"levels");
        for level in plan.field(c"levels").children() {
            if floor.is_none_or(|f| level.id() == f) {
                levels.insert(level.id());
                pick(
                    root.field(c"levels"),
                    level,
                    &[c"id", c"name", c"kind", c"height", c"elevation", c"floorThickness"],
                );
            }
        }
        let mut walls = HashSet::new();
        for kind in KINDS {
            let group = kind.group();
            root.default_array(group);
            for row in plan.field(group).children() {
                let inside = if kind == Kind::Opening {
                    walls.contains(row.text(c"wallId"))
                } else {
                    levels.contains(row.text(c"levelId"))
                };
                if !inside || row.id().is_empty() || !kind.holds(row) {
                    continue;
                }
                total += 1;
                if total > ITEM_LIMIT {
                    return Err(limit());
                }
                if kind == Kind::Wall {
                    walls.insert(row.id());
                }
                if group_locked(library, plan, group, row) {
                    locked.insert(text(row.id()));
                }
                let bytes = row
                    .encode_bounded(1024 * 1024)
                    .ok_or("An item in this drawing is too large to share.")?;
                owners.insert(text(row.id()), bytes.as_bytes().to_vec());
                let fields: &[&CStr] = match kind {
                    Kind::Wall => &[
                        c"id", c"levelId", c"a", c"b", c"thickness", c"height", c"heightB",
                        c"kind", c"typeId", c"typeAuto", c"reverseLayers", c"extSide",
                        c"noRoomDef", c"curve", c"pony",
                    ],
                    Kind::Opening => &[
                        c"id", c"wallId", c"kind", c"style", c"offset", c"width", c"height",
                        c"sill", c"location", c"hingeAtB",
                    ],
                    Kind::Room => &[c"id", c"levelId", c"at", c"name", c"type"],
                    Kind::Object => &[
                        c"id", c"levelId", c"catalogId", c"label", c"x", c"y", c"rotation",
                        c"width", c"depth", c"height", c"elevation", c"host",
                    ],
                    Kind::Note => &[c"id", c"levelId", c"kind", c"at", c"text", c"size"],
                };
                pick(root.field(group), row, fields);
                if kind == Kind::Opening && row.has(c"mulled") {
                    let last = root.view().field(group).count() - 1;
                    root.field(group).at(last).replace_object(c"mulled");
                }
            }
        }
        root.default_array(c"wallTypes");
        for row in plan.field(c"wallTypes").children().take(1024) {
            pick(
                root.field(c"wallTypes"),
                row,
                &[c"id", c"name", c"main", c"use", c"layers"],
            );
        }
        root.default_array(c"customMaterials");
        for row in plan.field(c"customMaterials").children().take(4096) {
            pick(
                root.field(c"customMaterials"),
                row,
                &[c"id", c"name", c"category", c"color"],
            );
        }
        root.replace_object(c"materials");
        for row in plan.field(c"materials").children() {
            let name = text(row.key().unwrap_or_default());
            // Identifiers can contain a colon, so try each split.
            let owner = name
                .match_indices(':')
                .map(|(i, _)| &name[..i])
                .find(|owner| owners.contains_key(*owner))
                .map(str::to_owned);
            if let (Some(owner), STRING) = (owner, row.kind()) {
                let bytes = owners.entry(owner).or_default();
                bytes.push(0);
                bytes.extend(name.as_bytes());
                bytes.push(0);
                bytes.extend(row.as_text().to_bytes());
                root.field(c"materials").set_text(&key(&name), row.as_text());
            }
        }
        let mut stamps: HashMap<_, _> = owners
            .into_iter()
            .map(|(id, bytes)| (id, hash(&[&bytes])))
            .collect();
        for level in out.view().field(c"levels").children() {
            let faces = DetectedFaces::new(out.view(), level.id());
            for (i, room) in faces.rooms().iter().enumerate() {
                let id = space_id(out.view(), level.id(), room);
                let ring = ring_stamp(faces.corners(i));
                let old = stamps.remove(&id).unwrap_or_default();
                stamps.insert(id, hash(&[old.as_bytes(), ring.as_bytes()]));
            }
        }
        let encoded = out
            .view()
            .encode_bounded(SHARE_LIMIT - 64 * 1024)
            .ok_or("This drawing is too large to share. Share one floor instead.")?;
        let mut sorted: Vec<_> = stamps.iter().collect();
        sorted.sort();
        let fingerprint = hash(&[encoded.as_bytes(), format!("{sorted:?}").as_bytes()]);
        Ok(Self {
            plan: out,
            stamps,
            locked,
            fingerprint,
        })
    }

    fn write(&self, source: &str) -> json::Owned {
        let mut out = json::Owned::empty_object();
        let mut root = out.edit();
        root.set_number(c"format", 1.);
        root.set_number(c"created", now());
        root.set_number(c"expires", now() + SHARE_HOURS * HOUR);
        root.set_text(c"fingerprint", &key(&self.fingerprint));
        root.set_text(c"source", &key(source));
        root.copy_value(c"plan", self.plan.view());
        root.replace_object(c"stamps");
        for (id, stamp) in &self.stamps {
            root.field(c"stamps").set_text(&key(id), &key(stamp));
        }
        let locked: Vec<_> = self.locked.iter().map(|s| key(s)).collect();
        root.set_strings(c"locked", locked.iter().map(CString::as_c_str));
        out
    }

    fn read(file: PlanRef) -> Option<Self> {
        let plan = file.field(c"plan");
        if plan.kind() != OBJECT {
            return None;
        }
        Some(Self {
            plan: plan.duplicate()?,
            stamps: file
                .field(c"stamps")
                .children()
                .filter_map(|s| Some((text(s.key()?), text(s.as_text()))))
                .collect(),
            locked: file
                .field(c"locked")
                .children()
                .map(|s| text(s.as_text()))
                .collect(),
            fingerprint: text(file.text(c"fingerprint")),
        })
    }
}
fn pick(mut rows: PlanEdit, source: PlanRef, fields: &[&CStr]) {
    let mut row = rows.append_object();
    for name in fields {
        row.copy_field(source, name);
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Action {
    Update,
    Delete,
    Add,
    Paint,
}
struct Change {
    action: Action,
    id: String,
    label: String,
    kind: String,
    floor: String,
    wall: String,
    item: String,
    surface: String,
    material: String,
    reason: String,
    set: json::Owned,
    base: Vec<(String, String)>,
}
struct ChangeSet {
    id: String,
    title: String,
    summary: String,
    fingerprint: String,
    source: String,
    changes: Vec<Change>,
}
fn plain_text(node: PlanRef, name: &CStr, max: usize, lines: bool) -> Result<String, String> {
    let field = node.field(name);
    let label = text(name);
    if field.is_null() {
        return Ok(String::new());
    }
    let value = field
        .as_text()
        .to_str()
        .ok()
        .filter(|_| field.kind() == STRING)
        .ok_or_else(|| format!("{label} must be text"))?;
    if value.chars().count() > max {
        return Err(format!("{label} is over {max} characters"));
    }
    if value.chars().any(|c| c.is_control() && !(lines && c == '\n')) {
        return Err(format!("{label} has control characters"));
    }
    Ok(value.to_owned())
}
impl Change {
    fn parse(node: PlanRef, staged: bool) -> Result<Self, String> {
        const KEYS: [&CStr; 11] = [
            c"action", c"id", c"ref", c"kind", c"floor", c"wall", c"item", c"surface",
            c"material", c"reason", c"set",
        ];
        if node.kind() != OBJECT {
            return Err("each change must be an object".into());
        }
        for child in node.children() {
            let name = child.key().unwrap_or_default();
            if !KEYS.contains(&name) && !(staged && name == c"base") {
                return Err(format!("unknown field \"{}\"", clip(&text(name), 40)));
            }
        }
        let read = |name: &CStr| plain_text(node, name, 160, false);
        let action = match &*read(c"action")? {
            "update" => Action::Update,
            "delete" => Action::Delete,
            "add" => Action::Add,
            "set_material" => Action::Paint,
            _ => return Err("action must be update, delete, add or set_material".into()),
        };
        let set = node.field(c"set");
        if !set.is_null() && (set.kind() != OBJECT || set.count() > 16) {
            return Err("set must be an object with up to 16 properties".into());
        }
        let out = Self {
            action,
            id: read(c"id")?,
            label: read(c"ref")?,
            kind: read(c"kind")?,
            floor: read(c"floor")?,
            wall: read(c"wall")?,
            item: read(c"item")?,
            surface: read(c"surface")?,
            material: read(c"material")?,
            reason: plain_text(node, c"reason", 400, true)?,
            set: set.duplicate().unwrap_or_else(json::Owned::empty_object),
            base: node
                .field(c"base")
                .children()
                .take(8)
                .filter_map(|b| Some((text(b.key()?), text(b.as_text()))))
                .collect(),
        };
        // A field that the action does not use is a misunderstanding.
        let unused: &[(&str, bool)] = &match action {
            Action::Add => [
                ("id", !out.id.is_empty()),
                ("surface", !out.surface.is_empty()),
                ("material", !out.material.is_empty()),
                ("wall", !out.wall.is_empty() && !matches!(&*out.kind, "door" | "window" | "opening")),
                ("item", !out.item.is_empty() && out.kind != "object"),
            ],
            Action::Paint => [
                ("ref", !out.label.is_empty()),
                ("kind", !out.kind.is_empty()),
                ("set", out.set.view().count() > 0),
                ("wall", !out.wall.is_empty()),
                ("item", !out.item.is_empty()),
            ],
            _ => [
                ("ref", !out.label.is_empty()),
                ("kind", !out.kind.is_empty()),
                ("surface", !out.surface.is_empty()),
                ("material", !out.material.is_empty()),
                ("wall, item or set", {
                    !out.wall.is_empty()
                        || !out.item.is_empty()
                        || action == Action::Delete && out.set.view().count() > 0
                }),
            ],
        };
        if let Some((name, _)) = unused.iter().find(|(_, used)| *used) {
            return Err(format!("{name} is not used by this action"));
        }
        if action != Action::Add && out.id.is_empty() {
            return Err("id is required".into());
        }
        if action == Action::Update && out.set.view().count() == 0 {
            return Err("set needs at least one property".into());
        }
        if !out.label.is_empty()
            && (out.label.len() > 40
                || !out
                    .label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')))
        {
            return Err("ref must be up to 40 letters, digits, - or _".into());
        }
        Ok(out)
    }
    /// Check `set` against the whitelist of one kind of item.
    fn check(&self, kind: Kind) -> Result<(), String> {
        for value in self.set.view().children() {
            let name = value.key().unwrap_or_default();
            let Some(f) = kind.fields().iter().find(|f| f.key == name) else {
                let names: Vec<_> = kind.fields().iter().map(|f| text(f.key)).collect();
                return Err(format!(
                    "set.{} is not editable. A {} accepts {}",
                    clip(&text(name), 40),
                    kind.name(),
                    names.join(", ")
                ));
            };
            if f.unit.is_empty() {
                let value = plain_text(self.set.view(), f.key, f.max as usize, name == c"text")?;
                if value.trim().is_empty() {
                    return Err(format!("set.{} cannot be empty", text(name)));
                }
            } else if value.kind() != NUMBER
                || !(f.min..=f.max).contains(&value.scalar_number())
            {
                return Err(format!(
                    "set.{} must be {} to {} {}",
                    text(name),
                    f.min,
                    f.max,
                    f.unit
                ));
            }
        }
        Ok(())
    }
    fn number(&self, name: &CStr, fallback: f64) -> f64 {
        self.set.view().number(name, fallback)
    }
}
impl ChangeSet {
    fn parse(root: PlanRef, staged: bool) -> Result<Self, String> {
        let keys: &[&CStr] = if staged {
            &[
                c"format", c"created", c"expires", c"id", c"source", c"fingerprint", c"title",
                c"summary", c"changes",
            ]
        } else {
            &[c"fingerprint", c"title", c"summary", c"changes"]
        };
        if !only(root, keys) {
            return Err("Use only fingerprint, title, summary and changes.".into());
        }
        let list = root.field(c"changes");
        if list.kind() != ARRAY || !(1..=CHANGE_LIMIT as i32).contains(&list.count()) {
            return Err(format!("Use 1 to {CHANGE_LIMIT} changes."));
        }
        let head = |name: &CStr, max| {
            plain_text(root, name, max, true).map_err(|e| format!("{e}."))
        };
        let mut problems = vec![];
        let mut changes = vec![];
        for (i, node) in list.children().enumerate() {
            match Change::parse(node, staged) {
                Ok(change) => changes.push(change),
                Err(e) => problems.push(format!("Change {}: {e}.", i + 1)),
            }
        }
        if !problems.is_empty() {
            problems.truncate(10);
            return Err(problems.join("\n"));
        }
        Ok(Self {
            id: head(c"id", 80)?,
            title: head(c"title", 120)?,
            summary: head(c"summary", 1000)?,
            fingerprint: head(c"fingerprint", 80)?,
            source: head(c"source", 80)?,
            changes,
        })
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Mark {
    Added,
    Changed,
    Removed,
}
/// What one change did, in plain words.
#[derive(Default, Clone)]
struct Done {
    text: String,
    level: String,
    warnings: Vec<String>,
    marks: Vec<(String, Mark)>,
    created: String,
    geometry: bool,
}

#[derive(Clone, Copy)]
struct Names<'a> {
    plan: PlanRef<'a>,
    library: PlanRef<'a>,
}
impl<'a> Names<'a> {
    fn len(self, x: f64) -> String {
        plan_length_text(self.plan, x).into_owned()
    }
    fn floor(self, id: &CStr) -> String {
        let level = self.plan.field(c"levels").find_id(id);
        clip(&text(level.text(c"name")), 60)
    }
    fn level(self, kind: Kind, row: PlanRef<'a>) -> &'a CStr {
        if kind == Kind::Opening {
            self.plan
                .field(c"walls")
                .find_id(row.text(c"wallId"))
                .text(c"levelId")
        } else {
            row.text(c"levelId")
        }
    }
    fn style(self, row: PlanRef) -> String {
        clip(&text(catalog_definition(self.library, row).text(c"label")), 80)
    }
    fn object(self, row: PlanRef) -> String {
        let label = row.text(c"label");
        let name = if label.is_empty() {
            catalog_definition(self.library, row).text(c"name")
        } else {
            label
        };
        if name.is_empty() {
            "Object".into()
        } else {
            clip(&text(name), 80)
        }
    }
    fn room_type(self, id: &CStr) -> String {
        let id = if id.is_empty() { c"unspecified" } else { id };
        let label = self.library.field(c"rooms").find_id(id).text(c"label");
        clip(&text(if label.is_empty() { id } else { label }), 80)
    }
    fn room(self, tag: PlanRef) -> String {
        let name = tag.text(c"name");
        if name.is_empty() {
            if tag.text(c"type").is_empty() {
                "Room".into()
            } else {
                self.room_type(tag.text(c"type"))
            }
        } else {
            clip(&text(name), 80)
        }
    }
    fn material(self, id: &CStr) -> String {
        let name = material_named(self.library, self.plan, id).text(c"name");
        if id.is_empty() {
            "default finish".into()
        } else {
            clip(&text(if name.is_empty() { id } else { name }), 80)
        }
    }
    fn title(self, kind: Kind, row: PlanRef) -> String {
        let what = match kind {
            Kind::Wall => format!("Wall {} long", self.len(length(row.direction()))),
            Kind::Opening => {
                let name = match row.text(c"kind").to_bytes() {
                    b"door" => "Door",
                    b"window" => "Window",
                    _ => "Opening",
                };
                format!(
                    "{name} {} x {}",
                    self.len(row.num(c"width")),
                    self.len(row.num(c"height"))
                )
            }
            Kind::Room => self.room(row),
            Kind::Object => self.object(row),
            Kind::Note => format!("Note \"{}\"", clip(&text(row.text(c"text")), 40)),
        };
        format!("{what} on {}", self.floor(self.level(kind, row)))
    }
    fn number(self, kind: Kind, row: PlanRef, name: &CStr) -> f64 {
        match (kind, name.to_bytes()) {
            (Kind::Wall, b"x1") => row.point(c"a").x,
            (Kind::Wall, b"y1") => row.point(c"a").y,
            (Kind::Wall, b"x2") => row.point(c"b").x,
            (Kind::Wall, b"y2") => row.point(c"b").y,
            (Kind::Note, b"x" | b"y") => row.field(c"at").num(name),
            (Kind::Object, b"rotation") => row.num(name).to_degrees(),
            _ => row.num(name),
        }
    }
    /// The value as the assistant writes it.
    fn raw(self, kind: Kind, row: PlanRef<'a>, name: &CStr) -> String {
        match (kind, name.to_bytes()) {
            (Kind::Wall, b"type") => text(row.text(c"typeId")),
            (Kind::Opening, b"style") => text(catalog_definition(self.library, row).id()),
            _ => text(row.text(name)),
        }
    }
    /// The value as shown to a person.
    fn shown(self, kind: Kind, row: PlanRef<'a>, f: &Field) -> String {
        match (kind, f.key.to_bytes()) {
            (Kind::Wall, b"type") => {
                let ty = self.plan.field(c"wallTypes").find_id(row.text(c"typeId"));
                clip(&text(ty.text(c"name")), 80)
            }
            (Kind::Opening, b"style") => self.style(row),
            (Kind::Room, b"type") => self.room_type(row.text(c"type")),
            (_, b"text" | b"name") => format!("\"{}\"", clip(&text(row.text(f.key)), 60)),
            (_, b"rotation") => format!("{:.1} degrees", self.number(kind, row, f.key)),
            _ => self.len(self.number(kind, row, f.key)),
        }
    }
    fn surfaces(self, kind: Kind, row: PlanRef<'a>) -> Vec<CString> {
        let mut out: Vec<CString> = match kind {
            Kind::Wall => vec![c"left".into(), c"right".into()],
            Kind::Room => vec![c"floor".into(), c"ceiling".into(), c"walls".into()],
            Kind::Note => vec![],
            Kind::Opening => [
                c"leaf", c"frame", c"glass", c"casing", c"hardware", c"lining", c"shutter",
            ]
            .into_iter()
            .filter(|slot| !self.lookup().opening(row, slot).is_empty())
            .map(CStr::to_owned)
            .collect(),
            Kind::Object => {
                let cabinet = cabinet_spec(self.library, row);
                let slots = if cabinet.is_null() {
                    catalog_definition(self.library, row).field(c"slots")
                } else {
                    let families = self.library.field(c"cabinets").field(c"family");
                    let own = families.field(cabinet.text(c"family")).field(c"mat");
                    if own.is_null() {
                        families.field(c"base").field(c"mat")
                    } else {
                        own
                    }
                };
                slots
                    .children()
                    .filter_map(|s| s.key().map(CStr::to_owned))
                    .collect()
            }
        };
        out.truncate(40);
        out
    }
    fn lookup(self) -> SurfaceLookup<'a> {
        SurfaceLookup {
            plan: self.plan,
            library: self.library,
            loaded: self.library,
        }
    }
    fn finish(self, kind: Kind, row: PlanRef<'a>, slot: &CStr) -> &'a CStr {
        let look = self.lookup();
        let own = look.override_for(row, slot);
        if !own.is_empty() || kind == Kind::Room && slot == c"walls" {
            return own;
        }
        look.default_for(row, slot)
    }
}

/// Find a material by id, then by its exact name.
fn material_id(plan: PlanRef, library: PlanRef, name: &str) -> Result<CString, String> {
    let wanted = key(name);
    if !material_named(library, plan, &wanted).is_null() {
        return Ok(wanted);
    }
    let lower = name.trim().to_lowercase();
    let mut close = vec![];
    let mut exact: Vec<CString> = vec![];
    for m in plan
        .field(c"customMaterials")
        .children()
        .chain(library.field(c"materials").children())
    {
        let title = text(m.text(c"name")).to_lowercase();
        if title == lower {
            exact.push(m.id().to_owned());
        } else if close.len() < 5 && !lower.is_empty() && title.contains(&lower) {
            close.push(format!("{} ({})", clip(&text(m.id()), 60), clip(&title, 60)));
        }
    }
    match exact.len() {
        1 => Ok(exact.remove(0)),
        0 if close.is_empty() => Err("no material has that id or name. Use search_materials".into()),
        0 => Err(format!("no exact material match. Similar: {}", close.join(", "))),
        _ => Err("several materials share that name. Use a material id".into()),
    }
}

struct Engine<'a> {
    library: PlanRef<'a>,
    catalog: PlanRef<'a>,
    locked: &'a HashSet<String>,
}
type Refs = HashMap<String, (usize, String)>;

impl Engine<'_> {
    fn names<'b>(&'b self, plan: PlanRef<'b>) -> Names<'b> {
        Names {
            plan,
            library: self.library,
        }
    }
    fn unlocked(&self, id: &str) -> Result<(), String> {
        if self.locked.contains(id) {
            Err("this item is on a locked layer".into())
        } else {
            Ok(())
        }
    }

    /// Apply one change through the same routines the editor uses. The
    /// caller works on a copy, or restores the drawing after an error.
    fn apply(&self, plan: &mut PlanEdit, refs: &Refs, change: &Change) -> Result<Done, String> {
        let real = |id: &str| refs.get(id).map_or_else(|| id.to_owned(), |(_, id)| id.clone());
        match change.action {
            Action::Add => self.add(plan, change, &real(&change.wall)),
            Action::Paint => self.paint(plan, change, &real(&change.id)),
            Action::Delete => self.delete(plan, &real(&change.id)),
            Action::Update => {
                let id = real(&change.id);
                match find(plan.view(), &id) {
                    Some((kind, row)) if kind != Kind::Room => {
                        change.check(kind)?;
                        self.unlocked(&id)?;
                        self.update(plan, change, kind, row, &id)
                    }
                    _ => self.update_room(plan, change, &id),
                }
            }
        }
    }

    fn compare(&self, change: &Change, kind: Kind, old: Names, a: PlanRef, new: Names, b: PlanRef) -> String {
        kind.fields()
            .iter()
            .filter(|f| change.set.view().has(f.key))
            .map(|f| {
                // Both rows stay readable for this comparison.
                let (from, to) = (
                    Names { plan: old.plan, library: self.library }.shown(kind, a, f),
                    Names { plan: new.plan, library: self.library }.shown(kind, b, f),
                );
                if from == to {
                    format!("{} {to}", f.label)
                } else {
                    format!("{} {from} to {to}", f.label)
                }
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn update(&self, plan: &mut PlanEdit, change: &Change, kind: Kind, row: i32, id: &str) -> Result<Done, String> {
        let before = plan.view().duplicate().ok_or("not enough memory")?;
        let old = before.view().field(kind.group()).at(row);
        let mut done = Done {
            level: text(self.names(before.view()).level(kind, old)),
            marks: vec![(id.to_owned(), Mark::Changed)],
            geometry: kind == Kind::Wall,
            ..Done::default()
        };
        match kind {
            Kind::Wall => self.update_wall(plan, change, row, id, &mut done)?,
            Kind::Opening => self.update_opening(plan, change, row)?,
            Kind::Object => self.update_object(plan, change, row, &mut done)?,
            Kind::Note => {
                let mut note = plan.field(c"annotations").into_at(row);
                let at = note.view().point(c"at");
                note.set_point(c"at", v(change.number(c"x", at.x), change.number(c"y", at.y)));
                if change.set.view().has(c"size") {
                    note.set_number(c"size", change.number(c"size", 8.));
                }
                if change.set.view().has(c"text") {
                    note.set_text(c"text", change.set.view().text(c"text"));
                }
            }
            Kind::Room => return Err("use the room id".into()),
        }
        let after = plan.view();
        let Some((_, row)) = find(after, id) else {
            return Err("this would join the wall to another one. Move it a little less".into());
        };
        done.text = format!(
            "{}: {}",
            self.names(before.view()).title(kind, old),
            self.compare(
                change,
                kind,
                self.names(before.view()),
                old,
                self.names(after),
                after.field(kind.group()).at(row)
            )
        );
        Ok(done)
    }

    fn update_wall(&self, plan: &mut PlanEdit, change: &Change, row: i32, id: &str, done: &mut Done) -> Result<(), String> {
        let set = change.set.view();
        let wall = plan.view().field(c"walls").at(row);
        if !wall.field(c"curve").is_null() {
            return Err("curved walls can only be edited in the app".into());
        }
        let divider = matches!(wall.text(c"kind").to_bytes(), b"divider" | b"slab-footing");
        if set.has(c"height") {
            let height = change.number(c"height", 0.);
            if !wall.field(c"heightB").is_null() {
                return Err("this wall has a sloped top. Change its height in the app".into());
            }
            if wall.field(c"pony").num(c"height") >= height {
                return Err("the wall must be taller than its lower part".into());
            }
            let top = plan
                .view()
                .field(c"openings")
                .children()
                .filter(|o| o.is(c"wallId", wall.id()))
                .map(|o| o.num(c"sill") + o.num(c"height"))
                .fold(0., f64::max);
            if top > height + 0.01 {
                return Err("a door or window in this wall is taller than that".into());
            }
            plan.field(c"walls").at(row).set_number(c"height", height);
        }
        if set.has(c"type") || set.has(c"thickness") {
            if divider {
                return Err("this kind of wall has no type or thickness to edit".into());
            }
            self.wall_type(plan, change, row)?;
        }
        if [c"x1", c"y1", c"x2", c"y2"].iter().any(|k| set.has(k)) {
            let wall = plan.view().field(c"walls").at(row);
            let (a, b) = (wall.point(c"a"), wall.point(c"b"));
            let a = v(change.number(c"x1", a.x), change.number(c"y1", a.y));
            let b = v(change.number(c"x2", b.x), change.number(c"y2", b.y));
            if dist(a, b) < 6. {
                return Err("a wall must be at least 6 in long".into());
            }
            let widths = |plan: PlanRef| {
                let mut all: Vec<_> = plan
                    .field(c"openings")
                    .children()
                    .map(|o| (text(o.id()), o.num(c"width"), o.num(c"height")))
                    .collect();
                all.sort_by(|a, b| a.0.cmp(&b.0));
                all
            };
            let original = widths(plan.view());
            let neighbors: HashMap<_, _> = plan
                .view()
                .field(c"walls")
                .children()
                .map(|w| (text(w.id()), (w.point(c"a"), w.point(c"b"))))
                .collect();
            let node = plan.view().field(c"walls").at(row).as_ptr().cast_mut();
            if !reposition_wall(plan.reborrow(), self.library, node, a, b) {
                return Err("the wall cannot move there".into());
            }
            if plan.view().field(c"walls").count() as usize != neighbors.len() {
                return Err("this would join two walls. Move it a little less".into());
            }
            // The editor refits doors on the next commit. Show it here first.
            refit_wall_openings(plan.reborrow());
            if widths(plan.view()) != original {
                return Err("a door or window would no longer fit in the wall".into());
            }
            let mut moved = 0;
            for w in plan.view().field(c"walls").children() {
                if w.id() == key(id).as_c_str() {
                    continue;
                }
                let spot = (w.point(c"a"), w.point(c"b"));
                if neighbors
                    .get(&text(w.id()))
                    .is_some_and(|old| dist(old.0, spot.0) + dist(old.1, spot.1) > 0.01)
                {
                    self.unlocked(&text(w.id()))
                        .map_err(|_| "a joined wall is on a locked layer")?;
                    moved += 1;
                    done.marks.push((text(w.id()), Mark::Changed));
                }
            }
            if moved > 0 {
                done.warnings
                    .push(format!("Joined walls move or stretch to follow ({moved})."));
            }
        }
        Ok(())
    }

    /// Assign a named type, resize it to a new thickness, or both.
    fn wall_type(&self, plan: &mut PlanEdit, change: &Change, row: i32) -> Result<(), String> {
        let set = change.set.view();
        let types = plan.view().field(c"wallTypes");
        let name = if set.has(c"type") {
            set.text(c"type")
        } else {
            plan.view().field(c"walls").at(row).text(c"typeId")
        }
        .to_owned();
        let mut index = types.id_index(&name);
        if index.is_none() && set.has(c"type") {
            let ids: Vec<_> = types.children().take(30).map(|t| text(t.id())).collect();
            return Err(format!("unknown wall type. Use one of {}", ids.join(", ")));
        }
        let width = change.number(c"thickness", 0.);
        if let (Some(i), true) = (index, width > 0.) {
            index = resize_wall_type(plan.reborrow(), i, width);
        }
        let node = plan.view().field(c"walls").at(row).as_ptr().cast_mut();
        if let Some(i) = index {
            if !assign_wall_type(self.library, plan.reborrow(), i, [node].into_iter()) {
                return Err("that wall type cannot be used here".into());
            }
        }
        if width > 0. {
            let mut wall = plan.field(c"walls").into_at(row);
            if (wall.view().num(c"thickness") - width).abs() > 0.01 {
                if index.is_some() {
                    return Err("that wall type cannot be made this thick or thin".into());
                }
                wall.set_number(c"thickness", width);
                wall.unset(c"typeAuto");
            }
        }
        Ok(())
    }

    fn fit(plan: PlanRef, draft: &mut json::Owned, wall: PlanRef, offset: f64) -> Result<(), String> {
        if !position_opening_draft(plan, wall, draft.edit(), offset)
            || (draft.view().num(c"offset") - offset).abs() > 0.01
        {
            return Err(
                "it does not fit there. Check width, height, sill, offset and other openings"
                    .into(),
            );
        }
        Ok(())
    }
    fn style(&self, draft: &mut json::Owned, name: &CStr) -> Result<(), String> {
        let styles = self.library.field(c"styles");
        let style = styles.find_id(name);
        let kind = draft.view().text(c"kind");
        if style.is_null() || !style.is(c"kind", kind) {
            let ids: Vec<_> = styles
                .children()
                .filter(|s| s.is(c"kind", kind))
                .take(40)
                .map(|s| text(s.id()))
                .collect();
            return Err(format!(
                "unknown {} style. Use one of {}",
                text(kind),
                ids.join(", ")
            ));
        }
        draft.edit().set_text(c"style", style.id());
        Ok(())
    }

    fn update_opening(&self, plan: &mut PlanEdit, change: &Change, row: i32) -> Result<(), String> {
        let set = change.set.view();
        let item = plan.view().field(c"openings").at(row);
        if !item.field(c"mulled").is_null() {
            return Err("joined units can only be edited in the app".into());
        }
        if item.is(c"kind", c"door") && change.number(c"sill", 0.) != 0. {
            return Err("a door has no sill height".into());
        }
        let mut draft = item.duplicate().ok_or("not enough memory")?;
        for name in [c"width", c"height", c"sill"] {
            draft.edit().copy_field(set, name);
        }
        if set.has(c"style") {
            self.style(&mut draft, set.text(c"style"))?;
        }
        if set.has(c"offset") || set.has(c"width") || set.has(c"height") || set.has(c"sill") {
            let wall = plan.view().field(c"walls").find_id(item.text(c"wallId"));
            let offset = change.number(c"offset", item.num(c"offset"));
            Self::fit(plan.view(), &mut draft, wall, offset)?;
        }
        plan.field(c"openings").at(row).replace_contents(draft);
        Ok(())
    }

    fn update_object(&self, plan: &mut PlanEdit, change: &Change, row: i32, done: &mut Done) -> Result<(), String> {
        let set = change.set.view();
        let objects = plan.view().field(c"objects");
        let item = objects.at(row);
        let moves = [c"x", c"y", c"rotation", c"elevation"]
            .iter()
            .any(|k| set.has(k));
        if moves
            && objects
                .children()
                .any(|parent| carries_fixture(self.library, parent, item))
        {
            return Err("this item sits in a cabinet. Move the cabinet instead".into());
        }
        let from = item.xy();
        let to = v(change.number(c"x", from.x), change.number(c"y", from.y));
        let angle = change
            .number(c"rotation", item.num(c"rotation").to_degrees())
            .to_radians();
        let turn = angle - item.num(c"rotation");
        let lift = change.number(c"elevation", item.num(c"elevation")) - item.num(c"elevation")
            + change.number(c"height", item.num(c"height"))
            - item.num(c"height");
        let carried: Vec<i32> = objects
            .children()
            .enumerate()
            .filter(|(_, child)| carries_fixture(self.library, item, *child))
            .map(|(i, _)| i as i32)
            .collect();
        for &i in &carried {
            let mut child = plan.field(c"objects").into_at(i);
            let at = add(to, rotate(sub(child.view().xy(), from), turn));
            let (r, e) = (child.view().num(c"rotation"), child.view().num(c"elevation"));
            child.set_xy(at);
            child.set_number(c"rotation", r + turn);
            child.set_number(c"elevation", e + lift);
            done.marks.push((text(child.view().id()), Mark::Changed));
        }
        if !carried.is_empty() && (moves || lift != 0.) {
            done.warnings
                .push(format!("Items built into it move too ({}).", carried.len()));
        }
        let mut item = plan.field(c"objects").into_at(row);
        if set.has(c"x") || set.has(c"y") {
            item.set_xy(to);
        }
        if set.has(c"rotation") {
            item.set_number(c"rotation", angle);
        }
        for name in [c"width", c"depth", c"height", c"elevation"] {
            item.copy_field(set, name);
        }
        self.outside(plan.view(), row, done);
        Ok(())
    }
    fn outside(&self, plan: PlanRef, row: i32, done: &mut Done) {
        let item = plan.field(c"objects").at(row);
        let faces = DetectedFaces::new(plan, item.text(c"levelId"));
        if !faces.rooms().is_empty() && faces.room_at(item.xy()).is_none() {
            done.warnings
                .push("The item is outside every closed room.".into());
        }
    }

    fn update_room(&self, plan: &mut PlanEdit, change: &Change, id: &str) -> Result<Done, String> {
        let space = Space::find(plan.view(), id)
            .ok_or("no item or closed room has that id. Use list_items to find it")?;
        change.check(Kind::Room)?;
        self.unlocked(id)?;
        let set = change.set.view();
        if set.has(c"type") && self.library.field(c"rooms").find_id(set.text(c"type")).is_null() {
            let ids: Vec<_> = self.library.field(c"rooms").children().map(|r| text(r.id())).collect();
            return Err(format!("unknown room type. Use one of {}", ids.join(", ")));
        }
        let row = space.label(plan);
        let before = plan.view().duplicate().ok_or("not enough memory")?;
        if set.has(c"type") {
            set_room_type(self.library, plan.reborrow(), row, set.text(c"type"));
        }
        if set.has(c"name") {
            plan.field(c"roomTags")
                .at(row)
                .set_text(c"name", set.text(c"name"));
        }
        let old = before.view().field(c"roomTags").at(row);
        let new = plan.view().field(c"roomTags").at(row);
        Ok(Done {
            text: format!(
                "{}: {}",
                self.names(before.view()).title(Kind::Room, old),
                self.compare(change, Kind::Room, self.names(before.view()), old, self.names(plan.view()), new)
            ),
            level: text(&space.level),
            marks: vec![(text(new.id()), Mark::Changed), (id.to_owned(), Mark::Changed)],
            ..Done::default()
        })
    }

    fn delete(&self, plan: &mut PlanEdit, id: &str) -> Result<Done, String> {
        let Some((kind, row)) = find(plan.view(), id).filter(|(k, _)| *k != Kind::Room) else {
            return Err(if Space::find(plan.view(), id).is_some() {
                "rooms come from their walls and cannot be deleted".into()
            } else {
                "no item has that id. It may already be deleted".to_string()
            });
        };
        self.unlocked(id)?;
        let item = plan.view().field(kind.group()).at(row);
        if !item.field(c"curve").is_null() {
            return Err("curved walls can only be edited in the app".into());
        }
        let mut done = Done {
            text: format!("Delete {}", self.names(plan.view()).title(kind, item)),
            level: text(self.names(plan.view()).level(kind, item)),
            marks: vec![(id.to_owned(), Mark::Removed)],
            geometry: kind == Kind::Wall,
            ..Done::default()
        };
        let mut extra = |group: &CStr, carried: &dyn Fn(PlanRef) -> bool| -> Result<usize, String> {
            let mut n = 0;
            for child in plan.view().field(group).children().filter(|c| carried(*c)) {
                self.unlocked(&text(child.id()))?;
                done.marks.push((text(child.id()), Mark::Removed));
                n += 1;
            }
            Ok(n)
        };
        let count = match kind {
            Kind::Wall => extra(c"openings", &|o| o.is(c"wallId", item.id()))?,
            Kind::Object => extra(c"objects", &|o| carries_fixture(self.library, item, o))?,
            _ => 0,
        };
        if count > 0 {
            done.warnings.push(if kind == Kind::Wall {
                format!("Doors, windows and openings in it are deleted too ({count}).")
            } else {
                format!("Items built into it are deleted too ({count}).")
            });
        }
        if !erase_row(self.library, plan, kind.group(), row) {
            return Err("the item could not be deleted".into());
        }
        Ok(done)
    }

    fn add(&self, plan: &mut PlanEdit, change: &Change, wall: &str) -> Result<Done, String> {
        let kind = match &*change.kind {
            "wall" => Kind::Wall,
            "door" | "window" | "opening" => Kind::Opening,
            "object" => Kind::Object,
            "note" => Kind::Note,
            _ => return Err("kind must be wall, door, window, opening, object or note".into()),
        };
        change.check(kind)?;
        let set = change.set.view();
        let need = |names: &[&CStr]| match names.iter().find(|n| !set.has(n)) {
            Some(n) => Err(format!("set.{} is required", text(n))),
            None => Ok(()),
        };
        let floor = key(&change.floor);
        let level = plan.view().field(c"levels").id_index(&floor);
        if kind == Kind::Opening {
            if !floor.is_empty() {
                return Err("an opening uses the floor of its wall. Leave out floor".into());
            }
        } else if level.is_none() {
            return Err("floor must be the id of a floor".into());
        }
        let row = match kind {
            Kind::Wall => {
                need(&[c"x1", c"y1", c"x2", c"y2"])?;
                self.add_wall(plan, change, &floor)?
            }
            Kind::Opening => {
                need(&[c"offset"])?;
                self.add_opening(plan, change, wall)?
            }
            Kind::Object => {
                need(&[c"x", c"y"])?;
                self.add_object(plan, change, level.unwrap_or(0))?
            }
            _ => {
                need(&[c"x", c"y", c"text"])?;
                let row = plan.view().field(c"annotations").count();
                let mut note = plan.reborrow().into_new_entity(c"annotations", Some(&floor));
                note.set_text(c"kind", c"text");
                note.set_text(c"text", set.text(c"text"));
                note.set_text(c"align", c"left");
                note.set_number(c"size", change.number(c"size", 6.));
                note.set_point(c"at", v(change.number(c"x", 0.), change.number(c"y", 0.)));
                row
            }
        };
        let names = self.names(plan.view());
        let item = plan.view().field(kind.group()).at(row);
        let mut done = Done {
            text: format!("Add {}", names.title(kind, item)),
            level: text(names.level(kind, item)),
            marks: vec![(text(item.id()), Mark::Added)],
            created: text(item.id()),
            geometry: kind == Kind::Wall,
            ..Done::default()
        };
        done.text += &match kind {
            Kind::Wall => {
                let ty = plan.view().field(c"wallTypes").find_id(item.text(c"typeId"));
                format!(
                    ", {} thick, {} high{}",
                    names.len(item.num(c"thickness")),
                    names.len(item.num(c"height")),
                    if ty.is_null() {
                        String::new()
                    } else {
                        format!(", {}", clip(&text(ty.text(c"name")), 80))
                    }
                )
            }
            Kind::Opening => format!(
                ", {}, centered {} along its wall{}",
                names.style(item),
                names.len(item.num(c"offset")),
                if item.num(c"sill") > 0. {
                    format!(", sill {}", names.len(item.num(c"sill")))
                } else {
                    String::new()
                }
            ),
            Kind::Object => format!(
                ", {} wide, {} deep, {} high, at {}, {}",
                names.len(item.num(c"width")),
                names.len(item.num(c"depth")),
                names.len(item.num(c"height")),
                names.len(item.num(c"x")),
                names.len(item.num(c"y"))
            ),
            _ => String::new(),
        };
        if kind == Kind::Object {
            self.outside(plan.view(), row, &mut done);
        }
        Ok(done)
    }

    fn add_wall(&self, plan: &mut PlanEdit, change: &Change, floor: &CStr) -> Result<i32, String> {
        let a = v(change.number(c"x1", 0.), change.number(c"y1", 0.));
        let b = v(change.number(c"x2", 0.), change.number(c"y2", 0.));
        if dist(a, b) < 6. {
            return Err("a wall must be at least 6 in long".into());
        }
        let set = change.set.view();
        let default = plan.view().settings().text(c"interiorWallType").to_owned();
        let name = if set.has(c"type") {
            set.text(c"type").to_owned()
        } else {
            default
        };
        let ty = plan.view().field(c"wallTypes").find_id(&name);
        let width = wall_width(ty);
        let width = if width > 0. { width } else { 4.5 };
        let typed = !ty.is_null();
        let mut fields = json::Owned::empty_object();
        fields.edit().copy_field(set, c"height");
        if typed {
            fields.edit().set_text(c"typeId", &name);
        }
        let walls = plan.view().field(c"walls").count();
        let row = WallSpec::new(floor, c"wall", change.number(c"thickness", width))
            .with_fields(fields.view())
            .import(plan, a, b)
            .ok_or("a wall is already there")?;
        let wall = plan.view().field(c"walls").at(row);
        if (length(wall.direction()) - dist(a, b)).abs() > 0.01
            || plan.view().field(c"walls").count() != walls + 1
        {
            return Err("part of this wall overlaps another wall".into());
        }
        if set.has(c"type") || typed {
            self.wall_type(plan, change, row)?;
        }
        Ok(row)
    }

    fn add_opening(&self, plan: &mut PlanEdit, change: &Change, wall: &str) -> Result<i32, String> {
        let row = plan
            .view()
            .field(c"walls")
            .id_index(&key(wall))
            .ok_or("wall must be the id or ref of a wall")?;
        self.unlocked(wall)?;
        let host = plan.view().field(c"walls").at(row);
        let offset = change.number(c"offset", 0.);
        let faces = DetectedFaces::new(plan.view(), host.text(c"levelId"));
        let set = change.set.view();
        let door = change.kind == "door";
        if door && change.number(c"sill", 0.) != 0. {
            return Err("a door has no sill height".into());
        }
        let mut draft = opening_defaults(
            plan.view(),
            self.library,
            &faces,
            row,
            offset,
            change.kind == "window",
        )
        .ok_or("this opening is not available")?;
        if change.kind == "opening" {
            draft.edit().set_text(c"kind", c"opening");
            draft.edit().set_text(c"style", c"cased-opening");
            draft.edit().unset(c"location");
        }
        for name in [c"width", c"height", c"sill"] {
            draft.edit().copy_field(set, name);
        }
        if set.has(c"style") {
            self.style(&mut draft, set.text(c"style"))?;
        }
        Self::fit(plan.view(), &mut draft, host, offset)?;
        let index = plan.view().field(c"openings").count();
        plan.append_entity(c"openings", None).merge(draft);
        Ok(index)
    }

    fn add_object(&self, plan: &mut PlanEdit, change: &Change, level: i32) -> Result<i32, String> {
        let item = self.library.field(c"items").field(&key(&change.item));
        if change.item.is_empty() || item.is_null() {
            return Err("item must be a library id. Use search_library".into());
        }
        let at = v(change.number(c"x", 0.), change.number(c"y", 0.));
        let angle = change.number(c"rotation", 0.).to_radians();
        let drawing = plan.view();
        // Exact positions, except that a sink or tabletop item needs a host.
        let context = PlacementContext {
            lookup: self.names(drawing).lookup(),
            floor: drawing.field(c"levels").at(level),
            options: PlanRef::empty(),
            free: !item.has(c"special"),
            zoom: 1.,
            angle,
            three: false,
        };
        let draft = context
            .draft(item, at, |_| (at, angle))
            .filter(|d| d.fits)
            .ok_or("this item cannot be placed there")?;
        let row = commit_placement(plan.reborrow(), self.library, draft)
            .ok_or("this item cannot be placed there")?;
        let mut placed = plan.field(c"objects").into_at(row);
        for name in [c"width", c"depth", c"height", c"elevation"] {
            placed.copy_field(change.set.view(), name);
        }
        Ok(row)
    }

    fn paint(&self, plan: &mut PlanEdit, change: &Change, id: &str) -> Result<Done, String> {
        let name = match &*change.material {
            "" => return Err("material is required. Use \"default\" to remove a finish".into()),
            "default" => CString::default(),
            name => material_id(plan.view(), self.library, name)?,
        };
        let target = find(plan.view(), id).filter(|(kind, _)| *kind != Kind::Room);
        self.unlocked(id)?;
        let (kind, row, space) = if let Some((kind, row)) = target {
            (kind, row, None)
        } else {
            let space = Space::find(plan.view(), id)
                .ok_or("no item or closed room has that id. Use list_items to find it")?;
            let row = space.label(plan);
            (Kind::Room, row, Some(space))
        };
        let names = self.names(plan.view());
        let item = plan.view().field(kind.group()).at(row);
        let owner = item.id().to_owned();
        let all = names.surfaces(kind, item);
        let slots: Vec<CString> = match &*change.surface {
            "all" => all.clone(),
            one => all.iter().filter(|s| text(s) == one).cloned().collect(),
        };
        if slots.is_empty() {
            let list: Vec<_> = all.iter().map(|s| text(s)).collect();
            return Err(if list.is_empty() {
                "this item has no surfaces to finish".into()
            } else {
                format!("surface must be all or one of {}", list.join(", "))
            });
        }
        let title = names.title(kind, item);
        let was: Vec<_> = slots
            .iter()
            .map(|slot| names.material(names.finish(kind, item, slot)))
            .collect();
        let level = text(names.level(kind, item));
        let mut marks = vec![(text(&owner), Mark::Changed), (id.to_owned(), Mark::Changed)];
        let mut warnings = vec![];
        let install = |plan: &mut PlanEdit, owner: &CStr, slot: &CStr| {
            if apply_surface_choice(plan.reborrow(), self.library, self.catalog, owner, slot, &name) {
                Ok(())
            } else {
                Err("the material could not be assigned".to_string())
            }
        };
        for slot in &slots {
            if kind == Kind::Room && slot.as_c_str() == c"walls" {
                // Detect again so the label created above belongs to the room.
                let space = Space::find(plan.view(), &text(&owner)).ok_or("the room is not closed")?;
                let index = space.index as i32;
                let faces = FaceView::detected(&space.faces);
                let mut sides: Vec<(CString, CString)> = vec![];
                for edge in faces.boundary(index) {
                    let wall = plan.view().field(c"walls").resolve_child(edge.wall);
                    for left in [true, false] {
                        if (if left { edge.left } else { edge.right }) != index {
                            continue;
                        }
                        self.unlocked(&text(wall.id()))?;
                        let mut slot = [0i8; 128];
                        // SAFETY: the graph was made from this unchanged drawing.
                        if !unsafe { wall_finish_slot(faces, edge.wall, left, index, &mut slot) } {
                            return Err("a wall side could not be identified".into());
                        }
                        let side = (wall.id().to_owned(), fixed_cstr(&slot).to_owned());
                        if !sides.contains(&side) {
                            sides.push(side);
                        }
                    }
                }
                for (wall, slot) in sides {
                    install(plan, &wall, &slot)?;
                    marks.push((text(&wall), Mark::Changed));
                }
                continue;
            }
            if kind == Kind::Wall {
                // Finishes for single rooms would hide the new one.
                let part = [owner.to_bytes(), b":", slot.to_bytes(), b"@"].concat();
                let special: Vec<_> = plan
                    .view()
                    .field(c"materials")
                    .children()
                    .filter_map(|m| m.key())
                    .filter(|k| k.to_bytes().starts_with(&part))
                    .map(CStr::to_owned)
                    .collect();
                if !special.is_empty() {
                    warnings.push(format!(
                        "Replaces the finish of single rooms on the {} side.",
                        text(slot)
                    ));
                }
                for k in special {
                    plan.field(c"materials").unset(&k);
                }
            }
            install(plan, &owner, slot)?;
        }
        let names = self.names(plan.view());
        let from = if was.windows(2).all(|w| w[0] == w[1])
            && !(kind == Kind::Room && slots.iter().any(|s| s.as_c_str() == c"walls"))
        {
            format!("{} to ", was[0])
        } else {
            "to ".into()
        };
        let slots: Vec<_> = slots.iter().map(|s| text(s)).collect();
        Ok(Done {
            text: format!(
                "{title}: {} finish {from}{}",
                slots.join(", "),
                names.material(&name)
            ),
            level: space.map_or(level, |s| text(&s.level)),
            warnings,
            marks,
            ..Done::default()
        })
    }
}

/// The result of trying the accepted changes, in order, on a copy.
struct Trial {
    plan: json::Owned,
    rows: Vec<Result<Done, String>>,
    needs: Vec<Vec<usize>>,
    warnings: Vec<String>,
}
impl Trial {
    /// `needs` comes from a run with every change. A room drawn by new walls
    /// must not turn into the larger room around it when those are skipped.
    fn run(
        doc: &Doc,
        engine: &Engine,
        changes: &[Change],
        accepted: Option<&[bool]>,
        needs: Option<&[Vec<usize>]>,
    ) -> Result<Self, String> {
        let mut plan = doc.plan.view().duplicate().ok_or("Not enough memory.")?;
        let mut refs = Refs::new();
        let mut rows: Vec<Result<Done, String>> = vec![];
        let mut links = vec![];
        for (i, change) in changes.iter().enumerate() {
            let mut need = needs.map_or(vec![], |n| n[i].clone());
            if needs.is_none() {
                for name in [&change.id, &change.wall] {
                    let maker = changes[..i].iter().position(|c| {
                        !c.label.is_empty() && c.label == *name
                    });
                    need.extend(maker);
                }
                if matches!(change.action, Action::Update | Action::Paint)
                    && find(plan.view(), &change.id).is_none()
                    && !refs.contains_key(&change.id)
                {
                    let shape = |plan| Space::find(plan, &change.id).map(|s| s.stamp());
                    if shape(plan.view()) != shape(doc.plan.view()) {
                        need.extend(
                            (0..i).filter(|&j| rows[j].as_ref().is_ok_and(|d| d.geometry)),
                        );
                    }
                }
            }
            let result = if accepted.is_some_and(|a| !a[i]) {
                Err("Skipped".into())
            } else if let Some(j) = need.iter().find(|&&j| rows[j].is_err()) {
                Err(format!("Needs change {}, which is not included.", j + 1))
            } else if !change.label.is_empty()
                && (refs.contains_key(&change.label)
                    || find(doc.plan.view(), &change.label).is_some())
            {
                Err("ref is already used".into())
            } else {
                let mut copy = plan.view().duplicate().ok_or("Not enough memory.")?;
                let result = engine.apply(&mut copy.edit(), &refs, change);
                if result.is_ok() {
                    plan = copy;
                }
                result
            };
            if let Ok(done) = &result {
                if !change.label.is_empty() {
                    refs.insert(change.label.clone(), (i, done.created.clone()));
                }
            }
            rows.push(result);
            links.push(need);
        }
        let mut warnings = vec![];
        for level in doc.plan.view().field(c"levels").children() {
            let touched = rows.iter().flatten().any(|d| {
                d.geometry && d.level.as_bytes() == level.id().to_bytes()
            });
            if touched {
                let old = DetectedFaces::new(doc.plan.view(), level.id()).rooms().len();
                let new = DetectedFaces::new(plan.view(), level.id()).rooms().len();
                if old != new {
                    warnings.push(format!(
                        "Closed rooms on {} change from {old} to {new}.",
                        clip(&text(level.text(c"name")), 60)
                    ));
                }
            }
        }
        Ok(Self {
            plan,
            rows,
            needs: links,
            warnings,
        })
    }
    fn marks(&self) -> HashMap<String, Mark> {
        let mut out = HashMap::new();
        for (id, mark) in self.rows.iter().flatten().flat_map(|d| &d.marks) {
            let old = out.get(id).copied();
            if old != Some(Mark::Added) || *mark == Mark::Removed {
                out.insert(id.clone(), *mark);
            }
        }
        out
    }
}

const GREEN: u32 = 0x529702;
const ORANGE: u32 = 0x0079e3;
const RED: u32 = 0x2040ef;
const BLUE: u32 = 0xea5014;
fn wall_ring(w: PlanRef) -> [V; 4] {
    let (a, b) = (w.point(c"a"), w.point(c"b"));
    let n = mul(perp(unit(sub(b, a))), w.num(c"thickness").max(1.) / 2.);
    [add(a, n), add(b, n), sub(b, n), sub(a, n)]
}
fn object_ring(o: PlanRef) -> [V; 4] {
    footprint_points(o.xy(), o.num(c"rotation"), o.num(c"width"), o.num(c"depth"))
}
/// One floor, drawn from the shared data only.
pub(crate) struct Sheet<'a> {
    pub(crate) plan: PlanRef<'a>,
    pub(crate) level: &'a CStr,
    pub(crate) marks: &'a HashMap<String, Mark>,
    pub(crate) selected: &'a [String],
    pub(crate) tags: Option<&'a HashMap<String, String>>,
}
impl Sheet<'_> {
    fn bounds(&self, lo: &mut V, hi: &mut V) {
        let mut grow = |p: V| {
            if p.x.abs() <= 2. * EXTENT && p.y.abs() <= 2. * EXTENT {
                *lo = v(lo.x.min(p.x), lo.y.min(p.y));
                *hi = v(hi.x.max(p.x), hi.y.max(p.y));
            }
        };
        let here = |r: &PlanRef| r.is(c"levelId", self.level);
        for w in self.plan.field(c"walls").children().filter(here) {
            wall_ring(w).into_iter().for_each(&mut grow);
        }
        for o in self.plan.field(c"objects").children().filter(here) {
            object_ring(o).into_iter().for_each(&mut grow);
        }
        for t in self.plan.field(c"annotations").children().filter(here) {
            grow(t.point(c"at"));
        }
        for (_, line) in compare::floor_lines(self.plan, self.level) {
            line.points.into_iter().for_each(&mut grow);
        }
    }
    pub(crate) fn paint(&self, dc: &mut gdi::SavedDc, r: tagRECT, frame: (V, V)) {
        dc.fill(r, 0xffffff);
        let Some(font) = gdi::UiFont::new(-11, 0, 400, false, false, 5) else {
            return;
        };
        let (lo, hi) = frame;
        let here = |r: &PlanRef| r.is(c"levelId", self.level);
        let lines = compare::floor_lines(self.plan, self.level);
        let empty = lines.is_empty()
            && !KINDS
                .iter()
                .any(|k| self.plan.field(k.group()).children().any(|r| here(&r)));
        if empty || !(hi.x >= lo.x && hi.y >= lo.y) {
            dc.transparent();
            if let Some(mut run) = dc.font(&font) {
                run.style(0x707070, 6, None);
                run.draw(
                    tagPOINT {
                        x: (r.left + r.right) / 2,
                        y: (r.top + r.bottom) / 2 - 7,
                    },
                    &"Nothing on this floor".encode_utf16().collect::<Vec<_>>(),
                );
            }
            return;
        }
        let (w, h) = ((r.right - r.left) as f64, (r.bottom - r.top) as f64);
        let k = ((w - 24.) / (hi.x - lo.x).max(12.))
            .min((h - 24.) / (hi.y - lo.y).max(12.))
            .max(1e-5);
        let origin = sub(
            v(r.left as f64 + w / 2., r.top as f64 + h / 2.),
            mul(add(lo, hi), k / 2.),
        );
        let at = |p: V| tagPOINT {
            x: (origin.x + p.x * k).round().clamp(-30000., 30000.) as i32,
            y: (origin.y + p.y * k).round().clamp(-30000., 30000.) as i32,
        };
        let color = |id: &str, normal: u32| {
            if self.selected.iter().any(|s| s == id) {
                return BLUE;
            }
            match self.marks.get(id) {
                Some(Mark::Added) => GREEN,
                Some(Mark::Changed) => ORANGE,
                Some(Mark::Removed) => RED,
                None => normal,
            }
        };
        let mut labels: Vec<(V, String, u32)> = vec![];
        let faces = DetectedFaces::new(self.plan, self.level);
        for (i, room) in faces.rooms().iter().enumerate() {
            let id = space_id(self.plan, self.level, room);
            let ink = color(&id, 0x606060);
            let ring: Vec<_> = faces.corners(i).iter().map(|&p| at(p)).collect();
            let fill = if ink == 0x606060 { 0xf4f6f6 } else { 0xe2f0fa };
            dc.polygon(&ring, fill, fill);
            let name = self.plan.field(c"roomTags").resolve_child(room.tag);
            let tag = self.tags.and_then(|t| t.get(&id));
            let name = clip(&text(name.text(c"name")), 24);
            let label = tag.map_or(name.clone(), |t| format!("{t} {name}"));
            labels.push((room.label, label, ink));
        }
        for (id, line) in &lines {
            let ink = color(&text(id), 0xd0d0d0);
            let points: Vec<_> = line.points.iter().map(|&p| at(p)).collect();
            for pair in points.windows(2) {
                dc.line(pair[0], pair[1], ink);
            }
            if line.closed {
                dc.line(points[points.len() - 1], points[0], ink);
            }
        }
        for o in self.plan.field(c"objects").children().filter(here) {
            let id = text(o.id());
            let ink = color(&id, 0xa09080);
            let ring = object_ring(o);
            dc.polygon(&ring.map(at), ink, 0xffffff);
            if let Some(tag) = self.tags.and_then(|t| t.get(&id)) {
                labels.push((o.xy(), tag.clone(), ink));
            }
        }
        for wall in self.plan.field(c"walls").children().filter(here) {
            let id = text(wall.id());
            let ink = color(&id, 0x505050);
            dc.polygon(&wall_ring(wall).map(at), ink, ink);
            if let Some(tag) = self.tags.and_then(|t| t.get(&id)) {
                let side = mul(perp(unit(wall.direction())), 12. / k + wall.num(c"thickness") / 2.);
                let middle = mul(add(wall.point(c"a"), wall.point(c"b")), 0.5);
                labels.push((add(middle, side), tag.clone(), ink));
            }
        }
        for o in self.plan.field(c"openings").children() {
            let wall = self.plan.field(c"walls").find_id(o.text(c"wallId"));
            if !here(&wall) {
                continue;
            }
            let id = text(o.id());
            let ink = color(&id, 0x303030);
            let u = unit(wall.direction());
            let n = mul(perp(u), wall.num(c"thickness").max(1.) / 2.);
            let mid = wall.along(o.num(c"offset"));
            let half = mul(u, o.num(c"width") / 2.);
            let (a, b) = (sub(mid, half), add(mid, half));
            dc.polygon(
                &[add(a, n), add(b, n), sub(b, n), sub(a, n)].map(at),
                ink,
                if ink == 0x303030 { 0xffffff } else { ink },
            );
            if o.is(c"kind", c"window") {
                dc.line(at(a), at(b), ink);
            }
            if let Some(tag) = self.tags.and_then(|t| t.get(&id)) {
                let side = mul(perp(u), -12. / k - wall.num(c"thickness") / 2.);
                labels.push((add(mid, side), tag.clone(), ink));
            }
        }
        for t in self.plan.field(c"annotations").children().filter(here) {
            let id = text(t.id());
            let name = self
                .tags
                .and_then(|tags| tags.get(&id).cloned())
                .unwrap_or_else(|| clip(&text(t.text(c"text")), 20));
            labels.push((t.point(c"at"), name, color(&id, 0x707070)));
        }
        dc.transparent();
        if let Some(mut run) = dc.font(&font) {
            for (p, label, ink) in labels {
                let p = at(p);
                run.style(ink, 6, None);
                run.draw(
                    tagPOINT { x: p.x, y: p.y - 7 },
                    &label.encode_utf16().collect::<Vec<_>>(),
                );
            }
        }
    }
}
pub(crate) fn frame(sheets: &[&Sheet]) -> (V, V) {
    let mut lo = v(f64::INFINITY, f64::INFINITY);
    let mut hi = v(f64::NEG_INFINITY, f64::NEG_INFINITY);
    for sheet in sheets {
        sheet.bounds(&mut lo, &mut hi);
    }
    (lo, hi)
}

struct Review<'a> {
    library: PlanRef<'a>,
    catalog: PlanRef<'a>,
    doc: &'a Doc,
    set: &'a ChangeSet,
    conflicts: Vec<String>,
    /// Every change tried together, for the wording and the dependencies.
    full: Trial,
    trial: Trial,
    tick: Vec<bool>,
    selected: usize,
    notes: Vec<String>,
    declined: bool,
}
impl<'a> Review<'a> {
    fn new(
        library: PlanRef<'a>,
        catalog: PlanRef<'a>,
        doc: &'a Doc,
        set: &'a ChangeSet,
        source: &str,
    ) -> Result<Self, String> {
        let conflicts: Vec<_> = set
            .changes
            .iter()
            .map(|c| {
                c.base
                    .iter()
                    .find_map(|(id, stamp)| match doc.stamps.get(id) {
                        None => Some("This item is no longer in the drawing."),
                        Some(now) if now != stamp => {
                            Some("This item changed after the drawing was shared.")
                        }
                        _ => None,
                    })
                    .unwrap_or_default()
                    .to_owned()
            })
            .collect();
        let engine = Engine {
            library,
            catalog,
            locked: &doc.locked,
        };
        let full = Trial::run(doc, &engine, &set.changes, None, None)?;
        let tick: Vec<_> = conflicts.iter().map(String::is_empty).collect();
        let trial = Trial::run(doc, &engine, &set.changes, Some(&tick), Some(&full.needs))?;
        let mut notes = vec![];
        if !set.source.is_empty() && !source.is_empty() && set.source != source {
            notes.push("These changes were prepared for a different file. Check each one.".into());
        } else if set.fingerprint != doc.fingerprint {
            notes.push("The drawing changed after it was shared.".into());
        }
        Ok(Self {
            library,
            catalog,
            doc,
            set,
            conflicts,
            full,
            trial,
            tick,
            selected: 0,
            notes,
            declined: false,
        })
    }
    fn update(&mut self) {
        let engine = Engine {
            library: self.library,
            catalog: self.catalog,
            locked: &self.doc.locked,
        };
        let next = Trial::run(
            self.doc,
            &engine,
            &self.set.changes,
            Some(&self.tick),
            Some(&self.full.needs),
        );
        match next {
            Ok(trial) => self.trial = trial,
            Err(_) => self.tick.fill(false),
        }
    }
    fn words(&self, i: usize) -> String {
        match (&self.trial.rows[i], &self.full.rows[i]) {
            (Ok(done), _) | (_, Ok(done)) => done.text.clone(),
            (_, Err(_)) => {
                let c = &self.set.changes[i];
                let what = match c.action {
                    Action::Add => format!("Add {}", c.kind),
                    Action::Delete => format!("Delete {}", c.id),
                    Action::Paint => format!("{}: finish {}", c.id, c.material),
                    Action::Update => format!("Change {}", c.id),
                };
                clip(&what, 200)
            }
        }
    }
    /// Why an accepted change cannot be applied.
    fn problem(&self, i: usize) -> Option<&str> {
        let row = if self.tick[i] {
            &self.trial.rows[i]
        } else {
            &self.full.rows[i]
        };
        row.as_ref().err().map(String::as_str)
    }
    fn included(&self) -> usize {
        self.trial.rows.iter().filter(|r| r.is_ok()).count()
    }
    fn detail(&self, i: usize) -> String {
        let mut out = format!("{}. {}", i + 1, self.words(i));
        let mut say = |s: &str| {
            out.push_str("\n\n");
            out.push_str(s);
        };
        if !self.conflicts[i].is_empty() {
            say(&format!("Conflict: {}", self.conflicts[i]));
        }
        if let Some(problem) = self.problem(i) {
            say(&format!("Cannot be applied: {problem}"));
        }
        if let Ok(done) = &self.full.rows[i] {
            for w in &done.warnings {
                say(&format!("Note: {w}"));
            }
        }
        for j in &self.full.needs[i] {
            say(&format!("Depends on change {}.", j + 1));
        }
        for w in self.notes.iter().chain(&self.trial.warnings) {
            say(&format!("Warning: {w}"));
        }
        let reason = &self.set.changes[i].reason;
        if !reason.is_empty() {
            say(&format!("Assistant's reason: {reason}"));
        }
        if !self.set.summary.is_empty() {
            say(&format!("About these changes: {}", self.set.summary));
        }
        out.replace('\n', "\r\n")
    }
    fn sheet_level(&self) -> CString {
        let level = match (&self.trial.rows[self.selected], &self.full.rows[self.selected]) {
            (Ok(d), _) | (_, Ok(d)) => key(&d.level),
            _ => self
                .doc
                .plan
                .view()
                .field(c"levels")
                .at(app().level.get())
                .id()
                .to_owned(),
        };
        level
    }
    fn paint(&self, dc: &mut gdi::SavedDc, r: tagRECT, after: bool) {
        let level = self.sheet_level();
        let marks = self.trial.marks();
        let selected: Vec<_> = self.trial.rows[self.selected]
            .as_ref()
            .map_or(vec![], |d| d.marks.iter().map(|(id, _)| id.clone()).collect());
        let sheet = |plan| Sheet {
            plan,
            level: &level,
            marks: &marks,
            selected: &selected,
            tags: None,
        };
        let (a, b) = (sheet(self.doc.plan.view()), sheet(self.trial.plan.view()));
        let frame = frame(&[&a, &b]);
        if after { &b } else { &a }.paint(dc, r, frame);
    }
    unsafe fn dispatch(&mut self, w: DialogWindow, msg: u32, wp: u64, lp: i64) -> i64 {
        if !w.is_live() {
            return 0;
        }
        if msg == 43 && matches!(wp, 10 | 11) {
            // SAFETY: Windows lends the record of this owner-drawn picture.
            if let Some(item) = unsafe { w.draw_item(wp, lp) } {
                if let Some(mut dc) = unsafe { gdi::SavedDc::save(item.hDC) } {
                    self.paint(&mut dc, item.rcItem, wp == 11);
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
        if msg == 273 {
            match (wp & 65535, wp >> 16) {
                (1, _) if self.included() > 0 => {
                    w.end(true);
                    return 1;
                }
                (2, _) => {
                    w.end(false);
                    return 1;
                }
                (18, 0) => {
                    self.declined = true;
                    w.end(true);
                    return 1;
                }
                (12, 1) => {
                    if let Some(i) = list.selected(1, self.tick.len()) {
                        self.selected = i
                    }
                }
                (12, 2) | (13, 0) => {
                    self.tick[self.selected] = !self.tick[self.selected];
                    self.update();
                }
                (15, 0) => {
                    // A conflict needs its own tick.
                    for (tick, conflict) in self.tick.iter_mut().zip(&self.conflicts) {
                        *tick |= conflict.is_empty()
                    }
                    self.update();
                }
                (16, 0) => {
                    self.tick.fill(false);
                    self.update();
                }
                _ => return 0,
            }
        }
        if msg == 272 || wp & 65535 != 12 || wp >> 16 == 2 {
            let rows: Vec<_> = (0..self.tick.len())
                .map(|i| {
                    let state = if self.trial.rows[i].is_ok() {
                        "Apply"
                    } else if self.tick[i] {
                        "Cannot apply"
                    } else if self.conflicts[i].is_empty() {
                        "Skip"
                    } else {
                        "Conflict"
                    };
                    wide(&format!("{state}   {}. {}", i + 1, self.words(i)))
                })
                .collect();
            list.refill(rows.iter().map(Vec::as_slice), 1, Some(self.selected));
        }
        w.check(13, self.tick[self.selected]);
        w.child_text(14, &wide(&self.detail(self.selected)));
        let names = self.doc.plan.view().field(c"levels");
        let floor = clip(&text(names.find_id(&self.sheet_level()).text(c"name")), 40);
        w.child_text(20, &wide(&format!("Before: {floor}")));
        w.child_text(
            21,
            &wide(&format!(
                "After: {floor}   (green added, orange changed, red removed, blue selected)"
            )),
        );
        let n = self.included();
        let mut summary = format!("{n} of {} will be applied.", self.tick.len());
        if self.notes.len() + self.trial.warnings.len() > 0 {
            summary.push_str(" Read the warnings in the details.");
        }
        w.child_text(17, &wide(&summary));
        w.enable_child(1, n > 0);
        w.invalidate_child(10);
        w.invalidate_child(11);
        1
    }

    /// A short record that the assistant can read to revise its proposal.
    fn report(&self, applied: bool) -> json::Owned {
        let mut out = json::Owned::empty_object();
        let mut root = out.edit();
        root.set_text(c"id", &key(&self.set.id));
        root.set_text(c"title", &key(&clip(&self.set.title, 120)));
        root.set_number(c"time", now());
        root.set_text(c"fingerprint", &key(&self.set.fingerprint));
        root.set_text(
            c"outcome",
            if applied { c"applied" } else { c"declined" },
        );
        for (i, row) in self.trial.rows.iter().enumerate() {
            let state = if applied && row.is_ok() {
                "accepted"
            } else if self.tick[i] && applied {
                "failed"
            } else if !self.conflicts[i].is_empty() {
                "conflict"
            } else {
                "skipped"
            };
            let why = match state {
                "failed" => self.problem(i).unwrap_or_default(),
                "conflict" => &self.conflicts[i],
                _ => "",
            };
            let mut rows = root.ensure_array(c"changes");
            let mut line = rows.append_object();
            line.set_number(c"change", (i + 1) as f64);
            line.set_text(c"result", &key(state));
            line.set_text(c"text", &key(&clip(&self.words(i), 200)));
            if !why.is_empty() {
                line.set_text(c"reason", &key(&clip(why, 200)));
            }
        }
        out
    }
}

/// Repeat the reviewed changes on the live drawing as one undo step. A
/// failure restores the drawing, so every accepted change is made or none.
/// The answer is false when the editor turned the edit down and said why.
unsafe fn commit(review: &Review) -> Result<bool, String> {
    let engine = Engine {
        library: review.library,
        catalog: review.catalog,
        locked: &review.doc.locked,
    };
    // SAFETY: nothing else reads the drawing until this edit is published.
    unsafe { select_one(null_mut()) };
    let mut refs = Refs::new();
    let mut problem = None;
    {
        let mut plan = unsafe { PlanEdit::from_raw(plan()) };
        for (i, change) in review.set.changes.iter().enumerate() {
            if review.trial.rows[i].is_err() {
                continue;
            }
            match engine.apply(&mut plan, &refs, change) {
                Ok(done) => {
                    if !change.label.is_empty() {
                        refs.insert(change.label.clone(), (i, done.created));
                    }
                }
                Err(e) => {
                    problem = Some(format!(
                        "Change {} could not be applied: {e}. The drawing was left as it was.",
                        i + 1
                    ));
                    break;
                }
            }
        }
    }
    if let Some(problem) = problem {
        // SAFETY: the edit above ended. History restores the last step.
        unsafe {
            travel(app().doc.as_ptr(), 0);
            select_one(null_mut());
            refresh();
        }
        return Err(problem);
    }
    let before = app().doc.get();
    app().action.set(fixed_text(c"Apply Assistant Changes"));
    // SAFETY: no borrow of the drawing or selection is alive here.
    unsafe { changed(true) };
    let after = app().doc.get();
    Ok(after.instance == before.instance
        && after.revision != before.revision
        && after.edit_error.is_null())
}

unsafe fn say(message: &str) {
    unsafe { notice(wide(message).as_mut_ptr()) };
}
fn source_id() -> String {
    let path = DrawingPath::current(&app());
    if path.units().is_empty() {
        return String::new();
    }
    let name = String::from_utf16_lossy(path.units()).to_lowercase();
    hash(&[name.as_bytes()])
}

unsafe fn share(folder: &Folder, floor: Option<&CStr>) -> Result<(), String> {
    let doc = {
        // SAFETY: the drawing and library are only read, with no callbacks.
        let (drawing, library) = unsafe {
            (
                PlanRef::from_raw(plan()),
                PlanRef::from_raw(scene_library().data),
            )
        };
        Doc::capture(drawing, library, floor)?
    };
    if save_private(&folder.shared(), doc.write(&source_id()).view(), SHARE_LIMIT) {
        Ok(())
    } else {
        Err("The drawing could not be shared. Check that your local app data folder is writable.".into())
    }
}

unsafe fn review(folder: &Folder, set: &ChangeSet, mark: &PropertyMark) -> Result<(), String> {
    let doc = {
        // SAFETY: the drawing is only read. The copy outlives the dialog.
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        Doc::capture(
            drawing,
            unsafe { PlanRef::from_raw(scene_library().data) },
            None,
        )?
    };
    // The library is fixed for the session. The dialog uses its own copy of
    // the user's materials, since nested callbacks can replace the catalog.
    let library = unsafe { PlanRef::from_raw(scene_library().data) };
    let catalog = json::Owned::empty_object();
    // SAFETY: the form ends before the values it borrows are released.
    let (doc, set, catalog): (&'static Doc, &'static ChangeSet, &'static json::Owned) = unsafe {
        (
            &*std::ptr::from_ref(&doc),
            &*std::ptr::from_ref(set),
            &*std::ptr::from_ref(&catalog),
        )
    };
    let state = Review::new(library, catalog.view(), doc, set, &source_id())?;
    let (code, state) = unsafe { run_form(app().main.get(), 255, state, Review::dispatch) };
    if code != 1 {
        return Ok(());
    }
    let finish = |applied: bool| {
        folder.record(state.report(applied));
        // A newer proposal may have arrived while this one was open.
        let current = folder.dated(&folder.changes(), SET_LIMIT);
        if current.is_some_and(|c| c.view().text(c"id") == key(&set.id).as_c_str()) {
            remove(&folder.changes());
        }
    };
    if state.declined {
        finish(false);
        return Ok(());
    }
    if !unsafe { mark.current() } {
        return Err("The drawing changed while the review was open. Nothing was applied.".into());
    }
    if !unsafe { commit(&state) }? {
        return Ok(());
    }
    finish(true);
    if folder.dated(&folder.shared(), SHARE_LIMIT).is_some() {
        let answer = unsafe {
            native_prompt(
                app().main.get(),
                wide_ptr!("The changes were applied. Undo reverses all of them.\n\nShare the updated drawing with the assistant?"),
                wide_ptr!("Design Assistant"),
                36,
            )
        };
        if answer == 6 {
            unsafe { share(folder, None) }?;
        }
    }
    Ok(())
}

unsafe fn run() -> Result<(), String> {
    let Some(mark) = (unsafe { PropertyMark::capture() }) else {
        return Ok(());
    };
    let folder = Folder::user().ok_or("Your local app data folder is not available.")?;
    folder.clean();
    let staged = folder.dated(&folder.changes(), SET_LIMIT);
    let set = staged
        .as_ref()
        .and_then(|j| ChangeSet::parse(j.view(), true).ok());
    let shared = folder.dated(&folder.shared(), SHARE_LIMIT);
    let left = shared.as_ref().map_or(0., |j| {
        ((j.view().num(c"expires") - now()) / HOUR).ceil().max(1.)
    });
    let waiting = set.as_ref().map_or_else(
        || "No changes are waiting.".to_string(),
        |s| {
            let n = s.changes.len();
            let title = if s.title.is_empty() {
                String::new()
            } else {
                format!(": {}", clip(&s.title, 100))
            };
            format!("{n} change{} waiting{title}", if n == 1 { "" } else { "s" })
        },
    );
    let rows = vec![
        ListChoice::new(c"Review proposed changes", &key(&waiting), 0, set.is_some()),
        ListChoice::new(
            c"Share this drawing with the assistant",
            c"All floors. Replaces any drawing shared before.",
            1,
            true,
        ),
        ListChoice::new(
            c"Share only the current floor",
            c"Leaves out the other floors.",
            2,
            true,
        ),
        ListChoice::new(
            c"Stop sharing",
            &key(&if left > 0. {
                format!("A drawing is shared for up to {left} more hours.")
            } else {
                "No drawing is shared.".into()
            }),
            3,
            left > 0.,
        ),
    ];
    let first = if set.is_some() { 0 } else { 1 };
    let choice = unsafe {
        ChoicePrompt::new(
            wide_str!("Design Assistant"),
            rows,
            first,
            wide_str!("Continue"),
        )
        .show(null_mut())
    };
    if choice < 0 || !unsafe { mark.current() } {
        return Ok(());
    }
    match (choice, set) {
        (0, Some(set)) => unsafe { review(&folder, &set, &mark) },
        (1 | 2, _) => {
            let answer = unsafe {
                native_prompt(
                    app().main.get(),
                    wide_ptr!("Let your connected design assistant read this drawing?\n\nIt can see floors, walls, rooms, doors, windows, objects, materials and text notes. It cannot see file names, project information, pictures, prices or layouts.\n\nThe copy stays in your private app data folder and expires after 24 hours. The assistant may send what it reads to its own service."),
                    wide_ptr!("Share Drawing"),
                    36,
                )
            };
            if answer != 6 || !unsafe { mark.current() } {
                return Ok(());
            }
            let floor = unsafe { PlanRef::from_raw(plan()) }
                .field(c"levels")
                .at(app().level.get())
                .id()
                .to_owned();
            unsafe { share(&folder, (choice == 2).then_some(&*floor)) }?;
            unsafe { say("The drawing is shared. Ask your assistant to look at it, then return here to review its changes. Choose Stop Sharing at any time.") };
            Ok(())
        }
        (3, _) => {
            if !remove(&folder.shared()) {
                return Err("The shared copy could not be removed. Try again.".into());
            }
            unsafe { say("Sharing has stopped and the shared copy was removed.") };
            Ok(())
        }
        _ => Ok(()),
    }
}

/// # Safety
/// Run on the editor thread with no borrow of the drawing.
pub(crate) unsafe fn show() {
    if let Err(message) = unsafe { run() } {
        unsafe { say(&message) }
    }
}
