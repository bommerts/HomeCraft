#include "desktop.h"
#include <ctype.h>
#include <time.h>

/* Project snapshots are limited separately from the account price book.
   Both are explicit user saves. No snapshots are made by the autosave timer. */
enum { MAX_LISTS = 128, MAX_COST_ROWS = 4096, MAX_PRICE_FIELD = 4096 };
static const char *const number_keys[] = {"unitCost", "labor", "equipment", "markup", "waste"};
static const char *const info_keys[] = {"supplier", "manufacturer", "size", "sku", "notes"};
static const char *const cost_units[] = {"ea", "lf", "sf", "sy", "cy", "bf", "sq", "gal", "lb", "hr"};

static Json *selected_cost_room(void) {
    Json *tags = get(plan(), "roomTags");
    for (int i = 0; i < selection_count(); i++) {
        Json *o = selected_at(i);
        if (o && get(o, "at") && (automatic_room(o) || find_id(tags, id(o)) == o))
            return o;
    }
    return NULL;
}
Json *list_source(int cmd) {
    Json *src = node(OBJECT), *scope = put(src, "scope", node(OBJECT));
    setstr(src, "kind", "live");
    setstr(scope, "kind", "all");
    const char *label = "All floors";
    if (cmd == COST_FLOOR) {
        setstr(scope, "kind", "level");
        setstr(scope, "levelId", level_id());
        label = text(floor_data(), "name");
    } else if (cmd == COST_ROOM) {
        Json *tag = selected_cost_room();
        if (!tag) {
            drop(src);
            return NULL;
        }
        setstr(scope, "kind", "room");
        setstr(scope, "roomId", id(tag));
        if (automatic_room(tag)) {
            setstr(scope, "levelId", text(tag, "levelId"));
            setpt(scope, "at", pt(tag, "at"));
        }
        label = room_name(app.lib, plan(), tag);
    } else if (cmd == COST_SELECTED) {
        setstr(scope, "kind", "selection");
        Json *refs = put(scope, "refs", node(ARRAY));
        for (int i = 0; i < selection_count(); i++) {
            Json *o = selected_at(i);
            if (!*id(o) && o != get(plan(), "terrain"))
                continue;
            Json *ref = push(refs, node(OBJECT));
            const char *type = o == get(plan(), "terrain") ? "terrain" : entity_type(entity_group(plan(), o));
            setstr(ref, "type", type);
            setstr(ref, "id", *id(o) ? id(o) : "terrain");
            if (automatic_room(o)) {
                setstr(ref, "levelId", text(o, "levelId"));
                setpt(ref, "at", pt(o, "at"));
            }
        }
        if (!count(refs)) {
            drop(src);
            return NULL;
        }
        label = "Selected items";
    }
    setstr(src, "scopeLabel", label);
    setstr(src, "name", label);
    return src;
}

typedef struct {
    const char *id, *key, *label;
    int width;
    bool numeric, hidden;
} CostColumn;
static const CostColumn columns[] = {{"category", "category", "Category", 120},
                                     {"subcategory", "subcategory", "Subcategory", 120, false, true},
                                     {"floor", "floor", "Floor", 92},
                                     {"label", "label", "Label", 104, false, true},
                                     {"supplier", "supplier", "Supplier", 120, false, true},
                                     {"manufacturer", "manufacturer", "Manufacturer", 125, false, true},
                                     {"code", "code", "Code", 154},
                                     {"size", "size", "Size", 100, false, true},
                                     {"item", "description", "Description", 222},
                                     {"qty", "qty", "Count", 78, true},
                                     {"extra", "extra", "Extra", 74, true},
                                     {"unit", "unit", "Units", 48},
                                     {"unitCost", "unitCost", "Price", 88, true},
                                     {"markup", "markup", "Markup %", 78, true},
                                     {"labor", "labor", "Labor", 82, true},
                                     {"equipment", "equipment", "Equipment", 86, true, true},
                                     {"total", "subtotal", "Total", 98, true},
                                     {"notes", "notes", "Comment", 204},
                                     {"waste", "waste", "Waste %", 78, true, true}};
static int column_index(const char *key) {
    for (int i = 0; i < COUNT(columns); i++)
        if (SAME(columns[i].id, key))
            return i;
    return -1;
}
static bool show_column(Json *spec, int k) {
    Json *cols = get(spec, "columns"), *field = find_id(cols, columns[k].id);
    return field ? option(field, "visible", true) : !count(cols) && !columns[k].hidden;
}
static int shown_columns(Json *spec, int order[COUNT(columns)], bool exporting) {
    Json *cols = get(spec, "columns");
    bool seen[COUNT(columns)] = {0};
    int n = 0;
    if (exporting) {
        order[n++] = 0;
        seen[0] = true;
    }
    EACH (cols, i) {
        int k = column_index(id(at(cols, i)));
        if (k >= 0 && !seen[k] && option(at(cols, i), "visible", true)) {
            order[n++] = k;
            seen[k] = true;
        }
    }
    if (!count(cols))
        for (int k = 0; k < COUNT(columns); k++)
            if (!seen[k] && !columns[k].hidden)
                order[n++] = k;
    if (!n)
        order[n++] = column_index("item");
    return n;
}
static const char *item_text(Json *r, const char *key) {
    if (SAME(key, "code") && !flag(r, "_master") && *text(r, "sku"))
        return text(r, "sku");
    return text(r, key);
}
static bool has_word(const char *s, const char *word, size_t n) {
    for (; *s; s++)
        if (!_strnicmp(s, word, n))
            return true;
    return false;
}
static bool matches(Json *r, const char *query) {
    while (query && *query) {
        query += strspn(query, " \t\r\n");
        size_t n = strcspn(query, " \t\r\n");
        if (!n)
            break;
        bool hit = false;
        EACH (r, k) {
            Json *v = at(r, k);
            if (v->kind == STRING && has_word(str(v), query, n)) {
                hit = true;
                break;
            }
        }
        if (!hit)
            return false;
        query += n;
    }
    return true;
}
typedef struct {
    int k;
    bool reverse;
} SortCost;
static int cost_floor(Json *row) {
    Json *levels = get(plan(), "levels");
    const char *key = text(row, "levelId");
    if (!*key)
        key = text(row, "_firstLevel");
    EACH (levels, i)
        if (*key ? is(at(levels, i), "id", key) : is(at(levels, i), "name", text(row, "floor")))
            return i;
    return count(levels);
}
static int cost_category_order(const char *a, const char *b) {
    if (!_stricmp(a, b))
        return 0;
    for (int i = 0; cost_category(i); i++) {
        if (!_stricmp(cost_category(i), a))
            return -1;
        if (!_stricmp(cost_category(i), b))
            return 1;
    }
    return _stricmp(a, b);
}
static int compare_group(const void *x, const void *y) {
    return cost_category_order(id(*(Json *const *)x), id(*(Json *const *)y));
}
static int __cdecl compare_cost(void *context, const void *x, const void *y) {
    const SortCost *sort = context;
    Json *a = *(Json *const *)x, *b = *(Json *const *)y;
    if (sort->k >= 0) {
        CostColumn c = columns[sort->k];
        double diff = 0;
        if (SAME(c.key, "floor"))
            diff = cost_floor(a) - cost_floor(b);
        else if (SAME(c.key, "category"))
            diff = cost_category_order(text(a, c.key), text(b, c.key));
        if (!diff)
            diff =
                c.numeric ? num(a, c.key) - num(b, c.key) : _stricmp(item_text(a, c.key), item_text(b, c.key));
        if (diff)
            return (sort->reverse ? -1 : 1) * (diff < 0 ? -1 : 1);
    }
    if (!flag(a, "_master")) {
        int diff = cost_category_order(text(a, "category"), text(b, "category"));
        if (!diff)
            diff = (get(a, "manualIndex") != NULL) - (get(b, "manualIndex") != NULL);
        if (!diff)
            diff = _stricmp(text(a, "description"), text(b, "description"));
        if (!diff)
            diff = cost_floor(a) - cost_floor(b);
        if (!diff)
            diff = _stricmp(text(a, "notes"), text(b, "notes"));
        if (diff)
            return diff;
    }
    return (int)num(a, "rowIndex") - (int)num(b, "rowIndex");
}
static bool hidden_category(Json *spec, const char *category) {
    Json *hidden = get(spec, "hiddenCategories");
    EACH (hidden, i)
        if (SAME(str(at(hidden, i)), category))
            return true;
    return false;
}
static Json *filtered_materials(Json *raw, Json *spec, const char *query, const char *sort, bool reverse,
                                bool exporting, bool snapshot) {
    Json *out = node(OBJECT), *shown = put(out, "rows", node(ARRAY)), *rows = get(raw, "rows");
    if (flag(raw, "limited"))
        setbool(out, "limited", true);
    const char *filter = text(spec, "supplier");
    const char *keys[] = {"extra", "markup", "labor", "equipment"};
    bool disabled[COUNT(keys)];
    for (int k = 0; k < COUNT(keys); k++)
        disabled[k] = !snapshot && !show_column(spec, column_index(keys[k]));
    EACH (rows, i) {
        Json *r = at(rows, i);
        if ((!exporting && hidden_category(spec, text(r, "category"))) || !matches(r, query))
            continue;
        if (*filter &&
            (SAME(filter, "#none") ? *text(r, "supplier") != 0 : _stricmp(text(r, "supplier"), filter) != 0))
            continue;
        Json *item = push(shown, copy(r));
        setnum(item, "rowIndex", i);
        if (flag(r, "_master"))
            continue;
        for (int k = 0; k < COUNT(keys); k++)
            if (disabled[k])
                setnum(item, keys[k], 0);
        line_amounts(item);
    }
    SortCost order = {column_index(sort ? sort : ""), reverse};
    if (count(shown) > 1 && (order.k >= 0 || !flag(at(shown, 0), "_master")))
        qsort_s(shown->child, (size_t)count(shown), sizeof(Json *), compare_cost, &order);
    setnum(out, "hidden", count(rows) - count(shown));
    list_summary(out, num(raw, "taxRate"));
    return out;
}
Json *materials_view(Json *raw, Json *spec, const char *query, const char *sort, bool reverse) {
    return filtered_materials(raw, spec, query, sort, reverse, false, false);
}
static void move_fields(Json *dest, Json *src, const char *const *fields, int n) {
    for (int i = 0; i < n; i++) {
        Json *v = get(src, fields[i]);
        if (v && (v->kind == NUMBER || *str(v)))
            put(dest, fields[i], copy(v));
    }
}
static void save_line(Json *dest, Json *r) {
    const char *keys[] = {"category",     "subcategory", "floor", "label",     "supplier",
                          "manufacturer", "size",        "qty",   "extra",     "unit",
                          "unitCost",     "markup",      "labor", "equipment", "notes"};
    move_fields(dest, r, keys, COUNT(keys));
    setstr(dest, "item", text(r, "description"));
    setstr(dest, "code", item_text(r, "code"));
}
Json *store_list(Json *p, Json *src, Json *report, const char *name) {
    Json *lists = get(p, "materialsLists");
    if (!name || !*name || !get(src, "scope") || count(lists) >= MAX_LISTS || (lists && lists->kind != ARRAY) ||
        flag(report, "limited") || count(get(report, "rows")) > MAX_COST_ROWS)
        return NULL;
    EACH (lists, i)
        if (!_stricmp(text(at(lists, i), "name"), name))
            return NULL;
    Json *dest = create(p, "materialsLists", NULL);
    setstr(dest, "name", name);
    setstr(dest, "kind", report ? "report" : "live");
    setstr(dest, "scopeLabel", text(src, "scopeLabel"));
    put(dest, "scope", copy(get(src, "scope")));
    if (get(src, "spec"))
        put(dest, "spec", copy(get(src, "spec")));
    SYSTEMTIME now;
    char timestamp[48];
    GetSystemTime(&now);
    snprintf(timestamp, sizeof timestamp, "%04u-%02u-%02uT%02u:%02u:%02u.%03uZ", now.wYear, now.wMonth,
             now.wDay, now.wHour, now.wMinute, now.wSecond, now.wMilliseconds);
    setstr(dest, "created", timestamp);
    if (report) {
        Json *rows = get(report, "rows");
        put(dest, "rows", node(ARRAY));
        EACH (rows, i)
            save_line(create(dest, "rows", NULL), at(rows, i));
    }
    return dest;
}
static bool safe_code(const char *code) {
    return *code && strlen(code) < MAX_PRICE_FIELD && !SAME(code, "__proto__") && !SAME(code, "prototype") &&
           !SAME(code, "constructor");
}
static const char *master_key(Json *r, char buf[MAX_PRICE_FIELD]) {
    if (*text(r, "code"))
        return text(r, "code");
    const char *s = text(r, "description");
    while (isspace((unsigned char)*s))
        s++;
    size_t n = strlen(s);
    while (n && isspace((unsigned char)s[n - 1]))
        n--;
    if (!n || n >= MAX_PRICE_FIELD - 5)
        return "";
    memcpy(buf, "desc:", 5);
    for (size_t i = 0; i < n; i++)
        buf[i + 5] = (char)tolower((unsigned char)s[i]);
    buf[n + 5] = 0;
    return buf;
}
int transfer_costs(Json *p, Json *master, Json *rows, bool to_master) {
    if (!master || master->kind != OBJECT)
        return 0;
    int applied = 0;
    EACH (rows, i) {
        Json *r = at(rows, i);
        char buf[MAX_PRICE_FIELD];
        const char *key = master_key(r, buf);
        if (!safe_code(key))
            continue;
        Json *entry = get(master, key);
        if (to_master) {
            if (!entry && count(master) >= MAX_COST_ROWS)
                return -1;
            if (!entry)
                entry = ensure(master, key, OBJECT);
            const char *keys[] = {"description", "unit", "unitCost", "labor"};
            move_fields(entry, r, keys, COUNT(keys));
            move_fields(entry, r, info_keys, COUNT(info_keys));
            if (num(r, "equipment"))
                setnum(entry, "equipment", num(r, "equipment"));
            if (get(r, "reportIndex") || get(r, "manualIndex") ||
                get(get(get(p, "costs"), text(r, "overrideKey")), "markup"))
                setnum(entry, "markup", num(r, "markup"));
        } else {
            if (get(r, "reportIndex"))
                continue;
            if (!entry)
                entry = get(master, text(r, "masterKey"));
            if (!entry)
                continue;
            bool manual = get(r, "manualIndex") != NULL;
            Json *dest =
                manual ? at(get(p, "materialsListRows"), (int)clamp(num(r, "manualIndex"), 0, MAX_COST_ROWS))
                       : ensure(ensure(p, "costs", OBJECT), key, OBJECT);
            if (!dest)
                continue;
            move_fields(dest, entry, number_keys, manual ? COUNT(number_keys) - 1 : COUNT(number_keys));
            move_fields(dest, entry, info_keys, COUNT(info_keys));
            if (manual && get(dest, "sku")) {
                if (!*text(dest, "code"))
                    setstr(dest, "code", text(dest, "sku"));
                unset(dest, "sku");
            }
        }
        applied++;
    }
    return applied;
}

