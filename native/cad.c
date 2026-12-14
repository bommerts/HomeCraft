#include "exchange.h"

static V control(Json *pts, int i, bool closed) {
    int n = count(pts);
    return xy(at(pts, closed ? (i + n) % n : i < 0 ? 0 : i >= n ? n - 1 : i));
}
static V spline_at(V a, V b, V c, V d, double t) {
    V u = mul(sub(c, a), .5), w = mul(sub(d, b), .5);
    return add(add(mul(b, (1 + 2 * t) * (1 - t) * (1 - t)), mul(c, t * t * (3 - 2 * t))),
               add(mul(u, t * (1 - t) * (1 - t)), mul(w, t * t * (t - 1))));
}
// Include extrema between control points without depending on display tessellation.
static void spline_extrema(Bounds *box, V a, V b, V c, V d, double u, double w, double delta) {
    // Catmull-Rom derivative A*t^2 + B*t + C for one coordinate.
    double qa = 3 * (u + w - 2 * delta), qb = 2 * (3 * delta - 2 * u - w);
    double roots[2] = {0};
    int n = 0;
    if (fabs(qa) < 1e-12) {
        if (fabs(qb) > 1e-12)
            roots[n++] = -u / qb;
    } else {
        double disc = qb * qb - 4 * qa * u;
        if (disc >= 0) {
            double q = -.5 * (qb + copysign(sqrt(disc), qb));
            roots[n++] = q / qa;
            if (q != 0)
                roots[n++] = u / q;
        }
    }
    for (int i = 0; i < n; i++)
        if (roots[i] > 0 && roots[i] < 1)
            include(box, spline_at(a, b, c, d, roots[i]));
}
void include_cad(Bounds *box, Json *shape) {
    Json *pts = get(shape, "pts");
    int n = count(pts);
    if (!n || n > 65536)
        return;
    V a = xy(at(pts, 0));
    if (is(shape, "kind", "circle") || is(shape, "kind", "ellipse")) {
        double rx = number(shape, "rx", num(shape, "r")), ry = number(shape, "ry", rx);
        double rot = num(shape, "rot"), co = cos(rot), si = sin(rot);
        if (rx <= 0 || ry <= 0)
            return;
        V radius;
        if (flag(shape, "oval")) {
            double r = fmin(rx, ry);
            V arm = rotate(v(rx - r, ry - r), rot);
            radius = v(fabs(arm.x) + r, fabs(arm.y) + r);
        } else
            radius = v(hypot(rx * co, ry * si), hypot(rx * si, ry * co));
        include(box, sub(a, radius));
        include(box, add(a, radius));
        return;
    }
    EACH (pts, i)
        include(box, xy(at(pts, i)));
    if (n == 3 && is(shape, "kind", "arc")) {
        V center;
        double sweep;
        if (!arc_geometry(a, xy(at(pts, 1)), xy(at(pts, 2)), &center, &sweep))
            return;
        V arm = sub(a, center);
        double r = length(arm);
        V axes[4] = {v(r, 0), v(0, r), v(-r, 0), v(0, -r)};
        for (int j = 0; j < 4; j++) {
            double angle = atan2(cross(arm, axes[j]), dot(arm, axes[j]));
            if (angle * sweep < 0)
                angle += sweep > 0 ? 2 * PI : -2 * PI;
            if (fabs(angle) <= fabs(sweep))
                include(box, add(center, axes[j]));
        }
    } else if (n >= 3 && n < 65536 && is(shape, "kind", "spline")) {
        bool closed = flag(shape, "closed");
        for (int j = 0; j < (closed ? n : n - 1); j++) {
            V p = control(pts, j - 1, closed), q = control(pts, j, closed), r = control(pts, j + 1, closed),
              s = control(pts, j + 2, closed);
            V u = mul(sub(r, p), .5), w = mul(sub(s, q), .5), diff = sub(r, q);
            spline_extrema(box, p, q, r, s, u.x, w.x, diff.x);
            spline_extrema(box, p, q, r, s, u.y, w.y, diff.y);
        }
    }
}
/* Returns a ring without a repeated closing vertex. The caller frees the vertices. */
CadPath cad_path(Json *o, int detail) {
    Json *pts = get(o, "pts");
    int n = count(pts);
    if (!n || n > 65536)
        return (CadPath){0};
    CadPath path0 = {.closed = flag(o, "closed")};
    V a = xy(at(pts, 0)), center;
    double sweep;
    int sides = (int)clamp(detail ? detail : 96, 4, 1024);
    if (is(o, "kind", "circle") || is(o, "kind", "ellipse")) {
        double rx = number(o, "rx", num(o, "r")), ry = number(o, "ry", rx), rot = num(o, "rot");
        if (rx <= 0 || ry <= 0)
            return path0;
        path0.closed = true;
        path0.p = resize(NULL, (size_t)(sides + 4) * sizeof(V));
        if (flag(o, "oval")) {
            double r = fmin(rx, ry);
            for (int j = 0; j < 4; j++) {
                V corner = v((j == 0 || j == 3 ? 1 : -1) * (rx - r), (j < 2 ? 1 : -1) * (ry - r));
                for (int i = 0; i <= sides / 4; i++) {
                    V q = add(
                        a, rotate(add(corner, rotate(v(r, 0), (j + i / (double)(sides / 4)) * PI / 2)), rot));
                    if (!path0.n || dist(path0.p[path0.n - 1], q) > 1e-6)
                        path0.p[path0.n++] = q;
                }
            }
            if (path0.n > 1 && dist(path0.p[0], path0.p[path0.n - 1]) < 1e-6)
                path0.n--;
        } else
            for (int i = 0; i < sides; i++) {
                double t = 2 * PI * i / sides;
                path0.p[path0.n++] = add(a, rotate(v(rx * cos(t), ry * sin(t)), rot));
            }
    } else if (n == 3 && is(o, "kind", "arc") &&
               arc_geometry(a, xy(at(pts, 1)), xy(at(pts, 2)), &center, &sweep)) {
        int parts = (int)fmax(2, ceil(sides * fabs(sweep) / (2 * PI)));
        path0.p = resize(NULL, (size_t)(parts + 1) * sizeof(V));
        for (int i = 0; i <= parts; i++)
            path0.p[path0.n++] = add(center, rotate(sub(a, center), sweep * i / parts));
    } else if (n >= 3 && is(o, "kind", "spline") && n < 65536) {
        int spans = path0.closed ? n : n - 1;
        int per = (int)clamp(sides / 8, 1, 65535 / spans);
        path0.p = resize(NULL, ((size_t)spans * per + 1) * sizeof(V));
        for (int i = 0; i < spans; i++) {
            V p0 = control(pts, i - 1, path0.closed), p1 = control(pts, i, path0.closed),
              p2 = control(pts, i + 1, path0.closed), p3 = control(pts, i + 2, path0.closed);
            for (int k = 0; k < per; k++)
                path0.p[path0.n++] = spline_at(p0, p1, p2, p3, (double)k / per);
        }
        if (!path0.closed)
            path0.p[path0.n++] = xy(at(pts, n - 1));
    } else {
        path0.p = resize(NULL, (size_t)n * sizeof(V));
        EACH (pts, i)
            path0.p[path0.n++] = xy(at(pts, i));
    }
    return path0;
}
double cad_length(Json *o) {
    Json *pts = get(o, "pts");
    V center;
    double sweep;
    if (is(o, "kind", "circle"))
        return 2 * PI * num(o, "r");
    if (is(o, "kind", "arc") && count(pts) == 3 &&
        arc_geometry(xy(at(pts, 0)), xy(at(pts, 1)), xy(at(pts, 2)), &center, &sweep))
        return fabs(sweep) * dist(xy(at(pts, 0)), center);
    if (is(o, "kind", "ellipse") && flag(o, "oval"))
        return 2 * PI * fmin(num(o, "rx"), num(o, "ry")) + 4 * fabs(num(o, "rx") - num(o, "ry"));
    CadPath path0 = cad_path(o, 256);
    double len = 0;
    for (int i = 1; i < path0.n; i++)
        len += dist(path0.p[i - 1], path0.p[i]);
    if (path0.closed && path0.n > 1)
        len += dist(path0.p[0], path0.p[path0.n - 1]);
    free(path0.p);
    return len;
}
double cad_area(Json *o) {
    if (is(o, "kind", "circle"))
        return PI * num(o, "r") * num(o, "r");
    if (is(o, "kind", "ellipse")) {
        double x = num(o, "rx"), y = num(o, "ry"), r = fmin(x, y);
        return flag(o, "oval") ? PI * r * r + 4 * r * fabs(x - y) : PI * x * y;
    }
    if (!flag(o, "closed"))
        return 0;
    CadPath path0 = cad_path(o, 128);
    double area = 0;
    for (int i = 0; i < path0.n; i++)
        area += cross(path0.p[i], path0.p[(i + 1) % path0.n]);
    free(path0.p);
    return fabs(area) * .5;
}
void normalize_cad(Json *p) {
    Json *levels = get(p, "levels"), *defs = get(p, "cadBlockDefs"), *blocks = get(p, "cadBlocks"),
         *shapes = get(p, "cadShapes");
    for (int i = count(blocks) - 1; i >= 0; i--) {
        Json *o = at(blocks, i);
        if (!find_id(defs, text(o, "def")) || !find_id(levels, text(o, "levelId")))
            remove_at(blocks, i);
    }
    for (int i = count(defs) - 1; i >= 0; i--) {
        Json *def = at(defs, i);
        bool used = false;
        EACH (blocks, j)
            if (is(at(blocks, j), "def", id(def))) {
                used = true;
                break;
            }
        if (!used)
            remove_at(defs, i);
    }
    for (int i = count(shapes) - 1; i >= 0; i--) {
        Json *o = at(shapes, i), *pts = get(o, "pts");
        if (!*text(o, "levelId") && count(levels))
            setstr(o, "levelId", id(at(levels, 0)));
        bool valid = (count(pts) >= 1) && find_id(levels, text(o, "levelId")) != NULL;
        if (is(o, "kind", "circle"))
            valid = valid && num(o, "r") > .05;
        else if (is(o, "kind", "ellipse"))
            valid = valid && num(o, "rx") > .05 && num(o, "ry") > .05;
        else if (is(o, "kind", "arc"))
            valid = valid && count(pts) == 3;
        else if (is(o, "kind", "line") || is(o, "kind", "polyline") || is(o, "kind", "spline")) {
            bool length0 = false;
            for (int j = 1; j < count(pts) && !length0; j++)
                length0 = dist(xy(at(pts, j)), xy(at(pts, 0))) > .05;
            valid = valid && length0;
        }
        if (!valid)
            remove_at(shapes, i);
    }
}
static const char *const arc_mode[] = {"free", "center", "startEndOn", "tangent", "about"};
int cad_arc_mode(void) {
    for (int i = 0; i < COUNT(arc_mode); i++)
        if (is(app.prefs, "arcCreationMode", arc_mode[i]))
            return CAD_ARC_FREE + i;
    return CAD_ARC_FREE;
}
static Json *triplet(V a, V mid, V b) {
    Json *pts = node(ARRAY);
    push(pts, point(a));
    push(pts, point(mid));
    push(pts, point(b));
    return pts;
}
Json *cad_arc_points(int mode, V a, V b, V c, double sweep) {
    V center;
    double delta;
    if (mode == CAD_ARC_FREE || mode == CAD_ARC_THIRD) {
        if (dist(a, b) < .05 || !arc_geometry(a, c, b, &center, &delta))
            return NULL;
        return triplet(a, c, b);
    }
    if (mode == CAD_ARC_TANGENT) {
        V t = sub(b, a);
        if (length(t) < 1e-6)
            return NULL;
        V n = perp(unit(t)), d = sub(c, a);
        double den = 2 * dot(d, n);
        if (fabs(den) < 1e-6 || length(d) < .25)
            return NULL;
        double k = dot(d, d) / den;
        center = add(a, mul(n, k));
        V u = sub(a, center), w = sub(c, center);
        delta = atan2(cross(u, w), dot(u, w));
        if (k * delta < 0)
            delta += k > 0 ? 2 * PI : -2 * PI;
        return triplet(a, add(center, rotate(u, delta * .5)), c);
    }
    V radial = sub(b, a);
    if (length(radial) < .25 || fabs(sweep) < 1e-6)
        return NULL;
    sweep = clamp(sweep, .002 - 2 * PI, 2 * PI - .002);
    return triplet(b, add(a, rotate(radial, sweep * .5)), add(a, rotate(radial, sweep)));
}
static V cad_round(V p) {
    return v(floor(p.x * 1000 + .5) * .001, floor(p.y * 1000 + .5) * .001);
}

