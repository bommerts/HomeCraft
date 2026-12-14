#include "exchange.h"

/* Both CAD line joining and terrain perimeters use the same endpoint index.
   Sorting keeps the first-seen order at junctions and avoids quadratic scans
   when a survey contains thousands of segments sharing one endpoint. */
typedef struct {
    Json *shape;
    V *p;
    int n, index, link[2];
    bool used;
} Piece;
typedef struct {
    V p;
    int i, side, next;
} RunEnd;
typedef struct {
    int start, n, order;
} RunGroup;
typedef void (*RunVisitor)(void *ctx, Json *shape, const V *pts, int n, bool closed);
static int by_end(const void *a, const void *b) {
    const RunEnd *x = a, *y = b;
    if (x->p.x != y->p.x)
        return x->p.x < y->p.x ? -1 : 1;
    if (x->p.y != y->p.y)
        return x->p.y < y->p.y ? -1 : 1;
    return x->i != y->i ? x->i - y->i : x->side - y->side;
}
static int style_order(Json *a, Json *b) {
    int i = (int)num(a, "l") - (int)num(b, "l");
    if (!i)
        i = strcmp(text(a, "c"), text(b, "c"));
    if (!i)
        i = strcmp(text(a, "dash"), text(b, "dash"));
    if (!i)
        i = (int)number(a, "lw", -1) - (int)number(b, "lw", -1);
    return i;
}
static int by_style(const void *a, const void *b) {
    const Piece *x = a, *y = b;
    int c = style_order(x->shape, y->shape);
    return c ? c : x->index - y->index;
}
static int by_order(const void *a, const void *b) {
    return ((const RunGroup *)a)->order - ((const RunGroup *)b)->order;
}
static V endpoint(V p, double tol) {
    return tol > 0 ? v(floor(p.x / tol + .5), floor(p.y / tol + .5)) : p;
}
static bool equal_v(V a, V b) {
    return a.x == b.x && a.y == b.y;
}
static void reverse_coords(V *p, int n) {
    for (int i = 0, j = n - 1; i < j; i++, j--) {
        V temp = p[i];
        p[i] = p[j];
        p[j] = temp;
    }
}
static int extend_run(Piece *pieces, RunEnd *ends, int n, int from, V *out, int size) {
    for (;;) {
        int k = ends[from].next;
        while (k < n && equal_v(ends[from].p, ends[k].p) && pieces[ends[k].i].used)
            k++;
        ends[from].next = k;
        if (k >= n || !equal_v(ends[from].p, ends[k].p))
            return size;
        Piece *hit = &pieces[ends[k].i];
        hit->used = true;
        bool back = ends[k].side != 0;
        for (int i = 1; i < hit->n; i++)
            out[size++] = hit->p[back ? hit->n - 1 - i : i];
        from = hit->link[!back];
    }
}
static void join_pieces(Piece *p, int n, double tolerance, RunVisitor emit, void *ctx) {
    if (!n)
        return;
    bool terrain = tolerance > 0;
    int total = 0, ng = 0;
    RunGroup *groups = resize(NULL, (size_t)n * sizeof *groups);
    if (!terrain)
        qsort(p, n, sizeof *p, by_style);
    for (int i = 0; i < n; i++) {
        total += p[i].n;
        if (!i || (!terrain && style_order(p[i - 1].shape, p[i].shape)))
            groups[ng++] = (RunGroup){i, 0, p[i].index};
        groups[ng - 1].n++;
    }
    qsort(groups, ng, sizeof *groups, by_order);
    RunEnd *ends = resize(NULL, (size_t)n * 2 * sizeof *ends);
    V *run = resize(NULL, (size_t)total * sizeof *run);
    for (int g = 0; g < ng; g++) {
        Piece *parts = p + groups[g].start;
        int m = groups[g].n;
        for (int i = 0; i < m; i++)
            for (int j = 0; j < 2; j++)
                ends[i * 2 + j] = (RunEnd){endpoint(parts[i].p[j ? parts[i].n - 1 : 0], tolerance), i, j, 0};
        qsort(ends, m * 2, sizeof *ends, by_end);
        int start = 0;
        for (int i = 0; i < m * 2; i++) {
            if (!i || !equal_v(ends[i].p, ends[i - 1].p))
                start = i;
            ends[i].next = start;
            parts[ends[i].i].link[ends[i].side] = start;
        }
        for (int i = 0; i < m; i++) {
            Piece *part = parts + i;
            if (part->used)
                continue;
            part->used = true;
            memcpy(run, part->p, (size_t)part->n * sizeof *run);
            int size = extend_run(parts, ends, 2 * m, part->link[1], run, part->n);
            reverse_coords(run, size);
            size = extend_run(parts, ends, 2 * m, part->link[0], run, size);
            if (!terrain)
                reverse_coords(run, size);
            bool closed = size > 3 && equal_v(endpoint(run[0], tolerance), endpoint(run[size - 1], tolerance));
            emit(ctx, part->shape, run, size - closed, closed);
            part->shape = NULL;
        }
    }
    for (int i = 0; i < n; i++)
        drop(p[i].shape);
    free(groups);
    free(ends);
    free(run);
}
static void coordinate(Json *a, double x) {
    Json *value = push(a, node(NUMBER));
    value->number = x;
}
static void chained_shape(void *ctx, Json *shape, const V *pts, int n, bool closed) {
    Json *values = put(shape, "p", node(ARRAY));
    for (int i = 0; i < n; i++) {
        coordinate(values, pts[i].x);
        coordinate(values, pts[i].y);
    }
    if (closed)
        setnum(shape, "closed", 1);
    push(ctx, shape);
}
static void chain_lines(Json *a) {
    int n = 0, keep = 0;
    Piece *lines = resize(NULL, (size_t)count(a) * sizeof *lines);
    V *points = resize(NULL, (size_t)count(a) * 2 * sizeof *points);
    EACH (a, i) {
        Json *o = at(a, i), *values = get(o, "p");
        if (count(values) == 4 && !num(o, "closed") && !num(o, "fill") && !get(o, "h")) {
            V start = v(at(values, 0)->number, at(values, 1)->number),
              end = v(at(values, 2)->number, at(values, 3)->number);
            if (!equal_v(start, end)) {
                points[2 * n] = start;
                points[2 * n + 1] = end;
                lines[n] = (Piece){o, points + 2 * n, 2, i};
                n++;
                continue;
            }
        }
        a->child[keep++] = o;
    }
    a->n = keep;
    join_pieces(lines, n, 0, chained_shape, a);
    free(points);
    free(lines);
}
static double round3(double x) {
    return floor(x * 1000 + .5) / 1000;
}
static double round5(double x) {
    return floor(x * 100000 + .5) / 100000;
}
typedef enum { SKIP, STORE, PERIMETER, ELEVATION } DxfUse;
typedef struct {
    DxfFile *file;
    Json *options;
    int *indices;
    DxfUse *uses;
    const DxfUnit *unit;
    Bounds ext;
    int count, budget;
    V origin, at;
    bool failed;
} Drawing;
static void prepare_drawing(Drawing *job, DxfFile *file, Json *options) {
    const char *units = text(options, "units");
    *job = (Drawing){
        .file = file, .options = options, .unit = *units ? dxf_unit(units) : dxf_guess(file), .budget = 980000};
    Json *layers = file->layers, *hidden = get(options, "hidden"), *convert = get(options, "convert");
    job->indices = resize(NULL, (size_t)count(layers) * sizeof *job->indices);
    job->uses = resize(NULL, (size_t)file->count * sizeof *job->uses);
    DxfUse *mode = resize(NULL, (size_t)count(layers) * sizeof *mode);
    EACH (layers, j) {
        const char *name = text(at(layers, j), "name"), *key = text(convert, name);
        mode[j] = SAME(key, "perimeter") ? PERIMETER : SAME(key, "elevation") ? ELEVATION : STORE;
        EACH (hidden, k)
            if (SAME(name, str(at(hidden, k)))) {
                mode[j] = SKIP;
                break;
            }
        job->indices[j] = -1;
    }
    bool labels = option(options, "text", true), points = option(options, "points", true),
         fills = option(options, "fills", true);
    for (int i = 0; i < file->count; i++) {
        DxfItem *e = &file->items[i];
        DxfUse use = mode[e->layer];
        if (use != SKIP && !e->skip) {
            bool convertible = (e->kind == IMPORT_PATH || e->kind == IMPORT_POINT) && !e->fill && !e->hatch;
            if (!convertible || use == STORE) {
                use = STORE;
                if ((e->kind == IMPORT_LABEL && !labels) || (e->kind == IMPORT_POINT && !points) ||
                    ((e->fill || e->hatch) && !fills))
                    use = SKIP;
            }
        } else
            use = SKIP;
        job->uses[i] = use;
        if (use == SKIP)
            continue;
        dxf_bounds(&job->ext, e);
        if (use == STORE) {
            job->count++;
            job->indices[e->layer] = 0;
        }
    }
    free(mode);
    job->origin = mul(v(job->ext.lo.x, -job->ext.hi.y), job->unit->scale);
    job->at = job->origin;
    if (length(mul(sub(job->ext.hi, job->ext.lo), job->unit->scale)) > 1e10)
        job->failed = true;
}
static void dispose_drawing(Drawing *job) {
    free(job->indices);
    free(job->uses);
}
static V local_pos(Drawing *job, V p) {
    double scale = job->unit->scale;
    return v((p.x - job->ext.lo.x) * scale, (job->ext.hi.y - p.y) * scale);
}
static V packed_pos(Drawing *job, V p) {
    V q = local_pos(job, p);
    return v(round3(q.x), round3(q.y));
}
static void set_rgb(Json *o, const char *key, uint32_t rgb) {
    char s[8];
    snprintf(s, sizeof s, "#%06x", rgb & 0xffffff);
    setstr(o, key, s);
}
static Json *pack_shape(Drawing *job, Json *out, DxfItem *e, const char *kind) {
    Json *l = at(job->file->layers, e->layer);
    Json *s = push(out, node(OBJECT));
    setnum(s, "l", job->indices[e->layer]);
    if (e->rgb != color(text(l, "color"), 0x1f1f1f))
        set_rgb(s, "c", e->rgb);
    if (*e->dash && !is(l, "dash", e->dash))
        setstr(s, "dash", e->dash);
    if (e->weight >= 0 && e->weight != number(l, "lw", -1))
        setnum(s, "lw", e->weight);
    setstr(s, "t", kind);
    return s;
}
static void charge(Drawing *job, int amount) {
    job->budget -= amount;
    if (job->budget < 0)
        job->failed = true;
}
static void pack_arc(Drawing *job, Json *out, DxfItem *e, V c, double r, double end, double span0) {
    Json *o = pack_shape(job, out, e, "ar");
    setxy(o, packed_pos(job, c));
    setnum(o, "r", round3(r * job->unit->scale));
    setnum(o, "a0", round5(-end));
    setnum(o, "a1", round5(-end + fabs(span0)));
    charge(job, count(o) + 1);
}
static void pack_path(Drawing *job, Json *out, DxfItem *e, int first, int end, bool whole) {
    if (end <= first || job->failed)
        return;
    charge(job, (end - first + 1) * 2);
    if (job->failed)
        return;
    Json *o = pack_shape(job, out, e, "pl"), *path = put(o, "p", node(ARRAY));
    for (int i = first; i <= end; i++) {
        V p = packed_pos(job, e->v[i % e->n].pos);
        coordinate(path, p.x);
        coordinate(path, p.y);
    }
    if (whole && e->closed)
        setnum(o, "closed", 1);
    if (e->fill)
        setnum(o, "fill", 1);
    if (e->hatch) {
        Json *h = put(o, "h", node(ARRAY));
        coordinate(h, round3(e->angle * 180 / PI));
        coordinate(h, round3(e->spacing * job->unit->scale));
        charge(job, 2);
    }
    charge(job, count(o) + 1);
}
static void pack_item(Drawing *job, Json *out, DxfItem *e) {
    double scale = job->unit->scale;
    if (e->kind == IMPORT_PATH) {
        int start = 0, n = e->n - !e->closed;
        if (!e->fill && !e->hatch) {
            for (int i = 0; i < n && !job->failed; i++) {
                DxfVertex a = e->v[i], b = e->v[(i + 1) % e->n];
                V c;
                double rad, angle, sweep;
                if (!dxf_bulge(a.pos, b.pos, a.bulge, &c, &rad, &angle, &sweep))
                    continue;
                pack_path(job, out, e, start, i, false);
                V arm = sub(sweep < 0 ? a.pos : b.pos, c);
                pack_arc(job, out, e, c, rad, atan2(arm.y, arm.x), sweep);
                start = i + 1;
            }
        }
        pack_path(job, out, e, start, start ? n : e->n - 1, !start);
    } else if (e->kind == IMPORT_ARC) {
        double end = fmod(e->angle + e->sweep, 2 * PI);
        if (end > 2 * PI - 1e-12)
            end = 0;
        pack_arc(job, out, e, e->anchor, e->radius, end, e->sweep);
    } else {
        Json *s = pack_shape(job, out, e,
                             e->kind == IMPORT_POINT   ? "pt"
                             : e->kind == IMPORT_LABEL ? "tx"
                                                       : "ci");
        setxy(s, packed_pos(job, e->anchor));
        if (e->kind == IMPORT_LABEL) {
            setnum(s, "h", round3(e->height * scale));
            setstr(s, "s", e->label);
            if (e->angle)
                setnum(s, "r", round5(-e->angle));
            if (e->align)
                setstr(s, "ha", e->align == 1 ? "c" : "r");
            if (e->baseline)
                setstr(s, "va", e->baseline == 1 ? "m" : "t");
        } else if (e->kind == IMPORT_CIRCLE) {
            setnum(s, "r", round3(e->radius * scale));
            if (e->fill)
                setnum(s, "fill", 1);
        }
        charge(job, count(s) + 1);
    }
}
static Json *pack_drawing(Drawing *job, const char *key, const char *name) {
    if (job->failed)
        return NULL;
    DxfFile *file = job->file;
    Json *data = node(OBJECT);
    setnum(data, "v", 2);
    setstr(data, "id", key);
    setstr(data, "name", name);
    setstr(data, "units", job->unit->id);
    Json *layers = put(data, "layers", node(ARRAY));
    EACH (file->layers, j) {
        if (job->indices[j] < 0)
            continue;
        job->indices[j] = count(layers);
        Json *l = at(file->layers, j), *o = push(layers, node(OBJECT));
        setstr(o, "name", text(l, "name"));
        setstr(o, "color", text(l, "color"));
        if (*text(l, "dash"))
            setstr(o, "dash", text(l, "dash"));
        if (get(l, "lw"))
            setnum(o, "lw", num(l, "lw"));
        charge(job, count(o) + 1);
    }
    Json *shapes = put(data, "shapes", node(ARRAY));
    for (int i = 0; i < file->count && !job->failed; i++)
        if (job->uses[i] == STORE)
            pack_item(job, shapes, &file->items[i]);
    if (job->failed) {
        drop(data);
        return NULL;
    }
    if (option(job->options, "join", true))
        chain_lines(shapes);
    setnum(data, "count", job->count);
    V size = mul(sub(job->ext.hi, job->ext.lo), job->unit->scale);
    setnum(data, "w", round3(size.x));
    setnum(data, "h", round3(size.y));
    return data;
}
Json *dxf_data(DxfFile *file, const char *key, const char *name, Json *options, V *origin) {
    if (!file)
        return NULL;
    Drawing job;
    prepare_drawing(&job, file, options);
    if (origin)
        *origin = job.origin;
    Json *result = pack_drawing(&job, key, name);
    dispose_drawing(&job);
    return result;
}

