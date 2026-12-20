use crate::*;
use std::ffi::CStr;
use std::io::{self, Write};

/// Write runs between markup or control bytes directly to the destination.
/// A truncated or invalid UTF-8 label keeps its original bytes.
fn escaped(out: &mut impl Write, bytes: &[u8]) -> io::Result<()> {
    let mut start = 0;
    for (i, &byte) in bytes.iter().enumerate() {
        let escape: &[u8] = match byte {
            b'&' => b"&amp;",
            b'<' => b"&lt;",
            b'>' => b"&gt;",
            b'"' => b"&quot;",
            b'\'' => b"&#39;",
            b'\n' | b'\r' | b'\t' | 32..=255 => continue,
            _ => b"",
        };
        out.write_all(&bytes[start..i])?;
        out.write_all(escape)?;
        start = i + 1;
    }
    out.write_all(&bytes[start..])
}

/// Excel counts non-BMP characters as two of the 31 UTF-16 units.
/// The legacy format collapses groups of invalid separators to one space.
fn sheet_title(title: &CStr) -> Vec<u8> {
    let mut name = Vec::with_capacity(93);
    let mut units = 0;
    let mut space = false;
    let mut bytes = title.to_bytes();
    while let Some((&first, rest)) = bytes.split_first() {
        if units >= 31 {
            break;
        }
        if first <= 32 || b"[]:*?/\\'".contains(&first) {
            space = !name.is_empty();
            bytes = rest;
            continue;
        }
        let width = match first {
            0..=127 => 1,
            128..=223 => 2,
            224..=239 => 3,
            _ => 4,
        };
        let next = units + usize::from(space) + if width == 4 { 2 } else { 1 };
        if next > 31 {
            break;
        }
        let Some(unit) = bytes
            .get(..width)
            .filter(|unit| unit[1..].iter().all(|b| b & 0xc0 == 0x80))
        else {
            bytes = rest;
            continue;
        };
        if space {
            name.push(b' ');
            space = false
        }
        name.extend_from_slice(unit);
        units = next;
        bytes = &bytes[width..];
    }
    if name.is_empty() {
        name.extend_from_slice(b"Sheet1")
    }
    name
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Format {
    Excel,
    Html,
    Tab,
    Csv,
}

impl Format {
    fn read(name: &CStr) -> Self {
        match name.to_bytes() {
            b"xls" => Self::Excel,
            b"html" => Self::Html,
            b"txt" => Self::Tab,
            _ => Self::Csv,
        }
    }
}

pub(crate) struct TableColumn<'a> {
    pub(crate) label: &'a CStr,
    pub(crate) width: Option<i32>,
}

/// The output borrow lasts for one report. Text cells never accept a
/// formula. Numeric formulas are generated from the selected columns.
pub(crate) struct Table<W> {
    out: W,
    format: Format,
    count: i32,
    column: i32,
    row: i32,
}

fn invalid_table() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "Invalid table dimensions or value",
    )
}

