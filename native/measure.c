#include "desktop.h"

static int wall_gaps(Json *p, Json *w, double reach, double zoom, Json *s, Clearance *out) {
    V u = unit(vec(w)), a = pt(w, "a"), normal = perp(u);
    bool centers = is(s, "tempWalls", "centers");
    double half = centers ? 0 : num(w, "thickness") * .5;
    int limit = (int)clamp(number(s, "tempRowLimit", 1), 1, MAX_CLEARANCES / 2), n = 0;
    Json *walls = get(p, "walls");
    for (int side = -1; side <= 1; side += 2) {
        int start = n;
        EACH (walls, i) {
            Json *t = at(walls, i);
            if (t == w || !is(t, "levelId", text(w, "levelId")) || fabs(cross(u, unit(vec(t)))) > .0175)
                continue;
            V diff = sub(pt(t, "a"), a);
            double d = side * dot(diff, normal) - half - (centers ? 0 : num(t, "thickness") * .5);
            if (d < .5 || d > reach)
                continue;
            double ta = dot(diff, u), tb = dot(sub(pt(t, "b"), a), u), lo = fmax(0, fmin(ta, tb)),
                   hi = fmin(length(vec(w)), fmax(ta, tb));
            if (hi - lo < 1)
                continue;
            int k = start;
            while (k < n && out[k].value < d - .01)
                k++;
            if (k >= start + limit || (k < n && fabs(out[k].value - d) < .01))
                continue;
            if (n < start + limit)
                n++;
            for (int j = n - 1; j > k; j--)
                out[j] = out[j - 1];
            V x = add(along(w, lo + (hi - lo) * .3), mul(normal, half * side));
            out[k] = (Clearance){x, add(x, mul(normal, d * side)), {0}, d};
        }
        for (int j = start; j < n; j++)
            out[j].shift = mul(u, (j - start) * 36 / fmax(.02, zoom));
    }
    return n;
}
static int opening_gaps(Json *p, Json *o, double zoom, Clearance *out) {
    Json *w = host(p, o);
    if (!w)
        return 0;
    V u = unit(vec(w)), a = pt(w, "a"), n = mul(perp(u), -1);
    double s = num(o, "offset"), width = num(o, "width"), s0 = s - width * .5, s1 = s + width * .5;
    Json *run = dim_end_to_end(p, NULL, w, add(along(w, s), n));
    if (!run)
        return 0;
    double lo = dot(sub(pt(run, "a"), a), u), hi = dot(sub(pt(run, "b"), a), u);
    drop(run);
    Json *ops = get(p, "openings");
    EACH (ops, j) {
        Json *other = at(ops, j), *t = host(p, other);
        if (o == other || !t || !is(t, "levelId", text(w, "levelId")) || fabs(dot(unit(vec(t)), u)) < .9999)
            continue;
        V d = sub(along(t, num(other, "offset")), a);
        if (fabs(cross(d, u)) > .5)
            continue;
        double left = dot(d, u) - num(other, "width") * .5, right = dot(d, u) + num(other, "width") * .5;
        if (right <= s0 + .001)
            lo = fmax(lo, right);
        if (left >= s1 - .001)
            hi = fmin(hi, left);
    }
    int count0 = 0;
    V shift = mul(n, 16 / fmax(.02, zoom)), base = add(a, mul(n, num(w, "thickness") * .5));
    if (s0 - lo > .05)
        out[count0++] = (Clearance){add(base, mul(u, s0)), add(base, mul(u, lo)), shift, s0 - lo};
    if (hi - s1 > .05)
        out[count0++] = (Clearance){add(base, mul(u, s1)), add(base, mul(u, hi)), shift, hi - s1};
    return count0;
}
static int object_gaps(Json *p, Json *o, double reach, Clearance *out) {
    Json *walls = get(p, "walls");
    V x = rotate(v(1, 0), num(o, "rotation")), y = perp(x);
    double best[4] = {reach + 1, reach + 1, reach + 1, reach + 1};
    V dir[] = {x, mul(x, -1), y, mul(y, -1)}, origin[4];
    for (int k = 0; k < 4; k++) {
        double half = num(o, k < 2 ? "width" : "depth") * .5, h = num(o, k < 2 ? "depth" : "width") * .25;
        origin[k] = add(xy(o), sub(mul(dir[k], half), mul(k < 2 ? y : x, h)));
    }
    EACH (walls, i) {
        Json *w = at(walls, i);
        if (!is(w, "levelId", text(o, "levelId")))
            continue;
        V q[4];
        outline(walls, w, q);
        for (int k = 0; k < 4; k++) {
            if (inside(sub(origin[k], mul(dir[k], .01)), q, 4))
                continue;
            for (int j = 0; j < 4; j++) {
                V arm = sub(q[(j + 1) % 4], q[j]), delta = sub(q[j], origin[k]);
                double det = cross(dir[k], arm);
                if (fabs(det) < 1e-9)
                    continue;
                double s = cross(delta, dir[k]) / det, t = cross(delta, arm) / det;
                if (t >= -.01 && s >= -1e-6 && s <= 1 + 1e-6 && t < best[k])
                    best[k] = t;
            }
        }
    }
    int n = 0;
    for (int k = 0; k < 4; k++)
        if (best[k] >= .05 && best[k] <= reach)
            out[n++] = (Clearance){origin[k], add(origin[k], mul(dir[k], best[k])), {0}, best[k]};
    return n;
}
int clearances(Json *p, Json *o, double zoom, Clearance out[MAX_CLEARANCES]) {
    if (!o)
        return 0;
    Json *s = get(settings(p), "dimStyle");
    double reach = number(s, "tempReach", 600);
    const char *group = entity_group(p, o);
    int n = SAME(group, "walls")      ? wall_gaps(p, o, reach, zoom, s, out)
            : SAME(group, "openings") ? opening_gaps(p, o, zoom, out)
            : SAME(group, "objects")  ? object_gaps(p, o, reach, out)
                                      : 0;
    for (int j = 0; j < n; j++)
        dim_number(p, get(s, "fmt"), out[j].value, out[j].label);
    return n;
}
bool move_clearance(Json *o, V u, double current, double target) {
    if (!o || target < 0 || target > 1e6 || !isfinite(target))
        return false;
    V delta = mul(u, current - target);
    if (length(delta) < 1e-6)
        return true;
    Json *p = plan(), *w = host(p, o);
    if (w && find_id(get(p, "openings"), id(o)) == o) {
        double desired = num(o, "offset") + dot(delta, unit(vec(w)));
        double prev = num(o, "offset");
        double lo, hi;
        opening_span(p, w, prev, &lo, &hi);
        if (desired - num(o, "width") * .5 < lo || desired + num(o, "width") * .5 > hi)
            return false;
        bool ok = place_opening(p, w, o, desired) && fabs(num(o, "offset") - desired) < .01;
        if (!ok)
            setnum(o, "offset", prev);
        return ok;
    }
    return app.sel == o && selection_count() == 1 && transform_selection(delta, 0, v(0, 0), false);
}

