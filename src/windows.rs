#[cfg(not(test))]
use architect::native_editor as app;
use architect::*;

// The C host accesses the same cells by their original field offsets.
// SAFETY: App contains only fields for which zero is a valid initial value.
#[export_name = "app"]
static mut DESKTOP: App = unsafe { zeroed() };
use std::cell::Cell;

#[derive(Copy, Clone, PartialEq)]
enum Phase {
    New,
    Starting,
    Running,
    Closing,
    Disposing,
    Closed,
}

thread_local! {
    static DESKTOP_PHASE: Cell<Phase> = const { Cell::new(Phase::New) };
}

fn desktop_available() -> bool {
    matches!(DESKTOP_PHASE.get(), Phase::Running | Phase::Closing)
}

const VIEWS: [*mut u16; 8] = [
    wide_ptr!("Floor Plan"),
    wide_ptr!("3D Overview"),
    wide_ptr!("Walkthrough"),
    wide_ptr!("Framing"),
    wide_ptr!("Front Elevation"),
    wide_ptr!("Side Elevation"),
    wide_ptr!("Isometric"),
    wide_ptr!("Floor Overview"),
];
#[repr(C)]
#[derive(Copy, Clone)]
struct Button {
    pub cmd: i32,
    pub name: *mut u16,
}
const render_buttons: &[Button; 17] = &[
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
    Button {
        cmd: 0,
        name: null_mut(),
    },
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
];
const camera_buttons: &[Button; 17] = &[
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
    Button {
        cmd: 0,
        name: null_mut(),
    },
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
    Button {
        cmd: 0,
        name: null_mut(),
    },
    Button {
        cmd: NAV_HIDE,
        name: wide_ptr!("Hide Walls"),
    },
    Button {
        cmd: NAV_SPIN,
        name: wide_ptr!("Spin"),
    },
];
#[no_mangle]
pub unsafe extern "C" fn notice(message: *mut u16) {
    if spec_result(false) {
        return;
    }
    native_prompt(
        app().main.get(),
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
        app().main.get(),
        (cmd as i64) as *mut c_void,
        app().instance.get(),
        null_mut::<c_void>(),
    );
    SendMessageW(h, 48u32, app().font.get() as u64, 0i64);
    return h;
}

unsafe fn toolbar(cmd: i32, buttons: &[Button]) -> *mut c_void {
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
    for entry in buttons {
        let mut b: _TBBUTTON = _TBBUTTON::default();
        if entry.cmd == 0 {
            b.fsStyle = 1u8;
            b.iBitmap = ui_px(7);
        } else {
            b.idCommand = entry.cmd;
            b.fsState = 4u8;
            b.iBitmap = -2i32;
            b.fsStyle = (16 | 64) as u8;
            b.iString = entry.name as i64;
        }
        SendMessageW(h, (1024 + 68) as u32, 1u64, &raw mut b as i64);
    }
    SendMessageW(h, 1024 + 60, 1, 0);
    return h;
}

#[no_mangle]
pub unsafe extern "C" fn arrange_windows() {
    if app().status.get().is_null() {
        return;
    }
    let mut r: tagRECT = tagRECT::default();
    GetClientRect(app().main.get(), &raw mut r);
    let w: i32 = r.right;
    let h: i32 = r.bottom;
    let status0: bool = option(
        app().prefs.get(),
        c"showStatusBar".as_ptr().cast_mut(),
        true,
    );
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
    let camera_height: i32 = if ((app().tiled.get() as i32) != 0 || app().view.get() != PLAN_VIEW)
        && (option(app().prefs.get(), c"cameraBar".as_ptr().cast_mut(), true) as i32) != 0
    {
        bar_height
    } else {
        0
    };
    let render_height: i32 = if ((app().tiled.get() as i32) != 0 || app().view.get() != PLAN_VIEW)
        && (flag(app().prefs.get(), c"renderingBar".as_ptr().cast_mut()) as i32) != 0
    {
        bar_height
    } else {
        0
    };
    ShowWindow(
        app().status.get(),
        if (status0 as i32) != 0 { 5 } else { 0 },
    );
    view_tabs_arrange(x, y, span);
    let iso: bool = is(
        app().lens.get(),
        c"view".as_ptr().cast_mut(),
        c"isometric".as_ptr().cast_mut(),
    );
    SendMessageW(
        app().camera_bar.get(),
        (1024 + 4) as u32,
        CAM_ISO_PREV as u64,
        (!iso as i32) as i64,
    );
    SendMessageW(
        app().camera_bar.get(),
        (1024 + 4) as u32,
        CAM_ISO_NEXT as u64,
        (!iso as i32) as i64,
    );
    SendMessageW(
        app().camera_bar.get(),
        (1024 + 4) as u32,
        CAM_LOWER as u64,
        (!is(
            app().lens.get(),
            c"view".as_ptr().cast_mut(),
            c"floor-overview".as_ptr().cast_mut(),
        ) as i32) as i64,
    );
    let mut camera_size: tagSIZE = tagSIZE::default();
    SendMessageW(
        app().camera_bar.get(),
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
        app().camera_title.get(),
        x + ui_px(6),
        y + tab_height,
        fmax(1.0f64, (label_w - ui_px(8)) as f64) as i32,
        bar_height,
        1,
    );
    MoveWindow(
        app().camera_bar.get(),
        x + label_w,
        y + tab_height,
        span - label_w,
        bar_height,
        1,
    );
    ShowWindow(
        app().camera_title.get(),
        if camera_height != 0 && label_w > ui_px(10) {
            5
        } else {
            0
        },
    );
    ShowWindow(
        app().camera_bar.get(),
        if camera_height != 0 { 5 } else { 0 },
    );
    MoveWindow(
        app().render_bar.get(),
        x,
        y + tab_height + camera_height,
        span,
        bar_height,
        1,
    );
    ShowWindow(
        app().render_bar.get(),
        if render_height != 0 { 5 } else { 0 },
    );
    let mut viewport: tagRECT = tagRECT {
        left: x,
        top: y + tab_height + camera_height + render_height,
        right: x + span,
        bottom: h - bottom,
    };
    viewport.bottom -= solar_arrange(viewport);
    view_arrange(viewport);
    MoveWindow(
        app().status.get(),
        0,
        h - status_height,
        w,
        status_height,
        1,
    );
    status();
}

