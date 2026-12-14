#include "desktop.h"

enum { BARK, LEAVES, BLOOM, PARTS };
typedef struct {
    V3 *p;
    int n, cap;
} Branch;
typedef struct {
    Branch part[PARTS];
    unsigned seed;
    double spread, height;
    Json *species;
    bool bare, flowering;
} Plant;

/* The original design keys each individual on UTF-16 code units. */
unsigned plant_seed(const char *s) {
    wchar_t stack[128];
    int n = MultiByteToWideChar(CP_UTF8, 0, s, -1, NULL, 0);
    wchar_t *p = n > COUNT(stack) ? resize(NULL, sizeof(*p) * (size_t)n) : stack;
    wide(p, n, s);
    unsigned h = 2166136261u;
    for (int i = 0; i < n - 1; i++)
        h = (h ^ p[i]) * 16777619u;
    if (p != stack)
        free(p);
    return h;
}
static double sample(Plant *c, double a, double b) {
    return a + (b - a) * mulberry_next(&c->seed);
}
static V3 point3(double x, double y, double z) {
    return (V3){x, y, z};
}
static V3 rounded3(V3 a) {
    return point3((float)a.x, (float)a.y, (float)a.z);
}
static V3 outward(double angle, double radius, double y) {
    return point3(cos(angle) * radius, y, sin(angle) * radius);
}
static V3 vertical(double y) {
    return point3(0, y, 0);
}
static V3 offset3(V3 a, V3 b, double k) {
    return plus(a, times(b, k));
}
static V3 diff3(V3 b, V3 a) {
    return offset3(b, a, -1);
}
static V3 between(V3 a, V3 b, double t) {
    return offset3(a, diff3(b, a), t);
}
static V3 above(Plant *c, double low) {
    double y = sample(c, low, 1);
    return outward(sample(c, 0, 2 * PI), sqrt(fmax(0, 1 - y * y)), y);
}
static void face(Branch *m, V3 a, V3 b, V3 d) {
    if (m->n == m->cap) {
        /* Counts are fixed per form, with at most 4080 faces per part. */
        m->cap = m->cap ? 2 * m->cap : 384;
        m->p = resize(m->p, (size_t)m->cap * sizeof *m->p);
    }
    m->p[m->n++] = a;
    m->p[m->n++] = b;
    m->p[m->n++] = d;
}
static void leaf(Branch *m, V3 a, V3 b, V3 d) {
    V3 n = normal3(diff3(b, a), diff3(d, a));
    if (dot3(n, n) < 1e-12)
        return;
    face(m, a, b, d);
    face(m, a, d, b);
}
static void sheet(Branch *m, V3 a, V3 b, V3 d, V3 e) {
    leaf(m, a, b, d);
    leaf(m, a, d, e);
}
static void strip(Branch *m, V3 a, V3 b, V3 side, double w0, double w1) {
    sheet(m, offset3(a, side, -w0), offset3(a, side, w0), offset3(b, side, w1), offset3(b, side, -w1));
}
typedef struct {
    V3 axis;
    double w;
} Turn;
static Turn to_direction(V3 d) {
    d = normalized(d);
    double w = 1 + d.y;
    if (w < 2.220446049250313e-16)
        return (Turn){{0, 0, 1}, 0};
    double mag = sqrt(w * w + d.x * d.x + d.z * d.z);
    return (Turn){{d.z / mag, 0, -d.x / mag}, w / mag};
}
static V3 place(V3 a, Turn q, V3 center) {
    V3 t = normal3(q.axis, a);
    return rounded3(plus(center, offset3(a, normal3(q.axis, offset3(t, a, q.w)), 2)));
}
static V3 ring_point(double r, double h, int k, int count0) {
    double a = (double)k / count0 * (2 * PI);
    return rounded3(point3(r * sin(a), h, r * cos(a)));
}
static void stem(Branch *m, V3 mid, Turn q, double len, double r0, double r1, int seg, bool caps) {
    V3 top[17], bottom[17];
    for (int i = 0; i <= seg; i++) {
        top[i] = place(ring_point(r1, len * .5, i, seg), q, mid);
        bottom[i] = place(ring_point(r0, -len * .5, i, seg), q, mid);
    }
    for (int i = 0; i < seg; i++) {
        if (r1 > 0)
            face(m, top[i], bottom[i], top[i + 1]);
        face(m, bottom[i], bottom[i + 1], top[i + 1]);
    }
    if (caps) {
        V3 a = place(vertical((float)(len * .5)), q, mid), b = place(vertical((float)(-len * .5)), q, mid);
        for (int i = 0; i < seg; i++)
            face(m, top[i], top[i + 1], a);
        for (int i = 0; i < seg; i++)
            face(m, bottom[i + 1], bottom[i], b);
    }
}
static void limb(Branch *m, V3 a, V3 b, double r0, double r1, int seg) {
    V3 d = diff3(b, a);
    double len = sqrt(dot3(d, d));
    if (len >= 1e-3)
        stem(m, times(plus(a, b), .5), to_direction(d), len, fmax(.05, r0), fmax(.05, r1), seg, false);
}

/* Share two immutable unit spheres. Their vertex order also determines the
   order of surfaces in exported plans. */
