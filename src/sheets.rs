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

unsafe fn item_box(o: *mut Json) -> tagRECT {
    if is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"schedule".as_ptr().cast_mut(),
    ) {
        let size: V = schedule_dimensions(schedule_content(plan(), o), o, true);
        return box_(
            num(o, c"x".as_ptr().cast_mut()),
            num(o, c"y".as_ptr().cast_mut()),
            (size).x,
            (size).y,
        );
    }
    return box_(
        num(o, c"x".as_ptr().cast_mut()),
        num(o, c"y".as_ptr().cast_mut()),
        num(o, c"w".as_ptr().cast_mut()),
        num(o, c"h".as_ptr().cast_mut()),
    );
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

fn printed_scale(item: PlanRef<'_>) -> std::ffi::CString {
    let index = scale_of(item);
    let mut text = scales[index].name.text().to_bytes().to_vec();
    if index < 9 {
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

fn local_calendar_date() -> String {
    let mut t = _SYSTEMTIME::default();
    // SAFETY: Windows fills this one local SYSTEMTIME synchronously.
    unsafe { GetLocalTime(&mut t) };
    format!("{:04}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay)
}

/// Unknown names stay literal. Scan at most the longest supported key
/// between percent signs, even if a drawing contains an enormous note.
fn expand_sheet_text(
    mut input: &[u8],
    layout: PlanRef<'_>,
    sheet: PlanRef<'_>,
    today: &[u8],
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
        if input[0] == b'%' {
            if let Some((key, value)) = fields.iter().find(|(key, _)| {
                input.get(1 + key.len()) == Some(&b'%')
                    && input[1..1 + key.len()].eq_ignore_ascii_case(key)
            }) {
                text = value;
                take = key.len() + 2;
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
    )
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
    let result=expand_sheet_text(b"%page%/%NUMPAGES% %sheet_NUMBER% %sHeet_Name% %date% %today% %scale% %unknown% %notes% %%client%",layout.view(),page,b"12/19");
    assert_eq!(
        fixed_cstr(&result),
        c"2/2 X-9 Roof 12/18 12/19 AS NOTED %unknown% %page% %Kay"
    );
    let text = expand_sheet_text(
        b"%date% %page% %scale%",
        layout.view().field(c"sheets"),
        PlanRef::empty(),
        b"1/1",
    );
    assert_eq!(fixed_cstr(&text), c"1/1 1 ");
}

#[test]
fn expanded_sheet_text_reserves_its_terminator_even_inside_a_substitution() {
    let mut source = vec![b'-'; 4093];
    source.extend_from_slice(b"%today% too long");
    let text = expand_sheet_text(&source, PlanRef::empty(), PlanRef::empty(), b"2026-01-01");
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
            // SAFETY: uppercasing is in place on this initialized prefix.
            unsafe { CharUpperBuffW(label.as_mut_ptr(), len as u32) };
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

/// All inputs for one plan viewport are copied before changing editor
/// layers. No text from the drawing is borrowed while the override is live.
struct SheetViewport {
    level: i32,
    options: PlanOutputOptions,
    center: V,
    divisor: f64,
}

impl SheetViewport {
    fn read(levels: PlanRef<'_>, item: PlanRef<'_>) -> Option<Self> {
        let level = levels
            .children()
            .enumerate()
            .filter(|(_, floor)| item.is(c"levelId", floor.id()))
            .map(|(i, _)| i)
            .last()?;
        Some(Self {
            level: i32::try_from(level).ok()?,
            options: PlanOutputOptions::read(item),
            center: v(item.num(c"cx"), item.num(c"cy")),
            divisor: divisor_of(item),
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
        {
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
            unsafe { render_plan(dc) };
        }
        saved.restore()
    }
}

/// # Safety
/// The DC and item must be live on the editor thread through the draw.
/// The item may not be part of the temporary editor layer override.
unsafe fn viewport(dc: *mut c_void, item: PlanRef<'_>, r: tagRECT) -> bool {
    let levels = unsafe { PlanRef::from_raw(plan()) }.field(c"levels");
    let Some(view) = SheetViewport::read(levels, item) else {
        return false;
    };
    if !unsafe { view.draw(dc, r) } {
        return false;
    }
    if item.flag(c"border") {
        unsafe { border(dc, r) };
    }
    if item.flag(c"showTitle") {
        let mut title = [0i8; 1024];
        let scale = printed_scale(item);
        for (dest, byte) in title[..1023].iter_mut().zip(
            item.text(c"title")
                .to_bytes()
                .iter()
                .chain(b"    ")
                .chain(scale.to_bytes()),
        ) {
            *dest = *byte as i8;
        }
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
    let levels = unsafe { PlanRef::from_raw(plan()) }.field(c"levels");
    if let Some(view) = SheetViewport::read(levels, item) {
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
    }
    wall_extent(
        unsafe { PlanRef::from_raw(plan()) }.field(c"walls"),
        item.text(c"levelId"),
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
    let levels = json::Owned::from_bytes(br#"[{"id":"f"},{"id":"x"},{"id":"f"}]"#).unwrap();
    let view = {
        let item = json::Owned::from_bytes(
            br#"{"levelId":"f","cx":1.75,"cy":-7,"scale":"1:50","layerSetId":"walls"}"#,
        )
        .unwrap();
        SheetViewport::read(levels.view(), item.view()).unwrap()
    };
    assert_eq!(view.level, 2);
    assert_eq!(view.divisor, 50.);
    assert_eq!((view.center.x, view.center.y), (1.75, -7.));
    assert!(SheetViewport::read(levels.view(), PlanRef::empty()).is_none());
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

unsafe fn ink(o: *mut Json, key: *mut i8) -> u32 {
    let c: u32 = color(text(o, key), (2368548u32));
    return ((((((c >> 16) as u8) as i32) | (((((c >> 8) as u8) as u16) as i32) << 8)) as u32)
        | (((c as u8) as u32) << 16));
}

fn dot_point(a: V) -> tagPOINT {
    return tagPOINT {
        x: (clamp(round((a).x), ((-1000000i32) as f64), 1000000.0f64) as i32),
        y: (clamp(round((a).y), ((-1000000i32) as f64), 1000000.0f64) as i32),
    };
}

unsafe fn stroke_line(dc: *mut c_void, a: V, b: V) {
    let p: tagPOINT = dot_point(a);
    let q: tagPOINT = dot_point(b);
    line(dc, (p).x, (p).y, (q).x, (q).y);
}

unsafe fn cloud(dc: *mut c_void, r: tagRECT) {
    let mut corner: [V; 4] = [
        V {
            x: ((r).left as f64),
            y: ((r).top as f64),
        },
        V {
            x: ((r).right as f64),
            y: ((r).top as f64),
        },
        V {
            x: ((r).right as f64),
            y: ((r).bottom as f64),
        },
        V {
            x: ((r).left as f64),
            y: ((r).bottom as f64),
        },
    ];
    let arc: f64 = clamp(
        (fmin(
            (((r).right - (r).left) as f64),
            (((r).bottom - (r).top) as f64),
        ) * 0.25f64),
        (0.12f64 * 102.0f64),
        (0.45f64 * 102.0f64),
    );
    {
        let mut j: i32 = 0;
        while (j < 4) {
            {
                let a: V = (*((&raw mut corner) as *mut V).offset(j as isize));
                let delta: V = sub(
                    (*((&raw mut corner) as *mut V).offset(((j + 1) % 4) as isize)),
                    a,
                );
                let n: i32 = (clamp(round((length(delta) / arc)), 1.0f64, 2048.0f64) as i32);
                let step: V = mul(delta, (1.0f64 / (n as f64)));
                let offset: V = mul(perp(step), (-0.55f64));
                {
                    let mut i: i32 = 0;
                    while (i < n) {
                        {
                            let c: V = add(a, mul(step, (i as f64)));
                            let mut pts: [tagPOINT; 4] = [
                                dot_point(c),
                                dot_point(add(c, offset)),
                                dot_point(add(add(c, step), offset)),
                                dot_point(add(c, step)),
                            ];
                            PolyBezier(dc, ((&raw mut pts) as *mut tagPOINT), (4u32));
                        }
                        i += 1;
                    }
                }
            }
            j += 1;
        }
    }
}

unsafe fn paper_dimension(
    dc: *mut c_void,
    layout: *mut Json,
    s: *mut Json,
    o: *mut Json,
    r: tagRECT,
) {
    let a: V = v(((r).left as f64), ((r).top as f64));
    let b: V = v(((r).right as f64), ((r).bottom as f64));
    let u: V = unit(sub(b, a));
    let normal: V = mul(perp(u), ((-1i32) as f64));
    if (length(u) < 0.001f64) {
        return;
    }
    let offset: f64 = (clamp(
        number(o, c"offset".as_ptr().cast_mut(), 0.375f64),
        ((-5000i32) as f64),
        5000.0f64,
    ) * 102.0f64);
    let delta: V = mul(normal, offset);
    let tick: V = mul(add(u, normal), (102.0f64 / 22.627417f64));
    {
        let mut i: i32 = 0;
        while (i < 2) {
            {
                let end: V = (if (i != 0) { b } else { a });
                let tip: V = add(end, delta);
                let extension: V = mul(normal, copysign((102.0f64 / 16.0f64), offset));
                if (fabs(offset) > (102.0f64 / 16.0f64)) {
                    stroke_line(dc, add(end, extension), add(tip, extension));
                }
                stroke_line(dc, sub(tip, tick), add(tip, tick));
            }
            i += 1;
        }
    }
    stroke_line(
        dc,
        add(sub(a, mul(u, (102.0f64 / 16.0f64))), delta),
        add(add(b, mul(u, (102.0f64 / 16.0f64))), delta),
    );
    let mut text0: [i8; 64] = [0; 64];
    sheet_dimension(layout, s, o, ((&raw mut text0) as *mut i8));
    let mut angle: f64 = atan2((u).y, (u).x);
    if ((angle > ((3.141592653589793f64 * 0.5f64) + 1e-06f64))
        || (angle <= (((-3.141592653589793f64) * 0.5f64) + 1e-06f64)))
    {
        angle += (if (angle > 0.0f64) {
            (-3.141592653589793f64)
        } else {
            3.141592653589793f64
        });
    }
    let rot: i32 = (round((((-angle) * 1800.0f64) / 3.141592653589793f64)) as i32);
    let size: i32 = dots(
        (clamp(
            number(o, c"fontSize".as_ptr().cast_mut(), 9.0f64),
            3.0f64,
            144.0f64,
        ) / 72.0f64),
    );
    let font: *mut c_void = CreateFontW(
        (-size),
        0,
        rot,
        rot,
        400,
        (0u32),
        (0u32),
        (0u32),
        (1u32),
        (0u32),
        (0u32),
        (4u32),
        (0u32),
        wide_ptr!("Segoe UI"),
    );
    let old: *mut c_void = SelectObject(dc, font);
    let mut label0: [u16; 128] = [0; 128];
    write_wide(&mut label0, fixed_cstr(&text0));
    let p: V = add(
        add(mul(add(a, b), 0.5f64), delta),
        mul(v(sin(angle), (-cos(angle))), ((size as f64) * 0.35f64)),
    );
    let c: tagPOINT = dot_point(p);
    SetTextAlign(dc, ((6 | 24) as u32));
    TextOutW(
        dc,
        (c).x,
        (c).y,
        ((&raw mut label0) as *mut u16),
        (wcslen(((&raw mut label0) as *mut u16)) as i32),
    );
    SelectObject(dc, old);
    DeleteObject(font);
}

unsafe fn detail_label(dc: *mut c_void, mut r: tagRECT, text0: *mut i8, size: f64, bold: bool) {
    let mut w: [u16; 4096] = [0; 4096];
    label_source(&mut w, text0);
    let mut h: i32 = (clamp(
        (dots((size / 72.0f64)) as f64),
        3.0f64,
        fmax(3.0f64, (((r).bottom - (r).top) as f64)),
    ) as i32);
    let fit: f64 = ((((r).right - (r).left) as f64)
        / fmax(
            1.0f64,
            ((wcslen(((&raw mut w) as *mut u16)) as f64) * 0.63f64),
        ));
    h = (fmax(3.0f64, fmin((h as f64), fit)) as i32);
    let font: *mut c_void = CreateFontW(
        (-h),
        0,
        0,
        0,
        (if ((bold as i32) != 0) { 700 } else { 400 }),
        (0u32),
        (0u32),
        (0u32),
        (1u32),
        (0u32),
        (0u32),
        (4u32),
        (0u32),
        wide_ptr!("Segoe UI"),
    );
    let old: *mut c_void = SelectObject(dc, font);
    DrawTextW(
        dc,
        ((&raw mut w) as *mut u16),
        (-1i32),
        (&raw mut r),
        ((((32 | 1) | 4) | 2048) as u32),
    );
    SelectObject(dc, old);
    DeleteObject(font);
}

unsafe fn detail_symbol(
    dc: *mut c_void,
    layout: *mut Json,
    s: *mut Json,
    o: *mut Json,
    mut r: tagRECT,
) {
    let cx: i32 = (((r).left + (r).right) / 2);
    let cy: i32 = (((r).top + (r).bottom) / 2);
    let radius: i32 = (fmax(
        1.0f64,
        (fmin(
            (((r).right - (r).left) as f64),
            (((r).bottom - (r).top) as f64),
        ) * 0.5f64),
    ) as i32);
    SelectObject(dc, GetStockObject(0));
    if is(o, c"shape".as_ptr().cast_mut(), c"box".as_ptr().cast_mut()) {
        border(dc, r);
    } else {
        r = tagRECT {
            left: (cx - radius),
            top: (cy - radius),
            right: (cx + radius),
            bottom: (cy + radius),
        };
        if is(
            o,
            c"shape".as_ptr().cast_mut(),
            c"hexagon".as_ptr().cast_mut(),
        ) {
            let mut pts: [tagPOINT; 6] = [tagPOINT::default(); 6];
            {
                let mut i: i32 = 0;
                while (i < 6) {
                    (*((&raw mut pts) as *mut tagPOINT).offset(i as isize)) = dot_point(v(
                        ((cx as f64)
                            + ((radius as f64)
                                * cos((((i as f64) * 3.141592653589793f64) / 3.0f64)))),
                        ((cy as f64)
                            + ((radius as f64)
                                * sin((((i as f64) * 3.141592653589793f64) / 3.0f64)))),
                    ));
                    i += 1;
                }
            }
            Polygon(dc, ((&raw mut pts) as *mut tagPOINT), 6);
        } else {
            Ellipse(dc, (r).left, (r).top, (r).right, (r).bottom);
        }
    }
    let mut top = sheet_words(
        PlanRef::from_raw(o).text(c"text"),
        PlanRef::from_raw(layout),
        PlanRef::from_raw(s),
    );
    let size: f64 = clamp(
        number(o, c"fontSize".as_ptr().cast_mut(), 10.0f64),
        3.0f64,
        144.0f64,
    );
    if is(
        o,
        c"shape".as_ptr().cast_mut(),
        c"split".as_ptr().cast_mut(),
    ) {
        let mut bottom = sheet_words(
            PlanRef::from_raw(o).text(c"sub"),
            PlanRef::from_raw(layout),
            PlanRef::from_raw(s),
        );
        line(dc, (r).left, cy, (r).right, cy);
        detail_label(
            dc,
            tagRECT {
                left: (cx - ((radius * 2) / 3)),
                top: (cy - ((radius * 4) / 5)),
                right: (cx + ((radius * 2) / 3)),
                bottom: cy,
            },
            ((&raw mut top) as *mut i8),
            size,
            true,
        );
        detail_label(
            dc,
            tagRECT {
                left: (cx - ((radius * 2) / 3)),
                top: cy,
                right: (cx + ((radius * 2) / 3)),
                bottom: (cy + ((radius * 4) / 5)),
            },
            ((&raw mut bottom) as *mut i8),
            (size * 0.8f64),
            false,
        );
    } else {
        InflateRect(
            (&raw mut r),
            ((-((r).right - (r).left)) / 8),
            ((-((r).bottom - (r).top)) / 8),
        );
        let mut start: *mut i8 = ((&raw mut top) as *mut i8);
        let mut lines: [*mut i8; 3] = {
            let mut values = [null_mut::<i8>(); 3];
            values[0] = ((&raw mut top) as *mut i8);
            values
        };
        let mut n: i32 = 1;
        while ((n < 3)
            && ({
                let value = strchr(start, 10);
                start = value;
                value
            } != (null_mut::<c_void>() as *mut i8)))
        {
            (*{
                let place = (&raw mut start);
                let old = *place;
                *place = (*place).add(1);
                old
            }) = (0 as i8);
            (*((&raw mut lines) as *mut *mut i8).offset({
                let place = (&raw mut n);
                let old = *place;
                *place += 1;
                old
            } as isize)) = start;
        }
        {
            let mut i: i32 = 0;
            while (i < n) {
                detail_label(
                    dc,
                    tagRECT {
                        left: (r).left,
                        top: ((r).top + ((i * ((r).bottom - (r).top)) / n)),
                        right: (r).right,
                        bottom: ((r).top + (((i + 1) * ((r).bottom - (r).top)) / n)),
                    },
                    (*((&raw mut lines) as *mut *mut i8).offset(i as isize)),
                    size,
                    true,
                );
                i += 1;
            }
        }
    }
}

/// # Safety
/// The editor owns the drawing and lends a live layout, item and sheet DC.
unsafe fn draw_picture(dc: *mut c_void, layout: *mut Json, o: *mut Json, r: tagRECT) -> bool {
    let (layout, item, drawing) = unsafe {
        (
            PlanRef::from_raw(layout),
            PlanRef::from_raw(o),
            PlanRef::from_raw(plan()),
        )
    };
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

unsafe fn draw_item(
    dc: *mut c_void,
    layout: *mut Json,
    s: *mut Json,
    o: *mut Json,
    output: bool,
) -> bool {
    let r: tagRECT = item_box(o);
    let k: *mut i8 = text(o, c"kind".as_ptr().cast_mut());
    if sheet_hidden(layout, o) {
        return true;
    }
    if (strcmp(k, c"plan".as_ptr().cast_mut()) == 0) {
        return viewport(dc, PlanRef::from_raw(o), r);
    }
    if (strcmp(k, c"image".as_ptr().cast_mut()) == 0) {
        return draw_picture(dc, layout, o, r);
    }
    if ((strcmp(k, c"view3d".as_ptr().cast_mut()) == 0)
        || (strcmp(k, c"elevation".as_ptr().cast_mut()) == 0))
    {
        let legacy: bool = (((strcmp(k, c"view3d".as_ptr().cast_mut()) == 0)
            && (((*text(o, c"imageId".as_ptr().cast_mut())) as i32) != 0))
            && !is(
                o,
                c"style".as_ptr().cast_mut(),
                c"lines".as_ptr().cast_mut(),
            ));
        let picture: bool = (((((legacy as i32) != 0) && !output)
            && sheet_plot_stale(PlanRef::from_raw(o)))
            && ((draw_picture(dc, layout, o, r) as i32) != 0));
        if ((!picture && !draw_sheet_plot(dc, r, PlanRef::from_raw(o), 102., output))
            && !(((legacy as i32) != 0) && ((draw_picture(dc, layout, o, r) as i32) != 0)))
        {
            return false;
        }
        if flag(o, c"border".as_ptr().cast_mut()) {
            border(dc, r);
        }
        if flag(o, c"showTitle".as_ptr().cast_mut()) {
            let item = PlanRef::from_raw(o);
            let scale = if item.is(c"kind", c"elevation") {
                printed_scale(item)
            } else {
                std::ffi::CString::default()
            };
            let mut title = [0i8; 1024];
            for (dest, byte) in title[..1023].iter_mut().zip(
                item.text(c"title")
                    .to_bytes()
                    .iter()
                    .chain(b"   ")
                    .chain(scale.to_bytes()),
            ) {
                *dest = *byte as i8;
            }
            sheet_label(
                dc,
                tagRECT {
                    left: (r).left,
                    top: ((r).bottom + 3),
                    right: (r).right,
                    bottom: ((r).bottom + 40),
                },
                fixed_cstr(&title),
            );
        }
        return true;
    }
    if (strcmp(k, c"schedule".as_ptr().cast_mut()) == 0) {
        let t: *mut Json = schedule_content(plan(), o);
        if ((t).is_null() || ((flag(t, c"limited".as_ptr().cast_mut()) as i32) != 0)) {
            return false;
        }
        schedule_draw(
            dc,
            r,
            t,
            o,
            (((((43u8) as i32) | ((((42u8) as u16) as i32) << 8)) as u32)
                | (((38u8) as u32) << 16)),
            true,
        );
        return true;
    }
    if (strcmp(k, c"table".as_ptr().cast_mut()) == 0) {
        let t: *mut Json = layout_table(layout, s, o);
        let dim: V = schedule_dimensions(t, o, true);
        schedule_draw(
            dc,
            box_(
                num(o, c"x".as_ptr().cast_mut()),
                num(o, c"y".as_ptr().cast_mut()),
                (dim).x,
                (dim).y,
            ),
            t,
            o,
            (((((43u8) as i32) | ((((42u8) as u16) as i32) << 8)) as u32)
                | (((38u8) as u32) << 16)),
            true,
        );
        drop(t);
        return true;
    }
    let saved: i32 = SaveDC(dc);
    if (saved == 0) {
        return false;
    }
    let c: u32 = ink(o, c"color".as_ptr().cast_mut());
    let pen: *mut c_void = CreatePen(
        (if ((flag(o, c"dash".as_ptr().cast_mut()) as i32) != 0) {
            1
        } else {
            0
        }),
        (if ((flag(o, c"dash".as_ptr().cast_mut()) as i32) != 0) {
            1
        } else {
            dots(
                (clamp(
                    number(o, c"weight".as_ptr().cast_mut(), 0.25f64),
                    0.13f64,
                    4.0f64,
                ) / 25.4f64),
            )
        }),
        c,
    );
    let brush: *mut c_void = (if !(get(o, c"fill".as_ptr().cast_mut())).is_null() {
        CreateSolidBrush(ink(o, c"fill".as_ptr().cast_mut()))
    } else {
        null_mut::<c_void>()
    });
    SelectObject(dc, pen);
    if !(brush).is_null() {
        SelectObject(dc, brush);
    }
    SetTextColor(dc, c);
    let mut ok: bool = true;
    if (strcmp(k, c"text".as_ptr().cast_mut()) == 0) {
        draw_sheet_note(
            dc,
            PlanRef::from_raw(layout),
            PlanRef::from_raw(s),
            PlanRef::from_raw(o),
        );
    } else if (strcmp(k, c"callout".as_ptr().cast_mut()) == 0) {
        detail_symbol(dc, layout, s, o, r);
    } else if (strcmp(k, c"dim".as_ptr().cast_mut()) == 0) {
        paper_dimension(dc, layout, s, o, r);
    } else if (strcmp(k, c"cloud".as_ptr().cast_mut()) == 0) {
        cloud(dc, r);
    } else if (strcmp(k, c"rect".as_ptr().cast_mut()) == 0) {
        border(dc, r);
    } else if (strcmp(k, c"circle".as_ptr().cast_mut()) == 0) {
        Ellipse(dc, (r).left, (r).top, (r).right, (r).bottom);
    } else if (strcmp(k, c"line".as_ptr().cast_mut()) == 0) {
        line(dc, (r).left, (r).top, (r).right, (r).bottom);
        {
            let mut i: i32 = 0;
            while (i < 2) {
                if flag(
                    o,
                    (if (i != 0) {
                        c"arrowEnd".as_ptr().cast_mut()
                    } else {
                        c"arrowStart".as_ptr().cast_mut()
                    }),
                ) {
                    let p: V = (if (i != 0) {
                        v(((r).right as f64), ((r).bottom as f64))
                    } else {
                        v(((r).left as f64), ((r).top as f64))
                    });
                    let u: V = mul(
                        unit(v(
                            (((r).right - (r).left) as f64),
                            (((r).bottom - (r).top) as f64),
                        )),
                        ((if (i != 0) { (-12i32) } else { 12 }) as f64),
                    );
                    {
                        let mut j: i32 = (-1i32);
                        while (j <= 1) {
                            {
                                let t: V = add(p, rotate(u, ((j as f64) * 0.42f64)));
                                line(
                                    dc,
                                    ((p).x as i32),
                                    ((p).y as i32),
                                    ((t).x as i32),
                                    ((t).y as i32),
                                );
                            }
                            j += 2;
                        }
                    }
                }
                i += 1;
            }
        }
    } else {
        ok = false;
    }
    RestoreDC(dc, saved);
    DeleteObject(pen);
    if !(brush).is_null() {
        DeleteObject(brush);
    }
    return ok;
}

unsafe fn compose_page(
    dc: *mut c_void,
    layout: *mut Json,
    s: *mut Json,
    mut area: tagRECT,
    selection: *mut Json,
    output: bool,
) -> bool {
    let b: PaperFrame = sheet_frame(layout, s);
    let Some(_saved) = SavedDc::save(dc) else {
        return false;
    };
    IntersectClipRect(dc, area.left, area.top, area.right, area.bottom);
    FillRect(dc, (&raw mut area), GetStockObject(0));
    SetMapMode(dc, 8);
    SetWindowExtEx(dc, dots((b).w), dots((b).h), null_mut::<tagSIZE>());
    SetViewportExtEx(
        dc,
        ((area).right - (area).left),
        ((area).bottom - (area).top),
        null_mut::<tagSIZE>(),
    );
    SetViewportOrgEx(dc, (area).left, (area).top, null_mut::<tagPOINT>());
    SetBkMode(dc, 1);
    SelectObject(dc, GetStockObject(5));
    title_block(dc, PlanRef::from_raw(layout), PlanRef::from_raw(s), b);
    let mut ok: bool = true;
    {
        let mut layer: i32 = (if ((flag(s, c"noMaster".as_ptr().cast_mut()) as i32) != 0) {
            1
        } else {
            0
        });
        while (layer <= 1) {
            {
                let items: *mut Json = (if (layer != 0) {
                    sheet_items(layout, s)
                } else {
                    get(layout, c"master".as_ptr().cast_mut())
                });
                {
                    let mut i: i32 = 0;
                    while (i < count(items)) {
                        {
                            let o: *mut Json = at(items, i);
                            if !draw_item(dc, layout, s, o, output) {
                                ok = false;
                                let r: tagRECT = item_box(o);
                                border(dc, r);
                                sheet_label(dc, r, c"Unavailable view or item");
                            }
                        }
                        i += 1;
                    }
                }
            }
            layer += 1;
        }
    }
    if !(selection).is_null() {
        SelectObject(dc, GetStockObject(19));
        SetDCPenColor(
            dc,
            (((((10u8) as i32) | ((((100u8) as u16) as i32) << 8)) as u32)
                | (((255u8) as u32) << 16)),
        );
        let bb: Bounds = sheet_bounds(layout, s, selection);
        let mut r: tagRECT = box_(
            ((bb).lo).x,
            ((bb).lo).y,
            (((bb).hi).x - ((bb).lo).x),
            (((bb).hi).y - ((bb).lo).y),
        );
        InflateRect((&raw mut r), 6, 6);
        border(dc, r);
    }
    ok
}

#[no_mangle]
pub unsafe extern "C" fn draw_page(
    dc: *mut c_void,
    layout: *mut Json,
    s: *mut Json,
    area: tagRECT,
    selection: *mut Json,
) -> bool {
    return compose_page(dc, layout, s, area, selection, true);
}

#[no_mangle]
pub unsafe extern "C" fn draw_layout_page(
    dc: *mut c_void,
    layout: *mut Json,
    s: *mut Json,
    area: tagRECT,
) -> bool {
    return compose_page(dc, layout, s, area, null_mut::<Json>(), false);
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
        if !unsafe {
            draw_page(
                dc.0.as_ptr(),
                layout.as_ptr().cast_mut(),
                sheet.as_ptr().cast_mut(),
                area,
                null_mut(),
            )
        } {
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
        // SAFETY: the legacy renderer reads these two trees and never
        // retains them. There is no mutable selection on output pages.
        return unsafe {
            draw_page(
                dc,
                layout.as_ptr().cast_mut(),
                sheet.as_ptr().cast_mut(),
                area,
                null_mut(),
            )
        };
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
    mut item: PlanEdit<'_>,
    table: &ScheduleMetrics<'_>,
    from: i32,
) -> Option<i32> {
    if page_items(layout, sheet).count() >= 2048 {
        return None;
    }
    let frame = frame_of(layout, sheet);
    let inset = frame.m + frame.pad;
    let width = frame.w - 2. * inset - frame.right;
    let height = frame.h - 2. * inset - frame.bottom;
    let area = area_of(layout, sheet);
    let long = fmax(frame.w, frame.h);
    item.set_number(
        c"fontSize",
        if long >= 30. {
            10.
        } else if long >= 22. {
            9.
        } else {
            7.
        },
    );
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
        let right = space.right_edge(pos.x, inset, width, height, 0.45);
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
    print_document(owner, wide_str!("Open Architect Drawings"), &mut job)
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
