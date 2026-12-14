#include "exchange.h"

void field(Form *f, Json *o, const char *key, const wchar_t *label, int type) {
    if (f->n >= COUNT(f->fields))
        return;
    Field *v0 = &f->fields[f->n++];
    v0->o = o;
    v0->key = key;
    v0->label = label;
    v0->type = type;
}
bool ask(Form *form) {
    if (!form || !form->n)
        return false;
    Json *draft = node(OBJECT);
    Setting fields[COUNT(form->fields)];
    char keys[COUNT(form->fields)][16];
    for (int i = 0; i < form->n; i++) {
        Field *f = form->fields + i;
        snprintf(keys[i], sizeof keys[i], "value%d", i);
        fields[i] = (Setting){L"General", keys[i], f->label, f->type};
        Json *v0 = get(f->o, f->key);
        if (v0)
            put(draft, keys[i], copy(v0));
        f->edited = false;
    }
    Inspector ui = {form->title, draft, fields, form->n, form->owner};
    bool ok = inspect_settings(&ui);
    if (ok)
        for (int i = 0; i < form->n; i++) {
            Field *f = form->fields + i;
            Json *value = get(draft, keys[i]), *old = get(f->o, f->key);
            if (!value || (old && old->kind == value->kind &&
                           (value->kind == STRING ? SAME(str(value), str(old)) : old->number == value->number)))
                continue;
            f->edited = true;
            f->value = value->number;
            put(f->o, f->key, copy(value));
        }
    drop(draft);
    return ok;
}
static void properties(int command) {
    bool old = app.spec_edit;
    app.spec_edit = command == SPEC && app.sel != NULL;
    if (command == SPEC && selection_count() > 1)
        inspect_selection();
    else
        single_properties(command);
    app.spec_edit = old;
}
void single_properties(int command) {
    if (command == SPEC && app.sel && app.sel == living_label()) {
        const Setting fields[] = {{L"Label", "dx", L"Horizontal offset", DISTANCE},
                                  {L"Label", "dy", L"Vertical offset", DISTANCE}};
        Inspector ui = {L"Living Area Label", app.sel, fields, COUNT(fields), app.main};
        if (inspect_settings(&ui))
            changed(true);
        return;
    }
    if (command == SPEC && app.sel &&
        (solar_specification(app.sel) || walk_specification(app.sel) || camera_specification(app.sel) ||
         schedule_specification(app.sel) || dim_specification(app.sel) || note_spec(app.sel) ||
         cad_specification(app.sel) || plant_specification(app.sel) || site_specification(app.sel) ||
         mep_specification(app.sel) || electrical_specification(app.sel) || trim_specification(app.sel) ||
         corner_specification(app.sel) || fixture_specification(app.sel) || cabinet_specification(app.sel) ||
         custom_counter_spec(app.sel) || frame_specification(app.sel) || deck_specification(app.sel) ||
         stair_specification(app.sel) || wall_specification(app.sel) || opening_specification(app.sel) ||
         room_specification(app.sel, -1) || foundation_specification(app.sel) || roof_specification(app.sel) ||
         structure_spec(app.sel)))
        return;
    Form f = {0};
    Json *o = app.sel, *temp = node(OBJECT), *p = plan(), *s = settings(p);
    f.title = L"Object Specification";
    if (command == DEFAULTS) {
        f.title = L"Default Settings";
        field(&f, s, "exteriorWallThickness", L"Exterior wall", POSITIVE);
        field(&f, s, "interiorWallThickness", L"Interior wall", POSITIVE);
        field(&f, s, "ceilingHeight", L"Ceiling height", POSITIVE);
        field(&f, s, "floorThickness", L"Floor structure", POSITIVE);
        field(&f, get(s, "door"), "width", L"Door width", POSITIVE);
        field(&f, get(s, "door"), "height", L"Door height", POSITIVE);
        field(&f, get(s, "window"), "width", L"Window width", POSITIVE);
        field(&f, get(s, "window"), "height", L"Window height", POSITIVE);
    } else if (command == SAVE_CAMERA) {
        f.title = L"Save Camera";
        setstr(temp, "name", "Camera");
        field(&f, temp, "name", L"View name", LABEL);
    } else if (get(o, "wallId")) {
        f.title = L"Door / Window Specification";
        field(&f, o, "width", L"Width", POSITIVE);
        field(&f, o, "height", L"Height", POSITIVE);
        field(&f, o, "sill", L"Sill height", DISTANCE);
        field(&f, o, "offset", L"Center from start", POSITIVE);
    } else if (get(o, "a")) {
        if (get(o, "thickness")) {
            f.title = L"Wall Specification";
            field(&f, o, "thickness", L"Thickness", POSITIVE);
            field(&f, o, "height", L"Height", POSITIVE);
        }
        if (get(o, "depth")) {
            field(&f, o, "width", L"Width", POSITIVE);
            field(&f, o, "depth", L"Depth", POSITIVE);
        }
        setnum(temp, "length", length(vec(o)));
        field(&f, temp, "length", L"Length", POSITIVE);
        if (get(o, "offset"))
            field(&f, o, "offset", L"Offset", DISTANCE);
    } else if (get(o, "at")) {
        bool note = get(o, "text") != NULL;
        f.title = note ? L"Text Specification" : L"Room Specification";
        field(&f, o, note ? "text" : "name", note ? L"Text" : L"Room name", LABEL);
        if (note)
            field(&f, o, "size", L"Text size", POSITIVE);
    } else if (get(o, "x")) {
        field(&f, o, "label", L"Label", LABEL);
        field(&f, o, "width", L"Width", POSITIVE);
        if (get(o, "catalogId")) {
            field(&f, o, "depth", L"Depth", POSITIVE);
            field(&f, o, "height", L"Height", POSITIVE);
            field(&f, o, "elevation", L"Above floor", DISTANCE);
        } else if (is(o, "type", "ramp") || is(o, "type", "landing")) {
            f.title = is(o, "type", "ramp") ? L"Ramp Specification" : L"Landing Specification";
            field(&f, o, "length", L"Length", POSITIVE);
            setnum(temp, "rise", stair_layout(p, o, NULL, NULL).rise);
            field(&f, temp, "rise", L"Rise", POSITIVE);
        } else {
            f.title = L"Stair Specification";
            if (is(o, "type", "spiral"))
                field(&f, o, "treadAngle", L"Tread angle (degrees)", REAL_VALUE);
            else
                field(&f, o, "tread", L"Tread depth", POSITIVE);
            StairLayout stairs = stair_layout(p, o, NULL, NULL);
            setnum(temp, "risers", stairs.risers);
            setnum(temp, "rise", stairs.rise);
            field(&f, temp, "risers", L"Risers", REAL_VALUE);
            field(&f, temp, "rise", L"Rise", POSITIVE);
            if (!is(o, "type", "straight")) {
                setstr(temp, "turn", is(o, "turn", "left") ? "left" : "right");
                field(&f, temp, "turn", L"Turn (left or right)", LABEL);
                if (is(o, "type", "spiral") || is(o, "type", "curved"))
                    field(&f, o, "innerRadius", L"Inner radius", POSITIVE);
                else if (is(o, "type", "u"))
                    field(&f, o, "gap", L"Gap", DISTANCE);
                else
                    field(&f, o, "split", L"First flight risers", REAL_VALUE);
            }
        }
        setnum(temp, "angle", num(o, "rotation") * 180 / PI);
        field(&f, temp, "angle", L"Rotation (degrees)", REAL_VALUE);
        if (f.n <= 6) {
            field(&f, o, "x", L"X", DISTANCE);
            field(&f, o, "y", L"Y", DISTANCE);
        }
    } else if (o) {
        field(&f, o, "label", L"Label", LABEL);
        if (get(o, "r"))
            field(&f, o, "r", L"Radius", POSITIVE);
        if (get(o, "width"))
            field(&f, o, "width", L"Width", POSITIVE);
        if (get(o, "size"))
            field(&f, o, "size", L"Size", POSITIVE);
        if (get(o, "pitch"))
            field(&f, o, "pitch", L"Rise per 12 inches", REAL_VALUE);
    }
    if (!f.n || !ask(&f)) {
        drop(temp);
        return;
    }
    bool ok = true;
    if (command == SAVE_CAMERA) {
        Json *cam = create(p, "cameras", NULL);
        setstr(cam, "name", text(temp, "name"));
        capture_camera(cam);
    } else if (command == SPEC) {
        if (get(temp, "turn")) {
            const char *turn = text(temp, "turn");
            if (_stricmp(turn, "left") && _stricmp(turn, "right"))
                ok = false;
            else
                setstr(o, "turn", _stricmp(turn, "left") ? "right" : "left");
        }
        for (int i = 0; i < f.n; i++) {
            Field *a = &f.fields[i];
            if (a->o == temp && a->edited && (SAME(a->key, "rise") || SAME(a->key, "risers")))
                setnum(o, a->key, a->value);
        }
        if (get(o, "risers") && num(o, "risers") != stair_layout(p, o, NULL, NULL).risers)
            ok = false;
        if (get(o, "wallId"))
            ok = place_opening(p, host(p, o), o, num(o, "offset"));
        if (get(temp, "length")) {
            V end = along(o, num(temp, "length"));
            if (get(o, "thickness"))
                ok = move_wall(p, o, pt(o, "a"), end);
            else
                setpt(o, "b", end);
        }
        if (get(temp, "angle"))
            setnum(o, "rotation", num(temp, "angle") * PI / 180);
        if (get(o, "risers") &&
            (num(o, "risers") < 2 || num(o, "risers") > 512 || floor(num(o, "risers")) != num(o, "risers")))
            ok = false;
    }
    drop(temp);
    changed(ok);
}

