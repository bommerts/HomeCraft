#include "desktop.h"
#include <wctype.h>

// Signed spacing in inches gives hatch direction. Concrete and block use both directions.
double wall_layer_hatch(const char *material0) {
    if (!strncmp(material0, "block", 5) || !strncmp(material0, "concrete", 8))
        return 3;
    if (!strncmp(material0, "brick", 5))
        return 1.5;
    if (!strncmp(material0, "stone", 5) || SAME(material0, "flagstone"))
        return -2.25;
    return 0;
}

double type_width(Json *type) {
    double width = 0;
    Json *layers = get(type, "layers");
    EACH (layers, i)
        width += num(at(layers, i), "thickness");
    return width;
}
double wall_top(Json *w, double distance) {
    double start = num(w, "height"), end = number(w, "heightB", start);
    return start + (end - start) * clamp(distance / fmax(.001, length(vec(w))), 0, 1);
}
static Json *wall_default(Json *p, bool interior) {
    Json *types = get(p, "wallTypes"), *s = settings(p);
    const char *key = interior ? "interiorWallType" : "exteriorWallType";
    Json *base = find_id(types, text(s, key));
    if (!base)
        base = find_id(types, interior ? "interior-4" : "siding-6");
    if (!base)
        EACH (types, i) {
            if (is(at(types, i), "use", interior ? "interior" : "exterior") || !*text(at(types, i), "use") ||
                is(at(types, i), "use", "other")) {
                base = at(types, i);
                break;
            }
        }
    if (!base)
        base = at(types, 0);
    if (base && !is(s, key, id(base)))
        setstr(s, key, id(base));
    return base;
}
static void normalize_curve(Json *w) {
    Json *c = get(w, "curve");
    if (!c)
        return;
    V center = v(number(c, "cx", NAN), number(c, "cy", NAN));
    double radius = num(c, "r");
    if (!*id(c) || radius <= 0 || !isfinite(center.x + center.y) ||
        fabs(dist(pt(w, "a"), center) - radius) >= .75 || fabs(dist(pt(w, "b"), center) - radius) >= .75)
        unset(w, "curve");
    else if (get(c, "facet") && num(c, "facet") <= 0)
        unset(c, "facet");
}
/* A saved plan may store facets in either direction and in any order. */
bool curve_chain(Json *p, Json *w, CurveChain *chain) {
    *chain = (CurveChain){0};
    Json *walls = get(p, "walls"), *curve = get(w, "curve");
    if (!*id(curve))
        return false;
    Json *parts[360];
    bool used[360] = {0};
    int n = 0;
    EACH (walls, i) {
        Json *o = at(walls, i);
        if (is(o, "levelId", text(w, "levelId")) && is(get(o, "curve"), "id", id(curve))) {
            if (n >= COUNT(parts))
                return false;
            parts[n++] = o;
        }
    }
    if (!n)
        return false;
    V start = pt(parts[0], "a");
    bool found = false;
    for (int i = 0; i < n && !found; i++) {
        for (int k = 0; k < 2; k++) {
            V q = pt(parts[i], k ? "b" : "a");
            bool joint = false;
            for (int j = 0; j < n && !joint; j++)
                if (j != i && (dist(q, pt(parts[j], "a")) < .01 || dist(q, pt(parts[j], "b")) < .01))
                    joint = true;
            if (!joint) {
                start = q;
                found = true;
                break;
            }
        }
    }
    V cursor = start;
    chain->center = v(num(curve, "cx"), num(curve, "cy"));
    chain->radius = num(curve, "r");
    chain->points[0] = start;
    for (int k = 0; k < n; k++) {
        int index = -1;
        for (int i = 0; i < n; i++)
            if (!used[i] && (dist(cursor, pt(parts[i], "a")) < .01 || dist(cursor, pt(parts[i], "b")) < .01)) {
                index = i;
                break;
            }
        if (index < 0)
            return false;
        used[index] = true;
        Json *part = parts[index];
        chain->parts[k] = part;
        chain->reverse[k] = dist(cursor, pt(part, "b")) < .01;
        V next = pt(part, chain->reverse[k] ? "a" : "b");
        V x = sub(cursor, chain->center), y = sub(next, chain->center);
        chain->sweep += atan2(cross(x, y), dot(x, y));
        chain->points[k + 1] = cursor = next;
    }
    chain->count = n;
    return true;
}

static bool layered_wall(Json *w) {
    return !*text(w, "kind") || is(w, "kind", "wall") || is(w, "kind", "interior") || is(w, "kind", "exterior");
}
bool has_wall_layers(Json *p, Json *wall) {
    if (!get(wall, "a") || !get(wall, "b") || !get(wall, "thickness") || get(wall, "n"))
        return false;
    return *text(wall, "typeId") ? find_id(get(p, "wallTypes"), text(wall, "typeId")) != NULL
                                 : layered_wall(wall);
}
static void clean_types(Json *types) {
    for (int i = count(types) - 1; i >= 0; i--) {
        Json *t = at(types, i);
        if (t->kind != OBJECT) {
            remove_at(types, i);
            continue;
        }
        if (!*id(t) || find_id(types, id(t)) != t) {
            char name[64];
            int k = i;
            do
                snprintf(name, sizeof name, "wt-%d", ++k);
            while (find_id(types, name));
            setstr(t, "id", name);
        }
        if (!is(t, "use", "interior") && !is(t, "use", "exterior") && !is(t, "use", "foundation") &&
            !is(t, "use", "railing") && !is(t, "use", "other"))
            unset(t, "use");
        if (!*text(t, "name"))
            setstr(t, "name", "Wall Type");
        Json *layers = get(t, "layers");
        if (!layers || layers->kind != ARRAY)
            layers = put(t, "layers", node(ARRAY));
        for (int j = count(layers) - 1; j >= 0; j--)
            if (at(layers, j)->kind != OBJECT)
                remove_at(layers, j);
        if (!count(layers)) {
            Json *l = push(layers, node(OBJECT));
            setnum(l, "thickness", 4.5);
            setstr(l, "name", "Wall");
        }
        EACH (layers, j) {
            Json *l = at(layers, j);
            if (!*text(l, "name"))
                setstr(l, "name", "Layer");
            if (!*text(l, "material"))
                setstr(l, "material", "default");
            if (number(l, "thickness", -1) < 0)
                setnum(l, "thickness", .5);
            if (!is(l, "role", "cladding") && !is(l, "role", "framing") && !is(l, "role", "air"))
                setstr(l, "role", "standard");
            if (!is(l, "role", "framing")) {
                unset(l, "stud");
                unset(l, "spacing");
            }
        }
        double index = num(t, "main");
        if (!get(t, "main") || index < 0 || index >= count(layers) || floor(index) != index)
            setnum(t, "main", 0);
    }
}
static bool indoor(Json *p, const Faces *faces, int i) {
    if (i < 0 || i >= faces->n)
        return false;
    const char *k = room_kind(app.lib, p, faces->room[i].tag);
    return !SAME(k, "exterior") && !SAME(k, "porch");
}
static int wall_position(Json *p, Json *w, const Faces *faces, bool *interior) {
    double longest = 0;
    int sign = 0;
    bool found = false;
    *interior = true;
    for (int i = 0; i < faces->edges; i++) {
        Stretch e = faces->edge[i];
        if (e.wall != w)
            continue;
        found = true;
        bool left = indoor(p, faces, e.left), right = indoor(p, faces, e.right);
        if (left && right)
            continue;
        *interior = false;
        double len = dist(e.a, e.b);
        if (left != right && len > longest + 1e-9) {
            longest = len;
            sign = left ? -1 : 1;
        }
    }
    if (!found) {
        V middle = mul(add(pt(w, "a"), pt(w, "b")), .5);
        V side = mul(perp(unit(vec(w))), num(w, "thickness") * .5 + 3);
        bool left = indoor(p, faces, room_at(faces, add(middle, side)));
        bool right = indoor(p, faces, room_at(faces, sub(middle, side)));
        *interior = left && right;
        if (left != right)
            sign = left ? -1 : 1;
    }
    return sign;
}
static void orient_layers(Json *w, int side, bool interior, bool fresh) {
    if (side) {
        const char *name = side > 0 ? "left" : "right";
        if (fresh || !is(w, "extSide", name)) {
            if (side < 0)
                setbool(w, "reverseLayers", true);
            else
                unset(w, "reverseLayers");
            setstr(w, "extSide", name);
        }
    } else if (interior)
        unset(w, "extSide");
}
void orient_wall_layers(Json *p, Json *w, const Faces *faces) {
    bool interior;
    int side = wall_position(p, w, faces, &interior);
    orient_layers(w, side, interior, true);
}
static bool valid_alignment(Json *o) {
    return is(o, "align", "exterior") || is(o, "align", "interior") || is(o, "align", "center") ||
           is(o, "align", "main-inside") || is(o, "align", "main-outside");
}
static void normalize_wall(Json *p, Json *w, Faces *f, Json *outer, Json *inner, bool by_location) {
    Json *types = get(p, "wallTypes"), *type = find_id(types, text(w, "typeId"));
    bool layered = layered_wall(w);
    if (!layered) {
        unset(w, "pony");
        if (get(w, "typeAuto") || !type || is(w, "kind", "divider") || is(w, "kind", "slab-footing") ||
            is(w, "kind", "railing") || is(w, "kind", "deck-railing")) {
            unset(w, "typeId");
            unset(w, "typeAuto");
            unset(w, "extSide");
            return;
        }
    }
    bool interior = false;
    int side = wall_position(p, w, f, &interior);
    Json *preferred = interior ? inner : outer;
    double width = num(w, "thickness");
    if (layered && ((!type && get(w, "typeId")) || by_location))
        setstr(w, "typeAuto", "position");
    if (!type && !get(w, "typeAuto")) {
        if (fabs(width - type_width(inner)) <= .001 && fabs(type_width(outer) - type_width(inner)) > .001)
            setstr(w, "typeAuto", "interior");
        else if (fabs(width - type_width(outer)) <= .001 || fabs(width - type_width(preferred)) <= .001)
            setstr(w, "typeAuto", "position");
    }
    bool fresh = !type;
    if (get(w, "typeAuto")) {
        Json *want = is(w, "typeAuto", "interior") ? inner : is(w, "typeAuto", "exterior") ? outer : preferred;
        if (want != type) {
            type = want;
            fresh = true;
        }
    }
    if (!type)
        type = preferred;
    if (type && (!fresh || !get(w, "typeAuto")) && fabs(width - type_width(type)) > .001) {
        Json *sized = sized_wall_type(p, type, width);
        if (!sized)
            return;
        type = sized;
        unset(w, "typeAuto");
    }
    if (type) {
        if (!is(w, "typeId", id(type)))
            setstr(w, "typeId", id(type));
        double target = type_width(type);
        if (target > 0 && fabs(target - width) > .001)
            setnum(w, "thickness", target);
    }
    orient_layers(w, side, interior, false);
    Json *pony = get(w, "pony");
    if (pony && pony->kind != OBJECT)
        unset(w, "pony");
    else if (pony) {
        if (!find_id(types, text(pony, "lowerTypeId")))
            setstr(pony, "lowerTypeId", id(type));
        setnum(pony, "height", clamp(number(pony, "height", 36), 1, fmax(1, num(w, "height") - 1)));
        if (is(pony, "align", "main"))
            setstr(pony, "align", "main-inside");
        if (!flag(pony, "cap"))
            unset(pony, "cap");
        if (!valid_alignment(pony))
            unset(pony, "align");
    }
}
void normalize_wall_types(Json *p, bool loading, bool legacy) {
    Json *types = get(p, "wallTypes"), *walls = get(p, "walls"), *s = settings(p);
    EACH (walls, j)
        normalize_curve(at(walls, j));
    bool supplied = types && types->kind == ARRAY;
    if (loading && !supplied) {
        types = NULL;
        EACH (walls, i) {
            Json *w = at(walls, i);
            if (layered_wall(w)) {
                unset(w, "typeId");
                unset(w, "typeAuto");
            }
        }
    }
    if (loading) {
        Json *builtin = get(get(find_id(get(app.lib.data, "templates"), "blank"), "plan"), "wallTypes");
        if (supplied)
            clean_types(types);
        if ((!supplied || !count(types)) && count(builtin))
            types = put(p, "wallTypes", copy(builtin));
        Json *glass = find_id(builtin, "glass-wall");
        if (glass && count(types) && !find_id(types, "glass-wall"))
            push(types, copy(glass));
    }
    if (!types || types->kind != ARRAY || !count(types))
        return;
    Json *outer = wall_default(p, false), *inner = wall_default(p, true);
    if (!outer || !inner)
        return;
    if (type_width(outer) > .001)
        setnum(s, "exteriorWallThickness", type_width(outer));
    if (type_width(inner) > .001)
        setnum(s, "interiorWallThickness", type_width(inner));
    Json *levels = get(p, "levels");
    EACH (levels, k) {
        const char *level = id(at(levels, k));
        Faces f = detect(p, level);
        if (!f.limited)
            EACH (walls, i) {
                Json *w = at(walls, i);
                if (is(w, "levelId", level))
                    normalize_wall(p, w, &f, outer, inner, loading && !legacy && !supplied);
            }
        free_faces(&f);
    }
}

