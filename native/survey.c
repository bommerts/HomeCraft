#include "desktop.h"
#include <ctype.h>

static double positive_degrees(double d) {
    d = fmod(d, 360);
    return d < 0 ? d + 360 : d;
}
static char *spaces(char *p) {
    while (isspace((unsigned char)*p))
        p++;
    return p;
}
static char *trimmed(char *p) {
    p = spaces(p);
    size_t n = strlen(p);
    while (n && isspace((unsigned char)p[n - 1]))
        p[--n] = 0;
    return p;
}
static int unit_token(char **p) {
    char *s = *p;
    const char *names[][9] = {
        {"DEGREES", "DEGREE", "DEG", "D", "\xc2\xb0", "\xc2\xba", NULL},
        {"MINUTES", "MINUTE", "MIN", "M", "'", "\xe2\x80\xb2", "\xe2\x80\x99", "\xe2\x80\x98", NULL},
        {"SECONDS", "SECOND", "SEC", "S", "\"", "\xe2\x80\xb3", "\xe2\x80\x9d", "\xe2\x80\x9c", NULL}};
    if (!strncmp(s, "''", 2)) {
        *p += 2;
        return 2;
    }
    if (*s == '\x60') {
        (*p)++;
        return 1;
    }
    for (int k = 0; k < 3; k++)
        for (int i = 0; names[k][i]; i++) {
            size_t len = strlen(names[k][i]);
            if (!strncmp(s, names[k][i], len)) {
                *p += len;
                return k;
            }
        }
    return -1;
}
static bool dms(char *p, double *out) {
    int next = 0;
    double vals[3] = {0};
    while (*p) {
        if (next >= 3 || (!isdigit((unsigned char)*p) && *p != '.'))
            return false;
        char *end;
        double n = strtod(p, &end);
        if (end == p || !isfinite(n) || n < 0)
            return false;
        p = spaces(end);
        int unit0 = unit_token(&p);
        if (unit0 < 0)
            unit0 = next;
        if (unit0 < next || (unit0 && n >= 60))
            return false;
        vals[unit0] = n;
        next = unit0 + 1;
        p = spaces(p);
        if (*p == '-' || *p == ',') {
            p = spaces(p + 1);
            if (!*p)
                return false;
        }
    }
    *out = vals[0] + vals[1] / 60 + vals[2] / 3600;
    return next > 0;
}
bool read_angle_degrees(const char *s, double *angle) {
    char buffer[256];
    if (!s || !angle || strlen(s) >= sizeof buffer)
        return false;
    strcpy(buffer, s);
    for (char *q = buffer; *q; q++)
        *q = (char)toupper((unsigned char)*q);
    char *p = trimmed(buffer);
    double sign = *p == '-' ? -1 : 1;
    if (*p == '-' || *p == '+')
        p = spaces(p + 1);
    if (strchr(p, '-') || strchr(p, ',') || !dms(p, angle))
        return false;
    *angle *= sign;
    return isfinite(*angle) && fabs(*angle) <= 1e7;
}
void format_dms(char out[64], double angle) {
    if (!isfinite(angle) || fabs(angle) > 1e7) {
        strcpy(out, "?");
        return;
    }
    long long seconds = llround(fabs(angle) * 3600);
    const char *sign = angle < 0 && seconds ? "-" : "";
    int d = (int)(seconds / 3600), m = (int)(seconds / 60 % 60), s = (int)(seconds % 60);
    if (s)
        snprintf(out, 64, "%s%d°%d'%d\"", sign, d, m, s);
    else if (m)
        snprintf(out, 64, "%s%d°%d'", sign, d, m);
    else
        snprintf(out, 64, "%s%d°", sign, d);
}
bool read_bearing(const char *s, double *angle) {
    char buffer[256];
    if (!s || strlen(s) >= sizeof buffer || !angle)
        return false;
    strcpy(buffer, s);
    for (char *q = buffer; *q; q++)
        *q = (char)toupper((unsigned char)*q);
    char *p = trimmed(buffer);
    size_t n = strlen(p);
    const char *due[] = {"N", "E", "S", "W", "NORTH", "EAST", "SOUTH", "WEST"};
    for (int i = 0; i < COUNT(due); i++)
        if (SAME(p, due[i])) {
            *angle = i % 4 * 90.;
            return true;
        }
    double a = 0;
    if (n >= 2 && (*p == 'N' || *p == 'S') && (p[n - 1] == 'E' || p[n - 1] == 'W')) {
        bool north = *p == 'N', east = p[n - 1] == 'E';
        p[n - 1] = 0;
        p = trimmed(p + 1);
        if ((*p && !dms(p, &a)) || a > 90)
            return false;
        *angle = positive_degrees(north ? (east ? a : -a) : (east ? 180 - a : 180 + a));
        return true;
    }
    if (!strncmp(p, "AZ", 2)) {
        p = spaces(p + (!strncmp(p, "AZIMUTH", 7) ? 7 : 2));
        if (*p == '.' || *p == '=' || *p == ':')
            p = spaces(p + 1);
    }
    if (!dms(p, &a) || a > 360)
        return false;
    *angle = positive_degrees(a);
    return true;
}
V survey_leg(double bearing, double distance, double north) {
    double r = (bearing + north) * PI / 180;
    return mul(v(sin(r), -cos(r)), distance);
}
void format_bearing(V d, double north, char out[64]) {
    double deg = positive_degrees(round(positive_degrees(atan2(d.x, -d.y) * 180 / PI - north) * 3600) / 3600);
    bool north0 = deg <= 90 || deg >= 270, east = deg <= 180;
    int sec = (int)round((north0 ? (east ? deg : 360 - deg) : fabs(180 - deg)) * 3600);
    snprintf(out, 64, "%c %d\xc2\xb0%02d'%02d\" %c", north0 ? 'N' : 'S', sec / 3600, (sec / 60) % 60, sec % 60,
             east ? 'E' : 'W');
}
bool survey_distance(const char *s, bool metric, double *length0) {
    if (!s)
        return false;
    bool bare = true;
    for (const char *p = s; *p; p++)
        if (!isdigit((unsigned char)*p) && !isspace((unsigned char)*p) && *p != '.' && *p != ',')
            bare = false;
    if (!read_length(s, metric ? METERS : INCHES, length0))
        return false;
    if (!metric && bare)
        *length0 *= 12;
    return *length0 > 0 && *length0 < 1e7;
}

