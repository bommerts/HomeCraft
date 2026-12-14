#include "desktop.h"

/* A run is an ordered list of visible wall faces. Neighbouring ends share a miter.
   Separate runs retain square ends at casings, cabinets and untrimmed walls. */
typedef struct {
    V a, b, n;
} Piece;
typedef struct {
    Piece *piece;
    int count, capacity;
    Range1 *gap;
    int ng, cap;
    double length;
} Runs;
typedef struct {
    V outline[64];
    int n;
    double bottom, top, z;
    Json *profile;
} Section;
static const char *const types[] = {"base", "chair", "crown"};
static const char *const slots[] = {"base-molding", "chair-rail", "crown-molding"};
static const char *const names[] = {"Base Molding", "Chair Rail", "Crown Molding"};
static int kind_index(Json *item) {
    return is(item, "type", "crown") ? 2 : is(item, "type", "chair") ? 1 : 0;
}
static Json *trim_data(Library lib) {
    return get(lib.data, "trim");
}
static Json *profile_by_id(Library lib, const char *key) {
    return find_id(get(trim_data(lib), "profiles"), key);
}
static Json *preferences(Library lib, Json *p) {
    Json *d = copy(get(trim_data(lib), "defaults"));
    if (!d)
        d = node(OBJECT);
    merge_fields(d, get(settings(p), "moldings"));
    return d;
}
static Json *profile_item(Json *pr, int kind, double height, double offset) {
    Json *o = node(OBJECT);
    setstr(o, "profile", id(pr));
    setstr(o, "type", types[kind]);
    setnum(o, "height", height > 0 ? height : num(pr, "size"));
    setnum(o, "vOffset", offset);
    return o;
}
static Json *valid_moldings(Library lib, Json *p, Json *items) {
    Json *out = node(ARRAY);
    const char *fallback[] = {"base-colonial", "chair-rail", "crown-classic"};
    double chair = number(get(settings(p), "moldings"), "chairRailHeight", 34);
    EACH (items, i) {
        Json *item = at(items, i);
        if (item->kind != OBJECT)
            continue;
        int k = kind_index(item);
        Json *pr = profile_by_id(lib, text(item, "profile"));
        if (!pr)
            pr = profile_by_id(lib, fallback[k]);
        if (!pr)
            continue;
        Json *row = profile_item(pr, k, num(item, "height"), number(item, "vOffset", k == 1 ? chair : 0));
        if (num(item, "width") > 0)
            setnum(row, "width", num(item, "width"));
        if (num(item, "hOffset") != 0)
            setnum(row, "hOffset", num(item, "hOffset"));
        push(out, row);
    }
    return out;
}
static Json *type_moldings(Library lib, Json *p, Json *room) {
    const char *key = text(room, "type");
    if (!*key)
        key = "unspecified";
    Json *type = find_id(get(lib.data, "rooms"), key), *edit = get(get(p, "roomTypeEdits"), key);
    if (!type && *text(edit, "from"))
        type = find_id(get(lib.data, "rooms"), text(edit, "from"));
    Json *custom = get(edit, "moldings");
    if (custom && custom->kind == ARRAY)
        return valid_moldings(lib, p, custom);
    const char *kind = room_kind(lib, p, room), *trim = text(edit, "trim");
    if (!*trim)
        trim = text(type, "trim");
    if (SAME(kind, "exterior"))
        trim = "none";
    else if (SAME(kind, "open-below"))
        trim = "crown-only";
    else if (!type || !is(type, "kind", kind)) {
        if (!SAME(kind, "interior"))
            trim = "none";
        else if (!*trim || SAME(trim, "none"))
            trim = "standard";
    } else if (!*trim)
        trim = SAME(kind, "interior") ? "standard" : "none";
    bool formal = SAME(trim, "formal"), standard = SAME(trim, "standard"),
         dining = option(edit, "chairRail", flag(type, "chairRail"));
    Json *d = preferences(lib, p), *out = node(ARRAY);
    bool active[] = {formal || standard || SAME(trim, "utility"),
                     formal && (is(d, "chairRailIn", "formal") || (is(d, "chairRailIn", "dining") && dining)),
                     ((formal || SAME(trim, "crown-only")) && !is(d, "crownIn", "none")) ||
                         (standard && is(d, "crownIn", "all"))};
    const char *keys[] = {"baseProfile", "chairRailProfile", "crownProfile"};
    for (int k = 0; k < 3; k++) {
        if (!active[k])
            continue;
        Json *pr = profile_by_id(lib, text(d, keys[k]));
        if (!pr)
            continue;
        double h = k == 1 ? num(pr, "size") : num(d, k == 2 ? "crownHeight" : "baseHeight");
        Json *item = profile_item(pr, k, h, k == 1 ? num(d, "chairRailHeight") : 0);
        if (!k && num(d, "baseWidth") > 0)
            setnum(item, "width", num(d, "baseWidth"));
        push(out, item);
    }
    drop(d);
    return out;
}
Json *room_moldings(Library lib, Json *p, Json *room) {
    Json *own = get(room, "moldingList");
    if (own && own->kind == ARRAY)
        return valid_moldings(lib, p, own);
    if (flag(room, "foundationAuto") && is(room, "name", "Garage Slab") && !get(room, "moldings"))
        return node(ARRAY);
    Json *defaults = type_moldings(lib, p, room), *old = get(room, "moldings");
    if (!old || old->kind != OBJECT)
        return defaults;
    const char *legacy[] = {"base", "chairRail", "crown"};
    Json *out = node(ARRAY);
    for (int k = 0; k < 3; k++) {
        Json *spec = get(old, legacy[k]);
        if (!spec) {
            EACH (defaults, i)
                if (kind_index(at(defaults, i)) == k)
                    push(out, copy(at(defaults, i)));
            continue;
        }
        Json *pr = profile_by_id(lib, text(spec, "profile"));
        if (!pr)
            continue;
        double h = num(spec, "height");
        if (k == 1 && h == 0)
            h = number(get(settings(p), "moldings"), "chairRailHeight", 34);
        push(out, profile_item(pr, k, k == 1 ? num(pr, "size") : h, k == 1 ? h : 0));
    }
    drop(defaults);
    return out;
}
void migrate_molding_lists(Json *p) {
    Json *rooms = get(p, "roomTags"), *lines = get(p, "moldingPolylines");
    EACH (rooms, i) {
        Json *tag = at(rooms, i);
        if (get(tag, "moldings") && !get(tag, "moldingList"))
            put(tag, "moldingList", room_moldings(app.lib, p, tag));
        unset(tag, "moldings");
    }
    EACH (lines, i) {
        Json *o = at(lines, i);
        if (get(o, "items"))
            put(o, "items", valid_moldings(app.lib, p, get(o, "items")));
    }
}
static bool trim_wall(Json *w) {
    return w && !is(w, "kind", "divider") && !is(w, "kind", "railing") && !is(w, "kind", "deck-railing") &&
           !is(w, "kind", "slab-footing");
}
static void add_piece(Runs *r, V a, V b, V n) {
    double len = dist(a, b);
    if (len < .001 || r->count >= 65536)
        return;
    if (r->count >= r->capacity) {
        r->capacity = r->capacity ? 2 * r->capacity : 16;
        r->piece = resize(r->piece, (size_t)r->capacity * sizeof(Piece));
    }
    r->piece[r->count++] = (Piece){a, b, n};
    r->length += len;
}
static void gap(Runs *r, double a, double b, double len) {
    a = fmax(0, a);
    b = fmin(len, b);
    if (b <= a || r->ng >= 65536)
        return;
    if (r->ng >= r->cap) {
        r->cap = r->cap ? 2 * r->cap : 8;
        r->gap = resize(r->gap, (size_t)r->cap * sizeof(Range1));
    }
    r->gap[r->ng++] = (Range1){a, b};
}
static int gap_order(const void *a, const void *b) {
    double d = ((const Range1 *)a)->lo - ((const Range1 *)b)->lo;
    return (d > 0) - (d < 0);
}
static bool blocks_trim(Scene *s, Json *o) {
    Json *props = get(o, "props");
    if (get(props, "suppressRoomMoldings"))
        return flag(props, "suppressRoomMoldings");
    Json *def = definition(s->lib, o);
    const char *c = text(def, "category");
    if (_strnicmp(c, "cabinets", 8) || strstr(c, "Wall") || strstr(c, "Upper"))
        return false;
    return strstr(c, "Base") || strstr(c, "Full") || strstr(c, "Tall") || strstr(c, "Pantry") ||
           strstr(c, "Vanit") || strstr(c, "Bath") || strstr(c, "Island") || strstr(c, "Utility");
}
static void wall_piece(Scene *s, Runs *r, V a, V b, Stretch e, double bottom, double top, bool end) {
    Json *w = e.wall;
    double len = dist(a, b), s0 = dist(pt(w, "a"), e.a), s1 = dist(pt(w, "a"), e.b);
    if (len < .75 || !trim_wall(w) || fmin(wall_top(w, s0), wall_top(w, s1)) < top - .01)
        return;
    V u = unit(sub(b, a)), n = perp(u);
    r->ng = 0;
    if (!end) {
        Json *ops = get(s->plan, "openings");
        EACH (ops, i) {
            Json *o = at(ops, i);
            if (!is(o, "wallId", id(w)))
                continue;
            double off = num(o, "offset"), sill = num(o, "sill");
            if (off < s0 - .5 || off > s1 + .5)
                continue;
            Json *case0 = get(o, "casing");
            double casing = option(case0, "interior", true) && !is(case0, "style", "none")
                                ? number(case0, "width", 3.5)
                                : 0;
            if (sill + num(o, "height") + casing <= bottom + .000001 ||
                (is(o, "kind", "window") ? sill - casing : 0) >= top - .000001)
                continue;
            double x = dot(sub(along(w, off), a), u), h = num(o, "width") * .5 + casing;
            gap(r, x - h, x + h, len);
        }
        Json *objects = get(s->plan, "objects");
        EACH (objects, i) {
            Json *o = at(objects, i);
            double elev = num(o, "elevation");
            if (!is(o, "levelId", id(s->level)) || elev >= top - .000001 ||
                elev + num(o, "height") <= bottom + .000001 || !blocks_trim(s, o))
                continue;
            V q[4];
            footprint(xy(o), num(o, "rotation"), num(o, "width"), num(o, "depth"), q);
            Bounds local = {0};
            for (int j = 0; j < 4; j++)
                include(&local, v(dot(sub(q[j], a), u), dot(sub(q[j], a), n)));
            if (local.lo.y <= 3 && local.hi.y >= .5)
                gap(r, local.lo.x, local.hi.x, len);
        }
    }
    if (r->ng > 1)
        qsort(r->gap, (size_t)r->ng, sizeof(Range1), gap_order);
    double from = 0;
    for (int i = 0; i <= r->ng; i++) {
        double to = i == r->ng ? len : r->gap[i].lo;
        if (to - from >= .75)
            add_piece(r, add(a, mul(u, from)), add(a, mul(u, to)), n);
        if (i < r->ng)
            from = fmax(from, r->gap[i].hi);
    }
}
static void release_runs(Runs *runs) {
    free(runs->piece);
    free(runs->gap);
}

