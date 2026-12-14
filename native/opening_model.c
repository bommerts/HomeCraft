#include "desktop.h"

/* Outlines use a local elevation. X runs across the opening and Y is
   height above the sill. The last edge returns to the first point. */
int opening_outline(const char *shape, const char *arch, double width, double height, double rise, V q[64]) {
    if (!(width > 0 && height > 0))
        return 0;
    double half = width * .5;
    if (SAME(shape, "round")) {
        for (int i = 0; i < 48; i++) {
            double a = PI * (i / 24. - .5);
            q[i] = v(half * cos(a), height * .5 * (1 + sin(a)));
        }
        return 48;
    }
    if (SAME(shape, "octagon")) {
        double d = fmin(width, height) / (2 + sqrt(2.));
        V oct[] = {{-half + d, 0},     {half - d, 0},       {half, d},           {half, height - d},
                   {half - d, height}, {-half + d, height}, {-half, height - d}, {-half, d}};
        memcpy(q, oct, sizeof oct);
        return 8;
    }
    q[0] = v(-half, 0);
    q[1] = v(half, 0);
    if (SAME(arch, "round"))
        rise = half;
    if (SAME(arch, "segment"))
        rise = fmin(half, rise);
    rise = fmin(rise, height - 1);
    if (rise <= .25 || SAME(arch, "none") || !*arch) {
        q[2] = v(half, height);
        q[3] = v(-half, height);
        return 4;
    }
    double spring = height - rise;
    for (int i = 0; i <= 12; i++) {
        double t = i / 12., x, y;
        if (SAME(arch, "round") || SAME(arch, "segment")) {
            double radius = (half * half + rise * rise) / (2 * rise), cy = rise - radius;
            double angle = PI / 2 - (1 - t) * atan2(half, -cy);
            x = radius * cos(angle);
            y = cy + radius * sin(angle);
        } else if (SAME(arch, "gothic") && rise > half) {
            double cx = (rise * rise - half * half) / width;
            double angle = t * atan2(rise, cx);
            x = (cx + half) * cos(angle) - cx;
            y = (cx + half) * sin(angle);
        } else if (SAME(arch, "tudor") || SAME(arch, "gothic")) {
            x = half * (1 - t * t);
            y = rise * t;
        } else {
            x = half * cos(t * PI * .5);
            y = rise * sin(t * PI * .5);
        }
        if (i == 0) {
            x = half;
            y = 0;
        }
        if (i == 12) {
            x = 0;
            y = rise;
        }
        q[2 + i] = v(x, spring + y);
        q[26 - i] = v(-x, spring + y);
    }
    return 27;
}
static bool clip_lite(const V *q, int n, V *a, V *b) {
    V d = sub(*b, *a);
    double lo = 0, hi = 1;
    for (int i = 0; i < n; i++) {
        V side = sub(q[(i + 1) % n], q[i]);
        double t = cross(side, sub(*a, q[i])), step = cross(side, d);
        if (fabs(step) < 1e-9) {
            if (t < -.00001)
                return false;
        } else if (step > 0)
            lo = fmax(lo, -t / step);
        else
            hi = fmin(hi, -t / step);
        if (lo >= hi)
            return false;
    }
    *b = add(*a, mul(d, hi));
    *a = add(*a, mul(d, lo));
    return dist(*a, *b) > 1;
}
typedef struct {
    const V *pane;
    int count;
    LiteLine *lines;
    int n;
} GridLines;
static void grid_line(GridLines *g, V a, V b) {
    if (g->n >= MAX_LITE_LINES || !clip_lite(g->pane, g->count, &a, &b))
        return;
    g->lines[g->n++] = (LiteLine){a, b};
}
int opening_grid(Json *r, const V *q, int n, int sash, LiteLine lines[MAX_LITE_LINES]) {
    if (n < 3 || n > 64 || is(r, "lites", "none") || (sash < 0 && flag(r, "topSashOnly")))
        return 0;
    Bounds bounds0 = {0};
    for (int i = 0; i < n; i++)
        include(&bounds0, q[i]);
    double left = bounds0.lo.x, right = bounds0.hi.x, bottom = bounds0.lo.y, top = bounds0.hi.y;
    double w = right - left, h = top - bottom;
    if (w < 4 || h < 4)
        return 0;
    GridLines g = {q, n, lines, 0};
    if (is(r, "lites", "colonial")) {
        int cols = (int)clamp(num(r, "liteCols") > 0 ? round(num(r, "liteCols")) : round(w / 12), 1, 64);
        int rows = (int)clamp(num(r, "liteRows") > 0 ? round(num(r, "liteRows")) : round(h / 13), 1, 64);
        for (int i = 1; i < cols; i++) {
            double x = left + i * w / cols;
            grid_line(&g, v(x, bottom), v(x, top));
        }
        for (int i = 1; i < rows; i++) {
            double y = bottom + i * h / rows;
            grid_line(&g, v(left, y), v(right, y));
        }
    } else if (is(r, "lites", "prairie")) {
        double m = fmin(3.5, fmin(w, h) / 5);
        grid_line(&g, v(left + m, bottom), v(left + m, top));
        grid_line(&g, v(right - m, bottom), v(right - m, top));
        if (sash >= 0)
            grid_line(&g, v(left, top - m), v(right, top - m));
        if (sash <= 0)
            grid_line(&g, v(left, bottom + m), v(right, bottom + m));
    } else if (is(r, "lites", "craftsman") && sash >= 0) {
        double from = sash ? bottom : top - fmin(h * .3, 16);
        int bars = w > 40 ? 3 : 2;
        for (int i = 1; i <= bars; i++) {
            double x = left + i * w / (bars + 1);
            grid_line(&g, v(x, from), v(x, top));
        }
        if (!sash)
            grid_line(&g, v(left, from), v(right, from));
    } else if (is(r, "lites", "diamond")) {
        double step = fmax(clamp(w / 3, 5, 8), (w + h) / ((MAX_LITE_LINES - 4) / 2));
        double mid = (left + right) * .5;
        for (int i = 0; i < 2; i++) {
            double sign = i ? -1 : 1;
            int first = (int)ceil((left - mid - (i ? 0 : h)) / step);
            int last = (int)floor((right - mid + (i ? h : 0)) / step);
            for (int k = first; k <= last; k++) {
                double x = mid + k * step;
                grid_line(&g, v(x, bottom), v(x + sign * h, top));
            }
        }
    }
    return g.n;
}

