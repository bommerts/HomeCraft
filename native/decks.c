#include "desktop.h"

#define DECK_EDGES 1024
#define DECK_PARTS 32768
#define DECK_STYLES                                                                                            \
    "balusters=Wood balusters|metal=Metal balusters|cable=Cable|glass=Glass|horizontal=Horizontal boards"
#define DECK_LUMBER "2x6|2x8|2x10|2x12"

typedef struct {
    V *p;
    Json **wall;
    bool *fixed;
    int n;
} Border;
static Border new_border(int n) {
    Border b = {0};
    if (n < 3 || n > DECK_EDGES * 2)
        return b;
    b.n = n;
    b.p = resize(NULL, sizeof(V) * (size_t)n);
    b.wall = resize(NULL, sizeof(Json *) * (size_t)n);
    b.fixed = resize(NULL, sizeof(bool) * (size_t)n);
    for (int i = 0; i < n; i++) {
        b.wall[i] = NULL;
        b.fixed[i] = false;
    }
    return b;
}
static void free_border(Border *b) {
    free(b->p);
    free(b->wall);
    free(b->fixed);
    *b = (Border){0};
}
void free_deck(Deck *d) {
    free(d->outline);
    free(d->parts);
    free(d->rails.runs);
    *d = (Deck){0};
}
static bool supporting(Json *w) {
    return w && !is(w, "kind", "deck-railing") && !is(w, "kind", "railing") && !is(w, "kind", "divider") &&
           !is(w, "kind", "slab-footing");
}
bool is_platform(Json *p, Json *tag) {
    if (!tag)
        return false;
    const char *fn = room_function(app.lib, p, tag);
    return SAME(fn, "deck") || (is(tag, "levelId", id(site_floor(p))) && SAME(fn, "porch"));
}
double platform_height(Json *p, Json *tag) {
    return number(get(tag, "deck"), "height", SAME(room_function(app.lib, p, tag), "deck") ? -7.5 : -1);
}
static const char *default_surface(const char *kind) {
    return SAME(kind, "patio")   ? "concrete-broom"
           : SAME(kind, "porch") ? "decking-composite-gray"
                                 : "decking-composite-brown";
}
const char *deck_base_material(Json *o) {
    return default_surface(text(o, "kind"));
}
static bool masonry(const char *mat) {
    const char *names[] = {"pavers", "flagstone", "stone", "tile", "brick", "slate"};
    for (int i = 0; i < COUNT(names); i++)
        if (!strncmp(mat, names[i], strlen(names[i])))
            return true;
    return strstr(mat, "concrete") != NULL;
}
static double joist_depth(const char *name) {
    return SAME(name, "2x6") ? 5.5 : SAME(name, "2x10") ? 9.25 : SAME(name, "2x12") ? 11.25 : 7.25;
}
static double house_offset(Json *walls, const char *level, V a, V b, Json **host0) {
    V u = unit(sub(b, a));
    double len = dist(a, b), best = fmin(12, len * .25), result = 0;
    *host0 = NULL;
    EACH (walls, j) {
        Json *w = at(walls, j);
        if (!is(w, "levelId", level) || !supporting(w) || fabs(cross(u, unit(vec(w)))) > .02)
            continue;
        double d = cross(u, sub(pt(w, "a"), a));
        if (fabs(d) > .5 && (d > 0 || fabs(d + num(w, "thickness") * .5) > 1.5))
            continue;
        double s = dot(sub(pt(w, "a"), a), u), t = dot(sub(pt(w, "b"), a), u);
        double overlap = fmin(len, fmax(s, t)) - fmax(0, fmin(s, t));
        if (overlap > best) {
            best = overlap;
            result = d;
            *host0 = w;
        }
    }
    return result;
}
static V intersection(V a, V dir, V b, V axis) {
    double det = cross(dir, axis);
    if (fabs(det) < 1e-7)
        return b;
    V p = add(a, mul(dir, cross(sub(b, a), axis) / det));
    return dist(p, b) > fmax(144, 10 * dist(a, b)) ? b : p;
}
/* Keep edge ownership as the offset changes across a tee. Parallel edges
   with unlike offsets need a short return at their junction. */
static Border move_border(Border b, const double *offsets, bool jogs) {
    int n = b.n;
    Border out = new_border(jogs ? 2 * n : n);
    if (!out.n)
        return out;
    int m = 0;
    for (int i = 0; i < n; i++) {
        int prev = (i + n - 1) % n;
        V u = unit(sub(b.p[i], b.p[prev])), axis = unit(sub(b.p[(i + 1) % n], b.p[i]));
        V a = add(b.p[i], mul(perp(u), offsets[prev])), v0 = add(b.p[i], mul(perp(axis), offsets[i]));
        if (jogs && fabs(cross(u, axis)) < .00001 && dist(a, v0) > .01)
            out.p[m++] = a;
        out.p[m] = intersection(a, u, v0, axis);
        out.fixed[m] = b.fixed[i];
        out.wall[m] = b.wall[i];
        m++;
    }
    out.n = m;
    return out;
}
static Border inset(Border b, double open, double house) {
    if (!b.n)
        return (Border){0};
    double *offsets = resize(NULL, (size_t)b.n * sizeof(double));
    for (int i = 0; i < b.n; i++)
        offsets[i] = b.fixed[i] ? house : open;
    Border result = move_border(b, offsets, false);
    free(offsets);
    return result;
}
static Border platform_border(const Faces *faces, int index) {
    Room r = faces->room[index];
    if (r.n > DECK_EDGES || !r.edges)
        return (Border){0};
    Border b = new_border(r.n);
    double *offsets = resize(NULL, (size_t)b.n * sizeof(double));
    for (int j = 0; j < b.n; j++) {
        int k = r.edges[j];
        Stretch s = faces->edge[k / 2];
        Json *w = s.wall;
        b.p[j] = k & 1 ? s.b : s.a;
        b.wall[j] = w;
        b.fixed[j] = supporting(w);
        offsets[j] = is(w, "kind", "divider") ? 0 : (b.fixed[j] ? .5 : -.5) * num(w, "thickness");
    }
    Border out = move_border(b, offsets, true);
    free(offsets);
    free_border(&b);
    return out;
}
static Border legacy_border(Json *p, Json *o) {
    Json *pts = get(o, "pts"), *walls = get(p, "walls");
    if (count(pts) > DECK_EDGES)
        return (Border){0};
    Border b = new_border(count(pts));
    for (int i = 0; i < b.n; i++) {
        V a = xy(at(pts, i)), x = xy(at(pts, (i + 1) % b.n));
        b.p[i] = a;
        house_offset(walls, text(o, "levelId"), a, x, b.wall + i);
        b.fixed[i] = b.wall[i] != NULL;
    }
    return b;
}

