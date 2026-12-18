use crate::*;
use std::{cell::Cell, rc::Rc};
#[repr(C)]
#[derive(Copy, Clone)]
struct DocksRecord4 {
    pub id: *mut i8,
    pub title: *mut u16,
    pub label: *mut u16,
}
const PANELS: [DocksRecord4; 12] = [
    DocksRecord4 {
        id: c"library-browser".as_ptr().cast_mut(),
        title: wide_ptr!("Library Browser"),
        label: wide_ptr!("Library"),
    },
    DocksRecord4 {
        id: c"materials".as_ptr().cast_mut(),
        title: wide_ptr!("Materials"),
        label: wide_ptr!("Materials"),
    },
    DocksRecord4 {
        id: c"layers".as_ptr().cast_mut(),
        title: wide_ptr!("Active Layer Display Options"),
        label: wide_ptr!("Layers"),
    },
    DocksRecord4 {
        id: c"project-browser".as_ptr().cast_mut(),
        title: wide_ptr!("Project Browser"),
        label: wide_ptr!("Project"),
    },
    DocksRecord4 {
        id: c"tool-palette".as_ptr().cast_mut(),
        title: wide_ptr!("Child Tool Palette"),
        label: wide_ptr!("Tool Palette"),
    },
    DocksRecord4 {
        id: c"properties".as_ptr().cast_mut(),
        title: wide_ptr!("Object Properties"),
        label: wide_ptr!("Properties"),
    },
    DocksRecord4 {
        id: c"action-history".as_ptr().cast_mut(),
        title: wide_ptr!("Action History"),
        label: wide_ptr!("History"),
    },
    DocksRecord4 {
        id: c"walkthrough-preview".as_ptr().cast_mut(),
        title: wide_ptr!("Walkthrough Preview"),
        label: wide_ptr!("Walkthrough"),
    },
    DocksRecord4 {
        id: c"cameras".as_ptr().cast_mut(),
        title: wide_ptr!("Cameras"),
        label: wide_ptr!("Cameras"),
    },
    DocksRecord4 {
        id: c"estimate".as_ptr().cast_mut(),
        title: wide_ptr!("Estimate"),
        label: wide_ptr!("Estimate"),
    },
    DocksRecord4 {
        id: c"library".as_ptr().cast_mut(),
        title: wide_ptr!("Library"),
        label: wide_ptr!("Catalog"),
    },
    DocksRecord4 {
        id: c"openings-library".as_ptr().cast_mut(),
        title: wide_ptr!("Doors & Windows"),
        label: wide_ptr!("Doors && Windows"),
    },
];
#[no_mangle]
pub unsafe extern "C" fn panel_id(index: i32) -> *mut i8 {
    return (if index >= 0 && index < PANEL_COUNT {
        PANELS[index as usize].id
    } else {
        c"".as_ptr().cast_mut()
    });
}

#[no_mangle]
pub unsafe extern "C" fn panel_title(index: i32) -> *mut u16 {
    return (if index >= 0 && index < PANEL_COUNT {
        PANELS[index as usize].title
    } else {
        wide_ptr!("")
    });
}

unsafe fn panel_number(key: *mut i8) -> i32 {
    {
        let mut i: i32 = 0;
        while i < PANEL_COUNT {
            if strcmp(key, PANELS[i as usize].id) == 0 {
                return i;
            }
            i += 1;
        }
    }
    return -1i32;
}

fn side_name(side: i32) -> *mut i8 {
    return if side != 0 {
        c"right".as_ptr().cast_mut()
    } else {
        c"left".as_ptr().cast_mut()
    };
}

unsafe fn dock_at(layout: *mut Json, side: i32) -> *mut Json {
    return get(get(layout, c"docks".as_ptr().cast_mut()), side_name(side));
}

unsafe fn groups_at(layout: *mut Json, side: i32) -> *mut Json {
    return get(dock_at(layout, side), c"groups".as_ptr().cast_mut());
}

unsafe fn locate(a: *mut Json, key: *mut i8) -> i32 {
    {
        let mut i: i32 = 0;
        while i < count(a) {
            if strcmp(str(at(a, i)), key) == 0 {
                return i;
            }
            i += 1;
        }
    }
    return -1i32;
}

unsafe fn active_panel(group: *mut Json) -> i32 {
    let ids: *mut Json = get(group, c"ids".as_ptr().cast_mut());
    let active: i32 = panel_number(text(group, c"active".as_ptr().cast_mut()));
    if active >= 0 && locate(ids, panel_id(active)) >= 0 {
        return active;
    }
    {
        let mut i: i32 = 0;
        while i < count(ids) {
            {
                let p: i32 = panel_number(str(at(ids, i)));
                if p >= 0 {
                    return p;
                }
            }
            i += 1;
        }
    }
    return -1i32;
}

unsafe fn new_group(groups: *mut Json, index: i32) -> *mut Json {
    let group: *mut Json = push(groups, node(OBJECT));
    put(group, c"ids".as_ptr().cast_mut(), node(ARRAY));
    setnum(group, c"size".as_ptr().cast_mut(), 1.0f64);
    if index >= 0 && index < count(groups) - 1 {
        memmove(
            (*groups).child.offset(index as isize).offset(1isize) as *mut c_void,
            (*groups).child.offset(index as isize) as *mut c_void,
            (((count(groups) - index - 1) as usize) * size_of::<*mut Json>()),
        );
        (*(*groups).child.offset(index as isize)) = group;
    }
    return group;
}

#[no_mangle]
pub unsafe extern "C" fn dock_find(layout: *mut Json, key: *mut i8) -> DockPos {
    {
        let mut s: i32 = 0;
        while s < 2 {
            {
                let groups: *mut Json = groups_at(layout, s);
                {
                    let mut i: i32 = 0;
                    while i < count(groups) {
                        {
                            let j: i32 =
                                locate(get(at(groups, i), c"ids".as_ptr().cast_mut()), key);
                            if j >= 0 {
                                return DockPos {
                                    side: s,
                                    group: i,
                                    index: j,
                                };
                            }
                        }
                        i += 1;
                    }
                }
            }
            s += 1;
        }
    }
    return DockPos {
        side: -1i32,
        group: -1i32,
        index: -1i32,
    };
}

#[no_mangle]
pub unsafe extern "C" fn dock_visible(layout: *mut Json, index: i32) -> bool {
    let at0: DockPos = dock_find(layout, panel_id(index));
    return at0.side >= 0
        && !flag(dock_at(layout, at0.side), c"collapsed".as_ptr().cast_mut())
        && active_panel(at(groups_at(layout, at0.side), at0.group)) == index;
}

#[no_mangle]
pub unsafe extern "C" fn dock_width(layout: *mut Json, side: i32, width: i32) {
    setnum(
        dock_at(layout, side),
        c"width".as_ptr().cast_mut(),
        clamp(width as f64, 170.0f64, 640.0f64),
    );
}

unsafe fn remember_key(layout: *mut Json, key: *mut i8) {
    let known: *mut Json = get(layout, c"known".as_ptr().cast_mut());
    if locate(known, key) < 0 {
        push(known, string_value(key));
    }
}

