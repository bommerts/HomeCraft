#include "layout.h"

static const int commands[] = {SHADED, LINE_MODE, R_PBR, CLAY, R_GLASS, R_TECH, R_WATER, R_HAND, R_DUO};
static const char *modes[] = {"standard",  "lines",      "pbr",       "clay",   "glass",
                              "technical", "watercolor", "handdrawn", "duotone"};
static const char *tab_names[] = {"plan",  "overview", "camera",    "framing",
                                  "front", "side",     "isometric", "floor"};
static const char *render_class(Json *cam) {
    return get(cam, "section") || is(cam, "view", "elevation")    ? "elevation"
           : is(cam, "view", "camera") || is(cam, "view", "walk") ? "camera"
                                                                  : "overview";
}
static const char *slot_name(void) {
    int slot = view_live();
    if (slot > 0) {
        static char key[20];
        snprintf(key, sizeof key, "tab%d", slot);
        return key;
    }
    int n = app.view - PLAN_VIEW;
    return n > 0 && n < COUNT(tab_names) ? tab_names[n] : "overview";
}
static int mode_index(const char *key) {
    for (int i = 0; i < COUNT(modes); i++)
        if (SAME(key, modes[i]))
            return i;
    return -1;
}
int render_mode(Json *o) {
    int i = mode_index(text(o, "technique"));
    return i < 0 ? SHADED : commands[i];
}
static const struct {
    const char *key;
    double lo, hi;
} ranges[] = {{"clouds", 0, 1},           {"exposure", .05, 8},
              {"aoIntensity", 0, 2},      {"bloomStrength", 0, 3},
              {"fStop", .5, 64},          {"focusDistance", 0, 100000},
              {"interiorAmbient", 0, 3},  {"daytimeAmbient", 0, 3},
              {"nighttimeAmbient", 0, 3}, {"shadowIntensity", 0, 1},
              {"lineWidth", .5, 6},       {"glassOpacity", 0, 1},
              {"warmBlend", 0, 1},        {"coolBlend", 0, 1},
              {"watercolorEdges", 0, 3},  {"watercolorGrain", 0, 3},
              {"watercolorBleed", 0, 3},  {"hdThickness", .5, 6},
              {"hdExtend", 0, 48},        {"hdAmplitude", 0, 6},
              {"hdFrequency", 0, 6},      {"duoDesaturation", 0, 1},
              {"duoTone", 0, 1},          {"ptBounces", 1, 20},
              {"ptTransBounces", 1, 30},  {"ptMaxSamples", 1, 100000},
              {"ptEnvironment", 0, 10},   {"ptNightEnvironment", 0, 10},
              {"hue", -180, 180},         {"saturation", 0, 2},
              {"brightness", 0, 2},       {"depthStart", 0, 100000},
              {"depthEnd", 0, 100000},    {"depthOpacity", 0, 1},
              {"sliceXPos", 0, 1e6},      {"sliceYPos", 0, 1e6},
              {"sliceZPos", 0, 1e6},      {"sunIntensity", 0, 4},
              {"sunTilt", -90, 90},       {"moonElevation", 1, 90}};
