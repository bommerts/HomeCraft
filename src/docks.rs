use crate::*;
use std::{
    cell::{Cell, RefCell},
    ffi::CStr,
    rc::Rc,
};
#[derive(Copy, Clone)]
struct PanelInfo {
    id: &'static CStr,
    title: &'static [u16],
    label: &'static [u16],
}
const PANELS: [PanelInfo; 12] = [
    PanelInfo {
        id: c"library-browser",
        title: wide_str!("Library Browser"),
        label: wide_str!("Library"),
    },
    PanelInfo {
        id: c"materials",
        title: wide_str!("Materials"),
        label: wide_str!("Materials"),
    },
    PanelInfo {
        id: c"layers",
        title: wide_str!("Active Layer Display Options"),
        label: wide_str!("Layers"),
    },
    PanelInfo {
        id: c"project-browser",
        title: wide_str!("Project Browser"),
        label: wide_str!("Project"),
    },
    PanelInfo {
        id: c"tool-palette",
        title: wide_str!("Child Tool Palette"),
        label: wide_str!("Tool Palette"),
    },
    PanelInfo {
        id: c"properties",
        title: wide_str!("Object Properties"),
        label: wide_str!("Properties"),
    },
    PanelInfo {
        id: c"action-history",
        title: wide_str!("Action History"),
        label: wide_str!("History"),
    },
    PanelInfo {
        id: c"walkthrough-preview",
        title: wide_str!("Walkthrough Preview"),
        label: wide_str!("Walkthrough"),
    },
    PanelInfo {
        id: c"cameras",
        title: wide_str!("Cameras"),
        label: wide_str!("Cameras"),
    },
    PanelInfo {
        id: c"estimate",
        title: wide_str!("Estimate"),
        label: wide_str!("Estimate"),
    },
    PanelInfo {
        id: c"library",
        title: wide_str!("Library"),
        label: wide_str!("Catalog"),
    },
    PanelInfo {
        id: c"openings-library",
        title: wide_str!("Doors & Windows"),
        label: wide_str!("Doors && Windows"),
    },
];

pub(crate) fn panel_key(index: i32) -> &'static CStr {
    PANELS.get(index as usize).map_or(c"", |panel| panel.id)
}

#[no_mangle]
pub extern "C" fn panel_id(index: i32) -> *mut i8 {
    panel_key(index).as_ptr().cast_mut()
}

pub(crate) fn panel_name(index: i32) -> &'static [u16] {
    PANELS
        .get(index as usize)
        .map_or(wide_str!(""), |p| p.title)
}

#[no_mangle]
pub extern "C" fn panel_title(index: i32) -> *mut u16 {
    panel_name(index).as_ptr().cast_mut()
}

fn panel_number(key: &CStr) -> Option<i32> {
    PANELS
        .iter()
        .position(|panel| panel.id == key)
        .map(|n| n as i32)
}

fn side_name(side: i32) -> &'static CStr {
    if side == 0 {
        c"left"
    } else {
        c"right"
    }
}

