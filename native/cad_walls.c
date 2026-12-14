#include "exchange.h"

/* Measurements are in plan inches. Preserve input order for equal projections
   so paired faces and ambiguous junctions give repeatable results. */
enum { MAX_SEGMENTS = 16384, MAX_TRACES = 4096, MAX_PAIRS = 200000, MAX_WORK = 48000000 };
static const double degree = PI / 180;
typedef struct {
    double start, end;
} Range;
typedef struct {
    V a, b, u, normal;
    double theta, offset, lo, hi, width;
    int index, group;
    Range *used;
    int n, cap;
} FaceLine;
typedef struct {
    V u, n;
    double offset, start, end, width;
} Gap;
/* Normalize before evaluating lengths at a wall threshold. */
static double trace_length(V d) {
    double x = fabs(d.x), y = fabs(d.y);
    double longest = fmax(x, y), t = longest ? fmin(x, y) / longest : 0;
    return longest * sqrt(1 + t * t);
}
static double trace_distance(V a, V b) {
    return trace_length(sub(a, b));
}
/* Keep sort keys stable at a precision far below the 1/16 inch output grid. */
static double precision(double x) {
    return floor(x * 1e8 + .5) / 1e8;
}
static bool line_of(FaceLine *line, WallTrace w, int index) {
    V d = sub(w.b, w.a);
    double len = trace_length(d);
    if (len < 1e-6 || !isfinite(len + w.thickness))
        return false;
    double angle = atan2(d.y, d.x);
    if (angle < 0)
        angle += PI;
    if (angle >= PI - degree - 1e-10)
        angle -= PI;
    bool back = dot(v(cos(angle), sin(angle)), d) < 0;
    V a = back ? w.b : w.a, b = back ? w.a : w.b, u = v(d.x / (back ? -len : len), d.y / (back ? -len : len)),
      n = perp(u);
    *line = (FaceLine){a, b, u, n, precision(angle), dot(n, a), dot(u, a), dot(u, b), w.thickness, index};
    return true;
}
static int order_angle(const void *a, const void *b) {
    const FaceLine *x = a, *y = b;
    return x->theta == y->theta ? x->index - y->index : x->theta < y->theta ? -1 : 1;
}
static int order_offset(const void *a, const void *b) {
    const FaceLine *x = a, *y = b;
    return x->offset == y->offset ? x->index - y->index : x->offset < y->offset ? -1 : 1;
}
static int order_angle_offset(const void *a, const void *b) {
    const FaceLine *x = a, *y = b;
    return x->theta == y->theta ? order_offset(a, b) : order_angle(a, b);
}
static int order_start(const void *a, const void *b) {
    const FaceLine *x = a, *y = b;
    if (x->group != y->group)
        return x->group - y->group;
    return x->lo == y->lo ? x->index - y->index : x->lo < y->lo ? -1 : 1;
}
static bool in_opening(FaceLine *l, Gap *gaps, int n) {
    V mid = mul(add(l->a, l->b), .5);
    for (int k = 0; k < n; k++) {
        Gap g = gaps[k];
        if (l->width >= g.width || fabs(dot(g.n, mid) - g.offset) > g.width * .5 ||
            fabs(l->theta - atan2(g.u.y, g.u.x)) > degree)
            continue;
        double a = dot(g.u, l->a), b = dot(g.u, l->b);
        if (fmin(a, b) >= g.start - 1 && fmax(a, b) <= g.end + 1)
            return true;
    }
    return false;
}
/* Merge collinear fragments first. When bridging known walls, do this only
   for matching thicknesses and remove narrow trim spanning the closed gap. */
