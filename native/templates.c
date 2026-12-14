#include "desktop.h"
#include <ctype.h>

static const wchar_t template_filter[] = L"Open Architect (*.house)\0*.house\0JSON (*.json)\0*.json\0";
static bool metric_unit(const char *u) {
    return SAME(u, "mm") || SAME(u, "cm") || SAME(u, "m");
}
static bool metric_defaults(void) {
    return is(app.prefs, "newPlanUnits", "metric") ||
           (!is(app.prefs, "newPlanUnits", "imperial") && metric_unit(text(app.prefs, "units")));
}
void normalize_plan_units(Json *p) {
    Json *s = settings(p), *display = get(s, "unitDisplay");
    const char *shown = text(display, "units");
    bool metric = is(p, "units", "metric") ||
                  (!is(p, "units", "imperial") && (*shown ? metric_unit(shown) : metric_defaults()));
    setstr(p, "units", metric ? "metric" : "imperial");
    bool legacy = !display && app.prefs && metric_unit(text(app.prefs, "units")) == metric;
    if (!display || display->kind != OBJECT)
        display = put(s, "unitDisplay", node(OBJECT));
    if (legacy) {
        setstr(display, "units", text(app.prefs, "units"));
        setnum(display, "fraction", number(app.prefs, "fraction", 8));
    }
    shown = text(display, "units");
    if (!metric_unit(shown) && !SAME(shown, "ft-in") && !SAME(shown, "in"))
        setstr(display, "units", metric ? "mm" : "ft-in");
    double f = num(display, "fraction");
    if (f != 2 && f != 4 && f != 8 && f != 16 && f != 32)
        setnum(display, "fraction", 8);
    if (get(display, "decimals") && get(display, "decimals")->kind == NUMBER)
        setnum(display, "decimals", clamp(round(num(display, "decimals")), 0, 4));
    else
        put(display, "decimals", node(NIL));
}
void sync_plan_display(void) {
    if (!app.prefs || !plan())
        return;
    Units u = units(plan());
    bool previous = metric_unit(text(app.prefs, "units"));
    if (previous != (u >= MM) && get(app.prefs, "grid") &&
        fabs(num(app.prefs, "grid") - (previous ? 10. / 25.4 : 1)) < 1e-6)
        setnum(app.prefs, "grid", u >= MM ? 10. / 25.4 : 1);
    if (!is(app.prefs, "units", unit_names[u]))
        setstr(app.prefs, "units", unit_names[u]);
    if (num(app.prefs, "fraction") != plan_fraction(plan()))
        setnum(app.prefs, "fraction", plan_fraction(plan()));
}

