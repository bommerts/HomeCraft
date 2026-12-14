#include "exchange.h"
#include "layout.h"

static PlanPalette palette = {.line = RGB(10, 100, 255)};
#define BLUE (palette.line)
#define INK RGB(43, 42, 38)
#define NONE CLR_INVALID
typedef struct {
    Json *object;
    Bounds box;
    int next, change;
    bool touch;
} MarqueeEntry;
typedef struct {
    HDC dc;
    DxfWriter *writer;
    PasteOutline *capture;
    bool trace_attached;
    Json *samples, *sample;
    V test;
    Json *hit, *owner, *switches;
    bool selected;
    bool selecting, measuring, fitting, selection_only, skip_owner, overflow, overlay;
    int dash, entry_count, capacity;
    MarqueeEntry *entries;
    int *buckets;
    bool crossing, centers;
    Json *candidates[128];
    double scores[128];
    int hits;
    Bounds region, extent;
    FrameLabelBox *obstacles;
    int n_obstacles, obstacle_cap, note_budget, hatch_budget;
    bool collect, openings, has_roof;
    int roof_start, roof_end;
    int spans[4];
    V label_anchor;
    double label_size;
    double icon_scale;
    V icon_origin;
} Draw;
static void note_obstacle(Draw *d, FrameLabelBox box) {
    if ((!d->collect && !d->openings) || d->n_obstacles >= 8192)
        return;
    if (d->n_obstacles == d->obstacle_cap) {
        d->obstacle_cap = d->obstacle_cap ? 2 * d->obstacle_cap : 64;
        d->obstacles = resize(d->obstacles, (size_t)d->obstacle_cap * sizeof(FrameLabelBox));
    }
    d->obstacles[d->n_obstacles++] = box;
}
static COLORREF rgb(uint32_t c) {
    return RGB(c >> 16, c >> 8, c);
}
static COLORREF display_color(Draw *d, COLORREF ink) {
    if (ink == NONE || d->overlay)
        return ink;
    if (app.monochrome)
        ink = grayscale(ink);
    return plan_ink(ink, &palette);
}
static int px(double x) {
    return (int)clamp(round(x), -8000000, 8000000);
}
static POINT pixel(V q) {
    V a = screen(q);
    return (POINT){px(a.x), px(a.y)};
}
static void hit_score(Draw *d, double distance) {
    if (!d->owner)
        return;
    int n = d->hits;
    int i = 0;
    while (i < n && d->candidates[i] != d->owner)
        i++;
    if (i < n) {
        if (distance >= d->scores[i])
            return;
        for (int k = i; k < n - 1; k++) {
            d->candidates[k] = d->candidates[k + 1];
            d->scores[k] = d->scores[k + 1];
        }
        n--;
    }
    i = 0;
    while (i < n && d->scores[i] < distance)
        i++;
    if (i >= COUNT(d->candidates))
        return;
    if (n < COUNT(d->candidates))
        n++;
    for (int k = n - 1; k > i; k--) {
        d->candidates[k] = d->candidates[k - 1];
        d->scores[k] = d->scores[k - 1];
    }
    d->candidates[i] = d->owner;
    d->scores[i] = distance;
    d->hits = n;
    d->hit = d->candidates[0];
}
/* Measure the same primitives the plan view uses. Colors are sampled
   before display theme conversion. Weights and text heights use their
   most frequent value so a single outline need not define a layer. */
static void sample_ink(Json *s, const char *key, COLORREF color0) {
    if (color0 == NONE || get(s, key))
        return;
    char out[16];
    snprintf(out, sizeof out, "#%02x%02x%02x", GetRValue(color0), GetGValue(color0), GetBValue(color0));
    setstr(s, key, out);
}
static void sample_mode(Json *s, const char *field, const char *histogram, int n) {
    char key[24];
    snprintf(key, sizeof key, "%d", n);
    Json *h = ensure(s, histogram, OBJECT), *entry = get(h, key);
    if (!entry) {
        setnum(h, key, 0);
        entry = get(h, key);
    }
    ++entry->number;
    if (entry->number > num(h, "peak")) {
        setnum(h, "peak", entry->number);
        setnum(s, field, n);
    }
}
static void sample_stroke(Draw *d, COLORREF ink, COLORREF fill, int width) {
    static const char *const styles[] = {"Solid", "Dashed", "Dotted", "Center", "Hidden"};
    Json *s = d->sample;
    sample_ink(s, "color", ink);
    sample_ink(s, "fill", fill);
    if (ink != NONE && width > 0) {
        if (!get(s, "lineStyle"))
            setstr(s, "lineStyle", styles[(int)clamp(d->dash, 0, COUNT(styles) - 1)]);
        sample_mode(s, "weight", "weights", (int)clamp(width, 1, 128));
    }
}
/* Collect the geometry for each object before applying a selection modifier.
   Its drawing, label and callout can arrive in separate passes. */
static unsigned marquee_hash(Json *o) {
    uintptr_t key = (uintptr_t)o;
    return (unsigned)((key >> 4) ^ (key >> 17)) * 2654435761u;
}
static MarqueeEntry *marquee_entry(Draw *d, Json *o) {
    if (!o || d->overflow)
        return NULL;
    unsigned hash = marquee_hash(o);
    if (d->capacity) {
        int index = d->buckets[hash & (d->capacity - 1)];
        while (index) {
            MarqueeEntry *e = &d->entries[index - 1];
            if (e->object == o)
                return e;
            index = e->next;
        }
    }
    if (d->entry_count == d->capacity) {
        if (d->capacity >= 262144) {
            d->overflow = true;
            return NULL;
        }
        d->capacity = d->capacity ? d->capacity * 2 : 64;
        d->entries = resize(d->entries, (size_t)d->capacity * sizeof *d->entries);
        d->buckets = resize(d->buckets, (size_t)d->capacity * sizeof *d->buckets);
        memset(d->buckets, 0, (size_t)d->capacity * sizeof *d->buckets);
        for (int i = 0; i < d->entry_count; i++) {
            MarqueeEntry *e = &d->entries[i];
            int *head = &d->buckets[marquee_hash(e->object) & (d->capacity - 1)];
            e->next = *head;
            *head = i + 1;
        }
    }
    int *head = &d->buckets[hash & (d->capacity - 1)];
    MarqueeEntry *e = &d->entries[d->entry_count++];
    *e = (MarqueeEntry){.object = o, .next = *head};
    *head = d->entry_count;
    return e;
}
static bool overlaps_axis(double origin, double delta, double lo, double hi, double *start, double *end) {
    if (fabs(delta) < 1e-12)
        return origin >= lo && origin <= hi;
    double a = (lo - origin) / delta, b = (hi - origin) / delta;
    *start = fmax(*start, fmin(a, b));
    *end = fmin(*end, fmax(a, b));
    return *start <= *end;
}
static bool touches_box(Bounds r, const V *q, int n, bool closed) {
    for (int i = closed ? 0 : 1; i < n; i++) {
        V a = q[i ? i - 1 : n - 1], delta = sub(q[i], a);
        double start = 0, end = 1;
        if (overlaps_axis(a.x, delta.x, r.lo.x, r.hi.x, &start, &end) &&
            overlaps_axis(a.y, delta.y, r.lo.y, r.hi.y, &start, &end))
            return true;
    }
    return closed && n >= 3 && inside(r.lo, q, n);
}
static void marquee_geometry(Draw *d, const V *q, int n, bool closed) {
    MarqueeEntry *e = marquee_entry(d, d->owner);
    if (!e)
        return;
    if (d->crossing) {
        if (!e->touch)
            e->touch = touches_box(d->region, q, n, closed);
    } else
        for (int i = 0; i < n; i++)
            include(&e->box, q[i]);
}
// Store linework at copy time, including after a cut or a floor change.
// Limit it to 1 MiB and use the full bounds for larger selections.
static void trace_path(PasteOutline *outline, const V *q, int n, bool closed) {
    if (outline->limited)
        return;
    const int limit = 65536;
    int lines = n - 1 + closed;
    if (lines > (limit - outline->n) / 2) {
        outline->limited = true;
        return;
    }
    if (outline->n + lines * 2 > outline->capacity) {
        int cap = outline->capacity ? outline->capacity : 64;
        while (cap < outline->n + lines * 2)
            cap *= 2;
        outline->points = resize(outline->points, (size_t)cap * sizeof(V));
        outline->capacity = cap;
    }
    for (int i = 0; i < lines; i++) {
        outline->points[outline->n++] = q[i];
        outline->points[outline->n++] = q[(i + 1) % n];
    }
}
static void path(Draw *d, const V *q, int n, bool closed, COLORREF ink, COLORREF fill, int width) {
    if (n < 2)
        return;
    if (d->sample)
        sample_stroke(d, ink, fill, width);
    if (d->measuring) {
        if (d->capture && (!d->skip_owner || d->trace_attached))
            trace_path(d->capture, q, n, closed);
        if (d->skip_owner)
            return;
        for (int i = 0; i < n; i++)
            include(&d->extent, q[i]);
        return;
    }
    if (d->writer) {
        dxf_path(d->writer, q, n, closed, ink, fill, width, d->dash);
        return;
    }
    if (!d->dc) {
        if (!d->owner && !d->measuring)
            return;
        if (d->selecting) {
            marquee_geometry(d, q, n, closed);
            return;
        }
        if (closed && fill != NONE && inside(d->test, q, n))
            hit_score(d, 0);
        for (int i = closed ? 0 : 1; i < n; i++) {
            V c = closest(d->test, q[i], q[(i + n - 1) % n]);
            double distance = dist(c, d->test) * tool_zoom();
            if (distance <= fmax(clamp(number(app.prefs, "snapRadius", 12), 1, 80), width * .5))
                hit_score(d, distance);
        }
        return;
    }
    POINT small[96], *p = n <= COUNT(small) ? small : resize(NULL, (size_t)n * sizeof(POINT));
    for (int i = 0; i < n; i++) {
        if (d->icon_scale > 0) {
            V z = add(d->icon_origin, mul(q[i], d->icon_scale));
            p[i] = (POINT){px(z.x), px(z.y)};
        } else
            p[i] = pixel(q[i]);
    }
    HDC dc = d->dc;
    ink = display_color(d, ink);
    fill = display_color(d, fill);
    if (d->selected && fill != NONE)
        fill = blend_color(fill, palette.fill, palette.fill_alpha);
    HPEN pen = NULL;
    if (!app.printing && !d->icon_scale)
        width = ui_px(width);
    if (app.thin_lines && !app.printing)
        width = 1;
    if (d->dash && !d->selected) {
        static const DWORD lengths[5][4] = {{0}, {9, 5}, {2, 3}, {16, 4, 3, 4}, {5, 4}};
        LOGBRUSH lb = {BS_SOLID, ink, 0};
        DWORD pattern[4];
        int count0 = d->dash == 3 ? 4 : 2;
        for (int i = 0; i < count0; i++)
            pattern[i] = app.printing ? lengths[d->dash][i] : (DWORD)ui_px((int)lengths[d->dash][i]);
        pen = ExtCreatePen(PS_GEOMETRIC | PS_USERSTYLE | PS_ENDCAP_FLAT | PS_JOIN_ROUND, (DWORD)width, &lb,
                           count0, pattern);
    }
    if (!pen)
        pen = CreatePen(ink == NONE && !d->selected ? PS_NULL : PS_SOLID, d->selected ? ui_px(2) : width,
                        d->selected ? BLUE : ink);
    HBRUSH brush = fill == NONE ? NULL : CreateSolidBrush(fill);
    HGDIOBJ prev = SelectObject(dc, pen),
            prevBrush = SelectObject(dc, brush ? brush : GetStockObject(HOLLOW_BRUSH));
    if (closed)
        Polygon(dc, p, n);
    else
        Polyline(dc, p, n);
    SelectObject(dc, prevBrush);
    SelectObject(dc, prev);
    DeleteObject(pen);
    if (brush)
        DeleteObject(brush);
    if (p != small)
        free(p);
}
static void segment(Draw *d, V a, V b, COLORREF ink, int width) {
    V q[] = {a, b};
    path(d, q, 2, false, ink, NONE, width);
}
static void aligned_caption(Draw *d, V at0, const char *s, int size, COLORREF ink, double angle, bool bold,
                            bool italic, bool fill, UINT align) {
    if (!*s || d->fitting)
        return;
    if (d->sample) {
        sample_ink(d->sample, "color", ink);
        sample_mode(d->sample, "textSize", "textSizes", (int)clamp(size, 1, 512));
    }
    if (d->selecting && !d->measuring && d->centers) {
        marquee_geometry(d, &at0, 1, false);
        return;
    }
    if (d->measuring || d->selecting) {
        if (d->dc || !d->measuring) {
            double w = fmax(size, strlen(s) * size * .59) / tool_zoom(), h = size * 1.25 / tool_zoom();
            V c = add(at0, rotate(v(align == TA_LEFT ? w * .5 : align == TA_RIGHT ? -w * .5 : 0, 0), angle));
            V box[4];
            footprint(c, angle, w, h, box);
            if (!d->measuring)
                marquee_geometry(d, box, 4, true);
            else
                for (int i = 0; i < 4; i++)
                    include(&d->extent, box[i]);
        }
        return;
    }
    if (d->writer) {
        dxf_caption(d->writer, at0, s, size * .72 / tool_zoom(), angle, ink, align, 1);
        if (d->collect && !d->openings)
            note_obstacle(d, (FrameLabelBox){at0, rotate(v(1, 0), angle), strlen(s) * size * .3 / tool_zoom(),
                                             size * .55 / tool_zoom(), false});
        return;
    }
    if (!d->dc) {
        V diff = rotate(mul(sub(at0, d->test), tool_zoom()), -angle);
        double half = fmax(10, strlen(s) * size * .3);
        if (align != TA_CENTER)
            diff.x += align == TA_LEFT ? -half : half;
        if (d->owner && fabs(diff.y) < size * .75 && fabs(diff.x) < half)
            hit_score(d, get(d->owner, "name") && get(d->owner, "at") ? 1e5 : 0);
        return;
    }
    wchar_t buf[1024];
    wide(buf, COUNT(buf), s);
    if (!app.printing)
        size = ui_px(size);
    POINT a = pixel(add(at0, rotate(v(0, -size / (2 * app.zoom)), angle)));
    int rotation = (int)round(-fmod(angle, 2 * PI) * 1800 / PI);
    HFONT font = CreateFontW(-size, 0, rotation, rotation, bold ? FW_BOLD : FW_NORMAL, italic, FALSE, FALSE,
                             DEFAULT_CHARSET, 0, 0, app.printing ? ANTIALIASED_QUALITY : CLEARTYPE_QUALITY, 0,
                             L"Segoe UI");
    HGDIOBJ old = SelectObject(d->dc, font);
    if (d->collect && !d->openings) {
        SIZE measure = {0};
        if (GetTextExtentPoint32W(d->dc, buf, (int)wcslen(buf), &measure))
            note_obstacle(d, (FrameLabelBox){at0, rotate(v(1, 0), angle), measure.cx * .5 / app.zoom + 1.5,
                                             measure.cy * .5 / app.zoom + 1.5, false});
    }
    SetTextColor(d->dc, d->selected ? BLUE : display_color(d, ink));
    UINT old_align = SetTextAlign(d->dc, align | TA_TOP);
    int previous = 0;
    COLORREF bg = 0;
    if (fill) {
        previous = SetBkMode(d->dc, OPAQUE);
        bg = SetBkColor(d->dc, palette.background);
    }
    TextOutW(d->dc, a.x, a.y, buf, (int)wcslen(buf));
    SetTextAlign(d->dc, old_align);
    if (fill) {
        SetBkColor(d->dc, bg);
        SetBkMode(d->dc, previous);
    }
    SelectObject(d->dc, old);
    DeleteObject(font);
}
static void styled_caption(Draw *d, V at0, const char *s, int size, COLORREF ink, double angle, bool bold,
                           bool italic, bool fill) {
    aligned_caption(d, at0, s, size, ink, angle, bold, italic, fill, TA_CENTER);
}
static void rotated_caption(Draw *d, V at0, const char *s, int size, COLORREF ink, double angle) {
    styled_caption(d, at0, s, size, ink, angle, false, false, false);
}
static void caption(Draw *d, V at0, const char *s, int size, COLORREF ink) {
    rotated_caption(d, at0, s, size, ink, 0);
}
static void owner_layer(Draw *d, Json *o, const char *layer) {
    d->owner =
        !d->dc && !d->measuring && (item_locked(o) || (layer && layer_locked(object_layer(plan(), o, layer))))
            ? NULL
            : o;
    if (d->samples) {
        const char *key = o || layer ? object_layer(plan(), o, layer ? layer : default_layer(o)) : NULL;
        d->sample = key && *key ? ensure(d->samples, key, OBJECT) : NULL;
    }
    if (d->writer) {
        const char *src = text(o, "dxfLayer");
        if (*src)
            dxf_layer(d->writer, src, true);
        else if (o || layer)
            dxf_layer(d->writer, object_layer(plan(), o, layer ? layer : default_layer(o)), false);
        else
            dxf_layer(d->writer, "0", false);
    }
    if (d->selection_only) {
        d->skip_owner = !selected(o);
        // Attached objects follow the selection but do not move its center.
        d->trace_attached =
            d->skip_owner && d->capture && o &&
            ((get(o, "wallId") && find_id(get(app.clipboard, "walls"), text(o, "wallId"))) ||
             (get(o, "a") && get(o, "thickness") && find_id(get(app.clipboard, "walls"), id(o))) ||
             (get(o, "elecWall") && find_id(get(app.clipboard, "objects"), id(o))) ||
             (get(o, "planeId") && (find_id(get(app.clipboard, "skylights"), id(o)) ||
                                    find_id(get(app.clipboard, "dormers"), id(o)))) ||
             (get(o, "from") && get(o, "to") && find_id(get(app.clipboard, "wires"), id(o)) &&
              !flag(get(app.clipboard, "externalDevices"), text(o, "from")) &&
              !flag(get(app.clipboard, "externalDevices"), text(o, "to"))) ||
             (*id(get(o, "host")) && selected(find_id(get(plan(), "objects"), id(get(o, "host"))))));
    }
    d->selected = !d->selecting && !app.printing &&
                  (selected(o) || (flag(o, "foundationAuto") && is(o, "kind", "foundation") &&
                                   selected(get(plan(), "foundation"))));
}
static void owner(Draw *d, Json *o) {
    owner_layer(d, o, NULL);
}
static V *points(Json *a) {
    V *q = resize(NULL, (size_t)count(a) * sizeof(V));
    EACH (a, i)
        q[i] = xy(at(a, i));
    return q;
}
/* Translucent catalog colors are composited against the paper before GDI drawing. */
static COLORREF symbol_color(const char *s, uint32_t fallback) {
    int r, g, b;
    double opacity;
    if (sscanf(s, "rgba(%d,%d,%d,%lf)", &r, &g, &b, &opacity) == 4) {
        opacity = clamp(opacity, 0, 1);
        return RGB(round(255 - (255 - r) * opacity), round(255 - (255 - g) * opacity),
                   round(255 - (255 - b) * opacity));
    }
    return rgb(color(s, fallback));
}
static void disk_plan(Draw *d, V c, double radius, COLORREF ink, COLORREF fill, int width);
typedef struct {
    V center, x, y;
    double radius, rot;
    unsigned seed;
} Canopy;
static V canopy_point(const Canopy *c, double a, double r) {
    return add(c->center, add(mul(c->x, cos(a) * r), mul(c->y, sin(a) * r)));
}
static COLORREF plant_fill(Json *props, COLORREF base, double opacity) {
    const char *fill = text(props, "fill");
    if (SAME(fill, "none"))
        return NONE;
    if (*fill == '#') {
        base = rgb(color(fill, 0x7aa35c));
        opacity = .32;
    }
    return blend_color(RGB(255, 255, 255), base, opacity);
}
static COLORREF flower_ink(Json *sp) {
    static const struct {
        const char *key;
        uint32_t color;
    } colors[] = {{"flower-white", 0xf2efe7},  {"flower-pink", 0xe48fb1}, {"flower-red", 0xc8283a},
                  {"flower-purple", 0x8c64ba}, {"flower-blue", 0x6c8fd8}, {"flower-yellow", 0xefbe2c},
                  {"flower-orange", 0xec8a2c}, {"grass-plume", 0xcdb37f}};
    for (int i = 0; i < COUNT(colors); i++)
        if (is(sp, "flower", colors[i].key))
            return rgb(colors[i].color);
    return NONE;
}
static void flower_dots(Draw *d, Canopy *c, COLORREF ink, int n, double reach, double size) {
    if (ink == NONE)
        return;
    for (int i = 0; i < n; i++) {
        double a = mulberry_next(&c->seed) * 2 * PI;
        double r = sqrt(mulberry_next(&c->seed)) * reach;
        disk_plan(d, canopy_point(c, a, r), size * c->radius, RGB(191, 191, 191), ink, 1);
    }
}
static void plant_symbol(Draw *d, Json *o, Json *sp) {
    Json *props = get(o, "props");
    const char *kind = text(props, "symbol"), *type = text(sp, "type"), *form = text(sp, "form");
    static const struct {
        const char *key, *type, *form;
    } shapes[] = {{"deciduous", "deciduous-tree", "round"},
                  {"conifer", "evergreen-tree", "conical"},
                  {"palm", "palm", "palm-fan"},
                  {"shrub", "shrub", "mound"},
                  {"perennial", "perennial", "hosta"},
                  {"grass", "grass", "grass"},
                  {"groundcover", "groundcover", "mat"}};
    for (int i = 0; i < COUNT(shapes); i++)
        if (SAME(kind, shapes[i].key)) {
            type = shapes[i].type;
            form = shapes[i].form;
            break;
        }
    double rx = num(o, "width") * .5, ry = num(o, "depth") * .5, r = fmin(rx, ry);
    if (rx <= 0 || ry <= 0)
        return;
    V center = xy(o), axis = rotate(v(1, 0), num(o, "rotation"));
    const char *key = !*id(o) || is(o, "id", "thumb") || is(o, "id", "preview") ? id(sp) : id(o);
    Canopy c = {center,
                mul(axis, flag(o, "mirrored") ? -rx : rx),
                mul(perp(axis), ry),
                r,
                0,
                plant_seed(key) ^ 0x5bd1e995u};
    if (!c.seed)
        c.seed = 0x9e3779b9u;
    V p[128];
    COLORREF tree = rgb(0x4b7334), conifer = rgb(0x2f5a3a), shrub = rgb(0x527a3a), trunk = rgb(0x5b4636);
    COLORREF detail = blend_color(RGB(255, 255, 255), RGB(60, 90, 45), .55);
    COLORREF green = rgb(0x7aa35c), fill = plant_fill(props, green, .20);
    if (SAME(kind, "circle")) {
        disk_plan(d, center, r, tree, fill, 1);
        segment(d, sub(center, mul(c.x, .15)), add(center, mul(c.x, .15)), tree, 1);
        segment(d, sub(center, mul(c.y, .15)), add(center, mul(c.y, .15)), tree, 1);
        return;
    }
    if (!d->dc) {
        for (int i = 0; i < 48; i++)
            p[i] = canopy_point(&c, 2 * PI * i / 48, 1);
        path(d, p, 48, true, tree, green, 1);
        return;
    }
    c.rot = mulberry_next(&c.seed) * PI * 2;
    COLORREF needle = plant_fill(props, RGB(74, 112, 78), .24), bush = plant_fill(props, green, .30);
    COLORREF flower = flower_ink(sp);
    bool evergreen = SAME(type, "evergreen-tree");
    if (SAME(type, "deciduous-tree") || (evergreen && SAME(form, "oval"))) {
        int n = evergreen ? 12 : (int)clamp(round(9 + fmax(rx, ry) / 60), 9, 16);
        for (int i = 0; i < 8 * n; i++) {
            double a = (double)i / (8 * n) * 2 * PI;
            double k = (evergreen ? .84 : .86) + (evergreen ? .16 : .14) * fabs(sin(n * a * .5));
            p[i] = canopy_point(&c, c.rot + a, k);
        }
        path(d, p, 8 * n, true, evergreen ? conifer : tree, evergreen ? needle : fill, 1);
        if (!evergreen) {
            int arms = 5 + (int)(mulberry_next(&c.seed) * 3);
            for (int i = 0; i < arms; i++) {
                double a = c.rot + (double)i / arms * 2 * PI + (mulberry_next(&c.seed) - .5) * .5;
                double mid = a + (mulberry_next(&c.seed) - .5) * .35;
                p[0] = center;
                p[1] = canopy_point(&c, mid, .3);
                p[2] = canopy_point(&c, a + (mulberry_next(&c.seed) - .5) * .3, .58);
                path(d, p, 3, false, detail, NONE, 1);
            }
        }
        disk_plan(d, center, fmax(1.5, r * .05), trunk, trunk, 1);
        if (evergreen)
            flower_dots(d, &c, flower, 8, .75, .06);
        else
            flower_dots(d, &c, flower, (int)clamp(round(10 + r / 12), 10, 256), .8, .045);
    } else if (evergreen && SAME(form, "columnar")) {
        for (int i = 0; i < 48; i++) {
            double a = i / 48. * 2 * PI;
            p[i] = canopy_point(&c, c.rot + a, .9 + .1 * fabs(sin(4 * a)));
        }
        path(d, p, 48, true, conifer, needle, 1);
        for (int i = 0; i < 6; i++) {
            double a = c.rot + i / 6. * 2 * PI;
            segment(d, canopy_point(&c, a, .15), canopy_point(&c, a + .3, .75), detail, 1);
        }
    } else if (evergreen || (SAME(type, "shrub") && SAME(form, "conical"))) {
        int n = evergreen ? (SAME(form, "pine") ? 14 : 18) : 12;
        for (int i = 0; i < 2 * n; i++) {
            double a = c.rot + (double)i / (2 * n) * 2 * PI;
            double k = i % 2 == 0 ? 1 : evergreen ? .68 + mulberry_next(&c.seed) * .06 : .72;
            p[i] = canopy_point(&c, a, k);
        }
        path(d, p, 2 * n, true, conifer, needle, 1);
        for (int i = 0; i < n; i++) {
            double a = c.rot + (double)i / n * 2 * PI;
            segment(d, canopy_point(&c, a, evergreen ? .08 : .1), canopy_point(&c, a, evergreen ? .92 : .9),
                    detail, 1);
        }
        if (evergreen)
            disk_plan(d, center, fmax(1.5, r * .05), trunk, trunk, 1);
    } else if (SAME(type, "shrub")) {
        int n = 7 + (int)(mulberry_next(&c.seed) * 3);
        double jitter[9];
        for (int i = 0; i < n; i++)
            jitter[i] = .9 + mulberry_next(&c.seed) * .1;
        for (int i = 0; i < n * 9; i++) {
            double a = (double)i / (n * 9) * 2 * PI;
            int k = (int)fmod((a / (2 * PI)) * n + n, n);
            p[i] = canopy_point(&c, c.rot + a, jitter[k] * (.84 + .16 * fabs(sin(n * a * .5))));
        }
        path(d, p, n * 9, true, shrub, bush, 1);
        disk_plan(d, center, fmax(.8, r * .06), detail, detail, 1);
        bool hydrangea = is(sp, "id", "hydrangea");
        flower_dots(d, &c, flower, hydrangea ? 6 : 9, .7, hydrangea ? .13 : .07);
    } else if (SAME(type, "grass") || SAME(form, "strappy") || SAME(form, "spiky")) {
        disk_plan(d, center, r, shrub, plant_fill(props, green, .16), 1);
        for (int i = 0; i < 16; i++) {
            double a = c.rot + i / 16. * 2 * PI;
            p[0] = canopy_point(&c, a, .06);
            p[1] = canopy_point(&c, a + .15, .55);
            p[2] = canopy_point(&c, a + .05, .95);
            path(d, p, 3, false, shrub, NONE, 1);
        }
        flower_dots(d, &c, flower, 6, .65, .08);
    } else if (SAME(type, "palm") || SAME(type, "perennial")) {
        bool palm = SAME(type, "palm"), fan = SAME(form, "palm-fan"), fern = SAME(form, "fern");
        int n = palm ? (fan ? 11 : 9) : (fern ? 9 : 7), steps = palm ? 7 : 8;
        double w = palm ? (fan ? .32 : .16) : (fern ? .18 : .35);
        if (palm) {
            int old = d->dash;
            d->dash = 4;
            disk_plan(d, center, r, blend_color(RGB(255, 255, 255), tree, .35), NONE, 1);
            d->dash = old;
        }
        for (int i = 0; i < n; i++) {
            double a = c.rot + (double)i / n * 2 * PI;
            p[0] = canopy_point(&c, a, palm ? .08 : .05);
            p[steps] = canopy_point(&c, a, palm ? 1 : .98);
            for (int k = 1; k < steps; k++) {
                double t = (double)k / steps, delta = w * sin(PI * t) * (fan ? t : 1);
                p[k] = canopy_point(&c, a + delta, t * (palm ? 1 : .98));
                p[2 * steps - k] = canopy_point(&c, a - delta, t * (palm ? 1 : .98));
            }
            path(d, p, 2 * steps, true, palm ? tree : shrub, palm ? fill : bush, 1);
            if (palm)
                segment(d, p[0], p[steps], detail, 1);
        }
        if (palm)
            disk_plan(d, center, fmax(2, r * .08), trunk, trunk, 1);
        else
            flower_dots(d, &c, flower, 5, .6, .1);
    } else {
        for (int i = 0; i < 60; i++) {
            double a = i / 60. * 2 * PI;
            p[i] = canopy_point(&c, c.rot + a, .82 + .12 * fabs(sin(5 * a)) + .06 * sin(3 * a + c.rot));
        }
        int old = d->dash;
        d->dash = 4;
        path(d, p, 60, true, shrub, plant_fill(props, green, .24), 1);
        d->dash = old;
        if (flower == NONE)
            flower = blend_color(RGB(255, 255, 255), RGB(70, 110, 55), .6);
        flower_dots(d, &c, flower, 12, .75, .035);
    }
}
void plant_icon(HDC dc, RECT r, Json *o, Json *sp) {
    if (!sp || !o || !dc)
        return;
    V center = v((r.left + r.right) * .5, (r.top + r.bottom) * .5);
    double size = fmax(1, fmax(num(o, "width"), num(o, "depth")));
    double scale = fmax(1, fmin(r.right - r.left, r.bottom - r.top) - 4) / size;
    Draw d = {.dc = dc, .overlay = true, .icon_scale = scale, .icon_origin = sub(center, mul(xy(o), scale))};
    int save = SaveDC(dc);
    IntersectClipRect(dc, r.left, r.top, r.right, r.bottom);
    plant_symbol(&d, o, sp);
    if (save)
        RestoreDC(dc, save);
}
static void panel_mark(Draw *d, V a, V b, double width, COLORREF fill) {
    V q[4], u = sub(b, a);
    if (length(u) < .001)
        return;
    footprint(mul(add(a, b), .5), atan2(u.y, u.x), length(u), width, q);
    path(d, q, 4, true, INK, fill, 1);
}
static void swing_mark(Draw *d, V hinge, V closed, double sweep, bool hidden) {
    V arc[25], arm = sub(closed, hinge);
    if (fabs(sweep) < 1e-6)
        return;
    for (int i = 0; i < 25; i++)
        arc[i] = add(hinge, rotate(arm, sweep * i / 24));
    if (d->collect || d->openings) {
        for (int i = 0; i + 4 < COUNT(arc); i += 4) {
            V x = arc[i], y = arc[i + 4];
            note_obstacle(d,
                          (FrameLabelBox){mul(add(x, y), .5), unit(sub(y, x)), dist(x, y) * .5 + 1, 2, false});
        }
        note_obstacle(d, (FrameLabelBox){mul(add(hinge, arc[24]), .5), unit(sub(arc[24], hinge)),
                                         length(arm) * .5, 1.5, false});
    }
    int save = d->dash;
    if (hidden) {
        d->dash = 4;
        segment(d, hinge, arc[24], INK, 1);
    }
    path(d, arc, 25, false, INK, NONE, 1);
    d->dash = save;
}
static void bay_plan(Draw *d, Json *r, V points[13], int n, V center, V axis, V out) {
    int saved = d->dash;
    bool garden = is(r, "family", "garden");
    V edge[13], roof[13];
    for (int i = 0; i <= n; i++)
        edge[i] = add(center, add(mul(axis, points[i].x), mul(out, points[i].y)));
    double sign = cross(axis, out) < 0 ? -1 : 1;
    for (int i = 0; i < n; i++) {
        V a = edge[i], b = edge[i + 1], u = unit(sub(b, a)), normal = mul(perp(u), sign);
        const char *style = bay_style(r, i, n);
        panel_mark(d, a, b, garden ? 2 : 3.5, RGB(255, 255, 255));
        roof[i] = add(a, mul(normal, 3.25));
        if (i)
            roof[i] = add(roof[i], mul(perp(unit(sub(edge[i], edge[i - 1]))), 1.35 * sign));
        else
            roof[0] = sub(a, mul(axis, 3));
        if (i + 1 == n)
            roof[n] = add(b, mul(axis, 3));
        if (dist(a, b) < 4)
            continue;
        V first = add(a, mul(u, 2)), end = sub(b, mul(u, 2));
        bool hung = SAME(style, "double-hung") || SAME(style, "window-single-hung");
        for (int k = 0; k < (hung ? 2 : 1); k++) {
            V shift = mul(normal, hung ? (k ? .7 : -.7) : 0);
            segment(d, add(first, shift), add(end, shift), RGB(84, 141, 166), 1);
        }
        if (SAME(style, "window-casement") && flag(r, "showOpen2d")) {
            bool right = i + 1 == n;
            double from = i ? 1.75 : .5, to = right ? .5 : 1.75;
            V start = add(a, mul(u, from)), finish = sub(b, mul(u, to));
            double sweep = clamp(num(r, "openAngle"), 5, 90) * PI / 180 * sign;
            swing_mark(d, right ? finish : start, right ? start : finish, right ? -sweep : sweep, true);
        }
    }
    for (int i = 1; i < n; i++) {
        double s = garden ? .9 : 1.6;
        panel_mark(d, sub(edge[i], mul(axis, s)), add(edge[i], mul(axis, s)), 2 * s, RGB(255, 255, 255));
    }
    if (!garden) {
        d->dash = 4;
        path(d, roof, n + 1, false, INK, NONE, 1);
        d->dash = saved;
    }
}
static void opening_plan(Draw *d, Json *o, Json *w, Json *def) {
    Json *parts = opening_parts(o);
    if (parts) {
        EACH (parts, i) {
            Json *sub0 = at(parts, i);
            opening_plan(d, sub0, w, definition(app.lib, sub0));
            if (i) {
                double x = num(sub0, "offset") - num(sub0, "width") * .5;
                panel_mark(d, along(w, x - 2), along(w, x), num(w, "thickness"), RGB(206, 202, 194));
            }
        }
        drop(parts);
        return;
    }
    Json *r = opening_details(o), *casing = get(r, "casing");
    const char *f = text(r, "family");
    bool exterior = false, win = is(o, "kind", "window");
    int side = opening_side(app.lib, plan(), &app.faces, w, o, NULL, &exterior);
    double width = num(o, "width"), off = num(o, "offset"), th = num(w, "thickness"), half = th * .5;
    V center = along(w, off), axis = unit(vec(w)), out = mul(perp(axis), side);
    V a = along(w, off - width * .5), b = along(w, off + width * .5), points0[13];
    int stations = bay_profile(o, r, points0), saved = d->dash;
    COLORREF white = RGB(255, 255, 255), glass = RGB(201, 225, 235);
    double jamb = clamp(win ? num(r, "frameWidth") : SAME(f, "sliding") ? 1.5 : .75, .05, width * .24);
    if (!SAME(f, "wrapped") && !SAME(f, "niche")) {
        panel_mark(d, a, add(a, mul(axis, jamb)), th, RGB(210, 207, 198));
        panel_mark(d, sub(b, mul(axis, jamb)), b, th, RGB(210, 207, 198));
    }
    for (int k = 0; k < 2; k++) {
        bool ext = k && exterior;
        if (!flag(casing, ext ? "exterior" : "interior") || is(casing, ext ? "extStyle" : "style", "none"))
            continue;
        double cw = clamp(num(casing, ext ? "extWidth" : "width"), 0, 16);
        V depth = mul(out, (k ? 1 : -1) * (half + .45));
        if (!flag(o, "mullL"))
            panel_mark(d, add(a, depth), sub(add(a, depth), mul(axis, cw)), .9, white);
        if (!flag(o, "mullR"))
            panel_mark(d, add(b, depth), add(add(b, depth), mul(axis, cw)), .9, white);
    }
    if (stations) {
        bay_plan(d, r, points0, stations, add(center, mul(out, half)), axis, out);
    } else if (SAME(f, "niche")) {
        double depth = clamp(num(r, "nicheDepth"), 0, fmax(0, th - 1));
        V shift = mul(out, depth * .5);
        panel_mark(d, add(a, shift), add(b, shift), th - depth, RGB(208, 205, 200));
    } else if (SAME(f, "pass-through")) {
        panel_mark(d, sub(a, mul(axis, 4)), add(b, mul(axis, 4)), th + 6, white);
        d->dash = 4;
        segment(d, a, b, INK, 1);
        d->dash = saved;
    } else {
        Leaf leaves[8];
        int n = opening_panels(plan(), def, w, o, r, side, false, leaves);
        if (SAME(f, "entry") && n == 1 && width - 1.5 >= 52) {
            double delta = (width - 1.5 - dist(leaves[0].a, leaves[0].b)) * .5;
            for (int k = 0; k < 2; k++) {
                V dir = mul(axis, k ? -1 : 1), start = add(k ? b : a, mul(dir, .75)),
                  end = add(start, mul(dir, delta));
                panel_mark(d, start, end, 1.8, glass);
                panel_mark(d, sub(end, mul(dir, 2.5)), end, th, white);
            }
        }
        if (win && !n) {
            panel_mark(d, add(a, mul(axis, jamb)), sub(b, mul(axis, jamb)), fmin(th, 3.5), white);
            segment(d, a, b, RGB(84, 141, 166), 1);
        }
        for (int i = 0; i < n; i++) {
            Leaf leaf = leaves[i];
            bool casement = SAME(f, "casement");
            double thickness = win ? 1.5 : clamp(num(r, "thickness"), .25, 4);
            if (SAME(f, "pocket")) {
                double sign = n == 1 ? (flag(o, "hingeAtB") ? 1 : -1) : (i ? 1 : -1);
                V start = sign < 0 ? a : b;
                double free0 = fmin(width / n, fmax(0, room_beside(plan(), w, o, (int)sign) - 1));
                d->dash = 4;
                panel_mark(d, start, add(start, mul(axis, sign * free0)), thickness + .6, white);
                d->dash = saved;
            }
            V end = casement ? leaf.closed : leaf.b;
            panel_mark(d, leaf.a, end, thickness, leaf.glass ? glass : white);
            if (leaf.glass)
                segment(d, leaf.a, end, RGB(84, 141, 166), 1);
            swing_mark(d, leaf.a, leaf.closed, leaf.sweep, casement || SAME(f, "shower"));
            if (flag(r, "swingBoth") && !win && fabs(leaf.sweep) > 0) {
                V shift = mul(perp(axis), flag(o, "swingRight") ? th : -th);
                swing_mark(d, add(leaf.a, shift), add(leaf.closed, shift), -leaf.sweep, true);
            }
        }
        if (SAME(f, "barn") || SAME(f, "garage") || SAME(f, "bifold")) {
            d->dash = 4;
            segment(d, a, b, INK, 1);
            d->dash = saved;
        }
    }
    if (flag(r, "topEdge")) {
        d->dash = 4;
        for (int k = -1; k <= 1; k += 2)
            segment(d, add(a, mul(out, half * k)), add(b, mul(out, half * k)), INK, 1);
        d->dash = saved;
    }
    drop(r);
}

