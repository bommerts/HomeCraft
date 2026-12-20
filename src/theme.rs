use crate::*;

/// Stock cursors are shared Windows resources. The resource numbers are
/// also the values required by the native grip_cursor interface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u16)]
pub enum SystemCursor {
    Arrow = 32512,
    Text = 32513,
    Wait = 32514,
    Cross = 32515,
    NorthWest = 32642,
    NorthEast = 32643,
    Horizontal = 32644,
    Vertical = 32645,
    Move = 32646,
    Forbidden = 32648,
    Hand = 32649,
}
impl SystemCursor {
    pub(crate) fn resource(self) -> *mut u16 {
        self as usize as *mut u16
    }

    pub fn load(self) -> *mut c_void {
        // SAFETY: the null module accepts these shared system identifiers.
        // Windows owns the returned cursor, including while a class uses it.
        unsafe { LoadCursorW(null_mut(), self.resource()) }
    }
    pub fn show(self) {
        if on_editor_thread() {
            let handle = self.load();
            if !handle.is_null() {
                // SAFETY: this is the system cursor just loaded on this thread.
                unsafe { SetCursor(handle) };
            }
        }
    }
    pub fn hide() {
        if on_editor_thread() {
            // SAFETY: a null cursor temporarily hides the pointer during a walk.
            unsafe { SetCursor(null_mut()) };
        }
    }
}

/// Keep changes local to the editor thread, including a nested save. If
/// a nested window has installed its own cursor, leave that choice intact.
#[must_use]
pub struct WaitCursor {
    active: *mut c_void,
    previous: *mut c_void,
}
impl WaitCursor {
    pub fn enter() -> Self {
        let active = if on_editor_thread() {
            SystemCursor::Wait.load()
        } else {
            null_mut()
        };
        let previous = if active.is_null() {
            null_mut()
        } else {
            // SAFETY: shared system cursor. The previous cursor may be hidden.
            unsafe { SetCursor(active) }
        };
        Self { active, previous }
    }
}
impl Drop for WaitCursor {
    fn drop(&mut self) {
        // SAFETY: the handles keep the guard on the original thread. The
        // editor installs only system cursors or the hidden cursor.
        if !self.active.is_null() && unsafe { GetCursor() } == self.active {
            unsafe { SetCursor(self.previous) };
        }
    }
}

#[test]
fn cursor_changes_do_nothing_off_the_editor_thread() {
    std::thread::spawn(|| {
        assert!(!on_editor_thread());
        let guard = WaitCursor::enter();
        assert!(guard.active.is_null() && guard.previous.is_null());
        SystemCursor::Cross.show();
        SystemCursor::hide();
    })
    .join()
    .unwrap();
}

/// # Safety
/// The owner belongs to this thread. The text must be terminated and
/// readable until copied, before clipboard callbacks begin.
#[no_mangle]
pub unsafe extern "C" fn copy_text(owner: *mut c_void, s: *mut i8) -> bool {
    if s.is_null() {
        return false;
    }
    let block = ClipboardBlock::text(std::ffi::CStr::from_ptr(s));
    block.is_some_and(|data| data.give_to(owner))
}

// The native host starts with zeroed palette storage. theme_update
// publishes the light, dark or high-contrast colors at desktop startup.
// Offscreen drawings can run before any desktop exists.
const STARTUP_UI: InterfacePalette = InterfacePalette {
    chrome: 0,
    raised: 0,
    border: 0,
    text: 0,
    muted: 0,
    hover: 0,
    pressed: 0,
    accent: 0,
    active: 0,
    inactive: 0,
    field: 0,
    menu: 0,
    dark: false,
};

const LIGHT_UI: InterfacePalette = InterfacePalette {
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
        | ((((((14803425 >> 8) & 255) as u8) as u16) as i32) << 8)) as u32)
        | ((((14803425 & 255) as u8) as u32) << 16)),
    field: (((((((16777215 >> 16) & 255) as u8) as i32)
        | ((((((16777215 >> 8) & 255) as u8) as u16) as i32) << 8)) as u32)
        | ((((16777215 & 255) as u8) as u32) << 16)),
    menu: (((((((16382457 >> 16) & 255) as u8) as i32)
        | ((((((16382457 >> 8) & 255) as u8) as u16) as i32) << 8)) as u32)
        | ((((16382457 & 255) as u8) as u32) << 16)),
    dark: false,
};
const DARK_UI: InterfacePalette = InterfacePalette {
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
};
// Native hosts read and restore this value directly. The exported storage
// belongs to the editor thread, just like the desktop fields.
#[cfg(not(test))]
#[export_name = "ui_palette"]
static mut NATIVE_COLORS: InterfacePalette = STARTUP_UI;

thread_local! {
    static HIGH_CONTRAST: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static SESSION: std::cell::RefCell<Option<json::Owned>> = const { std::cell::RefCell::new(None) };
    #[cfg(test)]
    static TEST_COLORS: std::cell::Cell<InterfacePalette> = const { std::cell::Cell::new(STARTUP_UI) };
}

pub fn ui_colors() -> InterfacePalette {
    #[cfg(test)]
    {
        TEST_COLORS.get()
    }
    #[cfg(not(test))]
    {
        if !on_editor_thread() {
            return LIGHT_UI;
        }
        // SAFETY: a copy on the single registered thread. No calls to the
        // host and no borrow of the native storage escape this operation.
        unsafe { NATIVE_COLORS }
    }
}

