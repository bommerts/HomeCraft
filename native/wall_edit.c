#include "desktop.h"

/* Resolve contacts against the original walls. No document mutation is
   allowed until every affected segment and its hosted openings have fit. */
typedef struct {
    Json *wall;
    V was[2], requested[2], to[2], anchors[2];
    bool moving, held[2], followed[2];
    int first_cut, after_cut;
} SegmentEdit;
typedef struct {
    Bounds box;
    int start, end, left, right;
} SearchBox;
typedef struct {
    SegmentEdit *segment;
    int end;
} Contact;
typedef struct {
    Json *p;
    SegmentEdit *segments;
    SegmentEdit **order;
    int n;
    SearchBox *tree;
    int nodes;
    Contact *hits;
    int count;
    Transform motion;
    bool stretch, merge, selection;
} WallEdit;
static int by_center(const SegmentEdit *a, const SegmentEdit *b, bool vertical) {
    V p = add(a->was[0], a->was[1]), q = add(b->was[0], b->was[1]);
    double delta = vertical ? p.y - q.y : p.x - q.x;
    return (delta > 0) - (delta < 0);
}
static int center_x(const void *a, const void *b) {
    return by_center(*(SegmentEdit *const *)a, *(SegmentEdit *const *)b, false);
}
static int center_y(const void *a, const void *b) {
    return by_center(*(SegmentEdit *const *)a, *(SegmentEdit *const *)b, true);
}
static int make_tree(WallEdit *edit, int begin, int end) {
    int r = edit->nodes++;
    SearchBox *b = edit->tree + r;
    *b = (SearchBox){.start = begin, .end = end};
    for (int i = begin; i < end; i++) {
        include(&b->box, edit->order[i]->was[0]);
        include(&b->box, edit->order[i]->was[1]);
    }
    if (end - begin > 8) {
        V size = sub(b->box.hi, b->box.lo);
        qsort(edit->order + begin, (size_t)(end - begin), sizeof *edit->order,
              size.x >= size.y ? center_x : center_y);
        int mid = begin + (end - begin) / 2;
        b->left = make_tree(edit, begin, mid);
        b->right = make_tree(edit, mid, end);
    }
    return r;
}
static void find_contacts(WallEdit *edit, int root, SegmentEdit *owner, V at0) {
    SearchBox *b = edit->tree + root;
    V a = b->box.lo, z = b->box.hi;
    if (at0.x < a.x - .5 || at0.y < a.y - .5 || at0.x > z.x + .5 || at0.y > z.y + .5)
        return;
    if (b->left) {
        find_contacts(edit, b->left, owner, at0);
        find_contacts(edit, b->right, owner, at0);
    } else
        for (int i = b->start; i < b->end; i++) {
            SegmentEdit *o = edit->order[i];
            if (!o->wall || owner == o || !is(o->wall, "levelId", text(owner->wall, "levelId")))
                continue;
            int end = dist(at0, o->was[0]) < .5 ? 0 : dist(at0, o->was[1]) < .5 ? 1 : -1;
            if (end >= 0 || dist(at0, closest(at0, o->was[0], o->was[1])) < .5)
                edit->hits[edit->count++] = (Contact){o, end};
        }
}
static int pointer_order(const void *a, const void *b) {
    uintptr_t x = (uintptr_t)*(Json *const *)a, y = (uintptr_t)*(Json *const *)b;
    return (x > y) - (x < y);
}
static V precise_point(V q) {
    return v(round(q.x * 1000) / 1000, round(q.y * 1000) / 1000);
}
static bool set_target(SegmentEdit *segment, int end, V to) {
    if (segment->followed[end] && dist(segment->to[end], to) > .01)
        return false;
    segment->to[end] = to;
    segment->followed[end] = true;
    return true;
}

static V line_direction(const V ends[2]) {
    return unit(sub(ends[1], ends[0]));
}
static bool place_corner(WallEdit *edit, SegmentEdit *own, int end, bool slack) {
    V from = own->was[end], q = own->requested[end], u = line_direction(own->requested),
      old = line_direction(own->was);
    edit->count = 0;
    find_contacts(edit, 0, own, from);
    bool held = edit->stretch || edit->motion.reflect || get(own->wall, "curve") != NULL;
    for (int i = 0; i < edit->count; i++) {
        Contact c = edit->hits[i];
        SegmentEdit *o = c.segment;
        if ((c.end >= 0 && get(o->wall, "curve")) ||
            (o->moving &&
             (c.end < 0 || fabs(cross(line_direction(o->was), old)) > .009 || edit->motion.angle != 0)))
            held = true;
    }
    if (!held) {
        bool found = false, conflict = false;
        V chosen = {0};
        double normal = fabs(cross(u, sub(from, q)));
        for (int i = 0; i < edit->count; i++) {
            Contact c = edit->hits[i];
            SegmentEdit *o = c.segment;
            if (o->moving)
                continue;
            V d = line_direction(o->was);
            if (c.end == 0)
                d = mul(d, -1);
            double det = cross(d, u);
            if (fabs(det) < .0871557 || fabs(cross(d, old)) < .0871557)
                continue;
            V pivot0 = o->was[c.end == 0 ? 1 : 0];
            double s = cross(sub(q, pivot0), u) / det;
            V candidate = add(pivot0, mul(d, s));
            if (slack && dist(candidate, from) > 4 * normal + .01)
                continue;
            if (c.end < 0) {
                if (s < -.001 || s > dist(o->was[0], o->was[1]) + .001)
                    return false;
            } else if (s < 1)
                return false;
            if (!found)
                chosen = candidate;
            else if (dist(chosen, candidate) > .01)
                conflict = true;
            found = true;
        }
        if (found && !conflict) {
            q = precise_point(chosen);
            own->held[end] = dist(q, own->requested[end]) > .001;
        }
    }
    own->to[end] = q;
    for (int i = 0; i < edit->count; i++) {
        Contact c = edit->hits[i];
        if (!c.segment->moving && c.end >= 0 && !set_target(c.segment, c.end, q))
            return false;
    }
    return true;
}

