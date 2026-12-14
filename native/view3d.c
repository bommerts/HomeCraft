#include "desktop.h"
#include "layout.h"

bool init_gl(HDC dc, bool bitmap) {
    app.dc = dc;
    PIXELFORMATDESCRIPTOR desc = {0};
    desc.nSize = sizeof desc;
    desc.nVersion = 1;
    desc.dwFlags = PFD_SUPPORT_OPENGL | (bitmap ? PFD_DRAW_TO_BITMAP : PFD_DRAW_TO_WINDOW | PFD_DOUBLEBUFFER);
    desc.iPixelType = PFD_TYPE_RGBA;
    desc.cColorBits = 32;
    desc.cDepthBits = bitmap ? 16 : 24;
    desc.iLayerType = PFD_MAIN_PLANE;
    if (!dc)
        return false;
    if (!GetPixelFormat(dc)) {
        int format = ChoosePixelFormat(dc, &desc);
        if (!format || !SetPixelFormat(dc, format, &desc))
            return false;
    }
    app.rc = wglCreateContext(app.dc);
    if (!app.rc || !wglMakeCurrent(app.dc, app.rc))
        return false;
    app.room_cards = NULL;
    app.card_count = 0;
    app.texture_names = NULL;
    app.texture_count = 0;
    app.list = glGenLists(1);
    app.outline_list = 0;
    app.feature_list = 0;
    app.pane_list = 0;
    app.feature_limited = false;
    app.outline_selection = 0;
    glEnable(GL_DEPTH_TEST);
    glEnable(GL_NORMALIZE);
    glEnable(GL_COLOR_MATERIAL);
    glColorMaterial(GL_FRONT_AND_BACK, GL_AMBIENT_AND_DIFFUSE);
    glEnable(GL_LIGHTING);
    glEnable(GL_LIGHT0);
    glLightModeli(GL_LIGHT_MODEL_TWO_SIDE, GL_TRUE);
    const GLfloat diffuse[] = {.72f, .7f, .68f, 1}, ambient[] = {.57f, .57f, .59f, 1};
    glLightfv(GL_LIGHT0, GL_DIFFUSE, diffuse);
    glLightModelfv(GL_LIGHT_MODEL_AMBIENT, ambient);
    return true;
}
void release_texture_names(void) {
    if (app.pane_list)
        glDeleteLists(app.pane_list, 1);
    if (app.feature_list)
        glDeleteLists(app.feature_list, 1);
    if (app.outline_list)
        glDeleteLists(app.outline_list, 1);
    app.outline_list = 0;
    app.feature_list = 0;
    app.pane_list = 0;
    app.feature_limited = false;
    app.outline_selection = 0;
    free(app.room_cards);
    app.room_cards = NULL;
    app.card_count = 0;
    if (app.texture_count > 0)
        glDeleteTextures(app.texture_count, app.texture_names);
    free(app.texture_names);
    app.texture_names = NULL;
    app.texture_count = 0;
}
void release_gl(void) {
    invalidate_walk_map();
    mirrors_reset();
    if (app.rc) {
        release_texture_names();
        if (app.list)
            glDeleteLists(app.list, 1);
        wglMakeCurrent(NULL, NULL);
        wglDeleteContext(app.rc);
        app.rc = NULL;
    }
    if (app.dc) {
        if (app.gl)
            ReleaseDC(app.gl, app.dc);
        app.dc = NULL;
    }
}
enum { SOLID_LOOK, GHOST_LOOK, FIXTURE_LOOK, GROUND_LOOK, PIPE_LOOK, BORDER_LOOK };
typedef struct {
    V3 a, b, c;
    uint32_t rgba;
} Pane;
typedef struct Display {
    struct Display *ghost;
    Json *last_owner;
    int last_look;
    MaterialBook book;
    int active;
    bool begun, opaque, tinted;
    uint32_t clay, glass;
    double glass_opacity;
    bool outline, auto_member;
    const Timber *member;
    Timber proxy;
    Bounds bounds;
    double low, high;
    FeatureMesh edges, features;
    Pane *panes;
    int n_panes, pane_cap;
    bool lines, shell, skip, cached, transparent;
    Json *edge_owner, *edge_level;
    const char *special;
    uint32_t group;
} Display;

/* Upload once after compiling the list. Windows' OpenGL 1.1 implementation
   otherwise replays image conversion and mip generation for every orbit. */
static void upload_texture(MaterialMap *map) {
    if (!map->texture || !map->pixels)
        return;
    for (int i = 0; i < map->width * map->height; i++) {
        uint32_t c = map->pixels[i];
        map->pixels[i] = (c & 0xff00ff00u) | ((c >> 16) & 255u) | ((c & 255u) << 16);
    }
    glBindTexture(GL_TEXTURE_2D, map->texture);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR_MIPMAP_LINEAR);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_REPEAT);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_REPEAT);
    gluBuild2DMipmaps(GL_TEXTURE_2D, GL_RGBA, map->width, map->height, GL_RGBA, GL_UNSIGNED_BYTE, map->pixels);
}
static GLuint new_texture(void) {
    GLuint name = 0;
    glGenTextures(1, &name);
    if (name) {
        app.texture_names = resize(app.texture_names, ((size_t)app.texture_count + 1) * sizeof(GLuint));
        app.texture_names[app.texture_count++] = name;
    }
    return name;
}
static void bind_surface(Display *d, int index, MaterialMap *map) {
    if (d->begun)
        glEnd();
    if (map && !map->prepared && app.list && prepare_map(&d->book, index, plan(), 256, false)) {
        map->texture = new_texture();
    }
    if (map && map->texture) {
        glEnable(GL_TEXTURE_2D);
        glBindTexture(GL_TEXTURE_2D, map->texture);
    } else
        glDisable(GL_TEXTURE_2D);
    double gloss = map ? (1 - map->rough) * (.18 + .82 * map->metal) : 0;
    GLfloat spec[4] = {(GLfloat)gloss, (GLfloat)gloss, (GLfloat)gloss, 1};
    GLfloat emission[4] = {0, 0, 0, 1};
    if (map)
        for (int i = 0; i < 3; i++)
            emission[i] = (GLfloat)(map->glow * ((map->light >> (16 - 8 * i)) & 255) / 255.);
    glMaterialfv(GL_FRONT_AND_BACK, GL_EMISSION, emission);
    glMaterialfv(GL_FRONT_AND_BACK, GL_SPECULAR, spec);
    glMaterialf(GL_FRONT_AND_BACK, GL_SHININESS, map ? (GLfloat)(1 + 120 * (1 - map->rough)) : 0);
    glDepthMask(d->transparent ? GL_FALSE : GL_TRUE);
    if (d->transparent || (map && !d->opaque && (map->opacity < 1 || map->transmission > 0 || map->texture))) {
        glEnable(GL_BLEND);
        glBlendFunc(GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA);
        glEnable(GL_ALPHA_TEST);
        glAlphaFunc(GL_GREATER, .01f);
    } else {
        glDisable(GL_BLEND);
        glDisable(GL_ALPHA_TEST);
    }
    d->active = index;
    d->begun = true;
    glBegin(GL_TRIANGLES);
}
static void draw_vertex(MaterialMap *map, V3 pos, V3 normal, const V3 *q) {
    if (map && map->texture) {
        V uv = q ? card_uv(pos, normal, q[0], q[1], q[2]) : texture_uv(map, pos, normal);
        glTexCoord2d(uv.x, uv.y);
    }
    glVertex3d(pos.x, pos.y, pos.z);
}
/* Retain only visible creases and boundaries, suppressing diagonals shared
   by nearly coplanar triangles. Limit temporary storage on dense imports. */
