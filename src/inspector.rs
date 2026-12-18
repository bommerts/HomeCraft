use crate::*;
unsafe fn contains_text(value: *mut u16, query: *mut u16) -> bool {
    if (*query) == 0 {
        return true;
    }
    return (!value.is_null()
        && FindNLSStringEx(
            null_mut::<u16>(),
            (4194304 | 1) as u32,
            value,
            -1i32,
            query,
            -1i32,
            null_mut::<i32>(),
            null_mut::<_nlsversioninfo>(),
            null_mut::<c_void>(),
            0i64,
        ) >= 0);
}

unsafe fn list_index(h: *mut c_void) -> i32 {
    let sel: i32 = SendDlgItemMessageW(h, 11, 392u32, 0u64, 0i64) as i32;
    return (if sel < 0 {
        (-1i32)
    } else {
        (SendDlgItemMessageW(h, 11, 409u32, sel as u64, 0i64) as i32)
    });
}

unsafe fn list_add(h: *mut c_void, name: *mut u16, index: i32) -> i32 {
    let row: i32 = SendDlgItemMessageW(h, 11, 384u32, 0u64, name as i64) as i32;
    if row >= 0 {
        SendDlgItemMessageW(h, 11, 410u32, row as u64, index as i64);
    }
    return row;
}