static const char *const price_columns[] = {"code",      "description", "unit",  "unitCost", "labor",
                                            "equipment", "markup",      "waste", "supplier", "manufacturer",
                                            "notes",     "size",        "sku"};
bool write_price_list(FILE *f, Json *prices) {
    if (count(prices) > MAX_COST_ROWS)
        return false;
    fputs("\xef\xbb\xbf", f);
    for (int i = 0; i < COUNT(price_columns); i++)
        fprintf(f, "%s%s", i ? "," : "", price_columns[i]);
    fputs("\r\n", f);
    EACH (prices, i) {
        Json *item = at(prices, i);
        if (!item->key || !safe_code(item->key))
            continue;
        csv_cell(f, item->key);
        for (int k = 1; k < COUNT(price_columns); k++) {
            fputc(',', f);
            Json *v = get(item, price_columns[k]);
            if (v && v->kind == NUMBER)
                fprintf(f, "%.15g", v->number);
            else
                csv_cell(f, str(v));
        }
        fputs("\r\n", f);
    }
    return !ferror(f);
}
static const char *unit_name(const char *value) {
    for (int i = 0; i < COUNT(cost_units); i++)
        if (!_stricmp(cost_units[i], value))
            return cost_units[i];
    static const char *const aliases[][2] = {
        {"each", "ea"},   {"pc", "ea"},      {"pcs", "ea"},      {"piece", "ea"}, {"sq ft", "sf"},
        {"sqft", "sf"},   {"ft2", "sf"},     {"lin ft", "lf"},   {"ft", "lf"},    {"sq yd", "sy"},
        {"cu yd", "cy"},  {"gallon", "gal"}, {"gallons", "gal"}, {"hour", "hr"},  {"hours", "hr"},
        {"square", "sq"}, {"squares", "sq"}};
    for (int i = 0; i < COUNT(aliases); i++)
        if (!_stricmp(value, aliases[i][0]))
            return aliases[i][1];
    return NULL;
}
static int map_field(const char *s) {
    for (int i = 0; i < COUNT(price_columns); i++)
        if (!_stricmp(price_columns[i], s))
            return i;
    static const struct {
        const char *text;
        int index;
    } alias[] = {{"item code", 0},  {"desc", 1},       {"item", 1},           {"name", 1},
                 {"uom", 2},        {"units", 2},      {"unit cost", 3},      {"price", 3},
                 {"price/unit", 3}, {"cost", 3},       {"material", 3},       {"labour", 4},
                 {"labor/unit", 4}, {"labor cost", 4}, {"equipment cost", 5}, {"markup %", 6},
                 {"% markup", 6},   {"waste %", 7},    {"extra %", 7},        {"vendor", 8},
                 {"brand", 9},      {"note", 10},      {"comment", 10}};
    for (int i = 0; i < COUNT(alias); i++)
        if (!_stricmp(alias[i].text, s))
            return alias[i].index;
    return -1;
}
static char *clean_cell(char *s) {
    while (isspace((unsigned char)*s))
        s++;
    size_t n = strlen(s);
    while (n && isspace((unsigned char)s[n - 1]))
        s[--n] = 0;
    return *s == '\'' && s[1] && strchr("=+-@'\t\r", s[1]) ? s + 1 : s;
}
/* Parse one record at a time. A newline within a quoted supplier or comment
   is text. Unterminated records invalidate the entire import. */
Json *read_price_list(FILE *f, int *skipped) {
    *skipped = 0;
    if (fseek(f, 0, SEEK_END))
        return NULL;
    long n = ftell(f);
    if (n <= 0 || n > 4 * 1024 * 1024 || fseek(f, 0, SEEK_SET))
        return NULL;
    char *data = resize(NULL, (size_t)n + 2);
    if (fread(data, 1, (size_t)n, f) != (size_t)n || memchr(data, 0, (size_t)n) ||
        !MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, data, (int)n, NULL, 0)) {
        free(data);
        return NULL;
    }
    data[n] = '\n';
    data[n + 1] = 0;
    const char *input = data + (!strncmp(data, "\xef\xbb\xbf", 3) ? 3 : 0);
    char delimiter = ',';
    bool quoted = false;
    for (const char *s = input; *s && *s != '\n' && *s != '\r'; s++) {
        if (*s == '"')
            quoted = !quoted;
        if (!quoted && (*s == ',' || *s == '\t' || *s == ';')) {
            delimiter = *s;
            break;
        }
    }
    Json *master = node(OBJECT);
    bool first = true;
    int map[64];
    for (int k = 0; k < COUNT(map); k++)
        map[k] = k < 5 ? k : k == 5 ? 6 : k == 6 ? 7 : k == 7 ? 10 : -1;
    char *row = data;
    while (*input) {
        char *cells[64] = {0}, *write = row;
        int cols = 0;
        bool any = false;
        for (;;) {
            if (cols >= COUNT(cells))
                goto fail;
            char *begin = write;
            quoted = *input == '"';
            if (quoted)
                input++;
            while (*input) {
                if (quoted && *input == '"') {
                    input++;
                    if (*input != '"') {
                        quoted = false;
                        break;
                    }
                } else if (!quoted && (*input == '\r' || *input == '\n' || *input == delimiter))
                    break;
                if (write - begin >= MAX_PRICE_FIELD - 1)
                    goto fail;
                *write++ = *input++;
            }
            if (quoted)
                goto fail;
            while (*input == ' ' || (*input == '\t' && delimiter != '\t'))
                input++;
            char end = *input;
            if (end)
                input++;
            *write++ = 0;
            cells[cols] = clean_cell(begin);
            any |= cells[cols++][0] != 0;
            if (end == delimiter)
                continue;
            if (end == '\r' && *input == '\n')
                input++;
            if (end && end != '\n' && end != '\r')
                goto fail;
            break;
        }
        if (!any)
            continue;
        if (first) {
            bool header = false, sku = false;
            for (int i = 0; i < cols; i++) {
                int k = map_field(cells[i]);
                header |= k == 0;
                sku |= k == 12;
            }
            first = false;
            if (header || sku) {
                for (int i = 0; i < COUNT(map); i++) {
                    map[i] = i < cols ? map_field(cells[i]) : -1;
                    if (!header && map[i] == 12)
                        map[i] = 0;
                }
                continue;
            }
        }
        const char *code = "";
        Json *entry = node(OBJECT);
        bool value = false;
        for (int i = 0; i < cols; i++) {
            char *s = cells[i];
            int k = map[i];
            if (!*s || k < 0)
                continue;
            const char *key = price_columns[k];
            if (!k)
                code = s;
            else if (k == 2) {
                const char *unit = unit_name(s);
                if (unit)
                    setstr(entry, "unit", unit);
            } else if (k >= 3 && k <= 7) {
                char *out = s;
                for (char *p = s; *p; p++)
                    if (!strchr("$,% \t\r\n", *p))
                        *out++ = *p;
                *out = 0;
                double number0 = strtod(s, &out);
                if (out != s && !*out && isfinite(number0)) {
                    setnum(entry, key, number0);
                    value = true;
                }
            } else {
                setstr(entry, key, s);
                value |= k != 1;
            }
        }
        if (!safe_code(code) || !value) {
            drop(entry);
            (*skipped)++;
            continue;
        }
        if (count(master) >= MAX_COST_ROWS && !get(master, code)) {
            drop(entry);
            goto fail;
        }
        put(master, code, entry);
    }
    free(data);
    return master;
fail:
    free(data);
    drop(master);
    return NULL;
}

static const char *display_unit(Json *row, bool metric, double *factor) {
    const char *s = text(row, "unit");
    static const struct {
        const char *unit, *metric;
        double scale;
    } map[] = {{"lf", "m", .3048},       {"sf", "m²", .09290304},   {"sy", "m²", .83612736},
               {"cy", "m³", .764554858}, {"gal", "L", 3.785411784}, {"lb", "kg", .45359237}};
    if (metric)
        for (int k = 0; k < COUNT(map); k++)
            if (SAME(s, map[k].unit)) {
                *factor = map[k].scale;
                return map[k].metric;
            }
    *factor = 1;
    return s;
}
static bool money_field(const char *key) {
    return SAME(key, "subtotal") || SAME(key, "unitCost") || SAME(key, "equipment") || SAME(key, "labor");
}
static double field_number(Json *r, const char *key, double factor) {
    double n = num(r, key);
    if (SAME(key, "extra") || SAME(key, "qty"))
        return n * factor;
    return money_field(key) && !SAME(key, "subtotal") ? n / factor : n;
}
static const char *cell_string(Json *r, CostColumn col, bool metric, char buf[96]) {
    double factor;
    const char *unit = display_unit(r, metric, &factor);
    if (SAME(col.key, "unit"))
        return unit;
    if (!col.numeric)
        return item_text(r, col.key);
    if (flag(r, "_master") && !get(r, col.key))
        return "";
    if (SAME(col.key, "unitCost") && flag(r, "missing"))
        return "Missing";
    double x = field_number(r, col.key, factor);
    snprintf(buf, 96, money_field(col.key) ? "$%.2f" : "%.8g", x);
    return buf;
}
static int index_of(int *order, int n, const char *key) {
    for (int i = 0; i < n; i++)
        if (SAME(columns[order[i]].id, key))
            return i + 1;
    return 0;
}
static void row_formula(int *order, int n, char out[256]) {
    int qty = index_of(order, n, "qty"), price = index_of(order, n, "unitCost");
    if (!qty || !price)
        return;
    const char *keys[] = {"extra", "markup", "labor", "equipment"};
    char ref[4][32] = {0};
    for (int i = 0; i < COUNT(keys); i++) {
        int k = index_of(order, n, keys[i]);
        if (k)
            snprintf(ref[i], 32, "RC%d", k);
        else
            strcpy(ref[i], "0");
    }
    snprintf(out, 256, "=(RC%d+%s)*(RC%d*(1+%s/100)+%s+%s)", qty, ref[0], price, ref[1], ref[2], ref[3]);
}
static void summary_formula(int *order, int n, int last, int k, int lines, double tax, char out[512]) {
    if (k == 5) {
        snprintf(out, 512, "=SUM(R[-%d]C:R[-1]C)", lines);
        return;
    }
    if (k == 4) {
        snprintf(out, 512, "=R[-%d]C*%.10g/100", lines, tax);
        return;
    }
    const char *rates[] = {"unitCost", "markup", "labor", "equipment"};
    int qty = index_of(order, n, "qty"), extra = index_of(order, n, "extra"),
        rate = index_of(order, n, rates[k]), price = index_of(order, n, "unitCost");
    if (!qty || (!price && k < 2))
        return;
    if (!rate || last < 2) {
        strcpy(out, "=0");
        return;
    }
    char product[96] = {0}, rest[192] = {0};
    if (k == 1)
        snprintf(product, sizeof product, "R2C%d:R%dC%d,", price, last, price);
    if (extra)
        snprintf(rest, sizeof rest, "+SUMPRODUCT(R2C%d:R%dC%d,%sR2C%d:R%dC%d)", extra, last, extra, product,
                 rate, last, rate);
    snprintf(out, 512, "=(SUMPRODUCT(R2C%d:R%dC%d,%sR2C%d:R%dC%d)%s)%s", qty, last, qty, product, rate, last,
             rate, rest, k == 1 ? "/100" : "");
}

static const char *const summary_keys[] = {"material",        "markupAmount", "laborAmount",
                                           "equipmentAmount", "tax",          "total"};
static const char *const summary_labels[] = {"Materials", "Markup",           "Labor",
                                             "Equipment", "Tax on materials", "Grand total (USD)"};
