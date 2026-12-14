#include "desktop.h"

#define MAX_FACE_ROWS 32
#define MAX_ISLAND_CELLS 36
#define CAB_DOOR_STYLES "slab=Slab|shaker=Shaker|raised=Raised panel|glass=Glass|open=Open"
#define CAB_DRAWER_STYLES "slab=Slab|shaker=Shaker|raised=Raised panel|glass=Glass"
#define CAB_SIDES                                                                                              \
    "default=Default|finished=Finished|auto-paneled=Auto paneled|paneled=Paneled|match-front=Match "           \
    "front|none=No panel"
#define CAB_EDGES "square=Square|eased=Eased|bevel=Beveled|bullnose=Bullnose"
#define CAB_FACE_TYPES                                                                                         \
    "drawer=Drawer|false-drawer=False drawer|door=Door (automatic)|door-left=Left door|door-right=Right "      \
    "door|double-door=Double doors|opening=Opening|blank=Blank panel|appliance=Appliance"

static Json *specs(void) {
    return get(app.lib.data, "cabinets");
}
static Json *item_by_id(const char *key) {
    return get(get(app.lib.data, "items"), key);
}
Json *cabinet_type(Json *o) {
    return get(get(specs(), "types"), get(o, "catalogId") ? text(o, "catalogId") : id(o));
}
bool cabinet_has_fronts(Json *o) {
    Json *k = cabinet_type(o);
    return k && !is(k, "family", "shelf") && !is(k, "family", "partition") && !is(k, "type", "filler");
}
static const char *family_of(Json *k) {
    return is(k, "family", "wall") ? "wall" : is(k, "family", "tall") ? "tall" : "base";
}
static Json *cfg(Json *p) {
    return get(settings(p), "cabinets");
}
static Json *preset(const char *family) {
    return get(get(specs(), "family"), family);
}
static Json *family_value(Json *p, const char *family, const char *key) {
    Json *own = property(get(cfg(p), family), key);
    if (!own || own->kind == NIL)
        own = property(cfg(p), key);
    return own && own->kind != NIL ? own : property(preset(family), key);
}
static double family_number(Json *p, const char *family, const char *key) {
    Json *value = family_value(p, family, key);
    return value && value->kind == NUMBER ? value->number : num(preset(family), key);
}
Json *cabinet_setting(Json *p, Json *o, const char *key) {
    Json *k = cabinet_type(o), *value = property(get(o, "props"), key);
    if (!value || value->kind == NIL)
        value = property(get(k, "defaultProps"), key);
    if (!value || value->kind == NIL)
        value = family_value(p, family_of(k), key);
    return value;
}
static bool enabled(Json *p, Json *o, const char *key) {
    Json *v0 = cabinet_setting(p, o, key);
    return v0 && v0->kind == J_BOOL && v0->number != 0;
}
static double cab_num(Json *p, Json *o, const char *key, double fallback) {
    Json *v0 = cabinet_setting(p, o, key);
    return v0 && v0->kind == NUMBER ? v0->number : fallback;
}
const char *cabinet_material(Json *p, Json *o, const char *key) {
    if (SAME(key, "countertop-run"))
        key = "countertop";
    if (SAME(key, "backsplash-run"))
        key = "backsplash";
    const char *name = surface_override(p, o, key);
    if (*name)
        return name;
    Json *k = cabinet_type(o), *props = get(o, "props");
    const char *family = family_of(k);
    Json *list[] = {props, get(cfg(p), family), cfg(p)};
    for (int i = 0; i < COUNT(list); i++) {
        name = text(get(list[i], "mat"), key);
        if (*name)
            return name;
    }
    if (SAME(key, "sink") && (is(k, "family", "vanity") || is(props, "sink", "farmhouse")))
        return "porcelain-white";
    return text(get(preset(family), "mat"), key);
}
void cabinet_size(Json *p, Json *o) {
    Json *k = cabinet_type(o);
    if (!k)
        return;
    const char *family = family_of(k);
    Json *defaults = preset(family);
    setnum(o, "width", num(k, "width"));
    setnum(o, "height", num(k, "height"));
    setnum(o, "depth", num(k, "depth"));
    setnum(o, "elevation", num(k, "elevation"));
    if (is(k, "type", "linen") || is(k, "family", "vanity") || is(k, "family", "partition") ||
        is(k, "family", "shelf"))
        return;
    if (flag(k, "standard"))
        setnum(o, "width", clamp(family_number(p, family, "width"), .25, 600));
    if (!is(k, "type", "corner") && !is(k, "type", "wall-corner") && !is(k, "type", "island") &&
        fabs(num(k, "depth") - num(defaults, "depth")) < .01)
        setnum(o, "depth", clamp(family_number(p, family, "depth"), 1, 600));
    double height = clamp(family_number(p, family, "height"), 1, 600),
           bottom = clamp(family_number(p, family, "bottom"), 0, 600);
    if (is(k, "type", "wall-microwave")) {
        setnum(o, "elevation", fmax(0, bottom + height - num(k, "height")));
        return;
    }
    if (fabs(num(k, "height") - num(defaults, "height")) < .01 || is(k, "type", "filler") ||
        is(k, "type", "wall-glass") || is(k, "type", "wall-corner") || is(k, "type", "wall-open"))
        setnum(o, "height", height);
    if (SAME(family, "wall"))
        setnum(o, "elevation", bottom);
}
Cabinet cabinet(Json *p, Json *o) {
    Json *k = cabinet_type(o);
    V u = rotate(v(1, 0), num(o, "rotation"));
    Cabinet c = {.owner = o,
                 .kind = k,
                 .props = get(o, "props"),
                 .type = text(k, "type"),
                 .family = text(k, "family"),
                 .defaults = family_of(k),
                 .center = xy(o),
                 .u = flag(o, "mirrored") ? mul(u, -1) : u,
                 .d = perp(u),
                 .width = clamp(num(o, "width"), .1, 1e5),
                 .depth = clamp(num(o, "depth"), .1, 1e5),
                 .height = clamp(num(o, "height"), .1, 1e5),
                 .z = num(o, "elevation"),
                 .island = is(k, "family", "island"),
                 .wall = is(k, "family", "wall"),
                 .vanity = is(k, "family", "vanity"),
                 .filler = is(k, "type", "filler")};
    if (!k)
        return c;
    c.top = (c.island || c.vanity || is(k, "family", "base")) && option(c.props, "countertop", true);
    c.thick = c.top ? clamp(cab_num(p, o, "counterThickness", 1.5), .25, 24) : 0;
    c.overhang = clamp(cab_num(p, o, "overhang", 1), 0, 120);
    if (!c.wall && !is(k, "family", "shelf") && !is(k, "type", "fridge") && enabled(p, o, "toeKick")) {
        c.toe = clamp(cab_num(p, o, "toeHeight", 4), 0, c.height * .5);
        c.recess = clamp(cab_num(p, o, "toeDepth", 3), 0, c.depth * .5);
    }
    if (c.island)
        c.seat = clamp(number(c.props, "seating", 12), 0, fmax(0, c.depth - 12));
    return c;
}
V cabinet_xy(Cabinet c, double x, double y) {
    return add(c.center, add(mul(c.u, x), mul(c.d, y)));
}
int cabinet_basins(Cabinet c, Basin out[2]) {
    if (!c.top)
        return 0;
    double w = c.width, d = c.depth * .5;
    bool faucet = option(c.props, "faucet", true);
    if (c.island && is(c.props, "fixture", "cooktop")) {
        out[0] = (Basin){.center = {0, c.seat * .5},
                         .w = fmin(30, w - 8),
                         .d = fmin(21, c.depth - c.seat - 2),
                         .cooktop = true};
        return out[0].w > 1 && out[0].d > 1;
    }
    if (c.vanity) {
        if (is(c.props, "vanitySink", "none"))
            return 0;
        int n = SAME(c.type, "vanity-double") ? 2 : 1;
        double space = n == 2 ? w * .5 - 4 : w - 6;
        bool vessel = is(c.props, "vanitySink", "vessel"), integrated = is(c.props, "vanitySink", "integrated");
        if (space < 3 || c.depth < 9)
            return 0;
        double width = vessel ? fmin(16, space) : fmin(integrated ? 18 : 17, space);
        double depth = vessel ? width : fmin(integrated ? 13 : 14, c.depth - 7);
        for (int i = 0; i < n; i++) {
            double x = n == 1 ? 0 : (i ? 1 : -1) * (w * .25 + 1), y = d - (vessel ? 4 : 3) - depth * .5;
            out[i] = (Basin){.center = {x, y},
                             .faucet = {x, fmax(-d + 1.5, y - depth * .5 - (vessel ? 2 : 2.25))},
                             .w = width,
                             .d = depth,
                             .r = vessel ? width * .5 : 3,
                             .depth = vessel ? 5.5 : 6,
                             .oval = !integrated,
                             .show_faucet = faucet,
                             .vessel = vessel};
        }
        return n;
    }
    if (!SAME(c.type, "sink") && !(c.island && is(c.props, "fixture", "sink")))
        return 0;
    const char *type = text(c.props, "sink");
    if (!*type)
        type = c.island ? "undermount" : "double";
    if (c.island && (SAME(type, "none") || SAME(type, "farmhouse")))
        type = "undermount";
    if (SAME(type, "none"))
        return 0;
    bool apron = SAME(type, "farmhouse");
    int n = SAME(type, "double") ? 2 : 1;
    double width = fmin(apron || n > 1 ? 33 : 30, w - (apron ? 4 : 6)),
           depth = fmin(apron ? 19 : 16, c.depth - c.seat - (apron ? 4 : 8));
    if (n == 2)
        width = (width - 2) * .5;
    if (width < 1 || depth < 1)
        return 0;
    for (int i = 0; i < n; i++) {
        double x = n == 1 ? 0 : (i ? 1 : -1) * (width * .5 + 1), y = d - (apron ? 0 : 3) - depth * .5;
        out[i] = (Basin){.center = {x, y},
                         .faucet = {0, fmax(-d + c.seat + 1.5, y - depth * .5 - 2.5)},
                         .w = width,
                         .d = depth,
                         .r = apron || SAME(type, "undermount") ? 1 : 1.5,
                         .depth = apron ? 10 : 9,
                         .show_faucet = faucet && !i,
                         .apron = apron};
    }
    return n;
}
Json *basin_outline(Cabinet c, Basin b, double grow) {
    Json *ring = node(ARRAY);
    double hw = b.w * .5 + grow, hd = b.d * .5 + grow;
    if (hw <= 0 || hd <= 0)
        return ring;
    double radius = clamp(b.r + grow, 0, fmin(hw, hd) - .001);
    int steps = radius > .05 ? 4 : 1;
    for (int i = 0; i < (b.oval ? 24 : 4 * steps); i++) {
        int k = i / steps;
        double a = b.oval ? i * PI / 12
                          : ((double)k - 1 + (i % steps) / (double)(steps > 1 ? steps - 1 : 1)) * PI * .5;
        double x = b.oval ? hw * cos(a) : (k < 2 ? 1 : -1) * (hw - radius) + radius * cos(a);
        double y = b.oval ? hd * sin(a) : (k == 0 || k == 3 ? -1 : 1) * (hd - radius) + radius * sin(a);
        push(ring, point(cabinet_xy(c, b.center.x + x, b.center.y + y)));
    }
    normalize_outline(ring);
    return ring;
}
Footprint cabinet_outline(Cabinet c, bool counter) {
    double w = c.width * .5, d = c.depth * .5;
    Footprint f = {{{-w, -d}, {w, -d}, {w, d}, {-w, d}}, {CAB_BACK, CAB_SIDE, CAB_FRONT, CAB_SIDE}, 4};
    if (SAME(c.type, "corner") && !is(c.props, "cornerType", "blind") && w > 3 && d > 3) {
        double l = fmin(24, fmin(c.width, c.depth) - 6);
        f = (Footprint){{{-w, -d}, {w, -d}, {w, l - d}, {l - w, l - d}, {l - w, d}, {-w, d}},
                        {CAB_BACK, CAB_SIDE, CAB_FRONT, CAB_FRONT, CAB_SIDE, CAB_BACK},
                        6};
    } else if (SAME(c.type, "wall-corner")) {
        double l = fmin(12, fmin(w, d));
        f = (Footprint){{{-w, -d}, {w, -d}, {w, l - d}, {l - w, d}, {-w, d}},
                        {CAB_BACK, CAB_SIDE, CAB_FRONT, CAB_SIDE, CAB_BACK},
                        5};
    } else if (SAME(c.type, "end")) {
        double cut = clamp(c.depth - 3, .1, fmin(c.width, c.depth));
        f.pt[2] = v(w, d - cut);
        f.pt[3] = v(w - cut, d);
        if (c.width > cut + .01) {
            f.pt[4] = v(-w, d);
            f.edge[3] = CAB_FRONT;
            f.edge[4] = CAB_SIDE;
            f.n++;
        }
    } else if (SAME(c.type, "shelf-end")) {
        f.n = 12;
        for (int i = 0; i <= 10; i++) {
            f.pt[i + 1] = v(-w + c.width * cos(i * PI / 20), -d + c.depth * sin(i * PI / 20));
            f.edge[i + 1] = i == 10 ? CAB_SIDE : CAB_FRONT;
        }
    } else if (counter) {
        Basin bowls[2];
        if (cabinet_basins(c, bowls) && bowls[0].apron) {
            double r = bowls[0].w * .5, y = d - bowls[0].d;
            f = (Footprint){{{-w, -d}, {w, -d}, {w, d}, {r, d}, {r, y}, {-r, y}, {-r, d}, {-w, d}},
                            {CAB_BACK, CAB_SIDE, CAB_FRONT, CAB_CUT, CAB_CUT, CAB_CUT, CAB_FRONT, CAB_SIDE},
                            8};
        }
    }
    for (int i = 0; i < f.n; i++)
        f.pt[i] = cabinet_xy(c, f.pt[i].x, f.pt[i].y);
    if (cross(c.u, c.d) < 0) {
        Footprint copy0 = f;
        for (int i = 0; i < f.n; i++) {
            f.pt[i] = copy0.pt[f.n - 1 - i];
            f.edge[i] = copy0.edge[(2 * f.n - 2 - i) % f.n];
        }
    }
    return f;
}

