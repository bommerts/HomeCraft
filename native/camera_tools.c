#include "desktop.h"
static double view_aspect(void) {
    return app.width && app.height ? (double)app.width / app.height : 1.5;
}
void camera_default_page(const wchar_t *page) {
    const Setting fields[] = {
        {L"Camera", "bumpWalls", L"Stop at walls", CHECK_BOX, 1},
        {L"Camera", "alwaysShowActive", L"Show active view in plan", CHECK_BOX, 1},
        {L"Camera", "eyeHeight", L"Eye height", DISTANCE, 60, -12000, 12000},
        {L"Camera", "fov", L"Field of view (degrees)", REAL_VALUE, 55, 5, 150},
        {L"Camera", "pitch", L"Tilt (degrees)", REAL_VALUE, 0, -80, 80},
        {L"Camera", "cameraShadows", L"Show shadows", CHECK_BOX, 1},
        {L"Overviews", "floorFov", L"Floor view angle (degrees)", REAL_VALUE, 50, 5, 150},
        {L"Overviews", "floorLower", L"Show lower floors", CHECK_BOX, 1},
        {L"Overviews", "floorPoche", L"Fill cut surfaces", CHECK_BOX, 1},
        {L"Overviews", "orthoShadows", L"Orthographic shadows", CHECK_BOX, 1},
        {L"Overviews", "orthoFloorLower", L"Lower floors in ortho", CHECK_BOX, 1},
        {L"Overviews", "orthoFloorPoche", L"Fill cuts in ortho", CHECK_BOX, 1},
        {L"Sections", "sectionPoche", L"Fill cut surfaces", CHECK_BOX, 1},
        {L"Sections", "sectionBackClip", L"Back clip (0 for none)", DISTANCE, 0, 0, 1e6},
        {L"Sections", "sectionClipSides", L"Clip at line ends", CHECK_BOX},
        {L"Sections", "sectionBackdrop", L"Backdrop", CHOICE, 0, 0, 0, "plan=Paper|custom=Custom color"},
        {L"Sections", "sectionBackdropColor", L"Custom color", HEX_COLOR, 0, 0, 0, "#ffffff"},
        {L"Sections", "backClippedPoche", L"Fill back-clipped cuts", CHECK_BOX, 1},
        {L"Wall elevations", "wallPoche", L"Fill cut surfaces", CHECK_BOX, 1},
        {L"Wall elevations", "wallBackdrop", L"Backdrop", CHOICE, 0, 0, 0, "plan=Paper|custom=Custom color"},
        {L"Wall elevations", "wallBackdropColor", L"Custom color", HEX_COLOR, 0, 0, 0, "#ffffff"},
        {L"Walkthrough", "pathEyeHeight", L"Eye height", DISTANCE, 60, -12000, 12000},
        {L"Walkthrough", "pathSpeed", L"Speed (inches per second)", REAL_VALUE, 36, 1, 2400},
    };
    Json *d = camera_defaults(plan()), *draft = d ? copy(d) : node(OBJECT);
    Inspector ui = {L"Camera and View Defaults", draft, fields, COUNT(fields), NULL, page};
    if (inspect_settings(&ui)) {
        put(settings(plan()), "cameraDefaults", draft);
        changed(true);
    } else
        drop(draft);
}
static void camera_values(Json *c, Json *e) {
    Json *s = get(c, "section"), *clip = get(s, "clipY");
    V a = camera_xz(c, "position"), b = camera_xz(c, "target"), d = sub(b, a);
    double y = num(get(c, "position"), "y"), rise = num(get(c, "target"), "y") - y;
    Json *l = find_id(get(plan(), "levels"), text(c, "levelId"));
    setnum(e, "eyeHeight", y - num(l, "elevation"));
    setnum(e, "_distance", length(d));
    setnum(e, "_pitch", atan2(rise, length(d)));
    if (s)
        d = mul(perp(vec(s)), num(s, "look") == -1 ? -1 : 1);
    setnum(e, "_angle", atan2(-d.y, d.x));
    setnum(e, "_width", length(vec(s)));
    V mid = mul(add(pt(s, "a"), pt(s, "b")), .5);
    setnum(e, "_centerX", mid.x);
    setnum(e, "_centerY", mid.y);
    setbool(e, "_clipY", count(clip) == 2);
    setnum(e, "_minY", count(clip) == 2 ? at(clip, 0)->number : 0);
    setnum(e, "_maxY", count(clip) == 2 ? at(clip, 1)->number : 96);
}
bool camera_edit_fields(Json *cam, Json *edits) {
    Json *s = get(cam, "section");
    if (!*text(edits, "name") || num(edits, "fov") <= 0)
        return false;
    if (s && flag(edits, "_clipY") && num(edits, "_minY") >= num(edits, "_maxY"))
        return false;
    V old = camera_xz(cam, "position");
    double old_height = num(get(cam, "position"), "y"), old_fov = num(cam, "fov");
    bool was_fit = option(cam, "fit", true);
    Json *defaults = node(OBJECT);
    camera_values(cam, defaults);
    bool rotate0 = fabs(num(edits, "_angle") - num(defaults, "_angle")) > 1e-6;
    double h = num(edits, "_angle");
    V d = v(cos(h), -sin(h));
    EACH (edits, i) {
        Json *field0 = at(edits, i);
        if (field0->key[0] != '_' && (!SAME(field0->key, "eyeHeight") || is(cam, "view", "camera")))
            put(cam, field0->key, copy(field0));
    }
    s = get(cam, "section");
    if (get(cam, "allFloors") && !flag(cam, "allFloors") && !*text(cam, "levelId"))
        setstr(cam, "levelId", level_id());
    if (s) {
        V current = mul(add(pt(s, "a"), pt(s, "b")), .5);
        V mid = v(number(edits, "_centerX", current.x), number(edits, "_centerY", current.y));
        double width = number(edits, "_width", length(vec(s)));
        if (was_fit && fabs(num(cam, "fov") - old_fov) > .0001)
            setbool(cam, "fit", false);
        if (flag(edits, "_clipY")) {
            Json *clip = put(s, "clipY", node(ARRAY));
            push_number(clip, num(edits, "_minY"));
            push_number(clip, num(edits, "_maxY"));
        } else
            unset(s, "clipY");
        if (rotate0 || fabs(length(vec(s)) - width) > .0001 || dist(current, mid) > .0001)
            reshape_section(cam, mid, mul(perp(d), num(s, "look") == -1 ? 1 : -1), fmax(1, width),
                            view_aspect(), false);
        else if (option(cam, "fit", true))
            fit_section(plan(), cam, view_aspect());
    } else {
        Json *l = find_id(get(plan(), "levels"), text(cam, "levelId"));
        double y = num(l, "elevation") + num(edits, "eyeHeight"), run = fmax(.0001, num(edits, "_distance"));
        V q = camera_xz(cam, "position");
        camera_point(cam, "position", q, y);
        if (dist(old, q) > 1e-5 || fabs(num(edits, "_pitch") - num(defaults, "_pitch")) > .000001 || rotate0 ||
            fabs(run - num(defaults, "_distance")) > .0001)
            camera_point(cam, "target", add(q, mul(d, run)),
                         y + tan(clamp(num(edits, "_pitch"), -1.57079, 1.57079)) * run);
        else
            setnum(get(cam, "target"), "y", num(get(cam, "target"), "y") + y - old_height);
    }
    drop(defaults);
    return true;
}
typedef struct {
    Json *initial;
    Inspector *ui;
    double height;
    bool fit;
} CameraForm;
static void camera_controls(HWND h, Json *changes, void *context) {
    CameraForm *form = context;
    Json *draft = inspector_draft(form->initial, changes);
    form->ui->validation_error = NULL;
    enable_inspector_field(h, "backdropColor", is(draft, "backdrop", "custom"));
    enable_inspector_field(h, "label", !flag(draft, "noLabel"));
    if (!*trim_field(draft, "name"))
        form->ui->validation_error = L"Enter a view name.";
    if (get(draft, "section")) {
        bool clip = flag(draft, "_clipY");
        enable_inspector_field(h, "_minY", clip);
        enable_inspector_field(h, "_maxY", clip);
        if (clip && num(draft, "_minY") >= num(draft, "_maxY"))
            form->ui->validation_error = L"Enter a top elevation above the bottom.";
        if (fabs(num(draft, "fov") - form->height) > 1e-6) {
            setbool(draft, "fit", false);
            sync_inspector_field(h, form->initial, changes, draft, "fit");
        } else if (!form->fit && flag(draft, "fit")) {
            setnum(draft, "fov", num(form->initial, "fov"));
            sync_inspector_field(h, form->initial, changes, draft, "fov");
        }
        form->height = num(draft, "fov");
        form->fit = option(draft, "fit", true);
    }
    drop(draft);
}
static bool camera_dialog(Json *c) {
    Json *draft = copy(c), *s = get(c, "section");
    bool ortho = is(c, "kind", "orthographic"), walk = is(c, "view", "camera");
    if (!*text(c, "name"))
        setstr(draft, "name", s ? "Section" : walk ? "Camera" : "Overview");
    unset(draft, "notes");
    camera_values(c, draft);
    Json *look = copy(draft);
    render_specification(c, look, NULL);
    Setting f[40];
    int n = 0;
    f[n++] = (Setting){L"View", "name", L"Name", LABEL};
    f[n++] = (Setting){L"View", "label", L"Plan label", LABEL};
    f[n++] = (Setting){L"View", "noLabel", L"Hide label in plan", CHECK_BOX};
    if (s || walk)
        f[n++] = (Setting){L"View", "allFloors", L"Marker on all floors", CHECK_BOX, camera_all_floors(c)};
    f[n++] = (Setting){L"View", "shadows", L"Show shadows", CHECK_BOX, !s};
    f[n++] = (Setting){L"View", "sunlight", L"Sunlight", CHECK_BOX, 1};
    f[n++] = (Setting){L"View", "hideFacing", L"Hide facing exterior walls", CHECK_BOX};
    f[n++] = (Setting){L"View",
                       "backdrop",
                       L"Background",
                       CHOICE,
                       0,
                       0,
                       0,
                       s ? "plan=Paper|custom=Custom color" : "sky=Sky|plan=Paper|custom=Custom color"};
    f[n++] = (Setting){L"View", "backdropColor", L"Custom color", HEX_COLOR, 0, 0, 0, "#ffffff"};
    f[n++] = (Setting){L"Position", "_angle", L"Camera angle", DEGREES, 0, -360, 360};
    if (s) {
        f[n++] = (Setting){L"Position", "_centerX", L"Cut midpoint X", DISTANCE, 0, -1e7, 1e7};
        f[n++] = (Setting){L"Position", "_centerY", L"Cut midpoint Y", DISTANCE, 0, -1e7, 1e7};
    }
    if (!s) {
        f[n++] = (Setting){L"Position", "position.x", L"Camera X", DISTANCE, 0, -1e7, 1e7};
        f[n++] = (Setting){L"Position", "position.z", L"Camera Y in plan", DISTANCE, 0, -1e7, 1e7};
        f[n++] = (Setting){L"Position", "eyeHeight", L"Height above floor", DISTANCE, 60, -1e6, 1e6};
        f[n++] = (Setting){L"Position", "_distance", L"Look distance in plan", POSITIVE, 100, .00001, 1e7};
        f[n++] = (Setting){L"Position", "_pitch", L"Tilt", DEGREES, 0, -89.999, 89.999};
        if (!ortho)
            f[n++] = (Setting){L"Position", "clipWithin", L"Near clip distance", DISTANCE, 2, .1, 12000};
    }
    f[n++] = ortho ? (Setting){L"Position", "fov", L"View height", POSITIVE, 480, 1, 1e7}
                   : (Setting){L"Position", "fov", L"Field of view (degrees)", REAL_VALUE, 55, 5, 150};
    if (is(c, "view", "floor-overview"))
        f[n++] = (Setting){L"Position", "showLowerFloors", L"Show lower floors", CHECK_BOX, 1};
    if (s || is(c, "view", "floor-overview"))
        f[n++] = (Setting){L"Position", "poche", L"Fill cut surfaces", CHECK_BOX, 1};
    if (s) {
        f[n++] = (Setting){L"Clipping", "fit", L"Fit model to window", CHECK_BOX, 1};
        f[n++] = (Setting){L"Clipping", "section.backClip", L"Back clip (0 for none)", DISTANCE, 0, 0, 1e6};
        f[n++] = (Setting){L"Clipping", "section.clipSides", L"Clip at line ends", CHECK_BOX};
        f[n++] = (Setting){L"Clipping", "_width", L"Cut line length", POSITIVE, 240, 1, 1e6};
        f[n++] = (Setting){L"Clipping", "_clipY", L"Limit elevation", CHECK_BOX};
        f[n++] = (Setting){L"Clipping", "_minY", L"Bottom", DISTANCE, 0, -1e6, 1e6};
        f[n++] = (Setting){L"Clipping", "_maxY", L"Top", DISTANCE, 96, -1e6, 1e6};
    }
    f[n++] = (Setting){L"Navigation", "moveStep", L"Move step (0 for automatic)", DISTANCE, 0, 0, 5000};
    f[n++] = (Setting){L"Navigation", "rotateStep", L"Rotation step (degrees)", REAL_VALUE, 5, .01, 180};
    wchar_t title[128], camera_name[96];
    wide(camera_name, COUNT(camera_name), camera_type_name(c));
    swprintf(title, COUNT(title), L"%ls Specification", camera_name);
    Json *changes = node(OBJECT);
    CameraForm form = {.initial = look, .height = num(look, "fov"), .fit = option(look, "fit", true)};
    Inspector ui = {
        .title = title,
        .target = changes,
        .fields = f,
        .count = n,
        .defaults = look,
        .context = &form,
        .on_edit = camera_controls,
        .help = L"Set the view direction and camera height under Position. The camera angle runs "
                L"counterclockwise from the plan's X axis. Backdrop sets what appears behind the model. For "
                L"elevations and sections, clipping controls which parts of the model are visible."};
    form.ui = &ui;
    bool ok = false;
    while (inspect_settings(&ui)) {
        merge_fields(draft, changes);
        trim_field(draft, "name");
        if (camera_edit_fields(c, draft)) {
            render_specification(c, draft, changes);
            ok = true;
            break;
        }
        notice(L"Enter a view name and make sure the top elevation is above the bottom.");
    }
    drop(changes);
    drop(look);
    drop(draft);
    return ok;
}

