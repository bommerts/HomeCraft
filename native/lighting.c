#include "desktop.h"

static Json *active_set(Json *p) {
    return find_id(get(p, "lightSets"), text(get(settings(p), "electrical"), "lightSet"));
}
bool has_lights(Json *o) {
    return count(get(definition(app.lib, o), "lights")) > 0 || count(get(get(o, "props"), "lightSources")) > 0;
}
bool light_state(Json *p, Json *o, double *brightness) {
    Json *set = active_set(p), *props = get(o, "props");
    if (brightness)
        *brightness = clamp(set ? number(get(set, "brightness"), id(o), 100) : number(props, "brightness", 100),
                            0, 1000) *
                      .01;
    if (set)
        return flag(get(set, "on"), id(o));
    if (is(o, "catalogId", "fx-wood-stove") || strstr(text(o, "catalogId"), "fx-fireplace-"))
        return option(props, "fire", true) && option(props, "on", true);
    return option(props, "on", true);
}
void set_light_state(Json *p, Json *o, int on, double percent) {
    Json *set = active_set(p), *props = set ? NULL : ensure(o, "props", OBJECT);
    if (on >= 0)
        setbool(set ? ensure(set, "on", OBJECT) : props, set ? id(o) : "on", on != 0);
    if (percent >= 0)
        setnum(set ? ensure(set, "brightness", OBJECT) : props, set ? id(o) : "brightness",
               round(clamp(percent, 0, 1000)));
}
Json *create_light_set(Json *p, const char *name, Json *from, bool selection) {
    if (count(get(p, "lightSets")) >= 128)
        return NULL;
    Json *set = create(p, "lightSets", NULL), *items = get(p, "objects");
    setstr(set, "name", name && *name ? name : "Light Set");
    Json *on = ensure(set, "on", OBJECT), *brightness = ensure(set, "brightness", OBJECT);
    EACH (items, i) {
        Json *o = at(items, i);
        if (!has_lights(o))
            continue;
        double value = 1;
        bool enabled = from ? flag(get(from, "on"), id(o)) : light_state(p, o, &value);
        if (from)
            value = number(get(from, "brightness"), id(o), 100) * .01;
        if (selection)
            enabled = selected(o);
        if (enabled)
            setbool(on, id(o), true);
        if (fabs(value - 1) > 1e-6)
            setnum(brightness, id(o), round(value * 100));
    }
    setstr(ensure(settings(p), "electrical", OBJECT), "lightSet", id(set));
    return set;
}
static double source_total(Json *list) {
    double sum = 0;
    EACH (list, i)
        sum += clamp(number(at(list, i), "lumens", 800), 0, 100000);
    return sum;
}
static double scaled(double value, double now, double before) {
    return before > 1e-6 ? value * now / before : value;
}
// Allocate the rounded fixture total once. Cap outliers first, then carry
// the rounding remainder forward so three 500 lm lamps can total 1000 lm.
static void distribute_power(Json *list, double desired) {
    double weights[64], total = 0;
    int n = 0;
    Json *lights[64];
    EACH (list, i) {
        Json *s = at(list, i);
        if (s->kind == OBJECT) {
            lights[n] = s;
            weights[n] = clamp(number(s, "lumens", 800), 0, 100000);
            total += weights[n++];
            if (n == COUNT(lights))
                break;
        }
    }
    double remaining = round(clamp(desired, 0, n * 100000.));
    int open = n;
    for (;;) {
        int before = open;
        for (int i = 0; i < n && total > 1e-8; i++)
            if (weights[i] >= 0 && remaining * weights[i] >= 100000 * total) {
                setnum(lights[i], "lumens", 100000);
                remaining -= 100000;
                total -= weights[i];
                weights[i] = -1;
                open--;
            }
        if (open == before)
            break;
    }
    for (int i = 0; i < n; i++) {
        if (weights[i] < 0)
            continue;
        double part = total > 1e-8 ? remaining * weights[i] / total : remaining / open;
        double value = clamp(round(part), fmax(0, remaining - (open - 1) * 100000.), fmin(100000, remaining));
        setnum(lights[i], "lumens", value);
        remaining -= value;
        total -= weights[i];
        open--;
    }
}
Json *light_sources(Json *o) {
    Json *it = definition(app.lib, o), *props = get(o, "props"), *own = get(props, "lightSources");
    bool custom = own && own->kind == ARRAY && count(own) > 0;
    Json *src = custom ? own : get(it, "lights"), *result = node(ARRAY);
    double desired = number(props, "lumens", -1), kelvin = num(props, "kelvin");
    EACH (src, i) {
        Json *source = at(src, i);
        if (source->kind != OBJECT)
            continue;
        if (count(result) >= 64)
            break;
        Json *q = push(result, copy(source));
        double amount = number(q, "lumens", 800);
        if (!custom) {
            if (kelvin >= 1000) {
                setnum(q, "kelvin", kelvin);
                unset(q, "color");
            }
            bool wall = is(it, "mount", "wall");
            setnum(q, "x", scaled(num(q, "x"), num(o, "width"), num(it, "width")));
            const char *x = wall ? "height" : "depth", *y = wall ? "depth" : "height";
            setnum(q, "y", scaled(num(q, "y"), num(o, x), num(it, x)));
            setnum(q, "fromBase", scaled(num(q, "fromBase"), num(o, y), num(it, y)));
            double angle = num(q, "direction") * PI / 180;
            if (flag(o, "mirrored"))
                angle = PI - angle;
            setnum(q, "direction", fmod((angle - num(o, "rotation")) * 180 / PI + 720, 360));
        }
        if (!*text(q, "name")) {
            char label[64];
            snprintf(label, sizeof(label), "Light %d", i + 1);
            setstr(q, "name", label);
        }
        if (!is(q, "type", "spot"))
            setstr(q, "type", "point");
        setnum(q, "lumens", clamp(amount, 0, 100000));
        Json *k = get(q, "kelvin");
        const char *hex = text(q, "color");
        if (!k || k->kind != NIL || !valid_color(hex))
            setnum(q, "kelvin", clamp(number(q, "kelvin", 2700), 1000, 12000));
        setnum(q, "cutoff", clamp(number(q, "cutoff", 90), 1, 180));
        setnum(q, "tilt", clamp(number(q, "tilt", -90), -90, 90));
        setnum(q, "direction", fmod(fmod(num(q, "direction"), 360) + 360, 360));
        setnum(q, "dropoff", clamp(number(q, "dropoff", .65), 0, 1));
        const char *keys[] = {"x", "y", "fromBase"};
        for (int j = 0; j < 3; j++)
            setnum(q, keys[j], clamp(num(q, keys[j]), -240, 240));
        setbool(q, "on", option(q, "on", true));
    }
    if (!custom && desired >= 0)
        distribute_power(result, desired);
    return result;
}
double fixture_lumens(Json *o) {
    if (!has_lights(o))
        return 0;
    Json *list = light_sources(o);
    double amount = source_total(list);
    drop(list);
    return amount;
}
void set_light_power(Json *o, double lumens, double kelvin) {
    Json *props = ensure(o, "props", OBJECT), *own = get(props, "lightSources");
    if (count(own)) {
        if (lumens >= 0)
            distribute_power(own, lumens);
        EACH (own, i) {
            Json *src = at(own, i);
            if (kelvin >= 1000) {
                setnum(src, "kelvin", clamp(kelvin, 1000, 12000));
                unset(src, "color");
            }
        }
        unset(props, "lumens");
        unset(props, "kelvin");
    } else {
        if (lumens >= 0)
            setnum(props, "lumens", round(clamp(lumens, 0, 6400000)));
        if (kelvin >= 1000)
            setnum(props, "kelvin", clamp(kelvin, 1000, 12000));
    }
}
uint32_t kelvin_rgb(double kelvin) {
    double t = clamp(kelvin, 1000, 40000) / 100;
    double r = t <= 66 ? 255 : 329.698727446 * pow(t - 60, -.1332047592);
    double g = t <= 66 ? 99.4708025861 * log(t) - 161.1195681661 : 288.1221695283 * pow(t - 60, -.0755148492);
    double b = t > 66 ? 255 : t <= 19 ? 0 : 138.5177312231 * log(t - 10) - 305.0447927307;
    return ((uint32_t)round(clamp(r, 0, 255)) << 16) | ((uint32_t)round(clamp(g, 0, 255)) << 8) |
           (uint32_t)round(clamp(b, 0, 255));
}
static double linear_channel(unsigned int code, bool adapt) {
    double c = (code & 255) / 255.;
    if (adapt)
        c += .45 * (1 - c);
    return c <= .04045 ? c / 12.92 : pow((c + .055) / 1.055, 2.4);
}
static V3 light_tint(Json *src) {
    bool k = num(src, "kelvin") >= 1000;
    uint32_t rgb = k ? kelvin_rgb(num(src, "kelvin")) : color(text(src, "color"), 0xffdfc4);
    V3 c = {linear_channel(rgb >> 16, k), linear_channel(rgb >> 8, k), linear_channel(rgb, k)};
    return k ? times(c, 1 / fmax(.000001, .2126 * c.x + .7152 * c.y + .0722 * c.z)) : c;
}
double light_gain(double lumens, bool spot, double half_angle) {
    double cd = fmax(0, lumens) / (spot ? 2 * PI * (1 - cos(clamp(half_angle, 5, 89) * PI / 180)) : 4 * PI);
    return cd * 39.37 * 39.37 * .035;
}
static Lamp lamp_of(Json *o, Json *it, Json *src, double z, double power, double range) {
    double x = num(src, "x"), y = num(src, "y"), depth = num(src, "fromBase"), h = num(o, "height");
    bool wall = is(it, "mount", "wall");
    V q = add(xy(o), rotate(v(flag(o, "mirrored") ? -x : x, wall ? depth - num(o, "depth") * .5 : y),
                            num(o, "rotation")));
    double up = wall ? h * .5 + y : is(it, "mount", "ceiling") ? h - depth : depth;
    double tilt = num(src, "tilt") * PI / 180, dir = num(src, "direction") * PI / 180,
           half = clamp(num(src, "cutoff") * .5, 1, 89);
    bool spot = is(src, "type", "spot");
    Lamp l = {.point = {q.x, z + up, q.y},
              .dir = {cos(tilt) * cos(dir), sin(tilt), -cos(tilt) * sin(dir)},
              .rgb = light_tint(src),
              .gain = light_gain(num(src, "lumens") * power, spot, half),
              .range = range,
              .cosine = cos(half * PI / 180),
              .dropoff = num(src, "dropoff"),
              .spot = spot,
              .shadows = flag(src, "shadows")};
    return l;
}
static double rank_lamp(Lamp l, V3 eye) {
    V3 v0 = plus(l.point, times(eye, -1));
    return l.gain / (dot3(v0, v0) + 144);
}
static void insert_lamp(Lamps *out, Lamp lamp, V3 eye, int cap) {
    if (cap <= 0 || lamp.gain <= 0)
        return;
    double score = rank_lamp(lamp, eye);
    int j = out->count;
    while (j > 0 && score > rank_lamp(out->lamps[j - 1], eye)) {
        if (j < cap)
            out->lamps[j] = out->lamps[j - 1];
        j--;
    }
    if (j < cap) {
        out->lamps[j] = lamp;
        if (out->count < cap)
            out->count++;
    }
}
static void choose_lamps(Lamps *out, Lamps *point, Lamps *spot, int cap) {
    int p = point->count, s = spot->count, n = cap / 4, a = p < n ? p : n, b = s < n ? s : n;
    if (p + s <= cap) {
        a = p;
        b = s;
    } else {
        int left = cap - a - b;
        int extra = (int)round((double)left * (p - a) / fmax(1, p - a + s - b));
        if (extra > p - a)
            extra = p - a;
        a += extra;
        left -= extra;
        b += s - b < left ? s - b : left;
        a += (int)fmin(p - a, cap - a - b);
    }
    out->count = 0;
    for (int i = 0; i < a; i++)
        out->lamps[out->count++] = point->lamps[i];
    for (int i = 0; i < b; i++)
        out->lamps[out->count++] = spot->lamps[i];
}
static Json *light_prefs(void) {
    return get(app.prefs, "lighting");
}
bool interior_lights(Json *p, int view) {
    if (app.lights_mode)
        return app.lights_mode > 0;
    if (!option(light_prefs(), "autoOn", true))
        return false;
    if (view == WALK_VIEW)
        return true;
    if (!option(get(p, "rendering"), "nightLights", option(get(settings(p), "sun"), "nightLights", true)))
        return false;
    if (p != plan())
        return solar_angles(settings(p)).y <= 0;
    Json *options = render_options(p, app.lens);
    V3 dir, tint;
    bool night = render_sun(options, p, (V3){-sin(app.yaw), 0, -cos(app.yaw)}, &dir, &tint) <= 0;
    drop(options);
    return night;
}

