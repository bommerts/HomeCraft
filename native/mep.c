#include "desktop.h"

static Json *mep(const char *group) {
    return get(get(app.lib.data, "mep"), group);
}
Json *run_info(Json *o) {
    return get(mep("kinds"), text(o, "kind"));
}
static bool air(Json *o) {
    return is(run_info(o), "family", "duct");
}
static bool rectangular(Json *o) {
    return air(o) && !is(o, "kind", "flex-duct") && is(o, "shape", "rect");
}
static bool compatible(Json *mat, const char *kind) {
    Json *systems = get(mat, "kinds");
    EACH (systems, i)
        if (SAME(str(at(systems, i)), kind))
            return true;
    return false;
}
Json *run_material(Json *o) {
    Json *list = mep("materials"), *mat = find_id(list, text(o, "material"));
    return compatible(mat, text(o, "kind")) ? mat : find_id(list, text(run_info(o), "defaultMaterial"));
}
double run_width(Json *o) {
    double s = num(o, "size");
    if (air(o))
        return rectangular(o) ? number(o, "ductWidth", 12) : s;
    Json *mat = run_material(o);
    if (is(mat, "id", "abs") || is(mat, "id", "pvc") || is(mat, "id", "black-iron") ||
        is(mat, "id", "cast-iron")) {
        const double nominal[] = {.5, .75, 1, 1.25, 1.5, 2, 2.5, 3, 4};
        const double diameter[] = {.84, 1.05, 1.315, 1.66, 1.9, 2.375, 2.875, 3.5, 4.5};
        for (int i = 0; i < COUNT(nominal); i++)
            if (fabs(nominal[i] - s) < 1e-5)
                return diameter[i];
        return s * 1.15;
    }
    return s + .125;
}
void run_size(Json *o, bool metric, char out[80]) {
    double size = clamp(num(o, "size"), 0, 1e6);
    if (!air(o)) {
        int ticks = (int)round(size * 8), whole = ticks / 8, n = ticks % 8;
        int divisor = n % 4 == 0 ? 4 : n % 2 == 0 ? 2 : 1;
        if (!n)
            snprintf(out, 80, "%d\"", whole);
        else if (!whole)
            snprintf(out, 80, "%d/%d\"", n / divisor, 8 / divisor);
        else
            snprintf(out, 80, "%d-%d/%d\"", whole, n / divisor, 8 / divisor);
    } else if (rectangular(o)) {
        double w = run_width(o), h = number(o, "ductHeight", 8);
        if (metric)
            snprintf(out, 80, "%.0fx%.0f", round(w * 25.4), round(h * 25.4));
        else
            snprintf(out, 80, "%gx%g", round(w * 100) * .01, round(h * 100) * .01);
    } else if (metric)
        snprintf(out, 80, "Ø%.0f", round(size * 25.4));
    else
        snprintf(out, 80, "%g\" Ø", round(size * 100) * .01);
}
void run_label(Json *o, char out[160]) {
    char size[80];
    run_size(o, units(plan()) >= MM, size);
    if (*text(o, "label"))
        snprintf(out, 160, "%s", text(o, "label"));
    else
        snprintf(out, 160, "%s %s", size, text(run_info(o), "abbr"));
}
static void clean_run(Json *pts) {
    if (!pts || pts->kind != ARRAY)
        return;
    int n = 0;
    EACH (pts, i) {
        Json *j = at(pts, i);
        V q = xy(j);
        if (!isfinite(number(j, "x", NAN)) || !isfinite(number(j, "y", NAN)) ||
            (n && dist(xy(at(pts, n - 1)), q) <= .05)) {
            drop(j);
            continue;
        }
        if (n >= 2) {
            V b = xy(at(pts, n - 1)), u = sub(b, xy(at(pts, n - 2))), w = sub(q, b);
            if (dot(u, w) > 0 && fabs(cross(u, w)) <= 1e-6 * length(u) * length(w)) {
                drop(at(pts, n - 1));
                n--;
            }
        }
        pts->child[n++] = j;
    }
    pts->n = n;
}
static void clean_spec(Json *r) {
    if (!run_info(r))
        setstr(r, "kind", "cold");
    Json *k = run_info(r);
    if (num(r, "size") <= 0)
        setnum(r, "size", num(k, "defaultSize"));
    if (!is(r, "elevation", "custom") && !is(r, "elevation", "joists") && !is(r, "elevation", "ceiling"))
        setstr(r, "elevation", text(k, "defaultElevation"));
    if (!air(r)) {
        unset(r, "shape");
        unset(r, "ductWidth");
        unset(r, "ductHeight");
    } else if (rectangular(r)) {
        if (num(r, "ductWidth") <= 0)
            setnum(r, "ductWidth", 12);
        if (num(r, "ductHeight") <= 0)
            setnum(r, "ductHeight", 8);
    } else if (is(r, "kind", "flex-duct"))
        setstr(r, "shape", "round");
    if (!is(r, "kind", "drain") || num(r, "slope") < 0)
        unset(r, "slope");
    if (!is(r, "material", id(run_material(r))))
        unset(r, "material");
    const char *numbers[] = {"riseStart", "riseEnd", "z", "slope"};
    for (int i = 0; i < COUNT(numbers); i++)
        if (!isfinite(number(r, numbers[i], NAN)))
            unset(r, numbers[i]);
    if (!*text(r, "startAt"))
        unset(r, "startAt");
    if (!*text(r, "endAt"))
        unset(r, "endAt");
}
static Json *run_spec(Json *p, const char *kind, bool automatic) {
    Json *spec = copy(get(mep("defaults"), kind));
    if (!spec)
        spec = node(OBJECT);
    if (!automatic)
        merge_fields(spec, get(get(settings(p), "mepDefaults"), kind));
    setstr(spec, "kind", kind);
    clean_spec(spec);
    return spec;
}
Json *new_run(Json *p, const char *level, const char *kind, Json *pts, bool automatic) {
    if (!get(mep("kinds"), kind) || !pts || pts->kind != ARRAY || !find_id(get(p, "levels"), level))
        return NULL;
    Json *q = copy(pts);
    clean_run(q);
    if (count(q) < 2) {
        drop(q);
        return NULL;
    }
    Json *r = create(p, "mepRuns", level), *spec = run_spec(p, kind, automatic);
    merge_fields(r, spec);
    drop(spec);
    put(r, "pts", q);
    if (automatic)
        setbool(r, "auto", true);
    return r;
}
void run_move_end(Json *o, bool start, V q) {
    Json *pts = get(o, "pts");
    int n = count(pts);
    if (n < 2)
        return;
    Json *first = at(pts, start ? 0 : n - 1), *next = at(pts, start ? 1 : n - 2);
    V a = xy(first), b = xy(next);
    bool h = fabs(a.y - b.y) < 1e-6, vert = fabs(a.x - b.x) < 1e-6;
    setxy(first, q);
    if (n > 2) {
        if (h)
            setnum(next, "y", q.y);
        else if (vert)
            setnum(next, "x", q.x);
    } else if ((h || vert) && fabs(q.x - b.x) > 1e-6 && fabs(q.y - b.y) > 1e-6) {
        Json *c = push(pts, point(h ? v(q.x, b.y) : v(b.x, q.y)));
        pts->child[2] = pts->child[1];
        pts->child[1] = c;
    }
    clean_run(pts);
}
static void clean_defaults(Json *o, const char *kind) {
    Json *info = get(mep("kinds"), kind);
    bool duct = is(info, "family", "duct");
    for (int i = count(o) - 1; i >= 0; i--) {
        Json *j = at(o, i);
        const char *key = j->key;
        if (!key) {
            remove_at(o, i);
            continue;
        }
        bool finite = j->kind == NUMBER && isfinite(j->number);
        if ((SAME(key, "size") || (duct && (SAME(key, "ductWidth") || SAME(key, "ductHeight")))) && finite &&
            j->number > 0)
            continue;
        if (SAME(key, "elevation") && (is(o, key, "ceiling") || is(o, key, "custom") || is(o, key, "joists")))
            continue;
        if (SAME(key, "shape") && duct &&
            (is(o, key, "round") || (!SAME(kind, "flex-duct") && is(o, key, "rect"))))
            continue;
        if (SAME(key, "slope") && SAME(kind, "drain") && finite && j->number >= 0)
            continue;
        if (SAME(key, "z") && finite)
            continue;
        if (SAME(key, "material") && compatible(find_id(mep("materials"), text(o, key)), kind))
            continue;
        remove_at(o, i);
    }
}
static void migrate_mep(Json *p) {
    Json *sets = get(p, "layerSets"), *cfg = settings(p), *defs = get(cfg, "mepDefaults");
    Json *base = get(at(get(app.lib.data, "templates"), 0), "plan"), *originals = get(base, "layerSets");
    const char *names[] = {"electrical-plan", "framing-plan", "plumbing-plan", "hvac-plan"};
    bool first = !flag(p, "mepLayerSets"), upgrade = num(p, "mepLayerSetsVersion") < 3;
    for (int i = 0; i < COUNT(names); i++) {
        Json *set = find_id(sets, names[i]);
        if (!set && i >= 2 && first)
            set = push(sets, copy(find_id(originals, names[i])));
        if (!set || !upgrade)
            continue;
        Json *over = ensure(set, "overrides", OBJECT);
        const char *layers[] = {"plumbing", "hvac", "electrical", "electrical-wiring", "roof", "roof-trim"};
        for (int j = 0; j < (i < 2 ? 2 : COUNT(layers)); j++) {
            if ((i == 2 && j == 0) || (i == 3 && j == 1) || get(over, layers[j]))
                continue;
            setbool(over, layers[j], false);
        }
    }
    if (first)
        setbool(p, "mepLayerSets", true);
    if (upgrade)
        setnum(p, "mepLayerSetsVersion", 3);
    if (defs && defs->kind != OBJECT)
        unset(cfg, "mepDefaults");
    else
        for (int i = count(defs) - 1; i >= 0; i--) {
            Json *d = at(defs, i);
            if (!d->key || !get(mep("kinds"), d->key) || d->kind != OBJECT)
                remove_at(defs, i);
            else
                clean_defaults(d, d->key);
        }
    Json *auto0 = get(p, "mepAuto");
    if (auto0 && auto0->kind != OBJECT)
        unset(p, "mepAuto");
}
void normalize_mep(Json *p, bool migration) {
    if (!mep("kinds"))
        return;
    if (migration)
        migrate_mep(p);
    Json *runs = get(p, "mepRuns");
    for (int i = count(runs) - 1; i >= 0; i--) {
        Json *r = at(runs, i), *pts = get(r, "pts");
        clean_run(pts);
        if (!find_id(get(p, "levels"), text(r, "levelId")) || !pts || pts->kind != ARRAY || count(pts) < 2) {
            clear_entity_bindings(p, r);
            remove_at(runs, i);
            continue;
        }
        clean_spec(r);
    }
    follow_systems(p, migration);
}
double run_height(Json *p, Json *o) {
    Json *levels = get(p, "levels");
    EACH (levels, i) {
        Json *l = at(levels, i);
        if (!is(o, "levelId", id(l)))
            continue;
        if (is(o, "elevation", "ceiling"))
            return num(l, "height") +
                   .5 * number(at(levels, i + 1), "floorThickness", number(settings(p), "floorThickness", 12));
        return is(o, "elevation", "custom") ? number(o, "z", 48) : -.5 * number(l, "floorThickness", 12);
    }
    return 0;
}
static int run_path(Json *p, Json *o, V3 **path) {
    Json *pts = get(o, "pts"), *l = find_id(get(p, "levels"), text(o, "levelId"));
    *path = NULL;
    if (!l || count(pts) < 2)
        return 0;
    double base = num(l, "elevation"), y = base + run_height(p, o);
    double slope = is(o, "kind", "drain") ? fmax(0, number(o, "slope", 0)) / 12 : 0;
    V3 *out = resize(NULL, ((size_t)count(pts) + 2) * sizeof *out);
    int n = 0;
    for (int i = -1; i <= count(pts); i++) {
        V q = xy(at(pts, i < 0 ? 0 : i >= count(pts) ? count(pts) - 1 : i));
        double z;
        if (i < 0)
            z = base + number(o, "riseStart", NAN);
        else if (i >= count(pts))
            z = base + number(o, "riseEnd", NAN);
        else {
            if (i)
                y -= dist(xy(at(pts, i - 1)), q) * slope;
            z = y;
        }
        if (!isfinite(z))
            continue;
        V3 b = {q.x, z, q.y};
        if (n) {
            V3 delta = plus(b, times(out[n - 1], -1));
            if (dot3(delta, delta) < .0001)
                continue;
        }
        out[n++] = b;
    }
    *path = out;
    return n;
}
double run_length(Json *p, Json *o) {
    V3 *path;
    int n = run_path(p, o, &path);
    double total = 0;
    for (int i = 1; i < n; i++) {
        V3 d = plus(path[i], times(path[i - 1], -1));
        total += sqrt(dot3(d, d));
    }
    free(path);
    return total;
}
int run_elbows(Json *o) {
    int n = (get(o, "riseStart") != NULL) + (get(o, "riseEnd") != NULL);
    Json *pts = get(o, "pts");
    for (int i = 1; i < count(pts) - 1; i++) {
        V b = xy(at(pts, i)), u = unit(sub(b, xy(at(pts, i - 1)))), w = unit(sub(xy(at(pts, i + 1)), b));
        if (dot(u, w) < cos(PI / 180))
            n++;
    }
    return n;
}

