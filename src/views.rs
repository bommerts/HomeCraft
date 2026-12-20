use crate::*;
use std::{
    cell::{Cell, RefCell},
    ffi::{CStr, CString},
    rc::Rc,
};
// The plan owns slot zero. Visual order is independent of activation order.

impl TabOrder {
    fn len(&self) -> Option<usize> {
        usize::try_from(self.n)
            .ok()
            .filter(|&n| n <= self.order.len())
    }

    fn at(&self, index: usize) -> Option<i32> {
        self.order[..self.len()?]
            .get(index)
            .copied()
            .filter(|slot| (0..VIEW_LIMIT - VIEW_FIRST).contains(slot))
    }
    fn position(&self, slot: i32) -> Option<usize> {
        self.order[..self.len()?].iter().position(|&id| id == slot)
    }

    fn touch(&mut self, slot: i32) -> bool {
        let Some(n) = self.len() else {
            return false;
        };
        if !(0..VIEW_LIMIT - VIEW_FIRST).contains(&slot) {
            return false;
        }
        let pos = if let Some(i) = self.recent[..n].iter().position(|&id| id == slot) {
            i
        } else {
            let Some(dest) = self.order.get_mut(n) else {
                return false;
            };
            *dest = slot;
            self.n += 1;
            n
        };
        self.recent[..=pos].rotate_right(1);
        self.recent[0] = slot;
        true
    }

    fn forget(&mut self, slot: i32) -> bool {
        if slot == 0 {
            return false;
        }
        let Some(pos) = self.position(slot) else {
            return false;
        };
        let n = self.n as usize;
        let Some(recent) = self.recent[..n].iter().position(|&id| id == slot) else {
            return false;
        };
        self.order.copy_within(pos + 1..n, pos);
        self.recent.copy_within(recent + 1..n, recent);
        self.n -= 1;
        true
    }

    fn cycle(&self, step: i32) -> i32 {
        let Some(n) = self.len().filter(|&n| n > 0) else {
            return -1;
        };
        let Some(pos) = self.position(self.recent[0]) else {
            return self.order[0];
        };
        let next = (pos as i64 + i64::from(step)).rem_euclid(n as i64);
        self.order[next as usize]
    }

    fn reorder(&mut self, slot: i32, before: i32) -> bool {
        if slot == before {
            return false;
        }
        let Some(from) = self.position(slot) else {
            return false;
        };
        let to = self.position(before).unwrap_or(self.n as usize);
        if from < to {
            self.order[from..to].rotate_left(1);
        } else {
            self.order[to..=from].rotate_right(1);
        }
        true
    }
}

/// # Safety
/// A non-null pointer must give exclusive access to an initialized tab list.
#[no_mangle]
pub unsafe extern "C" fn tab_touch(tabs: *mut TabOrder, slot: i32) -> bool {
    unsafe { tabs.as_mut() }.is_some_and(|tabs| tabs.touch(slot))
}

/// # Safety
/// A non-null pointer must give exclusive access to an initialized tab list.
#[no_mangle]
pub unsafe extern "C" fn tab_forget(tabs: *mut TabOrder, slot: i32) -> bool {
    unsafe { tabs.as_mut() }.is_some_and(|tabs| tabs.forget(slot))
}

/// # Safety
/// A non-null pointer must refer to a readable tab list for this call.
#[no_mangle]
pub unsafe extern "C" fn tab_cycle(tabs: *const TabOrder, step: i32) -> i32 {
    unsafe { tabs.as_ref() }.map_or(-1, |tabs| tabs.cycle(step))
}

/// # Safety
/// A non-null pointer must give exclusive access to an initialized tab list.
#[no_mangle]
pub unsafe extern "C" fn tab_reorder(tabs: *mut TabOrder, slot: i32, before: i32) -> bool {
    unsafe { tabs.as_mut() }.is_some_and(|tabs| tabs.reorder(slot, before))
}

#[test]
fn malformed_tab_counts_do_not_change_storage() {
    for n in [-1, 33, i32::MAX] {
        let mut tabs = TabOrder {
            n,
            ..Default::default()
        };
        let original = tabs;
        assert!(!tabs.touch(1));
        assert!(!tabs.forget(1));
        assert!(!tabs.reorder(0, 1));
        assert_eq!(tabs.cycle(i32::MIN), -1);
        assert_eq!(tabs, original);
    }
}

#[test]
fn tab_order_is_independent_of_activation_history() {
    let mut tabs = TabOrder::default();
    for id in 0..32 {
        assert!(tabs.touch(id));
    }
    assert!(!tabs.touch(32));
    assert!(tabs.touch(2));
    let recent = tabs.recent;
    assert!(tabs.reorder(2, 0));
    assert_eq!(tabs.cycle(i32::MAX), 31);
    assert_eq!(tabs.cycle(i32::MIN), 2);
    assert_eq!(tabs.recent, recent);
    assert!(tabs.reorder(2, -1));
    assert_eq!(tabs.cycle(1), 0);
    assert!(!tabs.forget(0));
    assert!(tabs.forget(2));
    assert_eq!(tabs.recent[0], 31);
}

#[no_mangle]
pub extern "C" fn tile_cell(r: tagRECT, n: i32, i: i32, horizontal: bool) -> tagRECT {
    if n <= 1 || n > VIEW_LIMIT - VIEW_FIRST || i < 0 || i >= n {
        return r;
    }
    let major = if n <= 3 { n } else { (n + 1) / 2 };
    let minor = (n + major - 1) / major;
    let (cols, rows, col, row) = if horizontal {
        (minor, major, i % minor, i / minor)
    } else {
        (major, minor, i / minor, i % minor)
    };
    let x = if i == n - 1 && horizontal {
        cols
    } else {
        col + 1
    };
    let y = if i == n - 1 && !horizontal {
        rows
    } else {
        row + 1
    };
    // Even a full signed coordinate span times 32 fits in i64. Each
    // result lies between its endpoints, with the same integer rounding.
    let edge = |start: i32, end: i32, index: i32, total: i32| {
        let base = i64::from(start);
        (base + (i64::from(end) - base) * i64::from(index) / i64::from(total)) as i32
    };
    tagRECT {
        left: edge(r.left, r.right, col, cols),
        top: edge(r.top, r.bottom, row, rows),
        right: edge(r.left, r.right, x, cols),
        bottom: edge(r.top, r.bottom, y, rows),
    }
}

/// A read-only pose can be in use by a tile, camera export or prompt
/// while a nested callback closes its tab. Each reader owns a snapshot.
#[derive(Clone, Default)]
pub(crate) struct CameraPose(Option<Rc<crate::json::Owned>>);

impl CameraPose {
    fn same(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (Some(a), Some(b)) => Rc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        }
    }

    fn snapshot(source: PlanRef<'_>) -> Self {
        Self(source.duplicate().map(Rc::new))
    }

    pub(crate) fn view(&self) -> PlanRef<'_> {
        self.0
            .as_ref()
            .map_or_else(PlanRef::empty, |pose| pose.view())
    }

    // The source remains owned by this handle. Use only with native
    // readers that neither mutate the pose nor keep the pointer.
    pub(crate) fn as_ptr(&self) -> *mut Json {
        self.0
            .as_ref()
            .map_or(null_mut(), |pose| pose.as_ptr().cast_mut())
    }
}

#[derive(Clone)]
struct View {
    // Differentiate a closed tab from a later user of the same slot.
    identity: Rc<()>,
    pub kind: i32,
    pose: CameraPose,
    pub saved_stamp: u64,
    pub label: [u16; 180],
    pub still: *mut c_void,
    pub child: *mut c_void,
    pub editor: *mut c_void,
    pub head: *mut c_void,
    binding: Option<Rc<WorkspaceBinding>>,
    pub data: *mut c_void,
    pub dispose: Option<unsafe extern "C" fn(*mut c_void)>,
    pub minimum: tagSIZE,
    pub minimum_dpi: i32,
    pub wheel: [i32; 2],
    pub resizing: bool,
    pub moved: bool,
    pub walker: bool,
}
impl Default for View {
    fn default() -> Self {
        Self {
            identity: Rc::new(()),
            kind: Default::default(),
            pose: Default::default(),
            saved_stamp: Default::default(),
            label: [Default::default(); 180],
            still: Default::default(),
            child: Default::default(),
            editor: Default::default(),
            head: Default::default(),
            binding: None,
            data: Default::default(),
            dispose: Default::default(),
            minimum: Default::default(),
            minimum_dpi: Default::default(),
            wheel: [Default::default(); 2],
            resizing: Default::default(),
            moved: Default::default(),
            walker: Default::default(),
        }
    }
}

// Never lend a RefCell guard to a Windows callback. Native windows are
// disposed only from the detached entry in release_view. Copies retain
// camera data and the identity, never ownership of the native handles.
#[derive(Default)]
struct ViewSlot(RefCell<View>);

impl ViewSlot {
    fn get(&self) -> View {
        self.0.borrow().clone()
    }
    fn take(&self) -> View {
        self.0.take()
    }
    fn set(&self, view: View) {
        self.0.replace(view);
    }
    fn current(&self, view: &View) -> bool {
        Rc::ptr_eq(&self.0.borrow().identity, &view.identity)
    }
    fn update(&self, change: impl FnOnce(View) -> View) {
        let before = self.get();
        let identity = before.identity.clone();
        let result = change(before);
        if Rc::ptr_eq(&self.0.borrow().identity, &identity) {
            self.set(result);
        }
    }
    fn set_label(&self, view: &View, label: [u16; 180]) -> bool {
        if !self.current(view) {
            return false;
        }
        self.0.borrow_mut().label = label;
        true
    }
}

/// A slot becomes reusable as soon as a tab closes. A mouse gesture or
/// popup must keep the original view's identity through nested messages.
#[derive(Clone)]
struct TabTarget {
    slot: i32,
    identity: Rc<()>,
}
impl TabTarget {
    fn current(&self, book: &Windows) -> bool {
        book.tabs.get().position(self.slot).is_some()
            && book
                .slot(self.slot)
                .is_some_and(|slot| Rc::ptr_eq(&slot.0.borrow().identity, &self.identity))
    }
}

/// A modal view command belongs to one tab and one live 3D camera.
/// A view with the same slot and camera type may be a replacement.
pub(crate) struct ViewMark {
    active: Option<TabTarget>,
    live: Option<TabTarget>,
    mode: i32,
}

impl ViewMark {
    pub(crate) fn capture() -> Self {
        BOOK.with(|book| Self {
            active: book.target(view_active()),
            live: book.target(book.live.get()),
            mode: if editor_available() {
                app().view.get()
            } else {
                0
            },
        })
    }
    pub(crate) fn current(&self) -> bool {
        if !editor_available() || self.mode != app().view.get() {
            return false;
        }
        BOOK.with(|book| {
            let same = |original: &Option<TabTarget>, slot| match original {
                Some(target) => target.slot == slot && target.current(book),
                None => book.target(slot).is_none(),
            };
            same(&self.active, view_active()) && same(&self.live, book.live.get())
        })
    }
}

struct TabPress {
    target: TabTarget,
    closing: bool,
    start: tagPOINT,
    dragging: Cell<bool>,
}

struct TabHit {
    target: Option<TabTarget>,
    close: bool,
    after: bool,
}
impl TabHit {
    fn outside() -> Self {
        Self {
            target: None,
            close: false,
            after: false,
        }
    }
    fn slot(&self) -> i32 {
        self.target.as_ref().map_or(-1, |tab| tab.slot)
    }
    fn insertion(&self, book: &Windows, x: i32) -> Option<i32> {
        let tabs = book.tabs.get();
        let Some(target) = &self.target else {
            return if x < 0 { tabs.at(0) } else { Some(-1) };
        };
        if !target.current(book) {
            return None;
        }
        let index = tabs.position(target.slot)? + usize::from(self.after);
        Some(tabs.at(index).unwrap_or(-1))
    }
}

impl Windows {
    fn target(&self, slot: i32) -> Option<TabTarget> {
        self.tabs.get().position(slot)?;
        let identity = self.slot(slot)?.0.borrow().identity.clone();
        Some(TabTarget { slot, identity })
    }
    fn tab_at(&self, index: usize) -> Option<TabTarget> {
        self.target(self.tabs.get().at(index)?)
    }
    fn ordered_tabs(&self) -> Option<Vec<TabTarget>> {
        let tabs = self.tabs.get();
        tabs.order[..tabs.len()?]
            .iter()
            .map(|&slot| self.target(slot))
            .collect()
    }
    fn same_tabs(&self, original: &[TabTarget]) -> bool {
        let tabs = self.tabs.get();
        tabs.len() == Some(original.len())
            && original
                .iter()
                .enumerate()
                .all(|(i, target)| tabs.at(i) == Some(target.slot) && target.current(self))
    }
    fn next_gesture(&self) -> u64 {
        let id = self.gesture.get().wrapping_add(1);
        self.gesture.set(id);
        id
    }
    fn pressed(&self) -> Option<Rc<TabPress>> {
        self.press.borrow().clone()
    }
    fn owns_press(&self, press: &Rc<TabPress>) -> bool {
        self.press
            .borrow()
            .as_ref()
            .is_some_and(|current| Rc::ptr_eq(current, press))
    }
}

#[test]
fn a_closed_tab_cannot_transfer_a_press_or_insertion_point_to_its_replacement() {
    let book = Windows::default();
    let mut tabs = TabOrder::default();
    for slot in [0, 1, 2] {
        assert!(tabs.touch(slot));
    }
    book.tabs.set(tabs);
    let original = book.ordered_tabs().unwrap();
    let hit = TabHit {
        target: book.tab_at(1),
        after: true,
        close: false,
    };
    assert_eq!(hit.insertion(&book, 0), Some(2));
    assert_eq!(TabHit::outside().insertion(&book, -1), Some(0));
    assert_eq!(TabHit::outside().insertion(&book, 0), Some(-1));
    assert!(book.tab_at(usize::MAX).is_none());
    assert!(book.tab_at(3).is_none());
    book.slot(1).unwrap().take();
    assert!(!book.same_tabs(&original));
    assert_eq!(hit.insertion(&book, 0), None);
    let target = book.tab_at(1).unwrap();
    assert!(tabs.reorder(1, 0));
    book.tabs.set(tabs);
    assert!(target.current(&book));
    book.reset();
    assert!(!target.current(&book));
}

struct Windows {
    entries: Box<[ViewSlot]>,
    tabs: Cell<TabOrder>,
    tile: Cell<i32>,
    live: Cell<i32>,
    press: RefCell<Option<Rc<TabPress>>>,
    gesture: Cell<u64>,
    resetting: Cell<bool>,
    width: Cell<i32>,
    height: Cell<i32>,
    hot: Cell<i32>,
    drop: Cell<i32>,
    hot_close: Cell<bool>,
    after: Cell<bool>,
    placement: Cell<[i32; 32]>,
    arrangement: Cell<u64>,
    updating: Cell<bool>,
}
impl Default for Windows {
    fn default() -> Self {
        Self {
            entries: (VIEW_FIRST..VIEW_LIMIT)
                .map(|_| ViewSlot::default())
                .collect(),
            tabs: Cell::new(Default::default()),
            tile: Cell::new(Default::default()),
            live: Cell::new(Default::default()),
            press: RefCell::default(),
            gesture: Cell::new(0),
            resetting: Cell::new(false),
            width: Cell::new(Default::default()),
            height: Cell::new(Default::default()),
            hot: Cell::new(Default::default()),
            drop: Cell::new(Default::default()),
            hot_close: Cell::new(Default::default()),
            after: Cell::new(Default::default()),
            placement: Cell::new(Default::default()),
            arrangement: Cell::new(0),
            updating: Cell::new(Default::default()),
        }
    }
}
impl Windows {
    fn slot(&self, slot: i32) -> Option<&ViewSlot> {
        self.entries.get(usize::try_from(slot).ok()?)
    }
    fn snapshot(&self, slot: i32) -> Option<View> {
        self.slot(slot).map(ViewSlot::get)
    }
    fn choices(&self) -> Vec<(i32, View)> {
        let tabs = self.tabs.get();
        tabs.order[..tabs.len().unwrap_or(0)]
            .iter()
            .filter_map(|&slot| self.snapshot(slot).map(|view| (slot, view)))
            .collect()
    }

    fn reset(&self) {
        for slot in &self.entries {
            slot.take();
        }
        self.tabs.set(Default::default());
        self.tile.set(Default::default());
        self.live.set(Default::default());
        self.next_gesture();
        self.press.take();
        self.width.set(Default::default());
        self.height.set(Default::default());
        self.hot.set(Default::default());
        self.drop.set(Default::default());
        self.hot_close.set(Default::default());
        self.after.set(Default::default());
        self.placement.set(Default::default());
        self.updating.set(Default::default());
    }
}
thread_local! {
    static BOOK: Rc<Windows> = Rc::default();
}

