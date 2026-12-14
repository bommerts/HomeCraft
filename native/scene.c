#include "house.h"

static uint32_t parse_color(const char *hex, uint32_t fallback, bool allow_short) {
    if (!hex || *hex != '#')
        return fallback;
    uint32_t value = 0;
    for (int i = 1; i <= 6; i++) {
        unsigned c = (unsigned char)hex[i];
        if (c >= '0' && c <= '9')
            c -= '0';
        else if (c >= 'a' && c <= 'f')
            c -= 'a' - 10;
        else if (c >= 'A' && c <= 'F')
            c -= 'A' - 10;
        else if (!c && i == 4 && allow_short)
            return ((value & 0xf00) << 8 | (value & 0xf0) << 4 | (value & 15)) * 17;
        else
            return fallback;
        value = value * 16 + c;
    }
    return hex[7] ? fallback : value;
}
uint32_t color(const char *hex, uint32_t fallback) {
    return parse_color(hex, fallback, true);
}
bool valid_color(const char *hex) {
    return parse_color(hex, UINT32_MAX, false) != UINT32_MAX;
}
uint32_t material(Library lib, const char *name, uint32_t fallback) {
    return color(text(get(get(lib.data, "materials"), name), "color"), fallback);
}
Json *definition(Library lib, Json *o) {
    if (get(o, "catalogId"))
        return get(get(lib.data, "items"), text(o, "catalogId"));
    Json *styles = get(lib.data, "styles"), *style = find_id(styles, text(o, "style"));
    return style && (!*text(o, "kind") || is(style, "kind", text(o, "kind")))
               ? style
               : at(styles, is(o, "kind", "window")    ? 1
                            : is(o, "kind", "opening") ? 2
                                                       : 0);
}
void footprint(V p, double angle, double w, double d, V corners[4]) {
    V a = rotate(v(w / 2, 0), angle), b = rotate(v(0, d / 2), angle);
    corners[0] = sub(sub(p, a), b);
    corners[1] = sub(add(p, a), b);
    corners[2] = add(add(p, a), b);
    corners[3] = add(sub(p, a), b);
}
Json *item_variant(Json *def, Json *o) {
    Json *variants = get(def, "variants"), *props = get(o, "props");
    if (!props)
        return def;
    EACH (variants, i) {
        Json *variant = at(variants, i), *when = get(variant, "when");
        bool match = true;
        EACH (when, j) {
            Json *want = at(when, j), *actual = get(props, want->key);
            if (!actual)
                actual = get(get(def, "defaultProps"), want->key);
            if (!actual || want->kind != actual->kind || !SAME(str(want), str(actual)) ||
                want->number != actual->number) {
                match = false;
                break;
            }
        }
        if (match)
            return variant;
    }
    return def;
}
void model_symbol(Json *w, Json *o, Json *def, V *center, double *rot, double *sx, double *sy) {
    if (w) {
        *center = along(w, num(o, "offset"));
        *rot = atan2(vec(w).y, vec(w).x);
        *sx = num(o, "width") / fmax(1, num(get(def, "defaults"), "width")) * (flag(o, "hingeAtB") ? -1 : 1);
        *sy = (flag(o, "swingRight") ? -1 : 1) * (is(o, "kind", "door") ? fabs(*sx) : num(w, "thickness") / 6);
    } else {
        *center = xy(o);
        *rot = num(o, "rotation");
        *sx = num(o, "width") / fmax(.01, num(def, "width")) * (flag(o, "mirrored") ? -1 : 1);
        *sy = num(o, "depth") / fmax(.01, num(def, "depth"));
    }
}
static uint32_t finish(Scene *s, Json *o, const char *slot, uint32_t fallback) {
    return surface_finish(s, o, slot, NULL, fallback);
}
static V3 xyz(V p, double h) {
    return (V3){p.x, h, p.y};
}
static void tri(Scene *s, V3 a, V3 b, V3 c, uint32_t rgb) {
    s->triangle(s->user, a, b, c, rgb);
}
static void quad(Scene *s, V3 a, V3 b, V3 c, V3 d, uint32_t rgb) {
    tri(s, a, b, c, rgb);
    tri(s, c, d, a, rgb);
}
static void block(Scene *s, V *p, double low, double high, uint32_t rgb, uint32_t side) {
    if (high <= low)
        return;
    if (s->section_solid)
        s->cut_index++;
    for (int i = 0; i < 4; i++) {
        int j = (i + 1) % 4;
        quad(s, xyz(p[i], low), xyz(p[j], low), xyz(p[j], high), xyz(p[i], high), i == 2 ? side : rgb);
    }
    quad(s, xyz(p[0], high), xyz(p[1], high), xyz(p[2], high), xyz(p[3], high), rgb);
    quad(s, xyz(p[3], low), xyz(p[2], low), xyz(p[1], low), xyz(p[0], low), rgb);
}
static void beam(Scene *s, V a, V b, double w, double lo, double hi, uint32_t rgb) {
    V q[4];
    footprint(mul(add(a, b), .5), atan2(b.y - a.y, b.x - a.x), dist(a, b), w, q);
    block(s, q, lo, hi, rgb, rgb);
}
double roof_z(Json *r, V p) {
    return num(r, "baseHeight") + num(r, "pitch") / 12 * dot(sub(p, pt(r, "baseA")), pt(r, "up"));
}
static uint32_t under_material(Scene *s, Json *roof, uint32_t fallback) {
    if (!s || !roof)
        return fallback;
    Json *owner = get(roof, "dormerId") ? find_id(get(s->plan, "dormers"), text(roof, "dormerId")) : roof;
    return finish(s, owner, "soffit",
                  plan_color(s->lib, s->plan, text(settings(s->plan), "roofSoffitMaterial"), 0xf1f1e9));
}
/* Ear clipping also handles L-shaped room floors and manual roof outlines. */
static void slab(Scene *s, V *q, int n, double top, double depth, Json *roof, uint32_t rgb) {
    if (n < 3 || n > 8192)
        return;
    if (s->section_solid)
        s->cut_index++;
    uint32_t under = under_material(s, roof, rgb);
    V3 *a = resize(NULL, (size_t)n * sizeof *a);
    int *idx = resize(NULL, (size_t)n * sizeof *idx);
    double area = 0;
    for (int i = 0; i < n; i++) {
        a[i] = xyz(q[i], roof ? roof_z(roof, q[i]) : top);
        area += cross(q[i], q[(i + 1) % n]);
    }
    for (int i = 0; i < n; i++) {
        idx[i] = area >= 0 ? i : n - 1 - i;
        int j = (i + 1) % n;
        V3 b = a[i], c = a[j];
        b.y -= depth;
        c.y -= depth;
        quad(s, a[i], b, c, a[j], rgb);
    }
    int m = n;
    while (m >= 3) {
        int i, old_count = m;
        for (i = 0; i < m; i++) {
            int x = idx[(i + m - 1) % m], y = idx[i], z = idx[(i + 1) % m];
            V u = q[x], v0 = q[y], w = q[z];
            double turn = cross(sub(v0, u), sub(w, u));
            if (turn < -1e-7)
                continue;
            bool blocked = false;
            if (turn > 1e-7) {
                for (int j = 0; j < m; j++) {
                    int t = idx[j];
                    if (t == x || t == y || t == z)
                        continue;
                    V p = q[t];
                    if (cross(sub(v0, u), sub(p, u)) > 0 && cross(sub(w, v0), sub(p, v0)) > 0 &&
                        cross(sub(u, w), sub(p, w)) > 0) {
                        blocked = true;
                        break;
                    }
                }
                if (blocked)
                    continue;
                tri(s, a[x], a[y], a[z], rgb);
                V3 b = a[x], c = a[y], d = a[z];
                b.y -= depth;
                c.y -= depth;
                d.y -= depth;
                tri(s, d, c, b, under);
            }
            --m;
            memmove(idx + i, idx + i + 1, (size_t)(m - i) * sizeof *idx);
            break;
        }
        if (old_count == m)
            break;
    }
    free(a);
    free(idx);
}
/* Each model is a local signed 16-bit XYZ vertex array, followed by
   unsigned 16-bit triples of vertex indices and a material slot per face. */
static void model(Scene *s, Json *o, Json *w, double base) {
    if (!w && cabinet_type(o)) {
        cabinet_model(s, o, base);
        return;
    }
    if (!w && item_mesh(s, o, base))
        return;
    catalog_mesh(s, o, w, base);
}
void object_model(Scene *s, Json *o, double base) {
    model(s, o, NULL, base);
}
void catalog_mesh(Scene *s, Json *o, Json *w, double base) {
    Json *def = definition(s->lib, o), *variant = item_variant(def, o), *m = get(variant, "mesh"),
         *slots = get(m, "slots");
    // Both species with growth settings and fixed plant meshes sit on the site.
    if (!w && is(def, "layer", "plants") && s->level == site_floor(s->plan) &&
        option(get(o, "props"), "followTerrain", true))
        base = landscape_height(s->ground, xy(o), number(settings(s->plan), "grade", grade_height(s->plan))) +
               num(o, "elevation");
    if (!w && get(def, "plant")) {
        plant_model(s, o, def, base);
        return;
    }
    int n = (int)num(m, "count"), nt = (int)num(m, "triangles");
    bool stock = get(m, "stockOffset") != NULL;
    const unsigned char *models = stock ? s->lib.stock : s->lib.models;
    size_t bytes = stock ? s->lib.stock_bytes : s->lib.bytes;
    size_t offset = (size_t)num(m, stock ? "stockOffset" : "offset");
    if (!models || n <= 0 || nt <= 0 || offset > bytes || (offset & 1) ||
        6u * (size_t)n + 8u * (size_t)nt > bytes - offset) {
        if (!w && !def) {
            V q[4];
            footprint(xy(o), num(o, "rotation"), num(o, "width"), num(o, "depth"), q);
            block(s, q, base, base + num(o, "height"), 0xb9ac91, 0xb9ac91);
        }
        return;
    }
    V center;
    double r, sx, sy;
    model_symbol(w, o, variant, &center, &r, &sx, &sy);
    double sz = num(o, "height") / fmax(.01, num(w ? get(def, "defaults") : variant, "height"));
    if (w)
        sy = (sy < 0 ? -1 : 1) * num(w, "thickness") / 6;
    const int16_t *data = (const int16_t *)(models + offset);
    double scale = num(m, "scale");
    V3 *verts = resize(NULL, sizeof *verts * (size_t)n);
    V u = rotate(v(1, 0), r), d = perp(u);
    for (int i = 0; i < n; i++, data += 3) {
        V q = add(center, add(mul(u, data[0] * scale * sx), mul(d, data[2] * scale * sy)));
        verts[i] = xyz(q, base + data[1] * scale * sz);
    }
    bool dark = !w && get(def, "lights") && !light_state(s->plan, o, NULL);
    struct Finish {
        uint32_t rgb;
        bool glass;
    };
    struct Finish *colors = resize(NULL, (size_t)count(slots) * sizeof *colors);
    EACH (slots, i) {
        const char *slot = str(at(slots, i));
        if (SAME(slot, "flame-glow"))
            slot = "flame";
        if (SAME(slot, "flameCore-glow"))
            slot = "flameCore";
        if (dark && (SAME(slot, "bulb") || SAME(slot, "lens")))
            slot = SAME(slot, "bulb") ? "bulbOff" : "lensOff";
        const char *mat = w ? slot : text(get(def, "slots"), slot);
        if (dark && (!*mat || SAME(mat, "light-bulb") || SAME(mat, "light-diffuser")))
            mat = "glass-frosted";
        colors[i].rgb = surface_finish(s, o, slot, mat, 0xc8b49c);
        const char *replacement = surface_override(s->plan, s->proxy ? s->proxy : o, slot);
        colors[i].glass = SAME(*replacement ? replacement : mat, "glass-clear");
    }
    const uint16_t *t = (const uint16_t *)data;
    for (int i = 0; i < nt; i++, t += 4) {
        if (t[0] < n && t[1] < n && t[2] < n && t[3] < count(slots)) {
            if (colors[t[3]].rgb == UINT32_MAX)
                continue;
            if (*id(get(o, "host")) && SAME(str(at(slots, t[3])), "fixtures-countertop-mask"))
                continue;
            if (get(def, "fx")) {
                Json *props = get(o, "props");
                const char *slot = str(at(slots, t[3]));
                if ((!option(props, "fire", true) && (!strncmp(slot, "flame", 5) || SAME(slot, "embers"))) ||
                    (!option(props, "pad", true) && SAME(slot, "pad")) ||
                    (!option(props, "mantel", true) && SAME(slot, "mantel")))
                    continue;
            }
            struct Finish face = colors[t[3]];
            Triangle emit = face.glass && s->glass ? s->glass : s->triangle;
            bool reverse = sx * sy * sz < 0;
            emit(s->user, verts[t[0]], verts[t[reverse ? 2 : 1]], verts[t[reverse ? 1 : 2]], face.rgb);
        }
    }
    free(verts);
    free(colors);
}
static int by_offset(const void *a, const void *b) {
    double diff = num(*(Json *const *)a, "offset") - num(*(Json *const *)b, "offset");
    return (diff > 0) - (diff < 0);
}
static void wall_wedge(Scene *s, V q[4], double low, double high0, double high1, uint32_t left,
                       uint32_t right) {
    high0 = fmax(high0, low);
    high1 = fmax(high1, low);
    if (fabs(high0 - high1) < 1e-6) {
        block(s, q, low, high0, left, right);
        return;
    }
    double high[4] = {high0, high1, high1, high0};
    if (s->section_solid)
        s->cut_index++;
    for (int i = 0; i < 4; i++) {
        int j = (i + 1) % 4;
        quad(s, xyz(q[i], low), xyz(q[j], low), xyz(q[j], high[j]), xyz(q[i], high[i]), i == 2 ? right : left);
    }
    quad(s, xyz(q[0], high0), xyz(q[1], high1), xyz(q[2], high1), xyz(q[3], high0), left);
    quad(s, xyz(q[3], low), xyz(q[2], low), xyz(q[1], low), xyz(q[0], low), left);
}
typedef struct {
    Json *region;
    double area;
} WallQuery;
static void wall_piece(Scene *s, WallQuery *query, Json *w, V q[4], double base, double a, double b, double low,
                       double high, uint32_t left, uint32_t right, double height0, double height1) {
    if (b <= a || high <= low)
        return;
    double width = num(w, "thickness"), nl = width * .5, nr = -width * .5;
    V normal = perp(unit(vec(w)));
    if (!query) {
        double sill0 = sill_depth(s->plan, w);
        double h0 = base + fmin(high, height0 - sill0), h1 = base + fmin(high, height1 - sill0);
        double bottom = base + low, upper = bottom;
        Json *pony = get(w, "pony");
        if (pony && num(pony, "height") > low) {
            double top = base + num(pony, "height");
            Range1 lower = wall_band(s->plan, w, WALL_LOWER);
            bool reverse = flag(w, "reverseLayers");
            nl = lower.hi;
            nr = lower.lo;
            V p[4];
            section_outline(s->plan, s->neighbor_walls, w, WALL_LOWER, a, b, p);
            uint32_t lower_left = finish(s, w, "lower-left", reverse ? 0xe6e1d7 : 0xb6907d);
            uint32_t lower_right = finish(s, w, "lower-right", reverse ? 0xb6907d : 0xe6e1d7);
            wall_wedge(s, p, bottom, fmin(h0, top), fmin(h1, top), lower_left, lower_right);
            if (flag(pony, "cap") && fmin(h0, h1) > top) {
                section_outline(s->plan, s->neighbor_walls, w, WALL_CAP, a, b, p);
                uint32_t cap0 = finish(s, w, "cap", 0xcec5af);
                block(s, p, top, fmin(top + 1.5, fmin(h0, h1)), cap0, cap0);
            }
            upper = top;
        }
        Triangle saved = s->triangle;
        if (is(w, "typeId", "glass-wall") && s->glass)
            s->triangle = s->glass;
        wall_wedge(s, q, upper, h0, h1, left, right);
        s->triangle = saved;
    }
    Json *regions = get(s->plan, "wallRegions");
    int region_count = query ? 1 : count(regions);
    for (int i = 0; i < region_count; i++) {
        Json *r = query ? query->region : at(regions, i);
        if (!query && (!is(r, "wallId", id(w)) || !object_visible(s->plan, r, "wall-regions", true)))
            continue;
        bool full = flag(r, "full"), right0 = is(r, "side", "right");
        double lo = fmax(low, full ? 0 : fmin(num(r, "y0"), num(r, "y1")));
        double hi = fmin(high, full ? high : fmax(num(r, "y0"), num(r, "y1")));
        if (hi <= lo)
            continue;
        Range1 *spans = NULL;
        int n = region_spans(s->plan, w, r, q, &spans);
        if (!n) {
            free(spans);
            continue;
        }
        uint32_t mat = query ? 0 : surface_finish(s, r, "face", "stone-ledgestone", 0xad9980);
        double face_offset = right0 ? fmin(nr, -width * .5) : fmax(nl, width * .5);
        V back = mul(normal, face_offset), front = add(back, mul(normal, right0 ? -.25 : .25));
        double slope = (height1 - height0) / (b - a);
        for (int j = 0; j < n; j++) {
            double cuts[4] = {spans[j].lo, spans[j].hi};
            int count0 = 2;
            if (fabs(slope) > 1e-9) {
                double bottom_cut = a + (lo - height0) / slope, top_cut = a + (hi - height0) / slope;
                if (bottom_cut > cuts[0] && bottom_cut < cuts[1])
                    cuts[count0++] = bottom_cut;
                if (top_cut > cuts[0] && top_cut < cuts[1])
                    cuts[count0++] = top_cut;
                for (int k = 2; k < count0; k++)
                    for (int t = k; t > 0 && cuts[t] < cuts[t - 1]; t--) {
                        double swap = cuts[t - 1];
                        cuts[t - 1] = cuts[t];
                        cuts[t] = swap;
                    }
            }
            for (int k = 1; k < count0; k++) {
                double x = cuts[k - 1], y = cuts[k], z = base + lo;
                double top0 = base + clamp(height0 + slope * (clamp(x, a, b) - a), lo, hi);
                double top1 = base + clamp(height0 + slope * (clamp(y, a, b) - a), lo, hi);
                if (fmax(top0, top1) <= z + .001 || y - x < .001)
                    continue;
                if (query) {
                    query->area += (y - x) * ((top0 - z) + (top1 - z)) * .5;
                    continue;
                }
                V u = along(w, x), v0 = along(w, y);
                V3 fl = xyz(add(u, front), z), fr = xyz(add(v0, front), z);
                V3 tl = xyz(add(u, front), top0), tr = xyz(add(v0, front), top1);
                V3 bl = xyz(add(u, back), z), br = xyz(add(v0, back), z);
                V3 hl = xyz(add(u, back), top0), hr = xyz(add(v0, back), top1);
                if (right0)
                    quad(s, fr, fl, tl, tr, mat);
                else
                    quad(s, fl, fr, tr, tl, mat);
                quad(s, fl, tl, hl, bl, mat);
                quad(s, fr, br, hr, tr, mat);
                quad(s, fl, bl, br, fr, mat);
                quad(s, tl, tr, hr, hl, mat);
            }
        }
        free(spans);
    }
}
static int by_distance(const void *a, const void *b);
static void pitched_beam(Scene *s, V a, V b, double from, double to, double w, double h, uint32_t rgb);
static void add_profile(Profiles *all, Json *wall, double a, double b, double za, double zb, int rule) {
    if (b < a) {
        add_profile(all, wall, b, a, zb, za, rule);
        return;
    }
    if (b - a < 1e-6 || (!rule && za <= wall_top(wall, a) + .0001 && zb <= wall_top(wall, b) + .0001) ||
        all->n >= 65536)
        return;
    if (all->n >= all->capacity) {
        all->capacity = all->capacity ? 2 * all->capacity : 64;
        all->items = resize(all->items, sizeof(Rise) * (size_t)all->capacity);
    }
    all->items[all->n++] = (Rise){wall, a, b, za, zb, rule};
}
static void wall_rise(Profiles *all, Json *wall, double a, double b, double za, double zb) {
    add_profile(all, wall, a, b, za, zb, 0);
}