enum { SURVEY_COLUMNS = 64, SURVEY_SAMPLES = 20, SURVEY_LIMIT = 50000 };
typedef struct {
    int axis[3], columns, valid, skipped;
    double samples[SURVEY_SAMPLES][SURVEY_COLUMNS];
    char delimiter, header[SURVEY_COLUMNS][112];
    bool first_row;
} SurveyFile;
static int columns(char *s, char delim, char *values[SURVEY_COLUMNS]) {
    int n = 0;
    while (n < SURVEY_COLUMNS) {
        char *p = s;
        bool quoted = false;
        while (*p) {
            if (*p == '"')
                quoted = !quoted;
            if (!quoted && (delim == ' ' ? isspace((unsigned char)*p) : *p == delim))
                break;
            p++;
        }
        bool last = !*p;
        if (!last)
            *p++ = 0;
        char *val = trimmed(s);
        size_t len = strlen(val);
        if (len >= 2 && *val == '"' && val[len - 1] == '"') {
            val[len - 1] = 0;
            val++;
        }
        values[n++] = val;
        if (last)
            break;
        s = delim == ' ' ? spaces(p) : p;
    }
    return n;
}
static int header_axis(const char *key) {
    char name[64];
    int n = 0;
    for (const char *p = key; *p && n < 63; p++)
        if (isalpha((unsigned char)*p))
            name[n++] = (char)tolower((unsigned char)*p);
    name[n] = 0;
    const char *opts[][10] = {{"x", "easting", "east", "e", "lon", "longitude", NULL},
                              {"y", "northing", "north", "n", "lat", "latitude", NULL},
                              {"z", "elevation", "elev", "el", "height", "h", "alt", "altitude", NULL}};
    for (int i = 0; i < 3; i++)
        for (int j = 0; opts[i][j]; j++)
            if (SAME(name, opts[i][j]))
                return i;
    return -1;
}
static char survey_delimiter(const char *line) {
    int tabs = 0, commas = 0, semicolons = 0;
    bool quoted = false;
    for (; *line; line++) {
        if (*line == '"')
            quoted = !quoted;
        if (!quoted) {
            tabs += *line == '\t';
            commas += *line == ',';
            semicolons += *line == ';';
        }
    }
    if (tabs && tabs >= commas && tabs >= semicolons)
        return '\t';
    if (commas && commas >= semicolons)
        return ',';
    return semicolons ? ';' : ' ';
}
static int survey_row(FILE *file, SurveyFile *state, double values[SURVEY_COLUMNS], bool detect) {
    char line[8192];
    while (fgets(line, sizeof line, file)) {
        if (!strchr(line, '\n') && !feof(file)) {
            int ch;
            do {
                ch = fgetc(file);
            } while (ch != EOF && ch != '\n');
            state->skipped++;
            continue;
        }
        char *p = trimmed(line);
        if (!strncmp(p, "\xef\xbb\xbf", 3))
            p = spaces(p + 3);
        if (!*p || *p == '#' || !strncmp(p, "//", 2))
            continue;
        if (!state->delimiter)
            state->delimiter = survey_delimiter(p);
        char *cells[SURVEY_COLUMNS];
        int n = columns(p, state->delimiter, cells), valid = 0;
        if (n > state->columns)
            state->columns = n;
        for (int k = 0; k < SURVEY_COLUMNS; k++) {
            values[k] = NAN;
            if (k >= n || !*cells[k])
                continue;
            char *end;
            char *start = spaces(cells[k]);
            double x = strtod(start, &end);
            if (end > start && !*spaces(end) && isfinite(x) &&
                (size_t)(end - start) == strspn(start, "0123456789.+-eE")) {
                values[k] = x;
                valid++;
            }
        }
        bool first = !state->first_row;
        state->first_row = true;
        if (valid < 3) {
            if (first && valid < min(3, n)) {
                if (detect)
                    for (int k = 0; k < n; k++) {
                        snprintf(state->header[k], sizeof state->header[k], "%s", cells[k]);
                        int axis = header_axis(cells[k]);
                        if (axis >= 0 && state->axis[axis] < 0)
                            state->axis[axis] = k;
                    }
            } else
                state->skipped++;
            continue;
        }
        state->valid++;
        return n;
    }
    return 0;
}
static bool survey_guess(FILE *file, SurveyFile *info) {
    for (int j = 0; j < 3; j++)
        info->axis[j] = -1;
    while (info->valid < SURVEY_SAMPLES && survey_row(file, info, info->samples[info->valid], true)) {
    }
    if (!info->valid || fseek(file, 0, SEEK_SET) != 0)
        return false;
    if (info->axis[0] < 0 || info->axis[1] < 0 || info->axis[2] < 0) {
        int indexes[SURVEY_COLUMNS] = {0, 1, 2}, n = 0;
        bool ids = true;
        for (int k = 0; k < info->columns; k++) {
            bool good = true;
            for (int j = 0; j < info->valid; j++) {
                double value = info->samples[j][k];
                if (!isfinite(value))
                    good = false;
                if (!k && value != floor(value))
                    ids = false;
            }
            if (good)
                indexes[n++] = k;
        }
        bool pnez = n >= 4 && ids && indexes[0] == 0;
        info->axis[0] = indexes[pnez ? 2 : 0];
        info->axis[1] = indexes[1];
        info->axis[2] = indexes[pnez ? 3 : 2];
    }
    info->first_row = false;
    info->valid = info->skipped = 0;
    return true;
}

