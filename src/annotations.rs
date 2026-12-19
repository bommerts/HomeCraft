use crate::*;
use std::{
    cell::Cell,
    ffi::{CStr, CString},
    rc::Rc,
};
const SHAPES: &std::ffi::CStr = c"circle=Circle|box=Box|bubble=Bubble|hexagon=Hexagon";
const ARROWS: &std::ffi::CStr = c"arrow=Filled arrow|open=Open arrow|tick=Tick|dot=Dot|none=None";
const ALIGNMENTS: &std::ffi::CStr = c"left=Left|center=Center|right=Right";
const MARKER_STYLES: &std::ffi::CStr = c"point=Point|boring=Boring|level=Level|target=Target";
const NORTH_STYLES: &std::ffi::CStr = c"classic=Classic|compass=Compass rose|simple=Simple";
const STYLE_KEYS: [&CStr; 3] = [c"bold", c"italic", c"underline"];
const ALIGN_KEYS: [&CStr; 3] = [c"left", c"center", c"right"];

struct InlineStyle {
    name: CString,
    id: CString,
    size: f64,
    flags: [bool; 3],
}

impl InlineStyle {
    fn read(style: PlanRef<'_>) -> Self {
        Self {
            name: style.text(c"name").to_owned(),
            id: style.id().to_owned(),
            size: style.number(c"size", 6.0),
            flags: STYLE_KEYS.map(|key| style.flag(key)),
        }
    }
}

struct NoteChange {
    text: CString,
    style: i32,
    align: i32,
    flags: [bool; 3],
}

/// No borrow of the caller's drawing crosses the modal loop. Commit the
/// accepted fields only after the window and its child controls have closed.
struct InlineEditor {
    note: json::Owned,
    styles: Vec<InlineStyle>,
    initial_style: Option<i32>,
    have_styles: bool,
    overlay: bool,
    field: &'static CStr,
    font: Cell<Option<DrawingObject>>,
    dirty_style: Cell<bool>,
    handling: Cell<bool>,
    change: Cell<Option<NoteChange>>,
}

impl InlineEditor {
    fn new(
        note: PlanRef<'_>,
        styles: PlanRef<'_>,
        initial_style: Option<i32>,
        overlay: bool,
    ) -> Option<Self> {
        let field: &'static CStr = match note.text(c"kind").to_bytes() {
            b"note-schedule" => c"title",
            b"cloud" => c"tag",
            _ => c"text",
        };
        Some(Self {
            note: note.duplicate()?,
            styles: styles.children().map(InlineStyle::read).collect(),
            initial_style,
            have_styles: !styles.is_null(),
            overlay,
            field,
            font: Cell::new(None),
            dirty_style: Cell::new(false),
            handling: Cell::new(false),
            change: Cell::new(None),
        })
    }

    fn style(&self, index: i32) -> Option<&InlineStyle> {
        self.styles.get(usize::try_from(index).ok()?)
    }

    fn commit(&self, mut note: PlanEdit<'_>) -> bool {
        let Some(change) = self.change.take() else {
            return false;
        };
        note.set_text(self.field, &change.text);
        if !note.view().is(c"kind", c"text") {
            return true;
        }
        let style = self.style(change.style);
        if let Some(style) = style.filter(|_| self.dirty_style.get()) {
            note.set_text(c"style", &style.id);
            note.set_number(c"size", style.size);
            note.unset(c"color");
            note.unset(c"fill");
        }
        if let Some(alignment) = ALIGN_KEYS.get(change.align as usize) {
            note.set_text(c"align", alignment);
        }
        let inherited = style.map_or([false; 3], |s| s.flags);
        for (i, key) in STYLE_KEYS.into_iter().enumerate() {
            if inherited[i] == change.flags[i] {
                note.unset(key);
            } else {
                note.set_flag(key, change.flags[i]);
            }
        }
        true
    }
}

unsafe extern "C" fn note_keys(
    h: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    subclass: u64,
    data: u64,
) -> i64 {
    data;
    if msg == 130u32 {
        RemoveWindowSubclass(h, note_keys, subclass);
    }
    if msg == 256u32 && (keydown(17) as i32) != 0 {
        if wp == 13u64 {
            SendMessageW(GetParent(h), 273u32, 1u64, 0i64);
            return 0i64;
        }
        let code: i32 = if wp == 66u64 {
            11
        } else {
            (if wp == 73u64 {
                12
            } else {
                (if wp == 85u64 { 13 } else { 0 })
            })
        };
        if code != 0 && IsWindowEnabled(GetDlgItem(GetParent(h), code)) != 0 {
            SendDlgItemMessageW(GetParent(h), code, 245u32, 0u64, 0i64);
            return 0i64;
        }
    }
    return DefSubclassProc(h, msg, wp, lp);
}

unsafe fn editor_font(h: *mut c_void, ed: &InlineEditor) {
    // SAFETY: the dialog controls remain on the editor thread.
    let (height, weight, italic, underline) = unsafe {
        (
            -MulDiv(11, GetDpiForWindow(h) as i32, 72),
            if IsDlgButtonChecked(h, 11) != 0 {
                700
            } else {
                400
            },
            IsDlgButtonChecked(h, 12) != 0,
            IsDlgButtonChecked(h, 13) != 0,
        )
    };
    let Some(font) = DrawingObject::ui_font(height, weight, italic, underline, 5) else {
        return;
    };
    let handle = font.raw();
    let old = ed.font.replace(Some(font));
    // SAFETY: keep both objects live until the control switches fonts.
    unsafe {
        SendDlgItemMessageW(h, 16, 48, handle as u64, 1);
    }
    std::mem::drop(old);
}

#[repr(C)]
#[derive(Copy, Clone)]
struct AnnotationsRecord45 {
    pub name: *mut i8,
    pub description: *mut i8,
}
const GLOBAL_MACROS: [AnnotationsRecord45; 11] = [
    AnnotationsRecord45 {
        name: c"date".as_ptr().cast_mut(),
        description: c"Date".as_ptr().cast_mut(),
    },
    AnnotationsRecord45 {
        name: c"date.short".as_ptr().cast_mut(),
        description: c"Short date".as_ptr().cast_mut(),
    },
    AnnotationsRecord45 {
        name: c"date.long".as_ptr().cast_mut(),
        description: c"Long date".as_ptr().cast_mut(),
    },
    AnnotationsRecord45 {
        name: c"time".as_ptr().cast_mut(),
        description: c"Time".as_ptr().cast_mut(),
    },
    AnnotationsRecord45 {
        name: c"file".as_ptr().cast_mut(),
        description: c"Plan file name".as_ptr().cast_mut(),
    },
    AnnotationsRecord45 {
        name: c"floor_name".as_ptr().cast_mut(),
        description: c"Floor name".as_ptr().cast_mut(),
    },
    AnnotationsRecord45 {
        name: c"degree".as_ptr().cast_mut(),
        description: c"Degree symbol".as_ptr().cast_mut(),
    },
    AnnotationsRecord45 {
        name: c"plus_minus".as_ptr().cast_mut(),
        description: c"Plus or minus symbol".as_ptr().cast_mut(),
    },
    AnnotationsRecord45 {
        name: c"diameter".as_ptr().cast_mut(),
        description: c"Diameter symbol".as_ptr().cast_mut(),
    },
    AnnotationsRecord45 {
        name: c"centerline".as_ptr().cast_mut(),
        description: c"Centerline symbol".as_ptr().cast_mut(),
    },
    AnnotationsRecord45 {
        name: c"squared".as_ptr().cast_mut(),
        description: c"Squared symbol".as_ptr().cast_mut(),
    },
];
unsafe fn insert_macro(
    h: *mut c_void,
    note: Option<PlanRef<'_>>,
    custom: *mut Json,
    skip: *mut i8,
) {
    let rows = node(ARRAY);
    let on_sheet = note.is_some_and(|o| {
        o.is(c"kind", c"text") && !o.field(c"fontSize").is_null() && o.field(c"levelId").is_null()
    });
    if on_sheet {
        let mut vars: [*mut i8; 15] = [
            c"page".as_ptr().cast_mut(),
            c"numpages".as_ptr().cast_mut(),
            c"sheet_name".as_ptr().cast_mut(),
            c"sheet_number".as_ptr().cast_mut(),
            c"scale".as_ptr().cast_mut(),
            c"project".as_ptr().cast_mut(),
            c"address".as_ptr().cast_mut(),
            c"client".as_ptr().cast_mut(),
            c"designer".as_ptr().cast_mut(),
            c"company".as_ptr().cast_mut(),
            c"phone".as_ptr().cast_mut(),
            c"date".as_ptr().cast_mut(),
            c"revision".as_ptr().cast_mut(),
            c"notes".as_ptr().cast_mut(),
            c"today".as_ptr().cast_mut(),
        ];
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[*mut i8; 15]>() / size_of::<*mut i8>()) as i32)) {
                {
                    let mut name: [i8; 64] = [0; 64];
                    snprintf(
                        &raw mut name as *mut i8,
                        size_of::<[i8; 64]>(),
                        c"%%%s%%".as_ptr().cast_mut(),
                        vars[i as usize],
                    );
                    list_row(
                        rows,
                        &raw mut name as *mut i8,
                        c"Filled in on each printed page".as_ptr().cast_mut(),
                    );
                }
                i += 1;
            }
        }
    }
    {
        let mut i: i32 = 0;
        'cycle2: while (!on_sheet
            && i < ((size_of::<[AnnotationsRecord45; 11]>() / size_of::<AnnotationsRecord45>())
                as i32)
                + count(custom))
        {
            {
                let key: *mut i8 = (if (i
                    < ((size_of::<[AnnotationsRecord45; 11]>() / size_of::<AnnotationsRecord45>())
                        as i32))
                {
                    GLOBAL_MACROS[i as usize].name
                } else {
                    text(
                        at(
                            custom,
                            (i - ((size_of::<[AnnotationsRecord45; 11]>()
                                / size_of::<AnnotationsRecord45>())
                                as i32)),
                        ),
                        c"name".as_ptr().cast_mut(),
                    )
                });
                if !skip.is_null() && strcmp(key, skip) == 0 {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                if !valid_macro(key) {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let mut token: [i8; 260] = [0; 260];
                snprintf(
                    &raw mut token as *mut i8,
                    size_of::<[i8; 260]>(),
                    c"%%%s%%".as_ptr().cast_mut(),
                    key,
                );
                let value: *mut i8 = expand_with_macros(
                    plan(),
                    if let Some(o) = note {
                        o.text(c"levelId").as_ptr().cast_mut()
                    } else {
                        level_id()
                    },
                    &raw mut token as *mut i8,
                    custom,
                );
                list_row(rows, &raw mut token as *mut i8, value);
                free(value as *mut c_void);
            }
            i += 1;
        }
    }
    let k: i32 = ChoicePrompt::read(
        wide_str!("Insert Text Macro"),
        PlanRef::from_raw(rows),
        0,
        wide_str!("Insert"),
    )
    .show(h);
    if k >= 0 {
        let mut token: [u16; 260] = [0; 260];
        write_wide(&mut token, PlanRef::from_raw(at(rows, k)).text(c"label"));
        SendDlgItemMessageW(h, 16, 194u32, 1u64, (&raw mut token as *mut u16) as i64);
    }
    drop(rows);
    SetFocus(GetDlgItem(h, 16));
}

unsafe fn overlay_position(h: *mut c_void, at: V) {
    let p = screen(at);
    let mut origin: tagPOINT = tagPOINT {
        x: clamp(p.x, -1000000.0f64, 1000000.0f64) as i32,
        y: clamp(p.y, -1000000.0f64, 1000000.0f64) as i32,
    };
    ClientToScreen(app().canvas.get(), &raw mut origin);
    let mut rect: tagRECT = tagRECT::default();
    let mut edit: tagRECT = tagRECT::default();
    GetWindowRect(h, &raw mut rect);
    GetWindowRect(GetDlgItem(h, 16), &raw mut edit);
    let mut m: tagMONITORINFO = tagMONITORINFO {
        cbSize: (size_of::<tagMONITORINFO>() as u32),
        ..Default::default()
    };
    if GetMonitorInfoW(MonitorFromPoint(origin, 2u32), &raw mut m) != 0 {
        let x: i32 = clamp(
            ((origin.x - edit.left) + rect.left) as f64,
            m.rcWork.left as f64,
            (m.rcWork.right - (rect.right - rect.left)) as f64,
        ) as i32;
        let y: i32 = clamp(
            ((origin.y - edit.top) + rect.top) as f64,
            m.rcWork.top as f64,
            (m.rcWork.bottom - (rect.bottom - rect.top)) as f64,
        ) as i32;
        SetWindowPos(h, null_mut::<c_void>(), x, y, 0, 0, (1 | 4) as u32);
    }
}

fn multiline_text(text: &CStr, limit: usize) -> Option<Vec<u16>> {
    let mut units = Vec::new();
    let mut prev = 0;
    for (i, unit) in text.to_str().ok()?.encode_utf16().enumerate() {
        if i >= limit {
            return None;
        }
        if unit == 10 && prev != 13 {
            units.push(13);
        }
        units.push(unit);
        prev = unit;
    }
    units.push(0);
    Some(units)
}

unsafe fn write_multiline(input: *mut c_void, src: *const i8, limit: i32) -> bool {
    if src.is_null() {
        return false;
    }
    // SAFETY: the native caller supplies terminated text. Copy it before
    // SetWindowTextW, which can enter the window procedure synchronously.
    let Some(mut text) = multiline_text(unsafe { CStr::from_ptr(src) }, limit.max(0) as usize)
    else {
        return false;
    };
    SetWindowTextW(input, text.as_mut_ptr()) != 0
}

#[derive(Debug, PartialEq)]
enum NoteError {
    Empty,
    SectionLimit,
    Invalid,
}

fn note_value(text: &[u16], kind: &CStr) -> Result<CString, NoteError> {
    if text.len() > 2 * NOTE_MAX_TEXT as usize {
        return Err(NoteError::Invalid);
    }
    let mut plain = Vec::with_capacity(text.len());
    let mut any = false;
    for (i, &unit) in text.iter().enumerate() {
        if unit == 13 && text.get(i + 1) == Some(&10) {
            continue;
        }
        any |= iswctype(unit, 8) == 0;
        plain.push(unit);
    }
    if !any && matches!(kind.to_bytes(), b"text" | b"note" | b"section-text") {
        return Err(NoteError::Empty);
    }
    let value = String::from_utf16(&plain).map_err(|_| NoteError::Invalid)?;
    if kind == c"section-text" && value.len() > 4096 {
        return Err(NoteError::SectionLimit);
    }
    if plain.len() > NOTE_MAX_TEXT as usize {
        return Err(NoteError::Invalid);
    }
    CString::new(value).map_err(|_| NoteError::Invalid)
}