typedef struct {
    Json *row;
    int group, index;
} ExportItem;
static int compare_export(const void *a0, const void *b0) {
    const ExportItem *a = a0, *b = b0;
    return a->group == b->group ? a->index - b->index : a->group - b->group;
}
static ExportItem *export_items(Json *rows, bool groups) {
    if (!count(rows))
        return NULL;
    ExportItem *out = resize(NULL, (size_t)count(rows) * sizeof *out);
    Json *seen = node(OBJECT);
    EACH (rows, i) {
        Json *r = at(rows, i);
        const char *name = text(r, "category");
        if (groups && !get(seen, name))
            setnum(seen, name, count(seen));
        out[i] = (ExportItem){r, (int)num(seen, name), i};
    }
    if (count(seen) > 1)
        qsort(out, (size_t)count(rows), sizeof *out, compare_export);
    drop(seen);
    return out;
}
static void cost_total(TableWriter *t, int label, int amount, const char *name, double value,
                       const char *formula) {
    for (int i = 0; i < t->count; i++) {
        if (i == amount)
            table_number(t, value, true, formula);
        else
            table_text(t, i == label ? name : "");
    }
    table_end_row(t);
}
static bool include_summary(int k, int *order, int n, Json *report) {
    if (k == 3)
        return index_of(order, n, "equipment") > 0;
    if (k == 4)
        return num(report, "taxRate") > 0;
    return true;
}
static const char *cost_summary_label(Json *report, int k, char rate[80]) {
    if (k != 4)
        return summary_labels[k];
    snprintf(rate, 80, "Sales tax (%g%% of materials)", num(report, "taxRate"));
    return rate;
}
bool write_materials(FILE *f, Json *report, Json *spec, const char *title, const char *format) {
    if (!f || !report || flag(report, "limited"))
        return false;
    int order[COUNT(columns)], widths[COUNT(columns)];
    int n = shown_columns(spec, order, true);
    const char *labels[COUNT(columns)];
    for (int i = 0; i < n; i++) {
        labels[i] = columns[order[i]].label;
        widths[i] = columns[order[i]].width;
    }
    TableWriter t;
    start_table(&t, f, format, title, n, labels, widths);
    Json *rows = get(report, "rows");
    bool metric = units(plan()) >= MM, styled = t.excel || t.html;
    bool groups = styled && option(report, "group", true);
    int amount = index_of(order, n, "total") - 1, label = index_of(order, n, "item") - 1;
    if (amount < 0)
        amount = n - 1;
    if (label < 0 || label == amount)
        label = 0;
    ExportItem *items = export_items(rows, groups);
    char line[256] = {0};
    row_formula(order, n, line);
    int first = 0;
    double subtotal = 0;
    EACH (rows, i) {
        Json *r = items[i].row;
        double factor;
        const char *unit = display_unit(r, metric, &factor);
        const char *cat = groups ? text(r, "category") : "All items";
        if (styled && i == first)
            table_heading(&t, cat);
        for (int j = 0; j < n; j++) {
            CostColumn c = columns[order[j]];
            if (c.numeric)
                table_number(&t, field_number(r, c.key, factor), money_field(c.key),
                             SAME(c.id, "total") ? line : NULL);
            else
                table_text(&t, SAME(c.id, "unit") ? unit : item_text(r, c.key));
        }
        table_end_row(&t);
        subtotal += num(r, "subtotal");
        if (i + 1 == count(rows) || items[i].group != items[i + 1].group) {
            if (styled && index_of(order, n, "total")) {
                char formula[80], caption[512];
                snprintf(formula, sizeof formula, "=SUM(R[-%d]C:R[-1]C)", i + 1 - first);
                snprintf(caption, sizeof caption, "%s subtotal", cat);
                cost_total(&t, label, amount, caption, subtotal, formula);
            }
            first = i + 1;
            subtotal = 0;
        }
    }
    free(items);
    int last = t.row, lines = 0;
    if (n > 1)
        for (int i = 0; i < COUNT(summary_keys); i++) {
            if (!include_summary(i, order, n, report))
                continue;
            char formula[512] = {0}, rate[80];
            summary_formula(order, n, last, i, lines++, num(report, "taxRate"), formula);
            cost_total(&t, label, amount, cost_summary_label(report, i, rate), num(report, summary_keys[i]),
                       formula);
        }
    return end_table(&t, "Quantities and prices are estimates. Review them before ordering.");
}
static void printed_amount(Json *lines, int column, const char *label, double total) {
    Json *line = push(lines, node(ARRAY));
    char buf[80];
    snprintf(buf, sizeof buf, "$%.2f", total);
    push(line, string_value(label));
    while (count(line) < column)
        push(line, string_value(""));
    push(line, string_value(buf));
}
static bool print_materials(HWND h, Json *report, Json *spec, const wchar_t *title) {
    if (!report || flag(report, "limited"))
        return false;
    Json *headers = node(ARRAY), *lines = node(ARRAY), *rows = get(report, "rows");
    int order[COUNT(columns)], n = shown_columns(spec, order, true);
    for (int i = 0; i < n; i++)
        push(headers, string_value(columns[order[i]].label));
    bool metric = units(plan()) >= MM, groups = option(report, "group", true);
    ExportItem *items = export_items(rows, groups);
    int column = index_of(order, n, "total") - 1;
    double subtotal = 0;
    EACH (rows, i) {
        Json *line = push(lines, node(ARRAY));
        Json *row = items[i].row;
        for (int j = 0; j < n; j++) {
            char buf[96];
            push(line, string_value(cell_string(row, columns[order[j]], metric, buf)));
        }
        subtotal += num(row, "subtotal");
        if (column > 0 && (i + 1 == count(rows) || items[i].group != items[i + 1].group)) {
            char label[512];
            snprintf(label, sizeof label, "%s subtotal", groups ? text(row, "category") : "All items");
            printed_amount(lines, column, label, subtotal);
            subtotal = 0;
        }
    }
    free(items);
    if (n > 1)
        for (int i = 0; i < COUNT(summary_keys); i++) {
            if (!include_summary(i, order, n, report))
                continue;
            char rate[80];
            printed_amount(lines, column < 1 ? n - 1 : column, cost_summary_label(report, i, rate),
                           num(report, summary_keys[i]));
        }
    bool ok = print_table(h, title, headers, lines);
    drop(headers);
    drop(lines);
    return ok;
}

typedef struct {
    Json *src, *raw, *shown, *master_spec;
    int order[COUNT(columns)], n, initial;
    bool master, reverse, sum, group, updating;
    const char *sort;
    char query[1024];
    HFONT font;
    DialogLayout frame;
    HWND edit;
    int row, column, original_choice, show;
    bool combo;
    wchar_t original[MAX_PRICE_FIELD];
    Json *plan;
    uint64_t revision, prices;
} ListEditor;
static Json *saved_list(ListEditor *e) {
    return *id(e->src) ? find_id(get(plan(), "materialsLists"), id(e->src)) : NULL;
}
static void commit_list(ListEditor *e) {
    changed(true);
    Json *saved = saved_list(e);
    if (saved) {
        drop(e->src);
        e->src = copy(saved);
    } else if (*id(e->src)) {
        drop(e->src);
        e->src = list_source(ESTIMATE);
    }
}
static Json *active_spec(ListEditor *e) {
    Json *spec = e->master ? e->master_spec : get(e->src, "spec");
    return spec && spec->kind == OBJECT ? spec : NULL;
}
static bool save_prices(HWND h, Json *prices) {
    Json *prefs = app.prefs, *old = get(prefs, "estimatingMasterList");
    char *bytes = encode(prices);
    bool fits = bytes && strlen(bytes) <= 768 * 1024 && count(prices) <= MAX_COST_ROWS;
    free(bytes);
    if (fits && prefs) {
        Json *before = copy(old);
        put(prefs, "estimatingMasterList", prices);
        if (preferences_save()) {
            drop(before);
            browser_refresh(P_ESTIMATE, true);
            int kinds[] = {ESTIMATE, COST_MASTER};
            for (int i = 0; i < COUNT(kinds); i++) {
                HWND other = workspace_find(kinds[i]);
                if (other && other != h)
                    PostMessageW(other, WORKSPACE_REFRESH, 0, 0);
            }
            return true;
        }
        if (before)
            put(prefs, "estimatingMasterList", before);
        else
            unset(prefs, "estimatingMasterList");
    } else
        drop(prices);
    native_prompt(
        h,
        L"The master list could not be saved. Check the settings folder and the limits of 4,096 prices "
        L"and 768 KB.",
        L"Master List", MB_ICONWARNING);
    return false;
}
static Json *draft_prices(void) {
    Json *prices = get(app.prefs, "estimatingMasterList");
    return prices && prices->kind == OBJECT ? copy(prices) : node(OBJECT);
}
static int master_order(const void *left, const void *right) {
    Json *a = *(Json *const *)left, *b = *(Json *const *)right;
    int use = (int)flag(b, "_used") - (int)flag(a, "_used");
    return use ? use : _stricmp(text(a, "code"), text(b, "code"));
}
static Json *master_table(int show) {
    /* Keep item rates and the built-in catalog separate from both sets
       of saved prices. A supplier-only edit must never publish a plan rate. */
    Json *raw = catalog_estimate(plan()), *rows = get(raw, "rows"),
         *book = get(app.prefs, "estimatingMasterList"), *built = get(app.lib.data, "prices");
    for (int i = count(rows) - 1; i >= 0; --i) {
        Json *r = at(rows, i);
        if (show == 1 && !get(book, r->key)) {
            remove_at(rows, i);
            continue;
        }
        setbool(r, "_used", true);
        unset(r, "qty");
        unset(r, "extra");
        unset(r, "floor");
        unset(r, "equipment");
        unset(r, "markup");
        unset(r, "supplier");
        unset(r, "manufacturer");
        unset(r, "notes");
        unset(r, "size");
        unset(r, "sku");
    }
    EACH (built, i) {
        Json *item = at(built, i);
        const char *code = text(item, "code");
        if (!safe_code(code) || get(rows, code) || (show != 2 && !get(book, code)))
            continue;
        Json *r = ensure(rows, code, OBJECT);
        setstr(r, "description", text(item, "description"));
        setstr(r, "unit", text(item, "unit"));
        move_fields(r, item, number_keys, COUNT(number_keys));
        setstr(r, "source", "Built-in");
    }
    EACH (book, i) {
        Json *item = at(book, i);
        if (!item->key || !safe_code(item->key) || item->kind != OBJECT)
            continue;
        Json *r = ensure(rows, item->key, OBJECT);
        if (!flag(r, "_used") && *text(item, "unit"))
            setstr(r, "unit", text(item, "unit"));
        if (*text(item, "description"))
            setstr(r, "description", text(item, "description"));
        move_fields(r, item, number_keys, COUNT(number_keys));
        move_fields(r, item, info_keys, COUNT(info_keys));
        if (get(item, "unitCost")) {
            setstr(r, "source", "Master");
            unset(r, "missing");
        }
    }
    EACH (rows, i) {
        Json *r = at(rows, i), *local = get(get(plan(), "costs"), r->key);
        setbool(r, "_master", true);
        setstr(r, "code", r->key);
        if (!*text(r, "description"))
            setstr(r, "description", r->key);
        if (!*text(r, "unit"))
            setstr(r, "unit", "ea");
        if (!*text(r, "source")) {
            setstr(r, "source", "Missing");
            setbool(r, "missing", true);
        }
        char source[128];
        bool own = get(local, "unitCost") != NULL;
        snprintf(source, sizeof source, "%s%s", text(r, "source"), own ? " + plan" : "");
        setstr(r, "category", source);
        if (own)
            setnum(r, "_planPrice", num(local, "unitCost"));
    }
    if (count(rows) > 1)
        qsort(rows->child, (size_t)count(rows), sizeof(Json *), master_order);
    return raw;
}
static void edit_defaults(HWND h, ListEditor *e) {
    Json *s = get(plan(), "estimateSettings"), *draft = s && s->kind == OBJECT ? copy(s) : node(OBJECT);
    const Setting fields[] = {
        {L"Estimating", "markup", L"Markup (%)", REAL_VALUE, 0, -100, 1000},
        {L"Estimating", "taxRate", L"Material tax (%)", REAL_VALUE, 0, 0, 100},
        {L"Estimating", "flooringWaste", L"Floor waste (%)", REAL_VALUE, 10, 0, 100},
        {L"Estimating", "paintCoverage", L"Paint coverage (sq ft/gal)", REAL_VALUE, 350, 50, 2000},
        {L"Estimating", "paintCoats", L"Paint coats", INTEGER, 2, 1, 6},
        {L"Estimating", "primer", L"Include drywall primer", CHECK_BOX, 1}};
    Inspector ui = {L"Estimating Defaults", draft, fields, COUNT(fields), h};
    if (inspect_settings(&ui)) {
        put(plan(), "estimateSettings", draft);
        if (e)
            commit_list(e);
        else
            changed(true);
    } else
        drop(draft);
}
void estimate_defaults(void) {
    edit_defaults(app.main, NULL);
}
static Json *raw_row(HWND h, ListEditor *e, int i) {
    if (i < 0)
        i = ListView_GetNextItem(GetDlgItem(h, 10), -1, LVNI_SELECTED);
    Json *r = at(get(e->shown, "rows"), i);
    return r ? at(get(e->raw, "rows"), (int)num(r, "rowIndex")) : NULL;
}
static void edit_cost(HWND h, ListEditor *e, bool add) {
    Json *r = add ? NULL : raw_row(h, e, -1);
    if (!r && !add)
        return;
    bool report = !e->master && is(e->src, "kind", "report"),
         manual = !e->master && !report && (add || get(r, "manualIndex"));
    if (add && manual &&
        (is(get(e->src, "scope"), "kind", "room") || is(get(e->src, "scope"), "kind", "selection"))) {
        native_prompt(
            h,
            L"Manual items belong to a floor, the whole plan, or a saved report. Generate a report to "
            L"add a row to this selection.",
            L"Materials", MB_ICONINFORMATION);
        return;
    }
    Json *pricebook = get(app.prefs, "estimatingMasterList");
    Json *owner = report ? saved_list(e) : plan();
    const char *collection = report ? "rows" : "materialsListRows";
    Json *typed = get(owner, collection);
    int index = (int)clamp(num(r, report ? "reportIndex" : "manualIndex"), 0, MAX_COST_ROWS);
    Json *old = add                ? NULL
                : report || manual ? at(typed, index)
                                   : get(e->master ? pricebook : get(plan(), "costs"), text(r, "code"));
    if ((report || manual) && (!owner || (add && count(typed) >= MAX_COST_ROWS)))
        return;
    Json *draft = old && old->kind == OBJECT ? copy(old) : node(OBJECT), *defaults = r ? copy(r) : node(OBJECT);
    if (add) {
        setstr(draft, "unit", "ea");
        if (!e->master) {
            setstr(draft, "category", "General");
            setnum(draft, "qty", 1);
            setnum(draft, "markup", num(get(plan(), "estimateSettings"), "markup"));
            if (manual && is(get(e->src, "scope"), "kind", "level"))
                setstr(draft, "levelId", text(get(e->src, "scope"), "levelId"));
        }
    }
    bool live = !e->master && !report && !manual;
    if (live) {
        setstr(defaults, "descriptionEdit", text(r, "description"));
        setstr(defaults, "sku", item_text(r, "code"));
    }
    const char *name = report ? "item" : live ? "descriptionEdit" : "description";
    Json *levels = node(ARRAY), *floors = get(plan(), "levels");
    setstr(list_row(levels, "All floors", NULL), "id", "");
    EACH (floors, j)
        push(levels, copy(at(floors, j)));
    Setting fields[24];
    int n = 0;
    fields[n++] = (Setting){L"Item", name, L"Description", LABEL};
    fields[n++] = (Setting){L"Item", live ? "sku" : "code", L"Code", e->master && !add ? READ_FIELD : LABEL};
    if (!e->master) {
        fields[n++] = (Setting){L"Item", "category", L"Category", LABEL};
        fields[n++] = (Setting){L"Item", "subcategory", L"Subcategory", LABEL};
        fields[n++] = (Setting){L"Item", "label", L"Plan label", LABEL};
        if (manual)
            fields[n++] = (Setting){L"Item", "levelId", L"Floor", CHOICE, 0, 0, 0, NULL, levels};
        if (report)
            fields[n++] = (Setting){L"Item", "floor", L"Floor", LABEL};
        fields[n++] = (Setting){L"Item", "qty", L"Count", live ? READ_FIELD : REAL_VALUE, 0, 0, 1e7};
        fields[n++] = (Setting){L"Item", "extra", L"Extra", REAL_VALUE, 0, 0, 1e7};
    }
    fields[n++] = (Setting){L"Item",
                            "unit",
                            L"Pricing unit",
                            live ? READ_FIELD : CHOICE,
                            0,
                            0,
                            0,
                            live ? NULL : "ea|lf|sf|sy|cy|bf|sq|gal|lb|hr"};
    fields[n++] = (Setting){L"Costs", "unitCost", L"Price per pricing unit", REAL_VALUE, 0, 0, 1e7};
    fields[n++] = (Setting){L"Costs", "markup", L"Markup (%)", REAL_VALUE, 0, -100, 1000};
    fields[n++] = (Setting){L"Costs", "labor", L"Labor per pricing unit", REAL_VALUE, 0, 0, 1e7};
    fields[n++] = (Setting){L"Costs", "equipment", L"Equipment per pricing unit", REAL_VALUE, 0, 0, 1e7};
    if (live || e->master)
        fields[n++] = (Setting){L"Costs", "waste", L"Waste (%)", REAL_VALUE, 0, 0, 1000};
    if (live)
        fields[n++] = (Setting){L"Costs", "source", L"Price source", READ_FIELD};
    fields[n++] = (Setting){L"Supplier", "supplier", L"Supplier", LABEL};
    fields[n++] = (Setting){L"Supplier", "manufacturer", L"Manufacturer", LABEL};
    fields[n++] = (Setting){L"Supplier", "size", L"Size", LABEL};
    fields[n++] = (Setting){L"Supplier", "notes", L"Comment", LABEL};
    if (e->master)
        fields[n++] = (Setting){L"Supplier", "sku", L"Supplier SKU", LABEL};
    Inspector ui = {.title = e->master ? L"Master Price"
                             : report  ? L"Report Item"
                             : manual  ? L"Manual Item"
                                       : L"Plan Item Costs",
                    .target = draft,
                    .fields = fields,
                    .count = n,
                    .owner = h,
                    .defaults = defaults};
    while (inspect_settings(&ui)) {
        if ((manual || report) && (!*text(draft, name) || num(draft, "qty") < 0)) {
            native_prompt(h, L"Enter an item description and a valid count.", ui.title, MB_ICONWARNING);
            continue;
        }
        if (e->master) {
            const char *code = add ? text(draft, "code") : text(r, "code");
            if (!safe_code(code) || (add && get(pricebook, code))) {
                native_prompt(h, L"Enter a unique item code.", ui.title, MB_ICONWARNING);
                continue;
            }
            Json *prices = draft_prices(), *dest = put(prices, code, copy(draft));
            unset(dest, "code");
            if (!*text(dest, "description"))
                setstr(dest, "description", text(defaults, "description"));
            if (!*text(dest, "unit"))
                setstr(dest, "unit", text(defaults, "unit"));
            save_prices(h, prices);
        } else if (manual || report) {
            Json *dest = add ? create(owner, collection, NULL) : old;
            merge_fields(dest, draft);
            if (manual && !*text(dest, "levelId"))
                unset(dest, "levelId");
            commit_list(e);
        } else {
            Json *costs = ensure(plan(), "costs", OBJECT);
            if (count(draft))
                put(costs, text(r, "code"), copy(draft));
            commit_list(e);
        }
        break;
    }
    drop(levels);
    drop(draft);
    drop(defaults);
}

