#include "desktop.h"

/* Ports use object-local coordinates. A double vanity has two distinct drain
   keys, so changing its size or rotation keeps both connections attached. */
static double quarter(double x) {
    return floor(x * 4 + .5) * .25;
}
static V local_point(Json *o, double x, double y) {
    V p = add(xy(o), rotate(v(flag(o, "mirrored") ? -x : x, y), num(o, "rotation")));
    return v(quarter(p.x), quarter(p.y));
}
static Json *add_port(Json *ports, const char *key, const char *type, const char *system, V q, double size,
                      double rise) {
    char name[256];
    format_utf8(name, sizeof name, "%.210s|%.32s", key, type);
    Json *a = push(ports, point(q));
    setstr(a, "id", name);
    setstr(a, "key", key);
    setstr(a, "type", type);
    setstr(a, "system", system);
    setnum(a, "size", size);
    setnum(a, "rise", rise);
    return a;
}
static bool gas_fuel(const char *fuel) {
    char low[96];
    snprintf(low, sizeof low, "%s", fuel);
    CharLowerBuffA(low, (DWORD)strlen(low));
    return strstr(low, "gas") || strstr(low, "propane") || strstr(low, "lp");
}
static Json *mech(Json *o) {
    return get(definition(app.lib, o), "mep");
}
static bool handler(Json *o) {
    return is(o, "catalogId", "mep-gas-furnace") || is(o, "catalogId", "mep-air-handler");
}
Json *mep_ports(Json *p, Json *o) {
    Json *it = definition(app.lib, o), *ports = node(ARRAY);
    if (!it)
        return ports;
    Json *prof = get(it, "fixtureProfile"), *props = get(o, "props"), *gas = get(it, "gasProfile"),
         *meta = get(it, "mep");
    double w = num(o, "width"), d = num(o, "depth") * .5, back = -d + fmin(2, d), z = num(o, "elevation"),
           off = fmin(4, w / 3);
    int units0 = prof ? 1 : 0;
    double center[2] = {0}, drainY = -d + fmin(num(prof, "drainFromBack"), d), ventY = -d - 2;
    if (cabinet_type(o)) {
        Cabinet c = cabinet(p, o);
        Basin b[2];
        int n = cabinet_basins(c, b);
        units0 = 0;
        if (n && !b[0].cooktop) {
            prof = property(app.lib.data, c.vanity ? "items.cab-vanity.fixtureProfile"
                                                   : "items.cab-sink-base.fixtureProfile");
            units0 = c.vanity ? n : 1;
            double rear = b[0].center.y - b[0].d * .5;
            for (int i = 0; i < n; i++) {
                rear = fmin(rear, b[i].center.y - b[i].d * .5);
                center[i] = c.vanity ? b[i].center.x : b[0].faucet.x;
            }
            back = fmax(-d + 2, rear - 4);
            drainY = back + 1;
            ventY = back - 2;
        }
    }
    for (int k = 0; k < units0; k++) {
        char key[224];
        if (units0 > 1)
            format_utf8(key, sizeof key, "%.210s#%d", id(o), k + 1);
        else
            format_utf8(key, sizeof key, "%.210s", id(o));
        double x = center[k], rise = num(prof, "supplyHeight"), size = num(prof, "supplySize");
        if (flag(prof, "hot"))
            add_port(ports, key, "hot", "hot", local_point(o, x - (flag(prof, "cold") ? off : 0), back), size,
                     rise);
        if (flag(prof, "cold"))
            add_port(ports, key, "cold", "cold", local_point(o, x + (flag(prof, "hot") ? off : 0), back), size,
                     rise);
        if (flag(prof, "drain")) {
            V vent = local_point(o, x, ventY);
            Json *drain = add_port(ports, key, "drain", "dwv", local_point(o, x, drainY),
                                   num(prof, "drainSize"), num(prof, "drainHeight"));
            setpt(drain, "vent", vent);
            if (flag(prof, "vented"))
                add_port(ports, key, "vent", "dwv", vent, num(prof, "drainSize") >= 3 ? 2 : 1.5,
                         num(prof, "drainHeight"));
        }
    }
    Json *fuel = get(props, "fuel");
    if (!fuel)
        fuel = property(it, "defaultProps.fuel");
    if (fuel && fuel->kind == STRING ? gas_fuel(str(fuel)) : gas != NULL) {
        double h = fuel ? (is(o, "catalogId", "mep-tankless-water-heater") ? 0 : 12) : num(gas, "height");
        Json *tap = add_port(ports, id(o), "gas", "gas", local_point(o, fmin(w * .25, 6), -d + fmin(2, d)), .5,
                             fmax(h, z));
        if (meta)
            setbool(tap, "equipment", true);
    }
    if (is(meta, "role", "water-heater")) {
        double r = fmin(w * .5, d), top = z + num(o, "height") * .9;
        add_port(ports, id(o), "wh-hot", "hot", local_point(o, r * .62, -r * .2), .75, top);
        add_port(ports, id(o), "wh-cold", "cold", local_point(o, -r * .62, -r * .2), .75, top);
    }
    if (is(meta, "role", "supply-register") || is(meta, "role", "return-grille")) {
        bool supply = is(meta, "role", "supply-register"), wall = is(it, "mount", "wall"),
             high = is(it, "mount", "ceiling");
        Json *l = find_id(get(p, "levels"), text(o, "levelId"));
        double cfm = number(props, "cfm", num(get(it, "defaultProps"), "cfm"));
        if (cfm <= 0)
            cfm = supply ? 100 : 400;
        double size = cfm <= 60 ? 5 : cfm <= 110 ? 6 : cfm <= 160 ? 7 : cfm <= 220 ? 8 : cfm <= 350 ? 10 : 12;
        double h = wall ? z + num(o, "height") * .5 : high ? num(l, "height") : z;
        Json *port = add_port(ports, id(o), supply ? "supply-duct" : "return-duct", "air",
                              wall ? local_point(o, 0, -d) : xy(o), size, h);
        setnum(port, "cfm", cfm);
        setbool(port, "ceiling", high || (wall && h > 48));
    }
    return ports;
}
static Json *level_ports(Json *p, const char *level) {
    Json *objs = get(p, "objects"), *ports = node(ARRAY);
    EACH (objs, i) {
        Json *o = at(objs, i);
        if (!is(o, "levelId", level))
            continue;
        Json *a = mep_ports(p, o);
        EACH (a, j)
            push(ports, at(a, j));
        a->n = 0;
        drop(a);
    }
    return ports;
}
static void follow_ends(Json *p) {
    Json *runs = get(p, "mepRuns"), *objs = get(p, "objects"), *index = NULL;
    EACH (runs, i) {
        Json *r = at(runs, i);
        for (int end = 0; end < 2; end++) {
            const char *field = end ? "endAt" : "startAt", *key = text(r, field);
            if (!*key)
                continue;
            if (!index) {
                index = node(OBJECT);
                EACH (objs, j) {
                    Json *o = at(objs, j), *a = mep_ports(p, o);
                    EACH (a, k) {
                        Json *port = at(a, k);
                        setstr(port, "levelId", text(o, "levelId"));
                        put(index, id(port), port);
                    }
                    a->n = 0;
                    drop(a);
                }
            }
            Json *port = get(index, key), *pts = get(r, "pts");
            if (!port || !is(port, "levelId", text(r, "levelId")) ||
                !is(port, "system", text(run_info(r), "system"))) {
                unset(r, field);
                continue;
            }
            if (dist(xy(port), xy(at(pts, end ? count(pts) - 1 : 0))) > .01)
                run_move_end(r, !end, xy(port));
        }
    }
    drop(index);
}