unsafe fn add_panel(
    layout: *mut Json,
    side: i32,
    group: i32,
    key: *mut i8,
    target: i32,
    activate: bool,
) {
    let groups: *mut Json = groups_at(layout, side);
    let mut g: *mut Json = at(groups, group);
    if target == DOCK_END || g.is_null() {
        g = new_group(groups, -1i32);
    } else if target != DOCK_TAB {
        g = new_group(groups, group + ((target == DOCK_BELOW) as i32));
    }
    push(get(g, c"ids".as_ptr().cast_mut()), string_value(key));
    if (activate as i32) != 0 || (*text(g, c"active".as_ptr().cast_mut())) == 0 {
        setstr(g, c"active".as_ptr().cast_mut(), key);
    }
    if activate {
        setbool(
            dock_at(layout, side),
            c"collapsed".as_ptr().cast_mut(),
            false,
        );
    }
    unset(get(layout, c"last".as_ptr().cast_mut()), key);
    remember_key(layout, key);
}

unsafe fn remove_panel(layout: *mut Json, pos: DockPos, closest: bool) {
    let groups: *mut Json = groups_at(layout, pos.side);
    let g: *mut Json = at(groups, pos.group);
    let ids: *mut Json = get(g, c"ids".as_ptr().cast_mut());
    let active: bool = is(g, c"active".as_ptr().cast_mut(), str(at(ids, pos.index)));
    remove_at(ids, pos.index);
    if count(ids) == 0 {
        remove_at(groups, pos.group);
    } else if active {
        setstr(
            g,
            c"active".as_ptr().cast_mut(),
            str(at(
                ids,
                if (closest as i32) != 0 {
                    (fmin(pos.index as f64, (count(ids) - 1) as f64) as i32)
                } else {
                    0
                },
            )),
        );
    }
}

#[no_mangle]
pub unsafe extern "C" fn dock_show(layout: *mut Json, index: i32, show: bool) -> bool {
    let key: *mut i8 = panel_id(index);
    if (*key) == 0 || get(layout, c"docks".as_ptr().cast_mut()).is_null() {
        return false;
    }
    let pos: DockPos = dock_find(layout, key);
    if !show {
        if pos.side < 0 {
            return false;
        }
        remove_panel(layout, pos, true);
        let last: *mut Json = put(get(layout, c"last".as_ptr().cast_mut()), key, node(OBJECT));
        setstr(last, c"dock".as_ptr().cast_mut(), side_name(pos.side));
        setnum(last, c"group".as_ptr().cast_mut(), pos.group as f64);
    } else if pos.side < 0 {
        let last: *mut Json = get(get(layout, c"last".as_ptr().cast_mut()), key);
        let side: i32 = if !last.is_null() {
            (is(
                last,
                c"dock".as_ptr().cast_mut(),
                c"right".as_ptr().cast_mut(),
            ) as i32)
        } else {
            ((index != P_PALETTE) as i32)
        };
        let g: i32 = fmin(
            num(last, c"group".as_ptr().cast_mut()),
            (count(groups_at(layout, side)) - 1) as f64,
        ) as i32;
        add_panel(layout, side, g, key, DOCK_TAB, true);
    } else {
        let g: *mut Json = at(groups_at(layout, pos.side), pos.group);
        setstr(g, c"active".as_ptr().cast_mut(), key);
        setbool(
            dock_at(layout, pos.side),
            c"collapsed".as_ptr().cast_mut(),
            false,
        );
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn dock_move(
    layout: *mut Json,
    index: i32,
    side: i32,
    mut group: i32,
    target: i32,
) -> bool {
    let key: *mut i8 = panel_id(index);
    if (*key) == 0
        || side < 0
        || side > 1
        || target < DOCK_TAB
        || target > DOCK_END
        || groups_at(layout, side).is_null()
    {
        return false;
    }
    let pos: DockPos = dock_find(layout, key);
    if pos.side >= 0 {
        let only: bool = count(get(
            at(groups_at(layout, pos.side), pos.group),
            c"ids".as_ptr().cast_mut(),
        )) == 1;
        if pos.side == side
            && pos.group == group
            && target != DOCK_END
            && (target == DOCK_TAB || (only as i32) != 0)
        {
            return false;
        }
        remove_panel(layout, pos, false);
        if ((only as i32) != 0 && pos.side == side && pos.group < group) {
            group -= 1;
        }
    }
    add_panel(layout, side, group, key, target, true);
    return true;
}

unsafe fn valid_key(key: *mut i8) -> bool {
    return ((*key as i32) != 0 && strlen(key) <= 80usize);
}

#[no_mangle]
pub unsafe extern "C" fn dock_layout(mut raw: *mut Json) -> *mut Json {
    if num(raw, c"v".as_ptr().cast_mut()) != 1.0f64
        || get(raw, c"docks".as_ptr().cast_mut()).is_null()
        || (*get(raw, c"docks".as_ptr().cast_mut())).kind != OBJECT
    {
        raw = null_mut::<Json>();
    }
    let out: *mut Json = node(OBJECT);
    let docks: *mut Json = put(out, c"docks".as_ptr().cast_mut(), node(OBJECT));
    let known: *mut Json = put(out, c"known".as_ptr().cast_mut(), node(ARRAY));
    let last: *mut Json = put(out, c"last".as_ptr().cast_mut(), node(OBJECT));
    setnum(out, c"v".as_ptr().cast_mut(), 1.0f64);
    let prior: *mut Json = get(raw, c"known".as_ptr().cast_mut());
    if !prior.is_null() && (*prior).kind == ARRAY {
        {
            let mut i: i32 = 0;
            while i < count(prior) {
                {
                    let key: *mut i8 = str(at(prior, i));
                    if ((valid_key(key) as i32) != 0 && count(known) < 64) {
                        remember_key(out, key);
                    }
                }
                i += 1;
            }
        }
    }
    {
        let mut s: i32 = 0;
        'cycle2: while s < 2 {
            {
                let d: *mut Json = dock_at(raw, s);
                let copy0: *mut Json = put(docks, side_name(s), node(OBJECT));
                dock_width(
                    out,
                    s,
                    round(clamp(
                        number(
                            d,
                            c"width".as_ptr().cast_mut(),
                            (if s != 0 { 300 } else { 220 }) as f64,
                        ),
                        170.0f64,
                        640.0f64,
                    )) as i32,
                );
                setbool(
                    copy0,
                    c"collapsed".as_ptr().cast_mut(),
                    flag(d, c"collapsed".as_ptr().cast_mut()),
                );
                let groups: *mut Json = put(copy0, c"groups".as_ptr().cast_mut(), node(ARRAY));
                let source: *mut Json = get(d, c"groups".as_ptr().cast_mut());
                if source.is_null() || (*source).kind != ARRAY {
                    {
                        s += 1;
                        continue 'cycle2;
                    }
                }
                let mut total: i32 = 0;
                {
                    let mut i: i32 = 0;
                    'cycle3: while i < count(source) {
                        {
                            let g: *mut Json = at(source, i);
                            let ids: *mut Json = get(g, c"ids".as_ptr().cast_mut());
                            let mut dst: *mut Json = null_mut::<Json>();
                            if ids.is_null() || (*ids).kind != ARRAY {
                                {
                                    i += 1;
                                    continue 'cycle3;
                                }
                            }
                            {
                                let mut j: i32 = 0;
                                'cycle4: while j < count(ids) {
                                    {
                                        let key: *mut i8 = str(at(ids, j));
                                        if !valid_key(key)
                                            || total >= 48
                                            || dock_find(out, key).side >= 0
                                        {
                                            {
                                                j += 1;
                                                continue 'cycle4;
                                            }
                                        }
                                        if dst.is_null() {
                                            dst = new_group(groups, -1i32);
                                        }
                                        push(
                                            get(dst, c"ids".as_ptr().cast_mut()),
                                            string_value(key),
                                        );
                                        total += 1;
                                    }
                                    j += 1;
                                }
                            }
                            if !dst.is_null() {
                                let size: f64 = num(g, c"size".as_ptr().cast_mut());
                                if size > 0.05f64 && size < 20.0f64 {
                                    setnum(dst, c"size".as_ptr().cast_mut(), size);
                                }
                                let a: *mut Json = get(dst, c"ids".as_ptr().cast_mut());
                                let choice: *mut i8 = text(g, c"active".as_ptr().cast_mut());
                                setstr(
                                    dst,
                                    c"active".as_ptr().cast_mut(),
                                    if locate(a, choice) >= 0 {
                                        choice
                                    } else {
                                        str(at(a, 0))
                                    },
                                );
                            }
                        }
                        i += 1;
                    }
                }
            }
            s += 1;
        }
    }
    let previous: *mut Json = get(raw, c"last".as_ptr().cast_mut());
    if !previous.is_null() && (*previous).kind == OBJECT {
        {
            let mut i: i32 = 0;
            'cycle5: while i < count(previous) {
                {
                    let v0: *mut Json = at(previous, i);
                    if !valid_key((*v0).key)
                        || count(last) >= 64
                        || (!is(v0, c"dock".as_ptr().cast_mut(), c"left".as_ptr().cast_mut())
                            && !is(
                                v0,
                                c"dock".as_ptr().cast_mut(),
                                c"right".as_ptr().cast_mut(),
                            ))
                        || get(v0, c"group".as_ptr().cast_mut()).is_null()
                        || (*get(v0, c"group".as_ptr().cast_mut())).kind != NUMBER
                    {
                        {
                            i += 1;
                            continue 'cycle5;
                        }
                    }
                    let dest: *mut Json = put(last, (*v0).key, node(OBJECT));
                    setstr(
                        dest,
                        c"dock".as_ptr().cast_mut(),
                        text(v0, c"dock".as_ptr().cast_mut()),
                    );
                    setnum(
                        dest,
                        c"group".as_ptr().cast_mut(),
                        floor(clamp(
                            num(v0, c"group".as_ptr().cast_mut()),
                            0.0f64,
                            64.0f64,
                        )),
                    );
                }
                i += 1;
            }
        }
    }
    let mut defaults: [i32; 3] = [P_PALETTE, P_BROWSER, P_PROJECT];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[i32; 3]>() / size_of::<i32>()) as i32)) {
            {
                let p: i32 = defaults[i as usize];
                let key: *mut i8 = panel_id(p);
                if locate(known, key) < 0 && dock_find(out, key).side < 0 {
                    add_panel(out, (p != P_PALETTE) as i32, 0, key, DOCK_TAB, false);
                }
            }
            i += 1;
        }
    }
    {
        let mut p: i32 = 0;
        while p < PANEL_COUNT {
            remember_key(out, panel_id(p));
            p += 1;
        }
    }
    return out;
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
    layout: Cell<*mut Json>,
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
            layout: Cell::new(Default::default()),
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
        self.layout.set(Default::default());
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

