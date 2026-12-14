#include "desktop.h"
#include <io.h>
#include <fcntl.h>
#define RAD (PI / 180.0)

/* Same calendar, regional clock rules and solar position as the plan editor. */
static double julian(int y, int m, int d) {
    if (m < 3) {
        y--;
        m += 12;
    }
    int a = y / 100;
    return floor(365.25 * (y + 4716)) + floor(30.6001 * (m + 1)) + d + 2 - a + a / 4 - 1524.5;
}
static int sunday(int y, int m, int n) {
    if (n < 0)
        return (int)(julian(y, m + 1, 1) - julian(y, m, 1)) - (int)fmod(julian(y, m + 1, 1) + .5, 7);
    return 1 + (7 - (int)fmod(julian(y, m, 1) + 1.5, 7)) % 7 + 7 * (n - 1);
}
static bool summer(int y, int m, int d, double lat, double lon) {
    int md = m * 100 + d;
    if (lat >= 0) {
        if (lon < -30)
            return md >= 300 + sunday(y, 3, 2) && md < 1100 + sunday(y, 11, 1);
        return md >= 300 + sunday(y, 3, -1) && md < 1000 + sunday(y, 10, -1);
    }
    if (md < 400 + sunday(y, 4, 1))
        return true;
    if (lon > 165 || lon < -170)
        return md >= 900 + sunday(y, 9, -1);
    if (lon < -30)
        return md >= 900 + sunday(y, 9, 1);
    return md >= 1000 + sunday(y, 10, 1);
}
static bool calendar(const char *date, int *y, int *m, int *d) {
    char extra;
    if (!date || strlen(date) != 10 || date[4] != '-' || date[7] != '-' || strspn(date, "0123456789-") != 10)
        return false;
    if (sscanf(date, "%4d-%2d-%2d%c", y, m, d, &extra) != 3 || *y < 1 || *m < 1 || *m > 12 || *d < 1)
        return false;
    return *d <= julian(*y, *m + 1, 1) - julian(*y, *m, 1);
}

bool solar_date_valid(const char *date) {
    int y, m, d;
    return calendar(date, &y, &m, &d) && y >= 1 && y <= 9999;
}
static int day_offset(double lat, double lon, Json *sun, int y, int m, int d) {
    return flag(sun, "dst") && summer(y, m, d, lat, lon) ? 60 : 0;
}
static V solar_geometry(double jd) {
    double t = (jd - 2451545) / 36525;
    double l = (280.46646 + t * (36000.76983 + t * .0003032)) * RAD;
    double anomaly = (357.52911 + t * (35999.05029 - .0001537 * t)) * RAD;
    double e = .016708634 - t * (.000042037 + .0000001267 * t);
    double c = sin(anomaly) * (1.914602 - t * (.004817 + .000014 * t)) +
               sin(2 * anomaly) * (.019993 - .000101 * t) + sin(3 * anomaly) * .000289;
    double omega = (125.04 - 1934.136 * t) * RAD;
    double lambda = l + (c - .00569 - .00478 * sin(omega)) * RAD;
    double eps =
        (23 + (26 + (21.448 - t * (46.815 + t * (.00059 - t * .001813))) / 60) / 60 + .00256 * cos(omega)) *
        RAD;
    double dec = asin(sin(eps) * sin(lambda)), k = tan(eps / 2) * tan(eps / 2);
    double eq = 4 / RAD *
                (k * sin(2 * l) - 2 * e * sin(anomaly) + 4 * e * k * sin(anomaly) * cos(2 * l) -
                 .5 * k * k * sin(4 * l) - 1.25 * e * e * sin(2 * anomaly));

    return v(dec, eq);
}
V solar_at(Json *s, Json *sun) {
    int y, m, d;
    if (!option(sun, "auto", true) || !calendar(text(sun, "date"), &y, &m, &d))
        return v(number(sun, "azimuth", 225), clamp(number(sun, "elevation", 45), -90, 90));
    double lat = clamp(num(s, "latitude"), -89.9999, 89.9999), lon = num(s, "longitude");
    double clock0 = num(sun, "minutes") - day_offset(lat, lon, sun, y, m, d), utc = num(sun, "utcOffset");
    V g = solar_geometry(julian(y, m, d) + clock0 / 1440 - utc / 24);
    double dec = g.x, eq = g.y;
    double hour = ((clock0 + eq + 4 * lon - 60 * utc) / 4 - 180) * RAD;
    lat *= RAD;
    double az = atan2(sin(hour), cos(hour) * sin(lat) - tan(dec) * cos(lat)) / RAD + 180;
    double el = asin(clamp(sin(lat) * sin(dec) + cos(lat) * cos(dec) * cos(hour), -1, 1)) / RAD;
    double slope = tan(el * RAD);
    double correction = el > 85      ? 0
                        : el > 5     ? 58.1 / slope - .07 / pow(slope, 3) + .000086 / pow(slope, 5)
                        : el > -.575 ? 1735 + el * (-518.2 + el * (103.4 + el * (-12.79 + el * .711)))
                                     : -20.772 / slope;
    return v(az, el + correction / 3600);
}

