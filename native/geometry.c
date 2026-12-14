#include "house.h"

Json *point(V p) {
    Json *j = node(OBJECT);
    setxy(j, p);
    return j;
}
void setpt(Json *j, const char *key, V p) {
    Json *c = get(j, key);
    if (!c || c->kind != OBJECT)
        put(j, key, point(p));
    else
        setxy(c, p);
}
V closest(V p, V a, V b) {
    V d = sub(b, a);
    double n = dot(d, d);
    return n < 1e-12 ? a : add(a, mul(d, clamp(dot(sub(p, a), d) / n, 0, 1)));
}
bool inside(V p, const V *poly, int n) {
    bool in = false;
    for (int i = 0, j = n - 1; i < n; j = i++) {
        V a = poly[i], b = poly[j];
        if ((a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x)
            in = !in;
    }
    return in;
}
void include(Bounds *b, V p) {
    if (!isfinite(p.x) || !isfinite(p.y) || fabs(p.x) > 1e8 || fabs(p.y) > 1e8)
        return;
    if (!b->valid) {
        b->lo = b->hi = p;
        b->valid = true;
    }
    b->lo = v(fmin(b->lo.x, p.x), fmin(b->lo.y, p.y));
    b->hi = v(fmax(b->hi.x, p.x), fmax(b->hi.y, p.y));
}
int clip_polygon(const V *points, int n, V normal, double threshold, V *out, int capacity) {
    int m = 0;
    for (int i = 0; i < n; i++) {
        V a = points[i], b = points[(i + 1) % n];
        double da = dot(a, normal) - threshold, db = dot(b, normal) - threshold;
        if (da >= -1e-7) {
            if (m >= capacity)
                return 0;
            out[m++] = a;
        }
        if ((da > 1e-7 && db < -1e-7) || (db > 1e-7 && da < -1e-7)) {
            if (m >= capacity)
                return 0;
            out[m++] = add(a, mul(sub(b, a), da / (da - db)));
        }
    }
    return m;
}
bool arc_geometry(V start, V mid, V end, V *center, double *sweep) {
    V a = sub(mid, start), b = sub(end, start);
    double det = cross(a, b) * 2;
    if (fabs(det) <= 1e-8)
        return false;
    *center = add(start, mul(perp(sub(mul(a, dot(b, b)), mul(b, dot(a, a)))), 1 / det));
    V u = sub(start, *center), t = sub(end, *center);
    *sweep = atan2(cross(u, t), dot(u, t));
    if (*sweep * det < 0)
        *sweep += det > 0 ? 2 * PI : -2 * PI;
    return true;
}
Bounds bounds(Json *plan, const char *level) {
    Bounds b = {0};
    Json *terrain = get(plan, "terrain");
    if (terrain && !flag(terrain, "cleared") && (!level || SAME(level, id(site_floor(plan)))))
        b = site_bounds(plan);
    const char *names[] = {"walls",        "objects",       "annotations",
                           "dimensions",   "cadShapes",     "roofPlanes",
                           "stairs",       "decks",         "paved",
                           "beams",        "mepRuns",       "fences",
                           "terrainWalls", "propertyLines", "cadBlocks",
                           "cadImports",   "framingLines",  "framingMembers",
                           "countertops",  "backsplashes",  "moldingPolylines",
                           "gableLines",   "ceilingPlanes", "slabs",
                           "piers"};
    for (int i = 0; i < COUNT(names); i++) {
        Json *a = get(plan, names[i]);
        EACH (a, k) {
            Json *x = at(a, k);
            if (SAME(names[i], "framingMembers")) {
                const char *floor_id = *text(x, "planLevelId") ? text(x, "planLevelId") : text(x, "levelId");
                V start, end;
                if ((!level || SAME(level, floor_id)) && frame_endpoints(x, &start, &end)) {
                    include(&b, start);
                    include(&b, end);
                }
                continue;
            }
            if (level && get(x, "levelId") && !is(x, "levelId", level) && !is(x, "kind", "north"))
                continue;
            if (SAME(names[i], "cadBlocks") || SAME(names[i], "dimensions") || SAME(names[i], "cadImports")) {
                Bounds bb = SAME(names[i], "dimensions")   ? dim_bounds(plan, x)
                            : SAME(names[i], "cadImports") ? imported_bounds(plan, x)
                                                           : cad_block_bounds(plan, x);
                if (bb.valid) {
                    include(&b, bb.lo);
                    include(&b, bb.hi);
                }
                continue;
            }
            if (SAME(names[i], "cadShapes")) {
                include_cad(&b, x);
                continue;
            }
            if (SAME(names[i], "ceilingPlanes") || SAME(names[i], "piers")) {
                V q[32];
                int n = 4;
                if (SAME(names[i], "piers"))
                    n = pier_outline(x, q);
                else
                    ceiling_corners(x, q);
                for (int j = 0; j < n; j++)
                    include(&b, q[j]);
                continue;
            }
            if (get(x, "a")) {
                include(&b, pt(x, "a"));
                include(&b, pt(x, "b"));
                if (get(x, "offset")) {
                    V d = mul(perp(unit(vec(x))), num(x, "offset"));
                    include(&b, add(pt(x, "a"), d));
                    include(&b, add(pt(x, "b"), d));
                }
            }
            if (get(x, "at"))
                include(&b, pt(x, "at"));
            if (get(x, "x")) {
                V q = xy(x), corners[4];
                double angle = num(x, "rotation"), depth = num(x, "depth");
                if (SAME(names[i], "stairs")) {
                    StairLayout layout = stair_layout(plan, x, NULL, NULL);
                    include(&b, layout.box.lo);
                    include(&b, layout.box.hi);
                    continue;
                }
                footprint(q, angle, num(x, "width"), depth, corners);
                for (int j = 0; j < 4; j++)
                    include(&b, corners[j]);
            }
            Json *pts = get(x, "pts");
            if (!pts)
                pts = get(x, "outline");
            EACH (pts, t) {
                V q = xy(at(pts, t));
                double r = is(x, "shape", "line") ? num(x, "width") / 2
                                                  : fmax(num(x, "r"), fmax(num(x, "rx"), num(x, "ry")));
                include(&b, sub(q, v(r, r)));
                include(&b, add(q, v(r, r)));
            }
        }
    }
    return b;
}

/* Intersect two offset wall faces. Limit the spike at nearly parallel joins. */
static V join(V p, V u, double h, V q, V d, double k) {
    V a = add(p, mul(perp(u), h)), b = add(q, mul(perp(d), k));
    double det = cross(u, d);
    if (fabs(det) < 1e-7)
        return a;
    double s = cross(sub(b, a), d) / det;
    return fabs(s) > 8 * (fabs(h) + fabs(k)) ? a : add(a, mul(u, s));
}
bool offset_ring(const V *points, int n, double inset, V *out) {
    if (n < 3 || n > 8192)
        return false;
    double signed_area = 0;
    for (int i = 0; i < n; i++)
        signed_area += cross(points[i], points[(i + 1) % n]);
    if (fabs(signed_area) < .001)
        return false;
    double amount = signed_area < 0 ? -inset : inset;
    for (int i = 0; i < n; i++) {
        V p = points[i], u = unit(sub(p, points[(i + n - 1) % n])), d = unit(sub(points[(i + 1) % n], p));
        out[i] = join(p, u, amount, p, d, amount);
    }
    for (int i = 0; i < n; i++) {
        int next = (i + 1) % n;
        if (dot(sub(out[next], out[i]), sub(points[next], points[i])) <= .000001)
            return false;
        if (inset > 0 && !inside(out[i], points, n))
            return false;
    }
    return true;
}
/* All offsets are signed distances to the left of the directed wall. */
Range1 wall_band(Json *p, Json *w, WallSection section) {
    double half = num(w, "thickness") * .5;
    if (section == WALL_FOOTING) {
        half = number(w, "footingWidth", number(get(p, "foundation"), "footingWidth", 16)) * .5;
        return (Range1){-half, half};
    }
    Json *pony = get(w, "pony");
    Range1 plain = {-half, half};
    if (section == WALL_UPPER || !pony || (section == WALL_CAP && !flag(pony, "cap")))
        return plain;
    Json *lower = find_id(get(p, "wallTypes"), text(pony, "lowerTypeId"));
    double lo = type_width(lower) * .5;
    if (lo <= 0)
        return plain;
    double shift = pony_offset(p, w, lower);
    if (section == WALL_LOWER)
        return (Range1){shift - lo, shift + lo};
    double sign = flag(w, "reverseLayers") ? -1 : 1;
    double inner = sign * (half - .25), outer = sign * (fmax(half, lo + sign * shift) + 1);
    return (Range1){fmin(inner, outer), fmax(inner, outer)};
}
/* One spatial index per read-only pass. Both end joins and tee gaps have
   a half-inch tolerance. Keep plan order for coincident branches. */
typedef struct {
    V lo, hi;
    int index;
} WallBox;
struct WallIndex {
    Json *all, nearby;
    WallBox *boxes;
    int *matches;
};
static int wall_x(const void *left, const void *right) {
    const WallBox *a = left, *b = right;
    double x = a->lo.x + a->hi.x, y = b->lo.x + b->hi.x;
    return (x > y) - (x < y);
}
static int wall_y(const void *left, const void *right) {
    const WallBox *a = left, *b = right;
    double x = a->lo.y + a->hi.y, y = b->lo.y + b->hi.y;
    return (x > y) - (x < y);
}
static int wall_sequence(const void *left, const void *right) {
    return *(const int *)left - *(const int *)right;
}
static WallBox wall_box(Json *w, int index) {
    V a = pt(w, "a"), b = pt(w, "b");
    return (WallBox){v(fmin(a.x, b.x), fmin(a.y, b.y)), v(fmax(a.x, b.x), fmax(a.y, b.y)), index};
}
// Interior boxes use the second half of the same allocation. A subtree of
// n leaves occupies n-1 interior slots, so neither links nor pointers are needed.
static void group_walls(WallBox *leaf, WallBox *tree, int n) {
    if (n < 2)
        return;
    *tree = *leaf;
    for (int i = 1; i < n; i++) {
        tree->lo.x = fmin(tree->lo.x, leaf[i].lo.x);
        tree->lo.y = fmin(tree->lo.y, leaf[i].lo.y);
        tree->hi.x = fmax(tree->hi.x, leaf[i].hi.x);
        tree->hi.y = fmax(tree->hi.y, leaf[i].hi.y);
    }
    if (n <= 8)
        return;
    qsort(leaf, (size_t)n, sizeof *leaf, tree->hi.x - tree->lo.x >= tree->hi.y - tree->lo.y ? wall_x : wall_y);
    int left = n / 2;
    group_walls(leaf, tree + 1, left);
    group_walls(leaf + left, tree + left, n - left);
}
WallIndex *wall_index(Json *walls) {
    WallIndex *index = resize(NULL, sizeof *index);
    *index = (WallIndex){.all = walls};
    int n = count(walls);
    if (n < 32)
        return index;
    index->nearby = (Json){.kind = ARRAY, .child = resize(NULL, (size_t)n * sizeof(Json *)), .cap = n};
    index->boxes = resize(NULL, (size_t)n * 2 * sizeof *index->boxes);
    index->matches = resize(NULL, (size_t)n * sizeof *index->matches);
    for (int i = 0; i < n; i++)
        index->boxes[i] = wall_box(at(walls, i), i);
    group_walls(index->boxes, index->boxes + n, n);
    return index;
}
void free_wall_index(WallIndex *index) {
    if (!index)
        return;
    free(index->boxes);
    free(index->matches);
    free(index->nearby.child);
    free(index);
}
static bool intersects_wall(const WallBox *a, const WallBox *b) {
    return a->lo.x <= b->hi.x && a->hi.x >= b->lo.x && a->lo.y <= b->hi.y && a->hi.y >= b->lo.y;
}
static void scan_walls(WallIndex *index, const WallBox *leaf, const WallBox *tree, int n,
                       const WallBox *query) {
    if (!intersects_wall(tree, query))
        return;
    if (n <= 8) {
        for (int i = 0; i < n; i++)
            if (intersects_wall(leaf + i, query))
                index->matches[index->nearby.n++] = leaf[i].index;
        return;
    }
    int left = n / 2;
    scan_walls(index, leaf, tree + 1, left, query);
    scan_walls(index, leaf + left, tree + left, n - left, query);
}
Json *nearby_walls(WallIndex *index, Json *wall) {
    if (!index->boxes)
        return index->all;
    WallBox query = wall_box(wall, 0);
    query.lo = sub(query.lo, v(.52, .52));
    query.hi = add(query.hi, v(.52, .52));
    index->nearby.n = 0;
    int size = index->nearby.cap;
    scan_walls(index, index->boxes, index->boxes + size, size, &query);
    int n = index->nearby.n;
    if (n > size / 2)
        return index->all;
    if (n > 1)
        qsort(index->matches, (size_t)n, sizeof(int), wall_sequence);
    for (int i = 0; i < n; i++)
        index->nearby.child[i] = at(index->all, index->matches[i]);
    return &index->nearby;
}

static double wall_distance(Range1 band, bool reverse, int side) {
    if (reverse)
        return side ? -band.hi : -band.lo;
    return side ? band.lo : band.hi;
}
static void joined_outline(Json *plan0, Json *walls, Json *w, WallSection section, V corners[4]) {
    Range1 band = wall_band(plan0, w, section);
    for (int end = 0; end < 2; end++) {
        V p = pt(w, end ? "b" : "a"), u = mul(unit(vec(w)), end ? -1 : 1);
        double best[2] = {2 * PI, 2 * PI};
        V tips[2];
        for (int side = 0; side < 2; side++)
            tips[side] = add(p, mul(perp(u), wall_distance(band, end != 0, side)));
        EACH (walls, i) {
            Json *other = at(walls, i);
            if (other == w || !is(other, "levelId", text(w, "levelId")) || is(other, "kind", "divider"))
                continue;
            if (section == WALL_FOOTING && !has_footing(plan0, other))
                continue;
            V a = pt(other, "a"), b = pt(other, "b"), q = closest(p, a, b);
            if (dist(p, q) > .51)
                continue;
            Range1 adjacent = wall_band(plan0, other, section);
            for (int j = 0; j < 2; j++) {
                V t = sub(j ? b : a, q);
                if (length(t) < .51)
                    continue;
                V d = unit(t);
                double angle = atan2(cross(u, d), dot(u, d));
                if (angle < 0)
                    angle += 2 * PI;
                for (int side = 0; side < 2; side++) {
                    double delta = side ? 2 * PI - angle : angle;
                    if (delta < .001 || delta >= best[side])
                        continue;
                    best[side] = delta;
                    tips[side] = join(p, u, wall_distance(band, end != 0, side), q, d,
                                      wall_distance(adjacent, j == 0, 1 - side));
                }
            }
        }
        corners[end ? 2 : 0] = tips[0];
        corners[end ? 1 : 3] = tips[1];
    }
}
void outline(Json *walls, Json *w, V corners[4]) {
    joined_outline(NULL, walls, w, WALL_UPPER, corners);
}
void section_corners(Json *p, Json *w, WallSection section, double start, double end, V out[4]) {
    section_outline(p, get(p, "walls"), w, section, start, end, out);
}
void section_outline(Json *p, Json *walls, Json *w, WallSection section, double start, double end, V out[4]) {
    Range1 band = wall_band(p, w, section);
    V u = unit(vec(w)), n = perp(u);
    double full = length(vec(w));
    if (start < .00001 || end >= full - .00001)
        joined_outline(p, walls, w, section, out);
    if (start >= .00001) {
        V a = along(w, start);
        out[0] = add(a, mul(n, band.hi));
        out[3] = add(a, mul(n, band.lo));
    }
    if (end < full - .00001) {
        V b = along(w, end);
        out[1] = add(b, mul(n, band.hi));
        out[2] = add(b, mul(n, band.lo));
    }
}

typedef struct {
    V a, b, u;
    double len;
    Json *w;
    int n, cap;
    double *cuts;
} Line;
typedef struct {
    V p;
    int first;
} Vertex;
typedef struct {
    int start, end, sibling, next;
    bool seen;
    V dir;
    double half;
} Half;
/* Stops on a painted wall face follow the attached end of the branch.
   Only the face approached by that branch loses the width of the joint. */
typedef struct {
    Json *stem;
    int end, side;
    double s, lo, hi;
} FaceTee;
bool carries_region(Json *w) {
    return w && !is(w, "kind", "divider") && !is(w, "kind", "railing") && !is(w, "kind", "deck-railing") &&
           length(vec(w)) > .01;
}
static int tee_order(const void *x, const void *y) {
    const FaceTee *a = x, *b = y;
    return a->lo < b->lo ? -1 : a->lo > b->lo;
}
static FaceTee *find_tees(Json *walls, Json *w, int *count0, bool all) {
    FaceTee *list = NULL;
    int n = 0, cap = 0;
    V origin = pt(w, "a"), u = unit(vec(w)), normal = perp(u);
    double len = length(vec(w)), half = num(w, "thickness") * .5;
    EACH (walls, i) {
        Json *other = at(walls, i);
        if (other == w || !is(other, "levelId", text(w, "levelId")) || (!all && !carries_region(other)))
            continue;
        for (int end = 0; end < 2; end++) {
            V q = pt(other, end ? "b" : "a"), arm = unit(sub(pt(other, end ? "a" : "b"), q));
            V rel = sub(q, origin);
            double s = dot(rel, u), off = dot(rel, normal), det = dot(arm, normal);
            if (s <= .01 || s >= len - .01 || fabs(off) > .5 || fabs(det) < 1e-6)
                continue;
            int side = det > 0 ? 1 : -1;
            if (all && fabs(det) < .1)
                det = side * .1;
            double mid = s + dot(arm, u) * (side * half - off) / det;
            double reach = fabs(num(other, "thickness") * .5 / det);
            if (n == cap) {
                cap = cap ? cap * 2 : 8;
                list = resize(list, (size_t)cap * sizeof(FaceTee));
            }
            list[n++] = (FaceTee){other, end, side, s, mid - reach, mid + reach};
            break;
        }
    }
    if (n > 1)
        qsort(list, (size_t)n, sizeof(FaceTee), tee_order);
    *count0 = n;
    return list;
}

static FaceTee *wall_tees(Json *p, Json *w, int *n) {
    return find_tees(get(p, "walls"), w, n, false);
}
/* The finish plane starts at the miter, not at the centerline junction.
   T branches hide only the face they approach, including oblique joints. */
int wall_face_spans(Json *walls, Json *wall, const Faces *faces, WallFinishSpan **out) {
    *out = NULL;
    int first = -1, last = -1;
    for (int i = 0; i < faces->edges; i++) {
        if (faces->edge[i].wall == wall) {
            if (first < 0)
                first = i;
            last = i;
        } else if (first >= 0)
            break;
    }
    V origin = pt(wall, "a"), dir = unit(vec(wall)), q[4];
    outline(walls, wall, q);
    int count0 = 0, n = 0, cap = 0;
    FaceTee *tees = find_tees(walls, wall, &count0, true);
    for (int side = 0; side < 2; side++) {
        double a = dot(sub(q[side ? 3 : 0], origin), dir), b = dot(sub(q[side ? 2 : 1], origin), dir);
        double from = fmin(a, b), end = fmax(a, b);
        int sign = side ? -1 : 1;
        for (int i = first; i <= last; i++) {
            Stretch e = i < 0 ? (Stretch){origin, pt(wall, "b"), wall, -1, -1} : faces->edge[i];
            double start = fmax(0, dot(sub(e.a, origin), dir));
            double stop = dot(sub(e.b, origin), dir);
            double to = i == last ? end : stop, next = to;
            bool joint = false;
            for (int k = 0; k < count0 && i != last; k++) {
                FaceTee t = tees[k];
                if (t.side != sign || fabs(t.s - stop) >= .5)
                    continue;
                to = joint ? fmin(to, t.lo) : t.lo;
                next = joint ? fmax(next, t.hi) : t.hi;
                joint = true;
            }
            double x = from;
            for (int k = 0; k <= count0 && to > x + .01; k++) {
                if (k < count0 && (tees[k].side != sign || tees[k].hi <= x))
                    continue;
                double y = k < count0 ? fmin(to, tees[k].lo) : to;
                if (y > x + .01) {
                    if (n == cap) {
                        cap = cap ? 2 * cap : 8;
                        *out = resize(*out, (size_t)cap * sizeof **out);
                    }
                    (*out)[n++] = (WallFinishSpan){x, y, start, stop, i, side ? e.right : e.left, side == 0};
                }
                if (k == count0 || y >= to)
                    break;
                x = fmax(x, tees[k].hi);
            }
            from = next;
        }
    }
    free(tees);
    return n;
}
typedef struct {
    double position;
    Range1 left, right;
} JointGap;
static int by_gap(const void *a, const void *b) {
    double d = ((const JointGap *)a)->position - ((const JointGap *)b)->position;
    return (d > 0) - (d < 0);
}
static void add_cover(Range1 *side, Range1 cut) {
    if (side->hi <= side->lo)
        *side = cut;
    else
        *side = (Range1){fmin(cut.lo, side->lo), fmax(cut.hi, side->hi)};
}
/* Join edges run from each branch face to the centre of the tee.
   A through junction instead connects opposing branch faces. */
static JointGap *layer_gaps(Json *p, Json *walls, Json *w, WallSection section, Range1 band, int *out) {
    int n = 0;
    FaceTee *tee = find_tees(walls, w, &n, false);
    Json *ops = get(p, "openings");
    int cap = n + 8;
    JointGap *gaps = resize(NULL, (size_t)cap * sizeof *gaps);
    V u = unit(vec(w)), normal = perp(u);
    for (int i = 0; i < n; i++) {
        FaceTee t = tee[i];
        V a = pt(t.stem, t.end ? "b" : "a"), arm = mul(unit(vec(t.stem)), t.end ? -1 : 1);
        double det = dot(arm, normal), offset = dot(sub(a, pt(w, "a")), normal);
        double middle = t.s + dot(arm, u) * ((t.side > 0 ? band.hi : band.lo) - offset) / det;
        Range1 side = wall_band(p, t.stem, section);
        double x = middle - wall_distance(side, t.end != 0, 0) / det;
        double y = middle - wall_distance(side, t.end != 0, 1) / det;
        Range1 cut = {fmin(x, y), fmax(x, y)}, point0 = {t.s, t.s};
        gaps[i] = (JointGap){t.s, t.side > 0 ? cut : point0, t.side < 0 ? cut : point0};
    }
    free(tee);
    EACH (ops, i) {
        Json *o = at(ops, i);
        if (!is(o, "wallId", id(w)) ||
            (section == WALL_LOWER && num(o, "sill") >= num(get(w, "pony"), "height")))
            continue;
        double s = num(o, "offset"), h = num(o, "width") * .5;
        if (h <= 0)
            continue;
        if (n == cap) {
            cap *= 2;
            gaps = resize(gaps, (size_t)cap * sizeof *gaps);
        }
        gaps[n++] = (JointGap){s, {s - h, s + h}, {s - h, s + h}};
    }
    if (n > 1)
        qsort(gaps, (size_t)n, sizeof *gaps, by_gap);
    int j = 0;
    for (int i = 0; i < n; i++) {
        if (j && fabs(gaps[j - 1].position - gaps[i].position) < .01) {
            add_cover(&gaps[j - 1].left, gaps[i].left);
            add_cover(&gaps[j - 1].right, gaps[i].right);
        } else
            gaps[j++] = gaps[i];
    }
    *out = j;
    return gaps;
}
static int range_start(const void *x, const void *y) {
    const Range1 *a = x, *b = y;
    return (a->lo > b->lo) - (a->lo < b->lo);
}
/* At a T only the face touching the branch is interrupted. A wall end
   joined to another wall has no visible cap. */
void framing_edges(Json *p, Json *walls, Json *w, const V corners[4], FrameEdge emit, void *context) {
    if (!emit || !framed_wall(p, w))
        return;
    V u = unit(vec(w)), normal = perp(u), origin = pt(w, "a");
    double width = num(w, "thickness");
    int n = 0;
    JointGap *gaps = layer_gaps(p, walls, w, WALL_UPPER, wall_band(p, w, WALL_UPPER), &n);
    Range1 *ranges = n ? resize(NULL, (size_t)n * sizeof(Range1)) : NULL;
    for (int side = 0; side < 2; side++) {
        V start = add(origin, mul(normal, side ? -width * .5 : width * .5));
        double a = dot(sub(corners[side ? 3 : 0], origin), u), b = dot(sub(corners[side ? 2 : 1], origin), u);
        int used = 0;
        for (int i = 0; i < n; i++) {
            Range1 span = side ? gaps[i].right : gaps[i].left;
            if (span.hi > span.lo + .01)
                ranges[used++] = span;
        }
        if (used > 1)
            qsort(ranges, (size_t)used, sizeof(Range1), range_start);
        for (int i = 0; i < used && a < b; i++) {
            Range1 span = ranges[i];
            if (span.lo > a + .01)
                emit(context, add(start, mul(u, a)), add(start, mul(u, fmin(span.lo, b))));
            a = fmax(a, span.hi);
        }
        if (a < b - .01)
            emit(context, add(start, mul(u, a)), add(start, mul(u, b)));
    }
    free(ranges);
    free(gaps);
    for (int end = 0; end < 2; end++) {
        V q = pt(w, end ? "b" : "a");
        bool joined = false;
        EACH (walls, i) {
            Json *other = at(walls, i);
            if (other == w || !is(other, "levelId", text(w, "levelId")) || !carries_region(other))
                continue;
            if (dist(q, closest(q, pt(other, "a"), pt(other, "b"))) < .51) {
                joined = true;
                break;
            }
        }
        if (!joined)
            emit(context, corners[end], corners[3 - end]);
    }
    Json *openings = get(p, "openings");
    EACH (openings, i) {
        Json *o = at(openings, i);
        if (!is(o, "wallId", id(w)))
            continue;
        for (int k = -1; k <= 1; k += 2) {
            V c = along(w, num(o, "offset") + k * num(o, "width") * .5), half = mul(normal, width * .5);
            emit(context, sub(c, half), add(c, half));
        }
    }
}
static Range1 across(JointGap g, double t) {
    return (Range1){g.left.lo + (g.right.lo - g.left.lo) * t, g.left.hi + (g.right.hi - g.left.hi) * t};
}
static double edge_at(V corners[4], V origin, V u, double t, int end) {
    V a = corners[end];
    return dot(sub(add(a, mul(sub(corners[3 - end], a), t)), origin), u);
}
static bool same_boundary(Json *w, Json *type, double off) {
    double sign = flag(w, "reverseLayers") ? -1 : 1, width = num(w, "thickness"), cursor = width * .5;
    Json *layers = get(type, "layers");
    double total = type_width(type);
    if (fabs(cursor - sign * off) < .02)
        return true;
    if (total > 0)
        EACH (layers, i) {
            cursor -= width * num(at(layers, i), "thickness") / total;
            if (fabs(cursor - sign * off) < .02)
                return true;
        }
    return false;
}
// Give both faces of the main structural layer first choice when finishes
// are too close together to show at this zoom. Walk in exterior order on
// both sides of a reversed wall so flipping it mirrors the same lines.
static void layer_lines(Json *type, double total, double width, double spacing, bool *show) {
    Json *layers = get(type, "layers");
    int main_layer = (int)clamp(num(type, "main"), 0, count(layers) - 1);
    double priority[2] = {-INFINITY, -INFINITY};
    for (int pass = 0; pass < 2; pass++) {
        double pos = 0, last = 0;
        for (int k = 1; k < count(layers); k++) {
            pos += width * fmax(0, num(at(layers, k - 1), "thickness")) / total;
            bool main_face = k == main_layer || k == main_layer + 1;
            if (main_face != (pass == 0))
                continue;
            show[k] = pos - last >= spacing && width - pos >= spacing;
            if (!main_face && (fabs(pos - priority[0]) < spacing || fabs(pos - priority[1]) < spacing))
                show[k] = false;
            if (show[k]) {
                last = pos;
                if (main_face)
                    priority[k - main_layer] = pos;
            }
        }
    }
}
void wall_strips(Json *p, Json *walls, Json *w, WallSection section, double spacing, StripVisitor visit,
                 void *ctx) {
    Json *types = get(p, "wallTypes"), *top = find_id(types, text(w, "typeId"));
    bool lower = section == WALL_LOWER;
    Json *type = lower ? find_id(types, text(get(w, "pony"), "lowerTypeId")) : top;
    Json *layers = get(type, "layers");
    Range1 band = wall_band(p, w, section);
    double full = band.hi - band.lo, total = type_width(type), len = length(vec(w));
    if (!visit || total <= 0 || full <= 0 || len <= 0 || section == WALL_CAP)
        return;
    V q[4], origin = pt(w, "a"), u = unit(vec(w)), normal = perp(u);
    section_outline(p, walls, w, section, 0, len, q);
    int n;
    JointGap *gap = layer_gaps(p, walls, w, section, band, &n);
    bool reverse = flag(w, "reverseLayers"), small[32];
    bool *show =
        !lower && count(layers) > COUNT(small) ? resize(NULL, (size_t)count(layers) * sizeof *show) : small;
    if (!lower)
        layer_lines(type, total, full, spacing, show);
    double t = 0, last = INFINITY;
    for (int j = 0; j < count(layers) + (int)lower; j++) {
        int k = reverse ? count(layers) - j - 1 : j;
        Json *l = at(layers, k);
        double next = fmin(1, t + num(l, "thickness") / total);
        double ya = band.hi - full * t, yb = band.hi - full * next;
        bool line = lower ? fabs(last - ya) >= spacing && !same_boundary(w, top, ya)
                          : j > 0 && show[reverse ? count(layers) - j : j];
        if (line)
            last = ya;
        if ((!lower && next > t) || line) {
            double a = edge_at(q, origin, u, t, 0), b = edge_at(q, origin, u, next, 0);
            double stopa = edge_at(q, origin, u, t, 1), stopb = edge_at(q, origin, u, next, 1);
            V head = add(origin, mul(normal, ya)), tail = add(origin, mul(normal, yb));
            for (int i = 0; i <= n; i++) {
                double x = stopa, y = stopb;
                Range1 cut_a = {0}, cut_b = {0};
                if (i < n) {
                    cut_a = across(gap[i], t);
                    cut_b = across(gap[i], next);
                    x = fmin(x, cut_a.lo);
                    y = fmin(y, cut_b.lo);
                }
                if (x > a + .001 || (!lower && y > b + .001)) {
                    V corners[] = {add(head, mul(u, a)), add(head, mul(u, fmax(x, a))),
                                   add(tail, mul(u, fmax(y, b))), add(tail, mul(u, b))};
                    visit(ctx, corners, lower ? NULL : l, line && x > a + .001);
                }
                if (i < n) {
                    a = fmin(stopa, fmax(a, cut_a.hi));
                    b = fmin(stopb, fmax(b, cut_b.hi));
                }
            }
        }
        t = next;
    }
    if (show != small)
        free(show);
    free(gap);
}

/* Area under a sloped wall top, clipped to a horizontal strip. The triangle
   term handles a slope that crosses the split height or an opening head. */
static double above_height(double a, double b, double h) {
    double lo = fmin(a, b) - h, hi = fmax(a, b) - h;
    if (hi <= 0)
        return 0;
    if (lo >= 0)
        return (lo + hi) * .5;
    return .5 * hi * hi / (hi - lo);
}
static double vertical_strip(Json *w, double x, double y, double bottom, double top) {
    if (x >= y || bottom >= top)
        return 0;
    double rise = (number(w, "heightB", num(w, "height")) - num(w, "height")) / fmax(.001, length(vec(w)));
    double a = num(w, "height") + x * rise, b = num(w, "height") + y * rise;
    return (above_height(a, b, bottom) - above_height(a, b, top)) * (y - x);
}
static double wall_voids(Json *w, Json *ops, double x, double y, double low, double high) {
    double holes = 0;
    EACH (ops, i) {
        Json *o = at(ops, i);
        if (!is(o, "wallId", id(w)))
            continue;
        double s = num(o, "offset"), r = num(o, "width") * .5, b = num(o, "sill");
        holes +=
            vertical_strip(w, fmax(x, s - r), fmin(y, s + r), fmax(low, b), fmin(high, b + num(o, "height")));
    }
    return holes;
}
double wall_net_area(Json *w, Json *ops, double x, double y, double low, double high) {
    return fmax(0, vertical_strip(w, x, y, low, high) - wall_voids(w, ops, x, y, low, high)) / 144;
}
void measure_wall_layers(Json *p, Json *walls, Json *w, LayerMeasure visit, void *context) {
    Json *types = get(p, "wallTypes"), *upper = find_id(types, text(w, "typeId")), *pony = get(w, "pony");
    Json *lower = find_id(types, text(pony, "lowerTypeId"));
    double len = length(vec(w)), width = num(w, "thickness");
    if (!visit || !upper || len < .001 || width < .001)
        return;
    double split = lower ? num(pony, "height") : 0;
    V q[4], u = unit(vec(w)), origin = pt(w, "a");
    outline(walls, w, q);
    int n = 0;
    FaceTee *tees = find_tees(walls, w, &n, true);
    Json *ops = get(p, "openings");
    for (int pass = lower ? 0 : 1; pass < 2; pass++) {
        double bottom = pass ? split : 0, top = pass ? INFINITY : split;
        Json *type = pass ? upper : lower, *layers = get(type, "layers");
        double holes = wall_voids(w, ops, 0, len, bottom, top);
        double covered[2] = {0};
        for (int k = 0; k < n; k++) {
            FaceTee t = tees[k];
            double mid = t.s, half = fmin((t.hi - t.lo) * .5, 5 * num(t.stem, "thickness"));
            covered[t.side < 0] += vertical_strip(w, mid - half, mid + half, bottom, top);
        }
        Range1 band = wall_band(p, w, pass ? WALL_UPPER : WALL_LOWER);
        bool reverse = flag(w, "reverseLayers");
        double cursor = reverse ? band.lo : band.hi, full = type_width(type);
        if (full <= 0)
            continue;
        EACH (layers, i) {
            double delta = num(at(layers, i), "thickness") * (band.hi - band.lo) / full * (reverse ? 1 : -1);
            double t = clamp(.5 - (cursor + delta * .5) / width, -.5, 1.5);
            double a = edge_at(q, origin, u, t, 0), b = edge_at(q, origin, u, t, 1);
            double loss = fmax(0, covered[0] + t * (covered[1] - covered[0]));
            double area = fmax(0, vertical_strip(w, a, b, bottom, top) - holes - loss);
            visit(context, type, i, area / 144);
            cursor += delta;
        }
    }
    free(tees);
}

static void set_stop(Json *r, const char *key, const FaceTee *t) {
    Json *stop = put(r, key, node(OBJECT));
    if (!t)
        return;
    setstr(stop, "stem", id(t->stem));
    setstr(stop, "end", t->end ? "b" : "a");
}
static double round_stop(double s) {
    return round(s * 1000) / 1000;
}
void full_region(Json *p, Json *w, Json *r, double x) {
    int n, side = is(r, "side", "right") ? -1 : 1;
    FaceTee *tees = wall_tees(p, w, &n), *a = NULL, *b = NULL;
    for (int i = 0; i < n; i++) {
        FaceTee *t = tees + i;
        if (t->side != side)
            continue;
        if (t->s <= x && (!a || a->s < t->s))
            a = t;
        if (t->s > x && (!b || t->s < b->s))
            b = t;
    }
    setnum(r, "s0", a ? round_stop(a->s) : 0);
    setnum(r, "s1", round_stop(b ? b->s : length(vec(w))));
    if (a)
        set_stop(r, "from", a);
    else
        unset(r, "from");
    if (b)
        set_stop(r, "to", b);
    else
        unset(r, "to");
    free(tees);
}
static FaceTee *find_stop(FaceTee *list, int n, Json *stop, double x, int side) {
    FaceTee *fallback = NULL;
    for (int i = 0; i < n; i++) {
        FaceTee *t = list + i;
        if (is(stop, "stem", id(t->stem)) && t->end == (int)is(stop, "end", "b"))
            return t;
        if (fabs(t->s - x) < .01 && (!fallback || t->side == side))
            fallback = t;
    }
    return fallback;
}
static bool settle_region(Json *p, Json *w, Json *r) {
    if (!carries_region(w) || !*id(r))
        return false;
    double len = length(vec(w)), h = num(w, "thickness");
    if (!flag(r, "full")) {
        double a = fmax(-h, fmin(num(r, "s0"), num(r, "s1"))),
               b = fmin(len + h, fmax(num(r, "s0"), num(r, "s1")));
        if (b - a < .5 || fabs(num(r, "y0") - num(r, "y1")) < .5)
            return false;
        if (a != num(r, "s0"))
            setnum(r, "s0", a);
        if (b != num(r, "s1"))
            setnum(r, "s1", b);
        return true;
    }
    int n = 0, side = is(r, "side", "right") ? -1 : 1;
    FaceTee *tees = get(r, "from") || get(r, "to") ? wall_tees(p, w, &n) : NULL;
    for (int k = 0; k < 2; k++) {
        const char *key = k ? "to" : "from", *offset = k ? "s1" : "s0";
        Json *stop = get(r, key);
        double x = num(r, offset);
        if (stop) {
            Json *stem = find_id(get(p, "walls"), text(stop, "stem"));
            FaceTee *t = find_stop(tees, n, stop, x, side);
            if (stem && dist(pt(stem, is(stop, "end", "b") ? "b" : "a"), pt(w, k ? "b" : "a")) < .01)
                unset(r, key);
            else if (t) {
                x = t->s;
                if (!is(stop, "stem", id(t->stem)) || !is(stop, "end", t->end ? "b" : "a"))
                    set_stop(r, key, t);
            } else if (*text(stop, "stem"))
                set_stop(r, key, NULL);
            if (k ? x >= len - .01 : x <= .01)
                unset(r, key);
        }
        if (!get(r, key))
            x = k ? len : 0;
        if (round_stop(x) != num(r, offset))
            setnum(r, offset, round_stop(x));
    }
    free(tees);
    return num(r, "s1") - num(r, "s0") >= .5;
}
void normalize_regions(Json *p) {
    Json *regions = get(p, "wallRegions");
    for (int i = count(regions) - 1; i >= 0; i--) {
        Json *r = at(regions, i);
        if (!settle_region(p, host(p, r), r))
            erase(p, r);
    }
}
int region_spans(Json *p, Json *w, Json *r, const V q[4], Range1 **out) {
    *out = NULL;
    if (!carries_region(w))
        return 0;
    int n = 0, side = is(r, "side", "right") ? -1 : 1;
    FaceTee *tees = wall_tees(p, w, &n);
    double a = num(r, "s0"), b = num(r, "s1"), lo = fmin(a, b), hi = fmax(a, b);
    if (flag(r, "full")) {
        Json *start = get(r, "from"), *end = get(r, "to");
        FaceTee *first = start ? find_stop(tees, n, start, a, side) : NULL,
                *last = end ? find_stop(tees, n, end, b, side) : NULL;
        lo = !start ? -INFINITY : !first ? a : first->side == side ? first->lo : first->s;
        hi = !end ? INFINITY : !last ? b : last->side == side ? last->hi : last->s;
    }
    V u = unit(vec(w)), o = pt(w, "a");
    a = dot(sub(q[side == 1 ? 0 : 3], o), u);
    b = dot(sub(q[side == 1 ? 1 : 2], o), u);
    lo = fmax(lo, fmin(a, b));
    hi = fmin(hi, fmax(a, b));
    Range1 *spans = resize(NULL, ((size_t)n + 1) * sizeof(Range1));
    int count0 = 0;
    for (int i = 0; i < n && hi - lo >= .01; i++) {
        FaceTee t = tees[i];
        if (t.side != side || t.hi <= lo || t.lo >= hi)
            continue;
        if (t.lo - lo >= .01)
            spans[count0++] = (Range1){lo, t.lo};
        lo = fmax(lo, t.hi);
    }
    if (hi - lo >= .01)
        spans[count0++] = (Range1){lo, hi};
    free(tees);
    *out = spans;
    return count0;
}

static int cmp_double(const void *a, const void *b) {
    double x = *(const double *)a, y = *(const double *)b;
    return (x > y) - (x < y);
}
static void cut(Line *l, double x) {
    if (l->n == l->cap) {
        l->cap = l->cap ? 2 * l->cap : 4;
        l->cuts = resize(l->cuts, (size_t)l->cap * sizeof(double));
    }
    l->cuts[l->n++] = x;
}
static int vertex(Vertex *nodes, int *n, V p) {
    for (int i = *n - 1; i >= 0; i--) {
        V d = sub(nodes[i].p, p);
        if (dot(d, d) <= .25)
            return i;
    }
    nodes[*n].p = p;
    nodes[*n].first = -1;
    return (*n)++;
}
V polygon_label(const V *p, int n, double area) {
    if (n <= 0 || fabs(area) < 1e-9)
        return n > 0 ? p[0] : v(0, 0);
    V c = {0};
    for (int i = 0; i < n; i++) {
        V a = p[i], b = p[(i + 1) % n];
        c = add(c, mul(add(a, b), cross(a, b)));
    }
    c = mul(c, 1 / (6 * area));
    if (inside(c, p, n))
        return c;
    /* A scan line inside a concave room can have several separate spans. */
    double *xs = resize(NULL, sizeof(double) * (size_t)n), best = 0;
    Bounds b = {0};
    for (int i = 0; i < n; i++)
        include(&b, p[i]);
    for (int row = 1; row < 12; row++) {
        double y = b.lo.y + (b.hi.y - b.lo.y) * row / 12;
        int m = 0;
        for (int i = 0; i < n; i++) {
            V a = p[i], z = p[(i + 1) % n];
            if ((a.y > y) != (z.y > y))
                xs[m++] = a.x + (z.x - a.x) * (y - a.y) / (z.y - a.y);
        }
        qsort(xs, (size_t)m, sizeof(double), cmp_double);
        for (int j = 1; j < m; j += 2)
            if (xs[j] - xs[j - 1] > best) {
                best = xs[j] - xs[j - 1];
                c = v((xs[j] + xs[j - 1]) * .5, y);
            }
    }
    free(xs);
    return c;
}
int room_at(const Faces *f, V p) {
    int best = -1;
    for (int i = 0; i < f->n; i++) {
        const Room *r = f->room + i;
        if (r->bounds.valid &&
            (p.x < r->bounds.lo.x || p.x > r->bounds.hi.x || p.y < r->bounds.lo.y || p.y > r->bounds.hi.y))
            continue;
        if ((best < 0 || r->area < f->room[best].area) && inside(p, r->p, r->n))
            best = i;
    }
    return best;
}
void free_faces(Faces *f) {
    for (int i = 0; i < f->n; i++) {
        free(f->room[i].p);
        free(f->room[i].edges);
    }
    free(f->room);
    free(f->edge);
    memset(f, 0, sizeof *f);
}
static int smaller_room(const void *a, const void *b) {
    const Room *x = *(Room *const *)a, *y = *(Room *const *)b;
    return x->area != y->area ? (x->area > y->area ? 1 : -1) : (x > y) - (x < y);
}
// Use wall centerlines so a tag still belongs to its room when a new
// finish covers the anchor. An enclosed room gets first choice of tags.
static void match_rooms(Faces *f, Json *tags, const char *level) {
    if (!count(tags) || !f->n)
        return;
    Json **left = resize(NULL, sizeof *left * (size_t)count(tags));
    int n = 0;
    EACH (tags, i)
        if (is(at(tags, i), "levelId", level))
            left[n++] = at(tags, i);
    if (n) {
        Room **order = resize(NULL, sizeof *order * (size_t)f->n);
        int max_edges = 0;
        for (int i = 0; i < f->n; i++) {
            order[i] = f->room + i;
            if (order[i]->n > max_edges)
                max_edges = order[i]->n;
        }
        qsort(order, (size_t)f->n, sizeof *order, smaller_room);
        V *center = resize(NULL, sizeof *center * (size_t)max_edges);
        for (int i = 0; i < f->n; i++) {
            Room *r = order[i];
            for (int j = 0; j < r->n; j++) {
                int k = r->edges[j];
                Stretch e = f->edge[k / 2];
                center[j] = k & 1 ? e.b : e.a;
            }
            for (int j = 0; j < n; j++)
                if (left[j] && inside(pt(left[j], "at"), center, r->n)) {
                    r->tag = left[j];
                    left[j] = NULL;
                    break;
                }
        }
        free(center);
        free(order);
    }
    free(left);
}
typedef struct {
    double angle;
    int half;
} Direction;

static int by_heading(const void *a, const void *b) {
    const Direction *x = a, *y = b;
    return x->angle < y->angle ? -1 : x->angle > y->angle ? 1 : x->half - y->half;
}

/* A dead-end partition changes neither the outline nor the measured room.
   Keep it as a stretch for picking, materials and temporary dimensions. */
static int order_faces(Vertex *nodes, int nn, Half *h, int m, int *order) {
    int *degree = resize(NULL, sizeof(int) * (size_t)nn);
    int *queue = resize(NULL, sizeof(int) * (size_t)nn);
    int n = 0;
    for (int i = 0; i < nn; i++) {
        degree[i] = 0;
        for (int j = nodes[i].first; j >= 0; j = h[j].sibling)
            degree[i]++;
        if (degree[i] == 1)
            queue[n++] = i;
    }
    for (int i = 0; i < n; i++) {
        int node_index = queue[i];
        if (degree[node_index] != 1)
            continue;
        for (int j = nodes[node_index].first; j >= 0; j = h[j].sibling) {
            if (h[j].seen)
                continue;
            h[j].seen = h[j ^ 1].seen = true;
            degree[node_index] = 0;
            if (--degree[h[j].end] == 1)
                queue[n++] = h[j].end;
            break;
        }
    }
    free(queue);
    Direction *dirs = resize(NULL, sizeof(Direction) * (size_t)m);
    int out = 0;
    for (int i = 0; i < nn; i++) {
        if (degree[i] < 2)
            continue;
        n = 0;
        for (int j = nodes[i].first; j >= 0; j = h[j].sibling)
            if (!h[j].seen)
                dirs[n++] = (Direction){atan2(h[j].dir.y, h[j].dir.x), j};
        qsort(dirs, (size_t)n, sizeof *dirs, by_heading);
        for (int k = 0; k < n; k++) {
            int half = dirs[k].half;
            h[half ^ 1].next = dirs[k ? k - 1 : n - 1].half;
            order[out++] = half;
        }
    }
    free(dirs);
    free(degree);
    return out;
}

static V room_corner(V prev, V p, Half a, Half b) {
    V x = add(prev, mul(perp(a.dir), a.half)), y = add(p, mul(perp(b.dir), b.half));
    double det = cross(a.dir, b.dir);
    if (fabs(det) < 1e-8)
        return y;
    V q = add(x, mul(a.dir, cross(sub(y, x), b.dir) / det));
    double miter = 6 * fmax(fabs(a.half), fabs(b.half));
    return dist(q, p) <= miter ? q : y;
}

Faces detect(Json *plan, const char *level) {
    return detect_boundaries(plan, level, NULL);
}
Faces detect_boundaries(Json *plan, const char *level, Json *outer) {
    Faces f = {0};
    Json *walls = get(plan, "walls");
    int n = 0;
    Line *lines = resize(NULL, (size_t)count(walls) * sizeof(Line));
    EACH (walls, i) {
        Json *w = at(walls, i);
        if (!is(w, "levelId", level) || flag(w, "noRoomDef") || is(w, "kind", "slab-footing") ||
            length(vec(w)) < .51)
            continue;
        if (n == 8192) {
            f.limited = true;
            break;
        }
        Line l = {pt(w, "a"), pt(w, "b"), unit(vec(w)), length(vec(w)), w, 0, 0, NULL};
        cut(&l, 0);
        cut(&l, l.len);
        lines[n++] = l;
    }
    /* Split only the graph at T-junctions. The host wall keeps its id. */
    int cuts = 2 * n;
    for (int i = 0; i < n && !f.limited; i++)
        for (int j = i + 1; j < n; j++) {
            Line *a = &lines[i], *b = &lines[j];
            double det = cross(a->u, b->u);
            if (fabs(det) < 1e-8)
                continue;
            V diff = sub(b->a, a->a);
            double s = cross(diff, b->u) / det, t = cross(diff, a->u) / det;
            if (s < -.5 || s > a->len + .5 || t < -.5 || t > b->len + .5)
                continue;
            if (s > .5 && s < a->len - .5) {
                cut(a, s);
                cuts++;
            }
            if (t > .5 && t < b->len - .5) {
                cut(b, t);
                cuts++;
            }
            if (cuts > 32768) {
                f.limited = true;
                break;
            }
        }
    Vertex *nodes = resize(NULL, sizeof(Vertex) * (size_t)cuts * 2);
    Half *h = resize(NULL, sizeof(Half) * (size_t)cuts * 2);
    f.edge = resize(NULL, sizeof(Stretch) * (size_t)cuts);
    int nn = 0;
    for (int i = 0; i < n; i++) {
        Line l = lines[i];
        qsort(l.cuts, (size_t)l.n, sizeof(double), cmp_double);
        int ia = vertex(nodes, &nn, l.a);
        for (int j = 1; j < l.n && !f.limited; j++) {
            int ib = vertex(nodes, &nn, j == l.n - 1 ? l.b : add(l.a, mul(l.u, l.cuts[j])));
            if (ia == ib)
                continue;
            int e = f.edges++;
            V a = nodes[ia].p, b = nodes[ib].p;
            f.edge[e] = (Stretch){a, b, l.w, -1, -1};
            for (int k = 0; k < 2; k++) {
                int s = k ? ib : ia;
                h[e * 2 + k] = (Half){s,
                                      k ? ia : ib,
                                      nodes[s].first,
                                      -1,
                                      false,
                                      mul(unit(sub(b, a)), k ? -1 : 1),
                                      num(l.w, "thickness") / 2};
                nodes[s].first = e * 2 + k;
            }
            ia = ib;
        }
        free(l.cuts);
    }
    free(lines);
    int m = f.edges * 2;
    int *order = resize(NULL, sizeof(int) * (size_t)m);
    int total = order_faces(nodes, nn, h, m, order);
    int *loop = resize(NULL, sizeof(int) * (size_t)m);
    for (int step = 0; step < total; step++) {
        int i = order[step];
        if (h[i].seen)
            continue;
        int j = i, k = 0;
        double signed_area = 0;
        while (!h[j].seen) {
            h[j].seen = true;
            loop[k++] = j;
            signed_area += cross(nodes[h[j].start].p, nodes[h[j].end].p);
            j = h[j].next;
        }
        if (j != i || k < 3 || fabs(signed_area) <= 1 || (signed_area < 0 && !outer))
            continue;
        V *poly = resize(NULL, (size_t)k * sizeof(V));
        double area = 0;
        for (int t = 0; t < k; t++) {
            Half a = h[loop[(t + k - 1) % k]], b = h[loop[t]];
            V p = nodes[b.start].p;
            poly[t] = room_corner(nodes[a.start].p, p, a, b);
        }
        for (int t = 0; t < k; t++)
            area += cross(poly[t], poly[(t + 1) % k]) / 2;
        if (signed_area < 0) {
            Json *ring = node(ARRAY);
            for (int t = k - 1; t >= 0; t--)
                push(ring, point(poly[t]));
            push(outer, ring);
            free(poly);
            continue;
        }
        if (area <= 1) {
            free(poly);
            continue;
        }
        for (int t = 0; t < k; t++) {
            Stretch *s = &f.edge[loop[t] / 2];
            if (loop[t] & 1)
                s->right = f.n;
            else
                s->left = f.n;
        }
        f.room = resize(f.room, sizeof(Room) * (size_t)(f.n + 1));
        int *edges = resize(NULL, (size_t)k * sizeof(int));
        memcpy(edges, loop, (size_t)k * sizeof(int));
        Room *room = f.room + f.n++;
        *room = (Room){poly, polygon_label(poly, k, area), k, area, NULL, edges};
        for (int t = 0; t < k; t++)
            include(&room->bounds, poly[t]);
    }
    free(order);
    free(nodes);
    free(loop);
    free(h);
    match_rooms(&f, get(plan, "roomTags"), level);
    for (int i = 0; i < f.edges; i++) {
        Stretch *s = &f.edge[i];
        V center = mul(add(s->a, s->b), .5);
        V off = mul(perp(unit(sub(s->b, s->a))), num(s->wall, "thickness") / 2 + 1);
        if (s->left < 0)
            s->left = room_at(&f, add(center, off));
        if (s->right < 0)
            s->right = room_at(&f, sub(center, off));
    }
    for (int i = 0; i < f.n; i++) {
        Room *r = f.room + i;
        V first = {0}, prev = {0};
        double standard = 0;
        for (int j = 0; j < r->n; j++) {
            int ia = r->edges[(j + r->n - 1) % r->n], ib = r->edges[j];
            Stretch a = f.edge[ia / 2], b = f.edge[ib / 2];
            V x = (ia & 1) ? a.b : a.a, y = (ib & 1) ? b.b : b.a, z = (ib & 1) ? b.a : b.b;
            double ha = (a.left < 0 || a.right < 0) ? -num(a.wall, "thickness") * .5 : 0;
            double hb = (b.left < 0 || b.right < 0) ? -num(b.wall, "thickness") * .5 : 0;
            V q = join(y, unit(sub(y, x)), ha, y, unit(sub(z, y)), hb);
            if (!j)
                first = q;
            else
                standard += cross(prev, q);
            prev = q;
        }
        r->standard_area = fabs(standard + cross(prev, first)) * .5;
    }
    return f;
}

bool in_outline(Json *ring, V q) {
    if (count(ring) < 3 || count(ring) > 8192)
        return false;
    bool hit = false;
    EACH (ring, i) {
        V a = xy(at(ring, i)), b = xy(at(ring, (i + 1) % count(ring)));
        if (dist(q, closest(q, a, b)) < .01)
            return true;
        if ((a.y > q.y) != (b.y > q.y) && a.x + (q.y - a.y) * (b.x - a.x) / (b.y - a.y) > q.x)
            hit = !hit;
    }
    return hit;
}

static int by_span_start(const void *a, const void *b) {
    double x = ((const Range1 *)a)->lo, y = ((const Range1 *)b)->lo;
    return (x > y) - (x < y);
}
static int by_cut(const void *a, const void *b) {
    double x = *(const double *)a, y = *(const double *)b;
    return (x > y) - (x < y);
}
/* Intersection with an infinite line, including collinear boundary edges. */
int ring_spans(Json *ring, V origin, V dir, double lo, double hi, Range1 *out, int cap) {
    int n = count(ring);
    if (n < 3 || n > 8192 || hi <= lo || cap < 1)
        return 0;
    double local[128], *x = n <= COUNT(local) ? local : resize(NULL, sizeof(double) * (size_t)n);
    Range1 small[192], *a = n <= 128 ? small : resize(NULL, sizeof(*a) * 2 * (size_t)n);
    int hits = 0, m = 0, k = 0;
    V u = unit(dir);
    EACH (ring, i) {
        V p = sub(xy(at(ring, i)), origin), q = sub(xy(at(ring, (i + 1) % n)), origin);
        double x0 = dot(p, u), x1 = dot(q, u), y0 = cross(u, p), y1 = cross(u, q);
        if (fabs(y0) < 1e-7)
            y0 = 0;
        if (fabs(y1) < 1e-7)
            y1 = 0;
        if ((y0 > 0) != (y1 > 0))
            x[hits++] = x0 + (x1 - x0) * y0 / (y0 - y1);
        else if (!y0 && !y1)
            a[m++] = (Range1){fmin(x0, x1), fmax(x0, x1)};
    }
    qsort(x, (size_t)hits, sizeof(double), by_cut);
    for (int i = 1; i < hits; i += 2)
        a[m++] = (Range1){x[i - 1], x[i]};
    qsort(a, (size_t)m, sizeof(*a), by_span_start);
    for (int i = 0; i < m; i++) {
        Range1 r = {fmax(lo, a[i].lo), fmin(hi, a[i].hi)};
        if (r.hi <= r.lo + 1e-6)
            continue;
        if (k && r.lo <= out[k - 1].hi + .000001)
            out[k - 1].hi = fmax(out[k - 1].hi, r.hi);
        else if (k < cap)
            out[k++] = r;
    }
    if (a != small)
        free(a);
    if (x != local)
        free(x);
    return k;
}

/* A ring set is a union of simple polygons. Split at crossings before
   labelling each side, so shared boundaries and partial overlaps cancel. */
typedef struct {
    V *q;
    int n;
    Bounds box;
    bool second;
} AreaRing;
typedef struct {
    AreaRing *rings;
    int n;
    int operation;
} Areas;
typedef struct {
    V a, b;
    bool used;
} OutlineEdge;
static bool area_test(const Areas *set, V p) {
    bool in[2] = {false, false};
    for (int i = 0; i < set->n; i++) {
        const AreaRing *a = set->rings + i;
        if (in[a->second] || p.x < a->box.lo.x || p.y < a->box.lo.y || p.x > a->box.hi.x || p.y > a->box.hi.y)
            continue;
        if (inside(p, a->q, a->n)) {
            if (set->operation == SHAPE_UNION)
                return true;
            if (set->operation == SHAPE_DIFFERENCE && a->second)
                return false;
            in[a->second] = true;
        }
    }
    return set->operation == SHAPE_INTERSECTION ? in[0] && in[1] : in[0];
}
static bool push_edge(OutlineEdge *edges, int *n, V a, V b) {
    if (dist(a, b) < 1e-6)
        return true;
    for (int i = 0; i < *n; i++)
        if (fabs(edges[i].a.x - a.x) < 1e-6 && dist(edges[i].a, a) < 1e-6 && dist(edges[i].b, b) < 1e-6)
            return true;
    if (*n >= 8192)
        return false;
    edges[(*n)++] = (OutlineEdge){a, b, false};
    return true;
}
static Json *trace_borders(OutlineEdge *e, int n) {
    V *points = resize(NULL, (size_t)(n + 1) * sizeof(V));
    Json *out = node(ARRAY);
    for (int i = 0; i < n; i++) {
        if (e[i].used)
            continue;
        int m = 0, k = i;
        for (;;) {
            if (k < 0 || m >= n) {
                free(points);
                drop(out);
                return NULL;
            }
            V a = e[k].a, b = e[k].b;
            points[m++] = a;
            e[k].used = true;
            if (dist(b, e[i].a) < 1e-5)
                break;
            int best = -1;
            double angle = -10;
            for (int j = 0; j < n; j++)
                if (!e[j].used && fabs(e[j].a.x - b.x) < 1e-5 && dist(e[j].a, b) < 1e-5) {
                    V x = sub(b, a), y = sub(e[j].b, b);
                    double turn = atan2(cross(x, y), dot(x, y));
                    if (turn > angle) {
                        angle = turn;
                        best = j;
                    }
                }
            k = best;
        }
        if (m < 3 || fabs(ring_area(points, m)) < .00001)
            continue;
        Json *ring = node(ARRAY);
        for (int j = 0; j < m; j++) {
            V a = points[(j + m - 1) % m], b = points[j], c = points[(j + 1) % m];
            if (dist(b, closest(b, a, c)) > 1e-6)
                push(ring, point(b));
        }
        if (count(ring) >= 3)
            push(out, ring);
        else
            drop(ring);
    }
    free(points);
    return out;
}
Json *shape_boolean(Json *left, Json *right, int operation) {
    Json *sets[] = {left, right};
    int total = 0, loops = 0;
    for (int k = 0; k < 2; k++)
        EACH (sets[k], i) {
            int n = count(at(sets[k], i));
            if (n >= 3) {
                if (n > 4096 - total)
                    return NULL;
                total += n;
                loops++;
            }
        }
    if (!total)
        return node(ARRAY);
    Areas a = {calloc((size_t)loops, sizeof(AreaRing)), 0, operation};
    if (!a.rings)
        return NULL;
    V *q = resize(NULL, sizeof(V) * (size_t)total);
    int idx = 0;
    for (int k = 0; k < 2; k++)
        EACH (sets[k], i) {
            Json *ring = at(sets[k], i);
            int n = count(ring);
            if (n < 3)
                continue;
            AreaRing *r = a.rings + a.n++;
            r->n = n;
            r->q = q + idx;
            r->second = k != 0;
            EACH (ring, j) {
                q[idx] = xy(at(ring, j));
                include(&r->box, q[idx++]);
            }
        }
    int count0 = 0;
    OutlineEdge *edges = resize(NULL, sizeof(OutlineEdge) * 8192);
    double *cuts = resize(NULL, sizeof(double) * (size_t)(2 * total + 2));
    Json *result = NULL;
    size_t work = 0;
    for (int i = 0; i < a.n; i++) {
        AreaRing r = a.rings[i];
        for (int j = 0; j < r.n; j++) {
            V start = r.q[j], end = r.q[(j + 1) % r.n], axis = unit(sub(end, start));
            double length0 = dist(start, end);
            if (length0 < 1e-6)
                continue;
            cuts[0] = 0;
            cuts[1] = length0;
            int n = 2;
            for (int k = 0; k < a.n; k++) {
                AreaRing s = a.rings[k];
                if (k == i || s.box.lo.x > fmax(start.x, end.x) + 1e-6 ||
                    s.box.hi.x < fmin(start.x, end.x) - 1e-6 || s.box.lo.y > fmax(start.y, end.y) + 1e-6 ||
                    s.box.hi.y < fmin(start.y, end.y) - 1e-6)
                    continue;
                for (int t = 0; t < s.n; t++) {
                    V p = sub(s.q[t], start), d = sub(s.q[(t + 1) % s.n], s.q[t]);
                    double det = cross(axis, d);
                    if (fabs(det) < 1e-9) {
                        if (fabs(cross(axis, p)) > 1e-7)
                            continue;
                        cuts[n++] = clamp(dot(p, axis), 0, length0);
                        cuts[n++] = clamp(dot(add(p, d), axis), 0, length0);
                    } else {
                        double x = cross(p, d) / det, y = cross(p, axis) / det;
                        if (y >= -1e-8 && y <= 1 + 1e-8 && x > 0 && x < length0)
                            cuts[n++] = x;
                    }
                }
            }
            qsort(cuts, (size_t)n, sizeof(double), by_cut);
            for (int k = 1; k < n; k++) {
                double x = cuts[k - 1], y = cuts[k];
                if (y - x < 1e-6)
                    continue;
                work += (size_t)total;
                if (work > 64000000u)
                    goto done;
                V mid = add(start, mul(axis, (x + y) / 2)),
                  offset = mul(perp(axis), fmin(.0001, (y - x) * .01));
                bool before = area_test(&a, add(mid, offset)), after = area_test(&a, sub(mid, offset));
                if (before == after)
                    continue;
                V from = add(start, mul(axis, x)), to = add(start, mul(axis, y));
                if (!push_edge(edges, &count0, before ? from : to, before ? to : from))
                    goto done;
            }
        }
    }
    result = trace_borders(edges, count0);
done:
    free(edges);
    free(cuts);
    free(q);
    free(a.rings);
    return result;
}
double polygon_signed_area(Json *ring) {
    double area = 0;
    EACH (ring, i)
        area += cross(xy(at(ring, i)), xy(at(ring, (i + 1) % count(ring))));
    return area * .5;
}
