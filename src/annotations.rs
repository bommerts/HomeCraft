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

/// Global definitions are immutable. Per-drawing entries are owned by
/// the drawing or the macro dialog's detached list.
const GLOBAL_MACROS: [(&CStr, &CStr); 11] = [
    (c"date", c"Date"),
    (c"date.short", c"Short date"),
    (c"date.long", c"Long date"),
    (c"time", c"Time"),
    (c"file", c"Plan file name"),
    (c"floor_name", c"Floor name"),
    (c"degree", c"Degree symbol"),
    (c"plus_minus", c"Plus or minus symbol"),
    (c"diameter", c"Diameter symbol"),
    (c"centerline", c"Centerline symbol"),
    (c"squared", c"Squared symbol"),
];

const PAGE_MACROS: [&CStr; 15] = [
    c"page",
    c"numpages",
    c"sheet_name",
    c"sheet_number",
    c"scale",
    c"project",
    c"address",
    c"client",
    c"designer",
    c"company",
    c"phone",
    c"date",
    c"revision",
    c"notes",
    c"today",
];

fn macro_token_text(name: &CStr) -> CString {
    bounded_label(&[c"%", name, c"%"], 259)
}

struct MacroChoices {
    rows: Vec<ListChoice>,
    tokens: Vec<CString>,
}

impl MacroChoices {
    fn read(
        drawing: PlanRef<'_>,
        level: &CStr,
        note: Option<PlanRef<'_>>,
        custom: PlanRef<'_>,
        skip: Option<&CStr>,
    ) -> Self {
        let mut rows = Vec::new();
        let mut tokens = Vec::new();
        let mut add = |token: CString, hint: &CStr| {
            rows.push(ListChoice::new(&token, hint, tokens.len() as i32, true));
            tokens.push(token);
        };
        let sheet = note.is_some_and(|o| {
            o.is(c"kind", c"text")
                && !o.field(c"fontSize").is_null()
                && o.field(c"levelId").is_null()
        });
        if sheet {
            for name in PAGE_MACROS {
                add(macro_token_text(name), c"Filled in on each printed page");
            }
        } else {
            let level = note.map_or(level, |n| n.text(c"levelId"));
            let names = GLOBAL_MACROS
                .iter()
                .map(|&(name, _)| name)
                .chain(custom.children().map(|e| e.text(c"name")));
            for name in names {
                if skip == Some(name) || !valid_macro_name(name.to_bytes()) {
                    continue;
                }
                let token = macro_token_text(name);
                let hint = expanded_with(drawing, level, &token, custom);
                add(token, &hint);
            }
        }
        Self { rows, tokens }
    }