static bool anchor_matches(Json *a, Json *item, const char *group) {
    if (SAME(group, "walls"))
        return is(a, "w", id(item));
    if (SAME(group, "objects"))
        return is(a, "k", "obj") && is(a, "o", id(item));
    return SAME(group, "openings") && is(a, "k", "open") && is(a, "o", id(item));
}
typedef struct {
    HWND field;
    Json *plan, *object;
    uint64_t revision;
    V at, direction;
    double current;
    bool resize;
    wchar_t initial[80];
} DistanceEdit;
static DistanceEdit edit;

static bool still_current(void) {
    return app.view == PLAN_VIEW && plan() == edit.plan && app.doc.revision == edit.revision && app.sel &&
           app.sel == edit.object && selection_count() == 1 && app.tool == SELECT_TOOL;
}

void position_measure(void) {
    if (!edit.field)
        return;
    if (!still_current()) {
        finish_measure(false, false);
        return;
    }
    V q = screen(edit.at);
    int width = (int)fmin(ui_px(160), fmax(app.width, 1)), height = ui_px(25);
    int x = (int)clamp(q.x - width * .5, 0, fmax(0, app.width - width));
    int y = (int)clamp(q.y - height * .5, 0, fmax(0, app.height - height));
    RECT r;
    GetWindowRect(edit.field, &r);
    MapWindowPoints(HWND_DESKTOP, app.canvas, (POINT *)&r, 2);
    if (r.left != x || r.top != y || r.right - x != width || r.bottom - y != height)
        SetWindowPos(edit.field, HWND_TOP, x, y, width, height, SWP_NOACTIVATE);
}

static bool ask_gap(V at0, V dir, double current, bool resize_wall) {
    if (!app.canvas || !IsWindow(app.canvas) || !app.sel || item_locked(app.sel))
        return false;
    finish_measure(false, false);
    char value[64];
    dim_number(plan(), property(settings(plan()), "dimStyle.fmt"), current, value);
    edit = (DistanceEdit){NULL, plan(), app.sel, app.doc.revision, at0, dir, current, resize_wall};
    wide(edit.initial, COUNT(edit.initial), value);
    HWND h = CreateWindowExW(WS_EX_CLIENTEDGE, L"EDIT", edit.initial, WS_CHILD | ES_CENTER | ES_AUTOHSCROLL, 0,
                             0, 1, 1, app.canvas, (HMENU)(INT_PTR)1, app.instance, NULL);
    if (!h)
        return false;
    edit.field = h;
    theme_control(h);
    SendMessageW(h, WM_SETFONT, (WPARAM)app.font, FALSE);
    SendMessageW(h, EM_SETLIMITTEXT, 120, 0);
    position_measure();
    ShowWindow(h, SW_SHOWNA);
    SetFocus(h);
    SendMessageW(h, EM_SETSEL, 0, -1);
    if (app.status)
        SetWindowTextW(app.status, resize_wall ? L"New wall length. Enter applies, Esc cancels."
                                               : L"New distance. Enter moves the selection, Esc cancels.");
    return true;
}