typedef struct {
    int i, bit;
    const char *level, *system;
    V q;
    double coordinate;
} RunTip;
static int compare_tip(const void *a, const void *b) {
    double x = ((const RunTip *)a)->coordinate, y = ((const RunTip *)b)->coordinate;
    return (x > y) - (x < y);
}
static int first_tip(RunTip *a, int n, double value) {
    int lo = 0;
    while (lo < n) {
        int mid = lo + (n - lo) / 2;
        if (a[mid].coordinate < value)
            lo = mid + 1;
        else
            n = mid;
    }
    return lo;
}
// Bit 0 marks a tee at the start and bit 1 at the end. Scan the narrower axis
// of each main segment so drawing a network does not compare every pair of runs.
static unsigned char *junctions(Json *p, const char *level, Json *host0, int *tees) {
    Json *runs = get(p, "mepRuns");
    int size = count(runs), n = 0;
    unsigned char *mask = resize(NULL, (size_t)size);
    memset(mask, 0, (size_t)size);
    if (size < 2)
        return mask;
    RunTip *tips = resize(NULL, (size_t)size * 2 * sizeof(*tips));
    EACH (runs, i) {
        Json *o = at(runs, i), *pts = get(o, "pts");
        if (count(pts) < 2 || (level && !is(o, "levelId", level)))
            continue;
        for (int k = 0; k < 2; k++) {
            if (get(o, k ? "riseEnd" : "riseStart"))
                continue;
            tips[n++] = (RunTip){i, 1 << k, text(o, "levelId"), text(run_info(o), "system"),
                                 xy(at(pts, k ? count(pts) - 1 : 0))};
        }
    }
    for (int axis0 = 0; axis0 < 2 && n; axis0++) {
        for (int k = 0; k < n; k++)
            tips[k].coordinate = axis0 ? tips[k].q.y : tips[k].q.x;
        qsort(tips, (size_t)n, sizeof(*tips), compare_tip);
        EACH (runs, i) {
            Json *o = at(runs, i), *pts = get(o, "pts");
            if (count(pts) < 2 || (level && !is(o, "levelId", level)))
                continue;
            const char *system = text(run_info(o), "system");
            V start = xy(at(pts, 0)), end = xy(at(pts, count(pts) - 1));
            for (int j = 1; j < count(pts); j++) {
                V a = xy(at(pts, j - 1)), b = xy(at(pts, j));
                if ((fabs(a.x - b.x) > fabs(a.y - b.y)) != axis0)
                    continue;
                double x = axis0 ? a.y : a.x, y = axis0 ? b.y : b.x;
                for (int k = first_tip(tips, n, fmin(x, y) - .5);
                     k < n && tips[k].coordinate <= fmax(x, y) + .5; k++) {
                    RunTip t = tips[k];
                    if (i == t.i || (mask[t.i] & t.bit) || !SAME(system, t.system) ||
                        !is(o, "levelId", t.level))
                        continue;
                    if (dist(t.q, start) > .5 && dist(t.q, end) > .5 && dist(t.q, closest(t.q, a, b)) <= .5) {
                        mask[t.i] |= (unsigned char)t.bit;
                        if (o == host0 && tees)
                            (*tees)++;
                    }
                }
            }
        }
    }
    free(tips);
    return mask;
}
unsigned char *run_junctions(Json *p, const char *level) {
    return junctions(p, level, NULL, NULL);
}
int run_tees(Json *p, Json *o) {
    Json *runs = get(p, "mepRuns");
    unsigned char *mask = run_junctions(p, text(o, "levelId"));
    int result = 0;
    EACH (runs, i)
        if (at(runs, i) == o) {
            result = tee_count(mask[i]);
            break;
        }
    free(mask);
    return result;
}