typedef struct {
    V *vertices;
    int n;
    double score;
    bool closed;
} Outline;
static void perimeter_candidate(void *ctx, Json *unused, const V *pts, int n, bool closed) {
    Outline *best = ctx;
    (void)unused;
    if (n < 3 || (!closed && best->closed))
        return;
    double area = fabs(ring_area(pts, n));
    if (area <= 1)
        return;
    double score = area;
    if (!closed) {
        score = 0;
        for (int i = 1; i < n; i++)
            score += dist(pts[i], pts[i - 1]);
    }
    if (closed == best->closed && score <= best->score)
        return;
    best->n = n;
    best->closed = closed;
    best->score = score;
    best->vertices = resize(best->vertices, (size_t)n * sizeof *pts);
    memcpy(best->vertices, pts, (size_t)n * sizeof *pts);
}
static V plan_pos(Drawing *job, V p) {
    V q = add(job->at, local_pos(job, p));
    if (!isfinite(q.x + q.y) || fabs(q.x) > 1e7 || fabs(q.y) > 1e7)
        job->failed = true;
    return q;
}
static void survey_point(Drawing *job, Json *t, V p, double z) {
    charge(job, 6);
    if (job->failed)
        return;
    double height = round3(z * job->unit->scale);
    if (fabs(height) > 1e7)
        job->failed = true;
    Json *o = create(t, "points", NULL);
    setpt(o, "p", p);
    setnum(o, "z", height);
}
static V *survey_path(Drawing *job, DxfItem *e, int *size) {
    int capacity = e->n, n = 0;
    V *pts = resize(NULL, (size_t)capacity * sizeof *pts);
    for (int i = 0; i < e->n && !job->failed; i++) {
        DxfVertex a = e->v[i], b = e->v[(i + 1) % e->n];
        V c = {0};
        double radius = 0, start = 0, sweep = 0;
        int steps = 1;
        if ((e->closed || i + 1 < e->n) && dxf_bulge(a.pos, b.pos, a.bulge, &c, &radius, &start, &sweep))
            steps = (int)fmax(2, ceil(fabs(sweep) * 24 / PI));
        charge(job, steps * 3);
        if (job->failed)
            break;
        if (n + steps > capacity) {
            capacity = 2 * (n + steps);
            pts = resize(pts, (size_t)capacity * sizeof *pts);
        }
        pts[n++] = plan_pos(job, a.pos);
        for (int j = 1; j < steps; j++)
            pts[n++] = plan_pos(job, add(c, rotate(v(radius, 0), start + sweep * j / steps)));
    }
    *size = n;
    return pts;
}
static int survey_order(const void *left, const void *right) {
    const DxfVertex *a = *(DxfVertex *const *)left, *b = *(DxfVertex *const *)right;
    if (a->pos.x != b->pos.x)
        return a->pos.x < b->pos.x ? -1 : 1;
    if (a->pos.y != b->pos.y)
        return a->pos.y < b->pos.y ? -1 : 1;
    return (a->z > b->z) - (a->z < b->z);
}
static Json *terrain_data(Drawing *job) {
    DxfFile *file = job->file;
    /* Adjacent faces share survey stations. Collect references only for the selected mesh layers. */
    size_t capacity = 0, stations = 0;
    for (int i = 0; i < file->count; i++)
        if (job->uses[i] == ELEVATION && file->items[i].mesh)
            capacity += file->items[i].n;
    DxfVertex **mesh = capacity ? resize(NULL, capacity * sizeof *mesh) : NULL;
    Json *t = node(OBJECT);
    Piece *open = NULL;
    int parts = 0;
    Outline best = {0};
    Bounds ext = {0};
    bool perimeter = false;
    for (int i = 0; i < file->count && !job->failed; i++) {
        DxfUse use = job->uses[i];
        if (use != ELEVATION && use != PERIMETER)
            continue;
        DxfItem *e = &file->items[i];
        if (e->kind == IMPORT_POINT) {
            if (use == ELEVATION) {
                V pos = plan_pos(job, e->anchor);
                include(&ext, pos);
                survey_point(job, t, pos, e->z);
            }
            continue;
        }
        if (use == ELEVATION && e->mesh) {
            for (int k = 0; k < e->n; k++)
                mesh[stations++] = e->v + k;
            continue;
        }
        bool flat = true;
        for (int k = 1; k < e->n; k++)
            if (fabs(e->v[k].z - e->v[0].z) > 1e-9)
                flat = false;
        if (use == ELEVATION && !flat) {
            for (int k = 0; k < e->n && !job->failed; k++) {
                V pos = plan_pos(job, e->v[k].pos);
                include(&ext, pos);
                survey_point(job, t, pos, e->v[k].z);
            }
            continue;
        }
        int n = 0;
        V *pts = survey_path(job, e, &n);
        if (job->failed || n < 2) {
            free(pts);
            continue;
        }
        if (use == PERIMETER) {
            perimeter = true;
            if (e->closed)
                perimeter_candidate(&best, NULL, pts, n, true);
            else {
                if (!parts || !(parts & (parts - 1)))
                    open = resize(open, (size_t)(parts ? parts * 2 : 1) * sizeof *open);
                open[parts++] = (Piece){NULL, pts, n, i};
                pts = NULL;
            }
        } else {
            charge(job, 5);
            double z = round3(e->v[0].z * job->unit->scale);
            if (fabs(z) > 1e7)
                job->failed = true;
            Json *o = create(t, "lines", NULL), *path = put(o, "pts", node(ARRAY));
            setnum(o, "z", z);
            if (e->closed && n > 2)
                setbool(o, "closed", true);
            for (int k = 0; k < n; k++) {
                include(&ext, pts[k]);
                push(path, point(pts[k]));
            }
        }
        free(pts);
    }
    if (!job->failed && stations) {
        qsort(mesh, stations, sizeof *mesh, survey_order);
        for (size_t i = 0; i < stations && !job->failed; i++) {
            if (i && !survey_order(mesh + i - 1, mesh + i))
                continue;
            V pos = plan_pos(job, mesh[i]->pos);
            include(&ext, pos);
            survey_point(job, t, pos, mesh[i]->z);
        }
    }
    free(mesh);
    if (!job->failed)
        join_pieces(open, parts, .5, perimeter_candidate, &best);
    for (int i = 0; i < parts; i++)
        free(open[i].p);
    free(open);
    if (best.n) {
        Json *ring = put(t, "perimeter", node(ARRAY));
        for (int i = 0; i < best.n; i++)
            push(ring, point(v(round3(best.vertices[i].x), round3(best.vertices[i].y))));
    } else if (perimeter)
        job->failed = true;
    else if (ext.valid && !count(property(plan(), "terrain.perimeter")) && ext.hi.x - ext.lo.x > 1 &&
             ext.hi.y - ext.lo.y > 1) {
        Json *ring = put(t, "perimeter", node(ARRAY));
        V lo = sub(ext.lo, v(12, 12)), hi = add(ext.hi, v(12, 12));
        push(ring, point(lo));
        push(ring, point(v(hi.x, lo.y)));
        push(ring, point(hi));
        push(ring, point(v(lo.x, hi.y)));
    }
    free(best.vertices);
    return t;
}
static void move_items(Json *dst, Json *src, const char *key) {
    Json *values = get(src, key);
    if (count(values)) {
        Json *a = ensure(dst, key, ARRAY);
        EACH (values, i)
            push(a, at(values, i));
        values->n = 0;
    }
}
static void apply_survey(Json *t) {
    if (!count(t))
        return;
    Json *terrain = terrain_edit();
    if (get(t, "perimeter"))
        put(terrain, "perimeter", copy(get(t, "perimeter")));
    move_items(terrain, t, "points");
    move_items(terrain, t, "lines");
}

