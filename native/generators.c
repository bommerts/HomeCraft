#include "desktop.h"

// Each generator works in a 512-unit repeating square, independently of the
// preview or render resolution. Keep colour and surface height separate.
typedef struct {
    MaterialMap *map;
    Json *params;
    const char *kind;
    int size;
    double step;
    unsigned seed;
} Tile;
#define TEXELS(t) for (int pixel = 0; pixel < (t)->size * (t)->size; ++pixel)
static V texel(const Tile *t, int index) {
    return v((index % t->size + .5) * t->step, (index / t->size + .5) * t->step);
}
static double sat(double x) {
    return clamp(x, 0, 1);
}
static double fract(double x) {
    return x - floor(x);
}
static double mod(double x, double d) {
    return fmod(fmod(x, d) + d, d);
}
static double smoothstep(double a, double b, double x) {
    double t = sat((x - a) / (b - a));
    return t * t * (3 - 2 * t);
}
static int units0(Json *p, const char *key, int fallback) {
    return (int)clamp(floor(number(p, key, fallback) + .5), 1, 1024);
}
static unsigned tile_seed(Json *p, int fallback) {
    return (unsigned)clamp(floor(number(p, "seed", fallback) + .5), 1, 2147483647);
}
static double param(Json *p, const char *key, double fallback) {
    return clamp(number(p, key, fallback), -4096, 4096);
}
static V3 tone(uint32_t c) {
    return (V3){((c >> 16) & 255) / 255., ((c >> 8) & 255) / 255., (c & 255) / 255.};
}
static V3 shade(Json *p, const char *key, uint32_t fallback) {
    return tone(color(text(p, key), fallback));
}
static V3 accent(Json *p, V3 base, double f) {
    return *text(p, "color2") ? shade(p, "color2", 0) : times(base, f);
}
static V3 mix(V3 a, V3 b, double w) {
    return plus(a, times(plus(b, times(a, -1)), w));
}
static unsigned channel(double a) {
    return (unsigned)nearbyint(sat(a) * 255);
}
static void ink(Tile *t, int i, V3 c, double f, double h) {
    uint32_t rgb = (channel(c.x * f) << 16) | (channel(c.y * f) << 8) | channel(c.z * f);
    t->map->pixels[i] = 0xff000000u | rgb_times(rgb, t->map->tint);
    t->map->relief[i] = (uint8_t)channel(h);
}
static unsigned rng_state(unsigned seed) {
    unsigned r = (unsigned)fmod(seed * 2654435761., 4294967296.);
    return r ? r : 1;
}

// Evaluate the four wrapped lattice entries directly. This bounds working
// storage even for the highest octaves of a fine fabric.
static double lattice(double u, double y, int cols, int rows, unsigned seed) {
    double x = fract(u / 512) * cols, t = fract(y / 512) * rows;
    int i = (int)x, j = (int)t, ix = i + 1 == cols ? 0 : i + 1, jx = j + 1 == rows ? 0 : j + 1;
    double fx = fract(x), fy = fract(t);
    fx = fx * fx * fx * (fx * (fx * 6 - 15) + 10);
    fy = fy * fy * fy * (fy * (fy * 6 - 15) + 10);
    double a = (float)hash3(i, j, seed), b = (float)hash3(ix, j, seed), c = (float)hash3(i, jx, seed),
           d = (float)hash3(ix, jx, seed);
    return a + (b - a) * fx + (c - a) * fy + (a - b - c + d) * fx * fy;
}
static double fbm_gain(double x, double y, int cols, int rows, int oct, unsigned seed, double gain) {
    double sum = 0, amp = 1, norm = 0;
    for (int i = 0; i < oct; i++) {
        sum += lattice(x, y, cols, rows, seed) * amp;
        norm += amp;
        amp *= gain;
        cols *= 2;
        rows *= 2;
        seed += 1013;
    }
    return sum / norm;
}
static double fbm(double x, double y, int cols, int rows, int oct, unsigned seed) {
    return fbm_gain(x, y, cols, rows, oct, seed, .5);
}
static double contrast(double x) {
    return sat(.5 + (x - .5) * 2.2);
}
static double white(double x, double y, unsigned seed) {
    return hash3((int)floor(x * 1.7), (int)floor(y * 1.7), seed);
}
static double wood(double x, double y, unsigned seed, int rings, double figure, double cathedral) {
    double t = y / 512 * rings + (fbm(x, y, 1, 2, 2, seed) - .5) * figure * 3 +
               (lattice(x, y, 2, 8, seed + 5) - .5) * .25;
    if (cathedral > 0)
        t += cathedral * (.25 + .75 * contrast(fbm(x, y, 1, 2, 2, seed + 41))) * fabs(sin(PI * x * 2 / 512)) *
             1.8;
    double f = fract(t), late = smoothstep(.5, .78, f) * (1 - smoothstep(.84, 1, f));
    return sat(.7 - late * .5 + (fbm(x, y, 10, 160, 2, seed + 13) - .5) * .5 +
               (fbm(x, y, 1, 3, 2, seed + 29) - .5) * .3);
}
static void grain_tile(Tile *t) {
    Json *p = t->params;
    V3 c = shade(p, "color", 0xb98a59), dark = accent(p, c, .6);
    unsigned seed = t->seed;
    int rings = units0(p, "rings", 34);
    bool vertical = option(p, "vertical", true);
    double figure = param(p, "figure", 1.2), arch = param(p, "cathedral", 0);
    TEXELS(t) {
        V q = texel(t, pixel);
        double r = wood(vertical ? q.y : q.x, vertical ? q.x : q.y, seed, rings, figure, arch);
        ink(t, pixel, mix(dark, c, r), 1, .5 + (r - .5) * .4);
    }
}
typedef struct {
    double tone, warm, x, y;
} Board;
static int compare_double(const void *a, const void *b) {
    double x = *(const double *)a, y = *(const double *)b;
    return (x > y) - (x < y);
}
static void planks_tile(Tile *t) {
    Json *p = t->params;
    double base = param(p, "base", 0);
    V3 fallback =
        get(p, "base") ? (V3){(base + 55) / 255, (base + 15) / 255, (base - 40) / 255} : (V3){.75, .56, .37};
    V3 c = get(p, "color") ? shade(p, "color", 0xc09060) : fallback, dark = accent(p, c, .62),
       joint = shade(p, "joint", 0x3b2a1d);
    unsigned seed = t->seed, rng = rng_state(seed);
    int rows = units0(p, "rows", units0(p, "planks", 16)), rings = units0(p, "rings", rows * 4);
    double variation = param(p, "variation", .12), boards = clamp(param(p, "boards", 1.6), 0, 512),
           jw = param(p, "jointWidth", 1.6), bevel = param(p, "bevel", 1.5), figure = param(p, "figure", 1.4),
           arch = param(p, "cathedral", .3), ph = 512. / rows;
    double joints[1024];
    Board data[1024];
    int last = -1, n = 0;
    TEXELS(t) {
        V q = texel(t, pixel);
        int row = (int)fmin(rows - 1, floor(q.y / ph));
        while (last < row) {
            last++;
            n = boards <= 0 ? 0 : (int)fmax(1, floor(boards * (.6 + mulberry_next(&rng) * .8) + .5));
            double start = mulberry_next(&rng) * 512;
            for (int i = 0; i < n; i++)
                joints[i] = mod(start + 512. / n * (i + (mulberry_next(&rng) - .5) * .5), 512);
            qsort(joints, (size_t)n, sizeof *joints, compare_double);
            for (int i = 0; i < n || i == 0; i++) {
                data[i].tone = 1 + (mulberry_next(&rng) * 2 - 1) * variation;
                data[i].warm = (mulberry_next(&rng) - .5) * variation * .4;
                data[i].x = mulberry_next(&rng) * 512;
                data[i].y = mulberry_next(&rng) * 512;
            }
        }
        double y = q.y - row * ph, edge = fmin(y, ph - y);
        int bi = 0;
        if (n > 0) {
            int k = 0;
            while (k < n && q.x >= joints[k])
                k++;
            bi = k ? k - 1 : n - 1;
            edge = fmin(edge, fmin(mod(q.x - joints[bi], 512), mod(joints[k % n] - q.x, 512)));
        }
        if (edge < jw / 2) {
            ink(t, pixel, joint, 1, .05);
            continue;
        }
        Board b = data[bi];
        double grain = wood(q.x + b.x, y + b.y, seed, rings, figure, arch),
               f = sat((edge - jw / 2) / fmax(bevel, .01));
        V3 rgb = mix(dark, c, grain);
        rgb.x *= 1 + b.warm;
        rgb.z *= 1 - b.warm;
        ink(t, pixel, rgb, b.tone * (.84 + .16 * f), .35 + .55 * f + (grain - .5) * .1);
    }
}