/* A straight trunk can follow either face of an inside wall. Only the
   inside face of an outside wall is eligible. Compare the two axes using
   the same open-floor, exterior and wall crossing costs as the plan tools. */
typedef struct {
    V a, b, out;
    double half;
    bool exterior;
} RouteWall;
typedef struct {
    double base, half, ext, in;
    int side, n;
    Range1 *segments;
} WallLine;
typedef struct {
    bool vertical;
    int side;
    double base, half;
} Trunk;
typedef struct {
    RouteWall *walls;
    int n, ng[2];
    WallLine *groups[2];
    Json *p, *level, *runs, *ports, *opts;
    unsigned long long budget;
    bool limit;
} Network;
static double axis(V a, bool vertical) {
    return vertical ? a.y : a.x;
}
static V coord(double s, double c, bool vertical) {
    return vertical ? v(c, s) : v(s, c);
}
static int compare_range(const void *a, const void *b) {
    double x = ((const Range1 *)a)->lo, y = ((const Range1 *)b)->lo;
    return (x > y) - (x < y);
}
static int compare_number(const void *a, const void *b) {
    double x = *(const double *)a, y = *(const double *)b;
    return (x > y) - (x < y);
}
static void group_lines(Network *net, bool vertical) {
    WallLine *groups = resize(NULL, ((size_t)net->n + 1) * sizeof *groups);
    int n = 0;
    for (int j = 0; j < net->n; j++) {
        RouteWall w = net->walls[j];
        double len = dist(w.a, w.b);
        if (len < 12 || fabs(axis(sub(w.b, w.a), !vertical)) > len * .02)
            continue;
        double base = floor(axis(add(w.a, w.b), !vertical) + .5) * .5;
        int i = 0;
        while (i < n && groups[i].base != base)
            i++;
        if (i == n)
            groups[n++] = (WallLine){.base = base};
        WallLine *g = groups + i;
        g->half = fmax(g->half, w.half);
        if (w.exterior) {
            g->ext += len;
            double out = axis(w.out, !vertical);
            if (fabs(out) > .5)
                g->side = out > 0 ? 1 : -1;
        } else
            g->in += len;
        double a = axis(w.a, vertical), b = axis(w.b, vertical);
        g->segments = resize(g->segments, ((size_t)g->n + 1) * sizeof(Range1));
        g->segments[g->n++] = (Range1){fmin(a, b), fmax(a, b)};
    }
    for (int i = 0; i < n; i++)
        qsort(groups[i].segments, (size_t)groups[i].n, sizeof(Range1), compare_range);
    net->groups[vertical] = groups;
    net->ng[vertical] = n;
}
static void read_walls(Network *net) {
    Faces f = detect(net->p, id(net->level));
    if (f.limited || f.edges > 8192) {
        net->limit = true;
        free_faces(&f);
        return;
    }
    net->walls = resize(NULL, ((size_t)f.edges + 1) * sizeof *net->walls);
    for (int i = 0; i < f.edges; i++) {
        Stretch e = f.edge[i];
        Json *wall = e.wall;
        if (is(wall, "kind", "invisible") || is(wall, "kind", "divider") || is(wall, "kind", "railing") ||
            is(wall, "kind", "fence"))
            continue;
        V n = perp(unit(sub(e.b, e.a)));
        bool ext = (e.left >= 0) != (e.right >= 0);
        net->walls[net->n++] =
            (RouteWall){e.a, e.b, e.left >= 0 ? mul(n, -1) : n, num(wall, "thickness") * .5, ext};
    }
    free_faces(&f);
    group_lines(net, false);
    group_lines(net, true);
}
static void free_network(Network *net) {
    for (int k = 0; k < 2; k++) {
        for (int i = 0; i < net->ng[k]; i++)
            free(net->groups[k][i].segments);
        free(net->groups[k]);
    }
    free(net->walls);
    drop(net->ports);
    drop(net->runs);
}
static double coverage(WallLine *g, double lo, double hi) {
    double total = 0;
    for (int i = 0; i < g->n && lo < hi; i++) {
        Range1 s = g->segments[i];
        double a = fmax(lo, s.lo), b = fmin(hi, s.hi);
        if (b > a) {
            total += b - a;
            lo = b;
        }
    }
    return total;
}
static int crossings(Network *net, V a, V b) {
    V r = sub(b, a);
    double len = length(r);
    if (len < .5)
        return 0;
    if (net->budget < (unsigned)net->n) {
        net->limit = true;
        return 0;
    }
    net->budget -= (unsigned)net->n;
    int n = 0;
    for (int i = 0; i < net->n; i++) {
        RouteWall w = net->walls[i];
        V d = sub(w.a, a), s = sub(w.b, w.a);
        double det = cross(r, s);
        if (fabs(det) < 1e-9)
            continue;
        double t = cross(d, s) / det, u = cross(d, r) / det, et = .5 / len, eu = .5 / length(s);
        if (t > et && t < 1 - et && u > -eu && u < 1 + eu)
            n++;
    }
    return n;
}
static double trunk_at(Trunk t, double gap, double shift) {
    return t.base + (t.side ? t.side * (t.half + gap) : shift);
}
static Trunk choose_trunk(Network *net, V source, Json **ports, int n, double gap) {
    double best = INFINITY;
    Trunk line = {0};
    double *values = resize(NULL, ((size_t)n + 1) * sizeof *values);
    for (int k = 0; k < 2 && !net->limit; k++) {
        bool vert = k != 0;
        double lo = axis(source, vert), hi = lo;
        values[0] = axis(source, !vert);
        for (int j = 0; j < n; j++) {
            V q = xy(ports[j]);
            values[j + 1] = axis(q, !vert);
            lo = fmin(lo, axis(q, vert));
            hi = fmax(hi, axis(q, vert));
        }
        qsort(values, (size_t)n + 1, sizeof *values, compare_number);
        double median = (values[n / 2] + values[(n + 1) / 2]) * .5;
        for (int i = -1; i < net->ng[k] && !net->limit; i++) {
            WallLine *g = i < 0 ? NULL : net->groups[k] + i;
            double covered = g ? coverage(g, lo, hi) : 0;
            if (g && covered < fmin((hi - lo) * .3, 36))
                continue;
            bool ext = g && g->ext > g->in;
            for (int side = g ? -1 : 0; side <= 1; side += 2) {
                if (ext && side == g->side)
                    continue;
                Trunk t = {vert, side, g ? g->base : median, g ? g->half : 0};
                double c = trunk_at(t, gap, 0);
                double cost = hi - lo + .6 * fmax(0, hi - lo - covered) + (ext ? .15 * covered : 0);
                cost += 24 * crossings(net, coord(lo, c, vert), coord(hi, c, vert));
                for (int j = -1; j < n && cost < best; j++) {
                    V q = j < 0 ? source : xy(ports[j]);
                    cost += fabs(axis(q, !vert) - c) + 24 * crossings(net, q, coord(axis(q, vert), c, vert));
                }
                if (cost < best - 1e-6) {
                    best = cost;
                    line = t;
                }
            }
        }
    }
    free(values);
    return line;
}