static void roof_profiles(Json *p, int index, const Faces *f, Profiles *rises) {
    Json *planes = get(p, "roofPlanes"), *levels = get(p, "levels"), *level = at(levels, index);
    if (!count(planes))
        return;
    bool own = false;
    EACH (planes, i) {
        Json *r = at(planes, i);
        if (is(r, "levelId", id(level)) && !get(r, "dormerId") && !get(r, "returnOf")) {
            own = true;
            break;
        }
    }
    Json *rooflevel = own ? level : at(levels, index - 1);
    if (!rooflevel)
        return;
    Range1 ranges[256];
    for (int i = 0; i < f->edges; i++) {
        Stretch e = f->edge[i];
        Json *w = e.wall, *opt = get(w, "roof");
        bool exterior = (e.left < 0) != (e.right < 0), knee = flag(opt, "knee");
        if (!w || get(w, "heightB") || is(w, "kind", "foundation") || is(w, "kind", "divider") ||
            is(w, "kind", "railing") || is(w, "kind", "deck-railing") ||
            (!knee && (!own || !exterior || num(w, "height") < num(level, "height") - 1)))
            continue;
        V u = unit(vec(w)), a = pt(w, "a"), normal = mul(perp(u), num(w, "thickness") * .5);
        double xa = dot(sub(e.a, a), u), xb = dot(sub(e.b, a), u), lo = fmin(xa, xb), hi = fmax(xa, xb);
        int start = rises->n;
        bool cut = knee || flag(opt, "extendDown");
        EACH (planes, j) {
            Json *r = at(planes, j);
            if (!is(r, "levelId", id(rooflevel)) || get(r, "returnOf") || get(r, "dormerId"))
                continue;
            Json *clip = get(r, "clipWalls");
            EACH (clip, k)
                if (SAME(str(at(clip, k)), id(w)))
                    cut = true;
            for (int side = -1; side <= 1; side += 2) {
                V origin = add(a, mul(normal, side));
                int n = ring_spans(get(r, "outline"), origin, u, lo, hi, ranges, COUNT(ranges));
                for (int k = 0; k < n; k++) {
                    double x = ranges[k].lo, y = ranges[k].hi,
                           base = num(level, "elevation") + num(r, "thickness");
                    double z0 = roof_z(r, add(origin, mul(u, x))) - base,
                           z1 = roof_z(r, add(origin, mul(u, y))) - base;
                    add_profile(rises, w, x, y, z0, z1, 1);
                }
            }
        }
        if (cut)
            for (int j = start; j < rises->n; j++)
                rises->items[j].rule = 2;
    }
}

static double rise_at(Rise r, double x) {
    return r.start + (r.end - r.start) * (x - r.a) / (r.b - r.a);
}
static int wall_order(const void *a, const void *b) {
    const Rise *r = a, *s = b;
    if (r->wall != s->wall)
        return (uintptr_t)r->wall < (uintptr_t)s->wall ? -1 : 1;
    return by_distance(&r->a, &s->a);
}
Profiles wall_profile(Profiles all, Json *w) {
    int lo = 0, hi = all.n;
    while (lo < hi) {
        int i = (lo + hi) / 2;
        if ((uintptr_t)all.items[i].wall < (uintptr_t)w)
            lo = i + 1;
        else
            hi = i;
    }
    int j = lo;
    while (j < all.n && all.items[j].wall == w)
        j++;
    return (Profiles){j > lo ? all.items + lo : NULL, j - lo, 0};
}
double top_at(Json *w, Profiles profile, double x, double region) {
    double result = wall_top(w, x), roof = INFINITY;
    bool cut = false;
    for (int i = 0; i < profile.n; i++) {
        Rise r = profile.items[i];
        if (r.a > region)
            break;
        if (r.b < region)
            continue;
        if (r.rule) {
            roof = fmin(roof, rise_at(r, x));
            cut |= r.rule == 2;
        } else
            result = fmax(result, rise_at(r, x));
    }
    return !isfinite(roof) ? result : cut ? fmax(12, roof) : fmax(result, roof);
}
static void profiled_wall(Scene *s, WallQuery *query, Json *w, Profiles profile, V q[4], double base, double a,
                          double b, double low, double high, uint32_t left, uint32_t right) {
    if (b - a < 1e-6 || high <= low)
        return;
    bool sections = shared_side(s->faces, w, true) || shared_side(s->faces, w, false);
    if (!profile.n && !sections) {
        wall_piece(s, query, w, q, base, a, b, low, high, left, right, wall_top(w, a), wall_top(w, b));
        return;
    }
    int capacity = profile.n * 4 + 2 + (sections ? s->faces->edges * 2 : 0);
    double *cuts = resize(NULL, sizeof(double) * (size_t)capacity);
    int n = 2;
    cuts[0] = a;
    cuts[1] = b;
    if (sections) {
        V dir = unit(vec(w)), start = pt(w, "a");
        for (int k = 0; k < s->faces->edges; k++) {
            Stretch e = s->faces->edge[k];
            if (e.wall != w)
                continue;
            double t = dot(sub(e.a, start), dir), u = dot(sub(e.b, start), dir);
            if (t > a && t < b)
                cuts[n++] = t;
            if (u > a && u < b)
                cuts[n++] = u;
        }
    }
    for (int i = 0; i < profile.n; i++) {
        Rise r = profile.items[i];
        if (r.a >= b)
            break;
        if (r.b <= a)
            continue;
        if (r.a > a)
            cuts[n++] = r.a;
        if (r.b < b)
            cuts[n++] = r.b;
        for (int j = i; j >= 0 && n < capacity - 2 * (profile.n - i); j--) {
            Rise t = j == i ? (Rise){w, a, b, wall_top(w, a), wall_top(w, b)} : profile.items[j];
            double x = fmax(a, fmax(r.a, t.a)), y = fmin(b, fmin(r.b, t.b));
            if (y <= x)
                continue;
            double dx = rise_at(r, x) - rise_at(t, x), dy = rise_at(r, y) - rise_at(t, y);
            if (dx * dy < 0)
                cuts[n++] = x + dx * (y - x) / (dx - dy);
        }
    }
    qsort(cuts, (size_t)n, sizeof(double), by_distance);
    V side = mul(perp(unit(vec(w))), num(w, "thickness") * .5);
    for (int i = 1; i < n; i++) {
        double x = cuts[i - 1], y = cuts[i], mid = (x + y) * .5;
        if (y - x < 1e-6)
            continue;
        double h0 = top_at(w, profile, x, mid), h1 = top_at(w, profile, y, mid);
        V start = along(w, x), end = along(w, y);
        V part[] = {x == a ? q[0] : add(start, side), y == b ? q[1] : add(end, side),
                    y == b ? q[2] : sub(end, side), x == a ? q[3] : sub(start, side)};
        uint32_t pair[] = {left, right};
        if (sections && !query) {
            for (int side0 = 0; side0 < 2; side0++) {
                bool is_left = side0 == 0;
                char slot[128];
                int room = side_room(s->faces, w, is_left, along(w, mid));
                face_slot(s->faces, w, is_left, room, slot);
                Scene section = *s;
                section.room = room;
                pair[side0] = finish(&section, w, slot, is(w, "kind", "foundation") ? 0xaaa8a6 : 0xf4f0e6);
            }
        }
        wall_piece(s, query, w, part, base, x, y, low, high, pair[0], pair[1], h0, h1);
    }
    free(cuts);
}
static void render_rails(Scene *s, RailList *rails);
static void vent_model(void *ctx, V c, V u, V normal, double top, double height) {
    Scene *s = ctx;
    V p = add(c, mul(normal, .1));
    beam(s, sub(p, mul(u, 8)), add(p, mul(u, 8)), .4, top - height, top, 0x272a2b);
    p = add(c, mul(normal, .35));
    for (int i = 0; i <= 4; i++) {
        double y = top - height * i / 4;
        V half = mul(u, i == 0 || i == 4 ? 8 : 7);
        beam(s, sub(p, half), add(p, half), .3, fmax(top - height, y - .35), fmin(top, y + .35), 0xa2a6a9);
    }
}
static void foundation_sills(Scene *s, Json *w, V ends[4], double top, double depth) {
    V u = unit(vec(w)), normal = perp(u);
    double len = length(vec(w)), th = num(w, "thickness");
    double width = fmin(th, clamp(number(w, "sillWidth", 5.5), .5, 48));
    int count0 = (int)clamp(round(number(w, "sillCount", 1)), 1, 4);
    uint32_t color = finish(s, w, "sill", 0xb48f61);
    // Cut the joined wall polygon at each change of exterior side. Center
    // the plate on internal stretches and keep it flush on exterior ones.
    int made = 0;
    for (int j = 0; j <= s->faces->edges; j++) {
        bool fallback = j == s->faces->edges;
        if (fallback && made)
            break;
        Stretch e = fallback ? (Stretch){pt(w, "a"), pt(w, "b"), w, -1, -1} : s->faces->edge[j];
        if (e.wall != w)
            continue;
        made++;
        V a[12], b[12];
        memcpy(a, ends, 4 * sizeof *ends);
        int n = 4;
        if (dist(e.a, pt(w, "a")) > .51) {
            n = clip_polygon(a, n, u, dot(e.a, u), b, COUNT(b));
            memcpy(a, b, (size_t)n * sizeof *a);
        }
        if (dot(sub(e.b, pt(w, "a")), u) < len - .51) {
            n = clip_polygon(a, n, mul(u, -1), -dot(e.b, u), b, COUNT(b));
            memcpy(a, b, (size_t)n * sizeof *a);
        }
        double mid = dot(pt(w, "a"), normal) + outside_span(e) * (th - width) / 2;
        n = clip_polygon(a, n, normal, mid - width / 2, b, COUNT(b));
        n = clip_polygon(b, n, mul(normal, -1), -mid - width / 2, a, COUNT(a));
        if (n < 3)
            continue;
        for (int k = 0; k < count0; k++) {
            double gap = k == count0 - 1 ? 0 : fmin(depth / count0 * .15, .02);
            slab(s, a, n, top - depth + (k + 1) * depth / count0 - gap, depth / count0 - gap, NULL, color);
        }
    }
}
static void wall_model(Scene *s, WallQuery *query, Json *w, double base, double floor_thickness,
                       Profiles profile) {
    if (is(w, "kind", "divider"))
        return;
    if (is(w, "kind", "railing")) {
        if (!s->framing) {
            RailList rails = {0};
            railing_runs(s->plan, w, &rails);
            render_rails(s, &rails);
        }
        return;
    }
    double height = num(w, "height"), len = length(vec(w)), th = num(w, "thickness");
    if (is(w, "kind", "slab-footing")) {
        V corners[4];
        outline(s->neighbor_walls, w, corners);
        block(s, corners, base - fmax(1, height), base - .0625, finish(s, w, "left", 0xaaa8a6),
              finish(s, w, "right", 0xaaa8a6));
        return;
    }
    Json *ops = get(s->plan, "openings");
    Json *insets = masonry_cuts(s, w);
    Json **items = resize(NULL, ((size_t)count(ops) + count(insets)) * sizeof *items);
    int n = 0;
    EACH (ops, i)
        if (is(at(ops, i), "wallId", id(w)))
            items[n++] = at(ops, i);
    EACH (insets, i)
        items[n++] = at(insets, i);
    qsort(items, (size_t)n, sizeof *items, by_offset);
    V ends[4];
    outline(s->neighbor_walls, w, ends);
    uint32_t left = 0, right = 0;
    if (!query) {
        uint32_t c = is(w, "kind", "foundation") ? 0xaaa8a6 : 0xf4f0e6;
        left = finish(s, w, "left", c);
        right = finish(s, w, "right", c);
        Json *foundation = get(s->plan, "foundation");
        if (is(w, "kind", "foundation")) {
            double sill0 = sill_depth(s->plan, w);
            if (has_footing(s->plan, w) && visible(s->plan, "footings", true)) {
                V corners[4];
                footing_corners(s->plan, w, s->faces, corners);
                uint32_t concrete = finish(s, w, "footing", 0xaaa8a6);
                block(s, corners, base - number(w, "footingDepth", number(foundation, "footingDepth", 8)),
                      base - .05, concrete, concrete);
            }
            if (sill0 > 0 && visible(s->plan, "foundation", true))
                foundation_sills(s, w, ends, base + height, sill0);
            if (!s->framing)
                foundation_vents(s->plan, w, s->faces, vent_model, s);
        } else if (!s->framing && visible(s->plan, "floors", true)) {
            bool on_slab = flag(foundation, "built") && is(foundation, "type", "slab") &&
                           is(w, "levelId", id(site_floor(s->plan)));
            if (!on_slab)
                block(s, ends, base - floor_thickness, base, 0xb4a999, 0xb4a999);
        }
    }
    V normal = mul(perp(unit(vec(w))), th / 2);
    double start = 0;
    for (int i = 0; i <= n; i++) {
        Json *o = i < n ? items[i] : NULL;
        double a = i < n ? clamp(num(o, "offset") - num(o, "width") / 2, start, len) : len;
        double b = i < n ? clamp(num(o, "offset") + num(o, "width") / 2, a, len) : len;
        V x = along(w, start), y = along(w, a), z = along(w, b);
        if (a > start) {
            V q[] = {add(x, normal), add(y, normal), sub(y, normal), sub(x, normal)};
            if (start == 0) {
                q[0] = ends[0];
                q[3] = ends[3];
            }
            if (i == n) {
                q[1] = ends[1];
                q[2] = ends[2];
            }
            profiled_wall(s, query, w, profile, q, base, start, a, 0, 1e6, left, right);
        }
        if (o) {
            double sill = base + num(o, "sill"), top = sill + num(o, "height");
            V q[] = {add(y, normal), add(z, normal), sub(z, normal), sub(y, normal)};
            profiled_wall(s, query, w, profile, q, base, a, b, 0, sill - base, left, right);
            profiled_wall(s, query, w, profile, q, base, a, b, top - base, 1e6, left, right);
            if (!query && !flag(o, "masonryCut") &&
                object_visible(s->plan, o, is(o, "kind", "window") ? "windows" : "doors", true)) {
                bool solid = s->section_solid;
                s->section_solid = false;
                scene_part(s, o, is(o, "kind", "window") ? "windows" : "doors");
                opening_model(s, o, w, sill);
                scene_part(s, w, "walls");
                s->section_solid = solid;
            }
        }
        start = b;
    }
    drop(insets);
    free(items);
}