static int merge_lines(WallTrace *walls, int count0, double gap, bool bridge) {
    if (!count0)
        return 0;
    FaceLine *lines = resize(NULL, (size_t)count0 * sizeof *lines);
    Gap *gaps = bridge ? resize(NULL, (size_t)count0 * sizeof *gaps) : NULL;
    WallTrace *result = resize(NULL, (size_t)count0 * sizeof *result);
    int n = 0, out = 0, ng = 0;
    for (int i = 0; i < count0; i++) {
        if (!bridge && trace_distance(walls[i].a, walls[i].b) < .25)
            continue;
        if (line_of(lines + n, walls[i], i))
            n++;
    }
    qsort(lines, n, sizeof *lines, order_angle);
    for (int i = 0, j; i < n; i = j) {
        j = i + 1;
        while (j < n && lines[j].theta - lines[j - 1].theta < degree * (bridge ? .5 : .25))
            j++;
        V u = lines[i].u, normal = lines[i].normal;
        for (int k = i; k < j; k++) {
            FaceLine *l = &lines[k];
            l->offset = dot(normal, bridge ? mul(add(l->a, l->b), .5) : l->a);
            double s = dot(u, l->a), t = dot(u, l->b);
            l->lo = fmin(s, t);
            l->hi = fmax(s, t);
        }
        qsort(lines + i, j - i, sizeof *lines, order_offset);
        for (int k = i, m; k < j; k = m) {
            m = k + 1;
            while (m < j && lines[m].offset - lines[m - 1].offset < (bridge ? .5 : .1) - 1e-7)
                m++;
            if (bridge) {
                int first[257] = {0};
                for (int b = k; b < m; b++) {
                    int w = (int)clamp(floor(lines[b].width * 4 + .5), 0, 256);
                    if (!first[w])
                        first[w] = b + 1;
                    lines[b].group = first[w];
                }
            }
            qsort(lines + k, m - k, sizeof *lines, order_start);
            for (int h = k, until; h < m; h = until) {
                until = h + 1;
                double sum = lines[h].offset;
                while (until < m && lines[until].group == lines[h].group)
                    sum += lines[until++].offset;
                double c = sum / (until - h), width = lines[h].width;
                V base = mul(normal, c);
                for (int f = h, next; f < until; f = next) {
                    double a = lines[f].lo, b = lines[f].hi;
                    next = f + 1;
                    while (next < until && lines[next].lo <= b + gap + 1e-7) {
                        if (bridge && lines[next].lo > b)
                            gaps[ng++] = (Gap){u, normal, c, b, lines[next].lo, width};
                        b = fmax(b, lines[next].hi);
                        next++;
                    }
                    result[out++] = bridge && next == f + 1
                                        ? walls[lines[f].index]
                                        : (WallTrace){add(mul(u, a), base), add(mul(u, b), base), width};
                }
            }
        }
    }
    int kept = 0;
    for (int i = 0; i < out; i++) {
        FaceLine l;
        if (!ng || (line_of(&l, result[i], i) && !in_opening(&l, gaps, ng)))
            walls[kept++] = result[i];
    }
    free(lines);
    free(gaps);
    free(result);
    return kept;
}
typedef struct {
    int i, j;
    double d, lo, hi;
} Match;
static int order_pair(const void *a, const void *b) {
    const Match *p = a, *q = b;
    if (p->d != q->d)
        return p->d < q->d ? -1 : 1;
    double x = precision(p->hi - p->lo), y = precision(q->hi - q->lo);
    if (x != y)
        return x > y ? -1 : 1;
    return p->i != q->i ? p->i - q->i : p->j - q->j;
}
static int order_range(const void *a, const void *b) {
    const Range *p = a, *q = b;
    return p->start < q->start ? -1 : p->start > q->start;
}
static V face_position(const FaceLine *l, double t) {
    return add(l->a, mul(l->u, t - l->lo));
}
static Range project(const FaceLine *src, const FaceLine *dst, Range part) {
    double a = dot(dst->u, face_position(src, part.start)), b = dot(dst->u, face_position(src, part.end));
    return (Range){fmin(a, b), fmax(a, b)};
}
static void mark_used(FaceLine *l, Range part) {
    if (l->n == l->cap) {
        l->cap = l->cap ? l->cap * 2 : 2;
        l->used = resize(l->used, (size_t)l->cap * sizeof *l->used);
    }
    l->used[l->n++] = part;
}
static double sixteenth(double value) {
    return floor(value * 16 + .5) / 16;
}
static V midpoint_on(FaceLine *a, FaceLine *b, double t) {
    V point0 = face_position(a, t);
    return add(point0, mul(a->normal, .5 * dot(a->normal, sub(b->a, point0))));
}
static int pair_faces(WallTrace *walls, int count0, TraceOptions o) {
    FaceLine *lines = resize(NULL, (size_t)count0 * sizeof *lines);
    Match *pairs = NULL;
    Range *used = NULL;
    int n = 0, np = 0, cap = 0, m = 0, work = MAX_WORK;
    for (int i = 0; i < count0; i++) {
        FaceLine *l = lines + n;
        if (line_of(l, walls[i], i) && l->hi - l->lo + 1e-7 >= fmin(o.minimum, o.shortest))
            n++;
    }
    qsort(lines, n, sizeof *lines, order_angle_offset);
    for (int i = 0; i < n; i++) {
        FaceLine *a = lines + i;
        for (int j = i + 1; j < n && lines[j].theta - a->theta <= degree; j++) {
            if (--work < 0)
                goto overflow;
            FaceLine *b = lines + j;
            if (b->theta == a->theta && b->offset - a->offset > o.maximum + .5)
                continue;
            double da = dot(a->normal, b->a) - a->offset, db = dot(a->normal, b->b) - a->offset;
            if (fabs(da - db) > .5)
                continue;
            double d = precision(fabs((da + db) * .5));
            if (d < o.minimum - .01 || d > o.maximum + .01)
                continue;
            double u = dot(a->u, b->a), v0 = dot(a->u, b->b);
            double start = fmax(a->lo, fmin(u, v0)), end = fmin(a->hi, fmax(u, v0));
            if (end - start + 1e-7 < fmax(o.shortest, d))
                continue;
            if (np >= MAX_PAIRS)
                goto overflow;
            if (np == cap) {
                cap = cap ? cap * 2 : 128;
                pairs = resize(pairs, (size_t)cap * sizeof *pairs);
            }
            pairs[np++] = (Match){i, j, d, start, end};
        }
    }
    if (np)
        qsort(pairs, np, sizeof *pairs, order_pair);
    used = resize(NULL, (2 * MAX_TRACES + 1) * sizeof *used);
    for (int i = 0; i < np; i++) {
        Match pair = pairs[i];
        FaceLine *a = lines + pair.i, *b = lines + pair.j;
        int occupied = a->n + b->n;
        if ((work -= occupied) < 0)
            goto overflow;
        if (a->n)
            memcpy(used, a->used, (size_t)a->n * sizeof *used);
        for (int k = 0; k < b->n; k++)
            used[a->n + k] = project(b, a, b->used[k]);
        qsort(used, occupied, sizeof *used, order_range);
        double start = pair.lo;
        for (int k = 0; k <= occupied && start < pair.hi; k++) {
            double end = k == occupied ? pair.hi : fmin(used[k].start, pair.hi);
            if (end - start + 1e-7 >= fmax(o.shortest, pair.d)) {
                if (m >= MAX_TRACES)
                    goto overflow;
                walls[m++] = (WallTrace){midpoint_on(a, b, start), midpoint_on(a, b, end), sixteenth(pair.d)};
                Range occupied0 = {start, end};
                mark_used(a, occupied0);
                mark_used(b, project(a, b, occupied0));
            }
            if (k < occupied)
                start = fmax(start, used[k].end);
        }
    }
    goto done;
overflow:
    m = -1;
done:
    for (int i = 0; i < n; i++)
        free(lines[i].used);
    free(lines);
    free(pairs);
    free(used);
    return m;
}

