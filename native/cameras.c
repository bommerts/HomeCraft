#include "desktop.h"

/* Plan coordinates are (x,z) in the model. Elevation is always y. */
V camera_xz(Json *o, const char *key) {
    Json *q = get(o, key);
    return v(num(q, "x"), num(q, "z"));
}
void camera_point(Json *o, const char *key, V q, double height) {
    Json *point0 = put(o, key, node(OBJECT));
    setnum(point0, "x", q.x);
    setnum(point0, "y", height);
    setnum(point0, "z", q.y);
}
Json *camera_defaults(Json *p) {
    return get(settings(p), "cameraDefaults");
}
int isometric_corner(Json *cam) {
    return (int)clamp(num(cam, "iso"), 0, 3);
}
const char *camera_type_name(Json *cam) {
    bool ortho = is(cam, "kind", "orthographic");
    if (is(cam, "view", "wall-elevation"))
        return "Wall Elevation";
    if (is(cam, "view", "section") && flag(cam, "backClipped"))
        return "Back Clipped Cross Section";
    if (get(cam, "section") || is(cam, "view", "section") || is(cam, "view", "elevation"))
        return "Cross Section/Elevation";
    if (is(cam, "view", "floor-overview"))
        return ortho ? "Orthographic Floor Overview" : "Perspective Floor Overview";
    if (is(cam, "view", "isometric")) {
        static const char *const corners[] = {"Isometric - Front Left", "Isometric - Front Right",
                                              "Isometric - Back Right", "Isometric - Back Left"};
        return *id(cam) ? "Isometric Overview" : corners[isometric_corner(cam)];
    }
    if (is(cam, "view", "framing"))
        return ortho ? "Orthographic Framing Overview" : "Perspective Framing Overview";
    if (is(cam, "view", "ortho-overview") || ortho)
        return "Orthographic Full Overview";
    return is(cam, "view", "overview") ? "Perspective Full Overview" : "Full Camera";
}
bool camera_all_floors(Json *cam) {
    bool all =
        !is(cam, "view", "camera") && !is(cam, "view", "floor-overview") && !is(cam, "view", "wall-elevation");
    return option(cam, "allFloors", all);
}
bool camera_on_floor(Json *cam) {
    return camera_all_floors(cam) || !*text(cam, "levelId") || here(cam);
}
void camera_look(Json *p, Json *cam) {
    Json *d = camera_defaults(p);
    bool ortho = is(cam, "kind", "orthographic");
    if (is(cam, "view", "camera"))
        setbool(cam, "shadows", option(d, "cameraShadows", true));
    else if (get(cam, "section")) {
        bool wall = is(cam, "view", "wall-elevation");
        setbool(cam, "poche",
                option(d,
                       wall                       ? "wallPoche"
                       : flag(cam, "backClipped") ? "backClippedPoche"
                                                  : "sectionPoche",
                       true));
        setstr(cam, "backdrop", is(d, wall ? "wallBackdrop" : "sectionBackdrop", "custom") ? "custom" : "plan");
        const char *color = text(d, wall ? "wallBackdropColor" : "sectionBackdropColor");
        setstr(cam, "backdropColor", *color ? color : "#ffffff");
    } else {
        if (ortho)
            setbool(cam, "shadows", option(d, "orthoShadows", true));
        if (is(cam, "view", "floor-overview")) {
            setbool(cam, "poche", option(d, ortho ? "orthoFloorPoche" : "floorPoche", true));
            setbool(cam, "showLowerFloors", option(d, ortho ? "orthoFloorLower" : "floorLower", true));
        }
    }
}
Bounds model_box(Json *p, double *lo, double *hi) {
    /* Fit the building without the terrain, dimensions or camera markers. */
    Bounds box = {0};
    double z0 = grade_height(p) - 30, z1 = 0;
    Json *levels = get(p, "levels"), *walls = get(p, "walls"), *roofs = get(p, "roofPlanes");
    EACH (levels, i) {
        Json *l = at(levels, i);
        z0 = fmin(z0, num(l, "elevation") - num(l, "floorThickness"));
        z1 = fmax(z1, num(l, "elevation") + num(l, "height"));
    }
    EACH (walls, i) {
        Json *w = at(walls, i), *l = find_id(levels, text(w, "levelId"));
        double t = num(w, "thickness") * .5;
        V d = mul(perp(unit(vec(w))), t);
        for (int k = 0; k < 2; k++) {
            V a = pt(w, k ? "b" : "a");
            include(&box, add(a, d));
            include(&box, sub(a, d));
        }
        z1 = fmax(z1, num(l, "elevation") + fmax(num(w, "height"), num(w, "heightB")));
    }
    EACH (roofs, i) {
        Json *r = at(roofs, i), *ring = get(r, "outline");
        EACH (ring, k) {
            V q = xy(at(ring, k));
            include(&box, q);
            z1 = fmax(z1, roof_z(r, q));
        }
    }
    if (!box.valid)
        box = bounds(p, NULL);
    if (lo)
        *lo = z0;
    if (hi)
        *hi = z1;
    return box;
}
static void section_plane(Json *cam) {
    Json *sec = get(cam, "section");
    V d = mul(perp(unit(vec(sec))), num(sec, "look") == -1 ? -1 : 1);
    Json *clip = put(cam, "clip", node(OBJECT));
    camera_point(clip, "normal", d, 0);
    setnum(clip, "constant", -dot(pt(sec, "a"), d));
}
void fit_section(Json *p, Json *cam, double aspect) {
    Json *s = get(cam, "section"), *clip = get(s, "clipY");
    if (!s)
        return;
    V a = pt(s, "a"), u = unit(vec(s)), d = mul(perp(u), num(s, "look") == -1 ? -1 : 1);
    double lo, hi, t0 = 1e10, t1 = -1e10;
    Bounds box = model_box(p, &lo, &hi);
    bool wall = is(cam, "view", "wall-elevation");
    for (int i = 0; i < 4; i++) {
        V q = v(i & 1 ? box.lo.x : box.hi.x, i & 2 ? box.lo.y : box.hi.y);
        double t = dot(sub(q, a), u);
        t0 = fmin(t, t0);
        t1 = fmax(t, t1);
    }
    if (wall || flag(s, "clipSides")) {
        t0 = 0;
        t1 = length(vec(s));
    }
    if (count(clip) == 2) {
        lo = at(clip, 0)->number;
        hi = at(clip, 1)->number;
    }
    double h = fmax(24, hi - lo), w = fmax(24, t1 - t0);
    double height = fmax(h, w / fmax(aspect, .1)) * (wall ? 1.08 : 1.12);
    double y = count(clip) == 2 ? (lo + hi) * .5 : lo - (height - h) * .3 + height * .5;
    V base = add(a, mul(u, (t0 + t1) / 2));
    camera_point(cam, "position", sub(base, mul(d, 24)), y);
    camera_point(cam, "target", add(base, mul(d, 100)), y);
    setnum(cam, "fov", height);
    setbool(cam, "fit", true);
    section_plane(cam);
}
/* A manually framed section keeps its local pan and zoom when its cut
   line moves. Apply the same rigid motion to the eye and the target. */