fn set_ui_colors(colors: InterfacePalette) {
    #[cfg(test)]
    TEST_COLORS.set(colors);
    #[cfg(not(test))]
    if on_editor_thread() {
        // SAFETY: same ownership as ui_colors. Publish a complete palette.
        unsafe {
            NATIVE_COLORS = colors;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn dark_theme(mode: *mut i8, system_dark: bool) -> bool {
    return strcmp(mode, c"dark".as_ptr().cast_mut()) == 0
        || (!(strcmp(mode, c"light".as_ptr().cast_mut()) == 0) && (system_dark as i32) != 0);
}

fn linear_byte(value: u8) -> f64 {
    let c: f64 = ((value as i32) as f64) / 255.0f64;
    return if c <= 0.03928f64 {
        (c / 12.92f64)
    } else {
        pow((c + 0.055f64) / 1.055f64, 2.4f64)
    };
}

fn color_field(o: PlanRef<'_>, key: &std::ffi::CStr, fallback: u32) -> u32 {
    let value = parse_color(o.text(key).to_bytes(), true).unwrap_or(fallback);
    value.swap_bytes() >> 8
}

#[no_mangle]
pub extern "C" fn blend_color(a: u32, b: u32, opacity: f64) -> u32 {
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
pub extern "C" fn grayscale(c: u32) -> u32 {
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
    // SAFETY: the legacy caller supplies a readable palette for this call.
    unsafe { p.as_ref() }.map_or(base, |colors| palette_ink(base, colors))
}

pub(crate) fn palette_ink(base: u32, colors: &PlanPalette) -> u32 {
    if !colors.dark || base == 4294967295u32 {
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
        return colors.background;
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

/// # Safety
/// The preferences must be readable for the palette lookup.
#[no_mangle]
pub unsafe extern "C" fn drawing_colors(prefs: *mut Json) -> PlanPalette {
    // SAFETY: the result contains only copied colors and dimensions.
    plan_palette(unsafe { PlanRef::from_raw(prefs) })
}

pub(crate) fn plan_palette(prefs: PlanRef<'_>) -> PlanPalette {
    let o = prefs.field(c"viewColors");
    let bg: u32 = color_field(o, c"planBackground", 16777215u32);
    let luminance: f64 = 0.2126f64 * linear_byte(((bg as u64) & 255u64) as u8)
        + 0.7152f64 * linear_byte((((((bg as u16) as i32) >> 8) as u64) & 255u64) as u8)
        + 0.0722f64 * linear_byte((((bg >> 16) as u64) & 255u64) as u8);
    let p: PlanPalette = PlanPalette {
        background: bg,
        line: blend_color(
            bg,
            color_field(o, c"selectionLine", 681215u32),
            o.number(c"selectionLineOpacity", 100.0f64) / 100.0f64,
        ),
        fill: color_field(o, c"selectionFill", 681215u32),
        handle: color_field(o, c"handleFill", 16777215u32),
        secondary: color_field(o, c"secondaryHandleFill", 45136u32),
        selected_edge: color_field(o, c"selectedEdgeHandleFill", 16747520u32),
        grid: color_field(o, c"referenceGrid", 15132390u32),
        grid_major: color_field(o, c"referenceGridMajor", 13684944u32),
        snap: color_field(o, c"snap", 16711935u32),
        extension: color_field(o, c"extension", 1997055u32),
        crosshair: color_field(o, c"crosshair", 3963135u32),
        reference: color_field(o, c"reference", 14700624u32),
        dark: luminance < 0.18f64,
        handle_size: clamp(round(prefs.number(c"handleSize", 4.0f64)), 1.0f64, 12.0f64) as i32,
        fill_alpha: clamp(
            o.number(c"selectionFillOpacity", 12.0f64) / 100.0f64,
            0.0f64,
            1.0f64,
        ),
    };
    return p;
}

pub(crate) fn apply_preset(mut prefs: PlanEdit<'_>, dark: bool) {
    prefs.unset(c"viewColors");
    if !dark {
        return;
    }
    prefs.replace_object(c"viewColors");
    let mut colors = prefs.field(c"viewColors");
    for (name, color) in [
        (c"planBackground", c"#1e1e1e"),
        (c"referenceGrid", c"#2c2c2c"),
        (c"referenceGridMajor", c"#3a3a3a"),
        (c"handleFill", c"#1e1e1e"),
        (c"selectionLine", c"#4c9bff"),
        (c"selectionFill", c"#4c9bff"),
        (c"crosshair", c"#5a8cff"),
    ] {
        colors.set_text(name, color);
    }
    colors.set_number(c"selectionFillOpacity", 18.);
}

/// # Safety
/// The caller has exclusive access to this preferences tree.
#[no_mangle]
pub unsafe extern "C" fn drawing_preset(prefs: *mut Json, dark: bool) {
    // SAFETY: all writes end with this call.
    apply_preset(unsafe { PlanEdit::from_raw(prefs) }, dark)
}

#[test]
fn plan_colors_resolve_short_rgb_and_preserve_unrelated_preferences() {
    let mut prefs =
        json::Owned::from_bytes(br##"{"handleSize":5,"viewColors":{"selectionLine":"#abc"}}"##)
            .unwrap();
    let palette = plan_palette(prefs.view());
    assert_eq!(palette.line, 0xccbbaa);
    apply_preset(prefs.edit(), true);
    let dark = plan_palette(prefs.view());
    assert!(dark.dark);
    assert_eq!(dark.line, 0xff9b4c);
    assert_eq!(dark.handle_size, 5);
    apply_preset(prefs.edit(), false);
    assert!(prefs.view().field(c"viewColors").is_null());
    assert_eq!(plan_palette(prefs.view()).background, 0xffffff);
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

pub(crate) fn grip_radius(preferences: PlanRef<'_>) -> i32 {
    clamp(round(preferences.number(c"handleSize", 4.)), 1., 12.) as i32
}

/// # Safety
/// The editor preferences are readable on this thread.
#[no_mangle]
pub unsafe extern "C" fn handle_radius() -> i32 {
    grip_radius(unsafe { PlanRef::from_raw(app().prefs.get()) })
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
    if msg == 20u32 && (ui_colors().dark as i32) != 0 {
        let mut r: tagRECT = tagRECT::default();
        GetClientRect(h, &raw mut r);
        theme_fill(wp as *mut c_void, &raw mut r, ui_colors().chrome);
        return 1i64;
    }
    return DefSubclassProc(h, msg, wp, lp);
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
        ..Default::default()
    };
    SendMessageW(tips, (1024 + 50) as u32, 0u64, &raw mut t as i64);
}

#[no_mangle]
pub unsafe extern "C" fn theme_control(h: *mut c_void) {
    if h.is_null() {
        return;
    }
    let key: *mut u16 = (if (ui_colors().dark as i32) != 0 {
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
        (SendMessageW(h, (4352 + 29) as u32, 0u64, ui_colors().field as i64) as u32);
        (SendMessageW(h, (4352 + 30) as u32, 0u64, ui_colors().text as i64) as u32);
        (SendMessageW(h, (4352 + 40) as u32, 0u64, ui_colors().muted as i64) as u32);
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
        (SendMessageW(h, (4096 + 1) as u32, 0u64, ui_colors().field as i64) as i32);
        (SendMessageW(h, (4096 + 38) as u32, 0u64, ui_colors().field as i64) as i32);
        (SendMessageW(h, (4096 + 36) as u32, 0u64, ui_colors().text as i64) as i32);
        let header: *mut c_void = SendMessageW(h, (4096 + 31) as u32, 0u64, 0i64) as *mut c_void;
        if !header.is_null() {
            SetWindowTheme(header, key, null_mut::<u16>());
        }
    } else if same_control(h, wide_ptr!("ToolbarWindow32")) {
        SetWindowTheme(h, key, null_mut::<u16>());
        SetWindowSubclass(h, bar_background, 30u64, 0u64);
        let tip: *mut c_void = SendMessageW(h, (1024 + 35) as u32, 0u64, 0i64) as *mut c_void;
        if !tip.is_null() {
            SetWindowTheme(tip, key, null_mut::<u16>());
        }
    } else if same_control(h, wide_ptr!("msctls_statusbar32")) {
        SetWindowTheme(h, key, null_mut::<u16>());
    } else if same_control(h, wide_ptr!("SysTabControl32")) {
        let mut style: i64 = GetWindowLongPtrW(h, -16i32);
        if (ui_colors().dark as i32) != 0 || h == app().tab.get() {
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
        if h == app().main.get() {
            theme_update();
        }
    }
    if HIGH_CONTRAST.get() || !ui_colors().dark {
        return DefSubclassProc(h, msg, wp, lp);
    }
    if msg == 312u32 || msg == 310u32 || msg == 309u32 || msg == 307u32 || msg == 308u32 {
        let dc: *mut c_void = wp as *mut c_void;
        let field: bool = msg == 307u32
            || msg == 308u32
            || (msg == 312u32 && (same_control(lp as *mut c_void, wide_ptr!("Edit")) as i32) != 0);
        let bg: u32 = if (field as i32) != 0 {
            ui_colors().field
        } else {
            ui_colors().chrome
        };
        SetTextColor(
            dc,
            if lp != 0 && IsWindowEnabled(lp as *mut c_void) == 0 {
                ui_colors().muted
            } else {
                ui_colors().text
            },
        );
        SetBkColor(dc, bg);
        SetDCBrushColor(dc, bg);
        return GetStockObject(18) as i64;
    }
    if msg == 20u32 {
        let mut r: tagRECT = tagRECT::default();
        GetClientRect(h, &raw mut r);
        theme_fill(wp as *mut c_void, &raw mut r, ui_colors().chrome);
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
                (*tb).clrText = ui_colors().text;
                (*tb).clrTextHighlight = ui_colors().text;
                (*tb).clrBtnHighlight = ui_colors().hover;
                (*tb).clrBtnFace = ui_colors().chrome;
                (*tb).clrHighlightHotTrack = ui_colors().hover;
                return (8388608 | 131072) as i64;
            }
        }
    }
    if msg == 43u32 && lp != 0 {
        let d: *mut tagDRAWITEMSTRUCT = lp as *mut tagDRAWITEMSTRUCT;
        if (*d).CtlType == 101u32 && (*d).hwndItem != app().tab.get() {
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
                ..Default::default()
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
                    ui_colors().active
                } else {
                    ui_colors().inactive
                },
            );
            let depth: i32 = SaveDC((*d).hDC);
            SetBkMode((*d).hDC, 1);
            SetTextColor((*d).hDC, ui_colors().text);
            DrawTextW(
                (*d).hDC,
                &raw mut title as *mut u16,
                -1i32,
                &raw mut r,
                ((((1 | 4) | 32) | 32768) | 2048) as u32,
            );
            if on {
                r.bottom = r.top + 2;
                theme_fill((*d).hDC, &raw mut r, ui_colors().accent);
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
    let mut dark: i32 = ui_colors().dark as i32;
    DwmSetWindowAttribute(
        h,
        20u32,
        &raw mut dark as *mut c_void,
        (size_of::<i32>() as u32),
    );
    SetWindowSubclass(h, palette_proc, 30u64, 0u64);
    EnumChildWindows(h, include_control, 0i64);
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
        ..Default::default()
    };
    let high_contrast = (SystemParametersInfoW(
        66u32,
        (size_of::<tagHIGHCONTRASTW>() as u32),
        &raw mut contrast as *mut c_void,
        0u32,
    ) != 0
        && (contrast.dwFlags & 1u32) != 0);
    let mut colors = if !high_contrast
        && (dark_theme(
            text(app().prefs.get(), c"interfaceTheme".as_ptr().cast_mut()),
            light == 0u32,
        ) as i32)
            != 0
    {
        DARK_UI
    } else {
        LIGHT_UI
    };
    if high_contrast {
        colors.field = GetSysColor(5);
        colors.text = GetSysColor(8);
        colors.chrome = GetSysColor(15);
        colors.muted = GetSysColor(17);
    }
    HIGH_CONTRAST.set(high_contrast);
    set_ui_colors(colors);
    theme_apply(app().main.get());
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
        if width {
            SystemCursor::Horizontal
        } else {
            SystemCursor::Vertical
        }
        .show();
        return 1i64;
    }
    if msg == 15u32 {
        if let Some(paint) = PaintSession::begin(h, msg, wp) {
            if let Some(mut rect) = paint.update_rect() {
                theme_fill(paint.dc(), &mut rect, ui_colors().border);
            }
        }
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
        app().prefs.get(),
        c"dialogMemory".as_ptr().cast_mut(),
        c"session".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(
            app().prefs.get(),
            c"dialogMemory".as_ptr().cast_mut(),
            c"never".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        root = SESSION.with_borrow_mut(|session| {
            if create {
                session.get_or_insert_with(json::Owned::empty_object);
            }
            session.as_mut().map_or(null_mut(), json::Owned::as_mut_ptr)
        });
    } else {
        root = if (create as i32) != 0 {
            ensure(
                app().prefs.get(),
                c"dialogPositions".as_ptr().cast_mut(),
                OBJECT,
            )
        } else {
            get(app().prefs.get(), c"dialogPositions".as_ptr().cast_mut())
        };
    }
    if root.is_null() || (*root).kind != OBJECT {
        return null_mut::<Json>();
    }
    let hash = crate::fnv64(14695981039346656037, wide_units(title).iter().copied());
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
        app().prefs.get(),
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
    SESSION.set(None);
}

#[no_mangle]
pub unsafe extern "C" fn reset_dialog_memory() {
    theme_dispose();
    unset(app().prefs.get(), c"dialogPositions".as_ptr().cast_mut());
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
    let mut r: tagRECT = tagRECT::default();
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
        ..Default::default()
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

// DialogBoxParamW is synchronous, but any handler can open another dialog
// or destroy this one before returning. Only a numeric ticket goes to Windows.
// The procedure and its original argument stay on the registering thread.
mod dialogs {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    #[derive(Clone, Copy, PartialEq)]
    enum Binding {
        Pending,
        Open(*mut c_void),
        Closed,
    }

    /// An HWND may be reused while a nested dialog is closing. This borrow
    /// identifies one registration and cannot outlive the current callback.
    #[derive(Copy, Clone)]
    pub(crate) struct DialogWindow<'a> {
        pub(crate) handle: *mut c_void,
        binding: &'a Rc<Cell<Binding>>,
    }

    impl DialogWindow<'_> {
        pub(crate) fn is_live(self) -> bool {
            self.binding.get() == Binding::Open(self.handle)
        }
    }

    /// Retain only the registration identity between messages. The
    /// handler and its state are never kept alive by this link.
    #[derive(Clone)]
    pub(crate) struct DialogLink {
        handle: *mut c_void,
        binding: Rc<Cell<Binding>>,
    }

    impl DialogLink {
        pub(crate) fn window(&self) -> Option<DialogWindow<'_>> {
            let window = DialogWindow {
                handle: self.handle,
                binding: &self.binding,
            };
            window.is_live().then_some(window)
        }
    }
    impl DialogWindow<'_> {
        pub(crate) fn link(self) -> DialogLink {
            DialogLink {
                handle: self.handle,
                binding: self.binding.clone(),
            }
        }
    }

    enum Handler {
        Native(DialogProc),
        Owned(Box<dyn Fn(DialogWindow<'_>, u32, u64, i64) -> i64>),
    }

    struct Dialog {
        ticket: i64,
        binding: Rc<Cell<Binding>>,
        proc: Handler,
        arg: i64,
        resource: i32,
    }

    thread_local! {
        static STACK: RefCell<Vec<Rc<Dialog>>> = const { RefCell::new(Vec::new()) };
        static LAST: Cell<i64> = const { Cell::new(0) };
    }

    impl Dialog {
        /// # Safety
        /// The system supplied this window and the arguments for this message.
        unsafe fn dispatch(&self, h: *mut c_void, msg: u32, wp: u64, lp: i64) -> i64 {
            match &self.proc {
                // SAFETY: the native callback and argument remain registered until
                // the modal call returns, including during nested messages.
                Handler::Native(proc) => unsafe { proc(h, msg, wp, lp) },
                Handler::Owned(handler) => handler(
                    DialogWindow {
                        handle: h,
                        binding: &self.binding,
                    },
                    msg,
                    wp,
                    lp,
                ),
            }
        }
    }

    struct Registration(Rc<Dialog>);

    impl Registration {
        fn push(proc: DialogProc, arg: i64, resource: i32) -> Option<Self> {
            Self::register(Handler::Native(proc), arg, resource)
        }

        fn register(proc: Handler, arg: i64, resource: i32) -> Option<Self> {
            let ticket = LAST.get().checked_add(1)?;
            LAST.set(ticket);
            let dialog = Rc::new(Dialog {
                ticket,
                binding: Rc::new(Cell::new(Binding::Pending)),
                proc,
                arg,
                resource,
            });
            STACK.with_borrow_mut(|stack| stack.push(dialog.clone()));
            Some(Self(dialog))
        }
    }

    impl Drop for Registration {
        fn drop(&mut self) {
            self.0.binding.set(Binding::Closed);
            let _ = STACK.try_with(|stack| stack.borrow_mut().retain(|d| !Rc::ptr_eq(d, &self.0)));
        }
    }

    pub(super) fn ticket(h: *mut c_void) -> Option<i64> {
        lookup(h, 0, 0).map(|entry| entry.ticket)
    }

    // Never hold a borrow of the stack over a system call or client handler.
    fn lookup(h: *mut c_void, msg: u32, arg: i64) -> Option<Rc<Dialog>> {
        if h.is_null() {
            return None;
        }
        STACK.with_borrow(|stack| {
            let target = Binding::Open(h);
            let current = stack.iter().rev().find(|d| d.binding.get() == target);
            if msg == 272 {
                // WM_INITDIALOG
                let top = stack.last()?;
                if current.is_some() || top.ticket != arg || top.binding.get() != Binding::Pending {
                    return None;
                }
                top.binding.set(target);
                return Some(top.clone());
            }
            let dialog = current?;
            if msg == 130 {
                // WM_NCDESTROY
                dialog.binding.set(Binding::Closed);
            }
            Some(dialog.clone())
        })
    }

    unsafe extern "C" fn route_dialog(h: *mut c_void, msg: u32, wp: u64, lp: i64) -> i64 {
        let Some(d) = lookup(h, msg, lp) else {
            return 0;
        };
        let live = || d.binding.get() == Binding::Open(h);
        let resizable = d.resource == 206;
        // SAFETY: the modal host supplies this HWND and message arguments.
        // The registration is alive for the entire call to native_modal.
        // Check the specific binding again after synchronous callbacks,
        // since Windows can immediately reuse the same numeric handle.
        unsafe {
            if msg == 272 {
                let handled = d.dispatch(h, msg, wp, d.arg);
                if live() && IsWindow(h) != 0 {
                    theme_apply(h);
                    if live() && d.resource != 204 {
                        dialog_position(h, false, resizable);
                    }
                }
                return handled;
            }
            if msg == 83 {
                // WM_HELP
                let button = if d.resource == 222 { 13 } else { 9 };
                let help = GetDlgItem(h, button);
                if !help.is_null() && live() {
                    SendMessageW(h, 273, button as u64, help as i64);
                    return 1;
                }
            }
            if msg == 2 && d.resource != 204 {
                dialog_position(h, true, resizable);
            }
            if msg == 130 || live() {
                d.dispatch(h, msg, wp, lp)
            } else {
                0
            }
        }
    }

    /// A modeless control strip lives beyond CreateDialogParamW. Keep the
    /// registration with its owner and pin the callback during dispatch.
    /// Capture a Weak handle when the owner also needs to reach this window.
    pub(crate) struct ModelessDialog {
        registration: Registration,
        closing: Cell<bool>,
    }

    impl ModelessDialog {
        pub(crate) fn new(
            resource: u16,
            handler: impl Fn(DialogWindow<'_>, u32, u64, i64) -> i64 + 'static,
        ) -> Option<Self> {
            if !on_editor_thread() {
                return None;
            }
            Some(Self {
                registration: Registration::register(
                    Handler::Owned(Box::new(handler)),
                    0,
                    i32::from(resource),
                )?,
                closing: Cell::new(false),
            })
        }

        /// # Safety
        /// Use a live editor owner and the resource expected by the handler.
        /// The resource and callback must support modeless dispatch.
        pub(crate) unsafe fn open(&self, owner: *mut c_void) -> bool {
            let d = &self.registration.0;
            if d.binding.get() != Binding::Pending {
                return false;
            }
            // SAFETY: only the single-use ticket crosses into Windows.
            let h = unsafe {
                CreateDialogParamW(
                    app().instance.get(),
                    d.resource as usize as *mut u16,
                    owner,
                    route_modeless,
                    d.ticket,
                )
            };
            if h.is_null() {
                d.binding.set(Binding::Closed);
                return false;
            }
            self.window().is_some_and(|w| w.handle == h)
        }

        pub(crate) fn window(&self) -> Option<DialogWindow<'_>> {
            let binding = &self.registration.0.binding;
            let Binding::Open(handle) = binding.get() else {
                return None;
            };
            Some(DialogWindow { handle, binding })
        }

        pub(crate) fn close(&self) {
            let Some(window) = self.window() else {
                return;
            };
            if self.closing.replace(true) {
                return;
            }
            // SAFETY: only the creating thread can hold the registration.
            // WM_NCDESTROY retires this binding before its callback runs.
            unsafe {
                DestroyWindow(window.handle);
            }
            self.closing.set(false);
        }
    }

    impl Drop for ModelessDialog {
        fn drop(&mut self) {
            // At thread exit the window manager retires this thread's
            // windows. Never dispatch back into a destroyed TLS registry.
            if STACK.try_with(|_| ()).is_ok() {
                self.close();
            }
        }
    }

    unsafe extern "C" fn route_modeless(h: *mut c_void, msg: u32, wp: u64, lp: i64) -> i64 {
        let Some(d) = lookup(h, msg, lp) else {
            return 0;
        };
        // SAFETY: Windows supplies the message. No registry borrow crosses
        // the call. Child strips keep their resource layout and positioning.
        unsafe { d.dispatch(h, msg, wp, if msg == 272 { d.arg } else { lp }) }
    }

    #[test]
    fn modeless_window_loses_its_binding_before_a_handle_can_be_reused() {
        with_test_editor(|| {
            let h = std::ptr::dangling_mut::<u8>().cast();
            let first = ModelessDialog::new(234, |_, _, _, _| 0).unwrap();
            assert!(first.window().is_none());
            let held = lookup(h, 272, first.registration.0.ticket).unwrap();
            let old = first.window().unwrap();
            let frame = FrameOwner::capture(h);
            assert!(frame.current());
            assert!(old.is_live());
            lookup(h, 130, 0).unwrap();
            let second = ModelessDialog::new(234, |_, _, _, _| 0).unwrap();
            lookup(h, 272, second.registration.0.ticket).unwrap();
            assert!(second.window().unwrap().is_live());
            assert!(FrameOwner::capture(h).current());
            assert!(!frame.current());
            assert!(!old.is_live());
            assert!(first.window().is_none() && held.binding.get() == Binding::Closed);
            lookup(h, 130, 0).unwrap();
        });
    }

    /// # Safety
    /// Pass valid host handles and a resource ID or terminated name. The
    /// handler and anything referenced by arg must outlive the modal call.
    #[no_mangle]
    pub unsafe extern "C" fn native_dialog(
        instance: *mut c_void,
        resource: *mut u16,
        owner: *mut c_void,
        proc: DialogProc,
        arg: i64,
    ) -> i64 {
        if !on_editor_thread() {
            return -1;
        }
        let id = u16::try_from(resource as usize).unwrap_or(0);
        let Some(registration) = Registration::push(proc, arg, id.into()) else {
            return -1;
        };
        // SAFETY: native_modal returns after closing its modal window.
        unsafe {
            native_modal(
                instance,
                resource,
                owner,
                route_dialog,
                registration.0.ticket,
            )
        }
    }

    /// # Safety
    /// The owner must be a live window or null. Use a dialog resource from
    /// this module and handle only messages supported by that resource.
    pub(crate) unsafe fn run_dialog(
        owner: *mut c_void,
        resource: u16,
        handler: impl Fn(DialogWindow<'_>, u32, u64, i64) -> i64 + 'static,
    ) -> i64 {
        if !on_editor_thread() {
            return -1;
        }
        let Some(registration) =
            Registration::register(Handler::Owned(Box::new(handler)), 0, i32::from(resource))
        else {
            return -1;
        };
        // SAFETY: only a ticket crosses into Windows. The callback owns its
        // captures and any in-flight dispatch pins the registration.
        unsafe {
            native_modal(
                app().instance.get(),
                resource as usize as *mut u16,
                owner,
                route_dialog,
                registration.0.ticket,
            )
        }
    }

    /// Lend a single modal form to one callback at a time. Nested sends
    /// can still close the window but cannot borrow an in-progress edit.
    /// The form is returned on cancellation and creation failure as well.
    ///
    /// # Safety
    /// Use a live owner or null and a resource matching the handler. Use
    /// only for handlers that may ignore recursive notifications. A
    /// callback must check the window after calls that can destroy it.
    pub(crate) unsafe fn run_form<T: 'static>(
        owner: *mut c_void,
        resource: u16,
        state: T,
        dispatch: unsafe fn(&mut T, DialogWindow<'_>, u32, u64, i64) -> i64,
    ) -> (i64, T) {
        let slot = Rc::new(Cell::new(Some(state)));
        let callback = slot.clone();
        let result = unsafe {
            run_dialog(owner, resource, move |window, msg, wp, lp| {
                let Some(mut state) = callback.take() else {
                    return 0;
                };
                let handled = dispatch(&mut state, window, msg, wp, lp);
                callback.set(Some(state));
                handled
            })
        };
        // DialogBox returns only after all synchronous callbacks unwind.
        (
            result,
            slot.take().expect("modal callback returned its state"),
        )
    }

    #[test]
    fn owned_dialog_survives_close_during_a_callback() {
        let window = std::ptr::dangling_mut::<u8>().cast();
        let held = Rc::new(Cell::new(false));
        let marker = held.clone();
        let owner = Registration::register(
            Handler::Owned(Box::new(move |bound, _, _, _| {
                assert!(bound.is_live());
                let closed = lookup(bound.handle, 130, 0).unwrap();
                assert!(!bound.is_live());
                assert!(closed.binding.get() == Binding::Closed);
                marker.set(true);
                1
            })),
            0,
            208,
        )
        .unwrap();
        let callback = lookup(window, 272, owner.0.ticket).unwrap();
        // SAFETY: the test handler only compares handles. No native calls.
        assert_eq!(unsafe { callback.dispatch(window, 273, 1, 0) }, 1);
        assert!(held.get());
        assert!(lookup(window, 273, 0).is_none());
        std::mem::drop(owner);
        assert_eq!(Rc::strong_count(&held), 2);
        std::mem::drop(callback);
        assert_eq!(Rc::strong_count(&held), 1);
    }

    #[test]
    fn nested_dialogs_reject_stale_tickets_and_reused_handles() {
        let first = std::ptr::dangling_mut::<u8>().cast();
        let second = std::ptr::dangling_mut::<u16>().cast();
        let outer = Registration::push(route_dialog, 11, 203).unwrap();
        let key = outer.0.ticket;
        assert!(lookup(first, 272, 0).is_none());
        assert_eq!(lookup(first, 272, key).unwrap().arg, 11);
        assert!(lookup(first, 272, key).is_none());
        {
            let nested = Registration::push(route_dialog, 22, 204).unwrap();
            let ticket = nested.0.ticket;
            assert!(lookup(first, 272, ticket).is_none());
            assert_eq!(lookup(second, 272, ticket).unwrap().arg, 22);
            assert_eq!(lookup(first, 273, 0).unwrap().arg, 11);
            let held = lookup(second, 130, 0).unwrap();
            assert!(held.binding.get() == Binding::Closed);
            assert!(lookup(second, 273, 0).is_none());
            assert!(lookup(second, 272, ticket).is_none());
            let reused = Registration::push(route_dialog, 33, 204).unwrap();
            assert_eq!(lookup(second, 272, reused.0.ticket).unwrap().arg, 33);
            assert!(held.binding.get() == Binding::Closed);
        }
        assert!(lookup(second, 275, 0).is_none());
        assert!(std::thread::spawn(
            || lookup(std::ptr::dangling_mut::<u8>().cast(), 273, 0).is_none()
        )
        .join()
        .unwrap());
        std::mem::drop(outer);
        assert!(lookup(first, 273, 0).is_none());
        assert!(STACK.with_borrow(Vec::is_empty));
    }
}
pub use dialogs::native_dialog;
pub(crate) use dialogs::{run_dialog, run_form, DialogLink, DialogWindow, ModelessDialog};

// List views use a writable pointer type for both read and write messages.
// Insert and set messages only read the string until SendMessageW returns.

/// One list view in a registered dialog. The borrow ends with the current
/// message. Check both its registration and its child identity whenever a
/// synchronous message could have destroyed the parent or the control.
#[derive(Clone, Copy)]
pub(crate) struct ReportList<'a> {
    window: DialogWindow<'a>,
    id: i32,
    grid: *mut c_void,
}

/// Width at the dialog's original 96 DPI.
pub(crate) struct ReportColumn<'a> {
    pub(crate) title: &'a std::ffi::CStr,
    pub(crate) width: i32,
    pub(crate) align: ColumnAlign,
}

#[derive(Clone, Copy)]
pub(crate) enum ColumnAlign {
    Left,
    Right,
    Center,
}

impl ReportList<'_> {
    fn header(self) -> Option<*mut c_void> {
        if !self.live() {
            return None;
        }
        // SAFETY: LVM_GETHEADER returns the child header for this report.
        let header = unsafe { SendMessageW(self.grid, 4096 + 31, 0, 0) } as *mut c_void;
        (!header.is_null() && self.live()).then_some(header)
    }

    pub(crate) fn single_selection(self, only_one: bool) {
        if !self.live() {
            return;
        }
        // SAFETY: only change LVS_SINGLESEL on this registered list.
        let style = unsafe { GetWindowLongPtrW(self.grid, -16) };
        let updated = if only_one { style | 4 } else { style & !4 };
        if updated != style && self.live() {
            unsafe {
                SetWindowLongPtrW(self.grid, -16, updated);
            }
        }
    }

    pub(crate) fn top_index(self) -> Option<i32> {
        if !self.live() {
            return None;
        }
        // SAFETY: LVM_GETTOPINDEX takes no pointer data.
        let top = unsafe { SendMessageW(self.grid, 4096 + 39, 0, 0) } as i32;
        (top >= 0 && self.live()).then_some(top)
    }

    fn item_rect(self, row: i32, part: i32) -> Option<tagRECT> {
        if row < 0 || !self.live() {
            return None;
        }
        let mut rect = tagRECT {
            left: part,
            ..Default::default()
        };
        // SAFETY: LVM_GETITEMRECT writes one local RECT synchronously.
        let ok = unsafe { SendMessageW(self.grid, 4096 + 14, row as u64, &raw mut rect as i64) };
        (ok != 0 && self.live()).then_some(rect)
    }

    pub(crate) fn cell_rect(self, row: i32, column: i32) -> Option<tagRECT> {
        if row < 0 || column < 0 || !self.live() {
            return None;
        }
        let mut rect = tagRECT {
            top: column,
            ..Default::default()
        };
        // SAFETY: LVM_GETSUBITEMRECT copies the requested cell bounds.
        let ok = unsafe { SendMessageW(self.grid, 4096 + 56, row as u64, &raw mut rect as i64) };
        (ok != 0 && self.live()).then_some(rect)
    }

    pub(crate) fn row_menu_point(self, row: i32) -> Option<tagPOINT> {
        let rect = self.item_rect(row, 2)?;
        let mut at = tagPOINT {
            x: rect.left,
            y: rect.bottom,
        };
        // SAFETY: Windows converts one local point in place.
        (unsafe { ClientToScreen(self.grid, &mut at) } != 0 && self.live()).then_some(at)
    }

    pub(crate) fn scroll_rows(self, count: i32) {
        let Some(rect) = self.item_rect(0, 0) else {
            return;
        };
        let amount = rect.bottom.saturating_sub(rect.top).saturating_mul(count);
        // SAFETY: LVM_SCROLL takes horizontal and vertical distances.
        unsafe {
            SendMessageW(self.grid, 4096 + 20, 0, amount as i64);
        }
    }

    pub(crate) fn ensure_visible(self, row: i32) {
        if row >= 0 && self.live() {
            // SAFETY: LVM_ENSUREVISIBLE takes a row number and a flag.
            unsafe {
                SendMessageW(self.grid, 4096 + 19, row as u64, 0);
            }
        }
    }

    pub(crate) fn from_header(self, source: *mut c_void) -> bool {
        self.header() == Some(source)
    }
    pub(crate) fn from_grid(self, source: *mut c_void) -> bool {
        self.grid == source && self.live()
    }

    pub(crate) fn replace_columns(self, columns: &[ReportColumn<'_>]) -> bool {
        self.load_columns(columns, None)
    }

    /// Schedule widths are already in pixels. Keep the original long
    /// labels and visibility of the header, independent of dialog DPI.
    pub(crate) fn measured_columns(self, columns: &[ReportColumn<'_>], headings: bool) -> bool {
        self.load_columns(columns, Some(headings))
    }

    fn load_columns(self, columns: &[ReportColumn<'_>], headings: Option<bool>) -> bool {
        let Some(header) = self.header() else {
            return false;
        };
        // SAFETY: HDM_GETITEMCOUNT and LVM_DELETECOLUMN take no pointers.
        let count = unsafe { SendMessageW(header, 4608, 0, 0) };
        if count < 0 || columns.len() > i32::MAX as usize {
            return false;
        }
        for _ in 0..count {
            if !self.live() || unsafe { SendMessageW(self.grid, 4096 + 28, 0, 0) } == 0 {
                return false;
            }
        }
        if !self.live() {
            return false;
        }
        if let Some(show) = headings {
            // SAFETY: change only LVS_NOCOLUMNHEADER on this registered
            // list. Each style or size message may destroy its window.
            let style = unsafe { GetWindowLongPtrW(self.grid, -16) };
            if !self.live() {
                return false;
            }
            unsafe {
                SetWindowLongPtrW(
                    self.grid,
                    -16,
                    if show { style & !16384 } else { style | 16384 },
                );
            }
            if !self.live() {
                return false;
            }
            unsafe {
                SetWindowPos(self.grid, null_mut(), 0, 0, 0, 0, 16 | 1 | 2 | 4 | 32);
            }
            if !self.live() {
                return false;
            }
        }
        let dpi = if headings.is_some() {
            96
        } else {
            (unsafe { GetDpiForWindow(self.window.handle) }) as i32
        };
        let mut caption = [0u16; 4096];
        for (i, col) in columns.iter().enumerate() {
            if !self.live() {
                return false;
            }
            if headings.is_some() {
                write_wide_label(&mut caption, col.title);
            } else {
                write_wide(&mut caption[..120], col.title);
            }
            let mut item = tagLVCOLUMNW {
                mask: 7,
                fmt: match col.align {
                    ColumnAlign::Left => 0,
                    ColumnAlign::Right => 1,
                    ColumnAlign::Center => 2,
                },
                cx: MulDiv(col.width, dpi, 96),
                pszText: caption.as_mut_ptr(),
                ..Default::default()
            };
            // SAFETY: the list copies the local column and string synchronously.
            if unsafe { SendMessageW(self.grid, 4096 + 97, i as u64, &raw mut item as i64) } < 0 {
                return false;
            }
        }
        self.live()
    }

    pub(crate) fn sort_indicator(self, index: usize, reverse: Option<bool>) {
        let Some(header) = self.header() else { return };
        let mut item = _HD_ITEMW {
            mask: 4,
            ..Default::default()
        };
        // SAFETY: HDM_GETITEMW fills only the requested format flags.
        // Verify the header again before restoring the changed flags.
        if unsafe { SendMessageW(header, 4608 + 11, index as u64, &raw mut item as i64) } != 0
            && self.from_header(header)
        {
            item.fmt &= !(1024 | 512);
            item.fmt |= match reverse {
                Some(true) => 512,
                Some(false) => 1024,
                None => 0,
            };
            unsafe { SendMessageW(header, 4608 + 12, index as u64, &raw mut item as i64) };
        }
    }

    pub(crate) fn column_edge(self, index: usize) -> Option<i32> {
        let header = self.header()?;
        let mut cell = tagRECT::default();
        // SAFETY: HDM_GETITEMRECT writes a RECT. MapWindowPoints treats
        // its two corners as POINTs in the header and report coordinates.
        if unsafe { SendMessageW(header, 4608 + 7, index as u64, &raw mut cell as i64) } == 0
            || !self.from_header(header)
        {
            return None;
        }
        unsafe { MapWindowPoints(header, self.grid, (&raw mut cell).cast(), 2) };
        Some(cell.right)
    }

    pub(crate) fn group_view(self, enabled: bool) {
        // SAFETY: both group operations only take numeric flags.
        if self.live() {
            unsafe { SendMessageW(self.grid, 4096 + 160, 0, 0) };
        }
        if self.live() {
            unsafe { SendMessageW(self.grid, 4096 + 157, u64::from(enabled), 0) };
        }
    }

    pub(crate) fn group(self, id: i32, caption: &[u16]) -> bool {
        if !caption.contains(&0) || !self.live() {
            return false;
        }
        let mut group = tagLVGROUP {
            cbSize: size_of::<tagLVGROUP>() as u32,
            mask: 1 | 16 | 4,
            pszHeader: caption.as_ptr().cast_mut(),
            iGroupId: id,
            stateMask: 8,
            state: 8,
            ..Default::default()
        };
        // SAFETY: LVM_INSERTGROUP consumes the header and terminated caption now.
        (unsafe { SendMessageW(self.grid, 4096 + 145, u64::MAX, &raw mut group as i64) }) >= 0
            && self.live()
    }

    pub(crate) fn insert_row(self, index: i32, text: &[u16], group: Option<i32>) -> Option<i32> {
        if index < 0 || !text.contains(&0) || !self.live() {
            return None;
        }
        let mut item = tagLVITEMW {
            mask: 1,
            iItem: index,
            pszText: text.as_ptr().cast_mut(),
            ..Default::default()
        };
        if let Some(group) = group {
            item.mask |= 256;
            item.iGroupId = group
        }
        // SAFETY: LVM_INSERTITEMW copies the value and optional group ID.
        let row = unsafe { SendMessageW(self.grid, 4096 + 77, 0, &raw mut item as i64) } as i32;
        (row >= 0 && self.live()).then_some(row)
    }

    /// # Safety
    /// The caller retains the selected font until the list is destroyed
    /// or this operation replaces it. The dialog supplies a live base font.
    pub(crate) unsafe fn style_report(
        self,
        scale: i32,
        owned: &mut Option<crate::gdi::DrawingObject>,
    ) {
        if !self.live() {
            return;
        }
        let base = unsafe { SendMessageW(self.window.handle, 49, 0, 0) } as *mut c_void;
        if !self.live() {
            return;
        }
        // Return to the dialog font before releasing the previous one.
        unsafe { SendMessageW(self.grid, 48, base as u64, 0) };
        *owned = None;
        if !self.live() {
            return;
        }
        let mut font = tagLOGFONTW::default();
        if scale != 100
            && !base.is_null()
            && unsafe {
                GetObjectW(
                    base,
                    size_of::<tagLOGFONTW>() as i32,
                    (&raw mut font).cast(),
                )
            } != 0
        {
            font.lfHeight = MulDiv(font.lfHeight, scale, 100);
            *owned = crate::gdi::DrawingObject::from_logfont(font);
            if let Some(handle) = owned {
                unsafe { SendMessageW(self.grid, 48, handle.raw() as u64, 0) };
            }
        }
        if self.live() {
            // Full row selection, double buffering, drag headers and infotips.
            unsafe { SendMessageW(self.grid, 4096 + 54, 0, 32 | 65536 | 16 | 16384) };
        }
    }
}

pub(crate) struct ReportRedraw<'a>(ReportList<'a>);

impl Drop for ReportRedraw<'_> {
    fn drop(&mut self) {
        let list = self.0;
        if list.live() {
            // SAFETY: this guard disabled drawing on the very same list.
            unsafe {
                SendMessageW(list.grid, 11, 1, 0);
            }
            if list.live() {
                unsafe {
                    InvalidateRect(list.grid, null_mut(), 1);
                }
            }
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum ReportEvent {
    Return,
    Changed,
    EndEdit,
    Column(i32),
    Click { row: i32, column: i32, twice: bool },
    Key(u16),
}

impl<'a> ReportList<'a> {
    /// # Safety
    /// The resource provides a Unicode list view with this ID. Its control
    /// procedure must consume input strings and structures synchronously,
    /// without retaining addresses or replacing the child during a message.
    pub(crate) unsafe fn attach(window: DialogWindow<'a>, id: i32) -> Option<Self> {
        if !window.is_live() {
            return None;
        }
        let grid = unsafe { GetDlgItem(window.handle, id) };
        if grid.is_null() {
            return None;
        }
        let mut name = [0u16; 64];
        // SAFETY: the buffer holds the advertised number of UTF-16 units.
        let n = unsafe { GetClassNameW(grid, name.as_mut_ptr(), name.len() as i32) };
        if n <= 0 || wide_content(&name) != wide_content(wide_str!("SysListView32")) {
            return None;
        }
        Some(Self { window, id, grid })
    }
    pub(crate) fn live(self) -> bool {
        self.window.is_live() && unsafe { GetDlgItem(self.window.handle, self.id) } == self.grid
    }
    pub(crate) fn configure(self) {
        self.configure_grid(true);
    }
    pub(crate) fn configure_grid(self, grid_lines: bool) {
        if self.live() {
            // SAFETY: LVM_SETEXTENDEDLISTVIEWSTYLE takes two integers.
            unsafe {
                SendMessageW(
                    self.grid,
                    4096 + 54,
                    0,
                    i64::from(grid_lines) | 32 | 65536 | 16384,
                );
            }
        }
    }
    pub(crate) fn columns<const N: usize>(self, titles: [&[u16]; N], weights: [i32; N]) {
        if let Some(labels) = list_labels(titles).filter(|_| self.live()) {
            // SAFETY: all titles are terminated and live for this call.
            unsafe {
                set_columns_while(self.grid, &labels, &weights, || self.live());
            }
        }
    }
    pub(crate) fn refill(self) -> Option<ReportRedraw<'a>> {
        if !self.live() {
            return None;
        }
        // SAFETY: WM_SETREDRAW and LVM_DELETEALLITEMS take no pointers.
        unsafe {
            SendMessageW(self.grid, 11, 0, 0);
        }
        let redraw = ReportRedraw(self);
        if !self.live() {
            return None;
        }
        unsafe {
            SendMessageW(self.grid, 4096 + 9, 0, 0);
        }
        self.live().then_some(redraw)
    }
    pub(crate) fn insert<const N: usize>(self, values: [&[u16]; N], tag: i64) -> Option<i32> {
        let labels = list_labels(values)?;
        if !self.live() {
            return None;
        }
        // SAFETY: each call borrows only terminated local labels.
        let row = unsafe { insert_row_while(self.grid, &labels, Some(tag), || self.live()) };
        (row >= 0 && self.live()).then_some(row)
    }
    pub(crate) fn selected(self) -> Option<i32> {
        if !self.live() {
            return None;
        }
        // SAFETY: LVM_GETNEXTITEM searches from the start for a selected row.
        let row = unsafe { SendMessageW(self.grid, 4096 + 12, u64::MAX, 2) } as i32;
        (row >= 0 && self.live()).then_some(row)
    }
    pub(crate) fn tag(self, row: i32) -> Option<i64> {
        if row < 0 || !self.live() {
            return None;
        }
        // SAFETY: a synchronous read of the numeric list item data.
        let tag = unsafe { list_item_tag(self.grid, row)? };
        self.live().then_some(tag)
    }
    pub(crate) fn select(self, row: i32) {
        if row < 0 || !self.live() {
            return;
        }
        let mut item = tagLVITEMW {
            stateMask: 3,
            state: 3,
            ..Default::default()
        };
        // SAFETY: LVM_SETITEMSTATE copies only the state bits. Selection
        // mark and visibility take integer row numbers.
        unsafe {
            SendMessageW(self.grid, 4096 + 43, row as u64, &raw mut item as i64);
        }
        if self.live() {
            unsafe {
                SendMessageW(self.grid, 4096 + 67, 0, row as i64);
            }
        }
        if self.live() {
            unsafe {
                SendMessageW(self.grid, 4096 + 19, row as u64, 0);
            }
        }
    }
    /// Fixed column widths are measured in the dialog's original layout
    /// units. Only the checkbox style differs from a regular report.
    pub(crate) fn checked_columns<const N: usize>(
        self,
        titles: [&[u16]; N],
        widths: [i32; N],
        right: &[usize],
    ) -> bool {
        self.configure_checks(true);
        self.fixed_columns(titles, widths, right)
    }

    pub(crate) fn fixed_columns<const N: usize>(
        self,
        titles: [&[u16]; N],
        widths: [i32; N],
        right: &[usize],
    ) -> bool {
        let Some(labels) = list_labels(titles).filter(|_| self.live()) else {
            return false;
        };
        for (i, (title, width)) in labels.into_iter().zip(widths).enumerate() {
            if !self.live() {
                return false;
            }
            let mut r = tagRECT {
                right: width,
                ..Default::default()
            };
            // SAFETY: the current dialog maps a local RECT in place.
            if unsafe { MapDialogRect(self.window.handle, &mut r) } == 0 {
                return false;
            }
            let mut column = tagLVCOLUMNW {
                mask: 7,
                fmt: i32::from(right.contains(&i)),
                cx: r.right,
                pszText: title,
                ..Default::default()
            };
            // SAFETY: the list copies the column and terminated name now.
            if unsafe { SendMessageW(self.grid, 4096 + 97, i as u64, &raw mut column as i64) } < 0 {
                return false;
            }
        }
        self.live()
    }
    pub(crate) fn pause_drawing(self) -> Option<ReportRedraw<'a>> {
        if !self.live() || unsafe { IsWindowVisible(self.grid) } == 0 {
            return None;
        }
        // SAFETY: the guard restores WM_SETREDRAW when the list is visible.
        // Turning redraw on for an initially hidden list would show it.
        unsafe {
            SendMessageW(self.grid, 11, 0, 0);
        }
        Some(ReportRedraw(self))
    }
    pub(crate) fn set_cell(self, row: i32, column: i32, text: &[u16]) {
        if row < 0 || column < 0 || !text.contains(&0) || !self.live() {
            return;
        }
        let mut cell = tagLVITEMW {
            iSubItem: column,
            pszText: text.as_ptr().cast_mut(),
            ..Default::default()
        };
        // SAFETY: the list copies a terminated string during LVM_SETITEMTEXTW.
        unsafe {
            SendMessageW(self.grid, 4096 + 116, row as u64, &raw mut cell as i64);
        }
    }
    fn state(self, row: i32, mask: u32) -> u32 {
        if row < 0 || !self.live() {
            return 0;
        }
        // SAFETY: LVM_GETITEMSTATE takes two integers.
        unsafe { SendMessageW(self.grid, 4096 + 44, row as u64, i64::from(mask)) as u32 }
    }
    fn set_state(self, row: i32, mask: u32, value: u32) {
        if !self.live() {
            return;
        }
        let mut item = tagLVITEMW {
            stateMask: mask,
            state: value,
            ..Default::default()
        };
        // SAFETY: LVM_SETITEMSTATE copies the state. Row -1 means all rows.
        unsafe {
            SendMessageW(self.grid, 4096 + 43, row as u64, &raw mut item as i64);
        }
    }
    pub(crate) fn check_row(self, row: i32, checked: bool) {
        if row >= 0 {
            self.set_state(row, 0xf000, if checked { 2 << 12 } else { 1 << 12 })
        }
    }
    pub(crate) fn mark_all(self, selected: bool) {
        self.set_state(-1, 2, if selected { 2 } else { 0 })
    }
    pub(crate) fn mark(self, row: i32) {
        if row >= 0 {
            self.set_state(row, 2, 2)
        }
    }
    pub(crate) fn focus_row(self, row: i32) {
        if row < 0 {
            return;
        }
        if self.state(row, 2) == 0 {
            self.set_state(-1, 2, 0)
        }
        self.set_state(row, 3, 3)
    }
    fn next(self, row: i32, flags: i64) -> Option<i32> {
        if !self.live() {
            return None;
        }
        // SAFETY: LVM_GETNEXTITEM uses the previous index and a state mask.
        let found = unsafe { SendMessageW(self.grid, 4096 + 12, row as u64, flags) } as i32;
        (found > row && self.live()).then_some(found)
    }
    pub(crate) fn focused(self) -> Option<i32> {
        self.next(-1, 1)
    }
    pub(crate) fn column_order(self, count: usize) -> Option<Vec<i32>> {
        if !(1..=i32::MAX as usize).contains(&count) || !self.live() {
            return None;
        }
        // SAFETY: LVM_GETHEADER returns the report's header. The count
        // query takes no pointers and runs on the same UI thread.
        let header = unsafe { SendMessageW(self.grid, 4096 + 31, 0, 0) } as *mut c_void;
        if header.is_null()
            || !self.live()
            || unsafe { SendMessageW(header, 4608, 0, 0) } != count as i64
        {
            return None;
        }
        let mut order = vec![-1i32; count];
        if !self.live() {
            return None;
        }
        // SAFETY: LVM_GETCOLUMNORDERARRAY writes count integers into the
        // supplied storage before returning. Check the live dialog again.
        let copied = unsafe {
            SendMessageW(
                self.grid,
                4096 + 59,
                count as u64,
                order.as_mut_ptr() as i64,
            )
        };
        (copied != 0 && self.live()).then_some(order)
    }

    pub(crate) fn selections(self) -> impl Iterator<Item = i32> + 'a {
        std::iter::successors(self.selected(), move |&i| self.next(i, 2))
    }
    /// # Safety
    /// The argument must be the complete live NMLISTVIEW from this
    /// control's LVN_ITEMCHANGED notification.
    pub(crate) unsafe fn state_change(self, lp: i64) -> Option<(i32, bool, Option<bool>)> {
        if lp == 0 {
            return None;
        }
        let lv = lp as *const tagNMLISTVIEW;
        // SAFETY: copy the notification before any further window messages.
        let (row, old, new) = unsafe { ((*lv).iItem, (*lv).uOldState, (*lv).uNewState) };
        if row < 0 {
            return None;
        }
        let changed = old ^ new;
        let checked = if changed & 0xf000 != 0 {
            let image = self.state(row, 0xf000) >> 12;
            (1..=2).contains(&image).then_some(image == 2)
        } else {
            None
        };
        Some((row, changed & 2 != 0, checked))
    }

    pub(crate) fn focus(self) {
        if self.live() {
            unsafe {
                SetFocus(self.grid);
            }
        }
    }
    /// # Safety
    /// This is the original WM_NOTIFY data from a control on this thread.
    /// The notification code determines the payload type.
    pub(crate) unsafe fn event(self, wp: u64, lp: i64) -> Option<ReportEvent> {
        if wp != self.id as u64 || lp == 0 || !self.live() {
            return None;
        }
        let hdr = lp as *const tagNMHDR;
        // SAFETY: the common header may be part of a packed NMLVKEYDOWN.
        // Copy the identifying fields before any further window messages.
        let (sender, id, code) = unsafe {
            (
                (&raw const (*hdr).hwndFrom).read_unaligned(),
                (&raw const (*hdr).idFrom).read_unaligned(),
                (&raw const (*hdr).code).read_unaligned() as i32,
            )
        };
        if sender != self.grid || id != wp {
            return None;
        }
        match code {
            -101 => Some(ReportEvent::Changed),
            -4 => Some(ReportEvent::Return),
            -180 => Some(ReportEvent::EndEdit),
            -108 => {
                // SAFETY: LVN_COLUMNCLICK supplies a live NMLISTVIEW.
                // Return only the integer, never a reference to the notification.
                let column = unsafe {
                    (&raw const (*(lp as *const tagNMLISTVIEW)).iSubItem).read_unaligned()
                };
                (column >= 0).then_some(ReportEvent::Column(column))
            }
            -2 | -3 => {
                let a = lp as *const tagNMITEMACTIVATE;
                let (row, column) = unsafe { ((*a).iItem, (*a).iSubItem) };
                (row >= 0).then_some(ReportEvent::Click {
                    row,
                    column,
                    twice: code == -3,
                })
            }
            -155 => Some(ReportEvent::Key(unsafe {
                (*(lp as *const tagLVKEYDOWN)).wVKey
            })),
            _ => None,
        }
    }
}

/// Until the ownership transfer to a list view succeeds, these images
/// belong to the dialog that is preparing the rows.
pub(crate) struct ReportImages(std::ptr::NonNull<c_void>);

impl ReportImages {
    pub(crate) fn icons(side: i32, capacity: i32) -> Option<Self> {
        if !(1..=1024).contains(&side)
            || !(1..=4096).contains(&capacity)
            || i64::from(side) * i64::from(side) * i64::from(capacity) > 16_777_216
        {
            return None;
        }
        // SAFETY: allocate an independent 24-bit image list with no mask.
        std::ptr::NonNull::new(unsafe { ImageList_Create(side, side, 24, capacity, 1) }).map(Self)
    }

    pub(crate) fn push_icon(&mut self, bitmap: OwnedBitmap) -> i32 {
        // SAFETY: the source has been deselected. The list copies its pixels.
        unsafe { ImageList_Add(self.0.as_ptr(), bitmap.handle(), null_mut()) }
    }

    pub(crate) fn masked(side: i32, capacity: i32) -> Option<Self> {
        if !(1..=112).contains(&side) || !(0..=4096).contains(&capacity) {
            return None;
        }
        // SAFETY: independent color and transparency mask storage.
        std::ptr::NonNull::new(unsafe { ImageList_Create(side, side, 24 | 1, capacity, 4) })
            .map(Self)
    }

    pub(crate) fn add(&mut self, bitmap: OwnedBitmap, mask: u32) -> i32 {
        // SAFETY: the bitmap has been deselected, and can be modified while
        // building its mask. The image list retains only a copy.
        unsafe { ImageList_AddMasked(self.0.as_ptr(), bitmap.handle(), mask) }
    }
}

impl Drop for ReportImages {
    fn drop(&mut self) {
        // SAFETY: a transferred image list is never released here.
        unsafe {
            ImageList_Destroy(self.0.as_ptr());
        }
    }
}

impl ReportList<'_> {
    /// # Safety
    /// Use on a newly created list, with the standard LVM_SETIMAGELIST
    /// implementation and no subclass that can block the transfer.
    pub(crate) unsafe fn take_images(self, images: ReportImages) -> bool {
        unsafe { self.transfer_images(images, 1) }
    }

    /// # Safety
    /// Use on a new, standard icon view that owns its normal image list.
    pub(crate) unsafe fn take_icons(self, images: ReportImages, side: u16) -> bool {
        if !self.live() || side == 0 || side > 1024 {
            return false;
        }
        // SAFETY: double buffering and label tips use a scalar style mask.
        unsafe {
            SendMessageW(self.grid, 4096 + 54, 0, 65536 | 16384);
        }
        if !unsafe { self.transfer_images(images, 0) } {
            return false;
        }
        let n = i64::from(side);
        let spacing = (n * 17 / 10) | ((n * 16 / 10) << 16);
        // SAFETY: both dimensions fit the packed icon spacing fields.
        unsafe {
            SendMessageW(self.grid, 4096 + 53, 0, spacing);
        }
        self.live()
    }

    unsafe fn transfer_images(self, images: ReportImages, slot: u64) -> bool {
        if !self.live() {
            return false;
        }
        // SAFETY: a list without LVS_SHAREIMAGELISTS destroys the images
        // when it is destroyed. Do not take over an existing list.
        if unsafe { GetWindowLongPtrW(self.grid, -16) } & 0x40 != 0
            || unsafe { SendMessageW(self.grid, 4096 + 2, slot, 0) } != 0
            || !self.live()
        {
            return false;
        }
        let raw = images.0.as_ptr();
        std::mem::forget(images);
        // SAFETY: ownership passes at entry. Even a synchronous close can
        // dispose of the list before this message returns.
        unsafe {
            SendMessageW(self.grid, 4096 + 3, slot, raw as i64);
        }
        self.live()
    }

    pub(crate) fn align_numbers(self, columns: std::ops::Range<usize>) {
        let mut format = tagLVCOLUMNW {
            mask: 1,
            fmt: 1,
            ..Default::default()
        };
        for index in columns {
            if !self.live() {
                return;
            }
            // SAFETY: LVM_SETCOLUMNW copies only the right alignment flag.
            unsafe {
                SendMessageW(self.grid, 4096 + 96, index as u64, &raw mut format as i64);
            }
        }
    }

    pub(crate) fn set_column(self, index: i32, name: &[u16]) {
        if index < 0 || !self.live() || !name.contains(&0) {
            return;
        }
        let mut column = tagLVCOLUMNW {
            mask: 4,
            pszText: name.as_ptr().cast_mut(),
            ..Default::default()
        };
        // SAFETY: LVM_SETCOLUMNW copies the terminated header synchronously.
        unsafe {
            SendMessageW(self.grid, 4096 + 96, index as u64, &raw mut column as i64);
        }
    }

    pub(crate) fn insert_icon(self, row: i32, label: &[u16], image: i32, tag: i64) -> Option<i32> {
        if row < 0 || !self.live() || !label.contains(&0) {
            return None;
        }
        let mut entry = tagLVITEMW {
            mask: 1 | 2 | 4,
            iItem: row,
            pszText: label.as_ptr().cast_mut(),
            iImage: image,
            lParam: tag,
            ..Default::default()
        };
        // SAFETY: LVM_INSERTITEMW stores its own label and numeric data.
        let added = unsafe { SendMessageW(self.grid, 4096 + 77, 0, &raw mut entry as i64) } as i32;
        (added >= 0 && self.live()).then_some(added)
    }

    pub(crate) fn client_width(self) -> Option<i32> {
        if !self.live() {
            return None;
        }
        let mut rect = tagRECT::default();
        // SAFETY: this live child writes only the local rectangle.
        (unsafe { GetClientRect(self.grid, &mut rect) } != 0 && self.live())
            .then(|| rect.right.saturating_sub(rect.left))
    }

    pub(crate) fn column_width(self, index: usize, pixels: i32) {
        if self.live() {
            let width = pixels.clamp(0, i32::from(u16::MAX));
            // SAFETY: LVM_SETCOLUMNWIDTH uses two scalar values.
            unsafe { SendMessageW(self.grid, 4096 + 30, index as u64, i64::from(width)) };
        }
    }

    pub(crate) fn row_checked(self, row: i32) -> bool {
        self.state(row, 0xf000) >> 12 == 2
    }

    pub(crate) fn configure_checks(self, grid_lines: bool) {
        if self.live() {
            // SAFETY: only scalar flags for the extended report styles.
            unsafe {
                SendMessageW(
                    self.grid,
                    4096 + 54,
                    0,
                    i64::from(grid_lines) | 4 | 32 | 65536 | 16384,
                );
            }
        }
    }
}

impl DialogWindow<'_> {
    /// # Safety
    /// Use only for a WM_DRAWITEM notification from a control in this
    /// dialog. The DC and control handles expire when the callback returns.
    pub(crate) unsafe fn draw_item(self, wp: u64, lp: i64) -> Option<tagDRAWITEMSTRUCT> {
        let id = i32::try_from(wp).ok()?;
        if id <= 0 || lp == 0 || !self.is_live() {
            return None;
        }
        // SAFETY: the owner receives DRAWITEMSTRUCT by pointer, not by value.
        let info = unsafe { (lp as *const tagDRAWITEMSTRUCT).read_unaligned() };
        if info.CtlID != id as u32 || info.hDC.is_null() || info.hwndItem.is_null() {
            return None;
        }
        let child = unsafe { GetDlgItem(self.handle, id) };
        (self.is_live() && child == info.hwndItem).then_some(info)
    }

    pub(crate) fn capture_child(self, id: i32) -> bool {
        if !self.is_live() {
            return false;
        }
        // SAFETY: the child is owned by this dialog's UI thread.
        // SetCapture can trigger window destruction or another capture.
        let child = unsafe { GetDlgItem(self.handle, id) };
        if child.is_null() {
            return false;
        }
        unsafe { SetCapture(child) };
        self.is_live() && unsafe { GetDlgItem(self.handle, id) == child && GetCapture() == child }
    }

    pub(crate) fn release_child(self, id: i32) {
        if !self.is_live() {
            return;
        }
        // SAFETY: never release another window's capture. No handle
        // is used after ReleaseCapture dispatches WM_CAPTURECHANGED.
        let child = unsafe { GetDlgItem(self.handle, id) };
        if !child.is_null() && unsafe { GetCapture() } == child {
            unsafe { ReleaseCapture() };
        }
    }

    pub(crate) fn child_point(self, id: i32, mut screen: tagPOINT) -> Option<tagPOINT> {
        if !self.is_live() {
            return None;
        }
        // SAFETY: the live dialog supplies the child. Windows writes the
        // converted coordinates into this one local point.
        let child = unsafe { GetDlgItem(self.handle, id) };
        if child.is_null() || unsafe { ScreenToClient(child, &mut screen) } == 0 || !self.is_live()
        {
            return None;
        }
        Some(screen)
    }

    pub(crate) fn child_screen_rect(self, id: i32) -> Option<tagRECT> {
        if !self.is_live() {
            return None;
        }
        // SAFETY: the child belongs to this live dialog. Windows fills
        // a local rectangle synchronously in screen coordinates.
        let child = unsafe { GetDlgItem(self.handle, id) };
        let mut rect = tagRECT::default();
        if child.is_null() || unsafe { GetWindowRect(child, &mut rect) } == 0 || !self.is_live() {
            return None;
        }
        Some(rect)
    }

    pub(crate) fn child_client(self, id: i32) -> Option<tagRECT> {
        if !self.is_live() {
            return None;
        }
        // SAFETY: the live dialog identifies its child. Windows writes
        // only this local rectangle and does not keep its address.
        let child = unsafe { GetDlgItem(self.handle, id) };
        let mut rect = tagRECT::default();
        if child.is_null() || unsafe { GetClientRect(child, &mut rect) } == 0 || !self.is_live() {
            return None;
        }
        Some(rect)
    }

    pub(crate) fn focus_child(self, id: i32) {
        self.focus_edit(id, false);
    }

    pub(crate) fn invalidate_child(self, id: i32) {
        if !self.is_live() {
            return;
        }
        // SAFETY: never invalidate a null window (all desktops).
        let child = unsafe { GetDlgItem(self.handle, id) };
        if !child.is_null() && self.is_live() {
            unsafe {
                InvalidateRect(child, null_mut(), 0);
            }
        }
    }

    /// # Safety
    /// The named Unicode edit must copy cue text before returning.
    pub(crate) unsafe fn edit_cue(self, id: i32, text: &[u16]) {
        if self.is_live() && text.contains(&0) {
            // SAFETY: EM_SETCUEBANNER receives a terminated wide string.
            unsafe {
                SendDlgItemMessageW(self.handle, id, 5376 + 1, 0, text.as_ptr() as i64);
            }
        }
    }
}

impl DialogWindow<'_> {
    fn combo_handle(self, id: i32) -> Option<*mut c_void> {
        if !self.is_live() {
            return None;
        }
        let combo = unsafe { GetDlgItem(self.handle, id) };
        if combo.is_null() {
            return None;
        }
        let mut class = [0u16; 32];
        // SAFETY: read a class name into a local buffer. Owner-drawn combo
        // boxes without CBS_HASSTRINGS retain item data instead of copying.
        let n = unsafe { GetClassNameW(combo, class.as_mut_ptr(), class.len() as i32) };
        let style = unsafe { GetWindowLongPtrW(combo, -16) };
        if n <= 0
            || wide_content(&class) != wide_content(wide_str!("ComboBox"))
            || (style & (16 | 32) != 0 && style & 512 == 0)
        {
            return None;
        }
        Some(combo)
    }
    pub(crate) fn combo<'a>(
        self,
        id: i32,
        labels: impl IntoIterator<Item = &'a [u16]>,
        selected: i32,
    ) -> Option<()> {
        let combo = self.combo_handle(id)?;
        // SAFETY: the string combo copies each label during CB_ADDSTRING.
        // Reset and selection can synchronously notify the owner.
        unsafe {
            SendMessageW(combo, 331, 0, 0);
        }
        for (index, label) in labels.into_iter().enumerate() {
            if !label.contains(&0) || self.combo_handle(id)? != combo {
                return None;
            }
            let i = unsafe { SendMessageW(combo, 323, 0, label.as_ptr() as i64) };
            if usize::try_from(i).ok()? != index {
                return None;
            }
        }
        if self.combo_handle(id)? != combo {
            return None;
        }
        unsafe {
            SendMessageW(combo, 334, selected as u64, 0);
        }
        self.is_live().then_some(())
    }
    pub(crate) fn select_combo(self, id: i32, index: i32) {
        if let Some(combo) = self.combo_handle(id) {
            // SAFETY: CB_SETCURSEL only copies the numeric row index.
            unsafe { SendMessageW(combo, 334, index as u64, 0) };
        }
    }

    pub(crate) fn combo_index(self, id: i32) -> Option<i32> {
        let combo = self.combo_handle(id)?;
        // SAFETY: CB_GETCURSEL returns a numeric index, or -1.
        let index = unsafe { SendMessageW(combo, 327, 0, 0) } as i32;
        (index >= 0 && self.is_live()).then_some(index)
    }

    pub(crate) fn checked(self, id: i32) -> bool {
        if !self.is_live() {
            return false;
        }
        // SAFETY: BM_GETCHECK only queries the button's state.
        let state = unsafe { IsDlgButtonChecked(self.handle, id) };
        state == 1 && self.is_live()
    }
    pub(crate) fn check(self, id: i32, value: bool) {
        if self.is_live() {
            // SAFETY: BM_SETCHECK takes a scalar state.
            unsafe {
                CheckDlgButton(self.handle, id, u32::from(value));
            }
        }
    }
    pub(crate) fn set_integer(self, id: i32, value: u32) {
        if self.is_live() {
            // SAFETY: Windows formats the unsigned value synchronously.
            unsafe {
                SetDlgItemInt(self.handle, id, value, 0);
            }
        }
    }
    pub(crate) fn integer(self, id: i32) -> Option<u32> {
        if !self.is_live() {
            return None;
        }
        let mut ok = 0;
        // SAFETY: the local flag remains live until the synchronous return.
        let value = unsafe { GetDlgItemInt(self.handle, id, &mut ok, 0) };
        (ok != 0 && self.is_live()).then_some(value)
    }
    pub(crate) fn edit_limit(self, id: i32, len: u16) {
        if self.is_live() {
            // SAFETY: EM_SETLIMITTEXT carries the limit as an integer.
            unsafe {
                SendDlgItemMessageW(self.handle, id, 197, u64::from(len), 0);
            }
        }
    }
    /// A window timer sends WM_TIMER only to this dialog. Its lifetime
    /// also ends automatically if the window is destroyed by a nested call.
    pub(crate) fn restart_timer(self, id: u64, ms: u32) -> bool {
        if !self.is_live() {
            return false;
        }
        // SAFETY: the timer has a live owner and no callback address.
        unsafe { SetTimer(self.handle, id, ms, None) != 0 }
    }
    pub(crate) fn stop_timer(self, id: u64) {
        if self.is_live() {
            // SAFETY: no callback or external storage is attached.
            unsafe {
                KillTimer(self.handle, id);
            }
        }
    }

    /// Reject truncated and malformed UTF-16, including text set by other
    /// window messages that bypass the edit control's keyboard limit.
    pub(crate) fn read_exact_child(self, id: i32, buf: &mut [u16]) -> Option<std::ffi::CString> {
        let text = self.read_child(id, buf)?;
        // SAFETY: read_child verified the registration after its message.
        let child = unsafe { GetDlgItem(self.handle, id) };
        if child.is_null() {
            return None;
        }
        // SAFETY: no writable pointers are passed to this synchronous query.
        let length = usize::try_from(unsafe { GetWindowTextLengthW(child) }).ok()?;
        if !self.is_live() || text.len() != length {
            return None;
        }
        std::ffi::CString::new(String::from_utf16(text).ok()?).ok()
    }

    pub(crate) fn read_child<'a>(self, id: i32, buf: &'a mut [u16]) -> Option<&'a [u16]> {
        if !self.is_live() || buf.is_empty() {
            return None;
        }
        let size = i32::try_from(buf.len()).ok()?;
        // SAFETY: the size includes space for the terminator. The child
        // copies its text to our buffer before returning.
        let len = unsafe { GetDlgItemTextW(self.handle, id, buf.as_mut_ptr(), size) };
        if !self.is_live() {
            return None;
        }
        buf.get(..usize::try_from(len).ok()?)
    }

    pub(crate) fn show_child(self, id: i32) {
        if !self.is_live() {
            return;
        }
        // SAFETY: Show this dialog's child without activating the window.
        let child = unsafe { GetDlgItem(self.handle, id) };
        if !child.is_null() {
            unsafe { ShowWindow(child, 8) };
        }
    }

    pub(crate) fn reply(self, result: i64) {
        if self.is_live() {
            // SAFETY: DWLP_MSGRESULT belongs to the currently registered dialog.
            unsafe { SetWindowLongPtrW(self.handle, 0, result) };
        }
    }

    pub(crate) fn hide_child(self, id: i32) {
        if !self.is_live() {
            return;
        }
        // SAFETY: the child belongs to this registered dialog. ShowWindow
        // may synchronously close it, so do not retain the child handle.
        let child = unsafe { GetDlgItem(self.handle, id) };
        if !child.is_null() {
            unsafe { ShowWindow(child, 0) };
        }
    }

    pub(crate) fn child_enabled(self, id: i32) -> bool {
        if !self.is_live() {
            return false;
        }
        // SAFETY: query a child of the current dialog, with no retained handle.
        let child = unsafe { GetDlgItem(self.handle, id) };
        !child.is_null() && unsafe { IsWindowEnabled(child) != 0 }
    }

    pub(crate) fn default_button(self, id: u16) {
        if self.is_live() {
            // SAFETY: DM_SETDEFID receives only the numeric button ID.
            unsafe {
                SendMessageW(self.handle, 1024 + 1, u64::from(id), 0);
            }
        }
    }

    pub(crate) fn enable_child(self, id: i32, on: bool) {
        if !self.is_live() {
            return;
        }
        // SAFETY: use only an existing child of the registered host.
        let child = unsafe { GetDlgItem(self.handle, id) };
        if self.is_live() && !child.is_null() {
            unsafe {
                EnableWindow(child, i32::from(on));
            }
        }
    }
    pub(crate) fn try_child_text(self, id: i32, text: &[u16]) -> bool {
        if !self.is_live() || !text.contains(&0) {
            return false;
        }
        // SAFETY: the control synchronously copies the terminated input.
        let ok = unsafe { SetDlgItemTextW(self.handle, id, text.as_ptr().cast_mut()) };
        ok != 0 && self.is_live()
    }

    pub(crate) fn child_text(self, id: i32, text: &[u16]) {
        self.try_child_text(id, text);
    }

    pub(crate) fn title(self, text: &[u16]) {
        if self.is_live() && text.contains(&0) {
            // SAFETY: Windows copies the terminated caption synchronously.
            unsafe {
                SetWindowTextW(self.handle, text.as_ptr().cast_mut());
            }
        }
    }

    /// # Safety
    /// The child must be a standard Unicode edit control that consumes
    /// EM_REPLACESEL text synchronously without retaining the pointer.
    pub(crate) unsafe fn insert_text(self, id: i32, text: &[u16]) {
        if self.is_live() && text.contains(&0) {
            unsafe {
                SendDlgItemMessageW(self.handle, id, 194, 1, text.as_ptr() as i64);
            }
        }
    }

    pub(crate) fn focus_edit(self, id: i32, select_all: bool) {
        if !self.is_live() {
            return;
        }
        // SAFETY: only the live child may receive focus. Setting focus
        // can dispatch a nested message, so recheck before selection.
        let child = unsafe { GetDlgItem(self.handle, id) };
        if child.is_null() {
            return;
        }
        unsafe {
            SetFocus(child);
        }
        if select_all && self.is_live() && unsafe { GetDlgItem(self.handle, id) } == child {
            // SAFETY: EM_SETSEL takes two offsets in the edit control.
            unsafe {
                SendMessageW(child, 177, 0, -1);
            }
        }
    }

    pub(crate) fn edit_modified(self, id: i32) -> bool {
        if !self.is_live() {
            return false;
        }
        // SAFETY: EM_GETMODIFY returns the edit control's scalar flag.
        let changed = unsafe { SendDlgItemMessageW(self.handle, id, 184, 0, 0) };
        self.is_live() && changed != 0
    }

    pub(crate) fn mark_edited(self, id: i32, modified: bool) {
        if self.is_live() {
            // SAFETY: EM_SETMODIFY takes only a boolean value.
            unsafe {
                SendDlgItemMessageW(self.handle, id, 185, u64::from(modified), 0);
            }
        }
    }

    pub(crate) fn end(self, accepted: bool) {
        self.end_with(i64::from(accepted));
    }

    pub(crate) fn end_with(self, result: i64) {
        if self.is_live() {
            // SAFETY: only the active dialog can end its own modal call.
            unsafe {
                EndDialog(self.handle, result);
            }
        }
    }
}

