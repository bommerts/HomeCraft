#include "desktop.h"
#include <float.h>

/* The same parallel projection gives a shadow outline on paper and the
   height of the nearest sunlit surface above every point in a 3D view. */
typedef struct {
    SunMap *map;
    Bounds bounds;
} Raster;
static V project_sun(const SunMap *m, V3 q) {
    return sub(v(q.x, q.z), mul(m->offset, fmax(0, q.y - m->grade)));
}
static void ignore_glass(void *arg, V3 a, V3 b, V3 c, uint32_t rgb) {
    (void)arg;
    (void)a;
    (void)b;
    (void)c;
    (void)rgb;
}
static void shadow_triangle(void *data, V3 a, V3 b, V3 c, uint32_t rgb) {
    (void)rgb;
    Raster *r = data;
    SunMap *m = r->map;
    if (fmax(a.y, fmax(b.y, c.y)) <= m->grade + .01)
        return;
    V p[3] = {project_sun(m, a), project_sun(m, b), project_sun(m, c)};
    double h[] = {a.y, b.y, c.y};
    for (int i = 0; i < 3; i++)
        if (!isfinite(p[i].x) || !isfinite(p[i].y) || fabs(p[i].x) > 1e9 || fabs(p[i].y) > 1e9 ||
            !isfinite(h[i]))
            return;
    if (!m->height_map) {
        for (int i = 0; i < 3; i++)
            include(&r->bounds, p[i]);
        return;
    }
    for (int i = 0; i < 3; i++)
        p[i] = sub(mul(sub(p[i], m->origin), 1 / m->cell), v(.5, .5));
    V u = sub(p[1], p[0]), w = sub(p[2], p[0]);
    double det = cross(u, w);
    if (fabs(det) < 1e-9)
        return;
    double dx = ((h[1] - h[0]) * w.y - (h[2] - h[0]) * u.y) / det;
    double dy = (u.x * (h[2] - h[0]) - w.x * (h[1] - h[0])) / det;
    int start = (int)clamp(ceil(fmin(p[0].y, fmin(p[1].y, p[2].y))), 0, m->height - 1);
    int end = (int)clamp(floor(fmax(p[0].y, fmax(p[1].y, p[2].y))), 0, m->height - 1);
    for (int y = start; y <= end; y++) {
        double lo = DBL_MAX, hi = -DBL_MAX;
        for (int i = 0; i < 3; i++) {
            V q = p[i], z = p[(i + 1) % 3];
            if ((q.y > y) == (z.y > y))
                continue;
            double x = q.x + (y - q.y) * (z.x - q.x) / (z.y - q.y);
            lo = fmin(lo, x);
            hi = fmax(hi, x);
        }
        if (lo > hi)
            continue;
        int left = (int)clamp(ceil(lo), 0, m->width - 1), right = (int)clamp(floor(hi), 0, m->width - 1);
        double h0 = h[0] + (left - p[0].x) * dx + (y - p[0].y) * dy;
        float *row = m->height_map + (size_t)y * m->width;
        for (int x = left; x <= right; x++, h0 += dx)
            if (h0 > row[x])
                row[x] = (float)h0;
    }
}
bool sun_map(Json *p, Json *camera, V3 direction, bool plan_only, SunMap *out) {
    *out = (SunMap){0};
    if (direction.y <= sin((plan_only ? 3 : 1) * PI / 180))
        return false;
    out->offset = v(direction.x / direction.y, direction.z / direction.y);
    out->grade = grade_height(p);
    Raster raster = {.map = out};
    Scene scene = {.lib = app.lib,
                   .plan = p,
                   .triangle = shadow_triangle,
                   .user = &raster,
                   .ceilings = !plan_only && is(camera, "view", "camera"),
                   .glass = ignore_glass,
                   .skip_terrain = true};
    if (camera && get(camera, "position")) {
        scene.camera = camera_xz(camera, "position");
        scene.camera_known = true;
    }
    build_view(&scene, camera);
    if (!raster.bounds.valid)
        return false;
    V size = sub(raster.bounds.hi, raster.bounds.lo);
    double cell = plan_only ? 2 : fmax(.25, fmax(size.x, size.y) / 1800);
    while ((ceil(size.x / cell) + 4) * (ceil(size.y / cell) + 4) > 4000000 ||
           fmax(size.x, size.y) / cell > 16384)
        cell *= 1.5;
    out->origin = sub(raster.bounds.lo, v(2 * cell, 2 * cell));
    out->cell = cell;
    out->width = (int)ceil(size.x / cell) + 4;
    out->height = (int)ceil(size.y / cell) + 4;
    int n = out->width * out->height;
    out->height_map = resize(NULL, sizeof(float) * (size_t)n);
    for (int i = 0; i < n; i++)
        out->height_map[i] = -FLT_MAX;
    build_view(&scene, camera);
    return true;
}
void sun_map_drop(SunMap *m) {
    free(m->height_map);
    *m = (SunMap){0};
}
double sun_visibility(const SunMap *m, V3 point) {
    if (!m || !m->height_map)
        return 1;
    V p = mul(sub(project_sun(m, point), m->origin), 1 / m->cell);
    if (p.x < .5 || p.y < .5 || p.x >= m->width - .5 || p.y >= m->height - .5)
        return 1;
    int x = (int)(p.x - .5), y = (int)(p.y - .5);
    double u = p.x - .5 - x, v0 = p.y - .5 - y, threshold = point.y + fmax(.35, m->cell * 1.45);
    float *h = m->height_map + (size_t)y * m->width + x;
    return (1 - v0) * ((1 - u) * (h[0] <= threshold) + u * (h[1] <= threshold)) +
           v0 * ((1 - u) * (h[m->width] <= threshold) + u * (h[m->width + 1] <= threshold));
}

