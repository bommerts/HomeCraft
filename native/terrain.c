#include "house.h"

enum { MAX_SAMPLES = 320 };
// A road keeps its smoothed longitudinal profile, so sampling its edges
// never introduces a cross slope from the surrounding grid.
typedef struct TerrainBand {
    struct TerrainBand *next;
    char *id;
    V *points;
    int count, n;
    double ds;
    double *z;
} TerrainBand;
typedef struct {
    V p;
    double z, t;
} Sample;
typedef struct {
    Sample sample[MAX_SAMPLES];
    int n;
    V center, axis;
    double scale, weights[MAX_SAMPLES + 3];
    bool line, spline;
} Surface;

Json *site_floor(Json *p) {
    Json *levels = get(p, "levels");
    EACH (levels, i)
        if (is(at(levels, i), "kind", "floor"))
            return at(levels, i);
    return at(levels, 0);
}
Bounds site_building_bounds(Json *p) {
    Bounds b = {0};
    Json *homes = site_footprints(p);
    EACH (homes, i) {
        Json *ring = at(homes, i);
        EACH (ring, j)
            include(&b, xy(at(ring, j)));
    }
    drop(homes);
    if (b.valid)
        return b;
    Json *walls = get(p, "walls");
    EACH (walls, i) {
        Json *w = at(walls, i);
        if (!is(w, "levelId", id(site_floor(p))))
            continue;
        include(&b, pt(w, "a"));
        include(&b, pt(w, "b"));
    }
    return b;
}
static Bounds auto_perimeter(Json *p, Bounds b) {
    if (b.valid) {
        b.lo = sub(b.lo, v(300, 300));
        b.hi = add(b.hi, v(300, 300));
    }
    const char *sets[] = {"paved", "fences", "propertyLines", "terrainWalls"};
    for (int k = 0; k < COUNT(sets); k++) {
        Json *all = get(p, sets[k]);
        EACH (all, i) {
            Json *item = at(all, i), *pts = get(item, "pts");
            double m = 60 + (is(item, "shape", "line") ? num(item, "width") * .5 : 0);
            EACH (pts, j) {
                V q = xy(at(pts, j));
                include(&b, sub(q, v(m, m)));
                include(&b, add(q, v(m, m)));
            }
        }
    }
    V center = mul(add(b.lo, b.hi), .5), size = sub(b.hi, b.lo);
    bool wide0 = size.x >= size.y;
    size.x = ceil(fmax(size.x, wide0 ? 1200 : 600) / 12) * 12;
    size.y = ceil(fmax(size.y, wide0 ? 600 : 1200) / 12) * 12;
    V lo = sub(center, mul(size, .5));
    lo = v(floor(lo.x / 12 + .5) * 12, floor(lo.y / 12 + .5) * 12);
    if (b.valid) {
        if (lo.x > b.lo.x)
            lo.x -= 12;
        if (lo.y > b.lo.y)
            lo.y -= 12;
        if (lo.x + size.x < b.hi.x)
            size.x += 12;
        if (lo.y + size.y < b.hi.y)
            size.y += 12;
    }
    b.lo = lo;
    b.hi = add(lo, size);
    b.valid = true;
    return b;
}
Bounds site_bounds(Json *p) {
    if (flag(get(p, "terrain"), "cleared"))
        return (Bounds){0};
    return site_perimeter_bounds(p);
}
Bounds site_perimeter_bounds(Json *p) {
    Bounds b = {0};
    Json *terrain = get(p, "terrain"), *a = get(terrain, "perimeter");
    if (!terrain || terrain->kind != OBJECT)
        return b;
    if (count(a) < 3)
        return auto_perimeter(p, site_building_bounds(p));
    EACH (a, i)
        include(&b, xy(at(a, i)));
    return b;
}
static Json *box_ring(Bounds b) {
    Json *a = node(ARRAY);
    push(a, point(b.lo));
    push(a, point(v(b.hi.x, b.lo.y)));
    push(a, point(b.hi));
    push(a, point(v(b.lo.x, b.hi.y)));
    return a;
}
bool fit_terrain(Json *p) {
    Json *t = get(p, "terrain"), *per = get(t, "perimeter");
    if (count(per) < 3)
        return false;
    Bounds b = site_building_bounds(p);
    if (!b.valid)
        return false;
    V c[] = {b.lo, b.hi, v(b.lo.x, b.hi.y), v(b.hi.x, b.lo.y)};
    for (int i = 0; i < COUNT(c); i++)
        if (!in_outline(per, c[i]) && site_project(per, true, c[i], NULL, NULL, NULL) > .0001) {
            Bounds grown = auto_perimeter(NULL, b);
            EACH (per, j)
                include(&grown, xy(at(per, j)));
            put(t, "perimeter", box_ring(grown));
            return true;
        }
    return false;
}
static void sample_at(Surface *s, V p, double z) {
    if (s->n >= MAX_SAMPLES || fabs(p.x) > 1e7 || fabs(p.y) > 1e7 || fabs(z) > 1e7)
        return;
    s->sample[s->n++] = (Sample){p, z, 0};
}
static double basis(V d) {
    double r2 = dot(d, d);
    return r2 > 1e-20 ? .5 * r2 * log(r2) : 0;
}
static int order_sample(const void *a, const void *b) {
    double d = ((const Sample *)a)->t - ((const Sample *)b)->t;
    return (d > 0) - (d < 0);
}
static bool solve(double *a, double *b, int n) {
    for (int k = 0; k < n; k++) {
        int i = k;
        for (int j = k + 1; j < n; j++)
            if (fabs(a[j * n + k]) > fabs(a[i * n + k]))
                i = j;
        if (fabs(a[i * n + k]) < 1e-12)
            return false;
        for (int j = k; j < n; j++) {
            double tmp = a[i * n + j];
            a[i * n + j] = a[k * n + j];
            a[k * n + j] = tmp;
        }
        double tmp = b[i];
        b[i] = b[k];
        b[k] = tmp;
        for (int j = k + 1; j < n; j++) {
            double coeff = a[j * n + k] / a[k * n + k];
            for (int t = k; t < n; t++)
                a[j * n + t] -= coeff * a[k * n + t];
            b[j] -= coeff * b[k];
        }
    }
    for (int k = n - 1; k >= 0; k--) {
        for (int j = k + 1; j < n; j++)
            b[k] -= a[k * n + j] * b[j];
        b[k] /= a[k * n + k];
    }
    return true;
}
/* Normalize the horizontal coordinates before solving the thin-plate spline.
   Samples on a single survey line use linear interpolation along that line. */
