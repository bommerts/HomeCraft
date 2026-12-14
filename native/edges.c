#include "desktop.h"

/* A jamb might span only part of a wall's height. Group coincident lines
   first, then split at every endpoint and cancel internal face pairs only
   where their spans actually overlap. */
typedef struct FeatureFace {
    V3 p[3];
    V3 normal;
    uint32_t group;
} FeatureFace;
typedef struct {
    int32_t key[7];
    int index;
} EdgeIndex;
typedef struct {
    double t;
    int index;
    bool start;
} EndPoint;
typedef struct {
    int pos;
    V3 normal;
} Incident;
typedef struct {
    EndPoint *events;
    Incident *edges;
    int *active, cap;
} Sweep;
enum { MAX_EDGE_FACES = 500000 };
static const double tolerance = 1. / 32;

static uint32_t hash_vertex(uint32_t hash, V3 p) {
    float values[3] = {(float)p.x, (float)p.y, (float)p.z};
    for (int k = 0; k < 3; k++) {
        uint32_t bits;
        memcpy(&bits, values + k, sizeof bits);
        hash = (hash ^ bits) * 16777619u;
    }
    return hash;
}
void edge_triangle(FeatureMesh *mesh, V3 a, V3 b, V3 c, uint32_t group) {
    if (mesh->n >= MAX_EDGE_FACES) {
        mesh->limited = true;
        return;
    }
    V3 n = normal3(plus(b, times(a, -1)), plus(c, times(a, -1)));
    double r = dot3(n, n);
    if (!isfinite(r) || r < 1e-18)
        return;
    if (mesh->n == mesh->cap) {
        mesh->cap = mesh->cap ? mesh->cap * 2 : 256;
        if (mesh->cap > MAX_EDGE_FACES)
            mesh->cap = MAX_EDGE_FACES;
        mesh->faces = resize(mesh->faces, (size_t)mesh->cap * sizeof *mesh->faces);
    }
    if (!mesh->n)
        mesh->hash = 0x811c9dc5;
    mesh->hash = hash_vertex(hash_vertex(hash_vertex(mesh->hash, a), b), c);
    mesh->faces[mesh->n++] = (FeatureFace){{a, b, c}, times(n, 1 / sqrt(r)), group};
}
static int compare_edge(const void *lhs, const void *rhs) {
    const EdgeIndex *a = lhs, *b = rhs;
    int order = memcmp(a->key, b->key, sizeof a->key);
    return order ? order : a->index - b->index;
}
static int compare_end(const void *lhs, const void *rhs) {
    const EndPoint *a = lhs, *b = rhs;
    if (a->t != b->t)
        return a->t < b->t ? -1 : 1;
    return a->index - b->index;
}
static V3 line_direction(V3 a, V3 b) {
    V3 v0 = plus(b, times(a, -1));
    double len = sqrt(dot3(v0, v0));
    if (len < tolerance || !isfinite(len))
        return (V3){0};
    v0 = times(v0, 1 / len);
    double eps = 1e-6;
    if (v0.x < -eps || (fabs(v0.x) <= eps && (v0.y < -eps || (fabs(v0.y) <= eps && v0.z < 0))))
        v0 = times(v0, -1);
    return v0;
}
static int index_mesh(FeatureMesh *mesh, EdgeIndex *out) {
    int n = 0;
    for (int i = 0; i < mesh->n; i++) {
        const FeatureFace *f = mesh->faces + i;
        for (int j = 0; j < 3; j++) {
            V3 a = f->p[j], b = f->p[(j + 1) % 3], d = line_direction(a, b);
            if (dot3(d, d) < .5)
                continue;
            V3 p = plus(a, times(d, -dot3(a, d)));
            if (!(fabs(p.x) < 66000000 && fabs(p.y) < 66000000 && fabs(p.z) < 66000000)) {
                mesh->limited = true;
                continue;
            }
            out[n++] = (EdgeIndex){{(int32_t)f->group, (int)floor(d.x * 2000 + .5), (int)floor(d.y * 2000 + .5),
                                    (int)floor(d.z * 2000 + .5), (int)floor(p.x * 32 + .5),
                                    (int)floor(p.y * 32 + .5), (int)floor(p.z * 32 + .5)},
                                   3 * i + j};
        }
    }
    if (n > 1)
        qsort(out, (size_t)n, sizeof *out, compare_edge);
    return n;
}
static V3 at_distance(V3 origin, V3 dir, double t) {
    return plus(origin, times(dir, t));
}
/* Avoid an unbounded pair search on stacked or repeated imported faces. */
static bool crease(const Sweep *s, int count0) {
    const double cutoff = .86602540378443865;
    if (count0 <= 1)
        return count0 == 1;
    V3 live[96];
    int copies[96], n = 0;
    for (int i = 0; i < count0; i++) {
        V3 v0 = s->edges[s->active[i]].normal;
        int same = -1, opposite = -1;
        for (int j = 0; j < n; j++) {
            double d = dot3(v0, live[j]);
            if (d < -.9995) {
                opposite = j;
                break;
            }
            if (d > .999999999)
                same = j;
        }
        if (opposite >= 0) {
            if (--copies[opposite] == 0) {
                live[opposite] = live[--n];
                copies[opposite] = copies[n];
            }
        } else if (same >= 0)
            copies[same]++;
        else if (n < COUNT(live)) {
            live[n] = v0;
            copies[n++] = 1;
        } else
            return true;
    }
    if (n <= 1)
        return n && copies[0] == 1;
    for (int i = 0; i < n; i++)
        for (int j = 0; j < i; j++)
            if (dot3(live[i], live[j]) < cutoff)
                return true;
    return false;
}
static int sweep_line(Sweep *s, const FeatureFace *faces, const EdgeIndex *index, int n, EdgeFn draw,
                      void *context) {
    const FeatureFace *f = faces + index->index / 3;
    int j = index->index % 3;
    V3 a = f->p[j], b = f->p[(j + 1) % 3];
    if (n == 1) {
        draw(context, a, b);
        return 1;
    }
    V3 dir = line_direction(a, b);
    V3 base = plus(a, times(dir, -dot3(a, dir)));
    if (n > s->cap) {
        s->cap = n > 32 ? n + n / 2 : 64;
        s->events = resize(s->events, (size_t)s->cap * 2 * sizeof *s->events);
        s->active = resize(s->active, (size_t)s->cap * sizeof *s->active);
        s->edges = resize(s->edges, (size_t)s->cap * sizeof *s->edges);
    }
    int num_events = 0;
    for (int i = 0; i < n; i++) {
        int k = index[i].index;
        const FeatureFace *face = faces + k / 3;
        double t = dot3(face->p[k % 3], dir), u = dot3(face->p[(k + 1) % 3], dir);
        s->edges[i] = (Incident){-1, face->normal};
        s->events[num_events++] = (EndPoint){fmin(t, u), i, true};
        s->events[num_events++] = (EndPoint){fmax(t, u), i, false};
    }
    if (n == 2 && fabs(s->events[0].t - s->events[2].t) <= tolerance &&
        fabs(s->events[1].t - s->events[3].t) <= tolerance) {
        double d = dot3(f->normal, s->edges[1].normal);
        if (d < -.9995 || d >= .86602540378443865)
            return 0;
        draw(context, a, b);
        return 1;
    }
    qsort(s->events, (size_t)num_events, sizeof *s->events, compare_end);
    int live = 0, segments = 0;
    bool drawing = false;
    double start = 0;
    for (int i = 0; i < num_events;) {
        double here = s->events[i].t;
        while (i < num_events && s->events[i].t <= here + tolerance) {
            EndPoint e = s->events[i++];
            int pos = s->edges[e.index].pos;
            if (e.start) {
                s->edges[e.index].pos = live;
                s->active[live++] = e.index;
            } else if (pos >= 0) {
                int last = s->active[--live];
                s->active[pos] = last;
                s->edges[last].pos = pos;
                s->edges[e.index].pos = -1;
            }
        }
        bool show = i < num_events && crease(s, live);
        if (show && !drawing)
            start = here;
        else if (!show && drawing) {
            draw(context, at_distance(base, dir, start), at_distance(base, dir, here));
            segments++;
        }
        drawing = show;
    }
    return segments;
}
int feature_edges(FeatureMesh *mesh, EdgeFn draw, void *context) {
    int segments = 0;
    if (mesh->n && draw) {
        EdgeIndex *index = resize(NULL, 3 * (size_t)mesh->n * sizeof *index);
        int n = index_mesh(mesh, index);
        Sweep s = {0};
        for (int i = 0; i < n;) {
            int j = i + 1;
            while (j < n && !memcmp(index[i].key, index[j].key, sizeof index[i].key))
                j++;
            segments += sweep_line(&s, mesh->faces, index + i, j - i, draw, context);
            i = j;
        }
        free(s.active);
        free(s.edges);
        free(s.events);
        free(index);
    }
    free(mesh->faces);
    *mesh = (FeatureMesh){.limited = mesh->limited};
    return segments;
}