unsafe fn read_note_value(h: *mut c_void, kind: &CStr) -> Option<CString> {
    let n = GetWindowTextLengthW(GetDlgItem(h, 16));
    let result = if (0..=2 * NOTE_MAX_TEXT).contains(&n) {
        let mut buf = vec![0u16; n as usize + 1];
        let used = GetDlgItemTextW(h, 16, buf.as_mut_ptr(), n + 1) as usize;
        if used == n as usize {
            note_value(&buf[..used], kind)
        } else {
            Err(NoteError::Invalid)
        }
    } else {
        Err(NoteError::Invalid)
    };
    let error = match result {
        Ok(value) => return Some(value),
        Err(NoteError::Empty) => wide_ptr!("Enter some text or choose Cancel."),
        Err(NoteError::SectionLimit) => wide_ptr!("Section text is limited to 4,096 UTF-8 bytes."),
        Err(NoteError::Invalid) => wide_ptr!("Text is too long or contains an invalid character."),
    };
    SetDlgItemTextW(h, 17, error);
    None
}

unsafe fn initialize_note(window: DialogWindow<'_>, ed: &InlineEditor) -> i64 {
    let h = window.handle;
    let note = ed.note.view();
    let kind = note.text(c"kind");
    let text = kind == c"text";
    if !text {
        SetWindowTextW(h, wide_ptr!("Edit Annotation"));
    }
    if kind == c"section-text" {
        SetWindowTextW(h, wide_ptr!("Text in Section"));
        EnableWindow(GetDlgItem(h, 15), 0);
    }
    for i in 10..=14 {
        EnableWindow(
            GetDlgItem(h, i),
            i32::from(text && (i != 10 || ed.have_styles)),
        );
    }
    for (i, style) in ed.styles.iter().enumerate() {
        if !window.is_live() {
            return 0;
        }
        let mut label = [0u16; 256];
        write_wide(&mut label, &style.name);
        SendDlgItemMessageW(h, 10, 323, 0, label.as_ptr() as i64);
        if ed.initial_style == Some(i as i32) {
            SendDlgItemMessageW(h, 10, 334, i as u64, 0);
        }
    }
    let inherited = ed
        .initial_style
        .and_then(|i| ed.style(i))
        .map_or([false; 3], |s| s.flags);
    for (i, label) in [wide_ptr!("Left"), wide_ptr!("Center"), wide_ptr!("Right")]
        .into_iter()
        .enumerate()
    {
        if !window.is_live() {
            return 0;
        }
        SendDlgItemMessageW(h, 14, 323, 0, label as i64);
        if i == 0 || note.is(c"align", ALIGN_KEYS[i]) {
            SendDlgItemMessageW(h, 14, 334, i as u64, 0);
        }
        let checked = note.option(STYLE_KEYS[i], inherited[i]);
        CheckDlgButton(h, 11 + i as i32, u32::from(checked));
    }
    let input = GetDlgItem(h, 16);
    let value = note.text(ed.field);
    if !write_multiline(input, value.as_ptr(), NOTE_MAX_TEXT) {
        EndDialog(h, -2);
        return 1;
    }
    if !window.is_live() {
        return 0;
    }
    SendMessageW(input, 197, (NOTE_MAX_TEXT * 2) as u64, 0);
    SetWindowSubclass(input, note_keys, 1, 0);
    editor_font(h, ed);
    if ed.overlay && !app().canvas.get().is_null() && window.is_live() {
        overlay_position(h, note.point(c"at"));
    }
    if window.is_live() {
        SetFocus(input);
        SendMessageW(input, 177, 0, -1);
    }
    0
}

unsafe fn inline_command(window: DialogWindow<'_>, ed: &InlineEditor, wp: u64) -> i64 {
    let h = window.handle;
    match wp & 0xffff {
        2 => {
            EndDialog(h, 0);
        }
        1 => {
            let Some(text) = read_note_value(h, ed.note.view().text(c"kind")) else {
                return 1;
            };
            let style = SendDlgItemMessageW(h, 10, 327, 0, 0) as i32;
            let align = SendDlgItemMessageW(h, 14, 327, 0, 0) as i32;
            let flags = [11, 12, 13].map(|id| IsDlgButtonChecked(h, id) != 0);
            if window.is_live() {
                ed.change.set(Some(NoteChange {
                    text,
                    style,
                    align,
                    flags,
                }));
                EndDialog(h, 1);
            }
        }
        15 => insert_macro(
            h,
            Some(ed.note.view()),
            get(settings(plan()), c"textMacros".as_ptr().cast_mut()),
            null_mut(),
        ),
        10 if (wp >> 16) & 0xffff == 1 => {
            let index = SendDlgItemMessageW(h, 10, 327, 0, 0) as i32;
            let flags = ed.style(index).map_or([false; 3], |s| s.flags);
            for (i, checked) in flags.into_iter().enumerate() {
                CheckDlgButton(h, 11 + i as i32, u32::from(checked));
            }
            ed.dirty_style.set(true);
            if window.is_live() {
                editor_font(h, ed);
            }
        }
        11..=13 => {
            editor_font(h, ed);
            if window.is_live() {
                SetFocus(GetDlgItem(h, 16));
            }
        }
        _ => return 0,
    }
    1
}

/// # Safety
/// The owner must be a valid window or null. The host must keep the note
/// live and exclusively available for commit until the modal call returns.
#[no_mangle]
pub unsafe extern "C" fn edit_note_text(owner: *mut c_void, o: *mut Json, in_place: bool) -> bool {
    if !on_editor_thread() || o.is_null() {
        return false;
    }
    let note = PlanRef::from_raw(o);
    let lib = PlanRef::from_raw(app().lib.get().data);
    let drawing = PlanRef::from_raw(plan());
    let styles = if !note.field(c"fontSize").is_null() && note.field(c"levelId").is_null() {
        PlanRef::empty()
    } else {
        text_styles(lib, drawing)
    };
    let initial = styles.child_index(text_style(lib, drawing, note).as_ptr().cast_mut());
    let Some(editor) = InlineEditor::new(note, styles, initial, in_place) else {
        return false;
    };
    let editor = Rc::new(editor);
    let ed = editor.clone();
    let owner = if owner.is_null() {
        app().main.get()
    } else {
        owner
    };
    let _busy = EditorGuard::enter();
    // SAFETY: the registration supplies the live note dialog to the callback.
    // Reentrant notifications cannot start a second commit or replace a font
    // still being installed by an outer message.
    let result = run_dialog(owner, 208, move |window, msg, wp, _| {
        if !matches!(msg, 272 | 273) || !window.is_live() || ed.handling.replace(true) {
            return 0;
        }
        let result = if msg == 272 {
            initialize_note(window, &ed)
        } else {
            inline_command(window, &ed, wp)
        };
        ed.handling.set(false);
        result
    });
    if result == -2 {
        notice(wide_ptr!(
            "This text exceeds the editor limit of 32,767 characters."
        ));
    }
    // SAFETY: the host has retained this note and the modal event loop has ended.
    result == 1 && editor.commit(unsafe { PlanEdit::from_raw(o) })
}

#[no_mangle]
pub unsafe extern "C" fn note_inline(o: *mut Json) -> bool {
    if o.is_null()
        || !(strcmp(entity_group(plan(), o), c"annotations".as_ptr().cast_mut()) == 0)
        || (is(o, c"kind".as_ptr().cast_mut(), c"north".as_ptr().cast_mut()) as i32) != 0
        || (is(o, c"kind".as_ptr().cast_mut(), c"arrow".as_ptr().cast_mut()) as i32) != 0
    {
        return false;
    }
    if edit_note_text(null_mut::<c_void>(), o, true) {
        changed(true);
    }
    return true;
}

