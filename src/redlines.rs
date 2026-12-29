//! Redline Manager: reviewer markups read from PDF files, linked to sheets
//! or floors, drawn over them, and tracked until they are done.
//!
//! Each command edits a private copy of the stored list. It is committed as
//! one undo step after checking that the drawing is still the same one.
use crate::pdf_read::{self, Markup, Point};
use crate::*;
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeSet, HashMap, HashSet},
    ffi::{CStr, CString, OsString},
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    sync::mpsc,
    time::{Duration, Instant},
};

#[path = "redline_store.rs"]
mod store;
use store::*;
#[path = "redline_tasks.rs"]
mod tasks;
use tasks::Task;

const NOTE_LIMIT: usize = 1000;
const NAME_LIMIT: usize = 100;
const AUTHOR_LIMIT: usize = 200;
/// A small list of where PDFs were last found on this computer.
const PATH_LIMIT: i32 = 64;
const PICTURE_TIMER: u64 = 1;

#[derive(Default)]
struct Memory {
    file: CString,
    page: i32,
    filter: usize,
    search: String,
    author: String,
    /// The selected markup, or any markup of the selected task.
    mark: CString,
    /// List single markups instead of tasks.
    single: bool,
}

thread_local! {
    static MEMORY: RefCell<Memory> = RefCell::default();
    /// The markups last reached with Go To, outlined for a short while.
    static FOCUS: RefCell<Option<(Vec<CString>, Instant)>> = const { RefCell::new(None) };
    static SUPPRESS: Cell<bool> = const { Cell::new(false) };
    static PATHS: RefCell<Vec<(String, PathBuf)>> = const { RefCell::new(Vec::new()) };
}

pub(crate) fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().filter(|&c| c != 0).chain([0]).collect()
}

pub(crate) fn count_text(count: usize, one: &str) -> String {
    format!("{count} {one}{}", if count == 1 { "" } else { "s" })
}

pub(crate) unsafe fn tell(text: &str) {
    unsafe { notice(wide(text).as_mut_ptr()) };
}

unsafe fn ask(owner: *mut c_void, text: &str) -> bool {
    let (mut text, mut title) = (wide(text), wide("Redline Manager"));
    unsafe { native_prompt(owner, text.as_mut_ptr(), title.as_mut_ptr(), 36) == 6 }
}

// Overlay

fn focused() -> Option<Vec<CString>> {
    FOCUS.with_borrow(|f| {
        let (ids, since) = f.as_ref()?;
        (since.elapsed() < Duration::from_secs(20)).then(|| ids.clone())
    })
}

fn draw_links(
    dc: *mut c_void,
    output: bool,
    mut place: impl FnMut(Target, Point) -> Option<(Box<dyn Fn(Point) -> V>, f64)>,
) {
    if SUPPRESS.get() || !on_editor_thread() {
        return;
    }
    // SAFETY: this thread owns the plan, and drawing runs no callbacks that
    // could change it.
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let list = drawing.field(c"redlines");
    let focus = if output { None } else { focused() };
    let shown = if output {
        list.flag(c"print")
    } else {
        !list.flag(c"hide")
    };
    if list.is_null() || !shown && focus.is_none() {
        return;
    }
    // SAFETY: the caller lends a device context for the current paint.
    let Some(mut saved) = (unsafe { SavedDc::save(dc) }) else {
        return;
    };
    for file in list.field(c"files").children().take(FILE_COUNT as usize) {
        let pages: Vec<_> = file
            .field(c"pages")
            .children()
            .map(|page| place(target(drawing, page)?, page_size(page)?))
            .collect();
        if pages.iter().all(Option::is_none) {
            continue;
        }
        for row in file.field(c"marks").children().take(TOTAL_MARKS) {
            let focused = focus
                .as_ref()
                .is_some_and(|ids| ids.iter().any(|id| id.as_c_str() == row.id()));
            if row.flag(c"gone") || !shown && !focused {
                continue;
            }
            let page = row.num(c"page");
            let page = (0. ..1e6).contains(&page).then_some(page as usize);
            let Some(Some((map, density))) = page.and_then(|page| pages.get(page)) else {
                continue;
            };
            if let Some(mark) = read_mark(row) {
                let style = Style {
                    muted: Status::read(row).closed(),
                    focused,
                    output,
                };
                draw_mark(&mut saved, &mark, row.num(c"no") as i32, map, *density, &style);
            }
        }
    }
}

/// Draw the linked markups over the current floor, in the view being painted.
pub(crate) fn draw_on_plan(dc: *mut c_void) {
    let editor = app();
    // SAFETY: the plan is alive for this paint and only its ID is copied.
    let levels = unsafe { PlanRef::from_raw(plan()) }.field(c"levels");
    let level = levels.at(editor.level.get()).id().to_owned();
    draw_links(dc, editor.printing.get(), |target, _| match target {
        Target::Floor(id, place) if id == level => {
            let density = place.scale * editor.zoom.get();
            Some((Box::new(move |p| screen(place.apply(p))), density))
        }
        _ => None,
    });
}

/// Draw the linked markups over a sheet. `area` is the whole paper.
pub(crate) fn draw_on_sheet(
    dc: *mut c_void,
    sheet: &CStr,
    frame: PaperFrame,
    area: tagRECT,
    output: bool,
) {
    let k = f64::from(area.right - area.left) / frame.w;
    if sheet.is_empty() || !(k > 0.) {
        return;
    }
    let corner = v(f64::from(area.left), f64::from(area.top));
    draw_links(dc, output, |target, size| match target {
        Target::Sheet(id) if id.as_c_str() == sheet => {
            let place = Place::on_paper(size, &frame);
            let map = move |p| add(corner, mul(place.apply(p), k));
            Some((Box::new(map), place.scale * k))
        }
        _ => None,
    });
}

// Finding and showing the original PDF

fn leaf(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

fn read_pdf(path: &Path) -> Result<Vec<u8>, &'static str> {
    use std::io::Read;
    let fail = "Could not open the file.";
    let mut bytes = vec![];
    let file = std::fs::File::open(path).map_err(|_| fail)?;
    file.take(pdf_read::FILE_LIMIT as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| fail)?;
    if bytes.len() > pdf_read::FILE_LIMIT {
        return Err(pdf_read::ReadError::TooLarge.message());
    }
    Ok(bytes)
}

fn remember_path(hash: &str, path: &Path) {
    PATHS.with_borrow_mut(|list| {
        list.retain(|(h, _)| h != hash);
        list.push((hash.to_owned(), path.to_owned()));
        if list.len() > PATH_LIMIT as usize {
            list.remove(0);
        }
    });
}

/// Keep the places for the next time the program starts. Only this
/// computer's settings hold them, never the plan.
fn save_paths(found: &[(String, PathBuf)]) {
    if found.is_empty() {
        return;
    }
    crate::toolbars::workspaces::save_changes(|mut prefs| {
        prefs.default_array(c"redlineFiles");
        let mut list = prefs.field(c"redlineFiles");
        for (hash, path) in found {
            let hash = cstring(hash);
            list.retain_rows(|row| !row.is(c"hash", &hash));
            let mut row = list.append_object();
            row.set_text(c"hash", &hash);
            row.set_text(c"path", &cstring(&path.to_string_lossy()));
        }
        while list.view().count() > PATH_LIMIT {
            list.remove(0);
        }
    });
}

fn find_pdf(file: PlanRef<'_>) -> Option<PathBuf> {
    let hash = string(file.text(c"hash"));
    let known = PATHS.with_borrow(|list| {
        let found = list.iter().find(|(h, _)| *h == hash)?;
        Some(found.1.clone())
    });
    // SAFETY: the preferences belong to this thread and one text is copied.
    let saved = || unsafe {
        let list = PlanRef::from_raw(app().prefs.get()).field(c"redlineFiles");
        let row = list.children().find(|r| r.is(c"hash", file.text(c"hash")))?;
        Some(PathBuf::from(string(row.text(c"path"))))
    };
    let beside = || {
        let plan = OsString::from_wide(DrawingPath::current(&app()).units());
        // The name came from a plan file. Allow only a plain file name.
        let name = string(file.text(c"name"));
        let plain = !name.is_empty() && !name.contains(['\\', '/', ':']);
        let folder = Path::new(&plan).parent()?.to_owned();
        (plain && folder.is_absolute()).then(|| folder.join(name))
    };
    let size = file.num(c"size");
    let fits = |path: &PathBuf| {
        std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() as f64 == size)
    };
    known
        .filter(fits)
        .or_else(|| saved().filter(fits))
        .or_else(|| beside().filter(fits))
}

struct Raster {
    w: i32,
    h: i32,
    pixels: Vec<u32>,
}

impl Raster {
    fn read(bytes: &[u8]) -> Option<Self> {
        let side = |i: usize| Some(u32::from_le_bytes(bytes.get(i..i + 4)?.try_into().ok()?));
        let (w, h) = (side(0)? as usize, side(4)? as usize);
        if !(1..=2048).contains(&w) || !(1..=2048).contains(&h) || bytes.len() != 8 + w * h {
            return None;
        }
        Some(Self {
            w: w as i32,
            h: h as i32,
            pixels: bytes[8..].iter().map(|&n| u32::from(n) * 0x10101).collect(),
        })
    }
}

/// Decode one page. The hash shows that this is the file that was imported.
fn page_picture(path: &Path, hash: &str, page: usize) -> Option<Raster> {
    if file_hash(&read_pdf(path).ok()?) != hash {
        return None;
    }
    let units: Vec<_> = path.as_os_str().encode_wide().collect();
    let page = i32::try_from(page + 1).ok()?;
    Raster::read(&crate::floor_import::decode(&DrawingPath::new(&units)?, page)?)
}

type PageKey = (String, usize);

/// Page pictures are made on another thread, one at a time.
#[derive(Default)]
struct Pictures {
    ready: Vec<(PageKey, Option<Raster>)>,
    pending: Option<(PageKey, mpsc::Receiver<Option<Raster>>)>,
}

impl Pictures {
    fn get(&self, key: &PageKey) -> Option<&Option<Raster>> {
        self.ready.iter().find(|(k, _)| k == key).map(|(_, p)| p)
    }

    /// Accept a finished page. True if something new can be shown.
    fn poll(&mut self) -> bool {
        let Some((_, receiver)) = &self.pending else {
            return false;
        };
        let raster = match receiver.try_recv() {
            Ok(raster) => raster,
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(mpsc::TryRecvError::Disconnected) => None,
        };
        if let Some((key, _)) = self.pending.take() {
            if self.ready.len() >= 3 {
                self.ready.remove(0);
            }
            self.ready.push((key, raster));
        }
        true
    }

    fn start(&mut self, key: PageKey, path: PathBuf) {
        let (send, receive) = mpsc::channel();
        let (hash, page) = key.clone();
        let started = std::thread::Builder::new().spawn(move || {
            let _ = send.send(page_picture(&path, &hash, page));
        });
        if started.is_ok() {
            self.pending = Some((key, receive));
        }
    }

    /// Returns whether the timer should run again.
    fn step(&mut self, key: PageKey, file: PlanRef<'_>) -> bool {
        if self.pending.is_some() {
            return true;
        }
        if self.get(&key).is_some() {
            return false;
        }
        match find_pdf(file) {
            Some(path) => {
                self.start(key, path);
                self.pending.is_some()
            }
            None => false,
        }
    }
}

/// One markup in a page picture.
struct Shown {
    no: i32,
    muted: bool,
    focused: bool,
    mark: Markup,
}

/// A page or floor in a picture control: zoom 1 fits it all.
#[derive(Clone, Copy)]
pub(crate) struct Camera {
    pub(crate) center: V,
    pub(crate) zoom: f64,
}

