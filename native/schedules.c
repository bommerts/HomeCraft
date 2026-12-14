#include "layout.h"
#include "exchange.h"
#include <ctype.h>
#include <commctrl.h>

/* Format once for the list, plan, layout, printer and CSV. Keep raw numbers
   until grouping and totals are complete. */
enum { MAX_COLUMNS = 72, MAX_SCHEDULE_ROWS = 8192, MAX_CELLS = 131072 };
static bool contains(Json *list, const char *s) {
    EACH (list, i)
        if (SAME(str(at(list, i)), s))
            return true;
    return false;
}
static bool mark_key(const char *key) {
    static const char *const names[] = {"no", "num", "number", "mark", "#", "tag", "id", "ref"};
    for (int i = 0; i < COUNT(names); i++)
        if (!_stricmp(key, names[i]))
            return true;
    return false;
}
static bool quantity_key(const char *key) {
    return !_stricmp(key, "qty") || !_stricmp(key, "quantity") || !_stricmp(key, "count");
}
static Json *column_for(Json *columns, const char *key) {
    EACH (columns, i)
        if (is(at(columns, i), "key", key))
            return at(columns, i);
    return NULL;
}
static Json *available_columns(Json *p, Json *def, Json *rows, bool extra) {
    Json *cols = node(ARRAY), *base = get(def, "columns");
    EACH (base, i) {
        Json *c = at(base, i);
        if (is(def, "id", "electrical-schedule") && is(c, "key", "total")) {
            Json *levels = get(p, "levels");
            EACH (levels, j) {
                Json *l = at(levels, j);
                char path[320];
                snprintf(path, sizeof path, "level:%s", id(l));
                bool used = false;
                EACH (rows, k)
                    if (num(at(rows, k), path) > 0) {
                        used = true;
                        break;
                    }
                if (!used || count(cols) >= MAX_COLUMNS - 2)
                    continue;
                Json *col = push(cols, node(OBJECT));
                setstr(col, "key", path);
                setstr(col, "label", text(l, "name"));
                setstr(col, "align", "right");
            }
        }
        if (count(cols) < MAX_COLUMNS - 1)
            push(cols, copy(c));
    }
    if (extra) {
        Json *extras = get(def, "extraColumns");
        EACH (extras, i) {
            Json *col = at(extras, i);
            if (count(cols) < MAX_COLUMNS - 1 && !column_for(cols, text(col, "key")))
                push(cols, copy(col));
        }
    }
    return cols;
}
static void set_heading(Json *o, const char *key, const char *value, const char *fallback) {
    while (isspace((unsigned char)*value))
        value++;
    Json *label = string_value(value);
    size_t n = strlen(value);
    while (n && isspace((unsigned char)value[n - 1]))
        label->value[--n] = 0;
    if (n)
        put(o, key, label);
    else {
        drop(label);
        if (fallback)
            setstr(o, key, fallback);
    }
}
static Json *chosen_columns(Json *p, Json *def, Json *rows, Json *all, Json *spec, bool sum) {
    Json *cols = node(ARRAY), *keys = get(spec, "columns"), *totals = get(spec, "totals");
    EACH (keys, i) {
        const char *key = str(at(keys, i));
        Json *c = column_for(all, key);
        if (c && !column_for(cols, key))
            push(cols, copy(c));
    }
    if (!count(cols)) {
        drop(cols);
        cols = available_columns(p, def, rows, false);
    }
    bool qty = false;
    EACH (cols, i) {
        Json *c = at(cols, i);
        const char *key = text(c, "key"), *label = text(get(spec, "labels"), key);
        if (*label)
            set_heading(c, "label", label, NULL);
        if (totals && totals->kind == ARRAY)
            setbool(c, "total", contains(totals, key));
        if (!*text(c, "align"))
            setstr(c, "align", get(c, "format") && !is(c, "format", "length") ? "right" : "left");
        if (quantity_key(key)) {
            qty = true;
            if (sum && !get(c, "format"))
                setstr(c, "format", "count");
        }
    }
    if (sum && !qty) {
        Json *c = push(cols, node(OBJECT));
        setstr(c, "key", "qty");
        setstr(c, "label", "Qty");
        setstr(c, "align", "right");
        setstr(c, "format", "count");
        setbool(c, "total", true);
        int n = count(cols) - 1, k = 0;
        while (k < n && mark_key(text(at(cols, k), "key")))
            k++;
        memmove(cols->child + k + 1, cols->child + k, (size_t)(n - k) * sizeof(Json *));
        cols->child[k] = c;
    }
    return cols;
}
/* Compare complete UTF-8 fields. Windows' natural sort keeps D2 before D10
   and treats accents as equivalent for sorting, but not for room filters. */