typedef struct {
    Scene *scene;
    Json *opening, *style, *r, *wall;
    double width, height, base, depth;
    int exterior;
    bool outside, door, window, transparent;
    uint32_t frame, trim, leaf, hardware, glass, plaster;
} OpeningBuild;
typedef struct {
    V3 at, x, y, z;
} Elevation;
static Elevation elevation(V origin, V axis, int exterior, double sill) {
    V u = unit(axis), n = mul(perp(u), exterior);
    return (Elevation){{origin.x, sill, origin.y}, {u.x, 0, u.y}, {0, 1, 0}, {n.x, 0, n.y}};
}
static V3 location(Elevation e, double x, double y, double z) {
    return plus(plus(e.at, times(e.x, x)), plus(times(e.y, y), times(e.z, z)));
}
static Elevation shift_plane(Elevation e, double x, double y, double z) {
    e.at = location(e, x, y, z);
    return e;
}
static Elevation tilt_plane(Elevation e, double pivot, double z, double angle) {
    V3 at = location(e, 0, pivot, z), up = e.y, out = e.z;
    e.y = plus(times(up, cos(angle)), times(out, sin(angle)));
    e.z = plus(times(up, -sin(angle)), times(out, cos(angle)));
    e.at = plus(at, plus(times(e.y, -pivot), times(e.z, -z)));
    return e;
}
static uint32_t part_color(OpeningBuild *b, const char *slot, const char *base, uint32_t fallback) {
    Scene *s = b->scene;
    const char *material0 = opening_material(s->lib, s->plan, b->opening, slot);
    if (!*material0)
        material0 = base;
    char key[128];
    const char *part = s->proxy && s->proxy != b->opening ? strrchr(id(b->opening), ':') : NULL;
    if (part) {
        format_utf8(key, sizeof key, "%.32s:%.80s", part + 1, slot);
        slot = key;
    }
    return surface_finish(s, b->opening, slot, material0, fallback);
}
static void opening_colors(OpeningBuild *b) {
    Json *r = b->r;
    const char *glass = opening_material(b->scene->lib, b->scene->plan, b->opening, "glass");
    b->frame = part_color(b, "frame", "", 0xf0eee7);
    b->trim = part_color(b, "casing", "", 0xf1ede5);
    b->leaf = part_color(b, "leaf", "", 0xeee9e0);
    b->plaster = part_color(b, "lining", "", 0xe7e2d9);
    b->hardware = part_color(b, "hardware", "", 0xbabdbd);
    b->glass = part_color(b, "glass", "", 0xbcd4df);
    const char *override = surface_override(b->scene->plan, b->opening, "glass");
    if (*override)
        glass = override;
    b->transparent = !is(r, "opaqueGlass", "opaque") && !SAME(glass, "glass-opaque") &&
                     (is(r, "opaqueGlass", "transparent") || !strncmp(glass, "glass-", 6) ||
                      number(material_def(b->scene->lib, b->scene->plan, glass), "opacity", 1) < .995);
}
/* Extrude the convex profile in its own frame. Mirrored jambs have the
   opposite winding. Keep outward face normals for the renderer and exporters. */
static void profile_solid(Scene *s, Elevation e, const V *q, int n, double z0, double z1, uint32_t mat) {
    if (n < 3 || n > 64 || fabs(z1 - z0) < .0001)
        return;
    double signed_area = 0;
    for (int i = 0; i < n; i++)
        signed_area += cross(q[i], q[(i + 1) % n]);
    if (fabs(signed_area) < .00001)
        return;
    if ((z1 - z0) * signed_area * dot3(normal3(e.x, e.y), e.z) < 0) {
        double temp = z0;
        z0 = z1;
        z1 = temp;
    }
    V3 back[64], front[64];
    for (int i = 0; i < n; i++) {
        back[i] = location(e, q[i].x, q[i].y, z0);
        front[i] = location(e, q[i].x, q[i].y, z1);
        if (i >= 2) {
            s->triangle(s->user, front[0], front[i - 1], front[i], mat);
            s->triangle(s->user, back[0], back[i], back[i - 1], mat);
        }
    }
    for (int i = 0; i < n; i++) {
        int j = (i + 1) % n;
        model_quad(s, back[i], back[j], front[j], front[i], mat);
    }
}
static void elevation_box(OpeningBuild *b, Elevation e, double x0, double y0, double x1, double y1, double z0,
                          double z1, uint32_t mat) {
    if (x1 - x0 < .001 || y1 - y0 < .001)
        return;
    V q[] = {{x0, y0}, {x1, y0}, {x1, y1}, {x0, y1}};
    profile_solid(b->scene, e, q, 4, z0, z1, mat);
}
static void profile_bar(OpeningBuild *b, Elevation e, V a, V end, double width, double z0, double z1,
                        uint32_t mat) {
    if (dist(a, end) < .01)
        return;
    V d = mul(perp(unit(sub(end, a))), width * .5);
    V q[] = {sub(a, d), sub(end, d), add(end, d), add(a, d)};
    profile_solid(b->scene, e, q, 4, z0, z1, mat);
}
static void border(OpeningBuild *b, Elevation e, const V *outer, const V *inner, int n, double z0, double z1,
                   uint32_t mat, bool bottom) {
    for (int i = bottom ? 0 : 1; i < n; i++) {
        int j = (i + 1) % n;
        V q[] = {outer[i], outer[j], inner[j], inner[i]};
        profile_solid(b->scene, e, q, 4, z0, z1, mat);
    }
}
static bool inner_profile(const V *outer, int n, double inset, V inner[64]) {
    if (offset_ring(outer, n, inset, inner))
        return true;
    /* An arch with a very short spring line can lose an edge on inset. */
    Bounds box = {0};
    for (int i = 0; i < n; i++)
        include(&box, outer[i]);
    V span = sub(box.hi, box.lo), mid = mul(add(box.lo, box.hi), .5);
    if (span.x <= .01 || span.y <= .01)
        return false;
    for (int i = 0; i < n; i++) {
        V a = sub(outer[i], mid);
        inner[i] = add(mid, v(a.x * fmax(.1, 1 - 2 * inset / span.x), a.y * fmax(.1, 1 - 2 * inset / span.y)));
    }
    return true;
}
static void glass_pane(OpeningBuild *b, Elevation e, const V *pane, int n, int sash, double thickness) {
    Scene glass = *b->scene;
    if (b->transparent && glass.glass)
        glass.triangle = glass.glass;
    profile_solid(&glass, e, pane, n, -thickness * .5, thickness * .5, b->glass);
    LiteLine lines[MAX_LITE_LINES];
    int count0 = opening_grid(b->r, pane, n, sash, lines);
    double width = clamp(num(b->r, "muntinWidth"), .25, 3);
    for (int i = 0; i < count0; i++)
        profile_bar(b, e, lines[i].a, lines[i].b, width, -thickness * .5 - .17, thickness * .5 + .17, b->frame);
}
static void glazed_panel(OpeningBuild *b, Elevation e, const V *outline, int n, int sash, double rail,
                         double thickness, uint32_t mat) {
    V pane[64], step[64];
    if (rail < .01 || !inner_profile(outline, n, rail, pane)) {
        glass_pane(b, e, outline, n, sash, .25);
        return;
    }
    border(b, e, outline, pane, n, -thickness * .5, thickness * .5, mat, true);
    if (inner_profile(pane, n, .25, step)) {
        border(b, e, pane, step, n, -thickness * .35, thickness * .35, mat, true);
        glass_pane(b, e, step, n, sash, .25);
    } else
        glass_pane(b, e, pane, n, sash, .25);
}
static void sash_panel(OpeningBuild *b, Elevation e, double x0, double y0, double x1, double y1, double rail,
                       double thickness, int sash, uint32_t mat) {
    if (x1 - x0 < .01 || y1 - y0 < .01)
        return;
    V q[] = {{x0, y0}, {x1, y0}, {x1, y1}, {x0, y1}};
    glazed_panel(b, e, q, 4, sash, fmin(rail, fmin(x1 - x0, y1 - y0) * .35), thickness, mat);
}