static void fit_surface(Surface *s) {
    int n = s->n;
    if (n < 2)
        return;
    for (int i = 0; i < n; i++)
        s->center = add(s->center, mul(s->sample[i].p, 1. / n));
    s->scale = 1;
    for (int i = 0; i < n; i++) {
        V d = sub(s->sample[i].p, s->center);
        s->scale = fmax(s->scale, fmax(fabs(d.x), fabs(d.y)));
    }
    double xx = 0, xy0 = 0, yy = 0;
    for (int i = 0; i < n; i++) {
        V q = mul(sub(s->sample[i].p, s->center), 1 / s->scale);
        s->sample[i].p = q;
        xx += q.x * q.x;
        xy0 += q.x * q.y;
        yy += q.y * q.y;
    }
    double mid = (xx + yy) / 2, disc = hypot((xx - yy) / 2, xy0);
    if (n == 2 || mid - disc < 1e-6 * (mid + disc)) {
        s->line = true;
        s->axis = fabs(xy0) > 1e-12 ? unit(v(mid + disc - yy, xy0)) : yy > xx ? v(0, 1) : v(1, 0);
        for (int i = 0; i < n; i++)
            s->sample[i].t = dot(s->sample[i].p, s->axis);
        qsort(s->sample, (size_t)n, sizeof(Sample), order_sample);
        return;
    }
    int m = n + 3;
    size_t bytes = (size_t)m * m * sizeof(double);
    double *matrix = resize(NULL, bytes);
    memset(matrix, 0, bytes);
    for (int i = 0; i < n; i++) {
        V q = s->sample[i].p;
        for (int j = 0; j < n; j++)
            matrix[i * m + j] = basis(sub(q, s->sample[j].p));
        matrix[i * m + i] += 1e-10;
        matrix[i * m + n] = matrix[n * m + i] = 1;
        matrix[i * m + n + 1] = matrix[(n + 1) * m + i] = q.x;
        matrix[i * m + n + 2] = matrix[(n + 2) * m + i] = q.y;
        s->weights[i] = s->sample[i].z;
    }
    s->spline = solve(matrix, s->weights, m);
    free(matrix);
}
static double spline_value(Surface *s, V p) {
    int n = s->n;
    if (!n)
        return 0;
    if (n == 1)
        return s->sample[0].z;
    V q = mul(sub(p, s->center), 1 / s->scale);
    if (s->line) {
        double t = dot(q, s->axis);
        if (t <= s->sample[0].t)
            return s->sample[0].z;
        for (int i = 1; i < n; i++) {
            Sample a = s->sample[i - 1], b = s->sample[i];
            if (t <= b.t)
                return a.z + (b.z - a.z) * (t - a.t) / fmax(1e-12, b.t - a.t);
        }
        return s->sample[n - 1].z;
    }
    double *w = s->weights, z = 0, den = 0;
    if (s->spline)
        z = w[n] + w[n + 1] * q.x + w[n + 2] * q.y;
    for (int i = 0; i < n; i++) {
        V d = sub(q, s->sample[i].p);
        if (s->spline)
            z += w[i] * basis(d);
        else {
            double k = 1 / fmax(1e-15, dot(d, d));
            z += k * s->sample[i].z;
            den += k;
        }
    }
    return s->spline ? z : z / den;
}

Json *site_path(Json *o, bool closed) {
    Json *src = get(o, "pts"), *a = src && src->kind == ARRAY ? copy(src) : node(ARRAY);
    if (!flag(o, "spline") || count(a) < 3)
        return a;
    for (int i = 0; i < 3 && count(a) <= 2048; i++) {
        Json *b = node(ARRAY);
        if (!closed)
            push(b, copy(at(a, 0)));
        int n = count(a);
        for (int j = 0; j < n - (closed ? 0 : 1); j++) {
            V p = xy(at(a, j)), q = xy(at(a, (j + 1) % n));
            push(b, point(add(mul(p, .75), mul(q, .25))));
            push(b, point(add(mul(p, .25), mul(q, .75))));
        }
        if (!closed)
            push(b, copy(at(a, n - 1)));
        drop(a);
        a = b;
    }
    return a;
}
double site_path_length(Json *pts, bool closed) {
    double s = 0;
    for (int i = 1; i < count(pts) + (closed ? 1 : 0); i++)
        s += dist(xy(at(pts, i - 1)), xy(at(pts, i % count(pts))));
    return s;
}
V site_path_at(Json *pts, bool closed, double s, V *dir) {
    int n = count(pts) + (closed ? 1 : 0);
    if (dir)
        *dir = v(1, 0);
    for (int i = 1; i < n; i++) {
        V a = xy(at(pts, i - 1)), d = sub(xy(at(pts, i % count(pts))), a);
        double len = length(d);
        if (s <= len || i + 1 == n) {
            V u = unit(d);
            if (dir)
                *dir = u;
            return add(a, mul(u, clamp(s, 0, len)));
        }
        s -= len;
    }
    return xy(at(pts, 0));
}
double site_project(Json *pts, bool closed, V p, double *s, V *on, int *seg) {
    double best = INFINITY, acc = 0;
    if (s)
        *s = 0;
    if (on)
        *on = xy(at(pts, 0));
    if (seg)
        *seg = -1;
    for (int i = 1; i < count(pts) + (closed ? 1 : 0); i++) {
        V a = xy(at(pts, i - 1)), b = xy(at(pts, i % count(pts))), q = closest(p, a, b);
        V delta = sub(p, q);
        double d = dot(delta, delta);
        if (d < best) {
            best = d;
            if (s)
                *s = acc + dist(a, q);
            if (on)
                *on = q;
            if (seg)
                *seg = i - 1;
        }
        if (s)
            acc += dist(a, b);
    }
    return sqrt(best);
}
static V grid_point(const TerrainField *f, int index) {
    return add(f->box.lo, v(f->dx * (index % (f->nx + 1)), f->dy * (index / (f->nx + 1))));
}
static int grid_index(const TerrainField *f, V p) {
    V rel = sub(p, f->box.lo);
    return (int)clamp(round(rel.x / f->dx), 0, f->nx) +
           (f->nx + 1) * (int)clamp(round(rel.y / f->dy), 0, f->ny);
}
static int nodes(const TerrainField *f) {
    return (f->nx + 1) * (f->ny + 1);
}
static double smooth(double x) {
    x = clamp(x, 0, 1);
    return x * x * (3 - 2 * x);
}
double terrain_value(TerrainField *f, V at0) {
    if (!f)
        return 0;
    V rel = sub(at0, f->box.lo);
    double x = clamp(rel.x / f->dx, 0, f->nx), y = clamp(rel.y / f->dy, 0, f->ny);
    int i = x >= f->nx ? f->nx - 1 : (int)x, j = y >= f->ny ? f->ny - 1 : (int)y;
    double *row = f->z + j * (f->nx + 1) + i, *next = row + f->nx + 1;
    x -= i;
    y -= j;
    return (row[0] * (1 - x) + row[1] * x) * (1 - y) + (next[0] * (1 - x) + next[1] * x) * y;
}
double site_height(TerrainField *f, V at0, double fallback) {
    return f ? terrain_value(f, at0) + f->grade - f->datum : fallback;
}
double landscape_height(TerrainField *f, V q, double grade) {
    if (f && count(f->perimeter) >= 3 && !in_outline(f->perimeter, q)) {
        V on;
        double d = site_project(f->perimeter, true, q, NULL, &on, NULL);
        if (d > 1e-7)
            q = add(on, mul(sub(on, q), .5 / d));
    }
    return site_height(f, q, grade) - TERRAIN_DROP;
}
double terrain_bottom(TerrainField *f, Json *t) {
    return f->low + f->grade - f->datum - TERRAIN_DROP - number(t, "skirt", 24) - 1;
}
static double band_z(const TerrainBand *band, double s) {
    double t = clamp(s / band->ds, 0, band->n);
    int k = t >= band->n ? band->n - 1 : (int)t;
    return band->z[k] + (band->z[k + 1] - band->z[k]) * (t - k);
}
double paving_height(TerrainField *field, Json *paved, V pos, double grade) {
    double raise = number(paved, "raise", 1);
    if (field && is(paved, "shape", "line"))
        for (const TerrainBand *b = field->bands; b; b = b->next) {
            if (!SAME(id(paved), b->id))
                continue;
            double best = INFINITY, before = 0, nearest = 0;
            for (int i = 1; i < b->count; i++) {
                V a = b->points[i - 1], end = b->points[i], q = closest(pos, a, end), d = sub(q, pos);
                double distance = dot(d, d);
                if (distance < best) {
                    best = distance;
                    nearest = before + dist(a, q);
                }
                before += dist(a, end);
            }
            return field->grade + band_z(b, nearest) - field->datum - TERRAIN_DROP + raise;
        }
    return landscape_height(field, pos, grade) + raise;
}
bool terrain_inside(TerrainField *f, V at0) {
    if (!f)
        return false;
    bool yes = false;
    EACH (f->rings, i)
        if (in_outline(at(f->rings, i), at0))
            yes = !yes;
    return yes;
}
void terrain_free(TerrainField *field) {
    if (!field || --field->refs > 0)
        return;
    while (field->bands) {
        TerrainBand *b = field->bands;
        field->bands = b->next;
        free(b->points);
        free(b->id);
        free(b->z);
        free(b);
    }
    drop(field->perimeter);
    free_contours(field->contours);
    drop(field->rings);
    free(field->z);
    free(field);
}
static int number_order(const void *a, const void *b) {
    double x = *(const double *)a, y = *(const double *)b;
    return (x > y) - (x < y);
}

