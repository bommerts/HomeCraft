#include "desktop.h"

static Json *electrical(Json *p) {
    return get(settings(p), "electrical");
}
static Json *devices(void) {
    return get(app.lib.data, "items");
}
Json *device_meta(Json *o) {
    return get(definition(app.lib, o), "electrical");
}
bool device_connectable(Json *o) {
    return !is(o, "catalogId", "el-added-light") && (device_meta(o) || has_lights(o));
}
Json *electrical_slot(Json *p, const char *key) {
    Json *it = get(devices(), text(get(electrical(p), "library"), key));
    if (!it)
        it = get(devices(), text(property(app.lib.data, "electrical.defaults.library"), key));
    return it;
}
void device_defaults(Json *p, Json *o, const char *key) {
    Json *props = get(get(electrical(p), "libraryProps"), key);
    if (props && count(props))
        merge_fields(ensure(o, "props", OBJECT), props);
}
bool device_fits_slot(Json *it, const char *slot) {
    if (!it || !*slot || is(it, "id", "el-added-light"))
        return false;
    Json *m = get(it, "electrical");
    bool wall = is(it, "mount", "wall"), ceiling = is(it, "mount", "ceiling");
    if (!strncmp(slot, "light", 5)) {
        if (!count(get(it, "lights")) || (!m && _strnicmp(text(it, "category"), "lighting", 8)))
            return false;
        if (SAME(slot, "lightCeiling") || SAME(slot, "lightSink"))
            return ceiling;
        if (SAME(slot, "lightWall") || SAME(slot, "lightExterior"))
            return wall;
        return SAME(slot, "lightPath") && !wall && !ceiling;
    }
    if (!strncmp(slot, "switch", 6))
        return is(m, "kind", "switch") || (wall && is(m, "kind", "device") &&
                                           (is(it, "id", "el-thermostat") || is(it, "id", "el-doorbell")));
    if (SAME(slot, "outletFloor"))
        return is(m, "kind", "outlet") && is(it, "mount", "floor");
    return !strncmp(slot, "outlet", 6) && wall && (is(m, "kind", "outlet") || is(m, "kind", "jack"));
}
bool select_device_default(Json *cfg, const char *key, Json *it, Json *props) {
    if (!cfg || !device_fits_slot(it, key))
        return false;
    Json *library = ensure(cfg, "library", OBJECT), *properties = ensure(cfg, "libraryProps", OBJECT);
    if (!library || !properties)
        return false;
    bool different = !is(library, key, id(it));
    setstr(library, key, id(it));
    if (props) {
        Json *saved = node(OBJECT);
        const char *names[] = {"lumens", "kelvin", "autoType", "lightSources", "brightness"};
        for (int j = 0; j < COUNT(names); j++) {
            const char *name = names[j];
            if (get(props, name))
                put(saved, name, copy(get(props, name)));
        }
        if (count(saved))
            put(properties, key, saved);
        else {
            drop(saved);
            unset(properties, key);
        }
    } else if (different)
        unset(properties, key);
    return true;
}
const char *device_slot(Json *o, bool exterior) {
    Json *m = device_meta(o), *it = definition(app.lib, o);
    if (!it || is(o, "catalogId", "el-added-light"))
        return NULL;
    if (is(m, "kind", "switch"))
        return exterior ? "switchExterior" : "switch";
    if (is(m, "kind", "outlet") || is(m, "kind", "jack")) {
        if (is(it, "mount", "floor"))
            return "outletFloor";
        if (!is(it, "mount", "wall"))
            return NULL;
        if (get(m, "circuit"))
            return "outlet220";
        if (exterior)
            return "outletExterior";
        return strstr(id(it), "gfci") || strstr(id(it), "gfi") ? "outletGfci" : "outlet110";
    }
    const char *key = is(it, "mount", "ceiling") ? "lightCeiling"
                      : is(it, "mount", "wall")  ? (exterior ? "lightExterior" : "lightWall")
                                                 : "lightPath";
    return device_fits_slot(it, key) ? key : NULL;
}
bool electrical_set_default(Json *p, Json *o, bool exterior) {
    if (!o)
        return false;
    if (get(o, "from") && get(o, "to") && SAME(entity_group(p, o), "wires")) {
        Json *cfg = ensure(settings(p), "electrical", OBJECT);
        setnum(cfg, "curvature", clamp(fabs(number(o, "bow", number(cfg, "curvature", .2))), 0, 1));
        return true;
    }
    const char *key = device_slot(o, exterior);
    if (!key)
        return false;
    Json *cfg = ensure(settings(p), "electrical", OBJECT);
    if (!get(o, "props"))
        unset(get(cfg, "libraryProps"), key);
    return select_device_default(cfg, key, definition(app.lib, o), get(o, "props"));
}
static bool exterior_device(Json *o) {
    int index = room_at(&app.faces, device_anchor(o));
    if (index < 0)
        return true;
    const char *kind = room_kind(app.lib, plan(), app.faces.room[index].tag);
    return SAME(kind, "exterior") || SAME(kind, "porch");
}
bool convertible_outlet(Json *o, bool to_gfci) {
    Json *m = device_meta(o);
    if (!is(m, "kind", "outlet") || !is(m, "mount", "wall") || get(m, "circuit"))
        return false;
    bool gfci = is(o, "catalogId", "el-outlet-wp") || strstr(text(o, "catalogId"), "gfci") != NULL;
    return gfci != to_gfci;
}
static V front(Json *o) {
    return rotate(v(0, 1), num(o, "rotation"));
}
static V back(Json *o) {
    return sub(xy(o), mul(front(o), num(o, "depth") * .5));
}
V device_anchor(Json *o) {
    return is(definition(app.lib, o), "mount", "wall") ? add(back(o), mul(front(o), 5.8)) : xy(o);
}
static bool wall_device_host(Json *w) {
    return w && length(vec(w)) >= 1 && !is(w, "kind", "divider") && !is(w, "kind", "slab-footing") &&
           !is(w, "kind", "railing") && !is(w, "kind", "deck-railing");
}
typedef struct {
    Json *wall;
    double side, x, distance;
} Socket;
static Socket on_face(Json *o, Json *w, double thickness, double tolerance) {
    V u = unit(vec(w)), delta = sub(back(o), pt(w, "a"));
    double d = cross(u, delta), side = (fabs(d) > .000001 ? d : cross(u, front(o))) >= 0 ? 1 : -1;
    double gap = fabs(fabs(d) - thickness * .5), x = dot(delta, u);
    if (!w || length(vec(w)) < 1 || gap > tolerance || cross(u, front(o)) * side < .9 || x < -.5 ||
        x > length(vec(w)) + .5)
        return (Socket){0};
    return (Socket){w, side, x, gap};
}
static Socket find_face(Json *p, Json *o, double tolerance) {
    Socket best = {0};
    Json *walls = get(p, "walls");
    EACH (walls, i) {
        Json *w = at(walls, i);
        if (!is(w, "levelId", text(o, "levelId")) || !wall_device_host(w))
            continue;
        Socket s = on_face(o, w, num(w, "thickness"), tolerance);
        if (s.wall && (!best.wall || s.distance < best.distance))
            best = s;
    }
    return best;
}
void attach_device(Json *o, Json *w, double side, double x) {
    double len = length(vec(w)), half = fmin(.5 * num(o, "width") + .5, len * .5);
    V n = mul(perp(unit(vec(w))), side),
      q = add(along(w, clamp(x, half, len - half)), mul(n, .5 * (num(w, "thickness") + num(o, "depth"))));
    setxy(o, v(round(q.x * 1000) / 1000, round(q.y * 1000) / 1000));
    setnum(o, "rotation", atan2(-n.x, n.y));
    Json *ref = ensure(o, "elecWall", OBJECT);
    setstr(ref, "wall", id(w));
    setpt(ref, "a", pt(w, "a"));
    setpt(ref, "b", pt(w, "b"));
    setnum(ref, "t", num(w, "thickness"));
}
static bool follow(Json *p, Json *o, bool migration) {
    if (!is(device_meta(o), "mount", "wall")) {
        unset(o, "elecWall");
        return true;
    }
    Json *ref = get(o, "elecWall"), *w = find_id(get(p, "walls"), text(ref, "wall"));
    Socket placed = on_face(o, ref, num(ref, "t"), .75);
    bool attached = placed.wall && (!w || is(w, "levelId", text(o, "levelId")));
    if (attached && wall_device_host(w)) {
        V a = pt(w, "a"), b = pt(w, "b"), old_a = pt(ref, "a"), old_b = pt(ref, "b");
        bool same_a = dist(a, old_a) < .01, same_b = dist(b, old_b) < .01;
        if (same_a && same_b && fabs(num(ref, "t") - num(w, "thickness")) < .01)
            return true;
        double len = dist(a, b), old_len = dist(old_a, old_b);
        if (dist(a, old_b) < .01 && dist(b, old_a) < .01) {
            placed.x = len - placed.x;
            placed.side *= -1;
        } else if (same_b && !same_a)
            placed.x += len - old_len;
        else if (!same_a && fabs(len - old_len) >= .01)
            placed.x = dot(sub(back(o), a), unit(vec(w)));
        if (placed.x >= -.5 && placed.x <= len + .5) {
            attach_device(o, w, placed.side, placed.x);
            return true;
        }
    }
    Socket fit = find_face(p, o, attached && !w ? 12 : 1.5);
    if (fit.wall)
        attach_device(o, fit.wall, fit.side, fit.x);
    else if (attached && !w && !migration)
        return false;
    else if (attached && wall_device_host(w))
        attach_device(o, w, placed.side, placed.x);
    else
        unset(o, "elecWall");
    return true;
}
static void remove_device(Json *p, Json *o) {
    if (p == plan()) {
        if (selected(o))
            toggle_selection(o);
        if (app.wire == o || app.wire_press == o || app.wire_first == o)
            reset_wiring();
    }
    erase(p, o);
}
static bool unique_pair(Json *wires, int count0, const char *a, const char *b) {
    for (int i = 0; i < count0; i++) {
        Json *w = at(wires, i);
        if ((is(w, "from", a) && is(w, "to", b)) || (is(w, "from", b) && is(w, "to", a)))
            return false;
    }
    return true;
}
static void migrate_electrical(Json *p) {
    Json *d = property(app.lib.data, "electrical.defaults"), *s = settings(p);
    if (!d || !s)
        return;
    Json *cfg = get(s, "electrical");
    if (!cfg || cfg->kind != OBJECT)
        cfg = put(s, "electrical", node(OBJECT));
    if (get(cfg, "counterHeight") && !get(cfg, "aboveCabinet"))
        setnum(cfg, "aboveCabinet", clamp(number(cfg, "counterHeight", 42) - 36, 0, 60));
    unset(cfg, "counterHeight");
    EACH (d, i) {
        Json *v0 = at(d, i), *value = get(cfg, v0->key);
        if (!value || (v0->kind != NIL && value->kind != v0->kind))
            put(cfg, v0->key, copy(v0));
    }
    const struct {
        const char *key;
        double lo, hi;
    } ranges[] = {{"outletHeight", 2, 120}, {"switchHeight", 2, 120}, {"aboveCabinet", 0, 60},
                  {"cabinetSide", 2, 96},   {"garageHeight", 2, 120}, {"curvature", 0, 1}};
    for (int i = 0; i < COUNT(ranges); i++) {
        const char *key = ranges[i].key;
        setnum(cfg, key, clamp(number(cfg, key, num(d, key)), ranges[i].lo, ranges[i].hi));
    }
    if (!is(cfg, "lineStyle", "solid") && !is(cfg, "lineStyle", "dashed") && !is(cfg, "lineStyle", "dotted"))
        setstr(cfg, "lineStyle", text(d, "lineStyle"));
    const char *color0 = text(cfg, "lineColor");
    size_t digits = color0[0] == '#' ? strspn(color0 + 1, "0123456789abcdefABCDEF") : 0;
    if (digits < 3 || digits > 8 || color0[digits + 1])
        setstr(cfg, "lineColor", text(d, "lineColor"));
    Json *lib = get(cfg, "library"), *props = get(cfg, "libraryProps"), *defs = get(d, "library");
    EACH (defs, i) {
        const char *key = at(defs, i)->key;
        if (!*text(lib, key))
            setstr(lib, key, text(defs, key));
    }
    for (int i = count(props) - 1; i >= 0; i--)
        if (at(props, i)->kind != OBJECT || !get(defs, at(props, i)->key))
            remove_at(props, i);
    Json *sets = get(p, "layerSets");
    if (!find_id(sets, "electrical-plan")) {
        Json *template0 = get(at(get(app.lib.data, "templates"), 0), "plan");
        Json *original = find_id(get(template0, "layerSets"), "electrical-plan");
        if (original)
            push(sets, copy(original));
    }
    Json *lights = get(p, "lightSets");
    if (!lights || lights->kind != ARRAY)
        put(p, "lightSets", node(ARRAY));
}
typedef struct {
    Json *object;
    int group, load;
    bool is_switch, source;
} Device;
typedef struct {
    const char *id;
    int i;
} Lookup;
typedef struct {
    int a, b;
} Connection;
typedef struct {
    Device *device;
    Lookup *index;
    Connection *edge;
    int n, m;
} Circuit;
static int index_order(const void *a, const void *b) {
    return strcmp(((const Lookup *)a)->id, ((const Lookup *)b)->id);
}
static int device_index(Circuit *c, const char *key) {
    Lookup probe = {key, 0};
    Lookup *result = c->n ? bsearch(&probe, c->index, (size_t)c->n, sizeof(Lookup), index_order) : NULL;
    return result ? result->i : -1;
}

