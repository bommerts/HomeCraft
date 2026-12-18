use crate::*;
#[no_mangle]
pub unsafe extern "C" fn copy_text(owner: *mut c_void, s: *mut i8) -> bool {
    let n: i32 = MultiByteToWideChar(65001u32, 8u32, s, -1i32, null_mut::<u16>(), 0);
    if n <= 0 || n > 16 * 1024 * 1024 {
        return false;
    }
    let mem: *mut c_void = GlobalAlloc(2u32, (size_of::<u16>() * (n as usize)));
    if mem.is_null() {
        return false;
    }
    let ptr: *mut u16 = GlobalLock(mem) as *mut u16;
    if ptr.is_null() {
        GlobalFree(mem);
        return false;
    }
    wide(ptr, n, s);
    GlobalUnlock(mem);
    return native_clipboard(owner, 13u32, mem);
}

static mut light_ui: InterfacePalette = unsafe {
    InterfacePalette {
        chrome: (((((((15790320 >> 16) & 255) as u8) as i32)
            | ((((((15790320 >> 8) & 255) as u8) as u16) as i32) << 8)) as u32)
            | ((((15790320 & 255) as u8) as u32) << 16)),
        raised: (((((((16777215 >> 16) & 255) as u8) as i32)
            | ((((((16777215 >> 8) & 255) as u8) as u16) as i32) << 8)) as u32)
            | ((((16777215 & 255) as u8) as u32) << 16)),
        border: (((((((13158600 >> 16) & 255) as u8) as i32)
            | ((((((13158600 >> 8) & 255) as u8) as u16) as i32) << 8)) as u32)
            | ((((13158600 & 255) as u8) as u32) << 16)),
        text: (((((((1710618 >> 16) & 255) as u8) as i32)
            | ((((((1710618 >> 8) & 255) as u8) as u16) as i32) << 8)) as u32)
            | ((((1710618 & 255) as u8) as u32) << 16)),
        muted: (((((((7039851 >> 16) & 255) as u8) as i32)
            | ((((((7039851 >> 8) & 255) as u8) as u16) as i32) << 8)) as u32)
            | ((((7039851 & 255) as u8) as u32) << 16)),
        hover: (((((((15069691 >> 16) & 255) as u8) as i32)
            | ((((((15069691 >> 8) & 255) as u8) as u16) as i32) << 8)) as u32)
            | ((((15069691 & 255) as u8) as u32) << 16)),
        pressed: (((((((13427959 >> 16) & 255) as u8) as i32)
            | ((((((13427959 >> 8) & 255) as u8) as u16) as i32) << 8)) as u32)
            | ((((13427959 & 255) as u8) as u32) << 16)),
        accent: (((((((681215 >> 16) & 255) as u8) as i32)
            | ((((((681215 >> 8) & 255) as u8) as u16) as i32) << 8)) as u32)
            | ((((681215 & 255) as u8) as u32) << 16)),
        active: (((((((16777215 >> 16) & 255) as u8) as i32)
            | ((((((16777215 >> 8) & 255) as u8) as u16) as i32) << 8)) as u32)
            | ((((16777215 & 255) as u8) as u32) << 16)),
        inactive: (((((((14803425 >> 16) & 255) as u8) as i32)
            | ((((((14803425 >> 8) & 255) as u8) as u16) as i32) << 8))
            as u32)
            | ((((14803425 & 255) as u8) as u32) << 16)),
        field: (((((((16777215 >> 16) & 255) as u8) as i32)
            | ((((((16777215 >> 8) & 255) as u8) as u16) as i32) << 8)) as u32)
            | ((((16777215 & 255) as u8) as u32) << 16)),
        menu: (((((((16382457 >> 16) & 255) as u8) as i32)
            | ((((((16382457 >> 8) & 255) as u8) as u16) as i32) << 8)) as u32)
            | ((((16382457 & 255) as u8) as u32) << 16)),
        dark: false,
    }
};
static mut dark_ui: InterfacePalette = unsafe {
    InterfacePalette {
        chrome: (((((((2829099 >> 16) & 255) as u8) as i32)
            | ((((((2829099 >> 8) & 255) as u8) as u16) as i32) << 8)) as u32)
            | ((((2829099 & 255) as u8) as u32) << 16)),
        raised: (((((((3355443 >> 16) & 255) as u8) as i32)
            | ((((((3355443 >> 8) & 255) as u8) as u16) as i32) << 8)) as u32)
            | ((((3355443 & 255) as u8) as u32) << 16)),
        border: (((((((4144959 >> 16) & 255) as u8) as i32)
            | ((((((4144959 >> 8) & 255) as u8) as u16) as i32) << 8)) as u32)
            | ((((4144959 & 255) as u8) as u32) << 16)),
        text: (((((((15132390 >> 16) & 255) as u8) as i32)
            | ((((((15132390 >> 8) & 255) as u8) as u16) as i32) << 8)) as u32)
            | ((((15132390 & 255) as u8) as u32) << 16)),
        muted: (((((((10526880 >> 16) & 255) as u8) as i32)
            | ((((((10526880 >> 8) & 255) as u8) as u16) as i32) << 8)) as u32)
            | ((((10526880 & 255) as u8) as u32) << 16)),
        hover: (((((((3820122 >> 16) & 255) as u8) as i32)
            | ((((((3820122 >> 8) & 255) as u8) as u16) as i32) << 8)) as u32)
            | ((((3820122 & 255) as u8) as u32) << 16)),
        pressed: (((((((3100527 >> 16) & 255) as u8) as i32)
            | ((((((3100527 >> 8) & 255) as u8) as u16) as i32) << 8)) as u32)
            | ((((3100527 & 255) as u8) as u32) << 16)),
        accent: (((((((5020671 >> 16) & 255) as u8) as i32)
            | ((((((5020671 >> 8) & 255) as u8) as u16) as i32) << 8)) as u32)
            | ((((5020671 & 255) as u8) as u32) << 16)),
        active: (((((((1973790 >> 16) & 255) as u8) as i32)
            | ((((((1973790 >> 8) & 255) as u8) as u16) as i32) << 8)) as u32)
            | ((((1973790 & 255) as u8) as u32) << 16)),
        inactive: (((((((2829099 >> 16) & 255) as u8) as i32)
            | ((((((2829099 >> 8) & 255) as u8) as u16) as i32) << 8)) as u32)
            | ((((2829099 & 255) as u8) as u32) << 16)),
        field: (((((((2500134 >> 16) & 255) as u8) as i32)
            | ((((((2500134 >> 8) & 255) as u8) as u16) as i32) << 8)) as u32)
            | ((((2500134 & 255) as u8) as u32) << 16)),
        menu: (((((((2829099 >> 16) & 255) as u8) as i32)
            | ((((((2829099 >> 8) & 255) as u8) as u16) as i32) << 8)) as u32)
            | ((((2829099 & 255) as u8) as u32) << 16)),
        dark: true,
    }
};
#[no_mangle]
pub static mut ui_palette: InterfacePalette = unsafe { zeroed::<InterfacePalette>() };
static mut session: *mut Json = unsafe { null_mut::<Json>() };
static mut high_contrast: bool = unsafe { false };
#[no_mangle]
pub unsafe extern "C" fn dark_theme(mode: *mut i8, system_dark: bool) -> bool {
    return strcmp(mode, c"dark".as_ptr().cast_mut()) == 0
        || (!(strcmp(mode, c"light".as_ptr().cast_mut()) == 0) && (system_dark as i32) != 0);
}