static void symbol(Draw *d, Json *w, Json *o) {
    Json *def = definition(app.lib, o), *variant = item_variant(def, o), *prims = get(variant, "symbol");
    Json *plant = get(def, "plant");
    if (plant && !w) {
        plant_symbol(d, o, plant);
        return;
    }
    if (!prims)
        prims = get(def, "symbol");
    else
        def = variant;
    double r, sx, sy;
    V p;
    model_symbol(w, o, def, &p, &r, &sx, &sy);
    V axis = rotate(v(1, 0), r), normal = perp(axis);
    V corners[4];
    footprint(p, r, num(o, "width"), w ? num(w, "thickness") + 1 / tool_zoom() : num(o, "depth"), corners);
    if (!d->dc || !count(prims) || w)
        path(d, corners, 4, true, w ? RGB(255, 255, 255) : INK, RGB(255, 255, 255), 1);
    if (w) {
        if (d->dc || d->selecting ||
            dist(d->test, p) < num(o, "width") * 1.75 + 120 + 16 / fmax(.05, tool_zoom()))
            opening_plan(d, o, w, def);
        return;
    }
    if (!d->dc) {
        if (get(def, "electrical")) {
            V center = device_anchor(o);
            footprint(center, 0, 8, 8, corners);
            path(d, corners, 4, true, INK, INK, 1);
        }
        return;
    }
    EACH (prims, i) {
        Json *a = at(prims, i), *stroke = get(a, "stroke");
        COLORREF fill = *text(a, "fill") ? symbol_color(text(a, "fill"), 0xffffff) : NONE;
        COLORREF line = stroke ? symbol_color(text(stroke, "color"), 0x2b2a26) : fill;
        V local[65], *q = local;
        int n = 0;
        if (is(a, "k", "arc")) {
            double from = num(a, "a0"), sweep = num(a, "a1") - from;
            if (fabs(sweep) < 2 * PI - 1e-5) {
                if (flag(a, "ccw") && sweep < 0)
                    sweep += 2 * PI;
                if (!flag(a, "ccw") && sweep > 0)
                    sweep -= 2 * PI;
            }
            n = 33;
            for (int j = 0; j < n; j++)
                q[j] = add(pt(a, "c"), rotate(v(num(a, "r"), 0), from + sweep * j / (n - 1)));
        } else if (is(a, "k", "poly")) {
            Json *pts = get(a, "pts");
            n = count(pts);
            q = points(pts);
        } else if (is(a, "k", "text")) {
            V c = pt(a, "at");
            const char *label = text(d->switches, id(o));
            if (!*label)
                label = text(a, "text");
            caption(d, add(p, add(mul(axis, c.x * sx), mul(normal, c.y * sy))), label, 11, INK);
        }
        for (int j = 0; j < n; j++)
            q[j] = add(p, add(mul(axis, q[j].x * sx), mul(normal, q[j].y * sy)));
        path(d, q, n, flag(a, "closed") || fill != NONE, line, fill, 1);
        if (q != local)
            free(q);
    }
    if (!w && *text(o, "labelText"))
        caption(d, add(p, mul(normal, -18 / tool_zoom())), text(o, "labelText"), 12, INK);
    else if (*text(o, "label"))
        caption(d, p, text(o, "label"), 12, INK);
}
static void dimension(Draw *d, V a, V b, double offset) {
    V n = perp(unit(sub(b, a))), q = mul(n, offset), x = add(a, q), y = add(b, q);
    segment(d, a, x, INK, 1);
    segment(d, b, y, INK, 1);
    segment(d, x, y, INK, 1);
    V tick = mul(rotate(n, PI / 4), 4 / tool_zoom());
    segment(d, sub(x, tick), add(x, tick), INK, 1);
    segment(d, sub(y, tick), add(y, tick), INK, 1);
    char buf[64];
    plan_length(buf, dist(a, b), plan());
    caption(d, add(mul(add(x, y), .5), mul(n, -10 / tool_zoom())), buf, 13, INK);
}
static void line_head(Draw *d, V tip, V previous, const char *type, double scale, COLORREF ink, int weight) {
    if (!*type || SAME(type, "none") || dist(tip, previous) < 1e-8)
        return;
    V delta = mul(unit(sub(previous, tip)), scale);
    if (SAME(type, "dot")) {
        V dot0[16];
        for (int j = 0; j < 16; j++)
            dot0[j] = add(tip, rotate(mul(delta, .22), j * PI / 8));
        path(d, dot0, 16, true, ink, ink, 1);
        return;
    }
    if (SAME(type, "tick") || SAME(type, "slash")) {
        V axis = rotate(mul(delta, .52), PI / 4);
        segment(d, sub(tip, axis), add(tip, axis), ink, weight);
        return;
    }
    V arrow[] = {add(tip, rotate(delta, .34)), tip, add(tip, rotate(delta, -.34))};
    bool open = SAME(type, "open");
    path(d, arrow, 3, !open, ink, open ? NONE : ink, weight);
}

static void center_mark(Draw *d, V a, double size, double angle, COLORREF ink) {
    V c[15];
    double r = size * .42;
    for (int j = 0; j < 15; j++)
        c[j] = add(a, rotate(v(r, 0), angle - PI * (.28 + j * 1.44 / 14)));
    path(d, c, 15, false, ink, NONE, 1);
    V b = add(a, rotate(v(-.05 * r, 1.05 * r), angle));
    segment(d, add(a, rotate(v(-.05 * r, -1.05 * r), angle)), b, ink, 1);
    segment(d, b, add(b, rotate(v(.8 * r, 0), angle)), ink, 1);
}
static void dim_plan(Draw *d, Json *o, bool temporary) {
    DimLayout l = dim_layout(plan(), o);
    if (l.n < 2) {
        free_dim_layout(&l);
        return;
    }
    Json *s = l.style;
    COLORREF ink = temporary ? BLUE : rgb(color(text(s, "color"), 0x22211e));
    COLORREF fg = !temporary && *text(s, "textColor") ? rgb(color(text(s, "textColor"), 0x22211e)) : ink;
    int weight = (int)clamp(round(number(s, "weight", .75)), 1, 24);
    const char *mark = text(s, "arrow");
    bool tick = SAME(mark, "tick");
    for (int k = 0; k < l.n; k++) {
        DimFoot *f = l.feet + k;
        if (f->extension) {
            d->dash = f->center ? 3 : 0;
            segment(d, f->start, f->end, ink, weight);
            d->dash = 0;
            if (f->center) {
                V at0 =
                    add(f->end, mul(unit(sub(f->end, f->start)), number(s, "centerOffset", 2) + l.size * .45));
                center_mark(d, at0, l.size, flag(s, "centerSameAngle") ? l.angle : 0, ink);
            }
        }
    }
    if (l.angular) {
        V arc[97];
        for (int i = 0; i < 97; i++)
            arc[i] = add(l.center, rotate(v(l.radius, 0), l.start + l.sweep * i / 96));
        path(d, arc, 97, false, ink, NONE, weight);
    } else {
        V extra = mul(l.u, tick ? l.size * .45 : 0);
        segment(d, sub(l.feet[0].foot, extra), add(l.feet[l.n - 1].foot, extra), ink, weight);
    }
    for (int k = 0; k < l.n; k++) {
        DimFoot *f = l.feet + k;
        V a = f->foot;
        if (l.running && !k) {
            V ring[24];
            for (int i = 0; i < 24; i++)
                ring[i] = add(a, rotate(v(fmax(1, l.mark * .4), 0), i * PI / 12));
            path(d, ring, 24, true, ink, NONE, weight);
        } else if (tick) {
            V slash = rotate(mul(l.angular ? unit(sub(a, l.center)) : l.u, l.mark * .5),
                             l.angular ? PI / 4 : -PI / 4);
            segment(d, sub(a, slash), add(a, slash), ink, weight);
        } else if (l.angular)
            line_head(d, a, sub(a, f->dir), mark, l.mark, ink, weight);
        else {
            if (k)
                line_head(d, a, sub(a, l.u), mark, l.mark, ink, weight);
            if (k + 1 < l.n && (k == 0 || !SAME(mark, "dot")))
                line_head(d, a, add(a, l.u), mark, l.mark, ink, weight);
        }
    }
    int font = px(clamp(l.size * tool_zoom(), 3, 1024));
    for (int i = 0; i < l.labels; i++) {
        DimText *t = l.texts + i;
        if (t->leader) {
            V bend = t->line_end;
            if (is(s, "leader", "square")) {
                bend = add(t->line_start, mul(l.normal, dot(sub(t->line_end, t->line_start), l.normal)));
                segment(d, bend, t->line_end, ink, weight);
            }
            segment(d, t->line_start, bend, ink, weight);
            if (flag(s, "leaderArrow"))
                line_head(d, t->line_start, bend, "arrow", l.mark * .65, ink, weight);
        }
        styled_caption(d, t->center, t->value_text, font, fg, t->angle, flag(s, "textBold"),
                       flag(s, "textItalic"), option(s, "textFill", true));
    }
    free_dim_layout(&l);
}

static void draw_cad_hatch(Draw *d, const ImportElement *e, COLORREF ink);
static void shape(Draw *d, Json *o) {
    if (app.printing && flag(o, "construction"))
        return;
    bool exact = d->writer && dxf_shape(d->writer, o);
    if (exact && !*text(o, "label") && !*text(o, "arrowStart") && !*text(o, "arrowEnd"))
        return;
    CadPath g = cad_path(o, d->writer ? 256 : 96);
    V *q = g.p;
    int n = g.n;
    int weight = (int)clamp(round(number(o, "weight", 1)), 1, 24);
    COLORREF ink = rgb(color(text(o, "color"), flag(o, "construction") ? 0x6481a9 : 0x2b2a26));
    COLORREF fill = *text(o, "fill") ? rgb(color(text(o, "fill"), 0xffffff)) : NONE;
    if (!d->writer && !d->measuring && n == 4 && *text(o, "imageId")) {
        Json *picture = find_id(get(plan(), "textures"), text(o, "imageId"));
        if (picture) {
            if (!d->dc) {
                path(d, q, n, true, ink, RGB(255, 255, 255), weight);
                free(q);
                return;
            }
            if (draw_plan_picture(d->dc, picture, screen(q[0]), screen(q[1]), screen(q[3]), app.monochrome)) {
                if (d->selected)
                    path(d, q, n, true, BLUE, NONE, 2);
                free(q);
                return;
            }
        }
    }
    if (!exact && n == 1 && is(o, "kind", "point")) {
        for (int i = 0; i < 2; i++) {
            V a = rotate(v(5 / tool_zoom(), 0), i * PI / 2);
            segment(d, sub(q[0], a), add(q[0], a), ink, weight);
        }
    } else if (n >= 2) {
        if (flag(o, "infinite") && n == 2 && !d->selecting && !d->writer) {
            V u = unit(sub(q[1], q[0])), p = d->dc ? app.center : d->test;
            V c = add(q[0], mul(u, dot(sub(p, q[0]), u)));
            V e = mul(u, (app.width + app.height + 64) / app.zoom);
            q[0] = sub(c, e);
            q[1] = add(c, e);
        }
        d->dash = is(o, "dash", "center")                              ? 3
                  : is(o, "dash", "dotted")                            ? 2
                  : is(o, "dash", "hidden")                            ? 4
                  : is(o, "dash", "dashed") || flag(o, "construction") ? 1
                                                                       : 0;
        if (g.closed && num(o, "hatchSpacing") > 0 && fill == NONE) {
            ImportElement e = {
                .points = q, .n = n, .angle = num(o, "hatchAngle"), .spacing = num(o, "hatchSpacing")};
            draw_cad_hatch(d, &e, ink);
        } else if (!exact)
            path(d, q, n, g.closed, ink, fill, weight);
        d->dash = 0;
        if (!g.closed && !dxf_centerlines(d->writer)) {
            double size = clamp(number(get(settings(plan()), "cadDefaults"), "arrowSize", 9), 1, 120);
            const char *head =
                is(o, "kind", "arrow") ? (*text(o, "head") ? text(o, "head") : "arrow") : text(o, "arrowStart");
            line_head(d, q[0], q[1], head, size, ink, weight);
            line_head(d, q[n - 1], q[n - 2], text(o, "arrowEnd"), size, ink, weight);
        }
    }
    if (n && *text(o, "label"))
        caption(d, add(q[0], v(0, -12 / tool_zoom())), text(o, "label"), 12, ink);
    free(q);
}
static void arc_overlay(Draw *d, Json *draft) {
    Json *track = app.arc_track, *pts = get(draft, "pts");
    int mode = cad_arc_mode(), n = count(track);
    bool center = mode == CAD_ARC_CENTER || mode == CAD_ARC_ABOUT;
    bool freehand = mode == CAD_ARC_FREE && !flag(app.tool_options, "clicks");
    V a = xy(at(track, 0)), b = n > 1 ? xy(at(track, 1)) : app.end;
    double r = 0;
    d->dash = 1;
    if (n == 1 || (freehand && !draft)) {
        segment(d, a, app.end, BLUE, 1);
        if (center && (mode != CAD_ARC_ABOUT || app.drag == DRAG_CAD)) {
            r = dist(a, app.end);
            if (r > .05)
                disk_plan(d, a, r, BLUE, NONE, 1);
        }
    } else if (!freehand && (center || mode == CAD_ARC_TANGENT || !draft))
        segment(d, a, b, BLUE, 1);
    d->dash = 0;
    if (draft) {
        V c;
        double sw;
        if (arc_geometry(xy(at(pts, 0)), xy(at(pts, 1)), xy(at(pts, 2)), &c, &sw))
            r = dist(c, xy(at(pts, 0)));
    }
    if (r > .05 && option(app.prefs, "temporaryDimensions", true)) {
        char size[64], label[72];
        plan_length(size, r, plan());
        snprintf(label, sizeof label, "R %s", size);
        styled_caption(d, add(app.end, v(0, -15 / tool_zoom())), label, 12, BLUE, 0, true, false, true);
    }
}
static void cad_overlay(Draw *d) {
    V a = app.start, b = app.end;
    Json *draft = cad_draft();
    if (app.variant == ARC_TOOL)
        arc_overlay(d, draft);
    if (draft) {
        char hex[16];
        snprintf(hex, sizeof hex, "#%02x%02x%02x", GetRValue(BLUE), GetGValue(BLUE), GetBValue(BLUE));
        setstr(draft, "color", hex);
        if (flag(draft, "construction"))
            unset(draft, "infinite");
        shape(d, draft);
        if (app.variant != ARC_TOOL && option(app.prefs, "temporaryDimensions", true)) {
            if (is(draft, "kind", "circle")) {
                V diameter[] = {a, b};
                d->dash = 4;
                path(d, diameter, 2, false, BLUE, NONE, 1);
                d->dash = 0;
                char size[64], caption0[80];
                plan_length(size, dist(a, b), plan());
                snprintf(caption0, sizeof caption0, "%s %s",
                         app.variant == CAD_CIRCLE_RAD ? "R" : "\xe2\x8c\x80", size);
                styled_caption(d, mul(add(a, b), .5), caption0, 12, BLUE, 0, true, false, true);
            } else if (is(draft, "kind", "ellipse") || flag(draft, "box") || flag(draft, "rect")) {
                V z = v(b.x, a.y);
                if (fabs(a.x - b.x) >= 1)
                    dimension(d, a, z, (b.y > a.y ? -1 : 1) * copysign(18 / tool_zoom(), b.x - a.x));
                if (fabs(a.y - b.y) >= 1)
                    dimension(d, z, b, (b.x > a.x ? -1 : 1) * copysign(18 / tool_zoom(), b.y - a.y));
            } else if (dist(a, b) > .05)
                dimension(d, a, b, -18 / tool_zoom());
        }
        drop(draft);
    }
    if (app.variant == ARC_TOOL && cad_arc_mode() == CAD_ARC_FREE && !flag(app.tool_options, "clicks"))
        return;
    Json *track = app.sketch ? app.sketch : app.arc_track;
    EACH (track, i) {
        V square[4];
        footprint(xy(at(track, i)), 0, 7 / tool_zoom(), 7 / tool_zoom(), square);
        path(d, square, 4, true, BLUE, i ? RGB(255, 255, 255) : BLUE, 1);
    }
}
static void text_note(Draw *d, Json *o) {
    NoteBox b = note_box(plan(), o);
    COLORREF ink = rgb(color(b.ink, 0x22211e));
    V rect[] = {note_location(&b, b.left, 0), note_location(&b, b.left + b.width, 0),
                note_location(&b, b.left + b.width, b.height), note_location(&b, b.left, b.height)};
    if (!d->dc || d->measuring || d->selected || flag(o, "border") || *b.fill) {
        COLORREF fill = *b.fill ? rgb(color(b.fill, 0xffffff)) : NONE;
        path(d, rect, 4, true, flag(o, "border") ? ink : fill, d->dc ? fill : RGB(255, 255, 255), 1);
    }
    if (d->writer) {
        size_t capacity = 1;
        for (int j = 0; j < b.n; j++)
            capacity += wcslen(b.lines[j]) * 3 + 1;
        char *label = resize(NULL, capacity), *end = label;
        for (int j = 0; j < b.n; j++) {
            if (j)
                *end++ = '\n';
            int n = WideCharToMultiByte(CP_UTF8, 0, b.lines[j], -1, end, (int)(capacity - (end - label)), NULL,
                                        NULL);
            if (n)
                end += n - 1;
        }
        *end = 0;
        dxf_caption(d->writer, b.at, label, b.size, b.angle, ink,
                    is(o, "align", "center")  ? TA_CENTER
                    : is(o, "align", "right") ? TA_RIGHT
                                              : TA_LEFT,
                    2);
        free(label);
    } else if (d->dc && !d->measuring) {
        int height = px(clamp(b.size * app.zoom, 2, 1024)), angle = px(-b.angle * 1800 / PI);
        HFONT font =
            CreateFontW(-height, 0, angle, angle, b.bold ? FW_BOLD : FW_NORMAL, b.italic, b.underline, FALSE,
                        DEFAULT_CHARSET, 0, 0, app.printing ? ANTIALIASED_QUALITY : CLEARTYPE_QUALITY,
                        DEFAULT_PITCH, L"Segoe UI");
        HGDIOBJ old = SelectObject(d->dc, font);
        SetTextColor(d->dc, d->selected ? BLUE : display_color(d, ink));
        SetTextAlign(d->dc, TA_TOP | (is(o, "align", "center")  ? TA_CENTER
                                      : is(o, "align", "right") ? TA_RIGHT
                                                                : TA_LEFT));
        for (int j = 0; j < b.n; j++) {
            POINT start = pixel(note_location(&b, 0, j * 1.2 * b.size));
            const wchar_t *s = b.lines[j];
            TextOutW(d->dc, start.x, start.y, s, (int)wcslen(s));
        }
        SelectObject(d->dc, old);
        DeleteObject(font);
    }
    Json *leaders = get(o, "leaders");
    EACH (leaders, i) {
        Json *l = at(leaders, i), *pts = get(l, "pts");
        if (!count(pts))
            continue;
        V at0 = note_leader(&b, xy(at(pts, 0)));
        Json *draft = node(OBJECT), *points0 = put(draft, "pts", node(ARRAY));
        push(points0, point(at0));
        EACH (pts, j)
            push(points0, copy(at(pts, j)));
        if (flag(l, "curved"))
            setstr(draft, "kind", "spline");
        CadPath g = cad_path(draft, 96);
        path(d, g.p, g.n, false, ink, NONE, 1);
        if (g.n > 1)
            line_head(d, g.p[g.n - 1], g.p[g.n - 2], *text(l, "head") ? text(l, "head") : "arrow", b.size * 1.3,
                      ink, 1);
        free(g.p);
        drop(draft);
    }
    free_note_box(&b);
}
static void draw_block(Draw *d, Json *b) {
    Json *def = find_id(get(plan(), "cadBlockDefs"), text(b, "def")), *item;
    for (int k = 0; (item = placed_member(def, b, k)) != NULL; k++) {
        if (is(item, "kind", "text"))
            text_note(d, item);
        else
            shape(d, item);
        drop(item);
    }
    V q[4];
    if (d->dc && d->selected && cad_block_outline(b, q)) {
        bool was = d->selected;
        d->selected = false;
        d->dash = 1;
        path(d, q, 4, true, BLUE, NONE, 1);
        d->dash = 0;
        d->selected = was;
    }
}
static void disk_plan(Draw *d, V c, double radius, COLORREF ink, COLORREF fill, int width) {
    if (d->writer) {
        dxf_circle(d->writer, c, radius, 0, 2 * PI, ink, fill, width, d->dash);
        return;
    }
    V q[40];
    for (int i = 0; i < COUNT(q); i++)
        q[i] = add(c, rotate(v(radius, 0), i * 2 * PI / COUNT(q)));
    path(d, q, COUNT(q), true, ink, fill, width);
}
static void cloud_plan(Draw *d, Json *o, COLORREF ink) {
    Json *pts = get(o, "pts");
    if (count(pts) < 2)
        return;
    double sign = polygon_signed_area(pts) > 0 ? -1 : 1;
    double step = fmax(2, number(o, "arc", 15));
    int budget = 8192;
    int weight = (int)clamp(number(o, "weight", 1), 1, 24);
    EACH (pts, i) {
        V p = xy(at(pts, i)), q = xy(at(pts, (i + 1) % count(pts)));
        if (dist(p, q) < .05)
            continue;
        if (budget <= 0) {
            segment(d, p, q, ink, weight);
            continue;
        }
        int n = (int)clamp(round(dist(p, q) / step), 1, budget);
        budget -= n;
        V chord = mul(sub(q, p), 1. / n), normal = mul(perp(unit(chord)), sign);
        for (int k = 0; k < n; k++) {
            V a = add(p, mul(chord, k)), b = add(a, chord),
              mid = add(mul(add(a, b), .5), mul(normal, length(chord) * .32));
            V c;
            double sweep;
            if (!arc_geometry(a, mid, b, &c, &sweep))
                continue;
            V curve[9];
            for (int j = 0; j < 9; j++)
                curve[j] = add(c, rotate(sub(a, c), sweep * j / 8));
            path(d, curve, 9, false, ink, NONE, weight);
        }
    }
    if (*text(o, "tag")) {
        char *label = expand_text(plan(), text(o, "levelId"), text(o, "tag"));
        caption(d, add(xy(at(pts, 0)), v(0, -step)), label, px(clamp(step * .6 * tool_zoom(), 5, 200)), ink);
        free(label);
    }
}
static void north_plan(Draw *d, Json *o, COLORREF ink) {
    double r = clamp(number(o, "size", 48) * .5, 1, 1200),
           angle = number(o, "_north", num(settings(plan()), "northAngle")) * PI / 180;
    V c = pt(o, "at"), n = rotate(v(0, -r), angle), e = perp(n);
    COLORREF white = RGB(255, 255, 255);
    bool rose = is(o, "style", "compass");
    if (!is(o, "style", "simple"))
        disk_plan(d, c, r * .72, ink, NONE, 1);
    if (rose) {
        const char *names[] = {"N", "E", "S", "W"};
        for (int i = 0; i < 4; i++) {
            V axis = rotate(n, i * PI / 2), side = mul(perp(axis), .16);
            V left[] = {c, add(c, mul(axis, .95)), sub(c, side)}, right[] = {c, left[1], add(c, side)};
            path(d, left, 3, true, ink, i ? white : ink, 1);
            path(d, right, 3, true, ink, i ? ink : white, 1);
            caption(d, add(c, mul(axis, 1.22)), names[i], px(clamp(r * tool_zoom() * (i ? .29 : .42), 4, 300)),
                    ink);
        }
    } else {
        V tip = add(c, n), bottom = sub(c, n);
        segment(d, bottom, tip, ink, 1);
        V triangle[] = {tip, sub(c, mul(e, .26)), c, add(c, mul(e, .26))};
        path(d, triangle, 4, true, ink, ink, 1);
        caption(d, add(c, mul(n, 1.3)), "N", px(clamp(r * .42 * tool_zoom(), 4, 300)), ink);
    }
}
static void marker_plan(Draw *d, Json *o, COLORREF ink, double size) {
    V c = pt(o, "at");
    double r = size / 2;
    COLORREF white = RGB(255, 255, 255);
    if (is(o, "style", "level")) {
        double len = number(o, "length", size * 4);
        V tri[] = {c, add(c, v(-r, -size)), add(c, v(r, -size))};
        path(d, tri, 3, true, ink, ink, 1);
        segment(d, sub(c, v(len * .5, 0)), add(c, v(len * .5, 0)), ink, 1);
    } else {
        if (!is(o, "style", "point"))
            disk_plan(d, c, r, ink, white, 1);
        if (is(o, "style", "target"))
            disk_plan(d, c, r * .42, ink, NONE, 1);
        if (is(o, "style", "boring")) {
            for (int side = 0; side < 2; side++) {
                V wedge[14];
                wedge[0] = c;
                for (int i = 0; i <= 12; i++)
                    wedge[i + 1] = add(c, rotate(v(r, 0), side * PI + i * PI / 24));
                path(d, wedge, 14, true, ink, ink, 1);
            }
        }
        V axis = v(1.4 * r, 0);
        for (int j = 0; j < 2; j++, axis = perp(axis))
            segment(d, sub(c, axis), add(c, axis), ink, 1);
    }
    int font = px(clamp(size * .48 * tool_zoom(), 5, 220));
    char *upper = note_text(plan(), o), *lower = expand_text(plan(), text(o, "levelId"), text(o, "lower"));
    caption(d, add(c, v(0, -size * 1.4)), upper, font, ink);
    caption(d, add(c, v(0, size)), lower, font, ink);
    free(upper);
    free(lower);
}
static V outline_exit(V center, V target, const V *q, int n) {
    V dir = unit(sub(target, center));
    double best = 1e30;
    for (int i = 0; i < n; i++) {
        V start = q[i], u = sub(q[(i + 1) % n], start), v0 = sub(start, center);
        double det = cross(dir, u);
        if (fabs(det) < 1e-8)
            continue;
        double t = cross(v0, u) / det, s = cross(v0, dir) / det;
        if (t >= 0 && s >= -1e-8 && s <= 1 + 1e-8)
            best = fmin(t, best);
    }
    return best < 1e30 ? add(center, mul(dir, best)) : center;
}
static void callout_plan(Draw *d, Json *o, Json *nums, COLORREF ink, double size) {
    bool note = is(o, "kind", "note");
    Json *def = find_id(note_types(plan()), text(o, "type"));
    const char *kind = note ? (def ? text(def, "shape") : "hexagon") : text(o, "shape");
    char number0[64], sheet[64];
    char *up = note_text(plan(), o), *lo = expand_text(plan(), text(o, "levelId"), text(o, "lower"));
    const char *upper = up, *lower = lo;
    if (note) {
        snprintf(number0, sizeof number0, "%.0f", num(nums, id(o)));
        upper = number0;
        lower = "";
    } else if (*text(o, "linkPage")) {
        Json *pages = property(plan(), "layout.sheets");
        EACH (pages, i)
            if (is(o, "linkPage", id(at(pages, i)))) {
                snprintf(sheet, sizeof sheet, "%d", i + 1);
                lower = sheet;
                break;
            }
    }
    int len1 = MultiByteToWideChar(CP_UTF8, 0, upper, -1, NULL, 0),
        len2 = MultiByteToWideChar(CP_UTF8, 0, lower, -1, NULL, 0);
    double w = size * (.5 + .3 * fmax(1, fmax(len1, len2) - 1)), h = size * (*lower ? 1.5 : .9);
    V center = pt(o, "at"), tip = pt(o, "tip"), q[40];
    int n = 0;
    if (SAME(kind, "box")) {
        footprint(center, 0, w * 2, h * 2, q);
        n = 4;
    } else if (SAME(kind, "hexagon")) {
        V hex[] = {{-w - h * .6, 0}, {-w, -h}, {w, -h}, {w + h * .6, 0}, {w, h}, {-w, h}};
        for (int i = 0; i < 6; i++)
            q[n++] = add(center, hex[i]);
    } else if (SAME(kind, "bubble")) {
        double r = .9 * fmin(w, h);
        for (int j = 0; j < 4; j++) {
            V v0 = v((j == 0 || j == 3 ? 1 : -1) * (w - r), (j < 2 ? 1 : -1) * (h - r));
            for (int k = 0; k <= 6; k++)
                q[n++] = add(center, add(v0, rotate(v(r, 0), (j + k / 6.) * PI * .5)));
        }
    } else {
        w = fmax(w, h) * 1.02;
        for (int i = 0; i < 40; i++)
            q[n++] = add(center, rotate(v(w, 0), i * PI / 20));
    }
    if (get(o, "hat")) {
        double hat = num(o, "hat");
        V tri[] = {outline_exit(center, add(center, rotate(v(1, 0), hat - .62)), q, n),
                   add(center, rotate(v(fmax(w, h) * 1.75, 0), hat)),
                   outline_exit(center, add(center, rotate(v(1, 0), hat + .62)), q, n)};
        path(d, tri, 3, true, ink, ink, 1);
    }
    path(d, q, n, true, ink, RGB(255, 255, 255), 1);
    int font = px(clamp(size * tool_zoom(), 3, 512));
    if (*lower) {
        segment(d, sub(center, v(w, 0)), add(center, v(w, 0)), ink, 1);
        caption(d, add(center, v(0, -size * .7)), upper, font, ink);
        caption(d, add(center, v(0, size * .7)), lower, font, ink);
    } else
        caption(d, center, upper, font, ink);
    if (get(o, "tip") && dist(center, tip) > 1 && !inside(tip, q, n)) {
        V start = outline_exit(center, tip, q, n);
        segment(d, start, tip, ink, 1);
        line_head(d, tip, start, *text(o, "arrow") ? text(o, "arrow") : "arrow", size * 1.3, ink, 1);
    }
    free(up);
    free(lo);
}
static void note_table(Draw *d, Json *o, Json *nums, COLORREF ink, double size) {
    Json *rows = note_rows(plan(), o, nums);
    double longest = 12;
    EACH (rows, i)
        longest = fmax(longest, (double)strlen(text(at(rows, i), "text")));
    double numw = 4 * size, textw = (.6 * fmin(longest, 56) + 1.2) * size, w = numw + textw;
    V a = pt(o, "at"), right = add(a, v(w, 0));
    int font = px(clamp(size * tool_zoom(), 3, 512));
    char *title = expand_text(plan(), text(o, "levelId"), *text(o, "title") ? text(o, "title") : "Notes");
    caption(d, add(a, v(w * .5, size * 1.2)), title, font, ink);
    free(title);
    segment(d, a, right, ink, 1);
    double y = 2.4 * size;
    segment(d, add(a, v(0, y)), add(right, v(0, y)), ink, 1);
    caption(d, add(a, v(numw * .5, y + size)), "No.", font, ink);
    caption(d, add(a, v(numw + textw * .5, y + size)), "Description", font, ink);
    y += 2 * size;
    segment(d, add(a, v(0, y)), add(right, v(0, y)), ink, 1);
    Json *draft = node(OBJECT);
    setbool(draft, "rich", true);
    setnum(draft, "size", size);
    setnum(draft, "width", textw - size * 1.2);
    setstr(draft, "color", *text(o, "color") ? text(o, "color") : "#22211e");
    EACH (rows, i) {
        Json *r = at(rows, i);
        char number0[64];
        snprintf(number0, sizeof number0, "%.0f", num(r, "num"));
        setpt(draft, "at", add(a, v(numw + size * .6, y + size * .4)));
        setstr(draft, "text", text(r, "text"));
        NoteBox box = note_box(plan(), draft);
        double height = box.height + .8 * size;
        free_note_box(&box);
        caption(d, add(a, v(numw * .5, y + height * .5)), number0, font, ink);
        text_note(d, draft);
        y += height;
        segment(d, add(a, v(0, y)), add(right, v(0, y)), ink, 1);
    }
    segment(d, add(a, v(numw, 2.4 * size)), add(a, v(numw, y)), ink, 1);
    segment(d, a, add(a, v(0, y)), ink, 1);
    segment(d, right, add(right, v(0, y)), ink, 1);
    drop(draft);
    drop(rows);
}
static void annotation_plan(Draw *d, Json *o, Json *nums) {
    COLORREF ink = rgb(color(text(o, "color"), 0x22211e));
    double size = clamp(number(o, "size", 6), .1, 10000);
    if (is(o, "kind", "text"))
        text_note(d, o);
    else if (is(o, "kind", "marker"))
        marker_plan(d, o, ink, size);
    else if (is(o, "kind", "north"))
        north_plan(d, o, ink);
    else if (is(o, "kind", "note-schedule"))
        note_table(d, o, nums, ink, size);
    else if (is(o, "kind", "callout") || is(o, "kind", "note"))
        callout_plan(d, o, nums, ink, size);
    else if (is(o, "kind", "cloud"))
        cloud_plan(d, o, ink);
    else if (is(o, "kind", "label")) {
        V a = pt(o, "at"), tip = label_tip(plan(), o);
        char *label = note_text(plan(), o);
        if (dist(a, tip) > size) {
            V q = add(a, mul(unit(sub(tip, a)), size * .7));
            segment(d, q, tip, ink, 1);
            line_head(d, tip, q, *text(o, "arrow") ? text(o, "arrow") : "arrow", size, ink, 1);
        }
        caption(d, a, label, px(clamp(size * tool_zoom(), 3, 512)), ink);
        free(label);
    } else if (is(o, "kind", "arrow")) {
        Json *draft = NULL;
        if (flag(o, "curved")) {
            draft = copy(o);
            setstr(draft, "kind", "spline");
        }
        CadPath g = cad_path(draft ? draft : o, 96);
        drop(draft);
        int weight = (int)clamp(number(o, "weight", 1), 1, 24);
        path(d, g.p, g.n, false, ink, NONE, weight);
        if (g.n >= 2) {
            line_head(d, g.p[0], g.p[1], *text(o, "head") ? text(o, "head") : "arrow", size, ink, weight);
            line_head(d, g.p[g.n - 1], g.p[g.n - 2], text(o, "tail"), size, ink, weight);
        }
        free(g.p);
    } else if (get(o, "at"))
        caption(d, pt(o, "at"), text(o, "text"), px(clamp(size * tool_zoom(), 3, 512)), ink);
    else
        shape(d, o);
}
static void dashed(Draw *d, V a, V b, COLORREF ink) {
    if (d->sample) {
        int dash = d->dash;
        d->dash = 1;
        segment(d, a, b, ink, 1);
        d->dash = dash;
        return;
    }
    if (d->writer) {
        V q[] = {a, b};
        dxf_path(d->writer, q, 2, false, ink, NONE, 1, 1);
        return;
    }
    if (!d->dc || d->selected || d->measuring) {
        segment(d, a, b, ink, 1);
        return;
    }
    HPEN pen = CreatePen(PS_DASH, 1, display_color(d, ink));
    HGDIOBJ old = SelectObject(d->dc, pen);
    POINT p[] = {pixel(a), pixel(b)};
    Polyline(d->dc, p, 2);
    SelectObject(d->dc, old);
    DeleteObject(pen);
}

