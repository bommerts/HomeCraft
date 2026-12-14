#include "desktop.h"

/* Collect each visible entity once. Openings and wires travel with their hosts. */
static const char *const groups[] = {"walls",
                                     "objects",
                                     "roomTags",
                                     "dimensions",
                                     "annotations",
                                     "planSchedules",
                                     "cadShapes",
                                     "cadBlocks",
                                     "cadImports",
                                     "stairs",
                                     "decks",
                                     "countertops",
                                     "backsplashes",
                                     "beams",
                                     "mepRuns",
                                     "paved",
                                     "roofPlanes",
                                     "walkPaths",
                                     "sunAngles",
                                     "cameras",
                                     "slabs",
                                     "piers",
                                     "ceilingPlanes",
                                     "framingLines",
                                     "framingMembers",
                                     "moldingPolylines",
                                     "cornerTrims",
                                     "propertyLines",
                                     "fences",
                                     "terrainWalls",
                                     "wallRegions",
                                     "gableLines",
                                     "dormers",
                                     "skylights",
                                     "openings",
                                     "wires",
                                     "terrain.lines",
                                     "terrain.points",
                                     "terrain.modifiers",
                                     "terrain.breaks"};
Json *drawing_entity(Json *p, const char *identifier) {
    if (!identifier || !*identifier)
        return NULL;
    for (int k = 0; k < COUNT(groups); k++) {
        Json *o = find_id(property(p, groups[k]), identifier);
        if (o)
            return o;
    }
    Json *f = get(p, "foundation");
    if (flag(f, "built") && is(f, "id", identifier))
        return f;
    Json *terrain = get(p, "terrain");
    return SAME(identifier, "terrain") || is(terrain, "id", identifier) ? terrain : NULL;
}
void clip_appearance(Json *clip, const char *group, Json *source, Json *target) {
    Json *p = plan(), *src = get(p, "materials"), *materials = get(clip, "materials");
    const char *layer = object_layer(p, source, NULL);
    if (layer)
        setstr(ensure(ensure(clip, "objectLayers", OBJECT), group, OBJECT), id(target), layer);
    size_t n = strlen(id(source));
    EACH (src, j) {
        Json *m = at(src, j);
        if (!n || !m->key || strncmp(m->key, id(source), n) || m->key[n] != ':')
            continue;
        const char *slot = m->key + n + 1;
        if (SAME(group, "walls") && (!strncmp(slot, "left@", 5) || !strncmp(slot, "right@", 6)))
            continue;
        if (SAME(id(source), id(target)))
            put(materials, m->key, copy(m));
        else {
            size_t size = strlen(id(target)) + strlen(slot) + 2;
            char *key = resize(NULL, size);
            snprintf(key, size, "%s:%s", id(target), slot);
            put(materials, key, copy(m));
            free(key);
        }
    }
}
static bool endpoints_selected(Json *p, Json *wire) {
    Json *items = get(p, "objects");
    return selected(find_id(items, text(wire, "from"))) && selected(find_id(items, text(wire, "to")));
}
// A connection cannot be re-created without both ends. A finish belongs
// to the wall it covers. Never cut an item that would be lost on paste.
bool can_copy_items(int command) {
    Json *p = plan(), *label = living_label(), *terrain = get(p, "terrain");
    bool any = false;
    for (int i = 0; i < selection_count(); i++) {
        Json *o = selected_at(i);
        if (command == COPY_IN_PLACE &&
            ((get(o, "thickness") && get(o, "a") && find_id(get(p, "walls"), id(o)) == o) ||
             (get(o, "pts") && get(o, "style") && find_id(get(p, "fences"), id(o)) == o)))
            return false;
        bool can = o && o->kind == OBJECT && o != terrain && o != label && o != get(p, "foundation") &&
                   !get(o, "dormerId");
        if (can && get(o, "s0") && get(o, "wallId"))
            can = selected(host(p, o));
        if (can && *text(o, "from") && *text(o, "to"))
            can = endpoints_selected(p, o);
        if (!can && command == CUT)
            return false;
        any |= can;
        if (any && command == COPY_ITEM)
            return true;
    }
    return any;
}
// Only bring along definitions the selection actually references. Names and
// IDs can be reused by unrelated plans. Give a conflicting definition one
// new ID and use it everywhere, including inside blocks and wall types.
typedef enum { PICTURE, FINISH, ASSEMBLY, LAYER, BLOCK, DRAWING, STYLE, NOTE_TYPE, ASSET_COUNT } AssetKind;
static const char *const asset_keys[] = {"textures",     "customMaterials", "wallTypes",  "userLayers",
                                         "cadBlockDefs", "cadData",         "textStyles", "noteTypes"};