static void close_grid(unsigned char *mask, const SunMap *m) {
    int w = m->width, h = m->height;
    for (int i = 0; i < w * h; i++)
        mask[i] = (unsigned char)(m->height_map[i] > m->grade);
    for (int y = 1; y < h - 1; y++)
        for (int i = y * w + 1; i < (y + 1) * w - 1; i++)
            if ((mask[i] | mask[i - 1] | mask[i + 1] | mask[i - w] | mask[i + w]) & 1)
                mask[i] |= 2;
    for (int y = 1; y < h - 1; y++)
        for (int i = y * w + 1; i < (y + 1) * w - 1; i++)
            if ((mask[i] & mask[i - 1] & mask[i + 1] & mask[i - w] & mask[i + w]) & 2)
                mask[i] |= 1;
}
/* Keep the two most distant endpoints, then simplify each open half. */
static int simplify_loop(V *q, int n, double tolerance) {
    if (n < 5)
        return n;
    int farthest = 1;
    for (int i = 2; i < n; i++)
        if (dist(q[0], q[i]) > dist(q[0], q[farthest]))
            farthest = i;
    typedef struct {
        int a, b;
    } Span;
    Span *work = resize(NULL, (size_t)(n + 1) * sizeof(Span));
    unsigned char *keep = calloc((size_t)n, 1);
    if (!keep) {
        free(work);
        return n;
    }
    keep[0] = keep[farthest] = 1;
    int open = 0;
    work[open++] = (Span){0, farthest};
    work[open++] = (Span){farthest, n};
    while (open) {
        Span s = work[--open];
        V a = q[s.a], b = q[s.b % n], axis = unit(sub(b, a));
        int best = -1;
        double score = tolerance;
        for (int i = s.a + 1; i < s.b; i++) {
            double d = fabs(cross(sub(q[i], a), axis));
            if (d > score) {
                score = d;
                best = i;
            }
        }
        if (best < 0)
            continue;
        keep[best] = 1;
        work[open++] = (Span){s.a, best};
        work[open++] = (Span){best, s.b};
    }
    int count0 = 0;
    for (int i = 0; i < n; i++)
        if (keep[i])
            q[count0++] = q[i];
    free(keep);
    free(work);
    return count0;
}
static Json *outlines(const SunMap *m) {
    int w = m->width, h = m->height, n = w * h;
    unsigned char *mask = calloc((size_t)n, 1), *edges = calloc((size_t)n, 1);
    if (!mask || !edges) {
        free(mask);
        free(edges);
        return NULL;
    }
    close_grid(mask, m);
    for (int y = 1; y < h - 1; y++)
        for (int i = y * w + 1; i < (y + 1) * w - 1; i++) {
            if (!(mask[i] & 1))
                continue;
            if (!(mask[i - w] & 1))
                edges[i] |= 1;
            if (!(mask[i + 1] & 1))
                edges[i + 1] |= 2;
            if (!(mask[i + w] & 1))
                edges[i + w + 1] |= 4;
            if (!(mask[i - 1] & 1))
                edges[i + w] |= 8;
        }
    free(mask);
    int offsets[] = {1, w, -1, -w}, total = 0, cap = 0;
    V *q = NULL;
    Json *loops = node(ARRAY);
    for (int i = 0; i < n; i++)
        while (edges[i]) {
            int dir = 0, pos = i, prev = -1, count0 = 0;
            do {
                if (pos < 0 || pos >= n || !edges[pos] || count0 >= 65536)
                    goto too_large;
                int order[] = {(dir + 1) % 4, dir, (dir + 3) % 4, (dir + 2) % 4};
                for (int k = 0; k < 4; k++)
                    if (edges[pos] & (1 << order[k])) {
                        dir = order[k];
                        break;
                    }
                edges[pos] &= (unsigned char)~(1 << dir);
                if (prev != dir) {
                    if (count0 == cap) {
                        cap = cap ? cap * 2 : 128;
                        q = resize(q, sizeof(V) * (size_t)cap);
                    }
                    q[count0++] = add(m->origin, mul(v(pos % w, pos / w), m->cell));
                }
                prev = dir;
                pos += offsets[dir];
            } while (pos != i);
            if (count0 < 3 || ring_area(q, count0) < m->cell * m->cell * 4)
                continue;
            count0 = simplify_loop(q, count0, m->cell * .8);
            if (count0 < 3)
                continue;
            if ((total += count0) > 16384)
                goto too_large;
            for (int j = 0; j < count0; j++) {
                q[j].x = round(q[j].x * 100) / 100;
                q[j].y = round(q[j].y * 100) / 100;
            }
            Json *ring = push(loops, node(ARRAY));
            for (int j = 0; j < count0; j++)
                push(ring, point(q[j]));
        }
    free(q);
    free(edges);
    return loops;
too_large:
    free(q);
    free(edges);
    drop(loops);
    return NULL;
}
Json *shadow_loops(Json *p, Json *angle) {
    Json *s = settings(p);
    V3 direction = sun_vector(solar_at(s, angle), num(s, "northAngle"));
    SunMap map;
    if (!sun_map(p, NULL, direction, true, &map))
        return node(ARRAY);
    Json *loops = outlines(&map);
    sun_map_drop(&map);
    return loops;
}
int shadow_set(Json *p, Json *angle, bool enabled) {
    if (!angle || !*id(angle))
        return -1;
    if (!enabled) {
        unset(get(p, "sunShadows"), id(angle));
        return 0;
    }
    Json *loops = shadow_loops(p, angle);
    if (!loops)
        return -1;
    Json *shadows = ensure(p, "sunShadows", OBJECT), *previous = get(shadows, id(angle));
    if (!previous)
        return count(put(shadows, id(angle), loops));
    /* Keep a selected shadow's identity when only its outline changes. */
    Json old = *previous;
    *previous = *loops;
    *loops = old;
    previous->key = old.key;
    loops->key = NULL;
    drop(loops);
    return count(previous);
}
uint64_t shadow_revision(Json *p) {
    if (!count(get(p, "sunShadows")))
        return 0;
    uint64_t hash = 0;
    EACH (p, i) {
        Json *o = at(p, i);
        const char *k = o->key;
        if (SAME(k, "sunShadows") || SAME(k, "cameras") || SAME(k, "renderViews") || SAME(k, "walkPaths") ||
            SAME(k, "layout") || SAME(k, "textures") || SAME(k, "renderBackdrops") || SAME(k, "annotations") ||
            SAME(k, "dimensions") || SAME(k, "cadShapes") || SAME(k, "cadBlocks") || SAME(k, "cadImports") ||
            SAME(k, "cadData"))
            continue;
        hash = json_stamp(hash, o);
    }
    return hash;
}
void update_shadows(Document *d) {
    Json *p = d->plan, *angles = get(p, "sunAngles"), *shadows = get(p, "sunShadows");
    uint64_t stamp = shadow_revision(p);
    if (stamp && d->shadow_stamp && stamp != d->shadow_stamp) {
        EACH (angles, i) {
            Json *a = at(angles, i);
            if (flag(a, "alwaysUpdate") && get(shadows, id(a)))
                shadow_set(p, a, true);
        }
    }
    d->shadow_stamp = stamp;
}