typedef struct {
    double left, right, back, front;
    Json *owner;
    bool wall, align;
} Contact;
static Contact extent(Cabinet c, const V *pts, int n) {
    Contact b = {INFINITY, -INFINITY, INFINITY, -INFINITY};
    for (int i = 0; i < n; i++) {
        V pt0 = sub(pts[i], c.center);
        double x = dot(pt0, c.u), y = dot(pt0, c.d);
        b.left = fmin(x, b.left);
        b.right = fmax(x, b.right);
        b.back = fmin(y, b.back);
        b.front = fmax(y, b.front);
    }
    return b;
}
static bool tier_matches(Cabinet a, Cabinet b) {
    return fmin(a.z + a.height + a.thick, b.z + b.height + b.thick) - fmax(a.z, b.z) > 1;
}
bool is_appliance(Json *item) {
    return !_strnicmp(text(item, "category"), "Appliances", 10);
}
bool kitchen_item(Json *o) {
    if (cabinet_type(o))
        return true;
    Json *item = item_by_id(text(o, "catalogId"));
    return is_appliance(item) && !get(item, "special") && !get(item, "mount");
}
bool drag_kitchen_item(Json *draft, V delta, bool ctrl, bool shift) {
    if (!ctrl && option(app.prefs, "gridSnaps", true)) {
        double grid = clamp(number(app.prefs, "grid", units(plan()) >= MM ? 10 / 25.4 : 1), .001, 12000);
        delta = v(round(delta.x / grid) * grid, round(delta.y / grid) * grid);
    }
    setxy(draft, add(xy(draft), delta));
    return ctrl || shift ||
           cabinet_fit(plan(), draft, xy(draft), clamp(10 / fmax(tool_zoom(), .05), 2, 8), false);
}
static bool is_fridge(Json *o) {
    return strstr(text(o, "catalogId"), "fridge") != NULL;
}
static int contacts(Json *p, Cabinet c, Contact **result) {
    Json *objects = get(p, "objects"), *walls = get(p, "walls");
    Contact *items = resize(NULL, ((size_t)count(objects) + count(walls) + 1) * sizeof *items);
    int n = 0;
    EACH (objects, i) {
        Json *o = at(objects, i);
        if (o == c.owner || (*id(o) && SAME(id(o), id(c.owner))) ||
            !is(o, "levelId", text(c.owner, "levelId")) || (*id(c.owner) && is(o, "id", id(c.owner))))
            continue;
        if ((is_fridge(c.owner) && is(o, "catalogId", "cab-fridge")) ||
            (SAME(c.type, "fridge") && is_fridge(o)))
            continue;
        Cabinet b = cabinet(p, o);
        if (!tier_matches(c, b))
            continue;
        Footprint fp = cabinet_outline(b, false);
        items[n] = extent(c, fp.pt, fp.n);
        items[n].owner = o;
        items[n++].align = b.kind && fabs(cross(c.u, b.u)) < .01;
    }
    EACH (walls, i) {
        Json *w = at(walls, i);
        if (!is(w, "levelId", text(c.owner, "levelId")) || is(w, "kind", "divider"))
            continue;
        V q[4];
        outline(walls, w, q);
        items[n] = extent(c, q, 4);
        items[n].owner = w;
        items[n++].wall = true;
    }
    *result = items;
    return n;
}
static bool band(Cabinet c, Contact b) {
    return fmin(c.depth * .5, b.front) - fmax(-c.depth * .5, b.back) > 1;
}
CabinetEnds exposed_ends(Json *p, Cabinet c) {
    CabinetEnds ends = {true, true};
    Contact *list;
    int n = contacts(p, c, &list);
    double half = c.width * .5;
    bool fill = option(cfg(p), "autoFillers", true) && filler_box(c);
    for (int i = 0; i < n && (ends.left || ends.right); i++) {
        Contact b = list[i];
        if (!band(c, b))
            continue;
        double l = -half - b.right, r = b.left - half;
        if (fmin(fabs(l), fabs(r)) > 3.001)
            continue;
        if (fabs(l) <= .3)
            ends.left = false;
        if (fabs(r) <= .3)
            ends.right = false;
        if (!fill)
            continue;
        double across = 0, along = 0;
        if (!b.wall) {
            Cabinet other = cabinet(p, b.owner);
            if (!filler_box(other) || other.wall != c.wall || fabs(other.z - c.z) > .1 ||
                fabs(other.height - c.height) > .1)
                continue;
            along = dot(c.d, other.d);
            across = dot(c.u, other.d);
            if (fabs(along) >= .0001 && (along < .9999 || fabs(b.front - c.depth * .5) > .5))
                continue;
        }
        if (l > .3 && l <= 3.001 && (b.wall || along > .9999 || across > 0))
            ends.left = false;
        if (r > .3 && r <= 3.001 && (b.wall || along > .9999 || across < 0))
            ends.right = false;
    }
    free(list);
    return ends;
}
static bool overlaps(Cabinet c, Contact *b, int n, double dx) {
    for (int i = 0; i < n; i++)
        if (band(c, b[i]) && fmin(c.width * .5 + dx, b[i].right) - fmax(-c.width * .5 + dx, b[i].left) > .25)
            return true;
    return false;
}
static V rounded_point(V pos) {
    return v(round(pos.x * 1000) / 1000, round(pos.y * 1000) / 1000);
}
bool cabinet_fit(Json *p, Json *o, V cursor, double tolerance, bool adjust_width) {
    Cabinet c = cabinet(p, o);
    Contact *blocks;
    int n = contacts(p, c, &blocks);
    // Seat the back on a nearby wall before testing side clearances. Otherwise
    // a slight overlap behind the box can block a drag across the whole wall.
    double seat = INFINITY;
    for (int i = 0; i < n; i++) {
        Contact b = blocks[i];
        if (!b.wall || fmin(c.width * .5, b.right) - fmax(-c.width * .5, b.left) <= 1)
            continue;
        double shift = b.front + c.depth * .5;
        if (fabs(shift) <= tolerance && fabs(shift) < fabs(seat))
            seat = shift;
    }
    if (isfinite(seat)) {
        c.center = add(c.center, mul(c.d, seat));
        for (int i = 0; i < n; i++) {
            blocks[i].front -= seat;
            blocks[i].back -= seat;
        }
    }
    bool inside0 = overlaps(c, blocks, n, 0);
    double limit = tolerance + (inside0 ? c.width : 0), dx = 0, dy = 0;
    bool clear = !inside0, along_side = false;
    for (int i = 0; i < n; i++) {
        Contact b = blocks[i];
        if (!band(c, b))
            continue;
        double shift[] = {b.left - c.width * .5, b.right + c.width * .5};
        for (int k = 0; k < 2; k++) {
            double x = shift[k];
            if (fabs(x) > limit || (along_side && fabs(x) >= fabs(dx)) || overlaps(c, blocks, n, x))
                continue;
            dx = x;
            along_side = true;
            clear = true;
        }
    }
    if (!clear && adjust_width && c.kind) {
        double lo = -INFINITY, hi = INFINITY, x = dot(sub(cursor, c.center), c.u);
        for (int i = 0; i < n; i++) {
            Contact b = blocks[i];
            if (!band(c, b))
                continue;
            if (b.right <= x + 1e-6)
                lo = fmax(lo, b.right);
            else if (b.left >= x - 1e-6)
                hi = fmin(hi, b.left);
            else {
                lo = hi = 0;
                break;
            }
        }
        if (isfinite(lo + hi)) {
            double step = clamp(number(cfg(p), "resizeIncrement", 3), .0625, 120);
            double width = fmin(c.width, c.filler ? hi - lo : floor((hi - lo + 1e-6) / step) * step);
            if (width >= (c.filler ? .25 : fmax(.25, number(cfg(p), "minWidth", 9)))) {
                dx = width < c.width ? (x - lo <= hi - x ? lo + width * .5 : hi - width * .5)
                                     : clamp(0, lo + width * .5, hi - width * .5);
                c.width = width;
                clear = !overlaps(c, blocks, n, dx);
                if (clear)
                    setnum(o, "width", width);
            }
        }
    }
    bool aligned = false;
    for (int i = 0; i < n; i++) {
        Contact b = blocks[i];
        if (!b.wall && !b.align)
            continue;
        double l = dx - c.width * .5, r = dx + c.width * .5;
        if (b.wall ? fmin(r, b.right) - fmax(l, b.left) <= 1
                   : fabs(b.left - r) > .05 && fabs(b.right - l) > .05)
            continue;
        double options[] = {b.wall ? b.front + c.depth * .5 : b.back + c.depth * .5, b.front - c.depth * .5};
        for (int k = 0; k < (b.wall ? 1 : 2); k++) {
            if (fabs(options[k]) > tolerance || (aligned && fabs(options[k]) >= fabs(dy)))
                continue;
            dy = options[k];
            aligned = true;
        }
    }
    free(blocks);
    if (clear)
        setxy(o, rounded_point(cabinet_xy(c, dx, dy)));
    return clear;
}
V blind_widths(Json *p, Cabinet c) {
    V widths = {0};
    if (!option(cfg(p), "autoBlind", true) || !c.kind || c.island || c.filler || SAME(c.type, "oven") ||
        SAME(c.type, "fridge") || SAME(c.type, "corner") || SAME(c.type, "wall-corner") ||
        SAME(c.type, "shelf") || SAME(c.type, "partition"))
        return widths;
    Json *list = get(p, "objects");
    double half = c.width * .5;
    EACH (list, i) {
        Json *o = at(list, i);
        if (o == c.owner || (*id(o) && SAME(id(o), id(c.owner))) ||
            !is(o, "levelId", text(c.owner, "levelId")) || !cabinet_type(o))
            continue;
        Cabinet b = cabinet(p, o);
        if (c.wall != b.wall || !tier_matches(c, b) || fabs(dot(c.u, b.u)) > .01 || b.island)
            continue;
        Footprint fp = cabinet_outline(b, false);
        Contact k = extent(c, fp.pt, fp.n);
        double gap = k.back - c.depth * .5;
        if (gap < -.25 || gap > 3.01 || fmin(half, k.right) - fmax(-half, k.left) < 1)
            continue;
        if (k.left <= -half + .5)
            widths.x = fmax(widths.x, k.right + half);
        else if (k.right >= half - .5)
            widths.y = fmax(widths.y, half - k.left);
    }
    widths.x = clamp(widths.x, 0, c.width);
    widths.y = clamp(widths.y, 0, c.width - widths.x);
    return widths;
}
static Json *preview_at(Json *item, V cursor, Json *w, bool *ok) {
    Json *o = node(OBJECT);
    setstr(o, "levelId", level_id());
    setstr(o, "catalogId", id(item));
    if (get(item, "defaultProps"))
        put(o, "props", copy(get(item, "defaultProps")));
    unset(get(o, "props"), "_place");
    cabinet_size(plan(), o);
    if (get(app.tool_options, "width"))
        setnum(o, "width", clamp(num(app.tool_options, "width"), .25, 600));
    bool island = is(o, "catalogId", "cab-island"), free0 = keydown(VK_CONTROL);
    double angle = app.placement_angle;
    V q = cursor;
    if (w && !island && !free0) {
        V normal = perp(unit(vec(w))), on = closest(cursor, pt(w, "a"), pt(w, "b"));
        if (dot(normal, sub(cursor, on)) < 0)
            normal = mul(normal, -1);
        double d = fabs(cos(angle)) * num(o, "depth") + fabs(sin(angle)) * num(o, "width");
        q = add(on, mul(normal, (num(w, "thickness") + d) * .5));
        angle += atan2(-normal.x, normal.y);
    } else if (!free0)
        q = v(round(q.x), round(q.y));
    setxy(o, q);
    setnum(o, "rotation", angle);
    double tol = clamp(12 / fmax(.05, tool_zoom()), 3, 10);
    *ok = free0 || cabinet_fit(plan(), o, cursor, tol, true);
    if (*ok && (is(o, "catalogId", "cab-corner-base") || is(o, "catalogId", "cab-wall-corner") ||
                is(o, "catalogId", "cab-end-base") || is(o, "catalogId", "cab-shelf-end"))) {
        Cabinet c = cabinet(plan(), o);
        Contact *blocks;
        int n = contacts(plan(), c, &blocks);
        bool corner = strstr(c.type, "corner") != NULL;
        for (int i = 0; i < n; i++) {
            if (!band(c, blocks[i]) || corner != blocks[i].wall)
                continue;
            if (fabs(blocks[i].left - c.width * .5) < .5) {
                setbool(o, "mirrored", true);
                break;
            }
        }
        free(blocks);
    }
    return o;
}
Json *cabinet_preview(Json *item, V cursor, bool *ok) {
    *ok = false;
    if (!cabinet_type(item))
        return NULL;
    Json *w = nearest_wall(
        cursor, fmax(num(item, "depth") * .5 + 6, app.view == PLAN_VIEW ? 14 / fmax(tool_zoom(), .05) : 8),
        NULL);
    Json *o = preview_at(item, cursor, w, ok);
    bool wall = is(item, "id", "cab-wall");
    if (!w || (!wall && !is(item, "id", "cab-base")) || get(app.tool_options, "width") || keydown(VK_CONTROL))
        return o;
    Json *walls = get(plan(), "walls");
    V u = unit(vec(w));
    EACH (walls, i) {
        Json *other = at(walls, i);
        if (w == other || !here(other) || is(other, "kind", "divider") || fabs(dot(u, unit(vec(other)))) > .02)
            continue;
        if (dist(cursor, closest(cursor, pt(other, "a"), pt(other, "b"))) > (wall ? 16 : 23))
            continue;
        bool fits = false;
        Json *corner = preview_at(item_by_id(wall ? "cab-wall-corner" : "cab-corner-base"), cursor, w, &fits);
        if (fits) {
            Cabinet c = cabinet(plan(), corner);
            V pts[4];
            outline(walls, other, pts);
            Contact edge = extent(c, pts, 4);
            if (fabs(edge.left - c.width * .5) < .5 || fabs(edge.right + c.width * .5) < .5) {
                drop(o);
                *ok = true;
                return corner;
            }
        }
        drop(corner);
    }
    return o;
}
static void migrate_cabinet_settings(Json *p) {
    Json *options = cfg(p);
    if (!options)
        return;
    if (options->kind != OBJECT) {
        unset(settings(p), "cabinets");
        return;
    }
    const char *families[] = {"base", "wall", "tall"};
    const struct {
        const char *key;
        unsigned families;
    } legacy[] = {{"doorStyle", 7},  {"hardware", 7},         {"mat", 7},     {"toeKick", 5}, {"crown", 6},
                  {"backsplash", 1}, {"counterThickness", 1}, {"overhang", 1}};
    for (int i = 0; i < COUNT(families); i++) {
        Json *family = get(options, families[i]);
        if (family && family->kind != OBJECT)
            unset(options, families[i]);
    }
    for (int j = 0; j < COUNT(legacy); j++) {
        const char *key = legacy[j].key;
        Json *value = get(options, key);
        if (!value)
            continue;
        for (int i = 0; i < COUNT(families); i++) {
            if (!(legacy[j].families & (1u << i)))
                continue;
            Json *family = ensure(options, families[i], OBJECT);
            if (SAME(key, "mat") && value->kind == OBJECT) {
                Json *combined = copy(value);
                merge_fields(combined, get(family, key));
                put(family, key, combined);
            } else if (!get(family, key) && value->kind != NIL)
                put(family, key, copy(value));
        }
        unset(options, key);
    }
}
void normalize_cabinets(Json *p) {
    migrate_cabinet_settings(p);
    Json *objects = get(p, "objects");
    EACH (objects, i) {
        Json *o = at(objects, i);
        if (!cabinet_type(o))
            continue;
        Json *props = get(o, "props");
        if (flag(props, "_place")) {
            unset(props, "_place");
            cabinet_fit(p, o, xy(o), 4, true);
        }
        Json *face = get(props, "face");
        if (face && face->kind != ARRAY)
            unset(props, "face");
    }
    const char *groups[] = {"countertops", "backsplashes"};
    for (int k = 0; k < 2; k++) {
        Json *a = get(p, groups[k]);
        for (int i = count(a) - 1; i >= 0; i--) {
            Json *o = at(a, i);
            if (!find_id(get(p, "levels"), text(o, "levelId")) || (!k && count(get(o, "pts")) < 3))
                remove_at(a, i);
        }
    }
}

