use crate::*;
use std::{
    cell::{Cell, RefCell},
    ffi::{CStr, CString},
    rc::Rc,
};
fn search_label(action: PlanRef<'_>) -> &std::ffi::CStr {
    for key in [c"search", c"toolbar"] {
        let name = action.text(key);
        if !name.is_empty() {
            return name;
        }
    }
    action.text(c"label")
}

fn search_space(c: u16) -> bool {
    iswctype(c, 8) != 0
        || matches!(
            c,
            160 | 5760 | 8192..=8202 | 8232 | 8233 | 8239 | 8287 | 12288 | 65279
        )
}

fn search_text<const N: usize>(source: &std::ffi::CStr, buf: &mut [u16; N]) -> usize {
    write_wide(buf, source);
    buf.iter().position(|&c| c == 0).unwrap_or(N)
}

fn compare_units(a: &[u16], b: &[u16]) -> std::cmp::Ordering {
    let n = a.len().min(b.len());
    if n == 0 {
        return a.len().cmp(&b.len());
    }
    // SAFETY: both slices contain at least n code units. The bounded
    // comparison reads at most n and does not modify either string.
    let order = unsafe { _wcsnicmp(a.as_ptr().cast_mut(), b.as_ptr().cast_mut(), n) };
    order.cmp(&0).then_with(|| a.len().cmp(&b.len()))
}

fn substring(line: &[u16], word: &[u16]) -> bool {
    if word.is_empty() || line.len() < word.len() {
        return false;
    }
    // SAFETY: both arguments are nonempty and passed with explicit lengths.
    unsafe {
        FindStringOrdinal(
            4194304,
            line.as_ptr().cast_mut(),
            line.len() as i32,
            word.as_ptr().cast_mut(),
            word.len() as i32,
            1,
        ) >= 0
    }
}

fn starts(line: &[u16], word: &[u16]) -> bool {
    line.get(..word.len())
        .is_some_and(|s| compare_units(s, word).is_eq())
}

fn word_prefix(line: &[u16], word: &[u16]) -> bool {
    line.split(|&c| !matches!(c,48..=57|65..=90|97..=122|176))
        .any(|part| starts(part, word))
}

struct ToolQuery<'a> {
    line: &'a [u16],
    words: Vec<&'a [u16]>,
}

impl<'a> ToolQuery<'a> {
    fn parse(line: &'a [u16]) -> Option<Self> {
        let first = line.iter().position(|&c| !search_space(c))?;
        let last = line.iter().rposition(|&c| !search_space(c))?;
        let line = &line[first..=last];
        if line.len() >= 256 {
            return None;
        }
        let words = line
            .split(|&c| search_space(c))
            .filter(|w| !w.is_empty())
            .collect();
        Some(Self { line, words })
    }

    fn rank(&self, a: PlanRef<'_>, name: &[u16]) -> i32 {
        let mut score = if compare_units(name, self.line).is_eq() {
            100
        } else if starts(name, self.line) {
            80
        } else if self.words.iter().all(|w| word_prefix(name, w)) {
            60
        } else if substring(name, self.line) {
            40
        } else {
            let mut path = [0; 512];
            let mut hint = [0; 1536];
            let plen = search_text(a.text(c"path"), &mut path);
            let hlen = search_text(a.text(c"hint"), &mut hint);
            if !self.words.iter().all(|w| {
                substring(name, w) || substring(&path[..plen], w) || substring(&hint[..hlen], w)
            }) {
                return 0;
            }
            20
        };
        if a.is(c"category", c"tool") {
            score += 2;
        }
        if a.flag(c"family")
            && a.text(c"path")
                .to_bytes()
                .windows(3)
                .any(|w| w == "›".as_bytes())
        {
            score += 1;
        }
        score
    }
}

struct ToolMatch<'a> {
    sequence: i32,
    score: i32,
    name: Vec<u16>,
    label: &'a std::ffi::CStr,
}

fn matching_actions(
    query: ToolQuery<'_>,
    actions: PlanRef<'_>,
    limit: usize,
    enabled: impl Fn(&std::ffi::CStr) -> bool,
) -> Vec<i32> {
    let mut ranked = Vec::new();
    let mut name = [0; 512];
    for (i, a) in actions.children().enumerate() {
        let label = a.text(c"search");
        if label.is_empty() {
            continue;
        }
        let n = search_text(label, &mut name);
        let score = query.rank(a, &name[..n]);
        if score > 0 && enabled(a.id()) {
            ranked.push(ToolMatch {
                sequence: i as i32,
                score,
                name: name[..n].to_vec(),
                label,
            });
        }
    }
    ranked.sort_unstable_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| a.name.len().cmp(&b.name.len()))
            .then_with(|| compare_units(&a.name, &b.name))
            .then_with(|| a.sequence.cmp(&b.sequence))
    });
    let mut chosen: Vec<ToolMatch<'_>> = Vec::new();
    for item in ranked {
        if chosen.len() == limit {
            break;
        }
        if !chosen
            .iter()
            .any(|prior| compare_names(prior.label, item.label).is_eq())
        {
            chosen.push(item);
        }
    }
    chosen.into_iter().map(|m| m.sequence).collect()
}

pub(crate) fn matching_tools(query: &[u16], library: PlanRef<'_>, limit: usize) -> Vec<i32> {
    let Some(search) = ToolQuery::parse(query) else {
        return Vec::new();
    };
    matching_actions(search, library.field(c"actions"), limit, |id| {
        command_for(library, id.to_bytes()) != 0
    })
}

/// # Safety
/// Provide a terminated query and space for limit action pointers on the
/// editor thread. Returned entries are read-only and belong to the catalog.
#[no_mangle]
pub unsafe extern "C" fn tool_matches(query: *mut u16, out: *mut *mut Json, limit: i32) -> i32 {
    if query.is_null() || out.is_null() || limit <= 0 {
        return 0;
    }
    // SAFETY: query and this catalog remain live throughout lookup.
    let library = unsafe { PlanRef::from_raw(scene_library().data) };
    let actions = library.field(c"actions");
    let matches = matching_tools(unsafe { wide_units(query) }, library, limit as usize);
    for (i, &index) in matches.iter().enumerate() {
        // SAFETY: at most limit results, even on a partially initialized
        // output array. No pointer is retained in the toolbar's own state.
        unsafe { out.add(i).write(actions.at(index).as_ptr().cast_mut()) };
    }
    matches.len() as i32
}

unsafe fn toolbars() -> *mut Json {
    return get(scene_library().data, c"toolbars".as_ptr().cast_mut());
}

// Layout names are stored in preferences as the first 63 bytes of a
// native key. Do not reinterpret them as Unicode or split on user data.
fn layout_key(config: &CStr, separator: u8, view: &CStr) -> CString {
    let bytes = config
        .to_bytes()
        .iter()
        .copied()
        .chain([separator])
        .chain(view.to_bytes().iter().copied())
        .take(63)
        .collect::<Vec<_>>();
    CString::new(bytes).unwrap_or_default()
}

fn arrangement_key(prefs: PlanRef<'_>) -> CString {
    layout_key(config_id(prefs), b'|', view_id())
}

fn hidden_bar(hidden: PlanRef<'_>, name: &CStr) -> bool {
    hidden.children().any(|v| v.as_text() == name)
}

struct ToolbarLayout<'a> {
    base: PlanRef<'a>,
    key: CString,
}

impl<'a> ToolbarLayout<'a> {
    fn new(library: PlanRef<'a>, config: &CStr, view: &CStr) -> Self {
        let layouts = library.field(c"toolbars").field(c"layouts");
        Self {
            base: layouts.field(&layout_key(config, b'-', view)),
            key: layout_key(config, b'|', view),
        }
    }

    fn current(library: PlanRef<'a>, prefs: PlanRef<'_>) -> Self {
        Self::new(library, config_id(prefs), view_id())
    }

    fn sections(&self) -> impl Iterator<Item = PlanRef<'a>> {
        self.base.children().flat_map(PlanRef::children)
    }

    fn order(&self, prefs: PlanRef<'_>) -> Vec<Vec<PlanRef<'a>>> {
        let mut catalog = std::collections::HashMap::new();
        for entry in self.sections().filter(|s| !s.id().is_empty()) {
            catalog.entry(entry.id()).or_insert(entry);
        }
        let saved = prefs.field(c"toolbarArrangement").field(&self.key);
        let mut rows: Vec<Vec<PlanRef<'a>>> = Vec::new();
        // A saved section wins once. New or missing sections retain their
        // catalog row, with right-aligned controls last on each row.
        let mut append = |i: usize, key: &CStr| {
            if let Some(entry) = catalog.remove(key) {
                if i >= rows.len() {
                    rows.resize_with(i + 1, Vec::new)
                }
                rows[i].push(entry);
            }
        };
        if saved.kind() == ARRAY && saved.count() <= 48 {
            for (i, row) in saved
                .children()
                .enumerate()
                .filter(|(_, r)| r.kind() == ARRAY)
            {
                for key in row.children() {
                    append(i, key.as_text())
                }
            }
        }
        for (i, row) in self.base.children().enumerate() {
            for entry in row.children() {
                append(i, entry.id())
            }
        }
        rows.retain(|row| !row.is_empty());
        for row in &mut rows {
            row.sort_by_key(|section| section.flag(c"right"));
        }
        rows
    }

    fn saved_positions(&self, prefs: PlanRef<'_>, mut visible: Vec<Vec<CString>>) -> json::Owned {
        let hidden = prefs.field(c"toolbarsHidden");
        for (i, row) in self.order(prefs).iter().enumerate() {
            for (j, section) in row.iter().enumerate() {
                if !hidden_bar(hidden, section.id()) {
                    continue;
                }
                if visible.len() <= i {
                    visible.resize_with(i + 1, Vec::new)
                }
                let at = j.min(visible[i].len());
                visible[i].insert(at, section.id().to_owned());
            }
        }
        ordered_names(visible.iter().map(|row| row.iter().map(CString::as_c_str)))
    }
}

fn ordered_names<'a>(
    rows: impl IntoIterator<Item = impl IntoIterator<Item = &'a CStr>>,
) -> json::Owned {
    let mut result = json::Owned::empty_array();
    for row in rows {
        let mut line = json::Owned::empty_array();
        for name in row {
            line.edit().append_owned(json::Owned::text(name));
        }
        result.edit().append_owned(line);
    }
    result
}

/// # Safety
/// Supply terminated keys and a readable preferences tree on the editor
/// thread. The caller owns the returned list, including all of its strings.
#[no_mangle]
pub unsafe extern "C" fn toolbar_order(
    config: *mut i8,
    view: *mut i8,
    prefs: *mut Json,
) -> *mut Json {
    if config.is_null() || view.is_null() || !editor_available() {
        return json::Owned::empty_array().into_raw();
    }
    let layout = ToolbarLayout::new(
        unsafe { PlanRef::from_raw(scene_library().data) },
        unsafe { CStr::from_ptr(config) },
        unsafe { CStr::from_ptr(view) },
    );
    let rows = layout.order(unsafe { PlanRef::from_raw(prefs) });
    ordered_names(rows.iter().map(|row| row.iter().map(|item| item.id()))).into_raw()
}

#[derive(Clone)]
struct ToolButton {
    bar: *mut c_void,
    field: *mut c_void,
    code: i32,
    cmd: i32,
    index: i32,
    generation: u64,
    family: Option<Rc<json::Owned>>,
    key: Option<Rc<CStr>>,
    control: Option<Rc<CStr>>,
    label: [u16; 512],
    // The text handed to TB_ADDBUTTONSW stays at its original address even
    // when the current command and its tooltip change.
    native_label: Option<Rc<[u16; 512]>>,
}

impl Default for ToolButton {
    fn default() -> Self {
        Self {
            bar: null_mut(),
            field: null_mut(),
            code: 0,
            cmd: 0,
            index: 0,
            generation: 0,
            family: None,
            key: None,
            control: None,
            label: [0; 512],
            native_label: None,
        }
    }
}

impl ToolButton {
    fn current(&self, bars: &Toolbars) -> bool {
        if self.generation != bars.generation.get() {
            return false;
        }
        bars.index(self.code).is_some_and(|i| {
            let now = bars.buttons[i].borrow();
            now.bar == self.bar && now.field == self.field && now.generation == self.generation
        })
    }

    fn family_view(&self) -> PlanRef<'_> {
        self.family.as_ref().map_or(PlanRef::empty(), |f| f.view())
    }
}

#[derive(Clone, Default)]
struct ToolGroup {
    h: *mut c_void,
    key: CString,
    first: i32,
    count: i32,
}

impl Toolbars {
    fn index(&self, code: i32) -> Option<usize> {
        let i = usize::try_from(code.checked_sub(8700)?).ok()?;
        (i < self.buttons.len() && i < self.n.get().max(0) as usize).then_some(i)
    }

    fn button(&self, code: i32) -> Option<ToolButton> {
        let i = self.index(code)?;
        let button = self.buttons[i].borrow();
        (button.code == code && button.generation == self.generation.get()).then(|| button.clone())
    }

    fn group(&self, index: usize) -> Option<ToolGroup> {
        if index >= self.ng.get().max(0) as usize {
            return None;
        }
        Some(self.groups.get(index)?.borrow().clone())
    }

    fn members(&self, group: &ToolGroup) -> &[RefCell<ToolButton>] {
        let start = group.first as usize;
        let end = group.first.saturating_add(group.count) as usize;
        if end > self.n.get().max(0) as usize {
            return &[];
        }
        self.buttons.get(start..end).unwrap_or_default()
    }
}

struct Toolbars {
    generation: Cell<u64>,
    changing: Cell<bool>,
    cancel_init: Cell<bool>,
    selectors: RefCell<std::collections::HashMap<usize, SelectorRows>>,
    groups: Box<[RefCell<ToolGroup>]>,
    buttons: Box<[RefCell<ToolButton>]>,
    n: Cell<i32>,
    ng: Cell<i32>,
    width: Cell<i32>,
    height: Cell<i32>,
    px: Cell<i32>,
    holding: Cell<i32>,
    parent: Cell<*mut c_void>,
    rebar: Cell<*mut c_void>,
    search: Cell<*mut c_void>,
    results: RefCell<Rc<[ToolResult]>>,
    highlight: Cell<i32>,
    stamp: Cell<u64>,
    busy: Cell<bool>,
    editing: Cell<bool>,
    pressed: Cell<bool>,
    dark: Cell<bool>,
    dropdown: Cell<bool>,
    icons: RefCell<Option<Rc<ControlImages>>>,
    query: Cell<[u16; 256]>,
}
impl Default for Toolbars {
    fn default() -> Self {
        Self {
            generation: Cell::new(0),
            changing: Cell::default(),
            cancel_init: Cell::default(),
            selectors: RefCell::default(),
            groups: vec![RefCell::default(); 48].into_boxed_slice(),
            buttons: vec![RefCell::default(); 160].into_boxed_slice(),
            n: Cell::new(Default::default()),
            ng: Cell::new(Default::default()),
            width: Cell::new(Default::default()),
            height: Cell::new(Default::default()),
            px: Cell::new(Default::default()),
            holding: Cell::new(Default::default()),
            parent: Cell::new(Default::default()),
            rebar: Cell::new(Default::default()),
            search: Cell::new(Default::default()),
            results: RefCell::default(),
            highlight: Cell::new(Default::default()),
            stamp: Cell::new(Default::default()),
            busy: Cell::new(Default::default()),
            editing: Cell::new(Default::default()),
            pressed: Cell::new(Default::default()),
            dark: Cell::new(Default::default()),
            dropdown: Cell::new(Default::default()),
            icons: RefCell::default(),
            query: Cell::new([Default::default(); 256]),
        }
    }
}
impl Toolbars {
    fn invalidate_selectors(&self) {
        self.generation.set(self.generation.get().wrapping_add(1));
        self.selectors.borrow_mut().clear();
    }

    fn reset(&self) {
        self.invalidate_selectors();
        for slot in &self.groups {
            slot.take();
        }
        for slot in &self.buttons {
            slot.take();
        }
        self.n.set(Default::default());
        self.ng.set(Default::default());
        self.width.set(Default::default());
        self.height.set(Default::default());
        self.px.set(Default::default());
        self.holding.set(Default::default());
        self.parent.set(Default::default());
        self.rebar.set(Default::default());
        self.search.set(Default::default());
        self.results.replace(Rc::default());
        self.highlight.set(Default::default());
        self.stamp.set(Default::default());
        self.busy.set(Default::default());
        self.editing.set(Default::default());
        self.pressed.set(Default::default());
        self.dark.set(Default::default());
        self.dropdown.set(Default::default());
        self.icons.take();
        self.query.set([Default::default(); 256]);
    }
}
thread_local! {
    static BARS: Rc<Toolbars> = Rc::default();
}