static int compare_names(const char *a, size_t na, const char *b, size_t nb, bool sort) {
    if (!na || !nb)
        return (nb != 0) - (na != 0);
    if (na <= 65536 && nb <= 65536) {
        wchar_t local[512], *w = na + nb <= COUNT(local) ? local : resize(NULL, (na + nb) * sizeof(*w));
        int x = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, a, (int)na, w, (int)na),
            y = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, b, (int)nb, w + na, (int)nb);
        int order = 0;
        if (x && y)
            order = sort ? CompareStringEx(LOCALE_NAME_USER_DEFAULT,
                                           NORM_IGNORECASE | NORM_IGNORENONSPACE | SORT_DIGITSASNUMBERS, w, x,
                                           w + na, y, NULL, NULL, 0)
                         : CompareStringOrdinal(w, x, w + na, y, TRUE);
        if (w != local)
            free(w);
        if (order)
            return order - CSTR_EQUAL;
    }
    int diff = memcmp(a, b, na < nb ? na : nb);
    return diff ? diff : (na > nb) - (na < nb);
}
static const char *part_end(const char *s, const char **next) {
    const char *e = s + strcspn(s, ",/");
    *next = *e ? e + 1 : e;
    while (e > s && isspace((unsigned char)e[-1]))
        e--;
    return e;
}
static bool match_name(const char *s, const char *name) {
    /* A room may itself have a slash in the name, and a multi-room door
       may also list it alongside other names. Match only whole parts. */
    while (*s && *name) {
        while (isspace((unsigned char)*s))
            s++;
        while (isspace((unsigned char)*name))
            name++;
        const char *a, *b, *end = part_end(s, &a), *last = part_end(name, &b);
        if (s == end || compare_names(s, (size_t)(end - s), name, (size_t)(last - name), false))
            return false;
        if (!*b)
            return true;
        s = a;
        name = b;
    }
    return false;
}
static bool match_names(const char *s, Json *wanted) {
    if (!wanted || wanted->kind != ARRAY)
        return true;
    while (*s) {
        EACH (wanted, i)
            if (match_name(s, str(at(wanted, i))))
                return true;
        s += strcspn(s, ",/");
        if (*s)
            s++;
    }
    return false;
}
static const char *cell_text(Json *field, Json *col, Json *p, char buf[64]) {
    if (!field || field->kind != NUMBER)
        return str(field);
    double n = field->number;
    if (!isfinite(n))
        return "";
    if (is(col, "format", "length"))
        plan_length(buf, n, p);
    else if (is(col, "format", "area"))
        format_area(buf, n, units(p));
    else
        snprintf(buf, 64, "%.14g",
                 is(col, "format", "count") ? round(n)
                 : fabs(n) < 1e13           ? round(n * 100) / 100
                                            : n);
    return buf;
}
static int natural_order(const char *a, const char *b) {
    return compare_names(a, strlen(a), b, strlen(b), true);
}
typedef struct {
    Json *row, *sort;
    int index;
    bool desc;
} TableRow;
static int order_rows(const void *x, const void *y) {
    const TableRow *a = x, *b = y;
    int diff;
    if (a->sort && b->sort && a->sort->kind == NUMBER && b->sort->kind == NUMBER) {
        double d = a->sort->number - b->sort->number;
        diff = (d > 0) - (d < 0);
    } else {
        char a0[64], b0[64];
        diff = natural_order(cell_text(a->sort, NULL, NULL, a0), cell_text(b->sort, NULL, NULL, b0));
    }
    return diff ? (a->desc ? -diff : diff) : a->index - b->index;
}
static bool grouped_column(Json *c) {
    const char *key = text(c, "key");
    return !flag(c, "total") && !quantity_key(key) && !mark_key(key);
}
static bool same_group(Json *cols, Json *a, Json *b) {
    EACH (cols, i) {
        Json *c = at(cols, i);
        if (!grouped_column(c))
            continue;
        const char *key = text(c, "key");
        Json *x = get(a, key), *y = get(b, key);
        if ((x && x->kind == NUMBER) || (y && y->kind == NUMBER)) {
            if (!x || !y || x->kind != y->kind || x->number != y->number)
                return false;
        } else if (!SAME(str(x), str(y)))
            return false;
    }
    return true;
}
static Json *group_rows(TableRow *order, int n, Json *cols, bool *limited) {
    unsigned cap = 8;
    while (cap < (unsigned)n * 2)
        cap *= 2;
    Json **slots = calloc(cap, sizeof(*slots)), *groups = node(ARRAY);
    if (!slots) {
        *limited = true;
        return groups;
    }
    for (int i = 0; i < n; i++) {
        Json *r = order[i].row;
        uint64_t h = 0;
        EACH (cols, j) {
            Json *c = at(cols, j);
            if (!grouped_column(c))
                continue;
            Json *f = get(r, text(c, "key"));
            h = json_stamp(h, f && (f->kind == NUMBER || *str(f)) ? f : NULL);
        }
        unsigned pos = (unsigned)h & (cap - 1);
        while (slots[pos] && !same_group(cols, slots[pos], r))
            pos = (pos + 1) & (cap - 1);
        Json *g = slots[pos];
        bool first = !g;
        if (!g)
            slots[pos] = g = push(groups, node(OBJECT));
        EACH (cols, j) {
            Json *c = at(cols, j);
            const char *key = text(c, "key");
            Json *a = get(g, key), *b = get(r, key);
            if (quantity_key(key))
                setnum(g, key, num(g, key) + number(r, key, 1));
            else if (mark_key(key)) {
                char buf[64];
                const char *s = cell_text(b, NULL, NULL, buf), *old = str(a);
                size_t need = strlen(s) + strlen(old) + 3;
                if (need > 65536) {
                    *limited = true;
                    continue;
                }
                if (!*s)
                    continue;
                if (!*old)
                    setstr(g, key, s);
                else {
                    char *out = resize(NULL, need);
                    snprintf(out, need, "%s, %s", old, s);
                    setstr(g, key, out);
                    free(out);
                }
            } else if (first && b)
                put(g, key, copy(b));
            else if (flag(c, "total") && a && a->kind == NUMBER && b && b->kind == NUMBER)
                setnum(g, key, a->number + b->number);
        }
    }
    free(slots);
    return groups;
}
Json *schedule_build(Json *p, Json *def, Json *rows, Json *spec, bool sum) {
    Json *t = node(OBJECT), *all = available_columns(p, def, rows, true);
    Json *cols = put(t, "columns", chosen_columns(p, def, rows, all, spec, sum)),
         *out = put(t, "rows", node(ARRAY));
    const char *floor = column_for(all, "floor") ? "floor" : column_for(all, "level") ? "level" : NULL;
    const char *room = column_for(all, "room") ? "room" : column_for(all, "location") ? "location" : NULL;
    const char *sort = text(spec, "sortBy");
    set_heading(t, "title", text(spec, "title"), text(def, "title"));
    setbool(t, "headings", option(spec, "headings", true));
    TableRow *order =
        resize(NULL, ((size_t)(count(rows) < MAX_SCHEDULE_ROWS ? count(rows) : MAX_SCHEDULE_ROWS) + 1) *
                         sizeof(TableRow));
    bool limited = false;
    int n = 0;
    EACH (rows, i) {
        Json *r = at(rows, i);
        if (floor && !match_names(text(r, floor), get(spec, "floors")))
            continue;
        if (room && !match_names(text(r, room), get(spec, "rooms")))
            continue;
        if (n == MAX_SCHEDULE_ROWS) {
            limited = true;
            break;
        }
        order[n++] = (TableRow){r, get(r, sort), i, flag(spec, "sortDesc")};
    }
    if (*sort)
        qsort(order, (size_t)n, sizeof(TableRow), order_rows);
    Json *groups = sum ? group_rows(order, n, cols, &limited) : NULL;
    if (groups)
        n = count(groups);
    bool total = false, renumber = get(spec, "prefix") || get(spec, "start");
    double totals[MAX_COLUMNS] = {0};
    int mark = -1;
    EACH (cols, i) {
        if (mark < 0 && mark_key(text(at(cols, i), "key")))
            mark = i;
        total |= flag(at(cols, i), "total");
    }
    size_t bytes = 0;
    for (int i = 0; i < n; i++) {
        if ((i + 1) * count(cols) > MAX_CELLS || bytes >= 8 * 1024 * 1024) {
            limited = true;
            break;
        }
        Json *r = groups ? at(groups, i) : order[i].row, *line = push(out, node(ARRAY));
        EACH (cols, j) {
            Json *c = at(cols, j), *field = get(r, text(c, "key"));
            if (field && field->kind == NUMBER)
                totals[j] += field->number;
            char buf[64], number0[256];
            const char *s = cell_text(field, c, p, buf);
            if (j == mark && renumber) {
                int value0 = (int)clamp(round(number(spec, "start", 1)), -1e8, 1e8) + i;
                format_utf8(number0, sizeof number0, "%.224s%s%d", text(spec, "prefix"),
                            flag(spec, "leadingZero") && value0 < 10 ? "0" : "", value0);
                s = number0;
            }
            if (strlen(s) > 65536) {
                limited = true;
                s = "(text too long)";
            }
            bytes += strlen(s);
            push(line, string_value(s));
        }
    }
    if (total) {
        Json *line = put(t, "totals", node(ARRAY));
        EACH (cols, i) {
            char buf[64];
            Json *c = at(cols, i), f = {.kind = NUMBER, .number = totals[i]};
            push(line, string_value(flag(c, "total") ? cell_text(&f, c, p, buf) : i ? "" : "TOTAL"));
        }
    }
    int minimum = (int)clamp(round(num(spec, "minRows")), 0, 200);
    while (count(out) < minimum) {
        Json *r = push(out, node(ARRAY));
        EACH (cols, i)
            push(r, string_value(""));
    }
    if (limited)
        setbool(t, "limited", true);
    free(order);
    drop(groups);
    drop(all);
    return t;
}
Json *schedule_table(Json *p, const char *key, Json *spec, bool sum) {
    bool limited = false;
    Json *def = schedule_definition(key), *rows = schedule_data(p, key, &limited);
    if (!spec)
        spec = get(get(p, "scheduleSpecs"), key);
    Json *t = schedule_build(p, def, rows, spec, sum);
    if (limited || !def)
        setbool(t, "limited", true);
    drop(rows);
    return t;
}
/* The desktop reports share the same column/row data as a placed schedule. */
Json *report_table(const char *title, const char *const *headers, int n, int numeric) {
    Json *t = node(OBJECT), *columns = ensure(t, "columns", ARRAY);
    setstr(t, "title", title);
    ensure(t, "rows", ARRAY);
    for (int i = 0; i < n; i++) {
        Json *c = list_row(columns, headers[i], NULL);
        if (i >= numeric)
            setstr(c, "align", "right");
    }
    return t;
}
// Build tab-separated rows for native reports. Keep pasted cells on one
// line and treat spreadsheet formula prefixes as literal text.
static void append_report_cell(ReportText *out, const char *s, bool last) {
    if (out->failed)
        return;
    const size_t max = 16u * 1024u * 1024u;
    size_t len = strlen(s);
    if (len > max || out->size + len + 4 > max) {
        free(out->data);
        *out = (ReportText){.failed = true};
        return;
    }
    if (out->size + len + 4 > out->capacity) {
        out->capacity = (out->size + len + 4) * 2;
        if (out->capacity > max)
            out->capacity = max;
        out->data = resize(out->data, out->capacity);
    }
    const char *a = s + strspn(s, " \t\r\n");
    char *p = out->data + out->size;
    if (*a && strchr("=+-@", *a))
        *p++ = '\'';
    for (; *s; s++)
        *p++ = strchr("\t\r\n", *s) ? ' ' : *s;
    if (last) {
        *p++ = '\r';
        *p++ = '\n';
    } else
        *p++ = '\t';
    *p = 0;
    out->size = (size_t)(p - out->data);
}
void append_report_row(ReportText *out, const char *const *cells, int n) {
    for (int i = 0; i < n; i++)
        append_report_cell(out, cells[i], i == n - 1);
}
char *report_tsv(Json *t) {
    Json *columns = get(t, "columns"), *rows = get(t, "rows"), *totals = get(t, "totals");
    if (!count(columns) || flag(t, "limited"))
        return NULL;
    ReportText out = {0};
    for (int i = -1; i < count(rows) + (totals != NULL) && !out.failed; i++) {
        Json *row = i < 0 ? columns : i == count(rows) ? totals : at(rows, i);
        EACH (columns, j)
            append_report_cell(&out, i < 0 ? text(at(row, j), "label") : str(at(row, j)),
                               j + 1 == count(columns));
    }
    return out.data;
}
bool schedule_csv(FILE *f, Json *table) {
    Json *cols = get(table, "columns"), *rows = get(table, "rows"), *totals = get(table, "totals");
    if (!f || flag(table, "limited") || !count(cols) || count(cols) > MAX_COLUMNS)
        return false;
    const char *names[MAX_COLUMNS];
    EACH (cols, i)
        names[i] = text(at(cols, i), "label");
    TableWriter t;
    start_table(&t, f, "csv", text(table, "title"), count(cols), names, NULL);
    for (int i = 0; i < count(rows) + (totals != NULL); i++) {
        Json *r = i == count(rows) ? totals : at(rows, i);
        EACH (cols, j)
            table_text(&t, str(at(r, j)));
        table_end_row(&t);
    }
    return end_table(&t, NULL);
}