static uint32_t wall_paint(OpeningBuild *b, bool front) {
    Scene s = *b->scene;
    s.proxy = NULL;
    char key[128] = "";
    bool left = front == (b->exterior > 0);
    if (s.faces) {
        s.room = side_room(s.faces, b->wall, left, along(b->wall, num(b->opening, "offset")));
        face_slot(s.faces, b->wall, left, s.room, key);
    }
    return surface_finish(&s, b->wall, *key ? key : left ? "left" : "right", NULL, 0xf4f0e6);
}
static void corner_piece(OpeningBuild *b, Elevation e, V a, V c, V d, V t, double depth, uint32_t front,
                         uint32_t back) {
    double area0 = cross(sub(c, a), sub(d, a)), area1 = cross(sub(d, a), sub(t, a));
    if (fabs(area0) + fabs(area1) < 1e-6)
        return;
    Scene *s = b->scene;
    for (int k = -1; k <= 1; k += 2) {
        double z = depth * k;
        uint32_t mat = k == 1 ? front : back;
        V3 x = location(e, a.x, a.y, z), y = location(e, c.x, c.y, z), u = location(e, d.x, d.y, z),
           v0 = location(e, t.x, t.y, z);
        if (fabs(area0) > 1e-6) {
            if (area0 * k * b->exterior > 0)
                s->triangle(s->user, x, y, u, mat);
            else
                s->triangle(s->user, u, y, x, mat);
        }
        if (fabs(area1) > 1e-6) {
            if (area1 * k * b->exterior > 0)
                s->triangle(s->user, x, u, v0, mat);
            else
                s->triangle(s->user, v0, u, x, mat);
        }
    }
    model_quad(s, location(e, a.x, a.y, -depth), location(e, a.x, a.y, depth), location(e, c.x, c.y, depth),
               location(e, c.x, c.y, -depth), b->plaster);
}
static void arch_fill(OpeningBuild *b, Elevation e, V *q, int n) {
    if (n == 4)
        return;
    uint32_t front = wall_paint(b, true), back = wall_paint(b, false);
    double half = b->width * .5, high = b->height;
    if (is(b->r, "family", "shaped")) {
        for (int i = 0; i < n; i++) {
            V a = q[i], c = q[(i + 1) % n];
            V corner = v((a.x + c.x) > 0 ? half : -half, (a.y + c.y) > high ? high : 0);
            corner_piece(b, e, a, c, corner, corner, b->depth, front, back);
        }
    } else {
        for (int i = 2; i < n - 1; i++)
            corner_piece(b, e, q[i], q[i + 1], v(q[i + 1].x, high), v(q[i].x, high), b->depth, front, back);
    }
}
static void casing_band(OpeningBuild *b, Elevation e, V *q, int n, int side, double from, double to,
                        double start, double end, bool bottom) {
    V outer[64], inner[64];
    if (to - from < .001 || !inner_profile(q, n, -to, outer) || !inner_profile(q, n, -from, inner))
        return;
    bool shaped = is(b->r, "family", "shaped");
    if (!shaped && !bottom) {
        outer[0].y = outer[1].y = inner[0].y = inner[1].y = 0;
    }
    for (int k = 0; k < 2; k++)
        if (flag(b->opening, k ? "mullR" : "mullL")) {
            for (int i = 0; i < n; i++) {
                double limit = b->width * .5 + 1;
                if (k) {
                    outer[i].x = fmin(outer[i].x, limit);
                    inner[i].x = fmin(inner[i].x, limit);
                } else {
                    outer[i].x = fmax(outer[i].x, -limit);
                    inner[i].x = fmax(inner[i].x, -limit);
                }
            }
        }
    border(b, e, outer, inner, n, side * (b->depth + start), side * (b->depth + end), b->trim,
           bottom || shaped);
}
static void casing_face(OpeningBuild *b, Elevation e, V *q, int n, int side, bool bottom) {
    bool outside = side == 1 && b->outside;
    Json *c = get(b->r, "casing"), *lintel = get(b->r, "lintel");
    const char *name = outside ? "exterior" : "interior";
    const char *style = text(c, outside ? "extStyle" : "style");
    double w = clamp(num(c, outside ? "extWidth" : "width"), .5, 16);
    if (flag(c, name) && !SAME(style, "none")) {
        double thick = SAME(style, "brickmould") ? 1.25 : .7;
        casing_band(b, e, q, n, side, 0, w, 0, thick, bottom);
        if (SAME(style, "colonial")) {
            casing_band(b, e, q, n, side, w * .12, w * .22, thick, thick + .13, bottom);
            casing_band(b, e, q, n, side, w * .72, w * .94, thick, thick + .22, bottom);
            casing_band(b, e, q, n, side, w * .87, w, thick + .22, thick + .32, bottom);
        } else if (SAME(style, "brickmould")) {
            casing_band(b, e, q, n, side, w * .42, w, thick, thick + .3, bottom);
            casing_band(b, e, q, n, side, w * .06, w * .22, thick, thick + .15, bottom);
        } else if (SAME(style, "craftsman") && n == 4) {
            double span = b->width * .5 + w + 1, h = b->height + w;
            elevation_box(b, e, -span, h, span, h + 1.25, side * b->depth, side * (b->depth + 1.4), b->trim);
            elevation_box(b, e, -span, b->height, span, b->height + .65, side * b->depth, side * (b->depth + 1),
                          b->trim);
        }
    } else
        w = 0;
    if (flag(lintel, name)) {
        double span = b->width * .5 + w + clamp(num(lintel, "extend"), 0, 6), y = b->height + w;
        elevation_box(b, e, -span, y, span, y + clamp(num(lintel, "width"), 1, 16), side * b->depth,
                      side * (b->depth + 1.5), b->trim);
    }
}
static void surround_opening(OpeningBuild *b, Elevation e, V *q, int n, V inner[64], double jamb) {
    Json *r = b->r, *casing = get(r, "casing");
    const char *f = text(r, "family"), *trim = text(r, "sillTrim");
    bool auto0 = SAME(trim, "auto"), niche = SAME(f, "niche"), shower = SAME(f, "shower");
    bool stool = b->window && (auto0 || SAME(trim, "stool-apron") || SAME(trim, "both"));
    bool sill = b->outside && (auto0 || SAME(trim, "exterior") || SAME(trim, "both"));
    double h = b->depth, x = b->width * .5;
    if (!inner_profile(q, n, jamb, inner))
        memcpy(inner, q, (size_t)n * sizeof(V));
    if (!b->window) {
        inner[0].y = inner[1].y = 0;
    }
    if (niche) {
        double back = clamp(num(r, "nicheDepth"), 0, fmax(0, 2 * h - 1)) - h;
        profile_solid(b->scene, e, q, n, back, h, wall_paint(b, false));
        profile_solid(b->scene, e, q, n, h, h + .005, wall_paint(b, true));
    } else {
        double depth = shower ? .75 : h;
        border(b, e, q, inner, n, -depth, depth,
               shower               ? b->hardware
               : SAME(f, "wrapped") ? b->plaster
                                    : b->frame,
               b->window);
        if (!SAME(f, "wrapped") && !shower && !SAME(f, "garage")) {
            V stop[64];
            if (inner_profile(inner, n, .35, stop)) {
                if (!b->window)
                    stop[0].y = stop[1].y = 0;
                border(b, e, inner, stop, n, -.375, .375, b->frame, b->window);
            }
        }
    }
    if (shower) {
        elevation_box(b, e, -x, 0, x, .4, -h, h, b->hardware);
        return;
    }
    casing_face(b, e, q, n, -1, b->window && !stool);
    casing_face(b, e, q, n, 1, b->window && !sill);
    if (stool) {
        double cw =
            flag(casing, "interior") && !is(casing, "style", "none") ? clamp(num(casing, "width"), .5, 16) : 0;
        double l = flag(b->opening, "mullL") ? -x - 1 : -x - cw - .75,
               u = flag(b->opening, "mullR") ? x + 1 : x + cw + .75;
        elevation_box(b, e, l, -.75, u, 0, -h - 1.25, 0, b->trim);
        elevation_box(b, e, l + .5, -.75 - fmax(2.5, .9 * cw), u - .5, -.75, -h - .6, -h, b->trim);
    }
    if (sill && b->window) {
        double ext = flag(casing, "exterior") && !is(casing, "extStyle", "none")
                         ? clamp(num(casing, "extWidth"), .5, 16)
                         : 0;
        elevation_box(b, e, -x - ext - 1, -1.25, x + ext + 1, 0, h - 1.5, h + 1.75, b->trim);
    }
    if (b->door && sill)
        elevation_box(b, e, -x + jamb, 0, x - jamb, .6, -h + .5, h + 1.1, b->frame);
    if (SAME(f, "pass-through"))
        elevation_box(b, e, -x - 4, -1.25, x + 4, .01, -h - 3, h + 3, b->trim);
}