fn config_id(prefs: PlanRef<'_>) -> &CStr {
    match prefs.text(c"toolbarConfig").to_bytes() {
        b"terrain" => c"terrain",
        b"extended" => c"extended",
        _ => c"default",
    }
}

fn view_id() -> &'static CStr {
    let active = workspace_active();
    if !active.is_null() {
        if active == workspace_find(SHEETS) {
            c"layout"
        } else {
            c"materials-list"
        }
    } else if app().view.get() == PLAN_VIEW {
        c"plan"
    } else {
        c"3d"
    }
}

fn button_size(prefs: PlanRef<'_>) -> i32 {
    prefs
        .number(c"toolbarButtonSize", 20.)
        .round()
        .clamp(16., 40.) as i32
}

fn settings_stamp(prefs: PlanRef<'_>, key: &CStr, dark: bool, dpi: i32) -> u64 {
    let mut stamp = prefs.field(c"toolbarsHidden").stamp(0);
    stamp = prefs.field(c"toolbarArrangement").field(key).stamp(stamp);
    stamp = prefs.field(c"toolbarMode").stamp(stamp);
    stamp = prefs.field(c"toolbarButtonSize").stamp(stamp);
    for &b in key.to_bytes() {
        stamp = stamp.wrapping_mul(31).wrapping_add(b as u64);
    }
    stamp
        .wrapping_mul(2)
        .wrapping_add(u64::from(dark))
        .wrapping_mul(1024)
        .wrapping_add(dpi as u64)
}

unsafe fn toolbar_stamp() -> u64 {
    let prefs = PlanRef::from_raw(app().prefs.get());
    settings_stamp(prefs, &arrangement_key(prefs), ui_colors().dark, ui_dpi())
}

pub(crate) fn icon_number(library: PlanRef<'_>, key: &CStr) -> i32 {
    library.field(c"icons").number(key, -2.) as i32
}

struct IconSet {
    pixels: Vec<u32>,
    px: i32,
    count: i32,
    dark: bool,
}

impl IconSet {
    fn tiles(&self) -> std::slice::ChunksExact<'_, u32> {
        self.pixels.chunks_exact((self.px * self.px) as usize)
    }

    fn matches(&self, px: i32, count: i32, dark: bool) -> bool {
        self.px == px && self.count == count && self.dark == dark
    }
}

const ICON_CACHE_PIXELS: usize = 24 * 1024 * 1024 / size_of::<u32>();

#[derive(Default)]
struct IconCache(Vec<Rc<IconSet>>);

impl IconCache {
    fn lookup(&mut self, px: i32, count: i32, dark: bool) -> Option<Rc<IconSet>> {
        let index = self.0.iter().position(|set| set.matches(px, count, dark))?;
        self.0[..=index].rotate_right(1);
        Some(Rc::clone(&self.0[0]))
    }

    fn insert(&mut self, set: Rc<IconSet>) {
        // Rendering can pump messages. Discard any duplicate completed by a
        // nested request. A caller using an evicted sheet still owns its Rc.
        self.0
            .retain(|entry| !entry.matches(set.px, set.count, set.dark));
        let mut available = ICON_CACHE_PIXELS - set.pixels.len();
        self.0.truncate(3);
        let keep = self
            .0
            .iter()
            .take_while(|entry| {
                let Some(left) = available.checked_sub(entry.pixels.len()) else {
                    return false;
                };
                available = left;
                true
            })
            .count();
        self.0.truncate(keep);
        self.0.insert(0, set);
    }
}

thread_local! {
    static ICONS:std::cell::RefCell<IconCache>=std::cell::RefCell::default();
}

unsafe fn icon_data(px: i32, dark: bool) -> Option<Rc<IconSet>> {
    let count = num(scene_library().data, c"iconCount".as_ptr().cast_mut()) as i32;
    if icon_pixel_count(count, px)? > ICON_CACHE_PIXELS {
        return None;
    }
    if let Some(set) = ICONS.with_borrow_mut(|cache| cache.lookup(px, count, dark)) {
        return Some(set);
    }
    let pixels = render_icon_sheet(count, px, dark)?;
    let set = Rc::new(IconSet {
        pixels,
        px,
        count,
        dark,
    });
    ICONS.with_borrow_mut(|cache| cache.insert(Rc::clone(&set)));
    Some(set)
}

/// # Safety
/// Use the live icon library on the editor thread.
pub(crate) unsafe fn action_surface(index: i32, px: i32, dark: bool) -> Option<MemorySurface> {
    let index = usize::try_from(index).ok()?;
    let set = icon_data(px, dark)?;
    let tile = set.tiles().nth(index)?;
    let mut surface = MemorySurface::dib(px, -px)?;
    // This new surface has not been exposed to any drawing code.
    surface.pixels_mut()?.copy_from_slice(tile);
    Some(surface)
}

/// # Safety
/// Supply a valid action key on the editor thread. The caller owns the
/// resulting bitmap and must release it with DeleteObject.
#[no_mangle]
pub unsafe extern "C" fn action_bitmap(key: *mut i8, px: i32, dark: bool) -> *mut c_void {
    if key.is_null() || !editor_available() {
        return null_mut();
    }
    let index =
        unsafe { icon_number(PlanRef::from_raw(scene_library().data), CStr::from_ptr(key)) };
    unsafe { action_surface(index, px, dark) }
        .map_or(null_mut(), |surface| surface.finish().into_raw().0)
}

/// A private icon tile. Preparing its pixels may enter a nested window
/// message. Blending the finished tile has no dependency on the editor.
pub(crate) struct ActionIcon {
    image: MemorySurface,
    size: i32,
}

impl ActionIcon {
    /// # Safety
    /// Use on the editor thread with its active icon library. Check
    /// the destination again before drawing when loading may dispatch.
    pub(crate) unsafe fn load(key: &CStr) -> Option<Self> {
        if !editor_available() {
            return None;
        }
        let size = ui_px(16).min(96);
        let index = icon_number(unsafe { PlanRef::from_raw(scene_library().data) }, key);
        let image = unsafe { action_surface(index, size, ui_colors().dark) }?;
        Some(Self { image, size })
    }

    pub(crate) fn draw(&self, target: &mut gdi::SavedDc, x: i32, y: i32) {
        // SAFETY: the borrowed saved DC remains live through this blit.
        unsafe { self.blit(target.dc(), x, y) };
    }

    unsafe fn blit(&self, dc: *mut c_void, x: i32, y: i32) {
        let px = self.size;
        // SAFETY: the source owns the selected square, premultiplied
        // bitmap for the entire call. Both extents match its dimensions.
        unsafe {
            AlphaBlend(
                dc,
                x,
                y,
                px,
                px,
                self.image.dc(),
                0,
                0,
                px,
                px,
                _BLENDFUNCTION {
                    BlendOp: 0,
                    BlendFlags: 0,
                    SourceConstantAlpha: 255,
                    AlphaFormat: 1,
                },
            );
        }
    }
}

/// # Safety
/// Supply a valid drawing DC for the call and a terminated icon key
/// readable on the editor thread until lookup finishes.
#[no_mangle]
pub unsafe extern "C" fn draw_action_icon(dc: *mut c_void, x: i32, y: i32, key: *mut i8) {
    if dc.is_null() || key.is_null() || !on_editor_thread() {
        return;
    }
    if let Some(icon) = unsafe { ActionIcon::load(CStr::from_ptr(key)) } {
        unsafe { icon.blit(dc, x, y) };
    }
}

impl IconSet {
    fn control_images(&self) -> Option<Rc<ControlImages>> {
        let side = self.px;
        if icon_pixel_count(self.count, side)? != self.pixels.len()
            || self.pixels.len() > ICON_CACHE_PIXELS
        {
            return None;
        }
        let mut bitmap = MemorySurface::dib(side, -side)?.finish();
        let list = ControlImages::new(side, self.count, 8)?;
        for (index, tile) in self.tiles().enumerate() {
            // SAFETY: the private bitmap is deselected, has never been
            // shared with GL and is borrowed by GDI only for each copy.
            unsafe { bitmap.pixels_mut()? }.copy_from_slice(tile);
            if list.add(&bitmap)? != index {
                return None;
            }
        }
        Some(Rc::new(list))
    }
}

#[test]
fn toolbar_images_validate_the_entire_sheet_before_copying() {
    let mut sheet = IconSet {
        pixels: vec![0xFF00FF00; 16 * 16 * 2],
        px: 16,
        count: 2,
        dark: false,
    };
    let icons = sheet.control_images().unwrap();
    sheet.pixels.pop();
    assert!(sheet.control_images().is_none());
    sheet.pixels.push(0);
    sheet.pixels.push(0);
    assert!(sheet.control_images().is_none());
    std::mem::drop(sheet);
    assert_eq!(icons.len(), Some(2));
}

#[test]
fn icon_cache_eviction_keeps_active_tiles_alive() {
    let mut cache = IconCache::default();
    for px in 8..12 {
        cache.insert(Rc::new(IconSet {
            px,
            count: 1,
            dark: false,
            pixels: vec![px as u32; icon_pixel_count(1, px).unwrap()],
        }));
    }
    let held = cache.lookup(8, 1, false).unwrap();
    for px in 12..16 {
        cache.insert(Rc::new(IconSet {
            px,
            count: 1,
            dark: false,
            pixels: vec![0; icon_pixel_count(1, px).unwrap()],
        }));
    }
    assert_eq!(cache.0.len(), 4);
    assert!(cache.lookup(8, 1, false).is_none());
    assert_eq!(held.tiles().next(), Some(&[8u32; 64][..]));
    assert!(held.tiles().nth(1).is_none());
    assert!(icon_pixel_count(0, 16).is_none());
    assert!(icon_pixel_count(1, i32::MAX).is_none());
}

static SIZES: [i32; 6] = [16, 20, 24, 28, 32, 40];
pub(crate) fn toolbar_choices() -> json::Owned {
    let mut items = json::Owned::empty_array();
    for size in SIZES {
        let id = std::ffi::CString::new(size.to_string()).unwrap();
        let label = std::ffi::CString::new(format!("{size} px")).unwrap();
        items.edit().append_owned(named_choice(&id, &label));
    }
    items
}

/// Transfer one independent list to the native caller.
#[no_mangle]
pub extern "C" fn toolbar_sizes() -> *mut Json {
    toolbar_choices().into_raw()
}

/// Queue scalar choices only. Apply all menu edits before the first
/// synchronous message can replace a toolbar, menu or drawing.
#[derive(Default)]
pub(crate) struct CommandState {
    pub(crate) enabled: Vec<(i32, bool)>,
    pub(crate) checked: Vec<(i32, bool)>,
    buttons: Vec<(ButtonBar, ButtonAction)>,
}

#[derive(Clone, Copy)]
pub(crate) enum ButtonBar {
    Camera,
    Render,
}

impl ButtonBar {
    fn handle(self) -> *mut c_void {
        match self {
            Self::Camera => app().camera_bar.get(),
            Self::Render => app().render_bar.get(),
        }
    }
}

enum ButtonAction {
    Enable(i32, bool),
    Check(i32, bool),
}

impl CommandState {
    pub(crate) fn enable_button(&mut self, bar: ButtonBar, id: i32, enabled: bool) {
        self.buttons.push((bar, ButtonAction::Enable(id, enabled)));
    }

    pub(crate) fn check_button(&mut self, bar: ButtonBar, id: i32, checked: bool) {
        self.buttons.push((bar, ButtonAction::Check(id, checked)));
    }

    /// # Safety
    /// The caller borrows the editor's current menu (or null) on the
    /// owning thread. No borrowed editor data can cross a toolbar send.
    pub(crate) unsafe fn apply(self, menu: *mut c_void) {
        if !on_editor_thread() {
            return;
        }
        unsafe {
            MenuEntries::with_native(menu, |menu| {
                for &(id, enabled) in &self.enabled {
                    menu.enable(id, enabled);
                }
                for &(id, checked) in &self.checked {
                    menu.check(id, checked);
                }
            });
        }
        if self.buttons.is_empty() {
            return;
        }
        let view = ViewMark::capture();
        let main = app().main.get();
        let camera = ButtonBar::Camera.handle();
        let render = ButtonBar::Render.handle();
        for (bar, action) in self.buttons {
            let window = match bar {
                ButtonBar::Camera => camera,
                ButtonBar::Render => render,
            };
            if !view.current() || main != app().main.get() || window != bar.handle() {
                return;
            }
            if window.is_null() {
                continue;
            }
            let (message, id, value) = match action {
                ButtonAction::Enable(id, on) => (1024 + 1, id, on),
                ButtonAction::Check(id, on) => (1024 + 2, id, on),
            };
            // TB_ENABLEBUTTON and TB_CHECKBUTTON carry no pointers.
            unsafe { SendMessageW(window, message, id as u64, i64::from(value)) };
        }
    }
}

// A detached menu belongs to this thread. After attachment Windows
// owns it. Only borrow the entries of a menu already owned by Windows.
pub(crate) struct MenuEntries(std::ptr::NonNull<c_void>);
pub(crate) struct ToolMenu(MenuEntries);

impl std::ops::Deref for ToolMenu {
    type Target = MenuEntries;
    fn deref(&self) -> &MenuEntries {
        &self.0
    }
}

pub(crate) enum MenuPlacement {
    Context,
    RightAligned,
    Below,
    Above,
}

impl ToolMenu {
    pub(crate) fn bar() -> Option<Self> {
        // SAFETY: Windows transfers ownership just as for a popup.
        std::ptr::NonNull::new(unsafe { CreateMenu() })
            .map(MenuEntries)
            .map(Self)
    }

    pub(crate) fn into_raw(self) -> *mut c_void {
        let handle = self.raw();
        std::mem::forget(self);
        handle
    }

    pub(crate) fn new() -> Option<Self> {
        // SAFETY: no inputs. Windows transfers ownership of a new menu.
        std::ptr::NonNull::new(unsafe { CreatePopupMenu() })
            .map(MenuEntries)
            .map(Self)
    }

    /// # Safety
    /// The owner window must be live on this thread. The popup runs a
    /// nested message loop. Recheck the target before using the reply.
    pub(crate) unsafe fn choose(self, owner: *mut c_void, point: tagPOINT) -> i32 {
        unsafe { self.choose_at(owner, point, MenuPlacement::Context) }
    }

    /// # Safety
    /// Same live owner and nested dispatch rules as choose.
    pub(crate) unsafe fn choose_at(
        self,
        owner: *mut c_void,
        point: tagPOINT,
        placement: MenuPlacement,
    ) -> i32 {
        let alignment = match placement {
            MenuPlacement::Context => 2,
            MenuPlacement::RightAligned => 2 | 8,
            MenuPlacement::Below => 0,
            MenuPlacement::Above => 32,
        };
        unsafe { native_popup(self.raw(), 256 | alignment, point.x, point.y, owner) }
    }
}

impl MenuEntries {
    /// # Safety
    /// The caller keeps this menu live and editable on its owning thread
    /// throughout the callback. The borrow cannot escape the callback.
    pub(crate) unsafe fn with_native(m: *mut c_void, edit: impl FnOnce(&Self)) {
        if let Some(handle) = std::ptr::NonNull::new(m) {
            edit(&Self(handle));
        }
    }

    pub(crate) fn truncate(&self, first: i32) -> bool {
        if first < 0 {
            return false;
        }
        loop {
            // SAFETY: this menu is borrowed for editing. Delete only
            // existing positions and stop immediately on a native failure.
            let count = unsafe { GetMenuItemCount(self.raw()) };
            if count < 0 {
                return false;
            }
            if count <= first {
                return true;
            }
            if unsafe { DeleteMenu(self.raw(), first as u32, 1024) } == 0 {
                return false;
            }
        }
    }

    pub(crate) fn enable(&self, id: i32, enabled: bool) {
        // SAFETY: these commands change flags by numeric ID only.
        unsafe {
            EnableMenuItem(self.raw(), id as u32, u32::from(!enabled));
        }
    }

