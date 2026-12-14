#include "desktop.h"

#define SCOPES "component=Component|object=Object|room=Room|floor=Floor|plan=Plan"

static Json *painter(void) {
    Json *state = ensure(app.prefs, "materials", OBJECT);
    if (!state && app.prefs)
        state = put(app.prefs, "materials", node(OBJECT));
    return state;
}
Json *paint_current(void) {
    Json *value = get(painter(), "material");
    if (value && value->kind == NIL)
        return NULL;
    Json *m = catalog_material(plan(), str(value));
    return m ? m : catalog_material(plan(), "paint-white");
}
void paint_activate(Json *mat) {
    Json *state = painter();
    if (mat) {
        setstr(state, "material", id(mat));
        Json *recent = ensure(state, "recent", ARRAY);
        if (!recent)
            recent = put(state, "recent", node(ARRAY));
        for (int j = count(recent) - 1; j >= 0; j--)
            if (SAME(str(at(recent, j)), id(mat)))
                remove_at(recent, j);
        while (count(recent) >= 12)
            remove_at(recent, count(recent) - 1);
        Json *first = push(recent, string_value(id(mat)));
        if (first) {
            memmove(recent->child + 1, recent->child, (size_t)(count(recent) - 1) * sizeof(Json *));
            recent->child[0] = first;
        }
    } else
        put(state, "material", node(NIL));
    preferences_save();
    set_tool(PAINT_TOOL);
}
static void refresh_painter(void);
void material_set_scope(const char *scope) {
    const char *key = app.variant == PAINT_EDIT ? "adjustScope" : "scope";
    setstr(painter(), key, scope);
    if (app.tool != PAINT_TOOL || app.variant == PAINT_PICK)
        set_tool(PAINT_TOOL);
    refresh_painter();
}
static bool wall_side(const char *slot) {
    return SAME(slot, "left") || SAME(slot, "right") || !strncmp(slot, "left@", 5) ||
           !strncmp(slot, "right@", 6);
}
static bool room_slot(const char *slot) {
    return SAME(slot, "floor") || SAME(slot, "ceiling");
}
static void set_slot(PaintHit *hit, const char *key) {
    snprintf(hit->slot, sizeof hit->slot, "%s", key);
}
bool paint_target(Json *p, Json *level, const Faces *faces, V pos, Json *picked, PaintHit *hit) {
    if (!level || !faces)
        return false;
    *hit = (PaintHit){.owner = picked, .level = level, .at = pos, .room = room_at(faces, pos)};
    const char *group = entity_group(p, picked);
    if (SAME(group, "walls")) {
        if (is(picked, "kind", "divider"))
            return false;
        bool left = cross(vec(picked), sub(pos, pt(picked, "a"))) >= 0;
        hit->room = side_room(faces, picked, left, pos);
        if (is(picked, "kind", "deck-railing"))
            set_slot(hit, "railing");
        else if (is(picked, "kind", "railing"))
            set_slot(hit, "rail");
        else
            face_slot(faces, picked, left, hit->room, hit->slot);
    } else if (SAME(group, "objects")) {
        Json *def = definition(app.lib, picked), *slot = at(get(def, "slots"), 0);
        set_slot(hit, cabinet_type(picked) ? (cabinet(p, picked).top ? "countertop-run" : "door")
                      : slot               ? slot->key
                                           : "body");
        hit->room = room_at(faces, xy(picked));
    } else if (SAME(group, "openings")) {
        Json *w = host(p, picked);
        bool left = w && cross(vec(w), sub(pos, pt(w, "a"))) >= 0;
        if (w)
            hit->room = side_room(faces, w, left, pos);
        const char *key = is(picked, "kind", "door") ? "leaf" : "frame";
        if (w && get(picked, "mulled")) {
            double x =
                dot(sub(pos, pt(w, "a")), unit(vec(w))) - num(picked, "offset") + num(picked, "width") * .5;
            Json *parts = property(picked, "mulled.components");
            key = "frame";
            EACH (parts, i) {
                Json *part = at(parts, i);
                double dx = x - num(part, "x");
                if (dx < 0 || dx > num(part, "width"))
                    continue;
                snprintf(hit->slot, sizeof hit->slot, "c%d:%s", i, is(part, "kind", "door") ? "leaf" : "frame");
                return true;
            }
        }
        set_slot(hit, key);
    } else if (SAME(group, "mepRuns")) {
        set_slot(hit, is(run_info(picked), "family", "duct") ? "duct" : "pipe");
    } else if (SAME(group, "moldingPolylines"))
        set_slot(hit, "molding");
    else if (SAME(group, "countertops")) {
        if (flag(picked, "hole"))
            return false;
        set_slot(hit, "countertop");
    } else if (SAME(group, "backsplashes"))
        set_slot(hit, "backsplash");
    else if (SAME(group, "decks"))
        set_slot(hit, is(picked, "kind", "patio") ? "surface" : "decking");
    else if (SAME(group, "stairs"))
        set_slot(hit, "tread");
    else if (SAME(group, "beams"))
        set_slot(hit, "body");
    else if (SAME(group, "wallRegions"))
        set_slot(hit, "face");
    else if (SAME(group, "dormers"))
        set_slot(hit, "walls");
    else if (SAME(group, "skylights"))
        set_slot(hit, "frame");
    else if (SAME(group, "roofPlanes") || SAME(group, "slabs") || SAME(group, "paved") || SAME(group, "piers"))
        set_slot(hit, "surface");
    else {
        if (SAME(group, "roomTags"))
            hit->room = room_at(faces, pt(picked, "at"));
        if (hit->room < 0)
            return false;
        hit->owner = faces->room[hit->room].tag;
        set_slot(hit, is(painter(), "roomSlot", "ceiling") ? "ceiling" : "floor");
    }
    return *hit->slot != 0;
}
static const char *shown_id(Json *p, PaintHit hit) {
    const char *name = surface_override(p, hit.owner, hit.slot);
    if (!hit.owner && SAME(hit.slot, "ground") && !*name)
        return "ground-grass";
    if (!*name && hit.source)
        return id(hit.source);
    return *name ? name : surface_default(app.lib, p, hit.owner, hit.slot);
}
Json *shown_material(Json *p, PaintHit hit) {
    return catalog_material(p, shown_id(p, hit));
}

