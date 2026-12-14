#include "house.h"

const char *const stair_types[] = {"straight", "l", "u", "winder", "spiral", "curved", "ramp", "landing"};
typedef struct {
    StairLayout layout;
    V origin;
    double turn, rotation, width, tread, step;
    int index, flight, step_index, count, runs;
    Json *stair;
    bool spiral;
    TreadVisitor visitor;
    void *context;
} Flight;

/* Work in inches across and up the flight. Every view consumes the same
   transformed tread polygons, including the wedges through a turn. */
static V to_plan(Flight *f, V q) {
    return add(f->origin, rotate(v(f->turn * q.x, -q.y), f->rotation));
}
static void emit(Flight *f, V *q, int n, V a, V b, V c, V d, bool landing, bool ramp) {
    StairLayout *layout = &f->layout;
    double area = 0;
    for (int i = 0; i < n; i++)
        area += cross(q[i], q[(i + 1) % n]);
    for (int i = 0; i < n; i++) {
        include(&layout->local, v(f->turn * q[i].x, -q[i].y));
        q[i] = to_plan(f, q[i]);
        include(&layout->box, q[i]);
    }
    if (landing)
        layout->landing_area += fabs(area) / 2;
    else if (ramp)
        layout->ramp_area += fabs(area) / 2;
    else
        layout->treads++;
    f->index++;
    Tread slab0 = {q,    n,       layout->base + f->step * f->index, f->step,
                   ramp, landing, {to_plan(f, a), to_plan(f, b)},    {to_plan(f, c), to_plan(f, d)}};
    if (f->turn < 0) {
        V p = slab0.front[0];
        slab0.front[0] = slab0.front[1];
        slab0.front[1] = p;
        p = slab0.back[0];
        slab0.back[0] = slab0.back[1];
        slab0.back[1] = p;
    }

    int index = f->index - 1;
    slab0.index = index;
    slab0.flight = f->flight;
    slab0.last = !landing && f->index == layout->risers - 1;
    if (!index) {
        layout->bottom[0] = slab0.front[0];
        layout->bottom[1] = slab0.front[1];
    }
    if (!f->spiral || !landing) {
        layout->top[0] = slab0.back[0];
        layout->top[1] = slab0.back[1];
    }
    V begin = mul(add(slab0.front[0], slab0.front[1]), .5), end = mul(add(slab0.back[0], slab0.back[1]), .5);
    double len = dist(begin, end);
    slab0.start = layout->path;
    if (f->flight) {
        slab0.first_step = f->step_index == 0;
        slab0.last_step = f->step_index + 1 == f->count;
    }
    if (!layout->has_break && layout->risers > 1 && option(f->stair, "breakline", true)) {
        bool fixed = get(f->stair, "breakAt") != NULL;
        double x = num(f->stair, "breakAt") - layout->path;
        bool cut = fixed ? x >= -.0001 && x <= len + .0001
                         : (index == ceil(48 / f->step - 1e-9) - 1 && index < layout->risers - 2);
        if (cut) {
            layout->has_break = true;
            layout->break_index = index;
            layout->break_flight = f->flight;
            if (f->flight) {
                double start0 = f->step_index * f->tread, total = f->count * f->tread;
                double sl = (f->width + 4) * .5 / sqrt(3.);
                if (total < 2 * sl + 1)
                    sl = 0;
                double s = clamp(start0 + (fixed ? x : f->tread * .5), sl, total - sl) - start0;
                V travel0 = unit(sub(end, begin)), across = unit(sub(slab0.front[1], slab0.front[0]));
                layout->break_a = add(sub(slab0.front[0], mul(across, 2)), mul(travel0, s - sl));
                layout->break_b = add(add(slab0.front[1], mul(across, 2)), mul(travel0, s + sl));
                layout->break_at = layout->path + s;
            } else {
                layout->break_a = slab0.front[0];
                layout->break_b = slab0.front[1];
                layout->break_at = layout->path;
            }
        }
    }
    layout->path += len;
    slab0.end = layout->path;

    if (f->index == 1 || f->index == layout->risers / 2)
        layout->label = mul(add(add(slab0.front[0], slab0.front[1]), add(slab0.back[0], slab0.back[1])), .25);
    if (f->visitor)
        f->visitor(f->context, &slab0);
}
static void section(Flight *f, V start, V across, V up, bool landing, bool ramp) {
    V q[] = {start, add(start, across), add(add(start, across), up), add(start, up)};
    emit(f, q, 4, q[0], q[1], q[3], q[2], landing, ramp);
}
static void run(Flight *f, V a, V axis, int count0) {
    V across = mul(perp(axis), -f->width), up = mul(axis, f->tread);
    f->flight = ++f->runs;
    if (f->flight <= COUNT(f->layout.flights))
        f->layout.flights[f->flight - 1] = count0;
    f->count = count0;
    for (int i = 0; i < count0; i++) {
        f->step_index = i;
        section(f, add(a, mul(up, i)), across, up, false, false);
    }
    f->flight = 0;
}
static int best_risers(double rise, double target, double maximum) {
    int n = (int)clamp(ceil(rise / maximum - 1e-9), 1, 512);
    while (n < 512 && fabs(rise / (n + 1) - target) < fabs(rise / n - target) - 1e-9)
        n++;
    return n;
}