/* Run the same face clipping as the 3D wall. Only the visible front of
   the finish counts, excluding returns around the perimeter and openings. */
double wall_region_area(Library lib, Json *p, Json *region, const Faces *faces, Profiles profile) {
    Json *w = host(p, region);
    if (!carries_region(w) || is(w, "kind", "slab-footing"))
        return 0;
    WallQuery query = {.region = region};
    Scene s = {.lib = lib, .plan = p, .faces = faces, .level = find_id(get(p, "levels"), text(w, "levelId"))};
    chimney_list(&s);
    s.neighbor_walls = get(p, "walls");
    wall_model(&s, &query, w, num(s.level, "elevation"), 0, profile);
    free(s.stacks);
    return query.area;
}
static int by_distance(const void *a, const void *b) {
    double x = *(const double *)a, y = *(const double *)b;
    return (x > y) - (x < y);
}

Json *roof_openings(Json *plane) {
    Json *holes = get(plane, "holes");
    return count(holes) ? holes : get(plane, "cutouts");
}
typedef struct {
    V a, b;
    int ring;
} CutEdge;
typedef struct {
    double mid, x0, x1;
    int ring;
} Crossing;
static int by_x(const void *a, const void *b) {
    double d = ((const Crossing *)a)->mid - ((const Crossing *)b)->mid;
    return (d > 0) - (d < 0);
}
static double x_at(CutEdge e, double y) {
    return e.a.x + (e.b.x - e.a.x) * ((y - e.a.y) / (e.b.y - e.a.y));
}
static double shear(V q) {
    // Avoid horizontal edges in the sweep so each exposed edge also emits a side.
    return q.y + q.x * .23716349;
}
static void emit_strip(Scene *s, double top, double depth, Json *roof, uint32_t rgb, uint32_t under,
                       Crossing left, Crossing right, double y0, double y1) {
    V q[] = {{left.x0, y0}, {right.x0, y0}, {right.x1, y1}, {left.x1, y1}};
    V3 a[4], b[4];
    for (int i = 0; i < 4; i++) {
        q[i].y -= shear(v(q[i].x, 0));
        a[i] = b[i] = xyz(q[i], roof ? roof_z(roof, q[i]) : top);
        b[i].y -= depth;
    }
    if (right.x0 - left.x0 > 1e-8) {
        tri(s, a[0], a[1], a[2], rgb);
        tri(s, b[2], b[1], b[0], under);
    }
    if (right.x1 - left.x1 > 1e-8) {
        tri(s, a[2], a[3], a[0], rgb);
        tri(s, b[0], b[3], b[2], under);
    }
    quad(s, a[1], b[1], b[2], a[2], rgb);
    quad(s, a[3], b[3], b[0], a[0], rgb);
}
// Split at vertices and edge crossings. Within each band, the solid is a
// sequence of trapezoids. Overlapping holes remove their union only once.
enum { MAX_PLANES = 96 };
typedef struct {
    V slope;
    double offset;
    int zone;
} HeightPlane;
typedef struct {
    int n, holes;
    double low;
    Profiles *rises;
    const Room *room;
    const Faces *faces;
    double level;
    bool emit;
    RoomMeasure *measure;
    HeightPlane planes[MAX_PLANES];
} Envelope;
static void ceiling_facet(Scene *s, Envelope *env, V *points, int n, HeightPlane plane, double thickness,
                          uint32_t rgb) {
    if (n < 3)
        return;
    if (env->measure) {
        env->measure->board += fabs(ring_area(points, n)) * hypot(1, length(plane.slope));
        for (int k = 0; k < n; k++)
            env->measure->peak =
                fmax(env->measure->peak, plane.offset + dot(points[k], plane.slope) - env->level);
    }
    if (env->rises)
        for (int i = 0; i < n; i++) {
            V x = points[i], y = points[(i + 1) % n];
            if (dist(x, y) < .000001)
                continue;
            const Room *room = env->room;
            for (int j = 0; j < room->n; j++) {
                V a0 = room->p[j], b0 = room->p[(j + 1) % room->n];
                if (dist(closest(x, a0, b0), x) > .0001 || dist(closest(y, a0, b0), y) > .0001)
                    continue;
                Stretch e = env->faces->edge[room->edges[j] / 2];
                Json *w = e.wall;
                if (get(w, "heightB") || is(w, "kind", "railing") || is(w, "kind", "deck-railing") ||
                    is(w, "kind", "divider") || is(w, "kind", "half"))
                    break;
                V origin = pt(w, "a"), axis = unit(vec(w));
                V a = room->edges[j] & 1 ? e.b : e.a, b = room->edges[j] & 1 ? e.a : e.b;
                double sx = dot(sub(dist(x, a0) < .0001 ? a : dist(x, b0) < .0001 ? b : x, origin), axis);
                double sy = dot(sub(dist(y, a0) < .0001 ? a : dist(y, b0) < .0001 ? b : y, origin), axis);
                wall_rise(env->rises, w, sx, sy, plane.offset - env->level + dot(x, plane.slope),
                          plane.offset - env->level + dot(y, plane.slope));
                break;
            }
        }
    if (!env->emit)
        return;
    V3 a[2 * MAX_PLANES + 8], b[2 * MAX_PLANES + 8];
    for (int k = 0; k < n; k++) {
        double z = plane.offset + dot(points[k], plane.slope);
        a[k] = xyz(points[k], z);
        b[k] = xyz(points[k], z + thickness);
        if (k >= 2) {
            tri(s, a[0], a[k - 1], a[k], rgb);
            tri(s, b[0], b[k], b[k - 1], rgb);
        }
    }
    for (int k = 0; k < n; k++) {
        int j = (k + 1) % n;
        quad(s, a[k], b[k], b[j], a[j], rgb);
    }
}
// Each strip has a constant set of overlying roofs and floors. Clip their
// planes against one another so ridges and changes of height stay sharp.
static void envelope_strip(Scene *s, Envelope *field0, bool *state, Crossing left, Crossing right, double y0,
                           double y1, double depth, uint32_t rgb) {
    V corners[4] = {{left.x0, y0}, {right.x0, y0}, {right.x1, y1}, {left.x1, y1}};
    for (int k = 0; k < 4; k++)
        corners[k].y -= shear(v(corners[k].x, 0));
    HeightPlane active[MAX_PLANES], base = {{0}, field0->low, 0};
    int count0 = 0;
    for (int k = 0; k < field0->n; k++) {
        HeightPlane plane = field0->planes[k];
        if (!plane.zone || state[plane.zone])
            active[count0++] = plane;
    }
    if (!count0) {
        ceiling_facet(s, field0, corners, 4, base, depth, rgb);
        return;
    }
    for (int k = 0; k < count0; k++) {
        HeightPlane best = active[k];
        V a[2 * MAX_PLANES + 8], b[2 * MAX_PLANES + 8];
        int n = 4;
        memcpy(a, corners, sizeof corners);
        for (int j = 0; j < count0 && n >= 3; j++) {
            if (k == j)
                continue;
            V normal = sub(active[j].slope, best.slope);
            double delta = best.offset - active[j].offset;
            if (length(normal) < 1e-9) {
                if (delta > 1e-7 || (fabs(delta) <= 1e-7 && j < k))
                    n = 0;
                continue;
            }
            n = clip_polygon(a, n, normal, delta, b, COUNT(b));
            memcpy(a, b, (size_t)n * sizeof(V));
        }
        if (n < 3)
            continue;
        if (length(best.slope) < 1e-9) {
            ceiling_facet(s, field0, a, n, best.offset < base.offset ? base : best, depth, rgb);
            continue;
        }
        int m = clip_polygon(a, n, best.slope, base.offset - best.offset, b, COUNT(b));
        ceiling_facet(s, field0, b, m, best, depth, rgb);
        m = clip_polygon(a, n, mul(best.slope, -1), best.offset - base.offset, b, COUNT(b));
        ceiling_facet(s, field0, b, m, base, depth, rgb);
    }
}
static double sweep_sheet(Scene *s, V *q, int n, double top, double depth, Json *roof, uint32_t rgb,
                          Json *holes, Envelope *field0) {
    uint32_t under = under_material(s, roof, rgb);
    enum { CUT_LIMIT = 2048, BAND_LIMIT = 8192 };
    if ((!field0 && !count(holes)) || n < 3 || n > CUT_LIMIT || count(holes) > CUT_LIMIT)
        return -1;
    Bounds box = {0};
    for (int i = 0; i < n; i++)
        include(&box, q[i]);
    int capacity = n;
    EACH (holes, i) {
        capacity += count(at(holes, i));
        if (capacity > CUT_LIMIT)
            return -1;
    }
    CutEdge *edges = resize(NULL, (size_t)capacity * sizeof(CutEdge));
    Crossing *hits = resize(NULL, (size_t)capacity * sizeof(Crossing));
    double *ys = resize(NULL, BAND_LIMIT * sizeof(double));
    bool *state = resize(NULL, (1 + (size_t)count(holes)) * sizeof(bool));
    int m = 0, rows = 0;
    double area = -1;
    for (int i = 0; i <= count(holes); i++) {
        Json *ring = i ? at(holes, i - 1) : NULL;
        int len = i ? count(ring) : n;
        if (len < 3)
            continue;
        if (i) {
            Bounds b = {0};
            EACH (ring, j)
                include(&b, xy(at(ring, j)));
            if (!b.valid || b.hi.x <= box.lo.x || b.hi.y <= box.lo.y || b.lo.x >= box.hi.x ||
                b.lo.y >= box.hi.y)
                continue;
        }
        V a = i ? xy(at(ring, len - 1)) : q[n - 1];
        a.y = shear(a);
        for (int k = 0; k < len; k++) {
            V b = i ? xy(at(ring, k)) : q[k];
            b.y = shear(b);
            ys[rows++] = b.y;
            if (fabs(a.y - b.y) > 1e-10)
                edges[m++] = (CutEdge){a, b, i};
            a = b;
        }
    }
    if (rows == n && !field0)
        goto done;
    for (int i = 0; i < m; i++)
        for (int j = 0; j < i; j++) {
            CutEdge a = edges[i], b = edges[j];
            if (a.ring == b.ring)
                continue;
            V u = sub(a.b, a.a), d = sub(b.b, b.a), delta = sub(b.a, a.a);
            double det = cross(u, d);
            if (fabs(det) < 1e-10)
                continue;
            double x = cross(delta, d) / det, y = cross(delta, u) / det;
            if (x > 0 && x < 1 && y > 0 && y < 1) {
                if (rows == BAND_LIMIT)
                    goto done;
                ys[rows++] = a.a.y + x * u.y;
            }
        }
    area = 0;
    qsort(ys, (size_t)rows, sizeof(double), by_distance);
    for (int row = 1; row < rows; row++) {
        double y0 = ys[row - 1], y1 = ys[row], mid = (y0 + y1) / 2;
        if (y1 - y0 < 1e-8)
            continue;
        int k = 0;
        for (int i = 0; i < m; i++) {
            CutEdge e = edges[i];
            if ((e.a.y > mid) == (e.b.y > mid))
                continue;
            hits[k++] = (Crossing){x_at(e, mid), x_at(e, y0), x_at(e, y1), e.ring};
        }
        qsort(hits, (size_t)k, sizeof(Crossing), by_x);
        memset(state, 0, (1 + (size_t)count(holes)) * sizeof(bool));
        int blocked = 0;
        Crossing left = {0};
        for (int i = 0; i < k;) {
            Crossing h = hits[i];
            bool before = state[0] && !blocked;
            if (field0 && before && h.mid - left.mid > 1e-8)
                envelope_strip(s, field0, state, left, h, y0, y1, depth, rgb);
            do {
                int ring = hits[i++].ring;
                state[ring] = !state[ring];
                if (ring && (!field0 || ring <= field0->holes))
                    blocked += state[ring] ? 1 : -1;
            } while (i < k && fabs(hits[i].mid - h.mid) < 1e-8);
            bool after = state[0] && !blocked;
            if ((!before || field0) && after)
                left = h;
            if (before && !after && !field0) {
                area += (h.mid - left.mid) * (y1 - y0);
                if (s)
                    emit_strip(s, top, depth, roof, rgb, under, left, h, y0, y1);
            }
        }
    }
done:
    free(state);
    free(edges);
    free(hits);
    free(ys);
    return area;
}
static double cut_sheet(Scene *s, V *q, int n, double top, double depth, Json *roof, uint32_t rgb,
                        Json *holes) {
    return sweep_sheet(s, q, n, top, depth, roof, rgb, holes, NULL);
}
static void surface(Scene *s, V *q, int n, double top, double depth, Json *roof, uint32_t rgb, Json *holes) {
    bool previous = s->section_solid;
    s->cut_index++;
    s->section_solid = depth > .001;
    if (cut_sheet(s, q, n, top, depth, roof, rgb, holes) < 0)
        slab(s, q, n, top, depth, roof, rgb);
    s->section_solid = previous;
}
double sheet_area(Json *ring, Json *cuts) {
    int n = count(ring);
    if (n < 3 || n > 8192)
        return 0;
    V *q = resize(NULL, sizeof(V) * (size_t)n);
    EACH (ring, i)
        q[i] = xy(at(ring, i));
    double value = cut_sheet(NULL, q, n, 0, 0, NULL, 0, cuts);
    if (value < 0)
        value = fabs(ring_area(q, n));
    free(q);
    return value;
}
double roof_footprint_area(Json *r) {
    Json *outline = get(r, "outline");
    int n = count(outline);
    V *q = resize(NULL, (size_t)n * sizeof(V));
    double area = 0;
    EACH (outline, i)
        q[i] = xy(at(outline, i));
    double cut = cut_sheet(NULL, q, n, 0, 0, NULL, 0, roof_openings(r));
    if (cut < 0)
        for (int i = 0; i < n; i++)
            area += cross(q[i], q[(i + 1) % n]);
    free(q);
    return cut >= 0 ? cut : fabs(area) * .5;
}

