#include "desktop.h"

typedef struct {
    Scene *s;
    Cabinet c;
    double base;
    uint32_t box, door, pull, glass, steel;
} Casework;
typedef struct {
    V a, u, n;
    double width, lo, hi;
} Panel;
static V3 lift(V v0, double z) {
    return (V3){v0.x, z, v0.y};
}
static uint32_t finish0(Scene *s, Json *o, const char *slot, uint32_t fallback) {
    return surface_finish(s, o, slot, cabinet_material(s->plan, o, slot), fallback);
}
static double measure(Casework *m, const char *key, double fallback) {
    Json *val = cabinet_setting(m->s->plan, m->c.owner, key);
    return val && val->kind == NUMBER ? val->number : fallback;
}
static bool feature(Casework *m, const char *key) {
    Json *val = cabinet_setting(m->s->plan, m->c.owner, key);
    return val && val->kind == J_BOOL && val->number != 0;
}
static V face_xy(Panel p, double x, double y) {
    return add(p.a, add(mul(p.u, x), mul(p.n, y)));
}
static void panel_box(Scene *s, Panel p, double x0, double x1, double y0, double y1, double lo, double hi,
                      uint32_t rgb) {
    if (x1 - x0 < .001 || y1 - y0 < .001 || hi - lo < .001)
        return;
    V q[] = {face_xy(p, x0, y0), face_xy(p, x1, y0), face_xy(p, x1, y1), face_xy(p, x0, y1)};
    model_block(s, q, lo, hi, rgb);
}
static void surround(Scene *s, Panel p, double rail, double back, double front, uint32_t rgb) {
    panel_box(s, p, 0, rail, back, front, p.lo, p.hi, rgb);
    panel_box(s, p, p.width - rail, p.width, back, front, p.lo, p.hi, rgb);
    panel_box(s, p, rail, p.width - rail, back, front, p.lo, p.lo + rail, rgb);
    panel_box(s, p, rail, p.width - rail, back, front, p.hi - rail, p.hi, rgb);
}
static void handle(Casework *m, Panel p, CabinetFace face, bool oven) {
    const char *key = oven ? "bar" : str(cabinet_setting(m->s->plan, m->c.owner, "hardware"));
    if (SAME(key, "none") || p.width < 1 || p.hi - p.lo < 1)
        return;
    bool door = SAME(face.kind, "door");
    double off = fmin(1.5, p.width * .25), side = door ? (face.left ? p.width - off : off) : p.width * .5;
    double t = fmin(3.75, (p.hi - p.lo) * .5), h = door   ? (face.low_pull ? p.lo + t : p.hi - t)
                                                   : oven ? p.hi - 2.5
                                                          : (p.lo + p.hi) * .5;
    V center = face_xy(p, side, 1.25);
    if (SAME(key, "knob") || (door && SAME(key, "cup"))) {
        cylinder_model(m->s, lift(face_xy(p, side, .65), h), lift(center, h), .2, .25, 8, m->pull);
        cylinder_model(m->s, lift(center, h), lift(face_xy(p, side, 1.65), h), .6, .54, 12, m->pull);
        return;
    }
    double half = oven ? p.width * .39 : fmin(2.8, (door ? p.hi - p.lo : p.width) * .37);
    if (SAME(key, "cup")) {
        panel_box(m->s, p, side - half, side + half, .75, 1.85, h, h + .8, m->pull);
        return;
    }
    double r = oven ? .45 : .2, space = oven ? 2.25 : 1.8;
    V3 ends[2];
    for (int i = 0; i < 2; i++) {
        double sign = i ? 1 : -1, x = side + (door ? 0 : sign * half), z = h + (door ? sign * half : 0);
        ends[i] = lift(face_xy(p, x, space), z);
        cylinder_model(m->s, lift(face_xy(p, x, .68), z), ends[i], r, r, 8, m->pull);
    }
    cylinder_model(m->s, ends[0], ends[1], r, r, 10, m->pull);
}
static void door_bevel(Casework *m, Panel p, double edge, double depth, double inner, double inset) {
    double width = p.width, height = p.hi - p.lo;
    V3 start[4], end[4];
    for (int i = 0; i < 4; i++) {
        bool right = i == 1 || i == 2;
        start[i] = lift(face_xy(p, right ? width - edge : edge, depth), p.lo + (i >= 2 ? height - edge : edge));
        end[i] =
            lift(face_xy(p, right ? width - inner : inner, inset), p.lo + (i >= 2 ? height - inner : inner));
    }
    for (int i = 0; i < 4; i++)
        model_quad(m->s, start[i], start[(i + 1) % 4], end[(i + 1) % 4], end[i], m->door);
}
static void front(Casework *m, CabinetFace face) {
    Cabinet c = m->c;
    Scene *s = m->s;
    bool door = SAME(face.kind, "door"), drawer = SAME(face.kind, "drawer"),
         oven = SAME(face.kind, "appliance"), panel = SAME(face.kind, "panel"),
         framed = SAME(str(cabinet_setting(s->plan, c.owner, "construction")), "framed");
    const char *overlay = framed ? str(cabinet_setting(s->plan, c.owner, "overlay")) : "full";
    double w = dist(face.a, face.b), h = face.top - face.bottom, stile = clamp(measure(m, "stile", 1.5), .5, 4);
    V axis = unit(sub(face.b, face.a)), normal = perp(axis);
    if (cross(c.u, c.d) < 0 && !(SAME(c.type, "corner") && !is(c.props, "cornerType", "blind")) &&
        !SAME(c.type, "wall-corner") && !SAME(c.type, "end"))
        normal = mul(normal, -1);
    Panel p = {face.a, axis, normal, w, face.bottom + m->base, face.top + m->base};
    if (SAME(face.kind, "apron")) {
        panel_box(s, p, 0, w, -.6, 1.4, p.lo, p.hi + c.thick, finish0(s, c.owner, "sink", 0xeaeaea));
        return;
    }
    if (framed && !panel && !c.filler)
        surround(s, p, fmin(stile * .5, .45 * fmin(w, h)), -1.5, -.75, m->box);
    if (SAME(face.kind, "opening") || (SAME(face.style, "open") && door))
        return;
    double margin = clamp(measure(m, "reveal", .125), 0, 1) * .5;
    bool inset = SAME(overlay, "inset");
    if (inset)
        margin += stile * .5;
    if (SAME(overlay, "traditional"))
        margin += fmax(0, stile * .5 - measure(m, "overlap", .5));
    margin = fmin(margin, fmin(w, h) * .4);
    p.a = face_xy(p, margin, face.outside ? 0 : inset ? -1.5 : -.75);
    p.width = w -= 2 * margin;
    p.lo += margin;
    p.hi -= margin;
    if (door && flag(c.props, "openDoors")) {
        double angle = clamp(number(c.props, "swingAngle", 90), 0, 180) * PI / 180 * (face.left ? 1 : -1) *
                       (cross(p.u, p.n) < 0 ? -1 : 1);
        V hinge = face_xy(p, face.left ? 0 : w, .75);
        p.a = add(hinge, rotate(sub(p.a, hinge), angle));
        p.u = rotate(p.u, angle);
        p.n = rotate(p.n, angle);
    }
    if (drawer && flag(c.props, "openDrawers")) {
        double travel = fmax(1, c.depth - 4);
        p.a = face_xy(p, 0, travel * .75);
        panel_box(s, p, .45, w - .45, -travel, 0, p.lo + .25, p.lo + .65, m->box);
        panel_box(s, p, .45, .95, -travel, 0, p.lo + .65, p.hi - .85, m->box);
        panel_box(s, p, w - .95, w - .45, -travel, 0, p.lo + .65, p.hi - .85, m->box);
        panel_box(s, p, .95, w - .95, -travel, -travel + .5, p.lo + .65, p.hi - .85, m->box);
    }
    bool glass = SAME(face.style, "glass"), raised = SAME(face.style, "raised");
    double rail = fmin(2.25, .28 * fmin(w, p.hi - p.lo));
    if (oven) {
        panel_box(s, p, 0, w, -1, .75, p.lo, p.hi, m->steel);
        panel_box(s, p, rail, w - rail, .75, .85, p.lo + rail, p.hi - rail * 1.7, 0x232729);
    } else if ((glass || raised || SAME(face.style, "shaker")) && !c.filler && w >= 5 &&
               p.hi - p.lo >= (drawer ? 7 : 5)) {
        surround(s, p, rail, 0, .75, m->door);
        double span = fmin(w, p.hi - p.lo) - 2 * rail;
        double inner = rail + fmin(glass ? .2 : .3, span / 6);
        door_bevel(m, p, rail, .75, inner, glass ? .5 : .25);
        if (glass)
            panel_box(s, p, rail, w - rail, .3, .42, p.lo + rail, p.hi - rail, m->glass);
        else {
            panel_box(s, p, inner, w - inner, 0, .25, p.lo + inner, p.hi - inner, m->door);
            if (raised) {
                double ridge = inner + fmin(1.75, span * .25);
                door_bevel(m, p, inner, .25, ridge, .63);
                panel_box(s, p, ridge, w - ridge, .25, .63, p.lo + ridge, p.hi - ridge, m->door);
            }
        }
    } else
        panel_box(s, p, 0, w, 0, .75, p.lo, p.hi, m->door);
    if (door || drawer || oven)
        handle(m, p, face, oven);
}
static void rod(Scene *s, V3 a, V3 b, double r, uint32_t rgb) {
    cylinder_model(s, a, b, r, r, 12, rgb);
}
static void faucet(Casework *m, Basin b, double z) {
    Cabinet c = m->c;
    V base = cabinet_xy(c, b.faucet.x, b.faucet.y);
    uint32_t rgb = finish0(m->s, c.owner, "faucet", 0xb2bcc4);
    double arch = c.vanity ? 2 : 3, h = c.vanity && !b.vessel ? 3 : 9;
    rod(m->s, lift(base, z), lift(base, z + .4), 1.15, rgb);
    rod(m->s, lift(base, z + .4), lift(base, z + h), .56, rgb);
    V3 last = lift(base, z + h);
    for (int i = 1; i <= 10; i++) {
        double a = PI * i / 10;
        V3 q = lift(add(base, mul(c.d, arch * (1 - cos(a)))), z + h + arch * sin(a));
        rod(m->s, last, q, .4, rgb);
        last = q;
    }
    rod(m->s, last, plus(last, (V3){0, -1, 0}), .48, rgb);
    rod(m->s, lift(base, z + 1.5), lift(add(base, mul(c.u, 2.5)), z + 2.25), .21, rgb);
}
static void basin(Casework *m, Basin b) {
    Cabinet c = m->c;
    Scene *s = m->s;
    double z = m->base + c.height + c.thick;
    if (b.cooktop) {
        uint32_t rgb = finish0(s, c.owner, "cooktop", 0x15191c);
        Json *ring = basin_outline(c, b, 0);
        solid_loop(s, ring, z - .75, z + .25, rgb, NULL);
        drop(ring);
        for (int i = 0; i < 4; i++) {
            V q = cabinet_xy(c, b.center.x + (i & 1 ? 1 : -1) * b.w * .25,
                             b.center.y + (i & 2 ? 1 : -1) * b.d * .23);
            double r = fmin(b.w, b.d) * (i == 2 ? .19 : .16);
            rod(s, lift(q, z + .25), lift(q, z + .32), r, 0x707578);
            rod(s, lift(q, z + .32), lift(q, z + .34), r - .15, rgb);
        }
        return;
    }
    uint32_t sink = finish0(s, c.owner, "sink", 0x9ca3a7);
    V center = cabinet_xy(c, b.center.x, b.center.y);
    double top = z + (b.vessel ? b.depth : .12), bottom = top - b.depth;
    Json *outer = basin_outline(c, b, b.apron ? .05 : .75), *inner = basin_outline(c, b, 0),
         *cuts = node(ARRAY);
    push(cuts, inner);
    solid_loop(s, outer, top - .45, top, sink, cuts);
    double width = b.vessel ? .62 : .86;
    Json *floor0 = node(ARRAY);
    EACH (inner, i) {
        V a = xy(at(inner, i)), d = xy(at(inner, (i + 1) % count(inner)));
        V x = add(center, mul(sub(a, center), width)), y = add(center, mul(sub(d, center), width));
        push(floor0, point(x));
        model_quad(s, lift(a, top), lift(d, top), lift(y, bottom), lift(x, bottom), sink);
        if (b.vessel) {
            V e = xy(at(outer, i)), f = xy(at(outer, (i + 1) % count(outer)));
            model_quad(s, lift(f, top), lift(e, top), lift(x, bottom), lift(y, bottom), sink);
        }
    }
    solid_loop(s, floor0, bottom - .4, bottom, sink, NULL);
    rod(s, lift(center, bottom), lift(center, bottom + .06), .8, m->steel);
    drop(floor0);
    drop(outer);
    drop(cuts);
    if (b.show_faucet)
        faucet(m, b, z);
}

