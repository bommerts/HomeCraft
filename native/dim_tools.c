#include "desktop.h"

bool dim_tool(int cmd) {
    return cmd == DIMENSION || (cmd >= DIM_END && cmd <= DIM_TAPE);
}
static const char *tool_key(int cmd) {
    switch (cmd) {
    case DIM_END:
        return "end";
    case DIM_POINTS:
        return "p2p";
    case DIM_INTERIOR:
        return "interior";
    case DIM_RUNNING:
        return "running";
    case DIM_BASELINE:
        return "baseline";
    case DIM_CENTERLINE:
        return "centerline";
    case DIM_ANGLE:
        return "angular";
    default:
        return "manual";
    }
}
static Json *snap_anchor(V q, V *x) {
    *x = q;
    if (keydown(VK_CONTROL) || keydown('S') || !option(app.prefs, "objectSnaps", true))
        return NULL;
    double radius = clamp(number(app.prefs, "snapRadius", 12), 1, 80) / fmax(.02, tool_zoom());
    return dim_snap(plan(), level_id(), q, radius, x);
}
/* A pick includes both the physical point and the reference that was active
   at that moment. Moving to a third point or releasing Ctrl must not re-snap it. */
static Json *picked(V q, const char *stored, V *x) {
    Json *p = get(app.tool_options, stored);
    if (p && dist(xy(p), q) < .001) {
        *x = q;
        return copy(get(p, "anchor"));
    }
    return snap_anchor(q, x);
}
static void keep_pick(Json *opts, const char *dest, const char *source, V q) {
    Json *p = get(opts, source);
    if (p && dist(xy(p), q) < .001)
        put(opts, dest, copy(p));
    else {
        V x;
        Json *ref = snap_anchor(q, &x);
        p = put(opts, dest, point(x));
        if (ref)
            put(p, "anchor", ref);
    }
}
V dim_motion(V raw, WPARAM keys) {
    Json *opts = app.tool_options;
    bool ctrl = (keys & MK_CONTROL) || keydown(VK_CONTROL), shift = (keys & MK_SHIFT) || keydown(VK_SHIFT);
    bool suspend = keydown('S');
    if (app.variant == DIM_POINTS && get(opts, "b")) {
        app.snap_active = false;
        return raw;
    }
    Json *origin = get(opts, app.variant == DIM_ANGLE ? "c" : "a");
    if (!origin && app.drag == 1)
        origin = get(opts, "press");
    V save = app.start;
    if (origin)
        app.start = xy(origin);
    V q = snap_position(raw, origin != NULL, ctrl, suspend, shift);
    app.start = save;
    Json *ref = NULL;
    if (!ctrl && !suspend && option(app.prefs, "objectSnaps", true)) {
        V aim;
        double radius = clamp(number(app.prefs, "snapRadius", 12), 1, 80) / fmax(.02, tool_zoom());
        ref = dim_snap(plan(), level_id(), raw, radius, &aim);
        bool special =
            ref && !is(ref, "k", "wpt") &&
            (is(ref, "k", "open") || is(ref, "k", "wend") || is(ref, "k", "obj") || is(ref, "k", "cad"));
        if (special && option(app.prefs, "ends", true) &&
            (dist(aim, raw) <= dist(q, raw) + 2.5 / fmax(.02, tool_zoom()) || app.snap_kind == SNAP_NEAR ||
             app.snap_kind == SNAP_PERP)) {
            q = aim;
            app.snapped = q;
            app.snap_kind = SNAP_END;
            app.snap_active = option(app.prefs, "showSnap", true);
        } else {
            drop(ref);
            ref = dim_snap(plan(), level_id(), q, .01, &aim);
        }
    }
    Json *cursor = put(opts, "cursor", point(q));
    if (ref)
        put(cursor, "anchor", ref);
    return q;
}
static void accept_rows(Json *rows) {
    if (!count(rows)) {
        drop(rows);
        return;
    }
    select_one(NULL);
    EACH (rows, i) {
        Json *row = create(plan(), "dimensions", level_id());
        merge_fields(row, at(rows, i));
        if (i < COUNT(app.others) + 1)
            toggle_selection(row);
    }
    drop(rows);
    changed(true);
}
static Json *make_pair(V a, V b, V c, Json *anchor_a, Json *anchor_b) {
    V x = sub(b, a);
    const char *kind = text(get(settings(plan()), "dimStyle"), "p2pOrientation");
    if (!*kind || SAME(kind, "auto")) {
        bool between_x =
            c.x > fmin(a.x, b.x) && c.x<fmax(a.x, b.x), between_y = c.y> fmin(a.y, b.y) && c.y < fmax(a.y, b.y);
        kind = fabs(x.y) < .5            ? "horizontal"
               : fabs(x.x) < .5          ? "vertical"
               : between_x && !between_y ? "horizontal"
               : between_y && !between_x ? "vertical"
                                         : "aligned";
    }
    V u = SAME(kind, "horizontal") ? v(1, 0) : SAME(kind, "vertical") ? v(0, 1) : unit(x);
    if (fabs(dot(u, x)) < .01)
        return NULL;
    DimHit hits[] = {{a, anchor_a}, {b, anchor_b}};
    Json *d = dim_from_hits(level_id(), hits, 2, u, c, "p2p", false, true);
    setstr(d, "kind", kind);
    unset(d, "dir");
    setnum(d, "offset", floor(dot(sub(c, a), perp(u)) + .5));
    return d;
}
static Json *make_angle(V c, V a, V b, Json *ac, Json *aa, Json *ab) {
    if (dist(c, a) < .5 || dist(c, b) < .5)
        return NULL;
    Json *d = node(OBJECT);
    setstr(d, "levelId", level_id());
    setstr(d, "kind", "angular");
    setstr(d, "tool", "angular");
    setpt(d, "a", a);
    setpt(d, "b", b);
    setpt(d, "c", c);
    setnum(d, "offset", dist(b, c));
    if (aa)
        dim_set_option(d, "anchors", 0, copy(aa));
    if (ab)
        dim_set_option(d, "anchors", 1, copy(ab));
    if (ac)
        dim_set_option(d, "anchors", 2, copy(ac));
    return d;
}
static void test_edge(V a, V b, V q, double *best, V *base, V *axis) {
    if (dist(a, b) < .1)
        return;
    V m = closest(q, a, b);
    if (dist(m, q) < *best) {
        *best = dist(m, q);
        *base = m;
        *axis = unit(sub(b, a));
    }
}
static bool edge_near(V q, V *base, V *axis) {
    double radius = 12 / fmax(.02, tool_zoom()), best = radius;
    Json *walls = get(plan(), "walls"), *cad = get(plan(), "cadShapes");
    EACH (walls, i) {
        Json *w = at(walls, i);
        if (!here(w) || !object_visible(plan(), w, "walls", false) || get(w, "curve"))
            continue;
        V c[4];
        outline(walls, w, c);
        test_edge(c[0], c[1], q, &best, base, axis);
        test_edge(c[2], c[3], q, &best, base, axis);
    }
    EACH (cad, i) {
        Json *o = at(cad, i), *pts = get(o, "pts");
        if (!here(o) || !object_visible(plan(), o, "cad", false) ||
            (!is(o, "kind", "line") && !is(o, "kind", "polyline")))
            continue;
        for (int j = flag(o, "closed") ? 0 : 1; j < count(pts); j++)
            test_edge(xy(at(pts, (j + count(pts) - 1) % count(pts))), xy(at(pts, j)), q, &best, base, axis);
    }
    return best < radius;
}
static Json *edge_angle(V from, V to) {
    V a, b, u, z;
    if (!edge_near(from, &a, &u) || !edge_near(to, &b, &z))
        return NULL;
    double det = cross(u, z);
    if (fabs(det) < 1e-7)
        return NULL;
    V center = add(a, mul(u, cross(sub(b, a), z) / det));
    return make_angle(center, a, b, NULL, NULL, NULL);
}

