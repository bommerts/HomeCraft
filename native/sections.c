#include "desktop.h"

static CutPlane vertical_cut(V a, V u) {
    return (CutPlane){{u.x, 0, u.y}, -dot(a, u)};
}
int section_planes(Json *p, Json *camera, CutPlane planes[6]) {
    Json *s = get(camera, "section"), *clip = get(camera, "clip"), *ys = get(s, "clipY");
    int n = 0;
    if (is(camera, "view", "floor-overview")) {
        Json *level = find_id(get(p, "levels"), text(camera, "levelId"));
        if (!level)
            return 0;
        double y = num(level, "elevation");
        planes[n++] = (CutPlane){{0, -1, 0}, y + num(level, "height") - .25};
        if (!option(camera, "showLowerFloors", true))
            planes[n++] = (CutPlane){{0, 1, 0}, -y + num(level, "floorThickness") + .5};
    } else if (s && length(vec(s)) > 1e-6) {
        V u = unit(vec(s)), d = mul(perp(u), num(s, "look") == -1 ? -1 : 1), a = pt(s, "a");
        planes[n++] = vertical_cut(a, d);
        if (num(s, "backClip") > 0)
            planes[n++] = vertical_cut(add(a, mul(d, num(s, "backClip"))), mul(d, -1));
        if (flag(s, "clipSides")) {
            planes[n++] = vertical_cut(a, u);
            planes[n++] = vertical_cut(pt(s, "b"), mul(u, -1));
        }
        if (count(ys) == 2) {
            planes[n++] = (CutPlane){{0, 1, 0}, -at(ys, 0)->number};
            planes[n++] = (CutPlane){{0, -1, 0}, at(ys, 1)->number};
        }
    } else if (clip) {
        Json *normal = get(clip, "normal");
        V3 d = {num(normal, "x"), num(normal, "y"), num(normal, "z")};
        double m = sqrt(dot3(d, d));
        if (m > .00001)
            planes[n++] = (CutPlane){times(d, 1 / m), num(clip, "constant") / m};
    }
    return n;
}
static double side_of(CutPlane p, V3 q) {
    return dot3(p.n, q) + p.k;
}
static V3 intersection3(V3 a, V3 b, double da, double db) {
    double t = da / (da - db);
    return plus(times(a, 1 - t), times(b, t));
}
/* One convex polygon gains at most one vertex per clip plane. */
static int clip_face(const CutPlane *planes, int n, V3 a, V3 b, V3 c, V3 *out) {
    if (n < 0 || n > 9)
        return 0;
    out[0] = a;
    out[1] = b;
    out[2] = c;
    int m = 3;
    V3 scratch[13], *in = out, *dst = scratch;
    for (int k = 0; k < n; k++) {
        int r = 0;
        CutPlane plane = planes[k];
        V3 prev = in[m - 1];
        double dp = side_of(plane, prev);
        if (fabs(dp) < 1e-7)
            dp = 0;
        for (int i = 0; i < m; i++) {
            double d = side_of(plane, in[i]);
            if (fabs(d) < 1e-7)
                d = 0;
            if ((d < 0 && dp > 0) || (d > 0 && dp < 0)) {
                if (r >= 13)
                    return 0;
                dst[r++] = intersection3(prev, in[i], dp, d);
            }
            if (d >= 0) {
                if (r >= 13)
                    return 0;
                dst[r++] = in[i];
            }
            dp = d;
            prev = in[i];
        }
        if (r < 3)
            return 0;
        V3 *tmp = dst;
        dst = in;
        in = tmp;
        m = r;
    }
    if (in != out)
        memcpy(out, in, sizeof(V3) * (size_t)m);
    return m;
}

