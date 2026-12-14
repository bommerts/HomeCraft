#include "desktop.h"

typedef struct {
    V joint, p, a, b, na, nb;
    Json *w1, *w2;
    bool outside, exterior;
} Corner;
typedef struct {
    Corner *a;
    int n, cap;
} Corners;
static bool eligible(Json *w) {
    return w && (!*text(w, "kind") || is(w, "kind", "wall") || is(w, "kind", "foundation"));
}
static bool intersect(V a, V u, V b, V v0, V *point0) {
    double c = cross(u, v0);
    if (fabs(c) < .00001)
        return false;
    *point0 = add(a, mul(u, cross(sub(b, a), v0) / c));
    return true;
}
/* Each directed wall stretch starts a turn. Its next counterclockwise
   neighbour gives one distinct corner, including joints within a whole wall. */
static Corners corners_in_range(const Faces *f, const V *nearby, double radius) {
    Corners list = {0};
    for (int i = 0; i < f->edges; i++) {
        Stretch e = f->edge[i];
        if (!eligible(e.wall) || dist(e.a, e.b) < .01)
            continue;
        for (int end = 0; end < 2; end++) {
            V p = end ? e.b : e.a;
            if (nearby && dist(*nearby, p) > radius)
                continue;
            V u = unit(sub(end ? e.a : e.b, p)), v0 = {0};
            Json *w = NULL;
            double angle = 2 * PI;
            for (int j = 0; j < f->edges; j++) {
                if (j == i)
                    continue;
                Stretch t = f->edge[j];
                V d;
                if (dist(t.a, p) < .05)
                    d = unit(sub(t.b, p));
                else if (dist(t.b, p) < .05)
                    d = unit(sub(t.a, p));
                else
                    continue;
                if (!eligible(t.wall))
                    continue;
                double a = atan2(cross(u, d), dot(u, d));
                if (a <= .0000001)
                    a += 2 * PI;
                if (a < angle) {
                    angle = a;
                    v0 = d;
                    w = t.wall;
                }
            }
            if (!w || w == e.wall || angle < PI / 18 || fabs(PI - angle) < PI / 18)
                continue;
            V n1 = perp(u), n2 = mul(perp(v0), -1), pos;
            double t1 = num(e.wall, "thickness"), t2 = num(w, "thickness");
            if (!intersect(add(p, mul(n1, t1 * .5)), u, add(p, mul(n2, t2 * .5)), v0, &pos) ||
                dist(pos, p) > 4 * fmax(t1, t2) + 1)
                continue;
            bool exterior = room_at(f, add(pos, mul(unit(add(n1, n2)), 2))) < 0;
            if (list.n == list.cap) {
                list.cap = list.cap ? list.cap * 2 : 16;
                list.a = resize(list.a, (size_t)list.cap * sizeof(Corner));
            }
            list.a[list.n++] = (Corner){p, pos, u, v0, n1, n2, e.wall, w, angle > PI, exterior};
        }
    }
    return list;
}
static Corners corners(const Faces *f, const V *joint) {
    return corners_in_range(f, joint, 1);
}
static double click_range(void) {
    return fmax(18, 24 / fmax(.000001, tool_zoom()));
}
static Corners corner_candidates(const Faces *faces, V pos) {
    // A miter can extend up to four wall thicknesses past its joint.
    double width = 0;
    for (int i = 0; i < faces->edges; i++)
        width = fmax(width, num(faces->edge[i].wall, "thickness"));
    return corners_in_range(faces, &pos, click_range() + 4 * width + 1);
}
static const char *side(Json *w, V normal) {
    return dot(perp(vec(w)), normal) >= 0 ? "left" : "right";
}
static bool is_end(Json *w, V q) {
    return fmin(dist(q, pt(w, "a")), dist(q, pt(w, "b"))) <= 1;
}
static void attach(Json *o, Corner c) {
    bool first = is_end(c.w1, c.joint) || !is_end(c.w2, c.joint);
    Json *w = first ? c.w1 : c.w2;
    setpt(o, "at", v(round(c.p.x * 1000) * .001, round(c.p.y * 1000) * .001));
    setbool(o, "exterior", c.exterior);
    setstr(o, "wallId", id(w));
    setstr(o, "end", dist(c.joint, pt(w, "a")) <= dist(c.joint, pt(w, "b")) ? "a" : "b");
    setstr(o, "side", side(w, first ? c.na : c.nb));
}
static Corner *nearest(Corners list, V p, double tolerance) {
    Corner *best = NULL;
    for (int j = 0; j < list.n; j++) {
        double d = dist(list.a[j].p, p);
        if (d > tolerance)
            continue;
        best = list.a + j;
        tolerance = d;
    }
    return best;
}
static Corner *resolve(Json *p, Json *o, Corners list) {
    Json *w = host(p, o);
    if (w && is(w, "levelId", text(o, "levelId")) && get(o, "end") && get(o, "side")) {
        V joint = pt(w, text(o, "end"));
        for (int i = 0; i < list.n; i++) {
            Corner *c = list.a + i;
            if (dist(c->joint, joint) > 1)
                continue;
            if ((w == c->w1 && is(o, "side", side(w, c->na))) || (w == c->w2 && is(o, "side", side(w, c->nb))))
                return c;
        }
    }
    return nearest(list, pt(o, "at"), w ? 6 : 24);
}
static Json *defaults(Json *p, bool quoin) {
    return get(settings(p), quoin ? "quoins" : "cornerBoards");
}
static double measure(Json *p, Json *o, const char *key, double fallback) {
    return number(o, key, number(defaults(p, is(o, "kind", "quoin")), key, fallback));
}
static bool section_points(Corner c, double a, double b, double t, V q[6]) {
    if (a <= 0 || b <= 0 || t <= 0)
        return false;
    V miter;
    if (!intersect(add(c.p, mul(c.na, t)), c.a, add(c.p, mul(c.nb, t)), c.b, &miter) ||
        dist(c.p, miter) > t * 20)
        return false;
    q[0] = add(c.p, mul(c.a, a));
    q[1] = c.p;
    q[2] = add(c.p, mul(c.b, b));
    q[3] = add(q[2], mul(c.nb, t));
    q[4] = miter;
    q[5] = add(q[0], mul(c.na, t));
    return true;
}
static void extents(Json *p, Json *level, Json *o, Corner c, double *lo, double *hi) {
    double a = wall_top(c.w1, dist(pt(c.w1, "a"), c.joint)), b = wall_top(c.w2, dist(pt(c.w2, "a"), c.joint));
    bool platform = c.exterior && at(get(p, "levels"), 0) != level;
    *lo = number(o, "bottom", platform ? -num(level, "floorThickness") : 0);
    *hi = number(o, "top", fmin(a, b));
}
static void remove_trim(Json *p, Json *o) {
    if (p == plan() && selected(o))
        toggle_selection(o);
    erase(p, o);
}
void normalize_trim(Json *p, bool migration) {
    Json *trim = get(p, "cornerTrims"), *levels = get(p, "levels");
    if (migration && get(app.lib.data, "trim"))
        migrate_molding_lists(p);
    if (!count(trim))
        return;
    for (int j = count(trim) - 1; j >= 0; j--) {
        Json *o = at(trim, j);
        if (!o || !*id(o) || !get(o, "at") || !find_id(levels, text(o, "levelId"))) {
            if (*id(o))
                remove_trim(p, o);
            else
                remove_at(trim, j);
        }
    }
    EACH (levels, i) {
        Json *l = at(levels, i);
        Faces f = {0};
        Corners list = {0};
        bool ready = false;
        for (int j = count(trim) - 1; j >= 0; j--) {
            Json *o = at(trim, j);
            if (!is(o, "levelId", id(l)))
                continue;
            if (!ready) {
                f = detect(p, id(l));
                list = corners(&f, NULL);
                ready = true;
            }
            if (f.limited)
                break;
            Corner *c = resolve(p, o, list);
            if (c) {
                if (!is(o, "kind", "quoin"))
                    setstr(o, "kind", "board");
                attach(o, *c);
            } else if (!migration)
                remove_trim(p, o);
        }
        free(list.a);
        free_faces(&f);
    }
}
int place_corner_trims(Json *p, Json *level, const Faces *faces, bool quoin, V *pos, Json **last) {
    if (last)
        *last = NULL;
    Corners list = pos ? corner_candidates(faces, *pos) : corners(faces, NULL);
    int n = 0;
    bool include_inner = flag(defaults(p, quoin), "insideCorners");
    const char *kind = quoin ? "quoin" : "board";
    Corner *target = pos ? nearest(list, *pos, click_range()) : NULL;
    for (int i = 0; i < list.n; i++) {
        Corner *c = list.a + i;
        if (pos ? target != c : (!c->exterior || (!c->outside && !include_inner)))
            continue;
        Json *trim = get(p, "cornerTrims"), *found = NULL;
        EACH (trim, j) {
            Json *o = at(trim, j);
            if (is(o, "levelId", id(level)) && is(o, "kind", kind) && dist(pt(o, "at"), c->p) < 1) {
                found = o;
                break;
            }
        }
        if (!found) {
            found = create(p, "cornerTrims", id(level));
            setstr(found, "kind", kind);
            attach(found, *c);
            n++;
        }
        if (last)
            *last = found;
    }
    free(list.a);
    return n;
}
bool corner_preview(V pos, V q[6]) {
    if (!corner_tool() || layer_locked("corner-trim"))
        return false;
    Corners list = corner_candidates(&app.faces, pos);
    Corner *c = nearest(list, pos, click_range());
    bool quoin = app.variant == TRIM_QUOIN;
    Json *def = defaults(plan(), quoin);
    double width = number(def, "width", quoin ? 12 : 3.5);
    bool ok = c && section_points(*c, width, width, number(def, "thickness", quoin ? 1 : .75), q);
    free(list.a);
    return ok;
}
bool corner_outline(Json *p, Json *o, const Faces *f, V q[6]) {
    Json *w = host(p, o);
    V joint = pt(w, text(o, "end"));
    Corners list = corners(f, w ? &joint : NULL);
    Corner *c = resolve(p, o, list);
    double width = measure(p, o, "width", is(o, "kind", "quoin") ? 12 : 3.5);
    bool ok =
        c && section_points(*c, width, width, measure(p, o, "thickness", is(o, "kind", "quoin") ? 1 : .75), q);
    free(list.a);
    return ok;
}
static void board_model(Scene *s, Corner c, double a, double b, double t, double lo, double hi, uint32_t rgb) {
    V q[6];
    if (!section_points(c, a, b, t, q))
        return;
    Json *pts = node(ARRAY);
    for (int k = 0; k < 6; k++)
        push(pts, point(q[k]));
    solid_loop(s, pts, lo, hi, rgb, NULL);
    drop(pts);
}
void corner_costs(Json *p, Json *level, const Faces *f, Json *rows, Json *scope) {
    Json *trim = get(p, "cornerTrims");
    if (!count(trim))
        return;
    Corners list = corners(f, NULL);
    double board = 0, blocks = 0;
    EACH (trim, i) {
        Json *o = at(trim, i);
        if (!is(o, "levelId", id(level)) || (scope && !find_id(get(scope, "refs"), id(o))))
            continue;
        Corner *c = resolve(p, o, list);
        if (!c)
            continue;
        double lo, hi;
        extents(p, level, o, *c, &lo, &hi);
        if (hi - lo <= .25)
            continue;
        if (is(o, "kind", "quoin")) {
            double h = measure(p, o, "blockHeight", 8), gap = fmax(0, measure(p, o, "gap", 1));
            if (h > .01)
                blocks += clamp(floor((hi - lo + gap + .000001) / (h + gap)), 0, 500);
        } else
            board += (hi - lo) / 6;
    }
    free(list.a);
    Json *r = quantity(rows, "Exterior Trim", "trim-corner-board", "Corner boards", "lf", board * 1.1);
    if (r)
        setnum(r, "unitCost", 2.4);
    r = quantity(rows, "Exterior Trim", "trim-quoin", "Quoin blocks", "ea", blocks);
    if (r)
        setnum(r, "unitCost", 18);
}
void corner_model(Scene *s) {
    Json *p = s->plan, *l = s->level, *trim = get(p, "cornerTrims");
    if (!count(trim))
        return;
    Corners list = corners(s->faces, NULL);
    EACH (trim, i) {
        Json *o = at(trim, i);
        if (!is(o, "levelId", id(l)) || !object_visible(p, o, "corner-trim", true))
            continue;
        Corner *c = resolve(p, o, list);
        if (!c)
            continue;
        double lo, hi, z = num(l, "elevation");
        extents(p, l, o, *c, &lo, &hi);
        if (hi - lo <= .25)
            continue;
        bool quoin = is(o, "kind", "quoin");
        double width = measure(p, o, "width", quoin ? 12 : 3.5),
               t = measure(p, o, "thickness", quoin ? 1 : .75);
        const char *mat = text(o, "material");
        if (!*mat)
            mat = quoin ? surface_default(s->lib, p, c->w1, side(c->w1, c->na)) : "trim-white";
        uint32_t rgb = surface_finish(s, o, "trim", mat, quoin ? 0xb6aa99 : 0xf9f6ef);
        if (!quoin)
            board_model(s, *c, width, width, t, z + lo, z + hi, rgb);
        else {
            Json *d = defaults(p, true);
            double h = measure(p, o, "blockHeight", 8), gap = fmax(0, measure(p, o, "gap", 1));
            const char *style = text(o, "style");
            if (!*style)
                style = text(d, "style");
            if (!*style)
                style = "staggered";
            if (h <= .01)
                continue;
            for (int j = 0; j < 500; j++) {
                double y = lo + j * (h + gap);
                if (y + h > hi + .000001)
                    break;
                bool odd = ((j & 1) != 0) != option(o, "swap", flag(d, "swap"));
                double a = width, b = width;
                if (SAME(style, "staggered")) {
                    if (odd)
                        a *= .5;
                    else
                        b *= .5;
                } else if (SAME(style, "mirrored") && odd)
                    a = b = width * .5;
                board_model(s, *c, a, b, t, z + y, z + y + h, rgb);
            }
        }
    }
    free(list.a);
}
bool corner_specification(Json *o) {
    if (!o || !SAME(entity_group(plan(), o), "cornerTrims"))
        return false;
    bool quoin = is(o, "kind", "quoin");
    Json *p = plan(), *l = floor_data(), *materials = finish_choices(NULL, NULL), *draft = copy(o);
    Json *def = copy(get(get(app.lib.data, "trim"), quoin ? "quoin" : "board"));
    merge_fields(def, defaults(p, quoin));
    Corners list = corners(&app.faces, NULL);
    Corner *c = resolve(p, o, list);
    double lo = 0, hi = num(l, "height");
    if (c)
        extents(p, l, o, *c, &lo, &hi);
    free(list.a);
    setbool(draft, "autoTop", !get(o, "top"));
    setbool(draft, "autoBottom", !get(o, "bottom"));
    const Setting f[] = {{L"Size and position", "width", L"Width", POSITIVE, quoin ? 12 : 3.5, .5, 96},
                         {L"Size and position", "thickness", L"Thickness", POSITIVE, quoin ? 1 : .75, .01, 24},
                         {L"Size and position", "autoTop", L"Follow wall height", CHECK_BOX, 1},
                         {L"Size and position", "top", L"Top", DISTANCE, hi, -1200, 2400},
                         {L"Size and position", "autoBottom", L"Follow floor", CHECK_BOX, 1},
                         {L"Size and position", "bottom", L"Bottom", DISTANCE, lo, -1200, 2400},
                         {L"Size and position", "material", L"Material", CHOICE, 0, 0, 0, NULL, materials},
                         {L"Size and position", "reset", L"Use plan defaults", CHECK_BOX},
                         {L"Quoins", "blockHeight", L"Block height", POSITIVE, 8, .5, 120},
                         {L"Quoins", "gap", L"Spacing", DISTANCE, 1, 0, 120},
                         {L"Quoins", "style", L"Style", CHOICE, 0, 0, 0,
                          "uniform=Uniform|staggered=Staggered|mirrored=Mirrored"},
                         {L"Quoins", "swap", L"Swap sides", CHECK_BOX}};
    Inspector ui = {.title = quoin ? L"Quoin Specification" : L"Corner Board Specification",
                    .target = draft,
                    .fields = f,
                    .count = quoin ? COUNT(f) : 8,
                    .defaults = def};
    if (inspect_settings(&ui)) {
        bool reset = flag(draft, "reset"), top = flag(draft, "autoTop"), bottom = flag(draft, "autoBottom");
        unset(draft, "reset");
        unset(draft, "autoTop");
        unset(draft, "autoBottom");
        if (!top && !get(draft, "top"))
            setnum(draft, "top", hi);
        if (!bottom && !get(draft, "bottom"))
            setnum(draft, "bottom", lo);
        if (!reset && !top && !bottom && num(draft, "top") <= num(draft, "bottom") + .25)
            notice(L"The top must be above the bottom.");
        else {
            merge_fields(o, draft);
            if (reset) {
                for (int i = 0; i < COUNT(f); i++)
                    unset(o, f[i].path);
            }
            if (top)
                unset(o, "top");
            if (bottom)
                unset(o, "bottom");
            changed(true);
        }
    }
    drop(draft);
    release_finish_choices(materials);
    drop(def);
    return true;
}