double degrees360(double value) {
    return fmod(360 + fmod(value, 360), 360);
}
void render_sanitize(Json *o) {
    if (!o || o->kind != OBJECT)
        return;
    Json *defaults = property(app.lib.data, "render.settings");
    EACH (defaults, i) {
        Json *d = at(defaults, i), *q = get(o, d->key);
        if (!q)
            continue;
        if (q->kind != d->kind || (q->kind == NUMBER && !isfinite(q->number)) ||
            (d->kind == STRING && str(d)[0] == '#' && !valid_color(str(q))))
            put(o, d->key, copy(d));
    }
    if (get(o, "technique") && mode_index(text(o, "technique")) < 0)
        setstr(o, "technique", "standard");
    if (get(o, "backgroundColor") && !valid_color(text(o, "backgroundColor")))
        setstr(o, "backgroundColor", "");
    if (get(o, "toneMapping") && !is(o, "toneMapping", "aces") && !is(o, "toneMapping", "hable") &&
        !is(o, "toneMapping", "neutral") && !is(o, "toneMapping", "agx"))
        setstr(o, "toneMapping", "aces");
    if (!get(o, "backdrop") && get(o, "sky"))
        setstr(o, "backdrop", flag(o, "sky") ? "sky" : "color");
    if (get(o, "backdrop")) {
        if (!is(o, "backdrop", "image") && !is(o, "backdrop", "color") && !is(o, "backdrop", "sky"))
            setstr(o, "backdrop", "sky");
        setbool(o, "sky", is(o, "backdrop", "sky"));
    }
    for (int i = 0; i < COUNT(ranges); i++) {
        Json *q = get(o, ranges[i].key);
        if (!q || q->kind != NUMBER)
            continue;
        double x = clamp(q->number, ranges[i].lo, ranges[i].hi);
        if (SAME(q->key, "ptBounces") || SAME(q->key, "ptTransBounces") || SAME(q->key, "ptMaxSamples"))
            x = round(x);
        update_number(q, x);
    }
    if (get(o, "depthEnd") && num(o, "depthEnd") < num(o, "depthStart"))
        setnum(o, "depthEnd", num(o, "depthStart"));
    if (get(o, "sunMode") && !is(o, "sunMode", "fixed"))
        setstr(o, "sunMode", "time");
    if (get(o, "sunSource") && !is(o, "sunSource", "angle"))
        setstr(o, "sunSource", "generic");
    if (get(o, "sunDirection"))
        setnum(o, "sunDirection", degrees360(num(o, "sunDirection") + 180) - 180);
    if (get(o, "moonAzimuth"))
        setnum(o, "moonAzimuth", num(o, "moonAzimuth") < 0 ? -1 : degrees360(num(o, "moonAzimuth")));
    if (get(o, "backdropRotation"))
        setnum(o, "backdropRotation", degrees360(num(o, "backdropRotation")));
    if (get(o, "sliceXFrom"))
        setnum(o, "sliceXFrom", num(o, "sliceXFrom") < 0 ? -1 : 1);
    if (get(o, "sliceYFrom"))
        setnum(o, "sliceYFrom", num(o, "sliceYFrom") < 0 ? -1 : 1);
}
static void known_options(Json *o, bool defaults) {
    Json *schema = property(app.lib.data, "render.settings");
    if (count(schema))
        for (int i = count(o) - 1; i >= 0; i--) {
            const char *key = at(o, i)->key;
            if (defaults && SAME(key, "techniques"))
                continue;
            if (!get(schema, key) || (!defaults && SAME(key, "nightLights")))
                remove_at(o, i);
        }
    Json *techniques = get(o, "techniques");
    if (techniques && techniques->kind != OBJECT)
        unset(o, "techniques");
    else if (techniques) {
        Json *types = property(app.lib.data, "render.techniques");
        for (int i = count(techniques) - 1; i >= 0; i--) {
            Json *t = at(techniques, i);
            if (mode_index(str(t)) < 0 || (count(types) && !get(types, t->key)))
                remove_at(techniques, i);
        }
    }
    render_sanitize(o);
}
void normalize_render(Json *p, bool loading) {
    Json *r = get(p, "rendering"), *views = get(p, "renderViews"), *cameras = get(p, "cameras"),
         *assets = get(p, "renderBackdrops");
    if (r && r->kind != OBJECT) {
        unset(p, "rendering");
        r = NULL;
    }
    if (loading) {
        known_options(r, true);
        if (get(r, "technique") && !get(r, "techniques")) {
            Json *t = ensure(r, "techniques", OBJECT);
            setstr(t, "camera", text(r, "technique"));
            setstr(t, "overview", text(r, "technique"));
            setstr(t, "elevation", text(r, "technique"));
        }
        if (assets && assets->kind != ARRAY)
            unset(p, "renderBackdrops");
        else
            for (int i = count(assets) - 1; i >= 0; i--) {
                Json *b = at(assets, i);
                if (!*id(b) || !*text(b, "src"))
                    remove_at(assets, i);
            }
    }
    if (views && views->kind != OBJECT)
        unset(p, "renderViews");
    else
        for (int i = count(views) - 1; i >= 0; i--) {
            Json *v0 = at(views, i);
            if (v0->kind != OBJECT || !find_id(cameras, v0->key))
                remove_at(views, i);
            else if (loading)
                known_options(v0, false);
        }
}
void render_reset(void) {
    preview_stop();
    clear_backdrop();
    effects_reset();
    drop(app.render_tabs);
    app.render_tabs = NULL;
    drop(app.render_preview);
    app.render_preview = NULL;
}
static Json *stored_view(Json *p, Json *cam) {
    if (*id(cam))
        return get(get(p, "renderViews"), id(cam));
    return p == plan() && cam == app.lens ? get(app.render_tabs, slot_name()) : NULL;
}
// The specification shows the effective view. Only an explicit edit replaces
// an override. Editing a name or position must leave lighting untouched.
void render_specification(Json *camera, Json *draft, Json *changes) {
    Json *lens = *id(camera) ? camera : app.lens;
    Json *view = stored_view(plan(), lens);
    Json *options = changes ? NULL : render_options(plan(), lens);
    const char *keys[] = {"shadows", "sunlight", "hideFacing"};
    for (int i = 0; i < COUNT(keys); i++) {
        const char *field0 = keys[i], *key = i == 2 ? "hideFacingWalls" : field0;
        if (!changes)
            setbool(draft, field0, flag(options, key));
        else if (get(changes, field0))
            unset(view, key);
    }
    drop(options);
}
void render_copy_camera(Json *p, Json *dest, Json *source) {
    Json *src = stored_view(p, source);
    if (*id(dest) && count(src))
        put(ensure(p, "renderViews", OBJECT), id(dest), copy(src));
}
Json *render_options(Json *p, Json *camera) {
    Json *defaults = property(app.lib.data, "render.settings");
    Json *o = defaults ? copy(defaults) : node(OBJECT), *r = get(p, "rendering");
    merge_fields(o, r);
    const char *t = text(get(r, "techniques"), render_class(camera));
    if (mode_index(t) >= 0)
        setstr(o, "technique", t);
    else if (get(r, "techniques"))
        setstr(o, "technique", "standard");
    if (get(camera, "shadows") || get(camera, "section"))
        setbool(o, "shadows", flag(camera, "shadows"));
    if (get(camera, "sunlight"))
        setbool(o, "sunlight", flag(camera, "sunlight"));
    if (get(camera, "hideFacing"))
        setbool(o, "hideFacingWalls", flag(camera, "hideFacing"));
    merge_fields(o, stored_view(p, camera));
    if (p == plan() && camera == app.lens)
        merge_fields(o, app.render_preview);
    setbool(o, "nightLights", option(r, "nightLights", true));
    if (is(o, "sunSource", "angle") && !find_id(get(p, "sunAngles"), text(o, "sunAngleId")))
        setstr(o, "sunSource", "generic");
    render_sanitize(o);
    if (is(camera, "kind", "orthographic") && is(o, "technique", "pbr"))
        setstr(o, "technique", "standard");
    return o;
}
void render_change(Json *patch) {
    if (!count(patch))
        return;
    Json *p = plan(), *saved = current_camera(), *target = NULL;
    known_options(patch, true);
    bool edit = false;
    EACH (patch, i) {
        Json *v0 = at(patch, i);
        if (SAME(v0->key, "nightLights") || SAME(v0->key, "techniques")) {
            Json *r = ensure(p, "rendering", OBJECT);
            if (SAME(v0->key, "techniques"))
                merge_fields(ensure(r, "techniques", OBJECT), v0);
            else
                put(r, v0->key, copy(v0));
            edit = true;
        } else {
            if (!target) {
                if (saved)
                    target = ensure(ensure(p, "renderViews", OBJECT), id(saved), OBJECT);
                else {
                    if (!app.render_tabs)
                        app.render_tabs = node(OBJECT);
                    target = ensure(app.render_tabs, slot_name(), OBJECT);
                }
            }
            put(target, v0->key, copy(v0));
            if (saved)
                edit = true;
        }
    }
    app.rebuild = true;
    if (edit)
        changed(true);
    else {
        update_ui();
        redraw();
    }
}
int render_sun(Json *o, Json *p, V3 forward, V3 *dir, V3 *tint) {
    Json *s = get(o, "_location") ? get(o, "_location") : settings(p),
         *angle = is(o, "sunSource", "angle") ? find_id(get(p, "sunAngles"), text(o, "sunAngleId")) : NULL;
    Json *preview = p == plan() && !get(o, "_location") ? study_time() : NULL;
    double north = num(s, "northAngle");
    if (preview)
        angle = NULL;
    if (angle || preview)
        *dir = sun_vector(solar_at(s, angle ? angle : preview), north);
    else if (flag(o, "sunFollowsCamera")) {
        double x = -forward.x, z = -forward.z, a = hypot(x, z) > .0001 ? atan2(x, z) + .5 : .5;
        *dir = (V3){sin(a) * cos(.7), sin(.7), cos(a) * cos(.7)};
    } else if (is(o, "sunMode", "fixed")) {
        double t = num(o, "sunTilt") * PI / 180, d = num(o, "sunDirection") * PI / 180;
        *dir = (V3){-cos(t) * cos(d), -sin(t), cos(t) * sin(d)};
    } else
        *dir = sun_vector(solar_angles(s), north);
    uint32_t rgb = color(text(angle ? angle : o, angle ? "color" : "sunColor"), 0xffffff);
    double gain = number(angle ? angle : o, angle ? "intensity" : "sunIntensity", 1) / 255;
    *tint = times((V3){rgb >> 16, (rgb >> 8) & 255, rgb & 255}, gain);
    if (angle && !option(angle, "castsShadows", true))
        setbool(o, "shadows", false);
    if (!preview && !option(o, "sunlight", true))
        return -1;
    return dir->y > 0 ? 1 : 0;
}

