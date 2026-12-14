#include "desktop.h"

#define STOCK "2x3|2x4|2x6|2x8|2x10|2x12"
#define I_JOISTS "I-9.5|I-11.875|I-14|I-16"
#define STOCK_ALL STOCK "|" I_JOISTS
#define STOCK_AUTO "auto=Automatic|" STOCK_ALL
#define FRAME_LIMIT 65536
#define STORED_LIMIT 24000

static const Lumber sizes[] = {{"2x3", 2.5, 1.5, 0, 0, 3},        {"2x4", 3.5, 1.5, 0, 138, 4},
                               {"2x6", 5.5, 1.5, 129, 217, 6},    {"2x8", 7.25, 1.5, 170, 286, 8},
                               {"2x10", 9.25, 1.5, 216, 360, 10}, {"2x12", 11.25, 1.5, 263, 420, 12},
                               {"I-9.5", 9.5, 2.5, 192, 300, 0},  {"I-11.875", 11.875, 2.5, 234, 360, 0},
                               {"I-14", 14, 2.5, 264, 400, 0},    {"I-16", 16, 2.5, 288, 440, 0}};
const Lumber *lumber(const char *name) {
    if (name)
        for (int i = 0; i < COUNT(sizes); i++)
            if (SAME(name, sizes[i].size))
                return sizes + i;
    return sizes + 1;
}
const char *stock_label(const Lumber *stock) {
    if (stock->nominal)
        return stock->size;
    if (stock->depth == 11.875)
        return "11 7/8\" I-joist";
    if (stock->depth == 9.5)
        return "9 1/2\" I-joist";
    return stock->depth == 14 ? "14\" I-joist" : "16\" I-joist";
}
const Lumber *stock_depth(double depth) {
    int best = 0;
    for (int i = 0; i < COUNT(sizes); i++) {
        if (fabs(sizes[i].depth - depth) < .06)
            return sizes + i;
        if (i < 6 && fabs(sizes[i].depth - depth) < fabs(sizes[best].depth - depth))
            best = i;
    }
    return sizes + best;
}
static const Lumber *automatic_joist(Json *level) {
    double depth = number(level, "floorThickness", 12);
    for (int i = COUNT(sizes) - 1; i >= 7; i--)
        if (sizes[i].depth <= depth + 1e-6)
            return sizes + i;
    for (int i = 5; i >= 0; i--)
        if (sizes[i].depth <= depth - .75 + 1e-6)
            return sizes + i;
    return lumber("2x4");
}
const Lumber *joist_stock(Json *p, Json *level, bool ceiling) {
    Json *cfg = get(level, "framing");
    const char *size = text(cfg, ceiling ? "ceilingSize" : "floorSize");
    if (!*size)
        size = text(settings(p), ceiling ? "ceilingJoistSize" : "joistSize");
    if (*size && !SAME(size, "auto") && SAME(lumber(size)->size, size))
        return lumber(size);
    if (ceiling)
        return lumber("2x6");
    return automatic_joist(level);
}
const Lumber *header_stock(Json *p, double width) {
    Json *table = get(settings(p), "headerTable");
    Json *best = NULL, *largest = NULL;
    EACH (table, i) {
        Json *r = at(table, i);
        if (!*text(r, "size") || num(r, "upTo") <= 0)
            continue;
        if (!largest || num(r, "upTo") > num(largest, "upTo"))
            largest = r;
        if (num(r, "upTo") >= width - .000001 && (!best || num(r, "upTo") < num(best, "upTo")))
            best = r;
    }
    if (!best)
        best = largest;
    if (best) {
        const Lumber *stock = lumber(text(best, "size"));
        return is(best, "size", stock->size) ? stock : lumber("2x12");
    }
    return sizes + (width <= 36.000001 ? 2 : width <= 48.000001 ? 3 : width <= 72.000001 ? 4 : 5);
}
const char *frame_group(int group) {
    switch (group) {
    case FRAME_FLOOR:
        return "floor";
    case FRAME_CEILING:
        return "ceiling";
    case FRAME_ROOF:
        return "roof";
    case FRAME_WALL:
        return "wall";
    default:
        return "general";
    }
}
int group_id(const char *name) {
    for (int group = 1; group < FRAME_OTHER; group *= 2) {
        const char *key = frame_group(group);
        size_t len = strlen(key);
        if (!strncmp(name, key, len) && (!name[len] || name[len] == ':'))
            return group;
    }
    return FRAME_OTHER;
}
static void owner_key(char key[512], int group, Json *parent) {
    if (parent)
        snprintf(key, 512, "%s:%s", frame_group(group), id(parent));
    else
        key[0] = 0;
}
static Json *parent_object(Json *p, const char *key) {
    const char *colon = strchr(key, ':');
    if (!colon || !colon[1])
        return NULL;
    int group = group_id(key);
    if (group == FRAME_OTHER)
        return NULL;
    return find_id(get(p, group == FRAME_ROOF   ? "roofPlanes"
                          : group == FRAME_WALL ? "walls"
                                                : "levels"),
                   colon + 1);
}
bool frame_auto(Json *p, int group) {
    return option(get(settings(p), "framingAuto"), frame_group(group), true);
}
bool frame_retained(Json *p, int group, Json *parent) {
    if (!parent)
        return false;
    if (group == FRAME_WALL)
        return flag(parent, "retainFraming");
    Json *held = get(p, "framingRetained");
    if (!count(held))
        return false;
    char key[512];
    owner_key(key, group, parent);
    EACH (held, i)
        if (SAME(str(at(held, i)), key))
            return true;
    return false;
}
static bool live_member(Json *p, int group, Json *parent) {
    return !parent || (frame_auto(p, group) && !frame_retained(p, group, parent));
}
double timber_length(const Timber *m) {
    V3 d = plus(m->b, times(m->a, -1));
    return sqrt(dot3(d, d));
}
bool frame_add(HouseFrame *f, Timber m) {
    if (f->limited || f->n >= FRAME_LIMIT) {
        f->limited = true;
        return false;
    }
    double length0 = timber_length(&m);
    if (!isfinite(length0 + m.width + m.depth) || length0 < .01 || m.depth <= 0 || m.width <= 0 || !m.level)
        return false;
    if (f->cap == f->n) {
        f->cap = f->cap ? 2 * f->cap : 256;
        f->items = resize(f->items, sizeof(Timber) * (size_t)f->cap);
    }
    if (dot3(m.axis, m.axis) < .01)
        m.axis = (V3){0, 1, 0};
    f->items[f->n++] = m;
    return true;
}
void frame_note(HouseFrame *f, FrameNote note, Json *region) {
    if (f->count >= 4096) {
        f->limited = true;
        return;
    }
    if (f->count == f->capacity) {
        f->capacity = f->capacity ? 2 * f->capacity : 16;
        f->notes = resize(f->notes, sizeof(FrameNote) * (size_t)f->capacity);
    }
    if (count(region) >= 3 && count(region) <= 2048 && f->note_points + count(region) <= 65536) {
        note.points = count(region);
        note.region = resize(NULL, (size_t)note.points * sizeof(V));
        EACH (region, i)
            note.region[i] = xy(at(region, i));
        f->note_points += note.points;
    }
    f->notes[f->count++] = note;
}
void free_frame(HouseFrame *f) {
    free(f->items);
    for (int i = 0; i < f->count; i++)
        free(f->notes[i].region);
    free(f->notes);
    *f = (HouseFrame){0};
}
static double geometry_value(Json *g, int index, double fallback) {
    Json *n = at(g, index);
    return n && n->kind == NUMBER ? n->number : fallback;
}
static V3 geometry_point(Json *g, int index) {
    return (V3){geometry_value(g, index, 0), geometry_value(g, index + 1, 0), geometry_value(g, index + 2, 0)};
}
static void write_coordinate(Json *g, int i, double val) {
    Json *o = at(g, i);
    if (o && o->kind == NUMBER)
        update_number(o, round(val * 1000) / 1000);
}
bool frame_endpoints(Json *o, V *a, V *b) {
    Json *g = get(o, "g");
    if (count(g) < 8 || !get(o, "role"))
        return false;
    *a = v(geometry_value(g, 0, 0), geometry_value(g, 2, 0));
    *b = v(geometry_value(g, 3, 0), geometry_value(g, 5, 0));
    return true;
}
void frame_set_ends(Json *o, V a, V b) {
    Json *g = get(o, "g");
    if (count(g) < 8)
        return;
    write_coordinate(g, 0, a.x);
    write_coordinate(g, 2, a.y);
    write_coordinate(g, 3, b.x);
    write_coordinate(g, 5, b.y);
}
bool read_timber(Json *p, Json *o, Timber *m) {
    Json *g = get(o, "g"), *level = find_id(get(p, "levels"), text(o, "levelId"));
    if (!level || !g || g->kind != ARRAY || count(g) < 8 || !*text(o, "role"))
        return false;
    const Lumber *stock = lumber(text(o, "size"));
    Json *draw = find_id(get(p, "levels"), text(o, "planLevelId"));
    *m = (Timber){.a = geometry_point(g, 0),
                  .b = geometry_point(g, 3),
                  .axis = geometry_point(g, 8),
                  .width = geometry_value(g, 6, stock->width),
                  .depth = geometry_value(g, 7, stock->depth),
                  .level = draw ? draw : level,
                  .source = o,
                  .parent = parent_object(p, text(o, "owner")),
                  .group = group_id(text(o, "group")),
                  .role = text(o, "role"),
                  .size = stock->size,
                  .chord = text(o, "chord"),
                  .plies = (int)clamp(num(o, "plies"), 0, 16),
                  .precut = num(o, "studFor"),
                  .plumb = flag(o, "plumb"),
                  .span = num(get(o, "truss"), "span")};
    if (dot3(m->axis, m->axis) < .25)
        m->axis = (V3){0, 1, 0};
    snprintf(m->label, sizeof m->label, "%s",
             *text(o, "label") ? text(o, "label") : text(get(o, "truss"), "label"));
    return isfinite(timber_length(m)) && timber_length(m) > .01 && m->width > 0 && m->depth > 0;
}
Json *write_timber(Json *p, const Timber *m, Json *target) {
    if (!target && count(get(p, "framingMembers")) >= STORED_LIMIT)
        return NULL;
    if (!target)
        target = create(p, "framingMembers", id(m->level));
    char key[512];
    owner_key(key, m->group, m->parent);
    if (*key)
        setstr(target, "owner", key);
    else
        unset(target, "owner");
    double values[] = {m->a.x,   m->a.y,   m->a.z,    m->b.x,    m->b.y,   m->b.z,
                       m->width, m->depth, m->axis.x, m->axis.y, m->axis.z};
    Json *g = put(target, "g", node(ARRAY));
    for (int i = 0; i < COUNT(values); i++)
        push_number(g, round(values[i] * 1000) / 1000);
    setstr(target, "group", frame_group(m->group));
    setstr(target, "role", m->role);
    setstr(target, "size", m->size);
    if (m->plumb)
        setbool(target, "plumb", true);
    else
        unset(target, "plumb");
    if (m->chord && *m->chord)
        setstr(target, "chord", m->chord);
    else
        unset(target, "chord");
    if (m->label[0])
        setstr(target, "label", m->label);
    else
        unset(target, "label");
    if (m->span > 0) {
        Json *t = ensure(target, "truss", OBJECT);
        setstr(t, "label", m->label);
        setnum(t, "span", m->span);
    } else
        unset(target, "truss");
    if (m->plies)
        setnum(target, "plies", m->plies);
    else
        unset(target, "plies");
    if (m->precut)
        setnum(target, "studFor", m->precut);
    else
        unset(target, "studFor");
    return target;
}
static void set_range(Json *s, const char *key, double fallback, double lo, double hi, bool integer) {
    if (!get(s, key))
        return;
    double x = clamp(number(s, key, fallback), lo, hi);
    setnum(s, key, integer ? round(x) : x);
}
static void ensure_framing_plan(Json *p) {
    Json *sets = ensure(p, "layerSets", ARRAY), *set = find_id(sets, "framing-plan");
    if (!set) {
        set = push(sets, node(OBJECT));
        setstr(set, "id", "framing-plan");
        setstr(set, "name", "Framing Plan");
        Json *layers = ensure(set, "overrides", OBJECT);
        setbool(layers, "framing", true);
        setbool(layers, "framing-labels", true);
        setbool(layers, "rooms", false);
        setbool(layers, "room-labels", false);
        setbool(layers, "objects", false);
    }
    Json *layers = ensure(set, "overrides", OBJECT);
    if (!get(layers, "framing-lines"))
        setbool(layers, "framing-lines", true);
}
void normalize_frames(Json *p, bool loading) {
    Json *s = settings(p), *levels = get(p, "levels"), *lines = get(p, "framingLines"),
         *members = get(p, "framingMembers"), *held = get(p, "framingRetained");
    if (loading) {
        ensure_framing_plan(p);
        set_range(s, "studSpacing", 16, 8, 48, false);
        set_range(s, "joistSpacing", 16, 8, 48, false);
        set_range(s, "rafterSpacing", 24, 8, 48, false);
        set_range(s, "lookoutSpacing", 24, 12, 48, false);
        set_range(s, "topPlates", 2, 1, 3, true);
        set_range(s, "bottomPlates", 1, 1, 2, true);
        set_range(s, "headerPlies", 2, 1, 4, true);
        set_range(s, "roofBeamPlies", 2, 1, 4, true);
        if (held && held->kind != ARRAY) {
            unset(p, "framingRetained");
            held = NULL;
        }
    }
    for (int i = count(lines) - 1; i >= 0; i--) {
        Json *o = at(lines, i);
        if (!find_id(levels, text(o, "levelId")) || !get(o, "a") || !get(o, "b"))
            erase(p, o);
    }
    for (int i = count(members) - 1; i >= 0; i--) {
        Json *o = at(members, i);
        Timber m;
        if (!read_timber(p, o, &m) || (*text(o, "owner") && !m.parent))
            erase(p, o);
    }
    for (int i = count(held) - 1; i >= 0; i--)
        if (!parent_object(p, str(at(held, i))))
            remove_at(held, i);
}
void frame_transfer(Json *p, Json *from, Json *to, bool split) {
    if (!from || !to || from == to)
        return;
    Json *members = get(p, "framingMembers");
    char old[512], key[512];
    owner_key(old, FRAME_WALL, from);
    owner_key(key, FRAME_WALL, to);
    EACH (members, i) {
        Json *o = at(members, i);
        if (!is(o, "owner", old))
            continue;
        if (split) {
            V a, b;
            if (!frame_endpoints(o, &a, &b))
                continue;
            V center = mul(add(a, b), .5);
            if (dot(sub(center, pt(from, "b")), unit(vec(from))) <= .0001)
                continue;
        }
        setstr(o, "owner", key);
    }
    if (flag(from, "retainFraming"))
        setbool(to, "retainFraming", true);
}

