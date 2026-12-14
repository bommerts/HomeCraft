#include "exchange.h"

/* Geometry shared by group rotation, array copies, alignment and edit tools. */
static const char *const points[] = {"a",   "b",      "at",     "tip",     "baseA",    "baseB", "start",
                                     "end", "center", "origin", "labelAt", "refPoint", "p",     "c"};
static const char *const paths[] = {"pts",      "mid",  "outline", "points",   "polygon",
                                    "vertices", "path", "breaks",  "perimeter"};
Bounds item_bounds(Json *o) {
    Bounds b = {0};
    if (!o)
        return b;
    if (o == get(plan(), "terrain"))
        return site_perimeter_bounds(plan());
    if (o == get(plan(), "foundation")) {
        Json *layout = foundation_layout(plan()), *loops = get(layout, "loops");
        EACH (loops, i) {
            Json *ring = at(loops, i);
            EACH (ring, j)
                include(&b, xy(at(ring, j)));
        }
        drop(layout);
        return b;
    }
    Json *sun = solar_source(o);
    if (sun == o) {
        double r = fmax(12, num(o, "length") * 1.4);
        include(&b, sub(pt(o, "at"), v(r, r)));
        include(&b, add(pt(o, "at"), v(r, r)));
        return b;
    }
    if (sun) {
        EACH (o, i) {
            Json *loop = at(o, i);
            EACH (loop, j)
                include(&b, xy(at(loop, j)));
        }
        return b;
    }
    if (get(o, "pts") && (is(o, "kind", "circle") || is(o, "kind", "ellipse") || is(o, "kind", "spline") ||
                          is(o, "kind", "arc"))) {
        include_cad(&b, o);
        return b;
    }
    if (get(o, "shape") && get(o, "x") && find_id(get(plan(), "piers"), id(o)) == o) {
        V q[32];
        int n = pier_outline(o, q);
        for (int k = 0; k < n; k++)
            include(&b, q[k]);
        return b;
    }
    if (get(o, "c") && num(o, "r") > 0) {
        V r = v(num(o, "r"), num(o, "r"));
        include(&b, sub(pt(o, "c"), r));
        include(&b, add(pt(o, "c"), r));
        return b;
    }
    if (get(o, "type") && get(o, "width") && find_id(get(plan(), "stairs"), id(o)))
        return stair_layout(plan(), o, NULL, NULL).box;
    if (get(o, "center") && get(o, "planeId")) {
        Json *r = roof_at(plan(), text(o, "levelId"), pt(o, "center"), text(o, "planeId"));
        if (r) {
            V q[24];
            int n = sky_outline(o, r, q);
            for (int i = 0; i < n; i++)
                include(&b, q[i]);
            return b;
        }
    }
    if (o == living_label()) {
        V at0;
        double area;
        if (living_area(&at0, &area)) {
            include(&b, sub(at0, v(31, 11)));
            include(&b, add(at0, v(31, 11)));
        }
        return b;
    }
    if (get(o, "scheduleId") && get(o, "at"))
        return schedule_bounds(plan(), o);
    if (get(o, "position") && get(o, "target")) {
        Json *s = get(o, "section");
        include(&b, s ? pt(s, "a") : camera_xz(o, "position"));
        include(&b, s ? pt(s, "b") : camera_xz(o, "target"));
        return b;
    }
    if (get(o, "offset") && get(o, "a") && !get(o, "wallId") && SAME(entity_group(plan(), o), "dimensions"))
        return dim_bounds(plan(), o);
    if (get(o, "def") && get(o, "at"))
        return cad_block_bounds(plan(), o);
    if (get(o, "src") && cad_source_data(plan(), o))
        return imported_bounds(plan(), o);
    if (is(o, "kind", "text") && get(o, "at")) {
        NoteBox box = note_box(plan(), o);
        for (int j = 0; j < 4; j++)
            include(&b, note_location(&box, box.left + (j % 2 ? box.width : 0), j < 2 ? 0 : box.height));
        free_note_box(&box);
        return b;
    }
    V a0, b0;
    if (frame_endpoints(o, &a0, &b0)) {
        include(&b, a0);
        include(&b, b0);
        return b;
    }
    Json *w = host(plan(), o);
    if (w && get(o, "s0") && get(o, "s1")) {
        V q[4], off = mul(perp(unit(vec(w))), (is(o, "side", "right") ? -1 : 1) * num(w, "thickness") * .5);
        outline(get(plan(), "walls"), w, q);
        Range1 *spans = NULL;
        int n = region_spans(plan(), w, o, q, &spans);
        for (int i = 0; i < n; i++) {
            include(&b, add(along(w, spans[i].lo), off));
            include(&b, add(along(w, spans[i].hi), off));
        }
        free(spans);
        return b;
    }
    if (w && !get(o, "n") && !get(o, "at")) {
        V c = along(w, num(o, "offset")), r = mul(unit(vec(w)), num(o, "width") * .5);
        include(&b, sub(c, r));
        include(&b, add(c, r));
    }
    if (get(o, "up") && get(o, "depth") && get(o, "a")) {
        V q[4];
        ceiling_corners(o, q);
        for (int k = 0; k < 4; k++)
            include(&b, q[k]);
    }
    if (get(o, "at") && find_id(get(plan(), "roomTags"), id(o)) == o) {
        Json *spec = get(o, "labelSpec");
        V pos = pt(o, "at");
        for (int i = 0; i < app.faces.n; i++)
            if (app.faces.room[i].tag == o) {
                pos = app.faces.room[i].label;
                break;
            }
        include(&b, flag(spec, "absolute") ? xy(spec) : add(pos, xy(spec)));
        return b;
    }
    if (get(o, "x") && get(o, "y")) {
        V corners[4];
        footprint(xy(o), num(o, "rotation"), num(o, "width"), num(o, "depth"), corners);
        for (int k = 0; k < 4; k++)
            include(&b, corners[k]);
    }
    for (int j = 0; j < COUNT(points); j++) {
        Json *value = get(o, points[j]);
        if (get(value, "x"))
            include(&b, xy(value));
    }
    for (int j = 0; j < COUNT(paths); j++) {
        Json *a = get(o, paths[j]);
        EACH (a, i)
            if (get(at(a, i), "x"))
                include(&b, xy(at(a, i)));
    }
    if (get(o, "from") && get(o, "to")) {
        Json *objects = get(plan(), "objects");
        include(&b, xy(find_id(objects, text(o, "from"))));
        include(&b, xy(find_id(objects, text(o, "to"))));
    }
    return b;
}
Bounds selection_bounds(void) {
    Bounds b = {0};
    for (int i = 0; i < selection_count(); i++) {
        Bounds a = item_bounds(selected_at(i));
        if (a.valid) {
            include(&b, a.lo);
            include(&b, a.hi);
        }
    }
    return b;
}
static V middle(Bounds b) {
    return mul(add(b.lo, b.hi), .5);
}
static V direction(V p, Transform t) {
    if (t.reflect)
        p.y = -p.y;
    return rotate(p, t.reflect ? 2 * t.angle : t.angle);
}
V mapped(V p, Transform t) {
    return add(add(t.center, t.delta), direction(sub(p, t.center), t));
}
static void transform_point(Json *q, Transform t) {
    if (get(q, "x") && get(q, "y"))
        setxy(q, mapped(xy(q), t));
}
void transform_item(Json *o, Transform t) {
    if (o && o == get(plan(), "terrain")) {
        Json *per = site_perimeter(o);
        if (per && per != get(o, "perimeter"))
            per = put(o, "perimeter", copy(per));
        EACH (per, i)
            transform_point(at(per, i), t);
        return;
    }
    if (get(o, "pts") && run_info(o)) {
        unset(o, "startAt");
        unset(o, "endAt");
    }
    if (get(o, "position") && get(o, "target")) {
        Json *s = get(o, "section");
        for (int i = 0; i < 2; i++) {
            const char *key = i ? "target" : "position";
            camera_point(o, key, mapped(camera_xz(o, key), t), num(get(o, key), "y"));
            transform_point(get(s, i ? "b" : "a"), t);
        }
        if (t.reflect && s) {
            setnum(s, "look", -num(s, "look"));
            Json *notes = get(o, "notes");
            EACH (notes, j)
                for (int k = 0; k < 2; k++) {
                    Json *q = get(at(notes, j), k ? "b" : "a");
                    if (q)
                        setnum(q, "x", -num(q, "x"));
                }
        }
        unset(o, "auto");
        return;
    }
    if (get(o, "points") && get(o, "speed")) {
        transform_point(get(o, "focus"), t);
        if (t.reflect) {
            Json *pts0 = get(o, "points");
            EACH (pts0, j) {
                Json *key = get(at(pts0, j), "key");
                if (get(key, "angle"))
                    setnum(key, "angle", -num(key, "angle"));
            }
        }
    }
    V start, end;
    if (frame_endpoints(o, &start, &end)) {
        frame_set_ends(o, mapped(start, t), mapped(end, t));
        Json *g = get(o, "g"), *x = at(g, 8), *y = at(g, 10);
        if (x && y && x->kind == NUMBER && y->kind == NUMBER) {
            V axis = direction(v(x->number, y->number), t);
            update_number(x, axis.x);
            update_number(y, axis.y);
        }
        return;
    }
    if (flag(get(o, "labelSpec"), "absolute"))
        transform_point(get(o, "labelSpec"), t);
    transform_point(o, t);
    Json *curve = get(o, "curve");
    if (curve) {
        V c = mapped(v(num(curve, "cx"), num(curve, "cy")), t);
        setnum(curve, "cx", c.x);
        setnum(curve, "cy", c.y);
    }
    for (int j = 0; j < COUNT(points); j++)
        transform_point(get(o, points[j]), t);
    Json *leaders = get(o, "leaders");
    EACH (leaders, i) {
        Json *pts = get(at(leaders, i), "pts");
        EACH (pts, k)
            transform_point(at(pts, k), t);
    }
    for (int j = 0; j < COUNT(paths); j++) {
        Json *a = get(o, paths[j]);
        EACH (a, k)
            transform_point(at(a, k), t);
    }
    const char *cut[] = {"holes", "cutouts"};
    for (int j = 0; j < COUNT(cut); j++) {
        Json *holes = get(o, cut[j]);
        EACH (holes, k) {
            Json *ring = at(holes, k);
            if (ring->kind == OBJECT)
                ring = get(ring, "pts");
            EACH (ring, m)
                transform_point(at(ring, m), t);
        }
    }
    if (get(get(o, "n"), "x"))
        setpt(o, "n", direction(pt(o, "n"), t));
    if (get(get(o, "up"), "x"))
        setpt(o, "up", direction(pt(o, "up"), t));
    if (!t.reflect && !t.angle)
        return;
    if (get(o, "offset") && get(o, "a") && !get(o, "wallId") &&
        (is(o, "kind", "linear") || is(o, "kind", "horizontal") || is(o, "kind", "vertical") ||
         is(o, "kind", "angular") || is(o, "kind", "aligned"))) {
        if (!is(o, "kind", "angular") && !is(o, "kind", "aligned")) {
            V axis = direction(dim_axis(o), t);
            setstr(o, "kind", "linear");
            setnum(o, "dir", atan2(axis.y, axis.x));
        }
        Json *exts = get(o, "exts");
        EACH (exts, i) {
            Json *seg = get(at(exts, i), "seg");
            if (get(seg, "dx") || get(seg, "dy")) {
                V diff = direction(v(num(seg, "dx"), num(seg, "dy")), t);
                setnum(seg, "dx", diff.x);
                setnum(seg, "dy", diff.y);
            }
            if (get(seg, "angle"))
                setnum(seg, "angle", t.reflect ? 2 * t.angle - num(seg, "angle") : num(seg, "angle") + t.angle);
        }
        dim_detach_auto(o);
    }
    bool block = get(o, "def") && get(o, "at"), note = get(o, "at") && is(o, "kind", "text");
    const char *key = is(o, "kind", "ellipse") ? "rot" : block || note ? "angle" : "rotation";
    bool object = get(o, "catalogId") != NULL;
    if (get(o, key) || object || is(o, "kind", "ellipse") || block || note) {
        double angle = num(o, key);
        setnum(o, key, t.reflect ? 2 * t.angle - angle + (object ? PI : 0) : angle + t.angle);
    }
    if (t.reflect) {
        if (block)
            setnum(o, "sy", -number(o, "sy", 1));
        if (get(o, "src") && cad_source_data(plan(), o))
            setbool(o, "mirrorY", !flag(o, "mirrorY"));
        if (object)
            setbool(o, "mirrored", !flag(o, "mirrored"));
        if (get(o, "thickness") && get(o, "a") && !get(o, "n"))
            setbool(o, "reverseLayers", !flag(o, "reverseLayers"));
        if (get(o, "bulge"))
            setnum(o, "bulge", -num(o, "bulge"));
        if (get(o, "offset") && !get(o, "wallId") && !is(o, "kind", "angular"))
            setnum(o, "offset", -num(o, "offset"));
    }
}
void translate_body(Json *o, V delta) {
    transform_item(o, (Transform){.delta = delta});
}
void transform_roof_children(Json *plane, Transform t) {
    Json *p = plan();
    if (find_id(get(p, "roofPlanes"), id(plane)) != plane)
        return;
    const char *sets[] = {"skylights", "dormers"};
    for (int k = 0; k < COUNT(sets); k++) {
        Json *list = get(p, sets[k]);
        EACH (list, i) {
            Json *child = at(list, i);
            if (is(child, "planeId", id(plane)) && !selected(child))
                transform_item(child, t);
        }
    }
}
bool transform_selection(V delta, double angle, V center, bool reflect) {
    if (!app.sel || !isfinite(delta.x + delta.y + angle + center.x + center.y) || !resolve_frame_edit())
        return false;
    Json *p = plan(), *walls = get(p, "walls"), *ops = get(p, "openings");
    Transform t = {delta, center, angle, reflect};
    bool with_walls = false;
    V living = {0};
    double area;
    bool move_label = selected(living_label()) && living_area(&living, &area);
    for (int i = 0; i < selection_count(); i++)
        if (find_id(walls, id(selected_at(i))) == selected_at(i)) {
            with_walls = true;
            break;
        }
    if (with_walls && !shift_walls(t, NULL, NULL))
        return false;
    if (with_walls)
        follow_room_walls(t);
    for (int i = 0; i < selection_count(); i++) {
        Json *o = selected_at(i), *w = get(o, "n") || get(o, "at") ? NULL : host(p, o);
        if (automatic_room(o)) {
            if (selection_count() > 1 || (!delta.x && !delta.y && !angle))
                continue;
            o = stored_room(room_index(o));
            if (!o)
                return false;
        }
        if (o == get(p, "foundation"))
            continue;
        if (o == living_label()) {
            if (!with_walls && move_label)
                translate(o, sub(mapped(living, t), living), 0, v(0, 0));
            continue;
        }
        if (get(o, "wallId") && get(o, "at") && !selected(host(p, o)))
            unset(o, "wallId");
        if (get(o, "baseA") && get(o, "outline")) {
            if (!with_walls)
                mark_plane(p, o);
            transform_roof_children(o, t);
        }
        if (w) {
            if (!selected(w)) {
                V q = along(w, num(o, "offset"));
                if (!translate(o, sub(mapped(q, t), q), 0, v(0, 0)))
                    return false;
            }
        } else if (get(o, "at") && selection_count() == 1 && find_id(get(p, "roomTags"), id(o)) == o) {
            move_room_label(o, o, delta);
            Json *spec = get(o, "labelSpec");
            if (angle)
                setnum(spec, "angle", num(spec, "angle") + angle * 180 / PI);
        } else {
            if (with_walls && get(o, "a") && get(o, "thickness") && find_id(walls, id(o)) == o)
                continue;
            transform_item(o, t);
        }
    }
    EACH (ops, i) {
        Json *o = at(ops, i), *w = host(p, o);
        if (!w || !here(w))
            continue;
        if (num(o, "offset") < num(o, "width") * .5 - .01 ||
            num(o, "offset") + num(o, "width") * .5 > length(vec(w)) + .01)
            return false;
        if (reflect && selected(w))
            flip_opening(o, "swingRight", false);
    }
    return true;
}
bool apply_transform(V delta, double angle, int copies) {
    Bounds b = selection_bounds();
    if (!b.valid || copies < 0 || copies > 200)
        return false;
    V center = middle(b);
    if (!copies)
        return transform_selection(delta, angle, center, false);
    Json *clip = app.clipboard;
    app.clipboard = selection_clip(false);
    if (!app.clipboard) {
        app.clipboard = clip;
        return false;
    }
    // Repeated copies in this plan can share every definition, including large drawings.
    const char *resources[] = {"textures",   "customMaterials", "cadBlockDefs", "cadData",
                               "userLayers", "wallTypes",       "settings"};
    for (int i = 0; i < COUNT(resources); i++)
        unset(app.clipboard, resources[i]);
    int total = 0, n = 0;
    for (int i = 0; object_group_name(i); i++)
        n += count(get(app.clipboard, object_group_name(i)));
    bool ok = n > 0 && n * copies <= COUNT(app.others) + 1;
    char *payload = encode(app.clipboard);
    if (!payload || strlen(payload) * (size_t)copies > LIMIT)
        ok = false;
    free(payload);
    Json **created = resize(NULL, (COUNT(app.others) + 1) * sizeof(Json *));
    for (int i = 1; ok && i <= copies; i++) {
        V shift = mul(delta, i);
        ok = paste_copy(shift);
        if (ok && angle) {
            Transform t = {v(0, 0), add(center, shift), angle * i, false};
            for (int k = 0; k < selection_count(); k++) {
                Json *o = selected_at(k);
                if (!get(o, "wallId") || get(o, "n") || get(o, "at"))
                    transform_item(o, t);
            }
        }
        for (int k = 0; ok && k < selection_count(); k++) {
            if (total >= COUNT(app.others) + 1)
                ok = false;
            else
                created[total++] = selected_at(k);
        }
    }
    drop(app.clipboard);
    app.clipboard = clip;
    if (ok && total > 0) {
        select_one(created[0]);
        for (int i = 1; i < total; i++)
            app.others[app.others_count++] = created[i];
        merge_pasted_walls();
    }
    free(created);
    return ok;
}
typedef struct {
    Json *o;
    double coordinate;
} Position;
static int sort_position(const void *x, const void *y) {
    const Position *a = x, *b = y;
    return (a->coordinate > b->coordinate) - (a->coordinate < b->coordinate);
}
bool align_items(int how) {
    int n = selection_count();
    if (n < 2 || how < 0 || how > 7)
        return false;
    Bounds b = selection_bounds();
    Position *positions = resize(NULL, (size_t)n * sizeof(Position));
    for (int i = 0; i < n; i++) {
        Json *o = selected_at(i);
        Bounds r = item_bounds(o);
        if (!r.valid) {
            free(positions);
            return false;
        }
        V c = middle(r);
        double values[] = {r.lo.x, r.hi.x, r.lo.y, r.hi.y, c.x, c.y, c.x, c.y};
        positions[i] = (Position){o, values[how]};
    }
    if (how >= 6)
        qsort(positions, (size_t)n, sizeof(Position), sort_position);
    V c = middle(b);
    double target[] = {b.lo.x, b.hi.x, b.lo.y, b.hi.y, c.x, c.y};
    bool ok = true;
    for (int i = 0; i < n && ok; i++) {
        double goal = how < 6 ? target[how]
                              : positions[0].coordinate +
                                    (positions[n - 1].coordinate - positions[0].coordinate) * i / (n - 1);
        double d = goal - positions[i].coordinate;
        bool x = how < 2 || how == 4 || how == 6;
        if (fabs(d) > 1e-7)
            ok = translate(positions[i].o, x ? v(d, 0) : v(0, d), 0, v(0, 0));
    }
    free(positions);
    return ok;
}