// The clipboard holds only the selected fixtures' states. A cut also remembers
// wires to stationary devices, which can be restored only in the source plan.
static Circuit index_devices(Json *items) {
    Circuit index = {0};
    index.index = resize(NULL, (size_t)count(items) * sizeof(Lookup));
    EACH (items, i) {
        const char *key = id(at(items, i));
        if (*key)
            index.index[index.n++] = (Lookup){key, i};
    }
    if (index.n > 1)
        qsort(index.index, (size_t)index.n, sizeof(Lookup), index_order);
    return index;
}

void clip_devices(Json *clip, Json *p, bool cutting) {
    Json *items = get(clip, "objects");
    if (!count(items))
        return;
    Circuit index = index_devices(items);
    Json *wires = get(p, "wires"), *out = get(clip, "wires");
    EACH (wires, i) {
        Json *wire = at(wires, i);
        bool a = device_index(&index, text(wire, "from")) >= 0, b = device_index(&index, text(wire, "to")) >= 0;
        if (!(cutting ? (a || b) : (a && b)))
            continue;
        push(out, copy(wire));
        clip_appearance(clip, "wires", wire, wire);
        if (!a || !b)
            setbool(ensure(clip, "externalDevices", OBJECT), text(wire, a ? "to" : "from"), true);
    }
    Json *sets = get(p, "lightSets");
    EACH (sets, i) {
        Json *set = at(sets, i), *saved = NULL;
        for (int field0 = 0; field0 < 2; field0++) {
            const char *key = field0 ? "brightness" : "on";
            Json *list = get(set, key);
            EACH (list, j) {
                Json *state = at(list, j);
                if (!state->key || device_index(&index, state->key) < 0)
                    continue;
                if (!saved)
                    saved = ensure(ensure(clip, "lightStates", OBJECT), id(set), OBJECT);
                push(ensure(saved, key, OBJECT), copy(state));
            }
        }
    }
    free(index.index);
}