static void note_surface(void *ctx, V3 a, V3 b, V3 c, uint32_t rgb) {
    (void)a;
    (void)b;
    (void)c;
    MaterialBook *book = ctx;
    if ((rgb & SURFACE_CODE) && SURFACE_INDEX(rgb) < book->count)
        book->refs[SURFACE_INDEX(rgb)].used = true;
}
/* Only surfaces which actually produced geometry enter the paint index. */
MaterialBook surface_index(Json *p, Json *only_level) {
    MaterialBook book = {0};
    Scene s = {.lib = app.lib,
               .plan = p,
               .triangle = note_surface,
               .glass = note_surface,
               .user = &book,
               .ceilings = true,
               .only_level = only_level ? id(only_level) : NULL,
               .book = &book};
    scene_build(&s);
    return book;
}
static Json *ensure_room(Json *p, Json *l, Faces *f, int i) {
    if (i < 0 || i >= f->n)
        return NULL;
    Room *r = &f->room[i];
    if (!r->tag) {
        r->tag = create(p, "roomTags", id(l));
        setpt(r->tag, "at", r->label);
    }
    return r->tag;
}
static bool write_target(Json *p, Faces *f, PaintHit hit, const char *value) {
    bool erase0 = !value;
    if (!hit.owner && hit.room >= 0 && hit.room < f->n) {
        hit.owner = f->room[hit.room].tag;
        if (!hit.owner && !erase0)
            hit.owner = ensure_room(p, hit.level, f, hit.room);
    }
    if (!hit.owner || !*id(hit.owner) || !*hit.slot)
        return false;
    if (cabinet_type(hit.owner) && (SAME(hit.slot, "countertop-run") || SAME(hit.slot, "backsplash-run")))
        return change_counter_finish(p, hit.owner,
                                     SAME(hit.slot, "countertop-run") ? "countertop" : "backsplash", value);
    if (wall_side(hit.slot)) {
        bool left = *hit.slot == 'l';
        if (!face_slot(f, hit.owner, left, hit.room, hit.slot)) {
            if (erase0 || !ensure_room(p, hit.level, f, hit.room) ||
                !face_slot(f, hit.owner, left, hit.room, hit.slot))
                return false;
        }
    }
    char key[768];
    int n = snprintf(key, sizeof key, "%s:%s", id(hit.owner), hit.slot);
    if (n < 0 || n >= COUNT(key))
        return false;
    Json *m = ensure(p, "materials", OBJECT);
    if (!m)
        return false;
    if (erase0) {
        if (!get(m, key))
            return false;
        unset(m, key);
    } else {
        if (is(m, key, value))
            return false;
        setstr(m, key, value);
    }
    return true;
}
static bool connected(Json *w, Json *wall) {
    V a = pt(w, "a"), b = pt(w, "b"), x = pt(wall, "a"), y = pt(wall, "b");
    return dist(a, x) < .01 || dist(a, y) < .01 || dist(b, x) < .01 || dist(b, y) < .01;
}
static bool same_run(Json *w, Json *t) {
    const char *a = text(w, "kind"), *b = text(t, "kind");
    V u = unit(vec(w));
    return w != t && is(t, "levelId", text(w, "levelId")) && SAME(*a ? a : "wall", *b ? b : "wall") &&
           is(t, "typeId", text(w, "typeId")) && fabs(num(w, "thickness") - num(t, "thickness")) < .01 &&
           fabs(cross(u, unit(vec(t)))) < .001 && fabs(cross(u, sub(pt(t, "a"), pt(w, "a")))) < .5 &&
           fabs(cross(u, sub(pt(t, "b"), pt(w, "a")))) < .5;
}