// Readings in the same one-inch cell contribute equally. The first
// location is retained even when several repeated survey lines cross.
static int merge_samples(Sample *pts, int n) {
    if (n < 2)
        return n;
    int cap = 8;
    while (cap < 2 * n)
        cap *= 2;
    int *table = resize(NULL, (size_t)cap * sizeof *table);
    memset(table, 0, (size_t)cap * sizeof *table);
    int used = 0;
    for (int i = 0; i < n; i++) {
        V p = pts[i].p;
        if (!isfinite(p.x + p.y + pts[i].z) || fabs(p.x) > 1e7 || fabs(p.y) > 1e7)
            continue;
        int x = (int)floor(p.x + .5), y = (int)floor(p.y + .5);
        unsigned mask = (unsigned)cap - 1, k = (((unsigned)x * 73856093u) ^ ((unsigned)y * 19349663u)) & mask;
        while (table[k]) {
            Sample *s = pts + (table[k] - 1);
            if (floor(s->p.x + .5) == x && floor(s->p.y + .5) == y) {
                s->t++;
                s->z += (pts[i].z - s->z) / s->t;
                break;
            }
            k = (k + 1) & mask;
        }
        if (!table[k]) {
            pts[used] = pts[i];
            pts[used].t = 1;
            table[k] = ++used;
        }
    }
    free(table);
    return used;
}

/* Survey samples are capped separately for smooth and linear interpolation.
   Subsample the entire survey when either budget is exceeded. */
static int collect_samples(Json *t, Sample *samples, int max) {
    Json *points = get(t, "points"), *lines = get(t, "lines");
    int point_limit = max;
    if (count(lines))
        point_limit -= (int)fmin(max / 4, fmax(8, count(lines) * 2.));
    int n = 0, used = count(points) < point_limit ? count(points) : point_limit;
    for (int i = 0; i < used; i++) {
        int index = used == count(points) ? i : (int)round((count(points) - 1.) * i / (used - 1));
        Json *obj = at(points, index);
        V p = pt(obj, "p");
        double z = num(obj, "z");
        if (fabs(p.x) <= 1e7 && fabs(p.y) <= 1e7 && fabs(z) <= 1e7)
            samples[n++] = (Sample){p, z};
    }
    if (n == max || !count(lines))
        return merge_samples(samples, n);
    double total = 0;
    EACH (lines, i) {
        Json *o = at(lines, i);
        bool closed = flag(o, "closed");
        Json *line = site_path(o, closed);
        total += site_path_length(line, closed);
        drop(line);
    }
    double spacing = fmax(24, total / fmax(8, max - n));
    int cap = 2 * max + 2 * count(lines) + 16, m = 0;
    Sample *line = resize(NULL, (size_t)cap * sizeof *line);
    EACH (lines, i) {
        Json *o = at(lines, i);
        bool closed = flag(o, "closed");
        Json *pts = site_path(o, closed);
        double z = num(o, "z"), d = spacing;
        if (!count(pts) || m >= cap) {
            drop(pts);
            continue;
        }
        line[m++] = (Sample){xy(at(pts, 0)), z};
        for (int j = 1; j < count(pts) + (closed ? 1 : 0); j++) {
            V a = xy(at(pts, j - 1)), b = xy(at(pts, j % count(pts))), delta = sub(b, a);
            double len = length(delta);
            if (len < 1e-6)
                continue;
            while (d < len - .000001 && m < cap) {
                line[m++] = (Sample){add(a, mul(delta, d / len)), z};
                d += spacing;
            }
            d -= len;
        }
        if (!closed && m < cap)
            line[m++] = (Sample){xy(at(pts, count(pts) - 1)), z};
        drop(pts);
    }
    int rem = max - n;
    if (rem > m)
        rem = m;
    for (int i = 0; i < rem; i++)
        samples[n++] = line[(size_t)i * m / rem];
    free(line);
    return merge_samples(samples, n);
}