const wchar_t *edit_hint(void) {
    switch (app.edit_mode) {
    case LAYER_PICK:
        return L"Pick the source layer from an object";
    case LAYER_PAINT: {
        static wchar_t hint[384];
        wchar_t name[256];
        wide(name, COUNT(name), *app.picked_layer ? layer_display_name(app.picked_layer) : "Default layer");
        swprintf(hint, COUNT(hint), L"Click objects to move them to %ls. Esc finishes", name);
        return hint;
    }
    case ADD_BREAK:
        return L"Click the point to insert a break";
    case POSITION_PASTE:
        return L"Click the new center for the copy. Esc finishes";
    case POINT_MOVE:
        return app.edit_step ? L"Click the destination" : L"Click a reference point to move from";
    case CENTER_ITEM:
        return L"Click a wall to center the selection along it";
    case PARALLEL_ITEM:
        return L"Click a wall or line to make the selection parallel";
    case REFLECT_ITEM:
        return L"Click a wall or line to reflect across";
    case ZOOM_REGION:
        return L"Drag a box or click a point to zoom in. Esc returns to the previous tool";
    case PAN_TOOL:
        return L"Drag to pan. Esc finishes";
    default:
        return L"Select Objects";
    }
}
void hover_paste(V p, bool ctrl, bool suspend) {
    // Snap the translation so a group keeps its original grid alignment.
    V snapped = snap_position(p, false, ctrl, suspend, false);
    V delta = sub(snapped, middle(app.paste.box));
    if (!ctrl && option(app.prefs, "gridSnaps", true)) {
        double grid = clamp(number(app.prefs, "grid", units(plan()) >= MM ? 10 / 25.4 : 1), .001, 12000);
        delta = mul(v(floor(delta.x / grid + .5), floor(delta.y / grid + .5)), grid);
    }
    app.paste.delta = delta;
    app.paste.placed = true;
}
static void center_on_wall(Json *w, V p) {
    V axis = unit(vec(w));
    double along0 = dot(sub(p, pt(w, "a")), axis), lo, hi;
    wall_stretch(plan(), w, along0 + 1e-6, &lo, &hi);
    double target = (lo + hi) / 2;
    int n = selection_count(), others = 0;
    if (!n)
        return;
    Json **saved = resize(NULL, (size_t)n * sizeof(Json *));
    for (int i = 0; i < n; i++)
        saved[i] = selected_at(i);
    bool ok = true, edited = false;
    for (int i = 0; i < n; i++) {
        Json *o = saved[i];
        if (item_locked(o))
            continue;
        if (get(o, "wallId") && get(o, "offset") && get(o, "width")) {
            if (host(plan(), o) == w && num(o, "offset") >= lo && num(o, "offset") <= hi) {
                ok = place_opening(plan(), w, o, target);
                if (!ok)
                    break;
                edited = true;
            }
        } else {
            if (others)
                app.others[others - 1] = o;
            else
                app.sel = o;
            others++;
        }
    }
    if (ok && others) {
        app.others_count = others - 1;
        Bounds b = selection_bounds();
        if (b.valid) {
            double shift = target - dot(sub(middle(b), pt(w, "a")), axis);
            ok = transform_selection(mul(axis, shift), 0, middle(b), false);
            edited = true;
        }
    }
    app.sel = saved[0];
    app.others_count = n - 1;
    if (n > 1)
        memcpy(app.others, saved + 1, (size_t)(n - 1) * sizeof(Json *));
    free(saved);
    edit_mode(0);
    if (edited || !ok)
        changed(ok);
}
bool edit_click(V p) {
    int mode = app.edit_mode;
    if (!mode || mode == PAN_TOOL || mode == ZOOM_REGION)
        return false;
    if (mode == POSITION_PASTE) {
        hover_paste(p, (app.press_keys & MK_CONTROL) || keydown(VK_CONTROL), keydown('S'));
        V shift = app.paste.delta;
        edit_mode(0);
        if (app.clipboard) {
            snprintf(app.action, sizeof app.action, "Paste");
            changed(paste_selection(shift));
        }
        return true;
    }
    Json *o = pick(p);
    bool ok = true;
    if (mode == LAYER_PICK) {
        if (o) {
            snprintf(app.picked_layer, sizeof app.picked_layer, "%s",
                     object_layer(plan(), o, default_layer(o)));
            edit_mode(LAYER_PAINT);
        }
        return true;
    }
    if (mode == LAYER_PAINT) {
        if (o && !item_locked(o)) {
            const char *dest = *app.picked_layer ? app.picked_layer : default_layer(o);
            if (SAME(object_layer(plan(), o, default_layer(o)), dest))
                return true;
            assign_layer(o, app.picked_layer);
            clear_locked_selection();
            changed(true);
        }
        return true;
    }
    if (mode == CENTER_ITEM) {
        Json *w = nearest_wall(p, 24 / fmax(.002, tool_zoom()), NULL);
        if (w)
            center_on_wall(w, p);
        return true;
    }
    if (mode == ADD_BREAK) {
        if (!o)
            o = app.sel;
        if (!o || item_locked(o) || !object_visible(plan(), o, default_layer(o), false))
            return true;
        if (get(o, "thickness") && get(o, "a") && !get(o, "n"))
            ok = split_wall(plan(), o, p);
        else {
            Json *pts = get(o, "pts");
            if (count(pts) < 2 || is(o, "kind", "arc"))
                return true;
            int index = -1;
            double best = 1e12;
            V at0 = {0};
            for (int i = 1; i < count(pts) + (flag(o, "closed") ? 1 : 0); i++) {
                V a = xy(at(pts, i - 1)), b = xy(at(pts, i % count(pts))), q = closest(p, a, b);
                if (dist(p, q) < best && dist(a, q) > .001 && dist(b, q) > .001) {
                    index = i;
                    best = dist(p, q);
                    at0 = q;
                }
            }
            if (index < 0)
                return true;
            Json *vertex = push(pts, point(at0));
            int n = count(pts) - index - 1;
            memmove(pts->child + index + 1, pts->child + index, (size_t)n * sizeof(Json *));
            pts->child[index] = vertex;
            if (is(o, "kind", "line"))
                setstr(o, "kind", "polyline");
            unset(o, "rect");
            unset(o, "box");
        }
    } else if (mode == POINT_MOVE) {
        if (!app.edit_step) {
            app.edit_start = p;
            app.edit_step = 1;
            update_ui();
            return true;
        }
        ok = transform_selection(sub(p, app.edit_start), 0, v(0, 0), false);
    } else {
        if (!get(o, "a") || !get(o, "b"))
            o = nearest_wall(p, 24 / tool_zoom(), mode == PARALLEL_ITEM ? app.sel : NULL);
        if (!o || (mode == PARALLEL_ITEM && o == app.sel))
            return true;
        V a = pt(o, "a"), b = pt(o, "b"), axis = unit(sub(b, a)), center = middle(selection_bounds());
        double theta = atan2(axis.y, axis.x);
        if (mode == REFLECT_ITEM)
            ok = transform_selection(v(0, 0), theta, a, true);
        else if (mode == PARALLEL_ITEM) {
            V u = vec(app.sel);
            double r = get(app.sel, "a") ? atan2(u.y, u.x) : num(app.sel, "rotation");
            double turn = theta - r + floor((r - theta) / (PI / 2) + .5) * (PI / 2);
            if (fabs(turn) < 1e-6) {
                edit_mode(0);
                return true;
            }
            ok = transform_selection(v(0, 0), turn, center, false);
        } else
            return false;
    }
    edit_mode(0);
    changed(ok);
    return true;
}
bool can_rotate_items(void) {
    Json *label = living_label();
    for (int i = 0; i < selection_count(); i++) {
        Json *o = selected_at(i);
        if (!o || o->kind != OBJECT || o == label || o == get(plan(), "foundation") || get(o, "planeId") ||
            get(o, "scheduleId") || (get(o, "wallId") && !get(o, "n") && !get(o, "at")) ||
            (*text(o, "from") && *text(o, "to")) || solar_source(o))
            continue;
        return true;
    }
    return false;
}
typedef struct {
    bool rotate, copy;
} TransformOptions;

