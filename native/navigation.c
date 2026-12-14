#include "desktop.h"

static V horizontal(void) {
    return v(-sin(app.yaw), -cos(app.yaw));
}
static double sight(void) {
    return fmax(.01, app.view == WALK_VIEW ? app.focus_length : app.distance);
}
static double step_size(void) {
    double d = num(app.lens, "moveStep");
    return d > 0 ? clamp(d, .01, 5000) : app.view == WALK_VIEW ? 12 : fmax(12, sight() / 20);
}
static void moved(void) {
    app.camera_moved = true;
    redraw();
}
static void nav_stop(void) {
    if (app.main)
        KillTimer(app.main, 2);
    app.spin = 0;
}
static void nav_spin(double speed) {
    nav_stop();
    if (get(app.lens, "section"))
        return;
    app.spin = clamp(speed, -3, 3);
    app.nav_time = GetTickCount64();
    if (app.main && !SetTimer(app.main, 2, 16, NULL))
        app.spin = 0;
}
/* Continuous motion is independent of the system's key repeat rate. Keep
   arrow keys and letters separate so releasing one of a pair keeps moving. */
typedef struct {
    ULONGLONG time;
    unsigned keys;
    bool shift, locked;
} Walker;
static Walker walker;
bool walker_locked(void) {
    return walker.locked;
}
void walker_stop(void) {
    if (app.main && walker.keys)
        KillTimer(app.main, 10);
    bool lock = walker.locked;
    walker = (Walker){0};
    if (!lock)
        return;
    RAWINPUTDEVICE mouse = {1, 2, RIDEV_REMOVE, NULL};
    RegisterRawInputDevices(&mouse, 1, sizeof mouse);
    if (app.gl && GetCapture() == app.gl)
        ReleaseCapture();
    SetCursor(LoadCursorW(NULL, IDC_ARROW));
    status();
    redraw();
}
bool walker_lock(void) {
    if (!walker_view() || walk_playing() || !app.gl || !IsWindowVisible(app.gl) || GetFocus() != app.gl)
        return false;
    if (walker.locked)
        return true;
    RAWINPUTDEVICE mouse = {1, 2, 0, app.gl};
    if (!RegisterRawInputDevices(&mouse, 1, sizeof mouse))
        return false;
    SetCapture(app.gl);
    walker.locked = true;
    if (GetCapture() != app.gl) {
        walker_stop();
        return false;
    }
    SetCursor(NULL);
    status();
    redraw();
    return true;
}
void walker_mouse(const RAWINPUT *data, UINT size) {
    const UINT needed = offsetof(RAWINPUT, data.mouse) + sizeof(RAWMOUSE);
    if (!data || size < needed || data->header.dwSize < needed || data->header.dwSize > size ||
        data->header.dwType != RIM_TYPEMOUSE || (data->data.mouse.usFlags & MOUSE_MOVE_ABSOLUTE) ||
        !walker_view() || walk_playing())
        return;
    LONG x = data->data.mouse.lLastX, y = data->data.mouse.lLastY;
    if (x || y)
        nav_orbit(x * -.002, y * .002, true);
}
/* Keep the spatial index between input frames. A plan edit, document
   switch or closed view invalidates all borrowed model references. */
