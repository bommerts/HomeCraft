#include "layout.h"
#include <time.h>

#define DPI SHEET_DPI
static int dots(double x) {
    return (int)clamp(round(x * DPI), -100000, 100000);
}
static RECT box(double x, double y, double w, double h) {
    return (RECT){dots(x), dots(y), dots(x + w), dots(y + h)};
}
static RECT item_box(Json *o) {
    if (is(o, "kind", "schedule")) {
        V size = schedule_dimensions(schedule_content(plan(), o), o, true);
        return box(num(o, "x"), num(o, "y"), size.x, size.y);
    }
    return box(num(o, "x"), num(o, "y"), num(o, "w"), num(o, "h"));
}
static void styled_label(HDC dc, RECT r, const char *s, double pts, bool bold, int align, Json *style) {
    if (!*s)
        return;
    wchar_t w[4096];
    wide_label(w, COUNT(w), s);
    HFONT font =
        CreateFontW(-dots(clamp(pts, 3, 144) / 72), 0, 0, 0, bold ? FW_BOLD : FW_NORMAL, flag(style, "italic"),
                    flag(style, "underline"), 0, DEFAULT_CHARSET, 0, 0, ANTIALIASED_QUALITY, 0, L"Segoe UI");
    HGDIOBJ old = SelectObject(dc, font);
    UINT old_align = SetTextAlign(dc, TA_TOP | TA_LEFT);
    DrawTextW(dc, w, -1, &r, DT_NOPREFIX | DT_WORDBREAK | align);
    SetTextAlign(dc, old_align);
    SelectObject(dc, old);
    DeleteObject(font);
}
static void label(HDC dc, RECT r, const char *s, double pts, bool bold, int align) {
    styled_label(dc, r, s, pts, bold, align, NULL);
}
static void border(HDC dc, RECT r) {
    Rectangle(dc, r.left, r.top, r.right, r.bottom);
}
static void line(HDC dc, int x, int y, int u, int z) {
    MoveToEx(dc, x, y, NULL);
    LineTo(dc, u, z);
}
static void scale_label(Json *o, char out[48]) {
    int k = scale_index(o);
    snprintf(out, 48, "%s%s", scales[k].name, k < 9 ? "\" = 1'-0\"" : "");
}
void page_macros(char out[4096], const char *s, Json *layout, Json *sheet) {
    Json *tb = get(layout, "titleBlock"), *sheets = get(layout, "sheets"), *items = get(sheet, "items");
    char page[20] = "1", pages[20], date[32], scale[48] = "";
    SYSTEMTIME t;
    GetLocalTime(&t);
    snprintf(date, sizeof date, "%04u-%02u-%02u", t.wYear, t.wMonth, t.wDay);
    EACH (sheets, i)
        if (at(sheets, i) == sheet)
            snprintf(page, sizeof page, "%d", i + 1);
    snprintf(pages, sizeof pages, "%d", count(sheets));
    EACH (items, i) {
        Json *a = at(items, i);
        if (!is(a, "kind", "plan") && !is(a, "kind", "elevation"))
            continue;
        char sc[48];
        scale_label(a, sc);
        if (*scale && !SAME(sc, scale)) {
            strcpy(scale, "AS NOTED");
            break;
        }
        strcpy(scale, sc);
    }
    const char *names[] = {"page",     "numpages", "sheet_name", "sheet_number", "scale",
                           "today",    "date",     "project",    "address",      "client",
                           "designer", "company",  "phone",      "revision",     "notes"};
    const char *values[] = {page,
                            pages,
                            text(sheet, "name"),
                            text(sheet, "number"),
                            scale,
                            date,
                            *text(tb, "date") ? text(tb, "date") : date};
    size_t n = 0;
    while (*s && n < 4095) {
        const char *end = *s == '%' ? strchr(s + 1, '%') : NULL, *substitution = NULL;
        if (end)
            for (int i = 0; i < COUNT(names); i++) {
                size_t len = (size_t)(end - s - 1);
                if (len == strlen(names[i]) && !_strnicmp(names[i], s + 1, len)) {
                    substitution = i < COUNT(values) ? values[i] : text(tb, names[i]);
                    break;
                }
            }
        if (substitution) {
            while (*substitution && n < 4095)
                out[n++] = *substitution++;
            s = end + 1;
        } else
            out[n++] = *s++;
    }
    out[n] = 0;
}

/* Rounded GDI character widths can overflow a column at small scales.
   Fit the whole string, including the final digit of a measurement. */
void paper_line(HDC dc, RECT r, const wchar_t *w, int n, int align) {
    if (n <= 0 || r.left >= r.right || r.top >= r.bottom)
        return;
    int dx[4096];
    SIZE extent;
    if (n <= COUNT(dx) && GetTextExtentExPointW(dc, w, n, INT_MAX, NULL, dx, &extent) &&
        extent.cx > r.right - r.left) {
        int last = 0;
        for (int i = 0; i < n; i++) {
            int next = (int)round((double)dx[i] * (r.right - r.left) / extent.cx);
            dx[i] = next - last;
            last = next;
        }
        ExtTextOutW(dc, r.left, (r.top + r.bottom - extent.cy) / 2, ETO_CLIPPED, &r, w, n, dx);
    } else
        DrawTextW(dc, w, n, &r, DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | align);
}

typedef struct {
    HDC dc;
    double x, y, w, size;
    int lines, align;
    bool bold;
    int limit;
} SheetText;
static void write_line(SheetText *t, const wchar_t *w, int n) {
    if (t->limit && t->lines >= t->limit)
        return;
    if (t->dc && n > 0)
        paper_line(t->dc, box(t->x, t->y + t->lines * t->size * 1.25, t->w, t->size * 1.25), w, n, t->align);
    t->lines++;
}
/* Measure the same paragraphs for drawing, selection and placement. A long
   word breaks between code points. Explicit empty lines still use height. */