static void plan_rails(Draw *d, RailList *list, bool ghost) {
    for (int i = 0; i < list->n; i++) {
        RailRun r = list->runs[i];
        Json *o = r.owner;
        if (r.guard && !object_visible(plan(), o, "stairs", false))
            continue;
        double angle = atan2(r.b.y - r.a.y, r.b.x - r.a.x), w = number(o, "handrailWidth", 2.5);
        if (SAME(r.style, "solid"))
            w = number(o, "thickness", 4.5);
        V q[4];
        COLORREF ink = ghost ? RGB(113, 116, 122) : INK;
        footprint(mul(add(r.a, r.b), .5), angle, dist(r.a, r.b), w, q);
        path(d, q, 4, true, ink, RGB(245, 244, 239), 1);
        if (!d->dc)
            continue;
        for (int j = 0; j <= r.posts + 1; j++) {
            if ((j == 0 && !r.start) || (j == r.posts + 1 && !r.end))
                continue;
            V x = add(r.a, mul(sub(r.b, r.a), (double)j / (r.posts + 1)));
            double sz = rail_post_width(o);
            footprint(x, angle, sz, sz, q);
            path(d, q, 4, true, ink, RGB(215, 212, 204), 1);
        }
    }
    free(list->runs);
    *list = (RailList){0};
}
typedef struct {
    Draw *d;
    Json *o;
    StairLayout layout;
    bool ghost, arrow;
    V start[2], end[2];
} StairPlan;
static const char *stair_mode(StairPlan *st, bool after) {
    if (!st->layout.has_break || st->ghost == after)
        return "normal";
    const char *v0 = text(st->o, after ? "breakAfter" : "breakBefore");
    return *v0 ? v0 : after ? "outline" : "nothing";
}
static void draw_tread(void *ctx, const Tread *step) {
    StairPlan *st = ctx;
    Draw *d = st->d;
    StairLayout l = st->layout;
    V a = mul(add(step->front[0], step->front[1]), .5), b = mul(add(step->back[0], step->back[1]), .5);
    V normal = perp(unit(sub(l.break_b, l.break_a)));
    if (dot(normal, sub(b, a)) < 0)
        normal = mul(normal, -1);
    bool cut = l.has_break && step->flight && step->flight == l.break_flight;
    for (int i = 0; i < (cut ? 2 : 1); i++) {
        bool after = cut ? i != 0 : step->index >= l.break_index;
        const char *mode = stair_mode(st, after);
        if (SAME(mode, "nothing"))
            continue;
        V clipped[36], *q = step->points;
        int n = step->count;
        if (cut) {
            V norm = mul(normal, after ? 1 : -1);
            n = clip_polygon(q, n, norm, dot(l.break_a, norm), clipped, COUNT(clipped));
            q = clipped;
        }
        if (n < 3)
            continue;
        if (SAME(mode, "outline") && d->dc) {
            for (int j = 0; j < n; j++)
                dashed(d, q[j], q[(j + 1) % n], RGB(119, 117, 110));
        } else
            path(d, q, n, true, INK, RGB(255, 255, 255), 1);
    }
    if (step->ramp) {
        segment(d, step->front[0], b, INK, 1);
        segment(d, step->front[1], b, INK, 1);
    }
    if (!d->dc || step->landing)
        return;
    bool after = l.has_break && step->start >= l.break_at;
    if (SAME(stair_mode(st, after), "nothing") && (!l.has_break || step->end <= l.break_at))
        return;
    if (l.has_break && l.break_at > step->start && l.break_at < step->end) {
        V cut0 = add(a, mul(sub(b, a), (l.break_at - step->start) / (step->end - step->start)));
        if (SAME(stair_mode(st, true), "nothing"))
            b = cut0;
        if (SAME(stair_mode(st, false), "nothing"))
            a = cut0;
    }
    if (!st->arrow) {
        st->start[0] = a;
        st->start[1] = b;
        st->arrow = true;
    }
    st->end[0] = a;
    st->end[1] = b;
    if (!SAME(stair_mode(st, after), "outline"))
        segment(d, a, b, INK, 1);
    if (flag(st->o, "showWalkline")) {
        double off = clamp(number(st->o, "walkline", 12) / fmax(1, num(st->o, "width")), 0, 1);
        int inner = is(st->o, "turn", "left") ? 0 : 1;
        V x = add(step->front[inner], mul(sub(step->front[1 - inner], step->front[inner]), off)),
          y = add(step->back[inner], mul(sub(step->back[1 - inner], step->back[inner]), off));
        dashed(d, x, y, RGB(91, 103, 120));
    }
}
static void draw_stair_layout(Draw *d, Json *p, Json *o, bool above, StairLayout layout) {
    StairPlan st = {d, o, layout, above};
    if (is(o, "type", "spiral") || flag(o, "down"))
        st.layout.has_break = false;
    StairLayout l = st.layout;
    stair_layout(p, o, draw_tread, &st);
    if (!d->dc)
        return;
    RailList rails = {0};
    stair_rails(p, o, &rails);
    if (l.has_break) {
        int m = 0;
        for (int j = 0; j < rails.n; j++) {
            RailRun r = rails.runs[j];
            double z = l.base + l.riser * (l.break_index + 1.5);
            if (r.step > .001 && r.za < z && r.zb > z) {
                V point0 = add(r.a, mul(sub(r.b, r.a), (z - r.za) / (r.zb - r.za)));
                if (above) {
                    r.a = point0;
                    r.start = false;
                } else {
                    r.b = point0;
                    r.end = false;
                }
            } else if ((r.za >= z) != above)
                continue;
            rails.runs[m++] = r;
        }
        rails.n = m;
    }
    plan_rails(d, &rails, above);
    if (l.has_break)
        segment(d, l.break_a, l.break_b, INK, 2);
    bool down = above || flag(o, "down");
    if (st.arrow) {
        V tip = down ? st.start[0] : st.end[1], back = unit(sub(down ? st.start[1] : st.end[0], tip));
        V dir = mul(back, clamp(10 / tool_zoom(), 2, 12));
        V head[] = {add(tip, rotate(dir, .4)), tip, add(tip, rotate(dir, -.4))};
        path(d, head, 3, true, INK, INK, 1);
    }
    const char *label = text(o, "label");
    if (!*label)
        label = is(o, "type", "landing") ? "LANDING" : down ? "DN" : "UP";
    V pos = l.label;
    if (st.arrow) {
        V x = down ? st.end[1] : st.start[0], y = down ? st.end[0] : st.start[1];
        pos = add(x, mul(unit(sub(y, x)), clamp(12 / tool_zoom(), 3, 18)));
    }
    caption(d, pos, label, 12, INK);
}
static void stair_plan(Draw *d, Json *o, bool above) {
    draw_stair_layout(d, plan(), o, above, stair_layout(plan(), o, NULL, NULL));
}
typedef struct {
    int save, width, height;
    V center;
    double zoom;
    PlanPalette colors;
} PlanExample;
static bool begin_example(PlanExample *before, HDC dc, RECT r, Bounds box) {
    if (!box.valid || r.right - r.left < 32 || r.bottom - r.top < 32)
        return false;
    *before = (PlanExample){SaveDC(dc), app.width, app.height, app.center, app.zoom, palette};
    if (!before->save)
        return false;
    IntersectClipRect(dc, r.left, r.top, r.right, r.bottom);
    SetViewportOrgEx(dc, r.left, r.top, NULL);
    SetBkMode(dc, TRANSPARENT);
    app.width = r.right - r.left;
    app.height = r.bottom - r.top;
    app.center = mul(add(box.lo, box.hi), .5);
    app.zoom = fmin((app.width - 28.) / fmax(1, box.hi.x - box.lo.x),
                    (app.height - 28.) / fmax(1, box.hi.y - box.lo.y));
    palette = drawing_colors(app.prefs);
    RECT area = {0, 0, app.width, app.height};
    theme_fill(dc, &area, palette.background);

    return true;
}
static void end_example(PlanExample before, HDC dc) {
    app.width = before.width;
    app.height = before.height;
    app.center = before.center;
    app.zoom = before.zoom;
    palette = before.colors;
    RestoreDC(dc, before.save);
}
void draw_stair_example(HDC dc, RECT r, Json *p, Json *o, StairLayout layout) {
    PlanExample before;
    if (!begin_example(&before, dc, r, layout.box))
        return;
    Draw d = {.dc = dc};
    draw_stair_layout(&d, p, o, false, layout);
    end_example(before, dc);
}
static void below_stairs(Draw *d, Json *stairs) {
    if (!d->dc || app.level <= 0)
        return;
    Json *l = at(get(plan(), "levels"), app.level - 1);
    owner(d, NULL);
    EACH (stairs, i) {
        Json *o = at(stairs, i);
        if (!is(o, "levelId", id(l)) || flag(o, "down") || !option(o, "displayAbove", true) ||
            !object_visible(plan(), o, "stairs", false))
            continue;
        if (!is(o, "displayAbove", "always")) {
            StairLayout layout = stair_layout(plan(), o, NULL, NULL);
            V x = mul(add(layout.top[0], layout.top[1]), .5);
            if (room_at(&app.faces, x) < 0 && room_at(&app.faces, layout.label) < 0)
                continue;
        }
        stair_plan(d, o, true);
    }
    RailList guards = {0};
    well_guards(plan(), app.level, &app.faces, &guards);
    plan_rails(d, &guards, true);
}

static Json *roof_owner(Json *o) {
    Json *dm = get(o, "dormerId") ? find_id(get(plan(), "dormers"), text(o, "dormerId")) : NULL;
    return dm ? dm : o;
}
static bool note_inside(FrameLabelBox box, const FrameNote *note);
static V pitch_position(Draw *d, V c, V u, V *q, int n, double size, double span) {
    FrameNote ring = {.region = q, .points = n};
    const int shifts[] = {0, 1, -1, 2, -2, 3, -3, 4, -4, 5, -5, 6, -6};
    for (int i = 0; i < COUNT(shifts); i++) {
        for (int j = 0; j <= i; j++) {
            for (int flip = 0; flip <= (i != j); flip++) {
                V at0 = add(c, add(mul(u, shifts[flip ? i : j] * 16), mul(perp(u), shifts[flip ? j : i] * 16)));
                FrameLabelBox label = {at0, v(1, 0), size * 1.65 + 1.5, size * .75 + 1, false};
                FrameLabelBox arrow = {add(at0, mul(u, span * .5)), u, span * .5, 3.5, false};
                if ((d->note_budget -= 1 + 2 * n) < 0)
                    return c;
                if (!note_inside(label, &ring) || (span && !note_inside(arrow, &ring)))
                    continue;
                bool hit = false;
                for (int k = 0; k < d->n_obstacles; k++) {
                    if (--d->note_budget <= 0)
                        return c;
                    FrameLabelBox other = d->obstacles[k];
                    if (note_overlap(label, other) || (span && note_overlap(arrow, other))) {
                        hit = true;
                        break;
                    }
                }
                if (!hit) {
                    if (span)
                        note_obstacle(d, arrow);
                    return at0;
                }
            }
        }
    }
    return c;
}
static void pitch_arrow(Draw *d, Json *r, V *q, int n, COLORREF ink, bool degrees) {
    if (n < 3 || fabs(ring_area(q, n)) < 16 * 144 || get(r, "dormerId"))
        return;
    V c = {0}, u = unit(pt(r, "up"));
    for (int i = 0; i < n; i++)
        c = add(c, mul(q[i], 1. / n));
    if (!inside(c, q, n)) {
        for (int i = 0; i < n; i++) {
            V p = mul(add(add(q[i], q[(i + 1) % n]), q[(i + 2) % n]), 1. / 3);
            if (inside(p, q, n)) {
                c = p;
                break;
            }
        }
        if (!inside(c, q, n))
            return;
    }
    double pitch = num(r, "pitch");
    char buf[64];
    if (pitch < .01)
        strcpy(buf, "FLAT");
    else if (degrees)
        snprintf(buf, sizeof buf, "%.1f\xc2\xb0", atan(pitch / 12) * 180 / PI);
    else
        snprintf(buf, sizeof buf, "%.4g : 12", pitch);
    int px_height = px(clamp(7 * tool_zoom(), 8, 48));
    c = pitch_position(d, c, u, q, n, px_height / fmax(.001, tool_zoom()), pitch < .01 ? 0 : 33);
    caption(d, c, buf, px_height, ink);
    if (pitch < .01)
        return;
    double span = 38;
    for (int i = 0; i < n; i++) {
        V dir = sub(q[(i + 1) % n], q[i]);
        double det = cross(u, dir);
        if (fabs(det) < 1e-7)
            continue;
        double t = cross(sub(q[i], c), dir) / det, w = cross(sub(q[i], c), u) / det;
        if (t > 0 && w >= 0 && w <= 1)
            span = fmin(span, t);
    }
    double font = px_height / fmax(.001, tool_zoom());
    double gap =
        fmax(7, font * (fabs(u.x) * paper_text_width(buf, false, false) * .53 + fabs(u.y) * .65) + 1.5);
    if (span < fmax(20, gap + 12))
        return;
    V end = add(c, mul(u, span - 5)), base = sub(end, mul(u, 6)), side = mul(perp(u), 2.8);
    V a[] = {end, add(base, side), sub(base, side)};
    segment(d, add(c, mul(u, gap)), end, ink, 1);
    path(d, a, 3, true, ink, ink, 1);
}
void draw_roof_example(HDC dc, RECT r, Json *p, const char *level) {
    Json *planes = get(p, "roofPlanes"), *walls = get(p, "walls");
    Bounds box = {0};
    EACH (planes, i) {
        Json *plane = at(planes, i), *outline = get(plane, "outline");
        if (is(plane, "levelId", level))
            EACH (outline, j)
                include(&box, xy(at(outline, j)));
    }
    PlanExample before;
    if (!begin_example(&before, dc, r, box))
        return;
    Draw d = {.dc = dc};
    EACH (walls, i) {
        Json *wall = at(walls, i);
        if (is(wall, "levelId", level))
            segment(&d, pt(wall, "a"), pt(wall, "b"), RGB(194, 194, 194),
                    (int)clamp(round(num(wall, "thickness") * tool_zoom()), 1, 12));
    }
    bool degrees = flag(settings(p), "roofPitchDegrees");
    COLORREF ink = RGB(77, 91, 120);
    EACH (planes, i) {
        Json *plane = at(planes, i), *outline = get(plane, "outline"), *holes = roof_openings(plane);
        if (!is(plane, "levelId", level))
            continue;
        V *q = points(outline);
        path(&d, q, count(outline), true, ink, NONE, 1);
        if (count(outline) < 256 && count(planes) < 256)
            pitch_arrow(&d, plane, q, count(outline), ink, degrees);
        free(q);
        EACH (holes, j) {
            Json *loop = at(holes, j);
            q = points(loop);
            path(&d, q, count(loop), true, ink, NONE, 1);
            free(q);
        }
    }
    end_example(before, dc);
}
static void roof_plan(Draw *d, Json *planes) {
    Json *p = plan();
    COLORREF ink = RGB(77, 91, 120), trim = RGB(61, 74, 99), wall = RGB(109, 112, 128), err = RGB(192, 57, 43);
    if (d->dc) {
        RoofLine *lines;
        int n = roof_lines(p, floor_data(), &lines);
        d->roof_start = d->n_obstacles;
        for (int i = 0; i < n; i++) {
            RoofLine e = lines[i];
            Json *a = roof_owner(e.plane), *b = roof_owner(e.other);
            if (!object_visible(p, a, "roof", false) && (!b || !object_visible(p, b, "roof", false)))
                continue;
            owner_layer(d, b && selected(b) ? b : a, "roof");
            d->has_roof = true;
            note_obstacle(d, (FrameLabelBox){mul(add(e.a, e.b), .5), unit(sub(e.b, e.a)), dist(e.a, e.b) * .5,
                                             .5, false});
            if (e.kind <= EDGE_TOP || e.kind == EDGE_WALL)
                dashed(d, e.a, e.b, ink);
            else
                segment(d, e.a, e.b, ink, 1);
        }
        free(lines);
        d->roof_end = d->n_obstacles;
    }
    EACH (planes, i) {
        Json *r = at(planes, i), *o = roof_owner(r);
        if (!here(r) || !object_visible(p, o, "roof", false))
            continue;
        owner(d, o);
        Json *pts = get(r, "outline");
        V *q = points(pts);
        if (!d->dc)
            path(d, q, count(pts), true, ink, NONE, 1);
        else {
            d->has_roof = true;
            if (d->selected) {
                segment(d, pt(r, "baseA"), pt(r, "baseB"), BLUE, 2);
                V center = mul(add(pt(r, "baseA"), pt(r, "baseB")), .5);
                segment(d, center, add(center, mul(pt(r, "up"), 14 / tool_zoom())), BLUE, 2);
            }
        }
        free(q);
        Json *holes = get(r, "childCuts") ? get(r, "cutouts") : roof_openings(r);
        EACH (holes, j) {
            Json *loop = at(holes, j);
            V *cut = points(loop);
            path(d, cut, count(loop), true, ink, NONE, 1);
            free(cut);
        }
    }
    Json *lines = get(p, "gableLines");
    EACH (lines, i) {
        Json *g = at(lines, i);
        if (!here(g) || !object_visible(p, g, "roof-gable-lines", false))
            continue;
        owner(d, g);
        V a = pt(g, "a"), b = pt(g, "b"), side = mul(perp(unit(vec(g))), 5);
        dashed(d, a, b, ink);
        segment(d, sub(a, side), add(a, side), ink, 1);
        segment(d, sub(b, side), add(b, side), ink, 1);
    }
    Json *skies = get(p, "skylights");
    EACH (skies, i) {
        Json *o = at(skies, i);
        if (!here(o) || !object_visible(p, o, "roof", false))
            continue;
        Json *r = roof_at(p, level_id(), pt(o, "center"), text(o, "planeId"));
        owner(d, o);
        V q[24];
        int n = sky_outline(o, r, q);
        bool hole = flag(o, "hole");
        COLORREF col = r ? trim : err;
        path(d, q, n, true, col, hole ? RGB(245, 245, 245) : RGB(218, 235, 248), 1);
        if (!hole) {
            int j = n == 4 ? 0 : 3;
            segment(d, q[j], q[j + n / 2], col, 1);
            segment(d, q[j + n / 4], q[j + 3 * n / 4], col, 1);
        }
    }
    Json *dormers = get(p, "dormers");
    EACH (dormers, i) {
        Json *o = at(dormers, i);
        if (!here(o) || !object_visible(p, o, "roof", false))
            continue;
        owner(d, o);
        V c = pt(o, "at"), q[4];
        Json *r = roof_at(p, level_id(), c, text(o, "planeId"));
        Json *data = dormer_model(p, o, r);
        if (!data) {
            footprint(c, PI / 4, 12, 12, q);
            path(d, q, 4, true, err, NONE, 2);
            continue;
        }
        V u = pt(r, "up"), x = perp(u);
        double width = fmax(12, number(o, "width", 66)), angle = atan2(x.y, x.x), span = num(data, "cheek");
        V front = add(c, mul(u, 2.25));
        footprint(front, angle, width, 4.5, q);
        path(d, q, 4, true, wall, wall, 1);
        for (int k = -1; k <= 1; k += 2) {
            footprint(add(add(c, mul(x, (width - 4.5) * .5 * k)), mul(u, span * .5)), angle, 4.5, span, q);
            path(d, q, 4, true, wall, wall, 1);
        }
        double ww = num(data, "windowWidth");
        if (ww > 0) {
            footprint(front, angle, ww, 4.5, q);
            path(d, q, 4, true, trim, RGB(255, 255, 255), 1);
            segment(d, add(front, mul(x, ww * .5)), sub(front, mul(x, ww * .5)), trim, 1);
        }
        drop(data);
    }
}

static void deck_plan(Draw *d, Deck deck) {
    COLORREF edge = RGB(135, 113, 86), rail = RGB(106, 87, 68);
    if (deck.n)
        path(d, deck.outline, deck.n, true, INK, deck.slab ? RGB(221, 219, 215) : RGB(237, 224, 207), 1);
    if (!deck.n && !deck.rails.n && !deck.used && deck.owner)
        dashed(d, pt(deck.owner, "a"), pt(deck.owner, "b"), rail);
    for (int i = 0; i < deck.used; i++) {
        DeckPart *part = deck.parts + i;
        V *q = part->q;
        switch (part->type) {
        case DK_PLANK:
        case DK_BORDER:
            if (d->dc && tool_zoom() > .32)
                path(d, q, 4, true, edge, NONE, 1);
            break;
        case DK_JOINT:
            segment(d, q[0], q[3], edge, 1);
            break;
        case DK_STEP:
        case DK_STEP_BLOCK:
        case DK_PAD:
            path(d, q, 4, true, INK, part->type == DK_STEP ? RGB(243, 237, 225) : RGB(225, 223, 219), 1);
            break;
        case DK_COLUMN:
            path(d, q, 4, true, INK, RGB(252, 249, 242), 1);
            break;
        case DK_LINTEL:
            dashed(d, q[0], q[1], rail);
            dashed(d, q[2], q[3], rail);
            break;
        case DK_GATE: {
            V hinge[2], latch[2];
            int n = gate_leaves(part, hinge, latch);
            for (int k = 0; k < n; k++) {
                V arm = sub(latch[k], hinge[k]), a = latch[k];
                for (int j = 1; j <= 18; j++) {
                    V b = add(hinge[k], rotate(arm, (k ? -1 : 1) * j * PI / 36));
                    segment(d, a, b, rail, 1);
                    a = b;
                }
                segment(d, hinge[k], a, rail, 2);
            }
            break;
        }
        default:
            break;
        }
    }
    plan_rails(d, &deck.rails, false);
    free_deck(&deck);
}

void run_offsets(const V *q, int n, double half, V *left, V *right) {
    for (int i = 0; i < n; i++) {
        V off = {0};
        if (n > 1) {
            int j = i ? i - 1 : 0, k = i + 1 < n ? i : n - 2;
            V a = perp(unit(sub(q[j + 1], q[j]))), b = perp(unit(sub(q[k + 1], q[k]))), sum = add(a, b);
            if (length(sum) < 1e-6)
                off = mul(a, half);
            else {
                V m = unit(sum);
                off = mul(m, half / fmax(.25, dot(a, m)));
            }
        }
        left[i] = add(q[i], off);
        right[i] = sub(q[i], off);
    }
}
static void flex_edge(Draw *d, V a, V b, double width, COLORREF col) {
    double len = dist(a, b);
    if (len * tool_zoom() < 6 || tool_zoom() < .25) {
        segment(d, a, b, col, 1);
        return;
    }
    int n = (int)clamp(round(len / clamp(width * .45, 2, 6)), 1, 256) * 8;
    double amplitude = clamp(width * .07, .3, 1.2);
    V q[2049], dir = sub(b, a), normal = perp(unit(dir));
    for (int i = 0; i <= n; i++)
        q[i] = add(add(a, mul(dir, (double)i / n)), mul(normal, amplitude * sin(i * PI * .25)));
    path(d, q, n + 1, false, col, NONE, 1);
}
static void duct_hatch(Draw *d, V corners[4], V u, double spacing, bool supply, COLORREF col) {
    if (!d->writer && spacing * tool_zoom() < 2.5)
        return;
    V normal = rotate(u, (supply ? 1 : -1) * PI * .25);
    if (d->writer) {
        dxf_pattern(d->writer, corners, 4, col, atan2(normal.y, normal.x) + PI / 2, spacing, false);
        return;
    }
    double lo = INFINITY, hi = -INFINITY, distances[4];
    for (int k = 0; k < 4; k++) {
        distances[k] = dot(sub(corners[k], corners[0]), normal);
        lo = fmin(lo, distances[k]);
        hi = fmax(hi, distances[k]);
    }
    spacing = fmax(spacing, (hi - lo) / 512);
    HPEN pen = CreatePen(PS_SOLID, 1, blend_color(palette.background, display_color(d, col), .45));
    HGDIOBJ old = SelectObject(d->dc, pen);
    for (int step = 0; step < 512; step++) {
        double mark = lo + (step + .5) * spacing;
        if (mark >= hi)
            break;
        POINT line[4];
        int n = 0;
        for (int k = 0; k < 4; k++) {
            int next = (k + 1) % 4;
            double a = distances[k], b = distances[next];
            if ((a > mark) == (b > mark))
                continue;
            double t = (mark - a) / (b - a);
            line[n++] = pixel(add(corners[k], mul(sub(corners[next], corners[k]), t)));
        }
        if (n == 2)
            Polyline(d->dc, line, 2);
    }
    SelectObject(d->dc, old);
    DeleteObject(pen);
}
static void duct_plan(Draw *d, Json *o, V *q, int n, COLORREF col) {
    double width = run_width(o), half = width * .5;
    bool flex = is(o, "kind", "flex-duct");
    V *left = resize(NULL, (size_t)n * 2 * sizeof(V)), *right = left + n;
    run_offsets(q, n, half, left, right);
    for (int i = 1; i < n; i++) {
        V corners[] = {left[i - 1], left[i], right[i], right[i - 1]};
        if (!d->dc)
            path(d, corners, 4, true, col, col, 1);
        else {
            if (!flex) {
                duct_hatch(d, corners, unit(sub(q[i], q[i - 1])), clamp(width * .45, 2.5, 8),
                           is(o, "kind", "supply-duct"), col);
            } else {
                flex_edge(d, left[i - 1], left[i], width, col);
                flex_edge(d, right[i - 1], right[i], width, col);
            }
        }
    }
    if (!flex && d->dc) {
        path(d, left, n, false, col, NONE, 1);
        path(d, right, n, false, col, NONE, 1);
        if (!is(o, "shape", "rect")) {
            int save = d->dash;
            d->dash = 3;
            path(d, q, n, false, col, NONE, 1);
            d->dash = save;
        }
    }
    segment(d, left[0], right[0], col, 1);
    segment(d, left[n - 1], right[n - 1], col, 1);
    free(left);
}
static void run_plan(Draw *d, Json *o, int tees, bool preview) {
    Json *pts = get(o, "pts"), *info = run_info(o);
    int n = count(pts);
    if (n < 2)
        return;
    V *q = points(pts);
    bool duct = is(info, "family", "duct");
    COLORREF col = preview ? BLUE : rgb(color(text(info, "color"), 0x2266aa));
    if (duct)
        duct_plan(d, o, q, n, col);
    else {
        int save = d->dash;
        if (get(info, "dash"))
            d->dash = is(o, "kind", "gas") ? 3 : is(o, "kind", "vent") ? 4 : 1;
        path(d, q, n, false, col, NONE, (int)clamp(round(num(info, "width")), 1, 6));
        d->dash = save;
        if (d->dc) {
            double radius = clamp(2.2 / fmax(tool_zoom(), .01), .6, 3);
            for (int i = 1; i < n - 1; i++)
                disk_plan(d, q[i], radius, col, col, 1);
            for (int i = 0; i < 2; i++)
                if (tees & (1 << i))
                    disk_plan(d, q[i ? n - 1 : 0], radius * 1.15, col, col, 1);
        }
    }
    for (int i = 0; i < 2; i++) {
        V at0 = q[i ? n - 1 : 0];
        const char *rise = i ? "riseEnd" : "riseStart";
        if (!get(o, rise))
            continue;
        bool up = num(o, rise) > run_height(plan(), o);
        double radius = duct ? run_width(o) * .5 : fmax(1.5, run_width(o) * .62);
        bool rect = duct && is(o, "shape", "rect") && !is(o, "kind", "flex-duct");
        if (rect) {
            V box[4];
            footprint(at0, 0, radius * 2, radius * 2, box);
            path(d, box, 4, true, col, palette.background, 1);
        } else
            disk_plan(d, at0, radius, col, palette.background, 1);
        double k = rect ? radius : radius * .7071;
        if (duct)
            segment(d, sub(at0, v(k, k)), add(at0, v(k, k)), col, 1);
        if (!duct && up)
            disk_plan(d, at0, radius * .38, col, col, 1);
        else if (!duct || up)
            segment(d, sub(at0, v(k, -k)), add(at0, v(k, -k)), col, 1);
    }
    int longest = 1;
    double len = 0, total = 0;
    for (int i = 1; i < n; i++) {
        double a = dist(q[i - 1], q[i]);
        total += a;
        if (a > len) {
            len = a;
            longest = i;
        }
    }
    char label[160];
    run_label(o, label);
    double size = duct ? clamp(run_width(o) * .42, 3, 5.5) : 4.5;
    int height = px(clamp(size * tool_zoom(), 8, 128));
    double margin = strlen(label) * height * .31 / fmax(.01, tool_zoom()) + (duct ? 3 : 5);
    if (len > 2 * margin) {
        V a = q[longest - 1], u = unit(sub(q[longest], a));
        double frac = is(o, "kind", "hot")     ? .3
                      : is(o, "kind", "gas")   ? .7
                      : is(o, "kind", "drain") ? .4
                      : is(o, "kind", "vent")  ? .62
                                               : .5;
        V center = add(a, mul(u, clamp(frac * len, margin, len - margin)));
        if (u.x < 0)
            u = mul(u, -1);
        styled_caption(d, center, label, height, col, atan2(u.y, u.x), !duct, false, !preview);
    }
    if (preview) {
        char length0[64];
        plan_length(length0, total, plan());
        caption(d, add(q[n - 1], v(20 / tool_zoom(), -16 / tool_zoom())), length0, 12, BLUE);
    }
    free(q);
}