static void transform_changes(HWND h, Json *changes, void *context) {
    TransformOptions *allowed = context;
    const char *steps[] = {"_turn90", "_turn180", "_turn270"};
    enable_inspector_field(h, "angle", allowed->rotate);
    enable_inspector_field(h, "copies", allowed->copy);
    for (int i = 0; i < COUNT(steps); i++) {
        enable_inspector_field(h, steps[i], allowed->rotate);
        if (allowed->rotate && flag(changes, steps[i])) {
            setnum(changes, "angle", (i + 1) * PI / 2);
            refresh_inspector_field(h, "angle");
        }
    }
}
static void transform_dialog(void) {
    const Setting f[] = {{L"Transform", "dx", L"Move horizontally", DISTANCE},
                         {L"Transform", "dy", L"Move vertically", DISTANCE},
                         {L"Transform", "angle", L"Clockwise angle (degrees)", DEGREES, 0, -36000, 36000},
                         {L"Transform", "copies", L"Copies (0 moves selection)", INTEGER, 0, 0, 200},
                         {L"Transform", "_turn90", L"Quarter turn", ACTION_FIELD, 0, 0, 0, "90°"},
                         {L"Transform", "_turn180", L"Half turn", ACTION_FIELD, 0, 0, 0, "180°"},
                         {L"Transform", "_turn270", L"Three-quarter turn", ACTION_FIELD, 0, 0, 0, "270°"},
                         {L"Transform", "_note", L"Each copy starts from", READ_FIELD, 0, 0, 0,
                          "The previous copy's position and angle"}};
    Json *data = node(OBJECT);
    TransformOptions allowed = {can_rotate_items(), can_copy_items(COPY_ITEM)};
    Inspector ui = {L"Transform and Replicate", data, f, COUNT(f)};
    ui.context = &allowed;
    ui.on_edit = transform_changes;
    if (inspect_settings(&ui)) {
        int n = allowed.copy ? (int)num(data, "copies") : 0;
        double angle = allowed.rotate ? num(data, "angle") : 0;
        V delta = v(num(data, "dx"), num(data, "dy"));
        if (n && n * selection_count() > 4096)
            notice(L"Use fewer copies. The resulting selection can contain up to 4,096 items.");
        else if (n || angle || delta.x || delta.y)
            changed(apply_transform(delta, angle, n));
    }
    drop(data);
}
bool selection_command(int cmd) {
    switch (cmd) {
    case NEXT_HIT:
        if (selection_count() != 1)
            return true;
        Json *next_hit = pick_next(app.have_click ? app.last_click : app.mouse, app.sel);
        if (next_hit)
            select_one(next_hit);
        update_ui();
        redraw();
        break;
    case ZOOM_REGION:
    case PAN_TOOL:
    case LAYER_PICK:
        edit_mode(cmd);
        break;
    case ALIGN_ITEMS: {
        if (selection_count() < 2) {
            notice(L"Select two or more objects.");
            return true;
        }
        const char *names[] = {"Align left edges",        "Align right edges",    "Align top edges",
                               "Align bottom edges",      "Center horizontally",  "Center vertically",
                               "Distribute horizontally", "Distribute vertically"};
        Json *rows = node(ARRAY);
        for (int i = 0; i < COUNT(names); i++)
            list_row(rows, names[i], "");
        int n = choose_item(NULL, L"Align and Distribute", rows, 0, L"Apply");
        drop(rows);
        if (n >= 0)
            changed(align_items(n));
        break;
    }
    case TRANSFORM:
        if (app.sel && (selection_count() > 1 || app.sel != get(plan(), "foundation")))
            transform_dialog();
        break;
    case COPY_IN_PLACE:
        if (can_copy_items(COPY_IN_PLACE) && copy_selection(false))
            changed(paste_selection(v(0, 0)));
        break;
    case DUPLICATE_ITEM:
        if (can_copy_items(COPY_ITEM))
            changed(apply_transform(v(24, 24), 0, 1));
        break;
    case PASTE_HOLD:
        if (app.edit_mode == POSITION_PASTE)
            edit_mode(0);
        if (app.clipboard)
            changed(paste_selection(v(0, 0)));
        break;
    case MULTIPLE_COPY:
    case COPY_POSITION:
        if (app.sel) {
            int next = app.copy_mode == cmd ? 0 : cmd;
            set_tool(SELECT_TOOL);
            app.copy_mode = next;
            update_ui();
            redraw();
        }
        break;
    case POSITION_PASTE:
        if (app.clipboard)
            edit_mode(POSITION_PASTE);
        break;
    case POINT_MOVE:
    case CENTER_ITEM:
    case PARALLEL_ITEM:
    case REFLECT_ITEM:
    case ADD_BREAK:
        if (app.sel || cmd == ADD_BREAK)
            edit_mode(cmd);
        break;
    default:
        return false;
    }
    return true;
}