static void raised_panel(OpeningBuild *b, Elevation e, double left, double floor, double right, double top,
                         double half, bool raised) {
    if (right - left < .1 || top - floor < .1)
        return;
    double bevel = fmin(1.35, fmin(right - left, top - floor) * .24);
    double core = half * (raised ? .58 : .45);
    elevation_box(b, e, left, floor, right, top, -core, core, b->leaf);
    if (!raised)
        return;
    for (int sign = -1; sign <= 1; sign += 2) {
        double rim = core * sign, face = (half + .08) * sign;
        V3 a[4], c[4];
        for (int k = 0; k < 4; k++) {
            bool east = k == 1 || k == 2, up = k >= 2;
            double x = east ? right : left, y = up ? top : floor;
            a[k] = location(e, x, y, rim);
            c[k] = location(e, x + (east ? -bevel : bevel), y + (up ? -bevel : bevel), face);
        }
        for (int k = 0; k < 4; k++) {
            int next = (k + 1) % 4;
            model_quad(b->scene, a[k], a[next], c[next], c[k], b->leaf);
        }
        model_quad(b->scene, c[0], c[1], c[2], c[3], b->leaf);
    }
}
static void barn_leaf(OpeningBuild *b, Elevation e, double w, double h, double t) {
    int n = (int)clamp(round(w / 6.5), 3, 64);
    double brace = fmin(5.5, w / 6);
    elevation_box(b, e, .5, .5, w - .5, h - .5, -t * .4, t * .4, b->leaf);
    for (int i = 0; i < n; i++)
        elevation_box(b, e, i * w / n + .06, 0, (i + 1) * w / n - .06, h, -t, t, b->leaf);
    elevation_box(b, e, 0, 0, w, brace, t, t + .6, b->leaf);
    elevation_box(b, e, 0, h - brace, w, h, t, t + .6, b->leaf);
    elevation_box(b, e, 0, brace, brace, h - brace, t, t + .6, b->leaf);
    elevation_box(b, e, w - brace, brace, w, h - brace, t, t + .6, b->leaf);
    profile_bar(b, e, v(brace, brace), v(w - brace, h - brace), brace * .9, t, t + .6, b->leaf);
}
static void panel_design(OpeningBuild *b, Elevation e, double w, double h, double t) {
    const char *design = text(b->opening, "design");
    if (!*design)
        design = text(b->style, "design");
    if (is(b->r, "family", "sliding"))
        design = "full-lite";
    if (SAME(design, "glass-slab") || SAME(design, "flush-glass")) {
        V q[] = {{0, 0}, {w, 0}, {w, h}, {0, h}};
        glass_pane(b, e, q, 4, 0, 2 * t);
        return;
    }
    if (w < 4 || h < 16 || SAME(design, "slab") || !*design) {
        elevation_box(b, e, 0, 0, w, h, -t, t, b->leaf);
        return;
    }
    if (SAME(design, "barn")) {
        barn_leaf(b, e, w, h, t);
        return;
    }
    bool six = SAME(design, "six-panel"), half = SAME(design, "half-lite"), full = SAME(design, "full-lite"),
         shaker = SAME(design, "shaker"), craft = SAME(design, "craftsman"), louver = SAME(design, "louvered");
    bool narrow = w < 22;
    double stile = fmin(narrow ? 3 : 4.5, w / 5) + (shaker || craft ? .5 : 0);
    if (is(b->r, "family", "sliding"))
        stile = fmin(w / 5, 2.25);
    double left = stile, right = w - stile, top = h - (full || half ? stile : shaker || craft ? 5 : 4.5);
    double bottom = fmin(louver ? 8 : 9, h * (louver ? .1 : .11));
    double lock = fmin(8, h * .1), avail = top - bottom - lock - 4.5;
    double gaps[2] = {0}, rail[2] = {0};
    int bands = 1;
    if (six && avail > 3) {
        gaps[0] = bottom + avail * .36;
        rail[0] = lock;
        gaps[1] = gaps[0] + lock + avail * .44;
        rail[1] = 4.5;
        bands = 3;
    } else if (shaker || half || craft || (louver && h > 60)) {
        rail[0] = shaker ? lock : half ? 7 : craft ? 5 : 4.5;
        gaps[0] = shaker  ? h * .42 - lock * .5
                  : half  ? fmin(40, h * .48) - 3.5
                  : craft ? top - fmin(22, h * .27) - 5
                          : h * .5 - 2.25;
        rail[0] = fmin(rail[0], top - bottom - 2);
        gaps[0] = clamp(gaps[0], bottom + 1, top - rail[0] - 1);
        bands = 2;
    }
    elevation_box(b, e, 0, 0, left, h, -t, t, b->leaf);
    elevation_box(b, e, right, 0, w, h, -t, t, b->leaf);
    elevation_box(b, e, left, 0, right, bottom, -t, t, b->leaf);
    elevation_box(b, e, left, top, right, h, -t, t, b->leaf);
    double y0 = bottom;
    for (int i = 0; i < bands; i++) {
        double y1 = i + 1 == bands ? top : gaps[i];
        if (full || ((half || craft) && i == 1)) {
            sash_panel(b, e, left, y0, right, y1, .6, 1.2 * t, 0, b->leaf);
            if (craft) {
                for (int j = 1; j <= 2; j++) {
                    double x = left + (right - left) * j / 3;
                    elevation_box(b, e, x - .38, y0, x + .38, y1, -.6, .6, b->leaf);
                }
                elevation_box(b, e, left - 1, y0 - 1.5, right + 1, y0, t, t + 1.7, b->leaf);
            }
        } else if (louver) {
            int slats = (int)clamp(round((y1 - y0) / 1.45), 1, 96);
            double pitch = (y1 - y0) / slats;
            for (int j = 0; j < slats; j++) {
                double y = y0 + (j + .5) * pitch;
                Elevation blade = tilt_plane(e, y, 0, PI / 6);
                elevation_box(b, blade, left, y - pitch * .55, right, y + pitch * .55, -.12, .12, b->leaf);
            }
        } else if (!narrow && (six || half || craft)) {
            double mid = w * .5, gap = fmin(2.25, (right - left) / 12);
            raised_panel(b, e, left, y0, mid - gap, y1, t, !craft);
            elevation_box(b, e, mid - gap, y0, mid + gap, y1, -t, t, b->leaf);
            raised_panel(b, e, mid + gap, y0, right, y1, t, !craft);
        } else
            raised_panel(b, e, left, y0, right, y1, t, !shaker && !craft);
        if (i + 1 < bands) {
            elevation_box(b, e, left, y1, right, y1 + rail[i], -t, t, b->leaf);
            y0 = y1 + rail[i];
        }
    }
}

