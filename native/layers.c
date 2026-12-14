#include "exchange.h"
#include "layout.h"
#include <uxtheme.h>
#include <vsstyle.h>

const char *group_layer(const char *group, Json *o) {
    if (SAME(group, "cadImports"))
        return "cad-import";
    if (SAME(group, "framingLines"))
        return framing_line_layer(o);
    if (SAME(group, "walls")) {
        if (is(o, "kind", "slab-footing"))
            return "foundation";
        if (is(o, "kind", "deck-railing"))
            return "decks";
    }
    if (get(o, "section") && get(o, "position"))
        return "section-markers";
    if (get(o, "dxfLayer") && !*text(o, "layer"))
        return "cad-import";
    if (o && SAME(group, "dimensions"))
        return dim_layer(plan(), o);
    if (o && SAME(group, "annotations"))
        return note_layer(o);
    if (!strncmp(group, "terrain.", 8))
        group += 8;
    if (SAME(group, "objects")) {
        const char *layer = text(definition(app.lib, o), "layer");
        return *layer ? layer : "objects";
    }
    if (SAME(group, "openings"))
        return is(o, "kind", "window") ? "windows" : "doors";
    if (SAME(group, "mepRuns"))
        return strstr(text(o, "kind"), "duct") ? "hvac" : "plumbing";
    if (SAME(group, "annotations") || SAME(group, "cadShapes") || SAME(group, "dimensions") ||
        SAME(group, "cadBlocks")) {
        if (*text(o, "layer"))
            return text(o, "layer");
        return SAME(group, "annotations")  ? "text"
               : SAME(group, "dimensions") ? "dimensions"
               : flag(o, "construction")   ? "cad-construction"
                                           : "cad";
    }
    static const char *const layers[][2] = {{"roomTags", "room-labels"},
                                            {"livingAreaLabels", "living-area"},
                                            {"planSchedules", "schedules"},
                                            {"countertops", "cabinets"},
                                            {"backsplashes", "cabinets"},
                                            {"roofPlanes", "roof"},
                                            {"dormers", "roof"},
                                            {"skylights", "roof"},
                                            {"gableLines", "roof-gable-lines"},
                                            {"paved", "site"},
                                            {"fences", "site"},
                                            {"propertyLines", "site"},
                                            {"terrainWalls", "site"},
                                            {"terrain", "terrain"},
                                            {"points", "terrain"},
                                            {"lines", "terrain"},
                                            {"breaks", "terrain"},
                                            {"modifiers", "terrain"},
                                            {"wires", "electrical-wiring"},
                                            {"walkPaths", "walk-paths"},
                                            {"sunAngles", "sun-angles"},
                                            {"sunShadows", "sun-angles"},
                                            {"framingMembers", "framing"},
                                            {"wallRegions", "wall-regions"},
                                            {"moldingPolylines", "moldings"},
                                            {"cornerTrims", "corner-trim"},
                                            {"ceilingPlanes", "ceiling-planes"},
                                            {"piers", "footings"},
                                            {"slabs", "slabs"}};
    for (int i = 0; i < COUNT(layers); i++)
        if (SAME(group, layers[i][0]))
            return layers[i][1];
    return group;
}
const char *default_layer(Json *o) {
    if (o && o == app.preview_member)
        return "framing";
    return group_layer(entity_group(plan(), o), o);
}
bool layer_locked(const char *key) {
    return key && *key && flag(get(plan(), "layerLocks"), key);
}
bool item_locked(Json *o) {
    if (!o || !count(get(plan(), "layerLocks")))
        return false;
    return layer_locked(object_layer(plan(), o, default_layer(o)));
}
void clear_locked_selection(void) {
    if (!count(get(plan(), "layerLocks")))
        return;
    for (int i = selection_count() - 1; i >= 0; i--) {
        Json *o = selected_at(i);
        if (item_locked(o))
            toggle_selection(o);
    }
}
static const char *symbol_label(const char *group, Json *o);
static bool on_secondary_layer(Json *o, const char *key) {
    const char *group = entity_group(plan(), o), *label = symbol_label(group, o);
    if (label && SAME(key, object_layer(plan(), o, label)))
        return true;
    if (SAME(group, "roomTags")) {
        if (SAME(key, object_layer(plan(), o, "rooms")) || SAME(key, object_layer(plan(), o, "room-dims")))
            return true;
        if (is_platform(plan(), o) && SAME(key, object_layer(plan(), o, "decks")))
            return true;
    }
    if (SAME(group, "cadImports") && !*object_layer(plan(), o, "")) {
        Json *map = get(o, "layerMap");
        EACH (map, i)
            if (SAME(str(at(map, i)), key))
                return true;
    }
    return false;
}
void set_layer_locked(const char *key, bool on) {
    if (!key || !*key)
        return;
    Json *locks = get(plan(), "layerLocks");
    if (on) {
        setbool(ensure(plan(), "layerLocks", OBJECT), key, true);
        clear_locked_selection();
        for (int i = selection_count() - 1; i >= 0; i--)
            if (on_secondary_layer(selected_at(i), key))
                toggle_selection(selected_at(i));
    } else if (locks) {
        unset(locks, key);
        if (!count(locks))
            unset(plan(), "layerLocks");
    }
}
static Json *layer_entry(const char *key) {
    return !strncmp(key, "user:", 5) ? find_id(get(plan(), "userLayers"), key + 5)
                                     : find_id(get(app.lib.data, "layers"), key);
}
const char *layer_display_name(const char *key) {
    const char *name = !strncmp(key, "cad:", 4) ? key + 4 : text(layer_entry(key), "name");
    return *name ? name : key;
}

