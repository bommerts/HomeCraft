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
            (*(&raw mut name as *mut i8).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = 32 as i8;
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
    (*(&raw mut name as *mut i8).offset(n as isize)) = 0 as i8;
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
        ..zeroed()
    };
    if (*t).excel {
        fputs(c"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n<?mso-application progid=\"Excel.Sheet\"?><Workbook xmlns=\"urn:schemas-microsoft-com:office:spreadsheet\" xmlns:ss=\"urn:schemas-microsoft-com:office:spreadsheet\"><DocumentProperties xmlns=\"urn:schemas-microsoft-com:office:office\"><Title>".as_ptr().cast_mut(), f);
        escaped(f, title);
        let mut now: _SYSTEMTIME = zeroed::<_SYSTEMTIME>();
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

unsafe fn print_cell(dc: *mut c_void, x: i32, y: i32, width: i32, height: i32, s: *mut i8) {
    let mut cell0: [u16; 4096] = [0; 4096];
    wide_label(
        &raw mut cell0 as *mut u16,
        ((size_of::<[u16; 4096]>() / size_of::<u16>()) as i32),
        s,
    );
    let mut r: tagRECT = tagRECT {
        left: x,
        top: y,
        right: x + width,
        bottom: y + height,
    };
    Rectangle(dc, r.left, r.top, r.right, r.bottom);
    InflateRect(&raw mut r, (-height) / 5, (-height) / 8);
    DrawTextW(
        dc,
        &raw mut cell0 as *mut u16,
        -1i32,
        &raw mut r,
        (((32 | 4) | 32768) | 2048) as u32,
    );
}

#[repr(C)]
#[derive(Copy, Clone)]
struct ReportPrint {
    pub title: *mut u16,
    pub headers: *mut Json,
    pub lines: *mut Json,
    pub regular: *mut c_void,
    pub bold: *mut c_void,
    pub width: i32,
    pub margin: i32,
    pub step: i32,
    pub rows: i32,
    pub columns: i32,
    pub vertical: i32,
}
unsafe extern "C" fn report_pages(a: *mut PrintArea, data: *mut c_void) -> i32 {
    let r: *mut ReportPrint = data as *mut ReportPrint;
    if (*a).dpi_x <= 0 || (*a).dpi_y <= 0 || (*a).height <= 0 || (*a).width <= 0 {
        return -1i32;
    }
    let horizontal: i32 = MulDiv(17, (*a).dpi_x, 72);
    (*r).step = MulDiv(17, (*a).dpi_y, 72);
    if horizontal < 1 || (*r).step < 1 {
        return -1i32;
    }
    (*r).margin = horizontal / 2;
    (*r).width = (*a).width - horizontal;
    (*r).rows = (*a).height / (*r).step - 5;
    if ((*r).rows < 1 || ((*r).width as f64) < 4.0f64 * (horizontal as f64)) {
        return -1i32;
    }
    let height: i32 = -MulDiv(9, (*a).dpi_y, 72);
    (*r).regular = CreateFontW(
        height,
        0,
        0,
        0,
        400,
        0u32,
        0u32,
        0u32,
        1u32,
        0u32,
        0u32,
        0u32,
        0u32,
        wide_ptr!("Segoe UI"),
    );
    (*r).bold = CreateFontW(
        height,
        0,
        0,
        0,
        700,
        0u32,
        0u32,
        0u32,
        1u32,
        0u32,
        0u32,
        0u32,
        0u32,
        wide_ptr!("Segoe UI"),
    );
    if (*r).regular.is_null() || (*r).bold.is_null() {
        return -1i32;
    }
    let n: i32 = count((*r).headers);
    (*r).columns = clamp(
        floor(((*r).width as f64) / ((horizontal as f64) * 5.0f64)),
        2.0f64,
        128.0f64,
    ) as i32;
    if (*r).columns > n {
        (*r).columns = n;
    }
    let tiles: i32 = if n == 1 {
        1
    } else {
        (1 + (n - 2) / ((*r).columns - 1))
    };
    (*r).vertical = if count((*r).lines) != 0 {
        (1 + (count((*r).lines) - 1) / (*r).rows)
    } else {
        1
    };
    if (*r).vertical > 2147483647 / tiles {
        return -1i32;
    }
    return tiles * (*r).vertical;
}

unsafe extern "C" fn report_page(dc: *mut c_void, page: i32, data: *mut c_void) -> bool {
    let r: *mut ReportPrint = data as *mut ReportPrint;
    let start: i32 = (page % (*r).vertical) * (*r).rows;
    let first: i32 = 1 + (page / (*r).vertical) * ((*r).columns - 1);
    let cols: i32 = fmin(
        (*r).columns as f64,
        ((1 + count((*r).headers)) - first) as f64,
    ) as i32;
    if cols < 1 {
        return false;
    }
    let saved: i32 = SaveDC(dc);
    if saved == 0 {
        return false;
    }
    let mut title: [u16; 512] = [0; 512];
    swprintf(
        &raw mut title as *mut u16,
        (((size_of::<[u16; 512]>() / size_of::<u16>()) as i32) as usize),
        wide_ptr!("%.380ls     Page %d"),
        (*r).title,
        page + 1,
    );
    SelectObject(dc, (*r).bold);
    SelectObject(dc, GetStockObject(5));
    SetBkMode(dc, 1);
    let ok: bool = TextOutW(
        dc,
        (*r).margin,
        (*r).step / 2,
        &raw mut title as *mut u16,
        wcslen(&raw mut title as *mut u16) as i32,
    ) != 0;
    {
        let mut j: i32 = -1i32;
        while ((ok as i32) != 0 && j < (*r).rows && (j < 0 || start + j < count((*r).lines))) {
            {
                let line: *mut Json = if j < 0 {
                    (*r).headers
                } else {
                    at((*r).lines, start + j)
                };
                SelectObject(dc, if j < 0 { (*r).bold } else { (*r).regular });
                {
                    let mut k: i32 = 0;
                    while k < cols {
                        {
                            let col: i32 = if k != 0 { ((first + k) - 1) } else { 0 };
                            let left: i32 = MulDiv(k, (*r).width, cols);
                            let right: i32 = MulDiv(k + 1, (*r).width, cols);
                            print_cell(
                                dc,
                                (*r).margin + left,
                                (3 + j) * (*r).step,
                                right - left,
                                (*r).step,
                                str(at(line, col)),
                            );
                        }
                        k += 1;
                    }
                }
            }
            j += 1;
        }
    }
    return RestoreDC(dc, saved) != 0 && (ok as i32) != 0;
}

#[no_mangle]
pub unsafe extern "C" fn print_table(
    owner: *mut c_void,
    name: *mut u16,
    headers: *mut Json,
    lines: *mut Json,
) -> bool {
    if name.is_null() || count(headers) == 0 || count(headers) > 128 {
        return false;
    }
    let mut r: ReportPrint = ReportPrint {
        title: name,
        headers: headers,
        lines: lines,
        ..zeroed()
    };
    let ok: bool = native_print(
        owner,
        name,
        report_pages as *mut c_void,
        report_page as *mut c_void,
        &raw mut r as *mut c_void,
    );
    if !r.regular.is_null() {
        DeleteObject(r.regular);
    }
    if !r.bold.is_null() {
        DeleteObject(r.bold);
    }
    return ok;
}