static void wrap_paragraph(SheetText *t, const wchar_t *start, const wchar_t *end) {
    double available = t->w * 1000 / t->size;
    int space = paper_advance(' ', t->bold), width = 0, used = 0;
    wchar_t line0[4096];
    const wchar_t *p = start;
    while (p < end) {
        if (t->limit && t->lines >= t->limit)
            return;
        while (p < end && *p == ' ')
            p++;
        if (p == end)
            break;
        const wchar_t *word = p;
        int advance0 = 0;
        while (p < end && *p != ' ') {
            advance0 += paper_advance(*p, t->bold);
            if (IS_HIGH_SURROGATE(*p) && p + 1 < end && IS_LOW_SURROGATE(p[1]))
                p++;
            p++;
        }
        if (used && width + space + advance0 > available + 1e-7) {
            write_line(t, line0, used);
            used = 0;
            width = 0;
        }
        if (used) {
            line0[used++] = ' ';
            width += space;
        }
        while (word < p) {
            int advance1 = paper_advance(*word, t->bold);
            if (used && width + advance1 > available + 1e-7) {
                write_line(t, line0, used);
                used = 0;
                width = 0;
            }
            width += advance1;
            line0[used++] = *word;
            if (IS_HIGH_SURROGATE(*word) && word + 1 < p && IS_LOW_SURROGATE(word[1]))
                line0[used++] = *++word;
            word++;
        }
    }
    write_line(t, line0, used);
}
static void wrap_text(SheetText *t, const wchar_t *w) {
    const wchar_t *p = w;
    for (;;) {
        const wchar_t *end = p + wcscspn(p, L"\r\n");
        wrap_paragraph(t, p, end);
        if ((t->limit && t->lines >= t->limit) || !*end)
            break;
        p = end + 1;
        if (*end == '\r' && *p == '\n')
            p++;
    }
}
double sheet_text(HDC dc, Json *layout, Json *sheet, Json *o) {
    char expanded[4096];
    wchar_t w[4096];
    page_macros(expanded, text(o, "text"), layout, sheet);
    wide(w, COUNT(w), expanded);
    double size = clamp(number(o, "fontSize", 12), 2, 144) / 72,
           pad = flag(o, "border") ? fmax(.06, size * .5) : 0;
    SheetText t = {dc,
                   num(o, "x") + pad,
                   num(o, "y") + pad,
                   fmax(.1, num(o, "w") - 2 * pad),
                   size,
                   0,
                   is(o, "align", "right")    ? DT_RIGHT
                   : is(o, "align", "center") ? DT_CENTER
                                              : DT_LEFT,
                   flag(o, "bold")};
    HFONT font = NULL;
    HGDIOBJ old = NULL;
    UINT align = 0;
    if (dc) {
        font = CreateFontW(-dots(size), 0, 0, 0, t.bold ? FW_BOLD : FW_NORMAL, flag(o, "italic"),
                           flag(o, "underline"), 0, DEFAULT_CHARSET, 0, 0, ANTIALIASED_QUALITY, 0, L"Segoe UI");
        old = SelectObject(dc, font);
        align = SetTextAlign(dc, TA_TOP | TA_LEFT);
    }
    wrap_text(&t, w);
    double height = pad * 2 + (t.lines - 1) * size * 1.25 + size * 1.21;
    if (dc) {
        SetTextAlign(dc, align);
        SelectObject(dc, old);
        DeleteObject(font);
        if (flag(o, "border")) {
            HGDIOBJ brush = SelectObject(dc, GetStockObject(NULL_BRUSH));
            border(dc, box(num(o, "x"), num(o, "y"), num(o, "w"), height));
            SelectObject(dc, brush);
        }
    }
    return height;
}
typedef struct {
    double x, y, w, h, pad, scale;
} TitleCell;
enum TitleStyle { TITLE_BOLD = 1, TITLE_CENTER = 2, TITLE_MUTED = 4, TITLE_UPPER = 8 };
static double title_value(HDC dc, TitleCell cell, double top, const char *s, double pts, int flags, int lines) {
    if (!*s || lines < 1)
        return 0;
    wchar_t w[4096];
    wide_label(w, COUNT(w), s);
    if (flags & TITLE_UPPER)
        CharUpperBuffW(w, (DWORD)wcslen(w));
    double width = cell.w - 2 * cell.pad;
    double size = pts * cell.scale / 72;
    bool bold = (flags & TITLE_BOLD) != 0;
    if (width <= 0 || size <= 0)
        return 0;
    int remaining = (int)floor((cell.h - top + 1e-5) / (size * 1.25));
    if (remaining < 1)
        return 0;
    if (lines > remaining)
        lines = remaining;
    SheetText t = {dc,
                   cell.x + cell.pad,
                   cell.y + top,
                   width,
                   size,
                   0,
                   (flags & TITLE_CENTER) ? DT_CENTER : DT_LEFT,
                   bold,
                   lines};
    HFONT font = CreateFontW(-(int)fmax(1, dots(size)), 0, 0, 0, bold ? FW_BOLD : FW_NORMAL, 0, 0, 0,
                             DEFAULT_CHARSET, 0, 0, ANTIALIASED_QUALITY, 0, L"Segoe UI");
    HGDIOBJ prev = SelectObject(dc, font);
    COLORREF color0 = SetTextColor(dc, flags & TITLE_MUTED ? RGB(89, 88, 84) : RGB(0, 0, 0));
    if (lines == 1)
        write_line(&t, w, (int)wcslen(w));
    else
        wrap_text(&t, w);
    SetTextColor(dc, color0);
    SelectObject(dc, prev);
    DeleteObject(font);
    return t.lines * size * 1.25;
}
static double title_caption(HDC dc, TitleCell cell, const char *caption0) {
    double pts = 5.5 * fmax(cell.scale, .85) / cell.scale;
    return cell.pad +
           title_value(dc, cell, cell.pad, caption0, pts, TITLE_BOLD | TITLE_MUTED | TITLE_UPPER, 1) +
           .04 * cell.scale;
}
static void title_rule(HDC dc, double x, double y, double x2, double y2) {
    line(dc, dots(x), dots(y), dots(x2), dots(y2));
}
static void title_block(HDC dc, Json *layout, Json *s, PaperFrame b) {
    Json *d = get(layout, "defaults"), *tb = get(layout, "titleBlock");
    bool right = b.right > 0;
    int saved = SaveDC(dc);
    if (!saved)
        return;
    HPEN main_pen = CreatePen(PS_SOLID, dots((fmax(b.w, b.h) >= 22 ? .7 : .5) / 25.4), RGB(0, 0, 0));
    HPEN divider = CreatePen(PS_SOLID, dots(.5 / 25.4), RGB(0, 0, 0));
    SelectObject(dc, main_pen);
    SetTextAlign(dc, TA_LEFT | TA_TOP);
    if (option(d, "border", true))
        border(dc, box(b.m, b.m, b.w - 2 * b.m, b.h - 2 * b.m));
    if (right || b.bottom) {
        double x = right ? b.w - b.m - b.right : b.m, y = right ? b.m : b.h - b.m - b.bottom;
        double width = right ? b.right : b.w - 2 * b.m, height = right ? b.h - 2 * b.m : b.bottom;
        double k = right ? b.right / 3.25 : b.bottom / 1.2, pad = (right ? .12 : .08) * k + .02;
        double measures[] = {.20, .27, .18, .11, .15, .09};
        double sizes[] = {1.05 * k, 1.60 * k, height - 5.35 * k, .55 * k, .9 * k, 1.25 * k};
        if (right && sizes[2] < .25) {
            k = (height - .25) / 5.35;
            sizes[0] = 1.05 * k;
            sizes[1] = 1.60 * k;
            sizes[2] = .25;
            sizes[3] = .55 * k;
            sizes[4] = .9 * k;
            sizes[5] = 1.25 * k;
            pad = .12 * k + .02;
        }
        TitleCell cells[6];
        for (int i = 0; i < COUNT(cells); i++) {
            double w0 = right ? width : width * measures[i], h0 = right ? sizes[i] : height;
            cells[i] = (TitleCell){x, y, w0, h0, pad, k};
            SelectObject(dc, i == 0 || i == 5 ? divider : GetStockObject(BLACK_PEN));
            if (right) {
                if (!i)
                    title_rule(dc, x, y, x, y + height);
                else
                    title_rule(dc, x, y, x + width, y);
                y += h0;
            } else {
                if (!i)
                    title_rule(dc, x, y, x + width, y);
                else
                    title_rule(dc, x, y, x, y + h0);
                x += w0;
            }
        }
        SelectObject(dc, GetStockObject(BLACK_PEN));
        const char *designer = text(tb, "designer"), *company = text(tb, "company"),
                   *client = text(tb, "client");
        TitleCell c = cells[0];
        double top = title_caption(dc, c, "Designed by");
        top += title_value(dc, c, top, *company ? company : designer, right ? 11 : 10, TITLE_BOLD, 2);
        if (*company)
            top += title_value(dc, c, top, designer, right ? 7.5 : 7, 0, 1);
        title_value(dc, c, top, text(tb, "phone"), right ? 7.5 : 7, 0, 1);
        c = cells[1];
        top = title_caption(dc, c, "Project");
        top += title_value(dc, c, top, text(tb, "project"), right ? 13 : 12, TITLE_BOLD, right ? 2 : 1);
        top += title_value(dc, c, top, text(tb, "address"), right ? 8 : 7, 0, right ? 3 : 2);
        if (*client) {
            char buf[4096];
            format_utf8(buf, sizeof buf, "Client: %.4080s", client);
            title_value(dc, c, top, buf, right ? 8 : 7, 0, right ? 2 : 1);
        }
        c = cells[2];
        top = title_caption(dc, c, "Notes");
        title_value(dc, c, top, text(tb, "notes"), right ? 7 : 6.5, 0, 512);
        c = cells[3];
        if (right) {
            c.w *= .5;
            title_rule(dc, c.x + c.w, c.y, c.x + c.w, c.y + c.h);
        } else {
            c.h *= .5;
            title_rule(dc, c.x, c.y + c.h, c.x + c.w, c.y + c.h);
        }
        char buf[4096];
        page_macros(buf, "%date%", layout, s);
        for (int i = 0; i < 2; i++) {
            top = title_caption(dc, c, i ? "Revision" : "Date");
            title_value(dc, c, fmax(top, c.h - pad - .14 * k), i ? text(tb, "revision") : buf, right ? 8.5 : 8,
                        0, 1);
            if (right)
                c.x += c.w;
            else
                c.y += c.h;
        }
        c = cells[4];
        top = title_caption(dc, c, "Sheet title");
        title_value(dc, c, top, text(s, "name"), right ? 11.5 : 10, TITLE_BOLD | TITLE_UPPER, 2);
        page_macros(buf, "%scale%", layout, s);
        if (*buf) {
            char line0[128];
            format_utf8(line0, sizeof line0, "SCALE: %.115s", buf);
            title_value(dc, c, c.h - pad - .125 * k, line0, right ? 7.5 : 7, TITLE_MUTED, 1);
        }
        c = cells[5];
        top = title_caption(dc, c, "Sheet");
        title_value(dc, c, top, text(s, "number"), right ? 34 : 26, TITLE_BOLD | TITLE_CENTER, 1);
        page_macros(buf, "%page% OF %numpages%", layout, s);
        title_value(dc, c, c.h - pad - .14 * k, buf, right ? 8 : 7, TITLE_BOLD | TITLE_CENTER | TITLE_MUTED, 1);
    }
    RestoreDC(dc, saved);
    DeleteObject(main_pen);
    DeleteObject(divider);
}
/* Share the plan renderer. All viewport overrides are local to this draw, including the saved layer set. */
static bool viewport(HDC dc, Json *o, RECT r, Bounds *measure) {
    int level = -1;
    Json *levels = get(plan(), "levels");
    EACH (levels, i)
        if (is(o, "levelId", id(at(levels, i))))
            level = i;
    if (level < 0 || r.right <= r.left || r.bottom <= r.top)
        return false;
    int saved = 0;
    if (!measure) {
        saved = SaveDC(dc);
        if (!saved)
            return false;
        IntersectClipRect(dc, r.left, r.top, r.right, r.bottom);
        OffsetWindowOrgEx(dc, -r.left, -r.top, NULL);
    }
    PlanWindow state = begin_plan_output(level, o, v(num(o, "cx"), num(o, "cy")),
                                         measure ? DPI / 48.0 : DPI / scales[scale_index(o)].divisor,
                                         r.right - r.left, r.bottom - r.top);
    if (measure)
        *measure = measure_plan();
    else
        render_plan(dc);
    end_plan_output(state);
    if (measure)
        return true;
    RestoreDC(dc, saved);
    if (flag(o, "border"))
        border(dc, r);
    if (flag(o, "showTitle")) {
        char sc[48], title[1024];
        scale_label(o, sc);
        snprintf(title, sizeof title, "%s    %s", text(o, "title"), sc);
        label(dc, (RECT){r.left, r.bottom + 3, r.right, r.bottom + 40}, title, 12, true, DT_CENTER);
    }
    return true;
}
Bounds sheet_plan_extent(Json *o) {
    Bounds box = {0};
    viewport(NULL, o, (RECT){0, 0, 2048, 2048}, &box);
    Json *walls = get(plan(), "walls");
    for (int pass = 0; !box.valid && pass < 2; pass++)
        EACH (walls, i) {
            Json *w = at(walls, i);
            if (pass || is(w, "levelId", text(o, "levelId"))) {
                include(&box, pt(w, "a"));
                include(&box, pt(w, "b"));
            }
        }
    return box.valid ? box : (Bounds){v(0, 0), v(480, 360), true};
}
static COLORREF ink(Json *o, const char *key) {
    uint32_t c = color(text(o, key), 0x242424);
    return RGB(c >> 16, c >> 8, c);
}