static struct {
    Json *source;
    uint64_t revision;
    WalkSite *site;
    WalkWorld *world;
} motion;
void clear_walk_world(void) {
    free_walk_world(motion.world);
    walk_site_free(motion.site);
    memset(&motion, 0, sizeof motion);
}
static WalkWorld *motion_world(void) {
    uint64_t revision = app.doc.history[app.doc.current].revision;
    if (!motion.world || motion.source != plan() || motion.revision != revision) {
        clear_walk_world();
        motion.source = plan();
        motion.revision = revision;
        motion.site = walk_site(plan());
        motion.world = walk_world(plan(), motion.site);
    }
    return motion.world;
}
static V3 camera_eye(void) {
    if (app.view == WALK_VIEW)
        return (V3){app.target.x, app.eye, app.target.y};
    V q = sub(app.target, mul(horizontal(), app.distance * cos(app.pitch)));
    return (V3){q.x, app.eye + app.distance * sin(app.pitch), q.y};
}
static bool would_bump(V3 before) {
    if (app.view <= PLAN_VIEW || orthographic_view() || walker_view() ||
        !option(camera_defaults(plan()), "bumpWalls", true))
        return false;
    V3 after = camera_eye();
    V from = v(before.x, before.z), to = v(after.x, after.z);
    return dist(from, to) > .0001 && camera_bump(motion_world(), from, to, after.y);
}
void nav_reset(void) {
    clear_walk_world();
    walker_stop();
    invalidate_walk_map();
    drop(app.render_preview);
    app.render_preview = NULL;
    nav_stop();
    app.mouse_nav = get(app.lens, "section") ? NAV_PAN : walker_view() ? NAV_TILT : NAV_ORBIT;
    app.key_nav = orthographic_view() ? KEY_PAN : walker_view() ? KEY_DOLLY : KEY_ORBIT;
    app.click_nav = 0;
    app.drag_nav = 0;
    app.drag_speed = 0;
}
bool nav_escape(void) {
    if (solar_drag(app.mouse_nav)) {
        nav_reset();
        update_ui();
        redraw();
        return true;
    }
    if (app.spin) {
        nav_stop();
        return true;
    }
    if (app.click_nav) {
        app.click_nav = 0;
        update_ui();
        return true;
    }
    return false;
}
static void move_by(V delta, double rise) {
    if (!walker_view()) {
        V3 before = camera_eye();
        V old = app.target;
        app.target = add(app.target, delta);
        app.eye += rise;
        if (would_bump(before)) {
            app.target = old;
            app.eye -= rise;
            return;
        }
    } else {
        int steps = (int)clamp(ceil(length(delta) / 2), 0, 512);
        V d = steps ? mul(unit(delta), fmin(2, length(delta) / steps)) : v(0, 0);
        WalkWorld *world = steps ? motion_world() : NULL;
        bool bump = option(camera_defaults(plan()), "bumpWalls", true);
        int old_level = app.level;
        for (int i = 0; i < steps; i++) {
            bool advanced = false;
            for (int j = 0; j < 3; j++) {
                V change = j == 0 ? d : j == 1 ? v(d.x, 0) : v(0, d.y);
                if (length(change) < .00001)
                    continue;
                V dest = add(app.target, change);
                int level = app.level;
                double z = app.walk_base;
                if (!walking_step(world, &level, app.target, dest, &z, app.eye - app.walk_base, bump))
                    continue;
                app.eye += z - app.walk_base;
                app.walk_base = z;
                app.target = dest;
                app.level = level;
                advanced = true;
                break;
            }
            if (!advanced)
                break;
        }
        if (old_level != app.level) {
            setstr(app.lens, "levelId", level_id());
            select_one(NULL);
            refresh();
        }
        app.eye += rise;
    }
    moved();
}
void walker_tick(ULONGLONG now) {
    if (!walker.keys)
        return;
    if (!walker_view() || walk_playing() || (app.main && !IsWindowEnabled(app.main))) {
        walker_stop();
        return;
    }
    if (now <= walker.time)
        return;
    double dt = fmin(.15, (double)(now - walker.time) * .001);
    walker.time = now;
    unsigned mask = walker.keys | (walker.keys >> 4);
    int forward = !!(mask & 1) - !!(mask & 2), right = !!(mask & 4) - !!(mask & 8);
    if (!forward && !right)
        return;
    V f = horizontal(), d = add(mul(f, forward), mul(perp(f), right));
    move_by(mul(unit(d), dt * (walker.shift ? 150 : 66)), 0);
}
bool walker_key(int key, bool pressed, ULONGLONG now) {
    if (!walker_view() || walk_playing())
        return false;
    if (key == VK_SHIFT) {
        walker_tick(now);
        walker.shift = pressed;
        return true;
    }
    static const int directions[] = {'W', 'S', 'D', 'A', VK_UP, VK_DOWN, VK_RIGHT, VK_LEFT};
    for (int i = 0; i < COUNT(directions); i++) {
        if (directions[i] != key)
            continue;
        unsigned bit = 1u << i;
        if (!!(walker.keys & bit) == pressed)
            return true;
        walker_tick(now);
        if (pressed) {
            if (!walker.keys) {
                nav_stop();
                walker.time = now;
                if (app.main && !SetTimer(app.main, 10, 16, NULL))
                    return false;
            }
            walker.keys |= bit;
        } else {
            walker.keys &= ~bit;
            if (!walker.keys && app.main)
                KillTimer(app.main, 10);
        }
        return true;
    }
    return false;
}
/* Walking stores the eye. Orbit views store the focal point. Preserve the
   other end of the sight line when changing the rotation center. */