static V3 ico20[60], ico80[240];
static BOOL CALLBACK make_spheres(PINIT_ONCE once, void *param, void **ctx) {
    (void)once;
    (void)param;
    (void)ctx;
    double t = (1 + sqrt(5.)) / 2;
    V3 p[] = {{-1, t, 0},  {1, t, 0},  {-1, -t, 0}, {1, -t, 0}, {0, -1, t},  {0, 1, t},
              {0, -1, -t}, {0, 1, -t}, {t, 0, -1},  {t, 0, 1},  {-t, 0, -1}, {-t, 0, 1}};
    static const unsigned char f[][3] = {{0, 11, 5}, {0, 5, 1},  {0, 1, 7},   {0, 7, 10}, {0, 10, 11},
                                         {1, 5, 9},  {5, 11, 4}, {11, 10, 2}, {10, 7, 6}, {7, 1, 8},
                                         {3, 9, 4},  {3, 4, 2},  {3, 2, 6},   {3, 6, 8},  {3, 8, 9},
                                         {4, 9, 5},  {2, 4, 11}, {6, 2, 10},  {8, 6, 7},  {9, 8, 1}};
    for (int i = 0; i < COUNT(f); i++) {
        V3 a = p[f[i][0]], b = p[f[i][1]], d = p[f[i][2]], ab = plus(a, b), ad = plus(a, d), bd = plus(b, d);
        V3 q[] = {b, d, a}, r[] = {ab, ad, a, ab, bd, ad, b, bd, ab, bd, d, ad};
        for (int j = 0; j < COUNT(q); j++)
            ico20[3 * i + j] = rounded3(normalized(q[j]));
        for (int j = 0; j < COUNT(r); j++)
            ico80[12 * i + j] = rounded3(normalized(r[j]));
    }
    return TRUE;
}
static void spindle(Branch *m, V3 center, V3 dir, double len, double r) {
    Turn q = to_direction(dir);
    V3 p[3];
    for (int i = 0; i < COUNT(ico20); i++) {
        V3 u = ico20[i];
        p[i % 3] = place(rounded3(point3(u.x * r, u.y * len * .5, u.z * r)), q, center);
        if (i % 3 == 2)
            face(m, p[0], p[1], p[2]);
    }
}
static void blob(Plant *c, int part, V3 center, double rx, double ry, double rz, bool fine, double rough,
                 double floor_y) {
    double p[4], f[3];
    for (int i = 0; i < 4; i++)
        p[i] = sample(c, 0, 6.28);
    for (int i = 0; i < 3; i++)
        f[i] = sample(c, 2.2, 3.4);
    V3 tri[3];
    int n = fine ? COUNT(ico80) : COUNT(ico20);
    for (int i = 0; i < n; i++) {
        V3 u = fine ? ico80[i] : ico20[i];
        double x = u.x, y = u.y, z = u.z;
        double noise = sin(f[0] * x + p[0]) * sin(f[1] * y + p[1]) * sin(f[2] * z + p[2]) +
                       .45 * sin(5.1 * x + 4.3 * z + p[3]) * cos(4.7 * y - p[0]);
        double k = 1 + rough * noise;
        tri[i % 3] = rounded3(
            point3(center.x + x * rx * k, fmax(floor_y, center.y + y * ry * k), center.z + z * rz * k));
        if (i % 3 == 2)
            face(&c->part[part], tri[0], tri[1], tri[2]);
    }
}
static void blossoms(Plant *c, V3 center, double rx, double ry, int n, double size, double ymin) {
    for (int i = 0; i < n; i++) {
        V3 u = above(c, ymin);
        V3 p = plus(center, point3(u.x * rx * .97, u.y * ry * .97, u.z * rx * .97));
        double r = size * sample(c, .75, 1.25);
        blob(c, BLOOM, p, r, r * .85, r, false, .15, -INFINITY);
    }
}
static void bare_tree(Plant *c, V3 center, double rx, double ry, double r) {
    V3 from = plus(center, vertical(-ry * .55));
    Branch *wood = &c->part[BARK];
    for (int i = 0; i < 24; i++) {
        double a = i * 2.39996 + sample(c, -.3, .3);
        double y = sample(c, -.45, .95);
        double radius = rx * sqrt(fmax(0, 1 - y * y));
        V3 tip = plus(center, outward(a, radius * .95, y * ry * .95));
        V3 mid = plus(center, outward(a, radius * .45, y * ry * .35 - ry * .12));
        limb(wood, from, mid, r * .3, r * .15, 4);
        limb(wood, mid, tip, r * .15, fmax(.15, r * .04), 3);
        for (int k = 0; k < 2; k++) {
            V3 t = between(mid, tip, sample(c, .3, .75));
            double x = sample(c, -1, 1) * rx * .2;
            double h = sample(c, .1, 1) * ry * .22;
            V3 off = point3(x, h, sample(c, -1, 1) * rx * .2);
            limb(wood, t, plus(t, off), fmax(.12, r * .06), .1, 3);
        }
    }
}
static void bare_shrub(Plant *c) {
    double s = c->spread, h = c->height;
    Branch *wood = &c->part[BARK];
    for (int i = 0; i < 16; i++) {
        double a = i * 2.39996 + sample(c, -.3, .3);
        double reach = sample(c, .45, .95) * s * .5;
        V3 tip = outward(a, reach, h * sample(c, .55, 1)), base = outward(a, s * .04, 0);
        limb(wood, base, tip, fmax(.3, s * .012), fmax(.12, s * .004), 4);
        V3 t = between(base, tip, sample(c, .5, .8));
        double x = sample(c, -1, 1) * s * .12;
        double y = h * sample(c, .05, .2);
        V3 off = point3(x, y, sample(c, -1, 1) * s * .12);
        limb(wood, t, plus(t, off), fmax(.15, s * .006), .1, 3);
    }
}
static void broadleaf(Plant *c, const char *form) {
    double s = c->spread, h = c->height;
    bool spread = SAME(form, "spreading"), weep = SAME(form, "weeping");
    double trunk = h * (spread ? .26 : weep ? .38 : SAME(form, "oval") ? .3 : .33);
    double r = clamp(h * .011 + s * .012, 1, 16);
    double ch = h - trunk, rx = s / 2, ry = ch * (spread ? .42 : .5), cy = trunk + ch * (spread ? .45 : .5);
    V3 center = vertical(cy);
    double x = sample(c, -1, 1);
    V3 lean = times(point3(x, 0, sample(c, -1, 1)), r * .6);
    Branch *wood = &c->part[BARK];
    limb(wood, vertical(-2), plus(lean, center), r * 1.15, r * .55, 8);
    int arms = 4 + (int)sample(c, 0, 3);
    for (int i = 0; i < arms; i++) {
        double a = (double)i / arms * 2 * PI + sample(c, -.3, .3);
        double y = trunk * sample(c, .85, 1.15);
        V3 from = plus(vertical(y), times(lean, y / cy));
        V3 to = outward(a, rx * .62, cy + ry * sample(c, -.1, .45));
        limb(wood, from, to, r * .5, r * .18, 5);
    }
    if (c->bare) {
        bare_tree(c, center, rx, ry, r);
        return;
    }
    int n = (int)round(clamp(14 + s / 60, 14, 30));
    for (int i = 0; i < n; i++) {
        V3 u;
        if (i < 3) {
            double dx = sample(c, -.3, .3);
            u = normalized(point3(dx, 1, sample(c, -.3, .3)));
        } else {
            double y = sample(c, spread ? -.35 : -.6, 1);
            double a = i * 2.39996 + sample(c, -.35, .35);
            u = outward(a, sqrt(fmax(0, 1 - y * y)), y);
        }
        double q = sample(c, .5, .78);
        V3 p = plus(center, point3(u.x * rx * q, u.y * ry * q, u.z * rx * q));
        double radius = fmin(rx, ry * 1.4) * sample(c, .3, .42);
        blob(c, LEAVES, p, radius, radius * (spread ? .72 : .9), radius, true, .22, -INFINITY);
    }
    if (weep) {
        double w = fmax(1.5, rx * .035);
        for (int i = 0; i < 120; i++) {
            double a = sample(c, 0, 2 * PI);
            V3 out = outward(a, 1, 0), side = point3(-out.z, 0, out.x);
            double dx = out.x * rx * sample(c, .55, .9);
            double y = cy + ry * sample(c, -.1, .6);
            V3 start = point3(dx, y, out.z * rx * sample(c, .55, .9));
            double hang = y - h * sample(c, .04, .3);
            double reach = rx * sample(c, .1, .3);
            V3 prev = start;
            for (int k = 1; k <= 4; k++) {
                double t = k / 4.;
                V3 p = plus(offset3(start, out, reach * sin(t * PI * .5)),
                            vertical(-hang * t * t * .4 - hang * t * .6));
                strip(&c->part[LEAVES], prev, p, side, w * (1 - .6 * (t - .25)), w * (1 - .6 * t));
                prev = p;
            }
        }
    }
    if (c->flowering)
        blossoms(c, center, rx * .95, ry * 1.02, (int)round(fmin(70, 30 + s / 10)), fmax(1.5, s * .022), -.3);
}
static void conifer(Plant *c) {
    double s = c->spread, h = c->height;
    double clear = h * (h > 120 ? .06 : .02), r = clamp(h * .012, .8, 10);
    Branch *m = &c->part[LEAVES];
    limb(&c->part[BARK], vertical(-2), vertical(h * .92), r, r * .25, 7);
    int tiers = (int)clamp(round(h / 24), 7, 16);
    double usable = h - clear, d = usable / tiers;
    for (int i = 0; i < tiers; i++) {
        double t = (double)i / tiers, y = clear + usable * t;
        double radius = s / 2 * pow(1 - t, .95);
        if (c->bare) {
            for (int k = 0; k < 5; k++)
                limb(&c->part[BARK], vertical(y), outward(k * 1.2566 + i * .7, radius, y - radius * .15),
                     r * .25, .12, 3);
            continue;
        }
        radius = fmax(1, radius * sample(c, .9, 1.08));
        double ht = d * 2.4;
        double ph = sample(c, 0, 6.28);
        double rot = sample(c, 0, 6.28);
        double cs = cos(rot), sn = sin(rot);
        V3 p[3][17];
        for (int j = 0; j <= 2; j++)
            for (int k = 0; k <= 16; k++) {
                V3 q = ring_point(radius * (j * .5), ht * .5 * (1 - j), k, 16);
                if (q.y < ht * .5 - 1e-6) {
                    double a = atan2(q.z, q.x);
                    bool rim = q.y < -ht * .5 + 1e-3;
                    double noise = 1 + (rim ? .18 : .08) * sin(a * 3 + ph) + .1 * sin(a * 8 - ph);
                    q.x *= noise * (rim ? 1 : 1.06);
                    q.z *= noise * (rim ? 1 : 1.06);
                    if (rim)
                        q.y -= fabs(sin(a * 5 + ph)) * ht * .1;
                    q = rounded3(q);
                }
                p[j][k] = rounded3(point3(cs * q.x + sn * q.z, y + ht * .5 + q.y, -sn * q.x + cs * q.z));
            }
        for (int k = 0; k < 16; k++)
            for (int j = 0; j < 2; j++) {
                if (j)
                    face(m, p[j][k], p[j + 1][k], p[j][k + 1]);
                face(m, p[j + 1][k], p[j + 1][k + 1], p[j][k + 1]);
            }
    }
    if (!c->bare)
        stem(m, vertical(h - d * .7), to_direction(vertical(1)), d * 1.4, fmax(.6, s * .03), 0, 6, false);
}
static void pine(Plant *c) {
    double s = c->spread, h = c->height, r = clamp(h * .013, 1, 14);
    double x = sample(c, -1, 1) * r;
    V3 top = point3(x, h * .9, sample(c, -1, 1) * r);
    limb(&c->part[BARK], vertical(-2), top, r, r * .3, 7);
    int tiers = 5 + (int)sample(c, 0, 2);
    for (int i = 0; i < tiers; i++) {
        double t = (double)i / (tiers - 1), y = h * (.42 + .5 * t);
        double reach = s * .5 * (1 - .6 * t) * sample(c, .8, 1.05);
        int arms = 3 + (int)sample(c, 0, 2);
        for (int k = 0; k < arms; k++) {
            double a = (double)k / arms * 2 * PI + sample(c, 0, 1.5);
            V3 end = outward(a, reach, y + sample(c, -.04, .06) * h);
            limb(&c->part[BARK], vertical(y - h * .03), end, r * .35, r * .12, 5);
            blob(c, LEAVES, end, reach * .42, fmax(reach * .2, h * .035), reach * .42, true, .3, -INFINITY);
        }
    }
    blob(c, LEAVES, vertical(h * .95), s * .14, h * .06, s * .14, true, .3, -INFINITY);
}
static void columnar(Plant *c) {
    double h = c->height;
    double ph = sample(c, 0, 6.28);
    V3 p[15][13];
    for (int i = 0; i <= 14; i++)
        for (int j = 0; j <= 12; j++) {
            double t = j / 12.;
            double r = c->spread * .5 * (.82 + .18 * sin(PI * t * .9)) * sqrt(1 - t);
            V3 q = ring_point(fmax(.01, r), t * h, i, 14);
            double len = hypot(q.x, q.z), ca = q.x / len, sa = q.z / len;
            double k =
                1 + .1 * sin(ca * 3.1 + sa * 2.3 + q.y / (h * .12) + ph) + .06 * sin(q.y / h * 23 + ca * 5);
            p[i][j] = rounded3(point3(q.x * k, q.y, q.z * k));
        }
    for (int i = 0; i < 14; i++)
        for (int j = 0; j < 12; j++) {
            face(&c->part[LEAVES], p[i][j], p[i + 1][j], p[i][j + 1]);
            face(&c->part[LEAVES], p[i + 1][j + 1], p[i][j + 1], p[i + 1][j]);
        }
}
/* Palms, ferns and hostas have a center vein where both halves of
   each leaf meet. A fan palm instead folds at each radial segment. */
