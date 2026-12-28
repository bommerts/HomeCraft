//! Imports a whole project archive: a HomeCraft plan for each plan in it,
//! with its CAD details, sheets, drawings and pictures, and a summary of
//! what could not be converted. The archive itself is only ever read.
use crate::binary_plan::layout_pages::{
    read_layout, read_layout_details, read_project_plan, ProjectPlan,
};
use crate::cameras::set_camera_point;
use crate::*;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::ffi::{CStr, CString, OsStr, OsString};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

pub(crate) mod archive;
mod sheets;
use archive::{crc32, Archive};
use sheets::{add_sheets, PlanDoc};

const MAX_MANIFEST: u64 = 16 * 1024 * 1024;
const MAX_LINKS: usize = 20_000;
/// Each plan is held in memory until its sheets are done.
const MAX_PLANS: usize = 32;
/// Converted pictures are kept until every plan has its copy.
const MAX_PICTURES: usize = 1024;
const PLAN_BYTES: usize = 32 * 1024 * 1024;
/// Pictures may take this much of a plan, and leave room for its own data.
const PICTURE_BYTES: usize = 12 * 1024 * 1024;
const RESERVED_BYTES: usize = 4 * 1024 * 1024;
const EXTRA_FOLDER: &str = "Project Files";

fn c_text(text: &str) -> CString {
    CString::new(text.replace('\0', "")).unwrap_or_default()
}