V solar_angles(Json *s) {
    return solar_at(s, get(s, "sun"));
}
V3 sun_vector(V angles, double north) {
    double az = (north + angles.x) * RAD, el = angles.y * RAD;
    return (V3){sin(az) * cos(el), sin(el), -cos(az) * cos(el)};
}
SolarDay solar_day(Json *s, Json *sun) {
    int y, m, d;
    if (!calendar(text(sun, "date"), &y, &m, &d)) {
        y = 2000;
        m = 6;
        d = 21;
    }
    double lat = clamp(num(s, "latitude"), -89.9999, 89.9999), lon = num(s, "longitude");
    double utc = num(sun, "utcOffset"), jd = julian(y, m, d) - utc / 24,
           dst = day_offset(lat, lon, sun, y, m, d);
    double mid = 720 - 4 * lon + utc * 60, noon = 720;
    for (int i = 0; i < 2; i++)
        noon = mid - solar_geometry(jd + noon / 1440).y;
    SolarDay day = {.noon = noon + dst};
    for (int sign = -1; sign <= 1; sign += 2) {
        double t = noon;
        for (int i = 0; i < 4; i++) {
            V g = solar_geometry(jd + t / 1440);
            double k = cos(90.833 * RAD) / (cos(lat * RAD) * cos(g.x)) - tan(lat * RAD) * tan(g.x);
            if (fabs(k) > 1) {
                day.polar = k > 1 ? -1 : 1;
                return day;
            }
            t = mid - g.y + sign * 4 * acos(k) / RAD;
        }
        if (sign < 0)
            day.rise = t + dst;
        else
            day.set = t + dst;
    }
    return day;
}
int solar_hours(Json *s, Json *sun, int times[24]) {
    SolarDay day = solar_day(s, sun);
    int lo = day.polar ? (day.polar > 0 ? 0 : 12) : (int)fmax(0, ceil(day.rise / 60));
    int hi = day.polar ? (day.polar > 0 ? 23 : 12) : (int)fmin(23, floor(day.set / 60)), n = 0;
    for (int i = lo; i <= hi; i++)
        times[n++] = 60 * i;
    return n;
}
static void date_value(Json *sun, int year, int month, int day) {
    char date[32];
    snprintf(date, sizeof date, "%04d-%02d-%02d", year, month, day);
    setstr(sun, "date", date);
}
bool solar_year_day(Json *sun, int index) {
    int y, m, d;
    if (!calendar(text(sun, "date"), &y, &m, &d) || index < 0 || index >= julian(y + 1, 1, 1) - julian(y, 1, 1))
        return false;
    m = 1;
    while (m < 12 && julian(y, m + 1, 1) <= julian(y, 1, 1) + index)
        m++;
    date_value(sun, y, m, 1 + index - (int)(julian(y, m, 1) - julian(y, 1, 1)));
    return true;
}
void solar_date(Json *s, Json *sun, FILETIME utc) {
    ULARGE_INTEGER value;
    value.LowPart = utc.dwLowDateTime;
    value.HighPart = utc.dwHighDateTime;
    value.QuadPart += (LONGLONG)round(clamp(num(sun, "utcOffset"), -12, 14) * 36e9);
    SYSTEMTIME t;
    FILETIME local = {value.LowPart, value.HighPart};
    if (!FileTimeToSystemTime(&local, &t))
        return;
    if (day_offset(num(s, "latitude"), num(s, "longitude"), sun, t.wYear, t.wMonth, t.wDay)) {
        value.QuadPart += 36000000000ull;
        local = (FILETIME){value.LowPart, value.HighPart};
        if (!FileTimeToSystemTime(&local, &t))
            return;
    }
    date_value(sun, t.wYear, t.wMonth, t.wDay);
    setnum(sun, "minutes", t.wHour * 60 + t.wMinute);
    setbool(sun, "auto", true);
}
static Json *preset(Json *s) {
    Json *cities = property(app.lib.data, "render.cities");
    EACH (cities, i) {
        Json *c = at(cities, i);
        if (fabs(num(c, "latitude") - num(s, "latitude")) < .02 &&
            fabs(num(c, "longitude") - num(s, "longitude")) < .02)
            return c;
    }
    return NULL;
}
static void clean_clock(Json *o, Json *def) {
    if (!solar_date_valid(text(o, "date"))) {
        if (solar_date_valid(text(def, "date")))
            setstr(o, "date", text(def, "date"));
        else {
            SYSTEMTIME t;
            GetLocalTime(&t);
            date_value(o, t.wYear, t.wMonth, t.wDay);
        }
    }
    setnum(o, "minutes", round(clamp(number(o, "minutes", number(def, "minutes", 840)), 0, 1439)));
    setnum(o, "utcOffset", clamp(round(number(o, "utcOffset", num(def, "utcOffset")) * 4) / 4, -12, 14));
    setbool(o, "dst", option(o, "dst", option(def, "dst", true)));
}
void normalize_solar(Json *p, bool loading) {
    Json *s = settings(p), *sun = get(s, "sun");
    if (!sun || sun->kind != OBJECT)
        sun = put(s, "sun", node(OBJECT));
    if (loading || !solar_date_valid(text(sun, "date")) || number(sun, "minutes", -1) < 0 ||
        num(sun, "minutes") > 1439 || number(sun, "utcOffset", 15) > 14 || num(sun, "utcOffset") < -12) {
        Json *city = preset(s);
        if (!get(sun, "utcOffset")) {
            setnum(sun, "utcOffset", number(city, "utcOffset", round(num(s, "longitude") / 15)));
            if (city)
                setstr(sun, "city", text(city, "name"));
        }
        clean_clock(sun, city);
        setbool(sun, "auto", option(sun, "auto", true));
        setnum(sun, "azimuth", fmod(360 + fmod(number(sun, "azimuth", 225), 360), 360));
        setnum(sun, "elevation", clamp(number(sun, "elevation", 45), -90, 90));
        if (!*text(sun, "city"))
            unset(sun, "city");
    }
    Json *angles = get(p, "sunAngles"), *shadows = get(p, "sunShadows"), *levels = get(p, "levels");
    if (angles && angles->kind != ARRAY) {
        unset(p, "sunAngles");
        angles = NULL;
    }
    for (int i = count(angles) - 1; i >= 0; i--) {
        Json *a = at(angles, i);
        if (!*id(a)) {
            remove_at(angles, i);
            continue;
        }
        if (!find_id(levels, text(a, "levelId")))
            setstr(a, "levelId", id(at(levels, 0)));
        if (!get(a, "at") || get(a, "at")->kind != OBJECT || !isfinite(number(get(a, "at"), "x", NAN)) ||
            !isfinite(number(get(a, "at"), "y", NAN)))
            setpt(a, "at", v(0, 0));
        unset(a, "auto");
        clean_clock(a, sun);
        setnum(a, "length", clamp(number(a, "length", 96), 6, 1e6));
        setnum(a, "intensity", clamp(number(a, "intensity", 1), 0, 4));
        const char *keys[] = {"showDate", "alwaysUpdate", "castsShadows"};
        for (int k = 0; k < COUNT(keys); k++)
            setbool(a, keys[k], option(a, keys[k], true));
        const char *colors[] = {"color", "lineColor", "fillColor"};
        const char *defaults[] = {"#ffffff", "#c77d0a", "#6b7686"};
        for (int k = 0; k < COUNT(colors); k++) {
            const char *value = text(a, colors[k]);
            if (!valid_color(value))
                setstr(a, colors[k], defaults[k]);
        }
    }
    if (shadows && shadows->kind != OBJECT)
        unset(p, "sunShadows");
    else
        for (int i = count(shadows) - 1; i >= 0; i--) {
            Json *r = at(shadows, i);
            if (!find_id(angles, r->key) || r->kind != ARRAY)
                remove_at(shadows, i);
            else if (loading)
                for (int k = count(r) - 1; k >= 0; k--) {
                    Json *loop = at(r, k);
                    if (loop->kind != ARRAY || count(loop) < 3 || count(loop) > 65536)
                        remove_at(r, k);
                }
        }
}
const char *solar_level(Json *p, Json *l) {
    Json *levels = get(p, "levels");
    int i = 0;
    while (i < count(levels) && !is(at(levels, i), "kind", "floor"))
        i++;
    if (i >= count(levels))
        i = 0;
    return id(l && (l == at(levels, i) || l == at(levels, i - 1)) ? l : at(levels, i));
}
static bool level_allowed(Json *p, Json *l) {
    return l && is(l, "id", solar_level(p, l));
}
Json *solar_source(Json *o) {
    if (!o)
        return NULL;
    if (o->kind == ARRAY && o->key && get(get(plan(), "sunShadows"), o->key) == o)
        return find_id(get(plan(), "sunAngles"), o->key);
    return get(o, "minutes") && find_id(get(plan(), "sunAngles"), id(o)) == o ? o : NULL;
}
static V arrow_direction(Json *o) {
    Json *s = settings(plan());
    double a = (solar_at(s, o).x + num(s, "northAngle")) * RAD;
    return v(sin(a), -cos(a));
}
V solar_head(Json *o) {
    return add(pt(o, "at"), mul(arrow_direction(o), num(o, "length")));
}
void solar_move(Json *o, V a, V b, int handle) {
    if (handle == 1) {
        double len = dot(sub(b, pt(o, "at")), arrow_direction(o));
        setnum(o, "length", clamp(round(len), 12, 1e6));
    } else
        setpt(o, "at", add(pt(o, "at"), sub(b, a)));
}
bool solar_selection(bool shadows) {
    bool found = false;
    for (int i = 0; i < selection_count(); i++) {
        Json *o = solar_source(selected_at(i));
        if (!o)
            return false;
        if (!shadows || get(get(plan(), "sunShadows"), id(o)))
            found = true;
    }
    return found;
}
Json *new_sun_angle(Json *p, Json *l, V pos) {
    if (!level_allowed(p, l))
        return NULL;
    int n = count(get(p, "sunAngles"));
    Json *o = create(p, "sunAngles", id(l)), *sun = get(settings(p), "sun");
    setpt(o, "at", v(round(pos.x), round(pos.y)));
    setnum(o, "minutes", fmod(num(sun, "minutes") + 120 * n, 1440));
    normalize_solar(p, false);
    return o;
}

static void clock_field(Json *o) {
    int t = (int)num(o, "minutes");
    char label[32];
    snprintf(label, sizeof label, "%02d:%02d", t / 60, t % 60);
    setstr(o, "_time", label);
}
static bool read_clock(Json *o) {
    int h, m;
    char tail;
    if (!solar_date_valid(text(o, "date")) || sscanf(text(o, "_time"), "%2d:%2d%c", &h, &m, &tail) != 2 ||
        h < 0 || h > 23 || m < 0 || m > 59)
        return false;
    unset(o, "_time");
    setnum(o, "minutes", 60 * h + m);
    return true;
}
static void describe_day(char out[160], Json *s, Json *sun) {
    SolarDay day = solar_day(s, sun);
    V a = solar_at(s, sun);
    char daylight[80];
    int rise = ((int)round(day.rise) % 1440 + 1440) % 1440, set = ((int)round(day.set) % 1440 + 1440) % 1440;
    if (day.polar)
        strcpy(daylight, day.polar > 0 ? "24 hours of daylight" : "Polar night");
    else
        snprintf(daylight, sizeof daylight, "Sunrise %02d:%02d, sunset %02d:%02d", rise / 60, rise % 60,
                 set / 60, set % 60);
    snprintf(out, 160, "%s. Azimuth %.1f, altitude %.1f", daylight, a.x, a.y);
}
#define CLOCK_FIELDS(pg)                                                                                       \
    {pg, "date", L"Date (YYYY-MM-DD)", LABEL}, {pg, "_time", L"Time (HH:MM)", LABEL},                          \
        {pg, "utcOffset", L"Standard UTC offset (hours)", REAL_VALUE, 0, -12, 14}, {                           \
        pg, "dst", L"Observe daylight saving time", CHECK_BOX                                                  \
    }