/// The slider is bound to the same dialog ticket and control ID for
/// each callback. No cached handle is used after returning to the host.
#[derive(Clone, Copy)]
pub(crate) struct DialogSlider<'a> {
    window: DialogWindow<'a>,
    id: i32,
    bar: *mut c_void,
}

impl<'a> DialogSlider<'a> {
    /// # Safety
    /// The dialog resource must provide a standard trackbar here. It
    /// receives only the scalar TBM messages specified by that class.
    pub(crate) unsafe fn attach(window: DialogWindow<'a>, id: i32) -> Option<Self> {
        if !window.is_live() {
            return None;
        }
        // SAFETY: the binding is valid for this dialog dispatch.
        let bar = unsafe { GetDlgItem(window.handle, id) };
        if bar.is_null() {
            return None;
        }
        let mut class = [0u16; 32];
        // SAFETY: the buffer size counts UTF-16 units including the terminator.
        let count = unsafe { GetClassNameW(bar, class.as_mut_ptr(), class.len() as i32) };
        if count <= 0 || wide_content(&class) != wide_content(wide_str!("msctls_trackbar32")) {
            return None;
        }
        Some(Self { window, id, bar })
    }

    fn live(self) -> bool {
        self.window.is_live() && unsafe { GetDlgItem(self.window.handle, self.id) } == self.bar
    }

