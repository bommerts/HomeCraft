#include "house.h"

/* Weighted straight skeleton. Height is the time coordinate. Each moving
   edge sweeps out one roof plane until it collapses or its pitch changes. */
#define EPSILON_POS .0001
#define EPSILON_TIME .0000001
enum { TRACE_LIMIT = 32768, FRONT_LIMIT = ROOF_EDGES * 4 };
typedef struct {
    V a, b;
} Segment;
typedef struct {
    V normal, dir;
    double intercept, speed, start, change, after;
    int edge, stage, n, cap;
    Segment *segments;
} Trace;
typedef struct {
    Trace *in, *out;
    V start, zero, velocity;
} Corner;
typedef struct {
    Corner *corners;
    int n;
    double area;
} Front;
typedef struct {
    Front fronts[FRONT_LIMIT];
    int n;
    Trace trace[ROOF_EDGES * 2];
    int traces, segments;
    double height;
    uint64_t work;
    bool failed;
} Wave;
typedef enum { PITCH_EVENT, EDGE_EVENT, SPLIT_EVENT, FINISHED } EventType;
typedef struct {
    EventType type;
    double time;
    int loop, i, other, j;
    Trace *edge;
} Event;

static V position(Corner c, double h) {
    return add(c.zero, mul(c.velocity, h));
}
static V intersection(V a, V b, double da, double db) {
    double det = cross(a, b);
    return v((da * b.y - db * a.y) / det, (db * a.x - da * b.x) / det);
}
static Corner vertex(Trace *a, Trace *b, V p, double height) {
    V velocity = {0};
    if (fabs(cross(a->normal, b->normal)) > 1e-9)
        velocity = intersection(a->normal, b->normal, a->speed, b->speed);
    else if (dot(a->normal, b->normal) > 0)
        velocity = mul(a->normal, (a->speed + b->speed) * .5);
    return (Corner){a, b, p, sub(p, mul(velocity, height)), velocity};
}
static void segment(Wave *w, Trace *r, V a, V b) {
    if (!r->speed || dist(a, b) <= EPSILON_POS)
        return;
    if (w->segments >= TRACE_LIMIT || r->n >= 4096 || !isfinite(a.x + a.y + b.x + b.y)) {
        w->failed = true;
        return;
    }
    if (r->n == r->cap) {
        r->cap = r->cap ? 2 * r->cap : 8;
        r->segments = resize(r->segments, sizeof(Segment) * (size_t)r->cap);
    }
    r->segments[r->n++] = (Segment){a, b};
    w->segments++;
}
static void finish_vertex(Wave *w, Corner c, V p) {
    segment(w, c.in, c.start, p);
    segment(w, c.out, c.start, p);
}
static void pop_front(Wave *w, int k) {
    free(w->fronts[k].corners);
    w->n--;
    memmove(w->fronts + k, w->fronts + k + 1, sizeof(Front) * (size_t)(w->n - k));
}
static void close_front(Wave *w, int k) {
    Front f = w->fronts[k];
    for (int i = 0; i < f.n; i++) {
        Corner u = f.corners[i];
        V p = position(u, w->height);
        if (f.n > 1)
            segment(w, u.out, p, position(f.corners[(i + 1) % f.n], w->height));
        finish_vertex(w, u, p);
    }
    pop_front(w, k);
}
static void collapse_edge(Wave *w, int k, int i) {
    Front *f = w->fronts + k;
    int j = (i + 1) % f->n;
    Corner *c = f->corners;
    Corner a = c[i], b = c[j];
    V p = mul(add(position(a, w->height), position(b, w->height)), .5);
    finish_vertex(w, a, p);
    finish_vertex(w, b, p);
    if (f->n <= 2) {
        pop_front(w, k);
        return;
    }
    c[i] = vertex(a.in, b.out, p, w->height);
    memmove(c + j, c + j + 1, (size_t)(f->n - 1 - j) * sizeof(Corner));
    f->n--;
}
static void append_range(Front *dest, Front src, int first, int last) {
    for (int i = (first + src.n) % src.n;; i = (i + 1) % src.n) {
        dest->corners[dest->n++] = src.corners[i];
        if (i == (last + src.n) % src.n)
            return;
    }
}
static void split_front(Wave *w, int k, int i, int l, int j) {
    Front a = w->fronts[k], b = w->fronts[l];
    if (w->n >= FRONT_LIMIT - 1 || (k != l && a.n + b.n >= FRONT_LIMIT) || a.n < 3 || b.n < 3 ||
        (k == l && (i == j || i == (j + 1) % b.n))) {
        w->failed = true;
        return;
    }
    Corner c = a.corners[i];
    Trace *e = b.corners[j].out;
    V p = position(c, w->height);
    finish_vertex(w, c, p);
    Corner first = vertex(c.in, e, p, w->height), second = vertex(e, c.out, p, w->height);
    if (k == l) {
        Front x = {.corners = resize(NULL, sizeof(Corner) * (size_t)(a.n + 1))};
        Front y = {.corners = resize(NULL, sizeof(Corner) * (size_t)(a.n + 1))};
        x.corners[x.n++] = first;
        append_range(&x, a, j + 1, i - 1);
        y.corners[y.n++] = second;
        append_range(&y, a, i + 1, j);
        free(a.corners);
        memmove(w->fronts + k + 2, w->fronts + k + 1, sizeof(Front) * (size_t)(w->n - k - 1));
        w->fronts[k] = x;
        w->fronts[k + 1] = y;
        w->n++;
    } else {
        Front merged = {.corners = resize(NULL, sizeof(Corner) * (size_t)(a.n + b.n + 2))};
        merged.corners[merged.n++] = first;
        append_range(&merged, b, j + 1, j);
        merged.corners[merged.n++] = second;
        append_range(&merged, a, i + 1, i - 1);
        free(a.corners);
        w->fronts[k] = merged;
        pop_front(w, l);
    }
}
static bool reflex(Corner c) {
    return cross(c.in->dir, c.out->dir) < -1e-9;
}
static bool guard_wave(Wave *w, int n) {
    w->work += (uint64_t)n;
    if (w->work > 64000000)
        w->failed = true;
    return !w->failed;
}
static bool repair(Wave *w) {
    for (int k = 0; k < w->n; k++) {
        Front *f = w->fronts + k;
        if (!guard_wave(w, f->n))
            return false;
        for (int i = 0; f->n >= 2 && i < f->n; i++) {
            V a = position(f->corners[i], w->height), b = position(f->corners[(i + 1) % f->n], w->height);
            if (dist(a, b) < EPSILON_POS) {
                collapse_edge(w, k, i);
                return true;
            }
        }
    }
    for (int k = 0; k < w->n; k++) {
        Front *f = w->fronts + k;
        double area = 0, perimeter = 0;
        for (int i = 0; i < f->n; i++) {
            V a = position(f->corners[i], w->height), b = position(f->corners[(i + 1) % f->n], w->height);
            area += cross(a, b);
            perimeter += dist(a, b);
        }
        f->area = area * .5;
        if (f->n < 3 || fabs(f->area) < 1e-5 * fmax(1, perimeter)) {
            close_front(w, k);
            return true;
        }
    }
    for (int k = 0; k < w->n; k++) {
        Front f = w->fronts[k];
        for (int i = 0; i < f.n; i++) {
            Corner c = f.corners[i];
            if (!reflex(c))
                continue;
            if (!guard_wave(w, f.n))
                return false;
            V p = position(c, w->height);
            for (int j = 0; j < f.n; j++) {
                int next = (j + 1) % f.n;
                if (i == j || i == next)
                    continue;
                V a = position(f.corners[j], w->height), b = position(f.corners[next], w->height);
                if (dist(p, closest(p, a, b)) < EPSILON_POS) {
                    split_front(w, k, i, k, j);
                    return true;
                }
            }
        }
    }
    return false;
}
static void consider(Event *best, Event e) {
    if (e.time < best->time - EPSILON_TIME ||
        (fabs(e.time - best->time) <= EPSILON_TIME && e.type < best->type))
        *best = e;
}
static Event next_event(Wave *w) {
    Event next = {.type = FINISHED, .time = INFINITY};
    for (int k = 0; k < w->n; k++) {
        Front f = w->fronts[k];
        for (int i = 0; i < f.n; i++) {
            Corner a = f.corners[i], b = f.corners[(i + 1) % f.n];
            Trace *edge = a.out;
            if (edge->change > 0)
                consider(&next,
                         (Event){.type = PITCH_EVENT, .time = fmax(edge->change, w->height), .edge = edge});
            double speed = dot(sub(b.velocity, a.velocity), edge->dir);
            if (speed >= -1e-12)
                continue;
            double h = -dot(sub(b.zero, a.zero), edge->dir) / speed;
            if (h >= w->height - EPSILON_TIME)
                consider(&next, (Event){EDGE_EVENT, fmax(w->height, h), k, i});
        }
    }
    for (int k = 0; k < w->n; k++) {
        Front f = w->fronts[k];
        for (int i = 0; i < f.n; i++) {
            Corner c = f.corners[i];
            if (!reflex(c))
                continue;
            V p = position(c, w->height);
            for (int l = 0; l < w->n; l++) {
                Front target = w->fronts[l];
                if (l != k && f.area > 0 && target.area > 0)
                    continue;
                if (!guard_wave(w, target.n))
                    return next;
                for (int j = 0; j < target.n; j++) {
                    int after = (j + 1) % target.n;
                    if (k == l && (i == j || i == after))
                        continue;
                    Corner a = target.corners[j], b = target.corners[after];
                    Trace *e = a.out;
                    double rel = dot(c.velocity, e->normal) - e->speed;
                    if (rel >= -1e-12)
                        continue;
                    double d = dot(p, e->normal) - e->intercept - e->speed * w->height;
                    if (d < -EPSILON_POS)
                        continue;
                    double h = w->height + fmax(0, d) / -rel;
                    if (h > next.time + EPSILON_TIME)
                        continue;
                    double x = dot(position(c, h), e->dir);
                    if (x < dot(position(a, h), e->dir) - EPSILON_POS ||
                        x > dot(position(b, h), e->dir) + EPSILON_POS)
                        continue;
                    consider(&next, (Event){SPLIT_EVENT, h, k, i, l, j});
                }
            }
        }
    }
    return next;
}
static void change_pitch(Wave *w, Trace *r) {
    r->change = 0;
    if (fabs(r->after - r->speed) < 1e-9)
        return;
    if (w->traces >= COUNT(w->trace)) {
        w->failed = true;
        return;
    }
    Trace *new_trace = w->trace + w->traces++;
    *new_trace = (Trace){.normal = r->normal,
                         .dir = r->dir,
                         .speed = r->after,
                         .intercept = r->intercept + (r->speed - r->after) * w->height,
                         .start = w->height,
                         .stage = 1,
                         .edge = r->edge};
    for (int k = 0; k < w->n; k++) {
        Front f = w->fronts[k];
        for (int i = 0; i < f.n; i++) {
            Corner c = f.corners[i];
            if (c.out != r)
                continue;
            V a = position(c, w->height), b = position(f.corners[(i + 1) % f.n], w->height);
            segment(w, r, a, b);
            segment(w, new_trace, a, b);
        }
        for (int i = 0; i < f.n; i++) {
            Corner c = f.corners[i];
            if (c.in != r && c.out != r)
                continue;
            V p = position(c, w->height);
            finish_vertex(w, c, p);
            f.corners[i] = vertex(c.in == r ? new_trace : c.in, c.out == r ? new_trace : c.out, p, w->height);
        }
    }
}