static bool place_branch(WallEdit *edit, SegmentEdit *branch, int end, bool slack) {
    if (branch->followed[end])
        return true;
    V from = branch->was[end], pivot0 = branch->was[1 - end], d = unit(sub(from, pivot0));
    edit->count = 0;
    find_contacts(edit, 0, branch, from);
    for (int i = 0; i < edit->count; i++) {
        Contact c = edit->hits[i];
        SegmentEdit *o = c.segment;
        if (c.end >= 0 || (!o->moving && !o->followed[0] && !o->followed[1]))
            continue;
        V u = line_direction(o->to);
        double den = cross(d, u);
        if (fabs(den) < .0871557 || fabs(cross(d, line_direction(o->was))) < .0871557)
            continue;
        double run = cross(sub(o->to[0], pivot0), u) / den;
        V x = add(pivot0, mul(d, run));
        double pos = dot(sub(x, o->to[0]), u);
        if (pos < -.5 || pos > dist(o->to[0], o->to[1]) + .5)
            continue;
        if (slack && dist(x, from) > 4 * fabs(cross(u, sub(o->to[0], from))) + .01)
            x = add(o->to[0], mul(sub(o->to[1], o->to[0]),
                                  dist(o->was[0], from) / fmax(.001, dist(o->was[0], o->was[1]))));
        else if (run < 1)
            return false;
        if (!set_target(branch, end, precise_point(x)))
            return false;
    }
    return true;
}
static bool resolve_joints(WallEdit *edit, bool slack) {
    for (int i = 0; i < edit->n; i++) {
        SegmentEdit *s = edit->segments + i;
        for (int k = 0; k < 2; k++) {
            s->to[k] = s->requested[k];
            s->held[k] = s->followed[k] = false;
            s->anchors[k] = s->moving && !edit->stretch ? s->requested[k] : s->was[k];
        }
    }
    for (int i = 0; i < edit->n; i++) {
        SegmentEdit *s = edit->segments + i;
        if (!s->moving)
            continue;
        if (!place_corner(edit, s, 0, slack) || !place_corner(edit, s, 1, slack))
            return false;
        if (dot(sub(s->to[1], s->to[0]), line_direction(s->requested)) < 1 - 1e-6)
            return false;
        if (s->held[0] && s->held[1] && !edit->motion.angle) {
            V n = perp(line_direction(s->was));
            V delta = mul(n, dot(n, edit->motion.delta));
            for (int k = 0; k < 2; k++)
                s->anchors[k] = add(s->was[k], delta);
        }
    }
    for (int i = 0; i < edit->n; i++) {
        SegmentEdit *s = edit->segments + i;
        if (s->moving)
            continue;
        if (!place_branch(edit, s, 0, slack) || !place_branch(edit, s, 1, slack))
            return false;
        if ((s->followed[0] || s->followed[1]) && dist(s->to[0], s->to[1]) < 1 - 1e-6)
            return false;
    }
    return true;
}
static int by_identifier(const void *a, const void *b) {
    return strcmp(id((*(SegmentEdit *const *)a)->wall), id((*(SegmentEdit *const *)b)->wall));
}
static SegmentEdit *host_edit(SegmentEdit **by_id, int n, const char *key) {
    int lo = 0, hi = n;
    while (lo < hi) {
        int mid = lo + (hi - lo) / 2;
        int cmp = strcmp(key, id(by_id[mid]->wall));
        if (!cmp)
            return by_id[mid];
        if (cmp < 0)
            hi = mid;
        else
            lo = mid + 1;
    }
    return NULL;
}
static bool affected(const SegmentEdit *s) {
    return s && (s->moving || s->followed[0] || s->followed[1]);
}
static double station(SegmentEdit *s, double pos) {
    if (dist(s->anchors[0], s->to[0]) < 1e-8 && dist(s->anchors[1], s->to[1]) < 1e-8)
        return pos;
    V at0 = add(s->anchors[0], mul(line_direction(s->anchors), pos));
    return round(1000 * dot(sub(at0, s->to[0]), line_direction(s->to))) / 1000;
}
static bool openings_fit(WallEdit *edit, SegmentEdit **by_id, bool apply) {
    Json *ops = get(edit->p, "openings");
    EACH (ops, i) {
        Json *o = at(ops, i);
        SegmentEdit *s = host_edit(by_id, edit->n, text(o, "wallId"));
        if (!affected(s))
            continue;
        double pos = station(s, num(o, "offset")), r = num(o, "width") * .5;
        if (pos < r - .01 || pos + r > dist(s->to[0], s->to[1]) + .01)
            return false;
        if (apply && fabs(num(o, "offset") - pos) > 1e-8)
            setnum(o, "offset", pos);
    }
    return true;
}
static void shift_stops(WallEdit *edit, SegmentEdit **by_id) {
    Json *regions = get(edit->p, "wallRegions");
    EACH (regions, i) {
        Json *r = at(regions, i);
        SegmentEdit *s = host_edit(by_id, edit->n, text(r, "wallId"));
        if (!affected(s))
            continue;
        if (!flag(r, "full") || get(r, "from"))
            setnum(r, "s0", station(s, num(r, "s0")));
        if (!flag(r, "full") || get(r, "to"))
            setnum(r, "s1", station(s, num(r, "s1")));
    }
    Json *dims = get(edit->p, "dimensions");
    EACH (dims, i) {
        Json *anchors = get(at(dims, i), "anchors");
        EACH (anchors, j) {
            Json *a = at(anchors, j);
            if (!is(a, "k", "wpt"))
                continue;
            SegmentEdit *s = host_edit(by_id, edit->n, text(a, "w"));
            if (affected(s))
                setnum(a, "s", station(s, num(a, "s")));
        }
    }
}

