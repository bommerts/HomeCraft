#include "desktop.h"

static V blend(V a, V b, double ta, double tb, double t) {
    return add(a, mul(sub(b, a), (t - ta) / (tb - ta)));
}
static V spline(V a, V b, V c, V d, double frac) {
    double t1 = sqrt(dist(a, b)), t2 = t1 + sqrt(dist(b, c)), t3 = t2 + sqrt(dist(c, d));
    double t = t1 + frac * (t2 - t1);
    V ab = blend(a, b, 0, t1, t), bc = blend(b, c, t1, t2, t), cd = blend(c, d, t2, t3, t);
    return blend(blend(ab, bc, 0, t2, t), blend(bc, cd, t1, t3, t), t1, t2, t);
}
void release_route(Route *r) {
    free(r->pts);
    free(r->cum);
    free(r->feet);
    free(r->keys);
    *r = (Route){0};
}
static bool set_timing(Json *walk, Route *r) {
    double speed = number(walk, "speed", 36), angle = 0;
    double defaults[] = {number(walk, "eyeHeight", 60), num(walk, "pitch"), 0};
    const char *names[] = {"eyeHeight", "pitch", "angle"};
    for (int i = 0; i < r->controls; i++) {
        Key *k = r->keys + i;
        Json *key = get(k->point, "key");
        double pause = num(key, "pause");
        if (i) {
            if (speed <= 0 || speed > 1e5)
                return false;
            r->duration += (k->distance - k[-1].distance) / speed;
        }
        k->arrival = r->duration;
        r->duration += clamp(pause, 0, 86400);
        k->departure = r->duration;
        if (num(key, "speed") > 0)
            speed = num(key, "speed");
        k->speed = speed;
        for (int h = 0; h < 3; h++) {
            double val = number(key, names[h], NAN);
            if (isfinite(val) && h == HEADING) {
                double d = fmod(val - angle, 360.);
                angle += d > 180 ? d - 360 : d < -180 ? d + 360 : d;
                val = angle;
            }
            if (!isfinite(val) && i == 0)
                val = defaults[h];
            if (!isfinite(val) && i == r->controls - 1)
                val = r->closed ? r->keys[0].value[h] : defaults[h];
            k->value[h] = val;
        }
    }
    for (int h = 0; h < 3; h++) {
        int prev = 0;
        for (int i = 1; i < r->controls; i++) {
            Key *a = r->keys + prev, *b = r->keys + i;
            if (!isfinite(b->value[h]))
                continue;
            for (int k = prev + 1; k < i; k++) {
                double t = (r->keys[k].distance - a->distance) / (b->distance - a->distance);
                r->keys[k].value[h] = a->value[h] + t * (b->value[h] - a->value[h]);
            }
            prev = i;
        }
    }
    return r->duration > 0 && r->duration < 1e7;
}
static Key sample_key(Route *r, double t) {
    int a = 0, b = r->controls - 1;
    while (b - a > 1) {
        int mid = (a + b) / 2;
        if (r->keys[mid].arrival <= t)
            a = mid;
        else
            b = mid;
    }
    Key k = r->keys[a], next = r->keys[b];
    if (t <= k.departure)
        return k;
    if (t >= next.arrival)
        return next;
    double f = (t - k.departure) / (next.arrival - k.departure);
    k.distance += f * (next.distance - k.distance);
    for (int i = 0; i < 3; i++)
        k.value[i] += f * (next.value[i] - k.value[i]);
    return k;
}
bool path_curve(Json *walk, Route *r) {
    Json *list = get(walk, "points");
    if (count(list) < 2 || count(list) > 4096)
        return false;
    V *q = resize(NULL, (size_t)count(list) * sizeof(V));
    r->keys = calloc((size_t)count(list) + 1, sizeof(Key));
    if (!r->keys) {
        free(q);
        return false;
    }
    int n = 0;
    EACH (list, i) {
        V pt0 = xy(at(list, i));
        if (fabs(pt0.x) > 1e7 || fabs(pt0.y) > 1e7) {
            free(q);
            return false;
        }
        if (!n || dist(pt0, q[n - 1]) > .5) {
            r->keys[n].point = at(list, i);
            q[n++] = pt0;
        }
    }
    if (n < 2) {
        free(q);
        return false;
    }
    if (flag(walk, "closed") && n > 2 && dist(q[0], q[n - 1]) <= .5)
        n--;
    r->closed = flag(walk, "closed") && n > 2;
    r->controls = n + (int)r->closed;
    if (r->closed)
        r->keys[n].point = NULL;
    int capacity = 1;
    for (int i = 0; i < r->controls - 1; i++) {
        int steps = (int)ceil(dist(q[i], q[(i + 1) % n]) / 3);
        if (steps > 65536 - capacity) {
            free(q);
            return false;
        }
        capacity += steps;
    }
    r->pts = resize(NULL, (size_t)capacity * sizeof(V));
    r->cum = resize(NULL, (size_t)capacity * sizeof(double));
    r->pts[0] = q[0];
    r->cum[0] = 0;
    r->n = 1;
    for (int i = 0; i < (r->closed ? n : n - 1); i++) {
        V b = q[i], c = q[(i + 1) % n];
        V a = i ? q[i - 1] : r->closed ? q[n - 1] : sub(mul(b, 2), c);
        V d = i + 2 < n ? q[i + 2] : r->closed ? q[(i + 2) % n] : sub(mul(c, 2), b);
        int steps = (int)ceil(dist(b, c) / 3);
        for (int k = 1; k <= steps; k++) {
            V p = k == steps ? c : spline(a, b, c, d, (double)k / steps);
            double len = dist(r->pts[r->n - 1], p);
            if (len < .0001)
                continue;
            r->length += len;
            r->cum[r->n] = r->length;
            r->pts[r->n++] = p;
        }
        r->keys[i + 1].distance = r->length;
    }
    free(q);
    return r->length >= 1 && set_timing(walk, r);
}
double walk_curve(Json *walk, V **points, int *n) {
    Route r = {0};
    double duration = path_curve(walk, &r) ? r.duration : 0;
    if (points && n) {
        *points = r.pts;
        *n = duration > 0 ? r.n : 0;
        r.pts = NULL;
    }
    release_route(&r);
    return duration;
}
V route_position(Route *r, double d, V *tangent) {
    if (!r || r->n < 2 || !(r->length > 0)) {
        if (tangent)
            *tangent = v(1, 0);
        return v(0, 0);
    }
    if (r->closed)
        d = fmod(d, r->length);
    d = clamp(d, 0, r->length);
    int a = 0, b = r->n - 1;
    while (b - a > 1) {
        int k = (a + b) / 2;
        if (r->cum[k] > d)
            b = k;
        else
            a = k;
    }
    if (tangent)
        *tangent = unit(sub(r->pts[b], r->pts[a]));
    return blend(r->pts[a], r->pts[b], r->cum[a], r->cum[b], d);
}