fn wide_z(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn leaf(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or("")
}

fn drawing_path(path: &Path) -> Option<DrawingPath> {
    DrawingPath::new(&path.as_os_str().encode_wide().collect::<Vec<_>>())
}

fn system_path(path: &DrawingPath) -> PathBuf {
    PathBuf::from(OsString::from_wide(path.units()))
}

unsafe fn tell(text: &str) {
    let mut text = wide_z(text);
    // SAFETY: the text is terminated and lives until the message closes.
    unsafe { notice(text.as_mut_ptr()) };
}

unsafe fn ask(text: &str, flags: u32) -> i32 {
    let mut text = wide_z(text);
    // SAFETY: both strings are terminated and outlive the prompt.
    unsafe {
        native_prompt(
            app().main.get(),
            text.as_mut_ptr(),
            wide_ptr!("Import Project"),
            flags,
        )
    }
}

/* The contents of a project */

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
enum Kind {
    Plan,
    Layout,
    Drawing,
    Picture,
    Backdrop,
    SurfaceMap,
    Document,
    Other,
}

impl Kind {
    fn title(self) -> &'static str {
        match self {
            Self::Plan => "Plan",
            Self::Layout => "Layout",
            Self::Drawing => "Drawing",
            Self::Picture => "Picture",
            Self::Backdrop => "Backdrop",
            Self::SurfaceMap => "Surface map",
            Self::Document => "Document",
            Self::Other => "Other file",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Outcome {
    Imported,
    Partly,
    Missing,
    Unsupported,
    Skipped,
}

impl Outcome {
    fn title(self) -> &'static str {
        match self {
            Self::Imported => "Imported",
            Self::Partly => "Partly imported",
            Self::Missing => "Missing",
            Self::Unsupported => "Not supported",
            Self::Skipped => "Skipped",
        }
    }
}

struct Asset {
    /// The position in the archive, unless the file is missing.
    entry: Option<usize>,
    kind: Kind,
    name: String,
    /// What to expect. Only the first two can be imported.
    expect: Outcome,
    why: String,
    include: bool,
    /// Plans in this list that use the file.
    used_by: BTreeSet<usize>,
}

struct Project {
    archive: Archive,
    name: String,
    assets: Vec<Asset>,
}

fn classify(extension: &str, markers: &[String], size: u64) -> (Kind, Outcome, &'static str) {
    use Outcome::{Imported, Partly, Unsupported};
    let marked = |name: &str| markers.iter().any(|m| m == name);
    match extension {
        "plan" => (
            Kind::Plan,
            Partly,
            "Creates a HomeCraft plan with the building, CAD details and notes that can be read.",
        ),
        "layout" => (
            Kind::Layout,
            Partly,
            "Adds sheets with their paper, names, CAD, text and views. Placed pictures and PDFs are left out.",
        ),
        "dxf" => (
            Kind::Drawing,
            Partly,
            "Added to the Detail Browser. The size is taken from the units in the drawing.",
        ),
        "dwg" => (
            Kind::Drawing,
            Partly,
            "Added to the Detail Browser if ODA File Converter is installed. A copy is saved too.",
        ),
        "png" | "jpg" | "jpeg" | "bmp" | "gif" | "tif" | "tiff" | "webp" | "svg" => {
            if marked("backdrop") {
                (Kind::Backdrop, Imported, "Added to the backdrops of its plans.")
            } else if !marked("texture") && markers.iter().any(|m| m.ends_with("_map")) {
                (
                    Kind::SurfaceMap,
                    Unsupported,
                    "HomeCraft materials use one picture. This extra surface map has no use in them.",
                )
            } else {
                (
                    Kind::Picture,
                    Imported,
                    "Added as a project material. It is not applied to surfaces, and its pattern size is set to 48 inches.",
                )
            }
        }
        "hdr" if size > 9 * 1024 * 1024 => (
            Kind::Backdrop,
            Unsupported,
            "This backdrop is over the 9 MB limit for one saved in a plan.",
        ),
        "hdr" => (Kind::Backdrop, Imported, "Added to the backdrops of its plans."),
        "pdf" => (
            Kind::Document,
            Partly,
            "A copy is saved with the project. It is not converted.",
        ),
        "csv" | "txt" => (
            Kind::Document,
            Partly,
            "A copy is saved with the project. Its data is not read.",
        ),
        _ => (
            Kind::Other,
            Unsupported,
            "HomeCraft has no use for this type of file.",
        ),
    }
}

/// The resource list that the project was exported with.
#[derive(Default)]
struct Manifest {
    /// Resource ids by archive position.
    ids: HashMap<usize, String>,
    names: HashMap<String, String>,
    markers: HashMap<String, Vec<String>>,
    children: HashMap<String, Vec<String>>,
    missing: Vec<(String, String)>,
}

impl Manifest {
    fn read(tree: PlanRef<'_>, archive: &Archive) -> Self {
        let text = |s: &CStr| s.to_string_lossy().into_owned();
        let by_path: HashMap<String, usize> = archive
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| {
                !e.problem.is_some_and(|p| p.contains("same name"))
            })
            .map(|(i, e)| (e.path.to_lowercase(), i))
            .collect();
        // Paths are from the computer that made the project. Only their end
        // is the same in the archive. Nothing is opened from them.
        let locate = |path: &str| {
            let path = path.replace('\\', "/").to_lowercase();
            let starts = std::iter::once(0).chain(path.match_indices('/').map(|(i, _)| i + 1));
            starts.take(256).find_map(|at| by_path.get(&path[at..]).copied())
        };
        let mut out = Self::default();
        let mut unseen = HashMap::new();
        for row in tree.field(c"exported_files").children().take(MAX_LINKS) {
            let id = text(row.text(c"resource_id"));
            let path = text(row.text(c"file"));
            match locate(&path) {
                Some(entry) => {
                    out.ids.insert(entry, id);
                }
                None => {
                    unseen.insert(id, path);
                }
            }
        }
        for row in tree.field(c"resources").children().take(MAX_LINKS) {
            let resource = row.field(c"resource");
            let id = text(resource.id());
            let mut name = text(resource.text(c"name"));
            let extension = text(resource.text(c"extension"));
            if !extension.is_empty() && !name.to_lowercase().ends_with(&extension.to_lowercase()) {
                name += &extension;
            }
            let markers = row.field(c"markers").children().take(64);
            out.markers.insert(
                id.clone(),
                markers.map(|m| text(m.text(c"key"))).collect(),
            );
            // The project itself and its folders have no files of their own.
            let folder = [".caproject", ".cavirtualfolder"]
                .iter()
                .any(|e| extension.eq_ignore_ascii_case(e));
            if !folder && (row.flag(c"missing") || unseen.contains_key(&id)) {
                out.missing.push((id.clone(), name.clone()));
            }
            out.names.insert(id, name);
        }
        let known: HashSet<String> = out.names.keys().cloned().collect();
        for (id, path) in unseen {
            if !known.contains(&id) {
                out.missing.push((id, leaf(&path).to_owned()));
            }
        }
        for row in tree.field(c"missing_resource_parents").children().take(MAX_LINKS) {
            let id = text(row.id());
            let name = text(row.text(c"name"));
            if !name.is_empty() && !out.missing.iter().any(|(old, _)| *old == id) {
                out.missing.push((id, name));
            }
        }
        let mut links = 0;
        for row in tree
            .field(c"parent_child_metadata_connections")
            .children()
            .take(MAX_LINKS)
        {
            let list = out.children.entry(text(row.id())).or_default();
            for child in row.field(c"children").children() {
                links += 1;
                if links > MAX_LINKS {
                    break;
                }
                let id = text(child.id());
                // A child file without an entry is a broken link. Materials
                // and other parts of a plan have names without an extension.
                if !out.names.contains_key(&id) && !out.missing.iter().any(|(old, _)| *old == id) {
                    let name = text(child.text(c"name"));
                    let extension = name.rsplit_once('.').map_or("", |(_, e)| e);
                    if (2..=6).contains(&extension.len()) {
                        out.missing.push((id.clone(), name));
                    }
                }
                list.push(id);
            }
        }
        out.missing.sort();
        out.missing.dedup();
        out
    }

    /// Everything that a resource uses, without going through `stop`.
    fn below(&self, id: &str, stop: &HashSet<&str>) -> HashSet<String> {
        let mut seen = HashSet::new();
        let mut queue = VecDeque::from([id.to_owned()]);
        while let Some(id) = queue.pop_front() {
            for child in self.children.get(&id).into_iter().flatten() {
                if !stop.contains(child.as_str()) && seen.insert(child.clone()) {
                    queue.push_back(child.clone());
                }
            }
        }
        seen
    }
}

impl Project {
    fn open(path: &Path) -> Result<Self, &'static str> {
        let mut archive = Archive::open(path)?;
        let index = archive
            .entries
            .iter()
            .position(|e| e.path.eq_ignore_ascii_case("manifest.json") && e.size <= MAX_MANIFEST);
        let tree = index
            .and_then(|i| archive.read(i).ok())
            .and_then(|bytes| json::Owned::from_bytes(&bytes));
        let manifest = tree
            .as_ref()
            .map(|tree| Manifest::read(tree.view(), &archive))
            .unwrap_or_default();
        let mut assets = Vec::new();
        for (i, entry) in archive.entries.iter().enumerate() {
            if Some(i) == index {
                if tree.is_none() {
                    assets.push(Asset {
                        entry: Some(i),
                        kind: Kind::Other,
                        name: entry.leaf().to_owned(),
                        expect: Outcome::Unsupported,
                        why: "The project's resource list is damaged. Pictures are added to the main plan.".into(),
                        include: false,
                        used_by: BTreeSet::new(),
                    });
                }
                continue;
            }
            let id = manifest.ids.get(&i);
            let markers = id.and_then(|id| manifest.markers.get(id));
            let (kind, mut expect, why) = classify(
                &entry.extension(),
                markers.map_or(&[][..], |m| m),
                entry.size,
            );
            let mut why = why.to_owned();
            if let Some(problem) = entry.problem {
                expect = Outcome::Unsupported;
                why = problem.to_owned();
            }
            let name = id
                .and_then(|id| manifest.names.get(id))
                .filter(|name| !name.is_empty())
                .map_or_else(|| entry.leaf().to_owned(), |name| leaf(name).to_owned());
            assets.push(Asset {
                entry: Some(i),
                kind,
                name,
                include: expect <= Outcome::Partly,
                expect,
                why,
                used_by: BTreeSet::new(),
            });
        }
        assets.sort_by_key(|a| (a.kind, a.entry));
        if !assets.iter().any(|a| a.kind == Kind::Plan) {
            return Err("This archive has no plans. Choose a project with at least one .plan file.");
        }
        // Too many plans at once would need too much memory.
        let plans = assets
            .iter_mut()
            .filter(|a| a.kind == Kind::Plan && a.include);
        for extra in plans.skip(MAX_PLANS) {
            extra.include = false;
        }
        let place: HashMap<&str, usize> = assets
            .iter()
            .enumerate()
            .filter_map(|(i, a)| Some((manifest.ids.get(&a.entry?)?.as_str(), i)))
            .collect();
        let stop: HashSet<&str> = place
            .iter()
            .filter(|(_, &i)| matches!(assets[i].kind, Kind::Plan | Kind::Layout))
            .map(|(id, _)| *id)
            .collect();
        let mut uses = Vec::new();
        let mut lost: BTreeMap<&str, BTreeSet<usize>> = BTreeMap::new();
        for (id, &plan) in place.iter().filter(|(_, &i)| assets[i].kind == Kind::Plan) {
            for child in manifest.below(id, &stop) {
                if let Some(&file) = place.get(child.as_str()) {
                    uses.push((file, plan));
                } else if let Some((id, _)) = manifest.missing.iter().find(|(id, _)| *id == child) {
                    lost.entry(id).or_default().insert(plan);
                }
            }
        }
        let missing: Vec<_> = manifest
            .missing
            .iter()
            .take(4096)
            .map(|(id, name)| Asset {
                entry: None,
                kind: {
                    let extension = name.rsplit_once('.').map_or("", |(_, e)| e);
                    classify(&extension.to_lowercase(), &[], 0).0
                },
                name: leaf(name).to_owned(),
                expect: Outcome::Missing,
                why: "The project refers to this file, but it is not in the archive.".into(),
                include: false,
                used_by: lost.get(id.as_str()).cloned().unwrap_or_default(),
            })
            .collect();
        for (file, plan) in uses {
            assets[file].used_by.insert(plan);
        }
        assets.extend(missing);
        let name = path
            .file_stem()
            .map_or(String::new(), |s| s.to_string_lossy().into_owned());
        Ok(Self {
            archive,
            name: file_title(&name, "Project"),
            assets,
        })
    }

    /// The names of the plans that use a file.
    fn users(&self, asset: &Asset) -> String {
        let names: Vec<_> = asset
            .used_by
            .iter()
            .map(|&i| self.assets[i].name.as_str())
            .collect();
        names.join(", ")
    }
}