#[no_mangle]
pub unsafe extern "C" fn list_row(rows: *mut Json, label0: *mut i8, hint: *mut i8) -> *mut Json {
    let row: *mut Json = push(rows, node(OBJECT));
    setstr(row, c"label".as_ptr().cast_mut(), label0);
    if !hint.is_null() {
        setstr(row, c"hint".as_ptr().cast_mut(), hint);
    }
    return row;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Chooser {
    pub rows: *mut Json,
    pub selected: i32,
    pub title: *mut u16,
    pub button: *mut u16,
    pub filter: *mut c_void,
    pub layout: DialogLayout,
}
unsafe fn describe(h: *mut c_void, c: *mut Chooser) {
    let row: *mut Json = at((*c).rows, list_index(h));
    let mut hint: [u16; 1024] = [0; 1024];
    wide(
        &raw mut hint as *mut u16,
        ((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32),
        text(row, c"hint".as_ptr().cast_mut()),
    );
    SetDlgItemTextW(
        h,
        12,
        if !row.is_null() {
            (&raw mut hint as *mut u16)
        } else {
            wide_ptr!("No matches")
        },
    );
    EnableWindow(
        GetDlgItem(h, 1),
        (!row.is_null() && !flag(row, c"disabled".as_ptr().cast_mut())) as i32,
    );
}

unsafe fn filter_list(h: *mut c_void, c: *mut Chooser) {
    let mut query: [u16; 256] = [0; 256];
    GetDlgItemTextW(
        h,
        10,
        &raw mut query as *mut u16,
        ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
    );
    SendDlgItemMessageW(h, 11, 11u32, 0u64, 0i64);
    SendDlgItemMessageW(h, 11, 388u32, 0u64, 0i64);
    let mut selected0: i32 = 0;
    if !(*c).filter.is_null() {
        while count((*c).rows) != 0 {
            remove_at((*c).rows, count((*c).rows) - 1);
        }
        transmute::<*mut c_void, unsafe extern "C" fn(*mut Json, *mut u16)>((*c).filter)(
            (*c).rows,
            &raw mut query as *mut u16,
        );
    }
    {
        let mut i: i32 = 0;
        'cycle2: while i < count((*c).rows) {
            {
                let row: *mut Json = at((*c).rows, i);
                let mut title: [u16; 1024] = [0; 1024];
                let mut hint: [u16; 1024] = [0; 1024];
                wide(
                    &raw mut title as *mut u16,
                    ((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32),
                    text(row, c"label".as_ptr().cast_mut()),
                );
                if (*c).filter.is_null()
                    && !contains_text(&raw mut title as *mut u16, &raw mut query as *mut u16)
                {
                    wide(
                        &raw mut hint as *mut u16,
                        ((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32),
                        text(row, c"hint".as_ptr().cast_mut()),
                    );
                    if !contains_text(&raw mut hint as *mut u16, &raw mut query as *mut u16) {
                        {
                            i += 1;
                            continue 'cycle2;
                        }
                    }
                }
                let index: i32 = list_add(h, &raw mut title as *mut u16, i);
                if (*c).selected == i {
                    selected0 = index;
                }
            }
            i += 1;
        }
    }
    SendDlgItemMessageW(h, 11, 390u32, selected0 as u64, 0i64);
    SendDlgItemMessageW(h, 11, 11u32, 1u64, 0i64);
    InvalidateRect(GetDlgItem(h, 11), null_mut::<tagRECT>(), 1);
    describe(h, c);
}

unsafe extern "C" fn list_keys(
    h: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    subclass: u64,
    data: u64,
) -> i64 {
    data;
    if msg == 130u32 {
        RemoveWindowSubclass(h, list_keys as *mut c_void, subclass);
    }
    if msg == 256u32 && (wp == 38u64 || wp == 40u64 || wp == 34u64 || wp == 33u64) {
        let list: *mut c_void = GetDlgItem(GetParent(h), 11);
        SendMessageW(list, msg, wp, lp);
        return 0i64;
    }
    return DefSubclassProc(h, msg, wp, lp);
}

unsafe extern "C" fn chooser_proc(h: *mut c_void, msg: u32, wp: u64, lp: i64) -> i64 {
    let mut c: *mut Chooser = (GetWindowLongPtrW(
        h,
        ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
    ) as *mut Chooser);
    if msg == 272u32 {
        c = lp as *mut Chooser;
        SetWindowLongPtrW(
            h,
            ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
            lp,
        );
        SetWindowTextW(h, (*c).title);
        if !(*c).button.is_null() {
            SetDlgItemTextW(h, 1, (*c).button);
        }
        SendDlgItemMessageW(h, 10, 197u32, 255u64, 0i64);
        SetWindowSubclass(GetDlgItem(h, 10), list_keys as *mut c_void, 1u64, 0u64);
        static mut anchors: [DialogAnchor; 5] = unsafe {
            [
                DialogAnchor {
                    id: 10,
                    flags: GROW_X,
                },
                DialogAnchor {
                    id: 11,
                    flags: GROW_X | GROW_Y,
                },
                DialogAnchor {
                    id: 12,
                    flags: GROW_X | MOVE_Y,
                },
                DialogAnchor {
                    id: 1,
                    flags: MOVE_X | MOVE_Y,
                },
                DialogAnchor {
                    id: 2,
                    flags: MOVE_X | MOVE_Y,
                },
            ]
        };
        init_dialog_layout(
            h,
            &raw mut (*c).layout,
            &raw mut anchors as *mut DialogAnchor,
            ((size_of::<[DialogAnchor; 5]>() / size_of::<DialogAnchor>()) as i32),
        );
        filter_list(h, c);
        return 1i64;
    }
    if !c.is_null() && (size_dialog(h, &raw mut (*c).layout, msg, wp, lp) as i32) != 0 {
        return 1i64;
    }
    if c.is_null() || msg != 273u32 {
        return 0i64;
    }
    let control: i32 = ((wp & 65535u64) as u16) as i32;
    let event: i32 = (((wp >> 16) & 65535u64) as u16) as i32;
    if control == 10 && event == 768 {
        filter_list(h, c);
    } else if control == 11 && event == 1 {
        describe(h, c);
    } else if control == 2 {
        EndDialog(h, 0i64);
    } else if control == 1 || (control == 11 && event == 2) {
        let index: i32 = list_index(h);
        if index >= 0 && !flag(at((*c).rows, index), c"disabled".as_ptr().cast_mut()) {
            EndDialog(h, (index + 1) as i64);
        }
    } else {
        return 0i64;
    }
    return 1i64;
}

#[no_mangle]
pub unsafe extern "C" fn choose_item(
    owner: *mut c_void,
    title: *mut u16,
    rows: *mut Json,
    initial: i32,
    button: *mut u16,
) -> i32 {
    return choose_filtered(owner, title, rows, initial, button, null_mut::<c_void>());
}

#[no_mangle]
pub unsafe extern "C" fn choose_filtered(
    owner: *mut c_void,
    title: *mut u16,
    rows: *mut Json,
    initial: i32,
    button: *mut u16,
    filter: *mut c_void,
) -> i32 {
    if visiting_specs() {
        return -1i32;
    }
    let mut c: Chooser = Chooser {
        rows: rows,
        selected: initial,
        title: title,
        button: button,
        filter: filter,
        ..zeroed()
    };
    let r: i64 = native_dialog(
        app.instance,
        (206u16 as u64) as *mut u16,
        if !owner.is_null() { owner } else { app.main },
        chooser_proc as *mut c_void,
        &raw mut c as i64,
    );
    return if r > 0i64 { ((r as i32) - 1) } else { (-1i32) };
}

unsafe fn parse_scalar(mut s: *mut i8, value: *mut f64, factor: bool) -> bool {
    while isspace((*s as u8) as i32) != 0 {
        s = s.add(1);
    }
    let digits: *mut i8 = if (*s as i32) == 43 || (*s as i32) == 45 {
        s.offset(1isize)
    } else {
        s
    };
    if isdigit((*digits as u8) as i32) == 0 && (*digits as i32) != 46 {
        return false;
    }
    if !strpbrk(
        s,
        if (factor as i32) != 0 {
            c"eExX".as_ptr().cast_mut()
        } else {
            c"xX".as_ptr().cast_mut()
        },
    )
    .is_null()
    {
        return false;
    }
    let mut end: *mut i8 = null_mut::<i8>();
    let x: f64 = strtod(s, &raw mut end);
    if (s == end || !(fpclassify(2, 1, -1i32, -2i32, 0, x as f64) <= 0)) {
        return false;
    }
    while isspace((*end as u8) as i32) != 0 {
        end = end.add(1);
    }
    if (*end) != 0 {
        return false;
    }
    (*value) = x;
    return true;
}

unsafe fn field_literal(s: *mut i8, mut type_: i32, mut u: i32, out: *mut f64) -> bool {
    if type_ == PAPER_LENGTH || type_ == PAPER_HEIGHT {
        type_ = DISTANCE;
        u = if u >= MM { MM } else { INCHES };
    }
    if type_ == DISTANCE || type_ == POSITIVE {
        {
            let mut p: *mut i8 = s;
            while (*p) != 0 {
                if (*p as i32) == 47
                    && p != s
                    && isspace((*p.offset(-1i32 as isize) as u8) as i32) != 0
                {
                    return false;
                }
                p = p.add(1);
            }
        }
        return read_length(s, u, out);
    }
    if type_ == DEGREES || type_ == ANGLE_VALUE || type_ == PITCH_ANGLE {
        return read_angle_degrees(s, out);
    }
    return parse_scalar(s, out, false);
}

/* One operation per field. A slash without a preceding space belongs to
a fraction. A hyphen following the feet mark separates feet and inches. */

#[no_mangle]
pub unsafe extern "C" fn read_field_number(
    mut s: *mut i8,
    type_: i32,
    u: i32,
    out: *mut f64,
) -> bool {
    let mut buf: [i8; 512] = [0; 512];
    if s.is_null() || out.is_null() || strlen(s) >= size_of::<[i8; 512]>() {
        return false;
    }
    while isspace((*s as u8) as i32) != 0 {
        s = s.add(1);
    }
    let mut n: i32 = strlen(s) as i32;
    while n != 0 && isspace((*s.offset((n - 1) as isize) as u8) as i32) != 0 {
        n -= 1;
    }
    if n == 0 {
        return false;
    }
    memcpy(
        (&raw mut buf as *mut i8) as *mut c_void,
        s as *mut c_void,
        n as usize,
    );
    (*(&raw mut buf as *mut i8).offset(n as isize)) = 0 as i8;
    if field_literal(&raw mut buf as *mut i8, type_, u, out) {
        return true;
    }
    {
        let mut i: i32 = n - 1;
        'cycle3: while i > 0 {
            {
                let op: i8 = *(&raw mut buf as *mut i8).offset(i as isize);
                if (op as i32) != 43
                    && (op as i32) != 45
                    && (op as i32) != 42
                    && ((op as i32) != 47
                        || isspace(
                            (*(&raw mut buf as *mut i8).offset((i - 1) as isize) as u8) as i32,
                        ) == 0)
                {
                    {
                        i -= 1;
                        continue 'cycle3;
                    }
                }
                let mut last: i32 = i;
                while last > 0
                    && isspace(
                        (*(&raw mut buf as *mut i8).offset((last - 1) as isize) as u8) as i32,
                    ) != 0
                {
                    last -= 1;
                }
                if last == 0
                    || ((op as i32) == 45
                        && (*(&raw mut buf as *mut i8).offset((last - 1) as isize) as i32) == 39)
                {
                    {
                        i -= 1;
                        continue 'cycle3;
                    }
                }
                let tail: i8 = *(&raw mut buf as *mut i8).offset(last as isize);
                (*(&raw mut buf as *mut i8).offset(last as isize)) = 0 as i8;
                let mut a: f64 = 0.0f64;
                let mut b: f64 = 0.0f64;
                let right: *mut i8 = (&raw mut buf as *mut i8).offset(i as isize).offset(1isize);
                let mut ok: bool = field_literal(&raw mut buf as *mut i8, type_, u, &raw mut a);
                if (op as i32) == 43 || (op as i32) == 45 {
                    ok = (ok as i32) != 0
                        && (field_literal(right, type_, u, &raw mut b) as i32) != 0;
                } else if (op as i32) == 42 {
                    ok = ((ok as i32) != 0 && (parse_scalar(right, &raw mut b, true) as i32) != 0)
                        || ((parse_scalar(&raw mut buf as *mut i8, &raw mut a, true) as i32) != 0
                            && (field_literal(right, type_, u, &raw mut b) as i32) != 0);
                } else {
                    ok = (ok as i32) != 0
                        && (parse_scalar(right, &raw mut b, true) as i32) != 0
                        && b != 0.0f64;
                }
                (*(&raw mut buf as *mut i8).offset(last as isize)) = tail;
                if ok {
                    (*out) = if (op as i32) == 43 {
                        (a + b)
                    } else {
                        (if (op as i32) == 45 {
                            (a - b)
                        } else {
                            (if (op as i32) == 42 { (a * b) } else { (a / b) })
                        })
                    };
                    return (fpclassify(2, 1, -1i32, -2i32, 0, *out as f64) <= 0);
                }
            }
            i -= 1;
        }
    }
    return false;
}

static mut dialog_units: i32 = unsafe { (-1i32) };
static mut dialog_fraction: i32 = unsafe { 0 };
static mut dialog_dms: bool = unsafe { false };
unsafe fn field_units() -> i32 {
    return if dialog_units < 0 {
        units(plan())
    } else {
        dialog_units
    };
}

unsafe extern "C" fn number_style_changed(h: *mut c_void, edits: *mut Json, context: *mut c_void) {
    let choice: *mut Json = (if !get(edits, c"units".as_ptr().cast_mut()).is_null() {
        (edits as *mut c_void)
    } else {
        context
    }) as *mut Json;
    let value: *mut i8 = text(choice, c"units".as_ptr().cast_mut());
    let use_plan: bool = (*value) == 0 || strcmp(value, c"auto".as_ptr().cast_mut()) == 0;
    enable_inspector_field(
        h,
        c"fraction".as_ptr().cast_mut(),
        ((if (use_plan as i32) != 0 {
            ((units(plan()) < MM) as i32)
        } else {
            ((strcmp(value, c"in".as_ptr().cast_mut()) == 0
                || strcmp(value, c"ft-in".as_ptr().cast_mut()) == 0) as i32)
        }) != 0),
    );
}

unsafe fn number_style(h: *mut c_void) {
    let draft: *mut Json = node(OBJECT);
    if dialog_units >= 0 {
        setstr(
            draft,
            c"units".as_ptr().cast_mut(),
            *(&raw mut unit_names as *mut *mut i8).offset(dialog_units as isize),
        );
    }
    if dialog_fraction != 0 {
        let mut buf: [i8; 16] = [0; 16];
        snprintf(
            &raw mut buf as *mut i8,
            size_of::<[i8; 16]>(),
            c"%d".as_ptr().cast_mut(),
            dialog_fraction,
        );
        setstr(
            draft,
            c"fraction".as_ptr().cast_mut(),
            &raw mut buf as *mut i8,
        );
    }
    setstr(
        draft,
        c"angle".as_ptr().cast_mut(),
        if (dialog_dms as i32) != 0 {
            c"dms".as_ptr().cast_mut()
        } else {
            c"decimal".as_ptr().cast_mut()
        },
    );
    let mut options: [Setting; 4] = [Setting { page: wide_ptr!("Format"), path: c"units".as_ptr().cast_mut(), label: wide_ptr!("Distances"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"auto=Use plan units|ft-in=Feet and inches|in=Inches|mm=Millimeters|cm=Centimeters|m=Meters".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Format"), path: c"fraction".as_ptr().cast_mut(), label: wide_ptr!("Inch precision"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"0=Use plan precision|2=1/2|4=1/4|8=1/8|16=1/16|32=1/32|64=1/64".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Format"), path: c"angle".as_ptr().cast_mut(), label: wide_ptr!("Angles"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"decimal=Decimal degrees|dms=Degrees, minutes, seconds".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Format"), path: c"duration".as_ptr().cast_mut(), label: wide_ptr!("Applies to"), type_: READ_FIELD, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"Dialogs during this session".as_ptr().cast_mut(), ..zeroed() }];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Dialog Number and Angle Style"),
        target: draft,
        fields: &raw mut options as *mut Setting,
        count: ((size_of::<[Setting; 4]>() / size_of::<Setting>()) as i32),
        owner: h,
        ..zeroed()
    };
    ui.on_edit = number_style_changed as *mut c_void;
    ui.context = draft as *mut c_void;
    if inspect_settings(&raw mut ui) {
        dialog_units = -1i32;
        {
            let mut k: i32 = FEET;
            while k <= METERS {
                if is(
                    draft,
                    c"units".as_ptr().cast_mut(),
                    *(&raw mut unit_names as *mut *mut i8).offset(k as isize),
                ) {
                    dialog_units = k;
                }
                k += 1;
            }
        }
        dialog_fraction = atoi(text(draft, c"fraction".as_ptr().cast_mut()));
        dialog_dms = is(
            draft,
            c"angle".as_ptr().cast_mut(),
            c"dms".as_ptr().cast_mut(),
        );
    }
    drop(draft);
}

#[no_mangle]
pub unsafe extern "C" fn parse_setting(
    f: *mut Setting,
    s: *mut i8,
    units0: i32,
    out: *mut *mut Json,
) -> bool {
    (*out) = null_mut::<Json>();
    if (*f).type_ == LABEL || (*f).type_ == CHOICE || (*f).type_ == HEX_COLOR {
        if (*f).type_ == HEX_COLOR && (*s as i32) != 0 && !valid_color(s) {
            return false;
        }
        (*out) = string_value(s);
        return true;
    }
    if (*f).type_ == CHECK_BOX {
        if !(strcmp(s, c"0".as_ptr().cast_mut()) == 0)
            && !(strcmp(s, c"1".as_ptr().cast_mut()) == 0)
        {
            return false;
        }
        (*out) = node(J_BOOL);
        (*(*out)).number = ((strcmp(s, c"1".as_ptr().cast_mut()) == 0) as i32) as f64;
        return true;
    }
    let mut x: f64 = 0.0;
    if (*f).type_ == PAPER_HEIGHT {
        let mut end: *mut i8 = null_mut::<i8>();
        x = strtod(s, &raw mut end);
        let numeric: bool = end != s;
        while isspace((*end as u8) as i32) != 0 {
            end = end.add(1);
        }
        if !numeric
            || _strnicmp(end, c"pt".as_ptr().cast_mut(), 2usize) != 0
            || (*end.offset(
                (2usize + strspn(end.offset(2isize), c" \t\r\n".as_ptr().cast_mut())) as isize,
            ) as i32)
                != 0
        {
            if !read_field_number(s, PAPER_LENGTH, units0, &raw mut x) {
                return false;
            }
            x *= 72.0f64 / 0.718f64;
        }
    } else if !read_field_number(s, (*f).type_, units0, &raw mut x)
        || ((*f).type_ == POSITIVE && x <= 0.0f64)
        || ((*f).type_ == INTEGER && floor(x) != x)
    {
        return false;
    }
    if (*f).type_ == PITCH_ANGLE {
        if x < 0.0f64 || x >= 90.0f64 {
            return false;
        }
        x = 12.0f64 * tan((x * 3.141592653589793f64) / 180.0f64);
        if fabs(x - (*f).min) < 1e-08f64 {
            x = (*f).min;
        }
        if fabs(x - (*f).max) < 1e-08f64 {
            x = (*f).max;
        }
    }
    if (!(fpclassify(2, 1, -1i32, -2i32, 0, x as f64) <= 0)
        || fabs(x) > 10000000.0f64
        || ((*f).min < (*f).max && (x < (*f).min || x > (*f).max)))
    {
        return false;
    }
    (*out) = node(NUMBER);
    (*(*out)).number = if (*f).type_ == DEGREES {
        ((x * 3.141592653589793f64) / 180.0f64)
    } else {
        x
    };
    return true;
}

const ROWS: i32 = 9;
const FIELD_ID: i32 = 300;
const LABEL_ID: i32 = 400;
const SWATCH_ID: i32 = 500;
const LIST_SASH: i32 = 40;
const PREVIEW_SASH: i32 = 41;
#[repr(C)]
#[derive(Copy, Clone)]
struct InspectorColumns {
    pub frame: DialogLayout,
    pub compact: bool,
    pub list_width: i32,
    pub preview_width: i32,
    pub left: i32,
    pub extra: i32,
    pub origin: i32,
    pub start: i32,
    pub dragging: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct InspectorState {
    pub options: *mut Inspector,
    pub changes: *mut Json,
    pub page: i32,
    pub shown: [i32; 9],
    pub original: [i32; 9],
    pub n: i32,
    pub updating: bool,
    pub quiet: bool,
    pub pitch_degrees: bool,
    pub preview: SpecPreview,
    pub samples: [MaterialMap; 2],
    pub material_fields: *mut Setting,
    pub fixed_count: i32,
    pub pane: *mut c_void,
    pub schema: *mut Json,
    pub last: V,
    pub columns: InspectorColumns,
    pub active_page: [u16; 256],
}
unsafe fn focus_field(h: *mut c_void, s: *mut InspectorState) {
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*s).n {
            {
                let field: *mut c_void = GetDlgItem(h, FIELD_ID + i);
                let type_: i32 = (*(*(*s).options)
                    .fields
                    .offset(*(&raw mut (*s).shown as *mut i32).offset(i as isize) as isize))
                .type_;
                if field.is_null()
                    || IsWindowEnabled(field) == 0
                    || type_ == CHECK_BOX
                    || type_ == ACTION_FIELD
                    || type_ == READ_FIELD
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                SendMessageW(h, 40u32, field as u64, 1i64);
                if type_ != CHOICE {
                    SendMessageW(field, 177u32, 0u64, -1i32 as i64);
                }
                return;
            }
            i += 1;
        }
    }
    SendMessageW(h, 40u32, GetDlgItem(h, 11) as u64, 1i64);
}

unsafe extern "C" fn page_keys(
    child: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    sid: u64,
    data: u64,
) -> i64 {
    data;
    if msg == 130u32 {
        RemoveWindowSubclass(child, page_keys as *mut c_void, sid);
    }
    if ((msg == 135u32 || msg == 256u32)
        && (wp == 9u64 || wp == 117u64)
        && (GetKeyState(17) as i32) < 0
        && (GetKeyState(18) as i32) >= 0)
    {
        if msg == 135u32 {
            return DefSubclassProc(child, msg, wp, lp) | 4i64;
        }
        let h: *mut c_void = GetParent(child);
        let list: *mut c_void = GetDlgItem(h, 11);
        let s: *mut InspectorState = (GetWindowLongPtrW(
            h,
            ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
        ) as *mut InspectorState);
        let n: i32 = SendMessageW(list, 395u32, 0u64, 0i64) as i32;
        let row: i32 = SendMessageW(list, 392u32, 0u64, 0i64) as i32;
        if !s.is_null() && n > 1 && row >= 0 {
            let next: i32 = ((row
                + (if ((GetKeyState(16) as i32) < 0) {
                    (n - 1)
                } else {
                    1
                }))
                % n);
            let first: i32 = SendMessageW(list, 409u32, next as u64, 0i64) as i32;
            SendMessageW(list, 390u32, next as u64, 0i64);
            SendMessageW(
                h,
                273u32,
                (((((((11u64 & 65535u64) as u16) as u32)
                    | ((((1u64 & 65535u64) as u16) as u32) << 16)) as i32) as u32)
                    as u64),
                list as i64,
            );
            if (*s).page == first {
                focus_field(h, s);
            }
        }
        return 0i64;
    }
    return DefSubclassProc(child, msg, wp, lp);
}

unsafe fn current_value(s: *mut InspectorState, f: *mut Setting) -> *mut Json {
    let mut val: *mut Json = get((*s).changes, (*f).path);
    if val.is_null() {
        val = property((*(*s).options).target, (*f).path);
    }
    return if !val.is_null() {
        val
    } else {
        property((*(*s).options).defaults, (*f).path)
    };
}

// Choices use a stable stored value. Labels may change independently.

#[no_mangle]
pub unsafe extern "C" fn field_choice(
    f: *mut Setting,
    index: i32,
    value: *mut i8,
    capacity: usize,
    title: *mut u16,
) -> bool {
    if index < 0 {
        return false;
    }
    if !(*f).items.is_null() {
        let item: *mut Json = at((*f).items, index);
        if item.is_null() {
            return false;
        }
        let key: *mut i8 = if (*item).kind == STRING {
            str(item)
        } else {
            id(item)
        };
        let name: *mut i8 = if (*text(item, c"label".as_ptr().cast_mut()) as i32) != 0 {
            text(item, c"label".as_ptr().cast_mut())
        } else {
            text(item, c"name".as_ptr().cast_mut())
        };
        if strlen(key) >= capacity {
            return false;
        }
        strcpy(value, key);
        wide(title, 256, if (*name as i32) != 0 { name } else { key });
        return true;
    }
    let mut p: *mut i8 = (*f).options;
    if p.is_null() {
        return false;
    }
    {
        let mut i: i32 = 0;
        while i < index {
            {
                p = strchr(p, 124);
                if p.is_null() {
                    return false;
                }
                p = p.add(1);
            }
            i += 1;
        }
    }
    let n: usize = strcspn(p, c"|".as_ptr().cast_mut());
    let eq: *mut i8 = memchr(p as *mut c_void, 61, n) as *mut i8;
    let m: usize = if !eq.is_null() {
        (eq.offset_from(p) as usize)
    } else {
        n
    };
    if m >= capacity || n >= 512usize {
        return false;
    }
    memcpy(value as *mut c_void, p as *mut c_void, m);
    (*value.offset(m as isize)) = 0 as i8;
    let mut label0: [i8; 512] = [0; 512];
    if !eq.is_null() {
        let size: usize = n - m - 1usize;
        memcpy(
            (&raw mut label0 as *mut i8) as *mut c_void,
            eq.offset(1isize) as *mut c_void,
            size,
        );
        (*(&raw mut label0 as *mut i8).offset(size as isize)) = 0 as i8;
    } else {
        strcpy(&raw mut label0 as *mut i8, value);
    }
    wide(title, 256, &raw mut label0 as *mut i8);
    return true;
}

unsafe fn field_length(data: *mut u16, cap: i32, number0: f64) {
    let mut buf: [i8; 64] = [0; 64];
    let fraction: i32 = if dialog_fraction != 0 {
        dialog_fraction
    } else {
        plan_fraction(plan())
    };
    let decimals: i32 = plan_decimals(plan());
    format_measurement(
        &raw mut buf as *mut i8,
        number0,
        field_units(),
        fraction,
        decimals,
    );
    wide(data, cap, &raw mut buf as *mut i8);
}

unsafe fn fill_control(input: *mut c_void, state: *mut InspectorState, slot: i32, f: *mut Setting) {
    if (*f).type_ == ACTION_FIELD {
        let mut label: [u16; 256] = [0; 256];
        wide(
            &raw mut label as *mut u16,
            ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
            if !(*f).options.is_null() {
                (*f).options
            } else {
                c"Apply".as_ptr().cast_mut()
            },
        );
        SetWindowTextW(input, &raw mut label as *mut u16);
        return;
    }
    let value: *mut Json = current_value(state, f);
    let batch: bool = ((*(*state).options).mixed != (null_mut::<c_void>() as *mut Json));
    let mixed: bool = (batch as i32) != 0
        && (flag((*(*state).options).mixed, (*f).path) as i32) != 0
        && get((*state).changes, (*f).path).is_null();
    let check: bool = (*f).type_ == CHECK_BOX;
    let select: bool = (*f).type_ == CHOICE;
    let number0: f64 = if !value.is_null() && ((*value).kind == NUMBER || (*value).kind == J_BOOL) {
        (*value).number
    } else {
        (*f).initial
    };
    let mut data: [u16; 1024] = [0; 1024];
    if check {
        SendMessageW(
            input,
            241u32,
            (if (mixed as i32) != 0 {
                2
            } else {
                (if number0 != 0.0 { 1 } else { 0 })
            }) as u64,
            0i64,
        );
    } else if select {
        SendMessageW(input, 331u32, 0u64, 0i64);
        let mut current: i32 = -1i32;
        {
            let mut i: i32 = 0;
            'cycle1: while i < 4096 {
                {
                    let mut key: [i8; 512] = [0; 512];
                    if !field_choice(
                        f,
                        i,
                        &raw mut key as *mut i8,
                        size_of::<[i8; 512]>(),
                        &raw mut data as *mut u16,
                    ) {
                        break 'cycle1;
                    }
                    let pos: i32 =
                        SendMessageW(input, 323u32, 0u64, (&raw mut data as *mut u16) as i64)
                            as i32;
                    if pos < 0 {
                        break 'cycle1;
                    }
                    if (if !value.is_null() {
                        ((strcmp(&raw mut key as *mut i8, str(value)) == 0) as i32)
                    } else {
                        (if !(*f).items.is_null() && !(*f).options.is_null() {
                            ((strcmp(&raw mut key as *mut i8, (*f).options) == 0) as i32)
                        } else {
                            ((i == ((*f).initial as i32)) as i32)
                        })
                    }) != 0
                    {
                        current = pos;
                    }
                }
                i += 1;
            }
        }
        if (!mixed && current < 0 && !value.is_null() && (*str(value) as i32) != 0) {
            wide(
                &raw mut data as *mut u16,
                ((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32),
                str(value),
            );
            current = SendMessageW(input, 323u32, 0u64, (&raw mut data as *mut u16) as i64) as i32;
        }
        if batch {
            let unchanged: i32 =
                SendMessageW(input, 323u32, 0u64, wide_ptr!("No Change") as i64) as i32;
            if unchanged >= 0 {
                SendMessageW(input, 337u32, unchanged as u64, -2i32 as i64);
                if mixed {
                    current = unchanged;
                }
            }
        }
        SendMessageW(input, 334u32, current as u64, 0i64);
    } else {
        if mixed {
            wcscpy(&raw mut data as *mut u16, wide_ptr!("No Change"));
        } else if (*f).type_ == READ_FIELD {
            if (*f).options.is_null() && !value.is_null() && (*value).kind == NUMBER {
                swprintf(
                    &raw mut data as *mut u16,
                    (((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32) as usize),
                    wide_ptr!("%.10g"),
                    number0,
                );
            } else {
                wide(
                    &raw mut data as *mut u16,
                    ((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32),
                    if !(*f).options.is_null() {
                        (*f).options
                    } else {
                        str(value)
                    },
                );
            }
            SendMessageW(input, 207u32, 1u64, 0i64);
        } else if (*f).type_ == LABEL || (*f).type_ == HEX_COLOR {
            wide(
                &raw mut data as *mut u16,
                ((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32),
                if !value.is_null() {
                    str(value)
                } else {
                    (if !(*f).options.is_null() {
                        (*f).options
                    } else {
                        c"".as_ptr().cast_mut()
                    })
                },
            );
        } else if (*f).type_ == PAPER_LENGTH || (*f).type_ == PAPER_HEIGHT {
            let mut length0: [i8; 64] = [0; 64];
            let paper0: f64 = if (*f).type_ == PAPER_HEIGHT {
                ((number0 * 0.718f64) / 72.0f64)
            } else {
                number0
            };
            format_measurement(
                &raw mut length0 as *mut i8,
                paper0,
                if units(plan()) >= MM { MM } else { INCHES },
                64,
                1,
            );
            wide(
                &raw mut data as *mut u16,
                ((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32),
                &raw mut length0 as *mut i8,
            );
        } else if (*f).type_ == DISTANCE || (*f).type_ == POSITIVE {
            field_length(
                &raw mut data as *mut u16,
                ((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32),
                number0,
            );
        } else if (*f).type_ == ROOF_PITCH && ((*state).pitch_degrees as i32) != 0 {
            let degrees: f64 = (atan(number0 / 12.0f64) * 180.0f64) / 3.141592653589793f64;
            if dialog_dms {
                let mut buf: [i8; 64] = [0; 64];
                format_dms(&raw mut buf as *mut i8, degrees);
                wide(
                    &raw mut data as *mut u16,
                    ((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32),
                    &raw mut buf as *mut i8,
                );
            } else {
                swprintf(
                    &raw mut data as *mut u16,
                    (((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32) as usize),
                    wide_ptr!("%.10g"),
                    degrees,
                );
            }
        } else if (dialog_dms as i32) != 0 && ((*f).type_ == DEGREES || (*f).type_ == ANGLE_VALUE) {
            let mut buf: [i8; 64] = [0; 64];
            format_dms(
                &raw mut buf as *mut i8,
                if (*f).type_ == DEGREES {
                    ((number0 * 180.0f64) / 3.141592653589793f64)
                } else {
                    number0
                },
            );
            wide(
                &raw mut data as *mut u16,
                ((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32),
                &raw mut buf as *mut i8,
            );
        } else {
            swprintf(
                &raw mut data as *mut u16,
                (((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32) as usize),
                wide_ptr!("%.10g"),
                if (*f).type_ == DEGREES {
                    ((number0 * 180.0f64) / 3.141592653589793f64)
                } else {
                    number0
                },
            );
        }
        SetWindowTextW(input, &raw mut data as *mut u16);
        SendMessageW(input, 197u32, 1023u64, 0i64);
        SendMessageW(input, 185u32, 0u64, 0i64);
    }
    (*(&raw mut (*state).original as *mut i32).offset(slot as isize)) = SendMessageW(
        input,
        (if (select as i32) != 0 {
            327
        } else {
            (if (check as i32) != 0 { 240 } else { 184 })
        }) as u32,
        0u64,
        0i64,
    ) as i32;
}

/* For dependent values set by on_edit. Refresh only the field that was
computed, so partially typed values in the other controls are retained. */

#[no_mangle]
pub unsafe extern "C" fn refresh_inspector_field(h: *mut c_void, path: *mut i8) {
    let s: *mut InspectorState = (GetWindowLongPtrW(
        h,
        ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
    ) as *mut InspectorState);
    if s.is_null() {
        return;
    }
    {
        let mut i: i32 = 0;
        while i < (*s).n {
            {
                let field0: *mut Setting = (*(*s).options)
                    .fields
                    .offset(*(&raw mut (*s).shown as *mut i32).offset(i as isize) as isize);
                if strcmp((*field0).path, path) == 0 {
                    let before: bool = (*s).updating;
                    (*s).updating = true;
                    fill_control(GetDlgItem(h, FIELD_ID + i), s, i, field0);
                    (*s).updating = before;
                    return;
                }
            }
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn inspector_draft(initial: *mut Json, changes: *mut Json) -> *mut Json {
    let draft: *mut Json = copy(initial);
    {
        let mut i: i32 = 0;
        while i < count(changes) {
            {
                let v0: *mut Json = at(changes, i);
                assign_property(draft, (*v0).key, copy(v0));
            }
            i += 1;
        }
    }
    return draft;
}

#[no_mangle]
pub unsafe extern "C" fn sync_inspector_field(
    h: *mut c_void,
    initial: *mut Json,
    changes: *mut Json,
    next: *mut Json,
    key: *mut i8,
) {
    let mut current: *mut Json = get(changes, key);
    if current.is_null() {
        current = property(initial, key);
    }
    let value: *mut Json = property(next, key);
    if !value.is_null()
        && (current.is_null()
            || (*value).kind != (*current).kind
            || fabs((*value).number - (*current).number) > 1e-07f64
            || !(strcmp(str(current), str(value)) == 0))
    {
        put(changes, key, copy(value));
        refresh_inspector_field(h, key);
    }
}

#[no_mangle]
pub unsafe extern "C" fn enable_inspector_field(h: *mut c_void, path: *mut i8, enabled: bool) {
    let s: *mut InspectorState = (GetWindowLongPtrW(
        h,
        ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
    ) as *mut InspectorState);
    if s.is_null() {
        return;
    }
    {
        let mut i: i32 = 0;
        while i < (*s).n {
            if strcmp(
                (*(*(*s).options)
                    .fields
                    .offset(*(&raw mut (*s).shown as *mut i32).offset(i as isize) as isize))
                .path,
                path,
            ) == 0
            {
                EnableWindow(GetDlgItem(h, FIELD_ID + i), enabled as i32);
                EnableWindow(GetDlgItem(h, LABEL_ID + i), enabled as i32);
                let swatch: *mut c_void = GetDlgItem(h, SWATCH_ID + i);
                if !swatch.is_null() {
                    EnableWindow(swatch, enabled as i32);
                }
                return;
            }
            i += 1;
        }
    }
}

unsafe fn dialog_rect(h: *mut c_void, x: i32, y: i32, w: i32, height: i32) -> tagRECT {
    let mut r: tagRECT = tagRECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + height,
    };
    MapDialogRect(h, &raw mut r);
    return r;
}

unsafe fn position_control(h: *mut c_void, id0: i32, r: tagRECT) {
    let child: *mut c_void = GetDlgItem(h, id0);
    if !child.is_null() {
        MoveWindow(child, r.left, r.top, r.right - r.left, r.bottom - r.top, 1);
    }
}

// The field rows are created again whenever the page changes. Always calculate
// their bounds from the current columns so an edit survives a window resize.

unsafe fn field_bounds(
    h: *mut c_void,
    s: *mut InspectorState,
    slot: i32,
    type_: i32,
    l: *mut tagRECT,
    r: *mut tagRECT,
    button: *mut tagRECT,
) {
    let y: i32 = 28 + 21 * slot;
    (*l) = dialog_rect(h, 154, y + 2, 121, 16);
    (*r) = dialog_rect(
        h,
        278,
        y,
        if type_ == HEX_COLOR { 116 } else { 151 },
        if type_ == CHOICE { 160 } else { 16 },
    );
    (*button) = dialog_rect(h, 397, y, 32, 16);
    let left: i32 = (*s).columns.left;
    let extra: i32 = (*s).columns.extra;
    (*l).left += left;
    (*l).right += left + extra / 3;
    (*r).left += left + extra / 3;
    (*r).right += left + extra;
    OffsetRect(button, left + extra, 0);
}

unsafe fn field_control(h: *mut c_void, state: *mut InspectorState, slot: i32, f: *mut Setting) {
    let mut pitch_label: [u16; 128] = [0; 128];
    let mut caption: *mut u16 = (*f).label;
    if (*f).type_ == ROOF_PITCH {
        swprintf(
            &raw mut pitch_label as *mut u16,
            (((size_of::<[u16; 128]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("%ls (%ls)"),
            (*f).label,
            if ((*state).pitch_degrees as i32) != 0 {
                wide_ptr!("degrees")
            } else {
                wide_ptr!("rise in 12")
            },
        );
        caption = &raw mut pitch_label as *mut u16;
    }
    let batch: bool = ((*(*state).options).mixed != (null_mut::<c_void>() as *mut Json));
    let mut l: tagRECT = zeroed::<tagRECT>();
    let mut r: tagRECT = zeroed::<tagRECT>();
    let mut button: tagRECT = zeroed::<tagRECT>();
    field_bounds(
        h,
        state,
        slot,
        (*f).type_,
        &raw mut l,
        &raw mut r,
        &raw mut button,
    );
    let font: *mut c_void = SendMessageW(h, 49u32, 0u64, 0i64) as *mut c_void;
    let title: *mut c_void = CreateWindowExW(
        0u32,
        wide_ptr!("STATIC"),
        caption,
        ((1073741824 | 268435456) | 128) as u32,
        l.left,
        l.top,
        l.right - l.left,
        l.bottom - l.top,
        h,
        ((LABEL_ID + slot) as i64) as *mut c_void,
        app.instance,
        null_mut::<c_void>(),
    );
    let check: bool = (*f).type_ == CHECK_BOX;
    let select: bool = (*f).type_ == CHOICE;
    let action: bool = (*f).type_ == ACTION_FIELD;
    let style: u32 = (((1073741824 | 268435456) | 65536)
        | (if (action as i32) != 0 {
            0
        } else {
            (if (check as i32) != 0 {
                (if (batch as i32) != 0 { 6 } else { 3 })
            } else {
                (if (select as i32) != 0 {
                    (3 | 2097152)
                } else {
                    128
                })
            })
        })) as u32;
    let input: *mut c_void = CreateWindowExW(
        (if (check as i32) != 0 || (select as i32) != 0 || (action as i32) != 0 {
            0
        } else {
            512
        }) as u32,
        if (check as i32) != 0 || (action as i32) != 0 {
            wide_ptr!("BUTTON")
        } else {
            (if (select as i32) != 0 {
                wide_ptr!("COMBOBOX")
            } else {
                wide_ptr!("EDIT")
            })
        },
        wide_ptr!(""),
        style,
        r.left,
        r.top,
        r.right - r.left,
        r.bottom - r.top,
        h,
        ((FIELD_ID + slot) as i64) as *mut c_void,
        app.instance,
        null_mut::<c_void>(),
    );
    SendMessageW(title, 48u32, font as u64, 1i64);
    SendMessageW(input, 48u32, font as u64, 1i64);
    theme_control(input);
    SetWindowSubclass(input, page_keys as *mut c_void, 2u64, 0u64);
    if (*f).type_ == HEX_COLOR {
        let picker: *mut c_void = CreateWindowExW(
            0u32,
            wide_ptr!("BUTTON"),
            wide_ptr!("Pick..."),
            (((1073741824 | 268435456) | 65536) | 0) as u32,
            button.left,
            button.top,
            button.right - button.left,
            button.bottom - button.top,
            h,
            ((SWATCH_ID + slot) as i64) as *mut c_void,
            app.instance,
            null_mut::<c_void>(),
        );
        SendMessageW(picker, 48u32, font as u64, 1i64);
        theme_control(picker);
        SetWindowSubclass(picker, page_keys as *mut c_void, 2u64, 0u64);
    }
    fill_control(input, state, slot, f);
}

unsafe fn refresh_finish(h: *mut c_void, s: *mut InspectorState) {
    (*s).updating = true;
    let work: *mut Json = (*(*s).options).target;
    let texture: bool = (*text(work, c"texture".as_ptr().cast_mut()) as i32) != 0;
    {
        let mut i: i32 = 0;
        while i < (*s).n {
            {
                let f: *mut Setting = (*(*s).options)
                    .fields
                    .offset(*(&raw mut (*s).shown as *mut i32).offset(i as isize) as isize);
                let key: *mut i8 = (*f).path;
                let input: *mut c_void = GetDlgItem(h, FIELD_ID + i);
                let mut enabled: bool = true;
                if strcmp(key, c"_edit.useImage".as_ptr().cast_mut()) == 0 {
                    enabled = strncmp(
                        text(work, c"texture".as_ptr().cast_mut()),
                        c"asset:".as_ptr().cast_mut(),
                        6usize,
                    ) == 0
                        && (*text(work, c"imageColor".as_ptr().cast_mut()) as i32) != 0;
                } else if strcmp(key, c"_edit.pattern.rowOffset".as_ptr().cast_mut()) == 0 {
                    enabled = (is(
                        property(work, c"_edit.pattern".as_ptr().cast_mut()),
                        c"type".as_ptr().cast_mut(),
                        c"grid-offset".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                        || (is(
                            property(work, c"_edit.pattern".as_ptr().cast_mut()),
                            c"type".as_ptr().cast_mut(),
                            c"grid-step".as_ptr().cast_mut(),
                        ) as i32)
                            != 0;
                } else if strcmp(key, c"patternSync".as_ptr().cast_mut()) == 0
                    || strcmp(key, c"_edit.width".as_ptr().cast_mut()) == 0
                    || strcmp(key, c"_edit.height".as_ptr().cast_mut()) == 0
                    || strcmp(key, c"_edit.retain".as_ptr().cast_mut()) == 0
                    || strcmp(key, c"_edit.x".as_ptr().cast_mut()) == 0
                    || strcmp(key, c"_edit.y".as_ptr().cast_mut()) == 0
                    || strcmp(key, c"angle".as_ptr().cast_mut()) == 0
                    || strcmp(key, c"bump".as_ptr().cast_mut()) == 0
                    || strcmp(key, c"_edit.blend".as_ptr().cast_mut()) == 0
                    || strcmp(key, c"tint".as_ptr().cast_mut()) == 0
                {
                    enabled = texture;
                }
                EnableWindow(input, enabled as i32);
                let picker: *mut c_void = GetDlgItem(h, SWATCH_ID + i);
                if !picker.is_null() {
                    EnableWindow(picker, enabled as i32);
                }
                if GetFocus() != input || (*f).type_ == CHECK_BOX {
                    fill_control(input, s, i, f);
                }
            }
            i += 1;
        }
    }
    (*s).updating = false;
}

// Different controls describe the same ceiling or floor datum. Keep the
// latest edit so a later adjustment on another page cannot be overwritten.

unsafe fn record_room_change(s: *mut InspectorState, path: *mut i8) {
    let e: *mut Json = (*s).changes;
    let mut groups: [[*mut i8; 5]; 5] = [
        [
            c"ceiling.height".as_ptr().cast_mut(),
            c"_rough".as_ptr().cast_mut(),
            c"_finished".as_ptr().cast_mut(),
            c"_ceilingElevation".as_ptr().cast_mut(),
            c"followHeight".as_ptr().cast_mut(),
        ],
        {
            let mut values = [null_mut::<i8>(); 5];
            values[0] = c"structure.floorOffset".as_ptr().cast_mut();
            values[1] = c"_floorElevation".as_ptr().cast_mut();
            values
        },
        {
            let mut values = [null_mut::<i8>(); 5];
            values[0] = c"_flat".as_ptr().cast_mut();
            values[1] = c"ceiling.type".as_ptr().cast_mut();
            values
        },
        {
            let mut values = [null_mut::<i8>(); 5];
            values[0] = c"structure.floorFinish".as_ptr().cast_mut();
            values[1] = c"_resetFinish".as_ptr().cast_mut();
            values
        },
        {
            let mut values = [null_mut::<i8>(); 5];
            values[0] = c"ceiling.finish".as_ptr().cast_mut();
            values[1] = c"_resetCeilingFinish".as_ptr().cast_mut();
            values
        },
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[[*mut i8; 5]; 5]>() / size_of::<[*mut i8; 5]>()) as i32)) {
            {
                let mut j: i32 = 0;
                while (j < ((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32)
                    && !(*((&raw mut groups as *mut [*mut i8; 5]).offset(i as isize)
                        as *mut *mut i8)
                        .offset(j as isize))
                    .is_null())
                {
                    if strcmp(
                        path,
                        *((&raw mut groups as *mut [*mut i8; 5]).offset(i as isize)
                            as *mut *mut i8)
                            .offset(j as isize),
                    ) == 0
                    {
                        {
                            let mut k: i32 = 0;
                            while (k < ((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32)
                                && !(*((&raw mut groups as *mut [*mut i8; 5]).offset(i as isize)
                                    as *mut *mut i8)
                                    .offset(k as isize))
                                .is_null())
                            {
                                if k != j {
                                    unset(
                                        e,
                                        *((&raw mut groups as *mut [*mut i8; 5]).offset(i as isize)
                                            as *mut *mut i8)
                                            .offset(k as isize),
                                    );
                                }
                                k += 1;
                            }
                        }
                        return;
                    }
                    j += 1;
                }
            }
            i += 1;
        }
    }
}

unsafe fn update_texture_fields(s: *mut InspectorState) {
    (*(*s).options).count = (*s).fixed_count
        + texture_fields(
            (*(*s).options).target,
            (*s).material_fields.offset((*s).fixed_count as isize),
        );
}

#[no_mangle]
pub unsafe extern "C" fn no_change_text(mut value: *mut u16) -> bool {
    while iswctype(*value, 8u16) != 0 {
        value = value.add(1);
    }
    let mut n: usize = wcslen(value);
    while n != 0 && iswctype(*value.offset((n - 1usize) as isize), 8u16) != 0 {
        n -= 1;
    }
    return (n == 1usize && (towlower(*value) as i32) == (110u16 as i32))
        || (n == 9usize && _wcsnicmp(value, wide_ptr!("No Change"), 9usize) == 0);
}

unsafe fn collect_fields(h: *mut c_void, state: *mut InspectorState) -> bool {
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*state).n {
            {
                let f: *mut Setting = (*(*state).options)
                    .fields
                    .offset(*(&raw mut (*state).shown as *mut i32).offset(i as isize) as isize);
                if (*f).type_ == READ_FIELD || (*f).type_ == ACTION_FIELD {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let input: *mut c_void = GetDlgItem(h, FIELD_ID + i);
                let mut data: [u16; 1024] = [0; 1024];
                let mut buf: [i8; 4096] = [0; 4096];
                if (*f).type_ == CHOICE || (*f).type_ == CHECK_BOX {
                    let previous: i32 =
                        *(&raw mut (*state).original as *mut i32).offset(i as isize);
                    let value: i32 = SendMessageW(
                        input,
                        (if (*f).type_ == CHOICE { 327 } else { 240 }) as u32,
                        0u64,
                        0i64,
                    ) as i32;
                    if value == previous {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    if !(*(*state).options).mixed.is_null()
                        && (if (*f).type_ == CHECK_BOX {
                            ((value == 2) as i32)
                        } else {
                            ((SendMessageW(input, 336u32, value as u64, 0i64) == (-2i32 as i64))
                                as i32)
                        }) != 0
                    {
                        unset((*state).changes, (*f).path);
                        (*(&raw mut (*state).original as *mut i32).offset(i as isize)) = value;
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    if (*f).type_ == CHECK_BOX {
                        strcpy(
                            &raw mut buf as *mut i8,
                            if value != 0 {
                                c"1".as_ptr().cast_mut()
                            } else {
                                c"0".as_ptr().cast_mut()
                            },
                        );
                    } else if !field_choice(
                        f,
                        value,
                        &raw mut buf as *mut i8,
                        size_of::<[i8; 4096]>(),
                        &raw mut data as *mut u16,
                    ) {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    (*(&raw mut (*state).original as *mut i32).offset(i as isize)) = value;
                } else {
                    if SendMessageW(input, 184u32, 0u64, 0i64) == 0 {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    GetWindowTextW(
                        input,
                        &raw mut data as *mut u16,
                        ((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32),
                    );
                    if !(*(*state).options).mixed.is_null()
                        && ((*f).type_ != LABEL
                            || (flag((*(*state).options).mixed, (*f).path) as i32) != 0)
                        && (no_change_text(&raw mut data as *mut u16) as i32) != 0
                    {
                        unset((*state).changes, (*f).path);
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    if (WideCharToMultiByte(
                        65001u32,
                        128u32,
                        &raw mut data as *mut u16,
                        -1i32,
                        &raw mut buf as *mut i8,
                        (size_of::<[i8; 4096]>() as i32),
                        null_mut::<i8>(),
                        null_mut::<i32>(),
                    ) == 0)
                    {
                        return false;
                    }
                }
                let mut value: *mut Json = null_mut::<Json>();
                let mut input_field: Setting = *f;
                if (*f).type_ == ROOF_PITCH && ((*state).pitch_degrees as i32) != 0 {
                    input_field.type_ = PITCH_ANGLE;
                }
                let paper0: bool = (*f).type_ == PAPER_LENGTH || (*f).type_ == PAPER_HEIGHT;
                if !parse_setting(
                    &raw mut input_field,
                    &raw mut buf as *mut i8,
                    if (paper0 as i32) != 0 {
                        units(plan())
                    } else {
                        field_units()
                    },
                    &raw mut value,
                ) {
                    if (*state).quiet {
                        return false;
                    }
                    let mut info: [u16; 256] = [0; 256];
                    if (*f).type_ == HEX_COLOR {
                        wcscpy(
                            &raw mut info as *mut u16,
                            wide_ptr!("Enter a color such as #347ABC."),
                        );
                    } else if paper0 {
                        wcscpy(
                            &raw mut info as *mut u16,
                            if (*f).type_ == PAPER_HEIGHT {
                                wide_ptr!("Enter a character height such as 1/8 in, 3 mm or 10 pt.")
                            } else {
                                wide_ptr!("Enter a paper measurement such as 1/8 in or 3 mm within the allowed range.")
                            },
                        );
                    } else if input_field.type_ == PITCH_ANGLE {
                        swprintf(
                            &raw mut info as *mut u16,
                            (((size_of::<[u16; 256]>() / size_of::<u16>()) as i32) as usize),
                            wide_ptr!("Enter a pitch from %.5g to %.5g degrees."),
                            (atan((*f).min / 12.0f64) * 180.0f64) / 3.141592653589793f64,
                            (atan((*f).max / 12.0f64) * 180.0f64) / 3.141592653589793f64,
                        );
                    } else if (*f).min < (*f).max
                        && (*f).type_ != DISTANCE
                        && (*f).type_ != POSITIVE
                    {
                        swprintf(
                            &raw mut info as *mut u16,
                            (((size_of::<[u16; 256]>() / size_of::<u16>()) as i32) as usize),
                            wide_ptr!("Enter %ls from %g to %g."),
                            if (*f).type_ == INTEGER {
                                wide_ptr!("a whole number")
                            } else {
                                wide_ptr!("a number")
                            },
                            (*f).min,
                            (*f).max,
                        );
                    } else {
                        wcscpy(
                            &raw mut info as *mut u16,
                            wide_ptr!("Check the measurement or number and its allowed range."),
                        );
                    }
                    SetDlgItemTextW(h, 13, &raw mut info as *mut u16);
                    SetFocus(input);
                    SendMessageW(input, 177u32, 0u64, -1i32 as i64);
                    return false;
                }
                if !get((*state).schema, c"_rough".as_ptr().cast_mut()).is_null() {
                    record_room_change(state, (*f).path);
                    if (*f).type_ == DISTANCE || (*f).type_ == POSITIVE {
                        SendMessageW(input, 185u32, 0u64, 0i64);
                    }
                }
                if (*(*state).options).material {
                    change_finish((*(*state).options).target, (*f).path, value);
                    if strcmp((*f).path, c"texture".as_ptr().cast_mut()) == 0
                        && !(*state).material_fields.is_null()
                    {
                        update_texture_fields(state);
                        page_list(h, state);
                    }
                    {
                        let mut j: i32 = 0;
                        while (j
                            < ((size_of::<[MaterialMap; 2]>() / size_of::<MaterialMap>()) as i32))
                        {
                            free_material_map(
                                (&raw mut (*state).samples as *mut MaterialMap).offset(j as isize),
                            );
                            j += 1;
                        }
                    }
                    if (*f).type_ != CHOICE && (*f).type_ != CHECK_BOX {
                        SendMessageW(input, 185u32, 0u64, 0i64);
                    }
                } else {
                    put((*state).changes, (*f).path, value);
                }
            }
            i += 1;
        }
    }
    SetDlgItemTextW(h, 13, wide_ptr!(""));
    if !(*(*state).options).on_edit.is_null() && !(*state).updating {
        (*state).updating = true;
        transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, *mut Json, *mut c_void)>(
            (*(*state).options).on_edit,
        )(h, (*state).changes, (*(*state).options).context);
        (*state).updating = false;
        if !(*(*state).options).validation_error.is_null() {
            SetDlgItemTextW(h, 13, (*(*state).options).validation_error);
            return false;
        }
    }
    return true;
}

unsafe fn show_page(h: *mut c_void, s: *mut InspectorState, start: i32) {
    (*s).updating = true;
    {
        let mut i: i32 = 0;
        while i < (*s).n {
            {
                let field0: *mut c_void = GetDlgItem(h, FIELD_ID + i);
                DestroyWindow(field0);
                DestroyWindow(GetDlgItem(h, LABEL_ID + i));
                let picker: *mut c_void = GetDlgItem(h, SWATCH_ID + i);
                if !picker.is_null() {
                    DestroyWindow(picker);
                }
            }
            i += 1;
        }
    }
    (*s).page = start;
    (*s).n = 0;
    if start < 0 {
        SetDlgItemTextW(h, 12, wide_ptr!("No matching settings"));
    } else {
        let fields: *mut Setting = (*(*s).options).fields;
        let row: i32 = SendDlgItemMessageW(h, 11, 392u32, 0u64, 0i64) as i32;
        if (row >= 0
            && SendDlgItemMessageW(h, 11, 394u32, row as u64, 0i64)
                < (((size_of::<[u16; 256]>() / size_of::<u16>()) as i32) as i64))
        {
            SendDlgItemMessageW(
                h,
                11,
                393u32,
                row as u64,
                (&raw mut (*s).active_page as *mut u16) as i64,
            );
        }
        SetDlgItemTextW(h, 12, (*fields.offset(start as isize)).page);
        {
            let mut i: i32 = start;
            while (i < (*(*s).options).count
                && (*s).n < ROWS
                && wcscmp(
                    (*fields.offset(i as isize)).page,
                    (*fields.offset(start as isize)).page,
                ) == 0)
            {
                {
                    (*(&raw mut (*s).shown as *mut i32).offset((*s).n as isize)) = i;
                    field_control(
                        h,
                        s,
                        {
                            let place = &raw mut (*s).n;
                            let old = *place;
                            *place += 1;
                            old
                        },
                        fields.offset(i as isize),
                    );
                }
                i += 1;
            }
        }
    }
    (*s).updating = false;
    if (*(*s).options).material {
        refresh_finish(h, s);
    }
    if !(*s).pane.is_null() {
        page_preview(h, s);
    }
    if !(*(*s).options).on_edit.is_null() && start >= 0 {
        (*s).updating = true;
        transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, *mut Json, *mut c_void)>(
            (*(*s).options).on_edit,
        )(h, (*s).changes, (*(*s).options).context);
        (*s).updating = false;
    }
}

unsafe fn page_list(h: *mut c_void, s: *mut InspectorState) {
    let mut query: [u16; 256] = [0; 256];
    GetDlgItemTextW(
        h,
        10,
        &raw mut query as *mut u16,
        ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
    );
    let fields: *mut Setting = (*(*s).options).fields;
    SendDlgItemMessageW(h, 11, 388u32, 0u64, 0i64);
    let mut best: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < (*(*s).options).count {
            let name: *mut u16 = (*fields.offset(i as isize)).page;
            let mut part: i32 = 0;
            'cycle2: while (i < (*(*s).options).count
                && wcscmp((*fields.offset(i as isize)).page, name) == 0)
            {
                let first: i32 = i;
                let mut match_: bool = contains_text(name, &raw mut query as *mut u16);
                while (i < (*(*s).options).count
                    && i - first < ROWS
                    && wcscmp((*fields.offset(i as isize)).page, name) == 0)
                {
                    if contains_text(
                        (*fields.offset(i as isize)).label,
                        &raw mut query as *mut u16,
                    ) {
                        match_ = true;
                    }
                    i += 1;
                }
                part += 1;
                if !match_ {
                    {
                        continue 'cycle2;
                    }
                }
                let mut title: [u16; 256] = [0; 256];
                if part > 1 {
                    swprintf(
                        &raw mut title as *mut u16,
                        (((size_of::<[u16; 256]>() / size_of::<u16>()) as i32) as usize),
                        wide_ptr!("%ls (%d)"),
                        name,
                        part,
                    );
                } else {
                    swprintf(
                        &raw mut title as *mut u16,
                        (((size_of::<[u16; 256]>() / size_of::<u16>()) as i32) as usize),
                        wide_ptr!("%ls"),
                        name,
                    );
                }
                let row: i32 = list_add(h, &raw mut title as *mut u16, first);
                if (first == (*s).page
                    || ((*s).page < 0
                        && !(*(*s).options).initial_page.is_null()
                        && wcscmp(&raw mut title as *mut u16, (*(*s).options).initial_page) == 0))
                {
                    best = row;
                }
            }
        }
    }
    SendDlgItemMessageW(h, 11, 390u32, best as u64, 0i64);
}

unsafe fn filter_pages(h: *mut c_void, s: *mut InspectorState) {
    if !collect_fields(h, s) {
        return;
    }
    page_list(h, s);
    show_page(h, s, list_index(h));
}

const PREVIEW_PANE: i32 = 30;
const PREVIEW_MODE: i32 = 31;
const PREVIEW_FIT: i32 = 32;
const PREVIEW_ORBIT: i32 = 33;
const PREVIEW_COLOR: i32 = 34;
const PREVIEW_WEIGHT: i32 = 35;
const PREVIEW_TIMER: i32 = 36;
static mut last_technique: i32 = unsafe { 0 };
unsafe fn flat_preview(s: *mut InspectorState) -> bool {
    if (*(*s).options).material {
        return (*s).preview.technique >= 4;
    }
    return !(*s).preview.ground.valid || (*s).preview.technique >= 3;
}

unsafe fn page_preview(h: *mut c_void, s: *mut InspectorState) {
    if (*(*s).options).material {
        InvalidateRect((*s).pane, null_mut::<tagRECT>(), 0);
        return;
    }
    if !(*s).preview.room.valid || (*s).page < 0 {
        return;
    }
    let page: *mut u16 = (*(*(*s).options).fields.offset((*s).page as isize)).page;
    let section: bool = wcscmp(page, wide_ptr!("Structure")) == 0
        || wcscmp(page, wide_ptr!("Ceiling")) == 0
        || wcscmp(page, wide_ptr!("Tray and coffers")) == 0;
    if (section as i32) != (((*s).preview.technique == 4) as i32) {
        (*s).preview.technique = if (section as i32) != 0 {
            4
        } else {
            last_technique
        };
        preview_reset(&raw mut (*s).preview);
        SendDlgItemMessageW(h, PREVIEW_MODE, 334u32, (*s).preview.technique as u64, 0i64);
    }
    SetTimer(h, PREVIEW_TIMER as u64, 1u32, null_mut::<c_void>());
}

unsafe fn refresh_room_fields(h: *mut c_void, s: *mut InspectorState) {
    let d: RoomSection = (*s).preview.room;
    if !d.valid
        || !(*(*s).options).mixed.is_null()
        || get((*s).schema, c"_rough".as_ptr().cast_mut()).is_null()
    {
        return;
    }
    let edits: *mut Json = (*s).changes;
    let t: *mut Json = find_id(
        get((*s).preview.plan, c"roomTags".as_ptr().cast_mut()),
        id(app.sel),
    );
    let c: *mut Json = get(t, c"ceiling".as_ptr().cast_mut());
    if !get(edits, c"_rough".as_ptr().cast_mut()).is_null()
        || !get(edits, c"_finished".as_ptr().cast_mut()).is_null()
        || !get(edits, c"_ceilingElevation".as_ptr().cast_mut()).is_null()
    {
        setnum(
            edits,
            c"ceiling.height".as_ptr().cast_mut(),
            number(c, c"height".as_ptr().cast_mut(), d.ceiling),
        );
        unset(edits, c"_rough".as_ptr().cast_mut());
        unset(edits, c"_finished".as_ptr().cast_mut());
        unset(edits, c"_ceilingElevation".as_ptr().cast_mut());
    }
    if !get(edits, c"_floorElevation".as_ptr().cast_mut()).is_null() {
        setnum(edits, c"structure.floorOffset".as_ptr().cast_mut(), d.floor);
        unset(edits, c"_floorElevation".as_ptr().cast_mut());
    }
    (*s).updating = true;
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*s).n {
            {
                let f: *mut Setting = (*(*s).options)
                    .fields
                    .offset(*(&raw mut (*s).shown as *mut i32).offset(i as isize) as isize);
                let key: *mut i8 = (*f).path;
                let field0: *mut c_void = GetDlgItem(h, FIELD_ID + i);
                if (*f).type_ == CHECK_BOX {
                    let mut state: bool = false;
                    if strcmp(key, c"_resetCeilingFinish".as_ptr().cast_mut()) == 0 {
                        state = get(c, c"finish".as_ptr().cast_mut()).is_null();
                    } else if strcmp(key, c"_resetFinish".as_ptr().cast_mut()) == 0 {
                        state = property(t, c"structure.floorFinish".as_ptr().cast_mut()).is_null();
                    } else if strcmp(key, c"followHeight".as_ptr().cast_mut()) == 0 {
                        state = get(c, c"height".as_ptr().cast_mut()).is_null();
                    } else if strcmp(key, c"_flat".as_ptr().cast_mut()) == 0 {
                        state =
                            !is(
                                c,
                                c"type".as_ptr().cast_mut(),
                                c"vaulted".as_ptr().cast_mut(),
                            ) && !is(
                                c,
                                c"type".as_ptr().cast_mut(),
                                c"cathedral".as_ptr().cast_mut(),
                            ) && !is(c, c"type".as_ptr().cast_mut(), c"none".as_ptr().cast_mut());
                    } else if strcmp(key, c"ceiling.followRoof".as_ptr().cast_mut()) == 0 {
                        state = option(c, c"followRoof".as_ptr().cast_mut(), true);
                    } else {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    (*(&raw mut (*s).original as *mut i32).offset(i as isize)) =
                        if (state as i32) != 0 { 1 } else { 0 };
                    SendMessageW(
                        field0,
                        241u32,
                        *(&raw mut (*s).original as *mut i32).offset(i as isize) as u64,
                        0i64,
                    );
                } else if strcmp(key, c"ceiling.type".as_ptr().cast_mut()) == 0 {
                    let mut option0: [i8; 32] = [0; 32];
                    let mut title: [u16; 256] = [0; 256];
                    {
                        let mut j: i32 = 0;
                        'cycle2: while field_choice(
                            f,
                            j,
                            &raw mut option0 as *mut i8,
                            size_of::<[i8; 32]>(),
                            &raw mut title as *mut u16,
                        ) {
                            if strcmp(
                                &raw mut option0 as *mut i8,
                                if (*text(c, c"type".as_ptr().cast_mut()) as i32) != 0 {
                                    text(c, c"type".as_ptr().cast_mut())
                                } else {
                                    c"flat".as_ptr().cast_mut()
                                },
                            ) == 0
                            {
                                (*(&raw mut (*s).original as *mut i32).offset(i as isize)) = j;
                                SendMessageW(field0, 334u32, j as u64, 0i64);
                                break 'cycle2;
                            }
                            j += 1;
                        }
                    }
                } else if ((*f).type_ == DISTANCE || (*f).type_ == POSITIVE) && GetFocus() != field0
                {
                    let mut v0: f64 = 0.0;
                    if strcmp(key, c"_rough".as_ptr().cast_mut()) == 0 {
                        v0 = (d.ceiling - d.floor) + d.floor_finish;
                    } else if strcmp(key, c"_finished".as_ptr().cast_mut()) == 0 {
                        v0 = d.ceiling - d.floor - d.finish;
                    } else if strcmp(key, c"_ceilingElevation".as_ptr().cast_mut()) == 0 {
                        v0 = d.base + d.ceiling;
                    } else if strcmp(key, c"_floorElevation".as_ptr().cast_mut()) == 0 {
                        v0 = d.base + d.floor;
                    } else if strcmp(key, c"structure.floorOffset".as_ptr().cast_mut()) == 0 {
                        v0 = d.floor;
                    } else if strcmp(key, c"structure.floorFinish".as_ptr().cast_mut()) == 0 {
                        v0 = d.floor_finish;
                    } else if strcmp(key, c"ceiling.height".as_ptr().cast_mut()) == 0 {
                        v0 = d.ceiling;
                    } else if strcmp(key, c"ceiling.finish".as_ptr().cast_mut()) == 0 {
                        v0 = d.finish;
                    } else {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    let mut buf: [u16; 64] = [0; 64];
                    field_length(
                        &raw mut buf as *mut u16,
                        ((size_of::<[u16; 64]>() / size_of::<u16>()) as i32),
                        v0,
                    );
                    SetWindowTextW(field0, &raw mut buf as *mut u16);
                    SendMessageW(field0, 185u32, 0u64, 0i64);
                }
            }
            i += 1;
        }
    }
    (*s).updating = false;
}

unsafe fn update_preview(h: *mut c_void, s: *mut InspectorState) {
    if (*s).pane.is_null() {
        return;
    }
    if !(*(*s).options).diagram.is_null() {
        InvalidateRect((*s).pane, null_mut::<tagRECT>(), 0);
        return;
    }
    if (*(*s).options).material {
        refresh_finish(h, s);
        InvalidateRect((*s).pane, null_mut::<tagRECT>(), 0);
        return;
    }
    let draft: *mut Json = spec_model((*s).schema, (*s).changes);
    if draft.is_null() {
        return;
    }
    preview_model(&raw mut (*s).preview, draft);
    refresh_room_fields(h, s);
    EnableWindow(GetDlgItem(h, PREVIEW_ORBIT), !flat_preview(s) as i32);
    EnableWindow(
        GetDlgItem(h, PREVIEW_WEIGHT),
        ((flat_preview(s) as i32) != 0 && (*s).preview.technique != 4) as i32,
    );
    InvalidateRect((*s).pane, null_mut::<tagRECT>(), 0);
}

unsafe extern "C" fn pane_proc(
    h: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    subclass: u64,
    data: u64,
) -> i64 {
    subclass;
    let s: *mut InspectorState = data as *mut InspectorState;
    let p: *mut SpecPreview = &raw mut (*s).preview;
    if msg == 20u32 {
        return 1i64;
    }
    if msg == 15u32 || (msg == 792u32 && wp != 0 && !(*(*s).options).diagram.is_null()) {
        let mut ps: tagPAINTSTRUCT = zeroed::<tagPAINTSTRUCT>();
        let dc: *mut c_void = if msg == 792u32 {
            (wp as *mut c_void)
        } else {
            BeginPaint(h, &raw mut ps)
        };
        let mut r: tagRECT = zeroed::<tagRECT>();
        GetClientRect(h, &raw mut r);
        let back: *mut c_void = CreateCompatibleDC(dc);
        let bmp: *mut c_void = CreateCompatibleBitmap(dc, r.right, r.bottom);
        let old: *mut c_void = SelectObject(back, bmp);
        let mut drawn: bool = false;
        if !(*(*s).options).diagram.is_null() {
            let draft: *mut Json = inspector_draft((*(*s).options).target, (*s).changes);
            let font: *mut c_void =
                SelectObject(back, SendMessageW(h, 49u32, 0u64, 0i64) as *mut c_void);
            transmute::<
                *mut c_void,
                unsafe extern "C" fn(*mut c_void, tagRECT, *mut Json, *mut c_void),
            >((*(*s).options).diagram)(back, r, draft, (*(*s).options).context);
            SelectObject(back, font);
            drop(draft);
            drawn = true;
        } else if (*(*s).options).material {
            let map: *mut MaterialMap = (&raw mut (*s).samples as *mut MaterialMap).offset(
                ((((*p).technique == 5 || ((*p).technique < 4 && ((*p).weights as i32) != 0))
                    as i32) as isize),
            );
            if (*map).def.is_null() {
                material_properties(map, plan(), (*(*s).options).target);
            }
            let mut image0: *mut Json =
                property((*(*s).options).target, c"_edit.photo".as_ptr().cast_mut());
            let key: *mut i8 = text((*(*s).options).target, c"texture".as_ptr().cast_mut());
            if strncmp(key, c"asset:".as_ptr().cast_mut(), 6usize) != 0
                || !is(image0, c"id".as_ptr().cast_mut(), key.offset(6isize))
            {
                image0 = (*(*s).options).image;
            }
            drawn = sample_preview(p, back, r, map, image0);
        } else {
            drawn = preview_paint(p, back, r);
        }
        if !drawn {
            FillRect(back, &raw mut r, GetSysColorBrush(5));
            SetBkMode(back, 1);
            SetTextColor(back, GetSysColor(8));
            DrawTextW(
                back,
                wide_ptr!("No preview available"),
                -1i32,
                &raw mut r,
                ((1 | 4) | 32) as u32,
            );
        }
        if GetFocus() == h {
            DrawFocusRect(back, &raw mut r);
        }
        BitBlt(dc, 0, 0, r.right, r.bottom, back, 0, 0, 13369376u32);
        SelectObject(back, old);
        DeleteObject(bmp);
        DeleteDC(back);
        if msg == 15u32 {
            EndPaint(h, &raw mut ps);
        }
        return 0i64;
    }
    if !(*(*s).options).diagram.is_null() {
        return DefSubclassProc(h, msg, wp, lp);
    }
    if msg == 7u32 || msg == 8u32 {
        InvalidateRect(h, null_mut::<tagRECT>(), 0);
    }
    if msg == 135u32 {
        return 1i64;
    }
    if msg == 513u32 {
        SetFocus(h);
        SetCapture(h);
        (*s).last = v(
            (((((lp as u64) & 65535u64) as u16) as i16) as i32) as f64,
            ((((((lp as u64) >> 16) & 65535u64) as u16) as i16) as i32) as f64,
        );
        return 0i64;
    }
    if msg == 514u32 && GetCapture() == h {
        ReleaseCapture();
        return 0i64;
    }
    if msg == 515u32 {
        preview_reset(p);
        InvalidateRect(h, null_mut::<tagRECT>(), 0);
        return 0i64;
    }
    if msg == 522u32 {
        (*p).scale = clamp(
            (*p).scale
                * pow(
                    1.15f64,
                    ((((((wp >> 16) & 65535u64) as u16) as i16) as i32) as f64) / 120.0f64,
                ),
            0.1f64,
            30.0f64,
        );
        InvalidateRect(h, null_mut::<tagRECT>(), 0);
        return 0i64;
    }
    if (msg == 512u32 && GetCapture() == h) || msg == 256u32 {
        let mut delta: V = zeroed::<V>();
        if msg == 512u32 {
            let at0: V = v(
                (((((lp as u64) & 65535u64) as u16) as i16) as i32) as f64,
                ((((((lp as u64) >> 16) & 65535u64) as u16) as i16) as i32) as f64,
            );
            delta = sub(at0, (*s).last);
            (*s).last = at0;
        } else {
            if wp == 36u64 {
                preview_reset(p);
            } else if wp == 107u64 || wp == 187u64 {
                (*p).scale = fmin(30.0f64, (*p).scale * 1.15f64);
            } else if wp == 109u64 || wp == 189u64 {
                (*p).scale = fmax(0.1f64, (*p).scale / 1.15f64);
            } else if wp < 37u64 || wp > 40u64 {
                return DefSubclassProc(h, msg, wp, lp);
            }
            delta = v(
                (15 * (((wp == 39u64) as i32) - ((wp == 37u64) as i32))) as f64,
                (15 * (((wp == 40u64) as i32) - ((wp == 38u64) as i32))) as f64,
            );
        }
        if (flat_preview(s) as i32) != 0
            || (((*(*s).options).material as i32) != 0
                && IsDlgButtonChecked(GetParent(h), PREVIEW_ORBIT) == 0)
        {
            (*p).pan = add((*p).pan, delta);
        } else if IsDlgButtonChecked(GetParent(h), PREVIEW_ORBIT) != 0 {
            (*p).yaw -= delta.x * 0.012f64;
            (*p).pitch = clamp((*p).pitch + delta.y * 0.012f64, -1.55f64, 1.55f64);
        }
        InvalidateRect(h, null_mut::<tagRECT>(), 0);
        return 0i64;
    }
    return DefSubclassProc(h, msg, wp, lp);
}

unsafe fn preview_control(
    h: *mut c_void,
    cmd: i32,
    type_: *mut u16,
    label: *mut u16,
    flags: u32,
    x: i32,
    y: i32,
    w: i32,
    height: i32,
) -> *mut c_void {
    let mut r: tagRECT = tagRECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + height,
    };
    MapDialogRect(h, &raw mut r);
    let control: *mut c_void = CreateWindowExW(
        (if cmd == PREVIEW_PANE { 512 } else { 0 }) as u32,
        type_,
        label,
        (((1073741824 | 268435456) | 65536) as u32) | flags,
        r.left,
        r.top,
        r.right - r.left,
        r.bottom - r.top,
        h,
        (cmd as i64) as *mut c_void,
        app.instance,
        null_mut::<c_void>(),
    );
    SendMessageW(
        control,
        48u32,
        SendMessageW(h, 49u32, 0u64, 0i64) as u64,
        1i64,
    );
    return control;
}

unsafe fn preview_controls(
    h: *mut c_void,
    s: *mut InspectorState,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
) {
    if !(*(*s).options).diagram.is_null() {
        (*s).pane = preview_control(
            h,
            PREVIEW_PANE,
            wide_ptr!("STATIC"),
            wide_ptr!("Preview"),
            256u32,
            x,
            y,
            width,
            height + 36,
        );
        SetWindowSubclass((*s).pane, pane_proc as *mut c_void, 1u64, s as u64);
        return;
    }
    let combo: *mut c_void = preview_control(
        h,
        PREVIEW_MODE,
        wide_ptr!("COMBOBOX"),
        wide_ptr!(""),
        (3 | 2097152) as u32,
        x,
        y,
        width - 41,
        100,
    );
    let mut modes: [*mut u16; 4] = [
        wide_ptr!("Standard"),
        wide_ptr!("Vector View"),
        wide_ptr!("Glass House"),
        wide_ptr!("Plan View"),
    ];
    if (*(*s).options).material {
        let mut shapes: [*mut u16; 6] = [
            wide_ptr!("Teapot"),
            wide_ptr!("Sphere"),
            wide_ptr!("Cube"),
            wide_ptr!("Plane"),
            wide_ptr!("Texture"),
            wide_ptr!("Pattern"),
        ];
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[*mut u16; 6]>() / size_of::<*mut u16>()) as i32)) {
                SendMessageW(
                    combo,
                    323u32,
                    0u64,
                    *(&raw mut shapes as *mut *mut u16).offset(i as isize) as i64,
                );
                i += 1;
            }
        }
        (*s).preview.technique = (clamp(
            num(
                get(app.prefs, c"materials".as_ptr().cast_mut()),
                c"previewShape".as_ptr().cast_mut(),
            ),
            0.0f64,
            ((((size_of::<[*mut u16; 6]>() / size_of::<*mut u16>()) as i32) - 1) as f64),
        ) as i32);
        (*s).preview.weights = flag(
            get(app.prefs, c"materials".as_ptr().cast_mut()),
            c"previewVector".as_ptr().cast_mut(),
        );
        preview_reset(&raw mut (*s).preview);
    } else {
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[*mut u16; 4]>() / size_of::<*mut u16>()) as i32)) {
                SendMessageW(
                    combo,
                    323u32,
                    0u64,
                    *(&raw mut modes as *mut *mut u16).offset(i as isize) as i64,
                );
                i += 1;
            }
        }
        (*s).preview.technique = if (is(
            app.prefs,
            c"dialogPreview".as_ptr().cast_mut(),
            c"vector".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            1
        } else {
            last_technique
        };
    }
    SendMessageW(combo, 334u32, (*s).preview.technique as u64, 0i64);
    preview_control(
        h,
        PREVIEW_FIT,
        wide_ptr!("BUTTON"),
        wide_ptr!("Fit"),
        0u32,
        (x + width) - 38,
        y,
        38,
        15,
    );
    (*s).pane = preview_control(
        h,
        PREVIEW_PANE,
        wide_ptr!("STATIC"),
        wide_ptr!("Object preview"),
        256u32,
        x,
        y + 20,
        width,
        height,
    );
    SetWindowSubclass((*s).pane, pane_proc as *mut c_void, 1u64, s as u64);
    let bottom: i32 = y + height + 23;
    let button: i32 = width / 3;
    preview_control(
        h,
        PREVIEW_ORBIT,
        wide_ptr!("BUTTON"),
        wide_ptr!("Orbit"),
        3u32,
        x,
        bottom,
        button,
        14,
    );
    preview_control(
        h,
        PREVIEW_COLOR,
        wide_ptr!("BUTTON"),
        wide_ptr!("Color"),
        3u32,
        x + button,
        bottom,
        button,
        14,
    );
    preview_control(
        h,
        PREVIEW_WEIGHT,
        wide_ptr!("BUTTON"),
        if ((*(*s).options).material as i32) != 0 {
            wide_ptr!("Vector")
        } else {
            wide_ptr!("Weights")
        },
        3u32,
        x + 2 * button,
        bottom,
        width - 2 * button,
        14,
    );
    CheckDlgButton(h, PREVIEW_ORBIT, 1u32);
    CheckDlgButton(h, PREVIEW_COLOR, 1u32);
    if (*(*s).options).material {
        CheckDlgButton(
            h,
            PREVIEW_WEIGHT,
            (if ((*s).preview.weights as i32) != 0 {
                1
            } else {
                0
            }) as u32,
        );
        EnableWindow(GetDlgItem(h, PREVIEW_ORBIT), !flat_preview(s) as i32);
        EnableWindow(GetDlgItem(h, PREVIEW_WEIGHT), !flat_preview(s) as i32);
    }
    update_preview(h, s);
    if (*s).preview.room.valid {
        SendMessageW(combo, 323u32, 0u64, wide_ptr!("Room Section") as i64);
        page_preview(h, s);
    }
}

unsafe fn setup_preview(h: *mut c_void, s: *mut InspectorState) {
    let mut rect: tagRECT = zeroed::<tagRECT>();
    let mut extra: tagRECT = tagRECT {
        left: 0,
        top: 0,
        right: 206,
        bottom: 0,
    };
    GetWindowRect(h, &raw mut rect);
    MapDialogRect(h, &raw mut extra);
    let mut info: tagMONITORINFO = tagMONITORINFO {
        cbSize: (size_of::<tagMONITORINFO>() as u32),
        ..zeroed()
    };
    GetMonitorInfoW(MonitorFromWindow(h, 2u32), &raw mut info);
    let w: i32 = (rect.right - rect.left) + extra.right;
    let compact: bool = {
        let value = w > info.rcWork.right - info.rcWork.left;
        (*s).columns.compact = value;
        value
    };
    let x: i32 = if (compact as i32) != 0 { 8 } else { 439 };
    let y: i32 = if (compact as i32) != 0 { 103 } else { 8 };
    let width: i32 = if (compact as i32) != 0 { 136 } else { 197 };
    let height: i32 = if (compact as i32) != 0 { 72 } else { 173 };
    if compact {
        let mut list: tagRECT = tagRECT {
            left: 8,
            top: 28,
            right: 144,
            bottom: 98,
        };
        MapDialogRect(h, &raw mut list);
        MoveWindow(
            GetDlgItem(h, 11),
            list.left,
            list.top,
            list.right - list.left,
            list.bottom - list.top,
            1,
        );
    } else {
        let left: i32 = clamp(
            (rect.left - extra.right / 2) as f64,
            info.rcWork.left as f64,
            (info.rcWork.right - w) as f64,
        ) as i32;
        SetWindowPos(
            h,
            null_mut::<c_void>(),
            left,
            rect.top,
            w,
            rect.bottom - rect.top,
            (16 | 4) as u32,
        );
    }
    preview_controls(h, s, x, y, width, height);
}

unsafe fn place_preview(h: *mut c_void, s: *mut InspectorState, dx: i32, dy: i32) {
    let c: *mut InspectorColumns = &raw mut (*s).columns;
    let small: bool = (*c).compact;
    let x: i32 = if (small as i32) != 0 { 8 } else { 439 };
    let y: i32 = if (small as i32) != 0 { 103 } else { 8 };
    let width: i32 = if (small as i32) != 0 { 136 } else { 197 };
    let height: i32 = if (small as i32) != 0 { 72 } else { 173 };
    let grow: i32 = if (small as i32) != 0 {
        (*c).left
    } else {
        (dx - (*c).left - (*c).extra)
    };
    let push: i32 = if (small as i32) != 0 { 0 } else { (dx - grow) };
    let top: i32 = if (small as i32) != 0 { (dy / 2) } else { 0 };
    let mut pane: tagRECT = dialog_rect(
        h,
        x,
        if !(*(*s).options).diagram.is_null() {
            y
        } else {
            (y + 20)
        },
        width,
        if !(*(*s).options).diagram.is_null() {
            (height + 36)
        } else {
            height
        },
    );
    pane.left += push;
    pane.right += push + grow;
    pane.top += top;
    pane.bottom += dy;
    position_control(h, PREVIEW_PANE, pane);
    if (*(*s).options).diagram.is_null() {
        let mut combo: tagRECT = dialog_rect(h, x, y, width - 41, 100);
        OffsetRect(&raw mut combo, push, top);
        combo.right += grow;
        position_control(h, PREVIEW_MODE, combo);
        let mut fit: tagRECT = dialog_rect(h, (x + width) - 38, y, 38, 15);
        OffsetRect(&raw mut fit, push + grow, top);
        position_control(h, PREVIEW_FIT, fit);
        let mut check: tagRECT = dialog_rect(h, x, y + height + 23, width, 14);
        OffsetRect(&raw mut check, push, dy);
        let start: i32 = check.left;
        let span: i32 = (check.right + grow) - start;
        {
            let mut i: i32 = 0;
            while i < 3 {
                {
                    check.left = start + (i * span) / 3;
                    check.right = start + ((i + 1) * span) / 3;
                    position_control(h, PREVIEW_ORBIT + i, check);
                }
                i += 1;
            }
        }
    }
    if !small {
        let mut bar: tagRECT = dialog_rect(h, 432, 8, 4, 210);
        OffsetRect(&raw mut bar, push, 0);
        bar.bottom += dy;
        position_control(h, PREVIEW_SASH, bar);
    }
    InvalidateRect((*s).pane, null_mut::<tagRECT>(), 0);
}

unsafe fn dialog_width(h: *mut c_void, units0: i32) -> i32 {
    return dialog_rect(h, 0, 0, units0, 0).right;
}

unsafe fn arrange_columns(h: *mut c_void, s: *mut InspectorState) {
    let c: *mut InspectorColumns = &raw mut (*s).columns;
    let mut client: tagRECT = zeroed::<tagRECT>();
    GetClientRect(h, &raw mut client);
    let dpi: i32 = window_dpi(h);
    let dx: i32 = client.right - MulDiv((*c).frame.size.cx, dpi, (*c).frame.dpi);
    let dy: i32 = client.bottom - MulDiv((*c).frame.size.cy, dpi, (*c).frame.dpi);
    let side: bool = !(*s).pane.is_null() && !(*c).compact;
    let list: i32 = dialog_width(h, 136);
    let preview: i32 = if (side as i32) != 0 {
        dialog_width(h, 197)
    } else {
        0
    };
    let min_list: i32 = dialog_width(h, if ((*c).compact as i32) != 0 { 126 } else { 76 });
    let min_preview: i32 = if (side as i32) != 0 {
        dialog_width(h, 136)
    } else {
        0
    };
    let space: i32 = fmax(
        (list + preview + dx + dialog_width(h, 56)) as f64,
        (min_list + min_preview) as f64,
    ) as i32;
    let mut w: i32 = clamp(
        MulDiv((*c).list_width, dpi, 96) as f64,
        min_list as f64,
        (space - min_preview) as f64,
    ) as i32;
    let mut p: i32 = if (side as i32) != 0 {
        (clamp(
            MulDiv((*c).preview_width, dpi, 96) as f64,
            min_preview as f64,
            (space - min_list) as f64,
        ) as i32)
    } else {
        0
    };
    if (*c).dragging == LIST_SASH {
        w = fmin(w as f64, (space - p) as f64) as i32;
    } else {
        p = fmin(p as f64, (space - w) as f64) as i32;
    }
    (*c).left = w - list;
    (*c).extra = dx - (*c).left - (p - preview);
    let mut search: tagRECT = dialog_rect(h, 8, 8, 136, 15);
    search.right += (*c).left;
    position_control(h, 10, search);
    let mut pages: tagRECT = dialog_rect(
        h,
        8,
        28,
        136,
        if ((*c).compact as i32) != 0 { 70 } else { 190 },
    );
    pages.right += (*c).left;
    pages.bottom += if ((*c).compact as i32) != 0 {
        (dy / 2)
    } else {
        dy
    };
    position_control(h, 11, pages);
    let mut bar: tagRECT = dialog_rect(h, 147, 8, 4, 210);
    OffsetRect(&raw mut bar, (*c).left, 0);
    bar.bottom += dy;
    position_control(h, LIST_SASH, bar);
    let mut header: tagRECT = dialog_rect(h, 153, 10, 276, 14);
    OffsetRect(&raw mut header, (*c).left, 0);
    header.right += (*c).extra;
    position_control(h, 12, header);
    {
        let mut i: i32 = 0;
        while i < (*s).n {
            {
                let mut l: tagRECT = zeroed::<tagRECT>();
                let mut r: tagRECT = zeroed::<tagRECT>();
                let mut b: tagRECT = zeroed::<tagRECT>();
                let type_: i32 = (*(*(*s).options)
                    .fields
                    .offset(*(&raw mut (*s).shown as *mut i32).offset(i as isize) as isize))
                .type_;
                field_bounds(h, s, i, type_, &raw mut l, &raw mut r, &raw mut b);
                position_control(h, LABEL_ID + i, l);
                position_control(h, FIELD_ID + i, r);
                if type_ == HEX_COLOR {
                    position_control(h, SWATCH_ID + i, b);
                }
            }
            i += 1;
        }
    }
    if !(*s).pane.is_null() {
        place_preview(h, s, dx, dy);
    }
}

unsafe extern "C" fn column_sash(
    child: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    sid: u64,
    data: u64,
) -> i64 {
    let s: *mut InspectorState = data as *mut InspectorState;
    let c: *mut InspectorColumns = &raw mut (*s).columns;
    let h: *mut c_void = GetParent(child);
    let list: bool = sid == (LIST_SASH as u64);
    let target: *mut i32 = if (list as i32) != 0 {
        (&raw mut (*c).list_width)
    } else {
        (&raw mut (*c).preview_width)
    };
    if msg == 130u32 {
        RemoveWindowSubclass(child, column_sash as *mut c_void, sid);
    }
    if msg == 513u32 || (msg == 512u32 && (*c).dragging == (sid as i32) && GetCapture() == child) {
        let mut pt: tagPOINT = tagPOINT {
            x: ((((lp as u64) & 65535u64) as u16) as i16) as i32,
            y: (((((lp as u64) >> 16) & 65535u64) as u16) as i16) as i32,
        };
        MapWindowPoints(child, h, &raw mut pt, 1u32);
        if msg == 513u32 {
            let mut r: tagRECT = zeroed::<tagRECT>();
            GetWindowRect(
                GetDlgItem(h, if (list as i32) != 0 { 11 } else { PREVIEW_PANE }),
                &raw mut r,
            );
            (*c).origin = pt.x;
            (*c).start = MulDiv(r.right - r.left, 96, window_dpi(h));
            (*c).dragging = sid as i32;
            SetCapture(child);
        } else {
            (*target) = (*c).start
                + MulDiv(pt.x - (*c).origin, 96, window_dpi(h))
                    * (if (list as i32) != 0 { 1 } else { (-1i32) });
            arrange_columns(h, s);
        }
        return 0i64;
    }
    if (*c).dragging == (sid as i32) && (msg == 514u32 || msg == 533u32 || msg == 31u32) {
        (*c).dragging = 0;
        if msg == 514u32 {
            let mut r: tagRECT = zeroed::<tagRECT>();
            GetWindowRect(
                GetDlgItem(h, if (list as i32) != 0 { 11 } else { PREVIEW_PANE }),
                &raw mut r,
            );
            (*target) = MulDiv(r.right - r.left, 96, window_dpi(h));
            setnum(
                dialog_details((*(*s).options).title, true),
                if (list as i32) != 0 {
                    c"listWidth".as_ptr().cast_mut()
                } else {
                    c"previewWidth".as_ptr().cast_mut()
                },
                *target as f64,
            );
        } else {
            (*target) = (*c).start;
            arrange_columns(h, s);
        }
        if GetCapture() == child {
            ReleaseCapture();
        }
        return 0i64;
    }
    return sash_default(child, msg, wp, lp, true);
}

unsafe fn setup_columns(h: *mut c_void, s: *mut InspectorState) {
    static mut anchors: [DialogAnchor; 5] = unsafe {
        [
            DialogAnchor {
                id: 14,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 13,
                flags: GROW_X | MOVE_Y,
            },
            DialogAnchor {
                id: 1,
                flags: MOVE_X | MOVE_Y,
            },
            DialogAnchor {
                id: 2,
                flags: MOVE_X | MOVE_Y,
            },
            DialogAnchor {
                id: 9,
                flags: MOVE_X | MOVE_Y,
            },
        ]
    };
    let c: *mut InspectorColumns = &raw mut (*s).columns;
    init_dialog_layout(
        h,
        &raw mut (*c).frame,
        &raw mut anchors as *mut DialogAnchor,
        ((size_of::<[DialogAnchor; 5]>() / size_of::<DialogAnchor>()) as i32),
    );
    let entry: *mut Json = dialog_details((*(*s).options).title, false);
    (*c).list_width = clamp(
        number(
            entry,
            c"listWidth".as_ptr().cast_mut(),
            MulDiv(dialog_width(h, 136), 96, window_dpi(h)) as f64,
        ),
        0.0f64,
        32768.0f64,
    ) as i32;
    (*c).preview_width = clamp(
        number(
            entry,
            c"previewWidth".as_ptr().cast_mut(),
            MulDiv(dialog_width(h, 197), 96, window_dpi(h)) as f64,
        ),
        0.0f64,
        32768.0f64,
    ) as i32;
    {
        let mut id0: i32 = LIST_SASH;
        while id0
            <= (if !(*s).pane.is_null() && !(*c).compact {
                PREVIEW_SASH
            } else {
                LIST_SASH
            })
        {
            {
                let child: *mut c_void = CreateWindowExW(
                    0u32,
                    wide_ptr!("STATIC"),
                    wide_ptr!(""),
                    ((1073741824 | 268435456) | 256) as u32,
                    0,
                    0,
                    0,
                    0,
                    h,
                    (id0 as i64) as *mut c_void,
                    app.instance,
                    null_mut::<c_void>(),
                );
                SetWindowSubclass(child, column_sash as *mut c_void, id0 as u64, s as u64);
            }
            id0 += 1;
        }
    }
    {
        let mut child: *mut c_void = GetWindow(h, 5u32);
        while !child.is_null() {
            if (GetWindowLongPtrW(child, -16i32) & 65536i64) != 0 {
                SetWindowSubclass(child, page_keys as *mut c_void, 2u64, 0u64);
            }
            child = GetWindow(child, 2u32);
        }
    }
    arrange_columns(h, s);
}

unsafe fn preview_command(h: *mut c_void, s: *mut InspectorState, ctrl: i32, event: i32) -> bool {
    if !(*s).pane.is_null() && ctrl >= PREVIEW_MODE && ctrl <= PREVIEW_WEIGHT {
        if ctrl == PREVIEW_MODE && event == 1 {
            let old: i32 = (*s).preview.technique;
            (*s).preview.technique = SendDlgItemMessageW(h, ctrl, 327u32, 0u64, 0i64) as i32;
            if ((*(*s).options).material as i32) != 0
                || ((old == 4) as i32) != (((*s).preview.technique == 4) as i32)
            {
                preview_reset(&raw mut (*s).preview);
            }
            if !(*(*s).options).material && (*s).preview.technique < 3 {
                last_technique = (*s).preview.technique;
            }
            EnableWindow(GetDlgItem(h, PREVIEW_ORBIT), !flat_preview(s) as i32);
            EnableWindow(
                GetDlgItem(h, PREVIEW_WEIGHT),
                if ((*(*s).options).material as i32) != 0 {
                    (!flat_preview(s) as i32)
                } else {
                    (((flat_preview(s) as i32) != 0 && (*s).preview.technique != 4) as i32)
                },
            );
        }
        if ctrl == PREVIEW_FIT {
            preview_reset(&raw mut (*s).preview);
        }
        (*s).preview.monochrome = IsDlgButtonChecked(h, PREVIEW_COLOR) == 0;
        (*s).preview.weights = IsDlgButtonChecked(h, PREVIEW_WEIGHT) != 0u32;
        if ((*(*s).options).material as i32) != 0 && !app.prefs.is_null() {
            let prefs: *mut Json = ensure(app.prefs, c"materials".as_ptr().cast_mut(), OBJECT);
            setnum(
                prefs,
                c"previewShape".as_ptr().cast_mut(),
                (*s).preview.technique as f64,
            );
            setbool(
                prefs,
                c"previewVector".as_ptr().cast_mut(),
                (*s).preview.weights,
            );
        }
        InvalidateRect((*s).pane, null_mut::<tagRECT>(), 0);
        return true;
    }
    return false;
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct MaterialPane {
    state: InspectorState,
    pub inspector: Inspector,
}
#[no_mangle]
pub unsafe extern "C" fn attach_sample(
    h: *mut c_void,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
) -> *mut MaterialPane {
    let m: *mut MaterialPane =
        (resize(null_mut::<c_void>(), size_of::<MaterialPane>()) as *mut MaterialPane);
    (*m) = zeroed::<MaterialPane>();
    (*m).inspector.material = true;
    (*m).state.options = &raw mut (*m).inspector;
    preview_controls(h, &raw mut (*m).state, x, y, width, height);
    return m;
}

#[no_mangle]
pub unsafe extern "C" fn sample_command(h: *mut c_void, pane: *mut MaterialPane, wp: u64) -> bool {
    return !pane.is_null()
        && (preview_command(
            h,
            &raw mut (*pane).state,
            ((wp & 65535u64) as u16) as i32,
            (((wp >> 16) & 65535u64) as u16) as i32,
        ) as i32)
            != 0;
}

#[no_mangle]
pub unsafe extern "C" fn show_sample(
    pane: *mut MaterialPane,
    material: *mut Json,
    image0: *mut Json,
) {
    if pane.is_null() {
        return;
    }
    (*pane).inspector.target = material;
    (*pane).inspector.image = image0;
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[MaterialMap; 2]>() / size_of::<MaterialMap>()) as i32)) {
            free_material_map(
                (&raw mut (*pane).state.samples as *mut MaterialMap).offset(i as isize),
            );
            i += 1;
        }
    }
    InvalidateRect((*pane).state.pane, null_mut::<tagRECT>(), 0);
}

#[no_mangle]
pub unsafe extern "C" fn dispose_sample(pane: *mut MaterialPane) {
    if pane.is_null() {
        return;
    }
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[MaterialMap; 2]>() / size_of::<MaterialMap>()) as i32)) {
            free_material_map(
                (&raw mut (*pane).state.samples as *mut MaterialMap).offset(i as isize),
            );
            i += 1;
        }
    }
    free(pane as *mut c_void);
}

unsafe fn settings_help(h: *mut c_void, s: *mut InspectorState) {
    let ui: *mut Inspector = (*s).options;
    let mut title: [u16; 320] = [0; 320];
    let mut message: [u16; 2048] = [0; 2048];
    let mut topic: *mut u16 = (*ui).help;
    if topic.is_null() && !wcsstr((*ui).title, wide_ptr!("Defaults")).is_null() {
        topic = wide_ptr!("These settings are saved with the plan and apply to new objects.");
    }
    swprintf(
        &raw mut title as *mut u16,
        (((size_of::<[u16; 320]>() / size_of::<u16>()) as i32) as usize),
        wide_ptr!("Help for %.280ls"),
        (*ui).title,
    );
    swprintf(  &raw mut message  as *mut u16 , (((size_of::<[u16; 2048]>() / size_of::<u16>()) as i32) as usize), wide_ptr!("%ls%lsSearch by field or panel name. Use Ctrl+Tab or Ctrl+F6 to change panels. Hold Shift to go back. Drag the dividers to adjust the column widths.%ls%ls%ls\n\nChoose OK to keep your edits or Cancel to discard them."),  if ! topic .is_null() { topic } else { wide_ptr!("") } ,  if ! topic .is_null() { wide_ptr!("\n\n") } else { wide_ptr!("") } ,  if  (GetWindowLongPtrW(GetDlgItem(h, 14),  -16i32 ) &  268435456i64 ) != 0  { wide_ptr!("\n\nNumber style changes the display of distances and angles for this session. A length can include a calculation, such as 36 in + 6 in. Use spaces around a division sign.") } else { wide_ptr!("") } ,  if ! (*ui).mixed .is_null() { wide_ptr!("\n\nNo Change leaves each selected item as it was. Type N in a value field to restore No Change. A filled checkbox indicates that the selections differ.") } else { wide_ptr!("") } ,  if  ! (*s).pane .is_null() &&  (*ui).diagram .is_null()  { wide_ptr!("\n\nDrag in the 3D preview to orbit. Use the mouse wheel to zoom and Fit to reset the view.") } else { wide_ptr!("") } );
    native_prompt(
        h,
        &raw mut message as *mut u16,
        &raw mut title as *mut u16,
        (0 | 64) as u32,
    );
}

unsafe extern "C" fn settings_proc(h: *mut c_void, msg: u32, wp: u64, lp: i64) -> i64 {
    let mut s: *mut InspectorState = (GetWindowLongPtrW(
        h,
        ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
    ) as *mut InspectorState);
    if msg == 272u32 {
        s = lp as *mut InspectorState;
        SetWindowLongPtrW(
            h,
            ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
            lp,
        );
        SetWindowTextW(h, (*(*s).options).title);
        SendDlgItemMessageW(
            h,
            10,
            (5376 + 1) as u32,
            1u64,
            wide_ptr!("Search settings") as i64,
        );
        SendDlgItemMessageW(h, 10, 197u32, 255u64, 0i64);
        SetWindowSubclass(GetDlgItem(h, 10), list_keys as *mut c_void, 1u64, 0u64);
        (*s).pitch_degrees = flag(settings(plan()), c"roofPitchDegrees".as_ptr().cast_mut());
        let mut style: bool = false;
        {
            let mut i: i32 = 0;
            while i < (*(*s).options).count {
                {
                    let t: i32 = (*(*(*s).options).fields.offset(i as isize)).type_;
                    if t == DISTANCE
                        || t == POSITIVE
                        || t == DEGREES
                        || t == ANGLE_VALUE
                        || t == ROOF_PITCH
                    {
                        style = true;
                    }
                }
                i += 1;
            }
        }
        ShowWindow(GetDlgItem(h, 14), if (style as i32) != 0 { 5 } else { 0 });
        filter_pages(h, s);
        if !(*s).schema.is_null()
            || ((*(*s).options).material as i32) != 0
            || !(*(*s).options).diagram.is_null()
        {
            setup_preview(h, s);
        }
        setup_columns(h, s);
        focus_field(h, s);
        return 0i64;
    }
    if !s.is_null() && (size_dialog(h, &raw mut (*s).columns.frame, msg, wp, lp) as i32) != 0 {
        if msg == 5u32 {
            arrange_columns(h, s);
        }
        return 1i64;
    }
    if msg == 275u32
        && wp == (PREVIEW_TIMER as u64)
        && !s.is_null()
        && (!(*s).pane.is_null() || !(*(*s).options).on_edit.is_null())
    {
        KillTimer(h, PREVIEW_TIMER as u64);
        (*s).quiet = true;
        if collect_fields(h, s) {
            update_preview(h, s);
        }
        (*s).quiet = false;
        return 1i64;
    }
    if msg != 273u32 || s.is_null() || ((*s).updating as i32) != 0 {
        return 0i64;
    }
    if (((wp & 65535u64) as u16) as i32) == 9 {
        settings_help(h, s);
        return 1i64;
    }
    let ctrl: i32 = ((wp & 65535u64) as u16) as i32;
    let event: i32 = (((wp >> 16) & 65535u64) as u16) as i32;
    if ctrl >= FIELD_ID && ctrl < FIELD_ID + (*s).n && event == 0 {
        let f: *mut Setting = (*(*s).options)
            .fields
            .offset(*(&raw mut (*s).shown as *mut i32).offset((ctrl - FIELD_ID) as isize) as isize);
        if (*f).type_ == ACTION_FIELD {
            setbool((*s).changes, (*f).path, true);
            let ok: bool = collect_fields(h, s);
            unset((*s).changes, (*f).path);
            if (ok as i32) != 0 && ((*(*s).options).material as i32) != 0 {
                {
                    let mut i: i32 = 0;
                    while (i < ((size_of::<[MaterialMap; 2]>() / size_of::<MaterialMap>()) as i32))
                    {
                        free_material_map(
                            (&raw mut (*s).samples as *mut MaterialMap).offset(i as isize),
                        );
                        i += 1;
                    }
                }
                update_texture_fields(s);
                page_list(h, s);
            }
            if ok {
                update_preview(h, s);
            }
            return 1i64;
        }
    }
    if (ctrl >= FIELD_ID
        && ctrl < FIELD_ID + (*s).n
        && event == 0
        && strcmp(
            (*(*(*s).options).fields.offset(
                *(&raw mut (*s).shown as *mut i32).offset((ctrl - FIELD_ID) as isize) as isize,
            ))
            .path,
            c"roofPitchDegrees".as_ptr().cast_mut(),
        ) == 0)
    {
        let degrees: bool = IsDlgButtonChecked(h, ctrl) == 1u32;
        if collect_fields(h, s) {
            (*s).pitch_degrees = degrees;
            show_page(h, s, (*s).page);
            SetFocus(GetDlgItem(h, ctrl));
        } else {
            CheckDlgButton(
                h,
                ctrl,
                (if ((*s).pitch_degrees as i32) != 0 {
                    1
                } else {
                    0
                }) as u32,
            );
            (*(&raw mut (*s).original as *mut i32).offset((ctrl - FIELD_ID) as isize)) =
                (*s).pitch_degrees as i32;
            setbool(
                (*s).changes,
                c"roofPitchDegrees".as_ptr().cast_mut(),
                (*s).pitch_degrees,
            );
        }
        return 1i64;
    }
    if ctrl >= SWATCH_ID && ctrl < SWATCH_ID + (*s).n && event == 0 {
        static mut custom: [u32; 16] = unsafe { [0; 16] };
        let index: i32 = (FIELD_ID + ctrl) - SWATCH_ID;
        let mut old: [u16; 32] = [0; 32];
        GetDlgItemTextW(
            h,
            index,
            &raw mut old as *mut u16,
            ((size_of::<[u16; 32]>() / size_of::<u16>()) as i32),
        );
        let rgb: u32 = (if (*(&raw mut old as *mut u16).offset(0isize) as i32) == (35u16 as i32)
            && wcslen(&raw mut old as *mut u16) == 7usize
        {
            wcstoul(
                (&raw mut old as *mut u16).offset(1isize),
                null_mut::<*mut u16>(),
                16,
            )
        } else {
            0u32
        });
        let mut picker: tagCHOOSECOLORW = tagCHOOSECOLORW {
            lStructSize: (size_of::<tagCHOOSECOLORW>() as u32),
            hwndOwner: h,
            rgbResult: ((((((rgb >> 16) as u8) as i32)
                | (((((rgb >> 8) as u8) as u16) as i32) << 8)) as u32)
                | (((rgb as u8) as u32) << 16)),
            lpCustColors: &raw mut custom as *mut u32,
            Flags: (2 | 1) as u32,
            ..zeroed()
        };
        if ChooseColorW(&raw mut picker) != 0 {
            let c: u32 = picker.rgbResult;
            swprintf(
                &raw mut old as *mut u16,
                (((size_of::<[u16; 32]>() / size_of::<u16>()) as i32) as usize),
                wide_ptr!("#%02X%02X%02X"),
                (((c as u64) & 255u64) as u8) as i32,
                ((((((c as u16) as i32) >> 8) as u64) & 255u64) as u8) as i32,
                ((((c >> 16) as u64) & 255u64) as u8) as i32,
            );
            SetDlgItemTextW(h, index, &raw mut old as *mut u16);
            SendDlgItemMessageW(h, index, 185u32, 1u64, 0i64);
        }
        return 1i64;
    }
    if ctrl == 2 {
        EndDialog(h, 0i64);
        return 1i64;
    }
    if ctrl == 1 {
        if collect_fields(h, s) {
            EndDialog(h, 1i64);
        }
        return 1i64;
    }
    if ((((*(*s).options).material as i32) != 0 || !(*(*s).options).on_edit.is_null())
        && ctrl >= FIELD_ID
        && ctrl < FIELD_ID + (*s).n
        && (event == 0 || event == 1 || (((*(*s).options).material as i32) != 0 && event == 512)))
    {
        (*s).quiet = true;
        if collect_fields(h, s) {
            update_preview(h, s);
        }
        (*s).quiet = false;
        return 1i64;
    }
    if ((!(*s).pane.is_null() || !(*(*s).options).on_edit.is_null())
        && ctrl >= FIELD_ID
        && ctrl < FIELD_ID + (*s).n
        && (event == 768
            || event == 1
            || event == 0
            || (event == 512
                && (((*s).preview.room.valid as i32) != 0
                    || ((*(*s).options).material as i32) != 0))))
    {
        SetTimer(h, PREVIEW_TIMER as u64, 170u32, null_mut::<c_void>());
    }
    if preview_command(h, s, ctrl, event) {
        return 1i64;
    }
    if !(*(*s).options).mixed.is_null()
        && ctrl >= FIELD_ID
        && ctrl < FIELD_ID + (*s).n
        && event == 256
    {
        let f: *mut Setting = (*(*s).options)
            .fields
            .offset(*(&raw mut (*s).shown as *mut i32).offset((ctrl - FIELD_ID) as isize) as isize);
        if (flag((*(*s).options).mixed, (*f).path) as i32) != 0
            && SendDlgItemMessageW(h, ctrl, 184u32, 0u64, 0i64) == 0
        {
            SendDlgItemMessageW(h, ctrl, 177u32, 0u64, -1i32 as i64);
        }
    }
    if ctrl == 14 && event == 0 {
        if collect_fields(h, s) {
            number_style(h);
            show_page(h, s, (*s).page);
        }
        return 1i64;
    }
    if ctrl == 10 && event == 768 {
        filter_pages(h, s);
        return 1i64;
    }
    if ctrl == 11 && event == 1 {
        if collect_fields(h, s) {
            show_page(h, s, list_index(h));
        } else {
            let n: i32 = SendDlgItemMessageW(h, 11, 395u32, 0u64, 0i64) as i32;
            {
                let mut i: i32 = 0;
                while i < n {
                    if SendDlgItemMessageW(h, 11, 409u32, i as u64, 0i64) == ((*s).page as i64) {
                        SendDlgItemMessageW(h, 11, 390u32, i as u64, 0i64);
                    }
                    i += 1;
                }
            }
        }
        return 1i64;
    }
    return 0i64;
}

#[no_mangle]
pub unsafe extern "C" fn inspect_settings(mut options: *mut Inspector) -> bool {
    if (*options).target.is_null() || (*options).count == 0 {
        return false;
    }
    if visiting_specs() {
        return visit_fields(options);
    }
    let mut s: InspectorState = InspectorState {
        options: options,
        changes: node(OBJECT),
        page: -1i32,
        ..zeroed()
    };
    let mut expanded: Inspector = zeroed::<Inspector>();
    if (*options).material {
        expanded = *options;
        options = {
            let value = &raw mut expanded;
            s.options = value;
            value
        };
        s.fixed_count = (*options).count;
        s.material_fields = (resize(
            null_mut::<c_void>(),
            (((s.fixed_count + MAX_TEXTURE_FIELDS) as usize) * size_of::<Setting>()),
        ) as *mut Setting);
        memcpy(
            s.material_fields as *mut c_void,
            (*options).fields as *mut c_void,
            ((s.fixed_count as usize) * size_of::<Setting>()),
        );
        (*options).fields = s.material_fields;
        update_texture_fields(&raw mut s);
    }
    let mut last: [u16; 256] = [0; 256];
    let initial: *mut u16 = (*options).initial_page;
    if initial.is_null() && (flag(app.prefs, c"dialogLastPanel".as_ptr().cast_mut()) as i32) != 0 {
        wide(
            &raw mut last as *mut u16,
            ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
            text(
                dialog_details((*options).title, false),
                c"panel".as_ptr().cast_mut(),
            ),
        );
        if (*(&raw mut last as *mut u16)) != 0 {
            (*options).initial_page = &raw mut last as *mut u16;
        }
    }
    let preview: bool = app.spec_edit;
    app.spec_edit = false;
    if !(*options).material
        && (*options).diagram.is_null()
        && (preview as i32) != 0
        && selection_count() != 0
    {
        s.schema = if !(*options).preview_fields.is_null() {
            copy((*options).preview_fields)
        } else {
            selection_fields()
        };
    }
    let ok: bool = native_dialog(
        app.instance,
        (207u16 as u64) as *mut u16,
        if !(*options).owner.is_null() {
            (*options).owner
        } else {
            app.main
        },
        settings_proc as *mut c_void,
        &raw mut s as i64,
    ) == 1i64;
    if ok {
        {
            let mut i: i32 = 0;
            while i < count(s.changes) {
                {
                    let v0: *mut Json = at(s.changes, i);
                    if !(*options).mixed.is_null() {
                        put((*options).target, (*v0).key, copy(v0));
                    } else {
                        assign_property((*options).target, (*v0).key, copy(v0));
                    }
                }
                i += 1;
            }
        }
    }
    app.spec_edit = preview;
    (*options).initial_page = initial;
    if (flag(app.prefs, c"dialogLastPanel".as_ptr().cast_mut()) as i32) != 0
        && (*(&raw mut s.active_page as *mut u16) as i32) != 0
    {
        let mut page: [i8; 1024] = [0; 1024];
        if (WideCharToMultiByte(
            65001u32,
            0u32,
            &raw mut s.active_page as *mut u16,
            -1i32,
            &raw mut page as *mut i8,
            (size_of::<[i8; 1024]>() as i32),
            null_mut::<i8>(),
            null_mut::<i32>(),
        ) != 0)
        {
            setstr(
                dialog_details((*options).title, true),
                c"panel".as_ptr().cast_mut(),
                &raw mut page as *mut i8,
            );
        }
    }
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[MaterialMap; 2]>() / size_of::<MaterialMap>()) as i32)) {
            free_material_map((&raw mut s.samples as *mut MaterialMap).offset(i as isize));
            i += 1;
        }
    }
    preview_dispose(&raw mut s.preview);
    drop(s.schema);
    drop(s.changes);
    free(s.material_fields as *mut c_void);
    return ok;
}