bool save_picture(const wchar_t *path, BYTE *pixels, int w, int h, Json *options) {
    if (!path || !*path || !pixels || w < 1 || h < 1 || w > 16384 || h > 16384 || (size_t)w * h > 64000000)
        return false;
    FileOutput out;
    FILE *f = begin_output(&out, path);
    return f && end_output(&out, encode_pixels(f, pixels, w, h, options));
}
bool render_image(const wchar_t *path, int w, int h) {
    return capture_picture(path, w, h, NULL);
}
bool render_import(Json *p, const wchar_t *path, Json *o) {
    const wchar_t *ext = path ? wcsrchr(path, L'.') : NULL;
    bool hdr = ext && !_wcsicmp(ext, L".hdr");
    Json *img = node(OBJECT);
    if (!path || !(hdr ? import_hdr(path, img) : import_picture(path, img, 2048, NULL))) {
        drop(img);
        return false;
    }
    Json *assets = ensure(p, "renderBackdrops", ARRAY), *asset = NULL;
    const char *data = text(img, "dataUrl");
    size_t bytes = strlen(data);
    EACH (assets, i) {
        Json *a = at(assets, i);
        if (is(a, "src", data)) {
            asset = a;
            break;
        }
        bytes += strlen(text(a, "src"));
    }
    if (!asset) {
        if (!assets || count(assets) >= 64 || bytes > 16u * 1024 * 1024) {
            drop(img);
            return false;
        }
        asset = create(p, "renderBackdrops", NULL);
        char title[1024];
        snprintf(title, sizeof title, "%s", text(img, "name"));
        char *dot = strrchr(title, '.');
        if (dot && dot > title)
            *dot = 0;
        setstr(asset, "name", title);
        setstr(asset, "src", data);
        setbool(asset, "spherical", hdr || fabs(num(img, "width") / num(img, "height") - 2) < .05);
        if (hdr)
            setbool(asset, "hdr", true);
    }
    setstr(o, "backdrop", "image");
    setstr(o, "backdropImage", id(asset));
    setbool(o, "backdropSpherical", flag(asset, "spherical"));
    drop(img);
    return true;
}

static void clear_image_use(Json *o, const char *key) {
    if (is(o, "backdropImage", key)) {
        setstr(o, "backdropImage", "");
        if (is(o, "backdrop", "image")) {
            setstr(o, "backdrop", "sky");
            setbool(o, "sky", true);
        }
    }
}
bool remove_backdrop(Json *p, const char *key) {
    Json *assets = get(p, "renderBackdrops"), *asset = find_id(assets, key);
    if (!asset)
        return false;
    const char *name = id(asset);
    clear_image_use(get(p, "rendering"), name);
    Json *views = get(p, "renderViews");
    EACH (views, i)
        clear_image_use(at(views, i), name);
    if (p == plan()) {
        EACH (app.render_tabs, i)
            clear_image_use(at(app.render_tabs, i), name);
        clear_backdrop();
    }
    EACH (assets, i)
        if (at(assets, i) == asset) {
            remove_at(assets, i);
            break;
        }
    return true;
}
static void prepare_render_edit(Json *patch, Json *defaults) {
    for (int i = 0; i < 2; i++) {
        const char *key = i ? "_reverseY" : "_reverseX";
        if (get(patch, key)) {
            setnum(patch, i ? "sliceYFrom" : "sliceXFrom", flag(patch, key) ? -1 : 1);
            unset(patch, key);
        }
    }
    if (is(patch, "sunSource", "angle") && !*text(patch, "sunAngleId"))
        setstr(patch, "sunAngleId", text(defaults, "sunAngleId"));
    if (is(patch, "backdrop", "image") && !*text(patch, "backdropImage") && !*text(defaults, "backdropImage")) {
        Json *asset = at(get(plan(), "renderBackdrops"), 0);
        if (asset)
            setstr(patch, "backdropImage", id(asset));
    }
    if (*text(patch, "backdropImage")) {
        Json *image = find_id(get(plan(), "renderBackdrops"), text(patch, "backdropImage"));
        if (!get(patch, "backdrop"))
            setstr(patch, "backdrop", "image");
        if (!get(patch, "backdropSpherical"))
            setbool(patch, "backdropSpherical", flag(image, "spherical"));
    }
    if (flag(patch, "_timeColor"))
        setstr(patch, "backgroundColor", "");
    unset(patch, "_timeColor");
    render_sanitize(patch);
}
/* Each technique owns a subset of the shared view settings. Resetting
   one style must preserve the user's other styles and camera overrides. */
static const char *const panel_fields[][15] = {
    {"opaqueGlass", "interiorAmbient", "daytimeAmbient", "nighttimeAmbient", "handDrawnOnTop", "exposure",
     "toneMapping", "ao", "aoIntensity", "bloom", "bloomStrength"},
    {"opaqueGlass", "shadowIntensity", "shadingContrast", "lineWidth"},
    {"autoExposure", "exposure", "toneMapping", "ptBounces", "ptTransBounces", "ptMaxSamples", "ptDenoise",
     "ptEnvironment", "ptNightEnvironment", "ptOnlyBackdrop", "hue", "saturation", "brightness"},
    {"clayColor", "clayUseMaterial", "opaqueGlass", "aoIntensity", "exposure", "toneMapping", "handDrawnOnTop"},
    {"glassColor", "glassOpacity", "lineWidth"},
    {"opaqueGlass", "warmColor", "coolColor", "warmBlend", "coolBlend", "shadowIntensity", "lineWidth"},
    {"opaqueGlass", "watercolorBleed", "watercolorGrain", "watercolorEdges", "handDrawnOnTop"},
    {"opaqueGlass", "hdColor", "hdThickness", "hdExtend", "hdAmplitude", "hdFrequency"},
    {"opaqueGlass", "duoLight", "duoDark", "duoDesaturation", "duoTone", "handDrawnOnTop"},
    {"sunIntensity", "sunColor", "sunFollowsCamera", "sunMode", "sunTilt", "sunDirection"}};
