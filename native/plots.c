#include "layout.h"
#include <float.h>

/* Paper plot lines. Rasterize depth only. The output is a list of visible
   line segments in view coordinates, so printing keeps the drawing scale. */
enum { MAX_PLOT_EDGES = 1800000, MAX_PLOT_SEGMENTS = 240000, MAX_PLOT_CACHE = 8 };
typedef struct {
    float x, y, d;
} Projected;
typedef struct {
    Projected a, b;
    float nx, ny, nz;
    unsigned cut;
} Edge;
typedef struct {
    float x, y, u, v;
    int style;
} Segment;
typedef struct {
    V3 forward, right, up, eye;
    bool perspective, horizontal;
    double focal, aspect, grade;
} PlotCamera;
typedef struct {
    PlotCamera camera;
    Bounds box, view;
    Edge *edges;
    int n, cap, width, height;
    double pixel;
    float *z;
    uint32_t *surface;
    bool bounds_only, limited;
} Projection;
typedef struct {
    Json *plan0;
    uint64_t stamp, revision;
    Segment *lines;
    int n, cap;
    Bounds ext;
    bool live, valid;
    uint32_t *pixels;
    int w, h;
} Plot;
static Plot plots[MAX_PLOT_CACHE];
static int next_slot;
static void release_plot(Plot *p) {
    free(p->lines);
    free(p->pixels);
    *p = (Plot){0};
}
void clear_plots(int cmd) {
    for (int i = 0; i < COUNT(plots); i++)
        if (cmd == LY_UPDATE || plots[i].live == (cmd == LY_LIVE))
            release_plot(plots + i);
}
void dispose_plots(void) {
    clear_plots(LY_UPDATE);
    next_slot = 0;
}
static Json *linked_camera(Json *o) {
    Json *saved = *text(o, "cameraId") ? find_id(get(plan(), "cameras"), text(o, "cameraId")) : NULL;
    return saved ? saved : get(o, "pose");
}
static V3 vector_at(Json *camera, const char *key) {
    Json *p = get(camera, key);
    return (V3){num(p, "x"), num(p, "y"), num(p, "z")};
}
static V3 minus3(V3 a, V3 b) {
    return plus(a, times(b, -1));
}
static bool orientation(Json *o, PlotCamera *c) {
    Json *cam = linked_camera(o);
    if (!cam && (is(o, "kind", "view3d") || *text(o, "cameraId")))
        return false;
    V3 forward = {0, 0, -1};
    if (cam) {
        V3 pos = vector_at(cam, "position"), target = vector_at(cam, "target");
        forward = normalized(minus3(target, pos));
        if (dot3(forward, forward) < .5)
            return false;
        if (is(cam, "kind", "perspective") && !is(o, "kind", "elevation")) {
            c->perspective = true;
            c->eye = pos;
            c->focal = 1 / tan(clamp(number(cam, "fov", 55), 1, 175) * PI / 360);
            c->aspect = clamp(num(o, "w") / fmax(.05, num(o, "h")), .01, 100);
        }
    } else if (is(o, "side", "back"))
        forward.z = 1;
    else if (is(o, "side", "left"))
        forward = (V3){1, 0, 0};
    else if (is(o, "side", "right"))
        forward = (V3){-1, 0, 0};
    V3 vertical = fabs(forward.y) > .999 ? (V3){0, 0, -1} : (V3){0, 1, 0};
    c->forward = forward;
    c->right = normalized(normal3(forward, vertical));
    c->up = normal3(c->right, forward);
    c->grade = grade_height(plan());
    c->horizontal = !c->perspective && fabs(forward.y) < .001;
    return true;
}
static Projected project(PlotCamera *c, V3 q) {
    V3 p = minus3(q, c->eye);
    double d = dot3(p, c->forward), x = dot3(p, c->right), y = dot3(p, c->up);
    if (c->perspective) {
        d = 1 / fmax(2, d);
        x *= c->focal * d / c->aspect;
        y *= c->focal * d;
    } else
        d = -d;
    return (Projected){(float)x, (float)y, (float)d};
}
static int near_clip(PlotCamera *c, V3 *q, V3 out[4]) {
    if (!c->perspective) {
        memcpy(out, q, 3 * sizeof(V3));
        return 3;
    }
    int n = 0;
    for (int i = 0; i < 3; i++) {
        V3 a = q[i], b = q[(i + 1) % 3];
        double da = dot3(minus3(a, c->eye), c->forward) - 2, db = dot3(minus3(b, c->eye), c->forward) - 2;
        if (da >= 0)
            out[n++] = a;
        if ((da >= 0) != (db >= 0))
            out[n++] = plus(a, times(minus3(b, a), da / (da - db)));
    }
    return n;
}
static V raster_point(Projection *p, Projected a) {
    return v((a.x - p->view.lo.x) / p->pixel, (p->view.hi.y - a.y) / p->pixel);
}
static void depth_triangle(Projection *p, Projected a, Projected b, Projected c, uint32_t surface) {
    V start = raster_point(p, a), u = sub(raster_point(p, b), start), v0 = sub(raster_point(p, c), start);
    double det = cross(u, v0);
    if (fabs(det) < 1e-10)
        return;
    double x = start.x, y = start.y;
    int x0 = (int)clamp(floor(x + fmin(0, fmin(u.x, v0.x))), 0, p->width);
    int y0 = (int)clamp(floor(y + fmin(0, fmin(u.y, v0.y))), 0, p->height);
    int x1 = (int)clamp(ceil(x + fmax(0, fmax(u.x, v0.x))), 0, p->width);
    int y1 = (int)clamp(ceil(y + fmax(0, fmax(u.y, v0.y))), 0, p->height);
    if (x0 == x1 || y0 == y1)
        return;
    double inv = 1 / det;
    for (int j = y0; j < y1; j++) {
        V pos = v(x0 + .5 - x, j + .5 - y);
        double f = cross(pos, v0) * inv, g = cross(u, pos) * inv;
        float *row = p->z + j * p->width;
        for (int i = x0; i < x1; i++, f += v0.y * inv, g -= u.y * inv) {
            if (f < -.0000001 || g < -.0000001 || f + g > 1.0000001)
                continue;
            float d = (float)(a.d + f * ((double)b.d - a.d) + g * ((double)c.d - a.d));
            if (d > row[i]) {
                row[i] = d;
                p->surface[j * p->width + i] = surface;
            }
        }
    }
}
static int position_order(Projected p, Projected q) {
    if (p.x != q.x)
        return p.x < q.x ? -1 : 1;
    if (p.y != q.y)
        return p.y < q.y ? -1 : 1;
    return (p.d > q.d) - (p.d < q.d);
}
static int edge_order(const void *x, const void *y) {
    const Edge *a = x, *b = y;
    int diff = position_order(a->a, b->a);
    if (!diff)
        diff = position_order(a->b, b->b);
    return diff;
}
static void add_edge(Projection *p, Projected a, Projected b, V3 normal, bool cut) {
    if (a.x == b.x && a.y == b.y)
        return;
    if ((a.x < p->view.lo.x && b.x < p->view.lo.x) || (a.x > p->view.hi.x && b.x > p->view.hi.x) ||
        (a.y < p->view.lo.y && b.y < p->view.lo.y) || (a.y > p->view.hi.y && b.y > p->view.hi.y))
        return;
    if (p->n >= MAX_PLOT_EDGES) {
        p->limited = true;
        return;
    }
    if (p->n == p->cap) {
        p->cap = p->cap ? p->cap * 2 : 8192;
        if (p->cap > MAX_PLOT_EDGES)
            p->cap = MAX_PLOT_EDGES;
        p->edges = resize(p->edges, sizeof(Edge) * (size_t)p->cap);
    }
    if (position_order(a, b) > 0) {
        Projected tmp = a;
        a = b;
        b = tmp;
    }
    p->edges[p->n++] = (Edge){a, b, (float)normal.x, (float)normal.y, (float)normal.z, cut};
}
static void project_face(void *arg, V3 a, V3 b, V3 c, uint32_t rgb) {
    Projection *p = arg;
    if (p->limited)
        return;
    V3 src[] = {a, b, c}, q[4];
    int n = near_clip(&p->camera, src, q);
    if (n < 3)
        return;
    Projected pts[4];
    for (int i = 0; i < n; i++) {
        pts[i] = project(&p->camera, q[i]);
        if (!isfinite(pts[i].x) || !isfinite(pts[i].y) || !isfinite(pts[i].d))
            return;
        if (p->bounds_only)
            include(&p->box, v(pts[i].x, pts[i].y));
    }
    if (p->bounds_only)
        return;
    V3 normal = normalized(normal3(minus3(b, a), minus3(c, a)));
    if (dot3(normal, normal) < .5)
        return;
    /* Adjacent wall panels on either side of a window may be split at
       different heights. Identify the actual surface, independent of its mesh. */
    V3 canonical = normal;
    if (normal.x < -.00001 ||
        (fabs(normal.x) < .00001 && (normal.y < -.00001 || (fabs(normal.y) < .00001 && normal.z < 0))))
        canonical = times(normal, -1);
    uint32_t surface = rgb;
    double values[] = {canonical.x * 10000, canonical.y * 10000, canonical.z * 10000, dot3(a, canonical) * 100};
    for (int i = 0; i < COUNT(values); i++)
        surface = (surface ^ (uint32_t)(int)clamp(round(values[i]), -2e9, 2e9)) * 16777619u;
    if (!surface)
        surface = 1;
    for (int i = 1; i + 1 < n; i++)
        depth_triangle(p, pts[0], pts[i], pts[i + 1], surface);
    for (int i = 0; i < n; i++)
        add_edge(p, pts[i], pts[(i + 1) % n], normal, (rgb & CUT_FACE) != 0);
}
static void project_scene(Projection *p, Json *o) {
    Json *cam = linked_camera(o);
    Scene s = {.lib = app.lib,
               .plan = plan(),
               .triangle = project_face,
               .glass = project_face,
               .user = p,
               .framing = is(cam, "view", "framing"),
               .ceilings = flag(cam, "showCeilings"),
               .skip_terrain = true};
    if (cam) {
        s.camera = camera_xz(cam, "position");
        s.camera_known = true;
    }
    MaterialBook book = {0};
    if (!p->bounds_only && get(cam, "section"))
        s.book = &book;
    if (cam) {
        Json *options = render_options(plan(), cam), *pose = copy(cam);
        render_slices(options, pose);
        build_view(&s, pose);
        drop(pose);
        drop(options);
    } else
        build_view(&s, NULL);
    if (s.book)
        free_material_book(&book);
}
Bounds plot_extent(Json *o) {
    Projection p = {.bounds_only = true};
    if (orientation(o, &p.camera))
        project_scene(&p, o);
    return p.box;
}