int cut_triangle(const CutPlane *planes, int n, V3 a, V3 b, V3 c, V3 out[10]) {
    return n <= 6 ? clip_face(planes, n, a, b, c, out) : 0;
}
// Only temporary view snapshots receive the current floor limit. Saved cameras,
// sheet drawings and model exports stay independent of this window setting.
void display_slices(Json *options, Json *camera) {
    render_slices(options, camera);
    if (camera && app.hide_above && !app.preview_hosts && (!app.printing || app.image_output) &&
        !walker_view() && !walk_playing() && !get(camera, "section") && !is(camera, "view", "floor-overview") &&
        floor_data())
        setstr(camera, "_topLevel", level_id());
}
void render_slices(Json *options, Json *camera) {
    if (!camera)
        return;
    if (get(options, "hideFacingWalls"))
        setbool(camera, "hideFacing", flag(options, "hideFacingWalls"));
    unset(camera, "_topLevel");
    unset(camera, "_slices");
    if (!flag(options, "sliceX") && !flag(options, "sliceY") && !flag(options, "sliceZ"))
        return;
    Json *cuts = put(camera, "_slices", node(OBJECT));
    const char *keys[] = {"sliceX",    "sliceY",    "sliceZ",     "sliceXPos",
                          "sliceYPos", "sliceZPos", "sliceXFrom", "sliceYFrom"};
    for (int i = 0; i < COUNT(keys); i++)
        if (get(options, keys[i]))
            put(cuts, keys[i], copy(get(options, keys[i])));
}
static int slider_planes(Json *p, Json *cuts, CutPlane *out) {
    if (!cuts)
        return 0;
    double hi;
    Bounds b = model_box(p, NULL, &hi);
    if (!b.valid)
        return 0;
    int n = 0;
    if (flag(cuts, "sliceX")) {
        bool back = num(cuts, "sliceXFrom") < 0;
        double offset = num(cuts, "sliceXPos");
        out[n++] = (CutPlane){{back ? -1 : 1, 0, 0}, (back ? b.hi.x : -b.lo.x) - offset};
    }
    if (flag(cuts, "sliceY")) {
        bool back = num(cuts, "sliceYFrom") < 0;
        double offset = num(cuts, "sliceYPos");
        out[n++] = (CutPlane){{0, 0, back ? -1 : 1}, (back ? b.hi.y : -b.lo.y) - offset};
    }
    if (flag(cuts, "sliceZ"))
        out[n++] = (CutPlane){{0, -1, 0}, hi - num(cuts, "sliceZPos")};
    return n;
}