    pub(crate) fn check(&self, id: i32, checked: bool) {
        // SAFETY: this only changes the check mark for an existing ID.
        unsafe {
            CheckMenuItem(self.raw(), id as u32, 8 * u32::from(checked));
        }
    }

    pub(crate) fn raw(&self) -> *mut c_void {
        self.0.as_ptr()
    }

    pub(crate) fn len(&self) -> i32 {
        // SAFETY: the menu remains owned by this value.
        unsafe { GetMenuItemCount(self.raw()) }.max(0)
    }

    pub(crate) fn separator(&self) {
        // SAFETY: this owner holds the popup. A separator has no label.
        unsafe {
            AppendMenuW(self.raw(), 2048, 0, null_mut());
        }
    }

    pub(crate) fn command(&self, id: i32, label: &[u16], enabled: bool) {
        self.checked_command(id, label, enabled, false);
    }

    pub(crate) fn checked_command(
        &self,
        id: i32,
        label: &[u16],
        enabled: bool,
        checked: bool,
    ) -> bool {
        if id < 0 || !label.contains(&0) {
            return false;
        }
        let flags = u32::from(!enabled) | (8 * u32::from(checked));
        // SAFETY: these flags select plain copied text. No item data or
        // owner-draw pointer is passed. The popup stays on its own thread.
        unsafe { AppendMenuW(self.raw(), flags, id as u64, label.as_ptr().cast_mut()) != 0 }
    }

    pub(crate) fn submenu(&self, child: ToolMenu, label: &[u16]) -> bool {
        self.checked_submenu(child, label, true, false)
    }

    pub(crate) fn checked_submenu(
        &self,
        child: ToolMenu,
        label: &[u16],
        enabled: bool,
        checked: bool,
    ) -> bool {
        if !label.contains(&0) {
            return false;
        }
        let flags = 16 | u32::from(!enabled) | (8 * u32::from(checked));
        // SAFETY: the parent borrows a terminated label and takes the
        // owned child only on success. On failure the child drops here.
        if unsafe {
            AppendMenuW(
                self.raw(),
                flags,
                child.raw() as u64,
                label.as_ptr().cast_mut(),
            )
        } == 0
        {
            return false;
        }
        child.into_raw();
        true
    }
}

impl Drop for ToolMenu {
    fn drop(&mut self) {
        // SAFETY: the only owner, never called after attaching to a parent.
        unsafe {
            DestroyMenu(self.raw());
        }
    }
}

#[test]
fn popup_menu_requires_terminated_labels_and_attaches_checked_submenus() {
    let parent = ToolMenu::new().unwrap();
    let bad = ToolMenu::new().unwrap();
    parent.command(1, &[65], true);
    parent.submenu(bad, &[65]);
    // SAFETY: both queries use a menu owned on this thread.
    assert_eq!(unsafe { GetMenuItemCount(parent.raw()) }, 0);
    let child = ToolMenu::new().unwrap();
    child.checked_command(2, wide_str!("Entry"), false, true);
    assert_eq!(unsafe { GetMenuState(child.raw(), 2, 0) } & 9, 9);
    parent.submenu(child, wide_str!("Group"));
    parent.separator();
    parent.command(3, wide_str!("Next"), true);
    assert_eq!(unsafe { GetMenuItemCount(parent.raw()) }, 3);
}

fn menu_item(entry: PlanRef<'_>, checked: bool) -> ([u16; 256], bool) {
    let mut label = [0; 256];
    write_wide(&mut label, entry.text(c"label"));
    (label, checked)
}

/// # Safety
/// The menu must be editable by the editor thread.
#[no_mangle]
pub unsafe extern "C" fn tools_menu(m: *mut c_void) {
    if m.is_null() || !editor_available() {
        return;
    }
    let library = PlanRef::from_raw(scene_library().data);
    let prefs = PlanRef::from_raw(app().prefs.get());
    let layout = ToolbarLayout::current(library, prefs);
    let configs: Vec<_> = library
        .property(c"toolbars.configs")
        .children()
        .map(|c| menu_item(c, c.id() == config_id(prefs)))
        .collect();
    let dropdown = prefs.is(c"toolbarMode", c"dropdown");
    let pixels = button_size(prefs);
    let hidden = prefs.field(c"toolbarsHidden");
    let sections: Vec<_> = layout
        .sections()
        .take(48)
        .map(|s| menu_item(s, !hidden_bar(hidden, s.id())))
        .collect();
    let arranged = prefs
        .field(c"toolbarArrangement")
        .field(&layout.key)
        .count()
        > 0;
    // SAFETY: the native caller owns the menu. All preference and
    // catalog data has been copied before publishing the entries.
    unsafe {
        MenuEntries::with_native(m, |menu| {
            if !menu.truncate(0) {
                return;
            }
            for (i, (label, checked)) in configs.iter().enumerate() {
                menu.checked_command(BAR_CONFIG + i as i32, label, true, *checked);
            }
            menu.separator();
            menu.checked_command(
                BAR_PALETTE,
                wide_str!("Child Tool Palette"),
                true,
                !dropdown,
            );
            menu.checked_command(BAR_DROPDOWN, wide_str!("Drop Down"), true, dropdown);
            if let Some(size) = ToolMenu::new() {
                for (i, n) in SIZES.into_iter().enumerate() {
                    let mut text = [0; 32];
                    append_wide(&mut text, &format!("{n} px"));
                    size.checked_command(BAR_SIZE + i as i32, &text, true, n == pixels);
                }
                menu.submenu(size, wide_str!("Button Size"));
            }
            menu.separator();
            for (i, (label, checked)) in sections.iter().enumerate() {
                menu.checked_command(BAR_TOGGLE + i as i32, label, true, *checked);
            }
            menu.separator();
            menu.command(BAR_RESET, wide_str!("Reset Toolbar Positions"), arranged);
        })
    };
}

unsafe fn changed_bars() {
    SetTimer(app().main.get(), 8, 300, None);
    PostMessageW(app().main.get(), 32768 + 80, 0, 0);
}

unsafe fn save_positions() {
    let bars = BARS.with(Rc::clone);
    let rebar = bars.rebar.get();
    if rebar.is_null() || bars.busy.get() {
        return;
    }
    let _busy = TemporaryCell::new(&bars.busy, true);
    let generation = bars.generation.get();
    let current = || bars.generation.get() == generation && bars.rebar.get() == rebar;
    let stamp = toolbar_stamp();
    let mut rows: Vec<Vec<CString>> = Vec::new();
    let mut top = None;
    for i in 0..bars.ng.get() {
        let mut band = tagREBARBANDINFOW {
            cbSize: size_of::<tagREBARBANDINFOW>() as u32,
            fMask: 256,
            ..Default::default()
        };
        // SAFETY: the stack structures live through these synchronous
        // queries. Never use a band or window from an earlier generation.
        let ok = SendMessageW(rebar, 1024 + 28, i as u64, &raw mut band as i64);
        if !current() {
            return;
        }
        if ok == 0 || band.wID >= bars.ng.get() as u32 {
            continue;
        }
        let Some(group) = bars.group(band.wID as usize) else {
            continue;
        };
        let mut rect = tagRECT::default();
        let ok = SendMessageW(rebar, 1024 + 9, i as u64, &raw mut rect as i64);
        if !current() {
            return;
        }
        if ok == 0 {
            continue;
        }
        if top != Some(rect.top) {
            top = Some(rect.top);
            rows.push(Vec::new());
        }
        if let Some(row) = rows.last_mut() {
            row.push(group.key)
        }
    }
    if rows.is_empty() || !current() || toolbar_stamp() != stamp {
        return;
    }
    {
        let mut prefs = PlanEdit::from_raw(app().prefs.get());
        let layout = ToolbarLayout::current(PlanRef::from_raw(scene_library().data), prefs.view());
        let order = layout.saved_positions(prefs.view(), rows);
        if prefs.view().field(c"toolbarArrangement").kind() == NIL {
            prefs.replace_object(c"toolbarArrangement");
        }
        prefs
            .field(c"toolbarArrangement")
            .replace(&layout.key, order);
    }
    changed_bars();
}

fn toggle_bar(mut prefs: PlanEdit<'_>, key: &CStr) {
    if key.is_empty() {
        return;
    }
    if prefs.view().field(c"toolbarsHidden").kind() == NIL {
        prefs.replace(c"toolbarsHidden", json::Owned::empty_array());
    }
    let mut hidden = prefs.field(c"toolbarsHidden");
    if hidden_bar(hidden.view(), key) {
        hidden.retain_rows(|name| name.as_text() != key);
    } else {
        if hidden.view().count() >= 128 {
            hidden.remove(0)
        }
        hidden.append_owned(json::Owned::text(key));
    }
}

unsafe fn run_toolbar(cmd: i32) {
    if cmd != 0 {
        PostMessageW(app().main.get(), 273u32, cmd as u64, 0i64);
    }
}

fn menu_state(cmd: i32) -> Option<u32> {
    if !editor_available() || cmd < 0 {
        return None;
    }
    let owner = app().main.get();
    if owner.is_null() {
        return None;
    }
    // SAFETY: query a menu on its owning thread. Both calls take only
    // Windows handles and scalar values. A missing entry returns -1.
    let state = unsafe { GetMenuState(GetMenu(owner), cmd as u32, 0) };
    (state != u32::MAX).then_some(state)
}

fn enabled(cmd: i32) -> bool {
    editor_available() && cmd != 0 && menu_state(cmd).is_none_or(|state| state & 3 == 0)
}

fn checked(cmd: i32) -> bool {
    if !editor_available() {
        return false;
    }
    if cmd == LAYER_PAINT || cmd == LAYER_PICK || cmd == ZOOM_REGION || cmd == PAN_TOOL {
        return app().edit_mode.get() == cmd;
    }
    if cmd == SELECT_TOOL && app().edit_mode.get() != 0 {
        return false;
    }
    if cmd == DIM_EXTENSIONS {
        return app().dim_extensions.get();
    }
    if cmd >= DOCK_FIRST && cmd < DOCK_FIRST + PANEL_COUNT {
        return panel_visible(cmd - DOCK_FIRST);
    }
    if cmd == app().variant.get() && app().variant.get() != 0 {
        return true;
    }
    if cmd >= SELECT_TOOL && cmd < END_TOOLS {
        return app().variant.get() == 0 && cmd == app().tool.get();
    }
    menu_state(cmd).is_some_and(|s| s & 8 != 0)
}

// Resolve all document and catalog keys before dispatching the command.
enum ToolbarDefault {
    Command(i32),
    Opening(i32),
    Site(*mut u16),
}

fn default_for(
    f: PlanRef<'_>,
    library: PlanRef<'_>,
    child: &CStr,
    shaped_stair: bool,
) -> ToolbarDefault {
    if f.is(c"family", c"family.stairs") && shaped_stair {
        return ToolbarDefault::Command(NEW_SHAPED_STAIR);
    }
    let key = f.text(c"defaults").to_bytes();
    let command = match key {
        b"walls" => WALL_DEFAULTS,
        b"stairs" => STAIR_DEFAULTS,
        b"doors" | b"windows" => {
            return ToolbarDefault::Opening(command_for(library, child.to_bytes()))
        }
        b"site" | b"site-driveways" | b"site-sidewalks" => {
            return ToolbarDefault::Site(match key {
                b"site-driveways" => wide_ptr!("Driveways"),
                b"site-sidewalks" => wide_ptr!("Sidewalks"),
                _ if f.is(c"family", c"family.terrainModifier") => wide_ptr!("Terrain modifiers"),
                _ => wide_ptr!("Terrain"),
            })
        }
        b"foundation" => FOUNDATION_DEFAULTS,
        b"moldings" => MOLD_DEFAULTS,
        b"text" => NOTE_DEFAULTS,
        b"cad-general" => CAD_DEFAULTS,
        _ if f.is(c"family", c"family.plant") => PLANT_DEFAULTS,
        _ if key == b"Camera Tools" || key.starts_with(b"cameras.") => CAM_DEFAULTS,
        b"framing" => FRAMING_DEFAULTS,
        b"electrical.defaults" => ELECTRICAL_DEFAULTS,
        b"annotate.dimDefaults" => DIM_DEFAULTS,
        _ => command_for(library, key),
    };
    ToolbarDefault::Command(if command == 0 { DEFAULTS } else { command })
}

unsafe fn dispatch_defaults(target: ToolbarDefault) {
    match target {
        ToolbarDefault::Opening(child) => {
            opening_defaults_for(child);
        }
        ToolbarDefault::Site(title) => {
            plan_defaults(title);
        }
        ToolbarDefault::Command(cmd) => run_toolbar(cmd),
    }
}

fn shaped_stair() -> bool {
    app().tool.get() == STAIR && matches!(app().stair_kind.get(), 1 | 2)
}

unsafe fn button_defaults(button: &ToolButton) {
    if !BARS.with(|bars| button.current(bars)) {
        return;
    }
    if let Some(key) = button.key.as_deref() {
        let target = default_for(
            button.family_view(),
            PlanRef::from_raw(scene_library().data),
            key,
            shaped_stair(),
        );
        dispatch_defaults(target);
    }
}

/// # Safety
/// The host supplies a readable family and a terminated child name or null.
#[no_mangle]
pub unsafe extern "C" fn toolbar_defaults(f: *mut Json, child: *mut i8) {
    if !editor_available() {
        return;
    }
    let child = (!child.is_null()).then(|| unsafe { CStr::from_ptr(child) });
    let request = family_defaults(
        unsafe { PlanRef::from_raw(f) },
        unsafe { PlanRef::from_raw(scene_library().data) },
        unsafe { PlanRef::from_raw(app().prefs.get()) },
        child,
    );
    unsafe { request.run() }
}

pub(crate) struct FamilyDefaults(ToolbarDefault);

pub(crate) fn family_defaults(
    family: PlanRef<'_>,
    library: PlanRef<'_>,
    prefs: PlanRef<'_>,
    child: Option<&CStr>,
) -> FamilyDefaults {
    let key = child.unwrap_or_else(|| active_child(family, library, prefs, active_tool()));
    FamilyDefaults(default_for(family, library, key, shaped_stair()))
}

impl FamilyDefaults {
    /// # Safety
    /// Run only on the editor thread after ending local reads of the
    /// family and preferences. Opening defaults can enter a modal dialog.
    pub(crate) unsafe fn run(self) {
        unsafe { dispatch_defaults(self.0) }
    }
}

pub(crate) fn toolbar_command(library: PlanRef<'_>, key: &CStr) -> i32 {
    match key.to_bytes() {
        b"interior.library" => DOCK_FIRST + P_BROWSER,
        b"cameras.panel" => DOCK_FIRST + P_PROJECT,
        b"" => 0,
        other => command_for(library, other),
    }
}

fn active_child<'a>(
    family: PlanRef<'a>,
    library: PlanRef<'_>,
    prefs: PlanRef<'_>,
    active: i32,
) -> &'a CStr {
    let children = family.field(c"children");
    if active != 0 && active != SELECT_TOOL {
        if let Some(key) = children
            .children()
            .map(PlanRef::as_text)
            .find(|key| command_for(library, key.to_bytes()) == active)
        {
            return key;
        }
    }
    let last = prefs.field(c"lastChildTools").text(family.text(c"family"));
    children
        .children()
        .map(PlanRef::as_text)
        .find(|&key| key == last)
        .unwrap_or_else(|| children.at(0).as_text())
}

fn active_tool() -> i32 {
    let variant = app().variant.get();
    if variant != 0 {
        variant
    } else {
        app().tool.get()
    }
}

pub(crate) fn full_label(keys: ShortcutMap<'_>, key: &CStr, hotkey: bool) -> [u16; 512] {
    let actions = keys.library.field(c"actions");
    let a = actions.find_id(key);
    let mut name = a.text(c"toolbar");
    if name.is_empty() {
        name = search_label(a)
    }
    if name.is_empty() {
        name = if key == c"panel.layers" {
            c"Active Layer Display Options"
        } else {
            action_label(keys.library, toolbar_command(keys.library, key))
        };
    }
    let binding = if hotkey { keys.caption(a) } else { c"" };
    let line = joined_label(&[
        name,
        if binding.is_empty() { c"" } else { c"    " },
        binding,
    ]);
    let mut label = [0; 512];
    write_wide(&mut label, &line);
    label
}

pub(crate) fn child_status(cmd: i32) -> (i32, bool) {
    (if enabled(cmd) { cmd } else { 0 }, checked(cmd))
}