unsafe fn position(h: *mut c_void, x: i32, y: i32, w: i32, height: i32, visible0: bool) {
    if h.is_null() {
        return;
    }
    if visible0 {
        MoveWindow(
            h,
            x,
            y,
            fmax(w as f64, 1.0f64) as i32,
            fmax(height as f64, 1.0f64) as i32,
            1,
        );
    }
    ShowWindow(h, if (visible0 as i32) != 0 { 8 } else { 0 });
}

unsafe fn apply_change(remember: bool) {
    let dock = DOCK.with(Rc::clone);
    if !dock.ready.get() {
        return;
    }
    app().side.set(true);
    setbool(app().prefs.get(), c"showSidebar".as_ptr().cast_mut(), true);
    if remember {
        let saved: *mut Json = put(
            app().prefs.get(),
            c"sideWindows".as_ptr().cast_mut(),
            copy(dock.layout.get()),
        );
        dock.stamp.set(json_stamp(0u64, saved));
        SetTimer(app().main.get(), 8u64, 300u32, None);
    }
    arrange_windows();
    if remember {
        update_ui();
    }
}

#[no_mangle]
pub unsafe extern "C" fn panel_visible(index: i32) -> bool {
    let dock = DOCK.with(Rc::clone);
    return (dock.ready.get() as i32) != 0
        && (app().side.get() as i32) != 0
        && (dock_visible(dock.layout.get(), index) as i32) != 0;
}

#[no_mangle]
pub unsafe extern "C" fn panel(index: i32) {
    let dock = DOCK.with(Rc::clone);
    if !dock.ready.get() || !dock_show(dock.layout.get(), index, true) {
        return;
    }
    apply_change(true);
    browser_refresh(index, true);
}

#[no_mangle]
pub unsafe extern "C" fn panel_reveal(index: i32, folder: *mut i8) {
    panel(index);
    if panel_visible(index) {
        browser_reveal(index, folder);
    }
}

#[no_mangle]
pub unsafe extern "C" fn panel_close(index: i32) {
    let dock = DOCK.with(Rc::clone);
    if (dock.ready.get() as i32) != 0 && (dock_show(dock.layout.get(), index, false) as i32) != 0 {
        apply_change(true);
    }
}

#[no_mangle]
pub unsafe extern "C" fn panel_width(index: i32, width: i32) {
    let dock = DOCK.with(Rc::clone);
    if !panel_visible(index) {
        return;
    }
    let pos: DockPos = dock_find(dock.layout.get(), panel_id(index));
    if pos.side >= 0
        && (width as f64)
            != num(
                dock_at(dock.layout.get(), pos.side),
                c"width".as_ptr().cast_mut(),
            )
    {
        dock_width(dock.layout.get(), pos.side, width);
        apply_change(true);
    }
}

unsafe fn restore_panels() {
    let dock = DOCK.with(Rc::clone);
    drop(dock.layout.get());
    dock.layout.set(dock_layout(null_mut::<Json>()));
    if is(
        app().prefs.get(),
        c"toolbarMode".as_ptr().cast_mut(),
        c"dropdown".as_ptr().cast_mut(),
    ) {
        dock_show(dock.layout.get(), P_PALETTE, false);
    }
    apply_change(true);
}

