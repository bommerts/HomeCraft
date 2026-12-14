#include "desktop.h"

V block_point(Json *b, V p) {
    V scaled = v(p.x * number(b, "sx", 1), p.y * number(b, "sy", 1));
    return add(pt(b, "at"), rotate(scaled, num(b, "angle")));
}
static void map_path(Json *b, Json *pts) {
    EACH (pts, i)
        setxy(at(pts, i), block_point(b, xy(at(pts, i))));
}
static void scaled_ellipse(Json *out, Json *s, double x, double y, double angle) {
    double rx = num(s, "rx"), ry = num(s, "ry"), rot = num(s, "rot");
    if (fabs(fabs(x) - fabs(y)) < 1e-9 || fabs(sin(rot)) < 1e-10) {
        setnum(out, "rx", rx * fabs(x));
        setnum(out, "ry", ry * fabs(y));
        setnum(out, "rot", angle + (x * y < 0 ? -rot : rot));
        return;
    }
    // A stretch in block coordinates changes both axes of a rotated ellipse.
    // Diagonalize A*A' to recover its radii and orientation. The determinant
    // gives the small radius without subtracting nearly equal eigenvalues.
    double c = cos(rot), d = sin(rot);
    double a = x * c * rx, b = -x * d * ry, g = y * d * rx, h = y * c * ry;
    double xx = a * a + b * b, yy = g * g + h * h, xy0 = a * g + b * h;
    double large = sqrt(.5 * (xx + yy + hypot(xx - yy, 2 * xy0)));
    if (!isfinite(large) || large < 1e-12)
        return;
    setnum(out, "rx", large);
    setnum(out, "ry", fabs(x * y * rx * ry) / large);
    setnum(out, "rot", angle + .5 * atan2(2 * xy0, xx - yy));
}
bool stretched_curve(Json *b, Json *s) {
    return (is(s, "kind", "arc") || (is(s, "kind", "ellipse") && flag(s, "oval"))) &&
           fabs(fabs(number(b, "sx", 1)) - fabs(number(b, "sy", 1))) > 1e-6;
}
static void stretch_curve(Json *out, Json *b, Json *s) {
    // The displayed curve and its snap targets must use the same transform.
    // An elliptical arc cannot be represented by three circular arc points.
    CadPath curve = cad_path(s, 192);
    Json *pts = put(out, "pts", node(ARRAY));
    for (int i = 0; i < curve.n; i++)
        push(pts, point(block_point(b, curve.p[i])));
    setstr(out, "kind", "polyline");
    if (curve.closed)
        setbool(out, "closed", true);
    const char *keys[] = {"rx", "ry", "rot", "oval"};
    for (int i = 0; i < COUNT(keys); i++)
        unset(out, keys[i]);
    free(curve.p);
}
Json *cad_place_shape(Json *b, Json *s) {
    Json *out = copy(s);
    setstr(out, "levelId", text(b, "levelId"));
    map_path(b, get(out, "pts"));
    double x = number(b, "sx", 1), y = number(b, "sy", 1), ang = num(b, "angle");
    if (is(s, "kind", "circle")) {
        if (fabs(fabs(x) - fabs(y)) > 1e-6) {
            setstr(out, "kind", "ellipse");
            setnum(out, "rx", num(s, "r") * fabs(x));
            setnum(out, "ry", num(s, "r") * fabs(y));
            setnum(out, "rot", ang);
            unset(out, "r");
        } else
            setnum(out, "r", num(s, "r") * fabs(x));
    } else if (stretched_curve(b, s))
        stretch_curve(out, b, s);
    else if (is(s, "kind", "ellipse"))
        scaled_ellipse(out, s, x, y, ang);
    return out;
}
Json *cad_place_text(Json *b, Json *s) {
    Json *out = copy(s);
    setstr(out, "levelId", text(b, "levelId"));
    setpt(out, "at", block_point(b, pt(s, "at")));
    double k = sqrt(fabs(number(b, "sx", 1) * number(b, "sy", 1)));
    setnum(out, "size", number(s, "size", 8) * k);
    if (get(s, "width"))
        setnum(out, "width", num(s, "width") * k);
    setnum(out, "angle", num(s, "angle") + num(b, "angle"));
    Json *leaders = get(out, "leaders");
    EACH (leaders, i)
        map_path(b, get(at(leaders, i), "pts"));
    return out;
}
Json *placed_member(Json *def, Json *b, int index) {
    Json *shapes = get(def, "shapes"), *s = at(shapes, index);
    if (s)
        return cad_place_shape(b, s);
    Json *t = at(get(def, "texts"), index - count(shapes));
    return t ? cad_place_text(b, t) : NULL;
}
Json *cad_block_members(Json *p, Json *b) {
    Json *def = find_id(get(p, "cadBlockDefs"), text(b, "def")), *members = node(ARRAY);
    Json *shapes = get(def, "shapes"), *texts = get(def, "texts");
    EACH (shapes, i)
        push(members, cad_place_shape(b, at(shapes, i)));
    EACH (texts, i)
        push(members, cad_place_text(b, at(texts, i)));
    return members;
}
static void member_bounds(Bounds *box, Json *p, Json *o) {
    if (is(o, "kind", "text")) {
        NoteBox b = note_box(p, o);
        for (int j = 0; j < 4; j++)
            include(box, note_location(&b, b.left + (j % 2 ? b.width : 0), j < 2 ? 0 : b.height));
        free_note_box(&b);
        return;
    }
    include_cad(box, o);
}
Bounds cad_block_bounds(Json *p, Json *b) {
    Bounds bounds0 = {0};
    Json *def = find_id(get(p, "cadBlockDefs"), text(b, "def")), *item;
    for (int i = 0; (item = placed_member(def, b, i)) != NULL; i++) {
        member_bounds(&bounds0, p, item);
        drop(item);
    }
    return bounds0;
}
Json *cad_insert(Json *p, Json *def, const char *level, V q) {
    if (!def || !*id(def) || !level)
        return NULL;
    Json *b = create(p, "cadBlocks", level);
    setstr(b, "def", id(def));
    setpt(b, "at", q);
    return b;
}
static void block_name(Json *p, Json *def) {
    Json *defs = get(p, "cadBlockDefs");
    char buf[80];
    int number0 = 1;
    for (;;) {
        snprintf(buf, sizeof buf, "Block %d", number0++);
        bool used = false;
        EACH (defs, i)
            if (is(at(defs, i), "name", buf)) {
                used = true;
                break;
            }
        if (!used)
            break;
    }
    setstr(def, "name", buf);
}
Json *cad_make_block(void) {
    int n = selection_count();
    if (n < 2)
        return NULL;
    Bounds box = {0};
    Json *p = plan();
    for (int i = 0; i < n; i++) {
        Json *o = selected_at(i);
        if (!here(o) ||
            (!cad_selected(o) && (!is(o, "kind", "text") || !SAME(entity_group(p, o), "annotations"))))
            return NULL;
        member_bounds(&box, p, o);
    }
    if (!box.valid)
        return NULL;
    V center = mul(add(box.lo, box.hi), .5);
    Json *def = create(p, "cadBlockDefs", NULL), *shapes = put(def, "shapes", node(ARRAY)),
         *texts = put(def, "texts", node(ARRAY));
    block_name(p, def);
    Json *frame = node(OBJECT);
    setpt(frame, "at", mul(center, -1));
    for (int i = n - 1; i >= 0; i--) {
        Json *o = selected_at(i);
        Json *child = is(o, "kind", "text") ? push(texts, cad_place_text(frame, o))
                                            : push(shapes, cad_place_shape(frame, o));
        const char *layer = object_layer(p, o, NULL);
        if (layer)
            setstr(child, "layer", layer);
    }
    drop(frame);
    for (int i = n - 1; i >= 0; i--)
        erase(p, selected_at(i));
    Json *b = cad_insert(p, def, level_id(), center);
    select_one(b);
    return b;
}
static bool explode_parts(Json *b) {
    if (!b || !get(b, "def") || !SAME(entity_group(plan(), b), "cadBlocks"))
        return false;
    Json *members = cad_block_members(plan(), b);
    if (!count(members) || count(members) > 4096) {
        drop(members);
        return false;
    }
    EACH (members, i) {
        Json *src = at(members, i),
             *o = create(plan(), is(src, "kind", "text") ? "annotations" : "cadShapes", text(b, "levelId"));
        EACH (src, k) {
            Json *val = at(src, k);
            if (!SAME(val->key, "id") && !SAME(val->key, "levelId"))
                put(o, val->key, copy(val));
        }
        toggle_selection(o);
    }
    drop(members);
    erase(plan(), b);
    return true;
}
bool cad_explode(Json *b) {
    if (!b || !get(b, "def") || !SAME(entity_group(plan(), b), "cadBlocks"))
        return false;
    select_one(NULL);
    return explode_parts(b);
}
static bool explode_selection(void) {
    int n = selection_count(), total = 0;
    if (!n)
        return false;
    Json *blocks[4096];
    for (int i = 0; i < n; i++) {
        Json *b = selected_at(i), *def = find_id(get(plan(), "cadBlockDefs"), text(b, "def"));
        int parts = count(get(def, "shapes")) + count(get(def, "texts"));
        if (!def || !parts || item_locked(b) || !SAME(entity_group(plan(), b), "cadBlocks") ||
            parts > 4096 - total)
            return false;
        if (fabs(fabs(number(b, "sx", 1)) - fabs(number(b, "sy", 1))) > 1e-6) {
            notice(L"Restore the original size of a stretched CAD block before exploding it.");
            return true;
        }
        blocks[i] = b;
        total += parts;
    }
    select_one(NULL);
    for (int i = 0; i < n; i++)
        if (!explode_parts(blocks[i])) {
            changed(false);
            return true;
        }
    changed(true);
    return true;
}
static Bounds definition_bounds(Json *def) {
    Bounds local = {0};
    for (int i = 0; i < 2; i++) {
        Json *list = get(def, i ? "texts" : "shapes");
        EACH (list, k)
            member_bounds(&local, plan(), at(list, k));
    }
    return local;
}
bool cad_block_outline(Json *b, V q[4]) {
    Json *def = find_id(get(plan(), "cadBlockDefs"), text(b, "def"));
    Bounds local = definition_bounds(def);
    if (!local.valid)
        return false;
    q[0] = block_point(b, local.lo);
    q[1] = block_point(b, v(local.hi.x, local.lo.y));
    q[2] = block_point(b, local.hi);
    q[3] = block_point(b, v(local.lo.x, local.hi.y));
    return true;
}
typedef struct {
    Inspector *ui;
    double span[2], scale[2];
} BlockEdit;
static bool save_block_name(Json *def, const char *name) {
    name += strspn(name, " \t\r\n");
    size_t n = strlen(name);
    while (n && strchr(" \t\r\n", name[n - 1]))
        n--;
    if (!n || n >= 4096)
        return false;
    char buf[4096];
    memcpy(buf, name, n);
    buf[n] = 0;
    setstr(def, "name", buf);
    return true;
}
static void resize_block(HWND h, Json *edits, void *context) {
    BlockEdit *e = context;
    bool restore = flag(edits, "_original");
    const char *name = text(edits, "definitionName");
    e->ui->validation_error =
        get(edits, "definitionName") && !name[strspn(name, " \t\r\n")] ? L"Enter a block name." : NULL;
    for (int i = 0; i < 2; i++) {
        const char *key = i ? "sy" : "sx", *size = i ? "_height" : "_width";
        double before = e->scale[i], span = e->span[i], displayed = span * fabs(before);
        double next = number(edits, key, before), length0 = number(edits, size, displayed);
        bool resized = span > .0001 && fabs(length0 - displayed) > 1e-7;
        if (restore)
            next = copysign(1, next);
        else if (resized)
            next = copysign(length0 / span, next);
        else if (fabs(next - before) < 1e-10)
            continue;
        if (fabs(next) < .001 || fabs(next) > 1000) {
            e->ui->validation_error = L"Use a scale from 0.001 to 1,000. A negative scale mirrors the block.";
            continue;
        }
        e->scale[i] = next;
        setnum(edits, key, next);
        if (resized || restore)
            refresh_inspector_field(h, key);
        if (span > .0001) {
            setnum(edits, size, span * fabs(next));
            if (!resized || restore)
                refresh_inspector_field(h, size);
        }
    }
}
bool cad_block_spec(Json *o) {
    if (!get(o, "def") || !SAME(entity_group(plan(), o), "cadBlocks"))
        return false;
    Json *def = find_id(get(plan(), "cadBlockDefs"), text(o, "def")), *draft = copy(o);
    const char *layer = object_layer(plan(), o, default_layer(o));
    Json *layers = cad_layer_choices(layer);
    Bounds local = definition_bounds(def);
    double w = local.hi.x - local.lo.x, h = local.hi.y - local.lo.y;
    double sx = number(o, "sx", 1), sy = number(o, "sy", 1);
    char info[100];
    snprintf(info, sizeof info, "%d shapes, %d text notes", count(get(def, "shapes")),
             count(get(def, "texts")));
    setstr(draft, "definitionName", text(def, "name"));
    Setting f[14] = {{L"Block", "definitionName", L"Name for all instances", LABEL},
                     {L"Block", "_parts", L"Parts", READ_FIELD, 0, 0, 0, info},
                     {L"Block", "at.x", L"Insertion X", DISTANCE},
                     {L"Block", "at.y", L"Insertion Y", DISTANCE},
                     {L"Block", "_rotation", L"Angle (degrees)", DEGREES, -num(o, "angle")}};
    int n = 5;
    if (!visiting_specs())
        f[n++] = (Setting){L"Block", "_displayLayer", L"Layer", CHOICE, 0, 0, 0, layer, layers};
    if (w > .0001)
        f[n++] = (Setting){L"Size", "_width", L"Width", POSITIVE, w * fabs(sx), .1, 1000 * w};
    if (h > .0001)
        f[n++] = (Setting){L"Size", "_height", L"Height", POSITIVE, h * fabs(sy), .1, 1000 * h};
    f[n++] = (Setting){L"Size", "sx", L"X scale", REAL_VALUE, 1, -1000, 1000};
    f[n++] = (Setting){L"Size", "sy", L"Y scale", REAL_VALUE, 1, -1000, 1000};
    f[n++] =
        (Setting){L"Size", "_original", L"Restore original size", visiting_specs() ? CHECK_BOX : ACTION_FIELD};
    BlockEdit edit = {.span = {w, h}, .scale = {sx, sy}};
    Inspector ui = {L"CAD Block Specification", draft, f, n, .on_edit = resize_block, .context = &edit};
    edit.ui = &ui;
    if (inspect_settings(&ui)) {
        double x = number(draft, "sx", 1), y = number(draft, "sy", 1);
        if (get(draft, "_width") && w > .0001)
            x = copysign(num(draft, "_width") / w, x);
        if (get(draft, "_height") && h > .0001)
            y = copysign(num(draft, "_height") / h, y);
        if (flag(draft, "_original")) {
            x = copysign(1, x);
            y = copysign(1, y);
        }
        if (fabs(x) < .001 || fabs(y) < .001 || !save_block_name(def, text(draft, "definitionName")))
            notice(L"Provide a block name and nonzero scale factors.");
        else {
            put(o, "at", copy(get(draft, "at")));
            if (get(draft, "_displayLayer")) {
                clear_layer(plan(), o);
                setstr(o, "layer", text(draft, "_displayLayer"));
            }
            if (get(draft, "_rotation"))
                setnum(o, "angle", -num(draft, "_rotation"));
            if (x == 1)
                unset(o, "sx");
            else
                setnum(o, "sx", x);
            if (y == 1)
                unset(o, "sy");
            else
                setnum(o, "sy", y);
            changed(true);
        }
    }
    drop(layers);
    drop(draft);
    return true;
}
bool cad_block_click(V p) {
    if (app.variant != CAD_INSERT_BLOCK)
        return false;
    Json *def = find_id(get(plan(), "cadBlockDefs"), text(app.tool_options, "def"));
    if (!def) {
        set_tool(SELECT_TOOL);
        return true;
    }
    V q = snap_position(p, false, keydown(VK_CONTROL), keydown('S'), keydown(VK_SHIFT));
    Json *block = cad_insert(plan(), def, level_id(), q);
    set_tool(SELECT_TOOL);
    select_one(block);
    changed(block != NULL);
    return true;
}
static int uses(Json *def) {
    Json *blocks = get(plan(), "cadBlocks");
    int n = 0;
    EACH (blocks, i)
        if (is(at(blocks, i), "def", id(def)))
            n++;
    return n;
}
static void block_manager(bool insert) {
    Json *defs = get(plan(), "cadBlockDefs");
    if (!count(defs)) {
        notice(L"Select at least two CAD objects or text notes and choose Make CAD Block first.");
        return;
    }
    Json *rows = node(ARRAY);
    EACH (defs, i) {
        Json *d = at(defs, i);
        char detail[192];
        snprintf(detail, sizeof detail, "%d shapes, %d text notes, %d instances", count(get(d, "shapes")),
                 count(get(d, "texts")), uses(d));
        list_row(rows, text(d, "name"), detail);
    }
    int pick0 = choose_item(NULL, insert ? L"Insert CAD Block" : L"CAD Block Management", rows, 0,
                            insert ? L"Insert" : L"Manage");
    drop(rows);
    if (pick0 < 0)
        return;
    Json *d = at(defs, pick0);
    if (!insert) {
        rows = node(ARRAY);
        list_row(rows, "Insert", "Place another instance of this block.");
        list_row(rows, "Rename", "Change the name for all instances in this plan.");
        list_row(rows, "Select all on this floor", "Select all instances on the current floor.");
        if (!uses(d))
            list_row(rows, "Delete unused definition", "Remove this unused block from the plan.");
        int action = choose_item(NULL, L"Manage CAD Block", rows, 0, L"Apply");
        drop(rows);
        if (action == 1) {
            Json *draft = copy(d);
            Form form = {.title = L"Rename CAD Block"};
            field(&form, draft, "name", L"Name", LABEL);
            if (ask(&form)) {
                if (save_block_name(d, text(draft, "name")))
                    changed(true);
                else
                    notice(L"Enter a block name.");
            }
            drop(draft);
        } else if (action == 2) {
            select_one(NULL);
            Json *a = get(plan(), "cadBlocks");
            EACH (a, i)
                if (here(at(a, i)) && is(at(a, i), "def", id(d)) && !item_locked(at(a, i)))
                    toggle_selection(at(a, i));
            update_ui();
            redraw();
        } else if (action == 3 && !uses(d)) {
            remove_at(defs, pick0);
            changed(true);
        }
        if (action != 0)
            return;
    }
    Json *opts = node(OBJECT);
    setstr(opts, "def", id(d));
    start_variant(LINE_TOOL, CAD_INSERT_BLOCK, opts);
}
bool cad_block_command(int cmd) {
    if (cmd == CAD_MAKE_BLOCK) {
        if (cad_make_block())
            changed(true);
        else
            notice(L"Select at least two CAD shapes or text notes on this floor.");
    } else if (cmd == CAD_EXPLODE) {
        if (!explode_selection())
            notice(L"Select CAD blocks with up to 4,096 members in total.");
    } else if (cmd == CAD_BLOCKS || cmd == CAD_INSERT_BLOCK)
        block_manager(cmd == CAD_INSERT_BLOCK);
    else
        return false;
    return true;
}
