#include "desktop.h"

// Visit exactly the same specification providers used by a single-object dialog.
// The visit is synchronous. It never runs a modal message loop or writes history.
typedef struct {
    Json *fields, *changes, *materials;
    bool first, visited, applied, failed;
} Visit;
static Visit *active;

bool visiting_specs(void) {
    return active != NULL;
}
// Batch visits are synchronous. All objects see the same material catalog,
// with an optional first-class choice for clearing a particular override.
Json *finish_choices(const char *label, const char *value) {
    Json *cache = active ? active->materials : NULL;
    const char *key = label ? label : "";
    Json *list = get(cache, key);
    if (!list) {
        list = material_list();
        if (label)
            setstr(list_row(list, label, NULL), "id", value);
        if (cache)
            put(cache, key, list);
    }
    return list;
}
void release_finish_choices(Json *list) {
    if (!active || !active->materials)
        drop(list);
}
// Share finish controls across dialogs and the properties panel. Keep the
// plan's surface overrides separate from the editable object and its defaults.
bool inspect_finishes(Inspector *ui, Json *owner) {
    Inspector dialog = *ui;
    Setting *fields = resize(NULL, (size_t)ui->count * sizeof(*fields));
    memcpy(fields, ui->fields, (size_t)ui->count * sizeof(*fields));
    dialog.fields = fields;
    Json *mats = finish_choices("Use default material", "");
    Json *draft = ui->target, *finish = put(draft, "_finish", node(OBJECT));
    for (int i = 0; i < ui->count; i++) {
        Setting *f = fields + i;
        if (f->type != CHOICE || strncmp(f->path, "_finish.", 8))
            continue;
        f->items = mats;
        const char *slot = f->path + 8;
        setstr(finish, slot, surface_override(plan(), owner, slot));
    }
    bool ok = inspect_settings(&dialog);
    if (ok) {
        EACH (finish, i) {
            Json *it = at(finish, i);
            const char *name = flag(draft, "_clear") ? "" : str(it);
            if (SAME(name, surface_override(plan(), owner, it->key)))
                continue;
            if ((*name && !catalog_install(plan(), catalog_material(plan(), name))) ||
                !assign_surface(plan(), owner, it->key, name)) {
                ok = false;
                changed(false);
                break;
            }
        }
    }
    unset(draft, "_finish");
    unset(draft, "_clear");
    release_finish_choices(mats);
    free(fields);
    return ok;
}
bool spec_result(bool ok) {
    if (!active)
        return false;
    active->applied = true;
    if (!ok)
        active->failed = true;
    return true;
}

static void store_string(Json *o, const char *key, const wchar_t *s) {
    char buf[1024];
    if (WideCharToMultiByte(CP_UTF8, 0, s, -1, buf, sizeof buf, NULL, NULL))
        setstr(o, key, buf);
}