static void store_view(Json *c) {
    char name[160];
    snprintf(name, sizeof name, "%s", id(c));
    app.camera_moved = false;
    changed(true);
    Json *saved = find_id(get(plan(), "cameras"), name);
    if (saved && app.view > PLAN_VIEW) {
        apply_camera(saved);
        update_ui();
        redraw();
    }
}
bool camera_specification(Json *o) {
    if (!get(o, "position") || !get(o, "target"))
        return false;
    if (camera_dialog(o)) {
        if (o == current_camera() && app.view > PLAN_VIEW)
            store_view(o);
        else
            changed(true);
    }
    return true;
}
bool camera_draw(V a, V b) {
    if (app.variant < CAM_PLACE || app.variant > CAM_WALL)
        return false;
    Json *c = new_camera(plan(), floor_data(), app.variant, a, b, &app.faces, view_aspect());
    if (!c) {
        if (app.variant == CAM_WALL)
            notice(L"Start inside a room and drag toward the wall to show.");
        return true;
    }
    if (app.alternate_camera) {
        const char *k = app.variant == CAM_PLACE ? "cameraAlt" : "elevationAlt";
        const char *style = text(property(plan(), "rendering.techniques"), k);
        if (!*style)
            style = text(property(app.lib.data, "render.techniques"), k);
        setstr(ensure(ensure(plan(), "renderViews", OBJECT), id(c), OBJECT), "technique", style);
    }
    select_one(c);
    changed(true);
    if (app.sel == c)
        open_camera(c);
    return true;
}
Json *orbital_path(Json *p, Json *cam) {
    Json *levels = get(p, "levels"), *l = find_id(levels, text(cam, "levelId"));
    if (!l)
        l = site_floor(p);
    if (!l || !is(cam, "kind", "perspective"))
        return NULL;
    V center = camera_xz(cam, "target"), delta = sub(camera_xz(cam, "position"), center);
    double radius = fmax(length(delta), 24), base = num(l, "elevation"), start = atan2(delta.y, delta.x);
    Json *path0 = create(p, "walkPaths", id(l)), *points = put(path0, "points", node(ARRAY));
    char name[80];
    Json *paths = get(p, "walkPaths");
    for (int n = 1; n <= count(paths); n++) {
        snprintf(name, sizeof name, "Orbital Path %d", n);
        bool used = false;
        EACH (paths, i)
            if (is(at(paths, i), "name", name)) {
                used = true;
                break;
            }
        if (!used)
            break;
    }
    setstr(path0, "name", name);
    for (int i = 0; i < 24; i++) {
        V q = add(center, rotate(v(radius, 0), start + i * PI / 12));
        push(points, point(v(round(q.x * 100) / 100, round(q.y * 100) / 100)));
    }
    double speed = fmax(number(camera_defaults(p), "pathSpeed", 36), 2 * PI * radius / 30);
    setnum(path0, "eyeHeight", floor((num(get(cam, "position"), "y") - base) * 100 + .5) / 100);
    setnum(path0, "speed", floor(speed * 100 + .5) / 100);
    setnum(path0, "fov", number(cam, "fov", 55));
    setbool(path0, "closed", true);
    setpt(path0, "focus", center);
    setnum(path0, "focusHeight", floor((num(get(cam, "target"), "y") - base) * 100 + .5) / 100);
    return path0;
}
static void save_view(bool new_view) {
    if (app.view == PLAN_VIEW)
        show_view(ORBIT_VIEW);
    Json *saved = new_view ? NULL : current_camera();
    if (saved) {
        capture_camera(saved);
        store_view(saved);
        return;
    }
    Json *draft = node(OBJECT);
    capture_camera(draft);
    name_camera_copy(plan(), draft);
    Form f = {.title = L"Save Camera"};
    field(&f, draft, "name", L"View name", LABEL);
    if (ask(&f) && *trim_field(draft, "name")) {
        Json *c = create(plan(), "cameras", NULL);
        merge_fields(c, draft);
        render_copy_camera(plan(), c, app.lens);
        store_view(c);
    }
    drop(draft);
}
void fit_active(void) {
    if (get(app.lens, "section")) {
        setbool(app.lens, "fit", true);
        apply_camera(app.lens);
    } else if (current_camera())
        apply_camera(current_camera());
    else if (app.view == WALK_VIEW)
        frame_view();
    else {
        fit_overview();
        nav_reset();
    }
    app.rebuild = true;
    redraw();
}
static Json *pick_camera(void) {
    Json *cams = get(plan(), "cameras");
    if (!count(cams)) {
        notice(L"Place a camera on the plan or save a 3D view first.");
        return NULL;
    }
    Json *rows = node(ARRAY);
    EACH (cams, i)
        list_row(rows, text(at(cams, i), "name"), camera_type_name(at(cams, i)));
    int k = choose_item(NULL, L"Saved Cameras", rows, 0, L"Open View");
    drop(rows);
    return at(cams, k);
}