/// A name that Windows accepts, without an extension.
fn file_title(name: &str, fallback: &str) -> String {
    let named = |text: &str| {
        media_name(&c_text(text), &[]).map(|p| String::from_utf16_lossy(p.units()))
    };
    if name.trim().trim_matches('.').is_empty() {
        return fallback.to_owned();
    }
    named(name.trim()).unwrap_or_else(|| fallback.to_owned())
}

/* Output files */

/// New files wait in a private folder inside the destination. They move into
/// place together at the end, or none of them stays.
struct Stage {
    dest: PathBuf,
    folder: PathBuf,
    /// Folders that did not exist before, outermost first.
    created: Vec<PathBuf>,
    files: Vec<(PathBuf, PathBuf)>,
    done: bool,
}

impl Stage {
    fn create(dest: &Path) -> Option<Self> {
        let mut stage = Self {
            folder: dest.join(format!(".homecraft-import-{}", std::process::id())),
            dest: dest.to_owned(),
            created: Vec::new(),
            files: Vec::new(),
            done: false,
        };
        if !dest.is_dir() {
            std::fs::create_dir(dest).ok()?;
            stage.created.push(dest.to_owned());
        }
        // An older folder of this name is never reused or removed.
        if std::fs::create_dir(&stage.folder).is_err() {
            stage.folder = PathBuf::new();
            return None;
        }
        Some(stage)
    }

    fn write(&self, name: &str, bytes: &[u8]) -> Option<PathBuf> {
        use std::io::Write;
        let path = self.folder.join(name);
        let mut file = std::fs::File::create_new(&path).ok()?;
        let written = file.write_all(bytes).and_then(|()| file.sync_all());
        if written.is_err() {
            std::mem::drop(file);
            let _ = std::fs::remove_file(&path);
            return None;
        }
        Some(path)
    }

    /// Write a file that will be at `target` when the import is complete.
    fn add(&mut self, target: PathBuf, bytes: &[u8]) -> Option<PathBuf> {
        let path = self.write(&format!("out-{}", self.files.len()), bytes)?;
        self.files.push((path.clone(), target));
        Some(path)
    }

    /// Move every file into place. `replace` lists the only files that may
    /// be overwritten. They come back if any later step fails.
    fn commit(&mut self, replace: &HashSet<PathBuf>) -> bool {
        let mut moved: Vec<(PathBuf, Option<PathBuf>)> = Vec::new();
        let shift = |from: &Path, to: &Path| {
            let (Some(from), Some(to)) = (drawing_path(from), drawing_path(to)) else {
                return false;
            };
            crate::files::install_file(&from, &to, false)
        };
        let ok = self.files.iter().enumerate().all(|(i, (from, target))| {
            if let Some(parent) = target.parent().filter(|p| !p.is_dir()) {
                if std::fs::create_dir(parent).is_err() {
                    return false;
                }
                self.created.push(parent.to_owned());
            }
            let mut backup = None;
            if replace.contains(target) && target.is_file() {
                let old = self.folder.join(format!("old-{i}"));
                if !shift(target, &old) {
                    return false;
                }
                backup = Some(old);
            }
            let placed = shift(from, target);
            if placed || backup.is_some() {
                moved.push((target.clone(), backup));
            }
            placed
        });
        if ok {
            self.done = true;
            return true;
        }
        for (target, backup) in moved.into_iter().rev() {
            // Only files that this import placed are removed. The last one
            // may not have been placed at all.
            let ours = self.files.iter().any(|(from, to)| *to == target && !from.exists());
            if ours {
                let _ = std::fs::remove_file(&target);
            }
            if let Some(old) = backup {
                shift(&old, &target);
            }
        }
        false
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        if !self.folder.as_os_str().is_empty() {
            // Only this process made files here. A backup that could not be
            // restored has to stay, so the folder is then kept with it.
            let kept = !self.done
                && std::fs::read_dir(&self.folder).is_ok_and(|rows| {
                    rows.flatten()
                        .any(|row| row.file_name().to_string_lossy().starts_with("old-"))
                });
            if !kept {
                let _ = std::fs::remove_dir_all(&self.folder);
            }
        }
        if !self.done {
            for folder in self.created.iter().rev() {
                // This fails for a folder with anything else in it.
                let _ = std::fs::remove_dir(folder);
            }
        }
    }
}

/// Escape stops a long import. Other input waits.
fn canceled() -> bool {
    const KEY_DOWN: u32 = 256;
    const KEY_LAST: u32 = 265;
    let mut msg = tagMSG::default();
    // SAFETY: local storage for messages of the calling thread only.
    while unsafe { PeekMessageW(&mut msg, null_mut(), KEY_DOWN, KEY_LAST, 1) } != 0 {
        if msg.message == KEY_DOWN && msg.wParam == 27 {
            return true;
        }
    }
    false
}

/// A name in the destination that is neither taken nor used twice.
struct Names {
    dest: PathBuf,
    used: HashSet<String>,
    /// Existing files that may be replaced. `None` allows any of them.
    replace: Option<HashSet<PathBuf>>,
    /// The open plan. It is never replaced by an import.
    open: Option<PathBuf>,
}

impl Names {
    fn pick(&mut self, folder: &str, title: &str, extension: &str) -> PathBuf {
        let mut n = 1;
        loop {
            let name = if n == 1 {
                format!("{title}{extension}")
            } else {
                format!("{title} ({n}){extension}")
            };
            let path = if folder.is_empty() {
                self.dest.join(&name)
            } else {
                self.dest.join(folder).join(&name)
            };
            let is_open = self.open.as_ref().is_some_and(|open| {
                open.as_os_str().eq_ignore_ascii_case(path.as_os_str())
            });
            let kept = self.replace.as_ref().is_some_and(|list| !list.contains(&path));
            let taken = is_open || path.exists() && (kept || !path.is_file());
            if !taken && self.used.insert(format!("{folder}/{name}").to_lowercase()) {
                return path;
            }
            n += 1;
        }
    }
}

/* The import */