HouseFrame build_frame(Json *p, unsigned mask, bool derived, const char *level) {
    HouseFrame f = {0};
    Json *levels = get(p, "levels");
    EACH (levels, i) {
        Json *l = at(levels, i), *below = at(levels, i - 1);
        if (level && !SAME(id(l), level) && (!below || !SAME(id(below), level)))
            continue;
        Faces faces = detect(p, id(l));
        if (faces.limited)
            f.limited = true;
        else {
            double top = f.sheathing, base = f.subfloor;
            auto_frame(&f, p, l, &faces, i, mask);
            if (i < COUNT(f.areas)) {
                f.areas[i].subfloor = f.subfloor - base;
                f.areas[i].sheathing = f.sheathing - top;
            }
        }
        free_faces(&faces);
        if (f.limited)
            break;
    }
    if (!derived) {
        int n = 0;
        for (int i = 0; i < f.n; i++) {
            Timber m = f.items[i];
            if (live_member(p, m.group, m.parent))
                f.items[n++] = m;
        }
        f.n = n;
        Json *members = get(p, "framingMembers");
        EACH (members, i) {
            Json *o = at(members, i);
            Timber m;
            if (!read_timber(p, o, &m) || !(mask & m.group))
                continue;
            if (m.parent && live_member(p, m.group, m.parent))
                continue;
            if (!m.parent)
                drawn_timber(p, &m, o);
            frame_add(&f, m);
        }
        EACH (levels, j) {
            Json *l = at(levels, j);
            if (!level || SAME(level, id(l)))
                manual_frame(&f, p, l);
        }
    }
    int n = 0;
    for (int i = 0; i < f.n; i++) {
        Timber m = f.items[i];
        if ((mask & m.group) && (!level || SAME(level, id(m.level))))
            f.items[n++] = m;
    }
    f.n = n;
    n = 0;
    for (int i = 0; i < f.count; i++) {
        FrameNote t = f.notes[i];
        if ((mask & t.group) && (!level || SAME(level, id(t.level))))
            f.notes[n++] = t;
        else
            free(t.region);
    }
    f.count = n;
    return f;
}
typedef struct {
    Json *parent;
    unsigned mask, have, build;
} FrameTarget;
typedef struct {
    FrameTarget *items;
    int n;
} FrameSelection;
static int compare_targets(const void *a, const void *b) {
    uintptr_t x = (uintptr_t)((const FrameTarget *)a)->parent, y = (uintptr_t)((const FrameTarget *)b)->parent;
    return (x > y) - (x < y);
}
static FrameTarget *find_target(const FrameSelection *selection, Json *parent) {
    if (!selection || !parent)
        return NULL;
    FrameTarget key = {.parent = parent};
    return bsearch(&key, selection->items, (size_t)selection->n, sizeof key, compare_targets);
}
static bool replace_member(Json *p, int group, Json *owner, unsigned mask, Json *parent, bool force,
                           const FrameSelection *selection) {
    if (!(group & mask) || !owner || (parent && parent != owner))
        return false;
    if (selection) {
        FrameTarget *t = find_target(selection, owner);
        return t && (t->build & group);
    }
    return force || !frame_retained(p, group, owner);
}
// Stored members have no dependent geometry. Remove their bindings before
// compacting the array so large rebuilds need only one pass over the members.
static void discard_members(Json *p, bool *removed) {
    Json *members = get(p, "framingMembers");
    if (!members)
        return;
    EACH (members, i)
        if (removed[i])
            clear_entity_bindings(p, at(members, i));
    int n = 0;
    EACH (members, i) {
        Json *item = at(members, i);
        if (removed[i])
            drop(item);
        else
            members->child[n++] = item;
    }
    members->n = n;
}
static bool store_targets(Json *p, unsigned mask, Json *parent, bool force, const FrameSelection *selection,
                          int *built) {
    HouseFrame f = build_frame(p, mask, true, NULL);
    Json *members = get(p, "framingMembers");
    int member_count = count(members);
    bool *remove = member_count ? resize(NULL, (size_t)member_count * sizeof *remove) : NULL;
    int fresh = 0, keep = 0;
    for (int j = 0; j < f.n; j++) {
        Timber m = f.items[j];
        if (replace_member(p, m.group, m.parent, mask, parent, force, selection))
            f.items[fresh++] = m;
    }
    for (int i = 0; i < member_count; i++) {
        const char *key = text(at(members, i), "owner");
        int group = group_id(key);
        remove[i] =
            (group & mask) && replace_member(p, group, parent_object(p, key), mask, parent, force, selection);
        if (!remove[i])
            keep++;
    }
    bool ok = !f.limited && fresh + keep <= STORED_LIMIT;
    if (ok) {
        discard_members(p, remove);
        for (int j = 0; j < fresh && ok; j++)
            ok = write_timber(p, f.items + j, NULL) != NULL;
    }
    if (built)
        *built = ok ? fresh : 0;
    free(remove);
    free_frame(&f);
    return ok;
}
bool store_frame(Json *p, unsigned mask, Json *parent, bool force) {
    return store_targets(p, mask, parent, force, NULL, NULL);
}
static void remove_auto_copies(Json *p, int group, Json *parent) {
    Json *members = get(p, "framingMembers");
    if (!count(members))
        return;
    bool *remove = resize(NULL, (size_t)count(members) * sizeof *remove);
    EACH (members, j) {
        const char *key = text(at(members, j), "owner");
        Json *obj = group_id(key) == group ? parent_object(p, key) : NULL;
        remove[j] = obj && (!parent || parent == obj) && !frame_retained(p, group, obj);
    }
    discard_members(p, remove);
    free(remove);
}
static bool set_retained(Json *p, int group, Json *parent, bool retain) {
    char key[512];
    owner_key(key, group, parent);
    if (group == FRAME_WALL) {
        if (retain)
            setbool(parent, "retainFraming", true);
        else
            unset(parent, "retainFraming");
    } else {
        Json *a = ensure(p, "framingRetained", ARRAY);
        if (!a)
            return false;
        for (int i = count(a) - 1; i >= 0; i--)
            if (SAME(str(at(a, i)), key))
                remove_at(a, i);
        if (retain)
            push(a, string_value(key));
        else if (!count(a))
            unset(p, "framingRetained");
    }
    return true;
}
bool retain_frame(Json *p, int group, Json *parent, bool retain) {
    if (!parent || group == FRAME_OTHER)
        return false;
    char key[512];
    owner_key(key, group, parent);
    Json *members = get(p, "framingMembers");
    bool found = false;
    EACH (members, i)
        if (is(at(members, i), "owner", key)) {
            found = true;
            break;
        }
    if (retain && !found && !store_frame(p, (unsigned)group, parent, true))
        return false;
    if (!set_retained(p, group, parent, retain))
        return false;
    if (!retain && frame_auto(p, group))
        remove_auto_copies(p, group, parent);
    return true;
}
Json *retain_timber(Json *p, const Timber *m) {
    if (m->source)
        return m->source;
    if (!m->parent || !retain_frame(p, m->group, m->parent, true))
        return NULL;
    Json *members = get(p, "framingMembers");
    EACH (members, i) {
        Json *o = at(members, i);
        Timber t;
        if (!is(o, "role", m->role) || !read_timber(p, o, &t) || t.parent != m->parent)
            continue;
        V3 a = plus(t.a, times(m->a, -1)), b = plus(t.b, times(m->b, -1));
        if (dot3(a, a) + dot3(b, b) < .00001)
            return o;
    }
    return NULL;
}
void timber_corners(const Timber *m, V3 q[8]) {
    V3 axis = normalized(plus(m->b, times(m->a, -1))), depth = normalized(m->axis);
    V3 w = normalized(normal3(axis, depth));
    if (dot3(w, w) < .25) {
        V3 ref = fabs(axis.y) < .9 ? (V3){0, 1, 0} : (V3){1, 0, 0};
        w = normalized(normal3(axis, ref));
        depth = normalized(normal3(w, axis));
    }
    V3 h = normalized((V3){axis.x, 0, axis.z});
    double c = dot3(h, axis);
    for (int i = 0; i < 8; i++) {
        V3 delta = plus(times(w, (i & 2 ? .5 : -.5) * m->width), times(depth, (i & 1 ? .5 : -.5) * m->depth));
        if (m->plumb && c > .05)
            delta = plus(delta, times(axis, -dot3(delta, h) / c));
        q[i] = plus(i & 4 ? m->b : m->a, delta);
    }
}
static int compare_vec(const void *lhs, const void *rhs) {
    V a = *(const V *)lhs, b = *(const V *)rhs;
    if (a.x != b.x)
        return a.x > b.x ? 1 : -1;
    return (a.y > b.y) - (a.y < b.y);
}
int timber_outline(const Timber *m, V q[8]) {
    V3 corners[8];
    V pts[8], hull[18];
    timber_corners(m, corners);
    for (int i = 0; i < 8; i++)
        pts[i] = v(corners[i].x, corners[i].z);
    qsort(pts, 8, sizeof(V), compare_vec);
    int n = 0;
    for (int k = 0; k < 2; k++) {
        int start = n;
        for (int j = 0; j < 8; j++) {
            V x = pts[k ? 7 - j : j];
            while (n >= start + 2 && cross(sub(hull[n - 1], hull[n - 2]), sub(x, hull[n - 2])) < 1e-9)
                n--;
            hull[n++] = x;
        }
        n--;
    }
    if (n > 8)
        return 0;
    memcpy(q, hull, sizeof(V) * (size_t)n);
    return n;
}
bool frame_plan_member(const Timber *m) {
    if (m->source && get(m->source, "g"))
        return true;
    if (SAME(m->role, "truss-web") || (m->chord && SAME(m->chord, "bottom") && m->group == FRAME_ROOF))
        return false;
    return m->group != FRAME_WALL || SAME(m->role, "stud") || SAME(m->role, "end-stud") ||
           SAME(m->role, "corner-stud") || SAME(m->role, "king") || SAME(m->role, "jack") ||
           SAME(m->role, "header");
}
bool frame_visible(Json *p, const Timber *m, bool plan_view) {
    if (m->source && object_layer(p, m->source, NULL))
        return object_visible(p, m->source, "framing", !plan_view);
    return !plan_view || visible(p, "framing", false);
}
static void wood_block(Scene *s, const Timber *m, uint32_t color0) {
    s->cut_index++;
    static const int faces[][4] = {{0, 2, 3, 1}, {4, 5, 7, 6}, {0, 1, 5, 4},
                                   {2, 6, 7, 3}, {1, 3, 7, 5}, {0, 4, 6, 2}};
    V3 q[8];
    timber_corners(m, q);
    for (int i = 0; i < COUNT(faces); i++) {
        const int *r = faces[i];
        s->triangle(s->user, q[r[0]], q[r[1]], q[r[2]], color0);
        s->triangle(s->user, q[r[2]], q[r[3]], q[r[0]], color0);
    }
}
void framing_model(Scene *s) {
    bool before = s->section_solid;
    s->section_solid = true;
    HouseFrame f =
        build_frame(s->plan, s->omit_roofs ? FRAME_EVERY & ~FRAME_ROOF : FRAME_EVERY, false, s->only_level);
    for (int i = 0; i < f.n; i++) {
        Timber m = f.items[i];
        if (s->top_level && num(m.level, "elevation") > num(s->top_level, "elevation"))
            continue;
        if (!frame_visible(s->plan, &m, false))
            continue;
        if (s->part)
            s->part(s->user, m.level, NULL, m.group == FRAME_ROOF ? "roof-framing" : "framing");
        if (s->drawing_member)
            *s->drawing_member = &m;
        uint32_t color0 = m.group == FRAME_FLOOR     ? 0xcfaa7e
                          : m.group == FRAME_CEILING ? 0xe2c196
                          : m.group == FRAME_ROOF    ? 0xd0a576
                          : m.group == FRAME_WALL    ? 0xe0b787
                                                     : 0xc79462;
        if (m.size && m.size[0] == 'I' && m.depth > 4) {
            Timber part = m;
            part.width = .375;
            part.depth = m.depth - 3;
            wood_block(s, &part, 0xb18a62);
            for (int j = -1; j <= 1; j += 2) {
                V3 shift = times(normalized(m.axis), j * (m.depth * .5 - .75));
                part.a = plus(m.a, shift);
                part.b = plus(m.b, shift);
                part.width = m.width;
                part.depth = 1.5;
                wood_block(s, &part, color0);
            }
        } else
            wood_block(s, &m, color0);
        if (s->drawing_member)
            *s->drawing_member = NULL;
    }
    free_frame(&f);
    s->section_solid = before;
}

