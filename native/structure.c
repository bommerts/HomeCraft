#include "desktop.h"

static const double beam_depths[] = {3.5, 5.5, 7.25, 9.25, 11.25};
int beam_size(Json *o) {
    if (fabs(num(o, "width") - num(o, "plies") * 1.5) > .059999 || num(o, "plies") < 1)
        return 0;
    for (int i = 0; i < COUNT(beam_depths); i++)
        if (fabs(num(o, "depth") - beam_depths[i]) < .06)
            return 4 + 2 * i;
    return 0;
}
void beam_label(Json *o, bool custom, char name[256]) {
    int n = beam_size(o), plies = (int)clamp(round(num(o, "plies")), 1, 8);
    const char *label = text(o, "label");
    label += strspn(label, " \t\r\n");
    if (custom && *label) {
        snprintf(name, 256, "%s", label);
        size_t len = strlen(name);
        while (len && strchr(" \t\r\n", name[len - 1]))
            name[--len] = 0;
    } else if (n) {
        if (plies > 1)
            snprintf(name, 256, "%d-2x%d BEAM", plies, n);
        else
            snprintf(name, 256, "2x%d BEAM", n);
    } else {
        char w[64], h[64];
        format_length(w, num(o, "width"), INCHES, 8);
        format_length(h, num(o, "depth"), INCHES, 8);
        w[strcspn(w, "\"")] = 0;
        h[strcspn(h, "\"")] = 0;
        snprintf(name, 256, "%sx%s BEAM", w, h);
    }
}
double beam_top(Library lib, Json *p, Json *level, const Faces *faces, Json *o) {
    if (get(o, "top") && get(o, "top")->kind == NUMBER)
        return num(o, "top");
    return ceiling_at(lib, p, level, faces, mul(add(pt(o, "a"), pt(o, "b")), .5), NULL);
}

int structure_kind(Json *o) {
    const char *name = text(o, "catalogId");
    if (!strncmp(name, "col-", 4))
        return 1;
    if (!strncmp(name, "soffit-", 7))
        return 2;
    return 0;
}
static void fit_size(Json *o, double ceiling) {
    double height = num(o, "height"), above = num(o, "elevation");
    if (structure_kind(o) == 1) {
        above = 0;
        height = fmax(12, ceiling);
    } else {
        above = fmax(0, above);
        if (ceiling - above >= 1)
            height = ceiling - above;
        else
            above = fmax(0, ceiling - height);
    }
    setnum(o, "height", round(height * 100) / 100);
    setnum(o, "elevation", round(above * 100) / 100);
}
static void fit_structure(Json *p, Json *level, const Faces *f, Json *o) {
    Json *props = get(o, "props"), *fit = get(props, "fitted");
    bool fresh = flag(props, "autoFit");
    int kind = structure_kind(o);
    if (!kind)
        return;
    double height = num(o, "height"), above = num(o, "elevation");
    if (!fresh && count(fit) == 2 &&
        (fabs(height - at(fit, 0)->number) > .01 || fabs(above - at(fit, 1)->number) > .01)) {
        unset(props, "fitted");
        unset(props, "fitCeiling");
        unset(props, "autoFit");
        if (!count(props))
            unset(o, "props");
        return;
    }
    double bottom = 0;
    double ceiling = ceiling_at(app.lib, p, level, f, xy(o), &bottom);
    fit_size(o, ceiling - bottom);
    unset(props, "autoFit");
    setbool(props, "fitCeiling", true);
    fit = put(props, "fitted", node(ARRAY));
    push_number(fit, num(o, "height"));
    push_number(fit, num(o, "elevation"));
}
void normalize_structure(Json *p, bool loading) {
    Json *levels = get(p, "levels"), *beams = get(p, "beams"), *items = get(p, "objects");
    for (int i = count(beams) - 1; i >= 0; i--) {
        Json *o = at(beams, i);
        if (loading) {
            if (!find_id(levels, text(o, "levelId")))
                setstr(o, "levelId", id(site_floor(p)));
            setnum(o, "width", clamp(number(o, "width", 4.5), .5, 100000));
            setnum(o, "depth", clamp(number(o, "depth", 9.25), .5, 100000));
            setnum(o, "plies", clamp(round(number(o, "plies", 3)), 1, 8));
            if (!is(o, "material", "drywall"))
                setstr(o, "material", "wood");
            if (get(o, "top") && get(o, "top")->kind != NUMBER)
                unset(o, "top");
            if (!text(o, "label")[strspn(text(o, "label"), " \t\r\n")])
                unset(o, "label");
        }
        if (!*id(o) || !find_id(levels, text(o, "levelId")) || !get(o, "a") || !get(o, "b") ||
            length(vec(o)) < 1)
            erase(p, o);
    }
    bool any = false;
    EACH (items, i)
        if (structure_kind(at(items, i))) {
            any = true;
            break;
        }
    if (!any)
        return;
    EACH (levels, i) {
        Json *level = at(levels, i);
        Faces f = {0};
        bool have = false;
        EACH (items, j) {
            Json *o = at(items, j), *props = get(o, "props");
            if (!is(o, "levelId", id(level)) || !structure_kind(o) ||
                (!flag(props, "autoFit") && !flag(props, "fitCeiling")))
                continue;
            if (!have) {
                f = detect(p, id(level));
                have = true;
            }
            fit_structure(p, level, &f, o);
        }
        free_faces(&f);
    }
}

