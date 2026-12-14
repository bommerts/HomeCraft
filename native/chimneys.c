#include "desktop.h"

static double body_depth(Json *o) {
    double d = num(o, "depth");
    return d - clamp(number(get(o, "props"), "hearthDepth", 18), 0, fmax(0, d - 14));
}
static V face_dir(Json *o) {
    return rotate(v(0, 1), num(o, "rotation"));
}
static bool wall_contact(Json *w, Json *o, bool through) {
    if (!is(o, "catalogId", "fx-fireplace-masonry") || !is(w, "levelId", text(o, "levelId")) ||
        is(w, "kind", "divider") || length(vec(w)) < .1)
        return false;
    V u = unit(vec(w)), forward = face_dir(o), d = sub(xy(o), pt(w, "a"));
    double t = dot(u, d);
    if (t < 0 || t > length(vec(w)) || fabs(cross(u, forward)) < .995)
        return false;
    double side = cross(u, forward), a = cross(u, d) - side * num(o, "depth") * .5,
           b = a + side * body_depth(o), half = num(w, "thickness") * .5;
    if (!through)
        return fabs(fabs(a) - half) <= 1.5;
    return fmin(fmax(a, b), half) - fmax(fmin(a, b), -half) > .5;
}
bool masonry_in_wall(Json *p, Json *o) {
    Json *walls = get(p, "walls");
    EACH (walls, i)
        if (wall_contact(at(walls, i), o, true))
            return true;
    return false;
}
bool masonry_wall(Json *p, Json *o, bool inset) {
    if (inset == masonry_in_wall(p, o))
        return false;
    Json *walls = get(p, "walls");
    EACH (walls, i) {
        Json *w = at(walls, i);
        if (!wall_contact(w, o, !inset))
            continue;
        V u = unit(vec(w)), forward = face_dir(o);
        double side = cross(u, forward) > 0 ? 1 : -1;
        V back = sub(xy(o), mul(forward, num(o, "depth") * .5));
        double shift = side * cross(u, sub(back, pt(w, "a"))),
               target = num(w, "thickness") * (inset ? -.5 : .5);
        V q = add(xy(o), mul(forward, target - shift));
        setxy(o, v(round(q.x * 1000) / 1000, round(q.y * 1000) / 1000));
        return true;
    }
    return false;
}
static double roof_distance(Chimney *c, V q) {
    if (inside(q, c->q, c->n))
        return 0;
    double d = INFINITY;
    for (int j = 0; j < c->n; j++)
        d = fmin(d, dist(q, closest(q, c->q[j], c->q[(j + 1) % c->n])));
    return d;
}
/* A planar roof reaches its maximum within the search radius either on a roof edge or
   at a point displaced from a chimney corner in the direction of the slope. */