bool translate(Json *o, V delta, int handle, V dest) {
    if (o && o == living_label()) {
        setnum(o, "dx", num(o, "dx") + delta.x);
        setnum(o, "dy", num(o, "dy") + delta.y);
        return true;
    }
    if (get(o, "position") && get(o, "target"))
        return camera_drag(o, handle, sub(dest, delta), dest, app.drag_shift, false);
    if (get(o, "from") && get(o, "to") && SAME(entity_group(plan(), o), "wires"))
        return wire_bend(plan(), o, dest);
    if (get(o, "a") && get(o, "offset") && SAME(entity_group(plan(), o), "dimensions"))
        return dim_drag(o, handle, delta, dest, false);
    if (handle >= 100)
        return edit_ring_vertex(o, handle, dest);
    if (!o)
        return false;
    if (o == app.preview_member) {
        if (!selected(o) || !resolve_frame_edit())
            return false;
        o = app.sel;
    }
    V first, end;
    if (frame_endpoints(o, &first, &end)) {
        if (!handle) {
            frame_set_ends(o, add(first, delta), add(end, delta));
            return true;
        }
        Timber m;
        if (!read_timber(plan(), o, &m))
            return false;
        V3 *pt0 = handle == 1 ? &m.a : &m.b;
        pt0->x = dest.x;
        pt0->z = dest.y;
        if (timber_length(&m) < 1)
            return false;
        change_member_axis(&m);
        return write_timber(plan(), &m, o) != NULL;
    }
    if (get(o, "a")) {
        V a = pt(o, "a"), b = pt(o, "b");
        if (handle == 1)
            a = dest;
        else if (handle == 2)
            b = dest;
        else {
            a = add(a, delta);
            b = add(b, delta);
        }
        if (get(o, "depth") && get(o, "up") && handle) {
            if (dist(a, b) < 1)
                return false;
            V n = perp(unit(sub(b, a)));
            setpt(o, "up", dot(pt(o, "up"), perp(vec(o))) < 0 ? mul(n, -1) : n);
        }
        if (get(o, "n") && get(o, "top")) {
            if (dist(a, b) < 1)
                return false;
            double side = cross(vec(o), pt(o, "n")) < 0 ? -1 : 1;
            setpt(o, "n", mul(perp(unit(sub(b, a))), side));
            setpt(o, "a", a);
            setpt(o, "b", b);
            unset(o, "wallId");
            return true;
        }
        if (get(o, "thickness"))
            return move_wall(plan(), o, a, b);
        Json *mid = get(o, "mid");
        if (!handle)
            EACH (mid, i)
                setxy(at(mid, i), add(xy(at(mid, i)), delta));
        setpt(o, "a", a);
        setpt(o, "b", b);
        return true;
    }
    if (get(o, "at") && get(o, "wallId")) {
        unset(o, "wallId");
        translate_body(o, delta);
        return true;
    }
    if (get(o, "wallId")) {
        Json *w = host(plan(), o);
        if (get(o, "s0") && w) {
            if (flag(o, "full"))
                return true;
            double x =
                clamp(dot(delta, unit(vec(w))), fmin(0, -num(o, "s0")), fmax(0, length(vec(w)) - num(o, "s1")));
            setnum(o, "s0", num(o, "s0") + x);
            setnum(o, "s1", num(o, "s1") + x);
            return true;
        }
        if (!w)
            return false;
        double span_a, span_b, pos = num(o, "offset");
        wall_stretch(plan(), w, pos, &span_a, &span_b);
        return place_opening(plan(), w, o, clamp(pos + dot(delta, unit(vec(w))), span_a + 1e-6, span_b - 1e-6));
    }
    if (automatic_room(o) && (delta.x || delta.y)) {
        o = stored_room(room_index(o));
        if (!o)
            return false;
    }
    if (get(o, "at") && find_id(get(plan(), "roomTags"), id(o)) == o) {
        move_room_label(o, o, delta);
        return true;
    }
    if (get(o, "baseA") && get(o, "outline")) {
        mark_plane(plan(), o);
        transform_roof_children(o, (Transform){.delta = delta});
    }
    translate_body(o, delta);
    return true;
}
bool selected(Json *o) {
    if (!o)
        return false;
    for (int i = 0; i < selection_count(); i++)
        if (selected_at(i) == o)
            return true;
    return false;
}
bool toggle_selection(Json *o) {
    app.context_selection = false;
    app.dim_extensions = false;
    if (!o)
        return false;
    if (!app.sel) {
        select_one(o);
        return true;
    }
    if (o == app.sel) {
        app.sel = app.others_count ? app.others[--app.others_count] : NULL;
        return true;
    }
    for (int i = 0; i < app.others_count; i++)
        if (app.others[i] == o) {
            app.others[i] = app.others[--app.others_count];
            return true;
        }
    if (app.others_count == COUNT(app.others))
        return false;
    app.others[app.others_count++] = o;
    return true;
}
static bool move_selection(V delta, bool turn) {
    Bounds b = selection_bounds();
    return b.valid && transform_selection(delta, turn ? PI / 2 : 0, mul(add(b.lo, b.hi), .5), false);
}
void edit_command(int command) {
    if ((command == DELETE_ITEM || command == CUT) && count(get(plan(), "layerLocks"))) {
        Json *keep = protected_hosts();
        bool blocked = false;
        for (int i = 0; i < selection_count(); i++) {
            Json *obj = selected_at(i);
            if (item_locked(obj) || flag(keep, id(obj))) {
                blocked = true;
                break;
            }
        }
        drop(keep);
        if (blocked) {
            status();
            return;
        }
    }
    if ((command == DELETE_ITEM || command == CUT) && !resolve_frame_edit()) {
        changed(false);
        return;
    }
    Json *o = app.sel, *p = plan();
    bool ok = true;
    switch (command) {
    case CAD_TERRAIN: {
        Json *pts = get(o, "pts");
        if (selection_count() != 1 || !flag(o, "closed") || !is(o, "kind", "polyline") || count(pts) < 3 ||
            count(pts) > 256) {
            notice(L"Select one closed CAD polyline with 3 to 256 corners.");
            return;
        }
        put(terrain_edit(), "perimeter", copy(pts));
        break;
    }
    case CAD_WALLS:
        if (!convert_cad_walls())
            return;
        break;
    case SITE_BUILD: {
        show_site();
        Json *t = terrain_edit();
        fit_terrain(p);
        terrain_rebuild(&app.doc);
        set_tool(SELECT_TOOL);
        select_one(t);
        break;
    }
    case SITE_CLEAR:
        if (!get(p, "terrain") || item_locked(get(p, "terrain")) || flag(get(p, "terrain"), "cleared"))
            return;
        setbool(get(p, "terrain"), "cleared", true);
        break;
    case SITE_SETUP:
        if (!get(p, "terrain") || item_locked(get(p, "terrain")))
            return;
        show_site();
        set_tool(SELECT_TOOL);
        select_one(get(p, "terrain"));
        update_ui();
        redraw();
        if (!terrain_settings())
            return;
        break;
    case SITE_UNDO_POINT: {
        Json *a = get(get(p, "terrain"), "points");
        if (!count(a))
            return;
        remove_at(a, count(a) - 1);
        break;
    }
    case SPEC:
    case DEFAULTS:
    case SAVE_CAMERA:
        properties(command);
        return;
    case SELECT_ALL:
        set_tool(SELECT_TOOL);
        select_region(v(-1e8, -1e8), v(1e8, 1e8));
        return;
    case CUT:
    case COPY_ITEM:
        if (!can_copy_items(command))
            return;
        if (!copy_selection(command == CUT))
            return;
        if (command == COPY_ITEM) {
            update_ui();
            return;
        }
        erase_selection();
        break;
    case PASTE:
        if (app.clipboard) {
            if (app.view != PLAN_VIEW)
                show_view(PLAN_VIEW);
            edit_mode(POSITION_PASTE);
        }
        return;
    case DELETE_ITEM:
        if (!o)
            return;
        if (selected(get(p, "foundation"))) {
            delete_foundation(true);
            return;
        }
        erase_selection();
        break;
    case ROTATE_ITEM:
        if (!can_rotate_items())
            return;
        ok = move_selection(v(0, 0), true);
        break;
    case MIRROR:
        if (!get(o, "catalogId"))
            return;
        setbool(o, "mirrored", !flag(o, "mirrored"));
        break;
    case REVERSE_WALL:
    case ROOM_BOUNDARY:
    case HINGE:
    case SWING: {
        const char *key = command == REVERSE_WALL    ? "reverseLayers"
                          : command == ROOM_BOUNDARY ? "noRoomDef"
                          : command == HINGE         ? "hingeAtB"
                                                     : "swingRight";
        bool wall = command == REVERSE_WALL || command == ROOM_BOUNDARY, edited = false;
        for (int i = 0; i < selection_count(); i++) {
            Json *target = selected_at(i);
            if (item_locked(target))
                continue;
            if (wall ? (!get(target, "a") || !get(target, "thickness") || get(target, "n"))
                     : !is(target, "kind", "door"))
                continue;
            if (command == REVERSE_WALL && !has_wall_layers(p, target))
                continue;
            if (wall)
                setbool(target, key, !flag(target, key));
            else
                flip_opening(target, key, true);
            edited = true;
        }
        if (!edited)
            return;
        break;
    }
    case REMOVE_LEVEL:
        if (!can_delete_level(p, floor_data()))
            return;
        if (is(get(p, "foundation"), "levelId", level_id())) {
            delete_foundation(false);
            return;
        }
        if (native_prompt(app.main, L"Delete this floor and the items on it?", L"Delete Current Floor",
                          MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2) != IDYES)
            return;
        ok = delete_level(p, app.level);
        select_one(NULL);
        break;
    case SWAP_UP:
    case SWAP_DOWN: {
        int next = app.level + (command == SWAP_UP ? 1 : -1);
        if (!can_exchange_levels(p, app.level, next))
            return;
        ok = exchange_levels(p, app.level, next);
        if (ok)
            app.level = next;
        select_one(NULL);
        break;
    }
    case AUTO_DIM:
        select_one(NULL);
        ok = auto_dimensions(p, level_id(), false, NULL) >= 0;
        break;
    default:
        if (command >= LAYER_SETS && command < RECENT_PLAN) {
            Json *set = at(get(p, "layerSets"), command - LAYER_SETS);
            if (!set)
                return;
            setstr(p, "activeLayerSet", id(set));
            select_one(NULL);
        } else if (command >= WALL_TYPES && command < LAYER_SETS) {
            for (int i = 0; i < selection_count(); i++)
                if (get(selected_at(i), "thickness"))
                    ok &= apply_wall_type(p, selected_at(i), at(get(p, "wallTypes"), command - WALL_TYPES));
        } else if (command >= ROOM_TYPES && command < WALL_TYPES) {
            Json *types = room_types(), *type = at(types, command - ROOM_TYPES);
            if (!type) {
                drop(types);
                return;
            }
            if (!o || find_id(get(p, "roomTags"), id(o)) != o)
                o = stored_room(automatic_room(o) ? room_index(o) : room_at(&app.faces, app.mouse));
            if (!o) {
                drop(types);
                return;
            }
            assign_room_type(o, id(type));
            select_one(o);
            drop(types);
        } else if (command >= UNITS_MENU && command < UNITS_MENU + 5)
            setstr(get(settings(p), "unitDisplay"), "units", unit_names[command - UNITS_MENU]);
        else if (command >= VK_LEFT && command <= VK_DOWN) {
            double step =
                keydown(VK_SHIFT)
                    ? clamp(number(app.prefs, "displayGrid", units(p) >= MM ? 1000 / 25.4 : 48), .01, 12000)
                    : clamp(number(app.prefs, "grid", units(p) >= MM ? 10 / 25.4 : 1), .001, 12000);
            V delta = v(command == VK_LEFT    ? -step
                        : command == VK_RIGHT ? step
                                              : 0,
                        command == VK_UP     ? -step
                        : command == VK_DOWN ? step
                                             : 0);
            if (!o) {
                remember_zoom();
                app.center = add(app.center, mul(unit(delta), clamp(number(app.prefs, "scrollDistance",
                                                                           units(p) >= MM ? 300. / 25.4 : 12),
                                                                    .001, 12000)));
                redraw();
                return;
            }
            if (selection_count() == 1 && o == get(p, "foundation"))
                return;
            if (app.view != PLAN_VIEW) {
                delta = model_nudge(command, keydown(VK_SHIFT));
                if (length(delta) < 1e-6)
                    return;
            }
            ok = selection_count() > 1 ? move_selection(delta, false) : translate(o, delta, 0, v(0, 0));
        } else
            return;
    }
    changed(ok);
}
/* Keep only geometry near the cursor. Copy its coordinates because block
   members are temporary and may be gone when a later shape crosses them. */