static Json *effective(Inspector *ui, const Setting *f) {
    Json *v0 = property(ui->target, f->path);
    if (!v0)
        v0 = property(ui->defaults, f->path);
    if (v0)
        return copy(v0);
    if (f->type == LABEL || f->type == HEX_COLOR)
        return string_value(f->options ? f->options : "");
    if (f->type == CHOICE) {
        if (f->items && f->options)
            return string_value(f->options);
        char key[512];
        wchar_t label[256];
        return string_value(field_choice(f, (int)f->initial, key, sizeof key, label) ? key : "");
    }
    Json *result = node(f->type == CHECK_BOX ? J_BOOL : NUMBER);
    result->number = f->initial;
    return result;
}
static bool different(Json *a, Json *b) {
    return !a || !b || a->kind != b->kind || !SAME(str(a), str(b)) || fabs(a->number - b->number) > 1e-8;
}
static bool shareable(const Setting *f) {
    // These controls start secondary editors or switch the active tool.
    const char *actions[] = {"_editBody", "wire", "saveDefault", "_roomMoldings", "_roomCovers"};
    if (f->type == READ_FIELD || f->type == ACTION_FIELD)
        return false;
    for (int k = 0; k < COUNT(actions); k++)
        if (SAME(f->path, actions[k]))
            return false;
    return true;
}
static Json *choices(const Setting *f) {
    Json *items = node(ARRAY);
    wchar_t label[256];
    char key[512];
    for (int i = 0; i < 4096 && field_choice(f, i, key, sizeof key, label); i++) {
        Json *it = push(items, node(OBJECT));
        setstr(it, "id", key);
        store_string(it, "label", label);
    }
    return items;
}
static void collect_first(Inspector *ui) {
    for (int i = 0; i < ui->count; i++) {
        const Setting *f = ui->fields + i;
        if (!shareable(f) || get(active->fields, f->path))
            continue;
        Json *m = put(active->fields, f->path, node(OBJECT));
        store_string(m, "page", f->page);
        store_string(m, "label", f->label);
        setnum(m, "type", f->type);
        setnum(m, "initial", f->initial);
        setnum(m, "min", f->min);
        setnum(m, "max", f->max);
        put(m, "value", effective(ui, f));
        if (f->type == CHOICE)
            put(m, "items", choices(f));
    }
}
static const Setting *matching(Inspector *ui, Json *m) {
    wchar_t label[256];
    wide(label, COUNT(label), text(m, "label"));
    for (int i = 0; i < ui->count; i++) {
        const Setting *f = ui->fields + i;
        if (SAME(m->key, f->path) && f->type == (int)num(m, "type") && !wcscmp(f->label, label))
            return f;
    }
    return NULL;
}
static const char *option_id(Json *item) {
    return item->kind == STRING ? str(item) : id(item);
}
static int compare_option(const void *a, const void *b) {
    return strcmp(*(const char *const *)a, *(const char *const *)b);
}
static bool common_choices(Json *items, const Setting *field0) {
    // Material and library lists typically have identical IDs in the same order.
    // Intersect by ID without building a fresh tree per field and per object.
    Json *owned = field0->items ? NULL : choices(field0);
    Json *other = owned ? owned : field0->items;
    int n = count(other) < 4096 ? count(other) : 4096;
    int i = 0;
    while (i < count(items) && i < n && SAME(id(at(items, i)), option_id(at(other, i))))
        i++;
    if (i < count(items)) {
        if (!n) {
            drop(owned);
            return false;
        }
        const char **keys = resize(NULL, (size_t)n * sizeof *keys);
        for (int j = 0; j < n; j++)
            keys[j] = option_id(at(other, j));
        qsort(keys, n, sizeof *keys, compare_option);
        int kept = i;
        for (; i < count(items); i++) {
            Json *choice = at(items, i);
            const char *key = id(choice);
            if (bsearch(&key, keys, n, sizeof *keys, compare_option))
                items->child[kept++] = choice;
            else
                drop(choice);
        }
        items->n = kept;
        free(keys);
    }
    drop(owned);
    return count(items) > 0;
}
static bool intersect(Json *m, Inspector *ui) {
    const Setting *f = matching(ui, m);
    if (!f)
        return false;
    if (!flag(m, "mixed")) {
        Json *val = effective(ui, f);
        if (different(get(m, "value"), val))
            setbool(m, "mixed", true);
        drop(val);
    }
    if (f->min < f->max) {
        double lo = num(m, "min"), hi = num(m, "max");
        if (lo < hi && (f->min >= hi || f->max <= lo))
            return false;
        setnum(m, "min", lo < hi ? fmax(lo, f->min) : f->min);
        setnum(m, "max", lo < hi ? fmin(hi, f->max) : f->max);
    }
    return f->type != CHOICE || common_choices(get(m, "items"), f);
}
bool visit_fields(Inspector *ui) {
    if (!active || active->visited || active->failed)
        return false;
    active->visited = true;
    if (active->changes) {
        EACH (active->changes, i) {
            Json *change = at(active->changes, i);
            if (SAME(change->key, "$layer"))
                continue;
            Json *m = get(active->fields, change->key);
            if (!m || !matching(ui, m) || !assign_property(ui->target, change->key, copy(change))) {
                active->failed = true;
                return false;
            }
        }
        return true;
    }
    if (active->first)
        collect_first(ui);
    else
        for (int i = count(active->fields) - 1; i >= 0; i--)
            if (!intersect(at(active->fields, i), ui))
                remove_at(active->fields, i);
    return false;
}

static bool legal(Json *m, Json *change);
// A group of default settings can share the same inspectors and validators as
// individual edits. Let their caller commit the whole group in one undo step.
bool visit_defaults(const char *key, Json *fields, Json *changes) {
    if (active || !fields)
        return false;
    EACH (changes, i) {
        Json *change = at(changes, i);
        if (!legal(get(fields, change->key), change))
            return false;
    }
    Visit pass = {.fields = fields, .changes = changes, .first = true};
    active = &pass;
    default_editor(key);
    active = NULL;
    return pass.visited && !pass.failed && (!changes || pass.applied);
}