static uint64_t selected_key(void) {
    uint64_t key = 0;
    for (int i = 0; i < selection_count(); i++)
        key = (key ^ (uintptr_t)selected_at(i)) * 1099511628211ull;
    return key;
}
static bool member_selected(const Display *d) {
    const Timber *m = d->member;
    if (!m)
        return false;
    if (m->source)
        return selected(m->source);
    if (!d->auto_member || d->proxy.parent != m->parent || !SAME(d->proxy.role, m->role))
        return false;
    V3 a = plus(m->a, times(d->proxy.a, -1)), b = plus(m->b, times(d->proxy.b, -1));
    return dot3(a, a) + dot3(b, b) < .00001;
}
static void collect_edges(Display *d, V3 a, V3 b, V3 c) {
    V3 q[] = {a, b, c};
    for (int i = 0; i < 3; i++) {
        V3 x = q[i];
        if (!d->bounds.valid)
            d->low = d->high = x.y;
        include(&d->bounds, v(x.x, x.z));
        d->low = fmin(d->low, x.y);
        d->high = fmax(d->high, x.y);
    }
    if (d->edges.n < 43690)
        edge_triangle(&d->edges, a, b, c, 0);
}
static void draw_edge(void *arg, V3 a, V3 b) {
    if (arg) {
        int *n = arg;
        if (*n >= 1000000) {
            app.feature_limited = true;
            return;
        }
        (*n)++;
    }
    glVertex3d(a.x, a.y, a.z);
    glVertex3d(b.x, b.y, b.z);
}
// Share the line treatment with the depth-buffer fallback for very large plans.
DrawingEdges drawing_edges(int mode, Json *o) {
    bool overlay = mode == SHADED || mode == CLAY || mode == R_DUO || mode == R_WATER;
    bool hand = mode == R_HAND || (overlay && flag(o, "handDrawnOnTop"));
    uint32_t ink = hand                ? color(text(o, "hdColor"), 0x2b2b2b)
                   : mode == R_GLASS   ? ((color(text(o, "glassColor"), 0x7fa6cf) & 0xfefefe) >> 1)
                   : mode == R_WATER   ? 0x4a4339
                   : mode == CLAY      ? 0xa39d92
                   : mode == LINE_MODE ? 0x1a1a1a
                                       : 0x202020;
    double alpha = hand              ? (mode == R_HAND ? .92 : .8)
                   : mode == R_WATER ? .72 * clamp(num(o, "watercolorEdges"), 0, 1)
                   : mode == R_TECH || mode == CLAY || mode == R_GLASS || mode == LINE_MODE ? 1
                                                                                            : 0;
    return (DrawingEdges){hand, ink, alpha, clamp(num(o, hand ? "hdThickness" : "lineWidth"), .5, 8)};
}
static bool shell_layer(const char *layer) {
    static const char *const names[] = {
        "walls",           "floors",       "ceilings",     "roof",          "roofs",
        "foundation",      "foundations",  "framing",      "doors",         "windows",
        "stairs",          "railings",     "decks",        "porches",       "columns",
        "beams",           "structure",    "soffits",      "moldings",      "trim",
        "gutters",         "fascia",       "skylights",    "dormers",       "chimneys",
        "ceiling-framing", "roof-framing", "wall-framing", "floor-framing", "corner-trim",
        "ceiling-planes",  "slabs",        "wall-regions"};
    for (int i = 0; i < COUNT(names); i++)
        if (SAME(layer, names[i]))
            return true;
    return false;
}
static uint32_t hash_text(uint32_t h, const char *s) {
    while (*s)
        h = (h ^ (unsigned char)*s++) * 16777619u;
    return h;
}
static void edge_layer(Display *d, FinishRef *ref) {
    Json *owner = ref ? ref->owner : NULL, *level = ref ? ref->level : NULL;
    const char *special = NULL;
    if (ref) {
        if (SAME(ref->slot, "ceiling"))
            special = "ceilings";
        else if (SAME(ref->slot, "floor") || SAME(ref->slot, "structure"))
            special = "floors";
        else if (SAME(ref->slot, "ground"))
            special = "ground";
    }
    if (d->cached && owner == d->edge_owner && level == d->edge_level && special == d->special)
        return;
    d->cached = true;
    d->edge_owner = owner;
    d->edge_level = level;
    d->special = special;
    const char *layer = special ? special : owner ? object_layer(plan(), owner, default_layer(owner)) : "";
    d->shell = shell_layer(layer);
    d->skip =
        SAME(layer, "terrain") || SAME(layer, "ground") || SAME(layer, "site-ground") || SAME(layer, "water");
    d->group = hash_text(hash_text(0x811c9dc5, layer) * 16777619u, level ? id(level) : text(owner, "levelId"));
}
static void record_features(Display *d, Json *o) {
    FeatureMesh *mesh = &d->features;
    if (!mesh->n)
        return;
    DrawingEdges style = drawing_edges(app.mode, o);
    bool hand = style.hand;
    int n = 0;
    EdgeSketch pen = {
        num(o, "hdExtend"), num(o, "hdAmplitude"), num(o, "hdFrequency"), mesh->hash, draw_edge, &n};
    app.feature_list = glGenLists(1);
    if (!app.feature_list) {
        feature_edges(mesh, NULL, NULL);
        return;
    }
    glNewList(app.feature_list, GL_COMPILE);
    glPushAttrib(GL_ALL_ATTRIB_BITS);
    glDisable(GL_LIGHTING);
    glDisable(GL_TEXTURE_2D);
    glDisable(GL_ALPHA_TEST);
    glEnable(GL_BLEND);
    glBlendFunc(GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA);
    glDepthFunc(GL_LEQUAL);
    glDepthMask(GL_FALSE);
    /* Allow for rounding on 16-bit offscreen depth buffers. */
    glDepthRange(0, 1 - (hand ? .00008 : .000025));
    uint32_t ink = style.ink;
    glColor4ub((GLubyte)(ink >> 16), (GLubyte)(ink >> 8), (GLubyte)ink, (GLubyte)(255 * style.alpha));
    glLineWidth((GLfloat)style.width);
    glBegin(GL_LINES);
    if (hand)
        feature_edges(mesh, sketch_edge, &pen);
    else
        feature_edges(mesh, draw_edge, &n);
    glEnd();
    glPopAttrib();
    glEndList();
    app.feature_limited |= mesh->limited;
}
static void ghost_edges(Display *d) {
    if (!d->edges.n)
        return;
    glDisable(GL_LIGHTING);
    glDisable(GL_TEXTURE_2D);
    glDisable(GL_ALPHA_TEST);
    glDepthMask(GL_FALSE);
    glEnable(GL_BLEND);
    glBlendFunc(GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA);
    glLineWidth(1);
    glColor4ub(111, 122, 135, 102);
    glBegin(GL_LINES);
    feature_edges(&d->edges, draw_edge, NULL);
    glEnd();
}
static void record_outline(Display *d) {
    if (!d->edges.n)
        return;
    app.outline_list = glGenLists(1);
    if (app.outline_list) {
        glNewList(app.outline_list, GL_COMPILE);
        glPushAttrib(GL_ALL_ATTRIB_BITS);
        glDisable(GL_LIGHTING);
        glDisable(GL_DEPTH_TEST);
        glDisable(GL_TEXTURE_2D);
        glEnable(GL_BLEND);
        glBlendFunc(GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA);
        glLineWidth(1.5f);
        COLORREF ink = drawing_colors(app.prefs).line;
        glColor4ub(GetRValue(ink), GetGValue(ink), GetBValue(ink), 235);
        glBegin(GL_LINES);
        feature_edges(&d->edges, draw_edge, NULL);
        glColor4ub(GetRValue(ink), GetGValue(ink), GetBValue(ink), 140);
        V3 box[8];
        for (int i = 0; i < 8; i++) {
            box[i] =
                (V3){(i & 1) ? d->bounds.hi.x + .5 : d->bounds.lo.x - .5, (i & 2) ? d->high + .5 : d->low - .5,
                     (i & 4) ? d->bounds.hi.y + .5 : d->bounds.lo.y - .5};
            for (int bit = 1; bit <= 4; bit *= 2)
                if (i & bit) {
                    V3 j = box[i ^ bit];
                    glVertex3d(box[i].x, box[i].y, box[i].z);
                    glVertex3d(j.x, j.y, j.z);
                }
        }
        glEnd();
        glPopAttrib();
        glEndList();
    } else
        feature_edges(&d->edges, NULL, NULL);
}

static int xray_look(Display *d, FinishRef *ref, uint32_t code) {
    if (code & XRAY_OUTLINE)
        return BORDER_LOOK;
    if (code & XRAY_RUN)
        return PIPE_LOOK;
    if (ref && SAME(ref->slot, "ground"))
        return GROUND_LOOK;
    Json *owner = ref ? ref->owner : NULL;
    if (!owner)
        return GHOST_LOOK;
    if (owner != d->last_owner) {
        d->last_owner = owner;
        d->last_look = GHOST_LOOK;
        if (get(owner, "catalogId")) {
            Json *it = definition(app.lib, owner);
            if (get(it, "mep"))
                d->last_look = SOLID_LOOK;
            else if (get(it, "fixtureProfile") || get(it, "gasProfile") || cabinet_type(owner)) {
                Json *ports = mep_ports(plan(), owner);
                if (count(ports))
                    d->last_look = FIXTURE_LOOK;
                drop(ports);
            }
        }
    }
    return d->last_look;
}
static void bind_xray(Display *d, int look) {
    if (d->begun)
        glEnd();
    glDisable(GL_LIGHTING);
    glDisable(GL_TEXTURE_2D);
    glDisable(GL_ALPHA_TEST);
    if (look == BORDER_LOOK) {
        glEnable(GL_CULL_FACE);
        glCullFace(GL_FRONT);
    } else
        glDisable(GL_CULL_FACE);
    if (look == GHOST_LOOK || look == FIXTURE_LOOK) {
        glDepthMask(GL_FALSE);
        glEnable(GL_BLEND);
        glBlendFunc(GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA);
    } else {
        glDepthMask(GL_TRUE);
        glDisable(GL_BLEND);
    }
    d->active = -1 - look;
    d->begun = true;
    glBegin(GL_TRIANGLES);
}
/* Translucent panes must be composited after the opaque surfaces and sky.
   Keeping them separate also lets hidden-line depth tests see through them. */