typedef struct {
    Json *initial;
    char city[128];
    double lat, lon;
} SiteClock;
static void clock_site(Json *s, Json *o) {
    setnum(s, "latitude", num(o, "_lat"));
    setnum(s, "longitude", num(o, "_lon"));
    setnum(s, "northAngle", fmod(360 + num(o, "_north"), 360));
}
static void sun_time_mode(Json *patch) {
    setstr(patch, "sunSource", "generic");
    setstr(patch, "sunMode", "time");
    setbool(patch, "sunFollowsCamera", false);
}
static void clock_preview(HWND h, Json *changes, void *context) {
    SiteClock *form = context;
    Json *o = copy(form->initial);
    merge_fields(o, changes);
    if (!is(o, "_city", form->city)) {
        snprintf(form->city, sizeof form->city, "%s", text(o, "_city"));
        Json *cities = property(app.lib.data, "render.cities");
        EACH (cities, i) {
            Json *c = at(cities, i);
            if (!is(c, "name", form->city))
                continue;
            setnum(changes, "_lat", num(c, "latitude"));
            setnum(changes, "_lon", num(c, "longitude"));
            setnum(changes, "utcOffset", num(c, "utcOffset"));
            setbool(changes, "dst", flag(c, "dst"));
            merge_fields(o, changes);
            refresh_inspector_field(h, "_lat");
            refresh_inspector_field(h, "_lon");
            refresh_inspector_field(h, "utcOffset");
            refresh_inspector_field(h, "dst");
            break;
        }
    }
    Json *s = node(OBJECT);
    clock_site(s, o);
    if (num(s, "latitude") != form->lat || num(s, "longitude") != form->lon) {
        Json *city = preset(s);
        form->lat = num(s, "latitude");
        form->lon = num(s, "longitude");
        snprintf(form->city, sizeof form->city, "%s", city ? text(city, "name") : "Custom");
        setstr(changes, "_city", form->city);
        refresh_inspector_field(h, "_city");
    }
    const char *season = text(o, "_season"), *time = text(o, "_hour");
    bool today = SAME(season, "today"), now = SAME(time, "now");
    if (today || now) {
        FILETIME utc;
        GetSystemTimeAsFileTime(&utc);
        bool automatic = option(o, "auto", true);
        solar_date(s, o, utc);
        if (now)
            clock_field(o);
        else
            setbool(o, "auto", automatic);
    } else if (*season && !SAME(season, "custom")) {
        int y, m, d;
        if (calendar(text(o, "date"), &y, &m, &d)) {
            int md = atoi(season);
            date_value(o, y, md / 100, md % 100);
        }
    }
    if (now || (*season && !SAME(season, "custom"))) {
        setstr(changes, "date", text(o, "date"));
        setstr(changes, "_season", "custom");
        refresh_inspector_field(h, "date");
        refresh_inspector_field(h, "_season");
    }
    bool polar_message = false;
    SolarDay day = solar_day(s, o);
    if (*time && !SAME(time, "custom")) {
        if (day.polar && (SAME(time, "rise") || SAME(time, "set")))
            polar_message = true;
        else {
            if (!now) {
                double minutes = SAME(time, "rise")   ? day.rise
                                 : SAME(time, "noon") ? day.noon
                                 : SAME(time, "set")  ? day.set
                                                      : atoi(time);
                setnum(o, "minutes", clamp(round(minutes), 0, 1439));
                clock_field(o);
            }
            setstr(changes, "_time", text(o, "_time"));
            setbool(changes, "auto", true);
            setbool(o, "auto", true);
            refresh_inspector_field(h, "_time");
            refresh_inspector_field(h, "auto");
        }
        setstr(changes, "_hour", "custom");
        refresh_inspector_field(h, "_hour");
    }
    if (!read_clock(o)) {
        SetDlgItemTextW(h, 13, L"Enter a real date (YYYY-MM-DD) and a time from 00:00 to 23:59.");
        drop(s);
        drop(o);
        return;
    }
    char daylight[160], details[160];
    describe_day(daylight, s, o);
    int noon = ((int)round(day.noon) % 1440 + 1440) % 1440;
    int minutes = day.polar ? (day.polar > 0 ? 1440 : 0) : (int)clamp(round(day.set - day.rise), 0, 1440);
    int y, m, d;
    bool dst = calendar(text(o, "date"), &y, &m, &d) && day_offset(form->lat, form->lon, o, y, m, d);
    snprintf(details, sizeof details, "Noon %02d:%02d, daylight %d h %02d min, %s", noon / 60, noon % 60,
             minutes / 60, minutes % 60, dst ? "daylight saving" : "standard time");
    setstr(changes, "_day", daylight);
    setstr(changes, "_details", details);
    refresh_inspector_field(h, "_day");
    refresh_inspector_field(h, "_details");
    if (polar_message)
        SetDlgItemTextW(h, 13, L"There is no sunrise or sunset here on this date.");
    Json *preview = node(OBJECT);
    sun_time_mode(preview);
    put(s, "sun", o);
    put(preview, "_location", s);
    if (json_stamp(0, app.render_preview) == json_stamp(0, preview)) {
        drop(preview);
        return;
    }
    drop(app.render_preview);
    app.render_preview = preview;
    app.rebuild = true;
    redraw();
}
static void location_dialog(void) {
    Json *s = settings(plan()), *sun = get(s, "sun"), *cities = property(app.lib.data, "render.cities");
    Json *o = copy(sun), *items = node(ARRAY);
    push(items, string_value("Custom"));
    EACH (cities, i)
        push(items, string_value(text(at(cities, i), "name")));
    Json *city = preset(s);
    setstr(o, "_city", city ? text(city, "name") : "Custom");
    setnum(o, "_lat", num(s, "latitude"));
    setnum(o, "_lon", num(s, "longitude"));
    setnum(o, "_north", num(s, "northAngle"));
    clock_field(o);
    const Setting fields[] = {
        {L"Sun", "_city", L"Location preset", CHOICE, 0, 0, 0, NULL, items},
        CLOCK_FIELDS(L"Sun"),
        {L"Sun", "_season", L"Quick date", CHOICE, 0, 0, 0,
         "custom=Choose a date|today=Today|320=March 20|621=June 21|922=September 22|1221=December 21"},
        {L"Sun", "_hour", L"Quick time", CHOICE, 0, 0, 0,
         "custom=Choose a time|rise=Sunrise|540=9 AM|noon=Solar noon|900=3 PM|set=Sunset|now=Now"},
        {L"Sun", "_day", L"Current sun", READ_FIELD},
        {L"Sun", "_details", L"Daylight", READ_FIELD},
        {L"Site", "_lat", L"Latitude (north positive)", REAL_VALUE, 0, -90, 90},
        {L"Site", "_lon", L"Longitude (east positive)", REAL_VALUE, 0, -180, 180},
        {L"Site", "_north", L"True north (degrees clockwise)", REAL_VALUE, 0, -360, 360},
        {L"Site", "auto", L"Calculate sunlight from date and time", CHECK_BOX, 1},
        {L"Site", "azimuth", L"Manual azimuth (degrees)", REAL_VALUE, 225, 0, 360},
        {L"Site", "elevation", L"Manual altitude (degrees)", REAL_VALUE, 45, -90, 90}};
    SiteClock form = {.initial = o, .lat = num(s, "latitude"), .lon = num(s, "longitude")};
    snprintf(form.city, sizeof form.city, "%s", text(o, "_city"));
    Inspector ui = {.title = L"Sun Date, Time and Location",
                    .target = o,
                    .fields = fields,
                    .count = COUNT(fields),
                    .context = &form,
                    .on_edit = clock_preview};
    Json *before = app.render_preview;
    app.render_preview = NULL;
    bool apply = false;
    while (inspect_settings(&ui)) {
        if (!read_clock(o)) {
            notice(L"Enter a valid date and a 24-hour time, such as 14:30.");
            continue;
        }
        apply = true;
        break;
    }
    drop(app.render_preview);
    app.render_preview = before;
    app.rebuild = true;
    if (apply) {
        clock_site(s, o);
        city = preset(s);
        if (city)
            setstr(o, "city", text(city, "name"));
        else
            unset(o, "city");
        const char *keys[] = {"_lat", "_lon", "_north", "_city", "_season", "_hour", "_day", "_details"};
        for (int i = 0; i < COUNT(keys); i++)
            unset(o, keys[i]);
        put(s, "sun", copy(o));
        Json *patch = node(OBJECT);
        sun_time_mode(patch);
        render_change(patch);
        drop(patch);
        changed(true);
    } else
        redraw();
    drop(items);
    drop(o);
}
bool solar_specification(Json *o) {
    Json *angle = solar_source(o);
    if (!angle)
        return false;
    if (angle != o) {
        char label[96];
        int m = (int)num(angle, "minutes");
        snprintf(label, sizeof label, "%s %02d:%02d", text(angle, "date"), m / 60, m % 60);
        const Setting fields[] = {{L"Shadow", "_angle", L"Sun Angle", READ_FIELD, 0, 0, 0, label},
                                  {L"Shadow", "_action", L"Action", CHOICE, 0, 0, 0,
                                   "keep=Keep shadow|update=Make Shadow|delete=Delete Shadow"}};
        Json *edit = node(OBJECT);
        Inspector ui = {L"Sun Shadow", edit, fields, COUNT(fields)};
        if (inspect_settings(&ui) && (is(edit, "_action", "update") || is(edit, "_action", "delete"))) {
            select_one(angle);
            solar_command(is(edit, "_action", "update") ? SUN_SHAPE : SUN_CLEAR);
        }
        drop(edit);
        return true;
    }
    Json *draft = copy(o);
    clock_field(draft);
    char info[160];
    describe_day(info, settings(plan()), draft);
    const Setting fields[] = {
        CLOCK_FIELDS(L"Sun Angle"),
        {L"Sun Angle", "_day", L"Current sun", READ_FIELD, 0, 0, 0, info},
        {L"Sun Angle", "length", L"Arrow length", POSITIVE, 96, 6, 100000},
        {L"Sun Angle", "showDate", L"Show date and time", CHECK_BOX, 1},
        {L"Sun Angle", "lineColor", L"Line color", HEX_COLOR},
        {L"Sun Angle", "fillColor", L"Shadow color", HEX_COLOR},
        {L"Lighting", "alwaysUpdate", L"Update shadow when the plan changes", CHECK_BOX, 1},
        {L"Lighting", "castsShadows", L"Cast shadows in 3D", CHECK_BOX, 1},
        {L"Lighting", "color", L"Sunlight color", HEX_COLOR},
        {L"Lighting", "intensity", L"Intensity", REAL_VALUE, 1, 0, 4},
        {L"Lighting", "at.x", L"X position", DISTANCE},
        {L"Lighting", "at.y", L"Y position", DISTANCE},
        {L"Lighting", "_shadow", L"Plan shadow", CHOICE, 0, 0, 0,
         "keep=Keep current|make=Make Shadow|clear=Delete Shadow"}};
    Inspector ui = {L"Sun Angle", draft, fields, COUNT(fields)};
    while (inspect_settings(&ui)) {
        if (!read_clock(draft)) {
            notice(L"Enter a valid date and 24-hour time.");
            continue;
        }
        bool make = is(draft, "_shadow", "make"), clear = is(draft, "_shadow", "clear");
        unset(draft, "_shadow");
        if ((make || clear) && item_locked(get(get(plan(), "sunShadows"), id(o)))) {
            notice(L"Unlock the shadow's layer before changing its outline.");
            continue;
        }
        if ((make || clear) && shadow_set(plan(), draft, make) < 0) {
            clock_field(draft);
            notice(L"The projected shadow is too complex for the plan.");
            continue;
        }
        merge_fields(o, draft);
        changed(true);
        break;
    }
    drop(draft);
    return true;
}
static void sunlight_dialog(void) {
    Json *opts = render_options(plan(), app.lens), *draft = node(OBJECT), *list = node(ARRAY);
    Json *angles = get(plan(), "sunAngles");
    EACH (angles, i) {
        Json *a = at(angles, i), *row = push(list, node(OBJECT));
        int t = (int)num(a, "minutes");
        char name[128];
        snprintf(name, sizeof name, "%d. %s %02d:%02d", i + 1, text(a, "date"), t / 60, t % 60);
        setstr(row, "id", id(a));
        setstr(row, "name", name);
    }
    if (count(list) && !*text(opts, "sunAngleId"))
        setstr(opts, "sunAngleId", id(at(list, 0)));
    const Setting fields[] = {
        {L"Light", "sunlight", L"Sunlight", CHECK_BOX, 1},
        {L"Light", "sunSource", L"Source", CHOICE, 0, 0, 0,
         count(list) ? "generic=General|angle=Sun Angle arrow" : "generic=General"},
        {L"Light", "sunMode", L"General sunlight", CHOICE, 0, 0, 0, "time=Date and time|fixed=Fixed direction"},
        {L"Light", "sunFollowsCamera", L"Follow camera", CHECK_BOX},
        {L"Light", "sunDirection", L"Direction (degrees)", REAL_VALUE, 45, -360, 360},
        {L"Light", "sunTilt", L"Tilt (negative shines down)", REAL_VALUE, -45, -90, 90},
        {L"Light", "sunIntensity", L"Intensity", REAL_VALUE, 1, 0, 4},
        {L"Light", "sunColor", L"Sunlight color", HEX_COLOR},
        {L"Light", "shadows", L"Cast shadows", CHECK_BOX, 1},
        {L"Sky", "shadowIntensity", L"Shadow intensity", REAL_VALUE, .55, 0, 1},
        {L"Sky", "moonAzimuth", L"Moon azimuth (-1 for auto)", REAL_VALUE, -1, -1, 360},
        {L"Sky", "moonElevation", L"Moon elevation", REAL_VALUE, 38, 1, 90},
        {L"Sky", "nightLights", L"Interior lights after sunset", CHECK_BOX, 1},
        {L"Sky", "clouds", L"Cloud coverage", REAL_VALUE, .25, 0, 1},
        {L"Sky", "_resetSun", L"General sunlight", ACTION_FIELD, 0, 0, 0, "Reset to Defaults"},
        {L"Sun Angle", "sunAngleId", L"Sun Angle arrow", CHOICE, 0, 0, 0, NULL, list}};
    Inspector ui = {.title = L"Adjust Sunlight",
                    .target = draft,
                    .fields = fields,
                    .count = COUNT(fields) - (count(list) ? 0 : 1),
                    .defaults = opts};
    if (inspect_render(&ui)) {
        render_change(draft);
    }
    drop(opts);
    drop(list);
    drop(draft);
}
bool solar_click(V pos) {
    if (app.variant != SUN_ANGLE)
        return false;
    Json *o = new_sun_angle(plan(), floor_data(), pos);
    set_tool(SELECT_TOOL);
    if (!o) {
        notice(L"Place a sun angle on the first floor or the level directly below it.");
        return true;
    }
    select_one(o);
    changed(true);
    return true;
}