#[no_mangle]
pub unsafe extern "C" fn dock_command(cmd: i32) -> bool {
    let mut index: i32 = cmd - DOCK_FIRST;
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

#[no_mangle]
pub unsafe extern "C" fn dock_check(menu: *mut c_void) {
    let dock = DOCK.with(Rc::clone);
    if !dock.ready.get() || menu.is_null() {
        return;
    }
    {
        let mut p: i32 = 0;
        while p < PANEL_COUNT {
            CheckMenuItem(
                menu,
                (DOCK_FIRST + p) as u32,
                (0 | (if (panel_visible(p) as i32) != 0 { 8 } else { 0 })) as u32,
            );
            p += 1;
        }
    }
    CheckMenuItem(
        menu,
        TOOLS_PANEL as u32,
        (0 | (if (panel_visible(P_PALETTE) as i32) != 0 {
            8
        } else {
            0
        })) as u32,
    );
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

#[no_mangle]
pub unsafe extern "C" fn dock_input(m: *mut tagMSG) -> bool {
    let dock = DOCK.with(Rc::clone);
    if dock.mode.get() != 0 && (*m).message == 256u32 && (*m).wParam == 27u64 {
        stop_drag(false);
        return true;
    }
    return (dock.ready.get() as i32) != 0 && (browser_input(m) as i32) != 0;
}

unsafe fn window_menu(f: *mut Frame, p: i32, screen: tagPOINT) {
    let dock = DOCK.with(Rc::clone);
    let menu: *mut c_void = CreatePopupMenu();
    AppendMenuW(
        menu,
        (0 | (if (*f).side != 0 { 0 } else { (8 | 1) })) as u32,
        1u64,
        wide_ptr!("Dock Left"),
    );
    AppendMenuW(
        menu,
        (0 | (if (*f).side != 0 { (8 | 1) } else { 0 })) as u32,
        2u64,
        wide_ptr!("Dock Right"),
    );
    AppendMenuW(
        menu,
        (0 | (if ((*f).rail as i32) != 0 { 8 } else { 0 })) as u32,
        3u64,
        wide_ptr!("Auto Hide"),
    );
    AppendMenuW(menu, 2048u32, 0u64, null_mut::<u16>());
    if (*f).n > 1 {
        AppendMenuW(menu, 0u32, 6u64, wide_ptr!("Split Above"));
        AppendMenuW(menu, 0u32, 7u64, wide_ptr!("Split Below"));
    }
    if count(groups_at(dock.layout.get(), (*f).side)) > 1 {
        AppendMenuW(menu, 0u32, 8u64, wide_ptr!("Group with Other Tabs"));
    }
    AppendMenuW(menu, 0u32, 4u64, wide_ptr!("Close"));
    AppendMenuW(menu, 2048u32, 0u64, null_mut::<u16>());
    AppendMenuW(menu, 0u32, 5u64, wide_ptr!("Restore Side Windows"));
    let cmd: i32 = native_popup(menu, (256 | 2) as u32, screen.x, screen.y, app().main.get());
    DestroyMenu(menu);
    if cmd == 0 {
        return;
    }
    if cmd < 3 {
        dock_move(dock.layout.get(), p, cmd - 1, -1i32, DOCK_END);
    } else if cmd == 3 {
        setbool(
            dock_at(dock.layout.get(), (*f).side),
            c"collapsed".as_ptr().cast_mut(),
            !(*f).rail,
        );
    } else if cmd == 4 {
        dock_show(dock.layout.get(), p, false);
    } else if cmd == 5 {
        restore_panels();
        return;
    } else if cmd == 8 {
        dock_move(
            dock.layout.get(),
            p,
            (*f).side,
            if (*f).group == 0 { 1 } else { 0 },
            DOCK_TAB,
        );
    } else {
        dock_move(
            dock.layout.get(),
            p,
            (*f).side,
            (*f).group,
            if cmd == 6 { DOCK_ABOVE } else { DOCK_BELOW },
        );
    }
    apply_change(true);
}

unsafe fn drop_border() {
    let dock = DOCK.with(Rc::clone);
    if IsRectEmpty(dock.drop.as_ptr()) == 0 && IsWindowVisible(app().main.get()) != 0 {
        let dc: *mut c_void = GetDCEx(app().main.get(), null_mut::<c_void>(), (2 | 32) as u32);
        if !dc.is_null() {
            DrawFocusRect(dc, dock.drop.as_ptr());
            ReleaseDC(app().main.get(), dc);
        }
    }
}

unsafe fn drag_target(pt: tagPOINT) {
    let dock = DOCK.with(Rc::clone);
    drop_border();
    SetRectEmpty(dock.drop.as_ptr());
    dock.dst_side.set(-1i32);
    if PtInRect(dock.bounds.as_ptr(), pt) == 0 {
        return;
    }
    {
        let mut i: i32 = 0;
        'cycle1: while i < dock.count.get() {
            {
                let f: *mut Frame = dock.frames[i as usize].as_ptr();
                if PtInRect(&raw mut (*f).area, pt) == 0 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                dock.dst_side.set((*f).side);
                dock.dst_group.set((*f).group);
                dock.drop.set((*f).area);
                let height: i32 = (*f).area.bottom - (*f).area.top;
                if pt.y < (*f).area.top + height / 4 {
                    dock.dst_kind.set(DOCK_ABOVE);
                    {
                        let next = height / 2;
                        dock.drop.update(|mut state| {
                            state.bottom -= next;
                            state
                        });
                    };
                } else if pt.y > (*f).area.bottom - height / 4 {
                    dock.dst_kind.set(DOCK_BELOW);
                    {
                        let next = height / 2;
                        dock.drop.update(|mut state| {
                            state.top += next;
                            state
                        });
                    };
                } else {
                    dock.dst_kind.set(DOCK_TAB);
                }
                break 'cycle1;
            }
            i += 1;
        }
    }
    if dock.dst_side.get() < 0
        && (pt.x <= dock.bounds.get().left + ui_px(48)
            || pt.x >= dock.bounds.get().right - ui_px(48))
    {
        dock.dst_side.set(
            if pt.x <= (dock.bounds.get().left + dock.bounds.get().right) / 2 {
                0
            } else {
                1
            },
        );
        dock.dst_group.set(-1i32);
        dock.dst_kind.set(DOCK_END);
        dock.drop.set(dock.bounds.get());
        if dock.dst_side.get() == 0 {
            {
                let next = dock.drop.get().left + ui_px(170);
                dock.drop.update(|mut state| {
                    state.right = next;
                    state
                });
            };
        } else {
            {
                let next = dock.drop.get().right - ui_px(170);
                dock.drop.update(|mut state| {
                    state.left = next;
                    state
                });
            };
        }
    }
    drop_border();
}

unsafe fn start_drag(h: *mut c_void, mode: i32, index: i32, pt: tagPOINT) {
    let dock = DOCK.with(Rc::clone);
    if dock.mode.get() != 0 || index < 0 {
        return;
    }
    dock.mode.set(mode);
    dock.dragging.set(0);
    dock.start.set(pt);
    dock.subject.set(index);
    dock.dst_side.set(-1i32);
    if mode == DRAG_WIDTH {
        dock.initial.set(num(
            dock_at(dock.layout.get(), index),
            c"width".as_ptr().cast_mut(),
        ) as i32);
    }
    if mode == DRAG_HEIGHT {
        let a: *mut Frame = dock.frames[index as usize].as_ptr();
        let b: *mut Frame = a.offset(1isize);
        let groups: *mut Json = groups_at(dock.layout.get(), (*a).side);
        dock.initial.set((*a).area.bottom - (*a).area.top);
        dock.weights.as_array_of_cells()[0]
            .set(num(at(groups, (*a).group), c"size".as_ptr().cast_mut()));
        dock.weights.as_array_of_cells()[1]
            .set(num(at(groups, (*b).group), c"size".as_ptr().cast_mut()));
    }
    SetCapture(h);
}

unsafe fn move_drag(pt: tagPOINT) {
    let dock = DOCK.with(Rc::clone);
    let dx: i32 = pt.x - dock.start.get().x;
    let dy: i32 = pt.y - dock.start.get().y;
    if dock.mode.get() == DRAG_TITLE {
        if dock.dragging.get() == 0 && abs(dx) + abs(dy) < ui_px(6) {
            return;
        }
        dock.dragging.set(1);
        drag_target(pt);
        SetCursor(LoadCursorW(
            null_mut::<c_void>(),
            (if dock.dst_side.get() < 0 {
                ((32648u16 as u64) as *mut u16)
            } else {
                ((32646u16 as u64) as *mut u16)
            }),
        ));
    } else if dock.mode.get() == DRAG_WIDTH {
        dock_width(
            dock.layout.get(),
            dock.subject.get(),
            dock.initial.get() + ui_units(if dock.subject.get() != 0 { (-dx) } else { dx }),
        );
        apply_change(false);
    } else if dock.mode.get() == DRAG_HEIGHT {
        let a: *mut Frame = dock.frames[dock.subject.get() as usize].as_ptr();
        let b: *mut Frame = a.offset(1isize);
        let h: i32 = (*b).area.bottom - (*a).area.top - ui_px(5);
        if h < ui_px(80) {
            return;
        }
        let share: f64 = clamp(
            (dock.initial.get() + dy) as f64,
            fmin(ui_px(80) as f64, (h as f64) * 0.3f64),
            (h as f64) - fmin(ui_px(80) as f64, (h as f64) * 0.3f64),
        ) / (h as f64);
        let total: f64 = dock.weights.get()[0] + dock.weights.get()[1];
        let groups: *mut Json = groups_at(dock.layout.get(), (*a).side);
        setnum(
            at(groups, (*a).group),
            c"size".as_ptr().cast_mut(),
            clamp(total * share, 0.051f64, 19.99f64),
        );
        setnum(
            at(groups, (*b).group),
            c"size".as_ptr().cast_mut(),
            clamp(total * (1.0f64 - share), 0.051f64, 19.99f64),
        );
        apply_change(false);
    }
}

unsafe fn stop_drag(mut commit0: bool) {
    let dock = DOCK.with(Rc::clone);
    let mode: i32 = dock.mode.get();
    if mode == 0 {
        return;
    }
    if mode == DRAG_TITLE {
        drop_border();
        SetRectEmpty(dock.drop.as_ptr());
        if (commit0 as i32) != 0 && dock.dragging.get() != 0 && dock.dst_side.get() >= 0 {
            dock_move(
                dock.layout.get(),
                dock.subject.get(),
                dock.dst_side.get(),
                dock.dst_group.get(),
                dock.dst_kind.get(),
            );
        } else if (commit0 as i32) != 0 && dock.dragging.get() == 0 {
            dock_show(dock.layout.get(), dock.subject.get(), true);
        } else {
            commit0 = false;
        }
    } else if !commit0 {
        if mode == DRAG_WIDTH {
            dock_width(dock.layout.get(), dock.subject.get(), dock.initial.get());
        } else {
            let a: *mut Frame = dock.frames[dock.subject.get() as usize].as_ptr();
            let b: *mut Frame = a.offset(1isize);
            let groups: *mut Json = groups_at(dock.layout.get(), (*a).side);
            setnum(
                at(groups, (*a).group),
                c"size".as_ptr().cast_mut(),
                dock.weights.get()[0],
            );
            setnum(
                at(groups, (*b).group),
                c"size".as_ptr().cast_mut(),
                dock.weights.get()[1],
            );
        }
        apply_change(false);
    }
    dock.mode.set(0);
    dock.dragging.set(0);
    if !GetCapture().is_null() {
        ReleaseCapture();
    }
    if commit0 {
        apply_change(true);
    }
}

unsafe fn handle_drag(h: *mut c_void, msg: u32, pt: tagPOINT) -> bool {
    let dock = DOCK.with(Rc::clone);
    if dock.mode.get() == 0 {
        return false;
    }
    if msg == 533u32 || msg == 31u32 {
        stop_drag(false);
        return true;
    }
    if h != GetCapture() {
        return false;
    }
    if msg == 512u32 {
        move_drag(pt);
        return true;
    }
    if msg == 514u32 {
        stop_drag(true);
        return true;
    }
    return false;
}

unsafe extern "C" fn sash_proc(
    h: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    sid: u64,
    ref_: u64,
) -> i64 {
    let width: bool = sid == 1u64;
    let mut pt: tagPOINT = tagPOINT {
        x: ((((lp as u64) & 65535u64) as u16) as i16) as i32,
        y: (((((lp as u64) >> 16) & 65535u64) as u16) as i16) as i32,
    };
    if msg == 513u32 || msg == 512u32 {
        MapWindowPoints(h, app().main.get(), &raw mut pt, 1u32);
        if msg == 513u32 {
            start_drag(
                h,
                if (width as i32) != 0 {
                    DRAG_WIDTH
                } else {
                    DRAG_HEIGHT
                },
                ref_ as i32,
                pt,
            );
            return 0i64;
        }
    }
    if handle_drag(h, msg, pt) {
        return 0i64;
    }
    return sash_default(h, msg, wp, lp, width);
}

unsafe fn tab_hit(f: *mut Frame, h: *mut c_void, pt: tagPOINT) -> i32 {
    if h != (*f).tabs {
        return (*f).active;
    }
    let mut hit: tagTCHITTESTINFO = tagTCHITTESTINFO {
        pt: pt,
        ..Default::default()
    };
    let i: i32 = SendMessageW(h, (4864 + 13) as u32, 0u64, &raw mut hit as i64) as i32;
    return (if i >= 0 && i < (*f).n {
        (*f).ids[i as usize]
    } else {
        (-1i32)
    });
}

unsafe extern "C" fn dock_drag(
    h: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    sid: u64,
    ref_: u64,
) -> i64 {
    sid;
    let f: *mut Frame = ref_ as *mut Frame;
    let mut pt: tagPOINT = tagPOINT {
        x: ((((lp as u64) & 65535u64) as u16) as i16) as i32,
        y: (((((lp as u64) >> 16) & 65535u64) as u16) as i16) as i32,
    };
    let mut p: i32 = (*f).active;
    if msg == 123u32 {
        if pt.x == (-1i32) && pt.y == (-1i32) {
            GetCursorPos(&raw mut pt);
        } else {
            let mut local: tagPOINT = pt;
            ScreenToClient(h, &raw mut local);
            p = tab_hit(f, h, local);
        }
        if p >= 0 {
            window_menu(f, p, pt);
        }
        return 0i64;
    }
    if msg == 513u32 || msg == 519u32 || msg == 512u32 {
        p = tab_hit(f, h, pt);
        MapWindowPoints(h, app().main.get(), &raw mut pt, 1u32);
        if msg == 519u32 && p >= 0 {
            panel_close(p);
            return 0i64;
        }
        if msg == 513u32 && p >= 0 {
            start_drag(h, DRAG_TITLE, p, pt);
            return 0i64;
        }
    }
    if handle_drag(h, msg, pt) {
        return 0i64;
    }
    return DefSubclassProc(h, msg, wp, lp);
}

const RAIL_TAB: i32 = 20;
unsafe fn label_font(side: i32) -> *mut c_void {
    let mut font: tagLOGFONTW = tagLOGFONTW::default();
    GetObjectW(
        app().font.get(),
        (size_of::<tagLOGFONTW>() as i32),
        &raw mut font as *mut c_void,
    );
    font.lfEscapement = {
        let value = if side != 0 { (-900i32) } else { 900 };
        font.lfOrientation = value;
        value
    };
    font.lfHeight = -ui_px(12);
    return CreateFontIndirectW(&raw mut font);
}

unsafe fn draw_rail(f: *mut Frame, p: i32, d: *mut tagDRAWITEMSTRUCT) {
    let dock = DOCK.with(Rc::clone);
    let mut r: tagRECT = (*d).rcItem;
    let dc: *mut c_void = (*d).hDC;
    let saved: i32 = SaveDC(dc);
    SetDCBrushColor(dc, ui_colors().border);
    FillRect(dc, &raw mut r, GetStockObject(18));
    InflateRect(&raw mut r, -ui_px(1), -ui_px(1));
    SetDCBrushColor(
        dc,
        if ((*d).itemState & 1u32) != 0 {
            ui_colors().pressed
        } else {
            (if (*d).hwndItem == dock.hot.get() {
                ui_colors().hover
            } else {
                ui_colors().inactive
            })
        },
    );
    FillRect(dc, &raw mut r, GetStockObject(18));
    if ((*d).itemState & 16u32) != 0 {
        DrawFocusRect(dc, &raw mut r);
    }
    let height: i32 = r.bottom - r.top;
    if height >= ui_px(16) {
        let mut key: [i8; 80] = [0; 80];
        snprintf(
            &raw mut key as *mut i8,
            size_of::<[i8; 80]>(),
            c"window.side.%s".as_ptr().cast_mut(),
            panel_id(p),
        );
        let y: i32 = if height < ui_px(32) {
            (((r.top + r.bottom) - ui_px(16)) / 2)
        } else {
            (if (*f).side != 0 {
                (r.top + ui_px(5))
            } else {
                (r.bottom - ui_px(21))
            })
        };
        draw_action_icon(
            dc,
            ((r.left + r.right) - ui_px(16)) / 2,
            y,
            &raw mut key as *mut i8,
        );
    }
    if height >= ui_px(40) {
        let font: *mut c_void = label_font((*f).side);
        if !font.is_null() {
            SelectObject(dc, font);
            SetBkMode(dc, 1);
            SetTextColor(dc, ui_colors().text);
            SetTextAlign(dc, (0 | 0) as u32);
            let label: *mut u16 = panel_title(p);
            let mut extent: tagSIZE = tagSIZE::default();
            let n: i32 = lstrlenW(label);
            GetTextExtentPoint32W(dc, label, n, &raw mut extent);
            let x: i32 = (r.left
                + r.right
                + (if (*f).side != 0 {
                    extent.cy
                } else {
                    (-extent.cy)
                }))
                / 2;
            let y: i32 = if (*f).side != 0 {
                (r.top + ui_px(25))
            } else {
                (r.bottom - ui_px(25))
            };
            ExtTextOutW(
                dc,
                x,
                y,
                4u32,
                &raw mut r,
                label,
                n as u32,
                null_mut::<i32>(),
            );
            RestoreDC(dc, saved);
            DeleteObject(font);
            return;
        }
    }
    RestoreDC(dc, saved);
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
    let f: *mut Frame = ref_ as *mut Frame;
    let p: i32 = sid as i32;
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
        let mut pt: tagPOINT = tagPOINT {
            x: ((((lp as u64) & 65535u64) as u16) as i16) as i32,
            y: (((((lp as u64) >> 16) & 65535u64) as u16) as i16) as i32,
        };
        if pt.x == (-1i32) && pt.y == (-1i32) {
            pt = tagPOINT::default();
            ClientToScreen(h, &raw mut pt);
        }
        window_menu(f, p, pt);
        return 0i64;
    }
    if msg == 519u32 {
        panel_close(p);
        return 0i64;
    }
    return DefSubclassProc(h, msg, wp, lp);
}