/* Sample floor heights once per run, including the walking surfaces of
   platform steps. Camera turns and pauses never change the ground level. */
void route_heights(Json *p, Json *walk, Route *r) {
    if (!r || r->n < 2 || r->feet || get(walk, "focus"))
        return;
    Json *levels = get(p, "levels"), *base = find_id(levels, text(walk, "levelId"));
    Json *stairs = get(p, "stairs"), *decks = get(p, "decks");
    if (!base || count(levels) > 256)
        return;
    Faces *rooms = calloc((size_t)count(levels), sizeof(Faces));
    if (!rooms)
        return;
    Bounds *boxes = resize(NULL, ((size_t)count(stairs) + 1) * sizeof(Bounds));
    EACH (stairs, i)
        boxes[i] = stair_layout(p, at(stairs, i), NULL, NULL).box;
    Deck *platforms = NULL;
    int used = 0;
    EACH (levels, i) {
        Json *l = at(levels, i);
        rooms[i] = detect(p, id(l));
        for (int j = -count(decks); j < rooms[i].n && used < 1024; j++) {
            Json *o = j < 0 ? at(decks, -1 - j) : rooms[i].room[j].tag;
            if (!is(o, "levelId", id(l)) || (j >= 0 && !is_platform(p, o)))
                continue;
            Deck deck = walking_deck(p, o, &rooms[i], j);
            if (deck.n) {
                if (used % 16 == 0)
                    platforms = resize(platforms, ((size_t)used + 16) * sizeof(Deck));
                platforms[used++] = deck;
            } else
                free_deck(&deck);
        }
    }
    double feet = num(base, "elevation"), grade = number(settings(p), "grade", grade_height(p));
    WalkSite *site = walk_site(p);
    r->feet = resize(NULL, (size_t)r->n * sizeof(double));
    for (int k = 0; k < r->n; k++) {
        V q = r->pts[k];
        double best = -INFINITY, limit = feet + 14.0001;
        EACH (levels, i) {
            Json *level = at(levels, i);
            int room = room_at(rooms + i, q);
            if (room < 0)
                continue;
            Json *tag = rooms[i].room[room].tag;
            if (is_platform(p, tag) || is(tag, "type", "open-below"))
                continue;
            double h = num(level, "elevation") + room_offset(p, level, &rooms[i], q);
            if (h <= limit && h > best)
                best = h;
        }
        for (int i = 0; i < used; i++) {
            double h = deck_at(platforms + i, q);
            if (h <= limit && h > best)
                best = h;
        }
        double step = -INFINITY;
        EACH (stairs, i) {
            Bounds b = boxes[i];
            if (!b.valid || q.x < b.lo.x - .01 || q.x > b.hi.x + .01 || q.y < b.lo.y - .01 ||
                q.y > b.hi.y + .01)
                continue;
            double h = stair_surface(p, at(stairs, i), q, feet);
            if (h <= limit && h >= feet - 14.0001 && h > step)
                step = h;
        }
        if (isfinite(step))
            best = step;
        if (isfinite(best))
            feet = best;
        else if (site) {
            double surface = walk_site_height(site, q, k ? limit : INFINITY);
            if (isfinite(surface))
                feet = surface;
            else if (grade <= limit)
                feet = grade;
        } else if (grade <= limit)
            feet = grade;
        r->feet[k] = feet;
    }
    walk_site_free(site);
    EACH (levels, i)
        free_faces(rooms + i);
    for (int i = 0; i < used; i++)
        free_deck(platforms + i);
    free(platforms);
    free(rooms);
    free(boxes);
}
void route_pose(Json *p, Json *walk, Route *r, double time, double dt, V3 *position, V3 *target) {
    Key key = sample_key(r, clamp(time, 0, r->duration));
    double s = key.distance;
    V tangent, here0 = route_position(r, s, &tangent);
    Json *l = find_id(get(p, "levels"), text(walk, "levelId"));
    double feet = num(l, "elevation"), eye = key.value[EYE];
    if (r->feet) {
        int a = 0, b = r->n - 1;
        double along0 = r->closed ? fmod(s, r->length) : s;
        while (b - a > 1) {
            int m = (a + b) / 2;
            if (r->cum[m] > along0)
                b = m;
            else
                a = m;
        }
        double fraction = clamp((along0 - r->cum[a]) / fmax(1e-8, r->cum[b] - r->cum[a]), 0, 1);
        feet = r->feet[a] + (r->feet[b] - r->feet[a]) * fraction;
    }
    *position = (V3){here0.x, feet + eye, here0.y};
    if (get(walk, "focus")) {
        V focus = pt(walk, "focus");
        *target = (V3){focus.x, feet + number(walk, "focusHeight", number(walk, "eyeHeight", 60)), focus.y};
        return;
    }
    V dir = r->closed || s + 54 <= r->length ? sub(route_position(r, s + 54, NULL), here0) : tangent;
    if (length(dir) < .0001)
        dir = tangent;
    double yaw = atan2(dir.y, dir.x), delta = remainder(yaw - r->yaw, 2 * PI);
    if (!r->started || s <= 0 || dt <= 0)
        r->yaw = yaw;
    else
        r->yaw += delta * (1 - exp(-7 * dt));
    r->started = true;
    double angle = r->yaw - key.value[HEADING] * PI / 180;
    *target = plus(*position, (V3){100 * cos(angle), 100 * tan(clamp(key.value[PITCH], -80, 80) * PI / 180),
                                   100 * sin(angle)});
}
/* Rebuild the camera turn for an arbitrary slider position. Only the last
   few seconds contribute appreciably to the exponential smoothing. */