static int doors_for(Json *p, Cabinet c, double width) {
    int n = (int)clamp(num(c.props, "doors"), 0, 2);
    return n ? n : width - 1.5 <= number(cfg(p), "autoDoorThreshold", 24) + 1e-6 ? 1 : 2;
}
static int drawers(Cabinet c) {
    int initial = SAME(c.type, "drawer")                                       ? 3
                  : SAME(c.type, "base") || c.island || SAME(c.type, "corner") ? 1
                                                                               : 0;
    return (int)clamp(round(number(c.props, "drawers", initial)), 0, 4);
}
static void add_row(Json *rows, const char *type, double h, int n) {
    Json *r = push(rows, node(OBJECT));
    setstr(r, "type", type);
    if (h > 0)
        setnum(r, "h", h);
    if (n > 1)
        setnum(r, "n", n);
}
static bool editable_front(Cabinet c) {
    static const char *const kinds[] = {"base",  "drawer", "sink",          "wall",   "wall-glass", "pantry",
                                        "linen", "vanity", "vanity-double", "island", "oven"};
    for (int i = 0; i < COUNT(kinds); i++)
        if (SAME(c.type, kinds[i]))
            return true;
    return false;
}
static void drawer_stack(Json *rows, int n, double height) {
    n = n > 0 ? n : 1;
    double top = fmin(6.5, height / n), rest = height - top;
    if (n == 2)
        add_row(rows, "drawer", height * .5, 1);
    if (n == 3 || n == 4) {
        add_row(rows, "drawer", top, 1);
        if (n == 3)
            add_row(rows, "drawer", fmin(11, rest * .5), 1);
        else {
            add_row(rows, "drawer", rest * .28, 1);
            add_row(rows, "drawer", rest * .33, 1);
        }
    }
    add_row(rows, "drawer", 0, 1);
}
static Json *default_rows(Json *p, Cabinet c, double w, const char *type) {
    Json *rows = node(ARRAY);
    double h = c.height - c.toe;
    if (c.filler) {
        add_row(rows, "blank", 0, 1);
        return rows;
    }
    if (SAME(type, "drawer")) {
        drawer_stack(rows, SAME(c.type, "vanity-double") || c.island ? 3 : drawers(c), h);
        return rows;
    }
    if (SAME(type, "wall-open") || SAME(type, "shelf") || SAME(type, "partition") || SAME(type, "shelf-end") ||
        (!SAME(type, "oven") && !is(c.props, "sink", "farmhouse") &&
         SAME(str(cabinet_setting(p, c.owner, "doorStyle")), "open")))
        return rows;
    if (SAME(type, "pantry") || SAME(type, "linen")) {
        bool linen = SAME(type, "linen");
        add_row(rows, "door", linen ? h - fmin(h * .4, 30) - 6 : h - round(h * .56), 1);
        if (linen)
            add_row(rows, "drawer", 6, 1);
    } else if (SAME(type, "oven")) {
        double drawer = fmin(10, h * .12), oven = clamp((h - drawer - 12) / 2, 12, 28.5);
        if (h - drawer - 2 * oven > 4)
            add_row(rows, "door", h - drawer - 2 * oven, 1);
        add_row(rows, "appliance", oven, 1);
        add_row(rows, "appliance", oven, 1);
        add_row(rows, "drawer", 0, 1);
        return rows;
    } else if (SAME(type, "sink") || c.vanity) {
        if (!is(c.props, "sink", "farmhouse"))
            add_row(rows, "false-drawer", fmin(6, h / 3), 1);
    } else if (SAME(type, "base") || SAME(type, "corner") || c.island) {
        int n = drawers(c);
        if (n == 1)
            add_row(rows, "drawer", fmin(6, h / 3), w >= 30 && doors_for(p, c, w) == 2 ? 2 : 1);
        else if (n > 1) {
            if (h - 6.5 * n < 12) {
                drawer_stack(rows, n, h);
                return rows;
            }
            for (int i = 0; i < n; i++)
                add_row(rows, "drawer", 6.5, 1);
        }
    }
    add_row(rows, "door", 0, 1);
    return rows;
}
typedef struct {
    Json *plan;
    Cabinet c;
    CabinetFace *items;
    int n, cap;
    const char *door, *drawer;
} Fronts;
static void face_item(Fronts *f, const char *kind, V a, V b, double bottom, double top, int row, bool left,
                      const char *style) {
    if (f->n >= f->cap || dist(a, b) < .01 || top <= bottom + .01)
        return;
    bool drawer = SAME(kind, "drawer") || SAME(kind, "false-drawer");
    if (!style || !*style || SAME(style, "open"))
        style = drawer ? f->drawer : f->door;
    f->items[f->n++] = (CabinetFace){kind, style, a, b, bottom, top, row, left, f->c.wall || bottom > 40};
}
static int row_heights(Json *rows, double span, double h[MAX_FACE_ROWS]) {
    int n = (int)fmin(count(rows), MAX_FACE_ROWS);
    if (n <= 0)
        return 0;
    double fixed = 0;
    int flexible = 0;
    for (int i = 0; i < n; i++) {
        h[i] = clamp(num(at(rows, i), "h"), 0, 10000);
        if (i == n - 1 && !flexible)
            h[i] = 0;
        if (h[i])
            fixed += h[i];
        else
            flexible++;
    }
    double minimum = fmin(1, span / n), fit = fixed > 0 ? clamp((span - minimum * flexible) / fixed, 0, 1) : 1;
    double remaining = (span - fixed * fit) / flexible;
    for (int i = 0; i < n; i++)
        h[i] = h[i] ? h[i] * fit : remaining;
    return n;
}
// A 600 inch island can have 17 sections, each with two top drawers.
static int face_cells(Cabinet c, Json *r) {
    return (int)clamp(round(number(r, "n", 1)), 1, c.island ? MAX_ISLAND_CELLS : 6);
}
static void face_rows(Fronts *f, Json *rows, V a, V b, double bottom, double top) {
    double h[MAX_FACE_ROWS];
    int n = row_heights(rows, top - bottom, h);
    for (int i = 0; i < n; i++) {
        Json *row = at(rows, i);
        const char *key = text(row, "type"), *style = text(row, "style");
        int cells = face_cells(f->c, row);
        double low = top - h[i];
        V step = mul(sub(b, a), 1. / cells);
        for (int j = 0; j < cells; j++) {
            V x = add(a, mul(step, j)), y = add(x, step);
            bool auto0 = SAME(key, "door"),
                 two = SAME(key, "double-door") || (auto0 && doors_for(f->plan, f->c, length(step)) == 2);
            if (two) {
                V mid = mul(add(x, y), .5);
                face_item(f, "door", x, mid, low, top, i, true, style);
                face_item(f, "door", mid, y, low, top, i, false, style);
            } else {
                bool left = SAME(key, "door-left") ||
                            (auto0 && (cells > 1 && (!j || j == cells - 1)
                                           ? j == 0
                                           : is(get(row, "hinge") ? row : f->c.props, "hinge", "left")));
                const char *kind = auto0 || SAME(key, "door-left") || SAME(key, "door-right") ? "door"
                                   : SAME(key, "drawer")                                      ? "drawer"
                                   : SAME(key, "false-drawer")                                ? "false-drawer"
                                   : SAME(key, "opening")                                     ? "opening"
                                   : SAME(key, "appliance")                                   ? "appliance"
                                                                                              : "panel";
                face_item(f, kind, x, y, low, top, i, left, style);
            }
        }
        top = low;
    }
}
static void face_span(Fronts *f, double start, double end, const char *kind) {
    Cabinet c = f->c;
    if (end <= start + .1)
        return;
    Json *rows = default_rows(f->plan, c, end - start, kind);
    face_rows(f, rows, cabinet_xy(c, start, c.depth * .5), cabinet_xy(c, end, c.depth * .5), c.toe, c.height);
    drop(rows);
}
static void island_modules(Fronts *f, double start, double end) {
    int n = (int)clamp(ceil((end - start) / 36 - 1e-6), 1, 64);
    double dx = (end - start) / n;
    for (int i = 0; i < n; i++)
        face_span(f, start + dx * i, start + dx * (i + 1), "base");
}
int cabinet_faces(Json *p, Cabinet c, CabinetFace *out, int cap) {
    if (!c.kind || SAME(c.type, "shelf") || SAME(c.type, "partition") || SAME(c.type, "shelf-end"))
        return 0;
    const char *door = str(cabinet_setting(p, c.owner, "doorStyle")),
               *drawer = str(cabinet_setting(p, c.owner, "drawerStyle"));
    if (!*drawer || SAME(drawer, "open"))
        drawer = SAME(door, "open") || SAME(door, "glass") ? "shaker" : door;
    Fronts f = {p, c, out, 0, cap, door, drawer};
    double w = c.width * .5, d = c.depth * .5, h = c.height;
    V a = cabinet_xy(c, -w, d), b = cabinet_xy(c, w, d);
    if ((SAME(c.type, "corner") && !is(c.props, "cornerType", "blind")) || SAME(c.type, "wall-corner") ||
        SAME(c.type, "end")) {
        Footprint fp = cabinet_outline(c, false);
        bool mirrored = cross(c.u, c.d) < 0;
        for (int e = 0; e < fp.n; e++) {
            // Keep the original order for the first front used by the row editor.
            int i = mirrored ? (2 * fp.n - 2 - e) % fp.n : e;
            if (fp.edge[i] != CAB_FRONT)
                continue;
            V x = fp.pt[(i + 1) % fp.n], y = fp.pt[i];
            int row = f.n ? -1 : 0;
            if (SAME(c.type, "corner")) {
                double leg = fmin(24, fmin(c.width, c.depth) - 6);
                V inner = cabinet_xy(c, leg - w, leg - d);
                face_item(&f, "door", x, y, c.toe, h, row, dist(y, inner) < dist(x, inner), NULL);
            } else if (!SAME(door, "open") && SAME(c.type, "wall-corner")) {
                if (doors_for(p, c, dist(x, y)) == 2) {
                    V mid = mul(add(x, y), .5);
                    face_item(&f, "door", x, mid, c.toe, h, row, true, NULL);
                    face_item(&f, "door", mid, y, c.toe, h, row, false, NULL);
                } else
                    face_item(&f, "door", x, y, c.toe, h, row, is(c.props, "hinge", "left") != mirrored, NULL);
            } else if (!SAME(door, "open") && dist(x, y) > .5) {
                bool panel = fabs(dot(sub(x, y), c.d)) < .01;
                // The hinged edge needs one door thickness of clearance at the return.
                if (!panel && fp.n == 4) {
                    if (mirrored)
                        y = add(y, mul(unit(sub(x, y)), .75));
                    else
                        x = add(x, mul(unit(sub(y, x)), .75));
                }
                face_item(&f, panel ? "panel" : "door", x, y, c.toe, h, row, !mirrored, NULL);
            }
        }
        return f.n;
    }
    if (SAME(c.type, "corner")) {
        double leg = fmin(24, fmin(c.width, c.depth) - 6);
        double panel = clamp(leg, 0, fmax(0, c.width - 9)), span = c.width - panel;
        V split = add(a, mul(c.u, panel));
        face_item(&f, "panel", a, split, c.toe, h, 0, false, "slab");
        Json *rows = node(ARRAY);
        add_row(rows, "drawer", fmin(6, (h - c.toe) / 3), span >= 30 && doors_for(p, c, span) == 2 ? 2 : 1);
        add_row(rows, "door", 0, 1);
        setstr(at(rows, 1), "hinge", "right");
        face_rows(&f, rows, split, b, c.toe, h);
        drop(rows);
        return f.n;
    }
    Json *custom = editable_front(c) ? get(c.props, "face") : NULL;
    if ((c.island || SAME(c.type, "vanity-double")) && !count(custom) && SAME(door, "open")) {
        // The openings left by an open front still accept finished end panels.
    } else if (c.island && !count(custom)) {
        if (is(c.props, "fixture", "sink") || is(c.props, "fixture", "cooktop")) {
            double half = fmin(18, w);
            island_modules(&f, -w, -half);
            face_span(&f, -half, half, is(c.props, "fixture", "sink") ? "sink" : "drawer");
            island_modules(&f, half, w);
        } else
            island_modules(&f, -w, w);
    } else if (SAME(c.type, "vanity-double") && !count(custom)) {
        double bank = fmin(w, clamp(c.width * .22, 12, 18) * .5);
        face_span(&f, -w, -bank, "vanity");
        face_span(&f, -bank, bank, "drawer");
        face_span(&f, bank, w, "vanity");
    } else {
        V blind = blind_widths(p, c);
        if (blind.x > .1) {
            V x = add(a, mul(c.u, blind.x));
            face_item(&f, "panel", a, x, c.toe, h, -1, false, "slab");
            a = x;
        }
        if (blind.y > .1) {
            V x = sub(b, mul(c.u, blind.y));
            face_item(&f, "panel", x, b, c.toe, h, -1, false, "slab");
            b = x;
        }
        Basin basins[2];
        if (cabinet_basins(c, basins) && basins[0].apron) {
            double half = basins[0].w * .5;
            V x = cabinet_xy(c, -half, d), y = cabinet_xy(c, half, d);
            face_item(&f, "apron", x, y, h - 9, h, -1, false, NULL);
            face_item(&f, "false-drawer", a, x, h - 9, h, -1, false, NULL);
            face_item(&f, "false-drawer", y, b, h - 9, h, -1, false, NULL);
            h -= 9;
        }
        double bottom = c.toe;
        if (SAME(c.type, "fridge")) {
            double side = clamp(number(c.props, "panel", 1.5), .5, fmin(3, w * .5));
            bottom = fmax(0, h - clamp(h - 66, 12, 18));
            a = add(a, mul(c.u, side));
            b = sub(b, mul(c.u, side));
        }
        Json *rows = count(custom) ? custom : default_rows(p, c, dist(a, b), c.type);
        face_rows(&f, rows, a, b, bottom, h);
        if (rows != custom)
            drop(rows);
    }
    Json *sides = get(c.props, "sides");
    if (sides && editable_front(c)) {
        const char *keys[] = {"back", "left", "right"};
        V backL = cabinet_xy(c, -w, -d + c.seat), backR = cabinet_xy(c, w, -d + c.seat),
          left = cabinet_xy(c, -w, d), right = cabinet_xy(c, w, d);
        V starts[] = {backR, backL, right}, ends[] = {backL, left, backR};
        int front = f.n;
        CabinetEnds ends_visible = exposed_ends(p, c);
        for (int i = 0; i < 3; i++) {
            const char *kind = text(sides, keys[i]);
            if (SAME(kind, "match-front")) {
                for (int j = 0; j < front && f.n < cap; j++) {
                    CabinetFace item = out[j];
                    V step = mul(sub(ends[i], starts[i]), 1 / c.width);
                    item.a = add(starts[i], mul(step, dot(sub(item.a, left), c.u)));
                    item.b = add(starts[i], mul(step, dot(sub(item.b, left), c.u)));
                    out[f.n++] = item;
                }
            } else if (SAME(kind, "paneled") || SAME(kind, "auto-paneled")) {
                if (SAME(kind, "auto-paneled") && !(i == 0   ? c.island
                                                    : i == 1 ? ends_visible.left
                                                             : ends_visible.right))
                    continue;
                face_item(&f, "panel", starts[i], ends[i], c.toe, c.height, -1, false, door);
            }
        }
        for (int j = front; j < f.n; j++)
            out[j].outside = true;
    }
    return f.n;
}
CabinetFace *all_cabinet_faces(Json *p, Cabinet c, int *n) {
    Json *face = get(c.props, "face");
    int rows = (int)fmin(MAX_FACE_ROWS, count(face));
    int cap = c.island ? 6 * (int)clamp(ceil(c.width / 36) + 3, 4, 132) : 16;
    if (rows && editable_front(c)) {
        cap = 6;
        for (int i = 0; i < rows; i++)
            cap += 2 * face_cells(c, at(face, i));
    }
    Json *sides = get(c.props, "sides");
    int copies = 1 + is(sides, "back", "match-front") + is(sides, "left", "match-front") +
                 is(sides, "right", "match-front");
    cap = cap * copies + 3;
    CabinetFace *items = resize(NULL, cap * sizeof *items);
    *n = cabinet_faces(p, c, items, cap);
    return items;
}
static void label_num(char *out, double value) {
    snprintf(out, 24, "%.12g", round(value * 2) * .5);
}
void cabinet_label(Json *p, Json *o, char label[128]) {
    Cabinet c = cabinet(p, o);
    *label = 0;
    if (*text(o, "label")) {
        snprintf(label, 128, "%s", text(o, "label"));
        return;
    }
    if (!c.kind || SAME(c.type, "shelf") || SAME(c.type, "partition"))
        return;
    char width[24], depth[24], height[24], code[32] = {0};
    label_num(width, c.width);
    label_num(depth, c.depth);
    label_num(height, c.height);
    V blind = blind_widths(p, c);
    const char *prefix = blind.x + blind.y > .5 ? "BC" : "";
    bool swing = false;
    const char *suffix = "";
    if (c.island) {
        snprintf(label, 128, "ISL%s%s", width, depth);
        return;
    }
    if (SAME(c.type, "corner") && !is(c.props, "cornerType", "blind")) {
        snprintf(label, 128, "LSB%s", width);
        return;
    }
    if (c.wall) {
        bool corner = SAME(c.type, "wall-corner");
        strcpy(code, c.filler ? "WF" : corner ? "DCW" : SAME(c.type, "wall-open") ? "OSW" : "W");
        swing = SAME(c.type, "wall") || SAME(c.type, "wall-glass");
        if (fabs(c.depth - (corner ? c.width : 12)) < .05)
            *depth = 0;
    } else if (SAME(c.family, "tall")) {
        strcpy(code, c.filler ? "UF" : SAME(c.type, "oven") ? "OTC" : SAME(c.type, "fridge") ? "RTC" : "U");
        if (fabs(c.depth - 24) < .05)
            *depth = 0;
    } else {
        bool standard_h = fabs(c.height - (c.vanity ? 32.5 : 34.5)) < .05;
        if (standard_h)
            *height = 0;
        if (standard_h && fabs(c.depth - (c.vanity ? 21 : 24)) < .05)
            *depth = 0;
        if (c.filler)
            strcpy(code, "BF");
        else if (c.vanity)
            strcpy(code, "V");
        else if (SAME(c.type, "corner"))
            strcpy(code, "BCB");
        else if (SAME(c.type, "shelf-end") || SAME(c.type, "end")) {
            strcpy(code, SAME(c.type, "end") ? "EB" : "RB");
            suffix = flag(o, "mirrored") ? "L" : "R";
        } else if (SAME(c.type, "sink")) {
            strcpy(code, "SB");
            swing = true;
        } else {
            Json *custom = get(c.props, "face");
            int bank = 0;
            EACH (custom, i) {
                Json *row = at(custom, i);
                if (!is(row, "type", "drawer")) {
                    bank = 0;
                    break;
                }
                bank += (int)clamp(number(row, "n", 1), 1, 6);
            }
            if (!count(custom) && SAME(c.type, "drawer"))
                bank = drawers(c);
            if (bank > 0)
                snprintf(code, sizeof code, "%dDB", bank);
            else {
                strcpy(code, "B");
                swing = true;
            }
        }
    }
    if (swing) {
        int n;
        CabinetFace *faces = all_cabinet_faces(p, c, &n);
        unsigned hinges = 0;
        for (int j = 0; j < n; j++)
            if (SAME(faces[j].kind, "door") && dot(sub(faces[j].b, faces[j].a), c.u) > .1)
                hinges |= faces[j].left ? 1 : 2;
        free(faces);
        suffix = hinges == 1 ? "L" : hinges == 2 ? "R" : "";
        if (SAME(c.type, "base") && !count(get(c.props, "face")) && !drawers(c) && *suffix)
            strcpy(code, "FHB");
    }
    snprintf(label, 128, "%s%s%s%s%s%s", prefix, code, width, c.wall ? height : depth, c.wall ? depth : height,
             suffix);
}