static Json *orbit_selection(void) {
    return selection_count() == 1 && is(app.sel, "kind", "perspective") &&
                   find_id(get(plan(), "cameras"), id(app.sel)) == app.sel
               ? app.sel
               : NULL;
}
static bool orbit_view(void) {
    return app.view > PLAN_VIEW && !orthographic_view() && !walker_view() && !walk_playing() && !vr_active();
}
static void create_orbit(void) {
    Json *cam = orbit_selection(), *pose = NULL;
    if (!cam) {
        if (!orbit_view())
            return;
        pose = node(OBJECT);
        capture_camera(pose);
        cam = pose;
    }
    Json *path0 = orbital_path(plan(), cam);
    drop(pose);
    if (!path0)
        return;
    show_view(PLAN_VIEW);
    Json *levels = get(plan(), "levels");
    EACH (levels, i)
        if (i != app.level && is(path0, "levelId", id(at(levels, i)))) {
            change_floor(i);
            break;
        }
    set_tool(SELECT_TOOL);
    select_one(path0);
    changed(true);
}
static void enable_camera(HMENU menu, int cmd, bool enabled) {
    EnableMenuItem(menu, (UINT)cmd, MF_BYCOMMAND | (enabled ? MF_ENABLED : MF_GRAYED));
    if (cmd == CAM_EDIT || cmd == CAM_SAVE || cmd == CAM_RESET || cmd == NAV_HIDE || cmd == NAV_SPIN ||
        (cmd >= NAV_ORBIT && cmd <= NAV_FOCUS))
        SendMessageW(app.camera_bar, TB_ENABLEBUTTON, (WPARAM)cmd, enabled);
}
void camera_checks(HMENU menu) {
    bool active = app.view > PLAN_VIEW && !walk_playing() && !vr_active();
    bool saved = active && current_camera();
    bool nav = active && !walker_view();
    bool perspective = nav && !orthographic_view();
    bool orbit = nav && !get(app.lens, "section") && app.view != FRONT_VIEW && app.view != SIDE_VIEW;
    bool iso = active && is(app.lens, "view", "isometric");
    bool floor0 =
        active && is(app.lens, "view", "floor-overview") && (!saved || !item_locked(current_camera()));
    SendMessageW(app.camera_bar, TB_ENABLEBUTTON, CAM_ISO_PREV, iso);
    SendMessageW(app.camera_bar, TB_ENABLEBUTTON, CAM_ISO_NEXT, iso);
    SendMessageW(app.camera_bar, TB_ENABLEBUTTON, CAM_LOWER, floor0);
    SendMessageW(app.camera_bar, TB_CHECKBUTTON, CAM_LOWER, option(app.lens, "showLowerFloors", true));
    enable_camera(menu, CAM_RESET, saved);
    enable_camera(menu, CAM_POSITION, saved);
    enable_camera(menu, CAM_SAVE, active);
    enable_camera(menu, CAM_EDIT, active);
    enable_camera(menu, EXIT_CAMERA, app.view > PLAN_VIEW && !vr_active());
    enable_camera(menu, CAM_PATH, orbit_selection() || orbit_view());
    Json *paths = get(plan(), "walkPaths");
    Json *selected_path = get(app.sel, "points") ? find_id(paths, id(app.sel)) : NULL;
    Json *path0 = selected_path ? selected_path : walk_panel_path();
    bool editable = count(paths) > 0 && (!path0 || !item_locked(path0));
    bool picked = app.sel && selected_path == app.sel && app.picked_frame >= 0;
    enable_camera(menu, WALK_FILE, count(paths) > 0);
    enable_camera(menu, WALK_KEY_ADD, editable);
    enable_camera(menu, WALK_KEY_DELETE,
                  editable && (!picked || count(get(at(get(path0, "points"), app.picked_frame), "key")) > 0));
    enable_camera(menu, NAV_HIDE, perspective);
    for (int cmd = NAV_ORBIT; cmd <= NAV_SPIN; cmd++) {
        bool enabled = perspective;
        if (cmd == NAV_PAN || cmd == NAV_CENTER || cmd == NAV_FOCUS || cmd == NAV_SELECTION || cmd == KEY_PAN)
            enabled = nav;
        else if (cmd == NAV_ORBIT || cmd == KEY_ORBIT || cmd == NAV_SPIN ||
                 (cmd >= NAV_IN && cmd <= NAV_ORBIT_RIGHT))
            enabled = orbit;
        enable_camera(menu, cmd, enabled);
        if (cmd <= KEY_TILT) {
            bool on = enabled && (cmd == app.key_nav || cmd == (app.click_nav ? app.click_nav : app.mouse_nav));
            CheckMenuItem(menu, (UINT)cmd, on ? MF_CHECKED : MF_UNCHECKED);
            SendMessageW(app.camera_bar, TB_CHECKBUTTON, (WPARAM)cmd, on);
        }
    }
}