unsafe fn edit_fields(o: *mut Json) -> bool {
    let draft: *mut Json = copy(o);
    let style = text_style(
        PlanRef::from_raw(app().lib.get().data),
        PlanRef::from_raw(plan()),
        PlanRef::from_raw(o),
    );
    let text0: bool = is(o, c"kind".as_ptr().cast_mut(), c"text".as_ptr().cast_mut());
    let north: bool = is(o, c"kind".as_ptr().cast_mut(), c"north".as_ptr().cast_mut());
    let mark: bool = is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"marker".as_ptr().cast_mut(),
    );
    let flag0: bool = is(o, c"kind".as_ptr().cast_mut(), c"note".as_ptr().cast_mut());
    let schedule: bool = is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"note-schedule".as_ptr().cast_mut(),
    );
    let callout: bool = is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"callout".as_ptr().cast_mut(),
    );
    let cloud: bool = is(o, c"kind".as_ptr().cast_mut(), c"cloud".as_ptr().cast_mut());
    let arrow: bool = is(o, c"kind".as_ptr().cast_mut(), c"arrow".as_ptr().cast_mut());
    let label: bool = is(o, c"kind".as_ptr().cast_mut(), c"label".as_ptr().cast_mut());
    if !text0 && !north && !mark && !flag0 && !schedule && !callout && !cloud && !arrow && !label {
        drop(draft);
        return false;
    }
    let types: *mut Json = node(ARRAY);
    let pages: *mut Json = node(ARRAY);
    if schedule {
        list_row(
            types,
            c"All note types".as_ptr().cast_mut(),
            null_mut::<i8>(),
        );
    }
    let t: *mut Json = note_types(plan());
    {
        let mut i: i32 = 0;
        while i < count(t) {
            push(types, copy(at(t, i)));
            i += 1;
        }
    }
    list_row(
        pages,
        c"No linked sheet".as_ptr().cast_mut(),
        null_mut::<i8>(),
    );
    let sheets: *mut Json = property(plan(), c"layout.sheets".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(sheets) {
            {
                let mut name: [i8; 200] = [0; 200];
                snprintf(
                    &raw mut name as *mut i8,
                    size_of::<[i8; 200]>(),
                    c"%d  %s".as_ptr().cast_mut(),
                    i + 1,
                    text(at(sheets, i), c"name".as_ptr().cast_mut()),
                );
                setstr(
                    list_row(pages, &raw mut name as *mut i8, null_mut::<i8>()),
                    c"id".as_ptr().cast_mut(),
                    id(at(sheets, i)),
                );
            }
            i += 1;
        }
    }
    let mut f: [Setting; 40] = [Setting::default(); 40];
    let mut n: i32 = 0;
    if !north && !arrow {
        let key: *mut i8 = if (cloud as i32) != 0 {
            c"tag".as_ptr().cast_mut()
        } else {
            (if (schedule as i32) != 0 {
                c"title".as_ptr().cast_mut()
            } else {
                c"text".as_ptr().cast_mut()
            })
        };
        let body: *mut i8 = text(o, key);
        if strlen(body) < 1024usize && strchr(body, 10).is_null() && strchr(body, 13).is_null() {
            f[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: wide_ptr!("General"),
                path: key,
                label: if (cloud as i32) != 0 {
                    wide_ptr!("Revision tag")
                } else {
                    (if (schedule as i32) != 0 {
                        wide_ptr!("Title")
                    } else {
                        (if (callout as i32) != 0 || (mark as i32) != 0 {
                            wide_ptr!("Upper text")
                        } else {
                            wide_ptr!("Text")
                        })
                    })
                },
                type_: LABEL,
                ..Default::default()
            };
        }
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("General"),
            path: c"_editBody".as_ptr().cast_mut(),
            label: wide_ptr!("Open text editor after OK"),
            type_: CHECK_BOX,
            ..Default::default()
        };
    }
    if !cloud {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("General"),
            path: c"size".as_ptr().cast_mut(),
            label: if (arrow as i32) != 0 {
                wide_ptr!("Arrow size")
            } else {
                (if (north as i32) != 0 || (mark as i32) != 0 {
                    wide_ptr!("Symbol size")
                } else {
                    wide_ptr!("Text height")
                })
            },
            type_: POSITIVE,
            initial: 6.0f64,
            min: 0.1f64,
            max: 1200.0f64,
            ..Default::default()
        };
    }
    if !get(o, c"at".as_ptr().cast_mut()).is_null() {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("General"),
            path: c"at.x".as_ptr().cast_mut(),
            label: wide_ptr!("Position X"),
            type_: DISTANCE,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("General"),
            path: c"at.y".as_ptr().cast_mut(),
            label: wide_ptr!("Position Y"),
            type_: DISTANCE,
            ..Default::default()
        };
    }
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("General"),
        path: c"color".as_ptr().cast_mut(),
        label: wide_ptr!("Color"),
        type_: HEX_COLOR,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: if (text0 as i32) != 0 && !style.text(c"color").is_empty() {
            style.text(c"color").as_ptr().cast_mut()
        } else {
            c"#22211e".as_ptr().cast_mut()
        },
        ..Default::default()
    };
    f[{
        let old = n;
        n += 1;
        old
    } as usize] = Setting {
        page: wide_ptr!("General"),
        path: c"layer".as_ptr().cast_mut(),
        label: wide_ptr!("Layer"),
        type_: LABEL,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: note_layer(o),
        ..Default::default()
    };
    if text0 {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("General"),
            path: c"angle".as_ptr().cast_mut(),
            label: wide_ptr!("Angle (degrees)"),
            type_: DEGREES,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Formatting"),
            path: c"style".as_ptr().cast_mut(),
            label: wide_ptr!("Text style"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: note_styles(plan()),
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Formatting"),
            path: c"align".as_ptr().cast_mut(),
            label: wide_ptr!("Alignment"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: ALIGNMENTS.as_ptr().cast_mut(),
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Formatting"),
            path: c"bold".as_ptr().cast_mut(),
            label: wide_ptr!("Bold"),
            type_: CHECK_BOX,
            initial: style.flag(c"bold") as i32 as f64,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Formatting"),
            path: c"italic".as_ptr().cast_mut(),
            label: wide_ptr!("Italic"),
            type_: CHECK_BOX,
            initial: style.flag(c"italic") as i32 as f64,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Formatting"),
            path: c"underline".as_ptr().cast_mut(),
            label: wide_ptr!("Underline"),
            type_: CHECK_BOX,
            initial: style.flag(c"underline") as i32 as f64,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Formatting"),
            path: c"fill".as_ptr().cast_mut(),
            label: wide_ptr!("Background color"),
            type_: HEX_COLOR,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: style.text(c"fill").as_ptr().cast_mut(),
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Formatting"),
            path: c"border".as_ptr().cast_mut(),
            label: wide_ptr!("Border"),
            type_: CHECK_BOX,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Formatting"),
            path: c"rich".as_ptr().cast_mut(),
            label: wide_ptr!("Wrap in a box"),
            type_: CHECK_BOX,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Formatting"),
            path: c"width".as_ptr().cast_mut(),
            label: wide_ptr!("Box width"),
            type_: POSITIVE,
            initial: 96.0f64,
            min: 1.0f64,
            max: 12000.0f64,
            ..Default::default()
        };
        let leaders: *mut Json = get(o, c"leaders".as_ptr().cast_mut());
        if count(leaders) != 0 {
            setstr(
                draft,
                c"_head".as_ptr().cast_mut(),
                text(at(leaders, 0), c"head".as_ptr().cast_mut()),
            );
            setbool(
                draft,
                c"_curved".as_ptr().cast_mut(),
                flag(at(leaders, 0), c"curved".as_ptr().cast_mut()),
            );
            f[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: wide_ptr!("Leaders"),
                path: c"_head".as_ptr().cast_mut(),
                label: wide_ptr!("Arrowhead"),
                type_: CHOICE,
                initial: 0.0f64,
                min: 0.0f64,
                max: 0.0f64,
                options: ARROWS.as_ptr().cast_mut(),
                ..Default::default()
            };
            f[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: wide_ptr!("Leaders"),
                path: c"_curved".as_ptr().cast_mut(),
                label: wide_ptr!("Curved leaders"),
                type_: CHECK_BOX,
                ..Default::default()
            };
        }
    }
    if north {
        setnum(
            draft,
            c"_north".as_ptr().cast_mut(),
            num(settings(plan()), c"northAngle".as_ptr().cast_mut()),
        );
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("North"),
            path: c"_north".as_ptr().cast_mut(),
            label: wide_ptr!("Clockwise from up (degrees)"),
            type_: REAL_VALUE,
            initial: 0.0f64,
            min: -360i32 as f64,
            max: 360.0f64,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("North"),
            path: c"style".as_ptr().cast_mut(),
            label: wide_ptr!("Style"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: NORTH_STYLES.as_ptr().cast_mut(),
            ..Default::default()
        };
    }
    if (callout as i32) != 0 || (mark as i32) != 0 {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Symbol"),
            path: c"lower".as_ptr().cast_mut(),
            label: wide_ptr!("Lower text"),
            type_: LABEL,
            ..Default::default()
        };
    }
    if mark {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Symbol"),
            path: c"style".as_ptr().cast_mut(),
            label: wide_ptr!("Symbol"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: MARKER_STYLES.as_ptr().cast_mut(),
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Symbol"),
            path: c"length".as_ptr().cast_mut(),
            label: wide_ptr!("Level line length"),
            type_: POSITIVE,
            initial: 48.0f64,
            min: 0.1f64,
            max: 12000.0f64,
            ..Default::default()
        };
    }
    if callout {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Symbol"),
            path: c"shape".as_ptr().cast_mut(),
            label: wide_ptr!("Shape"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: SHAPES.as_ptr().cast_mut(),
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Symbol"),
            path: c"bold".as_ptr().cast_mut(),
            label: wide_ptr!("Bold"),
            type_: CHECK_BOX,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Symbol"),
            path: c"_showHat".as_ptr().cast_mut(),
            label: wide_ptr!("Show direction pointer"),
            type_: CHECK_BOX,
            initial: (((get(o, c"hat".as_ptr().cast_mut()) != (null_mut::<c_void>() as *mut Json))
                as i32) as f64),
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Symbol"),
            path: c"hat".as_ptr().cast_mut(),
            label: wide_ptr!("Pointer angle (degrees)"),
            type_: DEGREES,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Symbol"),
            path: c"linkPage".as_ptr().cast_mut(),
            label: wide_ptr!("Link lower text to sheet"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: pages,
        };
    }
    if (callout as i32) != 0 || (label as i32) != 0 || (flag0 as i32) != 0 {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Leader"),
            path: c"tip.x".as_ptr().cast_mut(),
            label: wide_ptr!("Tip X"),
            type_: DISTANCE,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Leader"),
            path: c"tip.y".as_ptr().cast_mut(),
            label: wide_ptr!("Tip Y"),
            type_: DISTANCE,
            ..Default::default()
        };
        if !flag0 {
            f[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: wide_ptr!("Leader"),
                path: c"arrow".as_ptr().cast_mut(),
                label: wide_ptr!("Arrowhead"),
                type_: CHOICE,
                initial: 0.0f64,
                min: 0.0f64,
                max: 0.0f64,
                options: ARROWS.as_ptr().cast_mut(),
                ..Default::default()
            };
        }
    }
    if (flag0 as i32) != 0 || (schedule as i32) != 0 {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Notes"),
            path: c"type".as_ptr().cast_mut(),
            label: wide_ptr!("Note type"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: types,
        };
    }
    if flag0 {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Notes"),
            path: c"num".as_ptr().cast_mut(),
            label: wide_ptr!("Number (0 for automatic)"),
            type_: INTEGER,
            initial: 0.0f64,
            min: 0.0f64,
            max: 999999.0f64,
            ..Default::default()
        };
    }
    if schedule {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Notes"),
            path: c"allFloors".as_ptr().cast_mut(),
            label: wide_ptr!("Include all floors"),
            type_: CHECK_BOX,
            ..Default::default()
        };
    }
    if (cloud as i32) != 0 || (arrow as i32) != 0 {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("General"),
            path: c"weight".as_ptr().cast_mut(),
            label: wide_ptr!("Line weight"),
            type_: REAL_VALUE,
            initial: 1.0f64,
            min: 0.1f64,
            max: 24.0f64,
            ..Default::default()
        };
    }
    if cloud {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("General"),
            path: c"arc".as_ptr().cast_mut(),
            label: wide_ptr!("Scallop length"),
            type_: POSITIVE,
            initial: 15.0f64,
            min: 0.1f64,
            max: 1200.0f64,
            ..Default::default()
        };
    }
    if arrow {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("General"),
            path: c"head".as_ptr().cast_mut(),
            label: wide_ptr!("Head"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: ARROWS.as_ptr().cast_mut(),
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("General"),
            path: c"tail".as_ptr().cast_mut(),
            label: wide_ptr!("Tail"),
            type_: CHOICE,
            initial: 4.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: ARROWS.as_ptr().cast_mut(),
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("General"),
            path: c"curved".as_ptr().cast_mut(),
            label: wide_ptr!("Curved path"),
            type_: CHECK_BOX,
            ..Default::default()
        };
    }
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Annotation Specification"),
        target: draft,
        fields: &raw mut f as *mut Setting,
        count: n,
        ..Default::default()
    };
    let mut ok: bool = inspect_settings(&raw mut ui);
    if (ok as i32) != 0
        && ((flag(draft, c"_editBody".as_ptr().cast_mut()) as i32) != 0
            || (((flag0 as i32) != 0 || (text0 as i32) != 0 || (callout as i32) != 0)
                && (*text(draft, c"text".as_ptr().cast_mut())) == 0))
    {
        ok = edit_note_text(null_mut::<c_void>(), draft, true);
    }
    if ok {
        if north {
            setnum(
                settings(plan()),
                c"northAngle".as_ptr().cast_mut(),
                fmod(
                    360.0f64 + num(draft, c"_north".as_ptr().cast_mut()),
                    360.0f64,
                ),
            );
        }
        if callout {
            if !option(
                draft,
                c"_showHat".as_ptr().cast_mut(),
                (get(o, c"hat".as_ptr().cast_mut()) != (null_mut::<c_void>() as *mut Json)),
            ) {
                unset(o, c"hat".as_ptr().cast_mut());
                unset(draft, c"hat".as_ptr().cast_mut());
            } else if get(draft, c"hat".as_ptr().cast_mut()).is_null() {
                setnum(draft, c"hat".as_ptr().cast_mut(), 0.0f64);
            }
        }
        if text0 {
            if (flag(draft, c"rich".as_ptr().cast_mut()) as i32) != 0
                && get(draft, c"width".as_ptr().cast_mut()).is_null()
            {
                setnum(draft, c"width".as_ptr().cast_mut(), 96.0f64);
            }
            if !is(
                o,
                c"style".as_ptr().cast_mut(),
                text(draft, c"style".as_ptr().cast_mut()),
            ) && num(o, c"size".as_ptr().cast_mut()) == num(draft, c"size".as_ptr().cast_mut())
            {
                setnum(
                    draft,
                    c"size".as_ptr().cast_mut(),
                    text_style(
                        PlanRef::from_raw(app().lib.get().data),
                        PlanRef::from_raw(plan()),
                        PlanRef::from_raw(draft),
                    )
                    .number(c"size", 6.),
                );
            }
            let leaders: *mut Json = get(draft, c"leaders".as_ptr().cast_mut());
            {
                let mut i: i32 = 0;
                while i < count(leaders) {
                    {
                        setstr(
                            at(leaders, i),
                            c"head".as_ptr().cast_mut(),
                            text(draft, c"_head".as_ptr().cast_mut()),
                        );
                        setbool(
                            at(leaders, i),
                            c"curved".as_ptr().cast_mut(),
                            flag(draft, c"_curved".as_ptr().cast_mut()),
                        );
                    }
                    i += 1;
                }
            }
        }
        let mut temp: [*mut i8; 5] = [
            c"_editBody".as_ptr().cast_mut(),
            c"_showHat".as_ptr().cast_mut(),
            c"_north".as_ptr().cast_mut(),
            c"_head".as_ptr().cast_mut(),
            c"_curved".as_ptr().cast_mut(),
        ];
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32)) {
                unset(draft, temp[i as usize]);
                i += 1;
            }
        }
        merge_fields(o, draft);
    }
    drop(types);
    drop(pages);
    drop(draft);
    return ok;
}