static bool clip_axis(double val, double delta, double lo, double hi, double *start, double *end) {
    if (fabs(delta) < 1e-12)
        return val >= lo && val <= hi;
    double a = (lo - val) / delta, b = (hi - val) / delta;
    *start = fmax(*start, fmin(a, b));
    *end = fmin(*end, fmax(a, b));
    return *end > *start;
}
static bool visible_sample(Projection *p, double x, double y, double d, bool cut) {
    int i = (int)floor(x), j = (int)floor(y);
    if (i < 1 || j < 1 || i >= p->width - 1 || j >= p->height - 1)
        return true;
    /* A perspective depth buffer stores reciprocal distance. Subtract the
       tolerance before taking its reciprocal, so a face cannot hide itself. */
    double z =
        p->camera.perspective ? 1 / fmax(1., .996 / fmax(1e-14, d) - .75) : d + fmax(.75, p->pixel * 1.5);
    bool visible0 = false;
    uint32_t surface = p->surface[j * p->width + i];
    bool seam = !cut && surface;
    for (int row = j - 1; row <= j + 1; row++) {
        float *data = p->z + row * p->width + i;
        if (z >= data[-1] || z >= data[0] || z >= data[1])
            visible0 = true;
        uint32_t *ids = p->surface + row * p->width + i;
        if (ids[-1] != surface || ids[0] != surface || ids[1] != surface)
            seam = false;
        if (visible0 && !seam)
            return true;
    }
    if (visible0 && seam) {
        const float *center = p->z + j * p->width + i;
        double sample = *center + (center[1] - center[-1]) * (x - i - .5) * .5 +
                        (center[p->width] - center[-p->width]) * (y - j - .5) * .5;
        return d > sample + (p->camera.perspective ? d * .00002 : .02);
    }
    return false;
}
static void append_segment(Plot *plot, V a, V b, int style) {
    if (plot->n == MAX_PLOT_SEGMENTS) {
        plot->valid = false;
        return;
    }
    if (plot->n == plot->cap) {
        plot->cap = plot->cap ? plot->cap * 2 : 2048;
        if (plot->cap > MAX_PLOT_SEGMENTS)
            plot->cap = MAX_PLOT_SEGMENTS;
        plot->lines = resize(plot->lines, (size_t)plot->cap * sizeof(Segment));
    }
    plot->lines[plot->n++] = (Segment){(float)a.x, (float)a.y, (float)b.x, (float)b.y, style};
}
static void emit_segment(Plot *plot, Projection *p, const Edge *e, double t0, double t1) {
    V first = v(e->a.x, e->a.y), delta = sub(v(e->b.x, e->b.y), first);
    V a = add(first, mul(delta, t0)), b = add(first, mul(delta, t1));
    if (dist(a, b) < p->pixel * .35)
        return;
    if (e->cut) {
        append_segment(plot, a, b, 2);
        return;
    }
    if (!p->camera.horizontal) {
        append_segment(plot, a, b, 0);
        return;
    }
    double grade = p->camera.grade;
    if ((a.y < grade) != (b.y < grade)) {
        V m = add(a, mul(sub(b, a), (grade - a.y) / (b.y - a.y)));
        append_segment(plot, a, m, a.y < grade);
        append_segment(plot, m, b, b.y < grade);
    } else
        append_segment(plot, a, b, a.y < grade);
}
static void visible_edge(Plot *plot, Projection *p, const Edge *e) {
    V a = raster_point(p, e->a), b = raster_point(p, e->b), delta = sub(b, a);
    double t0 = 0, t1 = 1;
    if (!clip_axis(a.x, delta.x, 0, p->width, &t0, &t1) || !clip_axis(a.y, delta.y, 0, p->height, &t0, &t1))
        return;
    int n = (int)clamp(ceil(length(delta) * (t1 - t0) * 2), 1, 10000);
    double step = (t1 - t0) / n, begin = -1;
    for (int i = 0; i <= n; i++) {
        double t = t0 + i * step;
        bool show = visible_sample(p, a.x + delta.x * t, a.y + delta.y * t, e->a.d + (e->b.d - e->a.d) * t,
                                   e->cut != 0);
        if (show && begin < 0)
            begin = fmax(t0, t - step * .5);
        if (!show && begin >= 0) {
            emit_segment(plot, p, e, begin, t - step * .5);
            begin = -1;
        }
    }
    if (begin >= 0)
        emit_segment(plot, p, e, begin, t1);
}