static int compare_paint(const void *a, const void *b) {
    const PaintHit *x = a, *y = b;
    if (x->level != y->level)
        return (uintptr_t)x->level < (uintptr_t)y->level ? -1 : 1;
    if (x->owner != y->owner)
        return (uintptr_t)x->owner < (uintptr_t)y->owner ? -1 : 1;
    const char *sx = wall_side(x->slot) ? (*x->slot == 'l' ? "left" : "right") : x->slot;
    const char *sy = wall_side(y->slot) ? (*y->slot == 'l' ? "left" : "right") : y->slot;
    int c = strcmp(sx, sy);
    if (c)
        return c;
    if (!x->owner || wall_side(x->slot))
        return (x->room > y->room) - (x->room < y->room);
    return 0;
}
static void add_paint(Json *p, PaintSet *set, PaintHit hit) {
    if (!hit.level || !*hit.slot || (!hit.owner && hit.room < 0 && !SAME(hit.slot, "ground")))
        return;
    if (set->n >= 131072) {
        set->limited = true;
        return;
    }
    if (set->n == set->capacity) {
        set->capacity = set->capacity ? 2 * set->capacity : 8;
        set->items = resize(set->items, (size_t)set->capacity * sizeof(*set->items));
    }
    if (!hit.source)
        hit.source = shown_material(p, hit);
    set->items[set->n++] = hit;
}
static void distinct_paint(PaintSet *set) {
    if (set->n < 2)
        return;
    qsort(set->items, (size_t)set->n, sizeof(*set->items), compare_paint);
    int n = 1;
    for (int i = 1; i < set->n; i++) {
        PaintHit *last = set->items + n - 1, *item = set->items + i;
        if (compare_paint(last, item))
            set->items[n++] = *item;
        else if (!last->source && item->source)
            last->source = item->source;
    }
    set->n = n;
}
static void continued(Json *p, Faces *faces, PaintHit hit, const char *before, PaintSet *set) {
    Json *walls = get(p, "walls"), *w = hit.owner;
    Json **list = resize(NULL, ((size_t)count(walls) + 1) * sizeof *list);
    int n = 1;
    list[0] = w;
    unsigned char *state = resize(NULL, (size_t)count(walls));
    EACH (walls, i)
        state[i] = (unsigned char)same_run(w, at(walls, i));
    for (int k = 0; k < n; k++)
        EACH (walls, i) {
            Json *t = at(walls, i);
            if (!state[i] || !connected(t, list[k]))
                continue;
            state[i] = 0;
            list[n++] = t;
            bool left = (dot(vec(w), vec(t)) >= 0) == (*hit.slot == 'l');
            PaintHit other = {.owner = t, .level = hit.level, .room = hit.room};
            bool adjacent0 = false, found = false;
            for (int j = 0; j < faces->edges; j++)
                if (faces->edge[j].wall == t) {
                    Stretch e = faces->edge[j];
                    found = true;
                    if ((left ? e.left : e.right) == hit.room) {
                        adjacent0 = true;
                        break;
                    }
                }
            if (!adjacent0 && (found || hit.room != -1))
                continue;
            face_slot(faces, t, left, hit.room, other.slot);
            if (SAME(shown_id(p, other), before))
                add_paint(p, set, other);
        }
    free(list);
    free(state);
}
static bool belongs_to(const Faces *f, FinishRef *ref, int room) {
    if (room < 0)
        return false;
    if (ref->room >= 0)
        return ref->room == room;
    Json *owner = ref->owner;
    if (get(owner, "wallId")) {
        for (int i = 0; i < f->edges; i++) {
            Stretch e = f->edge[i];
            if (!is(owner, "wallId", id(e.wall)))
                continue;
            V point0 = along(e.wall, num(owner, "offset"));
            if (dist(point0, closest(point0, e.a, e.b)) < .01 && (e.left == room || e.right == room))
                return true;
        }
        return false;
    }
    if (get(owner, "x"))
        return room_at(f, xy(owner)) == room;
    return false;
}

