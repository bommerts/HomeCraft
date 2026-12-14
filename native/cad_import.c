#include "exchange.h"

static uint32_t palette[256];
static void init_palette(void) {
    static const uint32_t primary[] = {0,        0xff0000, 0xffff00, 0x00ff00, 0x00ffff,
                                       0x0000ff, 0xff00ff, 0xffffff, 0x808080, 0xc0c0c0};
    static const int levels[] = {255, 204, 153, 127, 76}, grey[] = {51, 91, 132, 173, 214, 255};
    memcpy(palette, primary, sizeof primary);
    for (int i = 10; i < 250; i++) {
        int hue = (i - 10) / 10, value = levels[i % 10 / 2], ramp = (hue % 8 <= 4 ? hue % 8 : 8 - hue % 8);
        int mid = (i % 2 ? value * (4 + ramp) / 8 : value * ramp / 4), lo = (i % 2 ? value / 2 : 0);
        int parts[] = {value, mid, lo, lo, mid, value};
        int j = hue / 4;
        palette[i] = (uint32_t)((parts[j] << 16) | (parts[(j + 4) % 6] << 8) | parts[(j + 2) % 6]);
    }
    for (int i = 0; i < 6; i++)
        palette[250 + i] = (uint32_t)grey[i] * 0x010101;
}
uint32_t cad_aci(int index) {
    if (!palette[1])
        init_palette();
    if (index <= -256 || index >= 256 || !index || index == 7 || index == -7)
        return 0x1f1f1f;
    return palette[abs(index)];
}
static int spread(uint32_t c, int *lo, int *hi) {
    int r = (c >> 16) & 255, g = (c >> 8) & 255, b = c & 255;
    *hi = (int)fmax(r, fmax(g, b));
    *lo = (int)fmin(r, fmin(g, b));
    return *hi - *lo;
}
int cad_nearest(uint32_t c, bool fill) {
    if (!palette[1])
        init_palette();
    int lo, hi;
    int range = spread(c, &lo, &hi);
    if (hi <= 72 && range <= 24)
        return 7;
    if (lo >= 245)
        return fill ? 255 : 7;
    int best = 7;
    double score = 1e20;
    for (int i = 1; i < 256; i++) {
        if (i == 7)
            continue;
        uint32_t x = palette[i];
        int r = (c >> 16) & 255, rx = (x >> 16) & 255;
        double rm = (rx + r) * .5, dr = rx - r, dg = (int)((x >> 8) & 255) - (int)((c >> 8) & 255),
               db = (int)(x & 255) - (int)(c & 255);
        double d = (2 + rm / 256) * dr * dr + 4 * dg * dg + (2 + (255 - rm) / 256) * db * db;
        if (d < score) {
            score = d;
            best = i;
        }
    }
    return best;
}
static double intensity(double c) {
    c /= 255;
    return c <= .03928 ? c / 12.92 : pow((c + .055) / 1.055, 2.4);
}
uint32_t cad_paper_color(uint32_t c, bool fill, bool mono) {
    double r = (c >> 16) & 255, g = (c >> 8) & 255, b = c & 255;
    if (mono)
        return fill ? (uint32_t)round(.299 * r + .587 * g + .114 * b) * 0x010101 : 0x3d3d3d;
    if (fill)
        return c;
    double k = 1;
    for (int i = 0; i < 12; i++) {
        double lum = .2126 * intensity(r * k) + .7152 * intensity(g * k) + .0722 * intensity(b * k);
        if (lum <= .45)
            break;
        int lo, hi;
        if (!i && spread(c, &lo, &hi) < 24)
            return lum > .75 ? 0x262626 : 0x5a5a5a;
        k *= .85;
    }
    return ((uint32_t)round(r * k) << 16) | ((uint32_t)round(g * k) << 8) | (uint32_t)round(b * k);
}