static void half_leaves(Branch *m, V3 a, V3 b, V3 side, double w0, double w1, double tilt) {
    for (int i = 1; i >= -1; i -= 2) {
        V3 e0 = plus(offset3(a, side, i * w0), vertical(w0 * tilt));
        V3 e1 = plus(offset3(b, side, i * w1), vertical(w1 * tilt));
        sheet(m, a, b, e1, e0);
    }
}
static V3 frond_point(V3 base, V3 out, double el, double len, double droop, double t) {
    return plus(offset3(base, out, len * t * cos(el)), vertical(len * (t * sin(el) - droop * t * t)));
}
static void frond(Plant *c, V3 base, double az, double el, double len, double width, double droop, bool fan) {
    V3 out = outward(az, 1, 0), side = point3(-out.z, 0, out.x), prev = base;
    Branch *m = &c->part[LEAVES];
    double w = 0;
    int count0 = fan ? 6 : 8;
    for (int i = 1; i <= count0; i++) {
        double t = (double)i / count0 * (fan ? .42 : 1);
        V3 p = frond_point(base, out, el, len, droop, t);
        if (fan)
            sheet(m, offset3(prev, side, -.6), offset3(p, side, -.6), offset3(p, side, .6),
                  offset3(prev, side, .6));
        else {
            double next = width * pow(sin(PI * fmin(1, t * 1.05)), .6);
            half_leaves(m, prev, p, side, w, next, -.35);
            w = next;
        }
        prev = p;
    }
    if (!fan)
        return;
    V3 hub = prev, fwd = normalized(diff3(frond_point(base, out, el, len, droop, .47), hub));
    double r = len * .58 * .75;
    V3 up = normalized(normal3(side, fwd));
    if (up.y < 0)
        up = times(up, -1);
    double twist = sample(c, -.25, .25);
    for (int k = 0; k <= 14; k++) {
        double a = -PI * .62 + k / 14. * PI * 1.24 + twist;
        double sn = sin(a), cs = cos(a);
        V3 p = offset3(offset3(hub, side, sn * r), up, cs * r * .85);
        p = plus(offset3(p, fwd, (k % 2 ? 1 : -1) * r * .06 + r * .35 * (1 - cs)),
                 vertical(-r * .35 * sn * sn));
        if (k)
            leaf(m, hub, prev, p);
        prev = p;
    }
}
static void palm(Plant *c, bool fan) {
    double crown = c->spread * .5, h = c->height;
    double top = fmax(h * .25, h - crown * (fan ? .9 : .75)), r = clamp(h * .012 + 2, 2.5, 12);
    double x = sample(c, -1, 1);
    V3 lean = normalized(point3(x, 0, sample(c, -1, 1)));
    lean = times(lean, top * sample(c, .02, .07));
    V3 prev = vertical(-2);
    for (int i = 1; i <= 8; i++) {
        double t = i / 8.;
        V3 p = point3(lean.x * t * t, top * t, lean.z * t * t);
        double r0 = r * (1.25 - .3 * (t - .125)), r1 = r * (1.25 - .3 * t);
        limb(&c->part[BARK], prev, p, r0 * (i == 1 ? 1.25 : 1), r1, 8);
        prev = p;
    }
    blob(c, BARK, plus(prev, vertical(r * .8)), r * 1.3, r * 2, r * 1.3, true, .12, -INFINITY);
    V3 base = plus(prev, vertical(r * 1.6));
    int n = fan ? 21 : 14;
    for (int i = 0; i < n; i++) {
        double az = (double)i / n * PI * 2 + sample(c, -.2, .2);
        int layer = i % 3;
        double el = fan ? (layer == 0 ? 1.2 : layer == 1 ? .6 : -.05) : (layer == 0 ? 1 : layer == 1 ? .45 : 0);
        double len = crown * sample(c, 1, 1.15) * (layer == 0 ? .85 : 1);
        el += sample(c, -.1, .1);
        double droop = fan ? .25 : sample(c, .45, .7);
        frond(c, base, az, el, len, len * (fan ? .5 : .11), droop, fan);
    }
}
static void mound(Plant *c) {
    if (c->bare) {
        bare_shrub(c);
        return;
    }
    double s = c->spread, h = c->height, rx = s * .5, cy = h * .48;
    const char *name = id(c->species);
    bool dense = SAME(name, "boxwood");
    for (int i = 0; i < (dense ? 12 : 9); i++) {
        double a = sample(c, 0, 2 * PI);
        double rr = i == 0 ? 0 : rx * sample(c, .25, .55);
        V3 p = outward(a, rr, cy + sample(c, -.1, .18) * h);
        double k = sample(c, .42, .55);
        blob(c, LEAVES, p, rx * k, h * .42, rx * k, true, dense ? .08 : .2, .5);
    }
    if (!c->flowering)
        return;
    V3 center = vertical(cy);
    if (SAME(name, "hydrangea"))
        blossoms(c, center, rx * .95, h * .5, 13, fmin(s, h) * .12, -.1);
    else if (SAME(name, "knock-out-rose"))
        blossoms(c, center, rx * .95, h * .5, 24, s * .045, -.2);
    else
        blossoms(c, center, rx * .96, h * .52, 46, s * .035, -.3);
}
static void upright(Plant *c) {
    double s = c->spread, h = c->height, rx = s / 2;
    for (int i = 0; i < 5; i++) {
        double a = sample(c, 0, 2 * PI);
        V3 top = outward(a, rx * .4, h * .55);
        limb(&c->part[BARK], outward(a, 2, 0), top, fmax(.6, s * .012), fmax(.3, s * .006), 5);
    }
    if (c->bare) {
        bare_shrub(c);
        return;
    }
    for (int i = 0; i < 22; i++) {
        double t = i < 6 ? sample(c, .12, .35) : sample(c, .3, .88);
        double a = sample(c, 0, 2 * PI);
        double rr = rx * (.2 + .6 * t) * sample(c, .5, 1);
        double r = fmin(rx * sample(c, .3, .42), h * .2);
        blob(c, LEAVES, outward(a, rr, h * t), r, r * .95, r, true, .22, -INFINITY);
    }
    if (c->flowering)
        for (int i = 0; i < 22; i++) {
            V3 u = above(c, .15);
            V3 p = point3(u.x * rx * .82, h * .58 + u.y * h * .34, u.z * rx * .82);
            spindle(&c->part[BLOOM], p, point3(u.x * .4, 1, u.z * .4), fmax(2, s * .12), fmax(.8, s * .035));
        }
}