void assign_layer(Json *o, const char *layer) {
    if (automatic_room(o) && layer && *layer && !SAME(layer, default_layer(o)))
        o = stored_room(room_index(o));
    set_object_layer(plan(), o, layer && !SAME(layer, default_layer(o)) ? layer : NULL);
}
bool remove_layer(const char *key) {
    if (strncmp(key, "user:", 5))
        return false;
    Json *a = get(plan(), "userLayers"), *sets = get(plan(), "layerSets");
    EACH (a, i)
        if (is(at(a, i), "id", key + 5)) {
            char *owned = _strdup(key);
            if (!owned)
                return false;
            key = owned;
            Json *over = get(plan(), "objectLayers");
            for (int j = count(over) - 1; j >= 0; j--)
                if (SAME(str(at(over, j)), key))
                    remove_at(over, j);
            EACH (sets, j)
                unset(get(at(sets, j), "overrides"), key);
            unset(get(plan(), "layers3d"), key);
            set_layer_locked(key, false);
            Json *imports = get(plan(), "cadImports");
            EACH (imports, k) {
                Json *item = at(imports, k), *map = get(item, "layerMap");
                for (int j = count(map) - 1; j >= 0; j--)
                    if (SAME(str(at(map, j)), key))
                        remove_at(map, j);
                if (map && !count(map))
                    unset(item, "layerMap");
            }
            Json *defs = get(plan(), "cadBlockDefs");
            for (int g = -3; g < count(defs); g++) {
                Json *items = g == -3   ? get(plan(), "cadShapes")
                              : g == -2 ? get(plan(), "cadBlocks")
                              : g == -1 ? get(plan(), "annotations")
                                        : get(at(defs, g), "shapes");
                EACH (items, j)
                    if (is(at(items, j), "layer", key))
                        unset(at(items, j), "layer");
                if (g >= 0) {
                    Json *notes = get(at(defs, g), "texts");
                    EACH (notes, j)
                        if (is(at(notes, j), "layer", key))
                            unset(at(notes, j), "layer");
                }
            }
            Json *defaults = get(settings(plan()), "cadDefaults");
            if (is(defaults, "layer", key))
                unset(defaults, "layer");
            if (SAME(key, app.picked_layer)) {
                app.picked_layer[0] = 0;
                if (app.edit_mode == LAYER_PAINT)
                    app.edit_mode = 0;
            }
            remove_at(a, i);
            free(owned);
            return true;
        }
    return false;
}
static void layer_name(char *key, size_t len, Json *item, bool custom) {
    snprintf(key, len, "%s%s", custom ? "user:" : "", id(item));
}
void layer_choices(Json *items, bool grouped) {
    Json *created = import_layers(plan());
    Json *groups[] = {get(app.lib.data, "layers"), get(plan(), "userLayers"), created};
    for (int k = 0; k < COUNT(groups); k++) {
        EACH (groups[k], j) {
            Json *o = at(groups[k], j);
            if (is(o, "id", "overlay") && k == 0)
                continue;
            char key[512], label[1024];
            layer_name(key, sizeof key, o, k == 1);
            snprintf(label, sizeof label, "%s  /  %s", k == 1 ? "User Defined" : text(o, "group"),
                     text(o, "name"));
            const char *hint = grouped ? (visible(plan(), key, false) ? "Visible in the active plan view"
                                                                      : "Hidden in the active plan view")
                                       : NULL;
            setstr(list_row(items, grouped ? label : text(o, "name"), hint), "id", key);
        }
    }
    drop(created);
}
static const char *valid_layer_name(Json *entry) {
    const char *name = trim_field(entry, "name");
    return *name ? name : "New Layer";
}
static void new_layer(bool paint) {
    Json *values = node(OBJECT);
    setstr(values, "name", "New Layer");
    const Setting f[] = {{L"Layer", "name", L"Name", LABEL},
                         {L"Layer", "visible", L"Show in plan", CHECK_BOX, 1},
                         {L"Layer", "visible3d", L"Show in 3D", CHECK_BOX, 1},
                         {L"Layer", "assign", L"Move selection to layer", CHECK_BOX, 1}};
    Inspector ui = {L"New Layer", values, f, paint || !app.sel ? 3 : COUNT(f)};
    if (inspect_settings(&ui)) {
        if (count(get(plan(), "userLayers")) >= 256)
            notice(L"Each plan supports 256 custom layers.");
        else {
            Json *entry = create(plan(), "userLayers", NULL);
            setstr(entry, "name", valid_layer_name(values));
            setbool(entry, "visible", option(values, "visible", true));
            setbool(entry, "visible3d", option(values, "visible3d", true));
            char key[256];
            layer_name(key, sizeof key, entry, true);
            if (!paint && option(values, "assign", true))
                for (int j = 0; j < selection_count(); j++)
                    assign_layer(selected_at(j), key);
            changed(entry != NULL);
            if (paint && layer_entry(key)) {
                snprintf(app.picked_layer, sizeof app.picked_layer, "%s", key);
                edit_mode(LAYER_PAINT);
            }
        }
    }
    drop(values);
}
void layer_properties(const char *source) {
    char key[512];
    snprintf(key, sizeof key, "%s", source);
    Json *values = node(OBJECT), *entry = !strncmp(key, "user:", 5) ? layer_entry(key) : NULL;
    setbool(values, "locked", layer_locked(key));
    setstr(values, "name", layer_display_name(key));
    setbool(values, "plan", visible(plan(), key, false));
    setbool(values, "3d", visible(plan(), key, true));
    const Setting f[] = {{L"Display", "plan", L"Active plan view", CHECK_BOX},
                         {L"Display", "3d", L"3D views", CHECK_BOX},
                         {L"Display", "locked", L"Lock selection", CHECK_BOX},
                         {L"Display", "name", L"Layer name", entry ? LABEL : READ_FIELD},
                         {L"Display", "delete", L"Delete user layer", CHECK_BOX}};
    Inspector ui = {L"Layer Properties", values, f, entry ? 5 : 4};
    if (inspect_settings(&ui)) {
        if (entry && flag(values, "delete")) {
            if (native_prompt(app.main, L"Delete this layer and move its items to their default layers?",
                              L"Delete Layer", MB_YESNO | MB_ICONQUESTION) == IDYES) {
                remove_layer(key);
                changed(true);
            }
        } else {
            if (entry)
                setstr(entry, "name", valid_layer_name(values));
            setbool(visibility(plan(), false), key, flag(values, "plan"));
            setbool(visibility(plan(), true), key, flag(values, "3d"));
            set_layer_locked(key, flag(values, "locked"));
            changed(true);
        }
    }
    drop(values);
}
static void layer_props(int mode) {
    Json *rows = node(ARRAY);
    list_row(rows, "New Layer...", "Create a layer for this plan.");
    if (mode != MANAGE_LAYERS)
        setstr(list_row(rows, "Use default layer", "Restore items to their usual layers."), "id", "");
    layer_choices(rows, true);
    int current = 0;
    const char *active = app.sel ? object_layer(plan(), app.sel, default_layer(app.sel)) : "";
    char first[512];
    if (mode == LAYER_PAINT) {
        Json *custom = at(get(plan(), "userLayers"), 0);
        if (custom)
            layer_name(first, sizeof first, custom, true);
        active = *app.picked_layer && find_id(rows, app.picked_layer) ? app.picked_layer
                 : custom                                             ? first
                                                                      : "cad";
    }
    for (int k = 1; k < count(rows); k++)
        if (SAME(id(at(rows, k)), active)) {
            current = k;
            break;
        }
    int choice = mode == LAYER_PAINT && panel_visible(P_PROPERTIES) && current > 0
                     ? current
                     : choose_item(NULL, mode == LAYER_PAINT ? L"Paint Layer" : L"Layer Display Options", rows,
                                   current, mode == ENTITY_LAYER ? L"Assign" : L"Select");
    if (choice == 0)
        new_layer(mode == LAYER_PAINT);
    else if (choice > 0) {
        const char *key = id(at(rows, choice));
        if (mode == LAYER_PAINT) {
            snprintf(app.picked_layer, sizeof app.picked_layer, "%s", key);
            edit_mode(LAYER_PAINT);
        } else if (mode == ENTITY_LAYER) {
            if (app.sel) {
                for (int i = 0; i < selection_count(); i++)
                    assign_layer(selected_at(i), key);
                changed(true);
            }
        } else {
            layer_properties(key);
        }
    }
    drop(rows);
}

static void layer_set_action(int which, bool copy_name);
static void layer_presets(void) {
    Json *sets = get(plan(), "layerSets");
    Json *rows = node(ARRAY);
    list_row(rows, "Copy the active layer set...", "Start a new saved plan view with the current visibility.");
    list_row(rows, "Rename the active layer set...", "Change its display name.");
    list_row(rows, "Reset visibility", "Clear visibility choices for the active plan view.");
    list_row(rows, "Delete the active layer set...", "Keep at least one saved plan view.");
    EACH (sets, i)
        list_row(rows, text(at(sets, i), "name"), "Switch to this saved plan view.");
    int which = choose_item(NULL, L"Saved Plan Views", rows, 0, L"Continue");
    drop(rows);
    layer_set_action(which, true);
}
static void change_set(int which, bool copy_name, const char *key) {
    Json *p = plan(), *sets = get(p, "layerSets"), *active = find_id(sets, key);
    if (which < 0 || !active || (which >= 4 && !at(sets, which - 4)))
        return;
    if (which < 2) {
        if (!which && count(sets) >= MAX_LAYER_SETS) {
            notice(L"This plan has reached the limit of 999 saved views.");
            return;
        }
        Json *values = node(OBJECT);
        char copied[512];
        format_utf8(copied, sizeof copied, "%.490s Copy", text(active, "name"));
        setstr(values, "name", which ? text(active, "name") : copy_name ? copied : "New Layer Set");
        const Setting fields[] = {{L"View", "name", L"Name", LABEL}};
        Inspector ui = {L"Saved Plan View", values, fields, 1};
        if (inspect_settings(&ui) && *text(values, "name") &&
            (!which || !is(active, "name", text(values, "name")))) {
            if (!which) {
                Json *fresh = create(p, "layerSets", NULL);
                put(fresh, "overrides",
                    get(active, "overrides") ? copy(get(active, "overrides")) : node(OBJECT));
                setstr(p, "activeLayerSet", id(fresh));
                active = fresh;
            }
            setstr(active, "name", text(values, "name"));
            snprintf(app.action, sizeof app.action, "%s", which ? "Rename plan view" : "New plan view");
            changed(true);
        }
        drop(values);
    } else if (which == 2) {
        put(active, "overrides", node(OBJECT));
        snprintf(app.action, sizeof app.action, "Reset layer visibility");
        changed(true);
    } else if (which == 3) {
        if (count(sets) < 2) {
            notice(L"Keep at least one plan view.");
            return;
        }
        wchar_t name[320], message[512];
        wide(name, COUNT(name), text(active, "name"));
        swprintf(message, COUNT(message), L"Delete the saved plan view \"%ls\"?", name);
        if (native_prompt(app.main, message, L"Delete View", MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION) !=
            IDYES)
            return;
        bool current = is(p, "activeLayerSet", id(active));
        EACH (sets, i)
            if (at(sets, i) == active) {
                remove_at(sets, i);
                break;
            }
        if (current) {
            setstr(p, "activeLayerSet", id(at(sets, 0)));
            select_one(NULL);
        }
        snprintf(app.action, sizeof app.action, "Delete plan view");
        changed(true);
    } else {
        setstr(p, "activeLayerSet", id(at(sets, which - 4)));
        select_one(NULL);
        snprintf(app.action, sizeof app.action, "Switch plan view");
        changed(true);
    }
}
static void layer_set_action(int which, bool copy_name) {
    change_set(which, copy_name, text(plan(), "activeLayerSet"));
}
void edit_saved_plan_view(const char *key, bool remove) {
    change_set(remove ? 3 : 1, false, key);
}