static void pin(OpeningBuild *b, Elevation e, double x, double y, double z0, double z1, double radius) {
    cylinder_model(b->scene, location(e, x, y, z0), location(e, x, y, z1), radius, radius, 16, b->hardware);
}
static void pull_handle(OpeningBuild *b, Elevation e, double x, double y, double z, double sign,
                        double length0) {
    double lo = y - length0 * .5, hi = y + length0 * .5;
    pin(b, e, x, lo, z, z + sign * 1.45, .25);
    pin(b, e, x, hi, z, z + sign * 1.45, .25);
    cylinder_model(b->scene, location(e, x, lo - .5, z + sign * 1.45), location(e, x, hi + .5, z + sign * 1.45),
                   .36, .36, 12, b->hardware);
}
static void hardware(OpeningBuild *b, Elevation e, double w, double h, double half, int panel) {
    Json *r = b->r;
    if (w < 5 || h < 16 || is(r, "family", "fixed-door"))
        return;
    double y = fmin(35.5, h * .58), x = w - fmin(2.75, w * .25);
    if (is(r, "family", "pocket") || is(r, "family", "bypass")) {
        if ((is(r, "family", "pocket") && flag(b->opening, "hingeAtB")) || panel)
            x = w - x;
        for (int k = -1; k <= 1; k += 2) {
            pin(b, e, x, y, half * k, (half + .15) * k, 1.25);
            pin(b, e, x, y, (half + .15) * k, (half + .22) * k, 1);
        }
    } else if (is(r, "family", "barn")) {
        double grip = flag(b->opening, "hingeAtB") ? 4 : w - 4;
        pull_handle(b, e, grip, y, half, 1, 15);
        elevation_box(b, e, grip - .6, y - 2, grip + .6, y + 2, -half - .25, -half, b->hardware);
        for (int k = 0; k < 2; k++) {
            double cx = k ? w - 5 : 5, wheel = h + 4.85, track = half - 1.9;
            elevation_box(b, e, cx - .75, h - 12, cx + .75, wheel + 1.4, half, half + .25, b->hardware);
            pin(b, e, cx, wheel, track - .5, track + .5, 1.6);
            pin(b, e, cx, wheel, track - .5, half + .35, .3);
        }
    } else if (is(r, "family", "sliding")) {
        int moving = num(b->style, "panels") == 3 || flag(b->opening, "hingeAtB") ? 1 : 0;
        if (panel != moving)
            return;
        for (int k = -1; k <= 1; k += 2)
            pull_handle(b, e, moving ? w - 1.25 : 1.25, y, k * half, k, 9);
    } else if (is(r, "family", "bifold")) {
        if (panel % 2) {
            pin(b, e, x, y, half, half + 1, .3);
            pin(b, e, x, y, half + 1, half + 1.7, .75);
        }
    } else {
        for (int i = 0; i < 3; i++) {
            double cy = i == 0 ? 6 : i == 1 ? h / 2 : h - 6;
            cylinder_model(b->scene, location(e, .08, cy - 1.7, half), location(e, .08, cy + 1.7, half), .24,
                           .24, 12, b->hardware);
            elevation_box(b, e, .08, cy - 1.7, 1.4, cy + 1.7, half, half + .06, b->hardware);
        }
        if (is(r, "family", "shower")) {
            pull_handle(b, e, x, y, half, 1, 10);
            pull_handle(b, e, x, y, -half, -1, 10);
            return;
        }
        for (int k = -1; k <= 1; k += 2) {
            pin(b, e, x, y, k * half, k * (half + .3), 1.25);
            pin(b, e, x, y, k * (half + .3), k * (half + 1.65), .45);
            if (b->outside && k == 1) {
                pin(b, e, x, y + 5.5, half, half + .65, 1.25);
                pin(b, e, x, y + 5.5, half + .65, half + .72, .48);
                pull_handle(b, e, x, y - 5, half, 1, 9);
            } else {
                cylinder_model(b->scene, location(e, x, y, k * (half + 1.65)),
                               location(e, fmax(1, x - 4), y, k * (half + 1.65)), .4, .32, 12, b->hardware);
                if (b->outside) {
                    pin(b, e, x, y + 5.5, -half, -half - .5, 1.25);
                    elevation_box(b, e, x - 1, y + 5.2, x + 1, y + 5.8, -half - .95, -half - .5, b->hardware);
                }
            }
        }
    }
}
static void transom(OpeningBuild *b, Elevation e, V *inner, int n, double top) {
    V pane[64];
    int count0 = clip_polygon(inner, n, v(0, 1), top + 1.75, pane, 64);
    double span = b->width * .5 - .75;
    elevation_box(b, e, -span, top, span, top + 1.75, -b->depth, b->depth, b->frame);
    if (count0 >= 3)
        glazed_panel(b, e, pane, count0, 0, 1.4, 1.8, b->leaf);
}
static void garage_panel(OpeningBuild *b, Elevation e) {
    double x = b->width * .5 - .75, h = b->height - .75, t = b->depth;
    int n = h > 90 ? 5 : 4, across = (int)clamp(round(b->width / 24), 2, 36);
    double height = h / n, width = 2 * x / across;
    double lift = flag(b->r, "showOpen3d") ? clamp(num(b->r, "openPct") * .01, 0, 1) * h : 0;
    for (int i = 0; i < n; i++) {
        double low = i * height + lift;
        double leg = fmin(1, fmax(0, (low + height - h) / height));
        double angle = -acos(1 - leg);
        double back = -t + 1.4 - fmax(0, low - h);
        Elevation p = tilt_plane(shift_plane(e, 0, fmin(low, h), back), 0, 0, angle);
        bool glazed = i == n - 1 && flag(b->r, "garageWindows");
        if (!glazed)
            elevation_box(b, p, -x, .12, x, height - .12, -.875, .875, b->leaf);
        for (int k = 0; k < across; k++) {
            double left = k * width - x;
            if (glazed)
                sash_panel(b, p, left, .12, left + width, height - .12, 2.4, 1.75, 0, b->leaf);
            else
                raised_panel(b, shift_plane(p, 0, 0, .99), left + 1.25, 2.5, left + width - 1.25, height - 2.5,
                             .5, true);
        }
        if (!i)
            elevation_box(b, p, -4, 4, 4, 5, .875, 2, b->hardware);
        for (int k = -1; k <= 1; k += 2)
            pin(b, p, k * (x - 1.5), height - .8, -1.4, -.8, .75);
    }
    double ceiling = fmin(h + 6, number(b->wall, "height", h + 12) - num(b->opening, "sill") - 2);
    for (int k = -1; k <= 1; k += 2) {
        double at0 = k * (x + 2);
        elevation_box(b, e, at0 - .75, 0, at0 + .75, ceiling, -t - 3, -t - 1.5, b->hardware);
        elevation_box(b, e, at0 - .75, ceiling, at0 + .75, ceiling + 1.5, -t - h - 18, -t - 1.5, b->hardware);
    }
    elevation_box(b, e, -5, ceiling - 5, 5, ceiling + 1, -t - h - 22, -t - h - 6, b->hardware);
    elevation_box(b, e, -.8, ceiling - 1, .8, ceiling, -t - h - 6, -t, b->hardware);
}
static void doors(OpeningBuild *b, Elevation e, V *inner, int n) {
    Json *r = b->r;
    if (is(r, "family", "garage")) {
        garage_panel(b, e);
        return;
    }
    Leaf leaves[8];
    int count0 = opening_panels(b->scene->plan, b->style, b->wall, b->opening, r, b->exterior, true, leaves);
    double half = clamp(num(r, "thickness"), .25, 4) * .5;
    double clear = b->width - 1.5;
    if (!count0 || clear < .1)
        return;
    bool entry = is(r, "family", "entry"), slide = is(r, "family", "sliding"), fold = is(r, "family", "bifold");
    double head = leaves[0].high;
    double limit = num(r, "rise") > 0 ? num(r, "spring") : b->height - .75;
    if (entry)
        head = fmin(80, limit - .75);
    if (num(r, "rise") > 0 && !entry)
        head = limit - 1.75;
    if (entry && clear >= 52) {
        double dw = fmin(36, clear - 25), sl = (clear - dw - 5) * .5;
        for (int k = -1; k <= 1; k += 2) {
            double center = k * (dw * .5 + 2.5 + sl * .5), post = k * (dw * .5 + 1.25);
            elevation_box(b, e, post - 1.25, 0, post + 1.25, head, -b->depth, b->depth, b->frame);
            sash_panel(b, e, center - sl * .5, .5, center + sl * .5, head, 2, 1.8, 0, b->leaf);
        }
    }
    if (num(r, "rise") > 0 || (entry && limit - head > 8))
        transom(b, e, inner, n, head);
    if (slide || fold || is(r, "family", "bypass")) {
        elevation_box(b, e, -clear * .5, b->height - 1.4, clear * .5, b->height - .75, -1.8, 1.8, b->hardware);
        if (slide)
            elevation_box(b, e, -clear * .5, 0, clear * .5, .75, -1.8, 1.8, b->hardware);
    }
    if (is(r, "family", "barn")) {
        double length0 = 2 * (b->width + 4) + 4;
        double a = flag(b->opening, "hingeAtB") ? -b->width * .5 - 2 : b->width * .5 + 2 - length0;
        double y = head + 2.5, z = b->depth;
        int side = (flag(b->opening, "swingRight") ? -1 : 1) * b->exterior;
        elevation_box(b, e, a, y - .75, a + length0, y + .75, (z + 1.5) * side, (z + 1.9) * side, b->hardware);
        for (int k = 0; k < 3; k++)
            pin(b, e, a + 2 + k * (length0 * .5 - 2), y, z * side, (z + 1.5) * side, .45);
        for (int k = 0; k < 2; k++) {
            double edge = k ? a + length0 : a - .6;
            elevation_box(b, e, edge, y - .4, edge + .6, y + 1.6, (z + 1.3) * side, (z + 2.1) * side,
                          b->hardware);
        }
    }
    for (int i = 0; i < count0; i++) {
        Leaf d = leaves[i];
        V axis = unit(sub(d.b, d.a));
        int face = b->exterior;
        if (is(r, "family", "barn"))
            face = flag(b->opening, "swingRight") ? -1 : 1;
        bool hinged =
            is(r, "family", "hinged") || is(r, "family", "double") || entry || is(r, "family", "shower");
        if (hinged)
            face = (dot(sub(d.closed, d.a), unit(vec(b->wall))) < 0 ? -1 : 1) *
                   (flag(b->opening, "swingRight") ? -1 : 1);
        double gap = hinged ? (count0 == 2 ? .12 : .25) : 0;
        double width = dist(d.a, d.b) - gap, height = head - d.low - (hinged ? .25 : 0);
        if (width < .1 || height < .1)
            continue;
        Elevation leaf = elevation(d.a, axis, face, b->base + d.low);
        if (hinged)
            leaf = shift_plane(leaf, 0, 0, -half);
        panel_design(b, leaf, width, height, half);
        hardware(b, leaf, width, height, half, i);
    }
}