static void repair_deck(Json *o) {
    Json *pts = get(o, "pts"), *steps = get(o, "steps");
    if (!pts || count(pts) > DECK_EDGES)
        return;
    int edge = -1, n = 0;
    V *q = resize(NULL, (size_t)count(pts) * sizeof(V));
    EACH (pts, i) {
        V x = xy(at(pts, i));
        if (n > 0 && dist(q[n - 1], x) <= .25)
            continue;
        if (steps && num(steps, "edge") == i)
            edge = n;
        q[n++] = x;
    }
    while (n > 1 && dist(q[0], q[n - 1]) <= .25)
        n--;
    bool reverse = ring_area(q, n) < 0;
    if (n != count(pts) || reverse) {
        pts = put(o, "pts", node(ARRAY));
        for (int j = 0; j < n; j++)
            setxy(push(pts, node(OBJECT)), q[reverse ? n - 1 - j : j]);
    }
    if (steps && steps->kind == OBJECT) {
        if (edge < 0 || edge >= n || n < 3)
            unset(o, "steps");
        else {
            setnum(steps, "edge", reverse ? (2 * n - 2 - edge) % n : edge);
            double position = clamp(number(steps, "at", .5), 0, 1);
            setnum(steps, "at", reverse ? 1 - position : position);
        }
    }
    free(q);
}
static bool deck_boundary(const Faces *faces, Room *r) {
    for (int j = 0; j < r->n; j++)
        if (is(faces->edge[r->edges[j] / 2].wall, "kind", "deck-railing"))
            return true;
    return false;
}
// Earlier Windows plans painted every platform through the decking slot.
// Keep the visible paint when moving it to the plan's floor or patio slot.
static void upgrade_paint(Json *p, Json *o, const char *slot) {
    const char *paint = surface_override(p, o, "decking");
    if (*paint && assign_surface(p, o, slot, paint))
        assign_surface(p, o, "decking", NULL);
}
void normalize_decks(Json *p, bool loading) {
    Json *decks = get(p, "decks"), *tags = get(p, "roomTags"), *levels = get(p, "levels"),
         *walls = get(p, "walls");
    for (int i = count(decks) - 1; i >= 0; i--) {
        Json *o = at(decks, i);
        if (!find_id(levels, text(o, "levelId"))) {
            if (!loading) {
                erase(p, o);
                continue;
            }
            setstr(o, "levelId", id(site_floor(p)));
        }
        if (!is(o, "kind", "patio") && !is(o, "kind", "porch") && !is(o, "kind", "deck"))
            setstr(o, "kind", "deck");
        if (loading && is(o, "kind", "patio"))
            upgrade_paint(p, o, "surface");
        repair_deck(o);
        if (count(get(o, "pts")) < 3)
            erase(p, o);
    }
    if (loading)
        for (int i = count(tags) - 1; i >= 0; i--) {
            Json *t = at(tags, i);
            if (is_platform(p, t))
                upgrade_paint(p, t, "floor");
            if (!is(t, "type", "deck") || *text(t, "name"))
                continue;
            for (int j = 0; j < i; j++) {
                Json *other = at(tags, j);
                V a = pt(t, "at"), b = pt(other, "at");
                if (is(other, "levelId", text(t, "levelId")) && round(a.x * 100) == round(b.x * 100) &&
                    round(a.y * 100) == round(b.y * 100)) {
                    erase(p, t);
                    break;
                }
            }
        }
    EACH (levels, k) {
        Json *l = at(levels, k);
        bool rail = false;
        EACH (walls, i)
            if (is(at(walls, i), "kind", "deck-railing") && is(at(walls, i), "levelId", id(l))) {
                rail = true;
                break;
            }
        if (!rail)
            continue;
        Faces f = detect(p, id(l));
        for (int j = 0; j < f.n; j++) {
            Room *r = f.room + j;
            Json *t = r->tag;
            if ((*text(t, "type") && !is(t, "type", "unspecified")) || !deck_boundary(&f, r))
                continue;
            if (!t) {
                if (r->area < 144 || room_at(&f, r->label) != j)
                    continue;
                bool duplicate = false;
                EACH (tags, i)
                    if (is(at(tags, i), "levelId", id(l)) && dist(pt(at(tags, i), "at"), r->label) < .5) {
                        duplicate = true;
                        break;
                    }
                if (duplicate)
                    continue;
                t = create(p, "roomTags", id(l));
                setpt(t, "at", r->label);
            }
            setstr(t, "type", "deck");
        }
        free_faces(&f);
    }
}
static void add_part(Deck *d, DeckKind type, const V q[4], double top, double depth, double len, double slope) {
    if (d->used >= DECK_PARTS) {
        d->limited = true;
        return;
    }
    if (d->cap == d->used) {
        d->cap = d->cap ? 2 * d->cap : 32;
        d->parts = resize(d->parts, (size_t)d->cap * sizeof(*d->parts));
    }
    DeckPart *part = d->parts + d->used++;
    memcpy(part->q, q, 4 * sizeof(V));
    part->z = top;
    part->depth = depth;
    part->length = len;
    part->type = type;
    part->slope = slope;
    d->counts[type]++;
    d->lengths[type] += len;
}
static void plank(Deck *d, DeckKind type, V a, V b, double width, double top, double depth, double slope) {
    if (dist(a, b) < .01 || width <= 0)
        return;
    V off = mul(perp(unit(sub(b, a))), width * .5);
    V q[] = {sub(a, off), sub(b, off), add(b, off), add(a, off)};
    add_part(d, type, q, top, depth, dist(a, b), slope);
}
static void pier(Deck *d, DeckKind kind, V p, V u, double size, double bottom, double top) {
    if (top - bottom <= .01)
        return;
    V q[4];
    footprint(p, atan2(u.y, u.x), size, size, q);
    add_part(d, kind, q, top, top - bottom, top - bottom, 0);
}
static V local_at(V u, V axis, double s, double t) {
    return add(mul(u, s), mul(axis, t));
}
static Range1 extent(Border b, V u) {
    Range1 r = {INFINITY, -INFINITY};
    for (int i = 0; i < b.n; i++) {
        double x = dot(b.p[i], u);
        r.lo = fmin(r.lo, x);
        r.hi = fmax(r.hi, x);
    }
    return r;
}
static int scalar_compare(const void *a, const void *b) {
    double x = *(const double *)a, y = *(const double *)b;
    return (x > y) - (x < y);
}
/* Lines through a concave outline can cross several bays. Half-open
   endpoints keep a vertex on the scan line from being counted twice. */
int line_intervals(const V *q, int n, V u, V axis, double t, Range1 *out, int capacity) {
    if (n < 3 || n > 8192 || capacity < 1)
        return 0;
    double small[64], *hits = n <= COUNT(small) ? small : resize(NULL, sizeof(double) * (size_t)n);
    int m = 0;
    for (int i = 0; i < n; i++) {
        V a = q[i], b = q[(i + 1) % n];
        double start = dot(a, axis), end = dot(b, axis);
        if ((start > t) == (end > t))
            continue;
        hits[m++] = dot(a, u) + (t - start) / (end - start) * dot(sub(b, a), u);
    }
    qsort(hits, (size_t)m, sizeof(double), scalar_compare);
    int used = 0;
    for (int i = 1; i < m && used < capacity; i += 2)
        if (hits[i] - hits[i - 1] > .001)
            out[used++] = (Range1){hits[i - 1], hits[i]};
    if (hits != small)
        free(hits);
    return used;
}
static V board_direction(Border b, Json *cfg) {
    if (get(cfg, "boardAngle") && get(cfg, "boardAngle")->kind == NUMBER)
        return rotate(v(1, 0), num(cfg, "boardAngle") * PI / 180);
    bool attached = false;
    double best = 0;
    V u = v(1, 0);
    for (int i = 0; i < b.n; i++) {
        if (attached && !b.fixed[i])
            continue;
        V diff = sub(b.p[(i + 1) % b.n], b.p[i]);
        double len = length(diff);
        if ((!attached && b.fixed[i]) || len > best + .000001) {
            attached = b.fixed[i];
            best = len;
            u = unit(diff);
        }
    }
    return u.x < -1e-8 || (fabs(u.x) < 1e-8 && u.y < 0) ? mul(u, -1) : u;
}