/// # Safety
/// The key is terminated. Non-null outputs are writable for 512 UTF-16
/// units and one boolean respectively. Called by the editor thread.
#[no_mangle]
pub unsafe extern "C" fn toolbar_child_info(
    key: *mut i8,
    label: *mut u16,
    hotkey: bool,
    active: *mut bool,
) -> i32 {
    if key.is_null() || !editor_available() {
        return 0;
    }
    let key = CStr::from_ptr(key);
    let library = PlanRef::from_raw(scene_library().data);
    let cmd = toolbar_command(library, key);
    if !label.is_null() {
        let keys = ShortcutMap::new(
            library,
            PlanRef::from_raw(app().prefs.get()),
            shortcut_context(),
        );
        put_wide(label, 512, wide_content(&full_label(keys, key, hotkey)));
    }
    if !active.is_null() {
        active.write(checked(cmd));
    }
    if enabled(cmd) {
        cmd
    } else {
        0
    }
}

unsafe fn activate_button(button: Option<&ToolButton>, key: &CStr) {
    let bars = BARS.with(Rc::clone);
    let cmd = toolbar_command(PlanRef::from_raw(scene_library().data), key);
    if !enabled(cmd) || button.is_some_and(|btn| !btn.current(&bars)) {
        return;
    }
    if let Some(button) = button.filter(|btn| btn.family.is_some()) {
        let family = button.family_view();
        let mut prefs = PlanEdit::from_raw(app().prefs.get());
        if prefs.view().field(c"lastChildTools").kind() == NIL {
            prefs.replace_object(c"lastChildTools");
        }
        prefs
            .field(c"lastChildTools")
            .set_text(family.text(c"family"), key);
        if !bars.dropdown.get() {
            panel(P_PALETTE);
        }
        if !button.current(&bars) {
            return;
        }
        // The button owns its own family copy through any palette messages.
        palette_family(family.as_ptr().cast_mut());
        SetTimer(app().main.get(), 8, 300, None);
    }
    run_toolbar(cmd);
}

/// The control borrows a list owned by the toolbar generation. It
/// remains pinned locally in case one of these sends removes the bar.
unsafe fn setup_bar(
    h: *mut c_void,
    px: i32,
    icons: Option<&ControlImages>,
    current: impl Fn() -> bool,
) -> bool {
    let square = |side| tagPOINT { x: side, y: side }.message_bits();
    let list = icons.map_or(0, |list| list.handle() as i64);
    let settings = [
        (1024 + 30, size_of::<_TBBUTTON>() as u64, 0),
        (1024 + 48, 0, list),
        (1024 + 84, 0, 1 | 8 | 128),
        (1024 + 32, 0, square(px)),
        (1024 + 31, 0, square(px + ui_px(8))),
        (1024 + 60, 0, 0),
    ];
    for (message, wp, lp) in settings {
        if !current() {
            return false;
        }
        // SAFETY: the toolbar is current. The sizes and flags are values
        // and the caller keeps the list alive until it is detached.
        unsafe { SendMessageW(h, message, wp, lp) };
    }
    current()
}

// A rebuild can change the commands that occupy an edit button number.
// Store independent names and submenu data, never catalog row addresses.
struct EditButton {
    id: CString,
    label: CString,
    shortcut: CString,
    hint: CString,
    children: Option<Vec<(i32, CString)>>,
    icon: i32,
    cmd: i32,
    band: i32,
    enabled: bool,
    checked: bool,
}

fn edit_label(label: &CStr, shortcut: &CStr, menu: bool) -> CString {
    let gap = if shortcut.is_empty() {
        c""
    } else if menu {
        c"\t"
    } else {
        c"    "
    };
    bounded_label(&[label, gap, shortcut], 767)
}

impl EditButton {
    fn from_action(keys: ShortcutMap<'_>, a: SelectionAction<'_>) -> Self {
        let definition = a.definition;
        let actions = keys.library.field(c"actions");
        let item = actions.find_id(definition.id());
        let icon = if definition.field(c"icon").is_null() {
            definition.id()
        } else {
            definition.text(c"icon")
        };
        let children = definition.field(c"children");
        let children = (!children.is_null()).then(|| {
            children
                .children()
                .enumerate()
                .map(|(i, kid)| {
                    let cmd = if a.cmd == ALIGN_ITEMS {
                        EDIT_ALIGN + i as i32
                    } else {
                        command_for(keys.library, kid.id().to_bytes())
                    };
                    let key = keys.caption(actions.find_id(kid.id()));
                    (cmd, edit_label(kid.text(c"label"), key, true))
                })
                .collect()
        });
        Self {
            id: definition.id().to_owned(),
            label: definition.text(c"label").to_owned(),
            shortcut: keys.caption(item).to_owned(),
            hint: item.text(c"hint").to_owned(),
            children,
            icon: keys.library.field(c"icons").number(icon, -2.) as i32,
            cmd: a.cmd,
            band: a.band,
            enabled: a.enabled,
            checked: a.checked,
        }
    }

    fn title(&self, menu: bool) -> [u16; 512] {
        let mut text = [0; 512];
        write_wide(&mut text, &edit_label(&self.label, &self.shortcut, menu));
        text
    }

    fn status_text(&self) -> Vec<u16> {
        let title = self.title(false);
        let mut hint = [0; 768];
        write_wide(&mut hint, &self.hint);
        [wide_content(&title), &[32; 4], wide_content(&hint), &[0]].concat()
    }

    fn menu(&self) -> Option<ToolMenu> {
        let children = self.children.as_ref()?;
        let menu = ToolMenu::new()?;
        for (cmd, label) in children {
            let mut title = [0; 512];
            write_wide(&mut title, label);
            menu.command(*cmd, &title, true);
        }
        Some(menu)
    }
}

unsafe fn current_edit_buttons() -> Rc<[EditButton]> {
    let library = PlanRef::from_raw(scene_library().data);
    let entries = selection_actions(library, EDIT_CAP as usize);
    let keys = ShortcutMap::new(
        library,
        PlanRef::from_raw(app().prefs.get()),
        shortcut_context(),
    );
    entries
        .into_iter()
        .map(|a| EditButton::from_action(keys, a))
        .collect()
}

#[derive(Default)]
struct EditToolbar {
    bar: Cell<*mut c_void>,
    entries: RefCell<Rc<[EditButton]>>,
    px: Cell<i32>,
    rows: Cell<i32>,
    width: Cell<i32>,
    updating: Cell<bool>,
}

impl EditToolbar {
    fn reset(&self) {
        self.bar.take();
        self.entries.take();
        self.px.take();
        self.rows.take();
        self.width.take();
        self.updating.take();
    }

    fn buttons(&self) -> Rc<[EditButton]> {
        self.entries.borrow().clone()
    }

    fn current(&self, bar: *mut c_void, entries: &Rc<[EditButton]>) -> bool {
        self.bar.get() == bar && Rc::ptr_eq(entries, &self.entries.borrow())
    }
}

fn context_button(entries: &[EditButton], code: i32) -> Option<&EditButton> {
    entries.get(usize::try_from(code.checked_sub(EDIT_BASE)?).ok()?)
}

thread_local! {
    static EDITING: Rc<EditToolbar> = Rc::default();
}

#[no_mangle]
pub extern "C" fn edit_toolbar() -> *mut c_void {
    EDITING.with(|edit| edit.bar.get())
}

/// # Safety
/// The menu must be live and editable on the editor thread.
#[no_mangle]
pub unsafe extern "C" fn edit_context(m: *mut c_void) {
    if m.is_null() || !editor_available() {
        return;
    }
    let list = unsafe { current_edit_buttons() };
    unsafe { MenuEntries::with_native(m, |menu| edit_commands(menu, &list)) };
}

pub(crate) unsafe fn editing_commands(menu: &MenuEntries) {
    let list = unsafe { current_edit_buttons() };
    edit_commands(menu, &list);
}

fn edit_commands(menu: &MenuEntries, list: &[EditButton]) {
    let mut band = None;
    for item in list {
        if band.is_some_and(|n| n != item.band) {
            menu.separator();
        }
        band = Some(item.band);
        let title = item.title(true);
        if item.children.is_some() {
            if let Some(sub) = item.menu() {
                menu.checked_submenu(sub, &title, item.enabled, item.checked);
            }
        } else {
            menu.checked_command(item.cmd, &title, item.enabled, item.checked);
        }
    }
}

unsafe fn edit_toolbar_command(cmd: i32) -> bool {
    let editing = EDITING.with(Rc::clone);
    if (EDIT_ALIGN..EDIT_ALIGN + 8).contains(&cmd) {
        if selection_count() > 1 {
            let k = cmd - EDIT_ALIGN;
            let label = PlanRef::from_raw(scene_library().data)
                .field(c"editBar")
                .find_id(c"edit.align")
                .field(c"children")
                .at(k)
                .text(c"label");
            app().action.set(fixed_text(label));
            changed(align_items(k));
        }
        return true;
    }
    let entries = editing.buttons();
    let Some(entry) = context_button(&entries, cmd) else {
        return false;
    };
    if editing.updating.get() || !entry.enabled {
        return true;
    }
    let bar = editing.bar.get();
    let mut action = entry.cmd;
    if entry.children.is_some() {
        let mut rect = tagRECT::default();
        if SendMessageW(bar, 1024 + 51, cmd as u64, &raw mut rect as i64) == 0
            || !editing.current(bar, &entries)
        {
            return true;
        }
        MapWindowPoints(bar, null_mut(), (&raw mut rect).cast(), 2);
        let Some(menu) = entry.menu() else {
            return true;
        };
        action = menu.choose_at(
            app().main.get(),
            tagPOINT {
                x: rect.left,
                y: rect.top,
            },
            MenuPlacement::Above,
        );
        if !editing.current(bar, &entries) {
            return true;
        }
    }
    if action != 0 {
        if app().drag.get() != 0 {
            cancel_drag();
        }
        SetFocus(if app().view.get() == PLAN_VIEW {
            app().canvas.get()
        } else {
            app().gl.get()
        });
        run_toolbar(action);
    }
    true
}

unsafe fn edit_notify(n: *mut tagNMHDR) -> bool {
    let editing = EDITING.with(Rc::clone);
    let bar = editing.bar.get();
    if bar.is_null() || editing.updating.get() || (*n).hwndFrom != bar {
        return false;
    }
    let entries = editing.buttons();
    match (*n).code as i32 {
        -710 => edit_toolbar_command((*n.cast::<tagNMTOOLBARW>()).iItem),
        -719 => {
            let tip = n.cast::<tagNMTBGETINFOTIPW>();
            let Some(entry) = context_button(&entries, (*tip).iItem) else {
                return false;
            };
            if (*tip).pszText.is_null() || (*tip).cchTextMax <= 0 {
                return false;
            }
            let title = edit_label(&entry.label, &entry.shortcut, false);
            // SAFETY: WM_NOTIFY supplies the output extent. The private
            // title cannot overlap the native buffer, even for a small tip.
            wide((*tip).pszText, (*tip).cchTextMax, title.as_ptr());
            true
        }
        -713 => {
            let hot = n.cast::<tagNMTBHOTITEM>();
            if let Some(entry) =
                context_button(&entries, (*hot).idNew).filter(|_| (*hot).dwFlags & 32 == 0)
            {
                if !app().status.get().is_null() {
                    let mut text = entry.status_text();
                    SetWindowTextW(app().status.get(), text.as_mut_ptr());
                }
            } else {
                status()
            }
            true
        }
        _ => false,
    }
}

unsafe fn init_edit_bar() {
    let editing = EDITING.with(Rc::clone);
    editing.bar.set(CreateWindowExW(
        0u32,
        wide_ptr!("ToolbarWindow32"),
        wide_ptr!("Edit Toolbar"),
        ((((((((1073741824 | 33554432) | 67108864) | 64) | 4) | 8) | 256) | 2048) | 4096) as u32,
        0,
        0,
        1,
        1,
        app().main.get(),
        null_mut::<c_void>(),
        app().instance.get(),
        null_mut::<c_void>(),
    ));
    if !editing.bar.get().is_null() {
        let bar = editing.bar.get();
        setup_bar(bar, ui_px(24), None, || editing.bar.get() == bar);
    }
}

unsafe fn edit_toolbar_reset() {
    let editing = EDITING.with(Rc::clone);
    let window = editing.bar.take();
    editing.reset();
    if !window.is_null() {
        DestroyWindow(window);
    }
}

fn rows_for(entries: &[EditButton], px: i32, width: i32) -> i32 {
    let mut w = ui_px(4);
    for (i, b) in entries.iter().enumerate() {
        if i != 0 && b.band != entries[i - 1].band {
            w += ui_px(10)
        }
        w += px + ui_px(8) + if b.children.is_some() { ui_px(18) } else { 0 };
    }
    (f64::from(w) / f64::from(width.max(1)))
        .ceil()
        .clamp(1., 4.) as i32
}

unsafe fn edit_rows(editing: &EditToolbar, width: i32) -> i32 {
    if editing.bar.get().is_null()
        || editing.px.get() == 0
        || !PlanRef::from_raw(app().prefs.get()).option(c"showToolbars", true)
    {
        return 0;
    }
    rows_for(&editing.buttons(), editing.px.get(), width)
}

/// # Safety
/// Arrange controls belonging to the active editor thread.
#[no_mangle]
pub unsafe extern "C" fn edit_arrange(width: i32, bottom: i32) -> i32 {
    let editing = EDITING.with(Rc::clone);
    let bar = editing.bar.get();
    if bar.is_null() {
        return 0;
    }
    let buttons = editing.buttons();
    let current = || editing.current(bar, &buttons);
    let rows = edit_rows(&editing, width);
    editing.width.set(width);
    editing.rows.set(rows);
    let mut height = 0;
    if rows > 0 {
        height = editing.px.get() + ui_px(10);
        let count = SendMessageW(bar, 1024 + 24, 0, 0);
        if !current() {
            return 0;
        }
        if count > 0 {
            let mut rect = tagRECT::default();
            SendMessageW(
                bar,
                1024 + 39,
                rows as u64 | (1 << 16),
                &raw mut rect as i64,
            );
            if !current() {
                return 0;
            }
            if SendMessageW(bar, 1024 + 29, (count - 1) as u64, &raw mut rect as i64) != 0 {
                height = height.max(rect.bottom.saturating_add(ui_px(2)));
            }
        }
        if !current() {
            return 0;
        }
        MoveWindow(bar, 0, bottom.saturating_sub(height), width, height, 1);
    }
    if !current() {
        return 0;
    }
    ShowWindow(bar, if height != 0 { 8 } else { 0 });
    height
}

unsafe fn edit_refresh(bars: &Toolbars) {
    let generation = bars.generation.get();
    let icons = bars.icons.borrow().clone();
    let list = icons.as_ref().map_or(null_mut(), |v| v.handle());
    let px = bars.px.get();
    let editing = EDITING.with(Rc::clone);
    let bar = editing.bar.get();
    if bar.is_null() || editing.updating.get() {
        return;
    }
    let _busy = TemporaryCell::new(&editing.updating, true);
    let prior = editing.buttons();
    let next = current_edit_buttons();
    let rebuild = px != editing.px.get()
        || next.len() != prior.len()
        || list != SendMessageW(bar, 1024 + 49, 0, 0) as *mut c_void
        || prior
            .iter()
            .zip(next.iter())
            .any(|(a, b)| a.id != b.id || a.icon != b.icon || a.band != b.band);
    if generation != bars.generation.get() || !editing.current(bar, &prior) {
        return;
    }
    editing.entries.replace(Rc::clone(&next));
    editing.px.set(px);
    let current = || generation == bars.generation.get() && editing.current(bar, &next);
    if rebuild {
        let total = SendMessageW(bar, 1024 + 24, 0, 0);
        for i in (0..total).rev() {
            if !current() {
                return;
            }
            SendMessageW(bar, 1024 + 22, i as u64, 0);
        }
        if !current() {
            return;
        }
        if !setup_bar(bar, px, icons.as_deref(), current) {
            return;
        }
    }
    for (i, a) in next.iter().enumerate() {
        let code = EDIT_BASE + i as i32;
        if !current() {
            return;
        }
        if rebuild {
            if i > 0 && next[i - 1].band != a.band {
                let mut sep = _TBBUTTON {
                    iBitmap: ui_px(8),
                    fsStyle: 1,
                    ..Default::default()
                };
                SendMessageW(bar, 1024 + 68, 1, &raw mut sep as i64);
                if !current() {
                    return;
                }
            }
            let mut button = _TBBUTTON {
                iBitmap: a.icon,
                idCommand: code,
                fsStyle: if a.children.is_some() { 128 } else { 0 },
                iString: -1,
                ..Default::default()
            };
            SendMessageW(bar, 1024 + 68, 1, &raw mut button as i64);
            if !current() {
                return;
            }
        }
        SendMessageW(bar, 1024 + 1, code as u64, i64::from(a.enabled));
        if !current() {
            return;
        }
        SendMessageW(bar, 1024 + 2, code as u64, i64::from(a.checked));
    }
    if current()
        && editing.width.get() != 0
        && edit_rows(&editing, editing.width.get()) != editing.rows.get()
    {
        PostMessageW(app().main.get(), 32768 + 80, 0, 0);
    }
}