bool finish_measure(bool apply, bool retry) {
    HWND h = edit.field;
    if (!h)
        return true;
    bool valid = true, change = false;
    double target = edit.current;
    if (apply && IsWindow(h) && still_current() && !item_locked(app.sel)) {
        wchar_t data[128];
        char buf[512];
        GetWindowTextW(h, data, COUNT(data));
        if (wcscmp(data, edit.initial)) {
            Json *value = NULL;
            const Setting len = {L"Measurement", "value", L"New distance", DISTANCE, 0, 0, 1e6};
            valid = WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, data, -1, buf, sizeof buf, NULL, NULL) &&
                    parse_setting(&len, buf, units(plan()), &value);
            if (valid) {
                target = value->number;
                valid = !edit.resize || target > 1;
                change = valid && fabs(target - edit.current) > 1e-6;
            }
            drop(value);
        }
        if (!valid && retry) {
            SendMessageW(h, EM_SETSEL, 0, -1);
            if (app.status)
                SetWindowTextW(app.status, L"Enter a valid distance, or press Esc to cancel.");
            return false;
        }
    }
    DistanceEdit prior = edit;
    edit = (DistanceEdit){0};
    bool focus = GetFocus() == h;
    if (IsWindow(h))
        DestroyWindow(h);
    if (focus && app.canvas)
        SetFocus(app.canvas);
    if (change) {
        snprintf(app.action, sizeof app.action, "%s",
                 prior.resize ? "Change wall length" : "Move by dimension");
        bool ok = prior.resize ? resize_dimension(plan(), app.sel, target, true)
                               : move_clearance(app.sel, prior.direction, prior.current, target);
        changed(ok);
        valid = ok;
    }
    status();
    if (!valid && app.status)
        SetWindowTextW(app.status, L"That distance could not be applied.");
    redraw();
    return valid;
}

bool measure_input(MSG *m) {
    if (!edit.field)
        return false;
    if (!IsWindow(edit.field) || !still_current()) {
        finish_measure(false, false);
        return false;
    }
    if (m->hwnd == edit.field) {
        if (m->message == WM_KEYDOWN &&
            (m->wParam == VK_RETURN || m->wParam == VK_ESCAPE || m->wParam == VK_TAB)) {
            finish_measure(m->wParam != VK_ESCAPE, true);
            return true;
        }
        if (m->message == WM_MOUSEWHEEL)
            return false;
        TranslateMessage(m);
        DispatchMessageW(m);
        return true;
    }
    if (GetFocus() != edit.field || m->message == WM_LBUTTONDOWN || m->message == WM_RBUTTONDOWN ||
        m->message == WM_MBUTTONDOWN || m->message == WM_NCLBUTTONDOWN)
        finish_measure(true, false);
    return false;
}
bool measure_click(V q) {
    if (app.tool != SELECT_TOOL || selection_count() != 1 || !app.sel)
        return false;
    Json *p = plan(), *sel = app.sel;
    if (option(app.prefs, "temporaryDimensions", true)) {
        Clearance list[MAX_CLEARANCES];
        int n = clearances(p, sel, tool_zoom(), list);
        for (int i = 0; i < n; i++) {
            Clearance g = list[i];
            V a = add(g.a, g.shift), b = add(g.b, g.shift), d = mul(sub(q, mul(add(a, b), .5)), tool_zoom());
            if ((fabs(d.x) < 4. * (double)strlen(g.label) + 5 && fabs(d.y) < 13) ||
                dist(q, closest(q, a, b)) * tool_zoom() <= 4)
                return ask_gap(mul(add(a, b), .5), unit(sub(b, a)), g.value, false);
        }
    }
    const char *group = entity_group(p, sel);
    Json *dims = get(p, "dimensions");
    EACH (dims, i) {
        Json *d = at(dims, i), *anchors = get(d, "anchors");
        if (!here(d) || !anchors || is(d, "kind", "angular") || !object_visible(p, d, dim_layer(p, d), false))
            continue;
        DimLayout l = dim_layout(p, d);
        for (int j = 0; j < l.labels; j++) {
            DimText t = l.texts[j];
            if (t.secondary)
                continue;
            V delta = rotate(mul(sub(q, t.center), tool_zoom()), -t.angle);
            double size = l.size * tool_zoom();
            if (fabs(delta.x) > fmax((double)strlen(t.value_text) * size * .3, 10) + 4 ||
                fabs(delta.y) > fmax(size * .7, 7) + 3)
                continue;
            if (d == sel) {
                if (!resize_dimension(p, d, 0, false))
                    continue;
                free_dim_layout(&l);
                return ask_gap(t.center, v(0, 0), t.raw, true);
            }
            bool left = anchor_matches(at(anchors, t.from), sel, group),
                 right = anchor_matches(at(anchors, t.to), sel, group);
            if (left == right)
                continue;
            if (SAME(group, "walls") && fabs(dot(unit(vec(sel)), l.u)) > .1)
                continue;
            if (SAME(group, "openings") && fabs(dot(unit(vec(host(p, sel))), l.u)) < .9)
                continue;
            V dir = mul(l.u, left ? 1 : -1);
            free_dim_layout(&l);
            return ask_gap(t.center, dir, t.raw, false);
        }
        free_dim_layout(&l);
    }
    return false;
}