unsafe fn linear_byte(value: u8) -> f64 {
    let c: f64 = ((value as i32) as f64) / 255.0f64;
    return if c <= 0.03928f64 {
        (c / 12.92f64)
    } else {
        pow((c + 0.055f64) / 1.055f64, 2.4f64)
    };
}

unsafe fn color_field(o: *mut Json, key: *mut i8, fallback: u32) -> u32 {
    let value: u32 = color(text(o, key), fallback);
    return (((((((value >> 16) & 255u32) as u8) as i32)
        | ((((((value >> 8) & 255u32) as u8) as u16) as i32) << 8)) as u32)
        | ((((value & 255u32) as u8) as u32) << 16));
}

#[no_mangle]
pub unsafe extern "C" fn blend_color(a: u32, b: u32, opacity: f64) -> u32 {
    let u: f64 = clamp(opacity, 0.0f64, 1.0f64);
    return (((((round(
        (((((a as u64) & 255u64) as u8) as i32) as f64) * (1.0f64 - u)
            + (((((b as u64) & 255u64) as u8) as i32) as f64) * u,
    ) as u8) as i32)
        | ((((round(
            ((((((((a as u16) as i32) >> 8) as u64) & 255u64) as u8) as i32) as f64) * (1.0f64 - u)
                + ((((((((b as u16) as i32) >> 8) as u64) & 255u64) as u8) as i32) as f64) * u,
        ) as u8) as u16) as i32)
            << 8)) as u32)
        | (((round(
            ((((((a >> 16) as u64) & 255u64) as u8) as i32) as f64) * (1.0f64 - u)
                + ((((((b >> 16) as u64) & 255u64) as u8) as i32) as f64) * u,
        ) as u8) as u32)
            << 16));
}

#[no_mangle]
pub unsafe extern "C" fn grayscale(c: u32) -> u32 {
    if c == 4294967295u32 {
        return c;
    }
    let y: i32 = round(
        0.299f64 * (((((c as u64) & 255u64) as u8) as i32) as f64)
            + 0.587f64 * ((((((((c as u16) as i32) >> 8) as u64) & 255u64) as u8) as i32) as f64)
            + 0.114f64 * ((((((c >> 16) as u64) & 255u64) as u8) as i32) as f64),
    ) as i32;
    return (((((y as u8) as i32) | ((((y as u8) as u16) as i32) << 8)) as u32)
        | (((y as u8) as u32) << 16));
}

#[no_mangle]
pub unsafe extern "C" fn plan_ink(base: u32, p: *mut PlanPalette) -> u32 {
    if !(*p).dark || base == 4294967295u32 {
        return base;
    }
    let r: f64 = (((((base as u64) & 255u64) as u8) as i32) as f64) / 255.0f64;
    let g: f64 =
        ((((((((base as u16) as i32) >> 8) as u64) & 255u64) as u8) as i32) as f64) / 255.0f64;
    let b: f64 = ((((((base >> 16) as u64) & 255u64) as u8) as i32) as f64) / 255.0f64;
    let hi: f64 = fmax(r, fmax(g, b));
    let lo: f64 = fmin(r, fmin(g, b));
    let l: f64 = (hi + lo) / 2.0f64;
    let s: f64 = if hi == lo {
        0.0f64
    } else {
        ((hi - lo) / (1.0f64 - fabs(2.0f64 * l - 1.0f64)))
    };
    if s < 0.22f64 && l > 0.97f64 {
        return (*p).background;
    }
    let target: f64 = if s < 0.22f64 {
        (1.0f64 - 0.92f64 * l)
    } else {
        (if l < 0.5f64 {
            fmin(0.78f64, 1.0f64 - 0.85f64 * l)
        } else {
            fmax(0.55f64, l)
        })
    };
    let scale: f64 = if hi == lo {
        0.0f64
    } else {
        ((s * (1.0f64 - fabs(2.0f64 * target - 1.0f64))) / (hi - lo))
    };
    return (((((round(255.0f64 * (target + (r - l) * scale)) as u8) as i32)
        | ((((round(255.0f64 * (target + (g - l) * scale)) as u8) as u16) as i32) << 8))
        as u32)
        | (((round(255.0f64 * (target + (b - l) * scale)) as u8) as u32) << 16));
}