static double main_face(Json *type, bool inside_layer) {
    Json *layers = get(type, "layers");
    int stop = (int)clamp(num(type, "main"), 0, count(layers) - 1) + inside_layer;
    double offset = 0;
    for (int i = 0; i < stop; i++)
        offset += fmax(0, num(at(layers, i), "thickness"));
    return offset;
}
double pony_offset(Json *p, Json *w, Json *lower) {
    Json *pony = get(w, "pony"), *upper = find_id(get(p, "wallTypes"), text(w, "typeId"));
    double width = num(w, "thickness"), size = type_width(lower);
    if (size <= 0)
        return 0;
    bool main_in = is(pony, "align", "main-inside") || is(pony, "align", "main");
    bool main_out = is(pony, "align", "main-outside");
    double setback = width - size;
    if ((main_in || main_out) && upper) {
        double full = type_width(upper);
        setback = main_face(upper, main_in) * (full > 0 ? width / full : 1) - main_face(lower, main_in);
    } else if (main_out || is(pony, "align", "exterior"))
        setback = 0;
    else if (is(pony, "align", "center"))
        setback = (width - size) * .5;
    double offset = (width - size) * .5 - setback;
    return flag(w, "reverseLayers") ? -offset : offset;
}

static V rounded(V q) {
    return v(round(q.x * 1000) / 1000, round(q.y * 1000) / 1000);
}
static Json *pony_defaults(Json *p, Json *wall, double height, bool glass) {
    Json *s = settings(p), *types = get(p, "wallTypes"), *def = get(s, "ponyDefaults");
    if (!def)
        def = get(s, "pony");
    bool exterior = !wall || *text(wall, "extSide");
    Json *lower = find_id(types, text(def, "lowerTypeId"));
    if (!lower)
        lower = find_id(types, "stone-8");
    if (!lower)
        lower = wall_default(p, false);
    if (!exterior && find_id(types, text(wall, "typeId")))
        lower = find_id(types, text(wall, "typeId"));
    if (glass)
        lower = wall_default(p, true);
    Json *out = node(OBJECT);
    double split = number(def, "height", 36);
    setnum(out, "height", fmin(fmax(1, height - 12), glass || split < 1 ? 36 : split));
    setstr(out, "lowerTypeId", lower ? id(lower) : glass ? "glass-wall" : "stone-8");
    const char *align = glass ? "center" : valid_alignment(def) ? text(def, "align") : "main-inside";
    if (!SAME(align, "interior"))
        setstr(out, "align", align);
    if (glass || (exterior && option(def, "cap", true)))
        setbool(out, "cap", true);
    return out;
}
WallPreset *wall_preset(int tool, int variant) {
    if (variant == PONY_WALL || variant == CURVE_PONY)
        return &app.wall_preset[5];
    if (variant == GLASS_WALL)
        return &app.wall_preset[6];
    if (variant == GLASS_PONY)
        return &app.wall_preset[7];
    if (variant == SLAB_FOOTING)
        return &app.wall_preset[8];
    if (variant == DECK_RAIL)
        return &app.wall_preset[9];
    if (variant == DRAW_RAILING)
        return &app.wall_preset[10];
    if (variant && (variant < CURVE_EXT || variant > CURVE_HALF))
        return NULL;
    if (tool == ROOM)
        tool = EXTERIOR;
    return tool >= EXTERIOR && tool <= FOUNDATION ? &app.wall_preset[tool - EXTERIOR] : NULL;
}
int drawing_kind(int tool, int variant) {
    WallPreset *preset = wall_preset(tool, variant);
    return preset && preset->kind ? preset->kind : tool == ROOM ? EXTERIOR : tool;
}
double drawing_height(int tool, int variant) {
    WallPreset *preset = wall_preset(tool, variant);
    if (preset && preset->height > 0)
        return preset->height;
    if (variant == SLAB_FOOTING)
        return number(get(plan(), "foundation"), "slabEdgeDepth", 20);
    if (variant == DECK_RAIL)
        return 36;
    if (variant == DRAW_RAILING)
        return number(get(settings(plan()), "stairs"), "railHeight", 36);
    if (drawing_kind(tool, variant) == HALF_WALL)
        return 36;
    return number(floor_data(), "height", 96);
}
double drawing_width(int tool, int variant) {
    WallPreset *preset = wall_preset(tool, variant);
    if (preset && preset->width > 0)
        return preset->width;
    tool = drawing_kind(tool, variant);
    if (variant == DECK_RAIL || variant == DRAW_RAILING)
        return 3.5;
    if (variant == SLAB_FOOTING)
        return number(get(plan(), "foundation"), "footingWidth", 16);
    if (tool == DIVIDER)
        return .1;
    if (tool == HALF_WALL)
        return 4.5;
    if (tool == FOUNDATION)
        return number(get(plan(), "foundation"), "wallThickness", 8);
    if (variant == GLASS_WALL || variant == GLASS_PONY) {
        double glass = type_width(find_id(get(plan(), "wallTypes"), "glass-wall"));
        return glass > 0 ? glass : .5;
    }
    return tool == INTERIOR ? number(settings(plan()), "interiorWallThickness", 4.5)
                            : number(settings(plan()), "exteriorWallThickness", 6);
}
static Json *wall_attributes(int tool, int variant, double *width, const char **kind) {
    Json *p = plan(), *s = settings(p), *types = get(p, "wallTypes");
    bool glass = variant == GLASS_WALL || variant == GLASS_PONY;
    *width = drawing_width(tool, variant);
    double height = drawing_height(tool, variant);
    WallPreset *preset = wall_preset(tool, variant);
    tool = drawing_kind(tool, variant);
    bool interior = tool == INTERIOR;
    *kind = "wall";
    Json *attrs = node(OBJECT);
    if (preset && preset->height > 0)
        setnum(attrs, "height", height);
    if (variant == SLAB_FOOTING) {
        *kind = "slab-footing";
        setnum(attrs, "height", height);
        setbool(attrs, "noRoomDef", true);
    } else if (tool == DIVIDER)
        *kind = "divider";
    else if (tool == HALF_WALL) {
        *kind = "railing";
        setnum(attrs, "height", height);
        setstr(ensure(attrs, "railing", OBJECT), "style", "solid");
    } else if (tool == FOUNDATION) {
        *kind = "foundation";
        if (find_id(types, "foundation-8"))
            setstr(attrs, "typeId", "foundation-8");
    } else {
        const char *type_id =
            glass ? "glass-wall" : text(s, interior ? "interiorWallType" : "exteriorWallType");
        Json *type = find_id(types, type_id);
        if (type) {
            if (preset && preset->width > 0) {
                Json *fit = sized_wall_type(p, type, *width);
                if (fit) {
                    type = fit;
                    *width = type_width(type);
                }
            }
            setstr(attrs, "typeId", id(type));
            if (!glass && (!preset || !preset->width))
                setstr(attrs, "typeAuto", interior ? "interior" : "exterior");
        }
        if (variant == PONY_WALL || variant == CURVE_PONY || variant == GLASS_PONY)
            put(attrs, "pony", pony_defaults(p, NULL, height, glass));
    }
    return attrs;
}
/* A point already on a junction stays there. Trim only a short extension
   past the inside of a wall, never a free end reached from outside. */
V trim_wall_end(V start, V end, double width) {
    Json *walls = get(plan(), "walls");
    V dir = sub(end, start), best = end;
    double nearest = INFINITY;
    EACH (walls, i) {
        Json *w = at(walls, i);
        if (!here(w))
            continue;
        V a = pt(w, "a"), b = pt(w, "b"), edge = sub(b, a);
        if (dist(closest(end, a, b), end) < .5)
            return end;
        double den = cross(dir, edge);
        if (fabs(den) < 1e-9)
            continue;
        double t = cross(sub(a, start), edge) / den, s = cross(sub(a, start), dir) / den;
        if (t <= 0 || t >= 1 || s <= 0 || s >= 1)
            continue;
        V q = add(start, mul(dir, t));
        double d = dist(q, end);
        if (d < nearest && d < fmax(1, fmax(width, num(w, "thickness")))) {
            best = rounded(q);
            nearest = d;
        }
    }
    return best;
}
typedef struct {
    double lo, hi;
} WallSpan;
static int by_start(const void *a, const void *b) {
    double d = ((const WallSpan *)a)->lo - ((const WallSpan *)b)->lo;
    return (d > 0) - (d < 0);
}
bool wall_covered(V a, V b, bool divider) {
    Json *walls = get(plan(), "walls");
    double len = dist(a, b);
    if (len < 1 || !count(walls))
        return false;
    V dir = unit(sub(b, a));
    WallSpan *list = resize(NULL, (size_t)count(walls) * sizeof *list);
    int n = 0;
    EACH (walls, i) {
        Json *w = at(walls, i);
        if (!here(w) || (!divider && is(w, "kind", "divider")))
            continue;
        V x = sub(pt(w, "a"), a), y = sub(pt(w, "b"), a);
        if (fabs(cross(x, dir)) >= .5 || fabs(cross(y, dir)) >= .5)
            continue;
        double u = dot(x, dir), v0 = dot(y, dir);
        double lo = fmax(0, fmin(u, v0)), hi = fmin(len, fmax(u, v0));
        if (hi - lo >= 1)
            list[n++] = (WallSpan){lo, hi};
    }
    qsort(list, n, sizeof *list, by_start);
    double reach = 0;
    for (int i = 0; i < n && list[i].lo <= reach + .5; i++)
        reach = fmax(reach, list[i].hi);
    free(list);
    return reach >= len - .5;
}
Json *draw_wall(V a, V b, int tool, int variant) {
    double width;
    const char *kind;
    Json *attrs = wall_attributes(tool, variant, &width, &kind);
    Json *w = wall_with(plan(), level_id(), a, b, width, kind, attrs);
    drop(attrs);
    return w;
}
int arc_points(V a, V b, V through, double facet, V points[361], V *center) {
    double sweep;
    if (dist(a, b) < 1 || fabs(cross(unit(sub(b, a)), sub(through, a))) < .5 ||
        !arc_geometry(a, through, b, center, &sweep))
        return 0;
    V u = sub(a, *center);
    if (length(u) > 1e7)
        return 0;
    int n = (int)clamp(ceil(fabs(sweep) * 180 / PI / clamp(facet, .5, 180) - 1e-9), 1, 360);
    while (n > 1 && 2 * length(u) * sin(fabs(sweep) * .5 / n) < 1.002)
        n--;
    points[0] = a;
    points[n] = b;
    for (int i = 1; i < n; i++)
        points[i] = rounded(add(*center, rotate(u, sweep * i / n)));
    return n;
}
void select_curve(Json *w) {
    Json *curve = get(w, "curve"), *walls = get(plan(), "walls");
    if (!*id(curve))
        return;
    select_one(w);
    EACH (walls, i) {
        Json *other = at(walls, i);
        if (w != other && here(other) && is(get(other, "curve"), "id", id(curve)))
            toggle_selection(other);
    }
}
bool build_curve(V a, V b, V through, double facet, int variant) {
    V q[361], center;
    int n = arc_points(a, b, through, facet, q, &center);
    int tool = variant == CURVE_INT     ? INTERIOR
               : variant == CURVE_FOUND ? FOUNDATION
               : variant == CURVE_HALF  ? HALF_WALL
                                        : EXTERIOR;
    if (!n || dist(a, center) > 1e5) {
        Json *straight = draw_wall(a, b, tool, variant);
        if (straight)
            select_one(straight);
        return straight != NULL;
    }
    double width;
    const char *kind;
    Json *attrs = wall_attributes(tool, variant, &width, &kind), *curve = put(attrs, "curve", node(OBJECT));
    static unsigned serial;
    char key[80];
    snprintf(key, sizeof key, "curve-%llu-%u", GetTickCount64(), ++serial);
    setstr(curve, "id", key);
    setnum(curve, "cx", center.x);
    setnum(curve, "cy", center.y);
    setnum(curve, "r", dist(a, center));
    setnum(curve, "facet", facet);
    bool ok = true;
    Json *first = NULL;
    for (int i = 0; i < n; i++) {
        Json *w = wall_with(plan(), level_id(), q[i], q[i + 1], width, kind, attrs);
        if (!w) {
            ok = false;
            break;
        }
        if (!first && is(get(w, "curve"), "id", key))
            first = w;
    }
    drop(attrs);
    if (ok && first)
        select_curve(first);
    return ok && first;
}
bool build_polygon(V center, int sides, const char *by, double size) {
    if (sides < 3 || sides > 64 || size < 1 || size > 1e5)
        return false;
    double radius = SAME(by, "side")   ? size / (2 * sin(PI / sides))
                    : SAME(by, "flat") ? size / cos(PI / sides)
                                       : size;
    V q[64];
    for (int i = 0; i < sides; i++)
        q[i] = rounded(add(center, rotate(v(radius, 0), PI / 2 + PI / sides + 2 * PI * i / sides)));
    for (int i = 0; i < sides; i++)
        if (!draw_wall(q[i], q[(i + 1) % sides], EXTERIOR, 0))
            return false;
    return true;
}
/* A loose end can meet another loose end, or meet a wall at a T.
   Leave already joined endpoints and the centers of openings in place. */