typedef struct {
    int style, angle;
    double offset, start, end;
    V a, b;
} PlotRun;
static int run_order(const void *left, const void *right) {
    const PlotRun *a = left, *b = right;
    if (a->style != b->style)
        return a->style - b->style;
    if (a->angle != b->angle)
        return a->angle - b->angle;
    if (a->offset != b->offset)
        return a->offset > b->offset ? 1 : -1;
    return (a->start > b->start) - (a->start < b->start);
}
/* Join adjacent spans while retaining exact endpoints. Work in projected
   units so changing the sheet scale does not move the edges of a wall. */
static void merge_plot(Plot *plot, double pixel) {
    if (!plot->valid || plot->n < 2)
        return;
    PlotRun *runs = calloc((size_t)plot->n, sizeof *runs);
    if (!runs)
        return;
    double eps = fmin(.02, pixel * .25);
    int n = 0;
    for (int i = 0; i < plot->n; i++) {
        Segment s = plot->lines[i];
        V a = v(s.x, s.y), b = v(s.u, s.v);
        if (dist(a, b) < eps * .1)
            continue;
        if (a.x > b.x || (a.x == b.x && a.y > b.y)) {
            V t = a;
            a = b;
            b = t;
        }
        V u = unit(sub(b, a));
        int angle = (int)round(atan2(u.y, u.x) / .0001);
        double offset = round(cross(u, a) / eps);
        runs[n++] = (PlotRun){s.style, angle, offset, dot(a, u), dot(b, u), a, b};
    }
    qsort(runs, (size_t)n, sizeof *runs, run_order);
    plot->n = 0;
    for (int i = 0; i < n;) {
        PlotRun r = runs[i++];
        while (i < n && runs[i].style == r.style && runs[i].angle == r.angle && runs[i].offset == r.offset &&
               runs[i].start <= r.end + pixel * .5) {
            if (runs[i].end > r.end) {
                r.end = runs[i].end;
                r.b = runs[i].b;
            }
            i++;
        }
        append_segment(plot, r.a, r.b, r.style);
    }
    free(runs);
}
static double edge_facing(const Projected *point, const Edge *edge, const PlotCamera *cam) {
    V3 direction = cam->forward;
    if (cam->perspective) {
        direction = plus(direction, times(cam->right, point->x * cam->aspect / cam->focal));
        direction = plus(direction, times(cam->up, point->y / cam->focal));
    }
    return dot3(direction, (V3){edge->nx, edge->ny, edge->nz});
}