void paste_light_states(Json *p, Json *clip, Json *ids) {
    Json *states = get(clip, "lightStates");
    EACH (states, i) {
        Json *state = at(states, i), *set = find_id(get(p, "lightSets"), state->key);
        if (!set)
            continue;
        for (int field0 = 0; field0 < 2; field0++) {
            const char *key = field0 ? "brightness" : "on";
            Json *list = get(state, key);
            EACH (list, j) {
                Json *entry = at(list, j);
                const char *to = text(ids, entry->key);
                if (*to)
                    put(ensure(set, key, OBJECT), to, copy(entry));
            }
        }
    }
}
typedef struct {
    int a, b, order;
} DevicePair;
static int pair_order(const void *a, const void *b) {
    const DevicePair *x = a, *y = b;
    return x->a != y->a ? x->a - y->a : x->b != y->b ? x->b - y->b : x->order - y->order;
}
static void compact_connections(Json *p, Json *wires, const bool *keep, bool removed) {
    int n = count(wires);
    if (!n)
        return;
    // Clear references while every entity in the document is still alive.
    if (removed || count(get(p, "objectLayers"))) {
        EACH (wires, i)
            if (!keep[i] && *id(at(wires, i))) {
                if (removed)
                    clear_entity_bindings(p, at(wires, i));
                else
                    clear_layer(p, at(wires, i));
            }
    }
    int dest = 0;
    for (int i = 0; i < n; i++) {
        Json *w = at(wires, i);
        if (keep[i])
            wires->child[dest++] = w;
        else {
            if (p == plan() && selected(w))
                toggle_selection(w);
            drop(w);
        }
    }
    wires->n = dest;
}
static void clean_connections(Json *p, Circuit *index) {
    Json *wires = get(p, "wires"), *items = get(p, "objects");
    int n = count(wires);
    if (!n)
        return;
    DevicePair *pairs = resize(NULL, (size_t)n * sizeof(*pairs));
    bool *keep = resize(NULL, (size_t)n * sizeof(*keep));
    int m = 0;
    EACH (wires, i) {
        Json *w = at(wires, i);
        int a = device_index(index, text(w, "from")), b = device_index(index, text(w, "to"));
        keep[i] = false;
        if (a < 0 || b < 0 || a == b || !is(at(items, a), "levelId", text(at(items, b), "levelId")))
            continue;
        pairs[m++] = (DevicePair){a < b ? a : b, a < b ? b : a, i};
    }
    // Sort by endpoints and input position. The first copy owns the bend and label.
    if (m > 1)
        qsort(pairs, (size_t)m, sizeof(*pairs), pair_order);
    for (int i = 0; i < m; i++) {
        DevicePair pair = pairs[i];
        if (i && pairs[i - 1].a == pair.a && pairs[i - 1].b == pair.b)
            continue;
        keep[pair.order] = true;
        Json *w = at(wires, pair.order);
        if (!*id(w))
            assign_entity_id(w, "wires");
        const char *level = text(at(items, pair.a), "levelId");
        if (!is(w, "levelId", level))
            setstr(w, "levelId", level);
        if (get(w, "bow"))
            setnum(w, "bow", clamp(num(w, "bow"), -1, 1));
    }
    compact_connections(p, wires, keep, false);
    free(keep);
    free(pairs);
}
void normalize_electrical(Json *p, bool migration) {
    if (migration)
        migrate_electrical(p);
    Json *items = get(p, "objects"), *wires = get(p, "wires"), *cfg = electrical(p),
         *sets = get(p, "lightSets");
    if (get(app.lib.data, "electrical"))
        for (int i = count(items) - 1; i >= 0; i--) {
            Json *o = at(items, i);
            if (!strncmp(text(o, "catalogId"), "el-", 3) || get(o, "elecWall"))
                if (!follow(p, o, migration))
                    remove_device(p, o);
        }

    if (!count(wires) && !count(sets) && !*text(cfg, "lightSet"))
        return;
    Circuit index = index_devices(items);
    clean_connections(p, &index);
    for (int i = count(sets) - 1; i >= 0; i--) {
        Json *set = at(sets, i);
        if (!*id(set)) {
            remove_at(sets, i);
            continue;
        }
        if (!*text(set, "name"))
            setstr(set, "name", "Light Set");
        for (int j = 0; j < 2; j++) {
            const char *field0 = j ? "brightness" : "on";
            Json *list = get(set, field0);
            if (!list || list->kind != OBJECT)
                list = put(set, field0, node(OBJECT));
            for (int k = count(list) - 1; k >= 0; k--) {
                const char *key = at(list, k)->key;
                if (!key || at(list, k)->kind != (j ? NUMBER : J_BOOL) || device_index(&index, key) < 0)
                    remove_at(list, k);
            }
        }
    }
    free(index.index);
    if (*text(cfg, "lightSet") && !find_id(sets, text(cfg, "lightSet")))
        unset(cfg, "lightSet");
}
Json *connect_wire(Json *p, Json *a, Json *b) {
    Json *wires = get(p, "wires");
    if (flag(get(p, "layerLocks"), "electrical-wiring") || !a || !b || a == b || !device_connectable(a) ||
        !device_connectable(b) || !is(a, "levelId", text(b, "levelId")) ||
        !unique_pair(wires, count(wires), id(a), id(b)))
        return NULL;
    Json *w = create(p, "wires", text(a, "levelId"));
    setstr(w, "from", id(a));
    setstr(w, "to", id(b));
    return w;
}
static bool endpoints(Json *p, Json *o, Json **a, Json **b) {
    Json *items = get(p, "objects");
    *a = find_id(items, text(o, "from"));
    *b = find_id(items, text(o, "to"));
    return *a && *b;
}
double wire_radius(Json *o) {
    Json *it = definition(app.lib, o);
    return is(it, "mount", "wall") ? 4.4
           : is(get(it, "electrical"), "kind", "fan")
               ? 5.4
               : clamp(fmin(num(o, "width"), num(o, "depth")) * .5, 3, 10) + .8;
}
static V curve_axis(V a, V b) {
    return perp(a.x < b.x || (a.x == b.x && a.y <= b.y) ? sub(b, a) : sub(a, b));
}
void wire_points(V a, V b, double bow, V q[25]) {
    V axis = mul(curve_axis(a, b), clamp(bow, -1, 1));
    for (int i = 0; i <= 24; i++) {
        double t = i / 24.;
        q[i] = add(add(a, mul(sub(b, a), t)), mul(axis, 4 * t * (1 - t)));
    }
}
int wire_curve(Json *p, Json *o, V q[25], bool trim) {
    Json *from, *to;
    if (!endpoints(p, o, &from, &to))
        return 0;
    double bow = clamp(number(o, "bow", number(electrical(p), "curvature", .2)), -1, 1);
    V a = device_anchor(from), b = device_anchor(to);
    wire_points(a, b, bow, q);
    if (trim) {
        double ra = wire_radius(from), rb = wire_radius(to);
        int i = 0, j = 24;
        while (i < 24 && dist(q[i], a) < ra)
            i++;
        while (j > 0 && dist(q[j], b) < rb)
            j--;
        if (j > i) {
            memmove(q, q + i, (size_t)(j - i + 1) * sizeof(V));
            return j - i + 1;
        }
    }
    return 25;
}
double wire_length(Json *p, Json *o) {
    V q[25];
    int n = wire_curve(p, o, q, false);
    double len = 0;
    for (int j = 1; j < n; j++)
        len += dist(q[j], q[j - 1]);
    return len;
}
bool wire_bend(Json *p, Json *o, V q) {
    Json *from, *to;
    if (!endpoints(p, o, &from, &to))
        return false;
    V a = device_anchor(from), b = device_anchor(to), axis = curve_axis(a, b);
    double d = dot(axis, axis);
    if (d < .000001)
        return false;
    setnum(o, "bow", clamp(round(1000 * dot(sub(q, mul(add(a, b), .5)), axis) / d) * .001, -1, 1));
    return true;
}
void reset_wiring(void) {
    app.wire = app.wire_first = app.wire_press = NULL;
    app.wire_chained = false;
}
Json *wire_target(V q) {
    Json *p = plan(), *items = get(p, "objects"), *target = NULL;
    double best = fmax(8, 12 / fmax(tool_zoom(), .05));
    EACH (items, i) {
        Json *o = at(items, i);
        if (!here(o) || !device_connectable(o) || !object_visible(p, o, default_layer(o), false))
            continue;
        double d = fmin(dist(q, device_anchor(o)), dist(q, xy(o)));
        if (d <= best) {
            best = d;
            target = o;
        }
    }
    return target;
}
static bool live_device(Json *o) {
    Json *objects = get(plan(), "objects");
    EACH (objects, i)
        if (at(objects, i) == o)
            return here(o);
    return false;
}
static void next_wire(Json *target, bool star, bool keep) {
    star = star || app.wire_star;
    Json *first = live_device(app.wire_first) ? app.wire_first : app.wire;
    Json *start = star ? first : app.wire;
    if (!live_device(start) || !target || start == target || layer_locked("electrical-wiring"))
        return;
    Json *wire = connect_wire(plan(), start, target);
    if (!wire) {
        if (!star)
            app.wire = target;
        return;
    }
    /* A commit refreshes the room graph and drops transient tool pointers.
       Restore only the ends that survived the commit on this floor. */
    Json *a = string_value(id(first)), *b = string_value(id(star ? app.wire : target)),
         *link = string_value(id(wire));
    if (keep)
        select_one(wire);
    changed(true);
    reset_wiring();
    if (keep && find_id(get(plan(), "wires"), str(link))) {
        app.wire_first = find_id(get(plan(), "objects"), str(a));
        app.wire = find_id(get(plan(), "objects"), str(b));
    }
    drop(a);
    drop(b);
    drop(link);
}
void wire_click(V q, bool star) {
    Json *target = wire_target(q);
    if (!live_device(app.wire))
        reset_wiring();
    if (!target || layer_locked("electrical-wiring")) {
        reset_wiring();
        browser_refresh(P_PROPERTIES, false);
        redraw();
        return;
    }
    bool chain = app.wire != NULL;
    if (!chain) {
        app.wire_first = app.wire = target;
        select_one(target);
    } else if (target != app.wire)
        next_wire(target, star, true);
    if (live_device(target)) {
        app.wire_press = target;
        app.wire_chained = chain;
    }
    browser_refresh(P_PROPERTIES, false);
    redraw();
}
void wire_release(V q, bool star, bool grip) {
    Json *press = app.wire_press;
    bool chain = app.wire_chained;
    app.wire_press = NULL;
    if (live_device(press) && (grip || dist(q, world(app.press_pixel)) * tool_zoom() >= 5)) {
        Json *target = wire_target(q);
        if (target && target != press) {
            app.wire = press;
            if (!app.wire_first)
                app.wire_first = press;
            next_wire(target, star, !grip);
            if (!chain)
                reset_wiring();
        }
    }
    if (grip)
        reset_wiring();
    browser_refresh(P_PROPERTIES, false);
    redraw();
}