static bool joined(const Faces *f, int except, V p) {
    for (int k = 0; k < f->edges; k++)
        if (k != except) {
            Stretch other = f->edge[k];
            if (dist(p, other.a) < .05 || dist(p, other.b) < .05)
                return true;
        }
    return false;
}
/* Offset the two faces independently at a T in a free-standing partition. */
static V inner_end(const Faces *f, int index, V point0, V inward, double h) {
    V q = add(point0, mul(perp(inward), h));
    double end = 0;
    for (int i = 0; i < f->edges; i++)
        if (i != index) {
            Stretch e = f->edge[i];
            V d;
            if (dist(point0, e.a) < .05)
                d = unit(sub(e.b, e.a));
            else if (dist(point0, e.b) < .05)
                d = unit(sub(e.a, e.b));
            else
                continue;
            double across = cross(inward, d) * (h < 0 ? -1 : 1);
            if (!trim_wall(e.wall) || across < 1e-4)
                continue;
            double stop = (dot(inward, d) * fabs(h) + num(e.wall, "thickness") * .5) / across;
            if (stop > 0 && stop < 12 * fmax(h, num(e.wall, "thickness")))
                end = fmax(end, stop);
        }
    return add(q, mul(inward, end));
}
// A free-standing partition can have trim on both sides and on its ends.
// Group its wall stretches once per floor. Prepending in reverse preserves
// the drawing order for joined profiles, nested rooms and angled partitions.
static int *interior_edges(const Faces *f) {
    if (f->n < 2 || !f->edges)
        return NULL;
    int *heads = resize(NULL, ((size_t)f->n + f->edges) * sizeof *heads);
    for (int i = 0; i < f->n; i++)
        heads[i] = -1;
    for (int i = f->edges - 1; i >= 0; i--) {
        Stretch e = f->edge[i];
        if (!trim_wall(e.wall))
            continue;
        int room = room_at(f, mul(add(e.a, e.b), .5));
        if (room < 0)
            continue;
        heads[f->n + i] = heads[room];
        heads[room] = i;
    }
    return heads;
}
static Runs room_runs(Scene *s, double bottom, double top, const int *interior) {
    Runs r = {0};
    const Faces *f = s->faces;
    if (!f || s->room < 0 || s->room >= f->n)
        return r;
    Room face = f->room[s->room];
    if (!face.edges || face.n < 3)
        return r;
    bool *bounded = calloc((size_t)f->edges, sizeof(bool));
    if (!bounded)
        return r;
    for (int i = 0; i < face.n; i++) {
        int j = (i + 1) % face.n, half = face.edges[i], idx = half / 2;
        Stretch e = f->edge[idx];
        bounded[idx] = true;
        bool free_start = face.edges[(i + face.n - 1) % face.n] == (half ^ 1);
        V a = face.p[i], b = face.p[j], u = unit(half & 1 ? sub(e.a, e.b) : sub(e.b, e.a));
        if (free_start)
            a = add(half & 1 ? e.b : e.a, mul(perp(u), num(e.wall, "thickness") * .5));
        wall_piece(s, &r, a, b, e, bottom, top, false);
        if (face.edges[j] == (half ^ 1))
            wall_piece(s, &r, b, sub(b, mul(perp(u), num(e.wall, "thickness"))), e, bottom, top, true);
    }
    for (int i = interior ? interior[s->room] : 0; i >= 0 && i < f->edges;
         i = interior ? interior[f->n + i] : i + 1) {
        Stretch e = f->edge[i];
        if (bounded[i] || (!interior && (!trim_wall(e.wall) || room_at(f, mul(add(e.a, e.b), .5)) != s->room)))
            continue;
        V u = unit(sub(e.b, e.a)), back = mul(u, -1);
        double h = num(e.wall, "thickness") * .5;
        V q[] = {inner_end(f, i, e.a, u, h), inner_end(f, i, e.b, back, -h), inner_end(f, i, e.b, back, h),
                 inner_end(f, i, e.a, u, -h)};
        for (int k = 0; k < 4; k++) {
            bool cap = (k & 1) != 0;
            if (cap && joined(f, i, k == 1 ? e.b : e.a))
                continue;
            V a = q[k], b = q[(k + 1) % 4], probe = add(mul(add(a, b), .5), mul(perp(unit(sub(b, a))), 2));
            if (room_at(f, probe) == s->room)
                wall_piece(s, &r, a, b, e, bottom, top, cap);
        }
    }
    free(bounded);
    return r;
}
static Runs custom_runs(Json *o) {
    Runs r = {0};
    Json *q = get(o, "pts");
    bool closed = flag(o, "closed");
    double side = ((closed && polygon_signed_area(q) < 0) != flag(o, "flip")) ? -1 : 1;
    int n = count(q);
    Json *skip = get(o, "skip");
    bool *hidden = count(skip) ? edge_flags(skip, n) : NULL;
    for (int i = 0; i < n - (closed ? 0 : 1); i++) {
        if (hidden && hidden[i])
            continue;
        V a = xy(at(q, i)), b = xy(at(q, (i + 1) % n));
        add_piece(&r, a, b, mul(perp(unit(sub(b, a))), side));
    }
    free(hidden);
    return r;
}
static Range1 band(Json *c, double floor_z, double ceiling) {
    double a = floor_z + fmax(0, num(c, "bottom"));
    double b =
        num(c, "height") > 0 ? fmin(ceiling, a + num(c, "height")) : ceiling - fmax(0, num(c, "toCeiling"));
    return (Range1){a, b};
}
/* A crown must fit below both ends of a sloped top. Joist layout
   separately uses the height at the start of each wall stretch. */
double room_low_ceiling(const Faces *f, int index, double fallback) {
    Room r = f->room[index];
    double top = num(get(r.tag, "ceiling"), "height");
    if (top > 12)
        return top;
    double height = INFINITY;
    for (int i = 0; r.edges && i < r.n; i++) {
        Stretch e = f->edge[r.edges[i] / 2];
        Json *w = e.wall;
        height = fmin(height, fmin(wall_top(w, dist(pt(w, "a"), e.a)), wall_top(w, dist(pt(w, "a"), e.b))));
    }
    return isfinite(height) ? height : fallback;
}
static Section section(Scene *s, Json *o, Json *pl) {
    Section x = {0};
    Json *pr = profile_by_id(s->lib, text(o, "profile")), *q = get(pr, "pts");
    if (!pr || count(q) < 3 || count(q) > COUNT(x.outline) || num(pr, "size") <= 0)
        return x;
    Json *tag = pl ? NULL : s->faces->room[s->room].tag, *cover = get(tag, "wallCoverings");
    double floor_z = pl ? num(pl, "height") : room_floor_offset(tag);
    double ceiling = pl ? floor_z : room_low_ceiling(s->faces, s->room, num(s->level, "height"));
    bool crown = is(o, "type", "crown");
    double offset =
        number(o, "vOffset",
               is(o, "type", "chair") ? number(get(settings(s->plan), "moldings"), "chairRailHeight", 34) : 0);
    x.z = crown ? ceiling - offset : floor_z + offset;
    double h = number(o, "height", num(pr, "size")), sy = h / num(pr, "size");
    if (h <= 0 || h > 1200)
        return x;
    double sx = num(o, "width") > 0 && num(pr, "depth") > 0 ? num(o, "width") / num(pr, "depth")
                : is(pr, "kind", "crown")                   ? sy
                                                            : 1;
    double lo = INFINITY, hi = -INFINITY;
    EACH (q, i) {
        V a = xy(at(q, i));
        x.outline[i] = v(a.x * sx, a.y * sy);
        lo = fmin(lo, a.y * sy);
        hi = fmax(hi, a.y * sy);
    }
    x.bottom = x.z + (crown ? lo - hi : 0);
    x.top = x.z + (crown ? 0 : hi - lo);
    if (!pl && (x.bottom < floor_z - .01 || x.top > ceiling + .01))
        return x;
    double projection = 0;
    EACH (cover, i) {
        Json *c = at(cover, i);
        Range1 y = band(c, floor_z, ceiling);
        if (y.hi > x.bottom + .01 && y.lo < x.top - .01)
            projection = fmax(projection, number(c, "thickness", .375));
    }
    EACH (q, i) {
        x.outline[i].x += projection + num(o, "hOffset");
        x.outline[i].y += x.z - (crown ? hi : lo);
    }
    x.n = count(q);
    x.profile = pr;
    return x;
}
double molding_depth(Json *path) {
    Scene s = {.lib = app.lib, .plan = plan()};
    double depth = .5;
    Json *items = get(path, "items");
    EACH (items, i) {
        Section x = section(&s, at(items, i), path);
        for (int j = 0; j < x.n; j++)
            depth = fmax(depth, x.outline[j].x);
    }
    return clamp(depth, .5, 1200);
}
static V miter(V a, V b) {
    double d = 1 + dot(a, b);
    return d > .03 ? mul(add(a, b), 1 / d) : b;
}
static V3 section_point(V p, V m, V profile, double z) {
    V q = add(p, mul(m, profile.x));
    return (V3){q.x, z + profile.y, q.y};
}
/* Clip ears of the profile to close concave trim at a cut. The profile's
   horizontal axis points away from the wall and its vertical axis points up. */