typedef struct {
    double *leg, *avoid;
    int n, m, index;
} LegSet;
static bool occupied(LegSet used, double c, double eps, bool only_avoid) {
    for (int i = 0; i < used.m; i++)
        if (fabs(used.avoid[i] - c) < eps)
            return true;
    if (!only_avoid)
        for (int i = 0; i < used.n; i++)
            if (i != used.index && fabs(used.leg[i] - c) < eps)
                return true;
    return false;
}
static double wall_leg(Network *net, V a, V b, bool vert, double gap, LegSet used) {
    double start = axis(a, vert), end = axis(b, vert), lo = fmin(start, end), hi = fmax(start, end),
           span = hi - lo;
    double original = axis(a, !vert), choice = original;
    if (span < 96)
        return original;
    double best = .6 * span + 24 * crossings(net, a, b);
    for (int j = 0; j < net->ng[vert] && !net->limit; j++) {
        WallLine *g = net->groups[vert] + j;
        double covered = coverage(g, lo, hi);
        if (covered < span * .5)
            continue;
        bool ext = g->ext > g->in;
        for (int side = -1; side <= 1; side += 2) {
            if (ext && side == g->side)
                continue;
            double c = quarter(g->base + side * (g->half + gap));
            for (int i = 0; i < 3 && occupied(used, c, 2.5, false); i++)
                c += side * 3;
            if (occupied(used, c, 2.5, false))
                continue;
            double jog = fabs(c - original);
            if (jog < .5 || jog > fmax(48, span * .25))
                continue;
            V u = coord(start, c, vert), v0 = coord(end, c, vert);
            double cost = 2 * jog + .6 * (span - covered) + (ext ? .15 * covered : 0) +
                          24 * (crossings(net, a, u) + crossings(net, u, v0) + crossings(net, v0, b));
            if (cost < best - 1e-6) {
                best = cost;
                choice = c;
            }
        }
    }
    return choice;
}
typedef struct {
    const char *kind, *route;
    double gap, shift, size, rise, width;
    bool drain, avoid_inlet;
    V inlet;
} Service;
static void lay(Network *net, Service spec, const V *q, int n, Json *branch, bool feed) {
    Json *pts = node(ARRAY);
    for (int i = 0; i < n; i++)
        push(pts, point(q[spec.drain ? n - i - 1 : i]));
    Json *r = new_run(net->runs, id(net->level), spec.kind, pts, true);
    drop(pts);
    if (!r)
        return;
    setstr(r, "elevation", spec.route);
    setnum(r, "size", branch ? num(branch, "size") : spec.size);
    if (spec.drain)
        setnum(r, "slope", .25);
    if (spec.width > 0) {
        setstr(r, "shape", branch ? "round" : "rect");
        if (!branch) {
            setnum(r, "ductWidth", spec.width);
            setnum(r, "ductHeight", 8);
        } else {
            unset(r, "ductWidth");
            unset(r, "ductHeight");
        }
    }
    double h = branch ? num(branch, "rise") : spec.rise;
    if ((branch || feed) && isfinite(h))
        setnum(r, (branch != NULL) != spec.drain ? "riseEnd" : "riseStart", h);
}
static bool clear_header(Json **ports, int n, bool vert, double at0) {
    for (int i = 0; i < n; i++)
        if (fabs(axis(xy(ports[i]), !vert) - at0) < 1)
            return false;
    return true;
}
static bool crosses_inlet(V *q, int n, V inlet) {
    for (int i = 1; i < n; i++) {
        V near0 = closest(inlet, q[i - 1], q[i]);
        if (dist(near0, q[0]) > .01 && dist(near0, inlet) < .75)
            return true;
    }
    return false;
}
static void route_lines(Network *net, Service spec, V source, Json **ports, int n, Trunk line, double *output,
                        double *avoid, int other) {
    if (!n || net->limit)
        return;
    bool vert = line.vertical;
    double c = quarter(trunk_at(line, spec.gap, spec.shift));
    int away = line.side ? line.side : spec.shift < 0 ? -1 : 1;
    for (int step = 0; step < 400; step++)
        if (clear_header(ports, n, vert, c + step * away)) {
            c += step * away;
            break;
        }
    double *legs = resize(NULL, (size_t)n * sizeof *legs);
    double low = INFINITY, high = -INFINITY;
    for (int i = 0; i < n; i++) {
        legs[i] = axis(xy(ports[i]), vert);
        low = fmin(low, legs[i]);
        high = fmax(high, legs[i]);
    }
    V start = source;
    double entry = 0, lo = 0, hi = 0;
    V main_path[5];
    int m = 0;
    for (int attempt = 0; attempt < 2; attempt++) {
        entry = wall_leg(net, start, coord(axis(start, vert), c, vert), !vert, spec.gap, (LegSet){0});
        hi = fmax(high, entry);
        lo = fmin(low, entry);
        bool to_high = hi - entry >= entry - lo;
        m = 0;
        if (attempt)
            main_path[m++] = source;
        main_path[m++] = start;
        main_path[m++] = coord(entry, axis(start, !vert), vert);
        main_path[m++] = coord(entry, c, vert);
        main_path[m++] = coord(to_high ? hi : lo, c, vert);
        if (!spec.avoid_inlet || !crosses_inlet(main_path, m, spec.inlet))
            break;
        start = coord(axis(source, vert), axis(source, !vert) + (axis(source, !vert) - c < 0 ? -4 : 4), vert);
    }
    lay(net, spec, main_path, m, NULL, true);
    double second = hi - entry >= entry - lo ? lo : hi;
    if (fabs(second - entry) > .5) {
        V path[] = {coord(entry, c, vert), coord(second, c, vert)};
        lay(net, spec, path, 2, NULL, false);
    }
    for (int i = 0; i < n && !net->limit; i++) {
        V target = xy(ports[i]);
        double s = legs[i];
        LegSet used = {legs, avoid, n, other, i};
        double k = wall_leg(net, coord(s, c, vert), target, !vert, spec.gap, used);
        if (k == s && occupied(used, s, 1, true)) {
            double offsets[] = {3, -3, 6, -6};
            for (int j = 0; j < COUNT(offsets); j++)
                if (!occupied(used, s + offsets[j], 1.5, false)) {
                    k = s + offsets[j];
                    break;
                }
        }
        V path[] = {coord(clamp(k, lo, hi), c, vert), coord(k, c, vert), coord(k, axis(target, !vert), vert),
                    target};
        lay(net, spec, path, 4, ports[i], false);
        legs[i] = k;
        if (output)
            output[i] = k;
    }
    free(legs);
}
static Json *near_unit(Network *net, const char *kind) {
    Json *levels = get(net->p, "levels"), *objs = get(net->p, "objects");
    int floor0 = 0;
    EACH (levels, i)
        if (at(levels, i) == net->level)
            floor0 = i;
    for (int k = 0; k < count(levels); k++) {
        Json *l = at(levels, k <= floor0 ? floor0 - k : k);
        EACH (objs, i) {
            Json *o = at(objs, i);
            if (!is(o, "levelId", id(l)))
                continue;
            if (SAME(kind, "air")      ? handler(o)
                : SAME(kind, "heater") ? is(mech(o), "role", "water-heater")
                                       : is(o, "catalogId", kind))
                return o;
        }
    }
    return NULL;
}
static double height_at(Network *net, Json *o, double h) {
    Json *l = find_id(get(net->p, "levels"), text(o, "levelId"));
    return num(l, "elevation") - num(net->level, "elevation") + num(o, "elevation") + h;
}
static int select_ports(Network *net, const char *kind, Json **out) {
    int n = 0;
    EACH (net->ports, i)
        if (is(at(net->ports, i), "type", kind))
            out[n++] = at(net->ports, i);
    return n;
}
static void water_supply(Network *net, const char *route, Json **ports) {
    Json *heater = near_unit(net, "heater"), *valve = near_unit(net, "mep-main-shutoff");
    if (!heater && !valve)
        return;
    int nh = heater ? select_ports(net, "hot", ports) : 0, nc = select_ports(net, "cold", ports + nh);
    double radius = fmin(num(heater, "width"), num(heater, "depth")) * .5;
    V hot = local_point(heater, radius * .62, -radius * .2),
      cold = local_point(heater, -radius * .62, -radius * .2);
    double top = height_at(net, heater, num(heater, "height") * .9);
    Json *inlet = NULL;
    if (heater && valve) {
        inlet = point(cold);
        setnum(inlet, "rise", top);
        setnum(inlet, "size", .75);
        ports[nh + nc++] = inlet;
    }
    if (nh + nc) {
        Trunk t = choose_trunk(net, xy(heater ? heater : valve), ports, nh + nc, 6);
        double *legs = nh ? resize(NULL, (size_t)nh * sizeof *legs) : NULL;
        Service warm = {"hot", route, 3, -3, .75, top, 0, false, true, cold};
        route_lines(net, warm, hot, ports, nh, t, legs, NULL, 0);
        double h = valve ? height_at(net, valve, num(valve, "height") * .5) : top;
        Service cool = {"cold", route, 6, 3, .75, h};
        route_lines(net, cool, valve ? xy(valve) : cold, ports + nh, nc, t, NULL, legs, nh);
        free(legs);
    }
    drop(inlet);
}
static void drainage(Network *net, Json **ports) {
    int n = select_ports(net, "drain", ports);
    if (!n)
        return;
    double main_size = 2;
    V center = {0};
    for (int i = 0; i < n; i++) {
        center = add(center, xy(ports[i]));
        main_size = fmax(main_size, num(ports[i], "size"));
    }
    center = mul(center, 1. / n);
    Json *unit0 = NULL;
    for (int i = 0; i < n; i++) {
        Json *q = ports[i];
        if (is(q, "key", text(net->opts, "stack"))) {
            unit0 = q;
            break;
        }
        if (!unit0 || num(q, "size") > num(unit0, "size") ||
            (num(q, "size") == num(unit0, "size") && dist(xy(q), center) < dist(xy(unit0), center)))
            unit0 = q;
    }
    V stack = pt(unit0, "vent");
    Trunk t = choose_trunk(net, stack, ports, n, 13);
    Service drain = {"drain", "joists", 13, -9, main_size, -num(net->level, "floorThickness") - 12, 0, true};
    route_lines(net, drain, stack, ports, n, t, NULL, NULL, 0);
    if (!option(net->opts, "vents", true))
        return;
    int nv = select_ports(net, "vent", ports);
    n = 0;
    for (int i = 0; i < nv; i++) {
        V q = xy(ports[i]);
        if (dist(q, stack) < .5)
            continue;
        int j = 0;
        while (j < n && dist(q, xy(ports[j])) > .01)
            j++;
        if (j == n)
            ports[n++] = ports[i];
    }
    if (!n)
        return;
    Json *levels = get(net->p, "levels"), *above = NULL;
    EACH (levels, i)
        if (at(levels, i) == net->level)
            above = at(levels, i + 1);
    double h = above ? num(above, "elevation") - num(net->level, "elevation") + num(above, "height")
                     : num(net->level, "height") + 48;
    Service vent = {"vent", "ceiling", 17, -14, 2, h};
    t = choose_trunk(net, stack, ports, n, 17);
    route_lines(net, vent, stack, ports, n, t, NULL, NULL, 0);
}
static void gas_supply(Network *net, const char *route, Json **ports) {
    int n = select_ports(net, "gas", ports);
    if (!n)
        return;
    Json *meter = near_unit(net, "mep-gas-meter");
    V source = xy(meter);
    double rise = NAN;
    if (meter)
        rise = height_at(net, meter, num(meter, "height") * .5);
    else {
        V port = xy(ports[0]);
        for (int i = 0; i < n; i++)
            if (flag(ports[i], "equipment")) {
                port = xy(ports[i]);
                break;
            }
        source = port;
        double best = INFINITY;
        for (int j = 0; j < net->n; j++) {
            RouteWall w = net->walls[j];
            if (!w.exterior)
                continue;
            V ab = sub(w.b, w.a);
            double t = clamp(dot(sub(port, w.a), ab) / fmax(dot(ab, ab), 1e-9), .1, .9);
            V q = sub(add(w.a, mul(ab, t)), mul(w.out, w.half + 2));
            if (dist(q, port) < best) {
                best = dist(q, port);
                source = v(quarter(q.x), quarter(q.y));
            }
        }
    }
    Trunk t = choose_trunk(net, source, ports, n, 9);
    Service gas = {"gas", route, 9, 8, n > 4 ? 1 : .75, rise};
    route_lines(net, gas, source, ports, n, t, NULL, NULL, 0);
}
static void ventilation(Network *net, Json **ports) {
    Json *unit0 = near_unit(net, "air");
    if (!unit0)
        return;
    int supply = option(net->opts, "supply", true) ? select_ports(net, "supply-duct", ports) : 0;
    int returns = option(net->opts, "returns", true) ? select_ports(net, "return-duct", ports + supply) : 0;
    int high = 0;
    for (int i = 0; i < supply + returns; i++)
        if (flag(ports[i], "ceiling"))
            high++;
    const char *route = text(net->opts, "route");
    if (!SAME(route, "joists") && !SAME(route, "ceiling"))
        route = high * 2 >= supply + returns ? "ceiling" : "joists";
    for (int k = 0; k < 2; k++) {
        Json **all = k ? ports + supply : ports;
        int n = k ? returns : supply;
        if (!n)
            continue;
        int side = k ? 1 : -1;
        double total = 0;
        for (int i = 0; i < n; i++)
            total += num(all[i], "cfm");
        double w = clamp(ceil((8 + total / 60) * .5) * 2, 10, 30), h = num(unit0, "height");
        V source = local_point(unit0, 0, side * num(unit0, "depth") * .25);
        double rise = height_at(net, unit0, k ? fmin(12, h * .25) : h);
        Service spec = {k ? "return-duct" : "supply-duct", route, w * .5 + 3, side * (w * .5 + 6), 8, rise, w};
        Trunk t = choose_trunk(net, source, all, n, spec.gap);
        route_lines(net, spec, source, all, n, t, NULL, NULL, 0);
    }
}