bool metric_plan(Json *p) {
    return is(p, "units", "metric") || (!is(p, "units", "imperial") && units(p) >= MM);
}
static const char *system_of(Json *p) {
    return metric_plan(p) ? "metric" : "imperial";
}
static const char *default_key(bool metric) {
    return metric ? "defaultMetricTemplate" : "defaultTemplate";
}
static Json *template_by_id(const char *key) {
    Json *built = find_id(get(app.lib.data, "templates"), key);
    return built ? built : find_id(get(app.templates, "items"), key);
}
static Json *default_template(bool metric) {
    Json *t = template_by_id(text(app.prefs, default_key(metric)));
    if (!get(t, "plan") || metric != metric_plan(get(t, "plan")))
        t = template_by_id(metric ? "blank-metric" : "blank");
    return t;
}
void migrate_templates(void) {
    if (!is(app.prefs, "newPlanUnits", "imperial") && !is(app.prefs, "newPlanUnits", "metric"))
        setstr(app.prefs, "newPlanUnits", metric_defaults() ? "metric" : "imperial");
    Json *old = template_by_id(text(app.prefs, "defaultTemplate"));
    if (old && metric_plan(get(old, "plan"))) {
        if (!*text(app.prefs, "defaultMetricTemplate"))
            setstr(app.prefs, "defaultMetricTemplate", id(old));
        setstr(app.prefs, "defaultTemplate", "blank");
    }
    if (get(app.templates, "settings") && get(app.templates, "settings")->kind == OBJECT) {
        const char *key = system_of(app.templates);
        if (!get(app.templates, key)) {
            Json *legacy = node(OBJECT);
            const char *fields[] = {"settings", "wallTypes", "saved"};
            for (int i = 0; i < COUNT(fields); i++)
                if (get(app.templates, fields[i])) {
                    put(legacy, fields[i], copy(get(app.templates, fields[i])));
                    unset(app.templates, fields[i]);
                }
            setstr(legacy, "units", key);
            put(app.templates, key, legacy);
        }
    }
}
static Json *blank(bool metric) {
    return get(find_id(get(app.lib.data, "templates"), metric ? "blank-metric" : "blank"), "plan");
}
Json *template_copy(Json *source, bool defaults_only) {
    if (!source || source->kind != OBJECT)
        return NULL;
    const char *system = system_of(source);
    Json *p = copy(defaults_only ? blank(SAME(system, "metric")) : source);
    if (!p)
        return NULL;
    unset(p, "ifcProjectId");
    prepare_ifc_copies(p, NULL);
    unset(p, "templateInfo");
    setstr(p, "units", system);
    if (!defaults_only)
        return p;
    const char *fields[] = {"settings", "wallTypes", "layerSets", "activeLayerSet", "layers3d"};
    for (int i = 0; i < COUNT(fields); i++) {
        Json *value = get(source, fields[i]);
        if (value && (value->kind != ARRAY || count(value)))
            put(p, fields[i], copy(value));
    }
    if (!find_id(get(p, "layerSets"), text(p, "activeLayerSet")))
        setstr(p, "activeLayerSet", id(at(get(p, "layerSets"), 0)));
    Json *levels = get(source, "levels"), *first = at(levels, 0), *level = at(get(p, "levels"), 0);
    EACH (levels, i)
        if (is(at(levels, i), "kind", "floor")) {
            first = at(levels, i);
            break;
        }
    if (*text(first, "name"))
        setstr(level, "name", text(first, "name"));
    setnum(level, "height", number(first, "height", number(settings(p), "ceilingHeight", 96)));
    setnum(level, "floorThickness", number(first, "floorThickness", number(settings(p), "floorThickness", 12)));
    Json *m = get(source, "materials"), *keep = put(p, "materials", node(OBJECT));
    EACH (m, i) {
        Json *v0 = at(m, i);
        if (v0->key && !strchr(v0->key, ':'))
            put(keep, v0->key, copy(v0));
    }
    return p;
}
static Json *same_name(Json *list, const char *name) {
    if (!name || !*name)
        return NULL;
    wchar_t wanted[1024], candidate[1024];
    wide(wanted, COUNT(wanted), name);
    EACH (list, i) {
        const char *item = text(at(list, i), "name");
        if (!*wanted) {
            if (!_stricmp(item, name))
                return at(list, i);
            continue;
        }
        wide(candidate, COUNT(candidate), item);
        if (*candidate && CompareStringOrdinal(candidate, -1, wanted, -1, TRUE) == CSTR_EQUAL)
            return at(list, i);
    }
    return NULL;
}
static void merge_entries(Json *dest, Json *source, bool layers, Json *names) {
    if (!dest || dest->kind != ARRAY || !source || source->kind != ARRAY || dest == source)
        return;
    EACH (source, i) {
        Json *src = at(source, i);
        const char *key = id(src);
        if (!*key)
            continue;
        Json *entry = names ? same_name(dest, text(src, "name")) : find_id(dest, key);
        if (layers && entry) {
            if (get(src, "overrides"))
                put(entry, "overrides", copy(get(src, "overrides")));
            continue;
        }
        Json *next = copy(src);
        if (entry) {
            setstr(next, "id", id(entry));
            EACH (dest, j)
                if (at(dest, j) == entry) {
                    dest->child[j] = next;
                    drop(entry);
                    break;
                }
        } else {
            if (find_id(dest, key)) {
                char buf[48];
                int suffix = count(dest) + 1;
                do {
                    snprintf(buf, sizeof buf, "%s-%d", layers ? "layer-set" : "wall-type", suffix++);
                } while (find_id(dest, buf));
                setstr(next, "id", buf);
            }
            push(dest, next);
        }
        if (names && !layers)
            setstr(names, key, id(next));
    }
}
static void take_settings(Json *p, Json *src, bool by_name, bool include_settings, bool walls, bool layers) {
    if (!p || !src || src == p)
        return;
    Json *names = by_name ? node(OBJECT) : NULL;
    if (walls)
        merge_entries(ensure(p, "wallTypes", ARRAY), get(src, "wallTypes"), false, names);
    if (layers)
        merge_entries(ensure(p, "layerSets", ARRAY), get(src, "layerSets"), true, names);
    if (include_settings) {
        Json *s = ensure(p, "settings", OBJECT), *incoming = copy(settings(src));
        if (by_name && metric_plan(p) != metric_plan(src))
            unset(incoming, "unitDisplay");
        const char *paths[] = {"exteriorWallType", "interiorWallType", "ponyDefaults.lowerTypeId"};
        for (int i = 0; i < COUNT(paths); i++) {
            const char *old = str(property(incoming, paths[i]));
            if (!*old)
                continue;
            const char *mapped = text(names, old);
            if (*mapped)
                assign_property(incoming, paths[i], string_value(mapped));
            else if (!walls) {
                // A settings-only import must not link to an unrelated type
                // which happens to share the source plan's identifier.
                Json *types = get(p, "wallTypes"), *source = find_id(get(src, "wallTypes"), old);
                Json *match = source ? same_name(types, text(source, "name")) : find_id(types, old);
                assign_property(incoming, paths[i],
                                match ? string_value(id(match)) : copy(property(s, paths[i])));
            }
        }
        merge_fields(s, incoming);
        drop(incoming);
    }
    drop(names);
}
static bool merge_fits(Json *current, Json *incoming, int limit) {
    if (!count(incoming))
        return true;
    if (current && current->kind != ARRAY)
        return false;
    if (count(current) + count(incoming) <= limit)
        return true;
    if (count(current) > limit || count(incoming) > limit)
        return false;
    Json *extra = node(ARRAY);
    EACH (incoming, i) {
        Json *o = at(incoming, i);
        const char *name = text(o, "name");
        if (!*id(o) || same_name(current, name) || same_name(extra, name))
            continue;
        if (count(current) + count(extra) == limit) {
            drop(extra);
            return false;
        }
        setstr(push(extra, node(OBJECT)), "name", name);
    }
    drop(extra);
    return true;
}
bool import_settings(Json *p, Json *src, bool config, bool walls, bool layers) {
    if (!p || !src || p == src ||
        (walls && !merge_fits(get(p, "wallTypes"), get(src, "wallTypes"), MAX_WALL_TYPES)) ||
        (layers && !merge_fits(get(p, "layerSets"), get(src, "layerSets"), MAX_LAYER_SETS)))
        return false;
    take_settings(p, src, true, config, walls, layers);
    return true;
}
void apply_defaults(Json *p, Json *defaults) {
    if (!p || !defaults || p == defaults)
        return;
    take_settings(p, defaults, false, true, true, false);
    if (!count(get(p, "walls"))) {
        Json *levels = get(p, "levels"), *s = settings(p);
        EACH (levels, i) {
            Json *l = at(levels, i);
            if (num(s, "ceilingHeight") > 0)
                setnum(l, "height", num(s, "ceilingHeight"));
            if (num(s, "floorThickness") > 0)
                setnum(l, "floorThickness", num(s, "floorThickness"));
        }
        restack(p);
    }
}
bool reset_plan_settings(Json *p, bool mine) {
    Json *stock = blank(metric_plan(p)), *saved = get(app.templates, system_of(p));
    if (!stock || (mine && !get(saved, "settings")))
        return false;
    Json *s = ensure(p, "settings", OBJECT);
    merge_fields(s, settings(stock));
    if (mine)
        take_settings(p, saved, false, true, true, false);
    return true;
}
// Preferences stages library changes until OK. Keep the original pointer
// until the first write to avoid copying an entire template library on open.
static Json *original_templates;
void template_preferences_begin(void) {
    original_templates = app.templates;
}
static bool store_templates(Json *data) {
    if (!save_bounded_json(original_templates ? L"" : app.templates_path, data, LIMIT)) {
        drop(data);
        return false;
    }
    if (app.templates != original_templates)
        drop(app.templates);
    app.templates = data;
    return true;
}
bool template_preferences_end(bool accept) {
    Json *before = original_templates;
    original_templates = NULL;
    if (before == app.templates)
        return true;
    if (accept && save_bounded_json(app.templates_path, app.templates, LIMIT)) {
        drop(before);
        return true;
    }
    drop(app.templates);
    app.templates = before;
    return !accept;
}
static void timestamp(char iso[32]) {
    SYSTEMTIME t;
    GetSystemTime(&t);
    snprintf(iso, 32, "%04u-%02u-%02uT%02u:%02u:%02u.%03uZ", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute,
             t.wSecond, t.wMilliseconds);
}
static bool store_entry(Json *p, const char *name, const char *description, bool defaults_only, Json *replace) {
    if (!p || !*name || strlen(name) > 1023 || strlen(description) > 4095 ||
        (!replace && count(get(app.templates, "items")) >= 32))
        return false;
    Json *sample = template_copy(p, defaults_only);
    if (!sample)
        return false;
    Json *data = copy(app.templates), *items = ensure(data, "items", ARRAY), *t = node(OBJECT);
    char iso[32], key[64];
    timestamp(iso);
    int i = 1;
    do {
        snprintf(key, sizeof key, "user:%d", i++);
    } while (find_id(items, key));
    setstr(t, "created", iso);
    setstr(t, "id", replace ? id(replace) : key);
    setstr(t, "units", system_of(p));
    setstr(t, "name", name);
    setstr(t, "description", description);
    put(t, "plan", sample);
    Json *previous = replace ? find_id(items, id(replace)) : NULL;
    if (previous) {
        EACH (items, k)
            if (at(items, k) == previous) {
                items->child[k] = t;
                drop(previous);
                break;
            }
    } else
        push(items, t);
    return store_templates(data);
}
bool template_insert(Json *p, const char *name, const char *description, bool defaults_only) {
    return store_entry(p, name, description, defaults_only, NULL);
}
Json *plan_from_template(Json *t, bool use_mine) {
    Json *p = template_copy(get(t, "plan"), false);
    if (p && (is(t, "units", "imperial") || is(t, "units", "metric")))
        setstr(p, "units", text(t, "units"));
    if (p && use_mine)
        apply_defaults(p, get(app.templates, system_of(p)));
    return p;
}