static int root(Device *d, int i, bool loads) {
    if (loads) {
        while (i != d[i].load) {
            d[i].load = d[d[i].load].load;
            i = d[i].load;
        }
    } else
        while (i != d[i].group) {
            d[i].group = d[d[i].group].group;
            i = d[i].group;
        }
    return i;
}
/* Loads can daisy-chain, while a second switch starts a separate control path.
   Maintain the group including switches as well for 3-way and 4-way labels. */
static Circuit circuit(Json *p, const char *level) {
    Circuit c = {0};
    Json *items = get(p, "objects"), *wires = get(p, "wires");
    c.device = resize(NULL, (size_t)count(items) * sizeof(Device));
    c.index = resize(NULL, (size_t)count(items) * sizeof(Lookup));
    c.edge = resize(NULL, (size_t)count(wires) * sizeof(Connection));
    EACH (items, i) {
        Json *o = at(items, i);
        if (level && !is(o, "levelId", level))
            continue;
        Json *m = device_meta(o);
        bool load = flag(m, "load") || has_lights(o), sw = is(m, "kind", "switch");
        if ((!load && !sw) || is(o, "catalogId", "el-added-light"))
            continue;
        c.device[c.n] = (Device){o, c.n, c.n, sw, load};
        c.index[c.n] = (Lookup){id(o), c.n};
        c.n++;
    }
    if (c.n > 1)
        qsort(c.index, (size_t)c.n, sizeof(Lookup), index_order);
    EACH (wires, i) {
        Json *w = at(wires, i);
        int a = device_index(&c, text(w, "from")), b = device_index(&c, text(w, "to"));
        if (a < 0 || b < 0 || a == b)
            continue;
        c.edge[c.m++] = (Connection){a, b};
        Device *d = c.device;
        int x = root(d, a, false), y = root(d, b, false);
        d[y].group = x;
        if (!d[a].is_switch && !d[b].is_switch) {
            x = root(d, a, true);
            y = root(d, b, true);
            d[y].load = x;
        }
    }
    for (int i = 0; i < c.n; i++) {
        c.device[i].load = root(c.device, i, true);
        c.device[i].group = root(c.device, i, false);
    }
    return c;
}
static void free_circuit(Circuit *c) {
    free(c->device);
    free(c->index);
    free(c->edge);
}
Json *switch_labels(Json *p, const char *level) {
    Circuit c = circuit(p, level);
    Json *out = node(OBJECT);
    typedef struct {
        int first, last, n;
        double d;
    } Pair;
    Pair *groups = calloc((size_t)c.n, sizeof(Pair));
    if (!groups) {
        free_circuit(&c);
        return out;
    }
    for (int i = 0; i < c.n; i++) {
        Device a = c.device[i];
        if (!a.is_switch)
            continue;
        Pair *g = groups + a.group;
        g->n++;
        for (int j = 0; j < i; j++) {
            Device b = c.device[j];
            if (!b.is_switch || b.group != a.group)
                continue;
            double length0 = dist(xy(a.object), xy(b.object));
            if (length0 > g->d + .000000001 || g->first == g->last) {
                g->d = length0;
                g->first = j;
                g->last = i;
            }
        }
    }
    for (int i = 0; i < c.n; i++) {
        Device a = c.device[i];
        if (!a.is_switch)
            continue;
        Pair g = groups[a.group];
        Json *o = a.object, *meta = device_meta(o);
        int ways = (int)number(meta, "ways", 1);
        if (g.n >= 2 && option(get(o, "props"), "autoType", true))
            ways = i == g.first || i == g.last ? 3 : 4;
        char str0[16];
        snprintf(str0, sizeof(str0), "S%s%s", ways == 3 ? "3" : ways == 4 ? "4" : "", text(meta, "mod"));
        setstr(out, id(o), str0);
    }
    free(groups);
    free_circuit(&c);
    return out;
}