unsafe fn display_rail(f: *mut Frame, w: i32, h: i32) {
    let mut show: [bool; 12] = [false; 12];
    let mut top: i32 = ui_px(2);
    if (*f).rail {
        {
            let mut i: i32 = 0;
            'cycle1: while i < (*f).n {
                {
                    let p: i32 = (*f).ids[i as usize];
                    show[p as usize] = true;
                    let mut button: *mut c_void = (*f).buttons[p as usize];
                    if button.is_null() {
                        button = {
                            let value = control(
                                (*f).host,
                                wide_ptr!("BUTTON"),
                                panel_title(p),
                                (11 | 65536) as u32,
                                RAIL_TAB + p,
                            );
                            (*f).buttons[p as usize] = value;
                            value
                        };
                        if button.is_null() {
                            {
                                i += 1;
                                continue 'cycle1;
                            }
                        }
                        SetWindowSubclass(button, rail_proc, p as u64, f as u64);
                        theme_control(button);
                        control_tip((*f).tips, (*f).host, button, panel_title(p));
                    }
                    let span: i32 = fmin(
                        ui_px(36 + 7 * lstrlenW(panel_title(p))) as f64,
                        ((h - top) / ((*f).n - i)) as f64,
                    ) as i32;
                    position(
                        button,
                        ui_px(1),
                        top,
                        w - ui_px(2),
                        span - ui_px(2),
                        span > ui_px(2),
                    );
                    top += span;
                }
                i += 1;
            }
        }
    }
    {
        let mut i: i32 = 0;
        while i < PANEL_COUNT {
            if !(*f).buttons[i as usize].is_null() && !show[i as usize] {
                ShowWindow((*f).buttons[i as usize], 0);
            }
            i += 1;
        }
    }
}