static void field_board(Deck *d, Range1 lo, Range1 hi, double ya, double yb, Range1 spans, double spacing,
                        double limit, int row) {
    V u = d->u, axis = d->v;
    double left = fmin(lo.lo, hi.lo), right = fmax(lo.hi, hi.hi);
    d->plank_length += (lo.hi - lo.lo + hi.hi - hi.lo) * .5;
    V a = local_at(u, axis, lo.lo, ya), b = local_at(u, axis, hi.lo, yb);
    if (limit >= 24 && right - left > limit + 1e-6) {
        double x = left, reach = limit * (1. - (row % 3) / 3.);
        while (right - x > reach + .000001 && !d->limited) {
            double cut = x + reach;
            double joist = spans.lo + floor((cut - spans.lo + .000001) / spacing) * spacing;
            if (joist > spans.lo && joist < spans.hi - 3 && joist > x + 12)
                cut = joist;
            if (cut <= fmax(lo.lo, hi.lo) + 1 || cut >= fmin(lo.hi, hi.hi) - 1 || cut >= right - 12 ||
                cut <= x + .1)
                break;
            V q[4] = {a, local_at(u, axis, cut - .0625, ya), local_at(u, axis, cut - .0625, yb), b};
            add_part(d, DK_PLANK, q, d->top, 1, dist(q[0], q[1]), 0);
            plank(d, DK_JOINT, local_at(u, axis, cut, ya), local_at(u, axis, cut, yb), .125, d->top, 0, 0);
            a = local_at(u, axis, cut + .0625, ya);
            b = local_at(u, axis, cut + .0625, yb);
            x = cut;
            reach = limit;
        }
    }
    V q[4] = {a, local_at(u, axis, lo.hi, ya), local_at(u, axis, hi.hi, yb), b};
    add_part(d, DK_PLANK, q, d->top, 1, dist(q[0], q[1]), 0);
}
static void lay_boards(Deck *d, Border b, Range1 spans, double spacing) {
    Json *cfg = d->cfg;
    int borders = (int)clamp(round(num(cfg, "borderPlanks")), 0, 4);
    bool no_house = option(cfg, "noBorderAgainstWalls", true);
    double width = clamp(number(cfg, "boardWidth", 5.5), 1, 120),
           pitch = width + clamp(number(cfg, "boardGap", .25), 0, 6);
    for (int k = 0; k < borders; k++) {
        Border outer = inset(b, k * pitch, no_house ? 0 : k * pitch),
               inner = inset(b, k * pitch + width, no_house ? 0 : k * pitch + width);
        for (int i = 0; i < b.n; i++) {
            if (no_house && b.fixed[i])
                continue;
            int j = (i + 1) % b.n;
            V q[] = {outer.p[i], outer.p[j], inner.p[j], inner.p[i]}, u = unit(sub(b.p[j], b.p[i]));
            if (dot(sub(q[1], q[0]), u) < .25 || dot(sub(q[2], q[3]), u) < .25)
                continue;
            double len = (dist(q[0], q[1]) + dist(q[2], q[3])) * .5;
            add_part(d, DK_BORDER, q, d->top, 1, len, 0);
            d->plank_length += len;
        }
        free_border(&outer);
        free_border(&inner);
    }
    Border field0 = inset(b, borders * pitch, no_house ? 0 : borders * pitch);
    bool valid = ring_area(field0.p, field0.n) > 1;
    for (int i = 0; i < b.n && borders; i++) {
        int j = (i + 1) % b.n;
        if (dot(sub(field0.p[j], field0.p[i]), unit(sub(b.p[j], b.p[i]))) < .25)
            valid = false;
    }
    if (!valid) {
        free_border(&field0);
        return;
    }
    Range1 rows = extent(field0, d->v);
    int cap = b.n / 2 + 1;
    Range1 *a = resize(NULL, 3 * (size_t)cap * sizeof(Range1)), *c = a + cap, *m = c + cap;
    int row = 0;
    double maxlen = num(cfg, "maxPlankLength");
    if (maxlen > 0)
        maxlen = fmax(24, maxlen);
    for (double t = rows.lo; t < rows.hi - .000001 && !d->limited; t += pitch, row++) {
        if (row >= DECK_PARTS || t + pitch <= t) {
            d->limited = true;
            break;
        }
        double end = fmin(t + width, rows.hi);
        if (end - t < 1)
            break;
        int na = line_intervals(field0.p, b.n, d->u, d->v, t + .01, a, cap);
        int nc = line_intervals(field0.p, b.n, d->u, d->v, end - .01, c, cap);
        int nm = line_intervals(field0.p, b.n, d->u, d->v, (end + t) * .5, m, cap);
        for (int j = 0; j < nm && !d->limited; j++) {
            bool match = na == nm && nc == nm;
            field_board(d, match ? a[j] : m[j], match ? c[j] : m[j], t, end, spans, spacing, maxlen, row);
        }
    }
    free(a);
    free_border(&field0);
}
static void beam_supports(Deck *d, V a, V b) {
    double bottom = d->beam_top - d->beam_depth;
    bool footings = option(d->cfg, "footings", true),
         posts = option(d->cfg, "posts", true) && bottom > d->grade + 3;
    if (!footings && !posts)
        return;
    double spacing = fmax(24, number(d->cfg, "postSpacing", 72));
    double len = dist(a, b), offset = fmin(len * .5, d->post_width * .5 + 3);
    double span = len - 2 * offset;
    int n = (int)clamp(ceil(span / spacing - 1e-9), 0, 4096);
    for (int j = 0; j <= n && !d->limited; j++) {
        V x = add(a, mul(d->u, offset + (n ? span * j / n : 0)));
        bool exists = false;
        for (int k = d->used - 1; k >= 0; k--) {
            DeckPart part = d->parts[k];
            if (part.type == DK_JOIST || part.type == DK_RIM)
                break;
            if (part.type != DK_FOOT && part.type != DK_POST)
                continue;
            V point0 = mul(add(part.q[0], part.q[2]), .5);
            if (dot(sub(x, point0), d->v) > 6)
                break;
            if (dist(x, point0) < 6) {
                exists = true;
                break;
            }
        }
        if (exists)
            continue;
        if (footings)
            pier(d, DK_FOOT, x, d->u, 16, d->grade - 40, d->grade + 2);
        if (posts)
            pier(d, DK_POST, x, d->u, d->post_width, d->grade + 2, bottom);
    }
}
static void platform_frame(Deck *d, Border frame) {
    Range1 bounds0 = extent(frame, d->u), cross0 = extent(frame, d->v);
    Json *cfg = d->cfg;
    int n = frame.n;
    double spacing = fmax(6, number(cfg, "joistSpacing", 16)),
           beam_spacing = fmax(24, number(cfg, "beamSpacing", 96));
    int attached = 0;
    double mean = 0;
    for (int i = 0; i < n; i++) {
        V a = frame.p[i], b = frame.p[(i + 1) % n];
        if (dist(a, b) < 1)
            continue;
        V inward = mul(perp(unit(sub(b, a))), .75);
        plank(d, frame.fixed[i] ? DK_LEDGER : DK_RIM, add(a, inward), add(b, inward), 1.5, d->joist_top,
              d->joist_depth, 0);
        if (frame.fixed[i]) {
            mean += dot(mul(add(a, b), .5), d->v);
            attached++;
        }
    }
    int cap = n / 2 + 1;
    Range1 *spans = resize(NULL, (size_t)cap * sizeof(*spans));
    int row = 0;
    for (double x = bounds0.lo + spacing; x < bounds0.hi - 3 && !d->limited; x += spacing) {
        if (row++ >= DECK_PARTS || x + spacing <= x) {
            d->limited = true;
            break;
        }
        int used = line_intervals(frame.p, n, d->v, d->u, x, spans, cap);
        for (int j = 0; j < used; j++) {
            if (spans[j].hi - spans[j].lo < 4)
                continue;
            V a = local_at(d->u, d->v, x, spans[j].lo + 1.5), b = local_at(d->u, d->v, x, spans[j].hi - 1.5);
            plank(d, DK_JOIST, a, b, 1.5, d->joist_top, d->joist_depth, 0);
        }
    }
    if (option(cfg, "beams", true) && d->beam_top - d->beam_depth > d->grade - 6) {
        double inset0 = fmin(clamp(number(cfg, "beamEdgeOffset", 12), 0, 48), (cross0.hi - cross0.lo) / 4);
        bool high = attached && mean / attached >= (cross0.lo + cross0.hi) * .5;
        double a = attached ? (high ? cross0.hi : cross0.lo) : cross0.lo + inset0,
               b = high ? cross0.lo + inset0 : cross0.hi - inset0;
        int nb = (int)clamp(ceil(fabs(b - a) / beam_spacing - 1e-9), 1, 4096);
        for (int k = attached ? 1 : 0; k <= nb && !d->limited; k++) {
            double t = a + (b - a) * k / nb;
            int used = line_intervals(frame.p, n, d->u, d->v, t, spans, cap);
            for (int j = 0; j < used && !d->limited; j++) {
                if (spans[j].hi - spans[j].lo < 12)
                    continue;
                V x = local_at(d->u, d->v, spans[j].lo + .75, t),
                  y = local_at(d->u, d->v, spans[j].hi - .75, t);
                plank(d, DK_BEAM, x, y, 1.5 * d->plies, d->beam_top, d->beam_depth, 0);
                beam_supports(d, x, y);
            }
        }
    }
    free(spans);
}
static void deck_steps(Deck *d, V a, V b, V out) {
    double h = d->top - d->grade, width = dist(a, b);
    if (width < 18 || h <= 3)
        return;
    int count0 = (int)clamp(ceil(h / 7.75 - 1e-9), 1, 512);
    double rise = h / count0, run0 = 11 * (count0 - 1), gap = clamp(number(d->cfg, "boardGap", .25), 0, 3),
           board = (11 - gap) * .5;
    V u = unit(sub(b, a));
    for (int k = 1; k < count0; k++) {
        double z = d->top - k * rise;
        if (d->slab) {
            V off = mul(out, (k - .5) * 11);
            plank(d, DK_STEP_BLOCK, add(a, off), add(b, off), 11, z, z - d->grade + 4, 0);
        } else
            for (int j = 0; j < 2; j++) {
                double pos = (k - 1) * 11 + j * (board + gap) + (board + j) * .5;
                V off = mul(out, pos);
                plank(d, DK_STEP, add(a, off), add(b, off), board + j, z, 1, 0);
            }
    }
    if (!d->slab && count0 > 1) {
        for (int i = 0; i < (width > 40 ? 3 : 2); i++) {
            V p = add(a, mul(u, i == 0 ? 1.5 : i == 1 ? width - 1.5 : width * .5));
            plank(d, DK_STRINGER, p, add(p, mul(out, run0)), 1.5, d->top - rise - 1, 7.25, -(run0 / 11) * rise);
        }
    }
    V shift = mul(out, run0 + 18);
    plank(d, DK_PAD, add(sub(a, mul(u, 6)), shift), add(add(b, mul(u, 6)), shift), 36, d->grade + .5, 4.5, 0);
}
static void stair_rails_to_grade(Deck *d, Json *owner, V a, V b, V out, double top, double height,
                                 const char *style, bool first, bool last) {
    double rise = top - d->grade;
    if (rise <= 3 * 7.75 || dist(a, b) < 18)
        return;
    int steps = (int)clamp(ceil(rise / 7.75 - 1e-9), 4, 512);
    for (int i = 0; i < 2; i++) {
        V start = i ? b : a;
        RailRun rail = {.a = start,
                        .b = add(start, mul(out, (steps - 1) * 11 + 7.75)),
                        .za = top,
                        .zb = d->grade,
                        .height = height,
                        .step = rise / steps,
                        .owner = owner,
                        .start = i ? last : first,
                        .end = true,
                        .style = style};
        rail_add(&d->rails, rail);
    }
}
static void platform_edges(Deck *d, Border b, Border frame, bool room) {
    Json *cfg = d->cfg, *steps = get(cfg, "steps");
    bool railing = !room && option(cfg, "railing", true);
    Border rails = railing ? inset(b, 2.25, 2.25) : (Border){0};
    for (int i = 0; i < b.n && !d->limited; i++) {
        if (b.fixed[i])
            continue;
        int j = (i + 1) % b.n;
        Json *w = b.wall[i];
        V a = b.p[i], x = b.p[j], u = unit(sub(x, a)), out = mul(perp(u), -1);
        double len = dist(a, x), lo = 0, hi = 0;
        if (len < 1)
            continue;
        if (d->top - d->grade > 3) {
            if (!room && steps && steps->kind == OBJECT && num(steps, "edge") == i) {
                double width = fmin(number(steps, "width", 48), len - 2),
                       mid = clamp(number(steps, "at", .5) * len, width * .5, len - width * .5);
                lo = mid - width * .5;
                hi = mid + width * .5;
            } else if (room && is(w, "kind", "deck-railing") && is(get(w, "deckRail"), "edge", "steps")) {
                double span0 = dot(sub(pt(w, "a"), a), u), span1 = dot(sub(pt(w, "b"), a), u);
                lo = fmax(0, fmin(span0, span1)) + 2.25;
                hi = fmin(len, fmax(span0, span1)) - 2.25;
            }
        }
        bool open = hi - lo >= 18;
        if (open) {
            V from = add(a, mul(u, lo)), to = add(a, mul(u, hi));
            deck_steps(d, from, to, out);
            if (railing) {
                V offset = mul(out, -2.25);
                stair_rails_to_grade(d, d->owner, add(from, offset), add(to, offset), out, d->top,
                                     number(cfg, "railingHeight", 36),
                                     *text(cfg, "railingStyle") ? text(cfg, "railingStyle") : "balusters",
                                     false, false);
            }
        }
        for (int k = 0; k < (open ? 2 : 1); k++) {
            double start = k ? hi : -INFINITY, end = !open || k ? INFINITY : lo;
            if (railing) {
                V first = rails.p[i], last = rails.p[j];
                double left = fmax(0, start - dot(sub(first, a), u)),
                       right = fmin(0, end - dot(sub(last, a), u));
                V from = add(first, mul(u, left)), to = add(last, mul(u, right));
                if (dot(sub(to, from), u) >= 4) {
                    RailRun r = {.a = from,
                                 .b = to,
                                 .za = d->top,
                                 .zb = d->top,
                                 .height = number(cfg, "railingHeight", 36),
                                 .owner = d->owner,
                                 .start = true,
                                 .end = true,
                                 .style = *text(cfg, "railingStyle") ? text(cfg, "railingStyle") : "balusters"};
                    rail_add(&d->rails, r);
                }
            }
            if (option(cfg, "skirt", d->porch) && !d->slab && d->top - d->grade > 4) {
                V first = frame.p[i], last = frame.p[j];
                V from = add(first, mul(u, fmax(0, start - dot(sub(first, a), u)))),
                  to = add(last, mul(u, fmin(0, end - dot(sub(last, a), u))));
                double top = d->joist_top - d->joist_depth - .5;
                if (dot(sub(to, from), u) >= 1 && top > d->grade - 1) {
                    V off = mul(perp(u), -.375);
                    plank(d, DK_SKIRT, add(from, off), add(to, off), .75, top, top - d->grade + 1, 0);
                }
            }
        }
    }
    free_border(&rails);
}
// Elevated decks can cover part of the house. Remove posts and footings
// inside a lower room from both the rendered geometry and the takeoff.
static void clear_lower_rooms(Deck *d, Json *p) {
    Json *levels = get(p, "levels");
    EACH (levels, i) {
        Json *l = at(levels, i);
        if (l == d->level || (!d->counts[DK_FOOT] && !d->counts[DK_POST]))
            break;
        if (!is(l, "kind", "floor"))
            continue;
        Faces below = detect(p, id(l));
        int kept = 0;
        for (int j = 0; j < d->used; j++) {
            DeckPart *part = d->parts + j;
            if ((part->type == DK_FOOT || part->type == DK_POST) &&
                room_at(&below, mul(add(part->q[0], part->q[2]), .5)) >= 0) {
                d->counts[part->type]--;
                d->lengths[part->type] -= part->length;
                continue;
            }
            if (kept != j)
                d->parts[kept] = *part;
            kept++;
        }
        d->used = kept;
        free_faces(&below);
    }
}
static Deck make_deck(Json *p, Json *o, const Faces *faces, int room, bool walking) {
    bool platform = faces && room >= 0 && room < faces->n;
    if (platform)
        o = faces->room[room].tag;
    Deck d = {.owner = o,
              .cfg = platform ? get(o, "deck") : o,
              .level = find_id(get(p, "levels"), text(o, "levelId"))};
    if (!o || !d.level || (platform && !is_platform(p, o)))
        return d;
    Border b = platform ? platform_border(faces, room) : legacy_border(p, o);
    if (b.n < 3 || ring_area(b.p, b.n) < 1) {
        free_border(&b);
        return d;
    }
    d.porch = platform ? !SAME(room_function(app.lib, p, o), "deck") : is(o, "kind", "porch");
    d.patio = !platform && is(o, "kind", "patio");
    d.grade = number(settings(p), "grade", grade_height(p));
    Json *cfg = d.cfg;
    double base = num(d.level, "elevation");
    d.top = base + number(cfg, "height", d.patio ? d.grade - base : d.porch ? -1 : -7.5);
    d.surface_slot = platform ? "floor" : d.patio ? "surface" : "decking";
    d.material = surface_override(p, o, d.surface_slot);
    if (!*d.material && !platform)
        d.material = text(o, "material");
    if (!*d.material)
        d.material = platform ? (d.porch ? "concrete-broom" : "decking-cedar") : deck_base_material(o);
    d.slab = d.patio || (platform && d.porch && masonry(d.material));
    d.thickness = d.patio ? fmax(1, number(o, "thickness", 4)) : d.slab ? fmax(4, d.top - d.grade + 6) : 1;
    V natural = board_direction(b, NULL);
    d.auto_angle = round(atan2(natural.y, natural.x) * 18000 / PI) / 100;
    d.u = get(cfg, "boardAngle") ? board_direction(b, cfg) : natural;
    d.v = perp(d.u);
    d.joist_size = *text(cfg, "joistSize") ? text(cfg, "joistSize") : "2x8";
    d.joist_depth = joist_depth(d.joist_size);
    d.beam_size = *text(cfg, "beamSize") ? text(cfg, "beamSize") : "2x10";
    d.beam_depth = joist_depth(d.beam_size);
    d.plies = (int)clamp(round(number(cfg, "beamPlies", 2)), 1, 4);
    d.post_width = is(cfg, "postSize", "4x4") ? 3.5 : 5.5;
    d.joist_top = d.top - 1;
    d.beam_top = d.joist_top - (is(cfg, "beamPosition", "with") ? 0 : d.joist_depth);
    if (d.beam_top - d.beam_depth < d.grade + 4)
        d.beam_top = d.joist_top;
    if (!d.patio) {
        Border frame = inset(b, clamp(number(cfg, "overhang", 1.5), 0, 12), 0);
        if (!d.slab && !walking) {
            lay_boards(&d, b, extent(frame, d.u), fmax(6, number(cfg, "joistSpacing", 16)));
            platform_frame(&d, frame);
            if (platform)
                clear_lower_rooms(&d, p);
        }
        platform_edges(&d, b, frame, platform);
        free_border(&frame);
    }
    d.n = b.n;
    d.outline = b.p;
    b.p = NULL;
    free_border(&b);
    return d;
}