void reshape_section(Json *cam, V mid, V axis, double width, double aspect, bool preview) {
    Json *s = get(cam, "section");
    V old = mul(add(pt(s, "a"), pt(s, "b")), .5), before = unit(vec(s));
    V half = mul(unit(axis), width * .5);
    double turn = atan2(cross(before, axis), dot(before, axis));
    setpt(s, "a", sub(mid, half));
    setpt(s, "b", add(mid, half));
    unset(cam, "auto");
    if (option(cam, "fit", true) && !preview) {
        fit_section(plan(), cam, aspect);
        return;
    }
    for (int i = 0; i < 2; i++) {
        const char *field0 = i ? "target" : "position";
        V p = camera_xz(cam, field0);
        double y = num(get(cam, field0), "y");
        camera_point(cam, field0, add(mid, rotate(sub(p, old), turn)), y);
    }
    section_plane(cam);
}
static bool same_line(V a, V b, V c) {
    V u = unit(sub(b, a)), d = unit(sub(c, b));
    return dot(u, d) > .99995;
}
static Json *wall_section(Json *p, Json *level, V q, V towards, const Faces *f, V edge[2]) {
    int room = f ? room_at(f, q) : -1;
    if (room < 0)
        return NULL;
    Room r = f->room[room];
    int best = -1, nearest = -1;
    double first = 1e12, minimum = 1e12;
    for (int i = 0; i < r.n; i++) {
        V a = r.p[i], b = r.p[(i + 1) % r.n], u = sub(b, a);
        double den = cross(towards, u), dist0 = dist(q, closest(q, a, b));
        if (dist0 < minimum) {
            minimum = dist0;
            nearest = i;
        }
        if (fabs(den) < 1e-8 || length(towards) < 12)
            continue;
        double t = cross(sub(a, q), u) / den, s = cross(sub(a, q), towards) / den;
        if (t > 1e-7 && t < first && s >= -.00001 && s <= 1.00001) {
            first = t;
            best = i;
        }
    }
    if (best < 0)
        best = nearest;
    if (best < 0)
        return NULL;
    int i0 = best, i1 = (best + 1) % r.n;
    for (int k = 0; k < r.n && same_line(r.p[(i0 + r.n - 1) % r.n], r.p[i0], r.p[i1]); k++)
        i0 = (i0 + r.n - 1) % r.n;
    for (int k = 0; k < r.n && same_line(r.p[i0], r.p[i1], r.p[(i1 + 1) % r.n]); k++)
        i1 = (i1 + 1) % r.n;
    V a = r.p[i0], b = r.p[i1], u = unit(sub(b, a)), n = perp(u), mid = mul(add(a, b), .5);
    if (dist(a, b) < 6)
        return NULL;
    if (edge) {
        edge[0] = a;
        edge[1] = b;
    }
    int look = dot(sub(q, a), n) < 0 ? 1 : -1;
    double depth = fmax(6, fabs(dot(sub(q, a), n)));
    double thick = number(settings(p), "interiorWallThickness", 4.5), err = 2;
    for (int i = 0; i < f->edges; i++) {
        Stretch e = f->edge[i];
        double w = num(e.wall, "thickness");
        double delta = fabs(dist(closest(mid, e.a, e.b), mid) - w / 2);
        if (delta < err) {
            thick = w;
            err = delta;
        }
    }
    V offset = mul(n, -look * depth);
    Json *s = node(OBJECT);
    setpt(s, "a", sub(add(a, offset), mul(u, .25)));
    setpt(s, "b", add(add(b, offset), mul(u, .25)));
    setnum(s, "look", look);
    setnum(s, "backClip", depth + thick + 2);
    setbool(s, "clipSides", true);
    Json *clip = put(s, "clipY", node(ARRAY));
    double base = num(level, "elevation");
    push_number(clip, base - .5);
    push_number(clip, base + ceiling_base(f, room, num(level, "height")) + .5);
    if (*id(r.tag))
        setstr(s, "roomId", id(r.tag));
    return s;
}
static void letter_label(char label[24], int index) {
    int k = 23;
    label[k] = 0;
    while (index > 0) {
        --index;
        label[--k] = (char)('A' + index % 26);
        index /= 26;
    }
    memmove(label, label + k, 24u - (size_t)k);
}
static bool used_camera_value(Json *cams, Json *exclude, const char *key, const char *value) {
    EACH (cams, i) {
        Json *c = at(cams, i);
        if (c != exclude && !_stricmp(text(c, key), value))
            return true;
    }
    return false;
}
static void unique_camera(Json *p, Json *cam, const char *base) {
    bool section = is(cam, "view", "section"), wall = is(cam, "view", "wall-elevation");
    Json *cams = get(p, "cameras");
    char name[256], label[24] = "";
    for (int i = 1; i <= count(cams) + 1; i++) {
        if (section) {
            letter_label(label, i);
            snprintf(name, sizeof name, "Section %s", label);
        } else {
            if (wall)
                snprintf(label, sizeof label, "%d", i);
            format_utf8(name, sizeof name, "%.220s %d", base, i);
        }
        if (!used_camera_value(cams, cam, "name", name) &&
            (!*label || !used_camera_value(cams, cam, "label", label)))
            break;
    }
    if (*label)
        setstr(cam, "label", label);
    setstr(cam, "name", name);
}
void name_camera_copy(Json *p, Json *camera) {
    Json *cams = get(p, "cameras");
    const char *base = is(camera, "view", "camera")           ? "Camera"
                       : is(camera, "view", "floor-overview") ? "Floor Overview"
                       : is(camera, "view", "isometric")      ? "Isometric"
                       : is(camera, "view", "wall-elevation") ? "Wall Elevation"
                       : is(camera, "view", "elevation")      ? "Elevation"
                       : is(camera, "view", "section")        ? "Section"
                       : is(camera, "view", "framing")        ? "Framing Overview"
                       : is(camera, "kind", "orthographic")   ? "Orthographic Overview"
                                                              : "Overview";
    char name[96];
    for (int i = 1; i <= count(cams) + 1; i++) {
        snprintf(name, sizeof name, "%s %d", base, i);
        if (!used_camera_value(cams, camera, "name", name))
            break;
    }
    setstr(camera, "name", name);
    if (get(camera, "section")) {
        setbool(camera, "fit", false);
        if (*text(camera, "label")) {
            char label[24];
            for (int i = 1; i <= count(cams) + 1; i++) {
                letter_label(label, i);
                if (!used_camera_value(cams, camera, "label", label))
                    break;
            }
            setstr(camera, "label", label);
        }
    }
}
static Json *section_data(V a, V b, V center) {
    Json *sec = node(OBJECT);
    setpt(sec, "a", a);
    setpt(sec, "b", b);
    setnum(sec, "look", dot(perp(unit(sub(b, a))), sub(center, a)) < -.000001 ? -1 : 1);
    return sec;
}
static Json *make_camera(Json *p, Json *level, int cmd, V a, V b, const Faces *faces, double aspect,
                         bool preview, V edge[2]) {
    if (cmd != CAM_WALL && dist(a, b) < (preview ? 1 : 12))
        return NULL;
    Json *defs = camera_defaults(p);
    if (cmd == CAM_PLACE) {
        Json *cam = preview ? node(OBJECT) : create(p, "cameras", id(level));
        double eye = number(defs, "eyeHeight", 60),
               pitch = clamp(number(defs, "pitch", 0) * PI / 180, -1.45, 1.45);
        if (!preview) {
            double surface0 = walk_base_at(p, level, a);
            eye += surface0 - num(level, "elevation");
        }
        double h = num(level, "elevation") + eye;
        setstr(cam, "view", "camera");
        setstr(cam, "kind", "perspective");
        camera_point(cam, "position", a, h);
        camera_point(cam, "target", b, h + dist(a, b) * tan(pitch));
        setnum(cam, "fov", number(defs, "fov", 55));
        setnum(cam, "eyeHeight", eye);
        if (preview) {
            setbool(cam, "noLabel", true);
            return cam;
        }
        camera_look(p, cam);
        unique_camera(p, cam, "Camera");
        return cam;
    }
    bool wall = cmd == CAM_WALL;
    Json *s = NULL;
    if (wall) {
        s = wall_section(p, level, a, sub(b, a), faces, edge);
        if (!s)
            return NULL;
    } else {
        Bounds box = model_box(p, NULL, NULL);
        if (cmd == CAM_BACK_CLIP) {
            V axis = mul(perp(unit(sub(b, a))), -1);
            double half = 120;
            for (int i = 0; i < 4; i++) {
                V q = v(i & 1 ? box.lo.x : box.hi.x, i & 2 ? box.lo.y : box.hi.y);
                half = fmax(half, fabs(dot(sub(q, a), axis)) + 24);
            }
            s = section_data(sub(a, mul(axis, round(half))), add(a, mul(axis, round(half))), b);
            setnum(s, "backClip", round(dist(a, b) * 100) / 100);
        } else {
            s = section_data(a, b, mul(add(box.lo, box.hi), .5));
            if (num(defs, "sectionBackClip") > 0)
                setnum(s, "backClip", num(defs, "sectionBackClip"));
        }
        if (flag(defs, "sectionClipSides"))
            setbool(s, "clipSides", true);
    }
    Json *cam = preview ? node(OBJECT) : create(p, "cameras", wall ? id(level) : NULL);
    setstr(cam, "view", wall ? "wall-elevation" : "section");
    setstr(cam, "kind", "orthographic");
    put(cam, "section", s);
    if (cmd == CAM_BACK_CLIP)
        setbool(cam, "backClipped", true);
    if (preview) {
        setbool(cam, "noLabel", true);
        return cam;
    }
    camera_look(p, cam);
    unique_camera(p, cam, "Wall Elevation");
    fit_section(p, cam, aspect);
    return cam;
}
Json *new_camera(Json *p, Json *level, int cmd, V a, V b, const Faces *faces, double aspect) {
    return make_camera(p, level, cmd, a, b, faces, aspect, false, NULL);
}
Json *walk_camera(Json *walk, Route *r, double time) {
    if (!walk || !r || r->controls < 2 || r->duration <= 0)
        return NULL;
    V3 eye, target;
    route_seek(plan(), walk, r, time, 30, &eye, &target);
    Json *frame = node(OBJECT), *l = find_id(get(plan(), "levels"), text(walk, "levelId"));
    setstr(frame, "view", "camera");
    setstr(frame, "kind", "perspective");
    setstr(frame, "levelId", id(l));
    camera_point(frame, "position", v(eye.x, eye.z), eye.y);
    camera_point(frame, "target", v(target.x, target.z), target.y);
    setnum(frame, "eyeHeight", round((eye.y - num(l, "elevation")) * 100) / 100);
    setnum(frame, "fov", number(walk, "fov", 55));
    return frame;
}
bool save_walk_camera(Json *frame) {
    if (!frame || !camera_usable(frame) || !find_id(get(plan(), "levels"), text(frame, "levelId")))
        return false;
    Json *cam = create(plan(), "cameras", text(frame, "levelId"));
    if (!cam)
        return false;
    merge_fields(cam, frame);
    unique_camera(plan(), cam, "Camera");
    camera_look(plan(), cam);
    char key[256];
    snprintf(key, sizeof key, "%s", id(cam));
    changed(true);
    return open_camera(find_id(get(plan(), "cameras"), key));
}
Json *camera_preview(int cmd, V a, V b, V edge[2]) {
    return make_camera(plan(), floor_data(), cmd, a, b, &app.faces, 1, true, edge);
}
double camera_scale(void) {
    return fmax(1.2, 22. / (18 * fmax(.01, tool_zoom())));
}
Json *auto_elevation(Json *p, int side, double aspect) {
    static const char *const sides[] = {"front", "right", "back", "left"};
    static const char *const labels[] = {"F", "R", "B", "L"};
    static const char *const names[] = {"Front Elevation", "Right Elevation", "Back Elevation",
                                        "Left Elevation"};
    if (side < 0 || side >= 4 || !count(get(p, "walls")))
        return NULL;
    Bounds box = model_box(p, NULL, NULL);
    V center = mul(add(box.lo, box.hi), .5), u = rotate(v(1, 0), -side * PI / 2), n = perp(u),
      span = mul(sub(box.hi, box.lo), .5);
    V mid = add(center, mul(n, 120 + fabs(dot(n, span)))), half = mul(u, 24 + fabs(dot(u, span)));
    V a = sub(mid, half), b = add(mid, half);
    a = v(round(a.x), round(a.y));
    b = v(round(b.x), round(b.y));
    Json *list = get(p, "cameras"), *cam = NULL;
    EACH (list, i)
        if (is(at(list, i), "auto", sides[side]) && is(at(list, i), "view", "elevation")) {
            cam = at(list, i);
            break;
        }
    Json *s = get(cam, "section");
    if (s && dist(a, pt(s, "a")) < .01 && dist(b, pt(s, "b")) < .01)
        return cam;
    if (!cam) {
        cam = create(p, "cameras", NULL);
        setstr(cam, "kind", "orthographic");
        setstr(cam, "view", "elevation");
        setstr(cam, "name", names[side]);
        setstr(cam, "label", labels[side]);
        setstr(cam, "auto", sides[side]);
    }
    put(cam, "section", section_data(a, b, center));
    if (!s)
        camera_look(p, cam);
    fit_section(p, cam, aspect);
    return cam;
}
void camera_paste(Json *p, Json *o, Json *src) {
    render_copy_camera(p, o, src);
    unset(o, "auto");
    Json *levels = get(p, "levels"), *from = find_id(levels, text(src, "levelId")),
         *to = find_id(levels, text(o, "levelId"));
    double dy = from && to ? num(to, "elevation") - num(from, "elevation") : 0;
    Json *a = get(o, "position"), *b = get(o, "target"), *clip = property(o, "section.clipY");
    setnum(a, "y", num(a, "y") + dy);
    setnum(b, "y", num(b, "y") + dy);
    EACH (clip, i)
        update_number(at(clip, i), at(clip, i)->number + dy);
    Json *notes = get(o, "notes");
    EACH (notes, i) {
        Json *n = at(notes, i);
        for (int j = 0; j < 2; j++) {
            Json *q = get(n, j ? "b" : "a");
            if (q)
                setnum(q, "y", num(q, "y") + dy);
        }
    }
    char base[240];
    format_utf8(base, sizeof base, "%.218s", text(src, "name"));
    char *space = strrchr(base, ' ');
    if (space && space[1] && strspn(space + 1, "0123456789") == strlen(space + 1))
        *space = 0;
    unique_camera(p, o, *base ? base : "Camera");
}