static bool connected(Json *walls, Json *w, V p) {
    EACH (walls, i) {
        Json *o = at(walls, i);
        if (w != o && is(o, "levelId", text(w, "levelId")) && dist(p, closest(p, pt(o, "a"), pt(o, "b"))) < .5)
            return true;
    }
    return false;
}
static bool carried_on(Json *walls, Json *w, V q) {
    V u = unit(sub(q, pt(w, dist(q, pt(w, "a")) < .01 ? "b" : "a")));
    EACH (walls, i) {
        Json *o = at(walls, i);
        if (o == w || !is(o, "levelId", text(w, "levelId")))
            continue;
        for (int k = 0; k < 2; k++) {
            if (dist(q, pt(o, k ? "b" : "a")) >= .01)
                continue;
            V d = unit(sub(pt(o, k ? "a" : "b"), q));
            if (dot(u, d) > 0 && fabs(cross(u, d)) < .0001)
                return true;
        }
    }
    return false;
}
static bool along_wall(Json *walls, Json *wall, V q) {
    V a = pt(wall, "a"), b = pt(wall, "b");
    if (dist(q, a) < 1e-8)
        return carried_on(walls, wall, a);
    if (dist(q, b) < 1e-8)
        return carried_on(walls, wall, b);
    return true;
}
static bool end_fits(Json *p, Json *w, int end, V point0, bool apply) {
    V a = end ? pt(w, "a") : point0, b = end ? point0 : pt(w, "b");
    double len = dist(a, b);
    if (len < 1)
        return false;
    Json *ops = get(p, "openings");
    EACH (ops, i) {
        Json *o = at(ops, i);
        if (!is(o, "wallId", id(w)))
            continue;
        double offset = dot(sub(along(w, num(o, "offset")), a), unit(sub(b, a))), r = num(o, "width") * .5;
        if (offset < r - .001 || offset + r > len + .001)
            return false;
        if (apply)
            setnum(o, "offset", offset);
    }
    if (apply) {
        V u = unit(sub(b, a));
        Json *regions = get(p, "wallRegions");
        EACH (regions, i) {
            Json *r = at(regions, i);
            if (!is(r, "wallId", id(w)))
                continue;
            if (!flag(r, "full") || get(r, "from"))
                setnum(r, "s0", dot(sub(along(w, num(r, "s0")), a), u));
            if (!flag(r, "full") || get(r, "to"))
                setnum(r, "s1", dot(sub(along(w, num(r, "s1")), a), u));
        }
        dim_transfer(p, w, w, a, u);
        setpt(w, end ? "b" : "a", point0);
    }
    return true;
}
int repair_connections(Json *p, const char *level, double tolerance) {
    Json *walls = get(p, "walls");
    Json *joins = node(ARRAY);
    int fixed = 0;
    EACH (walls, i) {
        Json *w = at(walls, i);
        if (!is(w, "levelId", level) || get(w, "curve") || item_locked(w))
            continue;
        for (int end = 0; end < 2; end++) {
            V pt0 = pt(w, end ? "b" : "a"), opposite = pt(w, end ? "a" : "b");
            if (connected(walls, w, pt0))
                continue;
            double reach = fmax(tolerance, num(w, "thickness")), best = reach + .0001;
            Json *corner = NULL;
            int other_end = 0;
            V target = pt0;
            EACH (walls, j) {
                Json *o = at(walls, j);
                if (o == w || !is(o, "levelId", level))
                    continue;
                V a = pt(o, "a"), b = pt(o, "b"), c = closest(pt0, a, b);
                if (dist(pt0, c) > reach)
                    continue;
                V u = vec(w), v0 = vec(o);
                double det = cross(u, v0);
                bool crosses = fabs(det) > .05 * length(u) * length(v0);
                V x = crosses ? add(pt0, mul(u, cross(sub(a, pt0), v0) / det)) : c;
                for (int k = 0; k < 2; k++) {
                    V q = k ? b : a;
                    double d = dist(pt0, q);
                    if (d >= best || connected(walls, o, q))
                        continue;
                    bool meet = !get(o, "curve") && crosses && dist(pt0, x) <= reach && dist(q, x) <= reach &&
                                !item_locked(o);
                    V pos = meet ? rounded(x) : q;
                    if (dist(pos, opposite) < 1)
                        continue;
                    target = pos;
                    corner = meet ? o : NULL;
                    other_end = k;
                    best = d;
                }
                V projected = closest(x, a, b);
                if (crosses && dist(x, projected) < .01 && along_wall(walls, o, projected))
                    c = x;
                else if (!along_wall(walls, o, c))
                    continue;
                double d = dist(pt0, c);
                if (d < best && dist(c, opposite) >= 1) {
                    target = rounded(c);
                    corner = NULL;
                    best = d;
                }
            }
            if (dist(target, pt0) < .001 && !corner)
                continue;
            if (!end_fits(p, w, end, target, false) ||
                (corner && !end_fits(p, corner, other_end, target, false)))
                continue;
            end_fits(p, w, end, target, true);
            if (corner)
                end_fits(p, corner, other_end, target, true);
            Json *mark = push(joins, point(target));
            setstr(mark, "id", id(w));
            fixed++;
        }
    }
    if (option(settings(p), "autoMergeCollinearWalls", true))
        EACH (joins, k) {
            Json *mark = at(joins, k), *w = find_id(walls, id(mark));
            if (!w)
                continue;
            V q = xy(mark);
            EACH (walls, j) {
                Json *other = at(walls, j);
                if (other != w && (dist(pt(other, "a"), q) < .01 || dist(pt(other, "b"), q) < .01) &&
                    !item_locked(other) && join_wall(p, w, other))
                    break;
            }
        }
    drop(joins);
    return fixed;
}
Json *region_wall_at(V p) {
    Json *walls = get(plan(), "walls"), *best = NULL;
    double distance = INFINITY;
    EACH (walls, i) {
        Json *w = at(walls, i);
        if (!here(w) || !carries_region(w) || is(w, "kind", "slab-footing") || is(w, "kind", "invisible") ||
            !object_visible(plan(), w, "walls", false) || item_locked(w))
            continue;
        double gap = dist(p, closest(p, pt(w, "a"), pt(w, "b")));
        if (gap < distance && gap <= num(w, "thickness") * .5 + 4 / fmax(.01, tool_zoom())) {
            best = w;
            distance = gap;
        }
    }
    return best;
}
Json *region_draft(Json *w, V a, V b, bool full) {
    if (!carries_region(w) || item_locked(w) || layer_locked("wall-regions"))
        return NULL;
    V axis = unit(vec(w));
    double len = length(vec(w)), x = dot(sub(a, pt(w, "a")), axis), y = dot(sub(b, pt(w, "a")), axis);
    double start = full ? 0 : clamp(fmin(x, y), 0, len), end = full ? len : clamp(fmax(x, y), 0, len);
    if (end - start < .1)
        return NULL;
    const char *side = cross(axis, sub(a, pt(w, "a"))) >= 0 ? "left" : "right";
    Json *r = node(OBJECT);
    setstr(r, "wallId", id(w));
    setstr(r, "side", side);
    setnum(r, "s0", start);
    setnum(r, "s1", end);
    setbool(r, "full", full);
    if (full)
        full_region(plan(), w, r, x);
    setnum(r, "y0", 0);
    setnum(r, "y1", full ? num(w, "height") : fmin(num(w, "height"), 36));
    return r;
}
Json *wall_region(Json *w, V a, V b, bool full, const char *material_id) {
    Json *r = region_draft(w, a, b, full);
    if (!r)
        return NULL;
    if (full) {
        double x = dot(sub(a, pt(w, "a")), unit(vec(w)));
        Json *regions = get(plan(), "wallRegions");
        EACH (regions, i) {
            Json *o = at(regions, i);
            if (is(o, "wallId", id(w)) && flag(o, "full") && is(o, "side", text(r, "side")) &&
                (!get(o, "from") || x >= num(o, "s0")) && (!get(o, "to") || x <= num(o, "s1"))) {
                drop(r);
                return item_locked(o) ? NULL : o;
            }
        }
    }
    assign_entity_id(r, "wallRegions");
    if (!push(ensure(plan(), "wallRegions", ARRAY), r))
        return NULL;
    if (material_id && *material_id && !SAME(material_id, "stone-ledgestone")) {
        char key[128];
        snprintf(key, sizeof key, "%s:face", id(r));
        setstr(ensure(plan(), "materials", OBJECT), key, material_id);
    }
    return r;
}
static bool region_line(Json *o, Json *w, V axis) {
    return carries_region(o) && is(o, "levelId", text(w, "levelId")) &&
           fabs(num(o, "thickness") - num(w, "thickness")) < .01 && fabs(dot(unit(vec(o)), axis)) > .9999 &&
           fabs(cross(axis, sub(pt(o, "a"), pt(w, "a")))) < .5;
}
static bool continues_line(Json *walls, Json *w, V p, V axis) {
    EACH (walls, i) {
        Json *o = at(walls, i);
        if (o != w && (dist(pt(o, "a"), p) < .01 || dist(pt(o, "b"), p) < .01) && region_line(o, w, axis))
            return true;
    }
    return false;
}
static double eighth(double x) {
    return floor(x * 8 + .5) / 8;
}
int region_rectangle(Json *w, V normal, V start, V end, const char *material_id) {
    if (!carries_region(w) || item_locked(w) || layer_locked("wall-regions"))
        return 0;
    double bottom = fmax(0, fmin(start.y, end.y)), top = fmax(start.y, end.y);
    if (fabs(end.x - start.x) < 1 || top - bottom < 1)
        return 0;
    V u = unit(vec(w)), p0 = along(w, start.x), p1 = along(w, end.x);
    Json *walls = get(plan(), "walls");
    int n = 0;
    EACH (walls, i) {
        Json *o = at(walls, i);
        if (!region_line(o, w, u) || item_locked(o) || !object_visible(plan(), o, "walls", true))
            continue;
        V a = pt(o, "a"), b = pt(o, "b"), dir = unit(vec(o));
        double x = dot(sub(p0, a), dir), y = dot(sub(p1, a), dir), len = dist(a, b),
               width = num(o, "thickness");
        double lo = fmin(x, y), hi = fmax(x, y);
        if (hi < 0 || lo > len)
            continue;
        lo = fmax(lo, continues_line(walls, o, a, u) ? 0 : -width);
        hi = fmin(hi, len + (continues_line(walls, o, b, u) ? 0 : width));
        if (hi - lo < 1)
            continue;
        Json *r = wall_region(o, add(along(o, lo), normal), add(along(o, hi), normal), false, material_id);
        if (!r)
            continue;
        setnum(r, "s0", eighth(lo));
        setnum(r, "s1", eighth(hi));
        setnum(r, "y0", eighth(bottom));
        setnum(r, "y1", eighth(top));
        if (!n)
            select_one(r);
        else
            toggle_selection(r);
        n++;
    }
    return n;
}
static bool region_position(V pixel, V *pos) {
    V3 eye, dir;
    Json *w = app.region_drag.wall;
    if (!w || !SAME(entity_group(plan(), w), "walls") || !view_ray(pixel, &eye, &dir))
        return false;
    V n = app.region_drag.normal, origin = pt(w, "a"), d = v(dir.x, dir.z), e = v(eye.x, eye.z);
    double den = dot(n, d);
    if (fabs(den) < 1e-8)
        return false;
    double travel0 = (num(w, "thickness") * .5 + dot(sub(origin, e), n)) / den;
    if ((travel0 < 0 && !orthographic_view()) || fabs(travel0) > 1e7)
        return false;
    double s = dot(sub(add(e, mul(d, travel0)), origin), unit(vec(w)));
    *pos = v(s, eye.y + dir.y * travel0 - app.region_drag.base);
    return true;
}
static bool region_start(V pixel) {
    PaintHit hit = {0};
    if (!view_surface((int)pixel.x, (int)pixel.y, &hit) || !hit.owner || layer_locked("wall-regions"))
        return false;
    const char *group = entity_group(plan(), hit.owner);
    Json *w = NULL;
    int side = 0;
    if (SAME(group, "wallRegions")) {
        w = host(plan(), hit.owner);
        side = is(hit.owner, "side", "right") ? -1 : 1;
    } else if (SAME(group, "openings")) {
        V3 eye, dir;
        w = host(plan(), hit.owner);
        if (w && view_ray(pixel, &eye, &dir))
            side = cross(vec(w), v(dir.x, dir.z)) < 0 ? 1 : -1;
    } else if (SAME(group, "walls")) {
        w = hit.owner;
        if (!strncmp(hit.slot, "left", 4) || SAME(hit.slot, "lower-left"))
            side = 1;
        if (!strncmp(hit.slot, "right", 5) || SAME(hit.slot, "lower-right"))
            side = -1;
        if (side && fabs(dot(perp(unit(vec(w))), v(hit.normal.x, hit.normal.z))) < .5)
            return false;
    }
    if (!side || !carries_region(w) || item_locked(w))
        return false;
    app.region_drag.wall = w;
    app.region_drag.normal = mul(perp(unit(vec(w))), side);
    app.region_drag.base = num(hit.level, "elevation");
    if (!region_position(pixel, &app.region_drag.a)) {
        app.region_drag.wall = NULL;
        return false;
    }
    app.region_drag.b = app.region_drag.a;
    app.start = app.end = pixel;
    app.drag = 5;
    if (app.gl)
        SetCapture(app.gl);
    return true;
}
bool region_pointer(UINT msg, V pixel) {
    if (msg == WM_LBUTTONDOWN && !app.drag && !app.click_nav && !walker_view() && app.view != FRAME_VIEW)
        return region_start(pixel);
    if (app.drag != 5)
        return false;
    if (msg == WM_RBUTTONDOWN || msg == WM_CANCELMODE) {
        cancel_drag();
        return true;
    }
    if (msg != WM_MOUSEMOVE && msg != WM_LBUTTONUP)
        return true;
    app.end = pixel;
    bool valid = region_position(pixel, &app.region_drag.b);
    if (msg == WM_LBUTTONUP) {
        Json *w = app.region_drag.wall;
        V a = app.region_drag.a, b = app.region_drag.b, n = app.region_drag.normal;
        app.drag = 0;
        app.region_drag.wall = NULL;
        if (app.gl && GetCapture() == app.gl)
            ReleaseCapture();
        if (!valid) {
            redraw();
            return true;
        }
        const char *mat = "stone-ledgestone";
        if (dist(app.start, pixel) <= 4) {
            V q = add(along(w, a.x), n);
            int before = count(get(plan(), "wallRegions"));
            Json *r = wall_region(w, q, q, true, mat);
            if (r) {
                select_one(r);
                if (before != count(get(plan(), "wallRegions")))
                    changed(true);
                else
                    update_ui();
            }
        } else if (region_rectangle(w, n, a, b, mat))
            changed(true);
    }
    redraw();
    return true;
}
void region_preview(void) {
    Json *w = app.region_drag.wall;
    if (!w || !SAME(entity_group(plan(), w), "walls") || dist(app.start, app.end) <= 4)
        return;
    V a = app.region_drag.a, b = app.region_drag.b, n = app.region_drag.normal;
    double y0 = app.region_drag.base + fmax(0, fmin(a.y, b.y)), y1 = app.region_drag.base + fmax(a.y, b.y);
    if (y1 <= y0)
        return;
    V offset = mul(n, num(w, "thickness") * .5 + .3), p = add(along(w, a.x), offset),
      q = add(along(w, b.x), offset);
    glPushAttrib(GL_ALL_ATTRIB_BITS);
    glDisable(GL_DEPTH_TEST);
    glDisable(GL_LIGHTING);
    glDisable(GL_TEXTURE_2D);
    glDisable(GL_CULL_FACE);
    glEnable(GL_BLEND);
    glBlendFunc(GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA);
    COLORREF ink = drawing_colors(app.prefs).line;
    glColor4ub(GetRValue(ink), GetGValue(ink), GetBValue(ink), 90);
    glBegin(GL_QUADS);
    glVertex3d(p.x, y0, p.y);
    glVertex3d(q.x, y0, q.y);
    glVertex3d(q.x, y1, q.y);
    glVertex3d(p.x, y1, p.y);
    glEnd();
    glPopAttrib();
}
typedef struct {
    Inspector ui;
    Json *wall, *previous;
    Faces faces;
    Profiles profiles;
    double anchor;
    char area[80], length[64], facing[384];
} RegionEdit;