static double high_roof(Json *p, Chimney *c) {
    const double radius = 120;
    Json *planes = get(p, "roofPlanes");
    double top = -INFINITY;
    EACH (planes, i) {
        Json *r = at(planes, i), *poly = get(r, "outline");
        if (count(poly) < 3)
            continue;
        V uphill = unit(mul(pt(r, "up"), num(r, "pitch") < 0 ? -1 : 1));
        for (int j = 0; j < c->n; j++) {
            V q = add(c->q[j], mul(uphill, radius));
            if (in_outline(poly, q))
                top = fmax(top, roof_z(r, q));
            if (in_outline(poly, c->q[j]))
                top = fmax(top, roof_z(r, c->q[j]));
        }
        EACH (poly, j) {
            V a = xy(at(poly, j)), b = xy(at(poly, (j + 1) % count(poly)));
            if (roof_z(r, b) > roof_z(r, a)) {
                V tmp = b;
                b = a;
                a = tmp;
            }
            if (roof_z(r, a) <= top)
                continue;
            if (roof_distance(c, a) <= radius) {
                top = roof_z(r, a);
                continue;
            }
            V dir = unit(sub(b, a));
            double best = INFINITY, len = dist(a, b);
            for (int k = 0; k < c->n; k++) {
                V x = c->q[k], y = c->q[(k + 1) % c->n], axis = unit(sub(y, x));
                V diff = sub(x, a);
                double across = cross(dir, diff), t = dot(dir, diff);
                if (fabs(across) <= radius) {
                    double at0 = t - sqrt(fmax(0, radius * radius - across * across));
                    if (at0 >= 0 && at0 <= len)
                        best = fmin(best, at0);
                }
                double den = cross(axis, dir);
                if (fabs(den) < 1e-9)
                    continue;
                for (int side = -1; side <= 1; side += 2) {
                    double s = (side * radius + cross(axis, diff)) / den;
                    if (s < 0 || s > len || s > best)
                        continue;
                    double proj = dot(axis, sub(mul(dir, s), diff));
                    if (proj >= 0 && proj <= dist(x, y))
                        best = s;
                }
            }
            if (isfinite(best))
                top = fmax(top, roof_z(r, add(a, mul(dir, best))));
        }
    }
    return top;
}
bool chimney_info(Json *p, Json *o, Chimney *out) {
    Json *fx = get(definition(app.lib, o), "fx"), *props = get(o, "props");
    bool pipe = is(fx, "chimney", "pipe"), corner = is(o, "catalogId", "fx-fireplace-corner");
    if (!pipe && !is(fx, "chimney", "masonry"))
        return false;
    if (is(props, pipe ? "pipe" : "chimney", "none"))
        return false;
    Json *l = find_id(get(p, "levels"), text(o, "levelId"));
    if (!l)
        return false;
    double elev = num(l, "elevation"), z = elev + num(o, "elevation");
    Cabinet c = cabinet(p, o);
    Chimney r = {
        .owner = o, .pipe = pipe, .base = z + c.height, .ceiling = elev + num(l, "height"), .roof = -INFINITY};
    if (pipe) {
        r.center = cabinet_xy(c, 0, -c.depth * .5 + clamp(c.depth - 24, 0, 4) + 6);
        r.radius = 3;
        r.n = 16;
        for (int i = 0; i < r.n; i++)
            r.q[i] = add(r.center, rotate(v(4.5, 0), 2 * PI * i / r.n));
        if (!is(props, "pipe", "roof")) {
            if (r.ceiling <= r.base + 1)
                return false;
            r.short_pipe = true;
            r.top = r.ceiling;
            *out = r;
            return true;
        }
    } else {
        r.exterior = !corner && is(props, "chimney", "exterior");
        double w = clamp(number(props, "chimneyWidth", corner ? 24 : 30), 12, corner ? c.width * .6 : c.width);
        double d = clamp(number(props, "chimneyDepth", corner ? 24 : 20), 12,
                         corner       ? c.depth * .6
                         : r.exterior ? 48
                                      : body_depth(o));
        if (r.exterior)
            r.base = fmin(grade_height(p), z);
        double x = corner ? -c.width * .5 : -w * .5, y = -c.depth * .5 - (r.exterior ? d : 0);
        r.n = 4;
        r.q[0] = cabinet_xy(c, x, y);
        r.q[1] = cabinet_xy(c, x + w, y);
        r.q[2] = cabinet_xy(c, x + w, y + d);
        r.q[3] = cabinet_xy(c, x, y + d);
        r.center = mul(add(r.q[0], r.q[2]), .5);
    }
    double highest = -INFINITY;
    Json *walls = get(p, "walls");
    EACH (walls, i) {
        Json *wall = at(walls, i), *floor0 = find_id(get(p, "levels"), text(wall, "levelId"));
        if (floor0 && num(floor0, "elevation") >= elev - 1)
            highest = fmax(highest, num(floor0, "elevation") + num(wall, "height"));
    }
    r.roof = high_roof(p, &r);
    r.top = fmax(r.base + 12, isfinite(r.roof) ? r.roof + 24 : (isfinite(highest) ? highest : r.ceiling) + 36);
    *out = r;
    return true;
}
void chimney_list(Scene *s) {
    s->stacks = NULL;
    s->nstacks = 0;
    if (s->framing)
        return;
    Json *a = get(s->plan, "objects");
    EACH (a, i) {
        Json *o = at(a, i);
        Chimney c;
        if (!get(get(definition(s->lib, o), "fx"), "chimney") ||
            !object_visible(s->plan, o, "fireplaces", true) || !chimney_info(s->plan, o, &c))
            continue;
        if (s->nstacks % 8 == 0)
            s->stacks = resize(s->stacks, sizeof(Chimney) * ((size_t)s->nstacks + 8));
        s->stacks[s->nstacks++] = c;
        if (s->nstacks == 1024)
            break;
    }
}
static void add_cut(Json **cuts, Chimney *c) {
    if (!*cuts)
        *cuts = node(ARRAY);
    Json *q = push(*cuts, node(ARRAY));
    for (int i = 0; i < c->n; i++)
        push(q, point(c->q[i]));
}
void stack_holes(Scene *s, Json **floor0, Json **ceiling) {
    double base = num(s->level, "elevation"), cap = base + num(s->level, "height");
    for (int i = 0; i < s->nstacks; i++) {
        Chimney *c = s->stacks + i;
        if (c->base < base - .5 && c->top > base + .5 && !is(c->owner, "levelId", id(s->level)))
            add_cut(floor0, c);
        if (c->base <= cap + .5 && c->top > cap + .5)
            add_cut(ceiling, c);
    }
}
Json *stack_roof_cuts(Scene *s, Json *roof, Json *cuts) {
    Json *result = copy(cuts);
    for (int i = 0; i < s->nstacks; i++) {
        Chimney *c = s->stacks + i;
        if (c->short_pipe)
            continue;
        double z = roof_z(roof, c->center);
        if (z >= c->base - .5 && z < c->top + num(roof, "thickness"))
            add_cut(&result, c);
    }
    return result;
}
static void wall_void(Json **list, double left, double right, double z, double top, double len) {
    double a = fmax(0, left), b = fmin(len, right);
    if (b - a < .5 || top - z < .1)
        return;
    if (!*list)
        *list = node(ARRAY);
    Json *cut = push(*list, node(OBJECT));
    setnum(cut, "offset", (a + b) * .5);
    setnum(cut, "width", b - a);
    setnum(cut, "sill", z);
    setnum(cut, "height", top - z);
    setbool(cut, "masonryCut", true);
}
Json *masonry_cuts(Scene *s, Json *wall) {
    if (s->framing)
        return NULL;
    Json *objects = get(s->plan, "objects"), *list = NULL;
    double len = length(vec(wall)), base = num(s->level, "elevation"), half = num(wall, "thickness") * .5;
    V start = pt(wall, "a"), u = unit(vec(wall));
    EACH (objects, i) {
        Json *o = at(objects, i);
        if (!wall_contact(wall, o, true) || !object_visible(s->plan, o, "fireplaces", true))
            continue;
        double x = dot(sub(xy(o), start), u), r = num(o, "width") * .5, z = num(o, "elevation");
        wall_void(&list, x - r, x + r, z, z + num(o, "height"), len);
    }
    for (int i = 0; i < s->nstacks; i++) {
        Chimney c = s->stacks[i];
        if (c.pipe)
            continue;
        double z = fmax(0, c.base - base), top = fmin(num(wall, "height"), c.top - base);
        if (top - z < 1)
            continue;
        Bounds box = {0};
        for (int j = 0; j < c.n; j++) {
            V p = sub(c.q[j], start);
            include(&box, v(dot(u, p), cross(u, p)));
        }
        if (fmin(box.hi.y, half) - fmax(box.lo.y, -half) > .5)
            wall_void(&list, box.lo.x, box.hi.x, z, top, len);
    }
    return list;
}