typedef struct {
    Scene *s;
    Json *o;
    uint32_t wood, side, trim, carpet;
    double base;
} StairModel;
static void tapered_beam(Scene *s, V a, V b, double from, double to, double w, double ha, double hb,
                         uint32_t rgb) {
    if (dist(a, b) < 1e-5 || fmax(ha, hb) < 1e-5)
        return;
    if (s->section_solid)
        s->cut_index++;
    V offset = mul(perp(unit(sub(b, a))), w / 2);
    V3 upper[] = {xyz(add(a, offset), from), xyz(sub(a, offset), from), xyz(sub(b, offset), to),
                  xyz(add(b, offset), to)},
       lower[4];
    for (int i = 0; i < 4; i++) {
        lower[i] = upper[i];
        lower[i].y -= fmax(0, i < 2 ? ha : hb);
    }
    for (int i = 0; i < 4; i++) {
        int j = (i + 1) % 4;
        quad(s, upper[i], upper[j], lower[j], lower[i], rgb);
    }
    quad(s, upper[0], upper[1], upper[2], upper[3], rgb);
    quad(s, lower[3], lower[2], lower[1], lower[0], rgb);
}
static void pitched_beam(Scene *s, V a, V b, double from, double to, double w, double h, uint32_t rgb) {
    tapered_beam(s, a, b, from, to, w, h, h, rgb);
}
static double lower_rail(RailRun r, double t) {
    return r.follows ? r.lower_a + (r.lower_b - r.lower_a) * t : -INFINITY;
}
static void rail_crossbar(Scene *s, RailRun r, double above, double width, double height, uint32_t rgb) {
    V a = r.a, b = r.b;
    if (r.follows) {
        double low = r.za + above - height;
        if (fmin(r.lower_a, r.lower_b) >= low)
            return;
        if (fmax(r.lower_a, r.lower_b) > low) {
            V mid = add(a, mul(sub(b, a), (low - r.lower_a) / (r.lower_b - r.lower_a)));
            if (r.lower_a > low)
                a = mid;
            else
                b = mid;
        }
    }
    pitched_beam(s, a, b, r.za + above, r.zb + above, width, height, rgb);
}
static void rail_panel(Scene *s, RailRun r, double a, double b, double top, double bottom, double width,
                       uint32_t rgb) {
    V d = sub(r.b, r.a);
    double dz = r.zb - r.za;
    if (r.follows && fabs(r.lower_b - r.lower_a) > .0001) {
        double mid = (r.za + bottom - r.lower_a) / (r.lower_b - r.lower_a);
        if (mid > a + 1e-6 && mid < b - 1e-6) {
            rail_panel(s, r, a, mid, top, bottom, width, rgb);
            a = mid;
        }
    }
    double ha = top + r.za + dz * a, hb = top + r.za + dz * b;
    tapered_beam(s, add(r.a, mul(d, a)), add(r.a, mul(d, b)), ha, hb, width,
                 ha - fmax(bottom + r.za + dz * a, lower_rail(r, a)),
                 hb - fmax(bottom + r.za + dz * b, lower_rail(r, b)), rgb);
}

const char *deck_rail_material(Json *o, const char *style) {
    if (*text(o, "railingMaterial"))
        return text(o, "railingMaterial");
    bool dark = SAME(style, "metal") || SAME(style, "glass") || SAME(style, "cable");
    return dark && !is(o, "kind", "porch") ? "metal-black" : "trim-white";
}
static void deck_infill(Scene *s, Json *o, V a, V b, double base, double top, const char *style) {
    double len = dist(a, b);
    if (len < 1 || top - base <= 6.5)
        return;
    V u = unit(sub(b, a));
    if (SAME(style, "glass")) {
        Scene pane = *s;
        if (s->glass)
            pane.triangle = s->glass;
        beam(&pane, add(a, mul(u, .5)), sub(b, mul(u, .5)), .5, base + 4, top - 2.5,
             plan_color(s->lib, s->plan, "glass-clear", 0xafcdda));
        return;
    }
    if (SAME(style, "cable")) {
        uint32_t steel = plan_color(s->lib, s->plan, "metal-stainless", 0xc9ccce);
        for (int i = 0; i < 100; i++) {
            double z = base + 7.5 + 3 * i;
            if (z >= top - 3)
                break;
            beam(s, a, b, .25, z, z + .25, steel);
        }
        return;
    }
    bool metal = SAME(style, "metal");
    uint32_t paint =
        surface_finish(s, o, "balusters", metal ? "metal-black" : deck_rail_material(o, style), 0xf3f0e7);
    if (SAME(style, "horizontal")) {
        for (int i = 0; i < 60; i++) {
            double z = base + 6.5 + 5 * i;
            if (z + 3.5 >= top - 2)
                break;
            beam(s, a, b, .75, z, z + 3.5, paint);
        }
        return;
    }
    double size = metal ? .75 : 1.5;
    int n = (int)clamp(round(len / (metal ? 4.5 : 5.5)) - 1, 1, 4096);
    for (int i = 1; i <= n; i++) {
        V c = add(a, mul(u, len * i / (n + 1)));
        beam(s, sub(c, mul(u, size * .5)), add(c, mul(u, size * .5)), size, base + 5, top - 1.5, paint);
    }
}
static void deck_rail_model(Scene *s, RailRun r) {
    double len = dist(r.a, r.b), height = clamp(r.height, 1, 300);
    bool stairs = r.step > .001;
    if (len < .05)
        return;
    Json *o = r.owner;
    V u = unit(sub(r.b, r.a));
    const char *material = deck_rail_material(o, r.style);
    uint32_t frame = surface_finish(s, o, "railing", material, 0xf3f0e7);
    int spans = r.columns ? r.columns - 1 : r.posts + 1;
    double size = r.columns ? 5.5 : 3.5;
    pitched_beam(s, r.a, r.b, r.za + height, r.zb + height, stairs ? 3.5 : 5.5, 1.5, frame);
    if (!stairs && !SAME(r.style, "glass"))
        beam(s, r.a, r.b, 3.5, r.za + 3.5, r.za + 5, frame);
    for (int i = 0; i <= spans; i++) {
        V p = add(r.a, mul(u, len * i / spans));
        if (!stairs && i < spans)
            deck_infill(s, o, add(p, mul(u, size * .5)), add(p, mul(u, len / spans - size * .5)), r.za,
                        r.za + height, r.style);
        if (r.columns || (!i && !r.start) || (i == spans && !r.end))
            continue;
        double base = i == spans ? r.zb : r.za;
        beam(s, sub(p, mul(u, size * .5)), add(p, mul(u, size * .5)), size, base - .5, base + height + 1,
             frame);
    }
    bool metal = SAME(r.style, "metal");
    if (!stairs || (!metal && !SAME(r.style, "balusters")))
        return;
    uint32_t paint = surface_finish(s, o, "balusters", metal ? "metal-black" : material, 0xf3f0e7);
    double width = metal ? .75 : 1.5;
    int n = (int)clamp(round(len / (metal ? 4.5 : 5.5)) - 1, 1, 4096);
    for (int i = 1; i <= n; i++) {
        double t = i / (double)(n + 1), d = t * len - 2.25;
        if (d < 1)
            continue;
        V c = add(r.a, mul(u, len * t));
        double base = fmax(r.zb, r.za - (floor(d / 11) + 1) * r.step),
               top = r.za + height + (r.zb - r.za) * t - 1.5;
        if (top > base + 2)
            beam(s, sub(c, mul(u, width * .5)), add(c, mul(u, width * .5)), width, base, top, paint);
    }
}
static void rail_model(Scene *s, RailRun r) {
    Json *o = r.owner;
    if (is(o, "kind", "deck-railing") || is(o, "kind", "deck") || is(o, "kind", "porch")) {
        deck_rail_model(s, r);
        return;
    }
    bool glass = SAME(r.style, "glass"), solid = SAME(r.style, "solid") && !r.wall,
         cable = SAME(r.style, "cable"), spiral = is(o, "type", "spiral");
    double h = clamp(r.height, 1, 300), w = clamp(number(o, "handrailWidth", 2.5), .5, 24),
           depth = clamp(number(o, "handrailHeight", 1.75), .5, h), post = rail_post_width(o),
           picket = clamp(number(o, "balusterWidth", 1.25), .25, 10),
           angle = atan2(r.b.y - r.a.y, r.b.x - r.a.x), len = dist(r.a, r.b);
    uint32_t paint = spiral ? 0x252525 : 0xf5f3eb;
    uint32_t hand = finish(s, o, "rail", 0xb8885a),
             baluster = finish(s, o, "baluster", cable ? 0xc9ccce : paint),
             posts = finish(s, o, "newel", paint),
             panel = finish(s, o, "panel", glass ? 0xafcdda : finish(s, o, "left", paint));
    if (solid) {
        double width = clamp(number(o, "thickness", 4.5), 1, 48);
        rail_panel(s, r, 0, 1, h - 1.5, r.step > 0 ? -10 : 0, width, panel);
        pitched_beam(s, r.a, r.b, r.za + h, r.zb + h, width + 1.5, 1.5, hand);
        return;
    }
    pitched_beam(s, r.a, r.b, r.za + h, r.zb + h, w, depth, hand);
    if (r.wall)
        return;
    double low = (r.guard || is(o, "kind", "railing")) && fabs(r.za - r.zb) < .001 ? 3.5 : 0;
    if (low)
        rail_crossbar(s, r, low, 2.5, 1.5, hand);
    V d = sub(r.b, r.a);
    double dz = r.zb - r.za;
    for (int j = 0; j <= r.posts + 1; j++) {
        double t = (double)j / (r.posts + 1), bottom = r.za + dz * t;
        if (glass && j < r.posts + 1) {
            double gap = (post * .5 + .25) / len, a = t + gap, b = t + 1. / (r.posts + 1) - gap;
            if (b > a) {
                Scene front = *s;
                if (s->glass)
                    front.triangle = s->glass;
                rail_panel(&front, r, a, b, h - depth - 1, fmax(low, 2) + 1, .5, panel);
            }
        }
        if ((j == 0 && !r.start) || (j == r.posts + 1 && !r.end))
            continue;
        V q[4];
        footprint(add(r.a, mul(d, t)), angle, post, post, q);
        double foot = fmax(bottom - (j == 0 ? r.step : 0), lower_rail(r, t));
        if (foot < bottom + h)
            block(s, q, foot, bottom + h + 3, posts, posts);
    }
    if (cable || SAME(r.style, "middle") || SAME(r.style, "horizontal")) {
        double start = fmax(low, 2), span = h - depth - start;
        int n = cable ? (int)clamp(floor(span / 3), 2, 32) : SAME(r.style, "middle") ? 1 : 4;
        double width = cable ? .25 : fmax(.5, w - 1);
        for (int i = 1; i <= n; i++) {
            double ref = start + span * i / (n + 1) + width * .5;
            rail_crossbar(s, r, ref, width, width, cable ? baluster : hand);
        }
    }
    for (int i = 0; i < r.pickets; i++) {
        double t = (i + .5) / r.pickets, z = r.za + dz * t, base = z + low;
        int nearest = (int)round(t * (r.posts + 1));
        bool paired = nearest == 0 ? r.start : nearest == r.posts + 1 ? r.end : true;
        if (paired && fabs(t - (double)nearest / (r.posts + 1)) * len < post * .5 + picket * .5)
            continue;
        if (r.step > .001)
            base = r.za + r.step * floor(t * dz / r.step);
        V q[4];
        footprint(add(r.a, mul(d, t)), angle, picket, picket, q);
        base = fmax(base, lower_rail(r, t));
        if (base < z + h - depth)
            block(s, q, base, z + h - depth, baluster, baluster);
    }
}
static void render_rails(Scene *s, RailList *rails) {
    bool before = s->section_solid;
    s->section_solid = true;
    for (int i = 0; i < rails->n; i++) {
        RailRun r = rails->runs[i];
        if (!r.guard || object_visible(s->plan, r.owner, "stairs", true))
            rail_model(s, r);
    }
    free(rails->runs);
    *rails = (RailList){0};
    s->section_solid = before;
}
static void step_nose(Scene *s, V a, V b, V travel0, double z, double thick, double nose, uint32_t wood) {
    if (nose <= .01)
        return;
    V offset = mul(travel0, -nose), q[4] = {a, b, add(b, offset), add(a, offset)};
    block(s, q, z - thick, z, wood, wood);
}
static void stair_piece(void *ctx, const Tread *t) {
    StairModel *m = ctx;
    Json *o = m->o;
    Scene *s = m->s;
    bool spiral = is(o, "type", "spiral"), solid = !flag(o, "openRisers"),
         closed = !option(o, "openUnderneath", true);
    double z = t->top, h = t->step, thick = clamp(number(o, "treadThickness", 1), .125, 8);
    double w = num(o, "width"), nose = clamp(num(o, "nosing"), 0, 3),
           runner = clamp(num(o, "runnerWidth"), 0, w);
    V a = mul(add(t->front[0], t->front[1]), .5), b = mul(add(t->back[0], t->back[1]), .5),
      axis = unit(sub(b, a)), across = unit(sub(t->front[1], t->front[0]));
    if (t->ramp)
        pitched_beam(s, a, b, z - h, z, w, 4, m->wood);
    else {
        slab(s, t->points, t->count, z, t->landing ? 6 : thick, NULL, m->wood);
        if (!t->landing) {
            step_nose(s, t->front[0], t->front[1], axis, z, thick, nose, m->wood);
            if (solid)
                beam(s, t->front[0], t->front[1], .75, z - h, z - thick, m->side);
            if (t->last || t->last_step) {
                if (!t->last || option(o, "nosingAtTop", true))
                    step_nose(s, t->back[0], t->back[1], axis, z + h, thick, nose, m->wood);
                if (solid && (!t->last || option(o, "riserAtTop", true)))
                    beam(s, t->back[0], t->back[1], .75, z, z + h - thick, m->side);
            }
        }
        if (solid && runner > .01 && !spiral) {
            if (t->landing) {
                V inset[32];
                if (t->count <= COUNT(inset) &&
                    offset_ring(t->points, t->count, fmax(0, (w - runner) * .5), inset))
                    slab(s, inset, t->count, z + .25, .25, NULL, m->carpet);
            } else {
                V shift = mul(axis, -nose), center = option(o, "runnerTucked", true) ? a : add(a, shift);
                beam(s, add(a, shift), b, runner, z, z + .25, m->carpet);
                V side = mul(across, runner * .5);
                center = sub(center, mul(axis, .5));
                beam(s, sub(center, side), add(center, side), .25, z - h, z + .25, m->carpet);
            }
        }
    }
    if (spiral)
        return;
    if (t->landing) {
        if (is(o, "type", "landing"))
            for (int i = 0; i < t->count; i++) {
                V q[4];
                footprint(add(t->points[i], mul(unit(sub(xy(o), t->points[i])), 3)), num(o, "rotation"), 3.5,
                          3.5, q);
                block(s, q, m->base, z - 6, m->trim, m->trim);
            }
        if (closed)
            for (int i = 0; i < t->count; i++)
                beam(s, t->points[i], t->points[(i + 1) % t->count], 1, m->base, z - 6, m->trim);
        return;
    }
    bool center = t->flight && is(o, "stringers", "center");
    double above = number(o, "stringerAbove", 2), below = number(o, "stringerBelow", 11);
    if (center)
        pitched_beam(s, a, b, z - h - thick, z - thick, 3.5, below, m->trim);
    for (int i = 0; i < 2; i++) {
        V start = t->front[i], end = t->back[i];
        if (dist(start, end) < .01)
            continue;
        V inward = mul(across, i ? -1 : 1);
        double departure = t->ramp ? z - h : z, arrival = departure + h;
        if (!center) {
            if (is(o, "stringers", "open") && t->flight) {
                V x = add(start, inward), y = add(end, inward);
                quad(s, xyz(x, z - thick), xyz(y, z - thick), xyz(y, z - thick - fmax(2, below - h)),
                     xyz(x, z - thick - below), m->trim);
                pitched_beam(s, x, y, z - thick - h, z - thick, 1.5, fmax(2, below - h), m->trim);
                beam(s, x, y, 1.5, z - h - thick, z - thick, m->trim);
            } else {
                pitched_beam(s, start, end, departure + above, arrival + above, 1.5, above + below, m->trim);
            }
        }
        if (closed) {
            V inset = mul(inward, num(o, "skirtInset"));
            start = add(start, inset);
            end = add(end, inset);
            quad(s, xyz(start, m->base), xyz(end, m->base), xyz(end, arrival - thick),
                 xyz(start, departure - thick), m->trim);
        }
    }
}