static void update_spec(HWND h, ListEditor *e) {
    Json *spec = active_spec(e), *draft = spec ? copy(spec) : node(OBJECT);
    Json *rows = get(e->raw, "rows"), *cats = node(ARRAY), *suppliers = node(ARRAY);
    enum { MAX_CATEGORIES = 96, CHOICES = COUNT(columns) + MAX_CATEGORIES };
    // The checkbox values belong to this dialog. Keep them separate from
    // any fields of the same name in a plan from another version.
    put(draft, "_included", node(OBJECT));
    Json *grid = get(draft, "grid");
    if (grid && grid->kind != OBJECT)
        unset(draft, "grid");
    setstr(list_row(suppliers, "All suppliers", NULL), "id", "");
    setstr(list_row(suppliers, "No supplier", NULL), "id", "#none");
    EACH (rows, i) {
        const char *s = text(at(rows, i), "category"), *vendor = text(at(rows, i), "supplier");
        if (*s && !find_id(cats, s) && count(cats) < MAX_CATEGORIES)
            setstr(list_row(cats, s, NULL), "id", s);
        if (*vendor && !find_id(suppliers, vendor) && count(suppliers) < 1000)
            setstr(list_row(suppliers, vendor, NULL), "id", vendor);
    }
    Setting fields[6 + CHOICES];
    wchar_t(*labels)[128] = resize(NULL, sizeof *labels * (size_t)(COUNT(columns) + count(cats)));
    char keys[CHOICES][40] = {0};
    int n = 0;
    fields[n++] = (Setting){L"Display", "supplier", L"Supplier", CHOICE, 0, 0, 0, NULL, suppliers};
    fields[n++] = (Setting){
        L"Display", "fontSize", L"Text size", CHOICE, 1, 0, 0, "small=Small|normal=Normal|large=Large"};
    fields[n++] = (Setting){L"Display", "grid.horizontal", L"Horizontal grid", CHECK_BOX, 1};
    fields[n++] = (Setting){L"Display", "grid.vertical", L"Vertical grid", CHECK_BOX, 0};
    fields[n++] = (Setting){L"Display", "grid.solid", L"Solid lines", CHECK_BOX, 1};
    fields[n++] = (Setting){L"Display",
                            "_note",
                            L"Excluded from totals",
                            READ_FIELD,
                            0,
                            0,
                            0,
                            "Hidden extra, labor, markup and equipment"};
    for (int i = 0; i < COUNT(columns) + count(cats); i++) {
        bool column = i < COUNT(columns);
        if (column && ((!e->master && SAME(columns[i].id, "waste")) ||
                       (e->master && !show_column(e->master_spec, i) &&
                        !find_id(get(e->master_spec, "columns"), columns[i].id))))
            continue;
        const char *label = column ? columns[i].label : id(at(cats, i - COUNT(columns)));
        wide(labels[i], COUNT(labels[i]), label);
        snprintf(keys[i], sizeof keys[i], "_included.%d", i);
        Json *value = node(J_BOOL);
        value->number = column ? show_column(spec, i) : !hidden_category(spec, label);
        assign_property(draft, keys[i], value);
        fields[n++] = (Setting){column ? L"Columns" : L"Categories", keys[i], labels[i], CHECK_BOX};
    }
    Inspector ui = {L"Materials List Settings", draft, fields, n, h};
    if (inspect_settings(&ui)) {
        Json *ordered = put(draft, "columns", node(ARRAY)), *old = get(spec, "columns");
        bool visible0 = false;
        for (int i = 0; i < count(old) + COUNT(columns); i++) {
            int k = i < count(old) ? column_index(id(at(old, i))) : i - count(old);
            if (k < 0 || !*keys[k] || find_id(ordered, columns[k].id))
                continue;
            Json *value = property(draft, keys[k]);
            bool shown = value && value->number != 0;
            Json *a = push(ordered, node(OBJECT));
            setstr(a, "id", columns[k].id);
            setbool(a, "visible", shown);
            visible0 |= shown;
        }
        if (!visible0)
            setbool(find_id(ordered, "item"), "visible", true);
        Json *hidden = put(draft, "hiddenCategories", node(ARRAY)), *prev = get(spec, "hiddenCategories");
        EACH (prev, j)
            if (!find_id(cats, str(at(prev, j))))
                push(hidden, copy(at(prev, j)));
        EACH (cats, i) {
            Json *value = property(draft, keys[COUNT(columns) + i]);
            if (value && !value->number)
                push(hidden, string_value(id(at(cats, i))));
        }
        if (get(spec, "_included"))
            put(draft, "_included", copy(get(spec, "_included")));
        else
            unset(draft, "_included");
        if (e->master) {
            drop(e->master_spec);
            e->master_spec = draft;
        } else {
            put(e->src, "spec", draft);
            Json *saved = saved_list(e);
            if (saved) {
                put(saved, "spec", copy(draft));
                commit_list(e);
            } else if (native_prompt(h, L"Use these settings for new materials lists too?", ui.title,
                                     MB_YESNO | MB_DEFBUTTON2) == IDYES) {
                put(app.prefs, "estimatingListSpec", copy(draft));
                if (!preferences_save())
                    native_prompt(h, L"Could not save the default list settings.", ui.title, MB_ICONWARNING);
            }
        }
    } else
        drop(draft);
    free(labels);
    drop(cats);
    drop(suppliers);
}
static bool name_list(HWND h, Json *data, const wchar_t *title) {
    const Setting f[] = {{L"Materials list", "name", L"Name", LABEL}};
    Inspector ui = {title, data, f, COUNT(f), h};
    while (inspect_settings(&ui)) {
        const char *name = text(data, "name");
        bool ok = name[strspn(name, " \t\r\n")] != 0;
        Json *lists = get(plan(), "materialsLists");
        EACH (lists, i)
            if (!is(at(lists, i), "id", id(data)) && !_stricmp(text(at(lists, i), "name"), name))
                ok = false;
        if (ok)
            return true;
        native_prompt(h, L"Enter a unique list name.", title, MB_ICONWARNING);
    }
    return false;
}
static Json *export_costs(ListEditor *e, bool report) {
    /* Hiding a category affects only the grid. A report stores the original
       fields so enabling a column in that report can restore its value. */
    Json *data =
        filtered_materials(e->raw, active_spec(e), report ? "" : e->query, e->sort, e->reverse, true, report);
    setbool(data, "group", e->group);
    return data;
}
static void save_as(HWND h, ListEditor *e, bool report) {
    Json *name = node(OBJECT);
    bool copying = !report && is(e->src, "kind", "report");
    char temp[640];
    if (!report && *id(e->src))
        format_utf8(temp, sizeof temp, "%.520s copy", text(e->src, "name"));
    else
        format_utf8(temp, sizeof temp, "%s - %.520s", report ? "Report" : "Materials List",
                    text(e->src, "scopeLabel"));
    setstr(name, "name", temp);
    if (name_list(h, name, report ? L"Generate Report" : L"Save Materials List")) {
        Json *data = report ? export_costs(e, true) : NULL;
        Json *saved = store_list(plan(), e->src, copying ? e->raw : data, text(name, "name"));
        drop(data);
        if (saved) {
            drop(e->src);
            e->src = copy(saved);
            commit_list(e);
            SetDlgItemTextW(h, 22, L"");
        } else
            native_prompt(h, L"Cannot save an incomplete list or more than 128 lists in one plan.",
                          L"Materials", MB_ICONWARNING);
    }
    drop(name);
}
static Json *manage_lists(HWND h) {
    for (;;) {
        Json *lists = get(plan(), "materialsLists"), *rows = node(ARRAY);
        EACH (lists, i) {
            Json *a = at(lists, i);
            char hint[512];
            format_utf8(hint, sizeof hint, "%s   %s   %.10s", is(a, "kind", "report") ? "Report" : "Live list",
                        text(a, "scopeLabel"), text(a, "created"));
            list_row(rows, text(a, "name"), hint);
        }
        if (!count(rows)) {
            drop(rows);
            native_prompt(h, L"No saved lists. Use Save as or Report in the materials list.",
                          L"Materials List Management", MB_ICONINFORMATION);
            return NULL;
        }
        int i = choose_item(h, L"Materials List Management", rows, 0, L"Choose");
        drop(rows);
        Json *src = at(lists, i);
        if (!src)
            return NULL;
        rows = node(ARRAY);
        list_row(rows, "Open", text(src, "name"));
        list_row(rows, "Rename", NULL);
        list_row(rows, "Duplicate", NULL);
        list_row(rows, "Delete", NULL);
        int op = choose_item(h, L"Saved List", rows, 0, L"OK");
        drop(rows);
        if (op == 0)
            return copy(src);
        if (op == 3 && native_prompt(h, L"Delete this saved list from the plan?", L"Materials",
                                     MB_YESNO | MB_DEFBUTTON2) == IDYES) {
            remove_at(lists, i);
            changed(true);
        } else if (op == 1 || op == 2) {
            Json *name = node(OBJECT);
            if (op == 1)
                setstr(name, "id", id(src));
            setstr(name, "name", text(src, "name"));
            if (name_list(h, name, op == 1 ? L"Rename List" : L"Duplicate List")) {
                Json *dest = src;
                if (op == 2) {
                    if (count(lists) >= MAX_LISTS) {
                        native_prompt(h, L"This plan already has 128 saved lists.", L"Materials",
                                      MB_ICONWARNING);
                        drop(name);
                        continue;
                    }
                    dest = create(plan(), "materialsLists", NULL);
                    EACH (src, j)
                        if (!SAME(at(src, j)->key, "id"))
                            put(dest, at(src, j)->key, copy(at(src, j)));
                }
                setstr(dest, "name", text(name, "name"));
                changed(true);
            }
            drop(name);
        }
    }
}