/* A study temporarily drives the sun. It never writes the intermediate
   frames into undo history or into the user's saved camera. */
typedef struct {
    Json *sun;
    double first, last, speed, position;
    bool year, loop, playing, filling;
    ULONGLONG previous;
    HWND bar;
    int minutes;
    char date[16];
} Study;
static Study study;
static void hour_label(int time, wchar_t out[32]);
static void export_study(void);
static const int day_speed[] = {15, 30, 60, 120, 240}, year_speed[] = {7, 15, 30, 61};
static const wchar_t *const day_names[] = {L"15 min / second", L"30 min / second", L"1 hour / second",
                                           L"2 hours / second", L"4 hours / second"};
static const wchar_t *const year_names[] = {L"1 week / second", L"2 weeks / second", L"1 month / second",
                                            L"2 months / second"};
bool study_running(void) {
    return study.sun != NULL;
}
Json *study_time(void) {
    return study.sun;
}
// Wrap the strip onto additional rows in a narrow view, allowing the clock
// and the time slider to take any remaining space on their rows.
int solar_arrange(RECT view) {
    HWND h = study.bar;
    if (!h)
        return 0;
    RECT scale = {0, 0, 400, 400};
    MapDialogRect(h, &scale);
    int width = (int)fmax(1, view.right - view.left), span = MulDiv(width, 400, scale.right);
    int id0[] = {10, study.year ? 12 : 11, 13, 14, 15, 16, 17, 18, 19, IDCANCEL};
    int size[] = {94, 87, 93, 39, 128, 70, 40, 68, 77, 40};
    int y = 3;
    for (int i = 0; i < COUNT(size);) {
        int start = i, used = 4, flex = -1;
        do {
            if (i == 4 || i == 5)
                flex = i;
            used += size[i++] + 3;
        } while (i < COUNT(size) && i != 5 && used + size[i] + 3 <= span);
        int left = 4;
        for (int j = start; j < i; j++) {
            int w = (int)fmax(1, fmin(span - left - 3, size[j] + (j == flex ? span - used : 0)));
            RECT r = {left, y, left + w, y + (j == 0 || j == 2 ? 120 : 17)};
            MapDialogRect(h, &r);
            MoveWindow(GetDlgItem(h, id0[j]), r.left, r.top, r.right - r.left, r.bottom - r.top, TRUE);
            left += w + 3;
        }
        y += 20;
    }
    int height = MulDiv(y, scale.bottom, 400);
    MoveWindow(h, view.left, view.bottom - height, width, height, TRUE);
    return (int)clamp(height, 0, fmax(0, view.bottom - view.top - 1));
}
static void study_close(void) {
    if (!study.sun)
        return;
    if (app.main)
        KillTimer(app.main, 6);
    HWND bar = study.bar;
    bool focus = bar && (GetFocus() == bar || IsChild(bar, GetFocus()));
    drop(study.sun);
    study = (Study){0};
    if (bar) {
        DestroyWindow(bar);
        if (focus)
            SetFocus(app.view == PLAN_VIEW ? app.canvas : app.gl);
        arrange_windows();
    }
}
bool solar_stop(void) {
    if (!study.sun)
        return false;
    study_close();
    update_ui();
    redraw();
    return true;
}
static void show_time(void) {
    if (study.year)
        solar_year_day(study.sun, (int)study.position);
    else
        setnum(study.sun, "minutes", round(study.position));
    int minutes = (int)num(study.sun, "minutes");
    V a = solar_at(settings(plan()), study.sun);
    wchar_t when[32], label[320], place[128], sun[64];
    hour_label(minutes, when);
    wide(place, COUNT(place), text(study.sun, "city"));
    if (a.y > -1)
        swprintf(sun, COUNT(sun), L"Sun %.0f\x00b0  Azimuth %.0f\x00b0", a.y, a.x);
    else
        wcscpy(sun, L"Sun below the horizon");
    swprintf(label, COUNT(label), L"%hs   %ls    %ls%ls%ls", text(study.sun, "date"), when, sun,
             *place ? L"    " : L"", place);
    HWND h = study.bar;
    if (h) {
        SetDlgItemTextW(h, 15, label);
        SetDlgItemTextW(h, 17, study.playing ? L"Pause" : L"Play");
        SendDlgItemMessageW(h, 16, TBM_SETPOS, TRUE,
                            (LPARAM)(study.year ? floor(study.position) : round(study.position)));
    } else if (app.status)
        SetWindowTextW(app.status, label);
    redraw();
}
static void pause_study(void) {
    if (app.main)
        KillTimer(app.main, 6);
    study.playing = false;
}
static bool play_study(ULONGLONG now) {
    if (app.main && !SetTimer(app.main, 6, 40, NULL))
        return false;
    if (study.position >= study.last && !study.loop)
        study.position = study.first;
    study.playing = true;
    study.previous = now;
    return true;
}
void solar_tick(ULONGLONG now) {
    if (!study.sun || !study.playing)
        return;
    double elapsed = now > study.previous ? (double)(now - study.previous) * .001 : 0;
    study.previous = now;
    if (app.printing)
        return;
    double t = study.position + elapsed * study.speed;
    if (t > study.last) {
        if (study.loop)
            t = study.first + fmod(t - study.first, fmax(1, study.last - study.first));
        else if (study.bar) {
            pause_study();
            t = study.last;
        } else {
            solar_stop();
            return;
        }
    }
    study.position = t;
    show_time();
}
static void study_range(bool year, bool use_date) {
    int y, m, d;
    if (!calendar(study.date, &y, &m, &d))
        return;
    setstr(study.sun, "date", study.date);
    setnum(study.sun, "minutes", study.minutes);
    study.first = 0;
    study.last = 1439;
    study.year = year;
    if (year)
        study.last = julian(y + 1, 1, 1) - julian(y, 1, 1) - 1;
    else {
        SolarDay day = solar_day(settings(plan()), study.sun);
        if (!day.polar) {
            study.first = clamp(floor((day.rise - 20) / 5) * 5, 0, 1438);
            study.last = clamp(ceil((day.set + 20) / 5) * 5, study.first + 1, 1439);
        }
    }
    study.position = year && use_date ? julian(y, m, d) - julian(y, 1, 1) : study.first;
    if (study.bar) {
        SendDlgItemMessageW(study.bar, 16, TBM_SETRANGE, TRUE, MAKELONG((int)study.first, (int)study.last));
        SendDlgItemMessageW(study.bar, 16, TBM_SETTICFREQ, year ? 30 : 60, 0);
        SendDlgItemMessageW(study.bar, 16, TBM_SETPAGESIZE, 0, year ? 7 : 30);
    }
}
bool solar_begin(Json *sun, bool year, double speed, bool loop, ULONGLONG now) {
    if (!solar_date_valid(text(sun, "date")) || !isfinite(speed) || speed <= 0)
        return false;
    Json *clock0 = copy(sun);
    solar_stop();
    study = (Study){
        .sun = clock0, .speed = speed, .loop = loop, .minutes = (int)clamp(num(clock0, "minutes"), 0, 1439)};
    strcpy(study.date, text(clock0, "date"));
    setbool(clock0, "auto", true);
    study_range(year, false);
    if (!play_study(now)) {
        study_close();
        return false;
    }
    update_ui();
    show_time();
    return true;
}
static void switch_period(HWND h, bool year) {
    study.filling = true;
    HWND speed = GetDlgItem(h, 13);
    ComboBox_ResetContent(speed);
    if (year) {
        for (int i = 0; i < COUNT(year_names); i++)
            ComboBox_AddString(speed, year_names[i]);
    } else {
        for (int i = 0; i < COUNT(day_names); i++)
            ComboBox_AddString(speed, day_names[i]);
    }
    ComboBox_SetCurSel(speed, 2);
    study.speed = year ? year_speed[2] : day_speed[2];
    ShowWindow(GetDlgItem(h, 11), year ? SW_HIDE : SW_SHOW);
    ShowWindow(GetDlgItem(h, 12), year ? SW_SHOW : SW_HIDE);
    study_range(year, true);
    study.filling = false;
    show_time();
}
static void keep_study_time(void) {
    pause_study();
    Json *sun = get(settings(plan()), "sun");
    setstr(sun, "date", text(study.sun, "date"));
    setnum(sun, "minutes", num(study.sun, "minutes"));
    setbool(sun, "auto", true);
    changed(true);
    if (study.sun)
        show_time();
}
static INT_PTR CALLBACK study_proc(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    (void)lp;
    if (msg == WM_INITDIALOG) {
        study.bar = h;
        study.filling = true;
        SetWindowLongPtrW(h, GWLP_ID, SUN_STUDY);
        HWND mode = GetDlgItem(h, 10);
        ComboBox_AddString(mode, L"Sunrise to sunset");
        ComboBox_AddString(mode, L"Year");
        ComboBox_SetCurSel(mode, 0);
        SYSTEMTIME t = {0};
        int y, m, d;
        if (calendar(study.date, &y, &m, &d)) {
            t.wYear = (WORD)y;
            t.wMonth = (WORD)m;
            t.wDay = (WORD)d;
        } else
            GetLocalTime(&t);
        t.wHour = (WORD)(study.minutes / 60);
        t.wMinute = (WORD)(study.minutes % 60);
        SendDlgItemMessageW(h, 11, DTM_SETFORMATW, 0, (LPARAM)L"yyyy-MM-dd");
        SendDlgItemMessageW(h, 12, DTM_SETFORMATW, 0, (LPARAM)(units(plan()) >= MM ? L"HH:mm" : L"h:mm tt"));
        SendDlgItemMessageW(h, 11, DTM_SETSYSTEMTIME, GDT_VALID, (LPARAM)&t);
        SendDlgItemMessageW(h, 12, DTM_SETSYSTEMTIME, GDT_VALID, (LPARAM)&t);
        CheckDlgButton(h, 14, study.loop ? BST_CHECKED : BST_UNCHECKED);
        switch_period(h, false);
        return FALSE;
    }
    if (msg == WM_NCDESTROY && h == study.bar) {
        if (app.main)
            KillTimer(app.main, 6);
        drop(study.sun);
        study = (Study){0};
        return FALSE;
    }
    if (study.filling || study.bar != h || !study.sun)
        return FALSE;
    if (msg == WM_HSCROLL && (HWND)lp == GetDlgItem(h, 16)) {
        pause_study();
        study.position = clamp((double)SendDlgItemMessageW(h, 16, TBM_GETPOS, 0, 0), study.first, study.last);
        show_time();
        return TRUE;
    }
    if (msg == WM_NOTIFY && ((NMHDR *)lp)->code == DTN_DATETIMECHANGE) {
        NMDATETIMECHANGE *e = (NMDATETIMECHANGE *)lp;
        if (e->dwFlags != GDT_VALID)
            return FALSE;
        if (wp == 11 && !study.year) {
            snprintf(study.date, sizeof study.date, "%04d-%02d-%02d", e->st.wYear, e->st.wMonth, e->st.wDay);
            study_range(false, false);
        } else if (wp == 12 && study.year) {
            study.minutes = e->st.wHour * 60 + e->st.wMinute;
            setnum(study.sun, "minutes", study.minutes);
        }
        show_time();
        return TRUE;
    }
    if (msg == WM_CLOSE || (msg == WM_COMMAND && LOWORD(wp) == IDCANCEL)) {
        solar_stop();
        return TRUE;
    }
    if (msg != WM_COMMAND)
        return FALSE;
    int cmd = LOWORD(wp), event = HIWORD(wp);
    if (cmd == 10 && event == CBN_SELCHANGE) {
        switch_period(h, ComboBox_GetCurSel(GetDlgItem(h, 10)) == 1);
        arrange_windows();
    } else if (cmd == 13 && event == CBN_SELCHANGE) {
        int i = ComboBox_GetCurSel(GetDlgItem(h, 13));
        if (i >= 0 && i < (study.year ? COUNT(year_speed) : COUNT(day_speed)))
            study.speed = study.year ? year_speed[i] : day_speed[i];
    } else if (cmd == 14 && event == BN_CLICKED)
        study.loop = IsDlgButtonChecked(h, 14) == BST_CHECKED;
    else if (cmd == 17 && event == BN_CLICKED) {
        if (study.playing)
            pause_study();
        else if (!play_study(GetTickCount64()))
            notice(L"Could not resume the sun study.");
        show_time();
    } else if (cmd == 18 && event == BN_CLICKED)
        keep_study_time();
    else if (cmd == 19 && event == BN_CLICKED)
        export_study();
    else
        return FALSE;
    return TRUE;
}
static void study_dialog(void) {
    if (solar_stop())
        return;
    if (app.view == PLAN_VIEW)
        show_view(ORBIT_VIEW);
    if (app.view == PLAN_VIEW ||
        !solar_begin(get(settings(plan()), "sun"), false, 60, true, GetTickCount64())) {
        notice(L"Could not start the sun study.");
        return;
    }
    HWND h = CreateDialogParamW(app.instance, MAKEINTRESOURCEW(234), app.main, study_proc, 0);
    if (!h) {
        solar_stop();
        notice(L"Could not open the sun study controls.");
        return;
    }
    arrange_windows();
    ShowWindow(h, SW_SHOWNOACTIVATE);
    update_ui();
}
static bool hourly_path(wchar_t *out, size_t capacity, const wchar_t *base, Json *sun, int time) {
    int n = swprintf(out, capacity, L"%ls-%hs-%02d%02d.png", base, text(sun, "date"), time / 60, time % 60);
    return n > 0 && (size_t)n < capacity;
}