#[no_mangle]
pub unsafe extern "C" fn drawing_colors(prefs: *mut Json) -> PlanPalette {
    let o: *mut Json = get(prefs, c"viewColors".as_ptr().cast_mut());
    let bg: u32 = color_field(o, c"planBackground".as_ptr().cast_mut(), 16777215u32);
    let luminance: f64 = 0.2126f64 * linear_byte(((bg as u64) & 255u64) as u8)
        + 0.7152f64 * linear_byte((((((bg as u16) as i32) >> 8) as u64) & 255u64) as u8)
        + 0.0722f64 * linear_byte((((bg >> 16) as u64) & 255u64) as u8);
    let p: PlanPalette = PlanPalette {
        background: bg,
        line: blend_color(
            bg,
            color_field(o, c"selectionLine".as_ptr().cast_mut(), 681215u32),
            number(o, c"selectionLineOpacity".as_ptr().cast_mut(), 100.0f64) / 100.0f64,
        ),
        fill: color_field(o, c"selectionFill".as_ptr().cast_mut(), 681215u32),
        handle: color_field(o, c"handleFill".as_ptr().cast_mut(), 16777215u32),
        secondary: color_field(o, c"secondaryHandleFill".as_ptr().cast_mut(), 45136u32),
        selected_edge: color_field(
            o,
            c"selectedEdgeHandleFill".as_ptr().cast_mut(),
            16747520u32,
        ),
        grid: color_field(o, c"referenceGrid".as_ptr().cast_mut(), 15132390u32),
        grid_major: color_field(o, c"referenceGridMajor".as_ptr().cast_mut(), 13684944u32),
        snap: color_field(o, c"snap".as_ptr().cast_mut(), 16711935u32),
        extension: color_field(o, c"extension".as_ptr().cast_mut(), 1997055u32),
        crosshair: color_field(o, c"crosshair".as_ptr().cast_mut(), 3963135u32),
        reference: color_field(o, c"reference".as_ptr().cast_mut(), 14700624u32),
        dark: luminance < 0.18f64,
        handle_size: clamp(
            round(number(prefs, c"handleSize".as_ptr().cast_mut(), 4.0f64)),
            1.0f64,
            12.0f64,
        ) as i32,
        fill_alpha: clamp(
            number(o, c"selectionFillOpacity".as_ptr().cast_mut(), 12.0f64) / 100.0f64,
            0.0f64,
            1.0f64,
        ),
    };
    return p;
}

#[no_mangle]
pub unsafe extern "C" fn drawing_preset(prefs: *mut Json, dark: bool) {
    unset(prefs, c"viewColors".as_ptr().cast_mut());
    if dark {
        let o: *mut Json = put(prefs, c"viewColors".as_ptr().cast_mut(), node(OBJECT));
        setstr(
            o,
            c"planBackground".as_ptr().cast_mut(),
            c"#1e1e1e".as_ptr().cast_mut(),
        );
        setstr(
            o,
            c"referenceGrid".as_ptr().cast_mut(),
            c"#2c2c2c".as_ptr().cast_mut(),
        );
        setstr(
            o,
            c"referenceGridMajor".as_ptr().cast_mut(),
            c"#3a3a3a".as_ptr().cast_mut(),
        );
        setstr(
            o,
            c"handleFill".as_ptr().cast_mut(),
            c"#1e1e1e".as_ptr().cast_mut(),
        );
        setstr(
            o,
            c"selectionLine".as_ptr().cast_mut(),
            c"#4c9bff".as_ptr().cast_mut(),
        );
        setstr(
            o,
            c"selectionFill".as_ptr().cast_mut(),
            c"#4c9bff".as_ptr().cast_mut(),
        );
        setstr(
            o,
            c"crosshair".as_ptr().cast_mut(),
            c"#5a8cff".as_ptr().cast_mut(),
        );
        setnum(o, c"selectionFillOpacity".as_ptr().cast_mut(), 18.0f64);
    }
}

#[no_mangle]
pub unsafe extern "C" fn marquee_match(r: Bounds, mut b: Bounds, mode: *mut i8) -> bool {
    if !r.valid || !b.valid {
        return false;
    }
    if strcmp(mode, c"intersected".as_ptr().cast_mut()) == 0 {
        return b.hi.x >= r.lo.x && b.lo.x <= r.hi.x && b.hi.y >= r.lo.y && b.lo.y <= r.hi.y;
    }
    if strcmp(mode, c"center".as_ptr().cast_mut()) == 0 {
        b.lo = {
            let value = mul(add(b.lo, b.hi), 0.5f64);
            b.hi = value;
            value
        };
    }
    return b.lo.x >= r.lo.x && b.lo.y >= r.lo.y && b.hi.x <= r.hi.x && b.hi.y <= r.hi.y;
}

#[no_mangle]
pub unsafe extern "C" fn handle_radius() -> i32 {
    return clamp(
        round(number(app.prefs, c"handleSize".as_ptr().cast_mut(), 4.0f64)),
        1.0f64,
        12.0f64,
    ) as i32;
}

#[no_mangle]
pub unsafe extern "C" fn theme_fill(dc: *mut c_void, r: *mut tagRECT, color0: u32) {
    let old: u32 = SetDCBrushColor(dc, color0);
    FillRect(dc, r, GetStockObject(18));
    SetDCBrushColor(dc, old);
}

unsafe fn same_control(h: *mut c_void, name: *mut u16) -> bool {
    let mut cls: [u16; 64] = [0; 64];
    return (GetClassNameW(
        h,
        &raw mut cls as *mut u16,
        ((size_of::<[u16; 64]>() / size_of::<u16>()) as i32),
    ) != 0
        && _wcsicmp(&raw mut cls as *mut u16, name) == 0);
}

unsafe extern "C" fn bar_background(
    h: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    id0: u64,
    user: u64,
) -> i64 {
    id0;
    user;
    if msg == 20u32 && (ui_palette.dark as i32) != 0 {
        let mut r: tagRECT = zeroed::<tagRECT>();
        GetClientRect(h, &raw mut r);
        theme_fill(wp as *mut c_void, &raw mut r, ui_palette.chrome);
        return 1i64;
    }
    return DefSubclassProc(h, msg, wp, lp);
}

/* Read-only labels may be clipped. Names used for paths, keys or editing
must keep the all-or-nothing behavior of wide(). */