static const Setting common_fields[] = {
    {L"Door and drawer styles", "doorStyle", L"Door style", CHOICE, 1, 0, 0, CAB_DOOR_STYLES},
    {L"Door and drawer styles", "drawerStyle", L"Drawer style", CHOICE, 1, 0, 0, CAB_DRAWER_STYLES},
    {L"Door and drawer styles", "hardware", L"Hardware", CHOICE, 0, 0, 0,
     "bar=Bar pull|knob=Knob|cup=Cup pull|none=None"},
    {L"Construction", "construction", L"Construction", CHOICE, 0, 0, 0, "framed=Framed|frameless=Frameless"},
    {L"Construction", "overlay", L"Overlay", CHOICE, 0, 0, 0, "full=Full|traditional=Traditional|inset=Inset"},
    {L"Construction", "stile", L"Stile width", POSITIVE, 1.5, .5, 4},
    {L"Construction", "reveal", L"Reveal", DISTANCE, .125, 0, 1},
    {L"Construction", "overlap", L"Overlap", DISTANCE, .5, 0, 4},
    {L"Toe kick and molding", "toeKick", L"Toe kick", CHECK_BOX, 1},
    {L"Toe kick and molding", "toeHeight", L"Toe kick height", DISTANCE, 4, 0, 24},
    {L"Toe kick and molding", "toeDepth", L"Toe kick depth", DISTANCE, 3, 0, 24},
    {L"Toe kick and molding", "crown", L"Crown molding", CHECK_BOX},
    {L"Toe kick and molding", "lightRail", L"Light rail", CHECK_BOX},
    {L"Toe kick and molding", "baseMolding", L"Base molding", CHECK_BOX},
    {L"Countertop", "counterThickness", L"Thickness", POSITIVE, 1.5, .25, 24},
    {L"Countertop", "overhang", L"Overhang", DISTANCE, 1, 0, 120},
    {L"Countertop", "counterEdge", L"Edge profile", CHOICE, 0, 0, 0, CAB_EDGES},
    {L"Countertop", "counterCorner", L"Corner treatment", CHOICE, 0, 0, 0,
     "none=Square|clipped=Clipped|rounded=Rounded"},
    {L"Countertop", "counterCornerWidth", L"Corner width", DISTANCE, 2, 0, 120},
    {L"Countertop", "backsplash", L"Backsplash", CHOICE, 1, 0, 0,
     "none=None|4in=Standard height|full=Full height"},
    {L"Countertop", "backsplashHeight", L"Backsplash height", POSITIVE, 4, .25, 120},
    {L"Materials", "mat.box", L"Cabinet box", CHOICE},
    {L"Materials", "mat.door", L"Door", CHOICE},
    {L"Materials", "mat.hardware", L"Hardware", CHOICE},
    {L"Materials", "mat.countertop", L"Countertop", CHOICE},
    {L"Materials", "mat.backsplash", L"Backsplash", CHOICE},
    {L"Materials", "mat.sink", L"Sink", CHOICE},
    {L"Materials", "mat.faucet", L"Faucet", CHOICE},
    {L"Materials", "mat.glass", L"Glass", CHOICE},
    {L"Materials", "mat.appliance", L"Appliance", CHOICE},
    {L"Materials", "mat.cooktop", L"Cooktop", CHOICE},
};
bool set_cabinet_defaults(Json *p, Json *o) {
    Cabinet c = cabinet(p, o);
    if (!flag(c.kind, "standard"))
        return false;
    Json *values = ensure(ensure(settings(p), "cabinets", OBJECT), c.defaults, OBJECT);
    setnum(values, "width", c.width);
    setnum(values, "height", c.height);
    setnum(values, "depth", c.depth);
    if (c.wall)
        setnum(values, "bottom", c.z);
    for (int i = 0; i < COUNT(common_fields); i++) {
        const char *key = common_fields[i].path;
        if (!strncmp(key, "mat.", 4)) {
            const char *name = cabinet_material(p, o, key + 4);
            if (*name)
                assign_property(values, key, string_value(name));
        } else {
            Json *v0 = cabinet_setting(p, o, key);
            if (v0)
                assign_property(values, key, copy(v0));
        }
    }
    return true;
}
static void general_defaults(void) {
    const Setting f[] = {{L"Placement", "minWidth", L"Minimum cabinet width", POSITIVE, 9, .25, 120},
                         {L"Placement", "autoDoorThreshold", L"Max single door width", POSITIVE, 24, .25, 120},
                         {L"Placement", "autoFillers", L"Fill narrow gaps", CHECK_BOX, 1},
                         {L"Placement", "autoBlind", L"Automatic blind corners", CHECK_BOX, 1},
                         {L"Placement", "useResizeIncrement", L"Resize in steps", CHECK_BOX},
                         {L"Placement", "resizeIncrement", L"Width step", POSITIVE, 3, .0625, 120},
                         {L"Floor plan", "showClosedFronts", L"Show closed fronts", CHECK_BOX}};
    Json *values = cfg(plan()) ? copy(cfg(plan())) : node(OBJECT);
    Inspector ui = {.title = L"Cabinet Defaults",
                    .target = values,
                    .fields = f,
                    .count = COUNT(f),
                    .defaults = get(specs(), "general")};
    if (inspect_settings(&ui)) {
        put(settings(plan()), "cabinets", values);
        changed(true);
    } else
        drop(values);
}
static void prepare_options(Json *p, Json *o, const char *family, Setting *out, char paths[][80], Json *mats,
                            Json *values) {
    for (int i = 0; i < COUNT(common_fields); i++) {
        Setting f = common_fields[i];
        const char *key = f.path;
        bool mat = !strncmp(key, "mat.", 4);
        Json *val = mat && o ? string_value(cabinet_material(p, o, key + 4))
                             : copy(o ? cabinet_setting(p, o, key) : family_value(p, family, key));
        if (mat)
            f.items = mats;
        snprintf(paths[i], 80, "%s%s", o ? "props." : "", key);
        f.path = paths[i];
        if (val)
            assign_property(values, f.path, val);
        out[i] = f;
    }
}
static void family_defaults(void) {
    category_defaults(app.variant == CAB_WALL || app.variant == CAB_WALL_FILLER   ? "cabinets-wall"
                      : app.variant == CAB_TALL || app.variant == CAB_TALL_FILLER ? "cabinets-tall"
                                                                                  : "cabinets-base");
}
void cabinet_defaults_for(int n) {
    if (n < 0 || n > 3)
        return;
    if (!n) {
        general_defaults();
        return;
    }
    const char *family = n == 1 ? "base" : n == 2 ? "wall" : "tall";
    Json *p = plan(), *mats = finish_choices(NULL, NULL), *initial = copy(preset(family)),
         *draft = node(OBJECT);
    merge_fields(initial, get(cfg(p), family));
    Setting f[COUNT(common_fields) + 4] = {{L"Size", "width", L"Width", POSITIVE, 24, .25, 600},
                                           {L"Size", "depth", L"Depth", POSITIVE, 24, 1, 600},
                                           {L"Size", "height", L"Height", POSITIVE, 34.5, 1, 600},
                                           {L"Size", "bottom", L"Bottom above floor", DISTANCE, 54, 0, 600}};
    char paths[COUNT(common_fields)][80];
    int start = n == 2 ? 4 : 3;
    prepare_options(p, NULL, family, f + start, paths, mats, initial);
    Inspector ui = {.title = n == 1   ? L"Base Cabinet Defaults"
                             : n == 2 ? L"Wall Cabinet Defaults"
                                      : L"Full Height Cabinet Defaults",
                    .target = draft,
                    .fields = f,
                    .count = start + COUNT(common_fields),
                    .defaults = initial};
    if (inspect_settings(&ui)) {
        merge_fields(ensure(ensure(settings(p), "cabinets", OBJECT), family, OBJECT), draft);
        changed(true);
    }
    release_finish_choices(mats);
    drop(initial);
    drop(draft);
}
static void fix_anchor(Cabinet old, Json *o, Json *changes) {
    if (!get(changes, "width") && !get(changes, "depth"))
        return;
    Contact *items;
    int n = contacts(plan(), old, &items);
    double edge = cross(old.u, old.d) < 0 ? -1 : 1;
    for (int i = 0; i < n; i++) {
        if (!band(old, items[i]))
            continue;
        if (fabs(items[i].right + old.width * .5) < .3) {
            edge = 1;
            break;
        }
        if (fabs(items[i].left - old.width * .5) < .3)
            edge = -1;
    }
    free(items);
    if (SAME(old.type, "corner") || SAME(old.type, "wall-corner") || SAME(old.type, "end") ||
        SAME(old.type, "shelf-end"))
        edge = 1;
    V center = rounded_point(
        cabinet_xy(old, (num(o, "width") - old.width) * edge * .5, (num(o, "depth") - old.depth) * .5));
    if (!get(changes, "x"))
        setnum(o, "x", center.x);
    if (!get(changes, "y"))
        setnum(o, "y", center.y);
}
static bool same_value(Json *a, Json *b) {
    if (!a || !b || a->kind != b->kind)
        return false;
    if (a->kind == NUMBER)
        return fabs(a->number - b->number) < 1e-6;
    if (a->kind == STRING)
        return SAME(str(a), str(b));
    return a->kind == J_BOOL && a->number == b->number;
}
static bool may_fill(Json *k) {
    return (is(k, "family", "wall") || is(k, "family", "base") || is(k, "family", "tall")) &&
           !is(k, "type", "corner") && !is(k, "type", "wall-corner") && !is(k, "type", "end") &&
           !is(k, "type", "shelf-end") && !is(k, "type", "oven") && !is(k, "type", "fridge") &&
           !is(k, "type", "linen");
}
static Json *type_choices(Cabinet c) {
    Json *choices = node(ARRAY), *types = get(specs(), "types");
    EACH (types, i) {
        Json *k = at(types, i);
        if (c.filler || is(k, "type", "filler"))
            continue;
        if (!is(k, "family", c.family) && !(c.island && is(k, "family", "base")) &&
            !(c.vanity && is(k, "type", "linen")))
            continue;
        setstr(list_row(choices, text(k, "name"), NULL), "id", id(k));
    }
    return choices;
}
static Json *size_choices(Json *sizes, double value, Json *initial, const char *key) {
    Json *rows = node(ARRAY);
    for (int i = 0; i <= count(sizes); i++) {
        double v0 = i == count(sizes) ? value : at(sizes, i)->number;
        char name[64], id0[48];
        plan_length(name, v0, plan());
        snprintf(id0, sizeof id0, "%.10g", v0);
        if (!find_id(rows, id0))
            setstr(list_row(rows, name, NULL), "id", id0);
        if (i == count(sizes))
            setstr(initial, key, id0);
    }
    return rows;
}
static void change_type(Json *o, Json *next, bool keep_size) {
    Json *old = cabinet_type(o), *props = ensure(o, "props", OBJECT);
    if (!old || !next || next == old)
        return;
    Json *defaults = get(old, "defaultProps");
    EACH (defaults, i) {
        Json *d = at(defaults, i);
        if (same_value(d, get(props, d->key)))
            unset(props, d->key);
    }
    defaults = get(next, "defaultProps");
    EACH (defaults, i) {
        Json *d = at(defaults, i);
        if (!get(props, d->key))
            put(props, d->key, copy(d));
    }
    if (!is(next, "type", text(old, "type")))
        unset(props, "face");
    setstr(o, "catalogId", id(next));
    if (keep_size)
        return;
    Json *widths = get(next, "widths");
    bool corner = is(next, "type", "corner") || is(next, "type", "wall-corner") || is(old, "type", "corner") ||
                  is(old, "type", "wall-corner");
    if (corner || !is(old, "family", text(next, "family")) || !count(widths) ||
        num(o, "width") < at(widths, 0)->number || num(o, "width") > at(widths, count(widths) - 1)->number)
        setnum(o, "width", num(next, "width"));
    setnum(o, "depth", num(next, "depth"));
    setnum(o, "height", num(next, "height"));
    setnum(o, "elevation", num(next, "elevation"));
}
static void clear_painted_slot(Json *p, Json *o, const char *slot) {
    char name[768];
    int n = snprintf(name, sizeof name, "%s:%s", id(o), slot);
    if (n >= 0 && n < COUNT(name))
        unset(get(p, "materials"), name);
}
static void set_common_value(Json *p, Json *o, const char *key, Json *value) {
    if (!value)
        return;
    Json *props = ensure(o, "props", OBJECT);
    if (!strncmp(key, "mat.", 4))
        clear_painted_slot(p, o, key + 4);
    bool reset = value->kind == STRING && SAME(str(value), "$default");
    if (value->kind == NUMBER || value->kind == J_BOOL) {
        // Matching the inherited value releases the override for future changes.
        unset(props, key);
        reset = same_value(value, cabinet_setting(p, o, key));
    }
    assign_property(props, key, reset ? NULL : copy(value));
    if (!count(get(props, "mat")))
        unset(props, "mat");
}
static void copy_cabinet_style(Json *p, Json *src) {
    Json *objects = get(p, "objects"), *style = get(src, "props");
    const char *keys[] = {"doorStyle", "drawerStyle", "hardware", "mat.door", "mat.box", "mat.hardware"};
    EACH (objects, i) {
        Json *o = at(objects, i), *kind = cabinet_type(o);
        if (o == src || !kind)
            continue;
        for (int j = 0; j < COUNT(keys); j++) {
            if (!j && (is(kind, "type", "wall-open") || is(kind, "type", "shelf-end")))
                continue;
            Json *value = property(style, keys[j]);
            const char *paint = j >= 3 ? surface_override(p, src, keys[j] + 4) : "";
            Json *setting = *paint ? string_value(paint) : value ? copy(value) : string_value("$default");
            set_common_value(p, o, keys[j], setting);
            drop(setting);
        }
    }
}
static Json *run_members(Json *p, Json *o) {
    Json *result = NULL;
    Kitchen k = counter_runs(p, find_id(get(p, "levels"), text(o, "levelId")));
    for (int i = 0; i < k.n && !result; i++) {
        Counter *t = k.tops + i;
        if (!cabinet_type(t->owner))
            continue;
        EACH (t->members, j)
            if (SAME(str(at(t->members, j)), id(o))) {
                result = copy(t->members);
                break;
            }
    }
    free_kitchen(&k);
    return result;
}
static void apply_cabinet_options(Json *p, Cabinet old, Json *draft) {
    const char *run_keys[] = {"counterThickness", "counterEdge",    "backsplash",
                              "backsplashHeight", "mat.countertop", "mat.backsplash"};
    Json *o = old.owner, *props = get(draft, "props"), *types = get(specs(), "types");
    bool shared = false;
    for (int i = 0; i < COUNT(run_keys); i++)
        if (property(props, run_keys[i]))
            shared = true;
    // Resolve the run while its material and thickness still match.
    Json *members = shared && old.top ? run_members(p, o) : NULL;
    if (get(draft, "catalogId")) {
        change_type(o, get(types, text(draft, "catalogId")), false);
        unset(draft, "catalogId");
    }
    if (get(draft, "_filler") && may_fill(cabinet_type(o))) {
        const char *family = family_of(cabinet_type(o));
        EACH (types, i) {
            Json *k = at(types, i);
            if (is(k, "family", family) &&
                (flag(draft, "_filler") ? is(k, "type", "filler") : flag(k, "standard"))) {
                change_type(o, k, true);
                break;
            }
        }
    }
    const char *sizes[] = {"width", "height"}, *fields[] = {"_width", "_height"};
    for (int i = 0; i < COUNT(fields); i++) {
        if (get(draft, fields[i]) && !get(draft, sizes[i])) {
            double value = strtod(text(draft, fields[i]), NULL);
            if (value >= .25 && value <= 600)
                setnum(draft, sizes[i], value);
        }
        unset(draft, fields[i]);
    }
    if (is(cabinet_type(o), "type", "corner") && get(props, "cornerType") &&
        !is(get(o, "props"), "cornerType", text(props, "cornerType"))) {
        bool blind = is(props, "cornerType", "blind");
        if (!get(draft, "width"))
            setnum(draft, "width", blind ? fmax(42, num(o, "width")) : 36);
        if (!get(draft, "depth"))
            setnum(draft, "depth", blind ? 24 : 36);
    }
    bool uniform = flag(draft, "uniform"), sides = get(draft, "uniform") && !uniform,
         all = flag(draft, "_styleAll");
    unset(draft, "_styleAll");
    unset(draft, "uniform");
    unset(draft, "_filler");
    merge_fields(o, draft);
    Json *own_props = get(o, "props");
    if (get(props, "face") && !count(get(props, "face")))
        unset(own_props, "face");
    if (get(props, "sides")) {
        Json *panels = get(own_props, "sides");
        const char *keys[] = {"left", "right", "back"};
        for (int i = 0; i < COUNT(keys); i++)
            if (is(panels, keys[i], "default"))
                unset(panels, keys[i]);
        if (!count(panels))
            unset(own_props, "sides");
    }
    for (int i = 0; i < COUNT(common_fields); i++) {
        const char *key = common_fields[i].path;
        set_common_value(p, o, key, property(props, key));
    }
    EACH (members, j) {
        Json *other = find_id(get(p, "objects"), str(at(members, j)));
        if (other == o || !cabinet_type(other))
            continue;
        for (int i = 0; i < COUNT(run_keys); i++)
            set_common_value(p, other, run_keys[i], property(props, run_keys[i]));
    }
    drop(members);
    if (uniform)
        unset(get(o, "props"), "overhangSides");
    else if (sides) {
        Json *side = ensure(ensure(o, "props", OBJECT), "overhangSides", OBJECT);
        const char *keys[] = {"left", "right", "back", "front"};
        for (int i = 0; i < COUNT(keys); i++)
            if (!get(side, keys[i]))
                setnum(side, keys[i], cabinet(p, o).overhang);
    }
    if (all)
        copy_cabinet_style(p, o);
    fix_anchor(old, o, draft);
}
static void cabinet_face_action(HWND h, Json *edits, void *context);
bool cabinet_specification(Json *o) {
    Json *p = plan();
    if (!cabinet_type(o))
        return false;
    Cabinet c = cabinet(p, o);
    Json *draft = node(OBJECT), *initial = copy(o), *mats = finish_choices("Use family default", "$default");
    Setting own[] = {
        {L"General", "label", L"Label (blank for automatic)", LABEL},
        {L"General", "width", L"Width", POSITIVE, c.width, .25, 600},
        {L"General", "depth", L"Depth", POSITIVE, c.depth, .25, 600},
        {L"General", "height", L"Height", POSITIVE, c.height, .25, 600},
        {L"General", "elevation", L"Bottom above floor", DISTANCE, c.z, -600, 6000},
        {L"General", "rotation", L"Rotation in degrees", DEGREES},
        {L"General", "mirrored", L"Mirror cabinet", CHECK_BOX},
        {L"General", "x", L"Center X", DISTANCE},
        {L"General", "y", L"Center Y", DISTANCE},
        {L"Front", "props.doors", L"Doors (0 for automatic)", INTEGER, 0, 0, 2},
        {L"Front", "props.hinge", L"Hinge side", CHOICE, 1, 0, 0, "left=Left|right=Right"},
        {L"Front", "props.drawers", L"Drawers", INTEGER, drawers(c), 0, 4},
        {L"Front", "props.openDoors", L"Open doors", CHECK_BOX},
        {L"Front", "props.openDrawers", L"Open drawers", CHECK_BOX},
        {L"Front", "props.swingAngle", L"Door swing in degrees", REAL_VALUE, 90, 0, 180},
        {L"Front", "props.sides.left", L"Left side", CHOICE, 0, 0, 0, CAB_SIDES},
        {L"Front", "props.sides.right", L"Right side", CHOICE, 0, 0, 0, CAB_SIDES},
        {L"Front", "props.sides.back", L"Back", CHOICE, 0, 0, 0, CAB_SIDES},
        {L"Face Items", "_editFace", L"Doors, drawers and sides", ACTION_FIELD, 0, 0, 0, "Edit face items..."},
        {L"Options", "props.flatSides", L"Flat sides", CHECK_BOX},
        {L"Options", "props.noAutoFillers", L"Disable automatic fillers", CHECK_BOX},
        {L"Options", "props.suppressRoomMoldings", L"Stop room molding", CHECK_BOX, !c.wall},
    };
    Setting f[COUNT(own) + COUNT(common_fields) + 24];
    int n = COUNT(own);
    memcpy(f, own, sizeof own);
    if (SAME(c.type, "partition") || SAME(c.type, "shelf"))
        n = 9;
    Json *types = type_choices(c);
    Json *widths = size_choices(get(c.kind, "widths"), c.width, initial, "_width");
    Json *heights = size_choices(get(c.kind, "heights"), c.height, initial, "_height");
    char total[64], label[128];
    plan_length(total, c.height + c.thick, p);
    Json *auto_label = copy(o);
    unset(auto_label, "label");
    cabinet_label(p, auto_label, label);
    drop(auto_label);
    if (count(types) > 1)
        f[n++] = (Setting){L"Cabinet", "catalogId", L"Cabinet type", CHOICE, 0, 0, 0, NULL, types};
    if (may_fill(c.kind))
        f[n++] = (Setting){L"Cabinet", "_filler", L"Filler", CHECK_BOX, c.filler};
    f[n++] = (Setting){L"Cabinet", "_width", L"Standard width", CHOICE, 0, 0, 0, NULL, widths};
    if (count(heights) > 1)
        f[n++] = (Setting){L"Cabinet", "_height", L"Standard height", CHOICE, 0, 0, 0, NULL, heights};
    if (c.top)
        f[n++] = (Setting){L"Cabinet", "_total", L"Height with counter", READ_FIELD, 0, 0, 0, total};
    f[n++] = (Setting){L"Cabinet", "_label", L"Automatic label", READ_FIELD, 0, 0, 0, label};
    if (!SAME(c.type, "partition") && !SAME(c.type, "shelf"))
        f[n++] = (Setting){L"Cabinet", "_styleAll", L"Apply style and finish to all", CHECK_BOX};
    if (SAME(c.type, "corner"))
        f[n++] = (Setting){L"Options",
                           "props.cornerType",
                           L"Corner type",
                           CHOICE,
                           0,
                           0,
                           0,
                           "lazy-susan=Lazy Susan|blind=Blind"};
    if (c.island) {
        f[n++] = (Setting){
            L"Options", "props.fixture", L"Fixture", CHOICE, 0, 0, 0, "none=None|sink=Sink|cooktop=Cooktop"};
        f[n++] = (Setting){L"Options", "props.seating", L"Seating overhang", DISTANCE, 12, 0, 120};
    }
    if (SAME(c.type, "sink") || c.island)
        f[n++] = (Setting){
            L"Options",
            "props.sink",
            L"Sink",
            CHOICE,
            c.island ? 2 : 1,
            0,
            0,
            "single=Single bowl|double=Double bowl|undermount=Undermount|farmhouse=Farmhouse|none=None"};
    if (c.vanity)
        f[n++] = (Setting){L"Options",
                           "props.vanitySink",
                           L"Vanity bowl",
                           CHOICE,
                           0,
                           0,
                           0,
                           "undermount=Undermount|vessel=Vessel|integrated=Integrated|none=None"};
    if (c.vanity || c.island || SAME(c.type, "sink"))
        f[n++] = (Setting){L"Options", "props.faucet", L"Include faucet", CHECK_BOX, 1};
    if (SAME(c.type, "wall-microwave"))
        f[n++] = (Setting){L"Options", "props.microwave", L"Include microwave", CHECK_BOX, 1};
    if (SAME(c.type, "fridge"))
        f[n++] = (Setting){L"Options", "props.panel", L"Panel width", POSITIVE, 1.5, .5, 3};
    if (c.island || c.vanity || SAME(c.family, "base")) {
        f[n++] = (Setting){L"Overhangs", "props.countertop", L"Include countertop", CHECK_BOX, 1};
        f[n++] = (Setting){L"Overhangs", "props.overhangSides.front", L"Front", DISTANCE, c.overhang, 0, 120};
        f[n++] = (Setting){L"Overhangs", "props.overhangSides.back", L"Back", DISTANCE, c.overhang, 0, 120};
        f[n++] = (Setting){L"Overhangs", "props.overhangSides.left", L"Left", DISTANCE, c.overhang, 0, 120};
        f[n++] = (Setting){L"Overhangs", "props.overhangSides.right", L"Right", DISTANCE, c.overhang, 0, 120};
        f[n++] = (Setting){L"Overhangs", "uniform", L"Use uniform overhang", CHECK_BOX,
                           !get(c.props, "overhangSides")};
    }
    char paths[COUNT(common_fields)][80];
    prepare_options(p, o, c.defaults, f + n, paths, mats, initial);
    char choices[COUNT(common_fields)][512];
    for (int i = 0; i < COUNT(common_fields); i++) {
        Setting *q = &f[n + i];
        const char *key = common_fields[i].path;
        if (q->type == CHOICE && q->options && !q->items) {
            snprintf(choices[i], sizeof choices[i], "%s|$default=Use default", q->options);
            q->options = choices[i];
        }
        if (SAME(key, "drawerStyle") && !property(initial, q->path))
            assign_property(initial, q->path, string_value("$default"));
        if (c.top) {
            if (SAME(key, "counterThickness"))
                q->label = L"Thickness (whole run)";
            if (SAME(key, "counterEdge"))
                q->label = L"Edge profile (whole run)";
            if (SAME(key, "backsplash"))
                q->label = L"Backsplash (whole run)";
            if (SAME(key, "backsplashHeight"))
                q->label = L"Splash height (whole run)";
            if (SAME(key, "mat.countertop"))
                q->label = L"Countertop (whole run)";
            if (SAME(key, "mat.backsplash"))
                q->label = L"Backsplash (whole run)";
        }
    }
    n += COUNT(common_fields);
    Inspector ui = {.title = L"Cabinet Specification",
                    .target = draft,
                    .fields = f,
                    .count = n,
                    .defaults = initial,
                    .context = o,
                    .on_edit = cabinet_face_action};
    if (inspect_settings(&ui)) {
        apply_cabinet_options(p, c, draft);
        changed(true);
    }
    drop(widths);
    drop(heights);
    drop(types);
    drop(draft);
    drop(initial);
    release_finish_choices(mats);
    return true;
}