Json *sample_plan(void) {
    Json *p = template_copy(blank(false), false);
    if (!p)
        return NULL;
    Json *l = at(get(p, "levels"), 0), *s = settings(p);
    static const double lines[][4] = {{0, 0, 44, 0},   {44, 0, 44, 32},  {44, 32, 0, 32},  {0, 32, 0, 0},
                                      {24, 0, 24, 32}, {24, 14, 44, 14}, {24, 19, 44, 19}, {34, 19, 34, 32},
                                      {34, 0, 34, 14}, {0, 18, 12, 18}};
    Json *walls[COUNT(lines)];
    for (int i = 0; i < COUNT(lines); i++) {
        const double *a = lines[i];
        Json *w = walls[i] =
            wall_add(p, id(l), v(a[0] * 12, a[1] * 12), v(a[2] * 12, a[3] * 12),
                     num(s, i < 4 ? "exteriorWallThickness" : "interiorWallThickness"), "wall");
        if (!w) {
            drop(p);
            return NULL;
        }
        setstr(w, "typeId", text(s, i < 4 ? "exteriorWallType" : "interiorWallType"));
        setstr(w, "typeAuto", "position");
        if (i < 4) {
            setstr(w, "extSide", "right");
            setbool(w, "reverseLayers", true);
        }
    }
    static const struct {
        int wall;
        double offset, width;
        bool window, reverse, hinge;
    } cuts[] = {{2, 28, 36},
                {2, 38, 60, true},
                {2, 15, 36, true},
                {2, 5, 36, true},
                {0, 6, 48, true},
                {0, 17, 72, true},
                {0, 29, 36, true},
                {0, 39, 36, true},
                {1, 7, 36, true},
                {1, 26, 36, true},
                {3, 23, 48, true},
                {4, 16.5, 32, false, true},
                {5, 5, 30},
                {5, 15, 30, false, false, true},
                {6, 5, 30, false, true},
                {6, 15, 30, false, true, true},
                {9, 8, 32}};
    for (int i = 0; i < COUNT(cuts); i++) {
        Json *o = create(p, "openings", NULL);
        bool window = cuts[i].window;
        setstr(o, "kind", window ? "window" : "door");
        setstr(o, "style", window ? "double-hung" : "hinged");
        setnum(o, "width", cuts[i].width);
        setnum(o, "height", window ? i == 4 ? 38 : 48 : 80);
        setnum(o, "sill", window ? i == 4 ? 42 : 32 : 0);
        if (cuts[i].reverse)
            setbool(o, "swingRight", true);
        if (cuts[i].hinge)
            setbool(o, "hingeAtB", true);
        if (!place_opening(p, walls[cuts[i].wall], o, cuts[i].offset * 12)) {
            drop(p);
            return NULL;
        }
    }
    static const struct {
        double x, y;
        const char *name, *type;
    } rooms[] = {{12, 8, "Great Room", "living"},  {29, 7, "Bedroom 2", "bedroom"},
                 {39, 7, "Bath", "bath"},          {34, 16.5, "Hall", "hall"},
                 {29, 25, "Bedroom 3", "bedroom"}, {39, 25, "Primary Bedroom", "bedroom"}};
    for (int i = 0; i < COUNT(rooms); i++) {
        Json *tag = create(p, "roomTags", id(l));
        setpt(tag, "at", v(rooms[i].x * 12, rooms[i].y * 12));
        setstr(tag, "name", rooms[i].name);
        setstr(tag, "type", rooms[i].type);
    }
    return p;
}
Json *default_plan(void) {
    return plan_from_template(default_template(metric_defaults()),
                              option(get(app.prefs, "templates"), "useMyDefaults", true));
}
bool save_defaults(Json *p) {
    Json *next = copy(app.templates), *d = put(next, system_of(p), node(OBJECT));
    put(d, "settings", copy(settings(p)));
    setstr(d, "units", system_of(p));
    if (count(get(p, "wallTypes")))
        put(d, "wallTypes", copy(get(p, "wallTypes")));
    char iso[32];
    timestamp(iso);
    setstr(d, "saved", iso);
    return store_templates(next);
}
static void template_error(void) {
    notice(L"Could not save the template library. Check the folder permissions and the limits of 32 custom "
           L"templates and 32 MB total.");
}