#[no_mangle]
pub unsafe extern "C" fn note_spec(o: *mut Json) -> bool {
    if o.is_null() || !(strcmp(entity_group(plan(), o), c"annotations".as_ptr().cast_mut()) == 0) {
        return false;
    }
    if edit_fields(o) {
        changed(true);
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn annotation_default_page(page: *mut u16) {
    let cfg: *mut Json = get(settings(plan()), c"textDefaults".as_ptr().cast_mut());
    let draft: *mut Json = if !cfg.is_null() {
        copy(cfg)
    } else {
        node(OBJECT)
    };
    let mut f: [Setting; 9] = [
        Setting {
            page: wide_ptr!("Text"),
            path: c"style".as_ptr().cast_mut(),
            label: wide_ptr!("Style"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: note_styles(plan()),
        },
        Setting {
            page: wide_ptr!("Text"),
            path: c"align".as_ptr().cast_mut(),
            label: wide_ptr!("Alignment"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: ALIGNMENTS.as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Text"),
            path: c"richWidth".as_ptr().cast_mut(),
            label: wide_ptr!("Rich text width"),
            type_: POSITIVE,
            initial: 96.0f64,
            min: 6.0f64,
            max: 2400.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Symbols"),
            path: c"arrow".as_ptr().cast_mut(),
            label: wide_ptr!("Arrowhead"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: ARROWS.as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Symbols"),
            path: c"calloutShape".as_ptr().cast_mut(),
            label: wide_ptr!("Callout shape"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: SHAPES.as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Symbols"),
            path: c"markerStyle".as_ptr().cast_mut(),
            label: wide_ptr!("Marker style"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: MARKER_STYLES.as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Symbols"),
            path: c"northStyle".as_ptr().cast_mut(),
            label: wide_ptr!("North pointer"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: NORTH_STYLES.as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Symbols"),
            path: c"northSize".as_ptr().cast_mut(),
            label: wide_ptr!("North pointer size"),
            type_: POSITIVE,
            initial: 48.0f64,
            min: 6.0f64,
            max: 600.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Symbols"),
            path: c"cloudArc".as_ptr().cast_mut(),
            label: wide_ptr!("Revision cloud scallop length"),
            type_: POSITIVE,
            initial: 15.0f64,
            min: 0.1f64,
            max: 1200.0f64,
            ..Default::default()
        },
    ];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Text and Annotation Defaults"),
        target: draft,
        fields: &raw mut f as *mut Setting,
        count: ((size_of::<[Setting; 9]>() / size_of::<Setting>()) as i32),
        owner: null_mut::<c_void>(),
        initial_page: page,
        ..Default::default()
    };
    if inspect_settings(&raw mut ui) {
        setnum(
            draft,
            c"size".as_ptr().cast_mut(),
            number(
                find_id(
                    note_styles(plan()),
                    text(draft, c"style".as_ptr().cast_mut()),
                ),
                c"size".as_ptr().cast_mut(),
                6.0f64,
            ),
        );
        put(
            settings(plan()),
            c"textDefaults".as_ptr().cast_mut(),
            copy(draft),
        );
        changed(true);
    }
    drop(draft);
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct MacroManager {
    pub macros: *mut Json,
    pub annotations: *mut Json,
    pub dirty: bool,
    pub global: bool,
    pub loading: bool,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct MacroEdit {
    pub manager: *mut MacroManager,
    pub draft: *mut Json,
    pub index: i32,
    pub duplicate: bool,
}
unsafe fn known_name(list: *mut Json, skip: i32, name: *mut i8) -> bool {
    {
        let mut k: i32 = 0;
        while (k
            < ((size_of::<[AnnotationsRecord45; 11]>() / size_of::<AnnotationsRecord45>()) as i32))
        {
            if strcmp(name, GLOBAL_MACROS[k as usize].name) == 0 {
                return true;
            }
            k += 1;
        }
    }
    {
        let mut j: i32 = 0;
        while j < count(list) {
            if j != skip && (is(at(list, j), c"name".as_ptr().cast_mut(), name) as i32) != 0 {
                return true;
            }
            j += 1;
        }
    }
    return false;
}

unsafe extern "C" fn macro_edit(h: *mut c_void, msg: u32, wp: u64, lp: i64) -> i64 {
    let mut e: *mut MacroEdit = (GetWindowLongPtrW(
        h,
        ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
    ) as *mut MacroEdit);
    if msg == 272u32 {
        e = lp as *mut MacroEdit;
        SetWindowLongPtrW(
            h,
            ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
            lp,
        );
        SetWindowTextW(
            h,
            if (*e).index >= 0 {
                wide_ptr!("Edit Text Macro")
            } else {
                (if ((*e).duplicate as i32) != 0 {
                    wide_ptr!("Copy Text Macro")
                } else {
                    wide_ptr!("New Text Macro")
                })
            },
        );
        let mut name: [u16; 256] = [0; 256];
        write_wide(&mut name, PlanRef::from_raw((*e).draft).text(c"name"));
        SendDlgItemMessageW(h, 10, 197u32, 256u64, 0i64);
        SetDlgItemTextW(h, 10, &raw mut name as *mut u16);
        SendDlgItemMessageW(h, 16, 197u32, (NOTE_MAX_TEXT * 2) as u64, 0i64);
        if !write_multiline(
            GetDlgItem(h, 16),
            text((*e).draft, c"value".as_ptr().cast_mut()),
            NOTE_MAX_TEXT,
        ) {
            EndDialog(h, -2i32 as i64);
            return 1i64;
        }
        SetDlgItemTextW(h, 17, wide_ptr!("Use %name% in plan text and other macros. Renaming a macro updates its uses throughout the plan."));
        return 1i64;
    }
    if e.is_null() || msg != 273u32 {
        return 0i64;
    }
    let list: *mut Json = (*(*e).manager).macros;
    'cases1: {
        match ((wp & 65535u64) as u16) as i32 {
            2 => {
                EndDialog(h, 2i64);
                return 1i64;
            }
            15 => {
                insert_macro(
                    h,
                    None,
                    list,
                    if (*e).index >= 0 {
                        text(at(list, (*e).index), c"name".as_ptr().cast_mut())
                    } else {
                        null_mut::<i8>()
                    },
                );
                return 1i64;
            }
            1 => {
                let mut name: [u16; 257] = [0; 257];
                GetDlgItemTextW(
                    h,
                    10,
                    &raw mut name as *mut u16,
                    ((size_of::<[u16; 257]>() / size_of::<u16>()) as i32),
                );
                let mut from: *mut u16 = &raw mut name as *mut u16;
                while iswctype(*from, 8u16) != 0 {
                    from = from.add(1);
                }
                let mut n: usize = wcslen(from);
                while n != 0 && iswctype(*from.offset((n - 1usize) as isize), 8u16) != 0 {
                    (*from.offset({
                        n -= 1;
                        n
                    } as isize)) = 0u16;
                }
                let mut key: [i8; 256] = [0; 256];
                let mut error: *mut u16 = null_mut::<u16>();
                if (WideCharToMultiByte(
                    65001u32,
                    128u32,
                    from,
                    -1i32,
                    &raw mut key as *mut i8,
                    (size_of::<[i8; 256]>() as i32),
                    null_mut::<i8>(),
                    null_mut::<i32>(),
                ) == 0
                    || !valid_macro(&raw mut key as *mut i8))
                {
                    error = wide_ptr!("Start with a letter or underscore. Use letters, numbers, dots and underscores, up to 255 characters.");
                } else if known_name(list, (*e).index, &raw mut key as *mut i8) {
                    error = wide_ptr!("A macro already uses that name.");
                }
                if !error.is_null() {
                    SetDlgItemTextW(h, 17, error);
                    SetFocus(GetDlgItem(h, 10));
                    SendDlgItemMessageW(h, 10, 177u32, 0u64, -1i32 as i64);
                    return 1i64;
                }
                let Some(value) = read_note_value(h, c"") else {
                    return 1;
                };
                PlanEdit::from_raw((*e).draft).set_text(c"value", &value);
                setstr(
                    (*e).draft,
                    c"name".as_ptr().cast_mut(),
                    &raw mut key as *mut i8,
                );
                if (*e).index >= 0 {
                    let old: *mut Json = at(list, (*e).index);
                    let prev: *mut i8 = text(old, c"name".as_ptr().cast_mut());
                    (*(*list).child.offset((*e).index as isize)) = (*e).draft;
                    if (valid_macro(prev) as i32) != 0
                        && !(strcmp(prev, &raw mut key as *mut i8) == 0)
                    {
                        if (*(*e).manager).annotations.is_null() {
                            (*(*e).manager).annotations =
                                copy(get(plan(), c"annotations".as_ptr().cast_mut()));
                        }
                        if !rename_macro(
                            (*(*e).manager).annotations,
                            list,
                            prev,
                            &raw mut key as *mut i8,
                        ) {
                            (*(*list).child.offset((*e).index as isize)) = old;
                            SetDlgItemTextW(
                                h,
                                17,
                                wide_ptr!(
                                    "This name makes a reference too long. Try a shorter name."
                                ),
                            );
                            return 1i64;
                        }
                    }
                    drop(old);
                } else {
                    push(list, (*e).draft);
                }
                (*e).draft = null_mut::<Json>();
                (*(*e).manager).dirty = true;
                EndDialog(h, 1i64);
                return 1i64;
            }
            _ => {}
        }
    }
    return 0i64;
}

unsafe fn macro_index(h: *mut c_void) -> i32 {
    let k: i32 = SendDlgItemMessageW(h, 11, 392u32, 0u64, 0i64) as i32;
    return (if k < 0 {
        (-1i32)
    } else {
        (SendDlgItemMessageW(h, 11, 409u32, k as u64, 0i64) as i32)
    });
}

unsafe fn macro_preview(h: *mut c_void, m: *mut MacroManager) {
    let i: i32 = macro_index(h);
    let global: bool = (*m).global;
    let entry: *mut Json = (if (global as i32) != 0 {
        null_mut::<Json>()
    } else {
        at((*m).macros, i)
    });
    let valid: bool = ((if (global as i32) != 0 {
        ((i >= 0
            && i < ((size_of::<[AnnotationsRecord45; 11]>() / size_of::<AnnotationsRecord45>())
                as i32)) as i32)
    } else {
        ((entry != (null_mut::<c_void>() as *mut Json)) as i32)
    }) != 0);
    let room: bool = count((*m).macros) < 1024;
    EnableWindow(GetDlgItem(h, 15), (!global && (room as i32) != 0) as i32);
    EnableWindow(GetDlgItem(h, 16), (!global && (valid as i32) != 0) as i32);
    EnableWindow(
        GetDlgItem(h, 17),
        (!global && (valid as i32) != 0 && (room as i32) != 0) as i32,
    );
    EnableWindow(GetDlgItem(h, 18), (!global && (valid as i32) != 0) as i32);
    SetDlgItemTextW(
        h,
        12,
        if (global as i32) != 0 {
            wide_ptr!("Description")
        } else {
            wide_ptr!("Macro value")
        },
    );
    if !valid {
        SetDlgItemTextW(h, 13, wide_ptr!("Choose New to create a text macro."));
        SetDlgItemTextW(h, 14, wide_ptr!(""));
        return;
    }
    let name: *mut i8 = if (global as i32) != 0 {
        GLOBAL_MACROS[i as usize].name
    } else {
        text(entry, c"name".as_ptr().cast_mut())
    };
    let value: *mut i8 = if (global as i32) != 0 {
        GLOBAL_MACROS[i as usize].description
    } else {
        text(entry, c"value".as_ptr().cast_mut())
    };
    let mut key: [i8; 260] = [0; 260];
    snprintf(
        &raw mut key as *mut i8,
        size_of::<[i8; 260]>(),
        c"%%%s%%".as_ptr().cast_mut(),
        name,
    );
    let expanded: *mut i8 = expand_with_macros(
        plan(),
        level_id(),
        &raw mut key as *mut i8,
        (if (global as i32) != 0 {
            null_mut::<Json>()
        } else {
            (*m).macros
        }),
    );
    if !write_multiline(GetDlgItem(h, 13), value, NOTE_MAX_TEXT) {
        SetDlgItemTextW(h, 13, wide_ptr!("Value exceeds the text editor limit."));
    }
    if !write_multiline(GetDlgItem(h, 14), expanded, 4 * NOTE_MAX_TEXT) {
        SetDlgItemTextW(h, 14, wide_ptr!("Value exceeds the preview limit."));
    }
    free(expanded as *mut c_void);
}

unsafe fn macro_list(h: *mut c_void, m: *mut MacroManager, selected0: i32) {
    let list: *mut c_void = GetDlgItem(h, 11);
    (*m).loading = true;
    SendMessageW(list, 11u32, 0u64, 0i64);
    SendMessageW(list, 388u32, 0u64, 0i64);
    let n: i32 = (if ((*m).global as i32) != 0 {
        ((size_of::<[AnnotationsRecord45; 11]>() / size_of::<AnnotationsRecord45>()) as i32)
    } else {
        count((*m).macros)
    });
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let key: *mut i8 = if ((*m).global as i32) != 0 {
                    GLOBAL_MACROS[i as usize].name
                } else {
                    text(at((*m).macros, i), c"name".as_ptr().cast_mut())
                };
                let mut name: [u16; 256] = [0; 256];
                wide_source(&mut name, key);
                let k: i32 = SendMessageW(
                    list,
                    384u32,
                    0u64,
                    (if (*(&raw mut name as *mut u16) as i32) != 0 {
                        (&raw mut name as *mut u16)
                    } else {
                        wide_ptr!("(Unnamed)")
                    }) as i64,
                ) as i32;
                if k >= 0 {
                    SendMessageW(list, 410u32, k as u64, i as i64);
                }
            }
            i += 1;
        }
    }
    let mut select: i32 = 0;
    if selected0 >= 0 {
        {
            let mut i: i32 = 0;
            'cycle2: while i < n {
                if SendMessageW(list, 409u32, i as u64, 0i64) == (selected0 as i64) {
                    select = i;
                    break 'cycle2;
                }
                i += 1;
            }
        }
    }
    SendMessageW(list, 390u32, select as u64, 0i64);
    SendMessageW(list, 11u32, 1u64, 0i64);
    InvalidateRect(list, null_mut::<tagRECT>(), 1);
    (*m).loading = false;
    macro_preview(h, m);
}

unsafe fn edit_macro(h: *mut c_void, m: *mut MacroManager, cmd: i32) {
    let index: i32 = if cmd == 15 { (-1i32) } else { macro_index(h) };
    let list: *mut Json = (*m).macros;
    let source: *mut Json = at(list, index);
    if (cmd != 15 && source.is_null()) || (cmd != 16 && count(list) >= 1024) {
        return;
    }
    let mut e: MacroEdit = MacroEdit {
        manager: m,
        draft: if !source.is_null() {
            copy(source)
        } else {
            node(OBJECT)
        },
        index: if cmd == 16 { index } else { (-1i32) },
        duplicate: cmd == 17,
    };
    if cmd != 16 {
        let mut name: [i8; 256] = [0; 256];
        {
            let mut suffix: i32 = if !source.is_null() { 2 } else { 1 };
            'cycle1: loop {
                {
                    format_utf8!(
                        ((&raw mut name) as *mut i8),
                        size_of::<[i8; 256]>(),
                        c"%.240s_%d".as_ptr().cast_mut(),
                        (if (!(source).is_null()
                            && ((valid_macro(text(source, c"name".as_ptr().cast_mut())) as i32)
                                != 0))
                        {
                            text(source, c"name".as_ptr().cast_mut())
                        } else {
                            c"macro".as_ptr().cast_mut()
                        }),
                        suffix
                    );
                    if !known_name(list, -1i32, &raw mut name as *mut i8) {
                        break 'cycle1;
                    }
                }
                suffix += 1;
            }
        }
        setstr(
            e.draft,
            c"name".as_ptr().cast_mut(),
            &raw mut name as *mut i8,
        );
    }
    let result: i64 = native_dialog(
        app().instance.get(),
        (232u16 as u64) as *mut u16,
        h,
        macro_edit,
        &raw mut e as i64,
    );
    drop(e.draft);
    if result == (-2i32 as i64) {
        notice(wide_ptr!("This macro is too long to edit."));
    }
    if result == 1i64 {
        macro_list(h, m, if cmd == 16 { index } else { (count(list) - 1) });
    }
}

unsafe extern "C" fn macro_dialog(h: *mut c_void, msg: u32, wp: u64, lp: i64) -> i64 {
    let mut m: *mut MacroManager = (GetWindowLongPtrW(
        h,
        ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
    ) as *mut MacroManager);
    if msg == 272u32 {
        m = lp as *mut MacroManager;
        SetWindowLongPtrW(
            h,
            ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
            lp,
        );
        SendDlgItemMessageW(h, 10, 323u32, 0u64, wide_ptr!("User Defined") as i64);
        SendDlgItemMessageW(h, 10, 323u32, 0u64, wide_ptr!("Global") as i64);
        SendDlgItemMessageW(h, 10, 334u32, 0u64, 0i64);
        macro_list(h, m, -1i32);
        return 1i64;
    }
    if m.is_null() || ((*m).loading as i32) != 0 || msg != 273u32 {
        return 0i64;
    }
    let mut cmd: i32 = ((wp & 65535u64) as u16) as i32;
    let code: i32 = (((wp >> 16) & 65535u64) as u16) as i32;
    if cmd == 1 || cmd == 2 {
        EndDialog(h, cmd as i64);
        return 1i64;
    }
    if cmd == 9 {
        native_prompt(h, wide_ptr!("Type %name% in text, a callout, a marker or a note to display a macro's current value. User Defined macros are saved with the plan. Global macros include dates, file names, floor names and symbols. Select a macro to see its expansion before inserting it."), wide_ptr!("Help for Text Macro Management"),  (0 | 64) as u32 );
        return 1i64;
    }
    if cmd == 10 && code == 1 {
        (*m).global = SendDlgItemMessageW(h, 10, 327u32, 0u64, 0i64) == 1i64;
        macro_list(h, m, -1i32);
        return 1i64;
    }
    if cmd == 11 && code == 1 {
        macro_preview(h, m);
        return 1i64;
    }
    if (*m).global {
        return 0i64;
    }
    if cmd == 11 && code == 2 {
        cmd = 16;
    }
    if cmd >= 15 && cmd <= 17 {
        edit_macro(h, m, cmd);
        return 1i64;
    }
    if cmd == 18 {
        let k: i32 = macro_index(h);
        if k >= 0 {
            remove_at((*m).macros, k);
            (*m).dirty = true;
            macro_list(h, m, k);
        }
        return 1i64;
    }
    return 0i64;
}

unsafe fn manage_macros() {
    let s: *mut Json = settings(plan());
    let macros: *mut Json = get(s, c"textMacros".as_ptr().cast_mut());
    if count(macros) > 1024 {
        notice(wide_ptr!("This plan exceeds the 1,024 macro editor limit."));
        return;
    }
    let mut m: MacroManager = MacroManager {
        macros: if !macros.is_null() && (*macros).kind == ARRAY {
            copy(macros)
        } else {
            node(ARRAY)
        },
        ..Default::default()
    };
    if native_dialog(
        app().instance.get(),
        (231u16 as u64) as *mut u16,
        app().main.get(),
        macro_dialog,
        &raw mut m as i64,
    ) == 1i64
        && (m.dirty as i32) != 0
    {
        if count(m.macros) != 0 {
            put(s, c"textMacros".as_ptr().cast_mut(), m.macros);
            m.macros = null_mut::<Json>();
        } else {
            unset(s, c"textMacros".as_ptr().cast_mut());
        }
        let notes: *mut Json = get(plan(), c"annotations".as_ptr().cast_mut());
        let mut keys: [*mut i8; 4] = [
            c"text".as_ptr().cast_mut(),
            c"lower".as_ptr().cast_mut(),
            c"tag".as_ptr().cast_mut(),
            c"title".as_ptr().cast_mut(),
        ];
        {
            let mut i: i32 = 0;
            while i < count(m.annotations) {
                {
                    let src: *mut Json = at(m.annotations, i);
                    let dest: *mut Json = at(notes, i);
                    {
                        let mut k: i32 = 0;
                        while (k < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
                            {
                                let field: *mut i8 = keys[k as usize];
                                if !get(src, field).is_null()
                                    && !(strcmp(text(src, field), text(dest, field)) == 0)
                                {
                                    setstr(dest, field, text(src, field));
                                }
                            }
                            k += 1;
                        }
                    }
                }
                i += 1;
            }
        }
        changed(true);
    }
    drop(m.annotations);
    drop(m.macros);
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct TextStyleEdit {
    pub ui: *mut Inspector,
    pub list: *mut Json,
    pub used: bool,
}
unsafe extern "C" fn style_changed(h: *mut c_void, edits: *mut Json, context: *mut c_void) {
    let e: *mut TextStyleEdit = context as *mut TextStyleEdit;
    let draft: *mut Json = (*(*e).ui).target;
    let removing: bool = flag(edits, c"_remove".as_ptr().cast_mut());
    if !get(draft, c"_fill".as_ptr().cast_mut()).is_null() {
        enable_inspector_field(
            h,
            c"fill".as_ptr().cast_mut(),
            !removing
                && (option(
                    edits,
                    c"_fill".as_ptr().cast_mut(),
                    flag(draft, c"_fill".as_ptr().cast_mut()),
                ) as i32)
                    != 0,
        );
    }
    (*(*e).ui).validation_error = null_mut::<u16>();
    if removing {
        if (*e).used {
            (*(*e).ui).validation_error =
                wide_ptr!("Notes use this type. Change their type first.");
        }
        return;
    }
    let source: *mut Json = if !get(edits, c"name".as_ptr().cast_mut()).is_null() {
        edits
    } else {
        draft
    };
    let name: *mut i8 = trim_field(source, c"name".as_ptr().cast_mut());
    if (*name) == 0 {
        (*(*e).ui).validation_error = wide_ptr!("Enter a name.");
    }
    {
        let mut i: i32 = 0;
        'cycle1: while i < count((*e).list) {
            {
                let entry: *mut Json = at((*e).list, i);
                if entry != draft && (is(entry, c"name".as_ptr().cast_mut(), name) as i32) != 0 {
                    (*(*e).ui).validation_error = wide_ptr!("Enter a unique name.");
                    break 'cycle1;
                }
            }
            i += 1;
        }
    }
}

unsafe fn name_taken(list: *mut Json, name: *mut i8) -> bool {
    {
        let mut i: i32 = 0;
        while i < count(list) {
            if is(at(list, i), c"name".as_ptr().cast_mut(), name) {
                return true;
            }
            i += 1;
        }
    }
    return false;
}

unsafe fn style_name(list: *mut Json, entry: *mut Json, base: *mut i8, duplicate: bool) {
    let mut code: [i8; 4096] = [0; 4096];
    let mut n: usize = strnlen(base, 4050usize);
    while n != 0 && (((*base.offset(n as isize) as u8) as i32) & 192) == 128 {
        n -= 1;
    }
    {
        let mut k: i32 = 1;
        'cycle2: loop {
            {
                if k == 1 {
                    format_utf8!(
                        ((&raw mut code) as *mut i8),
                        size_of::<[i8; 4096]>(),
                        c"%.*s%s".as_ptr().cast_mut(),
                        (n as i32),
                        base,
                        (if ((duplicate as i32) != 0) {
                            c" copy".as_ptr().cast_mut()
                        } else {
                            c"".as_ptr().cast_mut()
                        })
                    );
                } else {
                    format_utf8!(
                        ((&raw mut code) as *mut i8),
                        size_of::<[i8; 4096]>(),
                        c"%.*s%s %d".as_ptr().cast_mut(),
                        (n as i32),
                        base,
                        (if ((duplicate as i32) != 0) {
                            c" copy".as_ptr().cast_mut()
                        } else {
                            c"".as_ptr().cast_mut()
                        }),
                        k
                    );
                }
                if !name_taken(list, &raw mut code as *mut i8) {
                    break 'cycle2;
                }
            }
            k += 1;
        }
    }
    setstr(entry, c"name".as_ptr().cast_mut(), &raw mut code as *mut i8);
}

unsafe fn remember_note_entry(key: *mut i8, value: *mut i8) {
    if ((*value as i32) != 0 && strlen(value) <= 256usize) {
        setstr(app().prefs.get(), key, value);
    } else {
        unset(app().prefs.get(), key);
    }
}

unsafe fn note_manager(cmd: i32) {
    let style: bool = cmd == NOTE_STYLES;
    let title: *mut u16 = if (style as i32) != 0 {
        wide_ptr!("Text Styles")
    } else {
        wide_ptr!("Note Types")
    };
    let key: *mut i8 = if (style as i32) != 0 {
        c"textStyles".as_ptr().cast_mut()
    } else {
        c"noteTypes".as_ptr().cast_mut()
    };
    let pref: *mut i8 = if (style as i32) != 0 {
        c"annoEditTextStyle".as_ptr().cast_mut()
    } else {
        c"annoEditNoteType".as_ptr().cast_mut()
    };
    let s: *mut Json = settings(plan());
    let src: *mut Json = if (style as i32) != 0 {
        note_styles(plan())
    } else {
        note_types(plan())
    };
    let list: *mut Json = if !src.is_null() {
        copy(src)
    } else {
        node(ARRAY)
    };
    let rows: *mut Json = node(ARRAY);
    let mut initial: i32 = if count(list) != 0 { 1 } else { 0 };
    list_row(
        rows,
        if (style as i32) != 0 {
            c"Add a style".as_ptr().cast_mut()
        } else {
            c"Add a note type".as_ptr().cast_mut()
        },
        null_mut::<i8>(),
    );
    {
        let mut i: i32 = 0;
        while i < count(list) {
            {
                let entry: *mut Json = at(list, i);
                list_row(
                    rows,
                    text(entry, c"name".as_ptr().cast_mut()),
                    text(
                        entry,
                        if (style as i32) != 0 {
                            c"color".as_ptr().cast_mut()
                        } else {
                            c"shape".as_ptr().cast_mut()
                        },
                    ),
                );
                if is(app().prefs.get(), pref, id(entry)) {
                    initial = i + 1;
                }
            }
            i += 1;
        }
    }
    let copy_index: i32 = count(rows);
    if style {
        list_row(
            rows,
            c"Copy a text style...".as_ptr().cast_mut(),
            c"Choose an existing style as a starting point."
                .as_ptr()
                .cast_mut(),
        );
        list_row(
            rows,
            c"Restore Standard Styles".as_ptr().cast_mut(),
            c"Restore the supplied text styles and keep custom styles."
                .as_ptr()
                .cast_mut(),
        );
    }
    let mut choice: i32 = ChoicePrompt::read(
        wide_units(title),
        PlanRef::from_raw(rows),
        initial,
        wide_str!("Edit"),
    )
    .show(null_mut::<c_void>());
    if (style as i32) != 0 && choice == copy_index + 1 {
        let standard: *mut Json = property(
            scene_library().data,
            c"annotation.styles".as_ptr().cast_mut(),
        );
        let result: *mut Json = copy(standard);
        {
            let mut j: i32 = 0;
            while j < count(list) {
                if find_id(standard, id(at(list, j))).is_null() {
                    push(result, copy(at(list, j)));
                }
                j += 1;
            }
        }
        if count(result) > 1024 {
            drop(result);
            notice(wide_ptr!(
                "Remove a custom style before restoring the standard styles."
            ));
        } else {
            put(s, key, result);
            changed(true);
        }
        drop(rows);
        drop(list);
        return;
    }
    let mut source: *mut Json = null_mut::<Json>();
    if (style as i32) != 0 && choice == copy_index {
        remove_at(rows, copy_index + 1);
        remove_at(rows, copy_index);
        remove_at(rows, 0);
        let k: i32 = ChoicePrompt::read(
            wide_str!("Copy Text Style"),
            PlanRef::from_raw(rows),
            initial - 1,
            wide_str!("Copy"),
        )
        .show(null_mut::<c_void>());
        source = at(list, k);
        choice = if !source.is_null() { 0 } else { (-1i32) };
    }
    drop(rows);
    if choice < 0 || (choice == 0 && count(list) >= 1024) {
        if choice == 0 {
            notice(wide_ptr!("This list already contains 1,024 entries."));
        }
        drop(list);
        return;
    }
    let draft: *mut Json = if choice != 0 {
        at(list, choice - 1)
    } else {
        (if !source.is_null() {
            copy(source)
        } else {
            node(OBJECT)
        })
    };
    if choice == 0 {
        let mut code: [i8; 64] = [0; 64];
        {
            let mut k: i32 = 1;
            'cycle3: loop {
                {
                    snprintf(
                        &raw mut code as *mut i8,
                        size_of::<[i8; 64]>(),
                        c"%s-%d".as_ptr().cast_mut(),
                        if (style as i32) != 0 {
                            c"text".as_ptr().cast_mut()
                        } else {
                            c"note".as_ptr().cast_mut()
                        },
                        k,
                    );
                    if find_id(list, &raw mut code as *mut i8).is_null() {
                        break 'cycle3;
                    }
                }
                k += 1;
            }
        }
        setstr(draft, c"id".as_ptr().cast_mut(), &raw mut code as *mut i8);
        style_name(
            list,
            draft,
            if !source.is_null() {
                text(source, c"name".as_ptr().cast_mut())
            } else {
                (if (style as i32) != 0 {
                    c"New Style".as_ptr().cast_mut()
                } else {
                    c"New Type".as_ptr().cast_mut()
                })
            },
            (source != (null_mut::<c_void>() as *mut Json)),
        );
        if source.is_null() {
            if style {
                setnum(draft, c"size".as_ptr().cast_mut(), 6.0f64);
            } else {
                setstr(
                    draft,
                    c"shape".as_ptr().cast_mut(),
                    c"hexagon".as_ptr().cast_mut(),
                );
            }
        }
        push(list, draft);
    }
    let mut f: [Setting; 10] = {
        let mut values = [Setting::default(); 10];
        values[0] = Setting {
            page: wide_ptr!("General"),
            path: c"name".as_ptr().cast_mut(),
            label: wide_ptr!("Name"),
            type_: LABEL,
            ..Default::default()
        };
        values
    };
    let mut n: i32 = 1;
    if style {
        setbool(
            draft,
            c"_fill".as_ptr().cast_mut(),
            (*text(draft, c"fill".as_ptr().cast_mut()) as i32) != 0,
        );
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("General"),
            path: c"size".as_ptr().cast_mut(),
            label: wide_ptr!("Character height"),
            type_: POSITIVE,
            initial: 6.0f64,
            min: 0.5f64,
            max: 240.0f64,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("General"),
            path: c"bold".as_ptr().cast_mut(),
            label: wide_ptr!("Bold"),
            type_: CHECK_BOX,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("General"),
            path: c"italic".as_ptr().cast_mut(),
            label: wide_ptr!("Italic"),
            type_: CHECK_BOX,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("General"),
            path: c"underline".as_ptr().cast_mut(),
            label: wide_ptr!("Underline"),
            type_: CHECK_BOX,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("General"),
            path: c"color".as_ptr().cast_mut(),
            label: wide_ptr!("Text color"),
            type_: HEX_COLOR,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"#22211e".as_ptr().cast_mut(),
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("General"),
            path: c"_fill".as_ptr().cast_mut(),
            label: wide_ptr!("Fill background"),
            type_: CHECK_BOX,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("General"),
            path: c"fill".as_ptr().cast_mut(),
            label: wide_ptr!("Fill color"),
            type_: HEX_COLOR,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"#ffffff".as_ptr().cast_mut(),
            ..Default::default()
        };
    } else {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("General"),
            path: c"shape".as_ptr().cast_mut(),
            label: wide_ptr!("Shape"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: SHAPES.as_ptr().cast_mut(),
            ..Default::default()
        };
    }
    let removable: bool = choice != 0
        && count(list) > 1
        && !((style as i32) != 0
            && (is(
                draft,
                c"id".as_ptr().cast_mut(),
                c"default".as_ptr().cast_mut(),
            ) as i32)
                != 0);
    if removable {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("General"),
            path: c"_remove".as_ptr().cast_mut(),
            label: wide_ptr!("Remove this entry"),
            type_: CHECK_BOX,
            ..Default::default()
        };
    }
    let objects: *mut Json = get(plan(), c"annotations".as_ptr().cast_mut());
    let mut state: TextStyleEdit = TextStyleEdit {
        list: list,
        ..Default::default()
    };
    if !style && choice != 0 {
        {
            let mut i: i32 = 0;
            while i < count(objects) {
                if (is(
                    at(objects, i),
                    c"kind".as_ptr().cast_mut(),
                    c"note".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                    && (is(at(objects, i), c"type".as_ptr().cast_mut(), id(draft)) as i32) != 0
                {
                    state.used = true;
                }
                i += 1;
            }
        }
    }
    if choice != 0 {
        remember_note_entry(pref, id(draft));
    }
    let mut ui: Inspector = Inspector {
        title: title,
        target: draft,
        fields: &raw mut f as *mut Setting,
        count: n,
        context: &raw mut state as *mut c_void,
        on_edit: Some(style_changed),
        ..Default::default()
    };
    state.ui = &raw mut ui;
    if inspect_settings(&raw mut ui) {
        if (flag(draft, c"_remove".as_ptr().cast_mut()) as i32) != 0
            && (removable as i32) != 0
            && !state.used
        {
            let next: *mut i8 = if (style as i32) != 0
                && !find_id(list, c"default".as_ptr().cast_mut()).is_null()
            {
                c"default".as_ptr().cast_mut()
            } else {
                id(at(list, if choice == 1 { 1 } else { 0 }))
            };
            let field0: *mut i8 = if (style as i32) != 0 {
                c"style".as_ptr().cast_mut()
            } else {
                c"type".as_ptr().cast_mut()
            };
            {
                let mut i: i32 = 0;
                while i < count(objects) {
                    {
                        let o: *mut Json = at(objects, i);
                        if (if (style as i32) != 0 {
                            (is(o, c"kind".as_ptr().cast_mut(), c"text".as_ptr().cast_mut()) as i32)
                        } else {
                            (is(
                                o,
                                c"kind".as_ptr().cast_mut(),
                                c"note-schedule".as_ptr().cast_mut(),
                            ) as i32)
                        }) != 0
                            && (is(o, field0, id(draft)) as i32) != 0
                        {
                            setstr(o, field0, next);
                        }
                    }
                    i += 1;
                }
            }
            let defaults: *mut Json = get(s, c"textDefaults".as_ptr().cast_mut());
            if (style as i32) != 0
                && (is(defaults, c"style".as_ptr().cast_mut(), id(draft)) as i32) != 0
            {
                setstr(defaults, c"style".as_ptr().cast_mut(), next);
            }
            remember_note_entry(pref, next);
            remove_at(list, choice - 1);
        } else {
            if style {
                if !flag(draft, c"_fill".as_ptr().cast_mut()) {
                    unset(draft, c"fill".as_ptr().cast_mut());
                } else if (*text(draft, c"fill".as_ptr().cast_mut())) == 0 {
                    setstr(
                        draft,
                        c"fill".as_ptr().cast_mut(),
                        c"#ffffff".as_ptr().cast_mut(),
                    );
                }
                unset(draft, c"_fill".as_ptr().cast_mut());
            }
            unset(draft, c"_remove".as_ptr().cast_mut());
            if choice == 0 {
                remember_note_entry(pref, id(draft));
            }
        }
        put(s, key, list);
        changed(true);
    } else {
        drop(list);
    }
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct FindPlanText {
    pub results: PlanTextResults,
    pub options: *mut Json,
    pub pick: *mut Json,
    pub matches: i32,
    pub command: i32,
    pub pending: bool,
    pub loading: bool,
}
unsafe fn search_input(h: *mut c_void, opts: *mut Json, control: i32, key: *mut i8) -> bool {
    let mut value: [u16; 1025] = [0; 1025];
    let mut data: [i8; 4097] = [0; 4097];
    let n: i32 = (GetDlgItemTextW(
        h,
        control,
        &raw mut value as *mut u16,
        ((size_of::<[u16; 1025]>() / size_of::<u16>()) as i32),
    ) as i32);
    if (n != GetWindowTextLengthW(GetDlgItem(h, control))
        || WideCharToMultiByte(
            65001u32,
            128u32,
            &raw mut value as *mut u16,
            -1i32,
            &raw mut data as *mut i8,
            (size_of::<[i8; 4097]>() as i32),
            null_mut::<i8>(),
            null_mut::<i32>(),
        ) == 0)
    {
        return false;
    }
    setstr(opts, key, &raw mut data as *mut i8);
    return true;
}

unsafe fn search_snippet(out: *mut u16, value: *mut i8) {
    wide_label(out, 512, value);
    {
        let mut j: i32 = 0;
        while (*out.offset(j as isize)) != 0 {
            if iswctype(*out.offset(j as isize), 8u16) != 0 {
                (*out.offset(j as isize)) = 32u16;
            }
            j += 1;
        }
    }
}

unsafe fn search_enabled(h: *mut c_void, s: *mut FindPlanText) {
    let row: i32 = (SendMessageW(
        GetDlgItem(h, 10),
        (4096 + 12) as u32,
        -1i32 as u64,
        (((((((2u64 & 65535u64) as u16) as u32) | ((((0u64 & 65535u64) as u16) as u32) << 16))
            as i32) as u32) as i64),
    ) as i32);
    EnableWindow(
        GetDlgItem(h, 18),
        ((!(*s).pending && row >= 0 && row < (*s).results.fields) as i32),
    );
    EnableWindow(
        GetDlgItem(h, 1),
        (((*s).pending as i32) != 0 || (*s).matches > 0) as i32,
    );
    EnableWindow(
        GetDlgItem(h, 19),
        (((*s).pending as i32) != 0 || (*s).matches > 0) as i32,
    );
}

unsafe fn text_search(h: *mut c_void, s: *mut FindPlanText) {
    (*s).loading = true;
    (*s).pending = false;
    KillTimer(h, 1u64);
    let grid: *mut c_void = GetDlgItem(h, 10);
    SendMessageW(grid, 11u32, 0u64, 0i64);
    (SendMessageW(grid, (4096 + 9) as u32, 0u64, 0i64) as i32);
    let opts: *mut Json = (*s).options;
    let levels: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
    setbool(
        opts,
        c"matchCase".as_ptr().cast_mut(),
        IsDlgButtonChecked(h, 13) == 1u32,
    );
    setbool(
        opts,
        c"whole".as_ptr().cast_mut(),
        IsDlgButtonChecked(h, 14) == 1u32,
    );
    setbool(
        opts,
        c"all".as_ptr().cast_mut(),
        IsDlgButtonChecked(h, 15) == 1u32,
    );
    setbool(
        opts,
        c"names".as_ptr().cast_mut(),
        IsDlgButtonChecked(h, 16) == 1u32,
    );
    let valid: bool = search_input(h, opts, 11, c"find".as_ptr().cast_mut());
    (*s).results.fields = 0;
    (*s).matches = (if (valid as i32) != 0 {
        find_plan_text(
            plan(),
            opts,
            (if (flag(opts, c"all".as_ptr().cast_mut()) as i32) != 0 {
                null_mut::<i8>()
            } else {
                level_id()
            }),
            &raw mut (*s).results,
        )
    } else {
        0
    });
    let n: i32 = (*s).results.fields;
    {
        let mut k: i32 = 0;
        while (k < n
            && k < ((size_of::<[PlanTextMatch; 200]>() / size_of::<PlanTextMatch>()) as i32))
        {
            {
                let m: *mut PlanTextMatch =
                    (&raw mut (*s).results.entries as *mut PlanTextMatch).offset(k as isize);
                let mut value: [u16; 512] = [0; 512];
                let mut floor0: [u16; 512] = [0; 512];
                let mut field: [u16; 128] = [0; 128];
                let mut group: [u16; 128] = [0; 128];
                let mut hits: [u16; 32] = [0; 32];
                let level: *mut Json =
                    find_id(levels, text((*m).item, c"levelId".as_ptr().cast_mut()));
                search_snippet(&raw mut value as *mut u16, (*m).value);
                search_snippet(
                    &raw mut floor0 as *mut u16,
                    if !level.is_null() {
                        text(level, c"name".as_ptr().cast_mut())
                    } else {
                        c"All".as_ptr().cast_mut()
                    },
                );
                wide_source(&mut field, (*m).field);
                wide_source(&mut group, entity_kind((*m).group, (*m).item));
                swprintf(
                    &raw mut hits as *mut u16,
                    (((size_of::<[u16; 32]>() / size_of::<u16>()) as i32) as usize),
                    wide_ptr!("%d"),
                    (*m).occurrences,
                );
                let cells: [&[u16]; 5] = [&value, &group, &field, &floor0, &hits];
                insert_report_row(grid, cells);
            }
            k += 1;
        }
    }
    SendMessageW(grid, 11u32, 1u64, 0i64);
    InvalidateRect(grid, null_mut::<tagRECT>(), 1);
    let mut msg: [u16; 256] = [0; 256];
    if !valid {
        wcscpy(
            &raw mut msg as *mut u16,
            wide_ptr!("Enter a valid search phrase."),
        );
    } else if (*text(opts, c"find".as_ptr().cast_mut())) == 0 {
        wcscpy(
            &raw mut msg as *mut u16,
            wide_ptr!("Type the text to find."),
        );
    } else if n == 0 {
        wcscpy(&raw mut msg as *mut u16, wide_ptr!("No matches found."));
    } else if (n > ((size_of::<[PlanTextMatch; 200]>() / size_of::<PlanTextMatch>()) as i32)) {
        swprintf(
            &raw mut msg as *mut u16,
            (((size_of::<[u16; 256]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("%d matches. Showing the first %d fields. Replace All includes all matches."),
            (*s).matches,
            ((size_of::<[PlanTextMatch; 200]>() / size_of::<PlanTextMatch>()) as i32),
        );
    } else {
        swprintf(
            &raw mut msg as *mut u16,
            (((size_of::<[u16; 256]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("%d match%ls. Double-click a result to find it in the plan."),
            (*s).matches,
            if (*s).matches == 1 {
                wide_ptr!("")
            } else {
                wide_ptr!("es")
            },
        );
    }
    SetDlgItemTextW(h, 17, &raw mut msg as *mut u16);
    (*s).loading = false;
    search_enabled(h, s);
}

unsafe extern "C" fn search_dialog(h: *mut c_void, msg: u32, wp: u64, lp: i64) -> i64 {
    let mut s: *mut FindPlanText = (GetWindowLongPtrW(
        h,
        ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
    ) as *mut FindPlanText);
    if msg == 272u32 {
        s = lp as *mut FindPlanText;
        SetWindowLongPtrW(
            h,
            ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
            lp,
        );
        let grid: *mut c_void = GetDlgItem(h, 10);
        (SendMessageW(
            grid,
            (4096 + 54) as u32,
            0u64,
            ((32 | 65536) | 16384) as i64,
        ) as u32);
        let titles: [&[u16]; 5] = [
            wide_str!("Text"),
            wide_str!("Object"),
            wide_str!("Field"),
            wide_str!("Floor"),
            wide_str!("Hits"),
        ];
        let weights: [i32; 5] = [46, 16, 14, 17, 7];
        list_columns(grid, titles, weights);
        CheckDlgButton(h, 16, 1u32);
        SendDlgItemMessageW(h, 11, 197u32, 1024u64, 0i64);
        SendDlgItemMessageW(h, 12, 197u32, 1024u64, 0i64);
        text_search(h, s);
        return 1i64;
    }
    if s.is_null() || ((*s).loading as i32) != 0 {
        return 0i64;
    }
    if msg == 275u32 && wp == 1u64 {
        text_search(h, s);
        return 1i64;
    }
    if msg == 78u32 {
        let n: *mut tagNMHDR = lp as *mut tagNMHDR;
        if (*n).idFrom == 10u64 && (*n).code == (-101i32 as u32) {
            search_enabled(h, s);
        }
        if (*n).idFrom == 10u64
            && (*n).code == (-3i32 as u32)
            && !(*s).pending
            && (*(lp as *mut tagNMITEMACTIVATE)).iItem >= 0
        {
            SendMessageW(h, 273u32, 18u64, 0i64);
        }
        return 0i64;
    }
    if msg != 273u32 {
        return 0i64;
    }
    let cmd: i32 = ((wp & 65535u64) as u16) as i32;
    if cmd == 2 {
        EndDialog(h, 2i64);
        return 1i64;
    }
    if cmd == 11 && ((((wp >> 16) & 65535u64) as u16) as i32) == 768 {
        (*s).pending = true;
        if SetTimer(h, 1u64, 150u32, None) == 0 {
            text_search(h, s);
        } else {
            search_enabled(h, s);
        }
        return 1i64;
    }
    if cmd >= 13 && cmd <= 16 {
        text_search(h, s);
        return 1i64;
    }
    if cmd != 1 && cmd != 18 && cmd != 19 {
        return 0i64;
    }
    if (*s).pending {
        text_search(h, s);
    }
    if (*s).matches == 0 {
        return 1i64;
    }
    if cmd == 18 {
        let row: i32 = (SendMessageW(
            GetDlgItem(h, 10),
            (4096 + 12) as u32,
            -1i32 as u64,
            (((((((2u64 & 65535u64) as u16) as u32) | ((((0u64 & 65535u64) as u16) as u32) << 16))
                as i32) as u32) as i64),
        ) as i32);
        if (row < 0
            || row >= (*s).results.fields
            || row >= ((size_of::<[PlanTextMatch; 200]>() / size_of::<PlanTextMatch>()) as i32))
        {
            return 1i64;
        }
        let m: *mut PlanTextMatch =
            (&raw mut (*s).results.entries as *mut PlanTextMatch).offset(row as isize);
        if !entity_collection((*m).group)
            || strcmp((*m).group, c"cadBlockDefs".as_ptr().cast_mut()) == 0
        {
            SetDlgItemTextW(h, 17, wide_ptr!("That text is not drawn in the plan."));
            return 1i64;
        }
        if item_locked((*m).item) {
            SetDlgItemTextW(h, 17, wide_ptr!("Unlock this layer to select the object."));
            return 1i64;
        }
        (*s).pick = (*m).item;
    }
    if cmd == 19 && !search_input(h, (*s).options, 12, c"repl".as_ptr().cast_mut()) {
        SetDlgItemTextW(h, 17, wide_ptr!("Enter valid replacement text."));
        return 1i64;
    }
    (*s).command = cmd;
    EndDialog(h, 1i64);
    return 1i64;
}

unsafe fn find_dialog() {
    let mut s: FindPlanText = FindPlanText {
        options: node(OBJECT),
        ..Default::default()
    };
    if native_dialog(
        app().instance.get(),
        (233u16 as u64) as *mut u16,
        app().main.get(),
        search_dialog,
        &raw mut s as i64,
    ) == 1i64
        && s.command != 0
    {
        let replace: bool = s.command == 19;
        if !replace {
            cancel_drag();
            show_view(PLAN_VIEW);
        }
        if !s.pick.is_null() {
            let levels: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
            {
                let mut i: i32 = 0;
                'cycle1: while i < count(levels) {
                    if (is(s.pick, c"levelId".as_ptr().cast_mut(), id(at(levels, i))) as i32) != 0
                        && i != app().level.get()
                    {
                        change_floor(i);
                        break 'cycle1;
                    }
                    i += 1;
                }
            }
            select_one(s.pick);
            zoom_to_selection();
        } else {
            let n: i32 = replace_text(
                plan(),
                s.options,
                (if (flag(s.options, c"all".as_ptr().cast_mut()) as i32) != 0 {
                    null_mut::<i8>()
                } else {
                    level_id()
                }),
                replace,
                !replace,
            );
            if n < 0 {
                notice(wide_ptr!(
                    "The replacement would exceed the text limit. No text was changed."
                ));
            } else if n == 0 {
                notice(wide_ptr!("No matches found."));
            } else {
                let mut msg: [u16; 192] = [0; 192];
                if replace {
                    changed(true);
                    swprintf(
                        &raw mut msg as *mut u16,
                        (((size_of::<[u16; 192]>() / size_of::<u16>()) as i32) as usize),
                        wide_ptr!("Replaced %d occurrence%ls."),
                        n,
                        if n == 1 {
                            wide_ptr!("")
                        } else {
                            wide_ptr!("s")
                        },
                    );
                } else {
                    swprintf(
                        &raw mut msg as *mut u16,
                        (((size_of::<[u16; 192]>() / size_of::<u16>()) as i32) as usize),
                        wide_ptr!("Found %d occurrence%ls. Selected %d items on this floor."),
                        n,
                        if n == 1 {
                            wide_ptr!("")
                        } else {
                            wide_ptr!("s")
                        },
                        selection_count(),
                    );
                    if selection_count() != 0 {
                        zoom_to_selection();
                    }
                }
                notice(&raw mut msg as *mut u16);
            }
        }
        redraw();
        update_ui();
    }
    drop(s.options);
}

#[no_mangle]
pub unsafe extern "C" fn movable_note(o: *mut Json) -> bool {
    return !o.is_null()
        && !get(o, c"at".as_ptr().cast_mut()).is_null()
        && strcmp(entity_group(plan(), o), c"annotations".as_ptr().cast_mut()) == 0;
}

#[no_mangle]
pub unsafe extern "C" fn move_note(
    o: *mut Json,
    grip: i32,
    start: V,
    end: V,
    shift: bool,
    preview: bool,
) -> bool {
    if get(o, c"at".as_ptr().cast_mut()).is_null() {
        return false;
    }
    if grip == GRIP_ROTATE
        && (is(o, c"kind".as_ptr().cast_mut(), c"north".as_ptr().cast_mut()) as i32) != 0
    {
        let d: V = sub(end, pt(o, c"at".as_ptr().cast_mut()));
        if length(d) < 0.01f64 {
            return false;
        }
        let step: f64 = (if (shift as i32) != 0 { 15 } else { 1 }) as f64;
        let angle: f64 = (atan2(d.x, -d.y) * 180.0f64) / 3.141592653589793f64;
        let degrees: f64 = fmod(360.0f64 + floor(angle / step + 0.5f64) * step, 360.0f64);
        if preview {
            setnum(o, c"_north".as_ptr().cast_mut(), degrees);
        } else {
            setnum(settings(plan()), c"northAngle".as_ptr().cast_mut(), degrees);
        }
    } else if grip == GRIP_NOTE_WIDTH {
        let delta: f64 = dot(
            sub(end, start),
            rotate(v(1.0f64, 0.0f64), num(o, c"angle".as_ptr().cast_mut())),
        );
        let width: f64 = num(o, c"width".as_ptr().cast_mut())
            + delta
                * ((if (is(
                    o,
                    c"align".as_ptr().cast_mut(),
                    c"center".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                {
                    2
                } else {
                    1
                }) as f64);
        setnum(
            o,
            c"width".as_ptr().cast_mut(),
            clamp(
                floor(width + 0.5f64),
                fmax(1.0f64, num(o, c"size".as_ptr().cast_mut()) * 2.0f64),
                12000.0f64,
            ),
        );
    } else if grip == GRIP_NOTE_TIP {
        setpt(o, c"tip".as_ptr().cast_mut(), end);
    } else if grip >= LEADER_GRIP {
        let mut k: i32 = grip - LEADER_GRIP;
        let leaders: *mut Json = get(o, c"leaders".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            while i < count(leaders) {
                {
                    let pts: *mut Json = get(at(leaders, i), c"pts".as_ptr().cast_mut());
                    if k < count(pts) {
                        setxy(at(pts, k), end);
                        return true;
                    }
                    k -= count(pts);
                }
                i += 1;
            }
        }
        return false;
    } else if grip == 0 || grip == GRIP_MOVE {
        let mut d: V = sub(end, start);
        if !get(o, c"tip".as_ptr().cast_mut()).is_null()
            || count(get(o, c"leaders".as_ptr().cast_mut())) != 0
        {
            d = v(round(d.x), round(d.y));
        }
        setpt(
            o,
            c"at".as_ptr().cast_mut(),
            add(pt(o, c"at".as_ptr().cast_mut()), d),
        );
    } else {
        return false;
    }
    return true;
}

unsafe fn finish_note(o: *mut Json, dialog: bool, inline0: bool) {
    if o.is_null() {
        return;
    }
    let ok: bool = (!dialog
        || (if (inline0 as i32) != 0 {
            (edit_note_text(null_mut::<c_void>(), o, true) as i32)
        } else {
            (edit_fields(o) as i32)
        }) != 0);
    if !ok {
        erase(plan(), o);
        redraw();
        return;
    }
    select_one(o);
    changed(true);
}

unsafe extern "C" fn finish_note_sketch(pts: *mut Json) {
    let cmd: i32 = app().variant.get();
    let a: V = xy(at(pts, 0));
    let b: V = xy(at(pts, count(pts) - 1));
    let attach: bool = cmd == ARROW
        && (*text(app().tool_options.get(), c"attach".as_ptr().cast_mut()) as i32) != 0;
    if cmd == NOTE_ADD_LEADER || (attach as i32) != 0 {
        let o: *mut Json = find_id(
            get(plan(), c"annotations".as_ptr().cast_mut()),
            text(
                app().tool_options.get(),
                if (attach as i32) != 0 {
                    c"attach".as_ptr().cast_mut()
                } else {
                    c"id".as_ptr().cast_mut()
                },
            ),
        );
        unset(app().tool_options.get(), c"attach".as_ptr().cast_mut());
        if o.is_null()
            || !is(o, c"kind".as_ptr().cast_mut(), c"text".as_ptr().cast_mut())
            || (item_locked(o) as i32) != 0
        {
            return;
        }
        let leaders: *mut Json = ensure(o, c"leaders".as_ptr().cast_mut(), ARRAY);
        if leaders.is_null() || count(leaders) >= 256 {
            notice(wide_ptr!("This note cannot accept another leader."));
            return;
        }
        let l: *mut Json = push(leaders, node(OBJECT));
        let points: *mut Json = put(l, c"pts".as_ptr().cast_mut(), node(ARRAY));
        if attach {
            {
                let mut i: i32 = 1;
                while i < count(pts) {
                    push(points, copy(at(pts, i)));
                    i += 1;
                }
            }
        } else {
            {
                let mut i: i32 = count(pts) - 1;
                while i >= 0 {
                    push(points, copy(at(pts, i)));
                    i -= 1;
                }
            }
        }
        let head: *mut i8 = text(
            get(settings(plan()), c"textDefaults".as_ptr().cast_mut()),
            c"arrow".as_ptr().cast_mut(),
        );
        setstr(
            l,
            c"head".as_ptr().cast_mut(),
            if (*head as i32) != 0 {
                head
            } else {
                c"arrow".as_ptr().cast_mut()
            },
        );
        if !attach {
            set_tool(SELECT_TOOL);
        }
        select_one(o);
        changed(true);
    } else {
        finish_note(
            AnnotationDraft::read(cmd, a, b, PlanRef::from_raw(pts), PlanRef::empty())
                .map_or(null_mut(), |draft| draft.install()),
            cmd == NOTE_LEADER,
            true,
        );
    }
}

#[no_mangle]
pub extern "C" fn note_sketch() -> bool {
    if !editor_available() {
        return false;
    }
    return app()
        .sketch_done
        .get()
        .is_some_and(|done| std::ptr::fn_addr_eq(done, finish_note_sketch as SketchDone));
}

unsafe fn note_grid(raw: V, keys: u64) -> V {
    if (keys & 8u64) != 0
        || (keydown(17) as i32) != 0
        || !option(app().prefs.get(), c"gridSnaps".as_ptr().cast_mut(), true)
    {
        return raw;
    }
    let grid: f64 = clamp(
        number(
            app().prefs.get(),
            c"grid".as_ptr().cast_mut(),
            if units(plan()) >= MM {
                (10.0f64 / 25.4f64)
            } else {
                1.0f64
            },
        ),
        0.001f64,
        12000.0f64,
    );
    return mul(
        v(floor(raw.x / grid + 0.5f64), floor(raw.y / grid + 0.5f64)),
        grid,
    );
}

#[no_mangle]
pub unsafe extern "C" fn note_motion(raw: V, keys: u64) {
    let cmd: i32 = app().variant.get();
    app().snap_active.set(false);
    if cmd == NOTE_CLOUD
        || cmd == NOTE_RICH
        || cmd == NOTE_LIST
        || cmd == TEXT_TOOL
        || ((cmd == NOTE_CALLOUT || cmd == NOTE_FLAG) && app().drag.get() == 1)
        || cmd == NOTE_LABEL
    {
        app().end.set(note_grid(raw, keys));
    } else if cmd == NOTE_NORTH {
        app()
            .drag_shift
            .set((keys & 4u64) != 0u64 || (keydown(16) as i32) != 0);
        app().end.set(
            if !get(app().tool_options.get(), c"a".as_ptr().cast_mut()).is_null()
                || app().drag.get() == 1
            {
                raw
            } else {
                note_grid(raw, keys)
            },
        );
    } else {
        app().end.set(snap_position(
            raw,
            ((note_sketch() as i32) != 0
                && app().sketch.get() != (null_mut::<c_void>() as *mut Json)),
            (keys & 8u64) != 0 || (keydown(17) as i32) != 0,
            keydown(83),
            (keys & 4u64) != 0 || (keydown(16) as i32) != 0,
        ));
    }
}

#[no_mangle]
pub unsafe extern "C" fn note_press(raw: V, keys: u64) {
    let n: i32 = count(app().sketch.get());
    note_motion(raw, keys);
    if app().variant.get() == NOTE_LEADER && n != 0 {
        let last: V = xy(at(app().sketch.get(), n - 1));
        if dist(last, app().end.get()) * fmax(0.05f64, tool_zoom()) >= 6.0f64 {
            sketch_point(app().end.get());
        } else if n == 1 {
            push(app().sketch.get(), point(last));
        }
        sketch_key(13);
        return;
    }
    if n == 0 && app().variant.get() == ARROW {
        unset(app().tool_options.get(), c"attach".as_ptr().cast_mut());
        let o: *mut Json = pick(raw);
        if (is(o, c"kind".as_ptr().cast_mut(), c"text".as_ptr().cast_mut()) as i32) != 0
            && (movable_note(o) as i32) != 0
            && !item_locked(o)
        {
            let layout = NoteLayout::new(
                PlanRef::from_raw(app().lib.get().data),
                PlanRef::from_raw(plan()),
                PlanRef::from_raw(o),
            );
            app().end.set(layout.leader(raw));
            setstr(
                app().tool_options.get(),
                c"attach".as_ptr().cast_mut(),
                id(o),
            );
        }
    }
    if n == 0 || dist(xy(at(app().sketch.get(), n - 1)), app().end.get()) > 0.5f64 {
        sketch_point(app().end.get());
    }
    if n == 0 && !app().sketch.get().is_null() {
        app().drag.set(DRAG_NOTE);
        SetCapture(app().canvas.get());
    }
    status();
    redraw();
}

#[no_mangle]
pub unsafe extern "C" fn note_release(raw: V, keys: u64, moved: bool) {
    if !moved || app().sketch.get().is_null() {
        return;
    }
    note_motion(raw, keys);
    let start: V = xy(at(app().sketch.get(), 0));
    let end: V = app().end.get();
    if app().variant.get() == NOTE_CLOUD {
        if fabs(end.x - start.x) <= 6.0f64 || fabs(end.y - start.y) <= 6.0f64 {
            return;
        }
        push(app().sketch.get(), point(v(end.x, start.y)));
        push(app().sketch.get(), point(end));
        push(app().sketch.get(), point(v(start.x, end.y)));
    } else {
        if dist(start, end) < 0.5f64 {
            return;
        }
        sketch_point(end);
    }
    if app().variant.get() != NOTE_LEADER {
        sketch_key(13);
    }
    status();
    redraw();
}

#[no_mangle]
pub extern "C" fn note_body(cmd: i32) -> bool {
    return cmd == NOTE_RICH
        || cmd == NOTE_CALLOUT
        || cmd == NOTE_FLAG
        || cmd == NOTE_LABEL
        || cmd == NOTE_NORTH;
}

unsafe fn label_item(save: bool) -> *mut Json {
    let opts: *mut Json = app().tool_options.get();
    if !get(opts, c"room".as_ptr().cast_mut()).is_null() {
        let index: i32 = clamp(
            num(opts, c"room".as_ptr().cast_mut()),
            -1i32 as f64,
            8192.0f64,
        ) as i32;
        if index < 0 || index >= app().faces.get().n {
            return null_mut::<Json>();
        }
        return if (save as i32) != 0 {
            stored_room(index)
        } else {
            {
                let faces = FaceView::from_raw(app().faces.as_ptr());
                let Some(room) = faces.rooms().get(index as usize) else {
                    return null_mut();
                };
                room_at_point(room.label)
            }
        };
    }
    return find_id(
        get(plan(), text(opts, c"group".as_ptr().cast_mut())),
        text(opts, c"target".as_ptr().cast_mut()),
    );
}

unsafe fn existing_note(cmd: i32, p: V) -> *mut Json {
    let o: *mut Json = pick(p);
    if !movable_note(o) || (item_locked(o) as i32) != 0 {
        return null_mut::<Json>();
    }
    if (cmd == TEXT_TOOL
        && (is(o, c"kind".as_ptr().cast_mut(), c"text".as_ptr().cast_mut()) as i32) != 0)
        || (cmd == NOTE_RICH
            && (is(o, c"kind".as_ptr().cast_mut(), c"text".as_ptr().cast_mut()) as i32) != 0
            && (flag(o, c"rich".as_ptr().cast_mut()) as i32) != 0)
        || (cmd == NOTE_MARK
            && (is(
                o,
                c"kind".as_ptr().cast_mut(),
                c"marker".as_ptr().cast_mut(),
            ) as i32)
                != 0)
        || (cmd == NOTE_LIST
            && (is(
                o,
                c"kind".as_ptr().cast_mut(),
                c"note-schedule".as_ptr().cast_mut(),
            ) as i32)
                != 0)
        || (cmd == NOTE_FLAG
            && (is(o, c"kind".as_ptr().cast_mut(), c"note".as_ptr().cast_mut()) as i32) != 0)
        || (cmd == NOTE_CALLOUT
            && (is(
                o,
                c"kind".as_ptr().cast_mut(),
                c"callout".as_ptr().cast_mut(),
            ) as i32)
                != 0)
    {
        return o;
    }
    return null_mut::<Json>();
}

#[no_mangle]
pub unsafe extern "C" fn note_click(p: V) -> bool {
    let cmd: i32 = app().variant.get();
    if cmd != TEXT_TOOL
        && cmd != NOTE_POINT
        && cmd != NOTE_MARK
        && cmd != NOTE_LIST
        && !note_body(cmd)
    {
        return false;
    }
    let opts: *mut Json = app().tool_options.get();
    let keys: u64 = if app().press_button.get() == 1u32 {
        app().press_keys.get()
    } else {
        0u64
    };
    note_motion(p, keys);
    let q: V = app().end.get();
    if !get(opts, c"a".as_ptr().cast_mut()).is_null() {
        let a: V = pt(opts, c"a".as_ptr().cast_mut());
        unset(opts, c"a".as_ptr().cast_mut());
        note_draw(a, q);
        return true;
    }
    let existing: *mut Json = existing_note(cmd, p);
    if !existing.is_null() {
        select_one(existing);
        if cmd == NOTE_RICH {
            note_inline(existing);
        } else {
            note_spec(existing);
        }
        update_ui();
        redraw();
        return true;
    }
    if cmd == TEXT_TOOL || cmd == NOTE_MARK || cmd == NOTE_POINT || cmd == NOTE_LIST {
        finish_note(
            AnnotationDraft::read(cmd, q, q, PlanRef::empty(), PlanRef::empty())
                .map_or(null_mut(), |draft| draft.install()),
            cmd == TEXT_TOOL || cmd == NOTE_MARK,
            cmd == TEXT_TOOL,
        );
        return true;
    }
    if cmd == NOTE_LABEL {
        let mut target: *mut Json = pick(p);
        if target.is_null() {
            target = room_at_point(p);
        }
        if target.is_null()
            || strcmp(
                entity_group(plan(), target),
                c"annotations".as_ptr().cast_mut(),
            ) == 0
            || strcmp(
                entity_group(plan(), target),
                c"dimensions".as_ptr().cast_mut(),
            ) == 0
        {
            notice(wide_ptr!(
                "Click a wall, door, window, room or other plan object first."
            ));
            return true;
        }
        unset(opts, c"room".as_ptr().cast_mut());
        if automatic_room(target) {
            setnum(opts, c"room".as_ptr().cast_mut(), room_index(target) as f64);
        }
        setstr(opts, c"target".as_ptr().cast_mut(), id(target));
        setstr(
            opts,
            c"group".as_ptr().cast_mut(),
            entity_group(plan(), target),
        );
    }
    setpt(opts, c"press".as_ptr().cast_mut(), p);
    setpt(opts, c"from".as_ptr().cast_mut(), q);
    return false;
}

#[no_mangle]
pub unsafe extern "C" fn note_draw(mut a: V, mut b: V) -> bool {
    let cmd: i32 = app().variant.get();
    if !note_body(cmd) {
        return false;
    }
    let opts: *mut Json = app().tool_options.get();
    let second: bool = flag(opts, c"second".as_ptr().cast_mut());
    let press: V = if !get(opts, c"press".as_ptr().cast_mut()).is_null() {
        pt(opts, c"press".as_ptr().cast_mut())
    } else {
        a
    };
    let click: bool = !second
        && dist(
            press,
            if !get(opts, c"press".as_ptr().cast_mut()).is_null() {
                app().mouse.get()
            } else {
                b
            },
        ) * tool_zoom()
            <= 6.0f64;
    unset(opts, c"press".as_ptr().cast_mut());
    unset(opts, c"from".as_ptr().cast_mut());
    if (cmd == NOTE_NORTH || cmd == NOTE_LABEL) && (click as i32) != 0 {
        setpt(opts, c"a".as_ptr().cast_mut(), a);
        setbool(opts, c"second".as_ptr().cast_mut(), true);
        redraw();
        return true;
    }
    unset(opts, c"second".as_ptr().cast_mut());
    if (click as i32) != 0 && (cmd == NOTE_CALLOUT || cmd == NOTE_FLAG || cmd == NOTE_RICH) {
        a = {
            let value = note_grid(press, app().press_keys.get());
            b = value;
            value
        };
    }
    let target: *mut Json = if cmd == NOTE_LABEL {
        label_item(true)
    } else {
        null_mut::<Json>()
    };
    if cmd == NOTE_LABEL {
        unset(opts, c"room".as_ptr().cast_mut());
        unset(opts, c"target".as_ptr().cast_mut());
        unset(opts, c"group".as_ptr().cast_mut());
    }
    let Some(draft) = AnnotationDraft::read(cmd, a, b, PlanRef::empty(), PlanRef::from_raw(target))
    else {
        return true;
    };
    let o = draft.install();
    if o.is_null() {
        return true;
    }
    if cmd == NOTE_CALLOUT || cmd == NOTE_FLAG {
        if !edit_fields(o) {
            erase(plan(), o);
            redraw();
            return true;
        }
    }
    finish_note(o, cmd == NOTE_RICH, true);
    return true;
}

/// # Safety
/// The active drawing, room cache, sketch and tool settings must stay
/// live on this editor thread until the detached draft is complete.
pub(crate) unsafe fn preview_annotation() -> Option<json::Owned> {
    if !editor_available() || rendering_copy() {
        return None;
    }
    let editor = app();
    let mut cmd = editor.variant.get();
    let options = unsafe { PlanRef::from_raw(editor.tool_options.get()) };
    let b = editor.end.get();
    let mut a = b;
    let mut target = PlanRef::empty();
    let mut points = None;
    if note_sketch() && !editor.sketch.get().is_null() {
        let sketch = unsafe { PlanRef::from_raw(editor.sketch.get()) };
        a = sketch.at(0).xy();
        let mut pts = sketch.duplicate()?;
        if cmd == NOTE_CLOUD
            && editor.drag.get() == DRAG_NOTE
            && fabs(b.x - a.x) > 6.
            && fabs(b.y - a.y) > 6.
        {
            for p in [v(b.x, a.y), b, v(a.x, b.y)] {
                pts.edit().append_owned(owned_point(p));
            }
        } else if dist(sketch.at(sketch.count() - 1).xy(), b) > 0.5 {
            pts.edit().append_owned(owned_point(b));
        }
        points = Some(pts);
        if cmd != NOTE_CLOUD {
            cmd = ARROW;
        }
    } else if note_body(cmd) {
        if cmd == NOTE_RICH {
            return None;
        }
        if !options.field(c"a").is_null() {
            a = options.point(c"a");
        } else if editor.drag.get() == 1 {
            a = editor.start.get();
        }
        if cmd == NOTE_LABEL {
            target = unsafe { PlanRef::from_raw(label_item(false)) };
        }
    } else if !matches!(cmd, NOTE_MARK | NOTE_POINT | NOTE_LIST) {
        return None;
    }
    let path = points.as_ref().map_or(PlanRef::empty(), |pts| pts.view());
    let mut draft = unsafe { AnnotationDraft::read(cmd, a, b, path, target) }?.preview();
    if draft.view().is(c"kind", c"callout") {
        draft.edit().set_text(c"text", c"1");
        draft.edit().set_text(c"lower", c"A-1");
    }
    if cmd == ARROW
        && (!options.text(c"attach").is_empty() || editor.variant.get() == NOTE_ADD_LEADER)
    {
        let head = draft.view().text(c"head").to_owned();
        draft.edit().set_text(c"tail", &head);
        draft.edit().set_text(c"head", c"none");
    }
    Some(draft)
}

/// # Safety
/// Only preview the editor's active sketch on its owning thread.
/// The caller takes ownership of the returned JSON tree.
#[no_mangle]
pub unsafe extern "C" fn note_preview() -> *mut Json {
    unsafe { preview_annotation() }.map_or(null_mut(), json::Owned::into_raw)
}

#[no_mangle]
pub unsafe extern "C" fn note_command(cmd: i32) -> bool {
    if cmd == NOTE_DEFAULTS {
        annotation_default_page(null_mut::<u16>());
    } else if cmd == NOTE_FIND {
        find_dialog();
    } else if cmd == NOTE_MACROS {
        manage_macros();
    } else if cmd == NOTE_STYLES || cmd == NOTE_TYPES {
        note_manager(cmd);
    } else if cmd == NOTE_INLINE {
        if !note_inline(app().sel.get()) {
            notice(wide_ptr!(
                "Select a text note or an annotation with a label first."
            ));
        }
    } else if cmd == NOTE_ADD_LEADER || cmd == NOTE_CLEAR_LEADERS {
        if !is(
            app().sel.get(),
            c"kind".as_ptr().cast_mut(),
            c"text".as_ptr().cast_mut(),
        ) {
            notice(wide_ptr!("Select the text to attach a leader to."));
        } else if cmd == NOTE_CLEAR_LEADERS {
            unset(app().sel.get(), c"leaders".as_ptr().cast_mut());
            changed(true);
        } else {
            let opts: *mut Json = node(OBJECT);
            setstr(opts, c"id".as_ptr().cast_mut(), id(app().sel.get()));
            start_sketch(LINE_TOOL, cmd, false, Some(finish_note_sketch), opts);
        }
    } else if cmd == NOTE_CLOUD || cmd == NOTE_LEADER || cmd == ARROW {
        start_sketch(
            if cmd == NOTE_CLOUD { RECT_TOOL } else { ARROW },
            cmd,
            cmd == NOTE_CLOUD,
            Some(finish_note_sketch),
            node(OBJECT),
        );
    } else if cmd == TEXT_TOOL || cmd == NOTE_MARK || cmd == NOTE_POINT || cmd == NOTE_LIST {
        start_variant(TEXT_TOOL, cmd, node(OBJECT));
    } else if note_body(cmd) {
        start_variant(
            if cmd == NOTE_RICH {
                RECT_TOOL
            } else {
                LINE_TOOL
            },
            cmd,
            node(OBJECT),
        );
    } else {
        return false;
    }
    return true;
}

#[cfg(test)]
mod inline_tests {
    use super::*;

    #[test]
    fn note_text_round_trips_and_rejects_broken_surrogates() {
        let mut text = multiline_text(c"a\nb\r\nc\r\u{1f3e0}", 9).unwrap();
        assert_eq!(text.pop(), Some(0));
        assert_eq!(String::from_utf16(&text).unwrap(), "a\r\nb\r\nc\r\u{1f3e0}");
        assert_eq!(
            note_value(&text, c"text").unwrap().as_c_str(),
            c"a\nb\nc\r\u{1f3e0}"
        );
        assert_eq!(note_value(&[0xd800], c"note"), Err(NoteError::Invalid));
        assert_eq!(note_value(&[9, 32, 13, 10], c"note"), Err(NoteError::Empty));
        assert!(note_value(&[], c"cloud").is_ok());
        assert!(multiline_text(c"\u{1f3e0}", 1).is_none());
    }

    #[test]
    fn section_limit_counts_bytes_and_editor_limit_counts_utf16() {
        assert!(note_value(&vec![0xe9; 2048], c"section-text").is_ok());
        assert_eq!(
            note_value(&vec![0xe9; 2049], c"section-text"),
            Err(NoteError::SectionLimit)
        );
        let max = NOTE_MAX_TEXT as usize;
        assert!(note_value(&vec![0xe9; max], c"text").is_ok());
        assert_eq!(
            note_value(&vec![0xe9; max + 1], c"text"),
            Err(NoteError::Invalid)
        );
    }

    #[test]
    fn a_cancelled_note_leaves_the_original_alone_and_ok_commits_once() {
        let mut original = json::Owned::from_bytes(
            br#"{"kind":"text","text":"first","color":"black","bold":true,"other":7}"#,
        )
        .unwrap();
        let styles =
            json::Owned::from_bytes(br#"[{"name":"Title","id":"heading","size":10,"bold":true}]"#)
                .unwrap();
        let ed = InlineEditor::new(original.view(), styles.view(), Some(0), true).unwrap();
        std::mem::drop(styles);
        assert!(!ed.commit(original.edit()));
        assert_eq!(original.view().text(c"text"), c"first");
        ed.dirty_style.set(true);
        ed.change.set(Some(NoteChange {
            text: c"new".to_owned(),
            style: 0,
            align: 2,
            flags: [true, true, false],
        }));
        assert!(ed.commit(original.edit()));
        assert!(!ed.commit(original.edit()));
        assert_eq!(ed.note.view().text(c"text"), c"first");
        let note = original.view();
        assert_eq!(note.text(c"text"), c"new");
        assert!(note.is(c"style", c"heading") && note.is(c"align", c"right"));
        assert!(note.field(c"color").is_null() && note.field(c"bold").is_null());
        assert!(note.flag(c"italic"));
        assert_eq!((note.num(c"other"), note.num(c"size")), (7.0, 10.0));
    }
}