static const char *layer_of(const char *group, Json *o) {
    return object_layer(plan(), o, group_layer(group, o));
}
static const char *floor_of(const char *group, Json *o) {
    const char *level = text(o, "levelId");
    if (*level)
        return level;
    if (*text(o, "wallId"))
        return text(host(plan(), o), "levelId");
    if (*text(o, "planeId"))
        return text(find_id(get(plan(), "roofPlanes"), text(o, "planeId")), "levelId");
    if (SAME(group, "wires"))
        return text(find_id(get(plan(), "objects"), text(o, "from")), "levelId");
    if (SAME(group, "paved") || SAME(group, "fences") || SAME(group, "terrainWalls") ||
        SAME(group, "propertyLines") || !strncmp(group, "terrain.", 8))
        return id(site_floor(plan()));
    return level_id();
}
typedef struct {
    Json *object;
    int room;
} LayerHit;
typedef struct {
    Json *stats, *keys;
    LayerHit *matches;
    int n, best;
} LayerQuery;
static bool wanted_layer(Json *keys, const char *key) {
    return key && get(keys, key) && !layer_locked(key);
}
static bool inventory_use(LayerQuery *q, const char *key, bool here0, bool picked) {
    if (!key || !*key)
        return false;
    if (q->stats) {
        Json *stat = ensure(q->stats, key, OBJECT);
        setnum(stat, "total", num(stat, "total") + 1);
        if (here0)
            setnum(stat, "here", num(stat, "here") + 1);
        if (picked)
            setnum(stat, "selected", num(stat, "selected") + 1);
    }
    return wanted_layer(q->keys, key);
}
static void inventory_item(LayerQuery *q, int floor, Json *o, int room, const char **keys, int size,
                           Json *map) {
    bool current = floor == app.level;
    if (!q->stats && !current && (q->best == app.level || floor > q->best))
        return;
    bool picked = current && q->stats && (room >= 0 ? room_selected(room) : selected(o));
    bool match = false;
    for (int j = 0; j < size; j++) {
        const char *key = keys[j];
        if (!key || !*key)
            continue;
        int k = 0;
        while (k < j && (!keys[k] || !SAME(keys[k], key)))
            k++;
        if (k == j)
            match |= inventory_use(q, key, current, picked);
    }
    if (count(map)) {
        Json *seen = node(OBJECT);
        EACH (map, j) {
            const char *dest = str(at(map, j));
            if (*dest && !SAME(dest, keys[0]) && !get(seen, dest)) {
                match |= inventory_use(q, dest, current, picked);
                setbool(seen, dest, true);
            }
        }
        drop(seen);
    }
    if (!match || floor < 0 || item_locked(o) || (room >= 0 && layer_locked(keys[0])))
        return;
    if (floor != q->best) {
        q->best = floor;
        q->n = 0;
    }
    if (q->n < COUNT(app.others) + 1)
        q->matches[q->n++] = (LayerHit){o, room};
    else
        q->n = COUNT(app.others) + 2;
}
static int inventory_floor(const char *level) {
    Json *levels = get(plan(), "levels");
    EACH (levels, i)
        if (is(at(levels, i), "id", level))
            return i;
    return -1;
}
const char *opening_label_layer(Json *o) {
    if (!is(o, "kind", "window"))
        return "door-labels";
    return is(definition(app.lib, o), "family", "niche") ? "niche-labels" : "window-labels";
}
static const char *symbol_label(const char *group, Json *o) {
    if (SAME(group, "openings")) {
        Json *spec = definition(app.lib, o);
        if (is(spec, "family", "bay") || is(spec, "family", "bow") || is(spec, "family", "box")) {
            Json *r = opening_details(o);
            bool hide = is(r, "bayLabel", "none");
            drop(r);
            if (hide)
                return NULL;
        }
        return opening_label_layer(o);
    }
    if (SAME(group, "objects")) {
        if (cabinet_type(o))
            return "cabinet-labels";
        if (flag(get(o, "props"), "label") && get(definition(app.lib, o), "plant"))
            return "plant-labels";
    }
    return NULL;
}
/* Automatic rooms have no persistent identity until an edit. Store the
   floor and face index while searching, and resolve them after switching
   floors, when the new room graph is available. */
static void inventory_rooms(LayerQuery *q, int index, Faces *faces) {
    Json *p = plan(), *level = at(get(p, "levels"), index);
    bool living = false;
    for (int i = 0; i < faces->n; i++) {
        Room *r = faces->room + i;
        Json *tag = r->tag;
        const char *keys[4] = {object_layer(p, tag, "rooms")};
        int n = 1;
        if (is_platform(p, tag))
            keys[n++] = object_layer(p, tag, "decks");
        if (r->area >= 288) {
            RoomCaption caption;
            room_caption_lines(r, true, &caption);
            if (*caption.name || *caption.area)
                keys[n++] = object_layer(p, tag, "room-labels");
            if (*caption.measure)
                keys[n++] = object_layer(p, tag, "room-dims");
        }
        inventory_item(q, index, tag, i, keys, n, NULL);
        if (!living && living_room_area(faces, i, level))
            living = true;
    }
    Json *label = get(get(p, "livingAreaLabels"), id(level));
    if (living && label && !flag(label, "hidden")) {
        const char *key = object_layer(p, label, "living-area");
        inventory_item(q, index, label, -1, &key, 1, NULL);
    }
}
Json *floor_room_layers(void) {
    LayerQuery q = {.stats = node(OBJECT)};
    inventory_rooms(&q, app.level, &app.faces);
    return q.stats;
}
static void inventory_plan(LayerQuery *q, Json *other_floors) {
    Json *p = plan(), *levels = get(p, "levels");
    const char *group;
    for (int k = 0; (group = object_group_name(k)) != NULL; k++) {
        if (SAME(group, "roomTags"))
            continue;
        Json *items = property(p, group);
        EACH (items, i) {
            Json *o = at(items, i);
            int floor = inventory_floor(floor_of(group, o));
            const char *keys[2] = {layer_of(group, o)};
            Json *map = NULL;
            const char *label = symbol_label(group, o);
            if (label)
                keys[1] = object_layer(p, o, label);
            if (SAME(group, "cadImports") && !*object_layer(p, o, ""))
                map = get(o, "layerMap");
            inventory_item(q, floor, o, -1, keys, COUNT(keys), map);
        }
    }
    Json *shadows = get(p, "sunShadows");
    EACH (shadows, i) {
        Json *r = at(shadows, i), *sun = solar_source(r);
        if (sun && count(r)) {
            const char *key = object_layer(p, r, "sun-angles");
            inventory_item(q, inventory_floor(text(sun, "levelId")), r, -1, &key, 1, NULL);
        }
    }
    Json *base = get(p, "foundation");
    if (flag(base, "built") && (is(base, "type", "slab") || is(base, "type", "piers")) &&
        count(get(p, "walls"))) {
        const char *key = object_layer(p, base, "foundation");
        inventory_item(q, inventory_floor(id(foundation_level(p))), base, -1, &key, 1, NULL);
    }
    Json *terrain = get(p, "terrain");
    if (terrain && terrain->kind == OBJECT && site_perimeter_bounds(p).valid) {
        const char *key = object_layer(p, terrain, "terrain");
        inventory_item(q, inventory_floor(id(site_floor(p))), terrain, -1, &key, 1, NULL);
    }
    if (!q->stats && !count(get(p, "objectLayers")) && !get(q->keys, "rooms") && !get(q->keys, "room-labels") &&
        !get(q->keys, "room-dims") && !get(q->keys, "decks") && !get(q->keys, "living-area"))
        return;
    inventory_rooms(q, app.level, &app.faces);
    EACH (levels, i) {
        if (i == app.level)
            continue;
        if (!q->stats && (q->best == app.level || i > q->best))
            break;
        Json *cached = get(other_floors, id(at(levels, i)));
        if (q->stats && cached) {
            EACH (cached, j) {
                Json *s = at(cached, j), *total = ensure(q->stats, s->key, OBJECT);
                setnum(total, "total", num(total, "total") + num(s, "total"));
            }
            continue;
        }
        Faces f = detect(p, id(at(levels, i)));
        inventory_rooms(q, i, &f);
        free_faces(&f);
    }
}
static Json *layer_counts(Json *room_uses) {
    LayerQuery q = {.stats = node(OBJECT)};
    inventory_plan(&q, room_uses);
    return q.stats;
}
Json *layer_inventory(void) {
    return layer_counts(NULL);
}
static int find_layers(Json *keys) {
    const int capacity = COUNT(app.others) + 1;
    LayerHit *matches = resize(NULL, sizeof *matches * (size_t)capacity);
    LayerQuery q = {.keys = keys, .matches = matches, .best = count(get(plan(), "levels"))};
    inventory_plan(&q, NULL);
    if (!q.n || q.n > capacity) {
        free(matches);
        return q.n ? -1 : 0;
    }
    if (app.view != PLAN_VIEW || workspace_active())
        show_view(PLAN_VIEW);
    if (app.level != q.best)
        change_floor(q.best);
    set_tool(SELECT_TOOL);
    select_one(NULL);
    for (int i = 0; i < q.n; i++) {
        Json *o = matches[i].room >= 0 ? room_reference(matches[i].room) : matches[i].object;
        if (!o)
            continue;
        if (!app.sel)
            select_one(o);
        else
            app.others[app.others_count++] = o;
    }
    free(matches);
    update_ui();
    redraw();
    return selection_count();
}
int find_layer_objects(const char *key) {
    if (!key || !*key)
        return 0;
    Json *keys = node(OBJECT);
    setbool(keys, key, true);
    int n = find_layers(keys);
    drop(keys);
    return n;
}
static bool have_room(void) {
    for (int i = 0; i < app.faces.n; i++)
        if (room_selected(i))
            return true;
    return false;
}
static bool within_room(Json *o) {
    Bounds b = item_bounds(o);
    if (!b.valid)
        return false;
    V q = mul(add(b.lo, b.hi), .5);
    return room_selected(room_at(&app.faces, q));
}
/* A wall carrying a locked window cannot be removed without removing the
   window too. Protect the owner of a locked attachment along with it. */
