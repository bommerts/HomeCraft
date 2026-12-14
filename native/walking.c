#include "desktop.h"

/* Camera bump tests and first-person movement share the same solids. A
   camera has a small clearance around its lens, a person needs headroom
   from the highest step they can climb to their eyes. */
enum { MAX_BARRIERS = 262144, MAX_WALK_POINTS = 524288, LEAF_SIZE = 12 };
typedef struct {
    V a, b;
    double half, low, high;
} Barrier;
typedef struct {
    V lo, hi;
    int left, right, first, n;
} Branch;
typedef struct {
    Bounds box;
    int first, n;
    V origin, slope;
    double z;
    bool deck;
} SurfacePatch;
struct WalkWorld {
    Json *p;
    const WalkSite *site;
    Barrier *blocks;
    int n, capacity;
    Branch *tree;
    int nodes;
    SurfacePatch *surfaces;
    int patches, patch_capacity;
    V *points;
    int vertices, point_capacity;
    bool limited;
};

static void block(WalkWorld *w, V a, V b, double thick, double low, double high) {
    if (!(high > low + .0001) || thick < 0 || !isfinite(a.x + a.y + b.x + b.y + thick + low + high))
        return;
    if (w->n == MAX_BARRIERS) {
        w->limited = true;
        return;
    }
    if (w->n == w->capacity) {
        w->capacity = w->capacity ? w->capacity * 2 : 64;
        w->blocks = resize(w->blocks, sizeof *w->blocks * (size_t)w->capacity);
    }
    w->blocks[w->n++] = (Barrier){a, b, thick * .5, low, high};
}
static int horizontal_order(const void *a, const void *b) {
    const Barrier *p = a, *q = b;
    double x = p->a.x + p->b.x, y = q->a.x + q->b.x;
    return (x > y) - (x < y);
}
static int vertical_order(const void *a, const void *b) {
    const Barrier *p = a, *q = b;
    double x = p->a.y + p->b.y, y = q->a.y + q->b.y;
    return (x > y) - (x < y);
}
static int partition_blocks(WalkWorld *w, int first, int n) {
    int slot = w->nodes++;
    Branch *b = w->tree + slot;
    V a = v(INFINITY, INFINITY), z = v(-INFINITY, -INFINITY);
    for (int i = first; i < first + n; i++) {
        Barrier r = w->blocks[i];
        a.x = fmin(a.x, fmin(r.a.x, r.b.x) - r.half);
        a.y = fmin(a.y, fmin(r.a.y, r.b.y) - r.half);
        z.x = fmax(z.x, fmax(r.a.x, r.b.x) + r.half);
        z.y = fmax(z.y, fmax(r.a.y, r.b.y) + r.half);
    }
    *b = (Branch){.lo = a, .hi = z, .first = first, .n = n};
    if (n > LEAF_SIZE) {
        qsort(w->blocks + first, (size_t)n, sizeof *w->blocks,
              z.x - a.x > z.y - a.y ? horizontal_order : vertical_order);
        b->left = partition_blocks(w, first, n / 2);
        b->right = partition_blocks(w, first + n / 2, n - n / 2);
    }
    return slot;
}
bool camera_crosses(V from, V to, V a, V b, double clearance) {
    double d = dist(to, closest(to, a, b));
    if (d < clearance && d < dist(from, closest(from, a, b)) - 1e-6)
        return true;
    V delta = sub(to, from), wall = sub(b, a);
    return cross(wall, sub(from, a)) * cross(wall, sub(to, a)) < 0 &&
           cross(delta, sub(a, from)) * cross(delta, sub(b, from)) < 0;
}
typedef struct {
    V from, to, lo, hi;
    double foot, head, radius;
    bool moving;
} Sweep;
static bool obstructed(const WalkWorld *w, int k, const Sweep *s) {
    const Branch *b = w->tree + k;
    if (b->hi.x < s->lo.x || b->hi.y < s->lo.y || b->lo.x > s->hi.x || b->lo.y > s->hi.y)
        return false;
    if (b->n > LEAF_SIZE)
        return obstructed(w, b->left, s) || obstructed(w, b->right, s);
    for (int j = b->first; j < b->first + b->n; j++) {
        const Barrier *r = w->blocks + j;
        if (r->high <= s->foot || r->low >= s->head)
            continue;
        double clear = r->half + s->radius;
        if (s->moving ? camera_crosses(s->from, s->to, r->a, r->b, clear)
                      : dist(s->to, closest(s->to, r->a, r->b)) < clear)
            return true;
    }
    return false;
}
static bool blocked(const WalkWorld *w, V from, V to, double low, double high, double radius, bool moving) {
    if (!w)
        return false;
    if (w->limited)
        return true;
    Sweep test = {from,
                  to,
                  v(fmin(from.x, to.x) - radius, fmin(from.y, to.y) - radius),
                  v(fmax(from.x, to.x) + radius, fmax(from.y, to.y) + radius),
                  low,
                  high,
                  radius,
                  moving};
    return w->n && obstructed(w, 0, &test);
}
bool camera_bump(const WalkWorld *w, V from, V to, double eye) {
    return blocked(w, from, to, eye - 6.000001, eye + 6.000001, 6, true);
}