static POINT dot_point(V a) {
    return (POINT){(LONG)clamp(round(a.x), -1000000, 1000000), (LONG)clamp(round(a.y), -1000000, 1000000)};
}
static void stroke_line(HDC dc, V a, V b) {
    POINT p = dot_point(a), q = dot_point(b);
    line(dc, p.x, p.y, q.x, q.y);
}
static void cloud(HDC dc, RECT r) {
    V corner[] = {{r.left, r.top}, {r.right, r.top}, {r.right, r.bottom}, {r.left, r.bottom}};
    double arc = clamp(fmin(r.right - r.left, r.bottom - r.top) * .25, .12 * DPI, .45 * DPI);
    for (int j = 0; j < 4; j++) {
        V a = corner[j], delta = sub(corner[(j + 1) % 4], a);
        int n = (int)clamp(round(length(delta) / arc), 1, 2048);
        V step = mul(delta, 1. / n), offset = mul(perp(step), -.55);
        for (int i = 0; i < n; i++) {
            V c = add(a, mul(step, i));
            POINT pts[] = {dot_point(c), dot_point(add(c, offset)), dot_point(add(add(c, step), offset)),
                           dot_point(add(c, step))};
            PolyBezier(dc, pts, 4);
        }
    }
}
static void paper_dimension(HDC dc, Json *layout, Json *s, Json *o, RECT r) {
    V a = v(r.left, r.top), b = v(r.right, r.bottom), u = unit(sub(b, a)), normal = mul(perp(u), -1);
    if (length(u) < .001)
        return;
    double offset = clamp(number(o, "offset", .375), -5000, 5000) * DPI;
    V delta = mul(normal, offset), tick = mul(add(u, normal), DPI / 22.627417);
    for (int i = 0; i < 2; i++) {
        V end = i ? b : a, tip = add(end, delta), extension = mul(normal, copysign(DPI / 16., offset));
        if (fabs(offset) > DPI / 16.)
            stroke_line(dc, add(end, extension), add(tip, extension));
        stroke_line(dc, sub(tip, tick), add(tip, tick));
    }
    stroke_line(dc, add(sub(a, mul(u, DPI / 16.)), delta), add(add(b, mul(u, DPI / 16.)), delta));
    char text0[64];
    sheet_dimension(layout, s, o, text0);
    double angle = atan2(u.y, u.x);
    if (angle > PI * .5 + .000001 || angle <= -PI * .5 + .000001)
        angle += angle > 0 ? -PI : PI;
    int rot = (int)round(-angle * 1800 / PI), size = dots(clamp(number(o, "fontSize", 9), 3, 144) / 72);
    HFONT font = CreateFontW(-size, 0, rot, rot, FW_NORMAL, 0, 0, 0, DEFAULT_CHARSET, 0, 0, ANTIALIASED_QUALITY,
                             0, L"Segoe UI");
    HGDIOBJ old = SelectObject(dc, font);
    wchar_t label0[128];
    wide(label0, COUNT(label0), text0);
    V p = add(add(mul(add(a, b), .5), delta), mul(v(sin(angle), -cos(angle)), size * .35));
    POINT c = dot_point(p);
    SetTextAlign(dc, TA_CENTER | TA_BASELINE);
    TextOutW(dc, c.x, c.y, label0, (int)wcslen(label0));
    SelectObject(dc, old);
    DeleteObject(font);
}
static void detail_label(HDC dc, RECT r, const char *text0, double size, bool bold) {
    wchar_t w[4096];
    wide_label(w, COUNT(w), text0);
    int h = (int)clamp(dots(size / 72), 3, fmax(3, r.bottom - r.top));
    double fit = (double)(r.right - r.left) / fmax(1, wcslen(w) * .63);
    h = (int)fmax(3, fmin(h, fit));
    HFONT font = CreateFontW(-h, 0, 0, 0, bold ? FW_BOLD : FW_NORMAL, 0, 0, 0, DEFAULT_CHARSET, 0, 0,
                             ANTIALIASED_QUALITY, 0, L"Segoe UI");
    HGDIOBJ old = SelectObject(dc, font);
    DrawTextW(dc, w, -1, &r, DT_SINGLELINE | DT_CENTER | DT_VCENTER | DT_NOPREFIX);
    SelectObject(dc, old);
    DeleteObject(font);
}
static void detail_symbol(HDC dc, Json *layout, Json *s, Json *o, RECT r) {
    int cx = (r.left + r.right) / 2, cy = (r.top + r.bottom) / 2;
    int radius = (int)fmax(1, fmin(r.right - r.left, r.bottom - r.top) * .5);
    SelectObject(dc, GetStockObject(WHITE_BRUSH));
    if (is(o, "shape", "box"))
        border(dc, r);
    else {
        r = (RECT){cx - radius, cy - radius, cx + radius, cy + radius};
        if (is(o, "shape", "hexagon")) {
            POINT pts[6];
            for (int i = 0; i < 6; i++)
                pts[i] = dot_point(v(cx + radius * cos(i * PI / 3.), cy + radius * sin(i * PI / 3.)));
            Polygon(dc, pts, 6);
        } else
            Ellipse(dc, r.left, r.top, r.right, r.bottom);
    }
    char top[4096];
    page_macros(top, text(o, "text"), layout, s);
    double size = clamp(number(o, "fontSize", 10), 3, 144);
    if (is(o, "shape", "split")) {
        char bottom[4096];
        page_macros(bottom, text(o, "sub"), layout, s);
        line(dc, r.left, cy, r.right, cy);
        detail_label(dc, (RECT){cx - radius * 2 / 3, cy - radius * 4 / 5, cx + radius * 2 / 3, cy}, top, size,
                     true);
        detail_label(dc, (RECT){cx - radius * 2 / 3, cy, cx + radius * 2 / 3, cy + radius * 4 / 5}, bottom,
                     size * .8, false);
    } else {
        InflateRect(&r, -(r.right - r.left) / 8, -(r.bottom - r.top) / 8);
        char *start = top, *lines[3] = {top};
        int n = 1;
        while (n < 3 && (start = strchr(start, '\n')) != NULL) {
            *start++ = 0;
            lines[n++] = start;
        }
        for (int i = 0; i < n; i++)
            detail_label(dc,
                         (RECT){r.left, r.top + i * (r.bottom - r.top) / n, r.right,
                                r.top + (i + 1) * (r.bottom - r.top) / n},
                         lines[i], size, true);
    }
}
static bool draw_picture(HDC dc, Json *layout, Json *o, RECT r) {
    const char *key = text(o, "imageId");
    Json *value = get(get(layout, "_pictures"), key);
    if (!value)
        value = get(get(plan(), "layoutImages"), key);
    if (!*str(value))
        return false;
    Json *image = node(OBJECT);
    setstr(image, "dataUrl", str(value));
    bool ok = draw_plan_picture(dc, image, v(r.left, r.top), v(r.right, r.top), v(r.left, r.bottom), false);
    drop(image);
    if (flag(o, "border"))
        border(dc, r);
    return ok;
}