void frame_overlay(bool enable) {
    static char previous[512];
    Json *p = plan();
    if (enable == is(p, "activeLayerSet", "framing-plan"))
        return;
    if (enable) {
        ensure_framing_plan(p);
        snprintf(previous, sizeof previous, "%s", text(p, "activeLayerSet"));
        setstr(p, "activeLayerSet", "framing-plan");
    } else {
        Json *sets = get(p, "layerSets"), *old = find_id(sets, previous);
        EACH (sets, i)
            if (!old && !is(at(sets, i), "id", "framing-plan"))
                old = at(sets, i);
        if (old)
            setstr(p, "activeLayerSet", id(old));
    }
}
static void show_framing_layer(void) {
    Json *over = visibility(plan(), false);
    setbool(over, "framing", true);
    setbool(over, "framing-lines", true);
}
const char *frame_line_kind(int cmd) {
    switch (cmd) {
    case FRAME_BLOCK:
        return "blocking";
    case FRAME_BEARING:
        return "bearing-line";
    case FRAME_DIRECTION:
        return "joist-direction";
    case FRAME_TRUSS:
        return "roof-truss";
    case FRAME_FLOOR_TRUSS:
        return "floor-truss";
    case FRAME_GIRDER:
        return "girder-truss";
    case FRAME_REF:
        return "reference-marker";
    default:
        return NULL;
    }
}
const char *framing_line_layer(Json *line) {
    return is(line, "kind", "bearing-line") || is(line, "kind", "joist-direction") ||
                   is(line, "kind", "reference-marker")
               ? "framing-lines"
               : "framing";
}
bool frame_draw(V a, V b) {
    int kind = app.variant;
    if (kind < FRAME_JOIST || kind > FRAME_REF)
        return false;
    if (kind != FRAME_REF && dist(a, b) < 6)
        return true;
    Json *p = plan();
    const char *name = frame_line_kind(kind);
    if (name) {
        Json *line = NULL, *lines = get(p, "framingLines");
        if (kind == FRAME_REF)
            EACH (lines, i)
                if (is(at(lines, i), "kind", name) && is(at(lines, i), "levelId", level_id())) {
                    line = at(lines, i);
                    break;
                }
        if (!line)
            line = create(p, "framingLines", level_id());
        setstr(line, "kind", name);
        setpt(line, "a", a);
        setpt(line, "b", b);
        if (kind == FRAME_GIRDER)
            setnum(line, "plies", 2);
        setbool(visibility(p, false), "framing-lines", true);
    } else if (!draw_member(p, floor_data(), kind, a, b)) {
        notice(kind == FRAME_BEAM || kind == FRAME_RAFTER ? L"Draw the member within a roof plane."
                                                          : L"The plan cannot store another framing member.");
        return true;
    }
    if (kind != FRAME_REF && kind != FRAME_DIRECTION && kind != FRAME_BEARING)
        show_framing_layer();
    changed(true);
    return true;
}
bool frame_click(V pos) {
    return app.variant == FRAME_REF && frame_draw(pos, pos);
}

#define CONNECTION "standard=Standard (3 studs)|reduced=Reduced (2 studs)"
#define LAP "lap=Lap 8 inches|butt=Butt ends"
#define SPACING "inline=In line|stagger=Staggered"
/* Turning off auto rebuild captures the current model for every owner.
   Subsequent one-time builds may target just one floor or ceiling. */