typedef struct {
    Drawing *job;
    Json *staged;
    const char *level;
    int objects, vertices;
} Editable;
static Json *make_shape(Editable *ed, DxfItem *e, const char *kind, int vertices) {
    Drawing *job = ed->job;
    if (vertices > 65536 || ++ed->objects > 10000 || (ed->vertices += vertices) > 100000) {
        job->failed = true;
        return NULL;
    }
    charge(job, 16 + vertices * 3);
    bool label = SAME(kind, "text");
    Json *o = create(ed->staged, label ? "annotations" : "cadShapes", ed->level);
    Json *l = at(job->file->layers, e->layer);
    const char *name = text(l, "name"), *key = text(get(job->options, "layerMap"), name);
    setstr(o, "kind", kind);
    setstr(o, "layer", *key ? key : "cad-import");
    setstr(o, "dxfLayer", name);
    set_rgb(o, "color", e->rgb);
    if (!label) {
        put(o, "pts", node(ARRAY));
        const char *dash = *e->dash ? e->dash : text(l, "dash");
        if (*dash)
            setstr(o, "dash", SAME(dash, "dot") ? "dotted" : dash);
        double weight = e->weight >= 0 ? e->weight : number(l, "lw", -1);
        if (weight >= 0)
            setnum(o, "weight", clamp(weight / 25, .25, 24));
        if (e->fill)
            set_rgb(o, "fill", e->rgb);
        if (e->hatch) {
            setnum(o, "hatchAngle", -e->angle);
            setnum(o, "hatchSpacing", e->spacing * job->unit->scale);
        }
    }
    return o;
}
static void editable_path(Editable *ed, DxfItem *e) {
    Drawing *job = ed->job;
    int edges = e->n - !e->closed;
    bool curved = false;
    for (int i = 0; i < edges; i++)
        if (fabs(e->v[i].bulge) > 1e-9)
            curved = true;
    if (!curved) {
        const char *kind = !e->closed && e->n == 2 ? "line" : "polyline";
        Json *o = make_shape(ed, e, kind, e->n);
        if (!o)
            return;
        for (int i = 0; i < e->n; i++)
            push(get(o, "pts"), point(plan_pos(job, e->v[i].pos)));
        if (e->closed)
            setbool(o, "closed", true);
    } else {
        for (int i = 0; i < edges && !job->failed; i++) {
            V a = plan_pos(job, e->v[i].pos), b = plan_pos(job, e->v[(i + 1) % e->n].pos);
            if (dist(a, b) < .00001)
                continue;
            double t = e->v[i].bulge;
            bool arc = fabs(t) > 1e-9;
            Json *pts = get(make_shape(ed, e, arc ? "arc" : "line", arc ? 3 : 2), "pts");
            if (!pts)
                return;
            push(pts, point(a));
            if (arc) {
                V mid = add(mul(add(a, b), .5), mul(perp(sub(b, a)), t * .5));
                if (fabs(mid.x) > 1e7 || fabs(mid.y) > 1e7)
                    job->failed = true;
                push(pts, point(mid));
            }
            push(pts, point(b));
        }
    }
}
static void editable_item(Editable *ed, DxfItem *e) {
    Drawing *job = ed->job;
    if (e->kind == IMPORT_PATH && !e->ellipse) {
        editable_path(ed, e);
        return;
    }
    double scale = job->unit->scale;
    if (e->kind == IMPORT_LABEL) {
        Json *o = make_shape(ed, e, "text", 0);
        if (!o)
            return;
        setpt(o, "at", plan_pos(job, e->anchor));
        setstr(o, "text", e->label);
        setnum(o, "size", e->height * scale);
        setnum(o, "angle", -e->angle);
        setstr(o, "align", e->align == 1 ? "center" : e->align == 2 ? "right" : "left");
    } else if (e->kind == IMPORT_ARC && e->sweep < 2 * PI - 1e-9) {
        Json *pts = get(make_shape(ed, e, "arc", 3), "pts");
        if (!pts)
            return;
        for (int k = 0; k < 3; k++) {
            V p = add(e->anchor, rotate(v(e->radius, 0), e->angle + e->sweep * k * .5));
            push(pts, point(plan_pos(job, p)));
        }
    } else {
        Json *o = make_shape(ed, e, e->ellipse ? "ellipse" : e->kind == IMPORT_POINT ? "point" : "circle", 1);
        if (!o)
            return;
        push(get(o, "pts"), point(plan_pos(job, e->anchor)));
        if (e->ellipse) {
            setnum(o, "rx", e->radius * scale);
            setnum(o, "ry", e->height * scale);
            setnum(o, "rot", -e->angle);
        } else if (e->kind != IMPORT_POINT)
            setnum(o, "r", e->radius * scale);
    }
}
static Json *filtered_map(Json *data, Json *options) {
    Json *layers = get(data, "layers"), *map = get(options, "layerMap"), *filtered = node(OBJECT);
    if (map)
        EACH (layers, i) {
            const char *name = text(at(layers, i), "name"), *key = text(map, name);
            if (*key && !SAME(key, "cad-import"))
                setstr(filtered, name, key);
        }
    return filtered;
}
/* Stage drawings, annotations and site geometry together. A failed conversion
   or empty layer selection cannot leave half a drawing in the plan. */