#[no_mangle]
pub unsafe extern "C" fn tools_command(cmd: i32) -> bool {
    let bars = BARS.with(Rc::clone);
    if edit_toolbar_command(cmd) {
        return true;
    }
    if let Some(button) = bars.button(cmd) {
        if let Some(key) = button.key.as_deref().filter(|_| !bars.pressed.get()) {
            activate_button(Some(&button), key);
        }
        return true;
    }
    if cmd == BAR_RESET {
        let mut prefs = PlanEdit::from_raw(app().prefs.get());
        let key = arrangement_key(prefs.view());
        prefs.field(c"toolbarArrangement").unset(&key);
    } else if cmd == BAR_PALETTE || cmd == BAR_DROPDOWN {
        setstr(
            app().prefs.get(),
            c"toolbarMode".as_ptr().cast_mut(),
            if cmd == BAR_PALETTE {
                c"palette".as_ptr().cast_mut()
            } else {
                c"dropdown".as_ptr().cast_mut()
            },
        );
        if cmd == BAR_PALETTE {
            panel(P_PALETTE);
        } else {
            panel_close(P_PALETTE);
        }
    } else if cmd >= BAR_CONFIG
        && cmd < BAR_CONFIG + count(get(toolbars(), c"configs".as_ptr().cast_mut()))
    {
        setstr(
            app().prefs.get(),
            c"toolbarConfig".as_ptr().cast_mut(),
            id(at(
                get(toolbars(), c"configs".as_ptr().cast_mut()),
                cmd - BAR_CONFIG,
            )),
        );
    } else if (cmd >= BAR_SIZE
        && cmd < BAR_SIZE + ((size_of::<[i32; 6]>() / size_of::<i32>()) as i32))
    {
        setnum(
            app().prefs.get(),
            c"toolbarButtonSize".as_ptr().cast_mut(),
            SIZES[(cmd - BAR_SIZE) as usize] as f64,
        );
    } else if cmd >= BAR_TOGGLE && cmd < BAR_TOGGLE + 48 {
        let mut prefs = PlanEdit::from_raw(app().prefs.get());
        let layout = ToolbarLayout::current(PlanRef::from_raw(scene_library().data), prefs.view());
        if let Some(spec) = layout.sections().nth((cmd - BAR_TOGGLE) as usize) {
            toggle_bar(prefs, spec.id())
        }
    } else {
        return false;
    }
    changed_bars();
    return true;
}

unsafe fn bar_context(h: *mut c_void, mut pt: tagPOINT) {
    let bars = BARS.with(Rc::clone);
    let generation = bars.generation.get();
    if pt.x == -1 && pt.y == -1 {
        GetCursorPos(&mut pt);
    }
    let Some(menu) = ToolMenu::new() else { return };
    tools_menu(menu.raw());
    let cmd = menu.choose(h, pt);
    if generation == bars.generation.get() {
        run_toolbar(cmd);
    }
}

unsafe fn family_popup(button: &ToolButton) {
    let bars = BARS.with(Rc::clone);
    if button.family.is_none() || !button.current(&bars) {
        return;
    }
    let children: Vec<_> = button
        .family_view()
        .field(c"children")
        .children()
        .map(|child| child.as_text().to_owned())
        .collect();
    let Some(menu) = ToolMenu::new() else { return };
    for (i, key) in children.iter().enumerate() {
        let library = PlanRef::from_raw(scene_library().data);
        let cmd = toolbar_command(library, key);
        let keys = ShortcutMap::new(
            library,
            PlanRef::from_raw(app().prefs.get()),
            shortcut_context(),
        );
        let title = full_label(keys, key, true);
        let active = enabled(cmd);
        let marked = checked(cmd);
        if !button.current(&bars) {
            return;
        }
        menu.checked_command(i as i32 + 1, &title, active, marked);
    }
    menu.separator();
    menu.command(1000, wide_str!("Default Settings..."), true);
    let mut rect = tagRECT::default();
    SendMessageW(
        button.bar,
        1024 + 51,
        button.code as u64,
        &raw mut rect as i64,
    );
    if !button.current(&bars) {
        return;
    }
    MapWindowPoints(button.bar, null_mut(), (&raw mut rect).cast(), 2);
    let pos = menu.choose_at(
        app().main.get(),
        tagPOINT {
            x: rect.left,
            y: rect.bottom,
        },
        MenuPlacement::Below,
    );
    if !button.current(&bars) {
        return;
    }
    if pos == 1000 {
        button_defaults(button);
    } else if let Some(key) = pos.checked_sub(1).and_then(|i| children.get(i as usize)) {
        activate_button(Some(button), key);
    }
}

unsafe fn hit_button(h: *mut c_void, mut pt: tagPOINT) -> Option<ToolButton> {
    let bars = BARS.with(Rc::clone);
    let generation = bars.generation.get();
    let index = SendMessageW(h, 1024 + 69, 0, &raw mut pt as i64);
    let mut tb = _TBBUTTON::default();
    if index < 0
        || generation != bars.generation.get()
        || SendMessageW(h, 1024 + 23, index as u64, &raw mut tb as i64) == 0
    {
        return None;
    }
    bars.button(tb.idCommand)
        .filter(|btn| btn.generation == generation && btn.bar == h)
}

unsafe fn show_chevron(index: usize, mut rect: tagRECT) {
    let bars = BARS.with(Rc::clone);
    let generation = bars.generation.get();
    let Some(group) = bars.group(index) else {
        return;
    };
    let Some(menu) = ToolMenu::new() else { return };
    for slot in bars.members(&group) {
        let button = slot.borrow().clone();
        if button.key.is_none() {
            continue;
        }
        let active = enabled(button.cmd);
        if !button.current(&bars) {
            return;
        }
        menu.command(button.code, &button.label, active);
    }
    MapWindowPoints(bars.rebar.get(), null_mut(), (&raw mut rect).cast(), 2);
    let cmd = menu.choose_at(
        app().main.get(),
        tagPOINT {
            x: rect.left,
            y: rect.bottom,
        },
        MenuPlacement::Below,
    );
    if generation != bars.generation.get() {
        return;
    }
    if let Some(button) = bars.button(cmd).filter(|b| b.bar == group.h) {
        if button.family.is_some() {
            family_popup(&button)
        } else if let Some(key) = button.key.as_deref() {
            activate_button(Some(&button), key)
        }
    }
}

/// # Safety
/// WM_NOTIFY supplies a correctly sized notification for the given code.
/// For infotips its output must be writable for cchTextMax units.
#[no_mangle]
pub unsafe extern "C" fn tools_notify(n: *mut tagNMHDR) -> bool {
    let bars = BARS.with(Rc::clone);
    if bars.rebar.get().is_null() || bars.busy.get() || n.is_null() {
        return false;
    }
    if edit_notify(n) {
        return true;
    }
    let from = (*n).hwndFrom;
    let code = (*n).code as i32;
    if from == bars.rebar.get() {
        match code {
            -836 => save_positions(),
            -841 => {
                let rb = n.cast::<tagNMREBARCHEVRON>();
                show_chevron((*rb).wID as usize, (*rb).rc);
            }
            -831 => {
                PostMessageW(app().main.get(), 32768 + 80, 0, 0);
            }
            _ => return false,
        }
        return true;
    }
    let resolve = |id| bars.button(id).filter(|b| b.bar == from);
    match code {
        -710 => {
            if let Some(button) =
                resolve((*n.cast::<tagNMTOOLBARW>()).iItem).filter(|b| b.family.is_some())
            {
                family_popup(&button);
                return true;
            }
        }
        -719 => {
            let tip = n.cast::<tagNMTBGETINFOTIPW>();
            let Some(button) = resolve((*tip).iItem) else {
                return false;
            };
            let capacity = (*tip).cchTextMax;
            if capacity > 0 && !(*tip).pszText.is_null() {
                let text = wide_content(&button.label);
                let n = text.len().min(capacity as usize - 1);
                // SAFETY: Windows supplies the bounded output and the label
                // lives in an independent snapshot, including for tiny tips.
                put_wide((*tip).pszText, capacity as usize, &text[..n]);
                return true;
            }
        }
        -713 => {
            let hot = n.cast::<tagNMTBHOTITEM>();
            if (*hot).dwFlags & 32 != 0 || resolve((*hot).idNew).is_none() {
                status();
            } else if let Some(mut button) = resolve((*hot).idNew) {
                if let Some(key) = button.key.as_deref() {
                    let a = PlanRef::from_raw(scene_library().data)
                        .field(c"actions")
                        .find_id(key);
                    let mut hint = [0; 1024];
                    write_wide(&mut hint, a.text(c"hint"));
                    let label = if hint[0] != 0 {
                        hint.as_mut_ptr()
                    } else {
                        button.label.as_mut_ptr()
                    };
                    if !app().status.get().is_null() {
                        SetWindowTextW(app().status.get(), label);
                    }
                }
            }
        }
        _ => {}
    }
    false
}

unsafe fn current_view_focus() {
    let h: *mut c_void = workspace_active();
    SetFocus(if !h.is_null() {
        h
    } else {
        (if app().view.get() == PLAN_VIEW {
            app().canvas.get()
        } else {
            app().gl.get()
        })
    });
}

#[no_mangle]
pub unsafe extern "C" fn toolbar_control(name: *mut i8) -> *mut c_void {
    if name.is_null() {
        return null_mut();
    }
    let name = CStr::from_ptr(name);
    BARS.with(|bars| {
        bars.buttons
            .iter()
            .take(bars.n.get() as usize)
            .find_map(|slot| {
                let btn = slot.borrow();
                (!btn.field.is_null() && btn.control.as_deref() == Some(name)).then_some(btn.field)
            })
            .unwrap_or(null_mut())
    })
}

/// Windows lends a DRAWITEMSTRUCT with a live DC for this callback.
/// Copy its coordinates before command lookup and pin all row data.
unsafe fn search_draw(item: tagDRAWITEMSTRUCT) -> bool {
    let bars = BARS.with(Rc::clone);
    let Some(search) = SearchControl::get(&bars) else {
        return false;
    };
    if item.CtlType != 3 || item.hwndItem != search.handle || item.itemState & 4096 != 0 {
        return false;
    }
    let results = search.results();
    let icons = bars.icons.borrow().clone();
    let px = bars.px.get();
    let action = results.get(item.itemID as usize);
    let details = action.map(|a| {
        // SAFETY: only read the current catalog while looking up numbers.
        let (command, index) = unsafe {
            let lib = PlanRef::from_raw(scene_library().data);
            (toolbar_command(lib, &a.id), icon_number(lib, &a.id))
        };
        (a, enabled(command), index)
    });
    if !search.matches(&results) {
        return true;
    }
    let Some(mut canvas) = (unsafe { SavedDc::save(item.hDC) }) else {
        return false;
    };
    let active = item.itemState & 1 != 0 && !results.is_empty();
    canvas.fill(
        item.rcItem,
        if active {
            ui_colors().pressed
        } else {
            ui_colors().field
        },
    );
    // SAFETY: the editor retains its UI font through this synchronous
    // paint. Restoring the saved DC deselects the font on all exits.
    unsafe { canvas.transparent_font(app().font.get()) };
    let mut r = item.rcItem;
    r.left += ui_px(6);
    r.right -= ui_px(6);
    let muted = ui_colors().muted;
    if let Some((action, available, index)) = details {
        if let Some(list) = icons.as_ref() {
            list.draw(
                &mut canvas,
                index,
                tagPOINT {
                    x: r.left,
                    y: (r.top + r.bottom - px) / 2,
                },
                if available {
                    ImageStyle::Transparent
                } else {
                    ImageStyle::Dimmed
                },
            );
        }
        r.left += px + ui_px(8);
        let mut name = [0; 512];
        let mut path = [0; 512];
        let mut key = [0; 96];
        write_wide(&mut name, &action.name);
        write_wide(&mut path, &action.path);
        write_wide(&mut key, &action.key);
        if key[0] != 0 {
            canvas.label(r, muted, &key, LabelAlignment::Right, true);
            if let Some(size) = canvas.measure_label(query_text(&key)) {
                r.right -= size.cx + ui_px(10);
            }
        }
        if path[0] != 0 {
            let mut p = r;
            p.top = (r.top + r.bottom) / 2;
            r.bottom = p.top;
            canvas.label(p, muted, &path, LabelAlignment::Left, true);
        }
        let ink = if available { ui_colors().text } else { muted };
        canvas.label(r, ink, &name, LabelAlignment::Left, true);
    } else if results.is_empty() && item.itemID == 0 {
        canvas.label(
            r,
            muted,
            wide_str!("No tools found"),
            LabelAlignment::Left,
            true,
        );
    }
    true
}

/// Search results outlive the query callback that collected them. Keep
/// identifiers and display strings independent of the current catalog.
struct ToolResult {
    id: CString,
    name: CString,
    path: CString,
    hint: CString,
    key: CString,
}

fn tool_results(query: &[u16], keys: ShortcutMap<'_>) -> Rc<[ToolResult]> {
    let actions = keys.library.field(c"actions");
    matching_tools(query, keys.library, TOOL_MATCH_LIMIT as usize)
        .into_iter()
        .map(|index| {
            let a = actions.at(index);
            ToolResult {
                id: a.id().to_owned(),
                name: search_label(a).to_owned(),
                path: a.text(c"path").to_owned(),
                hint: a.text(c"hint").to_owned(),
                key: keys.caption(a).to_owned(),
            }
        })
        .collect()
}

fn query_text(query: &[u16]) -> &[u16] {
    &query[..query.iter().position(|&c| c == 0).unwrap_or(query.len())]
}

fn matching_index(current: i32, down: bool, rows: usize) -> Option<i32> {
    let count = i32::try_from(rows).ok().filter(|n| *n != 0)?;
    let shift = if down { 1 } else { -1 };
    Some((current.clamp(0, count - 1) + shift).rem_euclid(count))
}

/// One toolbar generation owns the combo. A send can rebuild it and
/// Windows may immediately reuse both window handles.
#[derive(Copy, Clone)]
struct SearchControl<'a> {
    bars: &'a Toolbars,
    generation: u64,
    rebar: *mut c_void,
    handle: *mut c_void,
}

impl<'a> SearchControl<'a> {
    fn get(bars: &'a Toolbars) -> Option<Self> {
        let rebar = bars.rebar.get();
        let handle = bars.search.get();
        (!handle.is_null() && !rebar.is_null()).then_some(Self {
            bars,
            generation: bars.generation.get(),
            rebar,
            handle,
        })
    }
    fn current(self) -> bool {
        self.bars.generation.get() == self.generation
            && self.bars.rebar.get() == self.rebar
            && self.bars.search.get() == self.handle
    }
    fn results(self) -> Rc<[ToolResult]> {
        self.bars.results.borrow().clone()
    }
    fn matches(self, rows: &Rc<[ToolResult]>) -> bool {
        self.current() && Rc::ptr_eq(rows, &self.bars.results.borrow())
    }