void draw_run_example(HDC dc, RECT r, Json *runs) {
    Bounds box = {0};
    EACH (runs, i) {
        Json *pts = get(at(runs, i), "pts");
        EACH (pts, j)
            include(&box, xy(at(pts, j)));
    }
    if (box.valid) {
        box.lo = sub(box.lo, v(12, 12));
        box.hi = add(box.hi, v(12, 12));
    }
    PlanExample before;
    if (!begin_example(&before, dc, r, box))
        return;
    Draw d = {.dc = dc};
    Json *walls = get(plan(), "walls");
    EACH (walls, i) {
        Json *wall = at(walls, i);
        if (here(wall))
            segment(&d, pt(wall, "a"), pt(wall, "b"), RGB(194, 194, 194),
                    (int)clamp(round(num(wall, "thickness") * tool_zoom()), 1, 12));
    }
    EACH (runs, i)
        run_plan(&d, at(runs, i), 0, false);
    end_example(before, dc);
}
static void connection_plan(Draw *d, Json *o) {
    V q[25];
    int n = wire_curve(plan(), o, q, true);
    if (n < 2)
        return;
    Json *cfg = get(settings(plan()), "electrical");
    COLORREF ink = rgb(color(text(cfg, "lineColor"), 0x3a3732));
    if (d->writer)
        dxf_path(d->writer, q, n, false, ink, NONE, 1,
                 is(cfg, "lineStyle", "solid")    ? 0
                 : is(cfg, "lineStyle", "dotted") ? 2
                                                  : 1);
    else if (!d->dc || d->selected || d->measuring || is(cfg, "lineStyle", "solid"))
        path(d, q, n, false, ink, NONE, 1);
    else {
        HPEN pen = CreatePen(is(cfg, "lineStyle", "dotted") ? PS_DOT : PS_DASH, 1, display_color(d, ink));
        HGDIOBJ old = SelectObject(d->dc, pen);
        POINT pts[25];
        for (int i = 0; i < n; i++)
            pts[i] = pixel(q[i]);
        int bk = SetBkMode(d->dc, TRANSPARENT);
        Polyline(d->dc, pts, n);
        SetBkMode(d->dc, bk);
        SelectObject(d->dc, old);
        DeleteObject(pen);
    }
    if (d->dc && option(cfg, "showLabels", true) && *text(o, "label") && wire_curve(plan(), o, q, false) == 25)
        caption(d, q[12], text(o, "label"), (int)clamp(4.5 * tool_zoom(), 9, 128), ink);
}
static void circuit_overlay(Draw *d) {
    Json **targets;
    int n = circuit_targets(plan(), app.sel, &targets);
    bool wire = get(app.sel, "from") && get(app.sel, "to");
    for (int i = 0; i < n; i++) {
        Json *o = targets[i];
        if (!object_visible(plan(), o, default_layer(o), false))
            continue;
        V pos = device_anchor(o);
        double radius = wire_radius(o) + 2.5 / fmax(tool_zoom(), .05);
        if (wire)
            disk_plan(d, pos, radius, BLUE, NONE, 2);
        else {
            POINT a = pixel(sub(pos, v(radius, radius))), b = pixel(add(pos, v(radius, radius)));
            HPEN pen = CreatePen(PS_DASH, 1, display_color(d, RGB(217, 119, 6)));
            HGDIOBJ old = SelectObject(d->dc, pen), brush = SelectObject(d->dc, GetStockObject(NULL_BRUSH));
            int bk = SetBkMode(d->dc, TRANSPARENT);
            Ellipse(d->dc, a.x, a.y, b.x, b.y);
            SetBkMode(d->dc, bk);
            SelectObject(d->dc, brush);
            SelectObject(d->dc, old);
            DeleteObject(pen);
        }
    }
    free(targets);
}
static void beam_plan(Draw *d, Json *o, bool preview) {
    if (length(vec(o)) < .5)
        return;
    V a = pt(o, "a"), b = pt(o, "b"), u = unit(vec(o)), n = mul(perp(u), num(o, "width") * .5);
    V q[] = {add(a, n), add(b, n), sub(b, n), sub(a, n)};
    COLORREF col = preview ? BLUE : RGB(125, 89, 58);
    if (!d->dc)
        path(d, q, 4, true, col, col, 1);
    else {
        for (int j = 0; j < 4; j++)
            dashed(d, q[j], q[(j + 1) % 4], col);
        double angle = atan2(u.y, u.x);
        if (angle > PI / 2 || angle < -PI / 2)
            angle += PI;
        char title[256];
        beam_label(o, true, title);
        V pos = add(mul(add(a, b), .5), mul(v(sin(angle), -cos(angle)), num(o, "width") * .5 + 5));
        rotated_caption(d, pos, title, px(clamp(6 * tool_zoom(), 8, 60)), col, angle);
    }
}
static int compare_intersections(const void *a, const void *b) {
    double diff = *(const double *)a - *(const double *)b;
    return (diff > 0) - (diff < 0);
}
static void draw_cad_hatch(Draw *d, const ImportElement *e, COLORREF ink) {
    if (d->sample)
        setbool(d->sample, "hatch", true);
    if (d->writer) {
        dxf_pattern(d->writer, e->points, e->n, ink, e->angle, e->spacing, false);
        return;
    }
    if (!d->dc || d->measuring || e->n < 3) {
        path(d, e->points, e->n, true, ink, NONE, 1);
        return;
    }
    V axis = rotate(v(1, 0), e->angle), normal = perp(axis);
    double lo = dot(e->points[0], normal), hi = lo;
    for (int i = 1; i < e->n; i++) {
        double y = dot(e->points[i], normal);
        lo = fmin(lo, y);
        hi = fmax(hi, y);
    }
    int limit = (int)fmin(8192, d->hatch_budget / e->n);
    if (!limit) {
        path(d, e->points, e->n, true, ink, NONE, 1);
        return;
    }
    double step = fmax(fmax(1 / fmax(.001, tool_zoom()), e->spacing), (hi - lo) / limit);
    double start = ceil(lo / step) * step;
    double *cuts = resize(NULL, (size_t)e->n * sizeof *cuts);
    for (int k = 0; k < limit; k++) {
        double y = start + k * step;
        if (y >= hi)
            break;
        d->hatch_budget -= e->n;
        int count0 = 0;
        for (int i = 0, j = e->n - 1; i < e->n; j = i++) {
            V a = e->points[i], b = e->points[j];
            double a0 = dot(a, normal), b0 = dot(b, normal);
            if ((a0 <= y) == (b0 <= y))
                continue;
            cuts[count0++] = dot(a, axis) + (y - a0) / (b0 - a0) * dot(sub(b, a), axis);
        }
        qsort(cuts, count0, sizeof *cuts, compare_intersections);
        V origin = mul(normal, y);
        for (int i = 1; i < count0; i += 2)
            segment(d, add(origin, mul(axis, cuts[i - 1])), add(origin, mul(axis, cuts[i])), ink, 1);
    }
    free(cuts);
}
static bool imported_primitive(void *ctx, const ImportElement *e) {
    Draw *d = ctx;
    if (d->writer)
        return dxf_primitive(d->writer, e);
    if (d->samples && e->mapped && *e->mapped)
        d->sample = ensure(d->samples, e->mapped, OBJECT);
    if (!d->dc && !d->measuring && layer_locked(e->mapped))
        return true;
    COLORREF ink = rgb(cad_paper_color(e->color, e->fill, flag(e->owner, "mono")));
    const char *style = e->dash;
    int weight = (int)clamp(round(e->weight / 25), 1, 3);
    int saved = d->dash;
    d->dash = e->fill                 ? 0
              : SAME(style, "dashed") ? 1
              : SAME(style, "dot")    ? 2
              : SAME(style, "center") ? 3
              : SAME(style, "hidden") ? 4
                                      : 0;
    switch (e->kind) {
    case IMPORT_PATH:
        if (e->hatch)
            draw_cad_hatch(d, e, ink);
        else
            path(d, e->points, e->n, e->closed || e->fill, e->fill ? NONE : ink, e->fill ? ink : NONE, weight);
        break;
    case IMPORT_CIRCLE:
    case IMPORT_ARC: {
        bool full = e->kind == IMPORT_CIRCLE;
        V q[257];
        double sweep = full ? 2 * PI : e->sweep;
        int n = (int)clamp(ceil(fabs(sweep) * sqrt(e->radius * app.zoom * .5)), full ? 24 : 4, 256);
        if (full)
            n = (n + 3) & ~3;
        for (int i = 0; i <= n; i++)
            q[i] = add(e->anchor, rotate(v(e->radius, 0), e->angle + sweep * i / n));
        path(d, q, full ? n : n + 1, full, e->fill ? NONE : ink, e->fill ? ink : NONE, weight);
        break;
    }
    case IMPORT_LABEL: {
        double height = e->height / .72;
        if ((height * tool_zoom() < 2.5 && !app.printing) || height <= 0)
            break;
        UINT align = is(e->source, "ha", "c") ? TA_CENTER : is(e->source, "ha", "r") ? TA_RIGHT : TA_LEFT;
        double offset = is(e->source, "va", "t") ? .5 : is(e->source, "va", "m") ? 0 : -.5;
        const char *t = text(e->source, "s");
        int size = (int)clamp(round(height * tool_zoom()), 1, 4096);
        for (int line = 0; *t && line < 512; line++) {
            size_t n = strcspn(t, "\r\n");
            char label[1024];
            size_t bytes = n >= sizeof label ? sizeof label - 1 : n;
            while (bytes && (t[bytes] & 0xc0) == 0x80)
                bytes--;
            memcpy(label, t, bytes);
            label[bytes] = 0;
            V pos = add(e->anchor, rotate(v(0, (line * 1.2 + offset) * height), e->angle));
            aligned_caption(d, pos, label, size, ink, e->angle, false, false, false, align);
            t += n;
            if (*t == '\r')
                t++;
            if (*t == '\n')
                t++;
        }
        break;
    }
    case IMPORT_POINT:
        disk_plan(d, e->anchor, e->radius, ink, ink, 1);
        break;
    }
    d->dash = saved;
    return true;
}
static bool draw_import(Draw *d, Json *o, int *remaining) {
    bool complete = visit_import(plan(), o, true, remaining, imported_primitive, d);
    V q[4];
    if (d->dc && d->selected && import_outline(plan(), o, q)) {
        bool selected0 = d->selected;
        d->selected = false;
        d->dash = 1;
        path(d, q, 4, true, BLUE, NONE, 1);
        d->dash = 0;
        d->selected = selected0;
    }
    return complete;
}
static void linework(Draw *d) {
    Json *nums = note_numbers(plan());
    int remaining = IMPORT_DRAW_LIMIT;
    Json *imports = get(plan(), "cadImports");
    EACH (imports, i) {
        Json *o = at(imports, i);
        if (!here(o))
            continue;
        owner(d, o);
        if (!draw_import(d, o, app.printing ? NULL : &remaining))
            break;
    }
    Json *blocks = get(plan(), "cadBlocks");
    EACH (blocks, k) {
        Json *b = at(blocks, k);
        if (here(b) && object_visible(plan(), b, *text(b, "layer") ? text(b, "layer") : "cad", false)) {
            owner(d, b);
            Json *preview = d->dc && !app.printing ? cad_stretch_preview(b) : NULL;
            draw_block(d, preview ? preview : b);
            drop(preview);
        }
    }
    for (int j = 0; j < app.faces.n; j++) {
        Json *t = app.faces.room[j].tag;
        if (!is_platform(plan(), t) || !object_visible(plan(), t, "decks", false))
            continue;
        owner(d, t);
        deck_plan(d, deck_layout(plan(), t, &app.faces, j));
    }
    const char *sets[] = {"decks", "roofPlanes", "beams",      "mepRuns",    "stairs",
                          "wires", "cadShapes",  "dimensions", "annotations"};
    const char *layers[] = {"decks", "roof",       "beams", "plumbing", "stairs", "electrical-wiring",
                            "cad",   "dimensions", "text"};
    for (int k = 0; k < COUNT(sets); k++) {
        Json *arr = get(plan(), sets[k]);
        if (k == 4)
            below_stairs(d, arr);
        if (k == 1) {
            roof_plan(d, arr);
            continue;
        }

        if (k == 3) {
            unsigned char *tees = d->dc ? run_junctions(plan(), level_id()) : NULL;
            for (int group = 0; group < 2; group++) {
                EACH (arr, i) {
                    Json *o = at(arr, i), *info = run_info(o);
                    if (!here(o) || is(info, "family", "pipe") != group ||
                        !object_visible(plan(), o, text(info, "layer"), false))
                        continue;
                    owner(d, o);
                    run_plan(d, o, tees ? tees[i] : 0, false);
                }
            }
            free(tees);
            continue;
        }
        EACH (arr, i) {
            Json *o = at(arr, i);

            if (!here(o) && !(k == 8 && is(o, "kind", "north")))
                continue;
            const char *layer = *text(o, "layer")                   ? text(o, "layer")
                                : get(o, "dxfLayer")                ? "cad-import"
                                : k == 8                            ? note_layer(o)
                                : k == 7                            ? dim_layer(plan(), o)
                                : k == 6 && flag(o, "construction") ? "cad-construction"
                                                                    : layers[k];
            if (!object_visible(plan(), o, layer, false))
                continue;
            owner_layer(d, o, layer);
            if (k == 0) {
                deck_plan(d, deck_layout(plan(), o, NULL, -1));
                continue;
            }
            if (k == 2) {
                beam_plan(d, o, false);
            } else if (k == 4) {
                stair_plan(d, o, false);
            } else if (k == 5) {
                connection_plan(d, o);
            } else if (k == 7) {
                dim_plan(d, o, false);
            } else {
                Json *preview = d->dc && !app.printing ? cad_stretch_preview(o) : NULL;
                if (k == 8)
                    annotation_plan(d, preview ? preview : o, nums);
                else
                    shape(d, preview ? preview : o);
                drop(preview);
            }
        }
    }
    drop(nums);
}

typedef struct {
    Draw *draw;
    Json *terrain;
    V labels[128];
    int count;
} Contours;
static void contour_line(void *ctx, const V *pts, int n, double z, bool primary) {
    Contours *c = ctx;
    Draw *d = c->draw;
    Json *t = c->terrain;
    COLORREF ink = primary ? RGB(125, 114, 78) : RGB(179, 171, 149);
    // Keep every GDI record small enough for both a screen and an EMF plot.
    for (int i = 0; i < n - 1; i += 4095)
        path(d, pts + i, min(n - i, 4096), false, ink, NONE, primary ? 2 : 1);
    bool show = primary ? option(t, "labelContours", true) : flag(t, "labelSecondary");
    if (!show || c->count >= COUNT(c->labels))
        return;
    double length0 = 0;
    for (int i = 1; i < n; i++)
        length0 += dist(pts[i - 1], pts[i]);
    double pxs = 1 / fmax(.02, tool_zoom()), size = fmax(7, (primary ? 9 : 7.5) * pxs);
    if (length0 < size * 6)
        return;
    int labels = (int)clamp(floor(length0 / fmax(480, 260 * pxs)), 1, 2048);
    char label[64];
    contour_label(label, t, units(plan()), z);
    if (z < -1e-6 && flag(t, "highlightNegative"))
        ink = RGB(211, 47, 47);
    double start = 0;
    int j = 1;
    for (int k = 0; k < labels && c->count < COUNT(c->labels); k++) {
        double wanted = length0 * (k + .5) / labels;
        while (j < n - 1 && start + dist(pts[j - 1], pts[j]) < wanted) {
            start += dist(pts[j - 1], pts[j]);
            j++;
        }
        V u = unit(sub(pts[j], pts[j - 1])), mid = add(pts[j - 1], mul(u, wanted - start)), p = screen(mid);
        if (p.x < 24 || p.y < 12 || p.x > app.width - 24 || p.y > app.height - 12)
            continue;
        bool clear = true;
        for (int i = 0; i < c->count; i++)
            if (dist(c->labels[i], p) < (primary ? 70 : 52)) {
                clear = false;
                break;
            }
        if (!clear)
            continue;
        c->labels[c->count++] = p;
        if (u.x < 0)
            u = mul(u, -1);
        rotated_caption(d, mid, label, (int)clamp(round(size * tool_zoom()), 8, 96), ink, atan2(u.y, u.x));
    }
}
static void hatch_polygon(Draw *d, const V *vertices, int n, int pattern, COLORREF c) {
    if (d->sample) {
        setbool(d->sample, "hatch", true);
        return;
    }
    if (n < 3 || !d->dc)
        return;
    if (d->writer) {
        double angle = pattern == HS_CROSS || pattern == HS_HORIZONTAL ? 0
                       : pattern == HS_VERTICAL                        ? PI / 2
                       : pattern == HS_FDIAGONAL                       ? PI * .25
                                                                       : -PI * .25;
        dxf_pattern(d->writer, vertices, n, c, angle, 8 / tool_zoom(),
                    pattern == HS_DIAGCROSS || pattern == HS_CROSS);
        return;
    }
    POINT small[96], *p = n <= COUNT(small) ? small : resize(NULL, (size_t)n * sizeof *p);
    for (int j = 0; j < n; j++)
        p[j] = pixel(vertices[j]);
    HBRUSH brush = CreateHatchBrush(pattern, display_color(d, c));
    HGDIOBJ old = SelectObject(d->dc, brush), pen = SelectObject(d->dc, GetStockObject(NULL_PEN));
    Polygon(d->dc, p, n);
    SelectObject(d->dc, old);
    SelectObject(d->dc, pen);
    DeleteObject(brush);
    if (p != small)
        free(p);
}
static void elevation_mark(Draw *d, V p, double radius, COLORREF c, bool reference) {
    V ring[16];
    for (int i = 0; i < COUNT(ring); i++)
        ring[i] = add(p, rotate(v(radius, 0), 2 * PI * i / COUNT(ring)));
    path(d, ring, COUNT(ring), true, c, reference ? NONE : palette.background, reference ? 2 : 1);
    V u = v(radius * 1.7, 0);
    segment(d, sub(p, u), add(p, u), c, 1);
    segment(d, sub(p, perp(u)), add(p, perp(u)), c, 1);
}
static void modifier_plan(Draw *d, Json *o, V *q, int n) {
    if (n < 3)
        return;
    bool hole = is(o, "kind", "hole"), flat = is(o, "kind", "flat"), hill = is(o, "kind", "hill"),
         valley = is(o, "kind", "valley");
    COLORREF col = rgb(0x8a6230);
    V center = get(o, "c") ? pt(o, "c") : polygon_label(q, n, ring_area(q, n));
    int dash = d->dash;
    d->dash = hole ? 0 : 4;
    path(d, q, n, true, col, blend_color(palette.background, col, hole ? .10 : .06), 1);
    d->dash = dash;
    if (hole)
        hatch_polygon(d, q, n, HS_BDIAGONAL, blend_color(palette.background, col, .4));
    else if ((hill || valley) && d->dc) {
        for (int i = 0; i < 2; i++) {
            double scale = i ? .5 : .66;
            for (int j = 0; j < n; j++)
                q[j] = add(center, mul(sub(q[j], center), scale));
            path(d, q, n, true, col, NONE, 1);
        }
    }
    char z[64] = {0}, label[100];
    if (!hole && (!flat || (get(o, "elevation") && get(o, "elevation")->kind == NUMBER)))
        plan_length(z, flat ? num(o, "elevation") : fabs(num(o, "height")), plan());
    const char *name = hole                      ? "Terrain Hole"
                       : flat                    ? "Flat"
                       : hill                    ? "Hill"
                       : valley                  ? "Valley"
                       : is(o, "kind", "raised") ? "Raised"
                                                 : "Lowered";
    snprintf(label, sizeof label, "%s%s%s%s", name, *z ? " " : "",
             flat || hole                      ? ""
             : hill || is(o, "kind", "raised") ? "+"
                                               : "-",
             z);
    styled_caption(d, center, label, px(clamp(6 * tool_zoom(), 10, 96)), col, 0, false, true, true);
}
static void terrain_plan(Draw *d, Json *t) {
    if (!t || t->kind != OBJECT)
        return;
    Json *per = get(t, "perimeter");
    Bounds b = site_perimeter_bounds(plan());
    COLORREF c = rgb(color(text(t, "lineColor"), 0x617747));
    bool cleared = flag(t, "cleared");
    V box[] = {b.lo, v(b.hi.x, b.lo.y), b.hi, v(b.lo.x, b.hi.y)};
    bool show = object_visible(plan(), t, "terrain", false);
    if (show && (count(per) >= 3 || b.valid)) {
        V *q = count(per) >= 3 ? points(per) : box;
        int n = q == box ? 4 : count(per);
        owner(d, t);
        int dash = d->dash;
        d->dash = is(t, "linePattern", "solid") ? 0 : is(t, "linePattern", "dashed") ? 1 : 3;
        COLORREF fill = NONE;
        if (d->dc && option(t, "fill", true))
            fill = blend_color(palette.background, rgb(color(text(t, "fillColor"), 0x61873b)), .12);
        path(d, q, n, true, c, fill, (int)clamp(number(t, "lineWeight", 2), 1, 12));
        d->dash = dash;
        if (flag(t, "showLabel")) {
            V pos = add(b.lo, v(24 + 12 / tool_zoom(), 24 + 12 / tool_zoom()));
            caption(d, pos, *text(t, "labelText") ? text(t, "labelText") : "Terrain", 13, c);
        }
        if (q != box)
            free(q);
    }
    if (!cleared && d->dc && option(t, "showContours", true) && visible(plan(), "contours", false)) {
        owner_layer(d, NULL, "contours");
        d->selected = false;
        Contours contours = {d, t};
        TerrainField *field = terrain_field(plan());
        int dash = d->dash;
        d->dash = 0;
        terrain_contours(field, t, units(plan()), contour_line, &contours);
        d->dash = dash;
        terrain_free(field);
    }
    if (!show)
        return;
    const char *groups[] = {"modifiers", "lines", "breaks"};
    for (int k = 0; k < COUNT(groups); k++) {
        Json *list = get(t, groups[k]);
        EACH (list, i) {
            Json *o = at(list, i);
            if (!object_visible(plan(), o, "terrain", false))
                continue;
            owner(d, o);
            bool closed = !k || flag(o, "closed");
            Json *pts = site_path(o, closed);
            if (get(o, "c") && num(o, "r") > 0)
                for (int j = 0; j < 48; j++)
                    push(pts, point(add(pt(o, "c"), rotate(v(num(o, "r"), 0), 2 * PI * j / 48))));
            V *q = points(pts);
            int n = count(pts);
            COLORREF col = rgb(0x6b4a26);
            if (!k)
                modifier_plan(d, o, q, n);
            else if (n >= 2) {
                double total = site_path_length(pts, closed);
                int dash = d->dash;
                d->dash = k == 2 ? 2 : 3;
                path(d, q, n, closed, col, closed ? blend_color(palette.background, col, .06) : NONE,
                     k == 2 ? 2 : 1);
                d->dash = dash;
                if (k == 1) {
                    V dir, pos = site_path_at(pts, closed, total / 2, &dir);
                    char label[64];
                    plan_length(label, num(o, "z"), plan());
                    if (dir.x < 0)
                        dir = mul(dir, -1);
                    styled_caption(d, pos, label, px(clamp(6 * tool_zoom(), 10, 96)), col, atan2(dir.y, dir.x),
                                   true, false, true);
                } else if (d->dc) {
                    int m = (int)clamp(floor(total / fmax(36, 30 / tool_zoom())), 1, 2048);
                    for (int j = 0; j <= m; j++) {
                        V dir, pos = site_path_at(pts, false, total * j / m, &dir),
                               u = mul(perp(dir), 4 / tool_zoom());
                        segment(d, sub(pos, u), add(pos, u), col, 1);
                    }
                }
            }
            free(q);
            drop(pts);
        }
    }
    Json *pts = get(t, "points");
    c = rgb(0x6b4a26);
    EACH (pts, i) {
        Json *sample = at(pts, i);
        V pos = pt(sample, "p");
        if (d->dc) {
            V screen0 = screen(pos);
            if (screen0.x < -100 || screen0.y < -30 || screen0.x > app.width + 100 ||
                screen0.y > app.height + 30)
                continue;
        }
        owner(d, sample);
        double r = 5 / tool_zoom();
        elevation_mark(d, pos, r, c, false);
        if (count(pts) < 800 || d->selected || tool_zoom() > 4) {
            char s[64];
            plan_length(s, num(sample, "z"), plan());
            caption(d, add(pos, v(0, -13 / tool_zoom())), s, 12, c);
        }
    }
    if (d->dc && selected(t) && !cleared && !app.printing) {
        TerrainField *field = terrain_field(plan());
        bool manual = get(t, "refPoint") != NULL;
        if (field || manual) {
            d->selected = false;
            V pos = manual ? pt(t, "refPoint") : field->reference;
            double r = 6 / tool_zoom();
            COLORREF ink = rgb(0xc2410c);
            elevation_mark(d, pos, r, ink, true);
            styled_caption(d, add(pos, v(0, -3.1 * r)),
                           manual ? "Reference Point" : "Reference Point (automatic)", 11, ink, 0, false, false,
                           true);
        }
        terrain_free(field);
    }
}
static double parcel_clearance(V *q, int n, V pos) {
    if (!inside(pos, q, n))
        return -INFINITY;
    double best = INFINITY;
    for (int i = 0; i < n; i++)
        best = fmin(best, dist(pos, closest(pos, q[i], q[(i + 1) % n])));
    for (int i = 0; i < app.faces.n; i++) {
        Room *r = app.faces.room + i;
        if (!building_room(plan(), r))
            continue;
        if (inside(pos, r->p, r->n))
            return -1;
        for (int j = 0; j < r->n; j++)
            best = fmin(best, dist(pos, closest(pos, r->p[j], r->p[(j + 1) % r->n])));
    }
    return best;
}
static V parcel_label(V *q, int n, double area, double size) {
    V center = polygon_label(q, n, area);
    double best = parcel_clearance(q, n, center);
    if (best > 4 * size)
        return center;
    Bounds b = {0};
    for (int j = 0; j < n; j++)
        include(&b, q[j]);
    V step = mul(sub(b.hi, b.lo), 1. / 14);
    for (int i = 1; i < 14; i++)
        for (int j = 1; j < 14; j++) {
            V p = add(b.lo, v(i * step.x, j * step.y));
            double score = parcel_clearance(q, n, p);
            if (score > best + 1e-6) {
                best = score;
                center = p;
            }
        }
    return center;
}
static void property_plan(Draw *d, Json *o) {
    Json *pts = get(o, "pts");
    int n = count(pts);
    if (n < 2)
        return;
    bool closed = flag(o, "closed") && n >= 3;
    V *q = points(pts);
    COLORREF ink = rgb(0x8c3b2a);
    int dash = d->dash;
    d->dash = 3;
    path(d, q, n, closed, ink, NONE, 2);
    d->dash = dash;
    double area = closed ? ring_area(q, n) : 0;
    int size = px(clamp(7 * tool_zoom(), 10, 96));
    double space = size / tool_zoom();
    if (closed && num(o, "setback") > 0) {
        double sign = area < 0 ? -1 : 1;
        Json *inner = site_offset(pts, num(o, "setback") * sign, true);
        double best = 0;
        V a0 = {0}, b0 = {0};
        COLORREF col = rgb(0x8f857a);
        if (polygon_signed_area(inner) * sign > 1) {
            EACH (inner, i) {
                V a = xy(at(inner, i)), b = xy(at(inner, (i + 1) % count(inner)));
                if (dist(a, b) > best) {
                    best = dist(a, b);
                    a0 = a;
                    b0 = b;
                }
                dashed(d, a, b, col);
            }
            if (best > space * 6) {
                V u = unit(sub(b0, a0)), pos = add(mul(add(a0, b0), .5), mul(perp(u), sign * .9 * space));
                char value[64], label[84];
                plan_length(value, num(o, "setback"), plan());
                snprintf(label, sizeof label, "%s SETBACK", value);
                if (u.x < 0)
                    u = mul(u, -1);
                styled_caption(d, pos, label, px(size * .85), col, atan2(u.y, u.x), false, true, true);
            }
        }
        drop(inner);
    }
    for (int j = 0; j < n; j++) {
        V mark[12];
        for (int k = 0; k < COUNT(mark); k++)
            mark[k] = add(q[j], rotate(v(3.2 / tool_zoom(), 0), 2 * PI * k / COUNT(mark)));
        path(d, mark, COUNT(mark), true, ink, palette.background, 1);
        if (j == n - 1 && !closed)
            break;
        V a = q[j], b = q[(j + 1) % n], u = unit(sub(b, a));
        double len = dist(a, b);
        if (!option(o, "showBearings", true) || len < 1)
            continue;
        char az[64], label[80];
        format_bearing(sub(b, a), num(settings(plan()), "northAngle"), az);
        if (len * tool_zoom() < strlen(az) * 4)
            continue;
        bool metric = units(plan()) >= MM;
        snprintf(label, sizeof label, "%.2f %s", len * (metric ? .0254 : 1. / 12), metric ? "m" : "ft");
        V normal = mul(perp(u), (area > 0 ? -1 : 1) * space * .95), mid = mul(add(a, b), .5);
        if (u.x < 0)
            u = mul(u, -1);
        double angle = atan2(u.y, u.x);
        rotated_caption(d, add(mid, normal), az, size, ink, angle);
        rotated_caption(d, sub(mid, normal), label, size, ink, angle);
    }
    styled_caption(d, add(q[0], v(space * 2, -space * 1.1)), "P.O.B.", px(size * .85), ink, 0, true, false,
                   false);
    if (closed) {
        V center = parcel_label(q, n, area, space);
        char measure[64], land[64];
        format_area(measure, fabs(area), units(plan()));
        parcel_area(land, area, units(plan()));
        const char *lines[] = {*text(o, "label") ? text(o, "label") : "Parcel", measure, land};
        for (int i = 0; i < COUNT(lines); i++)
            styled_caption(d, add(center, v(0, (i - 1) * space * 1.35)), lines[i], px(size * 1.1), ink, 0, true,
                           false, true);
    } else if (*text(o, "label")) {
        V pos = site_path_at(pts, false, site_path_length(pts, false) * .5, NULL);
        styled_caption(d, pos, text(o, "label"), size, ink, 0, true, false, true);
    }
    free(q);
}
static void site_preview_plan(Draw *d, Json *pts) {
    Json *outline = site_preview(pts);
    V *q = points(outline);
    bool closed = site_shape_tool(app.variant) || app.variant == DRIVE || app.variant == SIDEWALK ||
                  app.variant == SITE_PATH || app.variant == SITE_DRIVE_CURVE || app.variant == SITE_WALK_CURVE;
    int dash = d->dash;
    d->dash = 4;
    path(d, q, count(outline), closed, BLUE, closed ? blend_color(palette.background, BLUE, .10) : NONE, 1);
    d->dash = dash;
    free(q);
    drop(outline);
}
static void fence_plan(Draw *d, Json *o) {
    FenceLayout layout = fence_layout(o);
    COLORREF col = rgb(0x3f3b34);
    bool split = is(o, "style", "split-rail"), chain = is(o, "style", "chain-link");
    double r = split                            ? 7
               : chain                          ? 2.4
               : is(o, "style", "wrought-iron") ? 2
               : is(o, "style", "horizontal")   ? 2.5
                                                : 3.5;
    if (!layout.n) {
        V *p = points(get(o, "pts"));
        path(d, p, count(get(o, "pts")), flag(o, "closed"), col, NONE, 1);
        free(p);
    }
    for (int j = 0; j < layout.n; j++) {
        FencePost post = layout.post[j];
        V a = post.p, b = layout.post[(j + 1) % layout.n].p, span = sub(b, a);
        if (j + 1 < layout.n || layout.closed) {
            if (post.gate) {
                V swing[17];
                for (int k = 0; k < COUNT(swing); k++)
                    swing[k] = add(a, rotate(span, PI * .5 * k / (COUNT(swing) - 1)));
                segment(d, a, swing[COUNT(swing) - 1], col, 2);
                int dash = d->dash;
                d->dash = 4;
                path(d, swing, COUNT(swing), false, col, NONE, 1);
                d->dash = dash;
            } else if (split) {
                int w = px(clamp(tool_zoom() * 2, 1, 150));
                segment(d, a, b, col, w * 2);
                if (d->dc && !d->selected)
                    segment(d, a, b, palette.background, w);
            } else {
                segment(d, a, b, col, chain ? 1 : 2);
                if (chain && d->dc) {
                    int marks = (int)clamp(floor(length(span) / 48), 1, 32);
                    V u = mul(unit(span), fmax(2, 3.5 / tool_zoom())), v0 = perp(u);
                    for (int k = 0; k < marks; k++) {
                        V mid = add(a, mul(span, (k + .5) / marks));
                        segment(d, sub(mid, add(u, v0)), add(mid, add(u, v0)), col, 1);
                        segment(d, sub(mid, sub(u, v0)), add(mid, sub(u, v0)), col, 1);
                    }
                }
            }
        }
        V q[12];
        double size = fmax(r * (post.end && chain ? 1.25 : 1), 2.2 / tool_zoom());
        if (chain || split) {
            for (int k = 0; k < COUNT(q); k++)
                q[k] = add(a, rotate(v(size / 2, 0), 2 * PI * k / COUNT(q)));
            path(d, q, COUNT(q), true, col, col, 1);
        } else {
            footprint(a, atan2(post.dir.y, post.dir.x), size, size, q);
            path(d, q, 4, true, col, col, 1);
        }
    }
    free_fence(&layout);
}

static void site_plan(Draw *d) {
    if (floor_data() != site_floor(plan()))
        return;
    terrain_plan(d, get(plan(), "terrain"));
    const char *sets[] = {"paved", "terrainWalls", "propertyLines", "fences"};
    for (int k = 0; k < COUNT(sets); k++) {
        Json *a = get(plan(), sets[k]);
        EACH (a, i) {
            Json *o = at(a, i);
            if (!object_visible(plan(), o, "site", false))
                continue;
            owner(d, o);
            if (!k) {
                Json *ring = site_polygon(o);
                V *q = points(ring);
                uint32_t base = plan_color(app.lib, plan(), site_surface(plan(), o), 0xcac9c4);
                COLORREF fill = rgb(((base >> 1) & 0x7f7f7f) + 0x7f7f7f);
                path(d, q, count(ring), true, RGB(111, 104, 89), fill, flag(o, "curb") ? 3 : 1);
                if (count(ring))
                    caption(d, q[0], text(o, "label"), 12, INK);
                free(q);
                drop(ring);
            } else if (k == 1) {
                Json *line = site_path(o, false);
                V *q = points(line);
                int w = px(clamp(num(o, "thickness") * tool_zoom(), 1, 512));
                path(d, q, count(line), false, RGB(98, 85, 68), NONE, w + 2);
                if (d->dc)
                    path(d, q, count(line), false, RGB(216, 211, 201), NONE, w);
                if (is(o, "kind", "retaining")) {
                    double len = site_path_length(line, false);
                    int marks = (int)clamp(floor(len / 24), 1, 2048);
                    for (int j = 0; j <= marks; j++) {
                        V dir, p = site_path_at(line, false, len * j / marks, &dir),
                               to = add(p, mul(perp(dir), num(o, "thickness") * .5));
                        segment(d, to, add(to, mul(perp(dir), 5)), INK, 1);
                    }
                }
                free(q);
                drop(line);
            } else if (k == 3) {
                fence_plan(d, o);
            } else
                property_plan(d, o);
        }
    }
    owner(d, NULL);
}
/* Choose a spot clear of room names in the largest enclosed part of the floor.
   The footprint stays valid for the lifetime of the detected faces. */
static Draw caption_obstacles(void);
static void locate_living(Faces *f) {
    f->living_ready = true;
    Json *rings = level_footprints(plan(), f), *largest = NULL;
    double area = 0;
    EACH (rings, k) {
        double a = polygon_signed_area(at(rings, k));
        if (fabs(a) > fabs(area)) {
            largest = at(rings, k);
            area = a;
        }
    }
    if (largest && fabs(area) > 1e-6) {
        V *q = points(largest);
        int n = count(largest);
        V c = polygon_label(q, n, area);
        Draw d = caption_obstacles();
        d.collect = true;
        for (int i = 0; i < f->edges; i++) {
            Stretch e = f->edge[i];
            note_obstacle(&d, (FrameLabelBox){mul(add(e.a, e.b), .5), unit(sub(e.b, e.a)), dist(e.a, e.b) * .5,
                                              num(e.wall, "thickness") * .5 + 1, true});
        }
        const double dx[] = {0, 48, -48, 96, -96}, dy[] = {0, 30, -30, 60, -60, 90, -90};
        double best = -INFINITY;
        f->living_spot = c;
        for (int i = 0; i < COUNT(dy); i++)
            for (int j = 0; j < COUNT(dx); j++) {
                V p = add(c, v(dx[j], dy[i]));
                if (!inside(p, q, n))
                    continue;
                double clear = 40;
                for (int k = 0; k < f->n; k++) {
                    const Room *r = f->room + k;
                    Json *spec = get(r->tag, "labelSpec");
                    V other = flag(spec, "absolute") ? xy(spec) : add(r->label, xy(spec));
                    clear = fmin(clear, hypot((p.x - other.x) / 2, p.y - other.y));
                }
                FrameLabelBox box = {p, v(1, 0), 30, 12, false};
                bool overlap = false;
                for (int j0 = 0; j0 < d.n_obstacles; j0++)
                    if (note_overlap(box, d.obstacles[j0])) {
                        overlap = true;
                        break;
                    }
                double score = clear - .05 * dist(p, c) - (overlap ? 80 : 0);
                if (score > best) {
                    best = score;
                    f->living_spot = p;
                }
            }
        f->living_valid = true;
        free(d.obstacles);
        free(q);
    }
    drop(rings);
}
bool living_area(V *pos, double *area) {
    Faces *f = &app.faces;
    *area = 0;
    for (int i = 0; i < f->n; i++) {
        Room r = f->room[i];
        if (living_room_area(f, i, floor_data()))
            *area += r.standard_area;
    }
    if (!(*area > 0))
        return false;
    if (!f->living_ready)
        locate_living(f);
    if (!f->living_valid)
        return false;
    Json *label = living_label();
    *pos = add(f->living_spot, v(num(label, "dx"), num(label, "dy")));
    return true;
}
static void living_caption(Draw *d) {
    Json *o = living_label();
    V pos;
    double area;
    if (!object_visible(plan(), o, "living-area", false) || flag(o, "hidden") || !living_area(&pos, &area))
        return;
    owner(d, o);
    char line[64];
    format_area(line, area, units(plan()));
    int size = px(clamp(9 * tool_zoom(), 3, 512));
    styled_caption(d, sub(pos, v(0, 5.25)), "Living Area", size, rgb(0x3f3a30), 0, true, false, true);
    styled_caption(d, add(pos, v(0, 5.25)), line, size, rgb(0x3f3a30), 0, true, false, true);
}
static void header_lines(Draw *d, Json *ops) {
    if (!d->dc || !visible(plan(), "opening-headers", false))
        return;
    owner_layer(d, NULL, "opening-headers");
    EACH (ops, i) {
        Json *o = at(ops, i), *w = host(plan(), o);
        if (!w || !here(w))
            continue;
        V u = unit(vec(w)), off = mul(perp(u), num(w, "thickness") * .5);
        V center = along(w, num(o, "offset")), arm = mul(u, num(o, "width") * .5);
        V a = sub(center, arm), b = add(center, arm);
        dashed(d, add(a, off), add(b, off), RGB(0, 0, 0));
        dashed(d, sub(a, off), sub(b, off), RGB(0, 0, 0));
    }
}

