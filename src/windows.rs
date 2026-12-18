use architect::*;
#[no_mangle]
pub static mut app: App = unsafe { zeroed::<App>() };
static mut filter: [u16; 60] = unsafe {
    [
        79u16, 112, 101, 110, 32, 65, 114, 99, 104, 105, 116, 101, 99, 116, 32, 80, 108, 97, 110,
        32, 40, 42, 46, 104, 111, 117, 115, 101, 41, 0, 42, 46, 104, 111, 117, 115, 101, 0, 74, 83,
        79, 78, 32, 40, 42, 46, 106, 115, 111, 110, 41, 0, 42, 46, 106, 115, 111, 110, 0, 0,
    ]
};
static mut views: [*mut u16; 8] = unsafe {
    [
        wide_ptr!("Floor Plan"),
        wide_ptr!("3D Overview"),
        wide_ptr!("Walkthrough"),
        wide_ptr!("Framing"),
        wide_ptr!("Front Elevation"),
        wide_ptr!("Side Elevation"),
        wide_ptr!("Isometric"),
        wide_ptr!("Floor Overview"),
    ]
};
static mut tool_names: [*mut u16; 37] = unsafe {
    [
        wide_ptr!("Select Objects"),
        wide_ptr!("Straight Exterior Wall"),
        wide_ptr!("Straight Interior Wall"),
        wide_ptr!("Room Divider"),
        wide_ptr!("Half Wall"),
        wide_ptr!("Foundation Wall"),
        wide_ptr!("Rectangular Room"),
        wide_ptr!("Hinged Door"),
        wide_ptr!("Window"),
        wide_ptr!("Cased Opening"),
        wide_ptr!("Stairs"),
        wide_ptr!("Beam"),
        wide_ptr!("Draw Line"),
        wide_ptr!("Rectangle"),
        wide_ptr!("Circle"),
        wide_ptr!("Draw Arc"),
        wide_ptr!("Text"),
        wide_ptr!("Manual Dimension"),
        wide_ptr!("Arrow"),
        wide_ptr!("Place Library Object"),
        wide_ptr!("Material Painter"),
        wide_ptr!("Patio"),
        wide_ptr!("Driveway"),
        wide_ptr!("Sidewalk"),
        wide_ptr!("Deck"),
        wide_ptr!("Cold Water"),
        wide_ptr!("Hot Water"),
        wide_ptr!("Drain"),
        wide_ptr!("Supply Duct"),
        wide_ptr!("Connect Electrical"),
        wide_ptr!("Break Wall"),
        wide_ptr!("Terrain Perimeter"),
        wide_ptr!("Elevation Point"),
        wide_ptr!("Elevation Line"),
        wide_ptr!("Hill"),
        wide_ptr!("Valley"),
        wide_ptr!("Walkthrough Path"),
    ]
};
#[repr(C)]
#[derive(Copy, Clone)]
struct Button {
    pub cmd: i32,
    pub name: *mut u16,
}
static mut render_buttons: [Button; 17] = unsafe {
    [
        Button {
            cmd: SHADED,
            name: wide_ptr!("Standard"),
        },
        Button {
            cmd: LINE_MODE,
            name: wide_ptr!("Vector"),
        },
        Button {
            cmd: R_PBR,
            name: wide_ptr!("Physically Based"),
        },
        Button {
            cmd: CLAY,
            name: wide_ptr!("Clay"),
        },
        Button {
            cmd: R_GLASS,
            name: wide_ptr!("Glass"),
        },
        Button {
            cmd: R_TECH,
            name: wide_ptr!("Technical"),
        },
        Button {
            cmd: R_WATER,
            name: wide_ptr!("Watercolor"),
        },
        Button {
            cmd: R_HAND,
            name: wide_ptr!("Hand Drawn"),
        },
        Button {
            cmd: R_DUO,
            name: wide_ptr!("Duotone"),
        },
        zeroed::<Button>(),
        Button {
            cmd: SUN_ON,
            name: wide_ptr!("Sun"),
        },
        Button {
            cmd: R_AO,
            name: wide_ptr!("Occlusion"),
        },
        Button {
            cmd: R_BLOOM,
            name: wide_ptr!("Bloom"),
        },
        Button {
            cmd: R_OPTIONS,
            name: wide_ptr!("Options"),
        },
        Button {
            cmd: SUN_DATE,
            name: wide_ptr!("Sun Time"),
        },
        Button {
            cmd: SUN_STUDY,
            name: wide_ptr!("Sun Study"),
        },
        Button {
            cmd: R_EXPORT,
            name: wide_ptr!("Picture"),
        },
    ]
};
static mut camera_buttons: [Button; 17] = unsafe {
    [
        Button {
            cmd: CAM_EDIT,
            name: wide_ptr!("Edit"),
        },
        Button {
            cmd: CAM_SAVE,
            name: wide_ptr!("Save"),
        },
        Button {
            cmd: CAM_RESET,
            name: wide_ptr!("Reset"),
        },
        Button {
            cmd: FIT,
            name: wide_ptr!("Fit"),
        },
        Button {
            cmd: CAM_ISO_PREV,
            name: wide_ptr!("Previous Corner"),
        },
        Button {
            cmd: CAM_ISO_NEXT,
            name: wide_ptr!("Next Corner"),
        },
        Button {
            cmd: CAM_LOWER,
            name: wide_ptr!("Lower Floors"),
        },
        zeroed::<Button>(),
        Button {
            cmd: NAV_ORBIT,
            name: wide_ptr!("Orbit"),
        },
        Button {
            cmd: NAV_PAN,
            name: wide_ptr!("Pan"),
        },
        Button {
            cmd: NAV_DOLLY,
            name: wide_ptr!("Dolly"),
        },
        Button {
            cmd: NAV_TILT,
            name: wide_ptr!("Tilt"),
        },
        Button {
            cmd: NAV_CENTER,
            name: wide_ptr!("Center"),
        },
        Button {
            cmd: NAV_FOCUS,
            name: wide_ptr!("Focus"),
        },
        zeroed::<Button>(),
        Button {
            cmd: NAV_HIDE,
            name: wide_ptr!("Hide Walls"),
        },
        Button {
            cmd: NAV_SPIN,
            name: wide_ptr!("Spin"),
        },
    ]
};
#[no_mangle]
pub unsafe extern "C" fn notice(message: *mut u16) {
    if spec_result(false) {
        return;
    }
    native_prompt(
        app.main,
        message,
        wide_ptr!("Open Architect"),
        (0 | 64) as u32,
    );
}

unsafe fn child(cls: *mut u16, style: u32, cmd: i32) -> *mut c_void {
    let h: *mut c_void = CreateWindowExW(
        0u32,
        cls,
        wide_ptr!(""),
        ((1073741824 | 268435456) as u32) | style,
        0,
        0,
        0,
        0,
        app.main,
        (cmd as i64) as *mut c_void,
        app.instance,
        null_mut::<c_void>(),
    );
    SendMessageW(h, 48u32, app.font as u64, 0i64);
    return h;
}

unsafe fn toolbar(cmd: i32, buttons: *mut Button, n: i32) -> *mut c_void {
    let h: *mut c_void = child(
        wide_ptr!("ToolbarWindow32"),
        ((((64 | 4) | 8) | 256) | 2048) as u32,
        cmd,
    );
    SendMessageW(h, (1024 + 30) as u32, (size_of::<_TBBUTTON>() as u64), 0i64);
    SendMessageW(
        h,
        (1024 + 31) as u32,
        0u64,
        ((((((((ui_px(30) as u64) & 65535u64) as u16) as u32)
            | (((((ui_px(30) as u64) & 65535u64) as u16) as u32) << 16)) as i32) as u32)
            as i64),
    );
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let entry: *mut Button = buttons.offset(i as isize);
                let mut b: _TBBUTTON = zeroed::<_TBBUTTON>();
                if (*entry).cmd == 0 {
                    b.fsStyle = 1u8;
                    b.iBitmap = ui_px(7);
                } else {
                    b.idCommand = (*entry).cmd;
                    b.fsState = 4u8;
                    b.iBitmap = -2i32;
                    b.fsStyle = (16 | 64) as u8;
                    b.iString = (*entry).name as i64;
                }
                SendMessageW(h, (1024 + 68) as u32, 1u64, &raw mut b as i64);
            }
            i += 1;
        }
    }
    SendMessageW(
        h,
        (1024 + 60) as u32,
        (if buttons == (&raw mut camera_buttons as *mut Button)
            || buttons == (&raw mut render_buttons as *mut Button)
        {
            1
        } else {
            0
        }) as u64,
        0i64,
    );
    return h;
}

#[no_mangle]
pub unsafe extern "C" fn arrange_windows() {
    if app.status.is_null() {
        return;
    }
    let mut r: tagRECT = zeroed::<tagRECT>();
    GetClientRect(app.main, &raw mut r);
    let w: i32 = r.right;
    let h: i32 = r.bottom;
    let status0: bool = option(app.prefs, c"showStatusBar".as_ptr().cast_mut(), true);
    let tab_height: i32 = ui_px(27);
    let bar_height: i32 = ui_px(32);
    let status_height: i32 = ui_px(24);
    let y: i32 = tools_arrange(w);
    let mut bottom: i32 = if (status0 as i32) != 0 {
        status_height
    } else {
        0
    };
    bottom += edit_arrange(w, h - bottom);
    let work: tagRECT = dock_arrange(tagRECT {
        left: 0,
        top: y,
        right: w,
        bottom: h - bottom,
    });
    let x: i32 = work.left;
    let span: i32 = fmax(1.0f64, (work.right - x) as f64) as i32;
    let camera_height: i32 = if ((app.tiled as i32) != 0 || app.view != PLAN_VIEW)
        && (option(app.prefs, c"cameraBar".as_ptr().cast_mut(), true) as i32) != 0
    {
        bar_height
    } else {
        0
    };
    let render_height: i32 = if ((app.tiled as i32) != 0 || app.view != PLAN_VIEW)
        && (flag(app.prefs, c"renderingBar".as_ptr().cast_mut()) as i32) != 0
    {
        bar_height
    } else {
        0
    };
    ShowWindow(app.status, if (status0 as i32) != 0 { 5 } else { 0 });
    view_tabs_arrange(x, y, span);
    let iso: bool = is(
        app.lens,
        c"view".as_ptr().cast_mut(),
        c"isometric".as_ptr().cast_mut(),
    );
    SendMessageW(
        app.camera_bar,
        (1024 + 4) as u32,
        CAM_ISO_PREV as u64,
        (!iso as i32) as i64,
    );
    SendMessageW(
        app.camera_bar,
        (1024 + 4) as u32,
        CAM_ISO_NEXT as u64,
        (!iso as i32) as i64,
    );
    SendMessageW(
        app.camera_bar,
        (1024 + 4) as u32,
        CAM_LOWER as u64,
        (!is(
            app.lens,
            c"view".as_ptr().cast_mut(),
            c"floor-overview".as_ptr().cast_mut(),
        ) as i32) as i64,
    );
    let mut camera_size: tagSIZE = zeroed::<tagSIZE>();
    SendMessageW(
        app.camera_bar,
        (1024 + 83) as u32,
        0u64,
        &raw mut camera_size as i64,
    );
    let label_w: i32 = clamp(
        (span - camera_size.cx - ui_px(8)) as f64,
        0.0f64,
        ui_px(240) as f64,
    ) as i32;
    MoveWindow(
        app.camera_title,
        x + ui_px(6),
        y + tab_height,
        fmax(1.0f64, (label_w - ui_px(8)) as f64) as i32,
        bar_height,
        1,
    );
    MoveWindow(
        app.camera_bar,
        x + label_w,
        y + tab_height,
        span - label_w,
        bar_height,
        1,
    );
    ShowWindow(
        app.camera_title,
        if camera_height != 0 && label_w > ui_px(10) {
            5
        } else {
            0
        },
    );
    ShowWindow(app.camera_bar, if camera_height != 0 { 5 } else { 0 });
    MoveWindow(
        app.render_bar,
        x,
        y + tab_height + camera_height,
        span,
        bar_height,
        1,
    );
    ShowWindow(app.render_bar, if render_height != 0 { 5 } else { 0 });
    let mut viewport: tagRECT = tagRECT {
        left: x,
        top: y + tab_height + camera_height + render_height,
        right: x + span,
        bottom: h - bottom,
    };
    viewport.bottom -= solar_arrange(viewport);
    view_arrange(viewport);
    MoveWindow(app.status, 0, h - status_height, w, status_height, 1);
    status();
}

#[repr(C)]
#[derive(Copy, Clone)]
struct WindowsRecord156 {
    pub key: *mut i8,
    pub label: *mut u16,
    pub width: i32,
    pub show: bool,
}
static mut status_fields: [WindowsRecord156; 6] = unsafe {
    [
        WindowsRecord156 {
            key: c"floor".as_ptr().cast_mut(),
            label: wide_ptr!("Floor Level / Layout Page"),
            width: 102,
            show: true,
        },
        WindowsRecord156 {
            key: c"layer".as_ptr().cast_mut(),
            label: wide_ptr!("Object Layer"),
            width: 205,
            show: true,
        },
        WindowsRecord156 {
            key: c"group".as_ptr().cast_mut(),
            label: wide_ptr!("Object Drawing Group"),
            width: 85,
            show: false,
        },
        WindowsRecord156 {
            key: c"coords".as_ptr().cast_mut(),
            label: wide_ptr!("Coordinates"),
            width: 247,
            show: true,
        },
        WindowsRecord156 {
            key: c"size".as_ptr().cast_mut(),
            label: wide_ptr!("View Window Size"),
            width: 112,
            show: false,
        },
        WindowsRecord156 {
            key: c"render".as_ptr().cast_mut(),
            label: wide_ptr!("Render Status"),
            width: 157,
            show: true,
        },
    ]
};
unsafe fn status_shown(i: i32) -> bool {
    return option(
        get(app.prefs, c"statusFields".as_ptr().cast_mut()),
        (*(&raw mut status_fields as *mut WindowsRecord156).offset(i as isize)).key,
        (*(&raw mut status_fields as *mut WindowsRecord156).offset(i as isize)).show,
    );
}

unsafe extern "C" fn status_proc(
    h: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    id0: u64,
    data: u64,
) -> i64 {
    data;
    if msg == 130u32 {
        RemoveWindowSubclass(h, status_proc as *mut c_void, id0);
    }
    if msg == 123u32 {
        let mut pt: tagPOINT = tagPOINT {
            x: ((((lp as u64) & 65535u64) as u16) as i16) as i32,
            y: (((((lp as u64) >> 16) & 65535u64) as u16) as i16) as i32,
        };
        if pt.x == (-1i32) && pt.y == (-1i32) {
            pt = tagPOINT { x: 5, y: 0 };
            ClientToScreen(h, &raw mut pt);
        }
        let m: *mut c_void = CreatePopupMenu();
        if m.is_null() {
            return 0i64;
        }
        {
            let mut i: i32 = 0;
            while (i
                < ((size_of::<[WindowsRecord156; 6]>() / size_of::<WindowsRecord156>()) as i32))
            {
                AppendMenuW(
                    m,
                    (0 | (if (status_shown(i) as i32) != 0 { 8 } else { 0 })) as u32,
                    (i + 1) as u64,
                    (*(&raw mut status_fields as *mut WindowsRecord156).offset(i as isize)).label,
                );
                i += 1;
            }
        }
        let i: i32 = native_popup(m, (256 | 2) as u32, pt.x, pt.y, app.main) - 1;
        DestroyMenu(m);
        if (i >= 0
            && i < ((size_of::<[WindowsRecord156; 6]>() / size_of::<WindowsRecord156>()) as i32))
        {
            setbool(
                ensure(app.prefs, c"statusFields".as_ptr().cast_mut(), OBJECT),
                (*(&raw mut status_fields as *mut WindowsRecord156).offset(i as isize)).key,
                !status_shown(i),
            );
            SetTimer(app.main, 8u64, 300u32, null_mut::<c_void>());
        }
        status();
        return 0i64;
    }
    return DefSubclassProc(h, msg, wp, lp);
}