static void window_panes(OpeningBuild *b, Elevation e, V *inner, int n) {
    Json *r = b->r;
    double sw = clamp(num(r, "sashWidth"), .5, 6);
    bool hung = is(r, "family", "double-hung") || is(r, "family", "single-hung");
    bool casement = is(r, "family", "casement"), awning = is(r, "family", "awning"),
         hopper = is(r, "family", "hopper");
    bool arched = num(r, "rise") > 0;
    Leaf leaves[8];
    int cells = opening_panels(b->scene->plan, b->style, b->wall, b->opening, r, b->exterior, true, leaves);
    if (!cells) {
        glazed_panel(b, e, inner, n, 0, .7, 1.5, b->frame);
        return;
    }
    double angle = flag(r, "showOpen3d") ? clamp(num(r, "openAngle"), 0, 90) * PI / 180 : 0;
    for (int i = 0; i < cells; i++) {
        Leaf l = leaves[i];
        double span = dist(l.a, l.b);
        int sash = hung ? (i % 2 ? 1 : -1) : 0;
        double rail = sw + (casement || awning || hopper ? .5 : 0);
        Elevation pane = elevation(l.a, sub(l.b, l.a), b->exterior, b->base);
        if (awning || hopper)
            pane = tilt_plane(pane, awning ? l.high : l.low, awning ? .9 : -.9, -angle);
        sash_panel(b, pane, 0, l.low, span, l.high, rail, hung ? 1.5 : 1.8, sash, b->frame);
        if (hung && sash < 0) {
            elevation_box(b, pane, span * .5 - 1.2, l.high, span * .5 + 1.2, l.high + .48, -.75, .25,
                          b->hardware);
            for (int k = 0; k < 2; k++) {
                double x = k ? span - 5 : 5;
                if (x > .8 && x < span - .8)
                    elevation_box(b, pane, x - .8, l.low + .6, x + .8, l.low + 1.4, -1.25, -.75, b->hardware);
            }
        } else if ((casement && !(cells == 3 && i == 1)) || awning || hopper) {
            double y = hopper ? l.high - 1.2 : l.low + 1.2;
            double x = casement ? fmax(.5, span - 4) : span * .5;
            elevation_box(b, pane, x - 1.5, y - .6, x + 1.5, y + .6, -1.55, -.9, b->hardware);
            pin(b, pane, x, y, -2.2, -1.55, .28);
            elevation_box(b, pane, x - .3, y - .28, x + 2.6, y + .28, -2.4, -1.98, b->hardware);
        }
    }
    double frame = clamp(num(r, "frameWidth"), .5, 6);
    int columns = hung ? cells / 2 : casement ? cells : 1;
    double top = arched ? num(r, "spring") - 1 : b->height - frame;
    for (int j = 1; j < columns; j++) {
        double mull = hung ? 2 : 1.75;
        double cell = (b->width - 2 * frame + mull) / columns;
        double x = -b->width * .5 + frame + cell * j;
        elevation_box(b, e, x - mull, frame, x, top, -1.8, 1.8, b->frame);
    }
    if (arched)
        transom(b, e, inner, n, top);
}
static Elevation turn_pane(Elevation e, double pivot, double angle) {
    V3 at = location(e, pivot, 0, 0), u = e.x, out = e.z;
    e.x = plus(times(u, cos(angle)), times(out, sin(angle)));
    e.z = plus(times(u, -sin(angle)), times(out, cos(angle)));
    e.at = plus(at, times(e.x, -pivot));
    return e;
}
static void projecting_section(OpeningBuild *b, Elevation e, int index, int count0, double length0, double h) {
    Json *r = b->r;
    bool garden = is(r, "family", "garden"), right = index + 1 == count0;
    double jamb = garden ? .75 : 1.5;
    double a = index ? 1.75 : .5, c = length0 - (right ? .5 : 1.75);
    if (c - a < 2 || h < 2)
        return;
    V outline[] = {{a, 0}, {c, 0}, {c, h}, {a, h}}, inner[64];
    if (!inner_profile(outline, 4, jamb, inner))
        return;
    border(b, e, outline, inner, 4, garden ? -1 : -1.75, garden ? 1 : 1.75, b->frame, true);
    const char *style = bay_style(r, index, count0);
    bool hung = SAME(style, "double-hung") || SAME(style, "window-single-hung");
    double left = inner[0].x, low = inner[0].y, end = inner[2].x, high = inner[2].y;
    double sw = clamp(num(r, "sashWidth"), .5, 6);
    if (hung) {
        double mid = low + (high - low) * clamp(num(r, "bottomSash"), 20, 80) * .01;
        double pct = flag(r, "showOpen3d") ? clamp(num(r, "openPct") * .01, 0, 1) : 0;
        double lift = pct * fmax(0, fmin(high - mid, mid - low - 2 * sw));
        sash_panel(b, shift_plane(e, 0, 0, .8), left, mid - .6, end, high, sw, 1.4, 1, b->frame);
        sash_panel(b, shift_plane(e, 0, lift, -.8), left, low, end, mid + .6, sw, 1.4, -1, b->frame);
    } else if (SAME(style, "window-awning") || SAME(style, "window-casement")) {
        double angle = flag(r, "showOpen3d") ? clamp(num(r, "openAngle"), 0, 90) * PI / 180 : 0;
        Elevation panel = SAME(style, "window-awning")
                              ? tilt_plane(e, high, .9, -angle)
                              : turn_pane(e, right ? end : left, right ? -angle : angle);
        sash_panel(b, panel, left, low, end, high, sw + .5, 1.8, 0, b->frame);
        double mid = (left + end) * .5;
        elevation_box(b, panel, mid - 1.25, low + .7, mid + 1.25, low + 1.7, -1.5, -.9, b->hardware);
    } else
        glazed_panel(b, e, inner, 4, 0, .35, 1.1, b->frame);
}