void route_seek(Json *p, Json *walk, Route *r, double time, int fps, V3 *eye, V3 *target) {
    double rate = clamp(fps, 1, 120);
    time = clamp(time, 0, r->duration);
    double last = ceil(time * rate - 1e-8);
    r->started = false;
    if (!get(walk, "focus"))
        for (double k = fmax(0, last - 4 * rate); k < last; k++)
            route_pose(p, walk, r, k / rate, 1 / rate, eye, target);
    route_pose(p, walk, r, time, 1 / rate, eye, target);
}
static void fill_frame(Json *key, Route *r, double at0) {
    int k = 0;
    while (k + 1 < r->controls && r->keys[k + 1].distance <= at0 + 1e-9)
        k++;
    Key a = r->keys[k], b = k + 1 < r->controls ? r->keys[k + 1] : a;
    double t = clamp((at0 - a.distance) / fmax(1e-8, b.distance - a.distance), 0, 1);
    const char *names[] = {"eyeHeight", "pitch", "angle"};
    for (int j = 0; j < 3; j++) {
        if (get(key, names[j]))
            continue;
        double v0 = a.value[j] + (b.value[j] - a.value[j]) * t, unit0 = j == EYE ? 100 : 10;
        setnum(key, names[j], floor(v0 * unit0 + .5) / unit0);
    }
    if (!get(key, "speed"))
        setnum(key, "speed", floor(a.speed * 100 + .5) / 100);
}
static double nearest_path_point(const Route *r, V pos, V *hit, double *along) {
    double best = INFINITY;
    for (int k = 1; k < r->n; k++) {
        V p = closest(pos, r->pts[k - 1], r->pts[k]);
        double d = dist(p, pos);
        if (d < best) {
            best = d;
            *hit = p;
            if (along)
                *along = r->cum[k - 1] + dist(r->pts[k - 1], p);
        }
    }
    return best;
}
static double key_tolerance(void) {
    return 12 / fmax(.01, tool_zoom());
}
bool walk_key_preview(const Route *r, V *hit) {
    return app.variant == WALK_KEY_ADD && nearest_path_point(r, app.mouse, hit, NULL) <= key_tolerance();
}
int walk_key_at(Json *walk, V pos, bool erase0, Json *values, double tolerance) {
    Route r = {0};
    double s = 0, best;
    V hit = pos;
    if (!path_curve(walk, &r) || nearest_path_point(&r, pos, &hit, &s) > tolerance) {
        release_route(&r);
        return -1;
    }
    Json *pts = get(walk, "points");
    int index = -1, insert = 0;
    best = erase0 ? tolerance : 6.00001;
    for (int k = 0; k < r.controls; k++) {
        Json *p = r.keys[k].point;
        if (!p)
            continue;
        double gap = erase0 ? dist(xy(p), pos) : fabs(r.keys[k].distance - s);
        if (gap <= best && (!erase0 || get(p, "key"))) {
            best = gap;
            index = k;
        }
    }
    if (index >= 0) {
        Json *point0 = r.keys[index].point;
        EACH (pts, i)
            if (at(pts, i) == point0) {
                index = i;
                break;
            }
    }
    if (!erase0 && index < 0) {
        if (count(pts) >= 4096) {
            release_route(&r);
            return -1;
        }
        while (insert < r.controls && r.keys[insert].distance < s)
            insert++;
        index = count(pts);
        if (insert < r.controls && r.keys[insert].point)
            EACH (pts, i)
                if (at(pts, i) == r.keys[insert].point) {
                    index = i;
                    break;
                }
        hit = v(floor(hit.x * 1000 + .5) / 1000, floor(hit.y * 1000 + .5) / 1000);
        Json *new_point = push(pts, point(hit));
        memmove(pts->child + index + 1, pts->child + index, (size_t)(count(pts) - index - 1) * sizeof(Json *));
        pts->child[index] = new_point;
    }
    if (index >= 0) {
        Json *q = at(pts, index);
        if (erase0)
            unset(q, "key");
        else {
            Json *key = ensure(q, "key", OBJECT);
            if (!key)
                key = put(q, "key", node(OBJECT));
            fill_frame(key, &r, s);
            if (count(values))
                merge_fields(key, values);
        }
    }
    release_route(&r);
    return index;
}
typedef struct {
    Json *path;
    Route route;
    double elapsed, speed;
    ULONGLONG now;
    bool loop;
} Playback;
static Playback current;
bool walk_playing(void) {
    return current.path != NULL;
}
void walk_stop(void) {
    if (!current.path)
        return;
    if (app.main)
        KillTimer(app.main, 3);
    release_route(&current.route);
    drop(current.path);
    current = (Playback){0};
    if (!app.printing && app.lens)
        unset(app.lens, "playback");
    update_ui();
}
void walk_tick(ULONGLONG now) {
    if (!current.path)
        return;
    if (app.view != WALK_VIEW) {
        walk_stop();
        return;
    }
    double dt = now > current.now ? (double)(now - current.now) * .001 : 0;
    current.now = now;
    current.elapsed += dt * current.speed;
    bool end = current.elapsed >= current.route.duration;
    if (end && current.loop)
        current.elapsed = fmod(current.elapsed, current.route.duration);
    V3 eye, target;
    route_pose(plan(), current.path, &current.route, current.elapsed, dt, &eye, &target);
    V delta = v(eye.x - target.x, eye.z - target.z);
    app.target = v(eye.x, eye.z);
    app.eye = eye.y;
    app.yaw = atan2(delta.x, delta.y);
    app.pitch = clamp(atan2(eye.y - target.y, length(delta)), -1.57, 1.57);
    app.focus_length = fmax(1, hypot(length(delta), eye.y - target.y));
    if (end && !current.loop)
        walk_stop();
    redraw();
}
bool walk_play(Json *walk, bool loop, double speed) {
    Playback play = {.path = copy(walk), .speed = clamp(speed, .1, 16), .loop = loop};
    if (!path_curve(play.path, &play.route)) {
        release_route(&play.route);
        drop(play.path);
        return false;
    }
    route_heights(plan(), play.path, &play.route);
    walk_stop();
    set_tool(SELECT_TOOL);
    Json *levels = get(plan(), "levels");
    EACH (levels, i)
        if (is(play.path, "levelId", id(at(levels, i))) && i != app.level)
            change_floor(i);
    show_view(WALK_VIEW);
    frame_view();
    app.fov = clamp(number(play.path, "fov", number(camera_defaults(plan()), "fov", 55)), 10, 120);
    setstr(app.lens, "name", text(play.path, "name"));
    setbool(app.lens, "playback", true);
    play.now = GetTickCount64();
    current = play;
    walk_tick(play.now);
    if (app.main && !SetTimer(app.main, 3, 16, NULL)) {
        walk_stop();
        return false;
    }
    update_ui();
    return true;
}