static void change_source(HWND h, ListEditor *e, Json *src) {
    if (!src)
        return;
    if (!get(src, "spec") && !is(src, "kind", "report"))
        put(src, "spec", copy(get(app.prefs, "estimatingListSpec")));
    drop(e->src);
    e->src = src;
    e->plan = NULL;
    e->master = false;
    SetDlgItemTextW(h, 22, L"");
}
static Json *choose_scope(HWND h) {
    Json *rows = node(ARRAY), *floors = get(plan(), "levels");
    list_row(rows, "All floors", NULL);
    list_row(rows, "Current selection", NULL);
    list_row(rows, "Selected room", NULL);
    EACH (floors, i)
        list_row(rows, text(at(floors, i), "name"), "Floor");
    int first_room = count(rows);
    Json *summary = room_summary(), *levels = get(summary, "floors");
    EACH (levels, i) {
        Json *l = at(levels, i), *rooms = get(l, "rooms");
        EACH (rooms, j) {
            Json *room = at(rooms, j);
            char area[64], hint[512];
            format_area(area, num(room, "interior"), units(plan()));
            snprintf(hint, sizeof hint, "Room   %s   %s", text(l, "name"), area);
            Json *a = list_row(rows, text(room, "name"), hint);
            Json *scope = put(a, "scope", node(OBJECT));
            setstr(scope, "kind", "room");
            if (*id(room))
                setstr(scope, "roomId", id(room));
            else {
                char key[64];
                snprintf(key, sizeof key, "auto-estimate-%d-%d", i, j);
                setstr(scope, "roomId", key);
                setstr(scope, "levelId", id(l));
                setpt(scope, "at", pt(room, "at"));
            }
            setstr(a, "room", text(room, "name"));
        }
    }
    drop(summary);
    int choice = choose_item(h, L"Calculate Materials", rows, 0, L"Calculate");
    if (choice >= first_room && choice < count(rows)) {
        Json *src = list_source(ESTIMATE), *room = at(rows, choice);
        put(src, "scope", copy(get(room, "scope")));
        setstr(src, "name", text(room, "room"));
        setstr(src, "scopeLabel", text(room, "room"));
        drop(rows);
        return src;
    }
    drop(rows);
    if (choice < 0)
        return NULL;
    Json *src = list_source(choice == 0   ? ESTIMATE
                            : choice == 1 ? COST_SELECTED
                            : choice == 2 ? COST_ROOM
                                          : COST_FLOOR);
    if (!src) {
        native_prompt(h, choice == 2 ? L"Select a room in the plan first." : L"Select items in the plan first.",
                      L"Materials", MB_ICONINFORMATION);
        return NULL;
    }
    if (choice >= 3) {
        Json *l = at(floors, choice - 3);
        setstr(get(src, "scope"), "levelId", id(l));
        setstr(src, "name", text(l, "name"));
        setstr(src, "scopeLabel", text(l, "name"));
    }
    return src;
}
static void update_prices(HWND h, ListEditor *e, bool out) {
    if (!out && is(e->src, "kind", "report"))
        return;
    HWND list = GetDlgItem(h, 10);
    int n = ListView_GetSelectedCount(list);
    wchar_t msg[384];
    swprintf(msg, COUNT(msg), L"Update %ls %ls? %ls", n ? L"selected prices" : L"all visible prices",
             out ? L"in the master list" : L"from the master list",
             out ? L"The shared prices apply to other plans."
                 : L"Matching prices in this plan will be replaced.");
    if (native_prompt(h, msg, L"Materials List", MB_YESNO | MB_DEFBUTTON2) != IDYES)
        return;
    Json *rows = node(ARRAY), *selected0 = get(e->shown, "rows");
    EACH (selected0, i)
        if (!n || ListView_GetItemState(list, i, LVIS_SELECTED))
            push(rows, copy(raw_row(h, e, i)));
    Json *master = draft_prices();
    int applied = transfer_costs(plan(), master, rows, out);
    drop(rows);
    if (out && applied > 0)
        save_prices(h, master);
    else {
        drop(master);
        if (applied > 0)
            commit_list(e);
        else
            native_prompt(h,
                          applied < 0 ? L"The master list has a limit of 4,096 prices."
                                      : L"No matching prices were found.",
                          L"Materials List", MB_ICONINFORMATION);
    }
}
static void reset_prices(HWND h, ListEditor *e) {
    if (e->master || is(e->src, "kind", "report"))
        return;
    HWND list = GetDlgItem(h, 10);
    bool selected0 = ListView_GetSelectedCount(list) > 0;
    Json *costs = get(plan(), "costs"), *keys = node(OBJECT), *prefixes = node(OBJECT),
         *rows = get(e->shown, "rows");
    EACH (rows, i) {
        Json *r = at(rows, i);
        if (get(r, "manualIndex") || (selected0 && !ListView_GetItemState(list, i, LVIS_SELECTED)))
            continue;
        const char *key = text(r, "code"), *fallback = text(r, "overrideKey");
        if (get(costs, key))
            setbool(keys, key, true);
        if (*fallback && !SAME(key, fallback) && get(costs, fallback))
            setbool(prefixes, fallback, true);
    }
    if (!count(keys) && !count(prefixes))
        SetDlgItemTextW(h, 30, L"No project prices to reset.");
    else {
        const wchar_t *question = selected0 ? L"Clear this plan's overrides for the selected calculated items?"
                                            : L"Clear this plan's overrides for all visible calculated items?";
        if (native_prompt(h, question, L"Materials", MB_YESNO | MB_DEFBUTTON2) == IDYES) {
            if (count(prefixes) &&
                native_prompt(h, L"Also remove matching price rules? This can affect other rows in this plan.",
                              L"Materials", MB_YESNO | MB_DEFBUTTON2) == IDYES)
                merge_fields(keys, prefixes);
            EACH (keys, i)
                unset(costs, at(keys, i)->key);
            if (count(keys))
                commit_list(e);
        }
    }
    drop(keys);
    drop(prefixes);
}
static void remove_rows(HWND h, ListEditor *e) {
    HWND list = GetDlgItem(h, 10);
    if (!ListView_GetSelectedCount(list))
        return;
    bool report = is(e->src, "kind", "report");
    const wchar_t *msg = e->master ? L"Remove the selected master prices?"
                         : report  ? L"Remove the selected items from this report?"
                                   : L"Remove the selected manual items? Calculated items will be kept.";
    Json *master = e->master ? draft_prices() : NULL;
    Json *collection = report ? get(saved_list(e), "rows") : get(plan(), "materialsListRows");
    Json *rows = get(e->shown, "rows");
    bool *remove = calloc((size_t)count(collection) + 1, sizeof(bool));
    if (!remove) {
        drop(master);
        return;
    }
    bool any = false;
    EACH (rows, i)
        if (ListView_GetItemState(list, i, LVIS_SELECTED)) {
            Json *r = at(rows, i);
            if (e->master) {
                if (get(master, text(r, "code"))) {
                    unset(master, text(r, "code"));
                    any = true;
                }
            } else if (get(r, "manualIndex") || get(r, "reportIndex")) {
                int index = (int)clamp(number(r, "manualIndex", num(r, "reportIndex")), 0, count(collection));
                remove[index] = true;
                any = true;
            }
        }
    if (!any) {
        native_prompt(h,
                      e->master
                          ? L"These items have no saved shared price."
                          : L"Calculated lines follow the plan. Use Reset prices to clear their overrides.",
                      L"Materials", MB_ICONINFORMATION);
    } else if (native_prompt(h, msg, L"Materials", MB_YESNO | MB_DEFBUTTON2) == IDYES) {
        if (e->master) {
            save_prices(h, master);
            master = NULL;
        } else {
            for (int i = count(collection) - 1; i >= 0; i--)
                if (remove[i])
                    remove_at(collection, i);
            commit_list(e);
        }
    }
    drop(master);
    free(remove);
}
static void import_prices(HWND h) {
    wchar_t *path = select_path(false, L"csv", L"Price lists (*.csv, *.txt)\0*.csv;*.txt\0");
    if (!path)
        return;
    FILE *f = _wfopen(path, L"rb");
    free(path);
    int skipped = 0;
    Json *entries = f ? read_price_list(f, &skipped) : NULL;
    if (f)
        fclose(f);
    if (!count(entries)) {
        native_prompt(
            h, L"Could not read any prices. Use a UTF-8 CSV file up to 4 MB with a code and price column.",
            L"Master List", MB_ICONWARNING);
    } else {
        wchar_t msg[256];
        swprintf(msg, COUNT(msg),
                 L"Merge %d prices into the master list? Matching fields will be replaced. %d rows skipped.",
                 count(entries), skipped);
        if (native_prompt(h, msg, L"Master List", MB_YESNO | MB_DEFBUTTON2) == IDYES) {
            Json *book = draft_prices();
            merge_fields(book, entries);
            save_prices(h, book);
        }
    }
    drop(entries);
}
static void export_materials(HWND h, ListEditor *e) {
    if (!e->master && flag(e->shown, "limited")) {
        native_prompt(h, L"An incomplete list cannot be exported. Reduce the scope first.", L"Materials",
                      MB_ICONWARNING);
        return;
    }
    static const wchar_t *const ext[] = {L"xls", L"csv", L"html", L"txt"};
    static const wchar_t *const filters[] = {L"Excel XML spreadsheet (*.xls)\0*.xls\0",
                                             L"CSV files (*.csv)\0*.csv\0", L"Web page (*.html)\0*.html\0",
                                             L"Tab-delimited text (*.txt)\0*.txt\0"};
    static const char *const formats[] = {"xls", "csv", "html", "txt"};
    int format = 1;
    if (!e->master) {
        Json *rows = node(ARRAY);
        list_row(rows, "Excel spreadsheet (.xls)", "Spreadsheet XML with formulas for counts and costs");
        list_row(rows, "CSV (.csv)", "Comma-separated values");
        list_row(rows, "Web page (.html)", "Printable table");
        list_row(rows, "Text (.txt)", "Tab-delimited values");
        format = choose_item(h, L"Export Materials List", rows, 0, L"Export");
        drop(rows);
        if (format < 0)
            return;
    }
    wchar_t *path = select_path(true, ext[format], filters[format]);
    if (!path)
        return;
    FileOutput output;
    FILE *f = begin_output(&output, path);
    Json *data = e->master ? NULL : export_costs(e, false);
    bool ok =
        f && (e->master ? write_price_list(f, get(e->shown, "rows"))
                        : write_materials(f, data, active_spec(e), text(e->src, "name"), formats[format]));
    drop(data);
    ok = end_output(&output, ok);
    free(path);
    if (!ok)
        native_prompt(h, L"Could not write the complete list.", L"Materials", MB_ICONWARNING);
}