/* Drag the real outline in previews and on release. A box retains its local axes. */
bool cad_drag_shape(Json *o, int handle, V start, V end) {
    Json *pts = get(o, "pts");
    int n = count(pts);
    if (!n || !isfinite(end.x + end.y))
        return false;
    V a = xy(at(pts, 0));
    if (!handle || handle == GRIP_MOVE) {
        translate_body(o, sub(end, start));
        return true;
    }
    if (is(o, "kind", "circle") && handle == GRIP_EDGE) {
        setnum(o, "r", clamp(round(1000 * dist(a, end)) * .001, .5, 1000000));
        return true;
    }
    if (is(o, "kind", "ellipse")) {
        if (handle == GRIP_ROTATE) {
            double delta = grip_angle(a, start, end, app.drag_ctrl, app.drag_shift);
            setnum(o, "rot", remainder(num(o, "rot") + delta, 2 * PI));
            return true;
        }
        if (handle != GRIP_EDGE && handle != GRIP_EDGE + 1)
            return false;
        bool vertical = handle == GRIP_EDGE + 1;
        V u = rotate(v(1, 0), num(o, "rot") + (vertical ? PI * .5 : 0));
        double size = round(fabs(dot(u, sub(end, a))) * 1000) * .001;
        setnum(o, vertical ? "ry" : "rx", clamp(size, .5, 1000000));
        return true;
    }
    if (handle < 100)
        return false;
    int index = (handle - 100) / 2;
    if (index >= n)
        return false;
    V dest = cad_round(end), p = xy(at(pts, index));
    int next = (index + 1) % n, prev = (index + n - 1) % n;
    if (handle % 2) {
        if (!is(o, "kind", "polyline") || (next == 0 && !flag(o, "closed")))
            return false;
        V b = xy(at(pts, next));
        if (dist(p, b) < 1e-7)
            return false;
        V normal = perp(unit(sub(b, p)));
        double move = dot(sub(end, start), normal);
        if (!app.drag_ctrl && option(app.prefs, "gridSnaps", true)) {
            double grid = clamp(number(app.prefs, "grid", units(plan()) >= MM ? 10 / 25.4 : 1), .001, 12000);
            move = round(move / grid) * grid;
        }
        V delta = mul(normal, move), q = cad_round(add(p, delta)), r = cad_round(add(b, delta));
        if (n > 2 && (((index || flag(o, "closed")) && dist(q, xy(at(pts, prev))) < .05) ||
                      ((next + 1 < n || flag(o, "closed")) && dist(r, xy(at(pts, (next + 1) % n))) < .05)))
            return false;
        setxy(at(pts, index), q);
        setxy(at(pts, next), r);
    } else if (n == 4 && flag(o, "box") && flag(o, "closed")) {
        V opposite = xy(at(pts, (index + 2) % 4)), d = sub(dest, opposite);
        V ux = unit(sub(xy(at(pts, next)), opposite)), uy = perp(ux);
        if (fabs(dot(d, ux)) < .05 || fabs(dot(d, uy)) < .05)
            return false;
        setxy(at(pts, index), dest);
        setxy(at(pts, next), cad_round(add(opposite, mul(ux, dot(ux, d)))));
        setxy(at(pts, prev), cad_round(add(opposite, mul(uy, dot(uy, d)))));
    } else {
        if (n > 1 && (((index || flag(o, "closed")) && dist(dest, xy(at(pts, prev))) < .05) ||
                      ((next || flag(o, "closed")) && dist(dest, xy(at(pts, next))) < .05)))
            return false;
        if (is(o, "kind", "arc")) {
            V center;
            double sweep;
            if (n != 3 || !arc_geometry(index == 0 ? dest : a, index == 1 ? dest : xy(at(pts, 1)),
                                        index == 2 ? dest : xy(at(pts, 2)), &center, &sweep))
                return false;
        }
        setxy(at(pts, index), dest);
        unset(o, "rect");
    }
    return true;
}
static void use_defaults(Json *p, Json *o) {
    Json *cfg = get(settings(p), "cadDefaults");
    bool closed = flag(o, "closed") || is(o, "kind", "ellipse") || is(o, "kind", "circle");
    const char *keys[] = {"color", "weight", "layer", "dash", "fill", "arrowStart", "arrowEnd"};
    for (int i = 0; i < COUNT(keys); i++) {
        Json *val = get(cfg, keys[i]);
        if (!val)
            continue;
        if (i == 4 && (!closed || !*str(val)))
            continue;
        if (i >= 5 && (closed || is(o, "kind", "point") || SAME(str(val), "none")))
            continue;
        put(o, keys[i], copy(val));
    }
}
Json *cad_create(Json *p, const char *level, const char *kind, Json *pts, bool closed) {
    if (!p || !level || !count(pts))
        return NULL;
    Json *o = create(p, "cadShapes", level);
    setstr(o, "kind", kind);
    put(o, "pts", copy(pts));
    if (closed)
        setbool(o, "closed", true);
    use_defaults(p, o);
    return o;
}
static Json *add_draft(Json *shape) {
    if (!shape)
        return NULL;
    Json *o = create(plan(), "cadShapes", level_id());
    merge_fields(o, shape);
    drop(shape);
    return o;
}
static Json *box_shape(int cmd, V a, V b) {
    double x = fabs(a.x - b.x), y = fabs(a.y - b.y);
    bool circle = cmd == CIRCLE_TOOL || cmd == CAD_CIRCLE_RAD, ellipse = cmd == CAD_ELLIPSE || cmd == CAD_OVAL;
    double radius = dist(a, b) * (cmd == CAD_CIRCLE_RAD ? 1 : .5);
    if (circle ? radius < .25 : x < 1 || y < 1)
        return NULL;
    Json *o = node(OBJECT), *pts = put(o, "pts", node(ARRAY));
    setstr(o, "kind", circle ? "circle" : ellipse ? "ellipse" : "polyline");
    if (circle || ellipse)
        push(pts, point(cad_round(cmd == CAD_CIRCLE_RAD ? a : mul(add(a, b), .5))));
    else {
        double x0 = fmin(a.x, b.x), x1 = fmax(a.x, b.x), y0 = fmin(a.y, b.y), y1 = fmax(a.y, b.y);
        push(pts, point(cad_round(v(x0, y0))));
        push(pts, point(cad_round(v(x1, y0))));
        push(pts, point(cad_round(v(x1, y1))));
        push(pts, point(cad_round(v(x0, y1))));
        setbool(o, "closed", true);
        setbool(o, cmd == CAD_BOX ? "box" : "rect", true);
    }
    if (circle)
        setnum(o, "r", round(radius * 1000) * .001);
    if (ellipse) {
        setnum(o, "rx", x * .5);
        setnum(o, "ry", y * .5);
        if (cmd == CAD_OVAL)
            setbool(o, "oval", true);
    }
    use_defaults(plan(), o);
    return o;
}
Json *cad_box(int cmd, V a, V b) {
    return add_draft(box_shape(cmd, a, b));
}
static Json *line_shape(V a, V b, int cmd) {
    a = cad_round(a);
    b = cad_round(b);
    if (dist(a, b) <= .05)
        return NULL;
    Json *o = node(OBJECT), *pts = put(o, "pts", node(ARRAY));
    setstr(o, "kind", "line");
    push(pts, point(a));
    push(pts, point(b));
    if (cmd == CAD_GUIDE) {
        setstr(o, "layer", "cad-construction");
        setbool(o, "construction", true);
        if (flag(get(settings(plan()), "cadDefaults"), "constructionInfinite"))
            setbool(o, "infinite", true);
        setstr(o, "dash", "dashed");
    } else {
        use_defaults(plan(), o);
        if (cmd == CAD_ARROW)
            setstr(o, "arrowEnd", "arrow");
    }
    return o;
}
static Json *cad_line(V a, V b, int cmd) {
    return add_draft(line_shape(a, b, cmd));
}
static Json *chain_shape(Json *pts, bool closed) {
    Json *o = node(OBJECT), *clean = put(o, "pts", node(ARRAY));
    EACH (pts, i) {
        V q = cad_round(xy(at(pts, i)));
        if (!count(clean) || dist(q, xy(at(clean, count(clean) - 1))) > .05)
            push(clean, point(q));
    }
    if (count(clean) > 3 && dist(xy(at(clean, 0)), xy(at(clean, count(clean) - 1))) < .5) {
        remove_at(clean, count(clean) - 1);
        closed = true;
    }
    if (count(clean) < 2) {
        drop(o);
        return NULL;
    }
    if (closed && count(clean) >= 3)
        setbool(o, "closed", true);
    setstr(o, "kind", app.variant == CAD_SPLINE ? (count(clean) < 3 ? "line" : "spline") : "polyline");
    use_defaults(plan(), o);
    return o;
}
static void finish_poly(Json *pts) {
    if (add_draft(chain_shape(pts, false)))
        changed(true);
}
void cad_add_point(V q) {
    if (!app.cad_points)
        app.cad_points = node(ARRAY);
    if (count(app.cad_points) >= 4096)
        remove_at(app.cad_points, 0);
    Json *item = push(app.cad_points, point(cad_round(q)));
    setstr(item, "levelId", level_id());
    update_ui();
    redraw();
}
static V current_point(void) {
    for (int i = count(app.cad_points) - 1; i >= 0; i--)
        if (here(at(app.cad_points, i)))
            return xy(at(app.cad_points, i));
    return v(0, 0);
}
static Json *typed_arc(Json *values) {
    V c = v(num(values, "cx"), num(values, "cy"));
    double r = num(values, "r"), from = num(values, "from"), delta = fmod(num(values, "to") - from, 2 * PI);
    if (delta < 0)
        delta += 2 * PI;
    if (delta < 1e-6 * PI / 180 || r < .1)
        return NULL;
    delta = fmin(delta, 359.9 * PI / 180);
    V a[3];
    for (int i = 0; i < 3; i++)
        a[i] = cad_round(add(c, rotate(v(r, 0), -from - i * delta * .5)));
    double actual;
    V center;
    if (!arc_geometry(a[0], a[1], a[2], &center, &actual))
        return NULL;
    return triplet(a[0], a[1], a[2]);
}
typedef struct {
    Inspector *ui;
    Json *points;
    char arc[80];
} ArcInput;
static void typed_arc_changed(HWND h, Json *edits, void *context) {
    ArcInput *dialog = context;
    Json *draft = copy(dialog->ui->target);
    merge_fields(draft, edits);
    drop(dialog->points);
    dialog->points = typed_arc(draft);
    dialog->ui->validation_error =
        dialog->points ? NULL : L"Enter a positive radius and different start and end angles.";
    if (dialog->points) {
        double sweep = fmod(num(draft, "to") - num(draft, "from"), 2 * PI);
        if (sweep < 0)
            sweep += 2 * PI;
        snprintf(dialog->arc, sizeof dialog->arc, "%.6g degrees", fmin(359.9, sweep * 180 / PI));
    } else
        strcpy(dialog->arc, "No arc");
    refresh_inspector_field(h, "_sweep");
    drop(draft);
}
static void typed_cad(int cmd) {
    V base = current_point();
    if (cmd == CAD_INPUT_POINT || cmd == CAD_INPUT_LINE) {
        V q = cmd == CAD_INPUT_POINT ? base : add(base, v(120, 0));
        if (enter_location(cmd, &base, &q)) {
            if (cmd == CAD_INPUT_POINT)
                cad_add_point(q);
            else if (cad_line(base, q, LINE_TOOL)) {
                cad_add_point(q);
                changed(true);
            } else
                notice(L"Enter a line with distinct endpoints.");
        }
        return;
    }
    Json *draft = node(OBJECT);
    setnum(draft, "cx", base.x);
    setnum(draft, "cy", base.y);
    setnum(draft, "r", 36);
    setnum(draft, "to", PI / 2);
    ArcInput arc = {0};
    const Setting f[] = {{L"Arc", "cx", L"Center X", DISTANCE, 0, -1e7, 1e7},
                         {L"Arc", "cy", L"Center Y", DISTANCE, 0, -1e7, 1e7},
                         {L"Arc", "r", L"Radius", POSITIVE, 36, .1, 1e7},
                         {L"Arc", "from", L"Start angle (degrees)", DEGREES},
                         {L"Arc", "to", L"End angle (degrees)", DEGREES, PI / 2},
                         {L"Arc", "_sweep", L"Counterclockwise sweep", READ_FIELD, 0, 0, 0, arc.arc}};
    Inspector ui = {L"New CAD Arc", draft, f, COUNT(f), .context = &arc, .on_edit = typed_arc_changed};
    arc.ui = &ui;
    if (inspect_settings(&ui) && arc.points && cad_create(plan(), level_id(), "arc", arc.points, false)) {
        cad_add_point(xy(at(arc.points, 2)));
        changed(true);
    }
    drop(arc.points);
    drop(draft);
}