Json *protected_hosts(void) {
    Json *keep = node(OBJECT);
    if (!count(get(plan(), "layerLocks")))
        return keep;
    Json *shadows = get(plan(), "sunShadows");
    EACH (shadows, i)
        if (item_locked(at(shadows, i)))
            setbool(keep, at(shadows, i)->key, true);
    const char *groups[] = {"openings", "wallRegions", "dormers", "skylights", "wires", "objects"};
    for (int k = 0; k < COUNT(groups); k++) {
        Json *items = get(plan(), groups[k]);
        EACH (items, i) {
            Json *o = at(items, i);
            if (!layer_locked(layer_of(groups[k], o)) && !flag(keep, id(o)))
                continue;
            const char *ids[] = {
                text(o, "wallId"), text(o, "planeId"),         text(o, "from"),
                text(o, "to"),     text(get(o, "host"), "id"), text(get(o, "elecWall"), "wall")};
            for (int j = 0; j < COUNT(ids); j++)
                if (*ids[j])
                    setbool(keep, ids[j], true);
        }
    }
    return keep;
}
static const char *deletable(const char *group, Json *o, int scope, Json *keep) {
    if (!o || SAME(group, "roomTags") || flag(keep, id(o)))
        return NULL;
    if (scope != SCOPE_PLAN && !SAME(floor_of(group, o), level_id()))
        return NULL;
    const char *key = layer_of(group, o);
    if (!*key || layer_locked(key) || (scope == SCOPE_ROOMS && !within_room(o)))
        return NULL;
    return key;
}
static int by_layer_name(const void *x, const void *y) {
    Json *a = *(Json *const *)x, *b = *(Json *const *)y;
    int n = _stricmp(text(a, "group"), text(b, "group"));
    return n ? n : _stricmp(text(a, "name"), text(b, "name"));
}
Json *delete_categories(int scope) {
    Json *rows = node(ARRAY), *keep = protected_hosts();
    const char *group;
    for (int k = 0; (group = object_group_name(k)) != NULL; k++) {
        Json *items = property(plan(), group);
        EACH (items, i) {
            const char *key = deletable(group, at(items, i), scope, keep);
            if (!key)
                continue;
            Json *row = find_id(rows, key);
            if (!row) {
                Json *entry = layer_entry(key);
                row = push(rows, node(OBJECT));
                setstr(row, "id", key);
                setstr(row, "group",
                       !strncmp(key, "user:", 5) ? "User Defined"
                       : *text(entry, "group")   ? text(entry, "group")
                                                 : "Other");
                setstr(row, "name", *text(entry, "name") ? text(entry, "name") : key);
            }
            setnum(row, "total", num(row, "total") + 1);
        }
    }
    if (count(rows) > 1)
        qsort(rows->child, (size_t)count(rows), sizeof(Json *), by_layer_name);
    drop(keep);
    return rows;
}
int delete_categories_apply(int scope, Json *keys) {
    if (scope < SCOPE_ROOMS || scope > SCOPE_PLAN || !count(keys))
        return 0;
    Json *keep = protected_hosts();
    int total = 0, n = 0;
    while (object_group_name(n))
        n++;
    while (n-- > 0) {
        const char *group = object_group_name(n);
        Json *items = property(plan(), group);
        for (int i = count(items) - 1; i >= 0; i--) {
            Json *o = at(items, i);
            const char *key = deletable(group, o, scope, keep);
            if (!key || !flag(keys, key))
                continue;
            if (selected(o))
                toggle_selection(o);
            erase_group_item(group, o);
            total++;
        }
    }
    /* A dependent opening can go away with a selected wall. */
    for (int i = selection_count() - 1; i >= 0; i--) {
        Json *o = selected_at(i);
        if (!*entity_group(plan(), o))
            toggle_selection(o);
    }
    drop(keep);
    return total;
}

typedef struct {
    int scope;
    Json *rows, *keys;
    bool updating;
    DialogLayout layout;
} DeleteDialog;
static const DialogAnchor delete_controls[] = {{19, GROW_X},
                                               {13, MOVE_X},
                                               {14, MOVE_X},
                                               {15, GROW_X | GROW_Y},
                                               {16, GROW_X | MOVE_Y},
                                               {IDOK, MOVE_X | MOVE_Y},
                                               {IDCANCEL, MOVE_X | MOVE_Y}};
static void delete_columns(HWND h, DeleteDialog *d) {
    RECT r;
    HWND list = GetDlgItem(h, 15);
    GetClientRect(list, &r);
    int col = (int)fmax(60, d->layout.size.cx / 5);
    ListView_SetColumnWidth(list, 0, (int)fmax(100, r.right - col - 3));
    ListView_SetColumnWidth(list, 1, col);
}
static void delete_totals(HWND h, DeleteDialog *d) {
    d->updating = true;
    HWND list = GetDlgItem(h, 15);
    int n = 0, checked = 0, all = 0, group = -1;
    for (int i = count(d->rows) - 1; i >= 0; i--) {
        Json *r = at(d->rows, i);
        bool selected0 = flag(d->keys, id(r));
        if (selected0) {
            n += (int)num(r, "total");
            checked++;
        }
        all++;
        ListView_SetCheckState(list, (int)num(r, "index"), selected0);
        group = (int)num(r, "header");
        if (i == 0 || num(at(d->rows, i - 1), "header") != group) {
            wchar_t title[256], label[320];
            wide(title, COUNT(title), text(r, "group"));
            swprintf(label, COUNT(label), L"%ls  (%d/%d)", title, checked, all);
            ListView_SetItemText(list, group, 0, label);
            ListView_SetCheckState(list, group, checked == all);
            all = checked = 0;
        }
    }
    wchar_t text0[220];
    if (n)
        swprintf(text0, COUNT(text0), L"%d object%ls will be deleted. Use Edit > Undo to restore them.", n,
                 n == 1 ? L"" : L"s");
    else
        wcscpy(text0, count(d->rows) ? L"Check the categories of objects to delete. Locked layers are excluded."
                                     : L"There are no objects to delete in this scope.");
    SetDlgItemTextW(h, 16, text0);
    EnableWindow(GetDlgItem(h, IDOK), n > 0);
    d->updating = false;
}
static void delete_fill(HWND h, DeleteDialog *d) {
    d->updating = true;
    drop(d->rows);
    d->rows = delete_categories(d->scope);
    for (int i = count(d->keys) - 1; i >= 0; i--)
        if (!find_id(d->rows, at(d->keys, i)->key))
            remove_at(d->keys, i);
    HWND list = GetDlgItem(h, 15);
    SendMessageW(list, WM_SETREDRAW, FALSE, 0);
    ListView_DeleteAllItems(list);
    const char *last = NULL;
    int group = -1;
    EACH (d->rows, i) {
        Json *row = at(d->rows, i);
        wchar_t label[350], name[325], qty[32];
        LVITEMW item = {.mask = LVIF_TEXT | LVIF_PARAM, .pszText = label};
        if (!last || !SAME(last, text(row, "group"))) {
            last = text(row, "group");
            wide(label, COUNT(label), last);
            item.iItem = ListView_GetItemCount(list);
            item.lParam = -1;
            group = ListView_InsertItem(list, &item);
        }
        wide(name, COUNT(name), text(row, "name"));
        swprintf(label, COUNT(label), L"      %ls", name);
        item.iItem = ListView_GetItemCount(list);
        item.lParam = i;
        int n = ListView_InsertItem(list, &item);
        swprintf(qty, COUNT(qty), L"%d", (int)num(row, "total"));
        ListView_SetItemText(list, n, 1, qty);
        setnum(row, "index", n);
        setnum(row, "header", group);
    }
    delete_totals(h, d);
    delete_columns(h, d);
    SendMessageW(list, WM_SETREDRAW, TRUE, 0);
    RedrawWindow(list, NULL, NULL, RDW_INVALIDATE | RDW_ALLCHILDREN | RDW_ERASE);
}
static INT_PTR CALLBACK delete_dialog(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    DeleteDialog *d = (DeleteDialog *)GetWindowLongPtrW(h, DWLP_USER);
    if (msg == WM_INITDIALOG) {
        d = (DeleteDialog *)lp;
        SetWindowLongPtrW(h, DWLP_USER, lp);
        d->scope = have_room() ? SCOPE_ROOMS : SCOPE_FLOOR;
        EnableWindow(GetDlgItem(h, 10), d->scope == SCOPE_ROOMS);
        CheckRadioButton(h, 10, 12, 10 + d->scope);
        HWND list = GetDlgItem(h, 15);
        ListView_SetExtendedListViewStyle(list, LVS_EX_FULLROWSELECT | LVS_EX_CHECKBOXES | LVS_EX_DOUBLEBUFFER |
                                                    LVS_EX_LABELTIP);
        LVCOLUMNW c = {.mask = LVCF_TEXT | LVCF_WIDTH | LVCF_FMT, .pszText = L"Category", .cx = 200};
        ListView_InsertColumn(list, 0, &c);
        c.pszText = L"Objects";
        c.fmt = LVCFMT_RIGHT;
        ListView_InsertColumn(list, 1, &c);
        init_dialog_layout(h, &d->layout, delete_controls, COUNT(delete_controls));
        delete_fill(h, d);
        return TRUE;
    }
    if (!d)
        return FALSE;
    if (size_dialog(h, &d->layout, msg, wp, lp)) {
        if (msg == WM_SIZE)
            delete_columns(h, d);
        return TRUE;
    }
    if (d->updating)
        return FALSE;
    if (msg == WM_NOTIFY) {
        NMHDR *n = (NMHDR *)lp;
        if (n->idFrom == 15 && n->code == LVN_ITEMCHANGED) {
            NMLISTVIEW *lv = (NMLISTVIEW *)lp;
            if (lv->iItem < 0 || !((lv->uOldState ^ lv->uNewState) & LVIS_STATEIMAGEMASK))
                return FALSE;
            bool on = ListView_GetCheckState(n->hwndFrom, lv->iItem) != 0;
            EACH (d->rows, i) {
                Json *r = at(d->rows, i);
                if (num(r, "index") == lv->iItem || num(r, "header") == lv->iItem)
                    setbool(d->keys, id(r), on);
            }
            delete_totals(h, d);
            return TRUE;
        }
    }
    if (msg != WM_COMMAND)
        return FALSE;
    int cmd = LOWORD(wp);
    if (cmd == IDOK || cmd == IDCANCEL) {
        if (cmd != IDOK || IsWindowEnabled(GetDlgItem(h, IDOK)))
            EndDialog(h, cmd);
        return TRUE;
    }
    if (cmd >= 10 && cmd <= 12 && HIWORD(wp) == BN_CLICKED) {
        d->scope = cmd - 10;
        delete_fill(h, d);
        return TRUE;
    }
    if (cmd == 13 || cmd == 14) {
        EACH (d->rows, i)
            setbool(d->keys, id(at(d->rows, i)), cmd == 13);
        delete_totals(h, d);
        return TRUE;
    }
    return FALSE;
}
bool layer_command(int cmd) {
    switch (cmd) {
    case ENTITY_LAYER:
    case MANAGE_LAYERS:
    case LAYER_PAINT:
        layer_props(cmd);
        break;
    case LAYER_PRESETS:
        layer_presets();
        break;
    case NEW_LAYER:
        new_layer(app.edit_mode == LAYER_PAINT);
        break;
    case DELETE_OBJECTS: {
        if (workspace_active())
            break;
        DeleteDialog d = {.keys = node(OBJECT)};
        if (native_dialog(app.instance, MAKEINTRESOURCEW(212), app.main, delete_dialog, (LPARAM)&d) == IDOK) {
            cancel_drag();
            if (delete_categories_apply(d.scope, d.keys) > 0)
                changed(true);
        }
        drop(d.keys);
        drop(d.rows);
        break;
    }
    default:
        return false;
    }
    return true;
}