typedef struct {
    int times[24], count, done, columns, fw, fh, width, height;
    bool labels, cancelled;
    HDC dc;
    HGDIOBJ old;
    HBITMAP bitmap;
    HFONT title, label;
    HBRUSH border;
    BYTE *pixels;
    FILE *files[24];
    int64_t bytes;
} ShadowSheet;
// Open each new output exclusively and mark it for deletion until the whole
// sequence is ready. Rollback uses the original handles, never a second
// lookup by filename, so a collision cannot remove somebody else's file.
static bool keep_frame(HANDLE file, bool keep) {
    FILE_DISPOSITION_INFO info = {keep ? FALSE : TRUE};
    return SetFileInformationByHandle(file, FileDispositionInfo, &info, sizeof info) != 0;
}
static bool reserve_frames(ShadowSheet *s, const wchar_t *base, Json *sun, wchar_t *name) {
    for (int i = 0; i < s->count; i++) {
        if (!hourly_path(name, PATH_CHARS, base, sun, s->times[i]))
            return false;
        HANDLE file =
            CreateFileW(name, GENERIC_WRITE | DELETE, 0, NULL, CREATE_NEW, FILE_ATTRIBUTE_NORMAL, NULL);
        if (file == INVALID_HANDLE_VALUE)
            return false;
        if (!keep_frame(file, false)) {
            CloseHandle(file);
            DeleteFileW(name);
            return false;
        }
        int fd = _open_osfhandle((intptr_t)file, _O_WRONLY | _O_BINARY | _O_NOINHERIT);
        if (fd < 0) {
            CloseHandle(file);
            return false;
        }
        if (!(s->files[i] = _fdopen(fd, "wb"))) {
            _close(fd);
            return false;
        }
    }
    return true;
}
static bool prepare_sequence(ShadowSheet *s, const wchar_t *base, Json *sun) {
    wchar_t *name = file_buffer();
    bool ok = reserve_frames(s, base, sun, name);
    free(name);
    return ok;
}
static bool finish_sequence(ShadowSheet *s, bool ok) {
    for (int i = 0; ok && i < s->count; i++) {
        FILE *file = s->files[i];
        ok = file && keep_frame((HANDLE)_get_osfhandle(_fileno(file)), true);
    }
    for (int i = 0; i < s->count; i++) {
        FILE *file = s->files[i];
        if (!file)
            continue;
        if (!ok)
            keep_frame((HANDLE)_get_osfhandle(_fileno(file)), false);
        fclose(file);
    }
    return ok;
}
static bool save_frame(ShadowSheet *s) {
    FILE *file = s->files[s->done];
    if (!draw_camera(s->dc, (RECT){0, 0, s->width, s->height}, NULL) || !GdiFlush() ||
        !encode_pixels(file, s->pixels, s->width, s->height, NULL) || ferror(file) || fflush(file) ||
        _commit(_fileno(file)))
        return false;
    int64_t bytes = _ftelli64(file);
    if (bytes <= 0)
        return false;
    s->bytes += bytes;
    s->done++;
    return s->bytes <= 512LL * 1024 * 1024;
}