static Plank plank_at(V q, int rows, int ratio, int cols, bool chevron) {
    if (chevron) {
        double cw = 512. / (2 * cols), h = 512. / rows;
        int column = (int)floor(q.x / cw);
        double x = q.x - column * cw, tri = cw - fabs(mod(q.x, 2 * cw) - cw), ly = mod(q.y - tri, 512);
        int row = (int)floor(ly / h);
        double y = ly - row * h;
        return (Plank){x * sqrt(2), y / sqrt(2), fmin(fmin(x, cw - x) * sqrt(2), fmin(y, h - y) / sqrt(2)),
                       column * rows + row};
    }
    Plank b = herringbone(q.x / 512, q.y / 512, rows, ratio);
    double w = 512. / (((rows + ratio - 1) / ratio) * ratio * sqrt(2));
    b.edge *= 512;
    b.along *= w * ratio;
    b.across *= w;
    return b;
}
static void pattern_wood(Tile *t) {
    Json *p = t->params;
    V3 c = shade(p, "color", 0xb98a59), dark = accent(p, c, .62), joint = shade(p, "joint", 0x3b2a1d);
    unsigned seed = t->seed;
    int rows = units0(p, "rows", 8), ratio = units0(p, "ratio", 4), cols = units0(p, "cols", 2),
        rings = units0(p, "rings", 60);
    bool chevron = flag(p, "chevron");
    double variation = param(p, "variation", .12), jw = param(p, "jointWidth", 1.6);
    TEXELS(t) {
        Plank b = plank_at(texel(t, pixel), rows, ratio, cols, chevron);
        if (b.edge < jw / 2) {
            ink(t, pixel, joint, 1, .05);
            continue;
        }
        int key = b.board;
        double f = 1 + (hash3(key, 1, seed) * 2 - 1) * variation;
        double grain = wood(b.along + hash3(key, 2, seed) * 512, b.across + hash3(key, 3, seed) * 512, seed,
                            rings, 1.2, 0);
        double a = sat((b.edge - jw / 2) / 1.5);
        ink(t, pixel, mix(dark, c, grain), f * (.86 + .14 * a), .35 + .55 * a);
    }
}

typedef struct {
    int id, course;
    double left, right, top, bottom;
} UnitHit;
static UnitHit grid_hit(V q, int cols, int rows, double offset) {
    double w = 512. / cols, h = 512. / rows;
    int j = (int)floor(q.y / h);
    double x = mod(q.x - (j & 1) * offset * w, 512);
    int i = (int)floor(x / w);
    double left = x - i * w, top = q.y - j * h;
    int row = (j % rows + rows) % rows;
    return (UnitHit){row * cols + i % cols, row, left, w - left, top, h - top};
}
static double unit_edge(UnitHit u) {
    return fmin(fmin(u.left, u.right), fmin(u.top, u.bottom));
}
static void mortar(Tile *t, int pixel, V q, V3 joint, unsigned seed) {
    ink(t, pixel, joint,
        .93 + (lattice(q.x, q.y, 64, 64, seed) - .5) * .12 + (white(q.x, q.y, seed + 1) - .5) * .06, .08);
}
static void brick_tile(Tile *t) {
    Json *p = t->params;
    bool painted = flag(p, "painted"), cmu = is(p, "surface", "cmu");
    V3 c = shade(p, "color", 0x9a4a37), other = painted ? c : accent(p, c, .8);
    V3 joint = painted ? times(c, .93) : shade(p, "joint", 0xbdb5a6);
    unsigned seed = t->seed;
    int rows = units0(p, "courses", 12), cols = units0(p, "cols", 4), n = cmu ? 96 : 48;
    double offset = is(p, "bond", "stack") ? 0 : .5, jw = param(p, "jointWidth", 5),
           variation = painted ? .015 : param(p, "variation", .12);
    double flash = painted ? 0 : param(p, "flash", .25);
    TEXELS(t) {
        V q = texel(t, pixel);
        UnitHit u = grid_hit(q, cols, rows, offset);
        double edge = unit_edge(u) + (lattice(q.x, q.y, 96, 96, seed + 3) - .5) * (cmu ? 1 : 2.4);
        if (edge < jw / 2) {
            mortar(t, pixel, q, joint, seed);
            continue;
        }
        double rnd = hash3(u.id, 7, seed), sand = fbm(q.x, q.y, n, n, 2, seed + 9);
        V3 base = mix(c, other, hash3(u.id, 8, seed));
        double f = (1 + (rnd * 2 - 1) * variation) * (.9 + .2 * sand) +
                   (white(q.x, q.y, seed) - .5) * (cmu ? .12 : .07);
        if (cmu && white(q.x * .5, q.y * .5, seed + 4) > .94)
            f *= .75;
        if (flash > 0)
            f *=
                1 - flash * (1 - smoothstep(0, .7, fmin(u.left, u.right) * cols / 256)) * hash3(u.id, 11, seed);
        double a = sat((edge - jw / 2) / 3);
        ink(t, pixel, base, f * (.86 + .14 * a), .45 + .35 * a + sand * .2);
    }
}

typedef struct {
    V3 colors[64];
    int n;
} Palette;
static Palette palette_for(Json *p, const char *key, const char *fallback) {
    Palette pal = {0};
    Json *a = get(p, key);
    EACH (a, i) {
        if (pal.n >= COUNT(pal.colors))
            break;
        pal.colors[pal.n++] = tone(color(str(at(a, i)), 0x808080));
    }
    const char *src = *str(a) ? str(a) : fallback;
    if (!pal.n)
        while (src && *src && pal.n < COUNT(pal.colors)) {
            src += strspn(src, " ,#\t");
            char *end;
            uint32_t c = strtoul(src, &end, 16);
            if (end == src)
                break;
            pal.colors[pal.n++] = tone(c);
            src = end;
        }
    return pal;
}
static V3 pick_color(const Palette *p, double index) {
    return p->n ? p->colors[(int)floor(fract(index) * p->n) % p->n] : (V3){.5, .5, .5};
}
static double veins(double x, double y, unsigned seed, int count0, double warp, double sharp,
                    double secondary) {
    double t = x / 512 + y / 512 * count0 + (fbm(x, y, 3, 3, 5, seed) - .5) * warp;
    double r = pow(1 - fabs(sin(PI * t)), sharp);
    if (secondary > 0) {
        double t2 = x / 256 - y / 512 * (count0 + 1) + (fbm(x, y, 4, 4, 4, seed + 41) - .5) * warp * 1.4;
        r = fmax(r, pow(1 - fabs(sin(PI * t2)), sharp * 3) * secondary);
    }
    return r;
}

typedef struct {
    const char *kind;
    unsigned seed;
    int count, rings;
    double warp, sharp;
    V3 vein;
    Palette slate;
} TileFinish;
static TileFinish tile_finish(Json *p, unsigned seed, const char *fallback) {
    const char *kind = *text(p, "surface") ? text(p, "surface") : fallback;
    return (TileFinish){kind,
                        seed,
                        units0(p, "veins", 2),
                        units0(p, "rings", 40),
                        param(p, "warp", 2.2),
                        fmax(.01, param(p, "sharp", 7)),
                        shade(p, "vein", SAME(kind, "wood") ? 0x6b4f36 : 0x8c8c8a),
                        palette_for(p, "palette", "5f6467 4f5558 6b6559 585d5a")};
}
static V3 tile_surface(const TileFinish *f, double x, double y, V3 base, double r, double *h) {
    unsigned seed = f->seed;
    const char *k = f->kind;
    *h = 0;
    if (SAME(k, "stone")) {
        double a = contrast(fbm(x, y, 5, 5, 4, seed));
        *h = (a - .5) * .2;
        return times(base, .9 + a * .18);
    }
    if (SAME(k, "travertine")) {
        double a =
            .88 + (contrast(fbm(x, y, 4, 4, 3, seed)) - .5) * .12 + (fbm(x, y, 2, 18, 3, seed + 3) - .5) * .3;
        if (lattice(x, y, 110, 70, seed + 5) > .84) {
            a *= .74;
            *h = -.35;
        }
        return times(base, a);
    }
    if (SAME(k, "marble")) {
        double v0 = veins(x, y, seed, f->count, f->warp, f->sharp, .5);
        return times(mix(base, f->vein, v0 * .75), 1 + (fbm(x, y, 3, 3, 3, seed + 9) - .5) * .06);
    }
    if (SAME(k, "slate")) {
        double a = fbm(x, y, 3, 14, 4, seed);
        *h = (a - .5) * .5;
        return times(pick_color(&f->slate, r), .82 + a * .38);
    }
    if (SAME(k, "terracotta")) {
        double a = contrast(fbm(x, y, 4, 4, 3, seed));
        *h = (a - .5) * .2;
        return times(base, .86 + a * .22 + (white(x, y, seed) - .5) * .05);
    }
    if (SAME(k, "concrete")) {
        double a = fbm(x, y, 4, 4, 4, seed);
        *h = (a - .5) * .2;
        return times(base, .92 + (a - .5) * .16 + (white(x, y, seed) - .5) * .06);
    }
    if (SAME(k, "wood")) {
        double a = wood(x, y, seed, f->rings, 1.2, 0);
        *h = (a - .5) * .15;
        return mix(f->vein, base, a);
    }
    if (SAME(k, "zellige")) {
        double a = contrast(fbm(x + r * 512, y + r * 131, 3, 3, 3, seed));
        *h = (a - .5) * .4;
        return times(base, .82 + a * .3);
    }
    return times(base, .975 + (fbm(x, y, 24, 24, 2, seed) - .5) * .05);
}
static void tiled(Tile *t) {
    bool subway = SAME(t->kind, "subway"), checks = SAME(t->kind, "checker");
    Json *p = t->params;
    V3 c = shade(p, "color", 0xf2f0ea), other = shade(p, "color2", 0x2c2c2c),
       joint = shade(p, "joint", 0xc9c4b9);
    unsigned seed = t->seed;
    int cols = units0(p, "cols", checks ? 2 : 4), rows = units0(p, "rows", checks ? 2 : subway ? 8 : 4);
    double offset = param(p, "offset", subway ? .5 : 0), split = param(p, "mix", 0),
           jw = param(p, "jointWidth",
                      checks   ? 2
                      : subway ? 3
                               : 4);
    double variation = param(p, "variation", .04), bevel = fmax(.01, param(p, "bevel", subway ? 4 : 2));
    TileFinish finish = tile_finish(p, seed, subway ? "glazed" : "plain");
    bool checker = option(p, "checker", checks), glazed = SAME(finish.kind, "glazed") || flag(p, "glaze");
    TEXELS(t) {
        V q = texel(t, pixel);
        UnitHit u = grid_hit(q, cols, rows, offset);
        double edge = unit_edge(u);
        if (edge < jw / 2) {
            mortar(t, pixel, q, joint, seed);
            continue;
        }
        double h, r = hash3(u.id, 5, seed), a = sat((edge - jw / 2) / bevel);
        bool alternate =
            checker ? (u.id % cols) % 2 != u.course % 2 : split > 0 && hash3(u.id, 6, seed) < split;
        V3 rgb = tile_surface(&finish, q.x + hash3(u.id, 7, seed) * 512, q.y + hash3(u.id, 8, seed) * 512,
                              alternate ? other : c, r, &h);
        double f = 1 + (r * 2 - 1) * variation;
        if (glazed) {
            double lit = u.top < u.bottom ? (u.left < u.right ? 1 : .4) : u.left < u.right ? .2 : -.6;
            f *= 1 + (1 - a) * .12 * lit;
        } else
            f *= .88 + .12 * a;
        ink(t, pixel, rgb, f, .55 + .35 * a + h);
    }
}