static void merge_ends(WallEdit *edit, bool paste) {
    if (!edit->merge || !option(settings(edit->p), "autoMergeCollinearWalls", true))
        return;
    for (int i = 0; i < edit->n; i++) {
        SegmentEdit *s = edit->segments + i;
        if (!s->moving || get(s->wall, "curve"))
            continue;
        for (int end = 0; end < 2; end++) {
            if (!paste && dist(s->was[end], s->to[end]) < .001)
                continue;
            edit->count = 0;
            find_contacts(edit, 0, s, s->to[end]);
            for (int k = 0; k < edit->count; k++) {
                Contact c = edit->hits[k];
                if (!c.segment->wall || affected(c.segment) || c.end < 0)
                    continue;
                if (join_wall(edit->p, s->wall, c.segment->wall)) {
                    c.segment->wall = NULL;
                    break;
                }
            }
        }
    }
}
/* A partition can slide along a wall that was split at its joint.
   A rectangular finish stays at its world position even when the
   wall segment under it changes. */
static Json *next_segment(Json *p, Json *w, int end, bool *forward) {
    Json *result = NULL, *walls = get(p, "walls");
    V joint = pt(w, end ? "b" : "a"), u = mul(unit(vec(w)), end ? 1 : -1);
    EACH (walls, i) {
        Json *o = at(walls, i);
        if (w == o || get(o, "curve") || !is(o, "levelId", text(w, "levelId")) ||
            fabs(num(o, "thickness") - num(w, "thickness")) > .01 || !carries_region(o))
            continue;
        bool first = dist(pt(o, "a"), joint) < .5;
        if (!first && dist(pt(o, "b"), joint) >= .5)
            continue;
        V dir = sub(pt(o, first ? "b" : "a"), joint);
        if (length(dir) < .01 || dot(u, unit(dir)) <= .99999)
            continue;
        if (result)
            return NULL;
        result = o;
        *forward = first;
    }
    return result;
}
static Json *matching_rectangle(Json *p, Json *r, Json *wall, const char *side, double a, double b) {
    const char *material = surface_override(p, r, "face"), *layer = object_layer(p, r, "wall-regions");
    Json *regions = get(p, "wallRegions");
    EACH (regions, i) {
        Json *other = at(regions, i);
        if (other == r || !is(other, "wallId", id(wall)) || flag(other, "full") || !is(other, "side", side) ||
            num(other, "s0") > b + .01 || num(other, "s1") < a - .01 ||
            num(other, "s1") - num(other, "s0") < .01 || fabs(num(other, "y0") - num(r, "y0")) > .01 ||
            fabs(num(other, "y1") - num(r, "y1")) > .01)
            continue;
        if (SAME(material, surface_override(p, other, "face")) &&
            SAME(layer, object_layer(p, other, "wall-regions")))
            return other;
    }
    return NULL;
}
static Json *pass_rectangle(Json *p, Json *w, Json *r, int end) {
    double lo = num(r, "s0"), hi = num(r, "s1"), len = length(vec(w));
    if (hi - lo < .01 || (end ? hi <= len + .01 : lo >= -.01))
        return NULL;
    bool forward = false;
    Json *next = next_segment(p, w, end, &forward);
    if (!next)
        return NULL;
    double a = end ? fmax(0, lo - len) : fmax(0, -hi), b = end ? hi - len : -lo;
    if (!forward) {
        double l = length(vec(next)), t = a;
        a = l - b;
        b = l - t;
    }
    a = round(a * 1000) / 1000;
    b = round(b * 1000) / 1000;
    bool left = is(r, "side", "left") == (forward == (end == 1));
    const char *side = left ? "left" : "right";
    bool whole = end ? lo >= len - .01 : hi <= .01;
    Json *target = matching_rectangle(p, r, next, side, a, b);
    if (target) {
        a = fmin(a, num(target, "s0"));
        b = fmax(b, num(target, "s1"));
    } else if (whole)
        target = r;
    else {
        target = push(get(p, "wallRegions"), copy(r));
        assign_entity_id(target, "wallRegions");
        const char *layer = object_layer(p, r, NULL);
        if (layer)
            set_object_layer(p, target, layer);
        copy_finishes(p, r, target);
    }
    if (target != r) {
        if (whole)
            setnum(r, "s1", num(r, "s0"));
        else
            setnum(r, end ? "s1" : "s0", end ? len : 0);
    }
    setstr(target, "wallId", id(next));
    setstr(target, "side", side);
    setnum(target, "s0", a);
    setnum(target, "s1", b);
    return target;
}
static void carry_rectangles(WallEdit *edit, SegmentEdit **by_id) {
    Json *p = edit->p, *regions = get(p, "wallRegions");
    Json *queue[1000];
    int n = count(regions), used = 0;
    for (int i = 0; i < n + used && used < COUNT(queue); i++) {
        Json *r = i < n ? at(regions, i) : queue[i - n];
        if (flag(r, "full"))
            continue;
        SegmentEdit *s = host_edit(by_id, edit->n, text(r, "wallId"));
        if (!s || (i < n && !affected(s)) || get(s->wall, "curve"))
            continue;
        for (int end = 0; end < 2 && used < COUNT(queue); end++) {
            Json *next = pass_rectangle(p, s->wall, r, end);
            if (next)
                queue[used++] = next;
            if (next == r)
                break;
        }
    }
}
/* When a partition crosses a room label, point-in-polygon alone can give
   the next room its neighbor's name, finish and dimensions. Match the same
   directed wall sides on both sides of a move. Leave split or merged rooms
   to normal room detection. The wall index stays valid until merge_ends. */
