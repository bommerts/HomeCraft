#include "desktop.h"
#include <ctype.h>

/* Matching array slots refer to the same measured feature, even when the display is sorted. */
int dim_count(Json *d) {
    return is(d, "kind", "angular") ? 3 : 2 + count(get(d, "mid"));
}
V dim_point(Json *d, int i) {
    return i == 0                     ? pt(d, "a")
           : i == dim_count(d) - 1    ? pt(d, is(d, "kind", "angular") ? "c" : "b")
           : is(d, "kind", "angular") ? pt(d, "b")
                                      : xy(at(get(d, "mid"), i - 1));
}
void dim_set_point(Json *d, int i, V p) {
    int n = dim_count(d);
    if (i < 0 || i >= n)
        return;
    if (i == 0)
        setpt(d, "a", p);
    else if (i == n - 1)
        setpt(d, is(d, "kind", "angular") ? "c" : "b", p);
    else if (is(d, "kind", "angular"))
        setpt(d, "b", p);
    else
        setxy(at(get(d, "mid"), i - 1), p);
}
static Json *slots(Json *d, const char *key, int n) {
    Json *a = ensure(d, key, ARRAY);
    if (!a)
        a = put(d, key, node(ARRAY));
    while (count(a) < n)
        push(a, node(NIL));
    while (count(a) > n)
        remove_at(a, count(a) - 1);
    return a;
}
void dim_set_option(Json *d, const char *key, int i, Json *owned) {
    int n = dim_count(d);
    if (i < 0 || i >= n || n > DIM_MAX_POINTS) {
        drop(owned);
        return;
    }
    if (!owned && !get(d, key))
        return;
    Json *a = slots(d, key, n);
    drop(at(a, i));
    a->child[i] = owned ? owned : node(NIL);
    if (!owned) {
        EACH (a, k)
            if (at(a, k)->kind == OBJECT)
                return;
        unset(d, key);
    }
}
Json *dim_extension(Json *d, int i) {
    Json *e = at(get(d, "exts"), i);
    if (!e || e->kind != OBJECT) {
        dim_set_option(d, "exts", i, node(OBJECT));
        e = at(get(d, "exts"), i);
    }
    return e;
}
V dim_axis(Json *d) {
    if (is(d, "kind", "horizontal"))
        return v(1, 0);
    if (is(d, "kind", "vertical"))
        return v(0, 1);
    if (is(d, "kind", "linear"))
        return rotate(v(1, 0), num(d, "dir"));
    return unit(vec(d));
}
void dim_fix_axis(Json *d) {
    if (is(d, "kind", "angular") || (get(d, "kind") && !is(d, "kind", "aligned")))
        return;
    V u = dim_axis(d);
    if (fabs(u.y) < 1e-9)
        setstr(d, "kind", "horizontal");
    else if (fabs(u.x) < 1e-9)
        setstr(d, "kind", "vertical");
    else {
        setstr(d, "kind", "linear");
        setnum(d, "dir", atan2(u.y, u.x));
    }
    if (dot(u, dim_axis(d)) < 0)
        setnum(d, "offset", -num(d, "offset"));
}
int dim_insert(Json *d, V q, Json *anchor) {
    int n = dim_count(d);
    if (n >= DIM_MAX_POINTS || is(d, "kind", "angular"))
        return -1;
    dim_fix_axis(d);
    const char *keys[] = {"anchors", "exts"};
    for (int k = 0; k < 2; k++) {
        if (!get(d, keys[k]) && (k || !anchor))
            continue;
        Json *a = slots(d, keys[k], n);
        push(a, at(a, n - 1));
        a->child[n - 1] = !k && anchor ? copy(anchor) : node(NIL);
    }
    push(ensure(d, "mid", ARRAY), point(q));
    return n - 1;
}
bool dim_remove(Json *d, int index) {
    int n = dim_count(d);
    if (n <= 2 || index < 0 || index >= n || is(d, "kind", "angular"))
        return false;
    dim_fix_axis(d);
    V normal = perp(dim_axis(d)), prev = pt(d, "a");
    Json *mid = get(d, "mid");
    if (index == 0)
        setpt(d, "a", xy(at(mid, 0)));
    else if (index == n - 1)
        setpt(d, "b", xy(at(mid, n - 3)));
    remove_at(mid, index == 0 ? 0 : index == n - 1 ? n - 3 : index - 1);
    if (!count(mid))
        unset(d, "mid");
    const char *keys[] = {"anchors", "exts"};
    for (int k = 0; k < 2; k++) {
        Json *a = get(d, keys[k]);
        if (index < count(a))
            remove_at(a, index);
        bool used = false;
        EACH (a, i)
            if (at(a, i)->kind == OBJECT) {
                used = true;
                break;
            }
        if (!used)
            unset(d, keys[k]);
    }
    setnum(d, "offset", num(d, "offset") + dot(sub(prev, pt(d, "a")), normal));
    return true;
}
const char *dim_layer(Json *p, Json *d) {
    if (*text(d, "layer"))
        return text(d, "layer");
    if (flag(d, "auto"))
        return "dimensions-auto";
    const char *layer = text(get(settings(p), "dimStyle"), "layer");
    return *layer ? layer : "dimensions";
}
Json *dim_defaults(Json *p) {
    Json *base = property(app.lib.data, "annotation.dims"), *s = base ? copy(base) : node(OBJECT);
    merge_fields(s, get(settings(p), "dimStyle"));
    return s;
}
static const char *format_unit(Json *p, Json *f) {
    return !*text(f, "units") || is(f, "units", "default") ? unit_names[units(p)] : text(f, "units");
}
static int fraction_steps(Json *p, Json *f) {
    double x = num(f, "fraction");
    if (x <= 0)
        x = plan_fraction(p);
    return (int)clamp(round(x), 1, 256);
}
static double format_factor(const char *u) {
    return SAME(u, "ft") ? 1. / 12 : SAME(u, "mm") ? 25.4 : SAME(u, "cm") ? 2.54 : SAME(u, "m") ? .0254 : 0;
}
double dim_step(Json *p, Json *fmt) {
    const char *u = format_unit(p, fmt);
    double factor = format_factor(u);
    if (!factor)
        return 1. / fraction_steps(p, fmt);
    if (!*text(fmt, "units") || is(fmt, "units", "default")) {
        int places = plan_decimals(p);
        if (places < 0)
            places = units(p) == MM ? 0 : units(p) == CM ? 1 : 3;
        return 1. / (factor * pow(10, places));
    }
    return 1. / (factor * pow(10, clamp(round(num(fmt, "decimals")), 0, 8)));
}
void dim_number(Json *p, Json *fmt, double value, char out[64]) {
    if (!isfinite(value) || fabs(value) > 1e8) {
        strcpy(out, "?");
        return;
    }
    const char *u = format_unit(p, fmt), *sign = value < -1e-9 ? "-" : "";
    double x = fabs(value), factor = format_factor(u);
    bool indicators = option(fmt, "indicators", true), trailing = option(fmt, "trailingZeros", true);
    if (factor > 0) {
        if (!*text(fmt, "units") || is(fmt, "units", "default")) {
            plan_length(out, value, p);
            return;
        }
        int places = (int)clamp(round(num(fmt, "decimals")), 0, 8);
        char digits[40];
        double scale = pow(10, places);
        snprintf(digits, sizeof digits, "%.*f", places, round(x * factor * scale) / scale);
        if (places && !trailing) {
            char *q = digits + strlen(digits) - 1;
            while (q > digits && *q == '0')
                *q-- = 0;
            if (*q == '.')
                *q = 0;
        }
        snprintf(out, 64, "%s%s%s%s", sign, digits, indicators && !SAME(u, "ft") ? " " : "",
                 !indicators     ? ""
                 : SAME(u, "ft") ? "'"
                                 : u);
        return;
    }
    int f = fraction_steps(p, fmt);
    long long n = llround(x * f);
    int whole = (int)(n / f), r = (int)(n % f), feet = whole / 12;
    bool showfeet = SAME(u, "ft-in") && (feet || flag(fmt, "leadingZeros")) &&
                    !(flag(fmt, "asInches") && x <= number(fmt, "asInchesBelow", 12) + 1e-9);
    if (showfeet)
        whole -= 12 * feet;
    int g = f, t = r;
    while (t) {
        int tmp = g % t;
        g = t;
        t = tmp;
    }
    char a[24] = "", b[24] = "", c[16] = "";
    if (showfeet) {
        if (!whole && !r && !trailing) {
            snprintf(out, 64, "%s%d%s", sign, feet, indicators ? "'" : "");
            return;
        }
        snprintf(a, sizeof a, "%d%s-", feet, indicators ? "'" : "");
    }
    if (whole || !r)
        snprintf(b, sizeof b, "%d%s", whole, r ? " " : "");
    if (r)
        snprintf(c, sizeof c, "%d/%d", r / g, f / g);
    snprintf(out, 64, "%s%s%s%s%s", sign, a, b, c, indicators ? "\"" : "");
}
static double upright(double angle) {
    double r = atan2(sin(angle), cos(angle));
    if (r >= PI / 2 - 1e-9)
        r -= PI;
    if (r < -PI / 2 - 1e-9)
        r += PI;
    return r;
}
static size_t trim_copy(char *out, const char *src, size_t cap) {
    while (isspace((unsigned char)*src))
        src++;
    size_t n = strlen(src);
    if (n >= cap) {
        n = cap - 1;
        while (n && ((unsigned char)src[n] & 0xc0) == 0x80)
            n--;
    }
    while (n && isspace((unsigned char)src[n - 1]))
        n--;
    memcpy(out, src, n);
    out[n] = 0;
    return n;
}
static void dim_label(Json *p, DimLayout *l, Json *d, Json *seg, DimText *t) {
    Json *cfg = l->style, *fmt = get(cfg, t->secondary ? "fmt2" : "fmt");
    char val[64], marked[72], label[512] = "", lead[512] = "", trail[512] = "", src[512];
    if (l->angular) {
        int places = (int)clamp(round(number(fmt, "angleDecimals", 1)), 0, 8);
        double k = pow(10, places), angle = round(t->value * k) / k;
        snprintf(val, sizeof val, "%.*f°", angle == floor(angle) ? 0 : places, angle);
    } else
        dim_number(p, fmt, t->value, val);
    bool rounded = !l->angular && !t->secondary && fabs(t->value - t->raw) >= 1e-4;
    snprintf(marked, sizeof marked, "%s%s%s", rounded && flag(cfg, "roundTilde") ? "~" : "", val,
             rounded && flag(cfg, "roundPlus") ? (t->raw > t->value ? "+" : "-") : "");
    if (t->secondary) {
        strcpy(t->value_text, marked);
        return;
    }
    if (!flag(seg, "suppress")) {
        if (trim_copy(src, text(d, "textOverride"), sizeof src)) {
            size_t n = 0;
            for (char *q = src; *q && n + 1 < sizeof label; q++) {
                if (q[0] == '<' && q[1] == '>') {
                    size_t len = strlen(marked);
                    if (n + len >= sizeof label)
                        break;
                    memcpy(label + n, marked, len);
                    n += len;
                    q++;
                } else
                    label[n++] = *q;
            }
            label[n] = 0;
        } else
            strcpy(label, marked);
    }
    trim_copy(lead, text(seg, "lead"), sizeof lead);
    trim_copy(trail, text(seg, "trail"), sizeof trail);
    char text0[1540];
    snprintf(text0, sizeof text0, "%s%s%s%s%s", lead, *lead && *label ? " " : "", label,
             (*lead || *label) && *trail ? " " : "", trail);
    trim_copy(t->value_text, text0, sizeof t->value_text);
}
static int by_position(const void *a, const void *b) {
    const DimFoot *aa = a, *bb = b;
    return aa->s < bb->s ? -1 : aa->s > bb->s ? 1 : aa->index - bb->index;
}
static bool width_pair(Json *a, Json *b) {
    return *text(a, "w") && is(b, "w", text(a, "w")) && num(a, "side") != 0 &&
           num(a, "side") == -num(b, "side");
}
static double label_width(const char *s, double size) {
    int n = MultiByteToWideChar(CP_UTF8, 0, s, -1, NULL, 0);
    return (n > 1 ? n - 1 : 0) * size * .6;
}
static void dim_arc(Json *p, Json *d, DimLayout *l) {
    V c = pt(d, "c"), a = sub(pt(d, "a"), c), b = sub(pt(d, "b"), c);
    double start = atan2(a.y, a.x), delta = atan2(cross(a, b), dot(a, b));
    if (delta <= -PI)
        delta += 2 * PI;
    double r = fabs(num(d, "offset"));
    if (!r)
        r = fmin(length(a), length(b)) * .6;
    r = r ? fmax(1, r) : 24;
    l->center = c;
    l->radius = r;
    l->start = start;
    l->sweep = delta;
    l->n = 2;
    l->angle = upright(start + delta * .5 + PI / 2);
    l->u = rotate(v(1, 0), l->angle);
    l->normal = perp(l->u);
    l->total = fabs(delta) * 180 / PI;
    for (int i = 0; i < 2; i++) {
        DimFoot *f = l->feet + i;
        V u = rotate(v(1, 0), start + i * delta);
        f->index = i;
        f->p = dim_point(d, i);
        f->foot = add(c, mul(u, r));
        f->dir = mul(perp(u), ((delta > 0) == (i != 0)) ? 1 : -1);
        double gap = number(l->style, "extGap", 3);
        if (dist(c, f->p) + gap < r) {
            f->extension = true;
            f->start = add(f->p, mul(u, gap));
            f->end = add(f->foot, mul(u, number(l->style, "extOver", 3)));
        }
    }
    DimText *t = l->texts;
    l->labels = 1;
    t->to = 1;
    t->angle = l->angle;
    t->value = t->raw = l->total;
    t->home = t->center = add(c, rotate(v(r + l->size * .9, 0), start + delta * .5));
    t->a = l->feet[0].foot;
    t->b = l->feet[1].foot;
    dim_label(p, l, d, NULL, t);
}