#[no_mangle]
pub unsafe extern "C" fn wide_label(out: *mut u16, size: i32, s: *mut i8) {
    if size < 1 || MultiByteToWideChar(65001u32, 0u32, s, -1i32, out, size) != 0 {
        return;
    }
    let mut bytes: i32 = 0;
    let mut left: i32 = size - 2;
    'cycle1: while left > 0 && (*s.offset(bytes as isize) as i32) != 0 {
        let lead: u8 = *s.offset(bytes as isize) as u8;
        let mut n: i32 = (if ((lead as i32) < 192) {
            1
        } else {
            (if ((lead as i32) < 224) {
                2
            } else {
                (if ((lead as i32) < 240) { 3 } else { 4 })
            })
        });
        let used: i32 = if n == 4 { 2 } else { 1 };
        if left < used {
            break 'cycle1;
        }
        {
            let mut j: i32 = 1;
            while j < n {
                if ((*s.offset((bytes + j) as isize) as i32) & 192) != 128 {
                    n = j;
                }
                j += 1;
            }
        }
        bytes += n;
        left -= used;
    }
    let mut k: i32 = if bytes != 0 {
        MultiByteToWideChar(65001u32, 0u32, s, bytes, out, size - 2)
    } else {
        0
    };
    if size > 1 {
        (*out.offset({
            let place = &raw mut k;
            let old = *place;
            *place += 1;
            old
        } as isize)) = 8230u16;
    }
    (*out.offset(k as isize)) = 0u16;
}

#[no_mangle]
pub unsafe extern "C" fn control_tip(
    tips: *mut c_void,
    parent: *mut c_void,
    h: *mut c_void,
    label: *mut u16,
) {
    if tips.is_null() || h.is_null() {
        return;
    }
    let mut t: tagTOOLINFOW = tagTOOLINFOW {
        cbSize: (size_of::<tagTOOLINFOW>() as u32),
        uFlags: (1 | 16) as u32,
        hwnd: parent,
        uId: h as u64,
        lpszText: label,
        ..zeroed()
    };
    SendMessageW(tips, (1024 + 50) as u32, 0u64, &raw mut t as i64);
}

#[no_mangle]
pub unsafe extern "C" fn theme_control(h: *mut c_void) {
    if h.is_null() {
        return;
    }
    let key: *mut u16 = (if (ui_palette.dark as i32) != 0 {
        wide_ptr!("DarkMode_Explorer")
    } else {
        null_mut::<u16>()
    });
    if same_control(h, wide_ptr!("SysTreeView32")) {
        SetWindowTheme(
            h,
            if !key.is_null() {
                key
            } else {
                wide_ptr!("Explorer")
            },
            null_mut::<u16>(),
        );
        (SendMessageW(h, (4352 + 29) as u32, 0u64, ui_palette.field as i64) as u32);
        (SendMessageW(h, (4352 + 30) as u32, 0u64, ui_palette.text as i64) as u32);
        (SendMessageW(h, (4352 + 40) as u32, 0u64, ui_palette.muted as i64) as u32);
    } else if same_control(h, wide_ptr!("SysListView32")) {
        SetWindowTheme(
            h,
            if !key.is_null() {
                key
            } else {
                wide_ptr!("Explorer")
            },
            null_mut::<u16>(),
        );
        (SendMessageW(h, (4096 + 1) as u32, 0u64, ui_palette.field as i64) as i32);
        (SendMessageW(h, (4096 + 38) as u32, 0u64, ui_palette.field as i64) as i32);
        (SendMessageW(h, (4096 + 36) as u32, 0u64, ui_palette.text as i64) as i32);
        let header: *mut c_void = SendMessageW(h, (4096 + 31) as u32, 0u64, 0i64) as *mut c_void;
        if !header.is_null() {
            SetWindowTheme(header, key, null_mut::<u16>());
        }
    } else if same_control(h, wide_ptr!("ToolbarWindow32")) {
        SetWindowTheme(h, key, null_mut::<u16>());
        SetWindowSubclass(h, bar_background as *mut c_void, 30u64, 0u64);
        let tip: *mut c_void = SendMessageW(h, (1024 + 35) as u32, 0u64, 0i64) as *mut c_void;
        if !tip.is_null() {
            SetWindowTheme(tip, key, null_mut::<u16>());
        }
    } else if same_control(h, wide_ptr!("msctls_statusbar32")) {
        SetWindowTheme(h, key, null_mut::<u16>());
    } else if same_control(h, wide_ptr!("SysTabControl32")) {
        let mut style: i64 = GetWindowLongPtrW(h, -16i32);
        if (ui_palette.dark as i32) != 0 || h == app.tab {
            style |= 8192i64;
        } else {
            style &= !8192i64;
        }
        SetWindowLongPtrW(h, -16i32, style);
        SetWindowTheme(h, key, null_mut::<u16>());
    } else if (same_control(h, wide_ptr!("Edit")) as i32) != 0
        || (same_control(h, wide_ptr!("ListBox")) as i32) != 0
        || (same_control(h, wide_ptr!("Button")) as i32) != 0
        || (same_control(h, wide_ptr!("ComboBox")) as i32) != 0
    {
        SetWindowTheme(h, key, null_mut::<u16>());
    }
}

unsafe extern "C" fn include_control(h: *mut c_void, arg: i64) -> i32 {
    arg;
    theme_control(h);
    return 1;
}