Json *drawn_dimensions(int cmd, V from, V to) {
    V a, b;
    Json *aa = picked(from, get(app.tool_options, "a") ? "a" : "press", &a), *ab = picked(to, "cursor", &b),
         *rows = node(ARRAY);
    if (dist(a, b) < .5) {
        drop(aa);
        drop(ab);
        return rows;
    }
    V u = unit(sub(b, a)), normal = perp(u);
    Json *s = dim_defaults(plan()), *loc = get(get(s, "locate"), cmd == DIM_END          ? "end"
                                                                 : cmd == DIM_CENTERLINE ? "centerline"
                                                                 : cmd == DIM_INTERIOR   ? "interior"
                                                                                         : "manual");
    DimHits located = locate_dims(plan(), level_id(), &app.faces, a, b, loc, number(s, "reach", 24));
    DimHits found = {.limited = located.limited};
    if (aa)
        dim_hit(&found, a, copy(aa), false);
    if (ab)
        dim_hit(&found, b, copy(ab), false);
    for (int i = 0; i < located.n; i++) {
        DimHit *h = located.hits + i;
        dim_hit(&found, h->p, h->anchor, h->center);
        h->anchor = NULL;
    }
    free_dim_hits(&located);
    dim_sort_auto(&found, a, u);
    if (found.n < 2 && !found.limited) {
        free_dim_hits(&found);
        dim_hit(&found, a, copy(aa), false);
        dim_hit(&found, b, copy(ab), false);
    }
    bool widths = option(loc, "wallWidths", true);
    if (!found.limited && found.n >= 2) {
        if (cmd == DIM_BASELINE) {
            double side = 0;
            for (int i = 0; i < found.n; i++)
                side += dot(sub(found.hits[i].p, a), normal);
            for (int i = 1; i < found.n; i++) {
                DimHit pair[] = {found.hits[0], found.hits[i]};
                V line = add(a, mul(normal, (side > 0 ? -1 : 1) * (i - 1) * number(s, "baselineSep", 16)));
                push(rows, dim_from_hits(level_id(), pair, 2, u, line, "baseline", false, widths));
            }
        } else if (cmd == DIM_END) {
            DimHit pair[] = {found.hits[0], found.hits[found.n - 1]};
            push(rows, dim_from_hits(level_id(), pair, 2, u, a, "end", false, widths));
        } else
            push(rows, dim_from_hits(level_id(), found.hits, found.n, u, a, tool_key(cmd),
                                     cmd == DIM_CENTERLINE && option(s, "autoCenter", true), widths));
    }
    free_dim_hits(&found);
    drop(aa);
    drop(ab);
    drop(s);
    return rows;
}
static void clear_dimension(void) {
    Json *o = app.tool_options;
    unset(o, "a");
    unset(o, "b");
    unset(o, "c");
    unset(o, "start");
    unset(o, "cursor");
    unset(o, "press");
    app.snap_active = false;
    redraw();
    status();
}
static void tape_text(V a, V b, char out[320]) {
    V d = sub(b, a);
    Json *fmt = property(settings(plan()), "dimStyle.fmt");
    char all[64], x[64], y[64];
    dim_number(plan(), fmt, length(d), all);
    dim_number(plan(), fmt, fabs(d.x), x);
    dim_number(plan(), fmt, fabs(d.y), y);
    snprintf(out, 320, "Distance %s   ΔX %s   ΔY %s   Angle %.1f°", all, x, y,
             fmod(360 + atan2(-d.y, d.x) * 180 / PI, 360));
}
const wchar_t *dim_hint(void) {
    static wchar_t msg[384];
    Json *o = app.tool_options;
    bool first = get(o, "a") != NULL;
    if (app.variant == DIM_POINTS)
        return get(o, "b") ? L"Click to place the dimension line. Esc goes back."
               : first     ? L"Click the second point. Esc goes back."
                           : L"Pick two points, then click to position the line.";
    if (app.variant == DIM_ANGLE)
        return get(o, "c")
                   ? (first ? L"Pick the second side of the angle." : L"Pick the first side of the angle.")
                   : L"Drag between straight edges or click the vertex and then both sides.";
    if (app.variant == DIM_TAPE) {
        if (first || app.drag == 1) {
            char buf[320];
            tape_text(first ? pt(o, "a") : app.start,
                      app.drag == 1      ? app.end
                      : get(o, "cursor") ? pt(o, "cursor")
                                         : app.mouse,
                      buf);
            wide(msg, COUNT(msg), buf);
            return msg;
        }
        if (*text(o, "last")) {
            wide(msg, COUNT(msg), text(o, "last"));
            return msg;
        }
        return L"Drag or click two points to measure without placing a dimension.";
    }
    if (first)
        return L"Click the end of the measurement. Esc cancels.";
    if (app.variant == DIM_END)
        return L"Click a wall to measure its run or draw across the features to measure.";
    if (app.variant == DIM_INTERIOR)
        return L"Click inside a room to measure both spans or draw across walls.";
    return NULL;
}
static Json *pair_row(Json *o, V c) {
    V a, b;
    Json *aa = picked(pt(o, "a"), "a", &a), *ab = picked(pt(o, "b"), "b", &b);
    Json *row = make_pair(a, b, c, aa, ab);
    drop(aa);
    drop(ab);
    return row;
}
static Json *angle_row(Json *o, V end) {
    V a, b, c;
    Json *ac = picked(pt(o, "c"), "c", &c), *aa = picked(pt(o, "a"), "a", &a), *ab = picked(end, "cursor", &b);
    Json *row = make_angle(c, a, b, ac, aa, ab);
    drop(aa);
    drop(ab);
    drop(ac);
    return row;
}
static void one_dim(Json *d) {
    if (!d)
        return;
    Json *rows = node(ARRAY);
    push(rows, d);
    clear_dimension();
    accept_rows(rows);
}
bool dim_click(V q) {
    int cmd = app.variant;
    Json *o = app.tool_options;
    if (!dim_tool(cmd))
        return false;
    if (cmd == DIM_POINTS && get(o, "b")) {
        one_dim(pair_row(o, q));
        return true;
    }
    V b = dim_motion(q, app.press_button == MK_LBUTTON ? app.press_keys : 0);
    if (cmd == DIM_ANGLE && get(o, "c")) {
        if (dist(pt(o, "c"), b) < .5)
            return true;
        if (!get(o, "a")) {
            keep_pick(o, "a", "cursor", b);
            redraw();
            status();
        } else
            one_dim(angle_row(o, b));
        return true;
    }
    if (get(o, "a")) {
        V a = pt(o, "a");
        if (dist(a, b) >= .5)
            dim_draw(a, b);
        return true;
    }
    setpt(o, "start", q);
    keep_pick(o, "press", "cursor", b);
    return false;
}
bool dim_draw(V a, V b) {
    int cmd = app.variant;
    Json *o = app.tool_options;
    if (!dim_tool(cmd))
        return false;
    V raw = get(o, "start") ? pt(o, "start") : a;
    bool click = (get(o, "start") ? dist(raw, app.mouse) : dist(a, b)) * fmax(.02, tool_zoom()) <= 6 &&
                 !get(o, "a") && !*app.typed;
    unset(o, "start");
    if (cmd == DIM_ANGLE) {
        Json *row = click ? NULL : edge_angle(raw, b);
        if (row)
            one_dim(row);
        else {
            keep_pick(o, "c", "press", a);
            if (!click)
                keep_pick(o, "a", "cursor", b);
            unset(o, "press");
            redraw();
            status();
        }
        return true;
    }
    if (click && (cmd == DIM_END || cmd == DIM_INTERIOR)) {
        if (cmd == DIM_END) {
            Json *w = nearest_wall(raw, 12 / fmax(tool_zoom(), .02), NULL);
            Json *row = dim_end_to_end(plan(), &app.faces, w, raw);
            if (row) {
                one_dim(row);
                return true;
            }
        } else {
            int i = room_at(&app.faces, raw);
            if (i >= 0) {
                Json *rows = node(ARRAY);
                for (int k = 0; k < 2; k++)
                    push(rows, room_span_dim(level_id(), &app.faces, i, raw, k ? v(0, 1) : v(1, 0)));
                clear_dimension();
                accept_rows(rows);
                return true;
            }
        }
    }
    if (click || cmd == DIM_POINTS) {
        if (!get(o, "a"))
            keep_pick(o, "a", "press", a);
        if (!click && dist(a, b) >= .5)
            keep_pick(o, "b", "cursor", b);
        unset(o, "press");
        status();
        redraw();
        return true;
    }
    if (cmd == DIM_TAPE) {
        char buf[320];
        tape_text(a, b, buf);
        setstr(o, "last", buf);
        clear_dimension();
        return true;
    }
    Json *rows = drawn_dimensions(cmd, a, b);
    clear_dimension();
    accept_rows(rows);
    return true;
}
bool dim_key(int key) {
    if (!dim_tool(app.variant) || app.drag || (key != VK_ESCAPE && key != VK_BACK))
        return false;
    Json *o = app.tool_options;
    const char *k = get(o, "b") ? "b" : get(o, "a") ? "a" : get(o, "c") ? "c" : NULL;
    if (!k)
        return false;
    unset(o, k);
    unset(o, "cursor");
    unset(o, "press");
    app.snap_active = false;
    redraw();
    status();
    return true;
}
Json *dim_preview(V q) {
    Json *o = app.tool_options;
    int cmd = app.variant;
    if (!dim_tool(cmd))
        return NULL;
    Json *rows = node(ARRAY);
    if (cmd == DIM_POINTS && get(o, "b"))
        push(rows, pair_row(o, q));
    else if (cmd == DIM_ANGLE && get(o, "a"))
        push(rows, angle_row(o, q));
    else if (cmd == DIM_ANGLE && app.drag == 1)
        push(rows, edge_angle(app.start, q));
    else if (app.drag == 1 || get(o, "a") || get(o, "c")) {
        V a = get(o, "a") ? pt(o, "a") : get(o, "c") ? pt(o, "c") : app.start;
        if (dist(a, q) > .5) {
            if (cmd != DIM_TAPE && cmd != DIM_POINTS && cmd != DIM_ANGLE) {
                drop(rows);
                return drawn_dimensions(cmd, a, q);
            }
            Json *d = push(rows, node(OBJECT));
            setpt(d, "a", a);
            setpt(d, "b", q);
            setstr(d, "kind", "aligned");
            setnum(d, "offset", 0);
        }
    }
    return rows;
}
static bool removable_dimension(Json *p, Json *o, const char *level, bool automatic) {
    if (!is(o, "levelId", level) || (automatic && !flag(o, "auto")))
        return false;
    const char *layer = object_layer(p, o, dim_layer(p, o));
    return !flag(get(p, "layerLocks"), layer) && (automatic || visible(p, layer, false));
}
bool can_remove_dimensions(bool automatic) {
    Json *p = plan(), *list = get(p, "dimensions");
    EACH (list, i)
        if (removable_dimension(p, at(list, i), level_id(), automatic))
            return true;
    return false;
}
int remove_dimensions(Json *p, const char *level, bool automatic) {
    Json *list = get(p, "dimensions");
    int n = 0;
    for (int i = count(list) - 1; i >= 0; i--) {
        Json *o = at(list, i);
        if (!removable_dimension(p, o, level, automatic))
            continue;
        clear_layer(p, o);
        remove_at(list, i);
        n++;
    }
    return n;
}
bool dim_command(int cmd) {
    if (dim_tool(cmd)) {
        start_variant(DIMENSION, cmd, node(OBJECT));
    } else if (cmd == DIM_AUTO_INSIDE || cmd == DIM_AUTO_ROOM) {
        Json *where = NULL;
        if (cmd == DIM_AUTO_ROOM) {
            where = node(ARRAY);
            for (int i = 0; i < app.faces.n; i++) {
                Room *r = app.faces.room + i;
                if (room_selected(i))
                    setstr(push(where, point(r->label)), "room", id(r->tag));
            }
            if (!count(where)) {
                int i = room_at(&app.faces, app.mouse);
                if (i < 0) {
                    drop(where);
                    notice(L"Select a room or point inside one first.");
                    return true;
                }
                Room *r = app.faces.room + i;
                setstr(push(where, point(r->label)), "room", id(r->tag));
            }
        }
        int n = auto_dimensions(plan(), level_id(), true, where);
        drop(where);
        if (n >= 0) {
            select_one(NULL);
            changed(true);
        } else
            notice(L"This floor is too complex for automatic dimensions.");
    } else if (cmd == DIM_DELETE_AUTO || cmd == DIM_DELETE_SHOWN) {
        if (!can_remove_dimensions(cmd == DIM_DELETE_AUTO))
            return true;
        if (cmd == DIM_DELETE_SHOWN &&
            native_prompt(app.main,
                          L"Delete the visible dimensions on this floor? Dimensions on hidden or locked layers "
                          L"will be kept.",
                          L"Delete Dimensions", MB_OKCANCEL | MB_ICONWARNING) != IDOK)
            return true;
        select_one(NULL);
        if (remove_dimensions(plan(), level_id(), cmd == DIM_DELETE_AUTO))
            changed(true);
        else
            update_ui();
    } else if (cmd == DIM_TEMP) {
        setbool(app.prefs, "temporaryDimensions", !option(app.prefs, "temporaryDimensions", true));
        preferences_save();
        update_ui();
        redraw();
    } else
        return dim_edit_command(cmd);
    return true;
}