static bool save_pane(Display *d, V3 a, V3 b, V3 c, uint32_t rgb, const MaterialMap *map) {
    if (d->n_panes >= 262144)
        return false;
    if (d->n_panes == d->pane_cap) {
        d->pane_cap = d->pane_cap ? 2 * d->pane_cap : 128;
        d->panes = resize(d->panes, (size_t)d->pane_cap * sizeof *d->panes);
    }
    double alpha = .3;
    if (app.mode == R_GLASS) {
        rgb = d->glass;
        alpha = d->glass_opacity;
    } else if (app.mode == R_HAND) {
        rgb = 0xeef3f8;
        alpha = .25;
    } else if (app.mode == LINE_MODE || app.mode == R_TECH)
        rgb = 0xdde8f2;
    else if (app.mode == CLAY)
        rgb = 0xe6eef3;
    else if (map)
        alpha = map->opacity * (1 - map->transmission * .7);
    d->panes[d->n_panes++] =
        (Pane){a, b, c, (rgb & 0xffffff) | ((uint32_t)clamp(round(alpha * 255), 0, 255) << 24)};
    return true;
}
static void record_panes(Display *d) {
    if (!d->n_panes)
        return;
    app.pane_list = glGenLists(1);
    if (app.pane_list) {
        glNewList(app.pane_list, GL_COMPILE);
        glPushAttrib(GL_ALL_ATTRIB_BITS);
        glDisable(GL_LIGHTING);
        glDisable(GL_TEXTURE_2D);
        glDisable(GL_ALPHA_TEST);
        glEnable(GL_BLEND);
        glBlendFunc(GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA);
        glDepthMask(GL_FALSE);
        glBegin(GL_TRIANGLES);
        for (int i = 0; i < d->n_panes; i++) {
            const Pane *p = d->panes + i;
            uint32_t ink = p->rgba;
            glColor4ub((GLubyte)(ink >> 16), (GLubyte)(ink >> 8), (GLubyte)ink, (GLubyte)(ink >> 24));
            glVertex3d(p->a.x, p->a.y, p->a.z);
            glVertex3d(p->b.x, p->b.y, p->b.z);
            glVertex3d(p->c.x, p->c.y, p->c.z);
        }
        glEnd();
        glPopAttrib();
        glEndList();
    }
    free(d->panes);
}
static void triangle(void *arg, V3 a, V3 b, V3 c, uint32_t rgb) {
    Display *d = arg;
    uint32_t code = rgb;
    FinishRef *ref = NULL;
    int index = -1;
    bool active = d->outline && member_selected(d);
    if (rgb & CUT_FACE) {
        section_vertex(a);
        section_vertex(b);
        section_vertex(c);
        rgb = 0x393633;
    }
    if ((rgb & SURFACE_CODE) && SURFACE_INDEX(rgb) < d->book.count) {
        ref = d->book.refs + SURFACE_INDEX(rgb);
        if (d->outline && selected(ref->owner))
            active = true;
        rgb = ref->rgb;
        if (app.mode != CLAY && app.mode != LINE_MODE && app.mode != R_GLASS && app.mode != R_TECH &&
            app.mode != R_HAND)
            index = ref->map;
    }
    int look = d->ghost ? xray_look(d, ref, code) : SOLID_LOOK;
    if (look)
        index = -1 - look;
    MaterialMap *map = index >= 0 ? d->book.maps + index : NULL;
    if (mirror_surface(map))
        mirror_face(a, b, c);
    MaterialMap *original = ref && ref->map >= 0 ? d->book.maps + ref->map : NULL;
    bool glass = (ref && SAME(ref->slot, "glass")) ||
                 (original && (original->transmission > .3 || original->opacity < .65));
    if (d->lines) {
        edge_layer(d, ref);
        if (!d->skip && !glass)
            edge_triangle(&d->features, a, b, c, d->group);
    }
    bool transparent = app.mode == R_GLASS ? (d->shell || glass) : !look && !d->opaque && glass;
    if (active && look != BORDER_LOOK)
        collect_edges(d, a, b, c);
    if (transparent && !d->ghost && save_pane(d, a, b, c, rgb, original))
        return;
    if (!d->begun || index != d->active || d->transparent != transparent) {
        d->transparent = transparent;
        if (look)
            bind_xray(d, look);
        else {
            if (d->ghost) {
                if (d->begun)
                    glEnd();
                d->begun = false;
                glEnable(GL_LIGHTING);
                glDisable(GL_CULL_FACE);
                glDepthMask(GL_TRUE);
            }
            bind_surface(d, index, map);
        }
    }
    V3 normal = normalized(normal3(plus(b, times(a, -1)), plus(c, times(a, -1))));
    if (look == GHOST_LOOK && d->ghost->edges.n < 43690 && (!ref || !get(ref->owner, "catalogId")))
        collect_edges(d->ghost, a, b, c);
    glNormal3d(normal.x, normal.y, normal.z);
    if (look == GHOST_LOOK)
        rgb = 0xc4cad2;
    else if (look == FIXTURE_LOOK)
        rgb = 0xf4f5f7;
    else if (look == GROUND_LOOK)
        rgb = 0xe3e6e1;
    else if (look == PIPE_LOOK || look == BORDER_LOOK) {
        if (ref)
            rgb = color(text(run_info(ref->owner), "color"), rgb);
        if (look == BORDER_LOOK)
            rgb = ((rgb & 0xfefefe) >> 1);
    } else if (transparent && app.mode == CLAY)
        rgb = 0xe6eef3;
    else if (transparent && app.mode == R_TECH)
        rgb = 0xdde8f2;
    else if (app.mode == CLAY)
        rgb = d->tinted ? rgb : d->clay;
    else if (app.mode == R_HAND)
        rgb = 0xfdfbf6;
    else if (app.mode == LINE_MODE || app.mode == R_TECH) {
        if (glass)
            rgb = 0x9fb6c9;
        else if (original && original->glow > 0)
            rgb = 0xfff6dc;
        else if (ref && SAME(ref->slot, "ground"))
            rgb = 0xf3f2ed;
    } else if (app.mode == R_GLASS)
        rgb = transparent ? d->glass : ((d->glass & 0xfcfcfc) >> 2) + 0xbfbfbf;
    else if (map && map->texture)
        rgb = 0xffffff;
    double opacity = look == GHOST_LOOK     ? .13
                     : look == FIXTURE_LOOK ? .42
                     : look                 ? 1
                     : app.mode == R_GLASS  ? (transparent ? d->glass_opacity : 1)
                     : transparent && !map  ? .3
                     : map && !d->opaque    ? map->opacity * (1 - map->transmission * .7)
                                            : 1;
    glColor4ub((GLubyte)(rgb >> 16), (GLubyte)(rgb >> 8), (GLubyte)rgb,
               (GLubyte)clamp(round(255 * opacity), 0, 255));
    V3 vertices[] = {a, b, c};
    const V3 *q = map && map->flame ? vertices : NULL;
    draw_vertex(map, a, normal, q);
    draw_vertex(map, b, normal, q);
    draw_vertex(map, c, normal, q);
}
void clear_camera(void) {
    drop(app.lens);
    app.lens = NULL;
    app.camera_moved = false;
    app.focus_length = 0;
    app.fit_aspect = 0;
    app.fit_box = (ViewBox){0};
}
bool orthographic_view(void) {
    return app.view == ISO_VIEW || app.view == FRONT_VIEW || app.view == SIDE_VIEW ||
           ((app.view == FRAME_VIEW || app.view == FLOOR_VIEW) && is(app.lens, "kind", "orthographic"));
}
Json *current_camera(void) {
    return *id(app.lens) ? find_id(get(plan(), "cameras"), id(app.lens)) : NULL;
}
typedef struct {
    ViewBox house, contents;
    ViewBox *current;
} MeasureView;
typedef struct {
    V3 target;
    double distance, yaw, pitch;
} Overview;
static void view_vertex(ViewBox *box, V3 a) {
    if (!isfinite(a.x) || !isfinite(a.y) || !isfinite(a.z))
        return;
    if (!box->valid) {
        box->lo = box->hi = a;
        box->valid = true;
    } else {
        box->lo = (V3){fmin(box->lo.x, a.x), fmin(box->lo.y, a.y), fmin(box->lo.z, a.z)};
        box->hi = (V3){fmax(box->hi.x, a.x), fmax(box->hi.y, a.y), fmax(box->hi.z, a.z)};
    }
}
static void measure_part(void *ctx, Json *level, Json *owner, const char *layer) {
    (void)level;
    MeasureView *m = ctx;
    if (SAME(layer, "framing") || SAME(layer, "roof-framing"))
        m->house.has_frame = true;
    if (SAME(layer, "site") || SAME(layer, "terrain") || SAME(layer, "ground"))
        m->current = NULL;
    else if (get(owner, "catalogId") || SAME(layer, "windows") || SAME(layer, "doors"))
        m->current = &m->contents;
    else
        m->current = &m->house;
}
static void measure_vertex_range(void *ctx, V3 a, V3 b, V3 c, uint32_t rgb) {
    (void)rgb;
    MeasureView *m = ctx;
    if (!m->current || (m->current == &m->contents && m->house.valid))
        return;
    view_vertex(m->current, a);
    view_vertex(m->current, b);
    view_vertex(m->current, c);
}
static ViewBox overview_box(int view) {
    // Measure geometry in world coordinates, omitting the ground and 2D markup.
    // A standalone set of library objects is also a valid 3D model.
    MeasureView m = {0};
    m.current = &m.house;
    bool floor0 = view == FLOOR_VIEW;
    Scene s = {.lib = app.lib,
               .plan = plan(),
               .triangle = measure_vertex_range,
               .glass = measure_vertex_range,
               .user = &m,
               .part = measure_part,
               .framing = view == FRAME_VIEW,
               .only_level = floor0 ? level_id() : NULL,
               .omit_roofs = floor0,
               .skip_terrain = true};
    scene_build(&s);
    if (m.house.valid)
        return m.house;
    if (m.contents.valid)
        return m.contents;
    // Keep a reference when all building layers are hidden, or the level is empty.
    Json *walls = get(plan(), "walls"), *levels = get(plan(), "levels");
    EACH (walls, i) {
        Json *w = at(walls, i), *l = find_id(levels, text(w, "levelId"));
        double y = num(l, "elevation");
        V a = pt(w, "a"), b = pt(w, "b");
        view_vertex(&m.house, (V3){a.x, y, a.y});
        view_vertex(&m.house, (V3){b.x, y + number(w, "height", number(l, "height", 96)), b.y});
    }
    return m.house;
}
static Overview frame_box_view(ViewBox box, V3 direction, double fov, double aspect, bool ortho, bool floor0) {
    if (!box.valid) {
        if (!ortho && !floor0) {
            V3 home = {-300, 700, 1100};
            return (Overview){
                {0}, sqrt(dot3(home, home)), atan2(home.x, home.z), atan2(home.y, hypot(home.x, home.z))};
        }
        box = (ViewBox){{-120, 0, -120}, {120, 96, 120}, true};
    }
    V3 back = normalized(direction), right = normalized((V3){back.z, 0, -back.x});
    V3 up = normal3(back, right);
    Overview pose = {times(plus(box.lo, box.hi), .5), 1, atan2(back.x, back.z),
                     atan2(back.y, hypot(back.x, back.z))};
    aspect = fmax(.001, aspect);
    double half = clamp(fov, 5, 150) * PI / 360;
    if (floor0 && !ortho) {
        V3 diff = plus(box.hi, times(box.lo, -1));
        double r = fmax(120, sqrt(dot3(diff, diff)) * .5);
        pose.distance = .98 * r / sin(fmin(half, atan(tan(half) * aspect)));
        return pose;
    }
    V3 points[8];
    for (int i = 0; i < 8; i++)
        points[i] = (V3){i & 1 ? box.hi.x : box.lo.x, i & 2 ? box.hi.y : box.lo.y, i & 4 ? box.hi.z : box.lo.z};
    // Project each corner onto the view's right, up and depth axes. Perspective
    // needs recentering because near corners appear larger than far corners.
    double span = tan(half) * .92;
    for (int pass = 0; pass < 4; pass++) {
        V3 p[8];
        pose.distance = 1;
        for (int i = 0; i < 8; i++) {
            V3 d = plus(points[i], times(pose.target, -1));
            p[i] = (V3){dot3(d, right), dot3(d, up), dot3(d, back)};
            double extent = fmax(fabs(p[i].x) / aspect, fabs(p[i].y));
            double range =
                ortho ? extent * 1.08 / .52 : fmax(extent / span + p[i].z, fmax(1 + p[i].z, p[i].z / .92));
            pose.distance = fmax(pose.distance, range);
        }
        if (ortho || pass == 3)
            break;
        Bounds projected = {0};
        for (int i = 0; i < 8; i++) {
            double depth = pose.distance - p[i].z;
            if (depth > 1e-6)
                include(&projected, v(p[i].x / depth, p[i].y / depth));
        }
        if (!projected.valid)
            break;
        V shift = mul(add(projected.lo, projected.hi), .5 * pose.distance);
        if (fabs(shift.x) + fabs(shift.y) < .5)
            break;
        pose.target = plus(pose.target, plus(times(right, shift.x), times(up, shift.y)));
    }
    return pose;
}
static double canvas_aspect(void) {
    return app.width > 0 && app.height > 0 ? (double)app.width / app.height : 1.6;
}
static Overview overview_pose(int view, Json *lens, double fov, ViewBox box) {
    bool floor0 = view == FLOOR_VIEW;
    bool ortho = view == FRONT_VIEW || view == SIDE_VIEW || view == ISO_VIEW ||
                 ((floor0 || view == FRAME_VIEW) && is(lens, "kind", "orthographic"));
    static const V3 corners[] = {{-1, 1, 1}, {1, 1, 1}, {1, 1, -1}, {-1, 1, -1}};
    V3 direction = floor0                                                    ? (V3){-.45, 1.15, .85}
                   : view == FRONT_VIEW                                      ? (V3){0, 0, 1}
                   : view == SIDE_VIEW                                       ? (V3){1, 0, 0}
                   : view == ISO_VIEW && !is(lens, "view", "ortho-overview") ? corners[isometric_corner(lens)]
                   : ortho                                                   ? (V3){-.55, .75, 1.05}
                                                                             : (V3){-.62, .43, 1};
    return frame_box_view(box, direction, fov, canvas_aspect(), ortho, floor0);
}
static void set_overview(void) {
    app.fit_aspect = canvas_aspect();
    Overview pose = overview_pose(app.view, app.lens, app.fov, app.fit_box);
    app.target = v(pose.target.x, pose.target.z);
    app.eye = pose.target.y;
    app.distance = pose.distance;
    app.yaw = pose.yaw;
    app.pitch = pose.pitch;
    app.camera_moved = false;
}
void fit_overview(void) {
    app.fit_box = overview_box(app.view);
    app.fit_revision = app.doc.revision;
    set_overview();
}
static void refit_overview(void) {
    if (!app.fit_box.valid || app.fit_aspect <= 0 || app.doc.revision != app.fit_revision)
        fit_overview();
    else
        set_overview();
}
bool open_overview(int kind, bool ortho) {
    if (view_count()) {
        if (!view_open(kind, NULL, true))
            return false;
    } else {
        show_view(kind);
        frame_view();
    }
    if (ortho) {
        setstr(app.lens, "view",
               kind == FRAME_VIEW ? "framing"
               : kind == ISO_VIEW ? "ortho-overview"
                                  : "floor-overview");
        setstr(app.lens, "kind", "orthographic");
        unset(app.lens, "iso");
        camera_look(plan(), app.lens);
        refit_overview();
        nav_reset();
        app.rebuild = true;
        arrange_windows();
        update_ui();
        redraw();
    }
    return true;
}
void resize_overview(void) {
    // User positions, saved camera poses and walkthroughs must remain fixed.
    if (!app.lens || app.camera_moved || app.printing || app.view == PLAN_VIEW || app.view == WALK_VIEW ||
        fabs(canvas_aspect() - app.fit_aspect) < .01)
        return;
    if (get(app.lens, "section")) {
        if (option(app.lens, "fit", true))
            apply_camera(app.lens);
    } else if (!*id(app.lens)) {
        // A window drag changes the projection many times, but the building only once.
        refit_overview();
    }
}
void frame_view(void) {
    clear_camera();
    Json *d = camera_defaults(plan());
    app.lens = node(OBJECT);
    setstr(app.lens, "kind", orthographic_view() ? "orthographic" : "perspective");
    const char *view = app.view == WALK_VIEW    ? "camera"
                       : app.view == FLOOR_VIEW ? "floor-overview"
                       : app.view == ISO_VIEW   ? "isometric"
                       : orthographic_view()    ? "ortho-overview"
                       : app.view == FRAME_VIEW ? "framing"
                                                : "overview";
    setstr(app.lens, "view", view);
    if (app.view == ISO_VIEW)
        setnum(app.lens, "iso", 0);
    if (app.view == FLOOR_VIEW || app.view == WALK_VIEW)
        setstr(app.lens, "levelId", level_id());
    camera_look(plan(), app.lens);
    app.fov = clamp(app.view == WALK_VIEW    ? number(d, "fov", 55)
                    : app.view == FLOOR_VIEW ? number(d, "floorFov", 50)
                                             : 49,
                    5, 150);
    if (app.view != WALK_VIEW)
        fit_overview();
    else {
        Bounds b = model_box(plan(), NULL, NULL);
        app.target = mul(add(b.lo, b.hi), .5);
        app.distance = fmax(200, dist(b.lo, b.hi) * 1.22);
        app.pitch = clamp(-num(d, "pitch") * PI / 180, -1.5, 1.5);
        app.focus_length = 100;
        app.yaw = 0;
        if (app.faces.n)
            app.target = app.faces.room[0].label;
        app.walk_base = walk_base_at(plan(), floor_data(), app.target);
        app.eye = app.walk_base + number(d, "eyeHeight", 60);
    }
    if (!app.printing)
        nav_reset();
}
enum { MAP_WIDTH = 300, MAP_HEIGHT = 220, MAP_INSET = 14 };
typedef struct {
    int width, height, level, dpi;
    bool ready;
    V center;
    uint32_t *pixels;
} WalkMap;
static WalkMap floor_map;
void invalidate_walk_map(void) {
    free(floor_map.pixels);
    floor_map = (WalkMap){0};
}
/* Use the regular plan renderer and keep just one small bitmap. Panning
   this view never changes the user's zoom, origin or layer selection. */
