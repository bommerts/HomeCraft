#include "desktop.h"
#include <ctype.h>
#include <wctype.h>

Json *note_styles(Json *p) {
    Json *list = get(settings(p), "textStyles");
    return count(list) ? list : property(app.lib.data, "annotation.styles");
}
Json *note_types(Json *p) {
    Json *list = get(settings(p), "noteTypes");
    return count(list) ? list : property(app.lib.data, "annotation.notes");
}
Json *note_style(Json *p, Json *o) {
    Json *list = note_styles(p);
    const char *name = text(o, "style");
    if (!*name)
        name = text(get(settings(p), "textDefaults"), "style");
    Json *st = find_id(list, *name ? name : "default");
    return st ? st : at(list, 0);
}
const char *note_layer(Json *o) {
    if (*text(o, "layer"))
        return text(o, "layer");
    const char *k = text(property(app.lib.data, "annotation.layers"), text(o, "kind"));
    return *k ? k : "text";
}
Json *note_numbers(Json *p) {
    Json *list = get(p, "annotations"), *result = node(OBJECT);
    int n = count(list);
    if (!n)
        return result;
    bool *used = calloc((size_t)n + 2, sizeof *used);
    if (!used)
        return result;
    EACH (list, i) {
        Json *o = at(list, i);
        double num0 = num(o, "num");
        if (is(o, "kind", "note") && num0 > 0 && num0 <= n && floor(num0) == num0)
            used[(int)num0] = true;
    }
    int current = 1;
    EACH (list, i) {
        Json *o = at(list, i);
        if (!is(o, "kind", "note"))
            continue;
        double num0 = num(o, "num");
        if (num0 <= 0 || floor(num0) != num0) {
            while (current <= n && used[current])
                current++;
            num0 = current++;
        }
        setnum(result, id(o), num0);
    }
    free(used);
    return result;
}
static int by_note(const void *left, const void *right) {
    Json *a = *(Json *const *)left, *b = *(Json *const *)right;
    double d = num(a, "num") - num(b, "num");
    return d < 0 ? -1 : d > 0 ? 1 : (int)(num(a, "index") - num(b, "index"));
}
Json *note_rows(Json *p, Json *schedule, Json *numbers) {
    Json *own = numbers ? NULL : note_numbers(p);
    if (!numbers)
        numbers = own;
    Json *list = get(p, "annotations"), *rows = node(ARRAY);
    size_t budget = LIMIT;
    EACH (list, i) {
        Json *o = at(list, i);
        if (!is(o, "kind", "note") ||
            (!flag(schedule, "allFloors") && *text(schedule, "levelId") &&
             !is(o, "levelId", text(schedule, "levelId"))) ||
            (*text(schedule, "type") && !is(schedule, "type", "all") && !is(o, "type", text(schedule, "type"))))
            continue;
        char *expanded = expand_text(p, text(o, "levelId"), text(o, "text"));
        size_t bytes = strlen(expanded) + 128;
        if (bytes > budget) {
            free(expanded);
            break;
        }
        budget -= bytes;
        Json *row = push(rows, node(OBJECT));
        setnum(row, "num", num(numbers, id(o)));
        setnum(row, "index", i);
        setstr(row, "id", id(o));
        setstr(row, "type", text(o, "type"));
        setstr(row, "text", expanded);
        free(expanded);
    }
    if (count(rows) > 1)
        qsort(rows->child, (size_t)count(rows), sizeof *rows->child, by_note);
    drop(own);
    return rows;
}
static bool macro_char(char c, bool first) {
    return c == '_' || (c >= 'A' && c <= 'Z') || (c >= 'a' && c <= 'z') ||
           (!first && ((c >= '0' && c <= '9') || c == '.'));
}
bool valid_macro(const char *name) {
    if (!name || !*name)
        return false;
    for (int i = 0; name[i]; i++)
        if (i >= 255 || !macro_char(name[i], !i))
            return false;
    return true;
}
static const char *builtin_macro(Json *p, const char *level, const char *name, char buf[4096]) {
    if (SAME(name, "degree"))
        return "°";
    if (SAME(name, "plus_minus"))
        return "±";
    if (SAME(name, "diameter"))
        return "⌀";
    if (SAME(name, "centerline"))
        return "℄";
    if (SAME(name, "squared"))
        return "²";
    if (SAME(name, "floor_name"))
        return text(find_id(get(p, "levels"), level ? level : ""), "name");
    wchar_t w[1024] = {0};
    if (SAME(name, "file")) {
        const wchar_t *file = wcsrchr(app.path, L'\\');
        file = file ? file + 1 : app.path;
        if (!WideCharToMultiByte(CP_UTF8, 0, file, -1, buf, 4096, NULL, NULL))
            buf[0] = 0;
        return buf;
    }
    if (SAME(name, "time"))
        GetTimeFormatEx(LOCALE_NAME_USER_DEFAULT, TIME_NOSECONDS, NULL, NULL, w, COUNT(w));
    else if (SAME(name, "date") || SAME(name, "date.long") || SAME(name, "date.short")) {
        DWORD flags = SAME(name, "date.long") ? DATE_LONGDATE : DATE_SHORTDATE;
        if (SAME(name, "date.short"))
            GetDateFormatEx(LOCALE_NAME_USER_DEFAULT, 0, NULL, L"M/d/yy", w, COUNT(w), NULL);
        else
            GetDateFormatEx(LOCALE_NAME_USER_DEFAULT, flags, NULL, NULL, w, COUNT(w), NULL);
    } else
        return NULL;
    if (!WideCharToMultiByte(CP_UTF8, 0, w, -1, buf, 4096, NULL, NULL))
        buf[0] = 0;
    return buf;
}
/* Limit both the expanded text and the number of substitutions in self-referencing definitions. */
typedef struct {
    char *s;
    size_t n, cap;
    int tokens;
    Json *macros;
} Expansion;
static void append_text(Expansion *out, const char *s, size_t n) {
    const size_t limit = 4u * NOTE_MAX_TEXT;
    if (n > limit - out->n) {
        n = limit - out->n;
        while (n && ((unsigned char)s[n] & 0xc0) == 0x80)
            n--;
    }
    size_t total = n + out->n + 1;
    if (total > out->cap) {
        size_t cap = out->cap ? out->cap : 64;
        while (cap < total)
            cap *= 2;
        out->s = resize(out->s, cap);
        out->cap = cap;
    }
    memcpy(out->s + out->n, s, n);
    out->n += n;
    out->s[out->n] = 0;
}
static void expand_part(Expansion *out, Json *p, const char *level, const char *s, int depth) {
    Json *macros = out->macros;
    while (*s && out->n < 4u * NOTE_MAX_TEXT) {
        const char *from = strchr(s, '%');
        if (!from || out->tokens >= 4096) {
            append_text(out, s, strlen(s));
            return;
        }
        append_text(out, s, (size_t)(from - s));
        const char *end = from + 1;
        while (end - from <= 255 && macro_char(*end, end == from + 1))
            end++;
        if (end == from + 1 || *end != '%') {
            append_text(out, "%", 1);
            s = from + 1;
            continue;
        }
        out->tokens++;
        char name[256], buf[4096];
        size_t n = (size_t)(end - from - 1);
        memcpy(name, from + 1, n);
        name[n] = 0;
        Json *custom = NULL;
        EACH (macros, i)
            if (is(at(macros, i), "name", name)) {
                custom = at(macros, i);
                break;
            }
        if (custom && depth < 4)
            expand_part(out, p, level, text(custom, "value"), depth + 1);
        else {
            const char *value = custom ? text(custom, "value") : builtin_macro(p, level, name, buf);
            if (value)
                append_text(out, value, strlen(value));
            else
                append_text(out, from, (size_t)(end - from + 1));
        }
        s = end + 1;
    }
}
char *expand_with_macros(Json *p, const char *level, const char *s, Json *macros) {
    Expansion out = {.macros = macros};
    expand_part(&out, p, level, s ? s : "", 0);
    if (!out.s)
        append_text(&out, "", 0);
    return out.s;
}
char *expand_text(Json *p, const char *level, const char *s) {
    return expand_with_macros(p, level, s, get(settings(p), "textMacros"));
}
Json *label_target(Json *p, Json *o) {
    Json *ref = get(o, "target");
    const char *sets[] = {"walls",          "objects",       "openings",         "roomTags",
                          "cadShapes",      "cadBlocks",     "mepRuns",          "stairs",
                          "beams",          "decks",         "roofPlanes",       "slabs",
                          "piers",          "fences",        "countertops",      "backsplashes",
                          "cameras",        "ceilingPlanes", "moldingPolylines", "dimensions",
                          "terrainWalls",   "siteFeatures",  "gableLines",       "propertyLines",
                          "framingMembers", "framingLines",  "skylights",        "dormers",
                          "cornerTrims"};
    for (int i = 0; i < COUNT(sets); i++) {
        if (*text(ref, "type") && !is(ref, "type", entity_type(sets[i])) && !is(ref, "type", sets[i]) &&
            !(SAME(sets[i], "mepRuns") && is(ref, "type", "mepRun")))
            continue;
        Json *item = find_id(get(p, sets[i]), id(ref));
        if (item)
            return item;
    }
    return NULL;
}
V label_tip(Json *p, Json *o) {
    Json *item = label_target(p, o), *w = host(p, item);
    if (w)
        return along(w, num(item, "offset"));
    if (get(item, "a") && get(item, "b"))
        return mul(add(pt(item, "a"), pt(item, "b")), .5);
    if (get(item, "x") && get(item, "y"))
        return xy(item);
    if (get(item, "at")) {
        if (p == plan())
            for (int i = 0; i < app.faces.n; i++)
                if (app.faces.room[i].tag == item)
                    return app.faces.room[i].label;
        return pt(item, "at");
    }
    return pt(o, "tip");
}
char *note_text(Json *p, Json *o) {
    const char *src = text(o, "text");
    char label[128];
    if (!*src && is(o, "kind", "label")) {
        Json *item = label_target(p, o), *ref = get(o, "target");
        if (item && is(ref, "type", "opening")) {
            int width = (int)clamp(round(num(item, "width")), 0, 100000),
                height = (int)clamp(round(num(item, "height")), 0, 100000);
            snprintf(label, sizeof label, "%d%d%d%d", width / 12, width % 12, height / 12, height % 12);
            src = label;
        } else if (item && is(ref, "type", "object")) {
            src = text(item, "label");
            if (!*src)
                src = text(definition(app.lib, item), "name");
            if (!*src)
                src = "Object";
        } else if (item && is(ref, "type", "room"))
            src = room_name(app.lib, p, item);
        else if (item && is(ref, "type", "wall"))
            src = *text(item, "name") ? text(item, "name") : "Wall";
        else
            src = *text(item, "name") ? text(item, "name") : text(ref, "type");
    }
    return expand_text(p, text(o, "levelId"), src);
}
static wchar_t *wide_note(const char *s) {
    int n = MultiByteToWideChar(CP_UTF8, 0, s, -1, NULL, 0);
    if (n <= 0 || n > 4 * NOTE_MAX_TEXT + 1)
        n = 1;
    wchar_t *buf = resize(NULL, (size_t)n * sizeof *buf);
    wide(buf, n, s);
    return buf;
}
static void note_wrap(NoteBox *b, const wchar_t *text0, int limit) {
    size_t len = wcslen(text0);
    size_t capacity = len + 2 < NOTE_MAX_LINES ? len + 2 : NOTE_MAX_LINES;
    b->lines = resize(NULL, capacity * sizeof *b->lines);
    b->content = resize(NULL, (len + capacity + 2) * sizeof(wchar_t));
    wchar_t *out = b->content;
    const wchar_t *s = text0;
    for (;;) {
        const wchar_t *end = wcspbrk(s, L"\r\n");
        if (!end)
            end = text0 + len;
        do {
            size_t n = (size_t)(end - s), next = n;
            if (limit > 0 && n > (size_t)limit) {
                size_t k = (size_t)limit;
                while (k > 0 && !iswspace(s[k]))
                    k--;
                if (!k)
                    k = (size_t)limit;
                if (k && IS_HIGH_SURROGATE(s[k - 1]) && IS_LOW_SURROGATE(s[k]))
                    k = k > 1 ? k - 1 : k + 1;
                n = next = k;
                while (n && iswspace(s[n - 1]))
                    n--;
                while (s + next < end && iswspace(s[next]))
                    next++;
            }
            b->lines[b->n++] = out;
            memcpy(out, s, n * sizeof(wchar_t));
            out[n] = 0;
            out += n + 1;
            if (!limit)
                b->width = fmax(b->width, (n ? n : 1) * b->size * .6 * (b->bold ? 1.05 : 1));
            if (b->n >= NOTE_MAX_LINES)
                return;
            s += next;
        } while (s < end);
        if (!*end)
            return;
        s = end + 1;
        if (*end == L'\r' && *s == L'\n')
            s++;
    }
}
NoteBox note_box(Json *p, Json *o) {
    Json *style = note_style(p, o);
    NoteBox b = {.size = clamp(number(o, "size", number(style, "size", 6)), .01, 10000),
                 .angle = num(o, "angle"),
                 .at = pt(o, "at"),
                 .bold = option(o, "bold", flag(style, "bold")),
                 .italic = option(o, "italic", flag(style, "italic")),
                 .underline = option(o, "underline", flag(style, "underline")),
                 .ink = get(o, "color") ? text(o, "color") : text(style, "color"),
                 .fill = get(o, "fill") ? text(o, "fill") : text(style, "fill")};
    if (flag(o, "rich"))
        b.width = fmax(0, num(o, "width"));
    int limit = b.width > 0 ? (int)clamp(floor(b.width / (.6 * b.size)), 1, 4 * NOTE_MAX_TEXT) : 0;
    char *src = note_text(p, o);
    wchar_t *w = wide_note(src);
    free(src);
    note_wrap(&b, w, limit);
    free(w);
    b.height = b.n * b.size * 1.2;
    b.left = is(o, "align", "center") ? -b.width * .5 : is(o, "align", "right") ? -b.width : 0;
    return b;
}
void free_note_box(NoteBox *b) {
    free(b->content);
    free(b->lines);
    *b = (NoteBox){0};
}
V note_location(NoteBox *b, double x, double y) {
    return add(b->at, rotate(v(x, y), b->angle));
}
V note_leader(NoteBox *b, V toward) {
    V l = note_location(b, b->left - b->size * .3, b->size * .6),
      r = note_location(b, b->left + b->width + b->size * .3, b->size * .6);
    return dist(l, toward) <= dist(r, toward) ? l : r;
}

