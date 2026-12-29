use crate::*;
use std::ffi::CStr;
fn dots(x: f64) -> i32 {
    return (clamp(round((x * 102.0f64)), ((-100000i32) as f64), 100000.0f64) as i32);
}

fn box_(x: f64, y: f64, w: f64, h: f64) -> tagRECT {
    return tagRECT {
        left: dots(x),
        top: dots(y),
        right: dots((x + w)),
        bottom: dots((y + h)),
    };
}

/// # Safety
/// Resolve schedule columns only on the current editor thread.
unsafe fn item_box(item: PlanRef<'_>) -> tagRECT {
    let size = if item.is(c"kind", c"schedule") {
        unsafe { placed_schedule_size(item) }
    } else {
        v(item.num(c"w"), item.num(c"h"))
    };
    box_(item.num(c"x"), item.num(c"y"), size.x, size.y)
}

/// # Safety
/// The selected font and drawing DC are available for this label only.
unsafe fn sheet_label(dc: *mut c_void, r: tagRECT, s: &CStr) {
    if s.is_empty() {
        return;
    }
    let mut w = [0; 4096];
    write_wide_label(&mut w, s);
    let Some(font) = UiFont::new(-dots(12. / 72.), 0, 700, false, false, 4) else {
        return;
    };
    let Some(mut run) = (unsafe { font.select(dc) }) else {
        return;
    };
    run.align_left();
    run.centered_or_wrapped(r, wide_content(&w), true);
}

unsafe fn border(dc: *mut c_void, r: tagRECT) {
    Rectangle(dc, (r).left, (r).top, (r).right, (r).bottom);
}

unsafe fn line(dc: *mut c_void, x: i32, y: i32, u: i32, z: i32) {
    MoveToEx(dc, x, y, null_mut::<tagPOINT>());
    LineTo(dc, u, z);
}

pub(crate) fn printed_scale(item: PlanRef<'_>) -> std::ffi::CString {
    let index = scale_of(item);
    let mut text = scales[index].name.text().to_bytes().to_vec();
    if imperial_scale(index) {
        text.extend_from_slice(b"\" = 1'-0\"")
    }
    std::ffi::CString::new(text).unwrap_or_default()
}

fn sheet_scale(items: PlanRef<'_>) -> std::ffi::CString {
    let mut scale = None;
    for item in items
        .children()
        .filter(|row| row.is(c"kind", c"plan") || row.is(c"kind", c"elevation"))
    {
        let next = printed_scale(item);
        if scale.as_ref().is_some_and(|old| old != &next) {
            return c"AS NOTED".to_owned();
        }
        scale = Some(next);
    }
    scale.unwrap_or_default()
}

pub(crate) fn local_calendar_date() -> String {
    let mut t = _SYSTEMTIME::default();
    // SAFETY: Windows fills this one local SYSTEMTIME synchronously.
    unsafe { GetLocalTime(&mut t) };
    format!("{:04}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay)
}

/// Unknown names stay literal. Scan at most the longest supported key
/// between percent signs, even if a drawing contains an enormous note.
pub(crate) fn expand_sheet_text(
    mut input: &[u8],
    layout: PlanRef<'_>,
    sheet: PlanRef<'_>,
    today: &[u8],
    live: &dyn Fn(&[u8]) -> Option<String>,
) -> [i8; 4096] {
    let mut out = [0i8; 4096];
    let pages = layout.field(c"sheets");
    let page = pages
        .children()
        .position(|p| p.same_node(sheet))
        .unwrap_or(0);
    let page = (page + 1).to_string();
    let total = pages.count().to_string();
    let title = layout.field(c"titleBlock");
    let date = title.text(c"date").to_bytes();
    let scale = sheet_scale(sheet.field(c"items"));
    let fields: [(&[u8], &[u8]); 15] = [
        (b"page", page.as_bytes()),
        (b"numpages", total.as_bytes()),
        (b"sheet_name", sheet.text(c"name").to_bytes()),
        (b"sheet_number", sheet.text(c"number").to_bytes()),
        (b"scale", scale.to_bytes()),
        (b"today", today),
        (b"date", if date.is_empty() { today } else { date }),
        (b"project", title.text(c"project").to_bytes()),
        (b"address", title.text(c"address").to_bytes()),
        (b"client", title.text(c"client").to_bytes()),
        (b"designer", title.text(c"designer").to_bytes()),
        (b"company", title.text(c"company").to_bytes()),
        (b"phone", title.text(c"phone").to_bytes()),
        (b"revision", title.text(c"revision").to_bytes()),
        (b"notes", title.text(c"notes").to_bytes()),
    ];
    let mut dest = &mut out[..4095];
    while !input.is_empty() && !dest.is_empty() {
        let mut take = 1;
        let mut text = &input[..1];
        let value;
        if input[0] == b'%' {
            if let Some((key, value)) = fields.iter().find(|(key, _)| {
                input.get(1 + key.len()) == Some(&b'%')
                    && input[1..1 + key.len()].eq_ignore_ascii_case(key)
            }) {
                text = value;
                take = key.len() + 2;
            } else if let Some(n) = macro_token(input) {
                if let Some(found) = live(&input[1..=n]) {
                    value = found;
                    text = value.as_bytes();
                    take = n + 2;
                }
            }
        }
        let size = text.len().min(dest.len());
        for (slot, &byte) in dest[..size].iter_mut().zip(text) {
            *slot = byte as i8;
        }
        dest = &mut dest[size..];
        input = &input[take..];
    }
    out
}

fn sheet_words(input: &CStr, layout: PlanRef<'_>, sheet: PlanRef<'_>) -> [i8; 4096] {
    expand_sheet_text(
        input.to_bytes(),
        layout,
        sheet,
        local_calendar_date().as_bytes(),
        &|name| {
            // SAFETY: the editor thread owns the plan, which stays
            // unchanged while one page is measured or drawn.
            unsafe { sheet_plan(layout) }.and_then(|plan| smart_macros::sheet_value(plan, name))
        },
    )
}

/// The plan that owns this layout. Drafts of other plans have none.
unsafe fn sheet_plan<'a>(layout: PlanRef<'_>) -> Option<PlanRef<'a>> {
    if !editor_available() || rendering_copy() {
        return None;
    }
    // SAFETY: the caller keeps the active plan alive and unchanged.
    let plan = unsafe { PlanRef::from_raw(plan()) };
    (!layout.is_null() && plan.field(c"layout").same_node(layout)).then_some(plan)
}

/// # Safety
/// The output has room for 4096 bytes. Strings and trees must remain
/// readable until expansion finishes. The native caller owns the buffer.
#[no_mangle]
pub unsafe extern "C" fn page_macros(
    out: *mut i8,
    s: *mut i8,
    layout: *mut Json,
    sheet: *mut Json,
) {
    if out.is_null() {
        return;
    }
    let input = if s.is_null() {
        c""
    } else {
        unsafe { CStr::from_ptr(s) }
    };
    let result = sheet_words(input, unsafe { PlanRef::from_raw(layout) }, unsafe {
        PlanRef::from_raw(sheet)
    });
    let used = fixed_cstr(&result).count_bytes() + 1;
    // SAFETY: one terminated local result, at most 4096 bytes.
    unsafe { std::ptr::copy_nonoverlapping(result.as_ptr(), out, used) };
}

