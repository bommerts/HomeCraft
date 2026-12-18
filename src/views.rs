use crate::*;
// The plan owns slot zero. Visual order is independent of activation order.

unsafe fn index_in(order: *mut i32, n: i32, slot: i32) -> i32 {
    {
        let mut i: i32 = 0;
        while i < n {
            if (*order.offset(i as isize)) == slot {
                return i;
            }
            i += 1;
        }
    }
    return -1i32;
}

unsafe fn remove_slot(order: *mut i32, n: i32, pos: i32) {
    memmove(
        order.offset(pos as isize) as *mut c_void,
        order.offset(pos as isize).offset(1isize) as *mut c_void,
        (((n - pos - 1) as usize) * size_of::<i32>()),
    );
}

#[no_mangle]
pub unsafe extern "C" fn tab_touch(tabs: *mut TabOrder, slot: i32) -> bool {
    if slot < 0 || slot >= VIEW_LIMIT - VIEW_FIRST {
        return false;
    }
    let mut i: i32 = index_in(&raw mut (*tabs).recent as *mut i32, (*tabs).n, slot);
    if i < 0 {
        if (*tabs).n == VIEW_LIMIT - VIEW_FIRST {
            return false;
        }
        i = (*tabs).n;
        (*(&raw mut (*tabs).order as *mut i32).offset({
            let place = &raw mut (*tabs).n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = slot;
    }
    memmove(
        (&raw mut (*tabs).recent as *mut i32).offset(1isize) as *mut c_void,
        (&raw mut (*tabs).recent as *mut i32) as *mut c_void,
        ((i as usize) * size_of::<i32>()),
    );
    (*(&raw mut (*tabs).recent as *mut i32).offset(0isize)) = slot;
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn tab_forget(tabs: *mut TabOrder, slot: i32) -> bool {
    if slot == 0 {
        return false;
    }
    let i: i32 = index_in(&raw mut (*tabs).order as *mut i32, (*tabs).n, slot);
    let j: i32 = index_in(&raw mut (*tabs).recent as *mut i32, (*tabs).n, slot);
    if i < 0 || j < 0 {
        return false;
    }
    remove_slot(&raw mut (*tabs).order as *mut i32, (*tabs).n, i);
    remove_slot(&raw mut (*tabs).recent as *mut i32, (*tabs).n, j);
    (*tabs).n -= 1;
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn tab_cycle(tabs: *mut TabOrder, step: i32) -> i32 {
    if (*tabs).n == 0 {
        return -1i32;
    }
    let pos: i32 = index_in(
        &raw mut (*tabs).order as *mut i32,
        (*tabs).n,
        *(&raw mut (*tabs).recent as *mut i32).offset(0isize),
    );
    return (*(&raw mut (*tabs).order as *mut i32).offset(
        (if pos < 0 {
            0
        } else {
            ((pos + (*tabs).n + (step % (*tabs).n)) % (*tabs).n)
        }) as isize,
    ));
}

#[no_mangle]
pub unsafe extern "C" fn tab_reorder(tabs: *mut TabOrder, slot: i32, before: i32) -> bool {
    let from: i32 = index_in(&raw mut (*tabs).order as *mut i32, (*tabs).n, slot);
    if from < 0 || slot == before {
        return false;
    }
    remove_slot(&raw mut (*tabs).order as *mut i32, (*tabs).n, from);
    let mut to: i32 = index_in(&raw mut (*tabs).order as *mut i32, (*tabs).n - 1, before);
    if to < 0 {
        to = (*tabs).n - 1;
    }
    memmove(
        (&raw mut (*tabs).order as *mut i32)
            .offset(to as isize)
            .offset(1isize) as *mut c_void,
        (&raw mut (*tabs).order as *mut i32).offset(to as isize) as *mut c_void,
        ((((*tabs).n - 1 - to) as usize) * size_of::<i32>()),
    );
    (*(&raw mut (*tabs).order as *mut i32).offset(to as isize)) = slot;
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn tile_cell(r: tagRECT, n: i32, i: i32, horizontal: bool) -> tagRECT {
    if n <= 1 || n > VIEW_LIMIT - VIEW_FIRST || i < 0 || i >= n {
        return r;
    }
    let major: i32 = if n <= 3 { n } else { ((n + 1) / 2) };
    let minor: i32 = ((n + major) - 1) / major;
    let cols: i32 = if (horizontal as i32) != 0 {
        minor
    } else {
        major
    };
    let rows: i32 = if (horizontal as i32) != 0 {
        major
    } else {
        minor
    };
    let col: i32 = if (horizontal as i32) != 0 {
        (i % cols)
    } else {
        (i / rows)
    };
    let row: i32 = if (horizontal as i32) != 0 {
        (i / cols)
    } else {
        (i % rows)
    };
    let mut x: i32 = col + 1;
    let mut y: i32 = row + 1;
    if i == n - 1 {
        if horizontal {
            x = cols;
        } else {
            y = rows;
        }
    }
    let w: i32 = r.right - r.left;
    let h: i32 = r.bottom - r.top;
    return tagRECT {
        left: r.left + (w * col) / cols,
        top: r.top + (h * row) / rows,
        right: r.left + (w * x) / cols,
        bottom: r.top + (h * y) / rows,
    };
}

#[repr(C)]
#[derive(Copy, Clone)]
struct View {
    pub kind: i32,
    pub pose: *mut Json,
    pub saved_stamp: u64,
    pub label: [u16; 180],
    pub still: *mut c_void,
    pub child: *mut c_void,
    pub editor: *mut c_void,
    pub head: *mut c_void,
    pub data: *mut c_void,
    pub dispose: *mut c_void,
    pub minimum: tagSIZE,
    pub minimum_dpi: i32,
    pub wheel: [i32; 2],
    pub resizing: bool,
    pub moved: bool,
    pub walker: bool,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Windows {
    pub entries: [View; 32],
    pub tabs: TabOrder,
    pub tile: i32,
    pub live: i32,
    pub drag: i32,
    pub width: i32,
    pub height: i32,
    pub hot: i32,
    pub closing: i32,
    pub drop: i32,
    pub hot_close: bool,
    pub after: bool,
    pub placement: [i32; 32],
    pub updating: bool,
    pub dragging: bool,
    pub start: tagPOINT,
}
static mut book: Windows = unsafe { zeroed::<Windows>() };
static mut type_names: [*mut u16; 8] = unsafe {
    [
        wide_ptr!("Floor Plan"),
        wide_ptr!("Perspective Full Overview"),
        wide_ptr!("Full Camera"),
        wide_ptr!("Framing"),
        wide_ptr!("Front Elevation"),
        wide_ptr!("Side Elevation"),
        wide_ptr!("Isometric"),
        wide_ptr!("Floor Overview"),
    ]
};
unsafe fn camera_kind(kind: i32) -> bool {
    return kind > PLAN_VIEW && kind <= FLOOR_VIEW;
}

#[no_mangle]
pub unsafe extern "C" fn view_count() -> i32 {
    return book.tabs.n;
}

#[no_mangle]
pub unsafe extern "C" fn view_active() -> i32 {
    return if book.tabs.n != 0 {
        (*(&raw mut book.tabs.recent as *mut i32).offset(0isize))
    } else {
        0
    };
}

unsafe fn current_index() -> i32 {
    return index_in(
        &raw mut book.tabs.order as *mut i32,
        book.tabs.n,
        view_active(),
    );
}

unsafe fn recent_3d() -> i32 {
    {
        let mut i: i32 = 0;
        while i < book.tabs.n {
            {
                let slot: i32 = *(&raw mut book.tabs.recent as *mut i32).offset(i as isize);
                if camera_kind((*(&raw mut book.entries as *mut View).offset(slot as isize)).kind) {
                    return slot;
                }
            }
            i += 1;
        }
    }
    return -1i32;
}

#[no_mangle]
pub unsafe extern "C" fn view_has_3d() -> bool {
    return recent_3d() > 0;
}

#[no_mangle]
pub unsafe extern "C" fn recent_camera_pose() -> *mut Json {
    let index: i32 = recent_3d();
    return (if index > 0 {
        (*(&raw mut book.entries as *mut View).offset(index as isize)).pose
    } else {
        null_mut::<Json>()
    });
}

#[no_mangle]
pub unsafe extern "C" fn view_live() -> i32 {
    return book.live;
}

/* A full camera and the walk-through both store an eye position. Only
the walk-through owns movement keys, mouse capture and the floor map. */

#[no_mangle]
pub unsafe extern "C" fn walker_view() -> bool {
    return (app.view == WALK_VIEW
        && (book.live < 1
            || ((*(&raw mut book.entries as *mut View).offset(book.live as isize)).walker
                as i32)
                != 0));
}

#[no_mangle]
pub unsafe extern "C" fn view_slot(camera: *mut Json) -> i32 {
    if !camera.is_null() {
        {
            let mut slot: i32 = 1;
            while slot < VIEW_LIMIT - VIEW_FIRST {
                if (*(&raw mut book.entries as *mut View).offset(slot as isize)).pose == camera {
                    return slot;
                }
                slot += 1;
            }
        }
    }
    return -1i32;
}

#[no_mangle]
pub unsafe extern "C" fn saved_camera_slot(key: *mut i8) -> i32 {
    if !key.is_null() && (*key as i32) != 0 {
        {
            let mut i: i32 = 0;
            while i < book.tabs.n {
                {
                    let slot: i32 = *(&raw mut book.tabs.order as *mut i32).offset(i as isize);
                    let entry: *mut View =
                        (&raw mut book.entries as *mut View).offset(slot as isize);
                    if (camera_kind((*entry).kind) as i32) != 0
                        && (is(
                            if slot == book.live {
                                app.lens
                            } else {
                                (*entry).pose
                            },
                            c"id".as_ptr().cast_mut(),
                            key,
                        ) as i32)
                            != 0
                    {
                        return slot;
                    }
                }
                i += 1;
            }
        }
    }
    return -1i32;
}

unsafe fn document_name() -> *mut u16 {
    let name: *mut u16 = wcsrchr(&raw mut app.path as *mut u16, 92u16);
    return if (*(&raw mut app.path as *mut u16) as i32) != 0 {
        (if !name.is_null() {
            name.offset(1isize)
        } else {
            (&raw mut app.path as *mut u16)
        })
    } else {
        wide_ptr!("Untitled")
    };
}

unsafe fn view_label(slot: i32, buf: *mut u16) -> *mut u16 {
    let v0: *mut View = (&raw mut book.entries as *mut View).offset(slot as isize);
    let kind: i32 = (*v0).kind;
    let cam: *mut Json = if slot == book.live && !app.lens.is_null() {
        app.lens
    } else {
        (*v0).pose
    };
    let mut type_: *mut u16 = (if kind == SHEETS {
        wide_ptr!("Layout")
    } else {
        (if kind == ESTIMATE {
            wide_ptr!("Materials List")
        } else {
            (if kind == COST_MASTER {
                wide_ptr!("Master List")
            } else {
                (if kind >= PLAN_VIEW && kind <= FLOOR_VIEW {
                    (*(&raw mut type_names as *mut *mut u16).offset((kind - PLAN_VIEW) as isize))
                } else {
                    wide_ptr!("View")
                })
            })
        })
    });
    let mut camera_kind_name: [u16; 80] = [0; 80];
    if (*v0).walker {
        type_ = wide_ptr!("Walkthrough");
    } else if !cam.is_null() && (*text(cam, c"view".as_ptr().cast_mut()) as i32) != 0 {
        wide(
            &raw mut camera_kind_name as *mut u16,
            ((size_of::<[u16; 80]>() / size_of::<u16>()) as i32),
            camera_type_name(cam),
        );
        type_ = &raw mut camera_kind_name as *mut u16;
    }
    let mut name: [u16; 180] = [0; 180];
    if (*(&raw mut (*v0).label as *mut u16)) != 0 {
        wcscpy(&raw mut name as *mut u16, &raw mut (*v0).label as *mut u16);
    } else if !cam.is_null() {
        let saved: *mut Json = find_id(get(plan(), c"cameras".as_ptr().cast_mut()), id(cam));
        wide(
            &raw mut name as *mut u16,
            ((size_of::<[u16; 180]>() / size_of::<u16>()) as i32),
            text(
                if !saved.is_null() { saved } else { cam },
                c"name".as_ptr().cast_mut(),
            ),
        );
    }
    if (*(&raw mut name as *mut u16)) != 0 {
        swprintf(
            buf,
            384usize,
            wide_ptr!("%ls: %ls"),
            type_,
            &raw mut name as *mut u16,
        );
    } else {
        wcscpy(buf, type_);
    }
    return buf;
}

#[no_mangle]
pub unsafe extern "C" fn view_title(title: *mut u16) {
    let mut label: [u16; 384] = [0; 384];
    swprintf(
        title,
        1024usize,
        wide_ptr!("%.500ls%ls - [%ls] - Open Architect"),
        document_name(),
        if (dirty(&raw mut app.doc) as i32) != 0 {
            wide_ptr!(" *")
        } else {
            wide_ptr!("")
        },
        view_label(view_active(), &raw mut label as *mut u16),
    );
}

unsafe fn remember_camera() {
    let slot: i32 = book.live;
    if (slot < 1
        || !camera_kind((*(&raw mut book.entries as *mut View).offset(slot as isize)).kind)
        || app.lens.is_null())
    {
        return;
    }
    let v0: *mut View = (&raw mut book.entries as *mut View).offset(slot as isize);
    let old: i32 = app.view;
    if old == PLAN_VIEW {
        app.view = app.tiled_view;
    }
    let cam: *mut Json = copy(app.lens);
    capture_camera(cam);
    (*v0).moved = app.camera_moved;
    drop((*v0).pose);
    (*v0).pose = cam;
    (*v0).kind = app.view;
    app.view = old;
}

unsafe fn place_tiles() {
    memcpy(
        (&raw mut book.placement as *mut i32) as *mut c_void,
        (&raw mut book.tabs.recent as *mut i32) as *mut c_void,
        ((book.tabs.n as usize) * size_of::<i32>()),
    );
}

unsafe fn release_view(slot: i32) {
    let v0: *mut View = (&raw mut book.entries as *mut View).offset(slot as isize);
    if !(*v0).still.is_null() {
        DestroyWindow((*v0).still);
    }
    if !(*v0).head.is_null() {
        DestroyWindow((*v0).head);
    }
    if !(*v0).child.is_null() {
        DestroyWindow((*v0).child);
    }
    if !(*v0).dispose.is_null() {
        transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void)>((*v0).dispose)((*v0).data);
    }
    if slot > 0 {
        let mut key: [i8; 20] = [0; 20];
        snprintf(
            &raw mut key as *mut i8,
            size_of::<[i8; 20]>(),
            c"tab%d".as_ptr().cast_mut(),
            slot,
        );
        unset(app.render_tabs, &raw mut key as *mut i8);
    }
    drop((*v0).pose);
    (*v0) = zeroed::<View>();
}

unsafe fn window_caption(slot: i32, name: *mut u16) {
    let mut label: [u16; 384] = [0; 384];
    swprintf(
        name,
        576usize,
        wide_ptr!("%.150ls [%ls]"),
        document_name(),
        view_label(slot, &raw mut label as *mut u16),
    );
}

unsafe fn tab_icon(slot: i32) -> *mut i8 {
    let entry: *mut View = (&raw mut book.entries as *mut View).offset(slot as isize);
    if slot == 0 {
        return c"view.plan".as_ptr().cast_mut();
    }
    if (*entry).kind == SHEETS {
        return c"view.layout".as_ptr().cast_mut();
    }
    if !(*entry).editor.is_null() {
        return c"window.side.estimate".as_ptr().cast_mut();
    }
    if (*entry).walker {
        return c"view.walk".as_ptr().cast_mut();
    }
    if !(*entry).pose.is_null() && (*id((*entry).pose) as i32) != 0 {
        return c"camera.openView".as_ptr().cast_mut();
    }
    return c"view.3d".as_ptr().cast_mut();
}

unsafe fn draw_caption(dc: *mut c_void, mut r: tagRECT, slot: i32, head: bool) {
    let saved: i32 = SaveDC(dc);
    IntersectClipRect(dc, r.left, r.top, r.right, r.bottom);
    SelectObject(dc, app.font);
    SetBkMode(dc, 1);
    let active: bool = view_active() == slot;
    let hot: bool = !head && slot == book.hot;
    theme_fill(
        dc,
        &raw mut r,
        if (active as i32) != 0 {
            ui_palette.active
        } else {
            (if (hot as i32) != 0 {
                ui_palette.hover
            } else {
                ui_palette.inactive
            })
        },
    );
    if active {
        let mut line: tagRECT = r;
        line.bottom = line.top + ui_px(2);
        theme_fill(dc, &raw mut line, ui_palette.accent);
    }
    if !head && slot == book.drop {
        let mut line: tagRECT = r;
        if book.after {
            line.left = line.right - ui_px(3);
        } else {
            line.right = line.left + ui_px(3);
        }
        theme_fill(dc, &raw mut line, ui_palette.accent);
    }
    draw_action_icon(
        dc,
        r.left + ui_px(5),
        ((r.top + r.bottom) - ui_px(16)) / 2,
        tab_icon(slot),
    );
    r.left += ui_px(26);
    if head {
        r.right -= ui_px(if slot != 0 { 49 } else { 26 });
    } else if slot != 0 {
        let mut close: tagRECT = tagRECT {
            left: r.right - ui_px(21),
            top: r.top + ui_px(2),
            right: r.right - ui_px(3),
            bottom: r.bottom - ui_px(2),
        };
        if (hot as i32) != 0 && (book.hot_close as i32) != 0 {
            theme_fill(dc, &raw mut close, ui_palette.pressed);
        }
        SetTextColor(
            dc,
            if (hot as i32) != 0 && (book.hot_close as i32) != 0 {
                ui_palette.text
            } else {
                ui_palette.muted
            },
        );
        DrawTextW(dc, wide_ptr!("×"), 1, &raw mut close, ((1 | 4) | 32) as u32);
        r.right = close.left;
    }
    r.right -= ui_px(3);
    SetTextColor(dc, ui_palette.text);
    let mut name: [u16; 576] = [0; 576];
    window_caption(slot, &raw mut name as *mut u16);
    DrawTextW(
        dc,
        &raw mut name as *mut u16,
        -1i32,
        &raw mut r,
        (((32 | 32768) | 2048) | 4) as u32,
    );
    RestoreDC(dc, saved);
}

#[no_mangle]
pub unsafe extern "C" fn draw_view_tab(d: *mut tagDRAWITEMSTRUCT) {
    if (!d.is_null() && (*d).itemID < (book.tabs.n as u32)) {
        draw_caption(
            (*d).hDC,
            (*d).rcItem,
            *(&raw mut book.tabs.order as *mut i32).offset((*d).itemID as isize),
            false,
        );
    }
}

#[no_mangle]
pub unsafe extern "C" fn view_tip(n: *mut tagNMHDR) -> bool {
    if app.tab.is_null()
        || n.is_null()
        || (*n).code != (-530i32 as u32)
        || (*n).hwndFrom != (SendMessageW(app.tab, (4864 + 45) as u32, 0u64, 0i64) as *mut c_void)
        || (*n).idFrom >= (book.tabs.n as u64)
    {
        return false;
    }
    let slot: i32 = *(&raw mut book.tabs.order as *mut i32).offset((*n).idFrom as isize);
    let tip: *mut tagNMTTDISPINFOW = n as *mut tagNMTTDISPINFOW;
    if (book.hot_close as i32) != 0 && book.hot == slot {
        (*tip).lpszText = wide_ptr!("Close View (Ctrl+W)");
    } else {
        static mut caption: [u16; 34000] = unsafe { [0; 34000] };
        let mut label: [u16; 576] = [0; 576];
        window_caption(slot, &raw mut label as *mut u16);
        swprintf(
            &raw mut caption as *mut u16,
            (((size_of::<[u16; 34000]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("%ls\n%ls"),
            &raw mut label as *mut u16,
            if (*(&raw mut app.path as *mut u16) as i32) != 0 {
                (&raw mut app.path as *mut u16)
            } else {
                wide_ptr!("Untitled (not saved to a file)")
            },
        );
        (*tip).lpszText = &raw mut caption as *mut u16;
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn view_tabs_arrange(x: i32, y: i32, width: i32) {
    let w: i32 = fmax(1.0f64, (width - ui_px(26)) as f64) as i32;
    let item: i32 = clamp(
        ((w - ui_px(6)) as f64) / fmax(1.0f64, book.tabs.n as f64),
        ui_px(150) as f64,
        ui_px(280) as f64,
    ) as i32;
    if book.width != item || book.height != ui_px(23) {
        book.width = item;
        book.height = ui_px(23);
        (SendMessageW(
            app.tab,
            (4864 + 41) as u32,
            0u64,
            ((((((((item as u64) & 65535u64) as u16) as u32)
                | (((((book.height as u64) & 65535u64) as u16) as u32) << 16))
                as i32) as u32) as i64),
        ) as u32);
    }
    MoveWindow(app.tab, x, y, w, ui_px(27), 1);
    MoveWindow(
        app.view_list,
        x + w + ui_px(1),
        y + ui_px(1),
        ui_px(24),
        ui_px(24),
        1,
    );
}

unsafe extern "C" fn header_proc(
    h: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    sid: u64,
    data: u64,
) -> i64 {
    let slot: i32 = data as i32;
    sid;
    if msg == 20u32 {
        return 1i64;
    }
    if msg == 15u32 || msg == 792u32 {
        let mut r: tagRECT = zeroed::<tagRECT>();
        GetClientRect(h, &raw mut r);
        let mut ps: tagPAINTSTRUCT = zeroed::<tagPAINTSTRUCT>();
        let dc: *mut c_void = if msg == 15u32 {
            BeginPaint(h, &raw mut ps)
        } else {
            (wp as *mut c_void)
        };
        draw_caption(dc, r, slot, true);
        if msg == 15u32 {
            EndPaint(h, &raw mut ps);
        }
        return 0i64;
    }
    if msg == 513u32 || msg == 515u32 {
        change_view(slot);
        if msg == 515u32 {
            tile_views(VIEW_TABS);
        }
        return 0i64;
    }
    if msg == 519u32 {
        close_view(slot);
        return 0i64;
    }
    if msg == 273u32 && ((((wp >> 16) & 65535u64) as u16) as i32) == 0 {
        if (((wp & 65535u64) as u16) as i32) == 1 {
            change_view(slot);
            tile_views(VIEW_TABS);
        } else if (((wp & 65535u64) as u16) as i32) == 2 {
            close_view(slot);
        }
        return 0i64;
    }
    if msg == 123u32 {
        let mut screen: tagPOINT = tagPOINT {
            x: ((((lp as u64) & 65535u64) as u16) as i16) as i32,
            y: (((((lp as u64) >> 16) & 65535u64) as u16) as i16) as i32,
        };
        if screen.x == (-1i32) && screen.y == (-1i32) {
            GetCursorPos(&raw mut screen);
        }
        view_popup(slot, screen);
        return 0i64;
    }
    return DefSubclassProc(h, msg, wp, lp);
}

unsafe fn tile_heading(slot: i32, box_: *mut tagRECT, tiled: bool) {
    let entry: *mut View = (&raw mut book.entries as *mut View).offset(slot as isize);
    if !tiled || app.main.is_null() || (*box_).bottom - (*box_).top < ui_px(50) {
        if !(*entry).head.is_null() {
            ShowWindow((*entry).head, 0);
        }
        return;
    }
    let mut h: *mut c_void = (*entry).head;
    if h.is_null() {
        (*entry).head = {
            let value = CreateWindowExW(
                0u32,
                wide_ptr!("STATIC"),
                wide_ptr!(""),
                (((1073741824 | 67108864) | 33554432) | 256) as u32,
                0,
                0,
                1,
                1,
                app.main,
                null_mut::<c_void>(),
                app.instance,
                null_mut::<c_void>(),
            );
            h = value;
            value
        };
        if h.is_null() {
            return;
        }
        SetWindowSubclass(h, header_proc as *mut c_void, 1u64, slot as u64);
        let tips: *mut c_void = CreateWindowExW(
            0u32,
            wide_ptr!("tooltips_class32"),
            null_mut::<u16>(),
            2147483648u32 | 1u32,
            2147483648u32 as i32,
            2147483648u32 as i32,
            2147483648u32 as i32,
            2147483648u32 as i32,
            h,
            null_mut::<c_void>(),
            app.instance,
            null_mut::<c_void>(),
        );
        {
            let mut k: i32 = 1;
            while k <= (if slot != 0 { 2 } else { 1 }) {
                {
                    let b: *mut c_void = CreateWindowExW(
                        0u32,
                        wide_ptr!("BUTTON"),
                        if k == 1 {
                            wide_ptr!("□")
                        } else {
                            wide_ptr!("×")
                        },
                        ((1073741824 | 268435456) | 0) as u32,
                        0,
                        0,
                        21,
                        21,
                        h,
                        (k as i64) as *mut c_void,
                        app.instance,
                        null_mut::<c_void>(),
                    );
                    SendMessageW(b, 48u32, app.font as u64, 0i64);
                    control_tip(
                        tips,
                        h,
                        b,
                        if k == 1 {
                            wide_ptr!("Tab Windows (show only this view)")
                        } else {
                            wide_ptr!("Close View")
                        },
                    );
                }
                k += 1;
            }
        }
        theme_apply(h);
    }
    let width: i32 = fmax(1.0f64, ((*box_).right - (*box_).left) as f64) as i32;
    MoveWindow(h, (*box_).left, (*box_).top, width, ui_px(24), 0);
    MoveWindow(
        GetDlgItem(h, 1),
        width - ui_px(if slot != 0 { 45 } else { 23 }),
        ui_px(1),
        ui_px(21),
        ui_px(21),
        0,
    );
    if slot != 0 {
        MoveWindow(
            GetDlgItem(h, 2),
            width - ui_px(23),
            ui_px(1),
            ui_px(21),
            ui_px(21),
            0,
        );
    }
    ShowWindow(h, 8);
    InvalidateRect(h, null_mut::<tagRECT>(), 0);
    (*box_).top += ui_px(24);
}

unsafe extern "C" fn tile_proc(
    h: *mut c_void,
    msg: u32,
    wp: u64,
    mut lp: i64,
    sid: u64,
    context: u64,
) -> i64 {
    let slot: i32 = context as i32;
    sid;
    let v0: *mut View = (&raw mut book.entries as *mut View).offset(slot as isize);
    if msg == 20u32 {
        return 1i64;
    }
    if msg == 15u32 || msg == 792u32 {
        let mut ps: tagPAINTSTRUCT = zeroed::<tagPAINTSTRUCT>();
        let dc: *mut c_void = if msg == 15u32 {
            BeginPaint(h, &raw mut ps)
        } else {
            (wp as *mut c_void)
        };
        let mut r: tagRECT = zeroed::<tagRECT>();
        GetClientRect(h, &raw mut r);
        if (*v0).pose.is_null() || !draw_camera(dc, r, (*v0).pose) {
            FillRect(dc, &raw mut r, GetSysColorBrush(5));
        }
        if msg == 15u32 {
            EndPaint(h, &raw mut ps);
        }
        return 0i64;
    }
    if msg == 513u32 || msg == 515u32 || msg == 519u32 || msg == 516u32 || msg == 522u32 {
        let mut pt: tagPOINT = tagPOINT {
            x: ((((lp as u64) & 65535u64) as u16) as i16) as i32,
            y: (((((lp as u64) >> 16) & 65535u64) as u16) as i16) as i32,
        };
        if msg != 522u32 {
            ClientToScreen(h, &raw mut pt);
        }
        change_view(slot);
        if book.live == slot && view_active() == slot && !app.gl.is_null() {
            if msg != 522u32 {
                ScreenToClient(app.gl, &raw mut pt);
                lp = ((((((((pt.x as u64) & 65535u64) as u16) as u32)
                    | (((((pt.y as u64) & 65535u64) as u16) as u32) << 16))
                    as i32) as u32) as i64);
            }
            SendMessageW(app.gl, msg, wp, lp);
        }
        return 0i64;
    }
    return DefSubclassProc(h, msg, wp, lp);
}

unsafe fn place(h: *mut c_void, r: tagRECT, shown: bool) {
    if h.is_null() {
        return;
    }
    if shown {
        MoveWindow(
            h,
            r.left,
            r.top,
            fmax(1.0f64, (r.right - r.left) as f64) as i32,
            fmax(1.0f64, (r.bottom - r.top) as f64) as i32,
            0,
        );
    }
    ShowWindow(h, if (shown as i32) != 0 { 8 } else { 0 });
    if shown {
        InvalidateRect(h, null_mut::<tagRECT>(), 0);
    }
}

#[no_mangle]
pub unsafe extern "C" fn view_arrange(r: tagRECT) {
    if book.tabs.n == 0 {
        return;
    }
    let tiled: bool = book.tile != VIEW_TABS && book.tabs.n > 1;
    let n: i32 = if (tiled as i32) != 0 { book.tabs.n } else { 1 };
    let active: i32 = view_active();
    {
        let mut i: i32 = 0;
        while i < book.tabs.n {
            {
                let slot: i32 = if (tiled as i32) != 0 {
                    (*(&raw mut book.placement as *mut i32).offset(i as isize))
                } else {
                    (*(&raw mut book.tabs.recent as *mut i32).offset(i as isize))
                };
                let v0: *mut View = (&raw mut book.entries as *mut View).offset(slot as isize);
                let visible0: bool = i < n;
                let mut box_: tagRECT = tile_cell(r, n, i, book.tile == VIEW_HORIZONTAL);
                if tiled {
                    if box_.right != r.right {
                        box_.right -= ui_px(2);
                    }
                    if box_.bottom != r.bottom {
                        box_.bottom -= ui_px(2);
                    }
                }
                tile_heading(slot, &raw mut box_, tiled);
                if slot == active {
                    app.width = fmax(1.0f64, (box_.right - box_.left) as f64) as i32;
                    app.height = fmax(1.0f64, (box_.bottom - box_.top) as f64) as i32;
                    if slot == book.live && (camera_kind((*v0).kind) as i32) != 0 {
                        resize_overview();
                    }
                }
                if slot == 0 {
                    place(app.canvas, box_, visible0);
                } else if !(*v0).child.is_null() {
                    place((*v0).child, box_, visible0);
                } else if slot == book.live {
                    place((*v0).still, box_, false);
                    place(app.gl, box_, visible0);
                } else {
                    if (visible0 as i32) != 0 && (*v0).still.is_null() && !app.main.is_null() {
                        (*v0).still = CreateWindowExW(
                            0u32,
                            wide_ptr!("STATIC"),
                            wide_ptr!(""),
                            ((1073741824 | 67108864) | 256) as u32,
                            0,
                            0,
                            1,
                            1,
                            app.main,
                            null_mut::<c_void>(),
                            app.instance,
                            null_mut::<c_void>(),
                        );
                        SetWindowSubclass((*v0).still, tile_proc as *mut c_void, 1u64, slot as u64);
                    }
                    place((*v0).still, box_, visible0);
                }
            }
            i += 1;
        }
    }
    if book.live < 1 && !app.gl.is_null() {
        ShowWindow(app.gl, 0);
    }
}

unsafe fn refresh_camera_tab(slot: i32, entry: *mut View) {
    let live: bool = slot == book.live && !app.lens.is_null();
    let pose: *mut Json = if (live as i32) != 0 {
        app.lens
    } else {
        (*entry).pose
    };
    if !camera_kind((*entry).kind) || (*id(pose)) == 0 || (app.printing as i32) != 0 {
        return;
    }
    let saved: *mut Json = find_id(get(plan(), c"cameras".as_ptr().cast_mut()), id(pose));
    if saved.is_null() || !camera_usable(saved) {
        return;
    }
    let stamp: u64 = json_stamp(0u64, saved);
    if stamp == (*entry).saved_stamp {
        return;
    }
    if (if (live as i32) != 0 {
        (app.camera_moved as i32)
    } else {
        ((*entry).moved as i32)
    }) != 0
    {
        return;
    }
    (*entry).saved_stamp = stamp;
    if live {
        let view: i32 = app.view;
        let level: i32 = app.level;
        if apply_camera(saved) {
            (*entry).kind = {
                let value = app.view;
                app.tiled_view = value;
                value
            };
        }
        if view == PLAN_VIEW {
            app.view = view;
        }
        app.level = level;
    }
    drop((*entry).pose);
    (*entry).pose = copy(saved);
    (*entry).moved = false;
}

#[no_mangle]
pub unsafe extern "C" fn view_refresh() {
    {
        let mut i: i32 = 0;
        while i < book.tabs.n {
            {
                let v0: *mut View = (&raw mut book.entries as *mut View)
                    .offset(*(&raw mut book.tabs.order as *mut i32).offset(i as isize) as isize);
                if !book.updating {
                    refresh_camera_tab(
                        *(&raw mut book.tabs.order as *mut i32).offset(i as isize),
                        v0,
                    );
                }
                if !(*v0).editor.is_null() {
                    PostMessageW((*v0).editor, (32768 + 50) as u32, 0u64, 0i64);
                }
                if !(*v0).still.is_null() && IsWindowVisible((*v0).still) != 0 {
                    InvalidateRect((*v0).still, null_mut::<tagRECT>(), 0);
                }
            }
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn view_sync() {
    if app.tab.is_null() || book.tabs.n == 0 || (book.updating as i32) != 0 {
        return;
    }
    book.updating = true;
    let mut old: i32 = SendMessageW(app.tab, (4864 + 4) as u32, 0u64, 0i64) as i32;
    while old > book.tabs.n {
        (SendMessageW(
            app.tab,
            (4864 + 8) as u32,
            {
                let place = &raw mut old;
                *place -= 1;
                *place
            } as u64,
            0i64,
        ) as i32);
    }
    {
        let mut i: i32 = 0;
        'cycle2: while i < book.tabs.n {
            {
                let mut name: [u16; 576] = [0; 576];
                let mut prev: [u16; 576] = [0; 576];
                let slot: i32 = *(&raw mut book.tabs.order as *mut i32).offset(i as isize);
                window_caption(slot, &raw mut name as *mut u16);
                if !(*(&raw mut book.entries as *mut View).offset(slot as isize))
                    .head
                    .is_null()
                {
                    InvalidateRect(
                        (*(&raw mut book.entries as *mut View).offset(slot as isize)).head,
                        null_mut::<tagRECT>(),
                        0,
                    );
                }
                let mut item: tagTCITEMW = tagTCITEMW {
                    mask: (1 | 8) as u32,
                    pszText: &raw mut prev as *mut u16,
                    cchTextMax: ((size_of::<[u16; 576]>() / size_of::<u16>()) as i32),
                    ..zeroed()
                };
                if (i < old
                    && SendMessageW(app.tab, (4864 + 60) as u32, i as u64, &raw mut item as i64)
                        != 0
                    && item.lParam == (slot as i64)
                    && wcscmp(&raw mut name as *mut u16, &raw mut prev as *mut u16) == 0)
                {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                item.pszText = &raw mut name as *mut u16;
                item.lParam = slot as i64;
                SendMessageW(
                    app.tab,
                    ((if i < old { (4864 + 61) } else { (4864 + 62) }) as u32),
                    i as u64,
                    &raw mut item as i64,
                );
            }
            i += 1;
        }
    }
    (SendMessageW(app.tab, (4864 + 12) as u32, current_index() as u64, 0i64) as i32);
    book.updating = false;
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

unsafe fn change_view(slot: i32) {
    if (slot < 0
        || slot >= VIEW_LIMIT - VIEW_FIRST
        || (*(&raw mut book.entries as *mut View).offset(slot as isize)).kind == 0
        || (book.updating as i32) != 0)
    {
        return;
    }
    if slot != view_active() {
        finish_cost_edit();
    }
    book.updating = true;
    let v0: *mut View = (&raw mut book.entries as *mut View).offset(slot as isize);
    let old_level: i32 = app.level;
    finish_interaction();
    if book.live > 0 && slot != book.live {
        remember_camera();
    }
    tab_touch(&raw mut book.tabs, slot);
    if camera_kind((*v0).kind) {
        let needs_restore: bool = book.live != slot || app.lens.is_null();
        book.live = slot;
        app.tiled_view = {
            let value = (*v0).kind;
            app.view = value;
            value
        };
        if needs_restore {
            if (*v0).pose.is_null() || !apply_camera((*v0).pose) {
                frame_view();
            }
            app.camera_moved = (*v0).moved;
            app.view = {
                let value = (*v0).kind;
                app.tiled_view = value;
                value
            };
        }
        nav_reset();
    } else {
        app.view = PLAN_VIEW;
        if !app.tiled {
            recording_finish();
            book.live = -1i32;
            clear_camera();
        }
    }
    app.rebuild = true;
    book.updating = false;
    if old_level != app.level {
        select_one(null_mut::<Json>());
    }
    if old_level != app.level || (panel_visible(P_LAYERS) as i32) != 0 {
        refresh();
    }
    arrange_windows();
    view_sync();
    update_ui();
    if !app.main.is_null() {
        SetFocus(if !(*v0).editor.is_null() {
            GetDlgItem((*v0).editor, if (*v0).kind == SHEETS { 25 } else { 10 })
        } else {
            (if slot != 0 { app.gl } else { app.canvas })
        });
    }
    redraw();
}

#[no_mangle]
pub unsafe extern "C" fn view_select(index: i32) {
    if index >= 0 && index < book.tabs.n && !book.updating {
        change_view(*(&raw mut book.tabs.order as *mut i32).offset(index as isize));
    }
}

#[no_mangle]
pub unsafe extern "C" fn view_canvas(h: *mut c_void) {
    if h == app.canvas && view_active() != 0 {
        change_view(0);
    } else if h == app.gl && book.live > 0 && view_active() != book.live {
        change_view(book.live);
    }
}

#[no_mangle]
pub unsafe extern "C" fn view_open(kind: i32, cam: *mut Json, separate: bool) -> bool {
    if ((book.updating as i32) != 0 || book.tabs.n <= 0 || book.tabs.n > VIEW_LIMIT - VIEW_FIRST) {
        return false;
    }
    if kind == PLAN_VIEW {
        change_view(0);
        return true;
    }
    if !camera_kind(kind) {
        return false;
    }
    if !cam.is_null() && !camera_usable(cam) {
        return false;
    }
    {
        let mut i: i32 = 0;
        'cycle1: while i < book.tabs.n {
            {
                let slot: i32 = *(&raw mut book.tabs.recent as *mut i32).offset(i as isize);
                let v0: *mut View = (&raw mut book.entries as *mut View).offset(slot as isize);
                if !camera_kind((*v0).kind) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let current: *mut Json = if slot == book.live {
                    app.lens
                } else {
                    (*v0).pose
                };
                if (!cam.is_null()
                    && (*id(cam) as i32) != 0
                    && (is(current, c"id".as_ptr().cast_mut(), id(cam)) as i32) != 0)
                    || (cam.is_null()
                        && !separate
                        && kind == (*v0).kind
                        && (if kind == WALK_VIEW {
                            ((*v0).walker as i32)
                        } else {
                            (((*id(current)) == 0) as i32)
                        }) != 0)
                {
                    change_view(slot);
                    return true;
                }
            }
            i += 1;
        }
    }
    let mut slot: i32 = 1;
    while (slot < VIEW_LIMIT - VIEW_FIRST
        && (*(&raw mut book.entries as *mut View).offset(slot as isize)).kind != 0)
    {
        slot += 1;
    }
    if (slot >= VIEW_LIMIT - VIEW_FIRST
        || book.tabs.n >= ((size_of::<[i32; 32]>() / size_of::<i32>()) as i32))
    {
        if !app.main.is_null() {
            notice(wide_ptr!(
                "Close a view before opening another. Up to 32 can be open at once."
            ));
        }
        return false;
    }
    let v0: *mut View = (&raw mut book.entries as *mut View).offset(slot as isize);
    (*v0).kind = kind;
    (*v0).walker = kind == WALK_VIEW && cam.is_null();
    (*v0).pose = copy(cam);
    if !cam.is_null() && (*id(cam) as i32) != 0 {
        (*v0).saved_stamp = json_stamp(0u64, cam);
    }
    (*(&raw mut book.placement as *mut i32).offset(book.tabs.n as isize)) = slot;
    change_view(slot);
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn view_isometric(step: i32) {
    let rotating: bool = app.view == ISO_VIEW
        && (is(
            app.lens,
            c"view".as_ptr().cast_mut(),
            c"isometric".as_ptr().cast_mut(),
        ) as i32)
            != 0;
    let corner: i32 = if (rotating as i32) != 0 {
        ((isometric_corner(app.lens) + step + 4) % 4)
    } else {
        0
    };
    {
        let mut i: i32 = 0;
        while i < book.tabs.n {
            {
                let slot: i32 = *(&raw mut book.tabs.recent as *mut i32).offset(i as isize);
                let v0: *mut View = (&raw mut book.entries as *mut View).offset(slot as isize);
                let pose: *mut Json = if slot == book.live {
                    app.lens
                } else {
                    (*v0).pose
                };
                if (*v0).kind == ISO_VIEW
                    && (is(
                        pose,
                        c"view".as_ptr().cast_mut(),
                        c"isometric".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    && (*id(pose)) == 0
                    && isometric_corner(pose) == corner
                {
                    change_view(slot);
                    return;
                }
            }
            i += 1;
        }
    }
    if !open_overview(ISO_VIEW, false) || corner == 0 {
        return;
    }
    setnum(app.lens, c"iso".as_ptr().cast_mut(), corner as f64);
    fit_overview();
    nav_reset();
    update_ui();
    redraw();
}

unsafe fn close_camera(slot: i32) {
    let v0: *mut View = (&raw mut book.entries as *mut View).offset(slot as isize);
    if app.main.is_null() || !(*v0).moved || (*id((*v0).pose)) == 0 {
        return;
    }
    let saved: *mut Json = find_id(get(plan(), c"cameras".as_ptr().cast_mut()), id((*v0).pose));
    if saved.is_null() {
        return;
    }
    let mut title: [u16; 384] = [0; 384];
    if native_prompt(
        app.main,
        wide_ptr!("Save this camera's new position? Choose No to keep its original position."),
        view_label(slot, &raw mut title as *mut u16),
        (32 | 4) as u32,
    ) == 6
    {
        let mut keys: [*mut i8; 8] = [
            c"position".as_ptr().cast_mut(),
            c"target".as_ptr().cast_mut(),
            c"fov".as_ptr().cast_mut(),
            c"fit".as_ptr().cast_mut(),
            c"levelId".as_ptr().cast_mut(),
            c"eyeHeight".as_ptr().cast_mut(),
            c"kind".as_ptr().cast_mut(),
            c"view".as_ptr().cast_mut(),
        ];
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[*mut i8; 8]>() / size_of::<*mut i8>()) as i32)) {
                if !get(
                    (*v0).pose,
                    *(&raw mut keys as *mut *mut i8).offset(i as isize),
                )
                .is_null()
                {
                    put(
                        saved,
                        *(&raw mut keys as *mut *mut i8).offset(i as isize),
                        copy(get(
                            (*v0).pose,
                            *(&raw mut keys as *mut *mut i8).offset(i as isize),
                        )),
                    );
                }
                i += 1;
            }
        }
        changed(true);
    }
    (*v0).moved = false;
    if book.live == slot {
        app.camera_moved = false;
    }
}

#[no_mangle]
pub unsafe extern "C" fn views_finish() {
    remember_camera();
    {
        let mut i: i32 = 0;
        while i < book.tabs.n {
            close_camera(*(&raw mut book.tabs.order as *mut i32).offset(i as isize));
            i += 1;
        }
    }
}

unsafe fn close_view(slot: i32) {
    if (slot <= 0
        || slot >= VIEW_LIMIT - VIEW_FIRST
        || (*(&raw mut book.entries as *mut View).offset(slot as isize)).kind == 0
        || (book.updating as i32) != 0)
    {
        return;
    }
    let active: bool = slot == view_active();
    let live: bool = slot == book.live;
    if active {
        finish_cost_edit();
    }
    if live {
        remember_camera();
    }
    close_camera(slot);
    if live {
        finish_interaction();
        clear_camera();
        book.live = -1i32;
    }
    release_view(slot);
    tab_forget(&raw mut book.tabs, slot);
    if book.tabs.n == 1 {
        book.tile = VIEW_TABS;
    }
    place_tiles();
    app.tiled = book.tile != VIEW_TABS;
    let next: i32 = view_active();
    if (live as i32) != 0
        && (app.tiled as i32) != 0
        && !camera_kind((*(&raw mut book.entries as *mut View).offset(next as isize)).kind)
    {
        let other: i32 = recent_3d();
        if other > 0 {
            change_view(other);
        }
    }
    if (active as i32) != 0 || (live as i32) != 0 {
        change_view(next);
    } else {
        arrange_windows();
        view_sync();
        update_ui();
        redraw();
    }
}

#[no_mangle]
pub unsafe extern "C" fn close_saved_camera(key: *mut i8) {
    close_view(saved_camera_slot(key));
}

unsafe fn tile_views(mode: i32) {
    let active: i32 = view_active();
    if mode != VIEW_TABS && book.tabs.n < 2 {
        view_open(ORBIT_VIEW, null_mut::<Json>(), true);
    }
    book.tile = if book.tabs.n < 2 { VIEW_TABS } else { mode };
    app.tiled = book.tile != VIEW_TABS;
    if ((app.tiled as i32) != 0 && book.live < 1) {
        let slot: i32 = recent_3d();
        if slot > 0 {
            change_view(slot);
        }
    }
    if active != view_active() || !app.tiled {
        change_view(active);
    }
    place_tiles();
    arrange_windows();
    if !app.main.is_null() {
        fit_plan();
    }
    update_ui();
    redraw();
}

unsafe fn rename_view(slot: i32) {
    if (slot < 0
        || slot >= VIEW_LIMIT - VIEW_FIRST
        || (*(&raw mut book.entries as *mut View).offset(slot as isize)).kind == 0)
    {
        return;
    }
    let v0: *mut View = (&raw mut book.entries as *mut View).offset(slot as isize);
    let mut buf: [i8; 1024] = [0; 1024];
    if (WideCharToMultiByte(
        65001u32,
        0u32,
        &raw mut (*v0).label as *mut u16,
        -1i32,
        &raw mut buf as *mut i8,
        (size_of::<[i8; 1024]>() as i32),
        null_mut::<i8>(),
        null_mut::<i32>(),
    ) == 0)
    {
        return;
    }
    let data: *mut Json = node(OBJECT);
    setstr(data, c"name".as_ptr().cast_mut(), &raw mut buf as *mut i8);
    let mut f: [Setting; 2] = [
        Setting {
            page: wide_ptr!("General"),
            path: c"name".as_ptr().cast_mut(),
            label: wide_ptr!("View name"),
            type_: LABEL,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("General"),
            path: c"_hint".as_ptr().cast_mut(),
            label: wide_ptr!("Blank name"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"Use the default title".as_ptr().cast_mut(),
            ..zeroed()
        },
    ];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Rename View"),
        target: data,
        fields: &raw mut f as *mut Setting,
        count: ((size_of::<[Setting; 2]>() / size_of::<Setting>()) as i32),
        ..zeroed()
    };
    if inspect_settings(&raw mut ui) {
        wide(
            &raw mut (*v0).label as *mut u16,
            ((size_of::<[u16; 180]>() / size_of::<u16>()) as i32),
            text(data, c"name".as_ptr().cast_mut()),
        );
        view_sync();
        update_ui();
    }
    drop(data);
}

unsafe fn show_all() {
    let rows: *mut Json = node(ARRAY);
    {
        let mut i: i32 = 0;
        while i < book.tabs.n {
            {
                let mut label: [u16; 384] = [0; 384];
                let mut buf: [i8; 1536] = [0; 1536];
                if (WideCharToMultiByte(
                    65001u32,
                    0u32,
                    view_label(
                        *(&raw mut book.tabs.order as *mut i32).offset(i as isize),
                        &raw mut label as *mut u16,
                    ),
                    -1i32,
                    &raw mut buf as *mut i8,
                    (size_of::<[i8; 1536]>() as i32),
                    null_mut::<i8>(),
                    null_mut::<i32>(),
                ) == 0)
                {
                    (*(&raw mut buf as *mut i8).offset(0isize)) = 0 as i8;
                }
                list_row(
                    rows,
                    &raw mut buf as *mut i8,
                    if i == current_index() {
                        c"Active view.".as_ptr().cast_mut()
                    } else {
                        c"Switch to this view.".as_ptr().cast_mut()
                    },
                );
            }
            i += 1;
        }
    }
    let n: i32 = choose_item(
        null_mut::<c_void>(),
        wide_ptr!("Windows"),
        rows,
        current_index(),
        wide_ptr!("Activate"),
    );
    drop(rows);
    if n >= 0 {
        view_select(n);
    }
}

#[no_mangle]
pub unsafe extern "C" fn view_command(cmd: i32) -> bool {
    if book.tabs.n == 0 {
        return false;
    }
    if cmd >= VIEW_FIRST && cmd < VIEW_LIMIT {
        view_select(cmd - VIEW_FIRST);
        return true;
    }
    'cases1: {
        match cmd {
            ORBIT_VIEW => {
                view_open(ORBIT_VIEW, null_mut::<Json>(), true);
            }
            WALK_VIEW => {
                if walker_view() {
                    close_view(view_active());
                } else {
                    set_tool(SELECT_TOOL);
                    view_open(WALK_VIEW, null_mut::<Json>(), false);
                }
            }
            VIEW_SWAP => {
                if book.tabs.n > 1 {
                    change_view(*(&raw mut book.tabs.recent as *mut i32).offset(1isize));
                }
            }
            VIEW_NEXT | VIEW_PREVIOUS => {
                if book.tabs.n > 1 {
                    change_view(tab_cycle(
                        &raw mut book.tabs,
                        if cmd == VIEW_NEXT { 1 } else { (-1i32) },
                    ));
                }
            }
            SPLIT_VIEW => {
                if !app.tiled && recent_3d() < 1 {
                    let old: i32 = view_active();
                    view_open(ORBIT_VIEW, null_mut::<Json>(), true);
                    change_view(old);
                }
                tile_views(if (app.tiled as i32) != 0 {
                    VIEW_TABS
                } else {
                    VIEW_VERTICAL
                });
            }
            VIEW_TABS | VIEW_HORIZONTAL | VIEW_VERTICAL => {
                tile_views(cmd);
            }
            VIEW_TAB_PICKER => {
                let menu: *mut c_void = CreatePopupMenu();
                {
                    let mut i: i32 = 0;
                    while i < book.tabs.n {
                        {
                            let mut name: [u16; 576] = [0; 576];
                            let mut escaped: [u16; 1152] = [0; 1152];
                            window_caption(
                                *(&raw mut book.tabs.order as *mut i32).offset(i as isize),
                                &raw mut name as *mut u16,
                            );
                            escape_menu(
                                &raw mut escaped as *mut u16,
                                ((size_of::<[u16; 1152]>() / size_of::<u16>()) as i32),
                                &raw mut name as *mut u16,
                            );
                            AppendMenuW(
                                menu,
                                (0 | (if i == current_index() { 8 } else { 0 })) as u32,
                                (VIEW_FIRST + i) as u64,
                                &raw mut escaped as *mut u16,
                            );
                        }
                        i += 1;
                    }
                }
                let mut area: tagRECT = zeroed::<tagRECT>();
                GetWindowRect(app.view_list, &raw mut area);
                let selected: i32 = native_popup(
                    menu,
                    ((256 | 2) | 8) as u32,
                    area.right,
                    area.bottom,
                    app.main,
                );
                DestroyMenu(menu);
                if selected >= VIEW_FIRST && selected < VIEW_LIMIT {
                    view_select(selected - VIEW_FIRST);
                }
                break 'cases1;
            }
            VIEW_MORE => {
                show_all();
            }
            VIEW_RENAME => {
                rename_view(view_active());
            }
            VIEW_CLOSE => {
                close_view(view_active());
            }
            VIEW_CLOSE_3D | VIEW_CLOSE_OTHERS | VIEW_CLOSE_ALL => {
                let active: i32 = view_active();
                {
                    let mut i: i32 = VIEW_LIMIT - VIEW_FIRST - 1;
                    'cycle3: while i > 0 {
                        {
                            if cmd == VIEW_CLOSE_3D
                                && !camera_kind(
                                    (*(&raw mut book.entries as *mut View).offset(i as isize)).kind,
                                )
                            {
                                {
                                    i -= 1;
                                    continue 'cycle3;
                                }
                            }
                            if cmd == VIEW_CLOSE_OTHERS && active == i {
                                {
                                    i -= 1;
                                    continue 'cycle3;
                                }
                            }
                            close_view(i);
                        }
                        i -= 1;
                    }
                }
                break 'cases1;
            }
            VIEW_PROJECT => {
                let mut key: [i8; 1024] = [0; 1024];
                let h: *mut c_void = workspace_active();
                if !h.is_null() && h == workspace_find(SHEETS) {
                    let index: i32 =
                        ((SendMessageW(GetDlgItem(h, 10), 392u32, 0u64, 0i64) as u32) as i32) - 1;
                    let page: *mut Json = at(
                        property(plan(), c"layout.sheets".as_ptr().cast_mut()),
                        index,
                    );
                    snprintf(
                        &raw mut key as *mut i8,
                        size_of::<[i8; 1024]>(),
                        c"layout/pages%s%s".as_ptr().cast_mut(),
                        if !page.is_null() {
                            c"/".as_ptr().cast_mut()
                        } else {
                            c"".as_ptr().cast_mut()
                        },
                        id(page),
                    );
                } else if !h.is_null() {
                    snprintf(
                        &raw mut key as *mut i8,
                        size_of::<[i8; 1024]>(),
                        c"cmd:%d".as_ptr().cast_mut(),
                        ESTIMATE,
                    );
                } else if app.view == PLAN_VIEW {
                    snprintf(
                        &raw mut key as *mut i8,
                        size_of::<[i8; 1024]>(),
                        c"doc/planviews/%s".as_ptr().cast_mut(),
                        text(plan(), c"activeLayerSet".as_ptr().cast_mut()),
                    );
                } else {
                    let saved: *mut Json =
                        find_id(get(plan(), c"cameras".as_ptr().cast_mut()), id(app.lens));
                    snprintf(
                        &raw mut key as *mut i8,
                        size_of::<[i8; 1024]>(),
                        c"doc/%s%s%s".as_ptr().cast_mut(),
                        if !get(app.lens, c"section".as_ptr().cast_mut()).is_null() {
                            c"sections".as_ptr().cast_mut()
                        } else {
                            c"cameras".as_ptr().cast_mut()
                        },
                        if !saved.is_null() {
                            c"/".as_ptr().cast_mut()
                        } else {
                            c"".as_ptr().cast_mut()
                        },
                        id(saved),
                    );
                }
                panel_reveal(P_PROJECT, &raw mut key as *mut i8);
                break 'cases1;
            }
            _ => {
                return false;
            }
        }
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn view_shortcut(key: i32, ctrl: bool, shift: bool, alt: bool) -> bool {
    if alt_graph() {
        return false;
    }
    let cmd: i32 = shortcut_command(key, ctrl, shift, alt);
    return (cmd >= VIEW_SWAP && cmd <= VIEW_CLOSE_ALL && (view_command(cmd) as i32) != 0);
}

unsafe fn menu_line(m: *mut c_void, cmd: i32, text0: *mut u16, enabled: bool, checked: bool) {
    AppendMenuW(
        m,
        ((0 | (if (enabled as i32) != 0 { 0 } else { 1 }))
            | (if (checked as i32) != 0 { 8 } else { 0 })) as u32,
        cmd as u64,
        text0,
    );
}

unsafe fn tile_menu(m: *mut c_void) {
    menu_line(m, VIEW_TABS, wide_ptr!("Tab Windows"), true, !app.tiled);
    menu_line(
        m,
        VIEW_HORIZONTAL,
        wide_ptr!("Tile Horizontally"),
        true,
        book.tile == VIEW_HORIZONTAL,
    );
    menu_line(
        m,
        VIEW_VERTICAL,
        wide_ptr!("Tile Vertically\tShift+F6"),
        true,
        book.tile == VIEW_VERTICAL,
    );
}

#[no_mangle]
pub unsafe extern "C" fn view_menu(m: *mut c_void, first: i32) {
    while GetMenuItemCount(m) > first {
        DeleteMenu(m, first as u32, 1024u32);
    }
    let many: bool = book.tabs.n > 1;
    {
        let mut i: i32 = VIEW_SWAP;
        while i <= VIEW_PREVIOUS {
            EnableMenuItem(
                m,
                i as u32,
                (0 | (if (many as i32) != 0 { 0 } else { 1 })) as u32,
            );
            i += 1;
        }
    }
    CheckMenuItem(m, VIEW_TABS as u32, (if !app.tiled { 8 } else { 0 }) as u32);
    CheckMenuItem(
        m,
        VIEW_HORIZONTAL as u32,
        (if book.tile == VIEW_HORIZONTAL { 8 } else { 0 }) as u32,
    );
    CheckMenuItem(
        m,
        VIEW_VERTICAL as u32,
        (if book.tile == VIEW_VERTICAL { 8 } else { 0 }) as u32,
    );
    AppendMenuW(m, 2048u32, 0u64, null_mut::<u16>());
    {
        let mut i: i32 = 0;
        while i < book.tabs.n && i < 8 {
            {
                let mut label: [u16; 384] = [0; 384];
                let mut title: [u16; 784] = [0; 784];
                let n: i32 = swprintf(
                    &raw mut title as *mut u16,
                    (((size_of::<[u16; 784]>() / size_of::<u16>()) as i32) as usize),
                    wide_ptr!("&%d   "),
                    i + 1,
                );
                escape_menu(
                    (&raw mut title as *mut u16).offset(n as isize),
                    (((size_of::<[u16; 784]>() / size_of::<u16>()) as i32) - n),
                    view_label(
                        *(&raw mut book.tabs.order as *mut i32).offset(i as isize),
                        &raw mut label as *mut u16,
                    ),
                );
                menu_line(
                    m,
                    VIEW_FIRST + i,
                    &raw mut title as *mut u16,
                    true,
                    i == current_index(),
                );
            }
            i += 1;
        }
    }
    menu_line(m, VIEW_MORE, wide_ptr!("More Windows..."), true, false);
}

unsafe fn hit_tab(h: *mut c_void, pt: tagPOINT) -> i32 {
    let mut hit: tagTCHITTESTINFO = tagTCHITTESTINFO { pt: pt, ..zeroed() };
    let i: i32 = SendMessageW(h, (4864 + 13) as u32, 0u64, &raw mut hit as i64) as i32;
    return if i >= 0 && i < book.tabs.n {
        i
    } else {
        (-1i32)
    };
}

unsafe fn view_popup(slot: i32, screen: tagPOINT) {
    let m: *mut c_void = CreatePopupMenu();
    menu_line(m, VIEW_RENAME, wide_ptr!("Rename View..."), true, false);
    menu_line(
        m,
        VIEW_CLOSE,
        wide_ptr!("Close View\tCtrl+W"),
        slot != 0,
        false,
    );
    menu_line(
        m,
        VIEW_CLOSE_OTHERS,
        wide_ptr!("Close All But This"),
        book.tabs.n > (if slot != 0 { 2 } else { 1 }),
        false,
    );
    menu_line(
        m,
        VIEW_CLOSE_3D,
        wide_ptr!("Close All 3D Views"),
        view_has_3d(),
        false,
    );
    menu_line(
        m,
        VIEW_CLOSE_ALL,
        wide_ptr!("Close All Views"),
        book.tabs.n > 1,
        false,
    );
    AppendMenuW(m, 2048u32, 0u64, null_mut::<u16>());
    tile_menu(m);
    AppendMenuW(m, 2048u32, 0u64, null_mut::<u16>());
    menu_line(
        m,
        VIEW_PROJECT,
        wide_ptr!("Show in Project Browser"),
        true,
        false,
    );
    let cmd: i32 = native_popup(m, (256 | 2) as u32, screen.x, screen.y, app.main);
    DestroyMenu(m);
    if cmd == VIEW_CLOSE {
        close_view(slot);
    } else if cmd == VIEW_RENAME {
        rename_view(slot);
    } else if cmd != 0 {
        if cmd == VIEW_PROJECT || cmd == VIEW_CLOSE_OTHERS {
            change_view(slot);
        }
        view_command(cmd);
    }
}

unsafe fn close_hit(h: *mut c_void, i: i32, pt: tagPOINT) -> bool {
    let mut r: tagRECT = zeroed::<tagRECT>();
    return i >= 0
        && (*(&raw mut book.tabs.order as *mut i32).offset(i as isize)) != 0
        && (SendMessageW(h, (4864 + 10) as u32, i as u64, &raw mut r as i64) as i32) != 0
        && pt.x >= r.right - ui_px(22);
}

unsafe fn tab_hover(h: *mut c_void, i: i32, pt: tagPOINT) {
    let hot: i32 = (if i < 0 {
        (-1i32)
    } else {
        (*(&raw mut book.tabs.order as *mut i32).offset(i as isize))
    });
    let close: bool = close_hit(h, i, pt);
    let mut after: bool = false;
    let mut drop0: i32 = -1i32;
    if i >= 0 && (book.dragging as i32) != 0 && hot != book.drag {
        let mut r: tagRECT = zeroed::<tagRECT>();
        if (SendMessageW(h, (4864 + 10) as u32, i as u64, &raw mut r as i64) as i32) != 0 {
            drop0 = hot;
            after = pt.x > (r.left + r.right) / 2;
        }
    }
    if hot == book.hot
        && (book.hot_close as i32) == (close as i32)
        && book.drop == drop0
        && (book.after as i32) == (after as i32)
    {
        return;
    }
    if hot >= 0 && book.hot < 0 {
        let mut track: tagTRACKMOUSEEVENT = tagTRACKMOUSEEVENT {
            cbSize: (size_of::<tagTRACKMOUSEEVENT>() as u32),
            dwFlags: 2u32,
            hwndTrack: h,
            dwHoverTime: 0u32,
        };
        TrackMouseEvent(&raw mut track);
    }
    if (book.hot_close as i32) != (close as i32) {
        let tips: *mut c_void = SendMessageW(h, (4864 + 45) as u32, 0u64, 0i64) as *mut c_void;
        if !tips.is_null() {
            SendMessageW(tips, (1024 + 28) as u32, 0u64, 0i64);
        }
    }
    book.hot = hot;
    book.hot_close = close;
    book.after = after;
    book.drop = drop0;
    InvalidateRect(h, null_mut::<tagRECT>(), 0);
}

unsafe extern "C" fn tab_proc(
    h: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    sid: u64,
    data: u64,
) -> i64 {
    sid;
    data;
    let mut pt: tagPOINT = tagPOINT {
        x: ((((lp as u64) & 65535u64) as u16) as i16) as i32,
        y: (((((lp as u64) >> 16) & 65535u64) as u16) as i16) as i32,
    };
    if msg == 78u32 && (view_tip(lp as *mut tagNMHDR) as i32) != 0 {
        return 0i64;
    }
    if msg == 512u32 {
        tab_hover(h, hit_tab(h, pt), pt);
    }
    if msg == 675u32 {
        tab_hover(h, -1i32, pt);
    }
    if msg == 513u32 {
        let i: i32 = hit_tab(h, pt);
        if close_hit(h, i, pt) {
            book.closing = *(&raw mut book.tabs.order as *mut i32).offset(i as isize);
            SetCapture(h);
            return 0i64;
        }
        let result: i64 = DefSubclassProc(h, msg, wp, lp);
        if i >= 0 {
            book.drag = *(&raw mut book.tabs.order as *mut i32).offset(i as isize);
            book.start = pt;
            book.dragging = false;
            SetCapture(h);
        }
        return result;
    }
    if msg == 512u32 && book.drag >= 0 && GetCapture() == h && (wp & 1u64) != 0 {
        if abs(pt.x - book.start.x) > ui_metric(68) {
            book.dragging = true;
        }
        if book.dragging {
            tab_hover(h, hit_tab(h, pt), pt);
            SetCursor(LoadCursorW(
                null_mut::<c_void>(),
                (32644u16 as u64) as *mut u16,
            ));
            return 0i64;
        }
    }
    if msg == 514u32 && book.closing != 0 {
        let slot: i32 = book.closing;
        let i: i32 = hit_tab(h, pt);
        book.closing = 0;
        if GetCapture() == h {
            ReleaseCapture();
        }
        if (close_hit(h, i, pt) as i32) != 0
            && (*(&raw mut book.tabs.order as *mut i32).offset(i as isize)) == slot
        {
            close_view(slot);
        }
        return 0i64;
    }
    if msg == 514u32 && book.drag >= 0 {
        let slot: i32 = book.drag;
        let mut i: i32 = hit_tab(h, pt);
        let moved: bool = book.dragging;
        book.drag = -1i32;
        if GetCapture() == h {
            ReleaseCapture();
        }
        if moved {
            if i >= 0 {
                let mut r: tagRECT = zeroed::<tagRECT>();
                (SendMessageW(h, (4864 + 10) as u32, i as u64, &raw mut r as i64) as i32);
                if pt.x > (r.left + r.right) / 2 {
                    i += 1;
                }
            }
            tab_reorder(
                &raw mut book.tabs,
                slot,
                (if i < 0 {
                    (if pt.x < 0 {
                        (*(&raw mut book.tabs.order as *mut i32).offset(0isize))
                    } else {
                        (-1i32)
                    })
                } else {
                    (if i < book.tabs.n {
                        (*(&raw mut book.tabs.order as *mut i32).offset(i as isize))
                    } else {
                        (-1i32)
                    })
                }),
            );
            view_sync();
            update_ui();
            return 0i64;
        }
    }
    if msg == 533u32 || msg == 31u32 {
        book.drag = -1i32;
        book.dragging = false;
        book.closing = 0;
        tab_hover(h, -1i32, pt);
        if msg == 31u32 && GetCapture() == h {
            ReleaseCapture();
        }
    }
    if msg == 519u32 || msg == 515u32 {
        let i: i32 = hit_tab(h, pt);
        if i >= 0 {
            if msg == 519u32 {
                close_view(*(&raw mut book.tabs.order as *mut i32).offset(i as isize));
            } else {
                tile_views(if (app.tiled as i32) != 0 {
                    VIEW_TABS
                } else {
                    VIEW_VERTICAL
                });
            }
        }
        return 0i64;
    }
    if msg == 123u32 {
        let mut client: tagPOINT = pt;
        let mut i: i32 = current_index();
        if pt.x == (-1i32) && pt.y == (-1i32) {
            GetCursorPos(&raw mut pt);
        } else {
            ScreenToClient(h, &raw mut client);
            i = hit_tab(h, client);
        }
        if i < 0 {
            return 0i64;
        }
        view_popup(
            *(&raw mut book.tabs.order as *mut i32).offset(i as isize),
            pt,
        );
        return 0i64;
    }
    return DefSubclassProc(h, msg, wp, lp);
}

#[no_mangle]
pub unsafe extern "C" fn views_dispose() {
    section_reset();
    book.updating = true;
    {
        let mut i: i32 = 0;
        while i < VIEW_LIMIT - VIEW_FIRST {
            release_view(i);
            i += 1;
        }
    }
    memset(&raw mut book as *mut c_void, 0, size_of::<Windows>());
    book.live = {
        let value = {
            let value = {
                let value = -1i32;
                book.drop = value;
                value
            };
            book.hot = value;
            value
        };
        book.drag = value;
        value
    };
    app.tiled = false;
    app.tiled_view = 0;
}

#[no_mangle]
pub unsafe extern "C" fn views_init() {
    views_dispose();
    (*(&raw mut book.entries as *mut View).offset(0isize)).kind = PLAN_VIEW;
    book.tile = VIEW_TABS;
    tab_touch(&raw mut book.tabs, 0);
    app.view = PLAN_VIEW;
    if !app.tab.is_null() {
        SetWindowSubclass(app.tab, tab_proc as *mut c_void, 2u64, 0u64);
        let tip: *mut c_void = SendMessageW(app.tab, (4864 + 45) as u32, 0u64, 0i64) as *mut c_void;
        if !tip.is_null() {
            SendMessageW(tip, (1024 + 24) as u32, 0u64, ui_px(720) as i64);
        }
    }
    view_sync();
}

// A scrollable host keeps every control reachable in a small tile. The dialog
// itself expands with the host when there is more than the minimum space.

unsafe fn size_workspace(entry: *mut View) {
    if (*entry).editor.is_null() || ((*entry).resizing as i32) != 0 || (*entry).minimum.cx == 0 {
        return;
    }
    (*entry).resizing = true;
    let h: *mut c_void = (*entry).child;
    let mut r: tagRECT = zeroed::<tagRECT>();
    GetClientRect(h, &raw mut r);
    let style: i64 = GetWindowLongPtrW(h, -16i32);
    let mx: i32 = MulDiv((*entry).minimum.cx, ui_dpi(), (*entry).minimum_dpi);
    let my: i32 = MulDiv((*entry).minimum.cy, ui_dpi(), (*entry).minimum_dpi);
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
        ..zeroed()
    };
    SetScrollInfo(h, 0, &raw mut si, 1);
    si.nMax = cy - 1;
    si.nPage = fmax(1.0f64, r.bottom as f64) as u32;
    SetScrollInfo(h, 1, &raw mut si, 1);
    MoveWindow(
        (*entry).editor,
        -GetScrollPos(h, 0),
        -GetScrollPos(h, 1),
        width,
        cy,
        1,
    );
    (*entry).resizing = false;
}

// Keyboard navigation can land on a control outside a small tile.

#[no_mangle]
pub unsafe extern "C" fn workspace_focus(field: *mut c_void) {
    let entry: *mut View = (&raw mut book.entries as *mut View).offset(view_active() as isize);
    let h: *mut c_void = (*entry).child;
    if field.is_null() || h.is_null() || IsChild((*entry).editor, field) == 0 {
        return;
    }
    let mut r: tagRECT = zeroed::<tagRECT>();
    let mut box_: tagRECT = zeroed::<tagRECT>();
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

unsafe fn scroll_workspace(entry: *mut View, bar: i32, cmd: i32, lines: i32) {
    let mut si: tagSCROLLINFO = tagSCROLLINFO {
        cbSize: (size_of::<tagSCROLLINFO>() as u32),
        fMask: (((1 | 2) | 4) | 16) as u32,
        ..zeroed()
    };
    if GetScrollInfo((*entry).child, bar, &raw mut si) == 0 {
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
    SetScrollInfo((*entry).child, bar, &raw mut si, 1);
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
    sid;
    let entry: *mut View = data as *mut View;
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
                let total: *mut i32 =
                    (&raw mut (*entry).wheel as *mut i32).offset((horizontal as i32) as isize);
                *total += (((((wp >> 16) & 65535u64) as u16) as i16) as i32)
                    * (if msg == 526u32 { (-1i32) } else { 1 });
                let amount: i32 = (*total) / 120;
                *total %= 120;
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

unsafe fn find_workspace(kind: i32, editor: *mut c_void) -> i32 {
    {
        let mut i: i32 = 0;
        while i < book.tabs.n {
            {
                let slot: i32 = *(&raw mut book.tabs.order as *mut i32).offset(i as isize);
                let entry: *mut View = (&raw mut book.entries as *mut View).offset(slot as isize);
                if !(*entry).editor.is_null()
                    && (if !editor.is_null() {
                        (((*entry).editor == editor) as i32)
                    } else {
                        (((*entry).kind == kind) as i32)
                    }) != 0
                {
                    return slot;
                }
            }
            i += 1;
        }
    }
    return -1i32;
}

#[no_mangle]
pub unsafe extern "C" fn workspace_find(kind: i32) -> *mut c_void {
    let slot: i32 = find_workspace(kind, null_mut::<c_void>());
    return (if slot >= 0 {
        (*(&raw mut book.entries as *mut View).offset(slot as isize)).editor
    } else {
        null_mut::<c_void>()
    });
}

#[no_mangle]
pub unsafe extern "C" fn workspace_active() -> *mut c_void {
    return (*(&raw mut book.entries as *mut View).offset(view_active() as isize)).editor;
}

#[no_mangle]
pub unsafe extern "C" fn workspace_label(editor: *mut c_void, name: *mut i8) {
    let slot: i32 = find_workspace(0, editor);
    if slot < 0 {
        return;
    }
    wide(
        &raw mut (*(&raw mut book.entries as *mut View).offset(slot as isize)).label as *mut u16,
        ((size_of::<[u16; 180]>() / size_of::<u16>()) as i32),
        name,
    );
    view_sync();
    update_ui();
}

#[no_mangle]
pub unsafe extern "C" fn workspace_show(kind: i32) -> bool {
    let slot: i32 = find_workspace(kind, null_mut::<c_void>());
    if slot < 0 {
        return false;
    }
    if view_active() != slot {
        change_view(slot);
    }
    SendMessageW(
        (*(&raw mut book.entries as *mut View).offset(slot as isize)).editor,
        (32768 + 50) as u32,
        0u64,
        0i64,
    );
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn workspace_open(
    kind: i32,
    resource: i32,
    dlg: *mut c_void,
    data: *mut c_void,
    dispose: *mut c_void,
) -> bool {
    let mut slot: i32 = 1;
    while (slot < VIEW_LIMIT - VIEW_FIRST
        && (*(&raw mut book.entries as *mut View).offset(slot as isize)).kind != 0)
    {
        slot += 1;
    }
    if ((book.updating as i32) != 0
        || book.tabs.n <= 0
        || book.tabs.n >= ((size_of::<[i32; 32]>() / size_of::<i32>()) as i32)
        || app.main.is_null()
        || slot >= VIEW_LIMIT - VIEW_FIRST
        || !workspace_find(kind).is_null())
    {
        return false;
    }
    let entry: *mut View = (&raw mut book.entries as *mut View).offset(slot as isize);
    (*entry).child = CreateWindowExW(
        65536u32,
        wide_ptr!("STATIC"),
        wide_ptr!(""),
        (((1073741824 | 67108864) | 33554432) | 256) as u32,
        0,
        0,
        1,
        1,
        app.main,
        null_mut::<c_void>(),
        app.instance,
        null_mut::<c_void>(),
    );
    if (*entry).child.is_null() {
        return false;
    }
    if SetWindowSubclass(
        (*entry).child,
        workspace_proc as *mut c_void,
        1u64,
        entry as u64,
    ) != 0
    {
        (*entry).editor = CreateDialogParamW(
            app.instance,
            ((resource as u16) as u64) as *mut u16,
            (*entry).child,
            dlg,
            data as i64,
        );
    }
    if (*entry).editor.is_null() {
        release_view(slot);
        return false;
    }
    (*entry).kind = kind;
    (*entry).data = data;
    (*entry).dispose = dispose;
    let mut r: tagRECT = zeroed::<tagRECT>();
    GetClientRect((*entry).editor, &raw mut r);
    (*entry).minimum = tagSIZE {
        cx: r.right,
        cy: r.bottom,
    };
    (*entry).minimum_dpi = ui_dpi();
    theme_apply((*entry).editor);
    ShowWindow((*entry).editor, 8);
    (*(&raw mut book.placement as *mut i32).offset(book.tabs.n as isize)) = slot;
    change_view(slot);
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn workspace_close(editor: *mut c_void) {
    if !editor.is_null() {
        close_view(find_workspace(0, editor));
    }
}

#[no_mangle]
pub unsafe extern "C" fn workspace_command(cmd: i32) -> bool {
    let editor: *mut c_void = workspace_active();
    return !editor.is_null()
        && SendMessageW(editor, (32768 + 51) as u32, cmd as u64, 0i64) != 0i64;
}

#[no_mangle]
pub unsafe extern "C" fn workspace_input(msg: *mut tagMSG) -> bool {
    if (*msg).hwnd.is_null() || book.tabs.n == 0 {
        return false;
    }
    let key: bool = (*msg).message == 256u32 || (*msg).message == 260u32;
    if !key
        && (*msg).message != 513u32
        && (*msg).message != 516u32
        && (*msg).message != 519u32
        && (*msg).message != 522u32
        && (*msg).message != 526u32
        && (*msg).message != 257u32
    {
        return false;
    }
    {
        let mut i: i32 = 0;
        'cycle1: while i < book.tabs.n {
            {
                let slot: i32 = *(&raw mut book.tabs.order as *mut i32).offset(i as isize);
                let editor: *mut c_void =
                    (*(&raw mut book.entries as *mut View).offset(slot as isize)).editor;
                if editor.is_null() || ((*msg).hwnd != editor && IsChild(editor, (*msg).hwnd) == 0)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if view_active() != slot {
                    change_view(slot);
                }
                if (key as i32) != 0 && !alt_graph() {
                    let ctrl: bool = ((GetKeyState(17) as i32) < 0);
                    let shift: bool = ((GetKeyState(16) as i32) < 0);
                    let alt: bool = ((GetKeyState(18) as i32) < 0);
                    let repeat: bool = (((*msg).lParam & ((1 << 30) as i64)) != 0i64);
                    let k: i32 = (*msg).wParam as i32;
                    let mut name: [u16; 64] = [
                        0u16, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                    ];
                    GetClassNameW(
                        (*msg).hwnd,
                        &raw mut name as *mut u16,
                        ((size_of::<[u16; 64]>() / size_of::<u16>()) as i32),
                    );
                    let field: bool = _wcsicmp(&raw mut name as *mut u16, wide_ptr!("Edit")) == 0
                        || _wcsicmp(&raw mut name as *mut u16, wide_ptr!("ComboBox")) == 0;
                    let layout: bool = editor == workspace_find(SHEETS);
                    if !layout && (ctrl as i32) != 0 && !alt && !shift && k == 70 {
                        let search: *mut c_void = GetDlgItem(editor, 22);
                        if !search.is_null() {
                            workspace_focus(search);
                            SetFocus(search);
                            SendMessageW(search, 177u32, 0u64, -1i32 as i64);
                            return true;
                        }
                    }
                    if !layout && !field && k == 8 && !ctrl && !shift && !alt {
                        if !repeat {
                            workspace_command(DELETE_ITEM);
                        }
                        return true;
                    }
                    if !field
                        && (layout as i32) != 0
                        && SendMessageW(editor, (32768 + 53) as u32, k as u64, (*msg).lParam) != 0
                    {
                        return true;
                    }
                    if !layout && k == 27 && !ctrl && !alt {
                        if !repeat {
                            SendMessageW(editor, 273u32, 2u64, 0i64);
                        }
                        return true;
                    }
                    if !field || (ctrl as i32) != 0 {
                        let cmd: i32 = shortcut_for_view(
                            if (layout as i32) != 0 {
                                SHEETS
                            } else {
                                ESTIMATE
                            },
                            k,
                            ctrl,
                            shift,
                            alt,
                        );
                        let window: bool = cmd >= VIEW_SWAP && cmd <= VIEW_CLOSE_ALL;
                        if cmd != 0 && (!field || (window as i32) != 0) {
                            if (repeat as i32) != 0 && !hotkey_repeat(cmd) {
                                return true;
                            }
                            if window {
                                return view_command(cmd);
                            }
                            if !workspace_command(cmd) {
                                SendMessageW(app.main, 273u32, cmd as u64, 0i64);
                            }
                            return true;
                        }
                    }
                    if !layout && !field && k == 13 && (*msg).hwnd == GetDlgItem(editor, 10) {
                        if !repeat {
                            workspace_command(SPEC);
                        }
                        return true;
                    }
                }
                if IsDialogMessageW(editor, msg) != 0 {
                    return true;
                }
                TranslateMessage(msg);
                DispatchMessageW(msg);
                return true;
            }
            i += 1;
        }
    }
    return false;
}