Deck deck_layout(Json *p, Json *o, const Faces *faces, int room) {
    return make_deck(p, o, faces, room, false);
}
Deck walking_deck(Json *p, Json *o, const Faces *faces, int room) {
    return make_deck(p, o, faces, room, true);
}
double deck_at(Deck *d, V pos) {
    if (!d->n)
        return -INFINITY;
    if (inside(pos, d->outline, d->n))
        return d->top;
    for (int i = 0; i < d->used; i++) {
        DeckPart part = d->parts[i];
        if (part.type != DK_PAD && part.type != DK_STEP && part.type != DK_STEP_BLOCK)
            continue;
        if (inside(pos, part.q, 4))
            return part.z;
        for (int j = 0; j < 4; j++)
            if (dist(pos, closest(pos, part.q[j], part.q[(j + 1) % 4])) <= .26)
                return part.z;
    }
    return -INFINITY;
}
double deck_surface(Json *p, Json *level, V pos, double last) {
    Json *decks = get(p, "decks"), *tags = get(p, "roomTags");
    bool platform = false;
    double best = -INFINITY;
    EACH (tags, i) {
        Json *tag = at(tags, i);
        if (is(tag, "levelId", id(level)) && is_platform(p, tag)) {
            platform = true;
            break;
        }
    }
    Faces own = {0};
    const Faces *f = &own;
    if (platform) {
        if (plan() == p && floor_data() == level && app.faces.n)
            f = &app.faces;
        else
            own = detect(p, id(level));
    }
    for (int j = -count(decks); j < f->n; j++) {
        Json *o = j < 0 ? at(decks, -j - 1) : f->room[j].tag;
        if (!is(o, "levelId", id(level)) || (j >= 0 && !is_platform(p, o)))
            continue;
        Deck d = make_deck(p, o, f, j, true);
        double z = deck_at(&d, pos);
        if (fabs(z - last) < fabs(best - last))
            best = z;
        free_deck(&d);
    }
    free_faces(&own);
    return best;
}
static int choose_steps(Json *walls, const char *level, Border b, double width) {
    V center = {0};
    int houses = 0;
    for (int i = 0; i < b.n; i++)
        if (b.fixed[i]) {
            center = add(center, mul(add(b.p[i], b.p[(i + 1) % b.n]), .5));
            houses++;
        }
    if (houses)
        center = mul(center, 1. / houses);
    else {
        Bounds box = {0};
        EACH (walls, i) {
            Json *w = at(walls, i);
            if (!supporting(w) || !is(w, "levelId", level))
                continue;
            include(&box, pt(w, "a"));
            include(&box, pt(w, "b"));
        }
        if (box.valid) {
            center = mul(add(box.lo, box.hi), .5);
            houses++;
        }
    }
    int best = -1;
    double score = -INFINITY;
    for (int i = 0; i < b.n; i++) {
        if (b.fixed[i])
            continue;
        V a = b.p[i], end = b.p[(i + 1) % b.n], mid = mul(add(a, end), .5);
        double len = dist(a, end);
        if (len < width + 19)
            continue;
        V out = mul(perp(unit(sub(end, a))), -1);
        double next = len + (houses ? 1000 * dot(unit(sub(mid, center)), out) : 0);
        if (next > score) {
            score = next;
            best = i;
        }
    }
    return best;
}
static bool deck_segment(Json *p, Json *level, V a, V b, const char *mode, Json *opts) {
    if (dist(a, b) < 1)
        return false;
    Json *attributes = node(OBJECT), *cfg = ensure(attributes, "deckRail", OBJECT);
    if (*mode && !SAME(mode, "railing"))
        setstr(cfg, "edge", mode);
    if (*text(opts, "style"))
        setstr(cfg, "style", text(opts, "style"));
    if (get(opts, "postToBeam"))
        setbool(cfg, "postToBeam", flag(opts, "postToBeam"));
    setnum(attributes, "height", number(opts, "railHeight", 36));
    bool added = wall_with(p, id(level), a, b, 3.5, "deck-railing", attributes) != NULL;
    drop(attributes);
    return added;
}
/* An edge against the house can extend past one or both ends of it. Close
   those portions only. A tee leaves the wall and its openings intact. */