    // Only the editor thread can send to the live search combo. The
    // ranges, item indices and dropdown flags are scalar parameters.
    unsafe fn select(self, range: u32) {
        if self.current() {
            unsafe { SendMessageW(self.handle, 322, 0, i64::from(range)) };
        }
    }
    unsafe fn restore(self, range: u32) {
        if !self.current() {
            return;
        }
        let rows = self.results();
        let mut query = self.bars.query.get();
        query[255] = 0;
        unsafe { SetWindowTextW(self.handle, query.as_mut_ptr()) };
        if self.matches(&rows) {
            unsafe { self.select(range) };
        }
    }
    unsafe fn step(self, down: bool) {
        let rows = self.results();
        if rows.is_empty() || !self.current() {
            return;
        }
        if unsafe { IsWindowVisible(self.handle) } != 0
            && unsafe { SendMessageW(self.handle, 343, 0, 0) } == 0
            && self.matches(&rows)
        {
            unsafe { SendMessageW(self.handle, 335, 1, 0) };
        }
        if self.matches(&rows) {
            if let Some(next) = matching_index(self.bars.highlight.get(), down, rows.len()) {
                unsafe { self.highlight(next) };
            }
        }
    }
    unsafe fn highlight(self, index: i32) {
        let rows = self.results();
        let Some(action) = rows.get(index as usize) else {
            return;
        };
        if !self.current() {
            return;
        }
        self.bars.highlight.set(index);
        let mut info = tagCOMBOBOXINFO {
            cbSize: size_of::<tagCOMBOBOXINFO>() as u32,
            ..Default::default()
        };
        let live = || self.matches(&rows) && self.bars.highlight.get() == index;
        if unsafe { GetComboBoxInfo(self.handle, &mut info) } != 0
            && !info.hwndList.is_null()
            && live()
        {
            unsafe { SendMessageW(info.hwndList, 390, index as u64, 0) };
        }
        if !live() {
            return;
        }
        let mut hint = [0u16; 1024];
        write_wide(
            &mut hint,
            if action.hint.is_empty() {
                &action.name
            } else {
                &action.hint
            },
        );
        let status = app().status.get();
        if !status.is_null() {
            unsafe { SetWindowTextW(status, hint.as_mut_ptr()) };
        }
    }
    unsafe fn clear(self) {
        if !self.current() {
            return;
        }
        let editing = TemporaryCell::new(&self.bars.editing, true);
        self.bars.query.set([0; 256]);
        let empty = Rc::default();
        self.bars.results.replace(Rc::clone(&empty));
        self.bars.highlight.set(0);
        unsafe { SendMessageW(self.handle, 335, 0, 0) };
        if self.matches(&empty) {
            unsafe { SendMessageW(self.handle, 331, 0, 0) };
        }
        if self.matches(&empty) {
            unsafe { SetWindowTextW(self.handle, wide_ptr!("")) };
        }
        std::mem::drop(editing);
        if self.matches(&empty) {
            unsafe { current_view_focus() };
        }
        if self.matches(&empty) {
            unsafe { status() };
        }
    }

    unsafe fn choose(self, index: i32) {
        // Keep the accepted command alive even if clearing the field
        // rebuilds the toolbar before the command is posted.
        let rows = self.results();
        let Some(action) = rows.get(index as usize) else {
            return;
        };
        if !self.current() {
            return;
        }
        let command =
            unsafe { toolbar_command(PlanRef::from_raw(scene_library().data), &action.id) };
        let available = enabled(command);
        if !self.matches(&rows) {
            return;
        }
        if !available {
            let mut label = [0u16; 512];
            write_wide(&mut label, &action.name);
            let mut message = query_text(&label).to_vec();
            message.extend_from_slice(wide_str!(" is not available right now."));
            if !app().status.get().is_null() {
                unsafe { SetWindowTextW(app().status.get(), message.as_mut_ptr()) };
            }
            return;
        }
        unsafe {
            self.clear();
            activate_button(None, &action.id);
        }
    }
}

unsafe fn list_matches(search: SearchControl<'_>) {
    let bars = search.bars;
    let h = search.handle;
    if bars.editing.get() || !search.current() {
        return;
    }
    let initial = search.results();
    let _editing = TemporaryCell::new(&bars.editing, true);
    let mut query = [0u16; 256];
    GetWindowTextW(h, query.as_mut_ptr(), query.len() as i32);
    if !search.matches(&initial) {
        return;
    }
    let range = SendMessageW(h, 320, 0, 0) as u32;
    if !search.matches(&initial) {
        return;
    }
    let line = query_text(&query);
    let has_query = line.iter().any(|&c| !search_space(c));
    let keys = ShortcutMap::new(
        PlanRef::from_raw(scene_library().data),
        PlanRef::from_raw(app().prefs.get()),
        shortcut_context(),
    );
    let results = tool_results(line, keys);
    bars.query.set(query);
    bars.results.replace(results.clone());
    bars.highlight.set(0);
    let live = || search.matches(&results);
    SendMessageW(h, 331, 0, 0);
    for item in results.iter() {
        if !live() {
            return;
        }
        let line = joined_label(&[&item.name, c"      ", &item.path, c"     ", &item.key]);
        let mut label = [0; 1024];
        write_wide(&mut label, &line);
        SendMessageW(h, 323, 0, label.as_ptr() as i64);
    }
    if !live() {
        return;
    }
    if results.is_empty() && has_query {
        SendMessageW(h, 323, 0, wide_ptr!("No tools found") as i64);
    }
    if live() && IsWindowVisible(h) != 0 {
        SendMessageW(h, 335, has_query as u64, 0);
    }
    if !live() {
        return;
    }
    search.restore(range);
    if !live() {
        return;
    }
    if results.is_empty() {
        status();
    } else {
        search.highlight(0);
    }
}

/// # Safety
/// Use the search control attached to the editor's live toolbar.
#[no_mangle]
pub unsafe extern "C" fn tools_focus_search() -> bool {
    if !on_editor_thread() {
        return false;
    }
    let bars = BARS.with(Rc::clone);
    let Some(search) = SearchControl::get(&bars) else {
        return false;
    };
    if unsafe { IsWindowVisible(search.handle) } == 0 {
        return false;
    }
    unsafe {
        SetFocus(search.handle);
        search.select(0xffff0000);
    }
    search.current()
}

/// # Safety
/// A non-null pointer must identify a readable message from the editor
/// queue with its native payload live for the duration of dispatch.
#[no_mangle]
pub unsafe extern "C" fn tools_input(m: *mut tagMSG) -> bool {
    if m.is_null() || !on_editor_thread() {
        return false;
    }
    unsafe { route_toolbar_input(m.read_unaligned()) }
}

/// # Safety
/// The editor thread provides a queued message. Its payload is valid
/// until the last synchronous dispatch returns.
pub unsafe fn route_toolbar_input(mut event: tagMSG) -> bool {
    if !on_editor_thread() || event.message != 256 || event.hwnd.is_null() {
        return false;
    }
    let bars = BARS.with(Rc::clone);
    let generation = bars.generation.get();
    let rebar = bars.rebar.get();
    if rebar.is_null() || unsafe { IsChild(rebar, event.hwnd) } == 0 {
        return false;
    }
    let ctrl = GetKeyState(17) < 0;
    if unsafe {
        view_shortcut(
            event.wParam as i32,
            ctrl,
            GetKeyState(16) < 0,
            GetKeyState(18) < 0,
        )
    } || generation != bars.generation.get()
        || rebar != bars.rebar.get()
        || unsafe { IsChild(rebar, event.hwnd) } == 0
    {
        return true;
    }
    if let Some(search) = SearchControl::get(&bars)
        .filter(|s| event.hwnd == s.handle || unsafe { IsChild(s.handle, event.hwnd) } != 0)
    {
        match event.wParam {
            38 | 40 => {
                unsafe { search.step(event.wParam == 40) };
                return true;
            }
            13 => {
                unsafe { search.choose(bars.highlight.get()) };
                return true;
            }
            27 => {
                unsafe { search.clear() };
                return true;
            }
            65 if ctrl => {
                unsafe { search.select(0xffff0000) };
                return true;
            }
            _ => {}
        }
    }
    if event.wParam == 9 {
        unsafe { current_view_focus() };
    } else {
        unsafe {
            TranslateMessage(&mut event);
            DispatchMessageW(&mut event);
        }
    }
    true
}

unsafe fn field_action(btn: &ToolButton, notify: i32) -> bool {
    let bars = BARS.with(Rc::clone);
    if (bars.busy.get() as i32) != 0 || (bars.editing.get() as i32) != 0 {
        return false;
    }
    if let Some(search) =
        SearchControl::get(&bars).filter(|s| btn.field == s.handle && btn.current(&bars))
    {
        if notify == 5 || (notify == 3 && bars.query.get()[0] != 0) {
            list_matches(search);
        }
        if notify == 9 {
            let rows = search.results();
            let index = SendMessageW(btn.field, 327, 0, 0) as i32;
            if btn.current(&bars) && search.matches(&rows) {
                search.choose(index);
            }
        }
        if notify == 8 && bars.query.get()[0] != 0 {
            let _editing = TemporaryCell::new(&bars.editing, true);
            let n = query_text(&bars.query.get()).len() as u32;
            search.restore(n | (n << 16));
        }
        if notify == 4 {
            status();
        }
    } else if notify == 9 || notify == 1 {
        let index: i32 = (SendMessageW(btn.field, 327u32, 0u64, 0i64) as u32) as i32;
        if index < 0 || !btn.current(&bars) {
            return true;
        }
        if btn.control.as_deref() == Some(c"floor") {
            if index != app().level.get() {
                change_floor(index);
            }
        } else if btn.control.as_deref() == Some(c"viewTab") {
            let active: i32 = if !app().tab.get().is_null() {
                (SendMessageW(app().tab.get(), (4864 + 11) as u32, 0u64, 0i64) as i32)
            } else {
                (-1i32)
            };
            if index != active && btn.current(&bars) {
                view_select(index);
            }
        } else if btn.control.as_deref() == Some(c"planView") {
            let view: *mut Json = at(get(plan(), c"layerSets".as_ptr().cast_mut()), index);
            if !view.is_null() && !is(plan(), c"activeLayerSet".as_ptr().cast_mut(), id(view)) {
                run_toolbar(LAYER_SETS + index);
            }
        }
    }
    return true;
}

unsafe fn cancel_hold(h: *mut c_void) {
    let bars = BARS.with(Rc::clone);
    KillTimer(h, 9447u64);
    bars.holding.set(0);
}

unsafe extern "C" fn toolbar_proc(
    h: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    sid: u64,
    data: u64,
) -> i64 {
    let bars = BARS.with(Rc::clone);
    if (sid == 2 && data != bars.generation.get())
        || (sid == 1 && h != bars.rebar.get() && h != bars.parent.get())
    {
        return DefSubclassProc(h, msg, wp, lp);
    }
    if msg == 43 && lp != 0 {
        // SAFETY: copy the WM_DRAWITEM data before looking up commands.
        let item = unsafe { (lp as *const tagDRAWITEMSTRUCT).read_unaligned() };
        if unsafe { search_draw(item) } {
            return 1;
        }
    }
    if msg == 123u32 {
        bar_context(
            h,
            tagPOINT {
                x: ((((lp as u64) & 65535u64) as u16) as i16) as i32,
                y: (((((lp as u64) >> 16) & 65535u64) as u16) as i16) as i32,
            },
        );
        return 0i64;
    }
    if msg == 273u32 {
        if let Some(btn) = bars.button(wp as u16 as i32) {
            if !btn.field.is_null() && lp as *mut c_void == btn.field {
                field_action(&btn, (wp >> 16) as u16 as i32);
            } else if btn.field.is_null() && !bars.busy.get() && lp as *mut c_void == btn.bar {
                tools_command(btn.code);
            }
            return 0;
        }
    }
    if msg == 78u32 && (tools_notify(lp as *mut tagNMHDR) as i32) != 0 {
        return 0i64;
    }
    if sid == 2u64 {
        if msg == 513u32 || msg == 515u32 {
            let pt: tagPOINT = tagPOINT {
                x: ((((lp as u64) & 65535u64) as u16) as i16) as i32,
                y: (((((lp as u64) >> 16) & 65535u64) as u16) as i16) as i32,
            };
            let hit = hit_button(h, pt);
            if data != bars.generation.get() {
                return 0;
            }
            bars.pressed.set(false);
            cancel_hold(h);
            if let Some(btn) = hit.filter(|b| b.family.is_some()) {
                if msg == 515u32 {
                    button_defaults(&btn);
                    return 0i64;
                }
                if bars.dropdown.get() {
                    bars.holding.set(btn.code);
                    SetTimer(h, 9447u64, 350u32, None);
                    let mut ev: tagTRACKMOUSEEVENT = tagTRACKMOUSEEVENT {
                        cbSize: (size_of::<tagTRACKMOUSEEVENT>() as u32),
                        dwFlags: 2u32,
                        hwndTrack: h,
                        dwHoverTime: 0u32,
                    };
                    TrackMouseEvent(&raw mut ev);
                }
            }
        }
        if msg == 31u32 && GetCapture() == h && !bars.pressed.get() {
            bars.pressed.set(true);
            SendMessageW(
                h,
                514u32,
                0u64,
                ((((((((-1i32 as u64) & 65535u64) as u16) as u32)
                    | (((((-1i32 as u64) & 65535u64) as u16) as u32) << 16))
                    as i32) as u32) as i64),
            );
            bars.pressed.set(false);
        }
        if msg == 275u32 && wp == 9447u64 && bars.holding.get() != 0 {
            let button = bars.button(bars.holding.get());
            cancel_hold(h);
            if let Some(btn) = button.filter(|btn| btn.bar == h && GetCapture() == h) {
                SendMessageW(h, 31, 0, 0);
                family_popup(&btn);
            }
            return 0;
        }
        if (msg == 514u32 || msg == 533u32 || msg == 675u32 || msg == 31u32)
            && bars.holding.get() != 0
        {
            cancel_hold(h);
        }
    }
    return DefSubclassProc(h, msg, wp, lp);
}

unsafe fn create_combo(btn: &ToolButton, width: i32) -> *mut c_void {
    let bars = BARS.with(Rc::clone);
    let search: bool = btn.control.as_deref() == Some(c"search");
    let kind: u32 = (if (search as i32) != 0 {
        (((2 | 64) | 512) | 16)
    } else {
        3
    }) as u32;
    let h: *mut c_void = CreateWindowExW(
        0u32,
        wide_ptr!("COMBOBOX"),
        wide_ptr!(""),
        (((((1073741824 | 268435456) | 65536) | 2097152) | 1024) as u32) | kind,
        0,
        0,
        width,
        ui_px(310),
        btn.bar,
        (btn.code as i64) as *mut c_void,
        app().instance.get(),
        null_mut::<c_void>(),
    );
    if h.is_null() {
        return null_mut::<c_void>();
    }
    SendMessageW(h, 48u32, app().font.get() as u64, 1i64);
    if search {
        bars.search.set(h);
        SendMessageW(
            h,
            339u32,
            0u64,
            (fmax(ui_px(40) as f64, (bars.px.get() + ui_px(4)) as f64) as i32) as i64,
        );
        ((SendMessageW(
            h,
            321u32,
            ((((size_of::<[u16; 256]>() / size_of::<u16>()) as i32) - 1) as u64),
            0i64,
        ) as u32) as i32);
        SendMessageW(h, (5888 + 3) as u32, 0u64, wide_ptr!("Tool Search") as i64);
    }
    SendMessageW(
        h,
        352u32,
        ui_px(if (search as i32) != 0 { 480 } else { 300 }) as u64,
        0i64,
    );
    return h;
}

unsafe fn update_button(bars: &Toolbars, index: usize, mut button: ToolButton) {
    let Some(key) = button.key.as_deref() else {
        return;
    };
    if !button.field.is_null() || !button.current(bars) {
        return;
    }
    let generation = bars.generation.get();
    let Some(slot) = bars.buttons.get(index) else {
        return;
    };
    let current = || generation == bars.generation.get() && slot.borrow().bar == button.bar;
    // SAFETY: catalog and preferences are only read until the first send.
    let library = unsafe { PlanRef::from_raw(scene_library().data) };
    let prefs = unsafe { PlanRef::from_raw(app().prefs.get()) };
    let selected = if button.family.is_some() {
        active_child(button.family_view(), library, prefs, active_tool())
    } else {
        key
    };
    let cmd = toolbar_command(library, selected);
    let icon = (cmd != button.cmd || selected != key)
        .then(|| library.field(c"icons").number(selected, -2.) as i32);
    let keys = ShortcutMap::new(library, prefs, shortcut_context());
    let label = full_label(keys, selected, true);
    if selected != key {
        button.key = Some(Rc::from(selected));
    }
    button.cmd = cmd;
    button.label = label;
    if !current() {
        return;
    }
    slot.replace(button.clone());
    let state = 4 * i32::from(enabled(cmd)) | i32::from(checked(cmd));
    if !current() {
        return;
    }
    let code = button.code as u64;
    // SAFETY: these toolbar messages take only scalar arguments. Stop if
    // any of the synchronous sends replaced this generation of buttons.
    let old = unsafe { SendMessageW(button.bar, 1024 + 18, code, 0) } as i32;
    if current() && old & 5 != state {
        unsafe {
            SendMessageW(button.bar, 1024 + 17, code, state as i64);
        }
    }
    if let Some(icon) = icon.filter(|_| current()) {
        unsafe {
            SendMessageW(button.bar, 1024 + 43, code, icon as i64);
        }
    }
}