// Derive the rows for automatic fronts from the same bands as the model.
// A double vanity can have several independent columns at different heights.
typedef struct {
    double bottom, top, width;
    int cells;
    const char *kind;
    bool left, doors;
} FaceBand;
static int automatic_bands(CabinetFace *faces, int n, FaceBand bands[MAX_FACE_ROWS]) {
    int used = 0;
    for (int i = 0; i < n; i++) {
        CabinetFace f = faces[i];
        if (f.outside || f.row < 0)
            continue;
        int k = 0;
        while (k < used && (fabs(bands[k].top - f.top) > .005 || fabs(bands[k].bottom - f.bottom) > .005))
            k++;
        if (k == used) {
            if (used >= MAX_FACE_ROWS)
                continue;
            bands[used++] =
                (FaceBand){.bottom = f.bottom, .top = f.top, .kind = f.kind, .left = f.left, .doors = true};
        }
        bands[k].doors &= SAME(f.kind, "door");
        bands[k].width += dist(f.a, f.b);
        bands[k].cells++;
    }
    for (int i = 1; i < used; i++) {
        FaceBand band0 = bands[i];
        int k = i;
        while (k && bands[k - 1].top < band0.top) {
            bands[k] = bands[k - 1];
            k--;
        }
        bands[k] = band0;
    }
    for (int i = 0; i < n; i++) {
        CabinetFace *f = faces + i;
        if (f->row < 0)
            continue;
        for (int k = 0; k < used; k++)
            if (fabs(bands[k].top - f->top) <= .005 && fabs(bands[k].bottom - f->bottom) <= .005) {
                f->row = k;
                break;
            }
    }
    return used;
}
static Json *face_layout(Json *p, Cabinet c, CabinetFace *faces, int n) {
    Json *custom = get(c.props, "face");
    if (count(custom) && custom->kind == ARRAY)
        return copy(custom);
    FaceBand bands[MAX_FACE_ROWS];
    int used = automatic_bands(faces, n, bands);
    Json *rows = node(ARRAY);
    for (int i = 0; i < used; i++) {
        FaceBand a = bands[i];
        if (cross(c.u, c.d) < 0 && (SAME(c.type, "wall-corner") || SAME(c.type, "end") ||
                                    (SAME(c.type, "corner") && !is(c.props, "cornerType", "blind"))))
            a.left = !a.left;
        double h = i + 1 < used ? round((a.top - a.bottom) * 16) / 16 : 0;
        if (a.doors) {
            if (a.cells == doors_for(p, c, a.width)) {
                add_row(rows, "door", h, 1);
                if (a.cells == 1)
                    setstr(at(rows, i), "hinge", a.left ? "left" : "right");
            } else if (a.cells == 2)
                add_row(rows, "double-door", h, 1);
            else {
                add_row(rows, "door", h, 1);
                setnum(at(rows, i), "n", fmax(1, round(a.cells * .5)));
            }
        } else
            add_row(rows, SAME(a.kind, "panel") ? "blank" : a.kind, h, a.cells);
    }
    if (!count(rows))
        add_row(rows, "door", 0, 1);
    return rows;
}
Json *cabinet_rows(Json *p, Json *o) {
    Cabinet c = cabinet(p, o);
    int n;
    CabinetFace *faces = all_cabinet_faces(p, c, &n);
    Json *rows = face_layout(p, c, faces, n);
    free(faces);
    return rows;
}
typedef struct {
    HWND host, list;
    DialogLayout layout;
    Json *draft, *rows;
    Cabinet c;
    int selected, side, n;
    CabinetFace *faces;
    double heights[MAX_FACE_ROWS], span;
    bool filling, editable, custom;
} FaceEditor;
static const char *const cabinet_sides[] = {"front", "back", "left", "right"};
static bool face_door(Json *r) {
    return is(r, "type", "door") || is(r, "type", "double-door") || is(r, "type", "door-left") ||
           is(r, "type", "door-right");
}
static bool face_option(HWND combo, const char *options, const char *current, wchar_t *label) {
    Setting f = {.options = options};
    char value[512];
    wchar_t name[256];
    int sel = -1;
    for (int i = 0; field_choice(&f, i, value, sizeof value, name); i++) {
        if (combo)
            ComboBox_AddString(combo, name);
        if (current && SAME(value, current)) {
            sel = i;
            if (label)
                wcscpy(label, name);
        }
    }
    if (combo)
        ComboBox_SetCurSel(combo, sel >= 0 ? sel : 0);
    return sel >= 0;
}
static void face_name(Json *r, wchar_t label[320]) {
    int n = (int)clamp(number(r, "n", 1), 1, 512);
    wchar_t type[256] = L"Panel";
    face_option(NULL, CAB_FACE_TYPES, text(r, "type"), type);
    if (n == 2 && is(r, "type", "drawer"))
        wcscpy(label, L"Double drawer");
    else if (n == 2 && is(r, "type", "false-drawer"))
        wcscpy(label, L"False double drawer");
    else if (n > 1)
        swprintf(label, 320, L"%d x %ls", n, type);
    else if (is(r, "type", "door") && *text(r, "hinge"))
        wcscpy(label, is(r, "hinge", "left") ? L"Auto left door" : L"Auto right door");
    else
        wcscpy(label, type);
}
static void face_enable(FaceEditor *d) {
    int k = d->selected, n = count(d->rows);
    bool can = d->side == 0 && d->editable && k >= 0 && k < n && n <= MAX_FACE_ROWS;
    Json *r = at(d->rows, k);
    bool divide = can && !is(r, "type", "appliance");
    double cells = clamp(number(r, "n", 1), 1, 6);
    bool enabled[] = {can && n < MAX_FACE_ROWS,
                      can && n > 1,
                      can && k > 0,
                      can && k + 1 < n,
                      divide && cells < 6 && d->c.width / cells > 3,
                      divide && n < MAX_FACE_ROWS && d->heights[k] > 3,
                      can && n > 1,
                      can,
                      !d->side && d->custom};
    for (int i = 0; i < COUNT(enabled); i++)
        EnableWindow(GetDlgItem(d->host, 15 + i), enabled[i]);
    wchar_t label[512] = L"";
    if (can) {
        wchar_t name[320], style[256] = L"Default";
        face_name(r, name);
        face_option(NULL, CAB_DRAWER_STYLES, text(r, "style"), style);
        swprintf(label, COUNT(label), L"%ls    /    %ls%ls", name, style,
                 num(r, "h") <= 0 ? L"    /    Flexible height" : L"");
    }
    SetDlgItemTextW(d->host, 24, label);
    InvalidateRect(GetDlgItem(d->host, 14), NULL, FALSE);
}
static void face_show(FaceEditor *d) {
    d->filling = true;
    HWND h = d->host;
    d->c = cabinet(plan(), d->draft);
    d->custom = count(get(d->c.props, "face")) > 0;
    d->editable = editable_front(d->c);
    d->span = d->c.height - d->c.toe;
    Basin bowls[2];
    if (cabinet_basins(d->c, bowls) && bowls[0].apron)
        d->span = fmax(0, d->span - 9);
    free(d->faces);
    d->faces = all_cabinet_faces(plan(), d->c, &d->n);
    drop(d->rows);
    d->rows = face_layout(plan(), d->c, d->faces, d->n);
    int n = row_heights(d->rows, d->span, d->heights);
    d->selected = (int)clamp(d->selected, 0, n - 1);
    HWND type = GetDlgItem(h, 12);
    ComboBox_ResetContent(type);
    face_option(type, CAB_SIDES, text(get(d->c.props, "sides"), cabinet_sides[d->side]), NULL);
    EnableWindow(type, d->side != 0 && d->editable);
    EnableWindow(GetDlgItem(h, 27), d->side != 0 && d->editable);
    bool show_rows = d->side == 0 && d->editable;
    EnableWindow(d->list, show_rows);
    SetDlgItemTextW(h, 13,
                    !d->editable ? L"Layout follows the cabinet type"
                    : d->side    ? L"Side finish"
                    : d->custom  ? L"Vertical layout (custom)"
                                 : L"Vertical layout (automatic)");
    SendMessageW(d->list, WM_SETREDRAW, FALSE, 0);
    ListBox_ResetContent(d->list);
    if (show_rows)
        for (int i = 0; i < n; i++) {
            Json *r = at(d->rows, i);
            char length0[64];
            plan_length(length0, d->heights[i], plan());
            wchar_t label[520], name[320], size[96];
            wide(size, COUNT(size), length0);
            face_name(r, name);
            swprintf(label, COUNT(label), L"%d.   %ls     %ls%ls", i + 1, name, size,
                     num(r, "h") > 0 ? L"" : L"   *");
            ListBox_AddString(d->list, label);
        }
    if (show_rows)
        ListBox_SetCurSel(d->list, d->selected);
    SendMessageW(d->list, WM_SETREDRAW, TRUE, 0);
    InvalidateRect(d->list, NULL, TRUE);
    SetDlgItemTextW(h, 25,
                    !d->editable
                        ? L"This cabinet follows its shape. Set doors and drawers in Cabinet Specification."
                    : count(d->rows) > MAX_FACE_ROWS
                        ? L"This front exceeds 32 rows. Choose Use Automatic to replace this layout."
                    : d->side ? L"Match front repeats the layout on this side. Auto paneled adds a panel only "
                                L"when the side is exposed."
                              : L"Double-click a row or a face to edit it. Rows marked * share the remaining "
                                L"height. Deleting a door leaves an opening.");
    face_enable(d);
    d->filling = false;
}
static void flexible_last(Json *rows, int keep) {
    int n = count(rows);
    if (n < 2)
        return;
    EACH (rows, i)
        if (num(at(rows, i), "h") <= 0)
            return;
    unset(at(rows, keep == n - 1 ? n - 2 : n - 1), "h");
}
static void front_row_controls(HWND h, Json *edits, void *context) {
    Json *r = context, *value = get(edits, "type") ? edits : r;
    bool door = face_door(value), drawer = is(value, "type", "drawer") || is(value, "type", "false-drawer");
    enable_inspector_field(h, "style", door || drawer);
    enable_inspector_field(h, "hinge", is(value, "type", "door") && number(edits, "n", number(r, "n", 1)) == 1);
    if (drawer && is(get(edits, "style") ? edits : r, "style", "glass")) {
        setstr(edits, "style", "auto");
        refresh_inspector_field(h, "style");
    }
}
static bool front_row(FaceEditor *d) {
    int k = d->selected;
    Json *r = at(d->rows, k);
    if (!r)
        return false;
    const Setting f[] = {
        {L"Face item", "type", L"Item type", CHOICE, 0, 0, 0, CAB_FACE_TYPES},
        {L"Face item", "h", L"Height (0 to fill)", DISTANCE, 0, 0, fmax(1, d->span)},
        {L"Face item", "n", L"Items across", INTEGER, 1, 1, fmax(6, face_cells(d->c, r))},
        {L"Face item", "hinge", L"Hinge (single door)", CHOICE, 0, 0, 0,
         "auto=Automatic|left=Left|right=Right"},
        {L"Face item", "style", L"Front style", CHOICE, 0, 0, 0, "auto=Use cabinet style|" CAB_DRAWER_STYLES}};
    Inspector ui = {L"Cabinet Face Item", r, f, COUNT(f), d->host, .context = r, .on_edit = front_row_controls};
    double old = num(r, "h");
    uint64_t stamp = json_stamp(0, d->rows);
    if (!inspect_settings(&ui))
        return false;
    if (!is(r, "type", "door") || num(r, "n") > 1 || is(r, "hinge", "auto"))
        unset(r, "hinge");
    if ((!face_door(r) && !is(r, "type", "drawer") && !is(r, "type", "false-drawer")) || is(r, "style", "auto"))
        unset(r, "style");
    if (num(r, "n") <= 1)
        unset(r, "n");
    if (num(r, "h") <= 0)
        unset(r, "h");
    else if (num(r, "h") != old)
        flexible_last(d->rows, k);
    return stamp != json_stamp(0, d->rows);
}
static void insert_face_row(Json *rows, int at0, Json *item) {
    int n = count(rows);
    push(rows, item);
    if (at0 < n)
        memmove(rows->child + at0 + 1, rows->child + at0, (n - at0) * sizeof(Json *));
    rows->child[at0] = item;
}
static void face_action(FaceEditor *d, int cmd) {
    if (!IsWindowEnabled(GetDlgItem(d->host, cmd)))
        return;
    Json *rows = d->rows, *props = get(d->draft, "props");
    int k = d->selected, n = count(rows);
    Json *r = at(rows, k);
    if (!r || d->side || !d->editable)
        return;
    switch (cmd) {
    case 15: {
        Json *item = node(OBJECT);
        setstr(item, "type", "drawer");
        setnum(item, "h", 6);
        insert_face_row(rows, k + 1, item);
        flexible_last(rows, -1);
        d->selected++;
        break;
    }
    case 16:
        if (face_door(r)) {
            setstr(r, "type", "opening");
            unset(r, "hinge");
            unset(r, "style");
        } else {
            remove_at(rows, k);
            d->selected = k > 0 ? k - 1 : 0;
        }
        break;
    case 17:
    case 18: {
        int dst = k + (cmd == 17 ? -1 : 1);
        if (!at(rows, dst))
            return;
        rows->child[k] = rows->child[dst];
        rows->child[dst] = r;
        d->selected = dst;
        break;
    }
    case 19:
        setnum(r, "n", clamp(number(r, "n", 1) + 1, 2, 6));
        unset(r, "hinge");
        break;
    case 20: {
        Json *item = copy(r);
        double full = d->heights[k], half = round(full * 8) / 16;
        if (num(r, "h") > 0)
            setnum(item, "h", full - half);
        setnum(r, "h", half);
        insert_face_row(rows, k + 1, item);
        break;
    }
    case 21:
        for (int i = 0; i < n; i++) {
            if (i == n - 1)
                unset(at(rows, i), "h");
            else
                setnum(at(rows, i), "h", round(d->span * 16 / n) / 16);
        }
        break;
    case 22:
        if (!front_row(d))
            return;
        break;
    case 23:
        unset(props, "face");
        d->selected = 0;
        face_show(d);
        return;
    default:
        return;
    }
    put(ensure(d->draft, "props", OBJECT), "face", rows);
    d->rows = NULL;
    face_show(d);
}
static void face_select(FaceEditor *d, int k) {
    if (k < 0 || k >= count(d->rows) || k >= MAX_FACE_ROWS || d->side || !d->editable)
        return;
    d->selected = k;
    ListBox_SetCurSel(d->list, k);
    face_enable(d);
}
static void face_finish(FaceEditor *d) {
    int sel = ComboBox_GetCurSel(GetDlgItem(d->host, 12));
    if (!d->side || !d->editable || sel < 0)
        return;
    Setting f = {.options = CAB_SIDES};
    wchar_t label[256];
    char value[512];
    if (!field_choice(&f, sel, value, sizeof value, label))
        return;
    Json *props = ensure(d->draft, "props", OBJECT), *sides = ensure(props, "sides", OBJECT);
    if (!sel)
        unset(sides, cabinet_sides[d->side]);
    else
        setstr(sides, cabinet_sides[d->side], value);
    if (!count(sides))
        unset(props, "sides");
    face_show(d);
}
static void outline_face(HDC dc, RECT r, COLORREF line, COLORREF fill) {
    if (r.right <= r.left || r.bottom <= r.top)
        return;
    SetDCPenColor(dc, line);
    SetDCBrushColor(dc, fill);
    Rectangle(dc, r.left, r.top, r.right, r.bottom);
}
static int draw_front(FaceEditor *d, RECT box, HDC dc, POINT click) {
    Cabinet c = d->c;
    bool flank = d->side >= 2;
    double width = flank ? c.depth - c.seat : c.width;
    double scale = fmin((box.right - box.left - 24.) / width, (box.bottom - box.top - 24.) / c.height);
    if (scale <= 0 || !isfinite(scale))
        return -1;
    double x = (box.right + box.left - width * scale) * .5, y = (box.bottom + box.top + c.height * scale) * .5;
    RECT base = {(LONG)round(x), (LONG)round(y - c.height * scale), (LONG)round(x + width * scale),
                 (LONG)round(y)};
    int saved = 0;
    if (dc) {
        saved = SaveDC(dc);
        theme_fill(dc, &box, ui_palette.raised);
        SelectObject(dc, GetStockObject(DC_BRUSH));
        SelectObject(dc, GetStockObject(DC_PEN));
        outline_face(dc, base, ui_palette.muted, ui_palette.field);
        if (c.toe > 0) {
            RECT toe = base;
            toe.top = (LONG)round(y - c.toe * scale);
            outline_face(dc, toe, ui_palette.muted, ui_palette.border);
        }
    }
    V start = cabinet_xy(c, d->side == 1 || d->side == 3 ? c.width * .5 : -c.width * .5,
                         d->side == 0 || d->side == 3 ? c.depth * .5 : -c.depth * .5 + c.seat);
    V u = flank ? c.d : c.u;
    if (d->side == 1 || d->side == 3)
        u = mul(u, -1);
    for (int i = 0; i < d->n; i++) {
        CabinetFace f = d->faces[i];
        if (f.outside != (d->side != 0) || dot(unit(sub(f.b, f.a)), u) < .999)
            continue;
        RECT r = {(LONG)round(x + dot(sub(f.a, start), u) * scale), (LONG)round(y - f.top * scale),
                  (LONG)round(x + dot(sub(f.b, start), u) * scale), (LONG)round(y - f.bottom * scale)};
        if (!dc) {
            if (PtInRect(&r, click))
                return f.row;
            continue;
        }
        int pad = (int)fmax(1, round(.2 * scale));
        if (r.right - r.left > 2 * pad + 1 && r.bottom - r.top > 2 * pad + 1)
            InflateRect(&r, -pad, -pad);
        bool chosen = !d->side && d->editable && d->selected == f.row;
        COLORREF ink = chosen ? ui_palette.accent : ui_palette.muted;
        bool open = SAME(f.kind, "opening"), glass = SAME(f.style, "glass");
        COLORREF fill = open    ? ui_palette.field
                        : glass ? blend_color(ui_palette.field, ui_palette.accent, .20)
                                : ui_palette.chrome;
        if (SAME(f.kind, "appliance"))
            fill = ui_palette.border;
        if (chosen)
            fill = blend_color(fill, ui_palette.accent, .23);
        outline_face(dc, r, ink, fill);
        int cx = (r.left + r.right) / 2, cy = (r.top + r.bottom) / 2;
        if (!open && (SAME(f.style, "shaker") || SAME(f.style, "raised") || glass)) {
            int inset = (int)round(fmin(2 * scale, .18 * fmin(r.right - r.left, r.bottom - r.top)));
            RECT panel0 = r;
            InflateRect(&panel0, -inset, -inset);
            outline_face(dc, panel0, blend_color(fill, ink, .50), fill);
        }
        SetDCPenColor(dc, ink);
        if (SAME(f.kind, "door")) {
            int hinge = f.left ? r.left + 1 : r.right - 2, other = f.left ? r.right - 2 : r.left + 1;
            POINT points[3] = {{other, r.top + 1}, {hinge, cy}, {other, r.bottom - 2}};
            Polyline(dc, points, COUNT(points));
        } else if (SAME(f.kind, "drawer")) {
            int reach = (int)fmin(4 * scale, (r.right - r.left) * .2);
            RECT pull = {cx - reach, cy - 1, cx + reach, cy + 2};
            theme_fill(dc, &pull, ink);
        }
    }
    if (dc)
        RestoreDC(dc, saved);
    return -1;
}
static LRESULT CALLBACK face_input(HWND child, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR ref, DWORD_PTR data) {
    FaceEditor *d = (FaceEditor *)data;
    if (ref == 10 && msg == WM_KEYDOWN && wp == VK_DELETE) {
        face_action(d, 16);
        return 0;
    }
    if (ref == 14 && !d->side && d->editable && (msg == WM_LBUTTONDOWN || msg == WM_LBUTTONDBLCLK)) {
        RECT box;
        GetClientRect(child, &box);
        int k = draw_front(d, box, NULL, (POINT){GET_X_LPARAM(lp), GET_Y_LPARAM(lp)});
        if (k >= 0) {
            face_select(d, k);
            SetFocus(d->list);
            if (msg == WM_LBUTTONDBLCLK)
                face_action(d, 22);
        }
        return 0;
    }
    return DefSubclassProc(child, msg, wp, lp);
}
static INT_PTR CALLBACK face_proc(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    FaceEditor *d = (FaceEditor *)GetWindowLongPtrW(h, DWLP_USER);
    if (msg == WM_INITDIALOG) {
        static const DialogAnchor anchors[] = {{10, GROW_Y},
                                               {14, GROW_X | GROW_Y},
                                               {15, MOVE_Y},
                                               {16, MOVE_Y},
                                               {17, MOVE_Y},
                                               {18, MOVE_Y},
                                               {19, MOVE_Y},
                                               {20, MOVE_Y},
                                               {21, MOVE_Y},
                                               {22, MOVE_Y},
                                               {23, MOVE_Y},
                                               {24, MOVE_Y},
                                               {25, GROW_X | MOVE_Y},
                                               {IDOK, MOVE_X | MOVE_Y},
                                               {IDCANCEL, MOVE_X | MOVE_Y}};
        d = (FaceEditor *)lp;
        d->host = h;
        d->list = GetDlgItem(h, 10);
        SetWindowLongPtrW(h, DWLP_USER, lp);
        init_dialog_layout(h, &d->layout, anchors, COUNT(anchors));
        const wchar_t *titles[] = {L"Front", L"Back", L"Left", L"Right"};
        for (int i = 0; i < COUNT(titles); i++)
            ComboBox_AddString(GetDlgItem(h, 11), titles[i]);
        ComboBox_SetCurSel(GetDlgItem(h, 11), 0);
        SetWindowSubclass(d->list, face_input, 10, (DWORD_PTR)d);
        SetWindowSubclass(GetDlgItem(h, 14), face_input, 14, (DWORD_PTR)d);
        face_show(d);
        return TRUE;
    }
    if (!d)
        return FALSE;
    if (size_dialog(h, &d->layout, msg, wp, lp))
        return TRUE;
    if (msg == WM_DRAWITEM && wp == 14) {
        DRAWITEMSTRUCT *item = (DRAWITEMSTRUCT *)lp;
        draw_front(d, item->rcItem, item->hDC, (POINT){0});
        return TRUE;
    }
    if (msg != WM_COMMAND || d->filling)
        return FALSE;
    int cmd = LOWORD(wp), event = HIWORD(wp);
    if (cmd == IDOK || cmd == IDCANCEL)
        EndDialog(h, cmd);
    else if (cmd == 10 && (event == LBN_SELCHANGE || event == LBN_DBLCLK)) {
        face_select(d, ListBox_GetCurSel(d->list));
        if (event == LBN_DBLCLK)
            face_action(d, 22);
    } else if (cmd == 11 && event == CBN_SELCHANGE) {
        int i = ComboBox_GetCurSel(GetDlgItem(h, 11));
        if (i >= 0 && i < COUNT(cabinet_sides)) {
            d->side = i;
            face_show(d);
        }
    } else if (cmd == 12 && event == CBN_SELCHANGE)
        face_finish(d);
    else if (cmd >= 15 && cmd <= 23 && event == BN_CLICKED)
        face_action(d, cmd);
    else
        return FALSE;
    return TRUE;
}
static bool edit_faces(HWND owner, Json *draft) {
    FaceEditor d = {.draft = draft};
    uint64_t stamp = json_stamp(0, get(draft, "props"));
    bool ok = native_dialog(app.instance, MAKEINTRESOURCEW(224), owner, face_proc, (LPARAM)&d) == IDOK;
    free(d.faces);
    drop(d.rows);
    return ok && stamp != json_stamp(0, get(draft, "props"));
}
static void front_editor(Json *o) {
    if (!cabinet_has_fronts(o) || item_locked(o)) {
        notice(L"Select an unlocked cabinet with a front first.");
        return;
    }
    Json *draft = copy(o);
    if (edit_faces(app.main, draft)) {
        put(o, "props", copy(get(draft, "props")));
        changed(true);
    }
    drop(draft);
}
static void cabinet_face_action(HWND h, Json *edits, void *context) {
    if (!flag(edits, "_editFace"))
        return;
    Json *o = context, *draft = copy(o);
    if (get(edits, "catalogId"))
        change_type(draft, get(get(specs(), "types"), text(edits, "catalogId")), false);
    EACH (edits, i) {
        Json *v0 = at(edits, i);
        if (*v0->key != '_' && !SAME(v0->key, "catalogId"))
            assign_property(draft, v0->key, copy(v0));
    }
    if (get(edits, "_width") && !get(edits, "width"))
        setnum(draft, "width", strtod(text(edits, "_width"), NULL));
    if (get(edits, "_height") && !get(edits, "height"))
        setnum(draft, "height", strtod(text(edits, "_height"), NULL));
    Json *before = copy(get(draft, "props"));
    if (edit_faces(h, draft)) {
        Json *props = get(draft, "props"), *face = get(props, "face"), *sides = get(props, "sides");
        if (json_stamp(0, get(before, "face")) != json_stamp(0, face))
            put(edits, "props.face", face ? copy(face) : node(ARRAY));
        for (int i = 1; i < COUNT(cabinet_sides); i++) {
            const char *side = cabinet_sides[i];
            if (!SAME(text(get(before, "sides"), side), text(sides, side))) {
                char key[32];
                snprintf(key, sizeof key, "props.sides.%s", side);
                setstr(edits, key, *text(sides, side) ? text(sides, side) : "default");
                refresh_inspector_field(h, key);
            }
        }
    }
    drop(before);
    drop(draft);
}
static int cabinet_order(const void *a, const void *b) {
    Json *x = *(Json *const *)a, *y = *(Json *const *)b;
    const char *l = text(x, "code"), *r = text(y, "code");
    while (*l && *r) {
        if (*l >= '0' && *l <= '9' && *r >= '0' && *r <= '9') {
            char *end1, *end2;
            double x0 = strtod(l, &end1), y0 = strtod(r, &end2);
            if (x0 != y0)
                return x0 < y0 ? -1 : 1;
            l = end1;
            r = end2;
        } else if (*l != *r)
            return (unsigned char)*l - (unsigned char)*r;
        else {
            l++;
            r++;
        }
    }
    return *l || *r ? *l - *r : _stricmp(text(x, "type"), text(y, "type"));
}
Json *cabinet_schedule(Json *p, const char *level) {
    Json *rows = node(ARRAY), *list = get(p, "objects");
    EACH (list, i) {
        Json *o = at(list, i);
        if (!cabinet_type(o) || (level && !is(o, "levelId", level)))
            continue;
        Cabinet c = cabinet(p, o);
        char label[128], size[256], width[64], height[64], depth[64], name[512], hint[512];
        cabinet_label(p, o, label);
        const char *type = text(c.kind, "typeLabel"),
                   *style = SAME(c.type, "fridge") ? "Panels"
                            : c.filler || SAME(c.type, "shelf") || SAME(c.type, "partition")
                                ? ""
                                : str(cabinet_setting(p, o, "doorStyle"));
        const char *material0 =
            cabinet_material(p, o, SAME(c.type, "shelf") || SAME(c.type, "partition") ? "box" : "door");
        const char *finish = text(material_def(app.lib, p, material0), "name");
        if (!*finish)
            finish = material0;
        char door_label[96];
        snprintf(door_label, sizeof door_label, "%s",
                 !*style                 ? "-"
                 : SAME(style, "raised") ? "Raised panel"
                                         : style);
        if (door_label[0] >= 'a' && door_label[0] <= 'z')
            door_label[0] += 'A' - 'a';
        style = door_label;
        plan_length(width, c.width, p);
        plan_length(depth, c.depth, p);
        plan_length(height, c.height, p);
        snprintf(size, sizeof size, "%s × %s × %s", width, depth, height);
        Json *row = NULL;
        EACH (rows, j) {
            Json *r = at(rows, j);
            if (is(r, "code", label) && is(r, "size", size) && is(r, "door", style) && is(r, "type", type) &&
                is(r, "finish", finish)) {
                row = r;
                break;
            }
        }
        if (!row) {
            snprintf(hint, sizeof hint, "%s   %s   %s", size, style, finish);
            row = list_row(rows, "", hint);
            setstr(row, "code", label);
            setstr(row, "type", type);
            setstr(row, "size", size);
            setstr(row, "door", style);
            setstr(row, "finish", finish);
            setstr(row, "id", id(o));
        }
        setnum(row, "qty", num(row, "qty") + 1);
        snprintf(name, sizeof name, "%.0f    %s   %s", num(row, "qty"), label, type);
        setstr(row, "label", name);
    }
    if (count(rows) > 1)
        qsort(rows->child, (size_t)count(rows), sizeof *rows->child, cabinet_order);
    return rows;
}