/* Borrowed until the document changes or the next schedule is requested. */
Json *schedule_content(Json *p, Json *o) {
    if (p != plan())
        return NULL;
    const char *key = text(o, "scheduleId");
    Json *spec = get(o, "spec");
    if (!spec)
        spec = get(get(p, "scheduleSpecs"), key);
    uint64_t stamp = json_stamp(json_stamp(0, spec), get(settings(p), "unitDisplay"));
    char code[128];
    snprintf(code, sizeof code, "%llx/%d/%d/%d", (unsigned long long)stamp, units(p), flag(o, "sumSimilar"),
             option(get(app.prefs, "doorWindowLibrary"), "sumSimilar",
                    option(app.prefs, "doorWindowLibrary.sumSimilar", true)));
    if (!app.doc.schedule_cache)
        app.doc.schedule_cache = node(OBJECT);
    Json *cache = ensure(app.doc.schedule_cache, "tables", ARRAY);
    int cells = 0;
    EACH (cache, i) {
        Json *t = at(cache, i);
        if (is(t, "id", key) && is(t, "signature", code))
            return t;
        cells += count(get(t, "rows")) * count(get(t, "columns"));
    }
    Json *t = schedule_table(p, key, spec, flag(o, "sumSimilar"));
    cells += count(get(t, "rows")) * count(get(t, "columns"));
    while (count(cache) && (count(cache) >= 8 || cells > MAX_CELLS)) {
        Json *first = at(cache, 0);
        cells -= count(get(first, "rows")) * count(get(first, "columns"));
        remove_at(cache, 0);
    }
    setstr(t, "id", key);
    setstr(t, "signature", code);
    return push(cache, t);
}
typedef struct {
    int first, end, per, blocks;
    double w, h, size, title, header, row, gap, x[MAX_COLUMNS + 1];
    bool totals;
} Grid;
static Grid grid(Json *t, Json *o, bool on_sheet) {
    Grid g = {0};
    Json *cols = get(t, "columns"), *rows = get(t, "rows"), *totals = get(t, "totals");
    double requested =
        on_sheet ? clamp(number(o, "fontSize", 9), 4, 144) / 72 : clamp(number(o, "size", 6), .125, 480) / .718;
    g.size = requested;
    bool headings = option(t, "headings", true);
    EACH (cols, j) {
        Json *c = at(cols, j);
        double w = num(c, "_width");
        if (w <= 0) {
            w = headings ? paper_text_width(text(c, "label"), true, true) * .92 : 0;
            if (totals)
                w = fmax(w, paper_text_width(str(at(totals, j)), true, false));
            EACH (rows, i)
                w = fmax(w, paper_text_width(str(at(at(rows, i), j)), false, false));
            w = fmin(360, w) + 1.1;
            setnum(c, "_width", w);
        }
        g.x[j + 1] = g.x[j] + w;
    }
    double width = fmax(1, g.x[count(cols)]);
    double w = on_sheet ? number(o, "w", width * g.size) : num(o, "width");
    if (w <= 0)
        w = fmax(width * g.size, g.size * (on_sheet ? 0 : 13.5));
    g.size = fmax(on_sheet ? 4. / 72 : requested * .5, fmin(requested, w / width));
    g.w = fmax(w, width * g.size);
    for (int j = 1; j <= count(cols); j++)
        g.x[j] *= g.w / width;
    g.row = 1.85 * g.size;
    g.header = headings ? g.row : 0;
    g.title = option(o, "showTitle", true) ? g.row * 1.3 : 0;
    g.first = (int)clamp(num(o, "rowFrom"), 0, count(rows));
    g.end = (int)clamp(number(o, "rowTo", count(rows)), g.first, count(rows));
    g.totals = g.end == count(rows) && totals != NULL;
    int n = g.end - g.first;
    g.per = n + 1;
    if (on_sheet && num(o, "wrap") > 0)
        g.per = (int)clamp(floor((num(o, "wrap") - g.header - g.title + 1e-9) / g.row), 1, n + 1);
    g.blocks = n ? (n + g.per - 1) / g.per : 1;
    if (g.totals && n > 1 && g.per > 1 && n % g.per == 0)
        g.blocks++;
    int lines = g.blocks > 1 ? g.per : (n ? n : 1) + g.totals;
    if (g.totals && n == g.per && g.blocks == 2)
        lines = n > 3 ? n - 1 : 2;
    if (g.per == 1 && g.totals)
        lines = 2;
    g.h = g.header + g.title + g.row * lines;
    g.gap = .25;
    return g;
}
V schedule_dimensions(Json *t, Json *o, bool on_sheet) {
    Grid g = grid(t, o, on_sheet);
    return v(g.w * g.blocks + (g.blocks - 1) * g.gap, g.h);
}
/* Size a sheet placement in complete blocks. Include the last data row on
   the same page as the total and reserve a title band on every column. */