static int stair_count(Json *cfg, Json *o, double rise) {
    bool spiral = is(o, "type", "spiral");
    int automatic = best_risers(rise, spiral ? 8.25 : clamp(number(cfg, "targetRiser", 6.75), 1, 30),
                                spiral ? 9.5 : clamp(number(cfg, "maxRiser", 7.75), 1, 30));
    return (int)clamp(round(number(o, "risers", automatic)), 1, 512);
}
static double landing_rise(Json *cfg, Json *o, double height) {
    int n = stair_count(cfg, NULL, height);
    return number(o, "rise", ceil(n * .5) * height / n);
}
static double entry_distance(Json *l, V origin, V forward) {
    double angle = -num(l, "rotation");
    V pos = rotate(sub(origin, xy(l)), angle), d = rotate(forward, angle);
    double w = num(l, "width") * .5, h = number(l, "length", 2 * w) * .5;
    double first = -INFINITY, last = INFINITY;
    for (int i = 0; i < 2; i++) {
        double x = i ? pos.y : pos.x, u = i ? d.y : d.x, span = i ? h : w;
        if (fabs(u) < 1e-9) {
            if (fabs(x) > span)
                return INFINITY;
            continue;
        }
        double a = (-span - x) / u, b = (span - x) / u;
        first = fmax(first, fmin(a, b));
        last = fmin(last, fmax(a, b));
    }
    return last >= first && last >= 0 ? first : INFINITY;
}
double down_drop(Json *p, Json *l) {
    Json *levels = get(p, "levels");
    double z = num(l, "elevation");
    for (int i = 1; i < count(levels); i++)
        if (at(levels, i) == l) {
            Json *below = at(levels, i - 1);
            double h = z - num(below, "elevation");
            if ((is(below, "kind", "floor") || num(below, "height") >= 72) && h >= 6)
                return h;
        }
    double drop0 = z - number(settings(p), "grade", grade_height(p));
    return drop0 >= 6 ? drop0 : 30;
}
static StairLayout resolve_heights(Json *p, Json *o) {
    Json *levels = get(p, "levels"), *all = get(p, "stairs"), *cfg = get(settings(p), "stairs");
    Json *l = find_id(levels, text(o, "levelId")), *above = NULL;
    EACH (levels, i)
        if (l == at(levels, i))
            above = at(levels, i + 1);
    double floor0 = num(l, "elevation"),
           height = above ? num(above, "elevation") - floor0
                          : number(l, "height", 96) + number(settings(p), "floorThickness", 12);
    height = clamp(height, 1, 100000);
    double len = clamp(number(o, "length", 360), 1, 100000);
    bool ramp = is(o, "type", "ramp"), spiral = is(o, "type", "spiral");
    StairLayout result = {.base = floor0, .floor = floor0, .floor_height = height, .upper = above};
    if (is(o, "type", "landing")) {
        result.rise = landing_rise(cfg, o, height);
        return result;
    }
    if (get(o, "bottom")) {
        result.base = num(o, "bottom");
        result.rise = fmax(1, number(o, "rise", height));
    } else if (flag(o, "down")) {
        result.rise = fmax(1, number(o, "rise", ramp ? fmin(30, len / 12) : down_drop(p, l)));
        result.base = floor0 - result.rise;
        result.down = true;
        return result;
    } else {
        V start = xy(o), direction = rotate(v(0, -1), num(o, "rotation"));
        if (spiral || is(o, "type", "curved")) {
            double w = num(o, "width"), r = number(o, "innerRadius", spiral ? 2.25 : 48) +
                                            (spiral ? w / 2 : clamp(number(o, "walkline", 12), 1, w));
            start = add(start, mul(perp(direction), is(o, "turn", "left") ? r : -r));
        }
        double base = 0;
        EACH (all, i) {
            Json *other = at(all, i);
            if (other == o || !is(other, "type", "landing") || !is(other, "levelId", id(l)))
                continue;
            V c = rotate(sub(start, xy(other)), -num(other, "rotation"));
            if (fabs(c.x) > num(other, "width") / 2 + 2 ||
                fabs(c.y) > number(other, "length", num(other, "width")) / 2 + 2)
                continue;
            double h = landing_rise(cfg, other, height);
            if (h > base) {
                base = h;
                result.bottom_landing = other;
            }
        }
        result.base = floor0 + base;
        result.rise = number(o, "rise", ramp ? fmin(30, len / 12) : height - base);
        if (!get(o, "rise") && (ramp || is(o, "type", "straight"))) {
            int n = stair_count(cfg, o, fmax(1, height - base));
            double run0 = ramp ? len : fmax(n - 1, 1) * number(o, "tread", 10.5);
            EACH (all, j) {
                Json *other = at(all, j);
                if (other == result.bottom_landing || !is(other, "type", "landing") ||
                    !is(other, "levelId", id(l)))
                    continue;
                double d = entry_distance(other, start, direction);
                if (d < 6 || d > run0 + 24 || (result.run_lock > 0 && d >= result.run_lock))
                    continue;
                double h = landing_rise(cfg, other, height);
                if (h <= base + 3)
                    continue;
                result.rise = h - base;
                result.run_lock = d;
                result.top_landing = other;
            }
        }
        result.rise = fmax(1, result.rise);
    }
    result.reaches_above = above && fabs(result.base + result.rise - num(above, "elevation")) < 1;
    return result;
}
static double locked_tread(double run0, int n, double nominal) {
    double t = n > 0 ? run0 / n : 0;
    return t >= 6 && t <= 20 ? t : nominal;
}
void fit_stair_run(Json *p, Json *o, double run0, bool minimum) {
    Json *cfg = get(settings(p), "stairs");
    if (is(o, "treadLock", "depth")) {
        setnum(o, "risers", clamp(round(run0 / fmax(1, num(o, "tread"))) + 1, 2, 80));
        return;
    }
    StairLayout h = resolve_heights(p, o);
    int n = stair_count(cfg, o, h.rise);
    double t = round(locked_tread(run0, n - 1, number(o, "tread", 10.5)) * 16) / 16;
    if (minimum && !*text(o, "treadLock"))
        t = fmax(t, number(cfg, "minTread", 10));
    setnum(o, "tread", t);
}
Json *stair_seed(Json *p, Json *level, int kind) {
    if (kind < 0 || kind >= COUNT(stair_types))
        return NULL;
    Json *o = node(OBJECT), *cfg = get(settings(p), "stairs");
    setstr(o, "levelId", id(level));
    setstr(o, "type", stair_types[kind]);
    bool platform = kind == 7, spiral = kind == 4, ramp = kind == 6;
    setnum(o, "width", spiral ? 27.75 : ramp ? 42 : platform ? 39 : number(cfg, "width", 36));
    setnum(o, "tread", kind >= 6 ? 0 : number(cfg, "tread", 10.5));
    setnum(o, "nosing", kind >= 6 || spiral ? 0 : number(cfg, "nosing", 1));
    setbool(o, "railLeft", !platform);
    setbool(o, "railRight", !platform);
    setnum(o, "railHeight", number(cfg, "railHeight", 36));
    setstr(o, "railStyle", *text(cfg, "railStyle") ? text(cfg, "railStyle") : "balusters");
    setstr(o, "stringers", *text(cfg, "stringers") ? text(cfg, "stringers") : "closed");
    if (kind >= 1 && kind <= 5)
        setstr(o, "turn", "right");
    if (kind == 2)
        setnum(o, "gap", 4);
    if (spiral) {
        setnum(o, "innerRadius", 2.25);
        setnum(o, "treadAngle", 30);
        setbool(o, "openRisers", true);
    }
    if (kind == 5)
        setnum(o, "innerRadius", 48);
    if (ramp || platform)
        setnum(o, "length", ramp ? 360 : num(o, "width"));
    return o;
}
Json *new_stair(Json *p, Json *level, int kind, V a, V b, bool down) {
    Json *draft = stair_seed(p, level, kind);
    if (!draft)
        return NULL;
    Json *o = create(p, "stairs", id(level));
    merge_fields(o, draft);
    drop(draft);
    bool ramp = kind == 6, platform = kind == 7;
    double angle = atan2(b.y - a.y, b.x - a.x) + PI / 2;
    if (down && !platform) {
        V temp = a;
        a = b;
        b = temp;
        angle += PI;
        setbool(o, "down", true);
    }
    setxy(o, platform ? mul(add(a, b), .5) : a);
    setnum(o, "rotation", remainder(angle, 2 * PI));
    if (ramp || platform)
        setnum(o, "length", clamp(dist(a, b), 12, 1200));
    if (kind == 0)
        fit_stair_run(p, o, dist(a, b), true);
    if (down && kind == 0) {
        StairLayout layout = stair_layout(p, o, NULL, NULL);
        setxy(o, sub(b, mul(rotate(v(0, -1), angle), layout.tread * layout.treads)));
    }
    return o;
}