bool cabinet_command(int cmd) {
    if (cmd < CAB_DEFAULTS || cmd > CAB_RESET)
        return false;
    if (cmd >= CAB_BASE && cmd <= CAB_PARTITION) {
        static const char *const items[] = {
            "cab-base",        "cab-wall",        "cab-pantry",      "cab-island", "cab-vanity",
            "cab-filler-base", "cab-filler-wall", "cab-filler-tall", "cab-shelf",  "cab-partition"};
        app.item = item_by_id(items[cmd - CAB_BASE]);
        start_variant(PLACE, cmd, NULL);
        return true;
    }
    switch (cmd) {
    case CAB_DEFAULTS:
        family_defaults();
        break;
    case CAB_LIBRARY:
        panel_reveal(P_BROWSER, "core/Architectural/Cabinets");
        break;
    case CAB_SCHEDULE:
        object_report("cabinet-schedule");
        break;
    case COUNTER_DRAW:
    case COUNTER_HOLE:
    case SPLASH_DRAW:
        start_variant(camera_placement(PLACE) ? SELECT_TOOL
                      : cmd == SPLASH_DRAW    ? LINE_TOOL
                                              : RECT_TOOL,
                      cmd, NULL);
        break;
    case CAB_GENERATE:
        if (counter_from_selection())
            changed(true);
        else
            notice(L"Select a cabinet with an automatic countertop.");
        break;
    case CAB_FRONTS:
        front_editor(app.sel);
        break;
    case CAB_SET_DEFAULT:
        if (selection_count() == 1 && set_cabinet_defaults(plan(), app.sel))
            changed(true);
        else
            notice(L"Select a standard base, wall or full height cabinet.");
        break;
    default: {
        int updated = 0;
        for (int i = 0; i < selection_count(); i++) {
            Json *o = selected_at(i);
            if (!cabinet_type(o) || item_locked(o) || (cmd != CAB_RESET && !cabinet_has_fronts(o)))
                return true;
        }
        for (int i = 0; i < selection_count(); i++) {
            Json *o = selected_at(i);
            if (cmd == CAB_RESET) {
                Json *k = cabinet_type(o);
                for (int j = 0; j < COUNT(common_fields); j++) {
                    const char *key = common_fields[j].path;
                    if (!strncmp(key, "mat.", 4)) {
                        char name[768];
                        snprintf(name, sizeof name, "%s:%s", id(o), key + 4);
                        unset(get(plan(), "materials"), name);
                    }
                }
                unset(o, "props");
                if (get(k, "defaultProps"))
                    put(o, "props", copy(get(k, "defaultProps")));
                cabinet_size(plan(), o);
            } else {
                const char *key = cmd <= CAB_CLOSE_DOORS ? "openDoors" : "openDrawers";
                bool opening = cmd == CAB_OPEN_DOORS || cmd == CAB_OPEN_DRAWERS;
                if (flag(get(o, "props"), key) == opening)
                    continue;
                if (opening)
                    setbool(ensure(o, "props", OBJECT), key, true);
                else
                    unset(get(o, "props"), key);
            }
            updated++;
        }
        if (updated)
            changed(true);
        break;
    }
    }
    return true;
}
bool cabinet_draw(V a, V b) {
    return custom_counter_draw(a, b);
}