int schedule_split(Json *table, Json *o, V space) {
    unset(o, "wrap");
    unset(o, "rowTo");
    Grid g = grid(table, o, true);
    if (g.w > space.x + 1e-6)
        return -1;
    if (g.h <= space.y + 1e-6)
        return g.end;
    int per = (int)clamp(floor((space.y - g.header - g.title + 1e-9) / g.row), 0, MAX_SCHEDULE_ROWS);
    int columns = (int)clamp(floor((space.x + g.gap + 1e-6) / (g.w + g.gap)), 0, MAX_SCHEDULE_ROWS);
    if (per < 1 || columns < 1 || g.end == g.first || (g.totals && per < 2))
        return -1;
    int to = g.first + per * columns;
    if (g.totals && to == g.end)
        to--;
    if (to >= g.end)
        to = g.end;
    if (to <= g.first)
        return -1;
    if (to < g.end)
        setnum(o, "rowTo", to);
    if (columns > 1)
        setnum(o, "wrap", space.y);
    return to;
}
int schedule_columns(Json *table, Json *o) {
    return grid(table, o, true).blocks;
}
Bounds schedule_bounds(Json *p, Json *o) {
    Json *t = schedule_content(p, o);
    Bounds b = {0};
    V pos = pt(o, "at");
    include(&b, pos);
    include(&b, add(pos, schedule_dimensions(t, o, false)));
    return b;
}
Bounds drawing_bounds(Json *p, const char *level) {
    Bounds b = bounds(p, level);
    Json *a = get(p, "planSchedules");
    EACH (a, i) {
        Json *o = at(a, i);
        if (level && !is(o, "levelId", level))
            continue;
        Bounds bb = schedule_bounds(p, o);
        include(&b, bb.lo);
        include(&b, bb.hi);
    }
    return b;
}
Json *plan_schedule(Json *p, const char *level, const char *key, bool sum) {
    if (!schedule_definition(key) || !find_id(get(p, "levels"), level) || count(get(p, "planSchedules")) >= 256)
        return NULL;
    Bounds b = drawing_bounds(p, level);
    Json *o = create(p, "planSchedules", level), *spec = get(get(p, "scheduleSpecs"), key);
    setpt(o, "at", b.valid ? v(b.hi.x + 48, b.lo.y) : v(0, 0));
    setstr(o, "scheduleId", key);
    setnum(o, "size", 6);
    setbool(o, "sumSimilar", sum);
    if (spec)
        put(o, "spec", copy(spec));
    return o;
}
static int grid_pos(double x) {
    return (int)clamp(round(x), -16000000, 16000000);
}
static void grid_label(HDC dc, RECT r, const char *s, int align, int pad, bool upper) {
    if (!*s)
        return;
    wchar_t w[4096];
    wide_label(w, COUNT(w), s);
    if (upper)
        CharUpperBuffW(w, (DWORD)wcslen(w));
    r.left += pad;
    r.right -= pad;
    paper_line(dc, r, w, (int)wcslen(w), align);
}
void schedule_draw(HDC dc, RECT r, Json *t, Json *o, COLORREF ink, bool on_sheet) {
    if (r.right <= r.left || r.bottom <= r.top || !RectVisible(dc, &r))
        return;
    Grid g = grid(t, o, on_sheet);
    double scale = (r.right - r.left) / (g.w * g.blocks + (g.blocks - 1) * g.gap);
    double sy = (r.bottom - r.top) / g.h;
    int px = (int)clamp(round(g.size * fmin(scale, sy)), 1, 2048);
    int save = SaveDC(dc);
    if (!save)
        return;
    IntersectClipRect(dc, r.left, r.top, r.right, r.bottom);
    SetTextColor(dc, ink);
    SetTextAlign(dc, TA_LEFT | TA_TOP);
    SetBkMode(dc, TRANSPARENT);
    SelectObject(dc, GetStockObject(DC_PEN));
    SetDCPenColor(dc, ink);
    SelectObject(dc, GetStockObject(DC_BRUSH));
    HFONT fonts[4];
    for (int i = 0; i < COUNT(fonts); i++)
        fonts[i] = CreateFontW(i == 2   ? -px * 13 / 10
                               : i == 3 ? -(int)fmax(1, round(px * .92))
                                        : -px,
                               0, 0, 0, i ? FW_BOLD : FW_NORMAL, 0, 0, 0, DEFAULT_CHARSET, 0, 0,
                               ANTIALIASED_QUALITY, 0, L"Segoe UI");
    Json *cols = get(t, "columns"), *rows = get(t, "rows");
    int start = g.first;
    for (int k = 0; k < g.blocks; k++) {
        double left = r.left + (g.w + g.gap) * scale * k;
        int end = start + g.per;
        if (end > g.end)
            end = g.end;
        if (g.totals && k + 1 < g.blocks && end == g.end)
            end--;
        int n = end - start;
        RECT title = {grid_pos(left), r.top, grid_pos(left + g.w * scale), grid_pos(r.top + g.title * sy)};
        if (!k && g.title > 0 && px >= 3) {
            char buf[2048];
            snprintf(buf, sizeof buf, "%s%s%s", text(t, "title"), start ? " (continued)" : "",
                     flag(t, "limited") ? " (incomplete)" : "");
            SelectObject(dc, fonts[2]);
            grid_label(dc, title, buf, DT_CENTER, 0, true);
        }
        bool totals = g.totals && k + 1 == g.blocks;
        int lines = (n ? n : 1) + totals;
        for (int i = g.header > 0 ? -1 : 0; i < lines; i++) {
            bool last = totals && i + 1 == lines;
            double y = r.top + (g.title + g.header + g.row * i) * sy;
            RECT row = {title.left, grid_pos(y), title.right, grid_pos(y + g.row * sy)};
            if (!RectVisible(dc, &row))
                continue;
            SetDCBrushColor(dc, i < 0            ? RGB(232, 230, 224)
                                : !last && i % 2 ? RGB(247, 246, 242)
                                                 : RGB(255, 255, 255));
            Rectangle(dc, row.left, row.top, row.right, row.bottom + 1);
            SelectObject(dc, fonts[i < 0 ? 3 : last ? 1 : 0]);
            if (!n && !i && !last) {
                grid_label(dc, row, "No items", DT_CENTER, 0, false);
                continue;
            }
            Json *a = last ? get(t, "totals") : at(rows, start + i);
            EACH (cols, j) {
                Json *c = at(cols, j);
                RECT cell = {grid_pos(left + scale * g.x[j]), row.top, grid_pos(left + scale * g.x[j + 1]),
                             row.bottom};
                if (j) {
                    MoveToEx(dc, cell.left, row.top, NULL);
                    LineTo(dc, cell.left, row.bottom);
                }
                if (px < 3)
                    continue;
                int align = is(c, "align", "right") ? DT_RIGHT : is(c, "align", "center") ? DT_CENTER : DT_LEFT;
                grid_label(dc, cell, i < 0 ? text(c, "label") : str(at(a, j)), align, px / 3, i < 0);
            }
        }
        start = end;
    }
    RestoreDC(dc, save);
    for (int i = 0; i < COUNT(fonts); i++)
        DeleteObject(fonts[i]);
}