static void default_choice(Json *t) {
    setstr(app.prefs, default_key(metric_plan(get(t, "plan"))), id(t));
    if (!preferences_save())
        notice(L"The default template changed for this session only. Windows could not save the preference.");
}
static void base_name(const wchar_t *path, char out[1024]) {
    const wchar_t *base = path;
    for (const wchar_t *c = path; *c; c++)
        if (*c == L'/' || *c == L'\\')
            base = c + 1;
    const wchar_t *dot = wcsrchr(base, L'.');
    int n = (int)(dot && dot != base ? dot - base : wcslen(base));
    int end = n ? WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, base, n, out, 1023, NULL, NULL) : 0;
    out[end] = 0;
}
static void simplify_name(char out[1024], const char *in) {
    bool space = false;
    size_t n = 0;
    for (; *in && n < 1022; in++) {
        if (isspace((unsigned char)*in)) {
            space = n > 0;
            continue;
        }
        if (space)
            out[n++] = ' ';
        space = false;
        out[n++] = *in;
    }
    if (((unsigned char)*in & 0xc0) == 0x80) {
        while (n && ((unsigned char)out[n - 1] & 0xc0) == 0x80)
            n--;
        if (n)
            n--;
    }
    while (n && out[n - 1] == ' ')
        n--;
    out[n] = 0;
}
static Json *edit_template(HWND owner, Json *t, bool *open_new) {
    Json *items = get(app.templates, "items"), *draft = node(OBJECT);
    char initial[1024];
    base_name(app.path, initial);
    setstr(draft, "name", t ? text(t, "name") : *initial ? initial : "My Template");
    setstr(draft, "description", text(t, "description"));
    const Setting f[] = {{L"Template", "name", L"Name", LABEL},
                         {L"Template", "description", L"Description", LABEL},
                         {L"Template", "keep", L"Include the drawing", CHECK_BOX},
                         {L"Template", "default",
                          metric_plan(plan()) ? L"Default for metric plans" : L"Default for U.S. plans",
                          CHECK_BOX},
                         {L"Template", "open", L"Start a new plan after saving", CHECK_BOX}};
    Inspector ui = {t ? L"Edit Template" : L"Save as Plan Template", draft, f, t ? 2 : COUNT(f), owner};
    Json *result = NULL;
    if (inspect_settings(&ui)) {
        char name[1024];
        simplify_name(name, text(draft, "name"));
        Json *prior = same_name(items, name);
        if (!*name)
            notice(L"Enter a name for this template.");
        else if (t) {
            if (prior && prior != t)
                notice(L"A template already uses that name.");
            else {
                Json *data = copy(app.templates), *entry = find_id(get(data, "items"), id(t));
                setstr(entry, "name", name);
                setstr(entry, "description", text(draft, "description"));
                if (store_templates(data))
                    result = entry;
                else
                    template_error();
            }
        } else if (!prior || native_prompt(owner, L"Replace the existing template with this name?",
                                           L"Save as Plan Template",
                                           MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2) == IDYES) {
            if (store_entry(plan(), name, text(draft, "description"), !flag(draft, "keep"), prior)) {
                result = same_name(get(app.templates, "items"), name);
                if (flag(draft, "default"))
                    default_choice(result);
                if (open_new)
                    *open_new = flag(draft, "open");
            } else
                template_error();
        }
    }
    drop(draft);
    return result;
}
static void import_options(HWND owner, Json *p) {
    Json *pick = node(OBJECT);
    char h[64], d[64], f[64], system[72];
    plan_length(h, num(settings(p), "ceilingHeight"), p);
    plan_length(d, num(get(settings(p), "door"), "width"), p);
    plan_length(f, num(settings(p), "floorThickness"), p);
    snprintf(system, sizeof system, "%s%s", metric_plan(p) ? "Metric" : "U.S. units",
             metric_plan(p) != metric_plan(plan()) ? ". The current plan keeps its units and display format."
                                                   : "");
    wchar_t types[80], sets[80];
    swprintf(types, COUNT(types), L"Wall types (%d)", count(get(p, "wallTypes")));
    swprintf(sets, COUNT(sets), L"Layer sets (%d)", count(get(p, "layerSets")));
    const Setting fields[] = {
        {L"Import", "_units", L"Source units", READ_FIELD, 0, 0, 0, system},
        {L"Import", "_ceiling", L"Ceiling height", READ_FIELD, 0, 0, 0, h},
        {L"Import", "_floor", L"Floor structure", READ_FIELD, 0, 0, 0, f},
        {L"Import", "_door", L"Door width", READ_FIELD, 0, 0, 0, d},
        {L"Import", "settings", L"Default settings", CHECK_BOX, 1},
        {L"Import", "walls", types, CHECK_BOX, 1},
        {L"Import", "layers", sets, CHECK_BOX},
        {L"Import", "_replace", L"Matching names", READ_FIELD, 0, 0, 0, "Replace definitions and keep links."},
        {L"Import", "_history", L"Undo", READ_FIELD, 0, 0, 0, "Layer sets stay in place after Undo."}};
    Inspector ui = {L"Import Settings", pick, fields, COUNT(fields), owner};
    if (inspect_settings(&ui)) {
        bool config = option(pick, "settings", true), walls = option(pick, "walls", true),
             layers = flag(pick, "layers");
        if (config || walls || layers) {
            if (import_settings(plan(), p, config, walls, layers))
                changed(true);
            else
                notice(L"Import would exceed 256 wall types or 999 saved views. No settings were changed.");
        }
    }
    drop(pick);
}
static bool confirm_save_defaults(HWND owner, Json *p, bool import) {
    wchar_t prompt[512], date[32], height[64], depth[64];
    Json *mine = get(app.templates, system_of(p));
    char value[64];
    plan_length(value, num(settings(p), "ceilingHeight"), p);
    wide(height, 64, value);
    plan_length(value, num(settings(p), "floorThickness"), p);
    wide(depth, 64, value);
    wide(date, COUNT(date), text(mine, "saved"));
    date[10] = 0;
    swprintf(prompt, COUNT(prompt),
             L"%ls My Defaults for %ls plans%ls%ls?\n\nCeiling height %ls\nFloor structure %ls\n%d wall types, "
             L"location and plan settings",
             mine     ? L"Replace"
             : import ? L"Import"
                      : L"Save",
             metric_plan(p) ? L"metric" : L"U.S.", *date ? L" saved on " : L"", date, height, depth,
             count(get(p, "wallTypes")));
    if (native_prompt(owner, prompt, import ? L"Import My Defaults" : L"Save My Defaults",
                      MB_OKCANCEL | MB_ICONQUESTION) != IDOK)
        return false;
    if (save_defaults(p))
        return true;
    template_error();
    return false;
}
enum { IMPORT_TEMPLATE, IMPORT_MINE, IMPORT_SETTINGS_FILE, IMPORT_US, IMPORT_METRIC };
static Json *read_template(HWND owner, int mode) {
    wchar_t *path = select_path(false, L"house", template_filter);
    if (!path)
        return NULL;
    Document d = {0};
    Json *p = read_plan(path), *info = get(p, "templateInfo");
    char base[1024];
    base_name(path, base);
    free(path);
    if (is(info, "units", "metric") || is(info, "units", "imperial"))
        setstr(p, "units", text(info, "units"));
    if (!load_doc(&d, p)) {
        notice(L"Choose a valid Open Architect plan or template.");
        return NULL;
    }
    Json *added = NULL;
    if ((mode == IMPORT_METRIC || mode == IMPORT_US) && metric_plan(p) != (mode == IMPORT_METRIC)) {
        native_prompt(owner,
                      mode == IMPORT_METRIC ? L"Choose a metric template for metric plans."
                                            : L"Choose a U.S. template for U.S. plans.",
                      L"Plan Templates", MB_OK | MB_ICONINFORMATION);
    } else if (mode == IMPORT_SETTINGS_FILE)
        import_options(owner, p);
    else if (mode == IMPORT_MINE)
        confirm_save_defaults(owner, p, true);
    else {
        char name[1024], candidate[1100];
        simplify_name(name, *text(info, "name") ? text(info, "name") : base);
        if (!*name)
            strcpy(name, "Imported Template");
        strcpy(candidate, name);
        Json *items = get(app.templates, "items");
        Json *twin = mode == IMPORT_TEMPLATE ? NULL : same_name(items, candidate);
        if (twin && (flag(twin, "defaultsOnly") || metric_plan(get(twin, "plan")) != metric_plan(p)))
            twin = NULL;
        if (twin && native_prompt(owner, L"Replace the existing template of this name with the selected file?",
                                  L"Plan Templates", MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION) != IDYES) {
            release_doc(&d);
            return NULL;
        }
        for (int i = 2; !twin && same_name(items, candidate); i++) {
            char suffix[24];
            snprintf(suffix, sizeof suffix, " (%d)", i);
            size_t keep = 1023 - strlen(suffix);
            if (strlen(name) > keep) {
                while (keep && ((unsigned char)name[keep] & 0xc0) == 0x80)
                    keep--;
                name[keep] = 0;
            }
            snprintf(candidate, sizeof candidate, "%s%s", name, suffix);
        }
        if (store_entry(p, candidate, text(info, "description"), false, twin)) {
            added = same_name(get(app.templates, "items"), candidate);
        } else
            template_error();
    }
    release_doc(&d);
    return added;
}
Json *template_file(Json *t, bool defaults) {
    Json *source = get(t, "plan");
    Json *p = template_copy(source, defaults);
    if (!p)
        return NULL;
    Json *info = put(p, "templateInfo", node(OBJECT));
    setstr(info, "kind", defaults ? "defaults" : "template");
    setstr(info, "units", system_of(p));
    setstr(info, "name", text(t, "name"));
    setstr(info, "description", text(t, "description"));
    char iso[32];
    timestamp(iso);
    setstr(info, "created", *text(t, "created") ? text(t, "created") : iso);
    return p;
}
static void export_template(Json *t, bool defaults) {
    wchar_t *path = file_buffer();
    export_filename(path, text(t, "name"), "", L".house");
    if (select_file(path, true, L"house", template_filter)) {
        if (!plan_target(path) || !_wcsicmp(path, app.path))
            notice(L"Choose a separate .house file for the template.");
        else {
            Json *file = template_file(t, defaults);
            if (!file || !save_bounded_json(path, file, LIMIT))
                notice(L"The file could not be written.");
            drop(file);
        }
    }
    free(path);
}
static void export_defaults(bool saved, bool metric) {
    Json *t = node(OBJECT);
    Json *source = saved ? copy(blank(metric)) : copy(plan());
    if (saved) {
        Json *mine = get(app.templates, metric ? "metric" : "imperial");
        if (!mine) {
            drop(source);
            drop(t);
            return;
        }
        put(source, "settings", copy(settings(mine)));
        if (get(mine, "wallTypes"))
            put(source, "wallTypes", copy(get(mine, "wallTypes")));
        setstr(t, "created", text(mine, "saved"));
        setstr(t, "name", metric ? "My Defaults (Metric)" : "My Defaults (U.S.)");
    } else
        setstr(t, "name", "Current Plan Defaults");
    put(t, "plan", source);
    export_template(t, true);
    drop(t);
}
typedef struct {
    Json *plan, *main, *site;
    Faces rooms;
    Bounds area;
    V (*corners)[4];
    int floors;
    double living, garage;
} TemplatePreview;
static bool floor_wall(Json *w, Json *l) {
    return l && is(w, "levelId", id(l)) && !flag(w, "foundationAuto") && !is(w, "kind", "foundation");
}
static double plant_radius(Json *o, Json *site) {
    if (!site || !is(o, "levelId", id(site)) ||
        !get(get(get(app.lib.data, "items"), text(o, "catalogId")), "plant"))
        return 0;
    return fmax(num(o, "width"), num(o, "depth")) / 2;
}
static const char *const site_groups[] = {"terrain", "paved", "propertyLines", "fences"};
static Json *preview_path(Json *p, int group, int i) {
    if (group == 0)
        return copy(get(get(p, "terrain"), "perimeter"));
    Json *obj = at(get(p, site_groups[group]), i);
    return group == 1 ? site_polygon(obj) : site_path(obj, flag(obj, "closed"));
}
static void preview_template(TemplatePreview *v0, Json *p) {
    free_faces(&v0->rooms);
    free(v0->corners);
    *v0 = (TemplatePreview){.plan = p};
    Json *levels = get(p, "levels"), *walls = get(p, "walls");
    EACH (levels, i) {
        Json *l = at(levels, i);
        if (!v0->site || (is(l, "kind", "floor") && !is(v0->site, "kind", "floor")))
            v0->site = l;
        bool found = false;
        EACH (walls, j)
            if (floor_wall(at(walls, j), l)) {
                found = true;
                break;
            }
        if (!found)
            continue;
        v0->floors++;
        Faces f = detect(p, id(l));
        for (int k = 0; k < f.n; k++) {
            Json *tag = f.room[k].tag;
            const char *kind = room_kind(app.lib, p, tag);
            if (SAME(kind, "open-below"))
                continue;
            if (room_living(p, &f, k, l))
                v0->living += f.room[k].standard_area;
            else if (SAME(kind, "garage"))
                v0->garage += f.room[k].standard_area;
        }
        if (!v0->main || (is(l, "kind", "floor") && !is(v0->main, "kind", "floor"))) {
            free_faces(&v0->rooms);
            v0->rooms = f;
            v0->main = l;
        } else
            free_faces(&f);
    }
    if (count(walls))
        v0->corners = resize(NULL, (size_t)count(walls) * sizeof *v0->corners);
    EACH (walls, i) {
        Json *w = at(walls, i);
        if (!floor_wall(w, v0->main))
            continue;
        V *q = v0->corners[i];
        outline(walls, w, q);
        for (int k = 0; k < 4; k++)
            include(&v0->area, q[k]);
    }
    for (int k = 0; k < COUNT(site_groups); k++) {
        int n = k ? count(get(p, site_groups[k])) : 1;
        for (int i = 0; i < n; i++) {
            Json *path = preview_path(p, k, i);
            EACH (path, j)
                include(&v0->area, xy(at(path, j)));
            drop(path);
        }
    }
    Json *objects = get(p, "objects");
    EACH (objects, i) {
        Json *o = at(objects, i);
        double radius = plant_radius(o, v0->site);
        if (radius > 0) {
            include(&v0->area, sub(xy(o), v(radius, radius)));
            include(&v0->area, add(xy(o), v(radius, radius)));
        }
    }
}