typedef struct {
    Json *source, *dest, *mapped[ASSET_COUNT];
    bool paste, external;
    int depth;
} ClipAssets;
static bool transfer_fields(ClipAssets *assets, Json *parent, AssetKind group);
static Json *asset_list(Json *p, AssetKind kind) {
    return get(kind == STYLE || kind == NOTE_TYPE ? settings(p) : p, asset_keys[kind]);
}
static Json *asset_lookup(Json *list, AssetKind kind, const char *key) {
    return kind == DRAWING ? get(list, key) : find_id(list, key);
}
static bool same_definition(Json *left, Json *right) {
    if (!left || !right || left->kind != OBJECT || right->kind != OBJECT || count(left) != count(right))
        return false;
    EACH (left, i) {
        Json *a = at(left, i);
        if (!a->key)
            return false;
        if (SAME(a->key, "id"))
            continue;
        Json *b = get(right, a->key);
        if (!b || json_stamp(0, a) != json_stamp(0, b))
            return false;
    }
    return true;
}
static Json *save_definition(ClipAssets *assets, AssetKind kind, Json *draft) {
    Json *dest = assets->dest;
    if (kind == FINISH)
        return transfer_finish(dest, draft, assets->external);
    const char *key = asset_keys[kind];
    Json *parent = dest;
    if (kind == STYLE || kind == NOTE_TYPE) {
        parent = ensure(dest, "settings", OBJECT);
        if (assets->paste && !count(get(parent, key))) {
            Json *defaults = kind == STYLE ? note_styles(dest) : note_types(dest);
            Json *fallback = find_id(defaults, id(draft));
            if (fallback && (!assets->external || same_definition(fallback, draft)))
                return fallback;
            if (count(defaults))
                put(parent, key, copy(defaults));
        }
    }
    Json *list = ensure(parent, key, kind == DRAWING ? OBJECT : ARRAY);
    if (!list)
        return NULL;
    Json *old = asset_lookup(list, kind, id(draft));
    if (old) {
        if (!assets->external || same_definition(old, draft))
            return old;
        EACH (list, i) {
            Json *entry = at(list, i);
            if (*id(entry) && same_definition(entry, draft))
                return entry;
        }
        do {
            assign_entity_id(draft, key);
        } while (asset_lookup(list, kind, id(draft)));
    }
    int limit = kind == LAYER ? 256 : kind == BLOCK ? 4096 : 1024;
    if (count(list) >= limit)
        return NULL;
    return kind == DRAWING ? put(list, id(draft), copy(draft)) : push(list, copy(draft));
}
static bool link_asset(ClipAssets *assets, Json *parent, const char *field, AssetKind kind,
                       const char *prefix) {
    const char *original = text(parent, field);
    size_t n = strlen(prefix);
    if (strncmp(original, prefix, n) || !original[n])
        return true;
    const char *key = original + n;
    Json *map = assets->mapped[kind];
    if (!get(map, key)) {
        if (assets->paste && !assets->external && asset_lookup(asset_list(assets->dest, kind), kind, key)) {
            setstr(map, key, key);
            return true;
        }
        Json *source = asset_list(assets->source, kind);
        if (!assets->paste && kind == STYLE)
            source = note_styles(assets->source);
        if (!assets->paste && kind == NOTE_TYPE)
            source = note_types(assets->source);
        Json *entry = asset_lookup(source, kind, key);
        if (!entry && !assets->paste && (kind == FINISH || kind == PICTURE))
            entry = asset_lookup(asset_list(app.catalog, kind), kind, key);
        if (!entry)
            return kind != BLOCK && kind != DRAWING;
        // A blended material can refer to an earlier finish, including a cycle in a damaged plan.
        if (assets->depth >= 32)
            return false;
        setstr(map, key, key);
        Json *saved = NULL;
        if (kind == PICTURE)
            saved = transfer_texture(assets->dest, entry, assets->external);
        else {
            Json *draft = copy(entry);
            if (kind == DRAWING && !is(draft, "id", key))
                setstr(draft, "id", key);
            assets->depth++;
            bool ok = kind == DRAWING || transfer_fields(assets, draft, ASSET_COUNT);
            if (ok && kind == FINISH)
                ok = link_asset(assets, draft, "basedOn", FINISH, "");
            assets->depth--;
            if (ok)
                saved = save_definition(assets, kind, draft);
            drop(draft);
        }
        if (!saved)
            return false;
        setstr(map, key, id(saved));
    }
    const char *replacement = text(map, key);
    if (assets->external && !SAME(key, replacement)) {
        size_t len = n + strlen(replacement) + 1;
        char *value = resize(NULL, len);
        snprintf(value, len, "%s%s", prefix, replacement);
        setstr(parent, field, value);
        free(value);
    }
    return true;
}
static bool transfer_fields(ClipAssets *assets, Json *parent, AssetKind group) {
    EACH (parent, i) {
        Json *field = at(parent, i);
        const char *key = field->key ? field->key : "";
        if (field->kind == ARRAY || field->kind == OBJECT) {
            AssetKind next = group;
            if (SAME(key, "mat") || SAME(key, "materials"))
                next = FINISH;
            else if (SAME(key, "layerMap"))
                next = LAYER;
            if (!transfer_fields(assets, field, next))
                return false;
            continue;
        }
        if (!*str(field) || !*key)
            continue;
        AssetKind kind = group;
        const char *prefix = "";
        if (group == ASSET_COUNT) {
            if (SAME(key, "material") || SAME(key, "finish") || SAME(key, "ceiling") || SAME(key, "floor") ||
                strstr(key, "Material"))
                kind = FINISH;
            else if (SAME(key, "imageId"))
                kind = PICTURE;
            else if (SAME(key, "texture")) {
                kind = PICTURE;
                prefix = "asset:";
            } else if (SAME(key, "typeId") || SAME(key, "lowerTypeId"))
                kind = ASSEMBLY;
            else if (SAME(key, "layer"))
                kind = LAYER;
            else if (SAME(key, "style") && is(parent, "kind", "text"))
                kind = STYLE;
            else if (SAME(key, "type") && (is(parent, "kind", "note") || is(parent, "kind", "note-schedule")))
                kind = NOTE_TYPE;
            else
                continue;
        }
        if (kind == LAYER)
            prefix = "user:";
        else if (kind == FINISH && !strncmp(str(field), "asset:", 6)) {
            kind = PICTURE;
            prefix = "asset:";
        }
        if (!link_asset(assets, parent, key, kind, prefix))
            return false;
    }
    return true;
}
static bool transfer_assets(Json *dest, Json *source, bool paste) {
    Json *clip = paste ? source : dest;
    ClipAssets assets = {.source = source,
                         .dest = dest,
                         .paste = paste,
                         .external = paste && num(clip, "instance") != app.doc.instance};
    for (int k = 0; k < ASSET_COUNT; k++)
        assets.mapped[k] = node(OBJECT);
    bool ok = transfer_fields(&assets, get(clip, "materials"), FINISH) &&
              transfer_fields(&assets, get(clip, "objectLayers"), LAYER);
    for (int g = 0; ok && g < COUNT(groups); g++) {
        Json *items = get(clip, groups[g]);
        ok = transfer_fields(&assets, items, ASSET_COUNT);
        bool block = SAME(groups[g], "cadBlocks");
        if (block || SAME(groups[g], "cadImports"))
            for (int i = 0; ok && i < count(items); i++)
                ok = link_asset(&assets, at(items, i), block ? "def" : "src", block ? BLOCK : DRAWING, "");
    }
    for (int k = 0; k < ASSET_COUNT; k++)
        drop(assets.mapped[k]);
    return ok;
}