struct Line {
    outcome: Outcome,
    kind: Kind,
    name: String,
    note: String,
    /// The new plan, for the list at the end.
    file: Option<PathBuf>,
}

struct Finished {
    lines: Vec<Line>,
    summary: PathBuf,
}

enum Stop {
    Canceled,
    Failed(String),
}

struct Import<'a> {
    project: &'a mut Project,
    library: PlanRef<'a>,
    stage: Stage,
    names: Names,
    docs: Vec<PlanDoc>,
    lines: Vec<Line>,
    scratch: usize,
}

impl Import<'_> {
    fn check(&self) -> Result<(), Stop> {
        if canceled() {
            Err(Stop::Canceled)
        } else {
            Ok(())
        }
    }

    fn line(&mut self, asset: usize, outcome: Outcome, note: impl Into<String>) {
        let asset = &self.project.assets[asset];
        self.lines.push(Line {
            outcome,
            kind: asset.kind,
            name: asset.name.clone(),
            note: note.into(),
            file: None,
        });
    }

    fn chosen(&self, kind: Kind) -> Vec<usize> {
        let assets = &self.project.assets;
        (0..assets.len())
            .filter(|&i| assets[i].kind == kind && assets[i].include)
            .collect()
    }

    fn read(&mut self, asset: usize) -> Result<Vec<u8>, &'static str> {
        let entry = self.project.assets[asset]
            .entry
            .ok_or("This file is not in the archive.")?;
        self.project.archive.read(entry)
    }

    /// Use a temporary file for a reader that needs one.
    fn with_file<T>(
        &mut self,
        bytes: &[u8],
        extension: &str,
        read: impl FnOnce(&DrawingPath) -> Option<T>,
    ) -> Option<T> {
        self.scratch += 1;
        let path = self
            .stage
            .write(&format!("in-{}.{extension}", self.scratch), bytes)?;
        let result = drawing_path(&path).and_then(|path| read(&path));
        let _ = std::fs::remove_file(path);
        result
    }

    /// # Safety
    /// The editor thread must own the active catalog and roof services.
    unsafe fn plans(&mut self) -> Result<(), Stop> {
        for asset in self.chosen(Kind::Plan) {
            self.check()?;
            let read = self.read(asset).map_err(str::to_owned).and_then(|bytes| {
                // SAFETY: the caller owns the services for this conversion.
                unsafe { read_project_plan(&bytes) }
                    .map_err(|e| String::from_utf16_lossy(wide_content(e)))
            });
            match read {
                Ok(plan) => {
                    let entry = self.project.assets[asset].entry.unwrap_or(0);
                    let path = self.project.archive.entries[entry].path.clone();
                    self.docs.push(PlanDoc::new(asset, path, plan));
                }
                Err(reason) => self.line(asset, Outcome::Unsupported, reason),
            }
        }
        if self.docs.is_empty() {
            return Err(Stop::Failed(
                "None of the chosen plans could be converted. No files were created.".into(),
            ));
        }
        Ok(())
    }

    /// The plan for sheets and files that are not linked to one.
    fn main_doc(&self) -> usize {
        self.docs
            .iter()
            .enumerate()
            .filter(|(_, doc)| doc.plan.building)
            .max_by_key(|(i, doc)| {
                (
                    doc.plan.drawing.view().field(c"walls").count(),
                    std::cmp::Reverse(*i),
                )
            })
            .map_or(0, |(i, _)| i)
    }

    fn targets(&self, asset: usize, main: usize) -> Vec<usize> {
        let used_by = &self.project.assets[asset].used_by;
        let list: Vec<_> = (0..self.docs.len())
            .filter(|&i| used_by.contains(&self.docs[i].asset))
            .collect();
        if list.is_empty() {
            vec![main]
        } else {
            list
        }
    }

    /// # Safety
    /// The editor thread must own the active catalog.
    unsafe fn layouts(&mut self) -> Result<(), Stop> {
        let project = self.project.name.clone();
        for asset in self.chosen(Kind::Layout) {
            self.check()?;
            let layout = self.read(asset).map_err(str::to_owned).and_then(|bytes| {
                let layout =
                    read_layout(&bytes).map_err(|e| String::from_utf16_lossy(wide_content(e)))?;
                // SAFETY: the caller owns the catalog for this conversion.
                Ok((layout, unsafe { read_layout_details(&bytes) }))
            });
            let (layout, (details, lost)) = match layout {
                Ok(layout) => layout,
                Err(reason) => {
                    self.line(asset, Outcome::Unsupported, reason);
                    continue;
                }
            };
            let main = self.main_doc();
            let assets = &self.project.assets;
            let report = add_sheets(&layout, &mut self.docs, main, &project, |path| {
                let name = leaf(path);
                let known = assets
                    .iter()
                    .find(|a| a.kind == Kind::Plan && a.name.eq_ignore_ascii_case(name));
                match known {
                    Some(plan) if plan.include => {
                        format!("The linked plan has nothing that could be converted: {name}")
                    }
                    Some(plan) if plan.entry.is_some() => {
                        format!("The linked plan was not imported: {name}")
                    }
                    _ => format!("The linked plan is not in the project: {name}"),
                }
            });
            if report.sheets == 0 {
                self.line(asset, Outcome::Unsupported, "No sheets were found in this layout.");
                continue;
            }
            // Every plan starts with the same standard details, so skip the
            // ones that the main plan has already.
            let mut added = 0;
            for detail in details {
                let mut drawing = self.docs[main].plan.drawing.edit();
                let defs = drawing.view().field(c"cadBlockDefs");
                if defs.count() < 4096 && !defs.children().any(|d| same_detail(d, detail.view())) {
                    let mut detail = detail;
                    detail.edit().unset(c"id");
                    drawing.append_entity(c"cadBlockDefs", None).merge(detail);
                    added += 1;
                }
            }
            let files: Vec<_> = report
                .plans
                .iter()
                .map(|&i| self.project.assets[self.docs[i].asset].name.clone())
                .collect();
            let mut note = format!(
                "{} sheets in {}. {} of {} views are live. {} CAD outlines and {} text blocks. \
                 Check the position of each view against the original.",
                report.sheets,
                files.join(", "),
                report.linked,
                report.boxes,
                report.lines,
                report.texts
            );
            for (reason, n) in &report.notes {
                note += &format!("\n{n} x {reason}");
            }
            if added > 0 {
                note += &format!("\n{added} CAD details from the layout itself were added.");
            }
            if lost > 0 {
                note += &format!("\n{lost} CAD details in the layout could not be converted.");
            }
            // Styles, layers and line weights of the layout are not read.
            self.line(asset, Outcome::Partly, note);
        }
        Ok(())
    }

    /// # Safety
    /// A DWG file can start the installed converter on the editor thread.
    unsafe fn drawings(&mut self) -> Result<(), Stop> {
        for asset in self.chosen(Kind::Drawing) {
            self.check()?;
            let bytes = match self.read(asset) {
                Ok(bytes) => bytes,
                Err(reason) => {
                    self.line(asset, Outcome::Unsupported, reason);
                    continue;
                }
            };
            let entry = self.project.assets[asset].entry.unwrap_or(0);
            let dwg = self.project.archive.entries[entry].extension() == "dwg";
            let file = if dwg {
                installed_converter().and_then(|exe| {
                    self.with_file(&bytes, "dwg", |path| {
                        // SAFETY: no editor borrow is held over this call.
                        unsafe { crate::dwg::decode_dwg(&exe, path) }
                    })
                })
            } else {
                DecodedDxf::decode(&bytes)
            };
            let title = c_text(self.title(asset));
            let library = self.library;
            let detail = file.and_then(|file| {
                let unit = crate::dxf::guess_unit(&file.header);
                let mut drawing = crate::dxf_model::detail_source(&file, unit.id.text())?;
                crate::blocks::collect_detail(library, drawing.edit(), 0, &title, true)?;
                Some((
                    drawing.view().field(c"cadBlockDefs").at(0).duplicate()?,
                    unit.id.text(),
                    file.header.skipped,
                ))
            });
            let saved = self.copy_out(asset, &bytes)?;
            let Some((mut def, unit, skipped)) = detail else {
                let why = if dwg && installed_converter().is_none() {
                    "ODA File Converter is not installed"
                } else {
                    "The drawing could not be converted"
                };
                self.line(asset, Outcome::Partly, format!("{why}. A copy is saved in {saved}."));
                continue;
            };
            def.edit().unset(c"id");
            let main = self.main_doc();
            for doc in self.targets(asset, main) {
                if let Some(copy) = def.view().duplicate() {
                    self.docs[doc]
                        .plan
                        .drawing
                        .edit()
                        .append_entity(c"cadBlockDefs", None)
                        .merge(copy);
                }
            }
            self.line(
                asset,
                Outcome::Partly,
                format!(
                    "Added to the Detail Browser in units of {}. {skipped} objects were skipped. Check its size. A copy is saved in {saved}.",
                    unit.to_string_lossy()
                ),
            );
        }
        Ok(())
    }

    fn title(&self, asset: usize) -> &str {
        let name = &self.project.assets[asset].name;
        name.rsplit_once('.').map_or(name, |(stem, _)| stem)
    }

    /// Save a copy beside the plans, and give the name for the summary.
    fn copy_out(&mut self, asset: usize, bytes: &[u8]) -> Result<String, Stop> {
        let title = file_title(self.title(asset), "File");
        let entry = self.project.assets[asset].entry.unwrap_or(0);
        // The extension comes from the short list of known types.
        let extension = format!(".{}", self.project.archive.entries[entry].extension());
        let target = self.names.pick(EXTRA_FOLDER, &title, &extension);
        let name = target
            .file_name()
            .map_or(String::new(), |n| n.to_string_lossy().into_owned());
        self.stage.add(target, bytes).ok_or_else(disk_error)?;
        Ok(format!("{EXTRA_FOLDER}\\{name}"))
    }

    fn documents(&mut self) -> Result<(), Stop> {
        for asset in self.chosen(Kind::Document) {
            self.check()?;
            match self.read(asset) {
                Ok(bytes) => {
                    let saved = self.copy_out(asset, &bytes)?;
                    let note = format!("A copy is saved in {saved}. Its contents are not converted.");
                    self.line(asset, Outcome::Partly, note);
                }
                Err(reason) => self.line(asset, Outcome::Unsupported, reason),
            }
        }
        Ok(())
    }

    fn pictures(&mut self) -> Result<(), Stop> {
        let main = self.main_doc();
        let mut list = self.chosen(Kind::Picture);
        for asset in list.split_off(list.len().min(MAX_PICTURES)) {
            self.line(
                asset,
                Outcome::Unsupported,
                format!("One import can use {MAX_PICTURES} pictures. This one was left out."),
            );
        }
        let mut counts = vec![0usize; self.docs.len()];
        for &asset in &list {
            for doc in self.targets(asset, main) {
                counts[doc] += 1;
            }
        }
        // Many pictures share the room in a plan, so they are made smaller.
        let limit = if counts.iter().max().is_some_and(|&n| n > 24) {
            512
        } else {
            1024
        };
        let mut room: Vec<usize> = self.docs.iter().map(picture_room).collect();
        // Identical files are converted once and stored once in each plan.
        let mut known: HashMap<(u32, usize), Vec<(Vec<u8>, usize)>> = HashMap::new();
        let mut converted: Vec<Option<(json::Owned, u32)>> = Vec::new();
        let mut kept = 0usize;
        for asset in list {
            self.check()?;
            let bytes = match self.read(asset) {
                Ok(bytes) => bytes,
                Err(reason) => {
                    self.line(asset, Outcome::Unsupported, reason);
                    continue;
                }
            };
            let key = (crc32(&bytes), bytes.len());
            let same = known
                .get(&key)
                .and_then(|rows| rows.iter().find(|(old, _)| *old == bytes))
                .map(|(_, i)| *i);
            let index = match same {
                Some(index) => index,
                None => {
                    let entry = self.project.assets[asset].entry.unwrap_or(0);
                    let extension = self.project.archive.entries[entry].extension();
                    let picture = self.with_file(&bytes, &extension, |path| {
                        compact_picture_from_file(path, limit)
                    });
                    converted.push(picture);
                    // Keep only a bounded amount of source data to compare.
                    if kept + bytes.len() <= 256 * 1024 * 1024 {
                        kept += bytes.len();
                        known
                            .entry(key)
                            .or_default()
                            .push((bytes, converted.len() - 1));
                    }
                    converted.len() - 1
                }
            };
            let Some((picture, color)) = &converted[index] else {
                self.line(
                    asset,
                    Outcome::Unsupported,
                    "Windows could not read this picture.",
                );
                continue;
            };
            let name = c_text(self.title(asset));
            let targets = self.targets(asset, main);
            let mut added = 0;
            for &doc in &targets {
                let mut drawing = self.docs[doc].plan.drawing.edit();
                if add_material(&mut drawing, picture.view(), *color, &name, &mut room[doc]) {
                    added += 1;
                }
            }
            let note = if added < targets.len() {
                format!(
                    "Added to {added} of {} plans. The others have no room left for pictures.",
                    targets.len()
                )
            } else {
                format!(
                    "Added as a project material to {added} {}{}. Set its pattern size and apply it to surfaces.",
                    if added == 1 { "plan" } else { "plans" },
                    if same.is_some() { ", sharing an identical picture" } else { "" }
                )
            };
            let outcome = if added == 0 {
                Outcome::Unsupported
            } else if added < targets.len() {
                Outcome::Partly
            } else {
                Outcome::Imported
            };
            self.line(asset, outcome, note);
        }
        for asset in self.chosen(Kind::Backdrop) {
            self.check()?;
            let entry = self.project.assets[asset].entry.unwrap_or(0);
            let extension = self.project.archive.entries[entry].extension();
            let image = self.read(asset).ok().and_then(|bytes| {
                self.with_file(&bytes, &extension, crate::render_settings::read_backdrop)
            });
            let Some(mut image) = image else {
                self.line(asset, Outcome::Unsupported, "This backdrop could not be read.");
                continue;
            };
            image
                .edit()
                .set_text(c"name", &c_text(&self.project.assets[asset].name));
            let targets = self.targets(asset, main);
            let size = image.view().text(c"dataUrl").count_bytes();
            let mut added = 0;
            for &doc in &targets {
                if size > room[doc] {
                    continue;
                }
                let drawing = self.docs[doc].plan.drawing.edit();
                if crate::render_settings::add_backdrop(drawing, image.view()).is_some() {
                    room[doc] -= size;
                    added += 1;
                }
            }
            let outcome = match added {
                0 => Outcome::Unsupported,
                n if n < targets.len() => Outcome::Partly,
                _ => Outcome::Imported,
            };
            let note = format!("Added to the backdrops of {added} of {} plans.", targets.len());
            self.line(asset, outcome, note);
        }
        Ok(())
    }

    /// Load, save and open again each plan, so that a file is only kept if
    /// HomeCraft can read all of it.
    ///
    /// # Safety
    /// The editor thread must own the services that load a plan.
    unsafe fn save_plans(&mut self) -> Result<(), Stop> {
        for doc in std::mem::take(&mut self.docs) {
            self.check()?;
            let title = file_title(self.title(doc.asset), "Plan");
            let sheets = doc.sheets;
            let count = |plan: PlanRef<'_>| {
                (
                    plan.field(c"cadBlockDefs").count(),
                    plan.field(c"layout").field(c"sheets").count(),
                    plan.field(c"walls").count(),
                )
            };
            // SAFETY: the drawing is detached, and this is the editor thread.
            let bytes = unsafe { PreviewDocument::load(doc.plan.drawing) }.and_then(|loaded| {
                let text = loaded.drawing().encode_bounded(PLAN_BYTES)?;
                Some((text.as_bytes().to_vec(), count(loaded.drawing())))
            });
            let Some((bytes, before)) = bytes else {
                self.line(
                    doc.asset,
                    Outcome::Unsupported,
                    "The converted plan is over the 32 MB limit, so it was not saved.",
                );
                continue;
            };
            let target = self.names.pick("", &title, ".house");
            let staged = self
                .stage
                .add(target.clone(), &bytes)
                .ok_or_else(disk_error)?;
            let opened = drawing_path(&staged)
                .and_then(|path| crate::files::read_json_file(path.units()))
                .and_then(|drawing| unsafe { PreviewDocument::load(drawing) });
            if opened.is_none_or(|loaded| count(loaded.drawing()) != before) {
                return Err(Stop::Failed(format!(
                    "The new plan {title} could not be opened again. No files were created."
                )));
            }
            let mut note = if doc.plan.building {
                doc.plan.report.trim().to_owned()
            } else {
                "This file has no building that could be converted. It holds the details, sheets and pictures.".to_owned()
            };
            note += &format!(
                "\n{} CAD details and {sheets} sheets. Check them against the original.",
                doc.plan.details.len()
            );
            if doc.plan.lost > 0 {
                note += &format!("\n{} CAD details could not be converted.", doc.plan.lost);
            }
            self.line(doc.asset, Outcome::Partly, note);
            self.lines.last_mut().expect("just added").file = Some(target);
        }
        if self.lines.iter().all(|line| line.file.is_none()) {
            return Err(Stop::Failed(
                "None of the plans could be saved. No files were created.".into(),
            ));
        }
        Ok(())
    }

    fn left_out(&mut self) {
        for i in 0..self.project.assets.len() {
            let asset = &self.project.assets[i];
            if asset.include {
                continue;
            }
            let mut note = asset.why.clone();
            let outcome = if asset.expect <= Outcome::Partly {
                note = "You chose to skip this file.".into();
                Outcome::Skipped
            } else {
                asset.expect
            };
            let users = self.project.users(asset);
            if outcome == Outcome::Missing && !users.is_empty() {
                note += &format!(" Used by: {users}.");
            }
            self.line(i, outcome, note);
        }
    }
}