static void rectangular_leg(Scene *s, V3 a, V3 b, V3 side, double w, double h, uint32_t rgb) {
    V3 dir = normalized(plus(b, times(a, -1)));
    V3 x = side;
    V3 y = times(normal3(dir, x), h * .5);
    x = times(x, w * .5);
    V3 v0 = plus(x, y), v1 = plus(x, times(y, -1)), shift[] = {v0, v1, times(v0, -1), times(v1, -1)};
    V3 lo[4], hi[4];
    for (int k = 0; k < 4; k++) {
        lo[k] = plus(a, shift[k]);
        hi[k] = plus(b, shift[k]);
    }
    model_quad(s, lo[0], lo[1], lo[2], lo[3], rgb);
    model_quad(s, hi[3], hi[2], hi[1], hi[0], rgb);
    for (int k = 0; k < 4; k++) {
        int j = (k + 1) % 4;
        model_quad(s, lo[k], hi[k], hi[j], lo[j], rgb);
    }
}

static V3 run_direction(const V3 *path, int i) {
    return normalized(plus(path[i + 1], times(path[i], -1)));
}
static void duct_legs(Scene *s, const V3 *path, int n, double w, double h, uint32_t rgb) {
    for (int i = 0; i < n - 1; i++) {
        V3 d = run_direction(path, i), prior = i ? run_direction(path, i - 1) : d,
           next = i + 2 < n ? run_direction(path, i + 1) : d;
        bool vertical = fabs(d.y) > .9999;
        V3 horizontal = vertical ? (fabs(prior.y) < .9999 ? prior : next) : d;
        V3 side = fabs(horizontal.y) > .9999 ? (V3){0, 0, 1} : normalized(normal3(horizontal, (V3){0, 1, 0}));
        double before = vertical || fabs(prior.y) > .9999 ? h / 2 : w / 2;
        double after = vertical || fabs(next.y) > .9999 ? h / 2 : w / 2;
        V3 a = i ? plus(path[i], times(d, -before)) : path[i];
        V3 b = i + 2 < n ? plus(path[i + 1], times(d, after)) : path[i + 1];
        rectangular_leg(s, a, b, side, w, h, rgb);
    }
}
static void run_fitting(Scene *s, V3 center, double r, int sides, uint32_t rgb) {
    int bands = sides / 2;
    V3 ring[2][16];
    for (int i = 0; i <= bands; i++) {
        double a = PI * (i / (double)bands - .5), z = r * sin(a), radius = r * cos(a);
        V3 *lower = ring[(i + 1) % 2], *upper = ring[i % 2];
        for (int k = 0; k < sides; k++) {
            double angle = 2 * PI * k / sides;
            upper[k] = plus(center, (V3){radius * cos(angle), z, radius * sin(angle)});
        }
        if (!i)
            continue;
        for (int k = 0; k < sides; k++) {
            int j = (k + 1) % sides;
            if (i < bands)
                s->triangle(s->user, lower[k], upper[k], upper[j], rgb);
            if (i > 1)
                s->triangle(s->user, lower[k], upper[j], lower[j], rgb);
        }
    }
}
static void round_legs(Scene *s, const V3 *path, int n, double radius, bool duct, uint32_t rgb) {
    int sides = duct ? 16 : radius > 1 ? 12 : 10;
    for (int i = 1; i < n; i++) {
        V3 axis = run_direction(path, i - 1);
        V3 a = path[i - 1], b = path[i];
        V3 u = normalized(normal3(axis, fabs(axis.y) < .8 ? (V3){0, 1, 0} : (V3){1, 0, 0})),
           v0 = normal3(axis, u);
        V3 prev = times(u, radius);
        for (int j = 1; j <= sides; j++) {
            double angle = 2 * PI * j / sides;
            V3 next = plus(times(u, radius * cos(angle)), times(v0, radius * sin(angle)));
            model_quad(s, plus(a, prev), plus(a, next), plus(b, next), plus(b, prev), rgb);
            prev = next;
        }
    }
    for (int i = 0; i < n; i++) {
        bool end = i == 0 || i + 1 == n;
        if (!duct || !end)
            run_fitting(s, path[i], duct || end ? radius : radius * 1.18, sides, rgb);
    }
}
void run_model(Scene *s, Json *o, bool overlay) {
    V3 *path;
    int n = run_path(s->plan, o, &path);
    if (n >= 2) {
        bool duct = air(o);
        const char *slot = duct ? "duct" : "pipe";
        uint32_t color0 = color(text(run_info(o), "color"), 0x666666);
        uint32_t rgb = surface_finish(s, o, slot, surface_default(s->lib, s->plan, o, slot), color0);
        if (overlay)
            rgb = XRAY_RUN | ((rgb & SURFACE_CODE) ? rgb : color0);
        double w = run_width(o);
        if (rectangular(o))
            duct_legs(s, path, n, w, number(o, "ductHeight", 8), rgb);
        else {
            double r = overlay && !duct ? fmax(1.6, w * .5) : w * .5;
            if (overlay && !duct)
                round_legs(s, path, n, r + .6, false, rgb | XRAY_OUTLINE);
            round_legs(s, path, n, r, duct, rgb);
        }
    }
    free(path);
}