Json *cad_source_data(Json *p, Json *o) {
    return get(get(p, "cadData"), text(o, "src"));
}
static V imported_point(Json *imp, V local) {
    if (flag(imp, "mirrorY"))
        local.y = -local.y;
    return add(xy(imp), rotate(mul(local, number(imp, "scale", 1)), num(imp, "rotation")));
}
bool import_outline(Json *p, Json *o, V q[4]) {
    Json *d = cad_source_data(p, o);
    if (!d)
        return false;
    V size = v(num(d, "w"), num(d, "h"));
    q[0] = xy(o);
    q[1] = imported_point(o, v(size.x, 0));
    q[2] = imported_point(o, size);
    q[3] = imported_point(o, v(0, size.y));
    return true;
}
Bounds imported_bounds(Json *p, Json *o) {
    Bounds b = {0};
    V q[4];
    if (import_outline(p, o, q))
        for (int i = 0; i < 4; i++)
            include(&b, q[i]);
    return b;
}
bool resize_import(Json *o, int grip, V start, V dest, bool shift) {
    V q[4];
    if (!import_outline(plan(), o, q))
        return false;
    if (grip == GRIP_ROTATE) {
        V center = mul(add(q[0], q[2]), .5);
        V a = sub(start, center), b = sub(dest, center);
        if (length(a) < 1e-8 || length(b) < 1e-8)
            return false;
        double initial = num(o, "rotation"), angle = initial + atan2(cross(a, b), dot(a, b));
        if (!shift)
            angle = floor(angle * 12 / PI + .5) * PI / 12;
        setxy(o, add(center, rotate(sub(q[0], center), angle - initial)));
        setnum(o, "rotation", remainder(angle, 2 * PI));
        return true;
    }
    if (grip == GRIP_EDGE) {
        V axis = sub(q[2], q[0]);
        if (dot(axis, axis) < 1e-10)
            return false;
        double ratio = dot(sub(dest, q[0]), axis) / dot(axis, axis);
        setnum(o, "scale", clamp(num(o, "scale") * ratio, .0001, 1e5));
        return true;
    }
    return false;
}

static void upgrade_colors(Json *data) {
    if (num(data, "v") >= 2)
        return;
    for (int k = 0; k < 2; k++) {
        Json *items = get(data, k ? "shapes" : "layers");
        const char *field = k ? "c" : "color";
        EACH (items, i) {
            Json *o = at(items, i);
            if ((!k && !*text(o, field)) || !_stricmp(text(o, field), "#ffffff"))
                setstr(o, field, "#1f1f1f");
        }
    }
    setnum(data, "v", 2);
}
void normalize_imports(Json *p, bool loading) {
    Json *items = get(p, "cadImports"), *files = get(p, "cadData"), *levels = get(p, "levels");
    if (!items && !files)
        return;
    Json *base = at(levels, 0);
    EACH (levels, i)
        if (is(at(levels, i), "kind", "floor")) {
            base = at(levels, i);
            break;
        }
    Json *used = node(OBJECT);
    for (int i = count(items) - 1; i >= 0; i--) {
        Json *o = at(items, i), *d = cad_source_data(p, o), *shapes = get(d, "shapes"),
             *layers = get(d, "layers");
        bool valid_level = find_id(levels, text(o, "levelId")) != NULL;
        if (!d || d->kind != OBJECT || !shapes || shapes->kind != ARRAY || !layers || layers->kind != ARRAY ||
            !*text(o, "src") || (!valid_level && !loading)) {
            remove_at(items, i);
            continue;
        }
        if (!get(used, text(o, "src"))) {
            if (loading)
                upgrade_colors(d);
            setbool(used, text(o, "src"), true);
        }
        if (!*id(o))
            assign_entity_id(o, "cadImports");
        if (!valid_level)
            setstr(o, "levelId", id(base));
        if (!*text(o, "name"))
            setstr(o, "name", *text(d, "name") ? text(d, "name") : "Drawing");
        if (num(o, "scale") <= 0 || num(o, "scale") > 1e5)
            setnum(o, "scale", 1);
        const char *keys[] = {"x", "y", "rotation"};
        for (int k = 0; k < COUNT(keys); k++) {
            Json *field = get(o, keys[k]);
            if (!field || field->kind != NUMBER || fabs(field->number) > 1e10)
                setnum(o, keys[k], 0);
        }
        Json *map = get(o, "layerMap");
        if (map && map->kind == OBJECT)
            for (int j = count(map) - 1; j >= 0; j--)
                if (!*str(at(map, j)) || (!strncmp(str(at(map, j)), "user:", 5) &&
                                          !find_id(get(p, "userLayers"), str(at(map, j)) + 5)))
                    remove_at(map, j);
        if (map && (!count(map) || map->kind != OBJECT))
            unset(o, "layerMap");
    }
    if (files && files->kind == OBJECT)
        for (int j = count(files) - 1; j >= 0; j--)
            if (!get(used, at(files, j)->key))
                remove_at(files, j);
    if (!files || files->kind != OBJECT || !count(files))
        unset(p, "cadData");
    if (!count(items))
        unset(p, "cadImports");
    drop(used);
}
Json *place_import(Json *p, Json *data, const char *level, V pos, Json *mapping) {
    if (!data || !*id(data) || !find_id(get(p, "levels"), level) || !count(get(data, "shapes")) ||
        !count(get(data, "layers")) || count(get(p, "cadImports")) >= 1024)
        return NULL;
    Json *files = ensure(p, "cadData", OBJECT);
    if (!files)
        return NULL;
    Json *old = get(files, id(data));
    if (old && old != data) {
        Json compare = *old;
        compare.key = data->key;
        if (json_stamp(0, &compare) != json_stamp(0, data))
            return NULL;
    }
    if (!old)
        put(files, id(data), copy(data));
    Json *o = create(p, "cadImports", level);
    setstr(o, "src", id(data));
    setstr(o, "name", *text(data, "name") ? text(data, "name") : "Drawing");
    setxy(o, pos);
    setnum(o, "rotation", 0);
    setnum(o, "scale", 1);
    if (count(mapping))
        put(o, "layerMap", copy(mapping));
    return o;
}