static void default_id(Json *o, const char *prefix, const char *base, int n) {
    char tmp[64];
    if (!*id(o)) {
        snprintf(tmp, sizeof tmp, "%s%d", prefix, n);
        setstr(o, "id", tmp);
    }
    if (!*text(o, "name")) {
        snprintf(tmp, sizeof tmp, "%s %d", base, n);
        setstr(o, "name", tmp);
    }
}
static double camera_number(Json *v0, double fallback) {
    if (!v0)
        return fallback;
    if (v0->kind == NUMBER)
        return v0->number;
    const char *s = str(v0);
    char *end;
    double x = strtod(s, &end);
    if (end == s || !isfinite(x))
        return fallback;
    return end[strspn(end, " \t\n\r")] ? fallback : x;
}
static void camera_coords(Json *q, double x, double y, double z) {
    if (!q || q->kind != OBJECT)
        return;
    setnum(q, "x", camera_number(get(q, "x"), x));
    setnum(q, "y", camera_number(get(q, "y"), y));
    if (isfinite(z))
        setnum(q, "z", camera_number(get(q, "z"), z));
}
static void camera_optional(Json *o, const char *key) {
    Json *value = get(o, key);
    if (!value || value->kind == NUMBER)
        return;
    double v0 = camera_number(value, NAN);
    if (isfinite(v0))
        setnum(o, key, v0);
    else
        unset(o, key);
}
static void clean_walk_point(Json *q) {
    camera_coords(q, 0, 0, NAN);
    Json *key = get(q, "key");
    if (!key)
        return;
    if (key->kind == OBJECT) {
        for (int i = count(key) - 1; i >= 0; i--) {
            Json *field0 = at(key, i);
            const char *name = field0->key;
            bool positive = SAME(name, "pause") || SAME(name, "speed");
            double value = camera_number(field0, NAN);
            if (!isfinite(value) ||
                (positive ? value <= 0
                          : !SAME(name, "eyeHeight") && !SAME(name, "pitch") && !SAME(name, "angle")))
                remove_at(key, i);
            else if (field0->kind != NUMBER)
                setnum(key, name, value);
        }
    }
    if (key->kind != OBJECT || !count(key))
        unset(q, "key");
}
void normalize_cameras(Json *p, bool loading) {
    Json *cams = get(p, "cameras"), *levels = get(p, "levels"), *paths = get(p, "walkPaths");
    for (int i = count(cams) - 1; i >= 0; i--) {
        Json *c = at(cams, i), *l = find_id(levels, text(c, "levelId"));
        if (c->kind != OBJECT || (*text(c, "levelId") && !l)) {
            remove_at(cams, i);
            continue;
        }
        Json *a = get(c, "position"), *b = get(c, "target"), *s = get(c, "section");
        bool ortho = is(c, "kind", "orthographic");
        if (loading) {
            default_id(c, "cam", "Camera", i + 1);
            if (!ortho)
                setstr(c, "kind", "perspective");
            if (!a || a->kind != OBJECT) {
                camera_point(c, "position", v(0, 0), 60);
                a = get(c, "position");
            }
            camera_coords(a, 0, 60, 0);
            if (!b || b->kind != OBJECT) {
                camera_point(c, "target", add(camera_xz(c, "position"), v(100, 0)), num(a, "y"));
                b = get(c, "target");
            }
            camera_coords(b, num(a, "x") + 100, num(a, "y"), num(a, "z"));
            camera_optional(c, "fov");
            camera_optional(c, "eyeHeight");
            camera_optional(c, "clipWithin");
            if (s && s->kind == OBJECT) {
                camera_coords(get(s, "a"), 0, 0, NAN);
                camera_coords(get(s, "b"), 0, 0, NAN);
                camera_optional(s, "look");
                camera_optional(s, "backClip");
            }
            if (num(c, "fov") <= 0)
                setnum(c, "fov", ortho ? 480 : 55);
            if (!*text(c, "view")) {
                /* Older native files stored a unit look vector for walkthrough views. */
                double range =
                    hypot(dist(camera_xz(c, "position"), camera_xz(c, "target")), num(a, "y") - num(b, "y"));
                setstr(c, "view",
                       ortho ? (s ? "section" : "ortho-overview")
                             : (l || range <= 1.01 ? "camera" : "overview"));
            }
        }
        if (is(c, "view", "camera") && l && get(c, "eyeHeight")) {
            double y = num(l, "elevation") + num(c, "eyeHeight");
            if (fabs(num(a, "y") - y) > 1e-6) {
                setnum(b, "y", y + num(b, "y") - num(a, "y"));
                setnum(a, "y", y);
            }
        }
        if (s && s->kind == OBJECT && length(vec(s)) > .0001) {
            if (num(s, "look") != -1)
                setnum(s, "look", 1);
            Json *clip = get(s, "clipY");
            if (clip && (count(clip) != 2 || at(clip, 0)->kind != NUMBER || at(clip, 1)->kind != NUMBER ||
                         at(clip, 0)->number >= at(clip, 1)->number))
                unset(s, "clipY");
            section_plane(c);
        } else if (s)
            unset(c, "section");
    }
    for (int i = count(paths) - 1; i >= 0; i--) {
        Json *path0 = at(paths, i), *points = get(path0, "points");
        if (path0->kind != OBJECT || !points || points->kind != ARRAY) {
            remove_at(paths, i);
            continue;
        }
        if (loading) {
            default_id(path0, "wp", "Path", i + 1);
            if (!*text(path0, "levelId"))
                setstr(path0, "levelId", id(at(levels, 0)));
            setnum(path0, "eyeHeight", camera_number(get(path0, "eyeHeight"), 60));
            setnum(path0, "speed", fmax(1, camera_number(get(path0, "speed"), 36)));
            camera_optional(path0, "pitch");
            camera_optional(path0, "fov");
            camera_optional(path0, "focusHeight");
            if (get(path0, "focus") && get(path0, "focus")->kind != OBJECT)
                unset(path0, "focus");
            camera_coords(get(path0, "focus"), 0, 0, NAN);
            for (int j = count(points) - 1; j >= 0; j--) {
                Json *q = at(points, j);
                if (q->kind == OBJECT)
                    clean_walk_point(q);
                if (q->kind != OBJECT || fabs(num(q, "x")) >= 1e7 || fabs(num(q, "y")) >= 1e7) {
                    remove_at(points, j);
                    continue;
                }
            }
        }
        if (count(points) < 2 || points->kind != ARRAY || !find_id(levels, text(path0, "levelId")))
            remove_at(paths, i);
    }
}
bool facing_span(Stretch e, V eye) {
    int side = outside_span(e);
    if (!side || is(e.wall, "kind", "divider") || is(e.wall, "kind", "slab-footing") ||
        is(e.wall, "kind", "railing") || is(e.wall, "kind", "deck-railing"))
        return false;
    V n = mul(perp(unit(sub(e.b, e.a))), side);
    return dot(n, sub(eye, e.a)) > num(e.wall, "thickness") * .5 + 1;
}
bool behind_wall(Json *o, Json *w) {
    if (num(o, "elevation") < 30 && num(o, "height") < 80)
        return false;
    V d = vec(w), v0 = sub(xy(o), pt(w, "a"));
    double square = dot(d, d);
    if (square < 1e-6)
        return false;
    double t = dot(v0, d) / square;
    if (t < -.05 || t > 1.05)
        return false;
    double reach = (num(w, "thickness") + fmin(num(o, "width"), num(o, "depth"))) * .5 + 2;
    return length(sub(v0, mul(d, t))) <= reach;
}
double near_plane(bool walk, double distance, Json *camera) {
    if (num(camera, "clipWithin") > 0)
        return clamp(num(camera, "clipWithin"), .1, 1e6);
    return walk ? 2 : fmax(1, distance * .08);
}