/* Use the same direction, inset and beam spacing as the 3D ceiling. */
static void ceiling_span(Draw *d, const V *q, int n, V normal, double offset, double half_width) {
    V dir = perp(normal), origin = mul(normal, offset);
    Json *ring = node(ARRAY);
    for (int i = 0; i < n; i++)
        push(ring, point(q[i]));
    Range1 *spans = resize(NULL, (size_t)n * sizeof(Range1));
    int runs = ring_spans(ring, origin, dir, -1e9, 1e9, spans, n);
    d->dash = half_width > 0 ? 1 : 3;
    for (int i = 0; i < runs; i++) {
        V a = add(origin, mul(dir, spans[i].lo)), b = add(origin, mul(dir, spans[i].hi)),
          off = mul(normal, half_width);
        segment(d, add(a, off), add(b, off), rgb(0x6c675b), 1);
        if (half_width > 0)
            segment(d, sub(a, off), sub(b, off), rgb(0x6c675b), 1);
    }
    d->dash = 0;
    free(spans);
    drop(ring);
}
static void ceiling_grid(Draw *d, Room *r, Json *spec, bool tray) {
    int n = r->n;
    double width = clamp(number(spec, tray ? "trayInset" : "beamWidth", tray ? 18 : 6), .1, 1200);
    V *q = resize(NULL, (size_t)n * 2 * sizeof(V)), *top = q + n;
    COLORREF ink = rgb(0x6c675b);
    if (offset_ring(r->p, n, width, q)) {
        d->dash = 1;
        path(d, q, n, true, ink, NONE, 1);
        d->dash = 0;
        if (tray && is(spec, "traySides", "sloped") &&
            offset_ring(r->p, n, width + clamp(number(spec, "trayRise", 12), .1, 1200), top)) {
            d->dash = 1;
            path(d, top, n, true, ink, NONE, 1);
            d->dash = 0;
            for (int j = 0; j < n; j++)
                segment(d, q[j], top[j], ink, 1);
        } else if (!tray) {
            V axis = rise_axis(r, spec, &app.faces, false);
            double spacing = clamp(number(spec, "cofferSpacing", 48), 4, 1200);
            for (int k = 0; k < 2; k++) {
                double lo, hi;
                span_axis(r, axis, &lo, &hi);
                int divisions = (int)clamp(round((hi - lo) / spacing), 1, 40);
                for (int j = 1; j < divisions; j++)
                    ceiling_span(d, q, n, axis, lo + (hi - lo) * j / divisions, width * .5);
                axis = perp(axis);
            }
        }
    }
    free(q);
}
static void ceiling_arrow(Draw *d, const Room *r, V a, V b, double head) {
    if (dist(a, b) < head * 2 || !inside(a, r->p, r->n) || !inside(b, r->p, r->n))
        return;
    V u = unit(sub(b, a)), base = sub(b, mul(u, head)), side = mul(perp(u), head * .35);
    V tri[] = {b, add(base, side), sub(base, side)};
    segment(d, a, base, rgb(0x6c675b), 1);
    path(d, tri, 3, true, rgb(0x6c675b), rgb(0x6c675b), 1);
}
static void vault_guides(Draw *d, Room *r, Json *spec, bool vaulted, const char *pitch) {
    V axis = rise_axis(r, spec, &app.faces, vaulted), u = perp(axis);
    if (u.x + u.y < 0)
        u = mul(u, -1);
    double a, b, lo, hi;
    span_axis(r, u, &a, &b);
    span_axis(r, axis, &lo, &hi);
    double t = hi - lo, head = fmin(9, t * .08);
    if (b - a < 24 || t < 24)
        return;
    V mid = add(mul(u, a + (b - a) * .22), mul(axis, lo + t * .5));
    if (vaulted) {
        V p = sub(mid, mul(axis, t * .30)), q = add(mid, mul(axis, t * .30));
        if (!inside(p, r->p, r->n) || !inside(q, r->p, r->n))
            return;
        ceiling_arrow(d, r, p, q, head);
        double angle = atan2(axis.y, axis.x);
        if (angle > PI * .5 + 1e-6)
            angle -= PI;
        if (angle <= -PI * .5 + 1e-6)
            angle += PI;
        styled_caption(d, add(mid, mul(u, 6)), pitch, px(clamp(5 * tool_zoom(), 3, 512)), rgb(0x5c574b), angle,
                       false, true, false);
    } else {
        ceiling_span(d, r->p, r->n, axis, lo + t * .5, 0);
        for (int j = -1; j <= 1; j += 2)
            ceiling_arrow(d, r, add(mid, mul(axis, j * t * .38)), add(mid, mul(axis, j * t * .08)), head);
    }
}
static const char *ceiling_source(const Room *r) {
    Json *planes = get(plan(), "ceilingPlanes");
    EACH (planes, i) {
        Json *o = at(planes, i);
        if (!here(o))
            continue;
        V q[4];
        ceiling_corners(o, q);
        if (overlaps_room(r, q, 4))
            return "VAULTED CLG (CLG PLANES)";
    }
    planes = get(plan(), "roofPlanes");
    EACH (planes, i) {
        Json *o = at(planes, i), *ring = get(o, "outline");
        if (!here(o) || count(ring) < 3 || count(ring) > 2048 || !get(o, "baseA") || !get(o, "up"))
            continue;
        V *q = points(ring);
        bool hit = overlaps_room(r, q, count(ring));
        free(q);
        if (hit)
            return "CATHEDRAL CLG (ROOF)";
    }
    return NULL;
}
static void ceiling_guides(Draw *d) {
    if (!d->dc || !visible(plan(), "ceiling-lines", false))
        return;
    owner_layer(d, NULL, "ceiling-lines");
    for (int i = 0; i < app.faces.n; i++) {
        Room *r = &app.faces.room[i];
        Json *spec = get(r->tag, "ceiling");
        if (!spec || r->n < 3)
            continue;
        const char *kind = room_kind(app.lib, plan(), r->tag);
        if (SAME(kind, "exterior") || SAME(kind, "attic"))
            continue;
        char note[128] = {0}, height[64] = {0};
        double base = ceiling_base(&app.faces, i, num(floor_data(), "height"));
        if (fabs(base - num(floor_data(), "height")) > .01)
            plan_length(height, base, plan());
        bool tray = is(spec, "type", "tray"), vaulted = is(spec, "type", "vaulted");
        if (tray || is(spec, "type", "coffered")) {
            ceiling_grid(d, r, spec, tray);
            snprintf(note, sizeof note, "%s CLG%s%s", tray ? "TRAY" : "COFFERED", *height ? " " : "", height);
        } else if (vaulted || is(spec, "type", "cathedral")) {
            const char *follow = !vaulted && option(spec, "followRoof", true) ? ceiling_source(r) : NULL;
            if (follow)
                snprintf(note, sizeof note, "%s", follow);
            else {
                char pitch[32];
                snprintf(pitch, sizeof pitch, "%g/12",
                         round(clamp(number(spec, "pitch", 6), 0, 120) * 100) / 100);
                vault_guides(d, r, spec, vaulted, pitch);
                snprintf(note, sizeof note, "%s CLG %s", vaulted ? "VAULTED" : "CATHEDRAL", pitch);
            }
        } else if (is(spec, "type", "none"))
            snprintf(note, sizeof note, "NO CEILING");
        else if (*height)
            snprintf(note, sizeof note, "CLG %s", height);
        if (r->area >= 576 && *note)
            styled_caption(d, add(r->label, v(0, 16)), note, px(clamp(5.5 * tool_zoom(), 3, 512)),
                           rgb(0x5c574b), 0, false, true, false);
    }
}

static void draw_ceiling_slope(Draw *d, V q[4], double pitch, COLORREF c) {
    segment(d, q[0], q[1], c, 2);
    for (int j = 1; j < 4; j++)
        dashed(d, q[j], q[(j + 1) % 4], c);
    double span = dist(q[0], q[1]), depth = dist(q[0], q[3]);
    if (span < 12 || depth < 12)
        return;
    V up = unit(sub(q[3], q[0])), n = perp(up);
    V a = add(add(q[0], mul(unit(sub(q[1], q[0])), fmin(48, span * .5))), mul(up, depth * .18));
    V tip = add(a, mul(up, depth * .6));
    double head = fmin(9, depth * .08);
    V base = sub(tip, mul(up, head)), wing = mul(n, head * .35),
      arrow[] = {tip, add(base, wing), sub(base, wing)};
    segment(d, a, base, c, 1);
    path(d, arrow, 3, true, c, c, 1);
    char label[64];
    snprintf(label, sizeof label, "CLG %g/12", round(pitch * 100) / 100);
    double angle = atan2(up.y, up.x);
    if (angle > PI / 2 + 1e-6)
        angle -= PI;
    if (angle <= -PI / 2 + 1e-6)
        angle += PI;
    styled_caption(d, add(mul(add(a, tip), .5), mul(n, 7)), label, px(clamp(5 * tool_zoom(), 3, 512)), c, angle,
                   false, true, false);
}
static void ceiling_lines(Draw *d) {
    Json *planes = get(plan(), "ceilingPlanes");
    EACH (planes, i) {
        Json *o = at(planes, i);
        if (!here(o) || !object_visible(plan(), o, "ceiling-planes", false))
            continue;
        owner(d, o);
        V q[4];
        ceiling_corners(o, q);
        COLORREF c = RGB(103, 98, 143);
        draw_ceiling_slope(d, q, num(o, "pitch"), c);
    }
}
static void opening_labels(Draw *d, Json *p, Json *ops);
static void opening_symbols(Draw *d, Json *p, Json *ops) {
    d->openings = true;
    d->spans[0] = d->n_obstacles;
    EACH (ops, i) {
        Json *o = at(ops, i), *w = host(p, o);
        const char *layer = is(o, "kind", "window") ? "windows" : "doors";
        if (!w || !here(w) || !object_visible(p, o, layer, false))
            continue;
        owner_layer(d, o, layer);
        symbol(d, w, o);
    }
    d->spans[1] = d->n_obstacles;
    d->openings = false;
}
static bool clear_caption(FrameLabelBox box, const FrameNote *ring, const FrameLabelBox *nearby, int n) {
    if (!note_inside(box, ring))
        return false;
    for (int i = 0; i < n; i++)
        if (note_overlap(box, nearby[i]))
            return false;
    return true;
}
/* Only move automatic labels. Use the same swing arcs and schedule marks
   for printing, picking and dragging. No coordinates are saved on redraw. */
static double place_caption(Draw *d, const Room *room, V *anchor, double angle, double width, double height,
                            bool fixed_size) {
    Bounds b = room_bounds(room);
    V half = mul(sub(b.hi, b.lo), .5), center = mul(add(b.lo, b.hi), .5);
    FrameLabelBox bounds0 = {center, v(1, 0), half.x, half.y, false}, nearby[128];
    int n = 0;
    for (int k = 0; k < 4; k += 2)
        for (int i = d->spans[k]; i < d->spans[k + 1] && n < COUNT(nearby); i++)
            if (note_overlap(bounds0, d->obstacles[i]))
                nearby[n++] = d->obstacles[i];
    FrameNote ring = {.region = room->p, .points = room->n};
    FrameLabelBox box = {*anchor, rotate(v(1, 0), angle), width * .5 + 1.5, height * .5 + 1, false};
    if (clear_caption(box, &ring, nearby, n))
        return 1;
    V chosen = *anchor;
    double best = INFINITY, scale = 1;
    int budget = 500000;
    for (int k = 0; k <= (fixed_size ? 0 : 7); k++) {
        double f = 1 - k * .065, loss = (1 - f) * fmax(24, width);
        if (loss >= best)
            break;
        box.half_width = width * f * .5 + 1.5;
        box.half_height = height * f * .5 + 1;
        for (int i = -6; i <= 6; i++) {
            for (int j = -6; j <= 6; j++) {
                V c = add(center, v(half.x * j / 7, half.y * i / 7));
                double cost = loss + dist(c, *anchor);
                if (cost >= best)
                    continue;
                if ((budget -= 4 * room->n + n) < 0)
                    goto done;
                box.center = c;
                if (!clear_caption(box, &ring, nearby, n))
                    continue;
                best = cost;
                chosen = c;
                scale = f;
            }
        }
    }
done:
    *anchor = chosen;
    return scale;
}

static uint32_t room_back(Json *tag) {
    Json *type = get(get(plan(), "roomTypeEdits"), text(tag, "type"));
    return color(text(get(tag, "fill") ? tag : type, "fill"), 0xfbfaf7);
}
static void room_caption(Draw *d, const Room *room) {
    if (room->area < 288)
        return;
    RoomCaption label;
    room_caption_lines(room, false, &label);
    int n = label.n;
    if (!n)
        return;
    Json *tag = room->tag, *spec = get(tag, "labelSpec");
    const char **lines = label.lines;
    V size = room_dimensions(room), anchor = label.anchor;
    double sizes[12], height = label.height;
    for (int i = 0; i < n; i++)
        sizes[i] = i < label.names ? height : height * .72;
    double total, span, scale;
    for (;;) {
        total = span = 0;
        for (int i = 0; i < n; i++) {
            total += sizes[i] * 1.35;
            span = fmax(span, paper_text_width(lines[i], i < label.names, false) * sizes[i] * 1.04);
        }
        scale = fmin(1, fmin(size.x * .92 / fmax(1, span), size.y * .9 / total));
        if (get(spec, "x") || get(spec, "y") || get(spec, "size"))
            scale = 1;
        if (scale >= .55 || n == 1)
            break;
        n--;
    }
    scale = fmax(.55, scale);
    double angle = fmod(num(spec, "angle"), 360) * PI / 180;
    if (!get(spec, "x") && !get(spec, "y") && room->n >= 3)
        scale *= place_caption(d, room, &anchor, angle, span * scale, total * scale, get(spec, "size") != NULL);
    d->label_anchor = anchor;
    d->label_size = height * scale;
    span *= scale;
    total *= scale;
    owner_layer(d, tag, "room-labels");
    bool mask = false;
    if (d->has_roof && d->dc && !get(spec, "x") && !get(spec, "y") && !*text(spec, "fill")) {
        FrameLabelBox box = {anchor, rotate(v(1, 0), angle), span * .5, total * .5, false};
        for (int i = d->roof_start; i < d->roof_end; i++)
            if (note_overlap(box, d->obstacles[i])) {
                mask = true;
                break;
            }
    }
    if (flag(spec, "border") || *text(spec, "fill") || mask) {
        V corners[4];
        footprint(anchor, angle, span + 6, total + 3, corners);
        COLORREF back = *text(spec, "fill") ? rgb(color(text(spec, "fill"), 0xffffff)) : NONE;
        if (mask)
            back = visible(plan(), "rooms", false) ? rgb(room_back(tag)) : palette.background;
        path(d, corners, 4, true, flag(spec, "border") ? INK : NONE, back, 1);
    }
    double y = -total * .5;
    for (int i = 0; i < n; i++) {
        owner_layer(d, tag, lines[i] == label.measure ? "room-dims" : "room-labels");
        double h0 = sizes[i] * scale;
        V pos = add(anchor, rotate(v(0, y + h0 * .675), angle));
        styled_caption(d, pos, lines[i], px(clamp(h0 * tool_zoom(), 3, 512)),
                       i < label.names ? rgb(0x2d2a24) : rgb(0x5b5446), angle, i < label.names, false, false);
        y += h0 * 1.35;
    }
}
static Draw caption_obstacles(void) {
    Draw d = {.measuring = true, .selecting = true};
    Json *p = plan(), *ops = get(p, "openings");
    opening_symbols(&d, p, ops);
    opening_labels(&d, p, ops);
    d.selecting = d.measuring = false;
    return d;
}
void move_room_label(Json *tag, Json *target, V delta) {
    Json *spec = get(tag, "labelSpec");
    V start = xy(spec);
    double size = 0;
    if (!get(spec, "x") && !get(spec, "y")) {
        int index = room_index(tag);
        if (index >= 0) {
            const Room *room = app.faces.room + index;
            Draw d = caption_obstacles();
            d.measuring = true;
            room_caption(&d, room);
            if (d.label_size > 0) {
                start = sub(d.label_anchor, room->label);
                if (d.label_size + 1e-6 < number(get(settings(plan()), "roomLabels"), "size", 9))
                    size = d.label_size;
            }
            free(d.obstacles);
        }
    }
    Json *dest = ensure(target, "labelSpec", OBJECT);
    if (size > 0 && !get(spec, "size"))
        setnum(dest, "size", size);
    setxy(dest, add(start, delta));
}
bool room_label_hit(Json *tag, V pos) {
    int index = room_index(tag);
    if (index < 0 || !tag)
        return false;
    Draw d = caption_obstacles();
    d.test = pos;
    room_caption(&d, app.faces.room + index);
    free(d.obstacles);
    return d.hit == tag;
}
static void foundation_plan(Draw *d) {
    Json *p = plan(), *f = get(p, "foundation"), *slabs = get(p, "slabs"), *piers = get(p, "piers");
    if (flag(f, "built") && object_visible(p, f, "foundation", false) &&
        ((is(f, "type", "piers") && is(f, "levelId", level_id())) ||
         (is(f, "type", "slab") && site_floor(p) == floor_data()))) {
        Json *layout = foundation_layout(p), *beams = get(layout, "beams"), *pads = get(layout, "piers"),
             *rings = get(layout, "loops");
        owner(d, f);
        EACH (rings, i) {
            Json *ring = at(rings, i);
            V *q = points(ring);
            path(d, q, count(ring), true, RGB(131, 127, 118), NONE, 1);
            if (is(f, "type", "slab") && visible(p, "footings", false)) {
                V *inner = resize(NULL, (size_t)count(ring) * sizeof *inner);
                if (offset_ring(q, count(ring), number(f, "footingWidth", 16), inner))
                    path(d, inner, count(ring), true, RGB(148, 145, 135), NONE, 1);
                free(inner);
            }
            free(q);
        }
        Json *bearing = get(layout, "bearing");
        if (visible(p, "footings", false))
            EACH (bearing, i) {
                Json *line = at(bearing, i);
                V q[4], a = pt(line, "a"), b = pt(line, "b");
                footprint(mul(add(a, b), .5), atan2(b.y - a.y, b.x - a.x), dist(a, b),
                          number(f, "footingWidth", 16), q);
                path(d, q, 4, true, RGB(148, 145, 135), NONE, 1);
            }
        EACH (beams, i)
            segment(d, pt(at(beams, i), "a"), pt(at(beams, i), "b"), RGB(144, 120, 91),
                    px(clamp(4.5 * tool_zoom(), 1, 256)));
        EACH (pads, i) {
            Json *pad = at(pads, i);
            V q[32];
            footprint(xy(pad), 0, pier_pad(f), pier_pad(f), q);
            path(d, q, 4, true, INK, RGB(231, 226, 216), 1);
            setnum(pad, "width", number(f, "pierDiameter", 12));
            pier_outline(pad, q);
            path(d, q, 32, true, INK, RGB(181, 178, 172), 1);
        }
        drop(layout);
    }
    if (visible(p, "footings", false)) {
        Json *walls = get(p, "walls");
        EACH (walls, i) {
            Json *w = at(walls, i);
            if (!here(w) || !has_footing(p, w))
                continue;
            V q[4];
            footing_corners(p, w, &app.faces, q);
            owner(d, w);
            path(d, q, 4, true, RGB(148, 145, 135), NONE, 1);
        }
    }
    for (int pass = 0; pass < 2; pass++)
        EACH (slabs, i) {
            Json *o = at(slabs, i), *pts = get(o, "pts");
            if (!here(o) || !object_visible(p, o, "slabs", false) || flag(o, "hole") != (pass == 1) ||
                count(pts) < 3)
                continue;
            owner(d, o);
            V *q = points(pts);
            int n = count(pts);
            path(d, q, n, true, INK, pass ? RGB(255, 255, 255) : RGB(228, 224, 214), 1);
            Json *foot = get(o, "footing");
            if (!pass && foot && visible(p, "footings", false)) {
                V *edge = resize(NULL, sizeof(V) * (size_t)n);
                if (offset_ring(q, n, num(foot, "width") - num(foot, "offset"), edge))
                    path(d, edge, n, true, RGB(137, 132, 122), NONE, 1);
                if (num(foot, "offset") && offset_ring(q, n, -num(foot, "offset"), edge))
                    path(d, edge, n, true, RGB(137, 132, 122), NONE, 1);
                free(edge);
            }
            free(q);
        }
    EACH (piers, i) {
        Json *o = at(piers, i);
        if (!here(o) || !object_visible(p, o, "footings", false))
            continue;
        V q[32];
        int n = pier_outline(o, q);
        owner(d, o);
        path(d, q, n, true, INK, RGB(228, 224, 214), 1);
    }
    owner(d, NULL);
}
static void arrow_head(Draw *d, V tip, V dir, double size, COLORREF ink) {
    V back = sub(tip, mul(dir, size)), off = mul(perp(dir), size * .36);
    V q[] = {tip, add(back, off), sub(back, off)};
    path(d, q, 3, true, ink, ink, 1);
}
static double upright_angle(V dir) {
    double r = atan2(dir.y, dir.x);
    if (r > PI * .5)
        r -= PI;
    if (r < -PI * .5)
        r += PI;
    return r;
}
static bool note_axis_gap(FrameLabelBox a, FrameLabelBox b, V u) {
    double sa = fabs(dot(a.axis, u)) * a.half_width + fabs(cross(a.axis, u)) * a.half_height;
    double sb = fabs(dot(b.axis, u)) * b.half_width + fabs(cross(b.axis, u)) * b.half_height;
    return fabs(dot(sub(a.center, b.center), u)) >= sa + sb;
}
bool note_overlap(FrameLabelBox a, FrameLabelBox b) {
    return !note_axis_gap(a, b, a.axis) && !note_axis_gap(a, b, perp(a.axis)) && !note_axis_gap(a, b, b.axis) &&
           !note_axis_gap(a, b, perp(b.axis));
}
static bool note_inside(FrameLabelBox box, const FrameNote *note) {
    if (!note->points)
        return true;
    V u = mul(box.axis, box.half_width), n = mul(perp(box.axis), box.half_height);
    for (int i = -1; i <= 1; i += 2) {
        V end = add(box.center, mul(u, i));
        if (!inside(add(end, n), note->region, note->points) ||
            !inside(sub(end, n), note->region, note->points))
            return false;
    }
    return true;
}
static double note_offset(double zoom) {
    return 6 + round(clamp(5.5 * zoom, 10, 32)) * .65 / zoom;
}
static void note_boxes(const FrameNote *note, V at0, double zoom, FrameLabelBox out[2]) {
    V u = unit(note->u), axis = rotate(v(1, 0), upright_angle(u));
    double size = round(clamp(5.5 * zoom, 10, 32)) / zoom;
    out[0] = (FrameLabelBox){at0, u, note->length * .5, 4, false};
    out[1] = (FrameLabelBox){sub(at0, mul(perp(axis), note_offset(zoom))), axis,
                             strlen(note->label) * size * .28 + 1.5, size * .68 + 1.5, false};
}
V frame_note_position(const FrameNote *note, const FrameLabelBox *obstacles, int count0, double zoom,
                      int *budget, FrameLabelBox boxes[2]) {
    /* Prefer a parallel shift before sliding along the member. A wall
       blocks the note text but can be crossed by a direction arrow. */
    static const double along0[] = {0, .3, -.3, .6, -.6};
    static const int steps[] = {0, 1, -1, 2, -2, 3, -3, 4, -4};
    V axis = unit(note->u), fallback = note->pos;
    bool found = false;
    zoom = fmax(.001, zoom);
    for (int i = 0; i < COUNT(along0); i++)
        for (int j = 0; j < COUNT(steps); j++) {
            if (*budget <= 0)
                goto done;
            V c = add(note->pos, add(mul(axis, along0[i] * note->length), mul(perp(axis), steps[j] * 16)));
            note_boxes(note, c, zoom, boxes);
            *budget -= 1 + note->points;
            if (!note_inside(boxes[0], note) || !note_inside(boxes[1], note))
                continue;
            if (!found) {
                fallback = c;
                found = true;
            }
            bool hit = false;
            for (int k = 0; k < count0; k++) {
                if (--*budget <= 0)
                    goto done;
                if (note_overlap(obstacles[k], boxes[1]) ||
                    (!obstacles[k].wall && note_overlap(obstacles[k], boxes[0]))) {
                    hit = true;
                    break;
                }
            }
            if (!hit)
                return c;
        }
done:
    note_boxes(note, fallback, zoom, boxes);
    return fallback;
}
static void framing_arrow(Draw *d, V a, V b, const char *text0, int group, COLORREF ink) {
    V u = unit(sub(b, a));
    double angle = upright_angle(u);
    if (group == FRAME_CEILING)
        dashed(d, a, b, ink);
    else
        segment(d, a, b, ink, 1);
    double size = fmin(dist(a, b) * .25, clamp(9 / tool_zoom(), 3, 9));
    arrow_head(d, b, u, size, ink);
    if (group != FRAME_ROOF)
        arrow_head(d, a, mul(u, -1), size, ink);
    int font = px(clamp(5.5 * tool_zoom(), 10, 32));
    V pos = add(mul(add(a, b), .5), rotate(v(0, -note_offset(tool_zoom())), angle));
    styled_caption(d, pos, text0, font, ink, angle, false, false, true);
}
static void frame_line_plan(Draw *d, Json *line, bool labels) {
    V a = pt(line, "a"), b = pt(line, "b");
    COLORREF ink = rgb(0x2f6f9f);
    if (is(line, "kind", "reference-marker")) {
        V q[18];
        double radius = fmax(5, 4 / tool_zoom());
        for (int i = 0; i < COUNT(q); i++)
            q[i] = add(a, rotate(v(radius, 0), i * 2 * PI / COUNT(q)));
        path(d, q, COUNT(q), true, ink, rgb(0xe5edf4), 1);
        segment(d, sub(a, v(1.6 * radius, 0)), add(a, v(1.6 * radius, 0)), ink, 1);
        segment(d, sub(a, v(0, 1.6 * radius)), add(a, v(0, 1.6 * radius)), ink, 1);
        caption(d, add(a, v(radius + 9 / tool_zoom(), -radius - 5 / tool_zoom())), "FR",
                px(clamp(5 * tool_zoom(), 10, 32)), ink);
        return;
    }
    if (dist(a, b) < .5)
        return;
    if (is(line, "kind", "joist-direction")) {
        char label[88];
        joist_line_label(line, label);
        framing_arrow(d, a, b, labels ? label : "", FRAME_FLOOR, ink);
        return;
    }
    bool bearing = is(line, "kind", "bearing-line");
    if (!bearing)
        ink = rgb(0x6e4320);
    dashed(d, a, b, ink);
    if (labels) {
        const char *title = bearing                            ? "BEARING LINE"
                            : is(line, "kind", "floor-truss")  ? "FLOOR TRUSS"
                            : is(line, "kind", "roof-truss")   ? "ROOF TRUSS"
                            : is(line, "kind", "girder-truss") ? "GIRDER TRUSS"
                                                               : "BLOCKING";
        double angle = upright_angle(sub(b, a));
        int size = px(clamp(5 * tool_zoom(), 10, 32));
        rotated_caption(d, add(mul(add(a, b), .5), rotate(v(0, -size / tool_zoom()), angle)), title, size, ink,
                        angle);
    }
}
static bool note_clear(Draw *d, FrameLabelBox box) {
    for (int i = 0; i < d->n_obstacles; i++) {
        if (d->note_budget <= 0)
            break;
        d->note_budget--;
        if (!d->obstacles[i].wall && note_overlap(box, d->obstacles[i]))
            return false;
    }
    return true;
}
static void member_label(Draw *d, const Timber *m) {
    V a = v(m->a.x, m->a.z), b = v(m->b.x, m->b.z);
    double angle = upright_angle(sub(b, a));
    V axis = rotate(v(1, 0), angle), at0 = mul(add(a, b), .5);
    int size = px(clamp(4.5 * tool_zoom(), 9, 32));
    double height = size / tool_zoom(), half = m->width * .5;
    if (m->parent && SAME(m->role, "header")) {
        at0 = closest(at0, pt(m->parent, "a"), pt(m->parent, "b"));
        half = num(m->parent, "thickness") * .5;
    }
    V delta = mul(perp(axis), half + 1.5 + height * .65);
    FrameLabelBox box = {sub(at0, delta), axis, strlen(m->label) * height * .28 + 1.5, height * .68 + 1.5,
                         false};
    V center = box.center;
    if (!note_clear(d, box)) {
        box.center = add(at0, delta);
        if (note_clear(d, box))
            center = box.center;
    }
    styled_caption(d, center, m->label, size, rgb(0x5c3a1c), angle, false, false, true);
}
static void framing_plan(Draw *d) {
    Json *p = plan(), *lines = get(p, "framingLines");
    bool labels = visible(p, "framing-labels", false);
    if (visible(p, "framing", false) || labels || count(get(p, "framingMembers"))) {
        HouseFrame f = build_frame(p, FRAME_EVERY, false, level_id());
        Timber current;
        bool active =
            app.preview_member && selected(app.preview_member) && read_timber(p, app.preview_member, &current);
        for (int i = 0; i < f.n; i++) {
            Timber m = f.items[i];
            bool live = active && !m.source && timber_matches(&m, &current);
            if (!d->dc && !m.source && !live)
                continue;
            if (!frame_plan_member(&m) || !frame_visible(p, &m, true))
                continue;
            if (m.source && get(m.source, "a") && !d->dc)
                continue;
            owner_layer(d, live ? app.preview_member : m.source, m.source ? NULL : "framing");
            if (d->writer && !m.source)
                dxf_layer(d->writer, "framing", false);
            V q[8];
            int n = timber_outline(&m, q);
            if (n < 3)
                continue;
            bool header = SAME(m.role, "header"),
                 stud = m.group == FRAME_WALL && fabs(m.b.y - m.a.y) > 1 && !m.plumb;
            COLORREF ink = rgb(header || stud ? 0x6e4320 : m.group == FRAME_ROOF ? 0x8a5530 : 0x9a6534);
            if (d->dc && !d->selected && (header || SAME(m.role, "ceiling-joist"))) {
                for (int j = 0; j < n; j++)
                    dashed(d, q[j], q[(j + 1) % n], ink);
            } else
                path(d, q, n, true, ink,
                     d->selected ? rgb(0xb3cfff)
                     : stud      ? rgb(0xf4f2f0)
                     : d->dc     ? NONE
                                 : ink,
                     1);
            if (stud && n == 4 && tool_zoom() * m.width > 2.5) {
                segment(d, q[0], q[2], ink, 1);
                segment(d, q[1], q[3], ink, 1);
            }
        }
        owner(d, NULL);
        if (d->dc && labels) {
            if (d->samples)
                d->sample = ensure(d->samples, "framing-labels", OBJECT);
            if (d->writer)
                dxf_layer(d->writer, "framing-labels", false);
            for (int i = 0; i < f.n; i++) {
                Timber *m = f.items + i;
                if (m->label[0] && m->span <= 0 && frame_plan_member(m))
                    member_label(d, m);
            }
            for (int pass = 0; pass < 2; pass++)
                for (int i = 0; i < f.count; i++) {
                    FrameNote *note = f.notes + i;
                    if ((note->group == FRAME_ROOF) != (pass == 0))
                        continue;
                    V arm = mul(note->u, note->length * .5);
                    FrameLabelBox boxes[2];
                    V pos = frame_note_position(note, d->obstacles, d->n_obstacles, tool_zoom(),
                                                &d->note_budget, boxes);
                    note_obstacle(d, boxes[0]);
                    framing_arrow(d, sub(pos, arm), add(pos, arm), note->label, note->group, rgb(0x5c3a1c));
                }
        }
        free_frame(&f);
    }
    EACH (lines, j) {
        Json *line = at(lines, j);
        if (!here(line) || !object_visible(p, line, framing_line_layer(line), false))
            continue;
        owner(d, line);
        frame_line_plan(d, line, labels || !visible(p, "framing", false));
    }
    owner(d, NULL);
}