static bool region_value_changed(Json *v0, Json *prior, const char *field) {
    return fabs(num(v0, field) - num(prior, field)) > 1e-7;
}
/* A whole face is attached to its bounding T-junctions, while a
   rectangle is measured from the start of its host wall. */
static bool resolve_region(RegionEdit *edit, Json *r) {
    Json *prior = edit->previous, *w = edit->wall;
    bool was = flag(prior, "full"), full = flag(r, "full"), other = !is(r, "side", text(prior, "side"));
    double len = length(vec(w));
    if (!was)
        edit->anchor = clamp((num(prior, "s0") + num(prior, "s1")) * .5, 0, len);
    if (full) {
        if (!was || other) {
            full_region(plan(), w, r, edit->anchor);
            setnum(r, "y0", 0);
            setnum(r, "y1", num(w, "height"));
        } else {
            const char *bounds[] = {"s0", "s1", "from", "to"};
            for (int i = 0; i < COUNT(bounds); i++) {
                const char *key = bounds[i];
                if (get(prior, key))
                    put(r, key, copy(get(prior, key)));
                else
                    unset(r, key);
            }
        }
    } else {
        if (was) {
            V corners[4];
            outline(get(plan(), "walls"), w, corners);
            Range1 *spans = NULL;
            int n = region_spans(plan(), w, prior, corners, &spans);
            setnum(r, "s0", n ? spans[0].lo : 0);
            setnum(r, "s1", n ? spans[n - 1].hi : len);
            setnum(r, "y0", 0);
            setnum(r, "y1", num(w, "height"));
            free(spans);
        } else {
            bool end = region_value_changed(r, prior, "s1");
            if (!end && (region_value_changed(r, prior, "s0") || region_value_changed(r, prior, "_width")))
                setnum(r, "s1", num(r, "s0") + num(r, "_width"));
            if (region_value_changed(r, prior, "y1") && num(r, "y1") < num(r, "y0") + 1)
                setnum(r, "y0", num(r, "y1") - 1);
            else if (region_value_changed(r, prior, "y0") && num(r, "y0") > num(r, "y1") - 1)
                setnum(r, "y1", num(r, "y0") + 1);
        }
        unset(r, "from");
        unset(r, "to");
        double th = num(w, "thickness");
        if (num(r, "s0") < -th - .001 || num(r, "s1") > len + th + .001 || num(r, "s1") - num(r, "s0") < .5 ||
            num(r, "y0") < 0 || num(r, "y1") > 10000 || num(r, "y1") - num(r, "y0") < .5)
            return false;
    }
    setnum(r, "_width", num(r, "s1") - num(r, "s0"));
    return true;
}
static void region_changes(HWND h, Json *changes, void *context) {
    RegionEdit *e = context;
    Json *w = e->wall, *r = inspector_draft(e->ui.target, changes);
    const char *keys[] = {"s0", "s1", "y0", "y1", "_width"};
    bool ok = resolve_region(e, r);
    e->ui.validation_error =
        ok ? NULL : L"Keep the rectangle on the wall with end after start and top above bottom.";
    if (ok) {
        drop(e->previous);
        e->previous = r;
        for (int k = 0; k < COUNT(keys); k++)
            sync_inspector_field(h, e->ui.target, changes, r, keys[k]);
        double area = wall_region_area(app.lib, plan(), r, &e->faces, wall_profile(e->profiles, w));
        if (units(plan()) >= MM)
            snprintf(e->area, sizeof e->area, "%.2f m²", area * .0254 * .0254);
        else
            snprintf(e->area, sizeof e->area, "%.1f sq ft", area / 144.);
        double mid = (num(r, "s0") + num(r, "s1")) * .5;
        int side = side_room(&e->faces, w, is(r, "side", "left"), along(w, mid));
        const char *name = side >= 0 ? text(e->faces.room[side].tag, "name") : "";
        snprintf(e->facing, sizeof e->facing, "Facing %s", side < 0 ? "outside" : *name ? name : "the room");
    } else {
        e->area[0] = 0;
        drop(r);
    }
    for (int k = 0; k < COUNT(keys); k++)
        enable_inspector_field(h, keys[k], !flag(e->previous, "full"));
    refresh_inspector_field(h, "_area");
    refresh_inspector_field(h, "_facing");
}
static void edit_region(Json *o) {
    Json *p = plan(), *w = host(p, o);
    if (!carries_region(w))
        return;
    Json *mats = finish_choices(NULL, NULL), *values = copy(o);
    char key[768];
    snprintf(key, sizeof key, "%s:face", id(o));
    const char *material = text(get(p, "materials"), key);
    setstr(values, "material", *material ? material : "stone-ledgestone");
    double len = length(vec(w)), th = num(w, "thickness");
    setnum(values, "_width", fabs(num(o, "s1") - num(o, "s0")));
    RegionEdit edit = {.wall = w, .previous = copy(values), .anchor = (num(o, "s0") + num(o, "s1")) * .5};
    plan_length(edit.length, len, p);
    if (!visiting_specs()) {
        edit.faces = detect(p, text(w, "levelId"));
        Json *levels = get(p, "levels");
        EACH (levels, i)
            if (is(w, "levelId", id(at(levels, i)))) {
                edit.profiles = build_wall_profiles(app.lib, p, i, &edit.faces);
                break;
            }
    }
    const Setting f[] = {{L"Region", "full", L"Whole face", CHECK_BOX},
                         {L"Region", "side", L"Wall side", CHOICE, 0, 0, 0, "left=Left|right=Right"},
                         {L"Region", "s0", L"Start", DISTANCE, 0, -th, len + th},
                         {L"Region", "s1", L"End", DISTANCE, 0, -th, len + th},
                         {L"Region", "y0", L"Bottom", DISTANCE, 0, 0, 9999},
                         {L"Region", "y1", L"Top", DISTANCE, 0, 1, 10000},
                         {L"Region", "material", L"Material", CHOICE, 0, 0, 0, NULL, mats},
                         {L"Region", "_width", L"Width", POSITIVE, 0, 1, len + 2 * th},
                         {L"Region", "_area", L"Area", READ_FIELD, 0, 0, 0, edit.area},
                         {L"Wall", "_wall", L"Wall length", READ_FIELD, 0, 0, 0, edit.length},
                         {L"Wall", "_facing", L"Selected side", READ_FIELD, 0, 0, 0, edit.facing},
                         {L"Wall", "_openings", L"Area", READ_FIELD, 0, 0, 0,
                          "Excludes doors, windows and intersecting walls."}};
    edit.ui = (Inspector){L"Wall Material Region", values, f, COUNT(f)};
    edit.ui.context = &edit;
    edit.ui.on_edit = region_changes;
    if (inspect_settings(&edit.ui)) {
        Json *next = visiting_specs() ? values : edit.previous;
        bool ok = !visiting_specs() || resolve_region(&edit, values);
        if (ok) {
            if (is(next, "material", "stone-ledgestone"))
                unset(get(p, "materials"), key);
            else
                setstr(ensure(p, "materials", OBJECT), key, text(next, "material"));
            unset(next, "material");
            unset(next, "_width");
            unset(o, "from");
            unset(o, "to");
            merge_fields(o, next);
        }
        changed(ok);
    }
    free(edit.profiles.items);
    free_faces(&edit.faces);
    drop(edit.previous);
    drop(values);
    release_finish_choices(mats);
}

