#include "desktop.h"

static void measure_preview(void *ctx, V3 a, V3 b, V3 c, uint32_t rgb) {
    SpecPreview *p = ctx;
    V3 q[] = {a, b, c};
    (void)rgb;
    for (int i = 0; i < 3; i++) {
        if (!isfinite(q[i].x + q[i].y + q[i].z))
            continue;
        if (!p->ground.valid)
            p->low = p->high = q[i].y;
        p->low = fmin(p->low, q[i].y);
        p->high = fmax(p->high, q[i].y);
        include(&p->ground, v(q[i].x, q[i].z));
    }
}
void preview_dispose(SpecPreview *p) {
    drop(p->plan);
    drop(p->hosts);
    p->plan = p->hosts = NULL;
}
void preview_reset(SpecPreview *p) {
    p->pan = v(0, 0);
    p->scale = 1;
    Json *item = at(get(p->plan, "objects"), 0), *w = at(get(p->plan, "walls"), 0);
    double rotation = item ? num(item, "rotation") : w ? atan2(vec(w).y, vec(w).x) : 0;
    p->yaw = atan(.8) - rotation;
    p->pitch = atan2(.55, hypot(1, .8));
}

static RoomSection room_section(Json *model, Faces *rooms, int index) {
    Json *l = at(get(model, "levels"), app.level), *above = at(get(model, "levels"), app.level + 1);
    Json *t = rooms->room[index].tag, *c = get(t, "ceiling");
    const char *kind = room_kind(app.lib, model, t);
    const char *type = SAME(kind, "exterior") || SAME(kind, "attic") ? "none" : text(c, "type");
    RoomSection d = {.valid = true,
                     .below = app.level > 0,
                     .above = above != NULL,
                     .base = num(l, "elevation"),
                     .floor = room_floor_offset(t),
                     .floor_finish = number(get(t, "structure"), "floorFinish", .75),
                     .ceiling = ceiling_base(rooms, index, num(l, "height")),
                     .finish = number(c, "finish", .5),
                     .depth = joist_stock(model, l, true)->depth,
                     .platform = fmax(1, num(above, "floorThickness"))};
    snprintf(d.type, sizeof d.type, "%s", *type ? type : "flat");
    d.slab = d.below ? fmax(0, num(l, "floorThickness") - d.floor_finish) : 4;
    d.upper = num(above, "elevation") - d.base;
    d.peak = ceiling_peak(app.lib, model, app.level, rooms, index);
    if (d.peak > 0)
        d.ceiling = fmin(d.peak, d.ceiling);
    else
        d.peak = d.ceiling;
    d.drop = SAME(type, "tray") ? number(c, "trayRise", 12) : number(c, "beamDepth", 6);
    return d;
}
static void include_rooms(Json *ids, SpecPreview *p) {
    Faces rooms = detect(p->plan, level_id());
    for (int i = 0; i < rooms.n; i++) {
        Room *r = rooms.room + i;
        if ((!r->tag || !get(ids, id(r->tag))) && !(room_selected(room_at(&app.faces, r->label))))
            continue;
        if (selection_count() == 1)
            p->room = room_section(p->plan, &rooms, i);
        for (int j = 0; j < r->n; j++) {
            Json *w = rooms.edge[r->edges[j] / 2].wall;
            setbool(ids, id(w), true);
            include(&p->flat, r->p[j]);
        }
    }
    free_faces(&rooms);
}
static void keep_id(Json *ids, const char *key) {
    if (*key && !get(ids, key))
        setbool(ids, key, false);
}