/* Use plan defaults, then the local overrides. Keep locate settings out of the rendering loop. */
static Json *resolved_style(Json *p, Json *d) {
    Json *s = node(OBJECT);
    Json *sets[] = {property(app.lib.data, "annotation.dims"), get(settings(p), "dimStyle"), d};
    static const char *const keys[] = {
        "textSize",    "textPos",      "arrow",           "arrowSize", "extGap",     "extOver",    "extMode",
        "extToward",   "color",        "weight",          "rounding",  "roundPlus",  "roundTilde", "leader",
        "leaderArrow", "centerOffset", "centerSameAngle", "textBold",  "textItalic", "textColor",  "textFill"};
    for (int k = 0; k < COUNT(keys); k++) {
        for (int i = 2; i >= 0; i--) {
            Json *e = get(sets[i], keys[k]);
            if (e) {
                put(s, keys[k], copy(e));
                break;
            }
        }
    }
    for (int i = 0; i < 2; i++) {
        const char *key = i ? "fmt2" : "fmt";
        Json *fmt = put(s, key, node(OBJECT));
        for (int j = 0; j < 3; j++)
            merge_fields(fmt, get(sets[j], key));
    }
    if (!*text(s, "arrow"))
        setstr(s, "arrow", "tick");
    return s;
}
static void linear_feet(Json *d, DimLayout *l, int n) {
    Json *s = l->style, *exts = get(d, "exts");
    l->u = dim_axis(d);
    l->normal = perp(l->u);
    l->angle = upright(atan2(l->u.y, l->u.x));
    double line = dot(pt(d, "a"), l->normal) + num(d, "offset");
    for (int i = 0; i < n; i++) {
        DimFoot *f = &l->feet[i];
        f->index = i;
        f->p = dim_point(d, i);
        f->s = dot(f->p, l->u);
        f->foot = add(mul(l->u, f->s), mul(l->normal, line));
    }
    qsort(l->feet, (size_t)n, sizeof *l->feet, by_position);
    for (int i = 0; i < n; i++) {
        DimFoot f = l->feet[i];
        if (l->n && fabs(f.s - l->feet[l->n - 1].s) < .001) {
            DimFoot *prev = &l->feet[l->n - 1];
            if (dist(f.p, f.foot) < dist(prev->p, prev->foot))
                *prev = f;
        } else
            l->feet[l->n++] = f;
    }
    for (int k = 0; k < l->n; k++) {
        DimFoot *f = l->feet + k;
        Json *e = at(exts, f->index);
        double gap = number(e, "gap", number(s, "extGap", 3)),
               over = number(e, "over", number(s, "extOver", 3)), dd = line - dot(f->p, l->normal);
        f->center = flag(e, "center");
        if (fabs(dd) <= gap + .25 && !f->center)
            continue;
        V u = mul(l->normal, dd < 0 ? -1 : 1);
        double toward = is(s, "extMode", "toward") ? num(s, "extToward") : 0;
        f->start =
            toward > 0 && fabs(dd) - gap > toward ? sub(f->foot, mul(u, toward)) : add(f->p, mul(u, gap));
        f->end = add(f->foot, mul(u, over));
        f->extension = true;
    }
}
static double snap_dist(double value, double step) {
    return step > 0 ? floor(value / step + .5) * step : value;
}
DimLayout dim_layout(Json *p, Json *d) {
    DimLayout l = {0};
    int n = dim_count(d);
    if (n < 2 || n > DIM_MAX_POINTS || !get(d, "a") || !get(d, "b"))
        return l;
    l.angular = is(d, "kind", "angular");
    l.running = !l.angular && flag(d, "running");
    l.feet = calloc((size_t)n, sizeof *l.feet);
    l.texts = calloc((size_t)(2 * (n - 1)), sizeof *l.texts);
    if (!l.feet || !l.texts) {
        free_dim_layout(&l);
        return l;
    }
    Json *s = l.style = resolved_style(p, d), *exts = get(d, "exts"), *anchors = get(d, "anchors");
    l.size = clamp(number(s, "textSize", 6), .05, 10000);
    l.mark = num(s, "arrowSize");
    if (l.mark <= 0)
        l.mark = l.size * (is(s, "arrow", "tick") ? 1 : .75);
    if (l.angular) {
        dim_arc(p, d, &l);
        return l;
    }
    linear_feet(d, &l, n);
    if (l.n < 2)
        return l;
    bool by_distance = is(s, "rounding", "distance"), dual = flag(get(s, "fmt2"), "on"),
         below = is(s, "textPos", "below"), centered = is(s, "textPos", "centered");
    double step = dim_step(p, get(s, "fmt")), size = l.size, last = 0, lo = 0, hi = 0;
    int tier = 0;
    V up = rotate(v(0, -1), l.angle);
    for (int k = 0; k + 1 < l.n; k++) {
        DimFoot *a = l.feet + k, *b = a + 1;
        double raw = b->s - a->s, grid = snap_dist(b->s - l.feet[0].s, step);
        double shown = by_distance ? snap_dist(raw, step) : fmax(0, grid - last);
        last = grid;
        l.total += shown;
        int start = l.running ? 0 : k, ix = l.running ? b->index : a->index;
        Json *ext = at(exts, ix), *seg = get(ext, "seg");
        if (flag(seg, "blank") || (!l.running && !option(d, "wallWidths", true) &&
                                   width_pair(at(anchors, a->index), at(anchors, b->index))))
            continue;
        DimText *t = l.texts + l.labels;
        t->from = l.feet[start].index;
        t->to = b->index;
        t->seg = ix;
        t->a = l.feet[start].foot;
        t->b = b->foot;
        t->value = l.running ? l.total : shown;
        t->raw = l.running ? b->s - l.feet[0].s : raw;
        t->angle = number(seg, "angle", l.angle);
        dim_label(p, &l, d, seg, t);
        bool two = dual && !flag(seg, "suppress");
        if (two) {
            t[1] = *t;
            t[1].secondary = true;
            dim_label(p, &l, d, NULL, t + 1);
        }
        double width = fmax(label_width(t->value_text, size), two ? label_width(t[1].value_text, size) : 0);
        V shift = v(num(seg, "dx"), num(seg, "dy")), mid = l.running ? b->foot : mul(add(a->foot, b->foot), .5);
        bool manual = get(seg, "dx") || get(seg, "dy");
        if (!l.running && !manual && width + size * .6 > raw) {
            if (k == 0 || k == l.n - 2) {
                double sign = k == 0 ? -1 : 1;
                shift = mul(l.u, sign * (raw * .5 + width * .5 + size * .9));
            } else {
                double center = dot(mid, l.u), half = width * .5 + size * .3;
                tier = tier && center - half < hi && center + half > lo ? tier + 1 : 1;
                lo = center - half;
                hi = center + half;
                shift = mul(up, (below ? -1 : 1) * (size * 1.35 * tier + (dual ? size * 1.3 : 0)));
                t->leader = !is(s, "leader", "none");
                t->line_start = add(mid, mul(up, (below ? -1 : 1) * size * .15));
                t->line_end = add(mid, mul(up, (below ? -1 : 1) * size * (.6 + 1.35 * (tier - 1))));
            }
        } else if (!l.running && manual && length(shift) > size * 1.6 && !is(s, "leader", "none")) {
            t->leader = true;
            t->line_start = mid;
            t->line_end = add(mid, mul(unit(shift), length(shift) - size * .9));
        }
        double lift = l.running ? (below ? -1 : 1) * (number(ext, "over", number(s, "extOver", 3)) + .9 * size)
                      : below   ? -.9 * size
                      : centered && !two ? 0
                                         : .9 * size;
        t->home = add(mid, mul(up, lift));
        t->center = add(t->home, shift);
        if (two) {
            double second = below ? lift - 1.3 * size : l.running ? -lift : -.9 * size;
            t[1].home = add(mid, mul(up, second));
            t[1].center = add(t[1].home, shift);
        }
        l.labels += two ? 2 : 1;
    }
    return l;
}
void free_dim_layout(DimLayout *l) {
    free(l->feet);
    free(l->texts);
    drop(l->style);
    *l = (DimLayout){0};
}
Bounds dim_bounds(Json *p, Json *d) {
    DimLayout l = dim_layout(p, d);
    Bounds b = {0};
    for (int i = 0; i < l.n; i++) {
        DimFoot *f = l.feet + i;
        include(&b, f->p);
        include(&b, f->foot);
        if (f->extension) {
            include(&b, f->start);
            include(&b, f->end);
        }
    }
    if (l.angular)
        for (int i = 0; i <= 32; i++)
            include(&b, add(l.center, rotate(v(l.radius, 0), l.start + l.sweep * i / 32)));
    for (int i = 0; i < l.labels; i++) {
        DimText *t = l.texts + i;
        double w = label_width(t->value_text, l.size) * .5;
        for (int j = 0; j < 4; j++)
            include(&b,
                    add(t->center, rotate(v(j % 2 ? w : -w, j < 2 ? l.size * .6 : -l.size * .6), t->angle)));
    }
    free_dim_layout(&l);
    return b;
}