    pub(crate) fn range(self, low: i16, high: i16, ticks: u16) {
        if self.live() {
            let pair = u32::from(low as u16) | (u32::from(high as u16) << 16);
            // SAFETY: TBM_SETRANGE packs signed 16-bit bounds into LPARAM.
            unsafe {
                SendMessageW(self.bar, 1024 + 6, 1, i64::from(pair));
            }
        }
        if self.live() {
            // SAFETY: TBM_SETTICFREQ takes a scalar frequency.
            unsafe {
                SendMessageW(self.bar, 1024 + 20, u64::from(ticks), 0);
            }
        }
    }

    pub(crate) fn page_size(self, step: u16) {
        if self.live() {
            // SAFETY: TBM_SETPAGESIZE receives a scalar step in LPARAM.
            unsafe {
                SendMessageW(self.bar, 1024 + 21, 0, i64::from(step));
            }
        }
    }

    pub(crate) fn set(self, value: i32) {
        if self.live() {
            // SAFETY: TBM_SETPOS redraws the current control synchronously.
            unsafe {
                SendMessageW(self.bar, 1024 + 5, 1, i64::from(value));
            }
        }
    }

    /// Timeline ranges can exceed the packed 16-bit TBM_SETRANGE bounds.
    pub(crate) fn timeline(self, max: i32, marks: impl IntoIterator<Item = i32>) {
        if !self.live() || max < 1 {
            return;
        }
        // SAFETY: these trackbar messages accept only scalar positions.
        unsafe {
            SendMessageW(self.bar, 1024 + 8, 0, i64::from(max));
        }
        if !self.live() {
            return;
        }
        unsafe {
            SendMessageW(self.bar, 1024 + 9, 0, 0);
        }
        for tick in marks {
            if !self.live() {
                break;
            }
            if (0..=max).contains(&tick) {
                unsafe {
                    SendMessageW(self.bar, 1024 + 4, 0, i64::from(tick));
                }
            }
        }
    }