static bool draw_item(HDC dc, Json *layout, Json *s, Json *o, bool output) {
    RECT r = item_box(o);
    const char *k = text(o, "kind");
    if (sheet_hidden(layout, o))
        return true;
    if (SAME(k, "plan"))
        return viewport(dc, o, r, NULL);
    if (SAME(k, "image"))
        return draw_picture(dc, layout, o, r);
    if (SAME(k, "view3d") || SAME(k, "elevation")) {
        bool legacy = SAME(k, "view3d") && *text(o, "imageId") && !is(o, "style", "lines");
        bool picture = legacy && !output && plot_stale(o) && draw_picture(dc, layout, o, r);
        if (!picture && !draw_plot(dc, r, o, DPI, output) && !(legacy && draw_picture(dc, layout, o, r)))
            return false;
        if (flag(o, "border"))
            border(dc, r);
        if (flag(o, "showTitle")) {
            char sc[48] = "", title[1024];
            if (SAME(k, "elevation"))
                scale_label(o, sc);
            snprintf(title, sizeof title, "%s   %s", text(o, "title"), sc);
            label(dc, (RECT){r.left, r.bottom + 3, r.right, r.bottom + 40}, title, 12, true, DT_CENTER);
        }
        return true;
    }
    if (SAME(k, "schedule")) {
        Json *t = schedule_content(plan(), o);
        if (!t || flag(t, "limited"))
            return false;
        schedule_draw(dc, r, t, o, RGB(43, 42, 38), true);
        return true;
    }
    if (SAME(k, "table")) {
        Json *t = layout_table(layout, s, o);
        V dim = schedule_dimensions(t, o, true);
        schedule_draw(dc, box(num(o, "x"), num(o, "y"), dim.x, dim.y), t, o, RGB(43, 42, 38), true);
        drop(t);
        return true;
    }
    int saved = SaveDC(dc);
    if (!saved)
        return false;
    COLORREF c = ink(o, "color");
    HPEN pen = CreatePen(flag(o, "dash") ? PS_DASH : PS_SOLID,
                         flag(o, "dash") ? 1 : dots(clamp(number(o, "weight", .25), .13, 4) / 25.4), c);
    HBRUSH brush = get(o, "fill") ? CreateSolidBrush(ink(o, "fill")) : NULL;
    SelectObject(dc, pen);
    if (brush)
        SelectObject(dc, brush);
    SetTextColor(dc, c);
    bool ok = true;
    if (SAME(k, "text")) {
        sheet_text(dc, layout, s, o);
    } else if (SAME(k, "callout"))
        detail_symbol(dc, layout, s, o, r);
    else if (SAME(k, "dim"))
        paper_dimension(dc, layout, s, o, r);
    else if (SAME(k, "cloud"))
        cloud(dc, r);
    else if (SAME(k, "rect"))
        border(dc, r);
    else if (SAME(k, "circle"))
        Ellipse(dc, r.left, r.top, r.right, r.bottom);
    else if (SAME(k, "line")) {
        line(dc, r.left, r.top, r.right, r.bottom);
        for (int i = 0; i < 2; i++)
            if (flag(o, i ? "arrowEnd" : "arrowStart")) {
                V p = i ? v(r.right, r.bottom) : v(r.left, r.top),
                  u = mul(unit(v(r.right - r.left, r.bottom - r.top)), i ? -12 : 12);
                for (int j = -1; j <= 1; j += 2) {
                    V t = add(p, rotate(u, j * .42));
                    line(dc, (int)p.x, (int)p.y, (int)t.x, (int)t.y);
                }
            }
    } else
        ok = false;
    RestoreDC(dc, saved);
    DeleteObject(pen);
    if (brush)
        DeleteObject(brush);
    return ok;
}
static bool compose_page(HDC dc, Json *layout, Json *s, RECT area, Json *selection, bool output) {
    PaperFrame b = sheet_frame(layout, s);
    int saved = SaveDC(dc);
    if (!saved)
        return false;
    IntersectClipRect(dc, area.left, area.top, area.right, area.bottom);
    FillRect(dc, &area, (HBRUSH)GetStockObject(WHITE_BRUSH));
    SetMapMode(dc, MM_ANISOTROPIC);
    SetWindowExtEx(dc, dots(b.w), dots(b.h), NULL);
    SetViewportExtEx(dc, area.right - area.left, area.bottom - area.top, NULL);
    SetViewportOrgEx(dc, area.left, area.top, NULL);
    SetBkMode(dc, TRANSPARENT);
    SelectObject(dc, GetStockObject(HOLLOW_BRUSH));
    title_block(dc, layout, s, b);
    bool ok = true;
    for (int layer = flag(s, "noMaster") ? 1 : 0; layer <= 1; layer++) {
        Json *items = layer ? sheet_items(layout, s) : get(layout, "master");
        EACH (items, i) {
            Json *o = at(items, i);
            if (!draw_item(dc, layout, s, o, output)) {
                ok = false;
                RECT r = item_box(o);
                border(dc, r);
                label(dc, r, "Unavailable view or item", 12, true, DT_CENTER);
            }
        }
    }
    if (selection) {
        SelectObject(dc, GetStockObject(DC_PEN));
        SetDCPenColor(dc, RGB(10, 100, 255));
        Bounds bb = sheet_bounds(layout, s, selection);
        RECT r = box(bb.lo.x, bb.lo.y, bb.hi.x - bb.lo.x, bb.hi.y - bb.lo.y);
        InflateRect(&r, 6, 6);
        border(dc, r);
    }
    RestoreDC(dc, saved);
    return ok;
}