static void extend_walls(WallTrace *walls, int n, bool paired, double join) {
    WallTrace *result = resize(NULL, (size_t)n * sizeof *result);
    V *dirs = resize(NULL, (size_t)n * sizeof *dirs);
    double *lengths = resize(NULL, (size_t)n * sizeof *lengths);
    for (int i = 0; i < n; i++) {
        result[i] = walls[i];
        V d = sub(walls[i].b, walls[i].a);
        lengths[i] = trace_length(d);
        dirs[i] = lengths[i] >= 1e-6 ? v(d.x / lengths[i], d.y / lengths[i]) : v(0, 0);
    }
    for (int i = 0; i < n; i++) {
        WallTrace a = walls[i];
        V u = dirs[i];
        double best[] = {INFINITY, INFINITY}, reachA = join + (paired ? a.thickness * .5 : 0);
        for (int j = 0; j < n; j++) {
            if (j == i)
                continue;
            WallTrace b = walls[j];
            V bdir = dirs[j];
            double den = cross(u, bdir);
            if (fabs(den) < .2)
                continue;
            double reachB = join + (paired ? b.thickness * .5 : 0);
            for (int k = 0; k < 2; k++) {
                V end = k ? a.b : a.a;
                double t = cross(sub(b.a, end), bdir) / den;
                if (fabs(t) > reachB + 1e-7 || fabs(t) >= best[k] - 1e-7 ||
                    (k ? -t : t) > lengths[i] * .5 + 1e-7)
                    continue;
                V q = add(end, mul(u, t));
                double s = dot(sub(q, b.a), bdir);
                if (s < -reachA - 1e-7 || s > lengths[j] + reachA + 1e-7)
                    continue;
                best[k] = fabs(t);
                *(k ? &result[i].b : &result[i].a) = best[k] > 1e-6 ? q : end;
            }
        }
    }
    if (n)
        memcpy(walls, result, (size_t)n * sizeof *result);
    free(result);
    free(dirs);
    free(lengths);
}
typedef struct {
    V pos, sum;
    int parent, n;
} Junction;
static int connection(Junction *a, int i) {
    while (i != a[i].parent) {
        a[i].parent = a[a[i].parent].parent;
        i = a[i].parent;
    }
    return i;
}
static void join_tips(WallTrace *walls, int n, double tolerance) {
    tolerance += 1e-7;
    int size = 2 * n;
    Junction *a = resize(NULL, (size_t)size * sizeof *a);
    for (int i = 0; i < size; i++)
        a[i] = (Junction){i % 2 ? walls[i / 2].b : walls[i / 2].a, {0}, i, 0};
    for (int i = 0; i < size; i++) {
        V p = a[i].pos;
        for (int j = (i / 2 + 1) * 2; j < size; j++) {
            V q = a[j].pos;
            if (fabs(q.x - p.x) > tolerance || fabs(q.y - p.y) > tolerance || trace_distance(p, q) > tolerance)
                continue;
            int j0 = connection(a, j), i0 = connection(a, i);
            a[i0].parent = j0;
        }
    }
    for (int i = 0; i < size; i++) {
        Junction *group = a + connection(a, i);
        group->sum = add(group->sum, a[i].pos);
        group->n++;
    }
    for (int i = 0; i < size; i++) {
        Junction *group = a + connection(a, i);
        if (group->n > 1)
            *(i % 2 ? &walls[i / 2].b : &walls[i / 2].a) = v(group->sum.x / group->n, group->sum.y / group->n);
    }
    free(a);
}
static V rounded(V p) {
    return v(sixteenth(p.x), sixteenth(p.y));
}
int trace_cad_walls(const WallTrace *input, int n, TraceOptions options, WallTrace **out) {
    *out = NULL;
    TraceOptions o = options;
    if (n < 0 || n > MAX_SEGMENTS || (!input && n) || o.minimum < .1 || o.maximum < o.minimum ||
        o.maximum > 60 || o.thickness <= 0 || o.thickness > 60 || o.join < 0 || o.shortest < 1 || o.gap < 0 ||
        !isfinite(o.minimum + o.maximum + o.thickness + o.join + o.shortest + o.gap))
        return -1;
    if (!n)
        return 0;
    WallTrace *walls = resize(NULL, (size_t)(n > MAX_TRACES ? n : MAX_TRACES) * sizeof *walls);
    /* Choose axes from a source edge, not the page. A rotation must not
       reverse the order of equally spaced candidate pairs or break a tie. */
    int ref = 0;
    double max_len = 0;
    for (int i = 0; i < n; i++) {
        double len = precision(trace_distance(input[i].a, input[i].b));
        if (len > max_len) {
            max_len = len;
            ref = i;
        }
    }
    V origin = input[ref].a, axis = unit(sub(input[ref].b, origin)), normal = perp(axis);
    for (int i = 0; i < n; i++) {
        V a = sub(input[i].a, origin), b = sub(input[i].b, origin);
        walls[i] = (WallTrace){v(precision(dot(a, axis)), precision(dot(a, normal))),
                               v(precision(dot(b, axis)), precision(dot(b, normal))), 0};
    }
    n = merge_lines(walls, n, o.join, false);
    int m = 0;
    if (o.pairs) {
        m = pair_faces(walls, n, o);
        if (m > 0)
            m = merge_lines(walls, m, o.maximum + o.join, true);
    } else {
        for (int i = 0; i < n; i++)
            if (trace_distance(walls[i].a, walls[i].b) + 1e-7 >= o.shortest) {
                walls[i].thickness = o.thickness;
                walls[m++] = walls[i];
            }
    }
    if (m <= 0 || m > MAX_TRACES) {
        free(walls);
        return !m ? 0 : -1;
    }
    extend_walls(walls, m, o.pairs, o.join);
    join_tips(walls, m, o.join);
    if (o.gap > 0)
        m = merge_lines(walls, m, o.gap, true);
    int count0 = 0;
    for (int i = 0; i < m; i++) {
        WallTrace w = walls[i];
        w.a = rounded(add(origin, add(mul(axis, w.a.x), mul(normal, w.a.y))));
        w.b = rounded(add(origin, add(mul(axis, w.b.x), mul(normal, w.b.y))));
        if (trace_distance(w.a, w.b) >= 1)
            walls[count0++] = w;
    }
    *out = walls;
    return count0;
}