void schedule_dxf(DxfWriter *w, Json *t, Json *o, COLORREF ink) {
    Grid g = grid(t, o, false);
    V origin = pt(o, "at");
    Json *cols = get(t, "columns"), *rows = get(t, "rows");
    if (g.title > 0) {
        char title[2048];
        snprintf(title, sizeof title, "%s%s%s", text(t, "title"), g.first ? " (continued)" : "",
                 flag(t, "limited") ? " (incomplete)" : "");
        dxf_caption(w, add(origin, v(g.w * .5, g.title * .5)), title, g.size * .935, 0, ink, TA_CENTER, 1);
    }
    int n = g.end - g.first, lines = (n ? n : 1) + g.totals;
    for (int i = g.header > 0 ? -1 : 0; i < lines && dxf_ready(w); i++) {
        double y = origin.y + g.title + g.header + g.row * i;
        bool last = g.totals && i + 1 == lines;
        V r[] = {v(origin.x, y), v(origin.x + g.w, y), v(origin.x + g.w, y + g.row), v(origin.x, y + g.row)};
        dxf_path(w, r, 4, true, ink,
                 i < 0            ? RGB(232, 230, 224)
                 : !last && i % 2 ? RGB(247, 246, 242)
                                  : RGB(255, 255, 255),
                 1, 0);
        if (!n && !i && !last) {
            dxf_caption(w, v(origin.x + g.w * .5, y + g.row * .5), "No items", g.size * .72, 0, ink, TA_CENTER,
                        1);
            continue;
        }
        Json *a = last ? get(t, "totals") : at(rows, g.first + i);
        EACH (cols, j) {
            Json *c = at(cols, j);
            double left = origin.x + g.x[j], right = origin.x + g.x[j + 1];
            if (j) {
                V q[] = {v(left, y), v(left, y + g.row)};
                dxf_path(w, q, 2, false, ink, CLR_INVALID, 1, 0);
            }
            UINT align = is(c, "align", "right") ? TA_RIGHT : is(c, "align", "center") ? TA_CENTER : TA_LEFT;
            double x = align == TA_RIGHT    ? right - g.size / 3
                       : align == TA_CENTER ? (left + right) * .5
                                            : left + g.size / 3;
            dxf_caption(w, v(x, y + g.row * .5), i < 0 ? text(c, "label") : str(at(a, j)),
                        g.size * (i < 0 ? .66 : .72), 0, ink, align, 1);
        }
    }
}