static bool curve_required(Json *p, Json *w) {
    if (flag(w, "retainFraming") || has_paint(p, w))
        return true;
    const char *sets[] = {"openings", "wallRegions", "cornerTrims", "objects", "framingMembers"};
    for (int j = 0; j < COUNT(sets); j++) {
        Json *a = get(p, sets[j]);
        EACH (a, k)
            if (is(at(a, k), "wallId", id(w)))
                return true;
    }
    Json *dims = get(p, "dimensions");
    EACH (dims, i) {
        Json *anchors = get(at(dims, i), "anchors");
        EACH (anchors, k)
            if (is(at(anchors, k), "w", id(w)))
                return true;
    }
    return false;
}
static bool resize_facet(Json *p, Json *w, double len, bool apply) {
    Json *ops = get(p, "openings");
    double scale = len / fmax(.001, length(vec(w)));
    EACH (ops, i) {
        Json *o = at(ops, i);
        if (!is(o, "wallId", id(w)))
            continue;
        double offset = num(o, "offset") * scale, r = num(o, "width") * .5;
        if (offset < r || offset + r > len)
            return false;
        if (scale < 1 && !apply)
            for (int j = 0; j < i; j++) {
                Json *prior = at(ops, j);
                if (!is(prior, "wallId", id(w)) ||
                    num(o, "sill") >= num(prior, "sill") + num(prior, "height") ||
                    num(prior, "sill") >= num(o, "sill") + num(o, "height"))
                    continue;
                if (fabs(num(prior, "offset") * scale - offset) < r + num(prior, "width") * .5)
                    return false;
            }
        if (apply)
            setnum(o, "offset", offset);
    }
    if (apply) {
        Json *regions = get(p, "wallRegions"), *dims = get(p, "dimensions");
        EACH (regions, i) {
            Json *r = at(regions, i);
            if (!is(r, "wallId", id(w)))
                continue;
            if (get(r, "s0"))
                setnum(r, "s0", num(r, "s0") * scale);
            if (get(r, "s1"))
                setnum(r, "s1", num(r, "s1") * scale);
        }
        EACH (dims, i) {
            Json *anchors = get(at(dims, i), "anchors");
            EACH (anchors, k) {
                Json *a = at(anchors, k);
                if (is(a, "w", id(w)) && is(a, "k", "wpt"))
                    setnum(a, "s", num(a, "s") * scale);
            }
        }
    }
    return true;
}
bool revise_curve(Json *w, double radius, double facet) {
    CurveChain chain;
    Json *p = plan();
    if (!curve_chain(p, w, &chain) || !isfinite(radius + facet) || radius <= 0 || radius > 1e6 ||
        fabs(chain.sweep) < 1e-7)
        return false;
    int n = chain.count;
    if (n < 1 || n > COUNT(chain.parts))
        return false;
    V a = chain.points[0], b = chain.points[n], mid = mul(add(a, b), .5), axis = unit(sub(b, a));
    double half = dist(a, b) * .5;
    if (half > radius + .001 || half < .5)
        return false;
    radius = fmax(half, radius);
    double h = sqrt(fmax(0, radius * radius - half * half));
    double sag = fabs(chain.sweep) > PI + 1e-6 ? radius + h : half * half / (radius + h);
    V bend = add(mid, mul(perp(axis), copysign(sag, -chain.sweep)));
    V pts[361], center;
    facet = clamp(facet, .5, 180);
    int m = arc_points(a, b, bend, facet, pts, &center);
    if (m < 1 || m >= COUNT(pts))
        return false;
    bool keep[360] = {0};
    int required = 0;
    for (int i = 0; i < n; i++) {
        keep[i] = m >= n || curve_required(p, chain.parts[i]);
        if (keep[i])
            required++;
    }
    if (required > m)
        return false;
    for (int i = 0; i < n && required < m; i++)
        if (!keep[i]) {
            keep[i] = true;
            required++;
        }
    int source[360], k = 0;
    for (int i = 0; i < n; i++)
        if (keep[i]) {
            source[k] = i;
            if (!resize_facet(p, chain.parts[i], dist(pts[k], pts[k + 1]), false))
                return false;
            k++;
        }
    if (k < 1)
        return false;
    select_one(NULL);
    for (int i = 0; i < m; i++) {
        bool extra = i >= k;
        int old = extra ? n - 1 : source[i];
        Json *prototype = chain.parts[old];
        Json *part = extra ? create(p, "walls", text(prototype, "levelId")) : prototype;
        if (extra) {
            EACH (prototype, j) {
                Json *field = at(prototype, j);
                if (!SAME(field->key, "id") && !SAME(field->key, "ifcGuid") &&
                    !SAME(field->key, "retainFraming"))
                    put(part, field->key, copy(field));
            }
            copy_finishes(p, prototype, part);
            const char *layer = object_layer(p, prototype, NULL);
            if (layer && *layer)
                set_object_layer(p, part, layer);
        } else
            resize_facet(p, part, dist(pts[i], pts[i + 1]), true);
        Json *def = get(part, "curve");
        setnum(def, "cx", center.x);
        setnum(def, "cy", center.y);
        setnum(def, "r", radius);
        setnum(def, "facet", facet);
        setpt(part, chain.reverse[old] ? "b" : "a", pts[i]);
        setpt(part, chain.reverse[old] ? "a" : "b", pts[i + 1]);
    }
    for (int i = n - 1; i >= 0; i--)
        if (!keep[i])
            erase(p, chain.parts[i]);
    select_curve(chain.parts[source[0]]);
    return true;
}
bool wall_specification(Json *w) {
    if (!w)
        return false;
    if (get(w, "wallId") && get(w, "s0")) {
        edit_region(w);
        return true;
    }
    if (!get(w, "a") || !get(w, "thickness") || find_id(get(plan(), "walls"), id(w)) != w)
        return false;
    Json *types = get(plan(), "wallTypes"), *data = copy(w), *curve = get(w, "curve");
    setnum(data, "length", length(vec(w)));
    setnum(data, "angle", fmod(2 * PI - atan2(vec(w).y, vec(w).x), 2 * PI));
    setbool(data, "split", get(w, "pony") != NULL);
    setbool(data, "sloped", get(w, "heightB") != NULL);
    double height = num(w, "height");
    if (!get(data, "pony"))
        put(data, "pony", pony_defaults(plan(), w, height, false));
    if (!get(data, "heightB"))
        setnum(data, "heightB", height);
    if (!get(data, "typeId"))
        setstr(data, "typeId", "");
    const Setting f[] = {
        {L"General", "height", L"Height at start", POSITIVE, 96, .1, 10000},
        {L"General", "sloped", L"Sloping top", CHECK_BOX},
        {L"General", "heightB", L"Height at end", DISTANCE, 96, 0, 10000},
        {L"General", "thickness", L"Thickness", POSITIVE, 6, .01, 1000},
        {L"General", "noRoomDef", L"No room definition", CHECK_BOX},
        {L"General", "hatch", L"Hatching", CHOICE, 0, 0, 0,
         "=None|diagonal=Diagonal|cross=Crosshatch|dense=Dense diagonal"},
        {L"Wall type", "typeId", L"Wall type", CHOICE, 0, 0, 0, NULL, types},
        {L"Wall type", "reverseLayers", L"Reverse layers", CHECK_BOX},
        {L"Wall type", "split", L"Pony wall", CHECK_BOX},
        {L"Wall type", "pony.lowerTypeId", L"Lower wall type", CHOICE, 0, 0, 0, NULL, types},
        {L"Wall type", "pony.height", L"Split above floor", POSITIVE, 36, 1, 10000},
        {L"Wall type", "pony.align", L"Align faces", CHOICE, 0, 0, 0,
         "interior=Interior|exterior=Exterior|center=Center|main-inside=Main layer inside|main-outside=Main "
         "layer outside"},
        {L"Wall type", "pony.cap", L"Cap", CHECK_BOX},
        {L"Structure", "bearing", L"Bearing wall", CHECK_BOX},
        {L"Structure", "retainFraming", L"Retain wall framing", CHECK_BOX},
        {L"Foundation", "bearingFooting", L"Bearing wall with footing", CHECK_BOX},
        {L"Foundation", "footing", L"Footing below foundation wall", CHECK_BOX, 1},
        {L"Foundation", "footingWidth", L"Footing width", POSITIVE,
         number(get(plan(), "foundation"), "footingWidth", 16), .1, 1200},
        {L"Foundation", "footingDepth", L"Footing depth", POSITIVE,
         number(get(plan(), "foundation"), "footingDepth", 8), .1, 1200},
        {L"Foundation", "footingAlign", L"Footing alignment", CHOICE, 0, 0, 0,
         "=Offset|main=Main layer|outside=Outside face"},
        {L"Foundation", "footingOffset", L"Offset toward interior", DISTANCE, 0, -1200, 1200},
        {L"Foundation", "sillPlate", L"Treated sill plate", CHECK_BOX,
         option(get(plan(), "foundation"), "sillPlate", true)},
        {L"Foundation", "sillWidth", L"Plate width", POSITIVE, 5.5, .5, 48},
        {L"Foundation", "sillHeight", L"Plate thickness", DISTANCE, 1.5, 0, 12},
        {L"Foundation", "sillCount", L"Number of plates", REAL_VALUE, 1, 1, 4},
        {L"Roof", "roof.gable", L"Full gable wall", CHECK_BOX},
        {L"Roof", "roof.dutch", L"Dutch gable", CHECK_BOX},
        {L"Roof", "roof.shedHigh", L"High shed wall", CHECK_BOX},
        {L"Roof", "roof.pitch", L"Pitch", ROOF_PITCH, number(settings(plan()), "roofPitch", 6), 0, 120},
        {L"Roof", "roof.overhang", L"Overhang", DISTANCE, number(settings(plan()), "eaveOverhang", 18), 0,
         1200},
        {L"Roof", "roof.upperPitch", L"Upper pitch", ROOF_PITCH, 0, 0, 120},
        {L"Roof", "roof.upperStart", L"Upper pitch starts at", DISTANCE, 120, 0, 12000},
        {L"Roof", "roof.knee", L"Knee wall", CHECK_BOX},
        {L"Roof", "roof.extendDown", L"Extend slope downward", CHECK_BOX},
        {L"Roof", "roof.noFrieze", L"Hide frieze board", CHECK_BOX},
        {L"Roof", "roof.bayRoof", L"Bay window roof", CHOICE, 0, 0, 0,
         "=Follow bay walls|existing=Use existing roof|extend=Extend over bay|rect=Rectangular roof"},
        {L"Roof returns", "roof.roofReturn.style", L"Return on gable wall", CHOICE, 0, 0, 0,
         "none=None|hip=Hip|gable=Gable|full=Full"},
        {L"Roof returns", "roof.roofReturn.length", L"Length", POSITIVE, 24, 6, 1200},
        {L"Roof returns", "roof.roofReturn.extend", L"Extra projection", DISTANCE, 0, 0, 1200},
        {L"Roof returns", "roof.roofReturn.sloping", L"Sloping", CHECK_BOX, 1},
        {L"Roof returns", "roof.roofReturn.gutters", L"Include gutters", CHECK_BOX},
        {L"Roof returns", "roof.roofReturn.shadowBoards", L"Shadow boards", CHECK_BOX,
         flag(settings(plan()), "roofShadowBoards")},
        {L"Roof returns", "roof.roofReturn.ridgeCaps", L"Ridge caps", CHECK_BOX,
         option(settings(plan()), "roofRidgeCaps", true)},
        {L"Geometry", curve ? "curve.r" : "length", curve ? L"Radius" : L"Length", POSITIVE, 0, 1, 1e6},
        {L"Geometry", curve ? "curve.facet" : "angle", curve ? L"Facet angle (degrees)" : L"Angle (degrees)",
         curve ? REAL_VALUE : DEGREES, 7.5, curve ? .5 : -360, curve ? 180 : 360},
        {L"Geometry", "lock", L"Keep fixed", CHOICE, 0, 0, 0, "start=Start|center=Center|end=End"}};
    Inspector ui = {curve ? L"Curved Wall Specification" : L"Wall Specification", data, f,
                    COUNT(f) - (curve ? 1 : 0)};
    if (inspect_settings(&ui)) {
        bool ok = true;
        Json *roof = get(data, "roof");
        if (is(get(roof, "roofReturn"), "style", "none"))
            unset(roof, "roofReturn");
        if (!*text(roof, "bayRoof"))
            unset(roof, "bayRoof");
        if (curve)
            select_curve(w);
        int n = curve ? selection_count() : 1;
        bool new_type = !is(data, "typeId", text(w, "typeId"));
        for (int i = 0; i < n; i++) {
            Json *part = curve ? selected_at(i) : w;
            if (new_type) {
                Json *type = find_id(types, text(data, "typeId"));
                if (!type || type_width(type) <= 0) {
                    ok = false;
                    break;
                }
                setstr(part, "typeId", id(type));
                setnum(part, "thickness", type_width(type));
                unset(part, "typeAuto");
            } else if (fabs(num(data, "thickness") - num(part, "thickness")) > 1e-6) {
                setnum(part, "thickness", num(data, "thickness"));
                unset(part, "typeAuto");
            }
            setnum(part, "height", num(data, "height"));
            if (flag(data, "sloped"))
                setnum(part, "heightB", num(data, "heightB"));
            else
                unset(part, "heightB");
            if (flag(data, "retainFraming") != flag(part, "retainFraming") &&
                !retain_frame(plan(), FRAME_WALL, part, flag(data, "retainFraming"))) {
                ok = false;
                break;
            }
            const char *keys[] = {"bearing",      "hatch",        "noRoomDef",      "reverseLayers",
                                  "roof",         "lock",         "bearingFooting", "footing",
                                  "footingWidth", "footingDepth", "footingAlign",   "footingOffset",
                                  "sillPlate",    "sillWidth",    "sillHeight",     "sillCount"};
            for (int k = 0; k < COUNT(keys); k++)
                if (get(data, keys[k]))
                    put(part, keys[k], copy(get(data, keys[k])));
            if (!*text(part, "hatch"))
                unset(part, "hatch");
            if (flag(data, "split")) {
                Json *pony = copy(get(data, "pony"));
                if (num(pony, "height") >= num(part, "height"))
                    ok = false;
                put(part, "pony", pony);
            } else
                unset(part, "pony");
        }
        if (ok && curve) {
            Json *c = get(data, "curve");
            double r = num(c, "r"), facet = number(c, "facet", 7.5);
            if (fabs(r - num(curve, "r")) > .0001 || fabs(facet - number(curve, "facet", 7.5)) > .0001)
                ok = revise_curve(w, r, facet);
        } else if (ok) {
            V a = pt(w, "a"), d = vec(w), delta = rotate(v(num(data, "length"), 0), -num(data, "angle"));
            double anchor = is(data, "lock", "end") ? 1 : is(data, "lock", "center") ? .5 : 0;
            a = add(a, mul(sub(d, delta), anchor));
            if (dist(d, delta) > 1e-6)
                ok = stretch_wall(plan(), w, a, add(a, delta), true, NULL, NULL);
        }
        changed(ok);
    }
    drop(data);
    return true;
}
// The dialog owns a draft so edits across several wall types form one undo step.
typedef struct {
    DialogLayout layout;
    HWND host, list, grid;
    Json *types, *exterior, *interior, *usage;
    int index, layer;
    bool filling, headline_dirty;
    wchar_t original_width[80];
} TypeEditor;

static const char *const type_uses[] = {"exterior", "interior", "foundation", "railing", "other"};
static const wchar_t *const use_labels[] = {L"Exterior wall", L"Interior wall", L"Foundation wall", L"Railing",
                                            L"Other"};