fn disk_error() -> Stop {
    Stop::Failed(
        "Could not write to the folder. Check that it has room and that you can save there. No files were created."
            .into(),
    )
}

/// Two reusable details with the same name and contents.
fn same_detail(a: PlanRef<'_>, b: PlanRef<'_>) -> bool {
    a.text(c"name") == b.text(c"name")
        && [c"shapes", c"texts"].iter().all(|key| {
            let (a, b) = (a.field(key), b.field(key));
            a.count() == b.count()
                && a.children().zip(b.children()).all(|(a, b)| {
                    let same = |key: &CStr| a.field(key).same_value(b.field(key));
                    same(c"kind") && same(c"pts") && same(c"at") && same(c"text")
                })
        })
}

/// Bytes of pictures that still fit in a plan.
fn picture_room(doc: &PlanDoc) -> usize {
    let limit = PLAN_BYTES - RESERVED_BYTES;
    let used = doc
        .plan
        .drawing
        .view()
        .encode_bounded(limit)
        .map_or(limit, |text| text.as_bytes().len());
    (limit - used).min(PICTURE_BYTES)
}

fn add_material(
    drawing: &mut PlanEdit<'_>,
    picture: PlanRef<'_>,
    color: u32,
    name: &CStr,
    room: &mut usize,
) -> bool {
    let url = picture.text(c"dataUrl");
    let old = drawing
        .view()
        .field(c"textures")
        .children()
        .find(|t| t.is(c"dataUrl", url))
        .map(|t| t.id().to_owned());
    let key = match old {
        Some(key) => key,
        None => {
            let size = url.count_bytes() + 1024;
            if size > *room {
                return false;
            }
            let Some(mut photo) = picture.duplicate() else {
                return false;
            };
            let tall = 48. * picture.num(c"height") / fmax(1., picture.num(c"width"));
            let mut edit = photo.edit();
            edit.set_text(c"id", &entity_name(b't'));
            edit.set_text(c"name", name);
            edit.set_number(c"width", 48.);
            edit.set_number(c"height", clamp(tall, 0.1, 100_000.));
            let stored =
                crate::materials::import_picture_data(drawing.reborrow(), photo.view(), true)
                    .map(|p| p.id().to_owned());
            let Some(key) = stored else {
                return false;
            };
            *room -= size;
            key
        }
    };
    let texture = c_text(&format!("asset:{}", key.to_string_lossy()));
    let exists = drawing
        .view()
        .field(c"customMaterials")
        .children()
        .any(|m| m.is(c"texture", &texture) && m.is(c"name", name));
    if exists {
        return true;
    }
    let tall = 48. * picture.num(c"height") / fmax(1., picture.num(c"width"));
    let color = c_text(&format!("#{:06x}", color & 0xff_ffff));
    let mut material = drawing.append_entity(c"customMaterials", None);
    material.set_text(c"name", name);
    material.set_text(c"color", &color);
    material.set_text(c"imageColor", &color);
    material.set_text(c"tint", c"#ffffff");
    material.set_text(c"texture", &texture);
    material.set_numbers(c"tile", &[48., clamp(tall, 0.1, 100_000.)]);
    true
}