static void shelf(Scene *s, Footprint f, double low, double high, double inset, uint32_t rgb) {
    V q[16];
    bool ok = inset > 0 && offset_ring(f.pt, f.n, inset, q);
    Json *pts = node(ARRAY);
    for (int i = 0; i < f.n; i++)
        push(pts, point(ok ? q[i] : f.pt[i]));
    solid_loop(s, pts, low, high, rgb, NULL);
    drop(pts);
}
// Coordinates use the front plane of a cabinet or of the filler beside it.
static void cabinet_trim(Casework *m, Panel p, CabinetEnds ends, double back, double front, double toe,
                         double left, double right) {
    Cabinet c = m->c;
    Scene *s = m->s;
    double z = m->base, h = z + c.height, w = p.width;
    if (SAME(c.type, "fridge") || SAME(c.type, "partition") || SAME(c.type, "shelf"))
        return;
    if ((c.wall || SAME(c.family, "tall")) && feature(m, "crown")) {
        static const double steps[][3] = {{0, 1.25, .6}, {1.25, 2.5, 1.5}, {2.5, 3.25, 2.4}};
        for (int i = 0; i < COUNT(steps); i++) {
            double lo = h + steps[i][0], hi = h + steps[i][1], out = steps[i][2];
            panel_box(s, p, ends.left ? -out : 0, ends.right ? w + out : w, front - .01, front + out, lo, hi,
                      m->door);
            if (ends.left)
                panel_box(s, p, -out, 0, back, front, lo, hi, m->door);
            if (ends.right)
                panel_box(s, p, w, w + out, back, front, lo, hi, m->door);
        }
    }
    if (c.wall && feature(m, "lightRail")) {
        panel_box(s, p, ends.left ? -.25 : 0, ends.right ? w + .25 : w, front - .75, front + .25, z - 1.25, z,
                  m->door);
        if (ends.left)
            panel_box(s, p, -.25, .5, back + .5, front - .75, z - 1.25, z, m->door);
        if (ends.right)
            panel_box(s, p, w - .5, w + .25, back + .5, front - .75, z - 1.25, z, m->door);
    }
    if (!c.wall && feature(m, "baseMolding")) {
        double y = c.toe > 0 ? toe : front, top = z + fmin(c.toe > 0 ? c.toe : c.height, 3.25);
        panel_box(s, p, ends.left ? left - .5 : 0, ends.right ? right + .5 : w, y, y + .5, z, top, m->door);
        if (ends.left)
            panel_box(s, p, left - .5, left, back, y, z, top, m->door);
        if (ends.right)
            panel_box(s, p, right, right + .5, back, y, z, top, m->door);
    }
}
static void carcass(Casework *m) {
    Cabinet c = m->c;
    Scene *s = m->s;
    double w = c.width * .5, d = c.depth * .5, z = m->base, h = z + c.height;
    double low = z + c.toe, board = fmin(.75, .25 * fmin(c.width, c.depth));
    Footprint f = cabinet_outline(c, false);
    Panel box = {c.center, c.u, c.d, c.width, low, h};
    bool rect = f.n == 4 && !SAME(c.type, "end");
    double back = -d + c.seat;
    CabinetEnds ends = exposed_ends(s->plan, c);
    double recess = flag(c.props, "flatSides") || c.filler ? 0 : fmin(c.recess, w * .8);
    double left = ends.left ? recess : 0, right = c.width - (ends.right ? recess : 0);
    double toe_face = fmax(back + .05, d - .75 - c.recess);
    if (c.toe > 0) {
        if (rect)
            panel_box(s, box, -w + left, -w + right, back + (c.island ? c.recess : 0), toe_face, z, low,
                      m->box);
        else
            shelf(s, f, z, low, c.recess, m->box);
    }
    Panel trim = box;
    trim.a = cabinet_xy(c, -w, 0);
    cabinet_trim(m, trim, ends, back, d, toe_face, left, right);
    if (SAME(c.type, "shelf") || SAME(c.type, "partition") || c.filler) {
        shelf(s, f, low, h, 0, m->box);
        return;
    }
    if (SAME(c.type, "fridge"))
        low = fmax(z, h - clamp(c.height - 66, 12, 18));
    Basin bs[2];
    int sinks = cabinet_basins(c, bs);
    if (rect) {
        bool fridge = SAME(c.type, "fridge");
        double side = fridge ? clamp(number(c.props, "panel", 1.5), .5, fmin(3, w * .5)) : board;
        panel_box(s, box, -w, -w + side, back, d - .75, fridge ? z : low, h, m->box);
        panel_box(s, box, w - side, w, back, d - .75, fridge ? z : low, h, m->box);
        panel_box(s, box, -w + side, w - side, back, back + .5, low, h, m->box);
        panel_box(s, box, -w + side, w - side, back + .5, d - .75, low, low + board, m->box);
        if (!sinks)
            panel_box(s, box, -w + side, w - side, back + .5, d - .75, h - board, h, m->box);
        if (c.island && c.seat > 1) {
            panel_box(s, box, -w, w, back - .25, back, low, h, m->door);
            int supports = (int)clamp(ceil(c.width / 34), 2, 12);
            for (int i = 0; i < supports; i++) {
                double x = (i / (supports - 1.) - .5) * fmax(0, c.width - 6);
                panel_box(s, box, x - 1, x + 1, -d + 1, back, h - 1.5, h, m->box);
                rod(s, lift(cabinet_xy(c, x, back), h - c.seat * .65), lift(cabinet_xy(c, x, -d + 2), h - 1),
                    .73, m->box);
            }
        }
    } else {
        shelf(s, f, low, low + board, 0, m->box);
        shelf(s, f, h - board, h, 0, m->box);
        for (int i = 0; i < f.n; i++) {
            if (f.edge[i] == CAB_FRONT)
                continue;
            V a = f.pt[i], b = f.pt[(i + 1) % f.n], offset = mul(perp(unit(sub(b, a))), board * .5);
            bar_model(s, add(a, offset), add(b, offset), board, low + board, h - board, m->box);
        }
    }
    double span = h - low;
    int n = c.top ? 1 : span <= 18 ? 0 : span <= 30 ? 1 : span <= 42 ? 2 : (int)clamp(round(span / 16), 3, 32);
    if (sinks || SAME(c.type, "drawer") || SAME(c.type, "oven"))
        n = 0;
    if (SAME(c.type, "corner") && is(c.props, "cornerType", "lazy-susan")) {
        V center = cabinet_xy(c, 0, 0);
        double radius = fmin(w, d) * .75;
        rod(s, lift(center, low), lift(center, h), .65, m->steel);
        for (int i = 0; i < 2; i++) {
            double t = low + span * (.1 + .47 * i);
            rod(s, lift(center, t), lift(center, t + .65), radius, m->box);
        }
        n = 0;
    }
    for (int i = 1; i <= n; i++) {
        double t = low + span * i / (n + 1.);
        if (rect)
            panel_box(s, box, -w + board, w - board, back + .5, d - 1.75, t, t + board, m->box);
        else
            shelf(s, f, t, t + board, .4, m->box);
    }
    if (SAME(c.type, "wall-microwave") && option(c.props, "microwave", true)) {
        double bottom = z - 16;
        panel_box(s, box, -w, w, -d, d + 3, bottom, z, m->steel);
        panel_box(s, box, -w + 1, w - 5, d + 3, d + 3.5, bottom + 1, z - 1, 0x20272b);
        panel_box(s, box, w - 4, w - 1, d + 3, d + 3.4, bottom + 1, z - 1, 0x394247);
        rod(s, lift(cabinet_xy(c, w - 6, d + 4), bottom + 2), lift(cabinet_xy(c, w - 6, d + 4), z - 2), .4,
            m->pull);
    }
}
void cabinet_model(Scene *s, Json *o, double base) {
    Cabinet c = cabinet(s->plan, o);
    int room = s->room;
    if (s->faces)
        s->room = room_at(s->faces, c.center);
    Casework m = {s,
                  c,
                  base,
                  finish0(s, o, "box", 0xe8e7df),
                  finish0(s, o, "door", 0xe3e4de),
                  finish0(s, o, "hardware", 0xa7afb2),
                  finish0(s, o, "glass", 0xb9d8df),
                  finish0(s, o, "appliance", 0xa8afb6)};
    carcass(&m);
    int n;
    CabinetFace *faces = all_cabinet_faces(s->plan, c, &n);
    for (int i = 0; i < n; i++)
        front(&m, faces[i]);
    free(faces);
    Basin basins[2];
    n = cabinet_basins(c, basins);
    for (int i = 0; i < n; i++)
        basin(&m, basins[i]);
    s->room = room;
}
static double floor_base(Scene *s, V pt0) {
    double z = 0;
    if (s->faces) {
        s->room = room_at(s->faces, pt0);
        ceiling_at(s->lib, s->plan, s->level, s->faces, pt0, &z);
    }
    return num(s->level, "elevation") + z;
}
typedef struct {
    Triangle emit;
    void *user;
} TopCaps;
static void stone_cap(void *data, V3 a, V3 b, V3 c, uint32_t rgb) {
    TopCaps *caps = data;
    if (a.y == b.y && a.y == c.y)
        caps->emit(caps->user, a, b, c, rgb);
}
static Json *offset_edge(Json *ring, double distance) {
    int n = count(ring);
    if (n < 3 || n > 2048)
        return NULL;
    V *q = resize(NULL, sizeof *q * (size_t)n * 2), *in = q + n;
    EACH (ring, i)
        q[i] = xy(at(ring, i));
    Json *result = NULL;
    if (offset_ring(q, n, distance, in)) {
        result = node(ARRAY);
        for (int i = 0; i < n; i++)
            push(result, point(in[i]));
    }
    free(q);
    return result;
}
static void molded_edge(Scene *s, Json *edge, Json *cap, double height, double lo, double hi, int bands,
                        uint32_t rgb, bool hole) {
    bool reverse = (polygon_signed_area(edge) < 0) != hole;
    EACH (edge, i) {
        int j = (i + 1) % count(edge);
        V a = xy(at(edge, reverse ? j : i)), b = xy(at(edge, reverse ? i : j));
        V da = sub(xy(at(cap, reverse ? j : i)), a), db = sub(xy(at(cap, reverse ? i : j)), b);
        V3 last0 = lift(add(a, da), lo), last1 = lift(add(b, db), lo);
        for (int k = 1; k <= bands * 2 + 1; k++) {
            bool upper = k > bands;
            double theta = (upper ? k - bands - 1 : bands - k) * PI / (2 * bands);
            double x = 1 - cos(theta), y = height * (1 - sin(theta));
            V3 a0 = lift(add(a, mul(da, x)), upper ? hi - y : lo + y),
               b0 = lift(add(b, mul(db, x)), upper ? hi - y : lo + y);
            model_quad(s, a0, last0, last1, b0, rgb);
            last0 = a0;
            last1 = b0;
        }
    }
}
// The space between two rounded bowls can be less than the plan picking tolerance.
static bool inside_cap(Json *ring, V q) {
    bool hit = false;
    EACH (ring, i) {
        V a = xy(at(ring, i)), b = xy(at(ring, (i + 1) % count(ring)));
        if ((a.y > q.y) != (b.y > q.y) && q.x < a.x + (q.y - a.y) * (b.x - a.x) / (b.y - a.y))
            hit = !hit;
    }
    return hit;
}
static bool detailed_stone(Scene *s, Counter *t, double lo, double hi, uint32_t rgb) {
    bool round0 = SAME(t->edge, "bullnose"), bevel = SAME(t->edge, "bevel");
    int bands = round0 ? 5 : bevel ? 1 : SAME(t->edge, "eased") ? 2 : 0;
    double radius = round0  ? t->thickness * .5 - .005
                    : bevel ? fmin(t->thickness / 3, .375)
                            : fmin(t->thickness * .25, .1875);
    if (!bands || radius < .001)
        return false;
    Json *cap = offset_edge(t->outline, radius);
    if (!cap)
        return false;
    Json *cuts = node(ARRAY);
    bool ok = true;
    int vertices = count(cap);
    EACH (t->holes, i) {
        Json *hole = at(t->holes, i);
        vertices += count(hole);
        if (vertices > 2048) {
            ok = false;
            break;
        }
        Json *cut = offset_edge(hole, -radius);
        if (!cut) {
            ok = false;
            break;
        }
        EACH (cut, k) {
            V q = xy(at(cut, k));
            if (!inside_cap(cap, q)) {
                ok = false;
                break;
            }
            EACH (cuts, j)
                if (inside_cap(at(cuts, j), q)) {
                    ok = false;
                    break;
                }
            if (!ok)
                break;
        }
        push(cuts, cut);
        if (!ok)
            break;
    }
    if (ok) {
        TopCaps caps = {s->triangle, s->user};
        bool previous = s->section_solid;
        s->triangle = stone_cap;
        s->user = &caps;
        solid_loop(s, cap, lo, hi, rgb, cuts);
        s->triangle = caps.emit;
        s->user = caps.user;
        s->section_solid = true;
        molded_edge(s, t->outline, cap, radius, lo, hi, bands, rgb, false);
        EACH (cuts, i)
            molded_edge(s, at(t->holes, i), at(cuts, i), radius, lo, hi, bands, rgb, true);
        s->section_solid = previous;
    }
    drop(cuts);
    drop(cap);
    return ok;
}
static void stone(Scene *s, Counter *t, double base, uint32_t rgb) {
    int n = count(t->outline);
    double lo = base + t->bottom, hi = lo + t->thickness;
    if (!detailed_stone(s, t, lo, hi, rgb))
        solid_loop(s, t->outline, lo, hi, rgb, t->holes);
    for (int j = 0; t->waterfall && j < n; j++) {
        if (!t->waterfall[j])
            continue;
        V x = xy(at(t->outline, j)), y = xy(at(t->outline, (j + 1) % n));
        V d = mul(perp(unit(sub(y, x))), t->thickness * (polygon_signed_area(t->outline) < 0 ? -1 : 1));
        V side[] = {x, y, add(y, d), add(x, d)};
        model_block(s, side, base, lo, rgb);
    }
}
// Cut each already-triangulated face at shared cabinet edges. A return,
// overhang or filler stays with its cabinet without adding seams to the top.
typedef struct {
    V3 q[32];
    int n, next_cell;
} StonePiece;
typedef struct {
    Counter *top;
    Triangle emit;
    void *user;
    StonePiece *stack;
    int count, capacity;
    uint32_t *finish;
} SplitStone;
static void emit_piece(SplitStone *split, const StonePiece *piece, uint32_t rgb) {
    for (int i = 1; i + 1 < piece->n; i++) {
        V3 a = piece->q[0], b = piece->q[i], c = piece->q[i + 1];
        V3 n = normal3(plus(b, times(a, -1)), plus(c, times(a, -1)));
        if (dot3(n, n) > 1e-18)
            split->emit(split->user, a, b, c, rgb);
    }
}
static void remainder_piece(SplitStone *s, StonePiece *piece, int next, uint32_t rgb) {
    if (piece->n < 3)
        return;
    if (next >= s->top->ncells || s->count >= 4096) {
        emit_piece(s, piece, rgb);
        return;
    }
    if (s->count >= s->capacity) {
        s->capacity = s->capacity ? 2 * s->capacity : 8;
        s->stack = resize(s->stack, sizeof(StonePiece) * (size_t)s->capacity);
    }
    piece->next_cell = next;
    s->stack[s->count++] = *piece;
}
static void split_stone_triangle(void *data, V3 a, V3 b, V3 c, uint32_t rgb) {
    SplitStone *split = data;
    Counter *t = split->top;
    StonePiece part = {.q = {a, b, c}, .n = 3};
    do {
        for (int i = part.next_cell; i < t->ncells && part.n >= 3; i++) {
            const CounterCell *cell = t->cells + i;
            bool outside = false;
            for (int j = 0; j < cell->n; j++) {
                double lo = INFINITY, hi = -INFINITY, h[32];
                for (int k = 0; k < part.n; k++) {
                    V3 pt0 = part.q[k];
                    h[k] = dot(v(pt0.x, pt0.z), cell->normal[j]) - cell->plane[j];
                    lo = fmin(lo, h[k]);
                    hi = fmax(hi, h[k]);
                }
                if (lo >= -1e-7)
                    continue;
                if (hi <= 1e-7) {
                    outside = true;
                    break;
                }
                if (part.n > 16) {
                    for (int k = 2; k < part.n; k++) {
                        StonePiece tri0 = {.q = {part.q[0], part.q[k - 1], part.q[k]}, .n = 3};
                        remainder_piece(split, &tri0, i, rgb);
                    }
                    part.n = 0;
                    break;
                }
                StonePiece inside0 = {0}, rest = {0};
                for (int k = 0; k < part.n; k++) {
                    int m = (k + 1) % part.n;
                    V3 x = part.q[k], y = part.q[m];
                    if (h[k] >= 0)
                        inside0.q[inside0.n++] = x;
                    if (h[k] <= 0)
                        rest.q[rest.n++] = x;
                    if ((h[k] > 0 && h[m] < 0) || (h[k] < 0 && h[m] > 0)) {
                        double f = h[k] / (h[k] - h[m]);
                        V3 cross0 = plus(times(x, 1 - f), times(y, f));
                        inside0.q[inside0.n++] = cross0;
                        rest.q[rest.n++] = cross0;
                    }
                }
                remainder_piece(split, &rest, i + 1, rgb);
                part = inside0;
            }
            if (!outside && part.n >= 3) {
                emit_piece(split, &part, split->finish[i]);
                part.n = 0;
            }
        }
        if (part.n >= 3)
            emit_piece(split, &part, rgb);
        if (!split->count)
            break;
        part = split->stack[--split->count];
    } while (true);
}
static void stone_model(Scene *s, Counter *t, double base, uint32_t rgb) {
    if (!s->book || t->ncells < 2) {
        stone(s, t, base, rgb);
        return;
    }
    SplitStone split = {t, s->triangle, s->user};
    split.finish = resize(NULL, sizeof(uint32_t) * (size_t)t->ncells);
    for (int i = 0; i < t->ncells; i++)
        split.finish[i] = surface_finish(s, t->cells[i].owner, "countertop-run", t->material, 0xd9d5cb);
    s->triangle = split_stone_triangle;
    s->user = &split;
    stone(s, t, base, rgb);
    s->triangle = split.emit;
    s->user = split.user;
    free(split.finish);
    free(split.stack);
}
void kitchen_model(Scene *s, Json *level) {
    Kitchen k = counter_runs(s->plan, level);
    int room = s->room;
    for (int i = 0; i < k.n; i++) {
        Counter *t = k.tops + i;
        if (!object_visible(s->plan, t->owner, "cabinets", true))
            continue;
        bool run = cabinet_type(t->owner) != NULL;
        double base = floor_base(s, run ? xy(t->owner) : xy(at(t->outline, 0)));
        uint32_t rgb =
            surface_finish(s, t->owner, run ? "countertop-run" : "countertop", t->material, 0xd9d5cb);
        stone_model(s, t, base, rgb);
    }
    for (int i = 0; i < k.ns; i++) {
        Splash t = k.splash[i];
        if (!object_visible(s->plan, t.owner, "cabinets", true))
            continue;
        V d = mul(t.n, -t.thickness * .5), a = add(t.a, d), b = add(t.b, d);
        double base = floor_base(s, mul(add(a, b), .5));
        uint32_t rgb = surface_finish(s, t.owner, cabinet_type(t.owner) ? "backsplash-run" : "backsplash",
                                      t.material, 0xdedbd0);
        bar_model(s, a, b, t.thickness, base + t.bottom, base + t.top, rgb);
    }
    for (int i = 0; i < k.nf; i++) {
        Filler *f = k.fill + i;
        if (!object_visible(s->plan, f->owner, "cabinets", true))
            continue;
        Cabinet c = cabinet(s->plan, f->owner);
        double z = floor_base(s, xy(f->owner)) + c.z;
        Casework m = {s, c, z, finish0(s, c.owner, "box", 0xc1c0bd), finish0(s, c.owner, "door", 0xf3f2ef)};
        Panel panel = {f->pts[3], c.u, c.d, f->width, z, z + c.height};
        double toe = fmin(f->depth, c.recess + .75), w = f->width;
        panel_box(s, panel, 0, w, -.75, 0, z + c.toe, z + c.height, m.door);
        if (c.toe > 0)
            panel_box(s, panel, 0, w, -fmin(toe + .75, f->depth), -toe, z, z + c.toe, m.box);
        if (c.wall)
            panel_box(s, panel, 0, w, -f->depth + .5, -.75, z, z + .75, m.box);
        cabinet_trim(&m, panel, (CabinetEnds){0}, -f->depth, 0, -toe, 0, w);
    }
    s->room = room;
    free_kitchen(&k);
}