static const struct {
    const char *name;
    double depth;
} stud_sizes[] = {{"2x3", 2.5}, {"2x4", 3.5}, {"2x6", 5.5}, {"2x8", 7.25}, {"2x10", 9.25}, {"2x12", 11.25}};
static Json *edited_type(TypeEditor *d) {
    return at(d->types, d->index);
}
static bool used_type(TypeEditor *d, Json *t) {
    Json *pony = get(settings(plan()), "ponyDefaults");
    return !t || t == d->exterior || t == d->interior || num(d->usage, id(t)) > 0 ||
           is(pony, "lowerTypeId", id(t)) || is(pony, "upperTypeId", id(t));
}
static int unused_count(TypeEditor *d) {
    int n = 0;
    EACH (d->types, i)
        if (!used_type(d, at(d->types, i)))
            n++;
    return n;
}
static bool type_text(HWND h, int child, char *value, int capacity) {
    wchar_t buf[512];
    int len = GetDlgItemTextW(h, child, buf, COUNT(buf));
    while (len && iswspace(buf[len - 1]))
        buf[--len] = 0;
    wchar_t *p = buf;
    while (iswspace(*p))
        p++;
    return *p && WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, p, -1, value, capacity, NULL, NULL) > 0;
}
static void type_title(Json *types, Json *t, const char *name, bool duplicate) {
    wchar_t root[400], candidate[430], test[512];
    wide(root, COUNT(root) - 8, name);
    if (!*root)
        wcscpy(root, L"New Wall Type");
    if (duplicate) {
        wchar_t *suffix = wcsrchr(root, L'(');
        if (suffix && suffix > root && root[wcslen(root) - 1] == L')') {
            while (suffix > root && iswspace(suffix[-1]))
                suffix--;
            if (suffix > root)
                *suffix = 0;
        }
        wcscat(root, L" Copy");
    }
    for (int n = 1;; n++) {
        if (n == 1)
            wcscpy(candidate, root);
        else
            swprintf(candidate, COUNT(candidate), L"%ls %d", root, n);
        bool used = false;
        EACH (types, i) {
            Json *other = at(types, i);
            if (other == t)
                continue;
            wide(test, COUNT(test), text(other, "name"));
            if (CompareStringOrdinal(candidate, -1, test, -1, TRUE) == CSTR_EQUAL) {
                used = true;
                break;
            }
        }
        if (!used)
            break;
    }
    char result[1800];
    if (WideCharToMultiByte(CP_UTF8, 0, candidate, -1, result, sizeof result, NULL, NULL))
        setstr(t, "name", result);
}
static Json *new_wall_definition(TypeEditor *d, Json *src) {
    if (count(d->types) >= MAX_WALL_TYPES)
        return NULL;
    Json *t = push(d->types, src ? copy(src) : node(OBJECT));
    assign_entity_id(t, "wallTypes");
    type_title(d->types, t, src ? text(src, "name") : "New Wall Type", src != NULL);
    if (!src) {
        setstr(t, "use", "interior");
        setnum(t, "main", 1);
        Json *layers = put(t, "layers", node(ARRAY));
        for (int i = 0; i < 3; i++) {
            Json *l = push(layers, node(OBJECT));
            bool stud = i == 1;
            setstr(l, "name", stud ? "2x4 Studs" : "Drywall");
            setstr(l, "role", stud ? "framing" : "standard");
            setstr(l, "material", stud ? "lumber-spf" : "drywall");
            setnum(l, "thickness", stud ? 3.5 : .5);
            if (stud) {
                setstr(l, "stud", "2x4");
                setnum(l, "spacing", 16);
            }
        }
    }
    return t;
}
static bool invalid_type(TypeEditor *d, int child, const wchar_t *reason) {
    SetDlgItemTextW(d->host, 31, reason);
    HWND control = GetDlgItem(d->host, child);
    SetFocus(control);
    SendMessageW(control, EM_SETSEL, 0, -1);
    return false;
}
static bool read_type(TypeEditor *d) {
    if (!d->headline_dirty)
        return true;
    Json *t = edited_type(d), *main0 = at(get(t, "layers"), (int)num(t, "main"));
    if (!t || !main0)
        return false;
    char name[1600], measure[512];
    if (!type_text(d->host, 16, name, sizeof name))
        return invalid_type(d, 16, L"Enter a name for this wall type.");
    wchar_t display[256];
    GetDlgItemTextW(d->host, 18, display, COUNT(display));
    if (wcscmp(display, d->original_width)) {
        double width = 0;
        if (!type_text(d->host, 18, measure, sizeof measure) ||
            !read_field_number(measure, POSITIVE, units(plan()), &width) || !isfinite(width) || width <= 0 ||
            width > 1200)
            return invalid_type(d, 18, L"Enter a total thickness between 1/16 inch and 100 feet.");
        double main_width = num(main0, "thickness") + width - type_width(t);
        if (main_width < .0625 - 1e-7)
            return invalid_type(d, 18, L"This thickness leaves less than 1/16 inch for the main layer.");
        setnum(main0, "thickness", round(main_width * 1e4) * .0001);
    }
    if (!is(t, "name", name))
        type_title(d->types, t, name, false);
    int use = ComboBox_GetCurSel(GetDlgItem(d->host, 17));
    if (use >= 0 && use < COUNT(type_uses) && (!SAME(type_uses[use], "other") || get(t, "use")))
        setstr(t, "use", type_uses[use]);
    d->headline_dirty = false;
    return true;
}

