#include "desktop.h"

enum { BASE_SEGMENTS = 8192, BASE_PIERS = 8192 };
typedef struct {
    V a, b, dir, shift, ends[2];
    int group;
    bool exterior, garage, used, through[2];
} Support;
static double rounded(double x) {
    return round(x * 1000) / 1000;
}
static V precise(V p) {
    return v(rounded(p.x), rounded(p.y));
}
static int side_kind(Json *p, Faces *f, int i) {
    if (i < 0 || !building_room(p, f->room + i))
        return 0;
    Json *t = f->room[i].tag;
    return SAME(room_kind(app.lib, p, t), "garage") ? 2 : 1;
}
static int root_segment(Support *lines, int i) {
    while (lines[i].group != i) {
        lines[i].group = lines[lines[i].group].group;
        i = lines[i].group;
    }
    return i;
}
static bool touch(V a, V b) {
    return dist(a, b) < .05;
}
/* Match only endpoints within the same touch tolerance used by the join
   rules. A candidate list keeps the original order for equal angles. */
typedef struct {
    int *heads, *next, *items;
    bool *seen;
    int mask, count;
} Endpoints;
static int endpoint_cell(double value) {
    return (int)floor(clamp(value, -1e9, 1e9));
}
static int endpoint_bin(Endpoints *e, int x, int y) {
    return (int)(((uint32_t)x * 73856093u ^ (uint32_t)y * 19349663u) & (uint32_t)e->mask);
}
static void link_endpoint(Endpoints *e, int slot, V q) {
    int key = endpoint_bin(e, endpoint_cell(q.x), endpoint_cell(q.y));
    e->next[slot] = e->heads[key];
    e->heads[key] = slot;
}
static void move_endpoint(Endpoints *e, int slot, V old, V q) {
    if (!e->heads)
        return;
    int key = endpoint_bin(e, endpoint_cell(old.x), endpoint_cell(old.y));
    int *link = e->heads + key;
    while (*link >= 0 && *link != slot)
        link = e->next + *link;
    if (*link >= 0)
        *link = e->next[slot];
    link_endpoint(e, slot, q);
}
static Endpoints index_ends(const Support *lines, int n) {
    if (n <= 0)
        return (Endpoints){0};
    Endpoints e = {.items = resize(NULL, (size_t)n * sizeof(int))};
    if (n < 32) {
        for (int i = 0; i < n; i++)
            e.items[i] = i;
        e.count = n;
        return e;
    }
    int bins = 64;
    while (bins < 4 * n)
        bins *= 2;
    e.mask = bins - 1;
    e.heads = resize(NULL, (size_t)bins * sizeof(int));
    e.next = resize(NULL, (size_t)n * 2 * sizeof(int));
    e.seen = resize(NULL, (size_t)n * sizeof(bool));
    for (int i = 0; i < bins; i++)
        e.heads[i] = -1;
    for (int i = 0; i < n; i++) {
        link_endpoint(&e, i * 2, lines[i].a);
        link_endpoint(&e, i * 2 + 1, lines[i].b);
        e.seen[i] = false;
    }
    return e;
}
static void release_ends(Endpoints *e) {
    free(e->heads);
    free(e->next);
    free(e->items);
    free(e->seen);
}
static int endpoint_order(const void *a, const void *b) {
    return *(const int *)a - *(const int *)b;
}
static void near_end(Endpoints *e, V p, const V *other) {
    if (!e->heads)
        return;
    for (int i = 0; i < e->count; i++)
        e->seen[e->items[i]] = false;
    e->count = 0;
    for (int pass = 0; pass <= (other != NULL); pass++) {
        V q = pass ? *other : p;
        int x0 = endpoint_cell(q.x - .051), x1 = endpoint_cell(q.x + .051);
        int y0 = endpoint_cell(q.y - .051), y1 = endpoint_cell(q.y + .051);
        for (int x = x0; x <= x1; x++)
            for (int y = y0; y <= y1; y++)
                for (int k = e->heads[endpoint_bin(e, x, y)]; k >= 0; k = e->next[k]) {
                    int i = k / 2;
                    if (!e->seen[i]) {
                        e->seen[i] = true;
                        e->items[e->count++] = i;
                    }
                }
    }
    if (e->count > 1)
        qsort(e->items, (size_t)e->count, sizeof(int), endpoint_order);
}
static bool connect(Support *s, Support *t) {
    return touch(s->a, t->a) || touch(s->a, t->b) || touch(s->b, t->a) || touch(s->b, t->b);
}
static int compact_lines(Support *lines, int n) {
    int m = 0;
    for (int i = 0; i < n; i++)
        if (!lines[i].used && dist(lines[i].a, lines[i].b) >= 1)
            lines[m++] = lines[i];
    return m;
}
static bool has_break(Json *p, Json *level, V q, V axis) {
    Json *walls = get(p, "walls");
    EACH (walls, i) {
        Json *w = at(walls, i);
        if (is(w, "levelId", id(level)) && flag(w, "foundationAuto") &&
            fabs(cross(unit(vec(w)), axis)) < .001 && (touch(pt(w, "a"), q) || touch(pt(w, "b"), q)))
            return true;
    }
    return false;
}
// Plain joints are removed from the calculation itself. For generated walls
// only, a straight line may also continue past branches on one side.
static int join_lines(Json *p, Json *level, Support *lines, int n) {
    Endpoints ends = index_ends(lines, n);
    for (int i = 0; i < n; i++) {
        Support *s = lines + i;
        if (s->used)
            continue;
        for (int end = 0; end < 2; end++)
            for (;;) {
                V q = end ? s->b : s->a, other_end = {0};
                int continuation = -1, sides = 0;
                near_end(&ends, q, NULL);
                for (int k = 0; k < ends.count; k++) {
                    int j = ends.items[k];
                    Support *t = lines + j;
                    if (j == i || t->used || (!touch(t->a, q) && !touch(t->b, q)))
                        continue;
                    V other = touch(t->a, q) ? t->b : t->a;
                    double side = cross(s->dir, sub(other, q));
                    if (fabs(cross(s->dir, t->dir)) < .001 && fabs(side) < .01) {
                        if (continuation >= 0 || dot(sub(other, q), s->dir) * (end ? 1 : -1) <= 0) {
                            continuation = -1;
                            break;
                        }
                        other_end = other;
                        continuation = j;
                    } else
                        sides |= side > 0 ? 1 : 2;
                }
                if (continuation < 0 || sides == 3 || (level ? !sides : sides))
                    break;
                Support *t = lines + continuation;
                if (!level && t->exterior != s->exterior)
                    break;
                if (level && has_break(p, level, q, s->dir))
                    break;
                move_endpoint(&ends, i * 2 + end, q, other_end);
                if (end)
                    s->b = other_end;
                else
                    s->a = other_end;
                s->garage |= t->garage;
                s->exterior |= t->exterior;
                t->used = true;
            }
    }
    release_ends(&ends);
    return compact_lines(lines, n);
}
static int support_lines(Json *p, Faces *f, double width, Support *lines, bool perimeter) {
    int n = 0;
    for (int i = 0; i < f->edges; i++) {
        Stretch e = f->edge[i];
        int left = side_kind(p, f, e.left), right = side_kind(p, f, e.right);
        if (left == right && !(left == 1 && flag(e.wall, "bearingFooting")))
            continue;
        if (left && right && perimeter)
            continue;
        bool outside = !left || !right;
        V a = e.a, b = e.b;
        if (!left) {
            a = e.b;
            b = e.a;
        }
        V d = unit(sub(b, a));
        lines[n] = (Support){.a = a,
                             .b = b,
                             .dir = d,
                             .shift = outside ? mul(perp(d), (width - num(e.wall, "thickness")) * .5) : v(0, 0),
                             .group = n,
                             .exterior = outside,
                             .garage = left == 2 || right == 2};
        n++;
    }
    // Collinear stretches choose a common offset, including across a tee.
    Endpoints ends = index_ends(lines, n);
    for (int i = 0; i < n; i++) {
        near_end(&ends, lines[i].a, &lines[i].b);
        for (int k = 0; k < ends.count && ends.items[k] < i; k++) {
            int j = ends.items[k];
            Support *s = lines + i, *t = lines + j;
            if (fabs(cross(s->dir, t->dir)) > .001 || !connect(s, t) ||
                fabs(cross(s->dir, sub(t->a, s->a))) > .5 || fabs(cross(s->dir, sub(t->b, s->a))) > .5)
                continue;
            s->through[touch(s->b, t->a) || touch(s->b, t->b)] = true;
            t->through[touch(t->b, s->a) || touch(t->b, s->b)] = true;
            int a = root_segment(lines, i), b = root_segment(lines, j);
            if (a == b)
                continue;
            bool first = lines[a].exterior != lines[b].exterior
                             ? lines[a].exterior
                             : dist(lines[a].a, lines[a].b) > dist(lines[b].a, lines[b].b);
            lines[first ? b : a].group = first ? a : b;
        }
    }
    for (int i = 0; i < n; i++) {
        Support *ref = lines + root_segment(lines, i);
        V normal = perp(lines[i].dir);
        lines[i].shift = mul(normal, dot(normal, sub(add(ref->a, ref->shift), lines[i].a)));
    }
    for (int i = 0; i < n; i++) {
        Support *s = lines + i;
        for (int end = 0; end < 2; end++) {
            V q = end ? s->b : s->a, origin = add(q, s->shift), best = origin;
            double confidence = 0;
            near_end(&ends, q, NULL);
            for (int k = 0; k < ends.count; k++) {
                int j = ends.items[k];
                Support *t = lines + j;
                if (i == j || (!touch(q, t->a) && !touch(q, t->b)))
                    continue;
                double det = cross(s->dir, t->dir);
                if (fabs(det) < .001)
                    continue;
                double d = cross(sub(add(q, t->shift), origin), t->dir) / det;
                double score = fabs(det) + (!s->through[end] && t->through[touch(q, t->b)] ? 2 : 0);
                double limit = 4 * fmax(width, fmax(length(s->shift), length(t->shift))) + 2;
                if (score > confidence && hypot(d, length(s->shift)) <= limit) {
                    best = add(origin, mul(s->dir, d));
                    confidence = score;
                }
            }
            s->ends[end] = precise(best);
        }
    }
    release_ends(&ends);
    for (int i = 0; i < n; i++) {
        lines[i].a = lines[i].ends[0];
        lines[i].b = lines[i].ends[1];
    }
    return join_lines(p, NULL, lines, n);
}
static Json *loops_from_lines(Support *lines, int n) {
    Endpoints ends = index_ends(lines, n);
    Json *rings = node(ARRAY);
    for (int i = 0; i < n; i++) {
        if (lines[i].used || !lines[i].exterior)
            continue;
        int k = i;
        Json *ring = node(ARRAY);
        bool closed = false;
        while (k >= 0 && !lines[k].used) {
            Support *s = lines + k;
            s->used = true;
            push(ring, point(s->a));
            if (touch(s->b, lines[i].a)) {
                closed = true;
                break;
            }
            k = -1;
            double best = -1e9;
            near_end(&ends, s->b, NULL);
            for (int z = 0; z < ends.count; z++) {
                int j = ends.items[z];
                if (lines[j].used || !lines[j].exterior || !touch(s->b, lines[j].a))
                    continue;
                double angle = atan2(cross(s->dir, lines[j].dir), dot(s->dir, lines[j].dir));
                if (angle > best) {
                    best = angle;
                    k = j;
                }
            }
        }
        if (closed && normalize_outline(ring))
            push(rings, ring);
        else
            drop(ring);
    }
    release_ends(&ends);
    return rings;
}
static int order_span(const void *a, const void *b) {
    double x = *(const double *)a, y = *(const double *)b;
    return (x > y) - (x < y);
}
static void add_girder(Json *beams, V a, V b) {
    if (dist(a, b) < 1 || count(beams) >= BASE_SEGMENTS)
        return;
    Json *item = push(beams, node(OBJECT));
    setpt(item, "a", precise(a));
    setpt(item, "b", precise(b));
}
static void pier_girders(Json *beams, Json *piers, Json *rings, V axis, double spacing) {
    V normal = perp(axis);
    EACH (rings, k) {
        Json *ring = at(rings, k);
        double lo = 1e20, hi = -1e20;
        EACH (ring, i) {
            double d = dot(normal, xy(at(ring, i)));
            lo = fmin(d, lo);
            hi = fmax(d, hi);
        }
        lo += 2.25;
        hi -= 2.25;
        int spans = (int)clamp(ceil((hi - lo) / spacing - 1e-9), 1, BASE_SEGMENTS);
        double *cuts = resize(NULL, (size_t)count(ring) * sizeof(double));
        for (int j = 1; j < spans && count(beams) < BASE_SEGMENTS; j++) {
            double d = lo + (hi - lo) * j / spans;
            int m = 0;
            EACH (ring, i) {
                V a = xy(at(ring, i)), b = xy(at(ring, (i + 1) % count(ring)));
                double h = dot(normal, a), h1 = dot(normal, b);
                if ((h > d) == (h1 > d))
                    continue;
                cuts[m++] = dot(axis, add(a, mul(sub(b, a), (d - h) / (h1 - h))));
            }
            qsort(cuts, (size_t)m, sizeof(double), order_span);
            for (int i = 0; i + 1 < m; i += 2) {
                double a = cuts[i] + 2.25, b = cuts[i + 1] - 2.25;
                if (b - a <= 12)
                    continue;
                add_girder(beams, add(mul(axis, a), mul(normal, d)), add(mul(axis, b), mul(normal, d)));
            }
        }
        free(cuts);
    }
    EACH (beams, k) {
        Json *beam = at(beams, k);
        V a = pt(beam, "a"), b = pt(beam, "b");
        int n = (int)clamp(ceil(dist(a, b) / spacing - 1e-9), 1, BASE_PIERS);
        for (int j = 0; j <= n; j++) {
            if (count(piers) >= BASE_PIERS)
                return;
            V q = precise(add(a, mul(sub(b, a), j / (double)n)));
            bool found = false;
            EACH (piers, i)
                if (dist(q, xy(at(piers, i))) < 12) {
                    found = true;
                    break;
                }
            if (!found)
                push(piers, point(q));
        }
    }
}
Json *level_footprints(Json *p, Faces *faces) {
    if (faces->limited)
        return NULL;
    Support *lines = resize(NULL, sizeof(Support) * (size_t)faces->edges);
    int n = support_lines(p, faces, 0, lines, true);
    Json *rings = loops_from_lines(lines, n);
    free(lines);
    return rings;
}
Json *site_footprints(Json *p) {
    Json *l = site_floor(p);
    if (!l)
        return node(ARRAY);
    Faces f = detect(p, id(l));
    Json *rings = level_footprints(p, &f);
    free_faces(&f);
    return rings ? rings : node(ARRAY);
}
Json *foundation_layout(Json *p) {
    Json *result = node(OBJECT), *f = get(p, "foundation"), *l = site_floor(p);
    if (!l || !flag(f, "built"))
        return result;
    bool piers = is(f, "type", "piers");
    Faces faces = detect(p, id(l));
    Support *lines = resize(NULL, sizeof(Support) * (size_t)faces.edges);
    int n = support_lines(p, &faces, 0, lines, true);
    Json *rings = put(result, "loops", loops_from_lines(lines, n));
    if (is(f, "type", "slab")) {
        Json *bearing = put(result, "bearing", node(ARRAY));
        n = support_lines(p, &faces, number(f, "footingWidth", 16), lines, false);
        for (int i = 0; i < n; i++)
            if (!lines[i].exterior && !lines[i].garage)
                add_girder(bearing, lines[i].a, lines[i].b);
    }
    if (piers) {
        Json *beams = put(result, "beams", node(ARRAY)), *posts = put(result, "piers", node(ARRAY));
        n = support_lines(p, &faces, 4.5, lines, false);
        V axis = v(1, 0);
        double longest = 0;
        for (int i = 0; i < n; i++) {
            Support s = lines[i];
            add_girder(beams, s.a, s.b);
            if (dist(s.a, s.b) > longest) {
                longest = dist(s.a, s.b);
                axis = s.dir;
            }
        }
        pier_girders(beams, posts, rings, axis, clamp(number(f, "pierSpacing", 96), 24, 12000));
    }
    free(lines);
    free_faces(&faces);
    return result;
}
double grade_height(Json *p) {
    Json *f = get(p, "foundation"), *floor1 = site_floor(p);
    if (!option(f, "gradeAuto", true))
        return number(f, "grade", -19.5);
    if (is(f, "type", "slab"))
        return -8;
    if (is(f, "type", "piers"))
        return -num(floor1, "floorThickness") - number(f, "pierHeight", 36) + 12;
    return -num(floor1, "floorThickness") - (option(f, "sillPlate", true) ? 1.5 : 0) - 6;
}
static const char *height_key(Json *f) {
    return is(f, "type", "basement") ? "basementHeight" : is(f, "type", "piers") ? "pierHeight" : "stemHeight";
}
static double foundation_height(Json *f) {
    return number(f, height_key(f), is(f, "type", "basement") ? 97.125 : is(f, "type", "piers") ? 36 : 30);
}
static bool foundation_tags(Json *p, Json *level, Faces *above) {
    Json *f = get(p, "foundation"), *tags = get(p, "roomTags"), *m = get(p, "materials");
    Faces rooms = detect(p, id(level));
    // A partial graph cannot tell which basement tags should be removed.
    if (rooms.limited) {
        free_faces(&rooms);
        return false;
    }
    for (int i = count(tags) - 1; i >= 0; i--) {
        Json *tag = at(tags, i);
        if (!is(tag, "levelId", id(level)) || !flag(tag, "foundationAuto"))
            continue;
        // A new bearing wall may cover the old anchor. Keep the match
        // made by the room graph until its anchor has been recentered.
        int k = 0;
        while (k < rooms.n && rooms.room[k].tag != tag)
            k++;
        if (k == rooms.n)
            erase(p, tag);
    }
    for (int i = 0; i < rooms.n; i++) {
        Room *r = rooms.room + i;
        Json *tag = r->tag;
        if (tag && !flag(tag, "foundationAuto"))
            continue;
        if (!tag) {
            tag = create(p, "roomTags", id(level));
            setbool(tag, "foundationAuto", true);
        }
        setpt(tag, "at", v(round(r->label.x * 100) / 100, round(r->label.y * 100) / 100));
        bool garage = side_kind(p, above, room_at(above, r->label)) == 2;
        if (garage || is(f, "type", "basement")) {
            setstr(tag, "name", garage ? "Garage Slab" : "Basement");
            unset(tag, "type");
        } else {
            unset(tag, "name");
            setstr(tag, "type", "crawlspace");
        }
        char slot[512];
        snprintf(slot, sizeof slot, "%s:floor", id(tag));
        const char *prior = text(m, slot);
        if (!*prior || SAME(prior, "gravel") || SAME(prior, "concrete"))
            setstr(m, slot, !garage && is(f, "type", "basement") ? "concrete" : "gravel");
    }
    free_faces(&rooms);
    return true;
}
static int layout_supports(Json *p, Json *level, Support *lines, int n) {
    n = join_lines(p, level, lines, n);
    Json *walls = get(p, "walls");
    bool manual = false;
    EACH (walls, i)
        if (is(at(walls, i), "levelId", id(level)) && !flag(at(walls, i), "foundationAuto")) {
            manual = true;
            break;
        }
    if (!manual)
        return n;
    Support *pieces = resize(NULL, BASE_SEGMENTS * sizeof *pieces);
    int m = 0;
    for (int i = 0; i < n; i++) {
        Support s = lines[i];
        int size = 0;
        FreeWallInterval *spans = wall_spans(p, id(level), s.a, s.b, true, NULL, &size);
        if (size > BASE_SEGMENTS - m) {
            free(spans);
            free(pieces);
            return -1;
        }
        V axis = unit(sub(s.b, s.a));
        for (int j = 0; j < size; j++) {
            pieces[m] = s;
            pieces[m].a = precise(add(s.a, mul(axis, spans[j].start)));
            pieces[m].b = precise(add(s.a, mul(axis, spans[j].end)));
            m++;
        }
        free(spans);
    }
    memcpy(lines, pieces, (size_t)m * sizeof *pieces);
    free(pieces);
    return m;
}
typedef struct {
    Json *wall;
    V a, b, axis;
    bool used;
} OldSupport;
typedef struct {
    Json *opening;
    V center, axis;
} SupportedOpening;
static void inherit_footing(Json *w, OldSupport *old, int n, V axis, V mid) {
    static const char *const keys[] = {"footing",       "footingWidth", "footingDepth",
                                       "footingOffset", "footingAlign", "sillPlate",
                                       "sillWidth",     "sillHeight",   "sillCount"};
    double best = 60;
    Json *src = NULL;
    for (int j = 0; j < n; j++) {
        OldSupport x = old[j];
        if (fabs(cross(axis, x.axis)) > .001)
            continue;
        double t = dot(sub(mid, x.a), x.axis), off = fabs(cross(sub(mid, x.a), x.axis));
        if (t < -.5 || t > dist(x.a, x.b) + .5 || off >= best)
            continue;
        best = off;
        src = x.wall;
    }
    if (src)
        for (int j = 0; j < COUNT(keys); j++) {
            Json *value = get(src, keys[j]);
            if (value)
                put(w, keys[j], copy(value));
        }
}
static int support_match(OldSupport *old, int count0, Support *s, bool exact) {
    int match = -1;
    double best = 1;
    for (int j = 0; j < count0; j++) {
        OldSupport x = old[j];
        if (x.used)
            continue;
        if ((touch(x.a, s->a) && touch(x.b, s->b)) || (touch(x.a, s->b) && touch(x.b, s->a)))
            return j;
        if (exact || fabs(cross(s->dir, x.axis)) > .001)
            continue;
        double off = fabs(cross(s->dir, sub(x.a, s->a)));
        if (off > .05 || fabs(cross(s->dir, sub(x.b, s->a))) > .05)
            continue;
        double a = dot(s->dir, sub(x.a, s->a)), b = dot(s->dir, sub(x.b, s->a));
        double common = fmin(fmax(a, b), dist(s->a, s->b)) - fmax(0, fmin(a, b));
        if (common > best) {
            best = common;
            match = j;
        }
    }
    return match;
}
static void restore_openings(Json *p, Json *level, SupportedOpening *open, int n) {
    Json *walls = get(p, "walls");
    for (int k = 0; k < n; k++) {
        Json *op = open[k].opening, *to = NULL;
        double offset = 0, best = 12;
        EACH (walls, j) {
            Json *w = at(walls, j);
            if (!is(w, "levelId", id(level)) || is(w, "kind", "divider"))
                continue;
            V u = unit(vec(w)), rel = sub(open[k].center, pt(w, "a"));
            double x = dot(rel, u), off = fabs(cross(rel, u));
            if (x < 0 || x > length(vec(w)) || off >= best)
                continue;
            to = w;
            best = off;
            offset = x;
        }
        if (!to) {
            erase(p, op);
            continue;
        }
        if (dot(open[k].axis, vec(to)) < 0)
            turn_opening(p, op);
        if (!is(op, "wallId", id(to)))
            setstr(op, "wallId", id(to));
        if (fabs(num(op, "offset") - offset) > 1e-6)
            setnum(op, "offset", offset);
    }
    if (n)
        refit_openings(p);
}
static bool match_supports(Json *p, Json *level, Support *lines, int n) {
    n = layout_supports(p, level, lines, n);
    if (n < 0)
        return false;
    Json *walls = get(p, "walls"), *f = get(p, "foundation"), *ops = get(p, "openings");
    int old_count = 0, op_count = 0;
    OldSupport *old = resize(NULL, ((size_t)count(walls) + 1) * sizeof *old);
    EACH (walls, i) {
        Json *w = at(walls, i);
        if (is(w, "levelId", id(level)) && flag(w, "foundationAuto"))
            old[old_count++] = (OldSupport){w, pt(w, "a"), pt(w, "b"), unit(vec(w)), false};
    }
    int *matches = resize(NULL, ((size_t)n + 1) * sizeof *matches);
    // Reserve exact matches first so a growing run cannot take the ID of
    // an unchanged neighbor. Keep the stored direction for paint and anchors.
    for (int pass = 0; pass < 2; pass++)
        for (int i = 0; i < n; i++) {
            if (pass && matches[i] >= 0)
                continue;
            int j = matches[i] = support_match(old, old_count, lines + i, pass == 0);
            if (j >= 0)
                old[j].used = true;
        }
    SupportedOpening *pending = resize(NULL, ((size_t)count(ops) + 1) * sizeof *pending);
    if (old_count)
        EACH (ops, k) {
            Json *o = at(ops, k), *w = host(p, o);
            if (is(w, "levelId", id(level)) && flag(w, "foundationAuto"))
                pending[op_count++] = (SupportedOpening){o, along(w, num(o, "offset")), unit(vec(w))};
        }
    double width = number(f, "wallThickness", 8);
    for (int i = 0; i < n; i++) {
        Support *s = lines + i;
        int j = matches[i];
        Json *w;
        if (j >= 0)
            w = old[j].wall;
        else {
            w = create(p, "walls", id(level));
            setbool(w, "foundationAuto", true);
            inherit_footing(w, old, old_count, s->dir, mul(add(s->a, s->b), .5));
        }
        bool rev = j >= 0 && dot(old[j].axis, s->dir) < 0;
        V a = rev ? s->b : s->a, b = rev ? s->a : s->b;
        if (j >= 0 && dist(old[j].a, a) > .00001)
            slide_wall_references(p, w, a, b);
        if (!is(w, "kind", "foundation"))
            setstr(w, "kind", "foundation");
        if (j < 0 || dist(old[j].a, a) > .00001)
            setpt(w, "a", a);
        if (j < 0 || dist(old[j].b, b) > .00001)
            setpt(w, "b", b);
        if (num(w, "height") != num(level, "height"))
            setnum(w, "height", num(level, "height"));
        if (num(w, "thickness") != width)
            setnum(w, "thickness", width);
        if (s->exterior && rev)
            setbool(w, "reverseLayers", true);
    }
    // Unmatched walls must be excluded from the new host search, but deleting
    // them first would also erase any openings still attached to their IDs.
    for (int j = 0; j < old_count; j++)
        if (!old[j].used)
            unset(old[j].wall, "levelId");
    restore_openings(p, level, pending, op_count);
    for (int j = 0; j < old_count; j++)
        if (!old[j].used)
            erase(p, old[j].wall);
    free(pending);
    free(matches);
    free(old);
    return true;
}
static void foundation_defaults(Json *f) {
    if (!*id(f))
        setstr(f, "id", "foundation");
    static const struct {
        const char *name;
        double def, lo, hi;
    } values[] = {{"stemHeight", 30, 6, 12000},  {"basementHeight", 97.125, 24, 12000},
                  {"pierHeight", 36, 12, 12000}, {"wallThickness", 8, 2, 1200},
                  {"footingWidth", 16, 2, 1200}, {"footingDepth", 8, 1, 1200},
                  {"slabThickness", 4, 1, 1200}, {"slabEdgeDepth", 20, 2, 1200},
                  {"chamferWidth", 8, 0, 1200},  {"chamferHeight", 8, 0, 1200},
                  {"garageDrop", 4, 0, 1200},    {"pierSpacing", 96, 24, 12000},
                  {"pierDiameter", 12, 4, 1200}, {"grade", -19.5, -120000, 120000}};
    const char *flags[] = {"auto", "built", "sillPlate", "vents", "gradeAuto", "slabChamfer"};
    if (!is(f, "type", "basement") && !is(f, "type", "slab") && !is(f, "type", "piers") &&
        !is(f, "type", "crawlspace"))
        setstr(f, "type", "crawlspace");
    for (int i = 0; i < COUNT(values); i++) {
        double x = number(f, values[i].name, values[i].def);
        setnum(f, values[i].name, clamp(x, values[i].lo, values[i].hi));
    }
    for (int i = 0; i < COUNT(flags); i++)
        setbool(f, flags[i], option(f, flags[i], true));
    if (!*text(f, "levelId"))
        unset(f, "levelId");
}
void normalize_foundation(Json *p, bool old) {
    Json *levels = get(p, "levels"), *l = site_floor(p), *f = get(p, "foundation");
    if (!f || f->kind != OBJECT) {
        f = put(p, "foundation", node(OBJECT));
        bool automatic = !old && l == at(levels, 0);
        setbool(f, "built", automatic);
        setbool(f, "auto", automatic);
    }
    foundation_defaults(f);
    const char *keys[] = {"slabs", "piers"};
    for (int k = 0; k < COUNT(keys); k++) {
        Json *items = get(p, keys[k]);
        EACH (items, i) {
            Json *o = at(items, i);
            if (!*id(o))
                assign_entity_id(o, keys[k]);
            if (!find_id(levels, text(o, "levelId")))
                setstr(o, "levelId", id(l));
            if (k && !is(o, "shape", "square") && !is(o, "shape", "round"))
                setstr(o, "shape", "round");
        }
    }
}
static void normalize_slabs(Json *p) {
    Json *levels = get(p, "levels"), *slabs = get(p, "slabs"), *piers = get(p, "piers");
    for (int j = count(piers) - 1; j >= 0; j--) {
        Json *o = at(piers, j);
        if (!find_id(levels, text(o, "levelId")))
            erase(p, o);
    }
    for (int j = count(slabs) - 1; j >= 0; j--) {
        Json *o = at(slabs, j), *a = get(o, "pts");
        if (!find_id(levels, text(o, "levelId")) || !a || a->kind != ARRAY || count(a) > 2048) {
            erase(p, o);
            continue;
        }
        for (int i = count(a) - 1; i > 0; i--)
            if (dist(xy(at(a, i)), xy(at(a, i - 1))) <= .25)
                remove_at(a, i);
        while (count(a) > 1 && dist(xy(at(a, 0)), xy(at(a, count(a) - 1))) <= .25)
            remove_at(a, count(a) - 1);
        if (!normalize_outline(a))
            erase(p, o);
    }
}
bool sync_foundation(Json *p, bool force) {
    normalize_slabs(p);
    Json *f = get(p, "foundation"), *levels = get(p, "levels"), *l = site_floor(p);
    if (!f || !l)
        return true;
    if (!force && !flag(f, "auto")) {
        if (flag(f, "built") && !is(f, "type", "slab") && *text(f, "levelId") &&
            !find_id(levels, text(f, "levelId"))) {
            setbool(f, "built", false);
            unset(f, "levelId");
            if (option(f, "gradeAuto", true))
                unset(settings(p), "grade");
        }
        return true;
    }
    if (!force && !is(f, "type", "slab") && !find_id(levels, text(f, "levelId")) &&
        (*text(f, "levelId") || l != at(levels, 0))) {
        unset(f, "levelId");
        setbool(f, "built", false);
    }
    if (!flag(f, "built")) {
        if (!option(f, "gradeAuto", true))
            setnum(settings(p), "grade", grade_height(p));
        else
            unset(settings(p), "grade");
        return true;
    }
    Faces faces = detect(p, id(l));
    if (faces.limited) {
        free_faces(&faces);
        return false;
    }
    bool occupied = false;
    for (int i = 0; i < faces.n; i++)
        if (building_room(p, faces.room + i)) {
            occupied = true;
            break;
        }
    Json *level = find_id(levels, text(f, "levelId"));
    if (!is(f, "type", "slab") && (level || occupied)) {
        if (!level) {
            if (count(levels) >= 256) {
                free_faces(&faces);
                return false;
            }
            level = create(p, "levels", NULL);
            memmove(levels->child + 1, levels->child, (size_t)(count(levels) - 1) * sizeof(Json *));
            levels->child[0] = level;
            setstr(level, "name", "Foundation");
            setstr(level, "kind", "basement");
            setstr(f, "levelId", id(level));
            force = true;
        }
        if (!force && num(level, "height") > 0)
            setnum(f, height_key(f), num(level, "height"));
        setnum(level, "height", foundation_height(f));
        setnum(level, "floorThickness", number(f, "slabThickness", 4));
        restack(p);
        // Manual walls can split one generated wall into several pieces.
        size_t capacity = (size_t)(faces.edges > BASE_SEGMENTS ? faces.edges : BASE_SEGMENTS);
        Support *lines = resize(NULL, sizeof(Support) * capacity);
        int n =
            is(f, "type", "piers") ? 0 : support_lines(p, &faces, number(f, "wallThickness", 8), lines, false);
        bool ok = n <= BASE_SEGMENTS && match_supports(p, level, lines, n);
        free(lines);
        if (!ok || !foundation_tags(p, level, &faces)) {
            free_faces(&faces);
            return false;
        }
    }
    if (occupied || level || !option(f, "gradeAuto", true))
        setnum(settings(p), "grade", rounded(grade_height(p)));
    else
        unset(settings(p), "grade");
    free_faces(&faces);
    return true;
}
static Json *unclaimed_basement(Json *p) {
    Json *levels = get(p, "levels"), *first = site_floor(p);
    EACH (levels, i)
        if (i && at(levels, i) == first && is(at(levels, i - 1), "kind", "basement"))
            return at(levels, i - 1);
    return NULL;
}
bool apply_foundation(Json *p, Json *options) {
    Json *next = copy(options), *levels = get(p, "levels"), *prior = get(p, "foundation");
    if (!next || next->kind != OBJECT) {
        drop(next);
        return false;
    }
    foundation_defaults(next);
    Json *level = find_id(levels, text(prior, "levelId"));
    if (!flag(next, "built") || is(next, "type", "slab")) {
        if (level && is(level, "kind", "basement"))
            for (int i = 0; i < count(levels); i++)
                if (at(levels, i) == level) {
                    if (!delete_level(p, i)) {
                        drop(next);
                        return false;
                    }
                    break;
                }
        unset(next, "levelId");
    } else {
        if (!level)
            level = unclaimed_basement(p);
        if (level)
            setstr(next, "levelId", id(level));
        else
            unset(next, "levelId");
    }
    put(p, "foundation", next);
    return sync_foundation(p, true);
}