typedef struct {
    V3 tip, dir;
} Blade;
static V3 blade_point(V3 base, V3 out, double len, double tilt, double arch, double t) {
    double reach = len * sin(tilt) * t * (1 + arch * t);
    return plus(offset3(base, out, reach),
                vertical(len * cos(tilt) * t - arch * len * .45 * t * t * sin(tilt)));
}
static void blades(Plant *c, int part, int n, double s, double h, double width, double lo, double hi,
                   double arch, double spread, Blade *tips) {
    for (int i = 0; i < n; i++) {
        V3 out = outward(sample(c, 0, 2 * PI), 1, 0), side = point3(-out.z, 0, out.x);
        double x = out.x * s * spread * mulberry_next(&c->seed);
        V3 base = point3(x, 0, out.z * s * spread * mulberry_next(&c->seed)), prev = base;
        double tilt = sample(c, lo, hi);
        double len = h * sample(c, .7, 1.05);
        for (int k = 1; k <= 4; k++) {
            double t = k / 4.;
            V3 p = blade_point(base, out, len, tilt, arch, t);
            strip(&c->part[part], prev, p, side, width * (1.25 - t), width * (1 - t));
            prev = p;
        }
        if (tips)
            tips[i] = (Blade){prev, normalized(diff3(prev, blade_point(base, out, len, tilt, arch, .85)))};
    }
}
static void grass(Plant *c) {
    double s = c->spread, h = c->height;
    bool fountain =
        is(c->species, "id", "fountain-grass") || (!is(c->species, "id", "feather-reed-grass") && s >= h * .6);
    int n = (int)round(clamp(60 * (s / 30), 50, 110));
    double w = fmax(.3, s * .014);
    if (fountain) {
        blades(c, LEAVES, n, s, h * (c->flowering ? .8 : 1), w, .35, 1.15, 1.1, .1, NULL);
        if (!c->flowering)
            return;
        Blade stems[20];
        blades(c, BLOOM, COUNT(stems), s, h, w * .35, .25, .9, .9, .1, stems);
        for (int i = 0; i < COUNT(stems); i++) {
            V3 d = stems[i].dir;
            spindle(&c->part[BLOOM], offset3(stems[i].tip, d, -s * .05), d, s * .14, s * .028);
        }
    } else {
        blades(c, LEAVES, n, s, h * (c->flowering ? .5 : 1), w, .08, .5, .4, .1, NULL);
        if (!c->flowering)
            return;
        for (int i = 0; i < 26; i++) {
            double a = sample(c, 0, 2 * PI);
            double lean = sample(c, .02, .12);
            V3 base = outward(a, s * .06, 0), top = outward(a, h * lean, h * sample(c, .88, 1));
            limb(&c->part[BLOOM], base, top, .16, .1, 3);
            V3 d = normalized(diff3(top, base));
            spindle(&c->part[BLOOM], offset3(top, d, -h * .09), d, h * .2, fmax(.35, s * .022));
        }
    }
}
static void hosta(Plant *c) {
    double s = c->spread, h = c->height;
    for (int i = 0; i < 18; i++) {
        double az = i * 2.399 + sample(c, -.15, .15);
        V3 out = outward(az, 1, 0), side = point3(-out.z, 0, out.x);
        double len = s * .5 * (i < 6 ? .62 : sample(c, .85, 1));
        double rise = h * (i < 6 ? .62 : .42), width = len * .42;
        V3 prev = {0}, bottom = {0};
        double w = 0;
        for (int k = 0; k <= 6; k++) {
            double t = .25 + .75 * k / 6.;
            double w1 = width * sin(PI * pow((t - .25) / .75, .75));
            V3 p = plus(times(out, len * t), vertical(rise * sin(PI * t * .85) * (1.1 - .35 * t)));
            if (k)
                half_leaves(&c->part[LEAVES], prev, p, side, w, w1, .3);
            else
                bottom = p;
            prev = p;
            w = w1;
        }
        limb(&c->part[LEAVES], vertical(0), bottom, .35, .3, 4);
    }
    if (c->flowering)
        for (int i = 0; i < 4; i++) {
            double a = sample(c, 0, 2 * PI);
            V3 top = outward(a, s * .12, h);
            limb(&c->part[LEAVES], vertical(0), top, .25, .18, 4);
            for (int k = 0; k < 5; k++)
                blob(c, BLOOM, plus(top, outward(a + k, s * .015, -k * h * .07)), s * .022, h * .045, s * .022,
                     false, .1, -INFINITY);
        }
}
static void fern(Plant *c) {
    for (int i = 0; i < 16; i++) {
        double a = i / 16. * PI * 2 + sample(c, -.2, .2);
        double el = i % 3 == 0 ? sample(c, 1.2, 1.35) : sample(c, .95, 1.15);
        double len = hypot(c->height, c->spread / 2) * sample(c, .85, 1);
        double droop = sample(c, .45, .7);
        frond(c, vertical(0), a, el, len, len * .1, droop, false);
    }
}
static void spikes(Plant *c, bool strappy) {
    double s = c->spread, h = c->height;
    if (strappy)
        blades(c, LEAVES, 48, s, h * .85, fmax(.4, s * .035), .25, 1.1, 1, .1, NULL);
    else
        blades(c, LEAVES, 70, s * .9, h * .45, fmax(.2, s * .012), .2, 1.1, .5, .18, NULL);
    for (int i = 0; i < (strappy ? 11 : 40); i++) {
        V3 u = above(c, strappy ? .45 : .3);
        if (strappy) {
            V3 top = point3(u.x * s * .3, h * sample(c, .85, 1), u.z * s * .3);
            limb(&c->part[LEAVES], vertical(h * .15), top, .18, .14, 3);
            stem(&c->part[BLOOM], offset3(top, u, s * .04), to_direction(times(u, -1)), s * .1, s * .065, 0, 7,
                 false);
        } else {
            V3 base = point3(u.x * s * .1, h * .2, u.z * s * .1);
            V3 top = point3(u.x * s * .5, h * sample(c, .82, 1), u.z * s * .5);
            limb(&c->part[LEAVES], base, top, .14, .1, 3);
            V3 dir = normalized(diff3(top, base));
            spindle(&c->part[BLOOM], offset3(top, dir, -h * .05), dir, h * .16, fmax(.3, s * .02));
        }
    }
}
static void flower_center(Branch *m, V3 top, double r) {
    V3 p[6][9];
    for (int j = 0; j <= 5; j++)
        for (int k = 0; k <= 8; k++) {
            double a = k / 8. * 2 * PI, t = j / 5. * PI * .5;
            V3 u = point3(-r * cos(a) * sin(t), r * cos(t), r * sin(a) * sin(t));
            p[j][k] = rounded3(plus(top, rounded3(u)));
        }
    for (int j = 0; j < 5; j++)
        for (int k = 0; k < 8; k++) {
            if (j)
                face(m, p[j][k + 1], p[j][k], p[j + 1][k + 1]);
            face(m, p[j][k], p[j + 1][k], p[j + 1][k + 1]);
        }
}
static void flowers(Plant *c) {
    double s = c->spread, h = c->height;
    for (int i = 0; i < 6; i++) {
        double a = sample(c, 0, 2 * PI);
        double rr = s * sample(c, .05, .2);
        V3 p = outward(a, rr, h * sample(c, .15, .4));
        blob(c, LEAVES, p, s * .24, h * .17, s * .24, true, .22, .3);
    }
    for (int i = 0; i < 11; i++) {
        V3 u = above(c, .5);
        V3 top = point3(u.x * s * .42, h * sample(c, .8, 1), u.z * s * .42);
        limb(&c->part[LEAVES], point3(u.x * s * .1, h * .3, u.z * s * .1), top, .2, .15, 4);
        double r = fmax(1.2, s * .09);
        stem(&c->part[BLOOM], plus(top, vertical(-r * .1)), to_direction(vertical(1)), r * .25, r * .55, r, 12,
             true);
        flower_center(&c->part[BARK], top, r * .38);
    }
}
static void groundcover(Plant *c) {
    double s = c->spread, h = c->height;
    int n = (int)round(clamp(s / 5, 6, 34));
    for (int i = 0; i < n; i++) {
        double a = sample(c, 0, 2 * PI);
        double rr = s * .5 * sqrt(mulberry_next(&c->seed)) * .75;
        double r = s * sample(c, .12, .2);
        blob(c, LEAVES, outward(a, rr, h * .45), r, h * .55, r, true, .35, .2);
    }
    if (c->flowering)
        for (int i = 0; i < n * 6; i++) {
            double a = sample(c, 0, 2 * PI);
            double rr = s * .5 * sqrt(mulberry_next(&c->seed)) * .85;
            double r = fmax(.6, s * .032);
            V3 p = outward(a, rr, h * sample(c, .75, .95));
            blob(c, BLOOM, p, r, r * .6, r, false, .1, -INFINITY);
        }
}