/* Capture the original finish on every target before changing anything. This
   lets a single paint stroke tint brick, wood and solid surfaces independently. */
static PaintSet collect_paint(Json *p, PaintHit hit, const char *scope, bool match, const char *before,
                              MaterialBook *index) {
    PaintSet out = {0};
    bool whole = SAME(scope, "plan"), floor0 = SAME(scope, "floor"), room0 = SAME(scope, "room"),
         object = SAME(scope, "object"), face = wall_side(hit.slot);
    if (hit.level && *hit.slot) {
        add_paint(p, &out, hit);
        if (!hit.owner && SAME(hit.slot, "ground"))
            return out;
    }
    if (!whole && !floor0 && !room0 && !object && !face)
        return out;
    bool need = whole || floor0 || object || (room0 && hit.room >= 0);
    MaterialBook own = {0};
    if (need && !index) {
        own = surface_index(p, whole ? NULL : hit.level);
        index = &own;
    }
    if (need && index && index->limited)
        out.limited = true;
    Json *levels = get(p, "levels");
    EACH (levels, k) {
        Json *l = at(levels, k);
        if (out.limited || (!whole && l != hit.level))
            continue;
        Faces faces = detect(p, id(l));
        if (faces.limited)
            out.limited = true;
        if (face && !whole && !floor0 && !room0) {
            continued(p, &faces, hit, before, &out);
            if (object) {
                bool left = *hit.slot != 'l';
                PaintHit opposite = hit;
                opposite.source = NULL;
                opposite.room = side_room(&faces, hit.owner, left, hit.at);
                face_slot(&faces, hit.owner, left, opposite.room, opposite.slot);
                if (!match || SAME(shown_id(p, opposite), before))
                    add_paint(p, &out, opposite);
            }
        }
        for (int i = 0; need && i < index->count; i++) {
            FinishRef *ref = index->refs + i;
            if (!ref->used || ref->level != l)
                continue;
            PaintHit candidate = {.owner = ref->owner,
                                  .level = l,
                                  .room = ref->room,
                                  .molding = ref->molding,
                                  .source = ref->map >= 0 ? index->maps[ref->map].def : NULL};
            set_slot(&candidate, ref->slot);
            bool side = wall_side(ref->slot);
            bool same = SAME(before, candidate.source ? id(candidate.source) : shown_id(p, candidate));
            if (whole || floor0) {
                if (!same)
                    continue;
            } else if (room0) {
                if (!match && face) {
                    if (!side)
                        continue;
                } else if (!match && room_slot(hit.slot)) {
                    if (!SAME(hit.slot, candidate.slot))
                        continue;
                } else if (!same)
                    continue;
            } else if (ref->owner != hit.owner || (!hit.owner && ref->room != hit.room) || (match && !same) ||
                       (face && side))
                continue;
            if (side && !shared_side(&faces, candidate.owner, *candidate.slot == 'l'))
                candidate.room =
                    side_room(&faces, candidate.owner, *candidate.slot == 'l', pt(candidate.owner, "a"));
            if (room0 && (side ? candidate.room != hit.room : !belongs_to(&faces, ref, hit.room)))
                continue;
            add_paint(p, &out, candidate);
        }
        free_faces(&faces);
    }
    if (whole && SAME(before, text(get(p, "materials"), "ground")[0] ? text(get(p, "materials"), "ground")
                                                                     : "ground-grass")) {
        PaintHit ground = {.level = site_floor(p), .room = -1};
        set_slot(&ground, "ground");
        add_paint(p, &out, ground);
    }
    free_material_book(&own);
    distinct_paint(&out);
    return out;
}