impl<W: Write> Table<W> {
    pub(crate) fn start(
        out: W,
        format: &CStr,
        title: &CStr,
        columns: &[TableColumn<'_>],
    ) -> io::Result<Self> {
        let count = i32::try_from(columns.len()).map_err(|_| invalid_table())?;
        if count == 0 {
            return Err(invalid_table());
        }
        let mut table = Self {
            out,
            format: Format::read(format),
            count,
            column: 0,
            row: 0,
        };
        table.header(title, columns)?;
        Ok(table)
    }

    fn header(&mut self, title: &CStr, columns: &[TableColumn<'_>]) -> io::Result<()> {
        let out = &mut self.out;
        match self.format {
            Format::Excel => {
                out.write_all(XML_OPEN)?;
                escaped(out, title.to_bytes())?;
                let created = crate::templates::timestamp();
                out.write_all(b"</Title><Created>")?;
                let (seconds, _) = created
                    .to_bytes()
                    .split_at_checked(19)
                    .ok_or_else(invalid_table)?;
                out.write_all(seconds)?;
                out.write_all(b"Z</Created></DocumentProperties><Styles>")?;
                out.write_all(XML_STYLES)?;
                escaped(out, &sheet_title(title))?;
                out.write_all(b"\"><Table>")?;
                for col in columns {
                    let width = col.width.map_or(108, |w| i64::from(w) * 3 / 4);
                    write!(out, "<Column ss:Width=\"{width}\"/>")?
                }
            }
            Format::Html => {
                out.write_all(b"<!doctype html><html lang=\"en\"><meta charset=\"utf-8\"><title>")?;
                escaped(out, title.to_bytes())?;
                out.write_all(HTML_STYLES)?;
                escaped(out, title.to_bytes())?;
                out.write_all(b"</h1><table><thead>")?;
            }
            Format::Csv | Format::Tab => out.write_all(b"\xef\xbb\xbf")?,
        }
        for col in columns {
            self.text(col.label)?
        }
        self.end_row()
    }

    pub(crate) fn styled(&self) -> bool {
        matches!(self.format, Format::Excel | Format::Html)
    }
    pub(crate) fn row(&self) -> i32 {
        self.row
    }
    pub(crate) fn count(&self) -> i32 {
        self.count
    }

    pub(crate) fn heading(&mut self, title: &CStr) -> io::Result<()> {
        if self.column != 0 || !self.styled() {
            return Ok(());
        }
        let out = &mut self.out;
        if self.format == Format::Excel {
            write!(
                out,
                "<Row><Cell ss:StyleID=\"Group\" ss:MergeAcross=\"{}\"><Data ss:Type=\"String\">",
                self.count - 1
            )?;
            escaped(out, title.to_bytes())?;
            out.write_all(b"</Data></Cell></Row>\r\n")?
        } else {
            write!(out, "<tr><th colspan=\"{}\">", self.count)?;
            escaped(out, title.to_bytes())?;
            out.write_all(b"</th></tr>\r\n")?
        }
        self.next_row()
    }

    pub(crate) fn text(&mut self, text: &CStr) -> io::Result<()> {
        self.cell(text, false, false, c"")
    }

    pub(crate) fn number(&mut self, value: f64, money: bool, formula: &CStr) -> io::Result<()> {
        if !value.is_finite() {
            return Err(invalid_table());
        }
        let mut number = if self.format == Format::Excel {
            significant_text(value, 15)
        } else if money {
            format!("{value:.2}")
        } else {
            significant_text(value, 10)
        };
        number.truncate(95);
        let text = std::ffi::CString::new(number).map_err(|_| invalid_table())?;
        self.cell(&text, true, money, formula)
    }

    fn cell(&mut self, text: &CStr, numeric: bool, money: bool, formula: &CStr) -> io::Result<()> {
        if !(0..self.count).contains(&self.column) {
            return Err(invalid_table());
        }
        let out = &mut self.out;
        match self.format {
            Format::Excel => {
                if self.column == 0 {
                    out.write_all(b"<Row>")?
                }
                out.write_all(b"<Cell")?;
                if self.row == 0 {
                    out.write_all(b" ss:StyleID=\"Head\"")?
                } else if money {
                    out.write_all(b" ss:StyleID=\"Money\"")?
                } else if numeric {
                    out.write_all(b" ss:StyleID=\"Qty\"")?
                }
                if !formula.is_empty() {
                    out.write_all(b" ss:Formula=\"")?;
                    escaped(out, formula.to_bytes())?;
                    out.write_all(b"\"")?;
                }
                out.write_all(if numeric {
                    b"><Data ss:Type=\"Number\">"
                } else {
                    b"><Data ss:Type=\"String\">"
                })?;
                escaped(out, text.to_bytes())?;
                out.write_all(b"</Data></Cell>")?
            }
            Format::Html => {
                if self.column == 0 {
                    out.write_all(b"<tr>")?
                }
                out.write_all(if self.row == 0 {
                    b"<th>"
                } else if numeric {
                    b"<td class=\"number\">"
                } else {
                    b"<td>"
                })?;
                if money {
                    out.write_all(b"$")?
                }
                escaped(out, text.to_bytes())?;
                out.write_all(if self.row == 0 { b"</th>" } else { b"</td>" })?
            }
            Format::Csv | Format::Tab => {
                if self.column != 0 {
                    out.write_all(if self.format == Format::Tab {
                        b"\t"
                    } else {
                        b","
                    })?
                }
                if numeric {
                    out.write_all(text.to_bytes())?
                } else {
                    csv_text(out, text)?
                }
            }
        }
        self.column += 1;
        Ok(())
    }

    fn next_row(&mut self) -> io::Result<()> {
        self.column = 0;
        self.row = self.row.checked_add(1).ok_or_else(invalid_table)?;
        Ok(())
    }

    pub(crate) fn end_row(&mut self) -> io::Result<()> {
        while self.column < self.count {
            self.text(c"")?
        }
        self.out.write_all(match self.format {
            Format::Excel => b"</Row>\r\n",
            Format::Html if self.row == 0 => b"</tr>\r\n</thead><tbody>\r\n",
            Format::Html => b"</tr>\r\n",
            _ => b"\r\n",
        })?;
        self.next_row()
    }

    pub(crate) fn finish(&mut self, note: &CStr) -> io::Result<()> {
        if self.column != 0 {
            self.end_row()?
        }
        let out = &mut self.out;
        match self.format {
            Format::Excel => {
                if !note.is_empty() {
                    write!(
                        out,
                        "<Row><Cell ss:MergeAcross=\"{}\"><Data ss:Type=\"String\">",
                        self.count - 1
                    )?;
                    escaped(out, note.to_bytes())?;
                    out.write_all(b"</Data></Cell></Row>")?;
                }
                out.write_all(b"</Table></Worksheet></Workbook>\r\n")?
            }
            Format::Html => {
                out.write_all(b"</tbody></table><p>")?;
                escaped(out, note.to_bytes())?;
                out.write_all(b"</p></html>\r\n")?
            }
            _ => (),
        }
        Ok(())
    }
}
const XML_OPEN:&[u8]=b"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n<?mso-application progid=\"Excel.Sheet\"?><Workbook xmlns=\"urn:schemas-microsoft-com:office:spreadsheet\" xmlns:ss=\"urn:schemas-microsoft-com:office:spreadsheet\"><DocumentProperties xmlns=\"urn:schemas-microsoft-com:office:office\"><Title>";
const XML_STYLES:&[u8]=b"<Style ss:ID=\"Default\" ss:Name=\"Normal\"><Font ss:FontName=\"Calibri\" ss:Size=\"11\"/></Style><Style ss:ID=\"Group\"><Font ss:Bold=\"1\"/><Interior ss:Pattern=\"Solid\" ss:Color=\"#EFEDE6\"/></Style><Style ss:ID=\"Head\"><Font ss:Bold=\"1\" ss:Color=\"#FFFFFF\"/><Interior ss:Pattern=\"Solid\" ss:Color=\"#3B3A36\"/></Style><Style ss:ID=\"Qty\"><NumberFormat ss:Format=\"#,##0.###\"/></Style><Style ss:ID=\"Money\"><NumberFormat ss:Format=\"$#,##0.00\"/></Style></Styles><Worksheet ss:Name=\"";
const HTML_STYLES:&[u8]=b"</title><style>body{font:14px 'Segoe UI',sans-serif;color:#302f2b;margin:24px}table{border-collapse:collapse;width:100%}th,td{padding:5px 8px;border:1px solid #ccc;text-align:left}th{background:#efede6}td.number{text-align:right;white-space:nowrap}tr{break-inside:avoid}@media print{body{margin:0;font-size:9pt}}</style><h1>";

/// # Safety
/// Supply a null pointer or text that stays terminated and readable
/// for this call. Nothing retains the input after the call.
unsafe fn native_text<'a>(value: *mut i8) -> &'a CStr {
    if value.is_null() {
        c""
    } else {
        unsafe { CStr::from_ptr(value) }
    }
}

/// # Safety
/// A non-null writer must still own the output stream it borrowed in
/// start_table. The caller excludes concurrent access to both objects.
unsafe fn legacy_table(
    t: *mut TableWriter,
    edit: impl FnOnce(&mut Table<&NativeOutput>) -> io::Result<()>,
) -> bool {
    let Some(state) = (unsafe { t.as_mut() }) else {
        return false;
    };
    if state.failed
        || state.count <= 0
        || !(0..=state.count).contains(&state.column)
        || state.row < 0
    {
        state.failed = true;
        return false;
    }
    let format = if state.excel {
        Format::Excel
    } else if state.html {
        Format::Html
    } else if state.tab {
        Format::Tab
    } else {
        Format::Csv
    };
    // SAFETY: the closure borrows the file for this one ABI operation.
    let ok = unsafe {
        NativeOutput::with(state.file, |out| {
            let mut table = Table {
                out,
                format,
                count: state.count,
                column: state.column,
                row: state.row,
            };
            let result = edit(&mut table);
            state.row = table.row;
            state.column = table.column;
            result.is_ok() && out.ok()
        })
    }
    .unwrap_or(false);
    state.failed = !ok;
    ok
}

/// # Safety
/// Lend space for the writer, a writable stream and optional terminated
/// strings. For a positive count, labels and any supplied widths each
/// contain that many readable elements. The stream stays open through
/// end_table. Column data is only borrowed during this call.
#[no_mangle]
pub unsafe extern "C" fn start_table(
    t: *mut TableWriter,
    f: *mut c_void,
    format: *mut i8,
    title: *mut i8,
    n: i32,
    labels: *mut *mut i8,
    widths: *mut i32,
) {
    if t.is_null() {
        return;
    }
    let kind = Format::read(unsafe { native_text(format) });
    let mut state = TableWriter {
        file: f,
        count: n,
        excel: kind == Format::Excel,
        html: kind == Format::Html,
        tab: kind == Format::Tab,
        ..Default::default()
    };
    let len = usize::try_from(n).unwrap_or(0);
    if f.is_null()
        || labels.is_null()
        || len == 0
        || len > isize::MAX as usize / size_of::<*mut i8>()
    {
        state.failed = true;
        unsafe { t.write(state) };
        return;
    }
    // SAFETY: the ABI arrays have the same positive count. Their borrows
    // end before the caller's output record is initialized.
    let names = unsafe { std::slice::from_raw_parts(labels, len) };
    let sizes = (!widths.is_null()).then(|| unsafe { std::slice::from_raw_parts(widths, len) });
    let columns: Vec<_> = names
        .iter()
        .enumerate()
        .map(|(i, &name)| TableColumn {
            label: unsafe { native_text(name) },
            width: sizes.map(|values| values[i]),
        })
        .collect();
    let title = unsafe { native_text(title) };
    unsafe {
        legacy_table(&mut state, |table| table.header(title, &columns));
        t.write(state);
    }
}

/// # Safety
/// Lend a live native writer and a null or terminated heading.
#[no_mangle]
pub unsafe extern "C" fn table_heading(t: *mut TableWriter, title: *mut i8) {
    let heading = unsafe { native_text(title) };
    unsafe { legacy_table(t, |table| table.heading(heading)) };
}

/// # Safety
/// Lend a live native writer and a null or terminated formula.
#[no_mangle]
pub unsafe extern "C" fn table_number(
    t: *mut TableWriter,
    value: f64,
    money: bool,
    formula: *mut i8,
) {
    let formula = unsafe { native_text(formula) };
    unsafe { legacy_table(t, |table| table.number(value, money, formula)) };
}

/// # Safety
/// Lend a live native writer and a null or terminated value.
#[no_mangle]
pub unsafe extern "C" fn table_text(t: *mut TableWriter, s: *mut i8) {
    let text = unsafe { native_text(s) };
    unsafe { legacy_table(t, |table| table.text(text)) };
}

/// # Safety
/// Lend a live native writer with exclusive access to its stream.
#[no_mangle]
pub unsafe extern "C" fn table_end_row(t: *mut TableWriter) {
    unsafe { legacy_table(t, |table| table.end_row()) };
}

/// # Safety
/// Lend a live native writer and a null or terminated footer. The caller
/// retains ownership of the stream, including responsibility for closing it.
#[no_mangle]
pub unsafe extern "C" fn end_table(t: *mut TableWriter, note: *mut i8) -> bool {
    let note = unsafe { native_text(note) };
    unsafe { legacy_table(t, |table| table.finish(note)) }
}

#[test]
fn sheet_names_bound_utf16_length_and_skip_incomplete_text() {
    assert_eq!(sheet_title(c"   /*[]:'?"), b"Sheet1");
    assert_eq!(sheet_title(c" /a//:b  ?"), b"a b");
    assert_eq!(sheet_title(c"ab\xe2\x82"), b"ab");
    for (before, suffix) in [(28, " 🚪"), (29, ""), (30, ""), (31, ""), (32, "")] {
        let text = std::ffi::CString::new(format!("{} / 🚪", "r".repeat(before))).unwrap();
        assert_eq!(
            sheet_title(&text),
            format!("{}{suffix}", "r".repeat(before.min(31))).as_bytes()
        )
    }
}

#[test]
fn table_errors_propagate_and_rows_have_the_declared_width() {
    let headers = [
        TableColumn {
            label: c"First",
            width: None,
        },
        TableColumn {
            label: c"Next",
            width: None,
        },
    ];
    let mut out = Vec::new();
    assert!(Table::start(&mut out, c"csv", c"", &[]).is_err());
    let mut short = [0u8; 6];
    assert!(Table::start(&mut short.as_mut_slice(), c"csv", c"", &headers).is_err());
    let mut table = Table::start(&mut out, c"csv", c"", &headers).unwrap();
    assert!(table.number(f64::NAN, false, c"").is_err());
    table.text(c"=1").unwrap();
    table.number(5., true, c"=5").unwrap();
    assert!(table.text(c"extra").is_err());
    table.end_row().unwrap();
    table.text(c"last").unwrap();
    table.finish(c"").unwrap();
    assert_eq!(
        out,
        b"\xef\xbb\xbf\"First\",\"Next\"\r\n\"'=1\",5.00\r\n\"last\",\"\"\r\n"
    );
}

struct ReportLayout {
    width: i32,
    margin: i32,
    step: i32,
    height: i32,
    rows: i32,
    columns: i32,
    vertical: i32,
    pages: i32,
}

// MulDiv rounds positive measurements to the nearest printer dot.
fn printer_dots(value: i32, scale: i32, denominator: i32) -> Option<i32> {
    if value < 0 || scale < 0 || denominator <= 0 {
        return None;
    }
    let result =
        (i64::from(value) * i64::from(scale) + i64::from(denominator) / 2) / i64::from(denominator);
    result.try_into().ok()
}

impl ReportLayout {
    fn new(a: PrintArea, headers: i32, lines: i32) -> Option<Self> {
        if !(1..=128).contains(&headers) || lines < 0 || a.height < 1 || a.width < 1 {
            return None;
        }
        let horizontal = printer_dots(17, a.dpi_x, 72)?;
        let step = printer_dots(17, a.dpi_y, 72)?;
        if horizontal < 1 || step < 1 {
            return None;
        }
        let width = a.width - horizontal;
        let rows = a.height / step - 5;
        if rows < 1 || width < horizontal.checked_mul(4)? {
            return None;
        }
        let height = -printer_dots(9, a.dpi_y, 72)?;
        let columns = (i64::from(width) / (5 * i64::from(horizontal))).clamp(2, 128) as i32;
        let columns = columns.min(headers);
        // Repeat the identifying column on every horizontal tile.
        let tiles = if headers == 1 {
            1
        } else {
            1 + (headers - 2) / (columns - 1)
        };
        let vertical = 1 + (lines - 1).max(0) / rows;
        let pages = vertical.checked_mul(tiles)?;
        Some(Self {
            width,
            margin: horizontal / 2,
            step,
            height,
            rows,
            columns,
            vertical,
            pages,
        })
    }

    fn tile(&self, index: usize, headers: i32) -> Option<(i32, i32, i32)> {
        let index = i32::try_from(index).ok()?;
        if index >= self.pages {
            return None;
        }
        let start = (index % self.vertical).checked_mul(self.rows)?;
        let first = 1 + (index / self.vertical) * (self.columns - 1);
        let count = self.columns.min(1 + headers - first);
        (count >= 1).then_some((start, first, count))
    }
}

struct ReportPrint<'a> {
    title: &'a [u16],
    headers: &'a [&'a std::ffi::CStr],
    lines: PlanRef<'a>,
    totals: PlanRef<'a>,
    prepared: Option<(ReportLayout, DrawingObject, DrawingObject)>,
}