fn summary_text(project: &str, lines: &[Line]) -> String {
    let mut out = format!(
        "{project}\nProject import summary\n\n\
         The original project was not changed. Check the new plans against it before you use them.\n"
    );
    for outcome in [
        Outcome::Imported,
        Outcome::Partly,
        Outcome::Missing,
        Outcome::Unsupported,
        Outcome::Skipped,
    ] {
        let rows: Vec<_> = lines.iter().filter(|l| l.outcome == outcome).collect();
        if rows.is_empty() {
            continue;
        }
        out += &format!("\n{} ({})\n", outcome.title(), rows.len());
        for line in rows {
            out += &format!("- {}: {}\n", line.kind.title(), line.name);
            for part in line.note.lines().filter(|l| !l.trim().is_empty()) {
                out += &format!("    {}\n", part.trim());
            }
        }
    }
    out
}

/// Convert the chosen parts of a project into `dest`.
///
/// # Safety
/// Run on the editor thread with the catalog and roof services initialized.
unsafe fn run(
    project: &mut Project,
    dest: &Path,
    summary: &str,
    keep_both: bool,
    open: Option<PathBuf>,
) -> Result<Finished, Stop> {
    let _busy = EditorGuard::enter();
    let _cursor = WaitCursor::enter();
    // Only files that are there now, and that the user was asked about, may
    // be replaced later.
    let replace: HashSet<PathBuf> = if keep_both {
        HashSet::new()
    } else {
        existing(project, dest, summary, open.clone())
            .into_iter()
            .collect()
    };
    let stage = Stage::create(dest).ok_or_else(disk_error)?;
    // SAFETY: the library stays in place for this synchronous import.
    let library = unsafe { PlanRef::from_raw(scene_library().data) };
    let name = project.name.clone();
    let mut import = Import {
        project,
        library,
        stage,
        names: Names {
            dest: dest.to_owned(),
            used: HashSet::new(),
            replace: Some(replace.clone()),
            open,
        },
        docs: Vec::new(),
        lines: Vec::new(),
        scratch: 0,
    };
    unsafe { import.plans()? };
    unsafe { import.layouts()? };
    unsafe { import.drawings()? };
    import.documents()?;
    import.pictures()?;
    unsafe { import.save_plans()? };
    import.left_out();
    import.lines.sort_by_key(|l| (l.file.is_none(), l.outcome, l.kind));
    let text = summary_text(&name, &import.lines).replace('\n', "\r\n");
    let target = import.names.pick("", summary, ".txt");
    import
        .stage
        .add(target.clone(), text.as_bytes())
        .ok_or_else(disk_error)?;
    import.check()?;
    if !import.stage.commit(&replace) {
        return Err(disk_error());
    }
    Ok(Finished {
        lines: import.lines,
        summary: target,
    })
}