static void deck_gate(Scene *s, Json *owner, DeckPart *part, uint32_t frame) {
    V hinge[2], latch[2];
    int n = gate_leaves(part, hinge, latch);
    const char *style = text(get(owner, "deckRail"), "style");
    for (int i = 0; i < n; i++) {
        V a = hinge[i], b = latch[i], u = unit(sub(b, a));
        double top = part->z, base = top - part->depth;
        V left = add(a, mul(u, 3.5)), right = sub(b, mul(u, 3.5));
        beam(s, a, left, 3.5, base, top, frame);
        beam(s, b, right, 3.5, base, top, frame);
        beam(s, left, right, 3.5, top - 3.5, top, frame);
        beam(s, left, right, 3.5, base, base + 3.5, frame);
        pitched_beam(s, left, right, base + 5.5, top - 3.5, 3.5, 3, frame);
        deck_infill(s, owner, left, right, base, top, SAME(style, "glass") ? "balusters" : style);
        beam(s, sub(b, mul(u, 2.75)), sub(b, mul(u, 1.25)), 4.25, top - 9, top - 6, 0x343333);
    }
}
// A stringer has a sloping lower edge and level seats under the treads.
// Clip the body at grade so the foot rests on the landing.
static void deck_stringer(Scene *s, const DeckPart *part, double grade, uint32_t wood) {
    const V *q = part->q;
    V a = mul(add(q[0], q[3]), .5), b = mul(add(q[1], q[2]), .5), u = unit(sub(b, a));
    int n = (int)clamp(round(part->length / 11), 1, 512);
    double rise = -part->slope / n, h = part->z - grade;
    if (rise <= .01 || h <= 0)
        return;
    double len = h * 11 / rise, low = fmax(0, (h - part->depth) * 11 / rise);
    V mid = add(a, mul(u, low)), end = add(a, mul(u, len));
    double depth = fmin(part->depth, h);
    pitched_beam(s, a, mid, part->z, grade + depth, 1.5, depth, wood);
    tapered_beam(s, mid, end, grade + depth, grade, 1.5, depth, 0, wood);
    for (int i = 0; i < n; i++) {
        double top = part->z - i * rise;
        V start = add(a, mul(u, 11 * i));
        tapered_beam(s, start, add(start, mul(u, 11)), top, top, 1.5, 0, rise, wood);
    }
}
static void deck_model(Scene *s, Deck d) {
    bool before = s->section_solid;
    s->section_solid = true;
    uint32_t wood = surface_finish(s, d.owner, "framing", "lumber-treated", 0xb79468),
             trim = surface_finish(s, d.owner, "trim", "trim-white", 0xf4f1e8);
    uint32_t surface0 =
        d.surface_slot ? surface_finish(s, d.owner, d.surface_slot, d.material, d.slab ? 0xb6b3ad : 0xb68e62)
                       : trim;
    uint32_t concrete = d.slab && !d.patio ? surface_finish(s, d.owner, "slab", "concrete", 0xaca99f)
                                           : plan_color(s->lib, s->plan, "concrete", 0xaca99f);
    if (d.slab && d.n >= 3 && !s->framing) {
        if (!d.patio)
            slab(s, d.outline, d.n, d.top - .5, d.thickness - .5, NULL, concrete);
        slab(s, d.outline, d.n, d.top, d.patio ? d.thickness : .5, NULL, surface0);
    }
    for (int i = 0; i < d.used; i++) {
        DeckPart *part = d.parts + i;
        V *q = part->q;
        double top = part->z, depth = part->depth;
        if (part->type == DK_JOINT || depth <= 0)
            continue;
        uint32_t rgb = wood;
        switch (part->type) {
        case DK_PLANK:
        case DK_BORDER:
        case DK_STEP:
            if (s->framing)
                continue;
            rgb = surface0;
            break;
        case DK_STEP_BLOCK:
        case DK_PAD:
            if (s->framing)
                continue;
            rgb = concrete;
            break;
        case DK_STRINGER:
            deck_stringer(s, part, d.grade, wood);
            continue;
        case DK_RIM:
            if (!s->framing) {
                V off = mul(unit(sub(q[0], q[3])), .375);
                beam(s, add(q[0], off), add(q[1], off), .75, top - depth - .5, top,
                     surface_finish(s, d.owner, "fascia", d.material, surface0));
            }
            break;
        case DK_GATE:
            if (!s->framing)
                deck_gate(s, d.owner, part,
                          surface_finish(s, d.owner, "railing",
                                         deck_rail_material(d.owner, text(get(d.owner, "deckRail"), "style")),
                                         trim));
            continue;
        case DK_SKIRT:
            if (s->framing)
                continue;
            rgb = surface_finish(s, d.owner, "skirt", d.porch ? "trim-white" : "lumber-treated", trim);
            break;
        case DK_LINTEL:
            rgb = finish(s, d.owner, "beam", trim);
            break;
        case DK_COLUMN:
            rgb = finish(s, d.owner, "posts", trim);
            break;
        case DK_FOOT: {
            V center = mul(add(q[0], q[2]), .5), ring[20];
            for (int j = 0; j < COUNT(ring); j++)
                ring[j] = add(center, rotate(v(8, 0), j * 2 * PI / COUNT(ring)));
            slab(s, ring, COUNT(ring), top, depth, NULL, concrete);
            continue;
        }
        case DK_BEAM: {
            for (int j = 0; j < d.plies; j++) {
                V start = add(q[0], mul(sub(q[3], q[0]), (j + .5) / d.plies));
                beam(s, start, add(start, sub(q[1], q[0])), 1.49, top - depth, top, wood);
            }
            continue;
        }
        default:
            break;
        }
        if (fabs(part->slope) > .001) {
            V a = mul(add(q[0], q[3]), .5), b = mul(add(q[1], q[2]), .5);
            pitched_beam(s, a, b, top, top + part->slope, dist(q[0], q[3]), depth, rgb);
        } else
            block(s, q, top - depth, top, rgb, rgb);
    }
    if (!s->framing)
        render_rails(s, &d.rails);
    free_deck(&d);
    s->section_solid = before;
}
static void extras(Scene *s, Json *l, const Faces *f) {
    Json *p = s->plan;
    double base = num(l, "elevation");
    const char *sets[] = {"roofPlanes", "decks", "beams", "mepRuns", "stairs"};
    const char *layers[] = {"roof", "decks", "beams", "plumbing", "stairs"};
    for (int k = 0; k < COUNT(sets); k++) {
        if ((s->omit_roofs && k == 0) || (s->framing && k != 1 && k != 2))
            continue;
        s->section_solid = k != 3;
        Json *a = get(p, sets[k]);
        EACH (a, i) {
            Json *o = at(a, i);
            bool duct = strstr(text(o, "kind"), "duct") != NULL;
            if (!object_visible(p, o, duct ? "hvac" : layers[k], true))
                continue;
            if (!is(o, "levelId", id(l)))
                continue;
            scene_part(s, o, duct ? "hvac" : layers[k]);
            if (k == 1) {
                deck_model(s, deck_layout(p, o, NULL, -1));
                continue;
            }
            if (k == 0) {
                Json *pts = get(o, "outline");
                int n = count(pts);
                V *q = resize(NULL, (size_t)n * sizeof *q);
                EACH (pts, j)
                    q[j] = xy(at(pts, j));
                uint32_t rgb =
                    finish(s, o, "surface", plan_color(s->lib, s->plan, text(o, "material"), 0x635651));
                Json *cuts = stack_roof_cuts(s, o, roof_openings(o));
                surface(s, q, n, base + num(o, "height"), number(o, "thickness", 4), o, rgb, cuts);
                drop(cuts);
                free(q);
            } else if (k == 2) {
                double top = base + beam_top(s->lib, p, l, f, o);
                bool wrap = is(o, "material", "drywall") && !s->framing;
                int boards = wrap || !beam_size(o) ? 1 : (int)clamp(round(num(o, "plies")), 1, 8);
                V normal = perp(unit(vec(o)));
                double width = num(o, "width") / boards;
                uint32_t rgb = finish(s, o, "body",
                                      plan_color(s->lib, s->plan, wrap ? "paint-ceiling" : "lumber-spf",
                                                 wrap ? 0xfffcf5 : 0xd4b282));
                for (int k0 = 0; k0 < boards; k0++) {
                    V shift = mul(normal, width * (k0 + .5 - boards * .5));
                    beam(s, add(pt(o, "a"), shift), add(pt(o, "b"), shift), width, top - num(o, "depth"), top,
                         rgb);
                }
            } else if (k == 3) {
                run_model(s, o, s->xray);
            } else {
                StairModel model0 = {
                    s,
                    o,
                    finish(s, o, "tread", finish(s, o, "treads", is(o, "type", "ramp") ? 0xadaaa5 : 0xb8885a)),
                    finish(s, o, "riser", finish(s, o, "risers", 0xf5efe4)),
                    finish(s, o, "stringer", 0xf5f3eb),
                    finish(s, o, "runner", 0x99958c),
                    base};
                StairLayout stairs = stair_layout(p, o, stair_piece, &model0);
                RailList rails = {0};
                stair_rails(p, o, &rails);
                render_rails(s, &rails);
                if (is(o, "type", "spiral")) {
                    V q[24];
                    for (int j = 0; j < 24; j++)
                        q[j] = add(xy(o), rotate(v(number(o, "innerRadius", 2.25), 0), 2 * PI * j / 24));
                    slab(s, q, 24, stairs.base + stairs.rise, stairs.rise, NULL, 0x696966);
                }
            }
        }
    }
    s->section_solid = false;
}
void span_axis(const Room *room, V axis, double *lo, double *hi) {
    *lo = *hi = dot(room->p[0], axis);
    for (int i = 1; i < room->n; i++) {
        double a = dot(room->p[i], axis);
        *lo = fmin(*lo, a);
        *hi = fmax(*hi, a);
    }
}
static V ceiling_axis(const Room *room, Json *c) {
    V axis = v(1, 0);
    double length0 = 0;
    for (int i = 0; i < room->n; i++) {
        V e = sub(room->p[(i + 1) % room->n], room->p[i]);
        if (length(e) > length0 + .000001) {
            axis = unit(e);
            length0 = length(e);
        }
    }
    if (fabs(axis.x) < fabs(axis.y) - 1e-9)
        axis = perp(axis);
    V size = room_dimensions(room);
    if (is(c, "direction", "y") || (!is(c, "direction", "x") && size.y > size.x + .000001))
        axis = perp(axis);
    axis = perp(axis);
    return axis.x + axis.y < 0 ? mul(axis, -1) : axis;
}

V rise_axis(const Room *r, Json *c, const Faces *f, bool vault) {
    V axis = ceiling_axis(r, c);
    if (!vault)
        return axis;
    double low = 0, high = 0;
    double lo, hi;
    span_axis(r, axis, &lo, &hi);
    for (int k = 0; k < r->n; k++) {
        Stretch e = f->edge[r->edges[k] / 2];
        if (e.left >= 0 && e.right >= 0)
            continue;
        double a = dot(e.a, axis), b = dot(e.b, axis), tolerance = num(e.wall, "thickness") * .5 + 2;
        if (fabs(a - lo) <= tolerance && fabs(b - lo) <= tolerance)
            low += dist(e.a, e.b);
        if (fabs(a - hi) <= tolerance && fabs(b - hi) <= tolerance)
            high += dist(e.a, e.b);
    }
    return ((high > low + .01) != flag(c, "flip")) ? mul(axis, -1) : axis;
}
/* Local vertical coordinates are measured from the level datum. A room can
   raise or lower its finished floor independently of adjacent rooms. */
double room_offset(Json *p, Json *level, const Faces *faces, V pos) {
    int i = room_at(faces, pos);
    if (i < 0)
        return 0;
    Json *tag = faces->room[i].tag, *foundation = get(p, "foundation");
    if (is_platform(p, tag))
        return platform_height(p, tag);
    double z = room_floor_offset(tag);
    if (level == site_floor(p) && flag(foundation, "built") && SAME(room_kind((Library){0}, p, tag), "garage"))
        z -= number(foundation, "garageDrop", 4);
    return z;
}
double ceiling_at(Library lib, Json *p, Json *level, const Faces *faces, V pos, double *floor) {
    int i = room_at(faces, pos);
    if (floor)
        *floor = room_offset(p, level, faces, pos);
    if (i < 0)
        return number(level, "height", 96);
    Room *r = faces->room + i;
    Json *c = get(r->tag, "ceiling"), *levels = get(p, "levels");
    bool cathedral = is(c, "type", "cathedral"), vault = is(c, "type", "vaulted");
    double z = ceiling_base(faces, i, num(level, "height")), base = num(level, "elevation"), cap = INFINITY;
    EACH (levels, k)
        if (at(levels, k) == level && k + 1 < count(levels)) {
            Json *above = at(levels, k + 1);
            Faces upper = detect(p, id(above));
            int j = room_at(&upper, pos);
            if (j >= 0 && !SAME(room_kind(lib, p, upper.room[j].tag), "open-below"))
                cap = num(above, "elevation") - base - num(above, "floorThickness") +
                      room_floor_offset(upper.room[j].tag);
            free_faces(&upper);
            break;
        }
    if (cathedral || vault) {
        bool follow = cathedral && option(c, "followRoof", true);
        double roof = INFINITY;
        Json *planes = get(p, "roofPlanes");
        EACH (planes, j) {
            Json *o = at(planes, j);
            if (!is(o, "levelId", id(level)) || get(o, "dormerId") || get(o, "returnOf") ||
                !in_outline(get(o, "outline"), pos))
                continue;
            roof = fmin(roof, roof_z(o, pos) - num(o, "thickness") - base);
        }
        if (follow) {
            Json *a = get(p, "ceilingPlanes");
            EACH (a, j) {
                Json *o = at(a, j);
                if (!is(o, "levelId", id(level)))
                    continue;
                V q[4], grown[4];
                ceiling_corners(o, q);
                if (inside(pos, offset_ring(q, 4, -12, grown) ? grown : q, 4))
                    roof = fmin(roof, num(o, "height") +
                                          dot(sub(pos, q[0]), unit(pt(o, "up"))) * num(o, "pitch") / 12);
            }
        }
        if (!follow || !isfinite(roof)) {
            V axis = rise_axis(r, c, faces, vault);
            double lo, hi;
            span_axis(r, axis, &lo, &hi);
            double x = dot(pos, axis), run = cathedral ? fmin(x - lo, hi - x) : x - lo;
            z += run * clamp(number(c, "pitch", 6), 0, 120) / 12;
        } else
            z = roof;
        z = fmin(z, roof);
    }
    return fmin(z, cap) - fmax(0, number(c, "finish", .5) - .5);
}

