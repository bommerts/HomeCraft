#include "desktop.h"

/* Shared by schedules and material lists. Stream to the staged save file.
   Only formulas assembled by the program are ever written as formulas. */
static void escaped(FILE *file, const char *s) {
    for (; *s; s++) {
        if (*s == '&')
            fputs("&amp;", file);
        else if (*s == '<')
            fputs("&lt;", file);
        else if (*s == '>')
            fputs("&gt;", file);
        else if (*s == '"')
            fputs("&quot;", file);
        else if (*s == '\'')
            fputs("&#39;", file);
        else if ((unsigned char)*s > 31 || *s == '\n' || *s == '\r' || *s == '\t')
            fputc(*s, file);
    }
}
static void sheet_title(FILE *file, const char *title) {
    char name[128];
    int n = 0, chars = 0;
    bool space = false;
    const unsigned char *s = (const unsigned char *)title;
    while (*s && chars < 31) {
        if (*s <= 32 || strchr("[]:*?/\\'", *s)) {
            space = n > 0;
            s++;
            continue;
        }
        int bytes = *s < 0x80 ? 1 : *s < 0xe0 ? 2 : *s < 0xf0 ? 3 : 4;
        int used = bytes == 4 ? 2 : 1;
        if (chars + (int)space + used > 31)
            break;
        int k = 1;
        while (k < bytes && (s[k] & 0xc0) == 0x80)
            k++;
        if (k < bytes) {
            s++;
            continue;
        }
        if (space) {
            name[n++] = ' ';
            chars++;
            space = false;
        }
        memcpy(name + n, s, (size_t)bytes);
        n += bytes;
        s += bytes;
        chars += used;
    }
    name[n] = 0;
    escaped(file, n ? name : "Sheet1");
}
void table_heading(TableWriter *t, const char *title) {
    if (t->column || (!t->html && !t->excel))
        return;
    if (t->excel)
        fprintf(t->file, "<Row><Cell ss:StyleID=\"Group\" ss:MergeAcross=\"%d\"><Data ss:Type=\"String\">",
                t->count - 1);
    else
        fprintf(t->file, "<tr><th colspan=\"%d\">", t->count);
    escaped(t->file, title);
    fputs(t->excel ? "</Data></Cell></Row>\r\n" : "</th></tr>\r\n", t->file);
    t->row++;
}
static void cell(TableWriter *t, const char *s, bool number0, bool money, const char *formula) {
    FILE *f = t->file;
    if (t->column >= t->count) {
        t->failed = true;
        return;
    }
    if (t->excel) {
        if (!t->column)
            fputs("<Row>", f);
        fputs("<Cell", f);
        if (!t->row)
            fputs(" ss:StyleID=\"Head\"", f);
        else if (money)
            fputs(" ss:StyleID=\"Money\"", f);
        else if (number0)
            fputs(" ss:StyleID=\"Qty\"", f);
        if (formula && *formula) {
            fputs(" ss:Formula=\"", f);
            escaped(f, formula);
            fputc('"', f);
        }
        fprintf(f, "><Data ss:Type=\"%s\">", number0 ? "Number" : "String");
        escaped(f, s);
        fputs("</Data></Cell>", f);
    } else if (t->html) {
        if (!t->column)
            fputs("<tr>", f);
        fputs(!t->row ? "<th>" : number0 ? "<td class=\"number\">" : "<td>", f);
        if (money)
            fputc('$', f);
        escaped(f, s);
        fputs(t->row ? "</td>" : "</th>", f);
    } else {
        if (t->column)
            fputc(t->tab ? '\t' : ',', f);
        if (number0)
            fputs(s, f);
        else
            csv_cell(f, s);
    }
    t->column++;
}
void table_number(TableWriter *t, double value, bool money, const char *formula) {
    char buf[96];
    if (!isfinite(value)) {
        t->failed = true;
        value = 0;
    }
    snprintf(buf, sizeof buf, t->excel ? "%.15g" : money ? "%.2f" : "%.10g", value);
    cell(t, buf, true, money, formula);
}
void table_text(TableWriter *t, const char *s) {
    cell(t, s ? s : "", false, false, NULL);
}
void table_end_row(TableWriter *t) {
    while (t->column < t->count)
        table_text(t, "");
    fputs(t->excel ? "</Row>\r\n" : t->html ? "</tr>\r\n" : "\r\n", t->file);
    if (!t->row && t->html)
        fputs("</thead><tbody>\r\n", t->file);
    t->column = 0;
    t->row++;
}
void start_table(TableWriter *t, FILE *f, const char *format, const char *title, int n, const char **labels,
                 int *widths) {
    *t = (TableWriter){.file = f,
                       .count = n,
                       .excel = SAME(format, "xls"),
                       .html = SAME(format, "html"),
                       .tab = SAME(format, "txt")};
    if (t->excel) {
        fputs("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n<?mso-application progid=\"Excel.Sheet\"?>"
              "<Workbook xmlns=\"urn:schemas-microsoft-com:office:spreadsheet\" "
              "xmlns:ss=\"urn:schemas-microsoft-com:office:spreadsheet\">"
              "<DocumentProperties xmlns=\"urn:schemas-microsoft-com:office:office\"><Title>",
              f);
        escaped(f, title);
        SYSTEMTIME now;
        GetSystemTime(&now);
        fprintf(f, "</Title><Created>%04u-%02u-%02uT%02u:%02u:%02uZ</Created></DocumentProperties><Styles>",
                now.wYear, now.wMonth, now.wDay, now.wHour, now.wMinute, now.wSecond);
        fputs(
            "<Style ss:ID=\"Default\" ss:Name=\"Normal\"><Font ss:FontName=\"Calibri\" ss:Size=\"11\"/></Style>"
            "<Style ss:ID=\"Group\"><Font ss:Bold=\"1\"/><Interior ss:Pattern=\"Solid\" "
            "ss:Color=\"#EFEDE6\"/></Style>"
            "<Style ss:ID=\"Head\"><Font ss:Bold=\"1\" ss:Color=\"#FFFFFF\"/><Interior ss:Pattern=\"Solid\" "
            "ss:Color=\"#3B3A36\"/></Style>"
            "<Style ss:ID=\"Qty\"><NumberFormat ss:Format=\"#,##0.###\"/></Style>"
            "<Style ss:ID=\"Money\"><NumberFormat ss:Format=\"$#,##0.00\"/></Style></Styles>"
            "<Worksheet ss:Name=\"",
            f);
        sheet_title(f, title);
        fputs("\"><Table>", f);
        for (int k = 0; k < n; k++)
            fprintf(f, "<Column ss:Width=\"%d\"/>", widths ? widths[k] * 3 / 4 : 108);
    } else if (t->html) {
        fputs("<!doctype html><html lang=\"en\"><meta charset=\"utf-8\"><title>", f);
        escaped(f, title);
        fputs("</title><style>body{font:14px 'Segoe UI',sans-serif;color:#302f2b;margin:24px}"
              "table{border-collapse:collapse;width:100%}th,td{padding:5px 8px;border:1px solid "
              "#ccc;text-align:left}"
              "th{background:#efede6}td.number{text-align:right;white-space:nowrap}tr{break-inside:avoid}"
              "@media print{body{margin:0;font-size:9pt}}</style><h1>",
              f);
        escaped(f, title);
        fputs("</h1><table><thead>", f);
    } else
        fputs("\xef\xbb\xbf", f);
    for (int i = 0; i < n; i++)
        table_text(t, labels[i]);
    table_end_row(t);
}
bool end_table(TableWriter *t, const char *note) {
    if (t->column)
        table_end_row(t);
    if (t->excel) {
        if (note && *note && t->count > 0) {
            fprintf(t->file, "<Row><Cell ss:MergeAcross=\"%d\"><Data ss:Type=\"String\">", t->count - 1);
            escaped(t->file, note);
            fputs("</Data></Cell></Row>", t->file);
        }
        fputs("</Table></Worksheet></Workbook>\r\n", t->file);
    } else if (t->html) {
        fputs("</tbody></table><p>", t->file);
        escaped(t->file, note ? note : "");
        fputs("</p></html>\r\n", t->file);
    }
    return t->count > 0 && !t->failed && !ferror(t->file);
}

