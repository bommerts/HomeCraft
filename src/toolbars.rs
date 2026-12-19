use crate::*;
use std::{
    cell::{Cell, RefCell},
    ffi::CString,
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

unsafe fn search_name(a: *mut Json) -> *mut i8 {
    search_label(PlanRef::from_raw(a)).as_ptr().cast_mut()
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

unsafe fn toolbar_base(config: *mut i8, view: *mut i8) -> *mut Json {
    let mut key: [i8; 64] = [0; 64];
    snprintf(
        &raw mut key as *mut i8,
        size_of::<[i8; 64]>(),
        c"%s-%s".as_ptr().cast_mut(),
        config,
        view,
    );
    return get(
        get(toolbars(), c"layouts".as_ptr().cast_mut()),
        &raw mut key as *mut i8,
    );
}

unsafe fn section_of(base: *mut Json, key: *mut i8) -> *mut Json {
    {
        let mut i: i32 = 0;
        while i < count(base) {
            {
                let tb: *mut Json = find_id(at(base, i), key);
                if !tb.is_null() {
                    return tb;
                }
            }
            i += 1;
        }
    }
    return null_mut::<Json>();
}

unsafe fn includes_name(a: *mut Json, key: *mut i8) -> bool {
    {
        let mut i: i32 = 0;
        while i < count(a) {
            if strcmp(str(at(a, i)), key) == 0 {
                return true;
            }
            i += 1;
        }
    }
    return false;
}

unsafe fn ordered_row(rows: *mut Json, index: i32) -> *mut Json {
    while count(rows) <= index {
        push(rows, node(ARRAY));
    }
    return at(rows, index);
}

unsafe fn append_bar(rows: *mut Json, i: i32, used: *mut Json, entry: *mut Json) {
    let key: *mut i8 = id(entry);
    if (*key) == 0 || !get(used, key).is_null() {
        return;
    }
    setbool(used, key, true);
    push(ordered_row(rows, i), string_value(key));
}

#[no_mangle]
pub unsafe extern "C" fn toolbar_order(
    config: *mut i8,
    view: *mut i8,
    prefs: *mut Json,
) -> *mut Json {
    let mut key: [i8; 64] = [0; 64];
    snprintf(
        &raw mut key as *mut i8,
        size_of::<[i8; 64]>(),
        c"%s|%s".as_ptr().cast_mut(),
        config,
        view,
    );
    let base: *mut Json = toolbar_base(config, view);
    let saved: *mut Json = get(
        get(prefs, c"toolbarArrangement".as_ptr().cast_mut()),
        &raw mut key as *mut i8,
    );
    let rows: *mut Json = node(ARRAY);
    let used: *mut Json = node(OBJECT);
    if !saved.is_null() && (*saved).kind == ARRAY && count(saved) <= 48 {
        {
            let mut i: i32 = 0;
            'cycle1: while i < count(saved) {
                {
                    let row: *mut Json = at(saved, i);
                    if row.is_null() || (*row).kind != ARRAY {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    {
                        let mut j: i32 = 0;
                        while j < count(row) {
                            append_bar(rows, i, used, section_of(base, str(at(row, j))));
                            j += 1;
                        }
                    }
                }
                i += 1;
            }
        }
    }
    {
        let mut i: i32 = 0;
        while i < count(base) {
            {
                let row: *mut Json = at(base, i);
                {
                    let mut j: i32 = 0;
                    while j < count(row) {
                        append_bar(rows, i, used, at(row, j));
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    let result: *mut Json = node(ARRAY);
    {
        let mut i: i32 = 0;
        'cycle5: while i < count(rows) {
            {
                let row: *mut Json = at(rows, i);
                if count(row) == 0 {
                    {
                        i += 1;
                        continue 'cycle5;
                    }
                }
                let out: *mut Json = push(result, node(ARRAY));
                {
                    let mut right: i32 = 0;
                    while right < 2 {
                        {
                            let mut j: i32 = 0;
                            while j < count(row) {
                                {
                                    let entry: *mut Json = section_of(base, str(at(row, j)));
                                    if (flag(entry, c"right".as_ptr().cast_mut()) as i32) == right {
                                        push(out, string_value(id(entry)));
                                    }
                                }
                                j += 1;
                            }
                        }
                        right += 1;
                    }
                }
            }
            i += 1;
        }
    }
    drop(used);
    drop(rows);
    return result;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct ToolButton {
    pub bar: *mut c_void,
    pub field: *mut c_void,
    pub code: i32,
    pub cmd: i32,
    pub index: i32,
    pub family: *mut Json,
    pub key: *mut i8,
    pub control: *mut i8,
    pub label: [u16; 512],
}
impl Default for ToolButton {
    fn default() -> Self {
        Self {
            bar: Default::default(),
            field: Default::default(),
            code: Default::default(),
            cmd: Default::default(),
            index: Default::default(),
            family: Default::default(),
            key: Default::default(),
            control: Default::default(),
            label: [Default::default(); 512],
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct ToolGroup {
    pub h: *mut c_void,
    pub spec: *mut Json,
    pub first: i32,
    pub count: i32,
}
struct Toolbars {
    generation: Cell<u64>,
    selectors: RefCell<std::collections::HashMap<usize, SelectorRows>>,
    groups: Box<[Cell<ToolGroup>]>,
    buttons: Box<[Cell<ToolButton>]>,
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
    icons: Cell<*mut c_void>,
    query: Cell<[u16; 256]>,
}
impl Default for Toolbars {
    fn default() -> Self {
        Self {
            generation: Cell::new(0),
            selectors: RefCell::default(),
            groups: vec![Cell::default(); 48].into_boxed_slice(),
            buttons: vec![Cell::default(); 160].into_boxed_slice(),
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
            icons: Cell::new(Default::default()),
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
        self.icons.set(Default::default());
        self.query.set([Default::default(); 256]);
    }
}
thread_local! {
    static BARS: Rc<Toolbars> = Rc::default();
}

unsafe fn config_id() -> *mut i8 {
    let value: *mut i8 = text(app().prefs.get(), c"toolbarConfig".as_ptr().cast_mut());
    return if strcmp(value, c"terrain".as_ptr().cast_mut()) == 0
        || strcmp(value, c"extended".as_ptr().cast_mut()) == 0
    {
        value
    } else {
        c"default".as_ptr().cast_mut()
    };
}

fn view_id() -> *mut i8 {
    if !workspace_active().is_null() {
        return if workspace_active() == workspace_find(SHEETS) {
            c"layout".as_ptr().cast_mut()
        } else {
            c"materials-list".as_ptr().cast_mut()
        };
    }
    return if app().view.get() == PLAN_VIEW {
        c"plan".as_ptr().cast_mut()
    } else {
        c"3d".as_ptr().cast_mut()
    };
}

unsafe fn arrangement_key(key: *mut i8) {
    snprintf(
        key,
        64usize,
        c"%s|%s".as_ptr().cast_mut(),
        config_id(),
        view_id(),
    );
}

unsafe fn pixel_size() -> i32 {
    return clamp(
        round(number(
            app().prefs.get(),
            c"toolbarButtonSize".as_ptr().cast_mut(),
            20.0f64,
        )),
        16.0f64,
        40.0f64,
    ) as i32;
}

unsafe fn toolbar_stamp() -> u64 {
    let mut key: [i8; 64] = [0; 64];
    arrangement_key(&raw mut key as *mut i8);
    let mut stamp: u64 = json_stamp(
        0u64,
        get(app().prefs.get(), c"toolbarsHidden".as_ptr().cast_mut()),
    );
    stamp = json_stamp(
        stamp,
        get(
            get(app().prefs.get(), c"toolbarArrangement".as_ptr().cast_mut()),
            &raw mut key as *mut i8,
        ),
    );
    stamp = json_stamp(
        stamp,
        get(app().prefs.get(), c"toolbarMode".as_ptr().cast_mut()),
    );
    stamp = json_stamp(
        stamp,
        get(app().prefs.get(), c"toolbarButtonSize".as_ptr().cast_mut()),
    );
    {
        let mut s: *mut i8 = &raw mut key as *mut i8;
        while (*s) != 0 {
            stamp = stamp * 31u64 + ((*s as u8) as u64);
            s = s.add(1);
        }
    }
    return (stamp * 2u64 + (ui_colors().dark as u64)) * 1024u64 + (ui_dpi() as u64);
}

unsafe fn find_family(name: *mut i8) -> *mut Json {
    let families: *mut Json = get(toolbars(), c"families".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(families) {
            if is(at(families, i), c"family".as_ptr().cast_mut(), name) {
                return at(families, i);
            }
            i += 1;
        }
    }
    return null_mut::<Json>();
}

unsafe fn ui_command(key: *mut i8) -> i32 {
    if strcmp(key, c"interior.library".as_ptr().cast_mut()) == 0 {
        return DOCK_FIRST + P_BROWSER;
    }
    if strcmp(key, c"cameras.panel".as_ptr().cast_mut()) == 0 {
        return DOCK_FIRST + P_PROJECT;
    }
    return command_id(key);
}

unsafe fn face(f: *mut Json) -> *mut i8 {
    let a: *mut Json = get(f, c"children".as_ptr().cast_mut());
    let active: i32 = if app().variant.get() != 0 {
        app().variant.get()
    } else {
        app().tool.get()
    };
    {
        let mut i: i32 = 0;
        while i < count(a) {
            {
                let key: *mut i8 = str(at(a, i));
                if active != SELECT_TOOL && active == command_id(key) && active != 0 {
                    return key;
                }
            }
            i += 1;
        }
    }
    let last: *mut i8 = text(
        get(app().prefs.get(), c"lastChildTools".as_ptr().cast_mut()),
        text(f, c"family".as_ptr().cast_mut()),
    );
    {
        let mut i: i32 = 0;
        while i < count(a) {
            if strcmp(str(at(a, i)), last) == 0 {
                return str(at(a, i));
            }
            i += 1;
        }
    }
    return str(at(a, 0));
}

unsafe fn icon_number(key: *mut i8) -> i32 {
    return number(
        get(scene_library().data, c"icons".as_ptr().cast_mut()),
        key,
        -2i32 as f64,
    ) as i32;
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

pub(crate) unsafe fn action_surface(key: *mut i8, px: i32, dark: bool) -> Option<MemorySurface> {
    let index = usize::try_from(icon_number(key)).ok()?;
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
    unsafe { action_surface(key, px, dark) }
        .map_or(null_mut(), |surface| surface.finish().into_raw().0)
}

/// # Safety
/// The destination must be a valid drawing DC on this thread. The key must
/// remain readable while the action is looked up.
#[no_mangle]
pub unsafe extern "C" fn draw_action_icon(dc: *mut c_void, x: i32, y: i32, key: *mut i8) {
    let px = ui_px(16).min(96);
    if let Some(surface) = action_surface(key, px, ui_colors().dark) {
        AlphaBlend(
            dc,
            x,
            y,
            px,
            px,
            surface.dc(),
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

unsafe fn make_icons(px: i32, dark: bool) -> *mut c_void {
    let Some(set) = icon_data(px, dark) else {
        return null_mut();
    };
    let Some(surface) = MemorySurface::dib(px, -px) else {
        return null_mut();
    };
    let mut image = surface.finish();
    let list = ImageList_Create(px, px, 32, set.count, 8);
    if list.is_null() {
        return null_mut();
    }
    for (index, tile) in set.tiles().enumerate() {
        // ImageList_Add copies synchronously. Flush before editing the bitmap
        // again and end the slice borrow before handing it to the control.
        let Some(pixels) = image.pixels_mut() else {
            ImageList_Destroy(list);
            return null_mut();
        };
        pixels.copy_from_slice(tile);
        if ImageList_Add(list, image.handle(), null_mut()) != index as i32 {
            ImageList_Destroy(list);
            return null_mut();
        }
    }
    list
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
#[no_mangle]
pub unsafe extern "C" fn toolbar_sizes() -> *mut Json {
    let items: *mut Json = node(ARRAY);
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[i32; 6]>() / size_of::<i32>()) as i32)) {
            {
                let mut value: [i8; 16] = [0; 16];
                let mut label: [i8; 32] = [0; 32];
                snprintf(
                    &raw mut value as *mut i8,
                    size_of::<[i8; 16]>(),
                    c"%d".as_ptr().cast_mut(),
                    SIZES[i as usize],
                );
                snprintf(
                    &raw mut label as *mut i8,
                    size_of::<[i8; 32]>(),
                    c"%d px".as_ptr().cast_mut(),
                    SIZES[i as usize],
                );
                setstr(
                    list_row(items, &raw mut label as *mut i8, null_mut::<i8>()),
                    c"id".as_ptr().cast_mut(),
                    &raw mut value as *mut i8,
                );
            }
            i += 1;
        }
    }
    return items;
}

unsafe fn append_setting(m: *mut c_void, code: i32, label: *mut u16, active: bool) {
    AppendMenuW(
        m,
        (0 | (if (active as i32) != 0 { 8 } else { 0 })) as u32,
        code as u64,
        label,
    );
}

unsafe fn section_at(mut index: i32) -> *mut Json {
    let base: *mut Json = toolbar_base(config_id(), view_id());
    {
        let mut i: i32 = 0;
        while i < count(base) {
            {
                let row: *mut Json = at(base, i);
                if index < count(row) {
                    return at(row, index);
                }
                index -= count(row);
            }
            i += 1;
        }
    }
    return null_mut::<Json>();
}

#[no_mangle]
pub unsafe extern "C" fn tools_menu(m: *mut c_void) {
    while GetMenuItemCount(m) > 0 {
        DeleteMenu(m, 0u32, 1024u32);
    }
    let configs: *mut Json = get(toolbars(), c"configs".as_ptr().cast_mut());
    let hidden: *mut Json = get(app().prefs.get(), c"toolbarsHidden".as_ptr().cast_mut());
    let mut label: [u16; 256] = [0; 256];
    {
        let mut i: i32 = 0;
        while i < count(configs) {
            {
                let c: *mut Json = at(configs, i);
                write_wide(&mut label, PlanRef::from_raw(c).text(c"label"));
                append_setting(
                    m,
                    BAR_CONFIG + i,
                    &raw mut label as *mut u16,
                    strcmp(id(c), config_id()) == 0,
                );
            }
            i += 1;
        }
    }
    AppendMenuW(m, 2048u32, 0u64, null_mut::<u16>());
    let dropdown: bool = is(
        app().prefs.get(),
        c"toolbarMode".as_ptr().cast_mut(),
        c"dropdown".as_ptr().cast_mut(),
    );
    append_setting(m, BAR_PALETTE, wide_ptr!("Child Tool Palette"), !dropdown);
    append_setting(m, BAR_DROPDOWN, wide_ptr!("Drop Down"), dropdown);
    let size: *mut c_void = CreatePopupMenu();
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[i32; 6]>() / size_of::<i32>()) as i32)) {
            {
                swprintf(
                    &raw mut label as *mut u16,
                    (((size_of::<[u16; 256]>() / size_of::<u16>()) as i32) as usize),
                    wide_ptr!("%d px"),
                    SIZES[i as usize],
                );
                append_setting(
                    size,
                    BAR_SIZE + i,
                    &raw mut label as *mut u16,
                    SIZES[i as usize] == pixel_size(),
                );
            }
            i += 1;
        }
    }
    AppendMenuW(m, 16u32, size as u64, wide_ptr!("Button Size"));
    AppendMenuW(m, 2048u32, 0u64, null_mut::<u16>());
    {
        let mut i: i32 = 0;
        'cycle4: while i < 48 {
            {
                let tb: *mut Json = section_at(i);
                if tb.is_null() {
                    break 'cycle4;
                }
                write_wide(&mut label, PlanRef::from_raw(tb).text(c"label"));
                append_setting(
                    m,
                    BAR_TOGGLE + i,
                    &raw mut label as *mut u16,
                    !includes_name(hidden, id(tb)),
                );
            }
            i += 1;
        }
    }
    AppendMenuW(m, 2048u32, 0u64, null_mut::<u16>());
    let mut key: [i8; 64] = [0; 64];
    arrangement_key(&raw mut key as *mut i8);
    let arranged: bool = count(get(
        get(app().prefs.get(), c"toolbarArrangement".as_ptr().cast_mut()),
        &raw mut key as *mut i8,
    )) > 0;
    AppendMenuW(
        m,
        (0 | (if (arranged as i32) != 0 { 0 } else { 1 })) as u32,
        BAR_RESET as u64,
        wide_ptr!("Reset Toolbar Positions"),
    );
}

unsafe fn changed_bars() {
    SetTimer(app().main.get(), 8u64, 300u32, None);
    PostMessageW(app().main.get(), (32768 + 80) as u32, 0u64, 0i64);
}

unsafe fn save_positions() {
    let bars = BARS.with(Rc::clone);
    if bars.rebar.get().is_null() || (bars.busy.get() as i32) != 0 {
        return;
    }
    let rows: *mut Json = node(ARRAY);
    let mut row: *mut Json = null_mut::<Json>();
    let mut top: i32 = -1i32;
    {
        let mut i: i32 = 0;
        'cycle1: while i < bars.ng.get() {
            {
                let mut band: tagREBARBANDINFOW = tagREBARBANDINFOW {
                    cbSize: (size_of::<tagREBARBANDINFOW>() as u32),
                    fMask: 256u32,
                    ..Default::default()
                };
                if SendMessageW(
                    bars.rebar.get(),
                    (1024 + 28) as u32,
                    i as u64,
                    &raw mut band as i64,
                ) == 0
                    || band.wID >= 48u32
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut r: tagRECT = tagRECT::default();
                if SendMessageW(
                    bars.rebar.get(),
                    (1024 + 9) as u32,
                    i as u64,
                    &raw mut r as i64,
                ) == 0
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if row.is_null() || r.top != top {
                    row = push(rows, node(ARRAY));
                    top = r.top;
                }
                push(
                    row,
                    string_value(id(bars.groups[band.wID as usize].get().spec)),
                );
            }
            i += 1;
        }
    }
    if count(rows) != 0 {
        let old: *mut Json = toolbar_order(config_id(), view_id(), app().prefs.get());
        let hidden: *mut Json = get(app().prefs.get(), c"toolbarsHidden".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            while i < count(old) {
                {
                    let previous: *mut Json = at(old, i);
                    {
                        let mut j: i32 = 0;
                        'cycle3: while j < count(previous) {
                            {
                                let key0: *mut Json = at(previous, j);
                                if !includes_name(hidden, str(key0)) {
                                    {
                                        j += 1;
                                        continue 'cycle3;
                                    }
                                }
                                let line: *mut Json = ordered_row(rows, i);
                                let k: i32 = if j < count(line) { j } else { count(line) };
                                let name: *mut Json = push(line, copy(key0));
                                memmove(
                                    (*line).child.offset(k as isize).offset(1isize) as *mut c_void,
                                    (*line).child.offset(k as isize) as *mut c_void,
                                    (((count(line) - k - 1) as usize) * size_of::<*mut Json>()),
                                );
                                (*(*line).child.offset(k as isize)) = name;
                            }
                            j += 1;
                        }
                    }
                }
                i += 1;
            }
        }
        drop(old);
        let mut key: [i8; 64] = [0; 64];
        arrangement_key(&raw mut key as *mut i8);
        put(
            ensure(
                app().prefs.get(),
                c"toolbarArrangement".as_ptr().cast_mut(),
                OBJECT,
            ),
            &raw mut key as *mut i8,
            rows,
        );
        changed_bars();
    } else {
        drop(rows);
    }
}

unsafe fn toggle_bar(spec: *mut Json) {
    if spec.is_null() {
        return;
    }
    let a: *mut Json = ensure(
        app().prefs.get(),
        c"toolbarsHidden".as_ptr().cast_mut(),
        ARRAY,
    );
    if a.is_null() {
        return;
    }
    if includes_name(a, id(spec)) {
        {
            let mut i: i32 = count(a) - 1;
            while i >= 0 {
                if strcmp(str(at(a, i)), id(spec)) == 0 {
                    remove_at(a, i);
                }
                i -= 1;
            }
        }
    } else {
        if count(a) >= 128 {
            remove_at(a, 0);
        }
        push(a, string_value(id(spec)));
    }
}

unsafe fn run_toolbar(cmd: i32) {
    if cmd != 0 {
        PostMessageW(app().main.get(), 273u32, cmd as u64, 0i64);
    }
}

unsafe fn enabled(cmd: i32) -> bool {
    if cmd == 0 {
        return false;
    }
    let state: u32 = GetMenuState(GetMenu(app().main.get()), cmd as u32, 0u32);
    if state != (-1i32 as u32) && (state & ((1 | 2) as u32)) != 0 {
        return false;
    }
    return true;
}

unsafe fn checked(cmd: i32) -> bool {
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
    let state: u32 = GetMenuState(GetMenu(app().main.get()), cmd as u32, 0u32);
    return state != (-1i32 as u32) && (state & 8u32) != 0;
}

#[no_mangle]
pub unsafe extern "C" fn toolbar_defaults(f: *mut Json, mut child: *mut i8) {
    if child.is_null() {
        child = face(f);
    }
    if (is(
        f,
        c"family".as_ptr().cast_mut(),
        c"family.stairs".as_ptr().cast_mut(),
    ) as i32)
        != 0
        && app().tool.get() == STAIR
        && (app().stair_kind.get() == 1 || app().stair_kind.get() == 2)
    {
        run_toolbar(NEW_SHAPED_STAIR);
        return;
    }
    let key: *mut i8 = text(f, c"defaults".as_ptr().cast_mut());
    let mut cmd: i32 = command_id(key);
    if strcmp(key, c"walls".as_ptr().cast_mut()) == 0 {
        cmd = WALL_DEFAULTS;
    } else if strcmp(key, c"stairs".as_ptr().cast_mut()) == 0 {
        cmd = STAIR_DEFAULTS;
    } else if strcmp(key, c"doors".as_ptr().cast_mut()) == 0
        || strcmp(key, c"windows".as_ptr().cast_mut()) == 0
    {
        opening_defaults_for(command_id(child));
        return;
    } else if strcmp(key, c"site".as_ptr().cast_mut()) == 0
        || strcmp(key, c"site-driveways".as_ptr().cast_mut()) == 0
        || strcmp(key, c"site-sidewalks".as_ptr().cast_mut()) == 0
    {
        plan_defaults(if strcmp(key, c"site-driveways".as_ptr().cast_mut()) == 0 {
            wide_ptr!("Driveways")
        } else {
            (if strcmp(key, c"site-sidewalks".as_ptr().cast_mut()) == 0 {
                wide_ptr!("Sidewalks")
            } else {
                (if (is(
                    f,
                    c"family".as_ptr().cast_mut(),
                    c"family.terrainModifier".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                {
                    wide_ptr!("Terrain modifiers")
                } else {
                    wide_ptr!("Terrain")
                })
            })
        });
        return;
    } else if strcmp(key, c"foundation".as_ptr().cast_mut()) == 0 {
        cmd = FOUNDATION_DEFAULTS;
    } else if strcmp(key, c"moldings".as_ptr().cast_mut()) == 0 {
        cmd = MOLD_DEFAULTS;
    } else if strcmp(key, c"text".as_ptr().cast_mut()) == 0 {
        cmd = NOTE_DEFAULTS;
    } else if strcmp(key, c"cad-general".as_ptr().cast_mut()) == 0 {
        cmd = CAD_DEFAULTS;
    } else if is(
        f,
        c"family".as_ptr().cast_mut(),
        c"family.plant".as_ptr().cast_mut(),
    ) {
        cmd = PLANT_DEFAULTS;
    } else if strcmp(key, c"Camera Tools".as_ptr().cast_mut()) == 0
        || strncmp(key, c"cameras.".as_ptr().cast_mut(), 8usize) == 0
    {
        cmd = CAM_DEFAULTS;
    } else if strcmp(key, c"framing".as_ptr().cast_mut()) == 0 {
        cmd = FRAMING_DEFAULTS;
    } else if strcmp(key, c"electrical.defaults".as_ptr().cast_mut()) == 0 {
        cmd = ELECTRICAL_DEFAULTS;
    } else if strcmp(key, c"annotate.dimDefaults".as_ptr().cast_mut()) == 0 {
        cmd = DIM_DEFAULTS;
    }
    if cmd == 0 {
        cmd = DEFAULTS;
    }
    run_toolbar(cmd);
}

unsafe fn full_label(key: *mut i8, title: *mut u16, capacity: i32, hotkey: bool) {
    let a: *mut Json = find_id(
        get(scene_library().data, c"actions".as_ptr().cast_mut()),
        key,
    );
    let mut name: *mut i8 = if (*text(a, c"toolbar".as_ptr().cast_mut()) as i32) != 0 {
        text(a, c"toolbar".as_ptr().cast_mut())
    } else {
        search_name(a)
    };
    if (*name) == 0 {
        name = if strcmp(key, c"panel.layers".as_ptr().cast_mut()) == 0 {
            c"Active Layer Display Options".as_ptr().cast_mut()
        } else {
            action_name(ui_command(key))
        };
    }
    let mut line: [i8; 1024] = [0; 1024];
    let binding: *mut i8 = if (hotkey as i32) != 0 {
        hotkey_text(a)
    } else {
        c"".as_ptr().cast_mut()
    };
    snprintf(
        &raw mut line as *mut i8,
        size_of::<[i8; 1024]>(),
        c"%s%s%s".as_ptr().cast_mut(),
        name,
        if (*binding as i32) != 0 {
            c"    ".as_ptr().cast_mut()
        } else {
            c"".as_ptr().cast_mut()
        },
        binding,
    );
    wide(title, capacity, &raw mut line as *mut i8);
}

#[no_mangle]
pub unsafe extern "C" fn toolbar_child_info(
    key: *mut i8,
    label: *mut u16,
    hotkey: bool,
    active: *mut bool,
) -> i32 {
    let cmd: i32 = ui_command(key);
    if !label.is_null() {
        full_label(key, label, 512, hotkey);
    }
    if !active.is_null() {
        (*active) = checked(cmd);
    }
    return if (enabled(cmd) as i32) != 0 { cmd } else { 0 };
}

unsafe fn activate_button(btn: *mut ToolButton, key: *mut i8) {
    let bars = BARS.with(Rc::clone);
    let cmd: i32 = ui_command(key);
    if !enabled(cmd) {
        return;
    }
    if !btn.is_null() && !(*btn).family.is_null() {
        let family: *mut i8 = text((*btn).family, c"family".as_ptr().cast_mut());
        setstr(
            ensure(
                app().prefs.get(),
                c"lastChildTools".as_ptr().cast_mut(),
                OBJECT,
            ),
            family,
            key,
        );
        if !bars.dropdown.get() {
            panel(P_PALETTE);
        }
        palette_family((*btn).family);
        SetTimer(app().main.get(), 8u64, 300u32, None);
    }
    run_toolbar(cmd);
}

unsafe fn setup_bar(h: *mut c_void, px: i32, icons: *mut c_void) {
    SendMessageW(h, (1024 + 30) as u32, (size_of::<_TBBUTTON>() as u64), 0i64);
    SendMessageW(h, (1024 + 48) as u32, 0u64, icons as i64);
    SendMessageW(h, (1024 + 84) as u32, 0u64, ((1 | 8) | 128) as i64);
    SendMessageW(
        h,
        (1024 + 32) as u32,
        0u64,
        ((((((((px as u64) & 65535u64) as u16) as u32)
            | (((((px as u64) & 65535u64) as u16) as u32) << 16)) as i32) as u32) as i64),
    );
    let size: i32 = px + ui_px(8);
    SendMessageW(
        h,
        (1024 + 31) as u32,
        0u64,
        ((((((((size as u64) & 65535u64) as u16) as u32)
            | (((((size as u64) & 65535u64) as u16) as u32) << 16)) as i32) as u32)
            as i64),
    );
    SendMessageW(h, (1024 + 60) as u32, 0u64, 0i64);
}

struct EditToolbar {
    bar: Cell<*mut c_void>,
    entries: Box<[Cell<EditAction>]>,
    count: Cell<i32>,
    px: Cell<i32>,
    rows: Cell<i32>,
    width: Cell<i32>,
    updating: Cell<bool>,
}
impl Default for EditToolbar {
    fn default() -> Self {
        Self {
            bar: Cell::new(Default::default()),
            entries: vec![Cell::default(); 128].into_boxed_slice(),
            count: Cell::new(Default::default()),
            px: Cell::new(Default::default()),
            rows: Cell::new(Default::default()),
            width: Cell::new(Default::default()),
            updating: Cell::new(Default::default()),
        }
    }
}
impl EditToolbar {
    fn reset(&self) {
        self.bar.set(Default::default());
        for slot in &self.entries {
            slot.take();
        }
        self.count.set(Default::default());
        self.px.set(Default::default());
        self.rows.set(Default::default());
        self.width.set(Default::default());
        self.updating.set(Default::default());
    }
}
thread_local! {
    static EDITING: Rc<EditToolbar> = Rc::default();
}

#[no_mangle]
pub extern "C" fn edit_toolbar() -> *mut c_void {
    let editing = EDITING.with(Rc::clone);
    return editing.bar.get();
}

unsafe fn edit_text(definition0: *mut Json, out: *mut u16, capacity: i32, menu: bool) {
    let a: *mut Json = find_id(
        get(scene_library().data, c"actions".as_ptr().cast_mut()),
        id(definition0),
    );
    let key: *mut i8 = hotkey_text(a);
    let mut label: [i8; 768] = [0; 768];
    snprintf(
        &raw mut label as *mut i8,
        size_of::<[i8; 768]>(),
        c"%s%s%s".as_ptr().cast_mut(),
        text(definition0, c"label".as_ptr().cast_mut()),
        if (*key as i32) != 0 {
            (if (menu as i32) != 0 {
                c"\t".as_ptr().cast_mut()
            } else {
                c"    ".as_ptr().cast_mut()
            })
        } else {
            c"".as_ptr().cast_mut()
        },
        key,
    );
    wide(out, capacity, &raw mut label as *mut i8);
}

unsafe fn edit_children(action: EditAction) -> *mut c_void {
    let m: *mut c_void = CreatePopupMenu();
    let kids: *mut Json = get(action.definition, c"children".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(kids) {
            {
                let mut title: [u16; 512] = [0; 512];
                let kid: *mut Json = at(kids, i);
                let cmd: i32 = if action.cmd == ALIGN_ITEMS {
                    (EDIT_ALIGN + i)
                } else {
                    command_id(id(kid))
                };
                edit_text(
                    kid,
                    &raw mut title as *mut u16,
                    ((size_of::<[u16; 512]>() / size_of::<u16>()) as i32),
                    true,
                );
                AppendMenuW(m, 0u32, cmd as u64, &raw mut title as *mut u16);
            }
            i += 1;
        }
    }
    return m;
}

#[no_mangle]
pub unsafe extern "C" fn edit_context(m: *mut c_void) {
    let mut list: [EditAction; 128] = [EditAction::default(); 128];
    let n: i32 = edit_actions(
        &raw mut list as *mut EditAction,
        ((size_of::<[EditAction; 128]>() / size_of::<EditAction>()) as i32),
    );
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let action: EditAction = list[i as usize];
                if i != 0 && list[(i - 1) as usize].band != action.band {
                    AppendMenuW(m, 2048u32, 0u64, null_mut::<u16>());
                }
                let mut title: [u16; 512] = [0; 512];
                edit_text(
                    action.definition,
                    &raw mut title as *mut u16,
                    ((size_of::<[u16; 512]>() / size_of::<u16>()) as i32),
                    true,
                );
                let flags: u32 = ((0 | (if (action.enabled as i32) != 0 { 0 } else { 1 }))
                    | (if (action.checked as i32) != 0 { 8 } else { 0 }))
                    as u32;
                if !get(action.definition, c"children".as_ptr().cast_mut()).is_null() {
                    AppendMenuW(
                        m,
                        flags | 16u32,
                        edit_children(action) as u64,
                        &raw mut title as *mut u16,
                    );
                } else {
                    AppendMenuW(m, flags, action.cmd as u64, &raw mut title as *mut u16);
                }
            }
            i += 1;
        }
    }
}

fn context_button(code: i32) -> *mut EditAction {
    let editing = EDITING.with(Rc::clone);
    if (code < EDIT_BASE
        || code >= EDIT_BASE + editing.count.get()
        || code >= EDIT_BASE + ((size_of::<[EditAction; 128]>() / size_of::<EditAction>()) as i32))
    {
        return null_mut::<EditAction>();
    }
    return editing.entries[(code - EDIT_BASE) as usize].as_ptr();
}

unsafe fn edit_toolbar_command(cmd: i32) -> bool {
    let editing = EDITING.with(Rc::clone);
    if cmd >= EDIT_ALIGN && cmd < EDIT_ALIGN + 8 {
        if selection_count() > 1 {
            let k: i32 = cmd - EDIT_ALIGN;
            snprintf(
                app().action.as_ptr().cast::<i8>(),
                size_of::<[i8; 128]>(),
                c"%s".as_ptr().cast_mut(),
                text(
                    at(
                        get(
                            find_id(
                                get(scene_library().data, c"editBar".as_ptr().cast_mut()),
                                c"edit.align".as_ptr().cast_mut(),
                            ),
                            c"children".as_ptr().cast_mut(),
                        ),
                        k,
                    ),
                    c"label".as_ptr().cast_mut(),
                ),
            );
            changed(align_items(k));
        }
        return true;
    }
    let entry: *mut EditAction = context_button(cmd);
    if entry.is_null() {
        return false;
    }
    if (editing.updating.get() as i32) != 0 || !(*entry).enabled {
        return true;
    }
    let mut action: i32 = (*entry).cmd;
    if !get((*entry).definition, c"children".as_ptr().cast_mut()).is_null() {
        let mut rc: tagRECT = tagRECT::default();
        if SendMessageW(
            editing.bar.get(),
            (1024 + 51) as u32,
            cmd as u64,
            &raw mut rc as i64,
        ) == 0
        {
            return true;
        }
        MapWindowPoints(
            editing.bar.get(),
            null_mut::<c_void>(),
            &raw mut rc as *mut tagPOINT,
            2u32,
        );
        let m: *mut c_void = edit_children(*entry);
        action = native_popup(m, (32 | 256) as u32, rc.left, rc.top, app().main.get());
        DestroyMenu(m);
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
    return true;
}

unsafe fn edit_notify(n: *mut tagNMHDR) -> bool {
    let editing = EDITING.with(Rc::clone);
    if editing.bar.get().is_null()
        || (editing.updating.get() as i32) != 0
        || (*n).hwndFrom != editing.bar.get()
    {
        return false;
    }
    if (*n).code == (-710i32 as u32) {
        return edit_toolbar_command((*(n as *mut tagNMTOOLBARW)).iItem);
    }
    if (*n).code == (-719i32 as u32) {
        let tip: *mut tagNMTBGETINFOTIPW = n as *mut tagNMTBGETINFOTIPW;
        let entry: *mut EditAction = context_button((*tip).iItem);
        if !entry.is_null() && (*tip).cchTextMax > 0 {
            edit_text(
                (*entry).definition,
                (*tip).pszText,
                (*tip).cchTextMax,
                false,
            );
            return true;
        }
    }
    if (*n).code == (-713i32 as u32) {
        let hot: *mut tagNMTBHOTITEM = n as *mut tagNMTBHOTITEM;
        let entry: *mut EditAction = context_button((*hot).idNew);
        if entry.is_null() || ((*hot).dwFlags & 32u32) != 0 {
            status();
        } else if !app().status.get().is_null() {
            let a: *mut Json = find_id(
                get(scene_library().data, c"actions".as_ptr().cast_mut()),
                id((*entry).definition),
            );
            let mut title: [u16; 512] = [0; 512];
            let mut hint: [u16; 768] = [0; 768];
            let mut msg: [u16; 1290] = [0; 1290];
            edit_text(
                (*entry).definition,
                &raw mut title as *mut u16,
                ((size_of::<[u16; 512]>() / size_of::<u16>()) as i32),
                false,
            );
            write_wide(&mut hint, PlanRef::from_raw(a).text(c"hint"));
            swprintf(
                &raw mut msg as *mut u16,
                (((size_of::<[u16; 1290]>() / size_of::<u16>()) as i32) as usize),
                wide_ptr!("%ls    %ls"),
                &raw mut title as *mut u16,
                &raw mut hint as *mut u16,
            );
            SetWindowTextW(app().status.get(), &raw mut msg as *mut u16);
        }
        return true;
    }
    return false;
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
        setup_bar(editing.bar.get(), ui_px(24), null_mut::<c_void>());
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

unsafe fn edit_rows(width: i32) -> i32 {
    let editing = EDITING.with(Rc::clone);
    if editing.bar.get().is_null()
        || editing.px.get() == 0
        || !option(app().prefs.get(), c"showToolbars".as_ptr().cast_mut(), true)
    {
        return 0;
    }
    let mut w: i32 = ui_px(4);
    {
        let mut i: i32 = 0;
        while i < editing.count.get() {
            {
                if i != 0
                    && editing.entries[(i - 1) as usize].get().band
                        != editing.entries[i as usize].get().band
                {
                    w += ui_px(10);
                }
                w += editing.px.get()
                    + ui_px(8)
                    + (if !get(
                        editing.entries[i as usize].get().definition,
                        c"children".as_ptr().cast_mut(),
                    )
                    .is_null()
                    {
                        ui_px(18)
                    } else {
                        0
                    });
            }
            i += 1;
        }
    }
    return clamp(
        ceil((w as f64) / fmax(1.0f64, width as f64)),
        1.0f64,
        4.0f64,
    ) as i32;
}

#[no_mangle]
pub unsafe extern "C" fn edit_arrange(width: i32, bottom: i32) -> i32 {
    let editing = EDITING.with(Rc::clone);
    if editing.bar.get().is_null() {
        return 0;
    }
    editing.width.set(width);
    editing.rows.set(edit_rows(width));
    let mut height: i32 = 0;
    if editing.rows.get() > 0 {
        height = editing.px.get() + ui_px(10);
        let n: i32 = SendMessageW(editing.bar.get(), (1024 + 24) as u32, 0u64, 0i64) as i32;
        if n > 0 {
            let mut bounds: tagRECT = tagRECT::default();
            let mut last: tagRECT = tagRECT::default();
            SendMessageW(
                editing.bar.get(),
                (1024 + 39) as u32,
                ((((((((editing.rows.get() as u64) & 65535u64) as u16) as u32)
                    | ((((1u64 & 65535u64) as u16) as u32) << 16)) as i32) as u32)
                    as u64),
                &raw mut bounds as i64,
            );
            if SendMessageW(
                editing.bar.get(),
                (1024 + 29) as u32,
                (n - 1) as u64,
                &raw mut last as i64,
            ) != 0
            {
                height = fmax(height as f64, (last.bottom + ui_px(2)) as f64) as i32;
            }
        }
        MoveWindow(editing.bar.get(), 0, bottom - height, width, height, 1);
    }
    ShowWindow(editing.bar.get(), if height != 0 { 8 } else { 0 });
    return height;
}

unsafe fn edit_refresh(icons: *mut c_void, px: i32) {
    let editing = EDITING.with(Rc::clone);
    if editing.bar.get().is_null() || (editing.updating.get() as i32) != 0 {
        return;
    }
    editing.updating.set(true);
    let mut next: [EditAction; 128] = [EditAction::default(); 128];
    let n: i32 = edit_actions(
        &raw mut next as *mut EditAction,
        ((size_of::<[EditAction; 128]>() / size_of::<EditAction>()) as i32),
    );
    let mut rebuild: bool = n != editing.count.get()
        || editing.px.get() != px
        || icons
            != (SendMessageW(editing.bar.get(), (1024 + 49) as u32, 0u64, 0i64) as *mut c_void);
    {
        let mut i: i32 = 0;
        while !rebuild && i < n {
            rebuild = editing.entries[i as usize].get().definition != next[i as usize].definition;
            i += 1;
        }
    }
    editing.count.set(n);
    editing.px.set(px);
    for (entry, action) in editing.entries.iter().zip(&next[..n as usize]) {
        entry.set(*action);
    }
    let bar: *mut c_void = editing.bar.get();
    if rebuild {
        let mut total: i32 = SendMessageW(bar, (1024 + 24) as u32, 0u64, 0i64) as i32;
        while total > 0 {
            SendMessageW(
                bar,
                (1024 + 22) as u32,
                {
                    total -= 1;
                    total
                } as u64,
                0i64,
            );
        }
        setup_bar(bar, px, icons);
    }
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let a: EditAction = next[i as usize];
                let code: i32 = EDIT_BASE + i;
                if rebuild {
                    if i != 0 && next[(i - 1) as usize].band != a.band {
                        let mut sep: _TBBUTTON = _TBBUTTON {
                            iBitmap: ui_px(8),
                            fsStyle: 1u8,
                            ..Default::default()
                        };
                        SendMessageW(bar, (1024 + 68) as u32, 1u64, &raw mut sep as i64);
                    }
                    let def: *mut Json = a.definition;
                    let name: *mut i8 = if !get(def, c"icon".as_ptr().cast_mut()).is_null() {
                        text(def, c"icon".as_ptr().cast_mut())
                    } else {
                        id(def)
                    };
                    let mut b: _TBBUTTON = _TBBUTTON {
                        iBitmap: icon_number(name),
                        idCommand: code,
                        fsStyle: (if !get(def, c"children".as_ptr().cast_mut()).is_null() {
                            128
                        } else {
                            0
                        }) as u8,
                        iString: -1i32 as i64,
                        ..Default::default()
                    };
                    SendMessageW(bar, (1024 + 68) as u32, 1u64, &raw mut b as i64);
                }
                SendMessageW(bar, (1024 + 1) as u32, code as u64, a.enabled as i64);
                SendMessageW(bar, (1024 + 2) as u32, code as u64, a.checked as i64);
            }
            i += 1;
        }
    }
    editing.updating.set(false);
    if editing.width.get() != 0 && edit_rows(editing.width.get()) != editing.rows.get() {
        PostMessageW(app().main.get(), (32768 + 80) as u32, 0u64, 0i64);
    }
}

fn from_id(code: i32) -> *mut ToolButton {
    let bars = BARS.with(Rc::clone);
    if (code < 8700
        || code >= 8700 + ((size_of::<[ToolButton; 160]>() / size_of::<ToolButton>()) as i32))
    {
        return null_mut::<ToolButton>();
    }
    let i: i32 = code - 8700;
    return (if i < bars.n.get() {
        bars.buttons[i as usize].as_ptr()
    } else {
        null_mut::<ToolButton>()
    });
}

#[no_mangle]
pub unsafe extern "C" fn tools_command(cmd: i32) -> bool {
    let bars = BARS.with(Rc::clone);
    if edit_toolbar_command(cmd) {
        return true;
    }
    let b: *mut ToolButton = from_id(cmd);
    if !b.is_null() {
        if !(*b).key.is_null() && !bars.pressed.get() {
            activate_button(b, (*b).key);
        }
        return true;
    }
    if cmd == BAR_RESET {
        let mut key: [i8; 64] = [0; 64];
        arrangement_key(&raw mut key as *mut i8);
        unset(
            get(app().prefs.get(), c"toolbarArrangement".as_ptr().cast_mut()),
            &raw mut key as *mut i8,
        );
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
        toggle_bar(section_at(cmd - BAR_TOGGLE));
    } else {
        return false;
    }
    changed_bars();
    return true;
}

unsafe fn bar_context(h: *mut c_void, mut pt: tagPOINT) {
    if pt.x == (-1i32) && pt.y == (-1i32) {
        GetCursorPos(&raw mut pt);
    }
    let m: *mut c_void = CreatePopupMenu();
    tools_menu(m);
    let cmd: i32 = native_popup(m, (256 | 2) as u32, pt.x, pt.y, h);
    DestroyMenu(m);
    if cmd != 0 {
        run_toolbar(cmd);
    }
}

unsafe fn family_popup(button: *mut ToolButton) {
    if button.is_null() || (*button).family.is_null() {
        return;
    }
    let a: *mut Json = get((*button).family, c"children".as_ptr().cast_mut());
    let m: *mut c_void = CreatePopupMenu();
    {
        let mut i: i32 = 0;
        while i < count(a) {
            {
                let key: *mut i8 = str(at(a, i));
                let cmd: i32 = ui_command(key);
                let mut title: [u16; 512] = [0; 512];
                full_label(
                    key,
                    &raw mut title as *mut u16,
                    ((size_of::<[u16; 512]>() / size_of::<u16>()) as i32),
                    true,
                );
                AppendMenuW(
                    m,
                    ((0 | (if (enabled(cmd) as i32) != 0 { 0 } else { 1 }))
                        | (if (checked(cmd) as i32) != 0 { 8 } else { 0 }))
                        as u32,
                    (i + 1) as u64,
                    &raw mut title as *mut u16,
                );
            }
            i += 1;
        }
    }
    AppendMenuW(m, 2048u32, 0u64, null_mut::<u16>());
    AppendMenuW(m, 0u32, 1000u64, wide_ptr!("Default Settings..."));
    let mut r: tagRECT = tagRECT::default();
    SendMessageW(
        (*button).bar,
        (1024 + 51) as u32,
        (*button).code as u64,
        &raw mut r as i64,
    );
    MapWindowPoints(
        (*button).bar,
        null_mut::<c_void>(),
        &raw mut r as *mut tagPOINT,
        2u32,
    );
    let pos: i32 = native_popup(
        m,
        ((256 | 0) | 0) as u32,
        r.left,
        r.bottom,
        app().main.get(),
    );
    DestroyMenu(m);
    if pos == 1000 {
        toolbar_defaults((*button).family, (*button).key);
    } else if pos > 0 && pos <= count(a) {
        activate_button(button, str(at(a, pos - 1)));
    }
}

unsafe fn hit_button(h: *mut c_void, mut pt: tagPOINT) -> *mut ToolButton {
    let index: i32 = SendMessageW(h, (1024 + 69) as u32, 0u64, &raw mut pt as i64) as i32;
    let mut tb: _TBBUTTON = _TBBUTTON::default();
    return (if index >= 0
        && SendMessageW(h, (1024 + 23) as u32, index as u64, &raw mut tb as i64) != 0
    {
        from_id(tb.idCommand)
    } else {
        null_mut::<ToolButton>()
    });
}

unsafe fn show_chevron(rb: *mut tagNMREBARCHEVRON) {
    let bars = BARS.with(Rc::clone);
    if (*rb).wID >= (bars.ng.get() as u32) {
        return;
    }
    let g: *mut ToolGroup = bars.groups[(*rb).wID as usize].as_ptr();
    let m: *mut c_void = CreatePopupMenu();
    {
        let mut i: i32 = 0;
        while i < (*g).count {
            {
                let btn: *mut ToolButton = bars.buttons[((*g).first + i) as usize].as_ptr();
                if !(*btn).key.is_null() {
                    AppendMenuW(
                        m,
                        (0 | (if (enabled((*btn).cmd) as i32) != 0 {
                            0
                        } else {
                            1
                        })) as u32,
                        (*btn).code as u64,
                        &raw mut (*btn).label as *mut u16,
                    );
                }
            }
            i += 1;
        }
    }
    let mut r: tagRECT = (*rb).rc;
    MapWindowPoints(
        bars.rebar.get(),
        null_mut::<c_void>(),
        &raw mut r as *mut tagPOINT,
        2u32,
    );
    let cmd: i32 = native_popup(m, 256u32, r.left, r.bottom, app().main.get());
    DestroyMenu(m);
    let btn: *mut ToolButton = from_id(cmd);
    if !btn.is_null() {
        if !(*btn).family.is_null() {
            family_popup(btn);
        } else {
            activate_button(btn, (*btn).key);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn tools_notify(n: *mut tagNMHDR) -> bool {
    let bars = BARS.with(Rc::clone);
    if bars.rebar.get().is_null() || (bars.busy.get() as i32) != 0 || n.is_null() {
        return false;
    }
    if edit_notify(n) {
        return true;
    }
    if (*n).hwndFrom == bars.rebar.get() {
        if (*n).code == (-836i32 as u32) {
            save_positions();
            return true;
        }
        if (*n).code == (-841i32 as u32) {
            show_chevron(n as *mut tagNMREBARCHEVRON);
            return true;
        }
        if (*n).code == (-831i32 as u32) {
            PostMessageW(app().main.get(), (32768 + 80) as u32, 0u64, 0i64);
            return true;
        }
    }
    if (*n).code == (-710i32 as u32) {
        let btn: *mut ToolButton = from_id((*(n as *mut tagNMTOOLBARW)).iItem);
        if !btn.is_null() && !(*btn).family.is_null() {
            family_popup(btn);
            return true;
        }
    }
    if (*n).code == (-719i32 as u32) {
        let tip: *mut tagNMTBGETINFOTIPW = n as *mut tagNMTBGETINFOTIPW;
        let btn: *mut ToolButton = from_id((*tip).iItem);
        if !btn.is_null() && !(*tip).pszText.is_null() && (*tip).cchTextMax > 0 {
            wcsncpy_s(
                (*tip).pszText,
                (*tip).cchTextMax as usize,
                &raw mut (*btn).label as *mut u16,
                -1i32 as usize,
            );
            return true;
        }
    }
    if (*n).code == (-713i32 as u32) {
        let hot: *mut tagNMTBHOTITEM = n as *mut tagNMTBHOTITEM;
        let btn: *mut ToolButton = from_id((*hot).idNew);
        if ((*hot).dwFlags & 32u32) != 0 || btn.is_null() {
            status();
        } else if !(*btn).key.is_null() {
            let a: *mut Json = find_id(
                get(scene_library().data, c"actions".as_ptr().cast_mut()),
                (*btn).key,
            );
            let mut hint: [u16; 1024] = [0; 1024];
            write_wide(&mut hint, PlanRef::from_raw(a).text(c"hint"));
            if !app().status.get().is_null() {
                SetWindowTextW(
                    app().status.get(),
                    if (*(&raw mut hint as *mut u16) as i32) != 0 {
                        (&raw mut hint as *mut u16)
                    } else {
                        (&raw mut (*btn).label as *mut u16)
                    },
                );
            }
        }
    }
    return false;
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
    let bars = BARS.with(Rc::clone);
    {
        let mut i: i32 = 0;
        while i < bars.n.get() {
            {
                let btn: *mut ToolButton = bars.buttons[i as usize].as_ptr();
                if !(*btn).field.is_null()
                    && !(*btn).control.is_null()
                    && strcmp((*btn).control, name) == 0
                {
                    return (*btn).field;
                }
            }
            i += 1;
        }
    }
    return null_mut::<c_void>();
}

unsafe fn search_draw(item: *mut tagDRAWITEMSTRUCT) -> bool {
    let bars = BARS.with(Rc::clone);
    if item.is_null()
        || (*item).CtlType != 3u32
        || (*item).hwndItem != bars.search.get()
        || ((*item).itemState & 4096u32) != 0
    {
        return false;
    }
    let dc: *mut c_void = (*item).hDC;
    let Some(_saved) = SavedDc::save(dc) else {
        return false;
    };
    let results = bars.results.borrow().clone();
    let mut r: tagRECT = (*item).rcItem;
    let active: bool = ((*item).itemState & 1u32) != 0u32 && !results.is_empty();
    SetDCBrushColor(
        dc,
        if (active as i32) != 0 {
            ui_colors().pressed
        } else {
            ui_colors().field
        },
    );
    FillRect(dc, &raw mut r, GetStockObject(18));
    SetBkMode(dc, 1);
    SelectObject(dc, app().font.get());
    SetTextColor(dc, ui_colors().muted);
    let flags: u32 = (((2048 | 32768) | 4) | 32) as u32;
    r.left += ui_px(6);
    r.right -= ui_px(6);
    if let Some(a) = results.get((*item).itemID as usize) {
        let available = enabled(ui_command(a.id.as_ptr().cast_mut()));
        let icon = icon_number(a.id.as_ptr().cast_mut());
        if !bars.icons.get().is_null() && icon >= 0 {
            ImageList_Draw(
                bars.icons.get(),
                icon,
                dc,
                r.left,
                ((r.top + r.bottom) - bars.px.get()) / 2,
                (if (available as i32) != 0 { 1 } else { 4 }) as u32,
            );
        }
        r.left += bars.px.get() + ui_px(8);
        let mut name: [u16; 512] = [0; 512];
        let mut path: [u16; 512] = [0; 512];
        let mut key: [u16; 96] = [0; 96];
        write_wide(&mut name, &a.name);
        write_wide(&mut path, &a.path);
        write_wide(&mut key, &a.key);
        if (*(&raw mut key as *mut u16)) != 0 {
            DrawTextW(
                dc,
                &raw mut key as *mut u16,
                -1i32,
                &raw mut r,
                flags | 2u32,
            );
            let mut size: tagSIZE = tagSIZE::default();
            if GetTextExtentPoint32W(
                dc,
                &raw mut key as *mut u16,
                query_text(&key).len() as i32,
                &raw mut size,
            ) != 0
            {
                r.right -= size.cx + ui_px(10);
            }
        }
        if (*(&raw mut path as *mut u16)) != 0 {
            let mut p: tagRECT = r;
            p.top = {
                let value = (r.top + r.bottom) / 2;
                r.bottom = value;
                value
            };
            DrawTextW(dc, &raw mut path as *mut u16, -1i32, &raw mut p, flags);
        }
        SetTextColor(
            dc,
            if (available as i32) != 0 {
                ui_colors().text
            } else {
                ui_colors().muted
            },
        );
        DrawTextW(dc, &raw mut name as *mut u16, -1i32, &raw mut r, flags);
    } else if results.is_empty() && (*item).itemID == 0u32 {
        DrawTextW(dc, wide_ptr!("No tools found"), -1i32, &raw mut r, flags);
    }
    return true;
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

unsafe fn restore_search(range: u32) {
    let bars = BARS.with(Rc::clone);
    let h = bars.search.get();
    if h.is_null() {
        return;
    }
    let mut query = bars.query.get();
    SetWindowTextW(h, query.as_mut_ptr());
    if h == bars.search.get() {
        SendMessageW(h, 322, 0, i64::from(range));
    }
}

unsafe fn highlight_result(index: i32) {
    let bars = BARS.with(Rc::clone);
    let results = bars.results.borrow().clone();
    let Some(action) = results.get(index as usize) else {
        return;
    };
    bars.highlight.set(index);
    let mut info = tagCOMBOBOXINFO {
        cbSize: size_of::<tagCOMBOBOXINFO>() as u32,
        ..Default::default()
    };
    if GetComboBoxInfo(bars.search.get(), &mut info) != 0 && !info.hwndList.is_null() {
        SendMessageW(info.hwndList, 390, index as u64, 0);
    }
    if !Rc::ptr_eq(&results, &bars.results.borrow()) {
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
        SetWindowTextW(status, hint.as_mut_ptr());
    }
}

unsafe fn list_matches() {
    let bars = BARS.with(Rc::clone);
    let h = bars.search.get();
    if bars.editing.get() || h.is_null() {
        return;
    }
    let _editing = TemporaryCell::new(&bars.editing, true);
    let mut query = [0u16; 256];
    GetWindowTextW(h, query.as_mut_ptr(), query.len() as i32);
    let range = SendMessageW(h, 320, 0, 0) as u32;
    if h != bars.search.get() {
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
    let live = || h == bars.search.get() && Rc::ptr_eq(&results, &bars.results.borrow());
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
    restore_search(range);
    if !live() {
        return;
    }
    if results.is_empty() {
        status();
    } else {
        highlight_result(0);
    }
}

unsafe fn clear_search() {
    let bars = BARS.with(Rc::clone);
    let _editing = TemporaryCell::new(&bars.editing, true);
    bars.query.set([0; 256]);
    bars.results.replace(Rc::default());
    bars.highlight.set(0);
    let h = bars.search.get();
    if !h.is_null() {
        SendMessageW(h, 335, 0, 0);
        if h == bars.search.get() {
            SendMessageW(h, 331, 0, 0);
        }
        if h == bars.search.get() {
            SetWindowTextW(h, wide_ptr!(""));
        }
    }
    std::mem::drop(_editing);
    current_view_focus();
    status();
}

unsafe fn choose_result(index: i32) {
    let bars = BARS.with(Rc::clone);
    // clearing the combo dispatches notifications and may rebuild the
    // toolbar. The selected ID belongs to this pinned result snapshot.
    let results = bars.results.borrow().clone();
    let Some(action) = results.get(index as usize) else {
        return;
    };
    if !enabled(ui_command(action.id.as_ptr().cast_mut())) {
        let mut label = [0u16; 512];
        let mut message = [0u16; 600];
        write_wide(&mut label, &action.name);
        swprintf(
            message.as_mut_ptr(),
            message.len(),
            wide_ptr!("%ls is not available right now."),
            label.as_ptr(),
        );
        if !app().status.get().is_null() {
            SetWindowTextW(app().status.get(), message.as_mut_ptr());
        }
        return;
    }
    clear_search();
    activate_button(null_mut(), action.id.as_ptr().cast_mut());
}

#[no_mangle]
pub unsafe extern "C" fn tools_focus_search() -> bool {
    let bars = BARS.with(Rc::clone);
    if bars.search.get().is_null() || IsWindowVisible(bars.search.get()) == 0 {
        return false;
    }
    SetFocus(bars.search.get());
    ((SendMessageW(
        bars.search.get(),
        322u32,
        0u64,
        (((((((0u64 & 65535u64) as u16) as u32)
            | (((((-1i32 as u64) & 65535u64) as u16) as u32) << 16)) as i32) as u32)
            as i64),
    ) as u32) as i32);
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn tools_input(m: *mut tagMSG) -> bool {
    let bars = BARS.with(Rc::clone);
    if bars.rebar.get().is_null() || (*m).message != 256u32 || (*m).hwnd.is_null() {
        return false;
    }
    let ctrl: bool = ((GetKeyState(17) as i32) < 0);
    let shift: bool = ((GetKeyState(16) as i32) < 0);
    if IsChild(bars.rebar.get(), (*m).hwnd) == 0 {
        return false;
    }
    if view_shortcut(
        (*m).wParam as i32,
        ctrl,
        shift,
        ((GetKeyState(18) as i32) < 0),
    ) {
        return true;
    }
    let search: bool = !bars.search.get().is_null()
        && ((*m).hwnd == bars.search.get() || IsChild(bars.search.get(), (*m).hwnd) != 0);
    if search {
        if (*m).wParam == 40u64 || (*m).wParam == 38u64 {
            let results = bars.results.borrow().clone();
            if !results.is_empty() {
                if IsWindowVisible(bars.search.get()) != 0
                    && ((SendMessageW(bars.search.get(), 343u32, 0u64, 0i64) as u32) as i32) == 0
                {
                    ((SendMessageW(bars.search.get(), 335u32, 1u64, 0i64) as u32) as i32);
                }
                if Rc::ptr_eq(&results, &bars.results.borrow()) {
                    if let Some(next) =
                        matching_index(bars.highlight.get(), (*m).wParam == 40, results.len())
                    {
                        highlight_result(next);
                    }
                }
            }
            return true;
        }
        if (*m).wParam == 13u64 {
            choose_result(bars.highlight.get());
            return true;
        }
        if (*m).wParam == 27u64 {
            clear_search();
            return true;
        }
        if (ctrl as i32) != 0 && (*m).wParam == 65u64 {
            ((SendMessageW(
                bars.search.get(),
                322u32,
                0u64,
                (((((((0u64 & 65535u64) as u16) as u32)
                    | (((((-1i32 as u64) & 65535u64) as u16) as u32) << 16))
                    as i32) as u32) as i64),
            ) as u32) as i32);
            return true;
        }
    }
    if (*m).wParam == 9u64 {
        current_view_focus();
        return true;
    }
    TranslateMessage(m);
    DispatchMessageW(m);
    return true;
}

unsafe fn field_action(btn: *mut ToolButton, notify: i32) -> bool {
    let bars = BARS.with(Rc::clone);
    if (bars.busy.get() as i32) != 0 || (bars.editing.get() as i32) != 0 {
        return false;
    }
    if (*btn).field == bars.search.get() {
        if notify == 5 || (notify == 3 && bars.query.get()[0] != 0) {
            list_matches();
        }
        if notify == 9 {
            choose_result((SendMessageW(bars.search.get(), 327u32, 0u64, 0i64) as u32) as i32);
        }
        if notify == 8 && bars.query.get()[0] != 0 {
            let _editing = TemporaryCell::new(&bars.editing, true);
            let n = query_text(&bars.query.get()).len() as u32;
            restore_search(n | (n << 16));
        }
        if notify == 4 {
            status();
        }
    } else if notify == 9 || notify == 1 {
        let index: i32 = (SendMessageW((*btn).field, 327u32, 0u64, 0i64) as u32) as i32;
        if index < 0 {
            return true;
        }
        if strcmp((*btn).control, c"floor".as_ptr().cast_mut()) == 0 {
            if index != app().level.get() {
                change_floor(index);
            }
        } else if strcmp((*btn).control, c"viewTab".as_ptr().cast_mut()) == 0 {
            let active: i32 = if !app().tab.get().is_null() {
                (SendMessageW(app().tab.get(), (4864 + 11) as u32, 0u64, 0i64) as i32)
            } else {
                (-1i32)
            };
            if index != active {
                view_select(index);
            }
        } else if strcmp((*btn).control, c"planView".as_ptr().cast_mut()) == 0 {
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
    data;
    if msg == 43u32 && (search_draw(lp as *mut tagDRAWITEMSTRUCT) as i32) != 0 {
        return 1i64;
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
        let btn: *mut ToolButton = from_id(((wp & 65535u64) as u16) as i32);
        if !btn.is_null() {
            if !(*btn).field.is_null() {
                field_action(btn, (((wp >> 16) & 65535u64) as u16) as i32);
            } else if !bars.busy.get() {
                tools_command((*btn).code);
            }
            return 0i64;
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
            let btn: *mut ToolButton = hit_button(h, pt);
            bars.pressed.set(false);
            cancel_hold(h);
            if !btn.is_null() && !(*btn).family.is_null() {
                if msg == 515u32 {
                    toolbar_defaults((*btn).family, (*btn).key);
                    return 0i64;
                }
                if bars.dropdown.get() {
                    bars.holding.set((*btn).code);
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
            let btn: *mut ToolButton = from_id(bars.holding.get());
            cancel_hold(h);
            if !btn.is_null() && (*btn).bar == h && GetCapture() == h {
                SendMessageW(h, 31u32, 0u64, 0i64);
                family_popup(btn);
            }
            return 0i64;
        }
        if (msg == 514u32 || msg == 533u32 || msg == 675u32 || msg == 31u32)
            && bars.holding.get() != 0
        {
            cancel_hold(h);
        }
    }
    return DefSubclassProc(h, msg, wp, lp);
}

unsafe fn create_combo(btn: *mut ToolButton, width: i32) -> *mut c_void {
    let bars = BARS.with(Rc::clone);
    let search: bool = strcmp((*btn).control, c"search".as_ptr().cast_mut()) == 0;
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
        (*btn).bar,
        ((*btn).code as i64) as *mut c_void,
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
    if !button.field.is_null() || button.key.is_null() {
        return;
    }
    let generation = bars.generation.get();
    let Some(slot) = bars.buttons.get(index) else {
        return;
    };
    let current = || generation == bars.generation.get() && slot.get().bar == button.bar;
    // SAFETY: the active library owns the family and key strings.
    let key = if button.family.is_null() {
        button.key
    } else {
        unsafe { face(button.family) }
    };
    let cmd = unsafe { ui_command(key) };
    let fresh = cmd != button.cmd || unsafe { strcmp(key, button.key) } != 0;
    let icon = fresh.then(|| unsafe { icon_number(key) });
    button.key = key;
    button.cmd = cmd;
    // SAFETY: the copied label is exclusive and bounded. A synchronous
    // command update cannot leave a half-written label in the toolbar.
    unsafe {
        full_label(
            key,
            button.label.as_mut_ptr(),
            button.label.len() as i32,
            true,
        );
    }
    if !current() {
        return;
    }
    slot.set(button);
    let state = 4 * i32::from(unsafe { enabled(cmd) }) | i32::from(unsafe { checked(cmd) });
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

unsafe fn make_button(h: *mut c_void, item: *mut Json) {
    let bars = BARS.with(Rc::clone);
    if bars.n.get() >= 160 {
        return;
    }
    let btn: *mut ToolButton = bars.buttons[bars.n.get() as usize].as_ptr();
    let field: bool =
        (get(item, c"control".as_ptr().cast_mut()) != (null_mut::<c_void>() as *mut Json));
    let family: *mut Json = find_family(text(item, c"family".as_ptr().cast_mut()));
    let key: *mut i8 = (if (field as i32) != 0 {
        null_mut::<i8>()
    } else {
        (if !family.is_null() {
            face(family)
        } else {
            str(item)
        })
    });
    if !field && (key.is_null() || ui_command(key) == 0) {
        return;
    }
    (*btn) = ToolButton {
        bar: h,
        code: 8700 + bars.n.get(),
        index: SendMessageW(h, (1024 + 24) as u32, 0u64, 0i64) as i32,
        family: family,
        key: key,
        control: text(item, c"control".as_ptr().cast_mut()),
        ..zeroed()
    };
    let mut button: _TBBUTTON = _TBBUTTON::default();
    button.idCommand = (*btn).code;
    button.fsState = 4u8;
    if field {
        let width: i32 = ui_px(
            if strcmp((*btn).control, c"floor".as_ptr().cast_mut()) == 0 {
                116
            } else {
                (if strcmp((*btn).control, c"search".as_ptr().cast_mut()) == 0 {
                    168
                } else {
                    142
                })
            },
        );
        button.fsStyle = 1u8;
        button.iBitmap = width + ui_px(4);
        (*btn).field = create_combo(btn, width);
    } else {
        (*btn).cmd = ui_command(key);
        button.iBitmap = icon_number(key);
        full_label(
            key,
            &raw mut (*btn).label as *mut u16,
            ((size_of::<[u16; 512]>() / size_of::<u16>()) as i32),
            true,
        );
        button.fsStyle = (if !family.is_null() && (bars.dropdown.get() as i32) != 0 {
            8
        } else {
            0
        }) as u8;
        button.iString = (&raw mut (*btn).label as *mut u16) as i64;
    }
    {
        let next = 1;
        bars.n.update(|mut state| {
            state += next;
            state
        });
    };
    SendMessageW(h, (1024 + 68) as u32, 1u64, &raw mut button as i64);
}

unsafe fn align_fields(group: *mut ToolGroup) {
    let bars = BARS.with(Rc::clone);
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*group).count {
            {
                let btn: *mut ToolButton = bars.buttons[((*group).first + i) as usize].as_ptr();
                if (*btn).field.is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut r: tagRECT = tagRECT::default();
                if SendMessageW(
                    (*btn).bar,
                    (1024 + 29) as u32,
                    (*btn).index as u64,
                    &raw mut r as i64,
                ) != 0
                {
                    let width: i32 =
                        fmax(ui_px(8) as f64, (r.right - r.left - ui_px(4)) as f64) as i32;
                    let offset: i32 =
                        fmax(0.0f64, ((r.bottom - r.top - ui_px(24)) / 2) as f64) as i32;
                    SetWindowPos(
                        (*btn).field,
                        null_mut::<c_void>(),
                        r.left + ui_px(2),
                        r.top + offset,
                        width,
                        ui_px(310),
                        16u32,
                    );
                }
            }
            i += 1;
        }
    }
}

unsafe fn add_section(spec: *mut Json, first: bool) {
    let bars = BARS.with(Rc::clone);
    if spec.is_null() || bars.ng.get() >= 48 {
        return;
    }
    let h: *mut c_void = CreateWindowExW(
        0u32,
        wide_ptr!("ToolbarWindow32"),
        wide_ptr!(""),
        (((((((((1073741824 | 268435456) | 33554432) | 67108864) | 64) | 4) | 8) | 256) | 2048)
            | 4096) as u32,
        0,
        0,
        1,
        1,
        bars.rebar.get(),
        ((8700 + 160 + bars.ng.get()) as i64) as *mut c_void,
        app().instance.get(),
        null_mut::<c_void>(),
    );
    if h.is_null() {
        return;
    }
    let g: *mut ToolGroup = bars.groups[bars.ng.get() as usize].as_ptr();
    (*g) = ToolGroup {
        h: h,
        spec: spec,
        first: bars.n.get(),
        ..Default::default()
    };
    SetWindowSubclass(h, toolbar_proc, 2u64, 0u64);
    setup_bar(h, bars.px.get(), bars.icons.get());
    let items: *mut Json = get(spec, c"items".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(items) {
            make_button(h, at(items, i));
            i += 1;
        }
    }
    (*g).count = bars.n.get() - (*g).first;
    if (*g).count == 0 {
        DestroyWindow(h);
        return;
    }
    let mut measured: tagSIZE = tagSIZE::default();
    SendMessageW(h, (1024 + 83) as u32, 0u64, &raw mut measured as i64);
    let width: i32 = fmax(ui_px(24) as f64, measured.cx as f64) as i32;
    let height: i32 = fmax(ui_px(26) as f64, measured.cy as f64) as i32;
    let mut field: bool = false;
    {
        let mut i: i32 = 0;
        while i < (*g).count {
            if !bars.buttons[((*g).first + i) as usize]
                .get()
                .field
                .is_null()
            {
                field = true;
            }
            i += 1;
        }
    }
    let mut band: tagREBARBANDINFOW = tagREBARBANDINFOW {
        cbSize: (size_of::<tagREBARBANDINFOW>() as u32),
        fMask: ((((((16 | 1) | 32) | 64) | 512) | 256) | 2) as u32,
        fStyle: ((128 | 512) | (if (first as i32) != 0 { 1 } else { 0 })) as u32,
        clrFore: ui_colors().text,
        clrBack: ui_colors().chrome,
        hwndChild: h,
        cxMinChild: (if (field as i32) != 0 {
            (width as f64)
        } else {
            fmin(width as f64, (2 * (bars.px.get() + ui_px(8))) as f64)
        }) as u32,
        cyMinChild: height as u32,
        cx: (width + ui_px(13)) as u32,
        wID: bars.ng.get() as u32,
        cxIdeal: width as u32,
        ..Default::default()
    };
    if SendMessageW(
        bars.rebar.get(),
        (1024 + 10) as u32,
        -1i32 as u64,
        &raw mut band as i64,
    ) == 0
    {
        {
            let mut i: i32 = 0;
            while i < (*g).count {
                if bars.buttons[((*g).first + i) as usize].get().field == bars.search.get() {
                    bars.search.set(null_mut::<c_void>());
                }
                i += 1;
            }
        }
        bars.n.set((*g).first);
        DestroyWindow(h);
        return;
    }
    {
        let next = 1;
        bars.ng.update(|mut state| {
            state += next;
            state
        });
    };
    align_fields(g);
    theme_control(h);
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
                .is_some_and(|slot| slot.get().field == self.field)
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
    if button.field.is_null() || button.field == bars.search.get() || button.control.is_null() {
        return;
    }
    // SAFETY: classify the current library key before calling into Windows.
    let kind = match unsafe { std::ffi::CStr::from_ptr(button.control) }.to_bytes() {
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
    let editing = EDITING.with(Rc::clone);
    if !bars.rebar.get().is_null() {
        let mut count0: i32 = SendMessageW(bars.rebar.get(), (1024 + 12) as u32, 0u64, 0i64) as i32;
        while count0 > 0 {
            SendMessageW(
                bars.rebar.get(),
                (1024 + 2) as u32,
                {
                    count0 -= 1;
                    count0
                } as u64,
                0i64,
            );
        }
        {
            let mut i: i32 = 0;
            while i < bars.ng.get() {
                DestroyWindow(bars.groups[i as usize].get().h);
                i += 1;
            }
        }
    }
    if !editing.bar.get().is_null() {
        SendMessageW(editing.bar.get(), (1024 + 48) as u32, 0u64, 0i64);
    }
    if !bars.icons.get().is_null() {
        ImageList_Destroy(bars.icons.get());
    }
    bars.icons.set(null_mut());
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
    clear_bands();
    bars.px
        .set(fmin(96.0f64, ui_px(pixel_size()) as f64) as i32);
    bars.dark.set(ui_colors().dark);
    bars.dropdown.set(is(
        app().prefs.get(),
        c"toolbarMode".as_ptr().cast_mut(),
        c"dropdown".as_ptr().cast_mut(),
    ));
    bars.icons.set(make_icons(bars.px.get(), bars.dark.get()));
    SendMessageW(
        bars.rebar.get(),
        (1024 + 19) as u32,
        0u64,
        ui_colors().chrome as i64,
    );
    SendMessageW(
        bars.rebar.get(),
        (1024 + 21) as u32,
        0u64,
        ui_colors().text as i64,
    );
    let base: *mut Json = toolbar_base(config_id(), view_id());
    let order: *mut Json = toolbar_order(config_id(), view_id(), app().prefs.get());
    let hidden: *mut Json = get(app().prefs.get(), c"toolbarsHidden".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(order) {
            {
                let row: *mut Json = at(order, i);
                let n: i32 = bars.ng.get();
                {
                    let mut j: i32 = 0;
                    while j < count(row) {
                        {
                            let key: *mut i8 = str(at(row, j));
                            if !includes_name(hidden, key) {
                                add_section(
                                    section_of(base, key),
                                    bars.ng.get() == n && bars.ng.get() > 0,
                                );
                            }
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    drop(order);
    bars.stamp.set(toolbar_stamp());
    theme_apply(bars.parent.get());
}

#[no_mangle]
pub unsafe extern "C" fn tools_init() {
    let bars = BARS.with(Rc::clone);
    tools_dispose();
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
    if bars.parent.get().is_null() {
        return;
    }
    SetWindowSubclass(bars.parent.get(), toolbar_proc, 1u64, 0u64);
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
    if bars.rebar.get().is_null() {
        return;
    }
    SetWindowSubclass(bars.rebar.get(), toolbar_proc, 1u64, 0u64);
    init_edit_bar();
}

#[no_mangle]
pub unsafe extern "C" fn tools_dispose() {
    let bars = BARS.with(Rc::clone);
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
    let bars = BARS.with(Rc::clone);
    if bars.rebar.get().is_null() || (bars.busy.get() as i32) != 0 {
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
        let button = slot.get();
        if button.field.is_null() {
            update_button(&bars, index, button);
        } else {
            update_selector(&bars, index, button);
        }
        if generation != bars.generation.get() {
            return;
        }
    }
    edit_refresh(bars.icons.get(), bars.px.get());
    if generation != bars.generation.get() {
        return;
    }
    bars.busy.set(false);
}

#[no_mangle]
pub unsafe extern "C" fn tools_arrange(mut width: i32) -> i32 {
    let bars = BARS.with(Rc::clone);
    if bars.rebar.get().is_null() || (bars.busy.get() as i32) != 0 {
        return bars.height.get();
    }
    bars.busy.set(true);
    bars.width.set({
        let value = fmax(1.0f64, width as f64) as i32;
        width = value;
        value
    });
    MoveWindow(
        bars.parent.get(),
        0,
        0,
        width,
        fmax(1.0f64, bars.height.get() as f64) as i32,
        0,
    );
    MoveWindow(
        bars.rebar.get(),
        0,
        0,
        width,
        fmax(1.0f64, bars.height.get() as f64) as i32,
        0,
    );
    if bars.stamp.get() != toolbar_stamp() {
        build_bands();
    }
    let h: i32 = SendMessageW(bars.rebar.get(), (1024 + 27) as u32, 0u64, 0i64) as i32;
    bars.height.set(
        if bars.ng.get() != 0
            && (option(app().prefs.get(), c"showToolbars".as_ptr().cast_mut(), true) as i32) != 0
        {
            ((fmax(ui_px(26) as f64, h as f64) as i32) + ui_px(2))
        } else {
            0
        },
    );
    MoveWindow(bars.parent.get(), 0, 0, width, bars.height.get(), 1);
    MoveWindow(bars.rebar.get(), 0, 0, width, bars.height.get(), 1);
    ShowWindow(
        bars.parent.get(),
        if bars.height.get() != 0 { 8 } else { 0 },
    );
    {
        let mut i: i32 = 0;
        while i < bars.ng.get() {
            align_fields(bars.groups[i as usize].as_ptr());
            i += 1;
        }
    }
    bars.busy.set(false);
    tools_refresh();
    return bars.height.get();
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
        bars.buttons[0].set(ToolButton {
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
    fn arrows_wrap_only_in_nonempty_results() {
        assert_eq!(matching_index(0, true, 0), None);
        assert_eq!(matching_index(0, false, 14), Some(13));
        assert_eq!(matching_index(13, true, 14), Some(0));
        assert_eq!(matching_index(i32::MAX, true, 1), Some(0));
        assert_eq!(query_text(&[65, 66, 0, 67]), &[65, 66]);
        assert_eq!(query_text(&[65; 256]).len(), 256);
    }
}