fn side_at(layout: PlanRef<'_>, side: i32) -> PlanRef<'_> {
    layout.field(c"docks").field(side_name(side))
}

fn side_mut<'a>(layout: &'a mut PlanEdit<'_>, side: i32) -> PlanEdit<'a> {
    layout.field(c"docks").into_field(side_name(side))
}

fn groups_at(layout: PlanRef<'_>, side: i32) -> PlanRef<'_> {
    side_at(layout, side).field(c"groups")
}

fn locate(ids: PlanRef<'_>, key: &CStr) -> Option<i32> {
    ids.children()
        .position(|v| v.as_text() == key)
        .map(|i| i as i32)
}

fn active_panel(group: PlanRef<'_>) -> Option<i32> {
    let ids = group.field(c"ids");
    let selected = group.text(c"active");
    panel_number(selected)
        .filter(|_| locate(ids, selected).is_some())
        .or_else(|| ids.children().find_map(|item| panel_number(item.as_text())))
}

fn new_group() -> json::Owned {
    let mut row = json::Owned::empty_object();
    row.edit().default_array(c"ids");
    row.edit().set_number(c"size", 1.);
    row
}

fn find_panel(layout: PlanRef<'_>, key: &CStr) -> Option<DockPos> {
    for side in 0..2 {
        for (group, row) in groups_at(layout, side).children().enumerate() {
            if let Some(index) = locate(row.field(c"ids"), key) {
                return Some(DockPos {
                    side,
                    group: group as i32,
                    index,
                });
            }
        }
    }
    None
}

fn panel_is_visible(layout: PlanRef<'_>, index: i32) -> bool {
    let key = panel_key(index);
    !key.is_empty()
        && find_panel(layout, key).is_some_and(|pos| {
            !side_at(layout, pos.side).flag(c"collapsed")
                && active_panel(groups_at(layout, pos.side).at(pos.group)) == Some(index)
        })
}

fn set_width(mut layout: PlanEdit<'_>, side: i32, width: i32) {
    side_mut(&mut layout, side).set_number(c"width", width.clamp(170, 640) as f64);
}

fn remember_key(layout: &mut PlanEdit<'_>, key: &CStr) {
    let mut known = layout.field(c"known");
    if locate(known.view(), key).is_none() {
        known.append_owned(json::Owned::text(key));
    }
}

fn add_panel(
    layout: &mut PlanEdit<'_>,
    side: i32,
    group: i32,
    key: &CStr,
    target: i32,
    activate: bool,
) -> bool {
    let mut dock = side_mut(layout, side);
    let mut groups = dock.field(c"groups");
    let n = groups.view().count();
    let dest = if target == DOCK_END || !(0..n).contains(&group) {
        n
    } else {
        group + i32::from(target == DOCK_BELOW)
    };
    if (dest == n || target != DOCK_TAB) && !groups.insert_owned(dest, new_group()) {
        return false;
    }
    let mut row = groups.at(dest);
    if !row.field(c"ids").append_owned(json::Owned::text(key)) {
        return false;
    }
    if activate || row.view().text(c"active").is_empty() {
        row.set_text(c"active", key);
    }
    if activate {
        dock.set_flag(c"collapsed", false);
    }
    layout.field(c"last").unset(key);
    remember_key(layout, key);
    true
}

fn remove_panel(layout: &mut PlanEdit<'_>, pos: DockPos, closest: bool) {
    let mut dock = side_mut(layout, pos.side);
    let mut groups = dock.field(c"groups");
    let mut group = groups.at(pos.group);
    let active = group.view().is(
        c"active",
        group.view().field(c"ids").at(pos.index).as_text(),
    );
    let mut ids = group.field(c"ids");
    ids.remove(pos.index);
    let n = ids.view().count();
    if n == 0 {
        groups.remove(pos.group);
    } else if active {
        let next = if closest { pos.index.min(n - 1) } else { 0 };
        let key = ids.view().at(next).as_text().to_owned();
        group.set_text(c"active", &key);
    }
}

pub(crate) fn show_panel(mut layout: PlanEdit<'_>, index: i32, show: bool) -> bool {
    let key = panel_key(index);
    if key.is_empty() || layout.view().field(c"docks").kind() != OBJECT {
        return false;
    }
    let pos = find_panel(layout.view(), key);
    if !show {
        let Some(pos) = pos else { return false };
        remove_panel(&mut layout, pos, true);
        let mut last = layout.field(c"last");
        last.replace_object(key);
        let mut saved = last.field(key);
        saved.set_text(c"dock", side_name(pos.side));
        saved.set_number(c"group", pos.group as f64);
    } else if let Some(pos) = pos {
        let mut dock = side_mut(&mut layout, pos.side);
        dock.field(c"groups").at(pos.group).set_text(c"active", key);
        dock.set_flag(c"collapsed", false);
    } else {
        let last = layout.view().field(c"last").field(key);
        let side = i32::from(if last.is_null() {
            index != P_PALETTE
        } else {
            last.is(c"dock", c"right")
        });
        let group = (last.num(c"group") as i32).min(groups_at(layout.view(), side).count() - 1);
        return add_panel(&mut layout, side, group, key, DOCK_TAB, true);
    }
    true
}

fn move_panel(
    mut layout: PlanEdit<'_>,
    index: i32,
    side: i32,
    mut group: i32,
    target: i32,
) -> bool {
    let key = panel_key(index);
    let dest = groups_at(layout.view(), side);
    if key.is_empty()
        || !(0..=1).contains(&side)
        || !(DOCK_TAB..=DOCK_END).contains(&target)
        || dest.kind() != ARRAY
    {
        return false;
    }
    if target == DOCK_TAB
        && !dest.at(group).is_null()
        && dest.at(group).field(c"ids").kind() != ARRAY
    {
        return false;
    }
    if let Some(pos) = find_panel(layout.view(), key) {
        let only = groups_at(layout.view(), pos.side)
            .at(pos.group)
            .field(c"ids")
            .count()
            == 1;
        if pos.side == side
            && pos.group == group
            && target != DOCK_END
            && (target == DOCK_TAB || only)
        {
            return false;
        }
        remove_panel(&mut layout, pos, false);
        if only && pos.side == side && pos.group < group {
            group -= 1;
        }
    }
    add_panel(&mut layout, side, group, key, target, true)
}

fn valid_key(key: &CStr) -> bool {
    (1..=80).contains(&key.to_bytes().len())
}

pub(crate) fn normalized_layout(raw: PlanRef<'_>) -> json::Owned {
    let raw = if raw.num(c"v") == 1. && raw.field(c"docks").kind() == OBJECT {
        raw
    } else {
        PlanRef::empty()
    };
    let mut data = json::Owned::empty_object();
    let mut out = data.edit();
    out.replace_object(c"docks");
    out.default_array(c"known");
    out.replace_object(c"last");
    out.set_number(c"v", 1.);
    let prior = raw.field(c"known");
    if prior.kind() == ARRAY {
        for key in prior
            .children()
            .map(PlanRef::as_text)
            .filter(|k| valid_key(k))
        {
            if out.view().field(c"known").count() >= 64 {
                break;
            }
            remember_key(&mut out, key);
        }
    }
    // Unknown but valid panel names survive a save and can become active
    // in a later version. A panel may occur only once across both sides.
    let mut seen = std::collections::HashSet::new();
    for side in 0..2 {
        let input = side_at(raw, side);
        out.field(c"docks").replace_object(side_name(side));
        let mut dock = side_mut(&mut out, side);
        let width = input.number(c"width", if side == 0 { 220. } else { 300. });
        dock.set_number(c"width", width.clamp(170., 640.).round());
        dock.set_flag(c"collapsed", input.flag(c"collapsed"));
        let mut groups = dock.require_array(c"groups");
        let source = input.field(c"groups");
        if source.kind() != ARRAY {
            continue;
        }
        let mut remaining = 48;
        for row in source.children() {
            if remaining == 0 {
                break;
            }
            let ids = row.field(c"ids");
            if ids.kind() != ARRAY {
                continue;
            }
            let keys: Vec<_> = ids
                .children()
                .map(PlanRef::as_text)
                .filter(|k| valid_key(k) && seen.insert(*k))
                .take(remaining)
                .collect();
            let Some(&first) = keys.first() else { continue };
            remaining -= keys.len();
            let mut group = new_group();
            group.edit().set_strings(c"ids", keys.iter().copied());
            let size = row.num(c"size");
            if size > 0.05 && size < 20. {
                group.edit().set_number(c"size", size);
            }
            let choice = row.text(c"active");
            group.edit().set_text(
                c"active",
                if keys.contains(&choice) {
                    choice
                } else {
                    first
                },
            );
            groups.append_owned(group);
        }
    }
    let previous = raw.field(c"last");
    if previous.kind() == OBJECT {
        let mut last = out.field(c"last");
        for entry in previous.children() {
            if last.view().count() >= 64 {
                break;
            }
            let Some(key) = entry.key().filter(|k| valid_key(k)) else {
                continue;
            };
            if !(entry.is(c"dock", c"left") || entry.is(c"dock", c"right"))
                || entry.field(c"group").kind() != NUMBER
            {
                continue;
            }
            last.replace_object(key);
            let mut dest = last.field(key);
            dest.set_text(c"dock", entry.text(c"dock"));
            dest.set_number(c"group", entry.num(c"group").clamp(0., 64.).floor());
        }
    }
    for p in [P_PALETTE, P_BROWSER, P_PROJECT] {
        let key = panel_key(p);
        if locate(out.view().field(c"known"), key).is_none()
            && find_panel(out.view(), key).is_none()
        {
            add_panel(&mut out, i32::from(p != P_PALETTE), 0, key, DOCK_TAB, false);
        }
    }
    for panel in PANELS {
        remember_key(&mut out, panel.id);
    }
    data
}

/// # Safety
/// The layout is null or readable for this call. Supply a terminated key.
#[no_mangle]
pub unsafe extern "C" fn dock_find(layout: *mut Json, key: *mut i8) -> DockPos {
    let missing = DockPos {
        side: -1,
        group: -1,
        index: -1,
    };
    if key.is_null() {
        return missing;
    }
    find_panel(unsafe { PlanRef::from_raw(layout) }, unsafe {
        CStr::from_ptr(key)
    })
    .unwrap_or(missing)
}

/// # Safety
/// Supply a readable layout or null.
#[no_mangle]
pub unsafe extern "C" fn dock_visible(layout: *mut Json, index: i32) -> bool {
    panel_is_visible(unsafe { PlanRef::from_raw(layout) }, index)
}

/// # Safety
/// The caller lends exclusive access to the layout for this call.
#[no_mangle]
pub unsafe extern "C" fn dock_width(layout: *mut Json, side: i32, width: i32) {
    set_width(unsafe { PlanEdit::from_raw(layout) }, side, width)
}

/// # Safety
/// The caller lends exclusive access to the layout for this call.
#[no_mangle]
pub unsafe extern "C" fn dock_show(layout: *mut Json, index: i32, show: bool) -> bool {
    show_panel(unsafe { PlanEdit::from_raw(layout) }, index, show)
}

/// # Safety
/// The caller lends exclusive access to the layout for this call.
#[no_mangle]
pub unsafe extern "C" fn dock_move(
    layout: *mut Json,
    index: i32,
    side: i32,
    group: i32,
    target: i32,
) -> bool {
    move_panel(
        unsafe { PlanEdit::from_raw(layout) },
        index,
        side,
        group,
        target,
    )
}

/// # Safety
/// Supply a readable layout or null. The caller owns the returned tree.
#[no_mangle]
pub unsafe extern "C" fn dock_layout(raw: *mut Json) -> *mut Json {
    normalized_layout(unsafe { PlanRef::from_raw(raw) }).into_raw()
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct Frame {
    pub host: *mut c_void,
    pub title: *mut c_void,
    pub tabs: *mut c_void,
    pub hide: *mut c_void,
    pub close: *mut c_void,
    pub split: *mut c_void,
    pub tips: *mut c_void,
    pub buttons: [*mut c_void; 12],
    pub area: tagRECT,
    pub side: i32,
    pub group: i32,
    pub active: i32,
    pub ids: [i32; 12],
    pub n: i32,
    pub rail: bool,
}
struct DockUI {
    layout: RefCell<Option<json::Owned>>,
    generation: Cell<u64>,
    pending: Cell<Option<bool>>,
    changing: Cell<bool>,
    capture: Cell<*mut c_void>,
    stamp: Cell<u64>,
    frames: Box<[Cell<Frame>]>,
    edges: Cell<[*mut c_void; 2]>,
    hot: Cell<*mut c_void>,
    bounds: Cell<tagRECT>,
    arranging: Cell<bool>,
    ready: Cell<bool>,
    shown: Cell<[bool; 12]>,
    count: Cell<i32>,
    dragging: Cell<i32>,
    mode: Cell<i32>,
    subject: Cell<i32>,
    start: Cell<tagPOINT>,
    weights: Cell<[f64; 2]>,
    initial: Cell<i32>,
    drop: Cell<tagRECT>,
    dst_side: Cell<i32>,
    dst_group: Cell<i32>,
    dst_kind: Cell<i32>,
}
impl Default for DockUI {
    fn default() -> Self {
        Self {
            layout: RefCell::default(),
            generation: Cell::default(),
            pending: Cell::default(),
            changing: Cell::default(),
            capture: Cell::default(),
            stamp: Cell::new(Default::default()),
            frames: vec![Cell::default(); 12].into_boxed_slice(),
            edges: Cell::new(Default::default()),
            hot: Cell::new(Default::default()),
            bounds: Cell::new(Default::default()),
            arranging: Cell::new(Default::default()),
            ready: Cell::new(Default::default()),
            shown: Cell::new(Default::default()),
            count: Cell::new(Default::default()),
            dragging: Cell::new(Default::default()),
            mode: Cell::new(Default::default()),
            subject: Cell::new(Default::default()),
            start: Cell::new(Default::default()),
            weights: Cell::new(Default::default()),
            initial: Cell::new(Default::default()),
            drop: Cell::new(Default::default()),
            dst_side: Cell::new(Default::default()),
            dst_group: Cell::new(Default::default()),
            dst_kind: Cell::new(Default::default()),
        }
    }
}
impl DockUI {
    fn reset(&self) {
        self.layout.take();
        self.capture.take();
        self.stamp.set(Default::default());
        for slot in &self.frames {
            slot.take();
        }
        self.edges.set(Default::default());
        self.hot.set(Default::default());
        self.bounds.set(Default::default());
        self.arranging.set(Default::default());
        self.ready.set(Default::default());
        self.shown.set(Default::default());
        self.count.set(Default::default());
        self.dragging.set(Default::default());
        self.mode.set(Default::default());
        self.subject.set(Default::default());
        self.start.set(Default::default());
        self.weights.set(Default::default());
        self.initial.set(Default::default());
        self.drop.set(Default::default());
        self.dst_side.set(Default::default());
        self.dst_group.set(Default::default());
        self.dst_kind.set(Default::default());
    }
}
thread_local! {
    static DOCK: Rc<DockUI> = Rc::default();
}

const DRAG_TITLE: i32 = 1;
const DRAG_WIDTH: i32 = 2;
const DRAG_HEIGHT: i32 = 3;
unsafe fn control(
    parent: *mut c_void,
    cls: *mut u16,
    label: *mut u16,
    style: u32,
    id0: i32,
) -> *mut c_void {
    let h: *mut c_void = CreateWindowExW(
        0u32,
        cls,
        label,
        ((1073741824 | 67108864) as u32) | style,
        0,
        0,
        1,
        1,
        parent,
        (id0 as i64) as *mut c_void,
        app().instance.get(),
        null_mut::<c_void>(),
    );
    if !h.is_null() {
        SendMessageW(h, 48u32, app().font.get() as u64, 0i64);
    }
    return h;
}

impl DockUI {
    // Only short synchronous queries and edits borrow the tree. Each
    // Windows call uses an independent value, never a borrowed child.
    fn read<R>(&self, query: impl FnOnce(PlanRef<'_>) -> R) -> R {
        let layout = self.layout.borrow();
        query(layout.as_ref().map_or(PlanRef::empty(), json::Owned::view))
    }

    fn edit<R>(&self, operation: impl FnOnce(PlanEdit<'_>) -> R) -> R {
        let mut layout = self.layout.borrow_mut();
        operation(
            layout
                .as_mut()
                .map_or_else(PlanEdit::missing, json::Owned::edit),
        )
    }

    fn load(&self, raw: PlanRef<'_>, dropdown: bool) {
        let mut layout = normalized_layout(raw);
        if dropdown {
            show_panel(layout.edit(), P_PALETTE, false);
        }
        self.layout.replace(Some(layout));
    }

    fn current(&self, ticket: u64) -> bool {
        ticket != 0 && self.ready.get() && self.generation.get() == ticket
    }

    fn interactive(&self) -> bool {
        self.ready.get() && !self.arranging.get()
    }

    fn active_frames(&self) -> &[Cell<Frame>] {
        &self.frames[..(self.count.get() as usize).min(self.frames.len())]
    }

    fn frame(&self, ticket: u64, matches: impl Fn(Frame) -> bool) -> Option<Frame> {
        if !self.current(ticket) {
            return None;
        }
        self.active_frames()
            .iter()
            .map(Cell::get)
            .find(|&f| matches(f))
    }

    fn split_pair(&self, index: i32) -> Option<[Frame; 2]> {
        let start = usize::try_from(index).ok()?;
        let [a, b, ..] = self.active_frames().get(start..)? else {
            return None;
        };
        let [a, b] = [a.get(), b.get()];
        (!a.rail && !b.rail && a.side == b.side && a.group != b.group).then_some([a, b])
    }

    fn resize_pair(&self, [a, b]: [Frame; 2], weights: [f64; 2]) {
        self.edit(|mut layout| {
            let mut side = side_mut(&mut layout, a.side);
            let mut groups = side.field(c"groups");
            groups.at(a.group).set_number(c"size", weights[0]);
            groups.at(b.group).set_number(c"size", weights[1]);
        });
    }
}

fn next_dock_ticket() -> Option<u64> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.try_update(Ordering::Relaxed, Ordering::Relaxed, |ticket| {
        ticket.checked_add(1)
    })
    .ok()
}

struct Arrangement<'a> {
    dock: &'a DockUI,
    ticket: u64,
}

impl<'a> Arrangement<'a> {
    fn begin(dock: &'a DockUI) -> Option<Self> {
        if !dock.ready.get() || dock.arranging.replace(true) {
            return None;
        }
        Some(Self {
            dock,
            ticket: dock.generation.get(),
        })
    }

    fn current(&self) -> bool {
        self.dock.current(self.ticket)
    }

    /// # Safety
    /// The control is null or belongs to this layout on the editor thread.
    unsafe fn position(&self, h: *mut c_void, x: i32, y: i32, w: i32, height: i32, show: bool) {
        if h.is_null() || !self.current() {
            return;
        }
        if show {
            MoveWindow(h, x, y, w.max(1), height.max(1), 1);
        }
        if self.current() {
            ShowWindow(h, if show { 8 } else { 0 });
        }
    }
}

impl Drop for Arrangement<'_> {
    fn drop(&mut self) {
        if self.dock.generation.get() == self.ticket {
            self.dock.arranging.set(false);
        }
    }
}

unsafe fn apply_change(remember: bool) {
    let dock = DOCK.with(Rc::clone);
    if !dock.interactive() {
        return;
    }
    let ticket = dock.generation.get();
    app().side.set(true);
    {
        // SAFETY: the owner thread edits preferences only until the first
        // operation that can dispatch a window message.
        let mut prefs = unsafe { PlanEdit::from_raw(app().prefs.get()) };
        prefs.set_flag(c"showSidebar", true);
        if remember {
            if let Some(saved) = dock.read(|layout| layout.duplicate()) {
                prefs.replace(c"sideWindows", saved);
                dock.stamp.set(prefs.view().field(c"sideWindows").stamp(0));
            }
        }
    }
    if remember {
        SetTimer(app().main.get(), 8, 300, None);
    }
    if dock.current(ticket) {
        arrange_windows();
    }
    if remember && dock.current(ticket) {
        update_ui();
    }
}

#[no_mangle]
pub extern "C" fn panel_visible(index: i32) -> bool {
    editor_available()
        && DOCK.with(|dock| {
            dock.ready.get()
                && app().side.get()
                && dock.read(|layout| panel_is_visible(layout, index))
        })
}

#[no_mangle]
pub unsafe extern "C" fn panel(index: i32) {
    let dock = DOCK.with(Rc::clone);
    if !dock.interactive() || !dock.edit(|layout| show_panel(layout, index, true)) {
        return;
    }
    let ticket = dock.generation.get();
    apply_change(true);
    if dock.current(ticket) {
        browser_refresh(index, true);
    }
}

/// # Safety
/// The editor owns the dock windows, their browser state and timers.
/// Refresh can invalidate a path borrowed from another browser. Take
/// the name before sending any messages and verify the same dock is live.
pub unsafe fn reveal_panel(index: i32, folder: &CStr) {
    if !on_editor_thread() || !(0..PANEL_COUNT).contains(&index) {
        return;
    }
    let folder = bounded_label(&[folder], 1023);
    let ticket = DOCK.with(|dock| dock.generation.get());
    unsafe { panel(index) };
    if DOCK.with(|dock| dock.current(ticket)) && panel_visible(index) {
        unsafe { reveal_in_browser(index, &folder) };
    }
}

/// # Safety
/// The UI thread supplies its current browser. A non-null folder must
/// be terminated and readable until copied.
#[no_mangle]
pub unsafe extern "C" fn panel_reveal(index: i32, folder: *mut i8) {
    if !on_editor_thread() {
        return;
    }
    let folder = if folder.is_null() {
        c""
    } else {
        unsafe { CStr::from_ptr(folder) }
    };
    let copy = bounded_label(&[folder], 1023);
    unsafe { reveal_panel(index, &copy) };
}

#[no_mangle]
pub unsafe extern "C" fn panel_close(index: i32) {
    let dock = DOCK.with(Rc::clone);
    if dock.interactive() && dock.edit(|layout| show_panel(layout, index, false)) {
        apply_change(true);
    }
}

#[no_mangle]
pub unsafe extern "C" fn panel_width(index: i32, width: i32) {
    let dock = DOCK.with(Rc::clone);
    if !dock.interactive() || !panel_visible(index) {
        return;
    }
    let changed = dock.edit(|layout| {
        let Some(pos) = find_panel(layout.view(), panel_key(index)) else {
            return false;
        };
        if side_at(layout.view(), pos.side).num(c"width") == width as f64 {
            return false;
        }
        set_width(layout, pos.side, width);
        true
    });
    if changed {
        apply_change(true);
    }
}

unsafe fn restore_panels() {
    let dock = DOCK.with(Rc::clone);
    if !dock.interactive() {
        return;
    }
    let dropdown = PlanRef::from_raw(app().prefs.get()).is(c"toolbarMode", c"dropdown");
    dock.load(PlanRef::empty(), dropdown);
    apply_change(true);
}

#[no_mangle]
pub unsafe extern "C" fn dock_command(cmd: i32) -> bool {
    let mut index = cmd.saturating_sub(DOCK_FIRST);
    if cmd == TOOLS_PANEL {
        index = P_PALETTE;
    }
    if cmd == DOCK_RESTORE {
        restore_panels();
        return true;
    }
    if index < 0 || index >= PANEL_COUNT {
        return false;
    }
    if panel_visible(index) {
        panel_close(index);
    } else {
        panel(index);
    }
    return true;
}

pub(crate) fn panel_actions(commands: &mut CommandState) {
    if !DOCK.with(|dock| dock.ready.get()) {
        return;
    }
    commands
        .checked
        .extend((0..PANEL_COUNT).map(|i| (DOCK_FIRST + i, panel_visible(i))));
    commands
        .checked
        .push((TOOLS_PANEL, panel_visible(P_PALETTE)));
}

/// # Safety
/// Borrow the current menu on the editor thread.
#[no_mangle]
pub unsafe extern "C" fn dock_check(menu: *mut c_void) {
    if !on_editor_thread() || menu.is_null() {
        return;
    }
    let mut commands = CommandState::default();
    panel_actions(&mut commands);
    unsafe { commands.apply(menu) };
}

#[no_mangle]
pub unsafe extern "C" fn dock_refresh(model: bool) {
    let dock = DOCK.with(Rc::clone);
    if !dock.ready.get() || (dock.arranging.get() as i32) != 0 || (visiting_specs() as i32) != 0 {
        return;
    }
    {
        let mut i: i32 = 0;
        while i < PANEL_COUNT {
            if dock.shown.get()[i as usize] {
                browser_refresh(i, model);
            }
            i += 1;
        }
    }
}

/// # Safety
/// A non-null pointer is readable until the native message is copied.
#[no_mangle]
pub unsafe extern "C" fn dock_input(m: *mut tagMSG) -> bool {
    if m.is_null() || !on_editor_thread() {
        return false;
    }
    unsafe { route_dock_input(m.read_unaligned()) }
}

/// # Safety
/// The editor thread supplies a genuine message for its current dock.
pub unsafe fn route_dock_input(event: tagMSG) -> bool {
    if !on_editor_thread() {
        return false;
    }
    let dock = DOCK.with(Rc::clone);
    if dock.mode.get() != 0 && event.message == 256 && event.wParam == 27 {
        unsafe { stop_drag(false) };
        return true;
    }
    dock.ready.get() && unsafe { route_browser_key(event) }
}

unsafe fn window_menu(f: Frame, p: i32, screen: tagPOINT) {
    let dock = DOCK.with(Rc::clone);
    let ticket = dock.generation.get();
    let Some(menu) = ToolMenu::new() else {
        return;
    };
    menu.checked_command(1, wide_str!("Dock Left"), f.side != 0, f.side == 0);
    menu.checked_command(2, wide_str!("Dock Right"), f.side == 0, f.side != 0);
    menu.checked_command(3, wide_str!("Auto Hide"), true, f.rail);
    menu.separator();
    if f.n > 1 {
        menu.command(6, wide_str!("Split Above"), true);
        menu.command(7, wide_str!("Split Below"), true);
    }
    if dock.read(|layout| groups_at(layout, f.side).count()) > 1 {
        menu.command(8, wide_str!("Group with Other Tabs"), true);
    }
    menu.command(4, wide_str!("Close"), true);
    menu.separator();
    menu.command(5, wide_str!("Restore Side Windows"), true);
    let cmd = unsafe { menu.choose(app().main.get(), screen) };
    if cmd == 0 || !dock.interactive() || dock.frame(ticket, |now| f.matches(now)).is_none() {
        return;
    }
    if cmd == 5 {
        restore_panels();
        return;
    }
    dock.edit(|mut layout| match cmd {
        1 | 2 => {
            move_panel(layout, p, cmd - 1, -1, DOCK_END);
        }
        3 => side_mut(&mut layout, f.side).set_flag(c"collapsed", !f.rail),
        4 => {
            show_panel(layout, p, false);
        }
        8 => {
            move_panel(layout, p, f.side, i32::from(f.group == 0), DOCK_TAB);
        }
        6 | 7 => {
            move_panel(
                layout,
                p,
                f.side,
                f.group,
                if cmd == 6 { DOCK_ABOVE } else { DOCK_BELOW },
            );
        }
        _ => {}
    });
    apply_change(true);
}

unsafe fn drop_border() {
    let dock = DOCK.with(Rc::clone);
    let mut rect = dock.drop.get();
    let main = app().main.get();
    if IsRectEmpty(&mut rect) == 0 && IsWindowVisible(main) != 0 {
        let dc = GetDCEx(main, null_mut(), 2 | 32);
        if !dc.is_null() {
            DrawFocusRect(dc, &mut rect);
            ReleaseDC(main, dc);
        }
    }
}

fn contains(r: tagRECT, pt: tagPOINT) -> bool {
    (r.left..r.right).contains(&pt.x) && (r.top..r.bottom).contains(&pt.y)
}

fn drag_location(dock: &DockUI, pt: tagPOINT) -> Option<(i32, i32, i32, tagRECT)> {
    let mut bounds = dock.bounds.get();
    if !contains(bounds, pt) {
        return None;
    }
    for f in dock.active_frames().iter().map(Cell::get) {
        let mut rect = f.area;
        if !contains(rect, pt) {
            continue;
        }
        let h = rect.bottom.saturating_sub(rect.top);
        let kind = if pt.y < rect.top + h / 4 {
            rect.bottom -= h / 2;
            DOCK_ABOVE
        } else if pt.y > rect.bottom - h / 4 {
            rect.top += h / 2;
            DOCK_BELOW
        } else {
            DOCK_TAB
        };
        return Some((f.side, f.group, kind, rect));
    }
    if pt.x > bounds.left.saturating_add(ui_px(48)) && pt.x < bounds.right.saturating_sub(ui_px(48))
    {
        return None;
    }
    let side = i32::from(i64::from(pt.x) > (i64::from(bounds.left) + i64::from(bounds.right)) / 2);
    if side == 0 {
        bounds.right = bounds.left.saturating_add(ui_px(170))
    } else {
        bounds.left = bounds.right.saturating_sub(ui_px(170))
    }
    Some((side, -1, DOCK_END, bounds))
}

unsafe fn drag_target(pt: tagPOINT) {
    let dock = DOCK.with(Rc::clone);
    drop_border();
    dock.drop.set(tagRECT::default());
    dock.dst_side.set(-1);
    if let Some((side, group, kind, bounds)) = drag_location(&dock, pt) {
        dock.dst_side.set(side);
        dock.dst_group.set(group);
        dock.dst_kind.set(kind);
        dock.drop.set(bounds);
        drop_border();
    }
}

unsafe fn start_drag(h: *mut c_void, mode: i32, index: i32, pt: tagPOINT) {
    let dock = DOCK.with(Rc::clone);
    if !dock.interactive() || dock.mode.get() != 0 || h.is_null() {
        return;
    }
    match mode {
        DRAG_WIDTH if (0..=1).contains(&index) => {
            dock.initial
                .set(dock.read(|layout| side_at(layout, index).num(c"width") as i32));
        }
        DRAG_HEIGHT => {
            let Some([a, b]) = dock.split_pair(index) else {
                return;
            };
            dock.initial.set(a.area.bottom.saturating_sub(a.area.top));
            dock.weights.set(dock.read(|layout| {
                let groups = groups_at(layout, a.side);
                [a, b].map(|f| groups.at(f.group).num(c"size"))
            }));
        }
        DRAG_TITLE if !panel_key(index).is_empty() => {}
        _ => return,
    }
    dock.mode.set(mode);
    dock.dragging.set(0);
    dock.start.set(pt);
    dock.subject.set(index);
    dock.dst_side.set(-1);
    dock.capture.set(h);
    SetCapture(h);
    if dock.capture.get() == h && GetCapture() != h {
        dock.mode.set(0);
        dock.capture.set(null_mut());
    }
}

unsafe fn move_drag(pt: tagPOINT) {
    let dock = DOCK.with(Rc::clone);
    let dx = pt.x.saturating_sub(dock.start.get().x);
    let dy = pt.y.saturating_sub(dock.start.get().y);
    let index = dock.subject.get();
    match dock.mode.get() {
        DRAG_TITLE => {
            if dock.dragging.get() == 0
                && dx.unsigned_abs().saturating_add(dy.unsigned_abs()) < ui_px(6) as u32
            {
                return;
            }
            dock.dragging.set(1);
            drag_target(pt);
            if dock.dst_side.get() < 0 {
                SystemCursor::Forbidden
            } else {
                SystemCursor::Move
            }
            .show();
        }
        DRAG_WIDTH => {
            let delta = ui_units(if index != 0 { dx.saturating_neg() } else { dx });
            dock.edit(|layout| set_width(layout, index, dock.initial.get().saturating_add(delta)));
            apply_change(false);
        }
        DRAG_HEIGHT => {
            let Some([a, b]) = dock.split_pair(index) else {
                return;
            };
            let height = b
                .area
                .bottom
                .saturating_sub(a.area.top)
                .saturating_sub(ui_px(5));
            if height < ui_px(80) {
                return;
            }
            let h = height as f64;
            let min = (ui_px(80) as f64).min(h * 0.3);
            let share = ((dock.initial.get() as f64 + dy as f64).clamp(min, h - min)) / h;
            let [first, second] = dock.weights.get();
            dock.resize_pair(
                [a, b],
                [share, 1. - share].map(|part| ((first + second) * part).clamp(0.051, 19.99)),
            );
            apply_change(false);
        }
        _ => {}
    }
}

unsafe fn stop_drag(mut commit: bool) {
    let dock = DOCK.with(Rc::clone);
    // End the gesture before releasing capture. Windows sends
    // WM_CAPTURECHANGED synchronously, sometimes to another control.
    let mode = dock.mode.replace(0);
    if mode == 0 {
        return;
    }
    let ticket = dock.generation.get();
    let capture = dock.capture.replace(null_mut());
    let dragging = dock.dragging.replace(0) != 0;
    let subject = dock.subject.get();
    if mode == DRAG_TITLE {
        drop_border();
        dock.drop.set(tagRECT::default());
        if commit && dragging && dock.dst_side.get() >= 0 {
            dock.edit(|layout| {
                move_panel(
                    layout,
                    subject,
                    dock.dst_side.get(),
                    dock.dst_group.get(),
                    dock.dst_kind.get(),
                )
            });
        } else if commit && !dragging {
            dock.edit(|layout| show_panel(layout, subject, true));
        } else {
            commit = false
        }
    } else if !commit {
        if mode == DRAG_WIDTH {
            dock.edit(|layout| set_width(layout, subject, dock.initial.get()));
        } else if let Some(pair) = dock.split_pair(subject) {
            dock.resize_pair(pair, dock.weights.get());
        }
    }
    if !capture.is_null() && GetCapture() == capture {
        ReleaseCapture();
    }
    if dock.current(ticket) && (commit || mode != DRAG_TITLE) {
        apply_change(commit);
    }
}

unsafe fn handle_drag(h: *mut c_void, msg: u32, pt: tagPOINT) -> bool {
    let dock = DOCK.with(Rc::clone);
    if dock.mode.get() == 0 || h != dock.capture.get() {
        return false;
    }
    if msg == 533 || msg == 31 {
        stop_drag(false);
        return true;
    }
    if h != GetCapture() {
        return false;
    }
    match msg {
        512 => move_drag(pt),
        514 => stop_drag(true),
        _ => return false,
    }
    true
}

unsafe extern "C" fn sash_proc(
    h: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    sid: u64,
    ticket: u64,
) -> i64 {
    let dock = DOCK.with(Rc::clone);
    let width = sid == 1;
    if !dock.current(ticket) {
        return DefSubclassProc(h, msg, wp, lp);
    }
    let index = if width {
        dock.edges.get().iter().position(|&edge| edge == h)
    } else {
        dock.active_frames()
            .iter()
            .position(|slot| slot.get().split == h)
    };
    let Some(index) = index else {
        return DefSubclassProc(h, msg, wp, lp);
    };
    let mut pt = tagPOINT::from_message(lp);
    if msg == 513 || msg == 512 {
        MapWindowPoints(h, app().main.get(), &mut pt, 1);
        if msg == 513 && dock.current(ticket) {
            start_drag(
                h,
                if width { DRAG_WIDTH } else { DRAG_HEIGHT },
                index as i32,
                pt,
            );
            return 0;
        }
    }
    if handle_drag(h, msg, pt) {
        return 0;
    }
    sash_default(h, msg, wp, lp, width)
}

unsafe fn tab_hit(f: Frame, h: *mut c_void, pt: tagPOINT) -> i32 {
    if h != f.tabs {
        return f.active;
    }
    let mut hit = tagTCHITTESTINFO {
        pt,
        ..Default::default()
    };
    let i = SendMessageW(h, 4864 + 13, 0, &raw mut hit as i64);
    f.panels().get(i as usize).copied().unwrap_or(-1)
}

unsafe extern "C" fn dock_drag(
    h: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    _sid: u64,
    ticket: u64,
) -> i64 {
    let dock = DOCK.with(Rc::clone);
    let Some(f) = dock.frame(ticket, |f| f.title == h || f.tabs == h) else {
        return DefSubclassProc(h, msg, wp, lp);
    };
    let mut pt = tagPOINT::from_message(lp);
    if msg == 123 {
        let p = if pt.x == -1 && pt.y == -1 {
            GetCursorPos(&mut pt);
            f.active
        } else {
            let mut local = pt;
            ScreenToClient(h, &mut local);
            tab_hit(f, h, local)
        };
        if p >= 0 && dock.current(ticket) && dock.interactive() {
            window_menu(f, p, pt);
        }
        return 0;
    }
    if msg == 513 || msg == 519 || msg == 512 {
        let p = tab_hit(f, h, pt);
        MapWindowPoints(h, app().main.get(), &mut pt, 1);
        if !dock.current(ticket) {
            return 0;
        }
        if msg == 519 && p >= 0 {
            panel_close(p);
            return 0;
        }
        if msg == 513 && p >= 0 {
            start_drag(h, DRAG_TITLE, p, pt);
            return 0;
        }
    }
    if handle_drag(h, msg, pt) {
        return 0;
    }
    DefSubclassProc(h, msg, wp, lp)
}

const RAIL_TAB: i32 = 20;
/// # Safety
/// Read the live desktop font on the editor thread.
unsafe fn label_font(right: bool) -> Option<gdi::UiFont> {
    let mut font = tagLOGFONTW::default();
    // SAFETY: this is the complete writable LOGFONTW descriptor for
    // the current HFONT. GDI retains neither the output nor its address.
    unsafe {
        GetObjectW(
            app().font.get(),
            size_of::<tagLOGFONTW>() as i32,
            (&raw mut font).cast(),
        );
    }
    font.lfEscapement = if right { -900 } else { 900 };
    font.lfOrientation = font.lfEscapement;
    font.lfHeight = -ui_px(12);
    gdi::UiFont::from_logfont(font)
}

struct RailTab {
    right: bool,
    hot: bool,
    pressed: bool,
    focus: bool,
    label: &'static [u16],
    font: Option<gdi::UiFont>,
    icon: Option<ActionIcon>,
}

impl RailTab {
    fn draw(&self, dc: &mut gdi::SavedDc, r: tagRECT) {
        let colors = ui_colors();
        dc.fill(r, colors.border);
        let pad = ui_px(1);
        let r = tagRECT {
            left: r.left.saturating_add(pad),
            top: r.top.saturating_add(pad),
            right: r.right.saturating_sub(pad),
            bottom: r.bottom.saturating_sub(pad),
        };
        dc.fill(
            r,
            if self.pressed {
                colors.pressed
            } else if self.hot {
                colors.hover
            } else {
                colors.inactive
            },
        );
        if self.focus {
            dc.focus_rectangle(r);
        }
        let height = r.bottom.saturating_sub(r.top);
        let center =
            |extra: i32| ((i64::from(r.left) + i64::from(r.right) + i64::from(extra)) / 2) as i32;
        if let Some(icon) = &self.icon {
            let y = if height < ui_px(32) {
                ((i64::from(r.top) + i64::from(r.bottom) - i64::from(ui_px(16))) / 2) as i32
            } else if self.right {
                r.top.saturating_add(ui_px(5))
            } else {
                r.bottom.saturating_sub(ui_px(21))
            };
            icon.draw(dc, center(-ui_px(16)), y);
        }
        let Some(font) = &self.font else {
            return;
        };
        dc.transparent();
        let Some(mut line) = dc.font(font) else {
            return;
        };
        line.style(colors.text, 0, None);
        let Some(extent) = line.measure(self.label) else {
            return;
        };
        let x = center(if self.right {
            extent.cy
        } else {
            extent.cy.saturating_neg()
        });
        let y = if self.right {
            r.top.saturating_add(ui_px(25))
        } else {
            r.bottom.saturating_sub(ui_px(25))
        };
        line.clipped(tagPOINT { x, y }, r, self.label);
    }
}

unsafe fn draw_rail(ticket: u64, f: Frame, p: i32, d: tagDRAWITEMSTRUCT) {
    let dock = DOCK.with(Rc::clone);
    let Some(panel) = PANELS.get(p as usize) else {
        return;
    };
    let height = d
        .rcItem
        .bottom
        .saturating_sub(d.rcItem.top)
        .saturating_sub(2 * ui_px(1));
    let icon = if height >= ui_px(16) {
        let key = bounded_label(&[c"window.side.", panel.id], 79);
        unsafe { ActionIcon::load(&key) }
    } else {
        None
    };
    // Loading the icon can dispatch. Ignore a paint for a retired frame.
    if dock
        .frame(ticket, |now| {
            now.host == f.host && now.buttons.get(p as usize) == Some(&d.hwndItem)
        })
        .is_none()
    {
        return;
    }
    let right = f.side != 0;
    let tab = RailTab {
        right,
        hot: d.hwndItem == dock.hot.get(),
        pressed: d.itemState & 1 != 0,
        focus: d.itemState & 16 != 0,
        label: wide_content(panel.title),
        icon,
        font: if height >= ui_px(40) {
            unsafe { label_font(right) }
        } else {
            None
        },
    };
    // SAFETY: the control lends its DC until WM_DRAWITEM returns. The
    // saved level and text selection drop before the custom font.
    let Some(mut state) = (unsafe { gdi::SavedDc::save(d.hDC) }) else {
        return;
    };
    tab.draw(&mut state, d.rcItem);
}

unsafe extern "C" fn rail_proc(
    h: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    sid: u64,
    ref_: u64,
) -> i64 {
    let dock = DOCK.with(Rc::clone);
    let p = sid as i32;
    let Some(f) = dock.frame(ref_, |f| f.buttons.get(sid as usize) == Some(&h)) else {
        return DefSubclassProc(h, msg, wp, lp);
    };
    if msg == 512u32 && dock.hot.get() != h {
        if !dock.hot.get().is_null() {
            InvalidateRect(dock.hot.get(), null_mut::<tagRECT>(), 0);
        }
        dock.hot.set(h);
        let mut track: tagTRACKMOUSEEVENT = tagTRACKMOUSEEVENT {
            cbSize: (size_of::<tagTRACKMOUSEEVENT>() as u32),
            dwFlags: 2u32,
            hwndTrack: h,
            dwHoverTime: 0u32,
        };
        TrackMouseEvent(&raw mut track);
        InvalidateRect(h, null_mut::<tagRECT>(), 0);
    }
    if (msg == 675u32 || (msg == 24u32 && wp == 0) || msg == 130u32) && dock.hot.get() == h {
        dock.hot.set(null_mut::<c_void>());
        InvalidateRect(h, null_mut::<tagRECT>(), 0);
    }
    if msg == 123u32 {
        let mut pt: tagPOINT = tagPOINT::from_message(lp);
        if pt.x == (-1i32) && pt.y == (-1i32) {
            pt = tagPOINT::default();
            ClientToScreen(h, &raw mut pt);
        }
        if dock.interactive() && f.rail && f.panels().contains(&p) {
            window_menu(f, p, pt);
        }
        return 0i64;
    }
    if msg == 519u32 && f.rail && f.panels().contains(&p) {
        panel_close(p);
        return 0i64;
    }
    return DefSubclassProc(h, msg, wp, lp);
}

impl Frame {
    fn panels(&self) -> &[i32] {
        &self.ids[..(self.n as usize).min(self.ids.len())]
    }

    fn matches(&self, other: Self) -> bool {
        self.host == other.host
            && self.side == other.side
            && self.group == other.group
            && self.active == other.active
            && self.rail == other.rail
            && self.panels() == other.panels()
    }
}

unsafe extern "C" fn dock_host(
    h: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    _sid: u64,
    ticket: u64,
) -> i64 {
    let dock = DOCK.with(Rc::clone);
    let Some(f) = dock.frame(ticket, |f| f.host == h) else {
        return DefSubclassProc(h, msg, wp, lp);
    };
    if msg == 43 && (RAIL_TAB as u64..(RAIL_TAB + PANEL_COUNT) as u64).contains(&wp) && lp != 0 {
        // SAFETY: WM_DRAWITEM supplies a DRAWITEMSTRUCT for this dispatch.
        let draw = unsafe { (lp as *const tagDRAWITEMSTRUCT).read_unaligned() };
        let p = wp as i32 - RAIL_TAB;
        if !draw.hwndItem.is_null() && f.buttons.get(p as usize) == Some(&draw.hwndItem) {
            unsafe { draw_rail(ticket, f, p, draw) };
            return 1;
        }
    }
    if msg == 273 && dock.interactive() && lp != 0 && (wp >> 16) as u16 == 0 {
        let p = wp as u16 as i32 - RAIL_TAB;
        let control = lp as *mut c_void;
        if f.rail && f.panels().contains(&p) && f.buttons.get(p as usize) == Some(&control) {
            panel(p);
            return 0;
        }
        if control == f.close {
            panel_close(f.active);
            return 0;
        }
        if control == f.hide {
            dock.edit(|mut layout| side_mut(&mut layout, f.side).set_flag(c"collapsed", !f.rail));
            apply_change(true);
            return 0;
        }
    }
    if msg == 78 && dock.interactive() && lp != 0 {
        // SAFETY: only the WM_NOTIFY header is needed, before any send.
        let n = lp as *const tagNMHDR;
        if (*n).hwndFrom == f.tabs && (*n).code == -551i32 as u32 && !f.tabs.is_null() {
            let index = SendMessageW(f.tabs, 4864 + 11, 0, 0) as usize;
            if let Some(&p) = f.panels().get(index) {
                if dock.frame(ticket, |now| f.matches(now)).is_some() {
                    panel(p);
                }
            }
            return 0;
        }
    }
    DefSubclassProc(h, msg, wp, lp)
}

impl Arrangement<'_> {
    // Windows keeps only the lifetime ticket. Each callback must find its
    // own handle among the current frames on this thread.
    unsafe fn make_frame(&self, slot: &Cell<Frame>) -> Option<Frame> {
        let mut f = slot.get();
        if !f.host.is_null() {
            return Some(f);
        }
        f.host = control(
            app().main.get(),
            wide_ptr!("STATIC"),
            wide_ptr!(""),
            33554432 | 256,
            0,
        );
        slot.set(f);
        if !self.current() || f.host.is_null() {
            return None;
        }
        SetWindowSubclass(f.host, dock_host, 1, self.ticket);
        f.title = control(
            f.host,
            wide_ptr!("STATIC"),
            wide_ptr!(""),
            512 | 256 | 16384 | 12 | 128,
            1,
        );
        f.tabs = control(
            f.host,
            wide_ptr!("SysTabControl32"),
            wide_ptr!(""),
            32768,
            2,
        );
        if !self.current() {
            return None;
        }
        SendMessageW(f.tabs, 4864 + 43, 0, 5 | (3 << 16));
        SetWindowSubclass(f.title, dock_drag, 1, self.ticket);
        SetWindowSubclass(f.tabs, dock_drag, 1, self.ticket);
        f.close = control(f.host, wide_ptr!("BUTTON"), wide_ptr!("×"), 0, 3);
        f.hide = control(f.host, wide_ptr!("BUTTON"), wide_ptr!(""), 0, 4);
        f.tips = CreateWindowExW(
            0,
            wide_ptr!("tooltips_class32"),
            null_mut(),
            2147483648 | 1,
            i32::MIN,
            i32::MIN,
            i32::MIN,
            i32::MIN,
            f.host,
            null_mut(),
            app().instance.get(),
            null_mut(),
        );
        control_tip(f.tips, f.host, f.close, wide_ptr!("Close"));
        control_tip(
            f.tips,
            f.host,
            f.hide,
            wide_ptr!("Auto Hide (collapse to the edge)"),
        );
        if !self.current() {
            return None;
        }
        f.split = control(app().main.get(), wide_ptr!("STATIC"), wide_ptr!(""), 256, 0);
        slot.set(f);
        if !self.current() {
            return None;
        }
        SetWindowSubclass(f.split, sash_proc, 2, self.ticket);
        theme_apply(f.host);
        self.current().then_some(f)
    }

    unsafe fn layout_tabs(&self, f: &mut Frame, group: &DockGroup) {
        let mut prev = SendMessageW(f.tabs, 4864 + 4, 0, 0).max(0) as usize;
        let mut active = 0;
        for (i, &p) in group.panels.iter().enumerate() {
            if !self.current() {
                return;
            }
            if p == group.active {
                active = i
            }
            if i >= prev || f.ids[i] != p {
                let mut item = tagTCITEMW {
                    mask: 1,
                    pszText: PANELS[p as usize].label.as_ptr().cast_mut(),
                    ..Default::default()
                };
                SendMessageW(
                    f.tabs,
                    4864 + if i >= prev { 62 } else { 61 },
                    i as u64,
                    &raw mut item as i64,
                );
            }
            f.ids[i] = p;
        }
        f.n = group.panels.len() as i32;
        while prev > group.panels.len() && self.current() {
            prev -= 1;
            if SendMessageW(f.tabs, 4864 + 8, prev as u64, 0) == 0 {
                break;
            }
        }
        if self.current()
            && SendMessageW(f.tabs, 4864 + 11, 0, 0) != active as i64
            && self.current()
        {
            SendMessageW(f.tabs, 4864 + 12, active as u64, 0);
        }
    }

    unsafe fn display_rail(&self, slot: &Cell<Frame>, f: &mut Frame, w: i32, h: i32) {
        let mut show = [false; PANEL_COUNT as usize];
        let mut top = ui_px(2);
        if f.rail {
            for i in 0..f.n as usize {
                if !self.current() {
                    return;
                }
                let p = f.ids[i];
                show[p as usize] = true;
                let mut button = f.buttons[p as usize];
                if button.is_null() {
                    button = control(
                        f.host,
                        wide_ptr!("BUTTON"),
                        panel_title(p),
                        11 | 65536,
                        RAIL_TAB + p,
                    );
                    if button.is_null() || !self.current() {
                        continue;
                    }
                    f.buttons[p as usize] = button;
                    slot.set(*f);
                    SetWindowSubclass(button, rail_proc, p as u64, self.ticket);
                    theme_control(button);
                    control_tip(f.tips, f.host, button, panel_title(p));
                }
                let span = ui_px(36 + 7 * wide_content(panel_name(p)).len() as i32)
                    .min((h - top) / (f.n - i as i32));
                self.position(
                    button,
                    ui_px(1),
                    top,
                    w - ui_px(2),
                    span - ui_px(2),
                    span > ui_px(2),
                );
                top += span;
            }
        }
        for (button, shown) in f.buttons.into_iter().zip(show) {
            if self.current() && !button.is_null() && !shown {
                ShowWindow(button, 0);
            }
        }
    }

    unsafe fn layout_frame(
        &self,
        group: &DockGroup,
        side: i32,
        mut r: tagRECT,
        rail: bool,
        divider: bool,
    ) {
        let dock = self.dock;
        let index = dock.count.get();
        let Some(slot) = dock.frames.get(index as usize) else {
            return;
        };
        dock.count.set(index + 1);
        let Some(mut f) = self.make_frame(slot) else {
            return;
        };
        f.area = r;
        f.active = group.active;
        f.side = side;
        f.group = group.index;
        f.rail = rail;
        self.layout_tabs(&mut f, group);
        if !self.current() {
            return;
        }
        slot.set(f);
        let w = r.right - r.left;
        let h = r.bottom - r.top;
        let top = if rail {
            ui_px(25)
        } else {
            h.min(ui_px(if f.n > 1 { 53 } else { 26 }))
        };
        SetWindowTextW(f.title, panel_title(f.active));
        if !self.current() {
            return;
        }
        SetWindowTextW(
            f.hide,
            if side != 0 {
                wide_ptr!("›")
            } else {
                wide_ptr!("‹")
            },
        );
        self.position(f.title, ui_px(5), 0, w - ui_px(59), ui_px(25), !rail);
        self.position(
            f.close,
            w - ui_px(25),
            ui_px(1),
            ui_px(23),
            ui_px(23),
            !rail,
        );
        self.position(f.hide, w - ui_px(50), ui_px(1), ui_px(23), ui_px(23), !rail);
        self.display_rail(slot, &mut f, w, h);
        self.position(
            f.tabs,
            ui_px(1),
            ui_px(26),
            w - ui_px(2),
            ui_px(27),
            !rail && f.n > 1,
        );
        self.position(f.host, r.left, r.top, w, if rail { h } else { top }, true);
        self.position(f.split, r.left, r.bottom, w, ui_px(5), !rail && divider);
        if self.current() && !rail && w > 0 && h > top {
            r.top += top;
            let p = f.active;
            browser_init(p, app().main.get());
            if !self.current() {
                return;
            }
            browser_position(p, r, true);
            if self.current() && !dock.shown.get()[p as usize] {
                browser_refresh(p, true);
            }
            dock.shown.as_array_of_cells()[p as usize].set(true);
        }
    }
}

// Layout is calculated from values, so a control can send a nested message
// without invalidating a JSON row used by the rest of the pass.
struct DockGroup {
    index: i32,
    active: i32,
    panels: Vec<i32>,
    tab_count: i32,
    size: f64,
}

impl DockGroup {
    fn share(&self, rail: bool) -> f64 {
        if rail {
            self.tab_count as f64
        } else {
            self.size
        }
    }
}

#[derive(Default)]
struct DockSide {
    groups: Vec<DockGroup>,
    rail: bool,
    width: i32,
}

impl DockSide {
    fn read(layout: PlanRef<'_>, side: i32) -> Self {
        let dock = side_at(layout, side);
        let groups: Vec<_> = dock
            .field(c"groups")
            .children()
            .enumerate()
            .filter_map(|(index, row)| {
                let active = active_panel(row)?;
                let ids = row.field(c"ids");
                Some(DockGroup {
                    index: index as i32,
                    active,
                    panels: ids
                        .children()
                        .filter_map(|v| panel_number(v.as_text()))
                        .take(PANELS.len())
                        .collect(),
                    tab_count: ids.count(),
                    size: row.num(c"size"),
                })
            })
            .take(PANELS.len())
            .collect();
        let rail = dock.flag(c"collapsed");
        let width = if groups.is_empty() {
            0
        } else if rail {
            ui_px(26)
        } else {
            ui_px(5 + dock.num(c"width") as i32)
        };
        Self {
            groups,
            rail,
            width,
        }
    }

    fn fit(sides: &mut [Self; 2], width: i32) {
        let space = width.saturating_sub(ui_px(175)).max(0);
        if sides[0].width + sides[1].width <= space {
            return;
        }
        for i in 0..2 {
            let other = sides[1 - i].width;
            let side = &mut sides[i];
            if side.width != 0 && !side.rail {
                side.width = side.width.min(ui_px(175).max(space - other));
            }
        }
        for i in 0..2 {
            if sides[0].width + sides[1].width <= space {
                break;
            }
            if sides[i].width != 0 {
                sides[i].rail = true;
                sides[i].width = ui_px(26);
            }
        }
        for i in 0..2 {
            if sides[0].width + sides[1].width <= space {
                break;
            }
            sides[i].width = 0;
        }
    }

    fn heights(&self, height: i32, gap: i32) -> Vec<i32> {
        let n = self.groups.len() as i32;
        if n == 0 {
            return Vec::new();
        }
        let mut available = (height - (n - 1) * gap).max(0);
        let min_height = ui_px(120).min(available / n);
        let mut remaining: f64 = self.groups.iter().map(|g| g.share(self.rail)).sum();
        self.groups
            .iter()
            .enumerate()
            .map(|(i, g)| {
                let share = g.share(self.rail);
                let after = n - i as i32 - 1;
                let h = if after == 0 {
                    available
                } else {
                    let portion = (available as f64 * share / remaining).round() as i32;
                    portion.clamp(min_height, available - min_height * after)
                };
                available -= h;
                remaining -= share;
                h
            })
            .collect()
    }
}

unsafe fn read_layout(dock: &DockUI) {
    let prefs = PlanRef::from_raw(app().prefs.get());
    let saved = prefs.field(c"sideWindows");
    let stamp = saved.stamp(0);
    if dock.layout.borrow().is_some() && stamp == dock.stamp.get() {
        return;
    }
    dock.stamp.set(stamp);
    dock.load(saved, prefs.is(c"toolbarMode", c"dropdown"));
}

impl Arrangement<'_> {
    unsafe fn arrange(&self, mut area: tagRECT) -> tagRECT {
        let dock = self.dock;
        read_layout(dock);
        dock.bounds.set(area);
        let mut sides = if app().side.get() {
            dock.read(|layout| [0, 1].map(|i| DockSide::read(layout, i)))
        } else {
            Default::default()
        };
        let height = area.bottom.saturating_sub(area.top).max(1);
        DockSide::fit(&mut sides, area.right.saturating_sub(area.left));
        let mut visible = [false; PANEL_COUNT as usize];
        dock.count.set(0);
        for (i, side) in sides.iter().enumerate() {
            let w = side.width;
            let x = if i != 0 {
                area.right.saturating_sub(w)
            } else {
                area.left
            };
            let edge = if w != 0 && !side.rail { ui_px(5) } else { 0 };
            self.position(
                dock.edges.get()[i],
                if i != 0 {
                    x
                } else {
                    x.saturating_add(w - edge)
                },
                area.top,
                edge,
                height,
                edge > 0,
            );
            if w == 0 {
                continue;
            }
            let left = x + if i != 0 { edge } else { 0 };
            let right = left + (w - edge);
            let mut top = area.top;
            let gap = if side.rail { 0 } else { ui_px(5) };
            for (j, (group, h)) in side
                .groups
                .iter()
                .zip(side.heights(height, gap))
                .enumerate()
            {
                if !self.current() {
                    return area;
                }
                let r = tagRECT {
                    left,
                    top,
                    right,
                    bottom: top.saturating_add(h),
                };
                self.layout_frame(group, i as i32, r, side.rail, j + 1 < side.groups.len());
                visible[group.active as usize] =
                    !side.rail && h > if group.panels.len() > 1 { 53 } else { 26 };
                top = r.bottom.saturating_add(gap);
            }
        }
        for slot in dock.frames.iter().skip(dock.count.get() as usize) {
            let f = slot.get();
            for h in [f.host, f.split] {
                if self.current() && !h.is_null() {
                    ShowWindow(h, 0);
                }
            }
        }
        for (p, show) in visible.into_iter().enumerate() {
            if !self.current() {
                return area;
            }
            if !show && dock.shown.get()[p] {
                browser_position(p as i32, tagRECT::default(), false);
            }
            dock.shown.as_array_of_cells()[p].set(show);
        }
        area.left += sides[0].width;
        area.right -= sides[1].width;
        area
    }
}