static Json *ring_points(const V *q, int n) {
    Json *ring = node(ARRAY);
    for (int i = 0; i < n; i++)
        push(ring, point(q[i]));
    return ring;
}
bool overlaps_room(const Room *room, const V *q, int n) {
    if (n < 3 || n > 2048)
        return false;
    if (inside(room->label, q, n))
        return true;
    for (int i = 0; i < n; i++)
        if (inside(q[i], room->p, room->n))
            return true;
    for (int i = 0; i < room->n; i++)
        if (inside(room->p[i], q, n))
            return true;
    for (int i = 0; i < room->n; i++) {
        V a = room->p[i], u = sub(room->p[(i + 1) % room->n], a);
        for (int j = 0; j < n; j++) {
            V b = q[j], w = sub(q[(j + 1) % n], b);
            double det = cross(u, w);
            if (fabs(det) < 1e-9)
                continue;
            double t = cross(sub(b, a), w) / det, r = cross(sub(b, a), u) / det;
            if (t > 0 && t < 1 && r > 0 && r < 1)
                return true;
        }
    }
    return false;
}
static void add_zone(Envelope *e, Json *zones, Json *ring, double height, V gradient) {
    if (e->n >= MAX_PLANES - 2) {
        drop(ring);
        return;
    }
    if (ring)
        push(zones, ring);
    e->planes[e->n++] = (HeightPlane){gradient, height, ring ? count(zones) : 0};
}
static double coffer_beams(Scene *s, const Room *room, Json *c, V *inset, double z, double width, double depth,
                           uint32_t rgb, Json *holes) {
    int cap = room->n * 2 + 8;
    V *a = resize(NULL, (size_t)cap * sizeof(V)), *b = resize(NULL, (size_t)cap * sizeof(V));
    V axis = ceiling_axis(room, c);
    double grid = 0;
    double spacing = clamp(number(c, "cofferSpacing", 48), 4, 1200);
    Json *cuts = holes ? copy(holes) : node(ARRAY);
    for (int k = 0; k < 2; k++) {
        double lo, hi;
        span_axis(room, axis, &lo, &hi);
        int divisions = (int)clamp(round((hi - lo) / spacing), 1, 40);
        for (int j = 1; j < divisions; j++) {
            double x = lo + (hi - lo) * j / divisions;
            int n = clip_polygon(inset, room->n, axis, x - width / 2, a, cap);
            n = clip_polygon(a, n, mul(axis, -1), -x - width / 2, b, cap);
            if (n >= 3) {
                if (s)
                    surface(s, b, n, z, depth, NULL, rgb, k ? cuts : holes);
                else
                    grid += fmax(0, cut_sheet(NULL, b, n, 0, 0, NULL, 0, holes)) / width;
                if (!k && n < 256)
                    push(cuts, ring_points(b, n));
            }
        }
        axis = perp(axis);
    }
    drop(cuts);
    free(a);
    free(b);
    return grid;
}
static void detailed_ceiling(Scene *s, const Room *room, Json *c, double z, double thick, bool under,
                             uint32_t rgb, Json *holes, RoomMeasure *measure) {
    bool tray = is(c, "type", "tray");
    double width = clamp(number(c, tray ? "trayInset" : "beamWidth", tray ? 18 : 6), .1, 1200);
    double rise = clamp(number(c, tray ? "trayRise" : "beamDepth", tray ? 12 : 6), .1, 1200);
    double top = z + (tray && option(c, "trayRecess", true) && !under ? rise : 0), lower = top - rise;
    int n = room->n;
    V *band = resize(NULL, (size_t)n * sizeof(V)), *center = resize(NULL, (size_t)n * sizeof(V));
    if (measure) {
        if (measure->ceiling > 0 && offset_ring(room->p, n, width, band)) {
            double perimeter = 0;
            for (int k = 0; k < n; k++)
                perimeter += dist(band[k], band[(k + 1) % n]);
            if (tray) {
                if (is(c, "traySides", "sloped") && offset_ring(room->p, n, width + rise, center)) {
                    double band_area = fabs(ring_area(band, n)) - fabs(ring_area(center, n));
                    measure->board += fmax(0, band_area) * (sqrt(2.) - 1.);
                } else {
                    measure->board += perimeter * rise;
                    if (flag(c, "trayCrown"))
                        measure->crown = perimeter;
                }
            } else {
                double grid = coffer_beams(NULL, room, c, band, top, width, rise, rgb, holes);
                measure->board += rise * (perimeter + 2 * grid);
                measure->beams = grid + perimeter;
            }
        }
    } else if (!offset_ring(room->p, n, width, band)) {
        surface(s, room->p, n, z + thick, thick, NULL, rgb, holes);
    } else {
        if (!tray || !is(c, "traySides", "sloped") || !offset_ring(room->p, n, width + rise, center))
            memcpy(center, band, (size_t)n * sizeof(V));
        Json *cut = holes ? copy(holes) : node(ARRAY);
        push(cut, ring_points(band, n));
        surface(s, room->p, n, tray ? lower + thick : top, tray ? thick : rise, NULL, rgb, cut);
        drop(cut);
        if (tray)
            for (int i = 0; i < n; i++) {
                int j = (i + 1) % n;
                quad(s, xyz(band[i], lower), xyz(band[j], lower), xyz(center[j], top), xyz(center[i], top),
                     rgb);
                if (flag(c, "trayCrown"))
                    beam(s, center[i], center[j], 2, top - 3, top, rgb);
            }
        surface(s, center, n, top + thick, thick, NULL, rgb, holes);
        if (!tray)
            coffer_beams(s, room, c, band, top, width, rise, rgb, holes);
    }
    free(band);
    free(center);
}
static void ceiling_model(Scene *s, Json *l, const Faces *faces, int index, Faces *upper, Json *next,
                          Json *holes, Profiles *rises, bool emit, RoomMeasure *measure) {
    const Room *room = faces->room + index;
    Json *tag = room->tag, *c = get(tag, "ceiling"), *p = s->plan;
    const char *kind = room_kind(s->lib, p, tag);
    if (is(c, "type", "none") || SAME(kind, "exterior") || SAME(kind, "attic") || room->n < 3)
        return;
    double base = num(l, "elevation"), z = base + ceiling_base(faces, index, num(l, "height"));
    double thickness = clamp(number(c, "finish", .5), .01, 120);
    if (measure) {
        double area = cut_sheet(NULL, room->p, room->n, 0, 0, NULL, 0, holes);
        measure->board = measure->ceiling = area < 0 ? room->area : area;
    }
    uint32_t rgb = measure ? 0 : finish(s, tag, "ceiling", 0xfffcf5);
    Envelope e = {.measure = measure,
                  .holes = count(holes),
                  .low = z,
                  .room = room,
                  .faces = faces,
                  .level = base,
                  .emit = emit,
                  .rises = (is(c, "type", "cathedral") || is(c, "type", "vaulted")) ? rises : NULL};
    Json *zones = holes ? copy(holes) : node(ARRAY);
    double underside = num(next, "elevation") - num(next, "floorThickness");
    for (int i = 0; i < upper->n && e.n < MAX_PLANES - 2; i++) {
        Room *r = upper->room + i;
        if (SAME(room_kind(s->lib, p, r->tag), "open-below") || !overlaps_room(room, r->p, r->n))
            continue;
        double h = underside + room_floor_offset(r->tag);
        add_zone(&e, zones, ring_points(r->p, r->n), h, v(0, 0));
        e.low = fmin(e.low, h);
    }
    int caps = e.n;
    if (emit && s->cut_only && !is(c, "type", "cathedral") && !is(c, "type", "vaulted")) {
        // Show finish below the ceiling line and joists where the next floor
        // does not cover the room. Only the cut plane receives these faces.
        Triangle saved = s->triangle;
        s->triangle = s->cut_only;
        surface(s, room->p, room->n, e.low, thickness, NULL, rgb, holes);
        double joist = joist_stock(p, l, true)->depth;
        if (joist > thickness)
            surface(s, room->p, room->n, z + joist, joist - thickness, NULL, rgb, zones);
        s->triangle = saved;
    }
    if (measure)
        measure->peak = e.low - base;
    if (is(c, "type", "tray") || is(c, "type", "coffered")) {
        if (measure && is(c, "type", "tray") && option(c, "trayRecess", true) && !caps)
            measure->peak += number(c, "trayRise", 12);
        detailed_ceiling(s, room, c, e.low, thickness, caps > 0, rgb, holes, measure);
        drop(zones);
        return;
    }
    bool cathedral = is(c, "type", "cathedral"), vault = is(c, "type", "vaulted");
    if (!cathedral && !vault && e.low >= z - .001) {
        if (emit)
            surface(s, room->p, room->n, z + thickness, thickness, NULL, rgb, holes);
        drop(zones);
        return;
    }
    if (cathedral || vault) {
        Json *roofs = get(p, "roofPlanes");
        EACH (roofs, i) {
            Json *r = at(roofs, i), *ring = get(r, "outline");
            int n = count(ring);
            if (!is(r, "levelId", id(l)) || n < 3 || n > 2048 || !get(r, "baseA") || !get(r, "up"))
                continue;
            V *q = resize(NULL, sizeof(V) * (size_t)n);
            for (int j = 0; j < n; j++)
                q[j] = xy(at(ring, j));
            if (overlaps_room(room, q, n))
                add_zone(&e, zones, copy(ring), roof_z(r, v(0, 0)) - num(r, "thickness"),
                         mul(pt(r, "up"), num(r, "pitch") / 12));
            free(q);
            if (e.n >= MAX_PLANES - 2)
                break;
        }
        bool follow = cathedral && option(c, "followRoof", true);
        if (follow) {
            Json *planes = get(p, "ceilingPlanes");
            EACH (planes, i) {
                Json *o = at(planes, i);
                if (!is(o, "levelId", id(l)))
                    continue;
                V q[4], grown[4];
                ceiling_corners(o, q);
                if (!overlaps_room(room, q, 4))
                    continue;
                V g = mul(unit(pt(o, "up")), num(o, "pitch") / 12);
                add_zone(&e, zones, ring_points(offset_ring(q, 4, -12, grown) ? grown : q, 4),
                         base + num(o, "height") - dot(g, q[0]), g);
                if (e.n >= MAX_PLANES - 2)
                    break;
            }
        }
        if (!follow || e.n == caps) {
            V axis = rise_axis(room, c, faces, vault);
            double start, end;
            span_axis(room, axis, &start, &end);
            double pitch = clamp(number(c, "pitch", 6), 0, 120) / 12;
            e.planes[e.n++] = (HeightPlane){mul(axis, pitch), z - pitch * start, 0};
            if (cathedral)
                e.planes[e.n++] = (HeightPlane){mul(axis, -pitch), z + pitch * end, 0};
        }
    } else
        add_zone(&e, zones, NULL, z, v(0, 0));
    if (measure)
        measure->board = 0;
    if (sweep_sheet(s, room->p, room->n, z, thickness, NULL, rgb, zones, &e) < 0) {
        if (emit)
            surface(s, room->p, room->n, e.low + thickness, thickness, NULL, rgb, holes);
        if (measure)
            measure->board = measure->ceiling;
    }
    drop(zones);
}

double ceiling_peak(Library lib, Json *p, int level, const Faces *rooms, int index) {
    Json *l = at(get(p, "levels"), level), *next = at(get(p, "levels"), level + 1);
    if (!l || index < 0 || index >= rooms->n)
        return 0;
    Scene s = {.lib = lib, .plan = p, .level = l, .faces = rooms, .room = index};
    Faces upper = next ? detect(p, id(next)) : (Faces){0};
    RoomMeasure m = {0};
    ceiling_model(&s, l, rooms, index, &upper, next, NULL, NULL, false, &m);
    free_faces(&upper);
    return m.peak;
}
RoomMeasure *measure_rooms(Library lib, Json *p, int index, const Faces *rooms) {
    if (!rooms->n)
        return NULL;
    Json *levels = get(p, "levels"), *l = at(levels, index), *next = at(levels, index + 1);
    Scene scene = {.lib = lib, .plan = p, .level = l, .faces = rooms};
    Faces upper = next ? detect(p, id(next)) : (Faces){0};
    Json *below = stair_openings(p, index), *above = stair_openings(p, index + 1);
    chimney_list(&scene);
    stack_holes(&scene, &below, &above);
    free(scene.stacks);
    scene.stacks = NULL;
    scene.nstacks = 0;
    for (int j = 0; j < upper.n; j++) {
        Room *r = upper.room + j;
        if (SAME(room_kind(lib, p, r->tag), "open-below")) {
            if (!above)
                above = node(ARRAY);
            push(above, ring_points(r->p, r->n));
        }
    }
    RoomMeasure *measures = resize(NULL, sizeof(*measures) * (size_t)rooms->n);
    for (int j = 0; j < rooms->n; j++) {
        const Room *r = rooms->room + j;
        RoomMeasure *m = measures + j;
        *m = (RoomMeasure){0};
        if (r->n < 3)
            continue;
        double a = cut_sheet(NULL, r->p, r->n, 0, 0, NULL, 0, below);
        m->floor = a >= 0 ? a : r->area;
        scene.room = j;
        ceiling_model(&scene, l, rooms, j, &upper, next, above, NULL, false, m);
    }
    free_faces(&upper);
    drop(below);
    drop(above);
    return measures;
}

Profiles build_wall_profiles(Library lib, Json *p, int index, const Faces *f) {
    Profiles values = {0};
    Scene scene = {.plan = p, .lib = lib};
    Json *levels = get(p, "levels"), *l = at(levels, index), *next = at(levels, index + 1);
    Faces upper = {0};
    bool checked = false;
    for (int i = 0; i < f->n; i++) {
        Json *c = get(f->room[i].tag, "ceiling");
        if (!is(c, "type", "cathedral") && !is(c, "type", "vaulted"))
            continue;
        if (!checked && next) {
            upper = detect(p, id(next));
            checked = true;
        }
        ceiling_model(&scene, l, f, i, &upper, next, NULL, &values, false, NULL);
    }
    free_faces(&upper);
    roof_profiles(p, index, f, &values);
    if (values.n)
        qsort(values.items, (size_t)values.n, sizeof(Rise), wall_order);
    return values;
}
static void slab_model(Scene *s, Json *o, double base, Json *added_cuts) {
    Json *pts = get(o, "pts"), *f = get(o, "footing");
    int n = count(pts);
    if (flag(o, "hole") || n < 3 || n > 2048)
        return;
    double thick = clamp(number(o, "thickness", 4), .01, 12000), z = base + num(o, "top");
    V *q = resize(NULL, sizeof(V) * (size_t)n * 4), *outer = q + n, *inner = outer + n, *taper = inner + n;
    EACH (pts, i)
        q[i] = xy(at(pts, i));
    uint32_t rgb = finish(s, added_cuts ? get(s->plan, "foundation") : o, "surface", 0xc4c1b8);
    Json *holes = slab_cuts(s->plan, o);
    EACH (added_cuts, i)
        push(holes, copy(at(added_cuts, i)));
    surface(s, q, n, z, thick, NULL, rgb, holes);
    drop(holes);
    double d = num(f, "depth") - thick;
    if (d > 0 && num(f, "width") > 0 && visible(s->plan, "footings", true)) {
        if (!offset_ring(q, n, -num(f, "offset"), outer))
            memcpy(outer, q, (size_t)n * sizeof(V));
        bool cut = offset_ring(q, n, num(f, "width") - num(f, "offset"), inner);
        Json *voids = node(ARRAY);
        if (cut)
            push(voids, ring_points(inner, n));
        surface(s, outer, n, z - thick, d, NULL, rgb, voids);
        drop(voids);
        double cw = num(f, "chamferWidth"), ch = clamp(num(f, "chamferHeight"), 0, d);
        if (cut && cw > .01 && ch > .01 && offset_ring(inner, n, cw, taper)) {
            for (int i = 0; i < n; i++) {
                int j = (i + 1) % n;
                quad(s, xyz(inner[i], z - thick - ch), xyz(inner[j], z - thick - ch), xyz(taper[j], z - thick),
                     xyz(taper[i], z - thick), rgb);
            }
        }
    }
    free(q);
}
/* The floor elevation denotes the walking surface. A raised finish builds up
   from the original subfloor. A sunken platform drops the structure too. */
