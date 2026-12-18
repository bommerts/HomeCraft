use crate::*;
/* Shared by schedules and material lists. Stream to the staged save file.
Only formulas assembled by the program are ever written as formulas. */

unsafe fn escaped(file: *mut c_void, mut s: *mut i8) {
    while (*s) != 0 {
        {
            if (*s as i32) == 38 {
                fputs(c"&amp;".as_ptr().cast_mut(), file);
            } else if (*s as i32) == 60 {
                fputs(c"&lt;".as_ptr().cast_mut(), file);
            } else if (*s as i32) == 62 {
                fputs(c"&gt;".as_ptr().cast_mut(), file);
            } else if (*s as i32) == 34 {
                fputs(c"&quot;".as_ptr().cast_mut(), file);
            } else if (*s as i32) == 39 {
                fputs(c"&#39;".as_ptr().cast_mut(), file);
            } else if ((*s as u8) as i32) > 31
                || (*s as i32) == 10
                || (*s as i32) == 13
                || (*s as i32) == 9
            {
                fputc(*s as i32, file);
            }
        }
        s = s.add(1);
    }
}

unsafe fn sheet_title(file: *mut c_void, title: *mut i8) {
    let mut name: [i8; 128] = [0; 128];
    let mut n: i32 = 0;
    let mut chars: i32 = 0;
    let mut space: bool = false;
    let mut s: *mut u8 = title as *mut u8;
    'cycle1: while ((*s as i32) != 0 && chars < 31) {
        if ((*s as i32) <= 32 || !strchr(c"[]:*?/\\'".as_ptr().cast_mut(), *s as i32).is_null()) {
            space = n > 0;
            s = s.add(1);
            {
                continue 'cycle1;
            }
        }
        let bytes: i32 = (if ((*s as i32) < 128) {
            1
        } else {
            (if ((*s as i32) < 224) {
                2
            } else {
                (if ((*s as i32) < 240) { 3 } else { 4 })
            })
        });
        let used: i32 = if bytes == 4 { 2 } else { 1 };
        if chars + (space as i32) + used > 31 {
            break 'cycle1;
        }
        let mut k: i32 = 1;
        while (k < bytes && ((*s.offset(k as isize) as i32) & 192) == 128) {
            k += 1;
        }
        if k < bytes {
            s = s.add(1);
            {
                continue 'cycle1;
            }
        }
        if space {
            name[{
                let old = n;
                n += 1;
                old
            } as usize] = 32 as i8;
            chars += 1;
            space = false;
        }
        memcpy(
            (&raw mut name as *mut i8).offset(n as isize) as *mut c_void,
            s as *mut c_void,
            bytes as usize,
        );
        n += bytes;
        {
            let place = &raw mut s;
            *place = (*place).offset(bytes as isize);
            *place
        };
        chars += used;
    }
    name[n as usize] = 0 as i8;
    escaped(
        file,
        if n != 0 {
            (&raw mut name as *mut i8)
        } else {
            c"Sheet1".as_ptr().cast_mut()
        },
    );
}

#[no_mangle]
pub unsafe extern "C" fn table_heading(t: *mut TableWriter, title: *mut i8) {
    if (*t).column != 0 || (!(*t).html && !(*t).excel) {
        return;
    }
    if (*t).excel {
        fprintf(
            (*t).file,
            c"<Row><Cell ss:StyleID=\"Group\" ss:MergeAcross=\"%d\"><Data ss:Type=\"String\">"
                .as_ptr()
                .cast_mut(),
            (*t).count - 1,
        );
    } else {
        fprintf(
            (*t).file,
            c"<tr><th colspan=\"%d\">".as_ptr().cast_mut(),
            (*t).count,
        );
    }
    escaped((*t).file, title);
    fputs(
        (if ((*t).excel as i32) != 0 {
            c"</Data></Cell></Row>\r\n".as_ptr().cast_mut()
        } else {
            c"</th></tr>\r\n".as_ptr().cast_mut()
        }),
        (*t).file,
    );
    (*t).row += 1;
}