typedef struct {
    Json *imported, *layers, *options;
    bool *include;
    WallTrace *segments;
    int n, cap;
    bool too_many;
} LineSource;
static void clear_source(LineSource *source) {
    drop(source->layers);
    drop(source->options);
    free(source->include);
    free(source->segments);
    *source = (LineSource){0};
}
static bool wall_layer(const char *name) {
    for (; *name; name++)
        if (!_strnicmp(name, "wall", 4) || !_strnicmp(name, "mur", 3) || !_strnicmp(name, "wand", 4))
            return true;
    return false;
}
static bool add_segment(LineSource *source, V a, V b) {
    if (dist(a, b) < .25)
        return true;
    if (source->n >= MAX_SEGMENTS || !isfinite(a.x + a.y + b.x + b.y) || length(a) > 1e8 || length(b) > 1e8) {
        source->too_many = true;
        return false;
    }
    if (source->cap == source->n) {
        source->cap = source->cap ? source->cap * 2 : 64;
        source->segments = resize(source->segments, (size_t)source->cap * sizeof *source->segments);
    }
    source->segments[source->n++] = (WallTrace){a, b, 0};
    return true;
}
static bool imported_lines(void *ctx, const ImportElement *e) {
    LineSource *s = ctx;
    if (e->kind != IMPORT_PATH || e->hatch || !s->include[(int)num(e->source, "l")])
        return true;
    for (int i = 1; i < e->n; i++)
        if (!add_segment(s, e->points[i - 1], e->points[i]))
            return false;
    return !e->closed || e->n < 3 || add_segment(s, e->points[e->n - 1], e->points[0]);
}
static bool traceable(Json *o) {
    return here(o) &&
           (is(o, "kind", "line") || is(o, "kind", "polyline") || is(o, "kind", "rect") ||
            is(o, "kind", "polygon")) &&
           !get(o, "hatchSpacing") && count(get(o, "pts")) >= 2 && SAME(entity_group(plan(), o), "cadShapes");
}
static void collect_segments(LineSource *s) {
    s->n = 0;
    s->too_many = false;
    if (s->imported) {
        Json *data = cad_source_data(plan(), s->imported), *layers = get(data, "layers");
        if (count(layers) > IMPORT_LAYER_LIMIT) {
            s->too_many = true;
            return;
        }
        if (!count(layers))
            return;
        s->include = resize(s->include, (size_t)count(layers) * sizeof *s->include);
        EACH (layers, i)
            s->include[i] = !cad_layer_hidden(s->options, text(at(layers, i), "name"));
        if (!visit_import(plan(), s->imported, false, NULL, imported_lines, s))
            s->too_many = true;
    } else {
        for (int i = 0; i < selection_count(); i++) {
            Json *o = selected_at(i), *pts = get(o, "pts");
            if (!traceable(o))
                continue;
            for (int j = 1; j < count(pts); j++)
                if (!add_segment(s, xy(at(pts, j - 1)), xy(at(pts, j))))
                    return;
            if (flag(o, "closed") && count(pts) > 2 &&
                !add_segment(s, xy(at(pts, count(pts) - 1)), xy(at(pts, 0))))
                return;
        }
    }
}
static void select_source(LineSource *s, Json *imported) {
    clear_source(s);
    s->imported = imported;
    if (imported) {
        s->layers = node(ARRAY);
        s->options = node(OBJECT);
        Json *data = cad_source_data(plan(), imported), *layers = get(data, "layers"),
             *shapes = get(data, "shapes");
        if (count(layers) > IMPORT_LAYER_LIMIT) {
            s->too_many = true;
            return;
        }
        int *counts = calloc((size_t)count(layers) + 1, sizeof *counts);
        if (!counts) {
            s->too_many = true;
            return;
        }
        EACH (shapes, i) {
            Json *o = at(shapes, i);
            double index = num(o, "l");
            if (is(o, "t", "pl") && !get(o, "h") && count(get(o, "p")) >= 4 && index >= 0 &&
                index < count(layers))
                counts[(int)index]++;
        }
        bool prefer = false;
        EACH (layers, i) {
            if (!counts[i])
                continue;
            Json *l = push(s->layers, copy(at(layers, i)));
            setnum(l, "count", counts[i]);
            const char *name = text(l, "name");
            if (wall_layer(name) && !cad_layer_hidden(imported, name))
                prefer = true;
        }
        free(counts);
        Json *hidden = put(s->options, "hidden", node(ARRAY));
        EACH (s->layers, j) {
            const char *name = text(at(s->layers, j), "name");
            if (cad_layer_hidden(imported, name) || (prefer && !wall_layer(name)))
                push(hidden, string_value(name));
        }
    }
    collect_segments(s);
}
static void hide_sources(LineSource *s) {
    if (!s->imported)
        return;
    Json *a = ensure(s->imported, "hidden", ARRAY);
    EACH (s->layers, i) {
        const char *name = text(at(s->layers, i), "name");
        if (!cad_layer_hidden(s->options, name) && !cad_layer_hidden(s->imported, name))
            push(a, string_value(name));
    }
}
/* Use the regular wall command so intersections split at crossings and
   existing walls or openings aren't duplicated. Roll back excessive cuts. */