#[no_mangle]
pub unsafe extern "C" fn dock_arrange(area: tagRECT) -> tagRECT {
    let dock = DOCK.with(Rc::clone);
    let result = {
        let Some(arrangement) = Arrangement::begin(&dock) else {
            return area;
        };
        arrangement.arrange(area)
    };
    // A synchronous notification may have asked to reset these controls.
    // Finish the current send and end its borrows before destroying them.
    if let Some(restart) = dock.pending.take() {
        change_docks(&dock, restart);
        return area;
    }
    result
}

unsafe fn change_docks(dock: &DockUI, init: bool) {
    if !editor_available() {
        return;
    }
    if dock.changing.get() {
        if !init {
            dock.pending.set(Some(false));
        }
        return;
    }
    if dock.arranging.get() {
        dock.ready.set(false);
        dock.pending.set(Some(init));
        return;
    }
    let _busy = EditorGuard::enter();
    dock.changing.set(true);
    dock.ready.set(false);
    if dock.generation.replace(0) != 0 {
        stop_drag(false);
        KillTimer(app().main.get(), 8);
        browser_dispose();
        for slot in &dock.frames {
            let f = slot.take();
            // Destroying the host also destroys its tab, buttons and
            // owned tooltip. The splitter is a sibling of the host.
            for h in [f.host, f.split] {
                if !h.is_null() {
                    DestroyWindow(h);
                }
            }
        }
        for edge in dock.edges.take() {
            if !edge.is_null() {
                DestroyWindow(edge);
            }
        }
        dock.reset();
    }
    if init && dock.pending.get().is_none() {
        if let Some(ticket) = next_dock_ticket() {
            dock.generation.set(ticket);
            read_layout(dock);
            for slot in dock.edges.as_array_of_cells() {
                let h = control(app().main.get(), wide_ptr!("STATIC"), wide_ptr!(""), 256, 0);
                slot.set(h);
                if !h.is_null() {
                    SetWindowSubclass(h, sash_proc, 1, ticket);
                }
            }
            dock.ready.set(dock.pending.get().is_none());
        }
    }
    dock.changing.set(false);
    if dock.pending.take() == Some(false) && dock.generation.get() != 0 {
        change_docks(dock, false);
    }
}