unsafe extern "C" fn dock_host(
    h: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    sid: u64,
    ref_: u64,
) -> i64 {
    let dock = DOCK.with(Rc::clone);
    sid;
    let f: *mut Frame = ref_ as *mut Frame;
    if (msg == 43u32
        && wp >= (RAIL_TAB as u64)
        && wp < ((RAIL_TAB + PANEL_COUNT) as u64)
        && lp != 0)
    {
        draw_rail(f, (wp as i32) - RAIL_TAB, lp as *mut tagDRAWITEMSTRUCT);
        return 1i64;
    }
    if msg == 273u32 && !dock.arranging.get() {
        let p: i32 = (((wp & 65535u64) as u16) as i32) - RAIL_TAB;
        if (((*f).rail as i32) != 0
            && p >= 0
            && p < PANEL_COUNT
            && (lp as *mut c_void) == (*f).buttons[p as usize]
            && ((((wp >> 16) & 65535u64) as u16) as i32) == 0)
        {
            panel(p);
            return 0i64;
        }
        if (lp as *mut c_void) == (*f).close {
            panel_close((*f).active);
            return 0i64;
        }
        if (lp as *mut c_void) == (*f).hide {
            setbool(
                dock_at(dock.layout.get(), (*f).side),
                c"collapsed".as_ptr().cast_mut(),
                !(*f).rail,
            );
            apply_change(true);
            return 0i64;
        }
    }
    if msg == 78u32 && !dock.arranging.get() {
        let n: *mut tagNMHDR = lp as *mut tagNMHDR;
        if (*n).hwndFrom == (*f).tabs && (*n).code == (-551i32 as u32) {
            let index: i32 = SendMessageW((*f).tabs, (4864 + 11) as u32, 0u64, 0i64) as i32;
            if index >= 0 && index < (*f).n {
                panel((*f).ids[index as usize]);
            }
            return 0i64;
        }
    }
    return DefSubclassProc(h, msg, wp, lp);
}