static int add_traces(WallTrace *walls, int n) {
    if (n <= 0)
        return n;
    int added = 0;
    Json *p = plan(), *existing = get(p, "walls");
    int before = count(existing);
    const char *level = level_id();
    for (int i = 0; i < n; i++) {
        WallTrace w = walls[i];
        int free_count;
        Json *cover = NULL;
        FreeWallInterval *free_parts = wall_spans(p, level, w.a, w.b, false, &cover, &free_count);
        free(free_parts);
        if (!free_count && !is(cover, "kind", "divider"))
            continue;
        if (count(existing) - before + free_count > 8192) {
            travel(&app.doc, 0);
            select_one(NULL);
            refresh();
            return -1;
        }
        if (wall_add(p, level, w.a, w.b, w.thickness, "wall"))
            added++;
    }
    return added;
}
int walls_from_cad(bool pairs, double thickness, double min_width, double max_width, double join,
                   double min_length, double gap) {
    TraceOptions opt = {pairs, thickness, min_width, max_width, join, min_length, gap};
    LineSource s = {0};
    select_source(&s, here(app.sel) && cad_source_data(plan(), app.sel) ? app.sel : NULL);
    WallTrace *walls = NULL;
    int n = s.too_many ? -1 : trace_cad_walls(s.segments, s.n, opt, &walls);
    int added = add_traces(walls, n);
    free(walls);
    clear_source(&s);
    return added;
}
typedef struct {
    Json *draft;
    LineSource source;
    WallTrace *walls;
    int n;
    uint64_t stamp;
} Conversion;
static void configure_source(Conversion *c, const char *key) {
    Json *o = find_id(get(plan(), "cadImports"), key);
    if ((o != c->source.imported || (!o && !c->source.segments)) && (!o || here(o))) {
        select_source(&c->source, o);
        c->stamp = 0;
    }
}
static void trace_controls(HWND h, Json *changes, void *ctx) {
    Conversion *c = ctx;
    const char *key = get(changes, "source") ? text(changes, "source") : text(c->draft, "source");
    configure_source(c, key);
    LineSource *source = &c->source;
    if (flag(changes, "_layers") && source->imported &&
        edit_import_layers(h, source->layers, NULL, source->options, CAD_MAP_WALLS)) {
        collect_segments(source);
        c->stamp = 0;
    }
    wchar_t page[64];
    GetDlgItemTextW(h, 12, page, COUNT(page));
    if (wcscmp(page, L"Source"))
        return;
    bool pairs = !is(get(changes, "mode") ? changes : c->draft, "mode", "centerlines");
    EnableWindow(GetDlgItem(h, 301), count(source->layers) > 0);
    EnableWindow(GetDlgItem(h, 303), !pairs);
    EnableWindow(GetDlgItem(h, 304), pairs);
    EnableWindow(GetDlgItem(h, 305), pairs);
    EnableWindow(GetDlgItem(h, 307), source->imported != NULL);
}
static void compute_traces(Conversion *c, Json *opts) {
    configure_source(c, text(opts, "source"));
    uint64_t stamp = json_stamp(0, opts);
    if (stamp && c->stamp == stamp)
        return;
    c->stamp = stamp;
    double a = num(opts, "min"), b = num(opts, "max");
    TraceOptions o = {!is(opts, "mode", "centerlines"),
                      num(opts, "thickness"),
                      fmin(a, b),
                      fmax(a, b),
                      num(opts, "join"),
                      num(opts, "length"),
                      num(opts, "gap")};
    free(c->walls);
    c->walls = NULL;
    c->n = c->source.too_many ? -1 : trace_cad_walls(c->source.segments, c->source.n, o, &c->walls);
}
static POINT preview_tip(V pos, V offset, double zoom) {
    V p = add(offset, mul(pos, zoom));
    return (POINT){(LONG)round(p.x), (LONG)round(p.y)};
}
static void trace_preview(HDC dc, RECT rect, Json *draft, void *ctx) {
    Conversion *c = ctx;
    compute_traces(c, draft);
    FillRect(dc, &rect, GetSysColorBrush(COLOR_WINDOW));
    SetBkMode(dc, TRANSPARENT);
    SetTextColor(dc, GetSysColor(COLOR_WINDOWTEXT));
    TEXTMETRICW tm;
    GetTextMetricsW(dc, &tm);
    RECT message = rect;
    message.top = rect.bottom -= 3 * (tm.tmHeight + 3);
    wchar_t caption[384];
    Bounds b = {0};
    double total = 0;
    for (int i = 0; i < c->source.n; i++) {
        WallTrace w = c->source.segments[i];
        include(&b, w.a);
        include(&b, w.b);
    }
    for (int i = 0; i < c->n; i++)
        total += dist(c->walls[i].a, c->walls[i].b);
    if (c->n < 0)
        wcscpy(caption, L"Too many segments. Choose fewer layers.");
    else if (!c->n)
        wcscpy(caption, is(draft, "mode", "centerlines") ? L"No lines long enough."
                                                         : L"No wall pairs found. Check layers or spacing.");
    else {
        char size[64];
        wchar_t distance0[96];
        plan_length(size, total, plan());
        wide(distance0, COUNT(distance0), size);
        swprintf(caption, COUNT(caption), L"%d wall%ls\n%ls in all", c->n, c->n == 1 ? L"" : L"s", distance0);
    }
    DrawTextW(dc, caption, -1, &message, DT_CENTER | DT_NOPREFIX | DT_WORDBREAK);
    if (!b.valid || rect.right - rect.left < 30 || rect.bottom - rect.top < 30)
        return;
    int save = SaveDC(dc);
    IntersectClipRect(dc, rect.left, rect.top, rect.right, rect.bottom);
    V size = sub(b.hi, b.lo);
    double zoom =
        fmin((rect.right - rect.left - 28) / fmax(1, size.x), (rect.bottom - rect.top - 28) / fmax(1, size.y));
    V offset =
        sub(v((rect.right + rect.left) * .5, (rect.bottom + rect.top) * .5), mul(add(b.hi, b.lo), zoom * .5));
    SelectObject(dc, GetStockObject(DC_PEN));
    SetDCPenColor(dc, GetSysColor(COLOR_GRAYTEXT));
    for (int i = 0; i < c->source.n; i++) {
        WallTrace w = c->source.segments[i];
        POINT a = preview_tip(w.a, offset, zoom), end = preview_tip(w.b, offset, zoom);
        MoveToEx(dc, a.x, a.y, NULL);
        LineTo(dc, end.x, end.y);
    }
    SelectObject(dc, GetStockObject(DC_BRUSH));
    SetDCPenColor(dc, RGB(47, 125, 225));
    SetDCBrushColor(dc, RGB(162, 197, 242));
    for (int i = 0; i < c->n; i++) {
        WallTrace w = c->walls[i];
        V side = mul(perp(unit(sub(w.b, w.a))), w.thickness * .5);
        POINT q[4] = {preview_tip(add(w.a, side), offset, zoom), preview_tip(add(w.b, side), offset, zoom),
                      preview_tip(sub(w.b, side), offset, zoom), preview_tip(sub(w.a, side), offset, zoom)};
        Polygon(dc, q, 4);
    }
    if (save)
        RestoreDC(dc, save);
}