bool cad_layer_hidden(Json *o, const char *name) {
    Json *hidden = get(o, "hidden");
    EACH (hidden, i)
        if (SAME(str(at(hidden, i)), name))
            return true;
    return false;
}
static const char *mapped_layer(Json *o, const char *name) {
    const char *mapped = text(get(o, "layerMap"), name);
    return *mapped ? mapped : "cad-import";
}
Json *import_layers(Json *p) {
    Json *items = get(p, "cadImports"), *result = node(ARRAY), *used = node(OBJECT);
    EACH (items, i) {
        Json *map = get(at(items, i), "layerMap");
        EACH (map, j) {
            const char *key = str(at(map, j));
            if (strncmp(key, "cad:", 4) || !key[4] || flag(used, key))
                continue;
            setbool(used, key, true);
            Json *r = push(result, node(OBJECT));
            setstr(r, "id", key);
            setstr(r, "name", key + 4);
            setstr(r, "group", "Imported CAD");
            if (count(result) >= IMPORT_LAYER_LIMIT)
                break;
        }
        if (count(result) >= IMPORT_LAYER_LIMIT)
            break;
    }
    drop(used);
    return result;
}
static double numeric(Json *values, int i) {
    Json *value = at(values, i);
    return value && value->kind == NUMBER ? clamp(value->number, -1e10, 1e10) : 0;
}
typedef struct {
    const char *name, *mapped, *dash;
    uint32_t rgb;
    double weight;
    bool on;
} CadDisplay;
bool visit_import(Json *p, Json *imp, bool displayed, int *remaining, ImportVisitor visit, void *ctx) {
    Json *d = cad_source_data(p, imp), *layers = get(d, "layers"), *shapes = get(d, "shapes");
    if (!count(layers) || !count(shapes) || !visit)
        return true;
    CadDisplay *style = calloc(count(layers), sizeof *style);
    if (!style)
        return false;
    const char *override = object_layer(p, imp, "");
    EACH (layers, k) {
        Json *l = at(layers, k);
        const char *name = text(l, "name");
        const char *key = *override ? override : mapped_layer(imp, name);
        style[k] = (CadDisplay){name,
                                key,
                                text(l, "dash"),
                                color(text(l, "color"), 0x1f1f1f),
                                number(l, "lw", -1),
                                !displayed || (!cad_layer_hidden(imp, name) && visible(p, key, false))};
    }
    bool ok = true;
    double rot = num(imp, "rotation"), scale = number(imp, "scale", 1), sign = flag(imp, "mirrorY") ? -1. : 1.;
    V origin = xy(imp), x = rotate(v(scale, 0), rot), y = mul(perp(x), sign), *pts = NULL;
    int cap = 0;
    EACH (shapes, i) {
        Json *s = at(shapes, i);
        double index = num(s, "l");
        if (index < 0 || index >= count(layers) || floor(index) != index)
            continue;
        CadDisplay l = style[(int)index];
        if (!l.on)
            continue;
        if (remaining && *remaining <= 0) {
            ok = false;
            break;
        }
        ImportElement e = {.owner = imp,
                           .source = s,
                           .layer = l.name,
                           .mapped = l.mapped,
                           .dash = get(s, "dash") ? text(s, "dash") : l.dash,
                           .color = color(text(s, "c"), l.rgb),
                           .weight = number(s, "lw", l.weight),
                           .fill = num(s, "fill") == 1 || flag(s, "fill"),
                           .closed = num(s, "closed") == 1 || flag(s, "closed")};
        if (is(s, "t", "pl")) {
            Json *a = get(s, "p"), *h = get(s, "h");
            e.kind = IMPORT_PATH;
            e.n = count(a) / 2;
            if (e.n < 2)
                continue;
            if (e.n > cap) {
                cap = e.n + 64;
                pts = resize(pts, (size_t)cap * sizeof *pts);
            }
            for (int k = 0; k < e.n; k++)
                pts[k] = add(origin, add(mul(x, numeric(a, 2 * k)), mul(y, numeric(a, 2 * k + 1))));
            e.points = pts;
            e.hatch = !e.fill && count(h) >= 2;
            if (e.hatch) {
                e.angle = rot - sign * numeric(h, 0) * PI / 180.;
                e.spacing = fmax(.01, scale * numeric(h, 1));
            }
        } else {
            e.anchor = imported_point(imp, xy(s));
            if (is(s, "t", "pt")) {
                e.kind = IMPORT_POINT;
                e.radius = 1.25 * fmin(scale, 1) + .25;
            } else if (is(s, "t", "tx")) {
                e.kind = IMPORT_LABEL;
                e.angle = rot + sign * num(s, "r");
                e.height = num(s, "h") * scale;
            } else if (is(s, "t", "ci") || is(s, "t", "ar")) {
                e.radius = num(s, "r") * scale;
                if (!(e.radius > 0 && e.radius < 1e12))
                    continue;
                e.kind = is(s, "t", "ci") ? IMPORT_CIRCLE : IMPORT_ARC;
                e.angle = rot + sign * num(s, "a0");
                double span0 = num(s, "a1") - num(s, "a0");
                if (span0 <= 0)
                    span0 = fmod(span0, 2 * PI) + 2 * PI;
                e.sweep = sign * fmin(2 * PI, span0);
            } else
                continue;
            if (!isfinite(e.anchor.x + e.anchor.y + e.angle + e.height + e.sweep) || fabs(e.anchor.x) > 1e14 ||
                fabs(e.anchor.y) > 1e14)
                continue;
        }
        if (remaining)
            (*remaining)--;
        if (!visit(ctx, &e)) {
            ok = false;
            break;
        }
    }
    free(pts);
    free(style);
    return ok;
}