static void cabinet_plan(Draw *d, Json *o) {
    Cabinet c = cabinet(plan(), o);
    Footprint fp = cabinet_outline(c, false);
    COLORREF ink = RGB(73, 67, 59), fill = c.wall ? NONE : c.filler ? RGB(214, 203, 185) : RGB(243, 239, 231);
    path(d, fp.pt, fp.n, true, ink, d->dc ? fill : RGB(255, 255, 255), 1);
    for (int i = 0; i < fp.n; i++)
        if (fp.edge[i] == CAB_FRONT) {
            V a = fp.pt[i], b = fp.pt[(i + 1) % fp.n], off = mul(perp(unit(sub(b, a))), .8);
            segment(d, add(a, off), add(b, off), ink, 1);
        }
    if (SAME(c.type, "corner") && is(c.props, "cornerType", "lazy-susan")) {
        V arc[28];
        double radius = .37 * fmin(c.width, c.depth);
        for (int i = 0; i < COUNT(arc); i++)
            arc[i] = add(c.center, rotate(v(radius, 0), 2 * PI * i / COUNT(arc)));
        path(d, arc, COUNT(arc), true, RGB(153, 142, 125), NONE, 1);
    }
    if (c.island && c.seat > 0)
        segment(d, cabinet_xy(c, -c.width * .5, c.seat - c.depth * .5),
                cabinet_xy(c, c.width * .5, c.seat - c.depth * .5), ink, 1);
    Basin basins[2];
    int n = cabinet_basins(c, basins);
    for (int j = 0; j < n; j++) {
        Basin b = basins[j];
        Json *pts = basin_outline(c, b, 0);
        V *q = points(pts);
        path(d, q, count(pts), true, ink, RGB(220, 226, 227), 1);
        free(q);
        drop(pts);
        if (b.show_faucet) {
            V tap = cabinet_xy(c, b.faucet.x, b.faucet.y);
            segment(d, tap, add(tap, mul(c.d, c.vanity ? 4 : 6)), ink, 2);
        }
        for (int k = 0; k < (b.cooktop ? 4 : 1); k++) {
            V center = cabinet_xy(c, b.center.x + (b.cooktop ? (k & 1 ? 1 : -1) * b.w * .25 : 0),
                                  b.center.y + (b.cooktop ? (k & 2 ? 1 : -1) * b.d * .24 : 0));
            V ring[18];
            for (int i = 0; i < COUNT(ring); i++)
                ring[i] = add(center, rotate(v(b.cooktop ? b.d * .16 : .7, 0), 2 * PI * i / COUNT(ring)));
            path(d, ring, COUNT(ring), true, ink, NONE, 1);
        }
    }
    bool doors = flag(c.props, "openDoors"), drawers0 = flag(c.props, "openDrawers"),
         closed = flag(get(settings(plan()), "cabinets"), "showClosedFronts");
    if (doors || drawers0 || closed) {
        int size;
        CabinetFace *faces = all_cabinet_faces(plan(), c, &size);
        for (int i = 0; i < size; i++) {
            CabinetFace item = faces[i];
            V a = item.a, b = item.b;
            if (closed)
                segment(d, a, b, ink, 2);
            double sign = cross(c.u, c.d) < 0 ? -1 : 1;
            if (SAME(c.type, "wall-corner") || SAME(c.type, "end") ||
                (SAME(c.type, "corner") && !is(c.props, "cornerType", "blind")))
                sign = 1;
            if (doors && SAME(item.kind, "door")) {
                V hinge = item.left ? a : b, arm = sub(item.left ? b : a, hinge), sweep[17];
                double angle =
                    clamp(number(c.props, "swingAngle", 90), 0, 180) * PI / 180 * (item.left ? 1 : -1) * sign;
                for (int j = 0; j < COUNT(sweep); j++)
                    sweep[j] = add(hinge, rotate(arm, j * angle / (COUNT(sweep) - 1)));
                segment(d, hinge, sweep[COUNT(sweep) - 1], ink, 2);
                path(d, sweep, COUNT(sweep), false, RGB(129, 124, 119), NONE, 1);
            }
            if (drawers0 && SAME(item.kind, "drawer")) {
                V reach = mul(perp(unit(sub(b, a))), sign * fmax(1, c.depth - 4) * .75);
                V drawer[] = {a, b, add(b, reach), add(a, reach)};
                path(d, drawer, 4, true, ink, NONE, 1);
            }
        }
        free(faces);
    }
    if (object_visible(plan(), o, "cabinet-labels", false) && (d->samples || tool_zoom() * c.width > 22)) {
        owner_layer(d, o, "cabinet-labels");
        char label[128];
        cabinet_label(plan(), o, label);
        double angle = remainder(num(o, "rotation"), PI);
        V at0 = cabinet_xy(c, 0, n ? -c.depth * .35 : 0);
        rotated_caption(d, at0, label, (int)clamp(3 * tool_zoom(), 9, 22), ink, angle);
    }
}
static void kitchen_plan(Draw *d) {
    Kitchen k = counter_runs(plan(), floor_data());
    COLORREF edge = RGB(105, 95, 81);
    for (int i = 0; i < k.nf; i++) {
        Filler f = k.fill[i];
        if (!object_visible(plan(), f.owner, "cabinets", false))
            continue;
        owner(d, d->selecting ? NULL : f.owner);
        path(d, f.pts, 4, true, edge, RGB(214, 205, 191), 1);
    }
    for (int i = 0; i < k.n; i++) {
        Counter *t = k.tops + i;
        Json *o = t->owner;
        if (!object_visible(plan(), o, "cabinets", false))
            continue;
        bool automatic = cabinet_type(o) != NULL;
        owner(d, automatic ? NULL : o);
        V *q = points(t->outline);
        int n = count(t->outline);
        path(d, q, n, true, edge, !d->dc && !automatic ? RGB(250, 246, 238) : NONE, 1);
        for (int j = 0; t->waterfall && j < n; j++)
            if (t->waterfall[j])
                segment(d, q[j], q[(j + 1) % n], edge, 3);
        if (!automatic && *text(o, "label")) {
            Bounds box = {0};
            for (int j = 0; j < n; j++)
                include(&box, q[j]);
            caption(d, mul(add(box.lo, box.hi), .5), text(o, "label"), 12, edge);
        }
        free(q);
    }
    Json *custom = get(plan(), "countertops");
    EACH (custom, i) {
        Json *o = at(custom, i);
        if (!here(o) || !flag(o, "hole") || !object_visible(plan(), o, "cabinets", false))
            continue;
        owner(d, o);
        Json *pts = get(o, "pts");
        V *q = points(pts);
        path(d, q, count(pts), true, edge, RGB(255, 255, 255), 1);
        free(q);
    }
    for (int i = 0; i < k.ns; i++) {
        Splash sp = k.splash[i];
        if (!object_visible(plan(), sp.owner, "cabinets", false))
            continue;
        owner(d, cabinet_type(sp.owner) ? NULL : sp.owner);
        V shift = mul(sp.n, -sp.thickness), pts[] = {sp.a, sp.b, add(sp.b, shift), add(sp.a, shift)};
        path(d, pts, 4, true, edge, RGB(214, 208, 196), 1);
    }
    free_kitchen(&k);
}
static void molding_paths(Draw *d, bool include_locked) {
    Json *p = plan(), *lines = get(p, "moldingPolylines");
    EACH (lines, i) {
        Json *o = at(lines, i), *q = get(o, "pts"), *skip = get(o, "skip");
        if (!here(o) || !object_visible(p, o, "moldings", false))
            continue;
        int n = count(q);
        double depth = molding_depth(o);
        bool *hidden = count(skip) ? edge_flags(skip, n) : NULL;
        if ((flag(o, "closed") && polygon_signed_area(q) < 0) != flag(o, "flip"))
            depth = -depth;
        // A locked profile blocks replacement of the room behind it.
        if (include_locked)
            d->owner = o;
        else
            owner(d, o);
        for (int j = 0; j < n - (flag(o, "closed") ? 0 : 1); j++) {
            V a = xy(at(q, j)), b = xy(at(q, (j + 1) % n));
            if (hidden && hidden[j]) {
                if (d->selected)
                    dashed(d, a, b, BLUE);
                continue;
            }
            V off = mul(perp(unit(sub(b, a))), depth);
            V band[] = {a, b, add(b, off), add(a, off)};
            path(d, band, 4, true, NONE, blend_color(palette.background, RGB(176, 138, 88), .28), 1);
            segment(d, a, b, RGB(107, 79, 46), 2);
        }
        free(hidden);
    }
}
Json *pick_molding(V pos) {
    Draw d = {.test = pos};
    molding_paths(&d, true);
    return d.hit;
}
static void molding_plan(Draw *d) {
    Json *p = plan(), *trim = get(p, "cornerTrims");
    molding_paths(d, false);
    EACH (trim, i) {
        Json *o = at(trim, i);
        V q[6];
        if (!here(o) || !object_visible(p, o, "corner-trim", false) || !corner_outline(p, o, &app.faces, q))
            continue;
        owner(d, o);
        path(d, q, 6, true, INK, is(o, "kind", "quoin") ? RGB(195, 189, 173) : RGB(248, 246, 238), 1);
    }
}
static void draw_walk(Draw *d, Json *walk, bool draft);
static void camera_marker(Draw *d, Json *c, bool live) {
    Json *s = get(c, "section");
    COLORREF ink = live ? BLUE : RGB(48, 86, 126);
    V a = s ? pt(s, "a") : camera_xz(c, "position"), b = s ? pt(s, "b") : camera_xz(c, "target");
    V u = unit(sub(b, a)), n = perp(u);
    double scale = camera_scale();
    if (s) {
        n = mul(n, num(s, "look") == -1 ? -1 : 1);
        if (is(c, "view", "wall-elevation")) {
            V mid = mul(add(a, b), .5);
            if (d->selected)
                dashed(d, a, b, ink);
            a = b = mid;
        } else
            dashed(d, a, b, ink);
        for (int i = 0; i < (dist(a, b) < .01 ? 1 : 2); i++) {
            V q = i ? b : a, r = add(q, mul(n, scale * 17)),
              tri[] = {r, add(q, mul(u, scale * 6)), sub(q, mul(u, scale * 6))};
            path(d, tri, 3, true, ink, ink, 1);
            if (*text(c, "label")) {
                V ring[24], center = sub(q, mul(n, 10 * scale));
                for (int k = 0; k < 24; k++)
                    ring[k] = add(center, rotate(v(10 * scale, 0), k * PI / 12));
                path(d, ring, 24, true, ink, RGB(255, 255, 255), 1);
                caption(d, center, text(c, "label"), px(clamp(11 * scale * tool_zoom(), 7, 25)), ink);
            }
        }
        if (!flag(c, "noLabel") && *text(c, "name")) {
            V center = mul(add(a, b), .5);
            double offset = is(c, "view", "wall-elevation") ? 27 : 10;
            styled_caption(d, sub(center, mul(n, offset * scale)), text(c, "name"),
                           px(clamp(6 * scale * tool_zoom(), 9, 24)), ink, 0, false, false, true);
        }
        if (d->selected && num(s, "backClip") > 0) {
            V z = mul(n, num(s, "backClip"));
            dashed(d, add(pt(s, "a"), z), add(pt(s, "b"), z), ink);
            dashed(d, pt(s, "a"), add(pt(s, "a"), z), ink);
            dashed(d, pt(s, "b"), add(pt(s, "b"), z), ink);
        }
    } else {
        double focal = clamp(number(c, "fov", 55), 5, 140) * PI / 360;
        double reach = fmin(dist(a, b), scale * 45);
        V fan[3] = {add(a, mul(rotate(u, focal), reach)), a, add(a, mul(rotate(u, -focal), reach))};
        path(d, fan, 3, false, ink, NONE, 1);
        V q[4];
        footprint(a, atan2(u.y, u.x), 14 * scale, 10 * scale, q);
        path(d, q, 4, true, ink, ink, 1);
        dashed(d, a, b, ink);
        if (!flag(c, "noLabel"))
            caption(d, add(a, v(0, -16 * scale)), text(c, "name"), 12, ink);
    }
    if (d->selected && !live && !s && !app.printing) {
        char height[64], label[128];
        plan_length(height, num(c, "eyeHeight"), plan());
        snprintf(label, sizeof label, "Eye %s   FOV %.0f\xC2\xB0", height, number(c, "fov", 55));
        styled_caption(d, add(b, v(0, 17 / fmax(.02, tool_zoom()))), label, 11, BLUE, 0, true, false, true);
    }
}
static void camera_plan(Draw *d) {
    Json *cams = get(plan(), "cameras"), *walks = get(plan(), "walkPaths");
    EACH (cams, i) {
        Json *c = at(cams, i);
        if (!camera_on_floor(c) ||
            (!get(c, "section") && (!is(c, "view", "camera") || app.printing || is(c, "kind", "orthographic"))))
            continue;
        if (!object_visible(plan(), c, get(c, "section") ? "section-markers" : "cameras", false))
            continue;
        owner(d, c);
        camera_marker(d, c, false);
    }
    EACH (walks, i) {
        Json *w = at(walks, i);
        if (!here(w) || !object_visible(plan(), w, "walk-paths", false))
            continue;
        owner(d, w);
        draw_walk(d, w, false);
    }
    owner(d, NULL);
    if (d->fitting)
        return;
    if (d->dc && !app.printing) {
        Json *frame = walk_panel_camera();
        if (frame && here(frame))
            camera_marker(d, frame, true);
    }
    if (app.tiled && d->dc && !app.printing && app.lens) {
        int old = app.view;
        if (old == PLAN_VIEW)
            app.view = app.tiled_view;
        if (walker_view()) {
            COLORREF ink = RGB(224, 85, 47);
            V u = rotate(v(0, -1 / tool_zoom()), -app.yaw), n = perp(u), q = app.target;
            V tips[] = {add(q, mul(u, 10)), add(q, mul(sub(n, u), 6)), sub(q, mul(add(u, n), 6))};
            V sector[26] = {q};
            for (int i = -12; i <= 12; i++)
                sector[i + 13] = add(q, mul(rotate(u, i / 24.), 60));
            path(d, sector, COUNT(sector), true, NONE, blend_color(palette.background, ink, .18), 1);
            path(d, tips, COUNT(tips), true, ink, ink, 1);
        } else if (option(camera_defaults(plan()), "alwaysShowActive", true)) {
            Json *cam = node(OBJECT);
            capture_camera(cam);
            if (is(cam, "view", "camera") || get(cam, "section"))
                camera_marker(d, cam, true);
            drop(cam);
        }
        app.view = old;
    }
}
static void solar_plan(Draw *d, bool shadows) {
    Json *angles = get(plan(), "sunAngles"), *s = settings(plan());
    EACH (angles, i) {
        Json *o = at(angles, i);
        if (!here(o) || (!shadows && !object_visible(plan(), o, "sun-angles", false)))
            continue;
        if (shadows) {
            Json *loops = get(get(plan(), "sunShadows"), id(o));
            if (!count(loops) || !object_visible(plan(), loops, "sun-angles", false))
                continue;
            owner(d, loops);
            if (d->sample)
                setbool(d->sample, "hatch", true);
            COLORREF shade = rgb(color(text(o, "fillColor"), 0x6b7686));
            COLORREF fill =
                RGB(224 + GetRValue(shade) / 9, 224 + GetGValue(shade) / 9, 224 + GetBValue(shade) / 9);
            EACH (loops, j) {
                Json *loop = at(loops, j);
                int n = count(loop);
                if (n < 3 || n > 65536)
                    continue;
                V *q = points(loop);
                path(d, q, n, true, shade, fill, 1);
                if (d->writer)
                    dxf_pattern(d->writer, q, n, shade, -PI * .25, 8 / tool_zoom(), false);
                else if (d->dc && !d->measuring && !d->selected) {
                    POINT *poly = resize(NULL, (size_t)n * sizeof(POINT));
                    for (int k = 0; k < n; k++)
                        poly[k] = pixel(q[k]);
                    HBRUSH br = CreateHatchBrush(HS_BDIAGONAL, app.monochrome ? RGB(150, 150, 150) : shade);
                    HGDIOBJ old = SelectObject(d->dc, br), pen = SelectObject(d->dc, GetStockObject(NULL_PEN));
                    int mode = SetBkMode(d->dc, TRANSPARENT);
                    Polygon(d->dc, poly, n);
                    SetBkMode(d->dc, mode);
                    SelectObject(d->dc, pen);
                    SelectObject(d->dc, old);
                    DeleteObject(br);
                    free(poly);
                }
                free(q);
            }
            continue;
        }
        owner(d, o);
        V angle = solar_at(s, o), a = pt(o, "at");
        double rad = (num(s, "northAngle") + angle.x) * PI / 180, len = num(o, "length"),
               zoom = fmax(.01, tool_zoom());
        double size = fmax(4, fmin(len * .22, 14 / zoom)), radius = size * .38;
        V u = v(sin(rad), -cos(rad)), head = add(a, mul(u, len)), foot = sub(head, mul(u, size));
        V center = add(head, mul(u, radius * 2.4)), side = mul(perp(u), size * .45);
        COLORREF ink = rgb(color(text(o, "lineColor"), 0xc77d0a));
        if (angle.y <= 0)
            dashed(d, a, foot, ink);
        else
            segment(d, a, foot, ink, 2);
        V tip[] = {head, add(foot, side), sub(foot, side)};
        path(d, tip, 3, true, ink, ink, 1);
        disk_plan(d, a, size * .12, ink, ink, 1);
        disk_plan(d, center, radius, ink, angle.y > 0 ? RGB(245, 197, 66) : RGB(255, 255, 255), 1);
        for (int k = 0; k < 8; k++) {
            V dir = rotate(v(radius, 0), k * PI / 4);
            segment(d, add(center, mul(dir, 1.35)), add(center, mul(dir, 1.9)), ink, 1);
        }
        if (flag(o, "showDate")) {
            char label[96];
            int t = (int)num(o, "minutes"), h = t / 60;
            bool metric = units(plan()) >= MM;
            snprintf(label, sizeof label, "%s  %d:%02d%s", text(o, "date"), metric ? h : (h + 11) % 12 + 1,
                     t % 60,
                     metric   ? ""
                     : h < 12 ? " AM"
                              : " PM");
            int font = px(clamp(8 * sqrt(zoom), 9, 96));
            V at0 = add(center, mul(u, radius * 2.4));
            if (fabs(u.x) > .35)
                at0.x += copysign(strlen(label) * font * .27 / zoom, u.x);
            if (fabs(u.y) > .35)
                at0.y += copysign(font * .65 / zoom, u.y);
            caption(d, at0, label, font, ink);
        }
    }
    owner(d, NULL);
}

static const char *window_abbr(Json *o) {
    static const char *const types[][2] = {{"win-fixed", "FX"},    {"shaped", "FX"},      {"single-hung", "SH"},
                                           {"double-hung", "DH"},  {"casement", "CS"},    {"awning", "AW"},
                                           {"hopper", "HP"},       {"win-sliding", "SL"}, {"bay", "BAY"},
                                           {"box", "BOX"},         {"bow", "BOW"},        {"garden", "GDN"},
                                           {"pass-through", "PT"}, {"niche", "NICHE"}};
    if (!is(o, "kind", "window"))
        return "";
    Json *def = definition(app.lib, o);
    Json *parts = property(o, "mulled.components");
    if (count(parts) > 1) {
        def = definition(app.lib, at(parts, 0));
        EACH (parts, i)
            if (!is(definition(app.lib, at(parts, i)), "family", text(def, "family")))
                return "";
    }
    for (int i = 0; i < COUNT(types); i++)
        if (is(def, "family", types[i][0]))
            return types[i][1];
    return "";
}
static void opening_code(Draw *d, Json *o, V pos, V axis, double size) {
    char buf[160], code[80];
    opening_size(plan(), o, code);
    const char *abbr = window_abbr(o);
    snprintf(buf, sizeof buf, "%s%s%s", code, *abbr ? " " : "", abbr);
    double a = atan2(axis.y, axis.x);
    if (a >= PI * .5 - 1e-6)
        a -= PI;
    else if (a < -PI * .5 - 1e-6)
        a += PI;
    const char *code0 = *text(o, "labelText") ? text(o, "labelText") : buf;
    note_obstacle(d, (FrameLabelBox){pos, axis, paper_text_width(code0, false, false) * size * .53 + 1.5,
                                     size * .67 + 1.5, false});
    styled_caption(d, pos, code0, px(clamp(size * tool_zoom(), 3, 512)), INK, a, false, false, true);
}
static void opening_callout(Draw *d, Json *o, V pos, Json *marks) {
    const char *s = text(marks, id(o));
    if (!*s)
        return;
    V q[32];
    int n = is(o, "kind", "window") ? 6 : 32;
    double r = fmax(6.5, 2.4 + strlen(s) * 2.1);
    note_obstacle(d, (FrameLabelBox){pos, v(1, 0), r + 1, r + 1, false});
    for (int j = 0; j < n; j++)
        q[j] = add(pos, mul(v(cos(2 * PI * j / n), sin(2 * PI * j / n)), r));
    path(d, q, n, true, INK, RGB(255, 255, 255), 1);
    styled_caption(d, pos, s, px(clamp(4.6 * tool_zoom(), 3, 512)), INK, 0, true, false, false);
}
static void opening_labels(Draw *d, Json *p, Json *ops) {
    d->spans[2] = d->n_obstacles;
    d->openings = true;
    Json *marks = NULL;
    EACH (ops, i) {
        Json *o = at(ops, i), *w = host(p, o), *spec = definition(app.lib, o);
        if (!w || !here(w))
            continue;
        bool window = is(o, "kind", "window");
        const char *layer = opening_label_layer(o);
        if (!object_visible(p, o, layer, false))
            continue;
        Json *cfg = get(get(settings(p), "scheduleLabels"), window ? "window" : "door");
        bool label = !is(cfg, "format", "callout"), callout = !is(cfg, "format", "label");
        bool projects = is(spec, "family", "bay") || is(spec, "family", "bow") || is(spec, "family", "box");
        Json *r = projects || is(spec, "family", "garden") ? opening_details(o) : NULL;
        if (projects && is(r, "bayLabel", "none")) {
            drop(r);
            continue;
        }
        if (callout && !marks) {
            if (!app.doc.schedule_cache)
                app.doc.schedule_cache = node(OBJECT);
            Json *cache = app.doc.schedule_cache;
            bool sum = option(get(app.prefs, "doorWindowLibrary"), "sumSimilar",
                              option(app.prefs, "doorWindowLibrary.sumSimilar", true));
            marks = get(cache, "marks");
            if (!marks || flag(cache, "sum") != sum) {
                marks = put(cache, "marks", opening_marks(p));
                setbool(cache, "sum", sum);
            }
        }
        owner_layer(d, o, layer);
        V c = along(w, num(o, "offset")), axis = unit(vec(w)), normal = perp(axis);
        int away = flag(o, "swingRight") ? 1 : -1;
        int exterior = opening_side(app.lib, p, &app.faces, w, o, NULL, NULL);
        int side = window || is(o, "kind", "opening") || is(spec, "family", "garage") ? -exterior : away;
        double half = num(w, "thickness") * .5;
        Json *parts = projects ? bay_components(o) : NULL;
        if (count(parts)) {
            V n = mul(normal, exterior);
            EACH (parts, j) {
                Json *part = at(parts, j);
                V a = pt(part, "a"), b = pt(part, "b"), mid = mul(add(a, b), .5), u = unit(sub(b, a));
                V dir = add(mul(axis, u.x), mul(n, u.y)), out = mul(perp(dir), exterior);
                V center = add(c, add(mul(axis, mid.x), mul(n, half + mid.y)));
                if (label)
                    opening_code(d, part, add(center, mul(out, 9)), dir, 5);
                if (callout)
                    opening_callout(d, part, add(center, mul(out, label ? 21 : 9)), marks);
            }
        } else {
            if (label)
                opening_code(d, o, add(c, mul(normal, side * (half + 8))), axis, 5.5);
            double extra = projects || is(spec, "family", "garden") ? num(r, "bayDepth") + 4 : 0;
            double off = window ? exterior * (half + 12 + extra) : side * (half + (label ? 23 : 10));
            if (callout)
                opening_callout(d, o, add(c, mul(normal, off)), marks);
        }
        drop(parts);
        drop(r);
    }
    d->openings = false;
    d->spans[3] = d->n_obstacles;
}
static void plan_tables(Draw *d, Json *p) {
    Json *a = get(p, "planSchedules");
    EACH (a, i) {
        Json *o = at(a, i);
        if (!here(o) || !object_visible(p, o, "schedules", false))
            continue;
        owner(d, o);
        Json *t = schedule_content(p, o);
        V pos = pt(o, "at"), end = add(pos, schedule_dimensions(t, o, false));
        V q[] = {pos, v(end.x, pos.y), end, v(pos.x, end.y)};
        path(d, q, 4, true, INK, RGB(255, 255, 255), 1);
        if (d->writer)
            schedule_dxf(d->writer, t, o, INK);
        else if (d->dc && !d->measuring) {
            POINT a0 = pixel(pos), b = pixel(end);
            schedule_draw(d->dc, (RECT){a0.x, a0.y, b.x, b.y}, t, o,
                          d->selected      ? BLUE
                          : app.monochrome ? RGB(0, 0, 0)
                                           : INK,
                          false);
        }
    }
}

static void layer_pattern(Draw *d, V q[4], V dir, double spacing) {
    if (d->measuring) {
        if (d->sample) {
            setbool(d->sample, "hatch", true);
            sample_stroke(d, rgb(0xada99f), NONE, 1);
        }
        return;
    }
    if (d->writer) {
        dxf_pattern(d->writer, q, 4, rgb(0xada99f), atan2(dir.y, dir.x), spacing, false);
        return;
    }
    V axis = perp(dir);
    double lo = INFINITY, hi = -INFINITY;
    for (int k = 0; k < 4; k++) {
        lo = fmin(lo, dot(q[k], axis));
        hi = fmax(hi, dot(q[k], axis));
    }
    if (!app.printing && app.width > 0 && app.height > 0) {
        V mid = world(v(app.width * .5, app.height * .5));
        double extent = (fabs(axis.x) * app.width + fabs(axis.y) * app.height) * .5 / fmax(.0001, app.zoom);
        lo = fmax(lo, dot(mid, axis) - extent - 1);
        hi = fmin(hi, dot(mid, axis) + extent + 1);
    }
    spacing = fmax(spacing, fmax(3 / fmax(.0001, tool_zoom()), (hi - lo) / 4096));
    double t = ceil(lo / spacing) * spacing;
    HPEN pen = CreatePen(PS_SOLID, 1, display_color(d, rgb(0xada99f)));
    HGDIOBJ old = SelectObject(d->dc, pen);
    for (int k = 0; k <= 4096 && t < hi; k++, t += spacing) {
        Range1 intervals[2];
        int n = line_intervals(q, 4, dir, axis, t, intervals, 2);
        V c = mul(axis, t);
        for (int i = 0; i < n; i++) {
            POINT line[2] = {pixel(add(c, mul(dir, intervals[i].lo))),
                             pixel(add(c, mul(dir, intervals[i].hi)))};
            Polyline(d->dc, line, 2);
        }
    }
    SelectObject(d->dc, old);
    DeleteObject(pen);
}
static void draw_layer_strip(void *context, V q[4], Json *layer, bool line) {
    Draw *d = context;
    if (!layer) {
        if (line)
            dashed(d, q[0], q[1], rgb(0x786d59));
        return;
    }
    const char *material0 = text(layer, "material");
    if (is(app.prefs, "wallFill", "solid") && (d->writer || d->measuring))
        path(d, q, 4, true, NONE, rgb(plan_color(app.lib, plan(), material0, 0xe2dfd6)), 1);
    else if (is(app.prefs, "wallFill", "solid")) {
        POINT polygon[4];
        for (int k = 0; k < 4; k++)
            polygon[k] = pixel(q[k]);
        HBRUSH brush =
            CreateSolidBrush(display_color(d, rgb(plan_color(app.lib, plan(), material0, 0xe2dfd6))));
        HGDIOBJ old = SelectObject(d->dc, brush), pen = SelectObject(d->dc, GetStockObject(NULL_PEN));
        Polygon(d->dc, polygon, 4);
        SelectObject(d->dc, old);
        SelectObject(d->dc, pen);
        DeleteObject(brush);
    }
    if (!is(layer, "role", "air")) {
        double hatch = wall_layer_hatch(material0);
        if (hatch) {
            V u = unit(vec(d->owner));
            layer_pattern(d, q, rotate(u, hatch < 0 ? PI * .25 : -PI * .25), fabs(hatch));
            if (hatch == 3)
                layer_pattern(d, q, rotate(u, PI * .25), 3);
        }
    }
    if (line)
        segment(d, q[0], q[1], rgb(0x63605a), 1);
}