int circuit_targets(Json *p, Json *o, Json ***targets) {
    *targets = NULL;
    if (!o || !count(get(p, "wires")))
        return 0;
    if (get(o, "from") && get(o, "to") && SAME(entity_group(p, o), "wires")) {
        Json *a, *b;
        if (!endpoints(p, o, &a, &b))
            return 0;
        *targets = resize(NULL, 2 * sizeof(Json *));
        (*targets)[0] = a;
        (*targets)[1] = b;
        return 2;
    }
    if (!device_connectable(o))
        return 0;
    Circuit c = circuit(p, text(o, "levelId"));
    int k = device_index(&c, id(o)), n = 0;
    if (k >= 0) {
        bool *seen = calloc((size_t)c.n, sizeof(*seen));
        bool sw = c.device[k].is_switch;
        if (seen) {
            for (int j = 0; j < c.m; j++) {
                Connection e = c.edge[j];
                if (c.device[e.a].is_switch == c.device[e.b].is_switch)
                    continue;
                int s = c.device[e.a].is_switch ? e.a : e.b;
                int load = c.device[e.a].is_switch ? e.b : e.a;
                if (sw && s == k)
                    seen[c.device[load].load] = true;
                if (!sw && c.device[load].load == c.device[k].load)
                    seen[s] = true;
            }
            *targets = resize(NULL, (size_t)c.n * sizeof(Json *));
            for (int j = 0; j < c.n; j++) {
                Device d = c.device[j];
                if (d.is_switch != sw && seen[sw ? d.load : j])
                    (*targets)[n++] = d.object;
            }
            free(seen);
        }
    }
    free_circuit(&c);
    return n;
}
bool flip_switch(Json *p, Json *o) {
    if (!is(device_meta(o), "kind", "switch"))
        return false;
    Json **list;
    int n = circuit_targets(p, o, &list);
    bool enabled = false, any = false;
    for (int i = 0; i < n; i++)
        if (has_lights(list[i])) {
            any = true;
            enabled |= light_state(p, list[i], NULL);
        }
    if (any)
        for (int i = 0; i < n; i++)
            if (has_lights(list[i]))
                set_light_state(p, list[i], !enabled, -1);
    free(list);
    return any;
}
static int schedule_device_kind(Json *o) {
    const char *names[] = {"outlet", "jack", "switch", "light", "fan"};
    for (int i = 0; i < COUNT(names); i++)
        if (is(o, "kind", names[i]))
            return i;
    return COUNT(names);
}
static int by_device(const void *a, const void *b) {
    Json *x = *(Json *const *)a, *y = *(Json *const *)b;
    int difference = schedule_device_kind(x) - schedule_device_kind(y);
    return difference ? difference : _stricmp(text(x, "description"), text(y, "description"));
}
Json *electrical_schedule(Json *p, const char *level) {
    Json *rows = node(ARRAY), *items = get(p, "objects"), *labels = switch_labels(p, level),
         *levels = get(p, "levels");
    EACH (items, i) {
        Json *o = at(items, i), *m = device_meta(o), *it = definition(app.lib, o);
        if ((level && !is(o, "levelId", level)) || !device_connectable(o))
            continue;

        const char *code = text(labels, id(o));
        bool sw = *code != 0, wp = is(it, "id", "el-switch-wp");
        if (!sw)
            code = m ? text(m, "code") : "L";
        char key[256];
        if (sw)
            snprintf(key, sizeof(key), "switch:%s%s", code, wp ? ":wp" : "");
        else
            snprintf(key, sizeof(key), "%s", id(it));
        Json *row = find_id(rows, key);
        if (!row) {
            const char *desc = m ? text(m, "description") : text(it, "name");
            char label[512], symbol[128], detail[320];
            if (sw) {
                const char *ways = code[1] == '4'   ? "4-way switch"
                                   : code[1] == '3' ? "3-way switch"
                                                    : "Single-pole switch";
                const char *extra = is(m, "mod", "D")   ? ", dimmer"
                                    : is(m, "mod", "T") ? ", timer"
                                    : wp                ? ", weatherproof"
                                                        : "";
                snprintf(detail, sizeof(detail), "%s%s", ways, extra);
                desc = detail;
            }
            snprintf(symbol, sizeof(symbol), "%s%s", code, wp ? " WP" : "");
            snprintf(label, sizeof(label), "%s   %s", symbol, desc);
            row = list_row(rows, label, NULL);
            setstr(row, "id", key);
            setstr(row, "catalogId", id(it));
            setstr(row, "symbol", symbol);
            setstr(row, "description", desc);
            setstr(row, "kind", m ? text(m, "kind") : "light");
        }
        Json *by_level = ensure(row, "levels", OBJECT);
        const char *name = text(o, "levelId");
        setnum(by_level, name, num(by_level, name) + 1);
        setnum(row, "total", num(row, "total") + 1);
        setnum(row, "lumens", num(row, "lumens") + fixture_lumens(o));
    }
    EACH (rows, i) {
        Json *r = at(rows, i), *by_level = get(r, "levels");
        char hint[640];
        snprintf(hint, sizeof(hint), "Total %.0f", num(r, "total"));
        EACH (levels, k) {
            Json *l = at(levels, k);
            if (num(by_level, id(l)) <= 0)
                continue;
            size_t n = strlen(hint);
            snprintf(hint + n, sizeof(hint) - n, "    %s %.0f", text(l, "name"), num(by_level, id(l)));
        }
        if (num(r, "lumens") > 0) {
            size_t n = strlen(hint);
            snprintf(hint + n, sizeof(hint) - n, "    %.0f lm", num(r, "lumens"));
        }
        setstr(r, "hint", hint);
    }
    if (count(rows) > 1)
        qsort(rows->child, (size_t)count(rows), sizeof(Json *), by_device);
    drop(labels);
    return rows;
}
static bool unlocked_connection(Json *p, Json *wire) {
    return !count(get(p, "layerLocks")) || !layer_locked(object_layer(p, wire, "electrical-wiring"));
}
static bool connection_matches(Json *wire, Json *o, const char *level) {
    return o ? is(wire, "from", id(o)) || is(wire, "to", id(o)) : is(wire, "levelId", level);
}
bool wiring_available(void) {
    Json *p = plan(), *wires = get(p, "wires");
    const char *level = level_id();
    EACH (wires, i) {
        Json *w = at(wires, i);
        if (connection_matches(w, NULL, level) && unlocked_connection(p, w))
            return true;
    }
    return false;
}
static int remove_connections(Json *p, Json *o, const char *level) {
    Json *wires = get(p, "wires");
    int total = count(wires), removed = 0;
    if (!total)
        return 0;
    bool *keep = resize(NULL, (size_t)total * sizeof(*keep));
    EACH (wires, i) {
        Json *w = at(wires, i);
        keep[i] = !connection_matches(w, o, level) || !unlocked_connection(p, w);
        if (!keep[i])
            removed++;
    }
    if (removed)
        compact_connections(p, wires, keep, true);
    free(keep);
    return removed;
}
static bool convert_outlet(Json *p, Json *o, bool gfci) {
    if (!convertible_outlet(o, gfci))
        return false;
    const char *slot = gfci ? "outletGfci" : "outlet110";
    Json *it = electrical_slot(p, slot);
    if (!it || is(o, "catalogId", id(it)))
        return false;
    V ref = back(o);
    double center = num(o, "elevation") + num(o, "height") * .5;
    setstr(o, "catalogId", id(it));
    setnum(o, "width", num(it, "width"));
    setnum(o, "depth", num(it, "depth"));
    setnum(o, "height", num(it, "height"));
    setxy(o, add(ref, mul(front(o), num(o, "depth") * .5)));
    setnum(o, "elevation", fmax(0, center - num(o, "height") * .5));
    Json *auto_type = copy(property(o, "props.autoType"));
    unset(o, "props");
    if (get(it, "defaultProps"))
        put(o, "props", copy(get(it, "defaultProps")));
    device_defaults(p, o, slot);
    if (auto_type)
        put(ensure(o, "props", OBJECT), "autoType", auto_type);
    return true;
}