static void list_status(HWND h, ListEditor *e) {
    Json *r = raw_row(h, e, -1);
    EnableWindow(GetDlgItem(h, 13), r != NULL);
    EnableWindow(GetDlgItem(h, 15), r != NULL);
    HWND grid = GetDlgItem(h, 10);
    bool find = false;
    if (!e->master)
        for (int i = ListView_GetNextItem(grid, -1, LVNI_SELECTED); i >= 0 && !find;
             i = ListView_GetNextItem(grid, i, LVNI_SELECTED))
            find = count(get(raw_row(h, e, i), "refs")) > 0;
    EnableWindow(GetDlgItem(h, 29), find);
    wchar_t value[256];
    wide(value, COUNT(value), text(r, "source"));
    if (e->master && get(r, "_planPrice")) {
        double factor;
        wchar_t unit[32];
        wide(unit, COUNT(unit), display_unit(r, units(plan()) >= MM, &factor));
        swprintf(value, COUNT(value), L"This plan uses $%.2f per %ls", num(r, "_planPrice") / factor, unit);
    }
    SetDlgItemTextW(h, 30, r ? value : L"Select rows to act on those items only");
}
static void style_list(HWND h, ListEditor *e) {
    HWND list = GetDlgItem(h, 10);
    Json *spec = active_spec(e);
    HFONT font = (HFONT)SendMessageW(h, WM_GETFONT, 0, 0);
    SendMessageW(list, WM_SETFONT, (WPARAM)font, 0);
    if (e->font) {
        DeleteObject(e->font);
        e->font = NULL;
    }
    LOGFONTW lf = {0};
    if (GetObjectW(font, sizeof lf, &lf) && !is(spec, "fontSize", "normal") && *text(spec, "fontSize")) {
        lf.lfHeight = MulDiv(lf.lfHeight, is(spec, "fontSize", "large") ? 125 : 85, 100);
        e->font = CreateFontIndirectW(&lf);
        if (e->font)
            SendMessageW(list, WM_SETFONT, (WPARAM)e->font, 0);
    }
    ListView_SetExtendedListViewStyle(list, LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER | LVS_EX_HEADERDRAGDROP |
                                                LVS_EX_LABELTIP);
}
static void fill_list(HWND h, ListEditor *e, bool recalculate) {
    HWND list = GetDlgItem(h, 10);
    e->updating = true;
    SendMessageW(list, WM_SETREDRAW, FALSE, 0);
    ListView_DeleteAllItems(list);
    ListView_RemoveAllGroups(list);
    bool groups = e->group && !e->master;
    ListView_EnableGroupView(list, groups);
    Json *spec = active_spec(e);
    bool metric = units(plan()) >= MM;
    if (recalculate) {
        drop(e->raw);
        e->raw = e->master ? master_table(e->show) : materials_list(plan(), e->src, e->sum);
        e->plan = plan();
        e->revision = app.doc.history[app.doc.current].revision;
        e->prices = json_stamp(0, get(app.prefs, "estimatingMasterList"));
        style_list(h, e);
        int next[COUNT(columns)], n = shown_columns(spec, next, false);
        if (n != e->n || memcmp(next, e->order, (size_t)n * sizeof *next) != 0) {
            while (Header_GetItemCount(ListView_GetHeader(list)) > 0)
                if (!ListView_DeleteColumn(list, 0))
                    break;
            e->n = shown_columns(spec, e->order, false);
            for (int i = 0; i < e->n; i++) {
                CostColumn c = columns[e->order[i]];
                wchar_t name[120];
                wide(name, COUNT(name), e->master && SAME(c.id, "category") ? "Source" : c.label);
                LVCOLUMNW col = {.mask = LVCF_TEXT | LVCF_WIDTH | LVCF_FMT,
                                 .fmt = c.numeric ? LVCFMT_RIGHT : LVCFMT_LEFT,
                                 .cx = MulDiv(c.width, GetDpiForWindow(h), 96),
                                 .pszText = name};
                ListView_InsertColumn(list, i, &col);
            }
        }
    }
    HWND header = ListView_GetHeader(list);
    for (int k = 0; k < e->n; k++) {
        HDITEMW item = {.mask = HDI_FORMAT};
        if (Header_GetItem(header, k, &item)) {
            item.fmt &= ~(HDF_SORTUP | HDF_SORTDOWN);
            if (e->sort && SAME(columns[e->order[k]].id, e->sort))
                item.fmt |= e->reverse ? HDF_SORTDOWN : HDF_SORTUP;
            Header_SetItem(header, k, &item);
        }
    }
    drop(e->shown);
    e->shown = materials_view(e->raw, spec, e->query, e->sort, e->reverse);
    setbool(e->shown, "group", groups);
    Json *rows = get(e->shown, "rows"), *by_cat = node(ARRAY);
    if (groups) {
        EACH (rows, i) {
            Json *r = at(rows, i);
            const char *cat = text(r, "category");
            Json *g = find_id(by_cat, cat);
            if (!g) {
                g = push(by_cat, node(OBJECT));
                setstr(g, "id", cat);
                setnum(g, "index", count(by_cat));
            }
            setnum(g, "cost", num(g, "cost") + num(r, "subtotal"));
        }
        if (count(by_cat) > 1)
            qsort(by_cat->child, (size_t)count(by_cat), sizeof *by_cat->child, compare_group);
        bool reverse = e->reverse && e->sort && SAME(e->sort, "category");
        EACH (by_cat, i) {
            Json *g = at(by_cat, reverse ? count(by_cat) - i - 1 : i);
            setnum(g, "index", i + 1);
            wchar_t label[256], title[384];
            wide(label, COUNT(label), id(g));
            swprintf(title, COUNT(title), L"%ls     $%.2f", label, num(g, "cost"));
            LVGROUP lg = {.cbSize = sizeof lg,
                          .mask = LVGF_HEADER | LVGF_GROUPID | LVGF_STATE,
                          .pszHeader = title,
                          .iGroupId = i + 1,
                          .state = LVGS_COLLAPSIBLE,
                          .stateMask = LVGS_COLLAPSIBLE};
            ListView_InsertGroup(list, -1, &lg);
        }
    }
    EACH (rows, i) {
        Json *r = at(rows, i);
        int pos = -1;
        for (int j = 0; j < e->n; j++) {
            char buf[96];
            wchar_t value[4096];
            wide_label(value, COUNT(value), cell_string(r, columns[e->order[j]], metric, buf));
            if (j == 0) {
                LVITEMW li = {.mask = LVIF_TEXT, .iItem = i, .pszText = value};
                if (groups) {
                    li.mask |= LVIF_GROUPID;
                    li.iGroupId = (int)num(find_id(by_cat, text(r, "category")), "index");
                }
                pos = ListView_InsertItem(list, &li);
            } else if (pos >= 0)
                ListView_SetItemText(list, pos, j, value);
        }
    }
    drop(by_cat);
    SendMessageW(list, WM_SETREDRAW, TRUE, 0);
    InvalidateRect(list, NULL, TRUE);
    wchar_t title[512], summary[640], name[320];
    bool report = is(e->src, "kind", "report");
    wide(name, COUNT(name), text(e->src, "name"));
    swprintf(title, COUNT(title), L"%ls%ls",
             e->master ? L"Master List"
             : report  ? L"Materials Report - "
                       : L"Materials List - ",
             e->master ? L"" : name);
    SetWindowTextW(h, title);
    workspace_label(h, e->master ? "" : text(e->src, "name"));
    Json *s = e->shown;
    if (e->master)
        swprintf(summary, COUNT(summary),
                 L"%d saved prices. Showing %d entries from the master list, this plan, and built-in "
                 L"prices.\nPrice edits apply to all plans. Explicit prices in a plan take precedence.",
                 count(get(app.prefs, "estimatingMasterList")), count(rows));
    else
        swprintf(summary, COUNT(summary),
                 L"Materials $%.2f     Markup $%.2f     Labor $%.2f     Equipment $%.2f     Tax $%.2f     "
                 L"Total $%.2f\n"
                 L"%ls%d rows. %.0f hidden. %.0f missing prices. Check quantities before ordering.",
                 num(s, "material"), num(s, "markupAmount"), num(s, "laborAmount"), num(s, "equipmentAmount"),
                 num(s, "tax"), num(s, "total"),
                 flag(s, "limited") ? L"Plan limit reached. List incomplete.  " : L"", count(rows),
                 num(s, "hidden"), num(s, "missing"));
    SetDlgItemTextW(h, 12, summary);
    EnableWindow(GetDlgItem(h, 11), !e->master);
    if (e->master) {
        for (int i = 18; i <= 20; i++)
            ShowWindow(GetDlgItem(h, i), SW_HIDE);
        ShowWindow(GetDlgItem(h, 11), SW_HIDE);
        ShowWindow(GetDlgItem(h, 33), SW_SHOWNA);
    }
    EnableWindow(GetDlgItem(h, 18), !e->master);
    SetDlgItemTextW(h, 21, e->master ? L"Back to list" : L"Master list...");
    SetDlgItemTextW(h, 24, e->master ? L"Import prices..." : L"Update from master");
    SetDlgItemTextW(h, 25, e->master ? L"Reset master..." : L"Update to master");
    SetDlgItemTextW(h, 17, e->master ? L"Export CSV..." : L"Export...");
    EnableWindow(GetDlgItem(h, 19), !e->master);
    EnableWindow(GetDlgItem(h, 20), !e->master && !report);
    EnableWindow(GetDlgItem(h, 34), !e->master && !report);
    EnableWindow(GetDlgItem(h, 24), e->master || !report);
    EnableWindow(GetDlgItem(h, 26), !e->master && !flag(s, "limited"));
    EnableWindow(GetDlgItem(h, 27), !e->master && !report);
    EnableWindow(GetDlgItem(h, 28), !e->master);
    CheckDlgButton(h, 27, e->sum ? BST_CHECKED : BST_UNCHECKED);
    CheckDlgButton(h, 28, e->group ? BST_CHECKED : BST_UNCHECKED);
    e->updating = false;
    list_status(h, e);
}
static HWND editing_list;
static bool cost_editable(ListEditor *e, Json *r, const char *field) {
    if (!r || SAME(field, "total"))
        return false;
    if (e->master)
        return !SAME(field, "category") && !SAME(field, "code") && !SAME(field, "floor") &&
               !SAME(field, "qty") && !SAME(field, "extra") && !SAME(field, "unit") && !SAME(field, "label") &&
               !SAME(field, "subcategory");
    return !SAME(field, "waste") && (get(r, "reportIndex") || get(r, "manualIndex") ||
                                     (!SAME(field, "qty") && !SAME(field, "floor") && !SAME(field, "unit")));
}
static bool cost_current(ListEditor *e) {
    return plan() == e->plan && e->revision == app.doc.history[app.doc.current].revision &&
           e->prices == json_stamp(0, get(app.prefs, "estimatingMasterList"));
}
static void select_cost(HWND list, int row) {
    if (row < 0 || row >= ListView_GetItemCount(list))
        return;
    ListView_SetItemState(list, -1, 0, LVIS_FOCUSED | LVIS_SELECTED);
    ListView_SetItemState(list, row, LVIS_FOCUSED | LVIS_SELECTED, LVIS_FOCUSED | LVIS_SELECTED);
    ListView_SetSelectionMark(list, row);
    ListView_EnsureVisible(list, row, FALSE);
}
static bool cost_choices(HWND edit, Json *r, const char *field, int *initial) {
    bool unit = SAME(field, "unit"), floor = SAME(field, "floor");
    Json *levels = get(plan(), "levels");
    const char *value = text(r, floor ? "levelId" : field);
    *initial = -1;
    for (int i = 0;; i++) {
        const char *key = NULL, *name = NULL;
        if (floor) {
            if (i > count(levels))
                break;
            key = i ? id(at(levels, i - 1)) : "";
            name = i ? text(at(levels, i - 1), "name") : "All floors";
        } else if (unit) {
            if (i == COUNT(cost_units))
                break;
            key = cost_units[i];
        } else {
            key = cost_category(i);
            if (!key) {
                if (*initial >= 0 || !*value)
                    break;
                key = value;
            }
        }
        wchar_t label[512];
        wide(label, COUNT(label), name ? name : key);
        if (SendMessageW(edit, CB_ADDSTRING, 0, (LPARAM)label) != i)
            return false;
        if (SAME(key, value))
            *initial = i;
    }
    SendMessageW(edit, CB_SETCURSEL, *initial, 0);
    return true;
}
static bool start_cost_edit(HWND h, ListEditor *e, int row, int col) {
    if (editing_list || col < 0 || col >= e->n || row < 0 || !cost_current(e))
        return false;
    HWND list = GetDlgItem(h, 10);
    Json *r = raw_row(h, e, row);
    CostColumn c = columns[e->order[col]];
    if (!cost_editable(e, r, c.id))
        return false;
    bool combo = SAME(c.id, "category") || SAME(c.id, "unit") || (SAME(c.id, "floor") && get(r, "manualIndex"));
    select_cost(list, row);
    HWND edit = report_editor(list, row, col, combo);
    if (!edit)
        return false;
    if (combo) {
        if (!cost_choices(edit, r, c.id, &e->original_choice)) {
            DestroyWindow(edit);
            return false;
        }
    } else {
        char buf[96];
        const char *initial = cell_string(r, c, units(plan()) >= MM, buf);
        if (c.numeric) {
            double factor;
            display_unit(r, units(plan()) >= MM, &factor);
            snprintf(buf, sizeof buf, "%.12g", field_number(r, c.key, factor));
            initial = get(r, c.key) && !(SAME(c.key, "unitCost") && flag(r, "missing")) ? buf : "";
        }
        if (strlen(initial) >= MAX_PRICE_FIELD ||
            !MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, initial, -1, e->original, COUNT(e->original))) {
            DestroyWindow(edit);
            return false;
        }
        SendMessageW(edit, EM_SETLIMITTEXT, MAX_PRICE_FIELD - 1, 0);
        SetWindowTextW(edit, e->original);
        SendMessageW(edit, EM_SETSEL, 0, -1);
    }
    e->combo = combo;
    e->row = row;
    e->column = col;
    editing_list = h;
    e->edit = edit;
    SetWindowPos(edit, HWND_TOP, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW | SWP_NOACTIVATE);
    SetFocus(edit);
    return true;
}
static bool parse_cost_number(char *s, double *amount) {
    char *tail = s;
    for (const char *p = s; *p; p++)
        if (!strchr("$,% \t\r\n", *p))
            *tail++ = *p;
    *tail = 0;
    if (!*s || strspn(s, "0123456789+-eE.") != strlen(s))
        return false;
    *amount = strtod(s, &tail);
    return tail != s && !*tail && isfinite(*amount);
}
static bool apply_cost_edit(HWND h, ListEditor *e, Json *r, CostColumn c, const char *value, double amount) {
    bool manual = get(r, "manualIndex") != NULL, report = get(r, "reportIndex") != NULL;
    const char *code = text(r, "code"), *key = c.key;
    Json *prices = NULL, *dest = NULL;
    if (e->master) {
        if (!safe_code(code))
            return false;
        prices = draft_prices();
        dest = get(prices, code);
        if (!dest) {
            dest = ensure(prices, code, OBJECT);
            setstr(dest, "description", text(r, "description"));
            setstr(dest, "unit", text(r, "unit"));
        }
    } else if (manual) {
        dest = at(get(plan(), "materialsListRows"), (int)num(r, "manualIndex"));
        if (SAME(c.id, "floor"))
            key = "levelId";
    } else if (report) {
        dest = at(get(saved_list(e), "rows"), (int)num(r, "reportIndex"));
        if (SAME(c.id, "item"))
            key = "item";
    } else {
        if (!safe_code(code))
            return false;
        dest = ensure(ensure(plan(), "costs", OBJECT), code, OBJECT);
        if (SAME(c.id, "code")) {
            key = "sku";
            if (SAME(value, code))
                value = "";
        } else if (SAME(c.id, "item"))
            key = "descriptionEdit";
        else if (SAME(c.id, "extra") && *value && !e->sum && num(r, "qty") > 0) {
            double total = 0;
            Json *rows = get(e->raw, "rows");
            EACH (rows, i) {
                Json *part = at(rows, i);
                if (!get(part, "manualIndex") && is(part, "code", code))
                    total += num(part, "qty");
            }
            if (total > num(r, "qty"))
                amount *= total / num(r, "qty");
        }
    }
    if (!dest || dest->kind != OBJECT || !isfinite(amount)) {
        drop(prices);
        return false;
    }
    if (c.numeric && (*value || report || (manual && SAME(key, "qty"))))
        setnum(dest, key, amount);
    else if (*value || ((manual || report) && SAME(c.id, "item")) ||
             (report && (SAME(key, "code") || SAME(key, "floor"))))
        setstr(dest, key, value);
    else
        unset(dest, key);
    if (e->master) {
        bool used = false;
        EACH (dest, k) {
            Json *item = at(dest, k);
            if (item->key && !SAME(item->key, "unit") && !SAME(item->key, "description"))
                used = true;
        }
        if (!used && !*value)
            unset(prices, code);
        return save_prices(h, prices);
    }
    if (!manual && !report && !count(dest))
        unset(get(plan(), "costs"), code);
    snprintf(app.action, sizeof app.action, "Edit materials list %s", c.label);
    commit_list(e);
    return true;
}
static bool same_cost_row(Json *r, Json *prev) {
    if (get(prev, "manualIndex") || get(prev, "reportIndex"))
        return *id(prev) ? is(r, "id", id(prev))
                         : number(r, "manualIndex", -1) == number(prev, "manualIndex", -1) &&
                               number(r, "reportIndex", -1) == number(prev, "reportIndex", -1);
    return !get(r, "manualIndex") && !get(r, "reportIndex") && is(r, "code", text(prev, "code")) &&
           !strcmp(text(r, "levelId"), text(prev, "levelId")) &&
           json_stamp(0, get(r, "refs")) == json_stamp(0, get(prev, "refs"));
}
static void end_cost_edit(HWND h, ListEditor *e, int move, bool back, bool apply) {
    if (!e || !e->edit)
        return;
    HWND edit = e->edit, list = GetDlgItem(h, 10);
    int row = e->row, col = e->column;
    Json *r = raw_row(h, e, row);
    CostColumn c = columns[e->order[col]];
    bool valid = true, edited = false, current = cost_current(e);
    char data[MAX_PRICE_FIELD] = "";
    const char *value = data;
    double amount = 0;
    if (apply && current && r && IsWindow(edit)) {
        if (e->combo) {
            int pos = (int)SendMessageW(edit, CB_GETCURSEL, 0, 0);
            edited = pos >= 0 && pos != e->original_choice;
            if (edited) {
                if (SAME(c.id, "unit"))
                    value = pos < COUNT(cost_units) ? cost_units[pos] : NULL;
                else if (SAME(c.id, "floor"))
                    value = pos ? id(at(get(plan(), "levels"), pos - 1)) : "";
                else
                    value = cost_category(pos);
                valid = value != NULL;
            }
        } else {
            wchar_t input[MAX_PRICE_FIELD];
            GetWindowTextW(edit, input, COUNT(input));
            edited = wcscmp(e->original, input) != 0;
            if (edited) {
                valid = WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, input, -1, data, sizeof data, NULL,
                                            NULL) != 0;
                char *trimmed = data + strspn(data, " \t\r\n");
                size_t n = strlen(trimmed);
                while (n && isspace((unsigned char)trimmed[n - 1]))
                    trimmed[--n] = 0;
                value = trimmed;
                if (c.numeric && *value) {
                    double factor;
                    display_unit(r, units(plan()) >= MM, &factor);
                    valid =
                        valid && parse_cost_number(trimmed, &amount) && (SAME(c.id, "markup") || amount >= 0);
                    if (SAME(c.id, "qty") || SAME(c.id, "extra"))
                        amount /= factor;
                    else if (money_field(c.key))
                        amount *= factor;
                    valid = valid && isfinite(amount);
                }
            }
        }
    }
    if (!valid && move) {
        SendMessageW(edit, EM_SETSEL, 0, -1);
        SetDlgItemTextW(h, 30, L"Enter a valid value or press Esc to cancel.");
        return;
    }
    e->edit = NULL;
    editing_list = NULL;
    DestroyWindow(edit);
    if (edited && valid) {
        Json *before = copy(r);
        if (apply_cost_edit(h, e, r, c, value, amount)) {
            fill_list(h, e, true);
            int new_row = -1;
            Json *rows = get(e->shown, "rows");
            EACH (rows, i) {
                if (same_cost_row(raw_row(h, e, i), before)) {
                    if (new_row < 0 || abs(i - row) < abs(new_row - row))
                        new_row = i;
                }
            }
            row = new_row;
            select_cost(list, row);
        }
        drop(before);
    } else if (!valid)
        SetDlgItemTextW(h, 30, L"Invalid value. The original was kept.");
    if (move && current && row >= 0) {
        int step = back ? -1 : 1, n = ListView_GetItemCount(list);
        for (;;) {
            if (move == VK_RETURN)
                row += step;
            else {
                col += step;
                if (col < 0 || col >= e->n) {
                    col = back ? e->n - 1 : 0;
                    row += step;
                }
            }
            if (row < 0 || row >= n)
                break;
            if (cost_editable(e, raw_row(h, e, row), columns[e->order[col]].id)) {
                if (start_cost_edit(h, e, row, col))
                    return;
                break;
            }
        }
    }
    if (move || !apply)
        SetFocus(list);
}
void finish_cost_edit(void) {
    if (editing_list)
        end_cost_edit(editing_list, (ListEditor *)GetWindowLongPtrW(editing_list, DWLP_USER), 0, false, true);
}
bool materials_input(MSG *msg) {
    if (!editing_list)
        return false;
    HWND h = editing_list;
    ListEditor *e = (ListEditor *)GetWindowLongPtrW(h, DWLP_USER);
    if (!e || !e->edit)
        return false;
    HWND edit = e->edit;
    if (msg->hwnd == edit) {
        if (msg->message == WM_KEYDOWN) {
            int k = (int)msg->wParam;
            if (k == VK_ESCAPE || k == VK_RETURN || k == VK_TAB) {
                end_cost_edit(h, e, k == VK_ESCAPE ? 0 : k, GetKeyState(VK_SHIFT) < 0, k != VK_ESCAPE);
                return true;
            }
            if (GetKeyState(VK_CONTROL) < 0 && !alt_graph()) {
                if (k == 'A' && !e->combo) {
                    SendMessageW(edit, EM_SETSEL, 0, -1);
                    return true;
                }
                if (k == 'F') {
                    finish_cost_edit();
                    SetFocus(GetDlgItem(h, 22));
                    SendDlgItemMessageW(h, 22, EM_SETSEL, 0, -1);
                    return true;
                }
                if (k == 'S' || k == 'W') {
                    finish_cost_edit();
                    int cmd = shortcut_for_view(ESTIMATE, k, true, GetKeyState(VK_SHIFT) < 0, false);
                    if (cmd)
                        SendMessageW(app.main, WM_COMMAND, cmd, 0);
                    return true;
                }
            }
        }
        if (msg->message == WM_KEYDOWN || msg->message == WM_CHAR || msg->message == WM_KEYUP) {
            TranslateMessage(msg);
            DispatchMessageW(msg);
            return true;
        }
    } else if (msg->message == WM_LBUTTONDOWN || msg->message == WM_RBUTTONDOWN ||
               msg->message == WM_MBUTTONDOWN || msg->message == WM_NCLBUTTONDOWN ||
               msg->message == WM_MOUSEWHEEL || msg->message == WM_MOUSEHWHEEL) {
        COMBOBOXINFO info = {.cbSize = sizeof info};
        if (e->combo && GetComboBoxInfo(edit, &info) && info.hwndList == msg->hwnd)
            return false;
        finish_cost_edit();
    }
    return false;
}