bool open_edit_path(Json *o) {
    if (get(o, "points") && get(o, "speed"))
        return !flag(o, "closed");
    if (o && is(o, "kind", "arrow"))
        return true;
    if (o && get(o, "pts") && SAME(entity_group(plan(), o), "cadShapes"))
        return !flag(o, "closed");
    if (site_is_open(o))
        return true;
    return o && !flag(o, "closed") &&
           (SAME(entity_group(plan(), o), "moldingPolylines") || SAME(entity_group(plan(), o), "mepRuns"));
}
Json *editable_ring(Json *o) {
    if (get(o, "baseA") && !get(o, "dormerId") && get(o, "outline") && count(get(o, "outline")) >= 3 &&
        count(get(o, "outline")) <= 2048)
        return get(o, "outline");
    if (get(o, "speed") && count(get(o, "points")) >= 2 && count(get(o, "points")) <= 4096)
        return get(o, "points");
    Json *pts = o && o == get(plan(), "terrain") ? site_perimeter(o) : get(o, "pts");
    if (count(pts) >= 2 && count(pts) <= 2048 && (is(o, "kind", "arrow") || is(o, "kind", "cloud")))
        return pts;
    if (count(pts) >= 2 && count(pts) <= 2048 && SAME(entity_group(plan(), o), "cadShapes"))
        return pts;
    if (count(pts) >= 2 && count(pts) <= 2048 && site_is_path(o))
        return pts;
    if (count(pts) >= 2 && count(pts) <= 2048 &&
        (SAME(entity_group(plan(), o), "moldingPolylines") || SAME(entity_group(plan(), o), "mepRuns")))
        return pts;
    if (count(pts) < 3 || count(pts) > 2048)
        return NULL;
    const char *group = entity_group(plan(), o);
    return SAME(group, "countertops") || SAME(group, "slabs") ||
                   (SAME(group, "cadShapes") && flag(o, "closed") && is(o, "kind", "polyline"))
               ? pts
               : NULL;
}
int ring_grip(Json *pts, V q) {
    if (!count(pts))
        return 0;
    int spacing = run_info(app.sel) ? 36 : site_is_path(app.sel) ? 28 : 22;
    bool open = open_edit_path(app.sel);
    for (int mid = 0; mid < 2; mid++)
        EACH (pts, i) {
            V p = xy(at(pts, i)), next = xy(at(pts, (i + 1) % count(pts)));
            if (mid && i + 1 == count(pts) && open)
                continue;
            if (mid &&
                (is(app.sel, "kind", "arc") || is(app.sel, "kind", "line") || is(app.sel, "kind", "spline")) &&
                cad_selected(app.sel))
                continue;
            if (mid && dist(p, next) * tool_zoom() < spacing)
                continue;
            V center = mid ? mul(add(p, next), .5) : p;
            if (dist(q, center) * tool_zoom() < handle_radius() + (mid ? 2 : 4))
                return 100 + 2 * i + mid;
        }
    return 0;
}
bool edit_ring_vertex(Json *o, int handle, V dest) {
    Json *pts = editable_ring(o);
    int i = (handle - 100) / 2;
    bool split = handle % 2 != 0;
    if (handle < 100 || i >= count(pts) || !isfinite(dest.x + dest.y))
        return false;
    if (run_info(o))
        return edit_run_handle(o, handle, app.start, dest, app.drag_ctrl);
    Json *edited = copy(pts);
    if (split) {
        Json *vertex = push(edited, point(dest));
        memmove(edited->child + i + 2, edited->child + i + 1,
                ((size_t)count(pts) - i - 1) * sizeof *edited->child);
        edited->child[i + 1] = vertex;
    } else
        setxy(at(edited, i), dest);
    bool open = open_edit_path(o);
    if (get(o, "speed") && get(o, "points")) {
        if ((open && split && i + 1 == count(pts)) || count(edited) > 4096) {
            drop(edited);
            return false;
        }
        for (int k = open ? 1 : 0; k < count(edited); k++)
            if (dist(xy(at(edited, k)), xy(at(edited, k ? k - 1 : count(edited) - 1))) < .5) {
                drop(edited);
                return false;
            }
        put(o, "points", edited);
        return true;
    }
    if (SAME(entity_group(plan(), o), "cadShapes")) {
        if (split && is(o, "kind", "arc")) {
            drop(edited);
            return false;
        }

        if (is(o, "kind", "arc")) {
            V c;
            double sweep;
            if (!arc_geometry(xy(at(edited, 0)), xy(at(edited, 1)), xy(at(edited, 2)), &c, &sweep)) {
                drop(edited);
                return false;
            }
        }
        if (open && split && i == count(pts) - 1) {
            drop(edited);
            return false;
        }
        if (is(o, "kind", "line") && split)
            setstr(o, "kind", "polyline");
        unset(o, "box");
        unset(o, "rect");
        put(o, "pts", edited);
        return true;
    }
    if (open) {
        if (split && i + 1 == count(pts)) {
            drop(edited);
            return false;
        }
        for (int j = 1; j < count(edited); j++)
            if (dist(xy(at(edited, j)), xy(at(edited, j - 1))) < .05) {
                drop(edited);
                return false;
            }
    }
    bool clockwise = !open && polygon_signed_area(edited) < 0;
    if (!open && !normalize_outline(edited)) {
        drop(edited);
        return false;
    }
    if (clockwise) {
        for (int j = 0; j < count(edited) / 2; j++) {
            int k = count(edited) - 1 - j;
            Json *temp = at(edited, j);
            edited->child[j] = at(edited, k);
            edited->child[k] = temp;
        }
    }
    if (split) {
        Json *ends = get(o, SAME(entity_group(plan(), o), "moldingPolylines") ? "skip" : "waterfall");
        bool duplicate = false;
        EACH (ends, j) {
            Json *value = at(ends, j);
            if (value->kind != NUMBER)
                continue;
            if (value->number > i)
                update_number(value, value->number + 1);
            else if (value->number == i)
                duplicate = true;
        }
        if (duplicate)
            push_number(ends, i + 1);
    }
    if (pts == get(o, "outline")) {
        mark_plane(plan(), o);
        put(o, "outline", edited);
    } else
        put(o, o == get(plan(), "terrain") ? "perimeter" : "pts", edited);
    return true;
}