impl Camera {
    pub(crate) fn fit(size: V) -> Self {
        Self {
            center: mul(size, 0.5),
            zoom: 1.,
        }
    }
    /// Show one part of the page, with enough around it to know the place.
    fn around([lo, hi]: [Point; 2], size: V, r: tagRECT) -> Self {
        let around = 0.08 * (size.x * size.y).max(0.).sqrt();
        let part = v(hi[0] - lo[0] + around * 2., hi[1] - lo[1] + around * 2.);
        let page = Self::fit(size);
        let zoom = page.density(part, r) / page.density(size, r);
        if !zoom.is_finite() || zoom <= 1. {
            return page;
        }
        Self {
            center: v((lo[0] + hi[0]) / 2., (lo[1] + hi[1]) / 2.),
            zoom: zoom.min(40.),
        }
    }
    pub(crate) fn density(&self, size: V, r: tagRECT) -> f64 {
        let room = v(f64::from(r.right - 12).max(1.), f64::from(r.bottom - 12).max(1.));
        (room.x / size.x.max(0.01)).min(room.y / size.y.max(0.01)) * self.zoom
    }
    pub(crate) fn to_view(self, p: V, k: f64, r: tagRECT) -> V {
        let middle = v(f64::from(r.right) / 2., f64::from(r.bottom) / 2.);
        add(mul(sub(p, self.center), k), middle)
    }
    pub(crate) fn from_view(self, p: V, k: f64, r: tagRECT) -> V {
        let middle = v(f64::from(r.right) / 2., f64::from(r.bottom) / 2.);
        add(mul(sub(p, middle), 1. / k), self.center)
    }
    /// Keep the place under the pointer where it is.
    pub(crate) fn zoom_at(&mut self, at: V, size: V, r: tagRECT, factor: f64) {
        let before = self.from_view(at, self.density(size, r), r);
        self.zoom = (self.zoom * factor).clamp(1., 40.);
        let after = self.from_view(at, self.density(size, r), r);
        self.center = add(self.center, sub(before, after));
        if self.zoom <= 1. {
            *self = Self::fit(size);
        }
    }
}

pub(crate) fn pixel(p: V) -> tagPOINT {
    tagPOINT {
        x: p.x.round().clamp(-1e6, 1e6) as i32,
        y: p.y.round().clamp(-1e6, 1e6) as i32,
    }
}

/// The page picture, or white paper if the PDF is not at hand, with the
/// markups of that page drawn over it. `outline` surrounds one task.
fn paint_page(
    dc: &mut SavedDc,
    r: tagRECT,
    camera: Camera,
    size: Point,
    raster: Option<&Raster>,
    marks: &[Shown],
    outline: Option<[Point; 2]>,
) {
    let k = camera.density(v(size[0], size[1]), r);
    let map = |p: Point| camera.to_view(v(p[0], p[1]), k, r);
    dc.fill(r, 0xd8d8d8);
    let (a, b) = (pixel(map([0., 0.])), pixel(map(size)));
    let sheet = tagRECT {
        left: a.x,
        top: a.y,
        right: b.x,
        bottom: b.y,
    };
    dc.fill(sheet, 0xffffff);
    let image = raster.and_then(|p| gdi::Dib32::top_down(p.w, p.h, &p.pixels));
    if let Some(image) = image {
        dc.stretch(sheet, image);
    }
    dc.frame(sheet, 0x808080);
    for shown in marks {
        let style = Style {
            muted: shown.muted,
            focused: shown.focused,
            output: false,
        };
        draw_mark(dc, &shown.mark, shown.no, &map, k, &style);
    }
    if let Some([a, b]) = outline {
        highlight(dc, map(a), map(b));
    }
}

pub(crate) fn cursor_in(w: DialogWindow<'_>, id: i32) -> Option<(V, tagRECT)> {
    let mut at = tagPOINT::default();
    // SAFETY: Windows fills this local point.
    if unsafe { GetCursorPos(&mut at) } == 0 {
        return None;
    }
    let (at, r) = (w.child_point(id, at)?, w.child_client(id)?);
    let inside = (0..r.right).contains(&at.x) && (0..r.bottom).contains(&at.y);
    inside.then(|| (v(f64::from(at.x), f64::from(at.y)), r))
}

pub(crate) fn wheel_factor(wp: u64) -> f64 {
    if (wp >> 16) as u16 as i16 > 0 {
        1.25
    } else {
        0.8
    }
}

// Linking a page to a floor by two points

fn wall_ends(drawing: PlanRef<'_>, floor: &CStr) -> Vec<V> {
    drawing
        .field(c"walls")
        .children()
        .filter(|w| w.is(c"levelId", floor))
        .flat_map(|w| [w.field(c"a").xy(), w.field(c"b").xy()])
        .take(20_000)
        .collect()
}

struct FloorPicture {
    level: i32,
    size: V,
    corner: V,
    corners: Vec<V>,
    cache: RefCell<Option<([i64; 5], Vec<u32>)>>,
}

impl FloorPicture {
    /// # Safety
    /// Run on the editor thread, with no plan edit in progress.
    unsafe fn new(floor: &CStr) -> Option<Self> {
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        let level = drawing.field(c"levels").id_index(floor)?;
        let corners = wall_ends(drawing, floor);
        let bounds = unsafe {
            let options = PlanOutputOptions::read(PlanRef::empty());
            let _view = PlanOutput::begin(level, options, v(0., 0.), 2., 4000, 4000);
            measure_output()
        };
        if !bounds.valid {
            return None;
        }
        let pad = v(24., 24.);
        let size = add(sub(bounds.hi, bounds.lo), mul(pad, 2.));
        let fine = |n: f64| (1. ..1e7).contains(&n);
        (fine(size.x) && fine(size.y)).then(|| Self {
            level,
            size,
            corner: sub(bounds.lo, pad),
            corners,
            cache: RefCell::default(),
        })
    }

    fn paint(&self, dc: &mut SavedDc, r: tagRECT, camera: Camera) {
        let k = camera.density(self.size, r);
        let center = add(self.corner, camera.center);
        let key = [
            i64::from(r.right),
            i64::from(r.bottom),
            (k * 1e6) as i64,
            (center.x * 1e3) as i64,
            (center.y * 1e3) as i64,
        ];
        let mut cache = self.cache.borrow_mut();
        if cache.as_ref().is_none_or(|(old, _)| *old != key) {
            // SAFETY: the plan stays unchanged under this modal dialog.
            // The view is restored before anything else can run.
            let pixels = unsafe { self.render(r, k, center) };
            *cache = pixels.map(|pixels| (key, pixels));
        }
        let image = cache.as_ref().map(|(_, pixels)| pixels);
        match image.and_then(|p| gdi::Dib32::top_down(r.right, r.bottom, p)) {
            Some(image) => {
                dc.stretch(r, image);
            }
            None => dc.fill(r, 0xffffff),
        }
    }

    unsafe fn render(&self, r: tagRECT, k: f64, center: V) -> Option<Vec<u32>> {
        if !(1..=4096).contains(&r.right) || !(1..=4096).contains(&r.bottom) {
            return None;
        }
        let surface = gdi::MemorySurface::dib(r.right, -r.bottom)?;
        SUPPRESS.set(true);
        unsafe {
            let options = PlanOutputOptions::read(PlanRef::empty());
            let _view = PlanOutput::begin(self.level, options, center, k, r.right, r.bottom);
            render_plan(surface.dc());
        }
        SUPPRESS.set(false);
        let mut bitmap = surface.finish();
        Some(unsafe { bitmap.pixels_mut() }?.to_vec())
    }
}

struct Align {
    file: json::Owned,
    page: usize,
    size: Point,
    marks: Vec<Shown>,
    pictures: Pictures,
    floor: FloorPicture,
    cameras: [Camera; 2],
    paper: Vec<Point>,
    plan: Vec<V>,
    /// The picture that the zoom buttons act on.
    active: usize,
}

impl Align {
    fn key(&self) -> PageKey {
        (string(self.file.view().text(c"hash")), self.page)
    }

    fn result(&self) -> Option<Result<Place, &'static str>> {
        let (&[a, b], &[c, d]) = (&self.paper[..], &self.plan[..]) else {
            return None;
        };
        Some(Place::from_points([a, b], [c, d]))
    }

    fn paint(&self, dc: &mut SavedDc, r: tagRECT, which: usize) {
        let camera = self.cameras[which];
        let spot = |dc: &mut SavedDc, at: V, number: usize| {
            let at = pixel(at);
            let arm = ui_px(6);
            let ink = 0x0a50ea;
            let cross = |x, y| tagPOINT { x, y };
            dc.line(cross(at.x - arm, at.y), cross(at.x + arm + 1, at.y), ink);
            dc.line(cross(at.x, at.y - arm), cross(at.x, at.y + arm + 1), ink);
            let label: Vec<u16> = number.to_string().encode_utf16().collect();
            dc.text_at(cross(at.x + arm, at.y + 2), ink, &label);
        };
        if which == 0 {
            let raster = self.pictures.get(&self.key()).and_then(Option::as_ref);
            paint_page(dc, r, camera, self.size, raster, &self.marks, None);
            let k = camera.density(v(self.size[0], self.size[1]), r);
            for (i, p) in self.paper.iter().enumerate() {
                spot(dc, camera.to_view(v(p[0], p[1]), k, r), i + 1);
            }
            return;
        }
        self.floor.paint(dc, r, camera);
        let k = camera.density(self.floor.size, r);
        let map = |p: V| camera.to_view(sub(p, self.floor.corner), k, r);
        if let Some(Ok(place)) = self.result() {
            for shown in &self.marks {
                let style = Style {
                    muted: shown.muted,
                    focused: false,
                    output: false,
                };
                let at = |p: Point| map(place.apply(p));
                draw_mark(dc, &shown.mark, shown.no, &at, place.scale * k, &style);
            }
        }
        for (i, p) in self.plan.iter().enumerate() {
            spot(dc, map(*p), i + 1);
        }
    }

    fn size_of(&self, which: usize) -> V {
        if which == 0 {
            v(self.size[0], self.size[1])
        } else {
            self.floor.size
        }
    }

    fn click(&mut self, which: usize, at: V, r: tagRECT) {
        let k = self.cameras[which].density(self.size_of(which), r);
        let p = self.cameras[which].from_view(at, k, r);
        self.active = which;
        if which == 0 {
            if p.x < 0. || p.y < 0. || p.x > self.size[0] || p.y > self.size[1] {
                return;
            }
            if self.paper.len() == 2 {
                self.paper.clear();
            }
            self.paper.push([p.x, p.y]);
        } else {
            let p = add(p, self.floor.corner);
            let near = self
                .floor
                .corners
                .iter()
                .map(|&c| (dist(c, p), c))
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .filter(|(d, _)| d * k <= f64::from(ui_px(9)));
            if self.plan.len() == 2 {
                self.plan.clear();
            }
            self.plan.push(near.map_or(p, |(_, c)| c));
        }
    }

    fn refresh(&self, w: DialogWindow<'_>) {
        let result = self.result();
        let message = match result {
            Some(Ok(place)) => {
                // One paper inch is 72 points.
                let mut line = format!(
                    "Drawing scale about 1:{:.0}. Check the markups on the floor, then choose Link.",
                    place.scale * 72.
                );
                if place.turn.abs() > 0.05 {
                    line += &format!(" Page turned {:.1} degrees.", place.turn);
                }
                line
            }
            Some(Err(message)) => message.to_owned(),
            None => format!(
                "Click the same two points on both pictures, far apart. PDF: {} of 2. Floor: {} of 2. Turn the wheel to zoom.",
                self.paper.len(),
                self.plan.len()
            ),
        };
        w.child_text(12, &wide(&message));
        w.enable_child(1, matches!(result, Some(Ok(_))));
        w.invalidate_child(10);
        w.invalidate_child(11);
    }

    fn zoom(&mut self, w: DialogWindow<'_>, which: usize, at: Option<V>, factor: f64) {
        let Some(r) = w.child_client(10 + which as i32) else {
            return;
        };
        let middle = v(f64::from(r.right) / 2., f64::from(r.bottom) / 2.);
        let size = self.size_of(which);
        self.cameras[which].zoom_at(at.unwrap_or(middle), size, r, factor);
        self.active = which;
        w.invalidate_child(10 + which as i32);
    }

    /// # Safety
    /// Resource 248 dispatches its own messages to this handler.
    unsafe fn message(&mut self, w: DialogWindow<'_>, msg: u32, wp: u64, lp: i64) -> i64 {
        if !w.is_live() {
            return 0;
        }
        match (msg, wp as u16) {
            (43, id @ (10 | 11)) => {
                let Some(item) = (unsafe { w.draw_item(wp, lp) }) else {
                    return 0;
                };
                buffered(item.hDC, item.rcItem, |dc, r| {
                    self.paint(dc, r, usize::from(id) - 10)
                });
                1
            }
            (272, _) => {
                w.restart_timer(PICTURE_TIMER, 150);
                self.refresh(w);
                1
            }
            (275, _) => {
                let again = picture_step(w, &mut self.pictures, || {
                    let hash = string(self.file.view().text(c"hash"));
                    Some(((hash, self.page), self.file.view()))
                });
                if again.0 {
                    w.invalidate_child(10);
                }
                if !again.1 {
                    w.stop_timer(PICTURE_TIMER);
                }
                1
            }
            (522, _) => {
                for which in 0..2 {
                    if let Some((at, _)) = cursor_in(w, 10 + which as i32) {
                        self.zoom(w, which, Some(at), wheel_factor(wp));
                        return 1;
                    }
                }
                0
            }
            (273, 1) if matches!(self.result(), Some(Ok(_))) => {
                w.end(true);
                1
            }
            (273, 2) => {
                w.end(false);
                1
            }
            (273, id @ (10 | 11)) if wp >> 16 == 0 => {
                if let Some((at, r)) = cursor_in(w, i32::from(id)) {
                    self.click(usize::from(id) - 10, at, r);
                    self.refresh(w);
                }
                1
            }
            (273, 14) => {
                self.paper.clear();
                self.plan.clear();
                self.cameras = [0, 1].map(|i| Camera::fit(self.size_of(i)));
                self.refresh(w);
                1
            }
            (273, id @ (15 | 16)) => {
                let factor = if id == 15 { 1.5 } else { 1. / 1.5 };
                self.zoom(w, self.active, None, factor);
                1
            }
            _ => 0,
        }
    }
}

