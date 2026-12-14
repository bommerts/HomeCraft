#include "desktop.h"

static Json *item_of(Json *o) {
    return get(get(app.lib.data, "items"), text(o, "catalogId"));
}
static Json *fixture(Json *o) {
    return get(item_of(o), "fx");
}
static double thousandth(double x) {
    return round(x * 1000) / 1000;
}
static V at_precision(V q) {
    return v(thousandth(q.x), thousandth(q.y));
}
static double angle_diff(double angle) {
    return remainder(angle, 2 * PI);
}
static bool needs_surface(Json *o) {
    return *text(item_of(o), "special") != 0;
}
bool inserted_item(Json *o) {
    return is(item_of(o), "special", "counter");
}
bool carries_object(Json *parent, Json *o) {
    return parent != o && *id(parent) && is(get(o, "host"), "id", id(parent)) &&
           is(o, "levelId", text(parent, "levelId")) && inserted_item(o);
}
static double support_height(Json *p, Json *o, bool counter) {
    if (!o || needs_surface(o))
        return NAN;
    if (cabinet_type(o)) {
        Cabinet c = cabinet(p, o);
        return counter && !c.top ? NAN : c.z + c.height + c.thick;
    }
    Json *item = item_of(o), *surface = get(item, "surface");
    if (counter || !item || !surface || is(item, "mount", "ceiling"))
        return NAN;
    double height = num(o, "height");
    if (surface->kind == NUMBER)
        height = clamp(surface->number, 0, height);
    if (SAME(str(surface), "table") && option(get(o, "props"), "chairs", true))
        height *= 30. / 38;
    return num(o, "elevation") + height;
}
static bool over_support(Json *p, Json *o, V pos) {
    if (cabinet_type(o)) {
        Footprint fp = cabinet_outline(cabinet(p, o), true);
        return inside(pos, fp.pt, fp.n);
    }
    V local = rotate(sub(pos, xy(o)), -num(o, "rotation"));
    return fabs(local.x) <= num(o, "width") * .5 + .0001 && fabs(local.y) <= num(o, "depth") * .5 + .0001;
}
Json *support_at(Json *p, Json *o, V pos, double *height) {
    Json *objects = get(p, "objects"), *lower = NULL, *upper = NULL;
    bool counter = inserted_item(o);
    double below = -INFINITY, above = INFINITY;
    EACH (objects, i) {
        Json *parent = at(objects, i);
        if (parent == o || !is(parent, "levelId", text(o, "levelId")) ||
            (*id(o) && is(get(parent, "host"), "id", id(o))))
            continue;
        double top = support_height(p, parent, counter);
        if (!isfinite(top) || !over_support(p, parent, pos))
            continue;
        if (counter || num(parent, "elevation") < 12) {
            if (top > below) {
                lower = parent;
                below = top;
            }
        } else if (top < above) {
            upper = parent;
            above = top;
        }
    }
    if (height)
        *height = lower ? below : upper ? above : NAN;
    return lower ? lower : upper;
}
static void remember_support(Json *o, Json *parent, double dz) {
    Json *h = put(o, "host", node(OBJECT));
    V local = {0};
    double lr = 0;
    if (parent) {
        local = at_precision(rotate(sub(xy(o), xy(parent)), -num(parent, "rotation")));
        lr = angle_diff(num(o, "rotation") - num(parent, "rotation"));
    }
    setstr(h, "id", id(parent));
    setnum(h, "lx", local.x);
    setnum(h, "ly", local.y);
    setnum(h, "lr", lr);
    setnum(h, "dz", thousandth(dz));
    setxy(h, xy(o));
    setnum(h, "r", num(o, "rotation"));
    setnum(h, "z", num(o, "elevation"));
}
static double standard_offset(Json *o) {
    return is(fixture(o), "counter", "in") ? -.5 : 0;
}
void attach_object(Json *p, Json *o, Json *parent, double delta) {
    double top = support_height(p, parent, inserted_item(o));
    if (!isfinite(top) || parent == o) {
        remember_support(o, NULL, num(o, "elevation"));
        return;
    }
    double dz = isfinite(delta) ? delta : standard_offset(o);
    setnum(o, "elevation", thousandth(top + dz));
    remember_support(o, parent, dz);
}
static void remove_builtin(Json *o, Json *parent) {
    Json *type = cabinet_type(parent);
    if (!type)
        return;
    const char *family = text(fixture(o), "family");
    if (strstr(family, "sink")) {
        Json *opt = ensure(parent, "props", OBJECT);
        if (is(type, "type", "sink"))
            setstr(opt, "sink", "none");
        else if (is(type, "family", "vanity"))
            setstr(opt, "vanitySink", "none");
        else if (is(type, "type", "island") && is(opt, "fixture", "sink"))
            setstr(opt, "fixture", "none");
    } else if (SAME(family, "cooktop") && is(type, "type", "island") &&
               is(get(parent, "props"), "fixture", "cooktop"))
        setstr(get(parent, "props"), "fixture", "none");
}
void land_object(Json *p, Json *o, V pos) {
    if (!needs_surface(o))
        return;
    Json *parent = support_at(p, o, pos, NULL);
    if (!parent)
        parent = support_at(p, o, xy(o), NULL);
    if (parent && inserted_item(o)) {
        Cabinet c = cabinet(p, parent);
        double angle = num(parent, "rotation"),
               quarter = round(angle_diff(num(o, "rotation") - angle) * 2 / PI) * PI * .5;
        double dx = SAME(c.type, "vanity-double")
                        ? (dot(sub(pos, c.center), c.u) < 0 ? -1 : 1) * (c.width * .25 + 1)
                        : 0;
        setnum(o, "rotation", angle_diff(angle + quarter));
        setxy(o, at_precision(cabinet_xy(c, dx, (c.seat + c.overhang) * .5)));
        /* A placement preview has no id and must leave its host unchanged. */
        if (*id(o))
            remove_builtin(o, parent);
    } else if (parent && !over_support(p, parent, xy(o)))
        setxy(o, at_precision(pos));
    attach_object(p, o, parent, NAN);
}
bool follow_support(Json *p, Json *o, Json *parent) {
    Json *h = get(o, "host");
    if (!*id(h) || !is(parent, "id", id(h)) || !is(parent, "levelId", text(o, "levelId")))
        return false;
    double top = support_height(p, parent, inserted_item(o));
    if (!isfinite(top))
        return false;
    double dz = fabs(num(o, "elevation") - num(h, "z")) > .0001 ? num(o, "elevation") - top : num(h, "dz");
    double r = num(parent, "rotation");
    V q = at_precision(add(xy(parent), rotate(v(num(h, "lx"), num(h, "ly")), r)));
    setxy(o, q);
    setnum(o, "rotation", angle_diff(r + num(h, "lr")));
    setnum(o, "elevation", thousandth(top + dz));
    setxy(h, q);
    setnum(h, "r", num(o, "rotation"));
    setnum(h, "z", num(o, "elevation"));
    setnum(h, "dz", thousandth(dz));
    return true;
}
static void sync_object(Json *p, Json *o, bool migration) {
    Json *h = get(o, "host");
    if (!needs_surface(o)) {
        if (h)
            unset(o, "host");
        return;
    }
    if (!h || h->kind != OBJECT || !get(h, "id")) {
        if (!migration) {
            land_object(p, o, xy(o));
            return;
        }
        double z;
        Json *parent = support_at(p, o, xy(o), &z);
        double offset = num(o, "elevation") - z;
        if (parent && fabs(offset - standard_offset(o)) <= 1)
            remember_support(o, parent, offset);
        else
            remember_support(o, NULL, num(o, "elevation"));
        return;
    }
    bool linked = *id(h) != 0;
    Json *parent = linked ? find_id(get(p, "objects"), id(h)) : NULL;
    if (parent == o || !is(parent, "levelId", text(o, "levelId")))
        parent = NULL;
    double top = support_height(p, parent, inserted_item(o));
    if (!isfinite(top))
        parent = NULL;
    bool moved = dist(xy(o), xy(h)) > .0001 || fabs(angle_diff(num(o, "rotation") - num(h, "r"))) > .0001;
    if (moved || (linked && !parent)) {
        Json *next = support_at(p, o, xy(o), NULL);
        if (!next && parent && !inserted_item(o))
            setnum(o, "elevation", number(item_of(o), "elevation", num(o, "elevation")));
        if (next && inserted_item(o) && next != parent)
            remove_builtin(o, next);
        attach_object(p, o, next, parent ? num(h, "dz") : NAN);
    } else if (parent)
        follow_support(p, o, parent);
    else if (fabs(num(o, "elevation") - num(h, "z")) > .0001)
        remember_support(o, NULL, num(o, "elevation"));
}
static bool floor_covering(Json *o) {
    return !strncmp(text(o, "catalogId"), "furn-rug-", 9) || is(item_of(o), "category", "Decor/Rugs");
}
static void rugs_first(Json *objects) {
    int rugs = 0;
    bool ordered = true;
    EACH (objects, i) {
        if (floor_covering(at(objects, i))) {
            if (i != rugs)
                ordered = false;
            rugs++;
        }
    }
    if (ordered)
        return;
    Json **items = resize(NULL, sizeof *items * (size_t)count(objects));
    int start = 0, end = rugs;
    EACH (objects, i) {
        Json *o = at(objects, i);
        items[floor_covering(o) ? start++ : end++] = o;
    }
    memcpy(objects->child, items, sizeof *items * (size_t)count(objects));
    free(items);
}
static void attach_treatments(Json *p, bool migration);
void normalize_fixtures(Json *p, bool migration) {
    attach_treatments(p, migration);
    Json *objects = get(p, "objects");
    rugs_first(objects);
    bool specials = false;
    EACH (objects, i) {
        Json *o = at(objects, i), *it = item_of(o), *fx = get(it, "fx");
        if (get(it, "special") || get(o, "host"))
            specials = true;
        if (!fx)
            continue;
        Json *initial = get(it, "defaultProps"), *props = get(o, "props");
        if (migration && initial) {
            props = ensure(o, "props", OBJECT);
            EACH (initial, j) {
                Json *a = at(initial, j);
                if (a->key && *a->key != '_' && !get(props, a->key))
                    put(props, a->key, copy(a));
            }
        }
        if (get(props, "_wall")) {
            unset(props, "_wall");
            if (!migration && is(it, "id", "fx-fireplace-masonry"))
                masonry_wall(p, o, true);
        }
        if (flag(fx, "toCeiling") && option(props, "toCeiling", true)) {
            Json *level = find_id(get(p, "levels"), text(o, "levelId"));
            double h = thousandth(num(level, "height") - num(o, "elevation"));
            if (h >= 6)
                setnum(o, "height", h);
        }
    }
    if (!specials)
        return;
    EACH (objects, i)
        sync_object(p, at(objects, i), migration);
    /* Preserve order unless an item would be drawn under its own support. */
    for (int i = count(objects) - 1; i >= 0; i--) {
        Json *o = at(objects, i), *h = get(o, "host");
        if (!*id(h))
            continue;
        for (int j = i + 1; j < count(objects); j++)
            if (is(at(objects, j), "id", id(h))) {
                memmove(objects->child + i, objects->child + i + 1, (size_t)(j - i) * sizeof *objects->child);
                objects->child[j] = o;
                break;
            }
    }
}
Json *counter_cutout(Json *o) {
    Json *fx = fixture(o);
    if (!flag(fx, "cutout") || !*id(get(o, "host")))
        return NULL;
    double w = num(o, "width") * .5 - 1, d = num(o, "depth") * .5 - 1;
    if (w < .5 || d < .5)
        return NULL;
    bool bath = is(fx, "family", "bath-sink"), under = is(o, "catalogId", "fx-sink-undermount-bath");
    double cz = 0;
    if (bath) {
        w -= under ? .25 : 0;
        d -= 2;
        cz = num(o, "depth") * .5 - (d + (under ? 0 : .75)) - (under ? 1 : .25);
        if (d < .5 || w < .5)
            return NULL;
    }
    Json *pts = node(ARRAY);
    bool cook = is(fx, "family", "cooktop");
    int n = bath ? 40 : cook ? 4 : 28;
    for (int i = 0; i < n; i++) {
        V q;
        if (bath) {
            double a = 2 * PI * i / n, x = cos(a), y = sin(a), power = under ? 3.2 : 2.2;
            double t = pow(pow(fabs(x / w), power) + pow(fabs(y / d), power), -1. / power);
            q = v(x * t, cz + y * t);
        } else {
            int j = cook ? i : i / 7;
            double a = (j - 1 + (i % 7) / 6.) * PI * .5, r = cook ? 0 : fmin(1, fmin(w, d) * .95);
            q = v((j < 2 ? 1 : -1) * (w - r) + r * cos(a), (j == 0 || j == 3 ? -1 : 1) * (d - r) + r * sin(a));
        }
        if (flag(o, "mirrored"))
            q.x = -q.x;
        push(pts, point(add(xy(o), rotate(q, num(o, "rotation")))));
    }
    normalize_outline(pts);
    return pts;
}