static bool woody(Json *sp) {
    return is(sp, "type", "deciduous-tree") || is(sp, "type", "shrub");
}
static void grow(Plant *c, Json *sp, double width, double depth, double height, unsigned seed, bool bare,
                 bool bloom) {
    static INIT_ONCE init = INIT_ONCE_STATIC_INIT;
    InitOnceExecuteOnce(&init, make_spheres, NULL, NULL);
    c->species = sp;
    c->seed = seed ? seed : 0x9e3779b9u;
    c->spread = fmax(2, fmax(width, depth));
    c->height = fmax(2, height);
    c->bare = bare;
    c->flowering = *text(sp, "flower") != 0;
    const char *form = text(sp, "form");
    if (SAME(form, "conical"))
        conifer(c);
    else if (SAME(form, "pine"))
        pine(c);
    else if (SAME(form, "columnar"))
        columnar(c);
    else if (SAME(form, "palm-fan") || SAME(form, "palm-feather"))
        palm(c, SAME(form, "palm-fan"));
    else if (SAME(form, "mound"))
        mound(c);
    else if (SAME(form, "upright-shrub"))
        upright(c);
    else if (SAME(form, "grass"))
        grass(c);
    else if (SAME(form, "hosta"))
        hosta(c);
    else if (SAME(form, "fern"))
        fern(c);
    else if (SAME(form, "spiky") || SAME(form, "strappy"))
        spikes(c, SAME(form, "strappy"));
    else if (SAME(form, "clump-flower"))
        flowers(c);
    else if (SAME(form, "mat"))
        groundcover(c);
    else
        broadleaf(c, form);
    if (!bloom || bare)
        c->part[BLOOM].n = 0;

    /* Center the canopy without moving the root. Stretch each axis separately
       so plan and elevation views agree even after a manual resize. */
    bool tree = is(sp, "type", "deciduous-tree") || is(sp, "type", "evergreen-tree") || is(sp, "type", "palm");
    double x0 = INFINITY, z0 = INFINITY, x1 = -INFINITY, z1 = -INFINITY, y0 = INFINITY;
    for (int j = 0; j < PARTS; j++) {
        if (c->part[LEAVES].n && j != LEAVES)
            continue;
        for (int i = 0; i < c->part[j].n; i++) {
            V3 q = c->part[j].p[i];
            x0 = fmin(x0, q.x);
            x1 = fmax(x1, q.x);
            z0 = fmin(z0, q.z);
            z1 = fmax(z1, q.z);
            y0 = fmin(y0, q.y);
        }
    }
    double dx = (x0 + x1) * .5, dz = (z0 + z1) * .5, base = tree ? fmax(1, y0) : 0;
    double ex = .001, ez = .001, ey = .001;
    for (int j = 0; j < PARTS; j++)
        for (int i = 0; i < c->part[j].n; i++) {
            V3 *q = &c->part[j].p[i];
            double k = base > 0 ? clamp(q->y / base, 0, 1) : 1;
            q->x -= dx * k;
            q->z -= dz * k;
            ex = fmax(ex, fabs(q->x));
            ez = fmax(ez, fabs(q->z));
            ey = fmax(ey, q->y);
        }
    double sx = fmax(.001, width) * .5 / ex, sz = fmax(.001, depth) * .5 / ez, sy = fmax(.001, height) / ey;
    for (int j = 0; j < PARTS; j++)
        for (int i = 0; i < c->part[j].n; i++) {
            V3 *q = &c->part[j].p[i];
            *q = rounded3(point3(q->x * sx, q->y * sy, q->z * sz));
        }
}
static bool plant_blooms(Json *p, Json *sp) {
    const char *season = text(p, "plantSeason");
    if (!*season || SAME(season, "growing"))
        return true;
    Json *blooms = get(sp, "blooms");
    EACH (blooms, i) {
        const char *b = str(at(blooms, i));
        if (*b && b[0] + ('a' - 'A') == *season && SAME(b + 1, season + 1))
            return true;
    }
    return false;
}