enum { STUDY_PADDING = 12, STUDY_HEADER = 44 };

static HFONT label_font(int size) {
    return CreateFontW(-size, 0, 0, 0, FW_SEMIBOLD, FALSE, FALSE, FALSE, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS,
                       CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY, DEFAULT_PITCH, L"Segoe UI");
}
static bool sheet_header(ShadowSheet *s, Json *sun) {
    Json *setting = settings(plan());
    s->dc = CreateCompatibleDC(NULL);
    if (!s->dc)
        return false;
    BITMAPINFO bi = {0};
    bi.bmiHeader.biSize = sizeof(BITMAPINFOHEADER);
    bi.bmiHeader.biWidth = s->width;
    bi.bmiHeader.biHeight = -s->height;
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 32;
    s->bitmap = CreateDIBSection(s->dc, &bi, DIB_RGB_COLORS, (void **)&s->pixels, NULL, 0);
    s->title = label_font(18);
    s->label = label_font(14);
    s->border = CreateSolidBrush(RGB(214, 211, 202));
    if (!s->bitmap || !s->title || !s->label || !s->border || !s->pixels)
        return false;
    s->old = SelectObject(s->dc, s->bitmap);
    if (!s->old || !PatBlt(s->dc, 0, 0, s->width, s->height, WHITENESS))
        return false;
    if (s->files[0])
        return true;
    HGDIOBJ old = SelectObject(s->dc, s->title);
    SetBkMode(s->dc, TRANSPARENT);
    SetTextColor(s->dc, RGB(42, 41, 37));
    wchar_t location[256], heading[420];
    if (*text(sun, "city"))
        wide(location, COUNT(location), text(sun, "city"));
    else
        swprintf(location, COUNT(location), L"%.2f\u00b0, %.2f\u00b0", num(setting, "latitude"),
                 num(setting, "longitude"));
    swprintf(heading, COUNT(heading), L"Shadow study - %hs - %ls", text(sun, "date"), location);
    RECT title = {STUDY_PADDING, 4, s->width - STUDY_PADDING, STUDY_HEADER + 4};
    DrawTextW(s->dc, heading, -1, &title, DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS);
    SelectObject(s->dc, old);
    return true;
}
static void hour_label(int time, wchar_t out[32]) {
    int hour = time / 60;
    if (units(plan()) >= MM)
        swprintf(out, 32, L"%02d:%02d", hour, time % 60);
    else
        swprintf(out, 32, L"%d:%02d %ls", hour % 12 ? hour % 12 : 12, time % 60, hour >= 12 ? L"PM" : L"AM");
}
static bool sheet_frame(ShadowSheet *s) {
    int i = s->done, time = s->times[i];
    setnum(study.sun, "minutes", time);
    if (s->files[0])
        return save_frame(s);
    int x = STUDY_PADDING + (i % s->columns) * (s->fw + STUDY_PADDING);
    int y = STUDY_HEADER + STUDY_PADDING + (i / s->columns) * (s->fh + STUDY_PADDING);
    RECT r = {x, y, x + s->fw, y + s->fh};
    if (!draw_camera(s->dc, r, NULL))
        return false;
    FrameRect(s->dc, &r, s->border);
    if (s->labels) {
        wchar_t label[32];
        hour_label(time, label);
        HGDIOBJ previous = SelectObject(s->dc, s->label);
        SIZE size = {0};
        GetTextExtentPoint32W(s->dc, label, (int)wcslen(label), &size);
        RECT box = {x + 8, y + 8, x + 24 + size.cx, y + 32};
        SetBkColor(s->dc, RGB(34, 37, 44));
        SetTextColor(s->dc, RGB(255, 255, 255));
        ExtTextOutW(s->dc, x + 16, y + 8 + (24 - size.cy) / 2, ETO_OPAQUE, &box, label, (UINT)wcslen(label),
                    NULL);
        SelectObject(s->dc, previous);
    }
    s->done++;
    return true;
}
static INT_PTR CALLBACK sheet_progress(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    ShadowSheet *s = (ShadowSheet *)GetWindowLongPtrW(h, DWLP_USER);
    if (msg == WM_INITDIALOG) {
        SetWindowLongPtrW(h, DWLP_USER, lp);
        SetWindowTextW(h, L"Rendering Shadow Study");
        if (!SetTimer(h, 1, 10, NULL))
            EndDialog(h, 0);
        return TRUE;
    }
    if (!s)
        return FALSE;
    if (msg == WM_CLOSE || (msg == WM_COMMAND && LOWORD(wp) == IDCANCEL)) {
        s->cancelled = true;
        KillTimer(h, 1);
        EndDialog(h, IDCANCEL);
        return TRUE;
    }
    if (msg == WM_TIMER && wp == 1 && s->done < s->count) {
        wchar_t label[32], title[96];
        hour_label(s->times[s->done], label);
        swprintf(title, COUNT(title), L"%ls   (%d of %d)", label, s->done + 1, s->count);
        SetDlgItemTextW(h, 10, title);
        SendDlgItemMessageW(h, 11, PBM_SETPOS, (WPARAM)(s->done * 100 / s->count), 0);
        UpdateWindow(h);
        bool ok = sheet_frame(s);
        if (!ok || s->done == s->count) {
            KillTimer(h, 1);
            EndDialog(h, ok ? IDOK : 0);
        }
        return TRUE;
    }
    return FALSE;
}