/* Reuse the same layer editor when placing, editing and tracing a drawing.
   Work on a draft so cancelling also cancels any bulk changes. */
typedef struct {
    DialogLayout layout;
    Json *layers, *shapes, *draft, *targets;
    CadLayerMode mode;
    bool updating;
} ImportLayers;

static int order_targets(const void *a, const void *b) {
    return _stricmp(text(*(Json *const *)a, "name"), text(*(Json *const *)b, "name"));
}
static Json *plan_targets(void) {
    Json *items = node(ARRAY), *built = get(app.lib.data, "layers"), *custom = get(plan(), "userLayers");
    Json *extra = import_layers(plan());
    Json *first = push(items, node(OBJECT));
    setstr(first, "name", "Imported CAD");
    setstr(first, "id", "cad-import");
    for (int k = 0; k < 3; k++) {
        Json *a = k == 0 ? built : k == 1 ? custom : extra;
        EACH (a, i) {
            Json *o = at(a, i);
            if (is(o, "id", "cad-import") || is(o, "id", "walls-ghost"))
                continue;
            Json *r = push(items, node(OBJECT));
            char key[512];
            snprintf(key, sizeof key, "%s%s", k == 1 ? "user:" : "", id(o));
            setstr(r, "id", key);
            setstr(r, "name", text(o, "name"));
        }
    }
    drop(extra);
    if (count(items) > 2)
        qsort(items->child + 1, (size_t)count(items) - 1, sizeof *items->child, order_targets);
    return items;
}
static void map_one(Json *o, const char *name, const char *key) {
    Json *map = get(o, "layerMap");
    if (SAME(key, "cad-import")) {
        unset(map, name);
        if (!count(map))
            unset(o, "layerMap");
    } else
        setstr(ensure(o, "layerMap", OBJECT), name, key);
}
void map_cad_layers(Json *o, Json *layers, const char *key) {
    Json *targets = key ? NULL : plan_targets();
    unset(o, "layerMap");
    EACH (layers, i) {
        const char *name = text(at(layers, i), "name"), *dest = key;
        if (!dest) {
            const char *s = name + strspn(name, " \t\r\n");
            size_t n = strlen(s);
            while (n && strchr(" \t\r\n", s[n - 1]))
                n--;
            EACH (targets, k) {
                Json *r = at(targets, k);
                if (strlen(text(r, "name")) == n && !_strnicmp(s, text(r, "name"), n)) {
                    dest = id(r);
                    break;
                }
            }
        }
        char custom[512];
        if (!dest) {
            format_utf8(custom, sizeof custom, "cad:%.506s", name);
            dest = custom;
        }
        map_one(o, name, dest);
    }
    drop(targets);
}
static const wchar_t *const convert_titles[] = {L"CAD objects", L"Terrain perimeter", L"Elevation data"};
static const char *const convert_keys[] = {"", "perimeter", "elevation"};
static int conversion(Json *opts, const char *name) {
    Json *m = get(opts, "convert");
    return is(m, name, "perimeter") ? 1 : is(m, name, "elevation") ? 2 : 0;
}
static void layer_columns(HWND h, ImportLayers *state) {
    RECT r;
    HWND l = GetDlgItem(h, 13);
    GetClientRect(l, &r);
    int width = (int)fmax(320, r.right - 4);
    int extra = state->mode == CAD_MAP_NEW ? width / 5 : 0;
    if (state->mode != CAD_MAP_WALLS)
        ListView_SetColumnWidth(l, 3, (width - extra) / 3);
    if (extra)
        ListView_SetColumnWidth(l, 4, extra);
    ListView_SetColumnWidth(
        l, 0, width - width / 8 - width / 7 - extra - (state->mode != CAD_MAP_WALLS ? (width - extra) / 3 : 0));
    ListView_SetColumnWidth(l, 1, width / 8);
    ListView_SetColumnWidth(l, 2, width / 7);
}
static void layer_controls(HWND h, ImportLayers *s) {
    HWND l = GetDlgItem(h, 13);
    int i = ListView_GetNextItem(l, -1, LVNI_SELECTED);
    int count0 = 0;
    EACH (s->layers, k)
        if (ListView_GetCheckState(l, k))
            count0++;
    wchar_t label[96];
    swprintf(label, COUNT(label), L"%d of %d layers checked", count0, count(s->layers));
    SetDlgItemTextW(h, 22, label);
    EnableWindow(GetDlgItem(h, 16), i >= 0);
    EnableWindow(GetDlgItem(h, 21), i >= 0);
    if (s->mode != CAD_MAP_PLACED)
        EnableWindow(GetDlgItem(h, IDOK), count0 > 0);
    if (i < 0 || s->mode == CAD_MAP_WALLS)
        return;
    const char *name = text(at(s->layers, i), "name"), *key = mapped_layer(s->draft, name);
    int n = 0;
    EACH (s->targets, j)
        if (is(at(s->targets, j), "id", key)) {
            n = j;
            break;
        }
    ComboBox_SetCurSel(GetDlgItem(h, 15), n);
    ComboBox_SetCurSel(GetDlgItem(h, 20), conversion(s->draft, name));
}
static void layer_cells(HWND h, ImportLayers *s) {
    HWND l = GetDlgItem(h, 13);
    s->updating = true;
    EACH (s->layers, i) {
        const char *name = text(at(s->layers, i), "name"), *key = mapped_layer(s->draft, name);
        Json *target = find_id(s->targets, key);
        wchar_t value[512];
        wide(value, COUNT(value), target ? text(target, "name") : !strncmp(key, "cad:", 4) ? key + 4 : key);
        ListView_SetItemText(l, i, 3, value);
        if (s->mode == CAD_MAP_NEW)
            ListView_SetItemText(l, i, 4, (LPWSTR)convert_titles[conversion(s->draft, name)]);
    }
    s->updating = false;
    layer_controls(h, s);
}