static void room_platform(Scene *s, Room *r, Json *holes, double top, bool upper, bool slab0, bool garage) {
    double base = num(s->level, "elevation"), below = fmin(top, base);
    double thickness = fmax(.125, number(get(r->tag, "structure"), "floorFinish", .75));
    double bottom = below - number(s->level, "floorThickness", 12);
    uint32_t finish0 = finish(s, r->tag, "floor", garage ? 0xbcbab2 : 0xd7b88f);
    if (garage || slab0) {
        double depth = number(get(s->plan, "foundation"), "slabThickness", 4);
        if (!garage && top >= base - .001)
            depth = .0625;
        surface(s, r->p, r->n, top, top - below + depth, NULL, finish0, holes);
    } else if (!upper)
        surface(s, r->p, r->n, top, top - below + 4, NULL, finish0, holes);
    else {
        double joist_top = below - (top > base ? .75 : thickness);
        if (joist_top > bottom + .01) {
            uint32_t lumber = surface_finish(s, r->tag, "structure", "floor-structure", 0xd9c09a);
            surface(s, r->p, r->n, joist_top, joist_top - bottom, NULL, lumber, holes);
        }
        surface(s, r->p, r->n, top, top - joist_top, NULL, finish0, holes);
    }
    double wall_bottom = upper ? base - num(s->level, "floorThickness") : base;
    if (!r->edges || top >= wall_bottom - .01)
        return;
    for (int j = 0; j < r->n; j++) {
        Stretch edge = s->faces->edge[r->edges[j] / 2];
        Json *wall = edge.wall;
        V a = r->p[j], b = r->p[(j + 1) % r->n];
        if (dist(a, b) < .01 || !object_visible(s->plan, wall, "walls", true))
            continue;
        bool divider =
            is(wall, "kind", "divider") || is(wall, "kind", "railing") || is(wall, "kind", "deck-railing");
        char slot[128];
        face_slot(s->faces, wall, edge.left == s->room, s->room, slot);
        uint32_t mat = divider ? finish0 : finish(s, wall, slot, 0xf4f0e6);
        quad(s, xyz(a, top), xyz(b, top), xyz(b, wall_bottom), xyz(a, wall_bottom), mat);
    }
}
static void foundation_objects(Scene *s, Json *l, Faces *rooms) {
    Json *p = s->plan, *f = get(p, "foundation");
    double base = num(l, "elevation");
    Json *slabs = get(p, "slabs"), *piers = get(p, "piers");
    if (!s->framing) {
        EACH (slabs, i) {
            Json *o = at(slabs, i);
            if (is(o, "levelId", id(l)) && object_visible(p, o, "slabs", true)) {
                scene_part(s, o, "slabs");
                slab_model(s, o, base, NULL);
            }
        }
        EACH (piers, i) {
            Json *o = at(piers, i);
            if (!is(o, "levelId", id(l)) || !object_visible(p, o, "footings", true))
                continue;
            scene_part(s, o, "footings");
            V q[32];
            int n = pier_outline(o, q);
            surface(s, q, n, base + num(o, "top"), number(o, "height", is(o, "shape", "square") ? 8 : 24), NULL,
                    finish(s, o, "body", finish(s, o, "surface", 0xbcbab2)), NULL);
        }
    }
    if (!flag(f, "built") || !object_visible(p, f, "foundation", true))
        return;
    scene_part(s, f, "foundation");
    if (is(f, "type", "slab") && !s->framing && l == site_floor(p)) {
        Json *layout = foundation_layout(p), *rings = get(layout, "loops"), *garages = node(ARRAY);
        for (int i = 0; i < rooms->n; i++) {
            Room *r = rooms->room + i;
            if ((SAME(room_kind(s->lib, p, r->tag), "garage") && number(f, "garageDrop", 4) > 0) ||
                room_floor_offset(r->tag) < -.001)
                push(garages, ring_points(r->p, r->n));
        }
        EACH (rings, i) {
            Json *o = monolithic_slab(p, at(rings, i));
            slab_model(s, o, base - (visible(p, "floors", true) ? .0625 : 0), garages);
            drop(o);
        }
        Json *bearing = get(layout, "bearing");
        if (visible(p, "footings", true))
            EACH (bearing, k) {
                Json *line = at(bearing, k);
                beam(s, pt(line, "a"), pt(line, "b"), number(f, "footingWidth", 16),
                     base - number(f, "slabEdgeDepth", 20), base - number(f, "slabThickness", 4),
                     finish(s, f, "surface", 0xaaa8a6));
            }
        drop(garages);
        drop(layout);
    } else if (is(f, "type", "piers") && is(f, "levelId", id(l))) {
        Json *layout = foundation_layout(p), *beams = get(layout, "beams"), *pads = get(layout, "piers");
        double z = base + num(l, "height"), d = number(f, "pierDiameter", 12),
               concrete = fmin(number(settings(p), "grade", grade_height(p)) + 8, z - 11.25);
        EACH (beams, i) {
            Json *o = at(beams, i);
            beam(s, pt(o, "a"), pt(o, "b"), 4.5, z - 9.25, z, finish(s, f, "beam", 0xbc996e));
        }
        EACH (pads, i) {
            Json *o = at(pads, i);
            V q[32];
            setnum(o, "width", d);
            footprint(xy(o), 0, pier_pad(f), pier_pad(f), q);
            if (visible(p, "footings", true)) {
                uint32_t pad = finish(s, f, "footing", 0xb7b4ab);
                block(s, q, base - number(f, "footingDepth", 8), base, pad, pad);
            }
            int n = pier_outline(o, q);
            if (concrete > base)
                surface(s, q, n, concrete, concrete - base, NULL, finish(s, f, "pier", 0xbab6ae), NULL);
            footprint(xy(o), 0, 5.5, 5.5, q);
            uint32_t post = finish(s, f, "post", 0xb79669);
            block(s, q, concrete, z - 9.25, post, post);
        }
        drop(layout);
    }
}

typedef struct {
    Scene *s;
    V origin, along, in;
} Vertical;
static V3 local_vertical(Vertical *frame, V3 q) {
    return xyz(add(frame->origin, add(mul(frame->along, q.x), mul(frame->in, q.y))), q.z);
}
static void local_face(void *ctx, V3 a, V3 b, V3 c, uint32_t rgb) {
    Vertical *v0 = ctx;
    tri(v0->s, local_vertical(v0, a), local_vertical(v0, b), local_vertical(v0, c), rgb);
}
static void vertical_panel(Scene *s, V c, V axis, V normal, V *q, int n, Json *holes, double depth,
                           uint32_t rgb) {
    Vertical transform = {s, c, axis, normal};
    if (s->section_solid)
        s->cut_index++;
    Scene copy0 = *s;
    copy0.user = &transform;
    copy0.triangle = local_face;
    surface(&copy0, q, n, depth, depth, NULL, rgb, holes);
}
static void local_box(Vertical f, double x, double x1, double y, double y1, double z, double z1, uint32_t rgb) {
    V c = add(f.origin, mul(f.in, (z + z1) * .5));
    beam(f.s, add(c, mul(f.along, x)), add(c, mul(f.along, x1)), z1 - z, y, y1, rgb);
}
static void dormer_body(Scene *s, Json *r, Json *o, Json *data) {
    Json *front = get(data, "front");
    int n = count(front);
    if (n < 3 || n > 32)
        return;
    V c = pt(o, "at"), u = unit(pt(r, "up")), a = perp(u);
    double h = num(data, "base"), plate = num(data, "plate"), span = num(data, "cheek"),
           edge = roof_z(r, add(c, mul(u, span)));
    double half = fmax(12, number(o, "width", 66)) * .5, ww = num(data, "windowWidth") * .5,
           wh = num(data, "windowHeight");
    V f[32], side[] = {{0, h - 1.5}, {span, edge - 1.5}, {span, edge}, {0, plate}};
    EACH (front, j)
        f[j] = xy(at(front, j));
    uint32_t paint = surface_finish(s, o, "walls", exterior_finish(s->lib, s->plan, s->faces), 0xeee8dc);
    double sill = num(data, "sill"), top = sill + wh;
    Json *holes = NULL;
    if (ww > 0) {
        V opening[] = {{-ww, sill}, {ww, sill}, {ww, top}, {-ww, top}};
        holes = node(ARRAY);
        push(holes, ring_points(opening, 4));
    }
    vertical_panel(s, c, a, u, f, n, holes, 4.5, paint);
    drop(holes);
    for (int sign = -1; sign <= 1; sign += 2)
        vertical_panel(s, add(c, mul(a, sign * half)), u, mul(a, -sign), side, 4, NULL, 4.5, paint);
    if (ww <= 0)
        return;
    uint32_t frame = finish(s, o, "frame", 0xf4f2ec), trim = finish(s, o, "trim", 0xfdfbf7);
    Vertical v0 = {s, c, a, u};
    local_box(v0, -ww, -ww + 2, sill, top, .5, 3, frame);
    local_box(v0, ww - 2, ww, sill, top, .5, 3, frame);
    local_box(v0, -ww + 2, ww - 2, sill, sill + 2, .5, 3, frame);
    local_box(v0, -ww + 2, ww - 2, top - 2, top, .5, 3, frame);
    local_box(v0, -ww + 2, ww - 2, sill + wh * .5 - .75, sill + wh * .5 + .75, .3, 2.5, frame);
    local_box(v0, -ww - 3, -ww, sill - 1, top + 3, -.75, 0, trim);
    local_box(v0, ww, ww + 3, sill - 1, top + 3, -.75, 0, trim);
    local_box(v0, -ww, ww, top, top + 3, -.75, 0, trim);
    local_box(v0, -ww - 4, ww + 4, sill - 1.5, sill, -1.75, 1, trim);
    Scene glass = *s;
    if (s->glass)
        glass.triangle = s->glass;
    v0.s = &glass;
    local_box(v0, -ww + 2, ww - 2, sill + 2, top - 2, 1.6, 1.85, finish(s, o, "glass", 0xadc6d2));
}
static V3 skylight_point(Json *r, V p, double z) {
    double slope = num(r, "pitch") / 12, d = z / hypot(1, slope);
    return xyz(sub(p, mul(pt(r, "up"), slope * d)), roof_z(r, p) + d);
}
static void skylight_rim(Scene *s, Json *r, V *q, int n, double thickness, double lo, double hi,
                         uint32_t color0) {
    V out[24];
    if (!offset_ring(q, n, -thickness, out))
        return;
    for (int i = 0; i < n; i++) {
        int j = (i + 1) % n;
        V pts[] = {q[i], q[j], out[j], out[i]};
        V3 a[4], b[4];
        for (int k = 0; k < 4; k++) {
            a[k] = skylight_point(r, pts[k], lo);
            b[k] = skylight_point(r, pts[k], hi);
        }
        quad(s, b[0], b[1], b[2], b[3], color0);
        quad(s, a[0], a[3], a[2], a[1], color0);
        quad(s, a[0], a[1], b[1], b[0], color0);
        quad(s, a[3], b[3], b[2], a[2], color0);
    }
}
static void roof_windows(Scene *s, Json *level, const Faces *rooms, Json **ceiling_holes) {
    Json *p = s->plan, *dormers = get(p, "dormers"), *sky = get(p, "skylights");
    if (s->framing)
        return;
    if (!s->omit_roofs)
        EACH (dormers, i) {
            Json *dm = at(dormers, i);
            if (!is(dm, "levelId", id(level)) || !object_visible(p, dm, "roof", true))
                continue;
            Json *r = roof_at(p, id(level), pt(dm, "at"), text(dm, "planeId")), *data = dormer_model(p, dm, r);
            scene_part(s, dm, "roof");
            if (data)
                dormer_body(s, r, dm, data);
            drop(data);
        }
    EACH (sky, i) {
        Json *o = at(sky, i);
        if (!is(o, "levelId", id(level)))
            continue;
        V c = pt(o, "center"), q[24], inset[24];
        Json *r = roof_at(p, id(level), c, text(o, "planeId"));
        if (!r)
            continue;
        int n = sky_outline(o, r, q);
        scene_part(s, o, "roof");
        if (!s->omit_roofs && !flag(o, "hole") && object_visible(p, o, "roof", true)) {
            double z = clamp(number(o, "curb", 5), .25, 96);
            uint32_t frame = finish(s, o, "frame", 0x494238);
            if (!offset_ring(q, n, 1.25, inset))
                memcpy(inset, q, (size_t)n * sizeof(V));
            skylight_rim(s, r, q, n, 1.5, -.5, z, frame);
            skylight_rim(s, r, inset, n, 3.25, z, z + 1.5, frame);
            Scene glass = *s;
            if (s->glass)
                glass.triangle = s->glass;
            for (int j = 0; j < n; j++)
                tri(&glass, skylight_point(r, c, z + .9), skylight_point(r, inset[j], z + .9),
                    skylight_point(r, inset[(j + 1) % n], z + .9), finish(s, o, "glass", 0x879fac));
        }
        if (!s->ceilings || !visible(p, "ceilings", true) || !flag(o, "shaft"))
            continue;
        if (!*ceiling_holes)
            *ceiling_holes = node(ARRAY);
        push(*ceiling_holes, ring_points(q, n));
        int at0 = room_at(rooms, c);
        double base = num(level, "elevation") + ceiling_base(rooms, at0, num(level, "height"));
        uint32_t paint = finish(
            s, o, "shaft", plan_color(s->lib, s->plan, text(settings(p), "roofCeilingMaterial"), 0xfffcf5));
        for (int j = 0; j < n; j++) {
            V a = q[j], b = q[(j + 1) % n];
            double za = roof_z(r, a) - num(r, "thickness"), zb = roof_z(r, b) - num(r, "thickness");
            if (fmax(za, zb) <= base)
                continue;
            quad(s, xyz(a, base), xyz(b, base), xyz(b, fmax(zb, base)), xyz(a, fmax(za, base)), paint);
        }
    }
}