typedef struct {
    int i[3];
    V c;
    double r2;
} SurveyTriangle;
typedef struct {
    int a, b;
} Pair;
static bool circle_fit(SurveyTriangle *t, const Sample *pts, int i, int j, int k) {
    V a = pts[i].p, b = sub(pts[j].p, a), c = sub(pts[k].p, a);
    double twice = 2 * cross(b, c);
    if (fabs(twice) < 1e-10)
        return false;
    V delta = mul(sub(mul(perp(b), dot(c, c)), mul(perp(c), dot(b, b))), 1 / twice);
    *t = (SurveyTriangle){{i, j, k}, add(a, delta), dot(delta, delta)};
    return true;
}
static int pair_order(const void *a, const void *b) {
    const Pair *x = a, *y = b;
    return x->a != y->a ? x->a - y->a : x->b - y->b;
}
static int unique_edges(Pair *edges, int n) {
    if (n > 3)
        qsort(edges, (size_t)n, sizeof *edges, pair_order);
    int m = 0;
    for (int i = 0; i < n;) {
        int j = i + 1;
        while (j < n && !pair_order(edges + i, edges + j))
            j++;
        if ((j - i) & 1)
            edges[m++] = edges[i];
        i = j;
    }
    return m;
}
static void tri_edges(Pair *edges, SurveyTriangle t) {
    for (int i = 0; i < 3; i++) {
        int a = t.i[i], b = t.i[(i + 1) % 3];
        edges[i] = a < b ? (Pair){a, b} : (Pair){b, a};
    }
}
/* Rasterize each Delaunay triangle directly into the elevation grid.
   Outside the survey hull, interpolate the closest boundary edge. */
static void linear_grid(TerrainField *f, Sample *pts, int n, double fraction, const int *region, int target) {
    if (n < 3)
        return;
    Bounds b = {0};
    for (int i = 0; i < n; i++)
        include(&b, pts[i].p);
    V mid = mul(add(b.lo, b.hi), .5), span = sub(b.hi, b.lo);
    double r = 30 * fmax(1, fmax(span.x, span.y));
    pts[n].p = add(mid, v(-r, -r));
    pts[n + 1].p = add(mid, v(r, -r));
    pts[n + 2].p = add(mid, v(0, r));
    int cap = n * 3 + 16, m = 1;
    SurveyTriangle *tris = resize(NULL, (size_t)cap * sizeof *tris);
    Pair *edges = resize(NULL, (size_t)cap * 3 * sizeof *edges);
    if (!circle_fit(tris, pts, n, n + 1, n + 2))
        goto done;
    for (int i = 0; i < n; i++) {
        int kept = 0, e = 0;
        for (int j = 0; j < m; j++) {
            SurveyTriangle t = tris[j];
            V delta = sub(pts[i].p, t.c);
            if (dot(delta, delta) < t.r2 * (1 + 1e-12)) {
                tri_edges(edges + e, t);
                e += 3;
            } else
                tris[kept++] = t;
        }
        m = kept;
        e = unique_edges(edges, e);
        for (int j = 0; j < e; j++) {
            if (m >= cap)
                goto done;
            if (circle_fit(tris + m, pts, edges[j].a, edges[j].b, i))
                m++;
        }
    }
    double *z = resize(NULL, (size_t)nodes(f) * sizeof *z);
    for (int i = 0; i < nodes(f); i++)
        z[i] = NAN;
    int e = 0;
    for (int j = 0; j < m; j++) {
        SurveyTriangle t = tris[j];
        if (t.i[0] >= n || t.i[1] >= n || t.i[2] >= n)
            continue;
        tri_edges(edges + e, t);
        e += 3;
        Sample u = pts[t.i[0]], w = pts[t.i[1]], q = pts[t.i[2]];
        Bounds box = {0};
        include(&box, u.p);
        include(&box, w.p);
        include(&box, q.p);
        int lo = grid_index(f, box.lo), hi = grid_index(f, box.hi), stride = f->nx + 1;
        V ab = sub(w.p, u.p), ac = sub(q.p, u.p);
        double det = cross(ab, ac);
        for (int y = lo / stride; y <= hi / stride; y++)
            for (int x = lo % stride; x <= hi % stride; x++) {
                int index = y * stride + x;
                V d = sub(grid_point(f, index), u.p);
                double s = cross(d, ac) / det, h = cross(ab, d) / det;
                if (s >= -1e-9 && h >= -1e-9 && s + h <= 1 + 1e-9)
                    z[index] = u.z + (w.z - u.z) * s + (q.z - u.z) * h;
            }
    }
    e = unique_edges(edges, e);
    if (e)
        for (int i = 0; i < nodes(f); i++) {
            if (region && region[i] != target)
                continue;
            if (!isfinite(z[i])) {
                V p = grid_point(f, i);
                double best = INFINITY;
                for (int j = 0; j < e; j++) {
                    Sample a = pts[edges[j].a], c = pts[edges[j].b];
                    V d = sub(c.p, a.p);
                    double t = clamp(dot(sub(p, a.p), d) / fmax(1e-12, dot(d, d)), 0, 1);
                    V delta = sub(add(a.p, mul(d, t)), p);
                    double dist2 = dot(delta, delta);
                    if (dist2 < best) {
                        best = dist2;
                        z[i] = a.z + t * (c.z - a.z);
                    }
                }
            }
            if (isfinite(z[i]))
                f->z[i] += fraction * (z[i] - f->z[i]);
        }
    free(z);
done:
    free(edges);
    free(tris);
}