bool fixture_replacement(Json *p, Json *o, Json *item) {
    Json *def = item_of(o), *fx = get(item, "fx"), *initial = get(item, "defaultProps");
    if (!p || !o || !fx || !is(fixture(o), "family", text(fx, "family")) || is(o, "catalogId", id(item)))
        return false;
    V back = rotate(v(0, (num(item, "depth") - num(o, "depth")) * .5), num(o, "rotation"));
    setxy(o, at_precision(add(xy(o), back)));
    if (fabs(num(o, "elevation") - num(def, "elevation")) < .0001)
        setnum(o, "elevation", num(item, "elevation"));
    Json *values = node(OBJECT), *props = get(o, "props");
    EACH (initial, j) {
        Json *a = at(initial, j);
        if (!a->key || *a->key == '_')
            continue;
        Json *old = get(props, a->key);
        put(values, a->key, copy(old ? old : a));
    }
    if (count(values))
        put(o, "props", values);
    else {
        drop(values);
        unset(o, "props");
    }
    setstr(o, "catalogId", id(item));
    setnum(o, "width", num(item, "width"));
    setnum(o, "depth", num(item, "depth"));
    setnum(o, "height", num(item, "height"));
    if (needs_surface(o))
        unset(o, "host");
    return true;
}
static int fixture_order(const void *a, const void *b) {
    Json *x = *(Json *const *)a, *y = *(Json *const *)b;
    int cmp = (int)num(x, "order") - (int)num(y, "order");
    return cmp ? cmp : _stricmp(text(x, "name"), text(y, "name"));
}
Json *fixture_schedule(Json *p, const char *level) {
    Json *rows = node(ARRAY), *objects = get(p, "objects"), *levels = get(p, "levels");
    EACH (levels, j) {
        Json *l = at(levels, j);
        if (level && !is(l, "id", level))
            continue;
        Faces rooms = {0};
        bool ready = false;
        EACH (objects, i) {
            Json *o = at(objects, i);
            if (!is(o, "levelId", id(l)))
                continue;
            Json *fx = fixture(o);
            if (!fx)
                continue;
            if (!ready) {
                rooms = detect(p, id(l));
                ready = true;
            }
            int at0 = room_at(&rooms, xy(o));
            const char *room = at0 < 0 ? "" : room_name(app.lib, p, rooms.room[at0].tag);
            char w[64], d[64], h[64], size[256], title[512], hint[768];
            plan_length(w, num(o, "width"), p);
            plan_length(d, num(o, "depth"), p);
            plan_length(h, num(o, "height"), p);
            snprintf(size, sizeof size, "%s × %s × %s", w, d, h);
            const char *name = text(item_of(o), "name"), *kind = text(fx, "kind");
            snprintf(title, sizeof title, "%s   %s   %s", name, room, text(l, "name"));
            snprintf(hint, sizeof hint, "%s   %s   %s", kind, size, text(fx, "spec"));
            Json *row = list_row(rows, title, hint);
            setstr(row, "id", id(o));
            setstr(row, "name", name);
            setstr(row, "kind", kind);
            setstr(row, "level", text(l, "name"));
            setstr(row, "size", size);
            setstr(row, "room", room);
            setstr(row, "spec", text(fx, "spec"));
            setnum(row, "order", SAME(kind, "Appliance") ? 0 : SAME(kind, "Plumbing") ? 1 : 2);
        }
        if (ready)
            free_faces(&rooms);
    }
    if (count(rows) > 1)
        qsort(rows->child, (size_t)count(rows), sizeof *rows->child, fixture_order);
    return rows;
}