typedef struct {
    V a, b;
    uint32_t rgb;
} SliceEdge;
typedef struct {
    double y, lo, hi;
    uint32_t rgb;
} Crossing;
typedef struct {
    Scene *source;
    Triangle solid, glass;
    void *user;
    CutPlane planes[9];
    int n, group, edges, cap;
    bool poche, overflow;
    V3 u, v, origin;
    SliceEdge *edge;
} Section;
static void emit_cut(Section *s, Triangle fn, V3 a, V3 b, V3 c, uint32_t rgb) {
    if (!fn)
        return;
    V3 pts[13];
    int n = clip_face(s->planes, s->n, a, b, c, pts);
    for (int i = 2; i < n; i++)
        fn(s->user, pts[0], pts[i - 1], pts[i], rgb);
}
static V3 lift_point(Section *s, double x, double y) {
    return plus(s->origin, plus(times(s->u, x), times(s->v, y)));
}
static void cut_quad(Section *s, double x0, double x1, Crossing a, Crossing b, uint32_t rgb) {
    V3 p = lift_point(s, x0, a.lo), q = lift_point(s, x1, a.hi), r = lift_point(s, x1, b.hi),
       t = lift_point(s, x0, b.lo);
    emit_cut(s, s->solid, p, q, r, rgb);
    emit_cut(s, s->solid, p, r, t, rgb);
}
static int cmp_x(const void *a, const void *b) {
    double d = *(const double *)a - *(const double *)b;
    return (d > 0) - (d < 0);
}
static int cmp_y(const void *a, const void *b) {
    double d = ((const Crossing *)a)->y - ((const Crossing *)b)->y;
    return (d > 0) - (d < 0);
}
enum { MAX_CUT_EDGES = 65536, MAX_CUT_WORK = 4 * 1024 * 1024 };
static void append_edge(Section *s, V a, V b, uint32_t rgb) {
    if (s->edges >= MAX_CUT_EDGES) {
        s->overflow = true;
        return;
    }
    if (s->edges == s->cap) {
        s->cap = s->cap ? s->cap * 2 : 64;
        s->edge = resize(s->edge, (size_t)s->cap * sizeof *s->edge);
    }
    s->edge[s->edges++] = (SliceEdge){a.x < b.x ? a : b, a.x < b.x ? b : a, rgb};
}
typedef struct {
    V p;
    int edge;
} SliceEnd;
static int end_order(const void *a, const void *b) {
    const SliceEnd *l = a, *r = b;
    double d = l->p.x - r->p.x;
    if (d == 0)
        d = l->p.y - r->p.y;
    return (d > 0) - (d < 0);
}
static int edge_order(const void *a, const void *b) {
    const SliceEdge *l = a, *r = b;
    double d = l->a.x - r->a.x;
    return (d > 0) - (d < 0);
}
static int root_of(int *parents, int index) {
    while (parents[index] != index) {
        parents[index] = parents[parents[index]];
        index = parents[index];
    }
    return index;
}
static void join_edges(int *parents, int i, int j) {
    parents[root_of(parents, i)] = root_of(parents, j);
}
/* The cut of a closed mesh consists of rings. Weld shared triangle ends,
   bridge small seams in roof panels and discard only the open components. */
static void close_rings(Section *s) {
    int n = s->edges;
    SliceEnd local[128], *ends = n <= 64 ? local : resize(NULL, (size_t)n * 2 * sizeof *ends);
    int roots[128], *parents = n <= 64 ? roots : resize(NULL, (size_t)n * 2 * sizeof *parents);
    for (int i = 0; i < n; i++) {
        parents[i] = i;
        ends[2 * i] = (SliceEnd){s->edge[i].a, i};
        ends[2 * i + 1] = (SliceEnd){s->edge[i].b, i};
    }
    qsort(ends, (size_t)n * 2, sizeof *ends, end_order);
    int loose = 0;
    for (int i = 0; i < 2 * n;) {
        int j = i + 1;
        while (j < 2 * n && dist(ends[i].p, ends[j].p) < 1e-6) {
            join_edges(parents, ends[i].edge, ends[j].edge);
            j++;
        }
        if ((j - i) % 2)
            ends[loose++] = ends[i];
        i = j;
    }
    int work = 0;
    for (int i = 0; i < loose; i++) {
        if (ends[i].edge < 0)
            continue;
        V p = ends[i].p;
        int best = -1;
        double gap = 1.000001;
        for (int j = i + 1; j < loose && ends[j].p.x - p.x <= gap; j++) {
            if (++work > MAX_CUT_WORK) {
                s->overflow = true;
                break;
            }
            if (ends[j].edge < 0)
                continue;
            double delta = dist(ends[j].p, p);
            if (delta < gap) {
                best = j;
                gap = delta;
            }
        }
        if (s->overflow)
            break;
        if (best < 0)
            continue;
        int a = ends[i].edge, b = ends[best].edge;
        join_edges(parents, a, b);
        parents[s->edges] = a;
        append_edge(s, p, ends[best].p, s->edge[a].rgb);
        ends[i].edge = ends[best].edge = -1;
    }
    if (loose && !s->overflow) {
        for (int i = 0; i < s->edges; i++)
            parents[i] = root_of(parents, i);
        for (int j = 0; j < loose; j++) {
            int k = ends[j].edge;
            if (k >= 0 && parents[k] >= 0)
                parents[parents[k]] = -1;
        }
        int kept = 0;
        for (int i = 0; i < s->edges; i++)
            if (parents[i] >= 0 && parents[parents[i]] >= 0)
                s->edge[kept++] = s->edge[i];
        s->edges = kept;
    }
    if (ends != local)
        free(ends);
    if (parents != roots)
        free(parents);
}
/* Sweep active edges so a large section does not rescan the whole mesh for
   each strip. The even-odd fill keeps holes in walls and floor slabs open. */