static void cut_edges(TerrainField *f, Json *pts, uint8_t *cuts) {
    int stride = f->nx + 1;
    for (int i = 1; i < count(pts); i++) {
        V a = sub(xy(at(pts, i - 1)), f->box.lo), b = sub(xy(at(pts, i)), f->box.lo);
        a = v(a.x / f->dx, a.y / f->dy);
        b = v(b.x / f->dx, b.y / f->dy);
        for (int k = 0; k < 2; k++) {
            int nx = k ? f->ny : f->nx, ny = k ? f->nx : f->ny;
            if (fabs(a.y - b.y) > 1e-9) {
                int y0 = (int)clamp(ceil(fmin(a.y, b.y)), 0, ny + 1),
                    y1 = (int)clamp(ceil(fmax(a.y, b.y)), 0, ny + 1);
                for (int j = y0; j < y1; j++) {
                    double t = (j - a.y) / (b.y - a.y), x = a.x + (b.x - a.x) * t;
                    if (x < 0 || x >= nx)
                        continue;
                    int index = k ? ((int)x) * stride + j : j * stride + (int)x;
                    cuts[index] |= (uint8_t)(1 << k);
                }
            }
            a = v(a.y, a.x);
            b = v(b.y, b.x);
        }
    }
}
static double sample_side(Json *line, V q) {
    V on;
    int seg;
    site_project(line, false, q, NULL, &on, &seg);
    if (seg < 0)
        return 0;
    return cross(sub(xy(at(line, seg + 1)), xy(at(line, seg))), sub(q, on));
}
static void break_field(TerrainField *f, Json *breaks, Sample *samples, int n, Sample *dense, int m,
                        double fraction) {
    if (!count(breaks) || n < 2)
        return;
    int stride = f->nx + 1, total = nodes(f);
    uint8_t *cuts = resize(NULL, (size_t)total);
    int *region = resize(NULL, (size_t)total * sizeof *region),
        *queue = resize(NULL, (size_t)total * sizeof *queue);
    memset(cuts, 0, (size_t)total);
    memset(region, 0, (size_t)total * sizeof *region);
    EACH (breaks, i)
        cut_edges(f, at(breaks, i), cuts);
    int groups = 0;
    for (int j = 0; j < total; j++)
        if (!region[j]) {
            int last = 1;
            queue[0] = j;
            region[j] = ++groups;
            for (int k = 0; k < last; k++) {
                int q = queue[k];
                int next[] = {q + 1, q + stride, q - 1, q - stride};
                bool open[] = {q % stride < f->nx && !(cuts[q] & 1), q / stride < f->ny && !(cuts[q] & 2),
                               q % stride > 0 && !(cuts[q - 1] & 1), q >= stride && !(cuts[q - stride] & 2)};
                for (int side = 0; side < 4; side++)
                    if (open[side] && !region[next[side]]) {
                        region[next[side]] = groups;
                        queue[last++] = next[side];
                    }
            }
        }
    free(queue);
    free(cuts);
    Sample *chosen = m ? resize(NULL, ((size_t)m + 3) * sizeof *chosen) : NULL;
    if (groups > 1) {
        int *by_index = resize(NULL, ((size_t)groups + 1) * sizeof *by_index);
        memset(by_index, 0, ((size_t)groups + 1) * sizeof *by_index);
        Surface *local = resize(NULL, ((size_t)n + 1) * sizeof *local);
        memset(local, 0, ((size_t)n + 1) * sizeof *local);
        int fitted = 0;
        for (int i = 0; i < n; i++) {
            int *slot = by_index + region[grid_index(f, samples[i].p)];
            if (!*slot)
                *slot = ++fitted;
            sample_at(local + *slot, samples[i].p, samples[i].z);
        }
        for (int i = 1; i <= fitted; i++)
            fit_surface(local + i);
        for (int i = 0; i < total; i++) {
            int k = by_index[region[i]];
            if (k)
                f->z[i] = spline_value(local + k, grid_point(f, i));
        }
        // A contour or retaining wall can isolate a whole region. Refitting
        // linear data there prevents triangles from spanning the break.
        for (int k = 1; m && k <= groups; k++) {
            if (!by_index[k])
                continue;
            int picked = 0;
            for (int j = 0; j < m; j++)
                if (region[grid_index(f, dense[j].p)] == k)
                    chosen[picked++] = dense[j];
            linear_grid(f, chosen, picked, fraction, region, k);
        }
        free(local);
        free(by_index);
    }
    /* A short break that ends inside the terrain affects its neighborhood
       without forcing the whole property into two independent surfaces. */
    EACH (breaks, k) {
        Json *line = at(breaks, k);
        double len = site_path_length(line, false);
        if (len < 1 || k >= 64)
            continue;
        V dir, mid = site_path_at(line, false, len * .5, &dir), off = mul(perp(dir), 1.5 * fmax(f->dx, f->dy));
        if (region[grid_index(f, add(mid, off))] != region[grid_index(f, sub(mid, off))])
            continue;
        Surface local[2] = {0};
        for (int i = 0; i < n; i++) {
            V q = samples[i].p;
            double sign = sample_side(line, q);
            if (sign >= 0)
                sample_at(local, q, samples[i].z);
            if (sign <= 0)
                sample_at(local + 1, q, samples[i].z);
        }
        fit_surface(local);
        fit_surface(local + 1);
        double reach = fmax(120, len * .5), blend = clamp(len / 4, 12, 120);
        TerrainField graded = *f;
        graded.z = resize(NULL, (size_t)total * sizeof *graded.z);
        int *sides = resize(NULL, (size_t)total * sizeof *sides);
        double *weights = resize(NULL, (size_t)total * sizeof *weights);
        Bounds extent = {0};
        EACH (line, j)
            include(&extent, xy(at(line, j)));
        bool used[2] = {false, false};
        for (int i = 0; i < total; i++) {
            sides[i] = -1;
            V q = grid_point(f, i), on;
            if (q.x < extent.lo.x - reach || q.y < extent.lo.y - reach || q.x > extent.hi.x + reach ||
                q.y > extent.hi.y + reach)
                continue;
            int seg;
            double s;
            double d = site_project(line, false, q, &s, &on, &seg);
            if (d >= reach || s <= 0 || s >= len || seg < 0)
                continue;
            double w = smooth(fmin(s, len - s) / blend) * (1 - smooth(2 * d / reach - 1));
            int side = cross(sub(xy(at(line, seg + 1)), xy(at(line, seg))), sub(q, on)) < 0;
            if (local[side].n) {
                sides[i] = side;
                used[side] = true;
                weights[i] = w;
                graded.z[i] = spline_value(local + side, q);
            }
        }
        for (int side = 0; m && side < 2; side++) {
            if (!used[side])
                continue;
            int picked = 0;
            for (int j = 0; j < m; j++) {
                double sign = sample_side(line, dense[j].p);
                if (side ? sign <= 0 : sign >= 0)
                    chosen[picked++] = dense[j];
            }
            linear_grid(&graded, chosen, picked, fraction, sides, side);
        }
        for (int i = 0; i < total; i++)
            if (sides[i] >= 0)
                f->z[i] += weights[i] * (graded.z[i] - f->z[i]);
        free(graded.z);
        free(sides);
        free(weights);
    }
    free(chosen);
    free(region);
}
static Json *rings_for(Json *p, Json *t) {
    Json *breaks = node(ARRAY);
    Json *sets[] = {get(t, "breaks"), get(p, "terrainWalls")};
    for (int k = 0; k < 2; k++)
        EACH (sets[k], i) {
            Json *o = at(sets[k], i);
            if ((!k || is(o, "kind", "retaining")) && count(get(o, "pts")) >= 2)
                push(breaks, site_path(o, false));
        }
    return breaks;
}
static void survey_grid(TerrainField *f, Json *p, Json *t) {
    Sample samples[MAX_SAMPLES];
    int n = collect_samples(t, samples, MAX_SAMPLES);
    Surface s = {0};
    for (int i = 0; i < n; i++)
        sample_at(&s, samples[i].p, samples[i].z);
    fit_surface(&s);
    for (int i = 0; i < nodes(f); i++)
        f->z[i] = spline_value(&s, grid_point(f, i));
    double fraction = is(t, "smoothing", "linear")   ? 1
                      : is(t, "smoothing", "low")    ? .8
                      : is(t, "smoothing", "medium") ? .5
                                                     : 0;
    Sample *dense = NULL;
    int m = 0;
    if (fraction > 0) {
        dense = resize(NULL, 6003 * sizeof *dense);
        m = collect_samples(t, dense, 6000);
        linear_grid(f, dense, m, fraction, NULL, 0);
    }
    Json *breaks = rings_for(p, t);
    break_field(f, breaks, samples, n, dense, m, fraction);
    free(dense);
    drop(breaks);
    Json *lines = get(t, "lines");
    EACH (lines, i) {
        Json *l = at(lines, i);
        if (!flag(l, "closed"))
            continue;
        Json *ring = site_path(l, true);
        for (int j = 0; j < nodes(f); j++)
            if (in_outline(ring, grid_point(f, j)))
                f->z[j] = num(l, "z");
        drop(ring);
    }
}
static Json *modifier_ring(Json *o) {
    if (!get(o, "c") || num(o, "r") <= 0)
        return site_path(o, true);
    Json *ring = node(ARRAY);
    for (int i = 0; i < 48; i++)
        push(ring, point(add(pt(o, "c"), rotate(v(num(o, "r"), 0), 2 * PI * i / 48))));
    return ring;
}
static void modifier(TerrainField *f, Json *o) {
    bool flat = is(o, "kind", "flat"), hill = is(o, "kind", "hill") || is(o, "kind", "valley");
    bool circular = get(o, "c") && num(o, "r") > 0;
    V center = pt(o, "c");
    double radius = num(o, "r");
    Json *ring = modifier_ring(o);
    if (count(ring) < 3) {
        drop(ring);
        return;
    }
    Bounds b = {0};
    EACH (ring, i)
        include(&b, xy(at(ring, i)));
    double depth = radius;
    if (!circular) {
        int size = count(ring);
        V *q = resize(NULL, (size_t)size * sizeof *q);
        EACH (ring, i)
            q[i] = xy(at(ring, i));
        center = polygon_label(q, size, ring_area(q, size));
        depth = site_project(ring, true, center, NULL, NULL, NULL);
        V cell = mul(sub(b.hi, b.lo), 1. / 14);
        for (int i = 0; i <= 14; i++)
            for (int j = 0; j <= 14; j++) {
                V pos = add(b.lo, v(i * cell.x, j * cell.y));
                if (inside(pos, q, size))
                    depth = fmax(depth, site_project(ring, true, pos, NULL, NULL, NULL));
            }
        free(q);
    }
    if (depth <= 1e-9) {
        drop(ring);
        return;
    }
    double *inner = resize(NULL, (size_t)nodes(f) * sizeof *inner);
    double sum = 0;
    int n = 0;
    for (int i = 0; i < nodes(f); i++) {
        V q = grid_point(f, i);
        double d = 0;
        if (q.x >= b.lo.x && q.x <= b.hi.x && q.y >= b.lo.y && q.y <= b.hi.y)
            d = circular              ? radius - dist(center, q)
                : in_outline(ring, q) ? site_project(ring, true, q, NULL, NULL, NULL)
                                      : 0;
        inner[i] = d;
        if (d > 0) {
            sum += f->z[i];
            n++;
        }
    }
    double height = fabs(num(o, "height")) * (is(o, "kind", "valley") || is(o, "kind", "lowered") ? -1 : 1);
    double level = number(o, "elevation", n ? sum / n : terrain_value(f, center)),
           band = fmin(depth, fmax(18, depth * .35));
    for (int i = 0; i < nodes(f); i++)
        if (inner[i] > 0) {
            double w = hill ? (1 - cos(PI * fmin(1, inner[i] / depth))) * .5 : smooth(inner[i] / band);
            f->z[i] += (flat ? level - f->z[i] : height) * w;
        }
    free(inner);
    drop(ring);
}
static void grade_path(TerrainField *f, Json *o) {
    Json *line = site_path(o, false);
    double len = site_path_length(line, false);
    if (len < 1) {
        drop(line);
        return;
    }
    double width = num(o, "width") + (flag(o, "curb") ? 0 : 6), half = width * .5;
    double margin = clamp(num(o, "width") * .3, 18, 60);
    double ideal = clamp(fmin(f->dx, f->dy) * .5, 6, 24);
    int n = (int)clamp(ceil(len / ideal), 1, 8192);
    double ds = len / n;
    double *prefix = resize(NULL, ((size_t)n + 2) * sizeof *prefix),
           *height = resize(NULL, ((size_t)n + 1) * sizeof *height);
    prefix[0] = 0;
    for (int i = 0; i <= n; i++)
        prefix[i + 1] = prefix[i] + terrain_value(f, site_path_at(line, false, ds * i, NULL));
    int radius = (int)clamp(round(half / ds), 1, n);
    for (int i = 0; i <= n; i++) {
        int lo = i < radius ? 0 : i - radius, hi = i + radius > n ? n : i + radius;
        height[i] = (prefix[hi + 1] - prefix[lo]) / (hi + 1 - lo);
    }
    TerrainBand band = {.n = n, .z = height, .ds = ds, .count = count(line)};
    Bounds box = {0};
    EACH (line, j)
        include(&box, xy(at(line, j)));
    V buffer = v(half + margin, half + margin);
    box.lo = sub(box.lo, buffer);
    box.hi = add(box.hi, buffer);
    for (int i = 0; i < nodes(f); i++) {
        V q = grid_point(f, i);
        if (q.x < box.lo.x || q.y < box.lo.y || q.x > box.hi.x || q.y > box.hi.y)
            continue;
        double s, d = site_project(line, false, q, &s, NULL, NULL);
        if (d > half + margin)
            continue;
        double target = band_z(&band, s);
        f->z[i] += (target - f->z[i]) * (1 - smooth((d - half) / margin));
    }
    free(prefix);
    // Bound the retained profile and centerline data to 8 MiB per field.
    int cost = n + 1 + band.count * 2 + 16;
    if (cost <= 1048576 - f->band_samples) {
        f->band_samples += cost;
        size_t size = strlen(id(o)) + 1;
        band.id = memcpy(resize(NULL, size), id(o), size);
        band.points = resize(NULL, (size_t)band.count * sizeof *band.points);
        EACH (line, j)
            band.points[j] = xy(at(line, j));
        band.next = f->bands;
        f->bands = resize(NULL, sizeof band);
        *f->bands = band;
    } else
        free(height);
    drop(line);
}
static void building_pad(TerrainField *f, Json *t, Json *homes) {
    double total = 0;
    int samples = 0;
    EACH (homes, j) {
        Json *pts = at(homes, j);
        EACH (pts, i) {
            V a = xy(at(pts, i)), b = xy(at(pts, (i + 1) % count(pts)));
            int steps = (int)clamp(ceil(dist(a, b) / 24), 1, 4096);
            for (int k = 0; k < steps; k++) {
                total += terrain_value(f, add(a, mul(sub(b, a), (double)k / steps)));
                samples++;
            }
        }
    }
    f->reference = mul(add(f->box.lo, f->box.hi), .5);
    if (!samples && count(f->perimeter) >= 3) {
        int n = count(f->perimeter);
        V *q = resize(NULL, (size_t)n * sizeof *q);
        for (int i = 0; i < n; i++)
            q[i] = xy(at(f->perimeter, i));
        f->reference = polygon_label(q, n, ring_area(q, n));
        free(q);
    }
    f->datum = samples ? total / samples : terrain_value(f, f->reference);
    if (is(t, "elevationMode", "reference") && get(get(t, "refPoint"), "x")) {
        f->reference = pt(t, "refPoint");
        f->datum = terrain_value(f, f->reference);
    } else if (is(t, "elevationMode", "contour0"))
        f->datum = 0;
    else if (is(t, "elevationMode", "pad"))
        f->datum = number(t, "datum", f->datum);
    else if (samples) {
        double best = INFINITY;
        EACH (homes, i) {
            Json *ring = at(homes, i);
            EACH (ring, j) {
                V q = xy(at(ring, j));
                double d = fabs(terrain_value(f, q) - f->datum);
                if (d < best) {
                    best = d;
                    f->reference = q;
                }
            }
        }
    }
    if (!option(t, "pad", true) || !count(homes))
        return;
    double margin = number(t, "padMargin", 60);
    for (int i = 0; i < nodes(f); i++) {
        V q = grid_point(f, i);
        double d = INFINITY;
        EACH (homes, j) {
            Json *ring = at(homes, j);
            if (in_outline(ring, q)) {
                d = 0;
                break;
            }
            d = fmin(d, site_project(ring, true, q, NULL, NULL, NULL));
        }
        f->z[i] = f->datum + (f->z[i] - f->datum) * smooth((d - margin) / 96);
    }
}