static void round_tile(Tile *t) {
    bool penny = SAME(t->kind, "penny-tile");
    Json *p = t->params;
    unsigned seed = t->seed;
    TileFinish finish = tile_finish(p, seed, "plain");
    V3 c = shade(p, "color", 0xf3f2ee), other = shade(p, "color2", 0x3a3a3a),
       joint = shade(p, "joint", penny ? 0xbfbab0 : 0xcdc9c0);
    int pairs = units0(p, "pairs", penny ? 8 : 4), rows = (int)round(sqrt(3) * pairs);
    double radius = 512. / (3 * pairs), rowH = sqrt(3) * radius, apothem = rowH / 2,
           size = fmax(.01, param(p, "size", .84));
    double split = param(p, "mix", 0), variation = param(p, "variation", penny ? .04 : .03),
           jw = param(p, "jointWidth", 3);
    TEXELS(t) {
        V q = texel(t, pixel), hit = {0};
        double y = q.y / 512 * rows * rowH, best = INFINITY;
        int key = 0, col = (int)round(q.x / (1.5 * radius));
        for (int i = col - 1; i <= col + 1; i++) {
            double offset = (i & 1) ? rowH / 2 : 0;
            int center = (int)floor((y - offset) / rowH + .5);
            for (int j = center - 1; j <= center + 1; j++) {
                V d = v(q.x - i * 1.5 * radius, y - (j * rowH + offset));
                double dd = dot(d, d);
                if (dd < best) {
                    hit = d;
                    best = dd;
                    key = (j + rows) % rows * (2 * pairs) + (i + 2 * pairs) % (2 * pairs);
                }
            }
        }
        double edge = apothem - fmax(fabs(hit.y), fabs(hit.x) * (sqrt(3) / 2) + fabs(hit.y) * .5),
               d = sqrt(best), r = apothem * size;
        if (penny ? d > r : edge < jw / 2) {
            mortar(t, pixel, q, joint, seed);
            continue;
        }
        V3 base = split > 0 && hash3(key, 4, seed) < split ? other : c;
        double f = 1 + (hash3(key, 5, seed) * 2 - 1) * variation;
        if (penny) {
            double a = sat((r - d) / (r * .35)), lit = 1 + (-hit.x - hit.y) / (r * 1.4) * .1 * (1 - a);
            ink(t, pixel, base, f * (.86 + .14 * a) * lit, .4 + .5 * sqrt(a));
        } else {
            double h, a = sat((edge - jw / 2) / 3);
            V3 rgb = tile_surface(&finish, q.x + hash3(key, 7, seed) * 512, q.y + hash3(key, 8, seed) * 512,
                                  base, hash3(key, 9, seed), &h);
            ink(t, pixel, rgb, f * (.88 + .12 * a), .55 + .35 * a + h);
        }
    }
}

typedef struct {
    int id;
    V point;
    double f1, r, edge;
} Feature;
static Feature feature(V q, int n, int m, unsigned seed, double jitter, double stretch) {
    double cw = 512. / n, ch = 512. / m, best = INFINITY;
    int ci = (int)floor(q.x / cw), cj = (int)floor(q.y / ch);
    V delta[9];
    int count0 = 0, b = 0;
    Feature hit = {0};
    for (int j = cj - 1; j <= cj + 1; j++) {
        int y = (j % m + m) % m;
        for (int i = ci - 1; i <= ci + 1; i++) {
            int x = (i % n + n) % n;
            V offset = v((float)((.5 + (hash3(x, y, seed) - .5) * jitter) * cw),
                         (float)((.5 + (hash3(x, y, seed + 1) - .5) * jitter) * ch));
            V d = sub(q, add(v(i * cw, j * ch), offset));
            delta[count0] = v(d.x, d.y * stretch);
            double dd = dot(delta[count0], delta[count0]);
            if (dd < best) {
                best = dd;
                b = count0;
                hit.point = d;
                hit.id = y * n + x;
                hit.r = (float)hash3(x, y, seed + 2);
            }
            count0++;
        }
    }
    hit.f1 = sqrt(best);
    hit.edge = INFINITY;
    for (int i = 0; i < 9; i++)
        if (i != b) {
            double d = dist(delta[i], delta[b]);
            if (d > 1e-6)
                hit.edge = fmin(hit.edge, (dot(delta[i], delta[i]) - best) / (2 * d));
        }
    return hit;
}
typedef struct {
    double top, bottom, offset, cuts[128], values[128];
    int n;
} Course;
static Course *courses(unsigned seed, int n, double height_var, double aspect, double width_var) {
    unsigned rng = rng_state(seed);
    Course *rows = resize(NULL, (size_t)n * sizeof *rows);
    double total = 0, y = 0;
    for (int i = 0; i < n; i++) {
        rows[i].bottom = 1 + (mulberry_next(&rng) * 2 - 1) * clamp(height_var, 0, .99);
        total += rows[i].bottom;
    }
    for (int i = 0; i < n; i++) {
        Course *r = rows + i;
        r->top = y;
        r->bottom = i + 1 == n ? 512 : y + r->bottom / total * 512;
        r->n = (int)clamp(round(512 / fmax(4, (r->bottom - y) * aspect)), 1, 128);
        double sum = 0, x = 0;
        for (int k = 0; k < r->n; k++) {
            r->cuts[k] = 1 + (mulberry_next(&rng) * 2 - 1) * clamp(width_var, 0, .99);
            sum += r->cuts[k];
        }
        for (int k = 0; k < r->n; k++) {
            double w = r->cuts[k];
            r->cuts[k] = x;
            r->values[k] = mulberry_next(&rng);
            x += w / sum * 512;
        }
        r->offset = mulberry_next(&rng) * 512;
        y = r->bottom;
    }
    return rows;
}

static UnitHit course_hit(Course *rows, int n, V q, double *r) {
    int a = 0, b = n - 1;
    while (a < b) {
        int k = (a + b) / 2;
        if (q.y >= rows[k].bottom)
            a = k + 1;
        else
            b = k;
    }
    Course *row = rows + a;
    double x = mod(q.x - row->offset, 512);
    int i = 0;
    while (i + 1 < row->n && x >= row->cuts[i + 1])
        i++;
    *r = row->values[i];
    return (UnitHit){a * 64 + i,       a,
                     x - row->cuts[i], (i + 1 < row->n ? row->cuts[i + 1] : 512) - x,
                     q.y - row->top,   row->bottom - q.y};
}