static const char stroke_styles[] = "solid=Solid|dashed=Dashed|dotted=Dotted|center=Centerline|hidden=Hidden";
static const char arrow_styles[] = "none=None|arrow=Filled arrow|open=Open arrow|dot=Dot|tick=Tick";
Json *cad_layer_choices(const char *current) {
    Json *rows = node(ARRAY), *built = get(app.lib.data, "layers"), *custom = get(plan(), "userLayers");
    EACH (built, i) {
        Json *entry = at(built, i);
        if (is(entry, "group", "Annotation") || !strncmp(id(entry), "cad", 3) || SAME(id(entry), current))
            setstr(list_row(rows, text(entry, "name"), NULL), "id", id(entry));
    }
    EACH (custom, i) {
        Json *entry = at(custom, i);
        char key[512];
        snprintf(key, sizeof key, "user:%s", id(entry));
        setstr(list_row(rows, text(entry, "name"), NULL), "id", key);
    }
    if (*current && !find_id(rows, current))
        setstr(list_row(rows, current, NULL), "id", current);
    return rows;
}
int cad_default_fields(Setting *out, Json *layers) {
    const Setting f[] = {
        {L"CAD", "cadDefaults.layer", L"Layer", CHOICE, 0, 0, 0, "cad", layers},
        {L"CAD", "cadDefaults.color", L"Line color", HEX_COLOR, 0, 0, 0, "#2b2a26"},
        {L"CAD", "cadDefaults.weight", L"Line weight", REAL_VALUE, 1, .25, 24},
        {L"CAD", "cadDefaults.dash", L"Line style", CHOICE, 0, 0, 0, stroke_styles},
        {L"CAD", "cadDefaults.fill", L"Fill color (blank for none)", HEX_COLOR},
        {L"CAD", "cadDefaults.constructionInfinite", L"Infinite construction lines", CHECK_BOX},
        {L"CAD arrows", "cadDefaults.arrowStart", L"Start arrowhead", CHOICE, 0, 0, 0, arrow_styles},
        {L"CAD arrows", "cadDefaults.arrowEnd", L"End arrowhead", CHOICE, 0, 0, 0, arrow_styles},
        {L"CAD arrows", "cadDefaults.arrowSize", L"Arrow size", POSITIVE, 9, 1, 96},
        {L"CAD editing", "cadDefaults.filletRadius", L"Fillet radius", DISTANCE, 12, 0, 12000},
        {L"CAD editing", "cadDefaults.chamfer", L"Chamfer distance", DISTANCE, 6, 0, 12000},
        {L"CAD editing", "cadDefaults.offset", L"Offset distance", POSITIVE, 12, .1, 12000}};
    _Static_assert(COUNT(f) <= CAD_DEFAULT_FIELDS, "CAD defaults field capacity");
    memcpy(out, f, sizeof f);
    return COUNT(f);
}
static double cad_heading(V d) {
    double a = atan2(-d.y, d.x);
    return a < 0 ? a + 2 * PI : a;
}
static void cad_dialog(Json *o) {
    Json *draft = copy(o), *pts = get(draft, "pts");
    int count0 = count(pts), n = 0;
    bool line = is(o, "kind", "line") && count0 == 2, circle = is(o, "kind", "circle"),
         ellipse = is(o, "kind", "ellipse");
    bool arc = is(o, "kind", "arc"), poly = is(o, "kind", "polyline") || is(o, "kind", "spline");
    bool box = poly && count0 == 4 && flag(o, "closed") && (flag(o, "box") || flag(o, "rect"));
    bool guide = flag(o, "construction");
    const char *current = object_layer(plan(), o, default_layer(o));
    Json *layers = cad_layer_choices(current);
    V a = xy(at(pts, 0)), b = xy(at(pts, 1)), ab = sub(b, a), ad = sub(xy(at(pts, 3)), a);
    V center = box ? mul(add(a, xy(at(pts, 2))), .5) : a;
    double len = cad_length(o), area = cad_area(o), heading = cad_heading(ab), h = length(ad), w = length(ab);
    char size[64], surface[96], radius[64], angle[64], vertices[32];
    Setting f[30];
    if (line) {
        f[n++] = (Setting){L"Geometry", "_length", L"Length", POSITIVE, len, .1, 2000000};
        f[n++] = (Setting){L"Geometry", "_angle", L"Angle (degrees)", DEGREES, heading};
        f[n++] = (Setting){L"Geometry", "first.x", L"Start X", DISTANCE, a.x};
        f[n++] = (Setting){L"Geometry", "first.y", L"Start Y", DISTANCE, a.y};
        f[n++] = (Setting){L"Geometry", "last.x", L"End X", DISTANCE, b.x};
        f[n++] = (Setting){L"Geometry", "last.y", L"End Y", DISTANCE, b.y};
        f[n++] = (Setting){L"Geometry", "construction", L"Construction line", CHECK_BOX};
        f[n++] = (Setting){L"Geometry", "infinite", L"Infinite length", CHECK_BOX};
    } else if (circle || ellipse || box || count0 == 1) {
        f[n++] = (Setting){L"Geometry", "first.x", circle || ellipse || box ? L"Center X" : L"X", DISTANCE,
                           center.x};
        f[n++] = (Setting){L"Geometry", "first.y", circle || ellipse || box ? L"Center Y" : L"Y", DISTANCE,
                           center.y};
        if (circle) {
            f[n++] = (Setting){L"Geometry", "r", L"Radius", POSITIVE, 12, .1, 1000000};
            f[n++] = (Setting){L"Geometry", "_diameter", L"Diameter", POSITIVE, 2 * num(o, "r"), .2, 2000000};
        }
        if (ellipse || box) {
            f[n++] = (Setting){L"Geometry", "_width", L"Width", POSITIVE, ellipse ? 2 * num(o, "rx") : w,
                               .2,          2000000};
            f[n++] = (Setting){L"Geometry", "_height", L"Height", POSITIVE, ellipse ? 2 * num(o, "ry") : h,
                               .2,          2000000};
            f[n++] = (Setting){L"Geometry", "_angle", L"Angle (degrees)", DEGREES,
                               ellipse ? -num(o, "rot") : heading};
            if (ellipse)
                f[n++] = (Setting){L"Geometry", "oval", L"Straight sides and round ends", CHECK_BOX};
        }
    } else if (arc && count0 == 3) {
        V c;
        double sweep;
        if (arc_geometry(a, b, xy(at(pts, 2)), &c, &sweep)) {
            plan_length(radius, dist(c, a), plan());
            snprintf(angle, sizeof angle, "%.2f degrees", fabs(sweep) * 180 / PI);
            f[n++] = (Setting){L"Geometry", "_radius", L"Radius", READ_FIELD, 0, 0, 0, radius};
            f[n++] = (Setting){L"Geometry", "_sweep", L"Sweep", READ_FIELD, 0, 0, 0, angle};
        }
    }
    if (poly) {
        snprintf(vertices, sizeof vertices, "%d", count0);
        f[n++] = (Setting){L"Geometry", "_count", L"Vertices", READ_FIELD, 0, 0, 0, vertices};
        if (count0 >= 3)
            f[n++] = (Setting){L"Geometry", "closed", L"Closed shape", CHECK_BOX};
    }
    if (!line && len > .05) {
        plan_length(size, len, plan());
        f[n++] =
            (Setting){L"Geometry",
                      "_len",
                      circle ? L"Circumference" : arc ? L"Arc length" : area > 0 ? L"Perimeter" : L"Length",
                      READ_FIELD,
                      0,
                      0,
                      0,
                      size};
    }
    if (area > 0) {
        snprintf(surface, sizeof surface, "%.3f sq ft (%.3f sq m)", area / 144, area * .0254 * .0254);
        f[n++] = (Setting){L"Geometry", "_area", L"Area", READ_FIELD, 0, 0, 0, surface};
    }
    f[n++] =
        (Setting){L"Line and fill", "color", L"Line color", HEX_COLOR, 0, 0, 0, guide ? "#6f8fb3" : "#2b2a26"};
    f[n++] = (Setting){L"Line and fill", "weight", L"Line weight", REAL_VALUE, guide ? .75 : 1, .25, 24};
    f[n++] = (Setting){L"Line and fill", "dash", L"Line style", CHOICE, guide ? 1 : 0, 0, 0, stroke_styles};
    if (circle || ellipse || poly)
        f[n++] = (Setting){L"Line and fill", "fill", L"Fill color (blank for none)", HEX_COLOR};
    if (!circle && !ellipse && !is(o, "kind", "point")) {
        f[n++] = (Setting){L"Line and fill", "arrowStart", L"Start arrowhead", CHOICE, 0, 0, 0, arrow_styles};
        f[n++] = (Setting){L"Line and fill", "arrowEnd", L"End arrowhead", CHOICE, 0, 0, 0, arrow_styles};
    }
    f[n++] = (Setting){L"Line and fill", "label", L"Label", LABEL};
    if (!visiting_specs())
        f[n++] = (Setting){L"Line and fill", "_displayLayer", L"Layer", CHOICE, 0, 0, 0, current, layers};
    Inspector ui = {L"CAD Specification", draft, f, n};
    if (inspect_settings(&ui)) {
        Json *first = get(draft, "first"), *last = get(draft, "last");
        V q = v(number(first, "x", center.x), number(first, "y", center.y));
        if (line) {
            if (get(draft, "_angle") || get(draft, "_length"))
                b = cad_round(
                    add(q, rotate(v(number(draft, "_length", len), 0), -number(draft, "_angle", heading))));
            setxy(at(pts, 0), q);
            setxy(at(pts, 1), v(number(last, "x", b.x), number(last, "y", b.y)));
            if (flag(draft, "construction") != guide && !get(draft, "_displayLayer"))
                setstr(draft, "layer", flag(draft, "construction") ? "cad-construction" : "cad");
        } else if (box && (first || get(draft, "_angle") || get(draft, "_width") || get(draft, "_height"))) {
            V x = rotate(v(number(draft, "_width", w) * .5, 0), -number(draft, "_angle", heading));
            V y = mul(perp(unit(x)), (cross(ab, ad) < 0 ? -.5 : .5) * number(draft, "_height", h));
            for (int i = 0; i < 4; i++)
                setxy(at(pts, i),
                      cad_round(add(add(q, mul(x, i == 1 || i == 2 ? 1 : -1)), mul(y, i > 1 ? 1 : -1))));
        } else if (count0 == 1) {
            setxy(at(pts, 0), q);
            if (circle && get(draft, "_diameter"))
                setnum(draft, "r", num(draft, "_diameter") * .5);
            if (ellipse) {
                if (get(draft, "_width"))
                    setnum(draft, "rx", num(draft, "_width") * .5);
                if (get(draft, "_height"))
                    setnum(draft, "ry", num(draft, "_height") * .5);
                if (get(draft, "_angle"))
                    setnum(draft, "rot", -num(draft, "_angle"));
            }
        }
        if (line && cad_length(draft) < .06) {
            notice(L"The CAD line must have a measurable length.");
        } else {
            if (get(draft, "_displayLayer")) {
                clear_layer(plan(), o);
                setstr(draft, "layer", text(draft, "_displayLayer"));
            }
            const char *keys[] = {"first",  "last",    "_length",   "_angle",
                                  "_width", "_height", "_diameter", "_displayLayer"};
            for (int i = 0; i < COUNT(keys); i++)
                unset(draft, keys[i]);
            merge_fields(o, draft);
            if (poly && !flag(o, "closed")) {
                unset(o, "rect");
                unset(o, "box");
                unset(o, "fill");
            }
            if (!*text(o, "fill"))
                unset(o, "fill");
            if (!flag(o, "construction"))
                unset(o, "infinite");
            if (is(o, "dash", "solid") && !flag(o, "construction"))
                unset(o, "dash");
            if (is(o, "arrowStart", "none"))
                unset(o, "arrowStart");
            if (is(o, "arrowEnd", "none"))
                unset(o, "arrowEnd");
            changed(true);
        }
    }
    drop(layers);
    drop(draft);
}
bool cad_specification(Json *o) {
    if (import_specification(o) || cad_block_spec(o))
        return true;
    if (!o || !SAME(entity_group(plan(), o), "cadShapes"))
        return false;
    cad_dialog(o);
    return true;
}
static bool chain_tool(int cmd) {
    return cmd == LINE_TOOL || cmd == CAD_ARROW || cmd == CAD_GUIDE;
}
static bool base_shape(int cmd) {
    return chain_tool(cmd) || cmd == CIRCLE_TOOL || cmd == RECT_TOOL || cmd == ARC_TOOL || cmd == CAD_BOX ||
           cmd == CAD_OVAL || cmd == CAD_ELLIPSE || cmd == CAD_CIRCLE_RAD;
}
const wchar_t *cad_hint(void) {
    int cmd = app.variant;
    if (cmd == ARC_TOOL) {
        int mode = cad_arc_mode(), n = count(app.arc_track);
        if (mode == CAD_ARC_FREE)
            return n == 2 && get(app.tool_options, "clicks")
                       ? L"Click a point on the arc"
                       : L"Drag a curved path or click start, end, then a point on the arc";
        if (mode == CAD_ARC_CENTER || mode == CAD_ARC_ABOUT)
            return n >= 2 ? L"Sweep the arc and click its end"
                   : n    ? (mode == CAD_ARC_ABOUT
                                 ? L"Drag from the start to the end of the arc or click the start"
                                 : L"Click the start of the arc")
                          : L"Click the center of the arc";
        return n >= 2 ? (mode == CAD_ARC_TANGENT ? L"Click the end of the tangent arc"
                                                 : L"Click a point on the arc")
               : n    ? (mode == CAD_ARC_TANGENT ? L"Click in the starting tangent direction"
                                                 : L"Click the end of the arc")
                      : L"Click the start of the arc";
    }
    if (cmd == CAD_POINT)
        return L"Click to place temporary snap points";
    if (cmd == CAD_CIRCLE_RAD)
        return app.arc_track ? L"Click on the circle or enter a radius and press Enter"
                             : L"Click the center or drag out the radius";
    if (cmd == CIRCLE_TOOL)
        return app.arc_track ? L"Click the other end of the diameter" : L"Click or drag across the diameter";
    if (cmd == CAD_BOX || cmd == CAD_ELLIPSE || cmd == CAD_OVAL)
        return app.arc_track ? L"Click the opposite corner or press Esc to cancel"
                             : L"Click or drag from corner to corner";
    if (cmd == RECT_TOOL)
        return L"Click for a 24-inch square or drag from corner to corner";
    if ((cmd == CAD_SPLINE || cmd == CAD_POLY) && app.sketch)
        return L"Click the next point or enter a length. Click the first point to close, Enter to finish";
    if (cmd == CAD_INSERT_BLOCK)
        return L"Click the insertion point for the selected CAD block";
    if (cmd == CAD_BREAK)
        return L"Click where the selected shape should break";
    if (cmd == CAD_TRIM || cmd == CAD_EXTEND)
        return count(get(app.tool_options, "boundaries"))
                   ? L"Click each part to trim or extend, then press Esc to finish"
                   : L"Click the cutting boundary";
    if (cmd == CAD_JOIN || cmd == CAD_FILLET || cmd == CAD_CHAMFER)
        return get(app.tool_options, "first") ? L"Click the second line on the side to keep"
                                              : L"Click the first line on the side to keep";
    if (cmd == CAD_STRETCH)
        return get(app.tool_options, "a")
                   ? L"Drag inside the box to stretch, outside for a new box, or press Esc to clear it"
                   : L"Drag a box around the points to stretch";
    if (chain_tool(cmd))
        return L"Drag or click successive endpoints. Type a length and press Enter. Esc finishes";
    return NULL;
}
static void arc_reset(void) {
    drop(app.arc_track);
    app.arc_track = NULL;
    unset(app.tool_options, "clicks");
    unset(app.tool_options, "sweep");
    unset(app.tool_options, "previous");
}
static void arc_mark(V q) {
    if (!app.arc_track)
        app.arc_track = node(ARRAY);
    push(app.arc_track, point(q));
    if (count(app.arc_track) == 2) {
        V d = sub(q, xy(at(app.arc_track, 0)));
        setnum(app.tool_options, "previous", atan2(d.y, d.x));
        setnum(app.tool_options, "sweep", 0);
    }
    redraw();
}
void cad_motion(V q) {
    if (app.tool != ARC_TOOL || app.variant != ARC_TOOL)
        return;
    int mode = cad_arc_mode();
    Json *track = app.arc_track;
    if (mode == CAD_ARC_FREE && (app.drag == 1 || app.drag == DRAG_CAD) && !get(app.tool_options, "clicks")) {
        if (!track)
            arc_mark(app.start);
        int n = count(app.arc_track);
        if (n < 1024 && dist(q, xy(at(app.arc_track, n - 1))) * tool_zoom() > 2)
            arc_mark(q);
    } else if ((mode == CAD_ARC_CENTER || mode == CAD_ARC_ABOUT) && count(track) == 2) {
        V d = sub(q, xy(at(track, 0)));
        if (length(d) > .01) {
            double ang = atan2(d.y, d.x), last = num(app.tool_options, "previous");
            setnum(app.tool_options, "previous", ang);
            double turn = remainder(ang - last, 2 * PI);
            setnum(app.tool_options, "sweep",
                   num(app.tool_options, "sweep") + (turn <= -PI ? turn + 2 * PI : turn));
        }
    }
}
Json *cad_preview(V q) {
    Json *a = app.arc_track;
    if (!count(a))
        return NULL;
    V start = xy(at(a, 0));
    if (chain_tool(app.variant) || count(a) == 1) {
        Json *pts = node(ARRAY);
        push(pts, point(start));
        push(pts, point(q));
        return pts;
    }
    int mode = cad_arc_mode();
    if (mode == CAD_ARC_FREE && !get(app.tool_options, "clicks")) {
        V normal = perp(unit(sub(q, start))), mid = v(0, 0);
        double max0 = 0;
        EACH (a, i) {
            V p = xy(at(a, i));
            double d = fabs(dot(normal, sub(p, start)));
            if (d > max0) {
                max0 = d;
                mid = p;
            }
        }
        return dist(start, q) >= .5 && max0 >= fmax(.5, .02 * dist(start, q))
                   ? cad_arc_points(mode, start, q, mid, 0)
                   : NULL;
    }
    double sweep = num(app.tool_options, "sweep");
    if ((mode == CAD_ARC_CENTER || mode == CAD_ARC_ABOUT) && fabs(sweep) < .01)
        return NULL;
    return cad_arc_points(mode, start, xy(at(a, 1)), q, sweep);
}
static bool cad_poly(void) {
    return app.variant == CAD_POLY || app.variant == CAD_SPLINE;
}
bool cad_drawing(void) {
    return app.view == PLAN_VIEW && !app.edit_mode &&
           (cad_poly() || base_shape(app.variant) || app.variant == CAD_STRETCH);
}
static Json *drawing_points(void) {
    return cad_poly() ? app.sketch : app.arc_track;
}
bool cad_length_entry(void) {
    return cad_drawing() && count(drawing_points()) > 0 &&
           (cad_poly() || chain_tool(app.variant) || app.variant == CAD_CIRCLE_RAD);
}
void cad_hover(V q, WPARAM keys) {
    Json *track = drawing_points();
    int n = count(track);
    if (n)
        app.start = xy(at(track, n - 1));
    bool ctrl = (keys & MK_CONTROL) || keydown(VK_CONTROL), shift = (keys & MK_SHIFT) || keydown(VK_SHIFT);
    if (app.variant == CAD_STRETCH) {
        bool moving = app.drag == DRAG_CAD && get(app.tool_options, "a");
        app.end = snap_position(q, moving, ctrl, keydown('S'), shift);
        return;
    }
    bool angle = n > 0;
    if (app.variant == ARC_TOOL) {
        int mode = cad_arc_mode();
        angle = n == 1 && !(mode == CAD_ARC_FREE && !get(app.tool_options, "clicks"));
        cad_motion(q);
    }
    app.end = snap_position(q, angle, ctrl, keydown('S'), shift);
    if (cad_poly() && n >= 3 && !ctrl && dist(q, xy(at(track, 0))) * tool_zoom() <= 8) {
        app.end = app.snapped = xy(at(track, 0));
        app.snap_kind = SNAP_END;
        app.snap_active = option(app.prefs, "showSnap", true);
    }
}
bool cad_finish(void) {
    if (app.variant == CAD_STRETCH && (get(app.tool_options, "a") || app.drag == DRAG_CAD)) {
        cancel_drag();
        status();
        return true;
    }
    if (!cad_drawing() || !count(drawing_points()))
        return false;
    if (cad_poly() && count(app.sketch) >= 2)
        sketch_key(VK_RETURN);
    else
        cancel_drag();
    app.typed[0] = 0;
    app.snap_active = false;
    status();
    redraw();
    return true;
}
static void cad_vertex(V q) {
    int cmd = app.variant;
    Json *track = drawing_points();
    int n = count(track);
    app.typed[0] = 0;
    if (cad_poly()) {
        if (n >= 3 && dist(xy(at(track, 0)), q) < .5) {
            Json *draft = chain_shape(track, true);
            drop(app.sketch);
            app.sketch = NULL;
            if (add_draft(draft))
                changed(true);
            return;
        }
        if (!n || dist(xy(at(track, n - 1)), q) > .05)
            sketch_point(q);
    } else if (!n)
        arc_mark(q);
    else if (chain_tool(cmd)) {
        if (cad_line(xy(at(track, 0)), q, cmd)) {
            setxy(at(track, 0), q);
            changed(true);
        }
    } else {
        V first = xy(at(track, 0));
        arc_reset();
        if (cad_box(cmd, first, q))
            changed(true);
    }
    track = drawing_points();
    if (count(track))
        app.start = app.end = xy(at(track, count(track) - 1));
}
static void arc_end(Json *pts) {
    arc_reset();
    if (count(pts) == 3) {
        cad_create(plan(), level_id(), "arc", pts, false);
        changed(true);
    }
    drop(pts);
}
static bool arc_press(V q) {
    int n = count(app.arc_track), mode = cad_arc_mode();
    if (!n) {
        arc_mark(q);
        app.start = app.end = q;
        return true;
    }
    if (n == 1) {
        if (dist(xy(at(app.arc_track, 0)), q) < .25)
            return false;
        arc_mark(q);
        return mode == CAD_ARC_ABOUT;
    }
    arc_end(cad_preview(q));
    return false;
}
static void arc_release(V q, WPARAM keys, bool moved) {
    int mode = cad_arc_mode();
    if (!moved) {
        if (mode == CAD_ARC_FREE) {
            while (count(app.arc_track) > 1)
                remove_at(app.arc_track, count(app.arc_track) - 1);
            setbool(app.tool_options, "clicks", true);
        }
        return;
    }
    cad_hover(q, keys);
    if (mode == CAD_ARC_FREE || (mode == CAD_ARC_ABOUT && count(app.arc_track) == 2))
        arc_end(cad_preview(app.end));
    else if (count(app.arc_track) == 1 && dist(app.start, app.end) >= .25)
        arc_mark(app.end);
}