const TYPE_NAMES: [&str; 8] = [
    "Floor Plan",
    "Perspective Full Overview",
    "Full Camera",
    "Framing",
    "Front Elevation",
    "Side Elevation",
    "Isometric",
    "Floor Overview",
];
fn camera_kind(kind: i32) -> bool {
    return kind > PLAN_VIEW && kind <= FLOOR_VIEW;
}

#[no_mangle]
pub extern "C" fn view_count() -> i32 {
    let book = BOOK.with(Rc::clone);
    return book.tabs.get().n;
}

#[no_mangle]
pub extern "C" fn view_active() -> i32 {
    let book = BOOK.with(Rc::clone);
    return if book.tabs.get().n != 0 {
        book.tabs.get().recent[0]
    } else {
        0
    };
}

fn current_index() -> i32 {
    let book = BOOK.with(Rc::clone);
    book.tabs
        .get()
        .position(view_active())
        .map_or(-1, |i| i as i32)
}

fn recent_3d() -> i32 {
    let book = BOOK.with(Rc::clone);
    let tabs = book.tabs.get();
    tabs.recent[..tabs.len().unwrap_or(0)]
        .iter()
        .copied()
        .find(|&slot| {
            book.snapshot(slot)
                .is_some_and(|view| camera_kind(view.kind))
        })
        .unwrap_or(-1)
}

#[no_mangle]
pub extern "C" fn view_has_3d() -> bool {
    recent_3d() > 0
}

pub(crate) fn recent_camera() -> CameraPose {
    let slot = recent_3d();
    BOOK.with(|book| {
        book.snapshot(slot)
            .map_or_else(CameraPose::default, |view| view.pose)
    })
}

/// The native host borrows the pose until its next view change.
#[no_mangle]
pub extern "C" fn recent_camera_pose() -> *mut Json {
    recent_camera().as_ptr()
}

#[no_mangle]
pub extern "C" fn view_live() -> i32 {
    let book = BOOK.with(Rc::clone);
    return book.live.get();
}

/* A full camera and the walk-through both store an eye position. Only
the walk-through owns movement keys, mouse capture and the floor map. */

#[no_mangle]
pub extern "C" fn walker_view() -> bool {
    if !editor_available() {
        return false;
    }
    let book = BOOK.with(Rc::clone);
    let live = book.live.get();
    app().view.get() == WALK_VIEW && (live < 1 || book.snapshot(live).is_some_and(|v| v.walker))
}

#[no_mangle]
pub extern "C" fn view_slot(camera: *mut Json) -> i32 {
    if camera.is_null() {
        return -1;
    }
    BOOK.with(|book| {
        book.entries
            .iter()
            .enumerate()
            .skip(1)
            .find(|(_, slot)| slot.get().pose.as_ptr() == camera)
            .map_or(-1, |(i, _)| i as i32)
    })
}

#[no_mangle]
pub unsafe extern "C" fn saved_camera_slot(key: *mut i8) -> i32 {
    if key.is_null() || !editor_available() {
        return -1;
    }
    // SAFETY: the native key is terminated and this scan does not dispatch.
    unsafe { saved_camera_index(CStr::from_ptr(key), PlanRef::from_raw(app().lens.get())) }
}

pub(crate) fn saved_camera_index(key: &CStr, lens: PlanRef<'_>) -> i32 {
    if key.is_empty() || !editor_available() {
        return -1;
    }
    let book = BOOK.with(Rc::clone);
    let tabs = book.tabs.get();
    for &slot in &tabs.order[..tabs.len().unwrap_or(0)] {
        let Some(view) = book.snapshot(slot) else {
            continue;
        };
        if !camera_kind(view.kind) {
            continue;
        }
        let pose = if slot == book.live.get() {
            lens
        } else {
            view.pose.view()
        };
        if pose.is(c"id", key) {
            return slot;
        }
    }
    -1
}

fn caption_units(name: &[u16]) -> &[u16] {
    name.split(|&unit| unit == 0).next().unwrap_or_default()
}

fn document_name(limit: usize) -> Vec<u16> {
    let editor = app();
    let field = editor.path.as_array_of_cells();
    let n = field
        .iter()
        .position(|c| c.get() == 0)
        .unwrap_or(field.len());
    if n == 0 {
        return "Untitled".encode_utf16().collect();
    }
    let start = field[..n]
        .iter()
        .rposition(|c| c.get() == 92)
        .map_or(0, |i| i + 1);
    let mut end = n.min(start.saturating_add(limit));
    if end < n && end > start && matches!(field[end - 1].get(), 0xd800..=0xdbff) {
        end -= 1;
    }
    field[start..end].iter().map(Cell::get).collect()
}

fn caption(view: &View, cam: PlanRef<'_>, cameras: PlanRef<'_>) -> Vec<u16> {
    let mut out: Vec<u16> = if view.walker {
        "Walkthrough".encode_utf16().collect()
    } else if !cam.text(c"view").is_empty() {
        windows_units(camera_name(cam)).collect()
    } else {
        let kind = match view.kind {
            SHEETS => "Layout",
            ESTIMATE => "Materials List",
            COST_MASTER => "Master List",
            PLAN_VIEW..=FLOOR_VIEW => TYPE_NAMES[(view.kind - PLAN_VIEW) as usize],
            _ => "View",
        };
        kind.encode_utf16().collect()
    };
    let mut name = view.label;
    if name[0] == 0 && !cam.is_null() {
        let saved = cameras.find_id(cam.id());
        let data = if !saved.is_null() { saved } else { cam };
        write_wide(&mut name, data.text(c"name"));
    }
    if name[0] != 0 {
        out.extend([58, 32]);
        out.extend_from_slice(caption_units(&name));
    }
    out
}

unsafe fn view_label(slot: i32) -> Vec<u16> {
    let book = BOOK.with(Rc::clone);
    let Some(view) = book.snapshot(slot) else {
        return Vec::new();
    };
    let cam = if slot == book.live.get() && !app().lens.get().is_null() {
        PlanRef::from_raw(app().lens.get())
    } else {
        view.pose.view()
    };
    caption(&view, cam, PlanRef::from_raw(plan()).field(c"cameras"))
}

pub unsafe fn desktop_title() -> Vec<u16> {
    let mut value = document_name(500);
    if dirty(app().doc.as_ptr()) {
        value.extend([32, 42]);
    }
    value.extend(" - [".encode_utf16());
    value.extend(view_label(view_active()));
    value.extend("] - Open Architect".encode_utf16());
    value.push(0);
    value
}

#[no_mangle]
pub unsafe extern "C" fn view_title(title: *mut u16) {
    if !title.is_null() {
        let value = desktop_title();
        crate::files::put_wide(title, 1024, caption_units(&value));
    }
}

unsafe fn remember_camera() {
    let book = BOOK.with(Rc::clone);
    let slot: i32 = book.live.get();
    let Some(entry) = book.slot(slot).filter(|_| slot > 0) else {
        return;
    };
    let previous = entry.get();
    if !camera_kind(previous.kind) || app().lens.get().is_null() {
        return;
    }
    let original = app().view.get();
    if original == PLAN_VIEW {
        app().view.set(app().tiled_view.get());
    }
    let Some(mut pose) = PlanRef::from_raw(app().lens.get()).duplicate() else {
        app().view.set(original);
        return;
    };
    unsafe { CapturedView::capture() }.write_to(pose.edit());
    if entry.current(&previous) {
        entry.update(|mut view| {
            view.pose = CameraPose(Some(Rc::new(pose)));
            view.moved = app().camera_moved.get();
            view.kind = app().view.get();
            view
        });
    }
    app().view.set(original);
}

fn place_tiles() {
    let book = BOOK.with(Rc::clone);
    book.placement.set(book.tabs.get().recent);
}

unsafe fn release_view(slot: i32) {
    let book = BOOK.with(Rc::clone);
    let Some(entry) = book.entries.get(slot as usize) else {
        return;
    };
    // Detach first. DestroyWindow and the editor-specific disposer may send
    // synchronous messages. A second close must not see the same handles.
    let _busy = EditorGuard::enter();
    let _updating = TemporaryCell::new(&book.updating, true);
    let view = entry.take();
    if slot > 0 {
        let key = std::ffi::CString::new(format!("tab{slot}")).expect("numeric tab ID");
        unset(app().render_tabs.get(), key.as_ptr().cast_mut());
    }
    for window in [view.still, view.head, view.child] {
        if !window.is_null() {
            DestroyWindow(window);
        }
    }
    if let Some(dispose) = view.dispose {
        dispose(view.data);
    }
}

unsafe fn window_caption(slot: i32, name: &mut [u16; 576]) {
    let mut caption = document_name(150);
    caption.extend([32, 91]);
    caption.extend(view_label(slot));
    caption.extend([93, 0]);
    if let Some(out) = name.get_mut(..caption.len()) {
        out.copy_from_slice(&caption);
    } else {
        name[0] = 0;
    }
}

fn tab_icon(slot: i32, view: &View) -> &'static std::ffi::CStr {
    if slot == 0 {
        c"view.plan"
    } else if view.kind == SHEETS {
        c"view.layout"
    } else if !view.editor.is_null() {
        c"window.side.estimate"
    } else if view.walker {
        c"view.walk"
    } else if !view.pose.view().id().is_empty() {
        c"camera.openView"
    } else {
        c"view.3d"
    }
}

struct TabCaption {
    active: bool,
    hot: bool,
    close_hover: bool,
    drop_after: Option<bool>,
    head: bool,
    closable: bool,
    name: [u16; 576],
    icon: Option<ActionIcon>,
}

impl TabCaption {
    fn draw(&self, dc: &mut gdi::SavedDc, mut r: tagRECT) {
        if !dc.clip(r) {
            return;
        }
        dc.transparent();
        let colors = ui_colors();
        let fill = if self.active {
            colors.active
        } else if self.hot {
            colors.hover
        } else {
            colors.inactive
        };
        dc.fill(r, fill);
        if self.active {
            dc.fill(
                tagRECT {
                    bottom: r.top.saturating_add(ui_px(2)),
                    ..r
                },
                colors.accent,
            );
        }
        if let Some(after) = self.drop_after {
            let mut line = r;
            if after {
                line.left = line.right.saturating_sub(ui_px(3));
            } else {
                line.right = line.left.saturating_add(ui_px(3));
            }
            dc.fill(line, colors.accent);
        }
        if let Some(icon) = &self.icon {
            let y = (i64::from(r.top) + i64::from(r.bottom) - i64::from(ui_px(16))) / 2;
            icon.draw(dc, r.left.saturating_add(ui_px(5)), y as i32);
        }
        r.left = r.left.saturating_add(ui_px(26));
        if self.head {
            r.right = r
                .right
                .saturating_sub(ui_px(if self.closable { 49 } else { 26 }));
        } else if self.closable {
            let close = tagRECT {
                left: r.right.saturating_sub(ui_px(21)),
                top: r.top.saturating_add(ui_px(2)),
                right: r.right.saturating_sub(ui_px(3)),
                bottom: r.bottom.saturating_sub(ui_px(2)),
            };
            if self.close_hover {
                dc.fill(close, colors.pressed);
            }
            let ink = if self.close_hover {
                colors.text
            } else {
                colors.muted
            };
            dc.label(
                close,
                ink,
                wide_str!("×"),
                gdi::LabelAlignment::Center,
                false,
            );
            r.right = close.left;
        }
        r.right = r.right.saturating_sub(ui_px(3));
        dc.label(r, colors.text, &self.name, gdi::LabelAlignment::Left, true);
    }
}

/// # Safety
/// The owner-draw or paint handler lends its DC on the editor thread
/// and keeps the desktop font live through the drawing operation.
unsafe fn draw_caption(dc: *mut c_void, r: tagRECT, slot: i32, head: bool) {
    let book = BOOK.with(Rc::clone);
    let Some(target) = book.target(slot) else {
        return;
    };
    let Some(view) = book.snapshot(slot) else {
        return;
    };
    let index = book.tabs.get().position(slot);
    let icon = unsafe { ActionIcon::load(tab_icon(slot, &view)) };
    if !target.current(&book)
        || book.tabs.get().position(slot) != index
        || (head && !book.snapshot(slot).is_some_and(|now| now.head == view.head))
    {
        return;
    }
    let mut name = [0; 576];
    unsafe { window_caption(slot, &mut name) };
    let hot = !head && slot == book.hot.get();
    let caption = TabCaption {
        active: view_active() == slot,
        hot,
        close_hover: hot && book.hot_close.get(),
        drop_after: (!head && slot == book.drop.get()).then(|| book.after.get()),
        head,
        closable: slot != 0,
        name,
        icon,
    };
    // SAFETY: no further message dispatch. A failed SaveDC leaves the
    // caller's selections and clip unchanged.
    let Some(mut saved) = (unsafe { gdi::SavedDc::save(dc) }) else {
        return;
    };
    unsafe {
        SelectObject(saved.dc(), app().font.get());
    }
    caption.draw(&mut saved, r);
}

/// # Safety
/// Windows lends the owner draw record and DC on the tab control thread.
#[no_mangle]
pub unsafe extern "C" fn draw_view_tab(d: *mut tagDRAWITEMSTRUCT) {
    let Some(item) = (unsafe { d.as_ref() }).copied() else {
        return;
    };
    if !on_editor_thread() {
        return;
    }
    let book = BOOK.with(Rc::clone);
    if let Some(slot) = book.tabs.get().at(item.itemID as usize) {
        unsafe {
            draw_caption(item.hDC, item.rcItem, slot, false);
        }
    }
}

