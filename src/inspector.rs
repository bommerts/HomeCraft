use crate::*;
use std::cell::{Cell, RefCell};
use std::ffi::{CStr, CString};
use std::rc::{Rc, Weak};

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

fn chooser_caption(text: &[u16]) -> Vec<u16> {
    text.iter()
        .copied()
        .take_while(|&ch| ch != 0)
        .chain([0])
        .collect()
}

fn choice_title(text: &CStr) -> Box<[u16]> {
    // Match the original control's 1024-unit conversion limit, including
    // its empty result if a label does not fit. Retain only the used part.
    let mut title = [0u16; 1024];
    write_wide(&mut title, text);
    let end = title.iter().position(|&ch| ch == 0).unwrap_or(1023);
    title[..=end].into()
}

pub(crate) struct ListChoice {
    title: Box<[u16]>,
    hint: Box<[u16]>,
    value: i32,
    enabled: bool,
}

impl ListChoice {
    pub(crate) fn new(title: &CStr, hint: &CStr, value: i32, enabled: bool) -> Self {
        Self {
            title: choice_title(title),
            hint: choice_title(hint),
            value,
            enabled,
        }
    }

    fn rows(source: PlanRef<'_>) -> Vec<Self> {
        source
            .children()
            .enumerate()
            .map(|(index, r)| {
                Self::new(
                    r.text(c"label"),
                    r.text(c"hint"),
                    index as i32,
                    !r.is_null() && !r.flag(c"disabled"),
                )
            })
            .collect()
    }
}

pub(crate) struct ChoicePrompt {
    title: Vec<u16>,
    button: Option<Vec<u16>>,
    entries: Vec<ListChoice>,
    selected: i32,
    generate: Option<Box<dyn Fn(&[u16]) -> Vec<ListChoice>>>,
    layout: DialogFrame,
}

impl ChoicePrompt {
    pub(crate) fn new(
        title: &[u16],
        entries: Vec<ListChoice>,
        selected: i32,
        button: &[u16],
    ) -> Self {
        Self {
            title: chooser_caption(title),
            button: Some(chooser_caption(button)),
            entries,
            selected,
            generate: None,
            layout: DialogFrame::default(),
        }
    }

    /// Finish reading every source before Windows starts pumping messages.
    pub(crate) fn read(title: &[u16], source: PlanRef<'_>, selected: i32, button: &[u16]) -> Self {
        Self::new(title, ListChoice::rows(source), selected, button)
    }

    pub(crate) fn filtered(
        mut self,
        generate: impl Fn(&[u16]) -> Vec<ListChoice> + 'static,
    ) -> Self {
        self.generate = Some(Box::new(generate));
        self
    }

    fn entry(&self, index: i32) -> Option<&ListChoice> {
        self.entries.get(usize::try_from(index).ok()?)
    }

    fn result(&self, code: i64) -> i32 {
        code.checked_sub(1)
            .and_then(|i| i32::try_from(i).ok())
            .and_then(|i| self.entry(i))
            .filter(|r| r.enabled)
            .map_or(-1, |r| r.value)
    }

    /// # Safety
    /// The owner is null or a live window on the calling editor thread.
    pub(crate) unsafe fn show(self, owner: *mut c_void) -> i32 {
        if visiting_specs() || !on_editor_thread() {
            return -1;
        }
        let _guard = EditorGuard::enter();
        let owner = if owner.is_null() {
            app().main.get()
        } else {
            owner
        };
        let list = Rc::new(RefCell::new(self));
        let callback = list.clone();
        // SAFETY: run_dialog retires the binding before returning. A
        // recursive change while filtering cannot reuse a partial list.
        let code = unsafe {
            run_dialog(owner, 206, move |window, msg, wp, lp| {
                if !window.is_live() {
                    return 0;
                }
                let Ok(mut list) = callback.try_borrow_mut() else {
                    return 0;
                };
                chooser_proc(window, &mut list, msg, wp, lp)
            })
        };
        let list = list.borrow();
        list.result(code)
    }
}

unsafe fn describe(h: *mut c_void, c: &ChoicePrompt) {
    let entry = c.entry(list_index(h));
    let title = entry.map_or_else(|| wide_ptr!("No matches"), |r| r.hint.as_ptr().cast_mut());
    SetDlgItemTextW(h, 12, title);
    EnableWindow(GetDlgItem(h, 1), entry.is_some_and(|r| r.enabled) as i32);
}

unsafe fn filter_list(window: DialogWindow<'_>, c: &mut ChoicePrompt) {
    let h = window.handle;
    let mut query = [0u16; 256];
    let n = GetDlgItemTextW(h, 10, query.as_mut_ptr(), query.len() as i32);
    if let Some(generate) = &c.generate {
        c.entries = generate(&query[..(n as usize).min(query.len() - 1)]);
    }
    if !window.is_live() {
        return;
    }
    SendDlgItemMessageW(h, 11, 11, 0, 0);
    SendDlgItemMessageW(h, 11, 388, 0, 0);
    let mut selected = 0;
    for (index, entry) in c.entries.iter().enumerate() {
        if !window.is_live() {
            return;
        }
        if c.generate.is_none()
            && !SearchLocale::User.contains(&entry.title, &query)
            && !SearchLocale::User.contains(&entry.hint, &query)
        {
            continue;
        }
        let Ok(index) = i32::try_from(index) else {
            break;
        };
        let row = list_add(h, entry.title.as_ptr().cast_mut(), index);
        if c.selected == index {
            selected = row;
        }
    }
    if !window.is_live() {
        return;
    }
    SendDlgItemMessageW(h, 11, 390, selected as u64, 0);
    SendDlgItemMessageW(h, 11, 11, 1, 0);
    InvalidateRect(GetDlgItem(h, 11), null_mut(), 1);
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
    if msg == 130u32 {
        RemoveWindowSubclass(h, list_keys, subclass);
    }
    if msg == 256u32 && (wp == 38u64 || wp == 40u64 || wp == 34u64 || wp == 33u64) {
        let list: *mut c_void = GetDlgItem(GetParent(h), 11);
        SendMessageW(list, msg, wp, lp);
        return 0i64;
    }
    return DefSubclassProc(h, msg, wp, lp);
}

unsafe fn chooser_proc(
    window: DialogWindow<'_>,
    c: &mut ChoicePrompt,
    msg: u32,
    wp: u64,
    lp: i64,
) -> i64 {
    let h = window.handle;
    if msg == 272 {
        SetWindowTextW(h, c.title.as_mut_ptr());
        if let Some(button) = &mut c.button {
            SetDlgItemTextW(h, 1, button.as_mut_ptr());
        }
        SendDlgItemMessageW(h, 10, 197u32, 255u64, 0i64);
        SetWindowSubclass(GetDlgItem(h, 10), list_keys, 1u64, 0u64);
        static anchors: [DialogAnchor; 5] = [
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
        ];
        c.layout = dialog_layout(h, &anchors);
        filter_list(window, c);
        return 1i64;
    }
    if resize_dialog(h, c.layout, msg, wp, lp) {
        return 1i64;
    }
    if msg != 273 {
        return 0i64;
    }
    let control: i32 = ((wp & 65535u64) as u16) as i32;
    let event: i32 = (((wp >> 16) & 65535u64) as u16) as i32;
    if control == 10 && event == 768 {
        filter_list(window, c);
    } else if control == 11 && event == 1 {
        describe(h, c);
    } else if control == 2 {
        EndDialog(h, 0i64);
    } else if control == 1 || (control == 11 && event == 2) {
        let index: i32 = list_index(h);
        if c.entry(index).is_some_and(|row| row.enabled) {
            EndDialog(h, i64::from(index) + 1);
        }
    } else {
        return 0i64;
    }
    return 1i64;
}

/// # Safety
/// The owner and terminated strings are borrowed for this call. The
/// row array is read once before displaying the dialog.
#[no_mangle]
pub unsafe extern "C" fn choose_item(
    owner: *mut c_void,
    title: *mut u16,
    rows: *mut Json,
    initial: i32,
    button: *mut u16,
) -> i32 {
    unsafe { choose_filtered(owner, title, rows, initial, button, None) }
}

/// # Safety
/// All native inputs must remain valid through this synchronous call.
/// An optional filter gets exclusive use of rows and a temporary query.
/// Neither may be freed or retained by the filter.
#[no_mangle]
pub unsafe extern "C" fn choose_filtered(
    owner: *mut c_void,
    title: *mut u16,
    rows: *mut Json,
    initial: i32,
    button: *mut u16,
    filter: Option<FilterRows>,
) -> i32 {
    if rows.is_null() || visiting_specs() || !on_editor_thread() {
        return -1;
    }
    // SAFETY: all strings and displayed columns are copied before dispatch.
    let mut prompt = unsafe {
        ChoicePrompt::read(
            wide_units(title),
            PlanRef::from_raw(rows),
            initial,
            wide_units(button),
        )
    };
    if button.is_null() {
        prompt.button = None;
    }
    if let Some(filter) = filter {
        prompt = prompt.filtered(move |query| {
            // SAFETY: the modal callback borrows this native array only
            // until the result columns have been copied.
            unsafe { rebuild_choices(rows, query, filter) }
        });
    }
    unsafe { prompt.show(owner) }
}

/// # Safety
/// rows is an editable list lent to filter for one synchronous call.
/// The callback must release its borrows on return.
unsafe fn rebuild_choices(rows: *mut Json, query: &[u16], filter: FilterRows) -> Vec<ListChoice> {
    let mut query = chooser_caption(query);
    {
        // SAFETY: the chooser has exclusive use between callbacks.
        let mut edit = unsafe { PlanEdit::from_raw(rows) };
        for index in (0..edit.view().count()).rev() {
            edit.remove(index);
        }
    }
    // SAFETY: the edit has ended. Copy labels immediately after return.
    unsafe {
        filter(rows, query.as_mut_ptr());
        ListChoice::rows(PlanRef::from_raw(rows))
    }
}

fn field_space(b: u8) -> bool {
    matches!(b, b' ' | 9..=13)
}

fn field_trim(s: &[u8]) -> &[u8] {
    let start = s.iter().position(|&b| !field_space(b)).unwrap_or(s.len());
    let text = &s[start..];
    &text[..text
        .iter()
        .rposition(|&b| !field_space(b))
        .map_or(0, |n| n + 1)]
}

fn scalar(input: &[u8], factor: bool) -> Option<f64> {
    let text = field_trim(input);
    if factor && text.iter().any(|b| matches!(b, b'e' | b'E')) {
        return None;
    }
    let x = std::str::from_utf8(text).ok()?.parse::<f64>().ok()?;
    x.is_finite().then_some(x)
}

/// A C caller also receives certain well-formed, out-of-range values.
/// Rust callers only consume successful parses.
#[derive(Clone, Copy)]
struct FieldNumber {
    value: f64,
    valid: bool,
}

impl FieldNumber {
    fn checked(self) -> Option<f64> {
        self.valid.then_some(self.value)
    }

    fn finite(value: f64) -> Self {
        Self {
            value,
            valid: value.is_finite(),
        }
    }
}

fn field_literal(s: &[u8], kind: i32, units: i32) -> Option<FieldNumber> {
    match kind {
        PAPER_LENGTH | PAPER_HEIGHT | DISTANCE | POSITIVE => {
            let unit = if matches!(kind, PAPER_LENGTH | PAPER_HEIGHT) {
                if units >= MM {
                    MM
                } else {
                    INCHES
                }
            } else {
                units
            };
            if s.windows(2)
                .any(|pair| pair[1] == b'/' && field_space(pair[0]))
            {
                return None;
            }
            let value = length_inches(s, unit)?;
            Some(FieldNumber {
                value,
                valid: value.abs() < 1e7,
            })
        }
        DEGREES | ANGLE_VALUE | PITCH_ANGLE => {
            let (value, valid) = angle_degrees(s)?;
            Some(FieldNumber { value, valid })
        }
        _ => scalar(s, false).map(FieldNumber::finite),
    }
}

// One operation per field. Fractions use a slash with no preceding space.
// A hyphen after the feet mark separates feet and inches.
fn evaluate_field(input: &[u8], kind: i32, units: i32) -> Option<FieldNumber> {
    if input.len() >= 512 {
        return None;
    }
    let input = field_trim(input);
    if input.is_empty() {
        return None;
    }
    let literal = |text: &[u8]| field_literal(text, kind, units);
    let first = literal(input);
    if first.is_some_and(|r| r.valid) {
        return first;
    }
    let value = |s: &[u8]| literal(s).and_then(FieldNumber::checked);
    for (i, &op) in input.iter().enumerate().skip(1).rev() {
        if !matches!(op, b'+' | b'-' | b'*') && (op != b'/' || !field_space(input[i - 1])) {
            continue;
        }
        let left = field_trim(&input[..i]);
        if left.is_empty() || (op == b'-' && left.last() == Some(&b'\'')) {
            continue;
        }
        let right = &input[i + 1..];
        let result = match op {
            b'+' => value(left).zip(value(right)).map(|(a, b)| a + b),
            b'-' => value(left).zip(value(right)).map(|(a, b)| a - b),
            b'*' => value(left)
                .zip(scalar(right, true))
                .or_else(|| scalar(left, true).zip(value(right)))
                .map(|(a, b)| a * b),
            _ => value(left)
                .zip(scalar(right, true).filter(|&b| b != 0.0))
                .map(|(a, b)| a / b),
        };
        if let Some(x) = result {
            return Some(FieldNumber::finite(x));
        }
    }
    first
}

pub(crate) fn field_number(text: &CStr, kind: i32, units: i32) -> Option<f64> {
    evaluate_field(text.to_bytes(), kind, units)?.checked()
}

/// # Safety
/// The input is null or terminated. A non-null output must be writable.
#[no_mangle]
pub unsafe extern "C" fn read_field_number(
    s: *mut i8,
    kind: i32,
    units: i32,
    out: *mut f64,
) -> bool {
    if s.is_null() || out.is_null() {
        return false;
    }
    // SAFETY: read all input before writing the result, including on failure.
    let Some(number) = evaluate_field(unsafe { CStr::from_ptr(s) }.to_bytes(), kind, units) else {
        return false;
    };
    unsafe { out.write(number.value) };
    number.valid
}

#[cfg(test)]
mod field_tests {
    use super::*;

    #[test]
    fn operators_respect_feet_inches_and_fraction_marks() {
        assert_eq!(field_number(c"8'-1 1/2\" / 3", POSITIVE, MM), Some(32.5));
        assert_eq!(field_number(c"2 * 3'", DISTANCE, FEET), Some(72.0));
        assert_eq!(field_number(c"1/4\x0b+\t1/2", DISTANCE, INCHES), Some(0.75));
        assert_eq!(field_number(c"12d30m - 1d", DEGREES, INCHES), Some(11.5));
        assert_eq!(field_number(c"1e-4", REAL_VALUE, INCHES), Some(0.0001));
        assert_eq!(field_number(c" 36 / -4", INTEGER, FEET), Some(-9.0));
    }

    #[test]
    fn fields_reject_incomplete_expressions_and_overflow() {
        for bad in [c"", c"1/2/", c"/2", c"1 / 0", c"1 + ", c"1+2+3", c"1\xff"] {
            assert_eq!(field_number(bad, DISTANCE, INCHES), None);
        }
        assert_eq!(field_number(c"1e309", REAL_VALUE, INCHES), None);
        assert_eq!(field_number(c"1e308 * 2", REAL_VALUE, INCHES), None);
        assert_eq!(field_number(c"1.5 / 1e1", REAL_VALUE, INCHES), None);
        assert_eq!(field_number(c"5' * 6'", DISTANCE, INCHES), None);
        assert_eq!(field_number(c"45d60m", DEGREES, MM), None);
        assert_eq!(field_number(c"10000000", DISTANCE, INCHES), None);
        let boundary = CString::new(format!("{:>511}", 1)).unwrap();
        let too_long = CString::new(format!("{:>512}", 1)).unwrap();
        assert_eq!(field_number(&boundary, INTEGER, INCHES), Some(1.0));
        assert_eq!(field_number(&too_long, INTEGER, INCHES), None);
    }
}