double sill_depth(Json *p, Json *w) {
    if (!is(w, "kind", "foundation") ||
        !option(w, "sillPlate", option(get(p, "foundation"), "sillPlate", true)))
        return 0;
    Json *levels = get(p, "levels"), *l = find_id(levels, text(w, "levelId"));
    if (!l || l == at(levels, count(levels) - 1) || num(w, "height") < num(l, "height") - .01)
        return 0;
    return clamp(clamp(number(w, "sillHeight", 1.5), 0, 12) * clamp(round(number(w, "sillCount", 1)), 1, 4), 0,
                 fmax(num(w, "height") - 1, 0));
}
double footing_offset(Json *p, Json *w) {
    double offset = num(w, "footingOffset");
    if (is(w, "footingAlign", "outside"))
        offset = (number(w, "footingWidth", number(get(p, "foundation"), "footingWidth", 16)) -
                  num(w, "thickness")) *
                 .5;
    else if (is(w, "footingAlign", "main")) {
        Json *type = find_id(get(p, "wallTypes"), text(w, "typeId")), *layers = get(type, "layers");
        int main = (int)clamp(number(type, "main", -1), -1, count(layers));
        offset = 0;
        if (main >= 0 && main < count(layers))
            EACH (layers, i) {
                double t = fmax(0, num(at(layers, i), "thickness"));
                if (i != main)
                    offset += (i < main ? 1 : -1) * t * .5;
            }
    }
    return offset;
}
bool has_footing(Json *p, Json *w) {
    Json *f = get(p, "foundation");
    return is(w, "kind", "foundation") && option(w, "footing", true) &&
           number(w, "footingWidth", number(f, "footingWidth", 16)) > 0 &&
           number(w, "footingDepth", number(f, "footingDepth", 8)) > 0;
}
int outside_span(Stretch e) {
    return (e.left < 0) == (e.right < 0) ? 0 : e.left < 0 ? 1 : -1;
}
void footing_corners(Json *p, Json *w, const Faces *faces, V q[4]) {
    section_corners(p, w, WALL_FOOTING, 0, length(vec(w)), q);
    double amount = footing_offset(p, w);
    if (fabs(amount) < .00001)
        return;
    int side = 1;
    double best = 0;
    for (int j = 0; faces && j < faces->edges; j++) {
        Stretch e = faces->edge[j];
        if (e.wall == w && outside_span(e) && dist(e.a, e.b) > best) {
            best = dist(e.a, e.b);
            side = outside_span(e);
        }
    }
    V shift = mul(perp(unit(vec(w))), -amount * side);
    for (int i = 0; i < 4; i++)
        q[i] = add(q[i], shift);
}
int foundation_vents(Json *p, Json *w, const Faces *faces, VentBuilder build, void *ctx) {
    Json *f = get(p, "foundation"), *ops = get(p, "openings");
    if (!faces || !flag(w, "foundationAuto") || !flag(f, "built") || !is(f, "type", "crawlspace") ||
        !option(f, "vents", true))
        return 0;
    Json *level = find_id(get(p, "levels"), text(w, "levelId"));
    double concrete = num(level, "elevation") + num(w, "height") - sill_depth(p, w);
    double exposure = concrete - number(settings(p), "grade", grade_height(p));
    if (exposure < 3.5)
        return 0;
    V axis = unit(vec(w));
    int total = 0;
    for (int j = 0; j < faces->edges; j++) {
        Stretch e = faces->edge[j];
        if (e.wall != w || !outside_span(e))
            continue;
        double len = dist(e.a, e.b);
        if (len < 60)
            continue;
        int n = (int)clamp(floor(len / 120), 1, 512);
        V normal = mul(perp(axis), outside_span(e));
        double s0 = dot(sub(e.a, pt(w, "a")), axis);
        for (int k = 0; k < n; k++) {
            double pos = s0 + len * (k + .5) / n;
            bool clear = true;
            EACH (ops, i) {
                Json *op = at(ops, i);
                if (is(op, "wallId", id(w)) && fabs(num(op, "offset") - pos) < num(op, "width") * .5 + 20) {
                    clear = false;
                    break;
                }
            }
            if (!clear)
                continue;
            total++;
            V c = add(along(w, pos), mul(normal, num(w, "thickness") * .5));
            if (build)
                build(ctx, c, axis, normal, concrete - .75, fmin(6, exposure - 1.5));
        }
    }
    return total;
}
double pier_pad(Json *f) {
    return fmax(24, round(number(f, "pierDiameter", 12) * 2));
}
int pier_outline(Json *pier, V q[32]) {
    bool square = is(pier, "shape", "square");
    double width = clamp(number(pier, "width", square ? 24 : 12), .1, 12000);
    if (square) {
        footprint(xy(pier), num(pier, "rotation"), width, width, q);
        return 4;
    }
    for (int i = 0; i < 32; i++)
        q[i] = add(xy(pier), rotate(v(width / 2, 0), 2 * PI * i / 32));
    return 32;
}
static V slab_anchor(Json *pts) {
    V *q = resize(NULL, (size_t)count(pts) * sizeof *q);
    EACH (pts, j)
        q[j] = xy(at(pts, j));
    V center = polygon_label(q, count(pts), ring_area(q, count(pts)));
    free(q);
    return center;
}
static bool slab_target(Json *pts, Json *exclude) {
    Json *p = plan(), *slabs = get(p, "slabs"), *f = get(p, "foundation");
    if (count(pts) < 3 || count(pts) > 2048)
        return false;
    V center = slab_anchor(pts);
    EACH (slabs, i) {
        Json *o = at(slabs, i);
        if (o != exclude && is(o, "levelId", level_id()) && !flag(o, "hole") &&
            in_outline(get(o, "pts"), center))
            return true;
    }
    if (flag(f, "built") && is(f, "type", "slab") && floor_data() == site_floor(p)) {
        Json *rings = site_footprints(p);
        bool hit = false;
        EACH (rings, i)
            if (in_outline(at(rings, i), center)) {
                hit = true;
                break;
            }
        drop(rings);
        return hit;
    }
    return false;
}
Json *slab_cuts(Json *p, Json *slab) {
    Json *slabs = get(p, "slabs"), *rings = node(ARRAY), *poly = get(slab, "pts");
    if (flag(slab, "hole") || count(poly) < 3 || count(poly) > 2048)
        return rings;
    int vertices = count(poly);
    V *q = resize(NULL, (size_t)count(poly) * sizeof(V));
    EACH (poly, i)
        q[i] = xy(at(poly, i));
    EACH (slabs, i) {
        Json *h = at(slabs, i), *pts = get(h, "pts");
        if (!flag(h, "hole") || !is(h, "levelId", text(slab, "levelId")) || count(pts) < 3 ||
            count(pts) + vertices > 2048)
            continue;
        if (inside(slab_anchor(pts), q, count(poly))) {
            push(rings, copy(pts));
            vertices += count(pts);
        }
    }
    free(q);
    return rings;
}
Json *monolithic_slab(Json *p, Json *ring) {
    Json *f = get(p, "foundation"), *s = node(OBJECT), *foot = put(s, "footing", node(OBJECT));
    setstr(s, "levelId", id(site_floor(p)));
    put(s, "pts", copy(ring));
    setnum(s, "thickness", number(f, "slabThickness", 4));
    setnum(foot, "width", number(f, "footingWidth", 16));
    setnum(foot, "depth", number(f, "slabEdgeDepth", 20));
    if (option(f, "slabChamfer", true)) {
        setnum(foot, "chamferWidth", number(f, "chamferWidth", 8));
        setnum(foot, "chamferHeight", number(f, "chamferHeight", 8));
    }
    return s;
}
double slab_volume(Json *p, Json *slab) {
    Json *pts = get(slab, "pts"), *f = get(slab, "footing");
    int n = count(pts);
    if (flag(slab, "hole") || n < 3 || n > 2048)
        return 0;
    double t = number(slab, "thickness", 4), depth = num(f, "depth") - t;
    Json *holes = slab_cuts(p, slab);
    double volume = t * sheet_area(pts, holes);
    drop(holes);
    if (depth <= 0 || num(f, "width") <= 0)
        return volume;
    V *q = resize(NULL, (size_t)n * 3 * sizeof(V)), *outer = q + n, *inner = outer + n;
    EACH (pts, i)
        q[i] = xy(at(pts, i));
    if (!offset_ring(q, n, -num(f, "offset"), outer))
        memcpy(outer, q, sizeof(V) * (size_t)n);
    bool hollow = offset_ring(q, n, num(f, "width") - num(f, "offset"), inner);
    double inside_area = hollow ? fabs(ring_area(inner, n)) : 0;
    volume += fmax(0, fabs(ring_area(outer, n)) - inside_area) * depth;
    if (hollow)
        for (int i = 0; i < n; i++)
            volume += dist(inner[i], inner[(i + 1) % n]) * fmax(0, num(f, "chamferWidth")) *
                      clamp(num(f, "chamferHeight"), 0, depth) * .5;
    free(q);
    return volume;
}
static void place_slab(Json *points) {
    if (app.variant == SLAB_CUT && !slab_target(points, NULL)) {
        notice(L"Draw the hole inside a slab on this floor.");
        return;
    }
    Json *o = create(plan(), "slabs", level_id());
    put(o, "pts", copy(points));
    if (app.variant == SLAB_CUT)
        setbool(o, "hole", true);
    else {
        setnum(o, "top", 0);
        setnum(o, "thickness", number(get(plan(), "foundation"), "slabThickness", 4));
        if (app.variant == SLAB_EDGE) {
            Json *edge = put(o, "footing", node(OBJECT));
            setnum(edge, "width", 12);
            setnum(edge, "depth", 16);
        }
    }
    select_one(o);
    changed(true);
}
bool foundation_click(V pos) {
    if (app.variant != ROUND_PIER && app.variant != SQUARE_PAD)
        return false;
    bool round0 = app.variant == ROUND_PIER;
    Json *o = create(plan(), "piers", level_id());
    setxy(o, snap_position(pos, false, keydown(VK_CONTROL), keydown('S'), false));
    setstr(o, "shape", round0 ? "round" : "square");
    setnum(o, "width", round0 ? 12 : 24);
    setnum(o, "height", round0 ? 24 : 8);
    setnum(o, "top", 0);
    select_one(o);
    changed(true);
    return true;
}
Json *foundation_level(Json *p) {
    Json *f = get(p, "foundation"), *l = find_id(get(p, "levels"), text(f, "levelId"));
    return l && !is(f, "type", "slab") ? l : site_floor(p);
}
bool foundation_switch_allowed(Json *p, Json *next) {
    Json *prior = get(p, "foundation");
    bool has_level = find_id(get(p, "levels"), text(prior, "levelId")) != NULL;
    if (!is(next, "type", "slab")) {
        if (!has_level && *text(next, "type") && option(next, "built", flag(prior, "built")) &&
            unclaimed_basement(p))
            return native_prompt(app.main,
                                 L"Build on the existing floor below the first floor? Its height will change. "
                                 L"Items on it will stay.",
                                 L"Build Foundation", MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2) == IDYES;
        return true;
    }
    if (!has_level)
        return true;
    return native_prompt(app.main,
                         L"Switching to a slab removes the foundation floor and its contents. Continue?",
                         L"Build Foundation", MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2) == IDYES;
}
static void foundation_options(bool build);
bool foundation_specification(Json *o) {
    if (o && o == get(plan(), "foundation") && flag(o, "built")) {
        foundation_options(true);
        return true;
    }
    bool slab = find_id(get(plan(), "slabs"), id(o)) == o;
    if (!o || (!slab && find_id(get(plan(), "piers"), id(o)) != o))
        return false;
    Json *temp = copy(o), *materials = finish_choices(NULL, NULL), *m = get(plan(), "materials");
    char slot[512];
    snprintf(slot, sizeof slot, "%s:%s", id(o), slab ? "surface" : "body");
    setstr(temp, "material", get(m, slot) ? text(m, slot) : "concrete");
    setbool(temp, "edge", get(o, "footing") != NULL);
    const Setting f[] = {{L"Slab", "thickness", L"Thickness", POSITIVE, 4, .1, 1200},
                         {L"Slab", "top", L"Top above floor", DISTANCE, 0, -12000, 12000},
                         {L"Slab", "hole", L"Cut a hole in slabs", CHECK_BOX},
                         {L"Slab", "material", L"Material", CHOICE, 0, 0, 0, NULL, materials},
                         {L"Footing", "edge", L"Thickened edge", CHECK_BOX},
                         {L"Footing", "footing.depth", L"Depth below top", POSITIVE, 16, .1, 1200},
                         {L"Footing", "footing.width", L"Footing width", POSITIVE, 12, .1, 1200},
                         {L"Footing", "footing.offset", L"Extension past edge", DISTANCE, 0, -1200, 1200},
                         {L"Footing", "footing.chamferWidth", L"Chamfer width", DISTANCE, 0, 0, 1200},
                         {L"Footing", "footing.chamferHeight", L"Chamfer height", DISTANCE, 0, 0, 1200}};
    const Setting g[] = {{L"Pier", "shape", L"Shape", CHOICE, 0, 0, 0, "round=Round pier|square=Square pad"},
                         {L"Pier", "width", L"Diameter or width", POSITIVE, 12, .1, 12000},
                         {L"Pier", "top", L"Top above floor", DISTANCE, 0, -12000, 12000},
                         {L"Pier", "height", L"Height", POSITIVE, 24, .1, 12000},
                         {L"Pier", "rotation", L"Rotation (degrees)", DEGREES, 0, -360, 360},
                         {L"Pier", "material", L"Material", CHOICE, 0, 0, 0, NULL, materials}};
    Inspector ui = {slab ? L"Slab Specification" : L"Pier Specification", temp, slab ? f : g,
                    slab ? COUNT(f) : COUNT(g)};
    if (inspect_settings(&ui)) {
        if (slab && flag(temp, "hole") && !flag(o, "hole") && !slab_target(get(o, "pts"), o)) {
            drop(temp);
            release_finish_choices(materials);
            notice(L"A slab hole needs another slab on this floor.");
            return true;
        }
        if (*text(temp, "material"))
            setstr(m, slot, text(temp, "material"));
        if (slab) {
            if (flag(temp, "edge") && !flag(temp, "hole")) {
                Json *foot = ensure(temp, "footing", OBJECT);
                if (!get(foot, "depth"))
                    setnum(foot, "depth", 16);
                if (!get(foot, "width"))
                    setnum(foot, "width", 12);
            } else {
                unset(temp, "footing");
                unset(o, "footing");
            }
        }
        unset(temp, "edge");
        unset(temp, "material");
        merge_fields(o, temp);
        changed(true);
    }
    drop(temp);
    release_finish_choices(materials);
    return true;
}
static void foundation_options(bool build) {
    Json *p = plan(), *prior = get(p, "foundation"), *temp = copy(prior);
    if (option(prior, "gradeAuto", true))
        setnum(temp, "grade", grade_height(p));
    const Setting f[] = {{L"Foundation", "type", L"Type", CHOICE, 0, 0, 0,
                          "crawlspace=Crawlspace|basement=Basement|slab=Monolithic slab|piers=Piers and beams"},
                         {L"Foundation", "auto", L"Rebuild with first floor", CHECK_BOX},
                         {L"Foundation", "stemHeight", L"Crawlspace height", POSITIVE, 30, 6, 12000},
                         {L"Foundation", "basementHeight", L"Basement height", POSITIVE, 97.125, 24, 12000},
                         {L"Foundation", "wallThickness", L"Wall thickness", POSITIVE, 8, 2, 120},
                         {L"Foundation", "sillPlate", L"Treated sill plate", CHECK_BOX, 1},
                         {L"Foundation", "vents", L"Crawlspace vents", CHECK_BOX, 1},
                         {L"Foundation", "garageDrop", L"Garage floor drop", DISTANCE, 4, 0, 120},
                         {L"Foundation", "gradeAuto", L"Automatic finished grade", CHECK_BOX, 1},
                         {L"Foundation", "grade", L"Finished grade", DISTANCE, -19.5, -12000, 12000},
                         {L"Footings and slab", "footingWidth", L"Footing width", POSITIVE, 16, 2, 1200},
                         {L"Footings and slab", "footingDepth", L"Footing depth", POSITIVE, 8, 1, 1200},
                         {L"Footings and slab", "slabThickness", L"Slab thickness", POSITIVE, 4, 1, 1200},
                         {L"Footings and slab", "slabEdgeDepth", L"Slab edge depth", POSITIVE, 20, 2, 1200},
                         {L"Footings and slab", "slabChamfer", L"Chamfer slab edge", CHECK_BOX, 1},
                         {L"Footings and slab", "chamferWidth", L"Chamfer width", DISTANCE, 8, 0, 1200},
                         {L"Footings and slab", "chamferHeight", L"Chamfer height", DISTANCE, 8, 0, 1200},
                         {L"Piers", "pierHeight", L"Height to floor", POSITIVE, 36, 12, 12000},
                         {L"Piers", "pierSpacing", L"Maximum spacing", POSITIVE, 96, 24, 12000},
                         {L"Piers", "pierDiameter", L"Diameter", POSITIVE, 12, 4, 1200}};
    Inspector ui = {build ? L"Build Foundation" : L"Foundation Defaults", temp, f, COUNT(f)};
    if (inspect_settings(&ui)) {
        if (build)
            setbool(temp, "built", true);
        bool remove = is(temp, "type", "slab") && find_id(get(p, "levels"), text(prior, "levelId"));
        bool keep = build && selected(prior);
        if (visiting_specs() || foundation_switch_allowed(p, temp)) {
            select_one(NULL);
            bool ok = apply_foundation(p, temp);
            if (ok && (build || remove)) {
                Json *levels = get(p, "levels"), *l = foundation_level(p);
                EACH (levels, i)
                    if (at(levels, i) == l)
                        app.level = i;
                if (keep)
                    select_one(get(p, "foundation"));
            }
            changed(ok);
        }
    }
    drop(temp);
}
void delete_foundation(bool erase_selected) {
    Json *p = plan(), *f = get(p, "foundation");
    if (!flag(f, "built") || item_locked(f))
        return;
    bool has_floor = find_id(get(p, "levels"), text(f, "levelId")) != NULL;
    bool mixed = erase_selected && selection_count() > 1;
    const wchar_t *message =
        has_floor ? (mixed ? L"Remove the selected items, the foundation and all items on its floor?"
                           : L"Remove the foundation and all items on its floor?")
        : mixed   ? L"Remove the selected items and the foundation?"
                  : L"Remove the foundation?";
    if (native_prompt(app.main, message, L"Delete Foundation", MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2) !=
        IDYES)
        return;
    Json *opts = copy(f);
    setbool(opts, "auto", false);
    setbool(opts, "built", false);
    if (mixed)
        erase_selection();
    else
        select_one(NULL);
    clear_entity_bindings(p, f);
    bool ok = apply_foundation(p, opts);
    drop(opts);
    if (ok && has_floor && app.level > 0)
        app.level--;
    changed(ok);
}
bool foundation_command(int cmd) {
    Json *p = plan(), *f = get(p, "foundation");
    if ((cmd == FOUNDATION_AUTO || cmd == FOUNDATION_SELECT || cmd == FOUNDATION_REMOVE) &&
        (!flag(f, "built") || item_locked(f)))
        return true;
    switch (cmd) {
    case BASEMENT:
    case FOUNDATION_DEFAULTS:
        foundation_options(cmd == BASEMENT);
        break;
    case FOUNDATION_AUTO: {
        bool keep = selected(f);
        Json *opts = copy(f);
        setbool(opts, "auto", !flag(f, "auto"));
        select_one(NULL);
        bool ok = apply_foundation(p, opts);
        drop(opts);
        if (ok && keep)
            select_one(get(p, "foundation"));
        changed(ok);
        break;
    }
    case FOUNDATION_SELECT: {
        Json *levels = get(p, "levels"), *l = foundation_level(p);
        set_tool(SELECT_TOOL);
        EACH (levels, i)
            if (at(levels, i) == l && app.level != i)
                change_floor(i);
        select_one(f);
        panel(P_PROPERTIES);
        update_ui();
        redraw();
        break;
    }
    case FOUNDATION_REMOVE:
        delete_foundation(false);
        break;
    case SLAB_DRAW:
    case SLAB_EDGE:
    case SLAB_CUT:
        start_sketch(RECT_TOOL, cmd, true, place_slab, NULL);
        break;
    case ROUND_PIER:
    case SQUARE_PAD:
        start_variant(RECT_TOOL, cmd, NULL);
        break;
    default:
        return false;
    }
    return true;
}