unsafe extern "C" fn palette_proc(
    h: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    sid: u64,
    arg: u64,
) -> i64 {
    sid;
    arg;
    if msg == 26u32 || msg == 21u32 {
        if h == app.main {
            theme_update();
        }
    }
    if (high_contrast as i32) != 0 || !ui_palette.dark {
        return DefSubclassProc(h, msg, wp, lp);
    }
    if msg == 312u32 || msg == 310u32 || msg == 309u32 || msg == 307u32 || msg == 308u32 {
        let dc: *mut c_void = wp as *mut c_void;
        let field: bool = msg == 307u32
            || msg == 308u32
            || (msg == 312u32 && (same_control(lp as *mut c_void, wide_ptr!("Edit")) as i32) != 0);
        let bg: u32 = if (field as i32) != 0 {
            ui_palette.field
        } else {
            ui_palette.chrome
        };
        SetTextColor(
            dc,
            if lp != 0 && IsWindowEnabled(lp as *mut c_void) == 0 {
                ui_palette.muted
            } else {
                ui_palette.text
            },
        );
        SetBkColor(dc, bg);
        SetDCBrushColor(dc, bg);
        return GetStockObject(18) as i64;
    }
    if msg == 20u32 {
        let mut r: tagRECT = zeroed::<tagRECT>();
        GetClientRect(h, &raw mut r);
        theme_fill(wp as *mut c_void, &raw mut r, ui_palette.chrome);
        return 1i64;
    }
    if msg == 78u32 {
        let n: *mut tagNMHDR = lp as *mut tagNMHDR;
        if !n.is_null()
            && (*n).code == (-12i32 as u32)
            && (same_control((*n).hwndFrom, wide_ptr!("ToolbarWindow32")) as i32) != 0
        {
            let tb: *mut _NMTBCUSTOMDRAW = lp as *mut _NMTBCUSTOMDRAW;
            if (*tb).nmcd.dwDrawStage == 1u32 {
                return 32i64;
            }
            if (*tb).nmcd.dwDrawStage == ((65536 | 1) as u32) {
                (*tb).clrText = ui_palette.text;
                (*tb).clrTextHighlight = ui_palette.text;
                (*tb).clrBtnHighlight = ui_palette.hover;
                (*tb).clrBtnFace = ui_palette.chrome;
                (*tb).clrHighlightHotTrack = ui_palette.hover;
                return (8388608 | 131072) as i64;
            }
        }
    }
    if msg == 43u32 && lp != 0 {
        let d: *mut tagDRAWITEMSTRUCT = lp as *mut tagDRAWITEMSTRUCT;
        if (*d).CtlType == 101u32 && (*d).hwndItem != app.tab {
            let on: bool = ((*d).itemState & 1u32) != 0;
            let mut title: [u16; 256] = [
                0u16, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0,
            ];
            let mut item: tagTCITEMW = tagTCITEMW {
                mask: 1u32,
                pszText: &raw mut title as *mut u16,
                cchTextMax: ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
                ..zeroed()
            };
            SendMessageW(
                (*d).hwndItem,
                (4864 + 60) as u32,
                (*d).itemID as u64,
                &raw mut item as i64,
            );
            let mut r: tagRECT = (*d).rcItem;
            theme_fill(
                (*d).hDC,
                &raw mut r,
                if (on as i32) != 0 {
                    ui_palette.active
                } else {
                    ui_palette.inactive
                },
            );
            let depth: i32 = SaveDC((*d).hDC);
            SetBkMode((*d).hDC, 1);
            SetTextColor((*d).hDC, ui_palette.text);
            DrawTextW(
                (*d).hDC,
                &raw mut title as *mut u16,
                -1i32,
                &raw mut r,
                ((((1 | 4) | 32) | 32768) | 2048) as u32,
            );
            if on {
                r.bottom = r.top + 2;
                theme_fill((*d).hDC, &raw mut r, ui_palette.accent);
            }
            RestoreDC((*d).hDC, depth);
            return 1i64;
        }
    }
    return DefSubclassProc(h, msg, wp, lp);
}

#[no_mangle]
pub unsafe extern "C" fn theme_apply(h: *mut c_void) {
    if h.is_null() {
        return;
    }
    let mut dark: i32 = ui_palette.dark as i32;
    DwmSetWindowAttribute(
        h,
        20u32,
        &raw mut dark as *mut c_void,
        (size_of::<i32>() as u32),
    );
    SetWindowSubclass(h, palette_proc as *mut c_void, 30u64, 0u64);
    EnumChildWindows(h, include_control as *mut c_void, 0i64);
    RedrawWindow(
        h,
        null_mut::<tagRECT>(),
        null_mut::<c_void>(),
        (((1 | 4) | 128) | 1024) as u32,
    );
}

#[no_mangle]
pub unsafe extern "C" fn theme_update() {
    let mut light: u32 = 1u32;
    let mut n: u32 = (size_of::<u32>() as u32);
    RegGetValueW(
        ((2147483649u32 as i32) as u64) as *mut c_void,
        wide_ptr!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
        wide_ptr!("AppsUseLightTheme"),
        16u32,
        null_mut::<u32>(),
        &raw mut light as *mut c_void,
        &raw mut n,
    );
    let mut contrast: tagHIGHCONTRASTW = tagHIGHCONTRASTW {
        cbSize: (size_of::<tagHIGHCONTRASTW>() as u32),
        ..zeroed()
    };
    high_contrast = (SystemParametersInfoW(
        66u32,
        (size_of::<tagHIGHCONTRASTW>() as u32),
        &raw mut contrast as *mut c_void,
        0u32,
    ) != 0
        && (contrast.dwFlags & 1u32) != 0);
    ui_palette = if !high_contrast
        && (dark_theme(
            text(app.prefs, c"interfaceTheme".as_ptr().cast_mut()),
            light == 0u32,
        ) as i32)
            != 0
    {
        dark_ui
    } else {
        light_ui
    };
    if high_contrast {
        ui_palette.field = GetSysColor(5);
        ui_palette.text = GetSysColor(8);
        ui_palette.chrome = GetSysColor(15);
        ui_palette.muted = GetSysColor(17);
    }
    theme_apply(app.main);
}

#[no_mangle]
pub unsafe extern "C" fn sash_default(
    h: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    width: bool,
) -> i64 {
    if msg == 32u32 {
        SetCursor(LoadCursorW(
            null_mut::<c_void>(),
            if (width as i32) != 0 {
                ((32644u16 as u64) as *mut u16)
            } else {
                ((32645u16 as u64) as *mut u16)
            },
        ));
        return 1i64;
    }
    if msg == 15u32 {
        let mut ps: tagPAINTSTRUCT = zeroed::<tagPAINTSTRUCT>();
        let dc: *mut c_void = BeginPaint(h, &raw mut ps);
        theme_fill(dc, &raw mut ps.rcPaint, ui_palette.border);
        EndPaint(h, &raw mut ps);
        return 0i64;
    }
    return DefSubclassProc(h, msg, wp, lp);
}

// Keep the last position and page of each distinct dialog. Limit retained
// entries, including dialogs whose title comes from a plan or a catalog.