/// Paint into memory first, so zooming does not flicker.
pub(crate) fn buffered(target: *mut c_void, r: tagRECT, paint: impl FnOnce(&mut SavedDc, tagRECT)) {
    // SAFETY: the draw message lends its device context until it returns.
    // The surface outlives the saved state made from it.
    unsafe {
        let Some(mut surface) = gdi::MemorySurface::dib(r.right, -r.bottom) else {
            return;
        };
        if let Some(mut dc) = SavedDc::save(surface.dc()) {
            paint(&mut dc, r);
        }
        let mut bitmap = surface.finish();
        let image = bitmap.pixels_mut();
        let image = image.and_then(|p| gdi::Dib32::top_down(r.right, r.bottom, p));
        if let (Some(image), Some(mut dc)) = (image, SavedDc::save(target)) {
            dc.stretch(r, image);
        }
    }
}

/// Advance the page picture. Returns whether it changed, and whether to
/// keep the timer running. Nothing starts for a dialog that is not shown.
fn picture_step<'a>(
    w: DialogWindow<'_>,
    pictures: &mut Pictures,
    wanted: impl FnOnce() -> Option<(PageKey, PlanRef<'a>)>,
) -> (bool, bool) {
    // SAFETY: this only looks up the live dialog's state.
    if unsafe { IsWindowVisible(w.handle) } == 0 {
        return (false, false);
    }
    let changed = pictures.poll();
    let again = wanted().is_some_and(|(key, file)| pictures.step(key, file));
    (changed, again)
}

// Splitting a task

/// Choose the markups that go into a task of their own.
struct Split {
    file: json::Owned,
    marks: Vec<i32>,
    picked: Vec<bool>,
    page: usize,
    size: Point,
    area: Option<[Point; 2]>,
    camera: Camera,
    pictures: Pictures,
}

impl Split {
    fn row(&self, i: usize) -> PlanRef<'_> {
        self.file.view().field(c"marks").at(self.marks[i])
    }

    fn paint(&self, dc: &mut SavedDc, r: tagRECT) {
        let shown = |(i, &focused): (usize, &bool)| {
            let row = self.row(i);
            Some(Shown {
                no: row.num(c"no") as i32,
                muted: false,
                focused,
                mark: read_mark(row)?,
            })
        };
        let marks: Vec<_> = self.picked.iter().enumerate().filter_map(shown).collect();
        let key = (string(self.file.view().text(c"hash")), self.page);
        let raster = self.pictures.get(&key).and_then(Option::as_ref);
        paint_page(dc, r, self.camera, self.size, raster, &marks, None);
    }

    fn refresh(&self, w: DialogWindow<'_>) {
        let count = self.picked.iter().filter(|on| **on).count();
        let line = if count == 0 {
            "Check the markups to move into a new task.".to_owned()
        } else if count == self.picked.len() {
            "Leave at least one markup in this task.".to_owned()
        } else {
            format!("{} to move, {} to stay.", count, self.picked.len() - count)
        };
        w.child_text(12, &wide(&line));
        w.enable_child(1, count > 0 && count < self.picked.len());
        w.invalidate_child(10);
    }

    fn click(&mut self, list: ReportList<'_>, at: V, r: tagRECT) {
        let k = self.camera.density(v(self.size[0], self.size[1]), r);
        let p = self.camera.from_view(at, k, r);
        let reach = f64::from(ui_px(6)) / k;
        let hit = (0..self.marks.len())
            .filter_map(|i| {
                let [a, b] = mark_box(&read_mark(self.row(i))?);
                box_holds([a, b], p, reach).then(|| ((b[0] - a[0]) * (b[1] - a[1]), i))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, i)) = hit {
            self.picked[i] = !self.picked[i];
            list.check_row(i as i32, self.picked[i]);
            list.select(i as i32);
        }
    }

    /// # Safety
    /// Resource 320 dispatches its own messages to this handler.
    unsafe fn message(&mut self, w: DialogWindow<'_>, msg: u32, wp: u64, lp: i64) -> i64 {
        if !w.is_live() {
            return 0;
        }
        // SAFETY: resource 320 owns this standard list view.
        let Some(list) = (unsafe { ReportList::attach(w, 11) }) else {
            return 0;
        };
        match (msg, wp as u16) {
            (43, 10) => {
                let Some(item) = (unsafe { w.draw_item(wp, lp) }) else {
                    return 0;
                };
                buffered(item.hDC, item.rcItem, |dc, r| self.paint(dc, r));
                1
            }
            (272, _) => {
                list.single_selection(true);
                list.checked_columns(
                    [wide_str!("No."), wide_str!("Type"), wide_str!("Comment")],
                    [38, 46, 106],
                    &[],
                );
                for i in 0..self.marks.len() {
                    let row = self.row(i);
                    let text = string(row.text(c"text")).replace(['\r', '\n', '\t'], " ");
                    let cells = [
                        format!("{}", row.num(c"no")),
                        kind_label(row).to_owned(),
                        text.chars().take(200).collect(),
                    ]
                    .map(|s| wide(&s));
                    list.insert(cells.each_ref().map(Vec::as_slice), 0);
                }
                list.select(0);
                if let (Some(area), Some(r)) = (self.area, w.child_client(10)) {
                    self.camera = Camera::around(area, v(self.size[0], self.size[1]), r);
                }
                w.restart_timer(PICTURE_TIMER, 150);
                self.refresh(w);
                list.focus();
                0
            }
            (78, _) => {
                if let Some(ReportEvent::Changed) = unsafe { list.event(wp, lp) } {
                    // SAFETY: the sender and the notification code matched.
                    if let Some((row, _, Some(on))) = unsafe { list.state_change(lp) } {
                        if let Some(slot) = self.picked.get_mut(row as usize) {
                            *slot = on;
                            self.refresh(w);
                        }
                    }
                }
                0
            }
            (275, _) => {
                let (changed, again) = picture_step(w, &mut self.pictures, || {
                    let hash = string(self.file.view().text(c"hash"));
                    Some(((hash, self.page), self.file.view()))
                });
                if changed {
                    w.invalidate_child(10);
                }
                if !again {
                    w.stop_timer(PICTURE_TIMER);
                }
                1
            }
            (522, _) => {
                let Some((at, r)) = cursor_in(w, 10) else {
                    return 0;
                };
                let size = v(self.size[0], self.size[1]);
                self.camera.zoom_at(at, size, r, wheel_factor(wp));
                w.invalidate_child(10);
                1
            }
            (273, 10) if wp >> 16 == 0 => {
                if let Some((at, r)) = cursor_in(w, 10) {
                    self.click(list, at, r);
                    self.refresh(w);
                }
                1
            }
            (273, 1) if w.child_enabled(1) => {
                w.end(true);
                1
            }
            (273, 2) => {
                w.end(false);
                1
            }
            _ => 0,
        }
    }
}

fn box_holds([a, b]: [Point; 2], p: V, reach: f64) -> bool {
    p.x >= a[0] - reach && p.x <= b[0] + reach && p.y >= a[1] - reach && p.y <= b[1] + reach
}

// The list

const FILTERS: [&str; 7] = [
    "Any status",
    "Unfinished",
    "Open",
    "In progress",
    "Done",
    "Won't fix",
    "Changed or missing in latest PDF",
];

fn passes(filter: usize, status: Status, updated: bool) -> bool {
    match filter {
        1 => !status.closed(),
        2..=5 => status == Status::ALL[filter - 2],
        6 => updated,
        _ => true,
    }
}

fn updated(row: PlanRef<'_>) -> bool {
    row.flag(c"gone") || row.flag(c"changed")
}

fn status_text(row: PlanRef<'_>) -> String {
    let mut line = Status::read(row).label().to_owned();
    if row.flag(c"gone") {
        line += " (not in latest PDF)";
    } else if row.flag(c"changed") {
        line += " (comment changed)";
    }
    line
}

fn kind_label(row: PlanRef<'_>) -> &'static str {
    let kind = row.text(c"kind").to_str().ok().and_then(pdf_read::Kind::parse);
    kind.map_or("Markup", |k| k.label())
}

fn page_index(row: PlanRef<'_>) -> usize {
    row.num(c"page").clamp(0., 1e6) as usize
}

fn matches_text(row: PlanRef<'_>, find: &str) -> bool {
    let all = search_text(row);
    find.split_whitespace().all(|word| all.contains(word))
}

fn search_text(row: PlanRef<'_>) -> String {
    let mut all = String::new();
    for key in [c"text", c"author", c"note", c"assignee"] {
        all += &row.text(key).to_string_lossy().to_lowercase();
        all.push('\n');
    }
    for reply in row.field(c"replies").children() {
        all += &reply.text(c"text").to_string_lossy().to_lowercase();
        all.push('\n');
    }
    all += &kind_label(row).to_lowercase();
    all += &format!("\n#{}\n", row.num(c"no"));
    all
}

fn by_author(row: PlanRef<'_>, author: &str) -> bool {
    author.is_empty() || row.text(c"author").to_bytes() == author.as_bytes()
}

fn page_name(file: PlanRef<'_>, page: usize) -> String {
    let name = file.field(c"pages").at(page as i32).text(c"name");
    if name.is_empty() {
        format!("{}", page + 1)
    } else {
        format!("{}  {}", page + 1, name.to_string_lossy())
    }
}

/// How far along the corrections are. Markups that left the PDF and were
/// never settled do not hold up the total.
fn progress(rows: impl Iterator<Item = (Status, bool)>) -> String {
    let mut counts = [0usize; 4];
    let mut gone = 0;
    for (status, missing) in rows {
        counts[status as usize] += 1;
        gone += usize::from(missing);
    }
    let total: usize = counts.iter().sum();
    if total == 0 {
        return "Import a PDF that has review markups to start.".into();
    }
    let closed = counts[2] + counts[3];
    let mut line = format!(
        "{} finished of {} ({}%).  Open {}, in progress {}, done {}, won't fix {}.",
        closed,
        total,
        closed * 100 / total,
        counts[0],
        counts[1],
        counts[2],
        counts[3]
    );
    if gone > 0 {
        line += &format!("  {gone} not in the latest PDF.");
    }
    line
}

fn link_label(drawing: PlanRef<'_>, page: PlanRef<'_>) -> Option<String> {
    Some(match target(drawing, page)? {
        Target::Sheet(id) => {
            let sheet = drawing.property(c"layout.sheets").find_id(&id);
            let words = [sheet.text(c"number"), sheet.text(c"name")].map(string);
            format!("sheet {}", words.join(" ").trim())
        }
        Target::Floor(id, _) => {
            let floor = drawing.field(c"levels").find_id(&id);
            string(floor.text(c"name"))
        }
    })
}

/// The position of a markup: file, then row within the file.
type Slot = (i32, i32);

fn list_rows(list: PlanRef<'_>, memory: &Memory) -> Vec<Slot> {
    let find = memory.search.trim().to_lowercase();
    let mut rows = vec![];
    for (f, file) in list.field(c"files").children().enumerate() {
        if !memory.file.is_empty() && file.id() != memory.file.as_c_str() {
            continue;
        }
        let mut found: Vec<_> = file
            .field(c"marks")
            .children()
            .enumerate()
            .filter(|(_, row)| {
                (memory.page < 0 || memory.file.is_empty() || page_index(*row) as i32 == memory.page)
                    && passes(memory.filter, Status::read(*row), updated(*row))
                    && by_author(*row, &memory.author)
                    && matches_text(*row, &find)
            })
            .map(|(i, row)| (page_index(row), row.num(c"no") as i64, i as i32))
            .collect();
        found.sort_unstable();
        rows.extend(found.into_iter().map(|(.., i)| (f as i32, i)));
    }
    rows
}

/// One line of the list: a task, or a single markup.
#[derive(Clone, Debug, PartialEq)]
struct Row {
    file: i32,
    page: usize,
    marks: Vec<i32>,
    /// The place in the file's list of tasks.
    task: Option<usize>,
}

impl Row {
    fn slots(&self) -> impl Iterator<Item = Slot> + '_ {
        self.marks.iter().map(|&m| (self.file, m))
    }
}