static void cap_section(Scene *s, const Section *x, V p, V normal, bool reverse, uint32_t rgb) {
    int ring[64], n = x->n;
    for (int i = 0; i < n; i++)
        ring[i] = i;
    double z = num(s->level, "elevation");
    while (n > 2) {
        int i;
        for (i = 0; i < n; i++) {
            V a = x->outline[ring[(i + n - 1) % n]], b = x->outline[ring[i]], c = x->outline[ring[(i + 1) % n]];
            if (cross(sub(b, a), sub(c, a)) < 1e-10)
                continue;
            bool ear = true;
            for (int j = 2; j < n - 1; j++) {
                V q = x->outline[ring[(i + j) % n]];
                if (cross(sub(b, a), sub(q, a)) >= -1e-9 && cross(sub(c, b), sub(q, b)) >= -1e-9 &&
                    cross(sub(a, c), sub(q, c)) >= -1e-9) {
                    ear = false;
                    break;
                }
            }
            if (!ear)
                continue;
            V3 first = section_point(p, normal, a, z), mid = section_point(p, normal, b, z),
               last = section_point(p, normal, c, z);
            s->triangle(s->user, first, reverse ? last : mid, reverse ? mid : last, rgb);
            memmove(&ring[i], &ring[i + 1], (size_t)(n - i - 1) * sizeof(int));
            break;
        }
        if (i >= n)
            break;
        n--;
    }
}
static void sweep_molding(Scene *s, Section *x, Runs *r, uint32_t rgb) {
    double z = num(s->level, "elevation");
    for (int i = 0; i < r->count; i++) {
        Piece a = r->piece[i], prev = r->piece[(i + r->count - 1) % r->count],
              next = r->piece[(i + 1) % r->count];
        bool start = dist(a.a, prev.b) > .001, end = dist(a.b, next.a) > .001;
        V ma = start ? a.n : miter(a.n, prev.n), mb = end ? a.n : miter(a.n, next.n);
        bool flip = cross(sub(a.b, a.a), a.n) < 0;
        if (start)
            cap_section(s, x, a.a, ma, flip, rgb);
        if (end)
            cap_section(s, x, a.b, mb, !flip, rgb);
        for (int j = 0; j < x->n; j++) {
            V b = x->outline[j], c = x->outline[(j + 1) % x->n];
            V3 q = section_point(a.a, ma, b, z), w = section_point(a.b, mb, b, z),
               e = section_point(a.b, mb, c, z), t = section_point(a.a, ma, c, z);
            if (flip)
                model_quad(s, q, t, e, w, rgb);
            else
                model_quad(s, q, w, e, t, rgb);
        }
    }
}
static const char *trim_material(Json *p, Json *pl) {
    const char *m = text(pl, "material");
    if (!*m)
        m = text(get(settings(p), "moldings"), "material");
    return *m ? m : "trim-white";
}
static double run_with_edges(Scene *s, Json *item, int index, Json *pl, const int *interior) {
    Section x = section(s, item, pl);
    if (!x.n)
        return 0;
    Runs r = pl ? custom_runs(pl) : room_runs(s, x.bottom, x.top, interior);
    if (r.count && s->triangle) {
        Json *owner = pl ? pl : s->faces->room[s->room].tag;
        char key[48] = "molding";
        if (pl && index > 0)
            snprintf(key, sizeof(key), "molding-%d", index);
        int prior = s->molding;
        s->molding = index + 1;
        uint32_t rgb =
            surface_finish(s, owner, pl ? key : slots[kind_index(item)], trim_material(s->plan, pl), 0xf6f3e9);
        s->molding = prior;
        sweep_molding(s, &x, &r, rgb);
    }
    release_runs(&r);
    return r.length;
}
double molding_run(Scene *s, Json *item, int index, Json *pl) {
    return run_with_edges(s, item, index, pl, NULL);
}
void molding_model(Scene *s) {
    const Faces *f = s->faces;
    if (!f || !trim_data(s->lib))
        return;
    bool show = visible(s->plan, "moldings", true);
    int *interior = show ? interior_edges(f) : NULL;
    for (int i = 0; show && i < f->n; i++) {
        Json *tag = f->room[i].tag;
        s->room = i;
        Json *cover = get(tag, "wallCoverings");
        double fz = room_floor_offset(tag);
        EACH (cover, j) {
            Json *c = at(cover, j);
            Range1 y = band(c, fz, room_low_ceiling(f, i, num(s->level, "height")));
            if (y.hi - y.lo <= .05)
                continue;
            double t = clamp(number(c, "thickness", .375), .01, 36);
            Section x = {.n = 4, .outline = {{0, y.lo}, {t, y.lo}, {t, y.hi}, {0, y.hi}}};
            Runs runs = room_runs(s, y.lo, y.hi, interior);
            char key[48] = "wall-covering";
            if (j)
                snprintf(key, sizeof(key), "wall-covering-%d", j);
            sweep_molding(s, &x, &runs, surface_finish(s, tag, key, text(c, "material"), 0xe3dbc9));
            release_runs(&runs);
        }
        Json *list = room_moldings(s->lib, s->plan, tag);
        EACH (list, j)
            run_with_edges(s, at(list, j), j, NULL, interior);
        drop(list);
    }
    free(interior);
    s->room = -1;
    Json *lines = get(s->plan, "moldingPolylines");
    EACH (lines, i) {
        Json *pl = at(lines, i);
        if (!is(pl, "levelId", id(s->level)) || !object_visible(s->plan, pl, "moldings", true))
            continue;
        Json *items = get(pl, "items");
        EACH (items, j)
            molding_run(s, at(items, j), j, pl);
    }
}