static uint32_t part(Scene *s, Json *o, const char *slot, uint32_t color0) {
    return surface_finish(s, o, slot, text(get(definition(s->lib, o), "slots"), slot), color0);
}
static V3 raise_point(V p, double z) {
    return (V3){p.x, z, p.y};
}
static void pipe_segment(Scene *s, V p, double low, double high, double radius, uint32_t color0) {
    if (high - low < .001)
        return;
    cylinder_model(s, raise_point(p, low), raise_point(p, high), radius, radius, 24, color0);
}
void chimney_model(Scene *s) {
    for (int i = 0; i < s->nstacks; i++) {
        Chimney c = s->stacks[i];
        Json *o = c.owner;
        double bottom = c.base, top = c.top;
        if (s->only_level) {
            double z = num(s->level, "elevation");
            if (!is(o, "levelId", id(s->level)))
                bottom = fmax(bottom, z);
            Json *levels = get(s->plan, "levels");
            EACH (levels, j) {
                double next = num(at(levels, j), "elevation");
                if (next > z + .5)
                    top = fmin(top, next);
            }
        } else if (!is(o, "levelId", id(s->level)))
            continue;
        if (top <= bottom + .01)
            continue;
        if (c.pipe) {
            uint32_t pipe = part(s, o, "pipe", 0x22262a), outer = part(s, o, "chimney", 0xb2b5b9);
            pipe_segment(s, c.center, bottom, fmin(top, c.ceiling), c.radius, pipe);
            pipe_segment(s, c.center, fmax(bottom, c.ceiling - 1), fmin(top, c.ceiling + 1), c.radius + 2,
                         pipe);
            pipe_segment(s, c.center, fmax(bottom, c.ceiling), top, c.radius + 1, outer);
            if (!c.short_pipe && top == c.top) {
                pipe_segment(s, c.center, top - 2, top, c.radius + 2, outer);
                cylinder_model(s, raise_point(c.center, top), raise_point(c.center, top + 2), c.radius + 3, .5,
                               24, outer);
            }
        } else {
            uint32_t stone = part(s, o, "masonry", 0x9c6550);
            model_block(s, c.q, bottom, top, stone);
            if (top == c.top) {
                V q[4];
                if (offset_ring(c.q, 4, -1.5, q))
                    model_block(s, q, top - 3, top, part(s, o, "crown", 0xbdbaaf));
                double radius = fmin(5, .36 * fmin(dist(c.q[0], c.q[1]), dist(c.q[1], c.q[2])));
                pipe_segment(s, c.center, top, top + 5, radius, part(s, o, "flue", 0xb4714c));
                pipe_segment(s, c.center, top + 5, top + 5.05, radius * .8, 0x2f2b26);
            }
        }
    }
}
static void brick(Scene *s, Cabinet c, double left, double right, double back, double front, double lo,
                  double hi, uint32_t rgb) {
    if (left >= right || back >= front || hi <= lo)
        return;
    V q[] = {cabinet_xy(c, left, back), cabinet_xy(c, right, back), cabinet_xy(c, right, front),
             cabinet_xy(c, left, front)};
    model_block(s, q, lo, hi, rgb);
}
static void firebox(Scene *s, Cabinet c, double half, double face, double sill, double head, double recess) {
    Json *o = c.owner;
    uint32_t firebrick = part(s, o, "firebox", 0x554037), metal = part(s, o, "grate", 0x34312e),
             wood = part(s, o, "logs", 0x79553b);
    brick(s, c, -half, half, face - recess - .5, face - recess, sill, head, firebrick);
    brick(s, c, -half, half, face - recess, face, sill, sill + .5, metal);
    brick(s, c, -half, -half + .5, face - recess, face, sill, head, firebrick);
    brick(s, c, half - .5, half, face - recess, face, sill, head, firebrick);
    for (int i = 0; i < 7; i++) {
        double x = (i - 3) * half * .24;
        brick(s, c, x - .22, x + .22, face - recess * .84, face - 1, sill + 1, sill + 2, metal);
    }
    for (int j = 0; j < 3; j++) {
        V a = cabinet_xy(c, -half * .84, face - recess * (.26 + j * .21)),
          b = cabinet_xy(c, half * .84, face - recess * (.32 + j * .18));
        cylinder_model(s, raise_point(a, sill + 3 + j * .4), raise_point(b, sill + 3 + (j == 1 ? 1.6 : 0)), 1.4,
                       1.55, 12, wood);
    }
    if (option(c.props, "fire", true)) {
        uint32_t flame = part(s, o, "flame", 0xff9d1c), core = part(s, o, "flameCore", 0xffdb7b);
        brick(s, c, -half * .83, half * .83, face - recess * .78, face - 1.5, sill + 1, sill + 1.25,
              part(s, o, "embers", 0xcd3f0d));
        for (int i = 0; i < 9; i++) {
            double x = (i - 4) * half * .17, y = face - recess * (.45 + .11 * sin(i * 7.));
            double h = (head - sill - 3) * (.53 + .14 * cos(i * 2.3) - .05 * fabs(i - 4.));
            for (int j = 0; j < 3; j++) {
                double angle = (j == 2 ? 0 : (j == 1 ? 1 : -1) * PI / 5) + .12 * cos(i * 3.7);
                double width = fmin(half * .32, recess * .46) * (j == 2 ? .6 : 1);
                V axis = mul(add(mul(c.u, cos(angle)), mul(c.d, sin(angle))), width);
                V center = cabinet_xy(c, x, y + (j == 2 ? .4 : 0));
                V a = sub(center, axis), b = add(center, axis);
                double low = sill + 3 + (j == 2 ? .2 : 0), high = low + h * (j == 2 ? .6 : 1);
                model_quad(s, raise_point(a, low), raise_point(b, low), raise_point(b, high),
                           raise_point(a, high), j == 2 ? core : flame);
            }
        }
    }
}
bool hearth_mesh(Scene *s, Json *o, double base) {
    bool masonry = is(o, "catalogId", "fx-fireplace-masonry"),
         prefab = is(o, "catalogId", "fx-fireplace-zero-clearance");
    if (!masonry && !prefab)
        return false;
    Cabinet c = cabinet(s->plan, o);
    Json *p = c.props;
    double w = c.width * .5, d = c.depth * .5, top = base + c.height;
    if (w < 8 || d < 5 || c.height < 20)
        return false;
    double face = masonry ? body_depth(o) - d : d - fmin(12, d * .6);
    double sill = base + clamp(number(p, "hearthHeight", prefab ? 14 : 1), 0, c.height - 18);
    double half = clamp(number(p, "fireboxWidth", 36) * .5, 5, w - 3),
           h = clamp(number(p, "fireboxHeight", 29), 12, top - sill - 2);
    double recess = clamp(d + face - 4, 2, 20), head = sill + h;
    uint32_t wall = part(s, o, masonry ? "masonry" : "chase", 0xa88069);
    brick(s, c, -w, w, -d, face - recess - .5, base, top, wall);
    brick(s, c, -w, -half, face - recess - .5, face, base, top, wall);
    brick(s, c, half, w, face - recess - .5, face, base, top, wall);
    brick(s, c, -half, half, face - recess - .5, face, head, top, wall);
    brick(s, c, -half, half, face - recess - .5, face, base, sill, wall);
    if (d > face)
        brick(s, c, -w, w, face, d, base, fmax(base + 1, sill), part(s, o, "hearth", 0x7d7165));
    firebox(s, c, half, face, sill, head, recess);
    if (prefab || flag(p, "surround")) {
        uint32_t trim = part(s, o, "surround", 0xcecbc2);
        double extent = fmin(w, half + 7);
        brick(s, c, -extent, -half, face, face + 1, sill, head, trim);
        brick(s, c, half, extent, face, face + 1, sill, head, trim);
        brick(s, c, -extent, extent, face, face + 1, head, fmin(top, head + 7), trim);
    }
    if (option(p, "mantel", true)) {
        double z = clamp(base + number(p, "mantelHeight", 54), head + 1, top);
        uint32_t mantel = part(s, o, "mantel", 0x685035);
        brick(s, c, -w, w, face, face + 7, z - 2, z, mantel);
        brick(s, c, -w + .75, w - .75, face, face + 4, z - 4, z - 2, mantel);
    }
    return true;
}