void nav_orbit(double yaw, double pitch, bool tilt) {
    if (get(app.lens, "section") || (tilt && orthographic_view()))
        return;
    V3 before = camera_eye();
    V start = app.target;
    double old_yaw = app.yaw, old_pitch = app.pitch, old_eye = app.eye;
    bool walking = app.view == WALK_VIEW;
    double r = sight();
    V offset = mul(horizontal(), r * cos(app.pitch));
    double rise = -r * sin(app.pitch);
    app.yaw = remainder(app.yaw + yaw, PI * 2);
    app.pitch = clamp(app.pitch + pitch, -PI / 2 + .015, PI / 2 - .015);
    if (tilt != walking) {
        double k = walking ? 1 : -1;
        app.target = add(app.target, mul(sub(offset, mul(horizontal(), r * cos(app.pitch))), k));
        app.eye += k * (rise + r * sin(app.pitch));
    }
    if (would_bump(before)) {
        app.yaw = old_yaw;
        app.pitch = old_pitch;
        app.target = start;
        app.eye = old_eye;
        return;
    }
    moved();
}
void nav_tick(ULONGLONG now) {
    if (!app.spin)
        return;
    if (app.view == PLAN_VIEW || get(app.lens, "section")) {
        nav_stop();
        return;
    }
    double dt = clamp((double)(now - app.nav_time) * .001, 0, .2);
    app.nav_time = now;
    nav_orbit(app.spin * dt, 0, false);
}
static void zoom_step(double by) {
    if (orthographic_view())
        app.distance = clamp(app.distance * (by > 0 ? 1 / 1.15 : 1.15), 1, 1e7);
    else if (app.view == WALK_VIEW) {
        double d = fmin(sight() - 6, by);
        if (d <= 0 && by > 0)
            return;
        double old_y = app.eye;
        V q = app.target;
        move_by(mul(horizontal(), d * cos(app.pitch)), -d * sin(app.pitch));
        double change =
            dot(sub(app.target, q), horizontal()) * cos(app.pitch) - (app.eye - old_y) * sin(app.pitch);
        app.focus_length = clamp(app.focus_length - change, .1, 1e7);
    } else {
        V3 before = camera_eye();
        double old = app.distance;
        app.distance = clamp(app.distance - by, 6, 1e7);
        if (would_bump(before)) {
            app.distance = old;
            return;
        }
    }
    moved();
}
static void pan_view(double x, double y) {
    V shift = add(mul(perp(horizontal()), x), mul(horizontal(), y * sin(app.pitch)));
    move_by(shift, y * cos(app.pitch));
}
void nav_to(V q, double y) {
    if (orthographic_view()) {
        V shift = sub(q, app.target);
        double up = dot(shift, horizontal()) * sin(app.pitch) + (y - app.eye) * cos(app.pitch);
        pan_view(dot(shift, perp(horizontal())), up);
        return;
    }
    bool walk = app.view == WALK_VIEW;
    V eye = walk ? app.target : sub(app.target, mul(horizontal(), app.distance * cos(app.pitch)));
    double z = walk ? app.eye : app.eye + app.distance * sin(app.pitch);
    V v0 = sub(eye, q);
    double d = hypot(length(v0), z - y);
    if (d < .1)
        return;
    app.pitch = clamp(atan2(z - y, length(v0)), -1.5707, 1.5707);
    app.yaw = atan2(v0.x, v0.y);
    if (walk)
        app.focus_length = d;
    else {
        app.target = q;
        app.eye = y;
        app.distance = d;
    }
    moved();
}
typedef struct {
    MaterialBook *book;
    Bounds bounds;
    double lo, hi;
} Focus;
static void focus_face(void *arg, V3 a, V3 b, V3 c, uint32_t rgb) {
    Focus *f = arg;
    if (!(rgb & SURFACE_CODE) || SURFACE_INDEX(rgb) >= f->book->count)
        return;
    FinishRef *ref = f->book->refs + SURFACE_INDEX(rgb);
    if (!selected(ref->owner))
        return;
    V3 q[] = {a, b, c};
    for (int i = 0; i < 3; i++) {
        include(&f->bounds, v(q[i].x, q[i].z));
        f->lo = fmin(f->lo, q[i].y);
        f->hi = fmax(f->hi, q[i].y);
    }
}
bool nav_focus(void) {
    if (!app.sel)
        return false;
    MaterialBook book = {0};
    Focus f = {.book = &book, .lo = 1e10, .hi = -1e10};
    Scene scene = {.plan = plan(),
                   .lib = app.lib,
                   .triangle = focus_face,
                   .glass = focus_face,
                   .user = &f,
                   .book = &book,
                   .ceilings = true};
    build_view(&scene, app.lens);
    free_material_book(&book);
    if (!f.bounds.valid) {
        f.bounds = selection_bounds();
        if (!f.bounds.valid)
            return false;
        f.lo = num(floor_data(), "elevation") + num(app.sel, "elevation");
        f.hi = f.lo + number(app.sel, "height", 36);
    }
    V center = mul(add(f.bounds.lo, f.bounds.hi), .5);
    double height = (f.lo + f.hi) / 2, diameter = hypot(dist(f.bounds.lo, f.bounds.hi), f.hi - f.lo);
    double ratio = app.height ? fmin(1, (double)app.width / app.height) : 1;
    double half = atan(tan(clamp(app.fov, 5, 150) * PI / 360) * fmax(.1, ratio));
    double d = fmax(6, diameter / 2) * 1.1 / sin(half);
    if (app.view == WALK_VIEW) {
        app.target = sub(center, mul(horizontal(), d * cos(app.pitch)));
        app.eye = height + d * sin(app.pitch);
        app.focus_length = d;
    } else {
        app.target = center;
        app.eye = height;
        app.distance = orthographic_view() ? fmax(6, diameter * 1.12 / fmax(.1, ratio)) : d;
    }
    moved();
    return true;
}
bool nav_click(int x, int y) {
    PaintHit hit = {0};
    if (!app.click_nav)
        return false;
    int mode = app.click_nav;
    app.click_nav = 0;
    if (view_surface(x, y, &hit)) {
        if (mode == NAV_FOCUS && hit.owner && !item_locked(hit.owner)) {
            select_one(hit.owner);
            if (!nav_focus())
                nav_to(hit.at, hit.elevation);
        } else
            nav_to(hit.at, hit.elevation);
    }
    update_ui();
    redraw();
    return true;
}
bool camera_placement(int tool) {
    if (app.view == PLAN_VIEW || app.view == FRAME_VIEW || walker_view() || workspace_active())
        return false;
    return tool == PLACE || tool == DOOR || tool == WINDOW_TOOL || tool == OPENING ||
           (tool == SELECT_TOOL && app.variant >= COUNTER_DRAW && app.variant <= SPLASH_DRAW);
}
static void ghost_face(void *user, V3 a, V3 b, V3 c, uint32_t rgb) {
    (void)user;
    (void)rgb;
    glVertex3d(a.x, a.y, a.z);
    glVertex3d(b.x, b.y, b.z);
    glVertex3d(c.x, c.y, c.z);
}
static void place_marker(PaintHit hit) {
    V3 n = hit.normal, up = fabs(n.y) > .9 ? (V3){1, 0, 0} : (V3){0, 1, 0};
    V3 u = normalized(normal3(up, n)), v0 = normal3(n, u),
       center = plus((V3){hit.at.x, hit.elevation, hit.at.y}, times(n, .2));
    glDisable(GL_DEPTH_TEST);
    glLineWidth(2);
    for (int i = 0; i < 2; i++) {
        glBegin(i ? GL_TRIANGLE_FAN : GL_LINE_LOOP);
        if (i)
            glVertex3d(center.x, center.y, center.z);
        for (int j = 0; j <= 32; j++) {
            double a = j * PI / 16;
            V3 p = plus(center, times(plus(times(u, cos(a)), times(v0, sin(a))), i ? 1 : 4));
            glVertex3d(p.x, p.y, p.z);
        }
        glEnd();
    }
}
static void draw_placement(PaintHit hit, V pos, int index) {
    int old = app.level;
    app.level = index;
    bool fits = true;
    Json *p = plan(), *l = floor_data(), *o = NULL;
    if (app.tool == PLACE && app.item && !get(app.item, "electrical") &&
        !(app.variant >= EL_OUTLET && app.variant <= EL_ADD_LIGHT))
        o = placement_preview(pos, &fits);
    COLORREF color = fits ? drawing_colors(app.prefs).line : RGB(188, 45, 31);
    glPushAttrib(GL_ALL_ATTRIB_BITS);
    glDisable(GL_LIGHTING);
    glDisable(GL_TEXTURE_2D);
    glDisable(GL_CULL_FACE);
    glEnable(GL_BLEND);
    glBlendFunc(GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA);
    glDepthMask(GL_FALSE);
    glColor4ub(GetRValue(color), GetGValue(color), GetBValue(color), o ? 96 : 245);
    if (o) {
        Faces f = old == index ? app.faces : detect(p, id(l));
        Scene s = {.lib = app.lib,
                   .plan = p,
                   .level = l,
                   .faces = &f,
                   .room = -1,
                   .triangle = ghost_face,
                   .glass = ghost_face};
        if (get(app.item, "plant"))
            s.ground = terrain_field(p);
        double base = num(l, "elevation") + room_offset(p, l, &f, xy(o)) + num(o, "elevation");
        glBegin(GL_TRIANGLES);
        object_model(&s, o, base);
        glEnd();
        terrain_free(s.ground);
        if (old != index)
            free_faces(&f);
        drop(o);
    } else
        place_marker(hit);
    glPopAttrib();
    app.level = old;
}
bool model_place(V pixel, bool preview) {
    PaintHit hit = {0};
    if (!camera_placement(app.tool) || (preview && !wglGetCurrentContext()) ||
        !view_surface((int)pixel.x, (int)pixel.y, &hit))
        return false;
    Json *p = plan(), *levels = get(p, "levels");
    const char *group = entity_group(p, hit.owner);
    bool opening = SAME(group, "openings");
    Json *w = SAME(group, "walls")                    ? hit.owner
              : opening || SAME(group, "wallRegions") ? host(p, hit.owner)
                                                      : NULL;
    V pos = hit.at;
    int index = app.level;
    EACH (levels, i)
        if (w ? is(w, "levelId", id(at(levels, i))) : hit.level == at(levels, i)) {
            index = i;
            break;
        }
    if (w) {
        pos = closest(pos, pt(w, "a"), pt(w, "b"));
        if (!opening) {
            V n = perp(unit(vec(w)));
            if (dot(n, v(hit.normal.x, hit.normal.z)) < 0)
                n = mul(n, -1);
            pos = add(pos, mul(n, num(w, "thickness") * .5 + .5));
        }
    }
    if (preview) {
        draw_placement(hit, pos, index);
        return true;
    }
    if (index != app.level)
        change_floor(index);
    if (app.tool == SELECT_TOOL)
        return custom_counter_draw(pos, pos);
    if (app.tool == PLACE) {
        if (!app.item)
            return false;
        place_at(pos);
        return true;
    }
    if (!w)
        w = nearest_wall(pos, 8, NULL);
    if (!w || item_locked(w))
        return false;
    if (!place_candidate(opening_candidate(w, pos, NULL))) {
        notice(L"This opening does not fit here. Choose a longer clear section of wall.");
        return false;
    }
    return true;
}
V model_nudge(int key, bool further) {
    double step =
        further ? 12 : clamp(number(app.prefs, "grid", units(plan()) >= MM ? 10. / 25.4 : 1), .001, 12000);
    V n = selected(app.picked_owner) && length(app.picked_normal) > .3 ? unit(app.picked_normal)
                                                                       : mul(horizontal(), -1);
    V right = v(n.y, -n.x);
    V d = key == VK_LEFT    ? mul(right, -step)
          : key == VK_RIGHT ? mul(right, step)
          : key == VK_UP    ? mul(n, -step)
          : key == VK_DOWN  ? mul(n, step)
                            : v(0, 0);
    bool walls = app.sel != NULL;
    for (int i = 0; i < selection_count() && walls; i++)
        walls = SAME(entity_group(plan(), selected_at(i)), "walls");
    if (walls) {
        V perpendicular = perp(unit(vec(app.sel)));
        d = mul(perpendicular, dot(d, perpendicular));
    }
    return v(fabs(d.x) < step * .05 ? 0 : round(d.x * 1000) / 1000,
             fabs(d.y) < step * .05 ? 0 : round(d.y * 1000) / 1000);
}
void nav_press(UINT msg) {
    nav_stop();
    app.drag_time = GetTickCount64();
    app.drag_speed = 0;
    app.drag_nav = app.mouse_nav ? app.mouse_nav : app.view == WALK_VIEW ? NAV_TILT : NAV_ORBIT;
    if (msg == WM_MBUTTONDOWN || (get(app.lens, "section") && !solar_drag(app.drag_nav)))
        app.drag_nav = NAV_PAN;
    else if (msg == WM_RBUTTONDOWN)
        app.drag_nav = app.drag_nav == NAV_PAN || app.drag_nav == NAV_TILT ? NAV_ORBIT : NAV_TILT;
    if (orthographic_view() && app.drag_nav != NAV_ORBIT && !solar_drag(app.drag_nav))
        app.drag_nav = NAV_PAN;
}
void nav_drag(int drag, V diff) {
    double h = fmax(1, app.height), fov = clamp(app.fov, 5, 150) * PI / 180;
    int mode = drag == 2 ? NAV_PAN : app.drag_nav;
    if (sun_interact(mode, diff, false))
        return;
    ULONGLONG now = GetTickCount64();
    if (mode == NAV_PAN) {
        double scale = orthographic_view() ? app.distance * 1.04 / h : 2 * sight() * tan(fov / 2) / h;
        pan_view(-diff.x * scale, diff.y * scale);
    } else if (mode == NAV_DOLLY) {
        move_by(mul(horizontal(), -diff.y * clamp(.01 * sight(), 1, 40) * (keydown(VK_SHIFT) ? 3 : 1)), 0);
        nav_orbit(-diff.x * fov * 1.2 / h, 0, true);
    } else if (mode == NAV_TILT)
        nav_orbit(-diff.x * fov * 1.2 / h, diff.y * fov * 1.2 / h, true);
    else {
        double angle = -diff.x * 1.5 * PI / h;
        nav_orbit(angle, diff.y * 1.5 * PI / h, false);
        double dt = fmax(8, (double)(now - app.drag_time)) * .001;
        app.drag_speed = .5 * (app.drag_speed + angle / dt);
    }
    app.drag_time = now;
}
void nav_release(void) {
    sun_interact(app.drag_nav, v(0, 0), true);
    if (app.drag_nav == NAV_ORBIT && GetTickCount64() - app.drag_time < 60 && fabs(app.drag_speed) > .6)
        nav_spin(app.drag_speed);
    app.drag_nav = 0;
    app.drag_speed = 0;
}
static void move_key(int cmd, bool fast) {
    nav_stop();
    double step = step_size() * (fast ? 3 : 1),
           angle = clamp(number(app.lens, "rotateStep", 5), .01, 180) * PI / 180;
    if (cmd >= NAV_FORWARD && cmd <= NAV_DOWN) {
        int f = (cmd == NAV_FORWARD) - (cmd == NAV_BACK), r = (cmd == NAV_RIGHT) - (cmd == NAV_LEFT),
            u = (cmd == NAV_UP) - (cmd == NAV_DOWN);
        if (orthographic_view()) {
            double per = app.distance * .104;
            if (f)
                zoom_step(f * step);
            else
                pan_view(r * per, u * per);
        } else
            move_by(add(mul(horizontal(), step * f), mul(perp(horizontal()), step * r)), step * u);
    } else if (cmd == NAV_IN || cmd == NAV_OUT)
        zoom_step(cmd == NAV_IN ? step : -step);
    else if (cmd >= NAV_ORBIT_UP && cmd <= NAV_ORBIT_RIGHT)
        nav_orbit(angle * ((cmd == NAV_ORBIT_RIGHT) - (cmd == NAV_ORBIT_LEFT)),
                  angle * ((cmd == NAV_ORBIT_UP) - (cmd == NAV_ORBIT_DOWN)), false);
    else if (cmd >= NAV_TILT_UP && cmd <= NAV_TURN_RIGHT)
        nav_orbit(angle * ((cmd == NAV_TURN_LEFT) - (cmd == NAV_TURN_RIGHT)),
                  angle * ((cmd == NAV_TILT_DOWN) - (cmd == NAV_TILT_UP)), true);
}
void move_camera(int key) {
    bool fast = keydown(VK_SHIFT);
    int cmd = 0;
    if (key >= VK_LEFT && key <= VK_DOWN) {
        int mode = app.key_nav;
        if (get(app.lens, "section") || (orthographic_view() && mode != KEY_ORBIT))
            mode = KEY_PAN;
        bool up = key == VK_UP, left = key == VK_LEFT, vertical = up || key == VK_DOWN;
        if (mode == KEY_PAN)
            cmd = vertical ? (up ? NAV_UP : NAV_DOWN) : (left ? NAV_LEFT : NAV_RIGHT);
        else if (mode == KEY_ORBIT)
            cmd = vertical ? (up ? NAV_ORBIT_UP : NAV_ORBIT_DOWN) : (left ? NAV_ORBIT_LEFT : NAV_ORBIT_RIGHT);
        else if (mode == KEY_TILT)
            cmd = vertical ? (up ? NAV_TILT_UP : NAV_TILT_DOWN) : (left ? NAV_TURN_LEFT : NAV_TURN_RIGHT);
        else
            cmd = vertical ? (up ? NAV_FORWARD : NAV_BACK) : (left ? NAV_TURN_LEFT : NAV_TURN_RIGHT);
    } else
        switch (key) {
        case 'W':
        case 'F':
            cmd = NAV_FORWARD;
            break;
        case 'S':
        case 'B':
            cmd = NAV_BACK;
            break;
        case 'A':
        case 'L':
            cmd = NAV_LEFT;
            break;
        case 'D':
            cmd = app.view == WALK_VIEW ? NAV_RIGHT : NAV_DOWN;
            break;
        case 'R':
            cmd = NAV_RIGHT;
            break;
        case 'U':
            cmd = NAV_UP;
            break;
        case 'I':
        case 'O':
            zoom_step((key == 'I' ? .13 : -.15) * sight());
            return;
        }
    if (cmd)
        move_key(cmd, fast);
}