unsafe fn cell(t: *mut TableWriter, s: *mut i8, number0: bool, money: bool, formula: *mut i8) {
    let f: *mut c_void = (*t).file;
    if (*t).column >= (*t).count {
        (*t).failed = true;
        return;
    }
    if (*t).excel {
        if (*t).column == 0 {
            fputs(c"<Row>".as_ptr().cast_mut(), f);
        }
        fputs(c"<Cell".as_ptr().cast_mut(), f);
        if (*t).row == 0 {
            fputs(c" ss:StyleID=\"Head\"".as_ptr().cast_mut(), f);
        } else if money {
            fputs(c" ss:StyleID=\"Money\"".as_ptr().cast_mut(), f);
        } else if number0 {
            fputs(c" ss:StyleID=\"Qty\"".as_ptr().cast_mut(), f);
        }
        if !formula.is_null() && (*formula as i32) != 0 {
            fputs(c" ss:Formula=\"".as_ptr().cast_mut(), f);
            escaped(f, formula);
            fputc(34, f);
        }
        fprintf(
            f,
            c"><Data ss:Type=\"%s\">".as_ptr().cast_mut(),
            if (number0 as i32) != 0 {
                c"Number".as_ptr().cast_mut()
            } else {
                c"String".as_ptr().cast_mut()
            },
        );
        escaped(f, s);
        fputs(c"</Data></Cell>".as_ptr().cast_mut(), f);
    } else if (*t).html {
        if (*t).column == 0 {
            fputs(c"<tr>".as_ptr().cast_mut(), f);
        }
        fputs(
            (if (*t).row == 0 {
                c"<th>".as_ptr().cast_mut()
            } else {
                (if (number0 as i32) != 0 {
                    c"<td class=\"number\">".as_ptr().cast_mut()
                } else {
                    c"<td>".as_ptr().cast_mut()
                })
            }),
            f,
        );
        if money {
            fputc(36, f);
        }
        escaped(f, s);
        fputs(
            if (*t).row != 0 {
                c"</td>".as_ptr().cast_mut()
            } else {
                c"</th>".as_ptr().cast_mut()
            },
            f,
        );
    } else {
        if (*t).column != 0 {
            fputc(if ((*t).tab as i32) != 0 { 9 } else { 44 }, f);
        }
        if number0 {
            fputs(s, f);
        } else {
            csv_cell(f, s);
        }
    }
    (*t).column += 1;
}

#[no_mangle]
pub unsafe extern "C" fn table_number(
    t: *mut TableWriter,
    mut value: f64,
    money: bool,
    formula: *mut i8,
) {
    let mut buf: [i8; 96] = [0; 96];
    if !(fpclassify(2, 1, -1i32, -2i32, 0, value as f64) <= 0) {
        (*t).failed = true;
        value = 0.0f64;
    }
    snprintf(
        &raw mut buf as *mut i8,
        size_of::<[i8; 96]>(),
        if ((*t).excel as i32) != 0 {
            c"%.15g".as_ptr().cast_mut()
        } else {
            (if (money as i32) != 0 {
                c"%.2f".as_ptr().cast_mut()
            } else {
                c"%.10g".as_ptr().cast_mut()
            })
        },
        value,
    );
    cell(t, &raw mut buf as *mut i8, true, money, formula);
}

#[no_mangle]
pub unsafe extern "C" fn table_text(t: *mut TableWriter, s: *mut i8) {
    cell(
        t,
        if !s.is_null() {
            s
        } else {
            c"".as_ptr().cast_mut()
        },
        false,
        false,
        null_mut::<i8>(),
    );
}