bool configure_framing(Json *p, Json *changes, Json *once) {
    unsigned was = 0, all = 0;
    for (int group = 1; group <= FRAME_ROOF; group *= 2)
        if (frame_auto(p, group))
            was |= group;
    if (changes)
        merge_fields(settings(p), changes);
    for (int group = 1; group <= FRAME_ROOF; group *= 2) {
        if (frame_auto(p, group)) {
            if (!(was & group))
                remove_auto_copies(p, group, NULL);
            continue;
        }
        const char *name = frame_group(group);
        if (was & group) {
            all |= group;
            continue;
        }
        if (!flag(once, name))
            continue;
        const char *where = group == FRAME_FLOOR     ? text(once, "floorLevel")
                            : group == FRAME_CEILING ? text(once, "ceilingLevel")
                                                     : "";
        if (!*where || SAME(where, "all"))
            all |= group;
        else {
            Json *l = find_id(get(p, "levels"), where);
            if (!l || !store_frame(p, (unsigned)group, l, false))
                return false;
        }
    }
    return !all || store_frame(p, all, NULL, false);
}
static Json *header_table(HWND h, Json *initial);
static Json *level_settings(HWND owner, Json *l, Json *s, Json *prior);
typedef struct {
    Json *levels;
    char member_count[96], stored[112];
} FrameEdit;
static void edit_framing(HWND h, Json *changes, void *context) {
    FrameEdit *d = context;
    Json *s = settings(plan());
    const char *groups[] = {"wall", "floor", "ceiling", "roof"};
    for (int i = 0; i < COUNT(groups); i++) {
        char automatic[64], once[64], level[64];
        snprintf(automatic, sizeof automatic, "framingAuto.%s", groups[i]);
        snprintf(once, sizeof once, "_once.%s", groups[i]);
        snprintf(level, sizeof level, "_once.%sLevel", groups[i]);
        bool enabled = !option(changes, automatic, option(get(s, "framingAuto"), groups[i], true));
        enable_inspector_field(h, once, enabled);
        if (i == 1 || i == 2)
            enable_inspector_field(h, level, enabled && flag(changes, once));
    }
    enable_inspector_field(h, "lookoutSpacing", option(changes, "lookouts", option(s, "lookouts", true)));
    if (flag(changes, "_headers")) {
        Json *table = get(changes, "headerTable");
        table = header_table(h, table ? table : get(s, "headerTable"));
        if (table)
            put(changes, "headerTable", table);
    }
    if (flag(changes, "_editLevel")) {
        Json *l =
            get(changes, "_floor") ? find_id(get(plan(), "levels"), text(changes, "_floor")) : floor_data();
        if (!l)
            return;
        Json *prior = get(d->levels, id(l)), *temp = copy(s);
        EACH (changes, i) {
            Json *v0 = at(changes, i);
            if (*v0->key != '_')
                assign_property(temp, v0->key, copy(v0));
        }
        Json *result = level_settings(h, l, temp, prior ? prior : get(l, "framing"));
        if (result)
            put(d->levels, id(l), result);
        drop(temp);
    }
}
static void apply_level_framing(Json *l, Json *result) {
    if (count(result))
        put(l, "framing", copy(result));
    else
        unset(l, "framing");
}
static void framing_defaults(void) {
    Json *p = plan(), *s = settings(p), *draft = copy(s), *levels = get(p, "levels"), *choices = node(ARRAY),
         *floors = node(ARRAY);
    FrameEdit d = {.levels = node(OBJECT)};
    setstr(list_row(choices, "All floors", NULL), "id", "all");
    EACH (levels, i) {
        Json *l = at(levels, i);
        setstr(list_row(choices, text(l, "name"), NULL), "id", id(l));
        setstr(list_row(floors, text(l, "name"), NULL), "id", id(l));
    }
    setstr(draft, "_floor", level_id());
    if (!visiting_specs()) {
        HouseFrame frame = build_frame(p, FRAME_EVERY, false, NULL);
        int frozen = 0, drawn = 0;
        Json *stored = get(p, "framingMembers");
        EACH (stored, i) {
            if (*text(at(stored, i), "owner"))
                frozen++;
            else
                drawn++;
        }
        snprintf(d.member_count, sizeof d.member_count, "%d%s", frame.n, frame.limited ? " (partial)" : "");
        snprintf(d.stored, sizeof d.stored, "%d built or retained, %d drawn", frozen, drawn);
        free_frame(&frame);
    }
    const Setting fields[] = {
        {L"Automatic rebuild", "framingAuto.wall", L"Wall framing", CHECK_BOX, 1},
        {L"Automatic rebuild", "framingAuto.floor", L"Floor framing", CHECK_BOX, 1},
        {L"Automatic rebuild", "framingAuto.ceiling", L"Ceiling framing", CHECK_BOX, 1},
        {L"Automatic rebuild", "framingAuto.roof", L"Roof framing", CHECK_BOX, 1},
        {L"Automatic rebuild", "_count", L"Current members", READ_FIELD, 0, 0, 0, d.member_count},
        {L"Automatic rebuild", "_stored", L"Stored members", READ_FIELD, 0, 0, 0, d.stored},
        {L"Automatic rebuild", "_floor", L"Floor", CHOICE, 0, 0, 0, NULL, floors},
        {L"Automatic rebuild", "_editLevel", L"Floor and ceiling", ACTION_FIELD, 0, 0, 0, "Edit Framing..."},
        {L"Build framing once", "_once.info", L"Applies to", READ_FIELD, 0, 0, 0,
         "Framing with automatic rebuild off"},
        {L"Build framing once", "_once.wall", L"Wall framing", CHECK_BOX},
        {L"Build framing once", "_once.floor", L"Floor framing", CHECK_BOX},
        {L"Build framing once", "_once.floorLevel", L"Floor", CHOICE, 0, 0, 0, NULL, choices},
        {L"Build framing once", "_once.ceiling", L"Ceiling framing", CHECK_BOX},
        {L"Build framing once", "_once.ceilingLevel", L"Ceiling", CHOICE, 0, 0, 0, NULL, choices},
        {L"Build framing once", "_once.roof", L"Roof framing", CHECK_BOX},
        {L"Walls", "studSpacing", L"Stud spacing", POSITIVE, 16, 8, 48},
        {L"Walls", "exteriorStudSize", L"Exterior studs", CHOICE, 0, 0, 0, "auto=Automatic|" STOCK},
        {L"Walls", "interiorStudSize", L"Interior studs", CHOICE, 0, 0, 0, "auto=Automatic|" STOCK},
        {L"Walls", "topPlates", L"Top plates", INTEGER, 2, 1, 3},
        {L"Walls", "bottomPlates", L"Bottom plates", INTEGER, 1, 1, 2},
        {L"Walls", "headerPlies", L"Header plies", INTEGER, 2, 1, 4},
        {L"Walls", "_headers", L"Opening widths", ACTION_FIELD, 0, 0, 0, "Header Sizes..."},
        {L"Connections", "wallCorners", L"Corners", CHOICE, 0, 0, 0, CONNECTION},
        {L"Connections", "wallIntersections", L"Intersections", CHOICE, 0, 0, 0, CONNECTION},
        {L"Connections", "wallBlockingExt", L"Exterior blocking", CHECK_BOX},
        {L"Connections", "wallBlockingInt", L"Interior blocking", CHECK_BOX},
        {L"Floors and ceilings", "frameFirstFloor", L"Frame first floor", CHOICE, 0, 0, 0,
         "auto=Automatic|yes=Yes|no=No"},
        {L"Floors and ceilings", "joistSize", L"Floor joists", CHOICE, 0, 0, 0, STOCK_AUTO},
        {L"Floors and ceilings", "ceilingJoistSize", L"Ceiling joists", CHOICE, 2, 0, 0, STOCK_ALL},
        {L"Floors and ceilings", "joistSpacing", L"Joist spacing", POSITIVE, 16, 8, 48},
        {L"Floors and ceilings", "bearJoists", L"At supports", CHOICE, 0, 0, 0, LAP},
        {L"Floors and ceilings", "floorFramingRef", L"Use reference marker", CHECK_BOX},
        {L"Floors and ceilings", "rimJoists", L"Rim joists", CHECK_BOX, 1},
        {L"Floors and ceilings", "midspanBlocking", L"Midspan blocking", CHECK_BOX, 1},
        {L"Roof", "rafterSpacing", L"Rafter spacing", POSITIVE, 24, 8, 48},
        {L"Roof", "trussChord", L"Truss chords", CHOICE, 1, 0, 0, STOCK},
        {L"Roof", "roofFramingRef", L"Use reference marker", CHECK_BOX},
        {L"Roof", "collarTies", L"Collar ties", CHECK_BOX, 1},
        {L"Roof", "ridgeBoard", L"Ridge board", CHECK_BOX, 1},
        {L"Roof", "subfascia", L"Subfascia", CHECK_BOX, 1},
        {L"Roof", "lookouts", L"Lookouts", CHECK_BOX, 1},
        {L"Roof", "lookoutSpacing", L"Lookout spacing", POSITIVE, 24, 12, 48},
        {L"Drawn members", "generalFramingSize", L"General framing", CHOICE, 2, 0, 0, STOCK_ALL},
        {L"Drawn members", "roofBeamSize", L"Roof beam", CHOICE, 4, 0, 0, STOCK},
        {L"Drawn members", "roofBeamPlies", L"Roof beam plies", INTEGER, 2, 1, 4},
        {L"Drawn members", "blockingStyle", L"Blocking pattern", CHOICE, 1, 0, 0, SPACING}};
    Inspector ui = {
        L"Build Framing",
        draft,
        fields,
        COUNT(fields),
        .context = &d,
        .on_edit = edit_framing,
        .help = L"Choose which parts to rebuild automatically as you work. Use a one-time build to replace "
                L"framing on demand. Retain Framing protects edited assemblies.\n\nJoists normally span the "
                L"shorter distance between supports. Draw a Joist Direction line to set their direction."};
    if (inspect_settings(&ui)) {
        Json *once = copy(get(draft, "_once"));
        unset(draft, "_once");
        unset(draft, "_floor");
        EACH (d.levels, i) {
            Json *result = at(d.levels, i);
            apply_level_framing(find_id(levels, result->key), result);
        }
        select_one(NULL);
        bool ok = configure_framing(p, draft, once);
        if (ok && count(once) && !visiting_specs()) {
            bool built = false;
            Json *stored = get(p, "framingMembers");
            EACH (stored, i) {
                const char *owner = text(at(stored, i), "owner");
                int group = group_id(owner);
                if (group >= FRAME_OTHER || !flag(once, frame_group(group)) || frame_auto(p, group))
                    continue;
                Json *parent = parent_object(p, owner);
                if (parent && !frame_retained(p, group, parent)) {
                    const char *which = group == FRAME_FLOOR     ? text(once, "floorLevel")
                                        : group == FRAME_CEILING ? text(once, "ceilingLevel")
                                                                 : "";
                    if (!*which || SAME(which, "all") || SAME(which, id(parent))) {
                        built = true;
                        break;
                    }
                }
            }
            bool three = app.view != PLAN_VIEW;
            if (built && !visible(p, "framing", three) &&
                native_prompt(app.main, L"Framing is hidden in this view. Turn on the framing layers?",
                              L"Build Framing", MB_YESNO | MB_ICONQUESTION) == IDYES) {
                if (three)
                    setbool(ensure(p, "layers3d", OBJECT), "framing", true);
                else
                    frame_overlay(true);
            }
        }
        changed(ok);
        drop(once);
    }
    drop(d.levels);
    drop(draft);
    drop(floors);
    drop(choices);
}
static Json *level_settings(HWND owner, Json *l, Json *s, Json *prior) {
    Json *draft = prior && prior->kind == OBJECT ? copy(prior) : node(OBJECT);
    Json *defaults = node(OBJECT);
    const char *source[] = {"joistSize", "ceilingJoistSize", "bearJoists", "bearJoists"};
    const char *keys[] = {"floorSize", "ceilingSize", "floorBear", "ceilingBear"};
    const char *fallback[] = {"auto", "2x6", "lap", "lap"};
    for (int i = 0; i < COUNT(source); i++)
        setstr(defaults, keys[i], *text(s, source[i]) ? text(s, source[i]) : fallback[i]);
    char description[128], depth[64];
    plan_length(depth, number(l, "floorThickness", 12), plan());
    const Lumber *auto_size = automatic_joist(l);
    snprintf(description, sizeof description, "%s, automatic %s", depth, stock_label(auto_size));
    const Setting fields[] = {
        {L"Floor", "floorSize", L"Joists", CHOICE, 0, 0, 0, STOCK_AUTO},
        {L"Floor", "floorSpacing", L"Spacing", POSITIVE, number(s, "joistSpacing", 16), 8, 48},
        {L"Floor", "floorBear", L"At supports", CHOICE, 0, 0, 0, LAP},
        {L"Floor", "floorRef", L"Use reference marker", CHECK_BOX, flag(s, "floorFramingRef")},
        {L"Floor", "rims", L"Rim joists", CHECK_BOX, option(s, "rimJoists", true)},
        {L"Floor", "blocking", L"Midspan blocking", CHECK_BOX, option(s, "midspanBlocking", true)},
        {L"Floor", "_structure", L"Floor structure", READ_FIELD, 0, 0, 0, description},
        {L"Ceiling", "ceilingSize", L"Joists", CHOICE, 3, 0, 0, STOCK_AUTO},
        {L"Ceiling", "ceilingSpacing", L"Spacing", POSITIVE, number(s, "joistSpacing", 16), 8, 48},
        {L"Ceiling", "ceilingBear", L"At supports", CHOICE, 0, 0, 0, LAP},
        {L"Ceiling", "ceilingRef", L"Use reference marker", CHECK_BOX, flag(s, "floorFramingRef")},
        {L"Reset", "reset", L"Use plan defaults", CHECK_BOX}};
    wchar_t caption[256], name[160];
    wide(name, COUNT(name), text(l, "name"));
    swprintf(caption, COUNT(caption), L"Framing on This Floor (%ls)", name);
    Inspector ui = {caption, draft, fields, COUNT(fields), owner, .defaults = defaults};
    bool ok = inspect_settings(&ui);
    if (!ok || flag(draft, "reset")) {
        drop(draft);
        draft = ok ? node(OBJECT) : NULL;
    } else {
        unset(draft, "reset");
        for (int i = 0; i < COUNT(fields); i++) {
            const Setting *f = fields + i;
            Json *v0 = get(draft, f->path);
            if (!v0 || f->type == READ_FIELD)
                continue;
            bool inherited = f->type == CHOICE ? is(defaults, f->path, str(v0)) : v0->number == f->initial;
            if (inherited)
                unset(draft, f->path);
        }
    }
    drop(defaults);
    return draft;
}
static void level_framing(void) {
    Json *l = floor_data();
    Json *result = level_settings(app.main, l, settings(plan()), get(l, "framing"));
    if (result) {
        apply_level_framing(l, result);
        drop(result);
        changed(true);
    }
}
static Json *default_headers(void) {
    Json *rows = node(ARRAY);
    int limits[] = {36, 48, 72, 9999};
    for (int i = 0; i < COUNT(limits); i++) {
        Json *r = push(rows, node(OBJECT));
        setnum(r, "upTo", limits[i]);
        setstr(r, "size", sizes[i + 2].size);
    }
    return rows;
}
enum { HEADER_ROWS = 512 };
typedef struct {
    Json *table;
    HWND h, grid;
    DialogLayout layout;
    bool loading;
} HeaderEdit;
static void header_columns(HWND grid) {
    const wchar_t *titles[] = {L"Opening width", L"Header", L"Openings"};
    const int widths[] = {47, 31, 22};
    fit_report_columns(grid, titles, widths, COUNT(widths));
}
static void header_select(HeaderEdit *d) {
    int k = ListView_GetNextItem(d->grid, -1, LVNI_SELECTED);
    EnableWindow(GetDlgItem(d->h, 12), count(d->table) < HEADER_ROWS);
    EnableWindow(GetDlgItem(d->h, 13), k >= 0);
    EnableWindow(GetDlgItem(d->h, 14), k >= 0 && k + 1 < count(d->table));
}
static void header_fill(HeaderEdit *d, int focus) {
    d->loading = true;
    HWND grid = d->grid;
    SendMessageW(grid, WM_SETREDRAW, FALSE, 0);
    ListView_DeleteAllItems(grid);
    int totals[HEADER_ROWS] = {0}, manual = 0;
    Json *openings = get(plan(), "openings");
    EACH (openings, i) {
        Json *o = at(openings, i);
        if (*text(o, "headerSize")) {
            manual++;
            continue;
        }
        double w = num(o, "width");
        int lo = 0, hi = count(d->table) - 1;
        while (lo < hi) {
            int mid = (lo + hi) / 2;
            if (num(at(d->table, mid), "upTo") >= w - 1e-6)
                hi = mid;
            else
                lo = mid + 1;
        }
        totals[lo]++;
    }
    EACH (d->table, i) {
        Json *row = at(d->table, i);
        wchar_t span[128], size[96], qty[32];
        if (i + 1 == count(d->table))
            wcscpy(span, i ? L"Wider openings" : L"All openings");
        else {
            char width[64];
            wchar_t formatted[64];
            plan_length(width, num(row, "upTo"), plan());
            wide(formatted, COUNT(formatted), width);
            swprintf(span, COUNT(span), L"Up to %ls", formatted);
        }
        wide(size, COUNT(size), stock_label(lumber(text(row, "size"))));
        swprintf(qty, COUNT(qty), L"%d", totals[i]);
        const wchar_t *cells[] = {span, size, qty};
        report_row(grid, cells, COUNT(cells));
    }
    wchar_t info[192];
    swprintf(info, COUNT(info), L"%d openings use this table. %d have a custom size.", count(openings) - manual,
             manual);
    SetDlgItemTextW(d->h, 16, info);
    ListView_SetItemState(grid, focus, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
    ListView_SetSelectionMark(grid, focus);
    ListView_EnsureVisible(grid, focus, FALSE);
    SendMessageW(grid, WM_SETREDRAW, TRUE, 0);
    InvalidateRect(grid, NULL, TRUE);
    d->loading = false;
    header_select(d);
}
static int insert_limit(Json *rows, Json *row) {
    int k = count(rows);
    push(rows, row);
    while (k > 0 && num(at(rows, k - 1), "upTo") > num(row, "upTo")) {
        rows->child[k] = rows->child[k - 1];
        k--;
    }
    rows->child[k] = row;
    return k;
}
static void header_action(HeaderEdit *d, int cmd) {
    Json *rows = d->table;
    int k = ListView_GetNextItem(d->grid, -1, LVNI_SELECTED);
    if (cmd == 15) {
        drop(rows);
        d->table = default_headers();
        header_fill(d, 0);
        return;
    }
    if (cmd == 14) {
        if (k < 0 || k + 1 >= count(rows))
            return;
        remove_at(rows, k);
        header_fill(d, k);
        return;
    }
    bool add = cmd == 12, wide_row = !add && k == count(rows) - 1;
    if (add ? count(rows) >= HEADER_ROWS : cmd != 13 || k < 0)
        return;
    Json *row = add ? node(OBJECT) : copy(at(rows, k));
    if (add) {
        setnum(row, "upTo", clamp(num(at(rows, count(rows) - 2), "upTo") + 24, 1, 9998));
        setstr(row, "size", "2x10");
    }
    const Setting f[] = {
        {L"Header", "upTo", L"Opening width up to", POSITIVE, 96, 1, 9998},
        {L"Header", "size", wide_row ? L"Wider openings" : L"Header size", CHOICE, 4, 0, 0, STOCK_ALL}};
    Inspector ui = {L"Header Specification", row, f + wide_row, COUNT(f) - wide_row, d->h};
    while (inspect_settings(&ui)) {
        bool conflict = false;
        EACH (rows, i)
            if ((add || i != k) && fabs(num(at(rows, i), "upTo") - num(row, "upTo")) <= 1e-6)
                conflict = true;
        if (conflict) {
            native_prompt(d->h, L"This width is already in the table. Choose a different width.",
                          L"Header Sizes", MB_OK | MB_ICONINFORMATION);
            continue;
        }
        if (!add)
            remove_at(rows, k);
        k = insert_limit(rows, row);
        row = NULL;
        header_fill(d, k);
        break;
    }
    drop(row);
}
static INT_PTR CALLBACK header_dialog(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    HeaderEdit *d = (HeaderEdit *)GetWindowLongPtrW(h, DWLP_USER);
    if (msg == WM_INITDIALOG) {
        static const DialogAnchor anchors[] = {{10, GROW_X | GROW_Y},
                                               {12, MOVE_X},
                                               {13, MOVE_X},
                                               {14, MOVE_X},
                                               {15, MOVE_X},
                                               {16, GROW_X | MOVE_Y},
                                               {IDOK, MOVE_X | MOVE_Y},
                                               {IDCANCEL, MOVE_X | MOVE_Y}};
        d = (HeaderEdit *)lp;
        SetWindowLongPtrW(h, DWLP_USER, lp);
        d->h = h;
        d->grid = GetDlgItem(h, 10);
        init_dialog_layout(h, &d->layout, anchors, COUNT(anchors));
        ListView_SetExtendedListViewStyle(d->grid, LVS_EX_GRIDLINES | LVS_EX_FULLROWSELECT |
                                                       LVS_EX_DOUBLEBUFFER | LVS_EX_LABELTIP);
        header_columns(d->grid);
        header_fill(d, 0);
        SetFocus(d->grid);
        return FALSE;
    }
    if (!d)
        return FALSE;
    if (size_dialog(h, &d->layout, msg, wp, lp)) {
        if (msg == WM_SIZE)
            header_columns(d->grid);
        return TRUE;
    }
    if (msg == WM_NOTIFY && wp == 10 && !d->loading) {
        NMHDR *event = (NMHDR *)lp;
        if (event->code == LVN_ITEMCHANGED)
            header_select(d);
        if (event->code == NM_DBLCLK && ((NMITEMACTIVATE *)lp)->iItem >= 0)
            header_action(d, 13);
        if (event->code == LVN_KEYDOWN) {
            WORD key = ((NMLVKEYDOWN *)event)->wVKey;
            if (key == VK_F2)
                header_action(d, 13);
            if (key == VK_INSERT)
                header_action(d, 12);
            if (key == VK_DELETE)
                header_action(d, 14);
        }
        return FALSE;
    }
    if (msg != WM_COMMAND)
        return FALSE;
    int cmd = LOWORD(wp);
    if (cmd == IDOK || cmd == IDCANCEL)
        EndDialog(h, cmd == IDOK);
    else if (cmd >= 12 && cmd <= 15)
        header_action(d, cmd);
    else
        return FALSE;
    return TRUE;
}
static Json *header_table(HWND h, Json *initial) {
    if (count(initial) > HEADER_ROWS) {
        native_prompt(h, L"This table has too many width limits to edit.", L"Header Sizes",
                      MB_OK | MB_ICONINFORMATION);
        return NULL;
    }
    HeaderEdit d = {0};
    if (!count(initial) || initial->kind != ARRAY)
        d.table = default_headers();
    else {
        d.table = node(ARRAY);
        EACH (initial, i) {
            Json *item = at(initial, i);
            Json *r = item->kind == OBJECT ? copy(item) : node(OBJECT);
            setnum(r, "upTo", clamp(number(item, "upTo", 9999), 1, 9999));
            if (!is(r, "size", lumber(text(r, "size"))->size))
                setstr(r, "size", "2x12");
            insert_limit(d.table, r);
        }
        // The final size covers every width above the preceding limit.
        setnum(at(d.table, count(d.table) - 1), "upTo", 9999);
    }
    if (native_dialog(app.instance, MAKEINTRESOURCEW(228), h, header_dialog, (LPARAM)&d) == 1)
        return d.table;
    drop(d.table);
    return NULL;
}
static void edit_headers(void) {
    Json *s = settings(plan()), *table = header_table(app.main, get(s, "headerTable"));
    if (table) {
        put(s, "headerTable", table);
        changed(true);
    }
}
static bool manual_assembly(Json *p, Json *o, int *mask, Json **parent) {
    *parent = o;
    *mask = 0;
    const char *group = entity_group(p, o);
    if (SAME(group, "walls"))
        *mask = FRAME_WALL;
    else if (SAME(group, "roofPlanes"))
        *mask = FRAME_ROOF;
    else if (SAME(group, "roomTags")) {
        *parent = find_id(get(p, "levels"), text(o, "levelId"));
        *mask = FRAME_FLOOR | FRAME_CEILING;
    } else if (o == app.preview_member || SAME(group, "framingMembers")) {
        *parent = parent_object(p, text(o, "owner"));
        *mask = group_id(text(o, "owner"));
    }
    return *mask && *parent;
}
bool rebuildable_parent(Json *p, Json *member) {
    const char *owner = text(member, "owner");
    Json *parent = parent_object(p, owner);
    return parent && !frame_retained(p, group_id(owner), parent);
}
static void selected_frame(int cmd) {
    Json *p = plan();
    int n = selection_count();
    FrameSelection selection = {.items = n ? resize(NULL, (size_t)n * sizeof(FrameTarget)) : NULL};
    for (int i = 0; i < n; i++) {
        Json *o = selected_at(i), *parent = NULL;
        int mask = 0;
        if (cmd == FRAME_PARENT && !rebuildable_parent(p, o))
            continue;
        if (!manual_assembly(p, o, &mask, &parent))
            continue;
        selection.items[selection.n++] = (FrameTarget){.parent = parent, .mask = (unsigned)mask};
    }
    if (!selection.n) {
        free(selection.items);
        notice(cmd == FRAME_PARENT ? L"Select stored framing whose parent is not retained."
                                   : L"Select a wall, room, roof plane or stored framing member first.");
        return;
    }
    qsort(selection.items, (size_t)selection.n, sizeof(FrameTarget), compare_targets);
    int unique = 0;
    for (int i = 0; i < selection.n; i++) {
        FrameTarget t = selection.items[i];
        if (unique && selection.items[unique - 1].parent == t.parent)
            selection.items[unique - 1].mask |= t.mask;
        else
            selection.items[unique++] = t;
    }
    selection.n = unique;
    if (cmd == FRAME_KEEP) {
        Json *members = get(p, "framingMembers");
        EACH (members, i) {
            const char *key = text(at(members, i), "owner");
            FrameTarget *t = find_target(&selection, parent_object(p, key));
            if (t)
                t->have |= group_id(key);
        }
    }
    unsigned build = 0, released = 0;
    bool ok = true;
    for (int i = 0; i < selection.n && ok; i++) {
        FrameTarget *t = selection.items + i;
        for (int group = 1; group <= FRAME_ROOF && ok; group *= 2) {
            if (!(t->mask & group))
                continue;
            bool retained = frame_retained(p, group, t->parent);
            if (cmd == FRAME_KEEP) {
                if (!retained && !(t->have & group))
                    t->build |= group;
                if (retained && frame_auto(p, group))
                    released |= group;
                ok = set_retained(p, group, t->parent, !retained);
            } else if (!retained && (cmd == FRAME_PARENT || !frame_auto(p, group)))
                t->build |= group;
        }
        build |= t->build;
    }
    if (!build && cmd != FRAME_KEEP) {
        free(selection.items);
        if (app.status)
            SetWindowTextW(app.status, L"Selected framing is automatic or retained. No rebuild is needed.");
        return;
    }
    select_one(NULL);
    for (int group = 1; group <= FRAME_ROOF && ok; group *= 2)
        if (released & group)
            remove_auto_copies(p, group, NULL);
    int built = 0;
    if (ok && build)
        ok = store_targets(p, build, NULL, false, &selection, &built);
    free(selection.items);
    changed(ok);
    if (ok && app.status && cmd != FRAME_KEEP) {
        wchar_t label[128];
        swprintf(label, COUNT(label), L"Rebuilt %d framing member%ls.", built, built == 1 ? L"" : L"s");
        SetWindowTextW(app.status, label);
    }
}
// Earlier plans temporarily hid the building's 3D layers in a framing
// overview. Restore the recorded overrides without hiding layers the user
// has turned back on since. New views isolate framing inside their own tab.
static bool restore_overview(Json *p, bool show) {
    Json *stash = get(p, "framingOverview"), *old = get(stash, "layers"), *layers = visibility(p, true);
    if (!old || old->kind != OBJECT || !layers || layers->kind != OBJECT)
        return false;
    EACH (old, i) {
        Json *prior = at(old, i), *live = get(layers, prior->key);
        if (!live || live->kind != J_BOOL || live->number)
            continue;
        if (prior->kind == NIL)
            unset(layers, prior->key);
        else if (prior->kind == J_BOOL)
            setbool(layers, prior->key, prior->number != 0);
    }
    Json *before = get(stash, "framing");
    if (!show)
        setbool(layers, "framing", false);
    else if (before && before->kind == J_BOOL)
        setbool(layers, "framing", before->number != 0);
    else
        unset(layers, "framing");
    unset(p, "framingOverview");
    return true;
}
static void framing_overview(bool ortho) {
    if (restore_overview(plan(), true)) {
        changed(true);
        if (app.view == PLAN_VIEW || app.view == FRAME_VIEW)
            show_view(ORBIT_VIEW);
        return;
    }
    if (app.view == FRAME_VIEW && orthographic_view() == ortho && !current_camera()) {
        view_command(VIEW_CLOSE);
        return;
    }
    if (!open_overview(FRAME_VIEW, ortho))
        return;
    if (!app.fit_box.has_frame && app.main &&
        native_prompt(app.main, L"No framing members are visible. Open Build Framing?", L"Build Framing",
                      MB_ICONQUESTION | MB_YESNO) == IDYES) {
        framing_defaults();
        fit_overview();
        redraw();
    }
}
bool frame_command(int cmd) {
    if (cmd >= FRAME_JOIST && cmd <= FRAME_REF) {
        start_variant(LINE_TOOL, cmd, NULL);
        return true;
    }
    Json *p = plan();
    switch (cmd) {
    case FRAMING_DEFAULTS:
        framing_defaults();
        break;
    case FRAME_LEVEL:
        level_framing();
        break;
    case FRAME_HEADERS:
        edit_headers();
        break;
    case FRAME_SELECTED:
    case FRAME_PARENT:
    case FRAME_KEEP:
        selected_frame(cmd);
        break;
    case FRAME_ALL: {
        unsigned mask = 0;
        for (int i = 1; i <= FRAME_ROOF; i *= 2)
            if (!frame_auto(p, i))
                mask |= i;
        select_one(NULL);
        changed(!mask || store_frame(p, mask, NULL, false));
        break;
    }
    case FRAME_PLAN:
        frame_overlay(!is(p, "activeLayerSet", "framing-plan"));
        select_one(NULL);
        changed(true);
        show_view(PLAN_VIEW);
        break;
    case FRAME_VIEW:
    case FRAME_ORTHO:
        framing_overview(cmd == FRAME_ORTHO);
        break;
    case SHOW_FRAME: {
        bool on = app.view != FRAME_VIEW && !visible(p, "framing", true);
        if (on || !restore_overview(p, false))
            setbool(ensure(p, "layers3d", OBJECT), "framing", on);
        changed(true);
        if (app.view == PLAN_VIEW || app.view == FRAME_VIEW)
            show_view(ORBIT_VIEW);
        break;
    }
    default:
        return false;
    }
    return true;
}

bool timber_matches(const Timber *a, const Timber *b) {
    if (a->parent != b->parent || !SAME(a->role, b->role) || a->group != b->group)
        return false;
    V3 u = plus(a->a, times(b->a, -1)), v0 = plus(a->b, times(b->b, -1));
    return dot3(u, u) + dot3(v0, v0) < .00001;
}
/* A hit on a live assembly is transient. Its first edit makes a retained copy. */
Json *timber_pick(const Timber *m) {
    if (!m)
        return NULL;
    if (m->source)
        return item_locked(m->source) ? NULL : m->source;
    if (!m->parent || layer_locked("framing"))
        return NULL;
    Json *proxy = write_timber(plan(), m, node(OBJECT));
    if (!proxy)
        return NULL;
    setstr(proxy, "id", "auto:member");
    setstr(proxy, "levelId", id(m->level));
    if (app.preview_member && selected(app.preview_member))
        toggle_selection(app.preview_member);
    drop(app.preview_member);
    app.preview_member = proxy;
    return proxy;
}
Json *pick_frame_member(V pos, Json *fallback) {
    Json *p = plan();
    if (layer_locked("framing") || !visible(p, "framing", false) || get(fallback, "g") ||
        SAME(entity_group(p, fallback), "framingLines"))
        return fallback;
    HouseFrame f = build_frame(p, FRAME_EVERY, false, level_id());
    const Timber *best = NULL;
    double score = INFINITY;
    for (int i = 0; i < f.n; i++) {
        Timber *m = f.items + i;
        if (m->source || !m->parent || !frame_plan_member(m) || !frame_visible(p, m, true))
            continue;
        V a = v(m->a.x, m->a.z), b = v(m->b.x, m->b.z);
        double distance = dist(pos, closest(pos, a, b));
        if (distance > fmax(m->width, m->depth) * .5 + 3 / tool_zoom())
            continue;
        V q[8];
        int n = timber_outline(m, q);
        bool within = inside(pos, q, n);
        if (!within && distance * tool_zoom() > 3)
            continue;
        double value = (within ? 0 : 10) + distance * tool_zoom() + (dist(a, b) > .1 ? 1 : 0);
        if (SAME(m->role, "top-plate") || SAME(m->role, "bottom-plate"))
            value += 20;
        if (value < score) {
            best = m;
            score = value;
        }
    }
    if (best)
        fallback = timber_pick(best);
    free_frame(&f);
    return fallback;
}
bool resolve_frame_edit(void) {
    Json *o = app.preview_member;
    if (!o || !selected(o))
        return true;
    Timber m;
    if (!read_timber(plan(), o, &m) || !m.parent)
        return false;
    m.source = NULL;
    Json *stored = retain_timber(plan(), &m);
    if (!stored)
        return false;
    if (app.sel == o)
        app.sel = stored;
    for (int i = 0; i < app.others_count; i++)
        if (app.others[i] == o)
            app.others[i] = stored;
    return true;
}
void change_member_axis(Timber *m) {
    V3 d = normalized(plus(m->b, times(m->a, -1)));
    if (SAME(m->role, "roof-beam"))
        m->axis = (V3){0, 1, 0};
    else if (hypot(d.x, d.z) > 1e-8)
        m->axis = normalized(plus((V3){0, 1, 0}, times(d, -d.y)));
}
static double line_spacing(Json *line) {
    Json *above = at(get(plan(), "levels"), app.level + 1), *l = above ? above : floor_data();
    double spacing = number(get(l, "framing"), above ? "floorSpacing" : "ceilingSpacing",
                            number(settings(plan()), "joistSpacing", 16));
    return num(line, "spacing") >= 4 ? clamp(num(line, "spacing"), 4, 96) : clamp(spacing, 8, 48);
}
void joist_line_label(Json *line, char label[88]) {
    Json *above = at(get(plan(), "levels"), app.level + 1);
    const char *size = text(line, "size");
    if (!*size || SAME(size, "auto"))
        size = joist_stock(plan(), above ? above : floor_data(), !above)->size;
    snprintf(label, 88, "%s @ %g\" O.C.", size, line_spacing(line));
}
typedef struct {
    Inspector *ui;
    Json *previous, *model, *line;
    uint64_t stamp;
    char info[160];
} FrameLineEdit;

static void frame_line_values(Json *t, Json *previous) {
    if (is(t, "kind", "reference-marker")) {
        setpt(t, "b", pt(t, "a"));
        return;
    }
    if (fabs(num(previous, "_length") - num(t, "_length")) > 1e-7 ||
        fabs(num(previous, "_angle") - num(t, "_angle")) > 1e-7)
        setpt(t, "b", add(pt(t, "a"), rotate(v(num(t, "_length"), 0), -num(t, "_angle"))));
    else {
        setnum(t, "_length", length(vec(t)));
        setnum(t, "_angle", -atan2(vec(t).y, vec(t).x));
    }
    if (is(t, "kind", "joist-direction") && !flag(t, "_custom")) {
        if (!flag(previous, "_custom") && fabs(num(t, "spacing") - num(previous, "spacing")) > 1e-7)
            setbool(t, "_custom", true);
        else
            setnum(t, "spacing", line_spacing(NULL));
    }
}
static void apply_frame_line(Json *o, Json *draft) {
    unset(draft, "_length");
    unset(draft, "_angle");
    bool defaults = is(o, "kind", "joist-direction") && !flag(draft, "_custom");
    unset(draft, "_custom");
    merge_fields(o, draft);
    if (defaults)
        unset(o, "spacing");
    if (!*text(o, "size"))
        unset(o, "size");
    if (!*text(o, "style"))
        unset(o, "style");
}
static void framing_example(HDC dc, RECT r, Json *draft, void *ctx) {
    FrameLineEdit *e = ctx;
    SpecPreview pv = {.plan = e->model, .technique = 3, .scale = 1};
    pv.flat = bounds(e->model, level_id());
    include(&pv.flat, pt(draft, "a"));
    include(&pv.flat, pt(draft, "b"));
    preview_paint(&pv, dc, r);
}
static void line_feedback(FrameLineEdit *e, Json *t) {
    Json *draft = copy(t);
    apply_frame_line(e->line, draft);
    drop(draft);
    if (is(t, "kind", "joist-direction")) {
        joist_line_label(t, e->info);
        return;
    }
    if (is(t, "kind", "reference-marker") || is(t, "kind", "bearing-line"))
        return;
    HouseFrame f = build_frame(e->model, FRAME_EVERY, false, level_id());
    int count0 = 0;
    const char *label = "";
    for (int i = 0; i < f.n; i++) {
        Timber *m = f.items + i;
        if (m->source != e->line)
            continue;
        if (*m->label)
            label = m->label;
        count0++;
    }
    if (f.limited)
        strcpy(e->info, "Framing limit reached.");
    else if (is(t, "kind", "blocking"))
        snprintf(e->info, sizeof e->info, "%d", count0);
    else
        snprintf(e->info, sizeof e->info, "%s",
                 *label                         ? label
                 : length(vec(t)) < 24          ? "Trusses need at least 24 inches."
                 : is(t, "kind", "floor-truss") ? "Place inside a floor or ceiling."
                                                : "Draw across roof planes.");
    free_frame(&f);
}
static void framing_line_edits(HWND h, Json *edits, void *ctx) {
    FrameLineEdit *e = ctx;
    Json *t = inspector_draft(e->ui->target, edits);
    frame_line_values(t, e->previous);
    bool marker = is(t, "kind", "reference-marker");
    e->ui->validation_error = NULL;
    if (!marker && length(vec(t)) < 1 - 1e-7) {
        e->ui->validation_error = L"The endpoints must be at least one inch apart.";
        drop(t);
        return;
    }
    if (!marker) {
        const char *keys[] = {"b.x", "b.y", "_length", "_angle", "_custom", "spacing"};
        for (int i = 0; i < COUNT(keys); i++)
            sync_inspector_field(h, e->ui->target, edits, t, keys[i]);
        enable_inspector_field(h, "spacing", flag(t, "_custom"));
    }
    uint64_t stamp = json_stamp(0, t);
    if (e->stamp != stamp) {
        line_feedback(e, t);
        e->stamp = stamp;
        refresh_inspector_field(h, "_info");
    }
    drop(e->previous);
    e->previous = t;
}
static bool line_specification(Json *o) {
    bool marker = is(o, "kind", "reference-marker"), bearing = is(o, "kind", "bearing-line"),
         joist = is(o, "kind", "joist-direction"), block = is(o, "kind", "blocking");
    Json *draft = copy(o);
    FrameLineEdit e = {0};
    int n = 0;
    Setting fields[14];
    fields[n++] = (Setting){L"Line", "a.x", marker ? L"X" : L"Start X", DISTANCE, 0, -1e7, 1e7};
    fields[n++] = (Setting){L"Line", "a.y", marker ? L"Y" : L"Start Y", DISTANCE, 0, -1e7, 1e7};
    if (!marker) {
        setnum(draft, "_length", length(vec(o)));
        setnum(draft, "_angle", -atan2(vec(o).y, vec(o).x));
        fields[n++] = (Setting){L"Line", "b.x", L"End X", DISTANCE, 0, -1e7, 1e7};
        fields[n++] = (Setting){L"Line", "b.y", L"End Y", DISTANCE, 0, -1e7, 1e7};
        fields[n++] = (Setting){L"Line", "_length", L"Length", POSITIVE, 0, 1, 1e7};
        fields[n++] = (Setting){L"Line", "_angle", L"Angle (degrees)", DEGREES, 0, -360, 360};
    }
    if (marker || bearing) {
        fields[n++] = (Setting){
            L"Line",   "_guide",
            L"Effect", READ_FIELD,
            0,         0,
            0,         marker ? "Reference for joists and rafters." : "Joists lap or butt at this line."};
    } else {
        fields[n++] = (Setting){L"Framing",
                                "size",
                                joist   ? L"Joists"
                                : block ? L"Block size"
                                        : L"Chords",
                                CHOICE,
                                0,
                                0,
                                0,
                                joist   ? "=Use defaults|2x6|2x8|2x10|2x12|" I_JOISTS
                                : block ? "=Use defaults|" STOCK_ALL
                                        : "=Use defaults|2x4|2x6"};
        if (joist) {
            setbool(draft, "_custom", get(o, "spacing") != NULL);
            setnum(draft, "spacing", line_spacing(o));
            fields[n++] = (Setting){L"Framing", "_custom", L"Custom spacing", CHECK_BOX};
            fields[n++] = (Setting){L"Framing", "spacing", L"Spacing on center", POSITIVE, 0, 8, 48};
        }
        if (is(o, "kind", "girder-truss"))
            fields[n++] = (Setting){L"Framing", "plies", L"Plies", INTEGER, 2, 1, 4};
        if (block)
            fields[n++] = (Setting){L"Framing", "style", L"Pattern", CHOICE, 0, 0, 0, "=Use defaults|" SPACING};
        fields[n++] = (Setting){
            L"Framing", "_info", joist ? L"Label" : block ? L"Blocks" : L"Truss", READ_FIELD, 0, 0, 0, e.info};
        if (joist)
            fields[n++] = (Setting){L"Framing", "_effect", L"Effect", READ_FIELD,
                                    0,          0,         0,         "Joists run parallel to the line."};
    }
    e.previous = copy(draft);
    Inspector ui = {L"Framing Line Specification", draft,        fields, n, .on_edit = framing_line_edits,
                    .diagram = framing_example,    .context = &e};
    e.ui = &ui;
    if (!visiting_specs()) {
        // The preview only needs the framing inputs. Leave imported artwork, textures and layouts out.
        const char *groups[] = {
            "levels",    "layerSets",     "activeLayerSet", "framingMembers", "framingLines", "framingRetained",
            "walls",     "openings",      "wallTypes",      "beams",          "roofPlanes",   "skylights",
            "dormers",   "roomTags",      "stairs",         "ceilingPlanes",  "settings",     "decks",
            "roomTypes", "roomTypeEdits", "foundation"};
        e.model = node(OBJECT);
        for (int i = 0; i < COUNT(groups); i++)
            if (get(plan(), groups[i]))
                put(e.model, groups[i], copy(get(plan(), groups[i])));
        e.line = find_id(get(e.model, "framingLines"), id(o));
        setbool(visibility(e.model, false), "framing", true);
        setbool(visibility(e.model, false), "framing-lines", true);
        setbool(visibility(e.model, false), "framing-labels", false);
    }
    if (inspect_settings(&ui)) {
        if (visiting_specs() || marker)
            frame_line_values(draft, e.previous);
        if (!marker && length(vec(draft)) < 1 - 1e-7)
            changed(false);
        else {
            apply_frame_line(o, draft);
            changed(true);
        }
    }
    drop(e.previous);
    drop(e.model);
    drop(draft);
    return true;
}
typedef struct {
    Inspector *ui;
    Timber original;
    Json *previous;
    bool vertical;
} MemberEdit;
static double top_offset(const Timber *m) {
    return m->depth * .5 / fmax(.2, fabs(m->axis.y));
}
static bool moved_field(Json *o, Json *prev, const char *key) {
    return fabs(num(o, key) - num(prev, key)) > 1e-7;
}
/* Synchronize the span and its endpoints. Heights refer to the upper edge,
   while the stored timber runs along its centerline. */
static bool member_values(MemberEdit *edit, Json *draft, Json *previous, Timber *out) {
    Timber m = edit->original;
    double base = num(m.level, "elevation");
    const Lumber *stock = lumber(text(draft, "size"));
    m.role = text(draft, "role");
    m.size = stock->size;
    m.plies = (int)clamp(num(draft, "plies"), 1, 12);
    bool beam = SAME(m.role, "roof-beam");
    bool stock_change = !is(previous, "size", m.size);
    if ((stock_change || beam != is(previous, "role", "roof-beam") ||
         (beam && moved_field(draft, previous, "plies"))) &&
        !moved_field(draft, previous, "width"))
        setnum(draft, "width", stock->width * (beam ? m.plies : 1));
    if (stock_change && !moved_field(draft, previous, "depth"))
        setnum(draft, "depth", stock->depth);
    m.width = num(draft, "width");
    m.depth = num(draft, "depth");
    m.plumb = flag(draft, "plumb");
    snprintf(m.label, sizeof m.label, "%s", text(draft, "label"));
    V a = v(num(draft, "ax"), num(draft, "az")), b = v(num(draft, "bx"), num(draft, "bz"));
    if (edit->vertical) {
        double bottom = base + num(draft, "bottom"), height = num(draft, "_height");
        if (height < .1)
            return false;
        if (fabs(height - fabs(m.b.y - m.a.y)) > 1e-7)
            m.precut = 0;
        bool up = m.a.y <= m.b.y;
        m.a = (V3){a.x, bottom + (up ? 0 : height), a.y};
        m.b = (V3){a.x + b.x - edit->original.a.x, bottom + (up ? height : 0), a.y + b.y - edit->original.a.z};
    } else {
        if (moved_field(draft, previous, "_length")) {
            V u = unit(sub(b, a));
            if (length(u) < .5)
                u = v(1, 0);
            b = add(a, mul(u, num(draft, "_length")));
            setnum(draft, "bx", b.x);
            setnum(draft, "bz", b.y);
        }
        double run0 = dist(a, b);
        if (run0 < 1 - 1e-7)
            return false;
        setnum(draft, "_length", run0);
        bool height = moved_field(draft, previous, "ay") || moved_field(draft, previous, "by");
        if (height && is(previous, "follow", text(draft, "follow")))
            setstr(draft, "follow", "");
        m.a = (V3){a.x, base + num(draft, "ay"), a.y};
        m.b = (V3){b.x, base + num(draft, "by"), b.y};
        if (fabs((m.b.y - m.a.y) - (edit->original.b.y - edit->original.a.y)) > 1e-7 ||
            dist(a, v(edit->original.a.x, edit->original.a.z)) > .00001 ||
            dist(b, v(edit->original.b.x, edit->original.b.z)) > .00001 ||
            beam != SAME(edit->original.role, "roof-beam"))
            change_member_axis(&m);
        double offset = top_offset(&m);
        m.a.y -= offset;
        m.b.y -= offset;
        if (!m.parent && *text(draft, "follow")) {
            drawn_timber(plan(), &m, draft);
            setnum(draft, "ay", m.a.y + top_offset(&m) - base);
            setnum(draft, "by", m.b.y + top_offset(&m) - base);
            setbool(draft, "plumb", m.plumb);
        }
    }
    if (timber_length(&m) < .1)
        return false;
    *out = m;
    return true;
}
static void member_edited(HWND h, Json *changes, void *ctx) {
    MemberEdit *edit = ctx;
    Json *t = inspector_draft(edit->ui->target, changes);
    Timber m;
    if (!member_values(edit, t, edit->previous, &m)) {
        edit->ui->validation_error =
            L"The member must have a positive length and a horizontal span of at least one inch.";
        drop(t);
        return;
    }
    edit->ui->validation_error = NULL;
    const char *keys[] = {"width", "depth", "_length", "bx", "bz", "ay", "by", "follow", "plumb"};
    for (int i = 0; i < COUNT(keys); i++)
        sync_inspector_field(h, edit->ui->target, changes, t, keys[i]);
    drop(edit->previous);
    edit->previous = t;
}
bool frame_specification(Json *o) {
    if (!o)
        return false;
    if (SAME(entity_group(plan(), o), "framingLines"))
        return line_specification(o);
    Timber m;
    if (!read_timber(plan(), o, &m))
        return false;
    if (!m.parent)
        drawn_timber(plan(), &m, o);
    Json *draft = node(OBJECT), *roles = node(ARRAY), *names = get(app.lib.data, "timberRoles");
    EACH (names, i) {
        Json *name = at(names, i);
        setstr(list_row(roles, str(name), NULL), "id", name->key);
    }
    if (!get(names, m.role))
        setstr(list_row(roles, m.role, NULL), "id", m.role);
    setstr(draft, "role", m.role);
    setstr(draft, "size", m.size);
    setstr(draft, "label", m.label);
    setstr(draft, "follow", text(o, "follow"));
    setbool(draft, "plumb", m.plumb);
    setnum(draft, "plies", fmax(1, m.plies));
    double base = num(m.level, "elevation"), run0 = hypot(m.b.x - m.a.x, m.b.z - m.a.z);
    bool vertical = run0 < 1 && fabs(m.a.y - m.b.y) >= .1;
    double values[] = {m.a.x,   m.a.z,  m.a.y + top_offset(&m) - base,
                       m.b.x,   m.b.z,  m.b.y + top_offset(&m) - base,
                       m.width, m.depth};
    const char *keys[] = {"ax", "az", "ay", "bx", "bz", "by", "width", "depth"};
    for (int i = 0; i < COUNT(keys); i++)
        setnum(draft, keys[i], values[i]);
    Setting fields[18] = {{L"Member", "role", L"Role", CHOICE, 0, 0, 0, NULL, roles},
                          {L"Member", "size", L"Stock", CHOICE, 0, 0, 0, STOCK_ALL},
                          {L"Member", "width", L"Actual width", POSITIVE, m.width, .01, 1200},
                          {L"Member", "depth", L"Actual depth", POSITIVE, m.depth, .01, 1200},
                          {L"Member", "plies", L"Plies", INTEGER, fmax(1, m.plies), 1, 12},
                          {L"Member", "plumb", L"Plumb cuts", CHECK_BOX, m.plumb},
                          {L"Member", "label", L"Plan label", LABEL}};
    int n = 7;
    bool keep = m.parent && frame_retained(plan(), m.group, m.parent);
    char owner[512];
    if (m.parent) {
        if (m.group == FRAME_FLOOR || m.group == FRAME_CEILING)
            format_utf8(owner, sizeof owner, "%s platform of %.400s",
                        m.group == FRAME_FLOOR ? "Floor" : "Ceiling", text(m.parent, "name"));
        else
            strcpy(owner, m.group == FRAME_WALL ? "Wall framing" : "Roof plane framing");
        setbool(draft, "_retainAssembly", keep);
        fields[n++] = (Setting){L"Member", "_source", L"Built from", READ_FIELD, 0, 0, 0, owner};
        fields[n++] = (Setting){L"Member", "_retainAssembly", L"Retain Framing", CHECK_BOX};
    }
    fields[n++] = (Setting){L"Position", "ax", vertical ? L"X" : L"Start X", DISTANCE};
    fields[n++] = (Setting){L"Position", "az", vertical ? L"Y" : L"Start Y", DISTANCE};
    if (vertical) {
        setnum(draft, "bottom", fmin(m.a.y, m.b.y) - base);
        setnum(draft, "_height", fabs(m.b.y - m.a.y));
        fields[n++] = (Setting){L"Position", "bottom", L"Bottom above floor", DISTANCE};
        fields[n++] = (Setting){L"Position", "_height", L"Height", POSITIVE, 0, .1, 1e6};
    } else {
        setnum(draft, "_length", run0);
        fields[n++] = (Setting){L"Position", "ay", L"Start top above floor", DISTANCE};
        fields[n++] = (Setting){L"Position", "bx", L"End X", DISTANCE};
        fields[n++] = (Setting){L"Position", "bz", L"End Y", DISTANCE};
        fields[n++] = (Setting){L"Position", "by", L"End top above floor", DISTANCE};
        fields[n++] = (Setting){L"Position", "_length", L"Plan length", POSITIVE, 0, 1, 1e6};
        if (!m.parent)
            fields[n++] =
                (Setting){L"Position", "follow", L"Follow", CHOICE,
                          0,           0,        0,         "=Fixed|platform=Floor or ceiling|roof=Roof"};
    }
    if (m.parent) {
        const char *note = keep && frame_auto(plan(), m.group)
                               ? "Uncheck Retain Framing to restore automatic framing."
                           : keep                    ? "Kept during rebuilds"
                           : o == app.preview_member ? "Editing retains the assembly"
                                                     : "Rebuilding replaces this member unless retained.";
        fields[n++] = (Setting){L"Position", "_state", L"Framing", READ_FIELD, 0, 0, 0, note};
    }
    Inspector ui = {L"Framing Member Specification", draft, fields, n, .on_edit = member_edited};
    MemberEdit edit = {&ui, m, copy(draft), vertical};
    ui.context = &edit;
    uint64_t initial = json_stamp(0, draft);
    if (inspect_settings(&ui)) {
        Timber result;
        if (!member_values(&edit, draft, edit.previous, &result))
            changed(false);
        else if (json_stamp(0, draft) != initial) {
            bool live = o == app.preview_member;
            bool retain = flag(draft, "_retainAssembly");
            if (keep && !retain && frame_auto(plan(), m.group)) {
                select_one(NULL);
                changed(retain_frame(plan(), m.group, m.parent, false));
            } else if (live && (!selected(o) || !resolve_frame_edit()))
                changed(false);
            else if (!live && m.parent && keep != retain && !set_retained(plan(), m.group, m.parent, retain))
                changed(false);
            else {
                if (live)
                    o = app.sel;
                if (!m.parent) {
                    if (*text(draft, "follow"))
                        setstr(o, "follow", text(draft, "follow"));
                    else
                        unset(o, "follow");
                }
                changed(write_timber(plan(), &result, o) != NULL);
            }
        } else if (visiting_specs())
            changed(true);
    }
    drop(edit.previous);
    drop(roles);
    drop(draft);
    return true;
}