static bool exposed_parts(Json *p, Json *level, V a, V b, const char *mode, Json *opts) {
    Json *walls = get(p, "walls");
    int n = count(walls), m = 0;
    double len = dist(a, b);
    V u = unit(sub(b, a));
    Range1 *cuts = resize(NULL, (size_t)(n + 1) * sizeof(Range1));
    for (int j = 0; j < n; j++) {
        Json *w = at(walls, j);
        if (!is(w, "levelId", id(level)) || fabs(cross(unit(vec(w)), u)) > .02)
            continue;
        V x = sub(pt(w, "a"), a), y = sub(pt(w, "b"), a);
        if (fabs(cross(x, u)) > .05 || fabs(cross(y, u)) > .05)
            continue;
        double start = dot(x, u), end = dot(y, u);
        Range1 cut = {fmax(0, fmin(start, end)), fmin(len, fmax(start, end))};
        if (cut.hi > cut.lo)
            cuts[m++] = cut;
    }
    for (int j = 1; j < m; j++) {
        Range1 span = cuts[j];
        int k = j;
        while (k > 0 && cuts[k - 1].lo > span.lo) {
            cuts[k] = cuts[k - 1];
            k--;
        }
        cuts[k] = span;
    }
    double cur = 0;
    bool ok = true;
    for (int i = 0; i <= m && ok; i++) {
        double end = i < m ? cuts[i].lo : len;
        if (end - cur >= 1)
            ok = deck_segment(p, level, add(a, mul(u, cur)), add(a, mul(u, end)), mode, opts);
        if (i < m)
            cur = fmax(cur, cuts[i].hi);
    }
    free(cuts);
    return ok;
}
Json *add_deck_room(Json *p, Json *level, const char *kind, Json *pts, Json *opts) {
    int n = count(pts);
    if (n < 3 || n > DECK_EDGES || !level || !normalize_outline(pts) || polygon_signed_area(pts) < 576)
        return NULL;
    n = count(pts);
    Border raw = new_border(n);
    Json *walls = get(p, "walls");
    double *offset = resize(NULL, (size_t)n * sizeof(*offset));
    for (int i = 0; i < n; i++) {
        V a = xy(at(pts, i)), b = xy(at(pts, (i + 1) % n));
        raw.p[i] = a;
        offset[i] = house_offset(walls, id(level), a, b, raw.wall + i);
        raw.fixed[i] = raw.wall[i] != NULL;
    }
    Border b = move_border(raw, offset, true);
    free(offset);
    free_border(&raw);
    bool porch = SAME(kind, "porch");
    double above = num(level, "elevation") + number(opts, "height", porch ? -1 : -7.5) -
                   number(settings(p), "grade", grade_height(p));
    const char *mode = is(opts, "edges", "open")                             ? "open"
                       : is(opts, "edges", "railing")                        ? "railing"
                       : (porch || is(opts, "edges", "auto")) && above <= 30 ? "open"
                                                                             : "railing";
    Json *prior_steps = get(opts, "priorSteps");
    double width = clamp(number(prior_steps, "width", porch ? 60 : 48), 18, 1200);
    int stair = above > 4 && option(opts, "steps", true) ? choose_steps(walls, id(level), b, width) : -1;
    if (prior_steps && above > 4 && b.n == n) {
        int prev = (int)clamp(num(prior_steps, "edge"), 0, n - 1);
        if (!b.fixed[prev] && dist(b.p[prev], b.p[(prev + 1) % n]) >= width + 4.5)
            stair = prev;
    }
    bool ok = true;
    for (int i = 0; i < b.n && ok; i++) {
        V a = b.p[i], end = b.p[(i + 1) % b.n];
        if (i == stair) {
            double margin = (width + 4.5) * .5, len = dist(a, end);
            V axis = unit(sub(end, a));
            V mid = add(a, mul(axis, clamp(number(prior_steps, "at", .5) * len, margin, len - margin))),
              off = mul(axis, margin);
            V first = sub(mid, off), last = add(mid, off);
            ok = exposed_parts(p, level, a, first, mode, opts) &&
                 exposed_parts(p, level, first, last, "steps", opts) &&
                 exposed_parts(p, level, last, end, mode, opts);
        } else
            ok = exposed_parts(p, level, a, end, mode, opts);
    }
    Faces f = detect(p, id(level));
    int target = -1;
    for (int j = 0; j < f.n && ok; j++) {
        Room *r = f.room + j;
        if (!inside(r->label, b.p, b.n) || !deck_boundary(&f, r) || r->area < 144)
            continue;
        if (target < 0 || f.room[target].area < r->area)
            target = j;
    }
    Json *tag = NULL;
    if (target >= 0) {
        Room *r = f.room + target;
        if (!r->tag || !get(r->tag, "type") || is(r->tag, "type", "unspecified") || is_platform(p, r->tag)) {
            tag = r->tag ? r->tag : create(p, "roomTags", id(level));
            setpt(tag, "at", r->label);
            setstr(tag, "type", kind);
            if (get(opts, "settings"))
                put(tag, "deck", copy(get(opts, "settings")));
            if (get(opts, "height"))
                setnum(ensure(tag, "deck", OBJECT), "height", num(opts, "height"));
            if (*text(opts, "material")) {
                char key[512];
                snprintf(key, sizeof key, "%s:floor", id(tag));
                setstr(ensure(p, "materials", OBJECT), key, text(opts, "material"));
            }
        }
    }
    free_faces(&f);
    free_border(&b);
    return tag;
}

typedef struct {
    bool porch, overhead, guard, gate, steps;
    int inward;
    double top, spacing;
    const char *style;
} Bay;
static Bay bay_context(Json *p, const Faces *f, Stretch e, double base) {
    Json *cfg = get(e.wall, "deckRail");
    Bay b = {.top = -INFINITY,
             .steps = is(cfg, "edge", "steps"),
             .gate = is(cfg, "edge", "gate"),
             .style = *text(cfg, "style") ? text(cfg, "style") : "balusters"};
    b.guard = !b.steps && !b.gate && !is(cfg, "edge", "open");
    for (int j = 0; j < 2; j++) {
        int k = j ? e.right : e.left;
        if (k < 0 || k >= f->n)
            continue;
        Json *tag = f->room[k].tag;
        if (SAME(room_kind(app.lib, p, tag), "porch"))
            b.porch = true;
        if (is_platform(p, tag) && base + platform_height(p, tag) > b.top) {
            b.inward = j ? -1 : 1;
            b.top = base + platform_height(p, tag);
        }
    }
    if (!isfinite(b.top))
        b.top = base;
    b.overhead = option(cfg, "postToBeam", b.porch);
    b.spacing = number(cfg, "postSpacing", 0);
    if (b.spacing < 24)
        b.spacing = b.overhead ? 96 : 72;
    return b;
}
static bool owns_corner(Json *p, const Faces *f, int index, V pos, bool overhead, double base) {
    for (int i = 0; i < f->edges; i++) {
        Stretch e = f->edge[i];
        if (i == index || !is(e.wall, "kind", "deck-railing") || (dist(pos, e.a) > .1 && dist(pos, e.b) > .1))
            continue;
        Bay b = bay_context(p, f, e, base);
        if (!b.guard && !b.gate && !b.overhead &&
            !(b.steps && b.inward && b.top - number(settings(p), "grade", grade_height(p)) > 3 * 7.75))
            continue;
        if (b.overhead != overhead) {
            if (b.overhead)
                return false;
        } else if (i < index)
            return false;
    }
    return true;
}
// At a house, the rail starts at the wall face. A terminal post sits
// just inside the rail. Shared posts stay centered on their junction.
static V railing_end(const Faces *f, Stretch e, bool last, double size) {
    V q = last ? e.b : e.a, axis = unit(sub(last ? e.a : e.b, q));
    double trim = 0;
    bool attached = false, house = false;
    for (int i = 0; i < f->edges; i++) {
        Stretch other = f->edge[i];
        if (other.wall == e.wall || (dist(other.a, q) > .51 && dist(other.b, q) > .51))
            continue;
        attached = true;
        if (!supporting(other.wall))
            continue;
        double det = fabs(cross(unit(vec(other.wall)), axis));
        if (det < .01)
            continue;
        house = true;
        trim = fmax(trim, num(other.wall, "thickness") * .5 / det);
    }
    if (house || !attached)
        trim += size * .5;
    return add(q, mul(axis, fmin(trim, dist(e.a, e.b) * .4)));
}
static void stair_guard(Deck *d, Json *w, Bay bay, V a, V b, double height, bool first, bool last) {
    if (bay.inward)
        stair_rails_to_grade(d, w, a, b, mul(perp(unit(sub(b, a))), -bay.inward), bay.top, height, bay.style,
                             !bay.overhead && first, !bay.overhead && last);
}
static void railing_bay(Deck *d, Json *p, const Faces *f, Stretch e, int index) {
    Json *o = e.wall;
    double base = num(d->level, "elevation"), len = dist(e.a, e.b), h = number(o, "height", 36);
    if (len < 1)
        return;
    Bay b = bay_context(p, f, e, base);
    V u = unit(sub(e.b, e.a));
    double size = b.overhead ? 5.5 : 3.5;
    V a = railing_end(f, e, false, size), end = railing_end(f, e, true, size);
    len = dist(a, end);
    int count0 = (int)clamp(ceil(len / b.spacing - 1e-9), 1, 2048);
    bool first = owns_corner(p, f, index, e.a, b.overhead, base),
         last = owns_corner(p, f, index, e.b, b.overhead, base);
    d->top = b.top;
    if (b.overhead) {
        double top = base + num(d->level, "height");
        plank(d, DK_LINTEL, sub(a, mul(u, 2.75)), add(end, mul(u, 2.75)), 5.5, top, 9.25, 0);
        for (int j = 0; j <= count0; j++) {
            if ((!j && !first) || (j == count0 && !last))
                continue;
            pier(d, DK_COLUMN, add(a, mul(u, len * j / count0)), u, 5.5, b.top, top - 9.25);
        }
    }
    if (b.guard) {
        RailRun r = {.a = a,
                     .b = end,
                     .za = b.top,
                     .zb = b.top,
                     .height = h,
                     .owner = o,
                     .start = !b.overhead && first,
                     .end = !b.overhead && last,
                     .style = b.style};
        int before = d->rails.n;
        rail_add(&d->rails, r);
        if (d->rails.n > before) {
            d->rails.runs[before].posts = b.overhead ? 0 : count0 - 1;
            d->rails.runs[before].columns = b.overhead ? count0 + 1 : 0;
        }
    } else if (b.gate) {
        if (!b.overhead && first)
            pier(d, DK_COLUMN, a, u, size, b.top, b.top + h + 1);
        if (!b.overhead && last)
            pier(d, DK_COLUMN, end, u, size, b.top, b.top + h + 1);
        // Store the opening with the platform on its left, so the plan
        // swing and the latch and brace in 3D use the same hinge.
        V from = add(a, mul(u, size * .5)), to = sub(end, mul(u, size * .5));
        if (len > size + 8)
            plank(d, DK_GATE, b.inward < 0 ? to : from, b.inward < 0 ? from : to, 3.5, b.top + h - 1, h - 4, 0);
    } else if (b.steps)
        stair_guard(d, o, b, a, end, h, first, last);
}
int gate_leaves(const DeckPart *gate, V hinge[2], V latch[2]) {
    V a = mul(add(gate->q[0], gate->q[3]), .5), b = mul(add(gate->q[1], gate->q[2]), .5);
    V gap = mul(unit(sub(b, a)), .5);
    hinge[0] = add(a, gap);
    latch[0] = sub(b, gap);
    if (dist(a, b) <= 60)
        return 1;
    V center = mul(add(a, b), .5);
    hinge[1] = latch[0];
    latch[0] = sub(center, gap);
    latch[1] = add(center, gap);
    return 2;
}
Deck deck_railing(Json *p, Json *w, const Faces *f) {
    Deck d = {.owner = w,
              .level = find_id(get(p, "levels"), text(w, "levelId")),
              .grade = number(settings(p), "grade", grade_height(p))};
    if (!w || !f || !is(w, "kind", "deck-railing"))
        return d;
    bool found = false;
    for (int i = 0; i < f->edges; i++)
        if (f->edge[i].wall == w) {
            railing_bay(&d, p, f, f->edge[i], i);
            found = true;
        }
    if (!found)
        railing_bay(&d, p, f, (Stretch){pt(w, "a"), pt(w, "b"), w, -1, -1}, -1);
    return d;
}