static void cut_stone(Tile *t) {
    Json *p = t->params;
    bool ledge = SAME(t->kind, "ledgestone");
    unsigned seed = t->seed;
    V3 c = shade(p, "color", ledge ? 0x9d9384 : 0xb9ad98), other = accent(p, c, .82),
       joint = shade(p, "joint", ledge ? 0x2a2622 : 0xcfc8bb);
    Palette pal = palette_for(p, "palette", ledge ? "a69c8c 8c8273 b2a793 7a7268 9b8a74 c0b7a6" : "");
    int n = units0(p, "courses", ledge ? 20 : 6);
    Course *rows = courses(seed, n, ledge ? .45 : param(p, "heightVar", .35),
                           param(p, "aspect", ledge ? 7 : 2.2), ledge ? .6 : param(p, "widthVar", .45));
    double jw = param(p, "jointWidth", ledge ? 3 : 6), rough = param(p, "rough", 1),
           variation = param(p, "variation", .1), pillow = param(p, "pillow", .5);
    TEXELS(t) {
        V q = texel(t, pixel);
        double r;
        UnitHit u = course_hit(rows, n, q, &r);
        double wobble = ledge ? lattice(q.x, q.y, 64, 64, seed) : fbm(q.x, q.y, 48, 48, 2, seed + 3);
        double edge = unit_edge(u) + (wobble - .5) * (ledge ? 2 : 4 * rough);
        if (edge < jw / 2) {
            if (ledge)
                ink(t, pixel, joint, .9 + white(q.x, q.y, seed) * .2, 0);
            else
                mortar(t, pixel, q, joint, seed);
            continue;
        }
        double depth = hash3(u.id, 3, seed);
        if (ledge) {
            V3 base = mix(c, pick_color(&pal, r), .85);
            double rv = fbm(q.x, q.y, 8, 30, 3, seed + 5), f = (.72 + .36 * depth) * (.85 + .3 * rv);
            if (u.top < jw / 2 + 2)
                f *= 1.18;
            else if (u.bottom < jw / 2 + 3)
                f *= .7;
            ink(t, pixel, base, f, .25 + .6 * depth + rv * .15);
        } else {
            V3 base = pal.n ? pick_color(&pal, r) : mix(c, other, r);
            double grain = contrast(fbm(q.x + r * 512, q.y, 8, 8, 4, seed + 5)), a = sat((edge - jw / 2) / 12);
            double f =
                (1 + (depth * 2 - 1) * variation) * (.86 + .24 * grain * rough) * (1 - pillow * .25 * (1 - a));
            ink(t, pixel, base, f, .3 + .5 * a * (.5 + pillow * .5) + grain * .2 * rough);
        }
    }
    free(rows);
}
static void field_stone(Tile *t) {
    Json *p = t->params;
    V3 c = shade(p, "color", 0xa59a88), joint = shade(p, "joint", 0xc6beb0);
    Palette pal = palette_for(p, "palette", "a59a88 8f8577 b7ab96 7d776d a89276");
    unsigned seed = t->seed;
    int n = units0(p, "cells", 6), m = (int)clamp(round(n * param(p, "stretch", 1.25)), 1, 4096);
    double jw = param(p, "jointWidth", 9), pillow = param(p, "pillow", .8),
           variation = param(p, "variation", .12);
    TEXELS(t) {
        V q = texel(t, pixel);
        Feature cell = feature(q, n, m, seed, .8, 1);
        double edge = cell.edge + (fbm(q.x, q.y, 32, 32, 2, seed + 3) - .5) * 6;
        if (edge < jw / 2) {
            mortar(t, pixel, q, joint, seed);
            t->map->relief[pixel] = (uint8_t)channel(.02);
            continue;
        }
        V3 base = mix(c, pick_color(&pal, cell.r), .8);
        double a = sat((edge - jw / 2) / 22),
               rv = contrast(fbm(q.x + cell.r * 512, q.y + cell.r * 97, 10, 10, 4, seed + 5));
        double f =
            (1 + (hash3(cell.id, 3, seed) * 2 - 1) * variation) * (.8 + .25 * rv) * (1 - pillow * .3 * (1 - a));
        ink(t, pixel, base, f, .2 + .6 * sqrt(a) * pillow + rv * .2);
    }
}

static void shingles_tile(Tile *t) {
    Json *p = t->params;
    unsigned seed = t->seed;
    V3 c = shade(p, "color", 0x45464a);
    Palette pal = palette_for(p, "palette", "5b5d61 34353a 6a655c");
    int n = units0(p, "rows", 8), tabs = units0(p, "tabs", 3);
    double rh = 512. / n, variation = param(p, "variation", .1), shadow = param(p, "shadow", .55);
    Course *rows = is(p, "style", "3tab") ? NULL : courses(seed, n, 0, (512. / tabs / rh) * .55, .55);
    TEXELS(t) {
        V q = texel(t, pixel);
        double r;
        UnitHit u = rows ? course_hit(rows, n, q, &r) : grid_hit(q, tabs, n, .5);
        bool gap = fmin(u.left, u.right) < (rows ? 1.2 : 1.6);
        double lip = rows && hash3(u.id, 4, seed) < .55 ? .12 + hash3(u.id, 5, seed) * .3 : 0;
        V3 tint = pick_color(&pal, hash3(u.id, 2, seed));
        V3 base = mix(c, tint, .3 + hash3(u.id, 3, seed) * .25);
        double grain = white(q.x, q.y, seed), a = u.top / rh;
        double f = 1 + (hash3(u.id, 1, seed) * 2 - 1) * variation + (grain - .5) * .3;
        if (grain < .06)
            f *= 1.35;
        else if (grain > .95)
            f *= .6;
        if (a < .14)
            f *= 1 - shadow + shadow * a / .14;
        if (lip > 0 && a > 1 - lip)
            f *= .66;
        if (gap && a > .14 * .4)
            f *= .32;
        ink(t, pixel, base, f, gap ? .1 : .25 + .65 * a + (grain - .5) * .08);
    }
    free(rows);
}
static void seam_tile(Tile *t) {
    Json *p = t->params;
    V3 c = shade(p, "color", 0x2f3134);
    int panels = units0(p, "panels", 3), ribs = (int)clamp(round(num(p, "ribs")), 0, 1024);
    double seam = param(p, "seam", 6), pw = 512. / panels;
    unsigned seed = t->seed;
    TEXELS(t) {
        V q = texel(t, pixel);
        double x = mod(q.x, pw), f, h;
        if (x < seam) {
            f = x / seam < .5 ? 1.32 : .62;
            h = 1;
        } else if (x < seam + 3) {
            f = .8;
            h = .2;
        } else {
            double can = fbm(q.x, q.y, panels * 2, 2, 2, seed);
            f = .96 + (can - .5) * .12;
            h = .25 + can * .1;
            if (ribs > 0) {
                double pos = mod(x - seam, (pw - seam) / (ribs + 1));
                if (pos < 2) {
                    f *= pos < 1 ? 1.12 : .88;
                    h = .45;
                }
            }
        }
        f += (fbm(q.x, q.y, 2, 220, 2, seed + 3) - .5) * .04;
        ink(t, pixel, c, f, h);
    }
}
static void barrel_tile(Tile *t) {
    Json *p = t->params;
    V3 c = shade(p, "color", 0xb45f3c), other = accent(p, c, 1.15);
    int cols = units0(p, "cols", 6), rows = units0(p, "rows", 5);
    double variation = param(p, "variation", .1);
    unsigned seed = t->seed;
    TEXELS(t) {
        V q = texel(t, pixel);
        UnitHit u = grid_hit(q, cols, rows, 0);
        bool cap = (u.id % cols) % 2 == 0;
        double x = u.left * cols / 512, y = u.top * rows / 512, s = sin(PI * x);
        double f = cap ? .62 + .5 * pow(fmax(0, s), .7) - (x - .5) * .25 : .55 + .25 * (1 - s) + (x - .5) * .2;
        if (y < .12)
            f *= .5 + .5 * y / .12;
        V3 base = mix(c, other, hash3(u.id, 2, seed));
        f *= 1 + (hash3(u.id, 1, seed) * 2 - 1) * variation + (fbm(q.x, q.y, 16, 16, 3, seed + 5) - .5) * .12;
        ink(t, pixel, base, f, cap ? .45 + .55 * s : .3 * (1 - s));
    }
}
static void slate_tile(Tile *t) {
    Json *p = t->params;
    V3 c = shade(p, "color", 0x55595e);
    Palette pal = palette_for(p, "palette", "4c5156 5d6166 585560 4f5652 62656a");
    int rows = units0(p, "rows", 8), cols = units0(p, "cols", 4);
    double variation = param(p, "variation", .12), rh = 512. / rows;
    unsigned seed = t->seed;
    TEXELS(t) {
        V q = texel(t, pixel);
        UnitHit u = grid_hit(v(q.x, q.y + (lattice(q.x, 0, 48, 1, seed + 2) - .5) * 3), cols, rows, .5);
        V3 base = mix(c, pick_color(&pal, hash3(u.id, 2, seed)), .7);
        double cleft = fbm(q.x + hash3(u.id, 9, seed) * 512, q.y, 4, 18, 4, seed + 5);
        double f = (1 + (hash3(u.id, 1, seed) * 2 - 1) * variation) * (.82 + .36 * cleft);
        bool gap = fmin(u.left, u.right) < 1.5;
        if (u.top < rh * .12)
            f *= .45 + .55 * u.top / (rh * .12);
        if (gap)
            f *= .35;
        ink(t, pixel, base, f, gap ? .05 : .25 + .6 * u.top / rh + cleft * .15);
    }
}
static void shake_tile(Tile *t) {
    Json *p = t->params;
    V3 c = shade(p, "color", 0xa8794e), other = accent(p, c, .7);
    int n = units0(p, "rows", 8);
    double weathered = param(p, "weathered", 0), variation = param(p, "variation", .18),
           gap = param(p, "gap", 2.5), rh = 512. / n;
    unsigned seed = t->seed;
    Course *rows = courses(seed, n, 0, param(p, "aspect", .85), .6);
    TEXELS(t) {
        V q = texel(t, pixel);
        double r;
        UnitHit u = course_hit(rows, n, q, &r);
        if (fmin(u.left, u.right) < gap / 2) {
            ink(t, pixel, other, .35, .05);
            continue;
        }
        double streak = fbm(q.x + r * 512, q.y, 110, 5, 2, seed + 7);
        V3 base = mix(other, c, .35 + streak * .65);
        if (weathered > 0)
            base = mix(base, (V3){.56, .54, .5}, weathered * (.7 + hash3(u.id, 6, seed) * .3));
        double f = 1 + (hash3(u.id, 1, seed) * 2 - 1) * variation;
        if (u.top < rh * .16)
            f *= .5 + .5 * u.top / (rh * .16);
        if (u.bottom < 2)
            f *= 1.12;
        ink(t, pixel, base, f, .2 + .7 * u.top / rh + streak * .1);
    }
    free(rows);
}