    pub(crate) fn position_from(self, source: i64) -> Option<i32> {
        if source as *mut c_void != self.bar || !self.live() {
            return None;
        }
        // SAFETY: TBM_GETPOS only reads the current position.
        let value = unsafe { SendMessageW(self.bar, 1024, 0, 0) } as i32;
        self.live().then_some(value)
    }
}

/// A string list box. Windows can sort its rows. The
/// item data identifies a position in the caller's current population.
#[derive(Clone, Copy)]
pub(crate) struct TextList<'a> {
    window: DialogWindow<'a>,
    id: i32,
    handle: *mut c_void,
}

enum ListAction {
    Redraw(bool),
    Reset,
    Current,
    Read(u64),
    Tag(u64, i64),
    Select(u64),
    Top,
    Scroll(u64),
    Caret,
    MoveCaret(u64),
    Marked(u64),
    Mark(i64),
}

struct ListRedraw<'a>(TextList<'a>);
impl Drop for ListRedraw<'_> {
    fn drop(&mut self) {
        let list = self.0;
        let _ = list.send(ListAction::Redraw(true));
        if list.live() {
            // SAFETY: redraw this same list only, with no borrowed rectangle.
            unsafe {
                InvalidateRect(list.handle, null_mut(), 1);
            }
        }
    }
}