unsafe fn make_frame(index: i32) {
    let dock = DOCK.with(Rc::clone);
    let f: *mut Frame = dock.frames[index as usize].as_ptr();
    if !(*f).host.is_null() {
        return;
    }
    (*f).host = control(
        app().main.get(),
        wide_ptr!("STATIC"),
        wide_ptr!(""),
        (33554432 | 256) as u32,
        0,
    );
    SetWindowSubclass((*f).host, dock_host, 1u64, f as u64);
    (*f).title = control(
        (*f).host,
        wide_ptr!("STATIC"),
        wide_ptr!(""),
        ((((512 | 256) | 16384) | 12) | 128) as u32,
        1,
    );
    (*f).tabs = control(
        (*f).host,
        wide_ptr!("SysTabControl32"),
        wide_ptr!(""),
        (0 | 32768) as u32,
        2,
    );
    SendMessageW(
        (*f).tabs,
        (4864 + 43) as u32,
        0u64,
        (((((((5u64 & 65535u64) as u16) as u32) | ((((3u64 & 65535u64) as u16) as u32) << 16))
            as i32) as u32) as i64),
    );
    SetWindowSubclass((*f).title, dock_drag, 1u64, f as u64);
    SetWindowSubclass((*f).tabs, dock_drag, 1u64, f as u64);
    (*f).close = control((*f).host, wide_ptr!("BUTTON"), wide_ptr!("×"), 0u32, 3);
    (*f).hide = control((*f).host, wide_ptr!("BUTTON"), wide_ptr!(""), 0u32, 4);
    (*f).tips = CreateWindowExW(
        0u32,
        wide_ptr!("tooltips_class32"),
        null_mut::<u16>(),
        2147483648u32 | 1u32,
        2147483648u32 as i32,
        2147483648u32 as i32,
        2147483648u32 as i32,
        2147483648u32 as i32,
        (*f).host,
        null_mut::<c_void>(),
        app().instance.get(),
        null_mut::<c_void>(),
    );
    control_tip((*f).tips, (*f).host, (*f).close, wide_ptr!("Close"));
    control_tip(
        (*f).tips,
        (*f).host,
        (*f).hide,
        wide_ptr!("Auto Hide (collapse to the edge)"),
    );
    (*f).split = control(
        app().main.get(),
        wide_ptr!("STATIC"),
        wide_ptr!(""),
        256u32,
        0,
    );
    SetWindowSubclass((*f).split, sash_proc, 2u64, index as u64);
    theme_apply((*f).host);
}

unsafe fn layout_tabs(f: *mut Frame, g: *mut Json) {
    let ids: *mut Json = get(g, c"ids".as_ptr().cast_mut());
    let mut n: i32 = 0;
    let mut active: i32 = 0;
    let mut prev: i32 = SendMessageW((*f).tabs, (4864 + 4) as u32, 0u64, 0i64) as i32;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(ids) {
            {
                let p: i32 = panel_number(str(at(ids, i)));
                if p < 0 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if p == (*f).active {
                    active = n;
                }
                if n >= prev || (*f).ids[n as usize] != p {
                    let mut item: tagTCITEMW = tagTCITEMW {
                        mask: 1u32,
                        pszText: PANELS[p as usize].label,
                        ..Default::default()
                    };
                    SendMessageW(
                        (*f).tabs,
                        (if n >= prev { (4864 + 62) } else { (4864 + 61) }) as u32,
                        n as u64,
                        &raw mut item as i64,
                    );
                }
                (*f).ids[{
                    let old = n;
                    n += 1;
                    old
                } as usize] = p;
            }
            i += 1;
        }
    }
    while prev > n {
        (SendMessageW(
            (*f).tabs,
            (4864 + 8) as u32,
            {
                prev -= 1;
                prev
            } as u64,
            0i64,
        ) as i32);
    }
    (*f).n = n;
    if (SendMessageW((*f).tabs, (4864 + 11) as u32, 0u64, 0i64) as i32) != active {
        (SendMessageW((*f).tabs, (4864 + 12) as u32, active as u64, 0i64) as i32);
    }
}

unsafe fn layout_frame(
    index: i32,
    group: *mut Json,
    side: i32,
    g: i32,
    mut r: tagRECT,
    rail: bool,
    divider: bool,
) {
    let dock = DOCK.with(Rc::clone);
    make_frame(index);
    let f: *mut Frame = dock.frames[index as usize].as_ptr();
    (*f).area = r;
    (*f).active = active_panel(group);
    (*f).side = side;
    (*f).group = g;
    (*f).rail = rail;
    layout_tabs(f, group);
    let w: i32 = r.right - r.left;
    let h: i32 = r.bottom - r.top;
    let top: i32 = if (rail as i32) != 0 {
        ui_px(25)
    } else {
        (fmin(
            h as f64,
            (if (*f).n > 1 { ui_px(53) } else { ui_px(26) }) as f64,
        ) as i32)
    };
    SetWindowTextW((*f).title, panel_title((*f).active));
    SetWindowTextW(
        (*f).hide,
        if side != 0 {
            wide_ptr!("›")
        } else {
            wide_ptr!("‹")
        },
    );
    position((*f).title, ui_px(5), 0, w - ui_px(59), ui_px(25), !rail);
    position(
        (*f).close,
        w - ui_px(25),
        ui_px(1),
        ui_px(23),
        ui_px(23),
        !rail,
    );
    position(
        (*f).hide,
        w - ui_px(50),
        ui_px(1),
        ui_px(23),
        ui_px(23),
        !rail,
    );
    display_rail(f, w, h);
    position(
        (*f).tabs,
        ui_px(1),
        ui_px(26),
        w - ui_px(2),
        ui_px(27),
        !rail && (*f).n > 1,
    );
    position(
        (*f).host,
        r.left,
        r.top,
        w,
        if (rail as i32) != 0 { h } else { top },
        true,
    );
    position(
        (*f).split,
        r.left,
        r.bottom,
        w,
        ui_px(5),
        !rail && (divider as i32) != 0,
    );
    if !rail && w > 0 && h > top {
        r.top += top;
        let p: i32 = (*f).active;
        browser_init(p, app().main.get());
        browser_position(p, r, true);
        if !dock.shown.get()[p as usize] {
            browser_refresh(p, true);
        }
        dock.shown.as_array_of_cells()[p as usize].set(true);
    }
}

unsafe fn dock_sections(groups: *mut Json, indexes: *mut i32, weight: *mut f64) -> i32 {
    let mut n: i32 = 0;
    (*weight) = 0.0f64;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(groups) {
            {
                let g: *mut Json = at(groups, i);
                if active_panel(g) < 0 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                (*indexes.offset({
                    let old = n;
                    n += 1;
                    old
                } as isize)) = i;
                *weight += num(g, c"size".as_ptr().cast_mut());
            }
            i += 1;
        }
    }
    return n;
}

unsafe fn read_layout() {
    let dock = DOCK.with(Rc::clone);
    let saved: *mut Json = get(app().prefs.get(), c"sideWindows".as_ptr().cast_mut());
    let stamp: u64 = json_stamp(0u64, saved);
    if !dock.layout.get().is_null() && stamp == dock.stamp.get() {
        return;
    }
    dock.stamp.set(stamp);
    drop(dock.layout.get());
    dock.layout.set(dock_layout(saved));
    if is(
        app().prefs.get(),
        c"toolbarMode".as_ptr().cast_mut(),
        c"dropdown".as_ptr().cast_mut(),
    ) {
        dock_show(dock.layout.get(), P_PALETTE, false);
    }
}