bool cad_walls_available(void) {
    Json *items = get(plan(), "cadImports");
    EACH (items, i)
        if (here(at(items, i)) && cad_source_data(plan(), at(items, i)))
            return true;
    for (int i = 0; i < selection_count(); i++)
        if (traceable(selected_at(i)))
            return true;
    return false;
}
bool convert_cad_walls(void) {
    static struct {
        bool single, hide;
        double minimum, maximum, gap;
    } last = {false, false, 2, 16, 0};
    Json *items = get(plan(), "cadImports"), *sources = node(ARRAY);
    const char *initial = NULL;
    for (int i = 0; i < selection_count(); i++)
        if (traceable(selected_at(i))) {
            Json *entry = push(sources, node(OBJECT));
            setstr(entry, "id", "_selection");
            setstr(entry, "name", "Selected CAD objects");
            initial = id(entry);
            break;
        }
    EACH (items, i) {
        Json *o = at(items, i);
        if (!here(o) || !cad_source_data(plan(), o))
            continue;
        Json *entry = push(sources, node(OBJECT));
        setstr(entry, "id", id(o));
        setstr(entry, "name", text(o, "name"));
        if (!initial || selected(o))
            initial = id(o);
    }
    if (!initial) {
        drop(sources);
        notice(L"Import a drawing on this floor or select CAD lines and polylines to convert.");
        return false;
    }
    Json *draft = node(OBJECT);
    setstr(draft, "source", initial);
    setstr(draft, "mode", last.single ? "centerlines" : "pairs");
    setnum(draft, "thickness", clamp(number(settings(plan()), "exteriorWallThickness", 6), .5, 48));
    setnum(draft, "min", last.minimum);
    setnum(draft, "max", last.maximum);
    setnum(draft, "join", 1);
    setnum(draft, "length", 6);
    setnum(draft, "gap", last.gap);
    setbool(draft, "hide", last.hide);
    const Setting fields[] = {
        {L"Source", "source", L"Drawing", CHOICE, 0, 0, 0, NULL, sources},
        {L"Source", "_layers", L"Layers with wall lines", ACTION_FIELD, 0, 0, 0, "Select Layers..."},
        {L"Source", "mode", L"Lines are", CHOICE, 0, 0, 0,
         "pairs=Wall faces (double lines)|centerlines=Centerlines (single lines)"},
        {L"Source", "thickness", L"Centerline wall thickness", POSITIVE, 6, .5, 48},
        {L"Source", "min", L"Thinnest wall", POSITIVE, 2, .5, 48},
        {L"Source", "max", L"Thickest wall", POSITIVE, 16, 1, 60},
        {L"Source", "gap", L"Close gaps up to", DISTANCE, 0, 0, 1200},
        {L"Source", "hide", L"Hide converted drawing layers", CHECK_BOX},
        {L"Options", "join", L"Join tolerance", DISTANCE, 1, 0, 120},
        {L"Options", "length", L"Minimum wall length", POSITIVE, 6, 1, 120000},
        {L"Options", "_note", L"Door and window gaps", READ_FIELD, 0, 0, 0,
         "Set the gap to zero to keep openings."},
        {L"Options", "_limit", L"Limits", READ_FIELD, 0, 0, 0,
         "16,384 segments and 4,096 walls per conversion."}};
    Conversion c = {.draft = draft};
    Inspector ui = {L"Convert CAD to Walls", draft, fields, COUNT(fields), app.main};
    ui.context = &c;
    ui.on_edit = trace_controls;
    ui.diagram = trace_preview;
    configure_source(&c, initial);
    int added = 0;
    if (inspect_settings(&ui)) {
        last.single = is(draft, "mode", "centerlines");
        last.minimum = num(draft, "min");
        last.maximum = num(draft, "max");
        last.gap = num(draft, "gap");
        last.hide = flag(draft, "hide");
        compute_traces(&c, draft);
        added = add_traces(c.walls, c.n);
        if (added > 0) {
            if (last.hide)
                hide_sources(&c.source);
            select_one(NULL);
        } else if (added < 0)
            notice(L"This conversion is too large. Select fewer layers or lines.");
        else if (c.n)
            notice(L"The selected lines are already covered by walls.");
        else
            notice(L"No walls found. Check the drawing, layers, line type and thickness range.");
    }
    clear_source(&c.source);
    free(c.walls);
    drop(sources);
    drop(draft);
    return added > 0;
}