static bool map_image(int w, int h) {
    HDC dc = CreateCompatibleDC(NULL);
    if (!dc)
        return false;
    BITMAPINFO bi = {
        .bmiHeader = {
            .biSize = sizeof(BITMAPINFOHEADER), .biWidth = w, .biHeight = h, .biPlanes = 1, .biBitCount = 32}};
    void *bits = NULL;
    HBITMAP bitmap = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &bits, NULL, 0);
    if (!bitmap || !bits) {
        if (bitmap)
            DeleteObject(bitmap);
        DeleteDC(dc);
        return false;
    }
    HGDIOBJ old = SelectObject(dc, bitmap);
    PlanWindow state = begin_plan_output(app.level, NULL, app.target, ui_dpi() / 192., w, h);
    render_plan(dc);
    end_plan_output(state);
    RECT frame = {0, 0, w, h};
    SetDCBrushColor(dc, ui_palette.border);
    FrameRect(dc, &frame, (HBRUSH)GetStockObject(DC_BRUSH));
    RECT label = {1, 1, ui_px(74), ui_px(19)};
    SetDCBrushColor(dc, ui_palette.chrome);
    FillRect(dc, &label, (HBRUSH)GetStockObject(DC_BRUSH));
    SetTextColor(dc, ui_palette.muted);
    if (app.font)
        SelectObject(dc, app.font);
    DrawTextW(dc, L"Floor Plan", -1, &label, DT_SINGLELINE | DT_CENTER | DT_VCENTER | DT_NOPREFIX);
    GdiFlush();
    floor_map.pixels = resize(floor_map.pixels, (size_t)w * h * sizeof *floor_map.pixels);
    const uint32_t *pixels = bits;
    for (int i = 0; i < w * h; i++) {
        uint32_t c = pixels[i];
        floor_map.pixels[i] = 0xff000000u | ((c >> 16) & 255) | (c & 0xff00) | ((c & 255) << 16);
    }
    SelectObject(dc, old);
    DeleteObject(bitmap);
    DeleteDC(dc);
    floor_map.level = app.level;
    floor_map.dpi = ui_dpi();
    floor_map.width = w;
    floor_map.height = h;
    floor_map.center = app.target;
    floor_map.ready = true;
    return true;
}
static void minimap(void) {
    int inset = ui_px(MAP_INSET);
    double factor = ui_dpi() / 96.;
    int w = (int)fmin(ui_px(MAP_WIDTH), app.width / 2 - inset - ui_px(6)),
        h = (int)fmin(ui_px(MAP_HEIGHT), app.height / 2 - inset - ui_px(6));
    V delta = mul(sub(app.target, floor_map.center), .5 * factor);
    bool show = !app.tiled && w >= ui_px(110) && h >= ui_px(80);
    if (show &&
        (!floor_map.ready || floor_map.dpi != ui_dpi() || floor_map.level != app.level ||
         w != floor_map.width || h != floor_map.height || fabs(delta.x) > w * .3 || fabs(delta.y) > h * .3)) {
        show = map_image(w, h);
        delta = v(0, 0);
    }
    if (!show && !walker_locked())
        return;
    glPushAttrib(GL_ENABLE_BIT | GL_CURRENT_BIT | GL_COLOR_BUFFER_BIT | GL_POLYGON_BIT | GL_TRANSFORM_BIT |
                 GL_LINE_BIT | GL_SCISSOR_BIT);
    glDisable(GL_LIGHTING);
    glDisable(GL_DEPTH_TEST);
    glDisable(GL_CULL_FACE);
    glDisable(GL_TEXTURE_2D);
    glDisable(GL_BLEND);
    glDisable(GL_FOG);
    glPolygonMode(GL_FRONT_AND_BACK, GL_FILL);
    glMatrixMode(GL_PROJECTION);
    glPushMatrix();
    glLoadIdentity();
    glOrtho(0, app.width, app.height, 0, -1, 1);
    glMatrixMode(GL_MODELVIEW);
    glPushMatrix();
    glLoadIdentity();
    if (show) {
        glEnable(GL_SCISSOR_TEST);
        glScissor(inset, inset, w, h);
        glRasterPos2i(inset, app.height - inset);
        glDrawPixels(w, h, GL_RGBA, GL_UNSIGNED_BYTE, floor_map.pixels);
        glTranslated(inset + w * .5 + delta.x, app.height - inset - h * .5 + delta.y, 0);
        glScaled(factor, factor, 1);
        glRotated(-app.yaw * 180 / PI, 0, 0, 1);
        glEnable(GL_BLEND);
        glBlendFunc(GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA);
        glColor4ub(224, 85, 47, 46);
        glBegin(GL_TRIANGLE_FAN);
        glVertex2i(0, 0);
        for (int i = -12; i <= 12; i++)
            glVertex2d(60 * sin(i / 24.), -60 * cos(i / 24.));
        glEnd();
        glDisable(GL_BLEND);
        glColor3ub(224, 85, 47);
        glBegin(GL_TRIANGLES);
        glVertex2i(0, -10);
        glVertex2i(-6, 6);
        glVertex2i(6, 6);
        glEnd();
        glDisable(GL_SCISSOR_TEST);
    }
    if (walker_locked()) {
        glLoadIdentity();
        glTranslated(app.width * .5, app.height * .5, 0);
        glScaled(factor, factor, 1);
        glColor3ub(35, 35, 35);
        glRecti(-6, -2, 6, 2);
        glRecti(-2, -6, 2, 6);
        glColor3ub(255, 255, 255);
        glRecti(-5, -1, 5, 1);
        glRecti(-1, -5, 1, 5);
    }
    glPopMatrix();
    glMatrixMode(GL_PROJECTION);
    glPopMatrix();
    glPopAttrib();
}
void paint_gl(void) {
    if (app.width < 1 || app.height < 1)
        return;
    if (!(app.rc ? wglMakeCurrent(app.dc, app.rc) : init_gl(GetDC(app.gl), false))) {
        release_gl();
        HDC dc = GetDC(app.gl);
        RECT r;
        GetClientRect(app.gl, &r);
        DrawTextW(dc, L"OpenGL could not initialize.", -1, &r, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        ReleaseDC(app.gl, dc);
        return;
    }
    render_gl();
    SwapBuffers(app.dc);
}
void render_gl(void) {
    render_head(NULL);
}
typedef struct RoomCard {
    V3 center;
    V half;
    GLuint texture;
    Json *tag;
    int floor;
    Bounds screen;
    double depth;
    bool through;
} RoomCard;

/* Rasterize at a fixed resolution in plan units. Store textures with the
   active GL display list so switching documents and previews frees them. */
static GLuint room_texture(HDC dc, HFONT title, HFONT subfont, const RoomCaption *lines, int *budget, V *half) {
    wchar_t text0[1024];
    HGDIOBJ oldfont = SelectObject(dc, title);
    int w = 0, h = 101 + (lines->n - 1) * 48;
    for (int i = 0; i < lines->n; i++) {
        if (i == 1)
            SelectObject(dc, subfont);
        wide(text0, COUNT(text0), lines->lines[i]);
        SIZE size = {0};
        GetTextExtentPoint32W(dc, text0, (int)wcslen(text0), &size);
        if (size.cx > w)
            w = size.cx;
    }
    SelectObject(dc, oldfont);
    w = (int)clamp(w + 44, 64, 1024);
    int cost = 1;
    while (cost < w)
        cost *= 2;
    int rows = 1;
    while (rows < h)
        rows *= 2;
    cost *= rows * 4;
    if (cost > *budget)
        return 0;
    BITMAPINFO bi = {0};
    bi.bmiHeader.biSize = sizeof(BITMAPINFOHEADER);
    bi.bmiHeader.biWidth = w;
    bi.bmiHeader.biHeight = -h;
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 32;
    void *data = NULL;
    HBITMAP bitmap = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &data, NULL, 0);
    if (!bitmap)
        return 0;
    HGDIOBJ old = SelectObject(dc, bitmap);
    HPEN pen = CreatePen(PS_SOLID, 2, RGB(183, 180, 175));
    HGDIOBJ oldpen = SelectObject(dc, pen), oldbrush = SelectObject(dc, GetStockObject(WHITE_BRUSH));
    memset(data, 0, (size_t)w * h * 4);
    RoundRect(dc, 1, 1, w - 1, h - 1, 28, 28);
    SetBkMode(dc, TRANSPARENT);
    for (int i = 0; i < lines->n; i++) {
        SelectObject(dc, i ? subfont : title);
        SetTextColor(dc, i ? RGB(91, 84, 70) : RGB(43, 41, 36));
        wide(text0, COUNT(text0), lines->lines[i]);
        int top = i ? 83 + (i - 1) * 48 : 17;
        RECT bounds = {17, top, w - 17, top + (i ? 48 : 66)};
        DrawTextW(dc, text0, -1, &bounds,
                  DT_NOPREFIX | DT_END_ELLIPSIS | DT_CENTER | DT_SINGLELINE | DT_VCENTER);
    }
    GdiFlush();
    SelectObject(dc, oldfont);
    SelectObject(dc, oldbrush);
    SelectObject(dc, oldpen);
    DeleteObject(pen);
    uint32_t *pixels = data;
    for (int i = 0; i < w * h; i++) {
        uint32_t c = pixels[i] & 0xffffffu;
        pixels[i] = !c ? 0x00ffffffu : c | (c == 0xffffffu ? 0xdb000000u : 0xff000000u);
    }
    GLuint texture = new_texture();
    if (texture) {
        MaterialMap image = {.width = w, .height = h, .pixels = pixels, .texture = texture};
        upload_texture(&image);
        *budget -= cost;
        *half = v(w / 11., h / 11.);
    }
    SelectObject(dc, old);
    DeleteObject(bitmap);
    return texture;
}
static void build_room_cards(Json *lens, bool headset) {
    if (app.preview_hosts || (!headset && app.view == FRAME_VIEW) || !visible(plan(), "room-labels-3d", true))
        return;
    HDC dc = CreateCompatibleDC(NULL);
    if (!dc)
        return;
    HFONT heading = CreateFontW(-60, 0, 0, 0, FW_SEMIBOLD, FALSE, FALSE, FALSE, DEFAULT_CHARSET, 0, 0,
                                ANTIALIASED_QUALITY, 0, L"Segoe UI");
    HFONT subfont = CreateFontW(-38, 0, 0, 0, FW_NORMAL, FALSE, FALSE, FALSE, DEFAULT_CHARSET, 0, 0,
                                ANTIALIASED_QUALITY, 0, L"Segoe UI");
    int budget = 24 * 1024 * 1024;
    CutPlane planes[9];
    int n = camera_cuts(plan(), lens, planes);
    Json *levels = get(plan(), "levels");
    /* Allocate the active floor's textures first on a large project. */
    EACH (levels, k) {
        int i = (app.level + k) % count(levels);
        Json *level = at(levels, i);
        if (get(lens, "_topLevel") && i > app.level)
            continue;
        if (!headset && app.view == FLOOR_VIEW && i != app.level &&
            (i > app.level || !option(lens, "showLowerFloors", true)))
            continue;
        Faces f = detect(plan(), id(level));
        for (int j = 0; j < f.n && budget > 0 && app.card_count < 512; j++) {
            Room *r = f.room + j;
            RoomCaption lines;
            room_caption_lines(r, true, &lines);
            if (!lines.names)
                continue;
            V3 pos = {lines.anchor.x, num(level, "elevation") + room_floor_offset(r->tag) + 60, lines.anchor.y};
            bool cut = false;
            for (int m = 0; m < n; m++)
                if (dot3(planes[m].n, pos) + planes[m].k < 0)
                    cut = true;
            if (cut)
                continue;
            RoomCard card = {.tag = r->tag, .center = pos, .floor = i};
            card.texture = room_texture(dc, heading, subfont, &lines, &budget, &card.half);
            if (!card.texture)
                continue;
            app.room_cards = resize(app.room_cards, ((size_t)app.card_count + 1) * sizeof(RoomCard));
            app.room_cards[app.card_count++] = card;
        }
        free_faces(&f);
        if (budget <= 0 || app.card_count >= 512)
            break;
    }
    DeleteObject(heading);
    DeleteObject(subfont);
    DeleteDC(dc);
}
static void draw_room_cards(bool walk) {
    if (!app.card_count)
        return;
    GLdouble m[16], p[16];
    GLint viewport[4];
    glGetDoublev(GL_MODELVIEW_MATRIX, m);
    glGetDoublev(GL_PROJECTION_MATRIX, p);
    glGetIntegerv(GL_VIEWPORT, viewport);
    V3 u = {m[0], m[4], m[8]}, v0 = {m[1], m[5], m[9]};
    glPushAttrib(GL_ALL_ATTRIB_BITS);
    glDisable(GL_LIGHTING);
    glDisable(GL_CULL_FACE);
    glDepthMask(GL_FALSE);
    glEnable(GL_TEXTURE_2D);
    glEnable(GL_BLEND);
    glBlendFunc(GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA);
    glColor4ub(255, 255, 255, 255);
    for (int i = app.card_count - 1; i >= 0; i--) {
        RoomCard *card = app.room_cards + i;
        card->screen = (Bounds){0};
        card->through = !walk && app.level == card->floor;
        if (card->through)
            glDisable(GL_DEPTH_TEST);
        else
            glEnable(GL_DEPTH_TEST);
        glBindTexture(GL_TEXTURE_2D, card->texture);
        V3 a = times(u, card->half.x), b = times(v0, card->half.y), c = card->center;
        V3 left = plus(c, times(a, -1)), right = plus(c, a);
        V3 q[] = {plus(left, b), plus(right, b), plus(right, times(b, -1)), plus(left, times(b, -1))};
        glBegin(GL_QUADS);
        for (int k = 0; k < 4; k++) {
            glTexCoord2i(k == 1 || k == 2, k >= 2);
            glVertex3d(q[k].x, q[k].y, q[k].z);
        }
        glEnd();
        for (int k = 0; k < 4; k += 2) {
            double x, y, z;
            if (gluProject(q[k].x, q[k].y, q[k].z, m, p, viewport, &x, &y, &z) && z >= 0 && z <= 1) {
                card->depth = z;
                include(&card->screen, v(x, viewport[3] - y));
            }
        }
    }
    glPopAttrib();
}
Json *room_card_hit(int x, int y) {
    if (app.rebuild || !visible(plan(), "room-labels-3d", true))
        return NULL;
    for (int i = 0; i < app.card_count; i++) {
        RoomCard *c = app.room_cards + i;
        Bounds b = c->screen;
        if (!b.valid || x < b.lo.x || x > b.hi.x || y < b.lo.y || y > b.hi.y)
            continue;
        if (!c->through && wglGetCurrentContext() == app.rc) {
            GLfloat depth = 1;
            glReadPixels(x, app.height - 1 - y, 1, 1, GL_DEPTH_COMPONENT, GL_FLOAT, &depth);
            if (depth + .0001 < c->depth)
                continue;
        }
        if (c->tag && SAME(entity_group(plan(), c->tag), "roomTags") && !item_locked(c->tag))
            return c->tag;
    }
    return NULL;
}
// Upload a bottom-up GDI bitmap over the 3D viewport, preserving the caller's GL state.
void overlay_pixels(uint32_t *pixels, int w, int h, int left, int bottom) {
    GdiFlush();
    for (int i = 0; i < w * h; i++)
        if (pixels[i]) {
            uint32_t c = pixels[i];
            pixels[i] = 0xff000000u | ((c & 255) << 16) | (c & 0xff00) | ((c >> 16) & 255);
        }
    glPushAttrib(GL_ENABLE_BIT | GL_COLOR_BUFFER_BIT | GL_CURRENT_BIT | GL_TRANSFORM_BIT);
    glDisable(GL_DEPTH_TEST);
    glDisable(GL_LIGHTING);
    glDisable(GL_TEXTURE_2D);
    glEnable(GL_ALPHA_TEST);
    glAlphaFunc(GL_GREATER, .5f);
    glMatrixMode(GL_PROJECTION);
    glPushMatrix();
    glLoadIdentity();
    glMatrixMode(GL_MODELVIEW);
    glPushMatrix();
    glLoadIdentity();
    glRasterPos2d(2.0 * left / app.width - 1, 2.0 * bottom / app.height - 1);
    glDrawPixels(w, h, GL_RGBA, GL_UNSIGNED_BYTE, pixels);
    glPopMatrix();
    glMatrixMode(GL_PROJECTION);
    glPopMatrix();
    glPopAttrib();
}
static const wchar_t *compass_heading(double degrees) {
    static const wchar_t *const names[] = {L"N", L"NNE", L"NE", L"ENE", L"E", L"ESE", L"SE", L"SSE",
                                           L"S", L"SSW", L"SW", L"WSW", L"W", L"WNW", L"NW", L"NNW"};
    return names[(int)round(degrees360(degrees) / 22.5) % COUNT(names)];
}
static void sky_indicator(Json *options) {
    bool moon = app.mouse_nav == MOON_MOVE;
    if ((!moon && app.mouse_nav != SUN_MOVE) || app.printing || recording_active() || app.width < ui_px(160) ||
        app.height < ui_px(156))
        return;
    const int W = ui_px(124), H = ui_px(116);
    HDC dc = CreateCompatibleDC(NULL);
    if (!dc)
        return;
    BITMAPINFO bi = {
        .bmiHeader = {
            .biSize = sizeof(BITMAPINFOHEADER), .biWidth = W, .biHeight = H, .biPlanes = 1, .biBitCount = 32}};
    void *bits = NULL;
    HBITMAP bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &bits, NULL, 0);
    if (bmp && bits) {
        HGDIOBJ old = SelectObject(dc, bmp);
        memset(bits, 0, W * H * 4);
        V angle = sky_angles(options, app.mouse_nav);
        double north = num(settings(plan()), "northAngle"), az = angle.x * PI / 180;
        double radius = ui_px(4) + ui_px(34) * (1 - clamp(angle.y, 0, 90) / 90);
        int x = W / 2 + (int)round(sin(az) * radius), y = ui_px(44) - (int)round(cos(az) * radius);
        SelectObject(dc, GetStockObject(DC_BRUSH));
        SelectObject(dc, GetStockObject(DC_PEN));
        SetDCPenColor(dc, ui_palette.border);
        SetDCBrushColor(dc, ui_palette.raised);
        Ellipse(dc, W / 2 - ui_px(39), ui_px(5), W / 2 + ui_px(40), ui_px(84));
        SetDCPenColor(dc, ui_palette.muted);
        SetDCBrushColor(dc, ui_palette.field);
        Ellipse(dc, W / 2 - ui_px(19), ui_px(25), W / 2 + ui_px(20), ui_px(64));
        SetDCPenColor(dc, ui_palette.text);
        Rectangle(dc, W / 2 - ui_px(8), ui_px(38), W / 2 + ui_px(9), ui_px(51));
        SetDCPenColor(dc, ui_palette.accent);
        MoveToEx(dc, W / 2 - ui_px(5), ui_px(49), NULL);
        LineTo(dc, W / 2 + ui_px(6), ui_px(49));
        if (app.font)
            SelectObject(dc, app.font);
        SetTextColor(dc, ui_palette.text);
        SetBkMode(dc, TRANSPARENT);
        RECT top = {0, ui_px(7), W, ui_px(25)}, label = {0, H - ui_px(24), W, H};
        DrawTextW(dc, compass_heading(-north), -1, &top, DT_SINGLELINE | DT_CENTER | DT_VCENTER);
        SetDCPenColor(dc, moon ? RGB(56, 88, 156) : RGB(180, 91, 15));
        SetDCBrushColor(dc, moon ? RGB(189, 211, 250) : RGB(250, 194, 57));
        Ellipse(dc, x - ui_px(6), y - ui_px(6), x + ui_px(7), y + ui_px(7));
        if (moon) {
            SetDCPenColor(dc, ui_palette.raised);
            SetDCBrushColor(dc, ui_palette.raised);
            Ellipse(dc, x - ui_px(1), y - ui_px(7), x + ui_px(9), y + ui_px(3));
        }
        wchar_t title[64];
        swprintf(title, COUNT(title), L"%ls %.0f\u00b0 %ls", moon ? L"Moon" : L"Sun", angle.y,
                 compass_heading(angle.x - north));
        theme_fill(dc, &label, ui_palette.raised);
        SetDCBrushColor(dc, ui_palette.border);
        FrameRect(dc, &label, (HBRUSH)GetStockObject(DC_BRUSH));
        DrawTextW(dc, title, -1, &label, DT_SINGLELINE | DT_CENTER | DT_VCENTER);
        overlay_pixels(bits, W, H, app.width - W - ui_px(12), app.height - H - ui_px(12));
        SelectObject(dc, old);
    }
    if (bmp)
        DeleteObject(bmp);
    DeleteDC(dc);
}
static void coordinate_axes(void) {
    if (app.printing || app.width < ui_px(152) || app.height < ui_px(152) ||
        !option(app.prefs, "axesFloating", true))
        return;
    GLdouble m[16];
    glGetDoublev(GL_MODELVIEW_MATRIX, m);
    glPushAttrib(GL_ALL_ATTRIB_BITS);
    glDisable(GL_LIGHTING);
    glDisable(GL_TEXTURE_2D);
    glDisable(GL_DEPTH_TEST);
    glMatrixMode(GL_PROJECTION);
    glPushMatrix();
    glLoadIdentity();
    glOrtho(0, app.width, 0, app.height, -1, 1);
    glMatrixMode(GL_MODELVIEW);
    glPushMatrix();
    glLoadIdentity();
    const V axes[] = {{m[0], m[1]}, {-m[8], -m[9]}, {m[4], m[5]}};
    static const GLubyte colors[][3] = {{224, 60, 49}, {46, 157, 58}, {47, 111, 224}};
    static const V glyphs[][6] = {{{-3, 4}, {3, -4}, {3, 4}, {-3, -4}},
                                  {{-3, 4}, {0, 0}, {3, 4}, {0, 0}, {0, 0}, {0, -4}},
                                  {{-3, 4}, {3, 4}, {3, 4}, {-3, -4}, {-3, -4}, {3, -4}}};
    for (int k = 0; k < 3; k++) {
        V u = axes[k], tip = mul(u, 27), wing = mul(perp(unit(u)), 2.5), a = add(mul(u, 21), wing),
          b = sub(mul(u, 21), wing);
        glLoadIdentity();
        float factor = ui_dpi() / 96.f;
        glScalef(factor, factor, 1);
        glTranslated(44, 44, 0);
        glColor3ubv(colors[k]);
        glLineWidth(2 * factor);
        glBegin(GL_LINES);
        glVertex2i(0, 0);
        glVertex2d(21 * u.x, 21 * u.y);
        glEnd();
        glBegin(GL_TRIANGLES);
        glVertex2d(tip.x, tip.y);
        glVertex2d(a.x, a.y);
        glVertex2d(b.x, b.y);
        glEnd();
        glTranslated(round(33 * u.x), round(33 * u.y), 0);
        for (int pass = 0; pass < 2; pass++) {
            glLineWidth(factor * (pass ? 1.5f : 3.5f));
            if (pass)
                glColor3ubv(colors[k]);
            else
                glColor3ub(255, 255, 255);
            glBegin(GL_LINES);
            for (int i = 0; i < (k ? 6 : 4); i++)
                glVertex2d(glyphs[k][i].x, glyphs[k][i].y);
            glEnd();
        }
    }
    glPopMatrix();
    glMatrixMode(GL_PROJECTION);
    glPopMatrix();
    glMatrixMode(GL_MODELVIEW);
    glPopAttrib();
}
void render_head(const HeadView *head) {
    bool walk = head || app.view == WALK_VIEW, ortho = !head && orthographic_view();
    int width = head ? head->width : app.width, height = head ? head->height : app.height;
    if (width < 1 || height < 1)
        return;
    static bool last_head;
    if (last_head != (head != NULL)) {
        last_head = head != NULL;
        app.rebuild = true;
    }
    Json *lens = node(OBJECT);
    if (!head)
        capture_camera(lens);
    Json *options = render_options(plan(), head ? NULL : app.lens);
    if (!head)
        display_slices(options, lens);
    bool xray = app.mep_xray && (head || app.view != FRAME_VIEW) && !app.preview_hosts;
    int mode = head || xray ? SHADED : render_mode(options);
    if (mode != app.mode) {
        app.rebuild = true;
        app.mode = mode;
    }
    Sky sky;
    V3 forward = head ? head->forward
                      : (V3){-sin(app.yaw) * cos(app.pitch), -sin(app.pitch), -cos(app.yaw) * cos(app.pitch)};
    sky_build(&sky, plan(), options, lens, forward, !head);
    /* Keep depth precision even on the Windows 16-bit software depth buffer. */
    double aspect = (double)width / height, far_clip = fmax(1600, app.distance * 4);
    glViewport(0, 0, width, height);
    uint32_t bg = sky.background;
    glClearColor((GLfloat)((bg >> 16) & 255) / 255, (GLfloat)((bg >> 8) & 255) / 255, (GLfloat)(bg & 255) / 255,
                 1);
    glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);
    glMatrixMode(GL_PROJECTION);
    glLoadIdentity();
    if (head) {
        glFrustum(head->left, head->right, head->down, head->top, 1, fmax(12000, far_clip));
    } else if (ortho) {
        double half = app.distance * .52;
        glOrtho(-half * aspect, half * aspect, -half, half, -far_clip, far_clip);
    } else
        gluPerspective(app.fov > 0 ? app.fov
                       : walk      ? 67
                                   : 49,
                       aspect, near_plane(walk, app.distance, lens), far_clip);
    glMatrixMode(GL_MODELVIEW);
    glLoadIdentity();
    double dx = sin(app.yaw) * cos(app.pitch), dy = sin(app.pitch), dz = cos(app.yaw) * cos(app.pitch);
    double x = app.target.x, y = app.eye, z = app.target.y, r = app.distance;
    if (head) {
        x = head->eye.x;
        y = head->eye.y;
        z = head->eye.z;
        V3 look = plus(head->eye, head->forward);
        gluLookAt(x, y, z, look.x, look.y, look.z, head->up.x, head->up.y, head->up.z);
    } else if (walk)
        gluLookAt(x, y, z, x - dx, y - dy, z - dz, 0, 1, 0);
    else
        gluLookAt(x + dx * r, y + dy * r, z + dz * r, x, y, z, 0, 1, 0);
    const GLfloat light[] = {(GLfloat)sky.key.x, (GLfloat)sky.key.y, (GLfloat)sky.key.z, 0};
    double gain = flag(options, "shadingContrast") ? .72 : .46;
    gain *= sky.intensity / 2.6;
    const GLfloat power[] = {(GLfloat)(gain * sky.tint.x), (GLfloat)(gain * sky.tint.y * .97),
                             (GLfloat)(gain * sky.tint.z * .95), 1};
    double ambient = walk ? num(options, "interiorAmbient") * (.20 + .31 * sky.day)
                          : .18 * (1 - sky.day) * num(options, "nighttimeAmbient") +
                                .52 * sky.day * num(options, "daytimeAmbient");
    if (!flag(options, "shadingContrast"))
        ambient += .15;
    if (mode == LINE_MODE || mode == R_HAND)
        ambient = .77;
    const GLfloat fill[] = {(GLfloat)ambient, (GLfloat)ambient, (GLfloat)(ambient + .015), 1};
    glLightModelfv(GL_LIGHT_MODEL_AMBIENT, fill);
    glLightfv(GL_LIGHT0, GL_DIFFUSE, power);
    glLightfv(GL_LIGHT0, GL_SPECULAR, power);
    glLightfv(GL_LIGHT0, GL_POSITION, light);
    V3 eye = walk ? (V3){x, y, z} : (V3){x + dx * r, y + dy * r, z + dz * r};
    light_gl(eye);
    glPolygonMode(GL_FRONT_AND_BACK, GL_FILL);
    bool rebuilt = false;
    V camera_xz = v(x + (walk ? 0 : dx * r), z + (walk ? 0 : dz * r));
    uint64_t selection = !head && !app.printing && !walker_view() ? selected_key() : 0;
    if (app.rebuild || !app.list || selection != app.outline_selection ||
        ((app.turning_plants || flag(lens, "hideFacing")) &&
         dist(camera_xz, app.image_eye) > (head ? 18 : .01))) {
        release_texture_names();
        mirrors_reset();
        rebuilt = true;
        Display ghost = {0};
        Display display = {.ghost = xray ? &ghost : NULL,
                           .opaque = flag(options, "opaqueGlass"),
                           .tinted = flag(options, "clayUseMaterial"),
                           .clay = color(text(options, "clayColor"), 0xebe8e2),
                           .glass = color(text(options, "glassColor"), 0x7fa6cf),
                           .glass_opacity = num(options, "glassOpacity")};
        if (!head && !app.printing)
            section_mark_reset();
        if (app.list)
            glNewList(app.list, GL_COMPILE);
        glPushAttrib(GL_ENABLE_BIT | GL_LIGHTING_BIT | GL_TEXTURE_BIT | GL_COLOR_BUFFER_BIT | GL_CURRENT_BIT |
                     GL_DEPTH_BUFFER_BIT | GL_POLYGON_BIT | GL_LINE_BIT);
        if (mode == R_GLASS || mode == LINE_MODE || mode == R_TECH || mode == R_HAND)
            glDisable(GL_LIGHTING);
        Scene s = {app.lib,
                   plan(),
                   triangle,
                   &display,
                   !head && app.view == FRAME_VIEW,
                   walk,
                   !head && app.view == FLOOR_VIEW ? level_id() : NULL,
                   !head && app.view == FLOOR_VIEW,
                   triangle,
                   &display.book};
        s.xray = xray;
        s.camera = camera_xz;
        display.outline = selection != 0;
        display.lines = !head && !xray && drawing_edges(mode, options).alpha > 0;
        if (display.outline) {
            s.drawing_member = &display.member;
            display.auto_member =
                selected(app.preview_member) && read_timber(plan(), app.preview_member, &display.proxy);
        }
        s.opening_hosts = app.preview_hosts;
        s.camera_known = true;
        if ((!app.printing || app.image_output) && !app.preview_hosts)
            draw_ground(&s, lens, app.level, walk || head != NULL);
        build_view(&s, lens);
        app.image_eye = camera_xz;
        app.turning_plants = s.turning_plants;
        if (display.begun)
            glEnd();
        if (xray)
            ghost_edges(&ghost);
        glPopAttrib();
        if (app.list)
            glEndList();
        record_panes(&display);
        record_outline(&display);
        record_features(&display, options);
        app.outline_selection = selection;
        for (int i = 0; i < display.book.n; i++)
            upload_texture(display.book.maps + i);
        build_room_cards(lens, head != NULL);
        glBindTexture(GL_TEXTURE_2D, 0);
        free_material_book(&display.book);
        app.rebuild = false;
    }
    if (!head && !ortho && flag(options, "reflections") && app.mirrors)
        draw_reflections(eye);
    else if (app.list)
        glCallList(app.list);
    bool trace =
        !head && app.mode == R_PBR && !ortho && !study_running() && !walk_playing() && !recording_active();
    if (!head && !trace && !app.printing)
        preview_stop();
    bool traced = trace && preview_trace(options, lens, GetTickCount64());
    if (!head && !xray && !traced)
        render_effects(options, lens, &sky, rebuilt);
    if (app.pane_list && !traced)
        glCallList(app.pane_list);
    if (app.feature_list && !head && !xray)
        glCallList(app.feature_list);
    draw_room_cards(walk);
    if (!head && !app.printing && !recording_active() && app.view != FRAME_VIEW)
        draw_light_positions();
    if (selection && app.outline_list)
        glCallList(app.outline_list);
    if (!head)
        sky_indicator(options);
    sky_free(&sky);
    drop(lens);
    drop(options);
    if (head)
        return;
    coordinate_axes();
    if (!app.printing && app.model_hover && !app.drag && camera_placement(app.tool))
        model_place(app.model_pixel, true);
    if (!app.printing && app.drag == 5)
        region_preview();
    section_overlay();
    if (!app.printing && recording_active())
        recording_draw();
    if (walker_view() && !app.printing)
        minimap();
}