impl<'a> TextList<'a> {
    /// # Safety
    /// The resource uses a standard Unicode list that copies strings
    /// synchronously. Do not replace its procedure or destroy and recreate
    /// the child during an operation.
    pub(crate) unsafe fn attach(window: DialogWindow<'a>, id: i32) -> Option<Self> {
        unsafe { Self::checked(window, id, false) }
    }
    /// # Safety
    /// Same lifetime and message requirements as attach. This list must
    /// support a set of selected rows and a separate caret.
    pub(crate) unsafe fn multiple(window: DialogWindow<'a>, id: i32) -> Option<Self> {
        unsafe { Self::checked(window, id, true) }
    }

    unsafe fn checked(window: DialogWindow<'a>, id: i32, multiple: bool) -> Option<Self> {
        if !window.is_live() {
            return None;
        }
        let handle = unsafe { GetDlgItem(window.handle, id) };
        if handle.is_null() {
            return None;
        }
        let mut class = [0u16; 32];
        // SAFETY: class is writable for the advertised capacity.
        let n = unsafe { GetClassNameW(handle, class.as_mut_ptr(), class.len() as i32) };
        let style = unsafe { GetWindowLongPtrW(handle, -16) };
        if n <= 0
            || wide_content(&class) != wide_content(wide_str!("ListBox"))
            || style & 8192 != 0
            || (style & (8 | 2048) != 0) != multiple
            || (style & (16 | 32) != 0 && style & 64 == 0)
        {
            return None;
        }
        Some(Self { window, id, handle })
    }

    fn live(self) -> bool {
        self.window.is_live() && unsafe { GetDlgItem(self.window.handle, self.id) } == self.handle
    }

    fn send(self, action: ListAction) -> Option<i64> {
        let (msg, wp, lp) = match action {
            ListAction::Redraw(enabled) => (11, u64::from(enabled), 0),
            ListAction::Reset => (388, 0, 0),
            ListAction::Current => (392, 0, 0),
            ListAction::Read(row) => (409, row, 0),
            ListAction::Tag(row, tag) => (410, row, tag),
            ListAction::Select(row) => (390, row, 0),
            ListAction::Top => (398, 0, 0),
            ListAction::Scroll(row) => (407, row, 0),
            ListAction::Caret => (415, 0, 0),
            ListAction::MoveCaret(row) => (414, row, 0),
            ListAction::Marked(row) => (391, row, 0),
            ListAction::Mark(row) => (389, 1, row),
        };
        if !self.live() {
            return None;
        }
        // SAFETY: private callers pass only scalar list messages and
        // WM_SETREDRAW. Pointer-bearing messages are issued separately.
        let reply = unsafe { SendMessageW(self.handle, msg, wp, lp) };
        self.live().then_some(reply)
    }

    /// Read a list in insertion order. Multi-select list boxes use
    /// LB_GETSEL for the flags and an independent caret position.
    pub(crate) fn selection(self, len: usize) -> Option<usize> {
        let i = usize::try_from(self.send(ListAction::Current)?).ok()?;
        (i < len).then_some(i)
    }
    pub(crate) fn select_index(self, index: usize) -> bool {
        index < i32::MAX as usize
            && self.send(ListAction::Select(index as u64)) == Some(index as i64)
    }

    pub(crate) fn marks(self, flags: &mut [bool]) -> Option<i32> {
        flags.fill(false);
        for (i, mark) in flags.iter_mut().enumerate() {
            let selected = self.send(ListAction::Marked(i as u64))?;
            if selected < 0 {
                return None;
            }
            *mark = selected > 0
        }
        let index = i32::try_from(self.send(ListAction::Caret)?).ok()?;
        Some(if (index as usize) < flags.len() {
            index
        } else {
            -1
        })
    }

    /// Supply one stack label at a time. These two lists use model order,
    /// so a failed or reordered insert must stop the update.
    pub(crate) fn rebuild_ordered<const N: usize>(
        self,
        count: usize,
        mut label: impl FnMut(usize) -> [u16; N],
        selected: Option<i32>,
        marks: Option<&[bool]>,
    ) -> Option<()> {
        if count > i32::MAX as usize {
            return None;
        }
        let top = self.send(ListAction::Top)?;
        self.send(ListAction::Redraw(false))?;
        let _guard = ListRedraw(self);
        self.send(ListAction::Reset)?;
        for i in 0..count {
            let value = label(i);
            if !self.live() || !value.contains(&0) {
                return None;
            }
            // SAFETY: the control copies the terminated string before return.
            let pos = unsafe { SendMessageW(self.handle, 384, 0, value.as_ptr() as i64) };
            if usize::try_from(pos).ok() != Some(i) {
                return None;
            }
        }
        if top > 0 {
            self.send(ListAction::Scroll(top as u64))?;
        }
        let selected = selected.filter(|&i| (i as usize) < count);
        if let Some(flags) = marks {
            for (i, &on) in flags.iter().take(count).enumerate() {
                if on {
                    self.send(ListAction::Mark(i as i64))?;
                }
            }
            if let Some(i) = selected {
                self.send(ListAction::MoveCaret(i as u64))?;
            }
        } else if let Some(i) = selected {
            self.send(ListAction::Select(i as u64))?;
        }
        Some(())
    }

    pub(crate) fn selected(self, generation: u32, len: usize) -> Option<usize> {
        let row = u64::try_from(self.send(ListAction::Current)?).ok()?;
        control_index(self.send(ListAction::Read(row))?, generation, len)
    }

    pub(crate) fn refill<'s>(
        self,
        labels: impl IntoIterator<Item = &'s [u16]>,
        generation: u32,
        selected: Option<usize>,
    ) -> Option<()> {
        self.send(ListAction::Redraw(false))?;
        let _redraw = ListRedraw(self);
        self.send(ListAction::Reset)?;
        let mut count = 0;
        for (index, label) in labels.into_iter().enumerate() {
            let tag = control_tag(generation, index)?;
            if !self.live() || !label.contains(&0) {
                return None;
            }
            // SAFETY: this string list copies the terminated input. Its
            // returned row may be different from the insertion order.
            let row = unsafe { SendMessageW(self.handle, 384, 0, label.as_ptr() as i64) };
            let row = u64::try_from(row).ok()?;
            if self.send(ListAction::Tag(row, tag))? < 0 {
                return None;
            }
            count += 1;
        }
        let mut row = 0;
        if let Some(selected) = selected.filter(|&i| i < count) {
            let tag = control_tag(generation, selected)?;
            for i in 0..count {
                if self.send(ListAction::Read(i as u64))? == tag {
                    row = i;
                    break;
                }
            }
        }
        self.send(ListAction::Select(row as u64))?;
        Some(())
    }
}

fn list_labels<const N: usize>(labels: [&[u16]; N]) -> Option<[*mut u16; N]> {
    labels
        .iter()
        .all(|s| s.contains(&0))
        .then(|| labels.map(|s| s.as_ptr().cast_mut()))
}

pub(crate) unsafe fn list_columns<const N: usize>(
    grid: *mut c_void,
    titles: [&[u16]; N],
    weights: [i32; N],
) {
    if let Some(labels) = list_labels(titles) {
        // SAFETY: terminated strings stay alive for the synchronous list messages.
        unsafe {
            set_columns(grid, &labels, &weights);
        }
    }
}

pub(crate) unsafe fn insert_report_row<const N: usize>(
    grid: *mut c_void,
    cells: [&[u16]; N],
) -> i32 {
    let Some(labels) = list_labels(cells) else {
        return -1;
    };
    // SAFETY: as for list_columns, the list view copies the strings.
    unsafe { insert_row(grid, &labels, None) }
}

fn column_widths(width: i32, weights: &[i32]) -> Option<impl Iterator<Item = i32> + '_> {
    let total = weights.iter().try_fold(0i32, |sum, &weight| {
        if weight < 0 {
            None
        } else {
            sum.checked_add(weight)
        }
    })?;
    if width <= 0 || total == 0 {
        return None;
    }
    let mut used = 0;
    let mut last = 0;
    Some(weights.iter().map(move |&weight| {
        used += weight;
        let right = MulDiv(width, used, total);
        let size = right - last;
        last = right;
        size
    }))
}

/// # Safety
/// Supply a live list view and n readable entries in both arrays. Titles
/// must remain valid NUL-terminated strings until the call returns.
#[no_mangle]
pub unsafe extern "C" fn fit_report_columns(
    grid: *mut c_void,
    titles: *const *mut u16,
    weights: *const i32,
    n: i32,
) {
    if titles.is_null() || weights.is_null() || n <= 0 {
        return;
    }
    // SAFETY: copy both native arrays before any control can send a notification.
    unsafe {
        let labels = std::slice::from_raw_parts(titles, n as usize).to_vec();
        let sizes = std::slice::from_raw_parts(weights, n as usize).to_vec();
        set_columns(grid, &labels, &sizes);
    }
}

unsafe fn set_columns(grid: *mut c_void, titles: &[*mut u16], weights: &[i32]) {
    // Native callers guarantee the lifetime of the list for the entire call.
    unsafe { set_columns_while(grid, titles, weights, || true) }
}

unsafe fn set_columns_while(
    grid: *mut c_void,
    titles: &[*mut u16],
    weights: &[i32],
    live: impl Fn() -> bool,
) {
    if grid.is_null() || titles.len() != weights.len() {
        return;
    }
    let mut client = tagRECT::default();
    // SAFETY: callers supply a list view. Its header and column messages
    // consume only local structures and the validated labels.
    unsafe {
        if GetClientRect(grid, &mut client) == 0 {
            return;
        }
        let scrollbar = GetSystemMetricsForDpi(2, window_dpi(grid) as u32);
        let width = client.right.saturating_sub(scrollbar).saturating_sub(2);
        let Some(widths) = column_widths(width, weights) else {
            return;
        };
        let header = SendMessageW(grid, 4096 + 31, 0, 0) as *mut c_void;
        if !live() {
            return;
        }
        let existing = SendMessageW(header, 4608, 0, 0).max(0) as usize;
        for (i, (&title, width)) in titles.iter().zip(widths).enumerate() {
            if !live() {
                return;
            }
            if i < existing {
                SendMessageW(grid, 4096 + 30, i as u64, i64::from(width as u16));
            } else {
                let mut column = tagLVCOLUMNW {
                    mask: 4 | 2,
                    cx: width,
                    pszText: title,
                    ..Default::default()
                };
                SendMessageW(grid, 4096 + 97, i as u64, &raw mut column as i64);
            }
        }
    }
}

/// # Safety
/// Supply a live list view and n readable string pointers. The terminated
/// strings must stay valid through the last synchronous message.
#[no_mangle]
pub unsafe extern "C" fn report_row(grid: *mut c_void, cells: *const *mut u16, n: i32) -> i32 {
    if cells.is_null() || n <= 0 {
        return -1;
    }
    // SAFETY: snapshot the caller's array before sending any messages.
    unsafe {
        let labels = std::slice::from_raw_parts(cells, n as usize).to_vec();
        insert_row(grid, &labels, None)
    }
}