typedef struct {
    int a, b;
    bool used;
} Link;
static int point_index(V *points, int *n, V p) {
    for (int i = 0; i < *n; i++)
        if (fabs(points[i].x - p.x) <= .001 && fabs(points[i].y - p.y) <= .001)
            return i;
    points[*n] = p;
    return (*n)++;
}
static bool collect_face(Trace *r, RoofSweep emit, void *ctx, double *area) {
    if (!r->n || r->speed < 1e-9)
        return true;
    Link *links = resize(NULL, sizeof(Link) * (size_t)r->n);
    V *points = resize(NULL, sizeof(V) * (size_t)r->n * 2), *q = resize(NULL, sizeof(V) * (size_t)(r->n + 1));
    int m = 0, n = 0;
    bool ok = true;
    for (int i = 0; i < r->n; i++) {
        int a = point_index(points, &n, r->segments[i].a), b = point_index(points, &n, r->segments[i].b);
        if (a == b)
            continue;
        int k = 0;
        while (k < m && !((links[k].a == a && links[k].b == b) || (links[k].a == b && links[k].b == a)))
            k++;
        if (k < m)
            links[k].used = !links[k].used;
        else
            links[m++] = (Link){a, b, false};
    }
    RoofFace face = {r->normal, 12 / r->speed, r->intercept + r->speed * r->start, r->start, r->edge, r->stage};
    for (int k = 0; k < m && ok; k++) {
        if (links[k].used)
            continue;
        int first = links[k].a, prev = first, current = links[k].b, size = 1;
        q[0] = points[first];
        links[k].used = true;
        while (current != first && size <= m) {
            int pick = -1, next = -1;
            double best = -2;
            V dir = unit(sub(points[current], points[prev]));
            for (int j = 0; j < m; j++) {
                if (links[j].used || (links[j].a != current && links[j].b != current))
                    continue;
                int other = links[j].a == current ? links[j].b : links[j].a;
                double score = dot(dir, unit(sub(points[other], points[current])));
                if (score > best) {
                    best = score;
                    pick = j;
                    next = other;
                }
            }
            if (pick < 0) {
                ok = false;
                break;
            }
            q[size++] = points[current];
            links[pick].used = true;
            prev = current;
            current = next;
        }
        if (current != first) {
            ok = false;
            break;
        }
        double a = ring_area(q, size);
        if (fabs(a) < 1e-6)
            continue;
        *area += fabs(a);
        if (a < 0)
            for (int i = 0; i < size / 2; i++) {
                V p = q[i];
                q[i] = q[size - i - 1];
                q[size - i - 1] = p;
            }
        if (!emit(ctx, face, q, size))
            ok = false;
    }
    free(q);
    free(points);
    free(links);
    return ok;
}
static double inward_speed(double pitch) {
    return 12 / clamp(pitch, .125, 120);
}
bool roof_skeleton(RoofEdge *edges, int count0, RoofSweep emit, void *ctx) {
    if (!edges || !emit || count0 < 3 || count0 > ROOF_EDGES)
        return false;
    Wave *w = calloc(1, sizeof(Wave));
    if (!w)
        return false;
    w->height = INFINITY;
    for (int i = 0; i < count0; i++)
        if (!edges[i].fixed)
            w->height = fmin(w->height, edges[i].base);
    if (!isfinite(w->height)) {
        free(w);
        return false;
    }
    for (int i = 0; i < count0; i++) {
        RoofEdge e = edges[i];
        V dir = unit(sub(e.b, e.a)), normal = perp(dir);
        double speed = e.fixed ? 0 : inward_speed(e.pitch);
        w->trace[w->traces++] = (Trace){.normal = normal,
                                        .dir = dir,
                                        .edge = i,
                                        .start = w->height,
                                        .speed = speed,
                                        .intercept = dot(e.a, normal) - speed * e.base,
                                        .change = e.change,
                                        .after = e.upper > 0 ? inward_speed(e.upper) : 0};
    }
    int order[ROOF_EDGES];
    bool used[ROOF_EDGES] = {0};
    double wanted = 0, area = 0;
    for (int i = 0; i < count0 && !w->failed; i++) {
        if (used[i])
            continue;
        int n = 0, k = i;
        do {
            if (k < 0 || k >= count0 || used[k]) {
                w->failed = true;
                break;
            }
            order[n++] = k;
            used[k] = true;
            k = edges[k].next;
        } while (k != i);
        if (w->failed || n < 3) {
            w->failed = true;
            break;
        }
        Front *f = w->fronts + w->n++;
        f->corners = resize(NULL, (size_t)n * sizeof(Corner));
        f->n = n;
        for (int j = 0; j < n; j++) {
            Trace *a = w->trace + order[(j + n - 1) % n], *b = w->trace + order[j];
            V p = edges[order[j]].a;
            if (fabs(cross(a->normal, b->normal)) > 1e-6) {
                V x = intersection(a->normal, b->normal, a->intercept + a->speed * w->height,
                                   b->intercept + b->speed * w->height);
                if (dist(x, p) < 10000)
                    p = x;
            }
            f->corners[j] = vertex(a, b, p, w->height);
        }
        for (int j = 0; j < n; j++) {
            V a = f->corners[j].start, b = f->corners[(j + 1) % n].start;
            segment(w, f->corners[j].out, a, b);
            wanted += cross(a, b) * .5;
        }
    }
    int limit = 60 * count0 + 200;
    for (int step = 0; !w->failed && w->n; step++) {
        if (step >= limit) {
            w->failed = true;
            break;
        }
        if (repair(w))
            continue;
        Event e = next_event(w);
        if (w->failed || e.type == FINISHED || e.time > 1e9)
            break;
        w->height = fmax(w->height, e.time);
        if (e.type == PITCH_EVENT)
            change_pitch(w, e.edge);
        else if (e.type == EDGE_EVENT)
            collapse_edge(w, e.loop, e.i);
        else
            split_front(w, e.loop, e.i, e.other, e.j);
    }
    while (w->n)
        close_front(w, w->n - 1);
    bool ok = !w->failed;
    for (int i = 0; i < w->traces; i++) {
        Trace *r = w->trace + i;
        if (ok && !collect_face(r, emit, ctx, &area))
            ok = false;
        free(r->segments);
    }
    free(w);
    return ok && wanted > 0 && fabs(area - wanted) <= fmax(1, wanted * .005);
}