bool draw_page(HDC dc, Json *layout, Json *s, RECT area, Json *selection) {
    return compose_page(dc, layout, s, area, selection, true);
}
bool draw_layout_page(HDC dc, Json *layout, Json *s, RECT area) {
    return compose_page(dc, layout, s, area, NULL, false);
}
/* Restyle vector marks only. Placed photos and rendered views keep their
   color, and no print settings are written back to individual items. */
COLORREF output_color(SheetStyle style, COLORREF c, bool fill) {
    if (style.color == PRINT_COLOR)
        return c;
    double y = .299 * GetRValue(c) + .587 * GetGValue(c) + .114 * GetBValue(c);
    int level = fill && style.color == PRINT_GRAY ? (int)round(y) : y > (fill ? 127 : 235) ? 255 : 0;
    return RGB(level, level, level);
}
typedef struct {
    SheetStyle style;
    ENHMFENUMPROC writer;
    void *context;
} Output;
static int CALLBACK restyle(HDC dc, HANDLETABLE *objects, const ENHMETARECORD *rec, int count0, LPARAM user) {
    Output *out = (Output *)user;
    SheetStyle style = out->style;
    union {
        DWORD align[256];
        ENHMETARECORD rec;
    } data;
    /* Only the short style records need to be copied. Never copy image
       payloads or mutate memory owned by EnumEnhMetaFile. */
    switch (rec->iType) {
    case EMR_CREATEPEN:
    case EMR_EXTCREATEPEN:
    case EMR_CREATEBRUSHINDIRECT:
    case EMR_SETTEXTCOLOR:
    case EMR_SETBKCOLOR:
    case EMR_SELECTOBJECT:
        if (rec->nSize > sizeof data)
            return 0;
        memcpy(&data, rec, rec->nSize);
        rec = &data.rec;
        break;
    }
    switch (rec->iType) {
    case EMR_CREATEPEN: {
        LOGPEN *pen = &((EMRCREATEPEN *)&data)->lopn;
        pen->lopnColor = output_color(style, pen->lopnColor, false);
        if (style.fine && !out->writer)
            pen->lopnWidth.x = 0;
        break;
    }
    case EMR_EXTCREATEPEN: {
        EXTLOGPEN32 *pen = &((EMREXTCREATEPEN *)&data)->elp;
        pen->elpColor = output_color(style, pen->elpColor, false);
        if (style.fine && !out->writer)
            pen->elpWidth = 1;
        break;
    }
    case EMR_CREATEBRUSHINDIRECT: {
        LOGBRUSH32 *br = &((EMRCREATEBRUSHINDIRECT *)&data)->lb;
        br->lbColor = output_color(style, br->lbColor, true);
        break;
    }
    case EMR_SETTEXTCOLOR:
    case EMR_SETBKCOLOR:
        data.rec.dParm[0] = output_color(style, data.rec.dParm[0], rec->iType == EMR_SETBKCOLOR);
        break;
    case EMR_SELECTOBJECT:
        if (style.color == PRINT_BW && (data.rec.dParm[0] & 0x80000000u)) {
            DWORD stock = data.rec.dParm[0] & 0x7fffffffu;
            if (stock == LTGRAY_BRUSH || stock == GRAY_BRUSH || stock == DKGRAY_BRUSH)
                data.rec.dParm[0] = 0x80000000u | (stock == DKGRAY_BRUSH ? BLACK_BRUSH : WHITE_BRUSH);
        }
        break;
    }
    if (out->writer)
        return out->writer(dc, objects, rec, count0, (LPARAM)out->context);
    return PlayEnhMetaFileRecord(dc, objects, rec, (UINT)count0);
}
bool output_records(HDC dc, HENHMETAFILE emf, RECT *area, SheetStyle style, ENHMFENUMPROC writer,
                    void *context) {
    if (!style.color && !style.fine)
        return writer ? EnumEnhMetaFile(dc, emf, writer, context, area) != 0
                      : PlayEnhMetaFile(dc, emf, area) != 0;
    Output out = {style, writer, context};
    return EnumEnhMetaFile(dc, emf, restyle, &out, area) != 0;
}
bool draw_output(HDC dc, Json *layout, Json *s, RECT area, SheetStyle style) {
    if (!style.color && !style.fine)
        return draw_page(dc, layout, s, area, NULL);
    PaperFrame b = sheet_frame(layout, s);
    HDC recording = CreateEnhMetaFileW(NULL, NULL, NULL, NULL);
    if (!recording)
        return false;
    bool valid = draw_page(recording, layout, s, (RECT){0, 0, dots(b.w), dots(b.h)}, NULL);
    HENHMETAFILE emf = CloseEnhMetaFile(recording);
    if (!emf)
        return false;
    ENHMETAHEADER head = {0};
    int saved = SaveDC(dc);
    bool ok = saved && GetEnhMetaFileHeader(emf, sizeof head, &head) && head.nBytes <= 128u * 1024u * 1024u &&
              output_records(dc, emf, &area, style, NULL, NULL);
    if (saved)
        RestoreDC(dc, saved);
    DeleteEnhMetaFile(emf);
    return ok && valid;
}