static void platform_auto(HWND h, Json *edits, const char *key, const char *toggle, double *last,
                          bool *automatic, double fallback) {
    double current = number(edits, key, *last);
    bool follow = option(edits, toggle, *automatic);
    if (follow && !*automatic) {
        current = fallback;
        setnum(edits, key, current);
        refresh_inspector_field(h, key);
    } else if (follow && fabs(current - *last) > 1e-8) {
        follow = false;
        setbool(edits, toggle, false);
        refresh_inspector_field(h, toggle);
    }
    *automatic = follow;
    *last = current;
}
static void platform_grade(PlatformEdit *state) {
    char above[64];
    plan_length(above, state->base + state->height - state->grade, plan());
    setstr(state->defaults, "_deckGrade", above);
}
static void porch_base(Json *edits, bool slab) {
    setstr(edits, "_floorMaterial", slab ? "concrete-broom" : "decking-composite-gray");
}
void platform_changed(HWND h, Json *edits, void *context) {
    PlatformEdit *state = context;
    if (!state || !state->defaults)
        return;
    Json *defaults = state->defaults;

    if (state->kind && get(edits, "deck.kind") && !is(edits, "deck.kind", state->kind)) {
        const char *kind = is(edits, "deck.kind", "patio")   ? "patio"
                           : is(edits, "deck.kind", "porch") ? "porch"
                                                             : "deck";
        const char *current = get(edits, "deck.material") ? text(edits, "deck.material")
                                                          : text(get(defaults, "deck"), "material");
        if (SAME(current, default_surface(state->kind)) || SAME(kind, "patio") != SAME(state->kind, "patio")) {
            setstr(edits, "deck.material", default_surface(kind));
            refresh_inspector_field(h, "deck.material");
        }
        state->kind = kind;
        state->height = state->auto_height = SAME(kind, "patio")   ? state->grade - state->base
                                             : SAME(kind, "porch") ? -1
                                                                   : -7.5;
        state->follow = true;
        setnum(edits, "deck.height", state->height);
        setbool(edits, "deck.resetHeight", true);
        refresh_inspector_field(h, "deck.height");
        refresh_inspector_field(h, "deck.resetHeight");
        platform_grade(state);
        refresh_inspector_field(h, "_deckGrade");
    }
    double old = state->height;
    platform_auto(h, edits, "deck.height", "deck.resetHeight", &state->height, &state->follow,
                  state->auto_height);
    if (old != state->height) {
        platform_grade(state);
        refresh_inspector_field(h, "_deckGrade");
    }
    platform_auto(h, edits, "deck.boardAngle", "deck.autoAngle", &state->angle, &state->align,
                  state->auto_angle);
    if (state->porch) {
        bool chosen = get(edits, "_porchFloor") ? is(edits, "_porchFloor", "slab") : state->slab;
        if (chosen != state->slab) {
            state->slab = chosen;
            porch_base(edits, chosen);
            refresh_inspector_field(h, "_floorMaterial");
        } else if (get(edits, "_floorMaterial") && !is(edits, "_floorMaterial", "_mixed")) {
            const char *name = text(edits, "_floorMaterial");
            bool concrete = !*name || masonry(name);
            if (concrete != state->slab) {
                state->slab = concrete;
                setstr(edits, "_porchFloor", concrete ? "slab" : "framed");
                refresh_inspector_field(h, "_porchFloor");
            }
        }
    }
}
int platform_settings(Setting *fields, int cap, PlatformEdit *state, Json *defaults, const Deck *deck) {
    bool porch = deck->porch, patio = deck->patio,
         room = deck->surface_slot && SAME(deck->surface_slot, "floor");
    Json *cfg = deck->cfg;
    double base = num(deck->level, "elevation");
    *state = (PlatformEdit){.defaults = defaults,
                            .height = deck->top - base,
                            .grade = deck->grade,
                            .base = base,
                            .auto_height = patio   ? deck->grade - base
                                           : porch ? -1
                                                   : -7.5,
                            .auto_angle = deck->auto_angle,
                            .angle = number(cfg, "boardAngle", deck->auto_angle),
                            .follow = !get(cfg, "height"),
                            .align = !get(cfg, "boardAngle"),
                            .slab = deck->slab,
                            .porch = porch && room,
                            .kind = room    ? NULL
                                    : patio ? "patio"
                                    : porch ? "porch"
                                            : "deck"};
    platform_grade(state);
    if (!room) {
        char area[64], length0[64];
        double perimeter = 0;
        for (int i = 0; i < deck->n; i++)
            perimeter += dist(deck->outline[i], deck->outline[(i + 1) % deck->n]);
        format_area(area, fabs(ring_area(deck->outline, deck->n)), units(plan()));
        plan_length(length0, perimeter, plan());
        setstr(defaults, "_deckArea", area);
        setstr(defaults, "_deckPerimeter", length0);
    }
    if (!patio && !visiting_specs()) {
        char length0[64], note[192];
        plan_length(length0, deck->plank_length, plan());
        snprintf(note, sizeof note, "%d (%s total)", deck->counts[DK_PLANK] + deck->counts[DK_BORDER], length0);
        setstr(defaults, "_deckPlanks", note);
        if (deck->counts[DK_LEDGER]) {
            plan_length(length0, deck->lengths[DK_LEDGER], plan());
            snprintf(note, sizeof note, "%s treated, %s along the house", deck->joist_size, length0);
        } else
            strcpy(note, "None");
        setstr(defaults, "_deckLedger", note);
        snprintf(note, sizeof note, "%d joists, %d beams, %d posts, %d footings", deck->counts[DK_JOIST],
                 deck->counts[DK_BEAM], deck->counts[DK_POST], deck->counts[DK_FOOT]);
        setstr(defaults, "_deckParts", note);
    }
    const Setting more[] = {
        {L"Deck", "deck.height", L"Height above floor", DISTANCE, state->height, -2400, 600},
        {L"Deck", "deck.resetHeight", patio ? L"At grade" : L"Automatic height", CHECK_BOX, state->follow},
        {L"Deck", "_deckGrade", L"Above grade", READ_FIELD},
        {L"Deck Planking", "deck.boardWidth", L"Plank width", POSITIVE, 5.5, 1, 24},
        {L"Deck Planking", "deck.boardGap", L"Plank gap", DISTANCE, .25, 0, 2},
        {L"Deck Planking", "deck.overhang", L"Overhang", DISTANCE, 1.5, 0, 12},
        {L"Deck Planking", "deck.boardAngle", L"Plank angle (degrees)", REAL_VALUE, state->angle, -360, 360},
        {L"Deck Planking", "deck.autoAngle", L"Align to house", CHECK_BOX, state->align},
        {L"Deck Planking", "deck.borderPlanks", L"Border planks", INTEGER, 0, 0, 4},
        {L"Deck Planking", "deck.noBorderAgainstWalls", L"Skip borders at walls", CHECK_BOX, 1},
        {L"Deck Planking", "deck.maxPlankLength", L"Max length (0 for full)", DISTANCE, 0, 0, 1200},
        {L"Deck Planking", "deck.skirt", L"Skirt boards to grade", CHECK_BOX, porch},
        {L"Deck Support", "deck.joistSize", L"Joist size", CHOICE, 1, 0, 0, DECK_LUMBER},
        {L"Deck Support", "deck.joistSpacing", L"Joist spacing", POSITIVE, 16, 6, 120},
        {L"Deck Support", "deck.beams", L"Beams", CHECK_BOX, 1},
        {L"Deck Support", "deck.beamPosition", L"Position", CHOICE, 0, 0, 0,
         "under=Under joists|with=Flush with joists"},
        {L"Deck Support", "deck.beamSize", L"Beam size", CHOICE, 2, 0, 0, DECK_LUMBER},
        {L"Deck Support", "deck.beamPlies", L"Beam plies", INTEGER, 2, 1, 4},
        {L"Deck Support", "deck.beamSpacing", L"Max beam spacing", POSITIVE, 96, 24, 1200},
        {L"Deck Support", "deck.beamEdgeOffset", L"Offset from deck edge", DISTANCE, 12, 0, 48},
        {L"Posts", "deck.posts", L"Use posts", CHECK_BOX, 1},
        {L"Posts", "deck.postSize", L"Post size", CHOICE, 1, 0, 0, "4x4|6x6"},
        {L"Posts", "deck.postSpacing", L"Max spacing", POSITIVE, 72, 24, 1200},
        {L"Posts", "deck.footings", L"Concrete footings", CHECK_BOX, 1}};
    int n = 3;
    if (cap < (patio ? 3 : COUNT(more) + 4))
        return 0;
    memcpy(fields, more, (size_t)n * sizeof(*fields));
    if (state->porch)
        fields[n++] = (Setting){L"Deck",
                                "_porchFloor",
                                L"Porch floor",
                                CHOICE,
                                state->slab ? 0 : 1,
                                0,
                                0,
                                "slab=Concrete slab|framed=Framed with deck planking"};
    if (!visiting_specs() && !deck->slab) {
        fields[n++] = (Setting){L"Deck", "_deckPlanks", L"Current planks", READ_FIELD};
        fields[n++] = (Setting){L"Deck", "_deckLedger", L"Current ledger board", READ_FIELD};
        fields[n++] = (Setting){L"Deck", "_deckParts", L"Current supports", READ_FIELD};
    }
    if (!patio) {
        memcpy(fields + n, more + 3, (COUNT(more) - 3) * sizeof(*fields));
        n += COUNT(more) - 3;
    }
    return n;
}
void finish_platform_settings(PlatformEdit *state, Json *original, Json *temp) {
    Json *draft = get(temp, "deck");
    if (get(temp, "_porchFloor") && !get(temp, "_floorMaterial") && state->porch &&
        state->slab != is(temp, "_porchFloor", "slab"))
        porch_base(temp, is(temp, "_porchFloor", "slab"));
    unset(temp, "_porchFloor");
    if (!draft)
        return;
    if (flag(draft, "resetHeight")) {
        unset(draft, "height");
        unset(original, "height");
    } else if (get(draft, "resetHeight") && !get(draft, "height"))
        setnum(draft, "height", state->height);
    if (flag(draft, "autoAngle")) {
        unset(draft, "boardAngle");
        unset(original, "boardAngle");
    } else if (get(draft, "autoAngle") && !get(draft, "boardAngle"))
        setnum(draft, "boardAngle", state->angle);
    if (get(draft, "boardAngle") && num(draft, "boardAngle") != num(original, "boardAngle"))
        setnum(draft, "boardAngle", fmod(fmod(num(draft, "boardAngle"), 180) + 180, 180));
    unset(draft, "resetHeight");
    unset(draft, "autoAngle");
    if (get(draft, "maxPlankLength")) {
        if (num(draft, "maxPlankLength") == 0) {
            unset(draft, "maxPlankLength");
            unset(original, "maxPlankLength");
        } else if (num(draft, "maxPlankLength") < 24)
            setnum(draft, "maxPlankLength", 24);
    }
    if (!count(draft))
        unset(temp, "deck");
}
Json *convert_deck_room(Json *p, Json *o) {
    if (!o || find_id(get(p, "decks"), id(o)) != o || is(o, "kind", "patio"))
        return NULL;
    Json *l = find_id(get(p, "levels"), text(o, "levelId")), *opts = node(OBJECT),
         *cfg = put(opts, "settings", node(OBJECT));
    const char *keys[] = {"boardWidth",     "boardGap",
                          "boardAngle",     "overhang",
                          "joistSize",      "joistSpacing",
                          "beams",          "beamSpacing",
                          "posts",          "postSpacing",
                          "footings",       "skirt",
                          "borderPlanks",   "noBorderAgainstWalls",
                          "maxPlankLength", "beamSize",
                          "beamPlies",      "beamPosition",
                          "beamEdgeOffset", "postSize"};
    for (int i = 0; i < COUNT(keys); i++)
        if (get(o, keys[i]))
            put(cfg, keys[i], copy(get(o, keys[i])));
    if (get(o, "height"))
        setnum(opts, "height", num(o, "height"));
    const char *mat = surface_override(p, o, "decking");
    if (!*mat)
        mat = text(o, "material");
    setstr(opts, "material", *mat ? mat : deck_base_material(o));
    setstr(opts, "edges", option(o, "railing", true) ? "railing" : "open");
    setnum(opts, "railHeight", number(o, "railingHeight", 36));
    setstr(opts, "style", text(o, "railingStyle"));
    Json *steps = get(o, "steps");
    setbool(opts, "steps", steps && steps->kind == OBJECT);
    if (flag(opts, "steps"))
        put(opts, "priorSteps", copy(steps));
    Json *tag = add_deck_room(p, l, text(o, "kind"), get(o, "pts"), opts);
    if (tag) {
        const char *slots[] = {"framing", "fascia", "skirt"};
        for (int i = 0; i < COUNT(slots); i++) {
            const char *paint = surface_override(p, o, slots[i]);
            if (*paint)
                assign_surface(p, tag, slots[i], paint);
        }
        erase(p, o);
    }
    drop(opts);
    return tag;
}
bool deck_specification(Json *o) {
    if (!o)
        return false;
    if (is(o, "kind", "deck-railing")) {
        const Setting fields[] = {
            {L"Edge", "deckRail.edge", L"Edge type", CHOICE, 0, 0, 0,
             "railing=Railing|open=Open edge|gate=Gate|steps=Steps to grade"},
            {L"Edge", "deckRail.style", L"Railing style", CHOICE, 0, 0, 0, DECK_STYLES},
            {L"Edge", "height", L"Railing height", POSITIVE, 36, 12, 120},
            {L"Edge", "thickness", L"Thickness", POSITIVE, 3.5, 1, 24},
            {L"Edge", "deckRail.postSpacing", L"Maximum post spacing", POSITIVE, 72, 24, 1200},
            {L"Edge", "deckRail.postToBeam", L"Posts up to beam", CHECK_BOX},
            {L"Edge", "autoPosts", L"Follow porch for posts", CHECK_BOX},
            {L"Edge", "label", L"Label", LABEL},
            {L"Materials", "_finish.railing", L"Railing", CHOICE},
            {L"Materials", "_finish.balusters", L"Balusters", CHOICE},
            {L"Materials", "_finish.posts", L"Posts", CHOICE},
            {L"Materials", "_finish.beam", L"Beam", CHOICE},
            {L"Materials", "_clear", L"Restore original materials", CHECK_BOX}};
        Json *t = copy(o);
        bool inferred = false;
        if (!get(get(o, "deckRail"), "postToBeam")) {
            for (int j = 0; j < app.faces.edges; j++)
                if (app.faces.edge[j].wall == o) {
                    Bay b = bay_context(plan(), &app.faces, app.faces.edge[j], num(floor_data(), "elevation"));
                    if (b.overhead) {
                        inferred = true;
                        setbool(ensure(t, "deckRail", OBJECT), "postToBeam", true);
                        break;
                    }
                }
        }
        Inspector ui = {L"Deck Railing Specification", t, fields, COUNT(fields)};
        if (inspect_finishes(&ui, o)) {
            if (flag(t, "autoPosts") || (inferred && flag(get(t, "deckRail"), "postToBeam"))) {
                unset(get(t, "deckRail"), "postToBeam");
                unset(get(o, "deckRail"), "postToBeam");
            }
            unset(t, "autoPosts");
            merge_fields(o, t);
            changed(true);
        }
        drop(t);
        return true;
    }
    if (find_id(get(plan(), "decks"), id(o)) != o)
        return false;
    Json *temp = node(OBJECT), *defaults = node(OBJECT), *t = put(defaults, "deck", copy(o));
    Json *mats = finish_choices("Use default material", "");
    Deck d = visiting_specs() ? walking_deck(plan(), o, NULL, -1) : deck_layout(plan(), o, NULL, -1);
    bool patio = is(o, "kind", "patio");
    bool porch = is(o, "kind", "porch");
    setstr(t, "material", d.material ? d.material : deck_base_material(o));
    Json *steps = get(o, "steps");
    bool has_steps = steps && steps->kind == OBJECT;
    setbool(defaults, "steps", has_steps);
    int edge = 0;
    if (has_steps)
        edge = (int)clamp(num(steps, "edge"), 0, DECK_EDGES - 1);
    else if (!patio) {
        Border b = legacy_border(plan(), o);
        edge = choose_steps(get(plan(), "walls"), text(o, "levelId"), b, porch ? 60 : 48);
        free_border(&b);
    }
    setnum(defaults, "edge", edge < 0 ? 1 : edge + 1);
    const Setting main_fields[] = {
        {L"General", "deck.kind", L"Type", CHOICE, 0, 0, 0, "deck=Deck|porch=Porch|patio=Patio"},
        {L"General", "deck.material", L"Surface", CHOICE, 0, 0, 0, NULL, mats},
        {L"General", "deck.thickness", L"Slab thickness", POSITIVE, 4, 1, 24},
        {L"General", "_deckArea", L"Area", READ_FIELD},
        {L"General", "_deckPerimeter", L"Perimeter", READ_FIELD},
        {L"Railing", "deck.railing", L"Rail open edges", CHECK_BOX, 1},
        {L"Railing", "deck.railingStyle", L"Style", CHOICE, 0, 0, 0, DECK_STYLES},
        {L"Railing", "deck.railingHeight", L"Height", POSITIVE, 36, 12, 120},
        {L"Railing", "deck.railingMaterial", L"Material", CHOICE, 0, 0, 0, NULL, mats},
        {L"Steps", "steps", L"Steps down to grade", CHECK_BOX},
        {L"Steps", "edge", L"Edge number", INTEGER, 1, 1, count(get(o, "pts"))},
        {L"Steps", "deck.steps.width", L"Width", POSITIVE, porch ? 60 : 48, 18, 600},
        {L"Steps", "deck.steps.at", L"Position (0 to 1)", REAL_VALUE, .5, 0, 1}};
    Setting fields[52];
    int n = patio ? 5 : COUNT(main_fields);
    memcpy(fields, main_fields, (size_t)n * sizeof(*fields));
    PlatformEdit state = {0};
    n += platform_settings(fields + n, COUNT(fields) - n, &state, defaults, &d);
    Inspector ui = {L"Deck, Porch and Patio Specification",
                    temp,
                    fields,
                    n,
                    .defaults = defaults,
                    .on_edit = platform_changed,
                    .context = &state};
    if (inspect_settings(&ui)) {
        t = ensure(temp, "deck", OBJECT);
        bool switch_kind = get(t, "kind") && !is(t, "kind", text(o, "kind"));
        bool slab = get(t, "kind") ? is(t, "kind", "patio") : patio;
        bool ok = true;
        if (switch_kind) {
            if (!get(t, "height"))
                unset(o, "height");
            if (!get(t, "material") &&
                (slab != patio || SAME(d.material ? d.material : "", deck_base_material(o))))
                setstr(t, "material", "");
        }
        if (get(t, "material")) {
            ok = assign_surface(plan(), o, "decking", NULL) && assign_surface(plan(), o, "surface", NULL);
            if (!*text(t, "material") || SAME(text(t, "material"), deck_base_material(switch_kind ? t : o))) {
                unset(o, "material");
                unset(t, "material");
            } else
                ok = ok && catalog_install(plan(), catalog_material(plan(), text(t, "material")));
        }
        if (get(t, "railingMaterial")) {
            ok = ok && assign_surface(plan(), o, "railing", NULL);
            if (!*text(t, "railingMaterial")) {
                unset(t, "railingMaterial");
                unset(o, "railingMaterial");
            } else
                ok = ok && catalog_install(plan(), catalog_material(plan(), text(t, "railingMaterial")));
        }
        if (option(temp, "steps", has_steps) && !slab) {
            Json *st = ensure(t, "steps", OBJECT);
            setnum(st, "edge", number(temp, "edge", num(defaults, "edge")) - 1);
            if (!get(st, "width") && !get(steps, "width"))
                setnum(st, "width", is(switch_kind ? t : o, "kind", "porch") ? 60 : 48);
            if (!get(st, "at") && !get(steps, "at"))
                setnum(st, "at", .5);
        } else {
            unset(t, "steps");
            unset(o, "steps");
        }
        finish_platform_settings(&state, o, temp);
        merge_fields(o, get(temp, "deck"));
        changed(ok);
    }
    free_deck(&d);
    drop(defaults);
    drop(temp);
    release_finish_choices(mats);
    return true;
}
static DeckPreset *active_deck(int cmd) {
    return cmd == DECK         ? app.deck_preset
           : cmd == DRAW_PORCH ? app.deck_preset + 1
           : cmd == PATIO      ? app.deck_preset + 2
                               : NULL;
}
Json *deck_preset(int command) {
    DeckPreset *d = active_deck(command);
    if (!d)
        return NULL;
    bool patio = command == PATIO;
    Json *o = node(OBJECT);
    if (d->fixed)
        setnum(o, "height", d->height);
    setstr(o, "material", *d->material ? d->material : command == DECK ? "decking-cedar" : "concrete-broom");
    setstr(o, "edges", *d->edges ? d->edges : patio ? "open" : command == DECK ? "railing" : "auto");
    setbool(o, "steps", *d->edges ? d->steps : !patio);
    setstr(o, "style", *d->style ? d->style : "balusters");
    setnum(o, "railHeight", d->rail ? d->rail : 36);
    return o;
}
static void edit_deck_preset(bool reset) {
    DeckPreset *d = active_deck(app.variant);
    if (!d)
        return;
    if (reset)
        *d = (DeckPreset){0};
    else {
        Json *o = deck_preset(app.variant), *mats = finish_choices(NULL, NULL);
        bool patio = app.variant == PATIO;
        double height =
            patio ? number(settings(plan()), "grade", grade_height(plan())) - num(floor_data(), "elevation")
            : app.variant == DRAW_PORCH ? -1
                                        : -7.5;
        setbool(o, "automatic", !d->fixed);
        if (!d->fixed)
            setnum(o, "height", height);
        const Setting fields[] = {
            {L"Platform", "automatic", patio ? L"At grade" : L"Automatic height", CHECK_BOX, 1},
            {L"Platform", "height", L"Height above floor", DISTANCE, height, -12000, 12000},
            {L"Platform", "material", L"Surface", CHOICE, 0, 0, 0, NULL, mats},
            {L"Platform", "edges", L"Open edges", CHOICE, 0, 0, 0,
             "auto=Railing above 30 inches|railing=Railing|open=No railing"},
            {L"Platform", "steps", L"Steps down to grade", CHECK_BOX, 1},
            {L"Platform", "style", L"Railing style", CHOICE, 0, 0, 0, DECK_STYLES},
            {L"Platform", "railHeight", L"Railing height", POSITIVE, 36, 12, 120}};
        Inspector ui = {patio                       ? L"New Patio Settings"
                        : app.variant == DRAW_PORCH ? L"New Porch Settings"
                                                    : L"New Deck Settings",
                        o, fields, patio ? 3 : COUNT(fields)};
        if (inspect_settings(&ui)) {
            d->fixed = !flag(o, "automatic");
            d->height = num(o, "height");
            d->steps = flag(o, "steps");
            d->rail = num(o, "railHeight");
            snprintf(d->material, sizeof d->material, "%s", text(o, "material"));
            snprintf(d->edges, sizeof d->edges, "%s", text(o, "edges"));
            snprintf(d->style, sizeof d->style, "%s", text(o, "style"));
        }
        drop(o);
        release_finish_choices(mats);
    }
    update_ui();
    redraw();
}
static void finish_deck(Json *pts) {
    if (polygon_signed_area(pts) < 576) {
        notice(L"Draw a platform of at least four square feet.");
        return;
    }
    Json *opts = deck_preset(app.variant);
    if (opts && app.tool_options)
        merge_fields(opts, app.tool_options);
    Json *o = NULL;
    if (app.variant == PATIO) {
        o = create(plan(), "decks", level_id());
        setstr(o, "kind", "patio");
        put(o, "pts", copy(pts));
        if (get(opts, "height"))
            setnum(o, "height", num(opts, "height"));
        if (*text(opts, "material"))
            setstr(o, "material", text(opts, "material"));
    } else
        o = add_deck_room(plan(), floor_data(), app.variant == DRAW_PORCH ? "porch" : "deck", pts, opts);
    drop(opts);
    if (o)
        select_one(o);
    changed(o != NULL);
}
bool deck_command(int cmd) {
    if (cmd == NEW_DECK_OPTIONS || cmd == RESET_DECK_OPTIONS) {
        edit_deck_preset(cmd == RESET_DECK_OPTIONS);
        return true;
    }
    if (cmd == DECK_TO_ROOM) {
        Json *old = app.sel;
        if (!old || find_id(get(plan(), "decks"), id(old)) != old || is(old, "kind", "patio"))
            return true;
        select_one(NULL);
        Json *tag = convert_deck_room(plan(), old);
        if (tag)
            select_one(tag);
        changed(tag != NULL);
        return true;
    }
    if (cmd == DECK_RAIL) {
        start_variant(HALF_WALL, cmd, NULL);
        return true;
    }
    if (cmd == DECK || cmd == DRAW_PORCH || cmd == PATIO) {
        start_sketch(cmd == PATIO ? PATIO : DECK, cmd, true, finish_deck, NULL);
        return true;
    }
    if (cmd != DECK_DETAILS)
        return false;
    if (deck_specification(app.sel))
        return true;
    int i = room_at(&app.faces, app.mouse);
    if (app.sel && is_platform(plan(), app.sel))
        room_specification(app.sel, -1);
    else if (i >= 0 && is_platform(plan(), app.faces.room[i].tag))
        room_specification(NULL, i);
    else
        notice(L"Select a deck, porch or railing first.");
    return true;
}
bool deck_draw(V a, V b) {
    if (app.variant != DECK_RAIL)
        return false;
    Json *w = draw_railing(plan(), floor_data(), a, b, true);
    if (w) {
        select_one(w);
        changed(true);
    }
    return true;
}