typedef struct {
    int *sides, n;
    Json *tag;
} RoomBoundary;
typedef struct {
    RoomBoundary *items;
    int n;
} RoomChanges;
static int side_order(const void *a, const void *b) {
    return *(const int *)a - *(const int *)b;
}
static int boundary_order(const void *a, const void *b) {
    const RoomBoundary *x = a, *y = b;
    return x->n != y->n ? x->n - y->n : memcmp(x->sides, y->sides, (size_t)x->n * sizeof(int));
}
static RoomBoundary room_boundary(WallEdit *edit, SegmentEdit **by_id, Faces *faces, Room *r, bool prior) {
    if (prior && (!r->tag || (edit->selection && selected(r->tag))))
        return (RoomBoundary){0};
    RoomBoundary key = {resize(NULL, (size_t)r->n * sizeof(int)), r->n, r->tag};
    bool changed = false, all_moving = true;
    for (int i = 0; i < r->n; i++) {
        int edge = r->edges[i];
        Json *w = faces->edge[edge / 2].wall;
        SegmentEdit *s = host_edit(by_id, edit->n, id(w));
        if (!s || s->wall != w) {
            free(key.sides);
            return (RoomBoundary){0};
        }
        changed |= affected(s);
        all_moving &= s->moving;
        key.sides[i] = 2 * (int)(s - edit->segments) + (edge & 1);
    }
    if (!changed || (edit->selection && all_moving)) {
        free(key.sides);
        return (RoomBoundary){0};
    }
    qsort(key.sides, (size_t)key.n, sizeof(int), side_order);
    return key;
}
static RoomChanges *affected_rooms(WallEdit *edit, SegmentEdit **by_id) {
    Json *tags = get(edit->p, "roomTags"), *levels = get(edit->p, "levels");
    if (!count(tags) || !count(levels))
        return NULL;
    RoomChanges *changes = resize(NULL, (size_t)count(levels) * sizeof *changes);
    EACH (levels, i) {
        const char *level = id(at(levels, i));
        RoomChanges *c = changes + i;
        *c = (RoomChanges){0};
        bool crossed = false;
        for (int k = 0; k < edit->n && !crossed; k++) {
            SegmentEdit *s = edit->segments + k;
            if (!affected(s) || !is(s->wall, "levelId", level))
                continue;
            V swept[] = {s->was[0], s->was[1], s->to[1], s->to[0]};
            EACH (tags, j) {
                Json *tag = at(tags, j);
                if (!is(tag, "levelId", level))
                    continue;
                V q = pt(tag, "at");
                if (inside(q, swept, 4) || dist(q, closest(q, s->to[0], s->to[1])) < .01) {
                    crossed = true;
                    break;
                }
            }
        }
        if (!crossed)
            continue;
        Faces before = detect(edit->p, level);
        if (!before.limited && before.n) {
            c->items = resize(NULL, (size_t)before.n * sizeof *c->items);
            for (int k = 0; k < before.n; k++) {
                RoomBoundary key = room_boundary(edit, by_id, &before, before.room + k, true);
                if (key.n)
                    c->items[c->n++] = key;
            }
            qsort(c->items, (size_t)c->n, sizeof *c->items, boundary_order);
        }
        free_faces(&before);
    }
    return changes;
}
static void carry_room_tags(WallEdit *edit, SegmentEdit **by_id, RoomChanges *changes) {
    if (!changes)
        return;
    Json *levels = get(edit->p, "levels");
    EACH (levels, i) {
        RoomChanges *c = changes + i;
        if (c->n) {
            Faces after = detect(edit->p, id(at(levels, i)));
            for (int k = 0; k < after.n && !after.limited; k++) {
                Room *r = after.room + k;
                RoomBoundary key = room_boundary(edit, by_id, &after, r, false);
                if (!key.n)
                    continue;
                RoomBoundary *match = bsearch(&key, c->items, (size_t)c->n, sizeof *c->items, boundary_order);
                if (match && match->tag != r->tag && room_at(&after, r->label) == k)
                    setpt(match->tag, "at", r->label);
                free(key.sides);
            }
            free_faces(&after);
        }
        for (int j = 0; j < c->n; j++)
            free(c->items[j].sides);
        free(c->items);
    }
    free(changes);
}
static void apply_wall_changes(WallEdit *edit, SegmentEdit **by_id) {
    RoomChanges *rooms = affected_rooms(edit, by_id);
    openings_fit(edit, by_id, true);
    shift_stops(edit, by_id);
    for (int i = 0; i < edit->n; i++) {
        SegmentEdit *s = edit->segments + i;
        if (!affected(s))
            continue;
        if (s->moving && !edit->stretch) {
            if (edit->motion.reflect)
                reflect_finishes(edit->p, s->wall);
            transform_item(s->wall, edit->motion);
        }
        for (int j = 0; j < 2; j++) {
            const char *key = j ? "b" : "a";
            if (dist(pt(s->wall, key), s->to[j]) > 1e-8)
                setpt(s->wall, key, s->to[j]);
        }
        Json *curve = get(s->wall, "curve");
        if (curve) {
            V c = v(num(curve, "cx"), num(curve, "cy"));
            if (fabs(dist(c, s->to[0]) - num(curve, "r")) > .02 ||
                fabs(dist(c, s->to[1]) - num(curve, "r")) > .02)
                unset(s->wall, "curve");
        }
    }
    carry_room_tags(edit, by_id, rooms);
    carry_rectangles(edit, by_id);
    merge_ends(edit, false);
}
static SegmentEdit **index_walls(WallEdit *e) {
    Json *walls = get(e->p, "walls");
    int n = e->n = count(walls);
    e->segments = resize(NULL, (size_t)n * sizeof *e->segments);
    e->order = resize(NULL, (size_t)n * sizeof *e->order);
    e->tree = resize(NULL, (size_t)n * 2 * sizeof *e->tree);
    e->hits = resize(NULL, (size_t)n * sizeof *e->hits);
    SegmentEdit **by_id = resize(NULL, (size_t)n * sizeof *by_id);
    EACH (walls, i) {
        Json *w = at(walls, i);
        SegmentEdit *s = e->segments + i;
        *s = (SegmentEdit){.wall = w, .was = {pt(w, "a"), pt(w, "b")}};
        e->order[i] = by_id[i] = s;
    }
    make_tree(e, 0, n);
    qsort(by_id, (size_t)n, sizeof *by_id, by_identifier);
    return by_id;
}
static void release_index(WallEdit *e, SegmentEdit **by_id) {
    free(by_id);
    free(e->tree);
    free(e->hits);
    free(e->order);
    free(e->segments);
}