/* Stage every page before touching the real layout. Continuations share the
   same filter and sort settings, with a half-open range of source rows. */
/* Flow complete rows across the available columns, then onto adjacent
   pages. Do all work on a draft so a sheet limit cannot leave half a table. */
static bool place_table(Json *layout, Json *s, Json *o, Json *t, int from, int *to) {
    if (count(sheet_items(layout, s)) >= MAX_SHEET_ITEMS)
        return false;
    PaperFrame b = sheet_frame(layout, s);
    double inset = b.m + b.pad, width = b.w - 2 * inset - b.right, height = b.h - 2 * inset - b.bottom;
    V pos = v(inset, inset);
    setnum(o, "fontSize", fmax(b.w, b.h) >= 30 ? 10 : fmax(b.w, b.h) >= 22 ? 9 : 7);
    if (from)
        setnum(o, "rowFrom", from);
    double natural = schedule_dimensions(t, o, true).x;
    setnum(o, "w", fmin(width, fmax(2, natural)));
    V size = schedule_dimensions(t, o, true);
    if (size.x > width + 1e-6)
        return false;
    *to = count(get(t, "rows"));
    if (size.y <= height + 1e-6) {
        if (!sheet_space(layout, s, NULL, size, .45, &pos))
            return false;
    } else {
        /* Existing tables can leave room for another full-height column. */
        if (!sheet_space(layout, s, NULL, v(size.x, height), .45, &pos))
            return false;
        double right = inset + width;
        Json *items = sheet_items(layout, s);
        EACH (items, i) {
            Json *other = at(items, i);
            if (sheet_hidden(layout, other))
                continue;
            Bounds a = sheet_bounds(layout, s, other);
            if (a.lo.x > pos.x && a.hi.y > inset && a.lo.y < inset + height)
                right = fmin(right, a.lo.x - .45);
        }
        *to = schedule_split(t, o, v(right - pos.x, height));
        if (*to <= from)
            return false;
        size = schedule_dimensions(t, o, true);
        if (size.x > right - pos.x + 1e-6 || size.y > height + 1e-6)
            return false;
    }
    setxy(o, pos);
    setnum(o, "h", size.y);
    return true;
}
bool schedule_on_sheets(Json *layout, int index, const char *key, bool sum) {
    Json *sheets = get(layout, "sheets"), *existing = at(sheets, index);
    if (!layout || layout->kind != OBJECT || (sheets && sheets->kind != ARRAY) || count(sheets) > MAX_SHEETS ||
        (index >= 0 && (!existing || !get(existing, "items") || get(existing, "items")->kind != ARRAY)))
        return false;
    Json *t = schedule_table(plan(), key, NULL, sum);
    if (flag(t, "limited")) {
        drop(t);
        return false;
    }
    Json *pending = node(OBJECT), *pages = put(pending, "sheets", node(ARRAY));
    Json *defaults = get(layout, "defaults"), *spec = get(get(plan(), "scheduleSpecs"), key);
    if (defaults)
        put(pending, "defaults", copy(defaults));
    int from = 0, n = count(get(t, "rows"));
    bool ok = true;
    Json *current = existing, *first = NULL;
    do {
        if (!current) {
            if (count(sheets) + count(pages) >= MAX_SHEETS) {
                ok = false;
                break;
            }
            current = new_sheet(pending, false);
            setstr(current, "name", text(t, "title"));
            if (existing) {
                setstr(current, "paper", text(existing, "paper"));
                setstr(current, "orientation", text(existing, "orientation"));
            }
        }
        Json *o = create(pending, "tables", NULL);
        setstr(o, "kind", "schedule");
        setstr(o, "scheduleId", key);
        setstr(o, "title", text(t, "title"));
        setbool(o, "sumSimilar", sum);
        setbool(o, "showTitle", true);
        if (spec)
            put(o, "spec", copy(spec));
        int to = 0;
        if (!place_table(layout, current, o, t, from, &to)) {
            if (current == existing) {
                current = NULL;
                continue;
            }
            ok = false;
            break;
        }
        if (current == existing)
            first = o;
        else
            push(get(current, "items"), copy(o));
        current = NULL;
        from = to;
    } while (from < n);
    if (ok) {
        if (first)
            push(get(existing, "items"), copy(first));
        Json *dest = ensure(layout, "sheets", ARRAY);
        int insert = existing ? index + 1 : count(dest);
        EACH (pages, i) {
            push(dest, copy(at(pages, i)));
            if (insert < count(dest) - 1)
                exchange_sheet(layout, count(dest) - 1, insert);
            insert++;
        }
        renumber(dest);
    }
    drop(pending);
    drop(t);
    return ok;
}