typedef struct {
    HDC dc;
    V origin, center;
    double zoom;
} Thumbnail;
static POINT thumb_pixel(Thumbnail t, V p) {
    V q = add(t.center, mul(sub(p, t.origin), t.zoom));
    return (POINT){(LONG)round(clamp(q.x, -100000, 100000)), (LONG)round(clamp(q.y, -100000, 100000))};
}
static void thumb_shape(Thumbnail t, const V *points, Json *path, int n, COLORREF color, bool line,
                        bool closed) {
    if (n < 2)
        return;
    POINT local[8], *q = n <= 7 ? local : resize(NULL, ((size_t)n + 1) * sizeof(POINT));
    for (int i = 0; i < n; i++)
        q[i] = thumb_pixel(t, points ? points[i] : xy(at(path, i)));
    SetDCPenColor(t.dc, color);
    SetDCBrushColor(t.dc, color);
    if (line) {
        q[n] = q[0];
        Polyline(t.dc, q, n + (int)closed);
    } else
        Polygon(t.dc, q, n);
    if (q != local)
        free(q);
}
static void paint_template(HDC dc, RECT r, TemplatePreview *v0) {
    int saved = SaveDC(dc), width = r.right - r.left, height = r.bottom - r.top;
    if (!saved)
        return;
    IntersectClipRect(dc, r.left, r.top, r.right, r.bottom);
    SelectObject(dc, GetStockObject(DC_BRUSH));
    SelectObject(dc, GetStockObject(DC_PEN));
    COLORREF paper = RGB(252, 251, 248);
    SetDCBrushColor(dc, paper);
    FillRect(dc, &r, (HBRUSH)GetStockObject(DC_BRUSH));
    Bounds b = v0->area;
    Json *p = v0->plan;
    if (!b.valid || width <= 0 || height <= 0) {
        SetDCPenColor(dc, RGB(231, 227, 218));
        for (int i = r.left + 12; i < r.right; i += 12) {
            MoveToEx(dc, i, r.top, NULL);
            LineTo(dc, i, r.bottom);
        }
        for (int i = r.top + 12; i < r.bottom; i += 12) {
            MoveToEx(dc, r.left, i, NULL);
            LineTo(dc, r.right, i);
        }
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, RGB(76, 73, 68));
        DrawTextW(dc, p ? metric_plan(p) ? L"Empty metric plan" : L"Empty U.S. plan" : L"No preview", -1, &r,
                  DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        RestoreDC(dc, saved);
        return;
    }
    V extent = sub(b.hi, b.lo);
    Thumbnail t = {dc, mul(add(b.lo, b.hi), .5), v((r.left + r.right) * .5, (r.top + r.bottom) * .5),
                   fmin(width / fmax(1, extent.x), height / fmax(1, extent.y)) * .86};
    const COLORREF site[] = {RGB(230, 239, 220), RGB(217, 214, 207), RGB(176, 80, 60), RGB(138, 122, 98)};
    for (int k = 0; k < COUNT(site_groups); k++) {
        Json *objects = get(p, site_groups[k]);
        int n = k ? count(objects) : 1;
        HPEN dash = k == 2 ? CreatePen(PS_DASHDOT, 1, site[k]) : NULL;
        if (dash) {
            SelectObject(dc, dash);
            SetBkMode(dc, TRANSPARENT);
        }
        for (int i = 0; i < n; i++) {
            Json *path = preview_path(p, k, i);
            thumb_shape(t, NULL, path, count(path), site[k], k >= 2, flag(at(objects, i), "closed"));
            drop(path);
        }
        if (dash) {
            SelectObject(dc, GetStockObject(DC_PEN));
            DeleteObject(dash);
        }
    }
    for (int i = 0; i < v0->rooms.n; i++) {
        Room *room = &v0->rooms.room[i];
        thumb_shape(t, room->p, NULL, room->n, RGB(241, 233, 218), false, true);
    }
    Json *walls = get(p, "walls"), *ops = get(p, "openings");
    EACH (walls, i) {
        Json *w = at(walls, i);
        if (floor_wall(w, v0->main) && !is(w, "kind", "divider") && !is(w, "kind", "railing") &&
            !is(w, "kind", "deck-railing"))
            thumb_shape(t, v0->corners[i], NULL, 4, RGB(52, 50, 45), false, true);
    }
    EACH (ops, i) {
        Json *op = at(ops, i), *w = host(p, op);
        if (!floor_wall(w, v0->main))
            continue;
        double x = num(op, "offset"), width0 = num(op, "width") / 2;
        V q[4];
        section_corners(p, w, WALL_UPPER, x - width0, x + width0, q);
        thumb_shape(t, q, NULL, 4, is(op, "kind", "window") ? RGB(169, 212, 239) : paper, false, true);
    }
    Json *objects = get(p, "objects");
    SetDCPenColor(dc, RGB(79, 125, 58));
    SetDCBrushColor(dc, RGB(127, 174, 99));
    EACH (objects, i) {
        Json *o = at(objects, i);
        double radius = plant_radius(o, v0->site);
        if (radius <= 0)
            continue;
        int k = (int)round(clamp(radius * t.zoom, 2, 100000));
        POINT at0 = thumb_pixel(t, xy(o));
        Ellipse(dc, at0.x - k, at0.y - k, at0.x + k, at0.y + k);
    }
    RestoreDC(dc, saved);
}