/* Pipe and duct tools use the same sketch editor as open trim paths. */
const char *mep_tool_kind(int cmd) {
    switch (cmd) {
    case COLD:
        return "cold";
    case HOT:
        return "hot";
    case DRAIN:
        return "drain";
    case PIPE_VENT:
        return "vent";
    case PIPE_GAS:
        return "gas";
    case DUCT:
        return "supply-duct";
    case DUCT_RETURN:
        return "return-duct";
    case DUCT_FLEX:
        return "flex-duct";
    default:
        return "";
    }
}

typedef struct {
    V raw, q, base, vertex, aligned, segment;
    double nearest, align_distance, segment_distance;
    bool horizontal, guided, axis;
    char key[256];
} Target;
static void point_target(Target *s, V q, const char *key) {
    double d = dist(q, s->raw);
    if (d < s->nearest) {
        s->nearest = d;
        s->vertex = q;
        snprintf(s->key, sizeof(s->key), "%s", key ? key : "");
    }
    if (!s->guided || !s->axis)
        return;
    d = fabs(s->horizontal ? q.x - s->q.x : q.y - s->q.y);
    if (d < s->align_distance) {
        s->align_distance = d;
        s->aligned = s->horizontal ? v(q.x, s->base.y) : v(s->base.x, q.y);
    }
}
static void line_target(Target *s, V a, V b) {
    double d;
    V q;
    if (!s->guided) {
        q = closest(s->raw, a, b);
        d = dist(q, s->raw);
    } else {
        V u = unit(sub(s->q, s->base)), seg = sub(b, a), diff = sub(a, s->base);
        double den = cross(u, seg);
        if (fabs(den) < 1e-9)
            return;
        double k = cross(diff, u) / den, t = cross(diff, seg) / den;
        if (k < -1e-9 || k > 1 + 1e-9 || t < .5)
            return;
        q = add(s->base, mul(u, t));
        d = dist(q, s->q);
    }
    if (d < s->segment_distance) {
        s->segment_distance = d;
        s->segment = v(round(q.x * 100) / 100, round(q.y * 100) / 100);
    }
}
static V guide_point(V from, V raw, bool diagonal, double grid) {
    V delta = sub(raw, from);
    if (diagonal) {
        double a = floor(atan2(delta.y, delta.x) * 4 / PI + .5) * PI * .25;
        V u = v(round(cos(a)), round(sin(a)));
        if (u.x && u.y)
            return add(from, mul(u, grid * floor(dot(delta, u) * .5 / grid + .5)));
    }
    if (fabs(delta.x) >= fabs(delta.y))
        return v(from.x + grid * floor(delta.x / grid + .5), from.y);
    return v(from.x, from.y + grid * floor(delta.y / grid + .5));
}
static bool target_snap(Json *p, const char *level, const char *kind, V *q, double tol, char key[256],
                        Json *except, const V *from, bool diagonal) {
    Target s = {.raw = *q,
                .q = *q,
                .nearest = tol,
                .align_distance = tol,
                .segment_distance = tol,
                .guided = from != NULL};
    if (from) {
        s.base = *from;
        double grid = option(app.prefs, "gridSnaps", true)
                          ? clamp(number(app.prefs, "grid", units(p) >= MM ? 10 / 25.4 : 1), .001, 12000)
                          : .001;
        s.q = guide_point(*from, s.raw, diagonal, grid);
        s.horizontal = fabs(s.q.y - from->y) < 1e-8;
        s.axis = s.horizontal || fabs(s.q.x - from->x) < 1e-8;
    }
    Json *objs = get(p, "objects"), *runs = get(p, "mepRuns");
    const char *system = text(get(mep("kinds"), kind), "system");
    EACH (runs, i) {
        Json *r = at(runs, i), *pts = get(r, "pts");
        if (r == except || !is(r, "levelId", level) || !is(run_info(r), "system", system))
            continue;
        EACH (pts, j) {
            V b = xy(at(pts, j));
            point_target(&s, b, NULL);
            if (j)
                line_target(&s, xy(at(pts, j - 1)), b);
        }
    }
    EACH (objs, i) {
        Json *o = at(objs, i);
        if (!is(o, "levelId", level))
            continue;
        V diff = sub(xy(o), s.raw);
        double reach = tol + length(v(num(o, "depth"), num(o, "width"))) + 6;
        if ((!s.guided || !s.axis) ? length(diff) > reach : fabs(s.horizontal ? diff.x : diff.y) > reach)
            continue;
        Json *ports = mep_ports(p, o);
        EACH (ports, j) {
            Json *port = at(ports, j);
            if (is(port, "system", system))
                point_target(&s, xy(port), id(port));
        }
        if (!count(ports) && get(definition(app.lib, o), "mep"))
            point_target(&s, xy(o), NULL);
        drop(ports);
    }
    key[0] = 0;
    if (s.nearest < tol) {
        snprintf(key, 256, "%s", s.key);
        *q = s.vertex;
    } else if (s.guided && dist(s.base, s.q) < 1e-6) {
        *q = s.q;
        return false;
    } else if (s.segment_distance < tol)
        *q = s.segment;
    else if (s.align_distance < tol)
        *q = s.aligned;
    else {
        *q = s.q;
        return false;
    }
    return true;
}
bool run_snap(Json *p, const char *level, const char *kind, V *q, double tol, char key[256], Json *except) {
    return target_snap(p, level, kind, q, tol, key, except, NULL, false);
}
bool edit_run_handle(Json *o, int handle, V from, V to, bool free_move) {
    Json *pts = get(o, "pts");
    bool leg = (handle & 1) != 0;
    int i = (handle - 100) / 2, last = count(pts) - 1;
    if (!run_info(o) || handle < 100 || last < 1 || i + leg > last || !isfinite(from.x + from.y + to.x + to.y))
        return false;
    double grid = clamp(number(app.prefs, "grid", units(plan()) >= MM ? 10 / 25.4 : 1), .001, 12000);
    bool snap = !free_move && option(app.prefs, "gridSnaps", true);
    V a = xy(at(pts, i)), b = xy(at(pts, i + 1)), dest = to;
    char key[256] = "";
    if (leg) {
        V normal = perp(unit(sub(b, a)));
        double step = dot(normal, sub(to, from));
        if (snap)
            step = grid * floor(step / grid + .5);
        if (fabs(step) < .001)
            return false;
        dest = add(a, mul(normal, step));
    } else {
        double tol = clamp(8 / fmax(tool_zoom(), .01), .1, 48);
        Json *source = find_id(get(plan(), "mepRuns"), id(o));
        if (keydown('S') || !option(app.prefs, "objectSnaps", true) ||
            !run_snap(plan(), text(o, "levelId"), text(o, "kind"), &dest, tol, key, source)) {
            if (snap)
                dest = mul(v(round(to.x / grid), round(to.y / grid)), grid);
            for (int k = i - 1; !free_move && k <= i + 1; k += 2) {
                if (k < 0 || k > last)
                    continue;
                V other = xy(at(pts, k));
                if (fabs(dest.x - other.x) < tol)
                    dest.x = other.x;
                if (fabs(dest.y - other.y) < tol)
                    dest.y = other.y;
            }
        }
    }
    Json *edited = copy(pts);
    setxy(at(edited, i), dest);
    if (leg)
        setxy(at(edited, i + 1), add(b, sub(dest, a)));
    clean_run(edited);
    if (count(edited) < 2) {
        drop(edited);
        return false;
    }
    put(o, "pts", edited);
    for (int end = 0; end < 2; end++) {
        if (end ? i + leg != last : i != 0)
            continue;
        const char *field = end ? "endAt" : "startAt";
        if (*key)
            setstr(o, field, key);
        else
            unset(o, field);
    }
    return true;
}
static bool same_spec(Json *o, Json *spec) {
    if (!is(o, "kind", text(spec, "kind")) || !is(o, "elevation", text(spec, "elevation")) ||
        !SAME(id(run_material(o)), id(run_material(spec))) || rectangular(o) != rectangular(spec))
        return false;
    if (is(o, "elevation", "custom") && fabs(number(o, "z", 48) - number(spec, "z", 48)) > .001)
        return false;
    if (is(o, "kind", "drain") && fabs(num(o, "slope") - num(spec, "slope")) > 1e-6)
        return false;
    return rectangular(o) ? fabs(run_width(o) - run_width(spec)) < .001 &&
                                fabs(num(o, "ductHeight") - num(spec, "ductHeight")) < .001
                          : fabs(num(o, "size") - num(spec, "size")) < 1e-6;
}
static void append_run_point(Json *pts, V p, bool shift, bool ctrl, const char *key) {
    int n = count(pts);
    if (n > 2045)
        return;
    if (n) {
        Json *prev = at(pts, n - 1);
        V a = xy(prev), d = sub(p, a);
        if (length(d) < .05)
            return;
        if (!ctrl && fabs(d.x) > .01 && fabs(d.y) > .01) {
            if (shift) {
                if (fabs(fabs(d.x) - fabs(d.y)) > .01)
                    push(pts, point(fabs(d.x) > fabs(d.y) ? v(p.x - copysign(fabs(d.y), d.x), a.y)
                                                          : v(a.x, p.y - copysign(fabs(d.x), d.y))));
            } else {
                V dir = n > 1 ? sub(a, xy(at(pts, n - 2))) : get(prev, "direction") ? pt(prev, "direction") : d;
                push(pts, point(fabs(dir.x) >= fabs(dir.y) ? v(p.x, a.y) : v(a.x, p.y)));
            }
        }
    }
    Json *j = push(pts, point(p));
    if (key && *key)
        setstr(j, "attachment", key);
}
void run_point(V p, bool shift, bool ctrl) {
    if (!app.sketch)
        app.sketch = node(ARRAY);
    char key[256] = {0};
    if (!ctrl)
        run_snap(plan(), level_id(), mep_tool_kind(app.variant), &p, clamp(9 / tool_zoom(), .5, 12), key, NULL);
    append_run_point(app.sketch, p, shift, ctrl, key);
    app.start = p;
    redraw();
}