static bool apply_ground(Json *p, const char *value) {
    Json *m = ensure(p, "materials", OBJECT);
    if (!m || (value ? is(m, "ground", value) : get(m, "ground") == NULL))
        return false;
    if (value)
        setstr(m, "ground", value);
    else
        unset(m, "ground");
    return true;
}
static int apply_paint(Json *p, PaintSet *set, Json *paint, bool blend, const char *replace) {
    if (set->limited)
        return -1;
    if (paint && !catalog_install(p, paint))
        return -1;
    bool tint = blend && paint && !*text(paint, "texture");
    Json *blends = tint ? node(OBJECT) : NULL;
    for (int i = 0; i < set->n && tint; i++) {
        Json *base = set->items[i].source;
        if (!*text(base, "texture") || get(blends, id(base)))
            continue;
        Json *mixed = blend_material(p, base, paint);
        if (!mixed) {
            drop(blends);
            return -1;
        }
        setstr(blends, id(base), id(mixed));
    }
    int total = 0;
    Json *level = NULL;
    Faces faces = {0};
    for (int i = 0; i < set->n; i++) {
        PaintHit hit = set->items[i];
        if (level != hit.level) {
            free_faces(&faces);
            level = hit.level;
            faces = detect(p, id(level));
        }
        const char *value = paint ? id(paint) : NULL;
        if (get(blends, id(hit.source)))
            value = text(blends, id(hit.source));
        if (!hit.owner && SAME(hit.slot, "ground"))
            total += apply_ground(p, value);
        else
            total += write_target(p, &faces, hit, value);
    }
    free_faces(&faces);
    if (replace && *replace) {
        const char *value = paint ? id(paint) : NULL;
        if (get(blends, replace))
            value = text(blends, replace);
        Json *m = get(p, "materials");
        for (int i = count(m) - 1; i >= 0; i--) {
            Json *entry = at(m, i);
            if (!SAME(str(entry), replace) || (value && SAME(value, replace)))
                continue;
            if (value)
                setstr(m, entry->key, value);
            else
                remove_at(m, i);
            total++;
        }
    }
    drop(blends);
    return total;
}
int paint_apply(Json *p, PaintHit hit, const char *scope, bool match, Json *material0, bool blend) {
    if (!hit.level || !*hit.slot)
        return 0;
    Json *prior = string_value(shown_id(p, hit));
    PaintSet set = collect_paint(p, hit, scope, match, str(prior), NULL);
    bool replace = SAME(scope, "plan") && !SAME(hit.slot, "ground");
    int n = apply_paint(p, &set, material0, blend, replace ? str(prior) : NULL);
    free(set.items);
    drop(prior);
    return n;
}
int replace_material(Json *p, const char *from, Json *to) {
    if (!from || !*from || (to && SAME(from, id(to))))
        return 0;
    Json *prior = string_value(from);
    PaintSet set = collect_paint(p, (PaintHit){0}, "plan", true, str(prior), NULL);
    int n = apply_paint(p, &set, to, false, str(prior));
    free(set.items);
    drop(prior);
    return n;
}

// Resolve all selected finishes before writing. A large merge builds the model once.
int merge_finishes(Json *p, Json *sources, Json *keep) {
    if (!keep || !count(sources))
        return 0;
    MaterialBook book = surface_index(p, NULL);
    PaintSet all = {.limited = book.limited};
    bool *move = resize(NULL, ((size_t)book.n + 1) * sizeof(bool));
    for (int i = 0; i < book.n; i++)
        move[i] = get(sources, id(book.maps[i].def)) != NULL;
    for (int i = 0; i < book.count; i++) {
        FinishRef *r = book.refs + i;
        if (!r->used || r->map < 0 || !move[r->map])
            continue;
        PaintHit hit = {.owner = r->owner,
                        .level = r->level,
                        .room = r->room,
                        .molding = r->molding,
                        .source = book.maps[r->map].def};
        set_slot(&hit, r->slot);
        add_paint(p, &all, hit);
    }
    free(move);
    free_material_book(&book);
    Json *paints = get(p, "materials");
    if (!*text(paints, "ground") && get(sources, "ground-grass")) {
        PaintHit hit = {.level = site_floor(p), .room = -1};
        set_slot(&hit, "ground");
        add_paint(p, &all, hit);
    }
    distinct_paint(&all);
    int n = apply_paint(p, &all, keep, false, NULL);
    free(all.items);
    if (n < 0)
        return -1;
    EACH (paints, i) {
        Json *item = at(paints, i);
        if (*str(item) && get(sources, str(item))) {
            setstr(paints, item->key, id(keep));
            n++;
        }
    }
    return n;
}