static Json *terrain_rings(TerrainField *f, Json *p, Json *t, Json *homes) {
    Json *outer = node(ARRAY), *holes = node(ARRAY), *mods = get(t, "modifiers");
    push(outer, copy(f->perimeter));
    if (option(t, "clipBuilding", true))
        EACH (homes, i)
            push(holes, copy(at(homes, i)));
    EACH (mods, i)
        if (is(at(mods, i), "kind", "hole"))
            push(holes, modifier_ring(at(mods, i)));
    Json *paved = get(p, "paved");
    EACH (paved, i)
        if (is(at(paved, i), "kind", "pond"))
            push(holes, site_path(at(paved, i), true));
    Json *result = count(holes) ? shape_boolean(outer, holes, SHAPE_DIFFERENCE) : NULL;
    if (!result)
        result = copy(outer);
    drop(outer);
    drop(holes);
    return result;
}
TerrainField *terrain_compute(Json *p) {
    Json *t = get(p, "terrain");
    Bounds b = site_bounds(p);
    V size = sub(b.hi, b.lo);
    if (!b.valid || size.x < 1 || size.y < 1 || !isfinite(size.x + size.y))
        return NULL;
    TerrainField *f = resize(NULL, sizeof *f);
    *f = (TerrainField){.box = b, .refs = 1};
    Json *per = get(t, "perimeter");
    f->perimeter = count(per) >= 3 ? copy(per) : box_ring(b);
    double target = is(t, "quality", "custom") ? clamp(number(t, "triangles", 32000) * .5, 100, 62000)
                    : is(t, "quality", "low")  ? 6000
                    : is(t, "quality", "high") ? 36000
                                               : 16000;
    double step = fmax(fmax(6, fmax(size.x, size.y) / 250), sqrt(size.x * size.y / target));
    f->nx = (int)clamp(ceil(size.x / step - 1e-9), 1, 250);
    f->ny = (int)clamp(ceil(size.y / step - 1e-9), 1, 250);
    f->dx = f->dy = step;
    V margin = mul(sub(v(step * f->nx, step * f->ny), size), .5);
    f->box.lo = sub(b.lo, margin);
    f->box.hi = add(b.hi, margin);
    f->z = resize(NULL, (size_t)nodes(f) * sizeof *f->z);
    f->grade = number(settings(p), "grade", number(get(p, "foundation"), "grade", -12));
    if (is(t, "elevationMode", "reference") || is(t, "elevationMode", "contour0"))
        f->grade = number(t, "surfaceAt", f->grade);
    survey_grid(f, p, t);
    Json *mods = get(t, "modifiers");
    for (int pass = 0; pass < 2; pass++)
        EACH (mods, i) {
            Json *m = at(mods, i);
            if (!is(m, "kind", "hole") && is(m, "kind", "flat") == pass)
                modifier(f, m);
        }
    Json *homes = site_footprints(p);
    building_pad(f, t, homes);
    Json *paved = get(p, "paved");
    EACH (paved, i) {
        Json *o = at(paved, i);
        if (is(o, "shape", "line") && (is(o, "kind", "driveway") || is(o, "kind", "sidewalk")))
            grade_path(f, o);
    }
    f->rings = terrain_rings(f, p, t, homes);
    drop(homes);
    f->low = INFINITY;
    f->high = -INFINITY;
    double low = INFINITY, high = -INFINITY;
    for (int i = 0; i < nodes(f); i++) {
        f->z[i] = clamp(f->z[i], -1e7, 1e7);
        low = fmin(low, f->z[i]);
        high = fmax(high, f->z[i]);
        if (!in_outline(f->perimeter, grid_point(f, i)))
            continue;
        f->low = fmin(f->low, f->z[i]);
        f->high = fmax(f->high, f->z[i]);
    }
    if (!isfinite(f->low)) {
        f->low = low;
        f->high = high;
    }
    return f;
}