typedef struct {
    V p;
    double z;
} SurveyPoint;
typedef struct {
    SurveyPoint *data;
    Bounds bounds;
    double low, high;
    int n, capacity, skipped;
    bool limited, outside, distant;
    const wchar_t *error;
} SurveyCloud;
static double survey_scale(Json *options) {
    return is(options, "unit", "usft") ? 12.000024000048
           : is(options, "unit", "m")  ? 1 / .0254
           : is(options, "unit", "mm") ? 1 / 25.4
           : is(options, "unit", "in") ? 1
                                       : 12;
}
static int survey_axis(Json *opts, const char *axis, int fallback) {
    Json *value = get(opts, axis);
    double x = number(opts, axis, fallback + 1);
    if (value && value->kind == STRING) {
        const char *s = str(value);
        if (!*s || s[strspn(s, "0123456789")])
            return -1;
        x = strtod(s, NULL);
    }
    return x >= 1 && x <= SURVEY_COLUMNS && floor(x) == x ? (int)x - 1 : -1;
}
static const wchar_t *scan_cloud(FILE *file, SurveyFile *source, Json *options, SurveyCloud *out,
                                 Json *summary) {
    SurveyFile info = *source;
    if (fseek(file, 0, SEEK_SET) != 0)
        return L"Cannot reread this survey file.";
    const char *axes[] = {"x", "y", "z"};
    for (int i = 0; i < 3; i++) {
        info.axis[i] = survey_axis(options, axes[i], source->axis[i]);
        if (info.axis[i] < 0 || info.axis[i] >= info.columns)
            return L"Choose a valid column for each coordinate.";
        if (summary)
            setnum(summary, axes[i], info.axis[i] + 1);
    }
    if (info.axis[0] == info.axis[1] || info.axis[1] == info.axis[2] || info.axis[2] == info.axis[0])
        return L"Choose separate columns for easting, northing and elevation.";
    double scale = survey_scale(options);
    bool north = option(options, "northUp", true),
         center = get(options, "place") ? !is(options, "place", "keep") : flag(options, "center");
    double row[SURVEY_COLUMNS];
    Bounds raw = {0};
    while (survey_row(file, &info, row, false)) {
        double x = row[info.axis[0]], y = row[info.axis[1]], z = row[info.axis[2]] * scale;
        V q = v(x * scale, y * (north ? -scale : scale));
        if (!isfinite(q.x + q.y + z) || fabs(z) > 1e7 || fabs(q.x) > 1e12 || fabs(q.y) > 1e12) {
            info.skipped++;
            continue;
        }
        if (out->n < 50 && (fabs(x) > 20000 || fabs(y) > 20000))
            out->distant = true;
        if (out->n >= SURVEY_LIMIT) {
            out->limited = true;
            if (summary)
                setbool(summary, "limited", true);
            return L"More than 50,000 elevation points. Choose a smaller survey.";
        }
        if (out->n == out->capacity) {
            out->capacity = min(SURVEY_LIMIT, out->capacity ? out->capacity * 2 : 256);
            out->data = resize(out->data, (size_t)out->capacity * sizeof *out->data);
        }
        // Survey northings can exceed the plan's drawing limits before centering.
        if (!out->n)
            raw.lo = raw.hi = q;
        else {
            raw.lo = v(fmin(raw.lo.x, q.x), fmin(raw.lo.y, q.y));
            raw.hi = v(fmax(raw.hi.x, q.x), fmax(raw.hi.y, q.y));
        }
        out->data[out->n++] = (SurveyPoint){q, z};
    }
    out->skipped = info.skipped;
    if (summary) {
        setnum(summary, "skipped", info.skipped);
        setnum(summary, "columns", info.columns);
    }
    if (ferror(file))
        return L"Unable to read the survey file.";
    if (!out->n)
        return L"No complete rows with these columns.";
    V origin = pt(options, is(options, "place", "view") ? "view" : "origin");
    V shift = center ? sub(origin, mul(add(raw.lo, raw.hi), .5)) : v(0, 0);
    for (int i = 0; i < out->n; i++) {
        SurveyPoint *point0 = out->data + i;
        V q = add(point0->p, shift);
        if (fabs(q.x) > 1e7 || fabs(q.y) > 1e7)
            out->outside = true;
        if (center) {
            point0->p = v(floor(q.x * 100 + .5) / 100, floor(q.y * 100 + .5) / 100);
            point0->z = floor(point0->z * 100 + .5) / 100;
        }
        include(&out->bounds, point0->p);
        if (!i || point0->z < out->low)
            out->low = point0->z;
        if (!i || point0->z > out->high)
            out->high = point0->z;
    }
    return out->outside ? L"Survey coordinates are outside the plan. Choose a centered placement." : NULL;
}
static void append_survey(Json *terrain, const SurveyCloud *cloud) {
    for (int i = 0; i < cloud->n; i++) {
        Json *o = create(terrain, "points", NULL);
        setpt(o, "p", cloud->data[i].p);
        setnum(o, "z", cloud->data[i].z);
    }
}
Json *survey_points(FILE *file, Json *options, Json *summary) {
    SurveyFile info = {0};
    if (summary) {
        const char *keys[] = {"x", "y", "z", "skipped", "columns", "limited"};
        for (int i = 0; i < COUNT(keys); i++)
            unset(summary, keys[i]);
    }
    if (!file || !survey_guess(file, &info))
        return NULL;
    SurveyCloud cloud = {0};
    const wchar_t *error = scan_cloud(file, &info, options, &cloud, summary);
    Json *points = NULL;
    if (!error) {
        Json *owner = node(OBJECT);
        append_survey(owner, &cloud);
        points = get(owner, "points");
        owner->n = 0;
        drop(owner);
    }
    free(cloud.data);
    return points;
}
void show_site(void) {
    if (app.view != PLAN_VIEW)
        show_view(PLAN_VIEW);
    Json *l = site_floor(plan()), *levels = get(plan(), "levels");
    if (l != floor_data())
        EACH (levels, i)
            if (at(levels, i) == l) {
                change_floor(i);
                break;
            }
}