bool paint_contains(const PaintSet *set, const PaintHit *hit) {
    return set->n && bsearch(hit, set->items, (size_t)set->n, sizeof(*set->items), compare_paint);
}
int paint_outside(Json *p, PaintHit hit, const char *scope) {
    if (!*scope || SAME(scope, "plan"))
        return 0;
    const char *before = shown_id(p, hit);
    MaterialBook book = surface_index(p, NULL);
    PaintSet local = collect_paint(p, hit, scope, true, before, &book);
    PaintSet all = collect_paint(p, (PaintHit){0}, "plan", true, before, &book);
    int outside = 0, shown_overrides = 0;
    Json *overrides = get(p, "materials");
    for (int i = 0; i < all.n; i++) {
        PaintHit *q = all.items + i;
        if (!paint_contains(&local, q))
            outside++;
        char key[768];
        if (!q->owner && SAME(q->slot, "ground"))
            strcpy(key, "ground");
        else if (q->owner)
            snprintf(key, sizeof key, "%s:%s", id(q->owner), q->slot);
        else
            continue;
        if (is(overrides, key, before))
            shown_overrides++;
    }
    EACH (overrides, i)
        if (SAME(str(at(overrides, i)), before) && --shown_overrides < 0)
            outside++;
    if (local.limited || all.limited || book.limited)
        outside = -1;
    free(local.items);
    free(all.items);
    free_material_book(&book);
    return outside;
}
static void next_copy_name(char out[4096], Json *p, Json *material) {
    wchar_t base[1024];
    wide_label(base, COUNT(base) - 12, text(material, "name"));
    int n = (int)wcslen(base);
    base[n++] = L' ';
    base[n] = 0;
    Json *sources[] = {get(p, "customMaterials"), get(app.catalog, "customMaterials"),
                       get(app.lib.data, "materials")};
    int limit = 3;
    for (int i = 0; i < COUNT(sources); i++)
        limit += count(sources[i]);
    bool *taken = calloc((size_t)limit, sizeof *taken);
    for (int i = 0; taken && i < COUNT(sources); i++)
        EACH (sources[i], j) {
            wchar_t value[1024];
            wide(value, COUNT(value), text(at(sources[i], j), "name"));
            if ((int)wcslen(value) <= n || CompareStringOrdinal(base, n, value, n, TRUE) != CSTR_EQUAL ||
                value[n] < L'1' || value[n] > L'9')
                continue;
            wchar_t *end;
            long k = wcstol(value + n, &end, 10);
            if (!*end && k >= 2 && k < limit)
                taken[k] = true;
        }
    int next = 2;
    while (taken && next < limit && taken[next])
        next++;
    free(taken);
    swprintf(base + n, COUNT(base) - n, L"%d", next);
    if (!WideCharToMultiByte(CP_UTF8, 0, base, -1, out, 4096, NULL, NULL))
        strcpy(out, "Custom Material");
}
static void copy_fields(HWND h, Json *changes, void *context) {
    (void)context;
    enable_inspector_field(h, "name", !is(changes, "action", "source"));
}
static Json *adjusted_copy(Json *p, PaintHit hit, Json *material, const char *scope) {
    int n = paint_outside(p, hit, scope);
    if (n < 0) {
        notice(L"This plan has too many surfaces to check where this material is used.");
        return NULL;
    }
    if (!n)
        return material_draft(material, true);
    Json *opts = node(OBJECT);
    char count0[120], name[4096];
    snprintf(count0, sizeof count0, "%d other surface%s", n, n == 1 ? "" : "s");
    next_copy_name(name, p, material);
    setstr(opts, "name", name);
    const Setting fields[] = {
        {L"Material", "_name", L"Material in use", READ_FIELD, 0, 0, 0, text(material, "name")},
        {L"Material", "_uses", L"Outside this selection", READ_FIELD, 0, 0, 0, count0},
        {L"Material", "action", L"Apply changes to", CHOICE, 0, 0, 0,
         "copy=Copy for these surfaces|source=Original throughout plan"},
        {L"Material", "name", L"Copy name", LABEL}};
    Inspector ui = {L"Create Copy of Material", opts, fields, COUNT(fields)};
    ui.on_edit = copy_fields;
    Json *draft = NULL;
    if (inspect_settings(&ui)) {
        bool all = is(opts, "action", "source");
        draft = material_draft(material, all);
        if (!all)
            setstr(draft, "name", *trim_field(opts, "name") ? text(opts, "name") : name);
    }
    drop(opts);
    return draft;
}
bool paint_hit(PaintHit hit) {
    Json *p = plan(), *state = painter(), *current = shown_material(p, hit);
    if (app.variant == PAINT_PICK || (app.variant != PAINT_EDIT && keydown(VK_MENU))) {
        if (current)
            paint_activate(current);
        else
            notice(L"Select a surface with a material to sample.");
        return true;
    }
    if (app.variant == PAINT_EDIT) {
        if (!current) {
            notice(L"That surface has no editable material.");
            return true;
        }
        const char *scope = text(state, "adjustScope");
        Json *draft = adjusted_copy(p, hit, current, scope);
        if (!draft)
            return true;
        bool all = SAME(id(draft), id(current));
        if (define_material(draft)) {
            Json *saved = save_material(p, draft);
            if (!saved)
                notice(L"The plan material limit has been reached.");
            else if (all)
                changed(true);
            else
                changed(paint_apply(p, hit, scope, true, saved, false) > 0);
        }
        drop(draft);
        return true;
    }
    int n = paint_apply(p, hit, text(state, "scope"), option(state, "match", true), paint_current(),
                        flag(state, "blend"));
    if (n)
        changed(n > 0);
    return true;
}
bool paint_at(V pos, PaintHit *hit) {
    Json *p = plan(), *picked = pick(pos);
    const char *group = entity_group(p, picked);
    if (picked && !SAME(group, "walls") && !SAME(group, "roomTags") &&
        paint_target(p, floor_data(), &app.faces, pos, picked, hit) && hit->owner == picked)
        return true;
    Json *walls = get(p, "walls"), *best = NULL;
    double reach = 10 / fmax(tool_zoom(), .02);
    EACH (walls, i) {
        Json *w = at(walls, i);
        if (!here(w) || is(w, "kind", "divider") || is(w, "kind", "invisible") ||
            !object_visible(p, w, "walls", false) || item_locked(w))
            continue;
        V a = pt(w, "a"), axis = vec(w);
        double d = dot(sub(pos, a), axis);
        if (d <= 0 || d >= dot(axis, axis))
            continue;
        double gap = dist(pos, closest(pos, a, pt(w, "b"))) - num(w, "thickness") / 2;
        if (gap <= reach) {
            reach = gap;
            best = w;
        }
    }
    return paint_target(p, floor_data(), &app.faces, pos, best, hit);
}