void cad_press(V q, WPARAM keys) {
    cad_hover(q, keys);
    bool capture;
    if (app.variant == CAD_STRETCH) {
        cad_stretch_start(q);
        app.start = app.end;
        capture = true;
    } else if (app.variant == ARC_TOOL)
        capture = arc_press(app.end);
    else {
        cad_vertex(app.end);
        capture = count(drawing_points()) > 0;
    }
    if (capture) {
        app.drag = DRAG_CAD;
        if (app.canvas)
            SetCapture(app.canvas);
    }
    status();
    redraw();
}
void cad_release(V q, WPARAM keys, bool moved) {
    if (app.variant == CAD_STRETCH) {
        bool moving = get(app.tool_options, "a") != NULL;
        app.end = snap_position(q, moving, (keys & MK_CONTROL) || keydown(VK_CONTROL), keydown('S'),
                                (keys & MK_SHIFT) || keydown(VK_SHIFT));
        cad_stretch_release(app.start, app.end);
        status();
        redraw();
        return;
    }
    if (!count(drawing_points()))
        return;
    if (app.variant == ARC_TOOL)
        arc_release(q, keys, moved);
    else if (moved) {
        cad_hover(q, keys);
        if (dist(app.start, app.end) > .05) {
            cad_vertex(app.end);
            if (chain_tool(app.variant))
                arc_reset();
        }
    } else if (app.variant == RECT_TOOL)
        cad_vertex(add(app.start, v(24, 24)));
    status();
    redraw();
}
Json *cad_draft(void) {
    Json *track = drawing_points();
    if (!cad_drawing() || !count(track))
        return NULL;
    if (app.variant == ARC_TOOL) {
        Json *pts = cad_preview(app.end);
        if (count(pts) != 3) {
            drop(pts);
            return NULL;
        }
        Json *o = node(OBJECT);
        setstr(o, "kind", "arc");
        put(o, "pts", pts);
        use_defaults(plan(), o);
        return o;
    }
    V a = xy(at(track, count(track) - 1)), b = app.end;
    if (cad_poly()) {
        Json *pts = copy(track);
        if (dist(a, b) > .05)
            push(pts, point(b));
        Json *o = chain_shape(pts, false);
        drop(pts);
        return o;
    }
    return chain_tool(app.variant) ? line_shape(a, b, app.variant) : box_shape(app.variant, a, b);
}