typedef struct {
    Json *o;
    SegmentEdit *owner;
    double offset, first, last;
} OpeningRange;
static int opening_order(const void *a, const void *b) {
    const OpeningRange *x = a, *y = b;
    if (x->owner != y->owner)
        return x->owner < y->owner ? -1 : 1;
    return (x->offset > y->offset) - (x->offset < y->offset);
}
bool clamp_opening(Json *w, Json *o, double first, double last) {
    double margin = fmin(num(w, "thickness") * .5 + 1, (last - first) * .25);
    double width = fmin(num(o, "width"), last - first - 2 * margin);
    if (width <= .01)
        return false;
    double center = clamp(num(o, "offset"), first + margin + width * .5, last - margin - width * .5);
    double top = round(wall_top(w, first) * 1000) / 1000;
    top = fmin(top, wall_top(w, center + width * .5));
    if (top < 1)
        return false;
    double sill = clamp(num(o, "sill"), 0, top - 1);
    double height = clamp(num(o, "height"), 1, top - sill);
    if (get(o, "mulled") &&
        (width < num(o, "width") - .001 || height < num(o, "height") - .001 || sill < num(o, "sill") - .001))
        return false;
    if (fabs(num(o, "offset") - center) > 1e-7)
        setnum(o, "offset", center);
    if (fabs(num(o, "width") - width) > 1e-7)
        setnum(o, "width", width);
    if (fabs(num(o, "sill") - sill) > 1e-7)
        setnum(o, "sill", sill);
    if (fabs(num(o, "height") - height) > 1e-7)
        setnum(o, "height", height);
    return true;
}
/* If one end moved into the group, pass the displacement through the
   neighboring openings without changing their order or nominal widths. */