static void cap_solid(Section *s) {
    if (s->edges < 2 || s->overflow)
        return;
    close_rings(s);
    if (s->edges < 2 || s->overflow)
        return;
    int n = s->edges;
    double local[128], *xs = n <= 64 ? local : resize(NULL, (size_t)n * 2 * sizeof *xs);
    Crossing stack[64], *row = n <= 64 ? stack : resize(NULL, (size_t)n * sizeof *row);
    int ids[64], *active = n <= 64 ? ids : resize(NULL, (size_t)n * sizeof *active);
    qsort(s->edge, (size_t)n, sizeof *s->edge, edge_order);
    for (int i = 0; i < n; i++) {
        xs[2 * i] = s->edge[i].a.x;
        xs[2 * i + 1] = s->edge[i].b.x;
    }
    qsort(xs, (size_t)n * 2, sizeof *xs, cmp_x);
    int next = 0, used = 0, work = 0;
    for (int j = 1; j < 2 * n; j++) {
        double x = xs[j - 1], z = xs[j], mid = (x + z) * .5;
        if (z - x < 1e-6)
            continue;
        while (next < n && s->edge[next].a.x < mid)
            active[used++] = next++;
        work += used;
        if (work > MAX_CUT_WORK)
            break;
        int hits = 0;
        for (int i = 0; i < used; i++) {
            SliceEdge e = s->edge[active[i]];
            if (e.b.x <= mid)
                continue;
            double slope = (e.b.y - e.a.y) / (e.b.x - e.a.x);
            active[hits] = active[i];
            row[hits++] = (Crossing){e.a.y + slope * (mid - e.a.x), e.a.y + slope * (x - e.a.x),
                                     e.a.y + slope * (z - e.a.x), e.rgb};
        }
        used = hits;
        if (hits % 2)
            continue;
        qsort(row, (size_t)hits, sizeof *row, cmp_y);
        for (int k = 1; k < hits; k += 2)
            if (row[k].y - row[k - 1].y > 1e-5) {
                uint32_t code = row[k].rgb & SURFACE_CODE ? row[k].rgb : row[k - 1].rgb;
                cut_quad(s, x, z, row[k - 1], row[k], CUT_FACE | (code & SURFACE_CODE ? code : 0x393633));
            }
    }
    if (xs != local)
        free(xs);
    if (row != stack)
        free(row);
    if (active != ids)
        free(active);
}
static void slice_face(Section *s, V3 a, V3 b, V3 c, uint32_t rgb) {
    if (s->group != s->source->cut_index) {
        cap_solid(s);
        s->group = s->source->cut_index;
        s->edges = 0;
        s->overflow = false;
    }
    V3 pts[] = {a, b, c}, q[2];
    int m = 0;
    for (int i = 0; i < 3; i++) {
        V3 p = pts[i], r = pts[(i + 1) % 3];
        double dp = side_of(s->planes[0], p), dr = side_of(s->planes[0], r);
        if ((dp > 0) != (dr > 0) && m < 2)
            q[m++] = intersection3(p, r, dp, dr);
    }
    if (m != 2)
        return;
    V x = v(dot3(q[0], s->u), dot3(q[0], s->v)), y = v(dot3(q[1], s->u), dot3(q[1], s->v));
    if (dist(x, y) > 1e-7)
        append_edge(s, x, y, rgb);
}
static void cut_only(void *arg, V3 a, V3 b, V3 c, uint32_t rgb) {
    slice_face(arg, a, b, c, rgb);
}
static void cut_mesh(void *arg, V3 a, V3 b, V3 c, uint32_t rgb) {
    Section *s = arg;
    if (s->poche && s->source->section_solid && !(rgb & XRAY_OUTLINE))
        slice_face(s, a, b, c, rgb);
    emit_cut(s, s->solid, a, b, c, rgb);
}
static void cut_glass(void *arg, V3 a, V3 b, V3 c, uint32_t rgb) {
    Section *s = arg;
    emit_cut(s, s->glass, a, b, c, rgb);
}