#[no_mangle]
pub unsafe extern "C" fn dialog_details(title: *mut u16, create: bool) -> *mut Json {
    if title.is_null() || (*title) == 0 {
        return null_mut::<Json>();
    }
    let mut root: *mut Json = null_mut::<Json>();
    if (is(
        app.prefs,
        c"dialogMemory".as_ptr().cast_mut(),
        c"session".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(
            app.prefs,
            c"dialogMemory".as_ptr().cast_mut(),
            c"never".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        if session.is_null() && (create as i32) != 0 {
            session = node(OBJECT);
        }
        root = session;
    } else {
        root = if (create as i32) != 0 {
            ensure(app.prefs, c"dialogPositions".as_ptr().cast_mut(), OBJECT)
        } else {
            get(app.prefs, c"dialogPositions".as_ptr().cast_mut())
        };
    }
    if root.is_null() || (*root).kind != OBJECT {
        return null_mut::<Json>();
    }
    let mut hash: u64 = 14695981039346656037u64;
    {
        let mut i: i32 = 0;
        while (*title.offset(i as isize)) != 0 {
            hash = (hash ^ (*title.offset(i as isize) as u64)) * 1099511628211u64;
            i += 1;
        }
    }
    let mut key: [i8; 32] = [0; 32];
    snprintf(
        &raw mut key as *mut i8,
        size_of::<[i8; 32]>(),
        c"%016llx".as_ptr().cast_mut(),
        hash,
    );
    if create {
        if get(root, &raw mut key as *mut i8).is_null() {
            while count(root) >= 128 {
                remove_at(root, 0);
            }
        }
        return ensure(root, &raw mut key as *mut i8, OBJECT);
    }
    return get(root, &raw mut key as *mut i8);
}

#[no_mangle]
pub unsafe extern "C" fn dialog_entry(title: *mut u16, create: bool) -> *mut Json {
    return (if (is(
        app.prefs,
        c"dialogMemory".as_ptr().cast_mut(),
        c"never".as_ptr().cast_mut(),
    ) as i32)
        != 0
    {
        null_mut::<Json>()
    } else {
        dialog_details(title, create)
    });
}

#[no_mangle]
pub unsafe extern "C" fn theme_dispose() {
    drop(session);
    session = null_mut::<Json>();
}

#[no_mangle]
pub unsafe extern "C" fn reset_dialog_memory() {
    theme_dispose();
    unset(app.prefs, c"dialogPositions".as_ptr().cast_mut());
}

unsafe fn dialog_position(h: *mut c_void, store: bool, chooser: bool) {
    if h.is_null() || IsIconic(h) != 0 || IsZoomed(h) != 0 {
        return;
    }
    let mut title: [u16; 256] = [0; 256];
    if (GetWindowTextW(
        h,
        &raw mut title as *mut u16,
        ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
    ) == 0)
    {
        return;
    }
    let mut key: [u16; 272] = [0; 272];
    if chooser {
        swprintf(
            &raw mut key as *mut u16,
            (((size_of::<[u16; 272]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("List/%ls"),
            &raw mut title as *mut u16,
        );
    }
    let entry: *mut Json = dialog_entry(
        if (chooser as i32) != 0 {
            (&raw mut key as *mut u16)
        } else {
            (&raw mut title as *mut u16)
        },
        store,
    );
    if entry.is_null() {
        return;
    }
    let mut r: tagRECT = zeroed::<tagRECT>();
    GetWindowRect(h, &raw mut r);
    if store {
        setnum(entry, c"x".as_ptr().cast_mut(), r.left as f64);
        setnum(entry, c"y".as_ptr().cast_mut(), r.top as f64);
        setnum(
            entry,
            c"width".as_ptr().cast_mut(),
            (r.right - r.left) as f64,
        );
        setnum(
            entry,
            c"height".as_ptr().cast_mut(),
            (r.bottom - r.top) as f64,
        );
        setnum(entry, c"dpi".as_ptr().cast_mut(), window_dpi(h) as f64);
        return;
    }
    if get(entry, c"x".as_ptr().cast_mut()).is_null()
        || get(entry, c"y".as_ptr().cast_mut()).is_null()
    {
        return;
    }
    let sizeable: bool = (GetWindowLongPtrW(h, -16i32) & 262144i64) != 0i64;
    let mut w: i32 = r.right - r.left;
    let mut h0: i32 = r.bottom - r.top;
    if sizeable {
        let ratio: f64 = (window_dpi(h) as f64)
            / clamp(
                number(entry, c"dpi".as_ptr().cast_mut(), 96.0f64),
                96.0f64,
                768.0f64,
            );
        w = clamp(
            round(num(entry, c"width".as_ptr().cast_mut()) * ratio),
            w as f64,
            32768.0f64,
        ) as i32;
        h0 = clamp(
            round(num(entry, c"height".as_ptr().cast_mut()) * ratio),
            h0 as f64,
            32768.0f64,
        ) as i32;
    }
    let mut x: i32 = clamp(
        num(entry, c"x".as_ptr().cast_mut()),
        -1000000.0f64,
        1000000.0f64,
    ) as i32;
    let mut y: i32 = clamp(
        num(entry, c"y".as_ptr().cast_mut()),
        -1000000.0f64,
        1000000.0f64,
    ) as i32;
    let mut saved: tagRECT = tagRECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h0,
    };
    let mut info: tagMONITORINFO = tagMONITORINFO {
        cbSize: (size_of::<tagMONITORINFO>() as u32),
        ..zeroed()
    };
    if GetMonitorInfoW(MonitorFromRect(&raw mut saved, 0u32), &raw mut info) == 0 {
        return;
    }
    let work: tagRECT = info.rcWork;
    if sizeable {
        w = fmin(w as f64, (work.right - work.left) as f64) as i32;
        h0 = fmin(h0 as f64, (work.bottom - work.top) as f64) as i32;
    }
    x = fmax(work.left as f64, fmin(x as f64, (work.right - w) as f64)) as i32;
    y = fmax(work.top as f64, fmin(y as f64, (work.bottom - h0) as f64)) as i32;
    SetWindowPos(h, null_mut::<c_void>(), x, y, w, h0, (4 | 16) as u32);
}

#[repr(C)]
#[derive(Copy, Clone)]
struct NativeDialog {
    pub proc: *mut c_void,
    pub arg: i64,
    pub resource: i32,
}
unsafe extern "C" fn route_dialog(h: *mut c_void, msg: u32, wp: u64, lp: i64) -> i64 {
    let property_name: *mut u16 = wide_ptr!("OpenArchitect.NativeDialog");
    let mut d: *mut NativeDialog = GetPropW(h, property_name) as *mut NativeDialog;
    if msg == 272u32 {
        d = lp as *mut NativeDialog;
        if SetPropW(h, property_name, d as *mut c_void) == 0 {
            EndDialog(h, -1i32 as i64);
            return 1i64;
        }
        let handled: i64 = transmute::<
            *mut c_void,
            unsafe extern "C" fn(*mut c_void, u32, u64, i64) -> i64,
        >((*d).proc)(h, msg, wp, (*d).arg);
        if IsWindow(h) != 0 {
            theme_apply(h);
            if (*d).resource != 204 {
                dialog_position(h, false, (*d).resource == 206);
            }
        }
        return handled;
    }
    if d.is_null() {
        return 0i64;
    }
    if msg == 83u32 {
        let button: i32 = if (*d).resource == 222 { 13 } else { 9 };
        let help: *mut c_void = GetDlgItem(h, button);
        if !help.is_null() {
            SendMessageW(
                h,
                273u32,
                ((((((((button as u64) & 65535u64) as u16) as u32)
                    | ((((0u64 & 65535u64) as u16) as u32) << 16)) as i32) as u32)
                    as u64),
                help as i64,
            );
            return 1i64;
        }
    }
    if msg == 2u32 && (*d).resource != 204 {
        dialog_position(h, true, (*d).resource == 206);
    }
    if msg == 130u32 {
        RemovePropW(h, property_name);
    }
    return transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, u32, u64, i64) -> i64>(
        (*d).proc,
    )(h, msg, wp, lp);
}

#[no_mangle]
pub unsafe extern "C" fn native_dialog(
    instance: *mut c_void,
    resource: *mut u16,
    owner: *mut c_void,
    proc: *mut c_void,
    arg: i64,
) -> i64 {
    let mut d: NativeDialog = NativeDialog {
        proc: proc,
        arg: arg,
        resource: if ((resource as u64) >> 16) == 0u64 {
            ((((resource as u64) & 65535u64) as u16) as i32)
        } else {
            0
        },
    };
    return native_modal(
        instance,
        resource,
        owner,
        route_dialog as *mut c_void,
        &raw mut d as i64,
    );
}

#[no_mangle]
pub unsafe extern "C" fn fit_report_columns(
    grid: *mut c_void,
    titles: *mut *mut u16,
    weights: *mut i32,
    n: i32,
) {
    let mut r: tagRECT = zeroed::<tagRECT>();
    GetClientRect(grid, &raw mut r);
    let width: i32 = r.right - GetSystemMetricsForDpi(2, window_dpi(grid) as u32) - 2;
    let mut total: i32 = 0;
    let mut used: i32 = 0;
    let mut last: i32 = 0;
    let existing: i32 = SendMessageW(
        SendMessageW(grid, (4096 + 31) as u32, 0u64, 0i64) as *mut c_void,
        (4608 + 0) as u32,
        0u64,
        0i64,
    ) as i32;
    {
        let mut i: i32 = 0;
        while i < n {
            total += *weights.offset(i as isize);
            i += 1;
        }
    }
    if total <= 0 || width <= 0 {
        return;
    }
    {
        let mut i: i32 = 0;
        while i < n {
            {
                used += *weights.offset(i as isize);
                let right: i32 = MulDiv(width, used, total);
                let mut col: tagLVCOLUMNW = tagLVCOLUMNW {
                    mask: (4 | 2) as u32,
                    cx: right - last,
                    pszText: *titles.offset(i as isize),
                    ..zeroed()
                };
                if i >= existing {
                    (SendMessageW(grid, (4096 + 97) as u32, i as u64, &raw mut col as i64) as i32);
                } else {
                    (SendMessageW(
                        grid,
                        (4096 + 30) as u32,
                        i as u64,
                        ((((((((col.cx as u64) & 65535u64) as u16) as u32)
                            | ((((0u64 & 65535u64) as u16) as u32) << 16))
                            as i32) as u32) as i64),
                    ) as i32);
                }
                last = right;
            }
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn report_row(grid: *mut c_void, cells: *mut *mut u16, n: i32) -> i32 {
    let mut item: tagLVITEMW = tagLVITEMW {
        mask: 1u32,
        iItem: SendMessageW(grid, (4096 + 4) as u32, 0u64, 0i64) as i32,
        pszText: *cells.offset(0isize),
        ..zeroed()
    };
    let row: i32 = SendMessageW(grid, (4096 + 77) as u32, 0u64, &raw mut item as i64) as i32;
    if row >= 0 {
        {
            let mut i: i32 = 1;
            while i < n {
                {
                    let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
                    _macro_lvi.iSubItem = i;
                    _macro_lvi.pszText = *cells.offset(i as isize);
                    SendMessageW(
                        grid,
                        (4096 + 116) as u32,
                        row as u64,
                        &raw mut _macro_lvi as i64,
                    );
                }
                i += 1;
            }
        }
    }
    return row;
}

#[no_mangle]
pub unsafe extern "C" fn report_editor(
    list: *mut c_void,
    row: i32,
    col: i32,
    combo: bool,
) -> *mut c_void {
    let h: *mut c_void = GetParent(list);
    let header: *mut c_void = SendMessageW(list, (4096 + 31) as u32, 0u64, 0i64) as *mut c_void;
    (SendMessageW(
        list,
        (4096 + 19) as u32,
        row as u64,
        (((((((0u64 & 65535u64) as u16) as u32) | ((((0u64 & 65535u64) as u16) as u32) << 16))
            as i32) as u32) as i64),
    ) as i32);
    let mut bounds: tagRECT = zeroed::<tagRECT>();
    let mut sub: tagRECT = zeroed::<tagRECT>();
    let mut visible0: tagRECT = zeroed::<tagRECT>();
    if (GetClientRect(list, &raw mut visible0) == 0
        || (SendMessageW(header, (4608 + 7) as u32, col as u64, &raw mut sub as i64) as i32) == 0
        || (SendMessageW(
            list,
            (4096 + 56) as u32,
            row as u64,
            (if !(&raw mut bounds).is_null() {
                {
                    {
                        (*(&raw mut bounds)).top = col;
                        (*(&raw mut bounds)).left = 0
                    };
                    (&raw mut bounds as i64)
                }
            } else {
                ((null_mut::<c_void>() as *mut tagRECT) as i64)
            }),
        ) as i32)
            == 0)
    {
        return null_mut::<c_void>();
    }
    MapWindowPoints(header, list, &raw mut sub as *mut tagPOINT, 2u32);
    let offset: i32 = if sub.left < 0 {
        sub.left
    } else {
        (if sub.right > visible0.right {
            (sub.right - visible0.right)
        } else {
            0
        })
    };
    if offset != 0 {
        (SendMessageW(list, (4096 + 20) as u32, offset as u64, 0i64) as i32);
        (SendMessageW(header, (4608 + 7) as u32, col as u64, &raw mut sub as i64) as i32);
        MapWindowPoints(header, list, &raw mut sub as *mut tagPOINT, 2u32);
    }
    visible0.top = sub.bottom;
    bounds.left = sub.left;
    bounds.right = sub.right;
    if IntersectRect(&raw mut bounds, &raw mut bounds, &raw mut visible0) == 0 {
        return null_mut::<c_void>();
    }
    MapWindowPoints(list, h, &raw mut bounds as *mut tagPOINT, 2u32);
    let style: u32 = (1073741824
        | (if (combo as i32) != 0 {
            (3 | 2097152)
        } else {
            128
        })) as u32;
    let edit: *mut c_void = CreateWindowExW(
        (if (combo as i32) != 0 { 0 } else { 512 }) as u32,
        if (combo as i32) != 0 {
            wide_ptr!("COMBOBOX")
        } else {
            wide_ptr!("EDIT")
        },
        wide_ptr!(""),
        style,
        bounds.left,
        bounds.top,
        bounds.right - bounds.left,
        if (combo as i32) != 0 {
            220
        } else {
            (bounds.bottom - bounds.top)
        },
        h,
        32i64 as *mut c_void,
        app.instance,
        null_mut::<c_void>(),
    );
    if edit.is_null() {
        return null_mut::<c_void>();
    }
    theme_control(edit);
    SendMessageW(
        edit,
        48u32,
        SendMessageW(list, 49u32, 0u64, 0i64) as u64,
        0i64,
    );
    return edit;
}

#[no_mangle]
pub unsafe extern "C" fn init_dialog_layout(
    h: *mut c_void,
    layout: *mut DialogLayout,
    anchors: *mut DialogAnchor,
    count0: i32,
) {
    let mut r: tagRECT = zeroed::<tagRECT>();
    GetClientRect(h, &raw mut r);
    (*layout).size = tagSIZE {
        cx: r.right,
        cy: r.bottom,
    };
    (*layout).dpi = window_dpi(h);
    (*layout).anchors = anchors;
    (*layout).count = (if (count0 < ((size_of::<[tagRECT; 32]>() / size_of::<tagRECT>()) as i32)) {
        count0
    } else {
        ((size_of::<[tagRECT; 32]>() / size_of::<tagRECT>()) as i32)
    });
    {
        let mut i: i32 = 0;
        while i < (*layout).count {
            {
                let box_: *mut tagRECT =
                    (&raw mut (*layout).base as *mut tagRECT).offset(i as isize);
                GetWindowRect(GetDlgItem(h, (*anchors.offset(i as isize)).id), box_);
                MapWindowPoints(null_mut::<c_void>(), h, box_ as *mut tagPOINT, 2u32);
            }
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn size_dialog(
    h: *mut c_void,
    layout: *mut DialogLayout,
    msg: u32,
    wp: u64,
    lp: i64,
) -> bool {
    if (*layout).size.cx == 0 || (msg != 36u32 && msg != 5u32) {
        return false;
    }
    let dpi: i32 = window_dpi(h);
    let width: i32 = MulDiv((*layout).size.cx, dpi, (*layout).dpi);
    let height: i32 = MulDiv((*layout).size.cy, dpi, (*layout).dpi);
    if msg == 36u32 {
        let info: *mut tagMINMAXINFO = lp as *mut tagMINMAXINFO;
        let mut r: tagRECT = tagRECT {
            left: 0,
            top: 0,
            right: width,
            bottom: height,
        };
        AdjustWindowRectExForDpi(
            &raw mut r,
            GetWindowLongPtrW(h, -16i32) as u32,
            0,
            GetWindowLongPtrW(h, -20i32) as u32,
            dpi as u32,
        );
        (*info).ptMinTrackSize = tagPOINT {
            x: r.right - r.left,
            y: r.bottom - r.top,
        };
        return true;
    }
    if wp == 1u64 {
        return false;
    }
    let mut r: tagRECT = zeroed::<tagRECT>();
    GetClientRect(h, &raw mut r);
    let dx: i32 = r.right - width;
    let dy: i32 = r.bottom - height;
    {
        let mut i: i32 = 0;
        while i < (*layout).count {
            {
                let control: *mut c_void =
                    GetDlgItem(h, (*(*layout).anchors.offset(i as isize)).id);
                let mut box_: tagRECT =
                    *(&raw mut (*layout).base as *mut tagRECT).offset(i as isize);
                if (*layout).dpi != dpi {
                    box_.left = MulDiv(box_.left, dpi, (*layout).dpi);
                    box_.right = MulDiv(box_.right, dpi, (*layout).dpi);
                    box_.top = MulDiv(box_.top, dpi, (*layout).dpi);
                    box_.bottom = MulDiv(box_.bottom, dpi, (*layout).dpi);
                }
                let flags: i32 = (*(*layout).anchors.offset(i as isize)).flags;
                if (flags & GROW_X) != 0 {
                    box_.right += dx;
                }
                if (flags & GROW_Y) != 0 {
                    box_.bottom += dy;
                }
                OffsetRect(
                    &raw mut box_,
                    if (flags & MOVE_X) != 0 { dx } else { 0 },
                    if (flags & MOVE_Y) != 0 { dy } else { 0 },
                );
                MoveWindow(
                    control,
                    box_.left,
                    box_.top,
                    box_.right - box_.left,
                    box_.bottom - box_.top,
                    1,
                );
            }
            i += 1;
        }
    }
    return true;
}