static INT_PTR draw_grid(HWND h, ListEditor *e, NMLVCUSTOMDRAW *draw) {
    LRESULT result = CDRF_DODEFAULT;
    if (draw->nmcd.dwDrawStage == CDDS_PREPAINT)
        result = CDRF_NOTIFYITEMDRAW;
    else if (draw->nmcd.dwDrawStage == CDDS_ITEMPREPAINT)
        result = CDRF_NOTIFYPOSTPAINT;
    else if (draw->nmcd.dwDrawStage == CDDS_ITEMPOSTPAINT) {
        Json *grid = get(active_spec(e), "grid");
        HDC dc = draw->nmcd.hdc;
        HPEN pen = CreatePen(option(grid, "solid", true) ? PS_SOLID : PS_DOT, 1, GetSysColor(COLOR_3DLIGHT));
        HGDIOBJ old = SelectObject(dc, pen);
        RECT r = draw->nmcd.rc;
        if (option(grid, "horizontal", true)) {
            MoveToEx(dc, r.left, r.bottom - 1, NULL);
            LineTo(dc, r.right, r.bottom - 1);
        }
        if (flag(grid, "vertical")) {
            HWND header = ListView_GetHeader(draw->nmcd.hdr.hwndFrom);
            for (int i = 0; i < e->n; i++) {
                RECT cell;
                if (!Header_GetItemRect(header, i, &cell))
                    continue;
                MapWindowPoints(header, draw->nmcd.hdr.hwndFrom, (POINT *)&cell, 2);
                MoveToEx(dc, cell.right - 1, r.top, NULL);
                LineTo(dc, cell.right - 1, r.bottom);
            }
        }
        SelectObject(dc, old);
        DeleteObject(pen);
    }
    SetWindowLongPtrW(h, DWLP_MSGRESULT, result);
    return TRUE;
}