#[derive(Copy, Clone)]
struct NumberFormat {
    units: i32,
    fraction: i32,
    dms: bool,
}
thread_local! {
    // Remember choices between dialogs without passing addresses of shared
    // buffers to nested color pickers.
    static NUMBER_FORMAT: std::cell::Cell<NumberFormat> = const {
        std::cell::Cell::new(NumberFormat {units: -1, fraction: 0, dms:false})
    };
    static CUSTOM_COLORS: std::cell::Cell<[u32;16]> = const { std::cell::Cell::new([0;16]) };
    static LAST_TECHNIQUE: std::cell::Cell<i32> = const { std::cell::Cell::new(0) };
}
unsafe fn field_units() -> i32 {
    return if NUMBER_FORMAT.get().units < 0 {
        units(plan())
    } else {
        NUMBER_FORMAT.get().units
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
    if NUMBER_FORMAT.get().units >= 0 {
        setstr(
            draft,
            c"units".as_ptr().cast_mut(),
            unit_name(NUMBER_FORMAT.get().units).as_ptr().cast_mut(),
        );
    }
    if NUMBER_FORMAT.get().fraction != 0 {
        let mut buf: [i8; 16] = [0; 16];
        snprintf(
            &raw mut buf as *mut i8,
            size_of::<[i8; 16]>(),
            c"%d".as_ptr().cast_mut(),
            NUMBER_FORMAT.get().fraction,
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
        if (NUMBER_FORMAT.get().dms as i32) != 0 {
            c"dms".as_ptr().cast_mut()
        } else {
            c"decimal".as_ptr().cast_mut()
        },
    );
    let mut options: [Setting; 4] = [Setting { page: wide_ptr!("Format"), path: c"units".as_ptr().cast_mut(), label: wide_ptr!("Distances"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"auto=Use plan units|ft-in=Feet and inches|in=Inches|mm=Millimeters|cm=Centimeters|m=Meters".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Format"), path: c"fraction".as_ptr().cast_mut(), label: wide_ptr!("Inch precision"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"0=Use plan precision|2=1/2|4=1/4|8=1/8|16=1/16|32=1/32|64=1/64".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Format"), path: c"angle".as_ptr().cast_mut(), label: wide_ptr!("Angles"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"decimal=Decimal degrees|dms=Degrees, minutes, seconds".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Format"), path: c"duration".as_ptr().cast_mut(), label: wide_ptr!("Applies to"), type_: READ_FIELD, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"Dialogs during this session".as_ptr().cast_mut(), ..Default::default() }];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Dialog Number and Angle Style"),
        target: draft,
        fields: &raw mut options as *mut Setting,
        count: ((size_of::<[Setting; 4]>() / size_of::<Setting>()) as i32),
        owner: h,
        ..Default::default()
    };
    ui.on_edit = Some(number_style_changed);
    ui.context = draft as *mut c_void;
    if inspect_settings(&raw mut ui) {
        let units = (FEET..=METERS)
            .find(|&k| {
                is(
                    draft,
                    c"units".as_ptr().cast_mut(),
                    unit_name(k).as_ptr().cast_mut(),
                )
            })
            .unwrap_or(-1);
        NUMBER_FORMAT.set(NumberFormat {
            units,
            fraction: atoi(text(draft, c"fraction".as_ptr().cast_mut())),
            dms: is(
                draft,
                c"angle".as_ptr().cast_mut(),
                c"dms".as_ptr().cast_mut(),
            ),
        });
    }
    drop(draft);
}

// Point sizes historically accept the CRT's numeric prefixes, including
// scientific notation. Use a checked suffix after the numeric conversion.
fn point_size(text: &CStr) -> Option<f64> {
    let (size, tail) = numeric_prefix(text)?;
    let start = tail.iter().position(|&b| !field_space(b))?;
    let suffix = &tail[start..];
    (suffix.get(..2)?.eq_ignore_ascii_case(b"pt")
        && suffix[2..]
            .iter()
            .all(|b| matches!(b, b' ' | b'\t' | b'\r' | b'\n')))
    .then_some(size)
}

pub(crate) fn setting_number(
    text: &CStr,
    kind: i32,
    units: i32,
    min: f64,
    max: f64,
) -> Option<f64> {
    let mut x = if kind == PAPER_HEIGHT {
        point_size(text)
            .or_else(|| field_number(text, PAPER_LENGTH, units).map(|n| n * (72.0 / 0.718)))?
    } else {
        field_number(text, kind, units)?
    };
    if (kind == POSITIVE && x <= 0.0) || (kind == INTEGER && x.floor() != x) {
        return None;
    }
    if kind == PITCH_ANGLE {
        if !(0.0..90.0).contains(&x) {
            return None;
        }
        x = 12.0 * (x * std::f64::consts::PI / 180.0).tan();
        if (x - min).abs() < 1e-8 {
            x = min;
        }
        if (x - max).abs() < 1e-8 {
            x = max;
        }
    }
    if !x.is_finite() || x.abs() > 10000000.0 || (min < max && !(min..=max).contains(&x)) {
        return None;
    }
    Some(if kind == DEGREES {
        x * std::f64::consts::PI / 180.0
    } else {
        x
    })
}

pub(crate) fn setting_value(
    text: &CStr,
    kind: i32,
    units: i32,
    min: f64,
    max: f64,
) -> Option<json::Owned> {
    match kind {
        HEX_COLOR if !text.is_empty() && parse_color(text.to_bytes(), false).is_none() => None,
        LABEL | CHOICE | HEX_COLOR => Some(json::Owned::text(text)),
        CHECK_BOX => match text.to_bytes() {
            b"0" => Some(json::Owned::boolean(false)),
            b"1" => Some(json::Owned::boolean(true)),
            _ => None,
        },
        _ => setting_number(text, kind, units, min, max).map(json::Owned::number),
    }
}

/// # Safety
/// Supply a readable field descriptor and terminated input, and an output
/// slot for the detached tree. The caller owns any non-null result.
#[no_mangle]
pub unsafe extern "C" fn parse_setting(
    f: *mut Setting,
    s: *mut i8,
    units: i32,
    out: *mut *mut Json,
) -> bool {
    if out.is_null() {
        return false;
    }
    // SAFETY: only numeric descriptors need their limits initialized.
    let result = if f.is_null() || s.is_null() {
        None
    } else {
        let kind = unsafe { (*f).type_ };
        let (min, max) = if matches!(kind, LABEL | CHOICE | CHECK_BOX | HEX_COLOR) {
            (0.0, 0.0)
        } else {
            unsafe { ((*f).min, (*f).max) }
        };
        setting_value(unsafe { CStr::from_ptr(s) }, kind, units, min, max)
    };
    let ok = result.is_some();
    // SAFETY: the caller owns the detached value on success.
    unsafe { out.write(result.map_or(null_mut(), json::Owned::into_raw)) };
    ok
}

#[cfg(test)]
mod setting_tests {
    use super::*;

    #[test]
    fn paper_points_and_limits_use_the_field_units() {
        let points = |s| setting_number(s, PAPER_HEIGHT, FEET, 1.0, 100.0);
        assert_eq!(points(c"10 PT "), Some(10.0));
        assert_eq!(points(c"1e1pt"), Some(10.0));
        assert_eq!(points(c"10 ptz"), None);
        assert_eq!(points(c"10 p"), None);
        assert_eq!(points(c"10pt2"), None);
        assert_eq!(points(c"-1pt"), None);
        assert_eq!(points(c"1/8 in"), Some(0.125 * (72.0 / 0.718)));
        assert_eq!(
            setting_number(c"45d", PITCH_ANGLE, MM, 0.0, 12.0),
            Some(12.0)
        );
        assert_eq!(setting_number(c"90", PITCH_ANGLE, MM, 0.0, 12.0), None);
    }

    #[test]
    fn validated_values_own_their_text_and_reject_partial_input() {
        let text = CString::new("Drywall").unwrap();
        let row = setting_value(&text, LABEL, FEET, 0.0, 0.0).unwrap();
        std::mem::drop(text);
        assert_eq!(row.view().as_text(), c"Drywall");
        for (s, t) in [
            (c"#abc", HEX_COLOR),
            (c"10", CHECK_BOX),
            (c"2.1", INTEGER),
            (c"0", POSITIVE),
        ] {
            assert!(setting_value(s, t, FEET, 0.0, 0.0).is_none());
        }
    }
}

const ROWS: i32 = 9;
const FIELD_ID: i32 = 300;
const LABEL_ID: i32 = 400;
const SWATCH_ID: i32 = 500;
const LIST_SASH: i32 = 40;
const PREVIEW_SASH: i32 = 41;
#[derive(Copy, Clone, Default)]
struct InspectorColumns {
    pub frame: DialogFrame,
    pub compact: bool,
    pub list_width: i32,
    pub preview_width: i32,
    pub left: i32,
    pub extra: i32,
    pub origin: i32,
    pub start: i32,
    pub dragging: i32,
}
// A callback borrows an Rc for its entire dispatch. Windows receives only
// the numeric ticket. Closing either the pane or the dialog invalidates
// further lookups without releasing memory in use by a nested callback.
thread_local! {
    static INSPECTORS: RefCell<Vec<(u64, Weak<InspectorState>)>> = const { RefCell::new(Vec::new()) };
}

#[derive(Default)]
struct Samples {
    maps: RefCell<[MaterialMap; 2]>,
    // A stand-alone pane can outlive the browser's selected material.
    material: Option<json::Owned>,
    image: Option<json::Owned>,
}

impl Drop for Samples {
    fn drop(&mut self) {
        for map in self.maps.get_mut() {
            // SAFETY: this is the last reference to these maps. Their
            // definition and image still live while the pixels are freed.
            unsafe { free_material_map(map) };
        }
    }
}

struct InspectorState {
    ticket: u64,
    host: Cell<*mut c_void>,
    closed: Cell<bool>,
    dispatching: Cell<bool>,
    options: Inspector,
    validation: *const Inspector,
    validation_text: Cell<Option<&'static [u16]>>,
    fields: RefCell<Vec<Setting>>,
    fixed_paths: Vec<CString>,
    readouts: RefCell<std::collections::HashMap<CString, CString>>,
    changes: RefCell<json::Owned>,
    schema: Option<json::Owned>,
    page: Cell<i32>,
    captions: RefCell<Vec<(i32, Vec<u16>)>>,
    active_page: RefCell<Vec<u16>>,
    shown: [Cell<Option<Setting>>; ROWS as usize],
    original: [Cell<i32>; ROWS as usize],
    fills: [FieldUpdates; ROWS as usize],
    n: Cell<i32>,
    updating: Cell<bool>,
    quiet: Cell<bool>,
    pitch_degrees: Cell<bool>,
    preview: RefCell<ModelPreview>,
    painting: Cell<bool>,
    samples: RefCell<Rc<Samples>>,
    pane: Cell<*mut c_void>,
    last: Cell<V>,
    columns: Cell<InspectorColumns>,
}

impl InspectorState {
    fn register(
        options: Inspector,
        validation: *const Inspector,
        descriptions: Vec<(CString, Setting)>,
        schema: Option<json::Owned>,
    ) -> Option<Rc<Self>> {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let ticket = NEXT
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
            .ok()?;
        let (fixed_paths, fields) = descriptions
            .into_iter()
            .map(|(path, mut f)| {
                f.path = path.as_ptr().cast_mut();
                (path, f)
            })
            .unzip();
        let s = Rc::new(Self {
            ticket,
            options,
            validation,
            validation_text: Cell::new(None),
            schema,
            host: Cell::default(),
            closed: Cell::new(false),
            dispatching: Cell::new(false),
            fixed_paths,
            readouts: RefCell::default(),
            fields: RefCell::new(fields),
            changes: RefCell::new(json::Owned::empty_object()),
            page: Cell::new(-1),
            captions: RefCell::default(),
            active_page: RefCell::default(),
            shown: Default::default(),
            original: Default::default(),
            fills: Default::default(),
            n: Cell::new(0),
            updating: Cell::new(false),
            quiet: Cell::new(false),
            pitch_degrees: Cell::new(false),
            preview: RefCell::default(),
            painting: Cell::new(false),
            samples: RefCell::default(),
            pane: Cell::default(),
            last: Cell::default(),
            columns: Cell::default(),
        });
        INSPECTORS.with_borrow_mut(|entries| entries.push((ticket, Rc::downgrade(&s))));
        Some(s)
    }

    fn bind(&self, h: *mut c_void) -> bool {
        if h.is_null() || !self.host.get().is_null() || self.closed.get() {
            return false;
        }
        self.host.set(h);
        true
    }

    fn close(&self) {
        if !self.closed.replace(true) {
            self.host.set(null_mut());
            self.pane.set(null_mut());
            let _ = INSPECTORS.try_with(|sessions| {
                sessions.borrow_mut().retain(|(id, _)| *id != self.ticket);
            });
        }
    }

    fn for_host(h: *mut c_void) -> Option<Rc<Self>> {
        if h.is_null() {
            return None;
        }
        // Compare weak handles after releasing the registry borrow. Even
        // the last owner of an unrelated dialog may unregister on drop.
        let entries = INSPECTORS.with_borrow(Clone::clone);
        entries
            .iter()
            .rev()
            .filter_map(|(_, s)| s.upgrade())
            .find(|s| s.host.get() == h && !s.closed.get() && !s.validation.is_null())
    }

    fn for_child(ticket: u64, h: *mut c_void) -> Option<Rc<Self>> {
        if h.is_null() {
            return None;
        }
        let s = INSPECTORS
            .with_borrow(|entries| entries.iter().find(|(id, _)| *id == ticket)?.1.upgrade())?;
        (s.host.get() == h && !s.closed.get()).then_some(s)
    }

    /// Dialog commands may pump messages, including while validating a
    /// field. Allow dependent controls to refresh, but never collect a
    /// partially updated page or edit a model while its preview is drawing.
    fn enter(&self) -> Option<TemporaryCell<'_, bool>> {
        if self.closed.get()
            || self.dispatching.get()
            || self.painting.get()
            || self.preview.try_borrow().is_err()
        {
            return None;
        }
        Some(TemporaryCell::new(&self.dispatching, true))
    }

    fn preview_view(&self) -> SpecPreview {
        self.preview.borrow().view
    }

    fn visible(&self, slot: i32) -> Option<Setting> {
        if slot >= self.n.get() {
            return None;
        }
        let row = self.shown.get(usize::try_from(slot).ok()?)?.get()?;
        let index = usize::try_from(self.page.get().checked_add(slot)?).ok()?;
        // Numeric defaults can change during an edit. Fixed rows are
        // stable by index. Dynamic rows belong to this page's snapshot.
        if index < self.fixed_paths.len() {
            self.fields.borrow().get(index).copied()
        } else {
            Some(row)
        }
    }

    fn changes(&self) -> *mut Json {
        // Only short synchronous native operations borrow this tree. Do not
        // keep a Rust view open across a call to a user edit callback.
        self.changes.borrow_mut().as_mut_ptr()
    }

    fn schema(&self) -> *mut Json {
        self.schema
            .as_ref()
            .map_or(null_mut(), |tree| tree.as_ptr().cast_mut())
    }

    fn clear_samples(&self) {
        self.samples.replace(Rc::default());
    }
}

/// A dependent field update is valid only in the dialog that sent it.
/// Handle reuse and another dialog using the same field name are harmless.
pub(crate) struct InspectorUpdate(Rc<InspectorState>);

impl InspectorUpdate {
    pub(crate) fn for_edit(h: *mut c_void, edits: *mut Json, context: *mut c_void) -> Option<Self> {
        let state = InspectorState::for_host(h)?;
        if state.options.context != context || state.changes.try_borrow().ok()?.as_ptr() != edits {
            return None;
        }
        Some(Self(state))
    }
    /// The inspector owns this tree until the last in-flight update
    /// finishes. No plan data or changes borrow crosses a window message.
    pub(crate) fn edit<R>(&self, apply: impl FnOnce(PlanEdit<'_>) -> R) -> Option<R> {
        if !self.active() {
            return None;
        }
        let mut changes = self.0.changes.try_borrow_mut().ok()?;
        Some(apply(changes.edit()))
    }
    pub(crate) fn draft(&self, initial: PlanRef<'_>) -> Option<json::Owned> {
        self.edit(|changes| edited_draft(initial, changes.view()))
            .flatten()
    }

    pub(crate) fn sync(&self, initial: PlanRef<'_>, next: PlanRef<'_>, key: &CStr) {
        let updated = self.edit(|mut changes| {
            let Some(value) = changed_value(initial, changes.view(), next, key) else {
                return false;
            };
            changes.replace(key, value);
            true
        });
        if updated == Some(true) {
            self.refresh(key)
        }
    }

    /// Keep Rust validation on the registered instance. The callback
    /// needs no address into the caller's modal descriptor.
    pub(crate) fn validation(&self, message: Option<&'static [u16]>) {
        if self.active() {
            self.0.validation_text.set(message)
        }
    }

    pub(crate) fn on_page(&self, title: &[u16]) -> bool {
        self.active() && wide_content(&self.0.active_page.borrow()) == wide_content(title)
    }

    pub(crate) fn allow_accept(&self, enabled: bool) {
        if self.active() {
            // SAFETY: the registered inspector owns this dialog and its OK
            // button. EnableWindow may dispatch messages, so retain no borrow.
            unsafe {
                EnableWindow(GetDlgItem(self.0.host.get(), 1), i32::from(enabled));
            }
        }
    }

    pub(crate) fn hint(&self, text: &[u16]) {
        if self.active() && text.contains(&0) {
            // SAFETY: the registered inspector copies this terminated
            // message synchronously into its status label.
            unsafe {
                SetDlgItemTextW(self.0.host.get(), 13, text.as_ptr().cast_mut());
            }
        }
    }

    /// Enable just the input widget. Labels on this page stay readable
    /// even when a different preset disables its dimension controls.
    pub(crate) fn enable_input(&self, key: &CStr, on: bool) {
        if !self.active() {
            return;
        }
        let s = &self.0;
        let Some(index) = s.fixed_paths.iter().position(|path| path.as_c_str() == key) else {
            return;
        };
        let Some(slot) = i32::try_from(index)
            .ok()
            .and_then(|i| i.checked_sub(s.page.get()))
        else {
            return;
        };
        if s.visible(slot).is_none() {
            return;
        }
        // SAFETY: the slot is on this inspector's current page. No form
        // or changes borrow survives the synchronous EnableWindow call.
        let input = unsafe { GetDlgItem(s.host.get(), FIELD_ID + slot) };
        if !input.is_null() && self.active() {
            unsafe {
                EnableWindow(input, i32::from(on));
            }
        }
    }

    /// Choice labels can follow another field. Keep the values in static
    /// storage so a nested refresh cannot invalidate an older descriptor.
    pub(crate) fn choice_labels(&self, key: &CStr, labels: &'static CStr) {
        if !self.active() {
            return;
        }
        let Some(index) = self
            .0
            .fixed_paths
            .iter()
            .position(|path| path.as_c_str() == key)
        else {
            return;
        };
        {
            let Ok(mut fields) = self.0.fields.try_borrow_mut() else {
                return;
            };
            let Some(field) = fields.get_mut(index) else {
                return;
            };
            if field.type_ != CHOICE || !field.items.is_null() {
                return;
            }
            field.options = labels.as_ptr().cast_mut();
        }
        self.refresh(key);
    }

    /// Update the registered copy. A pointer into the caller's field
    /// table would not address the active row after changing pages.
    pub(crate) fn minimum(&self, key: &CStr, minimum: f64) {
        if !self.active() {
            return;
        }
        let Some(index) = self.0.fixed_paths.iter().position(|p| p.as_c_str() == key) else {
            return;
        };
        let Ok(mut fields) = self.0.fields.try_borrow_mut() else {
            return;
        };
        if let Some(field) = fields.get_mut(index) {
            field.min = minimum;
        }
    }

    pub(crate) fn readout(&self, key: &CStr, text: &CStr) {
        if self.active() && self.0.fixed_paths.iter().any(|name| name.as_c_str() == key) {
            self.0
                .readouts
                .borrow_mut()
                .insert(key.to_owned(), text.to_owned());
            self.refresh(key);
        }
    }
    pub(crate) fn active(&self) -> bool {
        !self.0.closed.get() && !self.0.host.get().is_null()
    }
    pub(crate) fn refresh(&self, key: &CStr) {
        if self.active() {
            // SAFETY: the inspector owns its live host on this thread.
            unsafe { refresh_inspector_field(self.0.host.get(), key.as_ptr().cast_mut()) }
        }
    }
    pub(crate) fn enable(&self, key: &CStr, on: bool) {
        if self.active() {
            // SAFETY: the host and path are live for this message.
            unsafe { enable_inspector_field(self.0.host.get(), key.as_ptr().cast_mut(), on) }
        }
    }
}

pub(crate) fn inspector_initial(h: *mut c_void, path: &CStr) -> Option<f64> {
    let s = InspectorState::for_host(h)?;
    let index = s.fixed_paths.iter().position(|p| p.as_c_str() == path)?;
    let fields = s.fields.borrow();
    fields.get(index).map(|f| f.initial)
}

/// Update the live dialog by name without retaining an address into the
/// caller's field array. The next refresh and later page visits see the
/// same default and limits, even after a nested dialog has closed.
pub(crate) fn inspector_number_default(
    h: *mut c_void,
    path: &CStr,
    initial: f64,
    maximum: Option<f64>,
) {
    let Some(s) = InspectorState::for_host(h) else {
        return;
    };
    let Some(index) = s.fixed_paths.iter().position(|p| p.as_c_str() == path) else {
        return;
    };
    let mut fields = s.fields.borrow_mut();
    if let Some(field) = fields.get_mut(index) {
        field.initial = initial;
        if let Some(max) = maximum {
            field.max = max;
        }
    }
}

impl Drop for InspectorState {
    fn drop(&mut self) {
        self.close();
    }
}

unsafe fn focus_field(h: *mut c_void, s: &InspectorState) {
    {
        let mut i: i32 = 0;
        'cycle1: while i < s.n.get() {
            {
                let field: *mut c_void = GetDlgItem(h, FIELD_ID + i);
                let Some(f) = s.visible(i) else { return };
                let type_ = f.type_;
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
    if msg == 130u32 {
        RemoveWindowSubclass(child, page_keys, sid);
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
        let Some(session) = InspectorState::for_child(data, h) else {
            return DefSubclassProc(child, msg, wp, lp);
        };
        let s = &*session;
        let n: i32 = SendMessageW(list, 395u32, 0u64, 0i64) as i32;
        let row: i32 = SendMessageW(list, 392u32, 0u64, 0i64) as i32;
        if n > 1 && row >= 0 && row < n {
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
            if !s.closed.get() && s.page.get() == first {
                focus_field(h, s);
            }
        }
        return 0i64;
    }
    return DefSubclassProc(child, msg, wp, lp);
}

/// The two representations of a dropdown use the same stable key and
/// display text. The key is independent of the localized caption.
pub(crate) enum Choices<'a> {
    Items(PlanRef<'a>),
    Text(&'a CStr),
    Empty,
}

struct Choice<'a> {
    key: &'a [u8],
    title: std::borrow::Cow<'a, CStr>,
}

impl<'a> Choices<'a> {
    /// # Safety
    /// Each non-null list or option string must be readable and remain
    /// unchanged throughout the borrow of this setting.
    pub(crate) unsafe fn for_setting(f: &'a Setting) -> Self {
        if !f.items.is_null() {
            // SAFETY: only borrow the item list for the requested read.
            Self::Items(unsafe { PlanRef::from_raw(f.items) })
        } else if !f.options.is_null() {
            // SAFETY: this setting has a terminated option list.
            Self::Text(unsafe { CStr::from_ptr(f.options) })
        } else {
            Self::Empty
        }
    }

    fn at(&self, index: i32) -> Option<Choice<'_>> {
        match *self {
            Self::Empty => None,
            Self::Items(items) => {
                let item = items.at(index);
                if item.is_null() {
                    return None;
                }
                let key = if item.kind() == STRING {
                    item.as_text()
                } else {
                    item.id()
                };
                let title = [item.text(c"label"), item.text(c"name"), key]
                    .into_iter()
                    .find(|s| !s.is_empty())
                    .unwrap_or(key);
                Some(Choice {
                    key: key.to_bytes(),
                    title: title.into(),
                })
            }
            Self::Text(text) => {
                let option = text
                    .to_bytes()
                    .split(|&b| b == b'|')
                    .nth(usize::try_from(index).ok()?)?;
                if option.len() >= 512 {
                    return None;
                }
                let (key, label) = match option.iter().position(|&b| b == b'=') {
                    None => (option, option),
                    Some(i) => (&option[..i], &option[i + 1..]),
                };
                Some(Choice {
                    key,
                    title: CString::new(label).ok()?.into(),
                })
            }
        }
    }

    pub(crate) fn write(&self, index: i32, value: &mut [i8], title: &mut [u16]) -> bool {
        let Some(choice) = self.at(index) else {
            return false;
        };
        if choice.key.len() >= value.len() || title.is_empty() {
            return false;
        }
        for (dest, &byte) in value.iter_mut().zip(choice.key) {
            *dest = byte as i8;
        }
        value[choice.key.len()] = 0;
        let n = title.len().min(256);
        write_wide(&mut title[..n], &choice.title);
        true
    }
}

/// # Safety
/// Pass a valid setting, a distinct writable value buffer of capacity
/// bytes, and 256 writable UTF-16 units. Neither output needs initialization.
#[no_mangle]
pub unsafe extern "C" fn field_choice(
    f: *mut Setting,
    index: i32,
    value: *mut i8,
    capacity: usize,
    title: *mut u16,
) -> bool {
    if f.is_null() || value.is_null() || title.is_null() || capacity == 0 || index < 0 {
        return false;
    }
    // SAFETY: the legacy descriptor and its sources are borrowed only here.
    let choices = unsafe { Choices::for_setting(&*f) };
    let Some(choice) = choices.at(index) else {
        return false;
    };
    if choice.key.len() >= capacity {
        return false;
    }
    let mut caption = [0u16; 256];
    write_wide(&mut caption, &choice.title);
    // SAFETY: both copies include space for their terminator. Write only
    // the prefix through the first NUL as the original interface did.
    unsafe {
        std::ptr::copy_nonoverlapping(choice.key.as_ptr().cast(), value, choice.key.len());
        value.add(choice.key.len()).write(0);
        let n = caption.iter().position(|&c| c == 0).unwrap_or(255) + 1;
        std::ptr::copy_nonoverlapping(caption.as_ptr(), title, n);
    }
    true
}

#[cfg(test)]
mod choice_tests {
    use super::*;
    #[test]
    fn stable_keys_and_captions_have_independent_limits() {
        let choices = Choices::Text(c"a=First|longer=key=value|4|");
        let mut key = [-1; 7];
        let mut title = [0u16; 256];
        assert!(!choices.write(-1, &mut key, &mut title));
        assert!(!choices.write(1, &mut key[..6], &mut title));
        assert_eq!(key, [-1; 7]);
        assert!(choices.write(1, &mut key, &mut title));
        assert_eq!(fixed_cstr(&key), c"longer");
        assert!(title.starts_with(wide_str!("key=value")));
        assert!(choices.write(2, &mut key, &mut title));
        assert_eq!(fixed_cstr(&key), c"4");
        assert!(choices.write(3, &mut key, &mut title));
        assert_eq!(fixed_cstr(&key), c"");
        assert!(!choices.write(4, &mut key, &mut title));
        assert!(!choices.write(i32::MAX, &mut key, &mut title));
        let long = CString::new(vec![b'a'; 512]).unwrap();
        assert!(Choices::Text(&long).at(0).is_none());
    }

    #[test]
    fn item_labels_fall_back_to_name_then_key() {
        let input = json::Owned::from_bytes(br#"["simple",{"id":"a","name":"Red","label":"Crimson"},{"id":"b","name":"Blue"},{"id":"c"}]"#).unwrap();
        let choices = Choices::Items(input.view());
        for (i, (key, title)) in [
            (c"simple", c"simple"),
            (c"a", c"Crimson"),
            (c"b", c"Blue"),
            (c"c", c"c"),
        ]
        .into_iter()
        .enumerate()
        {
            let value = choices.at(i as i32).unwrap();
            assert_eq!(value.key, key.to_bytes());
            assert_eq!(value.title.as_ref(), title);
        }
        assert!(choices.at(-1).is_none());
        assert!(choices.at(4).is_none());
    }
}

fn field_length(buffer: &mut [u16], value: f64, drawing: PlanRef) {
    let format = NUMBER_FORMAT.get();
    let (fraction, places) = display_precision(drawing);
    let unit = if format.units < 0 {
        plan_units(drawing)
    } else {
        format.units
    };
    let fraction = if format.fraction != 0 {
        format.fraction
    } else {
        fraction
    };
    let text = measurement_text(value, unit, fraction, places);
    let label = CString::new(text.as_bytes()).unwrap_or_default();
    write_wide(buffer, &label);
}

/// Capture the choices before notifying the control. A reset or insertion
/// can reenter the dialog and replace both the current key and its list.
#[derive(PartialEq)]
struct Dropdown {
    rows: Vec<Box<[u16]>>,
    selected: Option<usize>,
    batch: bool,
    mixed: bool,
}

impl Dropdown {
    fn snapshot(
        choices: Choices<'_>,
        value: Option<&CStr>,
        fallback: Option<&CStr>,
        initial: i32,
        batch: bool,
        mixed: bool,
    ) -> Self {
        let mut rows = Vec::new();
        let mut selected = None;
        let mut title = [0; 256];
        for index in 0..4096 {
            let Some(choice) = choices.at(index) else {
                break;
            };
            if choice.key.len() >= 512 {
                break;
            }
            let matches = value
                .or(fallback)
                .map_or(index == initial, |key| key.to_bytes() == choice.key);
            if matches {
                selected = Some(rows.len());
            }
            write_wide(&mut title, &choice.title);
            rows.push(chooser_caption(&title).into_boxed_slice());
        }
        if !mixed && selected.is_none() {
            if let Some(unknown) = value.filter(|key| !key.is_empty()) {
                selected = Some(rows.len());
                rows.push(choice_title(unknown));
            }
        }
        Self {
            rows,
            selected,
            batch,
            mixed,
        }
    }
}

#[derive(PartialEq)]
enum FieldContent {
    Action(Box<[u16]>),
    Check(u64),
    List(Dropdown),
    Text { label: Box<[u16]>, read_only: bool },
}

fn number_label(kind: i32, number: f64, drawing: PlanRef<'_>, pitch_degrees: bool) -> Box<[u16]> {
    if matches!(kind, DISTANCE | POSITIVE) {
        let mut data = [0; 1024];
        field_length(&mut data, number, drawing);
        return chooser_caption(&data).into_boxed_slice();
    }
    let text = if matches!(kind, PAPER_LENGTH | PAPER_HEIGHT) {
        let inches = if kind == PAPER_HEIGHT {
            number * 0.718 / 72.
        } else {
            number
        };
        let unit = if plan_units(drawing) >= MM {
            MM
        } else {
            INCHES
        };
        measurement_text(inches, unit, 64, 1).into_owned()
    } else {
        let pitch = kind == ROOF_PITCH && pitch_degrees;
        let value = if pitch {
            atan(number / 12.) * 180. / std::f64::consts::PI
        } else if kind == DEGREES {
            number * 180. / std::f64::consts::PI
        } else {
            number
        };
        if NUMBER_FORMAT.get().dms && (pitch || matches!(kind, DEGREES | ANGLE_VALUE)) {
            dms_text(value)
        } else {
            significant_text(value, 10)
        }
    };
    choice_title(&CString::new(text).unwrap_or_default())
}

impl FieldContent {
    /// # Safety
    /// Called with the current row and live inspector inputs on the UI
    /// thread. Copy all displayed data before any messages are sent.
    unsafe fn capture(state: &InspectorState, f: Setting) -> Option<Self> {
        let options = (!f.options.is_null()).then(|| unsafe { CStr::from_ptr(f.options) });
        if f.type_ == ACTION_FIELD {
            let mut data = [0; 256];
            write_wide(&mut data, options.unwrap_or(c"Apply"));
            return Some(Self::Action(chooser_caption(&data).into_boxed_slice()));
        }
        if f.path.is_null() {
            return None;
        }
        let key = unsafe { CStr::from_ptr(f.path) };
        let (target, defaults, mixed) = unsafe {
            (
                PlanRef::from_raw(state.options.target),
                PlanRef::from_raw(state.options.defaults),
                PlanRef::from_raw(state.options.mixed),
            )
        };
        let edits = state.changes.try_borrow().ok()?;
        let edit = edits.view().field(key);
        let batch = !mixed.is_null();
        let mixed = batch && mixed.flag(key) && edit.is_null();
        let value = if !edit.is_null() {
            edit
        } else {
            let target = target.property(key);
            if target.is_null() {
                defaults.property(key)
            } else {
                target
            }
        };
        let number = if matches!(value.kind(), NUMBER | J_BOOL) {
            value.scalar_number()
        } else {
            f.initial
        };
        if f.type_ == CHECK_BOX {
            return Some(Self::Check(if mixed { 2 } else { u64::from(number != 0.) }));
        }
        if f.type_ == CHOICE {
            let choices = unsafe { Choices::for_setting(&f) };
            let fallback = if f.items.is_null() { None } else { options };
            let key = (!value.is_null()).then(|| value.as_text());
            return Some(Self::List(Dropdown::snapshot(
                choices,
                key,
                fallback,
                f.initial as i32,
                batch,
                mixed,
            )));
        }
        let read_only = !mixed && f.type_ == READ_FIELD;
        let label = if mixed {
            choice_title(c"No Change")
        } else if read_only {
            if let Some(text) = state.readouts.borrow().get(key) {
                choice_title(text)
            } else if options.is_none() && value.kind() == NUMBER {
                choice_title(&decimal_key(number))
            } else {
                choice_title(options.unwrap_or_else(|| value.as_text()))
            }
        } else if matches!(f.type_, LABEL | HEX_COLOR) {
            choice_title(if value.is_null() {
                options.unwrap_or(c"")
            } else {
                value.as_text()
            })
        } else {
            number_label(
                f.type_,
                number,
                unsafe { PlanRef::from_raw(plan()) },
                state.pitch_degrees.get(),
            )
        };
        Some(Self::Text { label, read_only })
    }
}

/// Only the outermost update sends messages to this slot. A request
/// from a subclass may arrive before the control has even processed the
/// original message. Finish that message, then restart with the latest data.
#[derive(Default)]
struct FieldUpdates {
    busy: Cell<bool>,
    pending: RefCell<Option<ControlFill>>,
}

#[derive(PartialEq)]
struct ControlFill {
    input: *mut c_void,
    page: i32,
    content: FieldContent,
}

impl ControlFill {
    /// # Safety
    /// The captured handle belongs to this dialog and slot. All input
    /// strings are terminated, and each synchronous message borrows them
    /// only until it returns. Recheck the slot after every dispatch.
    unsafe fn display(
        &self,
        state: &InspectorState,
        slot: i32,
        queue: &FieldUpdates,
    ) -> Option<i32> {
        let input = self.input;
        let current = || {
            if state.closed.get() || state.page.get() != self.page || state.host.get().is_null() {
                return false;
            }
            let mut pending = queue.pending.borrow_mut();
            if pending.as_ref() == Some(self) {
                *pending = None;
            }
            if pending.is_some() {
                return false;
            }
            std::mem::drop(pending);
            unsafe { GetDlgItem(state.host.get(), FIELD_ID + slot) == input }
        };
        if !current() {
            return None;
        }
        let query = match &self.content {
            FieldContent::Action(title) => {
                unsafe {
                    SetWindowTextW(input, title.as_ptr().cast_mut());
                }
                return None;
            }
            FieldContent::Check(value) => {
                unsafe {
                    SendMessageW(input, 241, *value, 0);
                }
                240
            }
            FieldContent::List(list) => {
                unsafe {
                    SendMessageW(input, 331, 0, 0);
                }
                let mut selected = -1;
                for (index, row) in list.rows.iter().enumerate() {
                    if !current() {
                        return None;
                    }
                    let position =
                        unsafe { SendMessageW(input, 323, 0, row.as_ptr() as i64) } as i32;
                    if position < 0 {
                        break;
                    }
                    if Some(index) == list.selected {
                        selected = position;
                    }
                }
                if list.batch {
                    if !current() {
                        return None;
                    }
                    let unchanged =
                        unsafe { SendMessageW(input, 323, 0, wide_ptr!("No Change") as i64) }
                            as i32;
                    if unchanged >= 0 {
                        if !current() {
                            return None;
                        }
                        unsafe {
                            SendMessageW(input, 337, unchanged as u64, -2);
                        }
                        if list.mixed {
                            selected = unchanged;
                        }
                    }
                }
                if !current() {
                    return None;
                }
                unsafe {
                    SendMessageW(input, 334, selected as u64, 0);
                }
                327
            }
            FieldContent::Text { label, read_only } => {
                if *read_only {
                    unsafe {
                        SendMessageW(input, 207, 1, 0);
                    }
                    if !current() {
                        return None;
                    }
                }
                unsafe {
                    SetWindowTextW(input, label.as_ptr().cast_mut());
                }
                if !current() {
                    return None;
                }
                unsafe {
                    SendMessageW(input, 197, 1023, 0);
                }
                if !current() {
                    return None;
                }
                unsafe {
                    SendMessageW(input, 185, 0, 0);
                }
                184
            }
        };
        if !current() {
            return None;
        }
        let original = unsafe { SendMessageW(input, query, 0, 0) } as i32;
        current().then_some(original)
    }
}

unsafe fn fill_control(input: *mut c_void, state: &InspectorState, slot: i32, f: Setting) {
    let Ok(i) = usize::try_from(slot) else {
        return;
    };
    let Some(queue) = state.fills.get(i) else {
        return;
    };
    if input.is_null() || state.closed.get() || state.visible(slot).is_none() {
        return;
    }
    // SAFETY: the caller provides a live setting for this slot. Only
    // owned control data can be queued across a nested window procedure.
    let Some(content) = (unsafe { FieldContent::capture(state, f) }) else {
        return;
    };
    let mut update = ControlFill {
        input,
        page: state.page.get(),
        content,
    };
    if queue.busy.get() {
        queue.pending.replace(Some(update));
        return;
    }
    let _busy = TemporaryCell::new(&queue.busy, true);
    loop {
        if let Some(original) = unsafe { update.display(state, slot, queue) } {
            state.original[i].set(original);
        }
        let Some(next) = queue.pending.take() else {
            break;
        };
        if state.closed.get() || next == update {
            break;
        }
        update = next;
    }
}

/* For dependent values set by on_edit. Refresh only the field that was
computed, so partially typed values in the other controls are retained. */

#[no_mangle]
pub unsafe extern "C" fn refresh_inspector_field(h: *mut c_void, path: *mut i8) {
    if path.is_null() {
        return;
    }
    let Some(s) = InspectorState::for_host(h) else {
        return;
    };
    for slot in 0..s.n.get() {
        if let Some(field) = s.visible(slot).filter(|f| strcmp(f.path, path) == 0) {
            let _updating = TemporaryCell::new(&s.updating, true);
            let input = GetDlgItem(h, FIELD_ID + slot);
            if !s.closed.get() && !input.is_null() {
                fill_control(input, &s, slot, field);
            }
            return;
        }
    }
}

/// Build an independent preview, expanding dotted field names into
/// nested properties. No borrow of a control's input survives dispatch.
pub(crate) fn edited_draft(initial: PlanRef<'_>, changes: PlanRef<'_>) -> Option<json::Owned> {
    let mut draft = initial.duplicate()?;
    for item in changes.children() {
        if let Some(key) = item.key() {
            draft.edit().copy_property(key, item);
        }
    }
    Some(draft)
}

fn changed_value(
    initial: PlanRef<'_>,
    changes: PlanRef<'_>,
    next: PlanRef<'_>,
    key: &CStr,
) -> Option<json::Owned> {
    let pending = changes.field(key);
    let current = if pending.is_null() {
        initial.property(key)
    } else {
        pending
    };
    let value = next.property(key);
    if value.is_null() {
        return None;
    }
    if current.is_null()
        || value.kind() != current.kind()
        || (value.scalar_number() - current.scalar_number()).abs() > 1e-7
        || current.as_text() != value.as_text()
    {
        value.duplicate()
    } else {
        None
    }
}

/// # Safety
/// The initial values and optional field changes must be readable.
/// The caller owns the returned detached copy.
#[no_mangle]
pub unsafe extern "C" fn inspector_draft(initial: *mut Json, changes: *mut Json) -> *mut Json {
    unsafe { edited_draft(PlanRef::from_raw(initial), PlanRef::from_raw(changes)) }
        .map_or(null_mut(), json::Owned::into_raw)
}

/// # Safety
/// The inspector owns its live host and editable changes. All source
/// objects and the terminated field path are readable until copied.
#[no_mangle]
pub unsafe extern "C" fn sync_inspector_field(
    h: *mut c_void,
    initial: *mut Json,
    changes: *mut Json,
    next: *mut Json,
    key: *mut i8,
) {
    if key.is_null() || changes.is_null() {
        return;
    }
    let key = unsafe { CStr::from_ptr(key) }.to_owned();
    let value = unsafe {
        changed_value(
            PlanRef::from_raw(initial),
            PlanRef::from_raw(changes),
            PlanRef::from_raw(next),
            &key,
        )
    };
    if let Some(value) = value {
        unsafe { PlanEdit::from_raw(changes) }.replace(&key, value);
        unsafe { refresh_inspector_field(h, key.as_ptr().cast_mut()) }
    }
}

#[no_mangle]
pub unsafe extern "C" fn enable_inspector_field(h: *mut c_void, path: *mut i8, enabled: bool) {
    if path.is_null() {
        return;
    }
    let Some(s) = InspectorState::for_host(h) else {
        return;
    };
    for slot in 0..s.n.get() {
        if s.visible(slot).is_some_and(|f| strcmp(f.path, path) == 0) {
            for base in [FIELD_ID, LABEL_ID, SWATCH_ID] {
                if s.closed.get() {
                    return;
                }
                let input = GetDlgItem(h, base + slot);
                if !input.is_null() {
                    EnableWindow(input, enabled as i32);
                }
            }
            return;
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
    s: &InspectorState,
    slot: i32,
    type_: i32,
) -> (tagRECT, tagRECT, tagRECT) {
    let y = 28 + 21 * slot;
    let mut l = dialog_rect(h, 154, y + 2, 121, 16);
    let mut r = dialog_rect(
        h,
        278,
        y,
        if type_ == HEX_COLOR { 116 } else { 151 },
        if type_ == CHOICE { 160 } else { 16 },
    );
    let mut button = dialog_rect(h, 397, y, 32, 16);
    let InspectorColumns { left, extra, .. } = s.columns.get();
    l.left += left;
    l.right += left + extra / 3;
    r.left += left + extra / 3;
    r.right += left + extra;
    OffsetRect(&mut button, left + extra, 0);
    (l, r, button)
}

unsafe fn field_control(h: *mut c_void, state: &InspectorState, slot: i32, f: Setting) {
    let mut pitch_label: [u16; 128] = [0; 128];
    let mut caption: *mut u16 = f.label;
    if f.type_ == ROOF_PITCH {
        swprintf(
            &raw mut pitch_label as *mut u16,
            (((size_of::<[u16; 128]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("%ls (%ls)"),
            f.label,
            if (state.pitch_degrees.get() as i32) != 0 {
                wide_ptr!("degrees")
            } else {
                wide_ptr!("rise in 12")
            },
        );
        caption = &raw mut pitch_label as *mut u16;
    }
    let batch: bool = (state.options.mixed != (null_mut::<c_void>() as *mut Json));
    let (l, r, button) = field_bounds(h, state, slot, f.type_);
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
        app().instance.get(),
        null_mut::<c_void>(),
    );
    let check: bool = f.type_ == CHECK_BOX;
    let select: bool = f.type_ == CHOICE;
    let action: bool = f.type_ == ACTION_FIELD;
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
        app().instance.get(),
        null_mut::<c_void>(),
    );
    SendMessageW(title, 48u32, font as u64, 1i64);
    SendMessageW(input, 48u32, font as u64, 1i64);
    theme_control(input);
    SetWindowSubclass(input, page_keys, 2, state.ticket);
    if f.type_ == HEX_COLOR {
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
            app().instance.get(),
            null_mut::<c_void>(),
        );
        SendMessageW(picker, 48u32, font as u64, 1i64);
        theme_control(picker);
        SetWindowSubclass(picker, page_keys, 2, state.ticket);
    }
    fill_control(input, state, slot, f);
}

unsafe fn refresh_finish(h: *mut c_void, s: &InspectorState) {
    let _updating = TemporaryCell::new(&s.updating, true);
    let work: *mut Json = s.options.target;
    let texture: bool = (*text(work, c"texture".as_ptr().cast_mut()) as i32) != 0;
    {
        let mut i: i32 = 0;
        while i < s.n.get() {
            {
                let Some(f) = s.visible(i) else { return };
                let key: *mut i8 = f.path;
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
                if GetFocus() != input || f.type_ == CHECK_BOX {
                    fill_control(input, s, i, f);
                }
            }
            i += 1;
        }
    }
}

// Different controls describe the same ceiling or floor datum. Keep the
// latest edit so a later adjustment on another page cannot be overwritten.

fn record_room_change(mut changes: PlanEdit<'_>, path: &CStr) {
    const GROUPS: &[&[&CStr]] = &[
        &[
            c"ceiling.height",
            c"_rough",
            c"_finished",
            c"_ceilingElevation",
            c"followHeight",
        ],
        &[c"structure.floorOffset", c"_floorElevation"],
        &[c"_flat", c"ceiling.type"],
        &[c"structure.floorFinish", c"_resetFinish"],
        &[c"ceiling.finish", c"_resetCeilingFinish"],
    ];
    if let Some(group) = GROUPS.iter().find(|group| group.contains(&path)) {
        for &key in *group {
            if key != path {
                changes.unset(key);
            }
        }
    }
}

unsafe fn update_texture_fields(s: &InspectorState) {
    // SAFETY: the material editor lends its working copy for this dialog.
    // No callbacks are run while reading the settings or replacing the tail.
    let dynamic = texture_settings(unsafe { PlanRef::from_raw(s.options.target) });
    let mut fields = s.fields.borrow_mut();
    fields.truncate(s.fixed_paths.len());
    fields.extend(dynamic);
}

/// Mixed-value edits accept the same two case-insensitive shortcuts as
/// the Windows form. Its space class also includes U+180E.
pub(crate) fn keep_mixed_value(text: &[u16]) -> bool {
    let space =
        |unit: u16| unit == 0x180e || char::from_u32(unit.into()).is_some_and(char::is_whitespace);
    let mut text = wide_content(text);
    while let Some((&first, rest)) = text.split_first() {
        if !space(first) {
            break;
        }
        text = rest;
    }
    while let Some((&last, rest)) = text.split_last() {
        if !space(last) {
            break;
        }
        text = rest;
    }
    let expected: &[u8] = if text.len() == 1 { b"n" } else { b"no change" };
    text.len() == expected.len()
        && text.iter().zip(expected).all(|(&unit, &letter)| {
            u8::try_from(unit).is_ok_and(|ch| ch.to_ascii_lowercase() == letter)
        })
}

/// # Safety
/// The value is null or readable through a terminating UTF-16 zero.
#[no_mangle]
pub unsafe extern "C" fn no_change_text(value: *mut u16) -> bool {
    keep_mixed_value(unsafe { wide_units(value) })
}

#[test]
fn mixed_value_shortcuts_check_both_ends_of_a_bounded_field() {
    for text in [
        "N",
        "n",
        "\u{180e}No Change\u{a0}",
        "\t no chANGE  ",
        "n\0extra",
    ] {
        assert!(keep_mixed_value(&text.encode_utf16().collect::<Vec<_>>()));
    }
    for text in ["", "  ", "name", "no changes", "no  change", "non", "ñ"] {
        assert!(!keep_mixed_value(&text.encode_utf16().collect::<Vec<_>>()));
    }
    assert!(!keep_mixed_value(&[0xd800, 110]));
}

unsafe fn collect_fields(h: *mut c_void, state: &InspectorState) -> bool {
    {
        let mut i: i32 = 0;
        'cycle1: while i < state.n.get() {
            {
                let Some(f) = state.visible(i) else {
                    return false;
                };
                if f.type_ == READ_FIELD || f.type_ == ACTION_FIELD {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let input: *mut c_void = GetDlgItem(h, FIELD_ID + i);
                let mut data: [u16; 1024] = [0; 1024];
                let mut buf: [i8; 4096] = [0; 4096];
                if f.type_ == CHOICE || f.type_ == CHECK_BOX {
                    let previous: i32 = state.original[i as usize].get();
                    let value: i32 = SendMessageW(
                        input,
                        (if f.type_ == CHOICE { 327 } else { 240 }) as u32,
                        0u64,
                        0i64,
                    ) as i32;
                    if value == previous {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    if !state.options.mixed.is_null()
                        && (if f.type_ == CHECK_BOX {
                            ((value == 2) as i32)
                        } else {
                            ((SendMessageW(input, 336u32, value as u64, 0i64) == (-2i32 as i64))
                                as i32)
                        }) != 0
                    {
                        unset(state.changes(), f.path);
                        state.original[i as usize].set(value);
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    if f.type_ == CHECK_BOX {
                        copy_label(&mut buf, if value != 0 { c"1" } else { c"0" });
                    } else if !Choices::for_setting(&f).write(value, &mut buf, &mut data) {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    state.original[i as usize].set(value);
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
                    if !state.options.mixed.is_null()
                        && (f.type_ != LABEL || (flag(state.options.mixed, f.path) as i32) != 0)
                        && keep_mixed_value(&data)
                    {
                        unset(state.changes(), f.path);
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
                let mut input_field: Setting = f;
                if f.type_ == ROOF_PITCH && (state.pitch_degrees.get() as i32) != 0 {
                    input_field.type_ = PITCH_ANGLE;
                }
                let paper0: bool = f.type_ == PAPER_LENGTH || f.type_ == PAPER_HEIGHT;
                let Some(value) = setting_value(
                    fixed_cstr(&buf),
                    input_field.type_,
                    if paper0 { units(plan()) } else { field_units() },
                    f.min,
                    f.max,
                ) else {
                    if state.quiet.get() {
                        return false;
                    }
                    let mut info: [u16; 256] = [0; 256];
                    if f.type_ == HEX_COLOR {
                        wcscpy(
                            &raw mut info as *mut u16,
                            wide_ptr!("Enter a color such as #347ABC."),
                        );
                    } else if paper0 {
                        wcscpy(
                            &raw mut info as *mut u16,
                            if f.type_ == PAPER_HEIGHT {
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
                            (atan(f.min / 12.0f64) * 180.0f64) / 3.141592653589793f64,
                            (atan(f.max / 12.0f64) * 180.0f64) / 3.141592653589793f64,
                        );
                    } else if f.min < f.max && f.type_ != DISTANCE && f.type_ != POSITIVE {
                        swprintf(
                            &raw mut info as *mut u16,
                            (((size_of::<[u16; 256]>() / size_of::<u16>()) as i32) as usize),
                            wide_ptr!("Enter %ls from %g to %g."),
                            if f.type_ == INTEGER {
                                wide_ptr!("a whole number")
                            } else {
                                wide_ptr!("a number")
                            },
                            f.min,
                            f.max,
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
                };
                if !get(state.schema(), c"_rough".as_ptr().cast_mut()).is_null() {
                    record_room_change(state.changes.borrow_mut().edit(), CStr::from_ptr(f.path));
                    if f.type_ == DISTANCE || f.type_ == POSITIVE {
                        SendMessageW(input, 185u32, 0u64, 0i64);
                    }
                }
                if state.options.material {
                    // The private material and owned field value are edited
                    // before any page-list messages can run callbacks.
                    let key = CStr::from_ptr(f.path);
                    update_material_input(
                        PlanEdit::from_raw(state.options.target),
                        key,
                        Some(value),
                    );
                    if key == c"texture" {
                        update_texture_fields(state);
                        page_list(h, state);
                    }
                    state.clear_samples();
                    if f.type_ != CHOICE && f.type_ != CHECK_BOX {
                        SendMessageW(input, 185u32, 0u64, 0i64);
                    }
                } else {
                    state
                        .changes
                        .borrow_mut()
                        .edit()
                        .replace(CStr::from_ptr(f.path), value);
                }
            }
            i += 1;
        }
    }
    SetDlgItemTextW(h, 13, wide_ptr!(""));
    if let Some(edit) = state
        .options
        .on_edit
        .filter(|_| !state.updating.get() && !state.closed.get())
    {
        let _updating = TemporaryCell::new(&state.updating, true);
        edit(h, state.changes(), state.options.context);
        if state.closed.get() {
            return false;
        }
        if let Some(message) = state.validation_text.get() {
            let mut message = chooser_caption(message);
            SetDlgItemTextW(h, 13, message.as_mut_ptr());
            return false;
        }
        // Legacy callers can also validate through their native descriptor.
        let error = state
            .validation
            .as_ref()
            .map_or(null_mut(), |ui| ui.validation_error);
        if !error.is_null() {
            SetDlgItemTextW(h, 13, error);
            return false;
        }
    }
    return true;
}

fn page_title(page: &[u16], part: usize) -> Vec<u16> {
    let mut title = page.iter().copied().take(255).collect::<Vec<_>>();
    if part > 1 {
        title.extend(format!(" ({part})").encode_utf16());
        title.truncate(255);
    }
    if matches!(title.last(), Some(0xd800..=0xdbff)) {
        title.pop();
    }
    title.push(0);
    title
}

unsafe fn show_page(h: *mut c_void, s: &InspectorState, start: i32) {
    {
        let _updating = TemporaryCell::new(&s.updating, true);
        let old = s.n.replace(0);
        for slot in 0..old {
            s.shown[slot as usize].set(None);
            for base in [FIELD_ID, LABEL_ID, SWATCH_ID] {
                let child = GetDlgItem(h, base + slot);
                if !child.is_null() {
                    DestroyWindow(child);
                }
                if s.closed.get() {
                    return;
                }
            }
        }
        // Copy the descriptors before creating controls. A texture change
        // can replace the dynamic tail of the table during a later edit.
        let rows: Vec<_> = {
            let table = s.fields.borrow();
            let tail = usize::try_from(start)
                .ok()
                .and_then(|i| table.get(i..))
                .unwrap_or(&[]);
            let first = tail.first().map_or(null_mut(), |f| f.page);
            tail.iter()
                .take(ROWS as usize)
                .take_while(|f| wcscmp(f.page, first) == 0)
                .copied()
                .collect()
        };
        if let Some(first) = rows.first() {
            s.page.set(start);
            if let Some((_, title)) = s.captions.borrow().iter().find(|(row, _)| *row == start) {
                s.active_page.replace(title.clone());
            }
            SetDlgItemTextW(h, 12, first.page);
            for (i, f) in rows.into_iter().enumerate() {
                if s.closed.get() {
                    return;
                }
                s.shown[i].set(Some(f));
                s.n.set(i as i32 + 1);
                field_control(h, s, i as i32, f);
            }
        } else {
            s.page.set(-1);
            SetDlgItemTextW(h, 12, wide_ptr!("No matching settings"));
        }
    }
    if s.closed.get() {
        return;
    }
    if s.options.material {
        refresh_finish(h, s);
    }
    if !s.pane.get().is_null() {
        page_preview(h, s);
    }
    if let Some(edit) = s
        .options
        .on_edit
        .filter(|_| s.page.get() >= 0 && !s.closed.get())
    {
        let _updating = TemporaryCell::new(&s.updating, true);
        edit(h, s.changes(), s.options.context);
    }
}

unsafe fn page_list(h: *mut c_void, s: &InspectorState) {
    let mut query = [0u16; 256];
    GetDlgItemTextW(h, 10, query.as_mut_ptr(), query.len() as i32);
    let mut captions = Vec::new();
    {
        let table = s.fields.borrow();
        let mut first = 0;
        for group in table.chunk_by(|a, b| wcscmp(a.page, b.page) == 0) {
            let page = group[0].page;
            let match_name = SearchLocale::User.contains(wide_units(page), &query);
            for (i, rows) in group.chunks(ROWS as usize).enumerate() {
                if match_name
                    || rows
                        .iter()
                        .any(|f| SearchLocale::User.contains(wide_units(f.label), &query))
                {
                    captions.push((first, page_title(wide_units(page), i + 1)));
                }
                first += rows.len() as i32;
            }
        }
    }
    SendDlgItemMessageW(h, 11, 388, 0, 0);
    let mut best = 0;
    for (first, title) in &mut captions {
        if s.closed.get() {
            return;
        }
        let row = list_add(h, title.as_mut_ptr(), *first);
        if *first == s.page.get()
            || (s.page.get() < 0
                && !s.options.initial_page.is_null()
                && wcscmp(title.as_mut_ptr(), s.options.initial_page) == 0)
        {
            best = row;
        }
    }
    s.captions.replace(captions);
    SendDlgItemMessageW(h, 11, 390, best as u64, 0);
}

unsafe fn filter_pages(h: *mut c_void, s: &InspectorState) {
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

fn is_flat(preview: &SpecPreview, material: bool) -> bool {
    if material {
        preview.technique >= 4
    } else {
        !preview.ground.valid || preview.technique >= 3
    }
}

fn flat_preview(s: &InspectorState) -> bool {
    s.preview
        .try_borrow()
        .is_ok_and(|v| is_flat(&v.view, s.options.material))
}

fn section_page(page: &[u16]) -> bool {
    let pages: [&[u16]; 3] = [
        wide_str!("Structure"),
        wide_str!("Ceiling"),
        wide_str!("Tray and coffers"),
    ];
    pages
        .iter()
        .any(|name| wide_content(name) == wide_content(page))
}

unsafe fn page_preview(h: *mut c_void, s: &InspectorState) {
    if s.options.material {
        InvalidateRect(s.pane.get(), null_mut::<tagRECT>(), 0);
        return;
    }
    if !s.preview_view().room.valid || s.page.get() < 0 {
        return;
    }
    let Some(field) = s.visible(0) else {
        return;
    };
    // SAFETY: this page name belongs to the active inspector. The
    // navigation caption can have a continuation number appended.
    let section = section_page(unsafe { wide_units(field.page) });
    if (section as i32) != ((s.preview_view().technique == 4) as i32) {
        s.preview.borrow_mut().view.technique = if (section as i32) != 0 {
            4
        } else {
            LAST_TECHNIQUE.get()
        };
        s.preview.borrow_mut().reset();
        SendDlgItemMessageW(
            h,
            PREVIEW_MODE,
            334u32,
            s.preview_view().technique as u64,
            0i64,
        );
    }
    SetTimer(h, PREVIEW_TIMER as u64, 1u32, None);
}

fn room_toggle(key: &CStr, tag: PlanRef) -> Option<bool> {
    let ceiling = tag.field(c"ceiling");
    Some(match key.to_bytes() {
        b"_resetCeilingFinish" => !ceiling.has(c"finish"),
        b"_resetFinish" => !tag.field(c"structure").has(c"floorFinish"),
        b"followHeight" => !ceiling.has(c"height"),
        b"_flat" => !matches!(
            ceiling.text(c"type").to_bytes(),
            b"vaulted" | b"cathedral" | b"none"
        ),
        b"ceiling.followRoof" => ceiling.option(c"followRoof", true),
        _ => return None,
    })
}

fn section_length(key: &CStr, d: RoomSection) -> Option<f64> {
    Some(match key.to_bytes() {
        b"_rough" => d.ceiling - d.floor + d.floor_finish,
        b"_finished" => d.ceiling - d.floor - d.finish,
        b"_ceilingElevation" => d.base + d.ceiling,
        b"_floorElevation" => d.base + d.floor,
        b"structure.floorOffset" => d.floor,
        b"structure.floorFinish" => d.floor_finish,
        b"ceiling.height" => d.ceiling,
        b"ceiling.finish" => d.finish,
        _ => return None,
    })
}

fn set_room_heights(mut edits: PlanEdit, ceiling: PlanRef, d: RoomSection) {
    let keys = [c"_rough", c"_finished", c"_ceilingElevation"];
    if keys.iter().any(|key| edits.view().has(key)) {
        edits.set_number(c"ceiling.height", ceiling.number(c"height", d.ceiling));
        for key in keys {
            edits.unset(key);
        }
    }
    if edits.view().has(c"_floorElevation") {
        edits.set_number(c"structure.floorOffset", d.floor);
        edits.unset(c"_floorElevation");
    }
}

/// # Safety
/// Inspector fields and controls belong to this live dispatch. Copy the
/// room first, then release all borrows before sending Windows messages.
unsafe fn refresh_room_fields(h: *mut c_void, s: &InspectorState) {
    let d = s.preview_view().room;
    if !d.valid
        || !s.options.mixed.is_null()
        || !unsafe { PlanRef::from_raw(s.schema()) }.has(c"_rough")
    {
        return;
    }
    let room = {
        let (drawing, temporary) = unsafe {
            (
                PlanRef::from_raw(plan()),
                PlanRef::from_raw(app().room_refs.get()),
            )
        };
        let key = app().sel.get();
        let row = drawing.field(c"roomTags").resolve_child(key);
        let row = if row.is_null() {
            temporary.field(c"roomTags").resolve_child(key)
        } else {
            row
        };
        s.preview.borrow().room(row.id())
    };
    let tag = room.as_ref().map_or(PlanRef::empty(), json::Owned::view);
    let ceiling = tag.field(c"ceiling");
    set_room_heights(s.changes.borrow_mut().edit(), ceiling, d);
    let _updating = TemporaryCell::new(&s.updating, true);
    for i in 0..s.n.get() {
        if s.closed.get() {
            return;
        }
        let Some(f) = s.visible(i) else {
            return;
        };
        let Some(original) = s.original.get(i as usize) else {
            return;
        };
        let field = unsafe { GetDlgItem(h, FIELD_ID + i) };
        if field.is_null() || f.path.is_null() {
            continue;
        }
        // SAFETY: the registered inspector owns this field path.
        let key = unsafe { CStr::from_ptr(f.path) };
        if f.type_ == CHECK_BOX {
            let Some(state) = room_toggle(key, tag) else {
                continue;
            };
            original.set(i32::from(state));
            unsafe {
                SendMessageW(field, 241, u64::from(state), 0);
            }
        } else if key == c"ceiling.type" {
            let shape = match ceiling.text(c"type") {
                t if t.is_empty() => c"flat",
                t => t,
            };
            let choices = unsafe { Choices::for_setting(&f) };
            let mut value = [0; 32];
            let mut title = [0; 256];
            let mut j = 0;
            while choices.write(j, &mut value, &mut title) {
                if fixed_cstr(&value) == shape {
                    original.set(j);
                    unsafe {
                        SendMessageW(field, 334, j as u64, 0);
                    }
                    break;
                }
                j += 1;
            }
        } else if matches!(f.type_, DISTANCE | POSITIVE) && unsafe { GetFocus() } != field {
            let Some(value) = section_length(key, d) else {
                continue;
            };
            let mut label = [0u16; 64];
            field_length(&mut label, value, unsafe { PlanRef::from_raw(plan()) });
            unsafe {
                SetWindowTextW(field, label.as_mut_ptr());
            }
            if !s.closed.get() {
                unsafe {
                    SendMessageW(field, 185, 0, 0);
                }
            }
        }
    }
}

unsafe fn update_preview(h: *mut c_void, s: &InspectorState) {
    if s.pane.get().is_null() {
        return;
    }
    if !s.options.diagram.is_none() {
        InvalidateRect(s.pane.get(), null_mut::<tagRECT>(), 0);
        return;
    }
    if s.options.material {
        refresh_finish(h, s);
        InvalidateRect(s.pane.get(), null_mut::<tagRECT>(), 0);
        return;
    }
    let request = {
        let Ok(changes) = s.changes.try_borrow() else {
            return;
        };
        PropertyPreview::read(
            s.schema
                .as_ref()
                .map_or_else(PlanRef::empty, |fields| fields.view()),
            changes.view(),
        )
    };
    // SAFETY: the inspector owns the request. Its field table and draft
    // are no longer borrowed when the editor runs the trial.
    let Some(draft) = (unsafe { request.model() }) else {
        return;
    };
    if s.closed.get() {
        return;
    }
    let frame = unsafe { ModelPreview::selected(draft, s.preview_view()) };
    if s.closed.get() {
        return;
    }
    s.preview.replace(frame);
    refresh_room_fields(h, s);
    EnableWindow(GetDlgItem(h, PREVIEW_ORBIT), !flat_preview(s) as i32);
    EnableWindow(
        GetDlgItem(h, PREVIEW_WEIGHT),
        ((flat_preview(s) as i32) != 0 && s.preview_view().technique != 4) as i32,
    );
    InvalidateRect(s.pane.get(), null_mut::<tagRECT>(), 0);
}

unsafe extern "C" fn pane_proc(
    h: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    subclass: u64,
    data: u64,
) -> i64 {
    if msg == 130 {
        RemoveWindowSubclass(h, pane_proc, subclass);
        if let Some(s) = InspectorState::for_child(data, GetParent(h)) {
            if s.pane.get() == h {
                s.pane.set(null_mut());
            }
            if s.validation.is_null() {
                s.close();
            }
        }
        return DefSubclassProc(h, msg, wp, lp);
    }
    let Some(session) = InspectorState::for_child(data, GetParent(h)).filter(|s| s.pane.get() == h)
    else {
        return DefSubclassProc(h, msg, wp, lp);
    };
    let s = &*session;
    // Keep the scene alive with a local frame. Do not hold an inspector
    // borrow while drawing, sending notifications or releasing capture.
    if s.painting.get() {
        return DefSubclassProc(h, msg, wp, lp);
    }
    let _painting = TemporaryCell::new(&s.painting, true);
    let Ok(mut frame) = s.preview.try_borrow().map(|frame| frame.clone()) else {
        return DefSubclassProc(h, msg, wp, lp);
    };
    let mut p = frame.view;
    if msg == 20u32 {
        return 1i64;
    }
    if msg == 15u32 || (msg == 792u32 && wp != 0 && !s.options.diagram.is_none()) {
        let Some(paint) = PaintSession::begin(h, msg, wp) else {
            return 0;
        };
        let dc = paint.dc();
        let mut r: tagRECT = tagRECT::default();
        GetClientRect(h, &raw mut r);
        let Some(buffer) = MemorySurface::compatible(dc, r.right, r.bottom) else {
            return 0;
        };
        let back = buffer.dc();
        let mut drawn: bool = false;
        if let Some(diagram) = s.options.diagram {
            // Own the snapshot across both the font query and the diagram.
            // Either can synchronously destroy this inspector.
            let Some(mut draft) = s.changes.try_borrow().ok().and_then(|changes| {
                edited_draft(PlanRef::from_raw(s.options.target), changes.view())
            }) else {
                return 0;
            };
            let font = SelectObject(back, SendMessageW(h, 49, 0, 0) as *mut c_void);
            if !s.closed.get() && s.pane.get() == h {
                diagram(back, r, draft.as_mut_ptr(), s.options.context);
            }
            SelectObject(back, font);
            drawn = true;
        } else if s.options.material {
            let samples = s.samples.borrow().clone();
            let target = samples
                .material
                .as_ref()
                .map_or(s.options.target, |m| m.as_ptr().cast_mut());
            let Ok(mut maps) = samples.maps.try_borrow_mut() else {
                return 0;
            };
            let map = &mut maps[usize::from(p.technique == 5 || (p.technique < 4 && p.weights))];
            if map.def.is_null() {
                *map = surface_map(
                    PlanRef::from_raw(scene_library().data),
                    PlanRef::from_raw(target),
                );
            }
            let mut image = property(target, c"_edit.photo".as_ptr().cast_mut());
            let key = PlanRef::from_raw(target).text(c"texture").to_bytes();
            if key.strip_prefix(b"asset:") != Some(PlanRef::from_raw(image).id().to_bytes()) {
                image = samples
                    .image
                    .as_ref()
                    .map_or(s.options.image, |i| i.as_ptr().cast_mut());
            }
            // The sample owner and its map borrow survive a nested paint.
            drawn = paint_material_sample(&p, back, r, map, PlanRef::from_raw(image));
        } else {
            drawn = frame.paint(back, r);
        }
        if s.closed.get() || s.pane.get() != h {
            return 0;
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
        return 0;
    }
    if !s.options.diagram.is_none() {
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
        if s.closed.get() || s.pane.get() != h {
            return 0;
        }
        SetCapture(h);
        s.last.set(v(
            (((((lp as u64) & 65535u64) as u16) as i16) as i32) as f64,
            ((((((lp as u64) >> 16) & 65535u64) as u16) as i16) as i32) as f64,
        ));
        return 0i64;
    }
    if msg == 514u32 && GetCapture() == h {
        ReleaseCapture();
        return 0i64;
    }
    if msg == 515u32 {
        s.preview.borrow_mut().reset();
        InvalidateRect(h, null_mut::<tagRECT>(), 0);
        return 0i64;
    }
    if msg == 522u32 {
        p.scale = clamp(
            p.scale
                * pow(
                    1.15f64,
                    ((((((wp >> 16) & 65535u64) as u16) as i16) as i32) as f64) / 120.0f64,
                ),
            0.1f64,
            30.0f64,
        );
        if !s.closed.get() && s.pane.get() == h {
            s.preview.borrow_mut().view = p;
            InvalidateRect(h, null_mut(), 0);
        }
        return 0i64;
    }
    if (msg == 512u32 && GetCapture() == h) || msg == 256u32 {
        let mut delta: V = V::default();
        if msg == 512u32 {
            let at0: V = v(
                (((((lp as u64) & 65535u64) as u16) as i16) as i32) as f64,
                ((((((lp as u64) >> 16) & 65535u64) as u16) as i16) as i32) as f64,
            );
            delta = sub(at0, s.last.get());
            s.last.set(at0);
        } else {
            if wp == 36u64 {
                frame.reset();
                p = frame.view;
            } else if wp == 107u64 || wp == 187u64 {
                p.scale = fmin(30.0f64, p.scale * 1.15f64);
            } else if wp == 109u64 || wp == 189u64 {
                p.scale = fmax(0.1f64, p.scale / 1.15f64);
            } else if wp < 37u64 || wp > 40u64 {
                return DefSubclassProc(h, msg, wp, lp);
            }
            delta = v(
                (15 * (((wp == 39u64) as i32) - ((wp == 37u64) as i32))) as f64,
                (15 * (((wp == 40u64) as i32) - ((wp == 38u64) as i32))) as f64,
            );
        }
        if is_flat(&p, s.options.material)
            || ((s.options.material as i32) != 0
                && IsDlgButtonChecked(GetParent(h), PREVIEW_ORBIT) == 0)
        {
            p.pan = add(p.pan, delta);
        } else if IsDlgButtonChecked(GetParent(h), PREVIEW_ORBIT) != 0 {
            p.yaw -= delta.x * 0.012f64;
            p.pitch = clamp(p.pitch + delta.y * 0.012f64, -1.55f64, 1.55f64);
        }
        if !s.closed.get() && s.pane.get() == h {
            s.preview.borrow_mut().view = p;
            InvalidateRect(h, null_mut(), 0);
        }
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
        app().instance.get(),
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
    s: &InspectorState,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
) {
    if !s.options.diagram.is_none() {
        s.pane.set(preview_control(
            h,
            PREVIEW_PANE,
            wide_ptr!("STATIC"),
            wide_ptr!("Preview"),
            256u32,
            x,
            y,
            width,
            height + 36,
        ));
        if !s.pane.get().is_null() && SetWindowSubclass(s.pane.get(), pane_proc, 1, s.ticket) == 0 {
            s.pane.set(null_mut());
        }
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
    let modes: [*mut u16; 4] = [
        wide_ptr!("Standard"),
        wide_ptr!("Vector View"),
        wide_ptr!("Glass House"),
        wide_ptr!("Plan View"),
    ];
    if s.options.material {
        let shapes: [*mut u16; 6] = [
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
                SendMessageW(combo, 323u32, 0u64, shapes[i as usize] as i64);
                i += 1;
            }
        }
        s.preview.borrow_mut().view.technique = (clamp(
            num(
                get(app().prefs.get(), c"materials".as_ptr().cast_mut()),
                c"previewShape".as_ptr().cast_mut(),
            ),
            0.0f64,
            ((((size_of::<[*mut u16; 6]>() / size_of::<*mut u16>()) as i32) - 1) as f64),
        ) as i32);
        s.preview.borrow_mut().view.weights = flag(
            get(app().prefs.get(), c"materials".as_ptr().cast_mut()),
            c"previewVector".as_ptr().cast_mut(),
        );
        s.preview.borrow_mut().reset();
    } else {
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[*mut u16; 4]>() / size_of::<*mut u16>()) as i32)) {
                SendMessageW(combo, 323u32, 0u64, modes[i as usize] as i64);
                i += 1;
            }
        }
        s.preview.borrow_mut().view.technique = if (is(
            app().prefs.get(),
            c"dialogPreview".as_ptr().cast_mut(),
            c"vector".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            1
        } else {
            LAST_TECHNIQUE.get()
        };
    }
    SendMessageW(combo, 334u32, s.preview_view().technique as u64, 0i64);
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
    s.pane.set(preview_control(
        h,
        PREVIEW_PANE,
        wide_ptr!("STATIC"),
        wide_ptr!("Object preview"),
        256u32,
        x,
        y + 20,
        width,
        height,
    ));
    if !s.pane.get().is_null() && SetWindowSubclass(s.pane.get(), pane_proc, 1, s.ticket) == 0 {
        s.pane.set(null_mut());
    }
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
        if (s.options.material as i32) != 0 {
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
    if s.options.material {
        CheckDlgButton(
            h,
            PREVIEW_WEIGHT,
            (if (s.preview_view().weights as i32) != 0 {
                1
            } else {
                0
            }) as u32,
        );
        EnableWindow(GetDlgItem(h, PREVIEW_ORBIT), !flat_preview(s) as i32);
        EnableWindow(GetDlgItem(h, PREVIEW_WEIGHT), !flat_preview(s) as i32);
    }
    update_preview(h, s);
    if s.preview_view().room.valid {
        SendMessageW(combo, 323u32, 0u64, wide_ptr!("Room Section") as i64);
        page_preview(h, s);
    }
}

unsafe fn setup_preview(h: *mut c_void, s: &InspectorState) {
    let mut rect: tagRECT = tagRECT::default();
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
        ..Default::default()
    };
    GetMonitorInfoW(MonitorFromWindow(h, 2u32), &raw mut info);
    let w: i32 = (rect.right - rect.left) + extra.right;
    let compact: bool = {
        let value = w > info.rcWork.right - info.rcWork.left;
        s.columns.set(InspectorColumns {
            compact: value,
            ..s.columns.get()
        });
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

unsafe fn place_preview(h: *mut c_void, s: &InspectorState, dx: i32, dy: i32) {
    let c = s.columns.get();
    let small: bool = c.compact;
    let x: i32 = if (small as i32) != 0 { 8 } else { 439 };
    let y: i32 = if (small as i32) != 0 { 103 } else { 8 };
    let width: i32 = if (small as i32) != 0 { 136 } else { 197 };
    let height: i32 = if (small as i32) != 0 { 72 } else { 173 };
    let grow: i32 = if (small as i32) != 0 {
        c.left
    } else {
        (dx - c.left - c.extra)
    };
    let push: i32 = if (small as i32) != 0 { 0 } else { (dx - grow) };
    let top: i32 = if (small as i32) != 0 { (dy / 2) } else { 0 };
    let mut pane: tagRECT = dialog_rect(
        h,
        x,
        if !s.options.diagram.is_none() {
            y
        } else {
            (y + 20)
        },
        width,
        if !s.options.diagram.is_none() {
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
    if s.options.diagram.is_none() {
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
    InvalidateRect(s.pane.get(), null_mut::<tagRECT>(), 0);
}

unsafe fn dialog_width(h: *mut c_void, units0: i32) -> i32 {
    return dialog_rect(h, 0, 0, units0, 0).right;
}

unsafe fn arrange_columns(h: *mut c_void, s: &InspectorState) {
    let mut c = s.columns.get();
    let mut client: tagRECT = tagRECT::default();
    GetClientRect(h, &raw mut client);
    let dpi: i32 = window_dpi(h);
    let dx: i32 = client.right - MulDiv(c.frame.size.cx, dpi, c.frame.dpi);
    let dy: i32 = client.bottom - MulDiv(c.frame.size.cy, dpi, c.frame.dpi);
    let side: bool = !s.pane.get().is_null() && !c.compact;
    let list: i32 = dialog_width(h, 136);
    let preview: i32 = if (side as i32) != 0 {
        dialog_width(h, 197)
    } else {
        0
    };
    let min_list: i32 = dialog_width(h, if (c.compact as i32) != 0 { 126 } else { 76 });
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
        MulDiv(c.list_width, dpi, 96) as f64,
        min_list as f64,
        (space - min_preview) as f64,
    ) as i32;
    let mut p: i32 = if (side as i32) != 0 {
        (clamp(
            MulDiv(c.preview_width, dpi, 96) as f64,
            min_preview as f64,
            (space - min_list) as f64,
        ) as i32)
    } else {
        0
    };
    if c.dragging == LIST_SASH {
        w = fmin(w as f64, (space - p) as f64) as i32;
    } else {
        p = fmin(p as f64, (space - w) as f64) as i32;
    }
    c.left = w - list;
    c.extra = dx - c.left - (p - preview);
    s.columns.set(c);
    let mut search: tagRECT = dialog_rect(h, 8, 8, 136, 15);
    search.right += c.left;
    position_control(h, 10, search);
    let mut pages: tagRECT = dialog_rect(
        h,
        8,
        28,
        136,
        if (c.compact as i32) != 0 { 70 } else { 190 },
    );
    pages.right += c.left;
    pages.bottom += if (c.compact as i32) != 0 {
        (dy / 2)
    } else {
        dy
    };
    position_control(h, 11, pages);
    let mut bar: tagRECT = dialog_rect(h, 147, 8, 4, 210);
    OffsetRect(&raw mut bar, c.left, 0);
    bar.bottom += dy;
    position_control(h, LIST_SASH, bar);
    let mut header: tagRECT = dialog_rect(h, 153, 10, 276, 14);
    OffsetRect(&raw mut header, c.left, 0);
    header.right += c.extra;
    position_control(h, 12, header);
    {
        let mut i: i32 = 0;
        while i < s.n.get() {
            {
                let Some(field) = s.visible(i) else { return };
                let type_ = field.type_;
                let (l, r, b) = field_bounds(h, s, i, type_);
                position_control(h, LABEL_ID + i, l);
                position_control(h, FIELD_ID + i, r);
                if type_ == HEX_COLOR {
                    position_control(h, SWATCH_ID + i, b);
                }
            }
            i += 1;
        }
    }
    if !s.pane.get().is_null() {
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
    if msg == 130 {
        RemoveWindowSubclass(child, column_sash, sid);
        return DefSubclassProc(child, msg, wp, lp);
    }
    let h = GetParent(child);
    let Some(session) = InspectorState::for_child(data, h) else {
        return DefSubclassProc(child, msg, wp, lp);
    };
    let s = &*session;
    let mut c = s.columns.get();
    let list = sid == LIST_SASH as u64;
    if msg == 513u32 || (msg == 512u32 && c.dragging == (sid as i32) && GetCapture() == child) {
        let mut pt: tagPOINT = tagPOINT {
            x: ((((lp as u64) & 65535u64) as u16) as i16) as i32,
            y: (((((lp as u64) >> 16) & 65535u64) as u16) as i16) as i32,
        };
        MapWindowPoints(child, h, &raw mut pt, 1u32);
        if msg == 513u32 {
            let mut r: tagRECT = tagRECT::default();
            GetWindowRect(
                GetDlgItem(h, if (list as i32) != 0 { 11 } else { PREVIEW_PANE }),
                &raw mut r,
            );
            c.origin = pt.x;
            c.start = MulDiv(r.right - r.left, 96, window_dpi(h));
            c.dragging = sid as i32;
            s.columns.set(c);
            SetCapture(child);
        } else {
            let width =
                c.start.saturating_add(
                    MulDiv(pt.x.saturating_sub(c.origin), 96, window_dpi(h))
                        .saturating_mul(if list { 1 } else { -1 }),
                );
            if list {
                c.list_width = width;
            } else {
                c.preview_width = width;
            }
            s.columns.set(c);
            arrange_columns(h, s);
        }
        return 0i64;
    }
    if c.dragging == (sid as i32) && (msg == 514u32 || msg == 533u32 || msg == 31u32) {
        c.dragging = 0;
        s.columns.set(c);
        if msg == 514u32 {
            let mut r: tagRECT = tagRECT::default();
            GetWindowRect(
                GetDlgItem(h, if (list as i32) != 0 { 11 } else { PREVIEW_PANE }),
                &raw mut r,
            );
            let width = MulDiv(r.right - r.left, 96, window_dpi(h));
            if list {
                c.list_width = width;
            } else {
                c.preview_width = width;
            }
            s.columns.set(c);
            setnum(
                dialog_details(s.options.title, true),
                if (list as i32) != 0 {
                    c"listWidth".as_ptr().cast_mut()
                } else {
                    c"previewWidth".as_ptr().cast_mut()
                },
                width as f64,
            );
        } else {
            if list {
                c.list_width = c.start;
            } else {
                c.preview_width = c.start;
            }
            s.columns.set(c);
            arrange_columns(h, s);
        }
        if GetCapture() == child {
            ReleaseCapture();
        }
        return 0i64;
    }
    return sash_default(child, msg, wp, lp, true);
}

unsafe fn setup_columns(h: *mut c_void, s: &InspectorState) {
    static anchors: [DialogAnchor; 5] = [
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
    ];
    let mut c = s.columns.get();
    c.frame = dialog_layout(h, &anchors);
    let entry: *mut Json = dialog_details(s.options.title, false);
    c.list_width = clamp(
        number(
            entry,
            c"listWidth".as_ptr().cast_mut(),
            MulDiv(dialog_width(h, 136), 96, window_dpi(h)) as f64,
        ),
        0.0f64,
        32768.0f64,
    ) as i32;
    c.preview_width = clamp(
        number(
            entry,
            c"previewWidth".as_ptr().cast_mut(),
            MulDiv(dialog_width(h, 197), 96, window_dpi(h)) as f64,
        ),
        0.0f64,
        32768.0f64,
    ) as i32;
    s.columns.set(c);
    {
        let mut id0: i32 = LIST_SASH;
        while id0
            <= (if !s.pane.get().is_null() && !c.compact {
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
                    app().instance.get(),
                    null_mut::<c_void>(),
                );
                SetWindowSubclass(child, column_sash, id0 as u64, s.ticket);
            }
            id0 += 1;
        }
    }
    {
        let mut child: *mut c_void = GetWindow(h, 5u32);
        while !child.is_null() {
            if (GetWindowLongPtrW(child, -16i32) & 65536i64) != 0 {
                SetWindowSubclass(child, page_keys, 2u64, s.ticket);
            }
            child = GetWindow(child, 2u32);
        }
    }
    arrange_columns(h, s);
}

unsafe fn preview_command(h: *mut c_void, s: &InspectorState, ctrl: i32, event: i32) -> bool {
    if !s.pane.get().is_null() && ctrl >= PREVIEW_MODE && ctrl <= PREVIEW_WEIGHT {
        if ctrl == PREVIEW_MODE && event == 1 {
            let old: i32 = s.preview_view().technique;
            s.preview.borrow_mut().view.technique =
                SendDlgItemMessageW(h, ctrl, 327u32, 0u64, 0i64) as i32;
            if (s.options.material as i32) != 0
                || ((old == 4) as i32) != ((s.preview_view().technique == 4) as i32)
            {
                s.preview.borrow_mut().reset();
            }
            if !s.options.material && s.preview_view().technique < 3 {
                LAST_TECHNIQUE.set(s.preview_view().technique);
            }
            EnableWindow(GetDlgItem(h, PREVIEW_ORBIT), !flat_preview(s) as i32);
            EnableWindow(
                GetDlgItem(h, PREVIEW_WEIGHT),
                if (s.options.material as i32) != 0 {
                    (!flat_preview(s) as i32)
                } else {
                    (((flat_preview(s) as i32) != 0 && s.preview_view().technique != 4) as i32)
                },
            );
        }
        if ctrl == PREVIEW_FIT {
            s.preview.borrow_mut().reset();
        }
        s.preview.borrow_mut().view.monochrome = IsDlgButtonChecked(h, PREVIEW_COLOR) == 0;
        s.preview.borrow_mut().view.weights = IsDlgButtonChecked(h, PREVIEW_WEIGHT) != 0u32;
        if (s.options.material as i32) != 0 && !app().prefs.get().is_null() {
            let prefs: *mut Json =
                ensure(app().prefs.get(), c"materials".as_ptr().cast_mut(), OBJECT);
            setnum(
                prefs,
                c"previewShape".as_ptr().cast_mut(),
                s.preview_view().technique as f64,
            );
            setbool(
                prefs,
                c"previewVector".as_ptr().cast_mut(),
                s.preview_view().weights,
            );
        }
        InvalidateRect(s.pane.get(), null_mut::<tagRECT>(), 0);
        return true;
    }
    return false;
}

/// Opaque to native callers. Only the owner's handle is transferred through
/// the C interface. The subclass resolves a ticket and pins its own Rc.
pub struct MaterialPane(Rc<InspectorState>);

impl MaterialPane {
    /// # Safety
    /// The parent belongs to this editor thread and has a dialog font.
    pub(crate) unsafe fn attach(
        h: *mut c_void,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
    ) -> Option<Self> {
        if !on_editor_thread() {
            return None;
        }
        let s = InspectorState::register(
            Inspector {
                material: true,
                ..Default::default()
            },
            std::ptr::null(),
            Vec::new(),
            None,
        )?;
        if !s.bind(h) {
            return None;
        }
        // SAFETY: the parent is live and the registration already exists.
        unsafe { preview_controls(h, &s, x, y, width, height) };
        if s.closed.get() || s.pane.get().is_null() {
            return None;
        }
        Some(Self(s))
    }

    pub(crate) fn display(&self, material: PlanRef<'_>, image: PlanRef<'_>) {
        Self::show(&self.0, material, image);
    }

    pub(crate) fn dispatch(&self, h: *mut c_void, wp: u64) -> bool {
        Self::command(&self.0, h, wp)
    }

    fn show(s: &InspectorState, material: PlanRef<'_>, image: PlanRef<'_>) {
        if s.closed.get() {
            return;
        }
        let samples = Samples {
            material: material.duplicate(),
            image: image.duplicate(),
            maps: RefCell::default(),
        };
        s.samples.replace(Rc::new(samples));
        let pane = s.pane.get();
        if !pane.is_null() {
            // SAFETY: pane is assigned by preview_controls on this thread
            // and cleared on WM_NCDESTROY. No JSON borrow goes to Windows.
            unsafe {
                InvalidateRect(pane, null_mut(), 0);
            }
        }
    }

    fn command(s: &InspectorState, h: *mut c_void, wp: u64) -> bool {
        if s.host.get() != h || h.is_null() {
            return false;
        }
        let Some(_guard) = s.enter() else {
            return false;
        };
        // SAFETY: dispatch only to the live parent of this registration.
        unsafe { preview_command(h, s, (wp & 65535) as i32, ((wp >> 16) & 65535) as i32) }
    }
}

impl Drop for MaterialPane {
    fn drop(&mut self) {
        self.0.close()
    }
}

/// # Safety
/// The dialog must be live on the editor thread. Release the returned
/// opaque handle once using dispose_sample on that same thread.
#[no_mangle]
pub unsafe extern "C" fn attach_sample(
    h: *mut c_void,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
) -> *mut MaterialPane {
    unsafe { MaterialPane::attach(h, x, y, width, height) }
        .map_or(null_mut(), |p| Box::into_raw(Box::new(p)))
}

/// # Safety
/// pane must be null or a live handle from attach_sample.
#[no_mangle]
pub unsafe extern "C" fn sample_command(h: *mut c_void, pane: *mut MaterialPane, wp: u64) -> bool {
    if pane.is_null() || !on_editor_thread() {
        return false;
    }
    // SAFETY: release the handle borrow before dispatch, which may dispose it.
    let state = unsafe { (*pane).0.clone() };
    MaterialPane::command(&state, h, wp)
}

/// # Safety
/// The pane must be live on the calling editor thread. Each non-null
/// input is a readable tree for the duration of this call only.
#[no_mangle]
pub unsafe extern "C" fn show_sample(
    pane: *mut MaterialPane,
    material: *mut Json,
    image: *mut Json,
) {
    if pane.is_null() || !on_editor_thread() {
        return;
    }
    // SAFETY: take the callback's own reference and snapshot both inputs.
    unsafe {
        MaterialPane::show(
            &(*pane).0.clone(),
            PlanRef::from_raw(material),
            PlanRef::from_raw(image),
        );
    }
}

/// # Safety
/// pane must be null or an owned handle returned by attach_sample on this
/// thread. Call once. In-flight callbacks keep their own data alive.
#[no_mangle]
pub unsafe extern "C" fn dispose_sample(pane: *mut MaterialPane) {
    if !pane.is_null() && on_editor_thread() {
        // SAFETY: ownership was transferred by Box::into_raw.
        unsafe {
            std::mem::drop(Box::from_raw(pane));
        }
    }
}

unsafe fn settings_help(h: *mut c_void, s: &InspectorState) {
    let ui = &s.options;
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
    swprintf(  &raw mut message  as *mut u16 , (((size_of::<[u16; 2048]>() / size_of::<u16>()) as i32) as usize), wide_ptr!("%ls%lsSearch by field or panel name. Use Ctrl+Tab or Ctrl+F6 to change panels. Hold Shift to go back. Drag the dividers to adjust the column widths.%ls%ls%ls\n\nChoose OK to keep your edits or Cancel to discard them."),  if ! topic .is_null() { topic } else { wide_ptr!("") } ,  if ! topic .is_null() { wide_ptr!("\n\n") } else { wide_ptr!("") } ,  if  (GetWindowLongPtrW(GetDlgItem(h, 14),  -16i32 ) &  268435456i64 ) != 0  { wide_ptr!("\n\nNumber style changes the display of distances and angles for this session. A length can include a calculation, such as 36 in + 6 in. Use spaces around a division sign.") } else { wide_ptr!("") } ,  if ! (*ui).mixed .is_null() { wide_ptr!("\n\nNo Change leaves each selected item as it was. Type N in a value field to restore No Change. A filled checkbox indicates that the selections differ.") } else { wide_ptr!("") } ,  if  ! s.pane.get() .is_null() &&  (*ui).diagram.is_none()  { wide_ptr!("\n\nDrag in the 3D preview to orbit. Use the mouse wheel to zoom and Fit to reset the view.") } else { wide_ptr!("") } );
    native_prompt(
        h,
        &raw mut message as *mut u16,
        &raw mut title as *mut u16,
        (0 | 64) as u32,
    );
}

unsafe fn settings_proc(
    window: DialogWindow<'_>,
    s: &InspectorState,
    msg: u32,
    wp: u64,
    lp: i64,
) -> i64 {
    let h = window.handle;
    if msg == 130 {
        s.close();
        return 0;
    }
    if !window.is_live() || s.closed.get() {
        return 0;
    }
    if msg == 272 {
        if !s.bind(h) {
            return 0;
        }
        let Some(_dispatch) = s.enter() else { return 0 };
        SetWindowTextW(h, s.options.title);
        SendDlgItemMessageW(
            h,
            10,
            (5376 + 1) as u32,
            1u64,
            wide_ptr!("Search settings") as i64,
        );
        SendDlgItemMessageW(h, 10, 197u32, 255u64, 0i64);
        SetWindowSubclass(GetDlgItem(h, 10), list_keys, 1u64, 0u64);
        s.pitch_degrees.set(flag(
            settings(plan()),
            c"roofPitchDegrees".as_ptr().cast_mut(),
        ));
        let style = s.fields.borrow().iter().any(|f| {
            matches!(
                f.type_,
                DISTANCE | POSITIVE | DEGREES | ANGLE_VALUE | ROOF_PITCH
            )
        });
        ShowWindow(GetDlgItem(h, 14), if (style as i32) != 0 { 5 } else { 0 });
        filter_pages(h, s);
        if s.closed.get() {
            return 0;
        }
        if !s.schema().is_null() || (s.options.material as i32) != 0 || !s.options.diagram.is_none()
        {
            setup_preview(h, s);
        }
        setup_columns(h, s);
        focus_field(h, s);
        return 0i64;
    }
    if resize_dialog(h, s.columns.get().frame, msg, wp, lp) {
        if msg == 5u32 {
            arrange_columns(h, s);
        }
        return 1i64;
    }
    if !matches!(msg, 273 | 275) {
        return 0;
    }
    let Some(_dispatch) = s.enter() else { return 0 };
    if msg == 275u32
        && wp == (PREVIEW_TIMER as u64)
        && (!s.pane.get().is_null() || !s.options.on_edit.is_none())
    {
        KillTimer(h, PREVIEW_TIMER as u64);
        s.quiet.set(true);
        if collect_fields(h, s) {
            update_preview(h, s);
        }
        s.quiet.set(false);
        return 1i64;
    }
    if msg != 273 || s.updating.get() {
        return 0i64;
    }
    if (((wp & 65535u64) as u16) as i32) == 9 {
        settings_help(h, s);
        return 1i64;
    }
    let ctrl: i32 = ((wp & 65535u64) as u16) as i32;
    let event: i32 = (((wp >> 16) & 65535u64) as u16) as i32;
    if ctrl >= FIELD_ID && ctrl < FIELD_ID + s.n.get() && event == 0 {
        let Some(f) = s.visible(ctrl - FIELD_ID) else {
            return 0;
        };
        if f.type_ == ACTION_FIELD {
            setbool(s.changes(), f.path, true);
            let ok: bool = collect_fields(h, s);
            unset(s.changes(), f.path);
            if (ok as i32) != 0 && (s.options.material as i32) != 0 {
                s.clear_samples();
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
        && ctrl < FIELD_ID + s.n.get()
        && event == 0
        && s.visible(ctrl - FIELD_ID)
            .is_some_and(|f| CStr::from_ptr(f.path) == c"roofPitchDegrees"))
    {
        let degrees: bool = IsDlgButtonChecked(h, ctrl) == 1u32;
        if collect_fields(h, s) {
            s.pitch_degrees.set(degrees);
            show_page(h, s, s.page.get());
            SetFocus(GetDlgItem(h, ctrl));
        } else {
            CheckDlgButton(
                h,
                ctrl,
                (if (s.pitch_degrees.get() as i32) != 0 {
                    1
                } else {
                    0
                }) as u32,
            );
            s.original[(ctrl - FIELD_ID) as usize].set(s.pitch_degrees.get() as i32);
            setbool(
                s.changes(),
                c"roofPitchDegrees".as_ptr().cast_mut(),
                s.pitch_degrees.get(),
            );
        }
        return 1i64;
    }
    if ctrl >= SWATCH_ID && ctrl < SWATCH_ID + s.n.get() && event == 0 {
        let mut custom = CUSTOM_COLORS.get();
        let index: i32 = (FIELD_ID + ctrl) - SWATCH_ID;
        let mut old: [u16; 32] = [0; 32];
        GetDlgItemTextW(
            h,
            index,
            &raw mut old as *mut u16,
            ((size_of::<[u16; 32]>() / size_of::<u16>()) as i32),
        );
        let rgb: u32 =
            (if (old[0] as i32) == (35u16 as i32) && wcslen(&raw mut old as *mut u16) == 7usize {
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
            lpCustColors: custom.as_mut_ptr(),
            Flags: (2 | 1) as u32,
            ..Default::default()
        };
        let chosen = ChooseColorW(&raw mut picker) != 0;
        CUSTOM_COLORS.set(custom);
        if chosen && !s.closed.get() {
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
    if (((s.options.material as i32) != 0 || !s.options.on_edit.is_none())
        && ctrl >= FIELD_ID
        && ctrl < FIELD_ID + s.n.get()
        && (event == 0 || event == 1 || ((s.options.material as i32) != 0 && event == 512)))
    {
        s.quiet.set(true);
        if collect_fields(h, s) {
            update_preview(h, s);
        }
        s.quiet.set(false);
        return 1i64;
    }
    if ((!s.pane.get().is_null() || !s.options.on_edit.is_none())
        && ctrl >= FIELD_ID
        && ctrl < FIELD_ID + s.n.get()
        && (event == 768
            || event == 1
            || event == 0
            || (event == 512
                && ((s.preview_view().room.valid as i32) != 0
                    || (s.options.material as i32) != 0))))
    {
        SetTimer(h, PREVIEW_TIMER as u64, 170u32, None);
    }
    if preview_command(h, s, ctrl, event) {
        return 1i64;
    }
    if !s.options.mixed.is_null() && ctrl >= FIELD_ID && ctrl < FIELD_ID + s.n.get() && event == 256
    {
        let Some(f) = s.visible(ctrl - FIELD_ID) else {
            return 0;
        };
        if (flag(s.options.mixed, f.path) as i32) != 0
            && SendDlgItemMessageW(h, ctrl, 184u32, 0u64, 0i64) == 0
        {
            SendDlgItemMessageW(h, ctrl, 177u32, 0u64, -1i32 as i64);
        }
    }
    if ctrl == 14 && event == 0 {
        if collect_fields(h, s) {
            number_style(h);
            if s.closed.get() {
                return 1;
            }
            show_page(h, s, s.page.get());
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
                    if SendDlgItemMessageW(h, 11, 409u32, i as u64, 0i64) == (s.page.get() as i64) {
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

fn apply_changes(mut target: PlanEdit<'_>, changes: PlanRef<'_>, mixed: bool) {
    for change in changes.children() {
        let Some(path) = change.key() else { continue };
        if mixed {
            target.copy_value(path, change);
        } else {
            target.copy_property(path, change);
        }
    }
}

/// # Safety
/// For counts in 1..=i32::MAX - MAX_TEXTURE_FIELDS, a non-null fields
/// pointer must describe a consecutive, initialized table which
/// stays readable and unchanged for the duration of this borrow.
pub(crate) unsafe fn inspector_rows(ui: &Inspector) -> Option<&[Setting]> {
    if ui.target.is_null() || ui.fields.is_null() || ui.count <= 0 {
        return None;
    }
    ui.count.checked_add(MAX_TEXTURE_FIELDS)?;
    // SAFETY: the Windows ABI lends count records. The table is borrowed
    // only until we have a private copy or finish a synchronous visit.
    let rows = unsafe { std::slice::from_raw_parts(ui.fields, ui.count as usize) };
    rows.iter()
        .all(|f| !f.page.is_null() && !f.path.is_null())
        .then_some(rows)
}

/// # Safety
/// The caller lends the descriptor, its strings, working tree and choice
/// lists for the entire synchronous call. A callback may set validation_error
/// or edit the supplied changes. It must not release these inputs or retain
/// the temporary changes after the dialog returns.
#[no_mangle]
pub unsafe extern "C" fn inspect_settings(options: *mut Inspector) -> bool {
    if options.is_null() {
        return false;
    }
    // SAFETY: snapshot the descriptor. Never borrow through a native edit
    // callback which may write its validation result back to the original.
    let mut ui = unsafe { options.read() };
    let Some(rows) = (unsafe { inspector_rows(&ui) }) else {
        return false;
    };
    if visiting_specs() {
        // SAFETY: a batch edit is synchronous and does not open Windows.
        return unsafe { visit_settings(&ui, rows) };
    }
    let fields = rows.to_vec();
    if !on_editor_thread() {
        return false;
    }
    let _guard = EditorGuard::enter();
    if ui.title.is_null() {
        ui.title = wide_ptr!("");
    }
    let mut last = [0u16; 256];
    let remember = unsafe { PlanRef::from_raw(app().prefs.get()) }.flag(c"dialogLastPanel");
    if ui.initial_page.is_null() && remember {
        // SAFETY: read only while converting the preference into this
        // call's own buffer. Do not write its address to a caller's struct.
        let saved = unsafe { PlanRef::from_raw(dialog_details(ui.title, false)) };
        write_wide(&mut last, saved.text(c"panel"));
        if last[0] != 0 {
            ui.initial_page = last.as_mut_ptr();
        }
    }
    let editor = app();
    let preview = editor.spec_edit.get();
    let _restore = TemporaryCell::new(&editor.spec_edit, false);
    let schema = if !ui.material && ui.diagram.is_none() && preview && selection_count() != 0 {
        if ui.preview_fields.is_null() {
            // SAFETY: the current editor owns the active selection.
            Some(unsafe { selected_fields() })
        } else {
            unsafe { PlanRef::from_raw(ui.preview_fields) }.duplicate()
        }
    } else {
        None
    };
    // SAFETY: every fixed path is non-null and terminated by the caller.
    let descriptions = fields
        .into_iter()
        .map(|field| (unsafe { CStr::from_ptr(field.path) }.to_owned(), field))
        .collect();
    let Some(s) = InspectorState::register(ui, options, descriptions, schema) else {
        return false;
    };
    if ui.material {
        unsafe { update_texture_fields(&s) };
    }
    let owner = if ui.owner.is_null() {
        app().main.get()
    } else {
        ui.owner
    };
    let state = s.clone();
    // SAFETY: the modal host owns this callback. All borrowed native data
    // remains live until the callback is unregistered and this call returns.
    let ok = unsafe {
        run_dialog(owner, 207, move |window, msg, wp, lp| {
            settings_proc(window, &state, msg, wp, lp)
        })
    } == 1;
    s.close();
    if ok {
        // SAFETY: the dialog is closed. Apply a private, independent edit
        // set while the caller grants exclusive use of the target.
        apply_changes(
            unsafe { PlanEdit::from_raw(ui.target) },
            s.changes.borrow().view(),
            !ui.mixed.is_null(),
        );
    }
    let active = s.active_page.borrow();
    if let Some(page) = active
        .strip_suffix(&[0])
        .filter(|page| remember && !page.is_empty())
    {
        let name = String::from_utf16_lossy(page);
        if let Ok(name) = CString::new(name) {
            // SAFETY: dialog_details creates or returns the live preferences
            // entry. No callbacks execute during this edit.
            unsafe { PlanEdit::from_raw(dialog_details(ui.title, true)) }.set_text(c"panel", &name);
        }
    }
    ok
}

#[cfg(test)]
mod inspector_session_tests {
    use super::*;

    #[test]
    fn closed_child_tickets_do_not_cross_threads_or_follow_reused_handles() {
        let h = std::ptr::dangling_mut::<u8>().cast();
        let owner = Inspector::default();
        let session = InspectorState::register(owner, &owner, vec![], None).unwrap();
        assert!(session.bind(h));
        let ticket = session.ticket;
        let pinned = InspectorState::for_child(ticket, h).unwrap();
        let weak = Rc::downgrade(&session);
        assert!(InspectorState::for_child(ticket, null_mut()).is_none());
        std::thread::spawn(move || {
            assert!(
                InspectorState::for_child(ticket, std::ptr::dangling_mut::<u8>().cast()).is_none()
            )
        })
        .join()
        .unwrap();
        session.close();
        session.close();
        assert!(!session.bind(h));
        std::mem::drop(session);
        let newer = InspectorState::register(owner, &owner, vec![], None).unwrap();
        assert!(newer.bind(h));
        assert!(InspectorState::for_child(ticket, h).is_none());
        assert!(Rc::ptr_eq(&newer, &InspectorState::for_host(h).unwrap()));
        assert!(pinned.enter().is_none());
        assert!(weak.upgrade().is_some());
        std::mem::drop(pinned);
        assert!(weak.upgrade().is_none());
        std::mem::drop(newer);
        assert!(InspectorState::for_host(h).is_none());
    }

    #[test]
    fn dependent_updates_are_allowed_while_recursive_commands_are_blocked() {
        let h = std::ptr::dangling_mut::<u8>().cast();
        let owner = Inspector::default();
        let field = Setting {
            initial: 1500.,
            max: 200000.,
            ..Setting::EMPTY
        };
        let s = InspectorState::register(owner, &owner, vec![(c"lumens".to_owned(), field)], None)
            .unwrap();
        assert!(s.bind(h));
        s.shown[0].set(Some(field));
        s.n.set(1);
        s.page.set(0);
        {
            let _guard = s.enter().unwrap();
            assert!(s.enter().is_none());
            inspector_number_default(h, c"lumens", 2866., Some(400000.));
            assert_eq!(inspector_initial(h, c"lumens"), Some(2866.));
            assert_eq!(s.visible(0).unwrap().initial, 2866.);
            assert_eq!(s.visible(0).unwrap().max, 400000.);
            assert!(s.visible(-1).is_none());
            assert!(s.visible(1).is_none());
            assert!(s.visible(i32::MAX).is_none());
        }
        assert!(s.enter().is_some());
        {
            let _drawing = TemporaryCell::new(&s.painting, true);
            assert!(s.enter().is_none());
        }
        assert!(s.enter().is_some());
        let _drawing = s.preview.borrow_mut();
        assert!(s.enter().is_none());
    }

    #[test]
    fn section_preview_resolves_heights_using_the_actual_room_and_page() {
        let page = wide_content(wide_str!("Ceiling"));
        assert!(section_page(page));
        assert!(!section_page(&page_title(page, 2)));
        let room =
            json::Owned::from_bytes(br#"{"ceiling":{"height":96,"type":"cathedral"}}"#).unwrap();
        let mut edits = json::Owned::from_bytes(
            br#"{"_floorElevation":100,"_rough":90,"_finished":88,"_ceilingElevation":190}"#,
        )
        .unwrap();
        let d = RoomSection {
            base: 100.,
            floor: 2.,
            floor_finish: 0.75,
            ceiling: 90.,
            finish: 0.5,
            ..RoomSection::default()
        };
        set_room_heights(edits.edit(), room.view().field(c"ceiling"), d);
        assert_eq!(edits.view().count(), 2);
        assert_eq!(edits.view().num(c"structure.floorOffset"), 2.);
        assert_eq!(edits.view().num(c"ceiling.height"), 96.);
        assert_eq!(room_toggle(c"_flat", room.view()), Some(false));
        assert_eq!(section_length(c"_rough", d), Some(88.75));
        assert_eq!(section_length(c"_finished", d), Some(87.5));
        assert_eq!(section_length(c"_ceilingElevation", d), Some(190.));
        assert_eq!(section_length(c"_floorElevation", d), Some(102.));
    }

    #[test]
    fn changing_a_material_keeps_the_active_paint_source_alive() {
        let s =
            InspectorState::register(Inspector::default(), std::ptr::null(), vec![], None).unwrap();
        let mut m = json::Owned::empty_object();
        let mut photo = json::Owned::empty_object();
        m.edit().set_text(c"texture", c"asset:red");
        photo.edit().set_text(c"id", c"red");
        MaterialPane::show(&s, m.view(), photo.view());
        let painting = s.samples.borrow().clone();
        m.edit().set_text(c"texture", c"asset:blue");
        photo.edit().set_text(c"id", c"blue");
        MaterialPane::show(&s, m.view(), photo.view());
        assert_eq!(
            s.samples.borrow().image.as_ref().unwrap().view().id(),
            c"blue"
        );
        std::mem::drop((s, m, photo));
        assert_eq!(
            painting.material.as_ref().unwrap().view().text(c"texture"),
            c"asset:red"
        );
        assert_eq!(painting.image.as_ref().unwrap().view().id(), c"red");
    }

    #[test]
    fn nested_paths_and_mixed_edits_use_their_original_key_semantics() {
        let mut changes = json::Owned::empty_object();
        changes.edit().set_number(c"ceiling.height", 102.);
        changes.edit().set_number(c"_rough", 120.);
        changes.edit().set_number(c"_floorElevation", 8.);
        record_room_change(changes.edit(), c"ceiling.height");
        assert!(changes.view().field(c"_rough").is_null());
        assert_eq!(changes.view().num(c"_floorElevation"), 8.);
        let mut single = json::Owned::empty_object();
        let mut mixed = json::Owned::empty_object();
        apply_changes(single.edit(), changes.view(), false);
        apply_changes(mixed.edit(), changes.view(), true);
        assert_eq!(single.view().field(c"ceiling").num(c"height"), 102.);
        assert!(single.view().field(c"ceiling.height").is_null());
        assert_eq!(mixed.view().num(c"ceiling.height"), 102.);
        assert!(mixed.view().field(c"ceiling").is_null());
    }

    #[test]
    fn saved_panel_titles_fit_without_splitting_a_surrogate_pair() {
        let title: Vec<_> = format!("{}🙂", "A".repeat(254)).encode_utf16().collect();
        let clipped = page_title(&title, 1);
        assert_eq!(clipped.len(), 255);
        assert_eq!(clipped.last(), Some(&0));
        assert!(String::from_utf16(&clipped).is_ok());
        let name: Vec<_> = "Details".encode_utf16().collect();
        assert_eq!(page_title(&name, 2), wide_str!("Details (2)"));
    }
}

#[cfg(test)]
mod prompt_tests {
    use super::*;

    #[test]
    fn only_a_live_enabled_item_can_be_returned_from_a_chooser() {
        let mut source = json::Owned::from_bytes(
            br#"[{"label":"Available","hint":"One"},{"label":"Disabled","disabled":true}]"#,
        )
        .unwrap();
        let prompt = ChoicePrompt::read(wide_str!("Pick"), source.view(), 0, wide_str!("Run"));
        source.edit().remove(0);
        std::mem::drop(source);
        assert_eq!(&*prompt.entry(0).unwrap().title, wide_str!("Available"));
        assert_eq!(&*prompt.entry(0).unwrap().hint, wide_str!("One"));
        assert_eq!(prompt.result(1), 0);
        for value in [i64::MIN, -1, 0, 2, 3, i64::MAX] {
            assert_eq!(prompt.result(value), -1);
        }
        assert!(prompt.entry(-1).is_none());
    }

    #[test]
    fn the_native_filter_sees_empty_rows_and_a_terminated_query() {
        unsafe extern "C" fn filter(rows: *mut Json, query: *mut u16) {
            // SAFETY: only invoked below with a private empty array.
            unsafe {
                if count(rows) == 0 && wide_units(query) == [65, 66] {
                    list_row(rows, c"Found".as_ptr().cast_mut(), null_mut());
                }
            }
        }
        let mut rows = json::Owned::from_bytes(br#"[{"label":"Old"}]"#).unwrap();
        let mut query = chooser_caption(&[65, 66, 0, 67]);
        // SAFETY: the callback only appends to this local array.
        unsafe { rebuild_choices(rows.as_mut_ptr(), &mut query, filter) };
        assert_eq!(rows.view().count(), 1);
        assert_eq!(rows.view().at(0).text(c"label"), c"Found");
    }
}

/// A modal inspector can dispatch another inspector before returning. Only
/// a number crosses the native boundary. Each callback pins its own state
/// and releases the registry borrow before it can send a window message.
mod contexts {
    use std::{
        any::Any,
        cell::RefCell,
        collections::HashMap,
        ffi::c_void,
        marker::PhantomData,
        rc::Rc,
        sync::atomic::{AtomicUsize, Ordering},
    };

    thread_local! {
        static LIVE:RefCell<HashMap<usize,Rc<dyn Any>>>=RefCell::new(HashMap::new());
    }
    static NEXT: AtomicUsize = AtomicUsize::new(1);

    pub(crate) struct InspectorContext<T: 'static> {
        ticket: usize,
        local: PhantomData<Rc<T>>,
    }

    impl<T: 'static> InspectorContext<T> {
        pub(crate) fn register(state: Rc<T>) -> Option<Self> {
            if !crate::on_editor_thread() {
                return None;
            }
            let ticket = NEXT
                .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
                .ok()?;
            LIVE.with_borrow_mut(|entries| entries.insert(ticket, state));
            Some(Self {
                ticket,
                local: PhantomData,
            })
        }
        pub(crate) fn token(&self) -> *mut c_void {
            std::ptr::without_provenance_mut(self.ticket)
        }
        pub(crate) fn lookup(token: *mut c_void) -> Option<Rc<T>> {
            if !crate::on_editor_thread() {
                return None;
            }
            LIVE.with_borrow(|entries| entries.get(&token.addr()).cloned())?
                .downcast()
                .ok()
        }
    }

    impl<T: 'static> Drop for InspectorContext<T> {
        fn drop(&mut self) {
            // State destruction may itself close a nested editor.
            let removed = LIVE.with_borrow_mut(|entries| entries.remove(&self.ticket));
            drop(removed);
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        #[test]
        fn nested_inspectors_pin_only_live_contexts_of_the_right_type() {
            crate::with_test_editor(|| {
                let outer = InspectorContext::register(Rc::new(String::from("outer"))).unwrap();
                let token = outer.token();
                let active = InspectorContext::<String>::lookup(token).unwrap();
                let nested = InspectorContext::register(Rc::new(String::from("inner"))).unwrap();
                assert_ne!(token, nested.token());
                assert!(InspectorContext::<u8>::lookup(token).is_none());
                drop(outer);
                assert!(InspectorContext::<String>::lookup(token).is_none());
                assert_eq!(active.as_str(), "outer");
                assert_eq!(
                    InspectorContext::<String>::lookup(nested.token())
                        .unwrap()
                        .as_str(),
                    "inner"
                );
                let id = nested.token().addr();
                std::thread::spawn(move || {
                    crate::with_test_editor(|| {
                        let _other = InspectorContext::register(Rc::new(String::new())).unwrap();
                        assert!(InspectorContext::<String>::lookup(
                            std::ptr::without_provenance_mut(id)
                        )
                        .is_none());
                    })
                })
                .join()
                .unwrap();
            });
        }
    }
}

pub(crate) use contexts::InspectorContext;

/// Keep all inspector labels, paths and choice data in Rust storage until
/// the synchronous inspector returns. Growing the field list does not
/// invalidate a native descriptor because those are made only at dispatch.
#[derive(Default)]
pub(crate) struct InspectorFields(Vec<InspectorField>);

/// Choice rows whose root stays fixed while a modal action adds an item.
/// The descriptor and the registered callback each keep an owner. Only
/// the callback appends, after returning from any nested file dialogs.
#[derive(Clone)]
pub(crate) struct InspectorChoices(Rc<RefCell<json::Owned>>);

pub(crate) fn named_choice(id: &CStr, label: &CStr) -> json::Owned {
    let mut row = json::Owned::empty_object();
    row.edit().set_text(c"label", label);
    row.edit().set_text(c"id", id);
    row
}

impl InspectorChoices {
    pub(crate) fn new(items: json::Owned) -> Self {
        Self(Rc::new(RefCell::new(items)))
    }

    pub(crate) fn include(&self, id: &CStr, label: &CStr) -> bool {
        let Ok(mut items) = self.0.try_borrow_mut() else {
            return false;
        };
        if !items.view().find_id(id).is_null() {
            return true;
        }
        items.edit().append_owned(named_choice(id, label))
    }

    /// Replace the temporary image choice without invalidating the
    /// inspector's list root or disturbing the order of existing items.
    pub(crate) fn replace_choice(&self, remove: Option<&CStr>, id: &CStr, label: &CStr) -> bool {
        let Ok(mut items) = self.0.try_borrow_mut() else {
            return false;
        };
        if items.view().kind() != ARRAY {
            return false;
        }
        if let Some(old) = remove {
            items.edit().retain_rows(|item| !item.is(c"id", old));
        }
        items.edit().append_owned(named_choice(id, label))
    }

    pub(crate) fn find<R>(&self, id: &CStr, read: impl FnOnce(PlanRef<'_>) -> R) -> Option<R> {
        let items = self.0.try_borrow().ok()?;
        Some(read(items.view().find_id(id)))
    }

    /// Keep the list root that the modal inspector knows. No old item
    /// view can be live during the swap.
    pub(crate) fn replace_entries(&self, items: json::Owned) -> bool {
        let Ok(mut rows) = self.0.try_borrow_mut() else {
            return false;
        };
        if items.view().kind() != ARRAY {
            return false;
        }
        let ok = rows.edit().replace_contents(items);
        ok
    }

    pub(crate) fn root(&self) -> *mut Json {
        self.0.borrow_mut().as_mut_ptr()
    }
}

pub(crate) struct InspectorField {
    page: Vec<u16>,
    key: CString,
    label: Vec<u16>,
    kind: i32,
    initial: f64,
    min: f64,
    max: f64,
    options: Option<CString>,
    choices: Option<InspectorChoices>,
}

impl InspectorField {
    pub(crate) fn range(&mut self, initial: f64, min: f64, max: f64) -> &mut Self {
        self.initial = initial;
        self.min = min;
        self.max = max;
        self
    }
    pub(crate) fn initial(&mut self, initial: f64) -> &mut Self {
        self.initial = initial;
        self
    }
    pub(crate) fn options(&mut self, text: &CStr) -> &mut Self {
        self.options = Some(text.to_owned());
        self
    }
    pub(crate) fn items(&mut self, items: json::Owned) -> &mut Self {
        self.choices = Some(InspectorChoices::new(items));
        self
    }
    pub(crate) fn shared_items(&mut self, items: &InspectorChoices) -> &mut Self {
        self.choices = Some(items.clone());
        self
    }
    fn descriptor(&mut self) -> Setting {
        Setting {
            page: self.page.as_mut_ptr(),
            path: self.key.as_ptr().cast_mut(),
            label: self.label.as_mut_ptr(),
            type_: self.kind,
            initial: self.initial,
            min: self.min,
            max: self.max,
            options: self
                .options
                .as_ref()
                .map_or(null_mut(), |s| s.as_ptr().cast_mut()),
            items: self
                .choices
                .as_ref()
                .map_or(null_mut(), InspectorChoices::root),
        }
    }
}

impl InspectorFields {
    pub(crate) fn retain(&mut self, mut keep: impl FnMut(&CStr) -> bool) {
        self.0.retain(|field| keep(&field.key));
    }

    pub(crate) fn paths(&self) -> impl Iterator<Item = &CStr> {
        self.0.iter().map(|field| field.key.as_c_str())
    }

    pub(crate) fn surface_slots(&mut self, choices: &InspectorChoices) -> Vec<CString> {
        self.0
            .iter_mut()
            .filter_map(|field| {
                let slot = finish_slot(field.kind, &field.key)?.to_owned();
                field.shared_items(choices);
                Some(slot)
            })
            .collect()
    }

    #[cfg(test)]
    pub(crate) fn entry(&self, index: usize) -> Option<(&CStr, &[u16], i32, i32)> {
        let field = self.0.get(index)?;
        let count = field
            .choices
            .as_ref()
            .map_or(0, |list| list.0.borrow().view().count());
        Some((&field.key, &field.label, field.kind, count))
    }

    pub(crate) fn add(
        &mut self,
        page: &[u16],
        key: &CStr,
        label: &[u16],
        kind: i32,
    ) -> &mut InspectorField {
        self.0.push(InspectorField {
            page: chooser_caption(page),
            key: key.to_owned(),
            label: chooser_caption(label),
            kind,
            initial: 0.,
            min: 0.,
            max: 0.,
            options: None,
            choices: None,
        });
        self.0.last_mut().unwrap()
    }

    /// # Safety
    /// Run on the editor thread. Use the inspector's supported field kinds
    /// and lend only a private draft inaccessible to other callbacks.
    pub(crate) unsafe fn edit(&mut self, title: &[u16], draft: &mut json::Owned) -> bool {
        unsafe { self.edit_using(title, draft, Inspector::default()) }
    }

    /// # Safety
    /// Same requirements as edit. The optional owner, defaults and callback
    /// context must remain valid until the modal dispatcher has returned.
    pub(crate) unsafe fn edit_using(
        &mut self,
        title: &[u16],
        draft: &mut json::Owned,
        options: Inspector,
    ) -> bool {
        unsafe { self.inspect_live(title, draft.as_mut_ptr(), options) }
    }

    /// # Safety
    /// A live editor target must stay allocated until the inspector returns.
    /// Prevent replacement or teardown while callbacks are active. Release
    /// all views before dispatch and lend the other options as in edit_using.
    pub(crate) unsafe fn inspect_live(
        &mut self,
        title: &[u16],
        target: *mut Json,
        options: Inspector,
    ) -> bool {
        // SAFETY: the target, descriptors and borrowed options live for
        // the entire synchronous visit or modal inspector.
        self.with_descriptor(title, target, options, |ui| unsafe { inspect_settings(ui) })
    }

    /// Assemble the native table only for the duration of a synchronous
    /// visitor. The Rust fields own every choice list and string.
    pub(crate) fn with_descriptor(
        &mut self,
        title: &[u16],
        target: *mut Json,
        options: Inspector,
        visit: impl FnOnce(&mut Inspector) -> bool,
    ) -> bool {
        let mut title = chooser_caption(title);
        let mut fields: Vec<_> = self.0.iter_mut().map(InspectorField::descriptor).collect();
        let Ok(count) = i32::try_from(fields.len()) else {
            return false;
        };
        let mut ui = Inspector {
            title: title.as_mut_ptr(),
            target,
            fields: fields.as_mut_ptr(),
            count,
            ..options
        };
        visit(&mut ui)
    }
}

#[cfg(test)]
#[test]
fn inspector_fields_own_copied_text_and_choices_through_growth() {
    let mut fields = InspectorFields::default();
    let mut label = [65; 16];
    let mut choices = json::Owned::empty_array();
    choices.edit().append_owned(json::Owned::text(c"first"));
    fields
        .add(&label, c"name", &label, CHOICE)
        .items(choices)
        .options(c"old");
    label.fill(0);
    for _ in 0..100 {
        fields.add(&label, c"active", &label, CHECK_BOX);
    }
    let field = &fields.0[0];
    assert_eq!(field.label.len(), 17);
    assert_eq!(&field.page[..16], &[65; 16]);
    assert_eq!(field.label.last(), Some(&0));
    assert_eq!(field.options.as_deref(), Some(c"old"));
    assert_eq!(
        field
            .choices
            .as_ref()
            .unwrap()
            .0
            .borrow()
            .view()
            .at(0)
            .as_text(),
        c"first"
    );
}

#[test]
fn shared_choices_pin_the_same_list_through_growth_and_ignore_duplicate_ids() {
    let choices = InspectorChoices::new(json::Owned::empty_array());
    let mut fields = InspectorFields::default();
    fields
        .add(
            wide_str!("Plans"),
            c"template",
            wide_str!("Template"),
            CHOICE,
        )
        .shared_items(&choices);
    let first = fields.0[0].descriptor().items;
    assert!(!first.is_null());
    for i in 0..40 {
        let id = CString::new(i.to_string()).unwrap();
        assert!(choices.include(&id, c"Existing"));
        assert!(choices.include(&id, c"Ignored"));
    }
    let held = choices.0.borrow();
    assert_eq!(held.view().count(), 40);
    assert_eq!(held.view().at(37).text(c"label"), c"Existing");
    assert!(!choices.include(c"reentrant", c"Busy"));
    std::mem::drop(held);
    std::mem::drop(choices);
    assert_eq!(first, fields.0[0].descriptor().items);
    assert_eq!(
        fields.0[0]
            .choices
            .as_ref()
            .unwrap()
            .0
            .borrow()
            .view()
            .count(),
        40
    );
}

#[test]
fn inspector_updates_use_the_latest_pending_value_and_own_the_result() {
    let initial = json::Owned::from_bytes(br#"{"a":{"x":2,"y":4},"label":"original"}"#).unwrap();
    let changes = json::Owned::from_bytes(br#"{"a.x":7,"label":"pending"}"#).unwrap();
    let mut draft = edited_draft(initial.view(), changes.view()).unwrap();
    assert_eq!(draft.view().point(c"a").x, 7.);
    assert_eq!(draft.view().point(c"a").y, 4.);
    assert!(changed_value(initial.view(), changes.view(), draft.view(), c"a.x").is_none());
    draft.edit().field(c"a").set_number(c"x", 7.00000001);
    assert!(changed_value(initial.view(), changes.view(), draft.view(), c"a.x").is_none());
    draft.edit().field(c"a").set_number(c"x", 2.);
    let value = changed_value(initial.view(), changes.view(), draft.view(), c"a.x").unwrap();
    draft.edit().unset(c"a");
    assert_eq!(value.view().scalar_number(), 2.);
    assert_eq!(initial.view().point(c"a").x, 2.);
    assert_eq!(draft.view().text(c"label"), c"pending");
}