static void copy_panel(HWND h, Json *dest, Json *source, int panel) {
    if (panel < 0 || panel >= COUNT(panel_fields))
        return;
    for (int i = 0; panel_fields[panel][i]; i++) {
        const char *key = panel_fields[panel][i];
        if (get(source, key)) {
            put(dest, key, copy(get(source, key)));
            if (h)
                refresh_inspector_field(h, key);
        }
    }
}
typedef struct {
    Json *defaults, *last;
} RenderEdit;
static void adjust_render_fields(HWND h, Json *changes, RenderEdit *edit) {
    Json *last = edit->last;
    if (flag(changes, "_resetStyle") || flag(changes, "_resetSun")) {
        Json *base = copy(property(app.lib.data, "render.settings"));
        merge_fields(base, get(plan(), "rendering"));
        const char *mode = text(get(changes, "technique") ? changes : last, "technique");
        int panel = flag(changes, "_resetSun") ? COUNT(modes) : mode_index(mode);
        copy_panel(h, changes, base, panel);
        drop(base);
        SetDlgItemTextW(h, 13, L"Restored plan defaults. Choose OK to keep these changes.");
    } else {
        if (get(changes, "exposure") && num(changes, "exposure") != num(last, "exposure")) {
            setbool(changes, "autoExposure", false);
            refresh_inspector_field(h, "autoExposure");
        }
        if ((get(changes, "sunTilt") && num(changes, "sunTilt") != num(last, "sunTilt")) ||
            (get(changes, "sunDirection") && num(changes, "sunDirection") != num(last, "sunDirection"))) {
            setstr(changes, "sunMode", "fixed");
            setstr(changes, "sunSource", "generic");
            setbool(changes, "sunFollowsCamera", false);
            refresh_inspector_field(h, "sunMode");
            refresh_inspector_field(h, "sunSource");
            refresh_inspector_field(h, "sunFollowsCamera");
        }
        if (get(changes, "sunAngleId") && !is(last, "sunAngleId", text(changes, "sunAngleId"))) {
            setstr(changes, "sunSource", "angle");
            refresh_inspector_field(h, "sunSource");
        }
        if (get(changes, "backdropImage") && !is(last, "backdropImage", text(changes, "backdropImage"))) {
            Json *asset = find_id(get(plan(), "renderBackdrops"), text(changes, "backdropImage"));
            setstr(changes, "backdrop", "image");
            setbool(changes, "backdropSpherical", flag(asset, "spherical"));
            refresh_inspector_field(h, "backdrop");
            refresh_inspector_field(h, "backdropSpherical");
        }
    }
    merge_fields(last, changes);
}
static void preview_render_edit(HWND h, Json *changes, void *context) {
    RenderEdit *edit = context;
    adjust_render_fields(h, changes, edit);
    Json *patch = node(OBJECT);
    EACH (changes, i) {
        Json *field0 = at(changes, i);
        assign_property(patch, field0->key, copy(field0));
    }
    prepare_render_edit(patch, edit->defaults);
    if (json_stamp(0, app.render_preview) == json_stamp(0, patch)) {
        drop(patch);
        return;
    }
    drop(app.render_preview);
    app.render_preview = patch;
    app.rebuild = true;
    redraw();
}
bool inspect_render(Inspector *ui) {
    Json *before = app.render_preview;
    app.render_preview = NULL;
    RenderEdit edit = {ui->defaults, copy(ui->defaults)};
    ui->on_edit = preview_render_edit;
    ui->context = &edit;
    bool ok = inspect_settings(ui);
    drop(edit.last);
    ui->on_edit = NULL;
    ui->context = NULL;
    drop(app.render_preview);
    app.render_preview = before;
    app.rebuild = true;
    redraw();
    if (ok)
        prepare_render_edit(ui->target, ui->defaults);
    return ok;
}
static void render_dialog(int cmd) {
    Json *r = render_options(plan(), app.lens), *patch = node(OBJECT),
         *choices = property(app.lib.data, "render.modes");
    Json *images = get(plan(), "renderBackdrops"), *defs = copy(property(app.lib.data, "render.techniques"));
    merge_fields(defs, get(r, "techniques"));
    put(r, "techniques", defs);
    setbool(r, "_reverseX", num(r, "sliceXFrom") < 0);
    setbool(r, "_reverseY", num(r, "sliceYFrom") < 0);
    const Setting fields[] = {
        {L"Technique", "technique", L"Style", CHOICE, 0, 0, 0, NULL, choices},
        {L"Technique", "shadows", L"Cast shadows", CHECK_BOX},
        {L"Technique", "reflections", L"Reflections", CHECK_BOX},
        {L"Technique", "opaqueGlass", L"Opaque glass", CHECK_BOX},
        {L"Technique", "hideFacingWalls", L"Hide facing walls", CHECK_BOX},
        {L"Technique", "shadingContrast", L"Shading contrast", CHECK_BOX},
        {L"Technique", "lineWidth", L"Line width (pixels)", REAL_VALUE, 1.25, .5, 6},
        {L"Technique", "handDrawnOnTop", L"Overlay hand drawn edges", CHECK_BOX},
        {L"Technique", "_resetStyle", L"Selected style", ACTION_FIELD, 0, 0, 0, "Reset to Defaults"},
        {L"Lighting", "exposure", L"Exposure", REAL_VALUE, 1.05, .05, 8},
        {L"Lighting", "autoExposure", L"Automatic exposure", CHECK_BOX},
        {L"Lighting", "toneMapping", L"Tone mapping", CHOICE, 0, 0, 0,
         "aces=ACES|agx=AgX|hable=Hable|neutral=Neutral"},
        {L"Lighting", "interiorAmbient", L"Interior ambient", REAL_VALUE, 1, 0, 3},
        {L"Lighting", "daytimeAmbient", L"Daylight ambient", REAL_VALUE, 1, 0, 3},
        {L"Lighting", "nighttimeAmbient", L"Night ambient", REAL_VALUE, 1, 0, 3},
        {L"Lighting", "shadowIntensity", L"Shadow strength", REAL_VALUE, .55, 0, 1},
        {L"Effects", "ao", L"Ambient occlusion", CHECK_BOX},
        {L"Effects", "aoIntensity", L"Occlusion strength", REAL_VALUE, 1, 0, 2},
        {L"Effects", "bloom", L"Bloom", CHECK_BOX},
        {L"Effects", "bloomStrength", L"Bloom strength", REAL_VALUE, .35, 0, 3},
        {L"Effects", "hue", L"Hue (degrees)", REAL_VALUE, 0, -180, 180},
        {L"Effects", "saturation", L"Saturation", REAL_VALUE, 1, 0, 2},
        {L"Effects", "brightness", L"Brightness", REAL_VALUE, 1, 0, 2},
        {L"Backdrop", "backdrop", L"Background", CHOICE, 0, 0, 0,
         "sky=Generated sky|color=Solid color|image=Imported picture"},
        {L"Backdrop", "backgroundColor", L"Solid color", HEX_COLOR},
        {L"Backdrop", "backdropImage", L"Picture", CHOICE, 0, 0, 0, NULL, images},
        {L"Backdrop", "backdropSpherical", L"Wrap around the camera", CHECK_BOX},
        {L"Backdrop", "backdropRotation", L"Rotation (degrees)", REAL_VALUE, 0, -360, 360},
        {L"Backdrop", "clouds", L"Cloud cover", REAL_VALUE, .25, 0, 1},
        {L"Backdrop", "_timeColor", L"Match solid color to time of day", CHECK_BOX},
        {L"Backdrop", "_remove", L"Remove chosen picture from plan", CHECK_BOX},
        {L"Depth of Field", "dof", L"Depth of field", CHECK_BOX},
        {L"Depth of Field", "fStop", L"Lens f-stop", REAL_VALUE, 4, .5, 64},
        {L"Depth of Field", "focusDistance", L"Focus distance (0 for auto)", DISTANCE, 0, 0, 100000},
        {L"Depth Cue", "depthCue", L"Fade distant objects", CHECK_BOX},
        {L"Depth Cue", "depthStart", L"Start distance", DISTANCE, 0, 0, 100000},
        {L"Depth Cue", "depthEnd", L"End distance", DISTANCE, 480, 0, 100000},
        {L"Depth Cue", "depthOpacity", L"Fade strength", REAL_VALUE, .6, 0, 1},
        {L"Depth Cue", "depthColor", L"Fade color", HEX_COLOR},
        {L"Cross Section", "sliceX", L"Cut from the left", CHECK_BOX},
        {L"Cross Section", "sliceXPos", L"Horizontal distance", DISTANCE, 0, 0, 1e6},
        {L"Cross Section", "_reverseX", L"Measure from right", CHECK_BOX},
        {L"Cross Section", "sliceY", L"Cut from the back", CHECK_BOX},
        {L"Cross Section", "sliceYPos", L"Depth", DISTANCE, 0, 0, 1e6},
        {L"Cross Section", "_reverseY", L"Measure from front", CHECK_BOX},
        {L"Cross Section", "sliceZ", L"Cut down from top", CHECK_BOX},
        {L"Cross Section", "sliceZPos", L"Vertical distance", DISTANCE, 0, 0, 1e6},
        {L"Materials", "glassColor", L"Glass house color", HEX_COLOR},
        {L"Materials", "glassOpacity", L"Glass house opacity", REAL_VALUE, .22, 0, 1},
        {L"Materials", "clayColor", L"Clay color", HEX_COLOR},
        {L"Materials", "clayUseMaterial", L"Tint clay with materials", CHECK_BOX},
        {L"Illustration", "warmColor", L"Warm color", HEX_COLOR},
        {L"Illustration", "warmBlend", L"Warm blend", REAL_VALUE, .3, 0, 1},
        {L"Illustration", "coolColor", L"Cool color", HEX_COLOR},
        {L"Illustration", "coolBlend", L"Cool blend", REAL_VALUE, .35, 0, 1},
        {L"Illustration", "watercolorEdges", L"Watercolor edges", REAL_VALUE, 1, 0, 3},
        {L"Illustration", "watercolorGrain", L"Paper grain", REAL_VALUE, 1, 0, 3},
        {L"Illustration", "watercolorBleed", L"Color bleed", REAL_VALUE, 1, 0, 3},
        {L"Hand Drawn", "hdColor", L"Ink color", HEX_COLOR},
        {L"Hand Drawn", "hdThickness", L"Thickness (pixels)", REAL_VALUE, 1.5, .5, 6},
        {L"Hand Drawn", "hdExtend", L"Overrun (pixels)", REAL_VALUE, 3, 0, 48},
        {L"Hand Drawn", "hdAmplitude", L"Wobble amplitude", REAL_VALUE, .6, 0, 6},
        {L"Hand Drawn", "hdFrequency", L"Wobble frequency", REAL_VALUE, 1, 0, 6},
        {L"Duotone", "duoLight", L"Light color", HEX_COLOR},
        {L"Duotone", "duoDark", L"Dark color", HEX_COLOR},
        {L"Duotone", "duoDesaturation", L"Desaturation", REAL_VALUE, 1, 0, 1},
        {L"Duotone", "duoTone", L"Tone balance", REAL_VALUE, .6, 0, 1},
        {L"Ray Tracing", "ptBounces", L"Diffuse bounces", INTEGER, 6, 1, 20},
        {L"Ray Tracing", "ptTransBounces", L"Transmission bounces", INTEGER, 8, 1, 30},
        {L"Ray Tracing", "ptMaxSamples", L"Sample limit", INTEGER, 500, 1, 100000},
        {L"Ray Tracing", "ptEnvironment", L"Day environment", REAL_VALUE, 1, 0, 10},
        {L"Ray Tracing", "ptNightEnvironment", L"Night environment", REAL_VALUE, 1, 0, 10},
        {L"Ray Tracing", "ptOnlyBackdrop", L"Use backdrop for environment", CHECK_BOX},
        {L"Ray Tracing", "ptDenoise", L"Denoise ray traced images", CHECK_BOX},
        {L"Default Techniques", "techniques.camera", L"Camera", CHOICE, 0, 0, 0, NULL, choices},
        {L"Default Techniques", "techniques.overview", L"Overview", CHOICE, 0, 0, 0, NULL, choices},
        {L"Default Techniques", "techniques.elevation", L"Elevation", CHOICE, 0, 0, 0, NULL, choices},
        {L"Default Techniques", "techniques.cameraAlt", L"Alternate camera", CHOICE, 0, 0, 0, NULL, choices},
        {L"Default Techniques", "techniques.overviewAlt", L"Alternate overview", CHOICE, 0, 0, 0, NULL,
         choices},
        {L"Default Techniques", "techniques.elevationAlt", L"Alternate elevation", CHOICE, 0, 0, 0, NULL,
         choices},
        {L"Default Techniques", "_defaults", L"Use all settings as plan defaults", CHECK_BOX},
        {L"Default Techniques", "_styleDefault", L"Use current style settings as defaults", CHECK_BOX}};
    Inspector ui = {.title = L"Rendering Technique Options",
                    .target = patch,
                    .fields = fields,
                    .count = COUNT(fields),
                    .initial_page = cmd == R_DEPTH      ? L"Depth Cue"
                                    : cmd == R_SLICE    ? L"Cross Section"
                                    : cmd == R_BACKDROP ? L"Backdrop"
                                                        : L"Technique",
                    .defaults = r};
    if (inspect_render(&ui)) {
        bool edited = false;
        Json *asset = find_id(images, text(get(patch, "backdropImage") ? patch : r, "backdropImage"));
        if (flag(patch, "_remove") && asset) {
            clear_image_use(r, id(asset));
            clear_image_use(patch, id(asset));
            edited = remove_backdrop(plan(), id(asset));
            setstr(patch, "backdropImage", "");
            if (is(patch, "backdrop", "image"))
                setstr(patch, "backdrop", "sky");
        } else if (asset && get(patch, "backdropSpherical") &&
                   flag(patch, "backdropSpherical") != flag(asset, "spherical")) {
            setbool(asset, "spherical", flag(patch, "backdropSpherical"));
            edited = true;
        }
        unset(patch, "_remove");
        if (flag(patch, "_styleDefault") && !flag(patch, "_defaults")) {
            Json *look = copy(r);
            merge_fields(look, patch);
            copy_panel(NULL, ensure(plan(), "rendering", OBJECT), look, mode_index(text(look, "technique")));
            drop(look);
            edited = true;
        }
        unset(patch, "_styleDefault");
        if (flag(patch, "_defaults")) {
            unset(patch, "_defaults");
            unset(r, "_reverseX");
            unset(r, "_reverseY");
            merge_fields(r, patch);
            render_sanitize(r);
            merge_fields(ensure(plan(), "rendering", OBJECT), r);
            edited = true;
        }
        if (edited)
            changed(true);
        render_change(patch);
    }
    drop(patch);
    drop(r);
}
static const struct {
    int cmd;
    const char *field;
} toggles[] = {{R_REFLECT, "reflections"},  {R_DENOISE, "ptDenoise"},
               {R_EDGES, "handDrawnOnTop"}, {R_AO, "ao"},
               {R_BLOOM, "bloom"},          {R_SKY, "sky"},
               {SUN_ON, "sunlight"},        {SUN_NIGHT, "nightLights"}};