static void reorder_columns(HWND h, ListEditor *e) {
    int order[COUNT(columns)];
    HWND list = GetDlgItem(h, 10);
    if (!ListView_GetColumnOrderArray(list, e->n, order))
        return;
    Json *spec = active_spec(e), *cols = node(ARRAY);
    if (!spec)
        spec = put(e->src, "spec", node(OBJECT));
    for (int i = 0; i < e->n; i++) {
        Json *c = push(cols, node(OBJECT));
        setstr(c, "id", columns[e->order[order[i]]].id);
        setbool(c, "visible", true);
    }
    for (int i = 0; i < COUNT(columns); i++)
        if (!find_id(cols, columns[i].id) && (e->master ? find_id(get(spec, "columns"), columns[i].id) != NULL
                                                        : !SAME(columns[i].id, "waste"))) {
            Json *c = push(cols, node(OBJECT));
            setstr(c, "id", columns[i].id);
            setbool(c, "visible", false);
        }
    put(spec, "columns", cols);
    if (!e->master && saved_list(e)) {
        put(saved_list(e), "spec", copy(spec));
        commit_list(e);
    } else if (!e->master) {
        put(app.prefs, "estimatingListSpec", copy(spec));
        preferences_save();
    }
}
static void locate_cost(Json *refs);
static void list_controls(HWND h, ListEditor *e) {
    static const DialogAnchor anchors[] = {
        {10, GROW_X | GROW_Y}, {12, GROW_X | MOVE_Y}, {30, GROW_X | MOVE_Y},  {22, GROW_X}, {23, MOVE_X},
        {13, MOVE_Y},          {14, MOVE_Y},          {15, MOVE_Y},           {16, MOVE_Y}, {17, MOVE_Y},
        {24, MOVE_Y},          {25, MOVE_Y},          {26, MOVE_Y},           {27, MOVE_Y}, {28, MOVE_Y},
        {29, MOVE_Y},          {34, MOVE_Y},          {IDOK, MOVE_X | MOVE_Y}};
    init_dialog_layout(h, &e->frame, anchors, COUNT(anchors));
}
static int list_action(int cmd) {
    switch (cmd) {
    case COST_REPORT:
        return 20;
    case COST_MANAGE:
        return 18;
    case COST_PUSH:
        return 25;
    case COST_PULL:
        return 24;
    case SPEC:
        return 13;
    case DELETE_ITEM:
        return 15;
    case ESTIMATE_FILE:
        return 17;
    case PRINT_PLAN:
        return 26;
    default:
        return 0;
    }
}
static INT_PTR CALLBACK list_dialog(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    ListEditor *e = (ListEditor *)GetWindowLongPtrW(h, DWLP_USER);
    if (msg == WM_INITDIALOG) {
        e = (ListEditor *)lp;
        SetWindowLongPtrW(h, DWLP_USER, lp);
        SendDlgItemMessageW(h, 22, EM_SETLIMITTEXT, 255, 0);
        if (e->master) {
            SendDlgItemMessageW(h, 33, CB_ADDSTRING, 0, (LPARAM)L"Items in this plan and the master list");
            SendDlgItemMessageW(h, 33, CB_ADDSTRING, 0, (LPARAM)L"Master list entries only");
            SendDlgItemMessageW(h, 33, CB_ADDSTRING, 0, (LPARAM)L"Everything including built-in prices");
            SendDlgItemMessageW(h, 33, CB_SETCURSEL, e->show, 0);
        }
        fill_list(h, e, true);
        list_controls(h, e);
        int command = list_action(e->initial);
        if (command)
            PostMessageW(h, WM_COMMAND, command, 0);
        return TRUE;
    }
    if (!e || e->updating)
        return FALSE;
    if (msg == WM_COMMAND && LOWORD(wp) == 32) {
        if (e->edit && e->edit == (HWND)lp &&
            (HIWORD(wp) == EN_KILLFOCUS || HIWORD(wp) == CBN_KILLFOCUS || HIWORD(wp) == CBN_SELENDOK))
            PostMessageW(h, WM_APP + 54, 0, lp);
        return TRUE;
    }
    if (msg == WM_APP + 54) {
        if (e->edit && e->edit == (HWND)lp)
            finish_cost_edit();
        return TRUE;
    }
    if (msg == WM_SIZE && wp != SIZE_MINIMIZED && e->edit)
        finish_cost_edit();
    if (size_dialog(h, &e->frame, msg, wp, lp))
        return TRUE;
    if (msg == WORKSPACE_REFRESH) {
        if (cost_current(e))
            return TRUE;
        if (e->edit)
            end_cost_edit(h, e, 0, false, false);
        if (*id(e->src)) {
            Json *saved = saved_list(e);
            Json *newsrc = saved ? copy(saved) : list_source(ESTIMATE);
            drop(e->src);
            e->src = newsrc;
        }
        fill_list(h, e, true);
        return TRUE;
    }
    if (msg == WORKSPACE_ACTION) {
        if (wp == SELECT_TOOL || wp == CUT || wp == COPY_ITEM || wp == PASTE || wp == PASTE_HOLD ||
            wp == DUPLICATE_ITEM || wp == ZOOM_IN || wp == ZOOM_OUT || wp == FIT || wp == ROTATE_ITEM) {
            SetWindowLongPtrW(h, DWLP_MSGRESULT, TRUE);
            return TRUE;
        }
        if (e->master && (wp == COST_PULL || wp == COST_PUSH || wp == COST_MANAGE))
            return FALSE;
        int command = list_action((int)wp);
        if (wp == SELECT_ALL) {
            e->updating = true;
            ListView_SetItemState(GetDlgItem(h, 10), -1, LVIS_SELECTED, LVIS_SELECTED);
            e->updating = false;
            list_status(h, e);
        } else if (command) {
            if (IsWindowEnabled(GetDlgItem(h, command)))
                SendMessageW(h, WM_COMMAND, command, 0);
        } else
            return FALSE;
        SetWindowLongPtrW(h, DWLP_MSGRESULT, TRUE);
        return TRUE;
    }
    if (msg == WM_CLOSE) {
        PostMessageW(app.main, WORKSPACE_CLOSE, (WPARAM)h, 0);
        return TRUE;
    }
    if (msg == WM_DESTROY) {
        if (editing_list == h)
            editing_list = NULL;
        e->edit = NULL;
        SetWindowLongPtrW(h, DWLP_USER, 0);
        return TRUE;
    }
    int cmd = 0;
    if (msg == WM_NOTIFY) {
        NMHDR *n = (NMHDR *)lp;
        if (n->hwndFrom == ListView_GetHeader(GetDlgItem(h, 10)) && n->code == HDN_ENDDRAG)
            PostMessageW(h, WM_COMMAND, 31, 0);
        if (n->idFrom != 10)
            return FALSE;
        if (n->code == NM_CUSTOMDRAW)
            return draw_grid(h, e, (NMLVCUSTOMDRAW *)lp);
        if (n->code == LVN_ITEMCHANGED) {
            list_status(h, e);
            return FALSE;
        }
        if (n->code == NM_CLICK) {
            NMITEMACTIVATE *click = (NMITEMACTIVATE *)lp;
            if (!(click->uKeyFlags & (LVKF_CONTROL | LVKF_SHIFT | LVKF_ALT)))
                start_cost_edit(h, e, click->iItem, click->iSubItem);
            return TRUE;
        }
        if (n->code == NM_DBLCLK)
            cmd = !e->master && count(get(raw_row(h, e, -1), "refs")) ? 29 : 13;
        if (n->code == LVN_COLUMNCLICK) {
            int k = ((NMLISTVIEW *)lp)->iSubItem;
            if (k >= 0 && k < e->n) {
                if (e->edit)
                    finish_cost_edit();
                const char *key = columns[e->order[k]].id;
                bool same = e->sort && SAME(key, e->sort);
                e->sort = same && e->reverse ? NULL : key;
                e->reverse = same && !e->reverse;
                if (!e->master) {
                    Json *prefs = ensure(app.prefs, "estimatingList", OBJECT);
                    if (e->sort) {
                        Json *sort = put(prefs, "sort", node(OBJECT));
                        setstr(sort, "key", e->sort);
                        setnum(sort, "dir", e->reverse ? -1 : 1);
                    } else
                        unset(prefs, "sort");
                    preferences_save();
                }
                fill_list(h, e, false);
            }
            return TRUE;
        }
        if (n->code == LVN_KEYDOWN) {
            int key = ((NMLVKEYDOWN *)lp)->wVKey;
            if (key == VK_DELETE || key == VK_BACK)
                cmd = 15;
            if (key == VK_INSERT)
                cmd = 14;
            if (key == VK_RETURN || key == VK_F2)
                cmd = 13;
            if (key == 'A' && GetKeyState(VK_CONTROL) < 0) {
                e->updating = true;
                ListView_SetItemState(n->hwndFrom, -1, LVIS_SELECTED, LVIS_SELECTED);
                e->updating = false;
                list_status(h, e);
                return TRUE;
            }
        }
    } else if (msg == WM_COMMAND)
        cmd = LOWORD(wp);
    else
        return FALSE;
    if (e->edit) {
        end_cost_edit(h, e, 0, false, cmd != IDCANCEL);
        if (cmd == IDCANCEL)
            return TRUE;
    }
    if (cmd == IDCANCEL) {
        e->updating = true;
        ListView_SetItemState(GetDlgItem(h, 10), -1, 0, LVIS_SELECTED);
        e->updating = false;
        list_status(h, e);
        SetFocus(GetDlgItem(h, 10));
        return TRUE;
    }
    if (cmd == IDOK) {
        PostMessageW(app.main, WORKSPACE_CLOSE, (WPARAM)h, 0);
        return TRUE;
    }
    if (cmd == 22) {
        if (HIWORD(wp) == EN_CHANGE) {
            wchar_t query[256];
            GetDlgItemTextW(h, 22, query, COUNT(query));
            WideCharToMultiByte(CP_UTF8, 0, query, -1, e->query, COUNT(e->query), NULL, NULL);
            fill_list(h, e, false);
        }
        return TRUE;
    }
    switch (cmd) {
    case 11:
        change_source(h, e, choose_scope(h));
        break;
    case 13:
    case 14:
        edit_cost(h, e, cmd == 14);
        break;
    case 15:
        remove_rows(h, e);
        break;
    case 16:
        edit_defaults(h, e);
        break;
    case 17:
        export_materials(h, e);
        return TRUE;
    case 18: {
        Json *s = manage_lists(h);
        if (!s && *id(e->src)) {
            Json *old = saved_list(e);
            s = old ? copy(old) : list_source(ESTIMATE);
        }
        change_source(h, e, s);
        break;
    }
    case 19:
    case 20:
        save_as(h, e, cmd == 20);
        break;
    case 21:
        if (!workspace_show(e->master ? ESTIMATE : COST_MASTER))
            costs_command(e->master ? ESTIMATE : COST_MASTER);
        return TRUE;
    case 23:
        update_spec(h, e);
        break;
    case 24:
        if (e->master)
            import_prices(h);
        else
            update_prices(h, e, false);
        break;
    case 25:
        if (!e->master)
            update_prices(h, e, true);
        else if (native_prompt(h, L"Remove all saved master prices? This applies to every plan.",
                               L"Master List", MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING) == IDYES)
            save_prices(h, node(OBJECT));
        break;
    case 26: {
        if (e->master || flag(e->shown, "limited"))
            return TRUE;
        wchar_t name[512];
        GetWindowTextW(h, name, COUNT(name));
        Json *report = export_costs(e, false);
        if (!print_materials(h, report, active_spec(e), name))
            native_prompt(h, L"Could not print this materials list.", L"Print", MB_ICONWARNING);
        drop(report);
        return TRUE;
    }
    case 27:
    case 28: {
        e->sum = IsDlgButtonChecked(h, 27) == BST_CHECKED;
        e->group = IsDlgButtonChecked(h, 28) == BST_CHECKED;
        Json *prefs = ensure(app.prefs, "estimatingList", OBJECT);
        setbool(prefs, "sumSimilar", e->sum);
        setbool(prefs, "group", e->group);
        preferences_save();
        break;
    }
    case 29: {
        Json *refs = node(ARRAY), *seen = node(OBJECT);
        HWND grid = GetDlgItem(h, 10);
        for (int i = ListView_GetNextItem(grid, -1, LVNI_SELECTED); i >= 0 && count(refs) <= COUNT(app.others);
             i = ListView_GetNextItem(grid, i, LVNI_SELECTED)) {
            Json *items = get(raw_row(h, e, i), "refs");
            EACH (items, k) {
                const char *key = str(at(items, k));
                if (*key && !get(seen, key)) {
                    setbool(seen, key, true);
                    push(refs, string_value(key));
                    if (count(refs) > COUNT(app.others))
                        break;
                }
            }
        }
        drop(seen);
        if (count(refs))
            locate_cost(refs);
        drop(refs);
        return TRUE;
    }
    case 34:
        reset_prices(h, e);
        break;
    case 31:
        reorder_columns(h, e);
        break;
    case 33:
        if (!e->master || HIWORD(wp) != CBN_SELCHANGE)
            return FALSE;
        e->show = (int)SendDlgItemMessageW(h, 33, CB_GETCURSEL, 0, 0);
        break;
    default:
        return FALSE;
    }
    fill_list(h, e, true);
    return TRUE;
}
static void locate_cost(Json *refs) {
    Json *p = plan(), *levels = get(p, "levels");
    int floor = -1;
    EACH (refs, i) {
        const char *ref = str(at(refs, i));
        Json *o = drawing_entity(p, ref);
        if (!o)
            continue;
        Json *base = get(o, "wallId") ? host(p, o) : o;
        const char *target = text(base, "levelId");
        if (!*target)
            target = id(site_floor(p));
        EACH (levels, j)
            if (SAME(target, id(at(levels, j)))) {
                if (floor < 0) {
                    set_tool(SELECT_TOOL);
                    show_view(PLAN_VIEW);
                    if (j != app.level)
                        change_floor(j);
                    select_one(NULL);
                    floor = j;
                }
                if (j == floor && !selected(o))
                    toggle_selection(o);
            }
    }
    if (floor >= 0) {
        zoom_to_selection();
        update_ui();
        refresh();
    }
}
static void destroy_list_editor(void *data) {
    ListEditor *e = data;
    if (e->font)
        DeleteObject(e->font);
    drop(e->src);
    drop(e->master_spec);
    drop(e->raw);
    drop(e->shown);
    free(e);
}
void cost_checks(HMENU menu) {
    HWND active = workspace_active();
    ListEditor *e = active && active == workspace_find(ESTIMATE)
                        ? (ListEditor *)GetWindowLongPtrW(active, DWLP_USER)
                        : NULL;
    bool live = e && !is(e->src, "kind", "report");
    EnableMenuItem(menu, COST_SELECTED, MF_BYCOMMAND | (!active && selection_count() ? MF_ENABLED : MF_GRAYED));
    EnableMenuItem(menu, COST_ROOM, MF_BYCOMMAND | (!active && selected_cost_room() ? MF_ENABLED : MF_GRAYED));
    EnableMenuItem(menu, COST_REPORT, MF_BYCOMMAND | (live ? MF_ENABLED : MF_GRAYED));
    EnableMenuItem(menu, COST_PULL, MF_BYCOMMAND | (live ? MF_ENABLED : MF_GRAYED));
    EnableMenuItem(menu, COST_PUSH, MF_BYCOMMAND | (e ? MF_ENABLED : MF_GRAYED));
}
bool costs_command(int cmd) {
    if (cmd != ESTIMATE && cmd != ESTIMATE_FILE && (cmd < COST_FLOOR || cmd > COST_PUSH))
        return false;
    int kind = cmd == COST_MASTER ? COST_MASTER : ESTIMATE;
    HWND open = workspace_find(kind);
    if (open && (cmd == COST_MASTER || cmd == COST_REPORT || cmd == COST_PUSH || cmd == COST_PULL)) {
        workspace_show(kind);
        if (cmd != COST_MASTER)
            workspace_command(cmd);
        return true;
    }
    Json *src = cmd == COST_MANAGE     ? manage_lists(app.main)
                : cmd == ESTIMATE_FILE ? choose_scope(app.main)
                                       : list_source(cmd);
    if (!src) {
        if (cmd == COST_MANAGE && open)
            SendMessageW(open, WORKSPACE_REFRESH, 0, 0);
        if (cmd == COST_SELECTED || cmd == COST_ROOM)
            notice(cmd == COST_ROOM ? L"Select a room in the floor plan first."
                                    : L"Select one or more items in the plan first.");
        return true;
    }
    if (!get(src, "spec") && !is(src, "kind", "report"))
        put(src, "spec", copy(get(app.prefs, "estimatingListSpec")));
    Json *prefs = get(app.prefs, "estimatingList");
    if (open && cmd != ESTIMATE_FILE) {
        ListEditor *e = (ListEditor *)GetWindowLongPtrW(open, DWLP_USER);
        change_source(open, e, src);
        workspace_show(kind);
        return true;
    }
    ListEditor *e = calloc(1, sizeof *e);
    if (!e) {
        drop(src);
        return true;
    }
    *e = (ListEditor){.src = src,
                      .master = cmd == COST_MASTER,
                      .initial = cmd == COST_MANAGE ? 0 : cmd,
                      .sum = option(prefs, "sumSimilar", true),
                      .group = option(prefs, "group", true),
                      .master_spec = node(OBJECT)};
    Json *sort = get(prefs, "sort");
    int sorted = column_index(text(sort, "key"));
    if (!e->master && sorted >= 0) {
        e->sort = columns[sorted].id;
        e->reverse = num(sort, "dir") < 0;
    }
    Json *cols = put(e->master_spec, "columns", node(ARRAY));
    const char *keys[] = {"code",  "item",     "unit",         "unitCost", "labor", "equipment", "markup",
                          "waste", "supplier", "manufacturer", "size",     "notes", "category"};
    for (int i = 0; i < COUNT(keys); i++)
        setstr(push(cols, node(OBJECT)), "id", keys[i]);
    if (cmd == ESTIMATE_FILE) {
        e->raw = materials_list(plan(), e->src, e->sum);
        e->shown = materials_view(e->raw, active_spec(e), "", NULL, false);
        export_materials(app.main, e);
        destroy_list_editor(e);
    } else if (!workspace_open(kind, 203, list_dialog, e, destroy_list_editor)) {
        destroy_list_editor(e);
        notice(L"Could not open the materials tab. Close an unused view and try again.");
    } else if (kind == ESTIMATE)
        workspace_label(workspace_find(kind), text(src, "name"));
    return true;
}
bool show_materials_list(const char *list_id) {
    Json *src = copy(find_id(get(plan(), "materialsLists"), list_id));
    if (!src)
        return false;
    if (!workspace_find(ESTIMATE))
        costs_command(ESTIMATE);
    HWND h = workspace_find(ESTIMATE);
    if (!h) {
        drop(src);
        return false;
    }
    change_source(h, (ListEditor *)GetWindowLongPtrW(h, DWLP_USER), src);
    return workspace_show(ESTIMATE);
}