/* Each horizontal band ends at the next grid row or polygon vertex. The
   active edges are ordered through the whole band, even for nested holes.
   Clip their trapezoids to cells to preserve small and concave boundaries. */
typedef struct {
    double x0, x1;
} ScanEdge;
static int scan_order(const void *a, const void *b) {
    const ScanEdge *p = a, *q = b;
    double x = p->x0 + p->x1, y = q->x0 + q->x1;
    return (x > y) - (x < y);
}
static int slice_x(V *in, int n, V *out, double x, bool right) {
    int m = 0;
    for (int j = 0; j < n; j++) {
        V a = in[j], b = in[(j + 1) % n];
        bool u = right ? a.x >= x : a.x <= x, v0 = right ? b.x >= x : b.x <= x;
        if (u)
            out[m++] = a;
        if (u != v0)
            out[m++] = v(x, a.y + (x - a.x) * (b.y - a.y) / (b.x - a.x));
    }
    return m;
}
void terrain_triangles(TerrainField *field, Json *rings, GroundTriangle visit, void *context) {
    if (!rings || !count(rings) || !visit)
        return;
    int n = 0;
    EACH (rings, i) {
        if (count(at(rings, i)) > 8192 - n)
            return;
        n += count(at(rings, i));
    }
    if (n < 3)
        return;
    double *cuts = resize(NULL, ((size_t)n + 252) * sizeof *cuts);
    ScanEdge *edges = resize(NULL, (size_t)n * sizeof *edges);
    int m = 0;
    Bounds box = {0};
    EACH (rings, i) {
        Json *ring = at(rings, i);
        EACH (ring, j) {
            V q = xy(at(ring, j));
            cuts[m++] = q.y;
            include(&box, q);
        }
    }
    if (field)
        for (int i = 0; i <= field->ny; i++) {
            double y = field->box.lo.y + i * field->dy;
            if (y > box.lo.y && y < box.hi.y)
                cuts[m++] = y;
        }
    qsort(cuts, (size_t)m, sizeof *cuts, number_order);
    int emitted = 0;
    for (int i = 1; i < m && emitted < 1500000; i++) {
        double y0 = cuts[i - 1], y1 = cuts[i], mid = (y0 + y1) * .5;
        if (y1 - y0 < 1e-8)
            continue;
        int e = 0;
        EACH (rings, k) {
            Json *r = at(rings, k);
            EACH (r, j) {
                V a = xy(at(r, j)), b = xy(at(r, (j + 1) % count(r)));
                if ((a.y > mid) == (b.y > mid))
                    continue;
                double slope = (b.x - a.x) / (b.y - a.y);
                edges[e++] = (ScanEdge){a.x + (y0 - a.y) * slope, a.x + (y1 - a.y) * slope};
            }
        }
        qsort(edges, (size_t)e, sizeof *edges, scan_order);
        for (int j = 0; j + 1 < e; j += 2) {
            ScanEdge a = edges[j], b = edges[j + 1];
            V q[] = {v(a.x0, y0), v(b.x0, y0), v(b.x1, y1), v(a.x1, y1)};
            double low = fmin(a.x0, a.x1), high = fmax(b.x0, b.x1);
            int k = field ? (int)clamp(floor((low - field->box.lo.x) / field->dx) + 1, 0, field->nx + 1) : 0;
            while (low < high - 1e-8) {
                double x = field && k <= field->nx ? fmin(high, field->box.lo.x + k * field->dx) : high;
                k++;
                if (x <= low)
                    continue;
                V tmp[10], out[10];
                int count0 = slice_x(q, 4, tmp, low, true);
                int size = slice_x(tmp, count0, out, x, false);
                for (int l = 1; l + 1 < size; l++) {
                    if (fabs(cross(sub(out[l], out[0]), sub(out[l + 1], out[0]))) < 1e-8)
                        continue;
                    visit(context, out[0], out[l], out[l + 1]);
                    emitted++;
                }
                low = x;
            }
        }
    }
    free(edges);
    free(cuts);
}
typedef struct {
    TerrainField *field;
    Scene *scene;
    uint32_t rgb;
} Ground;
static void terrain_face(void *ctx, V a, V b, V c) {
    Ground *g = ctx;
    V q[] = {a, b, c};
    V3 points[3];
    for (int i = 0; i < 3; i++)
        points[i] = (V3){q[i].x, site_height(g->field, q[i], 0) - TERRAIN_DROP, q[i].y};
    g->scene->triangle(g->scene->user, points[0], points[2], points[1], g->rgb);
}
typedef struct {
    Contour visit;
    void *context;
} ContourVisitor;
static void contour_segments(void *ctx, const V *q, int n, double z, bool primary) {
    ContourVisitor *v0 = ctx;
    for (int i = 1; i < n; i++)
        v0->visit(v0->context, q[i - 1], q[i], z, primary);
}
void terrain_mesh(Json *p, Scene *scene, Contour contour, void *context) {
    TerrainField *f = scene ? scene->ground : NULL;
    bool own = !f;
    if (!f)
        f = terrain_field(p);
    if (!f)
        return;
    Json *t = get(p, "terrain");
    if (scene) {
        Ground g = {f, scene, surface_finish(scene, t, "surface", text(t, "material"), 0x93a66c)};
        terrain_triangles(f, f->rings, terrain_face, &g);
    }
    if (contour) {
        ContourVisitor visitor = {contour, context};
        terrain_contours(f, t, units(p), contour_segments, &visitor);
    }
    if (own)
        terrain_free(f);
}
void terrain_skirt(Scene *s) {
    TerrainField *f = s->ground;
    Json *t = get(s->plan, "terrain");
    double depth = number(t, "skirt", 24);
    if (!f || depth <= 0)
        return;
    bool follow = is(t, "skirtMode", "follow");
    uint32_t rgb = surface_finish(s, t, "skirt", text(t, "skirtMaterial"), 0x866643);
    double bottom = f->low + f->grade - f->datum - TERRAIN_DROP - depth;
    EACH (f->rings, i) {
        Json *r = at(f->rings, i);
        EACH (r, j) {
            V a = xy(at(r, j)), b = xy(at(r, (j + 1) % count(r)));
            int steps = (int)clamp(ceil(dist(a, b) / fmin(f->dx, f->dy)), 1, 512);
            V3 last = {0}, below = {0};
            for (int k = 0; k <= steps; k++) {
                V q = add(a, mul(sub(b, a), (double)k / steps));
                V3 top = {q.x, site_height(f, q, 0) - TERRAIN_DROP, q.y},
                   base = {q.x, follow ? top.y - depth : bottom, q.y};
                if (k) {
                    s->triangle(s->user, last, top, base, rgb);
                    s->triangle(s->user, last, base, below, rgb);
                }
                last = top;
                below = base;
            }
        }
    }
}