static bool apply_drawing(DxfFile *file, const char *name, Json *options, bool interactive) {
    Json *levels = get(plan(), "levels");
    Json *target = *text(options, "levelId") ? find_id(levels, text(options, "levelId")) : floor_data();
    if (!file || !target)
        return false;
    Drawing job;
    prepare_drawing(&job, file, options);
    if (is(options, "placement", "beside")) {
        Bounds b = drawing_bounds(plan(), id(target));
        job.at = b.valid ? v(floor(b.hi.x + 120.5), floor(b.lo.y + .5)) : v(0, 0);
    } else if (is(options, "placement", "origin"))
        job.at = v(0, 0);
    if (!job.ext.valid || fabs(job.at.x) > 1e10 || fabs(job.at.y) > 1e10)
        job.failed = true;
    Json *survey = terrain_data(&job), *placed = NULL;
    bool imported = false;
    if (job.count && !job.failed) {
        if (is(options, "mode", "editable")) {
            Editable edit = {&job, node(OBJECT), id(target)};
            for (int i = 0; i < file->count && !job.failed; i++)
                if (job.uses[i] == STORE)
                    editable_item(&edit, &file->items[i]);
            if (!job.failed && edit.objects) {
                move_items(plan(), edit.staged, "cadShapes");
                move_items(plan(), edit.staged, "annotations");
                imported = true;
            }
            drop(edit.staged);
        } else {
            Json *serial = node(OBJECT);
            assign_entity_id(serial, "cadData");
            Json *data = pack_drawing(&job, id(serial), name);
            drop(serial);
            if (data) {
                Json *map = filtered_map(data, options);
                placed = place_import(plan(), data, id(target), job.at, map);
                drop(map);
                if (placed) {
                    char title[1024];
                    snprintf(title, sizeof title, "%s", name);
                    char *ext = strrchr(title, '.');
                    if (ext && (!_stricmp(ext, ".dxf") || !_stricmp(ext, ".dwg")))
                        *ext = 0;
                    setstr(placed, "name", title);
                    imported = true;
                }
                drop(data);
            }
        }
        if (!imported)
            job.failed = true;
    }
    if (!job.failed && count(survey)) {
        apply_survey(survey);
        if (!imported)
            target = site_floor(plan());
        imported = true;
    }
    if (interactive && imported) {
        EACH (levels, i)
            if (at(levels, i) == target && i != app.level)
                change_floor(i);
        set_tool(SELECT_TOOL);
        select_one(placed);
    }
    dispose_drawing(&job);
    drop(survey);
    return imported;
}
bool import_dxf(const wchar_t *path) {
    DxfFile *file = read_dxf(path);
    if (!file)
        return false;
    Json *options = node(OBJECT);
    setstr(options, "mode", "editable");
    if (!file->units)
        setstr(options, "units", "in");
    bool ok = apply_drawing(file, "Drawing", options, false);
    free_dxf(file);
    drop(options);
    return ok;
}