/// Files in the destination that the chosen parts would replace.
fn existing(
    project: &Project,
    dest: &Path,
    summary: &str,
    open: Option<PathBuf>,
) -> Vec<PathBuf> {
    let mut names = Names {
        dest: dest.to_owned(),
        used: HashSet::new(),
        replace: None,
        open,
    };
    let mut paths = Vec::new();
    // A file that fails to convert changes the numbers of repeated names
    // after it, but never to a name outside this list or a new one.
    for asset in project.assets.iter().filter(|a| a.include) {
        let stem = asset.name.rsplit_once('.').map_or(&*asset.name, |(s, _)| s);
        match asset.kind {
            Kind::Plan => paths.push(names.pick("", &file_title(stem, "Plan"), ".house")),
            Kind::Drawing | Kind::Document => {
                let entry = &project.archive.entries[asset.entry.unwrap_or(0)];
                let extension = format!(".{}", entry.extension());
                paths.push(names.pick(EXTRA_FOLDER, &file_title(stem, "File"), &extension));
            }
            _ => {}
        }
    }
    paths.push(names.pick("", summary, ".txt"));
    paths.retain(|path| path.is_file());
    paths
}

/// The file of the current plan, if it was saved.
fn open_file() -> Option<PathBuf> {
    let path = app().path.get();
    let path = wide_content(&path);
    (!path.is_empty()).then(|| PathBuf::from(OsString::from_wide(path)))
}

/* Dialogs */

fn review_rows(project: &Project, dest: &Path) -> Vec<ListChoice> {
    let count = |kind| {
        project
            .assets
            .iter()
            .filter(|a| a.kind == kind && a.include)
            .count()
    };
    let total = project.assets.iter().filter(|a| a.include).count();
    let mut rows = vec![ListChoice::new(
        &c_text(&format!("Save to: {}", dest.display())),
        &c_text(&format!(
            "{total} of {} files will be used, with {} plans and {} layouts. Press Esc to stop during the import.",
            project.assets.len(),
            count(Kind::Plan),
            count(Kind::Layout)
        )),
        0,
        true,
    )];
    for (i, asset) in project.assets.iter().enumerate() {
        let state = match asset.expect {
            Outcome::Imported if asset.include => "Import",
            Outcome::Partly if asset.include => "Import in part",
            Outcome::Imported | Outcome::Partly => "Skip",
            other => other.title(),
        };
        let users = project.users(asset);
        let used = if users.is_empty() {
            String::new()
        } else {
            format!(" Used by: {users}.")
        };
        rows.push(ListChoice::new(
            &c_text(&format!("{}: {}   [{state}]", asset.kind.title(), asset.name)),
            &c_text(&format!("{}{used}", asset.why)),
            i as i32 + 1,
            true,
        ));
    }
    rows
}