static void frame_edge_plan(void *context, V a, V b) {
    segment(context, a, b, rgb(0x3b3a36), 1);
}
static void region_linework(Draw *d, Json *w, Json *r, COLORREF ink) {
    V corners[4];
    outline(get(plan(), "walls"), w, corners);
    Range1 *spans = NULL;
    int n = region_spans(plan(), w, r, corners, &spans);
    V shift = mul(perp(unit(vec(w))),
                  (is(r, "side", "right") ? -1 : 1) * (num(w, "thickness") * .5 + 1 / tool_zoom()));
    for (int j = 0; j < n; j++)
        segment(d, add(along(w, spans[j].lo), shift), add(along(w, spans[j].hi), shift), ink, 3);
    free(spans);
}
static void reference_walls(Draw *d, Json *walls, WallIndex *index, Json *level, COLORREF ink) {
    if (!level)
        return;
    EACH (walls, i) {
        Json *w = at(walls, i);
        if (!is(w, "levelId", id(level)))
            continue;
        if (is(w, "kind", "divider")) {
            int dash = d->dash;
            d->dash = 1;
            segment(d, pt(w, "a"), pt(w, "b"), ink, 1);
            d->dash = dash;
        } else {
            V q[4];
            outline(nearby_walls(index, w), w, q);
            if (is(w, "kind", "railing") || is(w, "kind", "deck-railing")) {
                segment(d, q[0], q[1], ink, 1);
                segment(d, q[3], q[2], ink, 1);
            } else
                path(d, q, 4, true, ink, NONE, 1);
        }
    }
}
static void draw_all(Draw *d) {
    d->collect = d->dc && (visible(plan(), "framing-labels", false) || count(get(plan(), "roofPlanes")));
    d->note_budget = 4000000;
    d->hatch_budget = 4000000;
    if (d->dc && count(get(plan(), "wires")))
        d->switches = switch_labels(plan(), level_id());
    site_plan(d);
    solar_plan(d, true);
    Json *p = plan(), *walls = get(p, "walls"), *ops = get(p, "openings"), *objects = get(p, "objects");

    if (d->dc)
        for (int i = 0; i < app.faces.n; i++) {
            Room r = app.faces.room[i];
            if (!object_visible(p, r.tag, "rooms", false))
                continue;
            owner_layer(d, r.tag, "rooms");
            uint32_t shade = room_back(r.tag);
            if (app.tool == PAINT_TOOL && !app.printing) {
                const char *slot = is(get(app.prefs, "materials"), "roomSlot", "ceiling") ? "ceiling" : "floor";
                const char *selected_mat = surface_override(p, r.tag, slot);
                if (!*selected_mat)
                    selected_mat = surface_default(app.lib, p, r.tag, slot);
                shade = plan_color(app.lib, p, selected_mat, shade);
            }
            bool highlight = !app.printing && room_selected(i);
            path(d, r.p, r.n, true, highlight ? BLUE : RGB(240, 238, 233),
                 highlight ? blend_color(rgb(shade), BLUE, .13) : rgb(shade), highlight ? 2 : 1);
        }
    WallIndex *index = d->dc ? wall_index(walls) : NULL;
    // Reference geometry stays behind the active walls, above room fills and
    // outside the picking, measurement and print paths.
    if (d->dc && !app.printing && !d->fitting && (app.ghost || app.above) && visible(p, "walls-ghost", false)) {
        Json *ref = reference_floor(), *higher = app.above ? at(get(p, "levels"), app.level + 1) : NULL;
        Draw faded = {.dc = d->dc, .overlay = true};
        reference_walls(&faded, walls, index, ref, palette.reference);
        if (higher != ref)
            reference_walls(&faded, walls, index, higher,
                            blend_color(palette.background, palette.extension, .55));
    }
    foundation_plan(d);
    ceiling_guides(d);
    linework(d);
    ceiling_lines(d);
    EACH (walls, i) {
        Json *w = at(walls, i);
        if (d->collect && here(w) && length(vec(w)) > .01)
            note_obstacle(d, (FrameLabelBox){mul(add(pt(w, "a"), pt(w, "b")), .5), unit(vec(w)),
                                             length(vec(w)) * .5, num(w, "thickness") * .5, true});
        if (is(w, "kind", "deck-railing")) {
            if (here(w) && object_visible(p, w, "decks", false)) {
                owner(d, w);
                deck_plan(d, deck_railing(p, w, &app.faces));
            }
            continue;
        }
        bool footing = is(w, "kind", "slab-footing");
        bool show_frame = d->dc && here(w) && visible(p, "framing", false) && framed_wall(p, w);
        if (!here(w) || (!show_frame && !object_visible(p, w, footing ? "foundation" : "walls", false)))
            continue;
        owner_layer(d, w, footing ? "foundation" : "walls");
        if (dxf_centerlines(d->writer)) {
            segment(d, pt(w, "a"), pt(w, "b"), INK, 1);
            continue;
        }
        V q[4];
        Json *neighbors = index ? nearby_walls(index, w) : walls;
        if (footing) {
            outline(neighbors, w, q);
            bool basement = is(floor_data(), "kind", "basement");
            int previous = d->dash;
            if (!basement)
                d->dash = 1;
            path(d, q, 4, true, rgb(0x55524b), rgb(basement ? 0xe4e0d6 : 0xf0efec), 1);
            d->dash = previous;
            if (basement && d->dc)
                layer_pattern(d, q, rotate(unit(vec(w)), -PI * .25), 4);
        } else if (is(w, "kind", "railing")) {
            RailList list = {0};
            railing_runs(p, w, &list);
            plan_rails(d, &list, false);
        } else if (is(w, "kind", "divider"))
            segment(d, pt(w, "a"), pt(w, "b"), RGB(104, 148, 182), 1);
        else {
            if (d->dc)
                outline(neighbors, w, q);
            else
                footprint(mul(add(pt(w, "a"), pt(w, "b")), .5), atan2(vec(w).y, vec(w).x), length(vec(w)),
                          num(w, "thickness"), q);
            if (show_frame) {
                path(d, q, 4, true, NONE, rgb(0xf4f2f0), 1);
                framing_edges(p, neighbors, w, q, frame_edge_plan, d);
                if (flag(w, "bearing")) {
                    int dash = d->dash;
                    d->dash = 3;
                    segment(d, pt(w, "a"), pt(w, "b"), rgb(0x6e4320), 1);
                    d->dash = dash;
                }
                continue;
            }
            bool solid = is(app.prefs, "wallFill", "solid");
            path(d, q, 4, true, INK, solid ? RGB(120, 118, 113) : RGB(255, 255, 255), 1);
            if (d->dc && visible(p, "framing", false) && flag(w, "bearing"))
                dashed(d, pt(w, "a"), pt(w, "b"), rgb(0x6e4320));
            if (d->dc && !d->selected && visible(p, "wall-layers", false)) {
                // Pattern geometry belongs to Wall Layers even when the wall has a custom layer.
                owner_layer(d, NULL, "wall-layers");
                d->owner = w;
                double spacing = 1.4 / fmax(.001, tool_zoom());
                bool upper = num(w, "thickness") >= spacing * 2;
                if (upper)
                    wall_strips(p, neighbors, w, WALL_UPPER, spacing, draw_layer_strip, d);
                if (get(w, "pony"))
                    wall_strips(p, neighbors, w, WALL_LOWER, spacing, draw_layer_strip, d);
                owner_layer(d, w, "walls");
                if (solid && upper)
                    path(d, q, 4, true, INK, NONE, 1);
            }
            if (d->dc && *text(w, "hatch") && visible(p, "wall-hatching", false)) {
                int pattern = is(w, "hatch", "cross")   ? HS_DIAGCROSS
                              : is(w, "hatch", "dense") ? HS_CROSS
                                                        : HS_BDIAGONAL;
                owner_layer(d, NULL, "wall-hatching");
                hatch_polygon(d, q, 4, pattern, INK);
                owner_layer(d, w, "walls");
            }
        }
    }
    Json *regions = get(p, "wallRegions");
    EACH (regions, i) {
        Json *r = at(regions, i), *w = host(p, r);
        if (!w || !here(w) || !object_visible(p, r, "wall-regions", false))
            continue;
        owner(d, r);
        const char *finish0 = surface_override(p, r, "face");
        region_linework(d, w, r,
                        rgb(plan_color(app.lib, p, *finish0 ? finish0 : "stone-ledgestone", 0xad9980)));
    }
    opening_symbols(d, p, ops);
    header_lines(d, ops);
    EACH (objects, i) {
        Json *o = at(objects, i);
        if (!here(o))
            continue;
        const char *layer = text(definition(app.lib, o), "layer");
        if (!object_visible(p, o, *layer ? layer : "objects", false))
            continue;
        owner(d, o);
        if (cabinet_type(o))
            cabinet_plan(d, o);
        else
            symbol(d, NULL, o);
    }
    EACH (objects, i) {
        Json *o = at(objects, i), *props = get(o, "props");
        if (!here(o) || !flag(props, "label") || !object_visible(p, o, "plant-labels", false))
            continue;
        Json *sp = get(definition(app.lib, o), "plant");
        if (!sp)
            continue;
        owner_layer(d, o, "plant-labels");
        int height = (int)clamp(round(6 * tool_zoom()), 9, 1024);
        V here0 = add(xy(o), v(0, fmax(num(o, "width"), num(o, "depth")) * .5 +
                                      (9 + height * .5) / fmax(.02, tool_zoom())));
        styled_caption(d, here0, *text(props, "labelText") ? text(props, "labelText") : text(sp, "name"),
                       height, rgb(0x2f5a28), 0, false, false, true);
    }
    kitchen_plan(d);
    molding_plan(d);
    EACH (objects, i) {
        Json *o = at(objects, i);
        if (!get(get(definition(app.lib, o), "fx"), "chimney") || !object_visible(p, o, "fireplaces", false))
            continue;
        Chimney c;
        if (!chimney_info(p, o, &c))
            continue;
        double h = num(floor_data(), "elevation");
        if ((here(o) && c.exterior) || (!here(o) && c.base < h - .5 && c.top > h + .5)) {
            owner(d, here(o) ? o : NULL);
            path(d, c.q, c.n, true, INK, RGB(213, 204, 195), 1);
            if (!c.pipe)
                for (int k = 0; k < 2; k++)
                    segment(d, c.q[k], c.q[k + 2], INK, 1);
        }
    }
    opening_labels(d, p, ops);
    for (int i = 0; i < app.faces.n; i++) {
        Room r = app.faces.room[i];
        if (!object_visible(p, r.tag, "rooms", false) && !object_visible(p, r.tag, "room-labels", false) &&
            !object_visible(p, r.tag, "room-dims", false))
            continue;
        if (!d->dc && !d->selecting && r.tag && object_visible(p, r.tag, "rooms", false) &&
            inside(d->test, r.p, r.n)) {
            owner_layer(d, r.tag, "rooms");
            hit_score(d, 1e6);
        }
        room_caption(d, &r);
    }
    living_caption(d);
    if (d->has_roof && d->dc) {
        Json *planes = get(p, "roofPlanes");
        EACH (planes, i) {
            Json *r = at(planes, i), *o = roof_owner(r);
            if (!here(r) || !object_visible(p, o, "roof", false))
                continue;
            owner_layer(d, o, "roof");
            Json *pts = get(r, "outline");
            V *q = points(pts);
            pitch_arrow(d, r, q, count(pts), RGB(77, 91, 120), flag(settings(plan()), "roofPitchDegrees"));
            free(q);
        }
    }
    free_wall_index(index);
    framing_plan(d);
    d->collect = false;
    free(d->obstacles);
    d->obstacles = NULL;
    d->obstacle_cap = d->n_obstacles = 0;
    d->has_roof = false;
    memset(d->spans, 0, sizeof d->spans);
    plan_tables(d, p);
    camera_plan(d);
    solar_plan(d, false);
    drop(d->switches);
    d->switches = NULL;
    owner(d, NULL);
}
PlanWindow begin_plan_output(int level, Json *options, V center, double zoom, int width, int height) {
    Json *active = get(plan(), "activeLayerSet"), *layer = get(options, "layerSetId");
    PlanWindow state = {app.faces,
                        palette,
                        app.center,
                        app.zoom,
                        app.level,
                        app.width,
                        app.height,
                        app.printing,
                        app.ghost,
                        app.above,
                        app.monochrome,
                        active,
                        active ? active->value : NULL};
    if (active && active->kind == STRING && layer && layer->kind == STRING &&
        find_id(get(plan(), "layerSets"), str(layer)))
        active->value = layer->value;
    app.level = level;
    app.center = center;
    app.zoom = zoom;
    app.width = width;
    app.height = height;
    app.printing = true;
    app.ghost = app.above = false;
    app.monochrome = flag(options, "mono");
    palette = drawing_colors(NULL);
    app.faces = detect(plan(), level_id());
    return state;
}
void end_plan_output(PlanWindow state) {
    free_faces(&app.faces);
    app.faces = state.faces;
    palette = state.colors;
    app.level = state.level;
    app.center = state.center;
    app.zoom = state.zoom;
    app.width = state.width;
    app.height = state.height;
    app.printing = state.printing;
    app.ghost = state.ghost;
    app.above = state.above;
    app.monochrome = state.monochrome;
    if (state.active)
        state.active->value = state.value;
}
bool dxf_floor_plan(DxfWriter *writer, int index, Json *options) {
    HDC dc = CreateCompatibleDC(NULL);
    if (!dc)
        return false;
    PlanWindow state =
        begin_plan_output(index, options, v(0, 0), clamp(number(options, "zoom", 2), .01, 256), 0, 0);
    Draw d = {.dc = dc, .writer = writer};
    draw_all(&d);
    end_plan_output(state);
    DeleteDC(dc);
    return dxf_ready(writer);
}
Json *plan_layer_styles(Json *room_uses) {
    Json *p = plan(), *result = node(OBJECT), *sets = get(p, "layerSets"),
         *active = find_id(sets, text(p, "activeLayerSet"));
    Json *old = visibility(p, false), *levels = get(p, "levels");
    if (!active || !old || !count(levels))
        return result;
    HDC dc = CreateCompatibleDC(NULL);
    if (!dc)
        return result;
    /* Substitute an all-visible list only during this synchronous pass.
       Restore the original object, including all hidden user layers. */
    Json *temp = node(OBJECT), *all = put(temp, "overrides", node(OBJECT)), *users = get(p, "userLayers");
    setbool(all, "framing", true);
    setbool(all, "framing-labels", true);
    setbool(all, "opening-headers", true);
    EACH (users, i) {
        char key[512];
        snprintf(key, sizeof key, "user:%s", id(at(users, i)));
        setbool(all, key, true);
    }
    int slot = -1;
    EACH (active, i)
        if (at(active, i) == old)
            slot = i;
    if (slot >= 0) {
        active->child[slot] = all;
        EACH (levels, i) {
            PlanWindow saved = begin_plan_output(i, NULL, v(0, 0), 1, 0, 0);
            if (room_uses)
                put(room_uses, level_id(), floor_room_layers());
            Draw d = {.selecting = true, .measuring = true, .dc = dc, .samples = result};
            draw_all(&d);
            end_plan_output(saved);
        }
        active->child[slot] = old;
    }
    drop(temp);
    DeleteDC(dc);
    EACH (result, i) {
        unset(at(result, i), "weights");
        unset(at(result, i), "textSizes");
    }
    return result;
}
Bounds measure_output(void) {
    HDC dc = CreateCompatibleDC(NULL);
    Draw d = {.selecting = true, .measuring = true, .dc = dc};
    draw_all(&d);
    if (dc)
        DeleteDC(dc);
    return d.extent;
}
Bounds measure_plan(void) {
    Draw d = {.selecting = true, .measuring = true};
    draw_all(&d);
    return d.extent;
}
Json *pick_plan(V pos, bool walls_only, bool foreground) {
    Draw d = {0};
    d.test = pos;
    draw_all(&d);
    for (int i = 0; i < d.hits; i++) {
        if (foreground && d.scores[i] >= 1e5)
            break;
        if (!walls_only || SAME(entity_group(plan(), d.candidates[i]), "walls"))
            return d.candidates[i];
    }
    return NULL;
}
Json *cad_target(V p) {
    Draw d = {.test = p};
    Json *items = get(plan(), "cadShapes");
    Json *boundaries = get(app.tool_options, "boundaries");
    EACH (items, i) {
        Json *o = at(items, i);
        if (!here(o) || is(app.tool_options, "first", id(o)) || find_id(boundaries, id(o)))
            continue;
        const char *layer = *text(o, "layer")         ? text(o, "layer")
                            : get(o, "dxfLayer")      ? "cad-import"
                            : flag(o, "construction") ? "cad-construction"
                                                      : "cad";
        if (!object_visible(plan(), o, layer, false))
            continue;
        owner(&d, o);
        if (d.owner)
            shape(&d, o);
    }
    return d.hit;
}
Json *pick(V pos) {
    return pick_plan(pos, false, false);
}
Json *pick_next(V pos, Json *previous) {
    Draw d = {.test = pos};
    draw_all(&d);
    for (int i = 0; i < d.hits; i++)
        if (d.candidates[i] == previous)
            return d.candidates[(i + 1) % d.hits];
    return d.hit;
}
void select_region(V a, V b) {
    marquee_select(a, b, 0);
}
void marquee_select(V a, V b, int mode) {
    const char *pref = text(app.prefs, "marquee");
    Draw d = {.selecting = true, .crossing = SAME(pref, "intersected"), .centers = SAME(pref, "center")};
    include(&d.region, a);
    include(&d.region, b);
    draw_all(&d);
    /* Rooms are backgrounds. Only include a room when fully enclosed. */
    for (int i = 0; i < app.faces.n && !d.overflow; i++) {
        Room *r = &app.faces.room[i];
        if (!object_visible(plan(), r->tag, "rooms", false) || item_locked(r->tag) ||
            layer_locked(object_layer(plan(), r->tag, "rooms")))
            continue;
        Bounds box = {0};
        for (int k = 0; k < r->n; k++)
            include(&box, r->p[k]);
        if (marquee_match(d.region, box, "contained")) {
            MarqueeEntry *e = marquee_entry(&d, room_reference(i));
            if (e)
                e->touch = true;
        }
    }
    int added = 0, removed = 0;
    for (int i = 0; i < d.entry_count; i++) {
        MarqueeEntry *e = d.entries + i;
        if (!(e->touch || (!d.crossing && marquee_match(d.region, e->box, pref))))
            continue;
        if (mode && selected(e->object)) {
            if (mode == 2) {
                e->change = -1;
                removed++;
            }
        } else {
            e->change = 1;
            added++;
        }
    }
    if (d.overflow || (mode ? selection_count() : 0) - removed + added > COUNT(app.others) + 1) {
        notice(L"Select a smaller area, up to 4,096 objects.");
    } else {
        if (!mode)
            select_one(NULL);
        for (int pass = -1; pass <= 1; pass += 2)
            for (int i = 0; i < d.entry_count; i++)
                if (d.entries[i].change == pass)
                    toggle_selection(d.entries[i].object);
    }
    free(d.buckets);
    free(d.entries);
    update_ui();
    redraw();
}
Json *nearest_wall(V pos, double tolerance, Json *skip) {
    Json *walls = get(plan(), "walls"), *hit = NULL;
    EACH (walls, i) {
        Json *w = at(walls, i);
        if (w == skip || !here(w) || !object_visible(plan(), w, "walls", app.view != PLAN_VIEW))
            continue;
        double delta = dist(pos, closest(pos, pt(w, "a"), pt(w, "b")));
        if (delta < tolerance) {
            tolerance = delta;
            hit = w;
        }
    }
    return hit;
}
static void walk_arrow(Draw *d, Route *route, double at0, bool end, double scale, COLORREF color) {
    V tangent;
    V p = route_position(route, at0, &tangent);
    V back = sub(p, mul(tangent, (end ? 9 : 4.5) * scale)), half = mul(perp(tangent), (end ? 4 : 4.5) * scale);
    V head[] = {add(back, half), p, sub(back, half)};
    path(d, head, 3, end, color, end ? color : NONE, 1);
}
static void key_marker(Draw *d, Route *r, int index, double scale, COLORREF color) {
    Key *k = r->keys + index;
    V u, c = xy(k->point);
    route_position(r, fmin(k->distance + .5, r->length), &u);
    u = mul(rotate(u, -k->value[HEADING] * PI / 180), scale);
    V n = perp(u), back = sub(c, mul(u, 11)), end = add(c, mul(u, 5));
    V body[] = {sub(back, mul(n, 5)), sub(c, mul(n, 5)), add(c, mul(n, 5)), add(back, mul(n, 5))};
    V lens[] = {sub(c, mul(n, 2)), sub(end, mul(n, 4.5)), add(end, mul(n, 4.5)), add(c, mul(n, 2))};
    path(d, body, 4, true, color, RGB(255, 255, 255), 1);
    path(d, lens, 4, true, color, color, 1);
    char label[20];
    snprintf(label, sizeof label, "%d", index + 1);
    styled_caption(d, sub(c, mul(u, 5.5)), label, px(clamp(6 * scale * tool_zoom(), 7, 26)), color, 0, true,
                   false, false);
}
static void draw_walk(Draw *d, Json *walk, bool draft) {
    if (!here(walk))
        return;
    Json *pts = get(walk, "points");
    if (!count(pts) || count(pts) > 4096)
        return;
    Route r = {0};
    bool show = path_curve(walk, &r);
    double scale = camera_scale(), px0 = 1 / fmax(.02, tool_zoom());
    COLORREF ink = draft ? BLUE : RGB(40, 119, 155);
    if (show) {
        int dash = d->dash;
        if (draft)
            d->dash = 4;
        path(d, r.pts, r.n, false, ink, NONE, 2);
        d->dash = dash;
        if (d->dc) {
            double spacing = fmax(48, 60 * scale);
            for (double s = spacing; s < r.length - .4 * spacing; s += spacing)
                walk_arrow(d, &r, s, false, scale, ink);
            if (!r.closed)
                walk_arrow(d, &r, r.length, true, scale, ink);
        }
    } else {
        for (int i = 1; i < count(pts); i++)
            segment(d, xy(at(pts, i - 1)), xy(at(pts, i)), ink, 2);
    }
    bool details = d->dc && d->selected && !app.printing && !draft;
    EACH (pts, i) {
        V c = xy(at(pts, i));
        disk_plan(d, c, (i ? 1.8 : 3.5) * scale, i ? ink : RGB(255, 255, 255), i ? RGB(255, 255, 255) : ink, 1);
        if (details && i && !get(at(pts, i), "key")) {
            char label[24];
            snprintf(label, sizeof label, "%d", i + 1);
            styled_caption(d, add(c, v(10 * px0, -10 * px0)), label, 10, BLUE, 0, false, false, true);
        }
    }
    if (show && !get(walk, "focus"))
        for (int i = 0; i < r.controls; i++)
            if (count(get(r.keys[i].point, "key")))
                key_marker(d, &r, i, scale, ink);
    V start = xy(at(pts, 0));
    if (d->dc && !draft)
        styled_caption(d, sub(start, v(0, 9 * scale)), text(walk, "name"),
                       px(clamp(6 * scale * tool_zoom(), 9, 24)), ink, 0, false, false, true);
    if (details && show) {
        char length0[64], label[160];
        plan_length(length0, r.length, plan());
        snprintf(label, sizeof label, "%s    %.1f s", length0, r.duration);
        styled_caption(d, add(start, v(0, 15 * px0)), label, 11, BLUE, 0, true, false, true);
        V hover;
        if (walk == app.sel && is(app.tool_options, "id", id(walk)) && walk_key_preview(&r, &hover)) {
            d->selected = false;
            disk_plan(d, hover, 5 * px0, RGB(224, 85, 47), RGB(248, 213, 203), 2);
            d->selected = true;
        }
        if (walk == app.sel && at(pts, app.picked_frame)) {
            d->selected = false;
            disk_plan(d, xy(at(pts, app.picked_frame)), 8 * px0, RGB(255, 140, 0), NONE, 2);
            d->selected = true;
        }
    }
    release_route(&r);
}
static void draft_walk(Draw *d) {
    Json *walk = app.draft_path;
    Json *pts = get(walk, "points");
    int n = count(pts);
    if (n < 1 || n >= 4096 || dist(xy(at(pts, n - 1)), app.end) <= 1) {
        draw_walk(d, walk, true);
        return;
    }
    Route placed = {0};
    if (path_curve(walk, &placed))
        path(d, placed.pts, placed.n, false, RGB(40, 119, 155), NONE, 1);
    release_route(&placed);
    Json *draft = copy(walk);
    push(get(draft, "points"), point(app.end));
    draw_walk(d, draft, true);
    drop(draft);
}
static void plan_axes(Draw *d, V base) {
    for (int k = 0; k < 2; k++) {
        COLORREF ink = k ? RGB(46, 154, 58) : RGB(216, 57, 43);
        V u = k ? v(0, 1 / tool_zoom()) : v(1 / tool_zoom(), 0);
        V tip = add(base, mul(u, 40)), a = sub(tip, mul(u, 7)), n = mul(perp(u), 3.5);
        V pts[] = {tip, add(a, n), sub(a, n)};
        segment(d, base, tip, ink, 2);
        path(d, pts, 3, true, ink, ink, 1);
        styled_caption(d, add(tip, mul(u, 10)), k ? "Y" : "X", 11, ink, 0, true, false, false);
    }
}
void sheet_outline(HDC dc) {
    if (app.printing || !flag(app.prefs, "layoutDrawingSheet") || !visible(plan(), "drawing-sheet", false))
        return;
    Bounds outer, printable;
    char name[128];
    if (!drawing_outline(plan(), level_id(), &outer, &printable, name))
        return;
    Draw d = {.dc = dc};
    COLORREF color0 = RGB(47, 111, 214);
    for (int i = 0; i < 2; i++) {
        Bounds b = i ? printable : outer;
        V q[] = {b.lo, v(b.hi.x, b.lo.y), b.hi, v(b.lo.x, b.hi.y)};
        d.dash = i;
        path(&d, q, 4, true, color0, NONE, i ? 1 : 2);
    }
    caption(&d, v((outer.lo.x + outer.hi.x) * .5, outer.lo.y - 11 / tool_zoom()), name, 11, color0);
}

static void ghost_wall(void *ctx, Json *w, V a, V b, bool moving) {
    Draw *d = ctx;
    if (!moving && dist(a, pt(w, "a")) < .001 && dist(b, pt(w, "b")) < .001)
        return;
    V q[4], n = mul(perp(unit(sub(b, a))), num(w, "thickness") * .5);
    q[0] = add(a, n);
    q[1] = add(b, n);
    q[2] = sub(b, n);
    q[3] = sub(a, n);
    path(d, q, 4, true, BLUE, NONE, moving ? 2 : 1);
}
static void wall_preview(Draw *d, V a, V b) {
    Json *w = app.sel;
    V x = pt(w, "a"), y = pt(w, "b");
    if (app.handle == 1 || app.handle == 2)
        stretch_wall(plan(), w, app.handle == 1 ? b : x, app.handle == 2 ? b : y, true, ghost_wall, d);
    else if (app.drag_copy)
        ghost_wall(d, w, add(x, sub(b, a)), add(y, sub(b, a)), true);
    else {
        Transform t = {.delta = sub(b, a)};
        if (app.handle == GRIP_ROTATE) {
            t = (Transform){.center = mul(add(x, y), .5),
                            .angle = wall_grip_angle(w, a, b, app.drag_ctrl, app.drag_shift)};
            dashed(d, t.center, b, BLUE);
        }
        transform_walls(plan(), &w, 1, t, ghost_wall, d);
    }
}

static void preview_supported_items(Draw *d, Json *parent) {
    if (!*id(parent) || !get(parent, "catalogId"))
        return;
    Json *objects = get(plan(), "objects");
    bool selected0 = d->selected;
    EACH (objects, i) {
        Json *o = at(objects, i);
        if (!is(get(o, "host"), "id", id(parent)) || !object_visible(plan(), o, default_layer(o), false))
            continue;
        Json *draft = copy(o);
        if (follow_support(plan(), draft, parent)) {
            d->selected = true;
            symbol(d, NULL, draft);
        }
        drop(draft);
    }
    d->selected = selected0;
}
static void group_preview(Draw *d, const PlanGrips *g, V start, V end) {
    V c = g->center;
    bool turn = app.handle == GRIP_ROTATE;
    double angle = turn ? grip_angle(c, start, end, app.drag_ctrl, app.drag_shift) : 0;
    V shift = turn ? v(0, 0) : sub(end, start);
    bool walls = false;
    for (int i = 0; i < selection_count(); i++) {
        Json *o = selected_at(i);
        if (!app.drag_copy && get(o, "thickness") && get(o, "a") && find_id(get(plan(), "walls"), id(o)) == o) {
            if (!walls)
                shift_walls((Transform){shift, c, angle, false}, ghost_wall, d);
            walls = true;
            continue;
        }
        V q[4];
        int n = 4;
        if (get(o, "catalogId"))
            footprint(xy(o), num(o, "rotation"), num(o, "width"), num(o, "depth"), q);
        else if (get(o, "a") && get(o, "b")) {
            q[0] = pt(o, "a");
            q[1] = pt(o, "b");
            n = 2;
        } else {
            Bounds box = item_bounds(o);
            if (!box.valid)
                continue;
            V size = sub(box.hi, box.lo);
            footprint(mul(add(box.lo, box.hi), .5), 0, size.x, size.y, q);
        }
        for (int j = 0; j < n; j++)
            q[j] = add(add(c, shift), rotate(sub(q[j], c), angle));
        path(d, q, n, n == 4, BLUE, NONE, 2);
    }
    if (turn)
        dashed(d, c, end, BLUE);
}
static void arc_readout(Draw *d, V center, V first, double sweep, double width) {
    double unit0 = 1 / fmax(.02, tool_zoom()), radius = dist(first, center);
    if (radius <= 0 || fabs(sweep) < 1e-6)
        return;
    V axis = rotate(unit(sub(first, center)), sweep * .5), on = add(center, mul(axis, radius));
    segment(d, sub(center, v(6 * unit0, 0)), add(center, v(6 * unit0, 0)), BLUE, 1);
    segment(d, sub(center, v(0, 6 * unit0)), add(center, v(0, 6 * unit0)), BLUE, 1);
    dashed(d, center, on, BLUE);
    char r[64], len[64], result[160];
    plan_length(r, radius, plan());
    plan_length(len, radius * fabs(sweep), plan());
    snprintf(result, sizeof result, "R %s   Arc %s", r, len);
    styled_caption(d, add(on, mul(axis, width * .5 + 22 * unit0)), result, 12, BLUE, 0, true, false, true);
}
// Limit the translucent fill to the band. Content under the wall, including
// doors, grid lines and intersections, stays visible during a drag.
static void preview_wall_band(Draw *d, const V *band, int n) {
    POINT pixels[722];
    if (n < 3 || n > COUNT(pixels))
        return;
    for (int i = 0; i < n; i++)
        pixels[i] = pixel(band[i]);
    bool filled = false;
    HRGN mask = CreatePolygonRgn(pixels, n, ALTERNATE);
    int state = mask ? SaveDC(d->dc) : 0;
    if (state) {
        RECT r;
        if (ExtSelectClipRgn(d->dc, mask, RGN_AND) > NULLREGION && GetClipBox(d->dc, &r) > NULLREGION) {
            HDC color0 = CreateCompatibleDC(d->dc);
            HBITMAP dot0 = CreateCompatibleBitmap(d->dc, 1, 1);
            HGDIOBJ old = color0 && dot0 ? SelectObject(color0, dot0) : NULL;
            if (old) {
                SetPixelV(color0, 0, 0, BLUE);
                filled = AlphaBlend(d->dc, r.left, r.top, r.right - r.left, r.bottom - r.top, color0, 0, 0, 1,
                                    1, (BLENDFUNCTION){AC_SRC_OVER, 0, 89, 0}) != FALSE;
                SelectObject(color0, old);
            }
            if (dot0)
                DeleteObject(dot0);
            if (color0)
                DeleteDC(color0);
        }
        RestoreDC(d->dc, state);
    }
    if (mask)
        DeleteObject(mask);
    path(d, band, n, true, BLUE, filled ? NONE : blend_color(palette.background, BLUE, .35), 1);
}
static void pending_wall(Draw *d, V a, V b, bool chord) {
    if (dist(a, b) < .5)
        return;
    double width = drawing_width(app.tool, app.variant);
    V n = mul(perp(unit(sub(b, a))), width / 2);
    if (chord || drawing_kind(app.tool, app.variant) == DIVIDER)
        dashed(d, a, b, BLUE);
    else {
        V band[] = {add(a, n), add(b, n), sub(b, n), sub(a, n)};
        preview_wall_band(d, band, COUNT(band));
    }
    if (dist(a, b) >= 1)
        dimension(d, a, b, width / 2 + 18 / fmax(.02, tool_zoom()));
}
static void bending_wall(Draw *d) {
    V a = app.bend_a, b = app.bend_b, pts[361], center;
    int n = arc_points(a, b, app.mouse, 2, pts, &center);
    double sweep;
    if (!n || dist(a, center) > 1e5 || !arc_geometry(a, app.mouse, b, &center, &sweep)) {
        pending_wall(d, a, b, false);
        return;
    }
    double width = drawing_width(app.tool, app.variant);
    V band[722];
    for (int i = 0; i <= n; i++) {
        V half = mul(unit(sub(pts[i], center)), width / 2);
        band[i] = add(pts[i], half);
        band[2 * n + 1 - i] = sub(pts[i], half);
    }
    preview_wall_band(d, band, 2 * (n + 1));
    arc_readout(d, center, a, sweep, width);
}
static void stair_dimensions(Draw *d, Json *o) {
    StairLayout l = stair_layout(plan(), o, NULL, NULL);
    double r = num(o, "rotation");
    V lo = l.local.lo, hi = l.local.hi;
    V corner = add(xy(o), rotate(hi, r));
    dimension(d, add(xy(o), rotate(v(lo.x, hi.y), r)), corner, 16 / tool_zoom());
    dimension(d, corner, add(xy(o), rotate(v(hi.x, lo.y), r)), 16 / tool_zoom());
    V grip = add(xy(o), rotate(v((lo.x + hi.x) / 2, hi.y + 24), r));
    char label[256];
    stair_summary(o, label);
    caption(d,
            v((l.box.lo.x + l.box.hi.x) * .5, fmax(l.box.hi.y + 38 / tool_zoom(), grip.y + 22 / tool_zoom())),
            label, 11, l.short_tread || l.high_riser ? RGB(194, 65, 45) : BLUE);
}
static void draw_dim_handle(void *data, int code, V p) {
    Draw *d = data;
    double size = (2 * palette.handle_size + 1) / tool_zoom();
    if (code >= DIM_ROTATE_GRIP && code < DIM_GAP_GRIP) {
        disk_plan(d, p, size * .52, BLUE, palette.secondary, 1);
        return;
    }
    bool point0 = code < DIM_LABEL_GRIP, label = code >= DIM_LABEL_GRIP && code < DIM_ROTATE_GRIP;
    V q[4];
    if (!point0)
        size *= label ? .7 : .85;
    footprint(p, point0 || code == DIM_ADD_GRIP ? 0 : PI / 4, size, size, q);
    path(d, q, 4, true, BLUE, point0 ? palette.handle : label ? palette.selected_edge : palette.secondary, 1);
    if (code == DIM_ADD_GRIP) {
        V u = v(size * .38, 0);
        segment(d, sub(p, u), add(p, u), BLUE, 1);
        segment(d, sub(p, perp(u)), add(p, perp(u)), BLUE, 1);
    }
}
static void draw_grips(Draw *d, const PlanGrips *g, double size) {
    if (g->box.valid) {
        V corners[4], span = sub(g->box.hi, g->box.lo);
        footprint(g->center, 0, span.x, span.y, corners);
        for (int i = 0; i < 4; i++)
            dashed(d, corners[i], corners[(i + 1) % 4], BLUE);
    }
    EACH (g->leaders, i) {
        Json *pts = get(at(g->leaders, i), "pts");
        EACH (pts, j) {
            V q[4];
            footprint(xy(at(pts, j)), 0, size, size, q);
            path(d, q, 4, true, BLUE, palette.handle, 1);
        }
    }
    int gates = count(get(g->fence, "gates"));
    for (int i = 0; i < g->n + gates; i++) {
        V p = i < g->n ? g->at[i] : gate_position(g->fence, i - g->n), q[16];
        int code = i < g->n ? g->code[i] : GRIP_SITE_GATE;
        if (code == GRIP_ROTATE) {
            V start = g->box.valid ? v(p.x, g->box.lo.y)
                                   : sub(p, mul(unit(sub(p, g->center)), 6 + 18 / fmax(tool_zoom(), .05)));
            segment(d, start, p, BLUE, 1);
            for (int j = 0; j < COUNT(q); j++)
                q[j] = add(p, rotate(v(size * .66, 0), 2 * PI * j / COUNT(q)));
            path(d, q, COUNT(q), true, BLUE, palette.secondary, 1);
        } else {
            bool wire = code == GRIP_MOVE && get(app.sel, "from") && get(app.sel, "to");
            bool moving = (code == GRIP_MOVE && !wire) || code == GRIP_SITE_REFERENCE || code == GRIP_SITE_GATE;
            footprint(p, (wire || code == GRIP_SWING || code == GRIP_CONNECT) ? PI / 4 : 0, size, size, q);
            path(d, q, 4, true, BLUE,
                 moving                                         ? palette.selected_edge
                 : (code == GRIP_SWING || code == GRIP_CONNECT) ? palette.secondary
                                                                : palette.handle,
                 1);
            if (moving) {
                V u = v(size * .4, 0);
                segment(d, sub(p, u), add(p, u), BLUE, 1);
                segment(d, sub(p, perp(u)), add(p, perp(u)), BLUE, 1);
            }
        }
    }
}