static bool edit_key_values(HWND owner, Json *point0, bool fixed, bool last, Key k, const wchar_t *title,
                            bool can_clear) {
    Json *old = get(point0, "key");
    Json *key = old && old->kind == OBJECT ? copy(old) : node(OBJECT);
    Setting fields[7];
    int n = 0;
    fields[n++] = (Setting){L"Frame", "eyeHeight", L"Eye height", DISTANCE, k.value[EYE], -12000, 12000};
    if (!fixed) {
        fields[n++] = (Setting){
            L"Frame", "angle", L"Turn (degrees)", ANGLE_VALUE, remainder(k.value[HEADING], 360), -3600, 3600};
        fields[n++] = (Setting){L"Frame", "pitch", L"Tilt (degrees)", ANGLE_VALUE, k.value[PITCH], -80, 80};
    }
    if (!last)
        fields[n++] =
            (Setting){L"Frame", "speed", L"Speed after (in/s, 0 to inherit)", REAL_VALUE, k.speed, 0, 100000};
    fields[n++] = (Setting){L"Frame", "pause", L"Pause (seconds)", REAL_VALUE, 0, 0, 600};
    if (can_clear && count(key))
        fields[n++] = (Setting){L"Frame", "_clear", L"Clear key frame", CHECK_BOX};
    Inspector ui = {title, key, fields, n, owner};
    bool ok = inspect_settings(&ui);
    if (ok) {
        if (num(key, "pause") <= 0)
            unset(key, "pause");
        if (num(key, "speed") <= 0)
            unset(key, "speed");
        if (flag(key, "_clear") || !count(key))
            unset(point0, "key");
        else {
            unset(key, "_clear");
            put(point0, "key", key);
            key = NULL;
        }
    }
    drop(key);
    return ok;
}
int nearest_walk_key(const Route *r, double time) {
    int nearest = 0;
    double distance = INFINITY;
    for (int i = 0; i < r->controls; i++) {
        Key k = r->keys[i];
        double delta = fabs(clamp(time, k.arrival, k.departure) - time);
        if (delta < distance) {
            distance = delta;
            nearest = k.point ? i : 0;
        }
    }
    return nearest;
}
double adjacent_walk_key(const Route *r, double time, bool previous) {
    double dest = previous ? 0 : r->duration;
    for (int i = 0; i < r->controls; i++) {
        Key k = r->keys[i];
        if (i && i + 1 < r->controls && !count(get(k.point, "key")))
            continue;
        if (previous ? (k.arrival < time - .001 && k.arrival > dest)
                     : (k.arrival > time + .001 && k.arrival < dest))
            dest = k.arrival;
    }
    return dest;
}
bool walk_frame_editor(HWND owner, Json *walk, Route *route, int index) {
    if (!walk || !route || index < 0 || index >= route->controls || !route->keys[index].point)
        return false;
    Key k = route->keys[index];
    wchar_t title[128];
    swprintf(title, COUNT(title), L"Key Frame at Point %d (%.1f seconds)", index + 1, k.arrival);
    return edit_key_values(owner, k.point, get(walk, "focus") != NULL, index == route->controls - 1, k, title,
                           true);
}
bool path_spec(HWND owner, Json *o) {
    Json *draft = copy(o);
    Json *list = node(ARRAY);
    Route r = {0};
    bool frames = !visiting_specs() && path_curve(draft, &r);
    char info[128] = "";
    int selected = 0;
    if (frames) {
        double best = INFINITY;
        for (int i = 0; i < r.controls && r.keys[i].point; i++) {
            Key k = r.keys[i];
            char key[32], label[100];
            snprintf(key, sizeof key, "%d", i);
            snprintf(label, sizeof label, "%d    %.2f s%s", i + 1, k.arrival,
                     count(get(k.point, "key")) ? "    Key frame" : "");
            setstr(list_row(list, label, NULL), "id", key);
            double d = dist(xy(k.point), app.mouse);
            if (app.sel == o && at(get(o, "points"), app.picked_frame))
                d = dist(xy(k.point), xy(at(get(o, "points"), app.picked_frame)));
            if (d < best) {
                best = d;
                selected = i;
            }
        }
        char len[64];
        plan_length(len, r.length, plan());
        snprintf(info, sizeof info, "%s    %.1f s", len, r.duration);
    }
    release_route(&r);
    const Setting f[] = {
        {L"Path", "name", L"Name", LABEL},
        {L"Path", "eyeHeight", L"Eye height", DISTANCE, 60, -12000, 12000},
        {L"Path", "speed", L"Inches per second", REAL_VALUE, 36, 1, 100000},
        {L"Path", "fov", L"Field of view (degrees)", REAL_VALUE, number(camera_defaults(plan()), "fov", 55), 10,
         120},
        {L"Path", "pitch", L"Tilt (degrees)", ANGLE_VALUE, 0, -80, 80},
        {L"Path", "closed", L"Close path", CHECK_BOX},
        {L"Focus", "_look", L"Look at fixed point", CHECK_BOX, get(o, "focus") != NULL},
        {L"Focus", "focus.x", L"Focus X", DISTANCE, 0, -1e7, 1e7},
        {L"Focus", "focus.y", L"Focus Y", DISTANCE, 0, -1e7, 1e7},
        {L"Focus", "focusHeight", L"Focus height", DISTANCE, number(o, "eyeHeight", 60), -12000, 12000},
        {L"Key Frames", "_duration", L"Length and time", READ_FIELD, 0, 0, 0, info},
        {L"Key Frames", "_frame", L"Point and time", CHOICE, selected, 0, 0, NULL, list},
        {L"Key Frames", "_edit", L"Edit this frame after OK", CHECK_BOX}};
    Inspector ui = {L"Walkthrough Path", draft, f, COUNT(f) - (frames ? 0 : 3), owner};
    bool ok = inspect_settings(&ui);
    if (ok) {
        bool focus = option(draft, "_look", get(o, "focus") != NULL);
        unset(draft, "_look");
        bool edit = frames && flag(draft, "_edit");
        if (frames && get(draft, "_frame"))
            selected = atoi(text(draft, "_frame"));
        unset(draft, "_edit");
        unset(draft, "_frame");
        if (focus && !get(draft, "focus"))
            setpt(draft, "focus", v(0, 0));
        if (!focus) {
            unset(draft, "focus");
            unset(draft, "focusHeight");
        }
        if (!get(draft, "fov"))
            setnum(draft, "fov", number(camera_defaults(plan()), "fov", 55));
        if (!*text(draft, "name") || !path_curve(draft, &r)) {
            if (!visiting_specs())
                notice(L"Check the name and path length.");
            ok = false;
        } else if (edit)
            ok = walk_frame_editor(owner, draft, &r, selected);
        if (ok) {
            merge_fields(o, draft);
            if (!focus) {
                unset(o, "focus");
                unset(o, "focusHeight");
            }
        }
    }
    release_route(&r);
    drop(list);
    drop(draft);
    return ok;
}
bool walk_specification(Json *o) {
    if (!get(o, "points") || !get(o, "speed"))
        return false;
    if (!item_locked(o) && path_spec(app.main, o))
        changed(true);
    return true;
}
bool walk_key_click(V q) {
    if (app.variant != WALK_KEY_ADD && app.variant != WALK_KEY_DELETE)
        return false;
    Json *walk = find_id(get(plan(), "walkPaths"), id(app.tool_options));
    bool eligible = walk && app.sel == walk && selection_count() == 1 && !item_locked(walk);
    bool remove = app.variant == WALK_KEY_DELETE;
    int index = eligible ? walk_key_at(walk, q, remove, NULL, key_tolerance()) : -1;
    if (index >= 0) {
        app.picked_frame = index;
        changed(true);
    }
    set_tool(SELECT_TOOL);
    return index >= 0 || remove;
}
bool walk_command(int cmd) {
    if (cmd >= WALK_RECORD && cmd <= WALK_FRAME)
        return record_command(cmd);
    if (cmd == WALK_STOP) {
        walk_stop();
        return true;
    }
    if (cmd == WALK_PREVIEW) {
        Json *paths = get(plan(), "walkPaths");
        Json *walk = find_id(paths, id(app.sel));
        if (walk && walk_panel_path() == walk) {
            panel_close(P_WALK);
            return true;
        }
        if (!walk)
            walk = at(paths, 0);
        char path[1024] = "";
        if (walk)
            snprintf(path, sizeof path, "doc/walks/%s", id(walk));
        panel_reveal(P_WALK, path);
        return true;
    }
    if (cmd != WALK_KEY_ADD && cmd != WALK_KEY_DELETE)
        return false;
    Json *paths = get(plan(), "walkPaths"), *walk = NULL;
    if (!count(paths)) {
        notice(L"Draw a walkthrough path first.");
        return true;
    }
    if (app.sel && get(app.sel, "points"))
        walk = find_id(paths, id(app.sel));
    if (!walk)
        walk = walk_panel_path();
    if (!walk) {
        Json *rows = node(ARRAY);
        EACH (paths, i) {
            char hint[100];
            snprintf(hint, sizeof hint, "%d points, %.1f seconds", count(get(at(paths, i), "points")),
                     walk_curve(at(paths, i), NULL, NULL));
            list_row(rows, text(at(paths, i), "name"), hint);
        }
        int index = choose_item(NULL, L"Walkthrough Paths", rows, 0, L"Choose");
        drop(rows);
        walk = at(paths, index);
    }
    if (!walk || item_locked(walk))
        return true;
    if (cmd == app.variant && is(app.tool_options, "id", id(walk))) {
        set_tool(SELECT_TOOL);
        return true;
    }
    if (cmd == WALK_KEY_DELETE && app.sel == walk && selection_count() == 1 && app.picked_frame >= 0) {
        Json *pt0 = at(get(walk, "points"), app.picked_frame);
        if (get(pt0, "key")) {
            unset(pt0, "key");
            changed(true);
            set_tool(SELECT_TOOL);
        }
        return true;
    }
    {
        Json *data = node(OBJECT);
        setstr(data, "id", id(walk));
        Json *levels = get(plan(), "levels");
        EACH (levels, i)
            if (is(walk, "levelId", id(at(levels, i))) && i != app.level)
                change_floor(i);
        show_view(PLAN_VIEW);
        select_one(find_id(get(plan(), "walkPaths"), id(data)));
        start_variant(SELECT_TOOL, cmd, data);
    }
    return true;
}