Json *selection_clip(bool cutting) {
    Json *clip = node(OBJECT), *p = plan();
    put(clip, "materials", node(OBJECT));
    setnum(clip, "instance", app.doc.instance);
    for (int g = 0; g < COUNT(groups); g++) {
        Json *a = property(p, groups[g]), *out = put(clip, groups[g], node(ARRAY));
        if (SAME(groups[g], "wires"))
            continue;
        EACH (a, i) {
            Json *o = at(a, i);
            bool take = selected(o) && !get(o, "dormerId");
            if (inserted_item(o) && *id(get(o, "host")))
                take |= selected(find_id(get(p, "objects"), id(get(o, "host"))));
            if (SAME(groups[g], "framingMembers") && !strncmp(text(o, "owner"), "wall:", 5))
                take |= selected(find_id(get(p, "walls"), text(o, "owner") + 5));
            if (SAME(groups[g], "wallRegions"))
                take = selected(host(p, o));
            else if (get(o, "wallId"))
                take |= selected(host(p, o));
            if (cutting && get(o, "elecWall"))
                take |= selected(find_id(get(p, "walls"), text(get(o, "elecWall"), "wall")));
            if (cutting && (SAME(groups[g], "dormers") || SAME(groups[g], "skylights")) && *text(o, "planeId"))
                take |= selected(find_id(get(p, "roofPlanes"), text(o, "planeId")));

            if (!take)
                continue;
            push(out, copy(o));
            if (SAME(groups[g], "openings") && host(p, o))
                setpt(ensure(clip, "openingCenters", OBJECT), id(o), along(host(p, o), num(o, "offset")));
            if (SAME(groups[g], "roofPlanes"))
                setnum(ensure(clip, "roofElevations", OBJECT), id(o),
                       num(find_id(get(p, "levels"), text(o, "levelId")), "elevation"));
            clip_appearance(clip, groups[g], o, o);
        }
    }
    clip_devices(clip, p, cutting);
    copy_room_walls(clip);
    if (cutting)
        setbool(clip, "cut", true);
    else
        prepare_ifc_copies(clip, NULL);
    if (!transfer_assets(clip, p, false)) {
        drop(clip);
        notice(L"Some definitions are missing or the selection exceeds a plan resource limit.");
        return NULL;
    }
    if (app.preview_member && selected(app.preview_member))
        push(ensure(clip, "framingMembers", ARRAY), copy(app.preview_member));
    int total = 0;
    for (int i = 0; i < COUNT(groups); i++)
        total += count(get(clip, groups[i]));
    if (total > 0 && total <= COUNT(app.others) + 1) {
        char *payload = encode(clip);
        if (payload) {
            free(payload);
            return clip;
        }
        notice(L"The selection and its definitions exceed the clipboard limit.");
        drop(clip);
        return NULL;
    }
    if (total > 0)
        notice(L"The selection with its attached items exceeds 4,096 objects.");
    drop(clip);
    return NULL;
}
void clear_clipboard(void) {
    drop(app.clipboard);
    app.clipboard = NULL;
    free(app.paste.points);
    app.paste = (PasteOutline){0};
}
bool copy_selection(bool cutting) {
    Json *clip = selection_clip(cutting);
    if (!clip)
        return false;
    clear_clipboard();
    app.clipboard = clip;
    trace_clipboard(&app.paste);
    return true;
}
const char *object_group_name(int index) {
    return index >= 0 && index < COUNT(groups) ? groups[index] : NULL;
}
void erase_group_item(const char *group, Json *o) {
    if (SAME(group, "roofPlanes")) {
        if (flag(o, "auto"))
            setbool(settings(plan()), "autoRoof", false);
        const char *keys[] = {"dormers", "skylights"};
        for (int k = 0; k < COUNT(keys); k++) {
            Json *items = get(plan(), keys[k]);
            for (int j = count(items) - 1; j >= 0; j--)
                if (is(at(items, j), "planeId", id(o)))
                    erase(plan(), at(items, j));
        }
    }
    erase(plan(), o);
}
void erase_selection(void) {
    Json *shadows = get(plan(), "sunShadows");
    for (int i = count(shadows) - 1; i >= 0; i--) {
        Json *o = at(shadows, i);
        if (selected(o)) {
            toggle_selection(o);
            remove_at(shadows, i);
        }
    }
    Json *label = living_label();
    if (selected(label) && !item_locked(label))
        setbool(label, "hidden", true);
    /* Remove dependencies before their owners so cascading deletes cannot invalidate the selection. */
    for (int g = COUNT(groups) - 1; g >= 0; g--) {
        Json *a = property(plan(), groups[g]);
        for (int i = count(a) - 1; i >= 0; i--) {
            Json *o = at(a, i);
            if (!o || !selected(o))
                continue;
            toggle_selection(o);
            erase_group_item(groups[g], o);
        }
    }
    if (selected(get(plan(), "terrain"))) {
        unset(get(plan(), "materials"), "terrain:surface");
        unset(get(plan(), "materials"), "terrain:skirt");
        unset(plan(), "terrain");
    }
    select_one(NULL);
}
static Json *existing_room(Json *tag, V delta) {
    V pos = add(pt(tag, "at"), delta);
    Json *tags = get(plan(), "roomTags");
    EACH (tags, i) {
        Json *o = at(tags, i);
        if (here(o) && dist(pt(o, "at"), pos) < .5)
            return o;
    }
    return NULL;
}
static bool paste_entities(V delta, bool reuse_rooms);
bool paste_selection(V delta) {
    if (flag(app.clipboard, "roomOnly") && length(delta) < .5) {
        Json *tags = get(app.clipboard, "roomTags");
        bool same = count(tags) > 0;
        EACH (tags, i) {
            Json *o = at(tags, i);
            if (!here(o) || !is(existing_room(o, delta), "id", id(o)))
                same = false;
        }
        if (same) {
            select_one(NULL);
            EACH (tags, i)
                toggle_selection(existing_room(at(tags, i), delta));
            return true;
        }
    }
    if (!paste_entities(delta, true))
        return false;
    merge_pasted_walls();
    return true;
}
bool paste_copy(V delta) {
    return paste_entities(delta, false);
}
static const char *wire_end(Json *clip, Json *items, const char *key) {
    const char *replacement = text(items, key);
    if (*replacement)
        return replacement;
    if (num(clip, "instance") != app.doc.instance || !flag(get(clip, "externalDevices"), key))
        return "";
    Json *o = find_id(get(plan(), "objects"), key);
    return here(o) && device_connectable(o) ? key : "";
}
static bool paste_entities(V delta, bool reuse_rooms) {
    Json *p = plan(), *clip = app.clipboard, *map = node(OBJECT);
    Json *typed = node(OBJECT);
    Json *walls = ensure(typed, "walls", OBJECT), *items = ensure(typed, "objects", OBJECT),
         *planes = ensure(typed, "roofPlanes", OBJECT), *openings = ensure(typed, "openings", OBJECT);
    select_one(NULL);
    bool same_plan = num(clip, "instance") == app.doc.instance;
    Json *working = same_plan && !flag(clip, "cut") ? NULL : copy(clip);
    if (working) {
        clip = working;
        if (flag(clip, "cut"))
            prepare_ifc_copies(clip, same_plan ? p : NULL);
    }
    bool ok = transfer_assets(p, clip, true);
    for (int g = 0; g < COUNT(groups) && ok; g++) {
        Json *src = get(clip, groups[g]), *ids = ensure(typed, groups[g], OBJECT);
        EACH (src, i) {
            Json *o = at(src, i);
            const char *from = NULL, *to = NULL;
            if (SAME(groups[g], "wires")) {
                from = wire_end(clip, items, text(o, "from"));
                to = wire_end(clip, items, text(o, "to"));
                if (!*from || !*to)
                    continue;
            }
            if (reuse_rooms && SAME(groups[g], "roomTags")) {
                Json *existing = existing_room(o, delta);
                if (existing) {
                    setstr(ids, id(o), id(existing));
                    if (!selected(existing) && !toggle_selection(existing)) {
                        ok = false;
                        break;
                    }
                    continue;
                }
            }
            Json *c = !strncmp(groups[g], "terrain.", 8)
                          ? create(terrain_edit(), groups[g] + 8, NULL)
                          : create(p, groups[g], get(o, "levelId") ? level_id() : NULL);
            setstr(map, id(o), id(c));
            setstr(ids, id(o), id(c));
            EACH (o, k) {
                Json *a = at(o, k);
                if (!SAME(a->key, "id") && !SAME(a->key, "levelId"))
                    put(c, a->key, copy(a));
            }
            if (get(c, "elecWall")) {
                Json *mount = get(c, "elecWall");
                const char *wall = text(walls, text(mount, "wall"));
                if (*wall) {
                    setstr(mount, "wall", wall);
                    setpt(mount, "a", add(pt(mount, "a"), delta));
                    setpt(mount, "b", add(pt(mount, "b"), delta));
                } else
                    unset(c, "elecWall");
            }
            if (SAME(groups[g], "cameras"))
                camera_paste(p, c, o);
            if (SAME(groups[g], "sunAngles"))
                setstr(c, "levelId", solar_level(p, floor_data()));
            if (SAME(groups[g], "framingMembers")) {
                const char *owner = text(o, "owner");
                const char *key = strchr(owner, ':');
                int owner_kind = group_id(owner);
                Json *parents = owner_kind == FRAME_WALL ? walls : owner_kind == FRAME_ROOF ? planes : NULL;
                if (key && get(parents, key + 1)) {
                    char buf[512];
                    snprintf(buf, sizeof buf, "%s:%s", frame_group(owner_kind), text(parents, key + 1));
                    setstr(c, "owner", buf);
                } else
                    unset(c, "owner");
                unset(c, "planLevelId");
                Json *old = find_id(get(p, "levels"), text(o, "levelId")), *geometry = get(c, "g");
                double dy = num(floor_data(), "elevation") - num(old, "elevation");
                if (count(geometry) >= 8) {
                    update_number(at(geometry, 1), at(geometry, 1)->number + dy);
                    update_number(at(geometry, 4), at(geometry, 4)->number + dy);
                }
            }
            if (SAME(groups[g], "mepRuns"))
                unset(c, "auto");
            if (SAME(groups[g], "roofPlanes")) {
                setbool(c, "auto", false);
                unset(c, "edited");
                unset(c, "dormerId");
                unset(c, "childCuts");
                if (!get(o, "childCuts") && !get(o, "cutouts") && count(get(o, "holes")))
                    put(c, "cutouts", copy(get(o, "holes")));
                unset(c, "holes");
                Json *old = find_id(get(p, "levels"), text(o, "levelId"));
                setnum(c, "baseHeight",
                       num(c, "baseHeight") + num(floor_data(), "elevation") -
                           number(get(clip, "roofElevations"), id(o), num(old, "elevation")));
            }
            if (SAME(groups[g], "gableLines"))
                relink_gable(c, openings);
            if (get(c, "planeId") && get(planes, text(c, "planeId")))
                setstr(c, "planeId", text(planes, text(c, "planeId")));
            if (SAME(groups[g], "wallRegions")) {
                // Unattached stops keep their distance along the wall.
                for (int end = 0; end < 2; end++) {
                    Json *stop = get(c, end ? "to" : "from");
                    const char *stem = text(walls, text(stop, "stem"));
                    if (*stem)
                        setstr(stop, "stem", stem);
                    else {
                        unset(stop, "stem");
                        unset(stop, "end");
                    }
                }
            }
            if (SAME(groups[g], "dimensions")) {
                dim_detach_auto(c);
                translate_body(c, delta);
            } else if ((get(c, "n") || get(c, "at")) && get(c, "wallId")) {
                const char *new_host = text(walls, text(c, "wallId"));
                if (*new_host)
                    setstr(c, "wallId", new_host);
                else
                    unset(c, "wallId");
                translate_body(c, delta);
            } else if (get(c, "wallId")) {
                const char *new_host = text(walls, text(c, "wallId"));
                if (*new_host)
                    setstr(c, "wallId", new_host);
                else if (SAME(groups[g], "openings")) {
                    Json *centers = get(clip, "openingCenters");
                    ok = get(centers, id(o)) && move_opening(c, add(pt(centers, id(o)), delta), true);
                } else
                    ok = here(host(p, c)) && translate(c, delta, 0, v(0, 0));
            } else if (from && to) {
                setstr(c, "from", from);
                setstr(c, "to", to);
            } else if (SAME(groups[g], "walls")) {
                setpt(c, "a", add(pt(c, "a"), delta));
                setpt(c, "b", add(pt(c, "b"), delta));
                Json *curve = get(c, "curve");
                if (curve) {
                    char key[512];
                    snprintf(key, sizeof key, "curve:%s", id(curve));
                    if (!get(map, key))
                        setstr(map, key, id(c));
                    setstr(curve, "id", text(map, key));
                    setnum(curve, "cx", num(curve, "cx") + delta.x);
                    setnum(curve, "cy", num(curve, "cy") + delta.y);
                }
            } else if (find_id(get(p, "roomTags"), id(c)) == c)
                translate_body(c, delta);
            else
                ok = translate(c, delta, 0, v(0, 0));
            const char *layer = text(get(get(clip, "objectLayers"), groups[g]), id(o));
            if (*layer)
                assign_layer(c, layer);
            if (!ok || !toggle_selection(c)) {
                ok = false;
                break;
            }
        }
    }
    for (int i = 0; i < selection_count(); i++) {
        Json *o = selected_at(i), *h = get(o, "host");
        if (is(o, "kind", "label")) {
            Json *target = get(o, "target");
            const char *type = text(target, "type");
            Json *links = *type ? NULL : map;
            for (int j = 0; *type && j < COUNT(groups); j++) {
                const char *group = groups[j];
                if (SAME(type, entity_type(group)) || SAME(type, group) ||
                    (SAME(type, "mepRun") && SAME(group, "mepRuns"))) {
                    links = get(typed, group);
                    break;
                }
            }
            const char *replacement = text(links, id(target));
            if (*replacement)
                setstr(target, "id", replacement);
        }
        if (get(o, "anchors") && SAME(entity_group(p, o), "dimensions")) {
            for (int j = count(get(o, "anchors")) - 1; j >= 0; j--) {
                Json *a = at(get(o, "anchors"), j);
                if (!a || a->kind != OBJECT)
                    continue;
                const char *key = get(a, "w") ? "w" : get(a, "o") ? "o" : "id";
                Json *links = get(a, "w")          ? walls
                              : is(a, "k", "obj")  ? items
                              : is(a, "k", "open") ? openings
                              : is(a, "k", "cad")  ? get(typed, "cadShapes")
                                                   : map;
                const char *replacement = text(links, text(a, key));
                if (*replacement)
                    setstr(a, key, replacement);
                else
                    dim_set_option(o, "anchors", j, NULL);
            }
        }
        if (!*id(h))
            continue;
        const char *new_id = text(items, id(h));
        if (*new_id) {
            setstr(h, "id", new_id);
            setxy(h, xy(o));
        } else
            unset(o, "host");
    }
    // Imported IDs may contain colons or appear in more than one object collection.
    // Resolve the longest matching owner before attaching its finish to each copy.
    Json *materials = get(clip, "materials");
    EACH (materials, i) {
        Json *m = at(materials, i);
        if (!m->key)
            continue;
        const char *owners[COUNT(groups)];
        int n = 0;
        size_t prefix = 0;
        EACH (typed, j) {
            Json *links = at(typed, j);
            EACH (links, k) {
                Json *a = at(links, k);
                size_t len = strlen(a->key);
                if (!len || len < prefix || strncmp(a->key, m->key, len) || m->key[len] != ':')
                    continue;
                if (len > prefix) {
                    n = 0;
                    prefix = len;
                }
                owners[n++] = str(a);
            }
        }
        const char *tail = m->key + prefix;
        for (int j = 0; j < n; j++) {
            size_t size = strlen(tail) + strlen(owners[j]) + 1;
            char *key = resize(NULL, size);
            snprintf(key, size, "%s%s", owners[j], tail);
            put(get(p, "materials"), key, copy(m));
            free(key);
        }
    }
    if (ok && num(clip, "instance") == app.doc.instance)
        paste_light_states(p, clip, items);
    drop(working);
    drop(typed);
    drop(map);
    if (!ok)
        select_one(NULL);
    return ok;
}