int light_limit(Json *p) {
    int max0 = (int)clamp(number(light_prefs(), "maxLights", 12), 0, MAX_SCENE_LIGHTS);
    return active_set(p) && max0 < 32 ? 32 : max0;
}
static int collect_emission(Json *p, V3 eye, Lamps *out, int cap, V3 *marks, int max_marks) {
    int n = 0;
    Lamps point = {0}, spot = {0};
    cap = (int)clamp(cap, 0, MAX_SCENE_LIGHTS);
    Json *items = get(p, "objects"), *levels = get(p, "levels");
    double brightness = clamp(number(light_prefs(), "brightness", 1), 0, 10);
    EACH (levels, i) {
        Json *level = at(levels, i);
        Faces f = {0};
        bool ready = false;
        EACH (items, j) {
            Json *o = at(items, j);
            if (!is(o, "levelId", id(level)) || !has_lights(o))
                continue;

            if (!out && !get(get(o, "props"), "lightSources"))
                continue;
            Json *it = definition(app.lib, o);
            double power = 0;
            if (!light_state(p, o, &power) || power <= 0 || !object_visible(p, o, text(it, "layer"), true))
                continue;
            if (!ready) {
                f = detect(p, id(level));
                ready = true;
            }
            V q = xy(o);
            int index = room_at(&f, q);
            double range = index < 0 ? 360 : clamp(length(room_dimensions(&f.room[index])) * 1.3, 120, 480);
            double base = num(level, "elevation") + room_offset(p, level, &f, q) + num(o, "elevation");
            Json *sources = light_sources(o);
            EACH (sources, k) {
                Json *src = at(sources, k);
                if (!flag(src, "on") || num(src, "lumens") <= 0)
                    continue;
                Lamp lamp = lamp_of(o, it, src, base, power * brightness, range);
                if (marks && n < max_marks && flag(src, "showPosition"))
                    marks[n++] = lamp.point;
                if (out)
                    insert_lamp(lamp.spot ? &spot : &point, lamp, eye, cap);
            }
            drop(sources);
        }
        free_faces(&f);
    }
    if (out)
        choose_lamps(out, &point, &spot, cap);
    return n;
}
void collect_lamps(Json *p, V3 eye, Lamps *out, int cap) {
    collect_emission(p, eye, out, cap, NULL, 0);
}
int light_positions(Json *p, V3 *out, int size) {
    if (!out || size <= 0 || !visible(p, "electrical", true))
        return 0;
    return collect_emission(p, (V3){0}, NULL, 0, out, size);
}
static V3 position_marks[4096];
static int marks_count;
void draw_light_positions(void) {
    if (!marks_count)
        return;
    glPushAttrib(GL_ENABLE_BIT | GL_CURRENT_BIT | GL_LINE_BIT);
    glDisable(GL_LIGHTING);
    glDisable(GL_DEPTH_TEST);
    glDisable(GL_TEXTURE_2D);
    glColor3ub(255, 140, 0);
    glLineWidth(1.5f);
    glBegin(GL_LINES);
    for (int i = 0; i < marks_count; i++) {
        V3 q = position_marks[i];
        glVertex3d(q.x - 3, q.y, q.z);
        glVertex3d(q.x + 3, q.y, q.z);
        glVertex3d(q.x, q.y - 3, q.z);
        glVertex3d(q.x, q.y + 3, q.z);
        glVertex3d(q.x, q.y, q.z - 3);
        glVertex3d(q.x, q.y, q.z + 3);
    }
    glEnd();
    glPopAttrib();
}
void light_gl(V3 eye) {
    static Lamps pool;
    static bool last;
    bool enabled = interior_lights(plan(), app.view) && app.view != FRAME_VIEW;

    static V3 last_eye;
    V3 delta = plus(last_eye, times(eye, -1));
    if (enabled && (app.rebuild || !last || (pool.count == MAX_SCENE_LIGHTS && dot3(delta, delta) > 24 * 24))) {
        marks_count =
            collect_emission(plan(), eye, &pool, MAX_SCENE_LIGHTS, position_marks, COUNT(position_marks));
        if (!visible(plan(), "electrical", true))
            marks_count = 0;
        last_eye = eye;
    } else if (!enabled && app.rebuild)
        marks_count = light_positions(plan(), position_marks, COUNT(position_marks));
    last = enabled;
    Lamps point = {0}, spot = {0}, out = {0};
    int cap = (int)clamp(light_limit(plan()), 0, 7);
    if (enabled)
        for (int i = 0; i < pool.count; i++)
            insert_lamp(pool.lamps[i].spot ? &spot : &point, pool.lamps[i], eye, cap);
    choose_lamps(&out, &point, &spot, cap);
    for (int k = 0; k < 7; k++) {
        GLenum id0 = GL_LIGHT1 + k;
        if (k >= out.count) {
            glDisable(id0);
            continue;
        }
        Lamp l = out.lamps[k];
        const GLfloat pos[] = {(GLfloat)l.point.x, (GLfloat)l.point.y, (GLfloat)l.point.z, 1};
        const GLfloat dir[] = {(GLfloat)l.dir.x, (GLfloat)l.dir.y, (GLfloat)l.dir.z};
        const GLfloat rgb[] = {(GLfloat)l.rgb.x, (GLfloat)l.rgb.y, (GLfloat)l.rgb.z, 1};
        glEnable(id0);
        glLightfv(id0, GL_POSITION, pos);
        glLightfv(id0, GL_SPOT_DIRECTION, dir);
        glLightf(id0, GL_SPOT_CUTOFF, l.spot ? (GLfloat)(acos(l.cosine) * 180 / PI) : 180.f);
        glLightf(id0, GL_SPOT_EXPONENT, (GLfloat)(l.dropoff * 6));
        glLightfv(id0, GL_DIFFUSE, rgb);
        glLightfv(id0, GL_SPECULAR, rgb);
        glLightf(id0, GL_CONSTANT_ATTENUATION, 1);
        glLightf(id0, GL_QUADRATIC_ATTENUATION, (GLfloat)(1 / fmax(l.gain, .01)));
    }
}