static Json *prepare_item(Json *p, Json *level, Json *item, V pos, double angle, Json *o) {
    setstr(o, "catalogId", id(item));
    setxy(o, pos);
    setnum(o, "rotation", angle);
    setnum(o, "width", num(item, "width"));
    setnum(o, "depth", num(item, "depth"));
    setnum(o, "height", num(item, "height"));
    setnum(o, "elevation",
           is(item, "mount", "ceiling") ? num(level, "height") - num(item, "height") : num(item, "elevation"));
    if (get(item, "defaultProps"))
        put(o, "props", copy(get(item, "defaultProps")));
    plant_initial(p, o, get(item, "plant"));
    return o;
}
Json *preview_item(Json *p, Json *level, Json *item, V pos, double angle) {
    if (!p || !level || !item)
        return NULL;
    Json *o = node(OBJECT);
    setstr(o, "levelId", id(level));
    return prepare_item(p, level, item, pos, angle, o);
}
Json *new_item(Json *p, Json *level, Json *item, V pos, double angle) {
    if (!p || !level || !item)
        return NULL;
    return prepare_item(p, level, item, pos, angle, create(p, "objects", id(level)));
}
V item_placement(Json *it, V pos, Json *w, double *angle) {
    V q = app.view != PLAN_VIEW ? pos
          : app.snap_active && dist(pos, app.mouse) < .0001
              ? app.snapped
              : snap_position(pos, false, keydown(VK_CONTROL), keydown('S'), keydown(VK_SHIFT));
    *angle = app.placement_angle;
    if (w && option(it, "snapToWalls", true) && !keydown(VK_CONTROL)) {
        V side = perp(unit(vec(w))), c = closest(pos, pt(w, "a"), pt(w, "b"));
        if (dot(sub(pos, c), side) < 0)
            side = mul(side, -1);
        double d = fabs(cos(*angle)) * num(it, "depth") + fabs(sin(*angle)) * num(it, "width");
        q = add(c, mul(side, (num(w, "thickness") + d) * .5));
        *angle += atan2(-side.x, side.y);
    }
    return q;
}
bool rotate_placement(bool backwards) {
    if (app.tool != PLACE || !app.item)
        return false;
    app.placement_angle = remainder(app.placement_angle + (backwards ? -1 : 1) * PI / 2, 2 * PI);
    if (app.variant == STRUCT_COLUMN || app.variant == STRUCT_SOFFIT)
        app.structure_angles[app.variant == STRUCT_SOFFIT] = app.placement_angle;
    redraw();
    return true;
}
static bool structure_tool(int cmd) {
    int k = cmd == STRUCT_SOFFIT;
    Json *item = app.structure_items[k];
    if (!item)
        item = get(get(app.lib.data, "items"), k ? "soffit-box" : "col-square-post");
    if (!item)
        return false;
    app.item = item;
    start_variant(PLACE, cmd, NULL);
    app.placement_angle = app.structure_angles[k];
    return true;
}
void beam_settings(Json *o, V a, V b) {
    BeamPreset t = app.beam_preset;
    if (!t.plies)
        t = (BeamPreset){.depth = 9.25, .width = 4.5, .plies = 3};
    setpt(o, "a", a);
    setpt(o, "b", b);
    setnum(o, "plies", t.plies);
    setnum(o, "width", t.width);
    setnum(o, "depth", t.depth);
    setstr(o, "material", t.drywall ? "drywall" : "wood");
    if (t.fixed)
        setnum(o, "top", t.top);
    else
        unset(o, "top");
}
void beam_stock(Json *t, const char *stock) {
    if (stock[0] == '2' && stock[1] == 'x') {
        int idx = (atoi(stock + 2) - 4) / 2;
        if (idx >= 0 && idx < COUNT(beam_depths)) {
            setnum(t, "width", num(t, "plies") * 1.5);
            setnum(t, "depth", beam_depths[idx]);
        }
    } else {
        if (beam_size(t) && num(t, "plies") == 1)
            setnum(t, "width", 3.5);
        setnum(t, "plies", 1);
    }
}
static void beam_dialog(Json *o, bool preset);
bool structure_command(int cmd) {
    if (cmd == NEW_BEAM_OPTIONS || cmd == RESET_BEAM_OPTIONS) {
        if (cmd == RESET_BEAM_OPTIONS)
            app.beam_preset = (BeamPreset){0};
        else {
            Json *o = node(OBJECT);
            beam_settings(o, app.mouse, app.mouse);
            beam_dialog(o, true);
            drop(o);
        }
        update_ui();
        redraw();
        return true;
    }
    if (cmd == STRUCT_COLUMN || cmd == STRUCT_SOFFIT)
        return structure_tool(cmd);
    return false;
}