// Windows preserves selection and focus when it sorts list items. Supply
// only a numeric rank and a checked index, never a row or manager pointer.
// Both parts fit in 31 bits because the native row count is an i32.
pub(crate) fn list_tags<T>(
    rows: &[T],
    descending: bool,
    compare: impl Fn(&T, &T) -> std::cmp::Ordering,
) -> Vec<i64> {
    let mut order: Vec<_> = (0..rows.len()).collect();
    order.sort_by(|&i, &j| {
        let result = compare(&rows[i], &rows[j]);
        if descending {
            result.reverse()
        } else {
            result
        }
    });
    let mut tags = vec![0; rows.len()];
    for (rank, index) in order.into_iter().enumerate() {
        tags[index] = ((rank as i64) << 32) | (index as i64 + 1);
    }
    tags
}

pub(crate) fn list_tag_index(tag: i64, len: usize) -> Option<usize> {
    let tag = u64::try_from(tag).ok()?;
    let index = (tag as u32 as usize).checked_sub(1)?;
    (index < len && (tag >> 32) < len as u64).then_some(index)
}

pub(crate) extern "system" fn compare_list_tags(a: i64, b: i64, _context: i64) -> i32 {
    a.cmp(&b) as i32
}

// A refreshed control can receive delayed notifications from the previous
// population. The low 32 bits encode index + 1. A zero tag never selects a row.
pub(crate) fn control_tag(generation: u32, index: usize) -> Option<i64> {
    if index >= i32::MAX as usize {
        return None;
    }
    Some((i64::from(generation) << 32) | (index as i64 + 1))
}

pub(crate) fn control_index(tag: i64, generation: u32, len: usize) -> Option<usize> {
    if (tag as u64 >> 32) as u32 != generation {
        return None;
    }
    let index = (tag as u32 as usize).checked_sub(1)?;
    (index < len.min(i32::MAX as usize)).then_some(index)
}

/// # Safety
/// The handle must identify a live list view on its owning thread.
pub(crate) unsafe fn list_item_tag(list: *mut c_void, index: i32) -> Option<i64> {
    let mut item = tagLVITEMW {
        mask: 4,
        iItem: index,
        ..Default::default()
    };
    // SAFETY: the stack item is live through the synchronous LVM_GETITEMW.
    if index < 0 || unsafe { SendMessageW(list, 4096 + 75, 0, &raw mut item as i64) } == 0 {
        return None;
    }
    Some(item.lParam)
}

/// # Safety
/// Supply a live list view with numeric tags created by list_tags.
pub(crate) unsafe fn list_row_number(list: *mut c_void, index: i32, len: usize) -> Option<usize> {
    list_tag_index(unsafe { list_item_tag(list, index)? }, len)
}

/// # Safety
/// Supply a live list view with numeric tags. Re-sorting must use the same rows.
pub(crate) unsafe fn sort_tagged_list(list: *mut c_void, tags: Option<&[i64]>) {
    unsafe { sort_tagged_while(list, tags, || true) };
}

impl ReportList<'_> {
    pub(crate) fn sort_tags(self, tags: Option<&[i64]>) {
        // SAFETY: this list belongs to the attached dialog. The check
        // precedes each message, including the final callback sort.
        unsafe { sort_tagged_while(self.grid, tags, || self.live()) };
    }
    pub(crate) fn row_index(self, row: i32, len: usize) -> Option<usize> {
        list_tag_index(self.tag(row)?, len)
    }
}

/// # Safety
/// Before each list message, live must establish that the list is
/// still the caller's control. Each item holds a numeric sort tag.
unsafe fn sort_tagged_while(list: *mut c_void, tags: Option<&[i64]>, live: impl Fn() -> bool) {
    if !live() {
        return;
    }
    if let Some(tags) = tags {
        let shown = unsafe { SendMessageW(list, 4096 + 4, 0, 0) } as i32;
        for i in 0..shown {
            if !live() {
                return;
            }
            let Some(index) = (unsafe { list_row_number(list, i, tags.len()) }) else {
                continue;
            };
            let mut item = tagLVITEMW {
                mask: 4,
                iItem: i,
                lParam: tags[index],
                ..Default::default()
            };
            if !live() {
                return;
            }
            // SAFETY: synchronous LVM_SETITEMW reads this local item.
            unsafe {
                SendMessageW(list, 4096 + 76, 0, &raw mut item as i64);
            };
        }
    }
    if live() {
        // SAFETY: the static comparator reads numeric tags only.
        unsafe {
            SendMessageW(list, 4096 + 48, 0, compare_list_tags as *const () as i64);
        };
    }
}

/// # Safety
/// Supply a live list view. The list copies these cells during the call.
pub(crate) unsafe fn insert_tagged_row<const N: usize>(
    grid: *mut c_void,
    cells: [&[u16]; N],
    tag: i64,
) -> i32 {
    let Some(labels) = list_labels(cells) else {
        return -1;
    };
    // SAFETY: each terminated cell is borrowed for these synchronous messages.
    unsafe { insert_row(grid, &labels, Some(tag)) }
}

unsafe fn insert_row(grid: *mut c_void, cells: &[*mut u16], tag: Option<i64>) -> i32 {
    // Native callers guarantee the lifetime of the list for the entire call.
    unsafe { insert_row_while(grid, cells, tag, || true) }
}

unsafe fn insert_row_while(
    grid: *mut c_void,
    cells: &[*mut u16],
    tag: Option<i64>,
    live: impl Fn() -> bool,
) -> i32 {
    let Some(&first) = cells.first() else {
        return -1;
    };
    if grid.is_null() {
        return -1;
    }
    // SAFETY: the list messages read the local items during the call only.
    unsafe {
        let mut item = tagLVITEMW {
            mask: if tag.is_some() { 1 | 4 } else { 1 },
            lParam: tag.unwrap_or_default(),
            iItem: SendMessageW(grid, 4096 + 4, 0, 0) as i32,
            pszText: first,
            ..Default::default()
        };
        if !live() {
            return -1;
        }
        let row = SendMessageW(grid, 4096 + 77, 0, &raw mut item as i64) as i32;
        if row >= 0 {
            for (i, &text) in cells.iter().enumerate().skip(1) {
                if !live() {
                    return -1;
                }
                let mut sub = tagLVITEMW {
                    iSubItem: i as i32,
                    pszText: text,
                    ..Default::default()
                };
                SendMessageW(grid, 4096 + 116, row as u64, &raw mut sub as i64);
            }
        }
        row
    }
}

#[test]
fn list_labels_require_terminators_and_columns_share_rounding() {
    assert!(list_labels([&[1, 0], &[2, 3]]).is_none());
    assert!(list_labels([&[0], &[2, 0]]).is_some());
    assert_eq!(
        column_widths(101, &[1, 1, 1]).unwrap().collect::<Vec<_>>(),
        [34, 33, 34]
    );
    assert!(column_widths(80, &[0, 0]).is_none());
    assert!(column_widths(80, &[-1, 4]).is_none());
    assert!(column_widths(80, &[i32::MAX, 1]).is_none());
    assert!(column_widths(0, &[1, 1]).is_none());
}

/// A report cell edit is identified by a non-reused number. Focus loss
/// posts that number so an old message cannot finish a replacement editor.
pub(crate) const REPORT_FINISH: u32 = 32768 + 429;

struct InputBinding {
    owner: *mut c_void,
    handle: std::cell::Cell<*mut c_void>,
    combo: bool,
}

impl InputBinding {
    fn live(&self) -> Option<*mut c_void> {
        let handle = self.handle.get();
        // The subclass clears this field before passing WM_NCDESTROY on.
        if handle.is_null() || unsafe { GetDlgItem(self.owner, 32) } != handle {
            return None;
        }
        Some(handle)
    }
}

// SAFETY: Windows invokes this subclass on the creating thread. The
// registration pins the binding until all nested dispatch has returned.
unsafe extern "C" fn report_keys(
    h: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    sid: u64,
    ticket: u64,
) -> i64 {
    let state =
        InspectorContext::<InputBinding>::lookup(std::ptr::without_provenance_mut(ticket as usize));
    if msg == 130 {
        if let Some(binding) = state {
            if binding.handle.get() == h {
                binding.handle.set(null_mut())
            }
        }
        unsafe {
            RemoveWindowSubclass(h, report_keys, sid);
        }
    } else if let Some(binding) = state.filter(|b| b.live() == Some(h)) {
        if matches!(wp, 9 | 13 | 27) {
            if msg == 135 {
                return 4;
            }
            if msg == 256 {
                if binding.combo && wp != 9 && unsafe { SendMessageW(h, 343, 0, 0) } != 0 {
                    return unsafe { DefSubclassProc(h, msg, wp, lp) };
                }
                if binding.live() == Some(h) {
                    unsafe {
                        SendMessageW(binding.owner, REPORT_FINISH, wp, ticket as i64);
                    }
                }
                return 0;
            }
        }
    }
    unsafe { DefSubclassProc(h, msg, wp, lp) }
}

pub(crate) struct ReportInput {
    state: std::rc::Rc<InputBinding>,
    registration: InspectorContext<InputBinding>,
}

impl Drop for ReportInput {
    fn drop(&mut self) {
        if let Some(handle) = self.state.live() {
            // SAFETY: this is still the child created by this registration.
            // Invalidate it before destruction can send focus notifications.
            self.state.handle.set(null_mut());
            unsafe {
                DestroyWindow(handle);
            }
        }
    }
}

impl ReportInput {
    pub(crate) fn ticket(&self) -> i64 {
        self.registration.token().addr() as i64
    }
    pub(crate) fn live(&self) -> bool {
        self.state.live().is_some()
    }
    pub(crate) fn is_control(&self, identity: i64) -> bool {
        self.state.live() == Some(identity as *mut c_void)
    }
    pub(crate) fn on_command(&self, notification: i32, lp: i64) {
        if matches!(notification, 512 | 4 | 9) && self.state.live() == Some(lp as *mut c_void) {
            // SAFETY: post only a number, never control or Rust addresses.
            unsafe {
                PostMessageW(self.state.owner, REPORT_FINISH, 0, self.ticket());
            }
        }
    }
    pub(crate) fn show(&self) {
        if let Some(h) = self.state.live() {
            // SAFETY: the cell belongs to this dialog. Show it above siblings
            // without changing its position, size or the active window.
            unsafe {
                SetWindowPos(h, null_mut(), 0, 0, 0, 0, 2 | 1 | 64 | 16);
            }
        }
        if let Some(h) = self.state.live() {
            unsafe {
                SetFocus(h);
            }
        }
    }
    pub(crate) fn number(&self, value: u32) {
        if self.state.combo || !self.live() {
            return;
        }
        // SAFETY: the edit consumes each scalar setting synchronously.
        unsafe {
            SetDlgItemInt(self.state.owner, 32, value, 0);
        }
        if let Some(h) = self.state.live() {
            unsafe {
                SendMessageW(h, 197, 16, 0);
            }
        }
        if let Some(h) = self.state.live() {
            unsafe {
                SendMessageW(h, 177, 0, -1);
            }
        }
    }
    pub(crate) fn select_text(&self) {
        if !self.state.combo {
            if let Some(h) = self.state.live() {
                // SAFETY: EM_SETSEL uses two integer selection bounds.
                unsafe { SendMessageW(h, 177, 0, -1) };
            }
        }
    }

    pub(crate) fn set_text(&self, text: &[u16], limit: u16) -> bool {
        let Some(h) = self.state.live() else {
            return false;
        };
        if self.state.combo || !text.ends_with(&[0]) || text.len() > usize::from(limit) + 1 {
            return false;
        }
        // SAFETY: the edit copies the terminated input before returning.
        // A change notification can destroy it between any two messages.
        unsafe { SendMessageW(h, 197, u64::from(limit), 0) };
        if !self.live() || unsafe { SetWindowTextW(h, text.as_ptr().cast_mut()) } == 0 {
            return false;
        }
        self.select_text();
        self.live()
    }

    pub(crate) fn read_text<'a>(&self, dst: &'a mut [u16]) -> Option<&'a [u16]> {
        if self.state.combo || dst.is_empty() {
            return None;
        }
        let h = self.state.live()?;
        let size = i32::try_from(dst.len()).ok()?;
        // SAFETY: the destination includes space for the terminator. Check
        // the complete length in case WM_SETTEXT bypassed the input limit.
        let len = unsafe { GetWindowTextW(h, dst.as_mut_ptr(), size) };
        if !self.live()
            || len < 0
            || len >= size
            || unsafe { GetWindowTextLengthW(h) } != len
            || !self.live()
        {
            return None;
        }
        dst.get(..len as usize)
    }

    pub(crate) fn text(&self) -> Option<Vec<u16>> {
        let mut buf = [0u16; 40];
        Some(self.read_text(&mut buf)?.to_vec())
    }

    pub(crate) fn is_dropdown(&self, target: *mut c_void) -> bool {
        if !self.state.combo {
            return false;
        }
        let Some(handle) = self.state.live() else {
            return false;
        };
        let mut info = tagCOMBOBOXINFO {
            cbSize: size_of::<tagCOMBOBOXINFO>() as u32,
            ..Default::default()
        };
        // SAFETY: the control fills a local record of the advertised size.
        (unsafe { GetComboBoxInfo(handle, &mut info) != 0 })
            && self.live()
            && info.hwndList == target
    }
    pub(crate) fn choice(&self, text: &[u16], value: i64, first: bool) -> Option<i32> {
        if !self.state.combo || !text.contains(&0) {
            return None;
        }
        let h = self.state.live()?;
        // SAFETY: this is a string combo box. It copies the terminated
        // text, then stores a numeric value for the new entry.
        let code = if first { 330 } else { 323 };
        let index = unsafe { SendMessageW(h, code, 0, text.as_ptr() as i64) };
        if index < 0 || !self.live() {
            return None;
        }
        (unsafe { SendMessageW(h, 337, index as u64, value) } != -1 && self.live())
            .then_some(index as i32)
    }
    pub(crate) fn pick(&self, index: i32) {
        if self.state.combo {
            if let Some(h) = self.state.live() {
                // SAFETY: CB_SETCURSEL takes an integer index.
                unsafe {
                    SendMessageW(h, 334, index as u64, 0);
                }
            }
        }
    }
    pub(crate) fn selection(&self) -> Option<(i32, i64)> {
        if !self.state.combo {
            return None;
        }
        let h = self.state.live()?;
        // SAFETY: both queries operate on the current combo's integer data.
        let index = unsafe { SendMessageW(h, 327, 0, 0) };
        if index < 0 || !self.live() {
            return None;
        }
        let value = unsafe { SendMessageW(h, 336, index as u64, 0) };
        self.live().then_some((index as i32, value))
    }
}

impl ReportList<'_> {
    pub(crate) fn input(self, row: i32, column: i32, combo: bool) -> Option<ReportInput> {
        if row < 0 || column < 0 || !self.live() {
            return None;
        }
        let owner = self.window.handle;
        if !unsafe { GetDlgItem(owner, 32) }.is_null() {
            return None;
        }
        let state = std::rc::Rc::new(InputBinding {
            owner,
            handle: std::cell::Cell::new(null_mut()),
            combo,
        });
        let registration = InspectorContext::register(state.clone())?;
        // SAFETY: the list is registered to this dialog. Recheck it around
        // scrolling and child creation, both of which can dispatch messages.
        let handle = unsafe { editor_while(self.grid, row, column, combo, || self.live()) }?;
        state.handle.set(handle);
        let input = ReportInput {
            state,
            registration,
        };
        // SAFETY: only the registration number crosses the native boundary.
        if unsafe { SetWindowSubclass(handle, report_keys, 1, input.ticket() as u64) } == 0 {
            return None;
        }
        Some(input)
    }
}