typedef struct {
    Json *item;
    double lumens, temp;
    bool custom;
} SourceEdit;

static const char bulb_options[] =
    "other=Other|100=100 lm (accent)|300=300 lm (25 W eq.)|450=450 lm (40 W eq.)|"
    "650=650 lm (LED downlight)|800=800 lm (60 W eq.)|1100=1100 lm (75 W eq.)|1600=1600 lm (100 W eq.)|"
    "2600=2600 lm (150 W eq.)|3500=3500 lm (LED panel)";
#define TEMPERATURE_PRESETS                                                                                    \
    "other=Other|2200=2200 K (candle)|2700=2700 K (warm white)|3000=3000 K (soft white)|"                      \
    "3500=3500 K (neutral white)|4000=4000 K (cool white)|5000=5000 K (daylight)|"                             \
    "6500=6500 K (cool daylight)"
static const char temperature_options[] = TEMPERATURE_PRESETS "|custom=Custom Color";

static void select_preset(Json *values, const char *path, const char *choices, double value) {
    char key[32], search[36];
    snprintf(key, sizeof key, "%.10g", value);
    snprintf(search, sizeof search, "|%s=", key);
    setstr(values, path, strstr(choices, search) ? key : "other");
}
static void adjust_preset(HWND h, Json *edits, const char *preset, const char *field0, const char *choices,
                          double *previous, bool custom) {
    double value = number(edits, field0, *previous);
    if (value != *previous && !custom) {
        select_preset(edits, preset, choices, value);
        refresh_inspector_field(h, preset);
    } else {
        double selected_value = atof(text(edits, preset));
        if (selected_value > 0 && value != selected_value) {
            value = selected_value;
            setnum(edits, field0, value);
            refresh_inspector_field(h, field0);
        }
    }
    *previous = value;
}
static void source_changed(HWND h, Json *edits, void *context) {
    SourceEdit *e = context;
    bool custom = get(edits, "_temperature") ? is(edits, "_temperature", "custom") : e->custom;
    bool spot = is(get(edits, "type") ? edits : e->item, "type", "spot");
    adjust_preset(h, edits, "_bulb", "lumens", bulb_options, &e->lumens, false);
    adjust_preset(h, edits, "_temperature", "kelvin", temperature_options, &e->temp, custom);
    if (custom && !e->custom && !get(edits, "color") && !get(e->item, "color")) {
        char hex[16];
        snprintf(hex, sizeof hex, "#%06X", kelvin_rgb(e->temp));
        setstr(edits, "color", hex);
        refresh_inspector_field(h, "color");
    }
    e->custom = custom;
    enable_inspector_field(h, "color", custom);
    enable_inspector_field(h, "kelvin", !custom);
    const char *angles[] = {"tilt", "direction", "cutoff", "_drop"};
    for (int i = 0; i < COUNT(angles); i++)
        enable_inspector_field(h, angles[i], spot);
}
bool light_device_defaults(HWND owner, Json *device) {
    Json *it = definition(app.lib, device), *list = light_sources(device);
    double output = source_total(list), temp = number(at(list, 0), "kelvin", 2700);
    SourceEdit edit = {device, output, temp, false};
    Json *values = node(OBJECT);
    select_preset(values, "_bulb", bulb_options, output);
    select_preset(values, "_temperature", temperature_options, temp);
    Json *props = ensure(device, "props", OBJECT);
    const Setting f[] = {
        {L"Default device", "_item", L"Library object", READ_FIELD, 0, 0, 0, text(it, "name")},
        {L"Default device", "_bulb", L"Max intensity", CHOICE, 0, 0, 0, bulb_options},
        {L"Default device", "lumens", L"Intensity (lm)", REAL_VALUE, output, 0, count(list) * 100000.},
        {L"Default device", "_temperature", L"Temperature", CHOICE, 0, 0, 0, TEMPERATURE_PRESETS},
        {L"Default device", "kelvin", L"Color temperature (K)", REAL_VALUE, temp, 1000, 12000},
        {L"Default device", "brightness", L"Brightness (%)", REAL_VALUE, number(props, "brightness", 100), 0,
         1000}};
    Inspector ui = {L"Electrical Device Defaults", values, f, COUNT(f), owner, .context = &edit,
                    .on_edit = source_changed};
    bool ok = inspect_settings(&ui);
    if (ok) {
        set_light_power(device, number(values, "lumens", -1), number(values, "kelvin", -1));
        if (get(values, "brightness"))
            setnum(props, "brightness", round(num(values, "brightness")));
    }
    drop(list);
    drop(values);
    return ok;
}

static bool edit_source(HWND owner, Json *src) {
    Json *k = get(src, "kelvin");
    SourceEdit edit = {src, number(src, "lumens", 800), number(src, "kelvin", 2700), k && k->kind == NIL};
    select_preset(src, "_bulb", bulb_options, edit.lumens);
    if (edit.custom)
        setstr(src, "_temperature", "custom");
    else
        select_preset(src, "_temperature", temperature_options, edit.temp);
    setnum(src, "_drop", number(src, "dropoff", .65) * 100);
    const Setting f[] = {
        {L"Source", "name", L"Name", LABEL},
        {L"Source", "on", L"On (this light)", CHECK_BOX, 1},
        {L"Source", "type", L"Source type", CHOICE, 0, 0, 0, "point=Point Light|spot=Spot Light"},
        {L"Source", "_bulb", L"Max intensity", CHOICE, 0, 0, 0, bulb_options},
        {L"Source", "lumens", L"Intensity (lm)", REAL_VALUE, 800, 0, 100000},
        {L"Source", "_temperature", L"Temperature", CHOICE, 0, 0, 0, temperature_options},
        {L"Source", "kelvin", L"Color temperature (K)", REAL_VALUE, 2700, 1000, 12000},
        {L"Source", "color", L"Custom color", HEX_COLOR, 0, 0, 0, "#FFF1DC"},
        {L"Source", "shadows", L"Cast shadows in renders", CHECK_BOX},
        {L"Position and aim", "fromBase", L"From base", DISTANCE, 2, -240, 240},
        {L"Position and aim", "x", L"X position", DISTANCE, 0, -240, 240},
        {L"Position and aim", "y", L"Y position", DISTANCE, 0, -240, 240},
        {L"Position and aim", "tilt", L"Tilt (degrees)", REAL_VALUE, -90, -90, 90},
        {L"Position and aim", "direction", L"Direction (degrees)", REAL_VALUE, 0, -360, 360},
        {L"Position and aim", "cutoff", L"Cut off (degrees)", REAL_VALUE, 90, 1, 180},
        {L"Position and aim", "_drop", L"Drop off rate (%)", REAL_VALUE, 65, 0, 100},
        {L"Position and aim", "showPosition", L"Show position in camera view", CHECK_BOX}};
    Inspector ui = {L"Light Source", src, f, COUNT(f), owner, .context = &edit, .on_edit = source_changed};
    if (!inspect_settings(&ui))
        return false;
    if (edit.custom) {
        put(src, "kelvin", node(NIL));
        if (!*text(src, "color"))
            setstr(src, "color", "#FFF1DC");
    } else {
        setnum(src, "kelvin", edit.temp);
        unset(src, "color");
    }
    setnum(src, "direction", fmod(num(src, "direction") + 360, 360));
    setnum(src, "dropoff", num(src, "_drop") * .01);
    unset(src, "_bulb");
    unset(src, "_temperature");
    unset(src, "_drop");
    return true;
}

typedef struct {
    HWND h, grid;
    Json *list, *catalog;
    DialogLayout layout;
    bool loading, reset, modified;
} Sources;