bool fixture_command(int cmd) {
    switch (cmd) {
    case FX_APPLIANCES:
        panel_reveal(P_BROWSER, "core/Interiors/Appliances");
        return true;
    case FX_PLUMBING:
        panel_reveal(P_BROWSER, "core/Interiors/Bath and Kitchen Fixtures");
        return true;
    case FX_FIREPLACES:
        panel_reveal(P_BROWSER, "core/Architectural/Fireplaces");
        return true;
    case FX_REPORT:
        object_report("fixtures");
        return true;
    case FX_LAND: {
        Json *o = app.sel, *parent = o ? support_at(plan(), o, xy(o), NULL) : NULL;
        if (!needs_surface(o) || !parent)
            notice(L"Select a countertop fixture or a tabletop item over a supporting surface.");
        else {
            land_object(plan(), o, xy(o));
            changed(true);
        }
        return true;
    }
    default:
        return false;
    }
}
/* Share the exact footprint, rotation, surface and fit rules between both views and the saved object. */
Json *placement_preview(V pos, bool *fits) {
    Json *item = app.item, *p = plan();
    *fits = true;
    if (!item)
        return NULL;
    if (cabinet_type(item))
        return cabinet_preview(item, pos, fits);
    bool sits = get(item, "special") != NULL, fx = get(item, "fx") != NULL, free0 = keydown(VK_CONTROL);
    double range = app.view == PLAN_VIEW ? 14 / fmax(.05, tool_zoom()) : 8;
    Json *wall = sits ? NULL : nearest_wall(pos, fmax(fx ? num(item, "depth") * .5 + 5 : 8, range), NULL);
    double angle;
    V q = item_placement(item, pos, wall, &angle);
    Json *o = preview_item(p, floor_data(), item, q, angle);
    if (sits) {
        if (!free0)
            land_object(p, o, pos);
        else
            remember_support(o, NULL, num(o, "elevation"));
    } else if (fx) {
        if (!free0 && is_appliance(item))
            *fits = cabinet_fit(p, o, pos, clamp(12 / fmax(tool_zoom(), .05), 2, 8), false);
        else if (free0)
            unset(get(o, "props"), "_wall");
    }
    if (o && get(item, "plant") && get(app.tool_options, "render"))
        setstr(ensure(o, "props", OBJECT), "render", text(app.tool_options, "render"));
    return o;
}
Json *place_item(V pos) {
    bool fits;
    Json *draft = placement_preview(pos, &fits), *o = NULL;
    if (fits && draft) {
        Json *p = plan();
        o = create(p, "objects", level_id());
        merge_fields(o, draft);
        if (inserted_item(o)) {
            Json *parent = find_id(get(p, "objects"), text(get(o, "host"), "id"));
            if (parent)
                remove_builtin(o, parent);
        }
    } else if (cabinet_type(app.item))
        notice(L"There is not enough room here for this cabinet. Hold Ctrl to place it without snapping.");
    else
        notice(L"This appliance needs more space. Hold Ctrl to place it freely.");
    drop(draft);
    return o;
}
static Json *fixture_types(Json *o) {
    Json *rows = node(ARRAY), *items = get(app.lib.data, "items");
    const char *family = text(fixture(o), "family");
    if (*family)
        EACH (items, i) {
            Json *item = at(items, i), *fx = get(item, "fx");
            if (!is(fx, "family", family))
                continue;
            Json *row = list_row(rows, *text(fx, "variant") ? text(fx, "variant") : text(item, "name"),
                                 text(fx, "spec"));
            setstr(row, "id", id(item));
        }
    return rows;
}
void change_table_seating(Json *o, bool on) {
    Json *props = ensure(o, "props", OBJECT);
    if (on == option(props, "chairs", true))
        return;
    double shift = on ? 28 : -28;
    if (!is(o, "catalogId", "furn-dining-table-4"))
        setnum(o, "width", fmax(12, num(o, "width") + shift));
    setnum(o, "depth", fmax(12, num(o, "depth") + shift));
    setnum(o, "height", num(o, "height") * (on ? 38. / 30 : 30. / 38));
    setbool(props, "chairs", on);
}
static void apply_options(Json *o, Json *draft) {
    Json *p = plan(), *changes = get(draft, "props");
    if (get(draft, "catalogId"))
        fixture_replacement(p, o, get(get(app.lib.data, "items"), text(draft, "catalogId")));
    if (get(changes, "chairs"))
        change_table_seating(o, flag(changes, "chairs"));
    if (get(changes, "seat"))
        setnum(o, "height", is(changes, "seat", "counter") ? 35 : 41);
    if (get(changes, "hearthDepth") && !get(draft, "depth")) {
        double diff = num(changes, "hearthDepth") - num(get(o, "props"), "hearthDepth");
        setnum(o, "depth", num(o, "depth") + diff);
        setxy(o, add(xy(o), rotate(v(0, diff * .5), num(o, "rotation"))));
    }
    bool place = flag(draft, "placeOnSupport");
    unset(draft, "placeOnSupport");
    Json *offset = get(draft, "_supportOffset");
    if (offset) {
        Json *parent = find_id(get(p, "objects"), id(get(o, "host")));
        double top = support_height(p, parent, inserted_item(o));
        if (isfinite(top))
            setnum(draft, "elevation", thousandth(top + standard_offset(o) + offset->number));
        unset(draft, "_supportOffset");
    }
    if (get(draft, "inWall")) {
        masonry_wall(p, o, flag(draft, "inWall"));
        unset(draft, "inWall");
    }
    merge_fields(o, draft);
    if (place)
        land_object(p, o, xy(o));
}
bool fixture_specification(Json *o) {
    Json *it = item_of(o), *fx = fixture(o);
    bool stock = get(it, "collection") != NULL;
    if (!it || (!stock && !fx && strncmp(id(it), "furn-", 5)))
        return false;
    Json *types = fixture_types(o), *draft = node(OBJECT), *initial = copy(o);
    Json *defaults = get(it, "defaultProps"), *values = node(OBJECT);
    merge_fields(values, defaults);
    merge_fields(values, get(o, "props"));
    put(initial, "props", values);
    double minimum = stock ? .01 : .1;
    Setting own[] = {{L"General", "label", L"Label", LABEL},
                     {L"General", "width", L"Width", POSITIVE, 24, minimum, 6000},
                     {L"General", "depth", L"Depth", POSITIVE, 24, minimum, 6000},
                     {L"General", "height", L"Height", POSITIVE, 24, minimum, 6000},
                     {L"General", "elevation", L"Bottom above floor", DISTANCE, 0, -1200, 12000},
                     {L"General", "rotation", L"Rotation in degrees", DEGREES},
                     {L"General", "mirrored", L"Mirror", CHECK_BOX},
                     {L"Position", "x", L"Center X", DISTANCE},
                     {L"Position", "y", L"Center Y", DISTANCE}};
    Setting f[64];
    int n = 0;
    if (count(types) > 1)
        f[n++] = (Setting){L"General", "catalogId", L"Type", CHOICE, 0, 0, 0, NULL, types};
    memcpy(f + n, own, sizeof own);
    n += COUNT(own);
    if (stock && is(it, "layer", "plants"))
        f[n++] = (Setting){L"Position", "props.followTerrain", L"Sits on terrain", CHECK_BOX, 1};
    Json *p = plan();
    char counter_height[64], stack_height[64];
    if (*text(fx, "spec"))
        f[n++] = (Setting){L"Position", "_spec", L"Specification", READ_FIELD, 0, 0, 0, text(fx, "spec")};
    if (needs_surface(o)) {
        Json *parent = find_id(get(p, "objects"), id(get(o, "host")));
        bool counter = inserted_item(o);
        double top = support_height(p, parent, counter);
        if (isfinite(top)) {
            const char *name = *text(parent, "label") ? text(parent, "label") : text(item_of(parent), "name");
            f[n++] = (Setting){L"Position", "_host", counter ? L"Inserted into" : L"Sits on", READ_FIELD, 0, 0,
                               0,           name};
            f[n++] = (Setting){L"Position",
                               "_supportOffset",
                               counter ? L"Vertical offset" : L"Offset from surface",
                               DISTANCE,
                               thousandth(num(o, "elevation") - top - standard_offset(o)),
                               -1200,
                               12000};
        } else
            f[n++] = (Setting){L"Position", "placeOnSupport", L"Place on supporting surface", CHECK_BOX};
        if (counter) {
            plan_length(counter_height, num(o, "elevation") - standard_offset(o), p);
            f[n++] = (Setting){L"Position", "_counter", L"Counter height", READ_FIELD, 0, 0, 0, counter_height};
        }
    }
    if (is(it, "id", "fx-fireplace-masonry"))
        f[n++] = (Setting){L"Position", "inWall", L"Built into wall", CHECK_BOX, masonry_in_wall(plan(), o)};
    const Setting optional[] = {
        {L"Fixture", "props.toCeiling", L"Extend to ceiling", CHECK_BOX, 1},
        {L"Fixture", "props.dispenser", L"Ice and water dispenser", CHECK_BOX},
        {L"Fixture", "props.lid", L"Lid position", CHOICE, 0, 0, 0, "closed=Closed|open=Open"},
        {L"Fixture", "props.fittings", L"Spout and valve", CHECK_BOX, 1},
        {L"Fixture", "props.shower", L"Shower head", CHECK_BOX},
        {L"Fixture", "props.door", L"Door hinge", CHOICE, 1, 0, 0, "left=Left|right=Right"},
        {L"Fireplace", "props.fire", L"Fire lit", CHECK_BOX, 1},
        {L"Fireplace", "props.fireboxWidth", L"Firebox width", POSITIVE, 36, 6, 180},
        {L"Fireplace", "props.fireboxHeight", L"Firebox height", POSITIVE, 29, 6, 180},
        {L"Fireplace", "props.mantel", L"Mantel", CHECK_BOX, 1},
        {L"Fireplace", "props.mantelHeight", L"Mantel height", POSITIVE, 54, 6, 360},
        {L"Fireplace", "props.hearthDepth", L"Hearth depth", DISTANCE, 18, 0, 120},
        {L"Fireplace", "props.hearthHeight", L"Hearth height", DISTANCE, 1, 0, 96},
        {L"Fireplace", "props.pad", L"Hearth pad", CHECK_BOX, 1},
        {L"Chimney", "props.chimney", L"Chimney", CHOICE, 0, 0, 0,
         is(it, "id", "fx-fireplace-corner") ? "auto=Automatic|none=None"
                                             : "auto=Automatic|exterior=Exterior|none=None"},
        {L"Chimney", "props.chimneyWidth", L"Width", POSITIVE, 30, 12, 240},
        {L"Chimney", "props.chimneyDepth", L"Depth", POSITIVE, 20, 12, 240},
        {L"Chimney", "props.pipe", L"Stovepipe", CHOICE, 0, 0, 0,
         "ceiling=To ceiling|roof=Through roof|none=None"},
        {L"Furniture", "props.chairs", L"Include chairs", CHECK_BOX, 1},
        {L"Furniture", "props.seats", L"Seat cushions", INTEGER, 3, 1, is(it, "id", "furn-loveseat") ? 3 : 4},
        {L"Furniture", "props.seat", L"Seat height", CHOICE, 0, 0, 0,
         "counter=Counter (24 in)|bar=Bar (30 in)"},
        {L"Furniture", "props.headboard", L"Headboard", CHOICE, 0, 0, 0,
         "upholstered=Upholstered|panel=Panel|slat=Slats"},
        {L"Furniture", "props.shelves", L"Shelves", INTEGER, 4, 0, 12},
        {L"Furniture", "props.books", L"Show books", CHECK_BOX, 1},
        {L"Furniture", "props.cover", L"Cover", CHECK_BOX},
        {L"Furniture", "props.lit", L"Fire lit", CHECK_BOX, 1},
        {L"Furniture", "props.state", L"Curtains", CHOICE, 0, 0, 0, "open=Open|closed=Closed"},
        {L"Lighting", "props.lumens", L"Brightness in lumens", REAL_VALUE, 800, 0, 200000},
        {L"Lighting", "props.kelvin", L"Color temperature (K)", REAL_VALUE, 2700, 1000, 15000}};
    for (int i = 0; i < COUNT(optional); i++)
        if ((get(defaults, optional[i].path + 6) || (i == 0 && flag(fx, "toCeiling"))) &&
            (!has_lights(o) || wcscmp(optional[i].page, L"Lighting")))
            f[n++] = optional[i];
    if (get(defaults, "surround")) {
        if (is(fx, "kind", "Fireplace"))
            f[n++] = (Setting){L"Fireplace", "props.surround", L"Surround", CHECK_BOX};
        else
            f[n++] = (Setting){L"Fixture",
                               "props.surround",
                               L"Surround walls",
                               CHOICE,
                               0,
                               0,
                               0,
                               "three=Three walls|back=Back only|none=None"};
    }
    Chimney stack;
    if (chimney_info(p, o, &stack)) {
        plan_length(stack_height, stack.top, p);
        f[n++] = (Setting){L"Chimney", "_top", L"Top elevation", READ_FIELD, 0, 0, 0, stack_height};
    }
    wchar_t title[256];
    wide(title, COUNT(title), text(it, "name"));
    Inspector ui = {.title = title, .target = draft, .fields = f, .count = n, .defaults = initial};
    LightPanel panel;
    bool light = has_lights(o);
    if (light)
        append_light_fields(&ui, f, &panel, o);
    if (inspect_settings(&ui)) {
        if (light)
            apply_light_fields(o, draft);
        apply_options(o, draft);
        changed(true);
    }
    drop(draft);
    drop(initial);
    drop(types);
    return true;
}