typedef struct {
    FILE *file;
    SurveyFile info;
    SurveyCloud cloud;
    uint64_t stamp;
    int existing;
} SurveyImport;

static const wchar_t *survey_update(SurveyImport *d, Json *options) {
    static const char *const keys[] = {"x", "y", "z", "unit", "place", "northUp", "origin", "view"};
    uint64_t stamp = 0;
    for (int k = 0; k < COUNT(keys); k++)
        stamp = json_stamp(stamp, get(options, keys[k]));
    if (stamp != d->stamp || (!d->cloud.n && !d->cloud.error)) {
        d->stamp = stamp;
        free(d->cloud.data);
        d->cloud = (SurveyCloud){0};
        d->cloud.error = scan_cloud(d->file, &d->info, options, &d->cloud, NULL);
    }
    if (d->cloud.error)
        return d->cloud.error;
    if (!flag(options, "replace") && d->existing + d->cloud.n > SURVEY_LIMIT)
        return L"More than 50,000 points in total. Choose Replace elevation points or use a smaller survey.";
    return NULL;
}

static void survey_diagram(HDC dc, RECT r, Json *draft, void *context) {
    SurveyImport *d = context;
    const wchar_t *error = survey_update(d, draft);
    SurveyCloud *cloud = &d->cloud;
    theme_fill(dc, &r, ui_palette.field);
    SetBkMode(dc, TRANSPARENT);
    SetTextColor(dc, ui_palette.text);
    InflateRect(&r, -8, -8);
    if (error) {
        DrawTextW(dc, error, -1, &r, DT_CENTER | DT_WORDBREAK | DT_NOPREFIX);
        return;
    }
    Bounds box = cloud->bounds;
    V size = sub(box.hi, box.lo), center = mul(add(box.hi, box.lo), .5);
    char values[5][64];
    plan_length(values[0], size.x, plan());
    plan_length(values[1], size.y, plan());
    format_area(values[2], size.x * size.y, units(plan()));
    plan_length(values[3], cloud->low, plan());
    plan_length(values[4], cloud->high, plan());
    wchar_t parts[5][96], label[720];
    for (int i = 0; i < 5; i++)
        wide(parts[i], COUNT(parts[i]), values[i]);
    swprintf(label, COUNT(label), L"%d elevation points, %d skipped\r\n%ls x %ls (%ls)\r\nElevation %ls to %ls",
             cloud->n, cloud->skipped, parts[0], parts[1], parts[2], parts[3], parts[4]);
    RECT body = r, info = r;
    DrawTextW(dc, label, -1, &info, DT_CENTER | DT_WORDBREAK | DT_NOPREFIX | DT_CALCRECT);
    info.top = r.bottom - min(r.bottom - r.top, info.bottom - info.top);
    info.right = r.right;
    info.bottom = r.bottom;
    DrawTextW(dc, label, -1, &info, DT_CENTER | DT_WORDBREAK | DT_NOPREFIX);
    body.bottom = info.top - 12;
    if (body.bottom < body.top + 20 || r.right <= r.left + 20)
        return;
    V at0 = v((body.left + body.right) * .5, (body.top + body.bottom) * .5);
    double zoom =
        fmin((body.right - body.left - 14) / fmax(1, size.x), (body.bottom - body.top - 14) / fmax(1, size.y));
    int state = SaveDC(dc);
    SelectObject(dc, GetStockObject(DC_PEN));
    SelectObject(dc, GetStockObject(NULL_BRUSH));
    SetDCPenColor(dc, ui_palette.border);
    V half = mul(size, zoom * .5);
    if (flag(draft, "fit"))
        Rectangle(dc, (int)round(at0.x - half.x), (int)round(at0.y - half.y), (int)round(at0.x + half.x) + 1,
                  (int)round(at0.y + half.y) + 1);
    SelectObject(dc, GetStockObject(DC_BRUSH));
    SelectObject(dc, GetStockObject(NULL_PEN));
    int step = (cloud->n + 4095) / 4096;
    for (int k = 0; k < cloud->n; k += step) {
        SurveyPoint sample = cloud->data[k];
        V q = add(at0, mul(sub(sample.p, center), zoom));
        int x = (int)round(q.x), y = (int)round(q.y);
        int radius = cloud->n > 1000 ? 1 : cloud->n > 100 ? 2 : 3;
        SetDCBrushColor(dc, sample.z >= (cloud->low + cloud->high) * .5 ? ui_palette.accent : ui_palette.text);
        Ellipse(dc, x - radius, y - radius, x + radius + 1, y + radius + 1);
    }
    RestoreDC(dc, state);
}
static void set_survey_extent(Json *terrain, Bounds box) {
    // A single station or straight traverse still needs a nonzero terrain area.
    if (box.hi.x - box.lo.x <= .5) {
        box.lo.x -= 60;
        box.hi.x += 60;
    }
    if (box.hi.y - box.lo.y <= .5) {
        box.lo.y -= 60;
        box.hi.y += 60;
    }
    Json *per = put(terrain, "perimeter", node(ARRAY));
    push(per, point(box.lo));
    push(per, point(v(box.hi.x, box.lo.y)));
    push(per, point(box.hi));
    push(per, point(v(box.lo.x, box.hi.y)));
}
static void import_data(void) {
    wchar_t *path = select_path(
        false, L"csv",
        L"Elevation data (*.csv, *.txt, *.xyz, *.tsv)\0*.csv;*.txt;*.xyz;*.tsv\0All files\0*.*\0\0");
    if (!path)
        return;
    SurveyImport d = {.file = _wfopen(path, L"rb")};
    if (!d.file || !survey_guess(d.file, &d.info)) {
        free(path);
        if (d.file)
            fclose(d.file);
        notice(L"Select a text file with at least three numeric columns for east, north and elevation.");
        return;
    }
    Json *opts = node(OBJECT), *names = node(ARRAY), *terrain = get(plan(), "terrain");
    d.existing = count(get(terrain, "points"));
    for (int i = 0; i < d.info.columns; i++) {
        char index[12], label[192];
        snprintf(index, sizeof index, "%d", i + 1);
        if (*d.info.header[i])
            snprintf(label, sizeof label, "%d. %s", i + 1, d.info.header[i]);
        else
            snprintf(label, sizeof label, "Column %d", i + 1);
        setstr(list_row(names, label, NULL), "id", index);
    }
    const char *axes[] = {"x", "y", "z"};
    for (int i = 0; i < 3; i++)
        setstr(opts, axes[i], id(at(names, d.info.axis[i])));
    setstr(opts, "unit", units(plan()) >= MM ? "m" : "ft");
    setbool(opts, "northUp", true);
    setbool(opts, "fit", count(get(terrain, "perimeter")) < 3);
    setbool(opts, "replace", false);
    Bounds home = site_building_bounds(plan());
    setpt(opts, "origin", home.valid ? mul(add(home.lo, home.hi), .5) : v(0, 0));
    setpt(opts, "view", app.center);
    setstr(opts, "place", home.valid ? "house" : "keep");
    survey_update(&d, opts);
    if (d.cloud.distant || d.cloud.outside)
        setstr(opts, "place", "house");
    setbool(opts, "linear", d.cloud.n > 300);
    const Setting fields[] = {
        {L"Terrain Data", "x", L"Easting column", CHOICE, 0, 0, 0, NULL, names},
        {L"Terrain Data", "y", L"Northing column", CHOICE, 0, 0, 0, NULL, names},
        {L"Terrain Data", "z", L"Elevation column", CHOICE, 0, 0, 0, NULL, names},
        {L"Terrain Data", "unit", L"File units", CHOICE, 0, 0, 0,
         "ft=Feet|usft=US survey feet|in=Inches|m=Meters|mm=Millimeters"},
        {L"Terrain Data", "place", L"Place points", CHOICE, 0, 0, 0,
         home.valid ? "house=Center on house|keep=Keep coordinates|view=Center on current view"
                    : "house=Center on plan origin|keep=Keep coordinates|view=Center on current view"},
        {L"Terrain Data", "northUp", L"North is up", CHECK_BOX, 1},
        {L"Terrain Data", "fit", L"Fit perimeter to imported points", CHECK_BOX},
        {L"Terrain Data", "replace", L"Replace elevation points", CHECK_BOX},
        {L"Terrain Data", "linear", L"Use linear smoothing", CHECK_BOX}};
    wchar_t caption[512];
    const wchar_t *base = wcsrchr(path, L'\\');
    swprintf(caption, COUNT(caption), L"Import Terrain Data (%d columns)   %.460ls", d.info.columns,
             base ? base + 1 : path);
    free(path);
    Inspector ui = {caption, opts, fields, COUNT(fields), .diagram = survey_diagram, .context = &d};
    while (inspect_settings(&ui)) {
        const wchar_t *error = survey_update(&d, opts);
        if (error) {
            notice(error);
            continue;
        }
        Json *t = terrain_edit();
        if (flag(opts, "replace"))
            put(t, "points", node(ARRAY));
        append_survey(t, &d.cloud);
        if (flag(opts, "linear"))
            setstr(t, "smoothing", "linear");
        if (flag(opts, "fit"))
            set_survey_extent(t, d.cloud.bounds);
        select_one(t);
        changed(true);
        if (get(plan(), "terrain") == t) {
            fit_plan();
            swprintf(caption, COUNT(caption), L"Imported %d elevation point%ls. Skipped %d row%ls.", d.cloud.n,
                     d.cloud.n == 1 ? L"" : L"s", d.cloud.skipped, d.cloud.skipped == 1 ? L"" : L"s");
            notice(caption);
        }
        break;
    }
    drop(names);
    drop(opts);
    free(d.cloud.data);
    fclose(d.file);
}
typedef struct {
    wchar_t labels[2][56], page[48];
    char keys[2][28];
    char bearing[64], length[64];
    V delta;
} ParcelLeg;
typedef struct {
    ParcelLeg *legs;
    int slots;
    bool metric;
    double north;
} Traverse;
void parcel_area(char out[64], double area, Units u) {
    if (u >= MM)
        snprintf(out, 64, "%.3f ha", fabs(area) * .0254 * .0254 / 10000);
    else
        snprintf(out, 64, "%.3f ac", fabs(area) / 144 / 43560);
}
static Json *traverse_points(const Traverse *tr, Json *draft, double *closure, int *error) {
    Json *out = node(ARRAY);
    V q = xy(draft);
    push(out, point(q));
    *error = -1;
    for (int i = 0; i < tr->slots; i++) {
        const ParcelLeg *leg = tr->legs + i;
        const char *az = text(draft, leg->keys[0]), *len = text(draft, leg->keys[1]);
        if (!*az && !*len)
            continue;
        V delta;
        if (SAME(az, leg->bearing) && SAME(len, leg->length))
            delta = leg->delta;
        else {
            double angle, d;
            if (!read_bearing(az, &angle) || !survey_distance(len, tr->metric, &d)) {
                *error = i;
                break;
            }
            if (*leg->length && SAME(len, leg->length))
                d = length(leg->delta);
            delta = *leg->bearing && SAME(az, leg->bearing) ? mul(unit(leg->delta), d)
                                                            : survey_leg(angle, d, tr->north);
        }
        q = add(q, delta);
        if (!isfinite(q.x + q.y) || fabs(q.x) > 1e7 || fabs(q.y) > 1e7 || length(delta) < .5) {
            *error = i;
            break;
        }
        push(out, point(q));
    }
    *closure = dist(q, xy(draft));
    if (flag(draft, "closed") && count(out) > 1 && *closure < .5)
        remove_at(out, count(out) - 1);
    return out;
}
static void parcel_diagram(HDC dc, RECT r, Json *draft, void *context) {
    const Traverse *tr = context;
    double closure;
    int error;
    Json *pts = traverse_points(tr, draft, &closure, &error);
    int n = count(pts);
    bool closed = flag(draft, "closed") && n >= 3;
    FillRect(dc, &r, GetSysColorBrush(COLOR_WINDOW));
    SetBkMode(dc, TRANSPARENT);
    SetTextColor(dc, GetSysColor(COLOR_WINDOWTEXT));
    TEXTMETRICW metrics;
    GetTextMetricsW(dc, &metrics);
    int line = metrics.tmHeight + 3;
    RECT summary = {4, r.bottom - 3 * line - 5, r.right - 4, r.bottom - 2};
    wchar_t label[256];
    double length0 = site_path_length(pts, closed);
    double scale = tr->metric ? .0254 : 1. / 12;
    const wchar_t *unit0 = tr->metric ? L"m" : L"ft";
    if (error >= 0) {
        SetTextColor(dc, RGB(167, 51, 40));
        swprintf(label, COUNT(label), L"Check the bearing and distance for leg %d.", error + 1);
    } else if (n < 2)
        wcscpy(label, L"Enter a bearing and distance.");
    else if (closed) {
        char area[64], land[64], buf[256];
        double total = fabs(polygon_signed_area(pts));
        format_area(area, total, units(plan()));
        parcel_area(land, total, units(plan()));
        snprintf(buf, sizeof buf, "Perimeter %.2f %s\n%s (%s)\n", length0 * scale, tr->metric ? "m" : "ft",
                 area, land);
        wide(label, COUNT(label), buf);
        size_t l = wcslen(label);
        if (closure < .5)
            wcscat(label, L"Closes at the starting point.");
        else
            swprintf(label + l, COUNT(label) - l, L"Closing segment %.3f %ls", closure * scale, unit0);
    } else
        swprintf(label, COUNT(label), L"Length %.2f %ls", length0 * scale, unit0);
    DrawTextW(dc, label, -1, &summary, DT_CENTER | DT_TOP | DT_NOPREFIX | DT_WORDBREAK);
    if (n >= 2 && summary.top > 36 && r.right >= 50) {
        Bounds box = {0};
        EACH (pts, i)
            include(&box, xy(at(pts, i)));
        V center = mul(add(box.lo, box.hi), .5), span = sub(box.hi, box.lo);
        double zoom = fmin((r.right - 42) / fmax(1, span.x), (summary.top - 34) / fmax(1, span.y));
        POINT *q = resize(NULL, ((size_t)n + 1) * sizeof *q);
        EACH (pts, i) {
            V at0 = add(v(r.right * .5, summary.top * .5), mul(sub(xy(at(pts, i)), center), zoom));
            q[i] = (POINT){(LONG)round(at0.x), (LONG)round(at0.y)};
        }
        q[n] = q[0];
        COLORREF ink = RGB(140, 59, 42);
        HPEN pen = CreatePen(PS_SOLID, 2, ink), dash = CreatePen(PS_DASH, 1, ink);
        HBRUSH fill = CreateSolidBrush(RGB(246, 239, 235));
        HGDIOBJ old = SelectObject(dc, GetStockObject(NULL_PEN)), brush = SelectObject(dc, fill);
        if (closed)
            Polygon(dc, q, n);
        SelectObject(dc, pen);
        Polyline(dc, q, n);
        if (closed) {
            if (closure >= .5)
                SelectObject(dc, dash);
            Polyline(dc, q + n - 1, 2);
            SelectObject(dc, pen);
        }
        SelectObject(dc, GetSysColorBrush(COLOR_WINDOW));
        for (int i = 0; i < n; i++) {
            int radius = i ? 3 : 5;
            Ellipse(dc, q[i].x - radius, q[i].y - radius, q[i].x + radius + 1, q[i].y + radius + 1);
        }
        SetTextColor(dc, ink);
        TextOutW(dc, q[0].x + 5, q[0].y - line, L"1", 1);
        V north = survey_leg(0, 14, tr->north);
        int x = r.right - 20, y = 23;
        MoveToEx(dc, x - (int)round(north.x), y - (int)round(north.y), NULL);
        LineTo(dc, x + (int)round(north.x), y + (int)round(north.y));
        TextOutW(dc, x + (int)round(north.x) - 4, y + (int)round(north.y) - line / 2, L"N", 1);
        SelectObject(dc, old);
        SelectObject(dc, brush);
        DeleteObject(pen);
        DeleteObject(dash);
        DeleteObject(fill);
        free(q);
    }
    drop(pts);
}