static void source_columns(HWND grid) {
    const wchar_t *names[] = {L"Name", L"Type", L"Intensity", L"Color", L"On", L"Shadows", L"Position"};
    const int weights[] = {26, 11, 15, 15, 8, 13, 12};
    fit_report_columns(grid, names, weights, COUNT(weights));
}
static int source_selection(Sources *d) {
    return ListView_GetNextItem(d->grid, -1, LVNI_SELECTED);
}
static void source_buttons(Sources *d) {
    bool selected0 = source_selection(d) >= 0, space = count(d->list) < 64;
    EnableWindow(GetDlgItem(d->h, 12), space);
    EnableWindow(GetDlgItem(d->h, 13), selected0);
    EnableWindow(GetDlgItem(d->h, 14), space && selected0);
    EnableWindow(GetDlgItem(d->h, 15), count(d->list) > 1 && selected0);
    EnableWindow(GetDlgItem(d->h, 16), count(d->catalog) > 0 && !d->reset);
}
static void source_fill(Sources *d, int focus) {
    HWND grid = d->grid;
    d->loading = true;
    SendMessageW(grid, WM_SETREDRAW, FALSE, 0);
    ListView_DeleteAllItems(grid);
    double lit = 0;
    EACH (d->list, i) {
        Json *s = at(d->list, i);
        wchar_t name[256], lm[48], color[32];
        wide(name, COUNT(name), text(s, "name"));
        swprintf(lm, COUNT(lm), L"%.0f lm", num(s, "lumens"));
        if (num(s, "kelvin") > 0)
            swprintf(color, COUNT(color), L"%.0f K", num(s, "kelvin"));
        else
            wide(color, COUNT(color), text(s, "color"));
        bool on = option(s, "on", true);
        if (on)
            lit += num(s, "lumens");
        const wchar_t *cells[] = {name,
                                  is(s, "type", "spot") ? L"Spot" : L"Point",
                                  lm,
                                  color,
                                  on ? L"Yes" : L"No",
                                  flag(s, "shadows") ? L"Yes" : L"No",
                                  flag(s, "showPosition") ? L"Show" : L"Hide"};
        report_row(grid, cells, COUNT(cells));
    }
    wchar_t info[160];
    swprintf(info, COUNT(info), L"%d of 64 sources. %.0f lm enabled out of %.0f lm.", count(d->list), lit,
             source_total(d->list));
    SetDlgItemTextW(d->h, 17, info);
    if (focus >= count(d->list))
        focus = count(d->list) - 1;
    if (focus >= 0) {
        ListView_SetItemState(grid, focus, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
        ListView_SetSelectionMark(grid, focus);
        ListView_EnsureVisible(grid, focus, FALSE);
    }
    SendMessageW(grid, WM_SETREDRAW, TRUE, 0);
    InvalidateRect(grid, NULL, TRUE);
    d->loading = false;
    source_buttons(d);
}

static void source_action(Sources *d, int cmd, int pos) {
    int n = count(d->list);
    if (cmd == 16) {
        if (!count(d->catalog))
            return;
        drop(d->list);
        d->list = copy(d->catalog);
        pos = 0;
    } else if (cmd == 12) {
        if (n >= 64)
            return;
        Json *s = push(d->list, node(OBJECT));
        char name[64];
        snprintf(name, sizeof name, "Light %d", n + 1);
        setstr(s, "name", name);
        setstr(s, "type", "point");
        setnum(s, "lumens", 800);
        setnum(s, "kelvin", 2700);
        setnum(s, "fromBase", 2);
        setnum(s, "tilt", -90);
        setnum(s, "direction", 0);
        setnum(s, "cutoff", 90);
        setnum(s, "dropoff", .65);
        setnum(s, "x", 0);
        setnum(s, "y", 0);
        setbool(s, "on", true);
        setbool(s, "shadows", false);
        setbool(s, "showPosition", false);
        pos = n;
    } else {
        Json *s = at(d->list, pos);
        if (!s)
            return;
        if (cmd == 13) {
            Json *draft = copy(s);
            if (!edit_source(d->h, draft)) {
                drop(draft);
                return;
            }
            d->list->child[pos] = draft;
            drop(s);
        } else if (cmd == 14) {
            if (n >= 64)
                return;
            char name[4200];
            snprintf(name, sizeof name, "%s copy", text(s, "name"));
            setstr(push(d->list, copy(s)), "name", name);
            pos = n;
        } else if (cmd == 15) {
            if (n <= 1)
                return;
            remove_at(d->list, pos);
        } else if (cmd >= 18 && cmd <= 20) {
            const char *key = cmd == 18 ? "on" : cmd == 19 ? "shadows" : "showPosition";
            setbool(s, key, !option(s, key, cmd == 18));
        } else
            return;
    }
    d->reset = cmd == 16;
    d->modified = true;
    source_fill(d, pos);
}
static INT_PTR CALLBACK source_dialog(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    Sources *d = (Sources *)GetWindowLongPtrW(h, DWLP_USER);
    if (msg == WM_INITDIALOG) {
        static const DialogAnchor anchors[] = {{10, GROW_X | GROW_Y},
                                               {12, MOVE_X},
                                               {13, MOVE_X},
                                               {14, MOVE_X},
                                               {15, MOVE_X},
                                               {16, MOVE_X},
                                               {17, GROW_X | MOVE_Y},
                                               {IDOK, MOVE_X | MOVE_Y},
                                               {IDCANCEL, MOVE_X | MOVE_Y}};
        d = (Sources *)lp;
        SetWindowLongPtrW(h, DWLP_USER, lp);
        d->h = h;
        d->grid = GetDlgItem(h, 10);
        init_dialog_layout(h, &d->layout, anchors, COUNT(anchors));
        ListView_SetExtendedListViewStyle(d->grid, LVS_EX_GRIDLINES | LVS_EX_FULLROWSELECT |
                                                       LVS_EX_DOUBLEBUFFER | LVS_EX_LABELTIP);
        source_columns(d->grid);
        source_fill(d, 0);
        SetFocus(d->grid);
        return FALSE;
    }
    if (!d)
        return FALSE;
    if (size_dialog(h, &d->layout, msg, wp, lp)) {
        if (msg == WM_SIZE)
            source_columns(d->grid);
        return TRUE;
    }
    if (msg == WM_NOTIFY && wp == 10 && !d->loading) {
        NMHDR *event = (NMHDR *)lp;
        if (event->code == LVN_ITEMCHANGED)
            source_buttons(d);
        if (event->code == NM_CLICK || event->code == NM_DBLCLK) {
            NMITEMACTIVATE *a = (NMITEMACTIVATE *)lp;
            if (a->iItem >= 0) {
                if (a->iSubItem >= 4 && a->iSubItem <= 6) {
                    if (event->code == NM_CLICK)
                        source_action(d, 14 + a->iSubItem, a->iItem);
                } else if (event->code == NM_DBLCLK)
                    source_action(d, 13, a->iItem);
            }
        }
        if (event->code == LVN_KEYDOWN) {
            WORD key = ((NMLVKEYDOWN *)lp)->wVKey;
            int cmd = key == VK_F2       ? 13
                      : key == VK_INSERT ? 12
                      : key == VK_DELETE ? 15
                      : key == VK_SPACE  ? 18
                                         : 0;
            if (cmd)
                source_action(d, cmd, source_selection(d));
        }
        return FALSE;
    }
    if (msg != WM_COMMAND)
        return FALSE;
    int cmd = LOWORD(wp);
    if (cmd == IDOK || cmd == IDCANCEL)
        EndDialog(h, cmd == IDOK);
    else if (cmd >= 12 && cmd <= 16)
        source_action(d, cmd, source_selection(d));
    else
        return FALSE;
    return TRUE;
}
static Json *edit_sources(HWND h, Json *o) {
    Sources d = {0};
    d.list = light_sources(o);
    Json *base = copy(o);
    unset(base, "props");
    d.catalog = light_sources(base);
    drop(base);
    bool save =
        native_dialog(app.instance, MAKEINTRESOURCEW(229), h, source_dialog, (LPARAM)&d) == 1 && d.modified;
    drop(d.catalog);
    if (save && !d.reset)
        return d.list;
    drop(d.list);
    return save ? node(ARRAY) : NULL;
}

// The child table edits only the inspector's pending values. An empty list
// means that the user chose the original catalog lights.
void apply_source_data(Json *o, Json *values) {
    Json *sources = get(values, "_fixtureSources");
    if (sources && sources->kind == ARRAY) {
        Json *props = ensure(o, "props", OBJECT);
        if (count(sources))
            put(props, "lightSources", copy(sources));
        else
            unset(props, "lightSources");
        unset(props, "lumens");
        unset(props, "kelvin");
    }
    if (get(values, "_fixtureLumens") || get(values, "_fixtureTemp"))
        set_light_power(o, number(values, "_fixtureLumens", -1), number(values, "_fixtureTemp", -1));
}

void apply_light_fields(Json *o, Json *values) {
    if (get(values, "_fixtureOn") || get(values, "_fixturePercent"))
        set_light_state(plan(), o, get(values, "_fixtureOn") ? flag(values, "_fixtureOn") : -1,
                        number(values, "_fixturePercent", -1));
    apply_source_data(o, values);
    const char *keys[] = {"_fixtureOn", "_fixturePercent", "_fixtureLumens", "_fixtureTemp", "_fixtureSources"};
    for (int i = 0; i < COUNT(keys); i++)
        unset(values, keys[i]);
}
static void light_panel_change(HWND h, Json *edits, void *context) {
    LightPanel *panel = context;
    Setting *f = panel->fields;
    Json *preview = copy(panel->item);
    const char *paths[] = {"width", "depth", "height", "rotation", "mirrored", "catalogId"};
    for (int i = 0; i < COUNT(paths); i++)
        if (get(edits, paths[i]))
            put(preview, paths[i], copy(get(edits, paths[i])));
    apply_source_data(preview, edits);
    if (flag(edits, "_editLights")) {
        Json *new_list = edit_sources(h, preview);
        if (new_list) {
            put(edits, "_fixtureSources", new_list);
            unset(edits, "_fixtureLumens");
            unset(edits, "_fixtureTemp");
            apply_source_data(preview, edits);
            Json *list = light_sources(preview);
            f[2].initial = source_total(list);
            f[2].max = count(list) * 100000.;
            f[3].initial = number(at(list, 0), "kelvin", 2700);
            drop(list);
            refresh_inspector_field(h, "_fixtureLumens");
            refresh_inspector_field(h, "_fixtureTemp");
        }
    }
    Json *list = light_sources(preview);
    double enabled = 0;
    int lit = 0;
    EACH (list, i)
        if (option(at(list, i), "on", true)) {
            enabled += num(at(list, i), "lumens");
            lit++;
        }
    double power =
        option(edits, "_fixtureOn", f[0].initial != 0) ? number(edits, "_fixturePercent", f[1].initial) : 0;
    snprintf(panel->output, sizeof panel->output, "%.0f lm (%d of %d sources enabled)", enabled * power * .01,
             lit, count(list));
    refresh_inspector_field(h, "_fixtureOutput");
    drop(list);
    drop(preview);
}
void append_light_fields(Inspector *ui, Setting *fields, LightPanel *panel, Json *o) {
    double power = 1;
    bool on = light_state(plan(), o, &power);
    Json *set = active_set(plan()), *list = light_sources(o);
    double lumens = source_total(list);
    double temp = number(at(list, 0), "kelvin", 2700);
    int capacity = count(list) * 100000;
    drop(list);
    *panel = (LightPanel){o, fields + ui->count};
    const Setting f[] = {
        {L"Light Data", "_fixtureOn", L"Fixture on", CHECK_BOX, on},
        {L"Light Data", "_fixturePercent", L"Brightness (%)", REAL_VALUE, round(power * 100), 0, 1000},
        {L"Light Data", "_fixtureLumens", L"Fixture lumens", REAL_VALUE, lumens, 0, capacity},
        {L"Light Data", "_fixtureTemp", L"Set all temperatures (K)", REAL_VALUE, temp, 1000, 12000},
        {L"Light Data", "_editLights", L"Light sources", ACTION_FIELD, 0, 0, 0, "Edit Light Sources..."},
        {L"Light Data", "_fixtureOutput", L"Total output", READ_FIELD, 0, 0, 0, panel->output},
        {L"Light Data", "_fixtureSet", L"Active light set", READ_FIELD, 0, 0, 0,
         set ? text(set, "name") : "Default"},
        {L"Light Data", "_fixtureMode", L"Interior lights in 3D", READ_FIELD, 0, 0, 0,
         app.lights_mode > 0   ? "On"
         : app.lights_mode < 0 ? "Off"
                               : "Automatic"}};
    memcpy(panel->fields, f, sizeof f);
    ui->count += COUNT(f);
    ui->context = panel;
    ui->on_edit = light_panel_change;
}

static bool inspect_light(HWND owner, Json *o) {
    if (!o || !has_lights(o))
        return false;
    Json *draft = node(OBJECT);
    Setting fields[8];
    Inspector ui = {L"Light Data", draft, fields, 0, owner};
    LightPanel panel;
    append_light_fields(&ui, fields, &panel, o);
    bool ok = inspect_settings(&ui);
    if (ok)
        apply_light_fields(o, draft);
    drop(draft);
    return ok;
}
static void set_name(Json *p, const char *base, char *out, int cap) {
    Json *sets = get(p, "lightSets");
    for (int suffix = 1; suffix <= count(sets) + 1; suffix++) {
        if (suffix == 1)
            snprintf(out, cap, "%s", base);
        else
            format_utf8(out, cap, "%.*s %d", cap - 16, base, suffix);
        bool found = false;
        EACH (sets, i)
            if (is(at(sets, i), "name", out)) {
                found = true;
                break;
            }
        if (!found)
            return;
    }
}
static void use_set(Json *p, Json *set) {
    Json *cfg = ensure(settings(p), "electrical", OBJECT);
    if (set)
        setstr(cfg, "lightSet", id(set));
    else
        unset(cfg, "lightSet");
}
static Json *blank_set(Json *p, const char *name) {
    if (count(get(p, "lightSets")) >= 128)
        return NULL;
    Json *set = create(p, "lightSets", NULL);
    setstr(set, "name", name);
    put(set, "on", node(OBJECT));
    put(set, "brightness", node(OBJECT));
    use_set(p, set);
    return set;
}
static void selection_set_fields(HWND h, Json *edits, void *context) {
    (void)context;
    bool existing = get(edits, "set") && !is(edits, "set", "new");
    enable_inspector_field(h, "name", !existing);
    enable_inspector_field(h, "off", existing);
}
static void set_from_selection(void) {
    Json *p = plan(), *sets = get(p, "lightSets"), *draft = node(OBJECT), *choices = node(ARRAY);
    Json *r = list_row(choices, "New light set", NULL);
    setstr(r, "id", "new");
    EACH (sets, i) {
        Json *set = at(sets, i);
        r = list_row(choices, text(set, "name"), NULL);
        setstr(r, "id", id(set));
    }
    char name[256], base[48];
    snprintf(base, sizeof base, "Light Set %d", count(sets) + 1);
    set_name(p, base, name, COUNT(name));
    setstr(draft, "name", name);
    setstr(draft, "set", "new");
    const Setting f[] = {{L"Selection", "set", L"Light set", CHOICE, 0, 0, 0, NULL, choices},
                         {L"Selection", "name", L"New set name", LABEL},
                         {L"Selection", "off", L"Turn off in existing set", CHECK_BOX}};
    Inspector ui = {.title = L"Light Set from Selection",
                    .target = draft,
                    .fields = f,
                    .count = COUNT(f),
                    .on_edit = selection_set_fields};
    if (inspect_settings(&ui)) {
        Json *set = find_id(sets, text(draft, "set"));
        bool off = set && flag(draft, "off");
        if (!set)
            set = blank_set(p, *trim_field(draft, "name") ? text(draft, "name") : name);
        if (set) {
            Json *on = ensure(set, "on", OBJECT);
            for (int i = 0; i < selection_count(); i++) {
                Json *o = selected_at(i);
                if (has_lights(o) && !item_locked(o))
                    setbool(on, id(o), !off);
            }
            use_set(p, set);
            changed(true);
        } else
            notice(L"Remove an unused light set to make room for a new one.");
    }
    drop(choices);
    drop(draft);
}
typedef struct {
    int percent, fixtures;
    bool on;
} Brightness;
static INT_PTR CALLBACK brightness_proc(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    Brightness *b = (Brightness *)GetWindowLongPtrW(h, DWLP_USER);
    if (msg == WM_INITDIALOG) {
        b = (Brightness *)lp;
        SetWindowLongPtrW(h, DWLP_USER, lp);
        wchar_t label[128];
        swprintf(label, COUNT(label), L"&On (%d fixture%ls)", b->fixtures, b->fixtures == 1 ? L"" : L"s");
        SetDlgItemTextW(h, 12, label);
        CheckDlgButton(h, 12, b->on ? BST_CHECKED : BST_UNCHECKED);
        // Slider ticks are 5%. The number field also accepts high-output settings up to 1000%.
        SendDlgItemMessageW(h, 10, TBM_SETRANGE, TRUE, MAKELONG(0, 40));
        SendDlgItemMessageW(h, 10, TBM_SETTICFREQ, 5, 0);
        SendDlgItemMessageW(h, 10, TBM_SETPAGESIZE, 0, 5);
        SendDlgItemMessageW(h, 11, EM_SETLIMITTEXT, 4, 0);
        SetDlgItemInt(h, 11, b->percent, FALSE);
        return TRUE;
    }
    if (!b)
        return FALSE;
    if (msg == WM_HSCROLL && (HWND)lp == GetDlgItem(h, 10)) {
        SetDlgItemInt(h, 11, (UINT)SendDlgItemMessageW(h, 10, TBM_GETPOS, 0, 0) * 5, FALSE);
        return TRUE;
    }
    if (msg != WM_COMMAND)
        return FALSE;
    if (LOWORD(wp) == 11 && HIWORD(wp) == EN_CHANGE) {
        wchar_t value[16];
        int n = GetDlgItemTextW(h, 11, value, COUNT(value));
        BOOL ok;
        UINT pct = GetDlgItemInt(h, 11, &ok, FALSE);
        bool valid = ok && n > 0 && (size_t)n == wcsspn(value, L"0123456789") && pct <= 1000;
        if (valid) {
            b->percent = (int)pct;
            SendDlgItemMessageW(h, 10, TBM_SETPOS, TRUE, pct >= 200 ? 40 : (pct + 2) / 5);
        }
        EnableWindow(GetDlgItem(h, IDOK), valid);
        return TRUE;
    }
    if (LOWORD(wp) == IDOK) {
        if (IsWindowEnabled(GetDlgItem(h, IDOK))) {
            b->on = IsDlgButtonChecked(h, 12) == BST_CHECKED;
            EndDialog(h, IDOK);
        }
        return TRUE;
    }
    if (LOWORD(wp) != IDCANCEL)
        return FALSE;
    EndDialog(h, IDCANCEL);
    return TRUE;
}
static bool brightness_dialog(HWND h, double *value, bool *on, int fixtures) {
    Brightness b = {(int)round(*value * 100), fixtures, *on};
    if (native_dialog(app.instance, MAKEINTRESOURCEW(237), h ? h : app.main, brightness_proc, (LPARAM)&b) !=
        IDOK)
        return false;
    *value = b.percent * .01;
    *on = b.on;
    return true;
}
static bool lighting_options(HWND owner) {
    Json *draft = light_prefs() ? copy(light_prefs()) : node(OBJECT);
    setstr(draft, "mode", !app.lights_mode ? "auto" : app.lights_mode > 0 ? "on" : "off");
    const Setting f[] = {
        {L"3D lighting", "mode", L"Interior lights", CHOICE, 0, 0, 0, "auto=Automatic|on=On|off=Off"},
        {L"3D lighting", "autoOn", L"Turn on in walk view and at night", CHECK_BOX, 1},
        {L"3D lighting", "brightness", L"Brightness multiplier", REAL_VALUE, 1, 0, 10},
        {L"3D lighting", "maxLights", L"Automatic light limit", INTEGER, 12, 0, MAX_SCENE_LIGHTS}};
    Inspector ui = {L"Interior Lighting", draft, f, COUNT(f), owner};
    bool ok = inspect_settings(&ui);
    if (ok) {
        app.lights_mode = is(draft, "mode", "auto") ? 0 : is(draft, "mode", "on") ? 1 : -1;
        unset(draft, "mode");
        put(app.prefs, "lighting", copy(draft));
    }
    drop(draft);
    return ok;
}

typedef struct {
    Json *o, *before;
    const char *name, *room;
    int level, show;
} LightRow;
typedef struct {
    Json *sets, *active, *preferences;
    int mode, n;
    bool updating, dirty, prefs_changed;
    LightRow *rows;
    HWND edit;
    int row, col, initial, maximum;
    DialogLayout layout;
} LightEdit;
static int light_order(const void *a, const void *b) {
    const LightRow *x = a, *y = b;
    if (x->level != y->level)
        return x->level - y->level;
    int r = _stricmp(x->room, y->room);
    if (!r)
        r = _stricmp(x->name, y->name);
    return r ? r : strcmp(id(x->o), id(y->o));
}
// Back up just the editable fields. Rendering can use the live values without a second plan.
static void start_lights(LightEdit *e) {
    Json *p = plan(), *items = get(p, "objects"), *levels = get(p, "levels");
    e->sets = copy(get(p, "lightSets"));
    e->preferences = copy(light_prefs());
    e->active = copy(get(get(settings(p), "electrical"), "lightSet"));
    e->mode = app.lights_mode;
    EACH (items, i)
        if (has_lights(at(items, i)))
            e->n++;
    e->rows = resize(NULL, (size_t)e->n * sizeof(*e->rows));
    int k = 0;
    EACH (items, i) {
        Json *o = at(items, i);
        if (!has_lights(o))
            continue;
        const char *name = text(o, "label");
        if (!*name)
            name = text(definition(app.lib, o), "name");
        e->rows[k++] = (LightRow){o, copy(get(o, "props")), *name ? name : "Light", "Outside", -1, 0};
    }
    EACH (levels, i) {
        Json *l = at(levels, i);
        bool ready = false;
        Faces f = {0};
        for (int j = 0; j < e->n; j++) {
            LightRow *r = e->rows + j;
            if (r->level >= 0 || !is(r->o, "levelId", id(l)))
                continue;
            if (!ready) {
                f = detect(p, id(l));
                ready = true;
            }
            int room = room_at(&f, xy(r->o));
            if (room >= 0)
                r->room = room_name(app.lib, p, f.room[room].tag);
            r->level = i;
        }
        free_faces(&f);
    }
    if (e->n > 1)
        qsort(e->rows, (size_t)e->n, sizeof(*e->rows), light_order);
}
static void restore_light_field(Json *o, const char *key, Json *before, bool undo) {
    if (!undo)
        drop(before);
    else if (before)
        put(o, key, before);
    else
        unset(o, key);
}
static void finish_lights(LightEdit *e, bool ok) {
    Json *p = plan();
    for (int i = 0; i < e->n; i++)
        restore_light_field(e->rows[i].o, "props", e->rows[i].before, !ok && e->dirty);
    free(e->rows);
    restore_light_field(p, "lightSets", e->sets, !ok && e->dirty);
    restore_light_field(get(settings(p), "electrical"), "lightSet", e->active, !ok && e->dirty);
    restore_light_field(app.prefs, "lighting", e->preferences, !ok && e->prefs_changed);
    if (!ok)
        app.lights_mode = e->mode;
    if (ok && e->prefs_changed)
        preferences_save();
    if (ok && e->dirty)
        changed(true);
    if (e->prefs_changed || e->dirty) {
        app.rebuild = true;
        redraw();
        update_ui();
    }
}

static void changed_lights(LightEdit *e, bool prefs) {
    if (prefs)
        e->prefs_changed = true;
    else
        e->dirty = true;
    app.rebuild = true;
    redraw();
}
static void light_on(HWND h, Json *o, bool on) {
    Json *p = plan();
    if (IsDlgButtonChecked(h, 17) != BST_CHECKED) {
        set_light_state(p, o, on, -1);
        return;
    }
    setbool(ensure(o, "props", OBJECT), "on", on);
    Json *sets = get(p, "lightSets");
    EACH (sets, i)
        setbool(ensure(at(sets, i), "on", OBJECT), id(o), on);
}
static void light_buttons(HWND h, LightEdit *e) {
    HWND list = GetDlgItem(h, 20);
    UINT n = ListView_GetSelectedCount(list);
    EnableWindow(GetDlgItem(h, 23), n == 1);
    EnableWindow(GetDlgItem(h, 24), n > 0);
    EnableWindow(GetDlgItem(h, 25), n > 0);
    bool shown = n > 0;
    for (int i = -1; (i = ListView_GetNextItem(list, i, LVNI_SELECTED)) >= 0;)
        if (i < e->n && e->rows[i].show != 1) {
            shown = false;
            break;
        }
    SetDlgItemTextW(h, 25, shown ? L"Hide position" : L"Show position");
}
static const wchar_t light_hint[] =
    L"Click intensity, color, brightness or position to edit. Double-click a name to adjust its light.";
static void fill_lights(HWND h, LightEdit *e, bool initial) {
    e->updating = true;
    Json *p = plan(), *sets = get(p, "lightSets"), *set = active_set(p), *levels = get(p, "levels");
    HWND list = GetDlgItem(h, 20), combo = GetDlgItem(h, 10);
    wchar_t value[512];
    ComboBox_ResetContent(combo);
    ComboBox_AddString(combo, L"Automatic (default set)");
    int active = 0;
    EACH (sets, i) {
        Json *s = at(sets, i);
        wide(value, COUNT(value), text(s, "name"));
        ComboBox_AddString(combo, value);
        if (s == set)
            active = i + 1;
    }
    ComboBox_SetCurSel(combo, active);
    for (int i = 11; i <= 14; i++)
        EnableWindow(GetDlgItem(h, i), i < 13 ? count(sets) < 128 : set != NULL);
    EnableWindow(GetDlgItem(h, 16), set == NULL);
    SetDlgItemInt(h, 16, (UINT)clamp(number(light_prefs(), "maxLights", 12), 0, MAX_SCENE_LIGHTS), FALSE);
    EnableWindow(GetDlgItem(h, 18), e->n > 0);
    EnableWindow(GetDlgItem(h, 21), e->n > 0);
    EnableWindow(GetDlgItem(h, 22), e->n > 0);
    SetDlgItemTextW(h, 26, e->n ? light_hint : L"Place lights with the Electrical tools to adjust them here.");
    bool shown = IsWindowVisible(list) != FALSE;
    if (shown)
        SendMessageW(list, WM_SETREDRAW, FALSE, 0);
    int sources = 0, lit = 0;
    for (int i = 0; i < e->n; i++) {
        LightRow *r = e->rows + i;
        Json *o = r->o, *src = light_sources(o), *s = at(src, 0);
        double percent = 0;
        bool on = light_state(p, o, &percent);
        lit += on;
        sources += count(src);
        if (initial) {
            wide(value, COUNT(value), r->name);
            LVITEMW entry = {.mask = LVIF_TEXT, .iItem = i, .pszText = value};
            ListView_InsertItem(list, &entry);
            wide(value, COUNT(value), r->room);
            ListView_SetItemText(list, i, 2, value);
            wide(value, COUNT(value), text(at(levels, r->level), "name"));
            ListView_SetItemText(list, i, 3, value);
            if (selected(o))
                ListView_SetItemState(list, i, LVIS_SELECTED, LVIS_SELECTED);
        }
        ListView_SetCheckState(list, i, on);
        swprintf(value, COUNT(value), L"%d", count(src));
        ListView_SetItemText(list, i, 1, value);
        int pos = 0, spot = 0;
        bool mixed = false;
        EACH (src, j) {
            Json *q = at(src, j);
            pos += flag(q, "showPosition");
            spot += is(q, "type", "spot");
            mixed |= num(q, "kelvin") != num(s, "kelvin") || !SAME(text(q, "color"), text(s, "color"));
        }
        r->show = !pos ? 0 : pos == count(src) ? 1 : 2;
        ListView_SetItemText(list, i, 4, (!spot ? L"Point" : spot == count(src) ? L"Spot" : L"Point, spot"));
        swprintf(value, COUNT(value), L"%.0f lm", source_total(src));
        ListView_SetItemText(list, i, 5, value);
        if (mixed)
            wcscpy(value, L"Mixed");
        else if (num(s, "kelvin") >= 1000)
            swprintf(value, COUNT(value), L"%.0f K", num(s, "kelvin"));
        else
            wide(value, COUNT(value), text(s, "color"));
        ListView_SetItemText(list, i, 6, value);
        swprintf(value, COUNT(value), L"%.0f%%", percent * 100);
        ListView_SetItemText(list, i, 7, value);
        ListView_SetItemText(list, i, 8, (!pos ? L"Off" : pos == count(src) ? L"On" : L"Mixed"));
        drop(src);
    }
    if (shown)
        SendMessageW(list, WM_SETREDRAW, TRUE, 0);
    InvalidateRect(list, NULL, TRUE);
    swprintf(value, COUNT(value), L"%d fixtures, %d sources, %d on", e->n, sources, lit);
    SetDlgItemTextW(h, 19, value);
    light_buttons(h, e);
    e->updating = false;
}
static bool light_set_edit(HWND h, int cmd) {
    Json *p = plan(), *sets = get(p, "lightSets"), *set = active_set(p);
    if (cmd == 10) {
        int i = ComboBox_GetCurSel(GetDlgItem(h, 10));
        if (i < 0 || i > count(sets) || set == at(sets, i - 1))
            return false;
        use_set(p, at(sets, i - 1));
        return true;
    }
    if (cmd == 11 || cmd == 12) {
        char base[512] = "Light Set", name[544];
        if (cmd == 12)
            snprintf(base, sizeof(base), "%s copy", set ? text(set, "name") : "Default Set");
        set_name(p, base, name, COUNT(name));
        return (cmd == 11 ? blank_set(p, name) : create_light_set(p, name, set, false)) != NULL;
    }
    if (cmd == 13 && set) {
        Json *draft = node(OBJECT);
        setstr(draft, "name", text(set, "name"));
        Setting f = {L"Light set", "name", L"Set name", LABEL};
        Inspector ui = {L"Rename Light Set", draft, &f, 1, h};
        bool ok = inspect_settings(&ui) && *trim_field(draft, "name") && !is(set, "name", text(draft, "name"));
        if (ok)
            setstr(set, "name", text(draft, "name"));
        drop(draft);
        return ok;
    }
    if (cmd == 14 && set) {
        EACH (sets, i)
            if (at(sets, i) == set) {
                use_set(p, NULL);
                remove_at(sets, i);
                return true;
            }
    }
    return false;
}
static void show_sources(Json *o, bool show) {
    Json *props = ensure(o, "props", OBJECT), *sources = light_sources(o);
    EACH (sources, j)
        setbool(at(sources, j), "showPosition", show);
    put(props, "lightSources", sources);
    unset(props, "lumens");
    unset(props, "kelvin");
}

static bool edit_output(HWND h, LightEdit *e, int row, int col);
static void finish_output(HWND h, LightEdit *e, int key) {
    HWND edit = e->edit;
    if (!edit)
        return;
    e->edit = NULL;
    int row = e->row, col = e->col;
    bool apply = key != VK_ESCAPE, valid = true, modified = false;
    Json *o = e->rows[row].o;
    if (apply && col == 6) {
        int i = ComboBox_GetCurSel(edit);
        if (i >= 0 && i != e->initial) {
            LRESULT temp = ComboBox_GetItemData(edit, i);
            if (temp >= 1000 && temp <= 12000) {
                set_light_power(o, -1, (double)temp);
                modified = true;
            }
        }
    } else if (apply) {
        wchar_t buf[40], *end;
        GetWindowTextW(edit, buf, COUNT(buf));
        double value = wcstod(buf, &end);
        valid = end != buf && !end[wcsspn(end, L" \t")] && isfinite(value) && value >= 0 && value <= e->maximum;
        if (valid && round(value) != e->initial) {
            if (col == 5)
                set_light_power(o, round(value), -1);
            else
                set_light_state(plan(), o, -1, value);
            modified = true;
        }
    }
    DestroyWindow(edit);
    if (modified) {
        changed_lights(e, false);
        fill_lights(h, e, false);
    }
    SetDlgItemTextW(h, 26, !valid ? L"Invalid number. The original value was kept." : light_hint);
    if (!key)
        return;
    HWND list = GetDlgItem(h, 20);
    SetFocus(list);
    if (!apply || !valid)
        return;
    int direction = keydown(VK_SHIFT) ? -1 : 1;
    if (key == VK_TAB) {
        col += direction;
        if (col < 5) {
            col = 7;
            row--;
        }
        if (col > 7) {
            col = 5;
            row++;
        }
    } else if (key == VK_RETURN)
        row += direction;
    if (row >= 0 && row < e->n)
        edit_output(h, e, row, col);
}
static LRESULT CALLBACK light_keys(HWND edit, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR sid, DWORD_PTR data) {
    LightEdit *e = (LightEdit *)data;
    if (msg == WM_NCDESTROY)
        RemoveWindowSubclass(edit, light_keys, sid);
    if (e->edit == edit && (wp == VK_ESCAPE || wp == VK_RETURN || wp == VK_TAB)) {
        if (msg == WM_GETDLGCODE)
            return DLGC_WANTALLKEYS;
        if (msg == WM_KEYDOWN) {
            if (e->col == 6 && wp != VK_TAB && ComboBox_GetDroppedState(edit))
                return DefSubclassProc(edit, msg, wp, lp);
            finish_output(GetParent(edit), e, (int)wp);
            return 0;
        }
    }
    return DefSubclassProc(edit, msg, wp, lp);
}
static bool edit_output(HWND h, LightEdit *e, int row, int col) {
    finish_output(h, e, 0);
    if (row < 0 || row >= e->n || col < 5 || col > 8)
        return false;
    LightRow *r = e->rows + row;
    if (col == 8) {
        show_sources(r->o, r->show != 1);
        changed_lights(e, false);
        fill_lights(h, e, false);
        return true;
    }
    HWND list = GetDlgItem(h, 20);
    if (!ListView_GetItemState(list, row, LVIS_SELECTED)) {
        ListView_SetItemState(list, -1, 0, LVIS_SELECTED);
        ListView_SetItemState(list, row, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
    }
    HWND edit = report_editor(list, row, col, col == 6);
    if (!edit)
        return false;
    wchar_t value[256] = {0};
    ListView_GetItemText(list, row, col, value, COUNT(value));
    value[COUNT(value) - 1] = 0;
    if (col == 6) {
        Setting temps = {.options = TEMPERATURE_PRESETS};
        wchar_t title[256];
        char raw[32];
        int active = -1;
        for (int i = 1; field_choice(&temps, i, raw, COUNT(raw), title); i++) {
            int kelvin = atoi(raw);
            swprintf(title, COUNT(title), L"%d K", kelvin);
            int index = ComboBox_AddString(edit, title);
            ComboBox_SetItemData(edit, index, kelvin);
            if (!wcscmp(value, title))
                active = index;
        }
        if (active < 0) {
            active = ComboBox_InsertString(edit, 0, value);
            ComboBox_SetItemData(edit, active, 0);
        }
        ComboBox_SetCurSel(edit, active);
        e->initial = active;
    } else {
        Json *sources = col == 5 ? light_sources(r->o) : NULL;
        e->maximum = col == 5 ? count(sources) * 100000 : 1000;
        drop(sources);
        e->initial = (int)wcstol(value, NULL, 10);
        SetDlgItemInt(h, 32, e->initial, FALSE);
        SendMessageW(edit, EM_SETLIMITTEXT, 16, 0);
        SendMessageW(edit, EM_SETSEL, 0, -1);
    }
    if (!SetWindowSubclass(edit, light_keys, 1, (DWORD_PTR)e)) {
        DestroyWindow(edit);
        return false;
    }
    e->edit = edit;
    e->row = row;
    e->col = col;
    SetWindowPos(edit, HWND_TOP, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW | SWP_NOACTIVATE);
    SetFocus(edit);
    return true;
}
static bool selected_lights(HWND h, LightEdit *e, int cmd, int index) {
    HWND list = GetDlgItem(h, 20);
    Json *p = plan(), *set = active_set(p);
    if (cmd == 18) {
        if (set)
            put(set, "brightness", node(OBJECT));
        else
            for (int i = 0; i < e->n; i++)
                unset(get(e->rows[i].o, "props"), "brightness");
        return true;
    }
    if (cmd == 21 || cmd == 22) {
        for (int i = 0; i < e->n; i++)
            light_on(h, e->rows[i].o, cmd == 21);
        return true;
    }
    if (index < 0)
        index = ListView_GetNextItem(list, -1, LVNI_SELECTED);
    if (index < 0 || index >= e->n)
        return false;
    Json *o = e->rows[index].o;
    if (cmd == 23) {
        bool on = light_state(p, o, NULL);
        if (!inspect_light(h, o))
            return false;
        bool current = light_state(p, o, NULL);
        if (current != on)
            light_on(h, o, current);
        return true;
    }
    if (cmd != 24 && cmd != 25)
        return false;
    double power = 0;
    bool on = light_state(p, o, &power), show = false;
    if (cmd == 24 && !brightness_dialog(h, &power, &on, (int)ListView_GetSelectedCount(list)))
        return false;
    if (cmd == 25)
        for (int i = -1; (i = ListView_GetNextItem(list, i, LVNI_SELECTED)) >= 0;)
            if (i < e->n && e->rows[i].show != 1) {
                show = true;
                break;
            }
    for (int i = -1; (i = ListView_GetNextItem(list, i, LVNI_SELECTED)) >= 0;) {
        if (i >= e->n)
            continue;
        o = e->rows[i].o;
        if (cmd == 24) {
            light_on(h, o, on);
            set_light_state(p, o, -1, power * 100);
        } else
            show_sources(o, show);
    }
    return true;
}

static INT_PTR CALLBACK adjust_dialog(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    LightEdit *e = (LightEdit *)GetWindowLongPtrW(h, DWLP_USER);
    if (msg == WM_INITDIALOG) {
        e = (LightEdit *)lp;
        SetWindowLongPtrW(h, DWLP_USER, lp);
        static const DialogAnchor anchors[] = {{15, MOVE_X},
                                               {19, GROW_X},
                                               {20, GROW_X | GROW_Y},
                                               {21, MOVE_Y},
                                               {22, MOVE_Y},
                                               {23, MOVE_Y},
                                               {24, MOVE_Y},
                                               {25, MOVE_Y},
                                               {IDHELP, MOVE_X | MOVE_Y},
                                               {IDOK, MOVE_X | MOVE_Y},
                                               {IDCANCEL, MOVE_X | MOVE_Y},
                                               {26, MOVE_Y | GROW_X}};
        init_dialog_layout(h, &e->layout, anchors, COUNT(anchors));
        HWND list = GetDlgItem(h, 20);
        ListView_SetExtendedListViewStyle(list, LVS_EX_FULLROWSELECT | LVS_EX_CHECKBOXES | LVS_EX_DOUBLEBUFFER |
                                                    LVS_EX_LABELTIP | LVS_EX_GRIDLINES);
        static const struct {
            wchar_t *title;
            int width;
        } cols[] = {{L"On / Name", 130}, {L"Count", 40}, {L"Room", 84},       {L"Floor", 65},   {L"Type", 57},
                    {L"Intensity", 54},  {L"Color", 49}, {L"Brightness", 58}, {L"Position", 49}};
        for (int i = 0; i < COUNT(cols); i++) {
            RECT r = {0, 0, cols[i].width, 0};
            MapDialogRect(h, &r);
            LVCOLUMNW c = {.mask = LVCF_TEXT | LVCF_WIDTH | LVCF_FMT,
                           .pszText = cols[i].title,
                           .cx = r.right,
                           .fmt = i == 1 || i == 5 || i == 7 ? LVCFMT_RIGHT : LVCFMT_LEFT};
            ListView_InsertColumn(list, i, &c);
        }
        SendDlgItemMessageW(h, 16, EM_SETLIMITTEXT, 2, 0);
        fill_lights(h, e, true);
        return TRUE;
    }
    if (!e)
        return FALSE;
    if (msg == WM_COMMAND && LOWORD(wp) == 32) {
        if (e->edit && e->edit == (HWND)lp &&
            (HIWORD(wp) == EN_KILLFOCUS || HIWORD(wp) == CBN_KILLFOCUS || HIWORD(wp) == CBN_SELENDOK))
            PostMessageW(h, WM_APP + 54, 0, lp);
        return TRUE;
    }
    if (msg == WM_APP + 54) {
        if (e->edit && e->edit == (HWND)lp)
            finish_output(h, e, 0);
        return TRUE;
    }
    if (msg == WM_COMMAND && LOWORD(wp) == IDHELP) {
        native_prompt(
            h,
            L"Each fixture has its own intensity and color. The selected light set controls whether each "
            L"fixture is on and how bright it appears. In Automatic mode, the closest lights that are on in "
            L"the default set are used up to the maximum. Choose a named set for specific lights.",
            L"Help for Adjust Lights", MB_OK | MB_ICONINFORMATION);
        return TRUE;
    }
    if (msg == WM_SIZE && e->edit)
        finish_output(h, e, 0);
    if (size_dialog(h, &e->layout, msg, wp, lp))
        return TRUE;
    if (e->updating)
        return FALSE;
    int cmd = LOWORD(wp), index = -1;
    if (msg == WM_NOTIFY) {
        NMHDR *n = (NMHDR *)lp;
        if (n->idFrom != 20)
            return FALSE;
        if (n->code == NM_CLICK || n->code == NM_DBLCLK) {
            NMITEMACTIVATE *cell = (NMITEMACTIVATE *)lp;
            if (n->code == NM_CLICK)
                return edit_output(h, e, cell->iItem, cell->iSubItem);
            if (cell->iSubItem >= 5)
                return TRUE;
        }
        if (n->code == LVN_BEGINSCROLL || n->code == LVN_COLUMNCLICK)
            finish_output(h, e, 0);
        if (n->code == LVN_KEYDOWN && ((NMLVKEYDOWN *)lp)->wVKey == VK_F2)
            return edit_output(h, e, ListView_GetNextItem(n->hwndFrom, -1, LVNI_FOCUSED), 5);
        if (n->code == LVN_ITEMCHANGED) {
            NMLISTVIEW *lv = (NMLISTVIEW *)lp;
            if (lv->iItem < 0 || lv->iItem >= e->n)
                return FALSE;
            if (!((lv->uNewState ^ lv->uOldState) & LVIS_STATEIMAGEMASK)) {
                if ((lv->uNewState ^ lv->uOldState) & LVIS_SELECTED)
                    light_buttons(h, e);
                return FALSE;
            }
            light_on(h, e->rows[lv->iItem].o, ListView_GetCheckState(n->hwndFrom, lv->iItem) != 0);
            changed_lights(e, false);
            fill_lights(h, e, false);
            return TRUE;
        }
        if (n->code != NM_DBLCLK)
            return FALSE;
        index = ((NMITEMACTIVATE *)lp)->iItem;
        if (index < 0)
            return FALSE;
        cmd = 23;
    } else if (msg != WM_COMMAND)
        return FALSE;
    if (e->edit)
        finish_output(h, e, cmd == IDCANCEL ? VK_ESCAPE : 0);
    if (cmd == IDOK || cmd == IDCANCEL) {
        EndDialog(h, cmd);
        return TRUE;
    }
    if (cmd == 16) {
        if (HIWORD(wp) != EN_CHANGE && HIWORD(wp) != EN_KILLFOCUS)
            return FALSE;
        BOOL ok = FALSE;
        UINT value = GetDlgItemInt(h, 16, &ok, FALSE);
        if (HIWORD(wp) == EN_KILLFOCUS && (!ok || value > MAX_SCENE_LIGHTS)) {
            SetDlgItemInt(h, 16, ok ? MAX_SCENE_LIGHTS : light_limit(plan()), FALSE);
            return TRUE;
        }
        if (ok && value <= MAX_SCENE_LIGHTS && !active_set(plan()) &&
            value != number(light_prefs(), "maxLights", 12)) {
            setnum(ensure(app.prefs, "lighting", OBJECT), "maxLights", value);
            changed_lights(e, true);
        }
        return TRUE;
    }
    if (cmd == 10 && HIWORD(wp) != CBN_SELCHANGE)
        return FALSE;
    bool ok = cmd == 15                ? lighting_options(h)
              : cmd >= 10 && cmd <= 14 ? light_set_edit(h, cmd)
                                       : selected_lights(h, e, cmd, index);
    if (ok) {
        changed_lights(e, cmd == 15);
        fill_lights(h, e, false);
    }
    return ok;
}
static void adjust(void) {
    LightEdit e = {0};
    start_lights(&e);
    INT_PTR result = native_dialog(app.instance, MAKEINTRESOURCEW(214), app.main, adjust_dialog, (LPARAM)&e);
    finish_lights(&e, result == IDOK);
}
bool lighting_command(int cmd) {
    if (cmd == EL_MASTER) {
        app.lights_mode = interior_lights(plan(), app.view) ? -1 : 1;
        update_ui();
        app.rebuild = true;
        redraw();
        return true;
    }
    if (cmd == EL_ADJUST) {
        adjust();
        return true;
    }

    bool each = cmd == EL_ON || cmd == EL_OFF;
    if (!each && cmd != EL_SELECTION_ON && cmd != EL_SELECTION_OFF && cmd != EL_BRIGHTNESS &&
        cmd != EL_LIGHT_SET)
        return false;
    Json *p = plan(), *objects = get(p, "objects"), *first = NULL;
    int fixtures = 0;
    EACH (objects, i) {
        Json *o = at(objects, i);
        if (!has_lights(o) || item_locked(o) || !(each ? is(o, "levelId", level_id()) : selected(o)))
            continue;
        if (!first)
            first = o;
        fixtures++;
    }
    if (!first) {
        notice(each ? L"No unlocked lights on this floor." : L"Select one or more unlocked lights.");
        return true;
    }
    if (cmd == EL_LIGHT_SET) {
        set_from_selection();
        return true;
    }
    double power = -1;
    bool on = cmd == EL_ON || cmd == EL_SELECTION_ON;
    if (cmd == EL_BRIGHTNESS) {
        on = light_state(p, first, &power);
        if (!brightness_dialog(NULL, &power, &on, fixtures))
            return true;
    }
    bool modified = false;
    EACH (objects, i) {
        Json *o = at(objects, i);
        if (!has_lights(o) || item_locked(o) || !(each ? is(o, "levelId", level_id()) : selected(o)))
            continue;
        if (power < 0 && light_state(p, o, NULL) == on)
            continue;
        set_light_state(p, o, on, power * 100);
        modified = true;
    }
    if (on && cmd != EL_BRIGHTNESS && !interior_lights(p, app.view)) {
        app.lights_mode = 1;
        app.rebuild = true;
        redraw();
        update_ui();
    }
    if (modified)
        changed(true);
    return true;
}