/* Edit actions are shared by the toolbar, the selection menu and Edit Selection.
   Inspect each selected object once, including mixed types and hidden tool modes. */
typedef struct {
    const char *kind;
    bool exterior, copy, move, reflect;
} Subject;

bool roof_edge(Json *w, double offset, V *outside) {
    if (!w || !here(w))
        return false;
    for (int i = 0; i < app.faces.edges; i++) {
        Stretch e = app.faces.edge[i];
        if (e.wall != w)
            continue;
        if (offset >= 0) {
            V q = along(w, offset);
            if (dist(q, closest(q, e.a, e.b)) > .01)
                continue;
        }
        bool left = e.left >= 0 && building_room(plan(), app.faces.room + e.left);
        bool right = e.right >= 0 && building_room(plan(), app.faces.room + e.right);
        if (left != right) {
            if (outside)
                *outside = mul(perp(unit(sub(e.b, e.a))), left ? -1 : 1);
            return true;
        }
    }
    return false;
}
static Subject describe(Json *o) {
    const char *group = o == app.preview_member ? "framingMembers" : entity_group(plan(), o);
    const char *t = entity_kind(group, o);
    bool reflection = SAME(group, "annotations") || SAME(t, "dimension") || SAME(t, "cad") ||
                      SAME(t, "cad-import") || SAME(t, "cad-block") || SAME(t, "countertop") ||
                      SAME(t, "molding-polyline") || SAME(t, "corner-trim") || SAME(t, "framing-line") ||
                      SAME(t, "framing-member");
    bool move = !SAME(t, "wire") && !SAME(t, "foundation");
    bool duplicate = move && !SAME(t, "wall-region") && !SAME(t, "living-area") && !SAME(t, "terrain");
    bool exterior = SAME(t, "wall")      ? roof_edge(o, -1, NULL)
                    : SAME(t, "opening") ? roof_edge(host(plan(), o), num(o, "offset"), NULL) &&
                                               !flag(get(host(plan(), o), "roof"), "gable")
                                         : false;
    return (Subject){t, exterior, duplicate, move, reflection};
}
static bool compatible(Json *types, const char *kind) {
    if (!types)
        return true;
    EACH (types, i)
        if (SAME(str(at(types, i)), kind))
            return true;
    return false;
}
static bool paint_action(EditAction *a) {
    int cmd = a->cmd;
    if (app.tool != PAINT_TOOL || app.variant == PAINT_PICK)
        return false;
    Json *opts = get(app.prefs, "materials");
    bool adjust = app.variant == PAINT_EDIT;
    if (cmd >= MAT_COMPONENT && cmd <= MAT_WHOLE) {
        static const char *const scopes[] = {"component", "object", "room", "floor", "plan"};
        const char *scope = text(opts, adjust ? "adjustScope" : "scope");
        if (!*scope)
            scope = adjust ? "plan" : "component";
        a->checked = SAME(scopes[cmd - MAT_COMPONENT], scope);
        return true;
    }
    if (cmd == MAT_MATCH) {
        a->checked = option(opts, "match", true);
        return true;
    }
    if (adjust)
        return false;
    Json *pick = get(opts, "material");
    if (cmd == MAT_DUPLICATE)
        a->enabled = !pick || pick->kind != NIL;
    if (cmd == MAT_RESTORE)
        a->checked = pick && pick->kind == NIL;
    if (cmd == MAT_BLEND)
        a->checked = flag(opts, "blend");
    return true;
}
static bool edit_visible(EditAction *a, Subject *subjects, int n) {
    int cmd = a->cmd;
    Json *p = plan(), *first = app.sel, *types = get(a->definition, "types");
    if (flag(a->definition, "empty"))
        return paint_action(a);
    if (!n || (n > 1 && flag(a->definition, "single")))
        return false;
    if (types)
        for (int i = 0; i < n; i++)
            if (!compatible(types, subjects[i].kind))
                return false;
    a->checked = app.edit_mode == cmd || app.variant == cmd || app.copy_mode == cmd;
    switch (cmd) {
    case PASTE_HOLD:
        a->enabled = app.clipboard != NULL;
        return true;
    case ADD_BREAK:
    case PARALLEL_ITEM:
    case POINT_MOVE:
    case CENTER_ITEM:
    case COPY_POSITION:
    case MULTIPLE_COPY:
    case TRANSFORM:
    case REFLECT_ITEM:
    case ALIGN_ITEMS: {
        int movable = 0, copies = 0;
        for (int i = 0; i < n; i++) {
            if (cmd == REFLECT_ITEM && !subjects[i].reflect)
                a->enabled = false;
            movable += subjects[i].move;
            copies += subjects[i].copy;
        }
        if (cmd == ALIGN_ITEMS)
            return movable > 1;
        if (cmd == MULTIPLE_COPY || cmd == COPY_POSITION)
            return copies > 0;
        return cmd == REFLECT_ITEM || movable > 0;
    }
    case HINGE:
    case SWING:
        for (int i = 0; i < n; i++)
            if (is(selected_at(i), "kind", "door"))
                return true;
        return false;
    case DIM_EXTENSIONS:
    case DIM_TEXT:
    case DIM_MARK:
        return !is(first, "kind", "angular");
    case SUN_CLEAR:
        a->enabled = false;
        for (int i = 0; i < n; i++)
            if (get(get(p, "sunShadows"), id(selected_at(i))))
                a->enabled = true;
        return true;
    case MAKE_WELL:
        a->enabled = needs_stairwell(p, first, stair_layout(p, first, NULL, NULL));
        return true;
    case ADD_STAIR_BREAK:
    case REMOVE_STAIR_BREAK: {
        bool show = false;
        for (int i = 0; i < n; i++) {
            Json *o = selected_at(i);
            if (is(o, "type", "landing") || is(o, "type", "ramp"))
                return false;
            if (option(o, "breakline", true) == (cmd == REMOVE_STAIR_BREAK))
                show = true;
        }
        return show;
    }
    case OPEN_2D:
    case CLOSE_2D:
    case OPEN_3D:
    case CLOSE_3D: {
        bool three = cmd >= OPEN_3D, open = cmd == OPEN_2D || cmd == OPEN_3D, show = false;
        a->enabled = false;
        for (int i = 0; i < n; i++) {
            Json *o = selected_at(i);
            if (!operable(o, three))
                continue;
            show = true;
            const char *k = three ? "showOpen3d" : "showOpen2d";
            Json *r = opening_details(o);
            bool on = flag(r, k);
            drop(r);
            if (on != open)
                a->enabled = true;
        }
        return show;
    }
    case MAKE_UNIT:
        if (n < 2)
            return false;
        a->enabled = can_mull();
        return true;
    case EXPLODE_UNIT:
        return get(first, "mulled") != NULL;
    case MOLD_ROOM_PATH:
        return !SAME(room_kind(app.lib, p, first), "exterior");
    case EL_TO_GFCI:
    case EL_TO_110: {
        bool change = false;
        for (int i = 0; i < n; i++) {
            Json *o = selected_at(i), *m = device_meta(o);
            if (!is(m, "kind", "outlet") || !is(m, "mount", "wall") || get(m, "circuit"))
                return false;
            if (convertible_outlet(o, cmd == EL_TO_GFCI))
                change = true;
        }
        return change;
    }
    case EL_RESET_BOW:
        a->enabled = false;
        for (int i = 0; i < n; i++)
            if (get(selected_at(i), "bow"))
                a->enabled = true;
        return true;
    case EL_ON:
    case EL_OFF:
    case EL_BRIGHTNESS:
    case EL_LIGHT_SET:
        for (int i = 0; i < n; i++) {
            Json *o = selected_at(i);
            if (has_lights(o) &&
                (cmd == EL_BRIGHTNESS || cmd == EL_LIGHT_SET || light_state(p, o, NULL) == (cmd == EL_OFF)))
                return true;
        }
        return false;
    case EL_SET_DEFAULT:
        return n == 1 && (SAME(subjects[0].kind, "wire") || device_slot(first, false) != NULL);
    case CAB_OPEN_DOORS:
    case CAB_CLOSE_DOORS:
    case CAB_OPEN_DRAWERS:
    case CAB_CLOSE_DRAWERS:
    case CAB_GENERATE: {
        bool opening = cmd == CAB_OPEN_DOORS || cmd == CAB_OPEN_DRAWERS;
        const char *field_name = cmd <= CAB_CLOSE_DOORS ? "openDoors" : "openDrawers";
        a->enabled = cmd == CAB_GENERATE;
        for (int i = 0; i < n; i++) {
            Json *o = selected_at(i), *k = cabinet_type(o);
            if (!k || item_locked(o))
                return false;
            if (cmd == CAB_GENERATE ? !cabinet(p, o).top : !cabinet_has_fronts(o))
                return false;
            if (flag(get(o, "props"), field_name) != opening)
                a->enabled = true;
        }
        return true;
    }
    case CAB_SET_DEFAULT:
        return flag(cabinet_type(first), "standard");

    case CAD_BREAK:
        return is(first, "kind", "line") || is(first, "kind", "polyline") || is(first, "kind", "arc") ||
               is(first, "kind", "circle");
    case CAD_JOIN:
    case CAD_FILLET:
    case CAD_CHAMFER:
    case CAD_SET_RADIUS:
        return is(first, "kind", "line");
    case CAD_MAKE_BLOCK:
        return n >= 2;
    case CAD_CLOSE:
    case CAD_LINE_ARC:
    case CAD_SIMPLIFY:
    case CAD_OFFSET:
    case CAD_JOIN_CHAINS:
        if (cmd == CAD_JOIN_CHAINS && n < 2)
            return false;
        a->checked = cmd == CAD_CLOSE;
        for (int i = 0; i < n; i++) {
            Json *o = selected_at(i);
            bool line = is(o, "kind", "line"), poly = is(o, "kind", "polyline"), arc = is(o, "kind", "arc");
            if (cmd == CAD_CLOSE) {
                if ((!poly && !is(o, "kind", "spline")) || count(get(o, "pts")) < 3)
                    return false;
                if (!flag(o, "closed"))
                    a->checked = false;
            }
            if (cmd == CAD_LINE_ARC && !line && !arc)
                return false;
            if (cmd == CAD_SIMPLIFY && !poly)
                return false;
            if (cmd == CAD_OFFSET && !line && !poly && !arc && !is(o, "kind", "circle") &&
                !is(o, "kind", "ellipse"))
                return false;
            if (cmd == CAD_JOIN_CHAINS && !line && (!poly || flag(o, "closed")))
                return false;
        }
        return true;
    case CAM_PATH:
        return is(first, "kind", "perspective");
    case WALK_PREVIEW:
        a->checked = walk_panel_path() == first;
        return true;
    case WALK_KEY_ADD:
        a->enabled = !item_locked(first);
        a->checked = app.variant == cmd && is(app.tool_options, "id", id(first));
        return true;
    case WALK_KEY_DELETE:
        a->enabled = !item_locked(first) && count(get(at(get(first, "points"), app.picked_frame), "key")) > 0;
        return true;
    case SITE_DEL_REF:
        a->enabled = get(first, "refPoint") != NULL;
        return true;
    case GABLE_WINDOW:
        if (layer_locked("roof-gable-lines"))
            return false;
        for (int i = 0; i < n; i++)
            if (subjects[i].exterior)
                return true;
        return false;
    case GABLE_WALLS:
    case HIP_WALLS: {
        bool show = false;
        a->checked = cmd == GABLE_WALLS;
        for (int i = 0; i < n; i++) {
            if (!subjects[i].exterior)
                continue;
            Json *roof = get(selected_at(i), "roof");
            if (!flag(roof, "gable"))
                a->checked = false;
            if (cmd != HIP_WALLS || flag(roof, "gable") || flag(roof, "dutch") || flag(roof, "shedHigh"))
                show = true;
        }
        return show;
    }
    case REVERSE_WALL:
        for (int i = 0; i < n; i++)
            if (has_wall_layers(p, selected_at(i)) && !item_locked(selected_at(i)))
                return true;
        return false;
    case REMOVE_GABLE: {
        Json *lines = get(p, "gableLines");
        EACH (lines, i)
            for (int j = 0; j < n; j++)
                if (!item_locked(at(lines, i)) && gable_covers(at(lines, i), id(selected_at(j))))
                    return true;
        return false;
    }
    case FRAME_SELECTED:
        a->enabled = false;
        for (int i = 0; i < n; i++) {
            Json *o = selected_at(i);
            if (SAME(subjects[i].kind, "room")) {
                Json *l = find_id(get(p, "levels"), text(o, "levelId"));
                if (l && (!frame_retained(p, FRAME_FLOOR, l) || !frame_retained(p, FRAME_CEILING, l)))
                    a->enabled = true;
            } else if (!frame_retained(p, SAME(subjects[i].kind, "wall") ? FRAME_WALL : FRAME_ROOF, o))
                a->enabled = true;
        }
        return true;
    case FRAME_PARENT:
        a->enabled = false;
        for (int i = 0; i < n; i++)
            if (rebuildable_parent(p, selected_at(i)))
                a->enabled = true;
        return true;
    case REPLACE_LIBRARY:
        for (int i = 1; i < n; i++)
            if (!SAME(subjects[0].kind, subjects[i].kind))
                return false;
        return true;
    default:
        return true;
    }
}
int edit_actions(EditAction *out, int capacity) {
    if (!out || capacity <= 0 || workspace_active() || walker_view())
        return 0;
    int total = 0, n = selection_count();
    if (!n && app.tool != PAINT_TOOL)
        return 0;
    Subject *subjects = n ? resize(NULL, (size_t)n * sizeof(Subject)) : NULL;
    for (int i = 0; i < n; i++)
        subjects[i] = describe(selected_at(i));
    const char *view = app.view == PLAN_VIEW ? "plan" : "3d";
    Json *defs = get(app.lib.data, "editBar");
    EACH (defs, i) {
        Json *t = at(defs, i);
        if (get(t, "view") && !is(t, "view", view))
            continue;
        EditAction item = {t, command_id(id(t)), (int)num(t, "band"), true, false};
        if (item.cmd && edit_visible(&item, subjects, n)) {
            if (item.cmd == EL_ON || item.cmd == EL_OFF)
                item.cmd = item.cmd == EL_ON ? EL_SELECTION_ON : EL_SELECTION_OFF;
            out[total++] = item;
            if (total >= capacity)
                break;
        }
    }
    free(subjects);
    return total;
}