fn all_tasks(list: PlanRef<'_>) -> Vec<Vec<Task>> {
    list.field(c"files").children().map(tasks::tasks).collect()
}

fn task_rows(list: PlanRef<'_>, groups: &[Vec<Task>], memory: &Memory) -> Vec<Row> {
    let find = memory.search.trim().to_lowercase();
    let mut out = vec![];
    for (f, (file, tasks)) in list.field(c"files").children().zip(groups).enumerate() {
        if !memory.file.is_empty() && file.id() != memory.file.as_c_str() {
            continue;
        }
        for (i, task) in tasks.iter().enumerate() {
            if memory.page >= 0 && !memory.file.is_empty() && task.page as i32 != memory.page {
                continue;
            }
            let rows = task.rows(file);
            let fits = rows.iter().any(|r| by_author(*r, &memory.author))
                && passes(memory.filter, task.status(file), rows.iter().any(|r| updated(*r)));
            if !fits {
                continue;
            }
            if !find.is_empty() {
                let mut all: String = rows.iter().map(|r| search_text(*r)).collect();
                all += &format!("{}\n{}", task.title(file), task.note(file)).to_lowercase();
                if !find.split_whitespace().all(|word| all.contains(word)) {
                    continue;
                }
            }
            out.push(Row {
                file: f as i32,
                page: task.page,
                marks: task.marks.clone(),
                task: Some(i),
            });
        }
    }
    out
}

/// "Text", or "3 markups" for a larger task.
fn task_kind(file: PlanRef<'_>, task: &Task) -> String {
    match task.marks[..] {
        [only] => kind_label(file.field(c"marks").at(only)).to_owned(),
        _ => count_text(task.marks.len(), "markup"),
    }
}

const HEADINGS: [&CStr; 9] = [
    c"No.",
    c"PDF",
    c"Page",
    c"Type",
    c"Comment",
    c"Status",
    c"Assigned To",
    c"Completed",
    c"Note",
];

fn printed_rows(list: PlanRef<'_>, slots: &[Slot]) -> json::Owned {
    let mut out = json::Owned::empty_array();
    for &(f, m) in slots {
        let file = list.field(c"files").at(f);
        let row = file.field(c"marks").at(m);
        let mut cells = json::Owned::empty_array();
        let mut edit = cells.edit();
        for cell in [
            cstring(&format!("{}", row.num(c"no"))),
            file.text(c"name").to_owned(),
            cstring(&page_name(file, page_index(row))),
            cstring(kind_label(row)),
            row.text(c"text").to_owned(),
            cstring(&status_text(row)),
            row.text(c"assignee").to_owned(),
            row.text(c"done").to_owned(),
            row.text(c"note").to_owned(),
        ] {
            edit.append_owned(json::Owned::text(&cell));
        }
        out.edit().append_owned(cells);
    }
    out
}

fn printed_tasks(list: PlanRef<'_>, groups: &[Vec<Task>], rows: &[Row]) -> json::Owned {
    let mut out = json::Owned::empty_array();
    for row in rows {
        let file = list.field(c"files").at(row.file);
        let task = row.task.and_then(|t| groups.get(row.file as usize)?.get(t));
        let Some(task) = task else { continue };
        let mut cells = json::Owned::empty_array();
        for cell in [
            task.no.to_string(),
            string(file.text(c"name")),
            page_name(file, task.page),
            task_kind(file, task),
            task.title(file),
            task.status_text(file),
            task.values(file, c"assignee").join(", "),
            task.values(file, c"done").join(", "),
            task.all_notes(file),
        ] {
            cells.edit().append_owned(json::Owned::text(&cstring(&cell)));
        }
        out.edit().append_owned(cells);
    }
    out
}

fn csv(drawing: PlanRef<'_>, list: PlanRef<'_>, slots: &[Slot]) -> Option<Vec<u8>> {
    let mut out = "\u{feff}".as_bytes().to_vec();
    out.extend_from_slice(b"PDF,Page,Page Name,No.,Type,Author,Date,Comment,Replies,Status,Assigned To,Completed,Note,Linked To,In Latest PDF,Task No.,Task,Task Note\r\n");
    let groups = all_tasks(list);
    let mut places = HashMap::new();
    for (f, tasks) in groups.iter().enumerate() {
        for task in tasks {
            places.extend(task.marks.iter().map(|&m| ((f as i32, m), task)));
        }
    }
    for &(f, m) in slots {
        let file = list.field(c"files").at(f);
        let row = file.field(c"marks").at(m);
        let page = file.field(c"pages").at(page_index(row) as i32);
        let place = places.get(&(f, m));
        let replies: Vec<_> = row
            .field(c"replies")
            .children()
            .map(|r| format!("{}: {}", string(r.text(c"author")), string(r.text(c"text"))))
            .collect();
        for (i, cell) in [
            file.text(c"name").to_owned(),
            cstring(&(page_index(row) + 1).to_string()),
            page.text(c"name").to_owned(),
            cstring(&format!("{}", row.num(c"no"))),
            cstring(kind_label(row)),
            row.text(c"author").to_owned(),
            row.text(c"date").to_owned(),
            row.text(c"text").to_owned(),
            cstring(&replies.join("\n")),
            cstring(Status::read(row).label()),
            row.text(c"assignee").to_owned(),
            row.text(c"done").to_owned(),
            row.text(c"note").to_owned(),
            cstring(&link_label(drawing, page).unwrap_or_default()),
            cstring(if row.flag(c"gone") { "No" } else { "Yes" }),
            cstring(&place.map_or(String::new(), |t| t.no.to_string())),
            cstring(&place.map_or(String::new(), |t| t.title(file))),
            cstring(&place.map_or(String::new(), |t| t.note(file))),
        ]
        .iter()
        .enumerate()
        {
            if i > 0 {
                out.push(b',');
            }
            csv_text(&mut out, cell).ok()?;
        }
        out.extend_from_slice(b"\r\n");
    }
    Some(out)
}

/// Record a new status. The completion date follows it.
fn set_status(mut row: PlanEdit<'_>, status: Status, today: &str) {
    if status == Status::Open {
        row.unset(c"status");
    } else {
        row.set_text(c"status", status.key());
    }
    if !status.closed() {
        row.unset(c"done");
    } else if row.view().text(c"done").is_empty() {
        row.set_text(c"done", &cstring(today));
    }
    row.unset(c"changed");
}

fn valid_date(date: &str) -> bool {
    let part = |r: std::ops::Range<usize>| date.get(r)?.parse::<u32>().ok();
    date.len() == 10
        && date.is_ascii()
        && date.as_bytes()[4] == b'-'
        && date.as_bytes()[7] == b'-'
        && part(0..4).is_some_and(|n| (1900..=2999).contains(&n))
        && part(5..7).is_some_and(|n| (1..=12).contains(&n))
        && part(8..10).is_some_and(|n| (1..=31).contains(&n))
}

/// Copy only what changed in the form to several markups, so their other
/// notes are kept.
fn apply_form(mut row: PlanEdit<'_>, before: PlanRef<'_>, after: PlanRef<'_>, only: bool, today: &str) {
    let changed = |key: &CStr| after.text(key) != before.text(key);
    let status = Status::read(after);
    if changed(c"status") || !only {
        set_status(row.reborrow(), status, today);
    }
    for (key, limit) in [(c"note", NOTE_LIMIT), (c"assignee", NAME_LIMIT)] {
        if changed(key) {
            let value = pdf_read::clean(&string(after.text(key)), limit);
            // A text without a value cannot be saved.
            if value.is_empty() {
                row.unset(key);
            } else {
                row.set_text(key, &cstring(&value));
            }
        }
    }
    let date = after.text(c"done");
    if changed(c"done") && status.closed() && !date.is_empty() {
        row.set_text(c"done", date);
    }
    row.unset(c"changed");
}

static ANCHORS: [DialogAnchor; 26] = {
    const fn at(id: i32, flags: i32) -> DialogAnchor {
        DialogAnchor { id, flags }
    }
    [
        at(12, GROW_X),
        at(13, GROW_X),
        at(14, GROW_X | GROW_Y),
        at(15, MOVE_X | GROW_Y),
        at(16, MOVE_X | MOVE_Y),
        at(17, GROW_X | MOVE_Y),
        at(18, GROW_X | MOVE_Y),
        at(27, MOVE_Y),
        at(28, MOVE_Y),
        at(20, MOVE_Y),
        at(21, MOVE_Y),
        at(23, MOVE_Y),
        at(24, MOVE_Y),
        at(25, MOVE_Y),
        at(26, MOVE_Y),
        at(29, MOVE_Y),
        at(30, MOVE_Y),
        at(35, MOVE_Y),
        at(36, MOVE_Y),
        at(37, MOVE_Y),
        at(38, MOVE_Y),
        at(39, MOVE_Y),
        at(1, MOVE_X | MOVE_Y),
        at(2, MOVE_X | MOVE_Y),
        at(31, MOVE_X),
        at(32, MOVE_X),
    ]
};

struct Manager {
    mark: PropertyMark,
    list: json::Owned,
    /// The tasks of each file, worked out again after every change.
    groups: Vec<Vec<Task>>,
    memory: Memory,
    rows: Vec<Row>,
    authors: Vec<String>,
    layout: DialogFrame,
    pictures: Pictures,
    /// The page on show: file and page number.
    page: Option<(i32, usize)>,
    camera: Camera,
    /// The task that the picture was last moved to.
    cropped: Option<Row>,
    go: Vec<CString>,
}