typedef struct {
    V a, b;
    double radius, sweep;
} SnapPiece;
typedef struct {
    V input, best, dir;
    double precision, radius;
    int priority, kind;
    bool ray, objects, intersections, constrained;
    SnapPiece pieces[160];
    int n;
} Snap;
static bool crossing(V a, V axis, V p, V end, double *along0, V *q) {
    V segment = sub(end, p), delta = sub(p, a);
    double det = cross(axis, segment);
    if (fabs(det) < 1e-8)
        return false;
    double t = cross(delta, axis) / det;
    if (t < -1e-7 || t > 1 + 1e-7)
        return false;
    *along0 = cross(delta, segment) / det;
    *q = add(a, mul(axis, *along0));
    return *along0 > 1e-6;
}
static void snap_to(Snap *s, V p, int priority, bool join, int kind) {
    if (s->priority < priority)
        return;
    double delta = dist(p, s->input);
    if (!join && (!s->objects || delta >= s->radius))
        return;
    if (s->ray && !join) {
        V d = sub(p, app.start);
        if (dot(s->dir, d) <= 0 || fabs(cross(s->dir, d)) > 1.0 / 16)
            return;
    }
    if (s->priority == priority) {
        if (delta >= s->precision)
            return;
        if (priority == 1 && delta > s->precision - 2.5 / tool_zoom() &&
            (kind == SNAP_MID || kind == SNAP_QUAD) &&
            (s->kind == SNAP_END || s->kind == SNAP_CENTER || s->kind == SNAP_CROSS))
            return;
    }
    s->best = p;
    s->kind = kind;
    s->priority = priority;
    s->precision = delta;
}
static void snap_candidate(Snap *s, V p, int priority, bool join) {
    snap_to(s, p, priority, join, SNAP_END);
}
static bool within_arc(SnapPiece p, V hit) {
    if (fabs(p.sweep) >= 2 * PI - 1e-9)
        return true;
    V u = sub(p.b, p.a), w = sub(hit, p.a);
    double ang = atan2(cross(u, w), dot(u, w));
    if (ang * p.sweep < 0 && fabs(ang) > 1e-9)
        ang += p.sweep > 0 ? 2 * PI : -2 * PI;
    return fabs(ang) <= fabs(p.sweep) + 1e-8;
}
static void snap_crossings(Snap *s, SnapPiece p, SnapPiece other) {
    if (!p.radius && !other.radius) {
        double t;
        V hit;
        if (crossing(p.a, sub(p.b, p.a), other.a, other.b, &t, &hit) && t <= 1 + 1e-8)
            snap_to(s, hit, 1, false, SNAP_CROSS);
        return;
    }
    if (!p.radius) {
        SnapPiece tmp = p;
        p = other;
        other = tmp;
    }
    V mid, normal;
    if (other.radius) {
        double d = dist(other.a, p.a);
        if (d < 1e-8 || d > p.radius + other.radius + 1e-8 || d < fabs(p.radius - other.radius) - 1e-8)
            return;
        V u = mul(sub(other.a, p.a), 1 / d);
        double t = ((p.radius - other.radius) * (p.radius + other.radius) + d * d) / (2 * d);
        mid = add(p.a, mul(u, t));
        normal = mul(perp(u), sqrt(fmax(0, p.radius * p.radius - t * t)));
    } else {
        V ab = sub(other.b, other.a);
        double L = length(ab);
        if (L < 1e-8)
            return;
        V u = mul(ab, 1 / L);
        mid = add(other.a, mul(u, dot(sub(p.a, other.a), u)));
        double d = dist(p.a, mid);
        if (d > p.radius + 1e-8)
            return;
        normal = mul(u, sqrt(fmax(0, (p.radius - d) * (p.radius + d))));
    }
    for (int k = 0; k < 2; k++) {
        V x = k ? sub(mid, normal) : add(mid, normal);
        if (within_arc(p, x) &&
            (other.radius ? within_arc(other, x) : dist(x, closest(x, other.a, other.b)) < 1e-6))
            snap_to(s, x, 1, false, SNAP_CROSS);
        if (length(normal) < 1e-8)
            break;
    }
}
static void near_piece(Snap *s, SnapPiece p, int limit) {
    if (!s->intersections)
        return;
    for (int i = 0; i < limit; i++)
        snap_crossings(s, p, s->pieces[i]);
    if (s->n < COUNT(s->pieces))
        s->pieces[s->n++] = p;
}
static void snap_segment(Snap *s, V a, V b, double join, bool drawing) {
    if (dist(a, b) < 1e-7)
        return;
    bool wall = join > 0;
    for (int i = 0; i < 2; i++) {
        V p = i ? b : a;
        if (wall && drawing && dist(p, app.start) < 1e-6)
            continue;
        bool near_end = wall && dist(p, s->input) <= join;
        if (near_end || option(app.prefs, "ends", true))
            snap_candidate(s, p, wall ? 0 : 1, near_end);
    }
    V nearest = closest(s->input, a, b);
    double distance = dist(nearest, s->input);
    if (distance > fmax(join, s->radius))
        return;
    bool meet = wall && distance <= join;
    if (s->objects) {
        if (option(app.prefs, "midpoints", true))
            snap_to(s, mul(add(a, b), .5), 1, false, SNAP_MID);
        if (drawing && option(app.prefs, "perpendicular", true)) {
            V ab = sub(b, a);
            double t = dot(sub(app.start, a), ab) / dot(ab, ab);
            V q = add(a, mul(ab, t));
            if (t >= 0 && t <= 1 && dist(app.start, q) >= .5)
                snap_to(s, q, 2, false, SNAP_PERP);
        }
        near_piece(s, (SnapPiece){a, b}, s->n);
    }
    if (!meet && !option(app.prefs, "nearest", true))
        return;
    if (s->ray || s->constrained || (meet && drawing)) {
        double t;
        V p;
        if (crossing(app.start, s->dir, a, b, &t, &p))
            snap_to(s, p, 3, meet, wall ? SNAP_CROSS : SNAP_NEAR);
    } else
        snap_to(s, nearest, 3, meet, wall ? SNAP_CROSS : SNAP_NEAR);
}
static void snap_curve_segments(Snap *s, CadPath g, int prior, bool nearest, bool perpendicular) {
    for (int j = g.closed ? 0 : 1; j < g.n; j++) {
        V x = g.p[(j + g.n - 1) % g.n], y = g.p[j], q = closest(s->input, x, y);
        if (dist(s->input, q) > s->radius)
            continue;
        if (nearest)
            snap_to(s, q, 3, false, SNAP_NEAR);
        if (perpendicular) {
            V u = sub(y, x);
            double t = dot(sub(app.start, x), u) / fmax(1e-10, dot(u, u));
            V foot = add(x, mul(u, t));
            if (t >= 0 && t <= 1 && dist(foot, app.start) >= .5)
                snap_to(s, foot, 2, false, SNAP_PERP);
        }
        near_piece(s, (SnapPiece){x, y}, prior);
    }
    free(g.p);
}
static void snap_stretched(Snap *s, Json *b, Json *part, bool drawing) {
    CadPath g = cad_path(part, 192);
    if (!g.n) {
        free(g.p);
        return;
    }
    for (int j = 0; j < g.n; j++)
        g.p[j] = block_point(b, g.p[j]);
    Json *pts = get(part, "pts");
    V c = xy(at(pts, 0));
    if (is(part, "kind", "arc")) {
        if (option(app.prefs, "ends", true)) {
            snap_candidate(s, g.p[0], 1, false);
            snap_candidate(s, g.p[g.n - 1], 1, false);
        }
        double sweep;
        V a = c;
        if (arc_geometry(a, xy(at(pts, 1)), xy(at(pts, 2)), &c, &sweep)) {
            if (option(app.prefs, "midpoints", true))
                snap_to(s, block_point(b, add(c, rotate(sub(a, c), sweep * .5))), 1, false, SNAP_MID);
            if (option(app.prefs, "centers", true))
                snap_to(s, block_point(b, c), 1, false, SNAP_CENTER);
        }
    } else {
        if (option(app.prefs, "centers", true))
            snap_to(s, block_point(b, c), 1, false, SNAP_CENTER);
        if (option(app.prefs, "quadrants", true))
            for (int j = 0; j < 4; j++) {
                V r = rotate(v(num(part, j % 2 ? "ry" : "rx"), 0), num(part, "rot") + j * PI * .5);
                snap_to(s, block_point(b, add(c, r)), 1, false, SNAP_QUAD);
            }
    }
    snap_curve_segments(s, g, s->n, option(app.prefs, "nearest", true),
                        drawing && option(app.prefs, "perpendicular", true));
}
static void snap_cad(Snap *s, Json *o, bool drawing, bool curves) {
    Json *pts = get(o, "pts");
    int n = count(pts);
    if (!n)
        return;
    bool arc = is(o, "kind", "arc"), circle = is(o, "kind", "circle"), ellipse = is(o, "kind", "ellipse"),
         spline = is(o, "kind", "spline");
    if ((arc || circle || ellipse || spline) != curves)
        return;
    V a = xy(at(pts, 0)), b = xy(at(pts, n - 1));
    bool nearest = option(app.prefs, "nearest", true),
         perpendicular = drawing && option(app.prefs, "perpendicular", true);
    if (!curves) {
        if (n == 1)
            snap_candidate(s, a, 1, false);
        if (n == 2 && flag(o, "infinite") && dist(a, b) > 1e-6) {
            V u = unit(sub(b, a)), p = add(a, mul(u, dot(sub(s->input, a), u)));
            if (nearest)
                snap_to(s, p, 3, false, SNAP_NEAR);
            V foot = add(a, mul(u, dot(sub(app.start, a), u)));
            if (perpendicular && dist(app.start, foot) >= .5)
                snap_to(s, foot, 2, false, SNAP_PERP);
            if (dist(s->input, p) < s->radius && dist(s->input, closest(s->input, a, b)) >= s->radius) {
                V span = mul(u, s->radius * 2);
                near_piece(s, (SnapPiece){sub(p, span), add(p, span)}, s->n);
            }
        }
        for (int j = flag(o, "closed") ? 0 : 1; j < n; j++)
            snap_segment(s, xy(at(pts, (j + n - 1) % n)), xy(at(pts, j)), 0, drawing);
        return;
    }
    bool ends = option(app.prefs, "ends", true);
    V c = a;
    double sw = 2 * PI;
    if (arc) {
        if (ends) {
            snap_candidate(s, a, 1, false);
            snap_candidate(s, b, 1, false);
        }
        if (n != 3 || !arc_geometry(a, xy(at(pts, 1)), b, &c, &sw))
            return;
        if (option(app.prefs, "midpoints", true))
            snap_to(s, add(c, rotate(sub(a, c), sw * .5)), 1, false, SNAP_MID);
    }
    if (!spline) {
        if (option(app.prefs, "centers", true))
            snap_to(s, c, 1, false, SNAP_CENTER);
        double rx = arc ? dist(a, c) : number(o, "rx", num(o, "r")), ry = number(o, "ry", rx);
        double d = dist(s->input, c);
        if (d > fmax(rx, ry) + s->radius || d < fmin(rx, ry) - s->radius || rx <= 0 || ry <= 0)
            return;
        if (!arc && option(app.prefs, "quadrants", true))
            for (int i = 0; i < 4; i++)
                snap_to(s, add(c, rotate(v(i % 2 ? ry : rx, 0), num(o, "rot") + i * PI / 2)), 1, false,
                        SNAP_QUAD);
        if (arc || circle) {
            SnapPiece piece = {c, a, rx, sw};
            for (int k = 0; k < 2; k++) {
                if (k ? !perpendicular : !nearest)
                    continue;
                V radial = sub(k ? app.start : s->input, c);
                if (length(radial) < 1e-8)
                    continue;
                V u = mul(unit(radial), rx);
                V q = add(c, u);
                if (k && !within_arc(piece, q))
                    q = sub(c, u);
                if (within_arc(piece, q) && (!k || dist(q, app.start) >= .5))
                    snap_to(s, q, k ? 2 : 3, false, k ? SNAP_PERP : SNAP_NEAR);
            }
            near_piece(s, piece, s->n);
            return;
        }
    } else if (ends)
        EACH (pts, i)
            snap_candidate(s, xy(at(pts, i)), 1, false);
    int prior = s->n;
    if (ellipse && !flag(o, "oval") && s->intersections)
        for (int j = 0; j < prior; j++) {
            SnapPiece p = s->pieces[j];
            if (p.radius)
                continue;
            V hits[2];
            int m = cad_line_hits(o, p.a, p.b, false, hits, COUNT(hits));
            for (int k = 0; k < m; k++)
                snap_to(s, hits[k], 1, false, SNAP_CROSS);
        }
    snap_curve_segments(s, cad_path(o, 128), prior, nearest, perpendicular);
}
typedef struct {
    Snap *snap;
    int left;
    bool centers;
} ImportSnap;
static bool snap_import(void *ctx, const ImportElement *e) {
    ImportSnap *a = ctx;
    if (e->kind == IMPORT_PATH && !e->fill && !e->hatch) {
        for (int i = 0; i < e->n && a->left; i++, a->left--)
            snap_candidate(a->snap, e->points[i], 1, false);
    } else if (e->kind == IMPORT_POINT) {
        snap_candidate(a->snap, e->anchor, 1, false);
        a->left--;
    } else if (e->kind == IMPORT_CIRCLE || e->kind == IMPORT_ARC) {
        if (a->centers) {
            snap_to(a->snap, e->anchor, 1, false, SNAP_CENTER);
            a->left--;
        }
        if (e->kind == IMPORT_ARC)
            for (int i = 0; i < 2 && a->left; i++, a->left--)
                snap_candidate(a->snap, add(e->anchor, rotate(v(e->radius, 0), e->angle + i * e->sweep)), 1,
                               false);
    }
    return a->left > 0;
}
static void snap_drawing(Snap *s, bool drawing) {
    Json *imports = get(plan(), "cadImports");
    ImportSnap src = {s, IMPORT_SNAP_LIMIT, option(app.prefs, "centers", true)};
    int budget = IMPORT_DRAW_LIMIT;
    EACH (imports, i) {
        Json *o = at(imports, i);
        if (!here(o) || (app.tool == SELECT_TOOL && selected(o)))
            continue;
        if (!visit_import(plan(), o, true, &budget, snap_import, &src))
            break;
    }
    Json *shapes = get(plan(), "cadShapes"), *blocks = get(plan(), "cadBlocks");
    for (int pass = 0; pass < 2; pass++) {
        EACH (shapes, i) {
            Json *o = at(shapes, i);
            if (!here(o) || (app.tool == SELECT_TOOL && selected(o)))
                continue;
            if (object_visible(plan(), o, group_layer("cadShapes", o), false))
                snap_cad(s, o, drawing, pass > 0);
        }
    }
    EACH (blocks, i) {
        Json *b = at(blocks, i);
        if (!here(b) || (app.tool == SELECT_TOOL && selected(b)) ||
            !object_visible(plan(), b, default_layer(b), false))
            continue;
        if (option(app.prefs, "centers", true))
            snap_to(s, pt(b, "at"), 1, false, SNAP_CENTER);
        Json *def = find_id(get(plan(), "cadBlockDefs"), text(b, "def"));
        Json *shapes0 = get(def, "shapes"), *texts = get(def, "texts");
        for (int pass = 0; pass < 2; pass++)
            EACH (shapes0, j) {
                Json *part = at(shapes0, j);
                bool curve = is(part, "kind", "arc") || is(part, "kind", "circle") ||
                             is(part, "kind", "ellipse") || is(part, "kind", "spline");
                if (curve != (pass != 0))
                    continue;
                if (stretched_curve(b, part))
                    snap_stretched(s, b, part, drawing);
                else {
                    Json *o = cad_place_shape(b, part);
                    snap_cad(s, o, drawing, pass > 0);
                    drop(o);
                }
            }
        EACH (texts, j)
            snap_candidate(s, block_point(b, pt(at(texts, j), "at")), 1, false);
    }
}
static void snap_ring(Snap *s, const V *vertices, int n, bool drawing) {
    for (int j = 0; j < n; j++)
        snap_segment(s, vertices[j], vertices[(j + 1) % n], 0, drawing);
}
static void snap_features(Snap *s, bool drawing) {
    const char *sets[] = {"objects", "openings", "dimensions",  "annotations",  "mepRuns", "slabs",
                          "decks",   "stairs",   "countertops", "backsplashes", "beams",   "framingLines"};
    Json *p = plan();
    for (int k = 0; k < COUNT(sets); k++) {
        const char *group = sets[k];
        Json *arr = get(p, group);
        EACH (arr, i) {
            Json *o = at(arr, i);
            Json *wall = SAME(group, "openings") ? host(p, o) : NULL;
            if (!here(wall ? wall : o) || (app.tool == SELECT_TOOL && (selected(o) || selected(wall))))
                continue;
            if (!object_visible(p, o, group_layer(group, o), false))
                continue;
            if (SAME(group, "stairs")) {
                StairLayout flight = stair_layout(p, o, NULL, NULL);
                if (!flight.box.valid)
                    continue;
                snap_segment(s, flight.bottom[0], flight.bottom[1], 0, drawing);
                snap_segment(s, flight.top[0], flight.top[1], 0, drawing);
                if (is(o, "type", "landing"))
                    for (int side = 0; side < 2; side++)
                        snap_segment(s, flight.bottom[side], flight.top[side], 0, drawing);
                continue;
            }
            if (SAME(group, "framingLines") && is(o, "kind", "reference-marker")) {
                if (option(app.prefs, "ends", true))
                    snap_candidate(s, pt(o, "a"), 1, false);
                continue;
            }
            if (SAME(group, "objects") && cabinet_type(o)) {
                Footprint outline0 = cabinet_outline(cabinet(p, o), false);
                snap_ring(s, outline0.pt, outline0.n, drawing);
                if (option(app.prefs, "centers", true))
                    snap_to(s, xy(o), 1, false, SNAP_CENTER);
                continue;
            }
            Json *pts = get(o, "pts");
            if (!pts)
                pts = get(o, "points");
            int n = count(pts);
            if (n == 1) {
                if (option(app.prefs, "centers", true))
                    snap_to(s, xy(at(pts, 0)), 1, false, SNAP_CENTER);
            } else if (n > 1) {
                for (int j = 1; j < n; j++)
                    snap_segment(s, xy(at(pts, j - 1)), xy(at(pts, j)), 0, drawing);
                if (flag(o, "closed") || SAME(group, "slabs") || SAME(group, "decks") ||
                    SAME(group, "countertops"))
                    snap_segment(s, xy(at(pts, n - 1)), xy(at(pts, 0)), 0, drawing);
            } else if (get(o, "a") && get(o, "b"))
                snap_segment(s, pt(o, "a"), pt(o, "b"), 0, drawing);
            else if (get(o, "x") || wall) {
                V center = wall ? along(wall, num(o, "offset")) : xy(o), corners[4];
                if (option(app.prefs, "centers", true))
                    snap_to(s, center, 1, false, SNAP_CENTER);
                footprint(center, wall ? atan2(vec(wall).y, vec(wall).x) : num(o, "rotation"), num(o, "width"),
                          wall ? num(wall, "thickness") : num(o, "depth"), corners);
                snap_ring(s, corners, 4, drawing);
            } else if (get(o, "at"))
                snap_candidate(s, pt(o, "at"), 1, false);
        }
    }
}
static bool drawing_wall(void) {
    return app.tool >= EXTERIOR && app.tool <= FOUNDATION;
}
V snap_position(V p, bool drawing, bool ctrl, bool suspend, bool shift) {
    app.snap_active = false;
    app.snap_kind = SNAP_END;
    bool editing = app.tool == SELECT_TOOL && (app.handle == 1 || app.handle == 2) &&
                   get(app.sel, "thickness") && get(app.sel, "a");
    bool wall = drawing_wall() || editing;
    // Free drawing releases grid and angle constraints, but walls still join.
    if (ctrl && !wall)
        return p;
    if (!ctrl && !suspend && option(app.prefs, "objectSnaps", true) &&
        (app.variant == ROOF_PLANE || app.variant == CEILING_PLANE ||
         (app.tool == SELECT_TOOL && app.handle >= 100 && get(app.sel, "outline") && get(app.sel, "baseA")))) {
        V edge;
        if (plane_snap(p, app.variant == CEILING_PLANE, &edge)) {
            app.snapped = edge;
            app.snap_active = option(app.prefs, "showSnap", true);
            return edge;
        }
    }
    bool grid_on = !ctrl && option(app.prefs, "gridSnaps", true);
    double grid = clamp(number(app.prefs, "grid", units(plan()) >= MM ? 10 / 25.4 : 1), .001, 12000);
    bool angled = drawing && !ctrl && option(app.prefs, "angleSnaps", true) &&
                  (site_sketch() || app.variant == CAD_STRETCH ||
                   (app.tool != ROOM && app.tool != RECT_TOOL && app.tool != PATIO && app.tool != DECK &&
                    app.tool != SITE_BOUNDARY && app.tool != CIRCLE_TOOL));
    V q = grid_on ? mul(v(round(p.x / grid), round(p.y / grid)), grid) : p;
    if (app.variant == DORMER || app.variant == FLOAT_DORMER || app.variant == SKY_LIGHT ||
        app.variant == ROOF_HOLE)
        return q;
    V d = sub(p, app.start), axis = unit(d);
    if (angled) {
        double step = (shift ? 45 : clamp(number(app.prefs, "angleStep", 15), .01, 180)) * PI / 180;
        axis = rotate(v(1, 0), round(atan2(d.y, d.x) / step) * step);
        double len = length(d);
        q = add(app.start, mul(axis, grid_on ? round(len / grid) * grid : len));
        if (fabs(q.x - round(q.x)) < 1e-6)
            q.x = round(q.x);
        if (fabs(q.y - round(q.y)) < 1e-6)
            q.y = round(q.y);
    }
    Snap s = {.input = p,
              .best = q,
              .dir = axis,
              .priority = 4,
              .intersections = option(app.prefs, "intersections", true),
              .radius = clamp(number(app.prefs, "snapRadius", 12), 1, 80) / fmax(.002, tool_zoom()),
              .ray = wall && angled,
              .constrained = angled && dim_tool(app.variant),
              .objects = !ctrl && !suspend && option(app.prefs, "objectSnaps", true)};
    if (app.variant >= CAM_PLACE && app.variant <= CAM_WALL)
        return q;
    if (!s.objects && !wall)
        return q;
    if (s.objects)
        EACH (app.cad_points, i) {
            Json *t = at(app.cad_points, i);
            if (here(t))
                snap_to(&s, xy(t), 0, false, SNAP_QUAD);
        }
    double thickness = editing ? fmax(1, num(app.sel, "thickness"))
                       : wall  ? fmax(1, drawing_width(app.tool, app.variant))
                               : 0;
    Json *walls = app.edit_mode == POSITION_PASTE ? NULL : get(plan(), "walls");
    EACH (walls, i) {
        Json *w = at(walls, i);
        if (!here(w) || !object_visible(plan(), w, group_layer("walls", w), false) ||
            (app.tool == SELECT_TOOL && selected(w)))
            continue;
        if (!wall &&
            (cad_drawing() || dim_tool(app.variant) || note_body(app.variant) || app.variant == CAD_POINT)) {
            V u = mul(perp(unit(vec(w))), num(w, "thickness") * .5);
            for (int side = -1; side <= 1; side += 2) {
                V offset = mul(u, side);
                snap_segment(&s, add(pt(w, "a"), offset), add(pt(w, "b"), offset), 0, drawing);
            }
        }
        snap_segment(&s, pt(w, "a"), pt(w, "b"), wall ? fmax(thickness, num(w, "thickness")) : 0, drawing);
    }
    if (s.objects && floor_data() == site_floor(plan())) {
        const char *sets[] = {"propertyLines",  "terrainWalls",      "fences",        "paved", "terrain.lines",
                              "terrain.breaks", "terrain.modifiers", "terrain.points"};
        for (int k = 0; k < COUNT(sets); k++) {
            Json *list = property(plan(), sets[k]);
            EACH (list, i) {
                Json *o = at(list, i), *pts = get(o, "pts");
                if ((app.tool == SELECT_TOOL && selected(o)) ||
                    !object_visible(plan(), o, k >= 4 ? "terrain" : "site", false))
                    continue;
                EACH (pts, j)
                    snap_candidate(&s, xy(at(pts, j)), 0, false);
                if (get(o, "p"))
                    snap_candidate(&s, pt(o, "p"), 0, false);
            }
        }
        Json *t = get(plan(), "terrain");
        Json *per = t && visible(plan(), "terrain", false) && !(app.tool == SELECT_TOOL && selected(t))
                        ? site_perimeter(t)
                        : NULL;
        EACH (per, j)
            snap_candidate(&s, xy(at(per, j)), 0, false);
    }
    if (s.objects && s.priority > 0) {
        snap_drawing(&s, drawing);
        snap_features(&s, drawing);
    }
    app.snap_kind = s.kind;
    app.snap_active = s.priority < 4 && option(app.prefs, "showSnap", true);
    app.snapped = s.best;
    return s.best;
}
static V snap(V p, bool drawing) {
    return snap_position(p, drawing, keydown(VK_CONTROL), keydown('S'), keydown(VK_SHIFT));
}
static void append_points(Json *o, V a, V b, bool rect, bool arc) {
    Json *pts = put(o, "pts", node(ARRAY));
    push(pts, point(a));
    if (rect)
        push(pts, point(v(b.x, a.y)));
    else if (arc)
        push(pts, point(add(mul(add(a, b), .5), mul(perp(sub(b, a)), .25))));
    if (!is(o, "kind", "circle"))
        push(pts, point(b));
    if (rect) {
        push(pts, point(v(a.x, b.y)));
        setbool(o, "closed", true);
    }
}
void start_sketch(int base, int cmd, bool closed, void (*done)(Json *points), Json *options) {
    start_variant(base, cmd, options);
    app.sketch_closed = closed;
    app.sketch_done = done;
}
bool sketch_key(int key) {
    if (!app.sketch_done || !app.sketch)
        return false;
    if (run_key(key) || site_key(key))
        return true;
    if (key == VK_BACK) {
        remove_at(app.sketch, count(app.sketch) - 1);
        if (count(app.sketch))
            app.start = xy(at(app.sketch, count(app.sketch) - 1));
        else
            cancel_drag();
        redraw();
        return true;
    }
    if (key == VK_ESCAPE) {
        cancel_drag();
        return true;
    }
    if (key != VK_RETURN)
        return false;
    if (count(app.sketch) < (app.sketch_closed ? 3 : 2))
        return true;
    Json *pts = app.sketch;
    if (app.sketch_closed && !normalize_outline(pts)) {
        notice(L"Use a closed shape with no crossing edges. Press Backspace to remove a corner.");
        return true;
    }
    app.sketch = NULL;
    app.typed[0] = 0;
    app.sketch_done(pts);
    drop(pts);
    redraw();
    return true;
}
void sketch_point(V p) {
    if (!app.sketch_done)
        return;
    if (app.tool >= COLD && app.tool <= DUCT) {
        run_point(p, keydown(VK_SHIFT), keydown(VK_CONTROL));
        return;
    }
    if (!app.sketch)
        app.sketch = node(ARRAY);
    int n = count(app.sketch);
    if (n >= 3 && app.sketch_closed && dist(xy(at(app.sketch, 0)), p) * tool_zoom() <= 8) {
        sketch_key(VK_RETURN);
        return;
    }
    if (n >= 1024 || (n && dist(xy(at(app.sketch, n - 1)), p) < .01))
        return;
    app.start = p;
    push(app.sketch, point(p));
    redraw();
}
void finish_line(V a, V b) {
    if (app.sketch_done) {
        if (app.sketch)
            sketch_point(b);
        else if (app.sketch_closed && fabs(b.x - a.x) > .01 && fabs(b.y - a.y) > .01 &&
                 dist(a, b) * tool_zoom() >= 4) {
            app.sketch = node(ARRAY);
            push(app.sketch, point(a));
            push(app.sketch, point(v(b.x, a.y)));
            push(app.sketch, point(b));
            push(app.sketch, point(v(a.x, b.y)));
            sketch_key(VK_RETURN);
        } else {
            sketch_point(a);
            if (!app.sketch_closed && dist(a, b) * tool_zoom() >= 4) {
                sketch_point(b);
                sketch_key(VK_RETURN);
            }
        }
        return;
    }
    int t = app.tool;
    if (app.variant && extra_draw(a, b))
        return;
    if (!app.variant && t >= LINE_TOOL && t <= ARC_TOOL && cad_draw(a, b))
        return;
    Json *p = plan(), *o = NULL;
    const char *l = level_id();
    bool ok = true;
    if (t == SELECT_TOOL) {
        bool copying = app.drag_copy;
        app.drag_copy = false;
        if (dist(a, b) * tool_zoom() >= 2) {
            if (!app.sel)
                select_region(a, b);
            else if (!copying && selection_count() == 1 && solar_source(app.sel)) {
                if (solar_source(app.sel) == app.sel) {
                    solar_move(app.sel, a, b, app.handle);
                    changed(true);
                } else
                    redraw();
            } else if (!copying && selection_count() == 1 && get(app.sel, "position") &&
                       get(app.sel, "target")) {
                if (camera_drag(app.sel, app.handle, a, b, app.drag_shift, false))
                    changed(true);
                else
                    redraw();
            } else if (!copying && selection_count() == 1 && movable_note(app.sel)) {
                if (move_note(app.sel, app.handle, a, b, app.drag_shift, false))
                    changed(true);
            } else if (!copying && selection_count() == 1 && cad_selected(app.sel)) {
                if (cad_drag_shape(app.sel, app.handle, a, b))
                    changed(true);
            } else if (app.handle > GRIP_MOVE && app.handle < GRIP_END) {
                if (app.handle == GRIP_ROTATE && selection_count() > 1) {
                    Bounds box = selection_bounds();
                    V pivot = mul(add(box.lo, box.hi), .5);
                    double angle = grip_angle(pivot, a, b, app.drag_ctrl, app.drag_shift);
                    if (box.valid && fabs(angle) > 1e-8)
                        changed(transform_selection(v(0, 0), angle, pivot, false));
                } else if (app.handle == GRIP_ROTATE && get(app.sel, "thickness") && get(app.sel, "a")) {
                    double angle = wall_grip_angle(app.sel, a, b, app.drag_ctrl, app.drag_shift);
                    V center = mul(add(pt(app.sel, "a"), pt(app.sel, "b")), .5);
                    if (fabs(angle) > 1e-8 &&
                        transform_walls(p, &app.sel, 1, (Transform){.center = center, .angle = angle}, NULL,
                                        NULL))
                        changed(true);
                } else if (selection_count() == 1 &&
                           drag_shape(app.sel, app.handle, b, app.drag_ctrl, app.drag_shift))
                    changed(true);
            } else if (copying && app.copy_mode) {
                int mode = app.copy_mode;
                bool placed = apply_transform(sub(b, a), 0, 1);
                if (placed && mode == MULTIPLE_COPY)
                    app.copy_mode = mode;
                snprintf(app.action, sizeof app.action, "%s", action_name(mode));
                changed(placed);
            } else if (selection_count() == 1 && get(app.sel, "a") && get(app.sel, "thickness") &&
                       find_id(get(p, "walls"), id(app.sel)) == app.sel) {
                V x = pt(app.sel, "a"), y = pt(app.sel, "b");
                bool moved = app.handle == 1 || app.handle == 2
                                 ? stretch_wall(p, app.sel, app.handle == 1 ? b : x, app.handle == 2 ? b : y,
                                                true, NULL, NULL)
                                 : transform_walls(p, &app.sel, 1, (Transform){.delta = sub(b, a)}, NULL, NULL);
                if (moved)
                    changed(true);
            } else if (selection_count() == 1 && get(app.sel, "wallId") &&
                       find_id(get(p, "openings"), id(app.sel)) == app.sel) {
                if (move_opening(app.sel, b, false))
                    changed(true);
            } else if (selection_count() == 1 && app.handle >= 100 && run_info(app.sel)) {
                if (edit_run_handle(app.sel, app.handle, a, b, app.drag_ctrl))
                    changed(true);
            } else if (selection_count() == 1 && is(device_meta(app.sel), "mount", "wall") && !app.drag_ctrl) {
                if (drag_device(app.sel, b))
                    changed(true);
            } else if (selection_count() == 1 && kitchen_item(app.sel)) {
                Json *moved = copy(app.sel);
                if (drag_kitchen_item(moved, sub(b, a), app.drag_ctrl, app.drag_shift)) {
                    setxy(app.sel, xy(moved));
                    changed(true);
                } else
                    notice(L"There is not enough room here. Hold Ctrl to move freely.");
                drop(moved);
            } else if (selection_count() == 1 && app.handle >= DIM_GRIP && app.handle <= DIM_ADD_GRIP &&
                       SAME(entity_group(p, app.sel), "dimensions")) {
                if (dim_drag(app.sel, app.handle, sub(b, a), b, false))
                    changed(true);
                else
                    redraw();
            } else
                changed(selection_count() > 1
                            ? move_selection(sub(b, a), false)
                            : translate(app.sel, sub(b, a), app.handle == GRIP_MOVE ? 0 : app.handle, b));
        }
        return;
    }
    if (t != STAIR && dist(a, b) < 1)
        return;
    if (t == ROOM || t == PATIO || t == DECK || t == RECT_TOOL || t == SITE_BOUNDARY) {
        if (fabs(a.x - b.x) < 1 || fabs(a.y - b.y) < 1)
            return;
    }
    if (t >= EXTERIOR && t <= ROOM) {
        if (t == ROOM) {
            V q[] = {a, v(b.x, a.y), b, v(a.x, b.y)};
            for (int i = 0; i < 4; i++)
                if (!draw_wall(q[i], q[(i + 1) % 4], EXTERIOR, 0))
                    ok = false;
        } else
            ok = draw_wall(a, b, t, app.variant) != NULL;
    } else if (t == SITE_BOUNDARY) {
        Json *pts = put(terrain_edit(), "perimeter", node(ARRAY));
        push(pts, point(a));
        push(pts, point(v(b.x, a.y)));
        push(pts, point(b));
        push(pts, point(v(a.x, b.y)));
    } else if (t == SITE_LINE || t == SITE_HILL || t == SITE_VALLEY) {
        bool line = t == SITE_LINE;
        Json *draft = node(OBJECT);
        Form f = {.title = line ? L"Elevation Line" : t == SITE_HILL ? L"Hill" : L"Valley"};
        setnum(draft, "value", line ? 0 : 48);
        field(&f, draft, "value",
              line             ? L"Elevation"
              : t == SITE_HILL ? L"Height"
                               : L"Depth",
              line ? DISTANCE : POSITIVE);
        if (!ask(&f)) {
            drop(draft);
            return;
        }
        Json *site = terrain_edit();
        o = create(site, line ? "lines" : "modifiers", NULL);
        if (line) {
            setnum(o, "z", num(draft, "value"));
            append_points(o, a, b, false, false);
        } else {
            setstr(o, "kind", t == SITE_HILL ? "hill" : "valley");
            setnum(o, "height", num(draft, "value"));
            setpt(o, "c", a);
            setnum(o, "r", dist(a, b));
        }
        drop(draft);
    } else if (t == DIMENSION) {
        Json *rows = drawn_dimensions(DIMENSION, a, b);
        EACH (rows, j)
            merge_fields(create(p, "dimensions", l), at(rows, j));
        drop(rows);
    } else if (t == STAIR) {
        Json *draft = stair_draft(a, b, app.drag_ctrl || keydown(VK_CONTROL), app.press_alt);
        if (!draft)
            return;
        merge_fields(create(p, "stairs", l), draft);
        drop(draft);
    } else if (t == BEAM) {
        if (dist(a, b) < 6)
            return;
        o = create(p, "beams", l);
        beam_settings(o, a, b);
    } else if (t >= COLD && t <= DUCT) {
        const char *kinds[] = {"cold", "hot", "drain", "supply-duct"};
        Json *pts = node(ARRAY);
        push(pts, point(a));
        push(pts, point(b));
        o = new_run(p, l, kinds[t - COLD], pts, false);
        drop(pts);
    } else if (t >= PATIO && t <= DECK) {
        bool area = t == PATIO || t == DECK;
        o = create(p, t == DECK ? "decks" : "paved", t == DECK ? l : NULL);
        setstr(o, "kind", t == PATIO ? "patio" : t == DECK ? "deck" : t == DRIVE ? "driveway" : "sidewalk");
        if (t != DECK) {
            setstr(o, "shape", area ? "area" : "line");
            setnum(o, "width", t == DRIVE ? 144 : 48);
            setnum(o, "thickness", 4);
            setstr(o, "material", "concrete");
        }
        append_points(o, a, b, area, false);
    } else if (t == ARROW) {
        o = create(p, "annotations", l);
        setstr(o, "kind", "arrow");
        setstr(o, "head", "arrow");
        append_points(o, a, b, false, false);
    } else
        return;
    select_one(NULL);
    changed(ok);
}