static void gutter_pipe(Scene *s, RoofLine e, bool end, double grade, uint32_t paint) {
    V along0 = perp(e.out), corner = end ? e.b : e.a;
    double inset = fmin(dist(e.a, e.b) * .4, 12);
    if (e.wall) {
        V u = unit(vec(e.wall));
        double x = dot(sub(corner, pt(e.wall, "a")), u);
        inset = fmin(dist(e.a, e.b) * .4, fmax(0, fmax(-x, x - length(vec(e.wall)))) + 4);
    }
    V p = add(corner, mul(along0, end ? -inset : inset)), a = add(p, mul(e.out, 3.5));
    V b = add(p, mul(e.out, 2 - e.overhang));
    double z = (e.ha + e.hb) * .5 - 4, h = z - fmax(8, .4 * e.overhang);
    if (h <= grade + 9)
        return;
    beam(s, sub(a, along0), add(a, along0), 3, z - 4, z, paint);
    pitched_beam(s, a, b, z - 2, h, 3, 3, paint);
    beam(s, sub(b, along0), add(b, along0), 3, grade + 6, h, paint);
    pitched_beam(s, b, add(b, mul(e.out, 8)), grade + 9, grade + 5, 3, 3, paint);
}
static void gutter_model(Scene *s, RoofLine e, uint32_t paint) {
    Json *cfg = settings(s->plan);
    V section[32];
    int n = 0;
    if (is(cfg, "roofGutterStyle", "half-round")) {
        for (int k = 0; k <= 16; k++) {
            double a = PI * k / 16;
            section[n++] = v(4 - 3 * cos(a), -1.25 - 3 * sin(a));
        }
    } else {
        V kstyle[] = {{1, -.75},   {1, -5},      {4.1, -5},    {4.1, -4.4}, {4.6, -4.2}, {4.75, -3.4},
                      {5.5, -2.8}, {5.7, -2.25}, {6.1, -2.25}, {6.1, -1.1}, {5.25, -1.1}};
        n = COUNT(kstyle);
        memcpy(section, kstyle, sizeof kstyle);
    }
    V3 prev[2] = {0};
    for (int j = 0; j < n; j++) {
        V v0 = section[j];
        V3 x = xyz(add(e.a, mul(e.ma, v0.x)), e.ha + v0.y), y = xyz(add(e.b, mul(e.mb, v0.x)), e.hb + v0.y);
        if (j) {
            quad(s, prev[0], prev[1], y, x, paint);
            if (e.down_a)
                tri(s, xyz(add(e.a, mul(e.ma, 3.5)), e.ha - 2.5), prev[0], x, paint);
            if (e.down_b)
                tri(s, xyz(add(e.b, mul(e.mb, 3.5)), e.hb - 2.5), y, prev[1], paint);
        }
        prev[0] = x;
        prev[1] = y;
    }
    double grade = number(cfg, "grade", number(get(s->plan, "foundation"), "grade", -12));
    if (e.down_a)
        gutter_pipe(s, e, false, grade, paint);
    if (e.down_b)
        gutter_pipe(s, e, true, grade, paint);
}
static void roof_trim(Scene *s, Json *level) {
    if (s->omit_roofs || s->framing)
        return;
    Json *p = s->plan, *cfg = settings(p);
    RoofLine *lines;
    int n = roof_lines(p, level, &lines);
    for (int i = 0; i < n; i++) {
        RoofLine e = lines[i];
        Json *r = e.plane, *opt = get(r, "options");
        Json *owner = get(r, "dormerId") ? find_id(get(p, "dormers"), text(r, "dormerId")) : r;
        if (!object_visible(p, owner, "roof", true))
            continue;
        V u = e.out, axis = perp(u);
        uint32_t fascia =
            finish(s, owner, "fascia", plan_color(s->lib, s->plan, text(cfg, "roofFasciaMaterial"), 0xf5f3ec));
        uint32_t soffit =
            finish(s, owner, "soffit", plan_color(s->lib, s->plan, text(cfg, "roofSoffitMaterial"), 0xf1f1e9));
        uint32_t cover = finish(s, r, "surface", plan_color(s->lib, s->plan, text(r, "material"), 0x635651));
        if (e.kind == EDGE_RIDGE || e.kind == EDGE_HIP) {
            if (!roof_option(cfg, r, "ridgeCaps"))
                continue;
            for (int k = -1; k <= 1; k += 2) {
                Json *face = k < 0 ? r : e.other;
                V a = add(e.a, mul(u, k * 5.5)), b = add(e.b, mul(u, k * 5.5));
                quad(s, xyz(e.a, e.ha + 1), xyz(e.b, e.hb + 1), xyz(b, roof_z(face, b) + .25),
                     xyz(a, roof_z(face, a) + .25), cover);
            }
            continue;
        }
        if (e.kind > EDGE_TOP)
            continue;
        double h = clamp(number(cfg, "fasciaHeight", 7.25), 1, 120);
        bool square = is(get(opt, "cut") ? opt : cfg, get(opt, "cut") ? "cut" : "roofCut", "square");
        double swing = square && e.kind == EDGE_EAVE ? h * num(r, "pitch") / 12 : 0;
        double dh = swing > 0 ? h / hypot(1, num(r, "pitch") / 12) : h;
        V a = add(e.a, mul(u, .5)), b = add(e.b, mul(u, .5));
        if (!swing)
            pitched_beam(s, a, b, e.ha, e.hb, 1, dh, fascia);
        else {
            V ha = add(e.a, u), hb = add(e.b, u), shift = mul(u, -dh * num(r, "pitch") / 12);
            V q[] = {e.a, e.b, hb, ha};
            double z[] = {e.ha, e.hb, e.hb, e.ha};
            for (int k = 0; k < 4; k++) {
                int j = (k + 1) % 4;
                quad(s, xyz(q[k], z[k]), xyz(q[j], z[j]), xyz(add(q[j], shift), z[j] - dh),
                     xyz(add(q[k], shift), z[k] - dh), fascia);
            }
            quad(s, xyz(add(ha, shift), e.ha - dh), xyz(add(hb, shift), e.hb - dh),
                 xyz(add(e.b, shift), e.hb - dh), xyz(add(e.a, shift), e.ha - dh), fascia);
        }
        if (e.kind != EDGE_TOP && roof_option(cfg, r, "shadowBoards"))
            pitched_beam(s, add(a, u), add(b, u), e.ha + .5, e.hb + .5, 1,
                         number(cfg, "roofShadowBoardHeight", 3.5), fascia);
        if (e.kind == EDGE_TOP && !get(r, "dormerId")) {
            Range1 spans[64];
            Json *planes = get(p, "roofPlanes");
            EACH (planes, j) {
                Json *other = at(planes, j);
                if (r == other || !is(other, "levelId", id(level)) || get(other, "dormerId"))
                    continue;
                int m = ring_spans(get(other, "outline"), e.a, axis, 0, dist(e.a, e.b), spans, COUNT(spans));
                for (int k = 0; k < m; k++) {
                    V x = add(e.a, mul(axis, spans[k].lo)), y = add(e.a, mul(axis, spans[k].hi));
                    double h0 = roof_z(other, x) - num(other, "thickness"),
                           h1 = roof_z(other, y) - num(other, "thickness");
                    if (fmax(h0, h1) > e.ha + .5)
                        quad(s, xyz(x, e.ha), xyz(y, e.ha), xyz(y, fmax(h1, e.ha)), xyz(x, fmax(h0, e.ha)),
                             0xeee8dc);
                }
            }
        }
        if (e.kind != EDGE_EAVE)
            continue;
        if (e.gutter)
            gutter_model(s, e,
                         finish(s, owner, "gutter",
                                plan_color(s->lib, s->plan, text(cfg, "roofGutterMaterial"), 0xf6f6f6)));
        if (e.overhang < .05 || get(r, "dormerId"))
            continue;
        V start = e.a, end = e.b;
        if (roof_option(cfg, r, "flushEave") && e.wall) {
            V lo = pt(e.wall, "a"), hi = pt(e.wall, "b");
            double x = dot(sub(lo, e.a), axis), y = dot(sub(hi, e.a), axis);
            start = add(start, mul(axis, fmax(0, fmin(x, y) - num(e.wall, "thickness") * .5)));
            end = sub(end, mul(axis, fmax(0, dist(e.a, e.b) - fmax(x, y) - num(e.wall, "thickness") * .5)));
        }
        V x = sub(start, mul(u, e.overhang)), y = sub(end, mul(u, e.overhang));
        bool boxed = !is(get(opt, "soffit") ? opt : cfg, "soffit", "sloped");
        double edge = e.ha - fmax(num(r, "thickness"), h),
               wall = boxed ? edge : roof_z(r, x) - num(r, "thickness");
        if (!roof_option(cfg, r, "rafterTails") || boxed) {
            quad(s, xyz(start, edge), xyz(end, edge), xyz(y, wall), xyz(x, wall), soffit);
            if (boxed) {
                double walltop = roof_z(r, x) - num(r, "thickness");
                tri(s, xyz(start, edge), xyz(x, wall), xyz(x, walltop), soffit);
                tri(s, xyz(end, edge), xyz(y, walltop), xyz(y, wall), soffit);
            }
        }
        if (roof_option(cfg, r, "frieze") && !flag(get(e.wall, "roof"), "noFrieze")) {
            V side = mul(u, .5);
            pitched_beam(s, add(x, side), add(y, side), wall, wall, 1, number(cfg, "roofFriezeHeight", 7.25),
                         fascia);
        }
        if (roof_option(cfg, r, "rafterTails")) {
            double extra = number(cfg, "roofRafterTailLength", 8),
                   spacing = clamp(number(cfg, "rafterSpacing", 24), 4, 120);
            for (double t = spacing * .5; t < e.span && t < spacing * 2048; t += spacing) {
                V from = add(e.a, mul(axis, t)), tail = add(from, mul(u, extra)),
                  to = sub(from, mul(u, e.overhang));
                pitched_beam(s, tail, to, roof_z(r, tail) - 1, roof_z(r, to) - 1, 1.5,
                             number(r, "rafterDepth", 7.25), 0xbd966a);
            }
        }
    }
    free(lines);
}

typedef struct {
    Json **items;
    int n;
} Hidden;
static int pointer_order(const void *first, const void *second) {
    uintptr_t a = (uintptr_t)*(Json *const *)first, b = (uintptr_t)*(Json *const *)second;
    return (a > b) - (a < b);
}
static Hidden hidden_walls(Scene *s) {
    Hidden h = {0};
    if (!s->hide_facing || !s->faces->edges)
        return h;
    h.items = resize(NULL, (size_t)s->faces->edges * sizeof *h.items);
    for (int j = 0; j < s->faces->edges; j++) {
        Stretch e = s->faces->edge[j];
        if (facing_span(e, s->camera))
            h.items[h.n++] = e.wall;
    }
    qsort(h.items, (size_t)h.n, sizeof *h.items, pointer_order);
    int used = 0;
    for (int i = 0; i < h.n; i++)
        if (!used || h.items[used - 1] != h.items[i])
            h.items[used++] = h.items[i];
    h.n = used;
    return h;
}
static bool object_hidden(Hidden hidden, Json *o) {
    for (int i = 0; i < hidden.n; i++)
        if (behind_wall(o, hidden.items[i]))
            return true;
    return false;
}
void scene_build(Scene *s) {
    s->room = -1;
    s->level = site_floor(s->plan);
    chimney_list(s);
    Json *p = s->plan, *levels = get(p, "levels"), *walls = get(p, "walls"), *objects = get(p, "objects");
    bool own_ground = !s->ground;
    if (!s->framing && own_ground)
        s->ground = terrain_field(p);
    bool show_site = !s->top_level || num(s->level, "elevation") <= num(s->top_level, "elevation");
    if (show_site && !s->framing && !s->cut_floor && !s->omit_roofs && !s->skip_terrain &&
        (!s->only_level || SAME(s->only_level, id(site_floor(p)))) && visible(p, "terrain", true)) {
        scene_part(s, NULL, "terrain");
        terrain_mesh(p, s, NULL, NULL);
        terrain_skirt(s);
    }
    if (show_site && !s->framing && (!s->only_level || SAME(s->only_level, id(site_floor(p)))))
        landscape_model(s);
    WallIndex *joints = wall_index(walls);
    Json *cut_level = s->cut_floor ? find_id(levels, s->cut_floor) : NULL;
    EACH (levels, i) {
        Json *l = at(levels, i);
        if (s->top_level && num(l, "elevation") > num(s->top_level, "elevation"))
            continue;
        if (cut_level) {
            if (num(l, "elevation") > num(cut_level, "elevation"))
                continue;
            s->omit_roofs = l == cut_level;
        }
        if (s->only_level && !SAME(s->only_level, id(l)))
            continue;
        double base = num(l, "elevation");
        Faces f = detect(p, id(l));
        s->level = l;
        s->faces = &f;
        Json *through = stair_openings(p, i);
        Json *above = s->ceilings ? stair_openings(p, i + 1) : NULL;
        stack_holes(s, &through, &above);
        s->section_solid = true;
        roof_windows(s, l, &f, &above);
        s->section_solid = false;
        Json *next = at(levels, i + 1);
        Faces upper = {0};
        Profiles rises = {0};
        bool sloped = false;
        for (int k = 0; k < f.n; k++) {
            Json *c = get(f.room[k].tag, "ceiling");
            if (is(c, "type", "cathedral") || is(c, "type", "vaulted")) {
                sloped = true;
                break;
            }
        }
        if ((sloped || s->ceilings) && next && f.n)
            upper = detect(p, id(next));
        if (s->ceilings)
            for (int j = 0; j < upper.n; j++) {
                Room *r = upper.room + j;
                if (SAME(room_kind(s->lib, p, r->tag), "open-below")) {
                    if (!above)
                        above = node(ARRAY);
                    push(above, ring_points(r->p, r->n));
                }
            }
        if (!s->framing && i > 0) {
            scene_part(s, NULL, "stairs");
            RailList rails = {0};
            well_guards(p, i, &f, &rails);
            render_rails(s, &rails);
        }
        s->section_solid = true;
        foundation_objects(s, l, &f);
        s->section_solid = false;
        if (!s->framing) {
            scene_part(s, NULL, "moldings");
            molding_model(s);
            scene_part(s, NULL, "corner-trim");
            corner_model(s);
        }
        Json *foundation = get(p, "foundation");
        bool main_floor = flag(foundation, "built") && l == site_floor(p);
        bool monolithic = main_floor && is(foundation, "type", "slab");
        for (int j = 0; j < f.n; j++) {
            s->room = j;
            Room r = f.room[j];
            double floor_z = base + room_floor_offset(r.tag);
            bool garage = main_floor && SAME(room_kind(s->lib, p, r.tag), "garage");
            if (garage)
                floor_z -= number(foundation, "garageDrop", 4);
            if (is_platform(p, r.tag)) {
                scene_part(s, r.tag, "decks");
                if (object_visible(p, r.tag, "decks", true))
                    deck_model(s, deck_layout(p, r.tag, &f, j));
            } else if (visible(p, "floors", true) && !SAME(room_kind(s->lib, p, r.tag), "open-below")) {
                scene_part(s, r.tag, "floors");
                if (!s->framing)
                    room_platform(s, &r, through, floor_z, i > 0, monolithic, garage);
            }
            bool emit = s->ceilings && !s->framing && visible(p, "ceilings", true);
            scene_part(s, r.tag, "ceilings");
            Json *c = get(r.tag, "ceiling");
            if (!s->framing && (emit || is(c, "type", "cathedral") || is(c, "type", "vaulted")))
                ceiling_model(s, l, &f, j, &upper, next, above, &rises, emit, NULL);
        }
        s->room = -1;
        if (!s->framing)
            roof_profiles(p, i, &f, &rises);
        free_faces(&upper);
        drop(through);
        drop(above);
        if (rises.n)
            qsort(rises.items, (size_t)rises.n, sizeof(Rise), wall_order);
        Hidden hidden = hidden_walls(s);
        EACH (walls, j) {
            Json *w = at(walls, j);
            if (is(w, "kind", "deck-railing")) {
                scene_part(s, w, "decks");
                if (is(w, "levelId", id(l)) && object_visible(p, w, "decks", true))
                    deck_model(s, deck_railing(p, w, &f));
                continue;
            }
            bool footing = is(w, "kind", "slab-footing");
            if ((!s->framing || is(w, "kind", "foundation") || footing) && is(w, "levelId", id(l)) &&
                object_visible(p, w, footing ? "foundation" : "walls", true) &&
                (!hidden.n ||
                 !bsearch(&w, hidden.items, (size_t)hidden.n, sizeof *hidden.items, pointer_order))) {
                s->section_solid = true;
                scene_part(s, w, footing ? "foundation" : "walls");
                s->cut_index++;
                if (get(s->opening_hosts, id(w))) {
                    s->section_solid = false;
                    Json *ops = get(p, "openings");
                    EACH (ops, k) {
                        Json *o = at(ops, k);
                        if (is(o, "wallId", id(w)))
                            opening_model(s, o, w, base + num(o, "sill"));
                    }
                } else {
                    s->neighbor_walls = nearby_walls(joints, w);
                    wall_model(s, NULL, w, base, i ? num(l, "floorThickness") : 0, wall_profile(rises, w));
                    s->neighbor_walls = NULL;
                }
                s->section_solid = false;
            }
        }
        free(rises.items);
        if (!s->framing)
            EACH (objects, j) {
                Json *o = at(objects, j);
                const char *layer = text(definition(s->lib, o), "layer");
                if (is(o, "levelId", id(l)) && object_visible(p, o, *layer ? layer : "objects", true) &&
                    !object_hidden(hidden, o)) {
                    scene_part(s, o, *layer ? layer : "objects");
                    object_model(s, o, base + room_offset(p, l, &f, xy(o)) + num(o, "elevation"));
                }
            }
        free(hidden.items);
        if (!s->framing) {
            scene_part(s, NULL, "cabinets");
            kitchen_model(s, l);
            scene_part(s, NULL, "fireplaces");
            chimney_model(s);
        }
        extras(s, l, &f);
        free_faces(&f);
        s->faces = NULL;
        s->section_solid = true;
        scene_part(s, NULL, "roof");
        roof_trim(s, l);
        s->section_solid = false;
    }
    free_wall_index(joints);
    if (own_ground) {
        terrain_free(s->ground);
        s->ground = NULL;
    }
    free(s->stacks);
    s->stacks = NULL;
    s->nstacks = 0;
    s->level = NULL;
    if (s->framing || visible(p, "framing", true))
        framing_model(s);
}

void solid_loop(Scene *s, Json *pts, double lo, double hi, uint32_t rgb, Json *holes) {
    int n = count(pts);
    if (n < 3 || n > 8192 || hi <= lo)
        return;
    V *q = resize(NULL, (size_t)n * sizeof(V));
    EACH (pts, i)
        q[i] = xy(at(pts, i));
    surface(s, q, n, hi, hi - lo, NULL, rgb, holes);
    free(q);
}
void bar_model(Scene *s, V a, V b, double width, double lo, double hi, uint32_t rgb) {
    if (width > .0001 && dist(a, b) > .0001)
        beam(s, a, b, width, lo, hi, rgb);
}
void model_block(Scene *s, V corners[4], double bottom, double top, uint32_t rgb) {
    block(s, corners, bottom, top, rgb, rgb);
}
void model_quad(Scene *s, V3 a, V3 b, V3 c, V3 d, uint32_t rgb) {
    quad(s, a, b, c, d, rgb);
}
void cylinder_model(Scene *s, V3 a, V3 b, double ra, double rb, int sides, uint32_t rgb) {
    V3 axis = normalized(plus(b, times(a, -1)));
    if (sides < 3 || sides > 128 || dot3(axis, axis) < .5 || fmax(ra, rb) < 1e-5)
        return;
    if (s->section_solid)
        s->cut_index++;
    V3 u = normalized(normal3(axis, fabs(axis.y) < .8 ? (V3){0, 1, 0} : (V3){1, 0, 0})), w = normal3(axis, u);
    V3 x = plus(a, times(u, ra)), y = plus(b, times(u, rb));
    for (int i = 1; i <= sides; i++) {
        double t = 2 * PI * i / sides;
        V3 dir = plus(times(u, cos(t)), times(w, sin(t)));
        V3 p0 = plus(a, times(dir, ra)), p1 = plus(b, times(dir, rb));
        if (ra > 1e-6) {
            tri(s, a, p0, x, rgb);
            tri(s, x, p0, p1, rgb);
        }
        if (rb > 1e-6) {
            tri(s, b, y, p1, rgb);
            tri(s, p1, y, x, rgb);
        }
        x = p0;
        y = p1;
    }
}
