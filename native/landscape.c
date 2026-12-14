#include "desktop.h"

static int stop_order(const void *a, const void *b) {
    double x = ((const FencePost *)a)->s, y = ((const FencePost *)b)->s;
    return (x > y) - (x < y);
}
static bool gate_here(Json *gates, double s, double tol) {
    EACH (gates, i) {
        Json *gate = at(gates, i);
        if (fabs(num(gate, "s") - s) < num(gate, "width") * .5 - tol)
            return true;
    }
    return false;
}
void free_fence(FenceLayout *f) {
    free(f->post);
    *f = (FenceLayout){0};
}
FenceLayout fence_layout(Json *o) {
    Json *pts = get(o, "pts"), *gates = get(o, "gates");
    bool closed = flag(o, "closed") && count(pts) > 2;
    double len = site_path_length(pts, closed), spacing = fmax(12, number(o, "postSpacing", 96));
    FenceLayout f = {.length = len, .closed = closed};
    if (len < 1 || count(pts) < 2)
        return f;
    double budget = ceil(len / spacing) + count(pts) + count(gates) * 2. + 3;
    if (!isfinite(budget) || budget > 8192) {
        f.limited = true;
        return f;
    }
    FencePost *stops = resize(NULL, (size_t)budget * sizeof *stops);
    int n = 0;
    double s = 0;
    for (int i = 1; i < count(pts) + (closed ? 1 : 0); i++) {
        double d = dist(xy(at(pts, i - 1)), xy(at(pts, i % count(pts))));
        int pieces = (int)fmax(1, ceil(d / spacing - 1e-6));
        for (int j = 0; j < pieces; j++)
            stops[n++] = (FencePost){.s = s + d * j / pieces, .end = j == 0};
        s += d;
    }
    stops[n++] = (FencePost){.s = len, .end = true};
    EACH (gates, i) {
        Json *gate = at(gates, i);
        for (int k = -1; k <= 1; k += 2) {
            double q = num(gate, "s") + k * num(gate, "width") * .5;
            if (q >= 0 && q <= len)
                stops[n++] = (FencePost){.s = q, .end = true};
        }
    }
    qsort(stops, (size_t)n, sizeof *stops, stop_order);
    int m = 0;
    for (int i = 0; i < n; i++) {
        FencePost a = stops[i];
        if (gate_here(gates, a.s, .5))
            continue;
        if (m && a.s - stops[m - 1].s < .5)
            stops[m - 1].end |= a.end;
        else
            stops[m++] = a;
    }
    f.post = stops;
    for (int i = 0; i < m; i++) {
        FencePost a = stops[i];
        if (!a.end && ((i > 0 && stops[i - 1].end && a.s - stops[i - 1].s < 12) ||
                       (i + 1 < m && stops[i + 1].end && stops[i + 1].s - a.s < 12)))
            continue;
        if (closed && i == m - 1 && a.s >= len - .5 && stops[0].s < .5)
            continue;
        a.p = site_path_at(pts, closed, a.s, &a.dir);
        stops[f.n++] = a;
    }
    for (int i = 0; i < f.n; i++) {
        double next = i + 1 < f.n ? stops[i + 1].s : len;
        stops[i].gate = gate_here(gates, (stops[i].s + next) * .5, 0);
    }
    return f;
}