void place_at(V pos) {
    if (opening_tool()) {
        if (!place_candidate(opening_candidate(NULL, pos, NULL)))
            notice(L"Choose a clear section of an unlocked wall long enough for this opening.");
        return;
    }
    Json *p = plan(), *o = NULL,
         *w = app.tool == PLACE ? NULL : nearest_wall(pos, fmax(14 / fmax(.05, tool_zoom()), 8), NULL);
    int t = app.tool;
    bool ok = true;
    if (t == SITE_POINT) {
        Json *pts = get(get(p, "terrain"), "points"), *nearby = NULL;
        EACH (pts, i)
            if (dist(pt(at(pts, i), "p"), pos) * tool_zoom() <= 8)
                nearby = at(pts, i);
        Json *draft = node(OBJECT);
        setnum(draft, "z", nearby ? num(nearby, "z") : site_default_elevation(pos));
        Form f = {.title = L"Elevation Point"};
        field(&f, draft, "z", L"Elevation", DISTANCE);
        if (ask(&f)) {
            Json *site = terrain_edit();
            if (!nearby) {
                nearby = create(site, "points", NULL);
                setpt(nearby, "p", pos);
            }
            setnum(nearby, "z", num(draft, "z"));
            site_last_elevation(num(draft, "z"));
            changed(true);
        }
        drop(draft);
        return;
    }
    if (t == BREAK_TOOL) {
        if (w && !item_locked(w))
            changed(split_wall(p, w, pos));
        return;
    }
    if (t == PLACE && app.item) {
        if (electrical_place(pos))
            return;
        o = place_item(pos);
        if (!o)
            return;
    } else if (t == PAINT_TOOL) {
        paint_click(pos);
        return;
    } else if (t == TEXT_TOOL) {
        o = create(p, "annotations", level_id());
        setpt(o, "at", pos);
        setstr(o, "kind", "text");
        setstr(o, "text", "Text");
        setnum(o, "size", 8);
        Form f = {0};
        f.title = L"Text Specification";
        field(&f, o, "text", L"Text", LABEL);
        field(&f, o, "size", L"Text size", POSITIVE);
        if (!ask(&f)) {
            erase(p, o);
            return;
        }
    } else if (t == WIRE) {
        wire_click(pos, keydown(VK_SHIFT));
        return;
    } else
        return;
    select_one(o);
    changed(ok);
}
void cancel_drag(void) {
    clear_paint_hover();
    app.press_button = 0;
    app.chorded = false;
    app.chain_press = app.chain_next = app.chain_placed = false;
    app.suppress_double = app.deselected = app.double_wall = false;
    app.model_hover = false;
    app.region_drag.wall = NULL;
    app.alternate_camera = false;
    if (solar_drag(app.drag_nav)) {
        drop(app.render_preview);
        app.render_preview = NULL;
        app.drag_nav = 0;
    }
    if (dim_tool(app.variant)) {
        unset(app.tool_options, "a");
        unset(app.tool_options, "b");
        unset(app.tool_options, "c");
        unset(app.tool_options, "cursor");
        unset(app.tool_options, "press");
        unset(app.tool_options, "start");
    }
    if (note_sketch() || note_body(app.variant)) {
        unset(app.tool_options, "attach");
        unset(app.tool_options, "press");
        unset(app.tool_options, "from");
        unset(app.tool_options, "room");
        unset(app.tool_options, "group");
        unset(app.tool_options, "target");
        unset(app.tool_options, "a");
        unset(app.tool_options, "second");
    }
    drop(app.arc_track);
    app.arc_track = NULL;
    if (app.variant == CAD_STRETCH) {
        unset(app.tool_options, "a");
        unset(app.tool_options, "b");
    }
    if (app.variant == ARC_TOOL)
        unset(app.tool_options, "clicks");
    app.bending = false;
    app.paste.placed = app.resume_tool = false;
    app.marquee = app.edit_mode = app.edit_step = app.copy_mode = 0;
    app.drag_copy = app.drag_ctrl = app.drag_shift = false;
    app.snap_active = false;
    drop(app.sketch);
    app.sketch = NULL;
    drop(app.draft_path);
    app.draft_path = NULL;
    app.walk_click_valid = false;
    app.drag = 0;
    app.chain = false;
    reset_wiring();
    app.typed[0] = 0;
    app.handle = 0;
    if (GetCapture() == app.canvas || GetCapture() == app.gl)
        ReleaseCapture();
    redraw();
}
void pointer_motion(V raw, WPARAM keys) {
    if (app.view == PLAN_VIEW && note_body(app.variant) && !app.edit_mode) {
        note_motion(raw, keys);
        return;
    }
    if (app.view == PLAN_VIEW && dim_tool(app.variant) && !app.edit_mode) {
        app.end = dim_motion(raw, keys);
        return;
    }
    if (app.edit_mode == ZOOM_REGION || ((opening_tool() || app.variant == WALL_REGION) && !app.edit_mode)) {
        app.snap_active = false;
        app.end = raw;
        return;
    }
    app.drag_ctrl = (keys & MK_CONTROL) != 0 || keydown(VK_CONTROL);
    app.drag_shift = (keys & MK_SHIFT) != 0 || keydown(VK_SHIFT);
    bool drawing_path = app.tool == WALK_PATH && !app.edit_mode;
    if (drawing_path || (app.tool == SELECT_TOOL && app.handle >= 100 && app.handle < DIM_GRIP &&
                         get(app.sel, "points") && get(app.sel, "speed") && selection_count() == 1)) {
        Json *points = get(drawing_path ? app.draft_path : app.sel, "points");
        int index = (app.handle - 100) / 2;
        Json *anchor = drawing_path     ? at(points, count(points) - 1)
                       : app.handle % 2 ? NULL
                                        : at(points, index ? index - 1 : 1);
        V keep = app.start;
        if (anchor)
            app.start = xy(anchor);
        app.end =
            snap_position(raw, anchor && !app.drag_shift, app.drag_ctrl, drawing_path || keydown('S'), false);
        app.start = keep;
        return;
    }
    if (app.variant >= CAM_PLACE && app.variant <= CAM_WALL && !app.edit_mode) {
        app.end = snap_position(raw, !app.drag_shift && app.drag == 1, app.drag_ctrl, true, false);
        return;
    }
    if (app.tool == SELECT_TOOL && selection_count() == 1 && get(app.sel, "position") &&
        get(app.sel, "target") && app.drag && !app.marquee) {
        app.snap_active = false;
        if (app.handle == 1 || app.handle == 2) {
            Json *s = get(app.sel, "section");
            V keep = app.start;
            app.start = s ? pt(s, app.handle == 1 ? "b" : "a")
                          : camera_xz(app.sel, app.handle == 1 ? "target" : "position");
            app.end = snap_position(raw, !app.drag_shift, app.drag_ctrl, s != NULL || keydown('S'), false);
            app.start = keep;
        } else if (app.handle == GRIP_ROTATE)
            app.end = raw;
        else
            app.end = add(app.start, snap_position(sub(raw, app.start), false, app.drag_ctrl, true, false));
        return;
    }
    bool wall = app.tool == SELECT_TOOL && selection_count() == 1 && get(app.sel, "a") &&
                get(app.sel, "thickness") && find_id(get(plan(), "walls"), id(app.sel)) == app.sel;
    if (app.tool == SELECT_TOOL &&
        (app.handle == GRIP_NOTE_TIP || app.handle >= LEADER_GRIP || app.handle == DIM_ADD_GRIP)) {
        app.end = snap_position(raw, false, app.drag_ctrl, keydown('S'), app.drag_shift);
    } else if (wall && (app.handle == 1 || app.handle == 2)) {
        V original = app.start;
        app.start = pt(app.sel, app.handle == 1 ? "b" : "a");
        V target = snap_position(raw, true, app.drag_ctrl, keydown('S'), app.drag_shift);
        app.start = original;
        app.end = wall_joint_target(app.sel, app.handle == 2, target, app.drag_ctrl);
        if (app.snap_active)
            app.snapped = app.end;
    } else if (wall && (!app.handle || app.handle == GRIP_MOVE) && !app.marquee && !app.drag_copy) {
        app.snap_active = false;
        app.end = add(app.start, wall_move_delta(app.sel, sub(raw, app.start), app.drag_ctrl, keydown(VK_MENU),
                                                 app.drag_shift));
    } else if (app.tool == SELECT_TOOL && app.handle == GRIP_EDGE && is(app.sel, "kind", "circle") &&
               cad_selected(app.sel)) {
        app.end = snap_position(raw, false, app.drag_ctrl, keydown('S'), false);
    } else if (app.tool == SELECT_TOOL && app.handle == GRIP_SITE_REFERENCE) {
        app.end = snap_position(raw, false, app.drag_ctrl, keydown('S'), false);
    } else if (app.tool == SELECT_TOOL &&
               (!app.handle || app.handle >= DIM_LABEL_GRIP || (app.handle >= 100 && run_info(app.sel)) ||
                (app.handle >= GRIP_MOVE && app.handle < GRIP_END))) {
        app.end = raw;
        app.snap_active = false;
        if ((app.handle == GRIP_MOVE || !app.handle) && !app.marquee && app.sel &&
            (selection_count() > 1 || app.drag_copy) && !app.drag_ctrl &&
            option(app.prefs, "gridSnaps", true)) {
            double grid = clamp(number(app.prefs, "grid", units(plan()) >= MM ? 10 / 25.4 : 1), .001, 12000);
            V delta = sub(raw, app.start);
            app.end = add(app.start, mul(v(round(delta.x / grid), round(delta.y / grid)), grid));
        }
    } else
        app.end = snap_position(raw, app.tool != SELECT_TOOL && !(app.tool == STAIR && app.stair_kind == 7),
                                app.drag_ctrl, keydown('S'), app.drag_shift);
    if (app.variant == GABLE_LINE) {
        app.end = gable_target(app.start, app.end, app.drag_ctrl);
        if (app.snap_active)
            app.snapped = app.end;
    }
}
static void context_click(void) {
    Json *hit = pick_frame_member(app.mouse, pick(app.mouse));
    if (!hit)
        hit = room_at_point(app.mouse);
    bool already_selected = hit && selected(hit);
    if (hit) {
        app.have_click = true;
        app.last_click = app.mouse;
        if (!already_selected) {
            select_one(hit);
            if (get(hit, "curve"))
                select_curve(hit);
            app.context_selection = true;
        }
    }
    update_ui();
    redraw();
    if (is(app.prefs, "contextMenus", "off") ||
        (hit && !already_selected && is(app.prefs, "contextMenus", "twice"))) {
        update_ui();
        return;
    }
    HMENU menu = CreatePopupMenu();
    if (hit && app.sel) {
        edit_context(menu);
        AppendMenuW(menu, MF_SEPARATOR, 0, NULL);
        AppendMenuW(menu, MF_STRING | (can_copy_items(COPY_ITEM) ? MF_ENABLED : MF_GRAYED), COPY_ITEM, L"Copy");
        AppendMenuW(menu, MF_STRING | (can_rotate_items() ? MF_ENABLED : MF_GRAYED), ROTATE_ITEM,
                    L"Rotate 90°");
        if (is(app.sel, "kind", "text"))
            AppendMenuW(menu, MF_STRING, NOTE_ADD_LEADER, L"Add Leader");
    } else {
        AppendMenuW(menu, MF_STRING, FIT, L"Fill Window\tF6");
        AppendMenuW(menu, MF_STRING, FIT_BUILDING, L"Fill Window Building Only");
        AppendMenuW(menu, MF_STRING | (app.zoom_count ? MF_ENABLED : MF_GRAYED), ZOOM_BACK, L"Undo Zoom");
    }
    if (room_at(&app.faces, app.mouse) >= 0) {
        AppendMenuW(menu, MF_STRING, DIM_AUTO_ROOM, L"Auto Room Dimensions");
        HMENU rooms = CreatePopupMenu();
        Json *types = room_types();
        EACH (types, i) {
            if (i >= WALL_TYPES - ROOM_TYPES)
                break;
            wchar_t label[128];
            wide(label, 128, text(at(types, i), "label"));
            AppendMenuW(rooms, MF_STRING, (UINT_PTR)(ROOM_TYPES + i), label);
        }
        drop(types);
        AppendMenuW(menu, MF_POPUP, (UINT_PTR)rooms, L"Room Type");
    }
    POINT p;
    GetCursorPos(&p);
    native_popup(menu, TPM_RIGHTBUTTON, p.x, p.y, app.main);
    DestroyMenu(menu);
    return;
}