void capture_camera(Json *camera) {
    bool walk = app.view == WALK_VIEW;
    bool orthographic = orthographic_view();
    V target = app.target;
    double eye = app.eye, yaw = app.yaw, pitch = app.pitch, distance = app.distance;
    if (app.view <= PLAN_VIEW) {
        Overview pose = overview_pose(ORBIT_VIEW, NULL, 49, overview_box(ORBIT_VIEW));
        target = v(pose.target.x, pose.target.z);
        distance = pose.distance;
        eye = pose.target.y;
        yaw = pose.yaw;
        pitch = pose.pitch;
    }
    if (app.view > PLAN_VIEW && app.lens && camera != app.lens) {
        EACH (app.lens, i) {
            Json *v0 = at(app.lens, i);
            if (*v0->key != '_' && !SAME(v0->key, "notes") && !SAME(v0->key, "id") && !SAME(v0->key, "name") &&
                !SAME(v0->key, "auto"))
                put(camera, v0->key, copy(v0));
        }
        Json *stored = current_camera();
        Json *notes = get(stored ? stored : app.lens, "notes");
        if (notes && camera != stored)
            put(camera, "notes", copy(notes));
    }
    if (!get(camera, "view"))
        setstr(camera, "view", walk ? "camera" : orthographic ? "ortho-overview" : "overview");
    if (walk || app.view == FLOOR_VIEW)
        setstr(camera, "levelId", level_id());
    if (walk)
        setnum(camera, "eyeHeight", eye - num(floor_data(), "elevation"));
    if (get(camera, "section") && app.camera_moved)
        setbool(camera, "fit", false);
    setstr(camera, "kind", orthographic ? "orthographic" : "perspective");
    setnum(camera, "fov",
           orthographic            ? distance * 1.04
           : app.view <= PLAN_VIEW ? 49
           : app.fov > 0           ? app.fov
           : walk                  ? 67
                                   : 49);
    for (int i = 0; i < 2; i++) {
        Json *point0 = put(camera, i ? "target" : "position", node(OBJECT));
        double k = walk ? -i * fmax(1, app.focus_length) : i ? 0 : distance;
        setnum(point0, "x", target.x + k * sin(yaw) * cos(pitch));
        setnum(point0, "y", eye + k * sin(pitch));
        setnum(point0, "z", target.y + k * cos(yaw) * cos(pitch));
    }
}
int camera_view_kind(Json *cam) {
    if (is(cam, "view", "floor-overview"))
        return FLOOR_VIEW;
    if (is(cam, "view", "framing"))
        return FRAME_VIEW;
    if (is(cam, "kind", "orthographic")) {
        if (is(cam, "auto", "front") || is(cam, "auto", "back"))
            return FRONT_VIEW;
        if (is(cam, "auto", "right") || is(cam, "auto", "left"))
            return SIDE_VIEW;
        return ISO_VIEW;
    }
    if (is(cam, "view", "camera"))
        return WALK_VIEW;
    if (*text(cam, "view"))
        return ORBIT_VIEW;
    double dy = num(get(cam, "position"), "y") - num(get(cam, "target"), "y");
    return hypot(dist(camera_xz(cam, "position"), camera_xz(cam, "target")), dy) <= 1.01 ? WALK_VIEW
                                                                                         : ORBIT_VIEW;
}
bool camera_usable(Json *cam) {
    Json *a = get(cam, "position"), *b = get(cam, "target");
    if (!a || !b || a->kind != OBJECT || b->kind != OBJECT)
        return false;
    double range = hypot(dist(camera_xz(cam, "position"), camera_xz(cam, "target")), num(a, "y") - num(b, "y"));
    return isfinite(range) && range >= .00001 && range <= 1e8;
}
bool apply_camera(Json *camera) {
    if (!get(camera, "position") || !get(camera, "target"))
        return false;
    Json *lens = copy(camera);
    if (get(lens, "section") && option(lens, "fit", true))
        fit_section(plan(), lens, app.height > 0 ? (double)app.width / app.height : 1.5);
    Json *a = get(lens, "position"), *b = get(lens, "target");
    V q = camera_xz(lens, "position"), target = camera_xz(lens, "target");
    V d = sub(q, target);
    double h = num(a, "y") - num(b, "y"), r = hypot(length(d), h);
    if (!isfinite(r) || r < .00001 || r > 1e8) {
        drop(lens);
        return false;
    }
    bool ortho = is(lens, "kind", "orthographic");
    app.view = camera_view_kind(lens);
    bool walk = app.view == WALK_VIEW;
    clear_camera();
    app.lens = lens;
    if (get(lens, "section"))
        app.fit_aspect = canvas_aspect();
    Json *levels = get(plan(), "levels");
    EACH (levels, i)
        if (is(lens, "levelId", id(at(levels, i)))) {
            app.level = i;
            break;
        }
    app.walk_base = walk ? walk_base_at(plan(), floor_data(), q) : num(floor_data(), "elevation");
    app.eye = num(walk ? a : b, "y");
    app.target = walk ? q : target;
    app.yaw = atan2(d.x, d.y);
    app.pitch = clamp(atan2(h, length(d)), -PI / 2 + .00001, PI / 2 - .00001);
    app.fov = clamp(number(lens, "fov", walk ? 55 : 49), 5, 150);
    app.distance = ortho ? clamp(number(lens, "fov", r * 1.04) / 1.04, 1, 1e8) : fmax(1, r);
    app.focus_length = r;
    if (!app.printing)
        nav_reset();
    app.rebuild = true;
    return true;
}
bool open_camera(Json *cam) {
    if (!camera_usable(cam))
        return false;
    Json *snapshot = copy(cam);
    int old_level = app.level;
    set_tool(SELECT_TOOL);
    if (view_count()) {
        bool accepted = view_open(camera_view_kind(snapshot), snapshot, true);
        drop(snapshot);
        return accepted;
    }
    show_view(camera_view_kind(snapshot));
    bool ok = apply_camera(snapshot);
    drop(snapshot);
    if (old_level != app.level) {
        select_one(NULL);
        refresh();
    }
    update_ui();
    redraw();
    return ok;
}
/* The bitmap owns its own OpenGL context. Restore the window's display
   list and current context even when a driver rejects bitmap rendering. */

