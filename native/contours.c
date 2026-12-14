#include "house.h"

// Marching squares. Adjacent cells share edge numbers, so a chain can be
// followed through a vertex without matching rounded world coordinates.
enum { POINT_LIMIT = 524288, PATH_LIMIT = 65536, BOUNDARY_LIMIT = 8192 };
typedef struct {
    int first, n;
    double z;
    bool major;
} IsoLine;
struct ContourMap {
    V *points;
    IsoLine *paths;
    int count, cap, n, capacity, primary, passes;
    double base, offset;
};
void free_contours(struct ContourMap *map) {
    if (!map)
        return;
    free(map->paths);
    free(map->points);
    free(map);
}
double contour_interval(Json *terrain, Units u) {
    return clamp(number(terrain, "contourInterval", u >= MM ? 250 / 25.4 : 12), .1, 1e6);
}
static int decimals_for(double step) {
    for (int i = 0; i < 4; i++, step *= 10)
        if (fabs(step - round(step)) < 1e-6)
            return i;
    return 4;
}
void contour_label(char out[64], Json *terrain, Units u, double z) {
    const char *key = text(terrain, "labelUnits");
    if (!*key || SAME(key, "auto"))
        key = u == MM ? "mm" : u >= MM ? "m" : "in";
    if (!isfinite(z) || fabs(z) > 1e8) {
        strcpy(out, "?");
        return;
    }
    if (SAME(key, "mm")) {
        snprintf(out, 64, "%.0f mm", floor(z * 25.4 + .5));
    } else if (SAME(key, "ft") || SAME(key, "m")) {
        bool metric = SAME(key, "m");
        double factor = metric ? .0254 : 1. / 12;
        int digits = decimals_for(contour_interval(terrain, u) * factor);
        if (metric && digits > 3)
            digits = 3;
        char a[48];
        snprintf(a, sizeof a, "%.*f", digits, z * factor);
        size_t n = strlen(a);
        if (digits) {
            while (n && a[n - 1] == '0')
                a[--n] = 0;
            if (n && a[n - 1] == '.')
                a[--n] = 0;
        }
        snprintf(out, 64, "%s%s", SAME(a, "-0") ? "0" : a, metric ? " m" : "'");
    } else {
        format_length(out, floor(z + .5), FEET, 1);
        size_t n = strlen(out);
        if (n > 3 && SAME(out + n - 3, " 0\""))
            out[n - 3] = 0;
    }
}
typedef struct {
    V a, b;
} CutEdge;
typedef struct {
    int next[2], n;
} TraceEdge;
typedef struct {
    TerrainField *f;
    struct ContourMap *map;
    TraceEdge *trace;
    CutEdge *clip;
    int count, edges, passes;
    double *cuts, level;
    bool major;
    unsigned char *zones;
    V *piece, *smooth;
    int part, capacity, allocated;
} Tracer;
static int sort_cuts(const void *pa, const void *pb) {
    double a = *(const double *)pa, b = *(const double *)pb;
    return (a > b) - (a < b);
}
static int cell_at(double pos, double start, double step, int count0) {
    return (int)clamp(floor((pos - start) / step), 0, count0 - 1);
}
// Classify the field just once. Only cells crossed by a perimeter or hole
// need full segment clipping for each level.
static bool clip_setup(Tracer *c) {
    TerrainField *f = c->f;
    EACH (f->rings, k) {
        int n = count(at(f->rings, k));
        if (n > BOUNDARY_LIMIT - c->count)
            return false;
        c->count += n;
    }
    if (!c->count)
        return false;
    c->clip = resize(NULL, c->count * sizeof(CutEdge));
    c->cuts = resize(NULL, (c->count + 2) * sizeof(double));
    c->zones = resize(NULL, (size_t)f->nx * f->ny);
    memset(c->zones, 0, (size_t)f->nx * f->ny);
    int n = 0;
    EACH (f->rings, k) {
        Json *ring = at(f->rings, k);
        EACH (ring, i) {
            V a = xy(at(ring, i)), b = xy(at(ring, (i + 1) % count(ring)));
            c->clip[n++] = (CutEdge){a, b};
            int start = cell_at(fmin(a.y, b.y) - 1e-7, f->box.lo.y, f->dy, f->ny);
            int end = cell_at(fmax(a.y, b.y) + 1e-7, f->box.lo.y, f->dy, f->ny);
            for (int j = start; j <= end; j++) {
                double lo = f->box.lo.y + j * f->dy, hi = lo + f->dy;
                double t0 = fabs(b.y - a.y) < 1e-10 ? 0 : clamp((lo - a.y) / (b.y - a.y), 0, 1);
                double t1 = fabs(b.y - a.y) < 1e-10 ? 1 : clamp((hi - a.y) / (b.y - a.y), 0, 1);
                double x0 = a.x + t0 * (b.x - a.x), x1 = a.x + t1 * (b.x - a.x);
                int x = cell_at(fmin(x0, x1) - 1e-7, f->box.lo.x, f->dx, f->nx);
                int right = cell_at(fmax(x0, x1) + 1e-7, f->box.lo.x, f->dx, f->nx);
                for (; x <= right; x++)
                    c->zones[j * f->nx + x] = 2;
            }
        }
    }
    for (int j = 0; j < f->ny; j++) {
        double y = f->box.lo.y + (j + .5) * f->dy;
        int hits = 0;
        for (int i = 0; i < c->count; i++) {
            CutEdge e = c->clip[i];
            if ((e.a.y > y) != (e.b.y > y))
                c->cuts[hits++] = e.a.x + (y - e.a.y) * (e.b.x - e.a.x) / (e.b.y - e.a.y);
        }
        qsort(c->cuts, (size_t)hits, sizeof(double), sort_cuts);
        int k = 0;
        for (int i = 0; i < f->nx; i++) {
            double x = f->box.lo.x + (i + .5) * f->dx;
            while (k < hits && c->cuts[k] <= x)
                k++;
            if ((k & 1) && !c->zones[j * f->nx + i])
                c->zones[j * f->nx + i] = 1;
        }
    }
    return true;
}
static bool finish_piece(Tracer *c) {
    struct ContourMap *m = c->map;
    int n = c->part;
    c->part = 0;
    if (n < 2)
        return true;
    int target = n;
    bool closed = dist(c->piece[0], c->piece[n - 1]) < 1e-6;
    for (int i = 0; n >= 3 && i < c->passes; i++)
        target = target * 2 - closed;
    if (m->n >= PATH_LIMIT || target > POINT_LIMIT - m->count)
        return false;
    if (m->n == m->capacity) {
        m->capacity = m->capacity ? m->capacity * 2 : 64;
        m->paths = resize(m->paths, (size_t)m->capacity * sizeof(IsoLine));
    }
    while (m->cap < m->count + target) {
        m->cap = m->cap ? m->cap * 2 : 1024;
        m->points = resize(m->points, (size_t)m->cap * sizeof(V));
    }
    V *out = m->points + m->count;
    if (n >= 3 && c->passes) {
        if (c->allocated < target) {
            c->allocated = target;
            c->smooth = resize(c->smooth, (size_t)target * sizeof(V));
        }
        const V *current = c->piece;
        for (int i = 0; i < c->passes; i++) {
            V *next = (c->passes - i) % 2 ? out : c->smooth;
            int j = 0;
            if (!closed)
                next[j++] = current[0];
            for (int k = 1; k < n; k++) {
                V a = current[k - 1], d = sub(current[k], a);
                next[j++] = add(a, mul(d, .25));
                next[j++] = add(a, mul(d, .75));
            }
            next[j] = closed ? next[0] : current[n - 1];
            current = next;
            n = j + 1;
        }
    } else
        memcpy(out, c->piece, (size_t)n * sizeof(V));
    m->paths[m->n++] = (IsoLine){m->count, n, c->level, c->major};
    m->count += n;
    return true;
}
static bool add_segment(Tracer *c, V a, V b) {
    if (dist(a, b) < 1e-8)
        return true;
    if (c->part && dist(c->piece[c->part - 1], a) > 1e-5 && !finish_piece(c))
        return false;
    if (c->part + 2 > c->capacity) {
        if (c->capacity >= POINT_LIMIT)
            return false;
        c->capacity = c->capacity ? c->capacity * 2 : 256;
        c->piece = resize(c->piece, (size_t)c->capacity * sizeof(V));
    }
    if (!c->part)
        c->piece[c->part++] = a;
    c->piece[c->part++] = b;
    return true;
}
static bool clipped(Tracer *c, V a, V b) {
    TerrainField *f = c->f;
    V mid = mul(add(a, b), .5);
    int x = cell_at(mid.x, f->box.lo.x, f->dx, f->nx), y = cell_at(mid.y, f->box.lo.y, f->dy, f->ny);
    int zone = c->zones[y * f->nx + x];
    if (!zone)
        return finish_piece(c);
    if (zone == 1)
        return add_segment(c, a, b);
    V d = sub(b, a);
    int n = 2;
    c->cuts[0] = 0;
    c->cuts[1] = 1;
    for (int i = 0; i < c->count; i++) {
        CutEdge e = c->clip[i];
        V g = sub(e.b, e.a), h = sub(e.a, a);
        double den = cross(d, g);
        if (fabs(den) < 1e-12)
            continue;
        double t = cross(h, g) / den, u = cross(h, d) / den;
        if (t > 1e-9 && t < 1 - 1e-9 && u >= -1e-9 && u <= 1 + 1e-9)
            c->cuts[n++] = t;
    }
    if (n > 2)
        qsort(c->cuts, (size_t)n, sizeof(double), sort_cuts);
    for (int j = 1; j < n; j++) {
        double t = c->cuts[j - 1], u = c->cuts[j];
        if (u - t < 1e-9)
            continue;
        V q = add(a, mul(d, (t + u) * .5));
        bool inside0 = false;
        for (int k = 0; k < c->count; k++) {
            CutEdge e = c->clip[k];
            if ((e.a.y > q.y) != (e.b.y > q.y) &&
                q.x < e.a.x + (q.y - e.a.y) * (e.b.x - e.a.x) / (e.b.y - e.a.y))
                inside0 = !inside0;
        }
        if (inside0) {
            if (!add_segment(c, add(a, mul(d, t)), add(a, mul(d, u))))
                return false;
        } else if (!finish_piece(c))
            return false;
    }
    return true;
}
static void connect_edges(TraceEdge *edges, int a, int b) {
    edges[a].next[edges[a].n++] = b;
    edges[b].next[edges[b].n++] = a;
}
static V crossing(Tracer *c, int edge) {
    TerrainField *f = c->f;
    int horizontal = f->nx * (f->ny + 1);
    bool vertical = edge >= horizontal;
    int e = vertical ? edge - horizontal : edge, w = f->nx + vertical;
    int i = e % w, j = e / w, k = j * (f->nx + 1) + i;
    double za = f->z[k], zb = f->z[k + (vertical ? f->nx + 1 : 1)];
    double t = za == zb ? .5 : clamp((c->level - za) / (zb - za), 0, 1);
    return add(f->box.lo, v((i + (vertical ? 0 : t)) * f->dx, (j + (vertical ? t : 0)) * f->dy));
}
static bool trace_level(Tracer *c) {
    TerrainField *f = c->f;
    TraceEdge *edges = c->trace;
    memset(edges, 0, (size_t)c->edges * sizeof(TraceEdge));
    int w = f->nx + 1, vertical = f->nx * (f->ny + 1);
    for (int j = 0; j < f->ny; j++) {
        for (int i = 0; i < f->nx; i++) {
            const double *z = f->z + j * w + i;
            int mask = (z[0] >= c->level) | ((z[1] >= c->level) << 1) | ((z[w + 1] >= c->level) << 2) |
                       ((z[w] >= c->level) << 3);
            if (!mask || mask == 15)
                continue;
            int bottom = j * f->nx + i, top = bottom + f->nx, left = vertical + j * w + i, right = left + 1;
            switch (mask) {
            case 1:
            case 14:
                connect_edges(edges, left, bottom);
                break;
            case 2:
            case 13:
                connect_edges(edges, bottom, right);
                break;
            case 3:
            case 12:
                connect_edges(edges, left, right);
                break;
            case 4:
            case 11:
                connect_edges(edges, right, top);
                break;
            case 6:
            case 9:
                connect_edges(edges, bottom, top);
                break;
            case 7:
            case 8:
                connect_edges(edges, left, top);
                break;
            case 5:
            case 10:
                if ((mask == 5) == ((z[0] + z[1] + z[w] + z[w + 1]) * .25 >= c->level)) {
                    connect_edges(edges, left, top);
                    connect_edges(edges, bottom, right);
                } else {
                    connect_edges(edges, left, bottom);
                    connect_edges(edges, right, top);
                }
                break;
            }
        }
    }
    // First follow open chains from the two ends of the grid, then the loops.
    for (int degree = 1; degree <= 2; degree++) {
        for (int i = 0; i < c->edges; i++) {
            if (edges[i].n != degree)
                continue;
            int prev = -1, id0 = i;
            V a = crossing(c, id0);
            while (edges[id0].n) {
                TraceEdge *edge = edges + id0;
                edge->n = 0;
                int next = edge->next[0] != prev ? edge->next[0] : edge->next[1];
                V b = crossing(c, next);
                if (!clipped(c, a, b))
                    return false;
                prev = id0;
                id0 = next;
                a = b;
                if (id0 == i || edges[id0].n == 1) {
                    edges[id0].n = 0;
                    break;
                }
            }
            if (!finish_piece(c))
                return false;
        }
    }
    return true;
}
int terrain_contours(TerrainField *f, Json *terrain, Units u, ContourPath visit, void *context) {
    if (!f || !visit || f->nx < 1 || f->ny < 1 || f->nx > 250 || f->ny > 250 || f->high - f->low < 1e-9)
        return 0;
    double base = contour_interval(terrain, u), offset = clamp(num(terrain, "contourOffset"), -1e7, 1e7);
    int primary = (int)clamp(round(number(terrain, "primaryEvery", u >= MM ? 4 : 5)), 1, 1000);
    int passes = (int)clamp(round(number(terrain, "contourSmoothing", 1)), 0, 6);
    struct ContourMap *map = f->contours;
    if (!map || base != map->base || offset != map->offset || passes != map->passes ||
        primary != map->primary) {
        if (!map) {
            f->contours = map = resize(NULL, sizeof *map);
            *map = (struct ContourMap){0};
        }
        map->base = base;
        map->offset = offset;
        map->passes = passes;
        map->primary = primary;
        map->n = map->count = 0;
        Tracer c = {.f = f, .map = map, .passes = passes};
        if (!clip_setup(&c))
            return 0;
        c.edges = f->nx * (f->ny + 1) + f->ny * (f->nx + 1);
        c.trace = resize(NULL, (size_t)c.edges * sizeof(TraceEdge));
        double step = base;
        while ((f->high - f->low) / step > 250)
            step *= 2;
        // Keep a complete drawing within the cache limit. Reduce smoothing
        // first, then thin the interval on unusually dense surveys.
        for (int attempt = 0; attempt < 20; attempt++) {
            c.part = map->n = map->count = 0;
            double first = ceil((f->low - offset) / step - 1e-9),
                   last = floor((f->high - offset) / step + 1e-9);
            bool complete = true;
            for (double k = first; k <= last; k++) {
                c.level = offset + k * step;
                c.major = fmod(round(k * step / base), primary) == 0;
                if (!trace_level(&c)) {
                    complete = false;
                    break;
                }
            }
            if (complete)
                break;
            map->n = map->count = 0;
            if (c.passes)
                c.passes--;
            else
                step *= 2;
        }
        free(c.trace);
        free(c.clip);
        free(c.cuts);
        free(c.zones);
        free(c.piece);
        free(c.smooth);
    }
    for (int i = 0; i < map->n; i++) {
        IsoLine line = map->paths[i];
        visit(context, map->points + line.first, line.n, line.z, line.major);
    }
    return map->n;
}