    /// # Safety
    /// Both supported dialogs have a Unicode multiline editor at ID 16.
    /// The choice list owns every label before entering the modal loop.
    unsafe fn insert(self, window: DialogWindow<'_>) {
        if !window.is_live() {
            return;
        }
        let prompt = ChoicePrompt::new(
            wide_str!("Insert Text Macro"),
            self.rows,
            0,
            wide_str!("Insert"),
        );
        let index = unsafe { prompt.show(window.handle) };
        if let Some(token) = usize::try_from(index).ok().and_then(|i| self.tokens.get(i)) {
            let mut label = [0u16; 260];
            write_wide(&mut label, token);
            unsafe {
                window.insert_text(16, &label);
            }
        }
        window.focus_edit(16, false);
    }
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

fn read_note_value(window: DialogWindow<'_>, kind: &CStr) -> Option<CString> {
    // One extra unit distinguishes text that exceeds the edit limit
    // even when a programmatic WM_SETTEXT bypassed the control settings.
    let mut buf = vec![0u16; 2 * NOTE_MAX_TEXT as usize + 2];
    let text = window.read_child(16, &mut buf)?;
    let error: &[u16] = match note_value(text, kind) {
        Ok(value) => return Some(value),
        Err(NoteError::Empty) => wide_str!("Enter some text or choose Cancel."),
        Err(NoteError::SectionLimit) => wide_str!("Section text is limited to 4,096 UTF-8 bytes."),
        Err(NoteError::Invalid) => wide_str!("Text is too long or contains an invalid character."),
    };
    window.child_text(17, error);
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
    let Some(value) = multiline_text(value, NOTE_MAX_TEXT as usize) else {
        EndDialog(h, -2);
        return 1;
    };
    if !window.try_child_text(16, &value) {
        if window.is_live() {
            EndDialog(h, -2);
        }
        return 1;
    }
    if input.is_null() || GetDlgItem(h, 16) != input {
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
            let Some(text) = read_note_value(window, ed.note.view().text(c"kind")) else {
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
        15 => {
            let drawing = unsafe { PlanRef::from_raw(plan()) };
            let level = drawing.field(c"levels").at(app().level.get()).id();
            let choices = MacroChoices::read(
                drawing,
                level,
                Some(ed.note.view()),
                drawing.settings().field(c"textMacros"),
                None,
            );
            unsafe {
                choices.insert(window);
            }
        }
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

const MAX_MACROS: i32 = 1024;
struct MacroBook {
    macros: json::Owned,
    original: u64,
    annotations: Option<(u64, json::Owned)>,
    dirty: bool,
}

impl MacroBook {
    fn read(drawing: PlanRef<'_>) -> Option<Self> {
        let source = drawing.settings().field(c"textMacros");
        if source.count() > MAX_MACROS {
            return None;
        }
        let macros = if source.kind() == ARRAY {
            source.duplicate()?
        } else {
            json::Owned::empty_array()
        };
        Some(Self {
            macros,
            original: source.stamp(0),
            annotations: None,
            dirty: false,
        })
    }

    fn known(&self, skip: Option<i32>, name: &CStr) -> bool {
        GLOBAL_MACROS.iter().any(|&(key, _)| key == name)
            || self
                .macros
                .view()
                .children()
                .enumerate()
                .any(|(index, item)| Some(index as i32) != skip && item.is(c"name", name))
    }

    fn next_name(&self, source: PlanRef<'_>) -> CString {
        let base = source.text(c"name");
        let prefix = if !source.is_null() && valid_macro_name(base.to_bytes()) {
            // Valid names contain ASCII only.
            let name = base.to_str().unwrap_or("macro");
            &name[..name.len().min(240)]
        } else {
            "macro"
        };
        let mut n = if source.is_null() { 1 } else { 2 };
        loop {
            let name = CString::new(format!("{prefix}_{n}")).unwrap_or_default();
            if !self.known(None, &name) {
                return name;
            }
            n += 1;
        }
    }

    fn draft(&self, command: i32, selected: Option<i32>) -> Option<MacroDraft> {
        let list = self.macros.view();
        if command != 16 && list.count() >= MAX_MACROS {
            return None;
        }
        let source = if command == 15 {
            PlanRef::empty()
        } else {
            list.at(selected?)
        };
        if command != 15 && source.is_null() {
            return None;
        }
        let mut item = source.duplicate().unwrap_or_else(json::Owned::empty_object);
        if command != 16 {
            item.edit().set_text(c"name", &self.next_name(source));
        }
        Some(MacroDraft {
            item,
            index: if command == 16 { selected } else { None },
            duplicate: command == 17,
        })
    }

    fn save(
        &mut self,
        drawing: PlanRef<'_>,
        draft: &MacroDraft,
        name: &CStr,
        value: &CStr,
    ) -> Option<i32> {
        let mut entry = draft.item.view().duplicate()?;
        entry.edit().set_text(c"value", value);
        entry.edit().set_text(c"name", name);
        let index = if let Some(index) = draft.index {
            let previous = self.macros.edit().exchange(index, entry)?;
            let old = previous.view().text(c"name");
            if old != name && valid_macro_name(old.to_bytes()) {
                let (_, notes) = self.annotations.get_or_insert_with(|| {
                    let source = drawing.field(c"annotations");
                    (
                        source.stamp(0),
                        source.duplicate().unwrap_or_else(json::Owned::empty_array),
                    )
                });
                if !rename_references(notes.edit(), self.macros.edit(), old, name) {
                    // No fields have been applied. Restore the original row
                    // and keep the edit dialog open for a shorter name.
                    self.macros.edit().exchange(index, previous);
                    return None;
                }
            }
            index
        } else {
            let index = self.macros.view().count();
            if index >= MAX_MACROS || !self.macros.edit().append_owned(entry) {
                return None;
            }
            index
        };
        self.dirty = true;
        Some(index)
    }

    fn commit(self, mut drawing: PlanEdit<'_>) -> bool {
        let settings = drawing.view().settings();
        if !self.dirty
            || settings.kind() != OBJECT
            || settings.field(c"textMacros").stamp(0) != self.original
        {
            return false;
        }
        let old = drawing.view().field(c"annotations");
        if self
            .annotations
            .as_ref()
            .is_some_and(|(stamp, _)| old.stamp(0) != *stamp)
        {
            return false;
        }
        let mut settings = drawing.field(c"settings");
        if self.macros.view().count() != 0 {
            settings.replace(c"textMacros", self.macros);
        } else {
            settings.unset(c"textMacros");
        }
        if let Some((_, updated)) = self.annotations {
            // Keep annotation identities and selection intact. Only fields
            // containing renamed references can differ in this draft.
            let mut notes = drawing.field(c"annotations");
            for (i, src) in updated.view().children().enumerate() {
                let mut dest = notes.at(i as i32);
                for key in MACRO_FIELDS {
                    if !src.field(key).is_null() && src.text(key) != dest.view().text(key) {
                        dest.set_text(key, src.text(key));
                    }
                }
            }
        }
        true
    }
}

struct MacroDraft {
    item: json::Owned,
    index: Option<i32>,
    duplicate: bool,
}

fn checked_macro_name(text: &[u16]) -> Option<CString> {
    let start = text.iter().position(|&c| !wide_space(c))?;
    let end = text.iter().rposition(|&c| !wide_space(c))? + 1;
    let name = String::from_utf16(&text[start..end]).ok()?;
    if !valid_macro_name(name.as_bytes()) {
        return None;
    }
    CString::new(name).ok()
}

struct MacroEditor {
    mark: DrawingMark,
    book: MacroBook,
    draft: MacroDraft,
    saved: Option<i32>,
    too_long: bool,
}

impl MacroEditor {
    fn initialize(&mut self, window: DialogWindow<'_>) {
        window.title(if self.draft.index.is_some() {
            wide_str!("Edit Text Macro")
        } else if self.draft.duplicate {
            wide_str!("Copy Text Macro")
        } else {
            wide_str!("New Text Macro")
        });
        let draft = self.draft.item.view();
        let mut name = [0u16; 256];
        write_wide(&mut name, draft.text(c"name"));
        window.edit_limit(10, 256);
        if !window.try_child_text(10, &name) {
            window.end(false);
            return;
        }
        window.edit_limit(16, (NOTE_MAX_TEXT * 2) as u16);
        let Some(value) = multiline_text(draft.text(c"value"), NOTE_MAX_TEXT as usize) else {
            self.too_long = true;
            window.end(false);
            return;
        };
        if !window.try_child_text(16, &value) {
            self.too_long = true;
            window.end(false);
            return;
        }
        window.child_text(17,wide_str!("Use %name% in plan text and other macros. Renaming a macro updates its uses throughout the plan."));
    }

    /// # Safety
    /// Called by the modal editor on the active drawing's owning thread.
    unsafe fn accept(&mut self, window: DialogWindow<'_>) {
        let mut units = [0u16; 258];
        let name = window
            .read_child(10, &mut units)
            .filter(|s| s.len() <= 256)
            .and_then(checked_macro_name);
        let error: Option<&[u16]> = match name.as_deref() {
            None => Some(wide_str!("Start with a letter or underscore. Use letters, numbers, dots and underscores, up to 255 characters.")),
            Some(key) if self.book.known(self.draft.index, key) => { Some(wide_str!("A macro already uses that name.")) },
            _ => None,
        };
        if let Some(error) = error {
            window.child_text(17, error);
            window.focus_edit(10, true);
            return;
        }
        let Some(name) = name else {
            return;
        };
        let Some(value) = read_note_value(window, c"") else {
            return;
        };
        if !window.is_live() || !self.mark.current() {
            window.end(false);
            return;
        }
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        self.saved = self.book.save(drawing, &self.draft, &name, &value);
        if self.saved.is_some() {
            window.end(true);
        } else {
            window.child_text(
                17,
                wide_str!("This name makes a reference too long. Try a shorter name."),
            );
        }
    }

    /// # Safety
    /// The dialog registration owns this edit. No references into the
    /// active drawing may be held while asking Windows for a choice.
    unsafe fn message(&mut self, window: DialogWindow<'_>, msg: u32, wp: u64, _lp: i64) -> i64 {
        if !matches!(msg, 272 | 273) || !window.is_live() {
            return 0;
        }
        if !self.mark.current() {
            window.end(false);
            return 1;
        }
        if msg == 272 {
            self.initialize(window);
            return 1;
        }
        match wp & 0xffff {
            2 => window.end(false),
            15 => {
                let list = self.book.macros.view();
                let skip = self.draft.index.map(|i| list.at(i).text(c"name"));
                let drawing = unsafe { PlanRef::from_raw(plan()) };
                let level = drawing.field(c"levels").at(app().level.get()).id();
                let choices = MacroChoices::read(drawing, level, None, list, skip);
                unsafe {
                    choices.insert(window);
                }
            }
            1 => unsafe {
                self.accept(window);
            },
            _ => return 0,
        }
        1
    }
}

struct MacroManager {
    mark: DrawingMark,
    book: Option<MacroBook>,
    generation: u32,
    global: bool,
}

impl MacroManager {
    fn selected(&self, list: TextList<'_>) -> Option<i32> {
        let count = if self.global {
            GLOBAL_MACROS.len()
        } else {
            self.book.as_ref()?.macros.view().count() as usize
        };
        list.selected(self.generation, count).map(|i| i as i32)
    }

    /// # Safety
    /// The macro manager is running on the current drawing's thread.
    unsafe fn preview(&self, window: DialogWindow<'_>, list: TextList<'_>) {
        let Some(book) = &self.book else {
            return;
        };
        let values = book.macros.view();
        let room = values.count() < MAX_MACROS;
        let entry = self.selected(list).and_then(|index| {
            if self.global {
                GLOBAL_MACROS.get(index as usize).copied()
            } else {
                let m = values.at(index);
                (!m.is_null()).then(|| (m.text(c"name"), m.text(c"value")))
            }
        });
        if !self.mark.current() || !window.is_live() {
            window.end(false);
            return;
        }
        let preview = entry.map(|(name, value)| {
            let drawing = unsafe { PlanRef::from_raw(plan()) };
            let level = drawing.field(c"levels").at(app().level.get()).id();
            let custom = if self.global {
                PlanRef::empty()
            } else {
                values
            };
            let expanded = expanded_with(drawing, level, &macro_token_text(name), custom);
            let body = multiline_text(value, NOTE_MAX_TEXT as usize)
                .unwrap_or_else(|| dialog_label("Value exceeds the text editor limit."));
            let expanded = multiline_text(&expanded, 4 * NOTE_MAX_TEXT as usize)
                .unwrap_or_else(|| dialog_label("Value exceeds the preview limit."));
            (body, expanded)
        });
        let valid = preview.is_some();
        window.enable_child(15, !self.global && room);
        window.enable_child(16, !self.global && valid);
        window.enable_child(17, !self.global && valid && room);
        window.enable_child(18, !self.global && valid);
        window.child_text(
            12,
            if self.global {
                wide_str!("Description")
            } else {
                wide_str!("Macro value")
            },
        );
        if let Some((value, expanded)) = preview {
            window.child_text(13, &value);
            window.child_text(14, &expanded);
        } else {
            window.child_text(13, wide_str!("Choose New to create a text macro."));
            window.child_text(14, wide_str!(""));
        }
    }

    /// # Safety
    /// This is the live list box in the manager. The registration owns
    /// the draft through all notifications emitted by the control.
    unsafe fn fill(&mut self, window: DialogWindow<'_>, list: TextList<'_>, selected: Option<i32>) {
        let Some(book) = &self.book else {
            return;
        };
        let Some(next) = self.generation.checked_add(1) else {
            window.end(false);
            return;
        };
        self.generation = next;
        let label = |name: &CStr| {
            let mut buf = [0u16; 256];
            write_wide(&mut buf, name);
            if buf[0] == 0 {
                write_wide(&mut buf, c"(Unnamed)");
            }
            buf
        };
        let names: Vec<_> = if self.global {
            GLOBAL_MACROS.iter().map(|&(name, _)| label(name)).collect()
        } else {
            book.macros
                .view()
                .children()
                .map(|e| label(e.text(c"name")))
                .collect()
        };
        let selected = selected.and_then(|s| usize::try_from(s).ok());
        if list
            .refill(names.iter().map(|name| name.as_slice()), next, selected)
            .is_none()
        {
            window.end(false);
            return;
        }
        unsafe {
            self.preview(window, list);
        }
    }

    /// # Safety
    /// Transfer the book to the nested form. Parent messages cannot
    /// inspect or mutate it while that form is active.
    unsafe fn edit(&mut self, window: DialogWindow<'_>, list: TextList<'_>, command: i32) {
        let selected = self.selected(list);
        let Some(draft) = self.book.as_ref().and_then(|b| b.draft(command, selected)) else {
            return;
        };
        if !window.is_live() {
            return;
        }
        let Some(book) = self.book.take() else {
            return;
        };
        let editor = MacroEditor {
            mark: self.mark,
            book,
            draft,
            saved: None,
            too_long: false,
        };
        let (result, editor) =
            unsafe { run_form(window.handle, 232, editor, MacroEditor::message) };
        self.book = Some(editor.book);
        if !window.is_live() {
            return;
        }
        if !self.mark.current() {
            window.end(false);
            return;
        }
        if editor.too_long {
            unsafe {
                notice(wide_ptr!("This macro is too long to edit."));
            }
        }
        if result == 1 && editor.saved.is_some() {
            unsafe {
                self.fill(window, list, editor.saved);
            }
        }
    }

    /// # Safety
    /// Use with dialog 231 and its single-selection Unicode string list.
    unsafe fn message(&mut self, window: DialogWindow<'_>, msg: u32, wp: u64, _lp: i64) -> i64 {
        if !matches!(msg, 272 | 273) || !window.is_live() {
            return 0;
        }
        if !self.mark.current() {
            window.end(false);
            return 1;
        }
        let Some(list) = (unsafe { TextList::attach(window, 11) }) else {
            window.end(false);
            return 1;
        };
        if msg == 272 {
            let titles: [&[u16]; 2] = [wide_str!("User Defined"), wide_str!("Global")];
            if window.combo(10, titles, 0).is_none() {
                window.end(false);
                return 1;
            }
            unsafe {
                self.fill(window, list, None);
            }
            return 1;
        }
        let mut cmd = (wp & 0xffff) as i32;
        let code = (wp >> 16) & 0xffff;
        if cmd == 11 && code == 2 {
            cmd = 16;
        }
        match cmd {
            1 | 2 => window.end(cmd == 1),
            9 => unsafe {
                native_prompt(window.handle,wide_ptr!("Type %name% in text, a callout, a marker or a note to display a macro's current value. User Defined macros are saved with the plan. Global macros include dates, file names, floor names and symbols. Select a macro to see its expansion before inserting it."),wide_ptr!("Help for Text Macro Management"),64);
            },
            10 if code == 1 => {
                self.global = window.combo_index(10) == Some(1);
                unsafe {
                    self.fill(window, list, None);
                }
            }
            11 if code == 1 => unsafe {
                self.preview(window, list);
            },
            15..=17 if !self.global => unsafe {
                self.edit(window, list, cmd);
            },
            18 if !self.global => {
                if let (Some(i), Some(book)) = (self.selected(list), &mut self.book) {
                    book.macros.edit().remove(i);
                    book.dirty = true;
                    unsafe {
                        self.fill(window, list, Some(i));
                    }
                }
            }
            _ => return 0,
        }
        1
    }
}

/// # Safety
/// The editor owns the active plan. Reacquire it after the modal loop,
/// then compare its revision and affected fields before committing.
unsafe fn manage_macros() {
    let Some(mark) = DrawingMark::capture() else {
        return;
    };
    let Some(book) = MacroBook::read(unsafe { PlanRef::from_raw(plan()) }) else {
        unsafe {
            notice(wide_ptr!("This plan exceeds the 1,024 macro editor limit."));
        }
        return;
    };
    let manager = MacroManager {
        mark,
        book: Some(book),
        generation: 0,
        global: false,
    };
    let (result, manager) =
        unsafe { run_form(app().main.get(), 231, manager, MacroManager::message) };
    if result != 1 || !mark.current() {
        return;
    }
    if let Some(book) = manager.book {
        if book.commit(unsafe { PlanEdit::from_raw(plan()) }) {
            unsafe {
                changed(true);
            }
        }
    }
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

#[derive(Clone, Copy)]
struct SearchTarget {
    group: &'static CStr,
    row: DrawingRow,
}

impl SearchTarget {
    fn capture(drawing: PlanRef<'_>, hit: &TextHit<'_>) -> Option<Self> {
        if !selectable_text(hit.group) {
            return None;
        }
        let group = entity_group_name(hit.group)?;
        let row = DrawingRow::capture(drawing, group, hit.item.as_ptr().cast_mut())?;
        Some(Self { group, row })
    }

    fn resolve<'a>(self, drawing: PlanRef<'a>) -> Option<PlanRef<'a>> {
        let i = self.row.locate(drawing)?;
        Some(drawing.field(self.group).at(i))
    }

    /// # Safety
    /// The active editor is available. Moving floors can run callbacks,
    /// so reacquire the target afterwards before making it the selection.
    unsafe fn reveal(mut self) {
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        let Some(item) = self.resolve(drawing) else {
            return;
        };
        let level = item.text(c"levelId");
        let current = app().level.get();
        let floor = drawing
            .field(c"levels")
            .children()
            .enumerate()
            .find(|(i, floor)| *i as i32 != current && floor.id() == level)
            .map(|(i, _)| i as i32);
        if let Some(index) = floor {
            self.row = self.row.on_floor(index);
            unsafe {
                change_floor(index);
            }
        }
        let Some(item) = self.resolve(unsafe { PlanRef::from_raw(plan()) }) else {
            return;
        };
        let item = item.as_ptr().cast_mut();
        if !unsafe { item_locked(item) } {
            unsafe {
                select_one(item);
                zoom_to_selection();
            }
        }
    }
}

fn dialog_label(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn search_snippet(value: &CStr) -> Vec<u16> {
    let mut buf = [0u16; 512];
    write_wide_label(&mut buf, value);
    wide_content(&buf)
        .iter()
        .map(|&u| if wide_space(u) { 32 } else { u })
        .chain([0])
        .collect()
}

struct SearchRow {
    cells: [Vec<u16>; 5],
    target: Option<SearchTarget>,
}

impl SearchRow {
    fn read(drawing: PlanRef<'_>, hit: TextHit<'_>) -> Self {
        let level = drawing.field(c"levels").find_id(hit.item.text(c"levelId"));
        let mut group = [0u16; 128];
        let mut field = [0u16; 128];
        write_wide(&mut group, kind_for_object(hit.group, hit.item));
        write_wide(&mut field, hit.field);
        let floor = if level.is_null() {
            c"All"
        } else {
            level.text(c"name")
        };
        Self {
            target: SearchTarget::capture(drawing, &hit),
            cells: [
                search_snippet(hit.value),
                group.to_vec(),
                field.to_vec(),
                search_snippet(floor),
                dialog_label(&hit.occurrences.to_string()),
            ],
        }
    }
}

enum SearchAction {
    Pick(SearchTarget),
    Scan { query: TextQuery, replace: bool },
}

struct FindPlanText {
    mark: DrawingMark,
    options: json::Owned,
    matches: i32,
    targets: Vec<Option<SearchTarget>>,
    generation: u32,
    pending: bool,
    action: Option<SearchAction>,
}

impl FindPlanText {
    fn new(mark: DrawingMark) -> Self {
        Self {
            mark,
            options: json::Owned::empty_object(),
            matches: 0,
            targets: Vec::new(),
            generation: 0,
            pending: false,
            action: None,
        }
    }

    fn selected(&self, list: ReportList<'_>) -> Option<usize> {
        if self.pending {
            return None;
        }
        let row = list.selected()?;
        control_index(list.tag(row)?, self.generation, self.targets.len())
    }
    fn buttons(&self, window: DialogWindow<'_>, list: ReportList<'_>) {
        window.enable_child(18, self.selected(list).is_some());
        for id in [1, 19] {
            window.enable_child(id, self.pending || self.matches > 0);
        }
    }

    fn level<'a>(&self, drawing: PlanRef<'a>) -> Option<&'a CStr> {
        (!self.options.view().flag(c"all"))
            .then(|| drawing.field(c"levels").at(app().level.get()).id())
    }

    /// # Safety
    /// Use only inside the editor dialog. Read the complete result set
    /// before sending any messages that can reenter the editor.
    unsafe fn refresh(&mut self, window: DialogWindow<'_>, list: ReportList<'_>) {
        self.pending = false;
        window.stop_timer(1);
        let mut opts = self.options.edit();
        for (id, key) in [
            (13, c"matchCase"),
            (14, c"whole"),
            (15, c"all"),
            (16, c"names"),
        ] {
            opts.set_flag(key, window.checked(id));
        }
        let find = window.read_exact_child(11, &mut [0u16; 1025]);
        opts.set_text(c"find", find.as_deref().unwrap_or_default());
        if !self.mark.current() || !window.is_live() {
            window.end(false);
            return;
        }
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        let result = text_matches(drawing, self.options.view(), self.level(drawing));
        self.matches = result.matches;
        let rows: Vec<_> = result
            .visible
            .into_iter()
            .map(|hit| SearchRow::read(drawing, hit))
            .collect();
        let message = if find.is_none() {
            "Enter a valid search phrase.".to_owned()
        } else if self.options.view().text(c"find").is_empty() {
            "Type the text to find.".to_owned()
        } else if result.fields == 0 {
            "No matches found.".to_owned()
        } else if result.fields > VISIBLE_TEXT_FIELDS as i32 {
            format!(
                "{} matches. Showing the first {} fields. Replace All includes all matches.",
                self.matches, VISIBLE_TEXT_FIELDS
            )
        } else {
            format!(
                "{} match{}. Double-click a result to find it in the plan.",
                self.matches,
                if self.matches == 1 { "" } else { "es" }
            )
        };
        self.targets.clear();
        let Some(next) = self.generation.checked_add(1) else {
            window.end(false);
            return;
        };
        self.generation = next;
        {
            let Some(_redraw) = list.refill() else {
                return;
            };
            for row in rows {
                let Some(tag) = control_tag(self.generation, self.targets.len()) else {
                    break;
                };
                if list
                    .insert(row.cells.each_ref().map(Vec::as_slice), tag)
                    .is_some()
                {
                    self.targets.push(row.target);
                }
            }
        }
        window.child_text(17, &dialog_label(&message));
        self.buttons(window, list);
    }

    /// # Safety
    /// This is a message from the registered Find and Replace dialog.
    unsafe fn accept(&mut self, window: DialogWindow<'_>, list: ReportList<'_>, command: i32) {
        if self.pending {
            unsafe {
                self.refresh(window, list);
            }
        }
        if !self.mark.current() || !window.is_live() {
            window.end(false);
            return;
        }
        if self.matches == 0 {
            return;
        }
        let action = if command == 18 {
            let Some(index) = self.selected(list) else {
                return;
            };
            let Some(target) = self.targets.get(index).copied().flatten() else {
                window.child_text(17, wide_str!("That text is not drawn in the plan."));
                return;
            };
            let Some(item) = target.resolve(unsafe { PlanRef::from_raw(plan()) }) else {
                unsafe {
                    self.refresh(window, list);
                }
                return;
            };
            if unsafe { item_locked(item.as_ptr().cast_mut()) } {
                window.child_text(17, wide_str!("Unlock this layer to select the object."));
                return;
            }
            SearchAction::Pick(target)
        } else {
            let replace = command == 19;
            if replace {
                let Some(text) = window.read_exact_child(12, &mut [0u16; 1025]) else {
                    window.child_text(17, wide_str!("Enter valid replacement text."));
                    return;
                };
                self.options.edit().set_text(c"repl", &text);
            }
            if !self.mark.current() {
                window.end(false);
                return;
            }
            let level = self.level(unsafe { PlanRef::from_raw(plan()) });
            let Some(query) = TextQuery::read(self.options.view(), level, replace) else {
                return;
            };
            SearchAction::Scan { query, replace }
        };
        self.action = Some(action);
        window.stop_timer(1);
        window.end(true);
    }

    /// # Safety
    /// Windows supplies the original message data from dialog 233. The
    /// list validates the sender and notification kind before using a row.
    unsafe fn message(&mut self, window: DialogWindow<'_>, msg: u32, wp: u64, lp: i64) -> i64 {
        if !matches!(msg, 272 | 273 | 275 | 78) || !window.is_live() {
            return 0;
        }
        if msg == 273 && wp & 0xffff == 2 {
            window.stop_timer(1);
            window.end(false);
            return 1;
        }
        if !self.mark.current() {
            window.end(false);
            return 1;
        }
        let Some(list) = (unsafe { ReportList::attach(window, 10) }) else {
            return 0;
        };
        match msg {
            272 => {
                list.configure_grid(false);
                list.columns(
                    [
                        wide_str!("Text"),
                        wide_str!("Object"),
                        wide_str!("Field"),
                        wide_str!("Floor"),
                        wide_str!("Hits"),
                    ],
                    [46, 16, 14, 17, 7],
                );
                window.check(16, true);
                window.edit_limit(11, 1024);
                window.edit_limit(12, 1024);
                unsafe {
                    self.refresh(window, list);
                }
            }
            275 if wp == 1 => unsafe {
                self.refresh(window, list);
            },
            78 => {
                match unsafe { list.event(wp, lp) } {
                    Some(ReportEvent::Changed) => self.buttons(window, list),
                    Some(ReportEvent::Click { twice: true, .. }) if !self.pending => unsafe {
                        self.accept(window, list, 18);
                    },
                    _ => {}
                }
                return 0;
            }
            273 => match (wp & 0xffff) as i32 {
                11 if (wp >> 16) & 0xffff == 768 => {
                    self.pending = true;
                    if window.restart_timer(1, 150) {
                        self.buttons(window, list);
                    } else {
                        unsafe {
                            self.refresh(window, list);
                        }
                    }
                }
                13..=16 => unsafe {
                    self.refresh(window, list);
                },
                cmd @ (1 | 18 | 19) => unsafe {
                    self.accept(window, list, cmd);
                },
                _ => return 0,
            },
            _ => return 0,
        }
        1
    }
}

/// # Safety
/// Called only by the editor command dispatcher. All callbacks are
/// scoped to the modal registration and see no borrowed plan values.
unsafe fn find_dialog() {
    let Some(mark) = DrawingMark::capture() else {
        return;
    };
    let (result, search) = unsafe {
        run_form(
            app().main.get(),
            233,
            FindPlanText::new(mark),
            FindPlanText::message,
        )
    };
    if result != 1 || !mark.current() {
        return;
    }
    let Some(action) = search.action else {
        return;
    };
    if !matches!(action, SearchAction::Scan { replace: true, .. }) {
        unsafe {
            cancel_drag();
        }
        if !mark.current() {
            return;
        }
        unsafe {
            show_view(PLAN_VIEW);
        }
        if !mark.current() {
            return;
        }
    }
    match action {
        SearchAction::Pick(target) => unsafe { target.reveal() },
        SearchAction::Scan { query, replace } => {
            let n = unsafe { query.run(plan(), !replace) };
            let suffix = if n == 1 { "" } else { "s" };
            let message = if n < 0 {
                "The replacement would exceed the text limit. No text was changed.".to_owned()
            } else if n == 0 {
                "No matches found.".to_owned()
            } else if replace {
                unsafe {
                    changed(true);
                }
                format!("Replaced {n} occurrence{suffix}.")
            } else {
                let count = selection_count();
                if count != 0 {
                    unsafe {
                        zoom_to_selection();
                    }
                }
                format!("Found {n} occurrence{suffix}. Selected {count} items on this floor.")
            };
            unsafe {
                notice(dialog_label(&message).as_mut_ptr());
            }
        }
    }
    unsafe {
        redraw();
        update_ui();
    }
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
    fn macro_names_are_trimmed_and_capped_before_lookup() {
        let name = |s: &str| checked_macro_name(&s.encode_utf16().collect::<Vec<_>>());
        assert_eq!(
            name(" \t location.unit_1  ").unwrap().as_c_str(),
            c"location.unit_1"
        );
        assert!(name(&"a".repeat(255)).is_some());
        for invalid in ["\n   \t", "9bad", "bad name", "mile²", &"a".repeat(256)] {
            assert!(name(invalid).is_none());
        }
        assert!(checked_macro_name(&[0xd801]).is_none());
        let book = MacroBook::read(PlanRef::empty()).unwrap();
        assert!(book.known(None, c"degree"));
        assert!(!book.known(None, c"Degree"));
    }

    #[test]
    fn macro_rename_can_retry_after_a_failed_exchange() {
        let mut p=json::Owned::from_bytes(br#"{"settings":{"textMacros":[{"name":"a","value":"first"},{"name":"b","value":"%a%"}]},"annotations":[{}]}"#).unwrap();
        let text = CString::new(format!("{}%a%", "X".repeat(NOTE_MAX_TEXT as usize - 3))).unwrap();
        p.edit()
            .field(c"annotations")
            .at(0)
            .set_text(c"text", &text);
        let before = p.view().stamp(0);
        let identity = p.view().field(c"annotations").at(0).as_ptr();
        let mut book = MacroBook::read(p.view()).unwrap();
        let draft = book.draft(16, Some(0)).unwrap();
        assert!(book.save(p.view(), &draft, c"longer", c"changed").is_none());
        assert_eq!(book.macros.view().at(0).text(c"value"), c"first");
        assert_eq!(book.macros.view().at(1).text(c"value"), c"%a%");
        assert_eq!(book.save(p.view(), &draft, c"x", c"second"), Some(0));
        assert_eq!(p.view().stamp(0), before);
        assert!(book.commit(p.edit()));
        let macros = p.view().settings().field(c"textMacros");
        let note = p.view().field(c"annotations").at(0);
        assert_eq!(macros.at(0).text(c"name"), c"x");
        assert_eq!(macros.at(1).text(c"value"), c"%x%");
        assert_eq!(note.as_ptr(), identity);
        assert!(note.text(c"text").to_bytes().ends_with(b"%x%"));
    }

    #[test]
    fn macro_book_rejects_concurrent_macro_or_annotation_edits() {
        for edit_macro in [false, true] {
            let mut p=json::Owned::from_bytes(br#"{"settings":{"textMacros":[{"name":"first","value":"A"}]},"annotations":[{"text":"%first%"}]}"#).unwrap();
            let mut book = MacroBook::read(p.view()).unwrap();
            let draft = book.draft(16, Some(0)).unwrap();
            assert_eq!(book.save(p.view(), &draft, c"second", c"B"), Some(0));
            if edit_macro {
                p.edit()
                    .field(c"settings")
                    .field(c"textMacros")
                    .at(0)
                    .set_text(c"value", c"C");
            } else {
                p.edit()
                    .field(c"annotations")
                    .at(0)
                    .set_text(c"text", c"fresh");
            }
            let stamp = p.view().stamp(0);
            assert!(!book.commit(p.edit()));
            assert_eq!(p.view().stamp(0), stamp);
        }
    }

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