static void bearings(V start, Json *o, bool details) {
    Json *draft = node(OBJECT), *pts = get(o, "pts");
    bool metric = units(plan()) >= MM;
    double north = num(settings(plan()), "northAngle");
    int legs = count(pts) - (flag(o, "closed") ? 0 : 1);
    if (legs < 0)
        legs = 0;
    if (legs > 1024) {
        drop(draft);
        notice(L"This boundary has too many survey legs to edit as a table.");
        return;
    }
    int slots = legs + 16;
    ParcelLeg *info = resize(NULL, (size_t)slots * sizeof(ParcelLeg));
    memset(info, 0, (size_t)slots * sizeof *info);
    Setting *fields = resize(NULL, ((size_t)slots * 2 + 6) * sizeof *fields);
    int n = 0;
    setxy(draft, start);
    setbool(draft, "closed", option(o, "closed", true));
    setstr(draft, "label", text(o, "label"));
    setbool(draft, "showBearings", option(o, "showBearings", true));
    setnum(draft, "setback", num(o, "setback"));
    fields[n++] = (Setting){L"Parcel", "x", L"Starting X", DISTANCE, start.x, -1e7, 1e7};
    fields[n++] = (Setting){L"Parcel", "y", L"Starting Y", DISTANCE, start.y, -1e7, 1e7};
    fields[n++] = (Setting){L"Parcel", "closed", L"Close parcel", CHECK_BOX, 1};
    fields[n++] = (Setting){L"Parcel", "label", L"Label", LABEL};
    fields[n++] = (Setting){L"Parcel", "setback", L"Setback", DISTANCE, 0, 0, 2400};
    fields[n++] = (Setting){L"Parcel", "showBearings", L"Show bearings", CHECK_BOX, 1};
    for (int i = 0; i < slots; i++) {
        ParcelLeg *leg = info + i;
        int page = i / 4 * 4;
        swprintf(leg->page, COUNT(leg->page), L"Legs %d to %d", page + 1, page + 4);
        for (int j = 0; j < 2; j++) {
            snprintf(leg->keys[j], sizeof leg->keys[j], "%s%d", j ? "distance" : "bearing", i);
            swprintf(leg->labels[j], COUNT(leg->labels[j]), L"%d. %ls", i + 1,
                     !j       ? L"Bearing or azimuth"
                     : metric ? L"Distance (m)"
                              : L"Distance (ft)");
            fields[n++] = (Setting){leg->page, leg->keys[j], leg->labels[j], LABEL};
        }
        if (i < legs) {
            V d = sub(xy(at(pts, (i + 1) % count(pts))), xy(at(pts, i)));
            leg->delta = d;
            format_bearing(d, north, leg->bearing);
            setstr(draft, leg->keys[0], leg->bearing);
            snprintf(leg->length, sizeof leg->length, "%.9g", length(d) * (metric ? .0254 : 1. / 12));
            setstr(draft, leg->keys[1], leg->length);
        }
    }
    Traverse tr = {info, slots, metric, north};
    Inspector ui = {details ? L"Property Line Specification" : L"Property Line by Bearings",
                    draft,
                    fields,
                    n,
                    NULL,
                    details ? L"Parcel" : info[0].page};
    ui.diagram = parcel_diagram;
    ui.context = &tr;
    while (inspect_settings(&ui)) {
        int error;
        double closure;
        Json *out = traverse_points(&tr, draft, &closure, &error);
        bool closed = flag(draft, "closed");
        if (error >= 0) {
            wchar_t msg[256];
            swprintf(msg, COUNT(msg),
                     L"Check leg %d. Use a bearing like N 35 20 10 E or an azimuth like 125.5, plus a positive "
                     L"distance.",
                     error + 1);
            notice(msg);
            ui.initial_page = info[error].page;
            drop(out);
            continue;
        }
        if (count(out) < (closed ? 3 : 2)) {
            notice(L"Enter at least two legs for a closed parcel or one leg for an open boundary.");
            drop(out);
            continue;
        }
        if (!o)
            o = create(plan(), "propertyLines", NULL);
        bool unchanged = pts && count(out) == count(pts);
        for (int i = 0; unchanged && i < count(out); i++)
            if (dist(xy(at(out, i)), xy(at(pts, i))) > 1e-8)
                unchanged = false;
        if (unchanged)
            drop(out);
        else
            put(o, "pts", out);
        setbool(o, "closed", closed);
        setbool(o, "showBearings", flag(draft, "showBearings"));
        setstr(o, "label", text(draft, "label"));
        setnum(o, "setback", num(draft, "setback"));
        select_one(o);
        changed(true);
        if (closed && closure >= .5) {
            wchar_t msg[180];
            swprintf(msg, COUNT(msg),
                     L"The final point was %.2f %ls from the start. A closing segment was added.",
                     closure * (metric ? .0254 : 1. / 12), metric ? L"m" : L"ft");
            notice(msg);
        }
        break;
    }
    drop(draft);
    free(info);
    free(fields);
}
void survey_parcel(Json *o) {
    bearings(xy(at(get(o, "pts"), 0)), o, true);
}
bool survey_click(V p) {
    if (app.variant != SITE_BEARINGS)
        return false;
    set_tool(SELECT_TOOL);
    bearings(snap_position(p, false, false, false, false), NULL, false);
    return true;
}
bool survey_command(int cmd) {
    if (cmd == SITE_IMPORT) {
        show_site();
        import_data();
        return true;
    }
    if (cmd != SITE_BEARINGS)
        return false;
    show_site();
    if (SAME(entity_group(plan(), app.sel), "propertyLines"))
        bearings(xy(at(get(app.sel, "pts"), 0)), app.sel, false);
    else
        start_variant(SITE_POINT, SITE_BEARINGS, NULL);
    return true;
}