#[no_mangle]
pub unsafe extern "C" fn dock_arrange(mut area: tagRECT) -> tagRECT {
    let dock = DOCK.with(Rc::clone);
    if !dock.ready.get() || (dock.arranging.get() as i32) != 0 {
        return area;
    }
    dock.arranging.set(true);
    read_layout();
    dock.bounds.set(area);
    let mut n: [i32; 2] = [0; 2];
    let mut groups: [[i32; 12]; 2] = [[0; 12]; 2];
    let mut widths: [i32; 2] = [0; 2];
    let height: i32 = fmax(1.0f64, (area.bottom - area.top) as f64) as i32;
    let mut weight: [f64; 2] = [0.0; 2];
    let mut rail: [bool; 2] = [false; 2];
    let mut visible0: [bool; 12] = [false; 12];
    if app().side.get() {
        {
            let mut i: i32 = 0;
            while i < 2 {
                {
                    let d: *mut Json = dock_at(dock.layout.get(), i);
                    n[i as usize] = dock_sections(
                        get(d, c"groups".as_ptr().cast_mut()),
                        (&raw mut groups as *mut [i32; 12]).offset(i as isize) as *mut i32,
                        (&raw mut weight as *mut f64).offset(i as isize),
                    );
                    rail[i as usize] = flag(d, c"collapsed".as_ptr().cast_mut());
                    widths[i as usize] = if n[i as usize] != 0 {
                        ui_px(if (rail[i as usize] as i32) != 0 {
                            26
                        } else {
                            (5 + (num(d, c"width".as_ptr().cast_mut()) as i32))
                        })
                    } else {
                        0
                    };
                }
                i += 1;
            }
        }
        let space: i32 = fmax(0.0f64, (area.right - area.left - ui_px(175)) as f64) as i32;
        if widths[0] + widths[1] > space {
            {
                let mut i: i32 = 0;
                while i < 2 {
                    if widths[i as usize] != 0 && !rail[i as usize] {
                        widths[i as usize] = fmin(
                            widths[i as usize] as f64,
                            fmax(ui_px(175) as f64, (space - widths[(1 - i) as usize]) as f64),
                        ) as i32;
                    }
                    i += 1;
                }
            }
            {
                let mut i: i32 = 0;
                while (i < 2 && widths[0] + widths[1] > space) {
                    if widths[i as usize] != 0 {
                        rail[i as usize] = true;
                        widths[i as usize] = ui_px(26);
                    }
                    i += 1;
                }
            }
            {
                let mut i: i32 = 0;
                while (i < 2 && widths[0] + widths[1] > space) {
                    widths[i as usize] = 0;
                    i += 1;
                }
            }
        }
    }
    dock.count.set(0);
    {
        let mut i: i32 = 0;
        'cycle5: while i < 2 {
            {
                let w: i32 = widths[i as usize];
                let x: i32 = if i != 0 { (area.right - w) } else { area.left };
                let edge: i32 = if w != 0 && !rail[i as usize] {
                    ui_px(5)
                } else {
                    0
                };
                position(
                    dock.edges.get()[i as usize],
                    if i != 0 { x } else { ((x + w) - edge) },
                    area.top,
                    edge,
                    height,
                    edge > 0,
                );
                if w == 0 {
                    {
                        i += 1;
                        continue 'cycle5;
                    }
                }
                let left: i32 = x + (if i != 0 { edge } else { 0 });
                let right: i32 = (left + w) - edge;
                let mut top: i32 = area.top;
                if rail[i as usize] {
                    weight[i as usize] = 0.0f64;
                    {
                        let mut j: i32 = 0;
                        while (j < n[i as usize]) {
                            weight[i as usize] += count(get(
                                at(
                                    groups_at(dock.layout.get(), i),
                                    *((&raw mut groups as *mut [i32; 12]).offset(i as isize)
                                        as *mut i32)
                                        .offset(j as isize),
                                ),
                                c"ids".as_ptr().cast_mut(),
                            )) as f64;
                            j += 1;
                        }
                    }
                }
                let gap: i32 = if (rail[i as usize] as i32) != 0 {
                    0
                } else {
                    ui_px(5)
                };
                let min_height: i32 = fmin(
                    ui_px(120) as f64,
                    fmax(
                        0.0f64,
                        ((height - (n[i as usize] - 1) * gap) / n[i as usize]) as f64,
                    ),
                ) as i32;
                let mut available: i32 =
                    fmax(0.0f64, (height - (n[i as usize] - 1) * gap) as f64) as i32;
                let mut remaining: f64 = weight[i as usize];
                {
                    let mut j: i32 = 0;
                    while (j < n[i as usize]) {
                        {
                            let k: i32 = *((&raw mut groups as *mut [i32; 12]).offset(i as isize)
                                as *mut i32)
                                .offset(j as isize);
                            let group: *mut Json = at(groups_at(dock.layout.get(), i), k);
                            let share: f64 = if (rail[i as usize] as i32) != 0 {
                                (count(get(group, c"ids".as_ptr().cast_mut())) as f64)
                            } else {
                                num(group, c"size".as_ptr().cast_mut())
                            };
                            let h: i32 = if j + 1 == n[i as usize] {
                                available
                            } else {
                                (clamp(
                                    round(((available as f64) * share) / remaining),
                                    min_height as f64,
                                    (available - min_height * (n[i as usize] - j - 1)) as f64,
                                ) as i32)
                            };
                            layout_frame(
                                {
                                    let old = dock.count.get();
                                    {
                                        let next = 1;
                                        dock.count.update(|mut state| {
                                            state += next;
                                            state
                                        });
                                    };
                                    old
                                },
                                group,
                                i,
                                k,
                                tagRECT {
                                    left: left,
                                    top: top,
                                    right: right,
                                    bottom: top + h,
                                },
                                rail[i as usize],
                                (j + 1 < n[i as usize]),
                            );
                            let p: i32 = active_panel(group);
                            visible0[p as usize] = !rail[i as usize]
                                && h > (if dock.frames[(dock.count.get() - 1) as usize].get().n > 1
                                {
                                    53
                                } else {
                                    26
                                });
                            available -= h;
                            top += h + gap;
                            remaining -= share;
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = dock.count.get();
        while i < PANEL_COUNT {
            {
                let f: *mut Frame = dock.frames[i as usize].as_ptr();
                if !(*f).host.is_null() {
                    ShowWindow((*f).host, 0);
                }
                if !(*f).split.is_null() {
                    ShowWindow((*f).split, 0);
                }
            }
            i += 1;
        }
    }
    {
        let mut p: i32 = 0;
        while p < PANEL_COUNT {
            {
                if !visible0[p as usize] && (dock.shown.get()[p as usize] as i32) != 0 {
                    browser_position(p, tagRECT::default(), false);
                }
                dock.shown.as_array_of_cells()[p as usize].set(visible0[p as usize]);
            }
            p += 1;
        }
    }
    area.left += widths[0];
    area.right -= widths[1];
    dock.arranging.set(false);
    return area;
}

#[no_mangle]
pub unsafe extern "C" fn dock_dispose() {
    let dock = DOCK.with(Rc::clone);
    if !dock.ready.replace(false) {
        return;
    }
    let _busy = EditorGuard::enter();
    stop_drag(false);
    KillTimer(app().main.get(), 8u64);
    dock.ready.set(false);
    browser_dispose();
    {
        let mut i: i32 = 0;
        while i < PANEL_COUNT {
            {
                if !dock.frames[i as usize].get().host.is_null() {
                    DestroyWindow(dock.frames[i as usize].get().host);
                }
                if !dock.frames[i as usize].get().split.is_null() {
                    DestroyWindow(dock.frames[i as usize].get().split);
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < 2 {
            if !dock.edges.get()[i as usize].is_null() {
                DestroyWindow(dock.edges.get()[i as usize]);
            }
            i += 1;
        }
    }
    drop(dock.layout.get());
    dock.reset();
}

#[no_mangle]
pub unsafe extern "C" fn dock_init() {
    let dock = DOCK.with(Rc::clone);
    dock_dispose();
    read_layout();
    {
        let mut i: i32 = 0;
        while i < 2 {
            {
                dock.edges.as_array_of_cells()[i as usize].set(control(
                    app().main.get(),
                    wide_ptr!("STATIC"),
                    wide_ptr!(""),
                    256u32,
                    0,
                ));
                SetWindowSubclass(dock.edges.get()[i as usize], sash_proc, 1u64, i as u64);
            }
            i += 1;
        }
    }
    dock.ready.set(true);
}