static void load_filter(Json *draft, const char *name, Json *items) {
    char buf[1024] = {0};
    EACH (items, i) {
        size_t used = strlen(buf);
        if (used + strlen(str(at(items, i))) + 3 >= sizeof buf)
            break;
        snprintf(buf + used, sizeof buf - used, "%s%s", used ? ", " : "", str(at(items, i)));
    }
    setstr(draft, name, buf);
}
static void store_filter(Json *spec, const char *name, const char *s) {
    Json *a = node(ARRAY);
    while (*s) {
        while (isspace((unsigned char)*s))
            s++;
        const char *end = s + strcspn(s, ","), *next = *end ? end + 1 : end;
        while (end > s && isspace((unsigned char)end[-1]))
            end--;
        size_t n = (size_t)(end - s);
        if (n && n < 1024) {
            char buf[1024];
            memcpy(buf, s, n);
            buf[n] = 0;
            if (!contains(a, buf))
                push(a, string_value(buf));
        }
        s = next;
    }
    if (!count(a)) {
        drop(a);
        unset(spec, name);
    } else
        put(spec, name, a);
}
typedef struct {
    wchar_t title[256];
    char order[24], label[24], total[24];
    int position;
} ColumnField;
bool schedule_options(HWND h, Json *item, const char *key, bool *sum) {
    Json *p = plan(), *def = schedule_definition(key);
    if (!def)
        return false;
    Json *base = get(item, "spec");
    if (!base)
        base = get(get(p, "scheduleSpecs"), key);
    Json *draft = node(OBJECT),
         *spec = put(draft, "spec", base && base->kind == OBJECT ? copy(base) : node(OBJECT));
    Json *rows = schedule_data(p, key, NULL), *all = available_columns(p, def, rows, true);
    Json *shown = chosen_columns(p, def, rows, all, spec, false);
    Json *sort = node(ARRAY), *none = push(sort, node(OBJECT));
    setstr(none, "id", "");
    setstr(none, "label", "Schedule order");
    Json *filters = node(OBJECT);
    load_filter(draft, "floors", get(base, "floors"));
    load_filter(draft, "rooms", get(base, "rooms"));
    setstr(filters, "floors", text(draft, "floors"));
    setstr(filters, "rooms", text(draft, "rooms"));
    setbool(draft, "sum", *sum);
    bool on_sheet = is(item, "kind", "schedule"), marks = false;
    const wchar_t *general = L"General";
    Setting f[3 * MAX_COLUMNS + 32];
    int n = 0;
    f[n++] = (Setting){general, "spec.title", L"Title", LABEL, 0, 0, 0, text(def, "title")};
    f[n++] = (Setting){general, "sum", L"Sum similar rows", CHECK_BOX};
    f[n++] = (Setting){general, "spec.headings", L"Column headings", CHECK_BOX, 1};
    f[n++] = (Setting){general, "spec.minRows", L"Minimum rows", INTEGER, 0, 0, 200};
    f[n++] = (Setting){general, "spec.sortBy", L"Sort by", CHOICE, 0, 0, 0, NULL, sort};
    f[n++] = (Setting){general, "spec.sortDesc", L"Descending", CHECK_BOX};
    if (column_for(all, "floor") || column_for(all, "level"))
        f[n++] = (Setting){general, "floors", L"Floor names, comma separated", LABEL};
    if (column_for(all, "room") || column_for(all, "location"))
        f[n++] = (Setting){general, "rooms", L"Rooms or locations, comma separated", LABEL};
    f[n++] =
        (Setting){general, "reset", item ? L"Use schedule defaults" : L"Reset to original defaults", CHECK_BOX};
    EACH (all, i) {
        Json *c = at(all, i), *opt = push(sort, node(OBJECT));
        setstr(opt, "id", text(c, "key"));
        setstr(opt, "label", text(c, "label"));
        if (mark_key(text(c, "key")))
            marks = true;
    }
    if (marks) {
        setbool(draft, "custom", get(spec, "prefix") || get(spec, "start"));
        f[n++] = (Setting){L"Numbering", "custom", L"Use custom numbers", CHECK_BOX};
        f[n++] = (Setting){L"Numbering", "spec.prefix", L"Prefix", LABEL};
        f[n++] = (Setting){L"Numbering", "spec.start", L"First number", INTEGER, 1, 0, 1000000};
        f[n++] = (Setting){L"Numbering", "spec.leadingZero", L"Leading zero", CHECK_BOX};
    }
    if (item) {
        Json *display = put(draft, "display", node(OBJECT));
        const char *props[] = {"w", "wrap", "fontSize", "showTitle", "width", "size", "rowFrom", "rowTo"};
        for (int i = 0; i < COUNT(props); i++)
            if (get(item, props[i]))
                put(display, props[i], copy(get(item, props[i])));
        f[n++] = (Setting){L"Placement", "display.showTitle", L"Show title", CHECK_BOX, 1};
        if (on_sheet) {
            f[n++] = (Setting){L"Placement", "display.fontSize", L"Character height", PAPER_HEIGHT, 9, 4, 144};
            f[n++] = (Setting){L"Placement", "display.w", L"Table width", PAPER_LENGTH, 8, .1, 240};
            f[n++] =
                (Setting){L"Placement", "display.wrap", L"Wrap at height (0 off)", PAPER_LENGTH, 0, 0, 240};
            f[n++] = (Setting){L"Placement",     "display.rowFrom", L"Skip first rows", INTEGER, 0, 0,
                               MAX_SCHEDULE_ROWS};
            f[n++] = (Setting){L"Placement",     "display.rowTo", L"Last row (0 to end)", INTEGER, 0, 0,
                               MAX_SCHEDULE_ROWS};
        } else {
            f[n++] = (Setting){L"Placement", "display.size", L"Text height", POSITIVE, 6, .125, 480};
            f[n++] =
                (Setting){L"Placement", "display.width", L"Width (0 for automatic)", DISTANCE, 0, 0, 1000000};
        }
    }
    ColumnField *fields = resize(NULL, sizeof(ColumnField) * MAX_COLUMNS);
    EACH (all, i) {
        ColumnField *a = fields + i;
        Json *col = at(all, i);
        const char *name = text(col, "key");
        a->position = 0;
        EACH (shown, j)
            if (is(at(shown, j), "key", name))
                a->position = j + 1;
        wide(a->title, COUNT(a->title), text(col, "label"));
        snprintf(a->order, sizeof a->order, "order%d", i);
        snprintf(a->label, sizeof a->label, "label%d", i);
        snprintf(a->total, sizeof a->total, "total%d", i);
        setnum(draft, a->order, a->position);
        setstr(draft, a->label,
               *text(get(spec, "labels"), name) ? text(get(spec, "labels"), name) : text(col, "label"));
        setbool(draft, a->total,
                get(spec, "totals") ? contains(get(spec, "totals"), name) : flag(col, "total"));
        f[n++] = (Setting){L"Order (0 hides a column)", a->order, a->title, INTEGER, 0, 0, count(all)};
    }
    EACH (all, i)
        f[n++] = (Setting){L"Column headings", fields[i].label, fields[i].title, LABEL};
    EACH (all, i)
        f[n++] = (Setting){L"Calculate totals", fields[i].total, fields[i].title, CHECK_BOX};
    Inspector ui = {L"Schedule Specification", draft, f, n, h};
    uint64_t before = json_stamp(0, draft);
    bool ok = inspect_settings(&ui) && before != json_stamp(0, draft);
    spec = get(draft, "spec");
    if (ok && !flag(draft, "reset")) {
        if (get(spec, "title"))
            set_heading(spec, "title", text(spec, "title"), "");
        Json *cols = put(spec, "columns", node(ARRAY)), *labels = put(spec, "labels", node(OBJECT)),
             *totals = put(spec, "totals", node(ARRAY));
        for (int pos = 1; pos <= count(all); pos++)
            EACH (all, i) {
                if (num(draft, fields[i].order) == pos)
                    push(cols, string_value(text(at(all, i), "key")));
            }
        EACH (all, i) {
            Json *c = at(all, i);
            const char *name = text(c, "key"), *label = text(draft, fields[i].label);
            if (*label && !is(c, "label", label))
                set_heading(labels, name, label, NULL);
            if (flag(draft, fields[i].total))
                push(totals, string_value(name));
        }
        if (!count(cols)) {
            if (!spec_result(false))
                native_prompt(h, L"Keep at least one column visible.", L"Schedule Specification",
                              MB_ICONWARNING);
            ok = false;
        }
        if (!is(filters, "floors", text(draft, "floors")))
            store_filter(spec, "floors", text(draft, "floors"));
        if (!is(filters, "rooms", text(draft, "rooms")))
            store_filter(spec, "rooms", text(draft, "rooms"));
        if (!flag(draft, "custom")) {
            unset(spec, "start");
            unset(spec, "prefix");
            unset(spec, "leadingZero");
        } else if (!get(spec, "start"))
            setnum(spec, "start", 1);
    }
    if (ok) {
        *sum = flag(draft, "sum");
        Json *dest = item ? item : ensure(p, "scheduleSpecs", OBJECT);
        const char *field = item ? "spec" : key;
        if (flag(draft, "reset"))
            unset(dest, field);
        else
            put(dest, field, copy(spec));
        if (item) {
            merge_fields(item, get(draft, "display"));
            if (num(item, "rowTo") <= 0)
                unset(item, "rowTo");
            if (!on_sheet && num(item, "width") <= 0)
                unset(item, "width");
            setbool(item, "sumSimilar", *sum);
            if (on_sheet) {
                Json *t = schedule_content(p, item);
                setstr(item, "title", text(t, "title"));
                setnum(item, "h", schedule_dimensions(t, item, true).y);
            }
        } else
            changed(true);
    }
    free(fields);
    drop(shown);
    drop(all);
    drop(rows);
    drop(sort);
    drop(filters);
    drop(draft);
    return ok;
}
bool schedule_specification(Json *o) {
    if (!get(o, "scheduleId") || !get(o, "at"))
        return false;
    bool sum = flag(o, "sumSimilar");
    if (schedule_options(app.main, o, text(o, "scheduleId"), &sum))
        changed(true);
    return true;
}
const char *choose_schedule(HWND h, bool *sum) {
    Json *s = get(app.lib.data, "schedules"), *rows = node(ARRAY), *draft = node(OBJECT);
    EACH (s, i)
        setstr(list_row(rows, text(at(s, i), "title"), NULL), "id", id(at(s, i)));
    setstr(draft, "schedule", id(at(s, 0)));
    setbool(draft, "sum", *sum);
    const Setting fields[] = {{L"Schedule", "schedule", L"Schedule", CHOICE, 0, 0, 0, NULL, rows},
                              {L"Schedule", "sum", L"Sum similar rows", CHECK_BOX},
                              {L"Schedule", "note", L"Page flow", READ_FIELD, 0, 0, 0,
                               "Long schedules wrap into columns and continue on the next page."}};
    Inspector ui = {L"Add Schedule", draft, fields, COUNT(fields), h};
    Json *def = inspect_settings(&ui) ? find_id(s, text(draft, "schedule")) : NULL;
    if (def)
        *sum = flag(draft, "sum");
    drop(draft);
    drop(rows);
    return def ? id(def) : NULL;
}