HBITMAP camera_bitmap(int w, int h, Json *camera, BYTE **bits, bool output) {
    *bits = NULL;
    if (w < 1 || h < 1 || w > 8192 || h > 8192)
        return NULL;
    HDC dc = CreateCompatibleDC(NULL);
    if (!dc)
        return NULL;
    BITMAPINFO bi = {0};
    bi.bmiHeader.biSize = sizeof(BITMAPINFOHEADER);
    bi.bmiHeader.biWidth = w;
    bi.bmiHeader.biHeight = h;
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 32;
    void *pixels = NULL;
    HBITMAP bitmap = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &pixels, NULL, 0);
    if (!bitmap) {
        DeleteDC(dc);
        return NULL;
    }
    HGDIOBJ prev = SelectObject(dc, bitmap);
    if (!prev) {
        DeleteObject(bitmap);
        DeleteDC(dc);
        return NULL;
    }
    HGLRC rc = wglGetCurrentContext();
    HDC prior = wglGetCurrentDC();
    App *saved = resize(NULL, sizeof app);
    *saved = app;
    app.gl = NULL;
    app.rc = NULL;
    app.room_cards = NULL;
    app.card_count = 0;
    app.texture_names = NULL;
    app.texture_count = 0;
    app.mirrors = NULL;
    app.lens = copy(saved->lens);
    app.list = 0;
    app.outline_list = 0;
    app.feature_list = 0;
    app.pane_list = 0;
    app.feature_limited = false;
    app.outline_selection = 0;
    app.dc = NULL;
    app.width = w;
    app.height = h;
    app.printing = true;
    app.image_output = output;
    app.image_failed = false;
    app.rebuild = true;
    bool ok = !camera || apply_camera(camera);
    if (camera) {
        app.mode = SHADED;
        app.render_preview = NULL;
        int slot = view_slot(camera);
        if (slot > 0 && !*id(camera)) {
            char key[20];
            snprintf(key, sizeof key, "tab%d", slot);
            app.render_preview = get(app.render_tabs, key);
        }
        app.render_tabs = NULL;
    }
    if (ok && init_gl(dc, true)) {
        GLint maximum[2] = {0};
        glGetIntegerv(GL_MAX_VIEWPORT_DIMS, maximum);
        ok = w <= maximum[0] && h <= maximum[1];
    } else
        ok = false;
    if (ok) {
        render_gl();
        glFinish();
        glReadPixels(0, 0, w, h, GL_RGBA, GL_UNSIGNED_BYTE, pixels);
        ok = glGetError() == GL_NO_ERROR && !app.image_failed;
        if (ok) {
            BYTE *bytes = pixels;
            for (int i = 0; i < w * h * 4; i += 4) {
                BYTE b = bytes[i];
                bytes[i] = bytes[i + 2];
                bytes[i + 2] = b;
                if (app.monochrome) {
                    BYTE shade = (BYTE)((bytes[i] * 11 + bytes[i + 1] * 59 + bytes[i + 2] * 30) / 100);
                    bytes[i] = bytes[i + 1] = bytes[i + 2] = shade;
                }
            }
        }
    }
    release_gl();
    clear_camera();
    app = *saved;
    free(saved);
    if (rc && !wglMakeCurrent(prior, rc))
        ok = false;
    SelectObject(dc, prev);
    DeleteDC(dc);
    if (!ok) {
        DeleteObject(bitmap);
        return NULL;
    }
    *bits = pixels;
    return bitmap;
}
bool draw_camera(HDC dest, RECT r, Json *camera) {
    POINT corners[2] = {{r.left, r.top}, {r.right, r.bottom}};
    if (!LPtoDP(dest, corners, 2))
        return false;
    int width = corners[1].x - corners[0].x, height = corners[1].y - corners[0].y;
    if (width < 1 || height < 1)
        return false;
    double ratio = camera || app.printing ? fmin(1., 2048. / fmax(width, height)) : 1.;
    if (!camera && !app.printing && (width > 8192 || height > 8192 || (size_t)width * height > 16777216))
        return false;
    int w = (int)fmax(1, round(width * ratio)), h = (int)fmax(1, round(height * ratio));

    BYTE *pixels = NULL;
    HBITMAP bitmap = camera_bitmap(w, h, camera, &pixels, false);
    if (!bitmap)
        return false;
    BITMAPINFO bi = {
        .bmiHeader = {
            .biSize = sizeof(BITMAPINFOHEADER), .biWidth = w, .biHeight = h, .biPlanes = 1, .biBitCount = 32}};
    int mode = SetStretchBltMode(dest, HALFTONE);
    int result = StretchDIBits(dest, r.left, r.top, r.right - r.left, r.bottom - r.top, 0, 0, w, h, pixels, &bi,
                               DIB_RGB_COLORS, SRCCOPY);
    SetStretchBltMode(dest, mode);
    DeleteObject(bitmap);
    return result > 0;
}
