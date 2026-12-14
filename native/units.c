#include "house.h"
#include <ctype.h>

const char *const unit_names[] = {"ft-in", "in", "mm", "cm", "m"};
static const double factors[] = {1, 1, 25.4, 2.54, 0.0254};
Units units(Json *p) {
    const char *u = text(get(settings(p), "unitDisplay"), "units");
    for (int i = 0; i < COUNT(unit_names); i++)
        if (SAME(u, unit_names[i]))
            return (Units)i;
    return is(p, "units", "metric") ? MM : FEET;
}
static char *skip(char *s) {
    while (isspace((unsigned char)*s))
        s++;
    return s;
}
static bool decimal(char **s, double *x) {
    char *p = skip(*s);
    if (!isdigit((unsigned char)*p) && *p != '.')
        return false;
    char *end = p;
    while (isdigit((unsigned char)*end))
        end++;
    if (*end == '.') {
        end++;
        while (isdigit((unsigned char)*end))
            end++;
    }
    *x = strtod(p, s);
    return *s == end && *s != p && isfinite(*x);
}
static bool mixed(char **s, double *x) {
    double a, b = 0, d;
    if (!decimal(s, &a))
        return false;
    char *end = *s;
    *s = skip(*s);
    if (**s == '/') {
        b = a;
        a = 0;
    } else if (*s != end && isdigit((unsigned char)**s)) {
        if (!decimal(s, &b) || **s != '/')
            return false;
    } else {
        *x = a;
        return true;
    }
    ++*s;
    if (!decimal(s, &d) || d == 0)
        return false;
    *x = a + b / d;
    *s = skip(*s);
    return true;
}
bool read_length(const char *s, Units u, double *x) {
    if (!s || !x || u < FEET || u > METERS)
        return false;
    char buf[128];
    size_t n = 0;
    while (*s) {
        if (n >= sizeof buf - 1)
            return false;
        if (!strncmp(s, "\xe2\x80", 2) && (unsigned char)s[2] >= 0x80) {
            unsigned char end = (unsigned char)s[2];
            if (end == 0x99 || end == 0xb2)
                buf[n++] = '\'';
            else if (end == 0x9d || end == 0xb3)
                buf[n++] = '"';
            else
                return false;
            s += 3;
            continue;
        }
        if (*s != ',')
            buf[n++] = (char)tolower((unsigned char)*s);
        s++;
    }
    while (n && isspace((unsigned char)buf[n - 1]))
        --n;
    buf[n] = 0;
    char *p = skip(buf);
    double sign = *p == '-' ? -1 : 1, a, b = 0;
    if (*p == '-' || *p == '+')
        p++;
    if (!mixed(&p, &a))
        return false;
    if (*p == '\'' || !strncmp(p, "ft", 2) || !strncmp(p, "feet", 4) || !strncmp(p, "foot", 4)) {
        p = skip(p + (*p == '\'' ? 1 : p[1] == 't' ? 2 : 4));
        if (*p == '-')
            p = skip(p + 1);
        if (*p && !mixed(&p, &b))
            return false;
        if (*p == 'm' || *p == 'c')
            return false;
        a = a * 12 + b;
        u = INCHES;
    }
    if (*p) {
        if (SAME(p, "\"") || SAME(p, "in") || SAME(p, "inch") || SAME(p, "inches"))
            u = INCHES;
        else if (SAME(p, "mm"))
            u = MM;
        else if (SAME(p, "cm"))
            u = CM;
        else if (SAME(p, "m"))
            u = METERS;
        else
            return false;
    }
    *x = sign * a / factors[u];
    return isfinite(*x) && fabs(*x) < 1e7;
}
void format_length(char out[64], double x, Units u, int fraction) {
    format_measurement(out, x, u, fraction, -1);
}
int plan_fraction(Json *p) {
    double fraction = number(get(settings(p), "unitDisplay"), "fraction", 8);
    return fraction >= 1 && fraction <= 64 ? (int)round(fraction) : 8;
}
int plan_decimals(Json *p) {
    return (int)clamp(round(number(get(settings(p), "unitDisplay"), "decimals", -1)), -1, 6);
}
void plan_length(char out[64], double x, Json *p) {
    format_measurement(out, x, units(p), plan_fraction(p), plan_decimals(p));
}
void format_measurement(char out[64], double x, Units u, int fraction, int places) {
    if (!isfinite(x) || fabs(x) > 1e8) {
        strcpy(out, "?");
        return;
    }
    if (u >= MM) {
        int decimals = places >= 0 && places <= 6 ? places : u == MM ? 0 : u == CM ? 1 : 3;
        char t[48];
        snprintf(t, sizeof t, "%.*f", decimals, decimals ? x * factors[u] : round(x * factors[u]));
        if (decimals) {
            size_t n = strlen(t);
            while (n && t[n - 1] == '0')
                t[--n] = 0;
            if (n && t[n - 1] == '.')
                t[n - 1] = 0;
        }
        snprintf(out, 64, "%s %s", SAME(t, "-0") ? "0" : t, unit_names[u]);
        return;
    }
    int f = fraction > 0 && fraction <= 64 ? fraction : 8;
    long long total = llround(fabs(x) * f);
    int whole = (int)(total / f), r = (int)(total % f), ft = u == FEET ? whole / 12 : 0;
    whole -= ft * 12;
    int g = f, t = r;
    while (t) {
        int k = g % t;
        g = t;
        t = k;
    }
    char a[24] = "", b[24] = "", c[16] = "";
    if (ft)
        snprintf(a, sizeof a, "%d' ", ft);
    if (whole || ft || !r)
        snprintf(b, sizeof b, "%d%s", whole, r ? " " : "");
    if (r)
        snprintf(c, sizeof c, "%d/%d", r / g, f / g);
    snprintf(out, 64, "%s%s%s%s\"", x < 0 ? "-" : "", a, b, c);
}
void format_area(char out[64], double area, Units u) {
    if (!isfinite(area) || fabs(area) > 1e25) {
        strcpy(out, "?");
        return;
    }
    bool metric = u >= MM;
    double number0 = metric ? round(area * .0254 * .0254 * 10) / 10 : round(area / 144);
    char text0[40];
    snprintf(text0, sizeof text0, "%.*f", metric && number0 != trunc(number0) ? 1 : 0,
             number0 == 0 ? 0 : number0);
    size_t n = strcspn(text0, "."), k = 0;
    for (size_t i = 0; i < n; i++) {
        if (i && text0[i - 1] != '-' && (n - i) % 3 == 0)
            out[k++] = ',';
        out[k++] = text0[i];
    }
    snprintf(out + k, 64 - k, "%s %s", text0 + n, metric ? "m²" : "sq ft");
}