/* Render before opening the clipboard. A failed view leaves the existing
   clipboard contents alone. CF_DIB is supported by native Windows editors. */
HGLOBAL capture_dib(int w, int h) {
    if (w < 1 || h < 1 || w > 8192 || h > 8192 || (size_t)w * h > 16777216)
        return NULL;
    bool plan_view = app.view == PLAN_VIEW;
    HDC dc = plan_view ? CreateCompatibleDC(NULL) : NULL;
    if (plan_view && !dc)
        return NULL;
    BITMAPINFO bi = {0};
    bi.bmiHeader.biSize = sizeof(BITMAPINFOHEADER);
    bi.bmiHeader.biWidth = w;
    bi.bmiHeader.biHeight = h;
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 32;
    size_t bytes = (size_t)w * h * 4;
    bi.bmiHeader.biSizeImage = (DWORD)bytes;
    void *bits = NULL;
    BYTE *pixels = NULL;
    HBITMAP bmp;
    if (plan_view) {
        bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &bits, NULL, 0);
        pixels = bits;
    } else
        bmp = camera_bitmap(w, h, NULL, &pixels, true);
    HGLOBAL result = NULL;
    if (bmp) {
        HGDIOBJ old = dc ? SelectObject(dc, bmp) : NULL;
        bool ok = !dc || old != NULL;
        if (ok && plan_view) {
            int width = app.width, height = app.height;
            app.width = w;
            app.height = h;
            render_plan(dc);
            app.width = width;
            app.height = height;
        }
        if (ok && GdiFlush()) {
            result = GlobalAlloc(GMEM_MOVEABLE, sizeof(BITMAPINFOHEADER) + bytes);
            BYTE *data = result ? GlobalLock(result) : NULL;
            if (data) {
                memcpy(data, &bi.bmiHeader, sizeof(BITMAPINFOHEADER));
                memcpy(data + sizeof(BITMAPINFOHEADER), pixels, bytes);
                GlobalUnlock(result);
            } else if (result) {
                GlobalFree(result);
                result = NULL;
            }
        }
        if (old)
            SelectObject(dc, old);
        DeleteObject(bmp);
    }
    if (dc)
        DeleteDC(dc);
    return result;
}
static bool capture_clipboard(void) {
    HGLOBAL dib = capture_dib(app.width, app.height);
    return dib && native_clipboard(app.main, CF_DIB, dib);
}
bool nav_command(int cmd) {
    if (cmd < NAV_ORBIT || cmd > AXES_ORIGIN)
        return false;
    if (cmd == NAV_CAPTURE) {
        if (!capture_clipboard())
            notice(L"Could not copy this view. Make sure the clipboard is available.");
        return true;
    }
    if (cmd >= AXES_FLOAT) {
        const char *key = cmd == AXES_FLOAT ? "axesFloating" : cmd == AXES_FIXED ? "axesFixed" : "axesOrigin";
        setbool(app.prefs, key, !option(app.prefs, key, cmd == AXES_FLOAT));
        preferences_save();
        update_ui();
        redraw();
        return true;
    }
    if (app.view == PLAN_VIEW)
        show_view(ORBIT_VIEW);
    if (!app.lens)
        frame_view();
    if (cmd == NAV_SPIN) {
        if (app.spin)
            nav_stop();
        else
            nav_spin(-.5);
    } else {
        nav_stop();
        if (solar_drag(app.mouse_nav) && (cmd == NAV_CENTER || cmd == NAV_FOCUS))
            nav_reset();
        if (cmd <= NAV_TILT) {
            app.click_nav = 0;
            app.mouse_nav = cmd;
        } else if (cmd == NAV_FOCUS || cmd == NAV_CENTER)
            app.click_nav = app.click_nav == cmd ? 0 : cmd;
        else if (cmd == NAV_SELECTION) {
            if (!nav_focus())
                notice(L"Select a model object first.");
        } else if (cmd >= KEY_ORBIT && cmd <= KEY_TILT)
            app.key_nav = cmd;
        else if (cmd == NAV_HIDE || cmd == NAV_SHADOW) {
            Json *opts = render_options(plan(), app.lens), *patch = node(OBJECT);
            const char *key = cmd == NAV_HIDE ? "hideFacingWalls" : "shadows";
            setbool(patch, key, !flag(opts, key));
            render_change(patch);
            drop(opts);
            drop(patch);
        } else
            move_key(cmd, false);
    }
    update_ui();
    redraw();
    return true;
}