// These inspectors edit the next placement or painter, outside plan history.
bool visit_placement(int cmd, Json *fields, Json *changes) {
    if (active || !fields)
        return false;
    EACH (changes, i) {
        Json *change = at(changes, i);
        if (!legal(get(fields, change->key), change))
            return false;
    }
    Visit pass = {.fields = fields, .changes = changes, .first = true};
    active = &pass;
    switch (cmd) {
    case NEW_WALL_OPTIONS:
        wall_command(cmd);
        break;
    case NEW_OPENING_OPTIONS:
        opening_command(cmd);
        break;
    case NEW_BEAM_OPTIONS:
        structure_command(cmd);
        break;
    case NEW_DECK_OPTIONS:
        deck_command(cmd);
        break;
    case NEW_STAIR_OPTIONS:
        stair_command(cmd);
        break;
    case NEW_ROOF_OPTIONS:
        roof_command(cmd);
        break;
    case NEW_SITE_OPTIONS:
        site_command(cmd);
        break;
    case MAT_OPTIONS:
        painter_command(cmd);
        break;
    }
    active = NULL;
    if (cmd == NEW_SITE_OPTIONS && changes && pass.applied && !pass.failed)
        changed(true);
    return pass.visited && !pass.failed;
}

static Json *lookup(Json *p, const char *group, int index, Json *o) {
    if (!*group)
        return NULL;
    if (SAME(group, "terrain") || SAME(group, "foundation"))
        return get(p, group);
    Json *list = get(p, group);
    if (!list)
        list = get(get(p, "terrain"), group);
    // A trial starts with the exact array order of its source. An earlier
    // change in this batch can move an object, so verify before using it.
    Json *same = at(list, index);
    if (same && is(same, "id", id(o)))
        return same;
    if (automatic_room(o) && !find_id(list, id(o))) {
        int k = room_at(&app.faces, pt(o, "at"));
        if (k < 0 || app.faces.room[k].tag)
            return NULL;
        return app.faces.room[k].tag = push(list, copy(o));
    }
    return find_id(list, id(o));
}
static void layer_field(Json *fields) {
    const char *key = object_layer(plan(), app.sel, default_layer(app.sel));
    bool mixed = false;
    for (int i = 0; i < selection_count(); i++) {
        Json *o = selected_at(i);
        const char *group = o == app.preview_member ? "framingMembers" : entity_group(plan(), o);
        if (!*id(o) || !*entity_type(group))
            return;
        if (!SAME(key, object_layer(plan(), o, group_layer(group, o))))
            mixed = true;
    }
    Json *m = put(fields, "$layer", node(OBJECT));
    setstr(m, "page", "Layer");
    setstr(m, "label", "Display layer");
    setnum(m, "type", CHOICE);
    setbool(m, "mixed", mixed);
    setstr(m, "value", key);
    Json *items = put(m, "items", node(ARRAY));
    setstr(list_row(items, "Use default layer", NULL), "id", "");
    layer_choices(items, false);
}

static bool legal(Json *m, Json *change) {
    if (!m)
        return false;
    int type = (int)num(m, "type");
    if (type == CHOICE)
        return change->kind == STRING && find_id(get(m, "items"), str(change));
    if (type == CHECK_BOX)
        return change->kind == J_BOOL;
    if (type == LABEL || type == HEX_COLOR) {
        if (change->kind != STRING || strlen(str(change)) >= 4096)
            return false;
        Json *result = NULL;
        Setting f = {.type = type};
        bool ok = parse_setting(&f, str(change), FEET, &result);
        drop(result);
        return ok;
    }
    double lo = num(m, "min"), hi = num(m, "max");
    double x = change->number * (type == DEGREES ? 180 / PI : 1);
    return change->kind == NUMBER && isfinite(x) && fabs(x) <= 1e7 && (type != INTEGER || floor(x) == x) &&
           (type != POSITIVE || x > 0) && (lo >= hi || (x >= lo - 1e-9 && x <= hi + 1e-9));
}