static bool calculate_plot(Plot *plot, Json *o) {
    Projection p = {0};
    if (!orientation(o, &p.camera))
        return false;
    Bounds extent = plot_extent(o);
    if (!extent.valid)
        return false;
    if (p.camera.perspective) {
        p.view = (Bounds){{-1, -1}, {1, 1}, true};
    } else if (is(o, "kind", "elevation")) {
        double s = scales[scale_index(o)].divisor;
        V center = v(num(o, "cx"), num(o, "cy")),
          half = mul(v(fmax(.05, num(o, "w")), fmax(.05, num(o, "h"))), s * .5);
        p.view = (Bounds){sub(center, half), add(center, half), true};
    } else {
        V size = sub(extent.hi, extent.lo), center = mul(add(extent.lo, extent.hi), .5);
        double aspect = clamp(num(o, "w") / fmax(.05, num(o, "h")), .01, 100);
        double half = fmax(1, fmax(size.x / aspect, size.y) * .54);
        p.view = (Bounds){sub(center, v(half * aspect, half)), add(center, v(half * aspect, half)), true};
    }
    plot->ext = p.view;
    V size = sub(p.view.hi, p.view.lo);
    p.pixel = fmax(fmax(size.x, size.y) / 2400, sqrt(size.x * size.y / 4000000));
    if (!isfinite(p.pixel) || p.pixel < 1e-10)
        return false;
    p.width = (int)clamp(ceil(size.x / p.pixel), 1, 2400);
    p.height = (int)clamp(ceil(size.y / p.pixel), 1, 2400);
    p.z = resize(NULL, (size_t)p.width * p.height * sizeof(float));
    p.surface = calloc((size_t)p.width * p.height, sizeof *p.surface);
    if (!p.surface) {
        free(p.z);
        return false;
    }
    for (int i = 0; i < p.width * p.height; i++)
        p.z[i] = -FLT_MAX;
    project_scene(&p, o);
    plot->valid = !p.limited;
    if (plot->valid && p.n)
        qsort(p.edges, (size_t)p.n, sizeof(Edge), edge_order);
    for (int i = 0; i < p.n && plot->valid;) {
        Edge *a = p.edges + i;
        int j = i + 1;
        bool sharp = false;
        while (j < p.n && !edge_order(a, p.edges + j)) {
            Edge *b = p.edges + j;
            double dot0 = a->nx * b->nx + a->ny * b->ny + a->nz * b->nz;
            if (fabs(dot0) < .8829476 || a->cut != b->cut ||
                (dot0 > .88 && edge_facing(&a->a, a, &p.camera) * edge_facing(&a->a, b, &p.camera) < 0))
                sharp = true;
            a->cut |= b->cut;
            j++;
        }
        if (sharp || j == i + 1)
            visible_edge(plot, &p, a);
        i = j;
    }
    if (p.camera.horizontal && p.camera.grade >= extent.lo.y - 1 && p.camera.grade < extent.hi.y)
        append_segment(plot, v(extent.lo.x - 24, p.camera.grade), v(extent.hi.x + 24, p.camera.grade), 3);
    free(p.z);
    free(p.surface);
    free(p.edges);
    merge_plot(plot, p.pixel);
    return plot->valid;
}
static bool render_live(Plot *plot, Json *o) {
    Json *cam = linked_camera(o);
    if (!cam)
        return false;
    double aspect = clamp(num(o, "w") / fmax(.05, num(o, "h")), .01, 100);
    int w = (int)clamp(round(1600 * aspect), 1, 1600), h = (int)clamp(round(1600 / aspect), 1, 1600);
    HDC dc = CreateCompatibleDC(NULL);
    if (!dc)
        return false;
    BITMAPINFO info = {0};
    info.bmiHeader = (BITMAPINFOHEADER){
        .biSize = sizeof(BITMAPINFOHEADER), .biWidth = w, .biHeight = -h, .biPlanes = 1, .biBitCount = 32};
    void *data = NULL;
    HBITMAP bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &data, NULL, 0);
    HGDIOBJ old = bitmap ? SelectObject(dc, bitmap) : NULL;
    bool ok = old && data && draw_camera(dc, (RECT){0, 0, w, h}, cam);
    if (ok) {
        GdiFlush();
        size_t bytes = (size_t)w * h * 4;
        plot->pixels = resize(NULL, bytes);
        memcpy(plot->pixels, data, bytes);
        plot->w = w;
        plot->h = h;
    }
    if (old)
        SelectObject(dc, old);
    if (bitmap)
        DeleteObject(bitmap);
    DeleteDC(dc);
    return ok;
}
static uint64_t plot_stamp(Json *o) {
    const char *keys[] = {"id", "kind", "side", "cameraId", "pose", "scale", "w", "h", "style", "cx", "cy"};
    uint64_t h = 0;
    for (int i = 0; i < COUNT(keys); i++)
        h = json_stamp(h, get(o, keys[i]));
    return json_stamp(h, linked_camera(o));
}
static Plot *find_plot(uint64_t stamp) {
    for (int i = 0; i < COUNT(plots); i++) {
        Plot *p = plots + i;
        if (p->valid && p->stamp == stamp && p->plan0 == plan())
            return p;
    }
    return NULL;
}
bool plot_stale(Json *o) {
    if (!is(o, "kind", "view3d") && !is(o, "kind", "elevation"))
        return false;
    Plot *p = find_plot(plot_stamp(o));
    return p ? p->revision != drawing_revision(&app.doc) : *text(o, "imageId") != 0;
}
static Plot *cached_plot(Json *o, bool output) {
    uint64_t stamp = plot_stamp(o), rev = drawing_revision(&app.doc);
    bool live = is(o, "kind", "view3d") && !is(o, "style", "lines");
    Plot *p = find_plot(stamp);
    if (p && (p->revision == rev || (!output && !(is(o, "kind", "view3d") && flag(o, "always")))))
        return p;
    Plot next = {.plan0 = plan(), .stamp = stamp, .revision = rev, .live = live};
    next.valid = live ? render_live(&next, o) : calculate_plot(&next, o);
    if (!next.valid) {
        release_plot(&next);
        return NULL;
    }
    if (!p) {
        p = plots + next_slot;
        next_slot = (next_slot + 1) % COUNT(plots);
    }
    release_plot(p);
    *p = next;
    return p;
}
bool refresh_plot(Json *o) {
    if (!is(o, "kind", "view3d") && !is(o, "kind", "elevation"))
        return false;
    Plot *p = find_plot(plot_stamp(o));
    if (p)
        release_plot(p);
    return cached_plot(o, true) != NULL;
}
int plot_segments(Json *o, int style) {
    Plot *p = cached_plot(o, true);
    if (!p)
        return -1;
    int n = 0;
    for (int i = 0; i < p->n; i++)
        if (style < 0 || p->lines[i].style == style)
            n++;
    return n;
}
bool draw_plot(HDC dc, RECT r, Json *o, double dpi, bool output) {
    if (r.left >= r.right || r.top >= r.bottom)
        return false;
    Plot *plot = cached_plot(o, output);
    if (!plot)
        return false;
    int saved = SaveDC(dc);
    if (!saved)
        return false;
    IntersectClipRect(dc, r.left, r.top, r.right, r.bottom);
    bool ok = true;
    if (plot->live) {
        BITMAPINFO info = {0};
        info.bmiHeader = (BITMAPINFOHEADER){.biSize = sizeof(BITMAPINFOHEADER),
                                            .biWidth = plot->w,
                                            .biHeight = -plot->h,
                                            .biPlanes = 1,
                                            .biBitCount = 32};
        SetStretchBltMode(dc, HALFTONE);
        ok = StretchDIBits(dc, r.left, r.top, r.right - r.left, r.bottom - r.top, 0, 0, plot->w, plot->h,
                           plot->pixels, &info, DIB_RGB_COLORS, SRCCOPY) > 0;
    } else {
        V size = sub(plot->ext.hi, plot->ext.lo);
        double sx = (r.right - r.left) / size.x, sy = (r.bottom - r.top) / size.y;
        for (int style = 0; style < 4; style++) {
            COLORREF ink = style == 1 ? RGB(102, 102, 102) : RGB(28, 27, 24);
            HPEN pen =
                CreatePen(style == 1 ? PS_DASH : PS_SOLID,
                          style == 1 ? 1 : (int)fmax(1, round(dpi * (style >= 2 ? .5 : .2) / 25.4)), ink);
            if (!pen) {
                ok = false;
                break;
            }
            HGDIOBJ prior = SelectObject(dc, pen);
            for (int i = 0; i < plot->n; i++) {
                Segment s = plot->lines[i];
                if (s.style != style)
                    continue;
                int x = (int)clamp(round(r.left + (s.x - plot->ext.lo.x) * sx), -8000000, 8000000);
                int y = (int)clamp(round(r.top + (plot->ext.hi.y - s.y) * sy), -8000000, 8000000);
                int u = (int)clamp(round(r.left + (s.u - plot->ext.lo.x) * sx), -8000000, 8000000);
                int v0 = (int)clamp(round(r.top + (plot->ext.hi.y - s.v) * sy), -8000000, 8000000);
                if (x == u && y == v0)
                    continue;
                MoveToEx(dc, x, y, NULL);
                LineTo(dc, u, v0);
            }
            SelectObject(dc, prior);
            DeleteObject(pen);
        }
    }
    RestoreDC(dc, saved);
    return ok;
}
bool update_plots(Json *layout, int cmd) {
    clear_plots(cmd);
    Json *a = get(layout, "sheets");
    bool ok = true;
    for (int i = -1; i < count(a); i++) {
        Json *items = i < 0 ? get(layout, "master") : get(at(a, i), "items");
        EACH (items, j) {
            Json *o = at(items, j);
            if (!is(o, "kind", "view3d") && !is(o, "kind", "elevation"))
                continue;
            bool live = is(o, "kind", "view3d") && !is(o, "style", "lines");
            if ((cmd == LY_LIVE && !live) || (cmd == LY_PLOTS && live))
                continue;
            if (!cached_plot(o, true))
                ok = false;
        }
    }
    return ok;
}