static mut selection_layer: [u16; 192] = unsafe { [0; 192] };
unsafe fn status_selection() {
    let mut layer: *mut i8 = null_mut::<i8>();
    (*(&raw mut selection_layer as *mut u16).offset(0isize)) = 0u16;
    {
        let mut i: i32 = 0;
        'cycle1: while i < selection_count() {
            {
                let o: *mut Json = selected_at(i);
                let key: *mut i8 = object_layer(plan(), o, default_layer(o));
                if (*key) == 0 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if !layer.is_null() && !(strcmp(key, layer) == 0) {
                    wcscpy(
                        &raw mut selection_layer as *mut u16,
                        wide_ptr!("Layer: Multiple Values"),
                    );
                    return;
                }
                layer = key;
            }
            i += 1;
        }
    }
    if !layer.is_null() {
        wcscpy(&raw mut selection_layer as *mut u16, wide_ptr!("Layer: "));
        wide(
            (&raw mut selection_layer as *mut u16).offset(7isize),
            (((size_of::<[u16; 192]>() / size_of::<u16>()) as i32) - 7),
            layer_display_name(layer),
        );
    }
}

unsafe fn status_parts(hint: *mut u16, floor_name: *mut u16, x: *mut u16, y: *mut u16) {
    let editor: *mut c_void = workspace_active();
    let sheet: bool = !editor.is_null() && editor == workspace_find(SHEETS);
    let drawing: bool = editor.is_null() && app.view == PLAN_VIEW;
    let view: *mut c_void = if !editor.is_null() {
        editor
    } else {
        (if (drawing as i32) != 0 {
            app.canvas
        } else {
            app.gl
        })
    };
    let mut floor0: [u16; 80] = [0; 80];
    let mut location: [u16; 160] = [0; 160];
    let mut size: [u16; 64] = [0; 64];
    let mut render: [u16; 80] = [0; 80];
    if sheet {
        let page: i32 = (SendMessageW(GetDlgItem(editor, 10), 392u32, 0u64, 0i64) as u32) as i32;
        if page < 0 {
            wcscpy(&raw mut floor0 as *mut u16, wide_ptr!("Page"));
        } else {
            swprintf(
                &raw mut floor0 as *mut u16,
                (((size_of::<[u16; 80]>() / size_of::<u16>()) as i32) as usize),
                wide_ptr!("Page %d"),
                page,
            );
        }
    } else {
        let levels: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
        let mut first: i32 = 0;
        while first < count(levels)
            && !is(
                at(levels, first),
                c"kind".as_ptr().cast_mut(),
                c"floor".as_ptr().cast_mut(),
            )
        {
            first += 1;
        }
        swprintf(
            &raw mut floor0 as *mut u16,
            (((size_of::<[u16; 80]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("Floor %d"),
            (app.level - (if first < count(levels) { first } else { 0 })) + 1,
        );
    }
    if drawing {
        swprintf(
            &raw mut location as *mut u16,
            (((size_of::<[u16; 160]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("X  %ls    Y  %ls"),
            x,
            y,
        );
    }
    let mut pane: tagRECT = zeroed::<tagRECT>();
    if !view.is_null() && GetClientRect(view, &raw mut pane) != 0 && pane.right > 0 {
        swprintf(
            &raw mut size as *mut u16,
            (((size_of::<[u16; 64]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("%ld × %ld"),
            pane.right,
            pane.bottom,
        );
    }
    if !drawing && editor.is_null() {
        let samples: i32 = trace_progress();
        if samples != 0 {
            swprintf(
                &raw mut render as *mut u16,
                (((size_of::<[u16; 80]>() / size_of::<u16>()) as i32) as usize),
                wide_ptr!("%d rendering sample%ls"),
                samples,
                if samples == 1 {
                    wide_ptr!("")
                } else {
                    wide_ptr!("s")
                },
            );
        } else {
            wcscpy(
                &raw mut render as *mut u16,
                if (walker_view() as i32) != 0 {
                    wide_ptr!("Walkthrough")
                } else {
                    wide_ptr!("Finished Rendering")
                },
            );
        }
    }
    let mut fields: [*mut u16; 6] = [
        &raw mut floor0 as *mut u16,
        if !app.sel.is_null() {
            (&raw mut selection_layer as *mut u16)
        } else {
            wide_ptr!("")
        },
        if !app.sel.is_null() {
            wide_ptr!("Group: 0")
        } else {
            wide_ptr!("")
        },
        &raw mut location as *mut u16,
        &raw mut size as *mut u16,
        &raw mut render as *mut u16,
    ];
    let mut indexes: [i32; 7] = [0; 7];
    let mut positions: [i32; 7] = [0; 7];
    let mut n: i32 = 1;
    let mut total: i32 = 0;
    let mut bounds: tagRECT = zeroed::<tagRECT>();
    GetClientRect(app.status, &raw mut bounds);
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut u16; 6]>() / size_of::<*mut u16>()) as i32)) {
            if (status_shown(i) as i32) != 0
                && (*(*(&raw mut fields as *mut *mut u16).offset(i as isize)) as i32) != 0
            {
                (*(&raw mut indexes as *mut i32).offset({
                    let place = &raw mut n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = i;
                total +=
                    (*(&raw mut status_fields as *mut WindowsRecord156).offset(i as isize)).width;
            }
            i += 1;
        }
    }
    let width: i32 = fmin(
        ui_px(total) as f64,
        fmax(0.0f64, (bounds.right - ui_px(160)) as f64),
    ) as i32;
    (*(&raw mut positions as *mut i32).offset(0isize)) = bounds.right - width;
    let mut offset: i32 = 0;
    {
        let mut i: i32 = 1;
        while i < n {
            {
                offset += (*(&raw mut status_fields as *mut WindowsRecord156)
                    .offset(*(&raw mut indexes as *mut i32).offset(i as isize) as isize))
                .width;
                (*(&raw mut positions as *mut i32).offset(i as isize)) =
                    (*(&raw mut positions as *mut i32).offset(0isize))
                        + MulDiv(width, offset, total);
            }
            i += 1;
        }
    }
    (*(&raw mut positions as *mut i32).offset((n - 1) as isize)) = -1i32;
    let mut old: [i32; 7] = [0; 7];
    if (SendMessageW(
        app.status,
        (1024 + 6) as u32,
        (((size_of::<[i32; 7]>() / size_of::<i32>()) as i32) as u64),
        (&raw mut old as *mut i32) as i64,
    ) != (n as i64)
        || memcmp(
            (&raw mut old as *mut i32) as *mut c_void,
            (&raw mut positions as *mut i32) as *mut c_void,
            ((n as usize) * size_of::<i32>()),
        ) != 0)
    {
        SendMessageW(
            app.status,
            (1024 + 4) as u32,
            n as u64,
            (&raw mut positions as *mut i32) as i64,
        );
    }
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let label: *mut u16 = if i != 0 {
                    (*(&raw mut fields as *mut *mut u16)
                        .offset(*(&raw mut indexes as *mut i32).offset(i as isize) as isize))
                } else {
                    hint
                };
                let tip: *mut u16 = if i != 0 {
                    (if (*(&raw mut indexes as *mut i32).offset(i as isize)) == 0 && !sheet {
                        floor_name
                    } else {
                        (*(&raw mut status_fields as *mut WindowsRecord156)
                            .offset(*(&raw mut indexes as *mut i32).offset(i as isize) as isize))
                        .label
                    })
                } else {
                    hint
                };
                let mut previous: [u16; 1100] = [0; 1100];
                let length0: i64 = SendMessageW(app.status, (1024 + 12) as u32, i as u64, 0i64);
                if (((((length0 as u64) & 65535u64) as u16) as i32)
                    >= ((size_of::<[u16; 1100]>() / size_of::<u16>()) as i32)
                    || ((((((length0 as u64) >> 16) & 65535u64) as u16) as i32) & 4096) != 0)
                {
                    (*(&raw mut previous as *mut u16).offset(0isize)) = 0u16;
                } else {
                    SendMessageW(
                        app.status,
                        (1024 + 13) as u32,
                        i as u64,
                        (&raw mut previous as *mut u16) as i64,
                    );
                }
                if wcscmp(&raw mut previous as *mut u16, label) != 0 {
                    SendMessageW(app.status, (1024 + 11) as u32, i as u64, label as i64);
                }
                SendMessageW(app.status, (1024 + 17) as u32, i as u64, tip as i64);
            }
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn status() {
    if app.status.is_null() || plan().is_null() || app.tool < SELECT_TOOL || app.tool >= END_TOOLS {
        return;
    }
    let mut out: [u16; 1024] = [0; 1024];
    let mut x: [u16; 64] = [0; 64];
    let mut y: [u16; 64] = [0; 64];
    let mut name: [u16; 128] = [0; 128];
    let mut typed: [u16; 96] = [0; 96];
    let mut tmp: [i8; 64] = [0; 64];
    plan_length(&raw mut tmp as *mut i8, app.mouse.x, plan());
    wide(&raw mut x as *mut u16, 64, &raw mut tmp as *mut i8);
    plan_length(&raw mut tmp as *mut i8, app.mouse.y, plan());
    wide(&raw mut y as *mut u16, 64, &raw mut tmp as *mut i8);
    wide(
        &raw mut name as *mut u16,
        128,
        text(floor_data(), c"name".as_ptr().cast_mut()),
    );
    wide(
        &raw mut typed as *mut u16,
        96,
        &raw mut app.typed as *mut i8,
    );
    let mut hint: *mut u16 = if (walker_locked() as i32) != 0 {
        wide_ptr!("W A S D or arrows to walk, Shift to run, Esc to release the mouse")
    } else {
        (if (walker_view() as i32) != 0 {
            wide_ptr!("W A S D or arrows to walk, Shift to run. Click to capture the mouse or drag to look")
        } else {
            (if app.view != PLAN_VIEW {
                wide_ptr!("Drag to orbit, middle-drag to pan, wheel to zoom")
            } else {
                (if app.tool == WALK_PATH {
                    wide_ptr!(
                        "Click path points. Enter to finish, Backspace to undo, Esc to cancel"
                    )
                } else {
                    (*(&raw mut tool_names as *mut *mut u16)
                        .offset((app.tool - SELECT_TOOL) as isize))
                })
            })
        })
    };
    let mut variant_name: [u16; 256] = [0; 256];
    if app.tool == BEAM && app.view == PLAN_VIEW {
        hint = if (app.chain as i32) != 0 {
            wide_ptr!("Click the other end or type a length and press Enter. Esc cancels")
        } else {
            wide_ptr!("Drag a beam or click both ends. Change its size in Properties")
        };
    }
    if app.variant != 0 {
        wide(
            &raw mut variant_name as *mut u16,
            ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
            action_name(app.variant),
        );
        hint = &raw mut variant_name as *mut u16;
        if app.variant >= CURVE_EXT && app.variant <= CURVE_PONY {
            hint = if (app.bending as i32) != 0 {
                wide_ptr!("Click a point on the curved wall")
            } else {
                wide_ptr!("Drag from the start to the end, then click to bend the wall")
            };
        } else if app.variant == EL_AUTO_OUTLET {
            hint = if (layer_locked(c"electrical".as_ptr().cast_mut()) as i32) != 0 {
                wide_ptr!("Unlock the Electrical layer to place outlets")
            } else {
                wide_ptr!("Click a room to place outlets along its walls and lights above sinks. Esc ends")
            };
        } else if app.tool == PLACE
            && !get(app.item, c"electrical".as_ptr().cast_mut()).is_null()
            && (layer_locked(text(app.item, c"layer".as_ptr().cast_mut())) as i32) != 0
        {
            hint = wide_ptr!("Unlock the device layer before placing electrical items");
        } else if corner_tool() {
            hint = if (layer_locked(c"corner-trim".as_ptr().cast_mut()) as i32) != 0 {
                wide_ptr!("Unlock the Corner Trim layer to place trim")
            } else {
                wide_ptr!("Click where two wall faces meet. Choose the inside or outside corner. Esc ends")
            };
        } else if app.variant == MOLD_REPLACE {
            hint = if app.view == PLAN_VIEW {
                wide_ptr!("Click a room or molding path to replace matching profiles. Shift-click to choose one. Esc ends")
            } else {
                wide_ptr!("Click a molding to replace its profile. Esc ends")
            };
        } else if app.variant == FRAME_REF {
            hint = wide_ptr!("Click to set the framing reference point");
        } else if app.variant == CAM_PLACE {
            hint = wide_ptr!("Drag from the camera to the focal point. Shift allows any angle");
        } else if app.variant == CAM_SECTION {
            hint = wide_ptr!("Drag along the cut line. Shift allows any angle");
        } else if app.variant == CAM_BACK_CLIP {
            hint = wide_ptr!("Drag from the cut to the back limit of the view");
        } else if app.variant == CAM_WALL {
            hint = wide_ptr!("Click inside a room near a wall, or drag toward the wall to show");
        } else if frame_tool() {
            hint = if (app.chain as i32) != 0 || app.drag == 1 {
                wide_ptr!("Click the end or type a length and press Enter. Ctrl allows any angle. Esc cancels")
            } else {
                wide_ptr!("Click both ends or drag to draw a framing member or line")
            };
        } else if app.variant == GABLE_LINE {
            hint = if (plane_pending() as i32) != 0 {
                wide_ptr!("Click the end of the gable line. Ctrl allows any angle. Esc cancels")
            } else {
                wide_ptr!("Click both ends or drag a line outside an exterior wall")
            };
        } else if app.variant == ROOF_PLANE || app.variant == CEILING_PLANE {
            hint = if !get(app.tool_options, c"a".as_ptr().cast_mut()).is_null() {
                wide_ptr!("Click on the uphill side to set the depth of the plane")
            } else {
                (if !get(app.tool_options, c"firstPt".as_ptr().cast_mut()).is_null() {
                    wide_ptr!("Click the end of the baseline")
                } else {
                    wide_ptr!("Click or drag the baseline, then click on the uphill side")
                })
            };
        } else if app.variant == ROOF_JOIN_TOOL || app.variant == JOIN_ROOFS {
            hint = if (flag(app.tool_options, c"selected".as_ptr().cast_mut()) as i32) != 0 {
                wide_ptr!("Click inside the other roof plane near the edge to join. Esc cancels")
            } else {
                (if !get(app.tool_options, c"first".as_ptr().cast_mut()).is_null() {
                    wide_ptr!("Click the edge of the second plane to join")
                } else {
                    wide_ptr!("Click an edge on the first roof plane")
                })
            };
        } else if run_drawing() {
            hint = if !app.sketch.is_null() {
                wide_ptr!("Click or type a length. Shift for 45 degrees, Ctrl for any angle. Esc finishes")
            } else {
                wide_ptr!("Click or drag to start a run. Click a matching end to continue it")
            };
        } else if site_sketch() {
            hint = if app.sketch.is_null() {
                wide_ptr!("Click points or drag a section. Hold Ctrl for any angle")
            } else {
                (if (site_closes() as i32) != 0 {
                    wide_ptr!("Click or type a length. Click the first point to close. Enter or Esc finishes")
                } else {
                    wide_ptr!(
                        "Click or type a length. Backspace removes a point. Enter or Esc finishes"
                    )
                })
            };
        } else if site_shape_tool(app.variant) {
            hint = wide_ptr!("Click for a default size or drag between opposite corners");
        } else if !app.sketch.is_null() {
            hint = if (app.sketch_closed as i32) != 0 {
                wide_ptr!("Click corners or drag a rectangle. Enter to close, Backspace to undo, Esc to cancel")
            } else {
                wide_ptr!("Click points. Enter to finish, Backspace to undo, Esc to cancel")
            };
        } else if app.variant == WALL_REGION {
            hint = wide_ptr!("Click a wall face to cover it or drag along the wall to add a band");
        }
    }
    if app.view == PLAN_VIEW && !cad_hint().is_null() {
        hint = cad_hint();
    }
    if app.view == PLAN_VIEW && app.tool == STAIR {
        hint = if app.stair_kind == 7 {
            wide_ptr!("Click for a square landing or drag opposite corners. R rotates")
        } else {
            (if app.variant == STAIR_KIND {
                wide_ptr!("Click near a landing to climb to it. R rotates, Ctrl skips alignment")
            } else {
                (if app.stair_kind == 0 || app.stair_kind == 6 {
                    wide_ptr!(
                        "Click or drag a run. R rotates, Alt draws down, Ctrl skips alignment"
                    )
                } else {
                    wide_ptr!("Click to place or drag to orient. R rotates, Ctrl skips alignment")
                })
            })
        };
    }
    if app.view == PLAN_VIEW && (dim_tool(app.variant) as i32) != 0 {
        let detail: *mut u16 = dim_hint();
        if !detail.is_null() {
            hint = detail;
        }
    }
    if app.view == PLAN_VIEW
        && app.tool == SELECT_TOOL
        && selection_count() == 1
        && !get(app.sel, c"a".as_ptr().cast_mut()).is_null()
        && strcmp(
            entity_group(plan(), app.sel),
            c"dimensions".as_ptr().cast_mut(),
        ) == 0
        && !is(
            app.sel,
            c"kind".as_ptr().cast_mut(),
            c"angular".as_ptr().cast_mut(),
        )
    {
        hint = if (app.dim_extensions as i32) != 0 {
            wide_ptr!("Drag the ends of extension lines. Double-click the dimension for exact lengths. Edit Extensions exits this mode")
        } else {
            wide_ptr!("Drag a circle to rotate a label, a diamond at either end to extend, or the + to add a point")
        };
    }
    if app.variant == WALK_KEY_ADD {
        hint = wide_ptr!("Click the path to add a key frame. Ctrl+E edits the selected frame");
    }
    if app.variant == WALK_KEY_DELETE {
        hint = wide_ptr!("Click a key frame on the selected path to remove it");
    }
    if walk_playing() {
        hint = wide_ptr!("Playing walkthrough. Press Esc to stop");
    }
    if app.variant == CAM_WALL {
        hint = wide_ptr!("Click in a room near a wall or drag toward it");
    }
    if app.variant == CAM_PLACE {
        hint = wide_ptr!("Drag from the camera to its target");
    }
    if app.variant == SUN_ANGLE {
        hint = wide_ptr!("Click to place a Sun Angle arrow");
    }
    if app.variant == CAM_SECTION {
        hint = wide_ptr!("Drag along the cut line");
    }
    if app.variant == CAM_BACK_CLIP {
        hint = wide_ptr!("Drag from the cut line to the back of the section");
    }
    if app.view != PLAN_VIEW {
        if app.mouse_nav == R_ROTATE {
            hint =
                wide_ptr!("Drag left or right to rotate the backdrop. Esc returns to the camera.");
        } else if solar_drag(app.mouse_nav) {
            hint = if app.mouse_nav == MOON_MOVE {
                wide_ptr!("Drag or Ctrl+click to place the moon. Esc returns to the camera.")
            } else {
                wide_ptr!("Drag or Ctrl+click to place the sun. Esc returns to the camera.")
            };
        } else if app.click_nav == NAV_CENTER {
            hint = wide_ptr!("Click a surface to center the camera");
        } else if app.click_nav == NAV_FOCUS {
            hint = wide_ptr!("Click an object to fill the view");
        } else if app.spin != 0.0 {
            hint = wide_ptr!("Press Esc to stop spinning");
        } else if app.mouse_nav == NAV_PAN {
            hint = wide_ptr!("Drag to pan, wheel to zoom");
        } else if app.mouse_nav == NAV_DOLLY {
            hint = wide_ptr!("Drag to move and turn, right-drag to tilt");
        } else if app.mouse_nav == NAV_TILT {
            hint = wide_ptr!("Drag to look, right-drag to orbit");
        }
    }
    if section_tool() != 0 {
        hint = if section_tool() == TEXT_TOOL {
            wide_ptr!("Click to add text to the section. Esc to finish")
        } else {
            wide_ptr!("Drag or click two points in the section. Shift for any angle. Esc to finish")
        };
    }
    if app.copy_mode != 0 {
        hint = if app.copy_mode == MULTIPLE_COPY {
            wide_ptr!("Drag to place each copy. Esc finishes")
        } else {
            wide_ptr!("Drag the selection to place a copy. Esc cancels")
        };
    }
    if app.edit_mode != 0 {
        hint = edit_hint();
    }
    let mut wall_hint: [u16; 256] = [0; 256];
    if app.variant == DRAW_RAILING && app.view == PLAN_VIEW {
        hint =
            wide_ptr!("Click to start a railing. Click each corner or type a length. Esc finishes");
    }
    if (app.view == PLAN_VIEW
        && app.tool >= EXTERIOR
        && app.tool <= FOUNDATION
        && (app.drag == 1 || (app.chain as i32) != 0)
        && app.variant != WALL_REGION)
    {
        let a: V = app.start;
        let b: V = app.end;
        if dist(a, b) > 0.001f64 {
            let mut len: [i8; 64] = [0; 64];
            plan_length(&raw mut len as *mut i8, dist(a, b), plan());
            let mut wide_length: [u16; 64] = [0; 64];
            wide(
                &raw mut wide_length as *mut u16,
                ((size_of::<[u16; 64]>() / size_of::<u16>()) as i32),
                &raw mut len as *mut i8,
            );
            swprintf(
                &raw mut wall_hint as *mut u16,
                (((size_of::<[u16; 256]>() / size_of::<u16>()) as i32) as usize),
                wide_ptr!("Length %ls, Angle %.2f°   Tab for coordinates"),
                &raw mut wide_length as *mut u16,
                screen_angle(a, b),
            );
            hint = &raw mut wall_hint as *mut u16;
        } else if app.chain {
            hint =
                wide_ptr!("Click the next corner or enter a length. Double-click or Esc finishes");
        }
    }
    let mut selection: [u16; 256] = [0; 256];
    if app.tool == STAIR && app.stair_kind != 0 {
        swprintf(
            &raw mut selection as *mut u16,
            (((size_of::<[u16; 256]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("(%hs)"),
            *(&raw mut stair_types as *mut *mut i8).offset(app.stair_kind as isize),
        );
    } else if selection_count() > 1 {
        swprintf(
            &raw mut selection as *mut u16,
            (((size_of::<[u16; 256]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("%d selected"),
            selection_count(),
        );
    } else if app.tool == PAINT_TOOL {
        let m: *mut Json = paint_current();
        let state: *mut Json = get(app.prefs, c"materials".as_ptr().cast_mut());
        let scope: *mut i8 = text(
            state,
            if app.variant == PAINT_EDIT {
                c"adjustScope".as_ptr().cast_mut()
            } else {
                c"scope".as_ptr().cast_mut()
            },
        );
        let mut label: [u16; 190] = [0; 190];
        wide(
            &raw mut label as *mut u16,
            ((size_of::<[u16; 190]>() / size_of::<u16>()) as i32),
            if !m.is_null() {
                text(m, c"name".as_ptr().cast_mut())
            } else {
                c"Default finish".as_ptr().cast_mut()
            },
        );
        swprintf(
            &raw mut selection as *mut u16,
            (((size_of::<[u16; 256]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("%ls (%hs)"),
            &raw mut label as *mut u16,
            if (*scope as i32) != 0 {
                scope
            } else {
                (if app.variant == PAINT_EDIT {
                    c"plan".as_ptr().cast_mut()
                } else {
                    c"component".as_ptr().cast_mut()
                })
            },
        );
        hint = if app.variant == PAINT_PICK {
            wide_ptr!("Click a surface to sample its material")
        } else {
            (if app.variant == PAINT_EDIT {
                wide_ptr!("Click to edit a material")
            } else {
                wide_ptr!("Click to paint. Alt+click to sample")
            })
        };
        if (*paint_readout_text()) != 0 {
            wide(
                &raw mut variant_name as *mut u16,
                ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
                paint_readout_text(),
            );
            hint = &raw mut variant_name as *mut u16;
        }
    } else if app.tool == PLACE {
        wide(
            &raw mut selection as *mut u16,
            256,
            text(app.item, c"name".as_ptr().cast_mut()),
        );
    } else if !app.style.is_null() {
        wide(
            &raw mut selection as *mut u16,
            256,
            text(app.style, c"label".as_ptr().cast_mut()),
        );
    } else if app.faces.limited {
        wcscpy(
            &raw mut selection as *mut u16,
            wide_ptr!("Room detection limit reached"),
        );
    }
    let workspace: *mut c_void = workspace_active();
    if !workspace.is_null() {
        hint = if workspace == workspace_find(SHEETS) {
            wide_ptr!("Send views to the layout. Page Up and Page Down change pages.")
        } else {
            wide_ptr!(
                "Edit unit costs, markup and notes in the table. Use Export to save a spreadsheet."
            )
        };
        swprintf(
            &raw mut out as *mut u16,
            (((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!(" %ls"),
            hint,
        );
    } else if app.view == PLAN_VIEW {
        swprintf(
            &raw mut out as *mut u16,
            (((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!(" %ls  %ls  %ls    %d room%ls"),
            hint,
            &raw mut selection as *mut u16,
            &raw mut typed as *mut u16,
            app.faces.n,
            if app.faces.n == 1 {
                wide_ptr!("")
            } else {
                wide_ptr!("s")
            },
        );
    } else {
        swprintf(
            &raw mut out as *mut u16,
            (((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!(" %ls  %ls"),
            hint,
            &raw mut selection as *mut u16,
        );
    }
    status_parts(
        &raw mut out as *mut u16,
        &raw mut name as *mut u16,
        &raw mut x as *mut u16,
        &raw mut y as *mut u16,
    );
}

unsafe fn plan_command_checks(menu: *mut c_void) {
    let p: *mut Json = plan();
    let t: *mut Json = get(p, c"terrain".as_ptr().cast_mut());
    let f: *mut Json = get(p, c"foundation".as_ptr().cast_mut());
    let terrain: bool = !t.is_null() && !item_locked(t);
    let clear: bool = (terrain as i32) != 0 && !flag(t, c"cleared".as_ptr().cast_mut());
    let drawing: bool = workspace_active().is_null();
    let flat: bool = (drawing as i32) != 0 && app.view == PLAN_VIEW;
    let rooms: bool = (drawing as i32) != 0 && (can_trim_rooms() as i32) != 0;
    let trim: bool = !layer_locked(c"corner-trim".as_ptr().cast_mut());
    let mut flip: bool = false;
    {
        let mut i: i32 = 0;
        'cycle1: while i < selection_count() {
            {
                let o: *mut Json = selected_at(i);
                if (has_wall_layers(p, o) as i32) != 0 && !item_locked(o) {
                    flip = true;
                    break 'cycle1;
                }
            }
            i += 1;
        }
    }
    let can_delete: bool = (can_delete_level(p, floor_data()) as i32) != 0
        && (!is(f, c"levelId".as_ptr().cast_mut(), level_id()) || !item_locked(f));
    #[repr(C)]
    #[derive(Copy, Clone)]
    struct WindowsRecord506 {
        pub cmd: i32,
        pub available: bool,
    }
    let mut items: [WindowsRecord506; 26] = [
        WindowsRecord506 {
            cmd: REMOVE_LEVEL,
            available: can_delete,
        },
        WindowsRecord506 {
            cmd: SWAP_UP,
            available: can_exchange_levels(p, app.level, app.level + 1),
        },
        WindowsRecord506 {
            cmd: SWAP_DOWN,
            available: can_exchange_levels(p, app.level, app.level - 1),
        },
        WindowsRecord506 {
            cmd: REVERSE_WALL,
            available: (drawing as i32) != 0 && (flip as i32) != 0,
        },
        WindowsRecord506 {
            cmd: DELETE_OBJECTS,
            available: flat,
        },
        WindowsRecord506 {
            cmd: CAD_INPUT_LINE,
            available: flat,
        },
        WindowsRecord506 {
            cmd: CAD_WALLS,
            available: cad_walls_available(),
        },
        WindowsRecord506 {
            cmd: ZOOM_SELECTION,
            available: (flat as i32) != 0 && !app.sel.is_null(),
        },
        WindowsRecord506 {
            cmd: ZOOM_BACK,
            available: app.zoom_count > 0,
        },
        WindowsRecord506 {
            cmd: SPEC,
            available: (drawing as i32) != 0
                && (!app.sel.is_null() || (section_selected() as i32) != 0),
        },
        WindowsRecord506 {
            cmd: EL_AUTO_LIGHT,
            available: !layer_locked(c"electrical".as_ptr().cast_mut()),
        },
        WindowsRecord506 {
            cmd: EL_FLOOR_OUTLETS,
            available: !layer_locked(c"electrical".as_ptr().cast_mut()),
        },
        WindowsRecord506 {
            cmd: EL_AUTO_OUTLET,
            available: !layer_locked(c"electrical".as_ptr().cast_mut()),
        },
        WindowsRecord506 {
            cmd: TRIM_BOARDS,
            available: trim,
        },
        WindowsRecord506 {
            cmd: TRIM_QUOINS,
            available: trim,
        },
        WindowsRecord506 {
            cmd: TRIM_BOARD,
            available: trim,
        },
        WindowsRecord506 {
            cmd: TRIM_QUOIN,
            available: trim,
        },
        WindowsRecord506 {
            cmd: MOLD_ROOMS,
            available: rooms,
        },
        WindowsRecord506 {
            cmd: MOLD_RESET,
            available: rooms,
        },
        WindowsRecord506 {
            cmd: DIM_DELETE_AUTO,
            available: can_remove_dimensions(true),
        },
        WindowsRecord506 {
            cmd: DIM_DELETE_SHOWN,
            available: can_remove_dimensions(false),
        },
        WindowsRecord506 {
            cmd: SITE_SETUP,
            available: terrain,
        },
        WindowsRecord506 {
            cmd: SITE_CONTOURS,
            available: terrain,
        },
        WindowsRecord506 {
            cmd: SITE_CLEAR,
            available: clear,
        },
        WindowsRecord506 {
            cmd: SITE_DELETE,
            available: clear,
        },
        WindowsRecord506 {
            cmd: MEP_REMOVE,
            available: can_remove_runs(),
        },
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[WindowsRecord506; 26]>() / size_of::<WindowsRecord506>()) as i32)) {
            EnableMenuItem(
                menu,
                (*(&raw mut items as *mut WindowsRecord506).offset(i as isize)).cmd as u32,
                (0 | (if ((*(&raw mut items as *mut WindowsRecord506).offset(i as isize)).available
                    as i32)
                    != 0
                {
                    0
                } else {
                    1
                })) as u32,
            );
            i += 1;
        }
    }
    cost_checks(menu);
    layout_checks(menu);
}

#[no_mangle]
pub unsafe extern "C" fn update_ui() {
    if visiting_specs() {
        return;
    }
    status_selection();
    let before: bool = app.sync;
    app.sync = true;
    let mut title: [u16; 1024] = [0; 1024];
    view_sync();
    view_title(&raw mut title as *mut u16);
    SetWindowTextW(app.main, &raw mut title as *mut u16);
    let levels: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
    let mut commands: [i32; 9] = [
        UNDO,
        REDO,
        CUT,
        COPY_ITEM,
        DELETE_ITEM,
        PASTE,
        UP_FLOOR,
        DOWN_FLOOR,
        ROTATE_ITEM,
    ];
    let mut enabled: [bool; 9] = [
        app.doc.current > 0,
        app.doc.current < app.doc.last,
        can_copy_items(CUT),
        can_copy_items(COPY_ITEM),
        (app.sel != (null_mut::<c_void>() as *mut Json) || (section_selected() as i32) != 0),
        (app.clipboard != (null_mut::<c_void>() as *mut Json)),
        app.level + 1 < count(levels),
        app.level > 0,
        can_rotate_items(),
    ];
    let m: *mut c_void = GetMenu(app.main);
    plan_command_checks(m);
    EnableMenuItem(
        m,
        VIEW_CLOSE as u32,
        (0 | (if view_active() != 0 { 0 } else { 1 })) as u32,
    );
    EnableMenuItem(
        m,
        VIEW_CLOSE_ALL as u32,
        (0 | (if view_count() > 1 { 0 } else { 1 })) as u32,
    );
    EnableMenuItem(
        m,
        VIEW_CLOSE_3D as u32,
        (0 | (if (view_has_3d() as i32) != 0 { 0 } else { 1 })) as u32,
    );
    if !workspace_active().is_null() {
        let layout: bool = workspace_active() == workspace_find(SHEETS);
        (*(&raw mut enabled as *mut bool).offset(2isize)) = {
            let value = {
                let value = layout;
                (*(&raw mut enabled as *mut bool).offset(5isize)) = value;
                value
            };
            (*(&raw mut enabled as *mut bool).offset(3isize)) = value;
            value
        };
        (*(&raw mut enabled as *mut bool).offset(4isize)) = true;
        (*(&raw mut enabled as *mut bool).offset(8isize)) = false;
    }
    EnableMenuItem(
        m,
        COPY_IN_PLACE as u32,
        (0 | (if workspace_active().is_null() && (can_copy_items(COPY_IN_PLACE) as i32) != 0 {
            0
        } else {
            1
        })) as u32,
    );
    EnableMenuItem(
        m,
        DUPLICATE_ITEM as u32,
        (0 | (if (*(&raw mut enabled as *mut bool).offset(3isize) as i32) != 0 {
            0
        } else {
            1
        })) as u32,
    );
    EnableMenuItem(
        m,
        PASTE_HOLD as u32,
        (0 | (if (*(&raw mut enabled as *mut bool).offset(5isize) as i32) != 0 {
            0
        } else {
            1
        })) as u32,
    );
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[i32; 9]>() / size_of::<i32>()) as i32)) {
            {
                EnableMenuItem(
                    m,
                    *(&raw mut commands as *mut i32).offset(i as isize) as u32,
                    (0 | (if (*(&raw mut enabled as *mut bool).offset(i as isize) as i32) != 0 {
                        0
                    } else {
                        1
                    })) as u32,
                );
            }
            i += 1;
        }
    }
    #[repr(C)]
    #[derive(Copy, Clone)]
    struct WindowsRecord581 {
        pub cmd: i32,
        pub checked: bool,
    }
    let mut checks: [WindowsRecord581; 21] = [
        WindowsRecord581 {
            cmd: TOGGLE_TOOLBARS,
            checked: option(app.prefs, c"showToolbars".as_ptr().cast_mut(), true),
        },
        WindowsRecord581 {
            cmd: TOGGLE_STATUS,
            checked: option(app.prefs, c"showStatusBar".as_ptr().cast_mut(), true),
        },
        WindowsRecord581 {
            cmd: SHOW_LINE_WEIGHTS,
            checked: !app.thin_lines,
        },
        WindowsRecord581 {
            cmd: GRID_SNAPS,
            checked: option(app.prefs, c"gridSnaps".as_ptr().cast_mut(), true),
        },
        WindowsRecord581 {
            cmd: OBJECT_SNAPS,
            checked: option(app.prefs, c"objectSnaps".as_ptr().cast_mut(), true),
        },
        WindowsRecord581 {
            cmd: EL_AUTO_OUTLET,
            checked: app.variant == EL_AUTO_OUTLET,
        },
        WindowsRecord581 {
            cmd: CAM_VR,
            checked: vr_active(),
        },
        WindowsRecord581 {
            cmd: SHOW_FRAME,
            checked: app.view == FRAME_VIEW
                || (visible(plan(), c"framing".as_ptr().cast_mut(), true) as i32) != 0,
        },
        WindowsRecord581 {
            cmd: FRAME_PLAN,
            checked: is(
                plan(),
                c"activeLayerSet".as_ptr().cast_mut(),
                c"framing-plan".as_ptr().cast_mut(),
            ),
        },
        WindowsRecord581 {
            cmd: FRAME_VIEW,
            checked: app.view == FRAME_VIEW && !orthographic_view(),
        },
        WindowsRecord581 {
            cmd: FRAME_ORTHO,
            checked: app.view == FRAME_VIEW && (orthographic_view() as i32) != 0,
        },
        WindowsRecord581 {
            cmd: ANGLE_SNAPS,
            checked: option(app.prefs, c"angleSnaps".as_ptr().cast_mut(), true),
        },
        WindowsRecord581 {
            cmd: SPLIT_VIEW,
            checked: app.tiled,
        },
        WindowsRecord581 {
            cmd: CAM_BAR,
            checked: option(app.prefs, c"cameraBar".as_ptr().cast_mut(), true),
        },
        WindowsRecord581 {
            cmd: AXES_FLOAT,
            checked: option(app.prefs, c"axesFloating".as_ptr().cast_mut(), true),
        },
        WindowsRecord581 {
            cmd: AXES_FIXED,
            checked: flag(app.prefs, c"axesFixed".as_ptr().cast_mut()),
        },
        WindowsRecord581 {
            cmd: AXES_ORIGIN,
            checked: flag(app.prefs, c"axesOrigin".as_ptr().cast_mut()),
        },
        WindowsRecord581 {
            cmd: NAV_SPIN,
            checked: app.spin != 0.0f64,
        },
        WindowsRecord581 {
            cmd: SHOW_ABOVE,
            checked: !app.hide_above,
        },
        WindowsRecord581 {
            cmd: CROSSHAIRS,
            checked: app.crosshairs,
        },
        WindowsRecord581 {
            cmd: COLOR_MODE,
            checked: app.monochrome,
        },
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[WindowsRecord581; 21]>() / size_of::<WindowsRecord581>()) as i32)) {
            CheckMenuItem(
                m,
                (*(&raw mut checks as *mut WindowsRecord581).offset(i as isize)).cmd as u32,
                (if ((*(&raw mut checks as *mut WindowsRecord581).offset(i as isize)).checked
                    as i32)
                    != 0
                {
                    8
                } else {
                    0
                }) as u32,
            );
            i += 1;
        }
    }
    {
        let mut cmd: i32 = CAD_ARC_FREE;
        while cmd <= CAD_ARC_ABOUT {
            CheckMenuItem(
                m,
                cmd as u32,
                (if cmd == cad_arc_mode() { 8 } else { 0 }) as u32,
            );
            cmd += 1;
        }
    }
    let ceiling: i32 = if !workspace_active().is_null() {
        0
    } else {
        selected_ceiling()
    };
    {
        let mut cmd: i32 = FLAT_CEILING;
        while cmd <= NO_CEILING {
            {
                EnableMenuItem(
                    m,
                    cmd as u32,
                    (0 | (if ceiling != 0 { 0 } else { 1 })) as u32,
                );
                CheckMenuItem(m, cmd as u32, (if cmd == ceiling { 8 } else { 0 }) as u32);
            }
            cmd += 1;
        }
    }
    EnableMenuItem(
        m,
        DELETE_CEILINGS as u32,
        (0 | (if (can_delete_ceilings() as i32) != 0 {
            0
        } else {
            1
        })) as u32,
    );
    EnableMenuItem(
        m,
        CAD_CLEAR_POINTS as u32,
        (0 | (if count(app.cad_points) != 0 { 0 } else { 1 })) as u32,
    );
    EnableMenuItem(
        m,
        EL_DELETE as u32,
        (0 | (if (wiring_available() as i32) != 0 {
            0
        } else {
            1
        })) as u32,
    );
    let active_recording: bool = recording_active();
    EnableMenuItem(
        m,
        WALK_RECORD as u32,
        (0 | (if (active_recording as i32) != 0 { 1 } else { 0 })) as u32,
    );
    EnableMenuItem(
        m,
        WALK_PAUSE as u32,
        (0 | (if (active_recording as i32) != 0 { 0 } else { 1 })) as u32,
    );
    CheckMenuItem(
        m,
        WALK_PAUSE as u32,
        (if (recording_paused() as i32) != 0 {
            8
        } else {
            0
        }) as u32,
    );
    EnableMenuItem(
        m,
        WALK_FRAME as u32,
        (0 | (if (recording_paused() as i32) != 0 {
            0
        } else {
            1
        })) as u32,
    );
    EnableMenuItem(
        m,
        WALK_STOP_RECORD as u32,
        (0 | (if (active_recording as i32) != 0 { 0 } else { 1 })) as u32,
    );
    EnableMenuItem(
        m,
        WALK_STOP as u32,
        (0 | (if (walk_playing() as i32) != 0 { 0 } else { 1 })) as u32,
    );
    let mut camera_name: [u16; 256] = [0; 256];
    let active: i32 = if app.view == PLAN_VIEW {
        app.tiled_view
    } else {
        app.view
    };
    if active == WALK_VIEW
        && app.view == WALK_VIEW
        && !walker_view()
        && (*text(app.lens, c"name".as_ptr().cast_mut())) == 0
    {
        wcscpy(&raw mut camera_name as *mut u16, wide_ptr!("Full Camera"));
    } else if (*text(app.lens, c"name".as_ptr().cast_mut())) != 0 {
        wide(
            &raw mut camera_name as *mut u16,
            ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
            text(app.lens, c"name".as_ptr().cast_mut()),
        );
    } else if !app.lens.is_null()
        && (active == FRAME_VIEW || active == FLOOR_VIEW || active == ISO_VIEW)
    {
        wide(
            &raw mut camera_name as *mut u16,
            ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
            camera_type_name(app.lens),
        );
    } else {
        wcscpy(
            &raw mut camera_name as *mut u16,
            (*(&raw mut views as *mut *mut u16).offset(
                (if active >= PLAN_VIEW && active <= FLOOR_VIEW {
                    (active - PLAN_VIEW)
                } else {
                    0
                }) as isize,
            )),
        );
    }
    SetWindowTextW(app.camera_title, &raw mut camera_name as *mut u16);
    camera_checks(m);
    render_checks(m);
    let arrow: bool = solar_selection(false);
    EnableMenuItem(
        m,
        SUN_SHAPE as u32,
        (0 | (if (arrow as i32) != 0 { 0 } else { 1 })) as u32,
    );
    EnableMenuItem(
        m,
        SUN_CLEAR as u32,
        (0 | (if (arrow as i32) != 0 && (solar_selection(true) as i32) != 0 {
            0
        } else {
            1
        })) as u32,
    );
    SendMessageW(
        app.camera_bar,
        (1024 + 2) as u32,
        NAV_SPIN as u64,
        ((app.spin != 0.0f64) as i32) as i64,
    );
    let paintState: *mut Json = get(app.prefs, c"materials".as_ptr().cast_mut());
    CheckMenuItem(
        m,
        MAT_MATCH as u32,
        (if (option(paintState, c"match".as_ptr().cast_mut(), true) as i32) != 0 {
            8
        } else {
            0
        }) as u32,
    );
    CheckMenuItem(
        m,
        MAT_BLEND as u32,
        (if (flag(paintState, c"blend".as_ptr().cast_mut()) as i32) != 0 {
            8
        } else {
            0
        }) as u32,
    );
    let mut scopes: [*mut i8; 5] = [
        c"component".as_ptr().cast_mut(),
        c"object".as_ptr().cast_mut(),
        c"room".as_ptr().cast_mut(),
        c"floor".as_ptr().cast_mut(),
        c"plan".as_ptr().cast_mut(),
    ];
    let mut scope: *mut i8 = text(
        paintState,
        if app.variant == PAINT_EDIT {
            c"adjustScope".as_ptr().cast_mut()
        } else {
            c"scope".as_ptr().cast_mut()
        },
    );
    if (*scope) == 0 {
        scope = if app.variant == PAINT_EDIT {
            c"plan".as_ptr().cast_mut()
        } else {
            c"component".as_ptr().cast_mut()
        };
    }
    {
        let mut k: i32 = 0;
        while (k < ((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32)) {
            CheckMenuItem(
                m,
                (MAT_COMPONENT + k) as u32,
                (if strcmp(*(&raw mut scopes as *mut *mut i8).offset(k as isize), scope) == 0 {
                    8
                } else {
                    0
                }) as u32,
            );
            k += 1;
        }
    }
    CheckMenuItem(
        m,
        SITE_CONTOURS as u32,
        (if (flag(
            get(plan(), c"terrain".as_ptr().cast_mut()),
            c"showContours".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            8
        } else {
            0
        }) as u32,
    );
    CheckMenuItem(
        m,
        PIPE_SHOW as u32,
        (if (visible(plan(), c"plumbing".as_ptr().cast_mut(), true) as i32) != 0 {
            8
        } else {
            0
        }) as u32,
    );
    CheckMenuItem(
        m,
        DUCT_SHOW as u32,
        (if (visible(plan(), c"hvac".as_ptr().cast_mut(), true) as i32) != 0 {
            8
        } else {
            0
        }) as u32,
    );
    CheckMenuItem(
        m,
        MEP_XRAY as u32,
        (if (app.mep_xray as i32) != 0 { 8 } else { 0 }) as u32,
    );
    CheckMenuItem(
        m,
        EL_MASTER as u32,
        (if (interior_lights(plan(), app.view) as i32) != 0 {
            8
        } else {
            0
        }) as u32,
    );
    CheckMenuItem(
        m,
        STAIR_DOWN as u32,
        (if (app.stair_down as i32) != 0 { 8 } else { 0 }) as u32,
    );
    let foundation: *mut Json = get(plan(), c"foundation".as_ptr().cast_mut());
    let built: bool =
        (flag(foundation, c"built".as_ptr().cast_mut()) as i32) != 0 && !item_locked(foundation);
    let mut commands0: [i32; 3] = [FOUNDATION_AUTO, FOUNDATION_SELECT, FOUNDATION_REMOVE];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[i32; 3]>() / size_of::<i32>()) as i32)) {
            EnableMenuItem(
                m,
                *(&raw mut commands0 as *mut i32).offset(i as isize) as u32,
                (0 | (if (built as i32) != 0 { 0 } else { 1 })) as u32,
            );
            i += 1;
        }
    }
    CheckMenuItem(
        m,
        FOUNDATION_AUTO as u32,
        (if (flag(foundation, c"built".as_ptr().cast_mut()) as i32) != 0
            && (flag(foundation, c"auto".as_ptr().cast_mut()) as i32) != 0
        {
            8
        } else {
            0
        }) as u32,
    );
    EnableMenuItem(
        m,
        EDIT_ROOFS as u32,
        (0 | (if !editable_roof(false).is_null() {
            0
        } else {
            1
        })) as u32,
    );
    EnableMenuItem(
        m,
        DELETE_ROOF as u32,
        (0 | (if !editable_roof(true).is_null() { 0 } else { 1 })) as u32,
    );
    CheckMenuItem(
        m,
        AUTO_ROOF as u32,
        (if (flag(settings(plan()), c"autoRoof".as_ptr().cast_mut()) as i32) != 0 {
            8
        } else {
            0
        }) as u32,
    );
    CheckMenuItem(
        m,
        GRID as u32,
        (if (app.grid as i32) != 0 { 8 } else { 0 }) as u32,
    );
    CheckMenuItem(
        m,
        LY_OUTLINE as u32,
        (if (flag(app.prefs, c"layoutDrawingSheet".as_ptr().cast_mut()) as i32) != 0 {
            8
        } else {
            0
        }) as u32,
    );
    CheckMenuItem(
        m,
        SHOW_GHOST as u32,
        (if (app.ghost as i32) != 0 { 8 } else { 0 }) as u32,
    );
    CheckMenuItem(
        m,
        DIM_TEMP as u32,
        (if (option(app.prefs, c"temporaryDimensions".as_ptr().cast_mut(), true) as i32) != 0 {
            8
        } else {
            0
        }) as u32,
    );
    CheckMenuItem(
        m,
        TOGGLE_SIDE as u32,
        (if (app.side as i32) != 0 { 8 } else { 0 }) as u32,
    );
    {
        let mut i: i32 = 0;
        while i < 5 {
            CheckMenuItem(
                m,
                (UNITS_MENU + i) as u32,
                (if i == units(plan()) { 8 } else { 0 }) as u32,
            );
            i += 1;
        }
    }
    dock_check(m);
    tools_refresh();
    app.sync = before;
    if !before {
        dock_refresh(false);
    }
    status();
}

#[no_mangle]
pub unsafe extern "C" fn refresh() {
    clear_walk_world();
    invalidate_walk_map();
    sync_plan_display();
    clear_paint_hover();
    clear_room_references();
    if !selected(app.picked_owner) {
        app.picked_owner = null_mut::<Json>();
    }
    app.level = clamp(
        app.level as f64,
        0.0f64,
        (count(get(plan(), c"levels".as_ptr().cast_mut())) - 1) as f64,
    ) as i32;
    if (*(&raw mut app.reference_level as *mut i8) as i32) != 0
        && find_id(
            get(plan(), c"levels".as_ptr().cast_mut()),
            &raw mut app.reference_level as *mut i8,
        )
        .is_null()
    {
        (*(&raw mut app.reference_level as *mut i8).offset(0isize)) = 0 as i8;
    }
    free_faces(&raw mut app.faces);
    app.faces = detect(plan(), level_id());
    app.rebuild = true;
    reset_wiring();
    sync_device_placement();
    view_refresh();
    dock_refresh(true);
    update_ui();
    redraw();
}

unsafe fn confirm_floor_height() -> bool {
    let mut hits: i32 = 0;
    let mut top: f64 = 0.0f64;
    let index: i32 = raised_floor(&raw mut app.doc, &raw mut top, &raw mut hits);
    if index < 0 {
        return true;
    }
    let levels: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
    let mut height: [i8; 64] = [0; 64];
    plan_length(&raw mut height as *mut i8, top, plan());
    let mut note: [u16; 1024] = [0; 1024];
    let mut name: [u16; 256] = [0; 256];
    let mut level: [u16; 256] = [0; 256];
    let mut value: [u16; 64] = [0; 64];
    wide(
        &raw mut name as *mut u16,
        ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
        text(at(levels, index + 1), c"name".as_ptr().cast_mut()),
    );
    wide(
        &raw mut level as *mut u16,
        ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
        text(at(levels, index), c"name".as_ptr().cast_mut()),
    );
    wide(
        &raw mut value as *mut u16,
        ((size_of::<[u16; 64]>() / size_of::<u16>()) as i32),
        &raw mut height as *mut i8,
    );
    swprintf(  &raw mut note  as *mut u16 , (((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32) as usize), wide_ptr!("%d %ls on %ls now %ls into the floor above. Raise %ls so the ceiling below it reaches %ls?\n\nChoose No to keep the floor where it is. Cancel undoes this edit."), hits,  if  hits == 1  { wide_ptr!("wall") } else { wide_ptr!("walls") } ,   &raw mut level  as *mut u16 ,  if  hits == 1  { wide_ptr!("extends") } else { wide_ptr!("extend") } ,   &raw mut name  as *mut u16 ,   &raw mut value  as *mut u16 );
    let answer: i32 = native_prompt(
        app.main,
        &raw mut note as *mut u16,
        wide_ptr!("Floor Height"),
        (3 | 32) as u32,
    );
    if answer == 7 {
        return true;
    }
    if answer != 6 {
        return false;
    }
    let options: *mut Json = node(OBJECT);
    setnum(options, c"height".as_ptr().cast_mut(), top);
    let ok: bool = floor_settings(plan(), index, options);
    drop(options);
    if !ok {
        notice(wide_ptr!(
            "The floor cannot be raised to this height. The edit has been canceled."
        ));
    }
    return ok;
}

#[no_mangle]
pub unsafe extern "C" fn changed(ok: bool) {
    if spec_result(ok) {
        return;
    }
    if (ok as i32) != 0 && !confirm_floor_height() {
        travel(&raw mut app.doc, 0);
        select_one(null_mut::<Json>());
        refresh();
        return;
    }
    let active: *mut Json = floor_data();
    if !ok || !commit_action(&raw mut app.doc, &raw mut app.action as *mut i8) {
        if !ok {
            travel(&raw mut app.doc, 0);
        }
        select_one(null_mut::<Json>());
        refresh();
        notice(if (ok as i32) != 0 && !app.doc.edit_error.is_null() {
            app.doc.edit_error
        } else {
            wide_ptr!("The edit does not fit this plan. Check the dimensions, walls and openings.")
        });
        return;
    }
    let levels: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(levels) {
            if at(levels, i) == active {
                app.level = i;
                break 'cycle1;
            }
            i += 1;
        }
    }
    if !app.sel.is_null() && (*entity_group(plan(), app.sel)) == 0 {
        select_one(null_mut::<Json>());
    } else {
        {
            let mut j: i32 = app.others_count - 1;
            while j >= 0 {
                if (*entity_group(
                    plan(),
                    *(&raw mut app.others as *mut *mut Json).offset(j as isize),
                )) == 0
                {
                    (*(&raw mut app.others as *mut *mut Json).offset(j as isize)) =
                        *(&raw mut app.others as *mut *mut Json).offset({
                            let place = &raw mut app.others_count;
                            *place -= 1;
                            *place
                        }
                            as isize);
                }
                j -= 1;
            }
        }
    }
    clear_locked_selection();
    refresh();
}

#[no_mangle]
pub unsafe extern "C" fn show_view(view: i32) {
    view_open(
        view,
        null_mut::<Json>(),
        view != PLAN_VIEW && view != ORBIT_VIEW,
    );
}

#[no_mangle]
pub unsafe extern "C" fn set_tool(command: i32) {
    activate_tool(command);
    if !workspace_active().is_null() {
        show_view(PLAN_VIEW);
    }
    if app.view != PLAN_VIEW
        && command != PAINT_TOOL
        && command != SELECT_TOOL
        && !camera_placement(command)
        && !(command == PLACE && !get(app.item, c"electrical".as_ptr().cast_mut()).is_null())
    {
        show_view(PLAN_VIEW);
    }
    update_ui();
    SetFocus(if app.view == PLAN_VIEW {
        app.canvas
    } else {
        app.gl
    });
    redraw();
}

#[no_mangle]
pub unsafe extern "C" fn change_floor(index: i32) {
    if !workspace_active().is_null() {
        show_view(PLAN_VIEW);
    }
    if at(get(plan(), c"levels".as_ptr().cast_mut()), index).is_null() {
        return;
    }
    cancel_drag();
    let old: f64 = num(floor_data(), c"elevation".as_ptr().cast_mut());
    app.level = index;
    if app.view == WALK_VIEW && !walk_playing() {
        let delta: f64 = if (walker_view() as i32) != 0 {
            (walk_base_at(plan(), floor_data(), app.target) - app.walk_base)
        } else {
            (num(floor_data(), c"elevation".as_ptr().cast_mut()) - old)
        };
        app.eye += delta;
        app.walk_base += delta;
        setstr(app.lens, c"levelId".as_ptr().cast_mut(), level_id());
        app.camera_moved = true;
    }
    select_one(null_mut::<Json>());
    refresh();
    if app.view == FLOOR_VIEW && current_camera().is_null() {
        setstr(app.lens, c"levelId".as_ptr().cast_mut(), level_id());
        fit_overview();
        nav_reset();
    }
    SetFocus(if app.view == PLAN_VIEW {
        app.canvas
    } else {
        app.gl
    });
}

unsafe fn restore_cam(o: *mut Json) {
    if !o.is_null() && !open_camera(o) {
        notice(wide_ptr!(
            "Cannot open this camera. Check its position and direction."
        ));
    }
}

unsafe fn save(save_as: bool) -> bool {
    if !finish_measure(true, true) {
        return false;
    }
    let path: *mut u16 = file_buffer();
    wcscpy(
        path,
        if (*(&raw mut app.path as *mut u16) as i32) != 0 {
            (&raw mut app.path as *mut u16)
        } else {
            wide_ptr!("My House.house")
        },
    );
    if ((save_as as i32) != 0 || (*(&raw mut app.path as *mut u16)) == 0)
        && !select_file(path, true, wide_ptr!("house"), &raw mut filter as *mut u16)
    {
        free(path as *mut c_void);
        return false;
    }
    if !plan_target(path) {
        free(path as *mut c_void);
        notice(wide_ptr!(
            "Chief Architect .plan files are import-only. Choose a .house file to save your work."
        ));
        return false;
    }
    let result: i32 = save_with_archive(
        path,
        (*(&raw mut app.doc.history as *mut Snapshot).offset(app.doc.current as isize)).json,
        null_mut::<_SYSTEMTIME>(),
    );
    if result == SAVE_ERROR {
        free(path as *mut c_void);
        notice(wide_ptr!(
            "Unable to save the plan. The existing file was left in place."
        ));
        return false;
    }
    wcscpy(&raw mut app.path as *mut u16, path);
    preferences_recent(path);
    free(path as *mut c_void);
    mark_saved(&raw mut app.doc);
    recovery_close(true);
    update_ui();
    if result == SAVE_NO_ARCHIVE {
        notice(wide_ptr!("The plan was saved, but Windows could not finish updating its backup. Check the archive folder and available disk space."));
    } else if result == SAVE_ARCHIVE_FULL
        && (option(app.prefs, c"autoArchiveWarning".as_ptr().cast_mut(), true) as i32) != 0
    {
        notice(wide_ptr!("The plan was saved. Its archive is at the backup limit. New dated copies replace the oldest ones."));
    }
    return true;
}

unsafe fn proceed() -> bool {
    finish_cost_edit();
    walker_stop();
    if !finish_measure(true, true) {
        return false;
    }
    preview_stop();
    solar_stop();
    vr_stop();
    walk_stop();
    views_finish();
    if !dirty(&raw mut app.doc) {
        return true;
    }
    let answer: i32 = native_prompt(
        app.main,
        wide_ptr!("Save changes to the current plan?"),
        wide_ptr!("Open Architect"),
        (3 | 32) as u32,
    );
    return answer == 7 || (answer == 6 && (save(false) as i32) != 0);
}

unsafe fn replace_plan(p: *mut Json, path: *mut u16, recovered: bool) -> bool {
    if p.is_null() {
        notice(wide_ptr!(
            "Could not read this plan. Check the file format and the 32 MB size limit."
        ));
        return false;
    }
    let converted: bool = (*path as i32) != 0 && num(p, c"version".as_ptr().cast_mut()) == 1.0f64;
    recording_finish();
    cancel_drag();
    if !load_doc(&raw mut app.doc, p) {
        notice(wide_ptr!(
            "This file is not a supported Open Architect plan."
        ));
        return false;
    }
    views_init();
    (*(&raw mut app.reference_level as *mut i8).offset(0isize)) = 0 as i8;
    reset_sheet_selection();
    clear_plan_pictures();
    clear_camera();
    render_reset();
    dispose_plots();
    wcscpy(&raw mut app.path as *mut u16, path);
    app.zoom_count = 0;
    app.wheel_tick = 0u64;
    drop(app.cad_points);
    app.cad_points = null_mut::<Json>();
    recovery_close(true);
    preferences_apply();
    if !recovered && (*path as i32) != 0 {
        preferences_recent(path);
    }
    if (converted as i32) != 0 || (recovered as i32) != 0 {
        app.doc.saved = 18446744073709551615u64;
    }
    select_one(null_mut::<Json>());
    app.level = 0;
    let levels: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(levels) {
            if is(
                at(levels, i),
                c"kind".as_ptr().cast_mut(),
                c"floor".as_ptr().cast_mut(),
            ) {
                app.level = i;
                break 'cycle1;
            }
            i += 1;
        }
    }
    refresh();
    show_view(PLAN_VIEW);
    set_tool(SELECT_TOOL);
    reset_tool_history();
    fit_plan();
    redraw();
    if converted {
        SetWindowTextW(
            app.status,
            wide_ptr!("Converted an older plan. Save to keep it in the current format."),
        );
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn install_plan(p: *mut Json, path: *mut u16, recovered: bool) -> bool {
    if !p.is_null() && !proceed() {
        drop(p);
        return false;
    }
    return replace_plan(p, path, recovered);
}

unsafe fn open_path(path: *mut u16) -> bool {
    if ((*path) == 0
        || wcslen(path) >= (((size_of::<[u16; 32768]>() / size_of::<u16>()) as i32) as usize))
    {
        return false;
    }
    let ext: *mut u16 = wcsrchr(path, 46u16);
    if !ext.is_null() && _wcsicmp(ext, wide_ptr!(".plan")) == 0 {
        let mut report: ChiefReport = zeroed::<ChiefReport>();
        let p: *mut Json = read_chief(path, &raw mut report);
        let mut summary: [u16; 2048] = [0; 2048];
        chief_summary(&raw mut report, p, &raw mut summary as *mut u16);
        if p.is_null() {
            notice(&raw mut summary as *mut u16);
        } else {
            if native_prompt(
                app.main,
                &raw mut summary as *mut u16,
                wide_ptr!("Import Chief Architect Plan"),
                (1 | 64) as u32,
            ) == 1
            {
                return install_plan(p, wide_ptr!(""), true);
            } else {
                drop(p);
            }
        }
    } else if !ext.is_null() && _wcsicmp(ext, wide_ptr!(".ifc")) == 0 {
        let mut skipped: i32 = 0;
        let mut summary: [u16; 2048] = [0; 2048];
        let previous: *mut c_void = SetCursor(LoadCursorW(
            null_mut::<c_void>(),
            (32514u16 as u64) as *mut u16,
        ));
        let p: *mut Json = read_ifc_details(path, &raw mut skipped, &raw mut summary as *mut u16);
        SetCursor(previous);
        if p.is_null() {
            notice(wide_ptr!(
                "No supported building geometry found. Use an uncompressed IFC file up to 32 MB."
            ));
        } else {
            if native_prompt(
                app.main,
                &raw mut summary as *mut u16,
                wide_ptr!("Import IFC Building"),
                (1 | 64) as u32,
            ) == 1
            {
                return install_plan(p, wide_ptr!(""), true);
            } else {
                drop(p);
            }
        }
    } else if !ext.is_null()
        && (_wcsicmp(ext, wide_ptr!(".dxf")) == 0 || _wcsicmp(ext, wide_ptr!(".dwg")) == 0)
    {
        let dwg: bool = _wcsicmp(ext, wide_ptr!(".dwg")) == 0;
        let mut exe: [u16; 260] = [0; 260];
        if (dwg as i32) != 0 && !find_converter(&raw mut exe as *mut u16) {
            notice(wide_ptr!("DWG requires ODA File Converter. Install it in Program Files or import an ASCII DXF drawing."));
            return false;
        }
        let result: i32 = import_drawing(
            path,
            (if (dwg as i32) != 0 {
                (&raw mut exe as *mut u16)
            } else {
                null_mut::<u16>()
            }),
        );
        if result <= 0 {
            if result == (-1i32) {
                notice(wide_ptr!("Could not read the drawing. Check the file format and the 32 MiB size limit. DXF files must be text files with supported model-space geometry."));
            } else if result == (-2i32) {
                notice(wide_ptr!("Nothing was imported. Check the selected layers, terrain perimeter, units and object count. For large surveys, try a grouped drawing or fewer layers."));
            }
            return false;
        }
        changed(true);
        show_view(PLAN_VIEW);
        fit_plan();
        return true;
    } else {
        return (proceed() as i32) != 0 && (replace_plan(read_plan(path), path, false) as i32) != 0;
    }
    return false;
}

unsafe extern "C" fn help_proc(h: *mut c_void, msg: u32, wp: u64, lp: i64) -> i64 {
    lp;
    if msg == 272u32 {
        return 1i64;
    }
    if msg == 273u32
        && ((((wp & 65535u64) as u16) as i32) == 1
            || (((wp & 65535u64) as u16) as i32) == 2
            || (((wp & 65535u64) as u16) as i32) == 10)
    {
        EndDialog(h, ((wp & 65535u64) as u16) as i64);
        return 1i64;
    }
    return 0i64;
}

#[no_mangle]
pub unsafe extern "C" fn dispatch(cmd: i32) {
    finish_cost_edit();
    snprintf(
        &raw mut app.action as *mut i8,
        size_of::<[i8; 128]>(),
        c"%s".as_ptr().cast_mut(),
        action_name(cmd),
    );
    if (view_command(cmd) as i32) != 0
        || (tools_command(cmd) as i32) != 0
        || (dock_command(cmd) as i32) != 0
        || (workspace_command(cmd) as i32) != 0
    {
        return;
    }
    panel_toolbar(cmd);
    if section_command(cmd) {
        return;
    }
    if cmd >= PASTE_HOLD && cmd <= PAN_TOOL && app.view != PLAN_VIEW {
        show_view(PLAN_VIEW);
    }
    if (settings_action(cmd) as i32) != 0
        || (selection_command(cmd) as i32) != 0
        || (extra_command(cmd) as i32) != 0
    {
        if (cmd >= NEW_WALL_OPTIONS && cmd <= RESET_SITE_OPTIONS) || cmd == MAT_OPTIONS {
            browser_refresh(P_PROPERTIES, true);
        }
        return;
    }
    if cmd >= RECENT_PLAN && cmd < CLEAR_RECENT {
        let path: *mut u16 = file_buffer();
        wide(
            path,
            PATH_CHARS,
            str(at(
                get(app.prefs, c"recentFiles".as_ptr().cast_mut()),
                cmd - RECENT_PLAN,
            )),
        );
        if (*path) != 0 {
            open_path(path);
        }
        free(path as *mut c_void);
        return;
    }
    if is_library_command(cmd) {
        let item: *mut Json = at(
            get(app.lib.data, c"items".as_ptr().cast_mut()),
            cmd - LIBRARY_ITEM,
        );
        if !item.is_null() {
            app.item = item;
            set_tool(PLACE);
        }
        return;
    }
    if cmd >= SELECT_TOOL && cmd < END_TOOLS {
        if cmd >= SITE_BOUNDARY && cmd <= SITE_VALLEY {
            let levels: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
            let site: *mut Json = site_floor(plan());
            {
                let mut i: i32 = 0;
                while i < count(levels) {
                    if at(levels, i) == site && i != app.level {
                        change_floor(i);
                    }
                    i += 1;
                }
            }
        }
        set_tool(cmd);
        if cmd == PAINT_TOOL {
            panel_reveal(P_BROWSER, c"core/Materials".as_ptr().cast_mut());
        }
        return;
    }
    if cmd >= PLAN_VIEW && cmd <= FLOOR_VIEW {
        show_view(cmd);
        return;
    }
    if cmd >= TEMPLATES && cmd < STYLES {
        install_plan(
            plan_from_template(
                at(
                    get(app.lib.data, c"templates".as_ptr().cast_mut()),
                    cmd - TEMPLATES,
                ),
                option(
                    get(app.prefs, c"templates".as_ptr().cast_mut()),
                    c"useMyDefaults".as_ptr().cast_mut(),
                    true,
                ),
            ),
            wide_ptr!(""),
            false,
        );
        return;
    }
    if cmd >= STYLES && cmd < UNITS_MENU {
        let style: *mut Json = at(
            get(app.lib.data, c"styles".as_ptr().cast_mut()),
            cmd - STYLES,
        );
        set_tool(
            if (is(
                style,
                c"kind".as_ptr().cast_mut(),
                c"door".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                DOOR
            } else {
                (if (is(
                    style,
                    c"kind".as_ptr().cast_mut(),
                    c"window".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                {
                    WINDOW_TOOL
                } else {
                    OPENING
                })
            },
        );
        app.style = style;
        update_ui();
        status();
        return;
    }
    'cases2: {
        match cmd {
            SAMPLE_HOUSE => {
                install_plan(sample_plan(), wide_ptr!(""), false);
            }
            NEW_PLAN => {
                install_plan(default_plan(), wide_ptr!(""), false);
                return;
            }
            OPEN_PLAN | CHIEF_OPEN | IFC_OPEN | DXF_OPEN => {
                let path: *mut u16 = file_buffer();
                let mut ext: *mut u16 = wide_ptr!("house");
                let mut types: *mut u16 = wide_ptr!("House plans (*.house, *.plan, *.json)\0*.house;*.plan;*.json\0Open Architect Plan (*.house)\0*.house\0Chief Architect plan (*.plan)\0*.plan\0JSON (*.json)\0*.json\0");
                if cmd == CHIEF_OPEN {
                    ext = wide_ptr!("plan");
                    types = wide_ptr!("Chief Architect plan (*.plan)\0*.plan\0");
                } else if cmd == IFC_OPEN {
                    ext = wide_ptr!("ifc");
                    types = wide_ptr!("IFC building (*.ifc)\0*.ifc\0");
                } else if cmd == DXF_OPEN {
                    ext = wide_ptr!("dxf");
                    types = wide_ptr!("AutoCAD drawings (*.dxf, *.dwg)\0*.dxf;*.dwg\0");
                }
                if select_file(path, false, ext, types) {
                    open_path(path);
                }
                free(path as *mut c_void);
                return;
            }
            SAVE_PLAN | SAVE_AS => {
                save(cmd == SAVE_AS);
                return;
            }
            RECOVER => {
                recovery_dialog(false);
                return;
            }
            AUTO_ARCHIVES => {
                manage_archives();
                return;
            }
            SHEETS => {
                sheet_editor();
                return;
            }
            PDF_FILE => {
                open_sheets(cmd);
                return;
            }
            PNG_FILE | IMAGE_PLAN | IMAGE_3D | MODEL_EXPORT | IFC_FILE | GLB_FILE | GLTF_FILE
            | USDZ_FILE | DAE_FILE | STUDIO_FILE | DXF3D_FILE | OBJ_FILE | CSV_FILE | DXF_FILE
            | DXF_ALL_FILE | DWG_FILE | DWG_ALL_FILE | STL_FILE => {
                if !export_file(cmd) {
                    notice(wide_ptr!("The export could not be saved."));
                }
                return;
            }
            PRINT_PLAN => {
                printing();
                return;
            }
            EXIT_APP => {
                SendMessageW(app.main, 16u32, 0u64, 0i64);
                return;
            }
            UNDO | REDO => {
                cancel_drag();
                if travel(&raw mut app.doc, if cmd == UNDO { (-1i32) } else { 1 }) {
                    select_one(null_mut::<Json>());
                    refresh();
                }
                return;
            }
            TOOL_SEARCH | EDIT_SEARCH => {
                if cmd == TOOL_SEARCH && (tools_focus_search() as i32) != 0 {
                    return;
                }
                let action: i32 = search_action(cmd == EDIT_SEARCH);
                if action != 0 {
                    dispatch(action);
                }
                return;
            }
            WALL_DEFAULTS => {
                plan_defaults(wide_ptr!("Walls"));
                return;
            }
            ELECTRICAL_DEFAULTS => {
                plan_defaults(wide_ptr!("Electrical"));
                return;
            }
            REBUILD => {
                refresh();
                return;
            }
            STYLE_LIBRARY => {
                panel_reveal(P_BROWSER, c"core/Architectural/Doors".as_ptr().cast_mut());
                return;
            }
            ZOOM_BACK => {
                if app.zoom_count > 0 {
                    show_view(PLAN_VIEW);
                    previous_zoom();
                }
            }
            ZOOM_SELECTION => {
                if !app.sel.is_null() {
                    show_view(PLAN_VIEW);
                    zoom_to_selection();
                }
            }
            REPLACE_LIBRARY => {
                panel_reveal(P_BROWSER, c"".as_ptr().cast_mut());
                return;
            }
            PROJECT_PANEL => {
                panel_reveal(P_PROJECT, c"doc/cameras".as_ptr().cast_mut());
                return;
            }
            MATERIAL_PANEL => {
                panel_reveal(P_BROWSER, c"core/Materials".as_ptr().cast_mut());
                return;
            }
            EXIT_CAMERA => {
                if walk_playing() {
                    walk_stop();
                } else if view_active() != 0 {
                    view_command(VIEW_CLOSE);
                }
                return;
            }
            FIT_MODEL => {
                if app.view == PLAN_VIEW {
                    show_view(ORBIT_VIEW);
                }
                if app.view != PLAN_VIEW {
                    fit_active();
                }
            }
            FIT | FIT_BUILDING => {
                if app.view == PLAN_VIEW {
                    remember_zoom();
                    if cmd == FIT_BUILDING {
                        fit_building();
                    } else {
                        fit_plan();
                    }
                } else {
                    fit_active();
                }
            }
            ZOOM_IN | ZOOM_OUT => {
                if app.view == PLAN_VIEW {
                    // Zoom changes only the transform. remember_zoom enables Undo Zoom.
                    remember_zoom();
                    let ratio = if cmd == ZOOM_IN { 1.2 } else { 1.0 / 1.2 };
                    app.zoom = (app.zoom * ratio).clamp(0.002, 80.0);
                    status();
                    redraw();
                    return;
                }
                move_camera(if cmd == ZOOM_IN {
                    b'I' as i32
                } else {
                    b'O' as i32
                });
            }
            UP_FLOOR | DOWN_FLOOR => {
                change_floor(app.level + (if cmd == UP_FLOOR { 1 } else { (-1i32) }));
                return;
            }
            LIBRARY_PANEL | LAYERS_PANEL => {
                panel(if cmd == LIBRARY_PANEL {
                    P_BROWSER
                } else {
                    P_LAYERS
                });
            }
            LOAD_CAMERA => {
                let cams: *mut Json = get(plan(), c"cameras".as_ptr().cast_mut());
                restore_cam(at(cams, count(cams) - 1));
                break 'cases2;
            }
            TRACE_FILE | PANORAMA_FILE | WALK_FILE | WALK_SELECTED_FILE | WALK_PLAY
            | ORBIT_FILE | PATH_FROM_CAD => {
                media_command(cmd);
                return;
            }
            AREA_LIST => {
                show_area_summary();
                return;
            }
            KEY_EDITOR => {
                shortcut_editor();
                return;
            }
            HELP_KEYS => {
                if native_dialog(
                    app.instance,
                    (236u16 as u64) as *mut u16,
                    app.main,
                    help_proc as *mut c_void,
                    0i64,
                ) == 10i64
                {
                    shortcut_editor();
                }
                return;
            }
            ABOUT => {
                notice(wide_ptr!("Open Architect 0.1.0\nWindows Rust edition\nCopyright (C) 2026 the Open Architect authors\nGNU General Public License v3 or later"));
                return;
            }
            _ => {
                edit_command(cmd);
            }
        }
    }
    update_ui();
    redraw();
}

unsafe fn shortcut(key: i32, repeat: bool) {
    let ctrl: bool = keydown(17);
    let shift: bool = keydown(16);
    let alt: bool = keydown(18);
    if key == 27 && (walker_locked() as i32) != 0 {
        walker_stop();
        return;
    }
    if (alt_graph() as i32) != 0 || key == 229 || ((repeat as i32) != 0 && key == 27) {
        return;
    }
    if app.view == PLAN_VIEW && (key == 17 || key == 16 || (key == 83 && !ctrl && !alt)) {
        if !repeat {
            pointer_modifiers();
        }
        if key != 83 || app.tool != SELECT_TOOL || app.drag != 0 || (repeat as i32) != 0 {
            return;
        }
    }
    if app.chorded {
        return;
    }
    if key == 82 && !ctrl && !alt && (rotate_stair_tool(shift) as i32) != 0 {
        return;
    }
    if key == 27 && (solar_stop() as i32) != 0 {
        return;
    }
    if key == 27 && (vr_stop() as i32) != 0 {
        return;
    }
    if app.view == PLAN_VIEW
        && ((dim_key(key) as i32) != 0
            || (cad_key(key) as i32) != 0
            || (sketch_key(key) as i32) != 0)
    {
        return;
    }
    if walk_draft_key(key) {
        return;
    }
    if !ctrl
        && !alt
        && section_tool() == 0
        && (key == 8 || key == 46)
        && (section_selected() as i32) != 0
        && (section_command(DELETE_ITEM) as i32) != 0
    {
        return;
    }
    if key == 27 {
        if section_escape() {
            return;
        }
        if walk_playing() {
            walk_stop();
            return;
        }
        if app.variant == WALK_KEY_ADD || app.variant == WALK_KEY_DELETE {
            set_tool(SELECT_TOOL);
            return;
        }
        if nav_escape() {
            update_ui();
            return;
        }
        if tool_escape(shift) {
            return;
        }
        if walker_view() {
            view_command(VIEW_CLOSE);
        }
        return;
    }
    if ((app.drag == 1 && app.tool != SELECT_TOOL)
        || (app.chain as i32) != 0
        || ((cad_length_entry() as i32) != 0
            && !ctrl
            && !alt
            && (key == 8
                || key == 46
                || key == 32
                || (key >= 48 && key <= 57)
                || (key >= 96 && key <= 111)
                || key == 191
                || key == 222
                || key == 190
                || key == 189
                || ((*(&raw mut app.typed as *mut i8) as i32) != 0 && (key == 77 || key == 67))))
        || (((run_drawing() as i32) != 0 || (site_sketch() as i32) != 0)
            && !app.sketch.is_null()
            && !ctrl
            && !alt))
    {
        if (key == 9 || (key == 13 && (*(&raw mut app.typed as *mut i8)) == 0))
            && !ctrl
            && !alt
            && (wall_coordinates() as i32) != 0
        {
            return;
        }
        if key == 13 && (*(&raw mut app.typed as *mut i8) as i32) != 0 {
            typed_length();
        }
        if (key == 8 || key == 46) && (*(&raw mut app.typed as *mut i8) as i32) != 0 {
            (*(&raw mut app.typed as *mut i8)
                .offset((strlen(&raw mut app.typed as *mut i8) - 1usize) as isize)) = 0 as i8;
        }
        if key == 32 && (*(&raw mut app.typed as *mut i8)) == 0 && app.drag == 0 {
            set_tool(SELECT_TOOL);
        }
        status();
        return;
    }
    if (app.drag != 0 && ((gesture_key(key, ctrl, alt) as i32) != 0 || (key >= 37 && key <= 40))) {
        return;
    }
    let mapped: i32 = shortcut_command(key, ctrl, shift, alt);
    if walker_view() {
        if (((ctrl as i32) != 0 || (key >= 112 && key <= 135))
            && mapped >= VIEW_SWAP
            && mapped <= VIEW_CLOSE_ALL)
        {
            if !repeat {
                dispatch(mapped);
            }
        } else if !ctrl && !alt && !walk_playing() && !walker_key(key, true, GetTickCount64()) {
            move_camera(key);
        }
        return;
    }
    if mapped != 0 {
        if !repeat || (hotkey_repeat(mapped) as i32) != 0 {
            if mapped != ADD_BREAK || !app.sel.is_null() {
                dispatch(mapped);
            }
        }
        return;
    }
    if (ctrl as i32) != 0 || (alt as i32) != 0 {
        return;
    }
    if app.view != PLAN_VIEW {
        if key >= 37 && key <= 40 && !app.sel.is_null() {
            edit_command(key);
        } else if (key >= 37 && key <= 40) || key == 87 || key == 83 || key == 65 {
            move_camera(key);
        }
        return;
    }
    if key == 8 && !repeat && !app.sel.is_null() {
        dispatch(DELETE_ITEM);
        return;
    }
    if key == 82
        && (is(
            app.prefs,
            c"hotkeyPreset".as_ptr().cast_mut(),
            c"classic".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        if !repeat && !rotate_placement(shift) && !app.sel.is_null() {
            changed(apply_transform(
                v(0.0f64, 0.0f64),
                if (shift as i32) != 0 {
                    ((-3.141592653589793f64) / 2.0f64)
                } else {
                    (3.141592653589793f64 / 2.0f64)
                },
                0,
            ));
        }
        return;
    }
    if key >= 37 && key <= 40 {
        edit_command(key);
    }
    if key == 13 && !repeat {
        dispatch(SPEC);
    }
}

/* DefWindowProc turns an unhandled Alt tap into menu focus. A drag or
a shortcut using Alt consumes the release along with the press. */

unsafe fn system_key(m: *mut tagMSG) -> bool {
    static mut used_alt: bool = unsafe { false };
    let down: bool = (*m).message == 260u32 || (*m).message == 256u32;
    let key: i32 = (*m).wParam as i32;
    if ((*m).message == 261u32 || (*m).message == 257u32) && key == 18 {
        let stop: bool = (used_alt as i32) != 0 || app.drag != 0;
        if app.drag != 0 {
            pointer_modifiers();
        }
        used_alt = false;
        return stop;
    }
    if !down {
        return false;
    }
    let repeat: bool = (((*m).lParam & ((1 << 30) as i64)) != 0i64);
    if key == 18 {
        if !repeat {
            used_alt = app.drag != 0;
            if used_alt {
                pointer_modifiers();
            }
        }
        return used_alt;
    }
    if !keydown(18) || (alt_graph() as i32) != 0 {
        return false;
    }
    used_alt = true;
    if app.drag != 0 && (gesture_key(key, keydown(17), true) as i32) != 0 {
        return true;
    }
    if (*m).hwnd != app.gl && (*m).hwnd != app.canvas && (*m).hwnd != app.main {
        return false;
    }
    let cmd: i32 = shortcut_command(key, keydown(17), keydown(16), true);
    if cmd == 0 || (walker_view() as i32) != 0 {
        return false;
    }
    if !repeat || (hotkey_repeat(cmd) as i32) != 0 {
        dispatch(cmd);
    }
    return true;
}

unsafe extern "C" fn canvas_proc(h: *mut c_void, msg: u32, wp: u64, lp: i64) -> i64 {
    'cases1: {
        match msg {
            255 => {
                if h == app.gl && (walker_locked() as i32) != 0 {
                    if !walker_view() || GetCapture() != h || GetFocus() != h {
                        walker_stop();
                    } else {
                        let mut data: tagRAWINPUT = zeroed::<tagRAWINPUT>();
                        let mut size: u32 = (size_of::<tagRAWINPUT>() as u32);
                        let bytes: u32 = GetRawInputData(
                            lp as *mut c_void,
                            268435459u32,
                            &raw mut data as *mut c_void,
                            &raw mut size,
                            (size_of::<tagRAWINPUTHEADER>() as u32),
                        );
                        if bytes != (-1i32 as u32) {
                            walker_mouse(&raw mut data, bytes);
                        }
                    }
                }
            }
            307 => {
                SetTextColor(wp as *mut c_void, ui_palette.text);
                SetBkColor(wp as *mut c_void, ui_palette.field);
                SetDCBrushColor(wp as *mut c_void, ui_palette.field);
                return GetStockObject(18) as i64;
            }
            20 => {
                return 1i64;
            }
            15 => {
                let mut paint: tagPAINTSTRUCT = zeroed::<tagPAINTSTRUCT>();
                let dest: *mut c_void = BeginPaint(h, &raw mut paint);
                let width: i32 = app.width;
                let height: i32 = app.height;
                let mut viewport: tagRECT = zeroed::<tagRECT>();
                GetClientRect(h, &raw mut viewport);
                app.width = viewport.right;
                app.height = viewport.bottom;
                if h == app.gl {
                    let active: i32 = app.view;
                    if (app.tiled as i32) != 0 && active == PLAN_VIEW {
                        app.view = app.tiled_view;
                    }
                    paint_gl();
                    app.view = active;
                } else if app.width > 0 && app.height > 0 {
                    let dc: *mut c_void = CreateCompatibleDC(dest);
                    let bmp: *mut c_void = CreateCompatibleBitmap(dest, app.width, app.height);
                    let old: *mut c_void = SelectObject(dc, bmp);
                    render_plan(dc);
                    position_measure();
                    BitBlt(dest, 0, 0, app.width, app.height, dc, 0, 0, 13369376u32);
                    SelectObject(dc, old);
                    DeleteObject(bmp);
                    DeleteDC(dc);
                }
                app.width = width;
                app.height = height;
                EndPaint(h, &raw mut paint);
                return 0i64;
            }
            32 => {
                if ((((lp as u64) & 65535u64) as u16) as i32) == 1 {
                    if h == app.gl && (walker_locked() as i32) != 0 {
                        SetCursor(null_mut::<c_void>());
                        return 1i64;
                    }
                    if h == app.canvas
                        && app.tool == SELECT_TOOL
                        && !app.sel.is_null()
                        && app.edit_mode == 0
                    {
                        let mut at0: tagPOINT = zeroed::<tagPOINT>();
                        if GetCursorPos(&raw mut at0) != 0 && ScreenToClient(h, &raw mut at0) != 0 {
                            let mut grips: PlanGrips = plan_grips();
                            let mut code: i32 = if app.drag != 0 {
                                app.handle
                            } else {
                                grip_hit(&raw mut grips, world(v(at0.x as f64, at0.y as f64)))
                            };
                            if code == 0 && app.drag == 0 && selection_count() == 1 {
                                code = dim_grip(app.sel, world(v(at0.x as f64, at0.y as f64)));
                            }
                            if (code >= 1 && code < GRIP_END)
                                || code >= LEADER_GRIP
                                || (code >= DIM_GRIP && code <= DIM_ADD_GRIP)
                            {
                                SetCursor(LoadCursorW(
                                    null_mut::<c_void>(),
                                    grip_cursor(&raw mut grips, code),
                                ));
                                return 1i64;
                            }
                        }
                    }
                    if h == app.gl && (solar_drag(app.mouse_nav) as i32) != 0 {
                        SetCursor(LoadCursorW(
                            null_mut::<c_void>(),
                            if app.mouse_nav == R_ROTATE {
                                ((32644u16 as u64) as *mut u16)
                            } else {
                                ((32515u16 as u64) as *mut u16)
                            },
                        ));
                        return 1i64;
                    }
                    if h == app.gl
                        && (section_tool() != 0
                            || app.click_nav != 0
                            || (camera_placement(app.tool) as i32) != 0
                            || app.variant == WALL_REGION
                            || app.variant == MOLD_REPLACE)
                    {
                        SetCursor(LoadCursorW(
                            null_mut::<c_void>(),
                            if section_tool() == TEXT_TOOL {
                                ((32513u16 as u64) as *mut u16)
                            } else {
                                ((32515u16 as u64) as *mut u16)
                            },
                        ));
                        return 1i64;
                    }
                    SetCursor(LoadCursorW(
                        null_mut::<c_void>(),
                        (if app.tool == SELECT_TOOL
                            || (h == app.gl
                                && app.tool != PAINT_TOOL
                                && !(app.variant >= EL_OUTLET && app.variant <= EL_ADD_LIGHT))
                        {
                            ((32512u16 as u64) as *mut u16)
                        } else {
                            ((32515u16 as u64) as *mut u16)
                        }),
                    ));
                    return 1i64;
                }
            }
            513 | 514 | 512 | 519 | 520 | 516 | 517 | 515 | 522 => {
                if h == app.gl && (walker_locked() as i32) != 0 && msg != 522u32 {
                    if msg == 516u32 {
                        walker_stop();
                    } else if msg == 513u32 {
                        device_3d(app.width / 2, app.height / 2, true);
                    }
                    return 0i64;
                }
                if (app.tiled as i32) != 0
                    && (if h == app.gl {
                        ((app.view == PLAN_VIEW) as i32)
                    } else {
                        ((view_active() != 0) as i32)
                    }) != 0
                {
                    if msg == 512u32 || app.drag != 0 {
                        return 0i64;
                    }
                    view_canvas(h);
                }
                if msg == 512u32
                    && (app.edit_mode == POSITION_PASTE
                        || app.tool == PAINT_TOOL
                        || (corner_tool() as i32) != 0
                        || (h == app.gl
                            && !app.model_hover
                            && (camera_placement(app.tool) as i32) != 0))
                {
                    let mut track: tagTRACKMOUSEEVENT = tagTRACKMOUSEEVENT {
                        cbSize: (size_of::<tagTRACKMOUSEEVENT>() as u32),
                        dwFlags: 2u32,
                        hwndTrack: h,
                        dwHoverTime: 0u32,
                    };
                    TrackMouseEvent(&raw mut track);
                }
                if app.edit_mode == 0 && (msg == 513u32 || msg == 515u32) {
                    snprintf(
                        &raw mut app.action as *mut i8,
                        size_of::<[i8; 128]>(),
                        c"%s".as_ptr().cast_mut(),
                        if app.tool == SELECT_TOOL {
                            (if msg == 515u32 {
                                c"Object specification".as_ptr().cast_mut()
                            } else {
                                c"Move or resize".as_ptr().cast_mut()
                            })
                        } else {
                            action_name(if app.variant != 0 {
                                app.variant
                            } else {
                                app.tool
                            })
                        },
                    );
                }
                process_pointer(msg, wp, lp);
                return 0i64;
            }
            675 => {
                if (app.corner_hover as i32) != 0 && h == app.canvas {
                    app.corner_hover = false;
                    redraw();
                }
                if app.edit_mode == POSITION_PASTE && (app.paste.placed as i32) != 0 {
                    app.paste.placed = {
                        let value = false;
                        app.snap_active = value;
                        value
                    };
                    redraw();
                }
                if app.tool == PAINT_TOOL {
                    clear_paint_hover();
                    redraw();
                    status();
                }
                if h == app.gl && (app.model_hover as i32) != 0 {
                    app.model_hover = false;
                    redraw();
                }
                return 0i64;
            }
            533 | 31 | 8 => {
                if h == app.gl && (msg != 533u32 || (walker_locked() as i32) != 0) {
                    walker_stop();
                }
                if app.drag != 0 {
                    abort_pointer();
                }
                if msg != 533u32 {
                    app.chorded = false;
                }
                return 0i64;
            }
            257 => {
                if h == app.gl && (walker_key(wp as i32, false, GetTickCount64()) as i32) != 0 {
                    return 0i64;
                }
                if wp == 16u64 || wp == 17u64 || wp == 83u64 {
                    pointer_modifiers();
                }
                return 0i64;
            }
            256 => {
                shortcut(wp as i32, ((lp & ((1 << 30) as i64)) != 0i64));
                return 0i64;
            }
            258 => {
                if (((app.drag == 1 && app.tool != SELECT_TOOL)
                    || (app.chain as i32) != 0
                    || (cad_length_entry() as i32) != 0
                    || (((run_drawing() as i32) != 0 || (site_sketch() as i32) != 0)
                        && !app.sketch.is_null()))
                    && !keydown(17)
                    && !keydown(18)
                    && wp >= 32u64
                    && wp < 127u64
                    && !strchr(c"0123456789.'\"/ -mcMC".as_ptr().cast_mut(), wp as i32).is_null()
                    && ((*(&raw mut app.typed as *mut i8) as i32) != 0
                        || strchr(c" mMcC".as_ptr().cast_mut(), wp as i32).is_null())
                    && strlen(&raw mut app.typed as *mut i8) < size_of::<[i8; 96]>() - 1usize)
                {
                    let n: usize = strlen(&raw mut app.typed as *mut i8);
                    (*(&raw mut app.typed as *mut i8).offset(n as isize)) = wp as i8;
                    (*(&raw mut app.typed as *mut i8).offset((n + 1usize) as isize)) = 0 as i8;
                    status();
                }
                return 0i64;
            }
            _ => {}
        }
    }
    return DefWindowProcW(h, msg, wp, lp);
}

unsafe fn desktop_font() -> *mut c_void {
    return CreateFontW(
        -ui_px(14),
        0,
        0,
        0,
        400,
        0u32,
        0u32,
        0u32,
        1u32,
        0u32,
        0u32,
        5u32,
        0u32,
        wide_ptr!("Segoe UI"),
    );
}

unsafe extern "C" fn replace_font(h: *mut c_void, old: i64) -> i32 {
    if (SendMessageW(h, 49u32, 0u64, 0i64) as *mut c_void) == (old as *mut c_void) {
        SendMessageW(h, 48u32, app.font as u64, 0i64);
    }
    return 1;
}

unsafe fn resize_desktop(h: *mut c_void, dpi: i32, suggested: *mut tagRECT) {
    let old_dpi: i32 = ui_dpi();
    if dpi < 96 || dpi > 768 {
        return;
    }
    let sync: bool = app.sync;
    app.sync = true;
    app.dpi = dpi;
    if dpi != old_dpi && !app.status.is_null() {
        let font: *mut c_void = desktop_font();
        if !font.is_null() {
            let previous: *mut c_void = app.font;
            app.font = font;
            if !previous.is_null() {
                EnumChildWindows(h, replace_font as *mut c_void, previous as i64);
                DeleteObject(previous);
            }
        }
        let side: i32 = ui_px(30);
        SendMessageW(
            app.camera_bar,
            (1024 + 31) as u32,
            0u64,
            ((((((((side as u64) & 65535u64) as u16) as u32)
                | (((((side as u64) & 65535u64) as u16) as u32) << 16)) as i32)
                as u32) as i64),
        );
        SendMessageW(
            app.render_bar,
            (1024 + 31) as u32,
            0u64,
            ((((((((side as u64) & 65535u64) as u16) as u32)
                | (((((side as u64) & 65535u64) as u16) as u32) << 16)) as i32)
                as u32) as i64),
        );
        let ratio: f64 = (dpi as f64) / (old_dpi as f64);
        app.zoom = clamp(app.zoom * ratio, 0.002f64, 80.0f64);
        {
            let mut i: i32 = 0;
            while i < app.zoom_count {
                (*(&raw mut app.zoom_history as *mut AppPart2).offset(i as isize)).scale = clamp(
                    (*(&raw mut app.zoom_history as *mut AppPart2).offset(i as isize)).scale
                        * ratio,
                    0.002f64,
                    80.0f64,
                );
                i += 1;
            }
        }
    }
    if !suggested.is_null() {
        SetWindowPos(
            h,
            null_mut::<c_void>(),
            (*suggested).left,
            (*suggested).top,
            (*suggested).right - (*suggested).left,
            (*suggested).bottom - (*suggested).top,
            (16 | 4) as u32,
        );
    }
    app.sync = sync;
    if !app.status.is_null() {
        arrange_windows();
        position_measure();
        update_ui();
        RedrawWindow(
            h,
            null_mut::<tagRECT>(),
            null_mut::<c_void>(),
            ((1 | 4) | 128) as u32,
        );
    }
}

unsafe fn controls() {
    app.dpi = window_dpi(app.main);
    app.font = desktop_font();
    let menu: *mut c_void = main_menu();
    if SetMenu(app.main, menu) == 0 {
        DestroyMenu(menu);
    }
    tools_init();
    app.render_bar = toolbar(
        0,
        &raw mut render_buttons as *mut Button,
        ((size_of::<[Button; 17]>() / size_of::<Button>()) as i32),
    );
    app.camera_bar = toolbar(
        0,
        &raw mut camera_buttons as *mut Button,
        ((size_of::<[Button; 17]>() / size_of::<Button>()) as i32),
    );
    app.camera_title = child(wide_ptr!("STATIC"), (((512 | 12) | 128) | 16384) as u32, 0);
    app.tab = child(
        wide_ptr!("SysTabControl32"),
        ((((0 | 32768) | 8192) | 1024) | 16384) as u32,
        TABS,
    );
    app.view_list = child(wide_ptr!("BUTTON"), 0u32, VIEW_TAB_PICKER);
    SetWindowTextW(app.view_list, wide_ptr!("▾"));
    let tips: *mut c_void = CreateWindowExW(
        0u32,
        wide_ptr!("tooltips_class32"),
        null_mut::<u16>(),
        2147483648u32 | 1u32,
        2147483648u32 as i32,
        2147483648u32 as i32,
        2147483648u32 as i32,
        2147483648u32 as i32,
        app.main,
        null_mut::<c_void>(),
        app.instance,
        null_mut::<c_void>(),
    );
    control_tip(tips, app.main, app.view_list, wide_ptr!("Open views"));
    views_init();
    dock_init();
    app.canvas = child(wide_ptr!("ArchitectCanvas"), 33554432u32, 0);
    app.gl = child(wide_ptr!("ArchitectCanvas"), 67108864u32, 0);
    ShowWindow(app.gl, 0);
    app.status = child(
        wide_ptr!("msctls_statusbar32"),
        (((4 | 8) | 64) | 2048) as u32,
        0,
    );
    SetWindowSubclass(app.status, status_proc as *mut c_void, 1u64, 0u64);
    theme_update();
    arrange_windows();
    refresh();
    fit_plan();
    DragAcceptFiles(app.main, 1);
    SetTimer(app.main, 1u64, 60000u32, null_mut::<c_void>());
}

unsafe fn save_position(h: *mut c_void) {
    let mut wp: tagWINDOWPLACEMENT = tagWINDOWPLACEMENT {
        length: (size_of::<tagWINDOWPLACEMENT>() as u32),
        ..zeroed()
    };
    if GetWindowPlacement(h, &raw mut wp) == 0 {
        return;
    }
    let r: tagRECT = wp.rcNormalPosition;
    let place: *mut Json = put(app.prefs, c"mainWindow".as_ptr().cast_mut(), node(OBJECT));
    setnum(place, c"x".as_ptr().cast_mut(), r.left as f64);
    setnum(place, c"y".as_ptr().cast_mut(), r.top as f64);
    setnum(
        place,
        c"width".as_ptr().cast_mut(),
        (r.right - r.left) as f64,
    );
    setnum(
        place,
        c"height".as_ptr().cast_mut(),
        (r.bottom - r.top) as f64,
    );
    setnum(place, c"dpi".as_ptr().cast_mut(), ui_dpi() as f64);
    setbool(
        place,
        c"maximized".as_ptr().cast_mut(),
        wp.showCmd == 3u32 || (wp.flags & 2u32) != 0,
    );
    preferences_save();
}

unsafe extern "C" fn main_proc(h: *mut c_void, msg: u32, wp: u64, lp: i64) -> i64 {
    'cases1: {
        match msg {
            1 => {
                app.main = h;
                controls();
                return 0i64;
            }
            74 => {
                return request_drawing(wp as *mut c_void, lp as *mut tagCOPYDATASTRUCT) as i64;
            }
            32848 => {
                arrange_windows();
                update_ui();
                return 0i64;
            }
            32820 => {
                workspace_close(wp as *mut c_void);
                return 0i64;
            }
            279 => {
                if ((((lp as u64) >> 16) & 65535u64) as u16) == 0
                    && (main_menu_popup(wp as *mut c_void, shortcut_context()) as i32) != 0
                {
                    return 0i64;
                }
            }
            5 => {
                if wp != 1u64 {
                    arrange_windows();
                }
                return 0i64;
            }
            736 => {
                resize_desktop(
                    h,
                    (((wp >> 16) & 65535u64) as u16) as i32,
                    lp as *mut tagRECT,
                );
                return 0i64;
            }
            36 => {
                let dpi: i32 = if !app.main.is_null() {
                    ui_dpi()
                } else {
                    window_dpi(h)
                };
                let mut minimum: tagPOINT = tagPOINT {
                    x: MulDiv(MIN_DESKTOP_WIDTH, dpi, 96),
                    y: MulDiv(MIN_DESKTOP_HEIGHT, dpi, 96),
                };
                let mut info: tagMONITORINFO = tagMONITORINFO {
                    cbSize: (size_of::<tagMONITORINFO>() as u32),
                    ..zeroed()
                };
                if GetMonitorInfoW(MonitorFromWindow(h, 2u32), &raw mut info) != 0 {
                    minimum.x = fmin(
                        minimum.x as f64,
                        (info.rcWork.right - info.rcWork.left) as f64,
                    ) as i32;
                    minimum.y = fmin(
                        minimum.y as f64,
                        (info.rcWork.bottom - info.rcWork.top) as f64,
                    ) as i32;
                }
                (*(lp as *mut tagMINMAXINFO)).ptMinTrackSize = minimum;
                return 0i64;
            }
            7 => {
                if !app.canvas.is_null() {
                    SetFocus(if app.view == PLAN_VIEW {
                        app.canvas
                    } else {
                        app.gl
                    });
                }
                return 0i64;
            }
            273 => {
                let cmd: i32 = ((wp & 65535u64) as u16) as i32;
                if app.sync {
                    return 0i64;
                }
                if cmd >= SELECT_TOOL {
                    dispatch(cmd);
                    return 0i64;
                }
                break 'cases1;
            }
            43 => {
                if lp != 0 && (*(lp as *mut tagDRAWITEMSTRUCT)).hwndItem == app.tab {
                    draw_view_tab(lp as *mut tagDRAWITEMSTRUCT);
                    return 1i64;
                }
            }
            78 => {
                let n: *mut tagNMHDR = lp as *mut tagNMHDR;
                if (view_tip(n) as i32) != 0 || (tools_notify(n) as i32) != 0 {
                    return 0i64;
                }
                if app.sync {
                    return 0i64;
                }
                if (*n).code == (-551i32 as u32) {
                    if (*n).hwndFrom == app.tab {
                        view_select(SendMessageW(app.tab, (4864 + 11) as u32, 0u64, 0i64) as i32);
                    }
                    return 0i64;
                }
                break 'cases1;
            }
            529 => {
                walker_stop();
            }
            287 => {
                if lp == 0
                    || (((((wp >> 16) & 65535u64) as u16) as i32) & ((16 | 2048) | 8192)) != 0
                    || !menu_help(
                        lp as *mut c_void,
                        ((wp & 65535u64) as u16) as i32,
                        shortcut_context(),
                    )
                {
                    status();
                }
                return 0i64;
            }
            530 => {
                status();
            }
            275 => {
                if wp == 10u64 {
                    walker_tick(GetTickCount64());
                    return 0i64;
                }
                if wp == 8u64 {
                    KillTimer(h, 8u64);
                    preferences_save();
                    return 0i64;
                }
                if wp == 7u64 {
                    preview_timer();
                    return 0i64;
                }
                if wp == 6u64 {
                    solar_tick(GetTickCount64());
                    return 0i64;
                }
                if wp == 5u64 {
                    vr_tick();
                    return 0i64;
                }
                if wp == 3u64 {
                    walk_tick(GetTickCount64());
                    return 0i64;
                }
                if wp == 4u64 {
                    recording_clock(GetTickCount64());
                    return 0i64;
                }
                if wp == 2u64 {
                    nav_tick(GetTickCount64());
                    return 0i64;
                }
                if wp == 1u64 && !recovery_update(GetTickCount64(), false) {
                    SetWindowTextW(
                        app.status,
                        wide_ptr!("Auto Save could not finish. Save a copy of the plan."),
                    );
                }
                return 0i64;
            }
            28 => {
                if wp == 0 {
                    walker_stop();
                }
                if wp == 0 {
                    abort_pointer();
                }
                if wp == 0 && !recovery_update(GetTickCount64(), true) {
                    SetWindowTextW(
                        app.status,
                        wide_ptr!("Auto Save could not finish. Save a copy of the plan."),
                    );
                }
            }
            563 => {
                let path: *mut u16 = file_buffer();
                let drop0: *mut c_void = wp as *mut c_void;
                let valid: bool = dropped_drawing(drop0, path);
                DragFinish(drop0);
                if valid {
                    open_path(path);
                } else {
                    SetWindowTextW(
                        app.status,
                        wide_ptr!(
                            "Drop a .house, .plan, .json, .dxf, .dwg or .ifc drawing to open it."
                        ),
                    );
                }
                free(path as *mut c_void);
                return 0i64;
            }
            16 => {
                if proceed() {
                    save_position(h);
                    recovery_close(true);
                    KillTimer(h, 1u64);
                    recording_finish();
                    tools_dispose();
                    dock_dispose();
                    views_dispose();
                    release_gl();
                    DestroyWindow(h);
                }
                return 0i64;
            }
            2 => {
                clear_paint_hover();
                dispose_menu_icons();
                PostQuitMessage(0);
                return 0i64;
            }
            _ => {}
        }
    }
    return DefWindowProcW(h, msg, wp, lp);
}

#[no_mangle]
pub unsafe extern "C" fn desktop_init(
    instance: *mut c_void,
    window_class: *mut u16,
    local: *mut u16,
    roaming: *mut u16,
) -> bool {
    app.instance = instance;
    app.side = {
        let value = {
            let value = true;
            app.ghost = value;
            value
        };
        app.grid = value;
        value
    };
    app.view = PLAN_VIEW;
    app.tool = SELECT_TOOL;
    app.zoom = 1.0f64;
    let mut init: tagINITCOMMONCONTROLSEX = tagINITCOMMONCONTROLSEX {
        dwSize: (size_of::<tagINITCOMMONCONTROLSEX>() as u32),
        dwICC: (255 | 256) as u32,
    };
    InitCommonControlsEx(&raw mut init);
    app.lib = embedded_library();
    (*(&raw mut app.roaming as *mut u16).offset(0isize)) = 0u16;
    if (!roaming.is_null()
        && wcslen(roaming) < (((size_of::<[u16; 640]>() / size_of::<u16>()) as i32) as usize))
    {
        wcscpy(&raw mut app.roaming as *mut u16, roaming);
    }
    recovery_init(local, roaming);
    preferences_init(local);
    if app.lib.data.is_null()
        || app.lib.models.is_null()
        || (!load_doc(&raw mut app.doc, default_plan())
            && !load_doc(
                &raw mut app.doc,
                copy(get(
                    at(get(app.lib.data, c"templates".as_ptr().cast_mut()), 0),
                    c"plan".as_ptr().cast_mut(),
                )),
            ))
    {
        return false;
    }
    preferences_apply();
    app.recovery_revision = 18446744073709551615u64;
    let levels: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(levels) {
            if is(
                at(levels, i),
                c"kind".as_ptr().cast_mut(),
                c"floor".as_ptr().cast_mut(),
            ) {
                app.level = i;
                break 'cycle1;
            }
            i += 1;
        }
    }
    let mut cls: tagWNDCLASSW = zeroed::<tagWNDCLASSW>();
    cls.hInstance = instance;
    cls.hCursor = LoadCursorW(null_mut::<c_void>(), (32512u16 as u64) as *mut u16);
    cls.lpszClassName = wide_ptr!("ArchitectCanvas");
    cls.style = (8 | 32) as u32;
    cls.lpfnWndProc = canvas_proc as *mut c_void;
    if RegisterClassW(&raw mut cls) == 0 {
        return false;
    }
    cls.lpszClassName = window_class;
    cls.lpfnWndProc = main_proc as *mut c_void;
    cls.style = 0u32;
    cls.hbrBackground = GetSysColorBrush(15);
    cls.hIcon = LoadIconW(null_mut::<c_void>(), (32512u16 as u64) as *mut u16);
    if RegisterClassW(&raw mut cls) == 0 {
        return false;
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn desktop_start(path: *mut u16) {
    let opened: bool = (*path as i32) != 0 && (open_path(path) as i32) != 0;
    if !opened
        && (is(
            app.prefs,
            c"startup".as_ptr().cast_mut(),
            c"last".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        let last: *mut u16 = file_buffer();
        wide(
            last,
            PATH_CHARS,
            str(at(get(app.prefs, c"recentFiles".as_ptr().cast_mut()), 0)),
        );
        if (*last as i32) != 0
            && _wcsicmp(last, path) != 0
            && GetFileAttributesW(last) != (-1i32 as u32)
        {
            open_path(last);
        }
        free(last as *mut c_void);
    }
    recovery_dialog(true);
}

#[no_mangle]
pub unsafe extern "C" fn desktop_requests() {
    let mut path: *mut u16 = null_mut::<u16>();
    while (IsWindowEnabled(app.main) != 0 && GetCapture().is_null() && {
        let value = next_drawing();
        path = value;
        value
    } != (null_mut::<c_void>()
        as *mut u16))
    {
        if _wcsicmp(path, &raw mut app.path as *mut u16) != 0 {
            open_path(path);
        }
        free(path as *mut c_void);
    }
}

#[no_mangle]
pub unsafe extern "C" fn desktop_input(m: *mut tagMSG) -> bool {
    let sun: *mut c_void = (if (study_running() as i32) != 0 {
        GetDlgItem(app.main, SUN_STUDY)
    } else {
        null_mut::<c_void>()
    });
    if !sun.is_null() && ((*m).hwnd == sun || IsChild(sun, (*m).hwnd) != 0) {
        if (*m).message == 256u32 && (*m).wParam == 27u64 {
            SendMessageW(sun, 16u32, 0u64, 0i64);
            return true;
        }
        return IsDialogMessageW(sun, m) != 0;
    }
    if !app.tab.is_null()
        && (*m).message == 256u32
        && (*m).wParam == 27u64
        && GetCapture() == app.tab
    {
        SendMessageW(app.tab, 31u32, 0u64, 0i64);
        return true;
    }
    let prior: *mut c_void = if (*m).message == 256u32 {
        GetFocus()
    } else {
        null_mut::<c_void>()
    };
    if (materials_input(m) as i32) != 0
        || (measure_input(m) as i32) != 0
        || (system_key(m) as i32) != 0
        || (tools_input(m) as i32) != 0
        || (workspace_input(m) as i32) != 0
        || (dock_input(m) as i32) != 0
    {
        if (*m).message == 256u32 && prior != GetFocus() {
            workspace_focus(GetFocus());
        }
        return true;
    }
    if (*m).message == 256u32 && (*m).hwnd != app.canvas && (*m).hwnd != app.gl {
        if (*m).wParam == 27u64 {
            SetFocus(if app.view == PLAN_VIEW {
                app.canvas
            } else {
                app.gl
            });
            return true;
        }
        if (*m).wParam != 13u64 {
            shortcut(
                (*m).wParam as i32,
                (((*m).lParam & ((1 << 30) as i64)) != 0i64),
            );
            return true;
        }
    }
    return false;
}

#[no_mangle]
pub unsafe extern "C" fn desktop_dispose() {
    clear_walk_world();
    let mut path: *mut u16 = null_mut::<u16>();
    while ({
        let value = next_drawing();
        path = value;
        value
    } != (null_mut::<c_void>() as *mut u16))
    {
        free(path as *mut c_void);
    }
    free_faces(&raw mut app.faces);
    render_reset();
    dispose_plots();
    clear_plant_models();
    reset_plant_search();
    clear_room_references();
    clear_plan_pictures();
    release_doc(&raw mut app.doc);
    reset_variant();
    reset_tool_history();
    clear_camera();
    drop(app.prefs);
    theme_dispose();
    drop(app.templates);
    drop(app.catalog);
    drop(app.lib.data);
    drop(app.preview_member);
    clear_clipboard();
    drop(app.draft_path);
    drop(app.cad_points);
    DeleteObject(app.font);
}