double spiral_well_half(Json *o) {
    return clamp(number(o, "innerRadius", 2.25), .5, 10000) + clamp(number(o, "width", 36), 1, 10000) + 1;
}
StairLayout stair_layout(Json *p, Json *o, TreadVisitor visitor, void *context) {
    Json *defaults = get(settings(p), "stairs");
    StairLayout h = resolve_heights(p, o);
    bool ramp = is(o, "type", "ramp"), landing = is(o, "type", "landing"), u = is(o, "type", "u"),
         angle = is(o, "type", "l"), winder = is(o, "type", "winder"),
         split_landing = u && flag(o, "splitLanding"), spiral = is(o, "type", "spiral"),
         curved = is(o, "type", "curved");
    double w = clamp(number(o, "width", 36), 1, 10000), half = w * .5,
           t = clamp(number(o, "tread", 10.5), .1, 1000);
    double rise = clamp(h.rise, 1, 1e5), len = clamp(number(o, "length", landing ? w : 360), 1, 1e5);
    int minimum = winder ? 5 : split_landing ? 4 : angle || u ? 3 : 2;
    int n = landing || ramp ? 1 : (int)clamp(stair_count(defaults, o, rise), minimum, 512);
    if (h.run_lock > 0) {
        if (ramp)
            len = h.run_lock;
        else
            t = locked_tread(h.run_lock, n - 1, t);
    }
    h.tread = ramp || landing ? len : t;
    h.riser = landing || ramp ? 0 : rise / n;
    if (!landing && !ramp && !spiral) {
        h.high_riser = h.riser > number(defaults, "maxRiser", 7.75) + 1e-6;
        h.short_tread = t < number(defaults, "minTread", 10) - 1e-6;
    }
    Flight f = {.layout = h,
                .stair = o,
                .spiral = spiral,
                .origin = xy(o),
                .turn = is(o, "turn", "left") ? -1 : 1,
                .rotation = num(o, "rotation"),
                .width = w,
                .tread = t,
                .step = rise / n,
                .visitor = visitor,
                .context = context};
    f.layout.rise = rise;
    f.layout.risers = ramp || landing ? 0 : n;
    if (ramp || landing) {
        section(&f, v(-half, landing ? -len / 2 : 0), v(w, 0), v(0, len), landing, ramp);
    } else if (spiral || curved) {
        double inner = clamp(number(o, "innerRadius", spiral ? 2.25 : 48), .5, 1e4), outer = inner + w;
        double radius = inner + clamp(number(o, "walkline", 12), 1, w);
        double da = clamp(spiral ? number(o, "treadAngle", 30) * PI / 180 : t / radius, .001, PI / 2);
        int segments = (int)ceil(da * 30 / PI);
        if (segments < 2)
            segments = 2;
        if (segments > 15)
            segments = 15;
        for (int i = 0; i < n - 1; i++) {
            V q[32];
            for (int j = 0; j <= segments; j++) {
                double phi = (i + (double)j / segments) * da;
                V p0 = v(-cos(phi), sin(phi));
                q[j] = mul(p0, inner);
                q[segments * 2 + 1 - j] = mul(p0, outer);
            }
            emit(&f, q, 2 * segments + 2, q[segments * 2 + 1], q[0], q[segments + 1], q[segments], false,
                 false);
        }
        if (spiral) {
            double r = spiral_well_half(o), phi = (n - 1) * da;
            V radial = v(-cos(phi), sin(phi)), axis = mul(perp(radial), -1);
            V q[8] = {v(-r, -r), v(r, -r), v(r, r), v(-r, r)}, temp[8];
            int count0 = clip_polygon(q, 4, radial, 0, temp, 8);
            count0 = clip_polygon(temp, count0, axis, 0, q, 8);
            emit(&f, q, count0, mul(radial, outer), mul(radial, inner), mul(axis, r), v(0, 0), true, false);
        }
    } else if (angle || u || winder) {
        int extra = winder ? 2 : split_landing ? 1 : 0;
        int split = (int)clamp(round(number(o, "split", ceil((n - extra) / 2.))), 1, n - 1 - extra);
        double y = (split - 1) * t, gap = clamp(number(o, "gap", 4), 0, 1e4);
        run(&f, v(-half, 0), v(0, 1), split - 1);
        if (winder) {
            double k = w / sqrt(3.);
            V p0 = v(half, y),
              corner[] = {v(-half, y), v(-half, y + k), v(-half, y + w), v(half - k, y + w), v(half, y + w)};
            V first[] = {p0, corner[0], corner[1]}, second[] = {p0, corner[1], corner[2], corner[3]},
              third[] = {p0, corner[3], corner[4]};
            emit(&f, first, 3, corner[0], p0, corner[1], p0, false, false);
            emit(&f, second, 4, corner[1], p0, corner[3], p0, false, false);
            emit(&f, third, 3, corner[3], p0, corner[4], p0, false, false);
        } else {
            double across = u ? (split_landing ? w + gap / 2 : 2 * w + gap) : w;
            section(&f, v(-half, y), v(across, 0), v(0, w), true, false);
            if (split_landing)
                section(&f, v(-half + across, y), v(across, 0), v(0, w), true, false);
        }
        if (u)
            run(&f, v(half + w + gap, y), v(0, -1), n - split - extra - 1);
        else
            run(&f, v(half, y + w), v(1, 0), n - split - extra - 1);
    } else
        run(&f, v(-half, 0), v(0, 1), n - 1);
    return f.layout;
}