static void shelf_box(Scene *s, Cabinet c, double left, double right, double z0, double z1, double bottom,
                      double top, uint32_t color0) {
    V q[] = {cabinet_xy(c, left, z0), cabinet_xy(c, right, z0), cabinet_xy(c, right, z1),
             cabinet_xy(c, left, z1)};
    model_block(s, q, bottom, top, color0);
}
static void shelf_model(Scene *s, Json *o, double base) {
    Cabinet c = cabinet(s->plan, o);
    Json *props = c.props;
    double w = c.width * .5, d = c.depth * .5, thick = fmin(.875, fmin(w, d) * .5);
    int n = (int)clamp(round(number(props, "shelves", num(get(item_of(o), "defaultProps"), "shelves"))), 0, 12);
    uint32_t color0 = surface_finish(s, o, "body", NULL, 0x9e7656);
    shelf_box(s, c, -w, w, -d, -d + thick * .6, base, base + c.height, color0);
    for (int i = 0; i < 2; i++) {
        double l = i ? w - thick : -w;
        shelf_box(s, c, l, l + thick, -d, d, base, base + c.height, color0);
    }
    double step = (c.height - thick) / (n + 1);
    const char *slots[] = {"books", "books2", "books3"};
    uint32_t books[3];
    for (int j = 0; j < 3; j++)
        books[j] = surface_finish(s, o, slots[j], NULL, 0x625342);
    for (int i = 0; i <= n + 1; i++) {
        double z = base + step * i;
        shelf_box(s, c, -w + thick, w - thick, -d, d, z, z + thick, color0);
        if (!option(props, "books", true) || i > n || step < thick + 1)
            continue;
        double x = -w + thick + .4;
        int j = 0;
        while (x < w * .75 && j < 96) {
            double width = .7 + ((i * 31 + j * 13) % 6) * .16;
            double y = d - 1 - (j % 4) * .2;
            if (x + width > w - thick || y <= -d + thick)
                break;
            shelf_box(s, c, x, x + width, fmax(-d + thick, y - 7), y, z + thick,
                      z + thick + fmin(11, step - thick - 1) * (.77 + ((j * 17 + i * 3) % 9) * .025),
                      books[(i + j * 2) % 3]);
            x += width + .05;
            j++;
        }
    }
}
bool item_mesh(Scene *s, Json *o, double base) {
    if (is(o, "catalogId", "furn-bookshelf") || is(o, "catalogId", "furn-bookcase")) {
        shelf_model(s, o, base);
        return true;
    }
    return hearth_mesh(s, o, base);
}