// Take ownership of the trial plan. Keep only the selection, its host geometry
// and the definitions required to build it. The working plan is never pruned.
static bool measure_model(SpecPreview *p);
bool preview_scene(SpecPreview *p, Json *model, Json *hosts) {
    preview_dispose(p);
    *p = (SpecPreview){.plan = model, .hosts = hosts};
    return measure_model(p);
}
bool preview_model(SpecPreview *p, Json *model) {
    if (!model || model == plan())
        return false;
    preview_dispose(p);
    p->plan = model;
    p->ground = p->flat = (Bounds){0};
    p->hosts = node(OBJECT);
    p->frame = false;
    Json *ids = node(OBJECT);
    p->room = (RoomSection){0};
    bool terrain = false, room = false, base = false, generated = false;
    for (int i = 0; i < selection_count(); i++) {
        Json *o = selected_at(i);
        const char *group = entity_group(plan(), o);
        if (SAME(group, "roomTags"))
            room = true;
        if (SAME(group, "foundation")) {
            base = true;
            Json *f = get(model, "foundation");
            generated = is(f, "type", "piers") || is(f, "type", "slab");
            // Generated pads and slab edges still need the first floor footprint.
            const char *level = id(generated ? site_floor(model) : foundation_level(model));
            Json *groups[] = {get(model, "walls"), get(model, "roomTags"), get(model, "slabs")};
            for (int g = 0; g < COUNT(groups); g++)
                EACH (groups[g], j) {
                    Json *part = at(groups[g], j);
                    if (is(part, "levelId", level) && (g != 2 || flag(part, "hole")))
                        setbool(ids, id(part), !generated);
                }
        }
        if (SAME(group, "terrain") || SAME(group, "points") || SAME(group, "lines") || SAME(group, "breaks") ||
            SAME(group, "modifiers"))
            terrain = true;
        if (SAME(group, "framingMembers"))
            p->frame = true;
        if (*id(o))
            setbool(ids, id(o), true);
        if (get(o, "curve")) {
            Json *walls = get(model, "walls");
            EACH (walls, k)
                if (is(get(at(walls, k), "curve"), "id", id(get(o, "curve"))))
                    setbool(ids, id(at(walls, k)), true);
        }
        if (get(o, "wallId")) {
            keep_id(ids, text(o, "wallId"));
            if (SAME(group, "openings"))
                setbool(p->hosts, text(o, "wallId"), true);
        }
        keep_id(ids, text(o, "from"));
        keep_id(ids, text(o, "to"));
        keep_id(ids, text(o, "planeId"));
        keep_id(ids, text(o, "dormerId"));
    }
    // Update linked openings and dormer planes after trimming the trial plan.
    // A host preview needs its openings, and an opening needs its own host.
    Json *links[] = {get(model, "dormers"), get(model, "skylights")};
    bool refresh_roof = false;
    for (int k = 0; k < COUNT(links); k++)
        EACH (links[k], j) {
            Json *child = at(links[k], j);
            const char *parent = text(child, "planeId");
            if (!get(ids, id(child)) && !flag(ids, parent))
                continue;
            keep_id(ids, id(child));
            keep_id(ids, parent);
            refresh_roof = true;
            if (!k && !*surface_override(model, child, "walls") && is(child, "levelId", level_id()))
                assign_surface(model, child, "walls", exterior_finish(app.lib, plan(), &app.faces));
        }
    if (room)
        include_rooms(ids, p);
    for (int i = count(p->hosts) - 1; i >= 0; i--)
        if (flag(ids, at(p->hosts, i)->key))
            remove_at(p->hosts, i);
    isolate_entities(model, ids);
    drop(ids);
    if (refresh_roof && !refresh_children(model))
        return false;
    if (!terrain)
        unset(model, "terrain");
    Json *foundation = get(model, "foundation");
    if (!base && (is(foundation, "type", "slab") || is(foundation, "type", "piers")))
        setbool(foundation, "built", false);
    unset(model, "objectLayers");
    unset(model, "activeLayerSet");
    unset(model, "renderViews");
    unset(model, "rendering");
    Json *show = put(model, "layers3d", node(OBJECT));
    if (generated) {
        setbool(show, "walls", false);
        setbool(show, "floors", false);
        setbool(show, "ceilings", false);
    }
    setbool(show, "plumbing", true);
    setbool(show, "hvac", true);
    setbool(show, "framing", p->frame);

    return measure_model(p);
}
static bool measure_model(SpecPreview *p) {
    Json *model = p->plan;
    Scene s = {.lib = app.lib,
               .plan = model,
               .triangle = measure_preview,
               .glass = measure_preview,
               .user = p,
               .framing = p->frame,
               .opening_hosts = p->hosts};
    scene_build(&s);
    if (p->ground.valid) {
        include(&p->flat, p->ground.lo);
        include(&p->flat, p->ground.hi);
    }
    if (!p->flat.valid)
        p->flat = bounds(model, level_id());
    if (!p->flat.valid)
        p->flat = selection_bounds();
    if (p->scale <= 0)
        preview_reset(p);
    return p->flat.valid;
}

static void paint_plan(SpecPreview *p, HDC dc, RECT r) {
    app.view = PLAN_VIEW;
    app.ghost = app.above = app.tiled = false;
    app.tool = SELECT_TOOL;
    app.thin_lines = !p->weights;
    app.faces = detect(plan(), level_id());
    V extent = sub(p->flat.hi, p->flat.lo);
    app.zoom =
        clamp(fmin(app.width / fmax(4, extent.x), app.height / fmax(4, extent.y)) * .75 * p->scale, .001, 2000);
    app.center = sub(mul(add(p->flat.hi, p->flat.lo), .5), mul(p->pan, 1 / app.zoom));
    int saved = SaveDC(dc);
    IntersectClipRect(dc, r.left, r.top, r.right, r.bottom);
    OffsetViewportOrgEx(dc, r.left, r.top, NULL);
    render_plan(dc);
    RestoreDC(dc, saved);
    free_faces(&app.faces);
}