/* Plant pictures use a temporary orthographic depth buffer. Combine adjacent
   pixels into rectangles to keep the silhouette for picking and printed views. */
enum { PIXELS = 256, SHADES = 6 };
typedef struct {
    float z;
    int ink;
} Pixel;
typedef struct {
    unsigned short left, top, right, bottom, ink;
} Patch;
typedef struct {
    float x, y, z;
} Vertex;
typedef struct {
    char name[64];
    unsigned seed;
    double width, depth, height;
    bool image, bare, bloom;
} PlantKey;
typedef struct {
    PlantKey key;
    LONG refs;
    size_t bytes;
    Vertex *points;
    Patch *patch;
    int pixels, patches, n[PARTS];
} PlantMesh;
static void draw_patch(Pixel *grid, int rows, double h, int part, V3 a, V3 b, V3 d) {
    V3 normal = normalized(normal3(diff3(b, a), diff3(d, a)));
    if (normal.z < 0)
        normal = times(normal, -1);
    double light = dot3(normal, normalized(point3(-60, 160, 140)));
    int ink = 1 + SHADES * part + (int)round(clamp(.2 + .15 * normal.y + .65 * light, 0, 1) * (SHADES - 1));
    V pa = v((.5 + a.x * .01) * PIXELS, a.y / h * rows);
    V pb = v((.5 + b.x * .01) * PIXELS, b.y / h * rows);
    V pd = v((.5 + d.x * .01) * PIXELS, d.y / h * rows);
    V u = sub(pb, pa), v0 = sub(pd, pa);
    double det = cross(u, v0);
    if (fabs(det) < 1e-8)
        return;
    int left = (int)clamp(floor(fmin(pa.x, fmin(pb.x, pd.x))), 0, PIXELS);
    int right = (int)clamp(ceil(fmax(pa.x, fmax(pb.x, pd.x))), 0, PIXELS);
    int low = (int)clamp(floor(fmin(pa.y, fmin(pb.y, pd.y))), 0, rows);
    int high = (int)clamp(ceil(fmax(pa.y, fmax(pb.y, pd.y))), 0, rows);
    for (int y = low; y < high; y++)
        for (int x = left; x < right; x++) {
            V v1 = sub(v(x + .5, y + .5), pa);
            double xb = cross(v1, v0) / det, xd = cross(u, v1) / det;
            if (xb < 0 || xd < 0 || xb + xd > 1)
                continue;
            float z = (float)(a.z + xb * (b.z - a.z) + xd * (d.z - a.z));
            Pixel *g = grid + x + PIXELS * y;
            if (!g->ink || z > g->z)
                *g = (Pixel){z, ink};
        }
}
static void picture(PlantMesh *m, Plant *c) {
    int rows = m->pixels = (int)clamp(round(PIXELS * m->key.height * .01), 64, 1024);
    Pixel *grid = calloc((size_t)rows * PIXELS, sizeof(*grid));
    if (!grid)
        return;
    for (int j = 0; j < PARTS; j++) {
        V3 *p = c->part[j].p;
        for (int i = 0; i < c->part[j].n; i += 3)
            draw_patch(grid, rows, m->key.height, j, p[i], p[i + 1], p[i + 2]);
    }
    int cap = 0;
    for (int y = 0; y < rows; y++)
        for (int x = 0; x < PIXELS;) {
            int ink = grid[y * PIXELS + x].ink;
            if (!ink) {
                x++;
                continue;
            }
            int to = x + 1;
            while (to < PIXELS && grid[y * PIXELS + to].ink == ink)
                to++;
            int end = y + 1;
            while (end < rows) {
                int j = x;
                while (j < to && grid[end * PIXELS + j].ink == ink)
                    j++;
                if (j != to)
                    break;
                for (j = x; j < to; j++)
                    grid[end * PIXELS + j].ink = 0;
                end++;
            }
            if (m->patches == cap) {
                cap = cap ? cap * 2 : 512;
                m->patch = resize(m->patch, sizeof(*m->patch) * (size_t)cap);
            }
            m->patch[m->patches++] = (Patch){(unsigned short)x, (unsigned short)y, (unsigned short)to,
                                             (unsigned short)end, (unsigned short)(ink - 1)};
            x = to;
        }
    free(grid);
    if (m->patches) {
        size_t bytes = sizeof(*m->patch) * (size_t)m->patches;
        m->patch = resize(m->patch, bytes);
        m->bytes += bytes;
    }
}
static void release_mesh(PlantMesh *m) {
    if (m && InterlockedDecrement(&m->refs) == 0) {
        free(m->points);
        free(m->patch);
        free(m);
    }
}
static PlantMesh *build_mesh(PlantKey key, Json *sp) {
    PlantMesh *m = resize(NULL, sizeof(*m));
    *m = (PlantMesh){.key = key, .refs = 1, .bytes = sizeof(*m)};
    Plant c = {0};
    grow(&c, sp, key.width, key.depth, key.height, key.seed, key.bare, key.bloom);
    if (key.image)
        picture(m, &c);
    else {
        int n = 0;
        for (int i = 0; i < PARTS; i++) {
            m->n[i] = c.part[i].n;
            n += m->n[i];
        }
        m->bytes += (size_t)n * sizeof(Vertex);
        m->points = resize(NULL, (size_t)n * sizeof(Vertex));
        int k = 0;
        for (int j = 0; j < PARTS; j++)
            for (int i = 0; i < c.part[j].n; i++) {
                V3 p = c.part[j].p[i];
                m->points[k++] = (Vertex){(float)p.x, (float)p.y, (float)p.z};
            }
    }
    for (int j = 0; j < PARTS; j++)
        free(c.part[j].p);
    return m;
}
static bool key_equal(const PlantKey *a, const PlantKey *b) {
    return a->seed == b->seed && a->width == b->width && a->depth == b->depth && a->height == b->height &&
           a->image == b->image && a->bare == b->bare && a->bloom == b->bloom && SAME(a->name, b->name);
}
/* Render workers may hold an immutable mesh after it leaves the cache.
   Never hold the cache lock while generating geometry or calling a renderer. */