static bool render_study(const wchar_t *path, Json *sun, int width, int height, bool labels, bool separate) {
    if (study.sun || !path || !*path || !solar_date_valid(text(sun, "date")) || width < (separate ? 1 : 160) ||
        width > (separate ? 4096 : 1920) || height < (separate ? 1 : 40) || height > 4096 ||
        app.view == PLAN_VIEW)
        return false;
    ShadowSheet s = {.fw = width, .fh = height, .labels = labels};
    s.count = solar_hours(settings(plan()), sun, s.times);
    if (s.count < 1)
        return false;
    if (separate) {
        s.width = width;
        s.height = height;
        if (!prepare_sequence(&s, path, sun))
            return finish_sequence(&s, false);
    } else {
        s.columns = (int)fmin(4, ceil(sqrt(s.count)));
        int rows = (s.count + s.columns - 1) / s.columns;
        s.width = s.columns * (s.fw + STUDY_PADDING) + STUDY_PADDING;
        s.height = STUDY_HEADER + rows * (s.fh + STUDY_PADDING) + STUDY_PADDING;
        if ((size_t)s.width * s.height > 64000000 || s.height > 16384)
            return false;
    }
    study.sun = copy(sun);
    setbool(study.sun, "auto", true);
    bool ok = sheet_header(&s, sun);
    if (ok && app.main)
        ok = native_dialog(app.instance, MAKEINTRESOURCEW(204), app.main, sheet_progress, (LPARAM)&s) == IDOK;
    else
        while (ok && s.done < s.count)
            ok = sheet_frame(&s);
    if (separate)
        ok = finish_sequence(&s, ok && s.done == s.count && !s.cancelled);
    else if (ok)
        ok = s.done == s.count && GdiFlush() && save_picture(path, s.pixels, s.width, s.height, NULL);
    if (s.old)
        SelectObject(s.dc, s.old);
    if (s.dc)
        DeleteDC(s.dc);
    if (s.bitmap)
        DeleteObject(s.bitmap);
    if (s.title)
        DeleteObject(s.title);
    if (s.label)
        DeleteObject(s.label);
    if (s.border)
        DeleteObject(s.border);
    solar_stop();
    return ok || s.cancelled;
}
bool study_sheet(const wchar_t *path, Json *sun, int w, int h, bool labels) {
    return render_study(path, sun, w, h, labels, false);
}
bool study_images(const wchar_t *base, Json *sun, int w, int h) {
    return render_study(base, sun, w, h, false, true);
}
static void study_output_fields(HWND h, Json *changes, void *context) {
    (void)context;
    enable_inspector_field(h, "labels", !is(changes, "output", "sequence"));
}
static void save_study_images(Json *current) {
    Json *r = render_options(plan(), app.lens);
    bool tracing = render_mode(r) == R_PBR;
    drop(r);
    if (tracing) {
        notice(L"Choose a rendering technique other than Physically Based for a shadow study.");
        return;
    }
    Json *sun = copy(current ? current : get(settings(plan()), "sun"));
    unset(sun, "output");
    unset(sun, "width");
    unset(sun, "height");
    unset(sun, "labels");
    const Setting fields[] = {
        {L"Study", "date", L"Date (YYYY-MM-DD)", LABEL},
        {L"Study", "output", L"Output", CHOICE, 0, 0, 0, "sheet=Single PNG sheet|sequence=Separate PNG images"},
        {L"Study", "width", L"Frame width (pixels)", INTEGER, 640, 160, 4096},
        {L"Study", "height", L"Height (0 for view ratio)", INTEGER, 0, 0, 4096},
        {L"Study", "labels", L"Label each frame on the sheet", CHECK_BOX, 1},
        {L"Study", "info", L"Sheet limit", READ_FIELD, 0, 0, 0, "1920 px per frame, 64 megapixels total"},
        {L"Study", "sequenceInfo", L"Separate image limits", READ_FIELD, 0, 0, 0,
         "4096 px per side, 512 MiB total"}};
    Inspector ui = {.title = L"Save Shadow Study Images",
                    .target = sun,
                    .fields = fields,
                    .count = COUNT(fields),
                    .on_edit = study_output_fields};
    wchar_t *path = file_buffer();
    wcscpy(path, L"Shadow study");
    while (inspect_settings(&ui)) {
        bool separate = is(sun, "output", "sequence");
        int w = (int)number(sun, "width", 640), h = (int)num(sun, "height");
        if (h == 0)
            h = (int)clamp(
                round(w * (app.width > 0 && app.height > 0 ? (double)app.height / app.width : 9. / 16)), 40,
                4096);
        if (!solar_date_valid(text(sun, "date")) || h < 40 || (!separate && w > 1920)) {
            notice(L"Enter a valid date. Use a frame height of 40 pixels or more, and up to 1920 pixels wide "
                   L"for a sheet.");
            continue;
        }
        if (!select_file(path, true, L"png", L"PNG images\0*.png\0\0"))
            break;
        if (app.view == PLAN_VIEW)
            show_view(ORBIT_VIEW);
        if (app.view == PLAN_VIEW)
            break;
        bool ok;
        if (separate) {
            wchar_t *ext = wcsrchr(path, L'.');
            if (ext && !_wcsicmp(ext, L".png"))
                *ext = 0;
            ok = study_images(path, sun, w, h);
        } else
            ok = study_sheet(path, sun, w, h, option(sun, "labels", true));
        if (!ok)
            notice(L"Could not finish the shadow study. Check the location and image size. For separate images "
                   L"use a new filename.");
        break;
    }
    free(path);
    drop(sun);
}