typedef struct {
    DxfFile *file;
    Json *draft, *layers;
} ImportOptions;
static void choose_layers(HWND h, Json *changes, void *ctx) {
    ImportOptions *s = ctx;
    enable_inspector_field(h, "join", !is(changes, "mode", "editable"));
    if (flag(changes, "_layers"))
        edit_import_layers(h, s->layers, NULL, s->draft, CAD_MAP_NEW);
}
typedef struct {
    V center, origin;
    double zoom;
} DxfView;
static POINT preview_pos(DxfView view, V p) {
    V q = mul(sub(p, view.center), view.zoom);
    return (POINT){(LONG)round(view.origin.x + q.x), (LONG)round(view.origin.y - q.y)};
}
static void preview_shape(HDC dc, DxfView view, DxfItem *e, int *budget) {
    uint32_t c = cad_paper_color(e->rgb, e->fill, false);
    COLORREF ink = RGB(c >> 16, c >> 8, c);
    SetDCPenColor(dc, ink);
    SetDCBrushColor(dc, ink);
    if (e->kind == IMPORT_POINT || e->kind == IMPORT_LABEL) {
        POINT anchor = preview_pos(view, e->anchor);
        MoveToEx(dc, anchor.x - 2, anchor.y, NULL);
        LineTo(dc, anchor.x + 3, anchor.y);
        if (e->kind == IMPORT_POINT) {
            MoveToEx(dc, anchor.x, anchor.y - 2, NULL);
            LineTo(dc, anchor.x, anchor.y + 3);
        }
        *budget -= 2;
        return;
    }
    POINT *pts = NULL;
    int n = 0;
    if (e->kind == IMPORT_PATH) {
        int cap = 0;
        for (int i = 0; i < e->n && n < *budget; i++) {
            DxfVertex a = e->v[i], b = e->v[(i + 1) % e->n];
            if (n + 49 > cap) {
                cap = 2 * (n + 49);
                pts = resize(pts, (size_t)cap * sizeof *pts);
            }
            pts[n++] = preview_pos(view, a.pos);
            double radius, start, span;
            V center;
            if ((i + 1 < e->n || e->closed) &&
                dxf_bulge(a.pos, b.pos, a.bulge, &center, &radius, &start, &span)) {
                int segments = (int)fmax(2, ceil(fabs(span) * 24 / PI));
                for (int k = 1; k < segments; k++)
                    pts[n++] =
                        preview_pos(view, add(center, rotate(v(radius, 0), start + span * k / segments)));
            }
        }
        if (e->closed && n > 1 && n < *budget) {
            pts[n] = pts[0];
            n++;
        }
    } else {
        pts = resize(NULL, 65 * sizeof *pts);
        for (int i = 0; i <= 64; i++) {
            double angle = e->angle + (e->kind == IMPORT_ARC ? e->sweep : 2 * PI) * i / 64;
            pts[n++] = preview_pos(view, add(e->anchor, rotate(v(e->radius, 0), angle)));
        }
    }
    if (n >= 3 && e->fill)
        Polygon(dc, pts, n);
    else if (n >= 2)
        Polyline(dc, pts, n);
    *budget -= n;
    free(pts);
}
static void dxf_preview(HDC dc, RECT r, Json *draft, void *ctx) {
    ImportOptions *s = ctx;
    Drawing job;
    prepare_drawing(&job, s->file, draft);
    TEXTMETRICW tm;
    GetTextMetricsW(dc, &tm);
    FillRect(dc, &r, GetSysColorBrush(COLOR_WINDOW));
    RECT status0 = r;
    status0.top = r.bottom -= 3 * (tm.tmHeight + 2) + 4;
    V size = sub(job.ext.hi, job.ext.lo);
    int budget = 60000, converted = 0;
    bool z = false;
    if (job.ext.valid && r.bottom - r.top > 28 && r.right - r.left > 28) {
        double zoom =
            fmin((r.right - r.left - 22) / fmax(size.x, .001), (r.bottom - r.top - 22) / fmax(size.y, .001));
        DxfView view = {mul(add(job.ext.hi, job.ext.lo), .5),
                        v((r.left + r.right) * .5, (r.top + r.bottom) * .5), zoom};
        int saved = SaveDC(dc);
        SelectObject(dc, GetStockObject(DC_PEN));
        SelectObject(dc, GetStockObject(DC_BRUSH));
        for (int i = 0; i < s->file->count; i++) {
            DxfItem *e = &s->file->items[i];
            if (job.uses[i] == SKIP)
                continue;
            if (job.uses[i] == ELEVATION || job.uses[i] == PERIMETER) {
                converted++;
                if (job.uses[i] == ELEVATION) {
                    if (e->z)
                        z = true;
                    for (int j = 0; !z && j < e->n; j++)
                        z = e->v[j].z != 0;
                }
            }
            if (budget > 0)
                preview_shape(dc, view, e, &budget);
        }
        if (saved)
            RestoreDC(dc, saved);
    }
    char label[512], width[64], height[64];
    plan_length(width, size.x * job.unit->scale, plan());
    plan_length(height, size.y * job.unit->scale, plan());
    const char *tip = "";
    if (!job.ext.valid)
        tip = "No objects selected";
    else if (is(draft, "placement", "keep") && fmax(fabs(job.origin.x), fabs(job.origin.y)) > 60000)
        tip = "Far from plan origin";
    else if (converted && !z) {
        Json *map = get(draft, "convert");
        EACH (map, j)
            if (SAME(str(at(map, j)), "elevation"))
                tip = "All elevations are zero";
    }
    if (!*tip && budget <= 0)
        tip = "Preview simplified";
    snprintf(label, sizeof label, "%s x %s\n%d CAD objects, %d for terrain\n%s", width, height, job.count,
             converted, tip);
    wchar_t caption[512];
    wide(caption, COUNT(caption), label);
    SetTextColor(dc, GetSysColor(COLOR_WINDOWTEXT));
    SetBkMode(dc, TRANSPARENT);
    DrawTextW(dc, caption, -1, &status0, DT_CENTER | DT_NOPREFIX | DT_END_ELLIPSIS);
    dispose_drawing(&job);
}
static Json *drawing_defaults(DxfFile *file, Json *layers) {
    Json *options = node(OBJECT);
    setstr(options, "units", dxf_guess(file)->id);
    setstr(options, "levelId", level_id());
    setstr(options, "mode", "group");
    setstr(options, "placement", drawing_bounds(plan(), level_id()).valid ? "beside" : "origin");
    setbool(options, "points", false);
    setbool(options, "text", true);
    setbool(options, "fills", true);
    setbool(options, "join", true);
    Json *hidden = put(options, "hidden", node(ARRAY));
    EACH (file->layers, i) {
        Json *l = at(file->layers, i);
        if (!num(l, "count"))
            continue;
        push(layers, copy(l));
        if (!option(l, "on", true) || flag(l, "frozen"))
            push(hidden, string_value(text(l, "name")));
    }
    if (count(hidden) == count(layers))
        unset(options, "hidden");
    return options;
}
int import_drawing(const wchar_t *path, const wchar_t *exe) {
    HCURSOR cursor = SetCursor(LoadCursorW(NULL, IDC_WAIT));
    DxfFile *file = exe ? read_dwg(exe, path) : read_dxf(path);
    SetCursor(cursor);
    if (!file)
        return -1;
    const wchar_t *part = path;
    for (const wchar_t *p = path; *p; p++)
        if (*p == '\\' || *p == '/')
            part = p + 1;
    char name[1024], summary[256], unit_labels[320];
    if (!WideCharToMultiByte(CP_UTF8, 0, part, -1, name, sizeof name, NULL, NULL))
        strcpy(name, "Drawing");
    Json *layers = node(ARRAY), *options = drawing_defaults(file, layers);
    snprintf(summary, sizeof summary, "%s, %d objects on %d layers, %d skipped",
             *file->version ? file->version : "DXF", file->count, count(layers), file->skipped);
    const char *unit_names0[] = {"Inches", "Feet", "Millimeters", "Centimeters", "Meters", "Yards"};
    size_t len = 0;
    for (int i = 0; i < COUNT(dxf_units); i++) {
        const DxfUnit *u = &dxf_units[i];
        len += (size_t)snprintf(
            unit_labels + len, sizeof unit_labels - len, "%s%s=%s%s", i ? "|" : "", u->id, unit_names0[i],
            u == dxf_guess(file) ? (file->units == u->code ? " (file units)" : " (estimated)") : "");
    }
    const Setting f[] = {
        {L"Drawing", "_file", L"Source file", READ_FIELD, 0, 0, 0, name},
        {L"Drawing", "_contents", L"Contents", READ_FIELD, 0, 0, 0, summary},
        {L"Drawing", "units", L"Drawing units", CHOICE, 0, 0, 0, unit_labels},
        {L"Drawing", "levelId", L"Floor", CHOICE, 0, 0, 0, NULL, get(plan(), "levels")},
        {L"Drawing", "placement", L"Placement", CHOICE, 0, 0, 0,
         "beside=Beside existing plan|origin=Top left at plan origin|keep=Keep source coordinates"},
        {L"Drawing", "mode", L"Import as", CHOICE, 0, 0, 0,
         "group=One movable drawing|editable=Editable CAD objects"},
        {L"Drawing", "_layers", L"Layers and terrain", ACTION_FIELD, 0, 0, 0, "Layer Mapping..."},
        {L"Objects", "text", L"Text and labels", CHECK_BOX, 1},
        {L"Objects", "fills", L"Fills and hatches", CHECK_BOX, 1},
        {L"Objects", "points", L"Points", CHECK_BOX},
        {L"Objects", "join", L"Join lines in grouped drawing", CHECK_BOX, 1},
        {L"Objects", "_terrain", L"Terrain", READ_FIELD, 0, 0, 0,
         "Mapped survey data goes to the first floor."},
        {L"Objects", "_limit", L"Editable objects", READ_FIELD, 0, 0, 0,
         "Up to 10,000 objects and 100,000 vertices."}};
    ImportOptions info = {file, options, layers};
    Inspector ui = {L"Import Drawing", options, f, COUNT(f), app.main};
    ui.on_edit = choose_layers;
    ui.context = &info;
    ui.diagram = dxf_preview;
    int result = 0;
    if (inspect_settings(&ui)) {
        cursor = SetCursor(LoadCursorW(NULL, IDC_WAIT));
        result = apply_drawing(file, name, options, true) ? 1 : -2;
        SetCursor(cursor);
    }
    drop(options);
    drop(layers);
    free_dxf(file);
    return result;
}