typedef struct {
    Json *o;
    const char *key;
    char *text0;
} TextChange;
typedef struct {
    wchar_t *query, *replacement;
    int qn, rn;
    bool match_case, whole, replace;
    TextChange *items;
    size_t budget;
    int count, capacity, found;
    bool failed;
    PlanTextResults *results;
    Json *owner;
    const char *group;
} NoteSearch;
static bool word(wchar_t c) {
    WORD type = 0;
    return c == L'_' || (GetStringTypeW(CT_CTYPE1, &c, 1, &type) && (type & (C1_ALPHA | C1_DIGIT)));
}
static bool replace_field(NoteSearch *f, Json *o, const char *key) {
    const char *original = text(o, key);
    if (!*original || f->failed)
        return false;
    wchar_t *src = wide_note(original);
    size_t n = wcslen(src), pos = 0, taken = 0, len = 0;
    if (!n && *original && f->replace) {
        f->failed = true;
        free(src);
        return false;
    }
    wchar_t *out = NULL;
    bool hit = false;
    int before = f->found;
    /* Linguistic search also matches across soft hyphens and variation
       selectors. Replacing such a match can erase part of a symbol. */
    size_t matched = (size_t)f->qn;
    while (pos + matched <= n) {
        int k = FindStringOrdinal(FIND_FROMSTART, src + pos, (int)(n - pos), f->query, f->qn, !f->match_case);
        if (k < 0)
            break;
        pos += (size_t)k;
        if (f->whole && ((pos && word(src[pos - 1])) || word(src[pos + matched]))) {
            pos++;
            continue;
        }
        hit = true;
        f->found++;
        if (f->replace) {
            if (len + pos - taken + f->rn > NOTE_MAX_TEXT) {
                f->failed = true;
                break;
            }
            if (!out)
                out = resize(NULL, ((size_t)NOTE_MAX_TEXT + 1) * sizeof(wchar_t));
            memcpy(out + len, src + taken, (pos - taken) * sizeof(wchar_t));
            len += pos - taken;
            memcpy(out + len, f->replacement, (size_t)f->rn * sizeof(wchar_t));
            len += f->rn;
        }
        pos += matched;
        taken = pos;
    }
    if (out && !f->failed) {
        if (len + n - taken > NOTE_MAX_TEXT)
            f->failed = true;
        else {
            memcpy(out + len, src + taken, (n - taken + 1) * sizeof(wchar_t));
            int bytes = WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, out, -1, NULL, 0, NULL, NULL);
            if (!bytes || f->budget < (size_t)bytes + sizeof(TextChange))
                f->failed = true;
            else {
                f->budget -= (size_t)bytes + sizeof(TextChange);
                char *value = resize(NULL, (size_t)bytes);
                WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, out, -1, value, bytes, NULL, NULL);
                if (f->count >= f->capacity) {
                    f->capacity = f->capacity ? f->capacity * 2 : 64;
                    f->items = resize(f->items, (size_t)f->capacity * sizeof(TextChange));
                }
                f->items[f->count++] = (TextChange){o, key, value};
            }
        }
    }
    free(out);
    free(src);
    if (hit && f->results) {
        int index = f->results->fields++;
        if (index < COUNT(f->results->entries))
            f->results->entries[index] = (PlanTextMatch){f->owner, f->group, key, original, f->found - before};
    }
    return hit;
}
static int finish_replacements(NoteSearch *f) {
    for (int i = 0; i < f->count; i++) {
        TextChange *t = f->items + i;
        if (!f->failed)
            setstr(t->o, t->key, t->text0);
        free(t->text0);
    }
    free(f->query);
    free(f->replacement);
    free(f->items);
    return f->failed ? -1 : f->found;
}
bool rename_macro(Json *annotations, Json *macros, const char *old_name, const char *new_name) {
    if (!valid_macro(old_name) || !valid_macro(new_name))
        return false;
    if (SAME(old_name, new_name))
        return true;
    char from[260], to[260];
    snprintf(from, sizeof from, "%%%s%%", old_name);
    snprintf(to, sizeof to, "%%%s%%", new_name);
    NoteSearch f = {.query = wide_note(from),
                    .replacement = wide_note(to),
                    .match_case = true,
                    .replace = true,
                    .budget = LIMIT};
    f.qn = (int)wcslen(f.query);
    f.rn = (int)wcslen(f.replacement);
    const char *keys[] = {"text", "lower", "tag", "title"};
    EACH (annotations, i) {
        Json *o = at(annotations, i);
        for (int j = 0; j < COUNT(keys); j++)
            if (strstr(text(o, keys[j]), from))
                replace_field(&f, o, keys[j]);
    }
    EACH (macros, i)
        if (strstr(text(at(macros, i), "value"), from))
            replace_field(&f, at(macros, i), "value");
    return finish_replacements(&f) >= 0;
}
static bool searched_object_group(const char *group) {
    static const char *const skip[] = {"levels",     "layerSets",   "userLayers",      "textures",
                                       "wallTypes",  "roomTypes",   "renderBackdrops", "layoutImages",
                                       "cadImports", "cadData",     "framingOverview", "layerLocks",
                                       "rendering",  "renderViews", "layers3d"};
    for (int i = 0; i < COUNT(skip); i++)
        if (SAME(group, skip[i]))
            return false;
    return true;
}
static int scan_plan_text(Json *p, Json *params, const char *level, bool replace, bool select_hits,
                          PlanTextResults *results) {
    if (!*text(params, "find"))
        return 0;
    NoteSearch f = {.results = results,
                    .query = wide_note(text(params, "find")),
                    .replacement = wide_note(text(params, "repl")),
                    .match_case = flag(params, "matchCase"),
                    .whole = flag(params, "whole"),
                    .replace = replace,
                    .budget = LIMIT};
    f.qn = (int)wcslen(f.query);
    f.rn = (int)wcslen(f.replacement);
    if (!f.qn || (replace && !f.rn && *text(params, "repl"))) {
        free(f.query);
        free(f.replacement);
        return !f.qn ? 0 : -1;
    }
    if (select_hits)
        select_one(NULL);
    bool names = flag(params, "names");
    const char *fields[] = {"text",  "label",   "name",        "title",  "note",
                            "notes", "caption", "description", "comment"};
    EACH (p, index) {
        Json *list = at(p, index);
        if (list->kind != ARRAY || !list->key)
            continue;
        const char *group = list->key;
        bool dims = SAME(group, "dimensions"), notes = SAME(group, "annotations");
        if (!dims && !notes && (!names || !searched_object_group(group)))
            continue;
        bool drawn = select_hits && entity_collection(group) && !SAME(group, "cadBlockDefs");
        f.group = group;
        EACH (list, i) {
            Json *o = at(list, i);
            if (!o || o->kind != OBJECT || (!notes && !dims && !*id(o)))
                continue;
            bool global = !*text(o, "levelId") || is(o, "kind", "north");
            if (level && !global && !is(o, "levelId", level))
                continue;
            f.owner = o;
            bool hit = false;
            if (names) {
                for (int j = 0; j < COUNT(fields); j++)
                    hit |= replace_field(&f, o, fields[j]);
            } else if (notes) {
                hit = replace_field(&f, o, "text");
                if (is(o, "kind", "note-schedule"))
                    hit |= replace_field(&f, o, "title");
            }
            if (dims) {
                hit |= replace_field(&f, o, "textOverride");
                Json *exts = get(o, "exts");
                EACH (exts, j) {
                    Json *seg = get(at(exts, j), "seg");
                    hit |= replace_field(&f, seg, "lead");
                    hit |= replace_field(&f, seg, "trail");
                }
            } else if (notes) {
                if (is(o, "kind", "callout") || is(o, "kind", "marker"))
                    hit |= replace_field(&f, o, "lower");
                else if (is(o, "kind", "cloud"))
                    hit |= replace_field(&f, o, "tag");
            }
            if (hit && drawn && (global || here(o)) && app.others_count < COUNT(app.others) &&
                !item_locked(o)) {
                /* Each object is visited exactly once, even if multiple fields match. */
                if (!app.sel)
                    select_one(o);
                else
                    app.others[app.others_count++] = o;
            }
            if (f.failed)
                break;
        }
        if (f.failed)
            break;
    }
    return finish_replacements(&f);
}
int find_plan_text(Json *p, Json *params, const char *level, PlanTextResults *results) {
    results->fields = 0;
    return scan_plan_text(p, params, level, false, false, results);
}
int replace_text(Json *p, Json *params, const char *level, bool replace, bool select_hits) {
    return scan_plan_text(p, params, level, replace, select_hits, NULL);
}
static const char *use(const char *s, const char *fallback) {
    return *s ? s : fallback;
}
static Json *make_annotation(int cmd, V a, V b, Json *pts, Json *target, bool draft) {
    Json *p = plan(), *cfg = get(settings(p), "textDefaults"), *st = note_style(p, NULL);
    double size = number(st, "size", number(cfg, "size", 6));
    const char *kind = cmd == NOTE_LABEL                       ? "label"
                       : cmd == NOTE_NORTH                     ? "north"
                       : cmd == NOTE_CLOUD                     ? "cloud"
                       : cmd == ARROW                          ? "arrow"
                       : cmd == NOTE_MARK || cmd == NOTE_POINT ? "marker"
                       : cmd == NOTE_LIST                      ? "note-schedule"
                       : cmd == NOTE_FLAG                      ? "note"
                       : cmd == NOTE_CALLOUT                   ? "callout"
                                                               : "text";
    Json *o = NULL;
    if (cmd == NOTE_LABEL && (!target || !*id(target)))
        return NULL;
    if (!draft && cmd == NOTE_NORTH) {
        Json *list = get(p, "annotations");
        EACH (list, i)
            if (is(at(list, i), "kind", "north")) {
                o = at(list, i);
                break;
            }
    }
    if ((cmd == NOTE_CLOUD && count(pts) < 3) || (cmd == ARROW && count(pts) < 2))
        return NULL;
    if (draft) {
        o = node(OBJECT);
        setstr(o, "id", "preview");
        setstr(o, "levelId", level_id());
    } else if (!o)
        o = create(p, "annotations", level_id());
    setstr(o, "kind", kind);
    if (cmd == NOTE_CLOUD || cmd == ARROW) {
        put(o, "pts", copy(pts));
        if (cmd == NOTE_CLOUD)
            setnum(o, "arc", number(cfg, "cloudArc", 15));
        else {
            setstr(o, "head", use(text(cfg, "arrow"), "arrow"));
            setnum(o, "size", fmax(6, size * 1.4));
        }
        return o;
    }
    setpt(o, "at", a);
    setnum(o, "size", size);
    if (cmd == NOTE_NORTH) {
        setnum(o, "size", number(cfg, "northSize", 48));
        setstr(o, "style", use(text(cfg, "northStyle"), "classic"));
        if (dist(a, b) * fmax(.05, tool_zoom()) > 6) {
            double step = (app.drag_shift || keydown(VK_SHIFT)) ? 1 : 5,
                   angle = atan2(b.x - a.x, a.y - b.y) * 180 / PI;
            setnum(draft ? o : settings(p), draft ? "_north" : "northAngle",
                   fmod(360 + floor(angle / step + .5) * step, 360));
        }
    } else if (cmd == NOTE_MARK || cmd == NOTE_POINT) {
        setstr(o, "style", cmd == NOTE_POINT ? "point" : use(text(cfg, "markerStyle"), "point"));
        setnum(o, "size", cmd == NOTE_POINT ? 8 : 12);
    } else if (cmd == NOTE_LIST)
        setstr(o, "title", "Notes");
    else if (cmd == NOTE_CALLOUT || cmd == NOTE_FLAG || cmd == NOTE_LABEL) {
        setpt(o, "at", b);
        setpt(o, "tip", a);
        if (cmd == NOTE_CALLOUT) {
            setstr(o, "shape", use(text(cfg, "calloutShape"), "circle"));
            setstr(o, "arrow", use(text(cfg, "arrow"), "arrow"));
        } else if (cmd == NOTE_FLAG)
            setstr(o, "type", id(at(note_types(p), 0)));
        else {
            Json *ref = put(o, "target", node(OBJECT));
            setstr(ref, "type", entity_type(automatic_room(target) ? "roomTags" : entity_group(p, target)));
            setstr(ref, "id", id(target));
            setstr(o, "arrow", use(text(cfg, "arrow"), "arrow"));
        }
    } else {
        setstr(o, "style", id(st));
        setstr(o, "align", use(text(cfg, "align"), "left"));
        setstr(o, "text", "");
        if (cmd == NOTE_RICH) {
            setbool(o, "rich", true);
            setnum(o, "width", fabs(a.x - b.x) > 2 ? fabs(a.x - b.x) : number(cfg, "richWidth", 96));
            setpt(o, "at", v(fmin(a.x, b.x), fmin(a.y, b.y)));
        } else if (cmd == NOTE_LEADER && count(pts) > 1) {
            setbool(o, "rich", true);
            V tip = xy(at(pts, 0)), end = xy(at(pts, count(pts) - 1));
            setpt(o, "at", sub(end, v(0, size * .6)));
            setstr(o, "align",
                   fabs(end.x - tip.x) < .3 * fabs(end.y - tip.y) ? "center"
                   : end.x >= tip.x                               ? "left"
                                                                  : "right");
            Json *path0 = node(ARRAY);
            for (int i = count(pts) - 2; i >= 0; i--)
                if (dist(xy(at(pts, i)), end) > .5)
                    push(path0, copy(at(pts, i)));
            if (count(path0)) {
                Json *leader = push(ensure(o, "leaders", ARRAY), node(OBJECT));
                put(leader, "pts", path0);
                setstr(leader, "head", use(text(cfg, "arrow"), "arrow"));
            } else
                drop(path0);
        }
    }
    return o;
}

Json *new_annotation(int cmd, V a, V b, Json *pts, Json *target) {
    return make_annotation(cmd, a, b, pts, target, false);
}
Json *note_example(int cmd, V a, V b, Json *pts, Json *target) {
    return make_annotation(cmd, a, b, pts, target, true);
}