bool camera_command(int cmd) {
    if (cmd >= CAM_PLACE && cmd <= CAM_WALL) {
        start_variant(LINE_TOOL, cmd, NULL);
        return true;
    }
    if (cmd == FRONT_VIEW || cmd == SIDE_VIEW || cmd == CAM_LEFT || cmd == CAM_BACK || cmd == CAM_ALL) {
        int k = cmd == CAM_LEFT ? 3 : cmd == CAM_BACK ? 2 : cmd == SIDE_VIEW ? 1 : 0;
        if (!count(get(plan(), "walls"))) {
            if (cmd == FRONT_VIEW || cmd == SIDE_VIEW)
                return false;
            notice(L"Draw walls before creating exterior elevations.");
            return true;
        }
        Json *cam = auto_elevation(plan(), k, view_aspect());
        if (cmd == CAM_ALL)
            for (int i = 1; i <= 3; i++)
                auto_elevation(plan(), i, view_aspect());
        select_one(cam);
        changed(true);
        if (cam && app.sel == cam)
            open_camera(cam);
        return true;
    }
    switch (cmd) {
    case ISO_VIEW:
    case CAM_ISO_PREV:
    case CAM_ISO_NEXT:
        if (cmd == ISO_VIEW ||
            (app.view == ISO_VIEW && is(app.lens, "view", "isometric") && !walk_playing() && !vr_active()))
            view_isometric(cmd == CAM_ISO_PREV ? -1 : 1);
        break;
    case CAM_LOWER: {
        if (app.view != FLOOR_VIEW || !is(app.lens, "view", "floor-overview") || walk_playing() || vr_active())
            break;
        Json *c = current_camera();
        if (c && item_locked(c))
            break;
        bool lower = !option(app.lens, "showLowerFloors", true);
        setbool(app.lens, "showLowerFloors", lower);
        app.rebuild = true;
        if (c) {
            if (lower)
                unset(c, "showLowerFloors");
            else
                setbool(c, "showLowerFloors", false);
            changed(true);
        } else {
            update_ui();
            redraw();
        }
        break;
    }
    case CAM_DEFAULTS:
        camera_default_page(NULL);
        break;
    case CAM_PATH:
        create_orbit();
        break;
    case CAM_OPEN: {
        Json *c = get(app.sel, "position") ? app.sel : pick_camera();
        if (c && !open_camera(c))
            notice(L"The camera has no valid viewing direction.");
        break;
    }
    case CAM_ORTHO:
    case CAM_ORTHO_FLOOR:
        open_overview(cmd == CAM_ORTHO ? ISO_VIEW : FLOOR_VIEW, true);
        break;
    case CAM_RESET:
    case CAM_POSITION: {
        Json *c = current_camera();
        if (!c)
            notice(L"Open a saved camera first.");
        else {
            Json *draft = copy(c);
            if (cmd == CAM_POSITION) {
                const char *fields[] = {"shadows",  "backdrop", "backdropColor",  "hideFacing",
                                        "sunlight", "poche",    "showLowerFloors"};
                for (int i = 0; i < COUNT(fields); i++) {
                    Json *value = get(app.lens, fields[i]);
                    if (value)
                        put(draft, fields[i], copy(value));
                }
            }
            int level = app.level;
            if (apply_camera(draft)) {
                if (app.level != level) {
                    select_one(NULL);
                    refresh();
                }
                update_ui();
                redraw();
            }
            drop(draft);
        }
        break;
    }
    case CAM_EDIT: {
        if (app.view == PLAN_VIEW) {
            if (!camera_specification(app.sel))
                notice(L"Open a 3D view or select a camera first.");
            break;
        }
        if (current_camera()) {
            camera_specification(current_camera());
            break;
        }
        Json *draft = app.lens ? copy(app.lens) : node(OBJECT);
        capture_camera(draft);
        if (camera_dialog(draft) && apply_camera(draft)) {
            app.camera_moved = true;
            update_ui();
            redraw();
        }
        drop(draft);
        break;
    }
    case CAM_SAVE:
    case SAVE_CAMERA:
        save_view(cmd == SAVE_CAMERA);
        break;
    case CAM_BAR:
        setbool(app.prefs, "cameraBar", !option(app.prefs, "cameraBar", true));
        preferences_save();
        update_ui();
        arrange_windows();
        redraw();
        break;
    default:
        return false;
    }
    return true;
}