/* Soil on the cut plane stops at excavated rooms. Include room outlines
   from every basement to preserve stepped foundations and deep pits. */
static void cut_earth(Section *s) {
    Json *p = s->source->plan, *levels = get(p, "levels");
    Bounds b = model_box(p, NULL, NULL);
    if (!b.valid)
        return;
    V u = v(s->u.x, s->u.z), dir = v(s->planes[0].n.x, s->planes[0].n.z);
    double t = -s->planes[0].k, grade = grade_height(p), lo = 1e10, hi = -1e10, low = grade - 60;
    for (int i = 0; i < 4; i++) {
        double x = dot(u, v(i & 1 ? b.lo.x : b.hi.x, i & 2 ? b.lo.y : b.hi.y));
        lo = fmin(lo, x - 250);
        hi = fmax(hi, x + 250);
    }
    typedef struct {
        Range1 range;
        double top;
    } Hole;
    Hole *holes = resize(NULL, 4096 * sizeof(Hole));
    int used = 0;
    EACH (levels, i) {
        Json *l = at(levels, i);
        if (num(l, "elevation") >= grade - 12)
            continue;
        double top = num(l, "elevation") - num(l, "floorThickness") - 1;
        low = fmin(low, top - 36);
        Faces f = detect(p, id(l));
        for (int j = 0; j < f.n && used < 4096; j++) {
            Range1 r[256];
            int n = line_intervals(f.room[j].p, f.room[j].n, u, dir, t, r, COUNT(r));
            for (int k = 0; k < n && used < 4096; k++)
                holes[used++] = (Hole){r[k], top};
        }
        free_faces(&f);
    }
    double *x = resize(NULL, ((size_t)used * 2 + 2) * sizeof(double));
    x[0] = lo;
    x[1] = hi;
    for (int i = 0; i < used; i++) {
        x[2 * i + 2] = holes[i].range.lo;
        x[2 * i + 3] = holes[i].range.hi;
    }
    qsort(x, 2 + (size_t)used * 2, sizeof(double), cmp_x);
    /* Keep finish faces and openings in front of this fill. */
    s->origin = plus(s->origin, times(s->planes[0].n, .08));
    for (int i = 1; i < 2 * used + 2; i++) {
        if (x[i] - x[i - 1] < .001)
            continue;
        double mid = (x[i] + x[i - 1]) * .5, top = grade;
        for (int k = 0; k < used; k++)
            if (mid > holes[k].range.lo && mid < holes[k].range.hi)
                top = fmin(top, holes[k].top);
        cut_quad(s, x[i - 1], x[i], (Crossing){low, low, low}, (Crossing){top, top, top}, 0xb6a28a);
    }
    free(holes);
    free(x);
}
/* The distant ground is a view surface. It never enters building bounds,
   takeoffs, section cuts, or model exports. */