// A copy prevents rejected changes from leaving partial edits, even for tools
// that move attached walls, regenerate a roof, or edit several nested objects.
static Json *visit_selection(Json *fields, Json *changes, Json **retained) {
    int n = selection_count();
    if (!n || active)
        return NULL;
    App *saved = resize(NULL, sizeof *saved);
    *saved = app;
    Json *original = plan(), *trial = copy(original), *curves = node(OBJECT);
    app.doc.plan = trial;
    app.doc.schedule_cache = NULL;
    app.doc.terrain_cache = NULL;
    app.faces = detect(trial, level_id());
    app.view = PLAN_VIEW;
    reset_wiring();
    Visit pass = {.fields = fields, .changes = changes, .materials = node(OBJECT)};
    active = &pass;
    bool has_edits = count(changes) > (get(changes, "$layer") ? 1 : 0);
    const char *first_group =
        saved->sel == saved->preview_member ? "framingMembers" : entity_group(original, saved->sel);
    for (int i = 0; i < n && !pass.failed; i++) {
        Json *before = i ? saved->others[i - 1] : saved->sel;
        int index = -1;
        bool live = before == saved->preview_member;
        const char *group = live ? "framingMembers" : entity_position(original, before, &index);
        if (!changes && i && (!count(fields) || !SAME(group, first_group))) {
            while (count(fields))
                remove_at(fields, count(fields) - 1);
            break;
        }
        const char *curve = SAME(group, "walls") ? id(get(before, "curve")) : "";
        if (*curve && get(curves, curve))
            continue;
        if (*curve)
            setbool(curves, curve, true);
        // A live member has no stored id yet. Only retain its assembly in
        // the trial model being edited. Looking at properties stays read-only.
        Json *o;
        if (live && changes) {
            Timber m;
            o = NULL;
            if (read_timber(trial, before, &m) && m.parent) {
                m.source = NULL;
                o = retain_timber(trial, &m);
            }
            if (retained)
                *retained = o;
        } else
            o = live ? before : lookup(trial, group, index, before);
        if (!o) {
            pass.failed = true;
            break;
        }
        select_one(o);
        pass.first = i == 0;
        pass.visited = pass.applied = false;
        if (changes && get(changes, "$layer")) {
            if (*curve)
                select_curve(o);
            for (int j = 0; j < selection_count(); j++)
                assign_layer(selected_at(j), text(changes, "$layer"));
            select_one(o);
        }
        if (!changes || has_edits) {
            single_properties(SPEC);
            if (!changes && !pass.visited)
                while (count(fields))
                    remove_at(fields, count(fields) - 1);
            if (changes && (!pass.visited || !pass.applied))
                pass.failed = true;
        }
    }
    active = NULL;
    drop(pass.materials);
    drop(curves);
    free_faces(&app.faces);
    drop(app.doc.schedule_cache);
    app = *saved;
    free(saved);
    if (pass.failed) {
        drop(trial);
        return NULL;
    }
    return trial;
}

Json *selection_fields(void) {
    Json *fields = node(OBJECT);
    if (!selection_count())
        return fields;
    Json *trial = visit_selection(fields, NULL, NULL);
    if (!trial) {
        drop(fields);
        return node(OBJECT);
    }
    drop(trial);
    // Use the selection-wide Retain Framing command for multiple members.
    // Several selected studs can belong to the same generated assembly.
    if (selection_count() > 1)
        unset(fields, "_retainAssembly");
    layer_field(fields);
    return fields;
}