static void layer_buttons(TypeEditor *d) {
    Json *t = edited_type(d), *layers = get(t, "layers"), *l = at(layers, d->layer);
    int k = d->layer, n = count(layers);
    HWND h = d->host;
    EnableWindow(GetDlgItem(h, 23), l != NULL);
    EnableWindow(GetDlgItem(h, 24), l && num(t, "main") != k && num(l, "thickness") >= .0625);
    EnableWindow(GetDlgItem(h, 25), l && k > 0);
    EnableWindow(GetDlgItem(h, 26), l && k + 1 < n);
    EnableWindow(GetDlgItem(h, 27), l && n < 64);
    EnableWindow(GetDlgItem(h, 28), l && n > 1);
    EnableWindow(GetDlgItem(h, 29), n < 64);
    InvalidateRect(GetDlgItem(h, 30), NULL, FALSE);
}
static const wchar_t *layer_role(Json *l) {
    return is(l, "role", "air")        ? L"Air gap"
           : is(l, "role", "framing")  ? L"Framing"
           : is(l, "role", "cladding") ? L"Cladding"
                                       : L"Standard";
}
static void fill_layers(TypeEditor *d) {
    Json *t = edited_type(d), *layers = get(t, "layers");
    HWND grid = d->grid;
    SendMessageW(grid, WM_SETREDRAW, FALSE, 0);
    ListView_DeleteAllItems(grid);
    EACH (layers, i) {
        Json *l = at(layers, i);
        bool main0 = num(t, "main") == i;
        wchar_t buf[1024];
        LVITEMW r = {.mask = LVIF_TEXT, .iItem = i, .pszText = main0 ? L"Yes" : L""};
        ListView_InsertItem(grid, &r);
        wide(buf, COUNT(buf), text(l, "name"));
        ListView_SetItemText(grid, i, 1, buf);
        char length0[64];
        plan_length(length0, num(l, "thickness"), plan());
        wide(buf, COUNT(buf), length0);
        ListView_SetItemText(grid, i, 2, buf);
        if (!is(l, "role", "air")) {
            Json *material0 = material_def(app.lib, plan(), text(l, "material"));
            wide(buf, COUNT(buf), material0 ? text(material0, "name") : text(l, "material"));
            ListView_SetItemText(grid, i, 3, buf);
            ListView_SetItemText(grid, i, 6, flag(l, "insulation") ? L"Yes" : L"No");
        }
        ListView_SetItemText(grid, i, 4, (wchar_t *)layer_role(l));
        if (is(l, "role", "framing")) {
            wchar_t stud[64], space[80];
            wide(stud, COUNT(stud), text(l, "stud"));
            plan_length(length0, number(l, "spacing", 16), plan());
            wide(space, COUNT(space), length0);
            swprintf(buf, COUNT(buf), L"%ls @ %ls", stud, space);
            ListView_SetItemText(grid, i, 5, buf);
        }
    }
    d->layer = (int)clamp(d->layer, 0, count(layers) - 1);
    ListView_SetItemState(grid, d->layer, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
    ListView_EnsureVisible(grid, d->layer, FALSE);
    SendMessageW(grid, WM_SETREDRAW, TRUE, 0);
    InvalidateRect(grid, NULL, TRUE);
    layer_buttons(d);
}
static void show_type(TypeEditor *d, bool reset_layer) {
    d->filling = true;
    HWND h = d->host;
    int top = ListBox_GetTopIndex(d->list), extent = 0;
    SendMessageW(d->list, WM_SETREDRAW, FALSE, 0);
    ListBox_ResetContent(d->list);
    HDC dc = GetDC(d->list);
    HGDIOBJ old = SelectObject(dc, (HFONT)SendMessageW(d->list, WM_GETFONT, 0, 0));
    wchar_t name[512], width[80], buf[768];
    char length0[64];
    EACH (d->types, i) {
        Json *t = at(d->types, i);
        wide(name, COUNT(name), text(t, "name"));
        plan_length(length0, type_width(t), plan());
        wide(width, COUNT(width), length0);
        swprintf(buf, COUNT(buf), L"%ls  %ls%ls%ls", name, width, d->exterior == t ? L"  (ext.)" : L"",
                 d->interior == t ? L"  (int.)" : L"");
        SIZE measure;
        if (GetTextExtentPoint32W(dc, buf, lstrlenW(buf), &measure) && measure.cx > extent)
            extent = measure.cx;
        ListBox_AddString(d->list, buf);
    }
    SelectObject(dc, old);
    ReleaseDC(d->list, dc);
    SendMessageW(d->list, LB_SETHORIZONTALEXTENT, (WPARAM)(extent + 12), 0);
    ListBox_SetTopIndex(d->list, (int)clamp(top, 0, count(d->types) - 1));
    ListBox_SetCurSel(d->list, d->index);
    SendMessageW(d->list, WM_SETREDRAW, TRUE, 0);
    InvalidateRect(d->list, NULL, TRUE);
    Json *t = edited_type(d);
    wide(name, COUNT(name), text(t, "name"));
    SetDlgItemTextW(h, 16, name);
    int use = 0;
    while (use < COUNT(type_uses) - 1 && !is(t, "use", type_uses[use]))
        use++;
    ComboBox_SetCurSel(GetDlgItem(h, 17), use);
    plan_length(length0, type_width(t), plan());
    wide(d->original_width, COUNT(d->original_width), length0);
    SetDlgItemTextW(h, 18, d->original_width);
    int n = (int)num(d->usage, id(t));
    swprintf(buf, COUNT(buf), L"Used by %d wall%ls in this plan.", n, n == 1 ? L"" : L"s");
    SetDlgItemTextW(h, 20, buf);
    SetDlgItemTextW(h, 21, t == d->exterior ? L"Exterior default" : L"Set as exterior default");
    SetDlgItemTextW(h, 22, t == d->interior ? L"Interior default" : L"Set as interior default");
    EnableWindow(GetDlgItem(h, 21), t != d->exterior);
    EnableWindow(GetDlgItem(h, 22), t != d->interior);
    EnableWindow(GetDlgItem(h, 12), count(d->types) < MAX_WALL_TYPES);
    EnableWindow(GetDlgItem(h, 13), count(d->types) < MAX_WALL_TYPES);
    EnableWindow(GetDlgItem(h, 14), count(d->types) > 1 && !used_type(d, t));
    EnableWindow(GetDlgItem(h, 15), unused_count(d) > 0);
    SetDlgItemTextW(h, 31,
                    L"Changing the total thickness adjusts the main layer. Double-click a layer to edit it.");
    if (reset_layer)
        d->layer = (int)num(t, "main");
    fill_layers(d);
    d->headline_dirty = false;
    d->filling = false;
}
static int nearest_stud(double depth) {
    int near0 = 0;
    for (int i = 1; i < COUNT(stud_sizes); i++)
        if (fabs(stud_sizes[i].depth - depth) < fabs(stud_sizes[near0].depth - depth))
            near0 = i;
    return near0;
}
typedef struct {
    Json *initial;
    char previous[128];
} LayerEdit;

static void layer_controls(HWND h, Json *changes, void *context) {
    LayerEdit *edit = context;
    Json *base = edit->initial;
    const char *role = text(get(changes, "role") ? changes : base, "role");
    bool framed = SAME(role, "framing"), air = SAME(role, "air");
    enable_inspector_field(h, "material", !air);
    enable_inspector_field(h, "insulation", !air);
    enable_inspector_field(h, "stud", framed);
    enable_inspector_field(h, "spacing", framed);
    if (!framed)
        return;
    const char *next = text(changes, "stud");
    if (!*next || SAME(next, edit->previous))
        return;
    for (int i = 0; i < COUNT(stud_sizes); i++)
        if (SAME(next, stud_sizes[i].name)) {
            setnum(changes, "thickness", stud_sizes[i].depth);
            refresh_inspector_field(h, "thickness");
            const char *name = text(get(changes, "name") ? changes : base, "name");
            size_t n = strlen(edit->previous);
            if (n && !strncmp(name, edit->previous, n)) {
                char buf[4096];
                snprintf(buf, sizeof buf, "%s%s", next, name + n);
                setstr(changes, "name", buf);
                refresh_inspector_field(h, "name");
            }
            snprintf(edit->previous, sizeof edit->previous, "%s", next);
            break;
        }
}
static void edit_type_layer(TypeEditor *d, bool add_layer) {
    Json *t = edited_type(d), *layers = get(t, "layers"), *old = add_layer ? NULL : at(layers, d->layer);
    if (add_layer ? count(layers) >= 64 : !old)
        return;
    Json *l = old ? copy(old) : node(OBJECT);
    if (!old) {
        setstr(l, "name", "New Layer");
        setstr(l, "role", "standard");
        setnum(l, "thickness", .5);
        setstr(l, "material", "drywall");
    }
    Json *mats = material_list();
    if (!find_id(mats, "default"))
        setstr(list_row(mats, "Default", ""), "id", "default");
    bool main_layer = old && num(t, "main") == d->layer;
    LayerEdit edit = {.initial = l};
    snprintf(edit.previous, sizeof edit.previous, "%s", text(l, "stud"));
    const Setting fields[] = {{L"Layer", "name", L"Name", LABEL},
                              {L"Layer", "thickness", L"Thickness", main_layer ? POSITIVE : DISTANCE, .5,
                               main_layer ? .0625 : 0, 1200},
                              {L"Layer", "role", L"Role", CHOICE, 0, 0, 0,
                               "standard=Standard|framing=Framing|cladding=Cladding|air=Air gap"},
                              {L"Layer", "material", L"Material", CHOICE, 0, 0, 0, NULL, mats},
                              {L"Layer", "stud", L"Stud size", CHOICE, nearest_stud(num(l, "thickness")), 0, 0,
                               "2x3|2x4|2x6|2x8|2x10|2x12"},
                              {L"Layer", "spacing", L"Stud spacing", POSITIVE, 16, 1, 240},
                              {L"Layer", "insulation", L"Insulated", CHECK_BOX}};
    Inspector ui = {
        L"Wall Layer", l, fields, COUNT(fields), d->host, .context = &edit, .on_edit = layer_controls};
    while (inspect_settings(&ui)) {
        const char *name = text(l, "name");
        double total = type_width(t) - num(old, "thickness") + num(l, "thickness");
        if (!name[strspn(name, " \t\r\n")] || total < .0625 || total > 1200) {
            native_prompt(d->host,
                          L"Enter a layer name and keep the total thickness between 1/16 inch and 100 feet.",
                          L"Wall Layer", MB_OK | MB_ICONWARNING);
            continue;
        }
        if (is(l, "role", "framing")) {
            if (!*text(l, "stud"))
                setstr(l, "stud", stud_sizes[nearest_stud(num(l, "thickness"))].name);
            if (num(l, "spacing") <= 0)
                setnum(l, "spacing", 16);
        } else {
            unset(l, "stud");
            unset(l, "spacing");
        }
        if (!flag(l, "insulation") || is(l, "role", "air"))
            unset(l, "insulation");
        if (old) {
            layers->child[d->layer] = l;
            drop(old);
        } else {
            d->layer = count(layers);
            push(layers, l);
        }
        l = NULL;
        break;
    }
    drop(mats);
    drop(l);
}
static void layer_action(TypeEditor *d, int cmd) {
    Json *t = edited_type(d), *layers = get(t, "layers");
    int k = d->layer, main0 = (int)num(t, "main"), n = count(layers);
    Json *l = at(layers, k);
    if (cmd == 23 || cmd == 29) {
        edit_type_layer(d, cmd == 29);
        return;
    }
    if (!l)
        return;
    if (cmd == 24 && num(l, "thickness") >= .0625)
        main0 = k;
    else if (cmd == 25 || cmd == 26) {
        int to = k + (cmd == 25 ? -1 : 1);
        if (to < 0 || to >= n)
            return;
        layers->child[k] = at(layers, to);
        layers->child[to] = l;
        if (main0 == k)
            main0 = to;
        else if (main0 == to)
            main0 = k;
        d->layer = to;
    } else if (cmd == 27 && n < 64) {
        if (type_width(t) + num(l, "thickness") > 1200) {
            native_prompt(d->host, L"Copying this layer would make the wall thicker than 100 feet.",
                          L"Wall Types", MB_OK | MB_ICONWARNING);
            return;
        }
        Json *clone = push(layers, copy(l));
        if (k + 1 < n)
            memmove(layers->child + k + 2, layers->child + k + 1, (n - k - 1) * sizeof(Json *));
        layers->child[k + 1] = clone;
        if (main0 > k)
            main0++;
        d->layer = k + 1;
    } else if (cmd == 28 && n > 1) {
        if (main0 == k) {
            double best = -1;
            EACH (layers, i) {
                Json *other = at(layers, i);
                if (i == k || num(other, "thickness") < .0625)
                    continue;
                double score = (is(other, "role", "framing") ? 1000 : 0) + num(other, "thickness");
                if (score > best) {
                    best = score;
                    main0 = i;
                }
            }
            if (best < 0) {
                native_prompt(d->host, L"Keep one main layer at least 1/16 inch thick.", L"Wall Types",
                              MB_OK | MB_ICONWARNING);
                return;
            }
        }
        remove_at(layers, k);
        if (main0 > k)
            main0--;
    }
    setnum(t, "main", main0);
}
static void type_segment(HDC dc, int x0, int y0, int x1, int y1) {
    MoveToEx(dc, x0, y0, NULL);
    LineTo(dc, x1, y1);
}
static void preview_layer(HDC dc, RECT r, Json *l, double scale) {
    if (r.bottom <= r.top)
        return;
    const char *mat = text(l, "material");
    bool air = is(l, "role", "air");
    uint32_t c = plan_color(app.lib, plan(), mat, 0xe2dfd6);
    COLORREF fill = air ? ui_palette.field : RGB(c >> 16, (c >> 8) & 255, c & 255);
    theme_fill(dc, &r, fill);
    double hatch = wall_layer_hatch(mat);
    if (!air && hatch) {
        int save = SaveDC(dc);
        IntersectClipRect(dc, r.left, r.top, r.right, r.bottom);
        SetDCPenColor(dc, blend_color(fill, RGB(60, 50, 40), .55));
        int step = (int)fmax(4, round(fabs(hatch) * scale)), dy = r.bottom - r.top;
        for (int x = r.left - dy; x < r.right; x += step) {
            if (hatch > 0)
                type_segment(dc, x, r.bottom, x + dy, r.top);
            if (hatch < 0 || hatch == 3)
                type_segment(dc, x, r.top, x + dy, r.bottom);
        }
        RestoreDC(dc, save);
    }
    if (!is(l, "role", "framing"))
        return;
    int stud = (int)fmax(2, round(1.5 * scale));
    double space = clamp(number(l, "spacing", 16) * scale, stud + 2, 100000.);
    for (double a = r.left + space * .5; a < r.right - stud; a += space) {
        int x = (int)round(a);
        SetDCPenColor(dc, RGB(109, 98, 82));
        SetDCBrushColor(dc, RGB(221, 197, 153));
        Rectangle(dc, x, r.top, x + stud, r.bottom);
        type_segment(dc, x, r.top, x + stud, r.bottom - 1);
        type_segment(dc, x, r.bottom - 1, x + stud, r.top);
        if (!flag(l, "insulation"))
            continue;
        double left = x + stud + 2, right = fmin(a + space - 2, r.right - 2.);
        double b = fmin((right - left) * .3, (r.bottom - r.top) * .5 - 1.5), mid = (r.top + r.bottom) * .5;
        if (b < 1.5)
            continue;
        SetDCPenColor(dc, RGB(201, 116, 106));
        MoveToEx(dc, (int)round(left + b), (int)round(mid + b), NULL);
        for (double t = .25; t * b * .18 <= right - left - 2 * b; t += .25)
            LineTo(dc, (int)round(left + b * (1 + .18 * t - sin(t))), (int)round(mid + b * cos(t)));
    }
}
static RECT preview_bounds(TypeEditor *d, RECT r, double *scale) {
    double total = type_width(edited_type(d));
    RECT pad = {4, 13, 72, 13};
    MapDialogRect(d->host, &pad);
    r.left += pad.left;
    r.right -= pad.right;
    r.top += pad.top;
    r.bottom -= pad.bottom;
    *scale = total > 0 && isfinite(total) ? clamp((r.bottom - r.top) / total, 0, pad.top * .7) : 0;
    r.bottom = r.top + (*scale > 0 ? (int)round(*scale * total) : 0);
    return r;
}
static void draw_type_preview(TypeEditor *d, DRAWITEMSTRUCT *item) {
    HDC dc = item->hDC;
    RECT area = item->rcItem;
    theme_fill(dc, &area, ui_palette.raised);
    double scale;
    RECT r = preview_bounds(d, area, &scale);
    if (scale <= 0 || r.right <= r.left)
        return;
    int save = SaveDC(dc);
    SelectObject(dc, GetStockObject(DC_PEN));
    SelectObject(dc, GetStockObject(DC_BRUSH));
    SelectObject(dc, (HFONT)SendMessageW(d->list, WM_GETFONT, 0, 0));
    SetBkMode(dc, TRANSPARENT);
    SetTextColor(dc, ui_palette.text);
    RECT top = {r.left, area.top, r.right, r.top}, bottom = {r.left, r.bottom, r.right, area.bottom};
    DrawTextW(dc, L"EXTERIOR", -1, &top, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
    DrawTextW(dc, L"INTERIOR", -1, &bottom, DT_LEFT | DT_TOP | DT_SINGLELINE);
    double y = r.top;
    Json *t = edited_type(d), *layers = get(t, "layers");
    RECT selected0 = {0};
    EACH (layers, i) {
        Json *l = at(layers, i);
        RECT strip = {r.left, (int)round(y), r.right, 0};
        y += num(l, "thickness") * scale;
        strip.bottom = (int)round(y);
        preview_layer(dc, strip, l, scale);
        if (i == d->layer)
            selected0 = strip;
        SetDCBrushColor(dc, RGB(74, 71, 64));
        FrameRect(dc, &strip, GetStockObject(DC_BRUSH));
        if (i == num(t, "main")) {
            InflateRect(&strip, -1, -1);
            if (strip.bottom > strip.top)
                FrameRect(dc, &strip, GetStockObject(DC_BRUSH));
        }
    }
    SetDCBrushColor(dc, ui_palette.accent);
    if (selected0.bottom > selected0.top) {
        FrameRect(dc, &selected0, GetStockObject(DC_BRUSH));
        selected0.left -= 4;
        selected0.right = selected0.left + 4;
        FillRect(dc, &selected0, GetStockObject(DC_BRUSH));
    }
    SetDCPenColor(dc, ui_palette.accent);
    int x = r.right + 18;
    type_segment(dc, x, r.top, x, r.bottom);
    for (int i = 0; i < 2; i++) {
        int end = i ? r.top : r.bottom;
        type_segment(dc, r.right + 4, end, x + 6, end);
        type_segment(dc, x - 4, end + 4, x + 4, end - 4);
    }
    RECT label = {x + 10, r.top - 16, area.right - 2, r.bottom + 16};
    SetTextColor(dc, ui_palette.accent);
    DrawTextW(dc, d->original_width, -1, &label, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
    RestoreDC(dc, save);
}
static LRESULT CALLBACK preview_click(HWND child, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR ref,
                                      DWORD_PTR data) {
    (void)ref;
    if (msg == WM_LBUTTONDOWN || msg == WM_LBUTTONDBLCLK) {
        TypeEditor *d = (TypeEditor *)data;
        RECT r;
        GetClientRect(child, &r);
        double scale;
        r = preview_bounds(d, r, &scale);
        POINT p = {GET_X_LPARAM(lp), GET_Y_LPARAM(lp)};
        if (scale > 0 && PtInRect(&r, p)) {
            double y = (p.y - r.top + .5) / scale;
            Json *layers = get(edited_type(d), "layers");
            EACH (layers, i) {
                y -= num(at(layers, i), "thickness");
                if (y >= 0)
                    continue;
                ListView_SetItemState(d->grid, i, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
                ListView_EnsureVisible(d->grid, i, FALSE);
                SetFocus(d->grid);
                if (msg == WM_LBUTTONDBLCLK)
                    SendMessageW(d->host, WM_COMMAND, 23, 0);
                return 0;
            }
        }
    }
    return DefSubclassProc(child, msg, wp, lp);
}
static void delete_wall_types(TypeEditor *d, bool bulk) {
    Json *t = edited_type(d);
    int remove = bulk ? unused_count(d) : !used_type(d, t);
    if (remove < 1 || remove >= count(d->types))
        return;
    wchar_t prompt[2048], name[512];
    if (bulk) {
        swprintf(prompt, COUNT(prompt), L"Delete %d unused wall type%ls?", remove, remove == 1 ? L"" : L"s");
        EACH (d->types, i) {
            Json *o = at(d->types, i);
            if (used_type(d, o))
                continue;
            wide(name, COUNT(name), text(o, "name"));
            if (wcslen(prompt) + wcslen(name) + 16 >= COUNT(prompt) || i > 36) {
                wcscat(prompt, L"\n...");
                break;
            }
            wcscat(prompt, L"\n");
            wcscat(prompt, name);
        }
    } else {
        wide(name, COUNT(name), text(t, "name"));
        swprintf(prompt, COUNT(prompt), L"Delete the wall type \"%ls\"?", name);
    }
    if (native_prompt(d->host, prompt, L"Delete", MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2) != IDYES)
        return;
    int next = d->index;
    for (int i = count(d->types) - 1; i >= 0; i--) {
        Json *o = at(d->types, i);
        if (bulk ? used_type(d, o) : i != d->index)
            continue;
        if (i == next)
            next = 0;
        else if (i < next)
            next--;
        remove_at(d->types, i);
    }
    d->index = next;
}
static void type_command(TypeEditor *d, int cmd) {
    if (cmd == IDCANCEL) {
        EndDialog(d->host, IDCANCEL);
        return;
    }
    int sel = ListBox_GetCurSel(d->list);
    if (!read_type(d)) {
        ListBox_SetCurSel(d->list, d->index);
        return;
    }
    if (cmd == IDOK) {
        EndDialog(d->host, IDOK);
        return;
    }
    Json *t = edited_type(d);
    if (cmd == 11 && at(d->types, sel))
        d->index = sel;
    else if (cmd == 12 || cmd == 13) {
        if (new_wall_definition(d, cmd == 13 ? t : NULL))
            d->index = count(d->types) - 1;
    } else if (cmd == 14 || cmd == 15)
        delete_wall_types(d, cmd == 15);
    else if (cmd == 21)
        d->exterior = t;
    else if (cmd == 22)
        d->interior = t;
    else if (cmd >= 23 && cmd <= 29)
        layer_action(d, cmd);
    show_type(d, cmd >= 11 && cmd <= 15);
    if (cmd == 12 || cmd == 13) {
        SetFocus(GetDlgItem(d->host, 16));
        SendDlgItemMessageW(d->host, 16, EM_SETSEL, 0, -1);
    }
}
static void type_columns(HWND grid) {
    const wchar_t *titles[] = {L"Main", L"Layer", L"Thickness", L"Material", L"Role", L"Studs", L"Insulated"};
    const int widths[] = {7, 21, 13, 20, 12, 16, 11};
    fit_report_columns(grid, titles, widths, COUNT(widths));
}
static INT_PTR CALLBACK types_proc(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    TypeEditor *d = (TypeEditor *)GetWindowLongPtrW(h, DWLP_USER);
    if (msg == WM_INITDIALOG) {
        static const DialogAnchor anchors[] = {{11, GROW_Y},
                                               {12, MOVE_Y},
                                               {13, MOVE_Y},
                                               {14, MOVE_Y},
                                               {15, MOVE_Y},
                                               {10, GROW_X | GROW_Y},
                                               {23, MOVE_Y},
                                               {24, MOVE_Y},
                                               {25, MOVE_Y},
                                               {26, MOVE_Y},
                                               {27, MOVE_Y},
                                               {28, MOVE_Y},
                                               {29, MOVE_Y},
                                               {30, GROW_X | MOVE_Y},
                                               {31, GROW_X | MOVE_Y},
                                               {IDOK, MOVE_X | MOVE_Y},
                                               {IDCANCEL, MOVE_X | MOVE_Y}};
        d = (TypeEditor *)lp;
        SetWindowLongPtrW(h, DWLP_USER, lp);
        d->host = h;
        d->list = GetDlgItem(h, 11);
        d->grid = GetDlgItem(h, 10);
        d->filling = true;
        init_dialog_layout(h, &d->layout, anchors, COUNT(anchors));
        SetWindowSubclass(GetDlgItem(h, 30), preview_click, 1, (DWORD_PTR)d);
        SendDlgItemMessageW(h, 16, EM_SETLIMITTEXT, 380, 0);
        SendDlgItemMessageW(h, 18, EM_SETLIMITTEXT, 100, 0);
        for (int i = 0; i < COUNT(use_labels); i++)
            ComboBox_AddString(GetDlgItem(h, 17), use_labels[i]);
        ListView_SetExtendedListViewStyle(d->grid,
                                          LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER | LVS_EX_GRIDLINES);
        type_columns(d->grid);
        show_type(d, true);
        SetFocus(d->list);
        return FALSE;
    }
    if (!d)
        return FALSE;
    if (size_dialog(h, &d->layout, msg, wp, lp)) {
        if (msg == WM_SIZE)
            type_columns(d->grid);
        return TRUE;
    }
    if (msg == WM_DRAWITEM && wp == 30) {
        draw_type_preview(d, (DRAWITEMSTRUCT *)lp);
        return TRUE;
    }
    if (d->filling)
        return FALSE;
    if (msg == WM_NOTIFY && wp == 10) {
        NMHDR *hdr = (NMHDR *)lp;
        if (hdr->code == LVN_ITEMCHANGED) {
            int k = ListView_GetNextItem(d->grid, -1, LVNI_SELECTED);
            if (k >= 0) {
                d->layer = k;
                layer_buttons(d);
            }
        } else if (hdr->code == NM_RETURN || (hdr->code == NM_DBLCLK && ((NMITEMACTIVATE *)lp)->iItem >= 0))
            type_command(d, 23);
        else if (hdr->code == LVN_KEYDOWN && ((NMLVKEYDOWN *)lp)->wVKey == VK_DELETE)
            type_command(d, 28);
        else
            return FALSE;
        return TRUE;
    }
    if (msg != WM_COMMAND)
        return FALSE;
    int cmd = LOWORD(wp), event = HIWORD(wp);
    if (((cmd == 16 || cmd == 18) && event == EN_CHANGE) || (cmd == 17 && event == CBN_SELCHANGE)) {
        d->headline_dirty = true;
        SetDlgItemTextW(h, 31, L"Click Apply or OK to use the name, use and total thickness.");
        return TRUE;
    }
    if ((cmd == 11 && event == LBN_SELCHANGE) ||
        (event == BN_CLICKED && (cmd == IDOK || cmd == IDCANCEL || (cmd >= 12 && cmd <= 15) || cmd == 19 ||
                                 (cmd >= 21 && cmd <= 29)))) {
        type_command(d, cmd);
        return TRUE;
    }
    return FALSE;
}
static void edit_wall_types(void) {
    Json *p = plan(), *types = get(p, "wallTypes"), *s = settings(p), *walls = get(p, "walls");
    if (!count(types))
        return;
    TypeEditor d = {.types = copy(types), .usage = node(OBJECT)};
    d.exterior = find_id(d.types, text(s, "exteriorWallType"));
    d.interior = find_id(d.types, text(s, "interiorWallType"));
    if (!d.exterior)
        d.exterior = at(d.types, 0);
    if (!d.interior)
        d.interior = d.exterior;
    EACH (d.types, i)
        if (at(d.types, i) == d.exterior)
            d.index = i;
    EACH (walls, i) {
        Json *w = at(walls, i);
        const char *a = text(w, "typeId"), *b = text(get(w, "pony"), "lowerTypeId");
        if (*a)
            setnum(d.usage, a, num(d.usage, a) + 1);
        if (*b && !SAME(a, b))
            setnum(d.usage, b, num(d.usage, b) + 1);
    }
    if (native_dialog(app.instance, MAKEINTRESOURCEW(223), app.main, types_proc, (LPARAM)&d) == IDOK &&
        (json_stamp(0, types) != json_stamp(0, d.types) || !is(s, "exteriorWallType", id(d.exterior)) ||
         !is(s, "interiorWallType", id(d.interior)))) {
        setstr(s, "exteriorWallType", id(d.exterior));
        setstr(s, "interiorWallType", id(d.interior));
        setnum(s, "exteriorWallThickness", type_width(d.exterior));
        setnum(s, "interiorWallThickness", type_width(d.interior));
        put(p, "wallTypes", d.types);
        EACH (walls, i) {
            Json *w = at(walls, i);
            if (!*text(w, "typeId"))
                continue;
            double width = type_width(find_id(d.types, text(w, "typeId")));
            if (width > 0 && fabs(width - num(w, "thickness")) > .000001)
                setnum(w, "thickness", width);
        }
        d.types = NULL;
        changed(true);
    }
    drop(d.types);
    drop(d.usage);
}
static void edit_new_wall(bool reset) {
    int tool = app.tool, variant = app.variant;
    if (variant == DRAW_RAILING) {
        edit_railing_preset(reset);
        return;
    }
    WallPreset *preset = wall_preset(tool, variant);
    if (!preset)
        return;
    if (reset)
        *preset = (WallPreset){0};
    else {
        Json *data = node(OBJECT);
        bool slab = variant == SLAB_FOOTING, kind = (tool == EXTERIOR || tool == INTERIOR || tool == ROOM) &&
                                                    (!variant || variant == CURVE_INT || variant == CURVE_EXT);
        bool pony = variant == PONY_WALL || variant == CURVE_PONY || variant == GLASS_PONY;
        double width = drawing_width(tool, variant), height = drawing_height(tool, variant);
        int current = drawing_kind(tool, variant);
        setnum(data, "width", width);
        setnum(data, "height", height);
        setstr(data, "kind",
               current == DIVIDER      ? "divider"
               : current == HALF_WALL  ? "railing"
               : current == FOUNDATION ? "foundation"
                                       : "wall");
        Json *split = pony ? pony_defaults(plan(), NULL, height, variant == GLASS_PONY) : NULL;
        char info[512], size[64];
        plan_length(size, num(split, "height"), plan());
        Json *lower = find_id(get(plan(), "wallTypes"), text(split, "lowerTypeId"));
        snprintf(info, sizeof info, "%s below %s", text(lower, "name"), size);
        const Setting f[] = {
            {L"New wall", "width", slab ? L"Width" : L"Thickness", POSITIVE, 0, .01, 1200},
            {L"New wall", "height", slab ? L"Depth" : L"Height", POSITIVE, 0, 1, 12000},
            {L"New wall", "defaults", L"Use plan defaults", CHECK_BOX},
            {L"New wall", kind ? "kind" : "info", kind ? L"Kind" : L"Lower wall", kind ? CHOICE : READ_FIELD, 0,
             0, 0, kind ? "wall=Wall|divider=Room divider|railing=Half wall|foundation=Foundation" : info}};
        Inspector ui = {slab   ? L"New Slab Footings"
                        : pony ? L"New Pony Walls"
                               : L"New Walls",
                        data, f, kind || pony ? COUNT(f) : COUNT(f) - 1};
        bool ok = inspect_settings(&ui);
        if (ok) {
            int next = !kind                            ? current
                       : is(data, "kind", "divider")    ? DIVIDER
                       : is(data, "kind", "railing")    ? HALF_WALL
                       : is(data, "kind", "foundation") ? FOUNDATION
                       : tool == INTERIOR               ? INTERIOR
                                                        : EXTERIOR;
            if (next != current)
                *preset = (WallPreset){.kind = next};
            if (flag(data, "defaults"))
                *preset = (WallPreset){0};
            else {
                if (fabs(width - num(data, "width")) > .0001)
                    preset->width = num(data, "width");
                if (fabs(height - num(data, "height")) > .0001)
                    preset->height = num(data, "height");
            }
        }
        drop(split);
        drop(data);
        if (!ok)
            return;
    }
    dock_refresh(true);
    update_ui();
    redraw();
}
bool wall_command(int cmd) {
    if (cmd == NEW_WALL_OPTIONS || cmd == RESET_WALL_OPTIONS) {
        edit_new_wall(cmd == RESET_WALL_OPTIONS);
        return true;
    }
    if (cmd >= CURVE_EXT && cmd <= CURVE_PONY) {
        int base = cmd == CURVE_FOUND  ? FOUNDATION
                   : cmd == CURVE_HALF ? HALF_WALL
                   : cmd == CURVE_INT  ? INTERIOR
                                       : EXTERIOR;
        start_variant(base, cmd, NULL);
        return true;
    }
    switch (cmd) {
    case FIX_WALLS:
        select_one(NULL);
        if (repair_connections(plan(), level_id(), 6))
            changed(true);
        else
            notice(L"No loose wall ends within joining distance.");
        break;
    case WALL_TYPES_EDIT:
        edit_wall_types();
        break;
    case WALL_REGION:
        start_variant(app.view == PLAN_VIEW || walker_view() || app.view == FRAME_VIEW ? EXTERIOR : SELECT_TOOL,
                      cmd, NULL);
        break;
    case WALL_HATCH:
    case SLAB_FOOTING:
    case PONY_WALL:
    case GLASS_WALL:
    case GLASS_PONY:
        start_variant(cmd == SLAB_FOOTING ? FOUNDATION : EXTERIOR, cmd, NULL);
        break;
    case POLYGON_ROOM: {
        Json *data = get(app.prefs, "polygonRoom") ? copy(get(app.prefs, "polygonRoom")) : node(OBJECT);
        const Setting fields[] = {{L"Room", "by", L"Define by", CHOICE, 0, 0, 0,
                                   "side=Side length|corner=Radius to corner|flat=Radius to side"},
                                  {L"Room", "sides", L"Number of sides", INTEGER, 6, 3, 64},
                                  {L"Room", "size", L"Side length or radius", POSITIVE, 120, 12, 100000}};
        Inspector ui = {L"Polygon Shaped Room", data, fields, COUNT(fields)};
        if (inspect_settings(&ui)) {
            put(app.prefs, "polygonRoom", copy(data));
            preferences_save();
            start_variant(ROOM, cmd, data);
        } else
            drop(data);
        break;
    }
    default:
        return false;
    }
    return true;
}
bool wall_draw(V a, V b) {
    if (app.variant >= CURVE_EXT && app.variant <= CURVE_PONY) {
        app.bending = true;
        app.bend_a = a;
        app.bend_b = b;
        app.chain = false;
        status();
        redraw();
        return true;
    }
    if (app.variant == WALL_REGION) {
        Json *w = region_wall_at(a);
        if (w) {
            int before = count(get(plan(), "wallRegions"));
            Json *o = wall_region(w, a, b, dist(a, b) * tool_zoom() < 4, "stone-ledgestone");
            if (o) {
                select_one(o);
                if (before != count(get(plan(), "wallRegions")))
                    changed(true);
                else
                    update_ui();
            }
        }
        return true;
    }
    return false;
}
bool wall_click(V p) {
    if (app.bending && app.variant >= CURVE_EXT && app.variant <= CURVE_PONY) {
        V a = app.bend_a, b = app.bend_b;
        app.bending = false;
        changed(build_curve(a, b, p, 7.5, app.variant));
        return true;
    }
    if (app.variant == WALL_HATCH) {
        Json *w = nearest_wall(p, 18 / tool_zoom(), NULL);
        if (w) {
            if (*text(w, "hatch"))
                unset(w, "hatch");
            else
                setstr(w, "hatch", "diagonal");
            select_one(w);
            changed(true);
        }
        return true;
    }
    if (app.variant == POLYGON_ROOM) {
        Json *o = app.tool_options;
        int sides = (int)clamp(number(o, "sides", 6), 3, 64);
        changed(build_polygon(p, sides, *text(o, "by") ? text(o, "by") : "side", number(o, "size", 120)));
        return true;
    }
    return false;
}