impl Manager {
    fn files(&self) -> PlanRef<'_> {
        self.list.view().field(c"files")
    }
    fn mark(&self, slot: Slot) -> PlanRef<'_> {
        self.files().at(slot.0).field(c"marks").at(slot.1)
    }
    fn position(&self) -> Option<usize> {
        let id = self.memory.mark.as_c_str();
        self.rows
            .iter()
            .position(|row| row.slots().any(|s| self.mark(s).id() == id))
    }
    fn selected(&self) -> Option<Row> {
        self.rows.get(self.position()?).cloned()
    }
    fn task(&self, row: &Row) -> Option<&Task> {
        self.groups.get(row.file as usize)?.get(row.task?)
    }
    fn closed(&self, row: &Row) -> bool {
        row.slots().all(|s| Status::read(self.mark(s)).closed())
    }
    /// Select a line of the list and show it.
    unsafe fn select(&mut self, w: DialogWindow<'_>, at: usize) {
        let Some(slot) = self.rows.get(at).and_then(|row| row.slots().next()) else {
            return;
        };
        self.memory.mark = self.mark(slot).id().to_owned();
        if let Some(report) = unsafe { ReportList::attach(w, 14) } {
            report.select(at as i32);
        }
        self.show_selection(w);
    }
    fn size(&self) -> Option<Point> {
        let (file, page) = self.page?;
        page_size(self.files().at(file).field(c"pages").at(page as i32))
    }

    /// Replace the stored list as one undo step.
    unsafe fn commit(&mut self, w: DialogWindow<'_>, name: &CStr, draft: json::Owned) -> bool {
        // The dialog's own controls take focus, but the drawing, floor and
        // selection must be the ones it opened with.
        if !unsafe { self.mark.current() } {
            unsafe { tell("The drawing changed. Open Redline Manager again.") };
            w.end_with(2);
            return false;
        }
        let Some(copy) = draft.view().duplicate() else {
            return false;
        };
        let before = app().doc.get();
        unsafe { PlanEdit::from_raw(plan()) }.replace(c"redlines", copy);
        app().action.set(fixed_text(name));
        unsafe { changed(true) };
        let after = app().doc.get();
        let saved = after.instance == before.instance
            && after.revision != before.revision
            && after.edit_error.is_null();
        let mark = unsafe { PropertyMark::capture() };
        let (true, Some(mark)) = (saved, mark) else {
            w.end_with(2);
            return false;
        };
        self.mark = mark;
        self.list = draft;
        self.groups = all_tasks(self.list.view());
        true
    }

    /// Change the PDFs of one or more rows and commit them together.
    unsafe fn edit_rows(
        &mut self,
        w: DialogWindow<'_>,
        name: &CStr,
        rows: &[Row],
        mut edit: impl FnMut(&mut PlanEdit<'_>, &Row, Option<&Task>),
    ) -> bool {
        let Some(mut draft) = self.list.view().duplicate() else {
            return false;
        };
        for row in rows {
            let mut file = draft.edit().into_field(c"files").into_at(row.file);
            edit(&mut file, row, self.task(row));
        }
        if let Err(message) = within_limits(draft.view()) {
            unsafe { tell(message) };
            return false;
        }
        unsafe { self.commit(w, name, draft) }
    }

    fn fill_filters(&mut self, w: DialogWindow<'_>) {
        let files = self.list.view().field(c"files");
        let mut names = vec![wide("All PDFs")];
        names.extend(files.children().map(|f| wide(&string(f.text(c"name")))));
        let file = files.id_index(&self.memory.file).filter(|_| !self.memory.file.is_empty());
        if file.is_none() {
            self.memory.file = CString::default();
            self.memory.page = -1;
        }
        let mut pages = vec![wide("All pages")];
        if let Some(file) = file {
            let file = files.at(file);
            let count = file.field(c"pages").count() as usize;
            pages.extend((0..count).map(|i| wide(&format!("Page {}", page_name(file, i)))));
            if self.memory.page >= count as i32 {
                self.memory.page = -1;
            }
        }
        w.combo(10, names.iter().map(Vec::as_slice), file.map_or(0, |i| i + 1));
        w.combo(11, pages.iter().map(Vec::as_slice), self.memory.page + 1);
        w.enable_child(11, pages.len() > 1);
        let mut authors = BTreeSet::new();
        for file in files.children() {
            if self.memory.file.is_empty() || file.id() == self.memory.file.as_c_str() {
                let marks = file.field(c"marks").children();
                authors.extend(marks.map(|m| string(m.text(c"author"))));
            }
        }
        authors.remove("");
        self.authors = authors.into_iter().take(AUTHOR_LIMIT).collect();
        let author = self.authors.iter().position(|a| *a == self.memory.author);
        if author.is_none() {
            self.memory.author.clear();
        }
        let names: Vec<_> = ["All authors"]
            .into_iter()
            .chain(self.authors.iter().map(String::as_str))
            .map(wide)
            .collect();
        w.combo(33, names.iter().map(Vec::as_slice), author.map_or(0, |i| i as i32 + 1));
        w.enable_child(33, !self.authors.is_empty());
    }

    /// Refill the list. If the selected line no longer passes the filter,
    /// the one that takes its place is selected.
    unsafe fn refill(&mut self, w: DialogWindow<'_>) {
        let before = self.position().unwrap_or(0);
        let list = self.list.view();
        self.rows = if self.memory.single {
            let slots = list_rows(list, &self.memory);
            let row = |(file, mark)| Row {
                file,
                page: page_index(list.field(c"files").at(file).field(c"marks").at(mark)),
                marks: vec![mark],
                task: None,
            };
            slots.into_iter().map(row).collect()
        } else {
            task_rows(list, &self.groups, &self.memory)
        };
        // SAFETY: resource 247 owns this standard list view.
        let Some(report) = (unsafe { ReportList::attach(w, 14) }) else {
            return;
        };
        let redraw = report.refill();
        for row in &self.rows {
            let file = self.files().at(row.file);
            let page = page_name(file, row.page);
            let name = string(file.text(c"name"));
            let cells = if let Some(task) = self.task(row) {
                [
                    task.no.to_string(),
                    name,
                    page,
                    task_kind(file, task),
                    task.values(file, c"author").join(", "),
                    task.title(file),
                    task.status_text(file),
                    task.values(file, c"assignee").join(", "),
                ]
            } else {
                let mark = file.field(c"marks").at(row.marks[0]);
                [
                    format!("{}", mark.num(c"no")),
                    name,
                    page,
                    kind_label(mark).to_owned(),
                    string(mark.text(c"author")),
                    string(mark.text(c"text")),
                    status_text(mark),
                    string(mark.text(c"assignee")),
                ]
            };
            let one_line = |s: String| -> String {
                s.replace(['\r', '\n', '\t'], " ").chars().take(200).collect()
            };
            let cells = cells.map(|s| wide(&one_line(s)));
            report.insert(cells.each_ref().map(Vec::as_slice), 0);
        }
        std::mem::drop(redraw);
        let at = self.position();
        let at = at.unwrap_or_else(|| before.min(self.rows.len().saturating_sub(1)));
        if self.position().is_none() {
            let slot = self.rows.get(at).and_then(|row| row.slots().next());
            self.memory.mark =
                slot.map_or_else(CString::default, |s| self.mark(s).id().to_owned());
        }
        if !self.rows.is_empty() {
            report.select(at as i32);
        }
        self.show_selection(w);
    }

    /// The part of the page that a line of the list covers.
    fn row_box(&self, row: &Row) -> Option<[Point; 2]> {
        let marks: Vec<_> = row.slots().filter_map(|s| read_mark(self.mark(s))).collect();
        (!marks.is_empty()).then(|| tasks::marks_box(marks.iter()))
    }

    fn move_picture(&mut self, w: DialogWindow<'_>, row: Option<&Row>, page: Option<(i32, usize)>) {
        let turned = page != self.page;
        if turned {
            self.page = page;
            if let Some(size) = self.size() {
                self.camera = Camera::fit(v(size[0], size[1]));
            }
        }
        let cropped = row.filter(|row| row.task.is_some()).cloned();
        if cropped.is_some() && (turned || cropped != self.cropped) {
            let area = row.and_then(|row| self.row_box(row));
            if let (Some(area), Some(size), Some(r)) = (area, self.size(), w.child_client(15)) {
                self.camera = Camera::around(area, v(size[0], size[1]), r);
            }
        } else if cropped.is_none() && !turned && self.camera.zoom > 1. {
            if let Some([a, b]) = row.and_then(|row| self.row_box(row)) {
                self.camera.center = v((a[0] + b[0]) / 2., (a[1] + b[1]) / 2.);
            }
        }
        self.cropped = cropped;
    }

    fn mark_lines(row: PlanRef<'_>, lines: &mut Vec<String>) {
        let mut head = format!("{} {}", kind_label(row), row.num(c"no"));
        for (lead, key) in [(" by ", c"author"), (", ", c"date")] {
            if !row.text(key).is_empty() {
                head += &format!("{lead}{}", string(row.text(key)));
            }
        }
        lines.push(head);
        for (lead, key) in [
            ("", c"text"),
            ("Note: ", c"note"),
            ("Assigned to: ", c"assignee"),
            ("Completed: ", c"done"),
        ] {
            if !row.text(key).is_empty() {
                lines.push(format!("{lead}{}", string(row.text(key))));
            }
        }
        for reply in row.field(c"replies").children().take(50) {
            lines.push(format!(
                "Reply from {}: {}",
                string(reply.text(c"author")),
                string(reply.text(c"text"))
            ));
        }
    }

    fn row_lines(&self, row: &Row) -> Vec<String> {
        let mut lines = vec![];
        let file = self.files().at(row.file);
        if let Some(task) = self.task(row).filter(|t| t.marks.len() > 1) {
            lines.push(format!("Task {}: {}", task.no, task.title(file)));
            lines.push(format!("Status: {}", task.status_text(file)));
            let note = task.note(file);
            if !note.is_empty() {
                lines.push(format!("Note: {note}"));
            }
            lines.push(String::new());
        } else if let Some(task) = self.task(row) {
            let title = task.title(file);
            if title != task.suggested_title(file) {
                lines.push(format!("Task {}: {title}", task.no));
            }
            let note = task.shared_note(file);
            if !note.is_empty() {
                lines.push(format!("Task note: {note}"));
            }
        }
        for slot in row.slots().take(100) {
            Self::mark_lines(self.mark(slot), &mut lines);
        }
        if row.marks.len() > 100 {
            lines.push(format!("And {} more markups", row.marks.len() - 100));
        }
        lines
    }

    fn show_selection(&mut self, w: DialogWindow<'_>) {
        let at = self.position();
        let selected = self.selected();
        let page = match &selected {
            Some(row) => Some((row.file, row.page)),
            // A chosen page can be linked before it has any markups.
            None => self
                .files()
                .id_index(&self.memory.file)
                .filter(|_| !self.memory.file.is_empty() && self.memory.page >= 0)
                .map(|f| (f, self.memory.page as usize)),
        };
        self.move_picture(w, selected.as_ref(), page);
        // SAFETY: the modal dialog keeps this plan open.
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        let mut lines = vec![];
        let mut found = true;
        if let Some((f, page)) = self.page {
            let file = self.files().at(f);
            let row = file.field(c"pages").at(page as i32);
            found = find_pdf(file).is_some();
            if let Some(row) = &selected {
                lines = self.row_lines(row);
            }
            lines.push(link_label(drawing, row).map_or(
                "This page is not linked yet. Use Link Page to choose its sheet or floor.".into(),
                |label| format!("Linked to {label}"),
            ));
            if !found {
                lines.push("The PDF was not found on this computer. Use Find PDF to show the page behind the markups.".into());
            }
        }
        let words = lines.join("\n").replace("\r\n", "\n").replace('\n', "\r\n");
        w.child_text(16, &wide(&words));
        w.child_text(
            31,
            &wide(&self.page.map_or(String::new(), |(f, page)| {
                let file = self.files().at(f);
                format!("{}, page {}", string(file.text(c"name")), page_name(file, page))
            })),
        );
        let files = || self.files().children();
        let line = if self.memory.single {
            let all = files().flat_map(|f| f.field(c"marks").children());
            progress(all.map(|r| (Status::read(r), r.flag(c"gone"))))
        } else {
            let all = files().zip(&self.groups);
            let all = all.flat_map(|(f, tasks)| tasks.iter().map(move |t| (t.status(f), t.gone(f))));
            progress(all)
        };
        w.child_text(17, &wide(&line));
        let closed = selected.as_ref().is_some_and(|row| self.closed(row));
        w.child_text(30, &wide(if closed { "Reopen" } else { "Mark &Done" }));
        let count = self.rows.len();
        w.child_text(39, &wide(&at.map_or(String::new(), |i| format!("{} of {count}", i + 1))));
        let task = selected.as_ref().and_then(|row| self.task(row));
        let near = |t: &&Task| task.is_some_and(|own| own.page == t.page);
        let same_page = selected.as_ref().and_then(|row| self.groups.get(row.file as usize));
        let same_page: Vec<_> = same_page.into_iter().flatten().filter(near).collect();
        for (id, on) in [
            (1, selected.is_some()),
            (21, selected.is_some()),
            (30, selected.is_some()),
            (23, self.page.is_some()),
            (24, self.files().count() > 0),
            (25, count > 0),
            (26, count > 0),
            (29, self.page.is_some() && !found),
            (35, same_page.len() > 1 || same_page.iter().any(|t| t.kept)),
            (36, task.is_some_and(|t| t.marks.len() > 1)),
            (37, at.is_some_and(|i| i > 0)),
            (38, at.is_some_and(|i| i + 1 < count)),
        ] {
            w.enable_child(id, on);
        }
        w.invalidate_child(15);
        if found && self.page.is_some() {
            w.restart_timer(PICTURE_TIMER, 250);
        }
    }

    /// The markups of the page on show. `task` makes those outside the
    /// selected task paler, instead of the finished ones.
    fn page_marks(&self, task: bool) -> Vec<Shown> {
        let Some((f, page)) = self.page else {
            return vec![];
        };
        let selected = self.selected();
        let task = task && selected.as_ref().is_some_and(|row| row.task.is_some());
        let marks = self.files().at(f).field(c"marks").children().enumerate();
        marks
            .filter(|(_, r)| page_index(*r) == page)
            .filter_map(|(i, r)| {
                let chosen = selected.as_ref().is_some_and(|row| row.marks.contains(&(i as i32)));
                if r.flag(c"gone") && !chosen {
                    return None;
                }
                Some(Shown {
                    no: r.num(c"no") as i32,
                    muted: if task { !chosen } else { Status::read(r).closed() },
                    focused: chosen && !task,
                    mark: read_mark(r)?,
                })
            })
            .collect()
    }

    fn paint(&self, dc: &mut SavedDc, r: tagRECT) {
        let (Some((f, page)), Some(size)) = (self.page, self.size()) else {
            dc.fill(r, 0xffffff);
            let ink = dc.gray_text();
            let words: Vec<u16> = "The PDF page and its markups appear here."
                .encode_utf16()
                .collect();
            dc.centered(r, ink, &words);
            return;
        };
        let key = (string(self.files().at(f).text(c"hash")), page);
        let raster = self.pictures.get(&key).and_then(Option::as_ref);
        let task = self.selected().filter(|row| row.task.is_some());
        let outline = task.and_then(|row| self.row_box(&row));
        paint_page(dc, r, self.camera, size, raster, &self.page_marks(true), outline);
    }

    /// Select the markup under the pointer, or move there while zoomed in.
    unsafe fn click(&mut self, w: DialogWindow<'_>) {
        let (Some((at, r)), Some(size)) = (cursor_in(w, 15), self.size()) else {
            return;
        };
        let k = self.camera.density(v(size[0], size[1]), r);
        let p = self.camera.from_view(at, k, r);
        let reach = f64::from(ui_px(6)) / k;
        let hit = self
            .rows
            .iter()
            .enumerate()
            .filter(|(_, row)| Some((row.file, row.page)) == self.page)
            .flat_map(|(i, row)| row.slots().map(move |s| (i, s)))
            .filter_map(|(i, s)| {
                let [a, b] = mark_box(&read_mark(self.mark(s))?);
                box_holds([a, b], p, reach).then(|| ((b[0] - a[0]) * (b[1] - a[1]), i))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, i)) = hit {
            unsafe { self.select(w, i) };
        } else if self.camera.zoom > 1. {
            self.camera.center = p;
            w.invalidate_child(15);
        }
    }

    unsafe fn import(&mut self, w: DialogWindow<'_>) {
        let paths = unsafe { choose_files("pdf", "PDF drawings (*.pdf)\0*.pdf\0") };
        if paths.is_empty() {
            return;
        }
        let Some(mut draft) = self.list.view().duplicate() else {
            return;
        };
        let today = local_calendar_date();
        let (mut results, mut problems, mut found) = (vec![], vec![], vec![]);
        let mut limited = false;
        for path in &paths {
            let path = PathBuf::from(OsString::from_wide(path.units()));
            let name = leaf(&path);
            let read = read_pdf(&path).and_then(|bytes| {
                let doc = pdf_read::read(&bytes).map_err(|e| e.message())?;
                Ok((bytes.len(), file_hash(&bytes), doc))
            });
            let (size, hash, doc) = match read {
                Ok(read) => read,
                Err(message) => {
                    problems.push(format!("{name}: {message}"));
                    continue;
                }
            };
            limited |= doc.limited;
            let source = Source {
                name: &name,
                size,
                hash: hash.clone(),
                doc: &doc,
            };
            let at = match find_file(draft.view(), &source) {
                Match::New => None,
                Match::Update(i) => Some(i),
                Match::SameName(i) => {
                    let question = format!(
                        "{name} has the same name as a listed PDF, but none of its markups match. Update the listed PDF?\n\nChoose No to add it as a separate PDF."
                    );
                    unsafe { ask(w.handle, &question) }.then_some(i)
                }
            };
            // A file that does not fit must leave the draft as it was.
            let Some(mut next) = draft.view().duplicate() else {
                return;
            };
            match store::import(next.edit(), &source, at, &today) {
                Ok(result) => {
                    draft = next;
                    results.push(result);
                    remember_path(&hash, &path);
                    found.push((hash, path));
                }
                Err(message) => problems.push(format!("{name}: {message}")),
            }
        }
        if let [first, ..] = &results[..] {
            // Offer the obvious sheets before saving, so that importing and
            // linking are undone together.
            let drawing = unsafe { PlanRef::from_raw(plan()) };
            let sheets = SheetInfo::all(drawing);
            let mut links = vec![];
            for result in &results {
                links.extend(suggestions(drawing, draft.view(), &result.file, &sheets));
            }
            if !links.is_empty() && unsafe { ask(w.handle, &link_question(&links, &sheets)) } {
                link_sheets(&mut draft, &links, &sheets);
            }
            self.memory = Memory {
                file: if results.len() == 1 {
                    first.file.clone()
                } else {
                    CString::default()
                },
                page: -1,
                single: self.memory.single,
                ..Memory::default()
            };
            w.child_text(13, &wide(""));
            w.select_combo(12, 0);
            if !unsafe { self.commit(w, c"Import Redlines", draft) } {
                return;
            }
            save_paths(&found);
            self.fill_filters(w);
            unsafe { self.refill(w) };
            let sum = |get: fn(&Imported) -> usize| results.iter().map(get).sum::<usize>();
            let mut line = format!(
                "Read {}: {}, {} changed, {} the same, {} no longer in the PDF.",
                count_text(results.len(), "PDF"),
                count_text(sum(|r| r.added), "new markup"),
                sum(|r| r.updated),
                sum(|r| r.same),
                sum(|r| r.removed)
            );
            if limited {
                line += " Some markups were left out because the file has too many.";
            }
            w.child_text(18, &wide(&line));
        }
        if !problems.is_empty() {
            problems.truncate(12);
            unsafe { tell(&problems.join("\n")) };
        }
    }

    unsafe fn toggle_done(&mut self, w: DialogWindow<'_>) {
        let Some(row) = self.selected() else {
            return;
        };
        let reopen = self.closed(&row);
        let today = local_calendar_date();
        let ok = unsafe {
            self.edit_rows(w, c"Update Redline Status", &[row], |file, row, task| {
                if let Some(task) = task {
                    tasks::describe_task(file, task, None, None);
                }
                let mut marks = file.field(c"marks");
                for &m in &row.marks {
                    let mark = marks.at(m);
                    if reopen {
                        set_status(mark, Status::Open, &today);
                    } else if !Status::read(mark.view()).closed() {
                        set_status(mark, Status::Done, &today);
                    }
                }
            })
        };
        if ok {
            unsafe { self.refill(w) };
        }
    }

    unsafe fn update_status(&mut self, w: DialogWindow<'_>) {
        let Some(selected) = self.selected() else {
            return;
        };
        let file = self.files().at(selected.file);
        let first = self.mark((selected.file, selected.marks[0]));
        let mut draft = json::Owned::empty_object();
        let mut mixed = false;
        if let Some(task) = self.task(&selected) {
            let status = task.common_status(file);
            mixed = status.is_none();
            draft.edit().set_text(c"title", &cstring(&task.title(file)));
            draft.edit().set_text(c"status", status.map_or(c"mixed", Status::key));
            draft.edit().set_text(c"note", &cstring(&task.note(file)));
            for key in [c"assignee", c"done"] {
                let values = task.values(file, key);
                let value = if let [only] = &values[..] { only } else { "" };
                draft.edit().set_text(key, &cstring(value));
            }
        } else {
            draft.edit().set_text(c"status", Status::read(first).key());
            for key in [c"note", c"assignee", c"done"] {
                draft.edit().set_text(key, first.text(key));
            }
        }
        draft.edit().set_text(c"scope", c"one");
        let single = selected.task.is_none();
        let page: Vec<Row> = self
            .rows
            .iter()
            .filter(|row| (row.file, row.page) == (selected.file, selected.page))
            .cloned()
            .collect();
        let (what, what_title) = if single { ("markup", "Markup") } else { ("task", "Task") };
        let scopes = cstring(&format!(
            "one=This {what}|page=Listed {what}s on this page ({})|all=All listed {what}s ({})",
            page.len(),
            self.rows.len()
        ));
        let Some(before) = draft.view().duplicate() else {
            return;
        };
        let mut statuses = String::from("open=Open|progress=In progress|done=Done|wontfix=Won't fix");
        if mixed {
            statuses.insert_str(0, "mixed=Different (leave as they are)|");
        }
        let statuses = cstring(&statuses);
        let title = if single { "Update Markup" } else { "Update Task" };
        loop {
            let tab = wide(what_title);
            let tab = tab.as_slice();
            let mut fields = InspectorFields::default();
            fields
                .add(tab, c"status", wide_str!("Status"), CHOICE)
                .options(&statuses);
            fields.add(tab, c"assignee", wide_str!("Assigned to"), LABEL);
            fields.add(tab, c"note", wide_str!("Note"), LABEL);
            fields.add(tab, c"done", wide_str!("Completed (YYYY-MM-DD)"), LABEL);
            fields
                .add(tab, c"scope", wide_str!("Apply to"), CHOICE)
                .options(&scopes);
            if !single {
                fields.add(tab, c"title", wide_str!("Title of this task"), LABEL);
            }
            let options = Inspector {
                owner: w.handle,
                ..Inspector::default()
            };
            if !unsafe { fields.edit_using(&wide(title), &mut draft, options) } {
                return;
            }
            let date = string(draft.view().text(c"done"));
            let date = date.trim();
            if date.is_empty() || valid_date(date) {
                draft.edit().set_text(c"done", &cstring(date));
                break;
            }
            unsafe { tell("Enter the completion date as year-month-day, such as 2026-03-15.") };
        }
        let after = draft.view();
        let rows = if after.is(c"scope", c"all") {
            self.rows.clone()
        } else if after.is(c"scope", c"page") {
            page
        } else {
            vec![selected.clone()]
        };
        let today = local_calendar_date();
        let changed = |key: &CStr| {
            (after.text(key) != before.view().text(key)).then(|| string(after.text(key)))
        };
        let (title, note) = (changed(c"title"), changed(c"note"));
        // The note of a task is stored once, not with each markup.
        let mut shared = before.view().duplicate().unwrap_or_else(json::Owned::empty_object);
        shared.edit().set_text(c"note", after.text(c"note"));
        let only = !single || rows.len() > 1;
        let ok = unsafe {
            self.edit_rows(w, c"Update Redline Status", &rows, |file, row, task| {
                if let Some(task) = task {
                    let title = title.as_deref().filter(|_| *row == selected);
                    tasks::describe_task(file, task, title, note.as_deref());
                }
                let before = if single { before.view() } else { shared.view() };
                let mut marks = file.field(c"marks");
                for &m in &row.marks {
                    apply_form(marks.at(m), before, after, only, &today);
                }
            })
        };
        if ok {
            unsafe { self.refill(w) };
            w.child_text(18, &wide(&format!("Updated {}.", count_text(rows.len(), what))));
        }
    }

    unsafe fn merge(&mut self, w: DialogWindow<'_>) {
        let Some(row) = self.selected() else {
            return;
        };
        let Some(task) = self.task(&row).cloned() else {
            return;
        };
        let file = self.files().at(row.file);
        let area = self.row_box(&row);
        let all = &self.groups[row.file as usize];
        let kept = all.iter().any(|t| t.page == task.page && t.kept);
        let mut others: Vec<(f64, &Task)> = all
            .iter()
            .filter(|t| t.page == task.page && t.marks != task.marks)
            .map(|t| {
                let marks: Vec<_> = t.rows(file).iter().filter_map(|r| read_mark(*r)).collect();
                let away = area.filter(|_| !marks.is_empty()).map(|[a, b]| {
                    let [c, d] = tasks::marks_box(marks.iter());
                    let gap = |i: usize| (a[i] - d[i]).max(c[i] - b[i]).max(0.);
                    gap(0).hypot(gap(1))
                });
                (away.unwrap_or(f64::MAX), t)
            })
            .collect();
        others.sort_by(|a, b| a.0.total_cmp(&b.0));
        let others: Vec<Task> = others.into_iter().map(|(_, t)| t.clone()).collect();
        let mut choices: Vec<_> = others
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let title = cstring(&format!("{}  {}", t.no, t.title(file)));
                let count = count_text(t.marks.len(), "markup");
                let hint = cstring(&format!("{count}, {}", t.status_text(file)));
                ListChoice::new(&title, &hint, i as i32 + 1, true)
            })
            .collect();
        if kept {
            choices.push(ListChoice::new(
                c"Use the suggested groups on this page again",
                c"Removes task titles and shared notes. Every markup keeps its status.",
                0,
                true,
            ));
        }
        if choices.is_empty() {
            return;
        }
        let prompt =
            ChoicePrompt::new(wide_str!("Merge Task With"), choices, 0, wide_str!("Merge"));
        let choice = unsafe { prompt.show(w.handle) };
        let (name, done) = if choice == 0 {
            (c"Suggest Redline Groups", "The suggested groups are back.")
        } else {
            (c"Merge Redline Tasks", "Tasks merged.")
        };
        let other = usize::try_from(choice - 1).ok().and_then(|i| others.get(i));
        if choice != 0 && other.is_none() {
            return;
        }
        let ok = unsafe {
            self.edit_rows(w, name, &[row], |file, _, _| match other {
                Some(other) => tasks::merge(file, &task, other),
                None => tasks::suggest_again(file, task.page),
            })
        };
        if ok {
            unsafe { self.refill(w) };
            w.child_text(18, &wide(done));
        }
    }

    unsafe fn split(&mut self, w: DialogWindow<'_>) {
        let (Some(row), Some(size)) = (self.selected(), self.size()) else {
            return;
        };
        if row.marks.len() < 2 || row.task.is_none() {
            return;
        }
        let Some(file) = self.files().at(row.file).duplicate() else {
            return;
        };
        let camera = self.camera;
        let state = Split {
            file,
            marks: row.marks.clone(),
            page: row.page,
            size,
            picked: vec![false; row.marks.len()],
            area: self.row_box(&row),
            camera,
            pictures: std::mem::take(&mut self.pictures),
        };
        // SAFETY: resource 320 belongs to this handler.
        let (ok, state) = unsafe { run_form(w.handle, 320, state, Split::message) };
        self.pictures = state.pictures;
        let picked = state.marks.iter().zip(&state.picked).filter(|(_, on)| **on);
        let leaving: Vec<i32> = picked.map(|(&m, _)| m).collect();
        if ok != 1 || leaving.is_empty() || leaving.len() == row.marks.len() {
            return;
        }
        let ok = unsafe {
            self.edit_rows(w, c"Split Redline Task", &[row], |file, _, task| {
                if let Some(task) = task {
                    tasks::split(file, task, &leaving);
                }
            })
        };
        if ok {
            unsafe { self.refill(w) };
            w.child_text(18, wide_str!("Task split."));
        }
    }

    /// True if the page on show has a link afterwards.
    unsafe fn link_page(&mut self, w: DialogWindow<'_>) -> bool {
        let (Some((f, page)), Some(size)) = (self.page, self.size()) else {
            return false;
        };
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        let sheets = SheetInfo::all(drawing);
        let floors: Vec<_> = drawing
            .field(c"levels")
            .children()
            .map(|l| (l.id().to_owned(), l.text(c"name").to_owned()))
            .collect();
        let file = self.files().at(f);
        let id = file.id().to_owned();
        let links = suggestions(drawing, self.list.view(), &id, &sheets);
        let current = target(drawing, file.field(c"pages").at(page as i32));
        let mut rows = vec![];
        if !links.is_empty() {
            let title = cstring(&format!("Match {} to sheets", count_text(links.len(), "page")));
            rows.push(ListChoice::new(
                &title,
                c"Uses sheet numbers and names, or the order of a full set.",
                0,
                true,
            ));
        }
        let mut selected = 0;
        let guess = links.iter().find(|l| l.1 == page).map(|l| l.2);
        for (i, sheet) in sheets.iter().enumerate() {
            if guess == Some(i)
                || matches!(&current, Some(Target::Sheet(id)) if *id == sheet.id)
            {
                selected = rows.len() as i32;
            }
            let label = cstring(&format!("Sheet {}", sheet.label()));
            let hint = c"The page is fitted to the paper.";
            rows.push(ListChoice::new(&label, hint, 1000 + i as i32, true));
        }
        for (i, (id, name)) in floors.iter().enumerate() {
            if matches!(&current, Some(Target::Floor(floor, _)) if floor == id) {
                selected = rows.len() as i32;
            }
            let label = cstring(&format!("{} plan...", string(name)));
            let hint = c"Mark two matching points to set the position and scale.";
            rows.push(ListChoice::new(&label, hint, 1_000_000 + i as i32, true));
        }
        if current.is_some() {
            rows.push(ListChoice::new(
                c"Remove the link",
                c"The markups stay in the list.",
                1,
                true,
            ));
        }
        if rows.is_empty() {
            unsafe { tell("Add a sheet or a floor to the plan first.") };
            return false;
        }
        let prompt = ChoicePrompt::new(wide_str!("Link PDF Page"), rows, selected, wide_str!("Choose"));
        let choice = unsafe { prompt.show(w.handle) };
        let Some(mut draft) = self.list.view().duplicate() else {
            return false;
        };
        let mut pages = draft.edit().into_field(c"files").into_at(f).into_field(c"pages");
        let mut row = pages.at(page as i32);
        match choice {
            0 => link_sheets(&mut draft, &links, &sheets),
            1 => row.unset(c"link"),
            1000..1_000_000 => {
                let Some(sheet) = sheets.get(choice as usize - 1000) else {
                    return false;
                };
                row.replace(c"link", sheet_link(&sheet.id));
            }
            1_000_000.. => {
                let Some((floor, _)) = floors.get(choice as usize - 1_000_000) else {
                    return false;
                };
                let Some(place) = (unsafe { self.align(w, f, page, size, floor) }) else {
                    return false;
                };
                row.replace(c"link", place.write(floor));
            }
            _ => return false,
        }
        if !unsafe { self.commit(w, c"Link Redline Page", draft) } {
            return false;
        }
        self.show_selection(w);
        w.child_text(18, wide_str!("Link saved."));
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        target(drawing, self.files().at(f).field(c"pages").at(page as i32)).is_some()
    }

    unsafe fn align(
        &mut self,
        w: DialogWindow<'_>,
        f: i32,
        page: usize,
        size: Point,
        floor: &CStr,
    ) -> Option<Place> {
        let Some(picture) = (unsafe { FloorPicture::new(floor) }) else {
            unsafe { tell("Draw something on that floor first, so its position can be matched.") };
            return None;
        };
        let marks = self.page_marks(false).into_iter().map(|shown| Shown {
            focused: false,
            ..shown
        });
        let state = Align {
            file: self.files().at(f).duplicate()?,
            page,
            size,
            marks: marks.collect(),
            pictures: std::mem::take(&mut self.pictures),
            cameras: [v(size[0], size[1]), picture.size].map(Camera::fit),
            floor: picture,
            paper: vec![],
            plan: vec![],
            active: 0,
        };
        // SAFETY: resource 248 belongs to this handler.
        let (ok, state) = unsafe { run_form(w.handle, 248, state, Align::message) };
        let place = state.result();
        self.pictures = state.pictures;
        if ok != 1 {
            return None;
        }
        place?.ok()
    }

    unsafe fn remove_file(&mut self, w: DialogWindow<'_>) {
        let files = self.files();
        let mut at = files.id_index(&self.memory.file).filter(|_| !self.memory.file.is_empty());
        if at.is_none() {
            at = self.page.map(|(f, _)| f).or((files.count() == 1).then_some(0));
        }
        let Some(at) = at else {
            unsafe { tell("Choose a PDF from the list first.") };
            return;
        };
        let file = files.at(at);
        let question = format!(
            "Remove {} and its {} from this plan? The PDF itself is not touched.",
            string(file.text(c"name")),
            count_text(file.field(c"marks").count() as usize, "markup")
        );
        if !unsafe { ask(w.handle, &question) } {
            return;
        }
        let Some(mut draft) = self.list.view().duplicate() else {
            return;
        };
        draft.edit().field(c"files").remove(at);
        if unsafe { self.commit(w, c"Remove Redline PDF", draft) } {
            self.page = None;
            self.rows.clear();
            self.fill_filters(w);
            unsafe { self.refill(w) };
            w.child_text(18, wide_str!("PDF removed from the list."));
        }
    }

    unsafe fn find(&mut self, w: DialogWindow<'_>) {
        let Some((f, _)) = self.page else {
            return;
        };
        let hash = string(self.files().at(f).text(c"hash"));
        let chosen = unsafe { choose_file(&[], false, "pdf", "PDF drawings (*.pdf)\0*.pdf\0") };
        let Some(path) = chosen else {
            return;
        };
        let path = PathBuf::from(OsString::from_wide(path.units()));
        match read_pdf(&path) {
            Ok(bytes) if file_hash(&bytes) == hash => {
                remember_path(&hash, &path);
                save_paths(&[(hash.clone(), path)]);
                self.pictures.ready.retain(|(key, _)| key.0 != hash);
                self.show_selection(w);
            }
            Ok(_) => unsafe {
                tell("This is a different version of the PDF. Use Import PDF to update the list from it.")
            },
            Err(message) => unsafe { tell(message) },
        }
    }

    unsafe fn export(&mut self, w: DialogWindow<'_>) {
        let extension: Vec<_> = ".csv".encode_utf16().collect();
        let current = DrawingPath::current(&app());
        let name = export_name(&current, c"", c"Corrections", &extension).unwrap_or_default();
        let filter = "Spreadsheet (*.csv)\0*.csv\0";
        let Some(target) = (unsafe { choose_file(name.units(), true, "csv", filter) }) else {
            return;
        };
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        let slots: Vec<_> = self.rows.iter().flat_map(Row::slots).collect();
        let saved = csv(drawing, self.list.view(), &slots).is_some_and(|bytes| {
            StagedFile::create(&target).is_some_and(|file| file.write_all(&bytes))
        });
        if saved {
            let line = format!("Exported {}.", count_text(slots.len(), "listed markup"));
            w.child_text(18, &wide(&line));
        } else {
            unsafe {
                tell("Could not save the correction list. Check that the file is not open and the folder is writable.")
            };
        }
    }

    unsafe fn print(&mut self, w: DialogWindow<'_>) {
        let lines = if self.memory.single {
            let slots: Vec<_> = self.rows.iter().flat_map(Row::slots).collect();
            printed_rows(self.list.view(), &slots)
        } else {
            printed_tasks(self.list.view(), &self.groups, &self.rows)
        };
        unsafe {
            crate::table::print_rows(
                w.handle,
                wide_str!("Correction List"),
                &HEADINGS,
                lines.view(),
                PlanRef::empty(),
            )
        };
    }

    unsafe fn go_to(&mut self, w: DialogWindow<'_>) {
        let (Some((f, page)), Some(row)) = (self.page, self.selected()) else {
            return;
        };
        let linked = {
            let drawing = unsafe { PlanRef::from_raw(plan()) };
            target(drawing, self.files().at(f).field(c"pages").at(page as i32)).is_some()
        };
        if linked || unsafe { self.link_page(w) } {
            self.go = row.slots().map(|s| self.mark(s).id().to_owned()).collect();
            w.end_with(1);
        }
    }

    /// # Safety
    /// Resource 247 dispatches its own messages to this handler.
    unsafe fn message(&mut self, w: DialogWindow<'_>, msg: u32, wp: u64, lp: i64) -> i64 {
        if !w.is_live() {
            return 0;
        }
        match msg {
            272 => {
                self.layout = unsafe { dialog_layout(w.handle, &ANCHORS) };
                // SAFETY: resource 247 owns this standard list view.
                let Some(report) = (unsafe { ReportList::attach(w, 14) }) else {
                    w.end_with(2);
                    return 0;
                };
                report.configure();
                report.single_selection(true);
                report.fixed_columns(
                    [
                        wide_str!("No."),
                        wide_str!("PDF"),
                        wide_str!("Page"),
                        wide_str!("Type"),
                        wide_str!("Author"),
                        wide_str!("Comment"),
                        wide_str!("Status"),
                        wide_str!("Assigned To"),
                    ],
                    [24, 66, 40, 44, 44, 110, 56, 50],
                    &[0],
                );
                w.edit_limit(13, 100);
                unsafe { w.edit_cue(13, wide_str!("Search comments")) };
                let filters = FILTERS.map(wide);
                w.child_text(13, &wide(&self.memory.search));
                w.combo(12, filters.iter().map(Vec::as_slice), self.memory.filter as i32);
                let views = ["Tasks", "Single markups"].map(wide);
                w.combo(34, views.iter().map(Vec::as_slice), i32::from(self.memory.single));
                w.check(27, !self.list.view().flag(c"hide"));
                w.check(28, self.list.view().flag(c"print"));
                self.fill_filters(w);
                unsafe { self.refill(w) };
                report.focus();
                0
            }
            5 | 36 => {
                let done = unsafe { resize_dialog(w.handle, self.layout, msg, wp, lp) };
                w.invalidate_child(15);
                i64::from(done)
            }
            43 if wp == 15 => {
                let Some(item) = (unsafe { w.draw_item(wp, lp) }) else {
                    return 0;
                };
                buffered(item.hDC, item.rcItem, |dc, r| self.paint(dc, r));
                1
            }
            78 => {
                // SAFETY: the notification belongs to this dialog's list.
                let list = unsafe { ReportList::attach(w, 14) };
                let Some((list, event)) =
                    list.and_then(|l| Some((l, unsafe { l.event(wp, lp) }?)))
                else {
                    return 0;
                };
                match event {
                    ReportEvent::Changed => {
                        let at = list.selected().map(|i| i as usize);
                        if let Some(at) = at.filter(|_| at != self.position()) {
                            let slot = self.rows.get(at).and_then(|row| row.slots().next());
                            if let Some(slot) = slot {
                                self.memory.mark = self.mark(slot).id().to_owned();
                                self.show_selection(w);
                            }
                        }
                    }
                    ReportEvent::Click { twice: true, .. } => unsafe { self.go_to(w) },
                    _ => {}
                }
                0
            }
            275 => {
                let page = self.page;
                let list = &self.list;
                let (changed, again) = picture_step(w, &mut self.pictures, || {
                    let (f, page) = page?;
                    let file = list.view().field(c"files").at(f);
                    Some(((string(file.text(c"hash")), page), file))
                });
                if changed {
                    w.invalidate_child(15);
                }
                if !again {
                    w.stop_timer(PICTURE_TIMER);
                }
                1
            }
            522 => {
                let (Some((at, r)), Some(size)) = (cursor_in(w, 15), self.size()) else {
                    return 0;
                };
                let size = v(size[0], size[1]);
                self.camera.zoom_at(at, size, r, wheel_factor(wp));
                w.invalidate_child(15);
                1
            }
            273 => unsafe { self.command(w, wp as u16, (wp >> 16) as u16) },
            _ => 0,
        }
    }

    unsafe fn command(&mut self, w: DialogWindow<'_>, id: u16, code: u16) -> i64 {
        match (id, code) {
            (2, _) => w.end_with(2),
            (1, _) => unsafe { self.go_to(w) },
            // The combo boxes and the search box narrow the list.
            (10, 1) => {
                let index = w.combo_index(10).unwrap_or(0);
                self.memory.file = self.files().at(index - 1).id().to_owned();
                self.memory.page = -1;
                self.fill_filters(w);
                unsafe { self.refill(w) };
            }
            (11, 1) => {
                self.memory.page = w.combo_index(11).unwrap_or(0) - 1;
                unsafe { self.refill(w) };
            }
            (12, 1) => {
                self.memory.filter = w.combo_index(12).unwrap_or(0) as usize;
                unsafe { self.refill(w) };
            }
            (13, 768) => {
                let mut buffer = [0; 128];
                let words = w.read_child(13, &mut buffer).unwrap_or_default();
                self.memory.search = String::from_utf16_lossy(words);
                unsafe { self.refill(w) };
            }
            (33, 1) => {
                let index = w.combo_index(33).unwrap_or(0);
                let author = usize::try_from(index - 1).ok().and_then(|i| self.authors.get(i));
                self.memory.author = author.cloned().unwrap_or_default();
                unsafe { self.refill(w) };
            }
            (34, 1) => {
                self.memory.single = w.combo_index(34) == Some(1);
                self.page = None;
                unsafe { self.refill(w) };
            }
            (15, 0) => unsafe { self.click(w) },
            (20, 0) => unsafe { self.import(w) },
            (21, 0) => unsafe { self.update_status(w) },
            (23, 0) => unsafe {
                self.link_page(w);
            },
            (24, 0) => unsafe { self.remove_file(w) },
            (25, 0) => unsafe { self.export(w) },
            (26, 0) => unsafe { self.print(w) },
            (29, 0) => unsafe { self.find(w) },
            (30, 0) => unsafe { self.toggle_done(w) },
            (35, 0) => unsafe { self.merge(w) },
            (36, 0) => unsafe { self.split(w) },
            (37 | 38, 0) => {
                let Some(at) = self.position() else {
                    return 1;
                };
                let next = if id == 37 { at.wrapping_sub(1) } else { at + 1 };
                unsafe { self.select(w, next) };
                // Keep the keyboard working when the button turns off.
                if !w.child_enabled(i32::from(id)) {
                    w.focus_child(14);
                }
            }
            (27 | 28, 0) => {
                let on = w.checked(i32::from(id));
                let (key, value) = if id == 27 {
                    (c"hide", !on)
                } else {
                    (c"print", on)
                };
                if let Some(mut draft) = self.list.view().duplicate() {
                    if value {
                        draft.edit().set_flag(key, true);
                    } else {
                        draft.edit().unset(key);
                    }
                    unsafe { self.commit(w, c"Show or Hide Redlines", draft) };
                }
            }
            _ => return 0,
        }
        1
    }
}