#[no_mangle]
pub unsafe extern "C" fn table_end_row(t: *mut TableWriter) {
    while (*t).column < (*t).count {
        table_text(t, c"".as_ptr().cast_mut());
    }
    fputs(
        (if ((*t).excel as i32) != 0 {
            c"</Row>\r\n".as_ptr().cast_mut()
        } else {
            (if ((*t).html as i32) != 0 {
                c"</tr>\r\n".as_ptr().cast_mut()
            } else {
                c"\r\n".as_ptr().cast_mut()
            })
        }),
        (*t).file,
    );
    if (*t).row == 0 && ((*t).html as i32) != 0 {
        fputs(c"</thead><tbody>\r\n".as_ptr().cast_mut(), (*t).file);
    }
    (*t).column = 0;
    (*t).row += 1;
}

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
    (*t) = TableWriter {
        file: f,
        count: n,
        excel: strcmp(format, c"xls".as_ptr().cast_mut()) == 0,
        html: strcmp(format, c"html".as_ptr().cast_mut()) == 0,
        tab: strcmp(format, c"txt".as_ptr().cast_mut()) == 0,
        ..Default::default()
    };
    if (*t).excel {
        fputs(c"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n<?mso-application progid=\"Excel.Sheet\"?><Workbook xmlns=\"urn:schemas-microsoft-com:office:spreadsheet\" xmlns:ss=\"urn:schemas-microsoft-com:office:spreadsheet\"><DocumentProperties xmlns=\"urn:schemas-microsoft-com:office:office\"><Title>".as_ptr().cast_mut(), f);
        escaped(f, title);
        let mut now: _SYSTEMTIME = _SYSTEMTIME::default();
        GetSystemTime(&raw mut now);
        fprintf(f, c"</Title><Created>%04u-%02u-%02uT%02u:%02u:%02uZ</Created></DocumentProperties><Styles>".as_ptr().cast_mut(),   now .wYear as i32 ,   now .wMonth as i32 ,   now .wDay as i32 ,   now .wHour as i32 ,   now .wMinute as i32 ,   now .wSecond as i32 );
        fputs(c"<Style ss:ID=\"Default\" ss:Name=\"Normal\"><Font ss:FontName=\"Calibri\" ss:Size=\"11\"/></Style><Style ss:ID=\"Group\"><Font ss:Bold=\"1\"/><Interior ss:Pattern=\"Solid\" ss:Color=\"#EFEDE6\"/></Style><Style ss:ID=\"Head\"><Font ss:Bold=\"1\" ss:Color=\"#FFFFFF\"/><Interior ss:Pattern=\"Solid\" ss:Color=\"#3B3A36\"/></Style><Style ss:ID=\"Qty\"><NumberFormat ss:Format=\"#,##0.###\"/></Style><Style ss:ID=\"Money\"><NumberFormat ss:Format=\"$#,##0.00\"/></Style></Styles><Worksheet ss:Name=\"".as_ptr().cast_mut(), f);
        sheet_title(f, title);
        fputs(c"\"><Table>".as_ptr().cast_mut(), f);
        {
            let mut k: i32 = 0;
            while k < n {
                fprintf(
                    f,
                    c"<Column ss:Width=\"%d\"/>".as_ptr().cast_mut(),
                    if !widths.is_null() {
                        (((*widths.offset(k as isize)) * 3) / 4)
                    } else {
                        108
                    },
                );
                k += 1;
            }
        }
    } else if (*t).html {
        fputs(
            c"<!doctype html><html lang=\"en\"><meta charset=\"utf-8\"><title>"
                .as_ptr()
                .cast_mut(),
            f,
        );
        escaped(f, title);
        fputs(c"</title><style>body{font:14px 'Segoe UI',sans-serif;color:#302f2b;margin:24px}table{border-collapse:collapse;width:100%}th,td{padding:5px 8px;border:1px solid #ccc;text-align:left}th{background:#efede6}td.number{text-align:right;white-space:nowrap}tr{break-inside:avoid}@media print{body{margin:0;font-size:9pt}}</style><h1>".as_ptr().cast_mut(), f);
        escaped(f, title);
        fputs(c"</h1><table><thead>".as_ptr().cast_mut(), f);
    } else {
        fputs(c"\xef\xbb\xbf".as_ptr().cast_mut(), f);
    }
    {
        let mut i: i32 = 0;
        while i < n {
            table_text(t, *labels.offset(i as isize));
            i += 1;
        }
    }
    table_end_row(t);
}

#[no_mangle]
pub unsafe extern "C" fn end_table(t: *mut TableWriter, note: *mut i8) -> bool {
    if (*t).column != 0 {
        table_end_row(t);
    }
    if (*t).excel {
        if !note.is_null() && (*note as i32) != 0 && (*t).count > 0 {
            fprintf(
                (*t).file,
                c"<Row><Cell ss:MergeAcross=\"%d\"><Data ss:Type=\"String\">"
                    .as_ptr()
                    .cast_mut(),
                (*t).count - 1,
            );
            escaped((*t).file, note);
            fputs(c"</Data></Cell></Row>".as_ptr().cast_mut(), (*t).file);
        }
        fputs(
            c"</Table></Worksheet></Workbook>\r\n".as_ptr().cast_mut(),
            (*t).file,
        );
    } else if (*t).html {
        fputs(c"</tbody></table><p>".as_ptr().cast_mut(), (*t).file);
        escaped(
            (*t).file,
            if !note.is_null() {
                note
            } else {
                c"".as_ptr().cast_mut()
            },
        );
        fputs(c"</p></html>\r\n".as_ptr().cast_mut(), (*t).file);
    }
    return (*t).count > 0 && !(*t).failed && ferror((*t).file) == 0;
}

struct ReportFont(std::ptr::NonNull<c_void>);
impl ReportFont {
    fn new(height: i32, bold: bool) -> Option<Self> {
        // SAFETY: the face name is static and all arguments are scalar.
        std::ptr::NonNull::new(unsafe {
            CreateFontW(
                height,
                0,
                0,
                0,
                if bold { 700 } else { 400 },
                0,
                0,
                0,
                1,
                0,
                0,
                0,
                0,
                wide_ptr!("Segoe UI"),
            )
        })
        .map(Self)
    }
}
impl Drop for ReportFont {
    fn drop(&mut self) {
        // SAFETY: page selection is scoped to the saved printer DC.
        unsafe {
            DeleteObject(self.0.as_ptr());
        }
    }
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
    prepared: Option<(ReportLayout, ReportFont, ReportFont)>,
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
        let Some(regular) = ReportFont::new(layout.height, false) else {
            return -1;
        };
        let Some(bold) = ReportFont::new(layout.height, true) else {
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
            SelectObject(dc, bold.0.as_ptr());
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
                SelectObject(dc, font.0.as_ptr());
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
