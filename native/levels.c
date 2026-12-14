#include "desktop.h"

bool building_room(Json *p, const Room *r) {
    if (!r)
        return false;
    const char *kind = room_kind(app.lib, p, r->tag);
    return !SAME(kind, "exterior") && !SAME(kind, "porch");
}
static int outside(Json *p, Faces *f, Stretch e) {
    bool left = e.left >= 0 && building_room(p, f->room + e.left),
         right = e.right >= 0 && building_room(p, f->room + e.right);
    return (int)left - (int)right;
}
static void copy_face(Json *p, Json *w, Json *target, Faces *f, int start, int end, bool right) {
    Json *m = get(p, "materials");
    if (!count(m))
        return;
    double best = 0;
    int room = -1;
    for (int i = start; i <= end; i++) {
        Stretch e = f->edge[i];
        double length0 = dist(e.a, e.b);
        if (length0 > best) {
            best = length0;
            room = right ? e.right : e.left;
        }
    }
    char key[768];
    const char *side = right ? "right" : "left", *ref = room >= 0 ? id(f->room[room].tag) : "outside";
    snprintf(key, sizeof key, "%s:%s@%s", id(w), side, ref);
    const char *paint = text(m, key);
    if (!*paint) {
        snprintf(key, sizeof key, "%s:%s", id(w), side);
        paint = text(m, key);
    }
    if (*paint) {
        snprintf(key, sizeof key, "%s:%s", id(target), side);
        setstr(m, key, paint);
    }
}
static void derived_finishes(Json *p, Json *w, Json *target) {
    Json *m = get(p, "materials");
    size_t length0 = strlen(id(w));
    for (int i = count(m) - 1; i >= 0; i--) {
        Json *entry = at(m, i);
        if (strncmp(entry->key, id(w), length0) || entry->key[length0] != ':')
            continue;
        const char *slot = entry->key + length0 + 1;
        if (!strncmp(slot, "left@", 5) || !strncmp(slot, "right@", 6) || SAME(slot, "left") ||
            SAME(slot, "right"))
            continue;
        char key[768];
        int n = snprintf(key, sizeof key, "%s:%s", id(target), slot);
        if (n > 0 && n < COUNT(key))
            put(m, key, copy(entry));
    }
}
// Only merge breaks at the ends of partitions left behind on the source
// floor. A break placed along an uninterrupted exterior wall is intentional.
static void merge_derived_at(Json *p, Json *walls, int first, V point0) {
    for (int i = first; i < count(walls); i++) {
        Json *a = at(walls, i);
        if (dist(pt(a, "a"), point0) > .01 && dist(pt(a, "b"), point0) > .01)
            continue;
        for (int j = i + 1; j < count(walls); j++) {
            Json *b = at(walls, j);
            if ((dist(pt(b, "a"), point0) < .01 || dist(pt(b, "b"), point0) < .01) && join_wall(p, a, b))
                return;
        }
    }
}
void derive_walls(Json *p, Json *from, Json *target, bool basement) {
    if (!from || !target || from == target)
        return;
    Faces faces = detect(p, id(from));
    Json *curves = node(OBJECT), *walls = get(p, "walls"), *copied = node(OBJECT);
    int first = count(walls);
    bool merge = !basement && option(settings(p), "autoMergeCollinearWalls", true);
    for (int i = 0; i < faces.edges; i++) {
        Stretch e = faces.edge[i];
        Json *w = e.wall;
        int side = outside(p, &faces, e);
        if (!side || is(w, "kind", "divider") || is(w, "kind", "railing") || is(w, "kind", "deck-railing") ||
            is(w, "kind", "slab-footing"))
            continue;
        int start = i;
        while (i + 1 < faces.edges) {
            Stretch next = faces.edge[i + 1];
            if (next.wall != w || outside(p, &faces, next) != side || dist(e.b, next.a) > .01)
                break;
            e.b = next.b;
            i++;
        }
        Json *o = create(p, "walls", id(target));
        if (basement) {
            setstr(o, "kind", "foundation");
            setnum(o, "thickness", 8);
        } else {
            Json *props = copy(w);
            const char *strip[] = {"id",           "levelId",     "pony", "heightB", "foundationAuto",
                                   "footingWidth", "footingDepth"};
            for (int j = 0; j < COUNT(strip); j++)
                unset(props, strip[j]);
            if (is(w, "kind", "foundation")) {
                unset(props, "kind");
                unset(props, "typeId");
                setstr(props, "typeAuto", "position");
            }
            Json *curve = get(props, "curve");
            if (curve && *id(curve)) {
                const char *old = id(curve);
                if (!get(curves, old))
                    setstr(curves, old, id(o));
                setstr(curve, "id", text(curves, old));
            }
            merge_fields(o, props);
            drop(props);
            unset(o, "ifcGuid");
            unset(o, "ifcPlatformGuid");
            derived_finishes(p, w, o);
            copy_face(p, w, o, &faces, start, i, false);
            copy_face(p, w, o, &faces, start, i, true);
        }
        setpt(o, "a", e.a);
        setpt(o, "b", e.b);
        setnum(o, "height", num(target, "height"));
        if (merge) {
            if (get(copied, id(w)) && dist(pt(copied, id(w)), e.a) < .01)
                merge_derived_at(p, walls, first, e.a);
            setpt(copied, id(w), e.b);
        }
    }
    if (merge) {
        for (int i = 0; i < first; i++) {
            Json *w = at(walls, i);
            if (!is(w, "levelId", id(from)) || get(copied, id(w)))
                continue;
            merge_derived_at(p, walls, first, pt(w, "a"));
            merge_derived_at(p, walls, first, pt(w, "b"));
        }
    }
    drop(copied);
    free_faces(&faces);
    drop(curves);
}
static double wall_peak(Json *w) {
    return fmax(num(w, "height"), num(w, "heightB"));
}
// Compare only raised walls, using the last saved undo step as the baseline.
// A tall wall outside the upper footprint is allowed to continue past it.
int raised_floor(const Document *d, double *top, int *hits) {
    Json *p = d->plan, *levels = get(p, "levels"), *walls = get(p, "walls"), *original = NULL;
    *top = 0;
    *hits = 0;
    int result = -1;
    for (int i = 0; i + 1 < count(levels); i++) {
        Json *floor0 = at(levels, i), *above = at(levels, i + 1);
        if (!is(floor0, "kind", "floor") || !is(above, "kind", "floor"))
            continue;
        Faces rooms = {0};
        Json *outlines = NULL;
        bool ready = false;
        EACH (walls, j) {
            Json *w = at(walls, j);
            if (!is(w, "levelId", id(floor0)) || wall_peak(w) <= num(floor0, "height") + .5 ||
                is(w, "kind", "divider") || is(w, "kind", "deck-railing") || is(w, "kind", "railing") ||
                is(w, "kind", "slab-footing"))
                continue;
            if (!original) {
                original = saved_walls(d);
                if (!original)
                    return -1;
            }
            Json *before = at(original, j);
            if (!is(before, "id", id(w)))
                before = find_id(original, id(w));
            if (!before || wall_peak(w) <= wall_peak(before) + .01)
                continue;
            if (!ready) {
                rooms = detect(p, id(above));
                outlines = level_footprints(p, &rooms);
                ready = true;
            }
            V mid = mul(add(pt(w, "a"), pt(w, "b")), .5);
            bool over = room_at(&rooms, mid) >= 0;
            EACH (outlines, k)
                if (in_outline(at(outlines, k), mid)) {
                    over = true;
                    break;
                }
            if (over) {
                *top = fmax(*top, wall_peak(w));
                (*hits)++;
            }
        }
        free_faces(&rooms);
        drop(outlines);
        if (*hits) {
            result = i;
            break;
        }
    }
    drop(original);
    return result;
}
static bool follows_height(Json *w, Json *l) {
    double old = num(l, "height");
    return is(w, "levelId", id(l)) && fabs(num(w, "height") - old) < 1e-6 &&
           fabs(number(w, "heightB", old) - old) < 1e-6 && !is(w, "kind", "railing") &&
           !is(w, "kind", "slab-footing") && !is(w, "kind", "divider") && !is(w, "kind", "deck-railing");
}
static bool height_fits(Json *p, Json *l, double h) {
    if (!isfinite(h) || h < 1 || h > 12000)
        return false;
    if (h >= num(l, "height"))
        return true;
    Json *ops = get(p, "openings");
    EACH (ops, i) {
        Json *o = at(ops, i);
        if (num(o, "sill") + num(o, "height") > h + .001 && follows_height(host(p, o), l))
            return false;
    }
    return true;
}
static void change_height(Json *p, Json *l, double h) {
    if (fabs(h - num(l, "height")) < 1e-7)
        return;
    h = round(h * 1000) / 1000;
    if (h == num(l, "height"))
        return;
    Json *walls = get(p, "walls");
    EACH (walls, i) {
        Json *w = at(walls, i);
        if (!follows_height(w, l))
            continue;
        setnum(w, "height", h);
        if (get(w, "heightB"))
            setnum(w, "heightB", h);
    }
    setnum(l, "height", h);
}
bool floor_settings(Json *p, int index, Json *options) {
    Json *a = get(p, "levels"), *l = at(a, index), *below = at(a, index - 1);
    if (!l)
        return false;
    double thickness = number(options, "floorThickness", num(l, "floorThickness"));
    double h = number(options, "height", num(l, "height")),
           elev = number(options, "elevation", num(l, "elevation"));
    if (!isfinite(thickness + elev) || thickness < 0 || thickness > 1200)
        return false;
    bool explicit_floor = fabs(elev - num(l, "elevation")) > 1e-5;
    bool below_changed = get(options, "_below") || explicit_floor;
    double under = num(below, "height");
    if (below_changed) {
        if (!is(l, "kind", "floor") || !is(below, "kind", "floor"))
            return false;
        under = number(options, "_below", elev - num(below, "elevation") - thickness);
        if (under < 24 || !height_fits(p, below, under))
            return false;
    }
    if (is(l, "kind", "floor") && is(below, "kind", "floor"))
        elev = num(below, "elevation") + under + thickness;
    if (get(options, "_ceiling"))
        h = num(options, "_ceiling") - elev;
    if (!height_fits(p, l, h) || (h < 24 && is(l, "kind", "floor") && h != num(l, "height")))
        return false;
    if (below_changed)
        change_height(p, below, under);
    change_height(p, l, h);
    setnum(l, "floorThickness", thickness);
    const char *name = text(options, "name");
    name += strspn(name, " \n\r\t");
    if (*name) {
        size_t n = strlen(name);
        char *clean = resize(NULL, n + 1);
        memcpy(clean, name, n + 1);
        while (n && strchr(" \n\r\t", clean[n - 1]))
            clean[--n] = 0;
        setstr(l, "name", clean);
        free(clean);
    }
    restack(p);
    return true;
}
typedef struct {
    Inspector *ui;
    Json *below, *above;
    char *location, *above_text;
} FloorEdit;
static void floor_diagram(HDC dc, RECT r, Json *draft, void *context) {
    FloorEdit *e = context;
    double height = num(draft, "height"), thickness = num(draft, "floorThickness");
    double platform = num(e->above, "floorThickness");
    SpecPreview preview = {.plan = plan(), .technique = 4, .scale = 1};
    preview.room = (RoomSection){.valid = true,
                                 .above = e->above != NULL,
                                 .below = e->below != NULL,
                                 .floor = .75,
                                 .floor_finish = .75,
                                 .slab = fmax(0, thickness - .75),
                                 .ceiling = height,
                                 .finish = .5,
                                 .depth = joist_stock(plan(), floor_data(), true)->depth,
                                 .peak = height,
                                 .upper = height + platform,
                                 .platform = platform};
    preview_paint(&preview, dc, r);
}
static void floor_value(HWND h, Json *edits, Json *draft, const char *key, double value) {
    double prior = number(edits, key, num(draft, key));
    unset(edits, key);
    setnum(draft, key, value);
    if (fabs(prior - value) > 1e-7)
        refresh_inspector_field(h, key);
}
static void floor_edits(HWND h, Json *edits, void *context) {
    FloorEdit *e = context;
    Json *draft = e->ui->target, *l = floor_data(), *below = e->below;
    e->ui->validation_error = NULL;
    bool living = is(l, "kind", "floor"), movable = living && is(below, "kind", "floor");
    double height = number(edits, "height", num(draft, "height"));
    double z = number(edits, "elevation", num(draft, "elevation"));
    double t = number(edits, "floorThickness", num(draft, "floorThickness"));
    double under = number(edits, "_below", num(draft, "_below"));
    if (movable) {
        if (fabs(z - num(draft, "elevation")) > 1e-7)
            under = z - num(below, "elevation") - t;
        else
            z = num(below, "elevation") + under + t;
        if ((under < 24 || under > 12000) && fabs(under - num(below, "height")) > 1e-7)
            e->ui->validation_error =
                L"Check the elevation and floor structure against the ceiling height below.";
        else if (!height_fits(plan(), below, under))
            e->ui->validation_error = L"The ceiling below would cut through a door or window.";
    } else if (!living && e->above)
        z = num(e->above, "elevation") - num(e->above, "floorThickness") - height;
    if (get(edits, "_ceiling") && fabs(num(edits, "_ceiling") - num(draft, "_ceiling")) > 1e-7)
        height = num(edits, "_ceiling") - z;
    if (living && (height < 24 || height > 12000) && fabs(height - num(l, "height")) > 1e-7)
        e->ui->validation_error = L"Choose a ceiling elevation within the allowed height above this floor.";
    else if (!height_fits(plan(), l, height))
        e->ui->validation_error = L"The ceiling would cut through a door or window.";
    if (e->ui->validation_error)
        return;
    floor_value(h, edits, draft, "height", height);
    floor_value(h, edits, draft, "floorThickness", t);
    if (living)
        floor_value(h, edits, draft, "_ceiling", z + height);
    if (movable) {
        floor_value(h, edits, draft, "elevation", z);
        floor_value(h, edits, draft, "_below", under);
    } else if (!living) {
        plan_length(e->location, z, plan());
        refresh_inspector_field(h, "_floor");
    }
    if (e->above) {
        char higher[64];
        plan_length(higher, z + height + num(e->above, "floorThickness"), plan());
        snprintf(e->above_text, 384, "%s at %s", text(e->above, "name"), higher);
        refresh_inspector_field(h, "_above");
    }
}
static void edit_floor(void) {
    Json *l = floor_data(), *temp = copy(l), *levels = get(plan(), "levels");
    Json *below = at(levels, app.level - 1), *above = at(levels, app.level + 1);
    bool floor0 = is(l, "kind", "floor"), can = floor0 && is(below, "kind", "floor");
    double z = num(l, "elevation");
    char location[64], higher[64], info[384], title[512];
    plan_length(location, z, plan());
    plan_length(higher, num(above, "elevation"), plan());
    snprintf(info, sizeof info, "%s at %s", text(above, "name"), higher);
    snprintf(title, sizeof title, "%s Defaults", text(l, "name"));
    wchar_t wide_title[512];
    wide(wide_title, COUNT(wide_title), title);
    Setting fields[9];
    int n = 0;
    fields[n++] = (Setting){L"Structure", "name", L"Floor name", LABEL};
    if (can)
        fields[n++] = (Setting){L"Structure", "elevation", L"Floor elevation", DISTANCE, z, -1e7, 1e7};
    else
        fields[n++] = (Setting){
            L"Structure", "_floor", floor0 ? L"Floor 1 datum" : L"Foundation elevation", READ_FIELD, 0, 0, 0,
            location};
    if (floor0)
        fields[n++] = (Setting){L"Structure", "_ceiling", L"Ceiling elevation", DISTANCE, z + num(l, "height"),
                                -1e7,         1e7};
    fields[n++] =
        (Setting){L"Structure", "height", L"Rough ceiling height", POSITIVE, 96, floor0 ? 24 : 1, 12000};
    if (can)
        fields[n++] = (Setting){L"Structure", "_below", L"Ceiling height below", POSITIVE, num(below, "height"),
                                24,           12000};
    if (above)
        fields[n++] = (Setting){L"Structure", "_above", L"Floor above", READ_FIELD, 0, 0, 0, info};
    fields[n++] = (Setting){
        L"Structure", "floorThickness", floor0 ? L"Floor structure" : L"Slab thickness", DISTANCE, 12, 0, 1200};
    fields[n++] = (Setting){L"Structure",
                            "_walls",
                            L"Default wall heights",
                            READ_FIELD,
                            0,
                            0,
                            0,
                            "Follow this floor's rough ceiling"};
    if (floor0)
        setnum(temp, "_ceiling", z + num(l, "height"));
    if (can)
        setnum(temp, "_below", num(below, "height"));
    FloorEdit e = {.below = below, .above = above, .location = location, .above_text = info};
    Inspector ui = {
        wide_title,
        temp,
        fields,
        n,
        .context = &e,
        .on_edit = floor_edits,
        .diagram = floor_diagram,
        .help = L"The rough ceiling sets the usual height for rooms and walls on this floor. The floor above "
                L"sits on this ceiling plus its floor structure. Raising the ceiling raises all floors above "
                L"it. Floor 1 stays at zero. Editing an upper floor's elevation changes the ceiling below it."};
    e.ui = &ui;
    if (inspect_settings(&ui)) {
        unset(temp, "_ceiling");
        if (!can || fabs(num(temp, "_below") - num(below, "height")) < 1e-7)
            unset(temp, "_below");
        changed(floor_settings(plan(), app.level, temp));
    }
    drop(temp);
}
static void build_floor(bool insert) {
    if (insert && !is(floor_data(), "kind", "floor")) {
        notice(L"Choose a living floor to insert a floor below it.");
        return;
    }
    Json *p = plan(), *a = get(p, "levels"), *options = node(OBJECT), *sources = node(ARRAY);
    Json *blank = list_row(sources, "Blank floor", "");
    setstr(blank, "id", "blank");
    EACH (a, i) {
        Json *l = at(a, i), *row = list_row(sources, text(l, "name"), "");
        setstr(row, "id", id(l));
    }
    int index = insert ? app.level : count(a);
    const char *method = "levels.newFloorMethod";
    setstr(options, "from",
           is(app.prefs, method, "blank") ? "blank" : id(at(a, insert ? app.level : count(a) - 1)));
    setnum(options, "height", num(settings(p), "ceilingHeight"));
    setnum(options, "floorThickness", num(settings(p), "floorThickness"));
    const Setting fields[] = {{L"Floor", "from", L"Derive exterior walls from", CHOICE, 0, 0, 0, NULL, sources},
                              {L"Floor", "name", L"Name (blank to number)", LABEL},
                              {L"Floor", "height", L"Ceiling height", POSITIVE, 96, 24, 12000},
                              {L"Floor", "floorThickness", L"Floor structure below", POSITIVE, 12, .01, 1200}};
    FloorEdit e = {.below = at(a, index - 1), .above = at(a, index)};
    Inspector ui = {insert ? L"Insert New Floor" : L"Build New Floor",
                    options,
                    fields,
                    COUNT(fields),
                    .context = &e,
                    .diagram = floor_diagram};
    if (inspect_settings(&ui)) {
        Json *from = is(options, "from", "blank") ? NULL : find_id(a, text(options, "from"));
        trim_field(options, "name");
        Json *l = new_floor(p, index, from, options);
        if (l) {
            setstr(app.prefs, method, from ? "derive" : "blank");
            preferences_save();
            app.level = index;
            select_one(NULL);
        }
        changed(l != NULL);
    }
    drop(sources);
    drop(options);
}
Json *reference_floor(void) {
    if (!app.ghost)
        return NULL;
    Json *levels = get(plan(), "levels");
    Json *chosen = *app.reference_level ? find_id(levels, app.reference_level) : NULL;
    if (chosen && chosen != floor_data())
        return chosen;
    return at(levels, app.level ? app.level - 1 : 1);
}
static void reference_edit(HWND h, Json *changes, void *context) {
    enable_inspector_field(h, "reference", option(changes, "below", flag(context, "below")));
}
static void change_reference(void) {
    Json *levels = get(plan(), "levels"), *opts = node(OBJECT), *choices = node(ARRAY);
    list_row(choices, "Automatic (below, or above on the lowest floor)", "");
    EACH (levels, i) {
        Json *l = at(levels, i);
        setstr(list_row(choices, text(l, "name"), ""), "id", id(l));
    }
    setstr(opts, "current", level_id());
    setbool(opts, "below", app.ghost);
    setbool(opts, "above", app.above);
    setstr(opts, "reference", app.reference_level);
    const Setting f[] = {{L"Floor", "current", L"Current floor", CHOICE, 0, 0, 0, NULL, levels},
                         {L"Floor", "below", L"Show reference floor", CHECK_BOX},
                         {L"Floor", "above", L"Also show floor above", CHECK_BOX},
                         {L"Floor", "reference", L"Reference floor", CHOICE, 0, 0, 0, NULL, choices}};
    Inspector ui = {L"Change Floor and Reference", opts, f, COUNT(f), .context = opts,
                    .on_edit = reference_edit};
    if (inspect_settings(&ui)) {
        snprintf(app.reference_level, sizeof app.reference_level, "%s", text(opts, "reference"));
        if (flag(opts, "below") != app.ghost || flag(opts, "above") != app.above) {
            setbool(app.prefs, "showBelow", flag(opts, "below"));
            setbool(app.prefs, "showAbove", flag(opts, "above"));
            preferences_apply();
            preferences_save();
        }
        EACH (levels, i)
            if (is(opts, "current", id(at(levels, i)))) {
                if (app.level != i)
                    change_floor(i);
                break;
            }
        update_ui();
        redraw();
    }
    drop(choices);
    drop(opts);
}
bool level_command(int cmd) {
    switch (cmd) {
    case FLOOR_SPEC:
        edit_floor();
        return true;
    case NEW_FLOOR:
    case INSERT_LEVEL:
        build_floor(cmd == INSERT_LEVEL);
        return true;
    case GO_TO_LEVEL:
        change_reference();
        return true;
    default:
        return false;
    }
}