/// File row, page and suggested sheet, for pages without a link.
type Suggestion = (i32, usize, usize);

fn suggestions(
    drawing: PlanRef<'_>,
    list: PlanRef<'_>,
    file: &CStr,
    sheets: &[SheetInfo],
) -> Vec<Suggestion> {
    let files = list.field(c"files");
    let Some(at) = files.id_index(file) else {
        return vec![];
    };
    let file = files.at(at);
    let pages = file.field(c"pages");
    suggest(&file_pages(file), sheets)
        .into_iter()
        .enumerate()
        .filter_map(|(page, sheet)| Some((at, page, sheet?)))
        .filter(|&(_, page, _)| target(drawing, pages.at(page as i32)).is_none())
        .collect()
}

fn link_question(links: &[Suggestion], sheets: &[SheetInfo]) -> String {
    let mut words = format!(
        "{} to match sheets in this plan. Link them now?\n",
        if links.len() == 1 {
            "1 page seems".to_owned()
        } else {
            format!("{} pages seem", links.len())
        }
    );
    for (_, page, sheet) in links.iter().take(8) {
        words += &format!("\nPage {}: {}", page + 1, sheets[*sheet].label());
    }
    if links.len() > 8 {
        words += &format!("\nand {} more", links.len() - 8);
    }
    words
}