static void export_study(void) {
    if (!study.bar) {
        solar_stop();
        save_study_images(NULL);
        return;
    }
    // The exporter uses its own temporary clock. Restore the exact preview
    // position even if the file picker or the render is canceled.
    bool resume = study.playing;
    pause_study();
    Study held = study;
    study = (Study){0};
    save_study_images(held.sun);
    study = held;
    if (resume)
        play_study(GetTickCount64());
    show_time();
    update_ui();
}
bool solar_drag(int cmd) {
    return cmd == SUN_MOVE || cmd == MOON_MOVE || cmd == R_ROTATE;
}
// Use world azimuth clockwise from the plan's up direction for both controls.
V sky_angles(Json *o, int cmd) {
    V3 dir, tint;
    render_sun(o, plan(), (V3){-sin(app.yaw), 0, -cos(app.yaw)}, &dir, &tint);
    double az = atan2(dir.x, -dir.z) / RAD;
    if (cmd == MOON_MOVE) {
        double moon = number(o, "moonAzimuth", -1);
        return v(degrees360(moon < 0 ? az + 180 : moon + num(settings(plan()), "northAngle")),
                 number(o, "moonElevation", 38));
    }
    return v(degrees360(az), asin(clamp(dir.y, -1, 1)) / RAD);
}
static double tenth(double angle) {
    return floor(angle * 10 + .5) / 10;
}
static void sky_direction(Json *patch, int cmd, V angles) {
    if (cmd == MOON_MOVE) {
        setnum(patch, "moonAzimuth", degrees360(tenth(angles.x - num(settings(plan()), "northAngle"))));
        setnum(patch, "moonElevation", tenth(angles.y));
    } else {
        setstr(patch, "sunSource", "generic");
        setstr(patch, "sunMode", "fixed");
        setbool(patch, "sunFollowsCamera", false);
        setnum(patch, "sunDirection", tenth(degrees360(90 - angles.x) - 180));
        setnum(patch, "sunTilt", tenth(-angles.y));
    }
}
void place_sky_body(V pixel) {
    V3 origin, dir;
    int cmd = app.mouse_nav;
    if ((cmd != SUN_MOVE && cmd != MOON_MOVE) || !view_ray(pixel, &origin, &dir))
        return;
    double az = atan2(dir.x, -dir.z) / RAD;
    double el = atan2(fmax(sin(2 * RAD), dir.y), hypot(dir.x, dir.z)) / RAD;
    Json *patch = node(OBJECT);
    sky_direction(patch, cmd, v(az, el));
    render_change(patch);
    drop(patch);
}
bool sun_interact(int cmd, V diff, bool commit0) {
    if (!solar_drag(cmd))
        return false;
    if (!commit0) {
        // Calculate from the initial direction so sub-degree drags accumulate,
        // and returning to the start also works after reaching an elevation limit.
        static V start, motion;
        if (!app.render_preview) {
            Json *o = render_options(plan(), app.lens);
            start = cmd == R_ROTATE ? v(num(o, "backdropRotation"), 0) : sky_angles(o, cmd);
            motion = v(0, 0);
            drop(o);
            app.render_preview = node(OBJECT);
        }
        motion = add(motion, diff);
        if (cmd == R_ROTATE)
            setnum(app.render_preview, "backdropRotation", degrees360(start.x - motion.x * .25));
        else
            sky_direction(app.render_preview, cmd,
                          v(start.x + motion.x * .006 / RAD, clamp(start.y - motion.y * .005 / RAD, 2, 89)));
        redraw();
    } else if (app.render_preview) {
        Json *patch = app.render_preview;
        app.render_preview = NULL;
        render_change(patch);
        drop(patch);
    }
    return true;
}
static void selected_shadows(bool make) {
    if (!solar_selection(false)) {
        notice(L"Select one or more Sun Angle arrows first.");
        return;
    }
    for (int i = 0; i < selection_count(); i++) {
        Json *source = solar_source(selected_at(i));
        if (item_locked(get(get(plan(), "sunShadows"), id(source)))) {
            notice(L"Unlock the shadow's layer before changing its outline.");
            return;
        }
    }
    typedef struct {
        Json *source, *loops;
    } Pending;
    Pending *items = resize(NULL, (size_t)selection_count() * sizeof *items);
    int n = 0;
    bool ok = true, any = false;
    size_t total = 0;
    for (int i = 0; i < selection_count() && ok; i++) {
        Json *o = solar_source(selected_at(i));
        int k = 0;
        while (k < n && items[k].source != o)
            k++;
        if (k < n)
            continue;
        Json *loops = make ? shadow_loops(plan(), o) : NULL;
        items[n++] = (Pending){o, loops};
        EACH (loops, j)
            total += count(at(loops, j));
        any |= count(loops) > 0;
        ok = !make || (loops && total <= 250000);
    }
    if (ok) {
        Json *p = plan(), *shadows = make ? ensure(p, "sunShadows", OBJECT) : get(p, "sunShadows");
        select_one(NULL);
        for (int i = 0; i < n; i++) {
            Json *o = items[i].source;
            if (make)
                put(shadows, id(o), items[i].loops);
            else
                unset(shadows, id(o));
            toggle_selection(o);
        }
        changed(true);
        if (make && !any)
            notice(L"No shadow was found. Check the sun altitude and visible model.");
    } else {
        for (int i = 0; i < n; i++)
            drop(items[i].loops);
        notice(L"The projected shadows are too complex. Select fewer sun angles.");
    }
    free(items);
}
bool solar_command(int cmd) {
    if (cmd == SUN_ANGLE) {
        if (!level_allowed(plan(), floor_data()))
            notice(L"Place a sun angle on the first floor or the level directly below it.");
        else
            start_variant(LINE_TOOL, SUN_ANGLE, NULL);
    } else if (cmd == SUN_CLEAR || cmd == SUN_SHAPE) {
        selected_shadows(cmd == SUN_SHAPE);
    } else if (cmd == SUN_SPEC)
        sunlight_dialog();
    else if (cmd == SUN_DATE)
        location_dialog();
    else if (cmd == SUN_STUDY)
        study_dialog();
    else if (cmd == SUN_IMAGES)
        export_study();
    else if (cmd == SUN_NOW) {
        solar_stop();
        Json *s = settings(plan());
        FILETIME utc;
        GetSystemTimeAsFileTime(&utc);
        solar_date(s, get(s, "sun"), utc);
        Json *patch = node(OBJECT);
        sun_time_mode(patch);
        render_change(patch);
        drop(patch);
        changed(true);
    } else if (solar_drag(cmd)) {
        solar_stop();
        if (app.view == PLAN_VIEW)
            show_view(ORBIT_VIEW);
        if (app.mouse_nav == cmd)
            return nav_escape();
        Json *o = render_options(plan(), app.lens);
        bool following = cmd == SUN_MOVE && flag(o, "sunFollowsCamera");
        bool sphere = is(o, "backdrop", "image") &&
                      (flag(o, "backdropSpherical") ||
                       flag(find_id(get(plan(), "renderBackdrops"), text(o, "backdropImage")), "spherical"));
        drop(o);
        if (following || (cmd == R_ROTATE && !sphere)) {
            notice(following ? L"Turn off Sun Follows Camera in Adjust Sunlight before moving the sun."
                             : L"Choose a spherical backdrop image before rotating the backdrop.");
            return true;
        }
        set_tool(SELECT_TOOL);
        section_reset();
        nav_reset();
        app.mouse_nav = cmd;
        update_ui();
        redraw();
    } else
        return false;
    return true;
}