static double random_ink(EdgeSketch *s) {
    uint32_t t = (s->seed += 0x6d2b79f5);
    t = (t ^ (t >> 15)) * (t | 1);
    t ^= t + (t ^ (t >> 7)) * (t | 61u);
    return (t ^ (t >> 14)) / 4294967296.;
}
void sketch_edge(void *context, V3 a, V3 b) {
    EdgeSketch *s = context;
    V3 d = plus(b, times(a, -1));
    double len = sqrt(dot3(d, d));
    if (len < 1e-6)
        return;
    d = times(d, 1 / len);
    V3 p = fabs(d.y) > .9 ? (V3){1, 0, 0} : normalized((V3){-d.z, 0, d.x}), q = normal3(d, p);
    int pieces = (int)clamp(ceil(len * s->frequency / 40), 1, 32);
    for (int pass = 0; pass < 2; pass++) {
        double over = s->extend * (pass ? .6 : 1);
        double t0 = -fmin(len * .25, over * (.4 + .8 * random_ink(s)));
        double t1 = len + fmin(len * .25, over * (.4 + .8 * random_ink(s)));
        double amp = s->amplitude * (pass ? 1.3 : 1);
        double phase = random_ink(s) * PI * 2, phase2 = random_ink(s) * PI * 2;
        double drift = (random_ink(s) - .5) * s->amplitude * .8 * pass;
        V3 last = {0};
        for (int j = 0; j <= pieces; j++) {
            double f = (double)j / pieces;
            double wobble = s->frequency > 0 ? amp * sin(PI * f) : 0;
            double u = wobble * sin(phase + f * PI * 2 * fmax(.5, len / 120 * s->frequency)) + drift;
            double v0 = wobble * .5 * sin(phase2 + f * PI * 3);
            V3 point = plus(at_distance(a, d, t0 + (t1 - t0) * f), plus(times(p, u), times(q, v0)));
            if (j)
                s->draw(s->context, last, point);
            last = point;
        }
    }
}