static void tally(Scene *s, Json *rows, Json *list, Json *pl, const int *interior) {
    Json *seen = node(OBJECT);
    EACH (list, j) {
        Json *item = at(list, j), *pr = profile_by_id(s->lib, text(item, "profile"));
        if (!pr)
            continue;
        double len = run_with_edges(s, item, j, pl, interior);
        if (len <= 0)
            continue;
        int k = kind_index(item);
        double h = round(number(item, "height", num(pr, "size")) * 8) / 8;
        char key[160];
        snprintf(key, sizeof(key), "%s|%s|%.3f", types[k], id(pr), h);
        Json *row = find_id(rows, key);
        if (!row) {
            char label[256];
            snprintf(label, sizeof(label), "%s   %s   %.3g in", names[k], text(pr, "label"), h);
            row = list_row(rows, label, NULL);
            setstr(row, "id", key);
            setstr(row, "profile", id(pr));
            char code[256];
            if (fabs(h - num(pr, "size")) > .000001)
                snprintf(code, sizeof code, "trim-%s-%.8g", id(pr), h);
            else
                snprintf(code, sizeof code, "trim-%s", id(pr));
            setstr(row, "code", code);
            setstr(row, "type", types[k]);
            setnum(row, "height", h);
            setnum(row, "unitCost", num(pr, "unitCost"));
        }
        setnum(row, "length", num(row, "length") + len);
        if (!get(seen, key)) {
            setbool(seen, key, true);
            setnum(row, "rooms", num(row, "rooms") + 1);
        }
    }
    drop(seen);
}
static int total_order(const void *a, const void *b) {
    Json *x = *(Json *const *)a, *y = *(Json *const *)b;
    int diff = kind_index(x) - kind_index(y);
    if (!diff)
        diff = strcmp(text(x, "profile"), text(y, "profile"));
    double d = num(x, "height") - num(y, "height");
    return diff ? diff : (d > 0) - (d < 0);
}
Json *molding_report(Json *p) {
    return molding_totals(p, NULL, NULL);
}
Json *molding_table(Json *p) {
    Json *rows = molding_report(p);
    const char *headers[] = {"Molding", "Profile", "Rooms", "Length", "Order (+10%)", "16 ft pieces", "Cost"};
    Json *table = report_table("Molding Report", headers, COUNT(headers), 2);
    EACH (rows, i) {
        Json *o = at(rows, i), *pr = profile_by_id(app.lib, text(o, "profile"));
        Json *line = push(get(table, "rows"), node(ARRAY));
        push(line, string_value(names[kind_index(o)]));
        char tmp[256], size[64];
        if (fabs(num(o, "height") - num(pr, "size")) > 1e-6) {
            plan_length(size, num(o, "height"), p);
            snprintf(tmp, sizeof(tmp), "%s at %s", text(pr, "label"), size);
        } else
            snprintf(tmp, sizeof(tmp), "%s", text(pr, "label"));
        push(line, string_value(tmp));
        snprintf(tmp, sizeof(tmp), "%.0f", num(o, "rooms"));
        push(line, string_value(tmp));
        plan_length(size, round(num(o, "length")), p);
        push(line, string_value(size));
        snprintf(tmp, sizeof(tmp), "%.0f lf", num(o, "order"));
        push(line, string_value(tmp));
        snprintf(tmp, sizeof(tmp), "%.0f", num(o, "sticks"));
        push(line, string_value(tmp));
        snprintf(tmp, sizeof(tmp), "$%.2f", num(o, "cost"));
        push(line, string_value(tmp));
    }
    drop(rows);
    return table;
}
Json *molding_totals(Json *p, const char *level, Json *scope) {
    Json *levels = get(p, "levels"), *rows = node(ARRAY), *lines = get(p, "moldingPolylines");
    Scene s = {.lib = app.lib, .plan = p};
    EACH (levels, i) {
        s.level = at(levels, i);
        if (level && !SAME(id(s.level), level))
            continue;
        Faces faces = detect(p, id(s.level));
        s.faces = &faces;
        int *interior = interior_edges(&faces);
        for (int j = 0; j < faces.n; j++) {
            s.room = j;
            const char *tag = id(faces.room[j].tag);
            if (scope && (!*tag || (!is(scope, "roomId", tag) && !find_id(get(scope, "refs"), tag))) &&
                !selected_room_walls(scope, &faces, j))
                continue;
            Json *list = room_moldings(s.lib, p, faces.room[j].tag);
            tally(&s, rows, list, NULL, interior);
            drop(list);
        }
        EACH (lines, j)
            if (is(at(lines, j), "levelId", id(s.level)) &&
                (!scope || find_id(get(scope, "refs"), id(at(lines, j)))))
                tally(&s, rows, get(at(lines, j), "items"), at(lines, j), NULL);
        free(interior);
        free_faces(&faces);
    }
    if (count(rows) > 1)
        qsort(rows->child, (size_t)count(rows), sizeof(Json *), total_order);
    EACH (rows, i) {
        Json *row = at(rows, i);
        double feet = num(row, "length") / 12, order = ceil(feet * 1.1 - .000001), sticks = ceil(order / 16);
        setnum(row, "order", order);
        setnum(row, "sticks", sticks);
        setnum(row, "cost", order * num(row, "unitCost"));
        char hint[200];
        snprintf(hint, sizeof(hint),
                 "%.1f ft in %.0f rooms or paths. Order %.0f ft (%.0f x 16 ft) with 10%% waste. $%.2f", feet,
                 num(row, "rooms"), order, sticks, num(row, "cost"));
        setstr(row, "hint", hint);
    }
    return rows;
}
static Json *make_path(Json *p, Json *l, Json *q, bool closed, double height, Json *item) {
    Json *o = create(p, "moldingPolylines", id(l));
    setnum(o, "height", height);
    put(o, "pts", q);
    setbool(o, "closed", closed);
    Json *items = ensure(o, "items", ARRAY);
    if (item)
        push(items, copy(item));
    return o;
}
static Json *tag_of(Json *p, Json *l, Room *r) {
    if (!r->tag && p == plan() && l == floor_data())
        for (int i = 0; i < app.faces.n; i++)
            if (r == app.faces.room + i)
                return stored_room(i);
    if (!r->tag) {
        r->tag = create(p, "roomTags", id(l));
        setpt(r->tag, "at", r->label);
    }
    return r->tag;
}
Json *molding_room_path(Json *p, Json *l, const Faces *faces, int index, double height, int choice) {
    if (index < 0 || index >= faces->n)
        return NULL;
    Room *room = &faces->room[index];
    Json *list = room_moldings(app.lib, p, room->tag), *item = at(list, choice);
    Scene s = {.lib = app.lib, .plan = p, .level = l, .faces = faces, .room = index};
    double z = room_floor_offset(room->tag) + height;
    Section x = section(&s, item, NULL);
    Runs r = room_runs(&s, item ? x.bottom : z, item ? x.top : z + 1, NULL);
    if (!r.count || (choice >= 0 && (!item || !x.n))) {
        release_runs(&r);
        drop(list);
        return NULL;
    }
    if (item)
        setnum(item, "vOffset", 0);
    int first = 0;
    for (int i = 0; i < r.count; i++)
        if (dist(r.piece[i].b, r.piece[(i + 1) % r.count].a) > .001) {
            first = (i + 1) % r.count;
            break;
        }
    Json *result = NULL, *q = NULL;
    for (int i = 0; i < r.count; i++) {
        Piece a = r.piece[(i + first) % r.count], b = r.piece[(i + first + 1) % r.count];
        if (!q) {
            q = node(ARRAY);
            push(q, point(a.a));
        }
        if (i + 1 == r.count || dist(a.b, b.a) > .001) {
            bool closed = count(q) >= 3 && dist(a.b, xy(at(q, 0))) < .001;
            if (!closed)
                push(q, point(a.b));
            Json *line = make_path(p, l, q, closed, z, item);
            if (closed && polygon_signed_area(q) < 0)
                setbool(line, "flip", true);
            if (!result)
                result = line;
            q = NULL;
        } else
            push(q, point(a.b));
    }
    if (item && result) {
        Json *tag = tag_of(p, l, room);
        remove_at(list, choice);
        put(tag, "moldingList", list);
        unset(tag, "moldings");
    } else
        drop(list);
    release_runs(&r);
    return result;
}
static int profile_kind(Json *pr) {
    return is(pr, "kind", "crown") ? 2 : is(pr, "kind", "chair") ? 1 : 0;
}
int replace_moldings(Json *p, Json *o, int index, Json *pr, bool all) {
    if (!o || !pr)
        return 0;
    bool path = get(o, "pts") != NULL;
    Json *list = path ? copy(get(o, "items")) : room_moldings(app.lib, p, o);
    int n = 0;
    EACH (list, i) {
        Json *item = at(list, i);
        if (all ? kind_index(item) != profile_kind(pr) : i != index)
            continue;
        if (is(item, "profile", id(pr)) && fabs(num(item, "height") - num(pr, "size")) < 1e-9)
            continue;
        setstr(item, "profile", id(pr));
        setnum(item, "height", num(pr, "size"));
        unset(item, "width");
        n++;
    }
    if (n) {
        put(o, path ? "items" : "moldingList", list);
        unset(o, "moldings");
    } else
        drop(list);
    return n;
}
static Json *profile_rows(bool none) {
    Json *out = node(ARRAY), *profiles = get(trim_data(app.lib), "profiles");
    if (none)
        setstr(list_row(out, "None", NULL), "id", "none");
    EACH (profiles, i) {
        Json *pr = at(profiles, i), *row = list_row(out, text(pr, "label"), text(pr, "folder"));
        setstr(row, "id", id(pr));
    }
    return out;
}
typedef struct {
    DialogLayout layout;
    Json *profiles, *choice;
    HWND grid;

    bool filling;
} ProfilePicker;
static char last_profile[128];
static Section trim_section(Json *item, bool covering) {
    if (!covering) {
        Json pl = {.kind = OBJECT};
        Scene s = {.lib = app.lib, .plan = plan()};
        return section(&s, item, &pl);
    }
    Range1 y = band(item, 0, fmax(12, number(floor_data(), "height", 96)));
    double t = clamp(number(item, "thickness", .375), .01, 120);
    if (y.hi <= y.lo || !isfinite(y.hi + y.lo))
        return (Section){0};
    return (Section){
        .outline = {{0, y.lo}, {t, y.lo}, {t, y.hi}, {0, y.hi}}, .n = 4, .bottom = y.lo, .top = y.hi};
}
static void profile_shape(HDC dc, RECT r, Json *list, int index, Json *item, bool covering) {
    theme_fill(dc, &r, ui_palette.field);
    if (!item)
        return;
    Section selected0 = trim_section(item, covering);
    if (selected0.n < 3)
        return;
    int state = SaveDC(dc);
    IntersectClipRect(dc, r.left, r.top, r.right, r.bottom);
    Bounds b = {0};
    int n = count(list);
    bool crown = is(item, "type", "crown");
    for (int pass = 0; pass < 2; pass++) {
        V origin = v(0, 0);
        double scale = 1;
        if (pass) {
            double margin = fmax(4, fmin(r.right - r.left, r.bottom - r.top) * .09);
            double sw = (r.right - r.left - 2 * margin) / fmax(.01, b.hi.x - b.lo.x),
                   sh = (r.bottom - r.top - 2 * margin) / fmax(.01, b.hi.y - b.lo.y);
            scale = fmax(.01, fmin(sw, sh));
            origin = v((r.left + r.right - scale * (b.lo.x + b.hi.x)) * .5,
                       (r.top + r.bottom + scale * (b.lo.y + b.hi.y)) * .5);
            SelectObject(dc, GetStockObject(DC_PEN));
            SelectObject(dc, GetStockObject(DC_BRUSH));
            SetDCPenColor(dc, ui_palette.border);
            int x = (int)round(clamp(origin.x, -1e6, 1e6));
            MoveToEx(dc, x, r.top, NULL);
            LineTo(dc, x, r.bottom);
        }

        for (int i = 0; i <= n; i++) {
            bool active = i == n;
            Json *m = active ? item : at(list, i);
            if (!active && (i == index || (!covering && is(m, "type", "crown") != crown)))
                continue;
            Section s = active ? selected0 : trim_section(m, covering);
            if (s.n < 3)
                continue;
            if (!covering && !active && (s.bottom > selected0.top + 6 || s.top < selected0.bottom - 6))
                continue;
            if (!pass) {
                for (int j = 0; j < s.n; j++)
                    include(&b, s.outline[j]);
                continue;
            }
            POINT q[64];
            for (int j = 0; j < s.n; j++) {
                q[j].x = (LONG)round(origin.x + scale * s.outline[j].x);
                q[j].y = (LONG)round(origin.y - scale * s.outline[j].y);
            }
            SetDCPenColor(dc, active ? ui_palette.accent : ui_palette.muted);
            SetDCBrushColor(dc, active ? ui_palette.pressed : ui_palette.raised);
            Polygon(dc, q, s.n);
        }
    }
    RestoreDC(dc, state);
}
static void trim_length(wchar_t out[96], double x) {
    char value[64];
    plan_length(value, x, plan());
    wide(out, 96, value);
}
static void select_profile(HWND h, ProfilePicker *d) {
    int row = ListView_GetNextItem(d->grid, -1, LVNI_SELECTED);
    LVITEMW item = {.mask = LVIF_PARAM, .iItem = row};
    d->choice = row >= 0 && ListView_GetItem(d->grid, &item) ? at(d->profiles, (int)item.lParam) : NULL;
    EnableWindow(GetDlgItem(h, IDOK), d->choice != NULL);
    wchar_t message[520] = L"Select a profile.";
    if (d->choice) {
        wchar_t height[96], width[96], name[256];
        trim_length(height, num(d->choice, "size"));
        trim_length(width, num(d->choice, "depth"));
        wide(name, COUNT(name), text(d->choice, "label"));
        swprintf(message, COUNT(message), L"%ls\r\n%ls high, %ls deep", name, height, width);
    }
    SetDlgItemTextW(h, 12, message);
}
static void profile_folder(HWND h, ProfilePicker *d) {
    HWND folders = GetDlgItem(h, 11), list = d->grid;
    int group = ListBox_GetCurSel(folders);
    Json *first = group > 0 ? at(d->profiles, (int)ListBox_GetItemData(folders, group)) : NULL;
    d->filling = true;
    SendMessageW(list, WM_SETREDRAW, FALSE, 0);
    ListView_DeleteAllItems(list);
    int current = 0;
    EACH (d->profiles, i) {
        Json *pr = at(d->profiles, i);
        if (first && !is(pr, "folder", text(first, "folder")))
            continue;
        wchar_t name[256];
        wide(name, COUNT(name), text(pr, "label"));
        LVITEMW item = {.mask = LVIF_TEXT | LVIF_IMAGE | LVIF_PARAM,
                        .iItem = ListView_GetItemCount(list),
                        .pszText = name,
                        .iImage = i,
                        .lParam = i};
        int pos = ListView_InsertItem(list, &item);
        if (pr == d->choice && pos >= 0)
            current = pos;
    }
    ListView_SetItemState(list, current, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
    ListView_EnsureVisible(list, current, FALSE);
    SendMessageW(list, WM_SETREDRAW, TRUE, 0);
    d->filling = false;
    select_profile(h, d);
    InvalidateRect(list, NULL, TRUE);
}
static void profile_tiles(HWND h, ProfilePicker *d) {
    HWND folders = GetDlgItem(h, 11), list = d->grid;
    HDC dc = GetDC(h), back = CreateCompatibleDC(dc);
    int size = MulDiv(72, GetDeviceCaps(dc, LOGPIXELSY), 96);
    HBITMAP bitmap = CreateCompatibleBitmap(dc, size, size);
    HGDIOBJ old = SelectObject(back, bitmap);
    HIMAGELIST images = ImageList_Create(size, size, ILC_COLOR24, count(d->profiles), 1);
    ListBox_AddString(folders, L"All profiles");
    int current = 0;
    EACH (d->profiles, i) {
        Json *pr = at(d->profiles, i);
        wchar_t folder[128];
        wide(folder, COUNT(folder), text(pr, "folder"));
        int pos = ListBox_FindStringExact(folders, -1, folder);
        if (pos < 0) {
            pos = ListBox_AddString(folders, folder);
            ListBox_SetItemData(folders, pos, i);
        }
        if (pr == d->choice)
            current = pos;
        Json *m = profile_item(pr, profile_kind(pr), num(pr, "size"), 0);
        profile_shape(back, (RECT){0, 0, size, size}, NULL, -1, m, false);
        drop(m);
        if (images)
            ImageList_Add(images, bitmap, NULL);
    }
    SelectObject(back, old);
    DeleteObject(bitmap);
    DeleteDC(back);
    ReleaseDC(h, dc);
    ListView_SetExtendedListViewStyle(list, LVS_EX_DOUBLEBUFFER | LVS_EX_LABELTIP);
    ListView_SetImageList(list, images, LVSIL_NORMAL);
    ListView_SetIconSpacing(list, size * 17 / 10, size * 16 / 10);
    ListBox_SetCurSel(folders, current);
    profile_folder(h, d);
}
static INT_PTR CALLBACK profile_dialog(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    ProfilePicker *d = (ProfilePicker *)GetWindowLongPtrW(h, DWLP_USER);
    if (msg == WM_INITDIALOG) {
        static const DialogAnchor anchors[] = {{10, GROW_X | GROW_Y},
                                               {11, GROW_Y},
                                               {12, GROW_X | MOVE_Y},
                                               {IDOK, MOVE_X | MOVE_Y},
                                               {IDCANCEL, MOVE_X | MOVE_Y}};
        d = (ProfilePicker *)lp;
        SetWindowLongPtrW(h, DWLP_USER, lp);
        d->grid = GetDlgItem(h, 10);
        d->filling = true;
        init_dialog_layout(h, &d->layout, anchors, COUNT(anchors));
        profile_tiles(h, d);
        SetFocus(d->grid);
        return FALSE;
    }
    if (!d)
        return FALSE;
    if (size_dialog(h, &d->layout, msg, wp, lp))
        return TRUE;
    if (msg == WM_NOTIFY && wp == 10 && !d->filling) {
        NMHDR *header = (NMHDR *)lp;
        if (header->code == LVN_ITEMCHANGED)
            select_profile(h, d);
        if (header->code == NM_DBLCLK && ((NMITEMACTIVATE *)header)->iItem >= 0 && d->choice)
            EndDialog(h, 1);
    }
    if (msg == WM_COMMAND) {
        if (LOWORD(wp) == 11 && HIWORD(wp) == LBN_SELCHANGE) {
            profile_folder(h, d);
            return TRUE;
        }
        if (LOWORD(wp) == IDCANCEL || (LOWORD(wp) == IDOK && d->choice)) {
            EndDialog(h, LOWORD(wp) == IDOK);
            return TRUE;
        }
    }
    return FALSE;
}
static Json *pick_profile(HWND owner, const char *key) {
    ProfilePicker d = {.profiles = get(trim_data(app.lib), "profiles"),
                       .choice = profile_by_id(app.lib, key ? key : last_profile)};
    if (native_dialog(app.instance, MAKEINTRESOURCEW(225), owner, profile_dialog, (LPARAM)&d) != 1 || !d.choice)
        return NULL;
    snprintf(last_profile, sizeof last_profile, "%s", id(d.choice));
    return d.choice;
}
static Json *choose_profile(void) {
    return pick_profile(app.main, NULL);
}
void molding_default_page(const wchar_t *page) {
    Json *p = plan(), *draft = preferences(app.lib, p), *profiles = profile_rows(true),
         *materials = finish_choices(NULL, NULL);
    Json *base = get(settings(p), "cornerBoards"), *quoins = get(settings(p), "quoins");
    put(draft, "boards", copy(get(trim_data(app.lib), "board")));
    put(draft, "quoins", copy(get(trim_data(app.lib), "quoin")));
    merge_fields(get(draft, "boards"), base);
    merge_fields(get(draft, "quoins"), quoins);
    const Setting f[] = {
        {L"Moldings", "baseProfile", L"Base profile", CHOICE, 0, 0, 0, NULL, profiles},
        {L"Moldings", "baseHeight", L"Base height", POSITIVE, 5.25, .01, 120},
        {L"Moldings", "baseWidth", L"Base projection (0 = profile)", DISTANCE, 0, 0, 48},
        {L"Moldings", "crownProfile", L"Crown profile", CHOICE, 0, 0, 0, NULL, profiles},
        {L"Moldings", "crownHeight", L"Crown height", POSITIVE, 5.25, .01, 120},
        {L"Moldings", "crownIn", L"Crown in", CHOICE, 0, 0, 0,
         "none=None|formal=Formal rooms|all=All finished rooms"},
        {L"Moldings", "chairRailProfile", L"Chair rail profile", CHOICE, 0, 0, 0, NULL, profiles},
        {L"Moldings", "chairRailHeight", L"Chair rail above floor", DISTANCE, 34, 0, 200},
        {L"Moldings", "chairRailIn", L"Chair rails in", CHOICE, 0, 0, 0,
         "none=None|dining=Dining rooms|formal=Formal rooms"},
        {L"Finish", "material", L"Default material", CHOICE, 0, 0, 0, NULL, materials},
        {L"Corner boards", "boards.width", L"Width", POSITIVE, 3.5, .5, 48},
        {L"Corner boards", "boards.thickness", L"Thickness", POSITIVE, .75, .05, 12},
        {L"Corner boards", "boards.insideCorners", L"Include inside corners", CHECK_BOX},
        {L"Quoins", "quoins.width", L"Width", POSITIVE, 12, 1, 96},
        {L"Quoins", "quoins.thickness", L"Thickness", POSITIVE, 1, .05, 24},
        {L"Quoins", "quoins.blockHeight", L"Block height", POSITIVE, 8, .5, 120},
        {L"Quoins", "quoins.gap", L"Spacing", DISTANCE, 1, 0, 120},
        {L"Quoins", "quoins.style", L"Style", CHOICE, 0, 0, 0,
         "uniform=Uniform|staggered=Staggered|mirrored=Mirrored"},
        {L"Quoins", "quoins.swap", L"Swap sides", CHECK_BOX},
        {L"Quoins", "quoins.insideCorners", L"Include inside corners", CHECK_BOX}};
    Inspector ui = {L"Molding Defaults", draft, f, COUNT(f), NULL, page};
    if (inspect_settings(&ui)) {
        put(settings(p), "cornerBoards", copy(get(draft, "boards")));
        put(settings(p), "quoins", copy(get(draft, "quoins")));
        unset(draft, "boards");
        unset(draft, "quoins");
        put(settings(p), "moldings", copy(draft));
        const char *m = text(draft, "material");
        changed(strncmp(m, "user:", 5) || catalog_install(p, catalog_material(p, m)));
    }
    drop(draft);
    drop(profiles);
    release_finish_choices(materials);
}

typedef struct {
    DialogLayout layout;
    HWND h, grid;
    Json *items;
    int index;
    bool covering, path, loading;
} TrimEditor;
typedef struct {
    TrimEditor *editor;
    Json *item;
    int type;
} TrimItem;
static void preview_trim(HDC dc, RECT r, Json *item, void *context) {
    TrimEditor *d = ((TrimItem *)context)->editor;
    profile_shape(dc, r, d->items, d->index, item, d->covering);
}
static void adjust_trim(HWND h, Json *edits, void *context) {
    TrimItem *t = context;
    if (t->editor->covering) {
        enable_inspector_field(h, "toCeiling", number(edits, "height", num(t->item, "height")) == 0);
        return;
    }
    if (flag(edits, "_library")) {
        unset(edits, "_library");
        Json *pr = pick_profile(h, text(get(edits, "profile") ? edits : t->item, "profile"));
        if (pr) {
            setstr(edits, "profile", id(pr));
            setnum(edits, "width", 0);
            setnum(edits, "height", num(pr, "size"));
            refresh_inspector_field(h, "profile");
            refresh_inspector_field(h, "height");
            refresh_inspector_field(h, "width");
        }
    }
    int k = kind_index(get(edits, "type") ? edits : t->item);
    if (k != t->type) {
        setnum(edits, "vOffset",
               k == 1 && !t->editor->path ? number(get(settings(plan()), "moldings"), "chairRailHeight", 34)
                                          : 0);
        t->type = k;
        refresh_inspector_field(h, "vOffset");
    }
}
static bool trim_options(TrimEditor *d, Json *item) {
    Json *rows = d->covering ? material_list() : profile_rows(false);
    const Setting profile[] = {
        {L"Molding", "profile", L"Profile", CHOICE, 0, 0, 0, NULL, rows},
        {L"Molding", "type", L"Type", CHOICE, 0, 0, 0,
         "base=Base molding|chair=Chair rail|crown=Crown molding"},
        {L"Molding", "height", L"Height", POSITIVE, 3.5, .01, 600},
        {L"Molding", "width", L"Projection (0 = profile)", DISTANCE, 0, 0, 96},
        {L"Molding", "vOffset", L"Vertical offset", DISTANCE, 0, -600, 600},
        {L"Molding", "hOffset", L"Horizontal offset", DISTANCE, 0, -120, 120},
        {L"Molding", "_library", L"Profile library", ACTION_FIELD, 0, 0, 0, "Browse..."}};
    const Setting wall[] = {{L"Wall covering", "name", L"Name", LABEL},
                            {L"Wall covering", "material", L"Material", CHOICE, 0, 0, 0, NULL, rows},
                            {L"Wall covering", "bottom", L"Bottom above floor", DISTANCE, 0, 0, 1200},
                            {L"Wall covering", "height", L"Height (0 = to ceiling)", DISTANCE, 0, 0, 1200},
                            {L"Wall covering", "toCeiling", L"Gap below ceiling", DISTANCE, 0, 0, 1200},
                            {L"Wall covering", "thickness", L"Thickness", POSITIVE, .375, .01, 36}};
    TrimItem t = {d, item, kind_index(item)};
    Inspector ui = {d->covering ? L"Wall Covering" : L"Molding",
                    item,
                    d->covering ? wall : profile,
                    d->covering ? COUNT(wall) : COUNT(profile),
                    d->h,
                    .diagram = preview_trim,
                    .context = &t,
                    .on_edit = adjust_trim};
    bool ok = inspect_settings(&ui);
    drop(rows);
    if (ok) {
        if (d->covering && num(item, "height") == 0)
            unset(item, "height");
        if (!d->covering && num(item, "width") == 0)
            unset(item, "width");
        if (!d->covering && num(item, "hOffset") == 0)
            unset(item, "hOffset");
    }
    return ok;
}

static void item_rows(Json *rows, Json *list) {
    EACH (list, i) {
        Json *item = at(list, i), *pr = profile_by_id(app.lib, text(item, "profile"));
        char hint[220], height[64], offset[64];
        plan_length(height, num(item, "height"), plan());
        plan_length(offset, num(item, "vOffset"), plan());
        snprintf(hint, sizeof hint, "%s, height %s, offset %s", names[kind_index(item)], height, offset);
        list_row(rows, text(pr, "label"), hint);
    }
}

static void trim_columns(TrimEditor *d) {
    const wchar_t *molding[] = {L"Type", L"Profile", L"Height", L"V. offset", L"H. offset"};
    const wchar_t *wall[] = {L"Covering", L"Material", L"Bottom", L"Height", L"Thickness"};
    const int widths[] = {21, 31, 15, 16, 17};
    fit_report_columns(d->grid, d->covering ? wall : molding, widths, COUNT(widths));
}
static void trim_update(TrimEditor *d) {
    if (d->loading)
        return;
    int n = count(d->items);
    d->index = ListView_GetNextItem(d->grid, -1, LVNI_SELECTED);
    Json *item = at(d->items, d->index);
    bool can = item != NULL, add = n < 128;
    bool state[] = {add, can, can && add, can, can, can && d->index > 0, can && d->index + 1 < n};
    for (int i = 0; i < COUNT(state); i++)
        EnableWindow(GetDlgItem(d->h, 12 + i), state[i]);
    wchar_t details[1024] = L"Select an item or choose Add New.";
    if (item) {
        wchar_t name[256], size[96], width[96], offset[96], base[96];
        Section section0 = trim_section(item, d->covering);
        double depth = 0;
        for (int i = 0; i < section0.n; i++)
            depth = fmax(depth, section0.outline[i].x - num(item, "hOffset"));
        trim_length(width, depth);
        trim_length(size, section0.top - section0.bottom);
        if (d->covering) {
            wide(name, COUNT(name), text(item, "name"));
            trim_length(base, num(item, "bottom"));
            trim_length(offset, number(item, "toCeiling", 0));
            swprintf(details, COUNT(details),
                     L"%ls\r\nBottom above floor    %ls\r\nHeight    %ls\r\n%ls    %ls\r\nThickness    %ls",
                     name, base, size, num(item, "height") > 0 ? L"Fixed height" : L"Gap below ceiling",
                     num(item, "height") > 0 ? L"" : offset, width);
        } else {
            wide(name, COUNT(name), text(profile_by_id(app.lib, text(item, "profile")), "label"));
            trim_length(offset, num(item, "vOffset"));
            trim_length(base, num(item, "hOffset"));
            swprintf(details, COUNT(details),
                     L"%ls\r\nHeight    %ls\r\nProjection    %ls\r\n%ls    %ls\r\nHorizontal offset    %ls",
                     name, size, width,
                     d->path                     ? L"Offset from path"
                     : is(item, "type", "crown") ? L"Offset from ceiling"
                                                 : L"Offset from floor",
                     offset, base);
        }
    }
    SetDlgItemTextW(d->h, 20, details);
    wchar_t status[96];
    swprintf(status, COUNT(status), L"%d %ls%ls", n, d->covering ? L"wall covering" : L"molding",
             n == 1 ? L"" : L"s");
    SetDlgItemTextW(d->h, 21, status);
    InvalidateRect(GetDlgItem(d->h, 19), NULL, FALSE);
}
static void trim_reload(TrimEditor *d, int focus) {
    d->loading = true;
    HWND list = d->grid;
    SendMessageW(list, WM_SETREDRAW, FALSE, 0);
    ListView_DeleteAllItems(list);
    EACH (d->items, i) {
        Json *item = at(d->items, i);
        wchar_t type[256], name[256], a[96], b[96], c[96];
        if (d->covering) {
            Json *material0 = catalog_material(plan(), text(item, "material"));
            wide(type, COUNT(type), text(item, "name"));
            wide(name, COUNT(name),
                 *text(material0, "name") ? text(material0, "name") : text(item, "material"));
            trim_length(a, num(item, "bottom"));
            if (num(item, "height") > 0)
                trim_length(b, num(item, "height"));
            else
                wcscpy(b, L"To ceiling");
            trim_length(c, number(item, "thickness", .375));
        } else {
            Json *pr = profile_by_id(app.lib, text(item, "profile"));
            wide(type, COUNT(type), names[kind_index(item)]);
            wide(name, COUNT(name), pr ? text(pr, "label") : text(item, "profile"));
            trim_length(a, num(item, "height"));
            trim_length(b, num(item, "vOffset"));
            trim_length(c, num(item, "hOffset"));
        }
        const wchar_t *cells[] = {type, name, a, b, c};
        report_row(list, cells, COUNT(cells));
    }
    if (count(d->items)) {
        focus = (int)clamp(focus, 0, count(d->items) - 1);
        ListView_SetItemState(list, focus, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
        ListView_SetSelectionMark(list, focus);
        ListView_EnsureVisible(list, focus, FALSE);
    }
    SendMessageW(list, WM_SETREDRAW, TRUE, 0);
    InvalidateRect(list, NULL, TRUE);
    d->loading = false;
    trim_update(d);
}
static Json *choose_covering(HWND owner) {
    Json *rows = get(trim_data(app.lib), "coverings");
    int k = choose_item(owner, L"Wall Coverings", rows, 0, L"Use");
    return copy(get(at(rows, k), "covering"));
}
static void trim_action(TrimEditor *d, int cmd) {
    HWND h = d->h;
    if (cmd < 12 || cmd > 18 || !IsWindowEnabled(GetDlgItem(h, cmd)))
        return;
    int k = d->index;
    Json *list = d->items, *item = at(list, k);
    if (cmd != 12 && !item)
        return;
    if (cmd == 12) {
        Json *course = NULL;
        if (d->covering)
            course = choose_covering(h);
        else {
            Json *pr = pick_profile(h, NULL);
            if (pr) {
                int kind = profile_kind(pr);
                double offset = kind == 1 && !d->path
                                    ? number(get(settings(plan()), "moldings"), "chairRailHeight", 34)
                                    : 0;
                course = profile_item(pr, kind, num(pr, "size"), offset);
            }
        }
        if (!course)
            return;
        k = count(list);
        push(list, course);
    } else if (cmd == 13) {
        if (!trim_options(d, item))
            return;
    } else if (cmd == 14) {
        k = count(list);
        push(list, copy(item));
    } else if (cmd == 15) {
        if (d->covering) {
            Json *next = choose_covering(h);
            if (!next)
                return;
            drop(item);
            list->child[k] = next;
        } else {
            Json *pr = pick_profile(h, text(item, "profile"));
            if (!pr)
                return;
            setstr(item, "profile", id(pr));
            setnum(item, "height", num(pr, "size"));
            unset(item, "width");
        }
    } else if (cmd == 16) {
        remove_at(list, k);
        if (k)
            k--;
    } else {
        int dest = k + (cmd == 17 ? -1 : 1);
        if (!at(list, dest))
            return;
        list->child[k] = list->child[dest];
        list->child[dest] = item;
        k = dest;
    }
    trim_reload(d, k);
}
static INT_PTR CALLBACK trim_dialog(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    TrimEditor *d = (TrimEditor *)GetWindowLongPtrW(h, DWLP_USER);
    if (msg == WM_INITDIALOG) {
        static const DialogAnchor anchors[] = {{10, GROW_X | GROW_Y},
                                               {12, MOVE_X},
                                               {13, MOVE_X},
                                               {14, MOVE_X},
                                               {15, MOVE_X},
                                               {16, MOVE_X},
                                               {17, MOVE_X},
                                               {18, MOVE_X},
                                               {19, MOVE_Y},
                                               {20, GROW_X | MOVE_Y},
                                               {21, GROW_X | MOVE_Y},
                                               {IDOK, MOVE_X | MOVE_Y},
                                               {IDCANCEL, MOVE_X | MOVE_Y}};
        d = (TrimEditor *)lp;
        SetWindowLongPtrW(h, DWLP_USER, lp);
        d->h = h;
        d->grid = GetDlgItem(h, 10);
        d->loading = true;
        if (d->covering)
            SetWindowTextW(h, L"Wall Coverings");
        init_dialog_layout(h, &d->layout, anchors, COUNT(anchors));
        ListView_SetExtendedListViewStyle(d->grid, LVS_EX_GRIDLINES | LVS_EX_FULLROWSELECT | LVS_EX_LABELTIP |
                                                       LVS_EX_DOUBLEBUFFER);
        trim_columns(d);
        trim_reload(d, 0);
        SetFocus(d->grid);
        return FALSE;
    }
    if (!d)
        return FALSE;
    if (size_dialog(h, &d->layout, msg, wp, lp)) {
        if (msg == WM_SIZE)
            trim_columns(d);
        return TRUE;
    }
    if (msg == WM_DRAWITEM && wp == 19) {
        DRAWITEMSTRUCT *item = (DRAWITEMSTRUCT *)lp;
        profile_shape(item->hDC, item->rcItem, d->items, d->index, at(d->items, d->index), d->covering);
        return TRUE;
    }
    if (msg == WM_NOTIFY && wp == 10 && !d->loading) {
        NMHDR *n = (NMHDR *)lp;
        if (n->code == LVN_ITEMCHANGED)
            trim_update(d);
        if (n->code == NM_DBLCLK && ((NMITEMACTIVATE *)n)->iItem >= 0)
            trim_action(d, 13);
        if (n->code == LVN_KEYDOWN) {
            WORD key = ((NMLVKEYDOWN *)n)->wVKey;
            if (key == VK_DELETE)
                trim_action(d, 16);
            if (key == VK_INSERT)
                trim_action(d, 12);
        }
        return FALSE;
    }
    if (msg != WM_COMMAND)
        return FALSE;
    int cmd = LOWORD(wp);
    if (cmd == IDOK || cmd == IDCANCEL) {
        EndDialog(h, cmd == IDOK);
        return TRUE;
    }
    trim_action(d, cmd);
    return TRUE;
}
static bool trim_list(HWND owner, Json *list, bool covering, bool path) {
    if (!list || list->kind != ARRAY)
        return false;
    TrimEditor d = {.items = copy(list), .covering = covering, .path = path};
    bool ok = native_dialog(app.instance, MAKEINTRESOURCEW(226), owner, trim_dialog, (LPARAM)&d) == 1;
    if (ok) {
        Json temp = *list;
        *list = *d.items;
        *d.items = temp;
    }
    drop(d.items);
    return ok;
}
bool edit_molding_list(Json *list, bool covering) {
    return trim_list(app.main, list, covering, false);
}

static bool can_trim(int index);
static int selected_room(void) {
    for (int i = 0; i < selection_count(); i++) {
        int index = room_index(selected_at(i));
        if (can_trim(index))
            return index;
    }
    return selection_count() ? -1 : room_at(&app.faces, app.mouse);
}
static bool can_trim(int index) {
    return index >= 0 && index < app.faces.n && !layer_locked("rooms") && !layer_locked("moldings") &&
           !item_locked(app.faces.room[index].tag);
}
static Json *changed_profiles(Json *tag, Json *choices) {
    Json *defaults = type_moldings(app.lib, plan(), tag), *old = room_moldings(app.lib, plan(), tag),
         *out = node(ARRAY);
    for (int k = 0; k < 3; k++) {
        const char *key = text(choices, types[k]);
        if (SAME(key, "none"))
            continue;
        Json *pr = profile_by_id(app.lib, key);
        if (pr && profile_kind(pr) == k) {
            double y = k == 1 ? number(get(settings(plan()), "moldings"), "chairRailHeight", 34) : 0;
            EACH (old, i)
                if (kind_index(at(old, i)) == k) {
                    y = number(at(old, i), "vOffset", y);
                    break;
                }
            push(out, profile_item(pr, k, num(pr, "size"), y));
        } else {
            Json *items = SAME(key, "default") ? defaults : old;
            EACH (items, i)
                if (kind_index(at(items, i)) == k)
                    push(out, copy(at(items, i)));
        }
    }
    drop(defaults);
    drop(old);
    return out;
}
bool can_trim_rooms(void) {
    return selection_count() && selected_room() >= 0;
}
bool apply_room_moldings(Json *choices) {
    bool edit = false, any = false;
    for (int k = 0; k < 3; k++) {
        const char *key = text(choices, types[k]);
        if (!*key || SAME(key, "keep"))
            continue;
        Json *pr = profile_by_id(app.lib, key);
        if (!SAME(key, "none") && !SAME(key, "default") && (!pr || profile_kind(pr) != k))
            return false;
        edit = true;
    }
    if (choices && !edit && !flag(choices, "_individual"))
        return false;
    int n = selection_count();
    for (int i = 0; i < (n ? n : 1); i++) {
        int index = room_index(n ? selected_at(i) : NULL);
        if (!can_trim(index))
            continue;
        Json *tag = app.faces.room[index].tag;
        if (!choices) {
            if (!get(tag, "moldingList") && !get(tag, "moldings"))
                continue;
            unset(tag, "moldingList");
        } else {
            Json *list = changed_profiles(tag, choices);
            if (flag(choices, "_individual") && !edit_molding_list(list, false)) {
                drop(list);
                continue;
            }
            tag = stored_room(index);
            put(tag, "moldingList", list);
        }
        unset(tag, "moldings");
        any = true;
    }
    return any;
}
static void rooms_dialog(int index, bool covers, bool reset) {
    if (!can_trim(index)) {
        notice(L"Select an unlocked room first.");
        return;
    }
    if (reset) {
        if (apply_room_moldings(NULL))
            changed(true);
        return;
    }
    int n = selection_count(), rooms = 0;
    for (int i = 0; i < n; i++)
        if (can_trim(room_index(selected_at(i))))
            rooms++;
    if (covers) {
        Json *list = copy(get(app.faces.room[index].tag, "wallCoverings"));
        if (!list)
            list = node(ARRAY);
        if (edit_molding_list(list, true)) {
            for (int i = 0; i < (n ? n : 1); i++) {
                int r = n ? room_index(selected_at(i)) : index;
                if (can_trim(r)) {
                    Json *tag = stored_room(r);
                    if (count(list))
                        put(tag, "wallCoverings", copy(list));
                    else
                        unset(tag, "wallCoverings");
                }
            }
            changed(true);
        }
        drop(list);
        return;
    }
    Json *form = node(OBJECT), *profiles = get(trim_data(app.lib), "profiles");
    const wchar_t *labels[] = {L"Base molding", L"Chair rail", L"Crown molding"};
    Setting f[4] = {0};
    Json *rows[3];
    for (int k = 0; k < 3; k++) {
        rows[k] = node(ARRAY);
        setstr(list_row(rows[k], "No change", NULL), "id", "keep");
        setstr(list_row(rows[k], "Room type default", NULL), "id", "default");
        setstr(list_row(rows[k], "None", NULL), "id", "none");
        EACH (profiles, j) {
            Json *pr = at(profiles, j);
            if (profile_kind(pr) == k)
                setstr(list_row(rows[k], text(pr, "label"), NULL), "id", id(pr));
        }
        setstr(form, types[k], "keep");
        f[k] = (Setting){L"Moldings", types[k], labels[k], CHOICE, 0, 0, 0, NULL, rows[k]};
    }
    f[3] = (Setting){L"Moldings", "_individual", L"Edit individual moldings", CHECK_BOX};
    wchar_t title[96] = L"Room Moldings";
    if (rooms > 1)
        swprintf_s(title, COUNT(title), L"Moldings of %d Rooms", rooms);
    Inspector ui = {title, form, f, rooms > 1 ? 3 : 4};
    if (inspect_settings(&ui) && apply_room_moldings(form))
        changed(true);
    for (int k = 0; k < 3; k++)
        drop(rows[k]);
    drop(form);
}
typedef struct {
    DialogLayout layout;
    Json *points;
    HWND grid;
    int n;
    bool *hidden, busy;
} EdgeSelection;
static double edge_length(Json *points, int k) {
    if (k < 0 || k >= count(points))
        return 0;
    V a = xy(at(points, k)), b = xy(at(points, (k + 1) % count(points)));
    return dist(a, b);
}
static int edge_count(Json *points, bool closed) {
    int n = count(points);
    return n < 2 ? 0 : closed && n >= 3 ? n : n - 1;
}
static void edge_text(Json *points, bool *hidden, int n, char out[128]) {
    int shown = 0;
    double total = 0;
    for (int i = 0; i < n; i++)
        if (!hidden[i]) {
            shown++;
            total += edge_length(points, i);
        }
    char length0[64];
    plan_length(length0, total, plan());
    snprintf(out, 128, "%d of %d edges, %s", shown, n, length0);
}
static void draw_edges(EdgeSelection *e, HDC dc, RECT r) {
    theme_fill(dc, &r, ui_palette.field);
    Bounds b = {0};
    Json *points = e->points;
    EACH (points, i)
        include(&b, xy(at(points, i)));
    if (!b.valid)
        return;
    int saved = SaveDC(dc);
    int selected0 = ListView_GetNextItem(e->grid, -1, LVNI_SELECTED);
    double scale = fmin((r.right - r.left - 44.) / fmax(1, b.hi.x - b.lo.x),
                        (r.bottom - r.top - 44.) / fmax(1, b.hi.y - b.lo.y));
    V mid = mul(add(b.lo, b.hi), .5), center = v((r.left + r.right) * .5, (r.bottom + r.top) * .5);
    IntersectClipRect(dc, r.left, r.top, r.right, r.bottom);
    HPEN hidden = CreatePen(PS_DOT, 1, ui_palette.muted), normal = CreatePen(PS_SOLID, 2, ui_palette.text),
         active = CreatePen(PS_SOLID, 4, ui_palette.accent);
    SelectObject(dc, (HFONT)SendMessageW(e->grid, WM_GETFONT, 0, 0));
    SetBkMode(dc, TRANSPARENT);
    for (int k = 0; k <= e->n; k++) {
        bool last = k == e->n;
        int i = last ? selected0 : k;
        if (i < 0 || i >= e->n || (!last && i == selected0))
            continue;
        V a = add(center, mul(sub(xy(at(points, i)), mid), scale)),
          b0 = add(center, mul(sub(xy(at(points, (i + 1) % count(points))), mid), scale));
        SelectObject(dc, last ? active : e->hidden[i] ? hidden : normal);
        MoveToEx(dc, (int)round(a.x), (int)round(a.y), NULL);
        LineTo(dc, (int)round(b0.x), (int)round(b0.y));
        if (last || (e->n <= 40 && dist(a, b0) > 34)) {
            SetTextColor(dc, last ? ui_palette.accent : ui_palette.muted);
            wchar_t name[32];
            swprintf(name, COUNT(name), L"%d", i + 1);
            V pos = add(mul(add(a, b0), .5), mul(perp(unit(sub(b0, a))), 13));
            RECT box = {(LONG)pos.x - 34, (LONG)pos.y - 10, (LONG)pos.x + 34, (LONG)pos.y + 10};
            DrawTextW(dc, name, -1, &box, DT_CENTER | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX);
        }
    }
    RestoreDC(dc, saved);
    DeleteObject(active);
    DeleteObject(normal);
    DeleteObject(hidden);
}
static void edge_update(HWND h, EdgeSelection *e) {
    char text0[128];
    wchar_t label[128];
    edge_text(e->points, e->hidden, e->n, text0);
    wide(label, COUNT(label), text0);
    SetDlgItemTextW(h, 14, label);
    InvalidateRect(GetDlgItem(h, 11), NULL, FALSE);
}
static void edge_columns(HWND list) {
    const wchar_t *columns[] = {L"Edge", L"Length"};
    const int widths[] = {44, 56};
    fit_report_columns(list, columns, widths, 2);
}
static INT_PTR CALLBACK edge_dialog(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    EdgeSelection *e = (EdgeSelection *)GetWindowLongPtrW(h, DWLP_USER);
    if (msg == WM_INITDIALOG) {
        static const DialogAnchor anchors[] = {{10, GROW_Y},
                                               {11, GROW_X | GROW_Y},
                                               {12, MOVE_Y},
                                               {13, MOVE_Y},
                                               {14, MOVE_Y | GROW_X},
                                               {IDOK, MOVE_X | MOVE_Y},
                                               {IDCANCEL, MOVE_X | MOVE_Y}};
        e = (EdgeSelection *)lp;
        SetWindowLongPtrW(h, DWLP_USER, lp);
        HWND list = e->grid = GetDlgItem(h, 10);
        e->busy = true;
        init_dialog_layout(h, &e->layout, anchors, COUNT(anchors));
        ListView_SetExtendedListViewStyle(list, LVS_EX_FULLROWSELECT | LVS_EX_CHECKBOXES | LVS_EX_LABELTIP |
                                                    LVS_EX_DOUBLEBUFFER);
        edge_columns(list);
        ListView_SetItemCount(list, e->n);
        for (int i = 0; i < e->n; i++) {
            wchar_t name[24], length0[96];
            swprintf(name, COUNT(name), L"%d", i + 1);
            trim_length(length0, edge_length(e->points, i));
            const wchar_t *cells[] = {name, length0};
            report_row(list, cells, 2);
            ListView_SetCheckState(list, i, !e->hidden[i]);
        }
        ListView_SetItemState(list, 0, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
        e->busy = false;
        edge_update(h, e);
        return TRUE;
    }
    if (!e)
        return FALSE;
    if (size_dialog(h, &e->layout, msg, wp, lp)) {
        if (msg == WM_SIZE)
            edge_columns(e->grid);
        return TRUE;
    }
    if (msg == WM_DRAWITEM && wp == 11) {
        DRAWITEMSTRUCT *di = (DRAWITEMSTRUCT *)lp;
        draw_edges(e, di->hDC, di->rcItem);
        return TRUE;
    }
    if (msg == WM_NOTIFY && wp == 10 && !e->busy) {
        NMLISTVIEW *v0 = (NMLISTVIEW *)lp;
        if (v0->hdr.code == LVN_ITEMCHANGED && (v0->uChanged & LVIF_STATE) && v0->iItem >= 0 &&
            v0->iItem < e->n) {
            e->hidden[v0->iItem] = ListView_GetCheckState(e->grid, v0->iItem) == 0;
            edge_update(h, e);
        }
    }
    if (msg != WM_COMMAND)
        return FALSE;
    int cmd = LOWORD(wp);
    if (cmd == IDOK || cmd == IDCANCEL) {
        EndDialog(h, cmd == IDOK);
        return TRUE;
    }
    if (cmd == 12 || cmd == 13) {
        e->busy = true;
        for (int i = 0; i < e->n; i++) {
            e->hidden[i] = cmd == 13;
            ListView_SetCheckState(e->grid, i, cmd == 12);
        }
        e->busy = false;
        edge_update(h, e);
        return TRUE;
    }
    return FALSE;
}
typedef struct {
    Json *draft;
    char summary[128], courses[96];
} PathOptions;
static void path_summary(PathOptions *p, Json *changes) {
    Json *pts = get(p->draft, "pts"), *skip = get(get(changes, "skip") ? changes : p->draft, "skip");
    int n = edge_count(pts, option(changes, "closed", flag(p->draft, "closed")));
    bool *hidden = edge_flags(skip, n);
    edge_text(pts, hidden, n, p->summary);
    free(hidden);
    int size = count(get(get(changes, "items") ? changes : p->draft, "items"));
    snprintf(p->courses, sizeof p->courses, "%d molding%s", size, size == 1 ? "" : "s");
}
static void path_edited(HWND h, Json *edits, void *context) {
    PathOptions *p = context;
    Json *draft = p->draft;
    if (flag(edits, "_profiles")) {
        unset(edits, "_profiles");
        Json *items = copy(get(get(edits, "items") ? edits : draft, "items"));
        if (!items)
            items = node(ARRAY);
        if (trim_list(h, items, false, true))
            put(edits, "items", items);
        else
            drop(items);
    }
    if (flag(edits, "_edges")) {
        unset(edits, "_edges");
        Json *pts = get(draft, "pts");
        int n = edge_count(pts, option(edits, "closed", flag(draft, "closed")));
        EdgeSelection e = {
            .points = pts, .n = n, .hidden = edge_flags(get(get(edits, "skip") ? edits : draft, "skip"), n)};
        if (native_dialog(app.instance, MAKEINTRESOURCEW(227), h, edge_dialog, (LPARAM)&e) == 1) {
            Json *skip = put(edits, "skip", node(ARRAY));
            for (int i = 0; i < n; i++)
                if (e.hidden[i])
                    push_number(skip, i);
        }
        free(e.hidden);
    }
    if (flag(edits, "_allEdges")) {
        unset(edits, "_allEdges");
        put(edits, "skip", node(ARRAY));
    }
    path_summary(p, edits);
    refresh_inspector_field(h, "_length");
    refresh_inspector_field(h, "_courses");
    enable_inspector_field(h, "_allEdges", count(get(get(edits, "skip") ? edits : draft, "skip")) > 0);
}
bool trim_specification(Json *o) {
    if (!o || !SAME(entity_group(plan(), o), "moldingPolylines"))
        return false;
    Json *draft = copy(o), *materials = finish_choices("Use molding default", "");
    if (!get(draft, "material"))
        setstr(draft, "material", "");
    PathOptions context = {.draft = draft};
    path_summary(&context, NULL);
    const Setting f[] = {{L"Path", "height", L"Height above floor", DISTANCE, 0, -1200, 1200},
                         {L"Path", "material", L"Material", CHOICE, 0, 0, 0, NULL, materials},
                         {L"Path", "flip", L"Reverse profile side", CHECK_BOX},
                         {L"Path", "_length", L"Molding length", READ_FIELD, 0, 0, 0, context.summary},
                         {L"Path", "_edges", L"Edges", ACTION_FIELD, 0, 0, 0, "Choose Edges..."},
                         {L"Path", "_allEdges", L"Visibility", ACTION_FIELD, 0, 0, 0, "Molding on Every Edge"},
                         {L"Path", "_courses", L"Profiles", READ_FIELD, 0, 0, 0, context.courses},
                         {L"Path", "_profiles", L"Moldings", ACTION_FIELD, 0, 0, 0, "Edit Moldings..."},
                         {L"Path", "closed", L"Closed path", CHECK_BOX}};
    Inspector ui = {L"Molding Polyline",   draft, f, COUNT(f) - (count(get(o, "pts")) < 3), .context = &context,
                    .on_edit = path_edited};
    if (inspect_settings(&ui)) {
        merge_fields(o, draft);
        if (!count(get(o, "skip")))
            unset(o, "skip");
        const char *m = text(draft, "material");
        if (!*m)
            unset(o, "material");
        changed(strncmp(m, "user:", 5) || catalog_install(plan(), catalog_material(plan(), m)));
    }
    drop(draft);
    release_finish_choices(materials);
    return true;
}
typedef struct {
    Json *options, *current;
} MoldingChoice;
static void conversion_height(HWND h, Json *edits, void *context) {
    MoldingChoice *d = context;
    if (!get(edits, "source"))
        return;
    Json *option0 = find_id(d->options, text(edits, "source"));
    if (!option0 || option0 == d->current)
        return;
    d->current = option0;
    if (get(option0, "height")) {
        setnum(edits, "height", num(option0, "height"));
        refresh_inspector_field(h, "height");
    }
}
static void convert_room(int idx) {
    if (!can_trim(idx)) {
        notice(L"Select an unlocked room and check the Rooms and Moldings layers.");
        return;
    }
    Json *p = plan(), *tag = app.faces.room[idx].tag, *list = room_moldings(app.lib, p, tag),
         *rows = node(ARRAY);
    Scene s = {.lib = app.lib, .plan = p, .level = floor_data(), .faces = &app.faces, .room = idx};
    // The original list index matters when other profiles are above the
    // ceiling or have no wall left to follow at their height.
    EACH (list, i) {
        Json *item = at(list, i);
        Section x = section(&s, item, NULL);
        if (!x.n)
            continue;
        Runs runs = room_runs(&s, x.bottom, x.top, NULL);
        bool placed = runs.count > 0;
        release_runs(&runs);
        if (!placed)
            continue;
        char key[32], label[256];
        snprintf(key, sizeof key, "%d", i);
        snprintf(label, sizeof label, "%s - %s", names[kind_index(item)], text(x.profile, "label"));
        Json *row = list_row(rows, label, NULL);
        setstr(row, "id", key);
        setnum(row, "height", x.z - room_floor_offset(tag));
        setnum(row, "source", i);
    }
    setstr(list_row(rows, "Blank molding", NULL), "id", "blank");
    Json *opt = node(OBJECT);
    setstr(opt, "source", id(at(rows, 0)));
    setnum(opt, "height", num(at(rows, 0), "height"));
    MoldingChoice ctx = {rows, at(rows, 0)};
    const Setting fields[] = {
        {L"Convert Molding", "source", L"Convert molding", CHOICE, 0, 0, 0, NULL, rows},
        {L"Convert Molding", "height", L"Height above room floor", DISTANCE, 0, -600, 1200}};
    Inspector ui = {.title = L"Make Room Molding Polyline",
                    .target = opt,
                    .fields = fields,
                    .count = COUNT(fields),
                    .on_edit = conversion_height,
                    .context = &ctx};
    if (inspect_settings(&ui)) {
        int start = count(get(p, "moldingPolylines"));
        Json *choice = find_id(rows, text(opt, "source"));
        int item = (int)number(choice, "source", -1);
        Json *path = molding_room_path(p, floor_data(), &app.faces, idx, num(opt, "height"), item);
        if (path) {
            select_one(path);
            Json *paths = get(p, "moldingPolylines");
            for (int j = start + 1; j < count(paths); j++)
                toggle_selection(at(paths, j));
            changed(true);
        } else
            notice(L"No visible molding runs at this height.");
    }
    drop(opt);
    drop(rows);
    drop(list);
}
static Json *line_profile(void) {
    const char *name = text(app.tool_options, "profile");
    if (!*name)
        name = "board-1x4";
    Json *pr = profile_by_id(app.lib, name);
    return profile_item(pr, profile_kind(pr), num(pr, "size"), 0);
}
static void create_molding(Json *q, bool closed) {
    Json *item = line_profile(), *o = make_path(plan(), floor_data(), copy(q), closed, 0, item);
    drop(item);
    select_one(o);
    changed(true);
}
bool molding_draw(V a, V b) {
    bool closed = app.variant == MOLD_PATH;
    if (!closed && app.variant != MOLD_LINE)
        return false;
    if (layer_locked("moldings") || (closed ? fabs(a.x - b.x) < 1 || fabs(a.y - b.y) < 1 : dist(a, b) < 1))
        return true;
    Json *q = node(ARRAY);
    if (closed) {
        double x0 = fmin(a.x, b.x), y0 = fmin(a.y, b.y), x1 = fmax(a.x, b.x), y1 = fmax(a.y, b.y);
        push(q, point(v(x0, y0)));
        push(q, point(v(x1, y0)));
        push(q, point(v(x1, y1)));
        push(q, point(v(x0, y1)));
    } else {
        push(q, point(a));
        push(q, point(b));
    }
    create_molding(q, closed);
    drop(q);
    return true;
}
static bool change_profile(Json *level, Room *room, Json *o, int index, Json *pr, bool all) {
    if (!o && room)
        o = room->tag;
    if (layer_locked("moldings") || item_locked(o) || ((!o || !get(o, "pts")) && layer_locked("rooms")))
        return false;
    Json *draft = o ? NULL : node(OBJECT);
    bool ok = replace_moldings(plan(), o ? o : draft, index, pr, all) > 0;
    if (ok && draft && room) {
        o = tag_of(plan(), level, room);
        put(o, "moldingList", copy(get(draft, "moldingList")));
    }
    drop(draft);
    if (!ok || !o)
        return false;
    select_one(o);
    changed(true);
    return true;
}
bool molding_hit(PaintHit hit) {
    if (hit.molding < 1 || !hit.level)
        return false;
    Json *pr = profile_by_id(app.lib, text(app.tool_options, "profile"));
    if (!pr)
        return false;
    if (hit.owner)
        return change_profile(hit.level, NULL, hit.owner, hit.molding - 1, pr, false);
    if (hit.room < 0)
        return false;
    Faces f = detect(plan(), id(hit.level));
    bool ok = hit.room < f.n && change_profile(hit.level, f.room + hit.room, NULL, hit.molding - 1, pr, false);
    free_faces(&f);
    return ok;
}
bool molding_click(V pos) {
    if (corner_tool()) {
        if (layer_locked("corner-trim")) {
            status();
            return true;
        }
        Json *last = NULL;
        if (place_corner_trims(plan(), floor_data(), &app.faces, app.variant == TRIM_QUOIN, &pos, &last) > 0) {
            select_one(last);
            changed(true);
        } else if (last) {
            select_one(last);
            redraw();
        } else
            notice(L"Click near the intersection of two walls.");
        return true;
    }
    if (app.variant != MOLD_REPLACE)
        return false;
    Json *pr = profile_by_id(app.lib, text(app.tool_options, "profile")), *o = pick_molding(pos);
    bool path = o != NULL;
    int r = path ? -1 : room_at(&app.faces, pos);
    if (!pr || (!path && r < 0)) {
        if (app.status)
            SetWindowTextW(app.status, L"Click inside a room or on a molding path.");
        return true;
    }
    Room *room = path ? NULL : app.faces.room + r;
    if (room)
        o = room->tag;
    if ((room && (!object_visible(plan(), o, "rooms", false) || layer_locked("rooms"))) || item_locked(o) ||
        layer_locked("moldings")) {
        if (app.status)
            SetWindowTextW(app.status, L"Choose a visible, unlocked room or molding.");
        return true;
    }
    int k = path && count(get(o, "items")) == 1 ? 1 : 0;
    if (keydown(VK_SHIFT)) {
        Json *list = path ? copy(get(o, "items")) : room_moldings(app.lib, plan(), o);
        if (!count(list)) {
            drop(list);
            if (app.status)
                SetWindowTextW(app.status, L"This room or path has no moldings.");
            return true;
        }
        Json *rows = node(ARRAY);
        list_row(rows, "All profiles of the same type", names[profile_kind(pr)]);
        item_rows(rows, list);
        k = choose_item(NULL, L"Replace Moldings", rows, k, L"Replace");
        drop(list);
        drop(rows);
    }
    if (k >= 0 && !change_profile(floor_data(), room, o, k - 1, pr, k == 0) && app.status)
        SetWindowTextW(app.status, L"No matching moldings need replacement. Shift-click to choose a profile.");
    return true;
}
bool molding_command(int cmd) {
    if (cmd < TRIM_BOARDS || cmd > MOLD_COVERINGS)
        return false;
    if (cmd == MOLD_DEFAULTS)
        molding_default_page(NULL);
    else if (cmd == MOLD_ROOMS || cmd == MOLD_RESET || cmd == MOLD_COVERINGS)
        rooms_dialog(selected_room(), cmd == MOLD_COVERINGS, cmd == MOLD_RESET);
    else if (cmd == MOLD_ROOM_PATH)
        convert_room(selected_room());
    else if (cmd == MOLD_REPORT) {
        Json *rows = molding_table(plan());
        if (count(get(rows, "rows")))
            show_report(rows);
        else
            notice(L"No moldings on this plan.");
        drop(rows);
    } else if (cmd == TRIM_BOARDS || cmd == TRIM_QUOINS) {
        if (layer_locked("corner-trim"))
            return true;
        if (place_corner_trims(plan(), floor_data(), &app.faces, cmd == TRIM_QUOINS, NULL, NULL))
            changed(true);
        else
            notice(L"No untrimmed exterior corners found.");
    } else if (cmd == TRIM_BOARD || cmd == TRIM_QUOIN) {
        if (app.view != PLAN_VIEW)
            show_view(PLAN_VIEW);
        start_variant(SELECT_TOOL, cmd, NULL);
    } else if (cmd == MOLD_REPLACE || cmd == MOLD_LINE || cmd == MOLD_PATH) {
        Json *pr = choose_profile();
        if (pr) {
            Json *options = node(OBJECT);
            setstr(options, "profile", id(pr));
            if (cmd == MOLD_PATH)
                start_variant(RECT_TOOL, cmd, options);
            else
                start_variant(cmd == MOLD_LINE ? LINE_TOOL : SELECT_TOOL, cmd, options);
        }
    }
    return true;
}