typedef struct {
    Json *table;
    int index;
    DialogLayout layout;
    Json *sources, *locate;
} ScheduleDialog;
static bool summed[64];
static const char *dialog_key(ScheduleDialog *e) {
    return id(at(get(app.lib.data, "schedules"), e->index));
}
static void show_schedule(HWND h, ScheduleDialog *e) {
    HWND view = GetDlgItem(h, 16);
    SendMessageW(view, WM_SETREDRAW, FALSE, 0);
    ListView_DeleteAllItems(view);
    while (Header_GetItemCount(ListView_GetHeader(view)) > 0)
        if (!ListView_DeleteColumn(view, 0))
            break;
    if (e->index >= 0) {
        drop(e->table);
        e->table = schedule_table(plan(), dialog_key(e), NULL, summed[e->index]);
        CheckDlgButton(h, 11, summed[e->index] ? BST_CHECKED : BST_UNCHECKED);
    }
    Json *table = e->table;
    Json *cols = get(table, "columns"), *rows = get(table, "rows"), *totals = get(table, "totals");
    wchar_t title[512], value[4096];
    wide_label(title, COUNT(title), text(table, "title"));
    swprintf(value, COUNT(value), e->index < 0 ? L"%ls" : L"Schedules - %ls", title);
    SetWindowTextW(h, value);
    bool headings = option(table, "headings", true);
    LONG_PTR style = GetWindowLongPtrW(view, GWL_STYLE);
    SetWindowLongPtrW(view, GWL_STYLE,
                      headings ? (style & ~(LONG_PTR)LVS_NOCOLUMNHEADER) : (style | LVS_NOCOLUMNHEADER));
    SetWindowPos(view, NULL, 0, 0, 0, 0,
                 SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_FRAMECHANGED);
    EACH (cols, j) {
        Json *c = at(cols, j);
        wide_label(value, COUNT(value), text(c, "label"));
        double width = paper_text_width(text(c, "label"), true, false) * 14 + 26;
        EACH (rows, i)
            width = fmax(width, paper_text_width(str(at(at(rows, i), j)), false, false) * 13 + 22);
        if (totals)
            width = fmax(width, paper_text_width(str(at(totals, j)), true, false) * 13 + 22);
        LVCOLUMNW col = {.mask = LVCF_TEXT | LVCF_WIDTH | LVCF_FMT,
                         .pszText = value,
                         .cx = (int)clamp(width, 60, 540),
                         .fmt = is(c, "align", "right")    ? LVCFMT_RIGHT
                                : is(c, "align", "center") ? LVCFMT_CENTER
                                                           : LVCFMT_LEFT};
        ListView_InsertColumn(view, j, &col);
    }
    for (int i = 0; i < count(rows) + (totals != NULL); i++) {
        Json *r = i < count(rows) ? at(rows, i) : totals;
        EACH (cols, j) {
            wide_label(value, COUNT(value), str(at(r, j)));
            if (!j) {
                LVITEMW entry = {.mask = LVIF_TEXT, .iItem = i, .pszText = value};
                ListView_InsertItem(view, &entry);
            } else
                ListView_SetItemText(view, i, j, value);
        }
    }
    if (flag(table, "limited"))
        wcscpy(value, L"Incomplete schedule. Reduce the number of rows or columns.");
    else if (!count(rows))
        wcscpy(value, L"No items in this schedule.");
    else
        swprintf(value, COUNT(value), L"%d row%ls     %d columns", count(rows), count(rows) == 1 ? L"" : L"s",
                 count(cols));
    SetDlgItemTextW(h, 17, value);
    bool services = e->index >= 0 &&
                    (SAME(dialog_key(e), "hvac-schedule") || SAME(dialog_key(e), "plumbing-fixture-schedule"));
    ShowWindow(GetDlgItem(h, 21), services ? SW_SHOW : SW_HIDE);
    for (int i = 13; i <= 19; i++)
        if (i == 13 || i == 14 || i == 18 || i == 19)
            EnableWindow(GetDlgItem(h, i), !flag(table, "limited"));
    if (e->index >= 0)
        EnableWindow(GetDlgItem(h, 15), get(get(plan(), "scheduleSpecs"), dialog_key(e)) != NULL);
    EnableWindow(GetDlgItem(h, 20), !flag(table, "limited") && count(rows) > 0);
    SendMessageW(view, WM_SETREDRAW, TRUE, 0);
    InvalidateRect(view, NULL, TRUE);
}
static void export_schedule(HWND h, Json *table) {
    wchar_t *path = file_buffer();
    wide(path, 1024, text(table, "title"));
    for (wchar_t *p = path; *p; p++)
        if (wcschr(L"\\/:*?\"<>|", *p))
            *p = ' ';
    wcscat(path, L".csv");
    if (!select_file(path, true, L"csv", L"CSV files (*.csv)\0*.csv\0")) {
        free(path);
        return;
    }
    FileOutput out;
    FILE *f = begin_output(&out, path);
    bool ok = f && end_output(&out, schedule_csv(f, table));
    free(path);
    if (!ok)
        native_prompt(h, L"Could not write the complete schedule.", L"Schedules", MB_ICONWARNING);
}
static void print_schedule(HWND h, Json *t) {
    Json *cols = get(t, "columns"), *headers = node(ARRAY), *lines = copy(get(t, "rows"));
    EACH (cols, j)
        push(headers, string_value(option(t, "headings", true) ? text(at(cols, j), "label") : ""));
    if (get(t, "totals"))
        push(lines, copy(get(t, "totals")));
    wchar_t title[512];
    wide(title, COUNT(title), text(t, "title"));
    if (!print_table(h, title, headers, lines))
        native_prompt(h, L"Could not print the schedule.", L"Schedules", MB_ICONWARNING);
    drop(headers);
    drop(lines);
}
static bool send_schedule(HWND h, const char *key, bool sum) {
    Json *layout = get(plan(), "layout") ? copy(get(plan(), "layout")) : node(OBJECT);
    Json *a = get(layout, "sheets");
    int index = -1;
    if (count(a)) {
        Json *choices = node(ARRAY);
        list_row(choices, "New sheet", "Add pages at the end of the set");
        EACH (a, i) {
            Json *s = at(a, i);
            list_row(choices, text(s, "name"), text(s, "number"));
        }
        int which = choose_item(h, L"Send Schedule to Layout", choices, 0, L"Place");
        drop(choices);
        if (which < 0) {
            drop(layout);
            return false;
        }
        index = which - 1;
    }
    if (!schedule_on_sheets(layout, index, key, sum)) {
        drop(layout);
        native_prompt(h,
                      L"The schedule does not fit in this sheet set. Try a larger paper size or fewer columns.",
                      L"Schedules", MB_ICONWARNING);
        return false;
    }
    put(plan(), "layout", layout);
    changed(true);
    return true;
}
static void report_selection(HWND h, ScheduleDialog *e, int index, bool open) {
    if (!e->sources)
        return;
    Json *row = at(e->sources, index);
    e->locate = row ? find_id(get(plan(), "objects"), id(row)) : NULL;
    EnableWindow(GetDlgItem(h, 18), e->locate != NULL);
    if (open && e->locate)
        EndDialog(h, 18);
}
static INT_PTR CALLBACK schedule_dialog(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    ScheduleDialog *e = (ScheduleDialog *)GetWindowLongPtrW(h, DWLP_USER);
    if (msg == WM_INITDIALOG) {
        e = (ScheduleDialog *)lp;
        SetWindowLongPtrW(h, DWLP_USER, lp);
        static const DialogAnchor controls[] = {
            {12, MOVE_X},          {13, MOVE_X},          {14, MOVE_X},           {15, MOVE_X},
            {16, GROW_X | GROW_Y}, {17, GROW_X | MOVE_Y}, {20, MOVE_X | MOVE_Y},  {18, MOVE_X | MOVE_Y},
            {19, MOVE_X | MOVE_Y}, {21, MOVE_X | MOVE_Y}, {IDOK, MOVE_X | MOVE_Y}};
        init_dialog_layout(h, &e->layout, controls, COUNT(controls));
        HWND combo = GetDlgItem(h, 10), list = GetDlgItem(h, 16);
        ListView_SetExtendedListViewStyle(list, LVS_EX_FULLROWSELECT | LVS_EX_GRIDLINES | LVS_EX_DOUBLEBUFFER |
                                                    LVS_EX_LABELTIP);
        if (e->index < 0) {
            const int hidden[] = {10, 11, 12, 15, 18, 19};
            for (int k = 0; k < COUNT(hidden); k++)
                ShowWindow(GetDlgItem(h, hidden[k]), SW_HIDE);
            show_schedule(h, e);
            if (e->sources) {
                SetWindowLongPtrW(list, GWL_STYLE, GetWindowLongPtrW(list, GWL_STYLE) | LVS_SINGLESEL);
                SetDlgItemTextW(h, 18, L"Find in Plan");
                ShowWindow(GetDlgItem(h, 18), SW_SHOW);
                if (count(e->sources))
                    ListView_SetItemState(list, 0, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
                report_selection(h, e, ListView_GetNextItem(list, -1, LVNI_SELECTED), false);
            }
            SetFocus(list);
            return FALSE;
        }
        Json *defs = get(app.lib.data, "schedules");
        EACH (defs, i) {
            if (i >= COUNT(summed))
                break;
            wchar_t name[512];
            wide_label(name, COUNT(name), text(at(defs, i), "title"));
            ComboBox_AddString(combo, name);
        }
        ComboBox_SetCurSel(combo, e->index);
        show_schedule(h, e);
        return TRUE;
    }
    if (e && size_dialog(h, &e->layout, msg, wp, lp))
        return TRUE;
    if (e && e->sources && msg == WM_NOTIFY && wp == 16) {
        NMHDR *note = (NMHDR *)lp;
        if (note->code != LVN_ITEMCHANGED && note->code != NM_RETURN && note->code != NM_DBLCLK)
            return FALSE;
        int i = note->code == NM_DBLCLK ? ((NMITEMACTIVATE *)lp)->iItem
                                        : ListView_GetNextItem(note->hwndFrom, -1, LVNI_SELECTED);
        if (note->code != NM_DBLCLK || i >= 0)
            report_selection(h, e, i, note->code != LVN_ITEMCHANGED);
        return TRUE;
    }
    if (!e || msg != WM_COMMAND)
        return FALSE;
    int cmd = LOWORD(wp);
    if (e->sources && cmd == 18) {
        report_selection(h, e, ListView_GetNextItem(GetDlgItem(h, 16), -1, LVNI_SELECTED), true);
        return TRUE;
    }
    if (e->index < 0 && cmd != IDOK && cmd != IDCANCEL && cmd != 13 && cmd != 14 && cmd != 20)
        return FALSE;
    const char *key = e->index < 0 ? NULL : dialog_key(e);
    switch (cmd) {
    case 21: {
        Json *t = mep_schedule(plan(), NULL, SAME(key, "hvac-schedule"));
        ScheduleDialog detail = {t, -1};
        native_dialog(app.instance, MAKEINTRESOURCEW(210), h, schedule_dialog, (LPARAM)&detail);
        drop(t);
        return TRUE;
    }
    case 20: {
        char *tsv = report_tsv(e->table);
        if (!tsv || !copy_text(h, tsv))
            native_prompt(h, L"Could not copy the table.", L"Copy", MB_ICONWARNING);
        free(tsv);
        return TRUE;
    }
    case IDCANCEL:
    case IDOK:
        EndDialog(h, IDOK);
        return TRUE;
    case 10: {
        if (HIWORD(wp) != CBN_SELCHANGE)
            return FALSE;
        int index = ComboBox_GetCurSel(GetDlgItem(h, 10));
        if (index < 0 || index >= COUNT(summed))
            return FALSE;
        e->index = index;
        break;
    }
    case 11:
        summed[e->index] = IsDlgButtonChecked(h, 11) == BST_CHECKED;
        break;
    case 12:
        if (!schedule_options(h, NULL, key, &summed[e->index]))
            return TRUE;
        break;
    case 13:
        export_schedule(h, e->table);
        return TRUE;
    case 14:
        print_schedule(h, e->table);
        return TRUE;
    case 15:
        unset(get(plan(), "scheduleSpecs"), key);
        changed(true);
        break;
    case 18:
        EndDialog(h, 18);
        return TRUE;
    case 19:
        if (send_schedule(h, key, summed[e->index]))
            EndDialog(h, 19);
        return TRUE;
    default:
        return FALSE;
    }
    show_schedule(h, e);
    return TRUE;
}
void show_report(Json *t) {
    ScheduleDialog e = {t, -1};
    native_dialog(app.instance, MAKEINTRESOURCEW(210), app.main, schedule_dialog, (LPARAM)&e);
}
// Cabinet and fixture reports keep their original row order. Each row points
// to the first matching object, including when several cabinets share a row.
void object_report(const char *key) {
    bool limited = false;
    Json *rows = schedule_data(plan(), key, &limited), *spec = node(OBJECT);
    if (SAME(key, "cabinet-schedule"))
        push(ensure(spec, "totals", ARRAY), string_value("qty"));
    Json *table = schedule_build(plan(), schedule_definition(key), rows, spec, false);
    if (limited)
        setbool(table, "limited", true);
    drop(spec);
    ScheduleDialog e = {.table = table, .index = -1, .sources = rows};
    INT_PTR result = native_dialog(app.instance, MAKEINTRESOURCEW(210), app.main, schedule_dialog, (LPARAM)&e);
    if (result == 18 && e.locate) {
        Json *levels = get(plan(), "levels");
        EACH (levels, i)
            if (is(e.locate, "levelId", id(at(levels, i)))) {
                show_view(PLAN_VIEW);
                change_floor(i);
                set_tool(SELECT_TOOL);
                if (!item_locked(e.locate))
                    select_one(e.locate);
                app.center = xy(e.locate);
                update_ui();
                redraw();
                break;
            }
    }
    drop(table);
    drop(rows);
}
bool schedule_command(int cmd) {
    if (cmd < SCHEDULES || cmd > SCHED_NOTE)
        return false;
    static const char *const keys[] = {
        "", "door-schedule", "window-schedule", "room-finish-schedule", "wall-schedule", "note-schedule"};
    return open_schedule_key(keys[cmd - SCHEDULES]);
}
bool open_schedule_key(const char *key) {
    Json *defs = get(app.lib.data, "schedules");
    ScheduleDialog e = {0};
    EACH (defs, i)
        if (i < COUNT(summed) && is(at(defs, i), "id", key))
            e.index = i;
    INT_PTR result = native_dialog(app.instance, MAKEINTRESOURCEW(210), app.main, schedule_dialog, (LPARAM)&e);
    drop(e.table);
    if (result == 18) {
        show_view(PLAN_VIEW);
        set_tool(SELECT_TOOL);
        Json *o = plan_schedule(plan(), level_id(), dialog_key(&e), summed[e.index]);
        if (!o) {
            notice(L"Cannot place another schedule in this plan.");
            return true;
        }
        select_one(o);
        changed(true);
        if (app.sel) {
            zoom_to_selection();
            redraw();
        }
    } else if (result == 19)
        sheet_editor();
    return true;
}
