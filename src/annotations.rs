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
pub(crate) const GLOBAL_MACROS: [(&CStr, &CStr); 11] = [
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
            for row in custom.children().filter(|m| m.flag(smart_macros::LIVE)) {
                let name = row.text(c"name");
                let taken = PAGE_MACROS
                    .iter()
                    .any(|page| page.to_bytes().eq_ignore_ascii_case(name.to_bytes()));
                if skip == Some(name) || taken || !valid_macro_name(name.to_bytes()) {
                    continue;
                }
                let token = macro_token_text(name);
                add(token.clone(), &expanded_with(drawing, c"", &token, custom));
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
                let owner = note.unwrap_or(PlanRef::empty());
                let hint = expanded_for(drawing, level, &token, custom, owner);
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
/// The owner is a valid window or null. Read a live note on the editor
/// thread. A caller passing a detached draft or layout item retains it
/// exclusively until return. Plan annotations are resolved again on commit.
#[no_mangle]
pub unsafe extern "C" fn edit_note_text(owner: *mut c_void, o: *mut Json, in_place: bool) -> bool {
    if !on_editor_thread() || o.is_null() {
        return false;
    }
    let note = PlanRef::from_raw(o);
    let lib = PlanRef::from_raw(app().lib.get().data);
    let drawing = PlanRef::from_raw(plan());
    let mark = DrawingMark::capture();
    let target = DrawingRow::capture(drawing, c"annotations", o);
    let inputs = note_inputs(drawing, c"text");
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
    if result != 1 || !mark.is_none_or(DrawingMark::current) {
        return false;
    }
    if let Some(row) = target {
        // SAFETY: the modal loop has ended. Get the address from the live
        // plan and verify the note and its style sources before any change.
        let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
        let Some(index) = row.locate(drawing.view()) else {
            return false;
        };
        if editor.have_styles && inputs != note_inputs(drawing.view(), c"text") {
            return false;
        }
        editor.commit(drawing.field(c"annotations").at(index))
    } else {
        // SAFETY: the caller retains its detached draft or layout item.
        editor.commit(unsafe { PlanEdit::from_raw(o) })
    }
}

/// # Safety
/// Requires the editor's live drawing and library. The candidate is only
/// compared with the addresses of current annotations before use.
#[no_mangle]
pub unsafe extern "C" fn note_inline(o: *mut Json) -> bool {
    if !on_editor_thread() {
        return false;
    }
    let note = unsafe { PlanRef::from_raw(plan()) }
        .field(c"annotations")
        .resolve_child(o);
    if note.is_null() || matches!(note.text(c"kind").to_bytes(), b"north" | b"arrow") {
        return false;
    }
    if unsafe { edit_note_text(null_mut(), note.as_ptr().cast_mut(), true) } {
        unsafe {
            changed(true);
        }
    }
    true
}

// The same detail may be on several sheets. Link to the placed frame's
// stable ID so renumbering, reordering and relinking keep the callout live.
enum Destination<'a> {
    Sheet(usize, PlanRef<'a>, Option<PlanRef<'a>>),
    View(PlanRef<'a>),
    Missing,
}

fn destination<'a>(drawing: PlanRef<'a>, note: PlanRef<'_>) -> Option<Destination<'a>> {
    if !note.is(c"kind", c"callout") {
        return None;
    }
    let view = note.text(c"linkView");
    if !view.is_empty() {
        let row = drawing.field(c"layerSets").find_id(view);
        return Some(if row.is_null() {
            Destination::Missing
        } else {
            Destination::View(row)
        });
    }
    let frame = note.text(c"linkFrame");
    let page = note.text(c"linkPage");
    if frame.is_empty() && page.is_empty() {
        return None;
    }
    for (i, sheet) in drawing.property(c"layout.sheets").children().enumerate() {
        if !frame.is_empty() {
            let item = sheet.field(c"items").find_id(frame);
            if is_detail(item) {
                return Some(Destination::Sheet(i, sheet, Some(item)));
            }
        } else if sheet.id() == page {
            return Some(Destination::Sheet(i, sheet, None));
        }
    }
    Some(Destination::Missing)
}

fn page_label(index: usize, sheet: PlanRef<'_>) -> CString {
    let number = sheet.text(c"number");
    if number.is_empty() {
        CString::new((index + 1).to_string()).unwrap_or_default()
    } else {
        number.to_owned()
    }
}

pub(crate) fn callout_reference(
    drawing: PlanRef<'_>,
    note: PlanRef<'_>,
) -> Option<(CString, CString)> {
    match destination(drawing, note)? {
        Destination::Sheet(i, sheet, item) => {
            let number = item.map_or_else(CString::default, |row| {
                detail_number(row.text(c"detailNumber"))
            });
            Some((number, page_label(i, sheet)))
        }
        Destination::View(_) => None,
        Destination::Missing => Some((CString::default(), c"?".to_owned())),
    }
}

/// # Safety
/// Run after picking on the editor thread. Only owned IDs cross a view switch.
pub(crate) unsafe fn follow_callout() -> bool {
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let note = drawing.field(c"annotations").resolve_child(app().sel.get());
    match destination(drawing, note) {
        Some(Destination::Sheet(_, sheet, _)) => {
            let key = sheet.id().to_owned();
            unsafe { open_sheet_key(&key) }
        }
        Some(Destination::View(row)) => {
            let key = row.id().to_owned();
            unsafe { crate::browsers::activate_layer_set(&key) };
            true
        }
        _ => false,
    }
}

fn callout_choices(
    drawing: PlanRef<'_>,
    note: PlanRef<'_>,
    mut draft: PlanEdit<'_>,
) -> json::Owned {
    let mut rows = json::Owned::empty_array();
    rows.edit().append_owned(named_choice(c"", c"No link"));
    let mut selected = CString::default();
    let mut add = |field: &CStr, id: &CStr, label: &CStr| {
        if id.is_empty() {
            return;
        }
        let key = bounded_label(&[field, c"/", id], 1024);
        if key.count_bytes() != field.count_bytes() + 1 + id.count_bytes() {
            return;
        }
        if note.is(field, id) {
            selected = key.clone();
        }
        rows.edit().append_owned(named_choice(&key, label));
    };
    for view in drawing.field(c"layerSets").children() {
        add(
            c"linkView",
            view.id(),
            &bounded_label(&[c"Plan   ", view.text(c"name")], 240),
        );
    }
    for (i, sheet) in drawing.property(c"layout.sheets").children().enumerate() {
        let number = page_label(i, sheet);
        add(
            c"linkPage",
            sheet.id(),
            &bounded_label(&[&number, c"   ", sheet.text(c"name")], 240),
        );
        for item in sheet
            .field(c"items")
            .children()
            .filter(|&row| is_detail(row))
        {
            let label = bounded_label(
                &[
                    c"Detail   ",
                    item.text(c"detailNumber"),
                    c" / ",
                    &number,
                    c"   ",
                    item.text(c"title"),
                ],
                240,
            );
            add(c"linkFrame", item.id(), &label);
        }
    }
    if matches!(destination(drawing, note), Some(Destination::Missing)) {
        selected = c"missing".to_owned();
        rows.edit()
            .append_owned(named_choice(&selected, c"Missing destination"));
    }
    draft.set_text(c"_destination", &selected);
    rows
}

fn save_destination(mut draft: PlanEdit<'_>) {
    if !draft.view().has(c"_destination") {
        return;
    }
    let selected = draft.view().text(c"_destination").to_owned();
    draft.unset(c"_destination");
    if selected.as_c_str() == c"missing" {
        return;
    }
    for field in [c"linkPage", c"linkFrame", c"linkView"] {
        let value = selected
            .to_bytes()
            .strip_prefix(field.to_bytes())
            .and_then(|v| v.strip_prefix(b"/"))
            .and_then(|id| CString::new(id).ok());
        if value.is_some() || draft.view().has(field) {
            draft.set_text(field, &value.unwrap_or_default());
        }
    }
}

/// The controls only refer to the private draft and detached choice lists.
/// The caller can release every borrow of the drawing before Windows opens.
fn note_fields(
    lib: PlanRef<'_>,
    drawing: PlanRef<'_>,
    o: PlanRef<'_>,
    mut draft: PlanEdit<'_>,
) -> Option<InspectorFields> {
    let kind = o.text(c"kind").to_bytes();
    let text0 = kind == b"text";
    let north = kind == b"north";
    let mark = kind == b"marker";
    let flag0 = kind == b"note";
    let schedule = kind == b"note-schedule";
    let callout = kind == b"callout";
    let cloud = kind == b"cloud";
    let arrow = kind == b"arrow";
    let label = kind == b"label";
    if !text0 && !north && !mark && !flag0 && !schedule && !callout && !cloud && !arrow && !label {
        return None;
    }
    let style = text_style(lib, drawing, o);
    let mut fields = InspectorFields::default();
    if !north && !arrow {
        let (key, title): (&CStr, &[u16]) = match kind {
            b"cloud" => (c"tag", wide_str!("Revision tag")),
            b"note-schedule" => (c"title", wide_str!("Title")),
            b"marker" | b"callout" => (c"text", wide_str!("Upper text")),
            _ => (c"text", wide_str!("Text")),
        };
        let bytes = o.text(key).to_bytes();
        if bytes.len() < 1024 && !bytes.contains(&b'\n') && !bytes.contains(&b'\r') {
            fields.add(wide_str!("General"), key, title, LABEL);
        }
        fields.add(
            wide_str!("General"),
            c"_editBody",
            wide_str!("Open text editor after OK"),
            CHECK_BOX,
        );
    }
    if !cloud {
        fields
            .add(
                wide_str!("General"),
                c"size",
                if arrow {
                    wide_str!("Arrow size")
                } else if north || mark {
                    wide_str!("Symbol size")
                } else {
                    wide_str!("Text height")
                },
                POSITIVE,
            )
            .range(6., 0.1, 1200.);
    }
    if !o.field(c"at").is_null() {
        fields.add(
            wide_str!("General"),
            c"at.x",
            wide_str!("Position X"),
            DISTANCE,
        );
        fields.add(
            wide_str!("General"),
            c"at.y",
            wide_str!("Position Y"),
            DISTANCE,
        );
    }
    fields
        .add(
            wide_str!("General"),
            c"color",
            wide_str!("Color"),
            HEX_COLOR,
        )
        .options(if text0 && !style.text(c"color").is_empty() {
            style.text(c"color")
        } else {
            c"#22211e"
        });
    fields
        .add(wide_str!("General"), c"layer", wide_str!("Layer"), LABEL)
        .options(annotation_layer(lib, o));
    if text0 {
        fields.add(
            wide_str!("General"),
            c"angle",
            wide_str!("Angle (degrees)"),
            DEGREES,
        );
        fields
            .add(
                wide_str!("Formatting"),
                c"style",
                wide_str!("Text style"),
                CHOICE,
            )
            .items(
                text_styles(lib, drawing)
                    .duplicate()
                    .unwrap_or_else(json::Owned::empty_array),
            );
        fields
            .add(
                wide_str!("Formatting"),
                c"align",
                wide_str!("Alignment"),
                CHOICE,
            )
            .options(ALIGNMENTS);
        fields
            .add(
                wide_str!("Formatting"),
                c"bold",
                wide_str!("Bold"),
                CHECK_BOX,
            )
            .initial(f64::from(style.flag(c"bold")));
        fields
            .add(
                wide_str!("Formatting"),
                c"italic",
                wide_str!("Italic"),
                CHECK_BOX,
            )
            .initial(f64::from(style.flag(c"italic")));
        fields
            .add(
                wide_str!("Formatting"),
                c"underline",
                wide_str!("Underline"),
                CHECK_BOX,
            )
            .initial(f64::from(style.flag(c"underline")));
        fields
            .add(
                wide_str!("Formatting"),
                c"fill",
                wide_str!("Background color"),
                HEX_COLOR,
            )
            .options(style.text(c"fill"));
        fields.add(
            wide_str!("Formatting"),
            c"border",
            wide_str!("Border"),
            CHECK_BOX,
        );
        fields.add(
            wide_str!("Formatting"),
            c"rich",
            wide_str!("Wrap in a box"),
            CHECK_BOX,
        );
        fields
            .add(
                wide_str!("Formatting"),
                c"width",
                wide_str!("Box width"),
                POSITIVE,
            )
            .range(96., 1., 12000.);
        if o.field(c"leaders").count() != 0 {
            let leader = o.field(c"leaders").at(0);
            draft.set_text(c"_head", leader.text(c"head"));
            draft.set_flag(c"_curved", leader.flag(c"curved"));
            fields
                .add(
                    wide_str!("Leaders"),
                    c"_head",
                    wide_str!("Arrowhead"),
                    CHOICE,
                )
                .options(ARROWS);
            fields.add(
                wide_str!("Leaders"),
                c"_curved",
                wide_str!("Curved leaders"),
                CHECK_BOX,
            );
        }
    }
    if north {
        draft.set_number(c"_north", drawing.settings().num(c"northAngle"));
        fields
            .add(
                wide_str!("North"),
                c"_north",
                wide_str!("Clockwise from up (degrees)"),
                REAL_VALUE,
            )
            .range(0., -360., 360.);
        fields
            .add(wide_str!("North"), c"style", wide_str!("Style"), CHOICE)
            .options(NORTH_STYLES);
    }
    if callout || mark {
        fields.add(
            wide_str!("Symbol"),
            c"lower",
            wide_str!("Lower text"),
            LABEL,
        );
    }
    if mark {
        fields
            .add(wide_str!("Symbol"), c"style", wide_str!("Symbol"), CHOICE)
            .options(MARKER_STYLES);
        fields
            .add(
                wide_str!("Symbol"),
                c"length",
                wide_str!("Level line length"),
                POSITIVE,
            )
            .range(48., 0.1, 12000.);
    }
    if callout {
        let pages = callout_choices(drawing, o, draft.reborrow());
        fields
            .add(wide_str!("Symbol"), c"shape", wide_str!("Shape"), CHOICE)
            .options(SHAPES);
        fields.add(wide_str!("Symbol"), c"bold", wide_str!("Bold"), CHECK_BOX);
        fields
            .add(
                wide_str!("Symbol"),
                c"_showHat",
                wide_str!("Show direction pointer"),
                CHECK_BOX,
            )
            .initial(f64::from(!o.field(c"hat").is_null()));
        fields.add(
            wide_str!("Symbol"),
            c"hat",
            wide_str!("Pointer angle (degrees)"),
            DEGREES,
        );
        fields
            .add(
                wide_str!("Symbol"),
                c"_destination",
                wide_str!("Link to plan, sheet or detail"),
                CHOICE,
            )
            .items(pages);
    }
    if callout || label || flag0 {
        fields.add(wide_str!("Leader"), c"tip.x", wide_str!("Tip X"), DISTANCE);
        fields.add(wide_str!("Leader"), c"tip.y", wide_str!("Tip Y"), DISTANCE);
        if !flag0 {
            fields
                .add(
                    wide_str!("Leader"),
                    c"arrow",
                    wide_str!("Arrowhead"),
                    CHOICE,
                )
                .options(ARROWS);
        }
    }
    if flag0 || schedule {
        let mut types = json::Owned::empty_array();
        if schedule {
            types
                .edit()
                .append_object()
                .set_text(c"label", c"All note types");
        }
        if let Some(values) = note_choices_for(lib, drawing).duplicate() {
            types.edit().append_rows(values);
        }
        fields
            .add(wide_str!("Notes"), c"type", wide_str!("Note type"), CHOICE)
            .items(types);
    }
    if flag0 {
        fields
            .add(
                wide_str!("Notes"),
                c"num",
                wide_str!("Number (0 for automatic)"),
                INTEGER,
            )
            .range(0., 0., 999999.);
    }
    if schedule {
        fields.add(
            wide_str!("Notes"),
            c"allFloors",
            wide_str!("Include all floors"),
            CHECK_BOX,
        );
    }
    if cloud || arrow {
        fields
            .add(
                wide_str!("General"),
                c"weight",
                wide_str!("Line weight"),
                REAL_VALUE,
            )
            .range(1., 0.1, 24.);
    }
    if cloud {
        fields
            .add(
                wide_str!("General"),
                c"arc",
                wide_str!("Scallop length"),
                POSITIVE,
            )
            .range(15., 0.1, 1200.);
    }
    if arrow {
        fields
            .add(wide_str!("General"), c"head", wide_str!("Head"), CHOICE)
            .options(ARROWS);
        fields
            .add(wide_str!("General"), c"tail", wide_str!("Tail"), CHOICE)
            .initial(4.)
            .options(ARROWS);
        fields.add(
            wide_str!("General"),
            c"curved",
            wide_str!("Curved path"),
            CHECK_BOX,
        );
    }
    Some(fields)
}

/// Record other data used to populate the note editor. A nested callback
/// may change it without advancing the document's undo history.
fn note_inputs(drawing: PlanRef<'_>, kind: &CStr) -> u64 {
    let settings = drawing.settings();
    match kind.to_bytes() {
        b"north" => settings.field(c"northAngle").stamp(0),
        b"text" => settings
            .field(c"textDefaults")
            .stamp(settings.field(c"textStyles").stamp(0)),
        b"callout" => drawing
            .property(c"layout.sheets")
            .stamp(drawing.field(c"layerSets").stamp(0)),
        b"note" | b"note-schedule" => settings.field(c"noteTypes").stamp(0),
        _ => 0,
    }
}

fn commit_note(
    lib: PlanRef<'_>,
    mut drawing: PlanEdit<'_>,
    index: i32,
    mut draft: json::Owned,
) -> bool {
    let o = drawing.view().field(c"annotations").at(index);
    if o.kind() != OBJECT || draft.view().kind() != OBJECT {
        return false;
    }
    match o.text(c"kind").to_bytes() {
        b"north" => {
            drawing.field(c"settings").set_number(
                c"northAngle",
                fmod(360. + draft.view().num(c"_north"), 360.),
            );
        }
        b"callout" => {
            save_destination(draft.edit());
            if !draft.view().option(c"_showHat", !o.field(c"hat").is_null()) {
                draft.edit().unset(c"hat");
                drawing.field(c"annotations").at(index).unset(c"hat");
            } else if draft.view().field(c"hat").is_null() {
                draft.edit().set_number(c"hat", 0.);
            }
        }
        b"text" => {
            if draft.view().flag(c"rich") && draft.view().field(c"width").is_null() {
                draft.edit().set_number(c"width", 96.);
            }
            if !o.is(c"style", draft.view().text(c"style"))
                && o.num(c"size") == draft.view().num(c"size")
            {
                let size = text_style(lib, drawing.view(), draft.view()).number(c"size", 6.);
                draft.edit().set_number(c"size", size);
            }
            let head = draft.view().text(c"_head").to_owned();
            let curved = draft.view().flag(c"_curved");
            let mut leaders = draft.edit().into_field(c"leaders");
            for i in 0..leaders.view().count() {
                let mut leader = leaders.at(i);
                leader.set_text(c"head", &head);
                leader.set_flag(c"curved", curved);
            }
        }
        _ => {}
    }
    for key in [c"_editBody", c"_showHat", c"_north", c"_head", c"_curved"] {
        draft.edit().unset(key);
    }
    drawing.field(c"annotations").at(index).merge(draft);
    true
}

/// # Safety
/// Only the editor thread may access the active drawing and catalog.
/// All reads from the live note finish before entering either modal loop.
unsafe fn edit_fields(row: DrawingRow) -> bool {
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let Some(index) = row.locate(drawing) else {
        return false;
    };
    let original = drawing.field(c"annotations").at(index);
    let Some(mut draft) = original.duplicate() else {
        return false;
    };
    let lib = unsafe { PlanRef::from_raw(app().lib.get().data) };
    let Some(mut fields) = note_fields(lib, drawing, original, draft.edit()) else {
        return false;
    };
    let kind = original.text(c"kind").to_owned();
    let inputs = note_inputs(drawing, &kind);
    // SAFETY: all choices and text are privately owned for the entire edit.
    if !unsafe { fields.edit(wide_str!("Annotation Specification"), &mut draft) } {
        return false;
    }
    if draft.view().flag(c"_editBody")
        || (matches!(kind.to_bytes(), b"note" | b"text" | b"callout")
            && draft.view().text(c"text").is_empty())
    {
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        if row.locate(drawing).is_none() || note_inputs(drawing, &kind) != inputs {
            return false;
        }
        // SAFETY: only this command owns the detached draft.
        if !unsafe { edit_note_text(null_mut(), draft.as_mut_ptr(), true) } {
            return false;
        }
    }
    // SAFETY: no modal callbacks while committing. Locate the row again
    // instead of following the pointer that opened the inspector.
    let current = unsafe { PlanEdit::from_raw(plan()) };
    let Some(index) = row.locate(current.view()) else {
        return false;
    };
    if note_inputs(current.view(), &kind) != inputs {
        return false;
    }
    let lib = unsafe { PlanRef::from_raw(app().lib.get().data) };
    commit_note(lib, current, index, draft)
}

/// # Safety
/// Must run with an active drawing on the editor thread. The argument is
/// compared by identity only, even when the selection is out of date.
#[no_mangle]
pub unsafe extern "C" fn note_spec(o: *mut Json) -> bool {
    if !on_editor_thread() {
        return false;
    }
    let Some(row) = DrawingRow::capture(unsafe { PlanRef::from_raw(plan()) }, c"annotations", o)
    else {
        return false;
    };
    if unsafe { edit_fields(row) } {
        unsafe {
            changed(true);
        }
    }
    true
}

fn note_default_fields(lib: PlanRef<'_>, drawing: PlanRef<'_>) -> InspectorFields {
    let mut fields = InspectorFields::default();
    fields
        .add(wide_str!("Text"), c"style", wide_str!("Style"), CHOICE)
        .items(
            text_styles(lib, drawing)
                .duplicate()
                .unwrap_or_else(json::Owned::empty_array),
        );
    fields
        .add(wide_str!("Text"), c"align", wide_str!("Alignment"), CHOICE)
        .options(ALIGNMENTS);
    fields
        .add(
            wide_str!("Text"),
            c"richWidth",
            wide_str!("Rich text width"),
            POSITIVE,
        )
        .range(96., 6., 2400.);
    fields
        .add(
            wide_str!("Symbols"),
            c"arrow",
            wide_str!("Arrowhead"),
            CHOICE,
        )
        .options(ARROWS);
    fields
        .add(
            wide_str!("Symbols"),
            c"calloutShape",
            wide_str!("Callout shape"),
            CHOICE,
        )
        .options(SHAPES);
    fields
        .add(
            wide_str!("Symbols"),
            c"markerStyle",
            wide_str!("Marker style"),
            CHOICE,
        )
        .options(MARKER_STYLES);
    fields
        .add(
            wide_str!("Symbols"),
            c"northStyle",
            wide_str!("North pointer"),
            CHOICE,
        )
        .options(NORTH_STYLES);
    fields
        .add(
            wide_str!("Symbols"),
            c"northSize",
            wide_str!("North pointer size"),
            POSITIVE,
        )
        .range(48., 6., 600.);
    fields
        .add(
            wide_str!("Symbols"),
            c"cloudArc",
            wide_str!("Revision cloud scallop length"),
            POSITIVE,
        )
        .range(15., 0.1, 1200.);
    fields
}

/// # Safety
/// The editor owns the active drawing. Page must be null or point to a
/// terminated UTF-16 string long enough to copy before opening the dialog.
#[no_mangle]
pub unsafe extern "C" fn annotation_default_page(page: *mut u16) {
    let Some(mark) = DrawingMark::capture() else {
        return;
    };
    let lib = unsafe { PlanRef::from_raw(app().lib.get().data) };
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let inputs = note_inputs(drawing, c"text");
    let mut draft = drawing
        .settings()
        .field(c"textDefaults")
        .duplicate()
        .unwrap_or_else(json::Owned::empty_object);
    let mut fields = note_default_fields(lib, drawing);
    let mut caption = unsafe { wide_units(page) }.to_vec();
    caption.push(0);
    let options = Inspector {
        initial_page: if page.is_null() {
            null_mut()
        } else {
            caption.as_mut_ptr()
        },
        ..Inspector::default()
    };
    // SAFETY: the page, fields and private draft outlive the modal loop.
    if !unsafe {
        fields.edit_using(
            wide_str!("Text and Annotation Defaults"),
            &mut draft,
            options,
        )
    } || !mark.current()
    {
        return;
    }
    let mut current = unsafe { PlanEdit::from_raw(plan()) };
    if note_inputs(current.view(), c"text") != inputs {
        return;
    }
    let lib = unsafe { PlanRef::from_raw(app().lib.get().data) };
    let size = text_styles(lib, current.view())
        .find_id(draft.view().text(c"style"))
        .number(c"size", 6.);
    draft.edit().set_number(c"size", size);
    current.field(c"settings").replace(c"textDefaults", draft);
    unsafe {
        changed(true);
    }
}

pub(crate) const MAX_MACROS: i32 = 1024;

// Stage only the text fields. One flat list lets rename_references check
// the entire size budget before changing either plan or detail notes.
fn annotation_stamp(drawing: PlanRef<'_>) -> u64 {
    let mut hash = drawing.field(c"annotations").stamp(0);
    for def in drawing.field(c"cadBlockDefs").children() {
        hash = def.field(c"texts").stamp(hash);
    }
    for camera in drawing.field(c"cameras").children() {
        hash = camera.field(c"notes").stamp(hash);
    }
    drawing.settings().field(c"viewLabels").stamp(hash)
}

fn annotation_draft(drawing: PlanRef<'_>) -> (u64, json::Owned) {
    let mut rows = json::Owned::empty_array();
    let groups = std::iter::once(drawing.field(c"annotations")).chain(
        drawing
            .field(c"cadBlockDefs")
            .children()
            .map(|d| d.field(c"texts")),
    );
    let groups = groups.chain(
        drawing
            .field(c"cameras")
            .children()
            .map(|camera| camera.field(c"notes")),
    );
    let templates = view_labels::label_templates(drawing);
    for source in groups.flat_map(|g| g.children()).chain(templates) {
        let mut list = rows.edit();
        let mut row = list.append_object();
        for key in MACRO_FIELDS {
            if !source.text(key).is_empty() {
                row.set_text(key, source.text(key));
            }
        }
    }
    (annotation_stamp(drawing), rows)
}

fn commit_annotation_draft(mut drawing: PlanEdit<'_>, updated: PlanRef<'_>) {
    let mut index = 0;
    let mut apply = |mut notes: PlanEdit<'_>| {
        for i in 0..notes.view().count() {
            let src = updated.at(index);
            index += 1;
            let mut dest = notes.at(i);
            for key in MACRO_FIELDS {
                if src.has(key) && src.text(key) != dest.view().text(key) {
                    dest.set_text(key, src.text(key));
                }
            }
        }
    };
    apply(drawing.field(c"annotations"));
    let mut defs = drawing.field(c"cadBlockDefs");
    for i in 0..defs.view().count() {
        apply(defs.at(i).into_field(c"texts"));
    }
    let mut cameras = drawing.field(c"cameras");
    for i in 0..cameras.view().count() {
        apply(cameras.at(i).into_field(c"notes"));
    }
    let templates = updated.children().skip(index as usize);
    view_labels::set_label_templates(drawing, templates.map(|row| row.text(c"text")));
}

/// Whether every label template would still fit after a macro is renamed. A
/// template past its limit is not kept when the plan is opened again.
fn templates_fit(drawing: PlanRef<'_>, draft: PlanRef<'_>, old: &CStr, new: &CStr) -> bool {
    let templates = view_labels::label_templates(drawing).count();
    let from = macro_reference(old.to_bytes());
    let first = (draft.count().max(0) as usize).saturating_sub(templates);
    draft.children().skip(first).all(|row| {
        let text = row.text(c"text").to_bytes();
        let uses = text.windows(from.len()).filter(|part| *part == from).count();
        let more = new.count_bytes().saturating_sub(old.count_bytes());
        uses == 0 || text.len() + uses * more <= view_labels::MAX_TEMPLATE
    })
}

pub(crate) struct MacroBook {
    pub(crate) macros: json::Owned,
    original: u64,
    annotations: Option<(u64, json::Owned)>,
    pub(crate) dirty: bool,
}

impl MacroBook {
    pub(crate) fn read(drawing: PlanRef<'_>) -> Option<Self> {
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

    pub(crate) fn known(&self, skip: Option<i32>, name: &CStr) -> bool {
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

    pub(crate) fn draft(&self, command: i32, selected: Option<i32>) -> Option<MacroDraft> {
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

    pub(crate) fn save(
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
                let (_, notes) = self
                    .annotations
                    .get_or_insert_with(|| annotation_draft(drawing));
                if !templates_fit(drawing, notes.view(), old, name)
                    || !rename_references(notes.edit(), self.macros.edit(), old, name)
                {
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

    pub(crate) fn commit(self, mut drawing: PlanEdit<'_>) -> bool {
        let settings = drawing.view().settings();
        if !self.dirty
            || settings.kind() != OBJECT
            || settings.field(c"textMacros").stamp(0) != self.original
        {
            return false;
        }
        if self
            .annotations
            .as_ref()
            .is_some_and(|(stamp, _)| annotation_stamp(drawing.view()) != *stamp)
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
            commit_annotation_draft(drawing, updated.view());
        }
        true
    }
}

pub(crate) struct MacroDraft {
    pub(crate) item: json::Owned,
    pub(crate) index: Option<i32>,
    pub(crate) duplicate: bool,
}

pub(crate) fn checked_macro_name(text: &[u16]) -> Option<CString> {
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
        if self.draft.item.view().flag(smart_macros::LIVE) {
            if let Some(error) = smart_macros::problem(&value.to_string_lossy()) {
                window.child_text(17, &dialog_label(&error));
                window.focus_edit(16, false);
                return;
            }
        }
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

pub(crate) const MAX_NOTE_STYLES: i32 = 1024;

#[derive(Clone, Copy, Eq, PartialEq)]
enum NoteList {
    Styles,
    Types,
}

impl NoteList {
    fn key(self) -> &'static CStr {
        match self {
            Self::Styles => c"textStyles",
            Self::Types => c"noteTypes",
        }
    }

    fn preference(self) -> &'static CStr {
        match self {
            Self::Styles => c"annoEditTextStyle",
            Self::Types => c"annoEditNoteType",
        }
    }

    fn title(self) -> &'static [u16] {
        match self {
            Self::Styles => wide_str!("Text Styles"),
            Self::Types => wide_str!("Note Types"),
        }
    }

    fn entries<'a>(self, lib: PlanRef<'a>, drawing: PlanRef<'a>) -> PlanRef<'a> {
        match self {
            Self::Styles => text_styles(lib, drawing),
            Self::Types => note_choices_for(lib, drawing),
        }
    }
    fn inputs(self, drawing: PlanRef<'_>) -> u64 {
        let kind = match self {
            Self::Styles => c"text",
            Self::Types => c"note",
        };
        drawing
            .field(c"annotations")
            .stamp(note_inputs(drawing, kind))
    }
    fn prompt(self, list: PlanRef<'_>, prefs: PlanRef<'_>) -> (ChoicePrompt, i32) {
        let (add, hint) = match self {
            Self::Styles => (c"Add a style", c"color"),
            Self::Types => (c"Add a note type", c"shape"),
        };
        let mut rows = vec![ListChoice::new(add, c"", 0, true)];
        let mut initial = i32::from(list.count() != 0);
        for (i, item) in list.children().enumerate() {
            let index = i as i32 + 1;
            rows.push(ListChoice::new(
                item.text(c"name"),
                item.text(hint),
                index,
                true,
            ));
            if prefs.is(self.preference(), item.id()) {
                initial = index;
            }
        }
        if self == Self::Styles {
            rows.push(ListChoice::new(
                c"Copy a text style...",
                c"Choose an existing style as a starting point.",
                list.count() + 1,
                true,
            ));
            rows.push(ListChoice::new(
                c"Restore Standard Styles",
                c"Restore the supplied text styles and keep custom styles.",
                list.count() + 2,
                true,
            ));
        }
        (
            ChoicePrompt::new(self.title(), rows, initial, wide_str!("Edit")),
            initial,
        )
    }

    fn new_entry(self, list: PlanRef<'_>, source: PlanRef<'_>) -> Option<json::Owned> {
        let copy = !source.is_null();
        let mut draft = source.duplicate().unwrap_or_else(json::Owned::empty_object);
        let (prefix, name) = match self {
            Self::Styles => ("text", c"New Style"),
            Self::Types => ("note", c"New Type"),
        };
        let base = if copy { source.text(c"name") } else { name };
        let code = (1..=list.count().checked_add(1)?)
            .filter_map(|k| CString::new(format!("{prefix}-{k}")).ok())
            .find(|id| list.find_id(id).is_null())?;
        let mut entry = draft.edit();
        entry.set_text(c"id", &code);
        entry.set_text(c"name", &style_name(list, base, copy)?);
        if !copy {
            match self {
                Self::Styles => entry.set_number(c"size", 6.),
                Self::Types => entry.set_text(c"shape", c"hexagon"),
            }
        }
        Some(draft)
    }
}

fn copy_style_prompt(list: PlanRef<'_>, initial: i32) -> ChoicePrompt {
    let rows = list
        .children()
        .enumerate()
        .map(|(i, o)| ListChoice::new(o.text(c"name"), o.text(c"color"), i as i32, true))
        .collect();
    ChoicePrompt::new(
        wide_str!("Copy Text Style"),
        rows,
        initial - 1,
        wide_str!("Copy"),
    )
}

fn restore_standard_styles(standard: PlanRef<'_>, list: PlanRef<'_>) -> Option<json::Owned> {
    if standard.kind() != ARRAY || standard.count() > MAX_NOTE_STYLES {
        return None;
    }
    let mut result = standard.duplicate()?;
    for entry in list
        .children()
        .filter(|o| standard.find_id(o.id()).is_null())
    {
        if result.view().count() >= MAX_NOTE_STYLES
            || !result.edit().append_owned(entry.duplicate()?)
        {
            return None;
        }
    }
    Some(result)
}

fn style_name(list: PlanRef<'_>, base: &CStr, copy: bool) -> Option<CString> {
    let bytes = base.to_bytes();
    let mut n = bytes.len().min(4050);
    while n > 0 && bytes.get(n).is_some_and(|b| b & 192 == 128) {
        n -= 1;
    }
    let prefix = CString::new(&bytes[..n]).ok()?;
    let suffix = if copy { c" copy" } else { c"" };
    for k in 1..=list.count().checked_add(1)? {
        let serial = if k == 1 {
            CString::default()
        } else {
            CString::new(format!(" {k}")).ok()?
        };
        let name = bounded_label(&[&prefix, suffix, &serial], 4095);
        if !list.children().any(|row| row.is(c"name", &name)) {
            return Some(name);
        }
    }
    None
}

struct StyleForm {
    name: CString,
    others: std::collections::HashSet<CString>,
    fill: Option<bool>,
    used: bool,
    removable: bool,
}

impl StyleForm {
    fn for_entry(
        kind: NoteList,
        list: PlanRef<'_>,
        index: Option<i32>,
        drawing: PlanRef<'_>,
        mut entry: PlanEdit<'_>,
    ) -> Self {
        let fill = (kind == NoteList::Styles).then(|| !entry.view().text(c"fill").is_empty());
        if let Some(fill) = fill {
            entry.set_flag(c"_fill", fill);
        }
        let id = entry.view().id();
        let removable =
            index.is_some() && list.count() > 1 && !(kind == NoteList::Styles && id == c"default");
        let used = kind == NoteList::Types
            && index.is_some()
            && drawing
                .field(c"annotations")
                .children()
                .any(|o| o.is(c"kind", c"note") && o.is(c"type", id));
        let others = list
            .children()
            .enumerate()
            .filter(|(i, _)| Some(*i as i32) != index)
            .map(|(_, r)| r.text(c"name").to_owned())
            .collect();
        Self {
            name: trimmed_name(entry.view().text(c"name")),
            others,
            fill,
            used,
            removable,
        }
    }

    fn fields(&self) -> InspectorFields {
        let mut fields = InspectorFields::default();
        fields.add(wide_str!("General"), c"name", wide_str!("Name"), LABEL);
        if self.fill.is_some() {
            fields
                .add(
                    wide_str!("General"),
                    c"size",
                    wide_str!("Character height"),
                    POSITIVE,
                )
                .range(6., 0.5, 240.);
            fields.add(wide_str!("General"), c"bold", wide_str!("Bold"), CHECK_BOX);
            fields.add(
                wide_str!("General"),
                c"italic",
                wide_str!("Italic"),
                CHECK_BOX,
            );
            fields.add(
                wide_str!("General"),
                c"underline",
                wide_str!("Underline"),
                CHECK_BOX,
            );
            fields
                .add(
                    wide_str!("General"),
                    c"color",
                    wide_str!("Text color"),
                    HEX_COLOR,
                )
                .options(c"#22211e");
            fields.add(
                wide_str!("General"),
                c"_fill",
                wide_str!("Fill background"),
                CHECK_BOX,
            );
            fields
                .add(
                    wide_str!("General"),
                    c"fill",
                    wide_str!("Fill color"),
                    HEX_COLOR,
                )
                .options(c"#ffffff");
        } else {
            fields
                .add(wide_str!("General"), c"shape", wide_str!("Shape"), CHOICE)
                .options(SHAPES);
        }
        if self.removable {
            fields.add(
                wide_str!("General"),
                c"_remove",
                wide_str!("Remove this entry"),
                CHECK_BOX,
            );
        }
        fields
    }

    fn validate(&self, mut changes: PlanEdit<'_>) -> (Option<bool>, Option<&'static [u16]>) {
        let removing = self.removable && changes.view().flag(c"_remove");
        let fill = self
            .fill
            .map(|v| !removing && changes.view().option(c"_fill", v));
        if removing {
            return (
                fill,
                if self.used {
                    Some(wide_str!("Notes use this type. Change their type first."))
                } else {
                    None
                },
            );
        }
        let name: &CStr = if changes.view().field(c"name").is_null() {
            &self.name
        } else {
            let next = trimmed_name(changes.view().text(c"name"));
            changes.set_text(c"name", &next);
            changes.view().text(c"name")
        };
        let error: Option<&'static [u16]> = if self.others.contains(name) {
            Some(wide_str!("Enter a unique name."))
        } else if name.is_empty() {
            Some(wide_str!("Enter a name."))
        } else {
            None
        };
        (fill, error)
    }
}

extern "C" fn style_changed(h: *mut c_void, edits: *mut Json, context: *mut c_void) {
    let Some(form) = InspectorContext::<StyleForm>::lookup(context) else {
        return;
    };
    let Some(ui) = InspectorUpdate::for_edit(h, edits, context) else {
        return;
    };
    let Some((fill, error)) = ui.edit(|changes| form.validate(changes)) else {
        return;
    };
    ui.validation(error);
    if let Some(enabled) = fill {
        ui.enable(c"fill", enabled);
    }
}

fn remap_style(kind: NoteList, mut drawing: PlanEdit<'_>, old: &CStr, next: &CStr) {
    let (annotation, field) = match kind {
        NoteList::Styles => (c"text", c"style"),
        NoteList::Types => (c"note-schedule", c"type"),
    };
    let mut notes = drawing.field(c"annotations");
    for i in 0..notes.view().count() {
        let mut o = notes.at(i);
        if o.view().is(c"kind", annotation) && o.view().is(field, old) {
            o.set_text(field, next);
        }
    }
    if kind == NoteList::Styles
        && drawing
            .view()
            .settings()
            .field(c"textDefaults")
            .is(c"style", old)
    {
        drawing
            .field(c"settings")
            .field(c"textDefaults")
            .set_text(c"style", next);
    }
}

struct NoteCatalog {
    kind: NoteList,
    inputs: u64,
    list: json::Owned,
}

impl NoteCatalog {
    fn read(kind: NoteList, lib: PlanRef<'_>, drawing: PlanRef<'_>) -> Option<Self> {
        let source = kind.entries(lib, drawing);
        if !matches!(source.kind(), ARRAY | NIL) || source.count() > MAX_NOTE_STYLES {
            return None;
        }
        Some(Self {
            kind,
            inputs: kind.inputs(drawing),
            list: source.duplicate().unwrap_or_else(json::Owned::empty_array),
        })
    }
    fn matches(&self, drawing: PlanRef<'_>) -> bool {
        self.kind.inputs(drawing) == self.inputs
    }
    fn apply(
        mut self,
        mut drawing: PlanEdit<'_>,
        index: Option<i32>,
        mut draft: json::Owned,
        form: &StyleForm,
    ) -> Option<CString> {
        if !self.matches(drawing.view()) {
            return None;
        }
        let chosen =
            if let Some(i) = index.filter(|_| form.removable && draft.view().flag(c"_remove")) {
                if form.used {
                    return None;
                }
                let next = if self.kind == NoteList::Styles
                    && !self.list.view().find_id(c"default").is_null()
                {
                    c"default"
                } else {
                    self.list.view().at(if i == 0 { 1 } else { 0 }).id()
                }
                .to_owned();
                let original = self.list.view().at(i);
                if original.is_null() {
                    return None;
                }
                remap_style(self.kind, drawing.reborrow(), original.id(), &next);
                self.list.edit().remove(i);
                next
            } else {
                let name = trimmed_name(draft.view().text(c"name"));
                if name.is_empty() || form.others.contains(name.as_c_str()) {
                    return None;
                }
                if name.as_c_str() != draft.view().text(c"name") {
                    draft.edit().set_text(c"name", &name);
                }
                if self.kind == NoteList::Styles {
                    if !draft.view().flag(c"_fill") {
                        draft.edit().unset(c"fill");
                    } else if draft.view().text(c"fill").is_empty() {
                        draft.edit().set_text(c"fill", c"#ffffff");
                    }
                    draft.edit().unset(c"_fill");
                }
                draft.edit().unset(c"_remove");
                let id = draft.view().id().to_owned();
                if let Some(i) = index {
                    self.list.edit().exchange(i, draft)?;
                } else if self.list.view().count() >= MAX_NOTE_STYLES
                    || !self.list.edit().append_owned(draft)
                {
                    return None;
                }
                id
            };
        drawing
            .field(c"settings")
            .replace(self.kind.key(), self.list);
        Some(chosen)
    }
}

fn remember_note_entry(mut prefs: PlanEdit<'_>, kind: NoteList, value: &CStr) {
    if (1..=256).contains(&value.count_bytes()) {
        prefs.set_text(kind.preference(), value);
    } else {
        prefs.unset(kind.preference());
    }
}

/// # Safety
/// Called on the editor thread with the drawing, preferences and library
/// loaded. Each modal step owns its data. Reacquire the drawing afterwards.
unsafe fn note_manager(cmd: i32) {
    let Some(mark) = DrawingMark::capture() else {
        return;
    };
    let kind = if cmd == NOTE_STYLES {
        NoteList::Styles
    } else {
        NoteList::Types
    };
    let lib = unsafe { PlanRef::from_raw(app().lib.get().data) };
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let Some(catalog) = NoteCatalog::read(kind, lib, drawing) else {
        return;
    };
    let list = catalog.list.view();
    let prefs = unsafe { PlanRef::from_raw(app().prefs.get()) };
    let (prompt, initial) = kind.prompt(list, prefs);
    let choice = unsafe { prompt.show(null_mut()) };
    if choice < 0 || !mark.current() || !catalog.matches(unsafe { PlanRef::from_raw(plan()) }) {
        return;
    }

    if kind == NoteList::Styles && choice == list.count() + 2 {
        let standard =
            unsafe { PlanRef::from_raw(app().lib.get().data) }.property(c"annotation.styles");
        let Some(restored) = restore_standard_styles(standard, list) else {
            unsafe {
                notice(wide_ptr!(
                    "Remove a custom style before restoring the standard styles."
                ));
            }
            return;
        };
        unsafe { PlanEdit::from_raw(plan()) }
            .field(c"settings")
            .replace(kind.key(), restored);
        unsafe {
            changed(true);
        }
        return;
    }
    let copy = kind == NoteList::Styles && choice == list.count() + 1;
    let source = if copy {
        let k = unsafe { copy_style_prompt(list, initial).show(null_mut()) };
        if k < 0 || !mark.current() || list.at(k).is_null() {
            return;
        }
        list.at(k)
    } else {
        PlanRef::empty()
    };
    let index = (!copy && choice > 0).then_some(choice - 1);
    let mut draft = if let Some(i) = index {
        let Some(existing) = list.at(i).duplicate() else {
            return;
        };
        existing
    } else {
        if list.count() >= MAX_NOTE_STYLES {
            unsafe {
                notice(wide_ptr!("This list already contains 1,024 entries."));
            }
            return;
        }
        let Some(entry) = kind.new_entry(list, source) else {
            return;
        };
        entry
    };
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    if !catalog.matches(drawing) {
        return;
    }
    let form = Rc::new(StyleForm::for_entry(
        kind,
        list,
        index,
        drawing,
        draft.edit(),
    ));
    if index.is_some() {
        remember_note_entry(
            unsafe { PlanEdit::from_raw(app().prefs.get()) },
            kind,
            draft.view().id(),
        );
    }
    let Some(ticket) = InspectorContext::register(form.clone()) else {
        return;
    };
    let options = Inspector {
        context: ticket.token(),
        on_edit: Some(style_changed),
        ..Inspector::default()
    };
    // SAFETY: the inspector receives a detached entry and a scoped ticket.
    // The application never receives an address into the list or our stack.
    let ok = unsafe { form.fields().edit_using(kind.title(), &mut draft, options) };
    std::mem::drop(ticket);
    if !ok || !mark.current() {
        return;
    }
    let Some(chosen) = catalog.apply(unsafe { PlanEdit::from_raw(plan()) }, index, draft, &form)
    else {
        return;
    };
    remember_note_entry(
        unsafe { PlanEdit::from_raw(app().prefs.get()) },
        kind,
        &chosen,
    );
    unsafe {
        changed(true);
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

pub(crate) fn movable_annotation(drawing: PlanRef<'_>, identity: *mut Json) -> Option<i32> {
    let notes = drawing.field(c"annotations");
    let index = notes.child_index(identity)?;
    (!notes.at(index).field(c"at").is_null()).then_some(index)
}

/// # Safety
/// The editor's current drawing must be readable. The candidate is
/// compared with member addresses before reading any of its fields.
#[no_mangle]
pub unsafe extern "C" fn movable_note(o: *mut Json) -> bool {
    on_editor_thread() && movable_annotation(unsafe { PlanRef::from_raw(plan()) }, o).is_some()
}

pub(crate) fn leader_points(leaders: PlanRef<'_>) -> impl Iterator<Item = V> + '_ {
    leaders
        .children()
        .flat_map(|leader| leader.field(c"pts").children())
        .map(|pt| pt.xy())
}

fn move_leader_point(mut leaders: PlanEdit<'_>, mut index: i32, end: V) -> bool {
    if index < 0 {
        return false;
    }
    for i in 0..leaders.view().count() {
        let mut points = leaders.at(i).into_field(c"pts");
        let n = points.view().count();
        if index < n {
            let mut pt = points.at(index);
            if pt.view().kind() != OBJECT {
                return false;
            }
            pt.set_xy(end);
            return true;
        }
        index -= n;
    }
    false
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum NoteMove {
    Moved,
    North(f64),
}

fn drag_note(mut item: PlanEdit<'_>, grip: i32, start: V, end: V, shift: bool) -> Option<NoteMove> {
    let note = item.view();
    if note.field(c"at").is_null() {
        return None;
    }
    match grip {
        GRIP_ROTATE if note.is(c"kind", c"north") => {
            let d = sub(end, note.point(c"at"));
            if length(d) < 0.01 {
                return None;
            }
            let step = if shift { 15. } else { 1. };
            let angle = atan2(d.x, -d.y) * 180. / std::f64::consts::PI;
            return Some(NoteMove::North(fmod(
                360. + floor(angle / step + 0.5) * step,
                360.,
            )));
        }
        GRIP_NOTE_WIDTH => {
            let delta = dot(sub(end, start), rotate(v(1., 0.), note.num(c"angle")));
            let width =
                note.num(c"width") + delta * if note.is(c"align", c"center") { 2. } else { 1. };
            let size = clamp(floor(width + 0.5), fmax(1., note.num(c"size") * 2.), 12000.);
            item.set_number(c"width", size);
        }
        GRIP_NOTE_TIP => item.set_point(c"tip", end),
        code if code >= LEADER_GRIP => {
            if !move_leader_point(item.field(c"leaders"), code - LEADER_GRIP, end) {
                return None;
            }
        }
        0 | GRIP_MOVE => {
            let mut delta = sub(end, start);
            if !note.field(c"tip").is_null() || note.field(c"leaders").count() != 0 {
                delta = v(round(delta.x), round(delta.y));
            }
            let next = add(note.point(c"at"), delta);
            item.set_point(c"at", next);
        }
        _ => return None,
    }
    Some(NoteMove::Moved)
}

pub(crate) fn drag_annotation(
    mut drawing: PlanEdit<'_>,
    identity: *mut Json,
    grip: i32,
    start: V,
    end: V,
    shift: bool,
) -> bool {
    let Some(index) = movable_annotation(drawing.view(), identity) else {
        return false;
    };
    let Some(effect) = drag_note(
        drawing.field(c"annotations").at(index),
        grip,
        start,
        end,
        shift,
    ) else {
        return false;
    };
    if let NoteMove::North(angle) = effect {
        drawing.field(c"settings").set_number(c"northAngle", angle);
    }
    true
}

pub(crate) fn note_drag_preview(
    drawing: PlanRef<'_>,
    identity: *mut Json,
    grip: i32,
    start: V,
    end: V,
    shift: bool,
) -> Option<json::Owned> {
    let index = movable_annotation(drawing, identity)?;
    let mut draft = drawing.field(c"annotations").at(index).duplicate()?;
    if let NoteMove::North(angle) = drag_note(draft.edit(), grip, start, end, shift)? {
        draft.edit().set_number(c"_north", angle);
    }
    Some(draft)
}

/// # Safety
/// The native caller lends an exclusively editable annotation or draft.
/// Real compass moves require the active drawing on its editor thread.
#[no_mangle]
pub unsafe extern "C" fn move_note(
    o: *mut Json,
    grip: i32,
    start: V,
    end: V,
    shift: bool,
    preview: bool,
) -> bool {
    let Some(effect) = drag_note(unsafe { PlanEdit::from_raw(o) }, grip, start, end, shift) else {
        return false;
    };
    if let NoteMove::North(angle) = effect {
        if preview {
            unsafe { PlanEdit::from_raw(o) }.set_number(c"_north", angle);
        } else if on_editor_thread() {
            unsafe { PlanEdit::from_raw(plan()) }
                .field(c"settings")
                .set_number(c"northAngle", angle);
        } else {
            return false;
        }
    }
    true
}

#[derive(Clone, Copy)]
enum NotePrompt {
    None,
    Inline,
    Properties,
}

/// # Safety
/// Called on the editor thread with a just-installed annotation. A modal
/// cancellation may have removed or changed the item during the callback.
unsafe fn finish_note(o: *mut Json, prompt: NotePrompt) {
    let Some(mark) = DrawingMark::capture() else {
        return;
    };
    let Some(row) = DrawingRow::capture(unsafe { PlanRef::from_raw(plan()) }, c"annotations", o)
    else {
        return;
    };
    let ok = match prompt {
        NotePrompt::None => true,
        NotePrompt::Inline => unsafe { edit_note_text(null_mut(), o, true) },
        NotePrompt::Properties => unsafe { edit_fields(row) },
    };
    if !mark.current() {
        return;
    }
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    if !ok {
        if let Some(index) = row.locate(drawing) {
            let note = drawing.field(c"annotations").at(index).as_ptr().cast_mut();
            unsafe {
                erase(plan(), note);
                redraw();
            }
        }
        return;
    }
    let item = drawing.field(c"annotations").resolve_child(o);
    if !item.is_null() {
        unsafe {
            select_one(item.as_ptr().cast_mut());
            changed(true);
        }
    }
}

fn sketch_leader(points: PlanRef<'_>, attach: bool, head: &CStr) -> Option<json::Owned> {
    let mut path = json::Owned::empty_array();
    let count = points.count();
    for i in i32::from(attach)..count {
        let index = if attach { i } else { count - 1 - i };
        if !path.edit().append_owned(points.at(index).duplicate()?) {
            return None;
        }
    }
    let mut leader = json::Owned::empty_object();
    leader.edit().replace(c"pts", path);
    leader
        .edit()
        .set_text(c"head", if head.is_empty() { c"arrow" } else { head });
    Some(leader)
}

fn append_leader(mut note: PlanEdit<'_>, leader: json::Owned) -> bool {
    let leaders = note.view().field(c"leaders");
    if !matches!(leaders.kind(), NIL | ARRAY) || leaders.count() >= 256 {
        return false;
    }
    note.require_array(c"leaders").append_owned(leader)
}

/// # Safety
/// The editor supplies the point list for this sketch and owns the tool
/// options and active drawing. No borrowed path survives a tool switch.
unsafe extern "C" fn finish_note_sketch(pts: *mut Json) {
    let Some(mark) = DrawingMark::capture() else {
        return;
    };
    let cmd = app().variant.get();
    let points = unsafe { PlanRef::from_raw(pts) };
    let mut options = unsafe { PlanEdit::from_raw(app().tool_options.get()) };
    let attach = cmd == ARROW && !options.view().text(c"attach").is_empty();
    if cmd != NOTE_ADD_LEADER && !attach {
        let a = points.at(0).xy();
        let b = points.at(points.count() - 1).xy();
        let Some(draft) = (unsafe { AnnotationDraft::read(cmd, a, b, points, PlanRef::empty()) })
        else {
            return;
        };
        let prompt = if cmd == NOTE_LEADER {
            NotePrompt::Inline
        } else {
            NotePrompt::None
        };
        unsafe {
            finish_note(draft.install(), prompt);
        }
        return;
    }
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let item = drawing
        .field(c"annotations")
        .find_id(options.view().text(if attach { c"attach" } else { c"id" }));
    options.unset(c"attach");
    if !item.is(c"kind", c"text") || unsafe { item_locked(item.as_ptr().cast_mut()) } {
        return;
    }
    let Some(index) = drawing
        .field(c"annotations")
        .child_index(item.as_ptr().cast_mut())
    else {
        return;
    };
    let head = drawing.settings().field(c"textDefaults").text(c"arrow");
    let Some(leader) = sketch_leader(points, attach, head) else {
        return;
    };
    let mut current = unsafe { PlanEdit::from_raw(plan()) };
    if !append_leader(current.field(c"annotations").at(index), leader) {
        unsafe {
            notice(wide_ptr!("This note cannot accept another leader."));
        }
        return;
    }
    let identity = current
        .view()
        .field(c"annotations")
        .at(index)
        .as_ptr()
        .cast_mut();
    let Some(row) = DrawingRow::capture(current.view(), c"annotations", identity) else {
        return;
    };
    if !attach {
        unsafe {
            set_tool(SELECT_TOOL);
        }
    }
    if !mark.current() {
        return;
    }
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    if let Some(index) = row.locate(drawing) {
        let note = drawing.field(c"annotations").at(index).as_ptr().cast_mut();
        unsafe {
            select_one(note);
            changed(true);
        }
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
            (note_sketch() && !app().sketch.get().is_null())
                || (matches!(cmd, NOTE_CALLOUT | NOTE_FLAG) && app().drag.get() == 1),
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
        PointerDispatch::acquire(app().canvas.get());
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
            match cmd {
                TEXT_TOOL => NotePrompt::Inline,
                NOTE_MARK => NotePrompt::Properties,
                _ => NotePrompt::None,
            },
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
    let prompt = match cmd {
        NOTE_CALLOUT | NOTE_FLAG => NotePrompt::Properties,
        NOTE_RICH => NotePrompt::Inline,
        _ => NotePrompt::None,
    };
    finish_note(draft.install(), prompt);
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
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        let notes = drawing.field(c"annotations");
        let index = notes
            .child_index(app().sel.get())
            .filter(|&i| notes.at(i).is(c"kind", c"text"));
        let Some(index) = index else {
            unsafe { notice(wide_ptr!("Select the text to attach a leader to.")) };
            return true;
        };
        if cmd == NOTE_CLEAR_LEADERS {
            unsafe { PlanEdit::from_raw(plan()) }
                .field(c"annotations")
                .at(index)
                .unset(c"leaders");
            unsafe { changed(true) };
        } else {
            let mut options = json::Owned::empty_object();
            options.edit().set_text(c"id", notes.at(index).id());
            unsafe {
                begin_sketch(
                    LINE_TOOL,
                    cmd,
                    false,
                    Some(finish_note_sketch),
                    Some(options),
                )
            };
        }
    } else if cmd == NOTE_CLOUD || cmd == NOTE_LEADER || cmd == ARROW {
        begin_sketch(
            if cmd == NOTE_CLOUD { RECT_TOOL } else { ARROW },
            cmd,
            cmd == NOTE_CLOUD,
            Some(finish_note_sketch),
            Some(json::Owned::empty_object()),
        );
    } else if cmd == TEXT_TOOL || cmd == NOTE_MARK || cmd == NOTE_POINT || cmd == NOTE_LIST {
        begin_variant(TEXT_TOOL, cmd, Some(json::Owned::empty_object()));
    } else if note_body(cmd) {
        begin_variant(
            if cmd == NOTE_RICH {
                RECT_TOOL
            } else {
                LINE_TOOL
            },
            cmd,
            Some(json::Owned::empty_object()),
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
    fn note_drag_preview_keeps_the_compass_and_drawing_independent() {
        let mut plan=json::Owned::from_bytes(br#"{"settings":{"northAngle":10},"annotations":[{"kind":"north","at":{"x":1,"y":2}}]}"#).unwrap();
        let target = plan.view().field(c"annotations").at(0).as_ptr().cast_mut();
        let at = v(1., 2.);
        let end = v(2., 2.);
        assert!(note_drag_preview(plan.view(), target, GRIP_ROTATE, at, at, false).is_none());
        let draft = note_drag_preview(plan.view(), target, GRIP_ROTATE, at, end, true).unwrap();
        assert_eq!(draft.view().num(c"_north"), 90.);
        assert_eq!(plan.view().settings().num(c"northAngle"), 10.);
        assert!(drag_annotation(
            plan.edit(),
            target,
            GRIP_ROTATE,
            at,
            end,
            true
        ));
        assert_eq!(plan.view().settings().num(c"northAngle"), 90.);
        assert!(plan
            .view()
            .field(c"annotations")
            .at(0)
            .field(c"_north")
            .is_null());
        plan.edit().field(c"annotations").remove(0);
        assert!(!drag_annotation(
            plan.edit(),
            target,
            GRIP_MOVE,
            at,
            end,
            false
        ));
    }

    #[test]
    fn leader_grips_use_the_same_flattened_order_as_drawing() {
        let mut plan=json::Owned::from_bytes(br#"{"annotations":[{"kind":"text","at":{},"leaders":[{"pts":[{"x":1}]},{},{"pts":[{"x":4},{"x":5}]}]}]}"#).unwrap();
        let target = plan.view().field(c"annotations").at(0).as_ptr().cast_mut();
        let drag = |plan: &mut json::Owned, grip| {
            drag_annotation(plan.edit(), target, grip, v(0., 0.), v(20., 30.), false)
        };
        assert!(drag(&mut plan, LEADER_GRIP + 1));
        let before = plan.view().stamp(0);
        assert!(!drag(&mut plan, LEADER_GRIP + 3));
        assert!(!drag(&mut plan, i32::MAX));
        assert_eq!(plan.view().stamp(0), before);
        let rows = plan.view().field(c"annotations").at(0).field(c"leaders");
        let xs: Vec<_> = leader_points(rows).map(|p| p.x).collect();
        assert_eq!(xs, [1., 20., 5.]);
    }

    #[test]
    fn new_styles_bound_utf8_names_and_skip_colliding_numbers() {
        let list=json::Owned::from_bytes(br#"[{"id":"text-1","name":"New Style"},{"id":"text-3","name":"New Style 2"},{"name":"New Style copy"}]"#).unwrap();
        let draft = NoteList::Styles
            .new_entry(list.view(), PlanRef::empty())
            .unwrap();
        assert_eq!(draft.view().id(), c"text-2");
        assert!(draft.view().is(c"name", c"New Style 3"));
        let copy = NoteList::Styles
            .new_entry(list.view(), list.view().at(0))
            .unwrap();
        assert!(copy.view().is(c"name", c"New Style copy 2"));
        let base = CString::new(format!("{}🌲", "a".repeat(4049))).unwrap();
        let capped = style_name(list.view(), &base, true).unwrap();
        assert_eq!(capped.count_bytes(), 4054);
        assert!(capped.to_str().unwrap().ends_with(" copy"));
    }

    #[test]
    fn style_validation_rejects_duplicate_and_blank_names_without_changing_other_rows() {
        let list = json::Owned::from_bytes(br#"[{"name":"One"},{"name":"Two"}]"#).unwrap();
        let mut draft = list.view().at(0).duplicate().unwrap();
        let form = StyleForm::for_entry(
            NoteList::Styles,
            list.view(),
            Some(0),
            PlanRef::empty(),
            draft.edit(),
        );
        let mut changes = json::Owned::empty_object();
        for (name, valid) in [
            (c" \tTwo", false),
            (c"  ", false),
            (c"One", true),
            (c"  Three  ", true),
        ] {
            changes.edit().set_text(c"name", name);
            let (fill, error) = form.validate(changes.edit());
            assert_eq!(fill, Some(false));
            assert_eq!(error.is_none(), valid);
        }
        assert!(changes.view().is(c"name", c"Three"));
        assert!(list.view().at(0).is(c"name", c"One"));
        assert!(list.view().at(1).is(c"name", c"Two"));
        changes.edit().set_flag(c"_fill", true);
        assert_eq!(form.validate(changes.edit()).0, Some(true));
    }

    #[test]
    fn restored_styles_keep_custom_names_and_reject_overflow() {
        let standard = json::Owned::from_bytes(br#"[{"id":"default","size":6}]"#).unwrap();
        let mut list =
            json::Owned::from_bytes(br#"[{"id":"default","size":14},{"id":"new","name":"New"}]"#)
                .unwrap();
        let restored = restore_standard_styles(standard.view(), list.view()).unwrap();
        assert_eq!(restored.view().count(), 2);
        assert_eq!(restored.view().at(0).num(c"size"), 6.);
        assert!(restored.view().at(1).is(c"name", c"New"));
        for _ in 2..MAX_NOTE_STYLES {
            list.edit().append_object();
        }
        assert!(restore_standard_styles(standard.view(), list.view()).is_some());
        list.edit().append_object();
        assert!(restore_standard_styles(standard.view(), list.view()).is_none());
        assert_eq!(list.view().at(0).num(c"size"), 14.);
    }

    #[test]
    fn note_commits_only_persistent_fields_and_keeps_manual_sizes() {
        let mut drawing = json::Owned::from_bytes(
            br#"{
            "settings":{"textStyles":[{"id":"title","size":21}]},
            "annotations":[{"kind":"text","size":6,"leaders":[{},{}]},
              {"kind":"north"},{"kind":"callout","hat":1}]
        }"#,
        )
        .unwrap();
        let mut draft = drawing
            .view()
            .field(c"annotations")
            .at(0)
            .duplicate()
            .unwrap();
        draft.edit().set_text(c"style", c"title");
        draft.edit().set_flag(c"rich", true);
        draft.edit().set_text(c"_head", c"dot");
        draft.edit().set_flag(c"_curved", true);
        draft.edit().set_flag(c"_editBody", true);
        assert!(commit_note(PlanRef::empty(), drawing.edit(), 0, draft));
        let note = drawing.view().field(c"annotations").at(0);
        assert_eq!(note.num(c"size"), 21.);
        assert_eq!(note.num(c"width"), 96.);
        for key in [c"_editBody", c"_head", c"_curved"] {
            assert!(note.field(key).is_null());
        }
        for leader in note.field(c"leaders").children() {
            assert!(leader.is(c"head", c"dot") && leader.flag(c"curved"));
        }
        let mut manual = note.duplicate().unwrap();
        manual.edit().set_text(c"style", c"other");
        manual.edit().set_number(c"size", 9.);
        assert!(commit_note(PlanRef::empty(), drawing.edit(), 0, manual));
        assert_eq!(drawing.view().field(c"annotations").at(0).num(c"size"), 9.);
        let mut north = drawing
            .view()
            .field(c"annotations")
            .at(1)
            .duplicate()
            .unwrap();
        north.edit().set_number(c"_north", -10.);
        assert!(commit_note(PlanRef::empty(), drawing.edit(), 1, north));
        assert_eq!(drawing.view().settings().num(c"northAngle"), 350.);
        assert!(drawing
            .view()
            .field(c"annotations")
            .at(1)
            .field(c"_north")
            .is_null());
        for show in [false, true] {
            let mut callout = drawing
                .view()
                .field(c"annotations")
                .at(2)
                .duplicate()
                .unwrap();
            callout.edit().set_flag(c"_showHat", show);
            assert!(commit_note(PlanRef::empty(), drawing.edit(), 2, callout));
            let callout = drawing.view().field(c"annotations").at(2);
            assert_eq!(callout.field(c"hat").is_null(), !show);
            assert!(callout.field(c"_showHat").is_null());
        }
    }

    #[test]
    fn sketch_leaders_own_their_points_and_reject_wrong_shapes_or_overflow() {
        let points = json::Owned::from_bytes(br#"[{"x":4},{"x":6},{"x":9,"tag":"end"}]"#).unwrap();
        let leader = sketch_leader(points.view(), false, c"").unwrap();
        let attached = sketch_leader(points.view(), true, c"dot").unwrap();
        std::mem::drop(points);
        let path = leader.view().field(c"pts");
        assert_eq!(path.count(), 3);
        assert!(path.at(0).is(c"tag", c"end"));
        assert_eq!(path.at(2).num(c"x"), 4.);
        assert!(leader.view().is(c"head", c"arrow"));
        let path = attached.view().field(c"pts");
        assert_eq!(path.count(), 2);
        assert_eq!(path.at(0).num(c"x"), 6.);
        assert!(attached.view().is(c"head", c"dot"));
        let mut note = json::Owned::from_bytes(br#"{"leaders":"preserve"}"#).unwrap();
        assert!(!append_leader(note.edit(), leader));
        assert!(note.view().is(c"leaders", c"preserve"));
        note.edit().unset(c"leaders");
        assert!(append_leader(note.edit(), attached));
        for _ in 1..256 {
            assert!(append_leader(note.edit(), json::Owned::empty_object()));
        }
        assert!(!append_leader(note.edit(), json::Owned::empty_object()));
        assert_eq!(note.view().field(c"leaders").count(), 256);
    }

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
    fn detail_references_follow_the_placed_frame_and_display_sheet_numbers() {
        let mut p = json::Owned::from_bytes(br#"{
            "layout":{"sheets":[
                {"id":"a","number":"D-1","items":[{"kind":"plan","id":"x","detailId":"d","detailNumber":"1"}]},
                {"id":"b","number":"D-4","items":[{"kind":"plan","id":"y","detailId":"d","detailNumber":"7"}]}]},
            "layerSets":[{"id":"walls","name":"Walls"}],
            "note":{"kind":"callout","linkFrame":"y"}
        }"#).unwrap();
        let mut note = p.view().field(c"note").duplicate().unwrap();
        let reference =
            |p: &json::Owned| callout_reference(p.view(), p.view().field(c"note")).unwrap();
        let choices = callout_choices(p.view(), p.view().field(c"note"), note.edit());
        assert_eq!(choices.view().count(), 6);
        assert_eq!(note.view().text(c"_destination"), c"linkFrame/y");
        assert_eq!(reference(&p), (c"7".to_owned(), c"D-4".to_owned()));
        let mut page = p
            .edit()
            .into_field(c"layout")
            .into_field(c"sheets")
            .into_at(1);
        page.set_text(c"number", c"S-42");
        page.field(c"items").at(0).set_text(c"detailNumber", c"8");
        assert_eq!(reference(&p), (c"8".to_owned(), c"S-42".to_owned()));
        p.edit().field(c"layout").field(c"sheets").remove(1);
        assert_eq!(reference(&p).1.as_c_str(), c"?");
        note.edit().set_text(c"_destination", c"linkView/walls");
        save_destination(note.edit());
        assert!(matches!(
            destination(p.view(), note.view()),
            Some(Destination::View(_))
        ));
        assert!(note.view().text(c"linkFrame").is_empty());
        note.edit().set_text(c"_destination", c"");
        save_destination(note.edit());
        assert!(destination(p.view(), note.view()).is_none());
    }

    #[test]
    fn renaming_a_shared_designation_updates_each_definition_without_touching_geometry() {
        let mut p = json::Owned::from_bytes(
            br#"{
            "settings":{"textMacros":[{"name":"sill","value":"Oak"}]},
            "annotations":[{"text":"%sill%"}],
            "cadBlockDefs":[{"texts":[{"text":"%sill% trim","at":{"x":4}}]},
                            {"texts":[{"text":"Other"},{"text":"%sill%"}]}]
        }"#,
        )
        .unwrap();
        let mut book = MacroBook::read(p.view()).unwrap();
        let draft = book.draft(16, Some(0)).unwrap();
        assert_eq!(book.save(p.view(), &draft, c"trim", c"Maple"), Some(0));
        assert!(book.commit(p.edit()));
        let defs = p.view().field(c"cadBlockDefs");
        let first = defs.at(0).field(c"texts").at(0);
        assert_eq!(first.point(c"at").x, 4.);
        assert_eq!(
            expanded_text(p.view(), c"", first.text(c"text")).as_c_str(),
            c"Maple trim"
        );
        assert_eq!(defs.at(1).field(c"texts").at(1).text(c"text"), c"%trim%");
        assert_eq!(
            p.view().field(c"annotations").at(0).text(c"text"),
            c"%trim%"
        );
    }

    #[test]
    fn renaming_a_macro_updates_section_notes_and_label_templates() {
        let mut p = json::Owned::from_bytes(
            br#"{"settings":{"textMacros":[{"name":"sill","value":"Oak"}],
              "viewLabels":{"section":{"doors":{"on":true,"text":"%sill% + size"}}}},
            "cameras":[{"id":"a"},{"id":"b","notes":[{"kind":"line"},{"kind":"text","text":"Use %sill%"}]}],
            "annotations":[{"text":"%sill%"}]}"#,
        )
        .unwrap();
        let mut book = MacroBook::read(p.view()).unwrap();
        let draft = book.draft(16, Some(0)).unwrap();
        // A template may not outgrow its limit, or it would be lost.
        let long = CString::new("n".repeat(250)).unwrap();
        let mut full = p.view().duplicate().unwrap();
        let near = CString::new(format!("%sill%{}", " ".repeat(2000) + "1")).unwrap();
        full.edit()
            .field(c"settings")
            .field(c"viewLabels")
            .field(c"section")
            .field(c"doors")
            .set_text(c"text", &near);
        let mut tight = MacroBook::read(full.view()).unwrap();
        assert!(tight.save(full.view(), &draft, &long, c"Oak").is_none());
        assert_eq!(tight.macros.view().at(0).text(c"name"), c"sill");
        assert_eq!(book.save(p.view(), &draft, c"trim", c"Oak"), Some(0));
        assert!(book.commit(p.edit()));
        let note = p.view().field(c"cameras").at(1).field(c"notes").at(1);
        assert_eq!(note.text(c"text"), c"Use %trim%");
        let labels = p.view().settings().field(c"viewLabels");
        let door = labels.field(c"section").field(c"doors");
        assert_eq!(door.text(c"text"), c"%trim% + size");
        assert_eq!(p.view().field(c"annotations").at(0).text(c"text"), c"%trim%");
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