static void space_openings(OpeningRange *cuts, int n) {
    if (n < 2)
        return;
    Json *w = cuts->owner->wall;
    double span = cuts->last - cuts->first;
    double margin = fmin(num(w, "thickness") * .5 + 1, span * .25);
    double required = 2 * (n - 1) + margin * 2;
    bool adjusted = false;
    for (int i = 0; i < n; i++) {
        required += num(cuts[i].o, "width");
        adjusted |= fabs(cuts[i].offset - num(cuts[i].o, "offset")) > 1e-6;
    }
    if (!adjusted || required > span + 1e-6)
        return;
    double limit = cuts->first + margin;
    for (int i = 0; i < n; i++) {
        Json *o = cuts[i].o;
        double r = num(o, "width") * .5;
        cuts[i].offset = fmax(limit + r, num(o, "offset"));
        limit = cuts[i].offset + r + 2;
    }
    limit = cuts->last - margin;
    for (int i = n - 1; i >= 0; i--) {
        Json *o = cuts[i].o;
        double r = num(o, "width") * .5;
        double center = fmin(limit - r, cuts[i].offset);
        if (fabs(center - num(o, "offset")) > 1e-6) {
            setnum(o, "offset", center);
            clamp_opening(w, o, cuts->first, cuts->last);
        }
        limit = center - r - 2;
    }
}
/* The sorted openings immediately before and after each T inherit its
   station. Two linear passes propagate those limits along each wall. */
void refit_openings(Json *p) {
    Json *ops = get(p, "openings");
    if (!count(ops))
        return;
    if (!count(get(p, "walls"))) {
        while (count(ops))
            remove_at(ops, count(ops) - 1);
        return;
    }
    WallEdit e = {.p = p};
    SegmentEdit **by_id = index_walls(&e);
    OpeningRange *cuts = resize(NULL, (size_t)count(ops) * sizeof *cuts);
    int n = 0;
    for (int i = count(ops) - 1; i >= 0; i--) {
        Json *o = at(ops, i);
        SegmentEdit *owner = host_edit(by_id, e.n, text(o, "wallId"));
        if (!owner) {
            remove_at(ops, i);
            continue;
        }
        cuts[n++] = (OpeningRange){o, owner, num(o, "offset"), 0, dist(owner->was[0], owner->was[1])};
    }
    qsort(cuts, (size_t)n, sizeof *cuts, opening_order);
    for (int i = 0; i < n; i++) {
        SegmentEdit *s = cuts[i].owner;
        if (!s->after_cut)
            s->first_cut = i;
        s->after_cut = i + 1;
    }
    for (int i = 0; i < e.n; i++)
        for (int j = 0; j < 2; j++) {
            V q = e.segments[i].was[j];
            e.count = 0;
            find_contacts(&e, 0, e.segments + i, q);
            for (int k = 0; k < e.count; k++) {
                Contact c = e.hits[k];
                SegmentEdit *s = c.segment;
                if (c.end >= 0 || !s->after_cut)
                    continue;
                double offset = dot(sub(q, s->was[0]), line_direction(s->was));
                if (offset <= .5 || offset >= dist(s->was[0], s->was[1]) - .5)
                    continue;
                int lo = s->first_cut, hi = s->after_cut;
                while (lo < hi) {
                    int mid = lo + (hi - lo) / 2;
                    if (cuts[mid].offset <= offset)
                        lo = mid + 1;
                    else
                        hi = mid;
                }
                if (lo > s->first_cut)
                    cuts[lo - 1].last = fmin(cuts[lo - 1].last, offset);
                if (lo < s->after_cut)
                    cuts[lo].first = fmax(cuts[lo].first, offset);
            }
        }
    for (int i = n - 2; i >= 0; i--)
        if (cuts[i + 1].owner == cuts[i].owner)
            cuts[i].last = fmin(cuts[i].last, cuts[i + 1].last);
    for (int i = 0; i < n; i++) {
        OpeningRange *r = cuts + i;
        if (i && cuts[i - 1].owner == r->owner)
            r->first = fmax(r->first, cuts[i - 1].first);
        clamp_opening(r->owner->wall, r->o, r->first, r->last);
    }
    for (int i = 0; i < n;) {
        int j = i + 1;
        while (j < n && cuts[j].owner == cuts[i].owner && cuts[j].first == cuts[i].first)
            j++;
        space_openings(cuts + i, j - i);
        i = j;
    }
    free(cuts);
    release_index(&e, by_id);
}