typedef struct {
    double size[3];
    Json *options;
    bool reverse[2], manual[2], loading;
} Sliders;
static const char *const planes[] = {"sliceX", "sliceY", "sliceZ"};
static const char *const amounts[] = {"sliceXPos", "sliceYPos", "sliceZPos"};
static const char *const sides[] = {"sliceXFrom", "sliceYFrom"};
static void slice_preview(HWND h, Sliders *s, int i, bool slide) {
    if (slide)
        CheckDlgButton(h, 10 + i, BST_CHECKED);
    bool on = IsDlgButtonChecked(h, 10 + i) == BST_CHECKED;
    if (i < 2 && on && !s->loading && !flag(app.render_preview, planes[i]) && !s->manual[i])
        CheckDlgButton(h, 40 + i, s->reverse[i] ? BST_CHECKED : BST_UNCHECKED);
    bool reverse = i < 2 && IsDlgButtonChecked(h, 40 + i) == BST_CHECKED;
    double pos = slide ? (double)SendDlgItemMessageW(h, 20 + i, TBM_GETPOS, 0, 0) * s->size[i] / 2000
                       : num(app.render_preview, amounts[i]);
    if (!slide)
        SendDlgItemMessageW(h, 20 + i, TBM_SETPOS, TRUE, (LPARAM)round(2000 * clamp(pos / s->size[i], 0, 1)));
    if (i < 2)
        SetDlgItemTextW(
            h, 10 + i, i ? (reverse ? L"From front" : L"From back") : (reverse ? L"From right" : L"From left"));
    if (slide || !SendDlgItemMessageW(h, 30 + i, EM_GETMODIFY, 0, 0)) {
        char buf[64];
        wchar_t label[64];
        plan_length(buf, pos, plan());
        wide(label, COUNT(label), buf);
        SetDlgItemTextW(h, 30 + i, label);
        SendDlgItemMessageW(h, 30 + i, EM_SETMODIFY, FALSE, 0);
        SetDlgItemTextW(h, 52, L"");
    }
    setbool(app.render_preview, planes[i], on);
    setnum(app.render_preview, amounts[i], pos);
    if (i < 2)
        setnum(app.render_preview, sides[i], reverse ? -1 : 1);
    app.rebuild = true;
    redraw();
}
static bool slice_text(HWND h, Sliders *s, int slot) {
    if (!SendDlgItemMessageW(h, 30 + slot, EM_GETMODIFY, 0, 0))
        return true;
    wchar_t text0[128];
    char buf[512];
    double pos;
    GetDlgItemTextW(h, 30 + slot, text0, COUNT(text0));
    if (!WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, text0, -1, buf, COUNT(buf), NULL, NULL) ||
        !read_length(buf, units(plan()), &pos) || !isfinite(pos) || pos < 0 || pos > 1e6) {
        SetDlgItemTextW(h, 52, L"Enter a valid distance of zero or more.");
        return false;
    }
    setnum(app.render_preview, amounts[slot], pos);
    SendDlgItemMessageW(h, 30 + slot, EM_SETMODIFY, FALSE, 0);
    CheckDlgButton(h, 10 + slot, BST_CHECKED);
    slice_preview(h, s, slot, false);
    return true;
}
static INT_PTR CALLBACK slider_proc(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    Sliders *s = (Sliders *)GetWindowLongPtrW(h, DWLP_USER);
    if (msg == WM_INITDIALOG) {
        s = (Sliders *)lp;
        SetWindowLongPtrW(h, DWLP_USER, lp);
        s->loading = true;
        for (int i = 0; i < 3; i++) {
            SendDlgItemMessageW(h, 20 + i, TBM_SETRANGE, TRUE, MAKELPARAM(0, 2000));
            SendDlgItemMessageW(h, 20 + i, TBM_SETTICFREQ, 200, 0);
            SendDlgItemMessageW(h, 30 + i, EM_SETLIMITTEXT, 127, 0);
            setnum(app.render_preview, amounts[i], num(s->options, amounts[i]));
            bool active = flag(s->options, planes[i]);
            CheckDlgButton(h, 10 + i, active ? BST_CHECKED : BST_UNCHECKED);
            if (i < 2) {
                bool reverse = active ? num(s->options, sides[i]) < 0 : s->reverse[i];
                CheckDlgButton(h, 40 + i, reverse ? BST_CHECKED : BST_UNCHECKED);
            }
            slice_preview(h, s, i, false);
        }
        s->loading = false;
        RECT parent, r;
        if (GetWindowRect(app.main, &parent) && GetWindowRect(h, &r))
            SetWindowPos(h, NULL, (int)fmax(parent.left, parent.right - r.right + r.left - 20),
                         parent.top + 100, 0, 0, SWP_NOZORDER | SWP_NOSIZE);
        return TRUE;
    }
    if (!s)
        return FALSE;
    if (msg == WM_HSCROLL && lp) {
        int i = GetDlgCtrlID((HWND)lp) - 20;
        if (i >= 0 && i < 3)
            slice_preview(h, s, i, true);
        return TRUE;
    }
    if (msg != WM_COMMAND)
        return FALSE;
    int cmd = LOWORD(wp);
    if (cmd == IDOK || cmd == 51 || cmd == IDCANCEL) {
        if (cmd != IDCANCEL)
            for (int i = 0; i < 3; i++)
                if (!slice_text(h, s, i)) {
                    SetFocus(GetDlgItem(h, 30 + i));
                    SendDlgItemMessageW(h, 30 + i, EM_SETSEL, 0, -1);
                    return TRUE;
                }
        EndDialog(h, cmd);
    } else if (cmd == 50) {
        for (int i = 0; i < 3; i++) {
            setnum(app.render_preview, amounts[i], 0);
            SendDlgItemMessageW(h, 30 + i, EM_SETMODIFY, FALSE, 0);
            CheckDlgButton(h, 10 + i, BST_UNCHECKED);
            if (i < 2) {
                s->manual[i] = false;
                CheckDlgButton(h, 40 + i, s->reverse[i] ? BST_CHECKED : BST_UNCHECKED);
            }
            slice_preview(h, s, i, false);
        }
    } else if (cmd >= 10 && cmd <= 12) {
        if (cmd < 12 && IsDlgButtonChecked(h, cmd) != BST_CHECKED)
            s->manual[cmd - 10] = false;
        slice_preview(h, s, cmd - 10, false);
    } else if (cmd == 40 || cmd == 41) {
        s->manual[cmd - 40] = true;
        slice_preview(h, s, cmd - 40, false);
    } else if (cmd >= 30 && cmd <= 32 && HIWORD(wp) == EN_KILLFOCUS)
        slice_text(h, s, cmd - 30);
    else
        return FALSE;
    return TRUE;
}
static void slide_view(void) {
    double lo, hi;
    Bounds b = model_box(plan(), &lo, &hi);
    Sliders s = {{fmax(1, b.hi.x - b.lo.x), fmax(1, b.hi.y - b.lo.y), fmax(1, hi - lo)},
                 render_options(plan(), app.lens)};
    Json *lens = node(OBJECT);
    capture_camera(lens);
    Json *eye = get(lens, "position");
    s.reverse[0] = b.valid && num(eye, "x") > (b.hi.x + b.lo.x) * .5;
    s.reverse[1] = b.valid && num(eye, "z") > (b.hi.y + b.lo.y) * .5;
    drop(lens);
    drop(app.render_preview);
    app.render_preview = node(OBJECT);
    INT_PTR answer = native_dialog(app.instance, MAKEINTRESOURCEW(209), app.main, slider_proc, (LPARAM)&s);
    Json *patch = app.render_preview;
    app.render_preview = NULL;
    if (answer == IDOK || answer == 51)
        render_change(patch);
    drop(patch);
    drop(s.options);
    app.rebuild = true;
    redraw();
    if (answer == 51)
        render_dialog(R_SLICE);
}
bool picture_size(Json *o, int width, int height) {
    double w = width, h = height;
    if (!o || width < 1 || height < 1)
        return false;
    if (is(o, "size", "square")) {
        w = h = 2048;
    } else if (is(o, "size", "view4") || is(o, "size", "double")) {
        double factor = is(o, "size", "view4") ? 4 : 2;
        w *= factor;
        h *= factor;
    } else if (is(o, "size", "hd")) {
        w = 1920;
        h = 1080;
    } else if (is(o, "size", "qhd")) {
        w = 2560;
        h = 1440;
    } else if (is(o, "size", "4k")) {
        w = 3840;
        h = 2160;
    } else if (is(o, "size", "pixels")) {
        w = num(o, "w");
        h = num(o, "h");
    } else if (is(o, "size", "inches")) {
        double dpi = number(o, "dpi", 300);
        if (dpi < 36 || dpi > 1200)
            return false;
        w = round(num(o, "inW") * dpi);
        h = round(num(o, "inH") * dpi);
    } else if (!is(o, "size", "view"))
        return false;
    if (!(w >= 16 && h >= 16 && w <= 8192 && h <= 8192) || w != round(w) || h != round(h) || w * h > 16777216)
        return false;
    setnum(o, "width", w);
    setnum(o, "height", h);
    return true;
}
typedef struct {
    double aspect, previous[4];
    Json *options;
    int samples;
} PictureForm;
static void picture_edit(HWND h, Json *edits, void *context) {
    PictureForm *form = context;
    Json *o = form->options;
    wchar_t page[64];
    GetDlgItemTextW(h, 12, page, COUNT(page));
    const char *size = text(get(edits, "size") ? edits : o, "size");
    bool view = SAME(size, "view"), pixels = SAME(size, "pixels"), inches = SAME(size, "inches");
    if (!wcscmp(page, L"Physically Based")) {
        bool use = view && form->samples > 0;
        EnableWindow(GetDlgItem(h, 300), use);
        bool retrace = !use || !option(edits, "current", flag(o, "current"));
        EnableWindow(GetDlgItem(h, 301), retrace);
        EnableWindow(GetDlgItem(h, 302), retrace);
        return;
    }
    if (wcscmp(page, L"Picture"))
        return;
    EnableWindow(GetDlgItem(h, 301), !is(get(edits, "format") ? edits : o, "format", "png"));
    for (int i = 3; i < 8; i++)
        EnableWindow(GetDlgItem(h, 300 + i), i < 5 ? pixels : inches);
    EnableWindow(GetDlgItem(h, 308), pixels || inches);
    const char *keys[] = {"w", "h", "inW", "inH"};
    for (int i = 0; i < 4; i++) {
        double v0 = number(edits, keys[i], num(o, keys[i]));
        if (v0 == form->previous[i])
            continue;
        form->previous[i] = v0;
        if (!option(edits, "lock", flag(o, "lock")) || !(i < 2 ? pixels : inches))
            continue;
        int j = i ^ 1;
        double next = i % 2 ? v0 * form->aspect : v0 / form->aspect;
        next = i < 2 ? clamp(round(next), 16, 8192) : clamp(round(next * 100) / 100, .5, 200);
        form->previous[j] = next;
        setnum(edits, keys[j], next);
        wchar_t value[48];
        swprintf(value, COUNT(value), L"%.10g", next);
        SetDlgItemTextW(h, 303 + j, value);
        SendDlgItemMessageW(h, 303 + j, EM_SETMODIFY, FALSE, 0);
    }
    Json *draft = copy(o);
    merge_fields(draft, edits);
    wchar_t summary[96];
    if (picture_size(draft, app.width, app.height))
        swprintf(summary, COUNT(summary), L"Output size   %.0f x %.0f pixels", num(draft, "width"),
                 num(draft, "height"));
    else
        wcscpy(summary, L"Use 16 to 8192 pixels per side and up to 16 megapixels.");
    SetDlgItemTextW(h, 13, summary);
    drop(draft);
}
bool picture_options(Json *o, bool traced) {
    if (app.width < 1 || app.height < 1)
        return false;
    double aspect = (double)app.width / app.height;
    Json *options = render_options(plan(), app.lens);
    int live_samples = traced ? trace_samples() : 0;
    setstr(o, "size", "view");
    setstr(o, "format", "png");
    setnum(o, "quality", 92);
    setnum(o, "dpi", 300);
    setbool(o, "lock", true);
    setnum(o, "w", clamp(app.width * 2., 16, 8192));
    setnum(o, "h", clamp(app.height * 2., 16, 8192));
    setnum(o, "inW", 10);
    setnum(o, "inH", clamp(round(1000 / aspect) / 100, .5, 200));
    setnum(o, "samples", fmax(64, num(options, "ptMaxSamples")));
    setnum(o, "bounces", num(options, "ptBounces"));
    setbool(o, "current", live_samples > 0);
    drop(options);
    wchar_t current[100];
    swprintf(current, COUNT(current), L"Use current preview (%d samples)", live_samples);
    const Setting fields[] = {
        {L"Picture", "format", L"File format", CHOICE, 0, 0, 0, "png=PNG|jpg=JPEG|webp=WebP"},
        {L"Picture", "quality", L"Quality (%)", INTEGER, 92, 10, 100},
        {L"Picture", "size", L"Image size", CHOICE, 0, 0, 0,
         "view=Current view|double=Double view size|view4=Current view 4x|square=Square 2048 x 2048|"
         "hd=HD 1920 x 1080|qhd=QHD 2560 x 1440|4k=4K UHD 3840 x "
         "2160|pixels=Custom pixels|inches=Custom inches"},
        {L"Picture", "w", L"Width (pixels)", INTEGER, 1280, 16, 8192},
        {L"Picture", "h", L"Height (pixels)", INTEGER, 720, 16, 8192},
        {L"Picture", "inW", L"Width (inches)", REAL_VALUE, 10, .5, 200},
        {L"Picture", "inH", L"Height (inches)", REAL_VALUE, 7, .5, 200},
        {L"Picture", "dpi", L"Resolution (DPI)", INTEGER, 300, 36, 1200},
        {L"Picture", "lock", L"Lock aspect ratio", CHECK_BOX, 1},
        {L"Physically Based", "current", current, CHECK_BOX},
        {L"Physically Based", "samples", L"Ray tracing samples", INTEGER, 64, 1, 100000},
        {L"Physically Based", "bounces", L"Light bounces", INTEGER, 6, 1, 20}};
    PictureForm form = {aspect, {num(o, "w"), num(o, "h"), num(o, "inW"), num(o, "inH")}, o, live_samples};
    Inspector ui = {.title = L"Export Picture",
                    .target = o,
                    .fields = fields,
                    .count = traced ? COUNT(fields) : 9,
                    .context = &form,
                    .on_edit = picture_edit};
    while (inspect_settings(&ui)) {
        if (picture_size(o, app.width, app.height))
            return true;
        notice(L"Choose a size from 16 to 8192 pixels per side and up to 16 megapixels.");
    }
    return false;
}
bool export_picture(const wchar_t *path, Json *o, bool traced) {
    if (!picture_size(o, app.width, app.height))
        return false;
    if (!traced)
        return capture_picture(path, (int)num(o, "width"), (int)num(o, "height"), o);
    if (is(o, "size", "view") && flag(o, "current"))
        return save_live_preview(path, o);
    return render_media(path, R_EXPORT, o, NULL);
}
static void export_dialog(void) {
    if (app.view == PLAN_VIEW)
        show_view(ORBIT_VIEW);
    if (app.view == PLAN_VIEW)
        return;
    Json *settings0 = render_options(plan(), app.lens), *o = node(OBJECT);
    bool traced = render_mode(settings0) == R_PBR && !orthographic_view() && !study_running() &&
                  !walk_playing() && !app.mep_xray && !recording_active();
    drop(settings0);
    if (picture_options(o, traced)) {
        wchar_t *path = file_buffer();
        const char *title = text(app.lens, "name");
        if (choose_picture_path(path, o, *title ? title : "3D View", NULL) && !export_picture(path, o, traced))
            notice(L"Could not save the picture. Check the file location and image size.");
        free(path);
    }
    drop(o);
}
void render_checks(HMENU menu) {
    Json *o = render_options(plan(), app.lens);
    int mode = render_mode(o);
    for (int i = 0; i < COUNT(commands); i++) {
        int cmd = commands[i];
        CheckMenuItem(menu, (UINT)cmd, mode == cmd ? MF_CHECKED : MF_UNCHECKED);
        SendMessageW(app.render_bar, TB_CHECKBUTTON, cmd, mode == cmd);
    }
    for (int i = 0; i < COUNT(toggles); i++) {
        int cmd = toggles[i].cmd;
        bool on = flag(o, toggles[i].field);
        CheckMenuItem(menu, (UINT)cmd, on ? MF_CHECKED : MF_UNCHECKED);
        SendMessageW(app.render_bar, TB_CHECKBUTTON, cmd, on);
    }
    const int drags[] = {SUN_MOVE, MOON_MOVE, R_ROTATE};
    for (int i = 0; i < COUNT(drags); i++)
        CheckMenuItem(menu, (UINT)drags[i],
                      app.view > PLAN_VIEW && app.mouse_nav == drags[i] ? MF_CHECKED : MF_UNCHECKED);
    bool can_trace = !orthographic_view();
    CheckMenuItem(menu, R_TRACE, mode == R_PBR ? MF_CHECKED : MF_UNCHECKED);
    CheckMenuItem(menu, R_DEPTH, flag(o, "depthCue") ? MF_CHECKED : MF_UNCHECKED);
    EnableMenuItem(menu, R_TRACE, MF_BYCOMMAND | (can_trace ? MF_ENABLED : MF_GRAYED));
    EnableMenuItem(menu, R_PBR, MF_BYCOMMAND | (can_trace ? MF_ENABLED : MF_GRAYED));
    SendMessageW(app.render_bar, TB_ENABLEBUTTON, R_PBR, can_trace);
    EnableMenuItem(menu, R_DENOISE, MF_BYCOMMAND | (mode == R_PBR ? MF_ENABLED : MF_GRAYED));
    CheckMenuItem(menu, R_SLICE,
                  flag(o, "sliceX") || flag(o, "sliceY") || flag(o, "sliceZ") ? MF_CHECKED : MF_UNCHECKED);
    CheckMenuItem(menu, R_BAR, flag(app.prefs, "renderingBar") ? MF_CHECKED : MF_UNCHECKED);
    CheckMenuItem(menu, SUN_STUDY, study_running() ? MF_CHECKED : MF_UNCHECKED);
    SendMessageW(app.render_bar, TB_CHECKBUTTON, SUN_STUDY, study_running());
    CheckMenuItem(menu, NAV_SHADOW, flag(o, "shadows") ? MF_CHECKED : MF_UNCHECKED);
    CheckMenuItem(menu, NAV_HIDE, flag(o, "hideFacingWalls") ? MF_CHECKED : MF_UNCHECKED);
    SendMessageW(app.camera_bar, TB_CHECKBUTTON, NAV_HIDE, flag(o, "hideFacingWalls"));
    drop(o);
}
bool render_command(int cmd) {
    if (cmd == R_EXPORT) {
        export_dialog();
        return true;
    }
    if (cmd == R_BAR) {
        setbool(app.prefs, "renderingBar", !flag(app.prefs, "renderingBar"));
        preferences_save();
        arrange_windows();
        update_ui();
        return true;
    }
    if (cmd == R_ROTATE || (!(cmd >= R_PBR && cmd <= R_BAR) && cmd != SHADED && cmd != CLAY &&
                            cmd != LINE_MODE && cmd != SUN_ON && cmd != SUN_NIGHT))
        return false;
    if (cmd == R_IMPORT) {
        wchar_t *path =
            select_path(false, NULL,
                        L"Backdrop images\0*.png;*.jpg;*.jpeg;*.webp;*.hdr;*.tif;*.tiff;*.gif;*.bmp\0Radiance "
                        L"panoramas\0*.hdr\0All files\0*.*\0\0");
        if (!path)
            return true;
        Json *patch = node(OBJECT);
        if (render_import(plan(), path, patch)) {
            if (app.view == PLAN_VIEW)
                show_view(ORBIT_VIEW);
            render_change(patch);
            changed(true);
        } else
            notice(L"Could not import the backdrop. Check the image and the 16 MB total backdrop limit.");
        drop(patch);
        free(path);
        return true;
    }
    if (app.view == PLAN_VIEW && cmd != SUN_NIGHT)
        show_view(ORBIT_VIEW);
    if (cmd == R_SLICE) {
        slide_view();
        return true;
    }
    if ((cmd == R_PBR || cmd == R_TRACE) && orthographic_view()) {
        notice(L"Choose a perspective view for ray tracing.");
        return true;
    }
    if (cmd == R_DEPTH || cmd == R_BACKDROP || cmd == R_OPTIONS) {
        render_dialog(cmd);
        return true;
    }
    Json *o = render_options(plan(), app.lens), *patch = node(OBJECT);
    for (int i = 0; i < COUNT(commands); i++)
        if (commands[i] == cmd)
            setstr(patch, "technique", modes[i]);
    if (cmd == R_TRACE)
        setstr(patch, "technique", render_mode(o) == R_PBR ? "standard" : "pbr");
    if (cmd == R_NEXT || cmd == R_PREV) {
        int i = mode_index(text(o, "technique"));
        do {
            i = (i + COUNT(modes) + (cmd == R_NEXT ? 1 : -1)) % COUNT(modes);
        } while (orthographic_view() && commands[i] == R_PBR);
        setstr(patch, "technique", modes[i]);
    }
    for (int i = 0; i < COUNT(toggles); i++)
        if (cmd == toggles[i].cmd) {
            const char *key = toggles[i].field;
            setbool(patch, key, !flag(o, key));
            if (cmd == R_SKY)
                setstr(patch, "backdrop", flag(o, key) ? "color" : "sky");
        }
    render_change(patch);
    drop(o);
    drop(patch);
    return true;
}