static V3 xyz0(V p, double z) {
    return (V3){p.x, z, p.y};
}
static void graded_bar(Scene *s, V a, V b, double w, double lo0, double hi0, double lo1, double hi1,
                       uint32_t rgb) {
    if (dist(a, b) < .001 || w <= 0)
        return;
    V off = mul(perp(unit(sub(b, a))), w * .5);
    V q[] = {add(a, off), add(b, off), sub(b, off), sub(a, off)};
    V3 top[4], base[4];
    for (int i = 0; i < 4; i++) {
        bool end = i == 1 || i == 2;
        top[i] = xyz0(q[i], end ? hi1 : hi0);
        base[i] = xyz0(q[i], end ? lo1 : lo0);
    }
    model_quad(s, top[0], top[1], top[2], top[3], rgb);
    model_quad(s, base[3], base[2], base[1], base[0], rgb);
    for (int i = 0; i < 4; i++) {
        int j = (i + 1) % 4;
        model_quad(s, base[i], base[j], top[j], top[i], rgb);
    }
}
static double ground(Scene *s, V q) {
    return landscape_height(s->ground, q, number(settings(s->plan), "grade", grade_height(s->plan)));
}
static void fence_model(Scene *s, Json *o) {
    FenceLayout f = fence_layout(o);
    double h = num(o, "height");
    bool iron = is(o, "style", "wrought-iron"), chain = is(o, "style", "chain-link"),
         split = is(o, "style", "split-rail");
    bool horizontal = is(o, "style", "horizontal"), picket = is(o, "style", "picket");
    const char *finish = iron     ? "metal-black"
                         : chain  ? "metal-galvanized"
                         : picket ? "paint-white"
                                  : "wood-cedar";
    uint32_t base = iron ? 0x252428 : chain ? 0x94979a : picket ? 0xfffef6 : 0xb58960;
    uint32_t posts = surface_finish(s, o, "posts", finish, base),
             rails = surface_finish(s, o, "rails", finish, base);
    uint32_t boards = surface_finish(s, o, "boards", finish, base);
    int budget = 50000;
    for (int i = 0; i < f.n; i++) {
        FencePost post = f.post[i];
        V a = post.p;
        double z = ground(s, a), cap = z + h + (split ? 6 : 3);
        if (chain)
            cylinder_model(s, xyz0(a, z - 3), xyz0(a, cap), 1.25, 1.25, 8, posts);
        else {
            V q[4];
            double width = iron ? 2 : split ? 5 : 4;
            footprint(a, atan2(post.dir.y, post.dir.x), width, width, q);
            model_block(s, q, z - 3, cap, posts);
            if (!split) {
                footprint(a, atan2(post.dir.y, post.dir.x), width + 1, width + 1, q);
                model_block(s, q, cap, cap + 1, posts);
            }
        }
        if (!f.closed && i + 1 == f.n)
            continue;
        V b = f.post[(i + 1) % f.n].p, u = unit(sub(b, a));
        double length0 = dist(a, b);
        if (length0 < 1)
            continue;
        double z1 = ground(s, b);
        int rails0 = split ? 3 : 2;
        for (int j = 0; j < rails0; j++) {
            double y = split ? h * (j + 1) / 3. : j ? h - (chain ? 0 : 7) : 7;
            if (chain)
                cylinder_model(s, xyz0(a, z + y), xyz0(b, z1 + y), .7, .7, 8, rails);
            else
                graded_bar(s, a, b,
                           iron    ? 1.5
                           : split ? 3
                                   : 2,
                           z + y - 1.5, z + y + 1.5, z1 + y - 1.5, z1 + y + 1.5, rails);
        }
        if (post.gate)
            graded_bar(s, a, b, 2, z + 6, z + 9, z1 + h - 10, z1 + h - 7, rails);
        if (split || budget <= 0)
            continue;
        if (horizontal) {
            int n = (int)clamp(round(h / 6), 1, 100);
            for (int j = 0; j < n && budget > 0; j++, budget--) {
                double bottom = 2 + (h - 2) * j / n, top = bottom + (h - 2) / n - .45;
                graded_bar(s, a, b, 1, z + bottom, z + top, z1 + bottom, z1 + top, boards);
            }
            continue;
        }
        double pitch = chain ? 4 : iron ? 5 : picket ? 6 : 5.6;
        int n = (int)clamp(round(length0 / pitch), 1, 512);
        if (chain) {
            double spacing = length0 / n;
            for (int k = -n; k <= n && budget > 0; k++)
                for (int side = -1; side <= 1; side += 2) {
                    double t0 = clamp(k * spacing, 0, length0), t1 = clamp(k * spacing + h - 8, 0, length0);
                    if (t1 <= t0)
                        continue;
                    double x0 = side < 0 ? length0 - t0 : t0, x1 = side < 0 ? length0 - t1 : t1;
                    V start = add(a, mul(u, x0)), end = add(a, mul(u, x1));
                    double y0 = z + (z1 - z) * x0 / length0 + 5 + t0 - k * spacing,
                           y1 = z + (z1 - z) * x1 / length0 + 5 + t1 - k * spacing;
                    cylinder_model(s, xyz0(start, y0), xyz0(end, y1), .085, .085, 4, boards);
                    budget--;
                }
            continue;
        }
        for (int j = 0; j < n && budget > 0; j++, budget--) {
            double t = (j + .5) / n, bottom = z + (z1 - z) * t + 2;
            V q = add(add(a, mul(sub(b, a), t)), mul(perp(u), iron ? 0 : 1.4));
            double w = iron ? .65 : picket ? 3.5 : length0 / n - .12;
            if (w <= 0)
                continue;
            V arm = mul(u, w * .5);
            bar_model(s, sub(q, arm), add(q, arm), iron ? .65 : .85, bottom, bottom + h - 2, boards);
            if (picket || iron)
                cylinder_model(s, xyz0(q, bottom + h - 2), xyz0(q, bottom + h + .75), w * .48, 0, 4, boards);
        }
    }
    free_fence(&f);
}
static Range1 wall_heights(TerrainField *field, Json *o, V p, V dir, double grade) {
    double a = landscape_height(field, p, grade), b = a;
    if (is(o, "kind", "retaining")) {
        V off = mul(perp(dir), num(o, "thickness") * .5 + 8);
        a = landscape_height(field, add(p, off), grade);
        b = landscape_height(field, sub(p, off), grade);
    }
    return (Range1){fmin(a, b) - 6, fmax(a, b) + num(o, "height")};
}
double terrain_wall(Scene *scene, TerrainField *field, Json *o, double grade) {
    Json *line = site_path(o, false);
    uint32_t material = scene ? surface_finish(scene, o, "surface", text(o, "material"), 0xc6c1b8) : 0;
    /* Sample at regular distances along the whole wall, and at every
       bend. Share the elevation at a bend between the two segments. */
    double area = 0, total = site_path_length(line, false), start = 0;
    int divisions = (int)clamp(ceil(total / 24), 1, 65536), station = 1;
    Range1 h = {0};
    bool first = true;
    for (int i = 1; i < count(line); i++) {
        V a = xy(at(line, i - 1)), b = xy(at(line, i)), d = sub(b, a), u = unit(d);
        double end = start + length(d);
        if (end <= start + 1e-9)
            continue;
        if (first)
            h = wall_heights(field, o, a, u, grade);
        first = false;
        V last = a;
        for (;;) {
            double s = total * station / divisions;
            bool vertex = station >= divisions || s >= end - 1e-8;
            V next = vertex ? b : add(a, mul(u, s - start));
            Range1 t = wall_heights(field, o, next, u, grade);
            area += dist(last, next) * ((h.hi - h.lo + t.hi - t.lo) * .5 - 6);
            if (scene)
                graded_bar(scene, last, next, num(o, "thickness"), h.lo, h.hi, t.lo, t.hi, material);
            h = t;
            last = next;
            if (s <= end + 1e-8 && station < divisions)
                station++;
            if (vertex)
                break;
        }
        start = end;
    }
    drop(line);
    return fmax(0, area);
}