static bool wall_operation(WallEdit *e, Json **items, int count0, V *ends, bool paste, WallPreview preview,
                           void *ctx) {
    Json *walls = get(e->p, "walls");
    int n = count(walls);
    if (!n || !count0)
        return false;
    SegmentEdit **by_id = index_walls(e);
    Json **sorted = resize(NULL, (size_t)count0 * sizeof *sorted);
    memcpy(sorted, items, (size_t)count0 * sizeof *sorted);
    qsort(sorted, (size_t)count0, sizeof *sorted, pointer_order);
    int moved = 0;
    bool ok = true;
    for (int i = 0; i < n; i++) {
        SegmentEdit *s = e->segments + i;
        Json *w = s->wall;
        s->moving = bsearch(&w, sorted, (size_t)count0, sizeof *sorted, pointer_order) != NULL;
        if (s->moving)
            moved++;
        for (int j = 0; j < 2; j++) {
            s->requested[j] = s->to[j] =
                s->moving ? (ends ? ends[j] : mapped(s->was[j], e->motion)) : s->was[j];
            if (!isfinite(s->requested[j].x + s->requested[j].y))
                ok = false;
        }
    }
    free(sorted);
    if (ok && moved) {
        if (paste)
            merge_ends(e, true);
        else {
            ok = (resolve_joints(e, false) || resolve_joints(e, true)) && openings_fit(e, by_id, false);
            if (preview) {
                for (int i = 0; i < n; i++) {
                    SegmentEdit *s = e->segments + i;
                    if (ok ? affected(s) : s->moving)
                        preview(ctx, s->wall, ok ? s->to[0] : s->was[0], ok ? s->to[1] : s->was[1], s->moving);
                }
            } else if (ok)
                apply_wall_changes(e, by_id);
        }
    }
    release_index(e, by_id);
    return ok && moved > 0;
}

bool transform_walls(Json *p, Json **items, int count0, Transform t, WallPreview preview, void *ctx) {
    WallEdit edit = {.p = p, .motion = t, .merge = true};
    return wall_operation(&edit, items, count0, NULL, false, preview, ctx);
}
bool stretch_wall(Json *p, Json *w, V a, V b, bool merge, WallPreview preview, void *ctx) {
    V ends[] = {a, b};
    WallEdit edit = {.p = p, .merge = merge, .stretch = true};
    return w && dist(a, b) >= 1 && wall_operation(&edit, &w, 1, ends, false, preview, ctx);
}
bool move_wall(Json *p, Json *w, V a, V b) {
    if (!w || dist(a, b) < 1)
        return false;
    V delta = sub(a, pt(w, "a"));
    if (dist(sub(b, pt(w, "b")), delta) < 1e-7)
        return transform_walls(p, &w, 1, (Transform){.delta = delta}, NULL, NULL);
    return stretch_wall(p, w, a, b, true, NULL, NULL);
}
static bool wall_selection(Transform t, WallPreview preview, void *ctx, bool paste) {
    Json **items = resize(NULL, (size_t)(selection_count() + 1) * sizeof *items);
    int n = 0;
    for (int i = 0; i < selection_count(); i++) {
        Json *w = selected_at(i);
        if (get(w, "a") && get(w, "thickness") && !get(w, "n"))
            items[n++] = w;
    }
    WallEdit edit = {.p = plan(), .motion = t, .merge = true, .selection = true};
    bool ok = wall_operation(&edit, items, n, NULL, paste, preview, ctx);
    free(items);
    return ok;
}
bool shift_walls(Transform t, WallPreview preview, void *ctx) {
    return wall_selection(t, preview, ctx, false);
}
void merge_pasted_walls(void) {
    wall_selection((Transform){0}, NULL, NULL, true);
}