static struct {
    Json *p;
    uint64_t revision;
    MaterialBook book;
    bool indexed, pending, ready, pick0, match;
    char scope[24];
    PaintHit hit;
    PaintSet set;
    V pixel, pos;
    int view;
    char label[512];
} paint_hover;
void clear_paint_hover(void) {
    if (paint_hover.pending && app.main)
        KillTimer(app.main, 9);
    free_material_book(&paint_hover.book);
    free(paint_hover.set.items);
    memset(&paint_hover, 0, sizeof paint_hover);
}
static void describe_paint(PaintHit hit) {
    Json *current = shown_material(plan(), hit), *color0 = paint_current();
    const char *name = current ? text(current, "name") : "Default finish";
    bool pick0 = app.variant == PAINT_PICK || (keydown(VK_MENU) && app.variant != PAINT_EDIT);
    char count0[48] = "";
    if (paint_hover.set.n > 1)
        snprintf(count0, sizeof count0, "  (%d surfaces)", paint_hover.set.n);
    format_utf8(paint_hover.label, sizeof paint_hover.label, "%.185s  %s%.185s%s", name,
                pick0                       ? "(pick up)"
                : app.variant == PAINT_EDIT ? "(edit)"
                                            : "->  ",
                pick0 || app.variant == PAINT_EDIT ? ""
                : color0                           ? text(color0, "name")
                                                   : "Default finish",
                count0);
}
static void CALLBACK paint_readout(HWND h, UINT message, UINT_PTR timer, DWORD time0) {
    (void)message;
    (void)time0;
    if (h)
        KillTimer(h, timer);
    paint_hover.pending = false;
    if (app.drag || app.tool != PAINT_TOOL || app.view != paint_hover.view || app.view == PLAN_VIEW)
        return;
    PaintHit hit = {0};
    paint_hover.label[0] = 0;
    if (view_surface((int)paint_hover.pixel.x, (int)paint_hover.pixel.y, &hit))
        describe_paint(hit);
    status();
}
const PaintSet *paint_preview(void) {
    if (app.tool != PAINT_TOOL || app.view != paint_hover.view || app.drag || app.printing ||
        !paint_hover.ready || paint_hover.p != plan() || app.doc.revision != paint_hover.revision)
        return NULL;
    return &paint_hover.set;
}
const char *paint_readout_text(void) {
    return paint_preview() ? paint_hover.label : "";
}
void paint_motion(V pos, V pixel) {
    if (app.tool != PAINT_TOOL || app.drag || app.printing)
        return;
    if (app.view != paint_hover.view || paint_hover.p != plan() || paint_hover.revision != app.doc.revision) {
        clear_paint_hover();
        paint_hover.view = app.view;
        paint_hover.p = plan();
        paint_hover.revision = app.doc.revision;
    }
    paint_hover.pos = pos;
    paint_hover.pixel = pixel;
    if (app.view != PLAN_VIEW) {
        paint_hover.ready = true;
        if (!paint_hover.pending) {
            if (app.main && SetTimer(app.main, 9, 90, paint_readout))
                paint_hover.pending = true;
            else
                paint_readout(NULL, 0, 0, 0);
        }
        return;
    }
    PaintHit hit = {0};
    Json *p = plan(), *state = painter();
    if (!paint_at(pos, &hit)) {
        paint_hover.ready = false;
        return;
    }
    const char *scope = text(state, app.variant == PAINT_EDIT ? "adjustScope" : "scope");
    if (!*scope)
        scope = app.variant == PAINT_EDIT ? "plan" : "component";
    bool pick0 = app.variant == PAINT_PICK || (keydown(VK_MENU) && app.variant != PAINT_EDIT);
    bool match = app.variant == PAINT_EDIT || option(state, "match", true);
    if (!paint_hover.ready || paint_hover.pick0 != pick0 || paint_hover.match != match ||
        !SAME(scope, paint_hover.scope) || compare_paint(&hit, &paint_hover.hit) ||
        (SAME(scope, "object") && wall_side(hit.slot) &&
         side_room(&app.faces, hit.owner, *hit.slot != 'l', hit.at) !=
             side_room(&app.faces, hit.owner, *hit.slot != 'l', paint_hover.hit.at))) {
        if (!pick0 && !SAME(scope, "component") && !paint_hover.indexed) {
            paint_hover.book = surface_index(p, NULL);
            paint_hover.indexed = true;
        }
        free(paint_hover.set.items);
        paint_hover.set = (PaintSet){0};
        if (pick0)
            add_paint(p, &paint_hover.set, hit);
        else
            paint_hover.set = collect_paint(p, hit, scope, match, shown_id(p, hit),
                                            paint_hover.indexed ? &paint_hover.book : NULL);
        paint_hover.hit = hit;
        paint_hover.pick0 = pick0;
        paint_hover.match = match;
        snprintf(paint_hover.scope, sizeof paint_hover.scope, "%s", scope);
    }
    paint_hover.ready = true;
    describe_paint(hit);
}