typedef struct {
    Json *initial, *previous;
    char bottom[64], name[256], ceiling[64];
} StructureEdit;
static void set_stock_name(Json *o) {
    int size = beam_size(o);
    char shape[24];
    if (size)
        snprintf(shape, sizeof shape, "2x%d", size);
    else
        strcpy(shape, "solid");
    setstr(o, "stock", shape);
}
static void resize_beam(Json *draft, Json *previous) {
    const char *stock = text(draft, "stock");
    bool ply_change = num(previous, "plies") != num(draft, "plies");
    if (!is(previous, "stock", stock)) {
        if (!SAME(stock, "solid") && !beam_size(previous) && !ply_change)
            setnum(draft, "plies", clamp(round(num(draft, "width") / 1.5), 1, 8));
        beam_stock(draft, stock);
    } else if (ply_change && fabs(num(previous, "width") - 1.5 * num(previous, "plies")) < .06 &&
               fabs(num(previous, "width") - num(draft, "width")) < 1e-7)
        setnum(draft, "width", 1.5 * num(draft, "plies"));
    set_stock_name(draft);
    setpt(draft, "b", add(pt(draft, "a"), rotate(v(num(draft, "length"), 0), num(draft, "angle"))));
    if (flag(draft, "atCeiling")) {
        V mid = mul(add(pt(draft, "a"), pt(draft, "b")), .5);
        setnum(draft, "top", ceiling_at(app.lib, plan(), floor_data(), &app.faces, mid, NULL));
    }
}
static void beam_edited(HWND h, Json *changes, void *context) {
    StructureEdit *e = context;
    Json *t = inspector_draft(e->initial, changes);
    resize_beam(t, e->previous);
    const char *keys[] = {"stock", "plies", "width", "depth", "top"};
    for (int i = 0; i < COUNT(keys); i++)
        sync_inspector_field(h, e->initial, changes, t, keys[i]);
    enable_inspector_field(h, "top", !flag(t, "atCeiling"));
    enable_inspector_field(h, "finish", !flag(t, "reset"));
    plan_length(e->bottom, num(t, "top") - num(t, "depth"), plan());
    beam_label(t, false, e->name);
    refresh_inspector_field(h, "_bottom");
    refresh_inspector_field(h, "_automatic");
    drop(e->previous);
    e->previous = t;
}
static void beam_dialog(Json *o, bool preset) {
    Json *t = copy(o), *materials = preset ? NULL : finish_choices("Use standard finish", "");
    char key[512];
    snprintf(key, sizeof key, "%s:body", id(o));
    set_stock_name(t);
    setbool(t, "atCeiling", !get(o, "top"));
    setnum(t, "top", beam_top(app.lib, plan(), floor_data(), &app.faces, o));
    setnum(t, "length", length(vec(o)));
    setnum(t, "angle", atan2(vec(o).y, vec(o).x));
    setstr(t, "finish", text(get(plan(), "materials"), key));
    StructureEdit e = {t, copy(t)};
    const Setting fields[] = {
        {L"Beam", "stock", L"Stock", CHOICE, 0, 0, 0,
         "solid=Solid or custom size|2x4=2x4|2x6=2x6|2x8=2x8|2x10=2x10|2x12=2x12"},
        {L"Beam", "plies", L"Number of plies", INTEGER, 3, 1, 8},
        {L"Beam", "width", L"Width", POSITIVE, 4.5, .5, 1200},
        {L"Beam", "depth", L"Depth", POSITIVE, 9.25, .5, 1200},
        {L"Beam", "atCeiling", L"Top at ceiling", CHECK_BOX, 1},
        {L"Beam", "top", L"Top above floor", DISTANCE, 96, -12000, 12000},
        {L"Beam", "material", L"Construction", CHOICE, 0, 0, 0, "wood=Exposed wood|drywall=Drywall wrap"},
        {L"Beam", "_bottom", L"Bottom above floor", READ_FIELD, 0, 0, 0, e.bottom},
        {L"Beam", "_automatic", L"Automatic label", READ_FIELD, 0, 0, 0, e.name},
        {L"Finish and label", "finish", L"Surface finish", CHOICE, 0, 0, 0, NULL, materials},
        {L"Finish and label", "reset", L"Restore standard finish", CHECK_BOX},
        {L"Finish and label", "label", L"Label (blank for automatic)", LABEL},
        {L"Position", "a.x", L"Start X", DISTANCE, 0, -1e6, 1e6},
        {L"Position", "a.y", L"Start Y", DISTANCE, 0, -1e6, 1e6},
        {L"Position", "length", L"Length", POSITIVE, 120, 1, 100000},
        {L"Position", "angle", L"Angle (degrees)", DEGREES, 0, -360, 360}};
    Inspector ui = {preset ? L"New Beam Settings" : L"Beam Specification",
                    t,
                    fields,
                    preset ? 9 : COUNT(fields),
                    .on_edit = beam_edited,
                    .context = &e};
    bool ok = inspect_settings(&ui);
    if (ok && visiting_specs()) {
        if (flag(t, "atCeiling") && flag(e.previous, "atCeiling") &&
            fabs(num(t, "top") - num(e.previous, "top")) > .001)
            setbool(t, "atCeiling", false);
        resize_beam(t, e.previous);
    }
    drop(e.previous);
    if (ok) {
        if (preset) {
            app.beam_preset = (BeamPreset){num(t, "width"),
                                           num(t, "depth"),
                                           num(t, "top"),
                                           (int)num(t, "plies"),
                                           is(t, "material", "drywall"),
                                           !flag(t, "atCeiling")};
            drop(t);
            release_finish_choices(materials);
            return;
        }
        setpt(t, "b", add(pt(t, "a"), rotate(v(num(t, "length"), 0), num(t, "angle"))));
        const char *keys[] = {"a", "b", "width", "depth", "plies", "label", "material"};
        for (int i = 0; i < COUNT(keys); i++)
            if (get(t, keys[i]))
                put(o, keys[i], copy(get(t, keys[i])));
        if (flag(t, "atCeiling"))
            unset(o, "top");
        else
            setnum(o, "top", num(t, "top"));
        if (!*trim_field(o, "label"))
            unset(o, "label");
        if (flag(t, "reset") || !*text(t, "finish"))
            unset(get(plan(), "materials"), key);
        else
            setstr(ensure(plan(), "materials", OBJECT), key, text(t, "finish"));
        changed(true);
    }
    drop(t);
    release_finish_choices(materials);
}
static bool manually_sized(Json *old, Json *now) {
    return fabs(num(old, "height") - num(now, "height")) > .01 ||
           fabs(num(old, "elevation") - num(now, "elevation")) > .01;
}
static void structure_edited(HWND h, Json *changes, void *context) {
    StructureEdit *e = context;
    Json *t = inspector_draft(e->initial, changes);
    double bottom = 0;
    double ceiling = ceiling_at(app.lib, plan(), floor_data(), &app.faces, xy(t), &bottom);
    ceiling -= bottom;
    plan_length(e->ceiling, ceiling, plan());
    refresh_inspector_field(h, "_ceiling");
    if (flag(t, "fit")) {
        if (flag(e->previous, "fit") && manually_sized(e->previous, t))
            setbool(t, "fit", false);
        else
            fit_size(t, ceiling);
        const char *keys[] = {"fit", "height", "elevation"};
        for (int i = 0; i < COUNT(keys); i++)
            sync_inspector_field(h, e->initial, changes, t, keys[i]);
    }
    drop(e->previous);
    e->previous = t;
}
bool structure_spec(Json *o) {
    if (find_id(get(plan(), "beams"), id(o)) == o) {
        beam_dialog(o, false);
        return true;
    }
    int kind = structure_kind(o);
    if (!kind)
        return false;
    Json *t = copy(o);
    setbool(t, "fit", flag(get(o, "props"), "fitCeiling"));
    StructureEdit e = {t, copy(t)};
    const Setting f[] = {
        {L"Size", "width", L"Width", POSITIVE, 0, .1, 12000},
        {L"Size", "depth", L"Depth", POSITIVE, 0, .1, 12000},
        {L"Size", "height", L"Height", POSITIVE, 0, .1, 12000},
        {L"Size", "elevation", L"Above floor", DISTANCE, 0, -12000, 12000},
        {L"Size", "fit", kind == 1 ? L"Fit floor to ceiling" : L"Place under ceiling", CHECK_BOX},
        {L"Size", "rotation", L"Rotation (degrees)", DEGREES, 0, -360, 360},
        {L"Size", "x", L"X", DISTANCE, 0, -1e6, 1e6},
        {L"Size", "y", L"Y", DISTANCE, 0, -1e6, 1e6},
        {L"Size", "_ceiling", L"Ceiling here", READ_FIELD, 0, 0, 0, e.ceiling},
        {L"Label", "label", L"Label", LABEL}};
    Inspector ui = {kind == 1 ? L"Column Specification" : L"Soffit Specification",
                    t,
                    f,
                    COUNT(f),
                    .on_edit = structure_edited,
                    .context = &e};
    if (inspect_settings(&ui)) {
        bool fit = flag(t, "fit");
        if (visiting_specs() && flag(e.previous, "fit") && manually_sized(e.previous, t))
            fit = false;
        unset(t, "fit");
        Json *props = ensure(t, "props", OBJECT);
        if (!fit) {
            unset(props, "fitCeiling");
            unset(props, "autoFit");
            unset(props, "fitted");
        } else
            setbool(props, "autoFit", true);
        if (count(props))
            put(o, "props", copy(props));
        else {
            unset(t, "props");
            unset(o, "props");
        }
        merge_fields(o, t);
        changed(true);
    }
    drop(e.previous);
    drop(t);
    return true;
}