static double end_limit(Json *w) {
    return fmax(fmax(1, num(w, "thickness") * .5), 4 / fmax(tool_zoom(), .01));
}
typedef struct {
    V axis;
    double lo, hi;
    bool found, held;
} Slide;
static void guide(Slide *s, V from, V a, V b, double margin) {
    V u = unit(sub(b, a));
    if (!s->found) {
        s->axis = u;
        s->lo = -INFINITY;
        s->hi = INFINITY;
        s->found = true;
    }
    if (fabs(cross(u, s->axis)) > .00872654)
        s->held = true;
    double x = dot(sub(a, from), s->axis), y = dot(sub(b, from), s->axis);
    s->lo = fmax(s->lo, fmin(x, y) + margin);
    s->hi = fmin(s->hi, fmax(x, y) - margin);
}
V wall_joint_target(Json *w, int end, V target, bool ctrl) {
    V from = pt(w, end ? "b" : "a"), pivot0 = pt(w, end ? "a" : "b");
    Slide slide = {0};
    Json *walls = get(plan(), "walls");
    bool connected = false;
    EACH (walls, i) {
        Json *other = at(walls, i);
        if (other == w || !is(other, "levelId", text(w, "levelId")))
            continue;
        V a = pt(other, "a"), b = pt(other, "b");
        if (dist(closest(from, a, b), from) > .5)
            continue;
        bool at_a = dist(a, from) < .5, at_b = dist(b, from) < .5;
        if (!at_a && !at_b) {
            guide(&slide, from, a, b, end_limit(other));
            connected = true;
            continue;
        }
        V ray = at_a ? b : a;
        /* A break with only two collinear ends can itself be a corner.
           Three or more ends keep the straight-through wall straight. */
        if (!connected)
            connected = true;
        bool branch = false;
        V u = unit(sub(ray, from));
        EACH (walls, j) {
            Json *t = at(walls, j);
            if (t == other || !is(t, "levelId", text(w, "levelId")))
                continue;
            V x = pt(t, "a"), y = pt(t, "b");
            if (dist(from, x) >= .5 && dist(from, y) >= .5)
                continue;
            V tip = dist(from, x) < .5 ? y : x, d = unit(sub(tip, from));
            if (fabs(cross(u, d)) >= .00872654)
                branch = true;
        }
        if (!branch)
            continue;
        EACH (walls, j) {
            Json *t = at(walls, j);
            if (t == other || !is(t, "levelId", text(w, "levelId")))
                continue;
            V x = pt(t, "a"), y = pt(t, "b");
            if (dist(from, x) >= .5 && dist(from, y) >= .5)
                continue;
            V tip = dist(from, x) < .5 ? y : x, d = unit(sub(tip, from));
            if (fabs(cross(u, d)) < .00872654 && dot(u, d) < 0)
                guide(&slide, from, ray, tip, fmax(end_limit(t), end_limit(other)));
        }
    }
    if (slide.held || slide.lo > slide.hi ||
        (!ctrl && connected && dist(target, from) < fmax(1, num(w, "thickness"))))
        return from;
    if (slide.found) {
        V d = sub(target, pivot0);
        double den = cross(d, slide.axis);
        if (!ctrl && fabs(den) > 1e-6 && fabs(cross(sub(pivot0, from), slide.axis)) > .01)
            target = add(pivot0, mul(d, cross(sub(from, pivot0), slide.axis) / den));
        double along0 = clamp(dot(sub(target, from), slide.axis), slide.lo, slide.hi);
        target = add(from, mul(slide.axis, along0));
    }
    if (dist(target, pivot0) < end_limit(w))
        return from;
    return precise_point(target);
}
V wall_move_delta(Json *w, V raw, bool ctrl, bool alt, bool shift) {
    V n = perp(unit(vec(w)));
    double magnitude = alt ? length(raw) : fabs(dot(n, raw));
    if (!ctrl && option(app.prefs, "objectSnaps", true) &&
        magnitude < clamp(number(app.prefs, "snapRadius", 12), 1, 80) / fmax(.01, tool_zoom()))
        return v(0, 0);
    double grid = option(app.prefs, "gridSnaps", true)
                      ? clamp(number(app.prefs, "grid", units(plan()) >= MM ? 10 / 25.4 : 1), .001, 12000)
                      : .0625;
    if (alt) {
        if (ctrl)
            return raw;
        if (option(app.prefs, "angleSnaps", true)) {
            double angle = snap_rotation(atan2(raw.y, raw.x), false, shift);
            return precise_point(rotate(v(round(length(raw) / grid) * grid, 0), angle));
        }
        if (fabs(cross(n, raw)) > fabs(dot(n, raw)))
            n = perp(n);
    }
    double amount = dot(n, raw);
    return mul(n, ctrl ? amount : round(amount / grid) * grid);
}
double wall_grip_angle(Json *w, V start, V end, bool ctrl, bool shift) {
    V mid = mul(add(pt(w, "a"), pt(w, "b")), .5), a = sub(start, mid), b = sub(end, mid), dir = vec(w);
    if (length(a) < .001 || length(b) < .001)
        return 0;
    double now = atan2(dir.y, dir.x);
    return remainder(snap_rotation(now + atan2(cross(a, b), dot(a, b)), ctrl, shift) - now, 2 * PI);
}
int near_corner(Json **hit, V pos) {
    Json *w = *hit, *walls = get(plan(), "walls");
    if (!w || !get(w, "thickness") || !get(w, "a") || find_id(walls, id(w)) != w || item_locked(w) ||
        dist(closest(pos, pt(w, "a"), pt(w, "b")), pos) > num(w, "thickness") * .5 + 1 / fmax(.01, tool_zoom()))
        return 0;
    double best = 8 / fmax(.01, tool_zoom());
    int grip = 0;
    EACH (walls, i) {
        Json *o = at(walls, i);
        if (!here(o) || get(o, "curve") || item_locked(o) || !object_visible(plan(), o, "walls", false))
            continue;
        for (int k = 0; k < 2; k++) {
            V q = pt(o, k ? "b" : "a");
            double d = dist(q, pos);
            if (d > best || dist(q, closest(q, pt(w, "a"), pt(w, "b"))) > .5)
                continue;
            if (d == best && grip && o != w)
                continue;
            *hit = o;
            grip = k + 1;
            best = d;
        }
    }
    return grip;
}