#[test]
fn page_fields_keep_unrecognized_text_and_do_not_expand_a_value_twice() {
    let layout=json::Owned::from_bytes(br#"{"titleBlock":{"notes":"%page%","date":"12/18","client":"Kay"},"sheets":[{},{"number":"X-9","name":"Roof","items":[{"kind":"plan","scale":"1:20"},{"kind":"elevation","scale":"1:50"}]}]}"#).unwrap();
    let page = layout.view().field(c"sheets").at(1);
    let result=expand_sheet_text(b"%page%/%NUMPAGES% %sheet_NUMBER% %sHeet_Name% %date% %today% %scale% %unknown% %notes% %%client%",layout.view(),page,b"12/19",&|_|None);
    assert_eq!(
        fixed_cstr(&result),
        c"2/2 X-9 Roof 12/18 12/19 AS NOTED %unknown% %page% %Kay"
    );
    let text = expand_sheet_text(
        b"%date% %page% %scale%",
        layout.view().field(c"sheets"),
        PlanRef::empty(),
        b"1/1",
        &|_| None,
    );
    assert_eq!(fixed_cstr(&text), c"1/1 1 ");
}

#[test]
fn expanded_sheet_text_reserves_its_terminator_even_inside_a_substitution() {
    let mut source = vec![b'-'; 4093];
    source.extend_from_slice(b"%today% too long");
    let text = expand_sheet_text(&source, PlanRef::empty(), PlanRef::empty(), b"2026-01-01", &|_| None);
    assert_eq!(fixed_cstr(&text).count_bytes(), 4095);
    assert_eq!(&text[4093..], &[50, 48, 0]);
    let mixed = json::Owned::from_bytes(
        br#"[{"kind":"plan"},{"kind":"plan","scale":"1/4"},{"kind":"image","scale":"1:50"}]"#,
    )
    .unwrap();
    assert_eq!(sheet_scale(mixed.view()).as_c_str(), c"1/4\" = 1'-0\"");
}

/// # Safety
/// The caller lends the drawing DC and n readable UTF-16 units.
#[no_mangle]
pub unsafe extern "C" fn paper_line(dc: *mut c_void, r: tagRECT, w: *mut u16, n: i32, align: i32) {
    if w.is_null() || n <= 0 {
        return;
    }
    // SAFETY: n is a positive native count. No input pointer escapes.
    let units = unsafe { std::slice::from_raw_parts(w, n as usize) };
    unsafe { fitted_paper_line(dc, r, units, align) }
}

/// Keep valid surrogate pairs together. A lone surrogate still occupies
/// one position, as in the native paper measurement routine.
fn paper_characters(mut text: &[u16]) -> impl Iterator<Item = &[u16]> {
    std::iter::from_fn(move || {
        let &first = text.first()?;
        let pair = (0xd800..=0xdbff).contains(&first)
            && text.get(1).is_some_and(|u| (0xdc00..=0xdfff).contains(u));
        let (current, rest) = text.split_at(1 + usize::from(pair));
        text = rest;
        Some(current)
    })
}

#[derive(Default)]
struct SheetText {
    x: f64,
    y: f64,
    w: f64,
    size: f64,
    align: i32,
    bold: bool,
    limit: Option<usize>,
}

impl SheetText {
    /// All text supplied here comes from a bounded 4096-unit field.
    /// Blank paragraphs count towards height even when there is no ink.
    fn lines(&self, mut text: &[u16], mut emit: impl FnMut(usize, &[u16])) -> usize {
        let mut line = Vec::with_capacity(text.len());
        let mut n = 0;
        let available = self.w * 1000. / self.size + 1e-7;
        let advance = |c: &[u16]| f64::from(paper_advance(c[0], self.bold));
        let space = f64::from(paper_advance(32, self.bold));
        let limit = self.limit.unwrap_or(usize::MAX);
        if limit == 0 {
            return 0;
        }
        loop {
            let end = text
                .iter()
                .position(|c| matches!(c, 10 | 13))
                .unwrap_or(text.len());
            let mut width = 0.;
            for word in text[..end]
                .split(|&unit| unit == 32)
                .filter(|w| !w.is_empty())
            {
                let word_width = paper_characters(word).map(advance).sum::<f64>();
                if !line.is_empty() && width + space + word_width > available {
                    emit(n, &line);
                    n += 1;
                    if n >= limit {
                        return n;
                    }
                    line.clear();
                    width = 0.;
                }
                if !line.is_empty() {
                    line.push(32);
                    width += space
                }
                for ch in paper_characters(word) {
                    let next = advance(ch);
                    if !line.is_empty() && width + next > available {
                        emit(n, &line);
                        n += 1;
                        if n >= limit {
                            return n;
                        }
                        line.clear();
                        width = 0.;
                    }
                    width += next;
                    line.extend_from_slice(ch);
                }
            }
            emit(n, &line);
            n += 1;
            if n >= limit || end == text.len() {
                return n;
            }
            line.clear();
            let skip = if text[end..].starts_with(&[13, 10]) {
                2
            } else {
                1
            };
            text = &text[end + skip..];
        }
    }
    fn bounds(&self, index: usize) -> tagRECT {
        box_(
            self.x,
            self.y + index as f64 * self.size * 1.25,
            self.w,
            self.size * 1.25,
        )
    }

    fn display(&self, run: Option<&TextRun<'_>>, text: &[u16]) -> usize {
        let draw = |index, units: &[u16]| {
            if let Some(run) = run.filter(|_| !units.is_empty()) {
                run.fitted(self.bounds(index), units, self.align)
            }
        };
        if self.limit == Some(1) {
            draw(0, text);
            1
        } else {
            self.lines(text, draw)
        }
    }
}

struct SheetNote {
    text: [u16; 4096],
    style: SheetText,
    pad: f64,
}

impl SheetNote {
    fn new(layout: PlanRef<'_>, page: PlanRef<'_>, item: PlanRef<'_>) -> Self {
        let expanded = sheet_words(item.text(c"text"), layout, page);
        let mut text = [0; 4096];
        write_wide(&mut text, fixed_cstr(&expanded));
        let size = clamp(item.number(c"fontSize", 12.), 2., 144.) / 72.;
        let pad = if item.flag(c"border") {
            fmax(0.06, size * 0.5)
        } else {
            0.
        };
        let style = SheetText {
            x: item.num(c"x") + pad,
            y: item.num(c"y") + pad,
            w: fmax(0.1, item.num(c"w") - 2. * pad),
            size,
            align: if item.is(c"align", c"right") {
                2
            } else if item.is(c"align", c"center") {
                1
            } else {
                0
            },
            bold: item.flag(c"bold"),
            limit: None,
        };
        Self { text, style, pad }
    }

    fn height(&self, lines: usize) -> f64 {
        self.pad * 2.
            + lines.saturating_sub(1) as f64 * self.style.size * 1.25
            + self.style.size * 1.21
    }
}

pub(crate) fn sheet_note_height(layout: PlanRef<'_>, page: PlanRef<'_>, item: PlanRef<'_>) -> f64 {
    let note = SheetNote::new(layout, page, item);
    note.height(note.style.lines(wide_content(&note.text), |_, _| {}))
}

/// # Safety
/// The DC remains live through the text and border passes. All trees
/// are read only for this synchronous draw.
unsafe fn draw_sheet_note(
    dc: *mut c_void,
    layout: PlanRef<'_>,
    page: PlanRef<'_>,
    item: PlanRef<'_>,
) -> f64 {
    let note = SheetNote::new(layout, page, item);
    let style = &note.style;
    let font = UiFont::new(
        -dots(style.size),
        0,
        if style.bold { 700 } else { 400 },
        item.flag(c"italic"),
        item.flag(c"underline"),
        4,
    );
    let lines = {
        // SAFETY: the caller keeps this DC live, and the font outlives
        // the saved selection even on early return.
        let mut run = font.as_ref().and_then(|font| unsafe { font.select(dc) });
        if let Some(active) = run.as_mut() {
            active.align_left()
        }
        style.display(run.as_ref(), wide_content(&note.text))
    };
    let height = note.height(lines);
    if note.pad != 0. {
        if let Some(_saved) = unsafe { SavedDc::save(dc) } {
            // SAFETY: the stock brush is borrowed on the saved DC.
            unsafe {
                SelectObject(dc, GetStockObject(5));
                border(
                    dc,
                    box_(item.num(c"x"), item.num(c"y"), item.num(c"w"), height),
                );
            }
        }
    }
    height
}

/// # Safety
/// Native callers lend the sheet trees for the measurement and, when
/// drawing, a live DC. Passing a null DC only measures the note.
#[no_mangle]
pub unsafe extern "C" fn sheet_text(
    dc: *mut c_void,
    layout: *mut Json,
    sheet: *mut Json,
    o: *mut Json,
) -> f64 {
    let (layout, sheet, item) = unsafe {
        (
            PlanRef::from_raw(layout),
            PlanRef::from_raw(sheet),
            PlanRef::from_raw(o),
        )
    };
    if dc.is_null() {
        sheet_note_height(layout, sheet, item)
    } else {
        unsafe { draw_sheet_note(dc, layout, sheet, item) }
    }
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct TitleCell {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub pad: f64,
    pub scale: f64,
}
const TITLE_BOLD: i32 = 1;
const TITLE_CENTER: i32 = 2;
const TITLE_MUTED: i32 = 4;
const TITLE_UPPER: i32 = 8;
impl TitleCell {
    fn value(
        self,
        canvas: &mut SavedDc,
        top: f64,
        text: &CStr,
        pts: f64,
        flags: i32,
        lines: usize,
    ) -> f64 {
        if text.is_empty() || lines == 0 {
            return 0.;
        }
        let width = self.w - 2. * self.pad;
        let size = pts * self.scale / 72.;
        if width <= 0. || size <= 0. {
            return 0.;
        }
        let remaining = floor((self.h - top + 1e-5) / (size * 1.25)) as usize;
        if remaining == 0 {
            return 0.;
        }
        let mut label = [0u16; 4096];
        write_wide_label(&mut label, text);
        let len = wide_content(&label).len();
        if flags & TITLE_UPPER != 0 && len != 0 {
            upper_wide(&mut label[..len]);
        }
        let bold = flags & TITLE_BOLD != 0;
        let style = SheetText {
            x: self.x + self.pad,
            y: self.y + top,
            w: width,
            size,
            align: i32::from(flags & TITLE_CENTER != 0),
            bold,
            limit: Some(lines.min(remaining)),
        };
        let font = UiFont::new(
            -dots(size).max(1),
            0,
            if bold { 700 } else { 400 },
            false,
            false,
            4,
        );
        let mut run = font.as_ref().and_then(|font| canvas.font(font));
        if let Some(active) = run.as_mut() {
            active.style(
                if flags & TITLE_MUTED != 0 {
                    0x545859
                } else {
                    0
                },
                0,
                None,
            );
        }
        style.display(run.as_ref(), &label[..len]) as f64 * size * 1.25
    }

    fn caption(self, canvas: &mut SavedDc, label: &CStr) -> f64 {
        let pts = 5.5 * fmax(self.scale, 0.85) / self.scale;
        self.pad
            + self.value(
                canvas,
                self.pad,
                label,
                pts,
                TITLE_BOLD | TITLE_MUTED | TITLE_UPPER,
                1,
            )
            + 0.04 * self.scale
    }
}

struct TitleGrid {
    right: bool,
    cells: [TitleCell; 6],
    width: f64,
    height: f64,
}

fn title_label(prefix: &[u8], text: &CStr, limit: usize) -> std::ffi::CString {
    let bytes = text.to_bytes();
    let parts = bytes[..bytes.len().min(limit)].utf8_chunks();
    let mut line = prefix.to_vec();
    for part in parts {
        line.extend_from_slice(part.valid().as_bytes())
    }
    std::ffi::CString::new(line).unwrap_or_default()
}

impl TitleGrid {
    fn new(b: PaperFrame) -> Option<Self> {
        let right = b.right > 0.;
        if !right && b.bottom == 0. {
            return None;
        }
        let (mut x, mut y, width, height, mut scale) = if right {
            (
                b.w - b.m - b.right,
                b.m,
                b.right,
                b.h - 2. * b.m,
                b.right / 3.25,
            )
        } else {
            (
                b.m,
                b.h - b.m - b.bottom,
                b.w - 2. * b.m,
                b.bottom,
                b.bottom / 1.2,
            )
        };
        let mut notes = height - 5.35 * scale;
        if right && notes < 0.25 {
            notes = 0.25;
            scale = (height - notes) / 5.35;
        }
        let pad = if right { 0.12 } else { 0.08 } * scale + 0.02;
        let fractions = [0.2, 0.27, 0.18, 0.11, 0.15, 0.09];
        let heights = [
            1.05 * scale,
            1.6 * scale,
            notes,
            0.55 * scale,
            0.9 * scale,
            1.25 * scale,
        ];
        let cells = std::array::from_fn(|i| {
            let (w, h) = if right {
                (width, heights[i])
            } else {
                (width * fractions[i], height)
            };
            let cell = TitleCell {
                x,
                y,
                w,
                h,
                pad,
                scale,
            };
            if right {
                y += h
            } else {
                x += w
            }
            cell
        });
        Some(Self {
            right,
            cells,
            width,
            height,
        })
    }

    fn rule(&self, i: usize, cell: TitleCell) -> (V, V) {
        let start = v(cell.x, cell.y);
        let end = if self.right == (i == 0) {
            v(cell.x, cell.y + self.height)
        } else {
            v(cell.x + self.width, cell.y)
        };
        (start, end)
    }

    fn labels(&self, canvas: &mut SavedDc, layout: PlanRef<'_>, page: PlanRef<'_>) {
        let title = layout.field(c"titleBlock");
        let [by, project, notes, mut date, sheet, number] = self.cells;
        let right = self.right;
        let company = title.text(c"company");
        let designer = title.text(c"designer");
        let client = title.text(c"client");
        let minor = if right { 7.5 } else { 7. };
        let body = if right { 8. } else { 7. };
        let mut top = by.caption(canvas, c"Designed by");
        top += by.value(
            canvas,
            top,
            if company.is_empty() {
                designer
            } else {
                company
            },
            if right { 11. } else { 10. },
            TITLE_BOLD,
            2,
        );
        if !company.is_empty() {
            top += by.value(canvas, top, designer, minor, 0, 1);
        }
        by.value(canvas, top, title.text(c"phone"), minor, 0, 1);

        let max = if right { 2 } else { 1 };
        let mut top = project.caption(canvas, c"Project");
        top += project.value(
            canvas,
            top,
            title.text(c"project"),
            if right { 13. } else { 12. },
            TITLE_BOLD,
            max,
        );
        top += project.value(canvas, top, title.text(c"address"), body, 0, max + 1);
        if !client.is_empty() {
            project.value(
                canvas,
                top,
                &title_label(b"Client: ", client, 4080),
                body,
                0,
                max,
            );
        }
        let top = notes.caption(canvas, c"Notes");
        notes.value(
            canvas,
            top,
            title.text(c"notes"),
            if right { 7. } else { 6.5 },
            0,
            512,
        );

        if right {
            date.w *= 0.5
        } else {
            date.h *= 0.5
        }
        let when = sheet_words(c"%date%", layout, page);
        for (label, value) in [
            (c"Date", fixed_cstr(&when)),
            (c"Revision", title.text(c"revision")),
        ] {
            let top = date.caption(canvas, label);
            date.value(
                canvas,
                fmax(top, date.h - date.pad - 0.14 * date.scale),
                value,
                if right { 8.5 } else { 8. },
                0,
                1,
            );
            if right {
                date.x += date.w
            } else {
                date.y += date.h
            }
        }

        let top = sheet.caption(canvas, c"Sheet title");
        sheet.value(
            canvas,
            top,
            page.text(c"name"),
            if right { 11.5 } else { 10. },
            TITLE_BOLD | TITLE_UPPER,
            2,
        );
        let scale = sheet_scale(page.field(c"items"));
        if !scale.is_empty() {
            sheet.value(
                canvas,
                sheet.h - sheet.pad - 0.125 * sheet.scale,
                &title_label(b"SCALE: ", &scale, 115),
                minor,
                TITLE_MUTED,
                1,
            );
        }
        let top = number.caption(canvas, c"Sheet");
        number.value(
            canvas,
            top,
            page.text(c"number"),
            if right { 34. } else { 26. },
            TITLE_BOLD | TITLE_CENTER,
            1,
        );
        let index = sheet_words(c"%page% OF %numpages%", layout, page);
        number.value(
            canvas,
            number.h - number.pad - 0.14 * number.scale,
            fixed_cstr(&index),
            body,
            TITLE_BOLD | TITLE_CENTER | TITLE_MUTED,
            1,
        );
    }
}

/// # Safety
/// Borrow a live editor DC for the whole draw. The saved selection must
/// drop before either pen can be deleted.
unsafe fn title_block(dc: *mut c_void, layout: PlanRef<'_>, page: PlanRef<'_>, b: PaperFrame) {
    let width = if fmax(b.w, b.h) >= 22. { 0.7 } else { 0.5 };
    let Some(outer) = DrawingObject::solid_pen(dots(width / 25.4), 0) else {
        return;
    };
    let Some(divider) = DrawingObject::solid_pen(dots(0.5 / 25.4), 0) else {
        return;
    };
    let Some(mut saved) = (unsafe { SavedDc::save(dc) }) else {
        return;
    };
    // SAFETY: both pens outlive this saved level. Stock pens are borrowed.
    unsafe {
        SelectObject(dc, outer.raw());
        SetTextAlign(dc, 0);
        if layout.field(c"defaults").option(c"border", true) {
            border(dc, box_(b.m, b.m, b.w - 2. * b.m, b.h - 2. * b.m));
        }
    }
    let Some(grid) = TitleGrid::new(b) else {
        return;
    };
    for (i, &cell) in grid.cells.iter().enumerate() {
        let (a, z) = grid.rule(i, cell);
        unsafe {
            SelectObject(
                dc,
                if matches!(i, 0 | 5) {
                    divider.raw()
                } else {
                    GetStockObject(7)
                },
            );
            line(dc, dots(a.x), dots(a.y), dots(z.x), dots(z.y));
        }
    }
    let c = grid.cells[3];
    let end = v(c.x + c.w, c.y + c.h);
    let (a, z) = if grid.right {
        let mid = c.x + c.w * 0.5;
        (v(mid, c.y), v(mid, end.y))
    } else {
        let mid = c.y + c.h * 0.5;
        (v(c.x, mid), v(end.x, mid))
    };
    unsafe {
        SelectObject(dc, GetStockObject(7));
        line(dc, dots(a.x), dots(a.y), dots(z.x), dots(z.y));
    }
    grid.labels(&mut saved, layout, page);
}

#[test]
fn paper_word_wrap_handles_spaces_pairs_line_endings_and_the_last_empty_row() {
    let mut style = SheetText {
        w: 100.,
        size: 1.,
        ..Default::default()
    };
    let mut rows = Vec::new();
    let words: Vec<_> = "  a   b\t c\r\n\r\n  \nlast\r".encode_utf16().collect();
    style.lines(&words, |_, text| {
        rows.push(String::from_utf16(text).unwrap())
    });
    assert_eq!(rows, ["a b\t c", "", "", "last", ""]);
    style.w = 0.01;
    rows.clear();
    let words: Vec<_> = "A🌆B".encode_utf16().collect();
    style.lines(&words, |_, text| {
        rows.push(String::from_utf16(text).unwrap())
    });
    assert_eq!(rows, ["A", "🌆", "B"]);
    style.limit = Some(2);
    assert_eq!(style.lines(&words, |_, _| {}), 2);
    assert_eq!(
        paper_characters(&[0xd800, 0xd800, 0xdc00, 0xdc00])
            .map(|s| s.len())
            .collect::<Vec<_>>(),
        [1, 2, 1]
    );
}

#[test]
fn title_grids_align_all_six_cells_and_keep_the_minimum_notes_area() {
    for right in [true, false] {
        let frame = PaperFrame {
            w: 11.,
            h: 6.,
            m: 0.5,
            right: if right { 3.25 } else { 0. },
            bottom: if right { 0. } else { 1.2 },
            pad: 0.2,
        };
        let grid = TitleGrid::new(frame).unwrap();
        let end = grid.cells[5];
        assert!((end.x + end.w - 10.5).abs() < 1e-9);
        assert!((end.y + end.h - 5.5).abs() < 1e-9);
        if right {
            assert_eq!(grid.cells[2].h, 0.25)
        }
    }
    assert!(TitleGrid::new(PaperFrame {
        w: 11.,
        h: 8.5,
        m: 0.5,
        pad: 0.2,
        right: 0.,
        bottom: 0.
    })
    .is_none());
    assert_eq!(
        title_label(b"Client: ", c"José", 4).as_c_str(),
        c"Client: Jos"
    );
}

/* Share the plan renderer. All viewport overrides are local to this draw, including the saved layer set. */

fn level_index(levels: PlanRef<'_>, id: &CStr) -> Option<i32> {
    if id.is_empty() {
        return None;
    }
    let level = levels
        .children()
        .enumerate()
        .filter(|(_, floor)| floor.is(c"id", id))
        .map(|(i, _)| i)
        .last()?;
    i32::try_from(level).ok()
}

struct DetailViewport {
    id: std::ffi::CString,
    level_id: std::ffi::CString,
    overlay: bool,
}

/// All inputs for one plan viewport are copied before changing editor
/// layers. No text from the drawing is borrowed while the override is live.
struct SheetViewport {
    level: i32,
    level_id: std::ffi::CString,
    options: PlanOutputOptions,
    center: V,
    divisor: f64,
    detail: Option<DetailViewport>,
}

impl SheetViewport {
    fn read(drawing: PlanRef<'_>, item: PlanRef<'_>) -> Option<Self> {
        let levels = drawing.field(c"levels");
        let detail_id = item.text(c"detailId");
        if !detail_id.is_empty() {
            if drawing.field(c"cadBlockDefs").find_id(detail_id).is_null() {
                return None;
            }
            let level = level_index(levels, item.text(c"levelId")).unwrap_or(0);
            let level_id = levels.at(level).id();
            return Some(Self {
                level,
                level_id: level_id.to_owned(),
                options: PlanOutputOptions::read(item),
                center: v(item.num(c"cx"), item.num(c"cy")),
                divisor: divisor_of(item),
                detail: Some(DetailViewport {
                    id: detail_id.to_owned(),
                    level_id: level_id.to_owned(),
                    overlay: item.flag(c"overlay"),
                }),
            });
        }
        let saved = item
            .flag(c"followView")
            .then(|| SavedPlanView::read(drawing, item.text(c"layerSetId")))
            .flatten();
        let (level_id, center) = match saved {
            Some(saved) => (saved.level, saved.center),
            None => (
                item.text(c"levelId").to_owned(),
                v(item.num(c"cx"), item.num(c"cy")),
            ),
        };
        let level = level_index(levels, &level_id)?;
        Some(Self {
            level,
            level_id,
            options: PlanOutputOptions::read(item),
            center,
            divisor: divisor_of(item),
            detail: None,
        })
    }

    /// # Safety
    /// Use on the editor thread with the drawing used to resolve the floor.
    /// Keep the DC live and exclusively available until the clip is restored.
    unsafe fn draw(self, dc: *mut c_void, rect: tagRECT) -> bool {
        let (Some(w), Some(h), Some(x), Some(y)) = (
            rect.right.checked_sub(rect.left).filter(|n| *n > 0),
            rect.bottom.checked_sub(rect.top).filter(|n| *n > 0),
            rect.left.checked_neg(),
            rect.top.checked_neg(),
        ) else {
            return false;
        };
        let Some(mut saved) = (unsafe { gdi::SavedDc::save(dc) }) else {
            return false;
        };
        // SAFETY: translation affects only the saved level on this DC.
        if !saved.clip(rect) || unsafe { OffsetWindowOrgEx(dc, x, y, null_mut()) } == 0 {
            return false;
        }
        let drawn = {
            // SAFETY: the guard restores the editor before the DC is released.
            let _output = unsafe {
                PlanOutput::begin(
                    self.level,
                    self.options,
                    self.center,
                    102. / self.divisor,
                    w,
                    h,
                )
            };
            if let Some(detail) = &self.detail {
                unsafe { render_detail(dc, &detail.id, &detail.level_id, detail.overlay) }
            } else {
                unsafe { render_plan(dc) };
                true
            }
        };
        saved.restore() && drawn
    }
}

/// # Safety
/// The DC and item must be live on the editor thread through the draw.
/// The item may not be part of the temporary editor layer override.
unsafe fn viewport(dc: *mut c_void, layout: PlanRef<'_>, item: PlanRef<'_>, r: tagRECT) -> bool {
    let view = {
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        SheetViewport::read(drawing, item)
    };
    let Some(view) = view else {
        return false;
    };
    if !unsafe { view.draw(dc, r) } {
        return false;
    }
    if item.flag(c"border") {
        unsafe { border(dc, r) };
    }
    if item.flag(c"showTitle") {
        let title = sheet_view_caption(layout, item, b"    ", &printed_scale(item));
        unsafe {
            sheet_label(
                dc,
                tagRECT {
                    left: r.left,
                    top: r.bottom.saturating_add(3),
                    right: r.right,
                    bottom: r.bottom.saturating_add(40),
                },
                fixed_cstr(&title),
            )
        };
    }
    true
}

fn measured_detail_extent(lib: PlanRef<'_>, drawing: PlanRef<'_>, item: PlanRef<'_>) -> Bounds {
    let detail_id = item.text(c"detailId");
    if detail_id.is_empty() || drawing.field(c"cadBlockDefs").find_id(detail_id).is_null() {
        return Bounds::default();
    }
    let block = detail_block(detail_id, item.text(c"levelId"));
    block_extent(lib, drawing, block.view())
}

fn wall_extent(walls: PlanRef<'_>, level: &CStr) -> Bounds {
    let mut bounds = Bounds::default();
    for all in [false, true] {
        for wall in walls.children().filter(|w| all || w.is(c"levelId", level)) {
            grow(&mut bounds, wall.point(c"a"));
            grow(&mut bounds, wall.point(c"b"));
        }
        if bounds.valid {
            return bounds;
        }
    }
    Bounds {
        lo: v(0., 0.),
        hi: v(480., 360.),
        valid: true,
    }
}

/// # Safety
/// Keep the drawing current on the editor thread while measuring the view.
/// The item must not overlap the active layer field in the drawing.
pub(crate) unsafe fn measured_sheet_extent(item: PlanRef<'_>) -> Bounds {
    let view = {
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        if !item.text(c"detailId").is_empty() {
            return measured_detail_extent(
                unsafe { PlanRef::from_raw(scene_library().data) },
                drawing,
                item,
            );
        }
        SheetViewport::read(drawing, item)
    };
    let resolved_level = if let Some(view) = view {
        let level_id = view.level_id;
        let bounds = {
            // SAFETY: this scope restores all view overrides even on failure.
            let _output = unsafe {
                PlanOutput::begin(
                    view.level,
                    view.options,
                    view.center,
                    102. / 48.,
                    2048,
                    2048,
                )
            };
            unsafe { measure_plan() }
        };
        if bounds.valid {
            return bounds;
        }
        Some(level_id)
    } else {
        None
    };
    let level_id = resolved_level
        .as_deref()
        .unwrap_or_else(|| item.text(c"levelId"));
    wall_extent(
        unsafe { PlanRef::from_raw(plan()) }.field(c"walls"),
        level_id,
    )
}

/// # Safety
/// The native item must be live for the measurement on the editor thread.
#[no_mangle]
pub unsafe extern "C" fn sheet_plan_extent(o: *mut Json) -> Bounds {
    unsafe { measured_sheet_extent(PlanRef::from_raw(o)) }
}

#[test]
fn sheet_viewport_owns_settings_and_uses_the_last_matching_floor() {
    let drawing =
        json::Owned::from_bytes(br#"{"levels":[{"id":"f"},{"id":"x"},{"id":"f"}]}"#).unwrap();
    let view = {
        let item = json::Owned::from_bytes(
            br#"{"levelId":"f","cx":1.75,"cy":-7,"scale":"1:50","layerSetId":"walls"}"#,
        )
        .unwrap();
        SheetViewport::read(drawing.view(), item.view()).unwrap()
    };
    assert_eq!(view.level, 2);
    assert_eq!(view.divisor, 50.);
    assert_eq!((view.center.x, view.center.y), (1.75, -7.));
    assert!(view.detail.is_none());
    assert!(SheetViewport::read(drawing.view(), PlanRef::empty()).is_none());
}

#[test]
fn sheet_viewport_resolves_follow_view_and_falls_back_when_detached() {
    let drawing = json::Owned::from_bytes(
        br#"{"levels":[{"id":"a"},{"id":"b"}],"layerSets":[
            {"id":"live","planPosition":{"levelId":"b","cx":42.5,"cy":-11.25,"zoom":4.0}},
            {"id":"no_pos"},
            {"id":"bad_floor","planPosition":{"levelId":"deleted","cx":1,"cy":2,"zoom":2}},
            {"id":"partial","planPosition":{"levelId":"b","cx":1}}]}"#,
    )
    .unwrap();
    let attached = json::Owned::from_bytes(
        br#"{"kind":"plan","followView":true,"layerSetId":"live","levelId":"a","cx":5,"cy":6,"scale":"1/8"}"#,
    )
    .unwrap();
    let view = SheetViewport::read(drawing.view(), attached.view()).unwrap();
    assert_eq!(view.level, 1);
    assert_eq!(view.level_id.as_c_str(), c"b");
    assert_eq!((view.center.x, view.center.y), (42.5, -11.25));
    assert_eq!(view.divisor, 96.);
    assert!(view.detail.is_none());

    let ordinary = json::Owned::from_bytes(
        br#"{"kind":"plan","layerSetId":"live","levelId":"a","cx":5,"cy":6,"scale":"1/8"}"#,
    )
    .unwrap();
    let view = SheetViewport::read(drawing.view(), ordinary.view()).unwrap();
    assert_eq!(view.level, 0);
    assert_eq!(view.level_id.as_c_str(), c"a");
    assert_eq!((view.center.x, view.center.y), (5., 6.));
    assert_eq!(view.divisor, 96.);

    for set in [c"", c"gone", c"no_pos", c"bad_floor", c"partial"] {
        let mut detached = json::Owned::from_bytes(
            br#"{"kind":"plan","followView":true,"levelId":"a","cx":5,"cy":6,"scale":"1/8"}"#,
        )
        .unwrap();
        detached.edit().set_text(c"layerSetId", set);
        let view = SheetViewport::read(drawing.view(), detached.view()).unwrap();
        assert_eq!(view.level, 0);
        assert_eq!(view.level_id.as_c_str(), c"a");
        assert_eq!((view.center.x, view.center.y), (5., 6.));
        assert_eq!(view.divisor, 96.);
    }

    let missing_floor = json::Owned::from_bytes(
        br#"{"kind":"plan","followView":true,"layerSetId":"gone","levelId":"deleted","cx":5,"cy":6}"#,
    )
    .unwrap();
    assert!(SheetViewport::read(drawing.view(), missing_floor.view()).is_none());
    assert_eq!(
        unavailable_item_label(missing_floor.view()),
        c"Missing floor plan"
    );
}

#[test]
fn sheet_viewport_and_extent_resolve_cad_details_without_floor_geometry() {
    let drawing = json::Owned::from_bytes(
        br#"{"levels":[{"id":"f1"},{"id":"f2"}],
            "walls":[{"levelId":"f1","a":{"x":1000,"y":1000},"b":{"x":2000,"y":2000}}],
            "layerSets":[{"id":"live","planPosition":{"levelId":"f2","cx":999,"cy":888,"zoom":3}}],
            "cadBlockDefs":[
                {"id":"d1","name":"Eave","shapes":[{"kind":"line","pts":[{"x":-10,"y":2},{"x":30,"y":14}]}],"texts":[{"kind":"text","at":{"x":0,"y":0},"text":"Note","size":6}]},
                {"id":"empty","shapes":[],"texts":[]}]}"#,
    )
    .unwrap();
    let item = json::Owned::from_bytes(
        br#"{"kind":"plan","detailId":"d1","levelId":"f2","cx":10,"cy":8,"scale":"1","followView":true,"layerSetId":"live"}"#,
    )
    .unwrap();
    let view = SheetViewport::read(drawing.view(), item.view()).unwrap();
    let detail = view.detail.as_ref().unwrap();
    assert_eq!(detail.id.as_c_str(), c"d1");
    assert_eq!(detail.level_id.as_c_str(), c"f2");
    assert_eq!(view.level, 1);
    assert_eq!((view.center.x, view.center.y), (10., 8.));
    assert_eq!(view.divisor, 12.);

    let bounds = measured_detail_extent(PlanRef::empty(), drawing.view(), item.view());
    assert!(
        bounds.valid
            && bounds.lo.x <= -10.
            && bounds.hi.x >= 30.
            && bounds.lo.y <= 2.
            && bounds.hi.y >= 14.
            && bounds.hi.x < 100.
            && bounds.hi.y < 100.
    );

    let deleted_floor = json::Owned::from_bytes(
        br#"{"kind":"plan","detailId":"d1","levelId":"gone","scale":"1"}"#,
    )
    .unwrap();
    let view = SheetViewport::read(drawing.view(), deleted_floor.view()).unwrap();
    assert_eq!(view.level, 0);
    assert_eq!(view.detail.as_ref().unwrap().level_id.as_c_str(), c"f1");

    let missing =
        json::Owned::from_bytes(br#"{"kind":"plan","detailId":"deleted","levelId":"f1"}"#).unwrap();
    assert!(SheetViewport::read(drawing.view(), missing.view()).is_none());
    assert!(!measured_detail_extent(PlanRef::empty(), drawing.view(), missing.view()).valid);
    assert_eq!(unavailable_item_label(missing.view()), c"Missing CAD detail");

    let empty =
        json::Owned::from_bytes(br#"{"kind":"plan","detailId":"empty","levelId":"f1"}"#).unwrap();
    assert!(SheetViewport::read(drawing.view(), empty.view()).is_some());
    assert!(!measured_detail_extent(PlanRef::empty(), drawing.view(), empty.view()).valid);
}

#[test]
fn detail_view_caption_includes_detail_number_only_for_details() {
    let plan = json::Owned::from_bytes(
        br#"{"kind":"plan","title":"First Floor","scale":"1/4","detailNumber":"9"}"#,
    )
    .unwrap();
    let caption = view_caption(plan.view(), b"    ", &printed_scale(plan.view()));
    assert_eq!(fixed_cstr(&caption), c"First Floor    1/4\" = 1'-0\"");

    let detail = json::Owned::from_bytes(
        br#"{"kind":"plan","detailId":"d1","detailNumber":"  3  ","title":"Eave Detail","scale":"1"}"#,
    )
    .unwrap();
    let caption = view_caption(detail.view(), b"    ", &printed_scale(detail.view()));
    assert_eq!(fixed_cstr(&caption), c"3  Eave Detail    1\" = 1'-0\"");

    let number_only = json::Owned::from_bytes(
        br#"{"kind":"plan","detailId":"d1","detailNumber":"A-1","scale":"1"}"#,
    )
    .unwrap();
    let caption = view_caption(
        number_only.view(),
        b"    ",
        &printed_scale(number_only.view()),
    );
    assert_eq!(fixed_cstr(&caption), c"A-1    1\" = 1'-0\"");

    let blank_number = json::Owned::from_bytes(
        br#"{"kind":"plan","detailId":"d1","detailNumber":"   ","title":"Eave Detail","scale":"1"}"#,
    )
    .unwrap();
    let caption = view_caption(
        blank_number.view(),
        b"    ",
        &printed_scale(blank_number.view()),
    );
    assert_eq!(fixed_cstr(&caption), c"Eave Detail    1\" = 1'-0\"");

    let other = json::Owned::from_bytes(br#"{"kind":"image"}"#).unwrap();
    assert_eq!(
        unavailable_item_label(other.view()),
        c"Unavailable view or item"
    );
}

#[test]
fn empty_sheet_measurement_falls_back_to_one_floor_then_all_walls_then_blank_paper() {
    let drawing=json::Owned::from_bytes(br#"[{"levelId":"f","a":{"x":7,"y":2},"b":{"x":9,"y":-1}},{"levelId":"g","b":{"x":25,"y":3}}]"#).unwrap();
    let floor = wall_extent(drawing.view(), c"f");
    assert_eq!(
        (floor.lo.x, floor.hi.x, floor.lo.y, floor.hi.y),
        (7., 9., -1., 2.)
    );
    let all = wall_extent(drawing.view(), c"unknown");
    assert_eq!((all.hi.x, all.hi.y), (25., 3.));
    let blank = wall_extent(PlanRef::empty(), c"");
    assert_eq!((blank.hi.x, blank.hi.y), (480., 360.));
}

fn ink(item: PlanRef<'_>, field: &CStr) -> u32 {
    let rgb = parse_color(item.text(field).to_bytes(), true).unwrap_or(0x242424);
    (rgb & 0xff00) | ((rgb & 0xff) << 16) | (rgb >> 16)
}

fn dot_point(a: V) -> tagPOINT {
    tagPOINT {
        x: clamp(round(a.x), -1000000., 1000000.) as i32,
        y: clamp(round(a.y), -1000000., 1000000.) as i32,
    }
}

fn cloud_arcs(r: tagRECT, mut draw: impl FnMut([tagPOINT; 4])) {
    let (x, y) = (f64::from(r.left), f64::from(r.top));
    let (end, bottom) = (f64::from(r.right), f64::from(r.bottom));
    let corners = [v(x, y), v(end, y), v(end, bottom), v(x, bottom), v(x, y)];
    let arc = clamp(fmin(end - x, bottom - y) * 0.25, 0.12 * 102., 0.45 * 102.);
    for &[start, stop] in corners.array_windows::<2>() {
        let delta = sub(stop, start);
        let count = clamp(round(length(delta) / arc), 1., 2048.) as i32;
        let step = mul(delta, 1. / f64::from(count));
        let offset = mul(perp(step), -0.55);
        for i in 0..count {
            let c = add(start, mul(step, f64::from(i)));
            let next = add(c, step);
            draw([c, add(c, offset), add(next, offset), next].map(dot_point))
        }
    }
}

fn paper_dimension(
    canvas: &mut SavedDc,
    pen: &Stroke<'_>,
    items: PlanRef<'_>,
    item: PlanRef<'_>,
    r: tagRECT,
    units: LengthFormat,
    color: u32,
) {
    let a = v(f64::from(r.left), f64::from(r.top));
    let b = v(f64::from(r.right), f64::from(r.bottom));
    let u = unit(sub(b, a));
    if length(u) < 0.001 {
        return;
    }
    let normal = mul(perp(u), -1.);
    let offset = clamp(item.number(c"offset", 0.375), -5000., 5000.) * 102.;
    let delta = mul(normal, offset);
    let tick = mul(add(u, normal), 102. / 22.627417);
    let extension = mul(normal, copysign(102. / 16., offset));
    let segment = |p, q| {
        pen.segment(dot_point(p), dot_point(q));
    };
    for end in [a, b] {
        let tip = add(end, delta);
        if fabs(offset) > 102. / 16. {
            segment(add(end, extension), add(tip, extension))
        }
        segment(sub(tip, tick), add(tip, tick))
    }
    segment(
        add(sub(a, mul(u, 102. / 16.)), delta),
        add(add(b, mul(u, 102. / 16.)), delta),
    );
    let label = dimension_label(items, item, units);
    let mut angle = atan2(u.y, u.x);
    let pi = std::f64::consts::PI;
    if angle > pi * 0.5 + 1e-6 || angle <= -pi * 0.5 + 1e-6 {
        angle += if angle > 0. { -pi } else { pi }
    }
    let rotation = round(-angle * 1800. / pi) as i32;
    let size = dots(clamp(item.number(c"fontSize", 9.), 3., 144.) / 72.);
    let Some(font) = UiFont::new(-size, rotation, 400, false, false, 4) else {
        return;
    };
    let Some(mut run) = canvas.font(&font) else {
        return;
    };
    let pos = add(
        add(mul(add(a, b), 0.5), delta),
        mul(v(sin(angle), -cos(angle)), f64::from(size) * 0.35),
    );
    run.style(color, 6 | 24, None);
    run.draw(dot_point(pos), &label.encode_utf16().collect::<Vec<_>>());
}

fn detail_label(canvas: &mut SavedDc, r: tagRECT, label: &CStr, size: f64, bold: bool) {
    let mut text = [0; 4096];
    write_wide_label(&mut text, label);
    let text = wide_content(&text);
    let h = clamp(
        f64::from(dots(size / 72.)),
        3.,
        fmax(3., f64::from(r.bottom) - f64::from(r.top)),
    ) as i32;
    let fit = (f64::from(r.right) - f64::from(r.left)) / fmax(1., text.len() as f64 * 0.63);
    let height = fmax(3., fmin(f64::from(h), fit)) as i32;
    let Some(font) = UiFont::new(-height, 0, if bold { 700 } else { 400 }, false, false, 4) else {
        return;
    };
    let Some(run) = canvas.font(&font) else {
        return;
    };
    run.centered_or_wrapped(r, text, false);
}

/// Sheet rectangles originate from dots(), so coordinates are bounded
/// to 100000 in either direction before computing the symbol geometry.
fn detail_symbol(
    canvas: &mut SavedDc,
    pen: &Stroke<'_>,
    layout: PlanRef<'_>,
    page: PlanRef<'_>,
    item: PlanRef<'_>,
    mut r: tagRECT,
) {
    let (cx, cy) = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
    let radius = ((r.right - r.left).min(r.bottom - r.top) / 2).max(1);
    let white = Some(0xffffff);
    if item.is(c"shape", c"box") {
        pen.rectangle(r, white);
    } else {
        r = tagRECT {
            left: cx - radius,
            top: cy - radius,
            right: cx + radius,
            bottom: cy + radius,
        };
        if item.is(c"shape", c"hexagon") {
            let vertices: [tagPOINT; 6] = std::array::from_fn(|i| {
                let angle = i as f64 * std::f64::consts::PI / 3.;
                dot_point(v(
                    f64::from(cx) + f64::from(radius) * cos(angle),
                    f64::from(cy) + f64::from(radius) * sin(angle),
                ))
            });
            pen.polygon(&vertices, white);
        } else {
            pen.ellipse(
                tagPOINT {
                    x: r.left,
                    y: r.top,
                },
                tagPOINT {
                    x: r.right,
                    y: r.bottom,
                },
                white,
            );
        }
    }
    let text = section_label(page_items(layout, page), item);
    let top = sheet_words(&text, layout, page);
    let size = clamp(item.number(c"fontSize", 10.), 3., 144.);
    if item.is(c"shape", c"split") {
        let bottom = sheet_words(item.text(c"sub"), layout, page);
        pen.segment(
            tagPOINT { x: r.left, y: cy },
            tagPOINT { x: r.right, y: cy },
        );
        let left = cx - radius * 2 / 3;
        let right = cx + radius * 2 / 3;
        detail_label(
            canvas,
            tagRECT {
                left,
                top: cy - radius * 4 / 5,
                right,
                bottom: cy,
            },
            fixed_cstr(&top),
            size,
            true,
        );
        detail_label(
            canvas,
            tagRECT {
                left,
                top: cy,
                right,
                bottom: cy + radius * 4 / 5,
            },
            fixed_cstr(&bottom),
            size * 0.8,
            false,
        );
    } else {
        let dx = (r.right - r.left) / 8;
        let dy = (r.bottom - r.top) / 8;
        let height = r.bottom - r.top - 2 * dy;
        let text = fixed_cstr(&top).to_bytes();
        let rows = text.splitn(3, |&byte| byte == b'\n');
        let count = 1 + text.iter().filter(|&&b| b == 10).take(2).count() as i32;
        for (index, line) in rows.enumerate() {
            let label = std::ffi::CString::new(line).unwrap_or_default();
            let y = |n: i32| r.top + dy + n * height / count;
            detail_label(
                canvas,
                tagRECT {
                    left: r.left + dx,
                    top: y(index as i32),
                    right: r.right - dx,
                    bottom: y(index as i32 + 1),
                },
                &label,
                size,
                true,
            );
        }
    }
}

fn arrow_lines(item: PlanRef<'_>, r: tagRECT, mut draw: impl FnMut(tagPOINT, tagPOINT)) {
    let a = v(f64::from(r.left), f64::from(r.top));
    let b = v(f64::from(r.right), f64::from(r.bottom));
    draw(dot_point(a), dot_point(b));
    let direction = unit(sub(b, a));
    for (key, origin, len) in [(c"arrowStart", a, 12.), (c"arrowEnd", b, -12.)] {
        if item.flag(key) {
            for angle in [-0.42, 0.42] {
                let tip = add(origin, rotate(mul(direction, len), angle));
                draw(
                    dot_point(origin),
                    tagPOINT {
                        x: tip.x as i32,
                        y: tip.y as i32,
                    },
                );
            }
        }
    }
}

#[test]
fn cloud_segments_join_at_the_four_corners_and_limit_very_large_sheets() {
    let rect = tagRECT {
        left: 12,
        top: 0,
        right: 450,
        bottom: 250,
    };
    let mut last = (12, 0);
    let mut joins = 0;
    cloud_arcs(rect, |[start, _, _, end]| {
        assert_eq!(last, (start.x, start.y));
        last = (end.x, end.y);
        if [12, 450].contains(&end.x) && [0, 250].contains(&end.y) {
            joins += 1
        }
    });
    assert_eq!(joins, 4);
    let mut n = 0;
    cloud_arcs(
        tagRECT {
            left: i32::MIN,
            top: 0,
            right: i32::MAX,
            bottom: i32::MAX,
        },
        |_| n += 1,
    );
    assert_eq!(n, 4 * 2048);
}

#[test]
fn arrows_keep_both_endpoints_and_reverse_direction_on_the_far_tip() {
    let item = json::Owned::from_bytes(br##"{"arrowStart":true,"arrowEnd":true,"color":"#abc"}"##)
        .unwrap();
    assert_eq!(ink(item.view(), c"color"), 0xccbbaa);
    let mut lines = Vec::new();
    arrow_lines(
        item.view(),
        tagRECT {
            left: 100,
            top: 10,
            right: 0,
            bottom: 10,
        },
        |a, b| lines.push((a.x, a.y, b.x, b.y)),
    );
    assert_eq!(lines.len(), 5);
    assert_eq!(lines[0], (100, 10, 0, 10));
    assert!(lines[1].2 < 100 && lines[3].2 > 0);
}

/// # Safety
/// The editor owns the drawing and lends a live layout, item and sheet DC.
unsafe fn draw_picture(
    dc: *mut c_void,
    layout: PlanRef<'_>,
    item: PlanRef<'_>,
    r: tagRECT,
) -> bool {
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let key = item.text(c"imageId");
    let saved = layout.field(c"_pictures").field(key);
    let value = if saved.is_null() {
        drawing.field(c"layoutImages").field(key)
    } else {
        saved
    };
    if value.as_text().is_empty() {
        return false;
    }
    let mut image = json::Owned::empty_object();
    image.edit().set_text(c"dataUrl", value.as_text());
    let a = v(f64::from(r.left), f64::from(r.top));
    let b = v(f64::from(r.right), a.y);
    let d = v(a.x, f64::from(r.bottom));
    let ok = unsafe { paint_plan_picture(dc, image.view(), a, b, d, false) };
    if item.flag(c"border") {
        unsafe {
            border(dc, r);
        }
    }
    ok
}

/// # Safety
/// The caller lends an editor DC for this complete draw. Keep the drawing
/// live while preparing its view, picture or detached schedule.
unsafe fn draw_item(
    dc: *mut c_void,
    layout: PlanRef<'_>,
    page: PlanRef<'_>,
    item: PlanRef<'_>,
    output: bool,
) -> bool {
    let r = unsafe { item_box(item) };
    if is_hidden(layout, item) {
        return true;
    }
    let kind = item.text(c"kind").to_bytes();
    match kind {
        b"plan" => {
            let draw = || unsafe { viewport(dc, layout, item, r) };
            if layout.flag(c"_quick") {
                return draw();
            }
            return crate::renovation::on_sheet(output, draw);
        }
        b"image" => return unsafe { draw_picture(dc, layout, item, r) },
        b"view3d" | b"elevation" => {
            let legacy = kind == b"view3d"
                && !item.text(c"imageId").is_empty()
                && !item.is(c"style", c"lines");
            // SAFETY: a stored picture may stand in for an old live
            // preview. Both paint operations borrow the current DC.
            let picture = legacy
                && !output
                && unsafe { sheet_plot_stale(item) && draw_picture(dc, layout, item, r) };
            if !picture
                && !unsafe { draw_sheet_plot(dc, r, item, 102., output) }
                && !(legacy && unsafe { draw_picture(dc, layout, item, r) })
            {
                return false;
            }
            if item.flag(c"border") {
                unsafe { border(dc, r) }
            }
            if item.flag(c"showTitle") {
                let scale = if kind == b"elevation" {
                    printed_scale(item)
                } else {
                    std::ffi::CString::default()
                };
                let label = sheet_view_caption(layout, item, b"   ", &scale);
                let caption = tagRECT {
                    left: r.left,
                    top: r.bottom + 3,
                    right: r.right,
                    bottom: r.bottom + 40,
                };
                unsafe { sheet_label(dc, caption, fixed_cstr(&label)) };
            }
            return true;
        }
        b"schedule" | b"table" => {
            let (mut table, rect) = if kind == b"schedule" {
                let Some(table) = (unsafe { placed_schedule(item) }) else {
                    return false;
                };
                (table, r)
            } else {
                let mut table = index_table(layout, page, item);
                let dim = ScheduleMetrics::new(&mut table.edit()).size(item);
                (table, box_(item.num(c"x"), item.num(c"y"), dim.x, dim.y))
            };
            // SAFETY: the sheet keeps the DC live through the page pass.
            // The nested guard also restores the schedule's clipping region.
            let Some(mut saved) = (unsafe { SavedDc::save(dc) }) else {
                return false;
            };
            paint_schedule(&mut saved, rect, table.edit(), item, 0x262a2b, true);
            return true;
        }
        _ => (),
    }

    let color = ink(item, c"color");
    let width = dots(clamp(item.number(c"weight", 0.25), 0.13, 4.) / 25.4);
    let Some(pen) = (if item.flag(c"dash") {
        Pen::dashed(false, color)
    } else {
        Pen::solid(width, color)
    }) else {
        return false;
    };
    let fill = (!item.field(c"fill").is_null()).then(|| ink(item, c"fill"));
    // SAFETY: the selected pen and any nested fonts drop before the
    // saved DC is restored, and the pen is then deleted by its owner.
    let Some(mut canvas) = (unsafe { SavedDc::save(dc) }) else {
        return false;
    };
    let Some(stroke) = (unsafe { pen.select(dc) }) else {
        return false;
    };
    unsafe { SetTextColor(dc, color) };
    match kind {
        b"text" => {
            unsafe { draw_sheet_note(dc, layout, page, item) };
        }
        b"callout" => detail_symbol(&mut canvas, &stroke, layout, page, item, r),
        b"dim" => {
            let units = LengthFormat::of(unsafe { PlanRef::from_raw(plan()) });
            paper_dimension(
                &mut canvas,
                &stroke,
                page_items(layout, page),
                item,
                r,
                units,
                color,
            )
        }
        b"cloud" => cloud_arcs(r, |points| {
            stroke.bezier(&points);
        }),
        b"rect" => {
            stroke.rectangle(r, fill);
        }
        b"circle" => {
            stroke.ellipse(
                tagPOINT {
                    x: r.left,
                    y: r.top,
                },
                tagPOINT {
                    x: r.right,
                    y: r.bottom,
                },
                fill,
            );
        }
        b"line" => arrow_lines(item, r, |a, b| {
            stroke.segment(a, b);
        }),
        _ => return false,
    }
    true
}

fn sheet_view_caption(
    layout: PlanRef<'_>,
    item: PlanRef<'_>,
    gap: &[u8],
    scale: &CStr,
) -> [i8; 1024] {
    caption_text(item, layout_titles::current(layout, item), gap, scale)
}

#[cfg(test)]
fn view_caption(item: PlanRef<'_>, gap: &[u8], scale: &CStr) -> [i8; 1024] {
    sheet_view_caption(PlanRef::empty(), item, gap, scale)
}

fn caption_text(
    item: PlanRef<'_>,
    caption: layout_titles::Caption,
    gap: &[u8],
    scale: &CStr,
) -> [i8; 1024] {
    let number = if is_detail(item) {
        detail_number(item.text(c"detailNumber"))
    } else {
        std::ffi::CString::default()
    };
    let number_bytes = number.as_bytes();
    let label = caption.title.as_bytes();
    let between: &[u8] = if !number_bytes.is_empty() && !label.is_empty() {
        b"  "
    } else {
        b""
    };
    let scale = if caption.show_scale { scale } else { c"" };
    let line = if !scale.is_empty() && !caption.bar.is_empty() {
        format!(" {} ", caption.bar)
    } else {
        String::new()
    };
    let gap = if !caption.show_scale {
        &[][..]
    } else if line.is_empty() {
        gap
    } else {
        line.as_bytes()
    };
    let mut title = [0i8; 1024];
    let bytes = number_bytes
        .iter()
        .chain(between)
        .chain(label)
        .chain(gap)
        .chain(scale.to_bytes());
    for (i, &byte) in bytes.take(1024).enumerate() {
        if i < 1023 {
            title[i] = byte as i8;
        } else if byte & 0xc0 == 0x80 {
            let mut start = i - 1;
            while start > 0 && title[start] as u8 & 0xc0 == 0x80 {
                start -= 1;
            }
            title[start] = 0;
        }
    }
    title
}

fn unavailable_item_label(item: PlanRef<'_>) -> &'static CStr {
    if is_detail(item) {
        c"Missing CAD detail"
    } else if item.is(c"kind", c"plan") {
        c"Missing floor plan"
    } else {
        c"Unavailable view or item"
    }
}

/// # Safety
/// Lend a live DC, layout and page on the owner thread. Sheet commands
/// cannot change the drawing while the page is being composed.
pub(crate) unsafe fn compose_page(
    dc: *mut c_void,
    layout: PlanRef<'_>,
    page: PlanRef<'_>,
    mut area: tagRECT,
    selection: PlanRef<'_>,
    output: bool,
) -> bool {
    if !on_editor_thread() {
        return false;
    }
    let Some(width) = area.right.checked_sub(area.left) else {
        return false;
    };
    let Some(height) = area.bottom.checked_sub(area.top) else {
        return false;
    };
    let frame = frame_of(layout, page);
    let _busy = EditorGuard::enter();
    let Some(mut saved) = (unsafe { SavedDc::save(dc) }) else {
        return false;
    };
    if !saved.clip(area) {
        return false;
    }
    // SAFETY: the stock white brush is borrowed. Map and clip state
    // return to their previous settings on every exit path.
    unsafe { FillRect(dc, &mut area, GetStockObject(0)) };
    if !saved.map_viewport(
        [dots(frame.w), dots(frame.h)],
        [width, height],
        tagPOINT {
            x: area.left,
            y: area.top,
        },
    ) {
        return false;
    }
    saved.transparent();
    unsafe {
        SelectObject(dc, GetStockObject(5));
        title_block(dc, layout, page, frame);
    }
    let master = if page.flag(c"noMaster") {
        PlanRef::empty()
    } else {
        layout.field(c"master")
    };
    let mut ok = true;
    for item in master.children().chain(page_items(layout, page).children()) {
        if !unsafe { draw_item(dc, layout, page, item, output) } {
            ok = false;
            let r = unsafe { item_box(item) };
            unsafe {
                border(dc, r);
                sheet_label(dc, r, unavailable_item_label(item));
            }
        }
    }
    if !selection.is_null() {
        let b = unsafe { page_item_bounds(layout, page, selection) };
        let mut r = box_(b.lo.x, b.lo.y, b.hi.x - b.lo.x, b.hi.y - b.lo.y);
        // SAFETY: the stock selection pen is confined to the saved DC.
        unsafe {
            SelectObject(dc, GetStockObject(19));
            SetDCPenColor(dc, 0xff640a);
            InflateRect(&mut r, 6, 6);
            border(dc, r);
        }
    }
    if output {
        let whole = box_(0., 0., frame.w, frame.h);
        crate::redlines::draw_on_sheet(dc, page.id(), frame, whole, true);
    }
    ok
}

/// # Safety
/// Native callers lend a live drawing DC and readable page, layout and
/// optional selection for the duration of the composition.
#[no_mangle]
pub unsafe extern "C" fn draw_page(
    dc: *mut c_void,
    layout: *mut Json,
    s: *mut Json,
    area: tagRECT,
    selection: *mut Json,
) -> bool {
    unsafe {
        compose_page(
            dc,
            PlanRef::from_raw(layout),
            PlanRef::from_raw(s),
            area,
            PlanRef::from_raw(selection),
            true,
        )
    }
}

/// # Safety
/// All inputs must remain live on the editor thread through the preview.
#[no_mangle]
pub unsafe extern "C" fn draw_layout_page(
    dc: *mut c_void,
    layout: *mut Json,
    s: *mut Json,
    area: tagRECT,
) -> bool {
    unsafe {
        compose_page(
            dc,
            PlanRef::from_raw(layout),
            PlanRef::from_raw(s),
            area,
            PlanRef::empty(),
            false,
        )
    }
}

/* Restyle vector marks only. Placed photos and rendered views keep their
color, and no print settings are written back to individual items. */

#[no_mangle]
pub extern "C" fn output_color(style: SheetStyle, c: u32, fill: bool) -> u32 {
    if ((style).color == PRINT_COLOR) {
        return c;
    }
    let y: f64 = (((0.299f64 * (((((c as u64) & (255u64)) as u8) as i32) as f64))
        + (0.587f64 * ((((((((c as u16) as i32) >> 8) as u64) & (255u64)) as u8) as i32) as f64)))
        + (0.114f64 * ((((((c >> 16) as u64) & (255u64)) as u8) as i32) as f64)));
    let level: i32 = (if (((fill as i32) != 0) && ((style).color == PRINT_GRAY)) {
        (round(y) as i32)
    } else {
        (if (y > ((if ((fill as i32) != 0) { 127 } else { 235 }) as f64)) {
            255
        } else {
            0
        })
    });
    return (((((level as u8) as i32) | ((((level as u8) as u16) as i32) << 8)) as u32)
        | (((level as u8) as u32) << 16));
}

/// EMR records consist of a type and total byte count followed by DWORDs.
/// Only the system callback can attest to the allocation behind nSize.
/// # Safety
/// Windows must supply the entire initialized record for this callback.
unsafe fn with_record<R>(
    rec: *const tagENHMETARECORD,
    read: impl FnOnce(&[u32]) -> R,
) -> Option<R> {
    if rec.is_null() {
        return None;
    }
    // SAFETY: both DWORDs in the fixed EMR header are always available.
    let size = unsafe { (*rec).nSize } as usize;
    if size < size_of::<tagEMR>() || size % 4 != 0 || size > isize::MAX as usize {
        return None;
    }
    // SAFETY: records from EnumEnhMetaFile are DWORD-aligned and live
    // through the callback. The view never outlives its source.
    Some(read(unsafe {
        std::slice::from_raw_parts(rec.cast(), size / 4)
    }))
}

/// Restyle a private copy only for records containing vector colors.
/// Other records, including arbitrarily large photos, pass through unchanged.
fn restyled(
    words: &[u32],
    style: SheetStyle,
    printing: bool,
    copy: &mut [u32; 256],
) -> Option<bool> {
    let (&kind, &size) = (words.first()?, words.get(1)?);
    if size as usize != std::mem::size_of_val(words) {
        return None;
    }
    let min = match kind {
        38 => size_of::<tagEMRCREATEPEN>() / 4,
        95 => (offset_of!(tagEMREXTCREATEPEN, elp) + offset_of!(tagEXTLOGPEN32, elpStyleEntry)) / 4,
        39 => size_of::<tagEMRCREATEBRUSHINDIRECT>() / 4,
        24 | 25 | 37 => 3,
        _ => return Some(false),
    };
    if words.len() < min {
        return None;
    }
    let data = copy.get_mut(..words.len())?;
    data.copy_from_slice(words);
    match kind {
        38 => {
            let pen = offset_of!(tagEMRCREATEPEN, lopn) / 4;
            data[pen + 3] = output_color(style, data[pen + 3], false);
            if style.fine && printing {
                data[pen + 1] = 0;
            }
        }
        95 => {
            let pen = offset_of!(tagEMREXTCREATEPEN, elp) / 4;
            if data[pen + 5] as usize > data.len() - min {
                return None;
            }
            data[pen + 3] = output_color(style, data[pen + 3], false);
            if style.fine && printing {
                data[pen + 1] = 1;
            }
        }
        39 => {
            let brush = offset_of!(tagEMRCREATEBRUSHINDIRECT, lb) / 4;
            data[brush + 1] = output_color(style, data[brush + 1], true);
        }
        24 | 25 => data[2] = output_color(style, data[2], kind == 25),
        37 if style.color == PRINT_BW && matches!(data[2], 0x80000001..=0x80000003) => {
            data[2] = if data[2] == 0x80000003 {
                0x80000004
            } else {
                0x80000000
            };
        }
        _ => {}
    }
    Some(true)
}

#[derive(Clone, Copy)]
struct Output {
    style: SheetStyle,
    writer: Option<RecordWriter>,
    context: *mut c_void,
}

unsafe extern "system" fn restyle(
    dc: *mut c_void,
    objects: *mut tagHANDLETABLE,
    rec: *mut tagENHMETARECORD,
    count: i32,
    user: i64,
) -> i32 {
    // SAFETY: output_records keeps the immutable description live for this
    // synchronous call. No reference to the native record crosses a writer.
    let out = unsafe { *(user as *const Output) };
    let mut copy = [0; 256];
    let result = unsafe {
        with_record(rec, |words| {
            restyled(words, out.style, out.writer.is_none(), &mut copy)
        })
    };
    let selected = match result.flatten() {
        Some(true) => copy.as_mut_ptr().cast(),
        Some(false) => rec,
        None => return 0,
    };
    // SAFETY: either the original record or an aligned complete copy lives
    // until this call returns. Neither consumer may retain the record.
    match out.writer {
        Some(writer) => unsafe { writer(dc, objects, selected, count, out.context as i64) },
        None => unsafe { PlayEnhMetaFileRecord(dc, objects, selected, count as u32) },
    }
}

#[no_mangle]
pub unsafe extern "C" fn output_records(
    dc: *mut c_void,
    emf: *mut c_void,
    area: *mut tagRECT,
    style: SheetStyle,
    writer: Option<RecordWriter>,
    context: *mut c_void,
) -> bool {
    if (((style).color == 0) && !(style).fine) {
        return ((if let Some(writer) = writer {
            ((EnumEnhMetaFile(dc, emf, writer, context, area) != 0) as i32)
        } else {
            ((PlayEnhMetaFile(dc, emf, area) != 0) as i32)
        }) != 0);
    }
    let mut out: Output = Output {
        style: style,
        writer: writer,
        context: context,
    };
    return (EnumEnhMetaFile(dc, emf, restyle, ((&raw mut out) as *mut c_void), area) != 0);
}

struct Recording(std::ptr::NonNull<c_void>);

impl Recording {
    fn new() -> Option<Self> {
        // SAFETY: all optional inputs are null for an in-memory recording.
        let dc = unsafe { CreateEnhMetaFileW(null_mut(), null_mut(), null_mut(), null_mut()) };
        std::ptr::NonNull::new(dc).map(Self)
    }

    fn finish(self) -> Option<SheetMetafile> {
        let dc = std::mem::ManuallyDrop::new(self).0;
        // SAFETY: consumes the recording DC exactly once, even on failure.
        std::ptr::NonNull::new(unsafe { CloseEnhMetaFile(dc.as_ptr()) }).map(SheetMetafile)
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        // SAFETY: a partially drawn page needs both close and delete.
        if let Some(emf) = std::ptr::NonNull::new(unsafe { CloseEnhMetaFile(self.0.as_ptr()) }) {
            let _discard = SheetMetafile(emf);
        }
    }
}

pub(crate) struct SheetMetafile(std::ptr::NonNull<c_void>);

impl Drop for SheetMetafile {
    fn drop(&mut self) {
        // SAFETY: only a successful CloseEnhMetaFile creates this owner.
        unsafe {
            DeleteEnhMetaFile(self.0.as_ptr());
        }
    }
}

struct RecordVisitor<'a> {
    write: std::cell::RefCell<&'a mut dyn FnMut(&[u32]) -> bool>,
    failed: std::cell::Cell<bool>,
}

impl RecordVisitor<'_> {
    fn accept(&self, words: &[u32]) -> bool {
        if self.failed.get() {
            return false;
        }
        // A nested callback must not obtain a second mutable page writer.
        if !self
            .write
            .try_borrow_mut()
            .is_ok_and(|mut visit| visit(words))
        {
            self.failed.set(true);
        }
        !self.failed.get()
    }
}

unsafe extern "system" fn visit_record(
    _: *mut c_void,
    _: *mut tagHANDLETABLE,
    rec: *mut tagENHMETARECORD,
    _: i32,
    user: i64,
) -> i32 {
    // SAFETY: visit lends the callback synchronously on this thread. The
    // borrowed DWORDs cannot escape the individual visitor invocation.
    let visitor = unsafe { &*(user as *const RecordVisitor<'_>) };
    let Some(ok) = (unsafe { with_record(rec, |words| visitor.accept(words)) }) else {
        visitor.failed.set(true);
        return 0;
    };
    i32::from(ok)
}

impl SheetMetafile {
    /// # Safety
    /// The editor thread must keep this layout, sheet and the drawing live
    /// during composition. The finished metafile owns all recorded marks.
    pub(crate) unsafe fn record(
        layout: PlanRef<'_>,
        sheet: PlanRef<'_>,
        area: tagRECT,
    ) -> Option<Self> {
        let _busy = EditorGuard::enter();
        let dc = Recording::new()?;
        // SAFETY: the new recording remains open through composition.
        if !unsafe { compose_page(dc.0.as_ptr(), layout, sheet, area, PlanRef::empty(), true) } {
            return None;
        }
        dc.finish()
    }

    pub(crate) fn header(&self) -> Option<tagENHMETAHEADER> {
        let mut header = tagENHMETAHEADER::default();
        // SAFETY: the handle is live and size is exactly the output capacity.
        let n = unsafe {
            GetEnhMetaFileHeader(
                self.0.as_ptr(),
                size_of::<tagENHMETAHEADER>() as u32,
                &mut header,
            )
        };
        (n != 0 && header.nBytes <= 128 * 1024 * 1024).then_some(header)
    }

    pub(crate) fn visit(&self, style: SheetStyle, mut write: impl FnMut(&[u32]) -> bool) -> bool {
        let visitor = RecordVisitor {
            write: std::cell::RefCell::new(&mut write),
            failed: std::cell::Cell::new(false),
        };
        // SAFETY: output_records invokes visit_record synchronously and
        // never retains its context. With a writer the DC and area may be null.
        let ok = unsafe {
            output_records(
                null_mut(),
                self.0.as_ptr(),
                null_mut(),
                style,
                Some(visit_record),
                (&raw const visitor).cast_mut().cast(),
            )
        };
        ok && !visitor.failed.get()
    }
}

/// # Safety
/// The editor must be on its drawing thread with the current plan and DC
/// live until composition returns. The layout and page are read only.
pub(crate) unsafe fn render_sheet(
    dc: *mut c_void,
    layout: PlanRef<'_>,
    sheet: PlanRef<'_>,
    mut area: tagRECT,
    style: SheetStyle,
) -> bool {
    if !on_editor_thread() || dc.is_null() || sheet.is_null() {
        return false;
    }
    if style.color == PRINT_COLOR && !style.fine {
        // SAFETY: the page and DC are lent for this synchronous draw.
        return unsafe { compose_page(dc, layout, sheet, area, PlanRef::empty(), true) };
    }
    let frame = frame_of(layout, sheet);
    let bounds = tagRECT {
        left: 0,
        top: 0,
        right: dots(frame.w),
        bottom: dots(frame.h),
    };
    let Some(emf) = (unsafe { SheetMetafile::record(layout, sheet, bounds) }) else {
        return false;
    };
    let Some(_saved) = (unsafe { SavedDc::save(dc) }) else {
        return false;
    };
    emf.header().is_some()
        && unsafe { output_records(dc, emf.0.as_ptr(), &mut area, style, None, null_mut()) }
}

/// # Safety
/// The drawing, page, layout and DC remain live on the editor thread.
#[no_mangle]
pub unsafe extern "C" fn draw_output(
    dc: *mut c_void,
    layout: *mut Json,
    sheet: *mut Json,
    area: tagRECT,
    style: SheetStyle,
) -> bool {
    unsafe {
        render_sheet(
            dc,
            PlanRef::from_raw(layout),
            PlanRef::from_raw(sheet),
            area,
            style,
        )
    }
}

#[cfg(test)]
mod record_tests {
    use super::*;

    #[test]
    fn short_records_and_unavailable_pen_entries_are_rejected() {
        let mut scratch = [0; 256];
        let style = SheetStyle::default();
        for kind in [24, 25, 37, 38, 39, 95] {
            assert_eq!(restyled(&[kind, 8], style, false, &mut scratch), None);
        }
        let mut ext = [0; 13];
        ext[0] = 95;
        ext[1] = 52;
        ext[12] = 1;
        assert_eq!(restyled(&ext, style, false, &mut scratch), None);
        ext[12] = 0;
        assert_eq!(restyled(&ext, style, false, &mut scratch), Some(true));
        assert_eq!(restyled(&[25, 8, 1], style, false, &mut scratch), None);
    }

    #[test]
    fn vector_styles_leave_images_and_original_records_untouched() {
        let mut data = [0; 256];
        let style = SheetStyle {
            color: PRINT_BW,
            fine: true,
            ..Default::default()
        };
        let pen = [38, 28, 7, 0, 4, 0, 0x007f7f7f];
        assert_eq!(restyled(&pen, style, true, &mut data), Some(true));
        assert_eq!(&data[..7], &[38, 28, 7, 0, 0, 0, 0]);
        assert_eq!(restyled(&pen, style, false, &mut data), Some(true));
        assert_eq!(data[4], 4);
        assert_eq!(pen[6], 0x007f7f7f);
        let mut photo = [0; 1024];
        photo[..2].copy_from_slice(&[81, 4096]);
        assert_eq!(restyled(&photo, style, false, &mut data), Some(false));
    }

    #[test]
    fn busy_or_failed_writer_stays_stopped() {
        let mut accept = |_: &[u32]| true;
        let visitor = RecordVisitor {
            write: std::cell::RefCell::new(&mut accept),
            failed: std::cell::Cell::new(false),
        };
        let held = visitor.write.borrow_mut();
        assert!(!visitor.accept(&[1, 8]));
        std::mem::drop(held);
        assert!(!visitor.accept(&[1, 8]));
    }
}

/* Flow complete rows across the available columns, then onto adjacent
pages. Do all work on a draft so a sheet limit cannot leave half a table. */

fn place_table(
    layout: PlanRef<'_>,
    sheet: PlanRef<'_>,
    space: &PageSpace,
    item: PlanEdit<'_>,
    table: &ScheduleMetrics<'_>,
    from: i32,
) -> Option<i32> {
    if page_items(layout, sheet).count() >= 2048 {
        return None;
    }
    let size = table_font(frame_of(layout, sheet));
    place_table_in(area_of(layout, sheet), size, space, item, table, from)
}

/// The text size for schedules on this paper, in points.
pub(crate) fn table_font(frame: PaperFrame) -> f64 {
    let long = fmax(frame.w, frame.h);
    if long >= 30. {
        10.
    } else if long >= 22. {
        9.
    } else {
        7.
    }
}

/// Place rows from this one on, and return the first row that is left.
pub(crate) fn place_table_in(
    area: Bounds,
    font: f64,
    space: &PageSpace,
    mut item: PlanEdit<'_>,
    table: &ScheduleMetrics<'_>,
    from: i32,
) -> Option<i32> {
    let width = area.hi.x - area.lo.x;
    let height = area.hi.y - area.lo.y;
    item.set_number(c"fontSize", font);
    if from != 0 {
        item.set_number(c"rowFrom", from as f64)
    }
    let natural = table.size(item.view()).x;
    item.set_number(c"w", fmin(width, fmax(2., natural)));
    let mut size = table.size(item.view());
    if size.x > width + 1e-6 {
        return None;
    }
    let (position, to) = if size.y <= height + 1e-6 {
        (space.position(area, size, 0.45)?, table.rows())
    } else {
        let pos = space.position(area, v(size.x, height), 0.45)?;
        let right = space.right_edge(pos.x, area, 0.45);
        let to = table.split(&mut item, v(right - pos.x, height))?;
        if to <= from {
            return None;
        }
        size = table.size(item.view());
        if size.x > right - pos.x + 1e-6 || size.y > height + 1e-6 {
            return None;
        }
        (pos, to)
    };
    item.set_xy(position);
    item.set_number(c"h", size.y);
    Some(to)
}

struct SchedulePages {
    first: Option<json::Owned>,
    pages: Vec<json::Owned>,
    index: i32,
}

impl SchedulePages {
    fn stage(
        layout: PlanRef<'_>,
        index: i32,
        space: &PageSpace,
        table: &ScheduleMetrics<'_>,
        key: &std::ffi::CStr,
        spec: PlanRef<'_>,
        sum: bool,
    ) -> Option<Self> {
        let sheets = layout.field(c"sheets");
        let existing = sheets.at(index);
        let mut pending = json::Owned::empty_object();
        pending
            .edit()
            .replace(c"sheets", json::Owned::empty_array());
        if let Some(defaults) = layout.field(c"defaults").duplicate() {
            pending.edit().replace(c"defaults", defaults)
        }
        let mut first = None;
        let mut from = 0;
        let mut reuse = !existing.is_null();
        let blank = PageSpace::default();
        loop {
            let page = if !reuse {
                if sheets.count() + pending.view().field(c"sheets").count() >= 128 {
                    return None;
                }
                let slot = append_page(&mut pending.edit(), table.title())?;
                let mut layout = pending.edit();
                let mut sheets = layout.field(c"sheets");
                let mut page = sheets.at(slot);
                if !existing.is_null() {
                    for key in [c"paper", c"orientation"] {
                        page.set_text(key, existing.text(key));
                    }
                }
                Some(slot)
            } else {
                None
            };
            let mut row = json::Owned::empty_object();
            let mut item = row.edit();
            item.set_text(c"id", &entity_name(b't'));
            item.set_text(c"kind", c"schedule");
            item.set_text(c"scheduleId", key);
            item.set_text(c"title", table.title());
            item.set_flag(c"sumSimilar", sum);
            item.set_flag(c"showTitle", true);
            if let Some(spec) = spec.duplicate() {
                item.replace(c"spec", spec)
            }
            if let Some(slot) = page {
                let sheet = pending.view().field(c"sheets").at(slot);
                from = place_table(layout, sheet, &blank, item, table, from)?;
                pending
                    .edit()
                    .field(c"sheets")
                    .at(slot)
                    .field(c"items")
                    .append_owned(row);
            } else {
                // An existing page may be full. Start a new sheet with
                // the same row, preserving the original paper settings.
                if let Some(to) = place_table(layout, existing, space, item, table, from) {
                    first = Some(row);
                    from = to;
                }
                reuse = false;
            }
            if from >= table.rows() {
                break;
            }
        }
        let pages = pending.edit().field(c"sheets").take_rows();
        Some(Self {
            first,
            pages,
            index,
        })
    }

    fn install(self, mut layout: PlanEdit<'_>) -> bool {
        let mut sheets = layout.ensure_array(c"sheets");
        let count = sheets.view().count();
        if sheets.view().is_null() || self.pages.len() + count as usize > 128 {
            return false;
        }
        let start = if self.index >= 0 {
            self.index + 1
        } else {
            count
        };
        if start > count {
            return false;
        }
        if let Some(first) = self.first {
            let mut existing = sheets.at(self.index);
            let mut items = existing.field(c"items");
            if items.view().count() >= 2048 || !items.append_owned(first) {
                return false;
            }
        }
        for (i, page) in self.pages.into_iter().enumerate() {
            // The range was checked before insertion. Untouched page
            // nodes keep their addresses as the slot array grows.
            if !sheets.insert_owned(start + i as i32, page) {
                return false;
            }
        }
        renumber_sheets(&mut sheets);
        true
    }
}

/// # Safety
/// Reading schedule data and measuring existing page contents requires
/// the editor's current plan and catalog. Both are read synchronously,
/// before the destination receives any of the prepared pages.
unsafe fn prepare_schedule(
    layout: PlanRef<'_>,
    index: i32,
    key: &std::ffi::CStr,
    sum: bool,
) -> Option<SchedulePages> {
    let sheets = layout.field(c"sheets");
    let existing = sheets.at(index);
    if layout.kind() != OBJECT
        || (!sheets.is_null() && sheets.kind() != ARRAY)
        || sheets.count() > 128
        || (index >= 0 && existing.field(c"items").kind() != ARRAY)
    {
        return None;
    }
    // SAFETY: schedule_table gives the caller an independent table.
    let mut table = unsafe {
        json::Owned::take_root(schedule_table(
            plan(),
            key.as_ptr().cast_mut(),
            null_mut(),
            sum,
        ))
    }?;
    if table.view().flag(c"limited") {
        return None;
    }
    let mut edit = table.edit();
    let metrics = ScheduleMetrics::new(&mut edit);
    let space = if existing.is_null() {
        PageSpace::default()
    } else {
        unsafe { PageSpace::measure(layout, existing, std::ptr::null()) }
    };
    let spec = unsafe { PlanRef::from_raw(plan()) }
        .field(c"scheduleSpecs")
        .field(key);
    SchedulePages::stage(layout, index, &space, &metrics, key, spec, sum)
}

/// # Safety
/// The caller holds a private layout draft and the editor's active
/// drawing, catalog and schedule cache are available to the measuring pass.
pub(crate) unsafe fn add_sheet_schedule(
    layout: PlanEdit<'_>,
    index: i32,
    key: &std::ffi::CStr,
    sum: bool,
) -> bool {
    let Some(pages) = (unsafe { prepare_schedule(layout.view(), index, key, sum) }) else {
        return false;
    };
    pages.install(layout)
}

/// # Safety
/// The layout must be editable and the schedule key terminated. The
/// layout may be part of the current drawing. Complete all reads first.
#[no_mangle]
pub unsafe extern "C" fn schedule_on_sheets(
    layout: *mut Json,
    index: i32,
    key: *mut i8,
    sum: bool,
) -> bool {
    if key.is_null() || !on_editor_thread() {
        return false;
    }
    let Some(pages) = (unsafe {
        prepare_schedule(
            PlanRef::from_raw(layout),
            index,
            std::ffi::CStr::from_ptr(key),
            sum,
        )
    }) else {
        return false;
    };
    pages.install(unsafe { PlanEdit::from_raw(layout) })
}

#[test]
fn schedules_only_install_complete_sets_and_retain_following_pages() {
    let mut table = json::Owned::from_bytes(
        br#"{"title":"Opening List","columns":[{"label":"Size","_width":20}],"rows":[]}"#,
    )
    .unwrap();
    for _ in 0..250 {
        table
            .edit()
            .field(c"rows")
            .append_owned(json::Owned::empty_array());
    }
    let mut t = table.edit();
    let metrics = ScheduleMetrics::new(&mut t);
    let mut layout=json::Owned::from_bytes(br#"{"defaults":{"paper":"letter"},"sheets":[{"items":[],"paper":"letter","orientation":"portrait"},{"id":"last","items":[]}]}"#).unwrap();
    let stage = |layout: PlanRef<'_>| {
        SchedulePages::stage(
            layout,
            0,
            &PageSpace::default(),
            &metrics,
            c"table",
            PlanRef::empty(),
            false,
        )
    };
    let stamp = layout.view().stamp(0);
    let pages = stage(layout.view()).unwrap();
    assert!(!pages.pages.is_empty());
    assert_eq!(layout.view().stamp(0), stamp);
    let last = layout.view().field(c"sheets").at(1).as_ptr();
    assert!(pages.install(layout.edit()));
    let sheets = layout.view().field(c"sheets");
    assert_eq!(sheets.at(sheets.count() - 1).as_ptr(), last);
    let mut next = 0;
    for page in sheets.children().take(sheets.count() as usize - 1) {
        let part = page.field(c"items").at(0);
        assert_eq!(part.num(c"rowFrom") as i32, next);
        next = part.number(c"rowTo", 250.) as i32;
        assert!(part.num(c"h") > 0.);
    }
    assert_eq!(next, 250);
    while layout.view().field(c"sheets").count() < 128 {
        layout.edit().field(c"sheets").append_object();
    }
    let stamp = layout.view().stamp(0);
    assert!(stage(layout.view()).is_none());
    assert_eq!(layout.view().stamp(0), stamp)
}

/// # Safety
/// Run on the editor thread with the current document available for
/// recording. A drawing without layout pages uses its fitted plan instead.
pub(crate) unsafe fn drawing_pdf(out: &NativeOutput) -> bool {
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let layout = drawing.field(c"layout");
    let sheets = layout.field(c"sheets");
    if !sheets.is_null() && sheets.kind() != ARRAY {
        return false;
    }
    let count = sheets.count();
    if !(0..=128).contains(&count) {
        return false;
    }
    let Some(layout) = (if count > 0 {
        layout.duplicate()
    } else {
        let setup = drawing_sheet_settings(drawing);
        unsafe { quick_layout(drawing, setup.view(), PrintSelection::Drawing { fit: true }) }
    }) else {
        return false;
    };
    let order: Vec<_> = (0..count.max(1)).collect();
    unsafe { pdf_pages(out, layout.view(), &order, SheetStyle::default()) }
}

/// # Safety
/// The editor thread lends an open binary output stream and a live drawing.
#[no_mangle]
pub unsafe extern "C" fn write_drawing(f: *mut c_void, pdf: bool) -> bool {
    if f.is_null() || !on_editor_thread() {
        return false;
    }
    if pdf {
        unsafe { NativeOutput::with(f, |out| drawing_pdf(out) && out.ok()) }.unwrap_or(false)
    } else {
        unsafe { write_current_png(f) }
    }
}

#[derive(Debug, PartialEq)]
enum PrintSizeError {
    Invalid,
    TooLarge,
}

fn print_area(a: PrintArea, frame: PaperFrame, actual: bool) -> Result<tagRECT, PrintSizeError> {
    use PrintSizeError::*;
    if a.width <= 0 || a.height <= 0 || a.dpi_x <= 0 || a.dpi_y <= 0 {
        return Err(Invalid);
    }
    let width = frame.w * f64::from(a.dpi_x);
    let height = frame.h * f64::from(a.dpi_y);
    let range = 1.0..=f64::from(i32::MAX);
    if !range.contains(&width) || !range.contains(&height) {
        return Err(Invalid);
    }
    let (x, y, w, h) = if actual {
        let w = round(width) as i32;
        let h = round(height) as i32;
        if f64::from(w) > f64::from(a.paper_width) + f64::from(a.dpi_x) / 32.
            || f64::from(h) > f64::from(a.paper_height) + f64::from(a.dpi_y) / 32.
        {
            return Err(TooLarge);
        }
        (
            a.offset_x.checked_neg().ok_or(Invalid)?,
            a.offset_y.checked_neg().ok_or(Invalid)?,
            w,
            h,
        )
    } else {
        let scale = (a.width as f64 / width).min(a.height as f64 / height);
        let w = round(width * scale) as i32;
        let h = round(height * scale) as i32;
        if w < 1 || h < 1 {
            return Err(Invalid);
        }
        ((a.width - w) / 2, (a.height - h) / 2, w, h)
    };
    Ok(tagRECT {
        left: x,
        top: y,
        right: x.checked_add(w).ok_or(Invalid)?,
        bottom: y.checked_add(h).ok_or(Invalid)?,
    })
}

struct DrawingPrint<'a> {
    frames: Vec<PaperFrame>,
    areas: Vec<tagRECT>,
    actual: bool,
    warn: &'a mut dyn FnMut(),
    page: &'a mut dyn FnMut(PrintCanvas<'_>, usize, tagRECT) -> bool,
}

impl PrintDocument for DrawingPrint<'_> {
    fn prepare(&mut self, area: PrintArea) -> i32 {
        self.areas.clear();
        for &frame in &self.frames {
            match print_area(area, frame, self.actual) {
                Ok(r) => self.areas.push(r),
                Err(PrintSizeError::Invalid) => return -1,
                Err(PrintSizeError::TooLarge) => {
                    (self.warn)();
                    return 0;
                }
            }
        }
        self.areas.len() as i32
    }

    fn draw(&mut self, canvas: PrintCanvas<'_>, index: usize) -> bool {
        self.areas
            .get(index)
            .is_some_and(|&area| (self.page)(canvas, index, area))
    }
}

/// # Safety
/// The owner and drawing remain live on the editor thread. No pointer into
/// the layout or array borrowed from native code is held by the printer.
pub(crate) unsafe fn print_sheets(
    owner: *mut c_void,
    layout: PlanRef<'_>,
    order: &[i32],
    actual: bool,
    style: SheetStyle,
) -> bool {
    if !(1..=128).contains(&order.len()) {
        return false;
    }
    let Some(mark) = (unsafe { DocumentMark::capture() }) else {
        return false;
    };
    let sheets = layout.field(c"sheets");
    let mut frames = Vec::with_capacity(order.len());
    for &index in order {
        let sheet = sheets.at(index);
        if sheet.is_null() {
            return false;
        }
        frames.push(frame_of(layout, sheet));
    }
    let mut warn = || {
        native_prompt(owner, wide_ptr!("The sheet is larger than the printer paper. Match the paper size and orientation or choose Fit to paper."),wide_ptr!("Print"),48);
    };
    let mut page = |canvas: PrintCanvas<'_>, index: usize, area: tagRECT| {
        let Some(&number) = order.get(index) else {
            return false;
        };
        // SAFETY: the layout is private to the print job. The editor
        // guard serializes commands, but the printer may dispatch callbacks.
        if !unsafe { mark.current() } {
            return false;
        }
        let sheet = sheets.at(number);
        !sheet.is_null() && unsafe { render_sheet(canvas.dc(), layout, sheet, area, style) }
    };
    let mut job = DrawingPrint {
        frames,
        areas: Vec::new(),
        actual,
        warn: &mut warn,
        page: &mut page,
    };
    print_document(owner, wide_str!("HomeCraft Drawings"), &mut job)
}

/// # Safety
/// The native host supplies n readable sheet indices and lends a live
/// layout and owner on the editor thread for the print dialog.
#[no_mangle]
pub unsafe extern "C" fn print_pages(
    owner: *mut c_void,
    layout: *mut Json,
    order: *mut i32,
    n: i32,
    actual: bool,
    style: SheetStyle,
) -> bool {
    if order.is_null() || !(1..=128).contains(&n) {
        return false;
    }
    // SAFETY: copy the bounded native order before opening the dialog.
    let order = unsafe { std::slice::from_raw_parts(order, n as usize) }.to_vec();
    // Never keep a borrow of the native layout across the printer dialog.
    let Some(layout) = unsafe { PlanRef::from_raw(layout) }.duplicate() else {
        return false;
    };
    unsafe { print_sheets(owner, layout.view(), &order, actual, style) }
}

#[test]
fn print_layout_bounds_clipping_and_extreme_offsets() {
    let frame = PaperFrame {
        w: 8.,
        h: 10.,
        m: 0.,
        right: 0.,
        bottom: 0.,
        pad: 0.,
    };
    let mut area = PrintArea {
        width: 600,
        height: 800,
        dpi_x: 100,
        dpi_y: 100,
        paper_width: 800,
        paper_height: 1000,
        offset_x: 10,
        offset_y: 20,
    };
    let actual = print_area(area, frame, true).unwrap();
    assert_eq!(
        (actual.left, actual.top, actual.right, actual.bottom),
        (-10, -20, 790, 980)
    );
    let fit = print_area(area, frame, false).unwrap();
    assert_eq!(
        (fit.left, fit.top, fit.right, fit.bottom),
        (0, 25, 600, 775)
    );
    area.offset_x = i32::MIN;
    assert!(matches!(
        print_area(area, frame, true),
        Err(PrintSizeError::Invalid)
    ));
    area.offset_x = 0;
    area.paper_width = 700;
    assert!(matches!(
        print_area(area, frame, true),
        Err(PrintSizeError::TooLarge)
    ));
    area.dpi_y = 0;
    assert!(print_area(area, frame, false).is_err());
}