static void forget_defaults(HWND h, bool metric) {
    if (native_prompt(h, L"Forget saved defaults for this unit system?", L"My Defaults",
                      MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2) != IDYES)
        return;
    Json *next = copy(app.templates);
    unset(next, metric ? "metric" : "imperial");
    if (!store_templates(next))
        template_error();
}
void template_preferences_edit(HWND h, Json *changes, Json *lists[2]) {
    const char *action = flag(changes, "_browseUS") ? "US" : flag(changes, "_browseMetric") ? "metric" : "";
    if (*action) {
        bool metric = SAME(action, "metric");
        Json *added = read_template(h, metric ? IMPORT_METRIC : IMPORT_US);
        if (added) {
            const char *key = default_key(metric);
            Json *list = lists[metric];
            if (!find_id(list, id(added)))
                setstr(list_row(list, text(added, "name"), NULL), "id", id(added));
            setstr(changes, key, id(added));
            refresh_inspector_field(h, key);
        }
    }
    bool metric = is(get(changes, "newPlanUnits") ? changes : app.prefs, "newPlanUnits", "metric");
    const char *key = metric ? "metric" : "imperial";
    if (flag(changes, "_importMine"))
        read_template(h, IMPORT_MINE);
    if (get(app.templates, key)) {
        if (flag(changes, "_exportMine"))
            export_defaults(true, metric);
        if (flag(changes, "_forgetMine"))
            forget_defaults(h, metric);
    }
    Json *mine = get(app.templates, key);
    char info[144];
    format_utf8(info, sizeof info, "%s plans (%s%.10s)", metric ? "Metric" : "U.S.",
                mine ? "saved " : "none saved", text(mine, "saved"));
    setstr(changes, "_savedDefaults", info);
    refresh_inspector_field(h, "_savedDefaults");
    enable_inspector_field(h, "_exportMine", mine != NULL);
    enable_inspector_field(h, "_forgetMine", mine != NULL);
}
static void manage_defaults(HWND h, bool metric) {
    const char *key = metric ? "metric" : "imperial";
    Json *mine = get(app.templates, key), *rows = node(ARRAY);
    list_row(rows, "Save current settings as My Defaults...",
             metric_plan(plan()) ? "Save the open metric plan's settings and wall types."
                                 : "Save the open U.S. plan's settings and wall types.");
    list_row(rows, "Import My Defaults...", "Read a plan or defaults file from another computer.");
    list_row(rows, "Export current settings...",
             metric_plan(plan()) ? "Save the metric settings without the drawing."
                                 : "Save the U.S. settings without the drawing.");
    list_row(rows, "Reset plan to factory settings...",
             "Keep the drawing and restore the original settings for this plan's units.");
    if (mine) {
        list_row(rows, "Export My Defaults...", text(mine, "saved"));
        list_row(rows, "Forget My Defaults...", text(mine, "saved"));
        if (metric_plan(plan()) == metric)
            list_row(rows, "Apply My Defaults to this plan",
                     "Keep the current drawing. Undo restores the previous settings.");
    }
    int choice = choose_item(h, metric ? L"My Defaults (Metric)" : L"My Defaults (U.S.)", rows, 0, L"Continue");
    drop(rows);
    if (choice == 0)
        confirm_save_defaults(h, plan(), false);
    else if (choice == 1)
        read_template(h, IMPORT_MINE);
    else if (choice == 2)
        export_defaults(false, metric);
    else if (choice == 3 &&
             native_prompt(
                 h, L"Restore factory defaults for this plan's units? Existing objects will stay in the plan.",
                 L"Default Settings", MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2) == IDYES)
        changed(reset_plan_settings(plan(), false));
    else if (choice == 4)
        export_defaults(true, metric);
    else if (choice == 5)
        forget_defaults(h, metric);
    else if (choice == 6 && reset_plan_settings(plan(), true))
        changed(true);
}
typedef struct {
    DialogLayout layout;
    TemplatePreview preview;
    Document drawing;
    Json *result;
    bool use_mine, make_default;
} TemplateDialog;
static Json *template_at(int i) {
    Json *built = get(app.lib.data, "templates");
    return i < count(built) ? at(built, i) : at(get(app.templates, "items"), i - count(built));
}
static Json *selected_template(HWND h) {
    int i = (int)SendDlgItemMessageW(h, 11, LB_GETCURSEL, 0, 0);
    return i < 0 ? NULL : template_at((int)SendDlgItemMessageW(h, 11, LB_GETITEMDATA, i, 0));
}
static void template_options(HWND h, TemplateDialog *d) {
    Json *t = selected_template(h), *p = d->preview.plan;
    bool user = t && find_id(get(app.templates, "items"), id(t)) == t;
    bool metric = p && metric_plan(p), is_default = t && t == default_template(metric);
    Json *mine = p ? get(app.templates, system_of(p)) : NULL;
    wchar_t hint[160], date[32];
    wide(date, COUNT(date), text(mine, "saved"));
    date[10] = 0;
    swprintf(hint, COUNT(hint), L"Start with My Defaults%ls%ls",
             mine ? *date ? L" saved on " : L"" : L" (none saved for these units)", date);
    SetDlgItemTextW(h, 20, hint);
    swprintf(hint, COUNT(hint),
             is_default ? L"Default template for new %ls plans" : L"Set as default for new %ls plans",
             metric ? L"metric" : L"U.S.");
    SetDlgItemTextW(h, 21, hint);
    CheckDlgButton(h, 20, d->use_mine && mine ? BST_CHECKED : BST_UNCHECKED);
    CheckDlgButton(h, 21, d->make_default || is_default ? BST_CHECKED : BST_UNCHECKED);
    EnableWindow(GetDlgItem(h, 20), mine != NULL);
    EnableWindow(GetDlgItem(h, 21), p && !is_default);
    EnableWindow(GetDlgItem(h, 16), p != NULL);
    EnableWindow(GetDlgItem(h, 17), user);
    EnableWindow(GetDlgItem(h, 19), user);
    EnableWindow(GetDlgItem(h, 23), p != NULL);
    EnableWindow(GetDlgItem(h, IDOK), p != NULL);
}
static void refresh_template(HWND h, TemplateDialog *d) {
    Json *t = selected_template(h);
    preview_template(&d->preview, NULL);
    release_doc(&d->drawing);
    bool ok = t && load_doc(&d->drawing, plan_from_template(t, d->use_mine));
    Json *p = ok ? d->drawing.plan : NULL;
    if (p)
        preview_template(&d->preview, p);
    template_options(h, d);
    wchar_t label[1024], description[4096];
    if (!p)
        wcscpy(label, t ? L"This template could not be read." : L"No templates in this group.");
    else {
        char living[64], garage[64], height[64], detail[512];
        format_area(living, d->preview.living, units(p));
        format_area(garage, d->preview.garage, units(p));
        plan_length(height, num(settings(p), "ceilingHeight"), p);
        snprintf(detail, sizeof detail,
                 "%s   |   %d %s   |   %d walls   |   %s ceilings\nLiving %s     Garage %s",
                 metric_plan(p) ? "Metric" : "U.S. units", d->preview.floors,
                 d->preview.floors == 1 ? "floor" : "floors", count(get(p, "walls")), height, living, garage);
        wide(label, COUNT(label), detail);
    }
    wide(description, COUNT(description), text(t, "description"));
    SetDlgItemTextW(h, 13, label);
    SetDlgItemTextW(h, 14, description);
    InvalidateRect(GetDlgItem(h, 12), NULL, FALSE);
}
static void select_template(HWND h, TemplateDialog *d) {
    d->make_default = false;
    refresh_template(h, d);
}
static void template_list(HWND h, TemplateDialog *d, Json *selected0) {
    Json *built = get(app.lib.data, "templates"), *items = get(app.templates, "items");
    int filter = (int)SendDlgItemMessageW(h, 10, CB_GETCURSEL, 0, 0), first = 0;
    SendDlgItemMessageW(h, 11, WM_SETREDRAW, FALSE, 0);
    SendDlgItemMessageW(h, 11, LB_RESETCONTENT, 0, 0);
    for (int i = 0; i < count(built) + count(items); i++) {
        Json *t = template_at(i), *p = get(t, "plan");
        bool metric = metric_plan(p), user = i >= count(built);
        if ((filter == 1 && metric) || (filter == 2 && !metric) || (filter == 3 && !user))
            continue;
        wchar_t name[1024], label[1100];
        wide(name, COUNT(name), text(t, "name"));
        swprintf(label, COUNT(label), L"%ls%ls%ls", *name ? name : L"Unnamed template",
                 user ? L"  (mine)" : L"", t == default_template(metric) ? L"  *" : L"");
        int j = (int)SendDlgItemMessageW(h, 11, LB_ADDSTRING, 0, (LPARAM)label);
        if (j >= 0) {
            SendDlgItemMessageW(h, 11, LB_SETITEMDATA, j, i);
            if (t == selected0)
                first = j;
        }
    }
    SendDlgItemMessageW(h, 11, LB_SETCURSEL, first, 0);
    SendDlgItemMessageW(h, 11, WM_SETREDRAW, TRUE, 0);
    InvalidateRect(GetDlgItem(h, 11), NULL, TRUE);
    select_template(h, d);
}
static INT_PTR CALLBACK template_proc(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    TemplateDialog *d = (TemplateDialog *)GetWindowLongPtrW(h, DWLP_USER);
    if (msg == WM_INITDIALOG) {
        static const DialogAnchor anchors[] = {{11, GROW_Y},
                                               {12, GROW_X | GROW_Y},
                                               {13, GROW_X | MOVE_Y},
                                               {14, GROW_X | MOVE_Y},
                                               {15, MOVE_Y},
                                               {16, MOVE_Y},
                                               {17, MOVE_Y},
                                               {18, MOVE_Y},
                                               {19, MOVE_Y},
                                               {20, GROW_X | MOVE_Y},
                                               {21, GROW_X | MOVE_Y},
                                               {22, MOVE_Y},
                                               {23, MOVE_Y},
                                               {IDOK, MOVE_X | MOVE_Y},
                                               {IDCANCEL, MOVE_X | MOVE_Y}};
        const wchar_t *groups[] = {L"All templates", L"U.S. units", L"Metric units", L"My templates"};
        d = (TemplateDialog *)lp;
        SetWindowLongPtrW(h, DWLP_USER, lp);
        init_dialog_layout(h, &d->layout, anchors, COUNT(anchors));
        for (int i = 0; i < COUNT(groups); i++)
            SendDlgItemMessageW(h, 10, CB_ADDSTRING, 0, (LPARAM)groups[i]);
        SendDlgItemMessageW(h, 10, CB_SETCURSEL, 0, 0);
        template_list(h, d, default_template(metric_defaults()));
        SetFocus(GetDlgItem(h, 11));
        return FALSE;
    }
    if (!d)
        return FALSE;
    if (size_dialog(h, &d->layout, msg, wp, lp))
        return TRUE;
    if (msg == WM_DRAWITEM && wp == 12) {
        DRAWITEMSTRUCT *di = (DRAWITEMSTRUCT *)lp;
        paint_template(di->hDC, di->rcItem, &d->preview);
        return TRUE;
    }
    if (msg != WM_COMMAND)
        return FALSE;
    int control = LOWORD(wp), event = HIWORD(wp);
    Json *t = selected_template(h);
    if (control == IDCANCEL)
        EndDialog(h, IDCANCEL);
    else if (control == 10 && event == CBN_SELCHANGE)
        template_list(h, d, t);
    else if (control == 11 && event == LBN_SELCHANGE)
        select_template(h, d);
    else if (control == 20) {
        d->use_mine = IsDlgButtonChecked(h, 20) == BST_CHECKED;
        refresh_template(h, d);
    } else if (control == 21)
        d->make_default = IsDlgButtonChecked(h, 21) == BST_CHECKED;
    else if ((control == IDOK || (control == 11 && event == LBN_DBLCLK)) && d->preview.plan && t) {
        d->result = t;
        EndDialog(h, IDOK);
    } else if (control == 15 || control == 17 || control == 18) {
        bool start = false;
        Json *added = control == 15 ? read_template(h, IMPORT_TEMPLATE)
                                    : edit_template(h, control == 17 ? t : NULL, &start);
        if (added) {
            if (start) {
                d->result = added;
                d->use_mine = d->make_default = false;
                EndDialog(h, IDOK);
            } else {
                if (control != 17)
                    SendDlgItemMessageW(h, 10, CB_SETCURSEL, 0, 0);
                template_list(h, d, added);
            }
        }
    } else if (control == 16 && t)
        export_template(t, false);
    else if (control == 19 && t && find_id(get(app.templates, "items"), id(t)) == t) {
        if (native_prompt(h, L"Delete this template from the local library?", L"Plan Templates",
                          MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2) == IDYES) {
            const char *key = default_key(metric_plan(get(t, "plan")));
            bool current = is(app.prefs, key, id(t));
            Json *data = copy(app.templates), *items = get(data, "items");
            EACH (items, i)
                if (is(at(items, i), "id", id(t))) {
                    remove_at(items, i);
                    break;
                }
            if (!store_templates(data))
                template_error();
            else {
                if (current) {
                    unset(app.prefs, key);
                    preferences_save();
                }
                template_list(h, d, default_template(metric_defaults()));
            }
        }
    } else if (control == 22) {
        bool metric = t ? metric_plan(get(t, "plan")) : metric_defaults();
        manage_defaults(h, metric);
        refresh_template(h, d);
    } else if (control == 23 && d->preview.plan && t) {
        // Import always reads the template itself. My Defaults applies to new plans only.
        if (d->use_mine && get(app.templates, system_of(d->preview.plan))) {
            Document original = {0};
            if (load_doc(&original, plan_from_template(t, false)))
                import_options(h, original.plan);
            release_doc(&original);
        } else
            import_options(h, d->preview.plan);
    } else
        return FALSE;
    return TRUE;
}
static void templates(void) {
    TemplateDialog d = {.use_mine = option(get(app.prefs, "templates"), "useMyDefaults", true)};
    INT_PTR result = native_dialog(app.instance, MAKEINTRESOURCEW(219), app.main, template_proc, (LPARAM)&d);
    preview_template(&d.preview, NULL);
    release_doc(&d.drawing);
    if (result == IDOK && d.result) {
        if (install_plan(plan_from_template(d.result, d.use_mine), L"", false) && d.make_default)
            default_choice(d.result);
    }
}
void template_command(int cmd) {
    switch (cmd) {
    case USER_TEMPLATES:
        templates();
        break;
    case SAVE_TEMPLATE: {
        bool start = false;
        Json *t = edit_template(app.main, NULL, &start);
        if (t && start)
            install_plan(plan_from_template(t, false), L"", false);
    } break;
    case SAVE_DEFAULTS:
        confirm_save_defaults(app.main, plan(), false);
        break;
    case IMPORT_DEFAULTS:
        read_template(app.main, IMPORT_SETTINGS_FILE);
        break;
    }
}