typedef struct {
    Scene *scene;
    Json *o;
    double grade, curb, thickness, water;
    bool pond;
    uint32_t surface, side;
} Hardscape;
static double paved_top(const Hardscape *h, V p) {
    return h->pond ? h->water : paving_height(h->scene->ground, h->o, p, h->grade) + h->curb;
}
static void slab_face(void *context, V a, V b, V c) {
    Hardscape *h = context;
    Scene *s = h->scene;
    V pts[] = {a, b, c};
    V3 upper[3], lower[3];
    for (int i = 0; i < 3; i++) {
        double z = paved_top(h, pts[i]);
        upper[i] = xyz0(pts[i], z);
        lower[i] = xyz0(pts[i], z - h->thickness);
    }
    s->triangle(s->user, upper[0], upper[2], upper[1], h->surface);
    if (h->pond)
        s->triangle(s->user, lower[0], lower[2], lower[1], h->side);
    else
        s->triangle(s->user, lower[0], lower[1], lower[2], h->side);
}
static void draped_slab(Hardscape *h, Json *ring) {
    Scene *s = h->scene;
    Json *rings = node(ARRAY);
    push(rings, ring);
    if (!h->pond && s->ground && count(s->ground->perimeter) >= 3) {
        Json *clip = node(ARRAY);
        push(clip, copy(s->ground->perimeter));
        Json *cut = shape_boolean(rings, clip, SHAPE_INTERSECTION);
        drop(clip);
        if (cut) {
            drop(rings);
            rings = cut;
        }
    }
    terrain_triangles(s->ground, rings, slab_face, h);
    EACH (rings, k) {
        Json *loop = at(rings, k);
        EACH (loop, i) {
            V start = xy(at(loop, i)), end = xy(at(loop, (i + 1) % count(loop)));
            int n = (int)clamp(ceil(dist(start, end) / 12), 1, 512);
            V3 prev = {0}, below = {0};
            for (int j = 0; j <= n; j++) {
                V q = add(start, mul(sub(end, start), (double)j / n));
                double z = h->pond ? ground(s, q) : paved_top(h, q);
                V3 up = xyz0(q, z), down = xyz0(q, (h->pond ? h->water : z) - h->thickness);
                if (j)
                    model_quad(s, prev, below, down, up, h->side);
                prev = up;
                below = down;
            }
        }
    }
    drop(rings);
}
static void paved_model(Scene *s, Json *o) {
    Json *ring = site_polygon(o);
    double depth = number(o, "thickness", 4);
    Hardscape h = {.scene = s,
                   .o = o,
                   .grade = number(settings(s->plan), "grade", grade_height(s->plan)),
                   .thickness = depth + fmax(0, number(o, "raise", 1)),
                   .water = INFINITY,
                   .pond = is(o, "kind", "pond")};
    h.surface = surface_finish(s, o, "surface", text(o, "material"), h.pond ? 0x599cb6 : 0xbebbbb);
    h.side = h.pond ? surface_finish(s, o, "bank", "dirt", 0x886c4a) : h.surface;
    if (h.pond) {
        EACH (ring, i) {
            V a = xy(at(ring, i)), b = xy(at(ring, (i + 1) % count(ring)));
            int n = (int)clamp(ceil(dist(a, b) / 12), 1, 512);
            for (int k = 0; k < n; k++)
                h.water = fmin(h.water, ground(s, add(a, mul(sub(b, a), (double)k / n))) - 4);
        }
        h.thickness = fmax(6, fabs(number(o, "raise", -12)));
    }
    draped_slab(&h, ring);
    if (flag(o, "curb") && is(o, "shape", "line")) {
        Json *line = site_path(o, false);
        h.surface = h.side = surface_finish(s, o, "curb", "concrete", 0xa5a5a0);
        h.curb = number(o, "curbHeight", 6);
        h.thickness = h.curb + depth;
        double w = fmin(6, num(o, "width") * .5);
        for (int k = -1; k <= 1; k += 2) {
            Json *edge = site_offset(line, (num(o, "width") - w) * k * .5, false);
            Json *strip = site_offset(edge, w * .5, false), *outer = site_offset(edge, -w * .5, false);
            for (int i = count(outer) - 1; i >= 0; i--)
                push(strip, copy(at(outer, i)));
            drop(outer);
            drop(edge);
            draped_slab(&h, strip);
        }
        drop(line);
    }
}