static void print_cell(HDC dc, int x, int y, int width, int height, const char *s) {
    wchar_t cell0[4096];
    wide_label(cell0, COUNT(cell0), s);
    RECT r = {x, y, x + width, y + height};
    Rectangle(dc, r.left, r.top, r.right, r.bottom);
    InflateRect(&r, -height / 5, -height / 8);
    DrawTextW(dc, cell0, -1, &r, DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX);
}
typedef struct {
    const wchar_t *title;
    Json *headers, *lines;
    HFONT regular, bold;
    int width, margin, step, rows, columns, vertical;
} ReportPrint;

static int report_pages(const PrintArea *a, void *data) {
    ReportPrint *r = data;
    if (a->dpi_x <= 0 || a->dpi_y <= 0 || a->height <= 0 || a->width <= 0)
        return -1;
    int horizontal = MulDiv(17, a->dpi_x, 72);
    r->step = MulDiv(17, a->dpi_y, 72);
    if (horizontal < 1 || r->step < 1)
        return -1;
    r->margin = horizontal / 2;
    r->width = a->width - horizontal;
    r->rows = a->height / r->step - 5;
    if (r->rows < 1 || r->width < 4. * horizontal)
        return -1;
    int height = -MulDiv(9, a->dpi_y, 72);
    r->regular = CreateFontW(height, 0, 0, 0, FW_NORMAL, 0, 0, 0, DEFAULT_CHARSET, 0, 0, 0, 0, L"Segoe UI");
    r->bold = CreateFontW(height, 0, 0, 0, FW_BOLD, 0, 0, 0, DEFAULT_CHARSET, 0, 0, 0, 0, L"Segoe UI");
    if (!r->regular || !r->bold)
        return -1;
    // Tile wide tables. The first column and the headings follow each tile.
    int n = count(r->headers);
    r->columns = (int)clamp(floor(r->width / (horizontal * 5.)), 2, 128);
    if (r->columns > n)
        r->columns = n;
    int tiles = n == 1 ? 1 : 1 + (n - 2) / (r->columns - 1);
    r->vertical = count(r->lines) ? 1 + (count(r->lines) - 1) / r->rows : 1;
    if (r->vertical > INT_MAX / tiles)
        return -1;
    return tiles * r->vertical;
}
static bool report_page(HDC dc, int page, void *data) {
    ReportPrint *r = data;
    int start = (page % r->vertical) * r->rows, first = 1 + (page / r->vertical) * (r->columns - 1);
    int cols = (int)fmin(r->columns, 1 + count(r->headers) - first);
    if (cols < 1)
        return false;
    int saved = SaveDC(dc);
    if (!saved)
        return false;
    wchar_t title[512];
    swprintf(title, COUNT(title), L"%.380ls     Page %d", r->title, page + 1);
    SelectObject(dc, r->bold);
    SelectObject(dc, GetStockObject(NULL_BRUSH));
    SetBkMode(dc, TRANSPARENT);
    bool ok = TextOutW(dc, r->margin, r->step / 2, title, (int)wcslen(title)) != 0;
    for (int j = -1; ok && j < r->rows && (j < 0 || start + j < count(r->lines)); j++) {
        Json *line = j < 0 ? r->headers : at(r->lines, start + j);
        SelectObject(dc, j < 0 ? r->bold : r->regular);
        for (int k = 0; k < cols; k++) {
            int col = k ? first + k - 1 : 0;
            int left = MulDiv(k, r->width, cols), right = MulDiv(k + 1, r->width, cols);
            print_cell(dc, r->margin + left, (3 + j) * r->step, right - left, r->step, str(at(line, col)));
        }
    }
    return RestoreDC(dc, saved) != 0 && ok;
}
bool print_table(HWND owner, const wchar_t *name, Json *headers, Json *lines) {
    if (!name || !count(headers) || count(headers) > 128)
        return false;
    ReportPrint r = {.title = name, .headers = headers, .lines = lines};
    bool ok = native_print(owner, name, report_pages, report_page, &r);
    if (r.regular)
        DeleteObject(r.regular);
    if (r.bold)
        DeleteObject(r.bold);
    return ok;
}