static void band(HDC dc, int x0, int y0, int x1, int y1, COLORREF color0) {
    SetDCBrushColor(dc, color0);
    if (y1 > y0)
        Rectangle(dc, x0, y0, x1, y1);
}
static void section_dim(HDC dc, int x, int y0, int y1, bool rough, double value, Json *p) {
    if (y1 - y0 < 12)
        return;
    MoveToEx(dc, x, y0, NULL);
    LineTo(dc, x, y1);
    POINT a[] = {{x - 3, y0 + 6}, {x, y0}, {x + 3, y0 + 6}}, b[] = {{x - 3, y1 - 6}, {x, y1}, {x + 3, y1 - 6}};
    Polyline(dc, a, 3);
    Polyline(dc, b, 3);
    char buf[64];
    wchar_t caption[64];
    plan_length(buf, value, p);
    wide(caption, COUNT(caption), buf);
    int mid = (y0 + y1) / 2;
    RECT title = {rough ? x + 7 : x - 130, mid - 18, rough ? x + 105 : x - 7, mid};
    UINT flags = DT_VCENTER | DT_SINGLELINE | (rough ? DT_LEFT : DT_RIGHT);
    DrawTextW(dc, rough ? L"R" : L"F", 1, &title, flags);
    OffsetRect(&title, 0, 18);
    DrawTextW(dc, caption, -1, &title, flags | DT_END_ELLIPSIS);
}
static bool paint_room_section(SpecPreview *p, HDC dc, RECT r) {
    RoomSection d = p->room;
    if (!d.valid)
        return false;
    int saved = SaveDC(dc);
    if (!saved)
        return false;
    COLORREF bg = ui_palette.field, ink = ui_palette.text, mark = ui_palette.accent;
    if (bg == ink) {
        bg = GetSysColor(COLOR_WINDOW);
        ink = GetSysColor(COLOR_WINDOWTEXT);
        mark = GetSysColor(COLOR_HIGHLIGHT);
    }
    if (p->monochrome) {
        bg = grayscale(bg);
        ink = grayscale(ink);
        mark = ink;
    }
    IntersectClipRect(dc, r.left, r.top, r.right, r.bottom);
    SelectObject(dc, GetStockObject(DC_BRUSH));
    SetDCBrushColor(dc, bg);
    FillRect(dc, &r, (HBRUSH)GetStockObject(DC_BRUSH));
    double k = fmin((r.right - r.left) / 356., (r.bottom - r.top) / 248.) * p->scale;
    SetMapMode(dc, MM_ANISOTROPIC);
    SetWindowExtEx(dc, 356, 248, NULL);
    SetViewportExtEx(dc, (int)fmax(1, round(356 * k)), (int)fmax(1, round(248 * k)), NULL);
    SetViewportOrgEx(dc, (int)round((r.right + r.left) * .5 - 178 * k + p->pan.x),
                     (int)round((r.bottom + r.top) * .5 - 124 * k + p->pan.y), NULL);
    SelectObject(dc, GetStockObject(DC_PEN));
    SetDCPenColor(dc, ink);
    SetBkMode(dc, TRANSPARENT);
    SetTextColor(dc, ink);
    LOGFONTW lf = {0};
    GetObjectW(app.font ? app.font : GetStockObject(DEFAULT_GUI_FONT), sizeof lf, &lf);
    lf.lfHeight = -15;
    lf.lfWidth = 0;
    HFONT font = CreateFontIndirectW(&lf);
    if (font)
        SelectObject(dc, font);
    COLORREF structure = blend_color(bg, ink, .14), finish = blend_color(bg, mark, .64);
    bool vault = SAME(d.type, "vaulted"), cathedral = SAME(d.type, "cathedral");
    double top = fmax(d.peak + d.depth + 4, d.above ? d.upper + 12 : d.ceiling);
    double bottom = d.floor - d.floor_finish - d.slab - (d.below ? 12 : 5);
    double factor = 214. / fmax(1, top - bottom);
    int floor0 = (int)round(231 - (d.floor - bottom) * factor),
        subfloor = floor0 + (int)fmax(3, round(d.floor_finish * factor));
    int plate = (int)round(231 - (d.ceiling - bottom) * factor),
        peak = (int)round(231 - (d.peak - bottom) * factor);
    int ceiling = plate + (int)fmax(3, round(d.finish * factor)),
        under = subfloor + (int)fmax(3, round(d.slab * factor));
    band(dc, 22, subfloor, 234, under, d.below ? structure : blend_color(bg, ink, .34));
    band(dc, 34, floor0, 222, subfloor + 1, finish);
    if (d.below) {
        MoveToEx(dc, 22, under + 6, NULL);
        LineTo(dc, 234, under + 6);
    }
    band(dc, 22, vault ? peak : plate, 34, subfloor + 1, structure);
    band(dc, 222, plate, 234, subfloor + 1, structure);
    if (SAME(d.type, "none")) {
        RECT message = {34, plate, 222, floor0};
        DrawTextW(dc, L"No ceiling", -1, &message, DT_VCENTER | DT_CENTER | DT_SINGLELINE);
    } else if (vault || cathedral) {
        POINT slope[] = {{34, vault ? peak : plate},
                         {128, cathedral ? peak : (peak + plate) / 2},
                         {222, plate},
                         {222, ceiling},
                         {128, (cathedral ? peak : (peak + plate) / 2) + ceiling - plate},
                         {34, (vault ? peak : plate) + ceiling - plate}};
        SetDCBrushColor(dc, finish);
        Polygon(dc, slope, COUNT(slope));
    } else {
        if (!d.above)
            band(dc, 22, peak - (int)fmax(3, round(d.depth * factor)), 234, peak, structure);
        int drop = (int)clamp(round(d.drop * factor), 4, fmax(4, floor0 - ceiling - 6));
        if (SAME(d.type, "tray")) {
            int mid = peak + ceiling - plate;
            POINT tray[] = {{34, mid + drop}, {75, mid + drop},  {75, mid},
                            {181, mid},       {181, mid + drop}, {222, mid + drop}};
            band(dc, 75, peak, 182, mid + 1, finish);
            Polyline(dc, tray, COUNT(tray));
        } else {
            band(dc, 34, plate, 222, ceiling + 1, finish);
            if (SAME(d.type, "coffered"))
                for (int x = 81; x < 222; x += 47)
                    band(dc, x - 4, ceiling, x + 4, ceiling + drop, finish);
        }
    }
    if (d.above) {
        int y = (int)round(231 - (d.upper - bottom) * factor);
        band(dc, 38, y, 234, y + (int)fmax(4, round(d.platform * factor)), structure);
        RECT label = {38, y - 20, 234, y};
        DrawTextW(dc, L"Floor above", -1, &label, DT_CENTER | DT_SINGLELINE | DT_VCENTER);
    }
    if (!SAME(d.type, "none")) {
        SetDCPenColor(dc, mark);
        section_dim(dc, 247, plate, subfloor, true, d.ceiling - d.floor + d.floor_finish, p->plan);
        section_dim(dc, 198, ceiling, floor0, false, d.ceiling - d.floor - d.finish, p->plan);
    }
    RestoreDC(dc, saved);
    if (font)
        DeleteObject(font);
    return true;
}