static void lap_tile(Tile *t) {
    Json *p = t->params;
    V3 c = shade(p, "color", 0xe9e6df);
    unsigned seed = t->seed;
    bool dutch = is(p, "profile", "dutch"), vinyl = is(p, "profile", "vinyl");
    double bh = 512. / units0(p, "boards", 8), grain = param(p, "grain", .5), shadow = param(p, "shadow", .5);
    TEXELS(t) {
        V q = texel(t, pixel);
        double y = mod(q.y, bh) / bh, f, h;
        if (dutch && y < .42) {
            double a = y / .42;
            f = 1 - shadow * .55 * (1 - smoothstep(0, 1, a)) - .08 * sin(PI * a);
            h = .15 + .35 * a * a;
        } else {
            f = y < .13 ? 1 - shadow + (.94 - (1 - shadow)) * y / .13 : .94 + .08 * y;
            h = .15 + .8 * y;
        }
        if (y > .965)
            f *= 1.08;
        double g = fbm(q.x, q.y, 4, 120, 2, seed);
        f += (g - .5) * .09 * grain;
        if (vinyl)
            f += (fbm(q.x, q.y, 2, 60, 2, seed + 3) - .5) * .04;
        ink(t, pixel, c, f, h + (g - .5) * .04 * grain);
    }
}
static void batten_tile(Tile *t) {
    Json *p = t->params;
    V3 c = shade(p, "color", 0xf0eee8);
    unsigned seed = t->seed;
    double pw = 512. / units0(p, "battens", 3), width = pw * param(p, "width", .18),
           grain = param(p, "grain", .3);
    TEXELS(t) {
        V q = texel(t, pixel);
        double x = mod(q.x, pw), f = .97, h = .35;
        if (x < width) {
            f = x < 2 ? 1.08 : x > width - 3 ? .78 : 1.02;
            h = 1;
        } else if (x < width + 5) {
            f = .8 + .17 * (x - width) / 5;
            h = .3;
        }
        f += (fbm(q.x, q.y, 110, 4, 2, seed) - .5) * .08 * grain;
        ink(t, pixel, c, f, h);
    }
}
static void stucco_tile(Tile *t) {
    Json *p = t->params;
    V3 c = shade(p, "color", 0xe6dfd1);
    unsigned seed = t->seed;
    int cells = units0(p, "cells", 22) * 2;
    double rough = param(p, "roughness", .6);
    TEXELS(t) {
        V q = texel(t, pixel);
        double n = contrast(fbm_gain(q.x, q.y, cells, cells, 3, seed, .55));
        double f = .96 + (fbm(q.x, q.y, 3, 3, 3, seed + 5) - .5) * .05 + (n - .5) * .05 * rough +
                   (white(q.x, q.y, seed) - .5) * .06;
        ink(t, pixel, c, f, .3 + n * .4 * rough + smoothstep(.55, .85, n) * .3);
    }
}
static void logs_tile(Tile *t) {
    Json *p = t->params;
    V3 c = shade(p, "color", 0xb58650), dark = accent(p, c, .62), joint = shade(p, "joint", 0xd8d0c0);
    unsigned seed = t->seed;
    int rows = units0(p, "rows", 6);
    double rh = 512. / rows, chink = clamp(param(p, "chink", .1), 0, .99999);
    TEXELS(t) {
        V q = texel(t, pixel);
        int row = (int)floor(q.y / rh);
        double y = (q.y - row * rh) / rh;
        if (y < chink / 2 || y > 1 - chink / 2) {
            mortar(t, pixel, q, joint, seed);
            continue;
        }
        double a = (y - chink / 2) / (1 - chink), h = fmax(0, sin(PI * a));
        double lit = .55 + .45 * pow(h, .6) + (.5 - a) * .18, x = q.x + hash3(row, 1, seed) * 512;
        double g = wood(x, q.y, seed, rows * 5, 2, 0), f = lit * (1 + (hash3(row, 2, seed) - .5) * .12);
        if (lattice(x, q.y, 6, 80, seed + 11) > .92)
            f *= .7;
        ink(t, pixel, mix(dark, c, g), f, h);
    }
}

static void concrete_tile(Tile *t) {
    Json *p = t->params;
    bool swept = SAME(t->kind, "broom"), joints = flag(p, "joints");
    V3 c = shade(p, "color", 0xb8b4ab), joint = shade(p, "joint", 0x6d6a64);
    unsigned seed = t->seed;
    double stain = param(p, "stain", swept ? .07 : .1), pits = param(p, "pits", .5),
           broom = param(p, "broom", swept ? 1 : 0);
    TEXELS(t) {
        V q = texel(t, pixel);
        if (joints && (fmin(q.x, 512 - q.x) < 1.5 || fmin(q.y, 512 - q.y) < 1.5)) {
            ink(t, pixel, joint, 1, 0);
            continue;
        }
        double m = fbm(q.x, q.y, 16, 16, 3, seed + 3);
        double f = 1 + (fbm(q.x, q.y, 3, 3, 4, seed) - .5) * stain * 2 + (m - .5) * .06 +
                   (white(q.x, q.y, seed) - .5) * .06;
        double h = .5 + (m - .5) * .3;
        if (pits > 0 && lattice(q.x, q.y, 140, 140, seed + 5) > 1 - .06 * pits) {
            f *= .8;
            h -= .3;
        }
        if (broom > 0) {
            double a = fbm(q.x, q.y, 2, 230, 2, seed + 7);
            f += (a - .5) * .2 * broom;
            h += (a - .5) * .5 * broom;
        }
        ink(t, pixel, c, f, h);
    }
}
static void asphalt_tile(Tile *t) {
    Json *p = t->params;
    V3 c = shade(p, "color", 0x3d3d3e), aggregate = shade(p, "aggregate", 0x8f8c86);
    double density = param(p, "density", .3);
    unsigned seed = t->seed;
    TEXELS(t) {
        V q = texel(t, pixel);
        Feature cell = feature(q, 110, 110, seed, .8, 1);
        if (cell.r < density && cell.edge > .8) {
            ink(t, pixel, aggregate, .7 + hash3(cell.id, 2, seed) * .5, .7);
            continue;
        }
        double f = .9 + (fbm(q.x, q.y, 4, 4, 3, seed + 3) - .5) * .2 + (white(q.x, q.y, seed) - .5) * .12;
        ink(t, pixel, c, f, .35 + white(q.x, q.y, seed + 1) * .2);
    }
}
static void pavers_tile(Tile *t) {
    Json *p = t->params;
    V3 c = shade(p, "color", 0x9b5843), joint = shade(p, "joint", 0xcbbd9e);
    unsigned seed = t->seed;
    Palette pal = palette_for(p, "palette", "");
    TileFinish finish = tile_finish(p, seed, "terracotta");
    bool herring = !get(p, "pattern") || is(p, "pattern", "herringbone"), basket = is(p, "pattern", "basket");
    int rows = units0(p, "rows", 8), cols = units0(p, "cols", 4);
    Course *data = is(p, "pattern", "random") ? courses(seed, rows, .5, 1.3, .55) : NULL;
    double jw = param(p, "jointWidth", 3.5), variation = param(p, "variation", .12),
           offset = is(p, "pattern", "stack") ? 0 : .5;
    TEXELS(t) {
        V q = texel(t, pixel);
        int key;
        double edge;
        if (herring) {
            Plank b = plank_at(q, rows, 2, cols, false);
            key = b.board;
            edge = b.edge;
        } else if (basket) {
            double b = 512. / cols;
            int x = (int)floor(q.x / b), y = (int)floor(q.y / b);
            bool horiz = (x + y) % 2 == 0;
            double l = horiz ? q.x - x * b : q.y - y * b, s = horiz ? q.y - y * b : q.x - x * b;
            int half = s < b / 2 ? 0 : 1;
            key = (y * cols + x) * 2 + half;
            edge = fmin(fmin(l, b - l), fmin(s - half * b / 2, (half + 1) * b / 2 - s));
        } else {
            double r;
            UnitHit u = data ? course_hit(data, rows, q, &r) : grid_hit(q, cols, rows, offset);
            key = u.id;
            edge = unit_edge(u);
        }
        if (edge < jw / 2) {
            mortar(t, pixel, q, joint, seed);
            continue;
        }
        V3 base = pal.n ? pick_color(&pal, hash3(key, 2, seed)) : c;
        double a = sat((edge - jw / 2) / 4), h;
        V3 rgb = tile_surface(&finish, q.x + hash3(key, 7, seed) * 512, q.y + hash3(key, 8, seed) * 512, base,
                              hash3(key, 9, seed), &h);
        double f = (1 + (hash3(key, 1, seed) * 2 - 1) * variation) * (.8 + .2 * a);
        ink(t, pixel, rgb, f, .4 + .45 * a + h);
    }
    free(data);
}
static void gravel_tile(Tile *t) {
    Json *p = t->params;
    V3 c = shade(p, "color", 0x9d978c);
    Palette pal = palette_for(p, "palette", "a8a196 8a8379 c2bbb0 77716a b09d84 d3cdc2");
    int n = units0(p, "cells", 60);
    double rr = 512. / n * .42;
    unsigned seed = t->seed;
    TEXELS(t) {
        V q = texel(t, pixel);
        Feature cell = feature(q, n, n, seed, .85, 1);
        V3 base = mix(c, pick_color(&pal, cell.r), .75);
        if (cell.edge < 1.1) {
            ink(t, pixel, base, .28, 0);
            continue;
        }
        double dome = sqrt(sat(cell.edge / rr)), lit = 1 + (-cell.point.x - cell.point.y) / (rr * 2.5) * .35;
        ink(t, pixel, base, (.55 + .5 * dome) * lit * (.92 + white(q.x, q.y, seed) * .16), dome);
    }
}