static void projecting_window(OpeningBuild *b, Elevation e, V *points, int n) {
    double h = b->height, depth = b->depth, max0 = 0;
    bool garden = is(b->r, "family", "garden");
    Elevation horizontal = {e.at, e.x, e.z, e.y};
    V footprint0[16], roof[16];
    for (int i = 0; i <= n; i++) {
        max0 = fmax(max0, points[i].y);
        footprint0[i] = v(points[i].x, points[i].y + depth);
        if (i == 0)
            roof[i] = v(points[i].x - 3, depth);
        else if (i == n)
            roof[i] = v(points[i].x + 3, depth);
        else {
            V n0 = perp(unit(sub(points[i], points[i - 1]))), n1 = perp(unit(sub(points[i + 1], points[i])));
            V u = unit(add(n0, n1));
            roof[i] = add(footprint0[i], mul(u, 3.25 / fmax(.4, dot(u, n0))));
        }
    }
    footprint0[n + 1] = v(b->width * .5, -depth);
    footprint0[n + 2] = v(-b->width * .5, -depth);
    profile_solid(b->scene, horizontal, footprint0, n + 3, -1.5, 0, b->trim);
    if (!garden)
        profile_solid(b->scene, horizontal, footprint0, n + 3, h - .75, h, b->trim);
    for (int i = 0; i < n; i++) {
        V at0 = footprint0[i], span = sub(footprint0[i + 1], at0);
        if (length(span) < .1)
            continue;
        Elevation section = turn_pane(shift_plane(e, at0.x, 0, at0.y), 0, atan2(span.y, span.x));
        projecting_section(b, section, i, n, length(span), garden ? h - 2 : h);
        if (i) {
            double t = garden ? .9 : 1.6;
            elevation_box(b, e, at0.x - t, 0, at0.x + t, h, at0.y - t, at0.y + t, b->frame);
        }
    }
    if (garden) {
        Scene glass = *b->scene;
        if (b->transparent && glass.glass)
            glass.triangle = glass.glass;
        profile_solid(&glass, horizontal, footprint0, n + 1, h * .48, h * .48 + .3, b->glass);
        double left = -b->width * .5, right = -left;
        V3 a = location(e, left, h + 1, depth), c = location(e, right, h + 1, depth),
           d = location(e, right, h - 2, depth + max0), f = location(e, left, h - 2, depth + max0);
        model_quad(&glass, a, c, d, f, b->glass);
        glass.triangle(glass.user, a, f, location(e, left, h - 2, depth), b->glass);
        glass.triangle(glass.user, c, location(e, right, h - 2, depth), d, b->glass);
        cylinder_model(b->scene, a, f, .65, .65, 8, b->frame);
        cylinder_model(b->scene, c, d, .65, .65, 8, b->frame);
        cylinder_model(b->scene, d, f, .65, .65, 8, b->frame);
    } else {
        double skirt = fmin(12, num(b->opening, "sill"));
        if (skirt > 1.5) {
            uint32_t paint = part_color(b, "skirt", "trim-white", 0xece9df);
            profile_solid(b->scene, horizontal, footprint0, n + 1, -skirt, -1.5, paint);
        }
        uint32_t mat = part_color(b, "roof", "roof-shingle-charcoal", 0x555654);
        profile_solid(b->scene, horizontal, roof, n + 1, h, h + 2.5, b->trim);
        double at0 = h + 2.5, room = num(b->wall, "height") - num(b->opening, "sill") - at0 - 1;
        double top = at0 + fmax(2, fmin((max0 + 3.25) * .5, room));
        for (int i = 0; i < n; i++) {
            V3 a = location(e, roof[i].x, at0, roof[i].y), c = location(e, roof[i + 1].x, at0, roof[i + 1].y);
            V3 t0 = location(e, roof[i].x, top, depth), t1 = location(e, roof[i + 1].x, top, depth);
            if (!i)
                b->scene->triangle(b->scene->user, a, c, t1, mat);
            else if (i + 1 == n)
                b->scene->triangle(b->scene->user, a, c, t0, mat);
            else
                model_quad(b->scene, a, c, t1, t0, mat);
        }
    }
}
static void shutters(OpeningBuild *b, Elevation e) {
    Json *shutter = get(b->r, "shutters");
    if (!b->window || is(shutter, "style", "none") || !*text(shutter, "style"))
        return;
    double w = clamp(num(shutter, "width") > 0 ? num(shutter, "width") : b->width * .5, .1, 48);
    double h = b->height, z = b->depth + 1;
    uint32_t paint = part_color(b, "shutter", "shutter-paint", 0x3c5050);
    for (int i = 0; i < 2; i++) {
        double a = (i ? 1 : -1) * (b->width * .5 + 4) - (i ? 0 : w), end = a + w;
        if (is(shutter, "style", "board")) {
            for (int k = 0; k < 3; k++)
                elevation_box(b, e, a + w * k / 3 + .07, 0, a + w * (k + 1) / 3 - .07, h, z, z + 1, paint);
            for (int k = 0; k < 2; k++)
                elevation_box(b, e, a, h * (k ? .8 : .2) - 1.5, end, h * (k ? .8 : .2) + 1.5, z + 1, z + 1.7,
                              paint);
        } else {
            double rail = fmin(2, w * .22);
            elevation_box(b, e, a, 0, a + rail, h, z, z + 1.4, paint);
            elevation_box(b, e, end - rail, 0, end, h, z, z + 1.4, paint);
            for (int k = 0; k < 3; k++) {
                double y = k * (h - rail) * .5;
                elevation_box(b, e, a + rail, y, end - rail, y + rail, z, z + 1.4, paint);
                if (k == 2)
                    continue;
                double hi = y + (h - rail) * .5;
                if (is(shutter, "style", "louvered")) {
                    int count0 = (int)clamp(ceil((hi - y) / 1.85), 1, 96);
                    for (int j = 0; j < count0; j++) {
                        double space = (hi - y - rail) / count0, mid = y + rail + (j + .5) * space;
                        Elevation blade = tilt_plane(e, mid, z + .7, -PI / 6);
                        elevation_box(b, blade, a + rail, mid - space * .55, end - rail, mid + space * .55,
                                      z + .57, z + .83, paint);
                    }
                } else {
                    elevation_box(b, e, a + rail, y + rail, end - rail, hi, z + .2, z + .9, paint);
                    elevation_box(b, e, a + rail + .75, y + rail + .75, end - rail - .75, hi - .75, z + .9,
                                  z + 1.2, paint);
                }
            }
        }
    }
}
static void coverings(OpeningBuild *b, Elevation e) {
    if (!visible(b->scene->plan, "window-treatments", true))
        return;
    Json *own = get(b->opening, "treatments");
    if ((*text(own, "blinds") && !is(own, "blinds", "none")) ||
        (*text(own, "curtains") && !is(own, "curtains", "none"))) {
        treatment_model(b->scene, b->opening, b->wall, b->base);
        return;
    }
    Json *t = get(b->r, "treatment");
    if (!*text(t, "kind") || is(t, "kind", "none"))
        return;
    double x = b->width * .5, h = b->height, z = -b->depth - 3;
    uint32_t paint = part_color(b, "treatment", "", color(text(t, "color"), 0xe9e2d4));
    if (is(t, "kind", "blinds")) {
        int rows = (int)clamp(ceil(h / 2), 1, 180);
        for (int i = 0; i < rows; i++) {
            double y = h * (i + .5) / rows;
            elevation_box(b, tilt_plane(e, y, z, .65), -x, y - .92, x, y + .92, z - .13, z + .13, paint);
        }
    } else if (is(t, "kind", "shade"))
        elevation_box(b, e, -x, h * .35, x, h, z - .1, z + .1, paint);
    else {
        if (!is(t, "kind", "valance")) {
            cylinder_model(b->scene, location(e, -x - 4, h + 4, z), location(e, x + 4, h + 4, z), .6, .6, 12,
                           b->hardware);
            for (int k = -1; k <= 1; k += 2)
                for (int i = 0; i < 24; i++) {
                    double a = x - i * x / 48, u = x - (i + 1) * x / 48;
                    V slat[] = {{k * a, z}, {k * u, z + .68}, {k * u, z + .83}, {k * a, z + .15}};
                    if (i % 2) {
                        slat[0].y += .68;
                        slat[1].y -= .68;
                        slat[2].y -= .68;
                        slat[3].y += .68;
                    }
                    Elevation horizontal = {e.at, e.x, e.z, e.y};
                    profile_solid(b->scene, horizontal, slat, 4, -fmin(4, num(b->opening, "sill")), h + 4,
                                  paint);
                }
        }
        if (!is(t, "kind", "curtains"))
            elevation_box(b, e, -x - 3, h - 8, x + 3, h + 4, z - 1.5, z, paint);
    }
}