/* Add in order of priority so a small symbol never hides its move or rotation grip. */
static void add_grip(PlanGrips *g, int code, V q) {
    if (g->n >= COUNT(g->code))
        return;
    for (int i = 0; i < g->n; i++)
        if (g->code[i] != GRIP_ROTATE && dist(g->at[i], q) * tool_zoom() < handle_radius() * 2 + 1)
            return;
    g->at[g->n] = q;
    g->code[g->n++] = code;
}
static V rotate_grip(Json *w, V mid) {
    V u = unit(vec(w)), normal = perp(u);
    double zoom = fmax(.01, tool_zoom()), reach = num(w, "thickness") * .5 + 18 / zoom;
    V home = sub(mid, mul(normal, reach)), pick0 = home;
    if (!option(app.prefs, "temporaryDimensions", true))
        return home;
    Clearance dims[MAX_CLEARANCES];
    int n = clearances(plan(), w, tool_zoom(), dims);
    double tolerance = handle_radius() + 5, best = INFINITY;
    for (int k = -3; k <= 3; k++) {
        double x = 18 * k / zoom;
        if (fabs(x) >= length(vec(w)) * .5)
            continue;
        for (int j = 0; j < 2 + n * 2; j++) {
            double off = j ? reach + (12 + tolerance) / zoom : -reach;
            if (j >= 2) {
                Clearance d = dims[(j - 2) / 2];
                V a = add(d.a, d.shift), b = add(d.b, d.shift);
                double out = dot(sub(mul(add(a, b), .5), mid), normal);
                if (j % 2)
                    out = dot(sub(a, mid), normal);
                off =
                    copysign(fabs(out) + (tolerance + 10 + strlen(d.label) * 3.6 * fabs(normal.x)) / zoom, out);
            }
            V q = add(add(mid, mul(u, x)), mul(normal, off));
            double distance = dist(home, q);
            if (distance >= best)
                continue;
            bool clear = true;
            for (int i = 0; i < n && clear; i++) {
                Clearance d = dims[i];
                V a = add(d.a, d.shift), b = add(d.b, d.shift), diff = mul(sub(q, mul(add(a, b), .5)), zoom);
                if ((fabs(diff.x) < strlen(d.label) * 3.6 + 4 + tolerance && fabs(diff.y) < 8 + tolerance) ||
                    dist(q, closest(q, a, b)) * zoom < 4 + tolerance)
                    clear = false;
            }
            if (clear) {
                pick0 = q;
                best = distance;
            }
        }
    }
    return pick0;
}