fn clip_cell(mut bounds: tagRECT, header: tagRECT, client: tagRECT) -> Option<tagRECT> {
    bounds.left = header.left.max(client.left);
    bounds.right = header.right.min(client.right);
    bounds.top = bounds.top.max(header.bottom);
    bounds.bottom = bounds.bottom.min(client.bottom);
    (bounds.left < bounds.right && bounds.top < bounds.bottom).then_some(bounds)
}

/// # Safety
/// The list is Unicode, on the calling thread, and has a header. The
/// predicate checks that it remains the same control after reentry.
unsafe fn editor_while(
    list: *mut c_void,
    row: i32,
    col: i32,
    combo: bool,
    live: impl Fn() -> bool,
) -> Option<*mut c_void> {
    if list.is_null() || row < 0 || col < 0 || !live() {
        return None;
    }
    // SAFETY: list view and header messages operate on live local RECTs
    // and copy their results before returning.
    let owner = unsafe { GetParent(list) };
    let header = unsafe { SendMessageW(list, 4096 + 31, 0, 0) } as *mut c_void;
    if owner.is_null() || header.is_null() || !live() {
        return None;
    }
    unsafe {
        SendMessageW(list, 4096 + 19, row as u64, 0);
    }
    let mut client = tagRECT::default();
    if !live() || unsafe { GetClientRect(list, &mut client) } == 0 {
        return None;
    }
    let header_rect = || {
        if !live()
            || unsafe { SendMessageW(list, 4096 + 31, 0, 0) } as *mut c_void != header
            || !live()
        {
            return None;
        }
        let mut sub = tagRECT::default();
        if unsafe { SendMessageW(header, 4608 + 7, col as u64, &raw mut sub as i64) } == 0
            || !live()
        {
            return None;
        }
        // SAFETY: a Win32 RECT holds the two POINTs expected by MapWindowPoints.
        unsafe {
            MapWindowPoints(header, list, (&raw mut sub).cast(), 2);
        }
        Some(sub)
    };
    let mut sub = header_rect()?;
    let mut bounds = tagRECT {
        top: col,
        ..Default::default()
    };
    if unsafe { SendMessageW(list, 4096 + 56, row as u64, &raw mut bounds as i64) } == 0 || !live()
    {
        return None;
    }
    let offset = if sub.left < 0 {
        sub.left
    } else {
        sub.right.saturating_sub(client.right).max(0)
    };
    if offset != 0 {
        unsafe {
            SendMessageW(list, 4096 + 20, offset as u64, 0);
        }
        sub = header_rect()?;
    }
    let mut bounds = clip_cell(bounds, sub, client)?;
    unsafe {
        MapWindowPoints(list, owner, (&raw mut bounds).cast(), 2);
    }
    let width = bounds.right.checked_sub(bounds.left)?;
    let height = if combo {
        220
    } else {
        bounds.bottom.checked_sub(bounds.top)?
    };
    let (extra, class, style) = if combo {
        (0, wide_ptr!("COMBOBOX"), 3 | 2097152)
    } else {
        (512, wide_ptr!("EDIT"), 128)
    };
    // SAFETY: standard child classes with static names. Windows owns the
    // child until its parent or its registered editor destroys it.
    let edit = unsafe {
        CreateWindowExW(
            extra,
            class,
            wide_ptr!(""),
            1073741824 | style,
            bounds.left,
            bounds.top,
            width,
            height,
            owner,
            32usize as *mut c_void,
            app().instance.get(),
            null_mut(),
        )
    };
    if edit.is_null() {
        return None;
    }
    let still_here = || live() && unsafe { GetDlgItem(owner, 32) } == edit;
    if !still_here() {
        return None;
    }
    unsafe {
        theme_control(edit);
    }
    if !still_here() {
        return None;
    }
    let font = unsafe { SendMessageW(list, 49, 0, 0) };
    if !still_here() {
        return None;
    }
    unsafe {
        SendMessageW(edit, 48, font as u64, 0);
    }
    still_here().then_some(edit)
}

/// # Safety
/// Supply a live list view with no existing cell editor. Its parent and
/// controls must remain open until this call returns. The caller or parent
/// destroys the returned child window.
#[no_mangle]
pub unsafe extern "C" fn report_editor(
    list: *mut c_void,
    row: i32,
    col: i32,
    combo: bool,
) -> *mut c_void {
    unsafe { editor_while(list, row, col, combo, || true) }.unwrap_or(null_mut())
}

#[test]
fn cell_editor_stays_below_the_header_and_inside_the_list() {
    let client = tagRECT {
        right: 100,
        bottom: 90,
        ..Default::default()
    };
    let header = tagRECT {
        left: 10,
        right: 120,
        bottom: 20,
        ..Default::default()
    };
    let cell = tagRECT {
        top: 14,
        bottom: 35,
        ..Default::default()
    };
    let r = clip_cell(cell, header, client).unwrap();
    assert_eq!((r.left, r.top, r.right, r.bottom), (10, 20, 100, 35));
    assert!(clip_cell(
        tagRECT {
            top: 90,
            bottom: 120,
            ..cell
        },
        header,
        client
    )
    .is_none());
    assert!(clip_cell(
        tagRECT {
            top: 1,
            bottom: 20,
            ..cell
        },
        header,
        client
    )
    .is_none());
}

/// Dialog handles can be reused while a child processes WM_SIZE.
/// Tie a measured frame to the registration which supplied the handle.
#[derive(Clone, Copy, Default)]
struct FrameOwner {
    handle: *mut c_void,
    ticket: Option<i64>,
}

impl FrameOwner {
    fn capture(handle: *mut c_void) -> Self {
        Self {
            handle,
            ticket: dialogs::ticket(handle),
        }
    }
    fn current(self) -> bool {
        if self.handle.is_null() {
            return false;
        }
        if let Some(ticket) = self.ticket {
            return dialogs::ticket(self.handle) == Some(ticket);
        }
        // SAFETY: foreign native dialogs have no registered ticket. This
        // handle check does not access a window procedure or client data.
        dialogs::ticket(self.handle).is_none() && unsafe { IsWindow(self.handle) } != 0
    }
}

#[derive(Clone, Copy, Default)]
pub(crate) struct AnchoredDialog<'a> {
    owner: FrameOwner,
    pub(crate) size: tagSIZE,
    pub(crate) dpi: i32,
    anchors: Option<&'a [DialogAnchor]>,
    base: [tagRECT; 32],
}

/// Rust dialog resources keep static anchor tables. A borrowed native
/// table is copied into a local array for a single dispatch instead.
pub(crate) type DialogFrame = AnchoredDialog<'static>;

impl<'a> AnchoredDialog<'a> {
    fn empty(owner: FrameOwner, anchors: &'a [DialogAnchor]) -> Self {
        let mut result = Self {
            owner,
            ..Self::default()
        };
        result.anchors = Some(&anchors[..anchors.len().min(result.base.len())]);
        result
    }

    /// # Safety
    /// The caller owns the dialog on this UI thread. Capture the child
    /// positions before any resize, without borrowing the caller's form.
    unsafe fn measure(h: *mut c_void, anchors: &'a [DialogAnchor]) -> Self {
        let owner = FrameOwner::capture(h);
        let mut result = Self::empty(owner, anchors);
        let mut client = tagRECT::default();
        if !owner.current() || unsafe { GetClientRect(h, &mut client) } == 0 {
            return result;
        }
        result.size = tagSIZE {
            cx: client.right,
            cy: client.bottom,
        };
        result.dpi = unsafe { window_dpi(h) };
        for (anchor, rect) in anchors.iter().zip(&mut result.base) {
            if !owner.current() {
                break;
            }
            // SAFETY: each output is a local RECT. Its two POINTs are
            // mapped together while the original dialog is still live.
            unsafe {
                let child = GetDlgItem(h, anchor.id);
                if !child.is_null() && GetWindowRect(child, rect) != 0 {
                    MapWindowPoints(null_mut(), h, std::ptr::from_mut(rect).cast(), 2);
                }
            }
        }
        result
    }
}

/// # Safety
/// The editor thread supplies a live dialog for this resource.
pub(crate) unsafe fn dialog_layout(
    h: *mut c_void,
    anchors: &'static [DialogAnchor],
) -> DialogFrame {
    unsafe { DialogFrame::measure(h, anchors) }
}

/// # Safety
/// The caller owns a writable layout and keeps the first min(count, 32)
/// anchors readable and unchanged until the last size_dialog call.
#[no_mangle]
pub unsafe extern "C" fn init_dialog_layout(
    h: *mut c_void,
    layout: *mut DialogLayout,
    anchors: *const DialogAnchor,
    count: i32,
) {
    if layout.is_null() {
        return;
    }
    let count = (count.max(0) as usize).min(DialogLayout::default().base.len());
    let items = if count == 0 || anchors.is_null() {
        &[][..]
    } else {
        // SAFETY: bounded by the native table contract above.
        unsafe { std::slice::from_raw_parts(anchors, count) }
    };
    let frame = unsafe { AnchoredDialog::measure(h, items) };
    // SAFETY: the native host keeps its own table and receives a complete
    // record with the original field order and capacity.
    unsafe {
        layout.write(DialogLayout {
            size: frame.size,
            dpi: frame.dpi,
            anchors: items.as_ptr(),
            count: items.len() as i32,
            base: frame.base,
        })
    };
}

fn anchored_rect(
    mut rect: tagRECT,
    flags: i32,
    dpi: i32,
    base_dpi: i32,
    dx: i32,
    dy: i32,
) -> tagRECT {
    if dpi != base_dpi {
        for value in [
            &mut rect.left,
            &mut rect.right,
            &mut rect.top,
            &mut rect.bottom,
        ] {
            *value = MulDiv(*value, dpi, base_dpi);
        }
    }
    if flags & GROW_X != 0 {
        rect.right = rect.right.saturating_add(dx);
    }
    if flags & GROW_Y != 0 {
        rect.bottom = rect.bottom.saturating_add(dy);
    }
    if flags & MOVE_X != 0 {
        rect.left = rect.left.saturating_add(dx);
        rect.right = rect.right.saturating_add(dx);
    }
    if flags & MOVE_Y != 0 {
        rect.top = rect.top.saturating_add(dy);
        rect.bottom = rect.bottom.saturating_add(dy);
    }
    rect
}

/// # Safety
/// Use an initialized layout and forward an actual message for this dialog.
/// WM_GETMINMAXINFO supplies a writable MINMAXINFO in lp.
#[no_mangle]
pub unsafe extern "C" fn size_dialog(
    h: *mut c_void,
    layout: *const DialogLayout,
    msg: u32,
    wp: u64,
    lp: i64,
) -> bool {
    if layout.is_null() || !matches!(msg, 5 | 36) {
        return false;
    }
    // SAFETY: the host provides a readable layout. Copy every input
    // before moving a child, which can destroy the owning window.
    let native = unsafe { layout.read() };
    let Ok(count) = usize::try_from(native.count) else {
        return false;
    };
    if count > native.base.len() || (count != 0 && native.anchors.is_null()) {
        return false;
    }
    let mut anchors = [DialogAnchor { id: 0, flags: 0 }; 32];
    if count != 0 {
        // SAFETY: the host contract keeps this checked prefix readable.
        anchors[..count]
            .copy_from_slice(unsafe { std::slice::from_raw_parts(native.anchors, count) });
    }
    let frame = AnchoredDialog {
        owner: FrameOwner::capture(h),
        size: native.size,
        dpi: native.dpi,
        anchors: Some(&anchors[..count]),
        base: native.base,
    };
    unsafe { resize_dialog(h, frame, msg, wp, lp) }
}

/// # Safety
/// The UI thread forwards this dialog's actual WM_SIZE or WM_GETMINMAXINFO
/// message. The latter supplies a writable MINMAXINFO for this callback.
pub(crate) unsafe fn resize_dialog(
    h: *mut c_void,
    layout: AnchoredDialog<'_>,
    msg: u32,
    wp: u64,
    lp: i64,
) -> bool {
    if !matches!(msg, 5 | 36)
        || layout.size.cx <= 0
        || layout.dpi <= 0
        || (msg == 5 && wp == 1)
        || h != layout.owner.handle
        || !layout.owner.current()
    {
        return false;
    }
    let Some(anchors) = layout.anchors else {
        return false;
    };
    // SAFETY: the callback supplies a live dialog and native message arguments.
    let dpi = unsafe { window_dpi(h) };
    let width = MulDiv(layout.size.cx, dpi, layout.dpi);
    let height = MulDiv(layout.size.cy, dpi, layout.dpi);
    if msg == 36 {
        if lp == 0 {
            return false;
        }
        let mut r = tagRECT {
            right: width,
            bottom: height,
            ..Default::default()
        };
        // SAFETY: WM_GETMINMAXINFO owns this pointer until the message returns.
        unsafe {
            AdjustWindowRectExForDpi(
                &mut r,
                GetWindowLongPtrW(h, -16) as u32,
                0,
                GetWindowLongPtrW(h, -20) as u32,
                dpi as u32,
            );
            (*(lp as *mut tagMINMAXINFO)).ptMinTrackSize = tagPOINT {
                x: r.right.saturating_sub(r.left),
                y: r.bottom.saturating_sub(r.top),
            };
        }
        return true;
    }
    let mut client = tagRECT::default();
    // SAFETY: local output and a window supplied by the dispatching thread.
    if unsafe { GetClientRect(h, &mut client) } == 0 {
        return false;
    }
    let dx = client.right.saturating_sub(width);
    let dy = client.bottom.saturating_sub(height);
    for (anchor, base) in anchors.iter().zip(layout.base) {
        if !layout.owner.current() {
            break;
        }
        let r = anchored_rect(base, anchor.flags, dpi, layout.dpi, dx, dy);
        // SAFETY: obtain each child immediately before use. No pointers to
        // the original layout or its owner are used after MoveWindow.
        unsafe {
            let child = GetDlgItem(h, anchor.id);
            if !child.is_null() {
                MoveWindow(
                    child,
                    r.left,
                    r.top,
                    r.right.saturating_sub(r.left),
                    r.bottom.saturating_sub(r.top),
                    1,
                );
            }
        }
    }
    true
}

#[test]
fn anchor_resizing_preserves_dpi_rounding_and_move_flags() {
    let base = tagRECT {
        left: -3,
        top: 7,
        right: 31,
        bottom: 42,
    };
    let moved = anchored_rect(base, MOVE_X | GROW_Y, 144, 96, 6, -2);
    assert_eq!(
        (moved.left, moved.top, moved.right, moved.bottom),
        (1, 11, 53, 61)
    );
    let grown = anchored_rect(base, GROW_X | MOVE_Y, 96, 96, 11, 4);
    assert_eq!(
        (grown.left, grown.top, grown.right, grown.bottom),
        (-3, 11, 42, 46)
    );
}

#[test]
fn borrowed_dialog_anchors_use_only_the_native_control_capacity() {
    let anchors = [DialogAnchor {
        id: 2,
        flags: GROW_X,
    }; 40];
    let owner = FrameOwner::default();
    let frame = AnchoredDialog::empty(owner, &anchors);
    assert_eq!(frame.anchors.unwrap().len(), 32);
    assert_eq!(frame.base.len(), 32);
    let empty = AnchoredDialog::empty(owner, &[]);
    assert!(empty.anchors.unwrap().is_empty());
}

#[test]
fn invalid_anchor_counts_do_not_dereference_the_table() {
    let mut layout = DialogLayout {
        size: tagSIZE { cx: 12, cy: 12 },
        dpi: 96,
        ..Default::default()
    };
    for count in [-1, 1, 33, i32::MAX] {
        layout.count = count;
        // SAFETY: no table is present and the counts must be rejected before
        // touching the handle or reading any items.
        assert!(!unsafe { size_dialog(null_mut(), &layout, 5, 0, 0) });
    }
}