bool cad_key(int key) {
    if (cad_length_entry() && *app.typed) {
        if (key == VK_BACK || key == VK_DELETE) {
            app.typed[strlen(app.typed) - 1] = 0;
            status();
            return true;
        }
        if (key == VK_RETURN) {
            double len;
            bool valid = read_field_number(app.typed, DISTANCE, units(plan()), &len) && len > 0;
            app.typed[0] = 0;
            if (valid) {
                if (app.drag == DRAG_CAD) {
                    app.drag = 0;
                    if (GetCapture() == app.canvas)
                        ReleaseCapture();
                }
                V dir = dist(app.start, app.end) > .001 ? unit(sub(app.end, app.start)) : v(1, 0);
                cad_vertex(add(app.start, mul(dir, len)));
            }
            status();
            redraw();
            return true;
        }
    }
    if (app.variant == ARC_TOOL && (key == VK_ESCAPE || key == VK_BACK) && count(app.arc_track) == 2 &&
        (cad_arc_mode() != CAD_ARC_FREE || get(app.tool_options, "clicks"))) {
        remove_at(app.arc_track, 1);
        app.start = xy(at(app.arc_track, 0));
        app.drag = 0;
        if (GetCapture() == app.canvas)
            ReleaseCapture();
        redraw();
        status();
        return true;
    }
    if (cad_drawing() && (key == VK_RETURN || key == VK_ESCAPE) && cad_finish())
        return true;
    if ((key != VK_ESCAPE && key != VK_BACK && key != VK_RETURN) || !app.arc_track)
        return false;
    if (key == VK_BACK && count(app.arc_track) > 1)
        remove_at(app.arc_track, count(app.arc_track) - 1);
    else {
        arc_reset();
        unset(app.tool_options, "clicks");
        cancel_drag();
    }
    redraw();
    return true;
}
bool cad_click(V p) {
    int cmd = app.variant;
    if (cmd == CAD_POINT) {
        cad_add_point(snap_position(p, false, keydown(VK_CONTROL), keydown('S'), keydown(VK_SHIFT)));
        return true;
    }
    if (cmd == ARC_TOOL) {
        cad_hover(p, 0);
        (void)arc_press(app.end);
        if (cad_arc_mode() == CAD_ARC_FREE && count(app.arc_track))
            setbool(app.tool_options, "clicks", true);
        return true;
    }
    if (chain_tool(cmd) && count(app.arc_track)) {
        V a = xy(at(app.arc_track, 0));
        app.start = a;
        V q = snap_position(p, true, keydown(VK_CONTROL), keydown('S'), keydown(VK_SHIFT));
        if (cad_line(a, q, cmd)) {
            setxy(at(app.arc_track, 0), q);
            changed(true);
        }
        return true;
    }
    if (cad_block_click(p) || cad_edit_click(p))
        return true;
    return false;
}
bool cad_draw(V a, V b) {
    int cmd = app.variant ? app.variant : app.tool;
    if (cmd == CAD_STRETCH) {
        cad_stretch_release(a, b);
        redraw();
        return true;
    }
    if (!base_shape(cmd))
        return false;
    if (cmd == ARC_TOOL) {
        Json *pts = cad_preview(b);
        if (pts && count(pts) == 3)
            arc_end(pts);
        else {
            drop(pts);
            arc_reset();
            if (!app.tool_options)
                app.tool_options = node(OBJECT);
            setbool(app.tool_options, "clicks", true);
            arc_mark(a);
            if (dist(a, b) > .5)
                arc_mark(b);
        }
    } else if (chain_tool(cmd)) {
        if (dist(a, b) < .06)
            arc_mark(a);
        else if (cad_line(a, b, cmd))
            changed(true);
    } else if (cad_box(cmd, a, b))
        changed(true);
    return true;
}
bool cad_command(int cmd) {
    if (cmd == CAD_CLEAR_POINTS) {
        drop(app.cad_points);
        app.cad_points = NULL;
        update_ui();
        redraw();
    } else if (cmd == CAD_INPUT_LINE || cmd == CAD_INPUT_POINT || cmd == CAD_INPUT_ARC)
        typed_cad(cmd);
    else if (cmd >= CAD_ARC_FREE && cmd <= CAD_ARC_ABOUT) {
        setstr(app.prefs, "arcCreationMode", arc_mode[cmd - CAD_ARC_FREE]);
        preferences_save();
        start_variant(ARC_TOOL, ARC_TOOL, node(OBJECT));
    } else if (cmd == CAD_DEFAULTS)
        plan_defaults(L"CAD");
    else if (cmd == CAD_POLY || cmd == CAD_SPLINE)
        start_sketch(LINE_TOOL, cmd, false, finish_poly, NULL);
    else if (base_shape(cmd) || cmd == CAD_POINT) {
        int base = chain_tool(cmd) || cmd == CAD_POINT                              ? LINE_TOOL
                   : cmd == CAD_BOX                                                 ? RECT_TOOL
                   : cmd == CAD_CIRCLE_RAD || cmd == CAD_OVAL || cmd == CAD_ELLIPSE ? CIRCLE_TOOL
                                                                                    : cmd;
        start_variant(base, cmd, node(OBJECT));
    } else if (!cad_block_command(cmd) && !cad_edit_command(cmd))
        return false;
    return true;
}