static void stair_grips(PlanGrips *g, Json *o) {
    StairLayout h = stair_layout(plan(), o, NULL, NULL);
    double angle = num(o, "rotation"), width = num(o, "width"), sign = is(o, "turn", "left") ? -1 : 1;
    V center = middle(h.local), origin = xy(o);
    g->center = add(origin, rotate(center, angle));
    add_grip(g, GRIP_ROTATE, add(origin, rotate(v(center.x, h.local.hi.y + 24), angle)));
    V handle = g->center;
    if (is(o, "type", "l") || is(o, "type", "u") || is(o, "type", "winder"))
        handle = add(origin, rotate(v(0, -(h.flights[0] ? h.flights[0] * h.tread * .5 : width * .5)), angle));
    add_grip(g, GRIP_MOVE, handle);
    if (is(o, "type", "landing")) {
        add_grip(g, GRIP_CORNER, add(origin, rotate(v(width / 2, -h.tread / 2), angle)));
        return;
    }
    if (is(o, "type", "spiral") || is(o, "type", "curved")) {
        add_grip(g, GRIP_EDGE + 1, h.bottom[sign < 0 ? 1 : 0]);
        return;
    }
    if (is(o, "type", "straight") || is(o, "type", "ramp")) {
        sign = 1;
        add_grip(g, GRIP_EDGE, mul(add(h.top[0], h.top[1]), .5));
    } else if (is(o, "type", "u")) {
        if (h.flights[0])
            add_grip(g, GRIP_EDGE, add(origin, rotate(v(0, h.local.lo.y), angle)));
    } else if (h.flights[1])
        add_grip(g, GRIP_EDGE, mul(add(h.top[0], h.top[1]), .5));
    double offset = h.flights[0] ? h.flights[0] * h.tread / 4 : 12;
    add_grip(g, GRIP_EDGE + 1, add(origin, rotate(v(sign * width * .5, -offset), angle)));
}
static bool drag_stair(Json *o, int grip, V dest, bool ctrl, bool shift) {
    StairLayout h = stair_layout(plan(), o, NULL, NULL);
    double angle = num(o, "rotation"), w = num(o, "width");
    V origin = xy(o), local = rotate(sub(dest, origin), -angle);
    if (grip == GRIP_ROTATE) {
        V center = add(origin, rotate(middle(h.local), angle));
        double delta = grip_angle(center, app.start, dest, ctrl || shift, false);
        if (fabs(delta) < 1e-8)
            return false;
        setxy(o, add(center, rotate(sub(origin, center), delta)));
        setnum(o, "rotation", remainder(angle + delta, 2 * PI));
    } else if (grip == GRIP_CORNER && is(o, "type", "landing")) {
        V fixed = v(-w * .5, h.tread * .5);
        double width = clamp(round(local.x - fixed.x), 12, 240),
               len = clamp(round(fixed.y - local.y), 12, 1200);
        setnum(o, "width", width);
        setnum(o, "length", len);
        setxy(o, add(origin, rotate(add(fixed, v(width * .5, -len * .5)), angle)));
    } else if (grip == GRIP_EDGE + 1) {
        if (is(o, "type", "spiral") || is(o, "type", "curved")) {
            double inner = number(o, "innerRadius", is(o, "type", "spiral") ? 2.25 : 48);
            setnum(o, "width", clamp(round(length(local) - inner), 12, 240));
        } else {
            double sign =
                is(o, "turn", "left") && !is(o, "type", "straight") && !is(o, "type", "ramp") ? -1 : 1;
            double width = clamp(round(sign * local.x + w / 2), 18, 240);
            setnum(o, "width", width);
            setxy(o, add(origin, rotate(v(sign * (width - w) / 2, 0), angle)));
        }
    } else if (grip == GRIP_EDGE) {
        double run = fmax(12, round(-local.y));
        if (is(o, "type", "ramp"))
            setnum(o, "length", fmin(run, 1200));
        else if (is(o, "type", "straight"))
            fit_stair_run(plan(), o, run, false);
        else {
            bool u = is(o, "type", "u");
            int m = h.flights[u ? 0 : 1];
            if (m < 1)
                return false;
            double t = (u ? -local.y - w : fabs(local.x) - w / 2) / m;
            setnum(o, "tread", round(clamp(t, 6, 20) * 16) / 16);
        }
    } else
        return false;
    return true;
}
PlanGrips plan_grips(void) {
    PlanGrips g = {0};
    Json *o = app.sel;
    if (!o || app.printing || app.tool != SELECT_TOOL || app.edit_mode ||
        (selection_count() == 1 && o == get(plan(), "foundation")))
        return g;
    int n = selection_count();
    if (n > 1) {
        g.box = selection_bounds();
        if (!g.box.valid)
            return g;
        g.center = middle(g.box);
        for (int i = 0; i < n; i++) {
            Json *a = selected_at(i);
            if (!get(a, "wallId") && !SAME(entity_group(plan(), a), "wires")) {
                add_grip(&g, GRIP_ROTATE, v(g.center.x, g.box.lo.y - 18 / fmax(.002, tool_zoom())));
                break;
            }
        }
        add_grip(&g, GRIP_MOVE, g.center);
        if (get(o, "curve")) {
            CurveChain curve;
            if (curve_chain(plan(), o, &curve) && curve.count == n) {
                bool whole = true;
                for (int i = 0; i < n; i++)
                    if (!selected(curve.parts[i]))
                        whole = false;
                if (whole) {
                    add_grip(&g, GRIP_CURVE_A, curve.points[0]);
                    add_grip(&g, GRIP_CURVE_B, curve.points[n]);
                }
            }
        }
    } else if (solar_source(o) == o) {
        g.center = pt(o, "at");
        add_grip(&g, GRIP_MOVE, g.center);
        add_grip(&g, 1, solar_head(o));
    } else if (get(o, "position") && get(o, "target")) {
        Json *s = get(o, "section");
        if (s) {
            g.center = mul(add(pt(s, "a"), pt(s, "b")), .5);
            add_grip(&g, GRIP_MOVE, g.center);
            if (is(o, "view", "section")) {
                add_grip(&g, 1, pt(s, "a"));
                add_grip(&g, 2, pt(s, "b"));
            }
        } else if (is(o, "view", "camera")) {
            V a = camera_xz(o, "position"), b = camera_xz(o, "target"), u = unit(sub(b, a));
            g.center = a;
            double reach = 30 * camera_scale();
            if (fabs(reach - dist(a, b)) * tool_zoom() < 2 * handle_radius() + 8)
                reach += 18 / fmax(.01, tool_zoom());
            add_grip(&g, GRIP_ROTATE, add(a, mul(u, reach)));
            add_grip(&g, 2, b);
            add_grip(&g, GRIP_MOVE, a);
        }
    } else if (movable_note(o)) {
        g.center = pt(o, "at");
        if (is(o, "kind", "north")) {
            V pointer =
                rotate(v(0, -.66 * number(o, "size", 48)), num(settings(plan()), "northAngle") * PI / 180);
            add_grip(&g, GRIP_ROTATE, add(g.center, pointer));
        } else if (is(o, "kind", "callout") || is(o, "kind", "note")) {
            add_grip(&g, GRIP_NOTE_TIP, pt(o, "tip"));
        } else if (is(o, "kind", "text")) {
            g.leaders = get(o, "leaders");
            if (flag(o, "rich") && get(o, "width")) {
                NoteBox b = note_box(plan(), o);
                add_grip(&g, GRIP_NOTE_WIDTH, note_location(&b, b.left + b.width, b.height * .5));
                free_note_box(&b);
            }
        }
    } else if ((is(o, "kind", "circle") || is(o, "kind", "ellipse") || is(o, "kind", "point")) &&
               cad_selected(o)) {
        g.center = xy(at(get(o, "pts"), 0));
        add_grip(&g, GRIP_MOVE, g.center);
        if (is(o, "kind", "circle"))
            add_grip(&g, GRIP_EDGE, add(g.center, v(num(o, "r"), 0)));
        else if (is(o, "kind", "ellipse")) {
            double angle = num(o, "rot");
            add_grip(&g, GRIP_EDGE, add(g.center, rotate(v(num(o, "rx"), 0), angle)));
            add_grip(&g, GRIP_EDGE + 1, add(g.center, rotate(v(0, num(o, "ry")), angle)));
            add_grip(&g, GRIP_ROTATE,
                     add(g.center, rotate(v(0, -num(o, "ry") - 18 / fmax(.002, tool_zoom())), angle)));
        }
    } else if (get(o, "src") && cad_source_data(plan(), o)) {
        V q[4];
        if (import_outline(plan(), o, q)) {
            g.center = mul(add(q[0], q[2]), .5);
            add_grip(&g, GRIP_MOVE, g.center);
            V edge = mul(add(q[0], q[1]), .5),
              out = rotate(v(0, (flag(o, "mirrorY") ? 26 : -26) / fmax(.02, tool_zoom())), num(o, "rotation"));
            add_grip(&g, GRIP_ROTATE, add(edge, out));
            if (dist(q[2], q[0]) > .001)
                add_grip(&g, GRIP_EDGE, q[2]);
        }
    } else if (get(o, "def") && get(o, "at") && SAME(entity_group(plan(), o), "cadBlocks")) {
        g.center = pt(o, "at");
        add_grip(&g, GRIP_MOVE, g.center);
        V q[4];
        if (cad_block_outline(o, q)) {
            V edge = mul(add(q[0], q[1]), .5);
            V outward =
                rotate(v(0, copysign(-18 / fmax(.002, tool_zoom()), -number(o, "sy", 1))), num(o, "angle"));
            add_grip(&g, GRIP_ROTATE, add(edge, outward));
        }
    } else if (count(get(o, "gates")) && get(o, "pts") && SAME(entity_group(plan(), o), "fences")) {
        g.fence = o;
    } else if (o == get(plan(), "terrain")) {
        if (get(o, "refPoint") && !flag(o, "cleared"))
            add_grip(&g, GRIP_SITE_REFERENCE, pt(o, "refPoint"));
    } else if (get(o, "c") && get(o, "r") && SAME(entity_group(plan(), o), "modifiers")) {
        g.center = pt(o, "c");
        add_grip(&g, GRIP_SITE_RADIUS, add(g.center, v(num(o, "r"), 0)));
    } else if (get(o, "from") && get(o, "to") && SAME(entity_group(plan(), o), "wires")) {
        V q[25];
        if (!item_locked(o) && wire_curve(plan(), o, q, false) == 25) {
            g.center = q[12];
            add_grip(&g, GRIP_MOVE, g.center);
        }
    } else if (get(o, "type") && find_id(get(plan(), "stairs"), id(o)) == o) {
        stair_grips(&g, o);
    } else if (get(o, "catalogId") && get(o, "x")) {
        V corners[4], u = rotate(v(1, 0), num(o, "rotation")), d = perp(u);
        double w = num(o, "width"), depth = num(o, "depth");
        g.center = xy(o);
        footprint(g.center, num(o, "rotation"), w, depth, corners);
        bool electrical = device_meta(o) != NULL, connect = device_connectable(o);
        bool wall = electrical && is(device_meta(o), "mount", "wall");
        if (connect && !layer_locked("electrical-wiring")) {
            double pad = 14 / fmax(.05, tool_zoom());
            V pos = wall ? add(device_anchor(o), mul(d, 5 + pad))
                         : add(g.center, mul(d, fmax(w, depth) * .5 + 4 + pad));
            add_grip(&g, GRIP_CONNECT, pos);
        }
        if (wall)
            return g;
        add_grip(&g, GRIP_ROTATE,
                 add(g.center, mul(d, (connect ? -1 : 1) * (depth / 2 + 6 + 18 / fmax(.05, tool_zoom())))));
        if (electrical && fmax(w, depth) < 20)
            return g;
        add_grip(&g, GRIP_MOVE, g.center);
        for (int i = 0; i < 4; i++)
            add_grip(&g, GRIP_CORNER + i, corners[i]);
        for (int i = 0; i < 4; i++)
            add_grip(&g, GRIP_EDGE + i, mul(add(corners[i], corners[(i + 1) % 4]), .5));
    } else if (get(o, "wallId") && get(o, "width") && get(o, "offset") && !get(o, "at")) {
        Json *w = host(plan(), o);
        if (!w)
            return g;
        V u = unit(vec(w)), swing;
        double width = num(o, "width");
        g.center = along(w, num(o, "offset"));
        add_grip(&g, GRIP_MOVE, g.center);
        if (swing_grip(o, w, &swing))
            add_grip(&g, GRIP_SWING, swing);
        if (!get(o, "mulled")) {
            add_grip(&g, GRIP_JAMB_A, sub(g.center, mul(u, .5 * width)));
            add_grip(&g, GRIP_JAMB_B, add(g.center, mul(u, .5 * width)));
        }
    } else if (get(o, "a") && get(o, "b") && !get(o, "offset")) {
        g.center = mul(add(pt(o, "a"), pt(o, "b")), .5);
        if (get(o, "thickness") && find_id(get(plan(), "walls"), id(o)) == o)
            add_grip(&g, GRIP_ROTATE, rotate_grip(o, g.center));
        add_grip(&g, GRIP_MOVE, g.center);
    }
    return g;
}
int grip_hit(const PlanGrips *g, V q) {
    int point_index = 0;
    EACH (g->leaders, i) {
        Json *pts = get(at(g->leaders, i), "pts");
        EACH (pts, j) {
            if (dist(q, xy(at(pts, j))) * tool_zoom() <= handle_radius() + 3.5)
                return LEADER_GRIP + point_index;
            point_index++;
        }
    }
    if (g->fence && gate_hit(g->fence, q) >= 0)
        return GRIP_SITE_GATE;
    double best = handle_radius() + 3.5;
    int code = 0;
    for (int i = 0; i < g->n; i++) {
        V diff = sub(g->at[i], q);
        double distance = fmax(fabs(diff.x), fabs(diff.y)) * tool_zoom();
        if (distance <= best) {
            best = distance;
            code = g->code[i];
        }
    }
    return code;
}
LPCWSTR grip_cursor(const PlanGrips *g, int code) {
    if (code == 1 || code == 2)
        return IDC_CROSS;
    if (code >= DIM_GRIP && code <= DIM_ADD_GRIP) {
        if (code < DIM_LABEL_GRIP || code == DIM_ADD_GRIP)
            return IDC_CROSS;
        if (code < DIM_ROTATE_GRIP)
            return IDC_SIZEALL;
        if (code < DIM_GAP_GRIP)
            return IDC_HAND;
        V axis = dim_axis(app.sel);
        if (code < DIM_EXTEND_LOW)
            axis = perp(axis);
        int sector = (int)floor(atan2(axis.y, axis.x) * 4 / PI + .5 + 4) & 3;
        return sector == 0 ? IDC_SIZEWE : sector == 1 ? IDC_SIZENWSE : sector == 2 ? IDC_SIZENS : IDC_SIZENESW;
    }
    if (code == GRIP_NOTE_WIDTH)
        return IDC_SIZEWE;
    if (code == GRIP_NOTE_TIP || code >= LEADER_GRIP)
        return IDC_CROSS;
    if (code == GRIP_CONNECT || code == GRIP_CURVE_A || code == GRIP_CURVE_B)
        return IDC_CROSS;
    if (code == GRIP_MOVE || code == GRIP_SITE_REFERENCE || code == GRIP_SITE_GATE)
        return IDC_SIZEALL;
    if (code == GRIP_SWING || code == GRIP_ROTATE)
        return IDC_HAND;
    for (int i = 0; i < g->n; i++)
        if (g->code[i] == code) {
            V d = sub(g->at[i], g->center);
            int sector = (int)floor(atan2(d.y, d.x) * 4 / PI + .5 + 4) & 3;
            return sector == 0   ? IDC_SIZEWE
                   : sector == 1 ? IDC_SIZENWSE
                   : sector == 2 ? IDC_SIZENS
                                 : IDC_SIZENESW;
        }
    return IDC_ARROW;
}
double snap_rotation(double angle, bool ctrl, bool shift) {
    if (ctrl || (!shift && !option(app.prefs, "angleSnaps", true)))
        return remainder(angle, 2 * PI);
    double step = (shift ? 45 : clamp(number(app.prefs, "angleStep", 15), .01, 180)) * PI / 180;
    return remainder(floor(angle / step + .5) * step, 2 * PI);
}
double grip_angle(V center, V start, V dest, bool ctrl, bool shift) {
    V a = sub(start, center), b = sub(dest, center);
    if (length(a) < 1e-8 || length(b) < 1e-8)
        return 0;
    return snap_rotation(atan2(cross(a, b), dot(a, b)), ctrl, shift);
}
static bool resize_jamb(Json *o, Json *w, int grip, V dest) {
    if (get(o, "mulled"))
        return false;
    double pos = num(o, "offset"), width = num(o, "width");
    double first, last;
    wall_stretch(plan(), w, pos, &first, &last);
    double margin = fmin(num(w, "thickness") / 2 + 1, (last - first) / 4), lo = first + margin,
           hi = last - margin;
    double h = num(w, "height"), rise = number(w, "heightB", h) - h;
    if (fabs(rise) > 1e-6) {
        double limit = (num(o, "sill") + num(o, "height") - h) * length(vec(w)) / rise;
        if (rise > 0)
            lo = fmax(lo, limit);
        else
            hi = fmin(hi, limit);
    }
    Json *ops = get(plan(), "openings");
    EACH (ops, i) {
        Json *other = at(ops, i);
        if (!is(other, "wallId", id(w)) || SAME(id(other), id(o)))
            continue;
        double x = num(other, "offset"), r = num(other, "width") * .5 + 2;
        if (x < pos)
            lo = fmax(lo, x + r);
        else
            hi = fmin(hi, x - r);
    }
    double fixed = pos + (grip == GRIP_JAMB_A ? .5 : -.5) * width;
    if (hi <= lo || fixed < lo - 1e-5 || fixed > hi + 1e-5)
        return false;
    double x = dot(sub(dest, pt(w, "a")), unit(vec(w))), end = first + floor(x - first + .5);
    if (x >= fixed)
        end = clamp(end, fmin(fixed + 12, hi), hi);
    else
        end = clamp(end, lo, fmax(lo, fixed - 12));
    if (fabs(end - fixed) < 1)
        return false;
    setnum(o, "offset", (end + fixed) * .5);
    setnum(o, "width", fabs(end - fixed));
    return true;
}
bool drag_shape(Json *o, int grip, V dest, bool ctrl, bool shift) {
    if (!o || !isfinite(dest.x + dest.y))
        return false;
    if (get(o, "src") && cad_source_data(plan(), o))
        return resize_import(o, grip, app.start, dest, shift);
    if (grip == GRIP_ROTATE && get(o, "def") && get(o, "at")) {
        double angle = grip_angle(pt(o, "at"), app.start, dest, ctrl, shift);
        setnum(o, "angle", remainder(num(o, "angle") + angle, 2 * PI));
        return true;
    }
    if (grip == GRIP_SITE_REFERENCE && get(o, "refPoint")) {
        setpt(o, "refPoint", dest);
        return true;
    }
    if (grip == GRIP_SITE_GATE)
        return drag_gate(o, app.start, dest);
    if (grip == GRIP_SITE_RADIUS && get(o, "c") && get(o, "r")) {
        setnum(o, "r", clamp(round(dist(dest, pt(o, "c"))), 6, 1e6));
        return true;
    }
    if (get(o, "type") && find_id(get(plan(), "stairs"), id(o)))
        return drag_stair(o, grip, dest, ctrl, shift);
    if (grip == GRIP_SWING || grip == GRIP_JAMB_A || grip == GRIP_JAMB_B) {
        Json *w = host(plan(), o);
        if (!w)
            return false;
        if (grip != GRIP_SWING)
            return resize_jamb(o, w, grip, dest);
        return swing_drag(o, w, dest);
    }
    if (!get(o, "catalogId") || !get(o, "x"))
        return false;
    if (grip == GRIP_ROTATE) {
        V dir = sub(dest, xy(o));
        if (length(dir) < 1e-8)
            return false;
        double angle = atan2(dir.y, dir.x) + (device_connectable(o) ? PI / 2 : -PI / 2);
        setnum(o, "rotation", snap_rotation(angle, ctrl, shift));
        return true;
    }
    if (grip < GRIP_CORNER || grip >= GRIP_END)
        return false;
    const int signs[][2] = {{-1, -1}, {1, -1}, {1, 1}, {-1, 1}, {0, -1}, {1, 0}, {0, 1}, {-1, 0}};
    int sx = signs[grip - GRIP_CORNER][0], sy = signs[grip - GRIP_CORNER][1];
    V u = rotate(v(1, 0), num(o, "rotation")), d = perp(u);
    double w = num(o, "width"), h = num(o, "depth");
    V fixed = sub(xy(o), add(mul(u, sx * w * .5), mul(d, sy * h * .5))), delta = sub(dest, fixed);
    Json *options = get(settings(plan()), "cabinets");
    bool stepped = grip >= GRIP_EDGE && cabinet_type(o) && flag(options, "useResizeIncrement");
    double step = stepped ? clamp(number(options, "resizeIncrement", 3), .0625, 120) : 1;
    double min_width = stepped ? fmax(step, clamp(number(options, "minWidth", 9), .0625, 120)) : 1;
    if (sx)
        w = clamp(floor(sx * dot(delta, u) / step + .5) * step, min_width, 100000);
    if (sy)
        h = clamp(floor(sy * dot(delta, d) / step + .5) * step, step, 100000);
    setnum(o, "width", w);
    setnum(o, "depth", h);
    setxy(o, add(fixed, add(mul(u, sx * w * .5), mul(d, sy * h * .5))));
    return true;
}