static void fill_layer_list(HWND h, ImportLayers *s) {
    HWND list = GetDlgItem(h, 13);
    s->updating = true;
    ListView_SetExtendedListViewStyle(list, LVS_EX_FULLROWSELECT | LVS_EX_LABELTIP | LVS_EX_DOUBLEBUFFER |
                                                LVS_EX_CHECKBOXES);
    const wchar_t *titles[] = {L"DXF layer", L"Entities", L"Color", L"Plan layer", L"Convert to"};
    int nc = s->mode == CAD_MAP_NEW ? 5 : s->mode == CAD_MAP_WALLS ? 3 : 4;
    for (int i = 0; i < nc; i++) {
        LVCOLUMNW col = {.mask = LVCF_TEXT | LVCF_WIDTH | LVCF_FMT,
                         .cx = 75,
                         .pszText = (LPWSTR)titles[i],
                         .fmt = i == 1 ? LVCFMT_RIGHT : LVCFMT_LEFT};
        ListView_InsertColumn(list, i, &col);
    }
    if (s->mode == CAD_MAP_WALLS) {
        SetWindowTextW(h, L"CAD to Walls");
        SetDlgItemTextW(h, 10, L"Check the layers that contain wall lines.");
        for (int i = 14; i <= 18; i++)
            ShowWindow(GetDlgItem(h, i), SW_HIDE);
    } else if (s->mode == CAD_MAP_NEW) {
        SetWindowTextW(h, L"Import CAD Layers");
        SetDlgItemTextW(h, 10, L"Check layers to import. Select rows to map or convert them.");
    }
    if (s->mode != CAD_MAP_NEW)
        for (int i = 19; i <= 21; i++)
            ShowWindow(GetDlgItem(h, i), SW_HIDE);
    int *counts = calloc(count(s->layers), sizeof *counts);
    if (!counts) {
        EndDialog(h, IDCANCEL);
        return;
    }
    EACH (s->shapes, k) {
        double index = num(at(s->shapes, k), "l");
        if (index >= 0 && index < count(s->layers))
            counts[(int)index]++;
    }
    wchar_t value[512];
    EACH (s->layers, i) {
        Json *source = at(s->layers, i);
        const char *name = text(source, "name");
        wide(value, COUNT(value), name);
        LVITEMW row = {.mask = LVIF_TEXT, .iItem = i, .pszText = value};
        ListView_InsertItem(list, &row);
        ListView_SetCheckState(list, i, !cad_layer_hidden(s->draft, name));
        swprintf(value, COUNT(value), L"%d",
                 get(source, "count") ? (int)clamp(num(source, "count"), 0, 1e7) : counts[i]);
        ListView_SetItemText(list, i, 1, value);
        wide(value, COUNT(value), text(source, "color"));
        ListView_SetItemText(list, i, 2, value);
    }
    free(counts);
    EACH (s->targets, i) {
        wide(value, COUNT(value), text(at(s->targets, i), "name"));
        ComboBox_AddString(GetDlgItem(h, 15), value);
    }
    for (int i = 0; i < COUNT(convert_titles); i++)
        ComboBox_AddString(GetDlgItem(h, 20), convert_titles[i]);
    ListView_SetItemState(list, 0, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
    layer_columns(h, s);
    s->updating = false;
    if (s->mode != CAD_MAP_WALLS)
        layer_cells(h, s);
    else
        layer_controls(h, s);
}
static INT_PTR CALLBACK layer_dialog(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    ImportLayers *s = (ImportLayers *)GetWindowLongPtrW(h, DWLP_USER);
    if (msg == WM_INITDIALOG) {
        s = (ImportLayers *)lp;
        SetWindowLongPtrW(h, DWLP_USER, lp);
        static const DialogAnchor anchors[] = {{10, GROW_X},
                                               {11, MOVE_X},
                                               {12, MOVE_X},
                                               {13, GROW_X | GROW_Y},
                                               {14, MOVE_Y},
                                               {15, GROW_X | MOVE_Y},
                                               {16, MOVE_X | MOVE_Y},
                                               {17, MOVE_X | MOVE_Y},
                                               {18, MOVE_X | MOVE_Y},
                                               {19, MOVE_Y},
                                               {20, GROW_X | MOVE_Y},
                                               {21, MOVE_X | MOVE_Y},
                                               {22, GROW_X | MOVE_Y},
                                               {IDOK, MOVE_X | MOVE_Y},
                                               {IDCANCEL, MOVE_X | MOVE_Y}};
        init_dialog_layout(h, &s->layout, anchors, COUNT(anchors));
        fill_layer_list(h, s);
        return TRUE;
    }
    if (!s)
        return FALSE;
    if (size_dialog(h, &s->layout, msg, wp, lp)) {
        if (msg == WM_SIZE)
            layer_columns(h, s);
        return TRUE;
    }
    if (s->updating)
        return FALSE;
    if (msg == WM_NOTIFY) {
        NMHDR *n = (NMHDR *)lp;
        if (n->idFrom == 13 && n->code == LVN_ITEMCHANGED && (((NMLISTVIEW *)lp)->uChanged & LVIF_STATE))
            layer_controls(h, s);
        return FALSE;
    }
    if (msg != WM_COMMAND)
        return FALSE;
    int cmd = LOWORD(wp);
    HWND list = GetDlgItem(h, 13);
    if (cmd == IDOK || cmd == IDCANCEL) {
        if (cmd == IDOK) {
            if (!IsWindowEnabled(GetDlgItem(h, IDOK)))
                return TRUE;
            Json *hidden = node(ARRAY);
            EACH (s->layers, i)
                if (!ListView_GetCheckState(list, i))
                    push(hidden, string_value(text(at(s->layers, i), "name")));
            put(s->draft, "hidden", hidden);
        }
        EndDialog(h, cmd);
    } else if (cmd == 11 || cmd == 12) {
        s->updating = true;
        EACH (s->layers, i)
            ListView_SetCheckState(list, i, cmd == 11);
        s->updating = false;
        layer_controls(h, s);
    } else if (cmd == 16 || cmd == 17 || cmd == 18 || cmd == 21) {
        int plan_index = ComboBox_GetCurSel(GetDlgItem(h, 15)), cv = ComboBox_GetCurSel(GetDlgItem(h, 20));
        const char *key = id(at(s->targets, plan_index));
        if (cmd == 17 || cmd == 18)
            map_cad_layers(s->draft, s->layers, cmd == 17 ? key : NULL);
        else {
            for (int i = ListView_GetNextItem(list, -1, LVNI_SELECTED); i >= 0;
                 i = ListView_GetNextItem(list, i, LVNI_SELECTED)) {
                const char *name = text(at(s->layers, i), "name");
                if (cmd == 16 && *key)
                    map_one(s->draft, name, key);
                if (cmd == 21 && cv >= 0 && cv < COUNT(convert_keys)) {
                    if (cv) {
                        setstr(ensure(s->draft, "convert", OBJECT), name, convert_keys[cv]);
                        ListView_SetCheckState(list, i, TRUE);
                    } else
                        unset(get(s->draft, "convert"), name);
                }
            }
        }
        layer_cells(h, s);
    } else
        return FALSE;
    return TRUE;
}
bool edit_import_layers(HWND owner, Json *layers, Json *shapes, Json *options, CadLayerMode mode) {
    if (!count(layers))
        return false;
    if (count(layers) > IMPORT_LAYER_LIMIT) {
        notice(L"This drawing exceeds the 4,096 layer limit.");
        return false;
    }
    Json *draft = copy(options);
    ImportLayers s = {
        .layers = layers, .shapes = shapes, .draft = draft, .targets = plan_targets(), .mode = mode};
    bool ok = native_dialog(app.instance, MAKEINTRESOURCEW(218), owner, layer_dialog, (LPARAM)&s) == IDOK;
    if (ok) {
        const char *fields[] = {"hidden", "layerMap", "convert"};
        for (int i = 0; i < (mode == CAD_MAP_NEW ? 3 : mode == CAD_MAP_PLACED ? 2 : 1); i++) {
            Json *v0 = get(draft, fields[i]);
            if (count(v0))
                put(options, fields[i], copy(v0));
            else
                unset(options, fields[i]);
        }
    }
    drop(s.targets);
    drop(draft);
    return ok;
}

static void drawing_options(HWND h, Json *changes, void *ctx) {
    Json *draft = ctx;
    if (flag(changes, "_layers")) {
        Json *d = cad_source_data(plan(), draft);
        edit_import_layers(h, get(d, "layers"), get(d, "shapes"), draft, CAD_MAP_PLACED);
    }
}
bool import_specification(Json *o) {
    if (!o || !get(o, "src"))
        return false;
    Json *d = cad_source_data(plan(), o);
    if (!d)
        return false;
    Json *draft = copy(o);
    char details[160], w[64], h[64], size[148], source[512];
    plan_length(w, num(d, "w") * num(o, "scale"), plan());
    plan_length(h, num(d, "h") * num(o, "scale"), plan());
    snprintf(size, sizeof size, "%s x %s", w, h);
    format_utf8(source, sizeof source, "%.465s (%.32s)", text(d, "name"), text(d, "units"));
    snprintf(details, sizeof details, "%.0f entities on %d layers", number(d, "count", count(get(d, "shapes"))),
             count(get(d, "layers")));
    const Setting f[] = {{L"Drawing", "name", L"Name", LABEL},
                         {L"Drawing", "levelId", L"Floor", CHOICE, 0, 0, 0, NULL, get(plan(), "levels")},
                         {L"Drawing", "x", L"Left", DISTANCE, 0, -1e8, 1e8},
                         {L"Drawing", "y", L"Top", DISTANCE, 0, -1e8, 1e8},
                         {L"Drawing", "rotation", L"Rotation", DEGREES, 0, -36000, 36000},
                         {L"Drawing", "scale", L"Scale", REAL_VALUE, 1, .0001, 10000},
                         {L"Drawing", "mono", L"Monochrome", CHECK_BOX},
                         {L"Drawing", "_layers", L"DXF layers", ACTION_FIELD, 0, 0, 0, "Layer Mapping..."},
                         {L"Drawing", "_walls", L"Convert to walls after OK", CHECK_BOX},
                         {L"Source", "_source", L"Source", READ_FIELD, 0, 0, 0, source},
                         {L"Source", "_size", L"Placed size", READ_FIELD, 0, 0, 0, size},
                         {L"Source", "_count", L"Contents", READ_FIELD, 0, 0, 0, details}};
    Inspector ui = {L"CAD Drawing", draft, f, COUNT(f), app.main};
    ui.on_edit = drawing_options;
    ui.context = draft;
    if (inspect_settings(&ui)) {
        bool convert = flag(draft, "_walls");
        unset(draft, "_walls");
        if (!*text(draft, "name"))
            setstr(draft, "name", text(o, "name"));
        double angle = num(draft, "rotation") - num(o, "rotation");
        if (fabs(angle) > 1e-10) {
            V q[4];
            if (import_outline(plan(), o, q)) {
                V arm = mul(sub(q[2], q[0]), .5);
                setxy(draft, add(xy(draft), sub(arm, rotate(arm, angle))));
            }
        }
        int index = app.level;
        Json *levels = get(plan(), "levels");
        EACH (levels, i)
            if (is(draft, "levelId", id(at(levels, i))))
                index = i;
        if (json_stamp(0, draft) != json_stamp(0, o)) {
            unset(o, "layerMap");
            unset(o, "hidden");
            merge_fields(o, draft);
            changed(true);
        }
        if (index != app.level) {
            change_floor(index);
            select_one(find_id(get(plan(), "cadImports"), id(draft)));
            update_ui();
        }
        if (convert && app.sel)
            edit_command(CAD_WALLS);
    }
    drop(draft);
    return true;
}