enum { MESH_LIMIT = 24 * 1024 * 1024 };
static SRWLOCK mesh_lock = SRWLOCK_INIT;
static PlantMesh *saved[256];
static int used_meshes;
static size_t mesh_bytes;
void clear_plant_models(void) {
    AcquireSRWLockExclusive(&mesh_lock);
    while (used_meshes)
        release_mesh(saved[--used_meshes]);
    mesh_bytes = 0;
    ReleaseSRWLockExclusive(&mesh_lock);
}
static PlantMesh *plant_mesh(PlantKey key, Json *sp) {
    PlantMesh *m = NULL;
    if (strlen(id(sp)) >= sizeof(key.name))
        return build_mesh(key, sp);
    strcpy_s(key.name, sizeof key.name, id(sp));
    for (;;) {
        AcquireSRWLockExclusive(&mesh_lock);
        for (int i = used_meshes - 1; i >= 0; i--) {
            PlantMesh *hit = saved[i];
            if (key_equal(&key, &hit->key)) {
                memmove(saved + i, saved + i + 1, (size_t)(used_meshes - i - 1) * sizeof(*saved));
                saved[used_meshes - 1] = hit;
                InterlockedIncrement(&hit->refs);
                ReleaseSRWLockExclusive(&mesh_lock);
                release_mesh(m);
                return hit;
            }
        }
        if (m)
            break;
        ReleaseSRWLockExclusive(&mesh_lock);
        m = build_mesh(key, sp);
        if (m->bytes > MESH_LIMIT || (key.image && !m->patches))
            return m;
    }
    while (used_meshes > 0 && (used_meshes == COUNT(saved) || mesh_bytes + m->bytes > MESH_LIMIT)) {
        mesh_bytes -= saved[0]->bytes;
        release_mesh(saved[0]);
        memmove(saved, saved + 1, (size_t)--used_meshes * sizeof(*saved));
    }
    saved[used_meshes++] = m;
    mesh_bytes += m->bytes;
    InterlockedIncrement(&m->refs);
    ReleaseSRWLockExclusive(&mesh_lock);
    return m;
}
static void show_picture(Scene *s, Json *o, double base, const PlantMesh *m, const uint32_t *colors) {
    double width = fmax(num(o, "width"), num(o, "depth")), height = num(o, "height");
    Json *props = get(o, "props");
    V center = xy(o);
    double r = num(o, "rotation");
    if (option(props, "facesCamera", true)) {
        s->turning_plants = true;
        V d = sub(s->camera, center);
        if (s->camera_known && length(d) > 1e-5)
            r = atan2(-d.x, d.y);
    }
    bool reverse = flag(props, "reverse") != flag(o, "mirrored");
    V axis = rotate(v((reverse ? -width : width) / PIXELS, 0), r);
    uint32_t tint[PARTS * SHADES];
    for (int i = 0; i < COUNT(tint); i++) {
        unsigned shade = 145 + 22 * (i % SHADES);
        tint[i] = rgb_times(colors[i / SHADES], shade * 0x010101u);
    }
    for (int i = 0; i < m->patches; i++) {
        Patch p = m->patch[i];
        V a = add(center, mul(axis, p.left - PIXELS * .5)), b = add(center, mul(axis, p.right - PIXELS * .5));
        double lo = base + height * p.top / m->pixels, hi = base + height * p.bottom / m->pixels;
        model_quad(s, point3(a.x, lo, a.y), point3(b.x, lo, b.y), point3(b.x, hi, b.y), point3(a.x, hi, a.y),
                   tint[p.ink]);
    }
}
void plant_model(Scene *s, Json *o, Json *def, double base) {
    Json *sp = get(def, "plant"), *props = get(o, "props");
    double w = num(o, "width"), d = num(o, "depth"), h = num(o, "height");
    if (w <= 0 || d <= 0 || h <= 0)
        return;
    if (s->level == site_floor(s->plan) && option(props, "followTerrain", true))
        base = landscape_height(s->ground, xy(o), number(settings(s->plan), "grade", grade_height(s->plan))) +
               num(o, "elevation");
    bool winter = is(s->plan, "plantSeason", "winter"), deciduous = !flag(sp, "evergreen");
    bool bare = winter && deciduous && woody(sp);
    bool fall = deciduous && !bare && (winter || is(s->plan, "plantSeason", "fall"));
    PlantKey key = {.seed = plant_seed(id(o)),
                    .width = w,
                    .depth = d,
                    .height = h,
                    .bare = bare,
                    .bloom = plant_blooms(s->plan, sp),
                    .image = is(props, "render", "image")};
    if (key.image) {
        key.seed = 0x9e37 + (key.seed % 3) * 7919u;
        key.width = key.depth = 100;
        key.height = 100 * clamp(round(h / fmax(1, fmax(w, d)) * 8) / 8, .15, 6);
    }
    PlantMesh *m = plant_mesh(key, sp);
    const char *slots[PARTS] = {"trunk", fall ? "fall" : "foliage", "flowers"};
    if (key.image) {
        uint32_t colors[PARTS];
        for (int i = 0; i < PARTS; i++)
            colors[i] = plan_color(s->lib, s->plan, text(get(def, "slots"), slots[i]), 0xc8b49c);
        show_picture(s, o, base, m, colors);
    } else {
        V center = xy(o), axis = rotate(v(1, 0), num(o, "rotation")), side = perp(axis);
        if (flag(o, "mirrored"))
            axis = mul(axis, -1);
        const Vertex *p = m->points;
        for (int j = 0; j < PARTS; j++) {
            if (!m->n[j])
                continue;
            uint32_t rgb = surface_finish(s, o, slots[j], text(get(def, "slots"), slots[j]), 0xc8b49c);
            for (int i = 0; i < m->n[j]; i += 3, p += 3) {
                V3 tri[3];
                for (int k = 0; k < 3; k++) {
                    V t = add(center, add(mul(axis, p[k].x), mul(side, p[k].z)));
                    tri[k] = point3(t.x, base + p[k].y, t.y);
                }
                s->triangle(s->user, tri[0], tri[1], tri[2], rgb);
            }
        }
    }
    release_mesh(m);
}