Json *spec_model(Json *fields, Json *changes) {
    Json *edits = node(OBJECT);
    Json *geometry = get(changes, "_roofGeometry");
    EACH (changes, i) {
        Json *item = at(changes, i);
        // The roof dialog has already solved the linked heights in edit order.
        if (geometry && item->kind == NUMBER && !SAME(item->key, "rafterDepth"))
            continue;
        if (legal(get(fields, item->key), item))
            put(edits, item->key, copy(item));
    }
    Json *result = count(edits) ? visit_selection(fields, edits, NULL) : copy(plan());
    if (result && geometry && selection_count() == 1) {
        Json *plane = find_id(get(result, "roofPlanes"), id(app.sel));
        if (plane) {
            merge_fields(plane, geometry);
            mark_plane(result, plane);
        }
    }
    if (result && get(changes, "_fixtureSources") && selection_count() == 1 && has_lights(app.sel)) {
        Json *item = find_id(get(result, "objects"), id(app.sel));
        if (item)
            apply_source_data(item, changes);
    }
    if (result && selection_count() == 1 && (get(changes, "items") || get(changes, "skip")) &&
        SAME(entity_group(plan(), app.sel), "moldingPolylines")) {
        Json *path = find_id(get(result, "moldingPolylines"), id(app.sel));
        const char *keys[] = {"items", "skip"};
        for (int i = 0; i < COUNT(keys); i++) {
            Json *v0 = get(changes, keys[i]);
            if (path && v0 && v0->kind == ARRAY)
                put(path, keys[i], copy(v0));
        }
    }
    Json *gates = get(changes, "gates");
    if (result && gates && gates->kind == ARRAY && selection_count() == 1 &&
        SAME(entity_group(plan(), app.sel), "fences")) {
        Json *fence = find_id(get(result, "fences"), id(app.sel));
        if (fence)
            put(fence, "gates", copy(gates));
    }
    Json *face = get(changes, "props.face");
    if (result && face && face->kind == ARRAY && selection_count() == 1 && cabinet_type(app.sel)) {
        Json *item = find_id(get(result, "objects"), id(app.sel));
        if (item) {
            if (count(face))
                put(ensure(item, "props", OBJECT), "face", copy(face));
            else
                unset(get(item, "props"), "face");
        }
    }
    drop(edits);
    return result;
}
static bool apply_edits(Json *fields, Json *changes) {
    if (!changes || changes->kind != OBJECT || !selection_count())
        return false;
    if (!count(changes))
        return true;
    EACH (changes, i) {
        Json *item = at(changes, i);
        if (!legal(get(fields, item->key), item))
            return false;
    }
    bool roof_lock = get(changes, "lock") && find_id(get(plan(), "roofPlanes"), id(app.sel)) == app.sel;
    if (roof_lock && count(changes) == 1) {
        snprintf(app.roof_preset.lock, sizeof app.roof_preset.lock, "%s", text(changes, "lock"));
        browser_refresh(P_PROPERTIES, true);
        update_ui();
        return true;
    }
    bool foundation = selection_count() == 1 && app.sel == get(plan(), "foundation");
    if (foundation && !foundation_switch_allowed(plan(), changes))
        return false;
    Json *retained = NULL;
    Json *trial = visit_selection(fields, changes, &retained);
    if (!trial)
        return false;
    if (roof_lock)
        snprintf(app.roof_preset.lock, sizeof app.roof_preset.lock, "%s", text(changes, "lock"));
    Json *old = plan();
    int n = selection_count();
    for (int i = 0; i < n; i++) {
        Json *before = selected_at(i);
        int index;
        const char *group = entity_position(old, before, &index);
        Json *item = before == app.preview_member ? retained : lookup(trial, group, index, before);
        if (!i)
            select_one(item);
        else if (item)
            toggle_selection(item);
    }
    app.doc.plan = trial;
    if (foundation) {
        Json *levels = get(trial, "levels"), *l = foundation_level(trial);
        EACH (levels, i)
            if (at(levels, i) == l)
                app.level = i;
    }
    reset_wiring();
    free_faces(&app.faces);
    drop(old);
    changed(true);
    return true;
}

bool apply_selection_fields(Json *changes) {
    Json *fields = selection_fields();
    bool ok = apply_edits(fields, changes);
    drop(fields);
    return ok;
}

void inspect_selection(void) {
    Json *fields = selection_fields();
    if (!count(fields)) {
        notice(L"This selection has no common settings.");
        drop(fields);
        return;
    }
    int n = count(fields);
    Setting *f = resize(NULL, sizeof *f * n);
    wchar_t(*names)[2][256] = resize(NULL, sizeof *names * n);
    Json *changes = node(OBJECT), *defaults = node(OBJECT), *mixed = node(OBJECT);
    EACH (fields, i) {
        Json *m = at(fields, i);
        wide(names[i][0], 256, text(m, "page"));
        wide(names[i][1], 256, text(m, "label"));
        f[i] = (Setting){names[i][0],   m->key,        names[i][1], (int)num(m, "type"), 0,
                         num(m, "min"), num(m, "max"), NULL,        get(m, "items")};
        assign_property(defaults, m->key, copy(get(m, "value")));
        if (flag(m, "mixed"))
            setbool(mixed, m->key, true);
    }
    wchar_t title[100];
    swprintf(title, COUNT(title), L"Object Specification (%d selected)", selection_count());
    Inspector ui = {.title = title,
                    .target = changes,
                    .fields = f,
                    .count = n,
                    .defaults = defaults,
                    .mixed = mixed,
                    .preview_fields = fields};
    if (inspect_settings(&ui) && !apply_edits(fields, changes))
        notice(L"One or more objects cannot accept these settings. The selection is unchanged.");
    drop(defaults);
    drop(changes);
    drop(mixed);
    drop(fields);
    free(f);
    free(names);
}