/// Let the user choose the folder and the parts to import. The result has
/// the folder, the name of the summary, and whether to keep existing files.
unsafe fn review(
    project: &mut Project,
    mark: &PropertyMark,
    mut dest: PathBuf,
) -> Option<(PathBuf, String, bool)> {
    let mut summary = format!("{} Import Summary", project.name);
    let mut selected = 0;
    loop {
        let prompt = ChoicePrompt::new(
            wide_str!("Review Project Import"),
            review_rows(project, &dest),
            selected,
            wide_str!("Import"),
        );
        let buttons: [&[u16]; 2] = [wide_str!("Use / Skip"), wide_str!("Folder...")];
        let (row, action) = unsafe { prompt.show_actions(null_mut(), Some(buttons)) };
        if row < 0 || !unsafe { mark.current() } {
            return None;
        }
        selected = row;
        match action {
            ChoiceButton::Right => {
                // The file dialog needs a folder that exists.
                let start = if dest.is_dir() {
                    &dest
                } else {
                    dest.parent().unwrap_or(&dest)
                };
                let name = start.join(format!("{summary}.txt"));
                let name: Vec<u16> = name.as_os_str().encode_wide().collect();
                let chosen = unsafe {
                    choose_file(&name, true, "txt", "Import summary in the project folder (*.txt)\0*.txt\0")
                };
                if !unsafe { mark.current() } {
                    return None;
                }
                let chosen = chosen.map(|path| system_path(&path));
                if let Some((folder, stem)) = chosen
                    .as_ref()
                    .and_then(|path| Some((path.parent()?, path.file_stem()?)))
                {
                    dest = folder.to_owned();
                    summary = file_title(&stem.to_string_lossy(), "Import Summary");
                }
                selected = 0;
            }
            ChoiceButton::Left => {
                let Some(asset) = usize::try_from(row - 1)
                    .ok()
                    .and_then(|i| project.assets.get_mut(i))
                else {
                    unsafe { tell("Select a file in the list to use or skip it.") };
                    continue;
                };
                if asset.expect > Outcome::Partly {
                    let why = asset.why.clone();
                    unsafe { tell(&why) };
                } else {
                    asset.include = !asset.include;
                }
            }
            ChoiceButton::Primary => {
                let plans = project
                    .assets
                    .iter()
                    .filter(|a| a.kind == Kind::Plan && a.include)
                    .count();
                if !(1..=MAX_PLANS).contains(&plans) {
                    let text = format!("Use 1 to {MAX_PLANS} plans in one import.");
                    unsafe { tell(&text) };
                    continue;
                }
                let old = existing(project, &dest, &summary, open_file());
                if old.is_empty() {
                    return Some((dest, summary, true));
                }
                let names: Vec<_> = old
                    .iter()
                    .take(8)
                    .filter_map(|p| p.file_name())
                    .map(|n| n.to_string_lossy().into_owned())
                    .collect();
                let more = if old.len() > 8 {
                    format!("\n and {} more", old.len() - 8)
                } else {
                    String::new()
                };
                let text = format!(
                    "The folder already has these files:\n\n{}{more}\n\nReplace them? Choose No to keep them and give the new files other names.",
                    names.join("\n")
                );
                let answer = unsafe { ask(&text, 3 | 48 | 256) };
                if !unsafe { mark.current() } {
                    return None;
                }
                match answer {
                    6 => return Some((dest, summary, false)),
                    7 => return Some((dest, summary, true)),
                    _ => continue,
                }
            }
        }
    }
}

/// Show what happened. The result is the plan that the user wants to open.
unsafe fn show_result(done: &Finished) -> Option<PathBuf> {
    let count = |outcome| done.lines.iter().filter(|l| l.outcome == outcome).count();
    let mut rows = vec![ListChoice::new(
        &c_text(&format!(
            "{} imported, {} in part, {} missing, {} not supported, {} skipped",
            count(Outcome::Imported),
            count(Outcome::Partly),
            count(Outcome::Missing),
            count(Outcome::Unsupported),
            count(Outcome::Skipped)
        )),
        &c_text(&format!("This list is saved in {}", done.summary.display())),
        -2,
        false,
    )];
    let mut selected = 0;
    for (i, line) in done.lines.iter().enumerate() {
        if line.file.is_some() && selected == 0 {
            selected = rows.len() as i32;
        }
        rows.push(ListChoice::new(
            &c_text(&format!(
                "{}: {}   [{}]",
                line.kind.title(),
                line.name,
                line.outcome.title()
            )),
            &c_text(&line.note.replace('\n', "  ").chars().take(900).collect::<String>()),
            i as i32,
            line.file.is_some(),
        ));
    }
    let chosen = unsafe {
        ChoicePrompt::new(
            wide_str!("Project Import Summary"),
            rows,
            selected,
            wide_str!("Open Plan"),
        )
        .show(null_mut())
    };
    done.lines.get(usize::try_from(chosen).ok()?)?.file.clone()
}

/// Review and import a project. The result is a new plan to open, if any.
///
/// # Safety
/// Run on the editor thread. The dialogs can run other editor commands.
pub(crate) unsafe fn import_project(path: &DrawingPath) -> Option<DrawingPath> {
    let mark = unsafe { PropertyMark::capture() }?;
    let source = system_path(path);
    let opened = {
        let _cursor = WaitCursor::enter();
        Project::open(&source)
    };
    let mut project = match opened {
        Ok(project) => project,
        Err(reason) => {
            unsafe { tell(reason) };
            return None;
        }
    };
    let folder = source.parent().unwrap_or(Path::new("")).join(&project.name);
    let (dest, summary, keep_both) = unsafe { review(&mut project, &mark, folder) }?;
    match unsafe { run(&mut project, &dest, &summary, keep_both, open_file()) } {
        Ok(done) => {
            let file = unsafe { show_result(&done) }?;
            if !unsafe { mark.current() } {
                return None;
            }
            drawing_path(&file)
        }
        Err(Stop::Canceled) => {
            unsafe { tell("The import was stopped. No files were created.") };
            None
        }
        Err(Stop::Failed(reason)) => {
            unsafe { tell(&reason) };
            None
        }
    }
}

/// Ask how to open a project. True is for the whole project.
///
/// # Safety
/// Run on the editor thread. The dialog can run other editor commands.
pub(crate) unsafe fn whole_project() -> Option<bool> {
    let rows = vec![
        ListChoice::new(
            c"Whole project",
            c"Import the plans, sheets, drawings and pictures into a folder.",
            1,
            true,
        ),
        ListChoice::new(
            c"One plan",
            c"Open a single plan from the project as a new plan.",
            0,
            true,
        ),
    ];
    let choice = unsafe {
        ChoicePrompt::new(wide_str!("Open Project"), rows, 0, wide_str!("Continue"))
            .show(null_mut())
    };
    (choice >= 0).then_some(choice == 1)
}

/// The File > Import command.
///
/// # Safety
/// Run on the editor thread from a desktop command.
pub(crate) unsafe fn show() {
    let Some(mark) = (unsafe { PropertyMark::capture() }) else {
        return;
    };
    let path = unsafe {
        choose_file(
            &[],
            false,
            "caproj",
            "Project archive (*.caproj)\0*.caproj\0",
        )
    };
    let Some(path) = path.filter(|_| unsafe { mark.current() }) else {
        return;
    };
    if let Some(plan) = unsafe { import_project(&path) } {
        unsafe { open_path(&plan) };
    }
}

#[cfg(test)]
mod tests;