bool preview_paint(SpecPreview *p, HDC dc, RECT r) {
    int w = r.right - r.left, h = r.bottom - r.top;
    if (!p->plan || !dc || w < 2 || h < 2)
        return false;
    if (p->technique == 4)
        return paint_room_section(p, dc, r);
    if (!p->flat.valid)
        return false;
    App *saved = resize(NULL, sizeof *saved);
    *saved = app;
    select_one(NULL);
    app.doc.plan = p->plan;
    app.doc.terrain_cache = NULL;
    app.doc.schedule_cache = NULL;
    app.printing = true;
    app.width = w;
    app.height = h;
    app.monochrome = p->monochrome;
    app.lens = NULL;
    app.render_preview = NULL;
    app.preview_hosts = p->hosts;
    app.mep_xray = false;
    bool rendered = false;
    if (p->ground.valid && p->technique != 3) {
        app.view = p->frame ? FRAME_VIEW : ORBIT_VIEW;
        app.yaw = p->yaw;
        app.pitch = p->pitch;
        app.fov = 35;
        app.target = mul(add(p->ground.lo, p->ground.hi), .5);
        app.eye = (p->low + p->high) * .5;
        double radius = .5 * hypot(dist(p->ground.hi, p->ground.lo), p->high - p->low);
        app.distance = fmax(2.5, radius * 3.55 * fmax(1., (double)h / w) / p->scale);
        Json *opts = app.render_preview = node(OBJECT);
        setstr(opts, "technique", p->technique == 1 ? "lines" : p->technique == 2 ? "glass" : "standard");
        setstr(opts, "backgroundColor", "#ffffff");
        setbool(opts, "shadows", false);
        setbool(opts, "reflections", false);
        rendered = draw_camera(dc, r, NULL);
        drop(opts);
        app.render_preview = NULL;
    }
    if (!rendered)
        paint_plan(p, dc, r);
    drop(app.doc.schedule_cache);
    app = *saved;
    free(saved);
    return true;
}