static void signature(Json *p, const char *level, bool hvac, char out[32]) {
    Json *levels = get(p, "levels"), *walls = get(p, "walls"), *objects = get(p, "objects");
    uint64_t h = 0;
    const char *dims[] = {"id", "elevation", "height", "floorThickness"};
    EACH (levels, i)
        for (int j = 0; j < COUNT(dims); j++)
            h = json_stamp(h, get(at(levels, i), dims[j]));
    const char *wall_fields[] = {"id", "a", "b", "thickness", "kind"};
    EACH (walls, i)
        if (is(at(walls, i), "levelId", level))
            for (int j = 0; j < COUNT(wall_fields); j++)
                h = json_stamp(h, get(at(walls, i), wall_fields[j]));
    const char *fields[] = {"id",    "catalogId", "levelId", "x",         "y",        "rotation",
                            "width", "depth",     "height",  "elevation", "mirrored", "props"};
    EACH (objects, i) {
        Json *o = at(objects, i), *meta = mech(o);
        bool local = is(o, "levelId", level);
        if (hvac) {
            if (!handler(o) &&
                (!local || (!is(meta, "role", "supply-register") && !is(meta, "role", "return-grille"))))
                continue;
        } else if (!is(meta, "role", "water-heater") && !is(o, "catalogId", "mep-main-shutoff") &&
                   !is(o, "catalogId", "mep-gas-meter")) {
            if (!local)
                continue;
            Json *it = definition(app.lib, o);
            if (!get(it, "fixtureProfile") && !get(it, "gasProfile") && !get(get(it, "defaultProps"), "fuel") &&
                !get(get(o, "props"), "fuel") && !cabinet_type(o))
                continue;
        }
        for (int j = 0; j < COUNT(fields); j++)
            h = json_stamp(h, get(o, fields[j]));
    }
    snprintf(out, 32, "c-%016llx", (unsigned long long)h);
}
static Json *generate(Json *p, const char *level, bool hvac, Json *opts) {
    Json *l = find_id(get(p, "levels"), level);
    if (!l)
        return NULL;
    Network net = {.p = p,
                   .level = l,
                   .ports = level_ports(p, level),
                   .opts = opts,
                   .runs = node(OBJECT),
                   .budget = 30000000};
    if (count(net.ports) > 4096) {
        free_network(&net);
        return NULL;
    }
    push(put(net.runs, "levels", node(ARRAY)), copy(l));
    Json *a = put(net.runs, "mepRuns", node(ARRAY));
    Json **ports = resize(NULL, ((size_t)count(net.ports) + 1) * sizeof *ports);
    read_walls(&net);
    if (!net.limit) {
        if (hvac)
            ventilation(&net, ports);
        else {
            const char *route = is(opts, "route", "ceiling") ? "ceiling" : "joists";
            if (option(opts, "supply", true))
                water_supply(&net, route, ports);
            if (option(opts, "drains", true))
                drainage(&net, ports);
            if (option(opts, "gas", true))
                gas_supply(&net, route, ports);
        }
    }
    Json *out = NULL;
    if (!net.limit) {
        out = node(ARRAY);
        EACH (a, i)
            push(out, at(a, i));
        a->n = 0;
    }
    free(ports);
    free_network(&net);
    return out;
}
static bool mine(Json *r, const char *level, bool hvac) {
    return flag(r, "auto") && is(r, "levelId", level) && is(run_info(r), "family", hvac ? "duct" : "pipe");
}
static void install_runs(Json *p, const char *level, bool hvac, Json *runs, bool replace) {
    Json *list = ensure(p, "mepRuns", ARRAY);
    if (replace)
        for (int i = count(list) - 1; i >= 0; i--)
            if (mine(at(list, i), level, hvac)) {
                clear_entity_bindings(p, at(list, i));
                remove_at(list, i);
            }
    EACH (runs, i)
        push(list, at(runs, i));
    runs->n = 0;
    drop(runs);
}
static void accept_routes(Json *p, const char *level, bool hvac, Json *opts, Json *runs) {
    Json *config = copy(opts);
    if (!config)
        config = node(OBJECT);
    install_runs(p, level, hvac, runs, option(config, "replace", true));
    Json *all = ensure(p, "mepAuto", OBJECT), *state = ensure(all, level, OBJECT);
    Json *entry = put(state, hvac ? "hvac" : "plumbing", node(OBJECT));
    char sig[32];
    signature(p, level, hvac, sig);
    put(entry, "opts", config);
    setstr(entry, "sig", sig);
}
bool connect_system(Json *p, const char *level, bool hvac, Json *opts) {
    Json *runs = generate(p, level, hvac, opts);
    if (!count(runs)) {
        drop(runs);
        return false;
    }
    accept_routes(p, level, hvac, opts, runs);
    return true;
}
void follow_systems(Json *p, bool migration) {
    Json *all = get(p, "mepAuto"), *runs = get(p, "mepRuns");
    if (all && all->kind != OBJECT) {
        unset(p, "mepAuto");
        all = NULL;
    }
    for (int i = count(all) - 1; i >= 0; i--) {
        Json *state = at(all, i);
        const char *level = state->key;
        if (state->kind != OBJECT || !find_id(get(p, "levels"), level)) {
            remove_at(all, i);
            continue;
        }
        for (int j = 0; j < 2; j++) {
            bool hvac = j != 0;
            const char *family = hvac ? "hvac" : "plumbing";
            Json *entry = get(state, family);
            if (!entry)
                continue;
            bool has = false;
            EACH (runs, k)
                if (mine(at(runs, k), level, hvac)) {
                    has = true;
                    break;
                }
            if (!has || entry->kind != OBJECT) {
                unset(state, family);
                continue;
            }
            char sig[32];
            signature(p, level, hvac, sig);
            if (is(entry, "sig", sig))
                continue;
            /* Imported projects keep the saved paths. Only a later layout
               edit should cause a fresh route and replace automatic paths. */
            if (!migration) {
                Json *fresh = generate(p, level, hvac, get(entry, "opts"));
                if (!fresh)
                    continue;
                bool clear = !count(fresh);
                install_runs(p, level, hvac, fresh, true);
                if (clear) {
                    unset(state, family);
                    continue;
                }
            }
            setstr(entry, "sig", sig);
        }
        if (!count(state))
            remove_at(all, i);
    }
    if (all && !count(all))
        unset(p, "mepAuto");
    follow_ends(p);
    for (int i = count(runs) - 1; i >= 0; i--)
        if (count(get(at(runs, i), "pts")) < 2) {
            clear_entity_bindings(p, at(runs, i));
            remove_at(runs, i);
        }
}
typedef struct {
    Json *options, *runs;
    uint64_t stamp;
    int supply, returns, drains, gas, existing;
    bool hvac, equipment, valve, meter, ready;
} RouteDialog;
static void update_route(RouteDialog *d, Json *opts) {
    uint64_t stamp = 0;
    const char *keys[] = {"supply", "returns", "drains", "vents", "gas", "stack", "route"};
    for (int i = 0; i < COUNT(keys); i++)
        stamp = json_stamp(stamp, get(opts, keys[i]));
    if (!d->ready || stamp != d->stamp) {
        d->ready = true;
        d->stamp = stamp;
        drop(d->runs);
        d->runs = generate(plan(), level_id(), d->hvac, opts);
    }
}
static void route_fields(HWND h, Json *changes, void *context) {
    RouteDialog *d = context;
    bool supply = option(changes, "supply", flag(d->options, "supply"));
    bool returns = option(changes, "returns", flag(d->options, "returns"));
    bool drains = option(changes, "drains", flag(d->options, "drains"));
    bool gas = option(changes, "gas", flag(d->options, "gas"));
    enable_inspector_field(h, "supply", d->supply > 0);
    enable_inspector_field(h, "returns", d->returns > 0);
    enable_inspector_field(h, "drains", d->drains > 0);
    enable_inspector_field(h, "stack", d->drains > 0 && drains);
    enable_inspector_field(h, "vents", d->drains > 0 && drains);
    enable_inspector_field(h, "gas", d->gas > 0);
    enable_inspector_field(h, "route", (supply && d->supply) || (returns && d->returns) || (gas && d->gas));
    enable_inspector_field(h, "replace", d->existing > 0);
}
static const wchar_t *route_issue(RouteDialog *d, Json *options) {
    if (!d->runs)
        return L"This floor is too complex for automatic routing. Try a smaller floor or draw the runs "
               L"manually.";
    if (d->hvac && !d->equipment)
        return L"Place a furnace or air handler from Mechanical > HVAC before connecting the registers.";
    if (!count(d->runs)) {
        if (!d->hvac && d->supply && flag(options, "supply") && !d->equipment && !d->valve)
            return L"Place a water heater or main shutoff valve for the supply lines.";
        return L"No routes to draw. Choose a system that has fixtures on this floor.";
    }
    return NULL;
}
static void route_diagram(HDC dc, RECT r, Json *opts, void *context) {
    RouteDialog *d = context;
    update_route(d, opts);
    int save = SaveDC(dc);
    theme_fill(dc, &r, ui_palette.field);
    SetBkMode(dc, TRANSPARENT);
    SetTextColor(dc, ui_palette.text);
    const wchar_t *error = route_issue(d, opts);
    if (error) {
        InflateRect(&r, -10, -10);
        DrawTextW(dc, error, -1, &r, DT_CENTER | DT_NOPREFIX | DT_WORDBREAK);
    } else {
        const char *kinds[] = {"hot", "cold", "drain", "vent", "gas", "supply-duct", "return-duct"};
        const wchar_t *labels[] = {L"Hot water", L"Cold water", L"Drains", L"Vents",
                                   L"Gas",       L"Supply",     L"Return"};
        double length0[COUNT(kinds)] = {0};
        EACH (d->runs, i) {
            Json *run = at(d->runs, i);
            for (int j = 0; j < COUNT(kinds); j++)
                if (is(run, "kind", kinds[j])) {
                    length0[j] += site_path_length(get(run, "pts"), false);
                    break;
                }
        }
        wchar_t lines[768];
        swprintf(lines, COUNT(lines), L"%d proposed runs", count(d->runs));
        if (d->existing) {
            size_t n = wcslen(lines);
            swprintf(lines + n, COUNT(lines) - n, L" (%ls %d existing)",
                     flag(opts, "replace") ? L"replace" : L"keep", d->existing);
        }
        for (int i = 0; i < COUNT(kinds); i++)
            if (length0[i] > 0) {
                char size[64];
                wchar_t text0[64];
                plan_length(size, length0[i], plan());
                wide(text0, COUNT(text0), size);
                size_t n = wcslen(lines);
                swprintf(lines + n, COUNT(lines) - n, L"\n%ls   %ls", labels[i], text0);
            }
        if (!d->hvac && d->supply && flag(opts, "supply") && !d->equipment)
            wcscat(lines,
                   d->valve ? L"\nNo heater. Cold water only." : L"\nNo heater or valve. Supply omitted.");
        if (d->gas && flag(opts, "gas") && !d->meter)
            wcscat(lines, L"\nGas enters at the nearest outside wall.");
        RECT note = r;
        InflateRect(&note, -6, -6);
        int h = DrawTextW(dc, lines, -1, &note, DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX);
        note.top = max(r.top + 3, r.bottom - 6 - h);
        note.right = r.right - 6;
        note.bottom = r.bottom - 6;
        DrawTextW(dc, lines, -1, &note, DT_CENTER | DT_WORDBREAK | DT_NOPREFIX);
        r.bottom = note.top - 6;
        draw_run_example(dc, r, d->runs);
    }
    RestoreDC(dc, save);
}
static void route_unit_name(char out[240], Json *unit, const char *fallback) {
    if (!unit)
        snprintf(out, 240, "%s", fallback);
    else {
        Json *floor0 = find_id(get(plan(), "levels"), text(unit, "levelId"));
        format_utf8(out, 240, "%.145s (%.80s)", text(definition(app.lib, unit), "name"), text(floor0, "name"));
    }
}
static void route_port_info(RouteDialog *d, Json *stacks) {
    Json *objects = get(plan(), "objects");
    EACH (objects, i) {
        Json *o = at(objects, i);
        if (!here(o))
            continue;
        Json *ports = mep_ports(plan(), o);
        const char *previous = NULL;
        EACH (ports, j) {
            Json *tap = at(ports, j);
            if (d->hvac) {
                if (is(tap, "type", "supply-duct"))
                    d->supply++;
                if (is(tap, "type", "return-duct"))
                    d->returns++;
                continue;
            }
            if (is(tap, "type", "gas"))
                d->gas++;
            if (is(tap, "type", "cold") || is(tap, "type", "hot")) {
                const char *key = text(tap, "key");
                if (!previous || !SAME(previous, key))
                    d->supply++;
                previous = key;
            }
            if (!is(tap, "type", "drain"))
                continue;
            char title[360], x[64], y[64];
            plan_length(x, num(tap, "x"), plan());
            plan_length(y, num(tap, "y"), plan());
            format_utf8(title, sizeof title, "%.180s #%d (%s, %s)", text(definition(app.lib, o), "name"),
                        ++d->drains, x, y);
            setstr(list_row(stacks, title, NULL), "id", text(tap, "key"));
        }
        drop(ports);
    }
    Json *runs = get(plan(), "mepRuns");
    EACH (runs, i)
        if (mine(at(runs, i), level_id(), d->hvac))
            d->existing++;
}
void connect_dialog(bool hvac) {
    Json *p = plan(), *last = property(get(get(p, "mepAuto"), level_id()), hvac ? "hvac" : "plumbing");
    Json *opts = node(OBJECT), *stacks = node(ARRAY);
    setstr(list_row(stacks, "Automatic (largest drain)", NULL), "id", "auto");
    RouteDialog d = {.options = opts, .hvac = hvac};
    route_port_info(&d, stacks);
    if (!d.supply && !d.returns && !d.drains && !d.gas) {
        native_prompt(app.main,
                      hvac ? L"No registers on this floor. Place a supply register or return grille and a "
                             L"furnace or air handler first."
                           : L"No fixtures on this floor. Place plumbing fixtures or gas appliances first.",
                      hvac ? L"Connect Registers" : L"Connect Fixtures", MB_OK | MB_ICONINFORMATION);
        drop(stacks);
        drop(opts);
        return;
    }
    Network net = {.p = p, .level = floor_data()};
    Json *unit = near_unit(&net, hvac ? "air" : "heater");
    d.equipment = unit != NULL;
    d.valve = !hvac && near_unit(&net, "mep-main-shutoff");
    d.meter = !hvac && near_unit(&net, "mep-gas-meter");
    char equipment[240], devices[112];
    route_unit_name(equipment, unit,
                    hvac      ? "No furnace or air handler"
                    : d.valve ? "Main shutoff only"
                              : "No water heater");
    if (hvac)
        snprintf(devices, sizeof devices, "%d supply, %d return", d.supply, d.returns);
    else
        snprintf(devices, sizeof devices, "%d supply, %d drain, %d gas", d.supply, d.drains, d.gas);
    setbool(opts, "supply", true);
    setbool(opts, "replace", true);
    setstr(opts, "route", hvac ? "auto" : "joists");
    if (hvac)
        setbool(opts, "returns", true);
    else {
        setbool(opts, "drains", true);
        setbool(opts, "gas", d.gas > 0);
        setbool(opts, "vents", true);
        setstr(opts, "stack", "auto");
    }
    merge_fields(opts, get(last, "opts"));
    if (!hvac && !find_id(stacks, text(opts, "stack")))
        setstr(opts, "stack", "auto");
    if (!d.existing)
        setbool(opts, "replace", true);
    Setting f[9];
    int n = 0;
    f[n++] = (Setting){L"Connections", "_devices", hvac ? L"Registers" : L"Connections", READ_FIELD, 0, 0, 0,
                       devices};
    f[n++] = (Setting){L"Connections", "_equipment", hvac ? L"Equipment" : L"Water heater", READ_FIELD, 0, 0, 0,
                       equipment};
    f[n++] = (Setting){L"Connections", "supply", hvac ? L"Supply ducts" : L"Hot and cold water", CHECK_BOX, 1};
    if (hvac)
        f[n++] = (Setting){L"Connections", "returns", L"Return ducts", CHECK_BOX, 1};
    else {
        f[n++] = (Setting){L"Connections", "drains", L"Drain and waste lines", CHECK_BOX, 1};
        f[n++] = (Setting){L"Connections", "vents", L"Vents to main stack", CHECK_BOX, 1};
        f[n++] = (Setting){L"Connections", "stack", L"Main stack", CHOICE, 0, 0, 0, NULL, stacks};
        f[n++] = (Setting){L"Connections", "gas", d.meter ? L"Gas from the meter" : L"Gas from outside wall",
                           CHECK_BOX, 1};
    }
    f[n++] = (Setting){L"Connections",
                       "route",
                       hvac ? L"Trunks" : L"Supply and gas runs",
                       CHOICE,
                       0,
                       0,
                       0,
                       hvac ? "auto=Automatic|joists=Floor joists|ceiling=Ceiling"
                            : "joists=Floor joists|ceiling=Ceiling"};
    f[n++] = (Setting){L"Connections", "replace", L"Replace automatic runs", CHECK_BOX, 1};
    wchar_t title[384], floor_name[256];
    wide(floor_name, COUNT(floor_name), text(floor_data(), "name"));
    swprintf(title, COUNT(title), L"%ls (%ls)", hvac ? L"Connect Registers" : L"Connect Fixtures", floor_name);
    Inspector ui = {title, opts, f, n, .diagram = route_diagram, .context = &d, .on_edit = route_fields};
    if (inspect_settings(&ui)) {
        update_route(&d, opts);
        const wchar_t *issue = route_issue(&d, opts);
        if (issue)
            notice(issue);
        else {
            int built = count(d.runs);
            select_one(NULL);
            accept_routes(p, level_id(), hvac, opts, d.runs);
            d.runs = NULL;
            changed(true);
            if (app.status) {
                wchar_t status0[128];
                swprintf(status0, COUNT(status0), L"Added %d %ls runs on this floor.", built,
                         hvac ? L"duct" : L"pipe");
                SetWindowTextW(app.status, status0);
            }
        }
    }
    drop(d.runs);
    drop(stacks);
    drop(opts);
}