fn button_data(
    library: PlanRef<'_>,
    prefs: PlanRef<'_>,
    item: PlanRef<'_>,
    active: i32,
    view: i32,
) -> Option<ToolButton> {
    let mut button = ToolButton::default();
    if !item.field(c"control").is_null() {
        button.control = Some(Rc::from(item.text(c"control")));
        return Some(button);
    }
    let family = library
        .property(c"toolbars.families")
        .children()
        .find(|f| f.is(c"family", item.text(c"family")));
    let key = if let Some(family) = family {
        button.family = family.duplicate().map(Rc::new);
        active_child(family, library, prefs, active)
    } else {
        item.as_text()
    };
    button.cmd = toolbar_command(library, key);
    if button.cmd == 0 {
        return None;
    }
    button.key = Some(Rc::from(key));
    button.label = full_label(ShortcutMap::new(library, prefs, view), key, true);
    button.native_label = Some(Rc::new(button.label));
    Some(button)
}

unsafe fn make_button(h: *mut c_void, item: PlanRef<'_>) {
    let bars = BARS.with(Rc::clone);
    let index = bars.n.get();
    let Some(slot) = bars.buttons.get(index as usize) else {
        return;
    };
    let generation = bars.generation.get();
    let current = || generation == bars.generation.get() && index == bars.n.get();
    let library = PlanRef::from_raw(scene_library().data);
    let prefs = PlanRef::from_raw(app().prefs.get());
    let Some(mut btn) = button_data(library, prefs, item, active_tool(), shortcut_context()) else {
        return;
    };
    let icon = btn
        .key
        .as_deref()
        .map(|key| library.field(c"icons").number(key, -2.) as i32);
    btn.code = 8700 + index;
    btn.generation = generation;
    btn.bar = h;
    btn.index = SendMessageW(h, 1024 + 24, 0, 0) as i32;
    if !current() {
        return;
    }
    let mut button = _TBBUTTON {
        idCommand: btn.code,
        fsState: 4,
        ..Default::default()
    };
    if let Some(control) = btn.control.as_deref() {
        let width = ui_px(match control.to_bytes() {
            b"floor" => 116,
            b"search" => 168,
            _ => 142,
        });
        button.fsStyle = 1;
        button.iBitmap = width + ui_px(4);
        btn.field = create_combo(&btn, width);
        if !current() || btn.field.is_null() {
            return;
        }
    } else if let (Some(icon), Some(label)) = (icon, btn.native_label.as_ref()) {
        button.iBitmap = icon;
        button.fsStyle = if btn.family.is_some() && bars.dropdown.get() {
            8
        } else {
            0
        };
        button.iString = label.as_ptr() as i64;
    }
    slot.replace(btn.clone());
    bars.n.set(index + 1);
    // SAFETY: the native button is read synchronously and both its local
    // owner and the published slot hold the initial label allocation.
    if SendMessageW(h, 1024 + 68, 1, &raw mut button as i64) == 0 && btn.current(&bars) {
        bars.n.set(index);
        slot.take();
        if !btn.field.is_null() {
            if bars.search.get() == btn.field {
                bars.search.set(null_mut());
            }
            DestroyWindow(btn.field);
        }
    }
}

unsafe fn align_fields(bars: &Toolbars, group: &ToolGroup) {
    for slot in bars.members(group) {
        let btn = slot.borrow().clone();
        if btn.field.is_null() {
            continue;
        }
        let mut rect = tagRECT::default();
        if SendMessageW(btn.bar, 1024 + 29, btn.index as u64, &raw mut rect as i64) != 0
            && btn.current(bars)
        {
            let width = ui_px(8).max(rect.right - rect.left - ui_px(4));
            let offset = 0.max((rect.bottom - rect.top - ui_px(24)) / 2);
            SetWindowPos(
                btn.field,
                null_mut(),
                rect.left + ui_px(2),
                rect.top + offset,
                width,
                ui_px(310),
                16,
            );
        }
        if !btn.current(bars) {
            return;
        }
    }
}

/// A toolbar child belongs to the rebar only after RB_INSERTBAND
/// succeeds. Until then, release it on any interrupted setup and only
/// roll back buttons belonging to the same generation.
struct PendingBand<'a> {
    bars: &'a Toolbars,
    generation: u64,
    number: i32,
    start: i32,
    window: *mut c_void,
    installed: bool,
    icons: Option<Rc<ControlImages>>,
}

impl PendingBand<'_> {
    fn same_slot(&self) -> bool {
        self.generation == self.bars.generation.get() && self.number == self.bars.ng.get()
    }
    fn owns_window(&self) -> bool {
        let mut data = 0;
        // SAFETY: look up our own subclass and receive one integer in a
        // local. A destroyed child or reused handle has no matching tag.
        unsafe {
            GetWindowSubclass(self.window, toolbar_proc, 2, &mut data) != 0
                && data == self.generation
        }
    }
    fn current(&self) -> bool {
        self.same_slot() && self.owns_window()
    }
}
impl Drop for PendingBand<'_> {
    fn drop(&mut self) {
        if self.installed {
            return;
        }
        if self.owns_window() {
            // SAFETY: this editor thread still owns the provisional child.
            unsafe { DestroyWindow(self.window) };
        }
        if self.same_slot() {
            let end = self.bars.n.replace(self.start);
            for index in self.start..end {
                if let Some(slot) = self.bars.buttons.get(index as usize) {
                    let button = slot.take();
                    if !button.field.is_null() && self.bars.search.get() == button.field {
                        self.bars.search.set(null_mut());
                    }
                }
            }
        }
    }
}

unsafe fn add_section(spec: PlanRef<'_>, first: bool) {
    let bars = BARS.with(Rc::clone);
    let generation = bars.generation.get();
    let number = bars.ng.get();
    let Some(slot) = bars.groups.get(number as usize) else {
        return;
    };
    let h = CreateWindowExW(
        0,
        wide_ptr!("ToolbarWindow32"),
        wide_ptr!(""),
        1073741824 | 268435456 | 33554432 | 67108864 | 64 | 4 | 8 | 256 | 2048 | 4096,
        0,
        0,
        1,
        1,
        bars.rebar.get(),
        (8700 + 160 + number) as *mut c_void,
        app().instance.get(),
        null_mut(),
    );
    if h.is_null() {
        return;
    }
    if generation != bars.generation.get()
        || bars.ng.get() != number
        || SetWindowSubclass(h, toolbar_proc, 2, generation) == 0
    {
        // This new window has not yet been handed to the rebar.
        DestroyWindow(h);
        return;
    }
    let start = bars.n.get();
    let mut pending = PendingBand {
        bars: &bars,
        generation,
        number,
        start,
        window: h,
        installed: false,
        icons: bars.icons.borrow().clone(),
    };
    let current = || pending.current();
    if !setup_bar(h, bars.px.get(), pending.icons.as_deref(), current) {
        return;
    }
    for item in spec.field(c"items").children() {
        if !current() {
            return;
        }
        make_button(h, item);
    }
    if !current() {
        return;
    }
    let group = ToolGroup {
        h,
        key: spec.id().to_owned(),
        first: start,
        count: bars.n.get() - start,
    };
    if group.count == 0 {
        DestroyWindow(h);
        return;
    }
    let mut measured = tagSIZE::default();
    SendMessageW(h, 1024 + 83, 0, &raw mut measured as i64);
    if !current() {
        return;
    }
    let width = ui_px(24).max(measured.cx);
    let height = ui_px(26).max(measured.cy);
    let field = bars
        .members(&group)
        .iter()
        .any(|btn| !btn.borrow().field.is_null());
    let mut band = tagREBARBANDINFOW {
        cbSize: size_of::<tagREBARBANDINFOW>() as u32,
        fMask: 16 | 1 | 32 | 64 | 512 | 256 | 2,
        fStyle: 128 | 512 | u32::from(first),
        clrFore: ui_colors().text,
        clrBack: ui_colors().chrome,
        hwndChild: h,
        cxMinChild: if field {
            width
        } else {
            width.min(2 * (bars.px.get() + ui_px(8)))
        } as u32,
        cyMinChild: height as u32,
        cx: (width + ui_px(13)) as u32,
        wID: number as u32,
        cxIdeal: width as u32,
        ..Default::default()
    };
    let added = SendMessageW(bars.rebar.get(), 1024 + 10, u64::MAX, &raw mut band as i64);
    if !current() {
        return;
    }
    if added == 0 {
        return;
    }
    pending.installed = true;
    slot.replace(group.clone());
    bars.ng.set(number + 1);
    align_fields(&bars, &group);
    if generation == bars.generation.get() {
        theme_control(h);
    }
}

const SELECTOR_LIMIT: usize = 1000;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Selector {
    Floor,
    Layer,
    View,
}

#[derive(Default)]
struct SelectorRows {
    names: Vec<Box<[u16]>>,
    selected: i32,
}

impl SelectorRows {
    fn push(&mut self, title: &[u16]) {
        let mut row = wide_content(title).to_vec();
        row.push(0);
        self.names.push(row.into_boxed_slice());
    }

    fn from_plan(plan: PlanRef<'_>, kind: Selector, floor: i32) -> Self {
        let levels = kind == Selector::Floor;
        let list = plan.field(if levels { c"levels" } else { c"layerSets" });
        let mut rows = Self {
            names: Vec::new(),
            selected: if levels { floor } else { -1 },
        };
        for (index, item) in list.children().take(SELECTOR_LIMIT).enumerate() {
            let mut title = [0; 640];
            let name = item.text(c"name");
            let bytes = name.to_bytes();
            if !levels && plan.is(c"activeLayerSet", item.id()) {
                rows.selected = index as i32;
            }
            if !levels && !bytes[bytes.len().saturating_sub(4)..].eq_ignore_ascii_case(b"view") {
                write_suffixed_label(&mut title, name, " View");
            } else {
                write_wide(&mut title, name);
            }
            rows.push(&title);
        }
        rows
    }
}

/// The controls are recreated together. Keep no reference to a button or
/// editor row across a window message. A new generation invalidates even
/// a matching handle if Windows has recycled its value.
struct SelectorControl<'a> {
    bars: &'a Toolbars,
    generation: u64,
    index: usize,
    field: *mut c_void,
}

impl SelectorControl<'_> {
    fn current(&self) -> bool {
        self.bars.generation.get() == self.generation
            && self
                .bars
                .buttons
                .get(self.index)
                .is_some_and(|slot| slot.borrow().field == self.field)
            && self.index < self.bars.n.get().max(0) as usize
    }

    /// # Safety
    /// Send only combo box messages with valid parameters. Text pointers
    /// must remain valid until the synchronous send returns.
    unsafe fn send(&self, msg: u32, wp: u64, lp: i64) -> Option<i32> {
        if !self.current() {
            return None;
        }
        let result = unsafe { SendMessageW(self.field, msg, wp, lp) };
        self.current().then_some(result as i32)
    }

    unsafe fn tab_rows(&self) -> Option<SelectorRows> {
        let tab = app().tab.get();
        let mut rows = SelectorRows {
            names: Vec::new(),
            selected: -1,
        };
        if tab.is_null() {
            return Some(rows);
        }
        let valid = || self.current() && tab == app().tab.get();
        // SAFETY: these two tab queries take no parameter pointers.
        let count = unsafe { SendMessageW(tab, 4864 + 4, 0, 0) }.clamp(0, SELECTOR_LIMIT as i64);
        if !valid() {
            return None;
        }
        rows.selected = unsafe { SendMessageW(tab, 4864 + 11, 0, 0) } as i32;
        if !valid() {
            return None;
        }
        for i in 0..count {
            let mut title = [0; 640];
            let mut item = tagTCITEMW {
                mask: 1,
                pszText: title.as_mut_ptr(),
                cchTextMax: title.len() as i32,
                ..Default::default()
            };
            // SAFETY: the stack record and its bounded text buffer outlive this send.
            unsafe {
                SendMessageW(tab, 4864 + 60, i as u64, (&raw mut item) as i64);
            }
            if !valid() {
                return None;
            }
            rows.push(&title);
        }
        Some(rows)
    }

    /// The previous text was inserted by this control. Compare the owned
    /// rows instead of asking a combo box to write a string of unknown size.
    unsafe fn apply(&self, rows: SelectorRows) -> Option<()> {
        let count = usize::try_from(unsafe { self.send(326, 0, 0)? }).ok()?;
        let previous = self.bars.selectors.borrow_mut().remove(&self.index);
        let previous = previous.filter(|prior| prior.names.len() == count);
        let n = rows.names.len();
        for i in (n..count).rev() {
            if unsafe { self.send(324, i as u64, 0)? } < 0 {
                return None;
            }
        }
        for (i, label) in rows.names.iter().enumerate() {
            if i < count {
                if previous
                    .as_ref()
                    .is_some_and(|prior| prior.names[i] == *label)
                {
                    continue;
                }
                if unsafe { self.send(324, i as u64, 0)? } < 0 {
                    return None;
                }
            }
            // SAFETY: label owns terminated storage throughout CB_INSERTSTRING.
            if unsafe { self.send(330, i as u64, label.as_ptr() as i64)? } < 0 {
                return None;
            }
        }
        if rows.selected != unsafe { self.send(327, 0, 0)? } {
            unsafe {
                self.send(334, rows.selected as u64, 0)?;
            }
        }
        // SAFETY: the last send revalidated the toolbar generation.
        unsafe {
            EnableWindow(self.field, i32::from(n != 0));
        }
        if self.current() {
            self.bars.selectors.borrow_mut().insert(self.index, rows);
        }
        Some(())
    }
}

unsafe fn update_selector(bars: &Toolbars, index: usize, button: ToolButton) {
    if button.field.is_null() || button.field == bars.search.get() {
        return;
    }
    let Some(key) = button.control.as_deref() else {
        return;
    };
    let kind = match key.to_bytes() {
        b"viewTab" => Selector::View,
        b"floor" => Selector::Floor,
        _ => Selector::Layer,
    };
    let control = SelectorControl {
        bars,
        index,
        field: button.field,
        generation: bars.generation.get(),
    };
    if unsafe { control.send(343, 0, 0) } != Some(0) {
        return;
    }
    let rows = if kind == Selector::View {
        let Some(rows) = (unsafe { control.tab_rows() }) else {
            return;
        };
        rows
    } else {
        // SAFETY: no message is sent while these plan fields are borrowed.
        SelectorRows::from_plan(
            unsafe { PlanRef::from_raw(plan()) },
            kind,
            app().level.get(),
        )
    };
    unsafe {
        control.apply(rows);
    }
}

unsafe fn clear_bands() {
    let bars = BARS.with(Rc::clone);
    bars.invalidate_selectors();
    let generation = bars.generation.get();
    let current = || generation == bars.generation.get();
    let editing = EDITING.with(Rc::clone);
    let rebar = bars.rebar.get();
    if !rebar.is_null() {
        let count = SendMessageW(rebar, 1024 + 12, 0, 0);
        for i in (0..count).rev() {
            if !current() {
                return;
            }
            SendMessageW(rebar, 1024 + 2, i as u64, 0);
        }
        for slot in bars.groups.iter().take(bars.ng.get() as usize) {
            if !current() {
                return;
            }
            let h = slot.borrow().h;
            if !h.is_null() {
                DestroyWindow(h);
            }
        }
    }
    if !current() {
        return;
    }
    if !editing.bar.get().is_null() {
        SendMessageW(editing.bar.get(), 1024 + 48, 0, 0);
    }
    if !current() {
        return;
    }
    // Release button text only after its native toolbar has gone.
    for slot in &bars.buttons {
        slot.take();
    }
    for slot in &bars.groups {
        slot.take();
    }
    bars.icons.take();
    bars.ng.set(0);
    bars.n.set(0);
    bars.holding.set(0);
    bars.results.replace(Rc::default());
    bars.highlight.set(0);
    bars.search.set(null_mut());
    bars.query.set([0; 256]);
}