bool write_drawing(FILE *f, bool pdf) {
    if (!f)
        return false;
    if (pdf) {
        Json *layout = get(plan(), "layout"), *sheets = get(layout, "sheets");
        if (sheets && sheets->kind != ARRAY)
            return false;
        if (count(sheets))
            return write_layout_pdf(f, layout, NULL, count(sheets));
        Json *setup = drawing_setup(plan());
        Json *temp = quick_page(plan(), setup, true);
        bool ok = write_layout_pdf(f, temp, NULL, 1);
        drop(temp);
        drop(setup);
        return ok;
    }
    return write_current_png(f);
}

typedef struct {
    HWND owner;
    Json *layout;
    const int *order;
    int n;
    bool actual;
    SheetStyle style;
    RECT area[MAX_SHEETS];
} DrawingPrint;
static int drawing_pages(const PrintArea *a, void *data) {
    DrawingPrint *job = data;
    if (a->width <= 0 || a->height <= 0 || a->dpi_x <= 0 || a->dpi_y <= 0)
        return -1;
    Json *sheets = get(job->layout, "sheets");
    for (int i = 0; i < job->n; i++) {
        PaperFrame b = sheet_frame(job->layout, at(sheets, job->order[i]));
        double width = b.w * a->dpi_x, height = b.h * a->dpi_y;
        if (!(width >= 1 && width <= INT_MAX && height >= 1 && height <= INT_MAX))
            return -1;
        int w = (int)round(width), h = (int)round(height);
        if (!job->actual) {
            double scale = fmin(a->width / width, a->height / height);
            w = (int)round(width * scale);
            h = (int)round(height * scale);
            if (w < 1 || h < 1)
                return -1;
        } else if (w > a->paper_width + a->dpi_x / 32. || h > a->paper_height + a->dpi_y / 32.) {
            native_prompt(job->owner,
                          L"The sheet is larger than the printer paper. Match the paper size and orientation "
                          L"or choose Fit to paper.",
                          L"Print", MB_ICONWARNING);
            return 0;
        }
        int x = job->actual ? -a->offset_x : (a->width - w) / 2;
        int y = job->actual ? -a->offset_y : (a->height - h) / 2;
        job->area[i] = (RECT){x, y, x + w, y + h};
    }
    return job->n;
}
static bool drawing_page(HDC dc, int i, void *data) {
    DrawingPrint *job = data;
    Json *s = at(get(job->layout, "sheets"), job->order[i]);
    return draw_output(dc, job->layout, s, job->area[i], job->style);
}
bool print_pages(HWND owner, Json *layout, const int *order, int n, bool actual, SheetStyle style) {
    Json *a = get(layout, "sheets");
    if (!order || n <= 0 || n > MAX_SHEETS)
        return false;
    for (int i = 0; i < n; i++)
        if (!at(a, order[i]))
            return false;
    DrawingPrint job = {owner, layout, order, n, actual, style};
    return native_print(owner, L"Open Architect Drawings", drawing_pages, drawing_page, &job);
}