static void mulch_tile(Tile *t) {
    Json *p = t->params;
    V3 c = shade(p, "color", 0x5a3b26);
    Palette pal = palette_for(p, "palette", "6b4429 4d3220 7d5434 3f291b 8a6142");
    int n = units0(p, "cells", 36), third = max(1, (n + 1) / 3);
    unsigned seed = t->seed;
    TEXELS(t) {
        V q = texel(t, pixel);
        bool vertical = fbm(q.x, q.y, 4, 4, 2, seed + 5) > .5;
        V uv = vertical ? v(q.y, q.x) : q;
        Feature a = feature(uv, third, n, seed + vertical, .85, 1);
        V3 base = mix(c, pick_color(&pal, hash3(a.id * 2 + vertical, 2, seed)), .8);
        if (a.edge < 1.4) {
            ink(t, pixel, base, .25, 0);
            continue;
        }
        Feature b = feature(q, n, n, seed + 9, .9, 1);
        double height = sat(a.edge / 7), fib = fbm(uv.x, uv.y, 4, 160, 2, seed + 13);
        ink(t, pixel, base, (.6 + .4 * height) * (.85 + fib * .3) * (.9 + b.r * .2), height * .8 + fib * .2);
    }
}
static void grass_tile(Tile *t) {
    Json *p = t->params;
    V3 c = shade(p, "color", 0x5f8a3a), dry = accent(p, c, 1.25);
    unsigned seed = t->seed;
    TEXELS(t) {
        V q = texel(t, pixel);
        double x = q.x, y = q.y, w = white(x, y, seed + 7), patch = fbm(x, y, 3, 3, 4, seed);
        V3 base = mix(c, dry, smoothstep(.5, .85, patch) * .08);
        double b = fmax(lattice(x, y, 170, 44, seed + 3), lattice(x, y, 60, 190, seed + 5)),
               clumps = fbm(x, y, 24, 24, 3, seed + 9);
        ink(t, pixel, base, .86 + .16 * b + (clumps - .5) * .035 + (w - .5) * .08, b * .7 + clumps * .3);
    }
}
static void soil_tile(Tile *t) {
    Json *p = t->params;
    V3 c = shade(p, "color", 0x7a5c42), other = accent(p, c, .82), stone = {.72, .68, .62};
    unsigned seed = t->seed;
    double pebbles = param(p, "pebbles", .25), grain = param(p, "grain", .14), ripples = param(p, "ripples", 0);
    TEXELS(t) {
        V q = texel(t, pixel);
        double x = q.x, y = q.y;
        if (pebbles > 0) {
            Feature cell = feature(q, 40, 40, seed + 5, .85, 1);
            if (cell.r < pebbles * .35 && cell.edge > 1) {
                double r = sat(cell.edge / 4);
                ink(t, pixel, mix(c, stone, .5), .65 + .4 * r, .6 + .4 * r);
                continue;
            }
        }
        double m = contrast(fbm(x, y, 6, 6, 4, seed)), f = .92 + (white(x, y, seed) - .5) * grain * 2,
               h = .4 + m * .3;
        if (ripples > 0) {
            double r = sin((y / 512 * 14 + (fbm(x, y, 3, 3, 3, seed + 9) - .5) * 3) * PI * 2);
            f += r * .05 * ripples;
            h += r * .2 * ripples;
        }
        ink(t, pixel, mix(other, c, m), f, h);
    }
}
static void water_tile(Tile *t) {
    Json *p = t->params;
    V3 c = shade(p, "color", 0x4d8fae), deep = accent(p, c, .6);
    unsigned seed = t->seed;
    TEXELS(t) {
        V q = texel(t, pixel);
        double x = q.x, y = q.y, w = fbm(x, y, 4, 4, 4, seed);
        double ripple = sin((x / 512 * 3 + y / 512 * 9 + (fbm(x, y, 3, 3, 3, seed + 3) - .5) * 4) * PI * 2);
        double fine = fbm(x, y, 12, 12, 3, seed + 7) - .5, glint = smoothstep(.6, 1, ripple) * .08 + fine * .08;
        ink(t, pixel, mix(deep, c, sat(.3 + w * .8)), 1 + glint, .5 + ripple * .15 + fine * .4);
    }
}
static void granite_tile(Tile *t) {
    Json *p = t->params;
    V3 c = shade(p, "color", 0x2a2a2b);
    Palette pal = palette_for(p, "palette", "8a8780 121212 5a5650 c9c4bb");
    int n = units0(p, "cells", 110), nb = max(4, (n + 2) / 4);
    unsigned seed = t->seed;
    double flecks = param(p, "flecks", .45), big = param(p, "big", 0);
    TEXELS(t) {
        V q = texel(t, pixel);
        double w = white(q.x, q.y, seed) - .5;
        if (big > 0) {
            Feature b = feature(q, nb, nb, seed + 3, .9, 1);
            if (b.r < big && b.edge > 1.2) {
                ink(t, pixel, pick_color(&pal, hash3(b.id, 2, seed)), .9 + hash3(b.id, 3, seed) * .2 + w * .06,
                    .5);
                continue;
            }
        }
        Feature a = feature(q, n, n, seed, .9, 1);
        V3 base = a.r < flecks ? pick_color(&pal, hash3(a.id, 2, seed)) : c;
        ink(t, pixel, base, .88 + hash3(a.id, 3, seed) * .24 + w * .05, .5);
    }
}
static void marble_tile(Tile *t) {
    Json *p = t->params;
    V3 c = shade(p, "color", 0xefede8), other = shade(p, "color2", 0x8e8d89),
       gold = shade(p, "color3", 0xb49a6a);
    unsigned seed = t->seed;
    int n = units0(p, "veins", 2);
    double cloud = param(p, "cloud", .06), warp = param(p, "warp", 2.2), sharp = fmax(0, param(p, "sharp", 8)),
           secondary = param(p, "secondary", .45);
    bool has_gold = get(p, "color3") != NULL;
    TEXELS(t) {
        V q = texel(t, pixel);
        double x = q.x, y = q.y, r = veins(x, y, seed, n, warp, sharp, secondary);
        V3 vein = has_gold && fbm(x, y, 2, 2, 2, seed + 11) > .55 ? gold : other;
        ink(t, pixel, mix(c, vein, r * .85), 1 + (fbm(x, y, 2, 2, 4, seed + 7) - .5) * cloud * 2, .5 - r * .05);
    }
}
static void solid_tile(Tile *t) {
    Json *p = t->params;
    bool terrazzo = SAME(t->kind, "terrazzo");
    V3 c = shade(p, "color", terrazzo ? 0xe8e4dc : 0xece9e3);
    Palette pal = palette_for(p, "palette",
                              terrazzo ? "2f2f2f 8c8a85 c7b9a1 a5523f f6f4ef 6e7d73" : "bdb8ae 8d8982 f8f7f4");
    double density = param(p, "density", terrazzo ? .5 : .25), big = param(p, "big", .18),
           cloud = param(p, "cloud", .04);
    int n = units0(p, "cells", terrazzo ? 44 : 150), nb = max(4, (n + 1) / 3);
    unsigned seed = t->seed;
    TEXELS(t) {
        V q = texel(t, pixel);
        if (terrazzo && big > 0) {
            Feature b = feature(q, nb, nb, seed + 3, .9, 1);
            if (b.r < big && b.edge > 2.5 && b.f1 < 512. / nb * .42) {
                ink(t, pixel, pick_color(&pal, hash3(b.id, 2, seed)), .92 + hash3(b.id, 3, seed) * .16, .5);
                continue;
            }
        }
        Feature a = feature(q, n, n, seed, .9, 1);
        if (a.r < density && (terrazzo ? a.edge > 1.6 : a.f1 < 512. / n * .32)) {
            ink(t, pixel, pick_color(&pal, hash3(a.id, 2, seed)), terrazzo ? .9 + hash3(a.id, 3, seed) * .2 : 1,
                .5);
        } else if (terrazzo) {
            double w = white(q.x, q.y, seed);
            V3 base = w > .97 && pal.n ? pal.colors[(int)(w * 1000) % pal.n] : c;
            ink(t, pixel, base, .97 + (fbm(q.x, q.y, 4, 4, 2, seed + 5) - .5) * .06, .5);
        } else
            ink(t, pixel, c, 1 + (fbm(q.x, q.y, 3, 3, 3, seed + 5) - .5) * cloud * 2, .5);
    }
}
static void carpet_tile(Tile *t) {
    Json *p = t->params;
    V3 c = shade(p, "color", 0xbfb3a0);
    double variation = param(p, "variation", .06), pile = param(p, "pile", .14);
    bool berber = is(p, "pattern", "berber");
    unsigned seed = t->seed;
    TEXELS(t) {
        V q = texel(t, pixel);
        double x = q.x, y = q.y, tuft = lattice(x, y, 190, 190, seed + 3);
        double f = 1 + (fbm(x, y, 6, 6, 3, seed) - .5) * variation * 2 + (tuft - .5) * pile +
                   (white(x, y, seed) - .5) * pile * .6;
        if (berber) {
            f += sin(x / 512 * PI * 2 * 64) * sin(y / 512 * PI * 2 * 96) * .06;
            if (white(x, y, seed + 9) > .93)
                f *= .82;
        }
        ink(t, pixel, c, f, .35 + tuft * .5);
    }
}
static void woven_tile(Tile *t) {
    Json *p = t->params;
    V3 c = shade(p, "color", 0xb9b4aa), other = accent(p, c, 1);
    int threads = units0(p, "threads", 96);
    double tp = 512. / threads, slub = param(p, "slub", .25), variation = param(p, "variation", .05);
    bool twill = is(p, "weave", "twill"), basket = is(p, "weave", "basket");
    unsigned seed = t->seed;
    TEXELS(t) {
        V q = texel(t, pixel);
        double x = q.x, y = q.y;
        int i = (int)floor(x / tp), j = (int)floor(y / tp), wi = i % threads, wj = j % threads;
        bool warp = twill ? (wi + wj) % 4 < 2 : basket ? ((wi >> 1) + (wj >> 1)) % 2 == 0 : (wi + wj) % 2 == 0;
        double s = sin(PI * (warp ? (x - i * tp) / tp : (y - j * tp) / tp));
        double r = warp ? lattice(i * tp, y, threads, 12, seed + 3) : lattice(x, j * tp, 12, threads, seed + 5);
        double f = (.7 + .32 * s) * (1 + (hash3(warp ? wi : wj, warp ? 1 : 2, seed) - .5) * variation * 2) *
                   (1 + (r - .5) * slub);
        ink(t, pixel, warp ? c : other, f * (1 + (fbm(x, y, 3, 3, 2, seed + 9) - .5) * .06), s);
    }
}
static void velvet_tile(Tile *t) {
    Json *p = t->params;
    V3 c = shade(p, "color", 0x2f5d4a);
    unsigned seed = t->seed;
    double sheen = param(p, "sheen", .18);
    TEXELS(t) {
        V q = texel(t, pixel);
        double m = fbm(q.x, q.y, 3, 3, 4, seed);
        ink(t, pixel, c, 1 + (m - .5) * sheen * 2 + (white(q.x, q.y, seed) - .5) * .03, m);
    }
}
static void leather_tile(Tile *t) {
    Json *p = t->params;
    V3 c = shade(p, "color", 0x6b4128);
    int n = units0(p, "cells", 64);
    double crease = param(p, "crease", .5), rr = 512. / n * .45;
    unsigned seed = t->seed;
    TEXELS(t) {
        V q = texel(t, pixel);
        Feature a = feature(q, n, n, seed, .9, 1);
        double m = sat(a.edge / rr);
        ink(t, pixel, c, (1 - crease * .22 * (1 - m)) * (1 + (fbm(q.x, q.y, 3, 3, 3, seed + 3) - .5) * .14),
            sqrt(m));
    }
}
static void paper_tile(Tile *t) {
    Json *p = t->params;
    V3 c = shade(p, "color", 0xece6d8), other = shade(p, "color2", 0xd6cbb3);
    double width = 512. / units0(p, "stripes", 6), ratio = flag(p, "pinstripe") ? .09 : param(p, "ratio", .5);
    unsigned seed = t->seed;
    TEXELS(t) {
        V q = texel(t, pixel);
        ink(t, pixel, mod(q.x, width) / width < ratio ? other : c,
            .98 + (fbm(q.x, q.y, 48, 48, 2, seed) - .5) * .05, .5);
    }
}
static void grasscloth_tile(Tile *t) {
    Json *p = t->params;
    V3 c = shade(p, "color", 0xc8b998);
    double width = 512. / units0(p, "seams", 1);
    unsigned seed = t->seed;
    TEXELS(t) {
        V q = texel(t, pixel);
        double fib = fbm(q.x, q.y, 2, 170, 3, seed),
               f = .9 + (fib - .5) * .35 + (fbm(q.x, q.y, 1, 24, 2, seed + 3) - .5) * .12;
        ink(t, pixel, c, mod(q.x, width) < 1.5 ? f * .82 : f, fib);
    }
}
static void brushed_tile(Tile *t) {
    Json *p = t->params;
    V3 c = shade(p, "color", 0xb8b6b0);
    double streak = param(p, "streak", .1);
    unsigned seed = t->seed;
    TEXELS(t) {
        V q = texel(t, pixel);
        double s = fbm(q.x, q.y, 2, 300, 2, seed);
        ink(t, pixel, c, 1 + (s - .5) * streak * 2 + (white(q.x, q.y, seed) - .5) * .02, s);
    }
}
static void spangle_tile(Tile *t) {
    Json *p = t->params;
    V3 c = shade(p, "color", 0xa9adb0);
    int n = units0(p, "cells", 9);
    double amount = param(p, "contrast", .05);
    unsigned seed = t->seed;
    TEXELS(t) {
        V q = texel(t, pixel);
        Feature a = feature(q, n, n, seed, .85, 1);
        double angle = a.r * PI, feather = sin((a.point.x * cos(angle) + a.point.y * sin(angle)) * .45) * .025;
        ink(t, pixel, c, 1 + (a.r - .5) * amount * 2 + feather + (a.edge < .8 ? -.05 : 0), .5);
    }
}
static void foliage_tile(Tile *t) {
    Json *p = t->params;
    V3 c = shade(p, "color", 0x4f7a35);
    Palette pal = palette_for(p, "palette", "4f7a35 3e6a2c 6a8f45 2f5524 7d9c4f"),
            flowers = palette_for(p, "flowers", "");
    int n = units0(p, "cells", 34), nf = (int)round(n * 1.4);
    double rr = 512. / n * .48, fr = 512. / nf * .28, density = param(p, "density", .35);
    unsigned seed = t->seed;
    TEXELS(t) {
        V q = texel(t, pixel);
        if (flowers.n) {
            Feature b = feature(q, nf, nf, seed + 7, .9, 1);
            if (b.r < density && b.f1 < fr) {
                double m = 1 - b.f1 / fr;
                ink(t, pixel, pick_color(&flowers, hash3(b.id, 2, seed)), .75 + .35 * m, .8 + .2 * m);
                continue;
            }
        }
        Feature a = feature(q, n, n, seed, .9, 1.3);
        if (a.edge < 1.3) {
            ink(t, pixel, c, .3, 0);
            continue;
        }
        double m = sat(a.edge / rr), lit = .6 + .45 * sqrt(m) - a.point.y / rr * .12,
               vein = fabs(a.point.x) < .8 && m > .3 ? 1.12 : 1;
        ink(t, pixel, mix(c, pick_color(&pal, a.r), .8), lit * vein, sqrt(m));
    }
}
static void bark_tile(Tile *t) {
    Json *p = t->params;
    V3 c = shade(p, "color", 0x6e5440), other = accent(p, c, .5);
    bool birch = is(p, "style", "birch");
    unsigned seed = t->seed;
    TEXELS(t) {
        V q = texel(t, pixel);
        double x = q.x, y = q.y;
        if (birch) {
            double dark = smoothstep(.64, .72, fbm(x, y, 3, 46, 2, seed));
            ink(t, pixel, mix(c, other, dark * .9), .9 + fbm(x, y, 2, 6, 3, seed + 3) * .14, .8 - dark * .6);
        } else {
            double r = contrast(fbm(x, y, 22, 3, 4, seed)), plates = fbm(x, y, 6, 20, 2, seed + 3),
                   furrow = smoothstep(.36, .2, r);
            ink(t, pixel, mix(c, other, furrow * .9),
                (.82 + plates * .25) * (.9 + fbm(x, y, 64, 8, 2, seed + 7) * .2),
                1 - furrow * .9 + (plates - .5) * .2);
        }
    }
}
static void fiber_tile(Tile *t) {
    Json *p = t->params;
    V3 c = shade(p, "color", 0xf0b8b0);
    bool paper = is(p, "style", "paper"), wrap = is(p, "style", "wrap");
    unsigned seed = t->seed;
    int w = wrap ? 70 : 24, h = wrap ? 10 : 6, oct = wrap ? 2 : 3;
    TEXELS(t) {
        V q = texel(t, pixel);
        double x = q.x, y = q.y;
        if (paper) {
            double a = fbm(x, y, 32, 32, 3, seed);
            ink(t, pixel, c, .985 + (a - .5) * .05, a);
        } else {
            double m = (fbm(x, y, w, h, oct, seed) + fbm(x, y, h, w, oct, seed + 3)) * .5,
                   u = white(x, y, seed) - .5;
            ink(t, pixel, c, wrap ? .96 + (m - .5) * .16 + u * .03 : .86 + m * .28 + u * .08, m);
        }
    }
}
// The two patterns originally painted with paths are filled in texture space.
// Blend subpixel scan lines before applying the material tint so relief stays
// independent of the chosen tint.
static uint32_t path_color(V3 c, double f) {
    return ((uint32_t)round(sat(c.x * f) * 255) << 16) | ((uint32_t)round(sat(c.y * f) * 255) << 8) |
           (uint32_t)round(sat(c.z * f) * 255);
}
static void path_fill(Tile *t, V *points, int count0, uint32_t col) {
    if (count0 < 3 || count0 > 128)
        return;
    double coverage[2048], cuts[128];
    double miny = t->size, maxy = 0, minx = t->size, maxx = 0;
    for (int i = 0; i < count0; i++) {
        points[i] = mul(points[i], 1 / t->step);
        minx = fmin(minx, points[i].x);
        maxx = fmax(maxx, points[i].x);
        miny = fmin(miny, points[i].y);
        maxy = fmax(maxy, points[i].y);
    }
    int left = (int)fmax(0, floor(minx)), right = (int)fmin(t->size, ceil(maxx));
    if (left >= right)
        return;
    for (int j = (int)fmax(0, floor(miny)); j < maxy && j < t->size; j++) {
        memset(coverage + left, 0, (right - left) * sizeof(double));
        for (int k = 0; k < 4; k++) {
            int nc = 0;
            double y = j + (k + .5) * .25;
            V a = points[count0 - 1];
            for (int i = 0; i < count0; i++) {
                V b = points[i];
                if ((a.y > y) != (b.y > y)) {
                    double x = a.x + (y - a.y) * (b.x - a.x) / (b.y - a.y);
                    int loc = nc++;
                    while (loc && cuts[loc - 1] > x) {
                        cuts[loc] = cuts[loc - 1];
                        loc--;
                    }
                    cuts[loc] = x;
                }
                a = b;
            }
            for (int i = 0; i + 1 < nc; i += 2) {
                double x0 = fmax(left, cuts[i]), x1 = fmin(right, cuts[i + 1]);
                for (int x = (int)x0; x < x1; x++)
                    coverage[x] += (fmin(x1, x + 1) - fmax(x0, x)) * .25;
            }
        }
        uint32_t *row = t->map->pixels + j * t->size;
        for (int x = left; x < right; x++)
            if (coverage[x] > 0)
                row[x] = coverage[x] >= 1 ? col : path_color(mix(tone(row[x]), tone(col), coverage[x]), 1);
    }
}
static void path_relief(Tile *t) {
    TEXELS(t) {
        uint32_t c = t->map->pixels[pixel];
        t->map->relief[pixel] =
            (uint8_t)nearbyint(.299 * ((c >> 16) & 255) + .587 * ((c >> 8) & 255) + .114 * (c & 255));
        t->map->pixels[pixel] = 0xff000000u | rgb_times(c, t->map->tint);
    }
}
static void osb_tile(Tile *t) {
    Json *p = t->params;
    V3 c = shade(p, "color", 0xc8a46e);
    unsigned seed = rng_state(t->seed);
    uint32_t bg = path_color(c, .92);
    TEXELS(t) t->map->pixels[pixel] = bg;
    for (int i = 0; i < 900; i++) {
        double x = mulberry_next(&seed) * 512;
        double y = mulberry_next(&seed) * 512;
        double len = 40 + mulberry_next(&seed) * 90;
        double width = 8 + mulberry_next(&seed) * 14;
        double angle = (mulberry_next(&seed) - .5) * 1.4;
        if (mulberry_next(&seed) >= .5)
            angle += PI / 8;
        uint32_t col = path_color(c, .72 + mulberry_next(&seed) * .45);
        V axis = v(cos(angle), sin(angle)), long0 = mul(axis, len * .5), side = mul(perp(axis), width * .5);
        for (int dx = -512; dx <= 512; dx += 512)
            for (int dy = -512; dy <= 512; dy += 512) {
                V center = add(v(x, y), v(dx, dy));
                if (center.x < -len || center.x > 512 + len || center.y < -len || center.y > 512 + len)
                    continue;
                V a = sub(center, long0), b = add(center, long0);
                V corners[] = {sub(a, side), sub(b, side), add(b, side), add(a, side)};
                path_fill(t, corners, 4, col);
            }
    }
    path_relief(t);
}
static void oval_path(Tile *t, V center, double w, double h, double angle, uint32_t col) {
    V outline[64];
    for (int i = 0; i < COUNT(outline); i++) {
        double a = i * (2 * PI / COUNT(outline));
        outline[i] = add(center, rotate(v(w * cos(a), h * sin(a)), angle));
    }
    path_fill(t, outline, COUNT(outline), col);
}
static void damask_path(Tile *t, V center, int sign, const V *source, int n, uint32_t col) {
    V outline[97];
    int len = 0;
    outline[len++] = source[0];
    for (int i = 0; i + 3 < n; i += 3) {
        for (int k = 1; k <= 24; k++) {
            double f = k / 24., r = 1 - f;
            V a = add(mul(source[i], r * r * r), mul(source[i + 1], 3 * r * r * f));
            V b = add(mul(source[i + 2], 3 * r * f * f), mul(source[i + 3], f * f * f));
            outline[len++] = add(a, b);
        }
    }
    for (int i = 0; i < len; i++)
        outline[i] = add(center, v(sign * outline[i].x, outline[i].y));
    path_fill(t, outline, len, col);
}
static void damask_tile(Tile *t) {
    static const V center_leaf[] = {{0, -120}, {30, -80}, {62, -30}, {46, 30}, {36, 70}, {14, 96}, {0, 120}};
    static const V scroll[] = {{40, -20}, {90, -70}, {130, -20}, {110, 30}, {98, 60},  {70, 56}, {72, 30},
                               {74, 10},  {96, 12},  {92, 26},   {100, -4}, {70, -20}, {52, 4}};
    static const V bottom[] = {{20, 96}, {60, 110}, {92, 96}, {100, 70}, {80, 88}, {50, 92}, {20, 84}};
    uint32_t bg = color(text(t->params, "color"), 0xe8e1d0), fg = color(text(t->params, "color2"), 0xd4c7a8);
    TEXELS(t) t->map->pixels[pixel] = bg;
    for (int i = 128; i < 512; i += 256)
        for (int dx = -512; dx <= 512; dx += 512)
            for (int dy = -512; dy <= 512; dy += 512) {
                V center = v(i + dx, i + dy);
                if (center.x < -150 || center.x > 662 || center.y < -150 || center.y > 662)
                    continue;
                for (int sign = 1; sign >= -1; sign -= 2) {
                    damask_path(t, center, sign, center_leaf, COUNT(center_leaf), fg);
                    damask_path(t, center, sign, scroll, COUNT(scroll), fg);
                    damask_path(t, center, sign, bottom, COUNT(bottom), fg);
                    oval_path(t, add(center, v(sign * 64, -96)), 14, 6, -.7 * sign, fg);
                    oval_path(t, add(center, v(sign * 118, 72)), 12, 5, .6 * sign, fg);
                }
                oval_path(t, add(center, v(0, -136)), 9, 9, 0, fg);
                oval_path(t, add(center, v(0, 4)), 12, 40, 0, bg);
            }
    path_relief(t);
}
static const struct {
    const char *id;
    void (*draw)(Tile *);
    int seed;
} generators[] = {
    {"wood-grain", grain_tile, 3},
    {"wood-planks", planks_tile, 7},
    {"herringbone", pattern_wood, 5},
    {"osb", osb_tile, 191},
    {"damask", damask_tile, 0},
    {"brushed", brushed_tile, 167},
    {"spangle", spangle_tile, 173},
    {"foliage", foliage_tile, 179},
    {"bark", bark_tile, 181},
    {"fiber", fiber_tile, 193},
    {"terrazzo", solid_tile, 127},
    {"speckle", solid_tile, 131},
    {"carpet", carpet_tile, 137},
    {"fabric", woven_tile, 139},
    {"velvet", velvet_tile, 149},
    {"leather", leather_tile, 151},
    {"wallpaper-stripes", paper_tile, 157},
    {"grasscloth", grasscloth_tile, 163},
    {"mulch", mulch_tile, 97},
    {"grass", grass_tile, 101},
    {"soil", soil_tile, 103},
    {"water", water_tile, 107},
    {"granite", granite_tile, 109},
    {"marble", marble_tile, 113},
    {"concrete", concrete_tile, 73},
    {"broom", concrete_tile, 73},
    {"asphalt", asphalt_tile, 79},
    {"pavers", pavers_tile, 83},
    {"gravel", gravel_tile, 89},
    {"lap-siding", lap_tile, 59},
    {"board-batten", batten_tile, 61},
    {"stucco", stucco_tile, 67},
    {"log", logs_tile, 71},
    {"shingles", shingles_tile, 37},
    {"standing-seam", seam_tile, 41},
    {"barrel-tile", barrel_tile, 43},
    {"slate", slate_tile, 47},
    {"cedar-shake", shake_tile, 53},
    {"ashlar", cut_stone, 23},
    {"ledgestone", cut_stone, 31},
    {"fieldstone", field_stone, 29},
    {"tile-grid", tiled, 11},
    {"checker", tiled, 11},
    {"subway", tiled, 11},
    {"hex-tile", round_tile, 13},
    {"penny-tile", round_tile, 17},
    {"brick", brick_tile, 19},
};