bool camera_drag(Json *o, int handle, V start, V dest, bool shift, bool preview) {
    if (!get(o, "position") || !get(o, "target"))
        return false;
    V a = camera_xz(o, "position"), b = camera_xz(o, "target");
    double y0 = num(get(o, "position"), "y"), y1 = num(get(o, "target"), "y");
    Json *s = get(o, "section");
    V delta = sub(dest, start);
    if (s) {
        V first = pt(s, "a"), last = pt(s, "b");
        if (handle == 1 || handle == 2) {
            if (!is(o, "view", "section") || dist(dest, pt(s, handle == 1 ? "b" : "a")) < 12)
                return false;
            if (handle == 1)
                first = dest;
            else
                last = dest;
        } else if (!handle || handle == GRIP_MOVE) {
            first = add(first, delta);
            last = add(last, delta);
        } else
            return false;
        reshape_section(o, mul(add(first, last), .5), sub(last, first), dist(first, last),
                        app.height ? (double)app.width / app.height : 1.5, preview);
        return true;
    }
    if (handle == GRIP_ROTATE) {
        V d = sub(dest, a);
        if (length(d) < .01)
            return false;
        double angle = atan2(d.y, d.x);
        if (!shift)
            angle = floor(angle * 12 / PI + .5) * PI / 12;
        b = add(a, rotate(v(dist(a, b), 0), angle));
    } else if (handle == 1 || handle == 2) {
        double range = fmax(1, dist(a, b));
        if (handle == 1)
            a = dest;
        else
            b = dest;
        if (dist(a, b) < 12)
            return false;
        y1 = y0 + (y1 - y0) * dist(a, b) / range;
    } else if (!handle || handle == GRIP_MOVE) {
        a = add(a, delta);
        b = add(b, delta);
    } else
        return false;
    if (!preview && is(o, "view", "camera") && dist(a, camera_xz(o, "position")) > .00001) {
        Json *l = find_id(get(plan(), "levels"), text(o, "levelId"));
        if (l) {
            double change = walk_base_at(plan(), l, a) - walk_base_at(plan(), l, camera_xz(o, "position"));
            y0 += change;
            y1 += change;
            setnum(o, "eyeHeight", y0 - num(l, "elevation"));
        }
    }
    camera_point(o, "position", a, y0);
    camera_point(o, "target", b, y1);
    return true;
}