bool accepts_treatment(Json *o) {
    Json *def = definition(app.lib, o);
    if (is(o, "kind", "window"))
        return !is(def, "family", "niche");
    if (!is(o, "kind", "door"))
        return false;
    if (is(def, "family", "sliding"))
        return true;
    if (!is(def, "family", "double") && !is(def, "family", "hinged"))
        return false;
    const char *design = *text(o, "design") ? text(o, "design") : text(def, "design");
    return strstr(design, "lite") || strstr(design, "glass");
}
double blind_default(Json *o) {
    const char *type = text(get(o, "treatments"), "blinds");
    return SAME(type, "roller") ? 45 : SAME(type, "roman") ? 55 : SAME(type, "cellular") ? 60 : 100;
}
static Json *under_treatment(Json *p, Json *o) {
    Json *ops = get(p, "openings"), *nearest = NULL;
    double best = INFINITY;
    V back = add(xy(o), rotate(v(0, -num(o, "depth") * .5), num(o, "rotation")));
    EACH (ops, i) {
        Json *op = at(ops, i);
        if (!accepts_treatment(op))
            continue;
        Json *w = host(p, op);
        if (!w || !is(o, "levelId", text(w, "levelId")) || length(vec(w)) < .01)
            continue;
        V u = unit(vec(w)), q = sub(back, pt(w, "a"));
        if (fabs(cross(q, u)) > num(w, "thickness") * .5 + 3)
            continue;
        double dx = fabs(dot(q, u) - num(op, "offset"));
        if (dx <= num(op, "width") * .5 + 6 && dx < best) {
            nearest = op;
            best = dx;
        }
    }
    return nearest;
}
static void attach_treatments(Json *p, bool migration) {
    Json *objects = get(p, "objects");
    for (int i = 0; i < count(objects); i++) {
        Json *o = at(objects, i), *opt = get(o, "props");
        if (!get(opt, "_attach"))
            continue;
        unset(opt, "_attach");
        if (migration)
            continue;
        Json *op = under_treatment(p, o);
        if (!op)
            continue;
        Json *t = ensure(op, "treatments", OBJECT);
        if (is(o, "catalogId", "furn-curtains"))
            setstr(t, "curtains", is(opt, "state", "closed") ? "panels-closed" : "panels");
        else if (get(opt, "curtains"))
            setstr(t, "curtains", text(opt, "curtains"));
        else if (get(opt, "blinds")) {
            setstr(t, "blinds", text(opt, "blinds"));
            unset(t, "lowered");
        } else
            continue;
        if (p == plan() && selected(o)) {
            toggle_selection(o);
            if (!selected(op))
                toggle_selection(op);
        }
        erase(p, o);
        i--;
    }
}
typedef struct {
    Scene *scene;
    V center, u, n;
    double floor, sill, top, w, trim;
    uint32_t curtain, sheer, rod, blind, shade;
} WindowCover;
static V cover_point(WindowCover *c, double x, double y) {
    return add(c->center, add(mul(c->u, x), mul(c->n, y)));
}
static V3 cover_xyz(WindowCover *c, double x, double y, double h) {
    V p = cover_point(c, x, y);
    return (V3){p.x, h, p.y};
}
static void rail_cover(WindowCover *c, double x0, double x1, double y, double z, double radius, uint32_t rgb) {
    cylinder_model(c->scene, cover_xyz(c, x0, y, z), cover_xyz(c, x1, y, z), radius, radius, 12, rgb);
}
static void slat(WindowCover *c, double x, double w, double y, double d, double z0, double z1, uint32_t rgb) {
    V a = cover_point(c, x - w * .5, y), b = cover_point(c, x + w * .5, y);
    bar_model(c->scene, a, b, d, z0, z1, rgb);
}
static void pleats(WindowCover *c, double from, double to, double bottom, double top, double y, double wave,
                   double period, uint32_t rgb) {
    if (from >= to || bottom >= top)
        return;
    int n = (int)clamp(ceil((to - from) * 8 / period), 8, 1200);
    V3 prev0 = cover_xyz(c, from, y, bottom), prev1 = cover_xyz(c, from, y, top);
    for (int i = 1; i <= n; i++) {
        double x = from + (to - from) * i / n, z = y + wave * sin((x - from) * 2 * PI / period);
        V3 a = cover_xyz(c, x, z, bottom), b = cover_xyz(c, x, z, top);
        model_quad(c->scene, prev0, a, b, prev1, rgb);
        prev0 = a;
        prev1 = b;
    }
}
static void drapes(WindowCover *c, Json *t) {
    const char *type = text(t, "curtains");
    if (!*type || SAME(type, "none"))
        return;
    double half = c->w * .5 + c->trim;
    if (SAME(type, "cafe")) {
        double mid = (c->sill + c->top) * .5;
        rail_cover(c, -half, half, 1.6, mid, .3, c->rod);
        pleats(c, -half, -.2, c->sill + .25, mid - .2, 1.6, .7, 2.8, c->curtain);
        pleats(c, .2, half, c->sill + .25, mid - .2, 1.6, .7, 2.8, c->curtain);
        return;
    }
    half += 8;
    double top = c->top + c->trim + clamp(number(t, "above", 4), 0, 48), rod = top - 1;
    double bottom = fmin(c->floor + clamp(number(t, "floor", .5), 0, 120), rod - 6);
    bool closed = SAME(type, "panels-closed");
    double width = closed ? half - 1.2 : clamp(half * .36, 8, half - 2), period = closed ? 4.4 : 2.4;
    rail_cover(c, -half, half, 4.5, rod, .55, c->rod);
    for (int j = 0; j < 2; j++) {
        double x = j ? half - 1 - width : -half + 1;
        pleats(c, x, x + width, bottom, rod - .4, 4.5, closed ? 1.1 : 1.7, period, c->curtain);
        double end = j ? half : -half;
        rail_cover(c, end - .8, end + .8, 4.5, rod, 1.05, c->rod);
        int n = (int)clamp(round(width / period), 1, 256);
        for (int k = 0; k < n; k++) {
            double loc = x + width * (k + .5) / n;
            rail_cover(c, loc - .12, loc + .12, 4.5, rod, .76, c->rod);
        }
    }
    if (SAME(type, "sheers")) {
        rail_cover(c, -half + .5, half - .5, 2.4, rod - .6, .3, c->rod);
        pleats(c, -half + 1, half - 1, bottom + .5, rod - .9, 2.4, .6, 3.2, c->sheer);
    }
    if (SAME(type, "valance")) {
        pleats(c, -half - 2, half + 2, rod - 13, top + .5, 6.3, .8, 3, c->curtain);
        slat(c, 0, half * 2 + 4.4, 3.7, 7.4, top + .5, top + 1.25, c->curtain);
    }
}
static void blinds(WindowCover *c, Json *o, Json *t) {
    const char *style = text(t, "blinds");
    if (!*style || SAME(style, "none"))
        return;
    bool outside = is(o, "kind", "door");
    double width = outside ? c->w + 2 * c->trim + 1 : fmax(4, c->w - .75);
    double top = c->top + (outside ? c->trim + 1.75 : -.4), bottom = c->sill + (outside ? .5 : .4),
           y = outside ? 2.6 : -1.3;
    double fraction = clamp(number(t, "lowered", blind_default(o)), 0, 100) * .01;
    double length0 = fmax(0, top - 2 - bottom), low = top - 2 - length0 * fraction;
    slat(c, 0, width, y, 2.2, top - 2, top, c->blind);
    if (SAME(style, "mini-blinds") || SAME(style, "blinds")) {
        bool wood = SAME(style, "blinds");
        double spacing = wood ? 1.75 : .85, depth = wood ? 2 : 1, thick = wood ? .12 : .04;
        for (int i = 1; i <= 1024; i++) {
            double z = top - 2 - spacing * i;
            if (z <= low + .5)
                break;
            double x = width * .5 - .1;
            V3 a = cover_xyz(c, -x, y - depth * .45, z + depth * .22),
               b = cover_xyz(c, x, y - depth * .45, z + depth * .22),
               near1 = cover_xyz(c, x, y + depth * .45, z - depth * .22),
               near0 = cover_xyz(c, -x, y + depth * .45, z - depth * .22);
            model_quad(c->scene, a, b, near1, near0, c->blind);
        }
        int raised = (int)clamp(round(length0 * (1 - fraction) / spacing), 0, 40);
        for (int i = 0; i < raised; i++) {
            double z = top - 2.2 - (i + 1) * thick * 1.4;
            slat(c, 0, width - .2, y, depth, z, z + thick, c->blind);
        }
        slat(c, 0, width - .1, y, depth + .15, low, low + (wood ? .8 : .45), c->blind);
        for (int i = -1; i <= 1; i += 2)
            slat(c, i * width * .33, .08, y + depth * .5, .06, low, top - 2, c->blind);
    } else if (SAME(style, "vertical")) {
        double extent = fmax(3, width * fmax(.12, fraction)), angle = fraction < .99 ? 1.35 : .7;
        int leaves = (int)clamp(floor(extent / 3), 1, 1000);
        for (int i = 0; i < leaves; i++) {
            double x = -width * .5 + 1.75 +
                       i * (fraction < .99 ? fmin(3, extent / leaves) : (width - 3.5) / fmax(1, leaves - 1));
            V mid = cover_point(c, fmin(x, width * .5 - 1.75), y + .4), arm = mul(rotate(c->u, angle), 1.75);
            bar_model(c->scene, sub(mid, arm), add(mid, arm), .06, outside ? c->floor + .75 : bottom, top - 2.2,
                      c->blind);
        }
    } else if (SAME(style, "roller")) {
        rail_cover(c, -width * .5 + .3, width * .5 - .3, y + .3, top - 1, 1, c->shade);
        slat(c, 0, width - .8, y + 1.1, .06, low, top - 2, c->shade);
        slat(c, 0, width - .6, y + 1.1, .5, low - .45, low + .45, c->blind);
    } else if (SAME(style, "roman")) {
        slat(c, 0, width - .4, y + .6, .12, low + 1.5, top - .5, c->shade);
        for (int i = 0; i < (fraction > .97 ? 1 : 3); i++)
            rail_cover(c, -width * .5 + .2, width * .5 - .2, y + .9, low + 1.5 + i * 2.6, 1.25, c->shade);
    } else if (SAME(style, "cellular")) {
        for (int i = 0; i < 1024; i++) {
            double z = top - 3.5 - i * 1.5;
            if (z < low - .01)
                break;
            slat(c, 0, width - .4, y + .3, .9, z + .125, z + 1.375, c->shade);
            slat(c, 0, width - .4, y + .3, .6, z, z + .25, c->shade);
        }
        slat(c, 0, width - .4, y + .3, 1, low - .7, low, c->blind);
    }
}
void treatment_model(Scene *s, Json *o, Json *w, double sill) {
    Json *t = get(o, "treatments");
    if (!t || !accepts_treatment(o) || !visible(s->plan, "window-treatments", true))
        return;
    V mid = along(w, num(o, "offset")), u = unit(vec(w)), n = perp(u);
    double side = -opening_side(s->lib, s->plan, s->faces, w, o, NULL, NULL);
    n = mul(n, side);
    u = mul(u, side);
    Json *r = resolve_opening(s->plan, definition(s->lib, o), o), *trim = get(r, "casing");
    double cw = option(trim, "interior", true) && !is(trim, "style", "none")
                    ? clamp(number(trim, "width", 3.5), 0, 36)
                    : 0;
    drop(r);
    WindowCover c = {
        s,
        add(mid, mul(n, num(w, "thickness") * .5)),
        u,
        n,
        sill - num(o, "sill"),
        sill,
        sill + num(o, "height"),
        num(o, "width"),
        cw,
        surface_finish(s, o, "curtain", "fabric-linen", 0xe1d9c8),
        surface_finish(s, o, "sheer", "furn-sheer", 0xf2efe6),
        surface_finish(s, o, "rod", "metal-black", 0x302f30),
        surface_finish(s, o, "blind", is(t, "blinds", "blinds") ? "wood-white-oak" : "plastic-white", 0xf6f5ee),
        surface_finish(s, o, "shade", "fabric-white", 0xf4f2ef)};
    drapes(&c, t);
    blinds(&c, o, t);
}