static void patch(WalkWorld *w, const V *q, int n, double z, V origin, V slope, bool deck) {
    if (n < 3 || !isfinite(z))
        return;
    if (n > MAX_WALK_POINTS - w->vertices) {
        w->limited = true;
        return;
    }
    if (w->patches == w->patch_capacity) {
        w->patch_capacity = w->patch_capacity ? w->patch_capacity * 2 : 32;
        w->surfaces = resize(w->surfaces, sizeof *w->surfaces * (size_t)w->patch_capacity);
    }
    if (w->vertices + n > w->point_capacity) {
        int capacity = w->point_capacity ? w->point_capacity : 128;
        while (capacity < w->vertices + n)
            capacity *= 2;
        w->points = resize(w->points, sizeof *w->points * (size_t)capacity);
        w->point_capacity = capacity;
    }
    SurfacePatch *f = w->surfaces + w->patches++;
    *f = (SurfacePatch){.first = w->vertices, .n = n, .z = z, .origin = origin, .slope = slope, .deck = deck};
    for (int i = 0; i < n; i++) {
        include(&f->box, q[i]);
        w->points[w->vertices++] = q[i];
    }
}
static double surface_at(const WalkWorld *w, V q, double last, bool deck) {
    double best = -INFINITY;
    for (int i = 0; i < w->patches; i++) {
        const SurfacePatch *s = w->surfaces + i;
        double tol = deck ? .26 : .00001;
        if (s->deck != deck || q.x < s->box.lo.x - tol || q.x > s->box.hi.x + tol || q.y < s->box.lo.y - tol ||
            q.y > s->box.hi.y + tol)
            continue;
        V *points = w->points + s->first;
        bool hit = inside(q, points, s->n);
        for (int k = 0; k < s->n && !hit; k++)
            hit = dist(q, closest(q, points[k], points[(k + 1) % s->n])) <= tol;
        if (!hit)
            continue;
        double z = s->z + dot(s->slope, sub(q, s->origin));
        if (fabs(z - last) < fabs(best - last))
            best = z;
    }
    return best;
}
static void stair_patch(void *ctx, const Tread *t) {
    WalkWorld *w = ctx;
    double z = t->top;
    V slope = {0};
    if (t->flight || t->ramp) {
        V d = sub(t->back[0], t->front[0]);
        slope = mul(d, t->step / fmax(1e-9, dot(d, d)));
        z -= t->step * (t->ramp ? 1 : .5);
        for (int i = 0; i < 2; i++)
            block(w, t->front[i], t->back[i], 1.5, t->top - t->step - (t->ramp ? 2 : 10), t->top + 2);
    }
    patch(w, t->points, t->count, z, t->front[0], slope, false);
}
static void rails(WalkWorld *w, RailList *list) {
    for (int i = 0; i < list->n; i++) {
        RailRun r = list->runs[i];
        int n = fabs(r.za - r.zb) < .001 ? 1 : (int)clamp(ceil(dist(r.a, r.b) / 12), 1, 2048);
        V d = mul(sub(r.b, r.a), 1. / n);
        double dz = (r.zb - r.za) / n;
        for (int j = 0; j < n; j++) {
            double z = r.za + j * dz;
            block(w, add(r.a, mul(d, j)), add(r.a, mul(d, j + 1)), r.guard ? 3.5 : 3, fmin(z, z + dz) - 2,
                  fmax(z, z + dz) + r.height);
        }
    }
    list->n = 0;
}
static void deck_patches(WalkWorld *w, Deck *d) {
    patch(w, d->outline, d->n, d->top, v(0, 0), v(0, 0), true);
    for (int i = 0; i < d->used; i++) {
        DeckPart *p = d->parts + i;
        if (p->type == DK_STEP || p->type == DK_STEP_BLOCK || p->type == DK_PAD)
            patch(w, p->q, 4, p->z, v(0, 0), v(0, 0), true);
        else if (p->type == DK_COLUMN)
            block(w, mul(add(p->q[0], p->q[3]), .5), mul(add(p->q[1], p->q[2]), .5), dist(p->q[0], p->q[3]),
                  p->z - p->depth, p->z);
    }
    rails(w, &d->rails);
    free_deck(d);
}
static int opening_order(const void *a, const void *b) {
    Json *u = *(Json *const *)a, *z = *(Json *const *)b;
    int order = strcmp(text(u, "wallId"), text(z, "wallId"));
    if (order)
        return order;
    double x = num(u, "offset") - .5 * num(u, "width"), y = num(z, "offset") - .5 * num(z, "width");
    return (x > y) - (x < y);
}
static void wall_span(WalkWorld *world, Json *wall, Profiles profile, double base, double start, double end,
                      Json *gap) {
    if (end - start < .001)
        return;
    double mid = (start + end) * .5,
           top = fmax(top_at(wall, profile, start, mid), top_at(wall, profile, end, mid));
    for (int i = 0; i < profile.n; i++) {
        Rise r = profile.items[i];
        if (r.a >= start && r.a < end)
            top = fmax(top, top_at(wall, profile, r.a, r.a + .0001));
        if (r.b <= end && r.b > start)
            top = fmax(top, top_at(wall, profile, r.b, r.b - .0001));
    }
    top += base;
    V a = along(wall, start), b = along(wall, end);
    double width = num(wall, "thickness");
    if (!gap || is(gap, "kind", "window"))
        block(world, a, b, width, base, top);
    else {
        double sill = base + num(gap, "sill");
        block(world, a, b, width, base, fmin(sill, top));
        block(world, a, b, width, fmax(base, sill + num(gap, "height")), top);
    }
}
static void wall_blocks(WalkWorld *world, Json *wall, Profiles profile, double base, Json **slots, int n) {
    if (is(wall, "kind", "divider") || is(wall, "kind", "slab-footing"))
        return;
    int first = 0, limit = n;
    while (first < limit) {
        int j = first + (limit - first) / 2;
        if (strcmp(text(slots[j], "wallId"), id(wall)) < 0)
            first = j + 1;
        else
            limit = j;
    }
    double start = 0, len = length(vec(wall));
    for (int j = first; j < n && is(slots[j], "wallId", id(wall)); j++) {
        Json *gap = slots[j];
        double mid = num(gap, "offset"), half = num(gap, "width") * .5;
        double a = clamp(mid - half, start, len), b = clamp(mid + half, a, len);
        wall_span(world, wall, profile, base, start, a, NULL);
        wall_span(world, wall, profile, base, a, b, gap);
        start = b;
    }
    wall_span(world, wall, profile, base, start, len, NULL);
}
static void object_blocks(WalkWorld *w, Json *level) {
    Json *p = w->p, *objects = get(p, "objects");
    double base = num(level, "elevation");
    EACH (objects, i) {
        Json *o = at(objects, i);
        if (!is(o, "levelId", id(level)))
            continue;
        double bottom = base + num(o, "elevation");
        if (cabinet_type(o)) {
            Cabinet c = cabinet(p, o);
            if (c.wall || SAME(c.family, "shelf"))
                continue;
            Footprint shape = cabinet_outline(c, false);
            for (int j = 0; j < shape.n; j++)
                block(w, shape.pt[j], shape.pt[(j + 1) % shape.n], 1, bottom, bottom + c.height + 2);
        } else if (is(get(definition(app.lib, o), "fx"), "chimney", "masonry")) {
            Cabinet c = cabinet(p, o);
            double depth = fmax(6, c.depth - num(get(o, "props"), "hearthDepth"));
            V mid = add(c.center, mul(c.d, (depth - c.depth) * .5)), r = mul(c.u, c.width * .5);
            block(w, sub(mid, r), add(mid, r), depth, bottom, bottom + c.height);
        }
    }
    Json *tops = get(p, "countertops");
    EACH (tops, i) {
        Json *top = at(tops, i);
        if (!is(top, "levelId", id(level)) || !count(get(top, "waterfall")))
            continue;
        Kitchen kitchen = counter_runs(p, level);
        for (int j = 0; j < kitchen.n; j++) {
            Counter t = kitchen.tops[j];
            int n = count(t.outline);
            for (int a = 0; t.waterfall && a < n; a++)
                if (t.waterfall[a])
                    block(w, xy(at(t.outline, a)), xy(at(t.outline, (a + 1) % n)), t.thickness, base,
                          base + t.bottom);
        }
        free_kitchen(&kitchen);
        break;
    }
}
static void level_blocks(WalkWorld *w, int index, Json **slots, int n, RailList *rail) {
    Json *p = w->p, *level = at(get(p, "levels"), index), *walls = get(p, "walls"), *beams = get(p, "beams");
    double base = num(level, "elevation");
    Faces faces = detect(p, id(level));
    Profiles prof = build_wall_profiles(app.lib, p, index, &faces);
    EACH (walls, i) {
        Json *wall = at(walls, i);
        if (!is(wall, "levelId", id(level)))
            continue;
        if (is(wall, "kind", "railing")) {
            railing_runs(p, wall, rail);
            rails(w, rail);
        } else if (is(wall, "kind", "deck-railing")) {
            Deck d = deck_railing(p, wall, &faces);
            deck_patches(w, &d);
        } else
            wall_blocks(w, wall, wall_profile(prof, wall), base, slots, n);
    }
    free(prof.items);
    if (index > 0 && count(get(p, "stairs"))) {
        well_guards(p, index, &faces, rail);
        rails(w, rail);
    }
    EACH (beams, i) {
        Json *o = at(beams, i);
        if (!is(o, "levelId", id(level)))
            continue;
        double top = base + beam_top(app.lib, p, level, &faces, o);
        block(w, pt(o, "a"), pt(o, "b"), num(o, "width"), top - num(o, "depth"), top);
    }
    object_blocks(w, level);
    Json *decks = get(p, "decks");
    for (int i = -count(decks); i < faces.n; i++) {
        Json *o = i < 0 ? at(decks, -i - 1) : faces.room[i].tag;
        if (!is(o, "levelId", id(level)) || (i >= 0 && !is_platform(p, o)))
            continue;
        Deck d = walking_deck(p, o, &faces, i);
        deck_patches(w, &d);
    }
    free_faces(&faces);
}
static void boundary_blocks(WalkWorld *w) {
    Json *p = w->p, *fences = get(p, "fences"), *walls = get(p, "terrainWalls");
    if (!count(fences) && !count(walls))
        return;
    TerrainField *field = terrain_field(p);
    double grade = number(settings(p), "grade", grade_height(p));
    EACH (fences, i) {
        Json *o = at(fences, i);
        FenceLayout f = fence_layout(o);
        if (f.limited)
            w->limited = true;
        for (int j = 0; j < f.n && (j + 1 < f.n || f.closed); j++) {
            if (f.post[j].gate)
                continue;
            V a = f.post[j].p, b = f.post[(j + 1) % f.n].p;
            double x = landscape_height(field, a, grade), y = landscape_height(field, b, grade);
            block(w, a, b, 4, fmin(x, y) - 6, fmax(x, y) + num(o, "height"));
        }
        free_fence(&f);
    }
    EACH (walls, i) {
        Json *o = at(walls, i);
        if (is(o, "kind", "curb"))
            continue;
        bool closed = flag(o, "closed");
        Json *line = site_path(o, closed);
        for (int j = 0; j < count(line) && (j + 1 < count(line) || closed); j++) {
            V a = xy(at(line, j)), b = xy(at(line, (j + 1) % count(line)));
            double x = landscape_height(field, a, grade), y = landscape_height(field, b, grade);
            block(w, a, b, number(o, "thickness", 4), fmin(x, y) - 12, fmax(x, y) + num(o, "height") + 48);
        }
        drop(line);
    }
    terrain_free(field);
}
WalkWorld *walk_world(Json *p, const WalkSite *site) {
    WalkWorld *w = resize(NULL, sizeof *w);
    *w = (WalkWorld){.p = p, .site = site};
    RailList runs = {0};
    Json *levels = get(p, "levels"), *ops = get(p, "openings"), *stairs = get(p, "stairs");
    Json **slots = NULL;
    if (count(ops)) {
        size_t bytes = (size_t)count(ops) * sizeof *slots;
        slots = resize(NULL, bytes);
        memcpy(slots, ops->child, bytes);
        qsort(slots, (size_t)count(ops), sizeof *slots, opening_order);
    }
    EACH (levels, i)
        level_blocks(w, i, slots, count(ops), &runs);
    free(slots);
    EACH (stairs, i) {
        Json *o = at(stairs, i);
        stair_layout(p, o, stair_patch, w);
        stair_rails(p, o, &runs);
        rails(w, &runs);
    }
    free(runs.runs);
    Scene scene = {.plan = p, .lib = app.lib};
    chimney_list(&scene);
    for (int i = 0; i < scene.nstacks; i++) {
        Chimney c = scene.stacks[i];
        for (int j = 0; j < c.n; j++)
            block(w, c.q[j], c.q[(j + 1) % c.n], 0, c.base, c.top);
    }
    free(scene.stacks);
    boundary_blocks(w);
    if (w->n) {
        /* A leaf has at least six items, except when the root is a leaf. */
        w->tree = resize(NULL, (4 * (size_t)w->n / LEAF_SIZE + 1) * sizeof *w->tree);
        partition_blocks(w, 0, w->n);
    }
    return w;
}
void free_walk_world(WalkWorld *w) {
    if (!w)
        return;
    free(w->tree);
    free(w->blocks);
    free(w->points);
    free(w->surfaces);
    free(w);
}
bool walkable(Json *p, const char *level, V pos) {
    Json *floor = find_id(get(p, "levels"), level);
    if (!floor)
        return false;
    WalkWorld *w = walk_world(p, NULL);
    double base = num(floor, "elevation");
    bool ok = !blocked(w, pos, pos, base + 14, base + fmax(15, number(camera_defaults(p), "eyeHeight", 60)), 10,
                       false);
    free_walk_world(w);
    return ok;
}
bool walking_step(const WalkWorld *world, int *floor_index, V start, V end, double *height, double eye,
                  bool bump) {
    Json *p = world->p, *levels = get(p, "levels"), *current = at(levels, *floor_index);
    if (!current)
        return false;
    const WalkSite *site = world->site;
    double last = *height;
    if (bump && blocked(world, start, end, last + 14, last + fmax(15, eye), 10, true))
        return false;
    double candidate = surface_at(world, end, last, false);
    if (fabs(candidate - last) > 14.0001)
        candidate = -INFINITY;
    bool on_stair = fabs(surface_at(world, start, last, false) - last) < .1;
    if (!isfinite(candidate)) {
        double porch = surface_at(world, end, last, true);
        if (isfinite(porch) && fabs(porch - last) <= 14.0001) {
            *height = porch;
            return true;
        }
        if (!on_stair && (site || count(get(p, "slabs")) || count(get(p, "roomTags")) ||
                          fabs(last - num(current, "elevation")) > .01)) {
            double z = walk_level_base(p, current, site, end);
            if (isfinite(z)) {
                if (fabs(z - last) > 14.0001)
                    return false;
                *height = z;
                return true;
            }
        }
    }
    int nearest = *floor_index;
    double target = isfinite(candidate) ? candidate : last;
    EACH (levels, i) {
        Json *level = at(levels, i);
        if (is(level, "kind", "basement") && num(level, "height") < 72)
            continue;
        if (fabs(num(level, "elevation") - target) < fabs(num(at(levels, nearest), "elevation") - target))
            nearest = i;
    }
    double ground = num(at(levels, nearest), "elevation");
    if (!isfinite(candidate)) {
        double grade = number(settings(p), "grade", grade_height(p));
        // Leaving a paved landing can put the walker slightly above grade.
        // Continue onto the ground instead of jumping up to the room floor.
        if (fabs(last - grade) < fabs(last - ground) && (on_stair || fabs(last - grade) <= 14.0001))
            ground = grade;
        if (on_stair && fabs(ground - last) > 14.0001)
            return false;
        candidate = ground;
    }
    if (nearest != *floor_index && fabs(candidate - ground) < 10) {
        if (bump && blocked(world, start, end, candidate + 14, candidate + fmax(15, eye), 10, true))
            return false;
        *floor_index = nearest;
    }
    *height = candidate;
    return true;
}
bool walk_step(Json *p, int *floor_index, V start, V end, double *height) {
    WalkSite *site = walk_site(p);
    bool ok = walk_step_on(p, floor_index, start, end, height, site);
    walk_site_free(site);
    return ok;
}
bool walk_step_on(Json *p, int *floor_index, V start, V end, double *height, const WalkSite *site) {
    WalkWorld *w = walk_world(p, site);
    bool ok =
        walking_step(w, floor_index, start, end, height, number(camera_defaults(p), "eyeHeight", 60), true);
    free_walk_world(w);
    return ok;
}