static const char *device_name(Json *o, Json *labels, char *out, int cap) {
    if (*text(o, "label"))
        return text(o, "label");
    if (*text(labels, id(o))) {
        snprintf(out, cap, "Switch (%s)", text(labels, id(o)));
        return out;
    }
    return text(definition(app.lib, o), "name");
}
static void describe_circuit(Json *o, char *targets, size_t size0, char *connections, char *type) {
    Json *p = plan(), *wires = get(p, "wires"), *labels = switch_labels(p, text(o, "levelId"));
    int n = 0;
    EACH (wires, i) {
        Json *w = at(wires, i);
        if (is(w, "from", id(o)) || is(w, "to", id(o)))
            n++;
    }
    snprintf(connections, 32, "%d", n);
    const char *code = text(labels, id(o));
    snprintf(type, 96, "%s (%s)", code,
             code[0] && code[1] == '3'   ? "3-way"
             : code[0] && code[1] == '4' ? "4-way"
                                         : "Single-pole");
    Json **list;
    n = circuit_targets(p, o, &list);
    snprintf(targets, size0, n ? "%d: " : "None", n);
    for (int i = 0; i < n && i < 6; i++) {
        char name[64];
        size_t used = strlen(targets);
        snprintf(targets + used, size0 - used, "%s%s", i ? ", " : "",
                 device_name(list[i], labels, name, COUNT(name)));
    }
    if (n > 6) {
        size_t used = strlen(targets);
        snprintf(targets + used, size0 - used, " and %d more", n - 6);
    }
    free(list);
    drop(labels);
}
bool electrical_specification(Json *o) {
    if (!o)
        return false;
    Json *p = plan(), *m = device_meta(o), *it = definition(app.lib, o);
    if (get(o, "from") && get(o, "to") && SAME(entity_group(p, o), "wires")) {
        Json *draft = copy(o);

        Json *a, *b, *labels = switch_labels(p, text(o, "levelId"));
        endpoints(p, o, &a, &b);
        char from[64], to[64], length0[64];
        plan_length(length0, wire_length(p, o), p);
        Setting f[] = {
            {L"Connection", "_from", L"From", READ_FIELD, 0, 0, 0, device_name(a, labels, from, COUNT(from))},
            {L"Connection", "_to", L"To", READ_FIELD, 0, 0, 0, device_name(b, labels, to, COUNT(to))},
            {L"Connection", "_length", L"Length in plan", READ_FIELD, 0, 0, 0, length0},
            {L"Connection", "label", L"Label", LABEL},
            {L"Connection", "_shown", L"Label display", READ_FIELD, 0, 0, 0,
             option(electrical(p), "showLabels", true) ? "At the midpoint" : "Hidden in Electrical Defaults"},
            {L"Connection", "bow", L"Curvature (-1 to 1)", REAL_VALUE, number(electrical(p), "curvature", .2),
             -1, 1},
            {L"Connection", "reset", L"Use default curvature", CHECK_BOX}};
        Inspector ui = {L"Electrical Connection", draft, f, COUNT(f)};
        if (inspect_settings(&ui)) {
            bool reset = flag(draft, "reset");
            unset(draft, "reset");
            merge_fields(o, draft);
            if (reset)
                unset(o, "bow");
            changed(true);
        }
        drop(labels);
        drop(draft);
        return true;
    }
    if (!m)
        return false;
    Json *draft = copy(o);
    double center = num(o, "elevation") + num(o, "height") * .5;
    setnum(draft, "center", center);
    bool sw = is(m, "kind", "switch"), light = has_lights(o);

    char targets[512], connections[32], type[96];
    describe_circuit(o, targets, sizeof(targets), connections, type);
    Setting f[32] = {{L"Device", "_device", L"Device", READ_FIELD, 0, 0, 0, text(m, "description")},
                     {L"Device", "_mount", L"Mounted on", READ_FIELD, 0, 0, 0,
                      is(m, "mount", "wall")      ? "Wall"
                      : is(m, "mount", "ceiling") ? "Ceiling"
                                                  : "Floor"},
                     {L"Device", "label", L"Label", LABEL},
                     {L"Device", "center", L"Height to center", DISTANCE, center, -1200, 2400},
                     {L"Device", "rotation", L"Rotation", DEGREES, 0, -360, 360},
                     {L"Device", "width", L"Width", POSITIVE, num(it, "width"), .01, 600},
                     {L"Device", "depth", L"Depth", POSITIVE, num(it, "depth"), .01, 600},
                     {L"Device", "height", L"Height", POSITIVE, num(it, "height"), .01, 600}};
    int n = 8;
    if (sw) {
        f[n++] = (Setting){L"Connection", "_type", L"Switch type", READ_FIELD, 0, 0, 0, type};
        f[n++] = (Setting){L"Connection", "_loads", L"Controls", READ_FIELD, 0, 0, 0, targets};
        f[n++] = (Setting){L"Connection", "props.autoType", L"Automatic switch type", CHECK_BOX, 1};
        f[n++] = (Setting){L"Connection", "toggle", L"Toggle connected lights", CHECK_BOX};
    }
    if (device_connectable(o)) {
        if (!sw && (flag(m, "load") || light))
            f[n++] = (Setting){L"Connection", "_switches", L"Switched by", READ_FIELD, 0, 0, 0, targets};
        f[n++] = (Setting){L"Connection", "_links", L"Connections", READ_FIELD, 0, 0, 0, connections};
        f[n++] = (Setting){L"Connection", "wire", L"Start wiring from device", CHECK_BOX};
        f[n++] = (Setting){L"Connection", "remove",
                           count(get(p, "layerLocks")) ? L"Remove unlocked connections" : L"Remove connections",
                           CHECK_BOX};
        f[n++] = (Setting){L"Connection", "saveDefault", L"Set as default", CHECK_BOX};
    }
    Inspector ui = {L"Electrical Specification", draft, f, n};
    LightPanel panel;
    if (light)
        append_light_fields(&ui, f, &panel, o);
    if (inspect_settings(&ui)) {
        setnum(o, "elevation", num(draft, "center") - num(draft, "height") * .5);
        const char *fields[] = {"label", "width", "height", "depth", "rotation", "props"};
        for (int j = 0; j < COUNT(fields); j++)
            if (get(draft, fields[j]))
                put(o, fields[j], copy(get(draft, fields[j])));
        if (flag(draft, "toggle"))
            flip_switch(p, o);
        if (flag(draft, "remove"))
            remove_connections(p, o, NULL);
        if (light)
            apply_light_fields(o, draft);
        if (flag(draft, "saveDefault"))
            electrical_set_default(p, o, exterior_device(o));
        changed(true);
        if (flag(draft, "wire") && !visiting_specs() && !layer_locked("electrical-wiring")) {
            // A rejected edit can restore the document and replace every device.
            Json *start = find_id(get(plan(), "objects"), id(draft));
            if (start && live_device(start)) {
                set_tool(WIRE);
                app.wire_first = app.wire = start;
                select_one(start);
            }
        }
    }
    drop(draft);
    return true;
}
static bool device_tool(int cmd) {
    return cmd >= EL_OUTLET && cmd <= EL_ADD_LIGHT;
}
static Json *device_for_tool(int cmd) {
    const char *const keys[] = {"outlet110", "outletGfci", "outlet220", "switch", "lightCeiling", NULL};
    const char *key = keys[cmd - EL_OUTLET];
    return key ? electrical_slot(plan(), key) : get(devices(), "el-added-light");
}
void sync_device_placement(void) {
    if (app.tool == PLACE && device_tool(app.variant))
        choose_placement_item(device_for_tool(app.variant));
}
bool electrical_place(V pos) {
    if (!device_tool(app.variant) && !get(app.item, "electrical"))
        return false;
    if (layer_locked(text(app.item, "layer"))) {
        status();
        return true;
    }
    Json *o = device_at(plan(), floor_data(), &app.faces, pos, app.variant, app.item, false);
    if (!o)
        notice(L"Choose an open wall face or a cabinet side.");
    else {
        select_one(o);
        changed(true);
    }
    return true;
}
bool electrical_click(V q) {
    if (app.variant != EL_AUTO_OUTLET)
        return false;
    if (layer_locked("electrical")) {
        status();
        return true;
    }
    int index = room_at(&app.faces, q);
    if (index < 0) {
        notice(L"Click inside a room. Use the Outlet tool to place outlets outside.");
        return true;
    }
    if (auto_devices(plan(), floor_data(), &app.faces, index, false, false) > 0)
        changed(true);
    else
        notice(L"No additional outlets fit here.");
    return true;
}
bool electrical_command(int cmd) {
    Json *p = plan();
    if (device_tool(cmd)) {
        app.item = device_for_tool(cmd);
        start_variant(PLACE, cmd, NULL);
        return true;
    }
    if (cmd == EL_AUTO_OUTLET) {
        if (app.view != PLAN_VIEW)
            show_view(PLAN_VIEW);
        start_variant(SELECT_TOOL, cmd, NULL);
        return true;
    }
    if (cmd == EL_AUTO_LIGHT || cmd == EL_FLOOR_OUTLETS) {
        if (layer_locked("electrical"))
            return true;
        int room = -1;
        for (int j = 0; j < app.faces.n; j++)
            if (room_selected(j)) {
                room = -2;
                break;
            }
        int n = auto_devices(p, floor_data(), &app.faces, room, cmd == EL_AUTO_LIGHT,
                             cmd == EL_FLOOR_OUTLETS && room == -1);
        if (n)
            changed(true);
        else
            notice(cmd == EL_AUTO_LIGHT ? L"No rooms need more lights."
                                        : L"No additional outlets fit on this floor.");
        return true;
    }
    if (cmd == EL_DELETE) {
        Json *wires = get(p, "wires");
        int available = 0, locked = 0;
        const char *floor = level_id();
        EACH (wires, i) {
            Json *w = at(wires, i);
            if (!connection_matches(w, NULL, floor))
                continue;
            if (unlocked_connection(p, w))
                available++;
            else
                locked++;
        }
        if (!available)
            return true;
        wchar_t name[256], message[512];
        wide(name, COUNT(name), text(floor_data(), "name"));
        swprintf(message, COUNT(message), L"Delete %d electrical connection%ls on %ls?%ls", available,
                 available == 1 ? L"" : L"s", *name ? name : L"this floor",
                 locked ? L" Connections on locked layers will be kept." : L"");
        if (native_prompt(app.main, message, L"Delete Wiring", MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION) ==
            IDYES) {
            reset_wiring();
            if (remove_connections(p, NULL, floor))
                changed(true);
        }
        return true;
    }
    if (cmd == EL_SCHEDULE)
        return open_schedule_key("electrical-schedule");
    if (cmd == EL_RESET_BOW || cmd == EL_TO_GFCI || cmd == EL_TO_110 || cmd == EL_SET_DEFAULT) {
        bool ok = false;
        for (int i = 0; i < selection_count(); i++) {
            Json *o = selected_at(i);
            if (item_locked(o))
                continue;
            if (cmd == EL_RESET_BOW) {
                if (get(o, "bow") && SAME(entity_group(p, o), "wires")) {
                    unset(o, "bow");
                    ok = true;
                }
            } else if (cmd == EL_SET_DEFAULT) {
                if (selection_count() == 1)
                    ok = electrical_set_default(p, o, exterior_device(o));
            } else
                ok |= convert_outlet(p, o, cmd == EL_TO_GFCI);
        }
        if (ok)
            changed(true);
        else
            notice(L"Select a matching device or connection first.");
        return true;
    }
    return false;
}