typedef struct {
    Json *o, *rings, *last;
    double threshold, lo[2], hi[2];
    int vertices;
} StairCuts;
static Json *poly_vertices(const V *q, int n) {
    Json *r = node(ARRAY);
    for (int i = 0; i < n; i++)
        push(r, point(q[i]));
    return r;
}
static void open_tread(void *ctx, const Tread *step) {
    StairCuts *cuts = ctx;
    int n = step->count;
    if (n < 3 || n > 32 || cuts->vertices + n > 4096)
        return;
    const V *q = step->points;
    V trimmed[4];
    if ((step->flight || step->ramp) && n == 4) {
        double rise = fmax(step->step, 1e-9), base = step->top - (step->ramp ? rise : 0);
        double fraction = (cuts->threshold - base) / rise;
        if (fraction >= 1 - 1e-8)
            return;
        if (fraction > 0) {
            trimmed[0] = add(q[0], mul(sub(q[3], q[0]), fraction));
            trimmed[1] = add(q[1], mul(sub(q[2], q[1]), fraction));
            trimmed[2] = q[2];
            trimmed[3] = q[3];
            q = trimmed;
        }
        if (step->flight > 0 && step->flight <= 2) {
            V u = rotate(v(0, -1), num(cuts->o, "rotation"));
            double a = dot(sub(q[0], xy(cuts->o)), u), b = dot(sub(q[3], xy(cuts->o)), u);
            int j = step->flight - 1;
            cuts->lo[j] = fmin(cuts->lo[j], fmin(a, b));
            cuts->hi[j] = fmax(cuts->hi[j], fmax(a, b));
        }
    } else if (step->top <= cuts->threshold)
        return;
    if (step->flight && n == 4 && count(cuts->last) == 4 && dist(q[0], xy(at(cuts->last, 3))) < 1e-5 &&
        dist(q[1], xy(at(cuts->last, 2))) < 1e-5) {
        setxy(at(cuts->last, 2), q[2]);
        setxy(at(cuts->last, 3), q[3]);
        return;
    }
    Json *r = push(cuts->rings, poly_vertices(q, n));
    cuts->last = step->flight ? r : NULL;
    cuts->vertices += n;
}
static Json *weld_outlines(Json *rings) {
    if (count(rings) <= 1)
        return rings;
    Json *union0 = shape_boolean(rings, NULL, SHAPE_UNION);
    if (!union0)
        return rings;
    EACH (union0, i)
        if (polygon_signed_area(at(union0, i)) < 0) {
            drop(union0);
            return rings;
        }
    drop(rings);
    return union0;
}
Json *stair_well(Json *p, Json *o, Json *upper) {
    double clearance = clamp(number(get(settings(p), "stairs"), "headroom", 80), 1, 600);
    StairCuts cuts = {.o = o,
                      .rings = node(ARRAY),
                      .threshold = num(upper, "elevation") - num(upper, "floorThickness") - clearance,
                      .lo = {INFINITY, INFINITY},
                      .hi = {-INFINITY, -INFINITY}};
    if (is(o, "type", "spiral")) {
        StairLayout l = stair_layout(p, o, NULL, NULL);
        if (l.base + l.rise > cuts.threshold) {
            double side = 2 * spiral_well_half(o);
            V q[4];
            footprint(xy(o), num(o, "rotation"), side, side, q);
            push(cuts.rings, poly_vertices(q, 4));
        }
        return cuts.rings;
    }
    stair_layout(p, o, open_tread, &cuts);
    if (is(o, "type", "u")) {
        double lo = fmax(cuts.lo[0], cuts.lo[1]), hi = fmin(cuts.hi[0], cuts.hi[1]), gap = number(o, "gap", 4);
        if (hi > lo && gap > 0) {
            V q[4],
                center = v((num(o, "width") + gap) * .5 * (is(o, "turn", "left") ? -1 : 1), -(lo + hi) * .5);
            footprint(add(xy(o), rotate(center, num(o, "rotation"))), num(o, "rotation"), gap, hi - lo, q);
            push(cuts.rings, poly_vertices(q, 4));
        }
    }
    return weld_outlines(cuts.rings);
}
bool through_floor(Json *p, Json *o, int index) {
    Json *levels = get(p, "levels"), *upper = at(levels, index), *lower = at(levels, index - 1);
    bool down = flag(o, "down") && !get(o, "bottom") && !is(o, "type", "landing");
    return upper && is(o, "levelId", id(down ? upper : lower)) && option(o, "autoStairwell", true) &&
           (!down || (lower && (is(lower, "kind", "floor") || num(lower, "height") >= 72)));
}
Json *stair_outlines(Json *p, int index, Json *sources) {
    Json *stairs = get(p, "stairs"), *upper = at(get(p, "levels"), index);
    if (!upper || !count(stairs))
        return NULL;
    Json *rings = node(ARRAY);
    EACH (stairs, i) {
        Json *o = at(stairs, i);
        if (!through_floor(p, o, index))
            continue;
        Json *well = stair_well(p, o, upper);
        EACH (well, j) {
            push(rings, copy(at(well, j)));
            if (sources) {
                Json *poly = at(well, j);
                V a = xy(at(poly, 0)), b = xy(at(poly, 1));
                double area = polygon_signed_area(poly);
                V q = add(mul(add(a, b), .5), mul(perp(unit(sub(b, a))), copysign(.01, area)));
                Json *sample = push(sources, point(q));
                setnum(sample, "index", i);
                setnum(sample, "area", fabs(area));
            }
        }
        drop(well);
    }
    return weld_outlines(rings);
}
Json *stair_openings(Json *p, int index) {
    return stair_outlines(p, index, NULL);
}