/// # Safety
/// Called by the editor thread with its status control and model live.
#[no_mangle]
pub unsafe extern "C" fn status() {
    unsafe {
        refresh_status();
    }
}

unsafe fn plan_command_checks(menu: *mut c_void) {
    let p: *mut Json = plan();
    let t: *mut Json = get(p, c"terrain".as_ptr().cast_mut());
    let f: *mut Json = get(p, c"foundation".as_ptr().cast_mut());
    let terrain: bool = !t.is_null() && !item_locked(t);
    let clear: bool = (terrain as i32) != 0 && !flag(t, c"cleared".as_ptr().cast_mut());
    let drawing: bool = workspace_active().is_null();
    let flat: bool = (drawing as i32) != 0 && app().view.get() == PLAN_VIEW;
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
            available: can_exchange_levels(p, app().level.get(), app().level.get() + 1),
        },
        WindowsRecord506 {
            cmd: SWAP_DOWN,
            available: can_exchange_levels(p, app().level.get(), app().level.get() - 1),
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
            available: (flat as i32) != 0 && !app().sel.get().is_null(),
        },
        WindowsRecord506 {
            cmd: ZOOM_BACK,
            available: app().zoom_count.get() > 0,
        },
        WindowsRecord506 {
            cmd: SPEC,
            available: (drawing as i32) != 0
                && (!app().sel.get().is_null() || (section_selected() as i32) != 0),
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
                items[i as usize].cmd as u32,
                (0 | (if (items[i as usize].available as i32) != 0 {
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
    refresh_selection_layer();
    let before: bool = app().sync.get();
    app().sync.set(true);
    view_sync();
    let mut title = desktop_title();
    SetWindowTextW(app().main.get(), title.as_mut_ptr());
    let levels: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
    let copy_access = CopyAccess::capture();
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
        app().doc.get().current > 0,
        app().doc.get().current < app().doc.get().last,
        copy_access.cut,
        copy_access.copy,
        (app().sel.get() != (null_mut::<c_void>() as *mut Json)
            || (section_selected() as i32) != 0),
        (app().clipboard.get() != (null_mut::<c_void>() as *mut Json)),
        app().level.get() + 1 < count(levels),
        app().level.get() > 0,
        can_rotate_items(),
    ];
    let m: *mut c_void = GetMenu(app().main.get());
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
        enabled[2] = {
            let value = {
                let value = layout;
                enabled[5] = value;
                value
            };
            enabled[3] = value;
            value
        };
        enabled[4] = true;
        enabled[8] = false;
    }
    EnableMenuItem(
        m,
        COPY_IN_PLACE as u32,
        (0 | (if workspace_active().is_null() && copy_access.in_place {
            0
        } else {
            1
        })) as u32,
    );
    EnableMenuItem(
        m,
        DUPLICATE_ITEM as u32,
        (0 | (if (enabled[3] as i32) != 0 { 0 } else { 1 })) as u32,
    );
    EnableMenuItem(
        m,
        PASTE_HOLD as u32,
        (0 | (if (enabled[5] as i32) != 0 { 0 } else { 1 })) as u32,
    );
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[i32; 9]>() / size_of::<i32>()) as i32)) {
            {
                EnableMenuItem(
                    m,
                    commands[i as usize] as u32,
                    (0 | (if (enabled[i as usize] as i32) != 0 {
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
            checked: option(app().prefs.get(), c"showToolbars".as_ptr().cast_mut(), true),
        },
        WindowsRecord581 {
            cmd: TOGGLE_STATUS,
            checked: option(
                app().prefs.get(),
                c"showStatusBar".as_ptr().cast_mut(),
                true,
            ),
        },
        WindowsRecord581 {
            cmd: SHOW_LINE_WEIGHTS,
            checked: !app().thin_lines.get(),
        },
        WindowsRecord581 {
            cmd: GRID_SNAPS,
            checked: option(app().prefs.get(), c"gridSnaps".as_ptr().cast_mut(), true),
        },
        WindowsRecord581 {
            cmd: OBJECT_SNAPS,
            checked: option(app().prefs.get(), c"objectSnaps".as_ptr().cast_mut(), true),
        },
        WindowsRecord581 {
            cmd: EL_AUTO_OUTLET,
            checked: app().variant.get() == EL_AUTO_OUTLET,
        },
        WindowsRecord581 {
            cmd: CAM_VR,
            checked: vr_active(),
        },
        WindowsRecord581 {
            cmd: SHOW_FRAME,
            checked: app().view.get() == FRAME_VIEW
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
            checked: app().view.get() == FRAME_VIEW && !orthographic_view(),
        },
        WindowsRecord581 {
            cmd: FRAME_ORTHO,
            checked: app().view.get() == FRAME_VIEW && (orthographic_view() as i32) != 0,
        },
        WindowsRecord581 {
            cmd: ANGLE_SNAPS,
            checked: option(app().prefs.get(), c"angleSnaps".as_ptr().cast_mut(), true),
        },
        WindowsRecord581 {
            cmd: SPLIT_VIEW,
            checked: app().tiled.get(),
        },
        WindowsRecord581 {
            cmd: CAM_BAR,
            checked: option(app().prefs.get(), c"cameraBar".as_ptr().cast_mut(), true),
        },
        WindowsRecord581 {
            cmd: AXES_FLOAT,
            checked: option(app().prefs.get(), c"axesFloating".as_ptr().cast_mut(), true),
        },
        WindowsRecord581 {
            cmd: AXES_FIXED,
            checked: flag(app().prefs.get(), c"axesFixed".as_ptr().cast_mut()),
        },
        WindowsRecord581 {
            cmd: AXES_ORIGIN,
            checked: flag(app().prefs.get(), c"axesOrigin".as_ptr().cast_mut()),
        },
        WindowsRecord581 {
            cmd: NAV_SPIN,
            checked: app().spin.get() != 0.0f64,
        },
        WindowsRecord581 {
            cmd: SHOW_ABOVE,
            checked: !app().hide_above.get(),
        },
        WindowsRecord581 {
            cmd: CROSSHAIRS,
            checked: app().crosshairs.get(),
        },
        WindowsRecord581 {
            cmd: COLOR_MODE,
            checked: app().monochrome.get(),
        },
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[WindowsRecord581; 21]>() / size_of::<WindowsRecord581>()) as i32)) {
            CheckMenuItem(
                m,
                checks[i as usize].cmd as u32,
                (if (checks[i as usize].checked as i32) != 0 {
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
        (0 | (if count(app().cad_points.get()) != 0 {
            0
        } else {
            1
        })) as u32,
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
    let active: i32 = if app().view.get() == PLAN_VIEW {
        app().tiled_view.get()
    } else {
        app().view.get()
    };
    if active == WALK_VIEW
        && app().view.get() == WALK_VIEW
        && !walker_view()
        && (*text(app().lens.get(), c"name".as_ptr().cast_mut())) == 0
    {
        wcscpy(&raw mut camera_name as *mut u16, wide_ptr!("Full Camera"));
    } else if (*text(app().lens.get(), c"name".as_ptr().cast_mut())) != 0 {
        wide_source(
            &mut camera_name,
            text(app().lens.get(), c"name".as_ptr().cast_mut()),
        );
    } else if !app().lens.get().is_null()
        && (active == FRAME_VIEW || active == FLOOR_VIEW || active == ISO_VIEW)
    {
        wide_source(&mut camera_name, camera_type_name(app().lens.get()));
    } else {
        wcscpy(
            &raw mut camera_name as *mut u16,
            VIEWS[(if active >= PLAN_VIEW && active <= FLOOR_VIEW {
                (active - PLAN_VIEW)
            } else {
                0
            }) as usize],
        );
    }
    SetWindowTextW(app().camera_title.get(), &raw mut camera_name as *mut u16);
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
        app().camera_bar.get(),
        (1024 + 2) as u32,
        NAV_SPIN as u64,
        ((app().spin.get() != 0.0f64) as i32) as i64,
    );
    let paintState: *mut Json = get(app().prefs.get(), c"materials".as_ptr().cast_mut());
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
        if app().variant.get() == PAINT_EDIT {
            c"adjustScope".as_ptr().cast_mut()
        } else {
            c"scope".as_ptr().cast_mut()
        },
    );
    if (*scope) == 0 {
        scope = if app().variant.get() == PAINT_EDIT {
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
                (if strcmp(scopes[k as usize], scope) == 0 {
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
        (if (app().mep_xray.get() as i32) != 0 {
            8
        } else {
            0
        }) as u32,
    );
    CheckMenuItem(
        m,
        EL_MASTER as u32,
        (if (interior_lights(plan(), app().view.get()) as i32) != 0 {
            8
        } else {
            0
        }) as u32,
    );
    CheckMenuItem(
        m,
        STAIR_DOWN as u32,
        (if (app().stair_down.get() as i32) != 0 {
            8
        } else {
            0
        }) as u32,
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
                commands0[i as usize] as u32,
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
        (if (app().grid.get() as i32) != 0 { 8 } else { 0 }) as u32,
    );
    CheckMenuItem(
        m,
        LY_OUTLINE as u32,
        (if (flag(app().prefs.get(), c"layoutDrawingSheet".as_ptr().cast_mut()) as i32) != 0 {
            8
        } else {
            0
        }) as u32,
    );
    CheckMenuItem(
        m,
        SHOW_GHOST as u32,
        (if (app().ghost.get() as i32) != 0 {
            8
        } else {
            0
        }) as u32,
    );
    CheckMenuItem(
        m,
        DIM_TEMP as u32,
        (if (option(
            app().prefs.get(),
            c"temporaryDimensions".as_ptr().cast_mut(),
            true,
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
        TOGGLE_SIDE as u32,
        (if (app().side.get() as i32) != 0 { 8 } else { 0 }) as u32,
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
    app().sync.set(before);
    if !before {
        dock_refresh(false);
    }
    status();
}

/// # Safety
/// The host supplies the active editor and owns its current room graph.
#[no_mangle]
pub unsafe extern "C" fn refresh() {
    unsafe { refresh_editor() }
}

/// # Safety
/// The native editor must own a live, editable drawing on its UI thread.
#[no_mangle]
pub unsafe extern "C" fn changed(ok: bool) {
    unsafe { publish_edit(ok) }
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
    if app().view.get() != PLAN_VIEW
        && command != PAINT_TOOL
        && command != SELECT_TOOL
        && !camera_placement(command)
        && !(command == PLACE
            && !get(app().item.get(), c"electrical".as_ptr().cast_mut()).is_null())
    {
        show_view(PLAN_VIEW);
    }
    update_ui();
    SetFocus(if app().view.get() == PLAN_VIEW {
        app().canvas.get()
    } else {
        app().gl.get()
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
    app().level.set(index);
    if app().view.get() == WALK_VIEW && !walk_playing() {
        let delta: f64 = if (walker_view() as i32) != 0 {
            (walk_base_at(plan(), floor_data(), app().target.get()) - app().walk_base.get())
        } else {
            (num(floor_data(), c"elevation".as_ptr().cast_mut()) - old)
        };
        app().eye.update(|old| old + (delta));
        app().walk_base.update(|old| old + (delta));
        setstr(app().lens.get(), c"levelId".as_ptr().cast_mut(), level_id());
        app().camera_moved.set(true);
    }
    select_one(null_mut::<Json>());
    refresh();
    if app().view.get() == FLOOR_VIEW && current_camera().is_null() {
        setstr(app().lens.get(), c"levelId".as_ptr().cast_mut(), level_id());
        fit_overview();
        nav_reset();
    }
    SetFocus(if app().view.get() == PLAN_VIEW {
        app().canvas.get()
    } else {
        app().gl.get()
    });
}

unsafe fn restore_cam(o: *mut Json) {
    if !o.is_null() && !open_camera(o) {
        notice(wide_ptr!(
            "Cannot open this camera. Check its position and direction."
        ));
    }
}

/// # Safety
/// The host transfers a detached tree and lends a terminated name. The
/// registered desktop thread owns the current document and UI services.
#[no_mangle]
pub unsafe extern "C" fn install_plan(p: *mut Json, path: *mut u16, recovered: bool) -> bool {
    unsafe { receive_drawing(p, path, recovered) }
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
    if !on_editor_thread() || editor_busy() || DESKTOP_PHASE.get() != Phase::Running {
        return;
    }
    finish_cost_edit();
    remember_action(cmd);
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
    if cmd >= PASTE_HOLD && cmd <= PAN_TOOL && app().view.get() != PLAN_VIEW {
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
    if (RECENT_PLAN..CLEAR_RECENT).contains(&cmd) {
        if let Some(path) = recent_drawing(cmd - RECENT_PLAN) {
            open_path(&path);
        }
        return;
    }
    if is_library_command(cmd) {
        let item: *mut Json = at(
            get(app().lib.get().data, c"items".as_ptr().cast_mut()),
            cmd - LIBRARY_ITEM,
        );
        if !item.is_null() {
            app().item.set(item);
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
                    if at(levels, i) == site && i != app().level.get() {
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
    if (TEMPLATES..STYLES).contains(&cmd) {
        start_drawing(DrawingSource::Template(cmd - TEMPLATES));
        return;
    }
    if cmd >= STYLES && cmd < UNITS_MENU {
        let style: *mut Json = at(
            get(app().lib.get().data, c"styles".as_ptr().cast_mut()),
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
        app().style.set(style);
        update_ui();
        status();
        return;
    }
    'cases2: {
        match cmd {
            SAMPLE_HOUSE => {
                start_drawing(DrawingSource::Sample);
            }
            NEW_PLAN => {
                start_drawing(DrawingSource::Default);
                return;
            }
            OPEN_PLAN | CHIEF_OPEN | IFC_OPEN | DXF_OPEN => {
                choose_and_open_drawing(cmd);
                return;
            }
            SAVE_PLAN | SAVE_AS => {
                save_drawing(cmd == SAVE_AS);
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
                SendMessageW(app().main.get(), 16u32, 0u64, 0i64);
                return;
            }
            UNDO | REDO => {
                cancel_drag();
                if travel(app().doc.as_ptr(), if cmd == UNDO { (-1i32) } else { 1 }) {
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
                if app().zoom_count.get() > 0 {
                    show_view(PLAN_VIEW);
                    previous_zoom();
                }
            }
            ZOOM_SELECTION => {
                if !app().sel.get().is_null() {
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
                if app().view.get() == PLAN_VIEW {
                    show_view(ORBIT_VIEW);
                }
                if app().view.get() != PLAN_VIEW {
                    fit_active();
                }
            }
            FIT | FIT_BUILDING => {
                if app().view.get() == PLAN_VIEW {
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
                if app().view.get() == PLAN_VIEW {
                    // Zoom changes only the transform. remember_zoom enables Undo Zoom.
                    remember_zoom();
                    let ratio = if cmd == ZOOM_IN { 1.2 } else { 1.0 / 1.2 };
                    app()
                        .zoom
                        .set((app().zoom.get() * ratio).clamp(0.002, 80.0));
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
                change_floor(app().level.get() + (if cmd == UP_FLOOR { 1 } else { (-1i32) }));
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
                    app().instance.get(),
                    (236u16 as u64) as *mut u16,
                    app().main.get(),
                    help_proc,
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
    if app().view.get() == PLAN_VIEW && (key == 17 || key == 16 || (key == 83 && !ctrl && !alt)) {
        if !repeat {
            pointer_modifiers();
        }
        if key != 83
            || app().tool.get() != SELECT_TOOL
            || app().drag.get() != 0
            || (repeat as i32) != 0
        {
            return;
        }
    }
    if app().chorded.get() {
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
    if app().view.get() == PLAN_VIEW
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
        if app().variant.get() == WALK_KEY_ADD || app().variant.get() == WALK_KEY_DELETE {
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
    if ((app().drag.get() == 1 && app().tool.get() != SELECT_TOOL)
        || (app().chain.get() as i32) != 0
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
                || ((app().typed.get()[0] as i32) != 0 && (key == 77 || key == 67))))
        || (((run_drawing() as i32) != 0 || (site_sketch() as i32) != 0)
            && !app().sketch.get().is_null()
            && !ctrl
            && !alt))
    {
        if (key == 9 || (key == 13 && (app().typed.get()[0]) == 0))
            && !ctrl
            && !alt
            && (wall_coordinates() as i32) != 0
        {
            return;
        }
        if key == 13 && (app().typed.get()[0] as i32) != 0 {
            typed_length();
        }
        if (key == 8 || key == 46) && (app().typed.get()[0] as i32) != 0 {
            app().pop_typed();
        }
        if key == 32 && (app().typed.get()[0]) == 0 && app().drag.get() == 0 {
            set_tool(SELECT_TOOL);
        }
        status();
        return;
    }
    if (app().drag.get() != 0
        && ((gesture_key(key, ctrl, alt) as i32) != 0 || (key >= 37 && key <= 40)))
    {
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
            if mapped != ADD_BREAK || !app().sel.get().is_null() {
                dispatch(mapped);
            }
        }
        return;
    }
    if (ctrl as i32) != 0 || (alt as i32) != 0 {
        return;
    }
    if app().view.get() != PLAN_VIEW {
        if key >= 37 && key <= 40 && !app().sel.get().is_null() {
            edit_command(key);
        } else if (key >= 37 && key <= 40) || key == 87 || key == 83 || key == 65 {
            move_camera(key);
        }
        return;
    }
    if key == 8 && !repeat && !app().sel.get().is_null() {
        dispatch(DELETE_ITEM);
        return;
    }
    if key == 82
        && (is(
            app().prefs.get(),
            c"hotkeyPreset".as_ptr().cast_mut(),
            c"classic".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        if !repeat && !rotate_placement(shift) && !app().sel.get().is_null() {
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
    thread_local! {static USED_ALT: Cell<bool> = const {Cell::new(false)};}
    let down: bool = (*m).message == 260u32 || (*m).message == 256u32;
    let key: i32 = (*m).wParam as i32;
    if ((*m).message == 261u32 || (*m).message == 257u32) && key == 18 {
        let stop: bool = USED_ALT.get() || app().drag.get() != 0;
        if app().drag.get() != 0 {
            pointer_modifiers();
        }
        USED_ALT.set(false);
        return stop;
    }
    if !down {
        return false;
    }
    let repeat: bool = (((*m).lParam & ((1 << 30) as i64)) != 0i64);
    if key == 18 {
        if !repeat {
            USED_ALT.set(app().drag.get() != 0);
            if USED_ALT.get() {
                pointer_modifiers();
            }
        }
        return USED_ALT.get();
    }
    if !keydown(18) || (alt_graph() as i32) != 0 {
        return false;
    }
    USED_ALT.set(true);
    if app().drag.get() != 0 && (gesture_key(key, keydown(17), true) as i32) != 0 {
        return true;
    }
    if (*m).hwnd != app().gl.get()
        && (*m).hwnd != app().canvas.get()
        && (*m).hwnd != app().main.get()
    {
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
    if !on_editor_thread() || editor_busy() || !desktop_available() {
        // DefWindowProc validates nested paints and releases raw input.
        return DefWindowProcW(h, msg, wp, lp);
    }
    'cases1: {
        match msg {
            255 => {
                // SAFETY: the WM_INPUT handle remains live until the default
                // window procedure runs at the end of this dispatch.
                unsafe { walk_input(h, lp) };
            }
            307 => {
                SetTextColor(wp as *mut c_void, ui_colors().text);
                SetBkColor(wp as *mut c_void, ui_colors().field);
                SetDCBrushColor(wp as *mut c_void, ui_colors().field);
                return GetStockObject(18) as i64;
            }
            20 => {
                return 1i64;
            }
            15 => {
                let _guard = EditorGuard::enter();
                let Some(paint) = PaintSession::begin(h, msg, wp) else {
                    return 0;
                };
                let mut viewport = tagRECT::default();
                if GetClientRect(h, &mut viewport) == 0 {
                    return 0;
                }
                let editor = app();
                let _width = TemporaryCell::new(&editor.width, viewport.right);
                let _height = TemporaryCell::new(&editor.height, viewport.bottom);
                if h == editor.gl.get() {
                    let active = editor.view.get();
                    let view = if editor.tiled.get() && active == PLAN_VIEW {
                        editor.tiled_view.get()
                    } else {
                        active
                    };
                    let _view = TemporaryCell::new(&editor.view, view);
                    paint_gl();
                } else if let Some(buffer) =
                    MemorySurface::compatible(paint.dc(), viewport.right, viewport.bottom)
                {
                    render_plan(buffer.dc());
                    position_measure();
                    BitBlt(
                        paint.dc(),
                        0,
                        0,
                        viewport.right,
                        viewport.bottom,
                        buffer.dc(),
                        0,
                        0,
                        13369376,
                    );
                }
                return 0;
            }
            32 => {
                if ((((lp as u64) & 65535u64) as u16) as i32) == 1 {
                    if h == app().gl.get() && (walker_locked() as i32) != 0 {
                        SystemCursor::hide();
                        return 1i64;
                    }
                    if h == app().canvas.get()
                        && app().tool.get() == SELECT_TOOL
                        && !app().sel.get().is_null()
                        && app().edit_mode.get() == 0
                    {
                        let mut at0: tagPOINT = tagPOINT::default();
                        if GetCursorPos(&raw mut at0) != 0 && ScreenToClient(h, &raw mut at0) != 0 {
                            let q = world(v(at0.x as f64, at0.y as f64));
                            if let Some(cursor) = selection_cursor(q) {
                                cursor.show();
                                return 1;
                            }
                        }
                    }
                    let gl = h == app().gl.get();
                    let tool = app().tool.get();
                    let variant = app().variant.get();
                    let cursor = if gl && solar_drag(app().mouse_nav.get()) {
                        if app().mouse_nav.get() == R_ROTATE {
                            SystemCursor::Horizontal
                        } else {
                            SystemCursor::Cross
                        }
                    } else if gl
                        && (section_tool() != 0
                            || app().click_nav.get() != 0
                            || camera_placement(tool)
                            || matches!(variant, WALL_REGION | MOLD_REPLACE))
                    {
                        if section_tool() == TEXT_TOOL {
                            SystemCursor::Text
                        } else {
                            SystemCursor::Cross
                        }
                    } else if tool == SELECT_TOOL
                        || (gl
                            && tool != PAINT_TOOL
                            && !(EL_OUTLET..=EL_ADD_LIGHT).contains(&variant))
                    {
                        SystemCursor::Arrow
                    } else {
                        SystemCursor::Cross
                    };
                    cursor.show();
                    return 1i64;
                }
            }
            513 | 514 | 512 | 519 | 520 | 516 | 517 | 515 | 522 => {
                if h == app().gl.get() && (walker_locked() as i32) != 0 && msg != 522u32 {
                    if msg == 516u32 {
                        walker_stop();
                    } else if msg == 513u32 {
                        device_3d(app().width.get() / 2, app().height.get() / 2, true);
                    }
                    return 0i64;
                }
                if (app().tiled.get() as i32) != 0
                    && (if h == app().gl.get() {
                        ((app().view.get() == PLAN_VIEW) as i32)
                    } else {
                        ((view_active() != 0) as i32)
                    }) != 0
                {
                    if msg == 512u32 || app().drag.get() != 0 {
                        return 0i64;
                    }
                    view_canvas(h);
                }
                if msg == 512u32
                    && (app().edit_mode.get() == POSITION_PASTE
                        || app().tool.get() == PAINT_TOOL
                        || (corner_tool() as i32) != 0
                        || (h == app().gl.get()
                            && !app().model_hover.get()
                            && (camera_placement(app().tool.get()) as i32) != 0))
                {
                    let mut track: tagTRACKMOUSEEVENT = tagTRACKMOUSEEVENT {
                        cbSize: (size_of::<tagTRACKMOUSEEVENT>() as u32),
                        dwFlags: 2u32,
                        hwndTrack: h,
                        dwHoverTime: 0u32,
                    };
                    TrackMouseEvent(&raw mut track);
                }
                if app().edit_mode.get() == 0 && (msg == 513u32 || msg == 515u32) {
                    if app().tool.get() == SELECT_TOOL {
                        remember_selection_action(msg == 515);
                    } else {
                        let variant = app().variant.get();
                        remember_action(if variant != 0 {
                            variant
                        } else {
                            app().tool.get()
                        });
                    }
                }
                process_pointer(msg, wp, lp);
                return 0i64;
            }
            675 => {
                if (app().corner_hover.get() as i32) != 0 && h == app().canvas.get() {
                    app().corner_hover.set(false);
                    redraw();
                }
                if app().edit_mode.get() == POSITION_PASTE && (app().paste.get().placed as i32) != 0
                {
                    {
                        let value = {
                            let value = false;
                            app().snap_active.set(value);
                            value
                        };
                        app().paste.update(|mut state| {
                            state.placed = value;
                            state
                        });
                    };
                    redraw();
                }
                if app().tool.get() == PAINT_TOOL {
                    clear_paint_hover();
                    redraw();
                    status();
                }
                if h == app().gl.get() && (app().model_hover.get() as i32) != 0 {
                    app().model_hover.set(false);
                    redraw();
                }
                return 0i64;
            }
            533 | 31 | 8 => {
                if h == app().gl.get() && section_capture_lost(h) {
                    if msg != 533 && GetCapture() == h {
                        ReleaseCapture();
                    }
                    redraw();
                }
                if h == app().gl.get() && (msg != 533u32 || (walker_locked() as i32) != 0) {
                    walker_stop();
                }
                if app().drag.get() != 0 {
                    abort_pointer();
                }
                if msg != 533u32 {
                    app().chorded.set(false);
                }
                return 0i64;
            }
            257 => {
                if h == app().gl.get()
                    && (walker_key(wp as i32, false, GetTickCount64()) as i32) != 0
                {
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
                if (((app().drag.get() == 1 && app().tool.get() != SELECT_TOOL)
                    || (app().chain.get() as i32) != 0
                    || (cad_length_entry() as i32) != 0
                    || (((run_drawing() as i32) != 0 || (site_sketch() as i32) != 0)
                        && !app().sketch.get().is_null()))
                    && !keydown(17)
                    && !keydown(18)
                    && wp >= 32u64
                    && wp < 127u64
                    && !strchr(c"0123456789.'\"/ -mcMC".as_ptr().cast_mut(), wp as i32).is_null()
                    && ((app().typed.get()[0] as i32) != 0
                        || strchr(c" mMcC".as_ptr().cast_mut(), wp as i32).is_null())
                    && app().push_typed(wp as i8))
                {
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
        SendMessageW(h, 48u32, app().font.get() as u64, 0i64);
    }
    return 1;
}

unsafe fn resize_desktop(h: *mut c_void, dpi: i32, suggested: *mut tagRECT) {
    let old_dpi: i32 = ui_dpi();
    if dpi < 96 || dpi > 768 {
        return;
    }
    let sync: bool = app().sync.get();
    app().sync.set(true);
    app().dpi.set(dpi);
    if dpi != old_dpi && !app().status.get().is_null() {
        let font: *mut c_void = desktop_font();
        if !font.is_null() {
            let previous: *mut c_void = app().font.get();
            app().font.set(font);
            if !previous.is_null() {
                EnumChildWindows(h, replace_font, previous as i64);
                DeleteObject(previous);
            }
        }
        let side: i32 = ui_px(30);
        SendMessageW(
            app().camera_bar.get(),
            (1024 + 31) as u32,
            0u64,
            ((((((((side as u64) & 65535u64) as u16) as u32)
                | (((((side as u64) & 65535u64) as u16) as u32) << 16)) as i32)
                as u32) as i64),
        );
        SendMessageW(
            app().render_bar.get(),
            (1024 + 31) as u32,
            0u64,
            ((((((((side as u64) & 65535u64) as u16) as u32)
                | (((((side as u64) & 65535u64) as u16) as u32) << 16)) as i32)
                as u32) as i64),
        );
        let ratio: f64 = (dpi as f64) / (old_dpi as f64);
        app()
            .zoom
            .set(clamp(app().zoom.get() * ratio, 0.002f64, 80.0f64));
        let editor = app();
        for entry in editor.zoom_entries() {
            let mut zoom = entry.get();
            zoom.scale = clamp(zoom.scale * ratio, 0.002, 80.0);
            entry.set(zoom);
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
    app().sync.set(sync);
    if !app().status.get().is_null() {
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
    app().dpi.set(window_dpi(app().main.get()));
    app().font.set(desktop_font());
    install_main_menu();
    tools_init();
    app().render_bar.set(toolbar(0, render_buttons));
    app().camera_bar.set(toolbar(0, camera_buttons));
    app().camera_title.set(child(
        wide_ptr!("STATIC"),
        (((512 | 12) | 128) | 16384) as u32,
        0,
    ));
    app().tab.set(child(
        wide_ptr!("SysTabControl32"),
        ((((0 | 32768) | 8192) | 1024) | 16384) as u32,
        TABS,
    ));
    app()
        .view_list
        .set(child(wide_ptr!("BUTTON"), 0u32, VIEW_TAB_PICKER));
    SetWindowTextW(app().view_list.get(), wide_ptr!("▾"));
    let tips: *mut c_void = CreateWindowExW(
        0u32,
        wide_ptr!("tooltips_class32"),
        null_mut::<u16>(),
        2147483648u32 | 1u32,
        2147483648u32 as i32,
        2147483648u32 as i32,
        2147483648u32 as i32,
        2147483648u32 as i32,
        app().main.get(),
        null_mut::<c_void>(),
        app().instance.get(),
        null_mut::<c_void>(),
    );
    control_tip(
        tips,
        app().main.get(),
        app().view_list.get(),
        wide_ptr!("Open views"),
    );
    views_init();
    dock_init();
    app()
        .canvas
        .set(child(wide_ptr!("ArchitectCanvas"), 33554432u32, 0));
    app()
        .gl
        .set(child(wide_ptr!("ArchitectCanvas"), 67108864u32, 0));
    ShowWindow(app().gl.get(), 0);
    app().status.set(child(
        wide_ptr!("msctls_statusbar32"),
        (((4 | 8) | 64) | 2048) as u32,
        0,
    ));
    attach_status();
    theme_update();
    arrange_windows();
    refresh();
    fit_plan();
    DragAcceptFiles(app().main.get(), 1);
    SetTimer(app().main.get(), 1u64, 60000u32, None);
}

unsafe fn save_position(h: *mut c_void) {
    let mut wp: tagWINDOWPLACEMENT = tagWINDOWPLACEMENT {
        length: (size_of::<tagWINDOWPLACEMENT>() as u32),
        ..Default::default()
    };
    if GetWindowPlacement(h, &raw mut wp) == 0 {
        return;
    }
    let r: tagRECT = wp.rcNormalPosition;
    let place: *mut Json = put(
        app().prefs.get(),
        c"mainWindow".as_ptr().cast_mut(),
        node(OBJECT),
    );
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
    if !on_editor_thread() {
        return DefWindowProcW(h, msg, wp, lp);
    }
    if !desktop_available() {
        return DefWindowProcW(h, msg, wp, lp);
    }
    if editor_busy() {
        match msg {
            // No document, selection, tool or layout changes while painting,
            // substituting a preview or calling a VR driver.
            5 | 7 | 16 | 28 | 43 | 78 | 273 | 275 | 279 | 287 | 529 | 530 | 736 | 32820 | 32848 => {
                return 0
            }
            563 => {
                DragFinish(wp as *mut c_void);
                return 0;
            }
            _ => {}
        }
    }
    'cases1: {
        match msg {
            1 => {
                app().main.set(h);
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
                let dpi: i32 = if !app().main.get().is_null() {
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
                    ..Default::default()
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
                if !app().canvas.get().is_null() {
                    SetFocus(if app().view.get() == PLAN_VIEW {
                        app().canvas.get()
                    } else {
                        app().gl.get()
                    });
                }
                return 0i64;
            }
            273 => {
                let cmd: i32 = ((wp & 65535u64) as u16) as i32;
                if app().sync.get() {
                    return 0i64;
                }
                if cmd >= SELECT_TOOL {
                    dispatch(cmd);
                    return 0i64;
                }
                break 'cases1;
            }
            43 => {
                if lp != 0 && (*(lp as *mut tagDRAWITEMSTRUCT)).hwndItem == app().tab.get() {
                    draw_view_tab(lp as *mut tagDRAWITEMSTRUCT);
                    return 1i64;
                }
            }
            78 => {
                let n: *mut tagNMHDR = lp as *mut tagNMHDR;
                if (view_tip(n) as i32) != 0 || (tools_notify(n) as i32) != 0 {
                    return 0i64;
                }
                if app().sync.get() {
                    return 0i64;
                }
                if (*n).code == (-551i32 as u32) {
                    if (*n).hwndFrom == app().tab.get() {
                        view_select(
                            SendMessageW(app().tab.get(), (4864 + 11) as u32, 0u64, 0i64) as i32,
                        );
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
                        app().status.get(),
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
                        app().status.get(),
                        wide_ptr!("Auto Save could not finish. Save a copy of the plan."),
                    );
                }
            }
            563 => {
                let files = wp as *mut c_void;
                let path = drawing_from_drop(files);
                DragFinish(files);
                if let Some(path) = path {
                    open_path(&path);
                } else {
                    SetWindowTextW(
                        app().status.get(),
                        wide_ptr!(
                            "Drop a .house, .plan, .json, .dxf, .dwg or .ifc drawing to open it."
                        ),
                    );
                }
                return 0i64;
            }
            16 => {
                if DESKTOP_PHASE.get() != Phase::Running {
                    return 0;
                }
                // Save prompts dispatch nested messages. A second WM_CLOSE
                // cannot dispose the windows while the first is still using them.
                DESKTOP_PHASE.set(Phase::Closing);
                if prepare_to_close_drawing() {
                    save_position(h);
                    recovery_close(true);
                    KillTimer(h, 1u64);
                    stop_navigation_input();
                    recording_finish();
                    tools_dispose();
                    dock_dispose();
                    views_dispose();
                    release_gl();
                    DestroyWindow(h);
                }
                DESKTOP_PHASE.set(Phase::Running);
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
    if !bind_editor_thread() || DESKTOP_PHASE.get() != Phase::New {
        return false;
    }
    DESKTOP_PHASE.set(Phase::Starting);
    if !init_desktop(instance, window_class, local, roaming) {
        DESKTOP_PHASE.set(Phase::Disposing);
        dispose_desktop();
        DESKTOP_PHASE.set(Phase::Closed);
        return false;
    }
    DESKTOP_PHASE.set(Phase::Running);
    true
}

unsafe fn init_desktop(
    instance: *mut c_void,
    window_class: *mut u16,
    local: *mut u16,
    roaming: *mut u16,
) -> bool {
    app().instance.set(instance);
    app().side.set(true);
    app().grid.set(true);
    app().ghost.set(true);
    app().view.set(PLAN_VIEW);
    app().tool.set(SELECT_TOOL);
    app().zoom.set(1.0f64);
    let mut init: tagINITCOMMONCONTROLSEX = tagINITCOMMONCONTROLSEX {
        dwSize: (size_of::<tagINITCOMMONCONTROLSEX>() as u32),
        dwICC: (255 | 256) as u32,
    };
    InitCommonControlsEx(&raw mut init);
    app().lib.set(embedded_library());
    app().roaming.as_array_of_cells()[0].set(0u16);
    if (!roaming.is_null()
        && wcslen(roaming) < (((size_of::<[u16; 640]>() / size_of::<u16>()) as i32) as usize))
    {
        wcscpy(app().roaming.as_ptr().cast::<u16>(), roaming);
    }
    recovery_init(local, roaming);
    preferences_init(local);
    if !initial_drawing() {
        return false;
    }
    let mut cls: tagWNDCLASSW = tagWNDCLASSW::default();
    cls.hInstance = instance;
    cls.hCursor = SystemCursor::Arrow.load();
    cls.lpszClassName = wide_ptr!("ArchitectCanvas");
    cls.style = (8 | 32) as u32;
    cls.lpfnWndProc = Some(canvas_proc);
    if RegisterClassW(&raw mut cls) == 0 {
        return false;
    }
    cls.lpszClassName = window_class;
    cls.lpfnWndProc = Some(main_proc);
    cls.style = 0u32;
    cls.hbrBackground = GetSysColorBrush(15);
    cls.hIcon = LoadIconW(null_mut::<c_void>(), (32512u16 as u64) as *mut u16);
    if RegisterClassW(&raw mut cls) == 0 {
        UnregisterClassW(wide_ptr!("ArchitectCanvas"), instance);
        return false;
    }
    true
}

#[no_mangle]
pub unsafe extern "C" fn desktop_start(path: *mut u16) {
    if path.is_null()
        || !on_editor_thread()
        || editor_busy()
        || DESKTOP_PHASE.get() != Phase::Running
    {
        return;
    }
    let path = DrawingPath::from_native(path).unwrap_or_default();
    if !open_path(&path)
        && is(
            app().prefs.get(),
            c"startup".as_ptr().cast_mut(),
            c"last".as_ptr().cast_mut(),
        )
    {
        if let Some(last) = recent_drawing(0) {
            if !last.matches(&path) && last.exists() {
                open_path(&last);
            }
        }
    }
    recovery_dialog(true);
}

#[no_mangle]
pub unsafe extern "C" fn desktop_requests() {
    if !on_editor_thread() || editor_busy() || DESKTOP_PHASE.get() != Phase::Running {
        return;
    }
    while IsWindowEnabled(app().main.get()) != 0 && GetCapture().is_null() {
        let Some(path) = take_drawing() else {
            break;
        };
        if !path.matches(&DrawingPath::current(&app())) {
            open_path(&path);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn desktop_input(m: *mut tagMSG) -> bool {
    if m.is_null() || !on_editor_thread() || editor_busy() || DESKTOP_PHASE.get() != Phase::Running
    {
        return false;
    }
    let sun: *mut c_void = (if (study_running() as i32) != 0 {
        GetDlgItem(app().main.get(), SUN_STUDY)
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
    if !app().tab.get().is_null()
        && (*m).message == 256u32
        && (*m).wParam == 27u64
        && GetCapture() == app().tab.get()
    {
        SendMessageW(app().tab.get(), 31u32, 0u64, 0i64);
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
    if (*m).message == 256u32 && (*m).hwnd != app().canvas.get() && (*m).hwnd != app().gl.get() {
        if (*m).wParam == 27u64 {
            SetFocus(if app().view.get() == PLAN_VIEW {
                app().canvas.get()
            } else {
                app().gl.get()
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
    if !on_editor_thread() || editor_busy() || DESKTOP_PHASE.get() != Phase::Running {
        return;
    }
    DESKTOP_PHASE.set(Phase::Disposing);
    dispose_desktop();
    DESKTOP_PHASE.set(Phase::Closed);
}

unsafe fn dispose_desktop() {
    // The same path handles partial startup and normal shutdown. Join the
    // preview worker and stop the viewer before freeing graphics or catalog data.
    stop_navigation_input();
    preview_stop();
    vr_stop();
    release_gl();
    clear_walk_world();
    clear_drawing_requests();
    release_editor_faces();
    render_reset();
    dispose_plots();
    clear_plant_models();
    reset_plant_search();
    clear_room_references();
    clear_plan_pictures();
    release_doc(app().doc.as_ptr());
    reset_variant();
    reset_tool_history();
    clear_camera();
    drop(app().prefs.take());
    theme_dispose();
    drop(app().templates.take());
    drop(app().catalog.take());
    drop(app().lib.take().data);
    drop(app().preview_member.take());
    clear_clipboard();
    unsafe {
        discard_walk_draft();
    }
    drop(app().cad_points.take());
    let font = app().font.take();
    if !font.is_null() {
        DeleteObject(font);
    }
}