static void unit_model(Scene *s, Json *o, Json *w, double sill, Json *parts) {
    double base = sill - num(o, "sill"), th = num(w, "thickness");
    Scene part_scene = *s;
    part_scene.proxy = o;
    uint32_t frame = surface_finish(s, o, "frame", "trim-white", 0xe9e4db);
    EACH (parts, i) {
        Json *part = at(parts, i);
        double center = num(part, "offset"), half = num(part, "width") * .5;
        V a = along(w, center - half), c = along(w, center + half);
        double bottom = base + num(part, "sill"), top = bottom + num(part, "height");
        bar_model(s, a, c, th, sill, bottom, frame);
        bar_model(s, a, c, th, top, sill + num(o, "height"), frame);
        if (i)
            bar_model(s, along(w, center - half - 2), a, th + .25, sill, sill + num(o, "height"), frame);
        opening_model(&part_scene, part, w, bottom);
    }
}
void opening_model(Scene *s, Json *o, Json *w, double sill) {
    if (!o || !w || num(o, "width") <= .01 || num(o, "height") <= .01)
        return;
    Json *parts = opening_parts(o);
    if (parts) {
        unit_model(s, o, w, sill, parts);
        drop(parts);
        return;
    }
    Json *def = definition(s->lib, o), *r = resolve_opening(s->plan, def, o);
    OpeningBuild b = {.scene = s,
                      .opening = o,
                      .wall = w,
                      .style = def,
                      .r = r,
                      .base = sill,
                      .width = num(o, "width"),
                      .height = num(o, "height"),
                      .depth = num(w, "thickness") * .5,
                      .door = is(o, "kind", "door"),
                      .window = is(o, "kind", "window")};
    b.exterior = opening_side(s->lib, s->plan, s->faces, w, o, NULL, &b.outside);
    opening_colors(&b);
    Elevation e = elevation(along(w, num(o, "offset")), vec(w), b.exterior, sill);
    V outline[64], inner[64], profile[13];
    int n = opening_outline(text(def, "shape"), text(r, "arch"), b.width, b.height, num(r, "rise"), outline);
    int count0 = bay_profile(o, r, profile);
    double jamb = b.window                     ? number(r, "frameWidth", 1.5)
                  : is(r, "family", "shower")  ? 1
                  : is(r, "family", "sliding") ? 1.5
                                               : .75;
    arch_fill(&b, e, outline, n);
    surround_opening(&b, e, outline, n, inner, clamp(jamb, .01, fmin(b.width, b.height) * .24));
    if (count0)
        projecting_window(&b, e, profile, count0);
    else if (b.door)
        doors(&b, e, inner, n);
    else if (b.window && !is(r, "family", "niche") && !is(r, "family", "pass-through"))
        window_panes(&b, e, inner, n);
    shutters(&b, e);
    coverings(&b, e);
    drop(r);
}