bool draw_ground(Scene *s, Json *camera, int level, bool walk) {
    Json *p = s->plan, *floor0 = at(get(p, "levels"), level);
    double z = number(settings(p), "grade", grade_height(p));
    if (s->xray) {
        Json *levels = get(p, "levels");
        EACH (levels, i)
            z = fmin(z, num(at(levels, i), "elevation") - num(at(levels, i), "floorThickness") - 6);
    }
    if (!s->triangle || s->framing || s->skip_terrain || s->omit_roofs || get(camera, "section") ||
        get(camera, "clip") || get(camera, "_slices") || !visible(p, "ground", true) ||
        (!walk && floor0 && num(floor0, "elevation") < z - 1))
        return false;
    Scene ground = *s;
    ground.level = site_floor(p);
    ground.room = -1;
    ground.proxy = NULL;
    uint32_t material = surface_finish(&ground, NULL, "ground", "ground-grass", 0x7d9a5a);
    z -= TERRAIN_DROP;
    if (visible(p, "terrain", true) && !flag(get(p, "terrain"), "cleared")) {
        TerrainField *f = s->ground ? s->ground : terrain_field(p);
        if (f)
            z = fmin(z, terrain_bottom(f, get(p, "terrain")));
        if (!s->ground)
            terrain_free(f);
    }
    V3 center = {0, z, 0}, previous = {25000, z, 0};
    for (int i = 1; i <= 64; i++) {
        double angle = i * 2 * PI / 64;
        V3 q = {25000 * cos(angle), z, 25000 * sin(angle)};
        s->triangle(s->user, center, q, previous, material);
        previous = q;
    }
    return true;
}
int camera_cuts(Json *p, Json *camera, CutPlane planes[9]) {
    int n = section_planes(p, camera, planes);
    return n + slider_planes(p, get(camera, "_slices"), planes + n);
}
void slice_model(Scene *s, Json *camera, void (*draw)(Scene *)) {
    Scene view = *s;
    view.hide_facing = flag(camera, "hideFacing") && view.camera_known;
    if (view.hide_facing) {
        // An interior view must keep the shell, including the walls of
        // adjoining rooms beyond an offset or an upper floor.
        double height = num(get(camera, "position"), "y");
        Json *levels = get(s->plan, "levels");
        EACH (levels, i) {
            Json *l = at(levels, i);
            double floor0 = num(l, "elevation");
            if (height < floor0 - 1 || height > floor0 + number(l, "height", 96) + 1)
                continue;
            Faces f = detect(s->plan, id(l));
            bool inside0 = room_at(&f, view.camera) >= 0;
            free_faces(&f);
            if (inside0) {
                view.hide_facing = false;
                break;
            }
        }
    }
    if (get(camera, "section") || is(camera, "kind", "orthographic"))
        view.ceilings = true;
    if (get(camera, "_topLevel") && !get(camera, "section"))
        view.top_level = find_id(get(s->plan, "levels"), text(camera, "_topLevel"));
    if (is(camera, "view", "floor-overview") && find_id(get(s->plan, "levels"), text(camera, "levelId"))) {
        view.cut_floor = text(camera, "levelId");
        view.only_level = option(camera, "showLowerFloors", true) ? NULL : view.cut_floor;
        view.ceilings = false;
        view.omit_roofs = true;
    }
    Section sec = {.source = &view, .solid = s->triangle, .glass = s->glass, .user = s->user};
    sec.n = camera_cuts(s->plan, camera, sec.planes);
    if (sec.n) {
        sec.poche = option(camera, "poche", true);
        if (sec.poche && get(camera, "section"))
            view.cut_only = cut_only;
        CutPlane cut = sec.planes[0];
        sec.origin = times(cut.n, -cut.k);
        sec.u = normalized(normal3(cut.n, fabs(cut.n.y) > .9999 ? (V3){0, 0, 1} : (V3){0, 1, 0}));
        sec.v = normal3(sec.u, cut.n);
        view.user = &sec;
        view.triangle = cut_mesh;
        if (s->glass)
            view.glass = cut_glass;
    }
    draw(&view);
    s->turning_plants = view.turning_plants;
    if (!sec.n)
        return;
    cap_solid(&sec);
    if (get(camera, "section") && !is(camera, "view", "wall-elevation"))
        cut_earth(&sec);
    free(sec.edge);
}
void build_view(Scene *s, Json *camera) {
    slice_model(s, camera, scene_build);
}