/* A right press stays undecided until it moves past the tool's drag threshold.
   Losing it must leave any drawing that preceded the press alone. */
void abort_pointer(void) {
    app.chorded = false;
    if (!app.drag)
        return;
    if (app.drag == 4 || app.drag == 2) {
        app.drag = 0;
        if (GetCapture() == app.canvas || GetCapture() == app.gl)
            ReleaseCapture();
    } else
        cancel_drag();
    update_ui();
    redraw();
}
static void chord_cancel(void) {
    bool keep = (app.drag == 1 && (app.press_moved || app.press_button == MK_RBUTTON)) || app.edit_mode ||
                app.copy_mode || app.bending;
    cancel_drag();
    if (!keep)
        select_one(NULL);
    app.chorded = true;
    update_ui();
    redraw();
}
/* Use the same live drawing state on mouse moves and on modifier changes.
   A click-to-click tool can have a draft even when no button is down. */
static void tool_hover(V pixel, WPARAM keys) {
    int t = app.tool;
    if (app.edit_mode == POSITION_PASTE && !app.drag) {
        hover_paste(app.mouse, (keys & MK_CONTROL) || keydown(VK_CONTROL), keydown('S'));
    } else if (t == PAINT_TOOL && !app.drag) {
        app.snap_active = false;
        paint_motion(app.mouse, pixel);
    } else if ((note_sketch() || note_body(app.variant) || app.variant == NOTE_POINT ||
                app.variant == NOTE_MARK || app.variant == NOTE_LIST) &&
               (!app.drag || app.drag == DRAG_NOTE) && !app.edit_mode && app.view == PLAN_VIEW) {
        note_motion(app.mouse, keys);
    } else if (dim_tool(app.variant) && !app.drag && !app.edit_mode && app.view == PLAN_VIEW) {
        app.end = dim_motion(app.mouse, keys);
    } else if (cad_picking() && !app.drag) {
        cad_edit_motion(app.mouse, keys);
    } else if ((t == WALK_PATH || app.variant == WALL_REGION) && !app.drag && !app.edit_mode) {
        pointer_motion(app.mouse, keys);
    } else if (cad_drawing() && (!app.drag || app.drag == DRAG_CAD)) {
        cad_hover(app.mouse, keys);
    } else if (run_drawing() && (!app.drag || app.drag == DRAG_RUN)) {
        run_motion(app.mouse, keys);
    } else if (site_sketch() && (!app.drag || app.drag == DRAG_SITE)) {
        site_motion(app.mouse, keys);
    } else if (!app.drag && !app.chain) {
        app.snap_active = false;
        if (t != SELECT_TOOL && !opening_tool() && app.view == PLAN_VIEW && option(app.prefs, "showSnap", true))
            snap(app.mouse, false);
    }
}
void pointer_modifiers(void) {
    if (app.view != PLAN_VIEW || app.chorded || app.drag == 2 || app.drag == 3 || app.drag == 4)
        return;
    if (app.drag == 1 || app.chain)
        pointer_motion(app.mouse, 0);
    else if (!app.drag && app.edit_mode != POSITION_PASTE && (app.tool == SELECT_TOOL || opening_tool()))
        return;
    tool_hover(app.last, 0);
    status();
    redraw();
}
static bool wall_gesture(void) {
    return drawing_wall() && app.variant != WALL_REGION && app.variant != WALL_HATCH && !app.bending &&
           !app.sketch_done;
}
static bool chain_tool(void) {
    return wall_gesture() && !(app.variant >= CURVE_EXT && app.variant <= CURVE_PONY);
}
static bool end_selection(void) {
    if (!app.sel || app.tool == SELECT_TOOL || app.chain)
        return false;
    bool wall = wall_gesture();
    if (!wall && !app.context_selection)
        return false;
    Json *hit = pick_plan(app.mouse, wall, true);
    if (hit && wall)
        return false;
    select_one(NULL);
    update_ui();
    redraw();
    app.deselected = !hit;
    return !hit;
}
static void start_wall_press(bool right) {
    app.chain_press = app.chain;
    app.chain_next = chain_tool() && (app.chain || app.press_alt || right || app.variant == DRAW_RAILING);
    V raw = world(app.press_pixel);
    if (!app.chain) {
        app.chain_placed = false;
        app.start = snap_position(raw, false, (app.press_keys & MK_CONTROL) || keydown(VK_CONTROL),
                                  keydown('S'), (app.press_keys & MK_SHIFT) || keydown(VK_SHIFT));
        app.chain_start = app.start;
        app.end = app.start;
    } else
        pointer_motion(raw, app.press_keys);
}
static double minimum_wall_length(double width) {
    return fmax(fmax(width / 2, 1), 4 / fmax(tool_zoom(), .01));
}
static void chain_end(V end, bool exact) {
    bool continuous = app.chain || app.chain_next;
    V a = app.start;
    int rooms = app.faces.n;
    double width = drawing_width(app.tool, app.variant);
    app.typed[0] = 0;
    if (!app.chain_placed)
        a = trim_wall_end(end, a, width);
    end = trim_wall_end(a, end, width);
    if (dist(a, end) < (exact ? 1 : minimum_wall_length(width))) {
        app.chain = continuous;
        app.end = app.start;
        if (exact)
            notice(L"Wall lengths must be at least one inch.");
        return;
    }
    if (!app.chain_placed)
        app.chain_start = a;
    if (!wall_covered(a, end, drawing_kind(app.tool, app.variant) == DIVIDER)) {
        select_one(NULL);
        finish_line(a, end);
        if (chain_tool())
            select_one(NULL);
    } else if (app.status)
        SetWindowTextW(app.status, L"Another wall already covers that length.");
    bool loop = dist(app.chain_start, end) < .5;
    bool closed = app.variant == DRAW_RAILING
                      ? loop
                      : (loop || app.faces.n > rooms) && option(app.prefs, "stopWhenConnected", true);
    app.chain = continuous && !closed;
    app.chain_placed = app.chain;
    app.start = app.end = end;
    update_ui();
    redraw();
}
static void wall_release(V pixel, WPARAM keys, bool right) {
    bool dragged = dist(app.press_pixel, pixel) > ui_px(6);
    bool dbl = app.double_wall;
    app.double_wall = false;
    if (app.chain_press || app.chain) {
        app.suppress_double = true;
        pointer_motion(app.mouse, keys);
        if (!dragged && dist(app.start, app.end) < .01) {
            app.chain = false;
            app.chain_placed = false;
            app.typed[0] = 0;
        } else
            chain_end(app.end, false);
    } else if (dragged) {
        if (chain_tool())
            chain_end(app.end, false);
        else if (dist(app.start, app.end) >= minimum_wall_length(drawing_width(app.tool, app.variant))) {
            select_one(NULL);
            finish_line(app.start, app.end);
        }
    } else if (!right && app.chain_next) {
        app.chain = true;
        app.end = app.start;
        select_one(NULL);
    } else if (!right) {
        Json *w = pick_plan(app.mouse, true, true);
        app.have_click = true;
        app.last_click = app.mouse;
        if (dbl && w) {
            select_one(w);
            properties(SPEC);
        } else if (keys & MK_CONTROL) {
            if (w)
                toggle_selection(w);
        } else if (keys & MK_SHIFT) {
            if (w && !selected(w))
                toggle_selection(w);
        } else {
            select_one(w);
            if (get(w, "curve"))
                select_curve(w);
        }
    }
    app.chain_press = app.chain_next = false;
    update_ui();
    redraw();
}
double screen_angle(V a, V b) {
    double degrees = atan2(a.y - b.y, b.x - a.x) * 180 / PI;
    return fmod(round((degrees + 360) * 1000) / 1000, 360);
}
static void release_wall_press(void) {
    app.drag = 0;
    app.chain_press = false;
    app.typed[0] = 0;
    if (GetCapture() == app.canvas)
        ReleaseCapture();
}
typedef struct {
    Inspector *ui;
    Json *values;
    V start, end;
    int cmd, mode;
} LocationEdit;