unsafe fn build_bands() {
    let bars = BARS.with(Rc::clone);
    let previous = bars.generation.get();
    clear_bands();
    let generation = bars.generation.get();
    if generation != previous.wrapping_add(1) || bars.rebar.get().is_null() {
        return;
    }
    let prefs = PlanRef::from_raw(app().prefs.get());
    let library = PlanRef::from_raw(scene_library().data);
    let layout = ToolbarLayout::current(library, prefs);
    let hidden = prefs.field(c"toolbarsHidden");
    let rows: Vec<Vec<_>> = layout
        .order(prefs)
        .into_iter()
        .map(|row| {
            row.into_iter()
                .filter(|s| !hidden_bar(hidden, s.id()))
                .filter_map(PlanRef::duplicate)
                .collect()
        })
        .collect();
    bars.px.set(96.min(ui_px(button_size(prefs))));
    bars.dark.set(ui_colors().dark);
    bars.dropdown.set(prefs.is(c"toolbarMode", c"dropdown"));
    let stamp = toolbar_stamp();
    // Rendering the icon sheet may process messages and replace the bar.
    let icons = unsafe { icon_data(bars.px.get(), bars.dark.get()) }
        .and_then(|sheet| sheet.control_images());
    if generation != bars.generation.get() {
        return;
    }
    bars.icons.replace(icons);
    SendMessageW(bars.rebar.get(), 1024 + 19, 0, ui_colors().chrome as i64);
    if generation != bars.generation.get() {
        return;
    }
    SendMessageW(bars.rebar.get(), 1024 + 21, 0, ui_colors().text as i64);
    for row in rows {
        let first = bars.ng.get();
        for spec in row {
            if generation != bars.generation.get() {
                return;
            }
            add_section(spec.view(), bars.ng.get() == first && first > 0);
        }
    }
    if generation != bars.generation.get() {
        return;
    }
    bars.stamp.set(stamp);
    theme_apply(bars.parent.get());
}

#[no_mangle]
pub unsafe extern "C" fn tools_init() {
    let bars = BARS.with(Rc::clone);
    if !editor_available() || bars.changing.get() {
        return;
    }
    let _changing = TemporaryCell::new(&bars.changing, true);
    bars.cancel_init.set(false);
    dispose_controls(&bars);
    if bars.cancel_init.get() {
        return;
    }
    let _busy = TemporaryCell::new(&bars.busy, true);
    bars.parent.set(CreateWindowExW(
        65536u32,
        wide_ptr!("STATIC"),
        wide_ptr!(""),
        ((1073741824 | 67108864) | 33554432) as u32,
        0,
        0,
        1,
        1,
        app().main.get(),
        null_mut::<c_void>(),
        app().instance.get(),
        null_mut::<c_void>(),
    ));
    if bars.parent.get().is_null()
        || bars.cancel_init.get()
        || SetWindowSubclass(bars.parent.get(), toolbar_proc, 1, 0) == 0
    {
        dispose_controls(&bars);
        return;
    }
    bars.rebar.set(CreateWindowExW(
        0u32,
        wide_ptr!("ReBarWindow32"),
        wide_ptr!(""),
        ((((((((1073741824 | 268435456) | 67108864) | 33554432) | 512) | 1024) | 8) | 4) | 64)
            as u32,
        0,
        0,
        1,
        1,
        bars.parent.get(),
        null_mut::<c_void>(),
        app().instance.get(),
        null_mut::<c_void>(),
    ));
    if bars.rebar.get().is_null()
        || bars.cancel_init.get()
        || SetWindowSubclass(bars.rebar.get(), toolbar_proc, 1, 0) == 0
    {
        dispose_controls(&bars);
        return;
    }
    init_edit_bar();
    if bars.cancel_init.get() {
        dispose_controls(&bars);
    }
}

#[no_mangle]
pub unsafe extern "C" fn tools_dispose() {
    let bars = BARS.with(Rc::clone);
    if !editor_available() {
        return;
    }
    if bars.changing.get() {
        bars.cancel_init.set(true);
        return;
    }
    let _changing = TemporaryCell::new(&bars.changing, true);
    dispose_controls(&bars);
}

unsafe fn dispose_controls(bars: &Toolbars) {
    bars.busy.set(true);
    edit_toolbar_reset();
    clear_bands();
    ICONS.with_borrow_mut(|cache| cache.0.clear());
    if !bars.parent.get().is_null() {
        DestroyWindow(bars.parent.get());
    }
    bars.reset();
}

#[no_mangle]
pub unsafe extern "C" fn tools_refresh() {
    if !on_editor_thread() {
        return;
    }
    let bars = BARS.with(Rc::clone);
    if bars.rebar.get().is_null() || bars.busy.get() {
        return;
    }
    if toolbar_stamp() != bars.stamp.get() {
        PostMessageW(app().main.get(), (32768 + 80) as u32, 0u64, 0i64);
        return;
    }
    bars.busy.set(true);
    let generation = bars.generation.get();
    for (index, slot) in bars
        .buttons
        .iter()
        .take(bars.n.get().max(0) as usize)
        .enumerate()
    {
        let button = slot.borrow().clone();
        if button.field.is_null() {
            update_button(&bars, index, button);
        } else {
            update_selector(&bars, index, button);
        }
        if generation != bars.generation.get() {
            return;
        }
    }
    edit_refresh(&bars);
    if generation != bars.generation.get() {
        return;
    }
    bars.busy.set(false);
}

#[no_mangle]
pub unsafe extern "C" fn tools_arrange(width: i32) -> i32 {
    if !on_editor_thread() {
        return 0;
    }
    let bars = BARS.with(Rc::clone);
    let parent = bars.parent.get();
    let rebar = bars.rebar.get();
    if rebar.is_null() || bars.busy.get() {
        return bars.height.get();
    }
    {
        let _busy = TemporaryCell::new(&bars.busy, true);
        let width = width.max(1);
        bars.width.set(width);
        let mut generation = bars.generation.get();
        let current = |id| {
            bars.generation.get() == id && bars.parent.get() == parent && bars.rebar.get() == rebar
        };
        for window in [parent, rebar] {
            MoveWindow(window, 0, 0, width, bars.height.get().max(1), 0);
            if !current(generation) {
                return bars.height.get();
            }
        }
        if bars.stamp.get() != toolbar_stamp() {
            generation = generation.wrapping_add(1);
            build_bands();
            if !current(generation) {
                return bars.height.get();
            }
        }
        let h = SendMessageW(rebar, 1024 + 27, 0, 0) as i32;
        if !current(generation) {
            return bars.height.get();
        }
        let show = PlanRef::from_raw(app().prefs.get()).option(c"showToolbars", true);
        let height = if bars.ng.get() != 0 && show {
            ui_px(26).max(h).saturating_add(ui_px(2))
        } else {
            0
        };
        bars.height.set(height);
        for window in [parent, rebar] {
            MoveWindow(window, 0, 0, width, height, 1);
            if !current(generation) {
                return bars.height.get();
            }
        }
        ShowWindow(parent, if height != 0 { 8 } else { 0 });
        if !current(generation) {
            return bars.height.get();
        }
        for i in 0..bars.ng.get() {
            if let Some(group) = bars.group(i as usize) {
                align_fields(&bars, &group);
            }
            if !current(generation) {
                return bars.height.get();
            }
        }
    }
    tools_refresh();
    bars.height.get()
}

#[cfg(test)]
mod search_tests {
    use super::*;
    #[test]
    fn selectors_keep_owned_titles_and_find_the_active_layer() {
        let plan = json::Owned::from_bytes(
            br#"{"activeLayerSet":"b",
            "layerSets":[{"id":"a","name":"HVAC"},{"id":"b","name":"Front VIEW"}],
            "levels":[{"name":"Floor 1"}]}"#,
        )
        .unwrap();
        let layers = SelectorRows::from_plan(plan.view(), Selector::Layer, 0);
        let floor = SelectorRows::from_plan(plan.view(), Selector::Floor, 0);
        std::mem::drop(plan);
        assert_eq!(layers.selected, 1);
        assert_eq!(floor.selected, 0);
        let name = |row: &[u16]| String::from_utf16(wide_content(row)).unwrap();
        assert_eq!(name(&layers.names[0]), "HVAC View");
        assert_eq!(name(&layers.names[1]), "Front VIEW");
        assert_eq!(name(&floor.names[0]), "Floor 1");
        assert_eq!(layers.names[0].last(), Some(&0));
    }

    #[test]
    fn rebuilt_toolbars_invalidate_cached_labels_even_if_a_handle_is_reused() {
        let bars = Toolbars::default();
        let field = std::ptr::dangling_mut();
        bars.n.set(1);
        bars.buttons[0].replace(ToolButton {
            field,
            ..Default::default()
        });
        bars.selectors
            .borrow_mut()
            .insert(0, SelectorRows::default());
        let control = SelectorControl {
            bars: &bars,
            index: 0,
            field,
            generation: bars.generation.get(),
        };
        assert!(control.current());
        bars.invalidate_selectors();
        assert!(!control.current());
        assert!(bars.selectors.borrow().is_empty());
    }

    #[test]
    fn unicode_spaces_and_max_length() {
        let text: Vec<_> = "\t wall\u{2003}clock\u{a0}".encode_utf16().collect();
        let query = ToolQuery::parse(&text).unwrap();
        assert_eq!(query.words.len(), 2);
        assert!(ToolQuery::parse(&[32; 10]).is_none());
        assert!(ToolQuery::parse(&[65; 255]).is_some());
        assert!(ToolQuery::parse(&[65; 256]).is_none());
    }
    #[test]
    fn rank_exact_prefix_and_hint_and_remove_duplicates() {
        let src = br#"[
            {"search":"Light","id":"l","hint":"wall"},
            {"search":"Wall tool","id":"a"},
            {"search":"Wall","id":"b"},
            {"search":"WALL","id":"c"},
            {"search":"Build Wall","id":"d"},
            {"search":"Drywall","id":"e"}
        ]"#;
        // SAFETY: all borrowed names belong to this private test array.
        unsafe {
            let tree = parse(src.as_ptr().cast_mut().cast(), src.len());
            let text: Vec<_> = " wall ".encode_utf16().collect();
            let matched = |n| {
                matching_actions(
                    ToolQuery::parse(&text).unwrap(),
                    PlanRef::from_raw(tree),
                    n,
                    |_| true,
                )
            };
            assert_eq!(matched(10), [2, 1, 4, 5, 0]);
            assert_eq!(matched(2), [2, 1]);
            crate::drop(tree);
        }
    }
}

#[cfg(test)]
mod search_lifetime_tests {
    use super::*;

    #[test]
    fn clearing_the_search_cannot_release_an_in_flight_command() {
        let library=json::Owned::from_bytes(br#"{"actions":[{"id":"door","search":"Door","hint":"Place","path":"Tools","keys":["Insert"]}]}"#).unwrap();
        let keys = ShortcutMap::new(library.view(), PlanRef::empty(), PLAN_VIEW);
        let bars = Toolbars::default();
        bars.results.replace(tool_results(&[68, 111], keys));
        let pinned = bars.results.borrow().clone();
        bars.results.replace(Rc::default());
        std::mem::drop(library);
        assert_eq!(pinned.len(), 1);
        assert_eq!(pinned[0].id.as_c_str(), c"door");
        assert_eq!(pinned[0].key.as_c_str(), c"Ins");
        assert_eq!(pinned[0].hint.as_c_str(), c"Place");
        assert!(bars.results.borrow().is_empty());
    }

    #[test]
    fn old_search_cannot_target_a_reused_handle_or_changed_results() {
        let bars = Toolbars::default();
        assert!(SearchControl::get(&bars).is_none());
        bars.rebar.set(std::ptr::dangling_mut());
        bars.search.set(std::ptr::dangling_mut());
        let search = SearchControl::get(&bars).unwrap();
        let old = search.results();
        assert!(search.matches(&old));
        bars.results.replace(Rc::default());
        assert!(search.current());
        assert!(!search.matches(&old));
        let new = search.results();
        bars.generation.set(1);
        assert!(!search.matches(&new));
        assert!(!search.current());
        assert!(SearchControl::get(&bars).unwrap().matches(&new));
    }

    #[test]
    fn arrows_wrap_only_in_nonempty_results() {
        assert_eq!(matching_index(0, true, 0), None);
        assert_eq!(matching_index(0, false, 14), Some(13));
        assert_eq!(matching_index(13, true, 14), Some(0));
        assert_eq!(matching_index(i32::MAX, true, 1), Some(0));
        assert_eq!(query_text(&[65, 66, 0, 67]), &[65, 66]);
        assert_eq!(query_text(&[65; 256]).len(), 256);
    }
}

#[cfg(test)]
mod toolbar_layout_tests {
    use super::*;

    fn tools() -> json::Owned {
        json::Owned::from_bytes(
            br#"{"toolbars":{"layouts":{"default-plan":[
          [{"id":"first"},{"id":"right","right":true},{"id":"left"}],
          [{"id":"other"},{"id":"last","right":true}]]}}}"#,
        )
        .unwrap()
    }

    #[test]
    fn saved_order_honors_sections_once_and_keeps_right_alignment() {
        let lib = tools();
        let prefs=json::Owned::from_bytes(br#"{"toolbarArrangement":{"default|plan":[["right","other","other","bad"],null,["last","left"]]}}"#).unwrap();
        let layout = ToolbarLayout::new(lib.view(), c"default", c"plan");
        let rows = layout.order(prefs.view());
        assert_eq!(rows.len(), 2);
        assert_eq!(
            rows[0].iter().map(|s| s.id()).collect::<Vec<_>>(),
            [c"other", c"first", c"right"]
        );
        assert_eq!(
            rows[1].iter().map(|s| s.id()).collect::<Vec<_>>(),
            [c"left", c"last"]
        );
    }

    #[test]
    fn restoring_hidden_bars_keeps_whole_rows_and_honors_previous_positions() {
        let lib = tools();
        let layout = ToolbarLayout::new(lib.view(), c"default", c"plan");
        let mut prefs = json::Owned::empty_object();
        for key in [c"first", c"other", c"last"] {
            toggle_bar(prefs.edit(), key)
        }
        let order = layout.saved_positions(
            prefs.view(),
            vec![vec![c"left".to_owned(), c"right".to_owned()]],
        );
        let expected =
            json::Owned::from_bytes(br#"[["first","left","right"],["other","last"]]"#).unwrap();
        assert_eq!(order.view().stamp(0), expected.view().stamp(0));
        toggle_bar(prefs.edit(), c"last");
        assert!(!hidden_bar(prefs.view().field(c"toolbarsHidden"), c"last"));
    }

    #[test]
    fn native_key_limit_is_in_bytes_and_a_button_outlives_its_catalog() {
        let key = layout_key(&CString::new([b'x'; 70]).unwrap(), b'|', c"plan");
        assert_eq!(key.to_bytes(), &[b'x'; 63]);
        let button = {
            let library=json::Owned::from_bytes(br#"{"toolbars":{"families":[{"family":"family.wall","children":["wall","interior-wall"]}]}}"#).unwrap();
            let spec = json::Owned::from_bytes(br#"{"family":"family.wall"}"#).unwrap();
            button_data(
                library.view(),
                PlanRef::empty(),
                spec.view(),
                INTERIOR,
                PLAN_VIEW,
            )
            .unwrap()
        };
        assert_eq!(button.key.as_deref(), Some(c"interior-wall"));
        assert_eq!(button.family_view().text(c"family"), c"family.wall");
        assert_eq!(button.cmd, INTERIOR);
        assert!(button.native_label.is_some());
    }

    #[test]
    fn command_numbers_cannot_reactivate_a_button_from_a_closed_toolbar() {
        let bars = Toolbars::default();
        let button = ToolButton {
            code: 8700,
            bar: std::ptr::dangling_mut(),
            ..Default::default()
        };
        bars.buttons[0].replace(button.clone());
        bars.n.set(1);
        assert!(button.current(&bars));
        assert!(bars.button(i32::MIN).is_none() && bars.button(8701).is_none());
        bars.invalidate_selectors();
        bars.buttons[0].borrow_mut().generation = bars.generation.get();
        assert!(bars.button(8700).is_some());
        assert!(!button.current(&bars));
    }
}