#[no_mangle]
pub unsafe extern "C" fn dock_dispose() {
    DOCK.with(|dock| change_docks(dock, false))
}

#[no_mangle]
pub unsafe extern "C" fn dock_init() {
    DOCK.with(|dock| change_docks(dock, true))
}

#[cfg(test)]
mod dock_tests {
    use super::*;

    #[test]
    fn edits_preserve_opaque_tabs_and_remove_cross_side_duplicates() {
        let input = json::Owned::from_bytes(br#"{"v":1,"docks":{
            "left":{"groups":[{"ids":["future","layers","future"],"active":"future","size":4}]},
            "right":{"groups":[{"ids":["layers","library-browser"],"active":"layers","size":21}]}},
            "known":["tool-palette","project-browser"],"last":{"layers":{"dock":"left","group":33.8}}}"#).unwrap();
        let mut saved = normalized_layout(input.view());
        let left = groups_at(saved.view(), 0).at(0);
        assert_eq!(left.field(c"ids").count(), 2);
        assert!(left.is(c"active", c"future"));
        assert_eq!(active_panel(left), Some(P_LAYERS));
        let right = groups_at(saved.view(), 1).at(0);
        assert_eq!(right.field(c"ids").count(), 1);
        assert_eq!(right.num(c"size"), 1.);
        assert_eq!(right.text(c"active"), panel_key(P_BROWSER));
        assert_eq!(
            saved.view().property(c"last.layers.group").scalar_number(),
            33.
        );
        assert!(move_panel(saved.edit(), P_LAYERS, 1, 0, DOCK_BELOW));
        assert_eq!(groups_at(saved.view(), 0).at(0).field(c"ids").count(), 1);
        assert_eq!(find_panel(saved.view(), c"layers").unwrap().group, 1);
        assert_eq!(DockSide::read(saved.view(), 0).width, 0);
        let restored = normalized_layout(saved.view());
        assert_eq!(restored.view().stamp(0), saved.view().stamp(0));
    }

    #[test]
    fn malformed_positions_and_invalid_commands_leave_the_original_panel_intact() {
        let mut layout = normalized_layout(PlanRef::empty());
        let before = layout.view().stamp(0);
        for (p, s, g, t) in [
            (-1, 0, 0, DOCK_END),
            (P_PALETTE, 2, 0, DOCK_TAB),
            (P_BROWSER, 1, 0, 99),
            (P_PALETTE, 0, 0, DOCK_ABOVE),
        ] {
            assert!(!move_panel(layout.edit(), p, s, g, t));
        }
        assert_eq!(layout.view().stamp(0), before);
        layout
            .edit()
            .field(c"docks")
            .field(c"right")
            .set_null(c"groups");
        assert!(!move_panel(layout.edit(), P_PALETTE, 1, 0, DOCK_TAB));
        assert!(panel_is_visible(layout.view(), P_PALETTE));
        assert!(!show_panel(PlanEdit::missing(), P_BROWSER, true));
    }

    #[test]
    fn panel_heights_conserve_available_pixels_at_small_and_large_sizes() {
        let mut layout = normalized_layout(PlanRef::empty());
        for p in [P_LAYERS, P_PROJECT, P_MATERIALS] {
            assert!(move_panel(layout.edit(), p, 1, -1, DOCK_END));
        }
        let side = DockSide::read(layout.view(), 1);
        assert_eq!(side.groups.len(), 4);
        for h in [0, 9, 15, 42, 480, 897, 4400] {
            let heights = side.heights(h, 5);
            assert!(heights.iter().all(|n| *n >= 0));
            assert_eq!(heights.iter().sum::<i32>(), (h - 15).max(0));
        }
        for width in [0, 174, 175, 218, 460, 700, 1200] {
            let mut sides = [0, 1].map(|s| DockSide::read(layout.view(), s));
            DockSide::fit(&mut sides, width);
            assert!(sides[0].width + sides[1].width <= (width - ui_px(175)).max(0));
        }
    }

    #[test]
    fn layout_tickets_and_split_indexes_reject_stale_or_unrelated_frames() {
        let dock = DockUI::default();
        let ticket = next_dock_ticket().unwrap();
        dock.ready.set(true);
        dock.generation.set(ticket);
        dock.count.set(2);
        let host = std::ptr::dangling_mut();
        dock.frames[0].set(Frame {
            host,
            ..Frame::default()
        });
        dock.frames[1].set(Frame {
            side: 1,
            group: 1,
            ..Frame::default()
        });
        assert!(dock.frame(ticket, |f| f.host == host).is_some());
        for i in [-1, 0, 1, 2, i32::MAX] {
            assert!(dock.split_pair(i).is_none());
        }
        dock.frames[1].set(Frame {
            group: 1,
            ..Frame::default()
        });
        assert!(dock.split_pair(0).is_some());
        let pass = Arrangement::begin(&dock).unwrap();
        assert!(Arrangement::begin(&dock).is_none());
        assert!(!dock.interactive());
        std::mem::drop(pass);
        assert!(dock.interactive());
        dock.generation.set(next_dock_ticket().unwrap());
        assert!(dock.frame(ticket, |f| f.host == host).is_none());
        assert!(std::thread::spawn(
            move || DOCK.with(|local| local.frame(ticket, |_| true).is_none())
        )
        .join()
        .unwrap());
    }
}