static void paint_overlay(Draw *d) {
    const PaintSet *set = paint_preview();
    if (!set || !set->n || set->limited)
        return;
    Json *l = floor_data();
    for (int i = 0; i < app.faces.edges; i++) {
        Stretch e = app.faces.edge[i];
        V half = mul(perp(unit(vec(e.wall))), num(e.wall, "thickness") * .5);
        for (int right = 0; right <= 1; right++) {
            PaintHit h = {.owner = e.wall, .level = l, .room = right ? e.right : e.left};
            strcpy(h.slot, right ? "right" : "left");
            if (!paint_contains(set, &h))
                continue;
            V off = mul(half, right ? -1 : 1);
            segment(d, add(e.a, off), add(e.b, off), BLUE, 4);
        }
    }
    Json *last = NULL;
    for (int i = 0; i < set->n; i++) {
        PaintHit h = set->items[i];
        Json *owner = h.owner;
        if (h.level != l || (owner && owner == last))
            continue;
        if ((!strncmp(h.slot, "left", 4) || !strncmp(h.slot, "right", 5)) && get(owner, "thickness"))
            continue;
        if (h.room >= 0 && h.room < app.faces.n && (!owner || owner == app.faces.room[h.room].tag)) {
            Room room = app.faces.room[h.room];
            path(d, room.p, room.n, true, BLUE, NONE, 3);
        } else if (get(owner, "pts") && run_info(owner)) {
            Json *pts = get(owner, "pts");
            for (int k = 1; k < count(pts); k++)
                segment(d, xy(at(pts, k - 1)), xy(at(pts, k)), BLUE, 4);
        } else if (get(owner, "catalogId")) {
            V q[4];
            footprint(xy(owner), num(owner, "rotation"), num(owner, "width"), num(owner, "depth"), q);
            path(d, q, 4, true, BLUE, NONE, 3);
        } else {
            Bounds b = item_bounds(owner);
            if (b.valid) {
                V q[] = {b.lo, v(b.hi.x, b.lo.y), b.hi, v(b.lo.x, b.hi.y)};
                path(d, q, 4, true, BLUE, NONE, 3);
            }
        }
        last = owner;
    }
    const char *s = paint_readout_text();
    double w = fmin(app.width / 2., strlen(s) * 3.2 + 6);
    POINT a = pixel(app.mouse);
    V q = world(v(clamp(a.x + w + 16, w, app.width - w), clamp(a.y + 22, 10, app.height - 10)));
    styled_caption(d, q, s, 12, INK, 0, false, false, true);
}
static void draw_paste(Draw *d) {
    PasteOutline *s = &app.paste;
    if (!s->placed || !s->box.valid || app.drag || app.chorded)
        return;
    if (!s->n || s->limited) {
        V q[4];
        V size = sub(s->box.hi, s->box.lo);
        footprint(add(mul(add(s->box.lo, s->box.hi), .5), s->delta), 0, size.x, size.y, q);
        for (int i = 0; i < 4; i++)
            dashed(d, q[i], q[(i + 1) % 4], BLUE);
        return;
    }
    HPEN pen = CreatePen(PS_SOLID, 1, BLUE);
    if (!pen)
        return;
    HGDIOBJ old = SelectObject(d->dc, pen);
    POINT pts[512];
    DWORD lengths[256];
    for (int i = 0; i < COUNT(lengths); i++)
        lengths[i] = 2;
    for (int i = 0; i < s->n; i += COUNT(pts)) {
        int n = s->n - i < COUNT(pts) ? s->n - i : COUNT(pts);
        for (int j = 0; j < n; j++)
            pts[j] = pixel(add(s->points[i + j], s->delta));
        PolyPolyline(d->dc, pts, lengths, (DWORD)(n / 2));
    }
    SelectObject(d->dc, old);
    DeleteObject(pen);
}
void render_plan(HDC dc) {
    RECT rect = {0, 0, app.width, app.height};
    palette = drawing_colors(app.printing ? NULL : app.prefs);
    COLORREF previous_bg = SetDCBrushColor(dc, palette.background);
    FillRect(dc, &rect, (HBRUSH)GetStockObject(DC_BRUSH));
    SetDCBrushColor(dc, previous_bg);
    SetBkMode(dc, TRANSPARENT);
    Draw d = {0};
    d.dc = dc;
    d.overlay = true;
    if (app.grid && !app.printing) {
        double step =
            clamp(number(app.prefs, "displayGrid", units(plan()) >= MM ? 1000 / 25.4 : 48), .01, 12000);
        while (step * tool_zoom() < 16)
            step *= 2;
        V a = world(v(0, 0)), b = world(v(app.width, app.height));
        for (double x = ceil(a.x / step) * step; x <= b.x && x + step > x; x += step)
            segment(&d, v(x, a.y), v(x, b.y),
                    fmod(fabs(round(x / step)), 4) < .1 ? palette.grid_major : palette.grid, 1);
        for (double y = ceil(a.y / step) * step; y <= b.y && y + step > y; y += step)
            segment(&d, v(a.x, y), v(b.x, y),
                    fmod(fabs(round(y / step)), 4) < .1 ? palette.grid_major : palette.grid, 1);
    }
    d.overlay = false;
    sheet_outline(dc);
    draw_all(&d);
    d.overlay = true;
    if (app.printing)
        return;
    d.selected = false;
    if (app.tool == PAINT_TOOL)
        paint_overlay(&d);
    if (app.corner_hover && !app.drag) {
        V q[6];
        if (corner_preview(app.mouse, q)) {
            d.dash = 1;
            path(&d, q, 6, true, BLUE, NONE, 1);
            d.dash = 0;
            disk_plan(&d, q[1], fmax(2, 5 / tool_zoom()), BLUE, NONE, 2);
        }
    }
    EACH (app.cad_points, i) {
        Json *o = at(app.cad_points, i);
        if (!here(o))
            continue;
        V c = xy(o), a = v(4 / tool_zoom(), 4 / tool_zoom());
        segment(&d, sub(c, a), add(c, a), BLUE, 1);
        a.x = -a.x;
        segment(&d, sub(c, a), add(c, a), BLUE, 1);
    }
    if (dim_tool(app.variant)) {
        Json *opts = app.tool_options;
        V q = app.drag == 1 ? app.end : get(opts, "b") || !get(opts, "cursor") ? app.mouse : pt(opts, "cursor");
        Json *rows = dim_preview(q);
        EACH (rows, j)
            dim_plan(&d, at(rows, j), true);
        drop(rows);
    }
    if ((note_sketch() || note_body(app.variant) || app.variant == NOTE_POINT || app.variant == NOTE_MARK ||
         app.variant == NOTE_LIST) &&
        !app.edit_mode) {
        Json *draft = note_preview();
        if (draft) {
            Json *numbers = node(OBJECT);
            setnum(numbers, id(draft), 1);
            d.selected = true;
            annotation_plan(&d, draft, numbers);
            d.selected = false;
            drop(numbers);
            drop(draft);
        }
    }
    if (cad_picking() && get(app.tool_options, "hover")) {
        Json *target = find_id(get(plan(), "cadShapes"), text(app.tool_options, "hover"));
        if (target && here(target) && !item_locked(target)) {
            Json *preview = copy(target);
            setstr(preview, "color", "#d97706");
            setstr(preview, "dash", "dashed");
            setnum(preview, "weight", fmax(2, number(target, "weight", 1) + 1));
            unset(preview, "fill");
            unset(preview, "imageId");
            shape(&d, preview);
            drop(preview);
        }
    }
    if (cad_drawing() && (app.sketch || app.arc_track))
        cad_overlay(&d);
    if (app.variant == CAD_STRETCH && (get(app.tool_options, "a") || app.drag == DRAG_CAD)) {
        bool box = get(app.tool_options, "a") != NULL;
        V delta = app.drag == DRAG_CAD ? sub(app.end, app.start) : v(0, 0);
        V a = box ? add(pt(app.tool_options, "a"), delta) : app.start;
        V b = box ? add(pt(app.tool_options, "b"), delta) : app.end;
        V q[] = {a, v(a.x, b.y), b, v(b.x, a.y)};
        d.dash = 1;
        path(&d, q, 4, true, BLUE, NONE, 1);
        d.dash = 0;
        if (box) {
            V c = mul(add(a, b), .5);
            double step = 1 / tool_zoom();
            footprint(c, 0, 11 * step, 11 * step, q);
            path(&d, q, 4, true, BLUE, RGB(255, 255, 255), 1);
            for (int i = 0; i < 2; i++) {
                V u = i ? v(0, 3 * step) : v(3 * step, 0);
                segment(&d, sub(c, u), add(c, u), BLUE, 1);
            }
            if (length(delta) > .05 && option(app.prefs, "temporaryDimensions", true))
                dimension(&d, app.start, app.end, -18 * step);
        }
    }
    if (app.variant == CAD_INSERT_BLOCK) {
        Json *draft = copy(app.tool_options);
        setpt(draft, "at", app.snap_active ? app.snapped : app.mouse);
        d.selected = true;
        draw_block(&d, draft);
        d.selected = false;
        drop(draft);
    }
    if (option(app.prefs, "axesFloating", true))
        plan_axes(&d, world(v(16.5, app.height - 58.5)));
    if (flag(app.prefs, "axesFixed"))
        plan_axes(&d, v(0, 0));
    if (flag(app.prefs, "axesOrigin")) {
        double arm = 10 / tool_zoom();
        segment(&d, v(-arm, 0), v(arm, 0), BLUE, 1);
        segment(&d, v(0, -arm), v(0, arm), BLUE, 1);
    }
    if (app.crosshairs) {
        double size = clamp(number(app.prefs, "crosshairSize", 100), 1, 100) / 100.;
        V a = v(app.width * size / app.zoom, 0), b = v(0, app.height * size / app.zoom);
        segment(&d, sub(app.mouse, a), add(app.mouse, a), palette.crosshair, 1);
        segment(&d, sub(app.mouse, b), add(app.mouse, b), palette.crosshair, 1);
    }
    if (app.snap_active) {
        V c = app.snapped, box[4];
        double r = 5 / tool_zoom();
        COLORREF ink = palette.snap;
        switch (app.snap_kind) {
        case SNAP_MID:
            box[0] = add(c, v(0, -1.2 * r));
            box[1] = add(c, v(1.1 * r, .8 * r));
            box[2] = add(c, v(-1.1 * r, .8 * r));
            path(&d, box, 3, true, ink, NONE, 2);
            break;
        case SNAP_CENTER:
            disk_plan(&d, c, r, ink, NONE, 2);
            break;
        case SNAP_QUAD:
            footprint(c, PI / 4, 1.7 * r, 1.7 * r, box);
            path(&d, box, 4, true, ink, NONE, 2);
            break;
        case SNAP_CROSS:
            for (int i = -1; i <= 1; i += 2) {
                V offset = v(r * i, r);
                segment(&d, sub(c, offset), add(c, offset), ink, 2);
            }
            break;
        case SNAP_PERP:
            segment(&d, add(c, v(-r, r)), add(c, v(r, r)), ink, 2);
            segment(&d, add(c, v(0, -r)), add(c, v(0, r)), ink, 2);
            break;
        default:
            if (app.snap_kind == SNAP_NEAR)
                disk_plan(&d, c, .45 * r, ink, ink, 1);
            footprint(c, 0, 2 * r, 2 * r, box);
            path(&d, box, 4, true, ink, NONE, 2);
            break;
        }
    }
    if ((app.drag == 1 || app.variant == CAM_WALL) && app.variant >= CAM_PLACE && app.variant <= CAM_WALL) {
        V edge[2], a = app.drag == 1 ? app.start : app.mouse, b = app.drag == 1 ? app.end : a;
        Json *preview = camera_preview(app.variant, a, b, edge);
        if (preview) {
            if (app.variant == CAM_WALL)
                segment(&d, edge[0], edge[1], BLUE, 4);
            d.selected = true;
            camera_marker(&d, preview, true);
            d.selected = false;
            drop(preview);
        }
    }
    if (plane_pending() && get(app.tool_options, "firstPt")) {
        V x = pt(app.tool_options, "firstPt"), y = app.snap_active ? app.snapped : app.mouse;
        if (app.variant == GABLE_LINE)
            y = gable_target(x, y, keydown(VK_CONTROL));
        segment(&d, x, y, BLUE, 2);
    } else if (plane_pending()) {
        V a = pt(app.tool_options, "a"), b = pt(app.tool_options, "b"), u = perp(unit(sub(b, a)));
        double h = dot(sub(app.snap_active ? app.snapped : app.mouse, a), u);
        if (h < 0) {
            u = mul(u, -1);
            h = -h;
        }
        double over = app.variant == CEILING_PLANE ? 0 : plane_overhang();
        V q[] = {sub(a, mul(u, over)), sub(b, mul(u, over)), add(b, mul(u, h)), add(a, mul(u, h))};
        if (app.variant == CEILING_PLANE && h >= 6)
            draw_ceiling_slope(&d, q, plane_pitch(), BLUE);
        else {
            path(&d, q, 4, true, BLUE, NONE, 2);
            dashed(&d, a, b, BLUE);
        }
    }

    if (app.sketch && run_drawing()) {
        Json *preview = run_preview();
        if (preview) {
            run_plan(&d, preview, 0, true);
            drop(preview);
        }
        V box[4];
        footprint(xy(at(app.sketch, 0)), 0, 7 / tool_zoom(), 7 / tool_zoom(), box);
        path(&d, box, 4, true, BLUE, BLUE, 1);
    } else if (count(app.sketch) && !cad_drawing() && !note_sketch()) {
        V q[1025];
        int n = 0;
        EACH (app.sketch, i)
            if (n < 1024)
                q[n++] = xy(at(app.sketch, i));
        bool site_drawing = site_sketch();
        q[n++] = site_drawing ? app.end : app.snap_active ? app.snapped : app.mouse;
        if (site_drawing) {
            Json *pts = copy(app.sketch);
            if (dist(q[n - 1], q[n - 2]) > .01)
                push(pts, point(q[n - 1]));
            if (count(pts) >= 2)
                site_preview_plan(&d, pts);
            drop(pts);
            if (app.sketch_closed && n >= 3)
                dashed(&d, q[n - 1], q[0], BLUE);
            if (n > 3 && site_closes() && dist(q[n - 1], q[0]) * tool_zoom() < 10) {
                V ring0[16];
                for (int i = 0; i < COUNT(ring0); i++)
                    ring0[i] = add(q[0], rotate(v(8 / tool_zoom(), 0), 2 * PI * i / COUNT(ring0)));
                path(&d, ring0, COUNT(ring0), true, rgb(0x16a34a), NONE, 2);
            }
            if (dist(q[n - 1], q[n - 2]) > 1 && option(app.prefs, "temporaryDimensions", true))
                dimension(&d, q[n - 2], q[n - 1], -15 / tool_zoom());
        }
        path(&d, q, n, !site_drawing && app.sketch_closed && n >= 3, BLUE, NONE, 2);
        for (int i = 0; i < n - 1; i++) {
            V box[4];
            footprint(q[i], 0, 7 / tool_zoom(), 7 / tool_zoom(), box);
            path(&d, box, 4, true, BLUE, i ? RGB(255, 255, 255) : BLUE, 1);
        }
    }
    if (app.draft_path)
        draft_walk(&d);
    double grip = (2 * palette.handle_size + 1) / tool_zoom();
    Json *ring =
        app.tool == SELECT_TOOL && selection_count() == 1 && !app.printing ? editable_ring(app.sel) : NULL;
    bool run = ring && run_info(app.sel);
    bool site = ring && site_is_path(app.sel);
    bool open_ring = ring && open_edit_path(app.sel);
    bool cad_item = selection_count() == 1 && cad_selected(app.sel);
    if (cad_item && is(app.sel, "kind", "line") && count(ring) == 2 &&
        option(app.prefs, "temporaryDimensions", true))
        dimension(&d, xy(at(ring, 0)), xy(at(ring, 1)), -18 / tool_zoom());
    EACH (ring, i) {
        V a = xy(at(ring, i)), b = xy(at(ring, (i + 1) % count(ring))), q[4];
        footprint(a, 0, grip, grip, q);
        path(&d, q, 4, true, BLUE, palette.handle, 1);
        if ((!cad_item || is(app.sel, "kind", "polyline")) && (!open_ring || i + 1 < count(ring)) &&
            dist(a, b) * tool_zoom() >= (run    ? 36
                                         : site ? 28
                                                : 22)) {
            footprint(mul(add(a, b), .5), PI * .25, grip * .8, grip * .8, q);
            path(&d, q, 4, true, BLUE, palette.secondary, 1);
            if (run && option(app.prefs, "temporaryDimensions", true)) {
                double half = is(run_info(app.sel), "family", "duct") ? run_width(app.sel) / 2 : 0;
                dimension(&d, a, b, half + 20 / tool_zoom());
            } else if (site && option(app.prefs, "temporaryDimensions", true))
                dimension(&d, a, b, number(app.sel, "width", 0) * .5 + 18 / tool_zoom());
        }
    }
    if (app.tool == SELECT_TOOL && selection_count() == 1 && option(app.prefs, "temporaryDimensions", true)) {
        Clearance list[MAX_CLEARANCES];
        int n = clearances(plan(), app.sel, tool_zoom(), list);
        for (int j = 0; j < n; j++) {
            Clearance g = list[j];
            V a = add(g.a, g.shift), b = add(g.b, g.shift);
            double size = fmin(7 / tool_zoom(), g.value / 3);
            segment(&d, a, b, BLUE, 1);
            line_head(&d, a, b, "arrow", size, BLUE, 1);
            line_head(&d, b, a, "arrow", size, BLUE, 1);
            if (length(g.shift) > .001) {
                segment(&d, g.a, a, BLUE, 1);
                segment(&d, g.b, b, BLUE, 1);
            }
            styled_caption(&d, mul(add(a, b), .5), g.label, 13, BLUE, 0, true, false, true);
        }
    }
    bool selected_dim = selection_count() == 1 && SAME(entity_group(plan(), app.sel), "dimensions");
    V grip_a = pt(app.sel, "a"), grip_b = pt(app.sel, "b");
    if (selected_dim) {
        if (!app.printing)
            dim_handles(app.sel, draw_dim_handle, &d);
    } else if (selection_count() == 1 && (get(app.sel, "a") || frame_endpoints(app.sel, &grip_a, &grip_b))) {
        V a = grip_a, b = grip_b;
        for (int i = 0; i < 2; i++) {
            V q[4];
            footprint(i ? a : b, 0, grip, grip, q);
            COLORREF handle = option(app.prefs, "startEndIndicators", true)
                                  ? (i ? palette.secondary : palette.selected_edge)
                                  : palette.handle;
            path(&d, q, 4, true, BLUE, handle, 1);
        }
        if (get(app.sel, "thickness"))
            dimension(&d, a, b, -20 / tool_zoom());
    }
    PlanGrips grips = plan_grips();
    bool stair_selected = app.sel && selection_count() == 1 && get(app.sel, "type") &&
                          find_id(get(plan(), "stairs"), id(app.sel)) == app.sel;
    if (stair_selected && !app.printing && !app.drag)
        stair_dimensions(&d, app.sel);
    if (!app.printing && !app.drag && get(app.sel, "curve")) {
        CurveChain curve;
        if (curve_chain(plan(), app.sel, &curve))
            arc_readout(&d, curve.center, curve.points[0], curve.sweep, num(app.sel, "thickness"));
    }
    if (!app.printing && selection_count() == 1 && (get(app.sel, "from") || get(app.sel, "catalogId")))
        circuit_overlay(&d);
    draw_grips(&d, &grips, grip);
    if (selection_count() == 1 && !app.printing && is(device_meta(app.sel), "mount", "wall")) {
        char h[64], label[96];
        plan_length(h, num(app.sel, "elevation") + .5 * num(app.sel, "height"), plan());
        snprintf(label, sizeof label, "%s AFF", h);
        V pos = sub(device_anchor(app.sel), rotate(v(0, 4 + 8 / tool_zoom()), num(app.sel, "rotation")));
        caption(&d, pos, label, 10, BLUE);
    }
    if (app.bending)
        bending_wall(&d);
    if (app.edit_mode == POSITION_PASTE)
        draw_paste(&d);
    else if (app.variant == FRAME_REF && !app.drag && !app.edit_mode) {
        Json *marker = node(OBJECT);
        setstr(marker, "kind", "reference-marker");
        setpt(marker, "a", snap_position(app.mouse, false, keydown(VK_CONTROL), keydown('S'), false));
        d.selected = true;
        frame_line_plan(&d, marker, true);
        d.selected = false;
        drop(marker);
    } else if (app.variant == WALL_REGION && !app.edit_mode && !app.chorded &&
               (app.drag == 0 || app.drag == 1)) {
        V a = app.drag ? app.start : app.mouse, b = app.drag ? app.end : a;
        Json *w = region_wall_at(a), *draft = region_draft(w, a, b, dist(a, b) * tool_zoom() < 4);
        if (draft) {
            region_linework(&d, w, draft, BLUE);
            if (!flag(draft, "full"))
                dimension(&d, along(w, num(draft, "s0")), along(w, num(draft, "s1")), -18 / tool_zoom());
            drop(draft);
        }
    } else if (roof_placement() && app.variant != CEILING_PLANE && app.variant != ROOF_PLANE &&
               !app.edit_mode && !app.chorded && (app.drag == 0 || app.drag == 1)) {
        V a = app.drag ? app.start : snap_position(app.mouse, false, keydown(VK_CONTROL), keydown('S'), false);
        V b = app.drag ? app.end : a;
        Json *r = NULL, *o = roof_draft(a, b, &r);
        if (o && get(o, "at")) {
            Json *data = dormer_model(plan(), o, r);
            Json *planes = get(data, "planes");
            EACH (planes, i) {
                Json *outline = get(at(planes, i), "outline");
                EACH (outline, j)
                    dashed(&d, xy(at(outline, j)), xy(at(outline, (j + 1) % count(outline))), BLUE);
            }
            V half = mul(perp(pt(r, "up")), num(o, "width") * .5);
            segment(&d, add(a, half), sub(a, half), BLUE, 2);
            drop(data);
        } else if (o) {
            V q[24];
            int n = sky_outline(o, r, q);
            path(&d, q, n, true, BLUE, NONE, 2);
        }
        drop(o);
    } else if (opening_tool() && !app.edit_mode && !app.chorded && (app.drag == 0 || app.drag == 1)) {
        OpeningPlacement c =
            opening_candidate(NULL, app.drag ? app.start : app.mouse, app.drag ? &app.end : NULL);
        Json *draft = c.draft ? c.draft : c.existing;
        if (draft) {
            V center = along(c.wall, num(draft, "offset")), axis = unit(vec(c.wall)), q[4];
            footprint(center, atan2(axis.y, axis.x), num(draft, "width"), num(c.wall, "thickness") + 2, q);
            if (c.fit && c.draft) {
                d.selected = true;
                symbol(&d, c.wall, draft);
                d.selected = false;
            }
            path(&d, q, 4, true, c.fit ? BLUE : RGB(194, 65, 45), NONE, 2);
        }
        drop(c.draft);
    } else if (app.tool == STAIR && !app.edit_mode && !app.chorded && (app.drag == 0 || app.drag == 1)) {
        V a = app.drag ? app.start : app.snap_active ? app.snapped : app.mouse;
        V b = app.drag ? app.end : a;
        Json *o = stair_draft(a, b, app.drag ? app.drag_ctrl : keydown(VK_CONTROL), app.drag && app.press_alt);
        if (o) {
            StairLayout l = stair_layout(plan(), o, NULL, NULL);
            d.selected = true;
            stair_plan(&d, o, false);
            d.selected = false;
            char label[256];
            stair_summary(o, label);
            caption(&d, v((l.box.lo.x + l.box.hi.x) * .5, l.box.hi.y + 32 / tool_zoom()), label, 11,
                    l.short_tread || l.high_riser ? RGB(194, 65, 45) : BLUE);
            if (app.drag && dist(a, b) >= 12 && app.variant != STAIR_KIND &&
                (app.stair_kind == 0 || app.stair_kind == 6))
                dimension(&d, mul(add(l.bottom[0], l.bottom[1]), .5), mul(add(l.top[0], l.top[1]), .5),
                          num(o, "width") * .5 + 10 / tool_zoom());
            drop(o);
        }
    } else if (app.drag == 1 || app.chain) {
        V a = app.start, b = app.end;
        if (app.tool == SELECT_TOOL && (!app.sel || app.marquee || app.edit_mode == ZOOM_REGION)) {
            V rect0[] = {a, v(b.x, a.y), b, v(a.x, b.y)};
            path(&d, rect0, 4, true, BLUE, NONE, 1);
        } else if (app.tool == SELECT_TOOL && app.sel) {
            if (selection_count() > 1 && grips.box.valid)
                group_preview(&d, &grips, a, b);
            else if (selection_count() == 1 && get(app.sel, "thickness") && get(app.sel, "a") &&
                     find_id(get(plan(), "walls"), id(app.sel)) == app.sel)
                wall_preview(&d, a, b);
            else if (selection_count() == 1 && solar_source(app.sel) == app.sel) {
                Json *draft = copy(app.sel);
                solar_move(draft, a, b, app.handle);
                V start = pt(draft, "at"), head = solar_head(draft);
                segment(&d, start, head, BLUE, 2);
                disk_plan(&d, head, 5 / fmax(.01, tool_zoom()), BLUE, palette.handle, 1);
                drop(draft);
            } else if (selection_count() == 1 && get(app.sel, "position") && get(app.sel, "target")) {
                Json *draft = copy(app.sel);
                if (camera_drag(draft, app.handle, a, b, app.drag_shift, true)) {
                    d.selected = true;
                    camera_marker(&d, draft, true);
                    d.selected = false;
                }
                drop(draft);
            } else if (selection_count() == 1 && movable_note(app.sel)) {
                Json *draft = copy(app.sel), *nums = note_numbers(plan());
                if (move_note(draft, app.handle, a, b, app.drag_shift, true)) {
                    d.selected = true;
                    annotation_plan(&d, draft, nums);
                    d.selected = false;
                }
                drop(nums);
                drop(draft);
            } else if (stair_selected) {
                Json *draft = copy(app.sel);
                if (app.handle > GRIP_MOVE && app.handle < GRIP_END)
                    drag_shape(draft, app.handle, b, app.drag_ctrl, app.drag_shift);
                else
                    setxy(draft, add(xy(draft), sub(b, a)));
                d.selected = true;
                stair_plan(&d, draft, false);
                d.selected = false;
                stair_dimensions(&d, draft);
                drop(draft);
            } else if (get(app.sel, "src") && cad_source_data(plan(), app.sel)) {
                Json *draft = copy(app.sel);
                if (app.handle == GRIP_ROTATE || app.handle == GRIP_EDGE)
                    resize_import(draft, app.handle, a, b, app.drag_shift);
                else
                    translate_body(draft, sub(b, a));
                d.selected = true;
                int remaining = IMPORT_DRAW_LIMIT;
                draw_import(&d, draft, &remaining);
                d.selected = false;
                drop(draft);
            } else if (get(app.sel, "def") && get(app.sel, "at")) {
                Json *draft = copy(app.sel);
                if (app.handle == GRIP_ROTATE)
                    drag_shape(draft, app.handle, b, app.drag_ctrl, app.drag_shift);
                else
                    translate_body(draft, sub(b, a));
                d.selected = true;
                draw_block(&d, draft);
                d.selected = false;
                drop(draft);
            } else if (cad_item) {
                Json *draft = copy(app.sel);
                if (cad_drag_shape(draft, app.handle, a, b)) {
                    d.selected = true;
                    shape(&d, draft);
                    d.selected = false;
                    Json *pts = get(draft, "pts");
                    if (option(app.prefs, "temporaryDimensions", true)) {
                        if (is(draft, "kind", "line"))
                            dimension(&d, xy(at(pts, 0)), xy(at(pts, 1)), -18 / tool_zoom());
                        else if (flag(draft, "box") || flag(draft, "rect")) {
                            dimension(&d, xy(at(pts, 0)), xy(at(pts, 1)), -18 / tool_zoom());
                            dimension(&d, xy(at(pts, 1)), xy(at(pts, 2)), -18 / tool_zoom());
                        } else if (app.handle >= GRIP_EDGE && app.handle < GRIP_END) {
                            V c = xy(at(pts, 0));
                            V u = app.handle == GRIP_EDGE ? v(number(draft, "rx", num(draft, "r")), 0)
                                                          : v(0, num(draft, "ry"));
                            dimension(&d, c, add(c, rotate(u, num(draft, "rot"))), 0);
                        }
                    }
                }
                drop(draft);
            } else if (app.handle == GRIP_SITE_GATE) {
                Json *draft = copy(app.sel);
                int index = gate_hit(draft, a);
                if (index >= 0 && drag_gate(draft, a, b)) {
                    d.selected = true;
                    fence_plan(&d, draft);
                    d.selected = false;
                    dashed(&d, b, gate_position(draft, index), BLUE);
                }
                drop(draft);
            } else if (app.handle == GRIP_SITE_REFERENCE) {
                dashed(&d, a, b, BLUE);
                elevation_mark(&d, b, 6 / tool_zoom(), BLUE, true);
            } else if (app.handle == GRIP_SITE_RADIUS) {
                double radius = clamp(round(dist(b, pt(app.sel, "c"))), 6, 1e6);
                V q[48], center = pt(app.sel, "c");
                for (int i = 0; i < COUNT(q); i++)
                    q[i] = add(center, rotate(v(radius, 0), 2 * PI * i / COUNT(q)));
                path(&d, q, COUNT(q), true, BLUE, NONE, 2);
                dimension(&d, center, q[0], 0);
            } else if (app.handle > GRIP_MOVE && app.handle < GRIP_END) {
                Json *draft = copy(app.sel);
                if (drag_shape(draft, app.handle, b, app.drag_ctrl, app.drag_shift)) {
                    Json *w = host(plan(), draft);
                    if (w)
                        symbol(&d, w, draft);
                    else {
                        V q[4];
                        double width = num(draft, "width"), depth = num(draft, "depth");
                        footprint(xy(draft), num(draft, "rotation"), width, depth, q);
                        path(&d, q, 4, true, BLUE, NONE, 2);
                        preview_supported_items(&d, draft);
                        if (app.handle == GRIP_ROTATE)
                            dashed(&d, xy(draft), b, BLUE);
                        else {
                            dimension(&d, q[0], q[1], -14 / tool_zoom());
                            dimension(&d, q[1], q[2], -14 / tool_zoom());
                        }
                    }
                }
                drop(draft);
            } else if (!app.drag_copy && get(app.sel, "from") && get(app.sel, "to") &&
                       SAME(entity_group(plan(), app.sel), "wires")) {
                Json *draft = copy(app.sel);
                if (wire_bend(plan(), draft, b)) {
                    d.selected = true;
                    connection_plan(&d, draft);
                    d.selected = false;
                }
                drop(draft);
            } else if (!app.drag_copy && !app.drag_ctrl && is(device_meta(app.sel), "mount", "wall")) {
                Json *draft = copy(app.sel);
                if (drag_device(draft, b)) {
                    d.selected = true;
                    symbol(&d, NULL, draft);
                    d.selected = false;
                }
                drop(draft);
            } else if (get(app.sel, "wallId") && get(app.sel, "s0")) {
                Json *draft = copy(app.sel), *w = host(plan(), draft);
                if (w && translate(draft, sub(b, a), 0, b))
                    region_linework(&d, w, draft, BLUE);
                drop(draft);
            } else if (get(app.sel, "wallId") && find_id(get(plan(), "openings"), id(app.sel)) == app.sel) {
                Json *draft = copy(app.sel);
                Json *w = host(plan(), draft);
                V target = app.drag_copy ? add(along(w, num(draft, "offset")), sub(b, a)) : b;
                if (app.drag_copy)
                    unset(draft, "id");
                if (move_opening(draft, target, app.drag_copy)) {
                    d.selected = true;
                    symbol(&d, host(plan(), draft), draft);
                    d.selected = false;
                }
                drop(draft);
            } else if (get(app.sel, "at") && room_index(app.sel) >= 0 && !automatic_room(app.sel)) {
                Room draft = app.faces.room[room_index(app.sel)];
                draft.tag = copy(app.sel);
                move_room_label(app.sel, draft.tag, sub(b, a));
                room_caption(&d, &draft);
                drop(draft.tag);
            } else if (selected_dim) {
                Json *draft = copy(app.sel);
                if (dim_drag(draft, app.handle, sub(b, a), b, true))
                    dim_plan(&d, draft, true);
                drop(draft);
            } else if (run) {
                Json *draft = copy(app.sel);
                if (app.handle < 100)
                    translate_body(draft, sub(b, a));
                if (app.handle < 100 || edit_run_handle(draft, app.handle, a, b, app.drag_ctrl))
                    run_plan(&d, draft, 0, true);
                drop(draft);
            } else if (ring && get(app.sel, "speed") && get(app.sel, "points")) {
                Json *draft = copy(app.sel);
                if (app.handle < 100)
                    translate_body(draft, sub(b, a));
                if (app.handle < 100 || edit_ring_vertex(draft, app.handle, b))
                    draw_walk(&d, draft, true);
                drop(draft);
            } else if (ring) {
                V *q = points(ring);
                int n = count(ring);
                if (app.handle >= 100) {
                    int index = (app.handle - 100) / 2;
                    if (index < n) {
                        if (app.handle % 2) {
                            q = resize(q, ((size_t)n + 1) * sizeof *q);
                            memmove(q + index + 2, q + index + 1, ((size_t)n - index - 1) * sizeof *q);
                            index++;
                            n++;
                        }
                        q[index] = b;
                    }
                } else
                    for (int j = 0; j < n; j++)
                        q[j] = add(q[j], sub(b, a));
                path(&d, q, n, !open_edit_path(app.sel), BLUE, NONE, 2);
                free(q);
            } else if (!app.drag_copy && kitchen_item(app.sel)) {
                Json *draft = copy(app.sel);
                bool fits = drag_kitchen_item(draft, sub(b, a), app.drag_ctrl, app.drag_shift);
                Footprint fp = cabinet_outline(cabinet(plan(), draft), false);
                path(&d, fp.pt, fp.n, true, fits ? BLUE : RGB(188, 45, 31), NONE, 2);
                if (fits)
                    preview_supported_items(&d, draft);
                drop(draft);
            } else if (get(app.sel, "width") && get(app.sel, "x")) {
                V q[4];
                footprint(add(xy(app.sel), sub(b, a)), num(app.sel, "rotation"), num(app.sel, "width"),
                          num(app.sel, "depth"), q);
                path(&d, q, 4, true, BLUE, NONE, 2);
                if (!app.drag_copy && get(app.sel, "catalogId")) {
                    Json *draft = copy(app.sel);
                    setxy(draft, add(xy(draft), sub(b, a)));
                    preview_supported_items(&d, draft);
                    drop(draft);
                }
            } else if (get(app.sel, "a") || get(app.sel, "g")) {
                V x = grip_a, y = grip_b;
                if (app.handle == 1)
                    x = b;
                else if (app.handle == 2)
                    y = b;
                else {
                    x = add(x, sub(b, a));
                    y = add(y, sub(b, a));
                }
                segment(&d, x, y, BLUE, 2);
            } else
                segment(&d, a, b, BLUE, 2);
        } else if (app.variant >= CAM_PLACE && app.variant <= CAM_WALL) {
            // The camera marker was drawn with the section preview.
        } else if (note_body(app.variant)) {
            if (app.variant == NOTE_RICH) {
                V outline0[] = {a, v(b.x, a.y), b, v(a.x, b.y)};
                path(&d, outline0, 4, true, BLUE, NONE, 1);
            }
        } else if (dim_tool(app.variant)) {
            if (dist(a, b) * tool_zoom() < 4)
                segment(&d, a, b, BLUE, 1);
        } else if (frame_tool()) {
            const char *kind = frame_line_kind(app.variant);
            if (kind) {
                Json *line = node(OBJECT);
                setstr(line, "kind", kind);
                setpt(line, "a", a);
                setpt(line, "b", b);
                d.selected = true;
                frame_line_plan(&d, line, true);
                d.selected = false;
                drop(line);
            } else if (dist(a, b) > .01) {
                double width =
                    app.variant == FRAME_BEAM ? 1.5 * number(settings(plan()), "roofBeamPlies", 2) : 1.5;
                V q[4];
                footprint(mul(add(a, b), .5), atan2(b.y - a.y, b.x - a.x), dist(a, b), width, q);
                path(&d, q, 4, true, BLUE, palette.fill, 1);
            }
        } else if (app.variant == DRAW_RAILING) {
            Json *rail = railing_options();
            RailList list = {0};
            setstr(rail, "kind", "railing");
            setstr(rail, "levelId", level_id());
            setpt(rail, "a", a);
            setpt(rail, "b", b);
            railing_runs(plan(), rail, &list);
            d.selected = true;
            plan_rails(&d, &list, false);
            d.selected = false;
            drop(rail);
        } else if (app.tool >= EXTERIOR && app.tool <= FOUNDATION) {
            pending_wall(&d, a, b, app.variant >= CURVE_EXT && app.variant <= CURVE_PONY);
        } else if (app.tool == BEAM) {
            Json *draft = node(OBJECT);
            beam_settings(draft, a, b);
            beam_plan(&d, draft, true);
            drop(draft);
        } else if (site_shape_tool(app.variant)) {
            Json *pts = site_shape(app.variant, a, b);
            site_preview_plan(&d, pts);
            if (!site_spline(app.variant) && option(app.prefs, "temporaryDimensions", true)) {
                dimension(&d, xy(at(pts, 0)), xy(at(pts, 1)), -18 / tool_zoom());
                dimension(&d, xy(at(pts, 1)), xy(at(pts, 2)), -18 / tool_zoom());
            }
            drop(pts);
        } else if (app.tool == ROOM || app.tool == RECT_TOOL || app.tool == PATIO || app.tool == DECK ||
                   app.tool == SITE_BOUNDARY) {
            V box[] = {a, v(b.x, a.y), b, v(a.x, b.y)};
            path(&d, box, 4, true, BLUE, NONE, 2);
            if (app.tool == ROOM && !app.variant) {
                if (fabs(a.x - b.x) >= 1)
                    dimension(&d, box[0], box[1], (b.y > a.y ? -1 : 1) * copysign(18 / tool_zoom(), b.x - a.x));
                if (fabs(a.y - b.y) >= 1)
                    dimension(&d, box[1], box[2], (b.x > a.x ? -1 : 1) * copysign(18 / tool_zoom(), b.y - a.y));
            }
        } else if (app.tool == CIRCLE_TOOL) {
            bool ellipse = app.variant == CAD_OVAL || app.variant == CAD_ELLIPSE;
            V center = app.variant == CAD_CIRCLE_RAD ? a : mul(add(a, b), .5);
            double r = dist(center, b);
            Json *draft = node(OBJECT), *pts = put(draft, "pts", node(ARRAY));
            push(pts, point(center));
            setstr(draft, "kind", ellipse ? "ellipse" : "circle");
            setnum(draft, "r", r);
            if (ellipse) {
                setnum(draft, "rx", fabs(a.x - b.x) / 2);
                setnum(draft, "ry", fabs(a.y - b.y) / 2);
                setbool(draft, "oval", app.variant == CAD_OVAL);
            }
            d.selected = true;
            shape(&d, draft);
            d.selected = false;
            drop(draft);
        } else if (app.tool == SITE_HILL || app.tool == SITE_VALLEY) {
            V q[64];
            for (int i = 0; i < 64; i++)
                q[i] = add(a, rotate(sub(b, a), 2 * PI * i / 64));
            path(&d, q, 64, true, BLUE, NONE, 2);
        } else
            segment(&d, a, b, BLUE, 2);
        if (app.tool != SELECT_TOOL && !dim_tool(app.variant) && !note_body(app.variant) &&
            !site_shape_tool(app.variant) &&
            (!(app.tool >= EXTERIOR && app.tool <= FOUNDATION) || app.variant == DRAW_RAILING || frame_tool()))
            dimension(&d, a, b, -18 / tool_zoom());
        V q[4];
        footprint(b, 0, 7 / tool_zoom(), 7 / tool_zoom(), q);
        path(&d, q, 4, true, RGB(255, 0, 255), NONE, 2);
    }
    if ((app.tool == WIRE || app.drag == DRAG_CONNECTION) && !app.printing) {
        Json *to = wire_target(app.mouse),
             *source = ((app.wire_star || keydown(VK_SHIFT)) && app.wire_first) ? app.wire_first : app.wire;
        Draw overlay = d;
        overlay.selected = false;
        overlay.dash = 0;
        if (to && to != source)
            disk_plan(&overlay, device_anchor(to), wire_radius(to) + 2 / tool_zoom(), palette.secondary, NONE,
                      2);
        if (source) {
            V a = device_anchor(source), b = to ? device_anchor(to) : app.mouse, q[25];
            disk_plan(&overlay, a, wire_radius(source) + 2 / tool_zoom(), BLUE, NONE, 2);
            wire_points(a, b, number(get(settings(plan()), "electrical"), "curvature", .2), q);
            overlay.dash = 4;
            path(&overlay, q, COUNT(q), false, BLUE, NONE, 1);
        }
    }
    if (app.variant == EL_AUTO_OUTLET && !app.printing && !layer_locked("electrical")) {
        int i = room_at(&app.faces, app.mouse);
        if (i >= 0) {
            Draw overlay = d;
            overlay.selected = false;
            overlay.dash = 4;
            Room r = app.faces.room[i];
            path(&overlay, r.p, r.n, true, BLUE, NONE, 2);
        }
    }
    if (app.tool == PLACE && app.item) {
        if ((app.variant >= EL_OUTLET && app.variant <= EL_ADD_LIGHT) || get(app.item, "electrical")) {
            Json *preview = device_at(plan(), floor_data(), &app.faces, app.mouse, app.variant, app.item, true);
            if (preview) {
                d.selected = true;
                symbol(&d, NULL, preview);
                drop(preview);
            }
            return;
        }
        bool ok;
        Json *preview = placement_preview(app.mouse, &ok);
        if (preview) {
            COLORREF color = ok ? BLUE : RGB(188, 45, 31);
            if (cabinet_type(preview)) {
                Footprint fp = cabinet_outline(cabinet(plan(), preview), false);
                path(&d, fp.pt, fp.n, true, color, NONE, 2);
            } else {
                V q[4];
                footprint(xy(preview), num(preview, "rotation"), num(preview, "width"), num(preview, "depth"),
                          q);
                path(&d, q, 4, true, color, NONE, 1);
            }
            drop(preview);
        }
    }
}
static void fit_region(Bounds b, double padding, double minimum) {
    app.center = mul(add(b.lo, b.hi), .5);
    V extent = sub(b.hi, b.lo);
    double pad = fmin(padding * (app.printing ? 1.0 : ui_dpi() / 96.0), .12 * fmin(app.width, app.height));
    app.zoom = clamp(
        fmin((app.width - 2 * pad) / fmax(extent.x, minimum), (app.height - 2 * pad) / fmax(extent.y, minimum)),
        .002, 10);
}
static Bounds fit_geometry(bool selection_only, PasteOutline *capture) {
    // Normalize screen-size symbols so Fit is independent of the previous view.
    double zoom = app.zoom;
    V center = app.center;
    app.zoom = app.printing ? 1.0 : ui_dpi() / 96.0;
    app.center = v(0, 0);
    HDC dc = CreateCompatibleDC(NULL);
    Draw d = {.selecting = true,
              .measuring = true,
              .fitting = true,
              .dc = dc,
              .capture = capture,
              .selection_only = selection_only,
              .skip_owner = selection_only};
    draw_all(&d);
    if (dc)
        DeleteDC(dc);
    app.zoom = zoom;
    app.center = center;
    return d.extent;
}
void trace_clipboard(PasteOutline *outline) {
    outline->box = fit_geometry(true, outline);
    if (!outline->box.valid)
        outline->box = selection_bounds();
}
static Bounds wall_limits(bool local) {
    Bounds b = {0};
    Json *walls = get(plan(), "walls");
    EACH (walls, i) {
        Json *w = at(walls, i);
        if (local && !here(w))
            continue;
        include(&b, pt(w, "a"));
        include(&b, pt(w, "b"));
    }
    return b;
}
void fit_plan(void) {
    if (app.width <= 0 || app.height <= 0)
        return;
    Bounds b = fit_geometry(false, NULL);
    // A blank new level should still start over the rest of the building.
    if (!b.valid)
        b = wall_limits(false);
    if (b.valid)
        fit_region(b, 48, 60);
    else {
        app.center = v(0, 0);
        app.zoom = clamp(.86 * fmin(app.width / 600., app.height / 420.), .002, 30);
    }
}
void fit_building(void) {
    Bounds b = wall_limits(true);
    if (b.valid && app.width > 0 && app.height > 0)
        fit_region(b, 40, 60);
    else
        fit_plan();
}
void remember_zoom(void) {
    app.wheel_tick = 0;
    if (!(app.zoom > 0))
        return;
    if (app.zoom_count) {
        int i = app.zoom_count - 1;
        if (app.zoom_history[i].scale == app.zoom && !dist(app.zoom_history[i].center, app.center))
            return;
    }
    if (app.zoom_count == COUNT(app.zoom_history)) {
        --app.zoom_count;
        memmove(app.zoom_history, app.zoom_history + 1, app.zoom_count * sizeof app.zoom_history[0]);
    }
    app.zoom_history[app.zoom_count].center = app.center;
    app.zoom_history[app.zoom_count++].scale = app.zoom;
    if (app.zoom_count == 1 && app.main)
        EnableMenuItem(GetMenu(app.main), ZOOM_BACK, MF_BYCOMMAND | MF_ENABLED);
}
bool previous_zoom(void) {
    app.wheel_tick = 0;
    while (app.zoom_count) {
        int i = --app.zoom_count;
        if (!i && app.main)
            EnableMenuItem(GetMenu(app.main), ZOOM_BACK, MF_BYCOMMAND | MF_GRAYED);
        if (app.zoom_history[i].scale != app.zoom || dist(app.zoom_history[i].center, app.center)) {
            app.zoom = app.zoom_history[i].scale;
            app.center = app.zoom_history[i].center;
            return true;
        }
    }
    return false;
}
void zoom_to_selection(void) {
    if (!app.sel || app.width <= 0 || app.height <= 0)
        return;
    Bounds b = fit_geometry(true, NULL);
    if (!b.valid)
        b = selection_bounds();
    if (!b.valid)
        return;
    remember_zoom();
    fit_region(b, 48, 24);
}