fn sheet_link(id: &CStr) -> json::Owned {
    let mut link = json::Owned::empty_object();
    link.edit().set_text(c"sheet", id);
    link
}

fn link_sheets(draft: &mut json::Owned, links: &[Suggestion], sheets: &[SheetInfo]) {
    for &(file, page, sheet) in links {
        let files = draft.edit().into_field(c"files");
        let pages = files.into_at(file).into_field(c"pages");
        pages
            .into_at(page as i32)
            .replace(c"link", sheet_link(&sheets[sheet].id));
    }
}

/// Whether a stored markup still needs work.
pub(crate) fn is_open(row: PlanRef<'_>) -> bool {
    !row.flag(c"gone") && !Status::read(row).closed()
}

/// Open the sheet or floor and center the markups, which share a page.
///
/// # Safety
/// Run on the editor thread with no borrow of the drawing.
pub(crate) unsafe fn visit(ids: Vec<CString>) -> bool {
    let found = {
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        let files = drawing.property(c"redlines.files");
        files.children().find_map(|file| {
            let rows = file.field(c"marks").children();
            let rows: Vec<_> = rows.filter(|r| ids.iter().any(|id| id.as_c_str() == r.id())).collect();
            let page = file.field(c"pages").at(page_index(*rows.first()?) as i32);
            let marks: Vec<_> = rows.iter().filter_map(|r| read_mark(*r)).collect();
            marks.first()?;
            let area = tasks::marks_box(marks.iter());
            Some((target(drawing, page)?, page_size(page)?, area))
        })
    };
    let Some((target, size, [a, b])) = found else {
        return false;
    };
    FOCUS.set(Some((ids, Instant::now())));
    match target {
        Target::Sheet(sheet) => {
            let frame = {
                let layout = unsafe { PlanRef::from_raw(plan()) }.field(c"layout");
                frame_of(layout, layout.field(c"sheets").find_id(&sheet))
            };
            let place = Place::on_paper(size, &frame);
            if unsafe { open_sheet_key(&sheet) } {
                unsafe { center_sheet(place.apply(a), place.apply(b)) };
            }
        }
        Target::Floor(floor, place) => {
            let corners = [a, [b[0], a[1]], b, [a[0], b[1]]].map(|p| place.apply(p));
            let lo = corners.iter().fold(corners[0], |m, p| v(m.x.min(p.x), m.y.min(p.y)));
            let hi = corners.iter().fold(corners[0], |m, p| v(m.x.max(p.x), m.y.max(p.y)));
            unsafe { show_area(&floor, lo, hi) };
        }
    }
    true
}