int generator_seed(const char *key) {
    for (int i = 0; i < COUNT(generators); i++)
        if (SAME(key, generators[i].id))
            return generators[i].seed;
    return 0;
}
bool generate_texture(MaterialMap *map, int pixels) {
    if (!map || pixels < 1 || pixels > 2048 || map->pixels || map->relief)
        return false;
    const char *key = text(map->def, "texture");
    for (int i = 0; i < COUNT(generators); i++) {
        if (!SAME(key, generators[i].id))
            continue;
        Json *info = get(get(app.lib.data, "generators"), key), *params = get(map->def, "textureParams");
        Json *p = copy(params ? params : get(info, "defaults"));
        if (!p)
            p = node(OBJECT);
        // A catalog entry can have a representative swatch that differs
        // from its first pigment. Custom materials own that pigment.
        bool catalog = get(get(app.lib.data, "materials"), id(map->def)) == map->def;
        if ((!catalog || !params) && *text(map->def, "color"))
            setstr(p, "color", text(map->def, "color"));
        if (*text(info, "accent") && *text(map->def, "accent"))
            setstr(p, text(info, "accent"), text(map->def, "accent"));
        Tile t = {map, p, key, pixels, 512. / pixels, tile_seed(p, generators[i].seed)};
        map->width = map->height = pixels;
        map->pixels = resize(NULL, (size_t)pixels * pixels * sizeof *map->pixels);
        map->relief = resize(NULL, (size_t)pixels * pixels);
        generators[i].draw(&t);
        drop(p);
        return true;
    }
    return false;
}