V stair_center(Json *p, Json *o) {
    Bounds b = stair_layout(p, o, NULL, NULL).local;
    return add(xy(o), rotate(mul(add(b.lo, b.hi), .5), num(o, "rotation")));
}
static void swap_stair_sides(Json *o, const char *left, const char *right) {
    Json *a = copy(get(o, left)), *b = copy(get(o, right));
    if (a)
        put(o, right, a);
    else
        unset(o, right);
    if (b)
        put(o, left, b);
    else
        unset(o, left);
}
static void reverse_sections(Json *o) {
    Json *edges = get(o, "railEdges");
    if (!edges)
        return;
    Json *reversed = node(OBJECT);
    bool u = is(o, "type", "u"), l = is(o, "type", "l"), turning = u || l || is(o, "type", "winder");
    EACH (edges, i) {
        Json *e = at(edges, i);
        const char *key = e->key, *sec = strchr(key, ':');
        if (!sec || (strncmp(key, "left:", 5) && strncmp(key, "right:", 6))) {
            put(reversed, key, copy(e));
            continue;
        }
        sec++;
        if (turning) {
            if (SAME(sec, "f1"))
                sec = "f2";
            else if (SAME(sec, "f2"))
                sec = "f1";
            else if (SAME(sec, "land-side") && (l || u))
                sec = u ? "land-far" : "land-back";
            else if ((l && SAME(sec, "land-back")) || (u && SAME(sec, "land-far")))
                sec = "land-side";
        }
        char name[96];
        snprintf(name, sizeof name, "%s:%s", *key == 'l' ? "right" : "left", sec);
        put(reversed, name, copy(e));
    }
    put(o, "railEdges", reversed);
}
bool reverse_stair(Json *p, Json *o) {
    if (!o || is(o, "type", "landing"))
        return false;
    StairLayout h = stair_layout(p, o, NULL, NULL);
    V end = mul(add(h.top[0], h.top[1]), .5);
    double angle = num(o, "rotation");
    bool left = is(o, "turn", "left"), arc = is(o, "type", "spiral") || is(o, "type", "curved");
    if (arc) {
        V radial = unit(sub(end, xy(o)));
        if (left)
            radial = mul(radial, -1);
        angle = atan2(radial.y, radial.x);
    } else {
        bool u = is(o, "type", "u"), el = is(o, "type", "l") || is(o, "type", "winder");
        if (u || el)
            setnum(o, "split", h.flights[1] + 1);
        if (el)
            angle += left ? PI / 2 : -PI / 2;
        else if (!u)
            angle += PI;
        setxy(o, end);
    }
    if (arc || is(o, "type", "u") || is(o, "type", "l") || is(o, "type", "winder"))
        setstr(o, "turn", left ? "right" : "left");
    setnum(o, "rotation", remainder(angle, 2 * PI));
    swap_stair_sides(o, "railLeft", "railRight");
    swap_stair_sides(o, "wallRailLeft", "wallRailRight");
    reverse_sections(o);
    return true;
}
bool convert_stair(Json *p, Json *o, const char *type) {
    if (!o || !type || is(o, "type", type) || is(o, "type", "landing") || is(o, "type", "ramp"))
        return false;
    int k = -1;
    for (int i = 0; i < 6; i++)
        if (SAME(type, stair_types[i]))
            k = i;
    if (k < 0)
        return false;
    V center = stair_center(p, o);
    setstr(o, "type", stair_types[k]);
    if (k == 4) {
        setnum(o, "innerRadius", 2.25);
        setnum(o, "width", fmin(30, num(o, "width")));
        if (!get(o, "treadAngle"))
            setnum(o, "treadAngle", 30);
        setnum(o, "nosing", 0);
    } else if (k == 5 && num(o, "innerRadius") < 12)
        setnum(o, "innerRadius", 48);
    if (k && !get(o, "turn"))
        setstr(o, "turn", "right");
    if (k == 2) {
        if (!get(o, "gap"))
            setnum(o, "gap", 4);
    } else
        unset(o, "splitLanding");
    int minimum = k == 3 ? 5 : k == 2 && flag(o, "splitLanding") ? 4 : k == 1 || k == 2 ? 3 : 1;
    if (num(o, "risers") < minimum)
        unset(o, "risers");
    unset(o, "split");
    unset(o, "railEdges");
    setxy(o, add(xy(o), sub(center, stair_center(p, o))));
    return true;
}
static void stair_range(Json *s, const char *key, double lo, double hi, bool integer) {
    Json *a = get(s, key);
    if (!a)
        return;
    if (a->kind != NUMBER) {
        unset(s, key);
        return;
    }
    double x = clamp(integer ? round(a->number) : a->number, lo, hi);
    if (x != a->number)
        setnum(s, key, x);
}
static bool valid_style(Json *o) {
    return is(o, "railStyle", "balusters") || is(o, "railStyle", "open") || is(o, "railStyle", "middle") ||
           is(o, "railStyle", "solid") || is(o, "railStyle", "glass") || is(o, "railStyle", "cable");
}
void normalize_stairs(Json *p, bool loading) {
    Json *levels = get(p, "levels"), *stairs = get(p, "stairs"), *cfg = get(settings(p), "stairs");
    if (loading && num(cfg, "targetRiser") == 7 && !get(cfg, "minTread")) {
        const char *legacy[] = {"width",     "tread",     "nosing",   "railHeight",
                                "railStyle", "stringers", "maxRiser", "headroom"};
        bool all = true;
        for (int i = 0; i < COUNT(legacy); i++)
            if (!get(cfg, legacy[i]))
                all = false;
        if (all)
            unset(cfg, "targetRiser");
    }
    for (int i = count(stairs) - 1; i >= 0; i--) {
        Json *o = at(stairs, i);
        if (!*id(o)) {
            erase(p, o);
            continue;
        }
        if (!find_id(levels, text(o, "levelId"))) {
            if (loading)
                setstr(o, "levelId", id(site_floor(p)));
            else {
                erase(p, o);
                continue;
            }
        }
        int type = 0;
        for (int j = 1; j < COUNT(stair_types); j++)
            if (is(o, "type", stair_types[j]))
                type = j;
        if (!is(o, "type", stair_types[type]))
            setstr(o, "type", stair_types[type]);
        if (loading) {
            setxy(o, xy(o));
            setnum(o, "rotation", num(o, "rotation"));
            setnum(o, "width", number(o, "width", type == 7 ? 39 : 36));
            setnum(o, "tread", number(o, "tread", type < 6 ? 10.5 : 0));
            setnum(o, "nosing", number(o, "nosing", type < 6 ? 1 : 0));
            if (!is(o, "turn", "left") && !is(o, "turn", "right"))
                unset(o, "turn");
            if (!valid_style(o))
                unset(o, "railStyle");
            if (!is(o, "stringers", "closed") && !is(o, "stringers", "open") && !is(o, "stringers", "center"))
                unset(o, "stringers");
            if (!is(o, "treadLock", "depth") && !is(o, "treadLock", "count"))
                unset(o, "treadLock");
            if (get(o, "displayAbove") && get(o, "displayAbove")->kind != J_BOOL &&
                !is(o, "displayAbove", "always"))
                unset(o, "displayAbove");
            const char *opts[] = {"breakBefore", "breakAfter"};
            for (int j = 0; j < 2; j++)
                if (!is(o, opts[j], "outline") && !is(o, opts[j], "normal") && !is(o, opts[j], "nothing"))
                    unset(o, opts[j]);
            Json *edges = get(o, "railEdges");
            if (edges && edges->kind != OBJECT)
                unset(o, "railEdges");
            else
                for (int j = count(edges) - 1; j >= 0; j--) {
                    const char *mode = str(at(edges, j));
                    if (!SAME(mode, "on") && !SAME(mode, "off"))
                        remove_at(edges, j);
                }
        }
        double minimum = type == 3                              ? 5
                         : type == 2 && flag(o, "splitLanding") ? 4
                         : type == 1 || type == 2               ? 3
                                                                : 1;
        stair_range(o, "width", 12, 240, false);
        if (type < 6) {
            if (num(o, "tread") <= 0)
                setnum(o, "tread", 10.5);
            stair_range(o, "tread", 4, 30, false);
            stair_range(o, "nosing", 0, 3, false);
        }
        stair_range(o, "risers", minimum, 80, true);
        stair_range(o, "rise", 1, 600, false);
        stair_range(o, "bottom", -1e6, 1e6, false);
        stair_range(o, "split", 1, 80, true);
        stair_range(o, "gap", 0, 120, false);
        stair_range(o, "innerRadius", type == 4 ? 1 : 6, 600, false);
        stair_range(o, "treadAngle", 10, 60, false);
        stair_range(o, "length", 12, 1200, false);
        stair_range(o, "railHeight", 24, 60, false);
        stair_range(o, "landingRailHeight", 24, 60, false);
        stair_range(o, "treadThickness", .5, 4, false);
        stair_range(o, "railOffset", -6, 12, false);
        stair_range(o, "newelWidth", 1, 12, false);
        stair_range(o, "balusterWidth", .5, 6, false);
        stair_range(o, "balustersPerTread", 1, 4, true);
        stair_range(o, "handrailWidth", 1, 8, false);
        stair_range(o, "handrailHeight", .75, 8, false);
        stair_range(o, "skirtInset", -6, num(o, "width") * .5 - 1, false);
        stair_range(o, "runnerWidth", 0, num(o, "width"), false);
        stair_range(o, "walkline", 1, num(o, "width"), false);
        stair_range(o, "stringerAbove", 0, 12, false);
        stair_range(o, "stringerBelow", 1, 24, false);
        stair_range(o, "breakAt", 0, 1200, false);
    }
}

typedef struct {
    V pos;
    double last, best, delta;
} WalkTest;
static void inspect_step(void *ctx, const Tread *t) {
    WalkTest *test = ctx;
    V q = test->pos;
    if (!inside(q, t->points, t->count)) {
        bool edge = false;
        for (int i = 0; i < t->count; i++)
            if (dist(q, closest(q, t->points[i], t->points[(i + 1) % t->count])) < .00001) {
                edge = true;
                break;
            }
        if (!edge)
            return;
    }
    double z = t->top;
    if (t->flight || t->ramp) {
        V d = sub(t->back[0], t->front[0]);
        double f = clamp(dot(sub(q, t->front[0]), d) / fmax(1e-9, dot(d, d)), 0, 1);
        z += t->step * (f - (t->ramp ? 1 : .5));
    }
    double delta = isfinite(test->last) ? fabs(z - test->last) : -z;
    if (delta < test->delta) {
        test->best = z;
        test->delta = delta;
    }
}
double stair_surface(Json *p, Json *o, V pos, double near_z) {
    WalkTest test = {pos, near_z, -INFINITY, INFINITY};
    stair_layout(p, o, inspect_step, &test);
    return test.best;
}