static int coordinate_mode(const char *mode) {
    return SAME(mode, "absolute") ? 1 : SAME(mode, "relative") ? 2 : 0;
}
static void location_values(LocationEdit *e, HWND h, Json *edits) {
    const char *keys[] = {"distance", "angle", "x", "y", "dx", "dy"};
    const char *mode = text(edits, "mode");
    int was = e->mode, current = *mode ? coordinate_mode(mode) : was;
    V start = v(number(edits, "sx", e->start.x), number(edits, "sy", e->start.y));
    double pair[2];
    bool changed0 = dist(start, e->start) > 1e-9;
    for (int k = 0; k < 2; k++) {
        const char *key = keys[2 * was + k];
        double prev = num(e->values, key);
        pair[k] = number(edits, key, prev);
        changed0 |= fabs(pair[k] - prev) > 1e-10;
    }
    if (changed0) {
        V q = v(pair[0], pair[1]);
        if (was == 0)
            q = add(start, rotate(v(pair[0], 0), -pair[1] * PI / 180));
        if (was == 2)
            q = add(start, q);
        e->start = start;
        e->end = q;
    }
    V delta = sub(e->end, start);
    double next[] = {length(delta), screen_angle(start, e->end), e->end.x, e->end.y, delta.x, delta.y};
    for (int k = 0; k < COUNT(keys); k++) {
        const char *key = keys[k];
        bool active = k / 2 == current;
        double value = h && k / 2 == was ? pair[k % 2] : next[k];
        bool update = fabs(num(e->values, key) - value) > 1e-9;
        setnum(e->values, key, value);
        unset(edits, key);
        if (h) {
            enable_inspector_field(h, key, active);
            if (k / 2 != was ? update : was != current)
                refresh_inspector_field(h, key);
        }
    }
    e->mode = current;
    if (h) {
        e->ui->validation_error = NULL;
        if (fabs(e->end.x) > 1e7 || fabs(e->end.y) > 1e7)
            e->ui->validation_error = L"The end point is outside the supported drawing area.";
        else if (e->cmd == CAD_INPUT_LINE && length(delta) < .1 - 1e-8)
            e->ui->validation_error = L"Enter a line at least 0.1 inch long.";
    }
}
static void location_changed(HWND h, Json *edits, void *context) {
    location_values(context, h, edits);
}
bool enter_location(int cmd, V *a, V *b) {
    bool line = cmd == CAD_INPUT_LINE, point0 = cmd == CAD_INPUT_POINT;
    const wchar_t *page = line ? L"Line" : point0 ? L"Coordinate" : L"Location";
    int mode = line ? 0 : point0 ? 1 : coordinate_mode(text(app.prefs, "walls.enterCoordinates"));
    const char *modes[] = {"polar", "absolute", "relative"};
    Json *o = node(OBJECT);
    setstr(o, "mode", modes[mode]);
    LocationEdit e = {.values = o, .start = *a, .end = *b, .mode = mode, .cmd = cmd};
    location_values(&e, NULL, NULL);
    char x[64], y[64];
    plan_length(x, a->x, plan());
    plan_length(y, a->y, plan());
    const Setting f[] = {{page, "mode", L"Use", CHOICE, 0, 0, 0,
                          "polar=Distance and angle|absolute=Absolute position|relative=From start"},
                         {page, "distance", L"Distance", DISTANCE, 0, 0, 1e7},
                         {page, "angle", L"Angle from east", ANGLE_VALUE, 0, -360, 360},
                         {page, "x", L"Absolute X", DISTANCE, 0, -1e7, 1e7},
                         {page, "y", L"Absolute Y", DISTANCE, 0, -1e7, 1e7},
                         {page, "dx", L"X from start", DISTANCE, 0, -1e7, 1e7},
                         {page, "dy", L"Y from start", DISTANCE, 0, -1e7, 1e7},
                         {page, "sx", point0 ? L"Current X" : L"Start X", line ? DISTANCE : READ_FIELD, a->x,
                          -1e7, 1e7, line ? NULL : x},
                         {page, "sy", point0 ? L"Current Y" : L"Start Y", line ? DISTANCE : READ_FIELD, a->y,
                          -1e7, 1e7, line ? NULL : y}};
    Inspector ui = {line     ? L"New CAD Line"
                    : point0 ? L"New CAD Point"
                             : L"Enter Coordinates",
                    o,
                    f,
                    COUNT(f),
                    .context = &e,
                    .on_edit = location_changed};
    e.ui = &ui;
    bool ok = inspect_settings(&ui);
    if (!line && !point0)
        setstr(app.prefs, "walls.enterCoordinates", modes[e.mode]);
    if (ok) {
        *a = e.start;
        *b = e.mode == 0 ? v(floor(e.end.x * 1000 + .5) / 1000, floor(e.end.y * 1000 + .5) / 1000) : e.end;
    }
    drop(o);
    return ok;
}
bool wall_coordinates(void) {
    if (!chain_tool() || (app.drag != 1 && !app.chain))
        return false;
    V start = app.start, b = app.end;
    if (dist(start, b) < .5)
        b = add(start, v(120, 0));
    release_wall_press();
    if (enter_location(0, &start, &b) && dist(start, b) > 1e-6)
        chain_end(b, true);
    app.chain_next = false;
    redraw();
    return true;
}
void typed_length(void) {
    double len;
    if (!read_field_number(app.typed, DISTANCE, units(plan()), &len) || len <= 0) {
        app.typed[0] = 0;
        notice(L"Enter a positive length, such as 12'6 or 3.2m.");
        return;
    }
    V dir = dist(app.end, app.start) > .001 ? unit(sub(app.end, app.start)) : v(1, 0);
    V end = add(app.start, mul(dir, len));
    if (chain_tool()) {
        release_wall_press();
        chain_end(end, true);
        app.chain_next = false;
    } else {
        cancel_drag();
        finish_line(app.start, end);
    }
}
void process_pointer(UINT msg, WPARAM keys, LPARAM pos) {
    HWND h = app.view == PLAN_VIEW ? app.canvas : app.gl;
    V pixel = v(GET_X_LPARAM(pos), GET_Y_LPARAM(pos));
    if (app.view != PLAN_VIEW && msg == WM_LBUTTONDOWN && solar_drag(app.mouse_nav) &&
        ((keys & MK_CONTROL) || keydown(VK_CONTROL))) {
        place_sky_body(pixel);
        return;
    }
    if (app.view != PLAN_VIEW && app.variant == WALL_REGION && region_pointer(msg, pixel))
        return;
    if (app.view != PLAN_VIEW && section_pointer(msg, keys, pixel))
        return;
    if (msg == WM_MOUSEWHEEL) {
        POINT q = {GET_X_LPARAM(pos), GET_Y_LPARAM(pos)};
        ScreenToClient(h, &q);
        V at0 = v(q.x, q.y), before = world(at0);
        double factor = pow(1.15, GET_WHEEL_DELTA_WPARAM(keys) / 120.0);
        if (app.view == PLAN_VIEW) {
            ULONGLONG now = GetTickCount64();
            if (!app.wheel_tick || now - app.wheel_tick > 600)
                remember_zoom();
            app.wheel_tick = now;
            app.zoom = clamp(app.zoom * factor, .002, 80);
            app.center = add(app.center, sub(before, world(at0)));
        } else if (app.view == WALK_VIEW)
            move_camera(factor > 1 ? 'W' : 'S');
        else {
            app.distance = clamp(app.distance / factor, 6, 1e7);
            app.camera_moved = true;
        }
        redraw();
        return;
    }
    app.mouse = world(pixel);
    int t = app.tool;
    bool down =
        msg == WM_LBUTTONDOWN || msg == WM_LBUTTONDBLCLK || msg == WM_RBUTTONDOWN || msg == WM_MBUTTONDOWN;
    bool up = msg == WM_LBUTTONUP || msg == WM_RBUTTONUP || msg == WM_MBUTTONUP;
    UINT buttons = (UINT)keys & (MK_LBUTTON | MK_RBUTTON | MK_MBUTTON);
    UINT button = (msg == WM_RBUTTONDOWN || msg == WM_RBUTTONUP)   ? MK_RBUTTON
                  : (msg == WM_MBUTTONDOWN || msg == WM_MBUTTONUP) ? MK_MBUTTON
                                                                   : MK_LBUTTON;
    if (down)
        buttons |= button;
    if ((buttons & (buttons - 1)) && (app.drag || down)) {
        if (!app.chorded)
            chord_cancel();
        return;
    }
    if (app.chorded) {
        if (!buttons || down)
            app.chorded = false;
        if (!down)
            return;
    }
    if (app.drag && (down || (msg == WM_MOUSEMOVE && !(buttons & app.press_button)))) {
        abort_pointer();
    }
    if (down) {
        if (msg == WM_LBUTTONDBLCLK && app.deselected) {
            app.deselected = false;
            return;
        }
        if (msg != WM_LBUTTONDBLCLK)
            app.suppress_double = false;
        app.deselected = false;
        app.press_pixel = pixel;
        app.press_button = button;
        app.press_keys = keys;
        app.press_moved = false;
        app.press_alt = keydown(VK_MENU);
        if (msg == WM_RBUTTONDOWN && app.view == PLAN_VIEW) {
            SetFocus(h);
            if (cad_picking()) {
                set_tool(SELECT_TOOL);
                return;
            }
            if (t == WIRE || run_drawing() || dim_tool(app.variant) || note_body(app.variant) ||
                app.variant == NOTE_LEADER) {
                cancel_drag();
                update_ui();
                return;
            }
            if (plane_pending()) {
                tool_escape(false);
                return;
            }
            app.drag = 4;
            app.last = pixel;
            SetCapture(h);
            return;
        }
    } else if (up && app.drag && app.press_button != button) {
        chord_cancel();
        return;
    }
    if (app.drag && dist(pixel, app.press_pixel) > ui_px(3))
        app.press_moved = true;
    if (app.drag == 4) {
        bool camera = app.variant >= CAM_PLACE && app.variant <= CAM_WALL;
        bool draws = (camera || chain_tool()) && !app.edit_mode;
        if (draws && dist(pixel, app.press_pixel) > ui_px(camera ? 4 : 6)) {
            if (camera) {
                app.alternate_camera = true;
                app.start = snap(world(app.press_pixel), false);
            } else
                start_wall_press(true);
            select_one(NULL);
            app.drag = 1;
            pointer_motion(app.mouse, keys);
        } else {
            if (msg == WM_RBUTTONUP) {
                app.drag = 0;
                if (GetCapture() == h)
                    ReleaseCapture();
                if (draws || !app.press_moved) {
                    if (app.edit_mode)
                        edit_mode(0);
                    else if (cad_drawing() && (app.sketch || app.arc_track ||
                                               (app.variant == CAD_STRETCH && get(app.tool_options, "a"))))
                        cad_finish();
                    else if (app.sketch_done && app.sketch)
                        sketch_key(VK_RETURN);
                    else if (t == WALK_PATH && app.draft_path)
                        media_command(WALK_PATH);
                    else if (app.chain && (t == ROOM || t == BEAM || frame_tool() || app.variant == MOLD_LINE ||
                                           app.variant == MOLD_PATH))
                        cancel_drag();
                    else if (app.chain)
                        wall_release(pixel, keys, true);
                    else
                        context_click();
                }
            }
            return;
        }
    }
    if (msg == WM_MOUSEMOVE) {
        V diff = sub(pixel, app.last);
        if (camera_placement(app.tool)) {
            app.model_pixel = pixel;
            app.model_hover = true;
        }
        if (app.drag == 2) {
            if (app.view == PLAN_VIEW)
                app.center = sub(app.center, mul(diff, 1 / app.zoom));
            else
                nav_drag(2, diff);
        } else if (app.drag == 3) {
            if (dist(app.start, pixel) > ui_px(4) || dist(app.start, app.last) > ui_px(4))
                nav_drag(3, diff);
        } else if (app.drag == 1 || app.chain) {
            pointer_motion(app.mouse, keys);
        }
        app.last = pixel;
        bool marker = app.snap_active;
        app.corner_hover = corner_tool();
        tool_hover(pixel, keys);
        if (app.model_hover || app.bending || app.drag || app.chain || t == PLACE || t == STAIR || t == WIRE ||
            app.variant == EL_AUTO_OUTLET || app.variant == WALL_REGION || opening_tool() ||
            app.variant == FRAME_REF || app.edit_mode == POSITION_PASTE || app.draft_path || app.sketch ||
            app.arc_track || dim_tool(app.variant) || note_body(app.variant) || app.variant == NOTE_POINT ||
            app.variant == NOTE_MARK || app.variant == NOTE_LIST || app.variant == CAM_WALL ||
            app.variant == CAD_INSERT_BLOCK || app.variant == WALK_KEY_ADD || plane_pending() ||
            roof_placement() || app.crosshairs || marker || app.snap_active || app.corner_hover ||
            (t == PAINT_TOOL && app.view == PLAN_VIEW))
            redraw();
        status();
        return;
    }
    if (msg == WM_LBUTTONUP || msg == WM_MBUTTONUP || msg == WM_RBUTTONUP) {
        if (!app.drag)
            return;
        int drag = app.drag;
        if (drag == 1 && !app.marquee && app.edit_mode != ZOOM_REGION &&
            (app.press_moved || app.chain_press || app.tool == SELECT_TOOL || t == STAIR))
            pointer_motion(app.mouse, keys);
        app.drag = 0;
        ReleaseCapture();
        if (drag == DRAG_NOTE) {
            note_release(app.mouse, keys, dist(app.press_pixel, pixel) > ui_px(6));
            return;
        }
        if (drag == DRAG_CAD) {
            cad_release(app.mouse, keys, dist(app.press_pixel, pixel) > ui_px(6));
            return;
        }
        if (drag == DRAG_SITE) {
            if (app.sketch && dist(app.press_pixel, pixel) > ui_px(6)) {
                int n = count(app.sketch);
                site_vertex(app.mouse, keys);
                if (count(app.sketch) > n && (app.variant == DRIVE || app.variant == SIDEWALK))
                    sketch_key(VK_RETURN);
            }
            status();
            redraw();
            return;
        }
        if (drag == DRAG_RUN) {
            if (app.press_moved)
                run_click(app.mouse, keys);
            redraw();
            return;
        }
        if (drag == DRAG_CONNECTION) {
            wire_release(app.mouse, ((keys | app.press_keys) & MK_SHIFT) != 0 || keydown(VK_SHIFT),
                         app.handle == GRIP_CONNECT);
            app.handle = 0;
            return;
        }
        if (drag == 3 && solar_drag(app.drag_nav)) {
            nav_release();
            return;
        }
        if (drag == 3 && msg == WM_LBUTTONUP && dist(pixel, app.start) > ui_px(4))
            nav_release();
        if (drag == 3 && msg == WM_LBUTTONUP && app.view != PLAN_VIEW && dist(pixel, app.start) <= ui_px(4)) {
            if (nav_click((int)pixel.x, (int)pixel.y))
                return;
            if (app.variant >= EL_OUTLET && app.variant <= EL_ADD_LIGHT) {
                device_3d((int)pixel.x, (int)pixel.y, false);
                return;
            }
            if (camera_placement(app.tool)) {
                model_place(pixel, false);
                return;
            }
            if (walker_view() && app.tool == SELECT_TOOL && !app.variant) {
                if (!device_3d((int)pixel.x, (int)pixel.y, true))
                    walker_lock();
                return;
            }
            if (app.variant == MOLD_REPLACE) {
                PaintHit hit = {0};
                if (view_surface((int)pixel.x, (int)pixel.y, &hit))
                    molding_hit(hit);
                return;
            }
            if (app.tool == SELECT_TOOL && !app.variant && !walker_view()) {
                model_selection((int)pixel.x, (int)pixel.y, (keys & (MK_SHIFT | MK_CONTROL)) != 0);
                return;
            }
        }
        if (drag == 1 && (app.marquee || app.edit_mode == ZOOM_REGION)) {
            if (app.edit_mode == ZOOM_REGION) {
                V extent = sub(app.mouse, app.start);
                remember_zoom();
                if (fabs(extent.x) * tool_zoom() < 6 || fabs(extent.y) * tool_zoom() < 6) {
                    app.zoom = clamp(app.zoom * 2, .002, 80);
                    app.center = add(app.center, sub(app.mouse, world(pixel)));
                } else {
                    app.center = mul(add(app.start, app.mouse), .5);
                    app.zoom = clamp(fmin(app.width / fabs(extent.x), app.height / fabs(extent.y)), .002, 80);
                }
                edit_mode(0);
            } else if (!app.press_moved) {
                Json *hit = pick(app.start);
                if (!hit)
                    hit = room_at_point(app.start);
                if (app.marquee == 3)
                    select_one(hit);
                else if (hit && (app.marquee == 2 || !selected(hit)))
                    toggle_selection(hit);
            } else
                marquee_select(app.start, app.mouse, app.marquee == 3 ? 0 : app.marquee);
            app.marquee = 0;
            update_ui();
            redraw();
            return;
        }
        if (drag == 1 && wall_gesture()) {
            wall_release(pixel, keys, msg == WM_RBUTTONUP);
            return;
        }
        if (drag == 1 && opening_tool()) {
            if (!place_candidate(opening_candidate(NULL, app.start, &app.end)))
                notice(L"Choose a clear section of an unlocked wall long enough for this opening.");
            redraw();
            return;
        }
        if (drag == 1) {
            if (t == SELECT_TOOL && !app.press_moved) {
                app.drag_copy = false;
                if (app.handle >= DIM_LABEL_GRIP && app.handle < DIM_ROTATE_GRIP && measure_click(app.start))
                    return;
                redraw();
                return;
            }

            V end = app.end;
            if ((frame_tool() || app.variant == MOLD_LINE || app.variant == MOLD_PATH) &&
                dist(pixel, app.press_pixel) < ui_px(6)) {
                app.chain = true;
                status();
                redraw();
                return;
            }
            if (!app.variant &&
                ((t == BEAM && dist(app.start, end) < 12) ||
                 (t == ROOM && (fabs(app.start.x - end.x) < 12 || fabs(app.start.y - end.y) < 12)))) {
                app.chain = true;
                status();
                redraw();
                return;
            }
            if (!app.sketch_done && t != SELECT_TOOL && t != STAIR && dist(app.start, end) < .5 &&
                (app.variant < COUNTER_DRAW || app.variant > SPLASH_DRAW) && app.variant != WALL_REGION &&
                app.variant != SKY_LIGHT && app.variant != ROOF_HOLE && app.variant != ROOF_PLANE &&
                app.variant != CEILING_PLANE && app.variant != GABLE_LINE && !site_shape_tool(app.variant) &&
                app.variant != LINE_TOOL && app.variant != CAD_ARROW && app.variant != CAD_GUIDE &&
                app.variant != ARC_TOOL && app.variant != CAM_WALL && !note_body(app.variant) &&
                !dim_tool(app.variant)) {
                select_one(pick(app.mouse));
                update_ui();
            } else
                finish_line(app.start, end);
            app.alternate_camera = false;
            app.chain = false;
            app.start = app.end = end;
            app.typed[0] = 0;
        }
        redraw();
        return;
    }
    SetFocus(h);
    app.last = pixel;
    if (((t == BEAM && !app.variant) || frame_tool() || app.variant == MOLD_LINE || app.variant == MOLD_PATH) &&
        app.view == PLAN_VIEW && app.chain && msg == WM_LBUTTONDOWN) {
        pointer_motion(app.mouse, keys);
        app.chain = false;
        app.typed[0] = 0;
        finish_line(app.start, app.end);
        status();
        redraw();
        return;
    }
    if (t == ROOM && !app.variant && app.view == PLAN_VIEW && app.chain && msg == WM_LBUTTONDOWN) {
        V a = app.start, b = snap(app.mouse, false);
        app.chain = false;
        if (fabs(a.x - b.x) >= 12 && fabs(a.y - b.y) >= 12)
            finish_line(a, b);
        redraw();
        return;
    }
    if (msg == WM_LBUTTONDOWN && !app.edit_mode && app.view == PLAN_VIEW && end_selection())
        return;
    if (msg == WM_LBUTTONDOWN && app.edit_mode) {
        if (edit_click(app.mouse))
            return;
        if (app.edit_mode == PAN_TOOL || app.edit_mode == ZOOM_REGION) {
            remember_zoom();
            app.drag = app.edit_mode == PAN_TOOL ? 2 : 1;
            app.start = app.end = app.mouse;
            SetCapture(h);
            return;
        }
    }
    if (t == PAINT_TOOL && msg == WM_LBUTTONDOWN) {
        if (app.view != PLAN_VIEW)
            paint_model_hit((int)pixel.x, (int)pixel.y);
        else
            paint_click(app.mouse);
        return;
    }
    if (msg == WM_MBUTTONDOWN || app.view != PLAN_VIEW) {
        if (msg == WM_LBUTTONDBLCLK && !walker_view() && app.tool == SELECT_TOOL && !app.variant) {
            if (model_selection((int)pixel.x, (int)pixel.y, false))
                properties(SPEC);
            return;
        }
        if (app.view == PLAN_VIEW)
            remember_zoom();
        if (app.view != PLAN_VIEW) {
            nav_press(msg);
            app.start = pixel;
        }
        app.drag = msg == WM_MBUTTONDOWN ? 2 : 3;
        SetCapture(h);
        return;
    }
    if (note_sketch()) {
        if (msg == WM_LBUTTONDBLCLK && app.variant == NOTE_LEADER && app.sketch)
            note_press(app.mouse, keys);
        else if (msg == WM_LBUTTONDBLCLK)
            sketch_key(VK_RETURN);
        else if (msg == WM_LBUTTONDOWN)
            note_press(app.mouse, keys);
        return;
    }
    if (note_body(app.variant)) {
        if ((msg == WM_LBUTTONDOWN || (msg == WM_LBUTTONDBLCLK && get(app.tool_options, "a"))) &&
            !note_click(app.mouse)) {
            app.start = app.end = pt(app.tool_options, "from");
            select_one(NULL);
            app.drag = 1;
            SetCapture(h);
            redraw();
        }
        return;
    }
    if (dim_tool(app.variant)) {
        if (msg == WM_LBUTTONDOWN && !dim_click(app.mouse)) {
            app.start = app.end = pt(app.tool_options, "press");
            select_one(NULL);
            app.drag = 1;
            SetCapture(h);
            redraw();
        }
        return;
    }
    if (cad_drawing()) {
        if (msg == WM_LBUTTONDBLCLK && app.variant != ARC_TOOL)
            cad_finish();
        else if (msg == WM_LBUTTONDOWN)
            cad_press(app.mouse, keys);
        return;
    }
    if (run_drawing()) {
        if (msg == WM_LBUTTONDBLCLK) {
            cancel_drag();
            status();
        } else if (msg == WM_LBUTTONDOWN) {
            bool first = !app.sketch;
            run_click(app.mouse, keys);
            if (first && app.sketch) {
                app.drag = DRAG_RUN;
                SetCapture(h);
            }
        }
        return;
    }
    if (site_sketch()) {
        if (msg == WM_LBUTTONDBLCLK)
            sketch_key(VK_RETURN);
        else if (msg == WM_LBUTTONDOWN) {
            site_vertex(app.mouse, keys);
            if (app.sketch) {
                app.drag = DRAG_SITE;
                SetCapture(h);
            }
        }
        status();
        redraw();
        return;
    }
    if (app.sketch_done && app.sketch) {
        if (msg == WM_LBUTTONDBLCLK || msg == WM_RBUTTONDOWN) {
            sketch_key(VK_RETURN);
            return;
        }
        if (msg == WM_LBUTTONDOWN) {
            sketch_point(snap(app.mouse, true));
            return;
        }
    }
    if (app.variant == GABLE_LINE && msg == WM_LBUTTONDOWN)
        app.drag_ctrl = (keys & MK_CONTROL) != 0 || keydown(VK_CONTROL);
    if (app.variant && msg == WM_LBUTTONDOWN &&
        extra_click(plane_pending() || app.variant == DORMER || app.variant == FLOAT_DORMER ||
                            app.variant == FRAME_REF
                        ? snap_position(app.mouse, false, (keys & MK_CONTROL) != 0 || keydown(VK_CONTROL),
                                        keydown('S'), false)
                        : app.mouse))
        return;
    if (t == WALK_PATH) {
        if (msg == WM_LBUTTONDOWN) {
            pointer_motion(app.mouse, keys);
            int n = count(get(app.draft_path, "points"));
            if (!n || !app.walk_click_valid || dist(app.mouse, app.last_walk_click) * tool_zoom() >= 8) {
                walk_click(app.end);
                if (count(get(app.draft_path, "points")) > n) {
                    app.last_walk_click = app.mouse;
                    app.walk_click_valid = true;
                }
            }
        } else if (msg == WM_LBUTTONDBLCLK && count(get(app.draft_path, "points")) >= 2)
            media_command(WALK_PATH);
        return;
    }
    if (msg == WM_LBUTTONDBLCLK) {
        if (wall_gesture()) {
            if (app.chain || app.suppress_double) {
                cancel_drag();
                return;
            }
            app.double_wall = true;
            msg = WM_LBUTTONDOWN;
        } else {
            cancel_drag();
            select_one(pick_frame_member(app.mouse, pick(app.mouse)));
            if (is(app.sel, "kind", "text") && note_inline(app.sel))
                return;
            if (!app.sel && room_specification(NULL, room_at(&app.faces, app.mouse)))
                return;
            properties(SPEC);
            return;
        }
    }
    if (opening_tool()) {
        OpeningPlacement c = opening_candidate(NULL, app.mouse, NULL);
        if (!c.wall)
            return;
        if (!c.draft || !c.fit) {
            if (!place_candidate(c))
                notice(L"Choose a clear section of an unlocked wall long enough for this opening.");
            return;
        }
        drop(c.draft);
        app.start = app.end = app.mouse;
        app.snap_active = false;
        app.drag = 1;
        SetCapture(h);
        redraw();
        return;
    }
    if (t == WIRE) {
        app.handle = 0;
        wire_click(app.mouse, (keys & MK_SHIFT) != 0 || keydown(VK_SHIFT));
        if (app.wire_press) {
            app.drag = DRAG_CONNECTION;
            SetCapture(h);
        }
        return;
    }
    if (t == PLACE || t == PAINT_TOOL || t == TEXT_TOOL || t == BREAK_TOOL || t == SITE_POINT) {
        place_at(app.mouse);
        return;
    }
    app.handle = 0;
    if (t == SELECT_TOOL) {
        Json *hit = pick(app.mouse);
        app.last_click = app.mouse;
        app.have_click = true;
        PlanGrips grips = plan_grips();
        int special = grip_hit(&grips, app.mouse);
        if (!special && selection_count() == 1)
            special = dim_grip(app.sel, app.mouse);
        if (!special && selection_count() == 1)
            special = ring_grip(editable_ring(app.sel), app.mouse);
        if (special == GRIP_CONNECT) {
            reset_wiring();
            app.wire_first = app.wire_press = app.wire = app.sel;
            app.handle = GRIP_CONNECT;
            app.drag = DRAG_CONNECTION;
            SetCapture(h);
            redraw();
            return;
        }
        if (special == GRIP_CURVE_A || special == GRIP_CURVE_B) {
            CurveChain c;
            if (!curve_chain(plan(), app.sel, &c))
                return;
            bool last = special == GRIP_CURVE_B;
            int part = last ? c.count - 1 : 0;
            select_one(c.parts[part]);
            special = (last != c.reverse[part]) ? 2 : 1;
        }
        if (!special && (keys & (MK_SHIFT | MK_CONTROL))) {
            app.marquee = (keys & MK_CONTROL) ? 2 : 1;
            app.drag = 1;
            app.start = app.end = app.mouse;
            SetCapture(h);
            return;
        }
        if (app.copy_mode && (selected(hit) || special == GRIP_MOVE)) {
            app.drag_copy = true;
            app.start = app.end = app.mouse;
            app.drag = 1;
            SetCapture(h);
            redraw();
            return;
        }
        // A short clearance can put its label on top of a wall-mounted device.
        bool on_object = hit && hit == app.sel && SAME(entity_group(plan(), hit), "objects");
        if (!special && !on_object && measure_click(app.mouse))
            return;
        app.handle = special;
        V grip_a = pt(app.sel, "a"), grip_b = pt(app.sel, "b");

        if (!app.handle && !app.dim_extensions && selection_count() == 1 &&
            (get(app.sel, "a") || frame_endpoints(app.sel, &grip_a, &grip_b))) {
            if (dist(app.mouse, grip_a) * tool_zoom() < handle_radius() + 4)
                app.handle = 1;
            else if (dist(app.mouse, grip_b) * tool_zoom() < handle_radius() + 4)
                app.handle = 2;
        }
        if (!app.handle && (!selected(hit) || selection_count() == 1))
            hit = pick_frame_member(app.mouse, hit);
        if (!app.handle && (selection_count() <= 1 || !selected(hit)) && hit) {
            int corner = near_corner(&hit, app.mouse);
            if (corner) {
                select_one(hit);
                app.handle = corner;
            }
        }
        if (!app.handle &&
            (!hit || (SAME(entity_group(plan(), hit), "roomTags") && !room_label_hit(hit, app.mouse))))
            app.marquee = 3;
        else if (!app.handle && (!selected(hit) || selection_count() == 1))
            select_one(hit);
        if (!app.handle && get(hit, "curve"))
            select_curve(hit);
        if (!app.handle && hit && hit == get(plan(), "foundation") && selection_count() == 1) {
            update_ui();
            redraw();
            return;
        }
        if (selection_count() == 1 && get(app.sel, "speed")) {
            Json *pts = get(app.sel, "points");
            double best = INFINITY;
            EACH (pts, i) {
                double gap = dist(xy(at(pts, i)), app.mouse);
                if (gap < best) {
                    best = gap;
                    app.picked_frame = i;
                }
            }
        }
        app.start = app.mouse;
        update_ui();
        redraw();
    } else if (wall_gesture()) {
        start_wall_press(false);
    } else if (app.variant == WALL_REGION) {
        app.snap_active = false;
        app.start = app.mouse;
        select_one(NULL);
    } else {
        if (t == STAIR)
            app.drag_ctrl = (keys & MK_CONTROL) != 0 || keydown(VK_CONTROL);
        app.start = snap_position(app.mouse, false, (keys & MK_CONTROL) || keydown(VK_CONTROL), keydown('S'),
                                  (keys & MK_SHIFT) || keydown(VK_SHIFT));
        select_one(NULL);
    }
    if (!wall_gesture())
        app.end = app.start;
    app.drag = 1;
    SetCapture(h);
    redraw();
}