typedef struct {
    Json *o;
    V *q;
    int n;
    Bounds box;
} Walkway;
struct WalkSite {
    TerrainField *field;
    double grade, below;
    Walkway *paving;
    int n;
};
// Prepare the paving polygons once per movement or route. The terrain
// snapshot and all paths are released together when sampling is finished.
WalkSite *walk_site(Json *p) {
    Json *paving = get(p, "paved"), *t = get(p, "terrain");
    if ((!t || flag(t, "cleared")) && !count(paving))
        return NULL;
    WalkSite *site = resize(NULL, sizeof *site);
    *site = (WalkSite){.field = terrain_field(p), .grade = number(settings(p), "grade", grade_height(p))};
    site->below = site->field ? terrain_bottom(site->field, t) : site->grade;
    int vertices = 0;
    EACH (paving, i) {
        Json *o = at(paving, i);
        if (is(o, "kind", "pond") || vertices >= 524288)
            continue;
        Json *ring = site_polygon(o);
        if (count(ring) >= 3 && count(ring) <= 524288 - vertices) {
            if (site->n % 16 == 0)
                site->paving = resize(site->paving, ((size_t)site->n + 16) * sizeof *site->paving);
            Walkway *w = site->paving + site->n++;
            *w = (Walkway){.o = o, .n = count(ring)};
            vertices += w->n;
            w->q = resize(NULL, (size_t)w->n * sizeof *w->q);
            EACH (ring, j) {
                w->q[j] = xy(at(ring, j));
                include(&w->box, w->q[j]);
            }
        }
        drop(ring);
    }
    return site;
}
void walk_site_free(WalkSite *site) {
    if (site) {
        terrain_free(site->field);
        for (int i = 0; i < site->n; i++)
            free(site->paving[i].q);
        free(site->paving);
        free(site);
    }
}
double walk_site_height(const WalkSite *site, V pos, double limit) {
    if (!site)
        return -INFINITY;
    TerrainField *field = site->field;
    if (field && !in_outline(field->perimeter, pos))
        return site->below <= limit ? site->below : -INFINITY;
    double best = -INFINITY;
    if (field && terrain_inside(field, pos)) {
        double surface = site_height(field, pos, site->grade) - TERRAIN_DROP;
        if (surface <= limit)
            best = surface;
    }
    for (int i = 0; i < site->n; i++) {
        const Walkway *w = site->paving + i;
        if (pos.x < w->box.lo.x || pos.x > w->box.hi.x || pos.y < w->box.lo.y || pos.y > w->box.hi.y ||
            !inside(pos, w->q, w->n))
            continue;
        double z = paving_height(field, w->o, pos, site->grade);
        if (z <= limit && z > best)
            best = z;
    }
    return best;
}
double walk_level_base(Json *p, Json *level, const WalkSite *site, V pos) {
    Faces own = {0};
    const Faces *rooms = &own;
    if (p == plan() && floor_data() == level && app.faces.n)
        rooms = &app.faces;
    else if (count(get(p, "walls")))
        own = detect(p, id(level));
    int room = rooms->room ? room_at(rooms, pos) : -1;
    double z;
    if (room >= 0 && !is(rooms->room[room].tag, "type", "open-below"))
        z = num(level, "elevation") + room_offset(p, level, rooms, pos);
    else
        z = level == site_floor(p) ? walk_site_height(site, pos, INFINITY) : -INFINITY;
    Json *slabs = get(p, "slabs");
    EACH (slabs, i) {
        Json *slab = at(slabs, i);
        double top = num(level, "elevation") + num(slab, "top");
        if (top <= z || flag(slab, "hole") || !is(slab, "levelId", id(level)) ||
            !in_outline(get(slab, "pts"), pos))
            continue;
        Json *cuts = slab_cuts(p, slab);
        bool opening = false;
        EACH (cuts, j)
            if (in_outline(at(cuts, j), pos)) {
                opening = true;
                break;
            }
        drop(cuts);
        if (!opening)
            z = top;
    }
    free_faces(&own);
    return z;
}
double walk_base_at(Json *p, Json *level, V pos) {
    double base = num(level, "elevation");
    double deck = deck_surface(p, level, pos, base);
    if (isfinite(deck))
        return deck;
    bool ground = level == site_floor(p);
    WalkSite *site = ground ? walk_site(p) : NULL;
    double z = walk_level_base(p, level, site, pos);
    walk_site_free(site);
    if (isfinite(z))
        return z;
    return ground ? number(settings(p), "grade", grade_height(p)) : base;
}
void landscape_model(Scene *s) {
    const char *sets[] = {"paved", "terrainWalls", "fences"};
    for (int j = 0; j < COUNT(sets); j++) {
        Json *a = get(s->plan, sets[j]);
        EACH (a, i) {
            Json *o = at(a, i);
            if (!object_visible(s->plan, o, "site", true))
                continue;
            scene_part(s, o, "site");
            if (!j)
                paved_model(s, o);
            else if (j == 1)
                terrain_wall(s, s->ground, o, number(settings(s->plan), "grade", grade_height(s->plan)));
            else
                fence_model(s, o);
        }
    }
}