/// # Safety
/// Lend a live notification on the UI thread. A tooltip request includes
/// a writable display structure for the duration of the call.
#[no_mangle]
pub unsafe extern "C" fn view_tip(n: *mut tagNMHDR) -> bool {
    if n.is_null() || !on_editor_thread() {
        return false;
    }
    let book = BOOK.with(Rc::clone);
    let h = app().tab.get();
    let (code, index, from) = unsafe { ((*n).code, (*n).idFrom as usize, (*n).hwndFrom) };
    if h.is_null() || code != (-530i32 as u32) {
        return false;
    }
    let Some(target) = book.tab_at(index) else {
        return false;
    };
    let tips = unsafe { SendMessageW(h, 4864 + 45, 0, 0) } as *mut c_void;
    if tips.is_null()
        || from != tips
        || h != app().tab.get()
        || !target.current(&book)
        || book.tabs.get().at(index) != Some(target.slot)
    {
        return false;
    }
    let slot = target.slot;
    let tip: *mut tagNMTTDISPINFOW = n as *mut tagNMTTDISPINFOW;
    if (book.hot_close.get() as i32) != 0 && book.hot.get() == slot {
        unsafe {
            (*tip).lpszText = wide_ptr!("Close View (Ctrl+W)");
        }
    } else {
        // The common control consumes this text after WM_NOTIFY returns.
        // Keep its storage stable until the next request on the same thread.
        thread_local! {static CAPTION: Box<[Cell<u16>]> = vec![Cell::new(0);34_000].into_boxed_slice();}
        let mut label: [u16; 576] = [0; 576];
        window_caption(slot, &mut label);
        let path = DrawingPath::current(&app());
        let unsaved;
        let text = if path.is_empty() {
            unsaved = "Untitled (not saved to a file)"
                .encode_utf16()
                .collect::<Vec<_>>();
            &unsaved[..]
        } else {
            path.units()
        };
        let caption = CAPTION.with(|buffer| {
            let units = caption_units(&label)
                .iter()
                .copied()
                .chain([10])
                .chain(text.iter().copied())
                .chain([0]);
            for (cell, unit) in buffer.iter().zip(units) {
                cell.set(unit);
            }
            buffer.as_ptr().cast::<u16>().cast_mut()
        });
        if h != app().tab.get()
            || !target.current(&book)
            || book.tabs.get().at(index) != Some(target.slot)
        {
            return false;
        }
        unsafe {
            (*tip).lpszText = caption;
        }
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn view_tabs_arrange(x: i32, y: i32, width: i32) {
    let book = BOOK.with(Rc::clone);
    let w: i32 = fmax(1.0f64, (width - ui_px(26)) as f64) as i32;
    let item: i32 = clamp(
        ((w - ui_px(6)) as f64) / fmax(1.0f64, book.tabs.get().n as f64),
        ui_px(150) as f64,
        ui_px(280) as f64,
    ) as i32;
    if book.width.get() != item || book.height.get() != ui_px(23) {
        book.width.set(item);
        book.height.set(ui_px(23));
        (SendMessageW(
            app().tab.get(),
            (4864 + 41) as u32,
            0u64,
            ((((((((item as u64) & 65535u64) as u16) as u32)
                | (((((book.height.get() as u64) & 65535u64) as u16) as u32) << 16))
                as i32) as u32) as i64),
        ) as u32);
    }
    MoveWindow(app().tab.get(), x, y, w, ui_px(27), 1);
    MoveWindow(
        app().view_list.get(),
        x + w + ui_px(1),
        y + ui_px(1),
        ui_px(24),
        ui_px(24),
        1,
    );
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TilePart {
    Heading,
    Preview,
}

impl TilePart {
    fn window(self, view: &View) -> *mut c_void {
        match self {
            Self::Heading => view.head,
            Self::Preview => view.still,
        }
    }

    fn set(self, view: &mut View, window: *mut c_void) {
        match self {
            Self::Heading => view.head = window,
            Self::Preview => view.still = window,
        }
    }

    fn procedure(self) -> SubclassProc {
        match self {
            Self::Heading => header_proc,
            Self::Preview => tile_proc,
        }
    }

    fn detach(self, book: &Windows, slot: i32, h: *mut c_void) {
        if let Some(entry) = book.slot(slot) {
            entry.update(|mut view| {
                if self.window(&view) == h {
                    self.set(&mut view, null_mut());
                }
                view
            });
        }
    }
}

#[test]
fn retiring_a_tile_detaches_only_its_current_window() {
    let book = Windows::default();
    let mut tabs = TabOrder::default();
    assert!(tabs.touch(1));
    book.tabs.set(tabs);
    let entry = book.slot(1).unwrap();
    let head = std::ptr::without_provenance_mut(1);
    let preview = std::ptr::without_provenance_mut(2);
    let install = |mut view: View| {
        view.head = head;
        view.still = preview;
        view
    };
    entry.update(install);
    let title = TileTarget::bind(&book, 1, TilePart::Heading, head).unwrap();
    let camera = TileTarget::bind(&book, 1, TilePart::Preview, preview).unwrap();
    TilePart::Preview.detach(&book, 1, head);
    assert!(camera.current(&book));
    TilePart::Heading.detach(&book, 1, head);
    assert!(!title.current(&book) && camera.current(&book));
    entry.take();
    entry.update(install);
    assert!(!title.current(&book) && !camera.current(&book));
}

struct TileTarget {
    owner: TabTarget,
    part: TilePart,
    window: *mut c_void,
}

impl TileTarget {
    fn bind(book: &Windows, slot: i32, part: TilePart, window: *mut c_void) -> Option<Self> {
        let target = Self {
            owner: book.target(slot)?,
            part,
            window,
        };
        target.current(book).then_some(target)
    }

    fn current(&self, book: &Windows) -> bool {
        !self.window.is_null()
            && self.owner.current(book)
            && book
                .snapshot(self.owner.slot)
                .is_some_and(|view| self.part.window(&view) == self.window)
    }

    unsafe fn paint(&self, book: &Windows, msg: u32, wp: u64) {
        let h = self.window;
        // SAFETY: only the registered child sends WM_PAINT or WM_PRINTCLIENT.
        // The guard ends painting on all exits, including a view replacement.
        let Some(paint) = (unsafe { PaintSession::begin(h, msg, wp) }) else {
            return;
        };
        if !self.current(book) {
            return;
        }
        let mut rect = tagRECT::default();
        if unsafe { GetClientRect(h, &mut rect) } == 0 {
            return;
        }
        let dc = paint.dc();
        match self.part {
            TilePart::Heading => unsafe { draw_caption(dc, rect, self.owner.slot, true) },
            TilePart::Preview => {
                let Some(view) = book.snapshot(self.owner.slot) else {
                    return;
                };
                // The snapshot retains the camera while rendering may reenter.
                let drawn = !view.pose.view().is_null()
                    && unsafe { paint_camera(dc, rect, view.pose.view()) };
                if !drawn && self.current(book) {
                    unsafe {
                        FillRect(dc, &mut rect, GetSysColorBrush(5));
                    }
                }
            }
        }
    }

    unsafe fn forward(&self, book: &Windows, msg: u32, wp: u64, lp: i64) {
        let slot = self.owner.slot;
        let mut point = tagPOINT::from_message(lp);
        // The mouse wheel already carries screen coordinates.
        if msg != 522 && unsafe { ClientToScreen(self.window, &mut point) } == 0 {
            return;
        }
        unsafe { change_view(slot) };
        let dest = app().gl.get();
        if dest.is_null() || !self.current(book) || book.live.get() != slot || view_active() != slot
        {
            return;
        }
        let local = if msg == 522 {
            lp
        } else {
            if unsafe { ScreenToClient(dest, &mut point) } == 0 {
                return;
            }
            point.message_bits()
        };
        // SAFETY: the same camera owns the active GL child. The forwarded
        // mouse messages contain only packed coordinates and button flags.
        unsafe {
            SendMessageW(dest, msg, wp, local);
        }
    }
}

/// # Safety
/// Installed only on the matching title or camera preview child. Windows
/// keeps its subclass frame alive during this synchronous dispatch.
unsafe fn tile_message(
    part: TilePart,
    h: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    sid: u64,
    slot: i32,
) -> i64 {
    let book = BOOK.with(Rc::clone);
    if msg == 130 {
        part.detach(&book, slot, h);
        unsafe {
            RemoveWindowSubclass(h, part.procedure(), sid);
        }
        return unsafe { DefSubclassProc(h, msg, wp, lp) };
    }
    let Some(target) = TileTarget::bind(&book, slot, part, h) else {
        return unsafe { DefSubclassProc(h, msg, wp, lp) };
    };
    match msg {
        20 => return 1,
        15 | 792 => unsafe { target.paint(&book, msg, wp) },
        513 | 515 | 519 | 516 | 522 if part == TilePart::Preview => unsafe {
            target.forward(&book, msg, wp, lp)
        },
        _ if part == TilePart::Preview => return unsafe { DefSubclassProc(h, msg, wp, lp) },
        513 | 515 => {
            unsafe { change_view(slot) };
            if msg == 515 && target.current(&book) && view_active() == slot {
                unsafe { tile_views(VIEW_TABS) };
            }
        }
        519 => unsafe { close_view(slot) },
        273 if (wp >> 16) as u16 == 0 => match wp as u16 {
            1 => {
                unsafe { change_view(slot) };
                if target.current(&book) && view_active() == slot {
                    unsafe { tile_views(VIEW_TABS) };
                }
            }
            2 => unsafe { close_view(slot) },
            _ => {}
        },
        123 => {
            let mut at = tagPOINT::from_message(lp);
            if at.x == -1 && at.y == -1 && unsafe { GetCursorPos(&mut at) } == 0 {
                return 0;
            }
            unsafe { view_popup(slot, at) };
        }
        _ => return unsafe { DefSubclassProc(h, msg, wp, lp) },
    }
    0
}

unsafe extern "C" fn header_proc(
    h: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    sid: u64,
    slot: u64,
) -> i64 {
    unsafe { tile_message(TilePart::Heading, h, msg, wp, lp, sid, slot as i32) }
}

unsafe extern "C" fn tile_proc(
    h: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    sid: u64,
    slot: u64,
) -> i64 {
    unsafe { tile_message(TilePart::Preview, h, msg, wp, lp, sid, slot as i32) }
}

struct ViewCell {
    target: TabTarget,
    bounds: tagRECT,
    shown: bool,
}

/// One layout pass. Moving a window can resize its parent, close a
/// workspace or run this routine again. An older pass must then stop.
struct TileLayout<'a> {
    book: &'a Windows,
    serial: u64,
    mode: i32,
    active: i32,
    live: i32,
    main: *mut c_void,
    canvas: *mut c_void,
    gl: *mut c_void,
    cells: Vec<ViewCell>,
}

impl<'a> TileLayout<'a> {
    fn begin(book: &'a Windows, area: tagRECT, gap: i32) -> Option<Self> {
        let serial = book.arrangement.get().wrapping_add(1);
        book.arrangement.set(serial);
        let tabs = book.tabs.get();
        let len = tabs.len().filter(|&n| n > 0)?;
        let mode = book.tile.get();
        let tiled = mode != VIEW_TABS && len > 1;
        let order = if tiled {
            book.placement.get()
        } else {
            tabs.recent
        };
        let visible = if tiled { len } else { 1 };
        let mut cells = Vec::with_capacity(len);
        let mut seen = [false; 32];
        for (i, &slot) in order.get(..len)?.iter().enumerate() {
            let target = book.target(slot)?;
            if std::mem::replace(seen.get_mut(slot as usize)?, true) {
                return None;
            }
            let mut bounds = tile_cell(area, visible as i32, i as i32, mode == VIEW_HORIZONTAL);
            if tiled {
                if bounds.right != area.right {
                    bounds.right = bounds.right.saturating_sub(gap);
                }
                if bounds.bottom != area.bottom {
                    bounds.bottom = bounds.bottom.saturating_sub(gap);
                }
            }
            cells.push(ViewCell {
                target,
                bounds,
                shown: i < visible,
            });
        }
        Some(Self {
            book,
            serial,
            mode,
            active: tabs.recent[0],
            live: book.live.get(),
            main: app().main.get(),
            canvas: app().canvas.get(),
            gl: app().gl.get(),
            cells,
        })
    }

    fn current(&self) -> bool {
        self.serial == self.book.arrangement.get()
            && self.mode == self.book.tile.get()
            && self.active == self.book.tabs.get().recent[0]
            && self.live == self.book.live.get()
            && self.main == app().main.get()
            && self.canvas == app().canvas.get()
            && self.gl == app().gl.get()
            && self.book.tabs.get().len() == Some(self.cells.len())
    }

    fn view(&self, target: &TabTarget) -> Option<View> {
        if !self.current() || !target.current(self.book) {
            return None;
        }
        self.book.snapshot(target.slot)
    }

    fn owns(&self, target: &TabTarget, part: TilePart, h: *mut c_void) -> bool {
        self.view(target)
            .is_some_and(|view| part.window(&view) == h)
    }

    unsafe fn create(&self, target: &TabTarget, part: TilePart) -> Option<*mut c_void> {
        if self.main.is_null() || !self.owns(target, part, null_mut()) {
            return None;
        }
        let mut style = 0x40000000 | 0x04000000 | 0x100;
        if part == TilePart::Heading {
            style |= 0x02000000;
        }
        // SAFETY: create a hidden STATIC child on the editor thread.
        // It is owned locally until the matching slot can adopt it.
        let h = unsafe {
            CreateWindowExW(
                0,
                wide_ptr!("STATIC"),
                wide_ptr!(""),
                style,
                0,
                0,
                1,
                1,
                self.main,
                null_mut(),
                app().instance.get(),
                null_mut(),
            )
        };
        if h.is_null() {
            return None;
        }
        if !self.owns(target, part, null_mut())
            || unsafe { SetWindowSubclass(h, part.procedure(), 1, target.slot as u64) } == 0
        {
            // Never destroy a replacement supplied by another layout.
            if unsafe { GetParent(h) } == self.main {
                unsafe {
                    DestroyWindow(h);
                }
            }
            return None;
        }
        // SetWindowSubclass installs the function without calling it.
        let entry = self.book.slot(target.slot)?;
        entry.update(|mut view| {
            part.set(&mut view, h);
            view
        });
        Some(h)
    }

    unsafe fn heading_controls(&self, target: &TabTarget, h: *mut c_void) -> bool {
        let live = || self.owns(target, TilePart::Heading, h);
        // SAFETY: the heading owns the tooltip window and buttons.
        // ToolInfo retains only static text. Revalidate after each message.
        let tips = unsafe {
            CreateWindowExW(
                0,
                wide_ptr!("tooltips_class32"),
                null_mut(),
                0x80000001,
                i32::MIN,
                i32::MIN,
                i32::MIN,
                i32::MIN,
                h,
                null_mut(),
                app().instance.get(),
                null_mut(),
            )
        };
        let buttons: [(&[u16], &[u16]); 2] = [
            (
                wide_str!("□"),
                wide_str!("Tab Windows (show only this view)"),
            ),
            (wide_str!("×"), wide_str!("Close View")),
        ];
        for (index, (label, tip)) in
            buttons
                .into_iter()
                .enumerate()
                .take(if target.slot == 0 { 1 } else { 2 })
        {
            if !live() {
                return false;
            }
            let id = index + 1;
            let button = unsafe {
                CreateWindowExW(
                    0,
                    wide_ptr!("BUTTON"),
                    label.as_ptr().cast_mut(),
                    0x50000000,
                    0,
                    0,
                    21,
                    21,
                    h,
                    std::ptr::without_provenance_mut(id),
                    app().instance.get(),
                    null_mut(),
                )
            };
            if !live() {
                return false;
            }
            if button.is_null() {
                continue;
            }
            unsafe {
                SendMessageW(button, 48, app().font.get() as u64, 0);
            }
            if !live() {
                return false;
            }
            if !tips.is_null()
                && unsafe { GetDlgItem(h, id as i32) } == button
                && unsafe { GetParent(tips) } == h
            {
                unsafe { control_tip(tips, h, button, tip.as_ptr().cast_mut()) };
            }
        }
        if !live() {
            return false;
        }
        unsafe { theme_apply(h) };
        live()
    }

    unsafe fn heading(&self, cell: &ViewCell) -> Option<tagRECT> {
        let mut bounds = cell.bounds;
        let target = &cell.target;
        let mut h = self.view(target)?.head;
        if self.mode == VIEW_TABS
            || self.cells.len() < 2
            || self.main.is_null()
            || bounds.bottom.saturating_sub(bounds.top) < ui_px(50)
        {
            if !h.is_null() {
                unsafe {
                    ShowWindow(h, 0);
                }
            }
            return Some(bounds);
        }
        if h.is_null() {
            let Some(heading) = (unsafe { self.create(target, TilePart::Heading) }) else {
                return self.view(target).map(|_| bounds);
            };
            h = heading;
            if !unsafe { self.heading_controls(target, h) } {
                return None;
            }
        }
        let width = bounds.right.saturating_sub(bounds.left).max(1);
        let height = ui_px(24);
        // SAFETY: validate the same heading before every child lookup,
        // show or invalidation. A nested pass owns the newer positions.
        unsafe {
            MoveWindow(h, bounds.left, bounds.top, width, height, 0);
        }
        for id in 1..=if target.slot == 0 { 1 } else { 2 } {
            if !self.owns(target, TilePart::Heading, h) {
                return None;
            }
            let button = unsafe { GetDlgItem(h, id) };
            let inset = if id == 1 && target.slot != 0 { 45 } else { 23 };
            if !button.is_null() {
                unsafe {
                    MoveWindow(
                        button,
                        width - ui_px(inset),
                        ui_px(1),
                        ui_px(21),
                        ui_px(21),
                        0,
                    );
                }
            }
        }
        if !self.owns(target, TilePart::Heading, h) {
            return None;
        }
        unsafe {
            ShowWindow(h, 8);
        }
        if !self.owns(target, TilePart::Heading, h) {
            return None;
        }
        unsafe {
            InvalidateRect(h, null_mut(), 0);
        }
        bounds.top = bounds.top.saturating_add(height);
        Some(bounds)
    }

    unsafe fn place(
        &self,
        cell: &ViewCell,
        rect: tagRECT,
        shown: bool,
        window: impl Fn(&View) -> *mut c_void,
    ) -> Option<()> {
        let h = window(&self.view(&cell.target)?);
        if h.is_null() {
            return Some(());
        }
        let current = || {
            self.view(&cell.target)
                .is_some_and(|view| window(&view) == h)
        };
        // SAFETY: the child is reselected from the current view. No
        // slot or document borrow is active when Windows dispatches.
        if shown {
            unsafe {
                MoveWindow(
                    h,
                    rect.left,
                    rect.top,
                    rect.right.saturating_sub(rect.left).max(1),
                    rect.bottom.saturating_sub(rect.top).max(1),
                    0,
                );
            }
            if !current() {
                return None;
            }
        }
        unsafe {
            ShowWindow(h, if shown { 8 } else { 0 });
        }
        if !current() {
            return None;
        }
        if shown {
            unsafe {
                InvalidateRect(h, null_mut(), 0);
            }
        }
        Some(())
    }

    unsafe fn arrange(&self) -> Option<()> {
        for cell in &self.cells {
            let slot = cell.target.slot;
            let bounds = unsafe { self.heading(cell) }?;
            let view = self.view(&cell.target)?;
            if slot == self.active {
                app()
                    .width
                    .set(bounds.right.saturating_sub(bounds.left).max(1));
                app()
                    .height
                    .set(bounds.bottom.saturating_sub(bounds.top).max(1));
                if slot == self.live && camera_kind(view.kind) {
                    unsafe { resize_overview() };
                }
            }
            if slot == 0 {
                unsafe { self.place(cell, bounds, cell.shown, |_| self.canvas) }?;
            } else if !view.child.is_null() {
                unsafe { self.place(cell, bounds, cell.shown, |v| v.child) }?;
            } else if slot == self.live {
                unsafe { self.place(cell, bounds, false, |v| v.still) }?;
                unsafe { self.place(cell, bounds, cell.shown, |_| self.gl) }?;
            } else {
                if cell.shown && view.still.is_null() && !self.main.is_null() {
                    unsafe { self.create(&cell.target, TilePart::Preview) }?;
                }
                unsafe { self.place(cell, bounds, cell.shown, |v| v.still) }?;
            }
        }
        if self.current() && self.live < 1 && !self.gl.is_null() {
            unsafe {
                ShowWindow(self.gl, 0);
            }
        }
        Some(())
    }
}

#[test]
fn tile_bounds_use_the_full_signed_coordinate_range() {
    let bounds = tagRECT {
        left: i32::MIN,
        top: i32::MIN,
        right: i32::MAX,
        bottom: i32::MAX,
    };
    let second = tile_cell(bounds, 2, 1, false);
    assert_eq!((second.left, second.right), (-1, i32::MAX));
    for horizontal in [false, true] {
        for count in 1..=32 {
            let mut area = 0u128;
            for index in 0..count {
                let r = tile_cell(bounds, count, index, horizontal);
                let width = i64::from(r.right) - i64::from(r.left);
                let height = i64::from(r.bottom) - i64::from(r.top);
                assert!(width > 0 && height > 0);
                area += width as u128 * height as u128;
            }
            assert_eq!(area, u128::from(u32::MAX).pow(2));
        }
    }
}

#[test]
fn nested_layout_supersedes_the_previous_pass_and_rejects_repeated_slots() {
    let book = Windows::default();
    let mut order = TabOrder::default();
    for slot in [0, 1, 2] {
        assert!(order.touch(slot));
    }
    book.tabs.set(order);
    book.tile.set(VIEW_HORIZONTAL);
    book.placement.set(order.recent);
    let area = tagRECT {
        right: 802,
        bottom: 600,
        ..Default::default()
    };
    let first = TileLayout::begin(&book, area, 2).unwrap();
    assert!(first.current());
    assert_eq!(first.cells[1].bounds.bottom, 398);
    assert_eq!(first.cells[2].bounds.bottom, 600);
    let next = TileLayout::begin(&book, area, 3).unwrap();
    assert!(!first.current() && next.current());
    let second = &next.cells[1].target;
    let slot = book.slot(second.slot).unwrap();
    slot.take();
    assert!(next.view(second).is_none());
    book.placement.set([1; 32]);
    assert!(TileLayout::begin(&book, area, 2).is_none());
    assert!(!next.current());
}

/// # Safety
/// Arrange a live desktop on the owning thread. Child windows are
/// supplied by the active view table and the editor.
#[no_mangle]
pub unsafe extern "C" fn view_arrange(r: tagRECT) {
    if !on_editor_thread() {
        return;
    }
    let book = BOOK.with(Rc::clone);
    if let Some(layout) = TileLayout::begin(&book, r, ui_px(2)) {
        let _ = unsafe { layout.arrange() };
    }
}

unsafe fn refresh_camera_tab(slot: i32, entry: &ViewSlot) {
    let book = BOOK.with(Rc::clone);
    let current = entry.get();
    let live = slot == book.live.get() && !app().lens.get().is_null();
    let pose = if live {
        PlanRef::from_raw(app().lens.get())
    } else {
        current.pose.view()
    };
    if !camera_kind(current.kind) || pose.id().is_empty() || app().printing.get() {
        return;
    }
    let saved = unsafe { PlanRef::from_raw(plan()) }
        .field(c"cameras")
        .find_id(pose.id());
    if !usable_camera(saved) {
        return;
    }
    let stamp = saved.stamp(0);
    if stamp == current.saved_stamp
        || if live {
            app().camera_moved.get()
        } else {
            current.moved
        }
    {
        return;
    }
    let next = CameraPose::snapshot(saved);
    let mut kind = current.kind;
    if live {
        let view = app().view.get();
        let level = app().level.get();
        if next
            .view()
            .duplicate()
            .is_some_and(|lens| unsafe { use_lens(lens) })
        {
            if !entry.current(&current) || slot != book.live.get() {
                return;
            }
            kind = app().view.get();
            app().tiled_view.set(kind);
        }
        if view == PLAN_VIEW {
            app().view.set(view);
        }
        app().level.set(level);
    }
    if entry.current(&current) {
        entry.update(|mut view| {
            view.saved_stamp = stamp;
            view.pose = next;
            view.kind = kind;
            view.moved = false;
            view
        });
    }
}

#[no_mangle]
pub unsafe extern "C" fn view_refresh() {
    if !on_editor_thread() {
        return;
    }
    let book = BOOK.with(Rc::clone);
    let Some(tabs) = book.ordered_tabs() else {
        return;
    };
    for target in tabs {
        if !target.current(&book) {
            continue;
        }
        let Some(entry) = book.slot(target.slot) else {
            continue;
        };
        if !book.updating.get() {
            refresh_camera_tab(target.slot, entry);
        }
        if !target.current(&book) {
            continue;
        }
        let view = entry.get();
        if !view.editor.is_null() {
            PostMessageW(view.editor, 32768 + 50, 0, 0);
        }
        if !view.still.is_null() && IsWindowVisible(view.still) != 0 {
            InvalidateRect(view.still, null_mut(), 0);
        }
    }
}

/// # Safety
/// The editor owns its tab window and all live view captions on this
/// thread. Any native request may reenter, including a caption lookup.
#[no_mangle]
pub unsafe extern "C" fn view_sync() {
    let book = BOOK.with(Rc::clone);
    if book.updating.get() || !on_editor_thread() {
        return;
    }
    let h = app().tab.get();
    let Some(strip) = (unsafe { TabStrip::bind(&book, h) }) else {
        return;
    };
    let Some(tabs) = book.ordered_tabs() else {
        return;
    };
    let _updating = TemporaryCell::new(&book.updating, true);
    let still_open = || strip.current() && book.same_tabs(&tabs);
    // SAFETY: TCM_GETITEMCOUNT has no output buffer. Check the result
    // before using it to address items in this bounded tab control.
    let count = unsafe { SendMessageW(h, 4864 + 4, 0, 0) };
    let Ok(old) = usize::try_from(count) else {
        return;
    };
    if old > book.entries.len() {
        return;
    }
    for i in (tabs.len()..old).rev() {
        if !still_open() {
            return;
        }
        if unsafe { SendMessageW(h, 4864 + 8, i as u64, 0) } == 0 {
            return;
        }
    }
    for (i, target) in tabs.iter().enumerate() {
        if !still_open() {
            return;
        }
        let slot = target.slot;
        let mut name = [0u16; 576];
        unsafe {
            window_caption(slot, &mut name);
        }
        if !still_open() {
            return;
        }
        if let Some(view) = book.snapshot(slot).filter(|v| !v.head.is_null()) {
            unsafe {
                InvalidateRect(view.head, null_mut(), 0);
            }
        }
        let mut prev = [0u16; 576];
        let mut item = tagTCITEMW {
            mask: 1 | 8,
            pszText: prev.as_mut_ptr(),
            cchTextMax: prev.len() as i32,
            ..Default::default()
        };
        if i < old {
            // SAFETY: the control can fill only the local caption buffer.
            let found = unsafe { SendMessageW(h, 4864 + 60, i as u64, &raw mut item as i64) };
            if !still_open() {
                return;
            }
            if found != 0
                && item.lParam == i64::from(slot)
                && caption_units(&name) == caption_units(&prev)
            {
                continue;
            }
        }
        // Rebuild the descriptor. No output pointer or mask from a
        // previous message may be used as an input to this write.
        let mut next = tagTCITEMW {
            mask: 1 | 8,
            pszText: name.as_mut_ptr(),
            cchTextMax: name.len() as i32,
            lParam: i64::from(slot),
            ..Default::default()
        };
        let message = if i < old { 4864 + 61 } else { 4864 + 62 };
        let result = unsafe { SendMessageW(h, message, i as u64, &raw mut next as i64) };
        if (i < old && result == 0) || (i >= old && result < 0) {
            return;
        }
    }
    if still_open() {
        unsafe {
            SendMessageW(h, 4864 + 12, current_index() as u64, 0);
        }
    }
}

unsafe fn finish_interaction() {
    preview_stop();
    solar_stop();
    vr_stop();
    walk_stop();
    section_reset();
    cancel_drag();
    nav_reset();
}

/// # Safety
/// Called on the desktop thread with the current drawing and scene.
/// A control notification may retire or replace any of the windows.
unsafe fn activate_tab(slot: i32) -> bool {
    if !on_editor_thread() {
        return false;
    }
    let book = BOOK.with(Rc::clone);
    let Some(entry) = book.slot(slot) else {
        return false;
    };
    let previous = entry.get();
    if previous.kind == 0 || book.updating.get() {
        return false;
    }
    let updating = TemporaryCell::new(&book.updating, true);
    if slot != view_active() {
        unsafe { finish_cost_edit() };
    }
    let reserved = || entry.current(&previous);
    if !reserved() {
        return false;
    }
    let old_level = app().level.get();
    unsafe { finish_interaction() };
    if !reserved() {
        return false;
    }
    if book.live.get() > 0 && slot != book.live.get() {
        unsafe { remember_camera() };
        if !reserved() {
            return false;
        }
    }
    if !book.activate(slot) {
        return false;
    }
    let view = entry.get();
    let active = || reserved() && view_active() == slot;
    if camera_kind(view.kind) {
        let needs_restore = book.live.get() != slot || app().lens.get().is_null();
        book.live.set(slot);
        app().view.set(view.kind);
        app().tiled_view.set(view.kind);
        if needs_restore {
            if !view
                .pose
                .view()
                .duplicate()
                .is_some_and(|camera| unsafe { use_lens(camera) })
            {
                unsafe { frame_view() };
            }
            if !active() {
                return false;
            }
            app().camera_moved.set(view.moved);
            app().view.set(view.kind);
            app().tiled_view.set(view.kind);
        }
        unsafe { nav_reset() };
    } else {
        app().view.set(PLAN_VIEW);
        if !app().tiled.get() {
            unsafe { recording_finish() };
            if !active() {
                return false;
            }
            book.live.set(-1);
            unsafe { clear_camera() };
        }
    }
    if !active() {
        return false;
    }
    app().rebuild.set(true);
    std::mem::drop(updating);

    // Layout, status refresh and focus all send synchronous messages.
    // The tab number can be reused before any one of them returns.
    let mark = ViewMark::capture();
    let current = || active() && mark.current();
    if old_level != app().level.get() {
        unsafe { select_one(null_mut()) };
        if !current() {
            return false;
        }
    }
    if old_level != app().level.get() || panel_visible(P_LAYERS) {
        unsafe { refresh() };
        if !current() {
            return false;
        }
    }
    unsafe { arrange_windows() };
    if !current() {
        return false;
    }
    unsafe { view_sync() };
    if !current() {
        return false;
    }
    unsafe { update_ui() };
    if !current() {
        return false;
    }
    if !app().main.get().is_null() {
        let view = entry.get();
        let focus = if !view.editor.is_null() {
            unsafe { GetDlgItem(view.editor, if view.kind == SHEETS { 25 } else { 10 }) }
        } else if slot == 0 {
            app().canvas.get()
        } else {
            app().gl.get()
        };
        if !current() {
            return false;
        }
        unsafe { SetFocus(focus) };
    }
    if current() {
        unsafe { redraw() };
    }
    current()
}

unsafe fn change_view(slot: i32) {
    unsafe { activate_tab(slot) };
}

/// # Safety
/// The editor owns the active drawing and view controls.
#[no_mangle]
pub unsafe extern "C" fn view_select(index: i32) {
    if !on_editor_thread() {
        return;
    }
    let book = BOOK.with(Rc::clone);
    if let Some(slot) = book.tabs.get().at(index as usize) {
        unsafe { change_view(slot) };
    }
}

/// # Safety
/// The editor owns the active drawing and view controls.
#[no_mangle]
pub unsafe extern "C" fn view_canvas(window: *mut c_void) {
    if !on_editor_thread() || window.is_null() {
        return;
    }
    let book = BOOK.with(Rc::clone);
    let live = book.live.get();
    if window == app().canvas.get() && view_active() != 0 {
        unsafe { change_view(0) };
    } else if window == app().gl.get() && live > 0 && view_active() != live {
        unsafe { change_view(live) };
    }
}

impl Windows {
    fn vacant_tab(&self) -> Option<(i32, &ViewSlot)> {
        let tabs = self.tabs.get();
        if self.updating.get() || !(1..tabs.order.len()).contains(&tabs.len()?) {
            return None;
        }
        self.entries
            .iter()
            .enumerate()
            .skip(1)
            .find(|(index, slot)| {
                slot.0.borrow().kind == 0 && tabs.position(*index as i32).is_none()
            })
            .map(|(index, slot)| (index as i32, slot))
    }

    // Commit placement only when activation is ready. A callback can
    // discard the entire tab list between reservation and this point.
    fn activate(&self, slot: i32) -> bool {
        let mut tabs = self.tabs.get();
        let Some(n) = tabs.len() else { return false };
        let opening = tabs.position(slot).is_none();
        if self.slot(slot).is_none() || !tabs.touch(slot) {
            return false;
        }
        if opening {
            let Some(place) = self.placement.as_array_of_cells().get(n) else {
                return false;
            };
            if tabs.len() != Some(n + 1) {
                return false;
            }
            place.set(slot);
        } else if tabs.len() != Some(n) {
            return false;
        }
        self.tabs.set(tabs);
        true
    }

    fn recent_match(
        &self,
        live: PlanRef<'_>,
        mut matches: impl FnMut(&View, PlanRef<'_>) -> bool,
    ) -> Option<i32> {
        let tabs = self.tabs.get();
        tabs.recent[..tabs.len()?].iter().copied().find(|&slot| {
            let Some(view) = self.snapshot(slot) else {
                return false;
            };
            if !camera_kind(view.kind) || tabs.position(slot).is_none() {
                return false;
            }
            let lens = if slot == self.live.get() {
                live
            } else {
                view.pose.view()
            };
            matches(&view, lens)
        })
    }

    fn matching_camera(
        &self,
        live: PlanRef<'_>,
        kind: i32,
        source: Option<PlanRef<'_>>,
        separate: bool,
    ) -> Option<i32> {
        self.recent_match(live, |view, lens| match source {
            Some(camera) => !camera.id().is_empty() && lens.id() == camera.id(),
            None => {
                !separate
                    && view.kind == kind
                    && if kind == WALK_VIEW {
                        view.walker
                    } else {
                        lens.id().is_empty()
                    }
            }
        })
    }
}

/// # Safety
/// The drawing and its view controls belong to the active editor.
/// An incoming camera is owned across every native notification.
pub(crate) unsafe fn open_view(kind: i32, camera: Option<json::Owned>, separate: bool) -> bool {
    if !on_editor_thread() {
        return false;
    }
    let book = BOOK.with(Rc::clone);
    if book.updating.get() || !book.tabs.get().len().is_some_and(|n| n > 0) {
        return false;
    }
    if kind == PLAN_VIEW {
        return unsafe { activate_tab(0) };
    }
    if !camera_kind(kind)
        || camera
            .as_ref()
            .is_some_and(|cam| !usable_camera(cam.view()))
    {
        return false;
    }
    let existing = book.matching_camera(
        unsafe { PlanRef::from_raw(app().lens.get()) },
        kind,
        camera.as_ref().map(|cam| cam.view()),
        separate,
    );
    if let Some(slot) = existing {
        return unsafe { activate_tab(slot) };
    }
    let Some((slot, entry)) = book.vacant_tab() else {
        if !app().main.get().is_null() {
            unsafe {
                notice(wide_ptr!(
                    "Close a view before opening another. Up to 32 can be open at once."
                ))
            };
        }
        return false;
    };
    let saved_stamp = camera.as_ref().map_or(0, |cam| {
        let view = cam.view();
        if view.id().is_empty() {
            0
        } else {
            view.stamp(0)
        }
    });
    let reserved = View {
        kind,
        walker: kind == WALK_VIEW && camera.is_none(),
        pose: CameraPose(camera.map(Rc::new)),
        saved_stamp,
        ..Default::default()
    };
    entry.set(reserved.clone());
    let ok = unsafe { activate_tab(slot) };
    if !ok && entry.current(&reserved) && book.tabs.get().position(slot).is_none() {
        // No windows have been mounted on this camera yet.
        entry.take();
    }
    ok
}

/// # Safety
/// Run on the desktop thread with its active drawing and tab controls.
pub unsafe fn show_desktop_view(view: i32) {
    unsafe { open_view(view, None, view != PLAN_VIEW && view != ORBIT_VIEW) };
}

/// # Safety
/// The desktop owns the active drawing. Copy the last saved camera
/// before selecting a tool or sending a message to the host.
pub unsafe fn restore_last_camera() {
    if !on_editor_thread() {
        return;
    }
    let cams = unsafe { PlanRef::from_raw(plan()) }.field(c"cameras");
    if let Some(camera) = cams.at(cams.count() - 1).duplicate() {
        if !unsafe { open_lens(camera) } {
            unsafe {
                notice(wide_ptr!(
                    "Cannot open this camera. Check its position and direction."
                ))
            };
        }
    }
}

/// # Safety
/// A camera pointer must remain readable until copied. The native
/// editor supplies the live drawing, scene and tab controls.
#[no_mangle]
pub unsafe extern "C" fn view_open(kind: i32, cam: *mut Json, separate: bool) -> bool {
    if !on_editor_thread() {
        return false;
    }
    let camera = if kind == PLAN_VIEW || cam.is_null() {
        None
    } else {
        if !camera_kind(kind) {
            return false;
        }
        let Some(snapshot) = unsafe { PlanRef::from_raw(cam) }.duplicate() else {
            return false;
        };
        Some(snapshot)
    };
    unsafe { open_view(kind, camera, separate) }
}

fn next_corner(view: i32, lens: PlanRef<'_>, step: i32) -> usize {
    if view == ISO_VIEW && lens.is(c"view", c"isometric") {
        (corner_index(lens) as i64 + i64::from(step)).rem_euclid(4) as usize
    } else {
        0
    }
}

/// # Safety
/// The live camera is exclusively editable on the editor thread.
/// Overview activation can dispatch a nested view change.
#[no_mangle]
pub unsafe extern "C" fn view_isometric(step: i32) {
    if !on_editor_thread() {
        return;
    }
    let book = BOOK.with(Rc::clone);
    let lens = unsafe { PlanRef::from_raw(app().lens.get()) };
    let corner = next_corner(app().view.get(), lens, step);
    let existing = book.recent_match(lens, |view, pose| {
        view.kind == ISO_VIEW
            && pose.is(c"view", c"isometric")
            && pose.id().is_empty()
            && corner_index(pose) == corner
    });
    if let Some(slot) = existing {
        unsafe { change_view(slot) };
        return;
    }
    if !unsafe { open_overview(ISO_VIEW, false) } || corner == 0 || app().view.get() != ISO_VIEW {
        return;
    }
    unsafe { PlanEdit::from_raw(app().lens.get()) }.set_number(c"iso", corner as f64);
    let current = ViewMark::capture();
    unsafe {
        fit_overview();
        if current.current() {
            nav_reset();
        }
        if current.current() {
            update_ui();
        }
        if current.current() {
            redraw();
        }
    }
}

fn save_camera_fields(mut target: PlanEdit<'_>, pose: PlanRef<'_>) {
    for key in [
        c"position",
        c"target",
        c"fov",
        c"fit",
        c"levelId",
        c"eyeHeight",
        c"kind",
        c"view",
    ] {
        target.copy_field(pose, key);
    }
}

/// # Safety
/// The editor owns its current camera and drawing. A prompt may delete
/// or edit the saved camera even when the same tab remains open.
unsafe fn close_camera(slot: i32) {
    let book = BOOK.with(Rc::clone);
    let Some(entry) = book.slot(slot) else {
        return;
    };
    let view = entry.get();
    let pose = view.pose.view();
    if app().main.get().is_null() || !view.moved || pose.id().is_empty() {
        return;
    }
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let camera = drawing.field(c"cameras").find_id(pose.id());
    let Some(owner) = DrawingRow::capture(drawing, c"cameras", camera.as_ptr().cast_mut()) else {
        return;
    };
    let mut title = unsafe { view_label(slot) };
    title.push(0);
    let answer = {
        let _busy = EditorGuard::enter();
        unsafe {
            native_prompt(
                app().main.get(),
                wide_ptr!(
                    "Save this camera's new position? Choose No to keep its original position."
                ),
                title.as_mut_ptr(),
                32 | 4,
            )
        }
    };
    let current = || entry.current(&view) && view.pose.same(&entry.get().pose);
    if !current() {
        return;
    }
    if answer == 6 {
        let Some(index) = owner.locate(unsafe { PlanRef::from_raw(plan()) }) else {
            return;
        };
        let target = unsafe { PlanEdit::from_raw(plan()) }
            .into_field(c"cameras")
            .into_at(index);
        save_camera_fields(target, pose);
        unsafe { changed(true) };
    }
    if current() {
        entry.update(|mut view| {
            view.moved = false;
            view
        });
        if book.live.get() == slot {
            app().camera_moved.set(false);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn views_finish() {
    if !on_editor_thread() {
        return;
    }
    let book = BOOK.with(Rc::clone);
    let Some(tabs) = book.ordered_tabs() else {
        return;
    };
    remember_camera();
    for target in tabs {
        if target.current(&book) {
            close_camera(target.slot);
        }
    }
}

unsafe fn close_view(slot: i32) {
    if !on_editor_thread() || slot <= 0 {
        return;
    }
    let book = BOOK.with(Rc::clone);
    if book.updating.get() || book.target(slot).is_none() {
        return;
    }
    let Some(entry) = book.slot(slot) else {
        return;
    };
    let view = entry.get();
    if view.kind == 0 {
        return;
    }
    let updating = TemporaryCell::new(&book.updating, true);
    let active: bool = slot == view_active();
    let live: bool = slot == book.live.get();
    if active {
        finish_cost_edit();
        if !entry.current(&view) {
            return;
        }
    }
    if live {
        remember_camera();
        if !entry.current(&view) {
            return;
        }
    }
    close_camera(slot);
    if !entry.current(&view) {
        return;
    }
    if live {
        finish_interaction();
        if !entry.current(&view) {
            return;
        }
        clear_camera();
        book.live.set(-1);
    }
    let Some(root) = book.target(0) else {
        return;
    };
    release_view(slot);
    if !root.current(&book) {
        return;
    }
    std::mem::drop(updating);
    book.tabs.update(|mut tabs| {
        tabs.forget(slot);
        tabs
    });
    if book.tabs.get().n == 1 {
        book.tile.set(VIEW_TABS);
    }
    place_tiles();
    app().tiled.set(book.tile.get() != VIEW_TABS);
    let next = view_active();
    let Some(next_view) = book.snapshot(next) else {
        return;
    };
    if live && app().tiled.get() && !camera_kind(next_view.kind) {
        let other: i32 = recent_3d();
        if other > 0 && !unsafe { activate_tab(other) } {
            return;
        }
    }
    if active || live {
        if book
            .slot(next)
            .is_some_and(|entry| entry.current(&next_view))
        {
            change_view(next);
        }
    } else {
        arrange_windows();
        view_sync();
        update_ui();
        redraw();
    }
}

/// Keep a tab identity as well as the camera ID. A notification can
/// close and reopen a camera in exactly the same tab slot.
pub(crate) struct SavedCameraTab(TabTarget);

impl SavedCameraTab {
    pub(crate) fn capture(key: &CStr, lens: PlanRef<'_>) -> Option<Self> {
        let slot = saved_camera_index(key, lens);
        (slot > 0)
            .then(|| BOOK.with(|book| book.target(slot)))
            .flatten()
            .map(Self)
    }

    /// # Safety
    /// The editor thread owns the current lens and may close a view.
    pub(crate) unsafe fn close(self, key: &CStr) {
        if BOOK.with(|book| self.0.current(book))
            && saved_camera_index(key, unsafe { PlanRef::from_raw(app().lens.get()) })
                == self.0.slot
        {
            unsafe { close_view(self.0.slot) }
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn close_saved_camera(key: *mut i8) {
    if !key.is_null() && editor_available() {
        let slot = unsafe { saved_camera_slot(key) };
        unsafe { close_view(slot) }
    }
}

/// # Safety
/// The editor owns all affected tabs. Opening an extra 3D view may
/// reenter, including replacing the document and its plan tab.
unsafe fn tile_views(mode: i32) {
    let book = BOOK.with(Rc::clone);
    let Some(active) = book.target(view_active()) else {
        return;
    };
    if mode != VIEW_TABS && view_count() < 2 && !unsafe { open_view(ORBIT_VIEW, None, true) } {
        return;
    }
    if !active.current(&book) {
        return;
    }
    let mode = if view_count() < 2 { VIEW_TABS } else { mode };
    book.tile.set(mode);
    app().tiled.set(mode != VIEW_TABS);
    if app().tiled.get() && book.live.get() < 1 {
        let slot = recent_3d();
        if slot > 0 && !unsafe { activate_tab(slot) } {
            return;
        }
    }
    if !active.current(&book) || book.tile.get() != mode {
        return;
    }
    if (active.slot != view_active() || !app().tiled.get()) && !unsafe { activate_tab(active.slot) }
    {
        return;
    }
    if book.tile.get() != mode {
        return;
    }
    place_tiles();
    let current =
        || active.current(&book) && active.slot == view_active() && book.tile.get() == mode;
    unsafe { arrange_windows() };
    if current() && !app().main.get().is_null() {
        unsafe { fit_plan() };
    }
    if current() {
        unsafe { update_ui() };
    }
    if current() {
        unsafe { redraw() };
    }
}

/// # Safety
/// The editor thread owns the inspector's parent and view controls.
unsafe fn rename_view(slot: i32) {
    let book = BOOK.with(Rc::clone);
    let Some(entry) = book.slot(slot) else {
        return;
    };
    let view = entry.get();
    if view.kind == 0 {
        return;
    }
    let Ok(initial) = CString::new(String::from_utf16_lossy(caption_units(&view.label))) else {
        return;
    };
    let mut data = json::Owned::empty_object();
    data.edit().set_text(c"name", &initial);
    let mut fields = InspectorFields::default();
    fields.add(wide_str!("General"), c"name", wide_str!("View name"), LABEL);
    fields
        .add(
            wide_str!("General"),
            c"_hint",
            wide_str!("Blank name"),
            READ_FIELD,
        )
        .options(c"Use the default title");
    if !unsafe { fields.edit(wide_str!("Rename View"), &mut data) }
        || entry.get().label != view.label
    {
        return;
    }
    let mut label = [0; 180];
    write_wide(&mut label, data.view().text(c"name"));
    if entry.set_label(&view, label) {
        unsafe { view_sync() };
        if entry.current(&view) {
            unsafe { update_ui() };
        }
    }
}

impl Windows {
    // Preserve the historical descending close order. Only tabs that
    // existed when the command began are eligible, even after a prompt.
    fn close_targets(&self, command: i32, active: i32) -> Vec<TabTarget> {
        let mut targets = self.ordered_tabs().unwrap_or_default();
        targets.retain(|tab| {
            tab.slot > 0
                && match command {
                    VIEW_CLOSE_OTHERS => tab.slot != active,
                    VIEW_CLOSE_3D => self
                        .snapshot(tab.slot)
                        .is_some_and(|view| camera_kind(view.kind)),
                    VIEW_CLOSE_ALL => true,
                    _ => false,
                }
        });
        targets.sort_by_key(|tab| std::cmp::Reverse(tab.slot));
        targets
    }

    fn previous(&self, command: i32) -> Option<i32> {
        let tabs = self.tabs.get();
        if tabs.len()? < 2 {
            return None;
        }
        let slot = match command {
            VIEW_SWAP => tabs.recent[1],
            VIEW_NEXT => tabs.cycle(1),
            VIEW_PREVIOUS => tabs.cycle(-1),
            _ => return None,
        };
        self.target(slot).map(|tab| tab.slot)
    }
}

/// # Safety
/// The owner and labels belong to this editor. The chooser holds copies
/// of its labels and can stay open across changes to the tab order.
unsafe fn choose_view(book: &Windows, popup: bool) {
    let Some(choices) = book.ordered_tabs() else {
        return;
    };
    let selected = if popup {
        let Some(menu) = ToolMenu::new() else {
            return;
        };
        for (i, target) in choices.iter().enumerate() {
            let mut name = [0; 576];
            let mut escaped = [0; 1152];
            unsafe { window_caption(target.slot, &mut name) };
            write_menu_label(&mut escaped, &name);
            menu.checked_command(
                VIEW_FIRST + i as i32,
                &escaped,
                true,
                target.slot == view_active(),
            );
        }
        let mut area = tagRECT::default();
        if unsafe { GetWindowRect(app().view_list.get(), &mut area) } == 0 {
            return;
        }
        let command = unsafe {
            menu.choose_at(
                app().main.get(),
                tagPOINT {
                    x: area.right,
                    y: area.bottom,
                },
                MenuPlacement::RightAligned,
            )
        };
        command.checked_sub(VIEW_FIRST).unwrap_or(-1)
    } else {
        let selected = current_index();
        let entries = choices
            .iter()
            .enumerate()
            .map(|(index, target)| {
                let label = unsafe { view_label(target.slot) };
                let text = CString::new(String::from_utf16_lossy(&label)).unwrap_or_default();
                let hint = if index as i32 == selected {
                    c"Active view."
                } else {
                    c"Switch to this view."
                };
                ListChoice::new(&text, hint, index as i32, true)
            })
            .collect();
        let prompt = ChoicePrompt::new(
            wide_str!("Windows"),
            entries,
            selected,
            wide_str!("Activate"),
        );
        unsafe { prompt.show(null_mut()) }
    };
    if let Some(target) = choices
        .get(selected as usize)
        .filter(|tab| tab.current(book))
    {
        unsafe { change_view(target.slot) };
    }
}

enum ProjectEntry {
    Page(i32),
    Estimate,
    Plan,
    Camera,
}

impl ProjectEntry {
    fn key(&self, drawing: PlanRef<'_>, lens: PlanRef<'_>) -> CString {
        let (prefix, row) = match self {
            Self::Page(index) => (
                c"layout/pages",
                drawing.field(c"layout").field(c"sheets").at(*index),
            ),
            Self::Estimate => {
                return CString::new(format!("cmd:{ESTIMATE}")).expect("numeric command")
            }
            Self::Plan => {
                return bounded_label(&[c"doc/planviews/", drawing.text(c"activeLayerSet")], 1023)
            }
            Self::Camera => {
                let folder = if lens.has(c"section") {
                    c"doc/sections"
                } else {
                    c"doc/cameras"
                };
                (folder, drawing.field(c"cameras").find_id(lens.id()))
            }
        };
        if row.is_null() {
            prefix.to_owned()
        } else {
            bounded_label(&[prefix, c"/", row.id()], 1023)
        }
    }
}

/// # Safety
/// The editor thread owns the active sheet list and project browser.
/// LB_GETCURSEL can close the tab or install another document.
unsafe fn reveal_view() {
    let editor = workspace_active();
    let entry = if !editor.is_null() && editor == workspace_find(SHEETS) {
        let mark = ViewMark::capture();
        let drawing = DrawingMark::capture();
        let item = unsafe { SendDlgItemMessageW(editor, 10, 392, 0, 0) };
        if !mark.current()
            || workspace_active() != editor
            || !drawing.is_some_and(|mark| mark.same_drawing())
        {
            return;
        }
        ProjectEntry::Page(
            i32::try_from(item)
                .ok()
                .and_then(|i| i.checked_sub(1))
                .unwrap_or(-1),
        )
    } else if !editor.is_null() {
        ProjectEntry::Estimate
    } else if app().view.get() == PLAN_VIEW {
        ProjectEntry::Plan
    } else {
        ProjectEntry::Camera
    };
    let key = entry.key(unsafe { PlanRef::from_raw(plan()) }, unsafe {
        PlanRef::from_raw(app().lens.get())
    });
    unsafe { reveal_panel(P_PROJECT, &key) };
}

/// # Safety
/// Commands dispatch to live editor windows and may pump nested messages.
#[no_mangle]
pub unsafe extern "C" fn view_command(cmd: i32) -> bool {
    if !on_editor_thread() {
        return false;
    }
    let book = BOOK.with(Rc::clone);
    if !book.tabs.get().len().is_some_and(|n| n > 0) {
        return false;
    }
    if (VIEW_FIRST..VIEW_LIMIT).contains(&cmd) {
        unsafe { view_select(cmd - VIEW_FIRST) };
        return true;
    }
    match cmd {
        ORBIT_VIEW => {
            unsafe { open_view(ORBIT_VIEW, None, true) };
        }
        WALK_VIEW => {
            if walker_view() {
                unsafe { close_view(view_active()) };
            } else {
                let mark = ViewMark::capture();
                if unsafe { switch_tool(SELECT_TOOL) } && mark.current() {
                    unsafe { open_view(WALK_VIEW, None, false) };
                }
            }
        }
        VIEW_SWAP | VIEW_NEXT | VIEW_PREVIOUS => {
            if let Some(slot) = book.previous(cmd) {
                unsafe { change_view(slot) };
            }
        }
        SPLIT_VIEW => {
            let tiled = app().tiled.get();
            if !tiled && recent_3d() < 1 {
                let Some(old) = book.target(view_active()) else {
                    return true;
                };
                if !unsafe { open_view(ORBIT_VIEW, None, true) }
                    || !old.current(&book)
                    || !unsafe { activate_tab(old.slot) }
                    || app().tiled.get()
                {
                    return true;
                }
            }
            unsafe { tile_views(if tiled { VIEW_TABS } else { VIEW_VERTICAL }) };
        }
        VIEW_TABS | VIEW_HORIZONTAL | VIEW_VERTICAL => unsafe { tile_views(cmd) },
        VIEW_TAB_PICKER | VIEW_MORE => unsafe { choose_view(&book, cmd == VIEW_TAB_PICKER) },
        VIEW_RENAME => unsafe { rename_view(view_active()) },
        VIEW_CLOSE => unsafe { close_view(view_active()) },
        VIEW_CLOSE_3D | VIEW_CLOSE_OTHERS | VIEW_CLOSE_ALL => {
            for target in book.close_targets(cmd, view_active()) {
                if target.current(&book) {
                    unsafe { close_view(target.slot) };
                }
            }
        }
        VIEW_PROJECT => unsafe { reveal_view() },
        _ => return false,
    }
    true
}

/// # Safety
/// Route keys only on the thread that owns the command and view controls.
#[no_mangle]
pub unsafe extern "C" fn view_shortcut(key: i32, ctrl: bool, shift: bool, alt: bool) -> bool {
    if !on_editor_thread() || alt_graph() {
        return false;
    }
    let cmd = unsafe { shortcut_command(key, ctrl, shift, alt) };
    (VIEW_SWAP..=VIEW_CLOSE_ALL).contains(&cmd) && unsafe { view_command(cmd) }
}

fn tiling_choices(tile: i32, tiled: bool) -> [(i32, &'static [u16], bool); 3] {
    [
        (VIEW_TABS, wide_str!("Tab Windows"), !tiled),
        (
            VIEW_HORIZONTAL,
            wide_str!("Tile Horizontally"),
            tile == VIEW_HORIZONTAL,
        ),
        (
            VIEW_VERTICAL,
            wide_str!("Tile Vertically\tShift+F6"),
            tile == VIEW_VERTICAL,
        ),
    ]
}

/// # Safety
/// The native owner supplies a live editable window menu on the editor
/// thread. The active camera and drawing are readable during caption lookup.
#[no_mangle]
pub unsafe extern "C" fn view_menu(m: *mut c_void, first: i32) {
    if !editor_available() || m.is_null() || first < 0 {
        return;
    }
    let book = BOOK.with(Rc::clone);
    let choices = book.choices();
    let active = current_index();
    let tiling = tiling_choices(book.tile.get(), app().tiled.get());
    let titles: Vec<_> = choices
        .iter()
        .take(8)
        .enumerate()
        .map(|(i, (slot, _))| {
            let mut title = [0; 784];
            title[..5].copy_from_slice(&[38, u16::from(b'1') + i as u16, 32, 32, 32]);
            let label = unsafe { view_label(*slot) };
            write_menu_label(&mut title[5..], &label);
            title
        })
        .collect();
    unsafe {
        MenuEntries::with_native(m, |menu| {
            if !menu.truncate(first) {
                return;
            }
            for id in VIEW_SWAP..=VIEW_PREVIOUS {
                menu.enable(id, choices.len() > 1);
            }
            for (id, _, checked) in tiling {
                menu.check(id, checked);
            }
            menu.separator();
            for (i, title) in titles.iter().enumerate() {
                menu.checked_command(VIEW_FIRST + i as i32, title, true, i as i32 == active);
            }
            menu.command(VIEW_MORE, wide_str!("More Windows..."), true);
        })
    };
}

unsafe fn view_popup(slot: i32, screen: tagPOINT) {
    let book = BOOK.with(Rc::clone);
    let Some(target) = book.target(slot) else {
        return;
    };
    let Some(menu) = ToolMenu::new() else {
        return;
    };
    let count = book.tabs.get().n;
    menu.command(VIEW_RENAME, wide_str!("Rename View..."), true);
    menu.command(VIEW_CLOSE, wide_str!("Close View\tCtrl+W"), slot != 0);
    menu.command(
        VIEW_CLOSE_OTHERS,
        wide_str!("Close All But This"),
        count > if slot != 0 { 2 } else { 1 },
    );
    menu.command(
        VIEW_CLOSE_3D,
        wide_str!("Close All 3D Views"),
        view_has_3d(),
    );
    menu.command(VIEW_CLOSE_ALL, wide_str!("Close All Views"), count > 1);
    menu.separator();
    for (id, label, checked) in tiling_choices(book.tile.get(), app().tiled.get()) {
        menu.checked_command(id, label, true, checked);
    }
    menu.separator();
    menu.command(VIEW_PROJECT, wide_str!("Show in Project Browser"), true);
    let cmd = unsafe { menu.choose(app().main.get(), screen) };
    if !target.current(&book) {
        return;
    }
    if cmd == VIEW_CLOSE {
        close_view(slot);
    } else if cmd == VIEW_RENAME {
        rename_view(slot);
    } else if cmd != 0 {
        if cmd == VIEW_PROJECT || cmd == VIEW_CLOSE_OTHERS {
            change_view(slot);
            if !target.current(&book) || slot != view_active() {
                return;
            }
        }
        view_command(cmd);
    }
}

/// One dispatch to the live editor tab control. The plan tab identifies
/// this group of windows even if Windows later recycles its handle.
struct TabStrip<'a> {
    book: &'a Windows,
    handle: *mut c_void,
    root: TabTarget,
}

impl<'a> TabStrip<'a> {
    /// # Safety
    /// The editor thread is dispatching to its own tab control. Its tab,
    /// rectangle and caption messages follow the common control ABI.
    unsafe fn bind(book: &'a Windows, h: *mut c_void) -> Option<Self> {
        if !on_editor_thread() || book.resetting.get() || h.is_null() || h != app().tab.get() {
            return None;
        }
        Some(Self {
            book,
            handle: h,
            root: book.target(0)?,
        })
    }
    fn current(&self) -> bool {
        !self.book.resetting.get() && self.handle == app().tab.get() && self.root.current(self.book)
    }
    fn unchanged(&self, id: u64) -> bool {
        self.current() && self.book.gesture.get() == id
    }
    fn captured(&self) -> bool {
        // SAFETY: GetCapture reads only this UI thread's capture.
        self.current() && unsafe { GetCapture() } == self.handle
    }
    fn release(&self) {
        if self.captured() {
            // SAFETY: release only this control's capture. It can cause
            // WM_CAPTURECHANGED and a new press before the call returns.
            unsafe {
                ReleaseCapture();
            }
        }
    }

    fn hit(&self, pt: tagPOINT) -> Option<TabHit> {
        if !self.current() {
            return None;
        }
        let id = self.book.gesture.get();
        let tabs = self.book.ordered_tabs()?;
        let mut hit = tagTCHITTESTINFO {
            pt,
            ..Default::default()
        };
        // SAFETY: the control fills the local hit record synchronously.
        let index = unsafe { SendMessageW(self.handle, 4864 + 13, 0, &raw mut hit as i64) };
        if !self.unchanged(id) || !self.book.same_tabs(&tabs) {
            return None;
        }
        if index == -1 {
            return Some(TabHit::outside());
        }
        let index = usize::try_from(index).ok()?;
        let target = tabs.get(index)?.clone();
        let mut rect = tagRECT::default();
        // SAFETY: this verified tab index and the writable rectangle stay
        // local to the synchronous TCM_GETITEMRECT request.
        let ok =
            unsafe { SendMessageW(self.handle, 4864 + 10, index as u64, &raw mut rect as i64) };
        if ok == 0 || !self.unchanged(id) || !self.book.same_tabs(&tabs) {
            return None;
        }
        let after = i64::from(pt.x) > (i64::from(rect.left) + i64::from(rect.right)) / 2;
        let close = target.slot != 0 && pt.x >= rect.right.saturating_sub(ui_px(22));
        Some(TabHit {
            target: Some(target),
            close,
            after,
        })
    }

    fn hover(&self, hit: &TabHit) {
        let book = self.book;
        let hot = hit.slot();
        let close = hit.close;
        let moving = book
            .pressed()
            .is_some_and(|p| p.dragging.get() && p.target.slot != hot && p.target.current(book));
        let dest = if moving { hot } else { -1 };
        let after = moving && hit.after;
        if hot == book.hot.get()
            && close == book.hot_close.get()
            && dest == book.drop.get()
            && book.after.get() == after
        {
            return;
        }
        let id = book.gesture.get();
        if hot >= 0 && book.hot.get() < 0 {
            let mut track = tagTRACKMOUSEEVENT {
                cbSize: size_of::<tagTRACKMOUSEEVENT>() as u32,
                dwFlags: 2,
                hwndTrack: self.handle,
                dwHoverTime: 0,
            };
            // SAFETY: the request belongs to the current control and is copied.
            unsafe {
                TrackMouseEvent(&mut track);
            }
        }
        if close != book.hot_close.get() && self.unchanged(id) {
            // SAFETY: obtain the control's current tooltip, then dismiss the
            // previous tip only while this strip still owns the gesture.
            let tip = unsafe { SendMessageW(self.handle, 4864 + 45, 0, 0) } as *mut c_void;
            if !tip.is_null() && self.unchanged(id) {
                unsafe {
                    SendMessageW(tip, 1024 + 28, 0, 0);
                }
            }
        }
        if !self.unchanged(id) || hit.target.as_ref().is_some_and(|tab| !tab.current(book)) {
            return;
        }
        book.hot.set(hot);
        book.hot_close.set(close);
        book.after.set(after);
        book.drop.set(dest);
        // SAFETY: invalidate this control without borrowing an update rectangle.
        unsafe {
            InvalidateRect(self.handle, null_mut(), 0);
        }
    }

    fn capture(&self, target: TabTarget, closing: bool, start: tagPOINT, id: u64) {
        if !self.unchanged(id) || !target.current(self.book) {
            return;
        }
        let press = Rc::new(TabPress {
            target,
            closing,
            start,
            dragging: Cell::new(false),
        });
        self.book.press.replace(Some(press.clone()));
        // SAFETY: only the editor's tab window on this thread can be captured.
        // The previous owner may react by closing the tab or starting a press.
        unsafe {
            SetCapture(self.handle);
        }
        if !self.book.owns_press(&press) {
            return;
        }
        if !self.captured() || !press.target.current(self.book) {
            self.book.press.take();
            self.release();
        }
    }

    fn moved(&self, pt: tagPOINT, buttons: u64) -> bool {
        let Some(hit) = self.hit(pt) else {
            return false;
        };
        let Some(press) = self.book.pressed() else {
            self.hover(&hit);
            return false;
        };
        if !press.target.current(self.book) {
            self.book.press.take();
            self.release();
            return false;
        }
        if press.closing || !self.captured() || buttons & 1 == 0 {
            self.hover(&hit);
            return false;
        }
        if pt.x.abs_diff(press.start.x) > ui_metric(68).max(0) as u32 {
            press.dragging.set(true);
        }
        self.hover(&hit);
        if press.dragging.get() && self.book.owns_press(&press) && self.captured() {
            SystemCursor::Horizontal.show();
            return true;
        }
        false
    }

    /// # Safety
    /// Called by the tab window while the editor can close or reorder views.
    unsafe fn button_up(&self, pt: tagPOINT) -> bool {
        let book = self.book;
        let id = book.next_gesture();
        let Some(press) = book.pressed() else {
            return false;
        };
        let hit = self.hit(pt);
        if !self.unchanged(id) || !book.owns_press(&press) {
            return true;
        }
        book.press.take();
        let captured = self.captured();
        let tabs = book.ordered_tabs();
        self.release();
        if !captured
            || !self.unchanged(id)
            || !press.target.current(book)
            || book.press.borrow().is_some()
        {
            return true;
        }
        let (Some(hit), Some(tabs)) = (hit, tabs) else {
            return true;
        };
        if !book.same_tabs(&tabs) {
            return true;
        }
        let slot = press.target.slot;
        if press.closing {
            if hit.close && hit.slot() == slot {
                unsafe {
                    close_view(slot);
                }
            }
            return true;
        }
        if !press.dragging.get() {
            return false;
        }
        let Some(before) = hit.insertion(book, pt.x) else {
            return true;
        };
        let mut order = book.tabs.get();
        order.reorder(slot, before);
        book.tabs.set(order);
        unsafe {
            view_sync();
        }
        if self.current() {
            unsafe {
                update_ui();
            }
        }
        true
    }
    fn cancel(&self, release: bool) {
        if self.book.press.take().is_some() || release {
            self.book.next_gesture();
        }
        let id = self.book.gesture.get();
        self.hover(&TabHit::outside());
        if release && self.unchanged(id) {
            self.release();
        }
    }
}

/// # Safety
/// Installed only on the editor's tab control. Windows supplies message
/// payloads and holds the subclass frame until this call returns.
unsafe extern "C" fn tab_proc(
    h: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    _sid: u64,
    _data: u64,
) -> i64 {
    let book = BOOK.with(Rc::clone);
    let Some(strip) = (unsafe { TabStrip::bind(&book, h) }) else {
        return unsafe { DefSubclassProc(h, msg, wp, lp) };
    };
    let mut pt = tagPOINT::from_message(lp);
    match msg {
        78 if unsafe { view_tip(lp as *mut tagNMHDR) } => return 0,
        512 if strip.moved(pt, wp) => return 0,
        675 => strip.hover(&TabHit::outside()),
        513 => {
            let id = book.next_gesture();
            book.press.take();
            let Some(hit) = strip.hit(pt) else { return 0 };
            if let Some(target) = hit.target {
                if hit.close {
                    strip.capture(target, true, pt, id);
                    return 0;
                }
                let result = unsafe { DefSubclassProc(h, msg, wp, lp) };
                if strip.unchanged(id) && !target.current(&book) {
                    strip.release();
                } else {
                    strip.capture(target, false, pt, id);
                }
                return result;
            }
        }
        514 if unsafe { strip.button_up(pt) } => return 0,
        533 if !strip.captured() => strip.cancel(false),
        31 => strip.cancel(true),
        130 => {
            strip.cancel(true);
        }
        519 | 515 => {
            if let Some(target) = strip.hit(pt).and_then(|hit| hit.target) {
                if msg == 519 {
                    unsafe {
                        close_view(target.slot);
                    }
                } else {
                    unsafe {
                        tile_views(if app().tiled.get() {
                            VIEW_TABS
                        } else {
                            VIEW_VERTICAL
                        });
                    }
                }
            }
            return 0;
        }
        123 => {
            let target = if pt.x == -1 && pt.y == -1 {
                let target = book.target(view_active());
                if unsafe { GetCursorPos(&mut pt) } == 0 {
                    return 0;
                }
                target
            } else {
                let mut client = pt;
                if unsafe { ScreenToClient(h, &mut client) } == 0 {
                    return 0;
                }
                strip.hit(client).and_then(|hit| hit.target)
            };
            if let Some(target) = target.filter(|target| strip.current() && target.current(&book)) {
                unsafe {
                    view_popup(target.slot, pt);
                }
            }
            return 0;
        }
        _ => {}
    }
    unsafe { DefSubclassProc(h, msg, wp, lp) }
}

/// # Safety
/// The host owns all registered windows, render buffers and workspace
/// disposers on this thread. DestroyWindow may run nested cleanup.
unsafe fn reset_views(book: &Windows) -> bool {
    if !on_editor_thread() || book.resetting.get() {
        return false;
    }
    let _reset = TemporaryCell::new(&book.resetting, true);
    let _busy = EditorGuard::enter();
    book.updating.set(true);
    let tab = app().tab.get();
    book.next_gesture();
    if book.press.take().is_some() && !tab.is_null() && unsafe { GetCapture() } == tab {
        // A replacement drawing must never inherit the old tab's capture.
        unsafe {
            ReleaseCapture();
        }
    }
    unsafe {
        section_reset();
    }
    for slot in 0..book.entries.len() {
        unsafe {
            release_view(slot as i32);
        }
    }
    book.reset();
    book.live.set(-1);
    book.drop.set(-1);
    book.hot.set(-1);
    app().tiled.set(false);
    app().tiled_view.set(0);
    true
}

/// # Safety
/// The editor owns the views and their registered native resources.
#[no_mangle]
pub unsafe extern "C" fn views_dispose() {
    let book = BOOK.with(Rc::clone);
    unsafe {
        reset_views(&book);
    }
}

/// # Safety
/// Same as views_dispose. The optional tab window belongs to this
/// editor and implements the Windows common control protocol.
#[no_mangle]
pub unsafe extern "C" fn views_init() {
    let book = BOOK.with(Rc::clone);
    if !unsafe { reset_views(&book) } {
        return;
    }
    book.entries[0].update(|mut v| {
        v.kind = PLAN_VIEW;
        v
    });
    book.tile.set(VIEW_TABS);
    book.tabs.update(|mut tabs| {
        tabs.touch(0);
        tabs
    });
    app().view.set(PLAN_VIEW);
    if !app().tab.get().is_null() {
        SetWindowSubclass(app().tab.get(), tab_proc, 2u64, 0u64);
        let tip: *mut c_void =
            SendMessageW(app().tab.get(), (4864 + 45) as u32, 0u64, 0i64) as *mut c_void;
        if !tip.is_null() {
            SendMessageW(tip, (1024 + 24) as u32, 0u64, ui_px(720) as i64);
        }
    }
    view_sync();
}

// A scrollable host keeps every control reachable in a small tile. The dialog
// itself expands with the host when there is more than the minimum space.

unsafe fn size_workspace(entry: &ViewSlot) {
    if entry.get().editor.is_null()
        || (entry.get().resizing as i32) != 0
        || entry.get().minimum.cx == 0
    {
        return;
    }
    entry.update(|mut v| {
        v.resizing = true;
        v
    });
    let h: *mut c_void = entry.get().child;
    let mut r: tagRECT = tagRECT::default();
    GetClientRect(h, &raw mut r);
    let style: i64 = GetWindowLongPtrW(h, -16i32);
    let mx: i32 = MulDiv(entry.get().minimum.cx, ui_dpi(), entry.get().minimum_dpi);
    let my: i32 = MulDiv(entry.get().minimum.cy, ui_dpi(), entry.get().minimum_dpi);
    let w: i32 = r.right
        + (if (style & 2097152i64) != 0 {
            ui_metric(2)
        } else {
            0
        });
    let height: i32 = r.bottom
        + (if (style & 1048576i64) != 0 {
            ui_metric(3)
        } else {
            0
        });
    let mut horizontal: bool = w < mx;
    let mut vertical: bool = height < my;
    if ((vertical as i32) != 0 && w - ui_metric(2) < mx) {
        horizontal = true;
    }
    if ((horizontal as i32) != 0 && height - ui_metric(3) < my) {
        vertical = true;
    }
    if (horizontal as i32) != (((style & 1048576i64) != 0) as i32) {
        ShowScrollBar(h, 0, horizontal as i32);
    }
    if (vertical as i32) != (((style & 2097152i64) != 0) as i32) {
        ShowScrollBar(h, 1, vertical as i32);
    }
    GetClientRect(h, &raw mut r);
    let width: i32 = fmax(mx as f64, r.right as f64) as i32;
    let cy: i32 = fmax(my as f64, r.bottom as f64) as i32;
    let mut si: tagSCROLLINFO = tagSCROLLINFO {
        cbSize: (size_of::<tagSCROLLINFO>() as u32),
        fMask: (1 | 2) as u32,
        nMin: 0,
        nMax: width - 1,
        nPage: fmax(1.0f64, r.right as f64) as u32,
        ..Default::default()
    };
    SetScrollInfo(h, 0, &raw mut si, 1);
    si.nMax = cy - 1;
    si.nPage = fmax(1.0f64, r.bottom as f64) as u32;
    SetScrollInfo(h, 1, &raw mut si, 1);
    MoveWindow(
        entry.get().editor,
        -GetScrollPos(h, 0),
        -GetScrollPos(h, 1),
        width,
        cy,
        1,
    );
    entry.update(|mut v| {
        if v.child == h {
            v.resizing = false;
        }
        v
    });
}

// Keyboard navigation can land on a control outside a small tile.

#[no_mangle]
pub unsafe extern "C" fn workspace_focus(field: *mut c_void) {
    let book = BOOK.with(Rc::clone);
    let Some(entry) = book.entries.get(view_active() as usize) else {
        return;
    };
    let h: *mut c_void = entry.get().child;
    if field.is_null() || h.is_null() || IsChild(entry.get().editor, field) == 0 {
        return;
    }
    let mut r: tagRECT = tagRECT::default();
    let mut box_: tagRECT = tagRECT::default();
    if GetClientRect(h, &raw mut r) == 0 || GetWindowRect(field, &raw mut box_) == 0 {
        return;
    }
    MapWindowPoints(
        null_mut::<c_void>(),
        h,
        &raw mut box_ as *mut tagPOINT,
        2u32,
    );
    let dx: i32 = (if box_.right - box_.left > r.right {
        0
    } else {
        (if box_.left < 0 {
            box_.left
        } else {
            (fmax(0.0f64, (box_.right - r.right) as f64) as i32)
        })
    });
    let dy: i32 = (if box_.bottom - box_.top > r.bottom {
        0
    } else {
        (if box_.top < 0 {
            box_.top
        } else {
            (fmax(0.0f64, (box_.bottom - r.bottom) as f64) as i32)
        })
    });
    if dx != 0 {
        SetScrollPos(h, 0, GetScrollPos(h, 0) + dx, 1);
    }
    if dy != 0 {
        SetScrollPos(h, 1, GetScrollPos(h, 1) + dy, 1);
    }
    if dx != 0 || dy != 0 {
        size_workspace(entry);
    }
}

unsafe fn scroll_workspace(entry: &ViewSlot, bar: i32, cmd: i32, lines: i32) {
    let mut si: tagSCROLLINFO = tagSCROLLINFO {
        cbSize: (size_of::<tagSCROLLINFO>() as u32),
        fMask: (((1 | 2) | 4) | 16) as u32,
        ..Default::default()
    };
    if GetScrollInfo(entry.get().child, bar, &raw mut si) == 0 {
        return;
    }
    'cases1: {
        match cmd {
            0 => {
                si.nPos -= lines * 24;
            }
            1 => {
                si.nPos += lines * 24;
            }
            2 => {
                si.nPos -= si.nPage as i32;
            }
            3 => {
                si.nPos += si.nPage as i32;
            }
            4 | 5 => {
                si.nPos = si.nTrackPos;
            }
            6 => {
                si.nPos = 0;
            }
            7 => {
                si.nPos = si.nMax;
            }
            _ => {
                return;
            }
        }
    }
    si.fMask = 4u32;
    SetScrollInfo(entry.get().child, bar, &raw mut si, 1);
    size_workspace(entry);
}

unsafe extern "C" fn workspace_proc(
    h: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    sid: u64,
    data: u64,
) -> i64 {
    let book = BOOK.with(Rc::clone);
    // Ignore notifications from a window destroyed during a nested callback.
    let Some(entry) = book
        .entries
        .get(data as usize)
        .filter(|slot| slot.get().child == h)
    else {
        return DefSubclassProc(h, msg, wp, lp);
    };
    'cases1: {
        match msg {
            5 => {
                size_workspace(entry);
                return 0i64;
            }
            276 | 277 => {
                scroll_workspace(
                    entry,
                    if msg == 276u32 { 0 } else { 1 },
                    ((wp & 65535u64) as u16) as i32,
                    1,
                );
                return 0i64;
            }
            522 | 526 => {
                let horizontal: bool =
                    msg == 526u32 || ((((wp & 65535u64) as u16) as i32) & 4) != 0;
                let mut view = entry.get();
                let total = &mut view.wheel[usize::from(horizontal)];
                let delta = (wp >> 16) as i16 as i32;
                *total += if msg == 526 { -delta } else { delta };
                let amount = *total / 120;
                *total %= 120;
                entry.set(view);
                if amount != 0 {
                    scroll_workspace(
                        entry,
                        if (horizontal as i32) != 0 { 0 } else { 1 },
                        if amount > 0 { 0 } else { 1 },
                        3 * abs(amount),
                    );
                }
                return 0i64;
            }
            20 => {
                return 1i64;
            }
            _ => {}
        }
    }
    return DefSubclassProc(h, msg, wp, lp);
}

fn find_workspace(kind: i32, editor: *mut c_void) -> i32 {
    let book = BOOK.with(Rc::clone);
    let tabs = book.tabs.get();
    for &slot in &tabs.order[..tabs.len().unwrap_or(0)] {
        let Some(entry) = book.entries.get(slot as usize).map(ViewSlot::get) else {
            continue;
        };
        if !entry.editor.is_null()
            && (if editor.is_null() {
                entry.kind == kind
            } else {
                entry.editor == editor
            })
        {
            return slot;
        }
    }
    -1
}

#[no_mangle]
pub extern "C" fn workspace_find(kind: i32) -> *mut c_void {
    let book = BOOK.with(Rc::clone);
    let slot: i32 = find_workspace(kind, null_mut::<c_void>());
    return (if slot >= 0 {
        book.entries[slot as usize].get().editor
    } else {
        null_mut::<c_void>()
    });
}

#[no_mangle]
pub extern "C" fn workspace_active() -> *mut c_void {
    let book = BOOK.with(Rc::clone);
    book.slot(view_active())
        .map_or(null_mut(), |entry| entry.get().editor)
}

/// # Safety
/// Called from the editor thread with a null or terminated UTF-8 name.
#[no_mangle]
pub unsafe extern "C" fn workspace_label(editor: *mut c_void, name: *mut i8) {
    let name = if name.is_null() {
        c""
    } else {
        unsafe { std::ffi::CStr::from_ptr(name) }
    };
    unsafe { set_workspace_label(editor, name) }
}

/// # Safety
/// The editor and tab book are initialized on this thread.
pub(crate) unsafe fn set_workspace_label(editor: *mut c_void, name: &std::ffi::CStr) {
    let book = BOOK.with(Rc::clone);
    let Some(entry) = book.slot(find_workspace(0, editor)) else {
        return;
    };
    let view = entry.get();
    let mut label = [0; 180];
    write_wide(&mut label, name);
    if !entry.set_label(&view, label) {
        return;
    }
    // SAFETY: the copied label is installed before refreshing other tabs.
    unsafe {
        view_sync();
        update_ui();
    }
}

/// # Safety
/// The workspace windows and current drawing belong to this UI thread.
#[no_mangle]
pub unsafe extern "C" fn workspace_show(kind: i32) -> bool {
    if !on_editor_thread() {
        return false;
    }
    let book = BOOK.with(Rc::clone);
    let slot = find_workspace(kind, null_mut());
    let Some(target) = book.target(slot) else {
        return false;
    };
    let Some(entry) = book.slot(slot) else {
        return false;
    };
    let editor = entry.get().editor;
    if view_active() != slot {
        unsafe { change_view(slot) }
    }
    if !target.current(&book) || view_active() != slot {
        return false;
    }
    // SAFETY: this is the same tab, and the update has no payload.
    unsafe { SendMessageW(editor, 32768 + 50, 0, 0) };
    target.current(&book) && view_active() == slot
}

/// The native tab owns the registration. The registration pins the Rust
/// callback, including while a nested close detaches its tab from the book.
struct WorkspaceBinding {
    dialog: ModelessDialog,
    state: Rc<dyn std::any::Any>,
}

struct WorkspaceChild {
    editor: *mut c_void,
    binding: Option<Rc<WorkspaceBinding>>,
    data: *mut c_void,
    dispose: Option<unsafe extern "C" fn(*mut c_void)>,
}

/// Resolve the handle anew. Neither a destroyed window nor a different
/// window assigned the same handle can inherit the old editor's state.
pub(crate) fn workspace_state<T: 'static>(handle: *mut c_void) -> Option<Rc<T>> {
    if !on_editor_thread() || handle.is_null() {
        return None;
    }
    let book = BOOK.with(Rc::clone);
    let view = book.slot(find_workspace(0, handle))?.get();
    let binding = view.binding?;
    if binding.dialog.window()?.handle != handle {
        return None;
    }
    binding.state.clone().downcast().ok()
}

/// # Safety
/// Use a resource belonging to this UI and a matching Windows message
/// handler. The handler must support synchronous callbacks on its thread.
pub(crate) unsafe fn open_workspace<T: 'static>(
    kind: i32,
    resource: u16,
    state: Rc<T>,
    message: unsafe fn(&T, DialogWindow<'_>, u32, u64, i64) -> i64,
) -> bool {
    // SAFETY: ownership survives registration, creation and every nested
    // dispatch. Windows receives a single-use ticket, never the Rust address.
    unsafe {
        mount_workspace(kind, move |parent| {
            let pinned = state.clone();
            let dialog = ModelessDialog::new(resource, move |window, msg, wp, lp| {
                message(&pinned, window, msg, wp, lp)
            })?;
            if !dialog.open(parent) {
                return None;
            }
            Some(WorkspaceChild {
                editor: dialog.window()?.handle,
                binding: Some(Rc::new(WorkspaceBinding { dialog, state })),
                data: null_mut(),
                dispose: None,
            })
        })
    }
}

/// # Safety
/// Native callers lend a dialog procedure matching the resource and
/// transfer data to the disposer only on success. Both must remain callable
/// until release. Rust tabs use open_workspace to keep callbacks pinned.
#[no_mangle]
pub unsafe extern "C" fn workspace_open(
    kind: i32,
    resource: i32,
    dlg: Option<DialogProc>,
    data: *mut c_void,
    dispose: Option<unsafe extern "C" fn(*mut c_void)>,
) -> bool {
    let (Some(dlg), Ok(resource)) = (dlg, u16::try_from(resource)) else {
        return false;
    };
    unsafe {
        mount_workspace(kind, |parent| {
            let editor = CreateDialogParamW(
                app().instance.get(),
                resource as usize as *mut u16,
                parent,
                dlg,
                data as i64,
            );
            (!editor.is_null()).then_some(WorkspaceChild {
                editor,
                data,
                dispose,
                binding: None,
            })
        })
    }
}

/// # Safety
/// The UI thread owns the workspace. The new window must be a modeless
/// child of the supplied parent, with ownership held until registration.
unsafe fn mount_workspace(
    kind: i32,
    open: impl FnOnce(*mut c_void) -> Option<WorkspaceChild>,
) -> bool {
    if !on_editor_thread() {
        return false;
    }
    let book = BOOK.with(Rc::clone);
    let Some((slot, entry)) = book.vacant_tab() else {
        return false;
    };
    if app().main.get().is_null() || !workspace_find(kind).is_null() {
        return false;
    }
    let _busy = EditorGuard::enter();
    let updating = TemporaryCell::new(&book.updating, true);
    let child = CreateWindowExW(
        65536u32,
        wide_ptr!("STATIC"),
        wide_ptr!(""),
        (((1073741824 | 67108864) | 33554432) | 256) as u32,
        0,
        0,
        1,
        1,
        app().main.get(),
        null_mut::<c_void>(),
        app().instance.get(),
        null_mut::<c_void>(),
    );
    if child.is_null() {
        return false;
    }
    entry.set(View {
        child,
        ..Default::default()
    });
    let mounting = entry.get();
    let opened = if SetWindowSubclass(child, workspace_proc, 1, slot as u64) != 0 {
        open(child)
    } else {
        None
    };
    let Some(WorkspaceChild {
        editor,
        data,
        dispose,
        binding,
    }) = opened.filter(|_| entry.current(&mounting))
    else {
        if entry.current(&mounting) {
            release_view(slot)
        }
        return false;
    };
    let mut r = tagRECT::default();
    GetClientRect(editor, &mut r);
    let minimum = tagSIZE {
        cx: r.right,
        cy: r.bottom,
    };
    entry.set(View {
        kind,
        child,
        editor,
        binding,
        data,
        dispose,
        minimum,
        minimum_dpi: ui_dpi(),
        ..entry.get()
    });
    // The slot now owns the registration and any native disposer. Theme
    // and show can both call into Windows, including detaching the slot.
    theme_apply(editor);
    if !entry.current(&mounting) {
        return true;
    }
    ShowWindow(editor, 8);
    if !entry.current(&mounting) {
        return true;
    }
    std::mem::drop(updating);
    if !activate_tab(slot) && entry.current(&mounting) && book.tabs.get().position(slot).is_none() {
        release_view(slot);
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn workspace_close(editor: *mut c_void) {
    if !editor.is_null() {
        close_view(find_workspace(0, editor));
    }
}

/// # Safety
/// Dispatch an editor command on its owning thread. Once the original
/// tab goes away the command is consumed, even if Windows reports zero.
#[no_mangle]
pub unsafe extern "C" fn workspace_command(cmd: i32) -> bool {
    if !on_editor_thread() {
        return false;
    }
    let book = BOOK.with(Rc::clone);
    let Some(target) = book.target(view_active()) else {
        return false;
    };
    let Some(slot) = book.slot(target.slot) else {
        return false;
    };
    let editor = slot.get().editor;
    if editor.is_null() {
        return false;
    }
    // SAFETY: this category of workspace messages only takes a command ID.
    let result = unsafe { SendMessageW(editor, 32768 + 51, cmd as u64, 0) };
    result != 0 || !target.current(&book) || target.slot != view_active()
}

#[derive(Clone, Copy)]
struct WorkspaceKey {
    key: i32,
    ctrl: bool,
    shift: bool,
    alt: bool,
    repeat: bool,
    layout: bool,
    field: bool,
}

#[derive(Debug, PartialEq, Eq)]
enum KeyAction {
    Search,
    Backspace,
    Sheet,
    Deselect,
    Normal,
}

impl WorkspaceKey {
    fn action(self) -> KeyAction {
        if self.layout {
            if !self.field {
                return KeyAction::Sheet;
            }
        } else if !self.alt {
            if self.ctrl && !self.shift && self.key == 70 {
                return KeyAction::Search;
            }
            if !self.ctrl {
                if !self.shift && !self.field && self.key == 8 {
                    return KeyAction::Backspace;
                }
                if self.key == 27 {
                    return KeyAction::Deselect;
                }
            }
        }
        KeyAction::Normal
    }
    /// # Safety
    /// Use the active view's shortcut map on the editor thread.
    unsafe fn shortcut(self) -> Option<i32> {
        if self.field && !self.ctrl {
            return None;
        }
        let kind = if self.layout { SHEETS } else { ESTIMATE };
        let cmd = unsafe { shortcut_for_view(kind, self.key, self.ctrl, self.shift, self.alt) };
        (cmd != 0 && (!self.field || (VIEW_SWAP..=VIEW_CLOSE_ALL).contains(&cmd))).then_some(cmd)
    }
}

impl TabTarget {
    /// # Safety
    /// The message belongs to the live keyboard input queue on this
    /// editor thread. A callback may switch, replace or close this tab.
    unsafe fn keyboard(&self, book: &Windows, editor: *mut c_void, msg: &tagMSG) -> bool {
        let active = || self.current(book) && view_active() == self.slot;
        let mut class = [0u16; 64];
        // SAFETY: the class name buffer holds 64 UTF-16 units. Native
        // key state is copied on the thread that owns the control.
        unsafe { GetClassNameW(msg.hwnd, class.as_mut_ptr(), class.len() as i32) };
        let key = WorkspaceKey {
            key: msg.wParam as i32,
            ctrl: GetKeyState(17) < 0,
            shift: GetKeyState(16) < 0,
            alt: GetKeyState(18) < 0,
            repeat: msg.lParam & (1 << 30) != 0,
            layout: editor == workspace_find(SHEETS),
            field: same_windows_text(&class, wide_str!("Edit"))
                || same_windows_text(&class, wide_str!("ComboBox")),
        };
        match key.action() {
            KeyAction::Search => {
                // SAFETY: recheck the field after scrolling and setting
                // focus. Both can synchronously run window procedures.
                let search = unsafe { GetDlgItem(editor, 22) };
                if !search.is_null() {
                    unsafe { workspace_focus(search) };
                    if active() && unsafe { GetDlgItem(editor, 22) } == search {
                        unsafe { SetFocus(search) };
                    }
                    if active() && unsafe { GetDlgItem(editor, 22) } == search {
                        unsafe { SendMessageW(search, 177, 0, -1) };
                    }
                    return true;
                }
            }
            KeyAction::Backspace => {
                if !key.repeat {
                    unsafe { workspace_command(DELETE_ITEM) };
                }
                return true;
            }
            KeyAction::Sheet => {
                // SAFETY: sheet shortcuts take the key and repeat bits by value.
                let done =
                    unsafe { SendMessageW(editor, 32768 + 53, key.key as u64, msg.lParam) } != 0;
                if done || !active() {
                    return true;
                }
            }
            KeyAction::Deselect => {
                if !key.repeat {
                    unsafe { SendMessageW(editor, 273, 2, 0) };
                }
                return true;
            }
            KeyAction::Normal => {}
        }
        if let Some(cmd) = unsafe { key.shortcut() } {
            if key.repeat && !hotkey_repeat(cmd) {
                return true;
            }
            if (VIEW_SWAP..=VIEW_CLOSE_ALL).contains(&cmd) {
                return unsafe { view_command(cmd) };
            }
            if !unsafe { workspace_command(cmd) } && active() {
                unsafe { SendMessageW(app().main.get(), 273, cmd as u64, 0) };
            }
            return true;
        }
        if !key.layout
            && !key.field
            && key.key == 13
            && msg.hwnd == unsafe { GetDlgItem(editor, 10) }
        {
            if !key.repeat {
                unsafe { workspace_command(SPEC) };
            }
            return true;
        }
        false
    }
}

/// # Safety
/// This receives a message from the editor's native message loop. Its
/// window, parameters and any system data must be valid for dispatch.
#[no_mangle]
pub unsafe extern "C" fn workspace_input(msg: *mut tagMSG) -> bool {
    if msg.is_null() || !on_editor_thread() {
        return false;
    }
    unsafe { route_workspace_input(msg.read_unaligned()) }
}

/// # Safety
/// Pass a message from this editor's input queue. Its payload must stay
/// valid while Windows handles it synchronously.
pub unsafe fn route_workspace_input(mut msg: tagMSG) -> bool {
    if !on_editor_thread() {
        return false;
    }
    if msg.hwnd.is_null() || !matches!(msg.message, 256 | 260 | 513 | 516 | 519 | 522 | 526 | 257) {
        return false;
    }
    let book = BOOK.with(Rc::clone);
    let Some(tabs) = book.ordered_tabs() else {
        return false;
    };
    for target in tabs {
        let Some(entry) = book.slot(target.slot) else {
            continue;
        };
        let editor = entry.get().editor;
        let belongs = || msg.hwnd == editor || unsafe { IsChild(editor, msg.hwnd) } != 0;
        if editor.is_null() || !belongs() {
            continue;
        }
        if view_active() != target.slot {
            unsafe { change_view(target.slot) }
        }
        let active = || target.current(&book) && view_active() == target.slot && belongs();
        if !active() {
            return true;
        }
        if matches!(msg.message, 256 | 260)
            && !alt_graph()
            && unsafe { target.keyboard(&book, editor, &msg) }
        {
            return true;
        }
        // SAFETY: pass only the original queue event to the live window.
        // Deferred dialog navigation may itself have destroyed the target.
        let mut dialog_msg = msg;
        if active() && unsafe { IsDialogMessageW(editor, &raw mut dialog_msg) } == 0 && active() {
            unsafe {
                TranslateMessage(&raw mut msg);
                DispatchMessageW(&raw mut msg);
            }
        }
        return true;
    }
    false
}

#[test]
fn workspace_keys_let_native_fields_handle_backspace_and_sheet_input() {
    let mut key = WorkspaceKey {
        key: 8,
        ctrl: false,
        shift: false,
        alt: false,
        repeat: false,
        layout: false,
        field: false,
    };
    assert_eq!(key.action(), KeyAction::Backspace);
    key.field = true;
    assert_eq!(key.action(), KeyAction::Normal);
    key.key = 27;
    assert_eq!(key.action(), KeyAction::Deselect);
    key.key = 70;
    key.ctrl = true;
    assert_eq!(key.action(), KeyAction::Search);
    key.layout = true;
    assert_eq!(key.action(), KeyAction::Normal);
    key.field = false;
    assert_eq!(key.action(), KeyAction::Sheet);
}

#[test]
fn closing_a_view_preserves_active_readers_and_invalidates_old_edits() {
    let book = Windows::default();
    assert!(book.slot(-1).is_none());
    assert!(book.slot(VIEW_LIMIT - VIEW_FIRST).is_none());
    let slot = book.slot(1).unwrap();
    let source = crate::json::Owned::from_bytes(br#"{"id":"k","name":"Library"}"#).unwrap();
    slot.set(View {
        kind: ISO_VIEW,
        pose: CameraPose::snapshot(source.view()),
        ..View::default()
    });
    std::mem::drop(source);
    let old = slot.get();
    let pose = old.pose.clone();
    let weak = Rc::downgrade(pose.0.as_ref().unwrap());
    slot.update(|mut view| {
        slot.take();
        slot.set(View {
            kind: WALK_VIEW,
            ..View::default()
        });
        view.moved = true;
        view
    });
    assert!(!slot.current(&old));
    assert!(!slot.set_label(&old, [44; 180]));
    assert_eq!(slot.get().label[0], 0);
    assert_eq!(slot.get().kind, WALK_VIEW);
    assert!(!slot.get().moved);
    assert_eq!(pose.view().text(c"name"), c"Library");
    std::mem::drop(old);
    assert!(weak.upgrade().is_some());
    std::mem::drop(pose);
    assert!(weak.upgrade().is_none());
}

#[test]
fn tab_picker_tracks_the_same_view_across_reordering() {
    let book = Windows::default();
    let mut tabs = TabOrder::default();
    tabs.touch(0);
    tabs.touch(1);
    tabs.touch(2);
    book.tabs.set(tabs);
    let choices = book.choices();
    assert!(tabs.reorder(2, 1));
    book.tabs.set(tabs);
    let (slot, old) = &choices[1];
    assert_eq!(*slot, 1);
    assert_ne!(book.choices()[1].0, *slot);
    let current = book.slot(*slot).unwrap();
    assert!(current.current(old));
    current.take();
    assert!(!current.current(old));
}

#[test]
fn camera_save_copies_only_pose_fields_and_leaves_the_tab_name_alone() {
    let mut target =
        crate::json::Owned::from_bytes(br#"{"name":"Kitchen","fov":10,"extra":5,"fit":true}"#)
            .unwrap();
    {
        let source = crate::json::Owned::from_bytes(
            br#"{"name":"Other","fov":55,"extra":0,"position":{"x":9},"view":"overview"}"#,
        )
        .unwrap();
        save_camera_fields(target.edit(), source.view());
    }
    let saved = target.view();
    assert_eq!(saved.num(c"fov"), 55.);
    assert_eq!(saved.text(c"name"), c"Kitchen");
    assert!(saved.flag(c"fit"));
    assert_eq!(saved.num(c"extra"), 5.);
    assert_eq!(saved.field(c"position").num(c"x"), 9.);
    let mut view = View {
        kind: ISO_VIEW,
        ..View::default()
    };
    assert_eq!(
        String::from_utf16(&caption(&view, saved, PlanRef::empty())).unwrap(),
        "Perspective Full Overview: Kitchen"
    );
    write_wide(&mut view.label, c"Custom");
    assert_eq!(
        String::from_utf16(&caption(&view, saved, PlanRef::empty())).unwrap(),
        "Perspective Full Overview: Custom"
    );
}

#[test]
fn recent_views_match_active_lenses_and_skip_stale_slots() {
    let book = Windows::default();
    let old = json::Owned::from_bytes(br#"{"id":"old"}"#).unwrap();
    let live = json::Owned::from_bytes(br#"{"id":"eye"}"#).unwrap();
    assert!(book.vacant_tab().is_none());
    assert!(book.activate(0));
    for slot in 1..=3 {
        let (index, entry) = book.vacant_tab().unwrap();
        assert_eq!(slot, index);
        entry.set(View {
            kind: if slot == 3 { WALK_VIEW } else { ISO_VIEW },
            walker: slot == 3,
            pose: if slot == 1 {
                CameraPose::snapshot(old.view())
            } else {
                CameraPose::default()
            },
            ..Default::default()
        });
        assert!(book.activate(slot));
    }
    book.live.set(1);
    let lookup = |kind, source, separate| book.matching_camera(live.view(), kind, source, separate);
    assert_eq!(lookup(ISO_VIEW, Some(old.view()), false), None);
    assert_eq!(lookup(ISO_VIEW, Some(live.view()), true), Some(1));
    assert_eq!(lookup(ISO_VIEW, None, true), None);
    assert_eq!(lookup(ISO_VIEW, None, false), Some(2));
    assert_eq!(lookup(WALK_VIEW, None, false), Some(3));
    let placed = book.placement.get();
    assert!(book.activate(1));
    assert_eq!(book.placement.get(), placed);
    let mut tabs = book.tabs.get();
    tabs.recent[0] = i32::MAX;
    book.tabs.set(tabs);
    assert_eq!(lookup(ISO_VIEW, Some(live.view()), true), None);
    assert_eq!(lookup(ISO_VIEW, None, false), Some(2));
    assert!(!book.activate(1));
    assert_eq!(book.placement.get(), placed);
    tabs.n = -1;
    book.tabs.set(tabs);
    assert!(book.vacant_tab().is_none());
    assert_eq!(lookup(ISO_VIEW, None, false), None);
}

#[test]
fn isometric_rotation_wraps_across_the_full_step_range() {
    let camera = json::Owned::from_bytes(br#"{"view":"isometric","iso":3}"#).unwrap();
    let pose = camera.view();
    assert_eq!(next_corner(ISO_VIEW, pose, i32::MAX), 2);
    assert_eq!(next_corner(ISO_VIEW, pose, i32::MIN), 3);
    assert_eq!(next_corner(ISO_VIEW, pose, -8), 3);
    assert_eq!(next_corner(ISO_VIEW, pose, 1), 0);
    assert_eq!(next_corner(ORBIT_VIEW, pose, 1), 0);
    assert_eq!(next_corner(ISO_VIEW, PlanRef::empty(), 2), 0);
}

#[test]
fn closing_others_only_visits_the_original_tabs_in_descending_order() {
    let book = Windows::default();
    for (slot, kind) in [(0, PLAN_VIEW), (1, ISO_VIEW), (3, SHEETS), (2, WALK_VIEW)] {
        book.slot(slot).unwrap().set(View {
            kind,
            ..Default::default()
        });
        assert!(book.activate(slot));
    }
    let ids = |command| {
        book.close_targets(command, 2)
            .iter()
            .map(|tab| tab.slot)
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(VIEW_CLOSE_3D), [2, 1]);
    assert_eq!(ids(VIEW_CLOSE_ALL), [3, 2, 1]);
    assert_eq!(ids(VIEW_CLOSE_OTHERS), [3, 1]);
    let batch = book.close_targets(VIEW_CLOSE_OTHERS, 2);
    book.slot(1).unwrap().set(View {
        kind: ISO_VIEW,
        ..Default::default()
    });
    assert!(batch[0].current(&book));
    assert!(!batch[1].current(&book));
}

#[test]
fn browser_destinations_distinguish_sheet_sections_and_unstored_cameras() {
    let source=json::Owned::from_bytes(br#"{"activeLayerSet":"plan2","layout":{"sheets":[{"id":"p1"}]},"cameras":[{"id":"A","section":{}},{"id":"b"}]}"#).unwrap();
    let drawing = source.view();
    let key = |entry: ProjectEntry| entry.key(drawing, PlanRef::empty());
    assert_eq!(key(ProjectEntry::Page(0)).as_c_str(), c"layout/pages/p1");
    assert_eq!(
        key(ProjectEntry::Page(i32::MIN)).as_c_str(),
        c"layout/pages"
    );
    assert_eq!(key(ProjectEntry::Plan).as_c_str(), c"doc/planviews/plan2");
    assert_eq!(key(ProjectEntry::Camera).as_c_str(), c"doc/cameras");
    let camera = |i| ProjectEntry::Camera.key(drawing, drawing.field(c"cameras").at(i));
    assert_eq!(camera(0).as_c_str(), c"doc/sections/A");
    assert_eq!(camera(1).as_c_str(), c"doc/cameras/b");
}