/* The docked report uses ordinary Windows controls. Keep selection in the
   grid independent from selection in the drawing. */
enum {
    LC_NAME,
    LC_USED,
    LC_PLAN,
    LC_LOCK,
    LC_COLOR,
    LC_FILL,
    LC_LINE,
    LC_WEIGHT,
    LC_TEXT,
    LC_3D,
    LC_TYPE,
    LC_SET
};
static const struct {
    const char *key;
    const wchar_t *label;
    int width;
} layer_fields[] = {{"name", L"Name", 170},
                    {"used", L"Used", 52},
                    {"plan", L"Plan", 49},
                    {"locked", L"Lock", 49},
                    {"color", L"Color", 112},
                    {"fill", L"Fill", 138},
                    {"lineStyle", L"Line Style", 82},
                    {"weight", L"Line Wt", 72},
                    {"textSize", L"Text Style", 91},
                    {"d3", L"3D", 48},
                    {"type", L"Type", 100},
                    {"set", L"Layer Set", 156}};
typedef struct {
    Json *rows, *styles, *doc, *room_uses;
    uint64_t stamp;
    int columns[COUNT(layer_fields)], n, key;
    bool updating, layout, reverse;
} LayerPanel;
static bool layer_column(int k) {
    Json *hidden = get(app.prefs, "layerColumns");
    if (k < LC_COLOR || k > LC_3D)
        return true;
    EACH (hidden, i)
        if (SAME(str(at(hidden, i)), k == LC_TEXT ? "textStyle" : layer_fields[k].key))
            return false;
    return true;
}
static void toggle_column(int k) {
    Json *hidden = ensure(app.prefs, "layerColumns", ARRAY);
    const char *key = k == LC_TEXT ? "textStyle" : layer_fields[k].key;
    EACH (hidden, i)
        if (SAME(str(at(hidden, i)), key)) {
            remove_at(hidden, i);
            return;
        }
    push(hidden, string_value(key));
}
static void layer_columns(HWND list, LayerPanel *p) {
    int cols[COUNT(layer_fields)], n = 0;
    if (p->layout) {
        cols[n++] = LC_NAME;
        cols[n++] = LC_TYPE;
        cols[n++] = LC_SET;
    } else
        for (int i = 0; i <= LC_3D; i++)
            if (layer_column(i))
                cols[n++] = i;
    HWND header = ListView_GetHeader(list);
    bool rebuild = p->n != n || memcmp(cols, p->columns, (size_t)n * sizeof *cols);
    if (rebuild) {
        while (Header_GetItemCount(header) > 0)
            if (!ListView_DeleteColumn(list, 0))
                break;
        memcpy(p->columns, cols, (size_t)n * sizeof *cols);
        p->n = n;
    }
    for (int i = 0; i < n; i++) {
        int k = cols[i];
        if (rebuild) {
            LVCOLUMNW c = {.mask = LVCF_WIDTH | LVCF_TEXT | LVCF_FMT,
                           .cx = MulDiv(layer_fields[k].width, GetDpiForWindow(list), 96),
                           .pszText = (LPWSTR)(p->layout && !i ? L"Layout View" : layer_fields[k].label),
                           .fmt = !i || k >= LC_TYPE ? LVCFMT_LEFT : LVCFMT_CENTER};
            ListView_InsertColumn(list, i, &c);
        }
        HDITEMW f = {.mask = HDI_FORMAT};
        if (Header_GetItem(header, i, &f)) {
            f.fmt &= ~(HDF_SORTUP | HDF_SORTDOWN);
            if (!p->layout && p->key == k)
                f.fmt |= p->reverse ? HDF_SORTDOWN : HDF_SORTUP;
            Header_SetItem(header, i, &f);
        }
    }
}
static int __cdecl layer_compare(void *ctx, const void *a, const void *b) {
    LayerPanel *p = ctx;
    Json *x = *(Json *const *)a, *y = *(Json *const *)b;
    int k = p->key;
    const char *key = layer_fields[k].key;
    double delta;
    if (k == LC_USED || k == LC_PLAN || k == LC_LOCK || k == LC_3D)
        delta = number(y, key, -1) - number(x, key, -1);
    else if (k == LC_WEIGHT || k == LC_TEXT)
        delta = number(x, key, 1e9) - number(y, key, 1e9);
    else
        delta = _stricmp(text(x, key), text(y, key));
    if (!delta)
        delta = _stricmp(text(x, "name"), text(y, "name"));
    return (p->reverse ? -1 : 1) * (delta < 0 ? -1 : delta > 0 ? 1 : 0);
}
static Json *layer_selection(HWND h, LayerPanel *p) {
    HWND list = GetDlgItem(h, 10);
    Json *keys = node(OBJECT);
    for (int i = ListView_GetNextItem(list, -1, LVNI_SELECTED); i >= 0;
         i = ListView_GetNextItem(list, i, LVNI_SELECTED)) {
        Json *r = at(p->rows, i);
        if (*id(r))
            setbool(keys, id(r), true);
    }
    return keys;
}
static const char *layer_value(Json *row, int k, char buf[128]) {
    const char *key = layer_fields[k].key;
    if (!get(row, key))
        return "";
    switch (k) {
    case LC_USED:
        if (!num(row, key))
            return "";
        snprintf(buf, 128, "%d", (int)num(row, key));
        return buf;
    case LC_PLAN:
    case LC_LOCK:
    case LC_3D:
        return num(row, key) ? "On" : "Off";
    case LC_WEIGHT:
        snprintf(buf, 128, "%.0f", num(row, key) * 10);
        return buf;
    case LC_TEXT:
        plan_length(buf, num(row, key), plan());
        return buf;
    default:
        return text(row, key);
    }
}
static bool layer_match(const wchar_t *query, const char *name) {
    wchar_t s[1024];
    wide(s, COUNT(s), name);
    return !*query || FindNLSStringEx(LOCALE_NAME_USER_DEFAULT, FIND_FROMSTART | NORM_IGNORECASE, s, -1, query,
                                      -1, NULL, NULL, NULL, 0) >= 0;
}
static void layer_grid_data(HWND h, LayerPanel *p, const wchar_t *query) {
    Json *created = import_layers(plan());
    bool selected0 = selection_count() && IsDlgButtonChecked(h, 14) != BST_CHECKED;
    uint64_t stamp = layer_style_revision(&app.doc);
    if (!p->styles || p->doc != plan() || p->stamp != stamp) {
        drop(p->styles);
        drop(p->room_uses);
        p->room_uses = node(OBJECT);
        p->styles = plan_layer_styles(p->room_uses);
        p->doc = plan();
        p->stamp = stamp;
    }
    Json *stats = layer_counts(p->room_uses);
    for (int pass = 0; pass < 3; pass++) {
        Json *items = pass == 2 ? created : pass ? get(plan(), "userLayers") : get(app.lib.data, "layers");
        EACH (items, i) {
            Json *o = at(items, i);
            char key[512];
            layer_name(key, sizeof key, o, pass == 1);
            const char *name = text(o, "name"), *group = pass == 1 ? "User Defined" : text(o, "group");
            Json *use = get(stats, key), *style = get(p->styles, key);
            if (!layer_match(query, name) || (selected0 && !num(use, "selected")) ||
                (flag(app.prefs, "layersUsedOnly") && !num(use, "total") && !count(style)))
                continue;
            Json *r = push(p->rows, node(OBJECT));
            setstr(r, "id", key);
            setstr(r, "name", *name ? name : key);
            setstr(r, "group", *group ? group : "Other");
            setnum(r, "used", num(use, "total"));
            setnum(r, "here", num(use, "here"));
            setnum(r, "plan", visible(plan(), key, false));
            setnum(r, "locked", layer_locked(key));
            if (pass == 1 || flag(o, "has3d"))
                setnum(r, "d3", visible(plan(), key, true));
            if (style) {
                merge_fields(r, style);
                if (*text(style, "fill"))
                    setstr(r, "fillColor", text(style, "fill"));
                setstr(r, "fill",
                       flag(style, "hatch")   ? (*text(style, "fill") ? "Pattern + solid" : "Pattern")
                       : *text(style, "fill") ? "Solid"
                                              : "");
            }
        }
    }
    drop(created);
    drop(stats);
    if (count(p->rows) > 1)
        qsort_s(p->rows->child, (size_t)count(p->rows), sizeof(Json *), layer_compare, p);
}
static void sheet_grid_data(LayerPanel *p, Json *selection, const wchar_t *query) {
    int active = -1;
    Json *items = sheet_layer_items(&active), *sets = get(plan(), "layerSets");
    EACH (items, i) {
        Json *o = at(items, i);
        const char *name = text(o, "title");
        if (!*name)
            name = text(o, "text");
        if (!*name)
            name = sheet_item_name(o);
        if (!layer_match(query, name))
            continue;
        Json *r = push(p->rows, node(OBJECT));
        setnum(r, "index", i);
        setstr(r, "id", id(o));
        setstr(r, "name", name);
        setstr(r, "type", sheet_item_name(o));
        if (i == active)
            setbool(selection, id(o), true);
        if (is(o, "kind", "plan")) {
            Json *set = find_id(sets, text(o, "layerSetId"));
            setstr(r, "set", set ? text(set, "name") : "Active layer set");
            setstr(r, "setId", id(set));
        }
    }
}
static Json *selected_layer_row(HWND h, LayerPanel *p) {
    HWND list = GetDlgItem(h, 10);
    return ListView_GetSelectedCount(list) == 1 ? at(p->rows, ListView_GetNextItem(list, -1, LVNI_SELECTED))
                                                : NULL;
}
static void layer_grid_status(HWND h, LayerPanel *p) {
    HWND list = GetDlgItem(h, 10), sets = GetDlgItem(h, 11);
    Json *r = selected_layer_row(h, p), *all = get(plan(), "layerSets");
    int n = ListView_GetSelectedCount(list);
    EnableWindow(GetDlgItem(h, 20), n > 0);
    EnableWindow(GetDlgItem(h, 19), count(all) > 1);
    char message[1100];
    if (p->layout) {
        int selected_set = 0;
        EACH (all, i)
            if (is(r, "setId", id(at(all, i))))
                selected_set = i + 1;
        SendMessageW(sets, CB_SETCURSEL, selected_set, 0);
        EnableWindow(sets, r && get(r, "set"));
        snprintf(message, sizeof message, "%s",
                 !count(p->rows)      ? "No layout views to show."
                 : r && get(r, "set") ? "Choose a layer set for the selected plan view."
                                      : "Select a floor plan view on this page to change its layer set.");
    } else if (r) {
        char a[128], b[128];
        snprintf(message, sizeof message, "%s / %s\n%d objects, %d here. %s. %s.\n%s  %s  %s  %s  %s",
                 text(r, "group"), text(r, "name"), (int)num(r, "used"), (int)num(r, "here"),
                 num(r, "plan") ? "Shown" : "Hidden", num(r, "locked") ? "Locked" : "Unlocked",
                 text(r, "color"), text(r, "fill"), text(r, "lineStyle"), layer_value(r, LC_WEIGHT, a),
                 layer_value(r, LC_TEXT, b));
    } else if (n)
        snprintf(message, sizeof message, "%d layers selected.", n);
    else if (!count(p->rows))
        strcpy(message, "No layers match.");
    else
        snprintf(message, sizeof message, "%d layers. Double-click a layer name to find its objects.",
                 count(p->rows));
    wchar_t label[1100];
    wide(label, COUNT(label), message);
    SetDlgItemTextW(h, 21, label);
}
static void grid_size(HWND h, LayerPanel *p) {
    RECT r;
    GetClientRect(h, &r);
    int w = (int)fmax(40, r.right - 8), bottom = r.bottom - 4;
    int row = MulDiv(25, GetDpiForWindow(h), 96), y = 4;
    bool controls = bottom >= 3 * row;
    bool follow = controls && !p->layout && selection_count() && bottom >= row * 5;
    bool details = bottom >= row * 8;
    bool buttons = !p->layout && bottom >= row * 6;
    int button_rows = w >= row * 13 ? 1 : 2;
    for (int i = 11; i <= 21; i++) {
        bool show = i == 14 ? follow : i == 21 ? details : i >= 15 ? buttons : controls;
        ShowWindow(GetDlgItem(h, i), show ? SW_SHOWNA : SW_HIDE);
    }
    if (controls) {
        MoveWindow(GetDlgItem(h, 11), 4, y, w - row - 3, row * 10, TRUE);
        MoveWindow(GetDlgItem(h, 12), 4 + w - row, y, row, row, TRUE);
        y += row + 3;
        MoveWindow(GetDlgItem(h, 13), 4, y, w, row, TRUE);
        y += row + 3;
    }
    if (follow) {
        MoveWindow(GetDlgItem(h, 14), 4, y, w, row, TRUE);
        y += row + 2;
    }
    if (details) {
        int height = (int)fmin(row * 3, bottom / 4);
        bottom -= height;
        MoveWindow(GetDlgItem(h, 21), 4, bottom, w, height, TRUE);
        bottom -= 3;
    }
    if (buttons) {
        int n = 6 / button_rows;
        bottom -= (row + 3) * button_rows;
        for (int i = 0; i < 6; i++) {
            int left = w * (i % n) / n;
            MoveWindow(GetDlgItem(h, 15 + i), 4 + left, bottom + (row + 3) * (i / n),
                       w * (i % n + 1) / n - left - 2, row, TRUE);
        }
    }
    MoveWindow(GetDlgItem(h, 10), 4, y, w, (int)fmax(15, bottom - y), TRUE);
}
void refresh_layer_panel(HWND h) {
    LayerPanel *p = h ? (LayerPanel *)GetWindowLongPtrW(h, DWLP_USER) : NULL;
    if (!p || p->updating || !plan() || app.printing)
        return;
    p->updating = true;
    HWND list = GetDlgItem(h, 10), combo = GetDlgItem(h, 11);
    bool layout = workspace_active() && workspace_find(SHEETS) == workspace_active();
    Json *keep = layout || p->layout || p->doc != plan() ? node(OBJECT) : layer_selection(h, p);
    p->layout = layout;
    int top = ListView_GetTopIndex(list);
    SendMessageW(list, WM_SETREDRAW, FALSE, 0);
    ListView_DeleteAllItems(list);
    LONG_PTR style = GetWindowLongPtrW(list, GWL_STYLE);
    SetWindowLongPtrW(list, GWL_STYLE, layout ? style | LVS_SINGLESEL : style & ~LVS_SINGLESEL);
    layer_columns(list, p);
    SendMessageW(combo, CB_RESETCONTENT, 0, 0);
    Json *all = get(plan(), "layerSets");
    if (layout)
        SendMessageW(combo, CB_ADDSTRING, 0, (LPARAM)L"Active layer set");
    EACH (all, i) {
        wchar_t name[512];
        wide(name, COUNT(name), text(at(all, i), "name"));
        SendMessageW(combo, CB_ADDSTRING, 0, (LPARAM)name);
        if (!layout && is(plan(), "activeLayerSet", id(at(all, i))))
            SendMessageW(combo, CB_SETCURSEL, i, 0);
    }
    EnableWindow(combo, TRUE);
    wchar_t query[256];
    GetDlgItemTextW(h, 13, query, COUNT(query));
    drop(p->rows);
    p->rows = node(ARRAY);
    if (layout)
        sheet_grid_data(p, keep, query);
    else
        layer_grid_data(h, p, query);
    int selected0 = -1;
    EACH (p->rows, i) {
        Json *row = at(p->rows, i);
        for (int j = 0; j < p->n; j++) {
            wchar_t value[1024];
            char buf[128];
            int field = p->columns[j];
            bool check = field == LC_PLAN || field == LC_3D || field == LC_LOCK;
            wide(value, COUNT(value), check ? "" : layer_value(row, field, buf));
            if (!j) {
                LVITEMW entry = {.mask = LVIF_TEXT, .iItem = i, .pszText = value};
                ListView_InsertItem(list, &entry);
            } else
                ListView_SetItemText(list, i, j, value);
        }
        if (get(keep, id(row))) {
            ListView_SetItemState(list, i, LVIS_SELECTED | (selected0 < 0 ? LVIS_FOCUSED : 0),
                                  LVIS_SELECTED | LVIS_FOCUSED);
            if (selected0 < 0)
                selected0 = i;
        }
    }
    drop(keep);
    layer_grid_status(h, p);
    grid_size(h, p);
    if (top > 0 && top < count(p->rows)) {
        RECT row;
        if (ListView_GetItemRect(list, 0, &row, LVIR_BOUNDS))
            ListView_Scroll(list, 0, (row.bottom - row.top) * top);
    }
    if (selected0 >= 0 && layout)
        ListView_EnsureVisible(list, selected0, FALSE);
    p->updating = false;
    SendMessageW(list, WM_SETREDRAW, TRUE, 0);
    InvalidateRect(list, NULL, TRUE);
}
static void find_grid_rows(HWND h, LayerPanel *p) {
    Json *wanted = layer_selection(h, p);
    bool off = count(wanted) == 1 && !visible(plan(), at(wanted, 0)->key, false);
    int n = find_layers(wanted);
    drop(wanted);
    if (n <= 0)
        notice(n ? L"More than 4,096 objects are on these layers."
                 : L"No unlocked objects were found on these layers.");
    else {
        zoom_to_selection();
        if (off)
            SetWindowTextW(app.status, L"The selected layer is hidden in plan view.");
    }
}
static void grid_toggle(Json *keys, int k, bool on) {
    EACH (keys, i) {
        const char *key = at(keys, i)->key;
        if (k == LC_LOCK)
            set_layer_locked(key, on);
        else if (k == LC_3D) {
            if (flag(layer_entry(key), "has3d") || !strncmp(key, "user:", 5))
                setbool(visibility(plan(), true), key, on);
        } else if (k == LC_PLAN)
            setbool(visibility(plan(), false), key, on);
    }
    if (count(keys)) {
        snprintf(app.action, sizeof app.action, "Change layer %s", k == LC_LOCK ? "lock" : "visibility");
        changed(true);
    }
}
static void grid_popup(HWND h, LayerPanel *p, POINT at0) {
    HWND list = GetDlgItem(h, 10);
    if (at0.x == -1 && at0.y == -1) {
        int row = ListView_GetNextItem(list, -1, LVNI_SELECTED);
        RECT cell = {0};
        if (row >= 0 && ListView_GetItemRect(list, row, &cell, LVIR_LABEL)) {
            at0.x = cell.left;
            at0.y = cell.bottom;
            ClientToScreen(list, &at0);
        } else {
            GetWindowRect(GetDlgItem(h, 12), &cell);
            at0.x = cell.left;
            at0.y = cell.bottom;
        }
    }
    HMENU menu = CreatePopupMenu();
    Json *r = selected_layer_row(h, p), *keys = layer_selection(h, p);
    if (!p->layout) {
        if (count(keys)) {
            AppendMenuW(menu, MF_STRING, 1, L"Find Objects on Selected Layers");
            AppendMenuW(menu, MF_STRING, 2, L"Show in Plan");
            AppendMenuW(menu, MF_STRING, 3, L"Hide in Plan");
            AppendMenuW(menu, MF_STRING, 4, L"Show in 3D");
            AppendMenuW(menu, MF_STRING, 5, L"Hide in 3D");
            AppendMenuW(menu, MF_STRING, 6, L"Lock Selected Layers");
            AppendMenuW(menu, MF_STRING, 7, L"Unlock Selected Layers");
            if (r) {
                AppendMenuW(menu, MF_STRING, 8, L"Layer Properties...");
                if (app.sel)
                    AppendMenuW(menu, MF_STRING, 9, L"Move Selection to This Layer");
            }
            AppendMenuW(menu, MF_SEPARATOR, 0, NULL);
        }
        AppendMenuW(menu, MF_STRING, 10, L"New Layer...");
        AppendMenuW(menu, MF_STRING, 11, L"Manage Layer Sets...");
        AppendMenuW(menu, MF_STRING | (flag(app.prefs, "layersUsedOnly") ? MF_CHECKED : 0), 12,
                    L"Only Layers in Use");
        AppendMenuW(menu, MF_STRING | (IsDlgButtonChecked(h, 14) != BST_CHECKED ? MF_CHECKED : 0), 13,
                    L"Follow Selection");
        HMENU cols = CreatePopupMenu();
        for (int i = LC_COLOR; i <= LC_3D; i++)
            AppendMenuW(cols, MF_STRING | (layer_column(i) ? MF_CHECKED : 0), 100 + i, layer_fields[i].label);
        AppendMenuW(menu, MF_POPUP, (UINT_PTR)cols, L"Columns");
    }
    AppendMenuW(menu, MF_STRING, 14, L"Group Layers in a Tree");
    int cmd = native_popup(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, at0.x, at0.y, h);
    DestroyMenu(menu);
    switch (cmd) {
    case 1:
        find_grid_rows(h, p);
        break;
    case 2:
    case 3:
    case 4:
    case 5:
    case 6:
    case 7:
        grid_toggle(keys, cmd <= 3 ? LC_PLAN : cmd <= 5 ? LC_3D : LC_LOCK, !(cmd & 1));
        break;
    case 8:
        if (count(keys) == 1)
            layer_properties(at(keys, 0)->key);
        break;
    case 9:
        if (count(keys) == 1 && app.sel) {
            for (int i = 0; i < selection_count(); i++)
                assign_layer(selected_at(i), at(keys, 0)->key);
            changed(true);
        }
        break;
    case 10:
        new_layer(false);
        break;
    case 11:
        layer_presets();
        break;
    case 12:
        setbool(app.prefs, "layersUsedOnly", !flag(app.prefs, "layersUsedOnly"));
        break;
    case 13:
        CheckDlgButton(h, 14, IsDlgButtonChecked(h, 14) == BST_CHECKED ? BST_UNCHECKED : BST_CHECKED);
        setbool(app.prefs, "layersSelectedOnly", IsDlgButtonChecked(h, 14) != BST_CHECKED);
        break;
    case 14:
        SendMessageW(GetParent(h), LAYER_MODE, TRUE, 0);
        break;
    default:
        if (cmd >= 100 + LC_COLOR && cmd <= 100 + LC_3D)
            toggle_column(cmd - 100);
    }
    drop(keys);
    if (cmd == 12 || cmd == 13 || cmd >= 100) {
        preferences_save();
        refresh_layer_panel(h);
    }
}
static INT_PTR draw_layer_cells(HWND h, LayerPanel *p, NMLVCUSTOMDRAW *draw) {
    LRESULT result = CDRF_DODEFAULT;
    if (draw->nmcd.dwDrawStage == CDDS_PREPAINT)
        result = CDRF_NOTIFYITEMDRAW;
    else if (draw->nmcd.dwDrawStage == CDDS_ITEMPREPAINT)
        result = CDRF_NOTIFYPOSTPAINT;
    else if (draw->nmcd.dwDrawStage == CDDS_ITEMPOSTPAINT) {
        HWND list = draw->nmcd.hdr.hwndFrom;
        HDC dc = draw->nmcd.hdc;
        int i = (int)draw->nmcd.dwItemSpec;
        Json *r = at(p->rows, i);
        int side = MulDiv(13, GetDpiForWindow(h), 96);
        HTHEME theme = OpenThemeData(list, L"Button");
        for (int j = 1; j < p->n; j++) {
            int k = p->columns[j];
            const char *field = layer_fields[k].key;
            RECT rect;
            if (!get(r, field) || !ListView_GetSubItemRect(list, i, j, LVIR_BOUNDS, &rect))
                continue;
            int size = (int)fmin(side, fmin(rect.bottom - rect.top - 2, rect.right - rect.left - 2));
            if (size <= 0)
                continue;
            int left = (rect.left + rect.right - size) / 2, top = (rect.top + rect.bottom - size) / 2;
            RECT box = {left, top, left + size, top + size};
            if (k == LC_PLAN || k == LC_LOCK || k == LC_3D) {
                bool checked = num(r, field) != 0;
                if (!theme ||
                    FAILED(DrawThemeBackground(theme, dc, BP_CHECKBOX,
                                               checked ? CBS_CHECKEDNORMAL : CBS_UNCHECKEDNORMAL, &box, NULL)))
                    DrawFrameControl(dc, &box, DFC_BUTTON, DFCS_BUTTONCHECK | (checked ? DFCS_CHECKED : 0));
            } else if (k == LC_COLOR || k == LC_FILL) {
                const char *hex = text(r, k == LC_COLOR ? "color" : "fillColor");
                if (!*hex && !flag(r, "hatch"))
                    continue;
                size = (int)fmin(size, rect.right - rect.left - 4);
                if (size < 2)
                    continue;
                box.left = rect.left + 2;
                box.right = box.left + size;
                uint32_t rgb0 = color(hex, 0xd0d0d0);
                COLORREF ink = RGB(rgb0 >> 16, rgb0 >> 8, rgb0);
                HBRUSH brush = k == LC_FILL && flag(r, "hatch") ? CreateHatchBrush(HS_FDIAGONAL, ink)
                                                                : CreateSolidBrush(ink);
                FillRect(dc, &box, brush);
                FrameRect(dc, &box, GetSysColorBrush(COLOR_WINDOWFRAME));
                DeleteObject(brush);
            }
        }
        if (theme)
            CloseThemeData(theme);
    }
    SetWindowLongPtrW(h, DWLP_MSGRESULT, result);
    return TRUE;
}
static void layer_cell(HWND h, LayerPanel *p, NMITEMACTIVATE *e) {
    Json *r = at(p->rows, e->iItem);
    if (!r || e->iSubItem < 0 || e->iSubItem >= p->n)
        return;
    int k = p->columns[e->iSubItem];
    bool twice = e->hdr.code == NM_DBLCLK;
    if (p->layout) {
        int index = (int)num(r, "index");
        if (choose_sheet_layer(index, NULL) && k == LC_SET && IsWindowEnabled(GetDlgItem(h, 11)))
            SetFocus(GetDlgItem(h, 11));
    } else if (k == LC_PLAN || k == LC_LOCK || k == LC_3D) {
        if (!twice && get(r, layer_fields[k].key)) {
            Json *keys = node(OBJECT);
            setbool(keys, id(r), true);
            grid_toggle(keys, k, !num(r, layer_fields[k].key));
            drop(keys);
        }
    } else if (twice && (k == LC_NAME || k == LC_USED))
        find_grid_rows(h, p);
    else if (twice)
        layer_properties(id(r));
}
static INT_PTR CALLBACK layer_grid_proc(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    LayerPanel *p = (LayerPanel *)GetWindowLongPtrW(h, DWLP_USER);
    if (msg == WM_INITDIALOG) {
        p = (LayerPanel *)lp;
        SetWindowLongPtrW(h, DWLP_USER, lp);
        p->updating = true;
        SendDlgItemMessageW(h, 13, EM_SETLIMITTEXT, 255, 0);
        SendDlgItemMessageW(h, 13, EM_SETCUEBANNER, TRUE, (LPARAM)L"Filter by name");
        ListView_SetExtendedListViewStyle(GetDlgItem(h, 10),
                                          LVS_EX_FULLROWSELECT | LVS_EX_LABELTIP | LVS_EX_DOUBLEBUFFER);
        CheckDlgButton(h, 14, option(app.prefs, "layersSelectedOnly", true) ? BST_UNCHECKED : BST_CHECKED);
        p->updating = false;
        return TRUE;
    }
    if (!p)
        return FALSE;
    if (msg == WM_DESTROY) {
        SetWindowLongPtrW(h, DWLP_USER, 0);
        drop(p->styles);
        drop(p->room_uses);
        drop(p->rows);
        free(p);
        return TRUE;
    }
    if (p->updating)
        return FALSE;
    if (msg == WM_SIZE) {
        grid_size(h, p);
        return TRUE;
    }
    if (msg == WM_CONTEXTMENU) {
        if ((HWND)wp == GetDlgItem(h, 13) || (HWND)wp == GetDlgItem(h, 11))
            return FALSE;
        grid_popup(h, p, (POINT){GET_X_LPARAM(lp), GET_Y_LPARAM(lp)});
        return TRUE;
    }
    if (msg == WM_NOTIFY) {
        NMHDR *n = (NMHDR *)lp;
        if (n->idFrom != 10)
            return FALSE;
        if (n->code == NM_CUSTOMDRAW && !p->layout)
            return draw_layer_cells(h, p, (NMLVCUSTOMDRAW *)lp);
        if (n->code == LVN_ITEMCHANGED)
            layer_grid_status(h, p);
        else if (n->code == LVN_COLUMNCLICK && !p->layout) {
            int col = ((NMLISTVIEW *)lp)->iSubItem;
            if (col >= 0 && col < p->n) {
                p->reverse = p->key == p->columns[col] && !p->reverse;
                p->key = p->columns[col];
                refresh_layer_panel(h);
            }
        } else if (n->code == NM_CLICK || n->code == NM_DBLCLK)
            layer_cell(h, p, (NMITEMACTIVATE *)lp);
        else
            return FALSE;
        return TRUE;
    }
    if (msg != WM_COMMAND)
        return FALSE;
    int cmd = LOWORD(wp), event = HIWORD(wp);
    if (cmd == 13 && event == EN_CHANGE)
        refresh_layer_panel(h);
    else if (cmd == 11 && event == CBN_SELCHANGE) {
        int i = (int)SendDlgItemMessageW(h, 11, CB_GETCURSEL, 0, 0);
        Json *all = get(plan(), "layerSets");
        if (p->layout) {
            Json *r = selected_layer_row(h, p);
            if (r && get(r, "set") && i >= 0 && i <= count(all))
                choose_sheet_layer((int)num(r, "index"), i ? id(at(all, i - 1)) : "");
        } else if (at(all, i))
            layer_set_action(i + 4, false);
    } else if (cmd == 12 && event == BN_CLICKED) {
        RECT button;
        GetWindowRect(GetDlgItem(h, 12), &button);
        grid_popup(h, p, (POINT){button.left, button.bottom});
    } else if (cmd == 14 && event == BN_CLICKED) {
        setbool(app.prefs, "layersSelectedOnly", IsDlgButtonChecked(h, 14) != BST_CHECKED);
        preferences_save();
        refresh_layer_panel(h);
    } else if (cmd >= 15 && cmd <= 20 && !p->layout && event == BN_CLICKED) {
        if (cmd == 15) {
            p->updating = true;
            ListView_SetItemState(GetDlgItem(h, 10), -1, LVIS_SELECTED, LVIS_SELECTED);
            p->updating = false;
            layer_grid_status(h, p);
        } else if (cmd == 20)
            find_grid_rows(h, p);
        else
            layer_set_action(cmd <= 17 ? 0 : cmd == 18 ? 1 : 3, cmd == 17);
    } else
        return FALSE;
    return TRUE;
}
HWND create_layer_panel(HWND host) {
    LayerPanel *p = calloc(1, sizeof *p);
    if (!p)
        return NULL;
    HWND h = CreateDialogParamW(app.instance, MAKEINTRESOURCEW(220), host, layer_grid_proc, (LPARAM)p);
    if (!h)
        free(p);
    else {
        SetWindowLongPtrW(h, GWLP_ID, 220);
        theme_apply(h);
    }
    return h;
}
bool layer_panel_key(HWND h, MSG *m) {
    LayerPanel *p = (LayerPanel *)GetWindowLongPtrW(h, DWLP_USER);
    if (!p || m->message != WM_KEYDOWN || !IsChild(h, m->hwnd))
        return false;
    bool ctrl = GetKeyState(VK_CONTROL) < 0, shift = GetKeyState(VK_SHIFT) < 0;
    HWND search = GetDlgItem(h, 13), list = GetDlgItem(h, 10);
    int key = (int)m->wParam;
    if (key == VK_ESCAPE) {
        if (m->hwnd == search && GetWindowTextLengthW(search))
            SetWindowTextW(search, L"");
        else
            SetFocus(workspace_active() ? workspace_active() : app.view == PLAN_VIEW ? app.canvas : app.gl);
    } else if (key == VK_F5) {
        drop(p->styles);
        p->styles = NULL;
        refresh_layer_panel(h);
    } else if (ctrl && key == 'F') {
        SetFocus(search);
        SendMessageW(search, EM_SETSEL, 0, -1);
    } else if (ctrl && key == 'A' && m->hwnd == search)
        SendMessageW(search, EM_SETSEL, 0, -1);
    else if (ctrl && key == 'A' && !p->layout && m->hwnd == list)
        SendMessageW(h, WM_COMMAND, 15, 0);
    else if (key == VK_RETURN && m->hwnd == search)
        SetFocus(list);
    else if (key == VK_RETURN && m->hwnd == list) {
        if (p->layout) {
            Json *r = selected_layer_row(h, p);
            if (r)
                choose_sheet_layer((int)num(r, "index"), NULL);
        } else if (ListView_GetSelectedCount(list))
            find_grid_rows(h, p);
    } else if (m->hwnd == list && !p->layout && key == VK_SPACE) {
        int k = ctrl ? LC_LOCK : shift ? LC_3D : LC_PLAN;
        Json *r = at(p->rows, ListView_GetNextItem(list, -1, LVNI_SELECTED)), *keys = layer_selection(h, p);
        if (r && !(m->lParam & (1L << 30)))
            grid_toggle(keys, k, !num(r, layer_fields[k].key));
        drop(keys);
    } else if (ctrl && key == 'S')
        return false;
    else if (!IsDialogMessageW(h, m)) {
        TranslateMessage(m);
        DispatchMessageW(m);
    }
    return true;
}