impl PrintDocument for ReportPrint<'_> {
    fn prepare(&mut self, area: PrintArea) -> i32 {
        self.prepared = None;
        let Some(count) = self
            .lines
            .count()
            .checked_add(i32::from(!self.totals.is_null()))
        else {
            return -1;
        };
        let Some(layout) = ReportLayout::new(area, self.headers.len() as i32, count) else {
            return -1;
        };
        let Some(regular) = DrawingObject::ui_font(layout.height, 400, false, false, 0) else {
            return -1;
        };
        let Some(bold) = DrawingObject::ui_font(layout.height, 700, false, false, 0) else {
            return -1;
        };
        let pages = layout.pages;
        self.prepared = Some((layout, regular, bold));
        pages
    }

    fn draw(&mut self, canvas: PrintCanvas<'_>, index: usize) -> bool {
        let Some((layout, regular, bold)) = &self.prepared else {
            return false;
        };
        let Some((start, first, cols)) = layout.tile(index, self.headers.len() as i32) else {
            return false;
        };
        let dc = canvas.dc();
        // SAFETY: the host keeps this DC live for the duration of draw.
        let Some(saved) = (unsafe { SavedDc::save(dc) }) else {
            return false;
        };
        let mut title: Vec<_> = self
            .title
            .iter()
            .copied()
            .take_while(|&ch| ch != 0)
            .take(380)
            .collect();
        if matches!(title.last(), Some(0xd800..=0xdbff)) {
            title.pop();
        }
        title.extend(format!("     Page {}", index + 1).encode_utf16());
        // SAFETY: fonts belong to this document until the saved DC is
        // restored. TextOutW reads exactly the provided code units.
        unsafe {
            SelectObject(dc, bold.raw());
            SelectObject(dc, GetStockObject(5));
            SetBkMode(dc, 1);
            if TextOutW(
                dc,
                layout.margin,
                layout.step / 2,
                title.as_mut_ptr(),
                title.len() as i32,
            ) == 0
            {
                return false;
            }
        }
        for j in -1..layout.rows {
            let Some(row) = start.checked_add(j) else {
                return false;
            };
            let line = if j < 0 {
                PlanRef::empty()
            } else if row < self.lines.count() {
                self.lines.at(row)
            } else if row == self.lines.count() && !self.totals.is_null() {
                self.totals
            } else {
                break;
            };
            let font = if j < 0 { bold } else { regular };
            // SAFETY: this selected font stays owned through RestoreDC.
            unsafe {
                SelectObject(dc, font.raw());
            }
            for k in 0..cols {
                let col = if k == 0 { 0 } else { first + k - 1 };
                let text = if j < 0 {
                    self.headers[col as usize]
                } else {
                    line.at(col).as_text()
                };
                let Some(left) = printer_dots(k, layout.width, cols) else {
                    return false;
                };
                let Some(right) = printer_dots(k + 1, layout.width, cols) else {
                    return false;
                };
                // The page layout reserves five extra rows, and a full
                // horizontal margin. All four coordinates fit the print area.
                let mut rect = tagRECT {
                    left: layout.margin + left,
                    right: layout.margin + right,
                    top: (3 + j) * layout.step,
                    bottom: (4 + j) * layout.step,
                };
                let mut buffer = [0; 4096];
                write_wide_label(&mut buffer, text);
                // SAFETY: the private label is terminated and this mode
                // does not modify its contents. The DC is lent by canvas.
                unsafe {
                    Rectangle(dc, rect.left, rect.top, rect.right, rect.bottom);
                    InflateRect(&mut rect, -layout.step / 5, -layout.step / 8);
                    DrawTextW(
                        dc,
                        buffer.as_mut_ptr(),
                        -1,
                        &mut rect,
                        32 | 4 | 32768 | 2048,
                    );
                }
            }
        }
        saved.restore()
    }
}