/// Open a floor plan and center an area of it.
///
/// # Safety
/// Run on the editor thread with no borrow of the drawing.
pub(crate) unsafe fn show_area(floor: &CStr, lo: V, hi: V) -> bool {
    unsafe { show_view(PLAN_VIEW) };
    // The view change can run other commands. Look the floor up again.
    let levels = unsafe { PlanRef::from_raw(plan()) }.field(c"levels");
    let Some(level) = levels.id_index(floor) else {
        return false;
    };
    if app().view.get() != PLAN_VIEW {
        return false;
    }
    if level != app().level.get() {
        unsafe { switch_editor_floor(level) };
    }
    unsafe { remember_zoom() };
    // Leave enough around a small markup to recognize the place.
    let span = v((hi.x - lo.x).max(120.), (hi.y - lo.y).max(120.));
    let scale = 0.5
        * (f64::from(app().width.get()) / span.x).min(f64::from(app().height.get()) / span.y);
    app().center.set(mul(add(lo, hi), 0.5));
    app().zoom.set(scale.clamp(0.002, 80.));
    unsafe {
        redraw();
        update_ui();
    }
    true
}

/// # Safety
/// Run as a desktop command on the editor thread, with a live drawing and
/// no outstanding borrows of it.
pub(crate) unsafe fn show() {
    if !on_editor_thread() || unsafe { plan() }.is_null() {
        return;
    }
    let Some(mark) = (unsafe { PropertyMark::capture() }) else {
        return;
    };
    let list = unsafe { PlanRef::from_raw(plan()) }.field(c"redlines").duplicate();
    let list = list.unwrap_or_else(json::Owned::empty_object);
    let manager = Manager {
        mark,
        groups: all_tasks(list.view()),
        list,
        memory: MEMORY.take(),
        rows: vec![],
        authors: vec![],
        layout: DialogFrame::default(),
        pictures: Pictures::default(),
        page: None,
        camera: Camera::fit(v(1., 1.)),
        cropped: None,
        go: vec![],
    };
    // SAFETY: the manager owns its data. Resource 247 matches the handler.
    let (_, manager) = unsafe { run_form(app().main.get(), 247, manager, Manager::message) };
    MEMORY.set(manager.memory);
    if !manager.go.is_empty() {
        unsafe { visit(manager.go) };
    }
}

#[cfg(test)]
#[path = "redline_tests.rs"]
mod tests;