static Json *matching_run(V pos, Json *spec, bool *prepend) {
    Json *runs = get(plan(), "mepRuns");
    EACH (runs, i) {
        Json *r = at(runs, i), *pts = get(r, "pts");
        if (!here(r) || flag(r, "auto") || item_locked(r) || !same_spec(r, spec))
            continue;
        for (int j = 0; j < 2; j++) {
            if (dist(pos, xy(at(pts, j ? 0 : count(pts) - 1))) >= .5 || get(r, j ? "riseStart" : "riseEnd") ||
                get(r, j ? "startAt" : "endAt"))
                continue;
            *prepend = j != 0;
            return r;
        }
    }
    return NULL;
}
static void run_anchor(Json *point0, Json *r, bool at_start) {
    Json *pts = get(r, "pts");
    if (!r || count(pts) < 2)
        return;
    V anchor = xy(at(pts, at_start ? 0 : count(pts) - 1)), prev = xy(at(pts, at_start ? 1 : count(pts) - 2));
    setxy(point0, anchor);
    setpt(point0, "direction", sub(anchor, prev));
    setstr(point0, "continue", id(r));
    setbool(point0, "first", at_start);
}
static void run_install(Json *pts, bool keep) {
    Json *p = plan(), *runs = get(p, "mepRuns");
    const char *kind = mep_tool_kind(app.variant);
    Json *first = at(pts, 0), *last = at(pts, count(pts) - 1);
    if (count(pts) < 2)
        return;
    char keys[2][256];
    snprintf(keys[0], 256, "%s", text(first, "attachment"));
    snprintf(keys[1], 256, "%s", text(last, "attachment"));
    Json *r = NULL, *spec = run_spec(p, kind, false);
    bool prepend = false;
    if (get(first, "continue")) {
        r = find_id(runs, text(first, "continue"));
        prepend = flag(first, "first");
        Json *seq = get(r, "pts");
        if (!r || !here(r) || item_locked(r) || !is(r, "kind", kind) ||
            dist(xy(first), xy(at(seq, prepend ? 0 : count(seq) - 1))) > .01) {
            drop(spec);
            cancel_drag();
            return;
        }
    } else if (!keys[0][0])
        r = matching_run(xy(first), spec, &prepend);
    drop(spec);
    EACH (pts, i) {
        Json *v0 = at(pts, i);
        unset(v0, "attachment");
        unset(v0, "continue");
        unset(v0, "first");
        unset(v0, "direction");
    }
    if (r) {
        Json *seq = get(r, "pts"), *newpts = node(ARRAY);
        if (prepend)
            for (int j = count(pts) - 1; j > 0; j--)
                push(newpts, copy(at(pts, j)));
        EACH (seq, i)
            push(newpts, copy(at(seq, i)));
        if (!prepend)
            for (int j = 1; j < count(pts); j++)
                push(newpts, copy(at(pts, j)));
        clean_run(newpts);
        if (count(newpts) < 2) {
            drop(newpts);
            return;
        }
        put(r, "pts", newpts);
        unset(r, prepend ? "startAt" : "endAt");
    } else {
        r = new_run(p, level_id(), kind, pts, false);
        if (r && *keys[0])
            setstr(r, "startAt", keys[0]);
    }
    if (!r)
        return;
    if (*keys[1])
        setstr(r, prepend ? "startAt" : "endAt", keys[1]);
    if (keep) {
        Json *anchor = point(xy(last));
        run_anchor(anchor, r, prepend);
        app.sketch = node(ARRAY);
        push(app.sketch, anchor);
        app.start = app.end = app.snapped = xy(anchor);
    }
    select_one(r);
    app.typed[0] = 0;
    changed(true);
}
static void finish_run(Json *pts) {
    run_install(pts, false);
}
bool run_drawing(void) {
    return app.sketch_done == finish_run && app.view == PLAN_VIEW && *mep_tool_kind(app.variant) &&
           !app.edit_mode;
}
static V run_cursor(V raw, bool shift, bool ctrl, char key[256]) {
    Json *origin = at(app.sketch, 0);
    V q = raw, from = xy(origin);
    double tol =
        option(app.prefs, "objectSnaps", true) && !keydown('S') ? clamp(8 / fmax(tool_zoom(), .01), .1, 48) : 0;
    bool hit = target_snap(plan(), level_id(), mep_tool_kind(app.variant), &q, tol, key, NULL,
                           origin && !ctrl ? &from : NULL, shift);
    if (!hit && !origin && !ctrl)
        q = snap_position(raw, false, false, keydown('S'), false);
    app.snapped = q;
    app.snap_active = option(app.prefs, "showSnap", true) && (hit || dist(raw, q) > .001);
    app.snap_kind = SNAP_END;
    app.end = q;
    return q;
}
void run_motion(V raw, WPARAM keys) {
    char key[256];
    app.drag_ctrl = (keys & MK_CONTROL) != 0 || keydown(VK_CONTROL);
    app.drag_shift = (keys & MK_SHIFT) != 0 || keydown(VK_SHIFT);
    run_cursor(raw, app.drag_shift, app.drag_ctrl, key);
}
static void build_leg(V q, bool shift, bool ctrl, const char *key) {
    if (!app.sketch || dist(xy(at(app.sketch, 0)), q) < .25)
        return;
    Json *pts = app.sketch;
    app.sketch = NULL;
    append_run_point(pts, q, shift, ctrl, key);
    run_install(pts, true);
    drop(pts);
}
void run_click(V raw, WPARAM keys) {
    bool shift = (keys & MK_SHIFT) != 0 || keydown(VK_SHIFT),
         ctrl = (keys & MK_CONTROL) != 0 || keydown(VK_CONTROL);
    char key[256];
    V q = run_cursor(raw, shift, ctrl, key);
    if (app.sketch)
        build_leg(q, shift, ctrl, key);
    else {
        app.sketch = node(ARRAY);
        append_run_point(app.sketch, q, shift, ctrl, key);
        if (!*key) {
            Json *spec = run_spec(plan(), mep_tool_kind(app.variant), false);
            bool prepend = false;
            Json *r = matching_run(q, spec, &prepend);
            if (r)
                run_anchor(at(app.sketch, 0), r, prepend);
            drop(spec);
        }
        app.start = app.end = app.snapped = xy(at(app.sketch, 0));
    }
    app.typed[0] = 0;
    status();
    redraw();
}
bool run_key(int key) {
    if (!run_drawing() || !app.sketch)
        return false;
    if (key == VK_ESCAPE) {
        cancel_drag();
        status();
        return true;
    }
    if (key == VK_BACK || key == VK_DELETE) {
        if (*app.typed)
            app.typed[strlen(app.typed) - 1] = 0;
        status();
        return true;
    }
    if (key != VK_RETURN)
        return false;
    if (!*app.typed) {
        if (count(app.sketch) > 1)
            return false;
        cancel_drag();
        status();
        return true;
    }
    double len;
    if (read_field_number(app.typed, DISTANCE, units(plan()), &len) && len > 0 && len < 1e7) {
        V a = xy(at(app.sketch, 0)), d = sub(app.end, a);
        double angle = length(d) < 1e-6 ? 0 : atan2(d.y, d.x);
        if (!app.drag_ctrl) {
            if (app.drag_shift)
                angle = floor(angle * 4 / PI + .5) * PI / 4;
            else
                angle = fabs(d.x) >= fabs(d.y) ? d.x < 0 ? PI : 0 : copysign(PI / 2, d.y);
        }
        V b = add(a, mul(v(cos(angle), sin(angle)), len));
        b = v(round(b.x * 1000) / 1000, round(b.y * 1000) / 1000);
        build_leg(b, false, true, NULL);
    }
    app.typed[0] = 0;
    redraw();
    status();
    return true;
}
Json *run_preview(void) {
    if (!run_drawing() || !app.sketch || dist(xy(at(app.sketch, 0)), app.end) < .25)
        return NULL;
    Json *r = run_spec(plan(), mep_tool_kind(app.variant), false), *pts = copy(app.sketch);
    append_run_point(pts, app.end, app.drag_shift, app.drag_ctrl, NULL);
    put(r, "pts", pts);
    setstr(r, "levelId", level_id());
    return r;
}