static void refresh_painter(void) {
    preferences_save();
    if (paint_preview())
        paint_motion(paint_hover.pos, paint_hover.pixel);
    update_ui();
    redraw();
}
bool paint_click(V pos) {
    if (app.tool != PAINT_TOOL)
        return false;
    PaintHit hit;
    if (paint_at(pos, &hit))
        paint_hit(hit);
    return true;
}
bool painter_command(int cmd) {
    if (cmd == PAINT_PICK || cmd == PAINT_EDIT) {
        start_variant(PAINT_TOOL, cmd, NULL);
        return true;
    }
    if (cmd == MAT_RESTORE) {
        Json *material = NULL;
        if (!paint_current()) {
            Json *recent = get(painter(), "recent");
            EACH (recent, i) {
                material = catalog_material(plan(), str(at(recent, i)));
                if (material)
                    break;
            }
            if (!material)
                material = catalog_material(plan(), "paint-white");
        }
        paint_activate(material);
        return true;
    }
    if (cmd >= MAT_COMPONENT && cmd <= MAT_WHOLE) {
        static const char *const scope[] = {"component", "object", "room", "floor", "plan"};
        material_set_scope(scope[cmd - MAT_COMPONENT]);
        return true;
    }
    if (cmd == MAT_MATCH || cmd == MAT_BLEND) {
        const char *key = cmd == MAT_MATCH ? "match" : "blend";
        Json *state = painter();
        setbool(state, key, !option(state, key, cmd == MAT_MATCH));
        refresh_painter();
        return true;
    }
    if (cmd == MAT_OPTIONS) {
        Json *state = painter();
        const Setting fields[] = {
            {L"Painter", "scope", L"Paint scope", CHOICE, 0, 0, 0, SCOPES},
            {L"Painter", "match", L"Match the clicked material", CHECK_BOX, 1},
            {L"Painter", "roomSlot", L"Inside a room", CHOICE, 0, 0, 0, "floor=Floor|ceiling=Ceiling"},
            {L"Painter", "blend", L"Blend colors with textures", CHECK_BOX},
            {L"Painter", "adjustScope", L"Adjust definition in", CHOICE, 0, 0, 0,
             "plan=Plan|floor=Floor|room=Room|object=Object|component=Component"}};
        Inspector ui = {L"Material Painter", state, fields, COUNT(fields)};
        if (inspect_settings(&ui))
            refresh_painter();
        return true;
    }
    return false;
}