/// # Safety
/// The owner belongs to the editor thread. The caller lends an immutable
/// table for the synchronous print session, including modal callbacks.
pub(crate) unsafe fn print_rows(
    owner: *mut c_void,
    title: &[u16],
    headers: &[&std::ffi::CStr],
    lines: PlanRef<'_>,
    totals: PlanRef<'_>,
) -> bool {
    if !(1..=128).contains(&headers.len()) {
        return false;
    }
    let mut job = ReportPrint {
        title,
        headers,
        lines,
        totals,
        prepared: None,
    };
    print_document(owner, title, &mut job)
}

/// # Safety
/// The caller lends a terminated name and a live, immutable table.
#[no_mangle]
pub unsafe extern "C" fn print_table(
    owner: *mut c_void,
    name: *mut u16,
    headers: *mut Json,
    lines: *mut Json,
) -> bool {
    if name.is_null() {
        return false;
    }
    let heads = PlanRef::from_raw(headers);
    if !(1..=128).contains(&heads.count()) {
        return false;
    }
    let names: Vec<_> = heads.children().map(PlanRef::as_text).collect();
    print_rows(
        owner,
        wide_units(name),
        &names,
        PlanRef::from_raw(lines),
        PlanRef::empty(),
    )
}

#[test]
fn print_tiles_repeat_the_first_column_and_check_page_bounds() {
    let mut area = PrintArea {
        width: 275,
        height: 255,
        dpi_x: 72,
        dpi_y: 72,
        paper_width: 275,
        paper_height: 255,
        offset_x: 0,
        offset_y: 0,
    };
    let layout = ReportLayout::new(area, 6, 11).unwrap();
    assert_eq!((layout.columns, layout.rows, layout.pages), (3, 10, 6));
    assert_eq!(layout.tile(0, 6), Some((0, 1, 3)));
    assert_eq!(layout.tile(3, 6), Some((10, 3, 3)));
    assert_eq!(layout.tile(5, 6), Some((10, 5, 2)));
    assert!(layout.tile(6, 6).is_none());
    assert_eq!(ReportLayout::new(area, 1, 0).unwrap().pages, 1);
    assert!(ReportLayout::new(area, 128, i32::MAX).is_none());
    area.dpi_y = 0;
    assert!(ReportLayout::new(area, 3, 3).is_none());
    assert_eq!(printer_dots(i32::MAX, i32::MAX, 1), None);
}