static double default_rise(Json *r) {
    if (is(r, "elevation", "ceiling")) {
        Json *l = find_id(get(plan(), "levels"), text(r, "levelId"));
        return round(number(l, "height", 96) - (air(r) ? 0 : 12));
    }
    if (is(r, "elevation", "joists"))
        return air(r) ? 0 : 18;
    return round(run_height(plan(), r) + 24);
}
static void reverse_run(Json *r) {
    Json *a = get(r, "pts");
    for (int i = 0, j = count(a) - 1; i < j; i++, j--) {
        Json *x = at(a, i);
        a->child[i] = at(a, j);
        a->child[j] = x;
    }
    const char *keys[][2] = {{"startAt", "endAt"}, {"riseStart", "riseEnd"}};
    for (int k = 0; k < COUNT(keys); k++) {
        const char *u = keys[k][0], *v0 = keys[k][1];
        Json *first = copy(get(r, u));
        assign_property(r, u, copy(get(r, v0)));
        assign_property(r, v0, first);
    }
}
static void run_summary(Json *r, char length0[64], char length2[64], char height[96], char fit[80]) {
    Json *pts = get(r, "pts");
    double total = 0, z = run_height(plan(), r);
    for (int i = 1; i < count(pts); i++)
        total += dist(xy(at(pts, i - 1)), xy(at(pts, i)));
    char above[64];
    plan_length(length0, run_length(plan(), r), plan());
    plan_length(length2, total, plan());
    plan_length(above, fabs(z), plan());
    if (fabs(z) < .05)
        strcpy(height, "At floor level");
    else
        snprintf(height, 96, "%s %s floor", above, z < 0 ? "below" : "above");
    int elbows = run_elbows(r), tees = 0;
    free(junctions(plan(), text(r, "levelId"), r, &tees));
    snprintf(fit, 80, "%d elbow%s, %d tee%s", elbows, elbows == 1 ? "" : "s", tees, tees == 1 ? "" : "s");
}
static void edit_spec(Json *target, bool defaults) {
    Json *draft = copy(target), *materials = node(ARRAY), *list = mep("materials"), *kinds = mep("kinds"),
         *types = node(ARRAY);
    EACH (kinds, i)
        if (is(at(kinds, i), "family", text(run_info(target), "family")))
            push(types, copy(at(kinds, i)));
    EACH (list, i)
        if (compatible(at(list, i), text(draft, "kind")))
            push(materials, copy(at(list, i)));
    setstr(draft, "material", id(run_material(draft)));
    bool duct = air(draft);
    char length0[64], length2[64], height[96], fit[80];
    Setting f[25];
    int n = 0;
    if (!defaults)
        f[n++] = (Setting){L"General", "kind", duct ? L"Duct type" : L"System", CHOICE, 0, 0, 0, NULL, types};
    f[n++] = (Setting){L"General", "size", duct ? L"Round diameter" : L"Nominal size", POSITIVE, 1, .01, 240};
    if (!duct)
        f[n++] = (Setting){L"General", "material", L"Material", CHOICE, 0, 0, 0, NULL, materials};
    if (duct && !is(draft, "kind", "flex-duct")) {
        f[n++] = (Setting){L"General", "shape", L"Duct shape", CHOICE, 0, 0, 0, "round=Round|rect=Rectangular"};
        f[n++] = (Setting){L"General", "ductWidth", L"Rectangular width", POSITIVE, 14, 2, 240};
        f[n++] = (Setting){L"General", "ductHeight", L"Rectangular height", POSITIVE, 8, 2, 240};
    }
    if (is(draft, "kind", "drain"))
        f[n++] = (Setting){L"General", "slope", L"Fall in inches per foot", REAL_VALUE, 0.25, 0, 12};
    f[n++] = (Setting){L"General", "elevation", L"Route", CHOICE,
                       0,          0,           0,        "joists=Floor joists|ceiling=Ceiling|custom=Custom"};
    f[n++] = (Setting){L"General", "z", L"Custom center height", DISTANCE, duct ? 84 : 48, -10000, 10000};
    if (defaults)
        f[n++] = (Setting){L"General", "_reset", L"Restore original defaults", CHECK_BOX};
    else {
        f[n++] = (Setting){L"General", "label", L"Plan label", LABEL};
        double rise = default_rise(draft);
        setbool(draft, "startRise", get(draft, "riseStart") != NULL);
        setbool(draft, "endRise", get(draft, "riseEnd") != NULL);
        f[n++] = (Setting){L"Connections", "startRise", L"Vertical leg at start", CHECK_BOX};
        f[n++] =
            (Setting){L"Connections", "riseStart", L"Start height above floor", DISTANCE, rise, -10000, 10000};
        f[n++] = (Setting){L"Connections", "endRise", L"Vertical leg at end", CHECK_BOX};
        f[n++] = (Setting){L"Connections", "riseEnd", L"End height above floor", DISTANCE, rise, -10000, 10000};
        f[n++] =
            (Setting){L"Connections", "_reverse",
                      is(draft, "kind", "drain") ? L"Reverse flow direction" : L"Reverse direction", CHECK_BOX};
        if (flag(draft, "auto"))
            f[n++] = (Setting){L"Connections", "auto", L"Allow automatic rerouting", CHECK_BOX, 1};
        if (!visiting_specs()) {
            run_summary(target, length0, length2, height, fit);
            f[n++] = (Setting){L"Measurements", "_total", L"Length", READ_FIELD, 0, 0, 0, length0};
            f[n++] = (Setting){L"Measurements", "_plan", L"Plan length", READ_FIELD, 0, 0, 0, length2};
            f[n++] = (Setting){L"Measurements", "_height", L"Centerline", READ_FIELD, 0, 0, 0, height};
            f[n++] = (Setting){L"Measurements", "_fittings", L"Fittings", READ_FIELD, 0, 0, 0, fit};
            if (flag(draft, "auto"))
                f[n++] = (Setting){L"Measurements",
                                   "_origin",
                                   L"Origin",
                                   READ_FIELD,
                                   0,
                                   0,
                                   0,
                                   duct ? "Connect Registers" : "Connect Fixtures"};
        }
    }
    wchar_t title[96];
    wide(title, COUNT(title), text(run_info(draft), "title"));
    Inspector ui = {title, draft, f, n};
    if (inspect_settings(&ui)) {
        if (is(draft, "kind", "drain") && !get(draft, "slope") && !is(target, "kind", "drain"))
            setnum(draft, "slope", .25);
        if (rectangular(draft) && !get(draft, "ductWidth"))
            setnum(draft, "ductWidth", 14);
        if (is(draft, "elevation", "custom") && !get(draft, "z"))
            setnum(draft, "z", duct ? 84 : 48);
        for (int i = 0; i < 2; i++) {
            const char *use = i ? "endRise" : "startRise", *h = i ? "riseEnd" : "riseStart";
            if (!flag(draft, use))
                unset(draft, h);
            else if (!get(draft, h))
                setnum(draft, h, default_rise(draft));
            unset(draft, use);
        }
        clean_spec(draft);
        if (defaults) {
            Json *all = ensure(settings(plan()), "mepDefaults", OBJECT);
            if (flag(draft, "_reset")) {
                unset(all, text(target, "kind"));
                if (!count(all))
                    unset(settings(plan()), "mepDefaults");
            } else {
                clean_defaults(draft, text(target, "kind"));
                put(all, text(target, "kind"), copy(draft));
            }
        } else {
            if (flag(draft, "_reverse"))
                reverse_run(draft);
            unset(draft, "_reverse");
            Json *label = get(draft, "label");
            if (label && label->kind == STRING) {
                char *first = label->value;
                first += strspn(first, " \r\n\t");
                size_t len = strlen(first);
                while (len && strchr(" \r\n\t", first[len - 1]))
                    len--;
                memmove(label->value, first, len);
                label->value[len] = 0;
                if (!len)
                    unset(draft, "label");
            }
            for (int i = count(target) - 1; i >= 0; i--) {
                Json *old = at(target, i);
                if (!get(draft, old->key))
                    remove_at(target, i);
            }
            merge_fields(target, draft);
        }
        changed(true);
    }
    drop(types);
    drop(materials);
    drop(draft);
}
bool mep_specification(Json *o) {
    if (!o || !SAME(entity_group(plan(), o), "mepRuns"))
        return false;
    edit_spec(o, false);
    return true;
}
void mep_defaults_for(const char *kind) {
    if (!find_id(mep("kinds"), kind))
        return;
    Json *r = run_spec(plan(), kind, false);
    edit_spec(r, true);
    drop(r);
}
static void edit_defaults(void) {
    const char *kind = mep_tool_kind(app.variant);
    char key[64];
    snprintf(key, sizeof key, "mep-defaults-%s", *kind ? kind : "cold");
    default_settings(key);
}
typedef struct {
    const char *level, *type, *mat;
    double width, height;
    int index;
} RunGroup;
static int compare_runs(const void *a, const void *b) {
    const RunGroup *x = a, *y = b;
    int c = strcmp(x->level, y->level);
    if (!c)
        c = strcmp(x->type, y->type);
    if (!c)
        c = strcmp(x->mat, y->mat);
    if (!c)
        c = (x->width > y->width) - (x->width < y->width);
    if (!c)
        c = (x->height > y->height) - (x->height < y->height);
    return c;
}
Json *mep_schedule(Json *p, const char *level, bool hvac) {
    const char *columns[] = {"Floor", "System", "Material", "Size", "Runs", "Total length", "Elbows", "Tees"};
    Json *t = report_table(hvac ? "Ducts and Fittings" : "Pipes and Fittings", columns, COUNT(columns), 4);
    Json *runs = get(p, "mepRuns"), *rows = get(t, "rows");
    RunGroup *groups = resize(NULL, (size_t)count(runs) * sizeof(*groups));
    int n = 0;
    EACH (runs, i) {
        Json *r = at(runs, i);
        if ((level && !is(r, "levelId", level)) || air(r) != hvac)
            continue;
        groups[n++] = (RunGroup){text(r, "levelId"),
                                 text(run_info(r), "label"),
                                 text(run_material(r), "label"),
                                 rectangular(r) ? run_width(r) : num(r, "size"),
                                 rectangular(r) ? num(r, "ductHeight") : 0,
                                 i};
    }
    qsort(groups, (size_t)n, sizeof(*groups), compare_runs);
    unsigned char *junction = run_junctions(p, level);
    for (int i = 0; i < n;) {
        if (count(rows) >= 8192) {
            setbool(t, "limited", true);
            break;
        }
        RunGroup g = groups[i];
        double total = 0;
        int elbows = 0, tees = 0, j = i;
        do {
            Json *r = at(runs, groups[j].index);
            total += run_length(p, r);
            elbows += run_elbows(r);
            tees += tee_count(junction[groups[j].index]);
            j++;
        } while (j < n && !compare_runs(&groups[j], &g));
        char size[80], length0[64], qty[32], bend[32], tee[32];
        run_size(at(runs, g.index), units(p) >= MM, size);
        plan_length(length0, total, p);
        snprintf(qty, sizeof qty, "%d", j - i);
        snprintf(bend, sizeof bend, "%d", elbows);
        snprintf(tee, sizeof tee, "%d", tees);
        const char *values[] = {
            text(find_id(get(p, "levels"), g.level), "name"), g.type, g.mat, size, qty, length0, bend, tee};
        Json *row = push(rows, node(ARRAY));
        for (int k = 0; k < COUNT(values); k++)
            push(row, string_value(values[k]));
        i = j;
    }
    free(junction);
    free(groups);
    return t;
}
static bool removable_run(Json *run) {
    return here(run) && flag(run, "auto") && !item_locked(run);
}
bool can_remove_runs(void) {
    Json *runs = get(plan(), "mepRuns");
    EACH (runs, i)
        if (removable_run(at(runs, i)))
            return true;
    return false;
}
bool mep_command(int cmd) {
    if (*mep_tool_kind(cmd)) {
        int base = cmd == DUCT_FLEX || cmd == DUCT_RETURN ? DUCT
                   : cmd == PIPE_GAS || cmd == PIPE_VENT  ? COLD
                                                          : cmd;
        start_sketch(base, cmd, false, finish_run, NULL);
        return true;
    }
    if (cmd < PIPE_CONNECT || cmd > MEP_XRAY)
        return false;
    Json *p = plan();
    if (cmd == MEP_DEFAULTS)
        edit_defaults();
    else if (cmd == PIPE_CONNECT || cmd == DUCT_CONNECT)
        connect_dialog(cmd == DUCT_CONNECT);
    else if (cmd == PIPE_SCHEDULE || cmd == DUCT_SCHEDULE)
        return open_schedule_key(cmd == DUCT_SCHEDULE ? "hvac-schedule" : "plumbing-fixture-schedule");
    else if (cmd == MEP_REMOVE) {
        Json *runs = get(p, "mepRuns");
        if (!can_remove_runs())
            return true;
        select_one(NULL);
        bool keep = false;
        for (int i = count(runs) - 1; i >= 0; i--) {
            Json *run = at(runs, i);
            if (removable_run(run)) {
                clear_entity_bindings(p, run);
                remove_at(runs, i);
            } else if (here(run) && flag(run, "auto"))
                keep = true;
        }
        if (!keep)
            unset(get(p, "mepAuto"), level_id());
        changed(true);
    } else {
        Json *layers = ensure(p, "layers3d", OBJECT);
        if (cmd == MEP_XRAY) {
            app.mep_xray = !app.mep_xray;
            if (app.mep_xray && (!visible(p, "plumbing", true) || !visible(p, "hvac", true))) {
                setbool(layers, "plumbing", true);
                setbool(layers, "hvac", true);
                changed(true);
            }
            app.rebuild = true;
            redraw();
            update_ui();
        } else {
            const char *layer = cmd == DUCT_SHOW ? "hvac" : "plumbing";
            setbool(layers, layer, !visible(p, layer, true));
            changed(true);
        }
    }
    return true;
}
