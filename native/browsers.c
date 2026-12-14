#include "layout.h"
#include "exchange.h"
#include <wctype.h>

#define MAX_TREE_ITEMS 4096
#define MAX_QUERY 512
#define MAX_FAVORITES 512
static const char *const root_ids[] = {"core", "user"};
static const char *const root_names[] = {"Core Catalogs", "User Catalog"};
static const char *const source_prefix[] = {"obj", "open", "mat", "mat", "mat"};
static const char *asset_name(Json *item, int source) {
    return text(item, source == LIB_STYLE ? "label" : "name");
}
static const char *asset_kind(Json *item, int source) {
    if (source == LIB_OBJECT)
        return "object";
    if (source >= LIB_MATERIAL)
        return "material";
    return is(item, "kind", "door") ? "door" : is(item, "kind", "window") ? "window" : "doorway opening";
}
// Paths are stored as stable keys. Keep presentation labels out of preferences.
static void clean_category(const char *raw, char out[768]) {
    size_t n = 0;
    while (*raw && n < 766) {
        if (*raw == '/') {
            while (n && out[n - 1] == ' ')
                n--;
            if (n && out[n - 1] != '/')
                out[n++] = '/';
        } else if (*raw != ' ' || (n && out[n - 1] != '/'))
            out[n++] = *raw;
        raw++;
    }
    while (n && (out[n - 1] == ' ' || out[n - 1] == '/'))
        n--;
    out[n] = 0;
}
bool library_path(Json *item, int source, char path[1024]) {
    if (!item || source < 0 || source > LIB_USER)
        return false;
    char cat[768], head[768];
    clean_category(text(item, "category"), cat);
    snprintf(head, sizeof head, "%s", cat);
    char *slash = strchr(head, '/');
    if (slash)
        *slash = 0;
    const char *tail = cat + strlen(head);
    const char *part = NULL, *rest = cat;
    if (source == LIB_OBJECT) {
        const char *architectural[] = {"Cabinets",  "Electrical", "Fireplaces",
                                       "Structure", "Mechanical", "Stairs"};
        const char *interior[] = {"Appliances", "Furniture", "Lighting", "Decor"};
        for (int i = 0; i < COUNT(architectural); i++)
            if (SAME(head, architectural[i]))
                part = "Architectural";
        for (int i = 0; i < COUNT(interior); i++)
            if (SAME(head, interior[i]))
                part = "Interiors";
        if (SAME(head, "Plumbing")) {
            part = "Interiors/Bath and Kitchen Fixtures";
            rest = tail;
        }
        if (SAME(head, "Plants") || SAME(head, "Outdoor"))
            part = "Exteriors";
        if (SAME(head, "Shapes")) {
            part = "Shapes";
            rest = tail;
        }
        if (!part) {
            part = "Other";
            if (!*rest)
                rest = "Other";
        }
    } else if (source == LIB_STYLE) {
        if (SAME(head, "Windows") || SAME(head, "Doors"))
            part = "Architectural";
        else if (SAME(head, "Openings") || is(item, "kind", "opening")) {
            part = "Architectural/Doorways";
            rest = tail;
        } else
            part = is(item, "kind", "window") ? "Architectural/Windows" : "Architectural/Doors";
    } else {
        part = "Materials";
        if (SAME(head, "My Materials")) {
            source = LIB_USER;
            rest = tail;
        } else if (source >= LIB_CUSTOM && *text(item, "folder")) {
            clean_category(text(item, "folder"), cat);
            rest = cat;
        } else if (source >= LIB_CUSTOM && !*rest)
            rest = "";
        else if (!*rest)
            rest = "Other";
    }
    int n = snprintf(path, 1024, "%s/%s%s%s", root_ids[source >= LIB_CUSTOM], part,
                     *rest && *rest != '/' ? "/" : "", rest);
    return n > 0 && n < 1024;
}
static bool contains(const wchar_t *s, const wchar_t *word) {
    return !*word || (*s && FindNLSStringEx(LOCALE_NAME_INVARIANT, FIND_FROMSTART | NORM_IGNORECASE, s, -1,
                                            word, -1, NULL, NULL, NULL, 0) >= 0);
}
static void clean_path_term(wchar_t *term) {
    size_t n = 0;
    for (int i = 0; term[i]; i++) {
        if (term[i] == L'/') {
            while (n && iswspace(term[n - 1]))
                n--;
            term[n++] = L'/';
        } else if (!iswspace(term[i]) || (n && term[n - 1] != L'/'))
            term[n++] = term[i];
    }
    while (n && iswspace(term[n - 1]))
        n--;
    term[n] = 0;
}
bool library_match(Json *item, int source, const char *path, const wchar_t *query) {
    if (!query || !*query)
        return true;
    if (!item || !path || source < 0 || source > LIB_USER)
        return false;
    wchar_t hay[4096], folder[1536], term[MAX_QUERY];
    char data[4096];
    const char *sub = strchr(path, '/');
    snprintf(data, sizeof data, "%s%s", root_names[!strncmp(path, "user", 4)], sub ? sub : "");
    wide(folder, COUNT(folder), data);
    char code[80] = "";
    if (source == LIB_STYLE)
        opening_size(plan(), get(item, "defaults"), code);
    snprintf(data, sizeof data, "%s %s %s %s %s %s %s", asset_name(item, source), sub ? sub + 1 : path,
             asset_kind(item, source), id(item), code, text(item, "collection"), text(item, "creator"));
    Json *keywords = get(item, "keywords");
    EACH (keywords, i) {
        size_t n = strlen(data);
        if (n + 2 >= sizeof data)
            break;
        snprintf(data + n, sizeof(data) - n, " %s", str(at(keywords, i)));
    }
    wide(hay, COUNT(hay), data);
    for (int i = 0; hay[i]; i++)
        if (hay[i] == L'/')
            hay[i] = L' ';
    while (*query) {
        while (iswspace(*query) || *query == L';')
            query++;
        if (!*query)
            break;
        bool folder_term = false;
        if (!_wcsnicmp(query, L"path", 4)) {
            const wchar_t *q = query + 4;
            while (iswspace(*q))
                q++;
            if (*q == L':') {
                folder_term = true;
                query = q + 1;
                while (iswspace(*query))
                    query++;
            }
        }
        bool phrase = *query == L'"';
        if (phrase)
            query++;
        int n = 0;
        while (*query && (phrase ? *query != L'"' : (*query != L';' && (folder_term || !iswspace(*query))))) {
            if (n >= COUNT(term) - 1)
                return false;
            term[n++] = *query++;
        }
        if (phrase && *query == L'"')
            query++;
        term[n] = 0;
        if (folder_term)
            clean_path_term(term);
        if (!contains(folder_term ? folder : hay, term))
            return false;
    }
    return true;
}
static int replaceable(int source) {
    int n = 0;
    for (int i = 0; i < selection_count(); i++) {
        Json *o = selected_at(i);
        const char *kind = entity_group(plan(), o);
        if ((source < 0 || source == LIB_OBJECT) && SAME(kind, "objects"))
            n++;
        if ((source < 0 || source == LIB_STYLE) && SAME(kind, "openings"))
            n++;
    }
    return n;
}
static void assign_object(Json *o, Json *item, Json *level) {
    setstr(o, "catalogId", id(item));
    setnum(o, "width", num(item, "width"));
    setnum(o, "height", num(item, "height"));
    setnum(o, "depth", num(item, "depth"));
    setnum(o, "elevation",
           is(item, "mount", "ceiling") && level ? fmax(0, num(level, "height") - num(item, "height"))
                                                 : num(item, "elevation"));
    if (get(item, "defaultProps"))
        put(o, "props", copy(get(item, "defaultProps")));
    else
        unset(o, "props");
    unset(o, "label");
}
static void assign_opening(Json *o, Json *style) {
    if (!is(o, "kind", text(style, "kind"))) {
        Json *d = get(style, "defaults");
        setnum(o, "height", num(d, "height"));
        setnum(o, "sill", is(style, "kind", "door") ? 0 : num(d, "sill"));
    }
    setstr(o, "style", id(style));
    setstr(o, "kind", text(style, "kind"));
}
int replace_from_library(Json *item, int source) {
    if (!item || !*id(item) || (source != LIB_STYLE && source != LIB_OBJECT))
        return 0;
    Json *p = plan(), *walls = get(p, "walls"), *levels = get(p, "levels");
    int total = 0;
    for (int i = 0; i < selection_count(); i++) {
        Json *o = selected_at(i);
        const char *group = entity_group(p, o);
        if (source == LIB_STYLE) {
            if (!SAME(group, "openings"))
                continue;
            assign_opening(o, item);
        } else {
            if (!SAME(group, "objects"))
                continue;
            Json *level = find_id(levels, text(o, "levelId"));
            double angle = num(o, "rotation");
            V normal = v(-sin(angle), cos(angle)), back = sub(xy(o), mul(normal, num(o, "depth") * .5));
            EACH (walls, j) {
                Json *w = at(walls, j);
                if (!is(w, "levelId", text(o, "levelId")))
                    continue;
                V a = pt(w, "a"), d = vec(w);
                double along = dot(sub(back, a), d);
                if (along <= 0 || along >= dot(d, d))
                    continue;
                if (fabs(dist(back, closest(back, a, pt(w, "b"))) - num(w, "thickness") * .5) <= 1.5) {
                    V next = add(back, mul(normal, num(item, "depth") * .5));
                    setxy(o, v(round(next.x * 100) / 100, round(next.y * 100) / 100));
                    break;
                }
            }
            assign_object(o, item, level);
        }
        total++;
    }
    return total;
}
static bool asset_model(SpecPreview *preview, Json *item, int source, bool elevation, bool placement) {
    if (!item || (source != LIB_OBJECT && source != LIB_STYLE))
        return false;
    preview_dispose(preview);
    Json *p = copy(get(at(get(app.lib.data, "templates"), 0), "plan")), *level = at(get(p, "levels"), 0);
    if (!p || !level) {
        drop(p);
        return false;
    }
    Json *hosts = node(OBJECT);
    if (source == LIB_STYLE) {
        Json *draft = placement ? opening_preset() : NULL;
        double w0 = number(draft, "width", number(get(item, "defaults"), "width", 32));
        Json *wall = wall_add(p, id(level), v(0, 0), v(w0 + 24, 0), 5, "interior");
        Json *o = create(p, "openings", NULL);
        assign_opening(o, item);
        if (draft) {
            setnum(o, "height", num(draft, "height"));
            setnum(o, "sill", num(draft, "sill"));
            drop(draft);
        }
        setnum(o, "width", w0);
        if (elevation)
            setbool(o, "showOpen3d", false);
        if (wall)
            setnum(wall, "height", fmax(num(wall, "height"), num(o, "height") + num(o, "sill") + 8));
        if (!wall || !place_opening(p, wall, o, (w0 + 24) * .5)) {
            drop(p);
            drop(hosts);
            return false;
        }
        setbool(hosts, id(wall), true);
    } else {
        Json *o = create(p, "objects", id(level));
        setxy(o, v(0, 0));
        assign_object(o, item, level);
        if (placement && cabinet_type(item)) {
            cabinet_size(plan(), o);
            if (get(app.tool_options, "width"))
                setnum(o, "width", num(app.tool_options, "width"));
        }
    }
    bool ready = preview_scene(preview, p, hosts);
    if (ready && elevation) {
        preview->yaw = preview->pitch = 0;
        double extent = fmax(preview->high - preview->low, preview->ground.hi.x - preview->ground.lo.x);
        if (extent > 0)
            preview->scale =
                hypot(dist(preview->ground.hi, preview->ground.lo), preview->high - preview->low) / extent;
    }
    return ready;
}
bool preview_asset(SpecPreview *preview, Json *item, int source) {
    return asset_model(preview, item, source, false, false);
}

enum {
    NODE_FOLDER,
    NODE_COMMAND,
    NODE_ASSET,
    NODE_FLOOR,
    NODE_CAMERA,
    NODE_PATH,
    NODE_LAYER,
    NODE_STEP,
    NODE_SHEET,
    NODE_LIST,
    NODE_LAYER_SET,
    NODE_ENTITY,
    NODE_SCHEDULE,
    NODE_FIELD,
    NODE_COST,
    NODE_INFO
};
enum { B_SEARCH = 1, B_TREE, B_PREVIEW, B_INFO, B_HOME, B_FILTER, B_USE, B_MORE, B_FAV, B_STATUS, B_SLIDER };

enum {
    B_ACTIVE = 12,
    B_PAINT,
    B_PICK,
    B_COPY,
    B_SCOPE,
    B_ONLY,
    B_MATCH,
    B_BLEND,
    B_NEW,
    B_IMPORT,
    B_PLAN,
    B_DEFAULT,
    B_RECENT
};
enum { SWATCH_PIXELS = 26, SWATCHES = 256, RECENT_SWATCHES = 9 };
typedef struct {
    HWND active, paint, pick, edit, scope, only, match, blend, make, load, plan0, restore;
    HWND recent[RECENT_SWATCHES];
    int count;
    HIMAGELIST icons;
    uint64_t hashes[SWATCHES], stamp;
    unsigned next;
    bool used;
    Json *uses;
    uint64_t revision;
} FinishStrip;

enum {
    B_PREV_KEY = 40,
    B_BACK,
    B_AHEAD,
    B_NEXT_KEY,
    B_RESTART,
    B_PLAY,
    B_DEFINE,
    B_CAMERA,
    B_RECORD,
    B_EDIT_KEY,
    B_KEY_LIST
};
#define B_ACTIVATE (WM_APP + 67)
enum {
    B_RESULTS = 60,
    B_PREVIOUS,
    B_FORWARD,
    B_STARRED,
    B_MODE,
    B_SUBFOLDERS,
    B_PLANTS,
    B_PARAMETER,
    B_TERMS,
    B_SPLIT0,
    B_SPLIT1,
    B_FOLDERS_TITLE,
    B_RESULTS_TITLE
};
enum {
    CATALOG_ICONS = 256,
    CATALOG_TILE = 56,
    CATALOG_SMALL = 18,
    CATALOG_TREE = 36,
    CATALOG_HISTORY = 50,
    CATALOG_TERMS = 16
};
typedef struct {
    HWND list, previous, forward, starred, mode, subfolders, plants, parameter, terms, split[2], folders_title,
        results_title;
    Json *items, *terms_list, *history;
    int cursor;
    bool folders, results, tiles, forced;
    double size[3], start_size[3];
    int sizes[3], first, second, drag_start, drag_size[2];
} CatalogPane;
typedef struct {
    HIMAGELIST images[2];
    uint64_t hashes[CATALOG_ICONS];
    unsigned next;
    int queue[CATALOG_ICONS], pending;
} CatalogImages;
typedef struct {
    HWND host, search, tree, preview, info, home, filter, use, more, favorite, status, slider, layer_grid;
    int dpi, index, level, view, tool, variant, open_views, open_page;
    unsigned file_stamp;
    uint64_t revision, catalog_stamp, selection_stamp;
    unsigned generation;
    bool filling, visible, favorites, deep, show_preview, show_details;
    char selected[1024], filter_path[1024], active_item[512];
    wchar_t query[MAX_QUERY];
    Json *rows;
    HTREEITEM *handles;
    int capacity;
    SpecPreview model;
    MaterialMap map;
    FinishStrip *strip;
    CatalogPane *catalog;
    CatalogImages pictures;
    HWND child_list, value, option;
    int placement;
    char defaults_key[64];
    uint64_t tool_stamp;
    Json *fields;
    Json *child_family;
    HIMAGELIST child_icons;
    bool child_dark, child_tiles;
    int child_dpi;
    HWND key_list;
    Route route;
    Json *walk, *frame;
    int ticks;
    bool playing, preview_shown;
    double elapsed, offset;
    ULONGLONG start;
    char route_id[256];
    int preview_mode;
    bool moved, tracking;
    POINT previous;
} Browser;
static Browser browsers[PANEL_COUNT];
static void populate(Browser *b);
static void preview_selection(Browser *b);
static void activate(Browser *b, Json *row);
static void catalog_collect(Browser *b);
static void catalog_results(Browser *b);
static void catalog_save_view(Browser *b);
static void catalog_navigate(Browser *b);
static void catalog_init(Browser *b);
static void catalog_position(Browser *b, int w, int h);
static bool catalog_message(Browser *b, UINT message, WPARAM wp, LPARAM lp, LRESULT *reply);
static bool catalog_key(Browser *b, MSG *m, bool ctrl, bool shift);
static void catalog_dispose(Browser *b);
static void menu(Browser *b, POINT pt, bool context);
static HWND part(Browser *b, LPCWSTR cls, LPCWSTR label, DWORD style, int control);
static bool asset_panel(int p) {
    return p == P_BROWSER || p == P_MATERIALS || p == P_LIBRARY || p == P_OPENINGS;
}
static bool doc_panel(int p) {
    return p == P_PROJECT || p == P_WALK || p == P_CAMERAS;
}
static bool has_preview(int p) {
    return asset_panel(p) || doc_panel(p) || p == P_PROPERTIES;
}
static Json *asset_collection(int source) {
    switch (source) {
    case LIB_OBJECT:
        return get(app.lib.data, "items");
    case LIB_STYLE:
        return get(app.lib.data, "styles");
    case LIB_MATERIAL:
        return get(app.lib.data, "materials");
    case LIB_CUSTOM:
        return get(plan(), "customMaterials");
    case LIB_USER:
        return get(app.catalog, "customMaterials");
    }
    return NULL;
}
static Json *asset_of(Json *row) {
    int source = (int)num(row, "source");
    Json *a = asset_collection(source);
    const char *key = text(row, "ref");
    // The embedded object list is immutable. Avoid a full ID scan per search result.
    if (source == LIB_OBJECT && get(row, "objectIndex")) {
        Json *item = at(a, (int)num(row, "objectIndex"));
        if (is(item, "id", key))
            return item;
    }
    return a && a->kind == OBJECT ? get(a, key) : find_id(a, key);
}

static Json *recent_finish(int index) {
    Json *current = paint_current(), *recent = property(app.prefs, "materials.recent");
    EACH (recent, i) {
        Json *m = catalog_material(plan(), str(at(recent, i)));
        if (m && m != current && !index--)
            return m;
    }
    return NULL;
}
// Limit each 256-entry thumbnail cache to about 13 MiB, even at the
// largest Windows text and icon scales.
static int thumbnail_px(int size) {
    return (int)fmin(112, ui_px(size));
}
static void clear_swatches(FinishStrip *m) {
    if (!m)
        return;
    m->next = 0;
    if (m->icons)
        ImageList_RemoveAll(m->icons);
    memset(m->hashes, 0, sizeof m->hashes);
}
static HBITMAP swatch_bitmap(Json *m, int size) {
    MaterialMap map;
    Json *p = find_id(get(app.catalog, "customMaterials"), id(m)) == m ? app.catalog : plan();
    material_properties(&map, p, m);
    material_pixels(&map, p, size, false);
    BITMAPINFO bi = {.bmiHeader = {.biSize = sizeof(BITMAPINFOHEADER),
                                   .biWidth = size,
                                   .biHeight = -size,
                                   .biPlanes = 1,
                                   .biBitCount = 32,
                                   .biCompression = BI_RGB}};
    void *pixels = NULL;
    HBITMAP bitmap = CreateDIBSection(NULL, &bi, DIB_RGB_COLORS, &pixels, NULL, 0);
    if (bitmap && pixels) {
        uint32_t *px = pixels;
        for (int y = 0; y < size; y++)
            for (int x = 0; x < size; x++) {
                uint32_t c = texture_color(&map, v((x + .5) / size, (y + .5) / size));
                double opacity = map.opacity * (c >> 24) / 255.;
                uint32_t base = ((x / 5 + y / 5) & 1) ? 0xc0c0c0 : 0xf4f4f4;
                px[y * size + x] = 0xff000000u | blend_color(base, c & 0xffffff, opacity);
            }
    }
    free_material_map(&map);
    return bitmap;
}
static int swatch_index(FinishStrip *f, Json *m) {
    if (!f || !f->icons || !m)
        return I_IMAGENONE;
    uint64_t stamp = json_stamp(0, m);
    int n = ImageList_GetImageCount(f->icons);
    for (int i = 0; i < n; i++)
        if (f->hashes[i] == stamp)
            return i;
    HBITMAP bitmap = swatch_bitmap(m, thumbnail_px(SWATCH_PIXELS));
    int index = I_IMAGENONE;
    if (bitmap) {
        if (n < SWATCHES)
            index = ImageList_Add(f->icons, bitmap, NULL);
        else {
            int i = (int)(f->next++ % SWATCHES);
            if (ImageList_Replace(f->icons, i, bitmap, NULL))
                index = i;
        }
        if (index >= 0)
            f->hashes[index] = stamp;
        DeleteObject(bitmap);
    }
    return index;
}

static void size_browser(Browser *b);
static void update_strip(Browser *b, bool force) {
    FinishStrip *f = b->strip;
    if (!f || !app.prefs)
        return;
    Json *prefs = get(app.prefs, "materials");
    uint64_t stamp = json_stamp(0, prefs);
    if (!force && stamp == f->stamp)
        return;
    f->stamp = stamp;
    Json *m = paint_current();
    wchar_t name[512];
    wide(name, COUNT(name), m ? text(m, "name") : "Default finish");
    SetWindowTextW(f->active, name);
    SetWindowTextW(f->paint, app.tool == PAINT_TOOL && !app.variant ? L"Stop" : L"Paint");
    SetWindowTextW(f->pick, app.tool == PAINT_TOOL && app.variant == PAINT_PICK ? L"Picking" : L"Pick");
    SetWindowTextW(f->edit, find_id(get(plan(), "customMaterials"), id(m)) ? L"Edit..." : L"Copy...");
    EnableWindow(f->edit, m != NULL);
    SetWindowTextW(f->restore, m ? L"Default" : L"Previous");
    static const char *scopes[] = {"component", "object", "room", "floor", "plan"};
    bool edit = app.tool == PAINT_TOOL && app.variant == PAINT_EDIT;
    const char *scope = text(prefs, edit ? "adjustScope" : "scope");
    int current = edit ? 4 : 0;
    for (int i = 0; i < COUNT(scopes); i++)
        if (SAME(scope, scopes[i]))
            current = i;
    SendMessageW(f->scope, CB_SETCURSEL, current, 0);
    CheckDlgButton(b->host, B_MATCH, option(prefs, "match", true) ? BST_CHECKED : BST_UNCHECKED);
    CheckDlgButton(b->host, B_BLEND, flag(prefs, "blend") ? BST_CHECKED : BST_UNCHECKED);
    CheckDlgButton(b->host, B_ONLY, f->used ? BST_CHECKED : BST_UNCHECKED);
    EnableWindow(f->match, !edit && (current == 1 || current == 2));
    EnableWindow(f->blend, !edit && m && !*text(m, "texture"));
    int old = f->count;
    f->count = 0;
    for (int i = 0; i < RECENT_SWATCHES; i++) {
        Json *item = recent_finish(i);
        if (!item)
            break;
        wide(name, COUNT(name), text(item, "name"));
        SetWindowTextW(f->recent[i], name);
        InvalidateRect(f->recent[i], NULL, TRUE);
        f->count++;
    }
    if (old != f->count)
        size_browser(b);
}

static Json *row_of(Browser *b, HTREEITEM h) {
    if (!h)
        return NULL;
    TVITEMW tv = {.mask = TVIF_PARAM, .hItem = h};
    return TreeView_GetItem(b->tree, &tv) ? at(b->rows, (int)tv.lParam - 1) : NULL;
}
static Json *current_row(Browser *b) {
    if (b->catalog) {
        HWND list = b->catalog->list;
        int index = ListView_GetNextItem(list, -1, LVNI_SELECTED);
        LVITEMW item = {.mask = LVIF_PARAM, .iItem = index};
        if (index >= 0 && ListView_GetItem(list, &item))
            return at(b->catalog->items, (int)item.lParam - 1);
    }
    return row_of(b, TreeView_GetSelection(b->tree));
}
static HTREEITEM handle_of(Browser *b, Json *row) {
    int n = (int)num(row, "index");
    return row && n >= 0 && n < b->capacity ? b->handles[n] : NULL;
}
static Json *new_row(Browser *b, Json *parent, int type, const char *key, const char *label) {
    int n = count(b->rows);
    if (n >= MAX_TREE_ITEMS)
        return NULL;
    if (n >= b->capacity) {
        b->capacity = (int)fmin(MAX_TREE_ITEMS, fmax(64, b->capacity * 2));
        b->handles = resize(b->handles, sizeof(HTREEITEM) * (size_t)b->capacity);
    }
    Json *r = push(b->rows, node(OBJECT));
    setnum(r, "index", n);
    setnum(r, "type", type);
    setstr(r, "id", key);
    setstr(r, "label", label);
    wchar_t title[1024];
    wide(title, COUNT(title), label);
    TVINSERTSTRUCTW t = {0};
    t.hParent = parent ? handle_of(b, parent) : TVI_ROOT;
    t.hInsertAfter = TVI_LAST;
    t.item.mask = TVIF_TEXT | TVIF_PARAM;
    if (b->strip || (!b->catalog && b->pictures.images[0])) {
        t.item.mask |= TVIF_IMAGE | TVIF_SELECTEDIMAGE;
        t.item.iImage = t.item.iSelectedImage = type == NODE_ASSET ? I_IMAGECALLBACK : I_IMAGENONE;
    }
    t.item.pszText = title;
    t.item.lParam = n + 1;
    b->handles[n] = TreeView_InsertItem(b->tree, &t);
    return r;
}
static bool match_label(Browser *b, const char *label, const char *extra) {
    if (!*b->query)
        return true;
    wchar_t buf[1400];
    wide(buf, COUNT(buf), label);
    if (contains(buf, b->query))
        return true;
    wide(buf, COUNT(buf), extra ? extra : "");
    return contains(buf, b->query);
}
static Json *group_row(Browser *b, Json *parent, const char *key, const char *label, bool expanded) {
    Json *row = find_id(b->rows, key);
    if (row)
        return row;
    row = new_row(b, parent, NODE_FOLDER, key, label);
    if (row)
        setbool(row, "expanded", expanded);
    return row;
}
static Json *command_row(Browser *b, Json *parent, int cmd, const char *name, const char *hint) {
    if (!name || !*name)
        name = action_name(cmd);
    if (!match_label(b, name, hint))
        return NULL;
    char key[128];
    snprintf(key, sizeof key, "cmd:%d", cmd);
    Json *r = new_row(b, parent, NODE_COMMAND, key, name);
    if (r) {
        setnum(r, "command", cmd);
        if (hint)
            setstr(r, "hint", hint);
    }
    return r;
}
static bool member(Json *a, const char *key) {
    EACH (a, i)
        if (SAME(str(at(a, i)), key))
            return true;
    return false;
}
static Json *fav_items(void) {
    return property(app.prefs, "libraryBrowser.favorites");
}
static void favorite(Browser *b, Json *r) {
    if (!r || num(r, "type") != NODE_ASSET)
        return;
    Json *prefs = ensure(app.prefs, "libraryBrowser", OBJECT);
    Json *fav = ensure(prefs, "favorites", ARRAY);
    if (!fav)
        return;
    if (member(fav, id(r))) {
        for (int i = count(fav) - 1; i >= 0; i--)
            if (SAME(str(at(fav, i)), id(r)))
                remove_at(fav, i);
    } else {
        while (count(fav) >= MAX_FAVORITES)
            remove_at(fav, 0);
        push(fav, string_value(id(r)));
    }
    SetTimer(app.main, 8, 300, NULL);
    populate(b);
}
static Json *asset_folder(Browser *b, const char *path) {
    char part[1024];
    size_t len = strlen(path);
    if (!len || len >= sizeof part)
        return NULL;
    Json *g = NULL;
    size_t offset = 0;
    for (size_t i = 0; i <= len; i++)
        if (!path[i] || path[i] == '/') {
            memcpy(part, path, i);
            part[i] = 0;
            if ((b->index == P_LIBRARY || b->index == P_OPENINGS) && (!offset || (offset == 5 && path[i]))) {
                offset = i + 1;
                continue;
            }
            const char *name = offset ? part + offset : root_names[SAME(part, "user")];
            bool doors = b->index == P_OPENINGS && (SAME(name, "Doors") || SAME(name, "Windows") ||
                                                    SAME(name, "Hinged") || SAME(name, "Hung & Fixed"));
            g = group_row(b, g, part, name,
                          !offset || *b->query || b->favorites || doors ||
                              (*b->filter_path && !strncmp(b->filter_path, part, i)));
            if (!g)
                return NULL;
            offset = i + 1;
        }
    return g;
}
static int folder_order(const char *key) {
    const char *order[] = {"core",
                           "user",
                           "core/Architectural",
                           "core/Interiors",
                           "core/Exteriors",
                           "core/Materials",
                           "core/Shapes",
                           "core/Architectural/Doors",
                           "core/Architectural/Windows",
                           "core/Architectural/Doorways"};
    for (int i = 0; i < COUNT(order); i++)
        if (SAME(order[i], key))
            return i;
    return COUNT(order);
}
static int CALLBACK compare_assets(LPARAM left, LPARAM right, LPARAM data) {
    Browser *b = (Browser *)data;
    Json *a = at(b->rows, (int)left - 1), *c = at(b->rows, (int)right - 1);
    int ta = (int)num(a, "type"), tc = (int)num(c, "type");
    if (ta != tc)
        return ta - tc;
    if (ta == NODE_FOLDER) {
        int order = folder_order(id(a)) - folder_order(id(c));
        if (order)
            return order;
    }
    if (b->index == P_OPENINGS && ta == NODE_ASSET) {
        double delta = num(asset_of(a), "order") - num(asset_of(c), "order");
        if (delta)
            return delta < 0 ? -1 : 1;
    }
    return _stricmp(text(a, "label"), text(c, "label"));
}
static uint64_t catalog_stamp(Browser *b) {
    uint64_t stamp = json_stamp(0, fav_items());
    if (b->index == P_BROWSER || b->index == P_MATERIALS) {
        stamp = json_stamp(stamp, asset_collection(LIB_CUSTOM));
        stamp = json_stamp(stamp, asset_collection(LIB_USER));
    }
    return stamp;
}
static void catalog_rows(Browser *b) {
    b->catalog_stamp = catalog_stamp(b);
    if (b->catalog) {
        catalog_collect(b);
        return;
    }
    int p = b->index;
    FinishStrip *f = b->strip;
    if (f && f->used && (!f->uses || f->revision != b->revision)) {
        drop(f->uses);
        f->uses = used_materials(plan());
        f->revision = b->revision;
    }
    bool compact = p == P_OPENINGS || p == P_LIBRARY;
    if (!*b->filter_path && !compact) {
        asset_folder(b, "core");
        if (p == P_BROWSER || p == P_MATERIALS)
            asset_folder(b, "user");
    }
    Json *fav = fav_items();
    for (int source = 0; source <= LIB_USER; source++) {
        if ((p == P_MATERIALS && source < LIB_MATERIAL) || (p == P_LIBRARY && source != LIB_OBJECT) ||
            (p == P_OPENINGS && source != LIB_STYLE))
            continue;
        Json *a = asset_collection(source);
        EACH (a, i) {
            Json *item = at(a, i);
            char path[1024], key[1024];
            if (f && f->used) {
                Json *entry = find_id(f->uses, id(item));
                if (!num(entry, "uses") && !flag(entry, "assigned") && !flag(entry, "linked"))
                    continue;
            }
            if (!*id(item) || !library_path(item, source, path))
                continue;
            if ((source == LIB_MATERIAL || source == LIB_USER) &&
                find_id(asset_collection(LIB_CUSTOM), id(item)))
                continue;
            if (*b->filter_path) {
                size_t n = strlen(b->filter_path);
                if (strncmp(path, b->filter_path, n) ||
                    (path[n] && (path[n] != '/' || (!b->deep && !*b->query))))
                    continue;
            }
            snprintf(key, sizeof key, "%s:%s", source_prefix[source], id(item));
            bool starred = member(fav, key);
            if ((b->favorites && !starred) || !library_match(item, source, path, b->query))
                continue;
            Json *g = compact && *b->query ? NULL : asset_folder(b, path);
            char label[1024];
            snprintf(label, sizeof label, "%s%s", starred ? "* " : "", asset_name(item, source));
            Json *r = new_row(b, g, NODE_ASSET, key, label);
            if (!r)
                break;
            setnum(r, "source", source);
            setstr(r, "ref", id(item));
            setstr(r, "path", path);
            if (*text(item, "note"))
                setstr(r, "hint", text(item, "note"));
        }
    }
    if (compact) {
        TVSORTCB roots = {TVI_ROOT, compare_assets, (LPARAM)b};
        TreeView_SortChildrenCB(b->tree, &roots, 0);
    }
    EACH (b->rows, i) {
        Json *r = at(b->rows, i);
        if (num(r, "type") != NODE_FOLDER)
            continue;
        TVSORTCB sort = {handle_of(b, r), compare_assets, (LPARAM)b};
        TreeView_SortChildrenCB(b->tree, &sort, 0);
    }
}

static Json *project_row(Browser *b, Json *g, Json *o, int type, const char *name, const char *hint) {
    if (!match_label(b, name, hint))
        return NULL;
    char key[1024];
    snprintf(key, sizeof key, "%s/%s", id(g), id(o));
    Json *r = new_row(b, g, type, key, name);
    if (r) {
        setstr(r, "ref", id(o));
        if (hint)
            setstr(r, "hint", hint);
    }
    return r;
}
static void mark_open(Browser *b, Json *r, bool open) {
    if (r && open) {
        TreeView_SetItemState(b->tree, handle_of(b, r), TVIS_BOLD, TVIS_BOLD);
        setbool(r, "open", true);
    }
}
static int open_page(void) {
    HWND h = workspace_find(SHEETS);
    return h ? ListBox_GetCurSel(GetDlgItem(h, 10)) - 1 : -2;
}
static void project_rows(Browser *b) {
    int p = b->index;
    Json *doc = NULL;
    char document[1024] = "Untitled";
    if (*app.path) {
        const wchar_t *file = wcsrchr(app.path, L'\\');
        if (!WideCharToMultiByte(CP_UTF8, 0, file ? file + 1 : app.path, -1, document, COUNT(document), NULL,
                                 NULL))
            strcpy(document, "Current plan");
    }
    char label[1280], hint[1536];
    Json *levels = get(plan(), "levels");
    if (p == P_PROJECT) {
        snprintf(label, sizeof label, "%s (plan)", document);
        doc = group_row(b, NULL, "doc", label, true);
        mark_open(b, doc, true);
        char path[1280];
        if (!*app.path)
            strcpy(path, "Not saved to a file yet");
        else if (!WideCharToMultiByte(CP_UTF8, 0, app.path, -1, path, COUNT(path), NULL, NULL))
            strcpy(path, document);
        snprintf(hint, sizeof hint, "Floors  %d\r\n%s", count(levels), path);
        setstr(doc, "hint", hint);
    }
    if (p != P_WALK) {
        Json *cams = get(plan(), "cameras");
        Json *normal = group_row(b, doc, "doc/cameras", "Cameras", true);
        Json *sections = group_row(b, doc, "doc/sections", "Cross Sections", true);
        EACH (cams, i) {
            Json *c = at(cams, i);
            bool section = get(c, "section") != NULL;
            Json *floor0 = find_id(levels, text(c, "levelId"));
            char projection[128];
            if (is(c, "kind", "orthographic"))
                strcpy(projection, "Orthographic");
            else
                snprintf(projection, sizeof projection, "Perspective, %.0f\xc2\xb0 field of view",
                         number(c, "fov", 60));
            snprintf(hint, sizeof hint, "%s  %s%s%s\r\n%s", camera_type_name(c), text(c, "label"),
                     floor0 ? "\r\n" : "", text(floor0, "name"), projection);
            Json *row = project_row(b, section ? sections : normal, c, NODE_CAMERA,
                                    *text(c, "name") ? text(c, "name") : "Camera", hint);
            mark_open(b, row, saved_camera_slot(id(c)) > 0);
        }
        TreeView_SortChildren(b->tree, handle_of(b, normal), FALSE);
        TreeView_SortChildren(b->tree, handle_of(b, sections), FALSE);
        if (p == P_CAMERAS) {
            command_row(b, NULL, CAM_PLACE, "Place a camera", NULL);
            command_row(b, NULL, CAM_SECTION, "Draw a cross section", NULL);
            command_row(b, NULL, CAM_SAVE, "Save the current view", NULL);
        }
    }
    Json *walks = get(plan(), "walkPaths");
    if (count(walks) || p != P_PROJECT) {
        Json *paths = group_row(b, doc, "doc/walks", "Walkthroughs", true);
        EACH (walks, i) {
            Json *path = at(walks, i);
            project_row(b, paths, path, NODE_PATH, *text(path, "name") ? text(path, "name") : "Walkthrough",
                        "Open this path and preview the walkthrough.");
        }
        if (p == P_WALK) {
            command_row(b, NULL, WALK_PATH, "Draw a walkthrough path", NULL);
            command_row(b, NULL, CAM_PATH, "Create an orbital path", NULL);
            command_row(b, NULL, WALK_PLAY, "Play", NULL);
            command_row(b, NULL, WALK_STOP, "Stop", NULL);
            command_row(b, NULL, WALK_KEY_ADD, "Add a key frame", NULL);
            command_row(b, NULL, WALK_KEY_DELETE, "Remove a key frame", NULL);
            command_row(b, NULL, WALK_FILE, "Export movie...", NULL);
        }
    }
    if (p != P_PROJECT)
        return;
    Json *floors = group_row(b, doc, "doc/floors", "Floor Levels", true);
    int first = 0;
    while (first < count(levels) && !is(at(levels, first), "kind", "floor"))
        first++;
    if (first >= count(levels))
        first = 0;
    EACH (levels, i) {
        Json *level = at(levels, i);
        char a[64], h[64];
        plan_length(a, num(level, "elevation"), plan());
        plan_length(h, num(level, "height"), plan());
        snprintf(hint, sizeof hint, "Floor %d\r\nElevation %s, wall height %s", i - first + 1, a, h);
        snprintf(label, sizeof label, "%s%s", text(level, "name"), i == app.level ? " (current)" : "");
        mark_open(b, project_row(b, floors, level, NODE_FLOOR, label, hint), i == app.level);
    }
    Json *lists = group_row(b, doc, "doc/mlists", "Materials Lists", false);
    mark_open(b, command_row(b, lists, ESTIMATE, "Materials List", "Calculate the materials for this plan."),
              workspace_find(ESTIMATE) != NULL);
    Json *saved = get(plan(), "materialsLists");
    EACH (saved, i) {
        Json *o = at(saved, i);
        project_row(b, lists, o, NODE_LIST, text(o, "name"),
                    is(o, "kind", "report") ? "Saved report" : "Live list");
    }
    Json *views = group_row(b, doc, "doc/planviews", "Plan Views", false);
    Json *sets = get(plan(), "layerSets");
    EACH (sets, i) {
        Json *o = at(sets, i);
        snprintf(label, sizeof label, "%s View%s", text(o, "name"),
                 is(plan(), "activeLayerSet", id(o)) ? " (current)" : "");
        snprintf(hint, sizeof hint, "Saved Plan View\r\nLayer set  %s", text(o, "name"));
        mark_open(b, project_row(b, views, o, NODE_LAYER_SET, label, hint),
                  is(plan(), "activeLayerSet", id(o)));
    }
    Json *schedules = group_row(b, doc, "doc/schedules", "Schedules", false);
    Json *defs = get(app.lib.data, "schedules");
    EACH (defs, i) {
        Json *o = at(defs, i);
        Json *cols = get(o, "columns");
        strcpy(hint, "Schedule\r\n");
        EACH (cols, j) {
            size_t used = strlen(hint);
            snprintf(hint + used, sizeof hint - used, "%s%s", j ? ", " : "", text(at(cols, j), "label"));
        }
        project_row(b, schedules, o, NODE_SCHEDULE, text(o, "title"), hint);
    }
    TreeView_SortChildren(b->tree, handle_of(b, schedules), FALSE);
    snprintf(label, sizeof label, "%s (layout)", document);
    Json *layout = group_row(b, NULL, "layout", label, true);
    Json *pages = group_row(b, layout, "layout/pages", "Pages", true);
    int current = open_page();
    mark_open(b, layout, current >= -1);
    mark_open(b, command_row(b, pages, SHEETS, "Open Layout", NULL), current >= -1);
    Json *sheets = property(plan(), "layout.sheets");
    snprintf(hint, sizeof hint, "Pages  %d", count(sheets));
    setstr(layout, "hint", hint);
    EACH (sheets, i) {
        Json *s = at(sheets, i);
        snprintf(label, sizeof label, "%s   %s", text(s, "number"), text(s, "name"));
        int items = count(get(s, "items"));
        snprintf(hint, sizeof hint, "%s page    %s %s\r\nItems  %d%s%s", items ? "Used" : "Blank",
                 text(s, "paper"), text(s, "orientation"), items, *text(s, "description") ? "\r\n" : "",
                 text(s, "description"));
        mark_open(b, project_row(b, pages, s, NODE_SHEET, label, hint), current == i);
    }
}
static void layer_rows(Browser *b) {
    Json *stats = layer_inventory();
    bool dim = app.view != PLAN_VIEW;
    Json *sets = get(plan(), "layerSets");
    if (count(sets)) {
        Json *group = group_row(b, NULL, "sets", "Saved Plan Views", false);
        EACH (sets, i) {
            Json *s = at(sets, i);
            project_row(b, group, s, NODE_LAYER_SET, text(s, "name"), "Change the active layer set.");
        }
    }
    Json *created = import_layers(plan());
    for (int k = 0; k < 3; k++) {
        Json *items = k == 2 ? created : k ? get(plan(), "userLayers") : get(app.lib.data, "layers");
        EACH (items, i) {
            Json *o = at(items, i);
            const char *category = k == 1 ? "User Defined" : text(o, "group");
            if (!match_label(b, text(o, "name"), category))
                continue;
            char key[512], label[1024], gid[512];
            snprintf(key, sizeof key, "%s%s", k == 1 ? "user:" : "", id(o));
            snprintf(gid, sizeof gid, "layers/%s", category);
            Json *stat = get(stats, key);
            bool selected0 = num(stat, "selected") > 0;
            if (flag(app.prefs, "layersUsedOnly") && !num(stat, "total"))
                continue;
            if (flag(app.prefs, "layersSelectedOnly") && selection_count() && !selected0)
                continue;
            bool shown = visible(plan(), key, dim);
            bool locked = layer_locked(key);
            Json *g = group_row(b, NULL, gid, *category ? category : "Other", true);
            snprintf(label, sizeof label, "[%c] %s%s%s", shown ? 'x' : ' ', text(o, "name"),
                     locked ? " (locked)" : "", selected0 ? " (selected)" : "");
            Json *row = new_row(b, g, NODE_LAYER, key, label);
            if (row) {
                char hint[280];
                snprintf(hint, sizeof hint, "%d objects, %d selected. Plan %s, 3D %s. %s",
                         (int)num(stat, "total"), (int)num(stat, "selected"),
                         visible(plan(), key, false) ? "on" : "off", visible(plan(), key, true) ? "on" : "off",
                         locked ? "Locked. Right-click to unlock." : "Right-click for layer options.");
                setstr(row, "hint", hint);
            }
        }
    }
    drop(created);
    drop(stats);
    command_row(b, NULL, MANAGE_LAYERS, "Layer Display Options...", NULL);
    command_row(b, NULL, NEW_LAYER, "New Layer...", NULL);
}
static void history_rows(Browser *b) {
    EnableWindow(b->home, app.doc.current > 0);
    EnableWindow(b->favorite, app.doc.current < app.doc.last);
    if (!app.doc.max_undos) {
        command_row(b, NULL, PREFERENCES, "Undo is turned off",
                    "Open Preferences and choose General to enable Undo.");
        return;
    }
    for (int i = 0; i <= app.doc.last; i++) {
        Snapshot *s = &app.doc.history[i];
        char label[260], key[48];
        snprintf(key, sizeof key, "step:%d", i);
        snprintf(label, sizeof label, "%s%d. %s  %s%s", i == app.doc.current ? "Current: " : "", i,
                 s->time_label, s->label, s->revision == app.doc.saved ? " (saved)" : "");
        if (!match_label(b, label, NULL))
            continue;
        Json *r = new_row(b, NULL, NODE_STEP, key, label);
        setnum(r, "step", i);
        setstr(r, "hint",
               i <= app.doc.current ? "Return to this step. You can redo later steps until the next edit."
                                    : "Redo through this step.");
        if (i == app.doc.current) {
            mark_open(b, r, true);
            snprintf(b->selected, sizeof b->selected, "%s", key);
        }
    }
}
static void info_row(Browser *b, Json *g, const char *key, const char *label, const char *value) {
    if (!*value)
        return;
    char line[1024];
    snprintf(line, sizeof line, "%s   %s", label, value);
    if (match_label(b, line, NULL))
        new_row(b, g, NODE_INFO, key, line);
}

enum { B_VALUE = 76, B_OPTION };
static int property_units(int kind) {
    return kind == ROOF_PITCH && flag(settings(plan()), "roofPitchDegrees") ? PITCH_ANGLE : kind;
}
static void property_value(Json *m, char value[4096]) {
    Json *v0 = get(m, "value");
    int kind = property_units((int)num(m, "type"));
    double n = num(m, "value");
    if (flag(m, "mixed")) {
        strcpy(value, "Multiple values");
        return;
    }
    if (kind == CHECK_BOX)
        strcpy(value, flag(m, "value") ? "Yes" : "No");
    else if (kind == CHOICE) {
        Json *item = find_id(get(m, "items"), str(v0));
        snprintf(value, 4096, "%s", item ? text(item, "label") : str(v0));
    } else if (kind == LABEL || kind == HEX_COLOR)
        snprintf(value, 4096, "%s", str(v0));
    else if (kind == DISTANCE || kind == POSITIVE)
        plan_length(value, n, plan());
    else if (kind == PAPER_LENGTH || kind == PAPER_HEIGHT)
        format_measurement(value, kind == PAPER_HEIGHT ? n * .718 / 72 : n, units(plan()) >= MM ? MM : INCHES,
                           64, 1);
    else
        snprintf(value, 4096, "%.10g",
                 kind == DEGREES       ? n * 180 / PI
                 : kind == PITCH_ANGLE ? atan(n / 12) * 180 / PI
                                       : n);
}
static void property_field_rows(Browser *b) {
    EACH (b->fields, i) {
        Json *m = at(b->fields, i);
        int kind = (int)num(m, "type");
        if (kind == ACTION_FIELD || kind == READ_FIELD)
            continue;
        const char *section = text(m, "page");
        char value[4096], line[1024], page[1100], key[1100];
        property_value(m, value);
        const char *suffix =
            kind == ROOF_PITCH ? (property_units(kind) == PITCH_ANGLE ? " (degrees)" : " (in 12)") : "";
        format_utf8(line, sizeof line, "%s%s   %.800s", text(m, "label"), suffix, value);
        if (!match_label(b, line, section))
            continue;
        snprintf(page, sizeof page, "page:%s", section);
        snprintf(key, sizeof key, "prop:%s", m->key);
        Json *g = group_row(b, NULL, page, section, true);
        Json *r = new_row(b, g, NODE_FIELD, key, line);
        if (r)
            setstr(r, "field", m->key);
    }
}
static void floor_property_rows(Browser *b) {
    Json *level = floor_data();
    const Setting f[] = {
        {L"Floor", "name", L"Floor name", LABEL},
        {L"Floor", "height", L"Ceiling height", POSITIVE, 96, is(level, "kind", "floor") ? 24 : 1, 12000},
        {L"Floor", "floorThickness", L"Floor thickness", DISTANCE, 0, 0, 1200}};
    b->fields = node(OBJECT);
    Json *g = group_row(b, NULL, "page:Floor", text(level, "name"), true);
    for (int i = 0; i < COUNT(f); i++) {
        Json *m = put(b->fields, f[i].path, node(OBJECT));
        char label[128];
        WideCharToMultiByte(CP_UTF8, 0, f[i].label, -1, label, sizeof label, NULL, NULL);
        setstr(m, "page", "Floor");
        setstr(m, "label", label);
        setnum(m, "type", f[i].type);
        setnum(m, "min", f[i].min);
        setnum(m, "max", f[i].max);
        put(m, "value", copy(get(level, f[i].path)));
    }
    property_field_rows(b);
    char value[64];
    plan_length(value, num(level, "elevation"), plan());
    info_row(b, g, "elevation", "Floor elevation", value);
    Json *levels = get(plan(), "levels");
    double all = 0, current = 0;
    EACH (levels, i) {
        Faces rooms = app.level == i ? app.faces : detect(plan(), id(at(levels, i)));
        double area = 0;
        for (int j = 0; j < rooms.n; j++)
            area += rooms.room[j].area;
        all += area;
        if (app.level == i)
            current = area;
        else
            free_faces(&rooms);
    }
    g = group_row(b, NULL, "totals", "Plan totals", true);
    snprintf(value, sizeof value, "%d", app.faces.n);
    info_row(b, g, "roomCount", "Rooms on this floor", value);
    format_area(value, current, units(plan()));
    info_row(b, g, "floorArea", "Area on this floor", value);
    snprintf(value, sizeof value, "%d", count(levels));
    info_row(b, g, "floorCount", "Floors", value);
    format_area(value, all, units(plan()));
    info_row(b, g, "planArea", "Total interior area", value);
}
static void selection_actions(Browser *b, Json *g) {
    int n = selection_count();
    if (n < 2)
        return;
    Json *counts = node(OBJECT);
    for (int i = 0; i < n; i++) {
        const char *kind = entity_group(plan(), selected_at(i));
        if (!*kind)
            kind = "items";
        setnum(counts, kind, num(counts, kind) + 1);
    }
    EACH (counts, j) {
        Json *o = at(counts, j);
        char label[160], key[160];
        snprintf(label, sizeof label, "%d %s", (int)o->number, o->key);
        snprintf(key, sizeof key, "summary:%s", o->key);
        if (match_label(b, label, NULL))
            new_row(b, g, NODE_INFO, key, label);
    }
    drop(counts);
    command_row(b, g, ROTATE_ITEM, "Rotate 90 degrees", NULL);
    command_row(b, g, DELETE_ITEM, "Delete selected objects", NULL);
}
static Json *property_item(Browser *b, Json *row) {
    return num(row, "type") == NODE_FIELD ? get(b->fields, text(row, "field")) : NULL;
}
static HWND property_input(Browser *b, Json *m) {
    int kind = (int)num(m, "type");
    return kind == CHECK_BOX || kind == CHOICE ? b->option : b->value;
}
static void property_load(Browser *b, Json *m) {
    if (!b->value)
        return;
    if (!m) {
        ShowWindow(b->value, SW_HIDE);
        ShowWindow(b->option, SW_HIDE);
        return;
    }
    bool mixed = flag(m, "mixed");
    HWND input = property_input(b, m);
    if (input == b->option) {
        ComboBox_ResetContent(input);
        int cur = -1;
        if ((int)num(m, "type") == CHECK_BOX) {
            ComboBox_AddString(input, L"No");
            ComboBox_AddString(input, L"Yes");
            cur = flag(m, "value");
        } else {
            Json *list = get(m, "items");
            EACH (list, i) {
                Json *item = at(list, i);
                wchar_t label[512];
                wide(label, COUNT(label), text(item, "label"));
                int index = ComboBox_AddString(input, label);
                if (index >= 0)
                    ComboBox_SetItemData(input, index, i);
                if (is(m, "value", id(item)))
                    cur = index;
            }
        }
        ComboBox_SetCurSel(input, mixed ? -1 : cur);
    } else {
        char raw[4096];
        wchar_t label[1024];
        property_value(m, raw);
        wide(label, COUNT(label), raw);
        SetWindowTextW(input, mixed ? L"" : label);
        SendMessageW(input, EM_SETMODIFY, FALSE, 0);
        SendMessageW(input, EM_SETCUEBANNER, TRUE, (LPARAM)(mixed ? L"Multiple values" : L""));
    }
    EnableWindow(b->use, FALSE);
}
static void property_focus(Browser *b, Json *m) {
    HWND input = property_input(b, m);
    SetFocus(input);
    if (input == b->value)
        SendMessageW(input, EM_SETSEL, 0, -1);
}
// Placement choices affect the live tool. They never become plan settings.
static Json *tool_choice_field(Browser *b, const char *key, const char *label, const char *value) {
    Json *m = put(b->fields, key, node(OBJECT));
    setstr(m, "page", "Placement");
    setstr(m, "label", label);
    setnum(m, "type", CHOICE);
    setstr(m, "value", value);
    setbool(m, "tool", true);
    return put(m, "items", node(ARRAY));
}
static void tool_option(Json *choices, const char *key, const char *label) {
    Json *item = push(choices, node(OBJECT));
    setstr(item, "id", key);
    setstr(item, "label", label);
}
static bool in_cabinet_family(int cmd, Json *k) {
    if (cmd == CAB_BASE || cmd == CAB_WALL)
        return !is(k, "type", "filler") && is(k, "family", cmd == CAB_BASE ? "base" : "wall");
    if (cmd == CAB_TALL)
        return is(k, "family", "tall") && !is(k, "type", "filler");
    if (cmd == CAB_VANITY)
        return is(k, "family", "vanity") || is(k, "type", "linen");
    return k == cabinet_type(app.item);
}
static Json *placement_size(void) {
    Json *size = node(OBJECT);
    setstr(size, "catalogId", id(app.item));
    cabinet_size(plan(), size);
    return size;
}
static void width_option(Json *options, double width) {
    char key[48], label[64];
    snprintf(key, sizeof key, "%.12g", width);
    if (!find_id(options, key)) {
        plan_length(label, width, plan());
        tool_option(options, key, label);
    }
}
static void placement_choices(Browser *b, Json *g) {
    if (app.tool == WIRE) {
        Json *choices =
            tool_choice_field(b, "$from", "Connect each device from", app.wire_star ? "star" : "chain");
        tool_option(choices, "chain", "Previous device (daisy chain)");
        tool_option(choices, "star", "First device (home run)");
        if (app.wire_first)
            command_row(b, g, SELECT_TOOL, "Finish Wiring", NULL);
    }
    if (*mep_tool_kind(app.variant)) {
        Json *kinds = property(app.lib.data, "mep.kinds"), *kind = find_id(kinds, mep_tool_kind(app.variant));
        Json *choices = tool_choice_field(b, "$system", "System", id(kind));
        EACH (kinds, i) {
            Json *k = at(kinds, i);
            if (is(k, "family", text(kind, "family")))
                tool_option(choices, id(k), text(k, "title"));
        }
    }
    if (app.tool != PLACE || !app.item)
        return;
    if (app.variant == EL_OUTLET)
        command_row(b, g, EL_AUTO_OUTLET, "Auto Place Outlets", NULL);
    Json *size = NULL, *type = cabinet_type(app.item);
    if (type) {
        Json *types = property(app.lib.data, "cabinets.types");
        Json *choices = tool_choice_field(b, "$item", "Type", id(app.item));
        EACH (types, i) {
            Json *item = at(types, i);
            if (in_cabinet_family(app.variant, item))
                tool_option(choices, id(item), text(item, "name"));
        }
        size = placement_size();
        double def = num(size, "width"), current = number(app.tool_options, "width", def);
        setnum(size, "width", current);
        char key[48];
        snprintf(key, sizeof key, "%.12g", current);
        Json *widths = get(type, "widths"), *options = tool_choice_field(b, "$width", "Width", key);
        EACH (widths, i)
            width_option(options, at(widths, i)->number);
        width_option(options, def);
        width_option(options, current);
    } else if (app.variant == STRUCT_COLUMN || app.variant == STRUCT_SOFFIT) {
        Json *items = get(app.lib.data, "items"),
             *choices = tool_choice_field(b, "$item", "Style", id(app.item));
        EACH (items, i) {
            Json *item = at(items, i);
            if (is(item, "category", text(app.item, "category")))
                tool_option(choices, id(item), text(item, "name"));
        }
    }
    char w[64], d[64], h[64], label[224];
    Json *item = size ? size : app.item;
    plan_length(w, num(item, "width"), plan());
    plan_length(d, num(item, "depth"), plan());
    if (app.variant == STRUCT_COLUMN || app.variant == STRUCT_SOFFIT) {
        snprintf(label, sizeof label, "%s x %s", w, d);
        info_row(b, g, "size", "Size", label);
        if (app.variant == STRUCT_COLUMN)
            info_row(b, g, "height", "Height", "Floor to ceiling");
        else {
            plan_length(h, num(item, "elevation"), plan());
            snprintf(label, sizeof label, "Bottom at %s, up to the ceiling", h);
            info_row(b, g, "height", "Height", label);
        }
    } else {
        plan_length(h, num(item, "height"), plan());
        snprintf(label, sizeof label, "%s x %s x %s", w, d, h);
        info_row(b, g, "size", "Size", label);
    }
    drop(size);
    command_row(b, g, ROTATE_ITEM, "Rotate 90 degrees", "Rotate the next placement.");
    command_row(b, g, SELECT_TOOL, "Done", NULL);
    command_row(b, g, LIBRARY_PANEL, "Open Library Browser", NULL);
}
static bool apply_tool_choice(const char *key, const char *value) {
    if (SAME(key, "$paintLayer") && app.edit_mode == LAYER_PAINT) {
        if (strlen(value) >= sizeof app.picked_layer)
            return false;
        snprintf(app.picked_layer, sizeof app.picked_layer, "%s", value);
    } else if (SAME(key, "$from") && app.tool == WIRE) {
        app.wire_star = SAME(value, "star");
    } else if (SAME(key, "$system")) {
        int commands[] = {COLD, HOT, DRAIN, PIPE_VENT, PIPE_GAS, DUCT, DUCT_RETURN, DUCT_FLEX};
        int cmd = 0;
        for (int i = 0; i < COUNT(commands); i++)
            if (SAME(mep_tool_kind(commands[i]), value))
                cmd = commands[i];
        if (!cmd || !*mep_tool_kind(app.variant))
            return false;
        app.variant = cmd;
        app.tool = cmd == DUCT_RETURN || cmd == DUCT_FLEX ? DUCT
                   : cmd == PIPE_VENT || cmd == PIPE_GAS  ? COLD
                                                          : cmd;
        snprintf(app.action, sizeof app.action, "%s", action_name(cmd));
    } else if (SAME(key, "$item") && app.tool == PLACE) {
        Json *item = get(get(app.lib.data, "items"), value);
        if (!item)
            return false;
        choose_placement_item(item);
    } else if (SAME(key, "$width") && app.tool == PLACE && cabinet_type(app.item)) {
        double width = strtod(value, NULL);
        if (!isfinite(width) || width < .25 || width > 600)
            return false;
        Json *size = placement_size();
        if (fabs(num(size, "width") - width) < .0001)
            unset(app.tool_options, "width");
        else {
            if (!app.tool_options)
                app.tool_options = node(OBJECT);
            setnum(app.tool_options, "width", width);
        }
        drop(size);
    } else
        return false;
    return true;
}
static void property_apply(Browser *b) {
    Json *m = property_item(b, current_row(b));
    if (!m || b->filling || !IsWindowEnabled(b->use))
        return;
    int kind = (int)num(m, "type");
    Json *value = NULL;
    if (property_input(b, m) == b->option) {
        int pos = ComboBox_GetCurSel(b->option);
        if (pos < 0)
            return;
        if (kind == CHECK_BOX) {
            value = node(J_BOOL);
            value->number = pos != 0;
        } else {
            Json *item = at(get(m, "items"), (int)ComboBox_GetItemData(b->option, pos));
            if (!item)
                return;
            value = string_value(id(item));
        }
    } else {
        wchar_t buf[1024];
        char input[4096];
        GetWindowTextW(b->value, buf, COUNT(buf));
        if (flag(m, "mixed") && no_change_text(buf)) {
            property_load(b, m);
            SetFocus(b->tree);
            return;
        }
        Setting f = {.type = property_units(kind), .min = num(m, "min"), .max = num(m, "max")};
        if (!WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, buf, -1, input, sizeof input, NULL, NULL) ||
            !parse_setting(&f, input, units(plan()), &value)) {
            SetWindowTextW(b->info, L"Enter a valid value within the allowed range.");
            property_focus(b, m);
            return;
        }
    }
    Json *changes = node(OBJECT);
    put(changes, m->key, value);
    bool local = flag(m, "tool");
    if (!b->placement && !local)
        format_utf8(app.action, sizeof app.action, "Change %.80s", text(m, "label"));
    bool ok;
    if (app.sel && app.tool != WIRE && !local)
        ok = apply_selection_fields(changes);
    else if (b->placement || local) {
        ok = local ? apply_tool_choice(m->key, str(value)) : visit_placement(b->placement, b->fields, changes);
        if (ok) {
            browser_refresh(P_PROPERTIES, true);
            update_ui();
            redraw();
        }
    } else if (*b->defaults_key) {
        ok = visit_defaults(b->defaults_key, b->fields, changes);
        changed(ok);
    } else {
        ok = floor_settings(plan(), app.level, changes);
        if (ok)
            changed(true);
    }
    drop(changes);
    if (!ok) {
        SetWindowTextW(b->info, L"This setting does not fit. Check the dimensions and try again.");
        property_focus(b, property_item(b, current_row(b)));
    } else
        SetFocus(b->tree);
}
static int placement_command(void) {
    if (app.tool == PAINT_TOOL)
        return MAT_OPTIONS;
    if (opening_tool())
        return NEW_OPENING_OPTIONS;
    if (app.tool == STAIR)
        return NEW_STAIR_OPTIONS;
    if (site_placement(app.variant))
        return NEW_SITE_OPTIONS;
    if (app.tool == BEAM && !app.variant)
        return NEW_BEAM_OPTIONS;
    if (app.variant == DECK || app.variant == PATIO || app.variant == DRAW_PORCH)
        return NEW_DECK_OPTIONS;
    if (roof_placement() && app.variant != DORMER && app.variant != FLOAT_DORMER)
        return NEW_ROOF_OPTIONS;
    if (wall_preset(app.tool, app.variant))
        return NEW_WALL_OPTIONS;
    return 0;
}
static void next_placement(Browser *b) {
    int cmd = b->placement;
    const char *heading = action_name(app.variant ? app.variant : app.tool);
    if (!*heading)
        heading = "New placement";
    Json *g = group_row(b, NULL, "placement", heading, true);
    b->fields = node(OBJECT);
    if (!visit_placement(cmd, b->fields, NULL)) {
        drop(b->fields);
        b->fields = NULL;
    }
    switch (cmd) {
    case MAT_OPTIONS:
        info_row(b, g, "material", "Material", paint_current() ? text(paint_current(), "name") : "Default");
        command_row(b, g, cmd, "Material Painter Settings...", NULL);
        command_row(b, g, MATERIAL_PANEL, "Open Materials Library", NULL);
        command_row(b, g, PAINT_PICK, "Pick a Material", NULL);
        command_row(b, g, MAT_RESTORE, "Use Default Material", NULL);
        break;
    case NEW_WALL_OPTIONS: {
        bool rail = app.variant == DRAW_RAILING;
        bool foundation = app.tool == FOUNDATION || app.variant == SLAB_FOOTING;
        WallPreset *preset = wall_preset(app.tool, app.variant);
        command_row(b, g, cmd, rail ? "New Railing Settings..." : "New Wall Settings...", NULL);
        if (rail || (preset && (preset->width || preset->height || preset->kind)))
            command_row(b, g, RESET_WALL_OPTIONS, "Use Plan Defaults", NULL);
        if (foundation)
            command_row(b, g, FOUNDATION_DEFAULTS, "Foundation Defaults...", NULL);
        else if (rail)
            command_row(b, g, STAIR_DEFAULTS, "Stair and Ramp Defaults...", NULL);
        else
            command_row(b, g, WALL_DEFAULTS, "Wall Defaults...", NULL);
        break;
    }
    case NEW_OPENING_OPTIONS: {
        Json *opening = opening_preset();
        if (!get(b->fields, "style"))
            info_row(b, g, "style", "Style", text(definition(app.lib, opening), "label"));
        drop(opening);
        command_row(b, g, cmd, "New Opening Settings...", NULL);
        if (get(app.tool_options, "width") || get(app.tool_options, "height") || get(app.tool_options, "sill"))
            command_row(b, g, RESET_OPENING_OPTIONS, "Use Plan Defaults", NULL);
        command_row(b, g, OPENING_DEFAULTS, "Door and Window Defaults...", NULL);
        break;
    }
    case NEW_BEAM_OPTIONS: {
        Json *beam = node(OBJECT);
        beam_settings(beam, app.mouse, app.mouse);
        char label[256];
        beam_label(beam, false, label);
        info_row(b, g, "new-stock", "Size", label);
        drop(beam);
        command_row(b, g, cmd, "New Beam Settings...", NULL);
        if (app.beam_preset.plies)
            command_row(b, g, RESET_BEAM_OPTIONS, "Restore Beam Defaults", NULL);
        break;
    }
    case NEW_DECK_OPTIONS:
        command_row(b, g, cmd, "New Platform Settings...", NULL);
        command_row(b, g, RESET_DECK_OPTIONS, "Restore Defaults", NULL);
        break;
    case NEW_SITE_OPTIONS: {
        int v0 = app.variant;
        bool fence = v0 == SITE_FENCE, drive = v0 == DRIVE || v0 == SITE_DRIVE_CURVE || v0 == SITE_DRIVE_LINE;
        bool walk = v0 == SIDEWALK || v0 == SITE_WALK_CURVE || v0 == SITE_WALK_LINE;
        command_row(b, g, cmd, fence ? "New Fence Settings..." : "New Paving Settings...", NULL);
        if (!drive && !walk)
            command_row(b, g, RESET_SITE_OPTIONS, fence ? "Use Plan Defaults" : "Restore Default Material",
                        NULL);
        Json *row =
            command_row(b, g, DEFAULTS, "Edit Tool Defaults...", "These settings are saved in the plan.");
        if (row)
            setstr(row, "section",
                   fence                     ? "site-fencing"
                   : drive                   ? "site-driveways"
                   : walk || v0 == SITE_PATH ? "site-sidewalks"
                                             : "site");
        break;
    }
    case NEW_ROOF_OPTIONS:
        command_row(b, g, cmd, "New Placement Settings...", NULL);
        command_row(b, g, RESET_ROOF_OPTIONS,
                    app.variant == ROOF_PLANE || app.variant == CEILING_PLANE ? "Use Build Roof Defaults"
                                                                              : "Restore Defaults",
                    NULL);
        break;
    case NEW_STAIR_OPTIONS: {
        Json *st = stair_draft(app.mouse, app.mouse, true, false);
        char summary[256];
        stair_summary(st, summary);
        info_row(b, g, "st-info", "From this floor", summary);
        drop(st);
        if (app.stair_kind == 1 || app.stair_kind == 2)
            command_row(b, g, NEW_SHAPED_STAIR, "New Shaped Staircase...", NULL);
        command_row(b, g, cmd, "New Placement Settings...", NULL);
        if ((app.stair_kind == 0 || app.stair_kind == 6) && app.variant != STAIR_KIND)
            command_row(b, g, STAIR_DOWN, app.stair_down ? "Draw Up" : "Draw Down", NULL);
        command_row(b, g, RESET_STAIR_OPTIONS, "Use Plan Defaults", NULL);
        command_row(b, g, STAIR_DEFAULTS, "Stair and Ramp Defaults...", NULL);
        break;
    }
    }
    property_field_rows(b);
}
static const char *terrain_tool_setting(int cmd) {
    switch (cmd) {
    case SITE_HILL:
        return "site.hillHeight";
    case SITE_VALLEY:
        return "site.valleyDepth";
    case SITE_RAISED:
        return "site.raisedHeight";
    case SITE_LOWERED:
        return "site.loweredDepth";
    case SITE_WALL:
    case SITE_WALL_CURVE:
    case SITE_RETAIN:
    case SITE_RETAIN_CURVE:
        return "site.terrainWallHeight";
    case SITE_CURB:
    case SITE_CURB_CURVE:
        return "site.curbHeight";
    default:
        return NULL;
    }
}
static const char *tool_defaults(char buffer[64]) {
    int v0 = app.variant;
    if (frame_tool())
        return "framing";
    if (v0 == DORMER || v0 == FLOAT_DORMER)
        return "dormers";
    if (v0 >= CAM_PLACE && v0 <= CAM_WALL) {
        const char *keys[] = {"cameras.fullCamera", "cameras.section", "cameras.backClipped",
                              "cameras.wallElevation"};
        return keys[v0 - CAM_PLACE];
    }
    if (app.tool == WALK_PATH)
        return "cameras.walkPath";
    if (app.tool == WIRE)
        return "electrical-connection";
    if (v0 == SITE_PROPERTY)
        return "location";
    if ((app.tool >= SITE_BOUNDARY && app.tool <= SITE_VALLEY) || (v0 >= SITE_BOUNDARY && v0 <= SITE_VALLEY) ||
        (v0 >= SITE_SPLINE && v0 <= SITE_CURB_CURVE))
        return "site";
    if (v0 == TRIM_BOARD)
        return "corner-boards";
    if (v0 == TRIM_QUOIN)
        return "quoins";
    if (v0 == MOLD_LINE || v0 == MOLD_PATH)
        return "moldings";
    if (v0 == NOTE_RICH)
        return "rich-text";
    if (v0 == NOTE_CALLOUT)
        return "callouts";
    if (v0 == NOTE_MARK || v0 == NOTE_POINT || v0 == NOTE_FLAG || v0 == NOTE_CLOUD || v0 == NOTE_NORTH)
        return "markers";
    if (app.tool == TEXT_TOOL)
        return "text";
    if (app.tool == DIMENSION)
        return "dimensions";
    if (app.tool == PLACE && app.item) {
        if ((v0 >= EL_OUTLET && v0 <= EL_LIGHT) || get(app.item, "electrical"))
            return "electrical";
        if (!strncmp(text(app.item, "category"), "Plants/", 7))
            return "site-plants";
        if (!strncmp(text(app.item, "category"), "Cabinets", 8))
            return v0 == CAB_WALL || v0 == CAB_WALL_FILLER   ? "cabinets-wall"
                   : v0 == CAB_TALL || v0 == CAB_TALL_FILLER ? "cabinets-tall"
                                                             : "cabinets-base";
    }
    const char *kind = mep_tool_kind(v0 ? v0 : app.tool);
    if (*kind) {
        snprintf(buffer, 64, "mep-defaults-%s", kind);
        return buffer;
    }
    return NULL;
}
static bool device_field(const char *key) {
    const char *prefix = "electrical.library.";
    int v0 = app.variant;
    if (strncmp(key, prefix, strlen(prefix))) {
        if (v0 == EL_LIGHT || key[0] == '_')
            return false;
        if (SAME(key, "electrical.useDefaultHeights") || SAME(key, "electrical.cabinetSide"))
            return true;
        if (v0 == EL_SWITCH)
            return SAME(key, "electrical.switchHeight") || SAME(key, "electrical.autoSwitches");
        return SAME(key, "electrical.outletHeight") || SAME(key, "electrical.aboveCabinet") ||
               SAME(key, "electrical.garageHeight");
    }
    const char *slot = key + strlen(prefix);
    switch (v0) {
    case EL_OUTLET:
        return !strncmp(slot, "outlet", 6) && !SAME(slot, "outlet220");
    case EL_GFCI:
        return SAME(slot, "outletGfci") || SAME(slot, "outletExterior");
    case EL_220:
        return SAME(slot, "outlet220");
    case EL_SWITCH:
        return !strncmp(slot, "switch", 6);
    case EL_LIGHT:
        return !strncmp(slot, "light", 5) && !SAME(slot, "lightSink");
    }
    return false;
}
static void tool_property_rows(Browser *b) {
    b->placement = placement_command();
    b->defaults_key[0] = 0;
    if (b->placement) {
        next_placement(b);
        return;
    }
    char key[64];
    const char *section = tool_defaults(key);
    int tool = app.variant ? app.variant : app.tool;
    if (!section && (app.tool != PLACE || !app.item)) {
        floor_property_rows(b);
        return;
    }
    Json *g = group_row(b, NULL, "tool", app.tool == PLACE ? text(app.item, "name") : action_name(tool), true);
    b->fields = node(OBJECT);
    placement_choices(b, g);
    if (section) {
        snprintf(b->defaults_key, sizeof b->defaults_key, "%s", section);
        Json *row =
            command_row(b, g, DEFAULTS, "Edit Tool Defaults...", "These settings are saved in the plan.");
        if (row) {
            setstr(row, "id", "tool:defaults");
            setstr(row, "section", section);
        }
        if (frame_tool()) {
            command_row(b, g, FRAME_LEVEL, "Framing on This Floor...", NULL);
            command_row(b, g, FRAME_HEADERS, "Header Sizes...", NULL);
        }
        if (app.variant == SITE_PROPERTY) {
            info_row(b, g, "parcel", "Draw",
                     "Click each corner. Click the first corner again to close the parcel.");
            command_row(b, g, SITE_BEARINGS, "Enter Bearings and Distances...", NULL);
        }
        if (app.tool == WIRE)
            info_row(b, g, "start", "Started at",
                     app.wire_first
                         ? text(get(get(app.lib.data, "items"), text(app.wire_first, "catalogId")), "name")
                         : "Click a device");
        Json *defs = default_fields_for(section);
        const char *terrain = terrain_tool_setting(tool);
        if (terrain)
            for (int i = count(defs) - 1; i >= 0; i--)
                if (!SAME(at(defs, i)->key, terrain))
                    remove_at(defs, i);
        if (app.variant >= EL_OUTLET && app.variant <= EL_LIGHT)
            for (int i = count(defs) - 1; i >= 0; i--)
                if (!device_field(at(defs, i)->key))
                    remove_at(defs, i);
        if (app.variant == DIM_POINTS)
            for (int i = count(defs) - 1; i >= 0; i--)
                if (!SAME(at(defs, i)->key, "p2pOrientation"))
                    remove_at(defs, i);
        if (app.variant == NOTE_CLOUD || app.variant == NOTE_NORTH) {
            for (int i = count(defs) - 1; i >= 0; i--) {
                const char *field = at(defs, i)->key;
                if (app.variant == NOTE_CLOUD ? !SAME(field, "cloudArc") : strncmp(field, "north", 5) != 0)
                    remove_at(defs, i);
            }
        }
        merge_fields(b->fields, defs);
        drop(defs);
    }
    property_field_rows(b);
}
static void property_rows(Browser *b) {
    drop(b->fields);
    b->fields = NULL;
    b->placement = 0;
    b->defaults_key[0] = 0;
    Json *o = app.sel;
    if (app.edit_mode == LAYER_PAINT) {
        b->fields = node(OBJECT);
        Json *choices = tool_choice_field(b, "$paintLayer", "Layer", app.picked_layer);
        setstr(get(b->fields, "$paintLayer"), "page", "Layer Painter");
        tool_option(choices, "", "Use default layer");
        layer_choices(choices, false);
        property_field_rows(b);
        command_row(b, NULL, NEW_LAYER, "New Layer...", NULL);
        command_row(b, NULL, SELECT_TOOL, "Finish Painting", NULL);
        return;
    }
    if (!o || app.tool == WIRE) {
        tool_property_rows(b);
        command_row(b, NULL, DEFAULTS, "Default Settings...", NULL);
        command_row(b, NULL, FLOOR_SPEC, "Floor Defaults...", NULL);
        command_row(b, NULL, PLAN_INFO, "Plan Information...", NULL);
        return;
    }
    const char *kind = entity_group(plan(), o);
    char label[1024];
    if (selection_count() > 1)
        snprintf(label, sizeof label, "%d objects selected", selection_count());
    else
        snprintf(label, sizeof label, "Selected   %s", kind);
    Json *g = group_row(b, NULL, "main", label, true);
    command_row(b, g, SPEC, "Open Object...", "Edit the selected objects.");
    if (SAME(kind, "decks") && !is(o, "kind", "patio"))
        command_row(b, g, DECK_TO_ROOM, "Convert to Room...",
                    "Create a deck or porch room bounded by editable railing walls.");
    selection_actions(b, g);
    b->fields = selection_fields();
    property_field_rows(b);
    if (get(b->fields, "$layer"))
        command_row(b, NULL, NEW_LAYER, "New Layer...", NULL);
    if (selection_count() > 1) {
        command_row(b, NULL, MANAGE_LAYERS, "Active Layer Display Options...", NULL);
        return;
    }
    g = group_row(b, NULL, "details", "Object details", false);
    info_row(b, g, "identifier", "ID", id(o));
    info_row(b, g, "name", "Name", text(o, "name"));
    info_row(b, g, "label", "Label", text(o, "label"));
    info_row(b, g, "type", "Type", text(o, "kind"));
    info_row(b, g, "catalog", "Library item", text(o, "catalogId"));
    info_row(b, g, "style", "Style", text(o, "style"));
    info_row(b, g, "floor", "Floor", text(find_id(get(plan(), "levels"), text(o, "levelId")), "name"));
    info_row(b, g, "layer", "Layer", object_layer(plan(), o, default_layer(o)));
    const char *keys[] = {"x",      "y",    "elevation", "width",  "depth",
                          "height", "sill", "thickness", "offset", "radius"};
    const char *labels[] = {"X",      "Y",    "Elevation", "Width",  "Depth",
                            "Height", "Sill", "Thickness", "Offset", "Radius"};
    for (int j = 0; j < COUNT(keys); j++)
        if (get(o, keys[j]) && get(o, keys[j])->kind == NUMBER) {
            char value[64];
            plan_length(value, num(o, keys[j]), plan());
            info_row(b, g, keys[j], labels[j], value);
        }
    if (SAME(kind, "walls")) {
        char value[64];
        plan_length(value, length(vec(o)), plan());
        info_row(b, g, "length", "Length", value);
    }
    if (get(o, "rotation")) {
        char value[64];
        snprintf(value, sizeof value, "%.2f degrees", num(o, "rotation") * 180 / PI);
        info_row(b, g, "rotation", "Rotation", value);
    }
    command_row(b, NULL, MANAGE_LAYERS, "Active Layer Display Options...", NULL);
}
static void dispatch_browser(int cmd);
enum { B_PLAN_TOTAL = 78, B_FLOOR_TOTAL };
static bool panel_floor_scope(void) {
    return is(get(app.prefs, "estimatingList"), "panelScope", "level");
}
static int category_cost_order(const void *lhs, const void *rhs) {
    Json *a = *(Json *const *)lhs, *b = *(Json *const *)rhs;
    double x = num(a, "subtotal"), y = num(b, "subtotal");
    return x > y ? -1 : x < y ? 1 : _stricmp(id(a), id(b));
}
static double cost_area(bool floor_only) {
    Json *levels = get(plan(), "levels");
    double area = 0;
    EACH (levels, i) {
        if (floor_only && i != app.level)
            continue;
        Faces rooms = app.level == i ? app.faces : detect(plan(), id(at(levels, i)));
        for (int j = 0; j < rooms.n; j++)
            if (SAME(room_kind(app.lib, plan(), rooms.room[j].tag), "interior"))
                area += rooms.room[j].area;
        if (app.level != i)
            free_faces(&rooms);
    }
    return area;
}
static void category_rows(Browser *b, Json *report) {
    Json *rows = get(report, "rows"), *cats = node(ARRAY);
    const char *money[] = {"material", "markupAmount", "laborAmount", "equipmentAmount", "subtotal"};
    EACH (rows, i) {
        Json *row = at(rows, i);
        const char *category = text(row, "category");
        if (!*category)
            category = "General";
        Json *group = find_id(cats, category);
        if (!group) {
            group = push(cats, node(OBJECT));
            setstr(group, "id", category);
        }
        setnum(group, "items", num(group, "items") + 1);
        for (int k = 0; k < COUNT(money); k++)
            setnum(group, money[k], num(group, money[k]) + num(row, money[k]));
    }
    if (count(cats) > 1)
        qsort(cats->child, (size_t)count(cats), sizeof *cats->child, category_cost_order);
    double max_cost = fmax(1, num(at(cats, 0), "subtotal"));
    Json *folder = count(cats) ? group_row(b, NULL, "categories", "Cost by category", true) : NULL;
    EACH (cats, i) {
        Json *c = at(cats, i);
        double cost = num(c, "subtotal"), base = num(report, "subtotal");
        char key[1024], title[1024], hint[512];
        snprintf(title, sizeof title, "%s    $%.2f", id(c), cost);
        snprintf(key, sizeof key, "category:%s", id(c));
        snprintf(hint, sizeof hint,
                 "%d items, %.1f%% of subtotal. Materials $%.2f, markup $%.2f, labor $%.2f, equipment $%.2f.",
                 (int)num(c, "items"), base > 0 ? 100 * cost / base : 0, num(c, "material"),
                 num(c, "markupAmount"), num(c, "laborAmount"), num(c, "equipmentAmount"));
        if (!match_label(b, title, hint))
            continue;
        Json *item = new_row(b, folder, NODE_COST, key, title);
        if (!item)
            break;
        setstr(item, "category", id(c));
        setstr(item, "hint", hint);
        setnum(item, "share", cost > 0 ? clamp(cost / max_cost, .015, 1) : 0);
    }
    drop(cats);
}
static void estimate_rows(Browser *b) {
    bool floor_only = panel_floor_scope();
    CheckDlgButton(b->host, B_PLAN_TOTAL, floor_only ? BST_UNCHECKED : BST_CHECKED);
    CheckDlgButton(b->host, B_FLOOR_TOTAL, floor_only ? BST_CHECKED : BST_UNCHECKED);
    int command = floor_only ? COST_FLOOR : ESTIMATE;
    Json *scope = list_source(command), *report = materials_list(plan(), scope, true);
    drop(scope);
    char label[1024], value[180];
    double total = num(report, "total");
    snprintf(label, sizeof label, "%s    $%.2f", floor_only ? text(floor_data(), "name") : "All floors", total);
    Json *g = group_row(b, NULL, "summary", label, true);
    if (flag(report, "limited"))
        new_row(b, g, NODE_INFO, "limited", "Incomplete estimate. Reduce the scope.");
    double area = cost_area(floor_only);
    if (area > 0) {
        char size[64];
        format_area(size, area, units(plan()));
        bool metric = units(plan()) >= MM;
        double rate = total / (area * (metric ? .0254 * .0254 : 1. / 144));
        snprintf(value, sizeof value, "$%.2f per %s (%s)", rate, metric ? "m\xc2\xb2" : "sq ft", size);
        info_row(b, g, "rate", "Living area", value);
    }
    snprintf(value, sizeof value, "$%.2f",
             num(report, "material") + num(report, "markupAmount") + num(report, "tax"));
    info_row(b, g, "material", "Materials", value);
    snprintf(value, sizeof value, "$%.2f", num(report, "laborAmount"));
    info_row(b, g, "labor", "Labor", value);
    if (num(report, "equipmentAmount")) {
        snprintf(value, sizeof value, "$%.2f", num(report, "equipmentAmount"));
        info_row(b, g, "equipment", "Equipment", value);
    }
    if (num(report, "missing")) {
        snprintf(value, sizeof value, "%d", (int)num(report, "missing"));
        info_row(b, g, "missing", "Items missing prices", value);
    }
    category_rows(b, report);
    if (!count(get(report, "rows")))
        new_row(b, NULL, NODE_INFO, "empty", "Nothing to estimate yet.");
    command_row(b, NULL, command, "Open Materials List", "Show the complete list for this scope.");
    command_row(b, NULL, COST_MASTER, "Master Price List", "Prices shared by every plan.");
    if (match_label(b, "Estimate Settings", "tax markup labor"))
        new_row(b, NULL, NODE_COST, "estimateSettings", "Estimate Settings...");
    drop(report);
}
static void cost_action(Json *row) {
    if (SAME(id(row), "estimateSettings")) {
        estimate_defaults();
        return;
    }
    wchar_t category[256];
    wide(category, COUNT(category), text(row, "category"));
    dispatch_browser(panel_floor_scope() ? COST_FLOOR : ESTIMATE);
    HWND editor = workspace_find(ESTIMATE);
    if (editor && *category)
        SetDlgItemTextW(editor, 22, category);
}
static LRESULT draw_cost(Browser *b, NMTVCUSTOMDRAW *draw) {
    NMCUSTOMDRAW *d = &draw->nmcd;
    if (d->dwDrawStage == CDDS_PREPAINT)
        return CDRF_NOTIFYITEMDRAW;
    Json *row = at(b->rows, (int)d->lItemlParam - 1);
    if (!get(row, "share"))
        return CDRF_DODEFAULT;
    if (d->dwDrawStage == CDDS_ITEMPREPAINT)
        return CDRF_NOTIFYPOSTPAINT;
    if (d->dwDrawStage == CDDS_ITEMPOSTPAINT) {
        RECT line, client;
        GetClientRect(b->tree, &client);
        if (TreeView_GetItemRect(b->tree, (HTREEITEM)d->dwItemSpec, &line, TRUE)) {
            line.top = line.bottom - 3;
            line.right = client.right - 9;
            if (line.right <= line.left)
                return CDRF_DODEFAULT;
            theme_fill(d->hdc, &line, ui_palette.border);
            line.right = line.left + (int)round((line.right - line.left) * num(row, "share"));
            theme_fill(d->hdc, &line, ui_palette.accent);
        }
    }
    return CDRF_DODEFAULT;
}

static Json *family_list(void) {
    return property(app.lib.data, "toolbars.families");
}
static Json *family_at(const char *key) {
    Json *families = family_list();
    EACH (families, i)
        if (is(at(families, i), "family", key))
            return at(families, i);
    return NULL;
}
static int family_child(Json *family, int cmd) {
    Json *children = get(family, "children");
    EACH (children, i)
        if (command_id(str(at(children, i))) == cmd)
            return i;
    return -1;
}
enum { B_CHILD_LIST = 74, FIT_TOOLS = 40, GRID_TOOLS, LIST_TOOLS, KEEP_TOOLS, DEFAULT_TOOLS };
static Json *palette_current(void) {
    if (workspace_active())
        return workspace_active() == workspace_find(SHEETS) ? family_at("family.layoutPage") : NULL;
    Json *current = family_at(text(app.prefs, "paletteFamily"));
    if (!current) {
        char family[128];
        snprintf(family, sizeof family, "family.%s", text(get(app.prefs, "toolPalette"), "family"));
        current = family_at(family);
    }
    if (!current || is(current, "family", "family.layoutPage"))
        current = family_at("family.wall");
    return current;
}
static bool palette_grid(void) {
    return !is(get(app.prefs, "toolPalette"), "view", "list");
}
static void palette_fit(void) {
    int n = count(get(palette_current(), "children"));
    int width = palette_grid() ? (int)clamp(12 + ceil(sqrt(n)) * 34, 170, 260) : 230;
    panel_width(P_PALETTE, width);
}
void palette_family(Json *f) {
    if (!f || is(f, "family", "family.layoutPage") || is(app.prefs, "paletteFamily", text(f, "family")))
        return;
    const char *name = text(f, "family");
    setstr(app.prefs, "paletteFamily", name);
    Json *prefs = ensure(app.prefs, "toolPalette", OBJECT);
    setstr(prefs, "family", !strncmp(name, "family.", 7) ? name + 7 : name);
    if (!option(prefs, "keepWidth", true))
        palette_fit();
    if (app.main)
        SetTimer(app.main, 8, 300, NULL);
}
static void palette_init(Browser *b) {
    b->child_list = part(b, WC_LISTVIEWW, L"Child Tool Palette",
                         WS_TABSTOP | WS_BORDER | LVS_AUTOARRANGE | LVS_NOCOLUMNHEADER | LVS_SINGLESEL |
                             LVS_SHAREIMAGELISTS | LVS_SHOWSELALWAYS | LVS_ICON,
                         B_CHILD_LIST);
    ListView_SetExtendedListViewStyle(b->child_list, LVS_EX_DOUBLEBUFFER | LVS_EX_FULLROWSELECT |
                                                         LVS_EX_LABELTIP | LVS_EX_INFOTIP);
    LVCOLUMNW col = {.mask = LVCF_TEXT | LVCF_WIDTH, .pszText = L"Tool", .cx = 195};
    ListView_InsertColumn(b->child_list, 0, &col);
}
static void palette_width(Browser *b) {
    HWND list = b->child_list;
    if (!palette_grid()) {
        RECT r;
        GetClientRect(list, &r);
        ListView_SetColumnWidth(list, 0, (int)fmax(1, r.right));
    }
}
static const char *palette_key(Browser *b, int index) {
    return str(at(get(b->child_family, "children"), index));
}
static void palette_detail(Browser *b, int index) {
    const char *key = palette_key(b, index);
    Json *a = find_id(get(app.lib.data, "actions"), key);
    wchar_t label[512], hint[768], detail[1400];
    toolbar_child_info(key, label, true, NULL);
    wide(hint, COUNT(hint), text(a, "hint"));
    swprintf(detail, COUNT(detail), L"%ls\r\n%ls", label, hint);
    SetWindowTextW(b->info, detail);
}
/* A family contains at most a few dozen tools. Only keep its images,
   independent of the main rebar's lifetime, size and current view. */
static void palette_update(Browser *b) {
    HWND list = b->child_list;
    Json *family = palette_current(), *kids = get(family, "children");
    bool tiles = palette_grid();
    bool rebuild = b->child_family != family || b->child_dark != ui_palette.dark || b->child_tiles != tiles ||
                   b->child_dpi != ui_dpi() || ListView_GetItemCount(list) != count(kids);
    if (rebuild) {
        b->child_family = family;
        b->child_dark = ui_palette.dark;
        b->child_tiles = tiles;
        b->child_dpi = ui_dpi();
        SendMessageW(list, WM_SETREDRAW, FALSE, 0);
        ListView_DeleteAllItems(list);
        ListView_SetImageList(list, NULL, LVSIL_NORMAL);
        ListView_SetImageList(list, NULL, LVSIL_SMALL);
        if (b->child_icons)
            ImageList_Destroy(b->child_icons);
        b->child_icons = NULL;
        LONG_PTR style = GetWindowLongPtrW(list, GWL_STYLE);
        SetWindowLongPtrW(list, GWL_STYLE, (style & ~(LONG_PTR)LVS_TYPEMASK) | (tiles ? LVS_ICON : LVS_REPORT));
        if (family) {
            int px = (int)fmin(96, ui_px(tiles ? 24 : 18));
            b->child_icons = ImageList_Create(px, px, ILC_COLOR32, count(kids), 1);
            ListView_SetImageList(list, b->child_icons, tiles ? LVSIL_NORMAL : LVSIL_SMALL);
            if (tiles)
                ListView_SetIconSpacing(list, ui_px(34), ui_px(36));
            EACH (kids, i) {
                const char *key = str(at(kids, i));
                HBITMAP icon = action_bitmap(key, px, b->child_dark);
                int img = icon && b->child_icons ? ImageList_Add(b->child_icons, icon, NULL) : -1;
                if (icon)
                    DeleteObject(icon);
                wchar_t label[512];
                toolbar_child_info(key, label, false, NULL);
                LVITEMW item = {.mask = LVIF_TEXT | LVIF_IMAGE,
                                .iItem = i,
                                .iImage = img,
                                .pszText = tiles && img >= 0 ? L"" : label};
                ListView_InsertItem(list, &item);
            }
        }
        SendMessageW(list, WM_SETREDRAW, TRUE, 0);
        InvalidateRect(list, NULL, TRUE);
        palette_width(b);
    }
    wchar_t label[256];
    wide(label, COUNT(label), family ? text(family, "label") : "Materials List");
    SetWindowTextW(b->status, label);
    if (!family) {
        SetWindowTextW(
            b->info,
            L"The Materials List has no child tools. Use the Materials List toolbar for its commands.");
        return;
    }
    int selected0 = -1, last = -1;
    EACH (kids, i) {
        const char *key = str(at(kids, i));
        bool active;
        int cmd = toolbar_child_info(key, NULL, false, &active);
        if (active && cmd)
            selected0 = i;
        if (cmd && is(get(app.prefs, "lastChildTools"), text(family, "family"), key))
            last = i;
        UINT state = cmd ? 0 : LVIS_CUT;
        if (ListView_GetItemState(list, i, LVIS_CUT) != state)
            ListView_SetItemState(list, i, state, LVIS_CUT);
    }
    if (selected0 < 0)
        selected0 = last;
    if (rebuild || GetFocus() != list) {
        int old = ListView_GetNextItem(list, -1, LVNI_SELECTED);
        if (old != selected0) {
            ListView_SetItemState(list, -1, 0, LVIS_SELECTED | LVIS_FOCUSED);
            if (selected0 >= 0) {
                ListView_SetItemState(list, selected0, LVIS_SELECTED | LVIS_FOCUSED,
                                      LVIS_SELECTED | LVIS_FOCUSED);
                ListView_EnsureVisible(list, selected0, FALSE);
            }
        }
    }
    int pos = ListView_GetNextItem(list, -1, LVNI_SELECTED);
    palette_detail(b, pos < 0 ? 0 : pos);
}

static void palette_activate(Browser *b, int index, bool defaults) {
    Json *f = b->child_family;
    if (!f || f != palette_current() || index < 0 || index >= count(get(f, "children")))
        return;
    const char *key = palette_key(b, index);
    int cmd = toolbar_child_info(key, NULL, false, NULL);
    if (!cmd)
        return;
    if (defaults) {
        toolbar_defaults(f, key);
        return;
    }
    setstr(ensure(app.prefs, "lastChildTools", OBJECT), text(f, "family"), key);
    SetTimer(app.main, 8, 300, NULL);
    PostMessageW(app.main, WM_COMMAND, cmd, 0);
}
static void palette_notify(Browser *b, NMHDR *n) {
    if (n->code == LVN_GETINFOTIPW) {
        NMLVGETINFOTIPW *tip = (NMLVGETINFOTIPW *)n;
        wchar_t label[512];
        toolbar_child_info(palette_key(b, tip->iItem), label, true, NULL);
        if (tip->pszText && tip->cchTextMax > 0)
            wcsncpy_s(tip->pszText, (size_t)tip->cchTextMax, label, _TRUNCATE);
    } else if (n->code == LVN_ITEMCHANGED) {
        NMLISTVIEW *item = (NMLISTVIEW *)n;
        if (item->iItem >= 0 && (item->uNewState & LVIS_SELECTED))
            palette_detail(b, item->iItem);
    } else if (n->code == NM_CLICK || n->code == NM_DBLCLK)
        palette_activate(b, ((NMITEMACTIVATE *)n)->iItem, n->code == NM_DBLCLK);
    else if (n->code == NM_RETURN)
        palette_activate(b, ListView_GetNextItem(n->hwndFrom, -1, LVNI_FOCUSED), false);
}

void panel_toolbar(int command) {
    if (!app.prefs || command == SELECT_TOOL)
        return;
    Json *current = family_at(text(app.prefs, "paletteFamily")), *families = family_list();
    int child = family_child(current, command);
    if (child < 0) {
        const char *cfg = text(app.prefs, "toolbarConfig");
        char key[96];
        snprintf(key, sizeof key, "%s-plan", *cfg ? cfg : "default");
        Json *rows = get(property(app.lib.data, "toolbars.layouts"), key);
        EACH (families, i) {
            Json *f = at(families, i);
            int pos = family_child(f, command);
            if (pos < 0)
                continue;
            bool used = false;
            EACH (rows, j) {
                Json *row = at(rows, j);
                EACH (row, k) {
                    Json *buttons = get(at(row, k), "items");
                    EACH (buttons, m)
                        if (is(at(buttons, m), "family", text(f, "family")))
                            used = true;
                }
            }
            if (child < 0 || used) {
                current = f;
                child = pos;
            }
            if (used)
                break;
        }
    }
    if (child < 0)
        return;
    const char *key = text(current, "family"), *value = str(at(get(current, "children"), child));
    setstr(ensure(app.prefs, "lastChildTools", OBJECT), key, value);
    palette_family(current);
    if (app.main)
        SetTimer(app.main, 8, 300, NULL);
    if (panel_visible(P_PALETTE))
        browser_refresh(P_PALETTE, true);
}
static void palette_rows(Browser *b) {
    const char *key = text(palette_current(), "family");
    Json *families = family_list();
    EACH (families, i) {
        Json *f = at(families, i);
        if (!*b->query && !is(f, "family", key))
            continue;
        Json *g = NULL, *kids = get(f, "children");
        EACH (kids, j) {
            const char *name = str(at(kids, j));
            Json *a = find_id(get(app.lib.data, "actions"), name);
            const char *label = *text(a, "toolbar") ? text(a, "toolbar") : text(a, "label");
            if (!a || !match_label(b, label, text(a, "hint")))
                continue;
            if (!g)
                g = group_row(b, NULL, text(f, "family"), text(f, "label"), true);
            Json *r = command_row(b, g, command_id(name), label, text(a, "hint"));
            if (r)
                setstr(r, "childKey", name);
            if (r && is(get(app.prefs, "lastChildTools"), text(f, "family"), name))
                snprintf(b->selected, sizeof b->selected, "%s", id(r));
        }
    }
}
static void stop_route(Browser *b) {
    if (b->playing) {
        KillTimer(b->host, 2);
        b->playing = false;
        SetDlgItemTextW(b->host, B_PLAY, L"Play");
    }
}
Json *walk_panel_path(void) {
    Browser *b = browsers + P_WALK;
    return b->visible && b->walk && panel_visible(P_WALK) ? find_id(get(plan(), "walkPaths"), id(b->walk))
                                                          : NULL;
}
Json *walk_panel_camera(void) {
    Browser *b = browsers + P_WALK;
    return b->preview_shown && walk_panel_path() ? b->frame : NULL;
}
static void show_frame(Browser *b, double time) {
    if (!b->walk)
        return;
    Route *r = &b->route;
    b->elapsed = clamp(time, 0, r->duration);
    drop(b->frame);
    b->frame = walk_camera(b->walk, r, b->elapsed);
    SendMessageW(b->slider, TBM_SETPOS, TRUE, (LPARAM)round(b->elapsed * b->ticks / r->duration));
    if (b->index == P_WALK) {
        int closest0 = nearest_walk_key(r, b->elapsed);
        if (SendMessageW(b->key_list, CB_GETCURSEL, 0, 0) != closest0)
            SendMessageW(b->key_list, CB_SETCURSEL, closest0, 0);
        if (app.sel && is(app.sel, "id", id(b->walk)))
            app.picked_frame = closest0;
        if (app.canvas)
            InvalidateRect(app.canvas, NULL, FALSE);
    }
    wchar_t msg[256];
    char length_text[64];
    wchar_t distance_text[128];
    plan_length(length_text, r->length, plan());
    wide(distance_text, COUNT(distance_text), length_text);
    swprintf(msg, COUNT(msg), L"%.1f s of %.1f s     %ls", b->elapsed, r->duration, distance_text);
    SetWindowTextW(b->info, msg);
    InvalidateRect(b->preview, NULL, FALSE);
}
static bool show_route(Browser *b, Json *walk) {
    if (!walk || !b->slider)
        return false;
    Json *o = copy(walk);
    Route *r = &b->route;
    if (!path_curve(o, r)) {
        drop(o);
        release_route(r);
        return false;
    }
    b->walk = o;
    route_heights(plan(), o, r);
    if (!SAME(id(o), b->route_id)) {
        snprintf(b->route_id, sizeof b->route_id, "%s", id(o));
        b->elapsed = 0;
    }
    b->ticks = (int)fmax(1000, ceil(r->duration * 100));
    SendMessageW(b->slider, TBM_SETRANGEMAX, FALSE, b->ticks);
    if (b->key_list) {
        bool editable = !item_locked(walk);
        EnableWindow(GetDlgItem(b->host, B_DEFINE), editable);
        EnableWindow(GetDlgItem(b->host, B_EDIT_KEY), editable);
        SendMessageW(b->key_list, CB_RESETCONTENT, 0, 0);
        SendMessageW(b->slider, TBM_CLEARTICS, FALSE, 0);
        for (int i = 0; i < r->controls && r->keys[i].point; i++) {
            Key k = r->keys[i];
            bool key = count(get(k.point, "key")) > 0;
            wchar_t desc[128];
            swprintf(desc, COUNT(desc), L"%d%ls  %.2f s", i + 1, key ? L" *" : L"", k.arrival);
            SendMessageW(b->key_list, CB_ADDSTRING, 0, (LPARAM)desc);
            if (key)
                SendMessageW(b->slider, TBM_SETTIC, 0, (LPARAM)round(k.arrival * b->ticks / r->duration));
        }
    }
    show_frame(b, b->elapsed);
    return true;
}
static void route_button(Browser *b, int cmd) {
    Json *walk = walk_panel_path();
    if (!walk)
        return;
    Route *r = &b->route;
    bool playing = b->playing;
    stop_route(b);
    double t = b->elapsed;
    switch (cmd) {
    case B_RESTART:
    case B_PLAY:
        if (cmd == B_PLAY && playing)
            return;
        if (cmd == B_RESTART || t >= r->duration) {
            t = 0;
            show_frame(b, 0);
        }
        b->start = GetTickCount64();
        b->offset = t;
        if (SetTimer(b->host, 2, 33, NULL)) {
            b->playing = true;
            SetDlgItemTextW(b->host, B_PLAY, L"Pause");
        }
        return;
    case B_BACK:
    case B_AHEAD:
        show_frame(b, t + (cmd == B_BACK ? -1 : 1) / 30.);
        return;
    case B_PREV_KEY:
    case B_NEXT_KEY: {
        show_frame(b, adjacent_walk_key(r, t, cmd == B_PREV_KEY));
        return;
    }
    case B_KEY_LIST:
    case B_EDIT_KEY: {
        int i = (int)SendMessageW(b->key_list, CB_GETCURSEL, 0, 0);
        if (i < 0 || i >= r->controls || !r->keys[i].point)
            return;
        show_frame(b, r->keys[i].arrival);
        if (cmd == B_EDIT_KEY && !item_locked(walk)) {
            Json *draft = copy(walk);
            Route edit = {0};
            if (path_curve(draft, &edit) && walk_frame_editor(app.main, draft, &edit, i) &&
                find_id(get(plan(), "walkPaths"), id(draft)) == walk) {
                put(walk, "points", copy(get(draft, "points")));
                changed(true);
            }
            release_route(&edit);
            drop(draft);
        }
        return;
    }
    case B_CAMERA:
        if (!save_walk_camera(b->frame))
            notice(L"Could not open a camera at this frame. Check the position and target.");
        return;
    case B_DEFINE:
        walk_specification(walk);
        return;
    case B_RECORD:
        select_one(walk);
        dispatch_browser(WALK_FILE);
        return;
    }
}

static void free_preview(Browser *b) {
    stop_route(b);
    if (b->walk && b->index == P_WALK && app.canvas)
        InvalidateRect(app.canvas, NULL, FALSE);
    release_route(&b->route);
    drop(b->frame);
    drop(b->walk);
    b->walk = b->frame = NULL;
    preview_dispose(&b->model);
    free_material_map(&b->map);
    memset(&b->model, 0, sizeof b->model);
    memset(&b->map, 0, sizeof b->map);
    b->preview_mode = 0;
}
/* The main Library Browser keeps the folder tree in place while the
   result list changes. Only small identifiers and presentation state
   are retained here. The catalog and the plan still own the objects. */
static Json *catalog_prefs(void) {
    Json *prefs = ensure(app.prefs, "libraryBrowser", OBJECT);
    return prefs ? prefs : put(app.prefs, "libraryBrowser", node(OBJECT));
}
static void catalog_save_view(Browser *b) {
    CatalogPane *c = b->catalog;
    Json *prefs = catalog_prefs(), *panes = put(prefs, "panels", node(OBJECT));
    setstr(prefs, "mode", c->tiles ? "tiles" : "list");
    setbool(prefs, "subfolders", b->deep);
    setstr(prefs, "folder", b->filter_path);
    setbool(panes, "folders", c->folders);
    setbool(panes, "results", c->results);
    setbool(panes, "preview", b->show_preview);
    setbool(panes, "details", b->show_details);
    Json *sizes = put(prefs, "sizes", node(ARRAY));
    for (int i = 0; i < 3; i++)
        push_number(sizes, c->size[i]);
    SetTimer(app.main, 8, 300, NULL);
}
static void catalog_save_expansion(Browser *b) {
    Json *expanded = put(catalog_prefs(), "expanded", node(ARRAY));
    EACH (b->rows, i) {
        Json *folder = at(b->rows, i);
        if (count(expanded) >= 256)
            break;
        if (TreeView_GetItemState(b->tree, b->handles[i], TVIS_EXPANDED) & TVIS_EXPANDED)
            push(expanded, string_value(id(folder)));
    }
    SetTimer(app.main, 8, 300, NULL);
}
static void catalog_remember(Browser *b) {
    CatalogPane *c = b->catalog;
    Json *h = c->history;
    while (count(h) > c->cursor + 1)
        remove_at(h, count(h) - 1);
    if (count(h) >= CATALOG_HISTORY)
        remove_at(h, 0);
    Json *state = push(h, node(OBJECT));
    setstr(state, "folder", b->filter_path);
    setbool(state, "favorites", b->favorites);
    put(state, "terms", copy(c->terms_list));
    c->cursor = count(h) - 1;
}
static void catalog_navigate(Browser *b) {
    catalog_remember(b);
    catalog_save_view(b);
    catalog_results(b);
}
static void catalog_go(Browser *b, int delta) {
    CatalogPane *c = b->catalog;
    Json *state = at(c->history, c->cursor + delta);
    if (!state)
        return;
    c->cursor += delta;
    c->forced = false;
    snprintf(b->filter_path, sizeof b->filter_path, "%s", text(state, "folder"));
    b->favorites = flag(state, "favorites");
    drop(c->terms_list);
    c->terms_list = copy(get(state, "terms"));
    b->selected[0] = 0;
    catalog_save_view(b);
    catalog_results(b);
}
static int catalog_order(const void *left, const void *right) {
    Json *a = *(Json *const *)left, *b = *(Json *const *)right;
    wchar_t x[1024], y[1024];
    wide(x, COUNT(x), text(a, "label"));
    wide(y, COUNT(y), text(b, "label"));
    int n = CompareStringEx(LOCALE_NAME_USER_DEFAULT, NORM_IGNORECASE, x, -1, y, -1, NULL, NULL, 0);
    return n == CSTR_EQUAL || !n ? strcmp(id(a), id(b)) : n - CSTR_EQUAL;
}
static void catalog_collect(Browser *b) {
    CatalogPane *c = b->catalog;
    b->pictures.pending = 0;
    KillTimer(b->host, 3);
    ListView_DeleteAllItems(c->list);
    drop(c->items);
    c->items = node(ARRAY);
    asset_folder(b, "core");
    asset_folder(b, "user");
    Json *saved = get(catalog_prefs(), "expanded");
    for (int source = 0; source <= LIB_USER; source++) {
        Json *items = asset_collection(source);
        EACH (items, i) {
            Json *o = at(items, i);
            char path[1024], key[1024];
            if (!*id(o) || !library_path(o, source, path))
                continue;
            if ((source == LIB_MATERIAL || source == LIB_USER) && find_id(asset_collection(LIB_CUSTOM), id(o)))
                continue;
            if (count(c->items) >= MAX_TREE_ITEMS)
                break;
            if (snprintf(key, sizeof key, "%s:%s", source_prefix[source], id(o)) >= (int)sizeof key)
                continue;
            Json *g = asset_folder(b, path);
            if (!g)
                continue;
            Json *r = push(c->items, node(OBJECT));
            setstr(r, "id", key);
            setnum(r, "type", NODE_ASSET);
            setnum(r, "source", source);
            setstr(r, "ref", id(o));
            if (source == LIB_OBJECT)
                setnum(r, "objectIndex", i);
            setstr(r, "path", path);
            setstr(r, "label", asset_name(o, source));
            for (HTREEITEM item = handle_of(b, g); item; item = TreeView_GetParent(b->tree, item)) {
                Json *folder = row_of(b, item);
                if (folder)
                    setnum(folder, "count", num(folder, "count") + 1);
            }
        }
    }
    if (count(c->items) > 1)
        qsort(c->items->child, (size_t)count(c->items), sizeof(Json *), catalog_order);
    EACH (b->rows, i) {
        Json *r = at(b->rows, i);
        const char *path = id(r);
        bool open =
            saved ? member(saved, path)
                  : SAME(path, "core") || SAME(path, "core/Architectural") || SAME(path, "core/Interiors");
        setbool(r, "expanded", open);
        TVSORTCB sort = {b->handles[i], compare_assets, (LPARAM)b};
        TreeView_SortChildrenCB(b->tree, &sort, 0);
        wchar_t title[1024], line[1100];
        wide(title, COUNT(title), text(r, "label"));
        swprintf(line, COUNT(line), L"%ls (%d)", title, (int)num(r, "count"));
        TVITEMW item = {.mask = TVIF_TEXT, .hItem = b->handles[i], .pszText = line};
        TreeView_SetItem(b->tree, &item);
    }
    if (*b->filter_path && !find_id(b->rows, b->filter_path)) {
        b->filter_path[0] = 0;
        c->forced = false;
    }
    if (!count(c->history))
        catalog_remember(b);
}
static const char *asset_type_text(Json *o, int source) {
    return source == LIB_OBJECT      ? "Library Object"
           : source >= LIB_MATERIAL  ? "Material"
           : is(o, "kind", "door")   ? "Door"
           : is(o, "kind", "window") ? "Window"
                                     : "Doorway";
}
static void asset_size(char out[256], Json *item, int source) {
    if (source >= LIB_MATERIAL) {
        snprintf(out, 256, "%s", *text(item, "texture") ? text(item, "texture") : text(item, "color"));
        return;
    }
    Json *d = source == LIB_STYLE ? get(item, "defaults") : item;
    char w[64], h[64], depth[64];
    plan_length(w, num(d, "width"), plan());
    plan_length(h, num(d, "height"), plan());
    plan_length(depth, num(d, "depth"), plan());
    snprintf(out, 256, "%s x %s%s%s", w, source == LIB_OBJECT ? depth : "", source == LIB_OBJECT ? " x " : "",
             h);
}
static void catalog_result_details(char out[2048], Json *r, Json *item, int source, int n) {
    char size[256], info[320] = "";
    asset_size(size, item, source);
    if (source == LIB_OBJECT) {
        char elev[64];
        plan_length(elev, num(item, "elevation"), plan());
        snprintf(info, sizeof info, "%s%s%s",
                 is(item, "mount", "wall")      ? "Wall mounted"
                 : is(item, "mount", "ceiling") ? "Ceiling mounted"
                                                : "On the floor",
                 num(item, "elevation") ? "    Elevation " : "", num(item, "elevation") ? elev : "");
    } else if (source == LIB_STYLE) {
        char sill[64];
        plan_length(sill, num(get(item, "defaults"), "sill"), plan());
        bool height = num(get(item, "defaults"), "sill") != 0;
        snprintf(info, sizeof info, "%s%s%s%s", height ? "Floor to bottom " : "", height ? sill : "",
                 height && *text(item, "note") ? "    " : "", text(item, "note"));
    } else
        snprintf(info, sizeof info, "%s", text(item, "color"));
    const char *path = text(r, "path"), *sub = strchr(path, '/');
    format_utf8(out, 2048, "%s%s\r\n%s    %.236s%s%s\r\n%s%s%s", asset_name(item, source),
                n ? "    Replace selection" : "", asset_type_text(item, source), size, *info ? "    " : "",
                info, root_names[!strncmp(path, "user", 4)], sub ? " / " : "", sub ? sub + 1 : "");
}
static void catalog_width(Browser *b) {
    CatalogPane *c = b->catalog;
    if (c->tiles)
        return;
    RECT box;
    GetClientRect(c->list, &box);
    int each = box.right > ui_px(345) ? ui_px(145) : 0;
    ListView_SetColumnWidth(c->list, 0, (int)fmax(ui_px(52), box.right - each - ui_px(2)));
    ListView_SetColumnWidth(c->list, 1, each);
}
static void catalog_buttons(Browser *b, int count0) {
    CatalogPane *c = b->catalog;
    wchar_t title[512];
    EnableWindow(c->previous, c->cursor > 0);
    EnableWindow(c->forward, c->cursor < count(c->history) - 1);
    Button_SetCheck(c->starred, b->favorites ? BST_CHECKED : BST_UNCHECKED);
    Button_SetCheck(c->subfolders, b->deep ? BST_CHECKED : BST_UNCHECKED);
    SetWindowTextW(c->mode, c->tiles ? L"List" : L"Tiles");
    SetWindowTextW(c->starred, b->favorites ? L"\x2605" : L"\x2606");
    swprintf(title, COUNT(title), L"Filter Results (%d)", count0);
    SetWindowTextW(c->results_title, title);
    const char *path = b->filter_path;
    int n = count(c->terms_list);
    char chip[2048];
    Json *folder = find_id(b->rows, path);
    snprintf(chip, sizeof chip, "%s", n ? str(at(c->terms_list, n - 1)) : text(folder, "label"));
    wchar_t text0[2048];
    wide(text0, COUNT(text0), chip);
    swprintf(title, COUNT(title), L"%.128ls  \x00d7", text0);
    SetWindowTextW(c->parameter, title);
    swprintf(title, COUNT(title), L"Filters (%d)", n + (*path ? 1 : 0) + (b->favorites ? 1 : 0));
    SetWindowTextW(c->terms, title);
    int replace = replaceable(-1);
    if (!count0)
        swprintf(title, COUNT(title), b->favorites ? L"No favorites here" : L"No items match");
    else if (replace)
        swprintf(title, COUNT(title), L"%d selected for replacement", replace);
    else if (app.tool == PLACE || app.tool == PAINT_TOOL || app.tool == DOOR || app.tool == WINDOW_TOOL)
        swprintf(title, COUNT(title), L"Esc ends placing");
    else
        swprintf(title, COUNT(title), L"%d items%ls", count0,
                 count(c->items) >= MAX_TREE_ITEMS ? L" (limit reached)" : L"");
    SetWindowTextW(b->status, title);
}
static void catalog_results(Browser *b) {
    CatalogPane *c = b->catalog;
    if (b->filling || !c || !c->items)
        return;
    b->filling = true;
    b->generation++;
    KillTimer(b->host, 1);
    KillTimer(b->host, 3);
    b->pictures.pending = 0;
    GetWindowTextW(b->search, b->query, COUNT(b->query));
    wchar_t terms[CATALOG_TERMS][MAX_QUERY];
    int nt = count(c->terms_list);
    EACH (c->terms_list, i)
        wide(terms[i], MAX_QUERY, str(at(c->terms_list, i)));
    Json *folder = find_id(b->rows, b->filter_path);
    if (!folder)
        b->filter_path[0] = 0;
    HTREEITEM node0 = handle_of(b, folder);
    TreeView_SelectItem(b->tree, node0);
    if (node0)
        TreeView_EnsureVisible(b->tree, node0);
    HWND list = c->list;
    SendMessageW(list, WM_SETREDRAW, FALSE, 0);
    ListView_DeleteAllItems(list);
    int n = 0, chosen = -1;
    Json *favorites = fav_items();
    size_t len = strlen(b->filter_path);
    EACH (c->items, i) {
        Json *r = at(c->items, i);
        const char *path = text(r, "path");
        if (len && (strncmp(path, b->filter_path, len) ||
                    (path[len] && (path[len] != '/' || (!b->deep && !c->forced && !nt && !*b->query)))))
            continue;
        bool starred = member(favorites, id(r));
        if (b->favorites && !starred)
            continue;
        Json *item = asset_of(r);
        int source = (int)num(r, "source");
        if (!item || !library_match(item, source, path, b->query))
            continue;
        int j = 0;
        while (j < nt && library_match(item, source, path, terms[j]))
            j++;
        if (j != nt)
            continue;
        wchar_t label[1024], name[1032];
        wide(label, COUNT(label), text(r, "label"));
        swprintf(name, COUNT(name), L"%ls%ls", starred ? L"\x2605 " : L"", label);
        LVITEMW entry = {.mask = LVIF_TEXT | LVIF_PARAM | LVIF_IMAGE,
                         .iItem = n,
                         .pszText = name,
                         .lParam = i + 1,
                         .iImage = I_IMAGECALLBACK};
        int index = ListView_InsertItem(list, &entry);
        if (index < 0)
            break;
        n++;
        if (!c->tiles) {
            char size[256];
            asset_size(size, item, source);
            wide(label, COUNT(label), size);
            ListView_SetItemText(list, index, 1, label);
        }
        if (is(r, "id", b->selected))
            chosen = index;
    }
    catalog_buttons(b, n);
    if (chosen >= 0) {
        ListView_SetItemState(list, chosen, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
        ListView_EnsureVisible(list, chosen, FALSE);
    } else
        b->selected[0] = 0;
    b->filling = false;
    SendMessageW(list, WM_SETREDRAW, TRUE, 0);
    size_browser(b);
    InvalidateRect(list, NULL, TRUE);
    preview_selection(b);
}

static HBITMAP catalog_picture(Json *item, int source, int size, HBITMAP large) {
    if (!large && source >= LIB_MATERIAL)
        return swatch_bitmap(item, size);
    BITMAPINFO bi = {.bmiHeader = {.biSize = sizeof(BITMAPINFOHEADER),
                                   .biWidth = size,
                                   .biHeight = -size,
                                   .biPlanes = 1,
                                   .biBitCount = 32,
                                   .biCompression = BI_RGB}};
    void *bits = NULL;
    HBITMAP bmp = CreateDIBSection(NULL, &bi, DIB_RGB_COLORS, &bits, NULL, 0);
    HDC dc = CreateCompatibleDC(NULL);
    HGDIOBJ old = dc && bmp && bits ? SelectObject(dc, bmp) : NULL;
    if (!old) {
        if (dc)
            DeleteDC(dc);
        if (bmp)
            DeleteObject(bmp);
        return NULL;
    }
    RECT r = {0, 0, size, size};
    FillRect(dc, &r, (HBRUSH)GetStockObject(WHITE_BRUSH));
    if (large) {
        HDC src = CreateCompatibleDC(NULL);
        HGDIOBJ previous = src ? SelectObject(src, large) : NULL;
        SetStretchBltMode(dc, HALFTONE);
        SetBrushOrgEx(dc, 0, 0, NULL);
        BITMAP image;
        bool drawn = previous && GetObjectW(large, sizeof image, &image) &&
                     StretchBlt(dc, 0, 0, size, size, src, 0, 0, image.bmWidth, image.bmHeight, SRCCOPY);
        if (previous)
            SelectObject(src, previous);
        if (src)
            DeleteDC(src);
        if (!drawn) {
            SelectObject(dc, old);
            DeleteDC(dc);
            DeleteObject(bmp);
            return NULL;
        }
    } else {
        SpecPreview preview = {0};
        if (asset_model(&preview, item, source, source == LIB_STYLE, false))
            preview_paint(&preview, dc, r);
        preview_dispose(&preview);
    }
    GdiFlush();
    for (int i = 0; i < size * size; i++)
        ((uint32_t *)bits)[i] |= 0xff000000u;
    SelectObject(dc, old);
    DeleteDC(dc);
    return bmp;
}
static Json *catalog_row(CatalogPane *c, int index) {
    LVITEMW lvi = {.mask = LVIF_PARAM, .iItem = index};
    if (index < 0 || !ListView_GetItem(c->list, &lvi))
        return NULL;
    return at(c->items, (int)lvi.lParam - 1);
}
static int catalog_image(Browser *b, int index, bool render) {
    CatalogImages *c = &b->pictures;
    Json *row = b->catalog ? catalog_row(b->catalog, index) : at(b->rows, index);
    if (!row || !c->images[0] || (b->catalog && !c->images[1]) ||
        (!b->catalog && num(row, "type") != NODE_ASSET))
        return I_IMAGENONE;
    int source = (int)num(row, "source");
    uint64_t stamp = json_stamp(0, get(row, "id"));
    if (source >= LIB_CUSTOM)
        stamp = json_stamp(stamp, asset_of(row));
    for (int i = 0; i < CATALOG_ICONS; i++)
        if (c->hashes[i] == stamp)
            return i;
    if (!render) {
        for (int i = 0; i < c->pending; i++)
            if (c->queue[i] == index)
                return I_IMAGENONE;
        if (c->pending < CATALOG_ICONS) {
            c->queue[c->pending++] = index;
            if (c->pending == 1)
                SetTimer(b->host, 3, 10, NULL);
        }
        return I_IMAGENONE;
    }
    Json *item = asset_of(row);
    if (!item)
        return I_IMAGENONE;
    HBITMAP big = catalog_picture(item, source, thumbnail_px(b->catalog ? CATALOG_TILE : CATALOG_TREE), NULL);
    HBITMAP small = big && b->catalog ? catalog_picture(item, source, thumbnail_px(CATALOG_SMALL), big) : NULL;
    int slot = (int)(c->next++ % CATALOG_ICONS);
    c->hashes[slot] = 0;
    if (big && ImageList_Replace(c->images[0], slot, big, NULL) &&
        (!b->catalog || (small && ImageList_Replace(c->images[1], slot, small, NULL))))
        c->hashes[slot] = stamp;
    else
        slot = I_IMAGENONE;
    if (small)
        DeleteObject(small);
    if (big)
        DeleteObject(big);
    return slot;
}
/* Run expensive rendering only between input messages. Scrolling past a
   requested item removes it from the queue without creating a preview. */
static void catalog_load_visible(Browser *b) {
    CatalogImages *c = &b->pictures;
    HWND control = b->catalog ? b->catalog->list : b->tree;
    RECT client;
    GetClientRect(control, &client);
    while (c->pending > 0) {
        int index = c->queue[0];
        memmove(c->queue, c->queue + 1, (size_t)--c->pending * sizeof(int));
        RECT item, clip;
        if (!b->visible)
            continue;
        if (b->catalog) {
            if (!b->catalog->results || !ListView_GetItemRect(control, index, &item, LVIR_BOUNDS))
                continue;
        } else if (index < 0 || index >= count(b->rows) ||
                   !TreeView_GetItemRect(control, b->handles[index], &item, FALSE))
            continue;
        if (!IntersectRect(&clip, &client, &item))
            continue;
        if (catalog_image(b, index, true) >= 0)
            InvalidateRect(control, &clip, FALSE);
        break;
    }
    if (!c->pending)
        KillTimer(b->host, 3);
}
static void catalog_mode(Browser *b, bool tiles) {
    CatalogPane *c = b->catalog;
    if (tiles == c->tiles)
        return;
    c->tiles = tiles;
    LONG_PTR style = GetWindowLongPtrW(c->list, GWL_STYLE);
    SetWindowLongPtrW(c->list, GWL_STYLE, (style & ~(LONG_PTR)LVS_TYPEMASK) | (tiles ? LVS_ICON : LVS_REPORT));
    SetWindowPos(c->list, NULL, 0, 0, 0, 0,
                 SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
    if (tiles)
        ListView_SetIconSpacing(c->list, ui_px(90), ui_px(97));
    catalog_save_view(b);
    catalog_results(b);
}
static LRESULT CALLBACK results_proc(HWND h, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR sid, DWORD_PTR data) {
    (void)sid;
    Browser *b = (Browser *)data;
    if (msg == WM_MOUSEWHEEL && (GET_KEYSTATE_WPARAM(wp) & MK_CONTROL)) {
        catalog_mode(b, GET_WHEEL_DELTA_WPARAM(wp) > 0);
        return 0;
    }
    return DefSubclassProc(h, msg, wp, lp);
}

static void populate(Browser *b) {
    if (b->filling || !b->tree || !plan())
        return;
    b->filling = true;
    b->generation++;
    b->pictures.pending = 0;
    KillTimer(b->host, 3);
    if (b->strip)
        update_strip(b, true);
    Json *expanded = node(OBJECT);
    int first = 0;
    HTREEITEM top = TreeView_GetFirstVisible(b->tree);
    EACH (b->rows, i) {
        Json *row = at(b->rows, i);
        if (top == b->handles[i])
            first = i;
        if (num(row, "type") == NODE_FOLDER)
            setbool(expanded, id(row),
                    (TreeView_GetItemState(b->tree, b->handles[i], TVIS_EXPANDED) & TVIS_EXPANDED) != 0);
    }
    GetWindowTextW(b->search, b->query, COUNT(b->query));
    SendMessageW(b->tree, WM_SETREDRAW, FALSE, 0);
    TreeView_DeleteAllItems(b->tree);
    free_preview(b);
    drop(b->rows);
    b->rows = node(ARRAY);
    if (asset_panel(b->index))
        catalog_rows(b);
    else if (doc_panel(b->index))
        project_rows(b);
    else
        switch (b->index) {
        case P_LAYERS:
            layer_rows(b);
            break;
        case P_HISTORY:
            history_rows(b);
            break;
        case P_PALETTE:
            palette_rows(b);
            break;
        case P_PROPERTIES:
            property_rows(b);
            break;
        case P_ESTIMATE:
            estimate_rows(b);
            break;
        }
    int results = 0;
    EACH (b->rows, i) {
        Json *row = at(b->rows, i);
        if (num(row, "type") == NODE_FOLDER) {
            if ((!b->catalog && (*b->query || b->favorites)) ||
                option(expanded, id(row), flag(row, "expanded")))
                TreeView_Expand(b->tree, b->handles[i], TVE_EXPAND);
        } else
            results++;
    }
    drop(expanded);
    if (b->catalog) {
        SendMessageW(b->tree, WM_SETREDRAW, TRUE, 0);
        InvalidateRect(b->tree, NULL, TRUE);
        b->filling = false;
        catalog_results(b);
        return;
    }
    Json *choice = find_id(b->rows, b->selected);
    if (!*b->query && first > 0 && first < count(b->rows))
        TreeView_SelectSetFirstVisible(b->tree, b->handles[first]);
    if (b->index == P_WALK && !choice && !*b->query)
        EACH (b->rows, k)
            if (num(at(b->rows, k), "type") == NODE_PATH) {
                choice = at(b->rows, k);
                break;
            }
    if (choice)
        TreeView_SelectItem(b->tree, handle_of(b, choice));
    SendMessageW(b->tree, WM_SETREDRAW, TRUE, 0);
    InvalidateRect(b->tree, NULL, TRUE);
    wchar_t status[260];
    swprintf(status, COUNT(status), L"%d %ls%ls%ls", results, results == 1 ? L"item" : L"items",
             b->favorites ? L"   Favorites" : L"",
             count(b->rows) >= MAX_TREE_ITEMS ? L"   Refine search to see more" : L"");
    SetWindowTextW(b->status, status);
    b->filling = false;
    preview_selection(b);
    if (b->child_list) {
        size_browser(b);
        if (!*b->query)
            palette_update(b);
    }
}
static void dispatch_browser(int cmd) {
    if (cmd > 0)
        SendMessageW(app.main, WM_COMMAND, cmd, 0);
}
static void activate_asset(Json *r, bool place) {
    Json *item = asset_of(r);
    if (!item)
        return;
    int source = (int)num(r, "source");
    if (source >= LIB_MATERIAL) {
        paint_activate(item);
        return;
    }
    if (!place && replaceable(source)) {
        int n = replace_from_library(item, source);
        if (n) {
            snprintf(app.action, sizeof app.action, "Replace from library");
            changed(true);
        }
        return;
    }
    if (source == LIB_OBJECT) {
        app.item = item;
        set_tool(PLACE);
    } else {
        Json *styles = asset_collection(LIB_STYLE);
        EACH (styles, i)
            if (at(styles, i) == item) {
                dispatch_browser(STYLES + i);
                if (app.style == item) {
                    if (!app.tool_options)
                        app.tool_options = node(OBJECT);
                    setnum(app.tool_options, "library", 1);
                    update_ui();
                }
                break;
            }
    }
}
static void activate(Browser *b, Json *r) {
    if (!r || b->filling)
        return;
    const char *ref = text(r, "ref");
    switch ((int)num(r, "type")) {
    case NODE_FOLDER:
        TreeView_Expand(b->tree, handle_of(b, r), TVE_TOGGLE);
        break;
    case NODE_COMMAND:
        if (b->index == P_PROPERTIES && app.tool == PLACE && !app.sel &&
            (int)num(r, "command") == ROTATE_ITEM) {
            rotate_placement(false);
            break;
        }
        if (*text(r, "section")) {
            char section[64];
            snprintf(section, sizeof section, "%s", text(r, "section"));
            default_editor(section);
            break;
        }
        dispatch_browser(b->child_list ? toolbar_child_info(text(r, "childKey"), NULL, false, NULL)
                                       : (int)num(r, "command"));
        break;
    case NODE_FLOOR: {
        Json *levels = get(plan(), "levels");
        EACH (levels, i)
            if (is(at(levels, i), "id", ref)) {
                show_view(PLAN_VIEW);
                change_floor(i);
                break;
            }
        break;
    }
    case NODE_ASSET:
        activate_asset(r, false);
        break;
    case NODE_CAMERA: {
        Json *cam = find_id(get(plan(), "cameras"), ref);
        if (cam && !open_camera(cam))
            notice(L"This camera's position is invalid.");
        break;
    }
    case NODE_PATH: {
        Json *path = find_id(get(plan(), "walkPaths"), ref);
        if (path) {
            select_one(path);
            if (b->index == P_WALK)
                walk_play(path, false, 1);
            else
                panel_reveal(P_WALK, id(r));
        }
        break;
    }
    case NODE_LAYER: {
        bool dim = app.view != PLAN_VIEW;
        const char *key = id(r);
        bool value = !visible(plan(), key, dim);
        setbool(visibility(plan(), dim), key, value);
        snprintf(app.action, sizeof app.action, "Change layer visibility");
        changed(true);
        break;
    }
    case NODE_STEP: {
        int pos = (int)num(r, "step");
        if (pos != app.doc.current) {
            cancel_drag();
            if (travel(&app.doc, pos - app.doc.current)) {
                select_one(NULL);
                refresh();
            }
        }
        break;
    }
    case NODE_SHEET:
        show_layout_page(ref);
        break;
    case NODE_SCHEDULE:
        open_schedule_key(ref);
        break;
    case NODE_LIST:
        show_materials_list(ref);
        break;
    case NODE_LAYER_SET: {
        Json *sets = get(plan(), "layerSets");
        EACH (sets, i)
            if (i < 1000 && is(at(sets, i), "id", ref)) {
                show_view(PLAN_VIEW);
                dispatch_browser(LAYER_SETS + i);
                break;
            }
        break;
    }
    case NODE_COST:
        cost_action(r);
        break;
    case NODE_FIELD:
        property_focus(b, property_item(b, r));
        break;
    case NODE_INFO:
        if (b->index == P_ESTIMATE)
            cost_action(r);
        else if (b->index == P_PROPERTIES) {
            if (*b->defaults_key) {
                char section[64];
                snprintf(section, sizeof section, "%s", b->defaults_key);
                default_editor(section);
            } else
                dispatch_browser(app.sel             ? SPEC
                                 : b->placement      ? b->placement
                                 : app.tool == PLACE ? LIBRARY_PANEL
                                                     : FLOOR_SPEC);
        }
        break;
    }
}

enum { SHOW_EMPTY, SHOW_MODEL, SHOW_TEXTURE, SHOW_VIEW, SHOW_PAGE, SHOW_ROUTE };
static void preview_selection(Browser *b) {
    if (b->filling)
        return;
    Json *row = current_row(b);
    if (b->catalog) {
        catalog_buttons(b, ListView_GetItemCount(b->catalog->list));
        if (num(row, "type") != NODE_ASSET)
            row = NULL;
    }
    int t = row ? (int)num(row, "type") : -1;
    if (row)
        snprintf(b->selected, sizeof b->selected, "%s", id(row));
    if (b->index != P_PROPERTIES || !b->show_preview)
        free_preview(b);
    char detail[2048];
    wchar_t label[2048];
    const char *hint = text(row, "hint");
    snprintf(detail, sizeof detail, "%s%s%s", text(row, "label"), *hint ? "\r\n" : "", hint);
    if (t == NODE_FLOOR && b->show_details) {
        const char *level = text(row, "ref");
        bool here0 = SAME(level, level_id());
        Faces rooms = here0 ? app.faces : detect(plan(), level);
        size_t used = strlen(detail);
        snprintf(detail + used, sizeof detail - used, "\r\nRooms  %d%s", rooms.n, rooms.limited ? "+" : "");
        if (!here0)
            free_faces(&rooms);
    }
    EnableWindow(b->use, row != NULL);
    SetWindowTextW(b->use, t == NODE_FOLDER  ? L"Expand"
                           : t == NODE_ASSET ? L"Place"
                           : t == NODE_LAYER ? L"Toggle"
                           : t == NODE_STEP  ? L"Go to Step"
                           : t == NODE_FIELD ? L"Apply"
                                             : L"Open");
    if (asset_panel(b->index)) {
        SetWindowTextW(b->favorite, member(fav_items(), id(row)) ? L"\x2605" : L"\x2606");
        EnableWindow(b->favorite, t == NODE_ASSET);
    }
    if (t == NODE_ASSET) {
        Json *item = asset_of(row);
        int source = (int)num(row, "source");
        if (source >= LIB_MATERIAL) {
            SetWindowTextW(b->use, L"Paint");
            snprintf(detail, sizeof detail, "%s   %s\r\n%s", asset_name(item, source), text(item, "color"),
                     text(row, "path"));
            if (item && b->show_preview) {
                Json *p = source == LIB_USER ? app.catalog : plan();
                material_properties(&b->map, p, item);
                material_pixels(&b->map, p, 192, false);
                b->preview_mode = SHOW_TEXTURE;
            }
        } else {
            int n = replaceable(source);
            if (n)
                SetWindowTextW(b->use, L"Replace");
            Json *d = source == LIB_STYLE ? get(item, "defaults") : item;
            char w[64], h[64], depth[64];
            plan_length(w, num(d, "width"), plan());
            plan_length(h, num(d, "height"), plan());
            plan_length(depth, num(d, "depth"), plan());
            snprintf(detail, sizeof detail, "%s\r\n%s%s%s x %s%s", asset_name(item, source), w,
                     source == LIB_OBJECT ? " x " : "", source == LIB_OBJECT ? depth : "", h,
                     n ? "    Replace selection" : "");
            if (b->show_preview && preview_asset(&b->model, item, source))
                b->preview_mode = SHOW_MODEL;
        }
        if (b->catalog)
            catalog_result_details(detail, row, item, source, replaceable(source));
    } else if (b->index == P_PROPERTIES && app.sel && b->show_preview) {
        if (b->model.plan || preview_model(&b->model, copy(plan())))
            b->preview_mode = SHOW_MODEL;
    } else if (b->index == P_PROPERTIES && b->show_preview &&
               ((app.tool == PLACE && app.item) || (opening_tool() && app.style))) {
        if (b->model.plan || asset_model(&b->model, app.tool == PLACE ? app.item : app.style,
                                         app.tool == PLACE ? LIB_OBJECT : LIB_STYLE, false, true))
            b->preview_mode = SHOW_MODEL;
    } else if (b->show_preview) {
        if (t == NODE_CAMERA)
            b->preview_mode = SHOW_VIEW;
        if (t == NODE_FLOOR || t == NODE_SHEET || t == NODE_LAYER_SET)
            b->preview_mode = SHOW_PAGE;
        if (t == NODE_PATH && show_route(b, find_id(get(plan(), "walkPaths"), text(row, "ref"))))
            b->preview_mode = SHOW_ROUTE;
    }
    if (!b->walk) {
        wide(label, COUNT(label), detail);
        SetWindowTextW(b->info, label);
    }
    if (b->value)
        property_load(b, property_item(b, row));
    if (b->slider || b->value)
        size_browser(b);
    if (b->preview)
        InvalidateRect(b->preview, NULL, FALSE);
}
static bool draw_page_thumb(HDC dc, RECT r, Json *row) {
    int type = (int)num(row, "type");
    Json *page = NULL, *layout = NULL;
    if (type == NODE_SHEET) {
        layout = get(plan(), "layout");
        page = find_id(get(layout, "sheets"), text(row, "ref"));
    } else {
        Json *setup = drawing_setup(plan());
        setstr(setup, type == NODE_FLOOR ? "levelId" : "layerSetId", text(row, "ref"));
        layout = quick_page(plan(), setup, true);
        drop(setup);
        page = at(get(layout, "sheets"), 0);
    }
    if (page) {
        PaperFrame frame0 = sheet_frame(layout, page);
        double factor = fmin((r.right - r.left) / frame0.w, (r.bottom - r.top) / frame0.h);
        int w = (int)round(frame0.w * factor), h = (int)round(frame0.h * factor);
        int x = (r.left + r.right - w) / 2, y = (r.top + r.bottom - h) / 2;
        draw_layout_page(dc, layout, page, (RECT){x, y, x + w, y + h});
    }
    if (type != NODE_SHEET)
        drop(layout);
    return page != NULL;
}
static void draw_browser_preview(Browser *b, HDC dc, RECT r) {
    int prev = SaveDC(dc);
    SetDCBrushColor(dc, ui_palette.field);
    FillRect(dc, &r, (HBRUSH)GetStockObject(DC_BRUSH));
    Json *row = current_row(b);
    bool painted = false;
    if (!b->filling && r.right - r.left > 5 && r.bottom - r.top > 5)
        switch (b->preview_mode) {
        case SHOW_MODEL:
            painted = preview_paint(&b->model, dc, r);
            break;
        case SHOW_TEXTURE: {
            MaterialMap *map = &b->map;
            if (map->pixels) {
                BITMAPINFO info = {0};
                info.bmiHeader.biSize = sizeof info.bmiHeader;
                info.bmiHeader.biWidth = map->width;
                info.bmiHeader.biHeight = -map->height;
                info.bmiHeader.biPlanes = 1;
                info.bmiHeader.biBitCount = 32;
                SetStretchBltMode(dc, HALFTONE);
                int w = r.right - r.left, h = r.bottom - r.top;
                StretchDIBits(dc, r.left, r.top, w, h, 0, 0, map->width, map->height, map->pixels, &info,
                              DIB_RGB_COLORS, SRCCOPY);
            } else {
                SetDCBrushColor(dc, RGB((map->color >> 16) & 255, (map->color >> 8) & 255, map->color & 255));
                FillRect(dc, &r, (HBRUSH)GetStockObject(DC_BRUSH));
            }
            painted = true;
            break;
        }
        case SHOW_VIEW: {
            Json *cam = find_id(get(plan(), "cameras"), text(row, "ref"));
            painted = cam && draw_camera(dc, r, cam);
            break;
        }
        case SHOW_PAGE:
            painted = draw_page_thumb(dc, r, row);
            break;
        case SHOW_ROUTE:
            painted = b->frame && draw_camera(dc, r, b->frame);
            break;
        }
    if (!painted) {
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, ui_palette.muted);
        SelectObject(dc, app.font);
        DrawTextW(dc, b->preview_mode ? L"Preview unavailable" : L"Preview", -1, &r,
                  DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
    }
    RestoreDC(dc, prev);
}
static LRESULT CALLBACK preview_proc(HWND h, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR sid, DWORD_PTR data) {
    (void)sid;
    Browser *b = (Browser *)data;
    POINT q = {GET_X_LPARAM(lp), GET_Y_LPARAM(lp)};
    if (msg == WM_ERASEBKGND)
        return TRUE;
    if (msg == WM_LBUTTONDBLCLK) {
        if (b->preview_mode == SHOW_MODEL) {
            preview_reset(&b->model);
            InvalidateRect(h, NULL, FALSE);
        } else
            PostMessageW(b->host, B_ACTIVATE, b->generation, 0);
        return 0;
    }
    if (b->preview_mode == SHOW_MODEL) {
        if (msg == WM_LBUTTONDOWN) {
            b->tracking = true;
            b->previous = q;
            SetCapture(h);
            return 0;
        }
        if (msg == WM_MOUSEMOVE && b->tracking && GetCapture() == h) {
            b->model.yaw -= (q.x - b->previous.x) * .014;
            b->model.pitch = clamp(b->model.pitch + (q.y - b->previous.y) * .014, -1.5, 1.5);
            b->previous = q;
            InvalidateRect(h, NULL, FALSE);
            return 0;
        }
        if (msg == WM_MOUSEWHEEL) {
            b->model.scale = clamp(b->model.scale * pow(1.15, GET_WHEEL_DELTA_WPARAM(wp) / 120.), .1, 20);
            InvalidateRect(h, NULL, FALSE);
            return 0;
        }
    }
    if (msg == WM_LBUTTONUP || msg == WM_CAPTURECHANGED || msg == WM_CANCELMODE) {
        b->tracking = false;
        if (GetCapture() == h)
            ReleaseCapture();
    }
    return DefSubclassProc(h, msg, wp, lp);
}

enum { PB_RENAME = 33, PB_DELETE, PB_FIND, PB_CLOSE };
static bool project_can_delete(Json *r) {
    const char *key = text(r, "ref");
    switch ((int)num(r, "type")) {
    case NODE_CAMERA: {
        Json *cam = find_id(get(plan(), "cameras"), key);
        return cam && !item_locked(cam);
    }
    case NODE_LAYER_SET:
        return count(get(plan(), "layerSets")) > 1;
    case NODE_FLOOR:
        return can_delete_level(plan(), find_id(get(plan(), "levels"), key));
    case NODE_SHEET:
        return find_id(property(plan(), "layout.sheets"), key) != NULL;
    default:
        return false;
    }
}
static void project_options(HMENU m, Json *r) {
    int type = (int)num(r, "type"), ws = (int)num(r, "command");
    bool camera = type == NODE_CAMERA;
    bool saved = type == NODE_LAYER_SET;
    bool floor0 = type == NODE_FLOOR;
    bool close =
        type == NODE_SHEET || type == NODE_LIST || (type == NODE_COMMAND && (ws == SHEETS || ws == ESTIMATE));
    bool editable = !camera || !item_locked(find_id(get(plan(), "cameras"), text(r, "ref")));
    if (camera)
        AppendMenuW(m, MF_STRING | (editable ? 0 : MF_GRAYED), 5, L"Edit View...");
    if (close || camera) {
        bool open = camera ? saved_camera_slot(text(r, "ref")) > 0
                           : workspace_find(type == NODE_LIST || ws == ESTIMATE ? ESTIMATE : SHEETS) != NULL;
        AppendMenuW(m, MF_STRING | (open ? 0 : MF_GRAYED), PB_CLOSE, L"Close View");
    }
    if (camera || saved || floor0 || type == NODE_SHEET) {
        AppendMenuW(m, MF_SEPARATOR, 0, NULL);
        if (camera || saved)
            AppendMenuW(m, MF_STRING | (editable ? 0 : MF_GRAYED), PB_RENAME, L"Rename...");
        if (floor0)
            AppendMenuW(m, MF_STRING, 5, L"Floor Defaults...");
        AppendMenuW(m, MF_STRING | (project_can_delete(r) ? 0 : MF_GRAYED), PB_DELETE,
                    floor0 ? L"Delete Floor" : L"Delete");
        if (camera)
            AppendMenuW(m, MF_STRING | (editable ? 0 : MF_GRAYED), PB_FIND, L"Find in Plan");
        AppendMenuW(m, MF_SEPARATOR, 0, NULL);
    }
}
static void project_action(Browser *b, Json *r, int cmd) {
    if (!r || (cmd == PB_DELETE && !project_can_delete(r)))
        return;
    int type = (int)num(r, "type");
    char key[1024];
    snprintf(key, sizeof key, "%s", text(r, "ref"));
    if (cmd == PB_CLOSE) {
        if (type == NODE_CAMERA)
            close_saved_camera(key);
        else
            workspace_close(
                workspace_find(type == NODE_LIST || num(r, "command") == ESTIMATE ? ESTIMATE : SHEETS));
    } else if (type == NODE_LAYER_SET && (cmd == PB_RENAME || cmd == PB_DELETE))
        edit_saved_plan_view(key, cmd == PB_DELETE);
    else if (type == NODE_FLOOR && cmd == PB_DELETE) {
        activate(b, r);
        if (SAME(level_id(), key))
            dispatch_browser(REMOVE_LEVEL);
    } else if (type == NODE_SHEET && cmd == PB_DELETE) {
        if (show_layout_page(key))
            dispatch_browser(LY_DELETE);
    } else if (type == NODE_CAMERA) {
        Json *cam = find_id(get(plan(), "cameras"), key);
        if (!cam || item_locked(cam))
            return;
        if (cmd == PB_FIND) {
            show_view(PLAN_VIEW);
            set_tool(SELECT_TOOL);
            Json *levels = get(plan(), "levels");
            cam = find_id(get(plan(), "cameras"), key);
            EACH (levels, i)
                if (is(cam, "levelId", id(at(levels, i))) && app.level != i) {
                    change_floor(i);
                    break;
                }
            select_one(find_id(get(plan(), "cameras"), key));
            update_ui();
            redraw();
        } else if (cmd == PB_RENAME) {
            Json *draft = node(OBJECT);
            setstr(draft, "name", text(cam, "name"));
            const Setting f[] = {{L"View", "name", L"View name", LABEL}};
            Inspector ui = {L"Rename View", draft, f, COUNT(f)};
            if (inspect_settings(&ui) && *text(draft, "name") && !is(cam, "name", text(draft, "name"))) {
                setstr(cam, "name", text(draft, "name"));
                snprintf(app.action, sizeof app.action, "Rename saved camera");
                changed(true);
            }
            drop(draft);
        } else if (cmd == PB_DELETE) {
            wchar_t name[320], question[512];
            wide(name, COUNT(name), text(cam, "name"));
            swprintf(question, COUNT(question), L"Delete the saved view \"%ls\"?", name);
            if (native_prompt(app.main, question, L"Delete View", MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2) !=
                IDYES)
                return;
            if (selected(cam))
                toggle_selection(cam);
            erase(plan(), cam);
            snprintf(app.action, sizeof app.action, "Delete saved camera");
            changed(true);
            if (!find_id(get(plan(), "cameras"), key))
                close_saved_camera(key);
        }
    }
}

enum { OBJECT_CREDITS = 37 };
static void object_credits(Json *item) {
    const char *pack = text(item, "collection"), *url = text(item, "origin");
    Json *source = get(get(app.lib.data, "collections"), pack);
    if (!source)
        return;
    char info[2048];
    wchar_t message[2048];
    format_utf8(info, sizeof info,
                "%s\n%s by %s%s%s\n\nSweet Home 3D / %s 1.9.3\n%s\n%s\n\n%s\n%s\n\n"
                "Open Architect contributors adapted the geometry, finishes and plan symbol. "
                "The model keeps its original license.",
                text(item, "name"), text(item, "original"), text(item, "creator"), *url ? "\n" : "", url,
                pack, text(source, "credit"), text(source, "url"), text(source, "license"), text(source, "terms"));
    wide(message, COUNT(message), info);
    native_prompt(app.main, message, L"Object Credits", MB_OK | MB_ICONINFORMATION);
}
static void menu(Browser *b, POINT pt, bool context) {
    Json *r = current_row(b);
    int t = r ? (int)num(r, "type") : -1;
    unsigned generation = b->generation;
    HMENU m = CreatePopupMenu();
    if (context && r) {
        bool project = doc_panel(b->index) || t == NODE_LAYER_SET;
        AppendMenuW(m, MF_STRING, 1,
                    t == NODE_ASSET    ? (num(r, "source") >= LIB_MATERIAL     ? L"Paint With This Material"
                                          : replaceable((int)num(r, "source")) ? L"Replace Selected With This"
                                                                               : L"Place in Plan")
                    : t == NODE_LAYER  ? L"Toggle Visibility"
                    : t == NODE_FOLDER ? L"Expand or Collapse"
                    : t == NODE_SHEET  ? L"Show Page"
                    : project && t != NODE_PATH ? L"Open View"
                                                : L"Open");
        if (project)
            project_options(m, r);
        if (t == NODE_ASSET) {
            if (replaceable((int)num(r, "source")))
                AppendMenuW(m, MF_STRING, 2, L"Place a New Object");
            AppendMenuW(m, MF_STRING, 3,
                        member(fav_items(), id(r)) ? L"Remove from Favorites" : L"Add to Favorites");
            AppendMenuW(m, MF_STRING, 4, L"Show in Folder");
            if (num(r, "source") == LIB_OBJECT && get(asset_of(r), "collection"))
                AppendMenuW(m, MF_STRING, OBJECT_CREDITS, L"Object Credits...");
            if (num(r, "source") >= LIB_MATERIAL && find_id(asset_collection(LIB_USER), text(r, "ref"))) {
                AppendMenuW(m, MF_STRING, 31, L"Open Object...");
                AppendMenuW(m, MF_STRING, 32, L"Delete from User Catalog...");
            }
        }
        if (t == NODE_FOLDER && asset_panel(b->index))
            AppendMenuW(m, MF_STRING, 4, L"Search This Folder");
        if (t == NODE_PATH || t == NODE_LAYER)
            AppendMenuW(m, MF_STRING, 5, L"Properties...");
        if (t == NODE_LAYER) {
            const char *key = id(r);
            bool locked = layer_locked(key);
            AppendMenuW(m, MF_STRING | (visible(plan(), key, false) ? MF_CHECKED : 0), 18, L"Display in Plan");
            AppendMenuW(m, MF_STRING | (visible(plan(), key, true) ? MF_CHECKED : 0), 19, L"Display in 3D");
            AppendMenuW(m, MF_STRING | (locked ? MF_CHECKED : 0), 20, L"Lock Layer");
            AppendMenuW(m, MF_STRING | (locked ? MF_GRAYED : 0), 21, L"Find Objects on This Layer");
            if (app.sel)
                AppendMenuW(m, MF_STRING, 6, L"Move Selection to This Layer");
        }
        AppendMenuW(m, MF_STRING, 7, L"Copy Item Name");
        AppendMenuW(m, MF_SEPARATOR, 0, NULL);
    }
    if (asset_panel(b->index)) {
        AppendMenuW(m, MF_STRING | (b->favorites ? MF_CHECKED : 0), 10, L"Favorites Only");
        AppendMenuW(m, MF_STRING | (b->deep ? MF_CHECKED : 0), 11, L"Include Subfolders");
        AppendMenuW(m, MF_STRING, 12, L"Show All Folders");
        if (b->catalog) {
            CatalogPane *c = b->catalog;
            AppendMenuW(m, MF_STRING | (c->folders ? MF_CHECKED : 0), 26, L"Show Folders");
            AppendMenuW(m, MF_STRING | (c->results ? MF_CHECKED : 0), 27, L"Show Filter Results");
            AppendMenuW(m, MF_STRING | (c->tiles ? 0 : MF_CHECKED), 28, L"List Mode");
            AppendMenuW(m, MF_STRING | (c->tiles ? MF_CHECKED : 0), 29, L"Tile Mode");
            AppendMenuW(m, MF_STRING, 30, L"Plant Chooser...");
        }
        AppendMenuW(m, MF_SEPARATOR, 0, NULL);
    }
    if (b->index == P_PALETTE) {
        AppendMenuW(m, MF_STRING, FIT_TOOLS, L"Fit Palette");
        AppendMenuW(m, MF_STRING | (palette_grid() ? MF_CHECKED : 0), GRID_TOOLS, L"Grid View");
        AppendMenuW(m, MF_STRING | (palette_grid() ? 0 : MF_CHECKED), LIST_TOOLS, L"List View");
        AppendMenuW(m, MF_STRING | (option(get(app.prefs, "toolPalette"), "keepWidth", true) ? MF_CHECKED : 0),
                    KEEP_TOOLS, L"Maintain Width");
        AppendMenuW(m, MF_STRING | (palette_current() ? 0 : MF_GRAYED), DEFAULT_TOOLS, L"Default Settings...");
        AppendMenuW(m, MF_SEPARATOR, 0, NULL);
        Json *families = family_list();
        HMENU families_menu = CreatePopupMenu();
        EACH (families, i) {
            Json *f = at(families, i);
            if (is(f, "family", "family.layoutPage"))
                continue;
            wchar_t label[256];
            wide(label, COUNT(label), text(f, "label"));
            AppendMenuW(families_menu, MF_STRING | (palette_current() == f ? MF_CHECKED : 0), 100 + i, label);
        }
        AppendMenuW(m, MF_POPUP | (workspace_active() ? MF_GRAYED : 0), (UINT_PTR)families_menu,
                    L"Tool Family");
        AppendMenuW(m, MF_SEPARATOR, 0, NULL);
    }
    if (b->index == P_LAYERS) {
        AppendMenuW(m, MF_STRING | (flag(app.prefs, "layersUsedOnly") ? MF_CHECKED : 0), 22,
                    L"Only Layers in Use");
        AppendMenuW(m, MF_STRING | (flag(app.prefs, "layersSelectedOnly") ? MF_CHECKED : 0), 23,
                    L"Follow Selection");
        AppendMenuW(m, MF_STRING, 24, L"Manage Layer Sets...");
        if (b->layer_grid)
            AppendMenuW(m, MF_STRING, 25, L"Show Layer Table");
        AppendMenuW(m, MF_SEPARATOR, 0, NULL);
    }
    if (has_preview(b->index))
        AppendMenuW(m, MF_STRING | (b->show_preview ? MF_CHECKED : 0), 13, L"Show Preview");
    AppendMenuW(m, MF_STRING | (b->show_details ? MF_CHECKED : 0), 14, L"Show Details");
    if (!b->child_list || *b->query) {
        AppendMenuW(m, MF_STRING, 15, L"Expand All");
        AppendMenuW(m, MF_STRING, 16, L"Collapse All");
    }
    AppendMenuW(m, MF_STRING, 17, L"Refresh");
    int cmd = native_popup(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, pt.x, pt.y, app.main);
    DestroyMenu(m);
    if (!cmd || !b->host || generation != b->generation)
        return;
    if (cmd >= PB_RENAME && cmd <= PB_CLOSE) {
        project_action(b, r, cmd);
        return;
    }
    if (cmd >= 100) {
        Json *f = at(family_list(), cmd - 100);
        if (f && !workspace_active())
            palette_family(f);
        SetTimer(app.main, 8, 300, NULL);
        SetWindowTextW(b->search, L"");
        KillTimer(b->host, 1);
        populate(b);
        return;
    }
    switch (cmd) {
    case OBJECT_CREDITS:
        object_credits(asset_of(r));
        return;
    case FIT_TOOLS:
        palette_fit();
        return;
    case DEFAULT_TOOLS:
        if (palette_current())
            toolbar_defaults(palette_current(), NULL);
        return;
    case LIST_TOOLS:
    case GRID_TOOLS:
    case KEEP_TOOLS: {
        Json *prefs = ensure(app.prefs, "toolPalette", OBJECT);
        if (cmd == KEEP_TOOLS)
            setbool(prefs, "keepWidth", !option(prefs, "keepWidth", true));
        else
            setstr(prefs, "view", cmd == LIST_TOOLS ? "list" : "grid");
        if (!option(prefs, "keepWidth", true))
            palette_fit();
        SetTimer(app.main, 8, 300, NULL);
        populate(b);
        return;
    }
    case 31:
    case 32: {
        char key[1024];
        snprintf(key, sizeof key, "%s", text(r, "ref"));
        catalog_item_action(key, cmd == 32);
        return;
    }
    case 1:
        activate(b, r);
        return;
    case 2:
        activate_asset(r, true);
        return;
    case 3:
        favorite(b, r);
        return;
    case 4:
        browser_reveal(b->index, t == NODE_ASSET ? text(r, "path") : id(r));
        return;
    case 5:
        if (t == NODE_CAMERA)
            camera_specification(find_id(get(plan(), "cameras"), text(r, "ref")));
        if (t == NODE_PATH)
            walk_specification(find_id(get(plan(), "walkPaths"), text(r, "ref")));
        if (t == NODE_FLOOR) {
            activate(b, r);
            dispatch_browser(FLOOR_SPEC);
        }
        if (t == NODE_LAYER)
            layer_properties(id(r));
        return;
    case 6:
        if (app.sel) {
            for (int i = 0; i < selection_count(); i++)
                assign_layer(selected_at(i), id(r));
            snprintf(app.action, sizeof app.action, "Assign layer");
            changed(true);
        }
        return;
    case 7:
        copy_text(b->host, t == NODE_ASSET ? asset_name(asset_of(r), (int)num(r, "source")) : text(r, "label"));
        return;
    case 18:
    case 19: {
        bool dim = cmd == 19;
        setbool(visibility(plan(), dim), id(r), !visible(plan(), id(r), dim));
        snprintf(app.action, sizeof app.action, "Change layer visibility");
        changed(true);
        return;
    }
    case 20:
        set_layer_locked(id(r), !layer_locked(id(r)));
        snprintf(app.action, sizeof app.action, "Change layer lock");
        changed(true);
        return;
    case 21: {
        int n = find_layer_objects(id(r));
        if (n <= 0)
            notice(n ? L"More than 4,096 objects are on that layer." : L"No objects are on that layer.");
        return;
    }
    case 22:
    case 23: {
        const char *name = cmd == 22 ? "layersUsedOnly" : "layersSelectedOnly";
        setbool(app.prefs, name, !flag(app.prefs, name));
        SetTimer(app.main, 8, 300, NULL);
        break;
    }
    case 25:
        SendMessageW(b->host, LAYER_MODE, FALSE, 0);
        return;
    case 24:
        dispatch_browser(LAYER_PRESETS);
        return;
    case 10:
        b->favorites = !b->favorites;
        if (b->catalog) {
            catalog_navigate(b);
            return;
        }
        break;
    case 26:
        b->catalog->folders = !b->catalog->folders;
        break;
    case 27:
        b->catalog->results = !b->catalog->results;
        break;
    case 28:
    case 29:
        catalog_mode(b, cmd == 29);
        return;
    case 30:
        dispatch_browser(PLANT_CHOOSE);
        return;
    case 11:
        b->deep = !b->deep;
        break;
    case 12:
        browser_reveal(b->index, "");
        return;
    case 13:
        b->show_preview = !b->show_preview;
        break;
    case 14:
        b->show_details = !b->show_details;
        break;
    case 15:
    case 16:
        b->filling = true;
        EACH (b->rows, i)
            if (num(at(b->rows, i), "type") == NODE_FOLDER)
                TreeView_Expand(b->tree, b->handles[i], cmd == 15 ? TVE_EXPAND : TVE_COLLAPSE);
        b->filling = false;
        if (b->catalog)
            catalog_save_expansion(b);
        return;
    }
    if (b->catalog && cmd != 17) {
        if (!b->catalog->folders && !b->catalog->results && !b->show_preview)
            b->catalog->results = true;
        catalog_save_view(b);
        catalog_results(b);
        return;
    }
    if (cmd == 11 || cmd == 13 || cmd == 14) {
        Json *prefs = ensure(ensure(app.prefs, "panelDisplay", OBJECT), panel_id(b->index), OBJECT);
        setbool(prefs, "details", b->show_details);
        setbool(prefs, "preview", b->show_preview);
        setbool(prefs, "subfolders", b->deep);
        SetTimer(app.main, 8, 300, NULL);
    }
    size_browser(b);
    populate(b);
}
static void place_pixels(HWND h, int x, int y, int w, int cy, bool show) {
    if (!h)
        return;
    if (show)
        MoveWindow(h, x, y, (int)fmax(1, w), (int)fmax(1, cy), TRUE);
    ShowWindow(h, show ? SW_SHOWNA : SW_HIDE);
}
static void place_control(HWND h, int x, int y, int w, int cy, bool show) {
    if (!h)
        return;
    int left = ui_px(x), top = ui_px(y);
    place_pixels(h, left, top, ui_px(x + w) - left, ui_px(y + cy) - top, show);
}
static HWND part(Browser *b, LPCWSTR cls, LPCWSTR label, DWORD style, int control);

static void init_strip(Browser *b) {
    FinishStrip *f = b->strip = resize(NULL, sizeof *f);
    *f = (FinishStrip){0};

    f->active =
        part(b, L"STATIC", L"", SS_LEFTNOWORDWRAP | SS_CENTERIMAGE | SS_NOPREFIX | SS_ENDELLIPSIS, B_ACTIVE);
    f->paint = part(b, L"BUTTON", L"Paint", BS_PUSHBUTTON | WS_TABSTOP, B_PAINT);
    f->pick = part(b, L"BUTTON", L"Pick", BS_PUSHBUTTON | WS_TABSTOP, B_PICK);
    f->edit = part(b, L"BUTTON", L"Copy...", BS_PUSHBUTTON | WS_TABSTOP, B_COPY);
    f->restore = part(b, L"BUTTON", L"Default", BS_PUSHBUTTON | WS_TABSTOP, B_DEFAULT);
    f->scope = part(b, L"COMBOBOX", L"", CBS_DROPDOWNLIST | WS_VSCROLL | WS_TABSTOP, B_SCOPE);
    const wchar_t *scopes[] = {L"Component", L"Object", L"Room", L"Floor", L"Plan"};
    for (int k = 0; k < COUNT(scopes); k++)
        SendMessageW(f->scope, CB_ADDSTRING, 0, (LPARAM)scopes[k]);
    f->only = part(b, L"BUTTON", L"In plan", BS_AUTOCHECKBOX | WS_TABSTOP, B_ONLY);
    f->match = part(b, L"BUTTON", L"Match only", BS_AUTOCHECKBOX | WS_TABSTOP, B_MATCH);
    f->blend = part(b, L"BUTTON", L"Blend", BS_AUTOCHECKBOX | WS_TABSTOP, B_BLEND);
    for (int i = 0; i < RECENT_SWATCHES; i++)
        f->recent[i] = part(b, L"BUTTON", L"", BS_OWNERDRAW | WS_TABSTOP, B_RECENT + i);
    f->make = part(b, L"BUTTON", L"New...", BS_PUSHBUTTON | WS_TABSTOP, B_NEW);
    f->load = part(b, L"BUTTON", L"Import...", BS_PUSHBUTTON | WS_TABSTOP, B_IMPORT);
    f->plan0 = part(b, L"BUTTON", L"Plan...", BS_PUSHBUTTON | WS_TABSTOP, B_PLAN);
    update_strip(b, true);
}
static void size_strip(FinishStrip *f, int w, int *top, int *bottom) {
    int h = *bottom - *top;
    bool room = h >= 235 && w >= 160, active = room && h >= 270, wide0 = w >= 240;
    int y = *top, j = (w - 6) / 3;
    place_control(f->active, 4, y, w - 71, 23, active);
    place_control(f->restore, w - 64, y, 68, 23, active);
    if (active)
        y += 26;
    place_control(f->paint, 4, y, j, 25, room);
    place_control(f->pick, 7 + j, y, j, 25, room);
    place_control(f->edit, 10 + j * 2, y, w - 2 * j - 6, 25, room);
    if (room)
        y += 28;
    place_control(f->scope, 4, y, w - 72, 174, room);
    place_control(f->only, w - 64, y, 68, 24, room);
    if (room)
        y += 27;
    place_control(f->match, 4, y, w - 72, 23, room);
    place_control(f->blend, w - 64, y, 68, 23, room);
    if (room)
        y += 26;
    int n = active && h >= 325 ? (int)fmin(f->count, w / 30) : 0;
    for (int i = 0; i < RECENT_SWATCHES; i++)
        place_control(f->recent[i], 4 + 30 * i, y, 29, 29, i < n);
    if (n)
        y += 32;
    *top = y;
    bool foot = h >= 185 && w >= 160;
    if (foot)
        *bottom -= 28;
    place_control(f->make, 4, *bottom, j, 25, foot);
    place_control(f->load, 7 + j, *bottom, j, 25, foot);
    place_control(f->plan0, 10 + j * 2, *bottom, w - 2 * j - 6, 25, foot);
    if (room) {
        SetWindowTextW(f->pick, app.variant == PAINT_PICK && app.tool == PAINT_TOOL ? L"Picking"
                                : wide0                                             ? L"Pick up"
                                                                                    : L"Pick");
        SetWindowTextW(f->match, wide0 ? L"Match clicked material" : L"Match only");
    }
}
static bool strip_command(Browser *b, WPARAM wp) {
    int cmd = LOWORD(wp);
    if (cmd < B_PAINT || cmd >= B_RECENT + RECENT_SWATCHES)
        return false;
    if (cmd == B_SCOPE && HIWORD(wp) != CBN_SELCHANGE)
        return true;
    if (cmd != B_SCOPE && HIWORD(wp) != BN_CLICKED)
        return true;
    FinishStrip *f = b->strip;
    switch (cmd) {
    case B_SCOPE: {
        int i = (int)SendMessageW(f->scope, CB_GETCURSEL, 0, 0);
        if (i >= 0 && i < 5)
            painter_command(MAT_COMPONENT + i);
        break;
    }
    case B_ONLY:
        f->used = IsDlgButtonChecked(b->host, B_ONLY) == BST_CHECKED;
        populate(b);
        break;
    case B_MATCH:
        painter_command(MAT_MATCH);
        break;
    case B_BLEND:
        painter_command(MAT_BLEND);
        break;
    case B_PICK:
        painter_command(PAINT_PICK);
        break;
    case B_DEFAULT:
        painter_command(MAT_RESTORE);
        break;
    case B_PAINT:
        set_tool(app.tool == PAINT_TOOL && !app.variant ? SELECT_TOOL : PAINT_TOOL);
        break;
    case B_COPY:
        edit_paint_material();
        break;
    case B_NEW:
        dispatch_browser(MAT_NEW);
        break;
    case B_IMPORT:
        dispatch_browser(MAT_IMPORT);
        break;
    case B_PLAN:
        dispatch_browser(MAT_PLAN);
        break;
    default: {
        Json *m = recent_finish(cmd - B_RECENT);
        if (m)
            paint_activate(m);
        break;
    }
    }
    update_strip(b, true);
    return true;
}
static void draw_swatch(Browser *b, DRAWITEMSTRUCT *di, int i) {
    RECT rect = di->rcItem;
    int index = swatch_index(b->strip, recent_finish(i));
    if (index >= 0)
        ImageList_Draw(b->strip->icons, index, di->hDC, rect.left + ui_px(1), rect.top + ui_px(1), ILD_NORMAL);
    SetDCBrushColor(di->hDC, (di->itemState & ODS_SELECTED) ? ui_palette.accent : ui_palette.border);
    FrameRect(di->hDC, &rect, (HBRUSH)GetStockObject(DC_BRUSH));
    if (di->itemState & ODS_FOCUS)
        DrawFocusRect(di->hDC, &rect);
}

static void catalog_position(Browser *b, int w, int h) {
    CatalogPane *c = b->catalog;
    bool search = h >= 88, nav = search && w >= 164, full = search && w >= 211, bar = h >= 157;
    int top = search ? 33 : 2, bottom = h - 4;
    place_control(c->previous, 4, 4, 25, 25, nav);
    place_control(c->forward, 31, 4, 25, 25, nav);
    place_control(b->home, 58, 4, 25, 25, full);
    int left = full ? 85 : nav ? 58 : 4;
    place_control(b->search, left, 4, w + 4 - left - (full ? 54 : 27), 25, search);
    place_control(c->starred, w - 48, 4, 25, 25, full);
    place_control(b->more, w - 21, 4, 25, 25, search);
    bool filters = bar && (count(c->terms_list) || *b->filter_path || b->favorites);
    bool term = filters && (count(c->terms_list) || *b->filter_path) && w > 168;
    place_control(c->parameter, 4, top, w - 88, 24, term);
    place_control(c->terms, term ? w - 81 : 4, top, term ? 85 : w, 24, filters);
    if (filters)
        top += 28;
    if (bar)
        bottom -= 26;
    bool trees = bar && w >= 232;
    place_control(c->plants, 4, bottom, 52, 25, trees);
    left = trees ? 59 : 4;
    place_control(b->status, left, bottom, w - left - 94, 25, bar && w > left + 100);
    place_control(b->favorite, w - 93, bottom, 27, 25, bar);
    place_control(b->use, w - 63, bottom, 67, 25, bar);
    if (bar)
        bottom -= 4;
    int space = (int)fmax(1, bottom - top);
    bool enabled[3] = {c->folders, c->results, b->show_preview};
    int n = enabled[0] + enabled[1] + enabled[2];
    if (space < n * 72 && enabled[2] && n > 1) {
        enabled[2] = false;
        n--;
    }
    if (space < n * 65 && enabled[0] && n > 1) {
        enabled[0] = false;
        n--;
    }
    if (!n) {
        enabled[1] = true;
        n = 1;
    }
    int gap = 5, available = space - (n - 1) * gap;
    double total = 0;
    for (int i = 0; i < 3; i++)
        if (enabled[i])
            total += c->size[i];
    int offset[3] = {0}, splits = 0, remaining = available, parts = n;
    for (int i = 0; i < 3; i++) {
        if (!enabled[i]) {
            c->sizes[i] = 0;
            continue;
        }
        if (parts != n) {
            place_control(c->split[splits++], 4, top, w, gap, true);
            top += gap;
        }
        offset[i] = top;
        int size = parts == 1
                       ? remaining
                       : (int)clamp(round(remaining * c->size[i] / total), 60, remaining - 60 * (parts - 1));
        c->sizes[i] = size;
        remaining -= size;
        parts--;
        total -= c->size[i];
        top += size;
    }
    for (int i = splits; i < 2; i++)
        ShowWindow(c->split[i], SW_HIDE);
    int title = c->sizes[0] >= 92 ? 22 : 0;
    place_control(c->folders_title, 4, offset[0], w, title, title > 0);
    place_control(b->tree, 4, offset[0] + title, w, c->sizes[0] - title, enabled[0]);
    title = c->sizes[1] >= 75 ? 27 : 0;
    int buttons = w > 256 ? 140 : 54;
    place_control(c->results_title, 4, offset[1], w - buttons, title, title > 0);
    place_control(c->subfolders, w - 134, offset[1], 83, 24, title > 0 && w > 256);
    place_control(c->mode, w - 48, offset[1], 52, 24, title > 0);
    place_control(c->list, 4, offset[1] + title, w, c->sizes[1] - title, enabled[1]);
    if (enabled[1])
        catalog_width(b);
    int preview = c->sizes[2];
    bool side = w >= 335 && preview >= 85;
    int info = b->show_details && preview >= 100 ? (int)clamp(preview * .39, 45, 72) : 0;
    if (side && b->show_details) {
        int image = (int)fmin(preview, w * .48);
        place_control(b->preview, 4, offset[2], image, preview, true);
        place_control(b->info, 8 + image, offset[2], w - image - 4, preview, true);
    } else {
        place_control(b->preview, 4, offset[2], w, preview - info, enabled[2]);
        place_control(b->info, 4, offset[2] + preview - info + 1, w, info - 1, info > 0);
    }
    b->preview_shown = enabled[2];
}
static LRESULT CALLBACK catalog_sash(HWND h, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR sid, DWORD_PTR data) {
    Browser *b = (Browser *)data;
    CatalogPane *c = b->catalog;
    if (msg == WM_LBUTTONDOWN) {
        int visible[3], n = 0;
        for (int i = 0; i < 3; i++)
            if (c->sizes[i] > 0)
                visible[n++] = i;
        if (sid + 1 >= (UINT_PTR)n)
            return 0;
        c->first = visible[sid];
        c->second = visible[sid + 1];
        c->drag_size[0] = c->sizes[c->first];
        c->drag_size[1] = c->sizes[c->second];
        memcpy(c->start_size, c->size, sizeof c->size);
        POINT p = {0, GET_Y_LPARAM(lp)};
        MapWindowPoints(h, b->host, &p, 1);
        c->drag_start = p.y;
        SetCapture(h);
        return 0;
    }
    if (msg == WM_MOUSEMOVE && GetCapture() == h) {
        POINT p = {0, GET_Y_LPARAM(lp)};
        MapWindowPoints(h, b->host, &p, 1);
        int first = c->first, second = c->second;
        double span = c->drag_size[0] + c->drag_size[1];
        double share = clamp(c->drag_size[0] + ui_units(p.y - c->drag_start), 60, span - 60) / span;
        double total = c->start_size[first] + c->start_size[second];
        c->size[first] = share * total;
        c->size[second] = (1 - share) * total;
        size_browser(b);
        return 0;
    }
    if (msg == WM_CANCELMODE && GetCapture() == h) {
        memcpy(c->size, c->start_size, sizeof c->size);
        size_browser(b);
        ReleaseCapture();
        return 0;
    }
    if (msg == WM_LBUTTONUP && GetCapture() == h) {
        ReleaseCapture();
        return 0;
    }
    if (msg == WM_CAPTURECHANGED)
        catalog_save_view(b);
    return sash_default(h, msg, wp, lp, false);
}
static HIMAGELIST thumbnail_list(int size) {
    HIMAGELIST images = ImageList_Create(size, size, ILC_COLOR32, CATALOG_ICONS, 1);
    if (images && !ImageList_SetImageCount(images, CATALOG_ICONS)) {
        ImageList_Destroy(images);
        images = NULL;
    }
    return images;
}
static void browser_scale(Browser *b) {
    if (!b->tree || b->dpi == ui_dpi())
        return;
    b->dpi = ui_dpi();
    int height = b->index == P_ESTIMATE ? 26 : 22;
    if (b->strip) {
        FinishStrip *f = b->strip;
        int side = thumbnail_px(SWATCH_PIXELS);
        HIMAGELIST old = f->icons;
        f->icons = ImageList_Create(side, side, ILC_COLOR32, 16, 16);
        TreeView_SetImageList(b->tree, f->icons, TVSIL_NORMAL);
        if (old)
            ImageList_Destroy(old);
        clear_swatches(f);
        height = SWATCH_PIXELS + 4;
    }
    if (b->catalog || b->index == P_LIBRARY || b->index == P_OPENINGS) {
        CatalogImages *c = &b->pictures;
        c->pending = 0;
        c->next = 0;
        memset(c->hashes, 0, sizeof c->hashes);
        for (int i = 0; i < (b->catalog ? 2 : 1); i++) {
            int size = b->catalog ? (i ? CATALOG_SMALL : CATALOG_TILE) : CATALOG_TREE;
            HIMAGELIST old = c->images[i];
            c->images[i] = thumbnail_list(thumbnail_px(size));
            if (b->catalog)
                ListView_SetImageList(b->catalog->list, c->images[i], i ? LVSIL_SMALL : LVSIL_NORMAL);
            else
                TreeView_SetImageList(b->tree, c->images[i], TVSIL_NORMAL);
            if (old)
                ImageList_Destroy(old);
        }
        if (b->catalog)
            ListView_SetIconSpacing(b->catalog->list, ui_px(90), ui_px(97));
        else {
            height = CATALOG_TREE + 4;
            TreeView_SetIndent(b->tree, ui_px(12));
        }
    }
    TreeView_SetItemHeight(b->tree, ui_px(height));
}
static void catalog_init(Browser *b) {
    CatalogPane *c = calloc(1, sizeof *c);
    if (!c)
        return;
    b->catalog = c;
    Json *pref = catalog_prefs(), *panels = get(pref, "panels"), *sizes = get(pref, "sizes");
    b->deep = option(pref, "subfolders", b->deep);
    b->show_preview = option(panels, "preview", b->show_preview);
    b->show_details = option(panels, "details", b->show_details);
    c->folders = option(panels, "folders", true);
    c->results = option(panels, "results", true);
    if (!b->show_preview && !c->folders && !c->results)
        c->results = true;
    snprintf(b->filter_path, sizeof b->filter_path, "%s", text(pref, "folder"));
    const double defaults[] = {1, 1.6, .9};
    for (int i = 0; i < 3; i++) {
        Json *v0 = at(sizes, i);
        c->size[i] =
            v0 && v0->kind == NUMBER && v0->number > .05 && v0->number < 100 ? v0->number : defaults[i];
    }
    c->terms_list = node(ARRAY);
    c->history = node(ARRAY);
    c->cursor = -1;
    c->tiles = !is(pref, "mode", "list");
    c->list = part(b, WC_LISTVIEWW, L"",
                   WS_BORDER | WS_TABSTOP | LVS_AUTOARRANGE | LVS_SHAREIMAGELISTS | LVS_SINGLESEL |
                       LVS_SHOWSELALWAYS | LVS_NOCOLUMNHEADER | (c->tiles ? LVS_ICON : LVS_REPORT),
                   B_RESULTS);
    SetWindowSubclass(c->list, results_proc, 1, (DWORD_PTR)b);
    ListView_SetExtendedListViewStyle(c->list, LVS_EX_DOUBLEBUFFER | LVS_EX_FULLROWSELECT | LVS_EX_LABELTIP |
                                                   LVS_EX_INFOTIP);
    for (int i = 0; i < 2; i++) {

        LVCOLUMNW col = {.mask = LVCF_TEXT | LVCF_WIDTH, .pszText = i ? L"Size" : L"Name", .cx = i ? 0 : 200};
        ListView_InsertColumn(c->list, i, &col);
        c->split[i] = part(b, L"STATIC", L"", SS_NOTIFY, B_SPLIT0 + i);
        SetWindowSubclass(c->split[i], catalog_sash, (UINT_PTR)i, (DWORD_PTR)b);
    }
    DWORD pushstyle = BS_PUSHBUTTON | WS_TABSTOP, checkstyle = BS_CHECKBOX | BS_PUSHLIKE | WS_TABSTOP;
    c->previous = part(b, L"BUTTON", L"\x2190", pushstyle, B_PREVIOUS);
    c->forward = part(b, L"BUTTON", L"\x2192", pushstyle, B_FORWARD);
    c->starred = part(b, L"BUTTON", L"\x2606", checkstyle, B_STARRED);
    c->mode = part(b, L"BUTTON", L"List", pushstyle, B_MODE);
    c->subfolders = part(b, L"BUTTON", L"Subfolders", checkstyle, B_SUBFOLDERS);
    c->plants = part(b, L"BUTTON", L"Plants", pushstyle, B_PLANTS);
    c->parameter = part(b, L"BUTTON", L"", pushstyle, B_PARAMETER);
    c->terms = part(b, L"BUTTON", L"Filters", pushstyle, B_TERMS);
    c->folders_title = part(b, L"STATIC", L"Folders", SS_LEFTNOWORDWRAP | SS_CENTERIMAGE, B_FOLDERS_TITLE);
    c->results_title = part(b, L"STATIC", L"Filter Results",
                            SS_LEFTNOWORDWRAP | SS_CENTERIMAGE | SS_ENDELLIPSIS, B_RESULTS_TITLE);
    HWND tips =
        CreateWindowExW(0, TOOLTIPS_CLASSW, NULL, WS_POPUP | TTS_ALWAYSTIP | TTS_NOPREFIX, CW_USEDEFAULT,
                        CW_USEDEFAULT, CW_USEDEFAULT, CW_USEDEFAULT, b->host, NULL, app.instance, NULL);
    control_tip(tips, b->host, c->previous, L"Back");
    control_tip(tips, b->host, c->forward, L"Forward");
    control_tip(tips, b->host, b->home, L"Show all folders and clear filters");
    control_tip(tips, b->host, c->starred, L"Show favorites only");
    control_tip(tips, b->host, b->favorite, L"Add or remove the selected favorite");
    control_tip(tips, b->host, c->terms, L"Remove search filters");
    control_tip(tips, b->host, c->subfolders, L"Search subfolders");
    control_tip(tips, b->host, c->plants, L"Plant Chooser");
    control_tip(tips, b->host, b->more, L"Library Browser settings");
}
static void catalog_dispose(Browser *b) {
    CatalogPane *c = b->catalog;
    if (!c)
        return;
    drop(c->items);
    drop(c->terms_list);
    drop(c->history);

    free(c);
    b->catalog = NULL;
}
static void size_browser(Browser *b) {
    if (!b->tree)
        return;
    RECT r;
    GetClientRect(b->host, &r);
    int w = (int)fmax(1, ui_units(r.right) - 8), h = ui_units(r.bottom);
    if (b->catalog) {
        catalog_position(b, w, h);
        return;
    }
    if (b->layer_grid) {
        bool table = !flag(app.prefs, "layersTree");
        place_pixels(b->layer_grid, 0, 0, r.right, r.bottom, table);
        if (table) {
            HWND controls[] = {b->tree, b->search, b->more, b->use, b->status, b->info};
            for (int i = 0; i < COUNT(controls); i++)
                ShowWindow(controls[i], SW_HIDE);
            return;
        }
    }
    int bottom = h - 4;
    bool asset = asset_panel(b->index);
    bool search = h >= (b->value ? 98 : 88);
    int top = search ? 33 : 2;
    place_control(b->home, 4, 4, 25, 25, search && asset);
    place_control(b->search, asset ? 32 : 4, 4, w - (asset ? 57 : 29), 25, search);
    place_control(b->more, w - 21, 4, 25, 25, search);
    if (b->child_list) {
        bool tools = !*b->query;
        if (tools) {
            ShowWindow(b->tree, SW_HIDE);
            ShowWindow(b->use, SW_HIDE);
            bool family = palette_current() != NULL;
            int title = h > 115 ? 24 : 0;
            place_control(b->status, 4, top, w, title, title != 0);
            top += title;
            int info = family ? (b->show_details && h - top > 145 ? 64 : 0) : bottom - top;
            place_control(b->info, 4, bottom - info, w, info, info > 0);
            place_control(b->child_list, 4, top, w, bottom - top - info - 3, family);
            palette_width(b);
            return;
        }
        ShowWindow(b->child_list, SW_HIDE);
    }
    Json *field0 = b->value ? property_item(b, current_row(b)) : NULL;
    HWND input = field0 ? property_input(b, field0) : NULL;
    if (b->index == P_ESTIMATE) {
        bool scope = h >= 115;
        int half = (w - 3) / 2;
        place_control(GetDlgItem(b->host, B_PLAN_TOTAL), 4, top, half, 25, scope);
        place_control(GetDlgItem(b->host, B_FLOOR_TOTAL), 7 + half, top, w - half - 3, 25, scope);
        if (scope)
            top += 29;
    }
    if (h >= 136 || (input && h >= 42)) {
        bottom -= 27;
        int controls = asset ? 96 : 70;
        place_control(b->status, 4, bottom, w - controls, 25, !input);
        if (b->value) {
            place_control(b->value, 4, bottom, w - controls, 25, input == b->value);
            place_control(b->option, 4, bottom, w - controls, 240, input == b->option);
        }
        place_control(b->use, w - 60, bottom, 64, 25, true);
        place_control(b->favorite, w - 89, bottom, 26, 25, asset);
        bottom -= 4;
    } else {
        ShowWindow(b->use, SW_HIDE);
        ShowWindow(b->status, SW_HIDE);
        if (b->value) {
            ShowWindow(b->value, SW_HIDE);
            ShowWindow(b->option, SW_HIDE);
        }
        if (b->favorite)
            ShowWindow(b->favorite, SW_HIDE);
    }
    if (b->index == P_HISTORY && h >= 112) {
        int half = (w - 3) / 2;
        place_control(b->home, 4, top, half, 25, true);
        place_control(b->favorite, 7 + half, top, w - half - 3, 25, true);
        top += 29;
    }
    if (b->strip)
        size_strip(b->strip, w, &top, &bottom);
    bool route = b->walk != NULL && b->preview_mode == SHOW_ROUTE;
    bool controls = route && b->index == P_WALK;
    int available = bottom - top;
    int info = b->show_details && available > 118 ? (route ? 23 : 46) : 0;
    bool show = b->show_preview && (b->index != P_PROPERTIES || b->preview_mode == SHOW_MODEL) &&
                available - info > (controls ? 172 : 195);
    int rows = show && controls ? (available - info > 234 ? 3 : 1) : 0;
    int slider = show && route ? (controls ? 30 : 24) : 0;
    int space = available - info - rows * 29 - slider;
    int preview = show ? (int)(controls ? fmin(space - 50, fmax(space * .72, 60)) : fmin(245, space * .37)) : 0;
    if (b->preview_shown != (preview > 0)) {
        b->preview_shown = preview > 0;
        if (!b->preview_shown)
            stop_route(b);
        if (b->index == P_WALK && app.canvas)
            InvalidateRect(app.canvas, NULL, FALSE);
    }
    bottom -= info;
    place_control(b->info, 4, bottom, w, info, info > 0);
    if (b->key_list) {
        bool full = rows == 3;
        if (full)
            bottom -= 29;
        int button = (int)fmin(77, w * .35);
        place_control(b->key_list, 4, bottom, w - button - 3, 200, full);
        place_control(GetDlgItem(b->host, B_EDIT_KEY), 4 + w - button, bottom, button, 25, full);
        if (full)
            bottom -= 29;
        for (int i = 0; i < 3; i++) {
            int x = w * i / 3;
            place_control(GetDlgItem(b->host, B_DEFINE + i), 4 + x, bottom, w * (i + 1) / 3 - x - 2, 25, full);
        }
        if (rows)
            bottom -= 29;
        int small = (int)fmax(16, fmin(44, (w - 58) / 5.));
        for (int i = 0; i < 6; i++)
            place_control(GetDlgItem(b->host, B_PREV_KEY + i), 4 + i * small, bottom,
                          i == 5 ? w - small * 5 : small - 1, 25, rows > 0);
    }
    bottom -= slider;
    place_control(b->slider, 4, bottom, w, slider, slider > 0);
    bottom -= preview;
    place_control(b->preview, 4, bottom, w, preview, preview > 0);
    place_control(b->tree, 4, top, w, bottom - top - 3, true);
}
#define B_USE_RESULT (WM_APP + 68)
static void catalog_pop(Browser *b, int index) {
    CatalogPane *c = b->catalog;
    if (index >= 0)
        remove_at(c->terms_list, index);
    else {
        b->filter_path[0] = 0;
        c->forced = false;
    }
    catalog_navigate(b);
}
static void catalog_filters(Browser *b) {
    CatalogPane *c = b->catalog;
    HMENU m = CreatePopupMenu();
    if (*b->filter_path)
        AppendMenuW(m, MF_STRING, 50, L"Remove folder filter");
    if (b->favorites)
        AppendMenuW(m, MF_STRING, 51, L"Remove favorites filter");
    EACH (c->terms_list, i) {
        wchar_t term[MAX_QUERY], entry[MAX_QUERY + 16];
        wide(term, COUNT(term), str(at(c->terms_list, i)));
        swprintf(entry, COUNT(entry), L"Remove %ls", term);
        AppendMenuW(m, MF_STRING, i + 1, entry);
    }
    AppendMenuW(m, MF_SEPARATOR, 0, NULL);
    AppendMenuW(m, MF_STRING, 52, L"Clear All Filters");
    RECT rect;
    GetWindowRect(c->terms, &rect);
    int cmd = native_popup(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, rect.left, rect.bottom, app.main);
    DestroyMenu(m);
    if (cmd == 50)
        catalog_pop(b, -1);
    else if (cmd == 51) {
        b->favorites = false;
        catalog_navigate(b);
    } else if (cmd == 52)
        browser_reveal(b->index, "");
    else if (cmd > 0 && cmd <= count(c->terms_list))
        catalog_pop(b, cmd - 1);
}
static void catalog_widen(Browser *b) {
    if (b->catalog->forced) {
        b->filter_path[0] = 0;
        b->catalog->forced = false;
    }
}
static void catalog_commit(Browser *b) {
    CatalogPane *c = b->catalog;
    wchar_t query[MAX_QUERY];
    GetWindowTextW(b->search, query, COUNT(query));
    wchar_t *begin = query;
    while (iswspace(*begin))
        begin++;
    int n = (int)wcslen(begin);
    while (n > 0 && iswspace(begin[n - 1]))
        begin[--n] = 0;
    if (!n)
        return;
    if (count(c->terms_list) >= CATALOG_TERMS) {
        SetWindowTextW(b->status, L"Remove a filter first");
        return;
    }
    catalog_widen(b);
    char term[MAX_QUERY * 4];
    if (!WideCharToMultiByte(CP_UTF8, 0, begin, -1, term, sizeof term, NULL, NULL))
        return;
    if (!member(c->terms_list, term))
        push(c->terms_list, string_value(term));
    SetWindowTextW(b->search, L"");
    catalog_navigate(b);
}
static bool catalog_key(Browser *b, MSG *m, bool ctrl, bool shift) {
    CatalogPane *c = b->catalog;
    int key = (int)m->wParam;
    if (m->hwnd == b->search) {
        if (key == VK_RETURN) {
            if (shift)
                SetFocus(c->results ? c->list : b->tree);
            else
                catalog_commit(b);
            return true;
        }
        if (key == VK_BACK && !GetWindowTextLengthW(b->search) && count(c->terms_list)) {
            catalog_pop(b, count(c->terms_list) - 1);
            return true;
        }
        if (key == VK_DOWN && c->results && ListView_GetItemCount(c->list)) {
            SetFocus(c->list);
            if (ListView_GetNextItem(c->list, -1, LVNI_SELECTED) < 0)
                ListView_SetItemState(c->list, 0, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
            return true;
        }
    }
    if (m->hwnd == c->list) {
        if (key == VK_RETURN) {
            Json *row = current_row(b);
            if (num(row, "type") == NODE_ASSET)
                activate(b, row);
            return true;
        }
        if (ctrl && key == 'D') {
            favorite(b, current_row(b));
            return true;
        }
        if (key == VK_BACK) {
            catalog_go(b, -1);
            return true;
        }
    }
    if (ctrl && (key == VK_OEM_4 || key == VK_OEM_6)) {
        catalog_go(b, key == VK_OEM_4 ? -1 : 1);
        return true;
    }
    if (key == VK_RETURN && m->hwnd != b->tree && m->hwnd != b->info) {
        SendMessageW(m->hwnd, BM_CLICK, 0, 0);
        return true;
    }
    return false;
}
static void catalog_popup(Browser *b, POINT p) {
    HWND list = b->catalog->list;
    if (p.x == -1 && p.y == -1) {
        int index = ListView_GetNextItem(list, -1, LVNI_SELECTED);
        RECT box;
        p = index >= 0 && ListView_GetItemRect(list, index, &box, LVIR_BOUNDS) ? (POINT){box.left, box.bottom}
                                                                               : (POINT){4, 4};
        ClientToScreen(list, &p);
    } else {
        LVHITTESTINFO hit = {.pt = p};
        ScreenToClient(list, &hit.pt);
        int index = ListView_HitTest(list, &hit);
        if (index >= 0) {
            ListView_SetItemState(list, index, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
        } else {
            ListView_SetItemState(list, -1, 0, LVIS_SELECTED);
        }
    }
    menu(b, p, ListView_GetSelectedCount(list) > 0);
}
static bool catalog_message(Browser *b, UINT msg, WPARAM wp, LPARAM lp, LRESULT *reply) {
    CatalogPane *c = b->catalog;
    if (msg == B_USE_RESULT) {
        int index = (int)lp;
        if (wp == b->generation && index == ListView_GetNextItem(c->list, -1, LVNI_SELECTED))
            activate(b, catalog_row(c, index));
        return true;
    }
    if (msg == WM_TIMER) {
        if (wp == 1) {
            if (GetWindowTextLengthW(b->search))
                catalog_widen(b);
            catalog_results(b);
            return true;
        }
    }
    if (msg == WM_CONTEXTMENU) {
        if ((HWND)wp == c->list) {
            catalog_popup(b, (POINT){GET_X_LPARAM(lp), GET_Y_LPARAM(lp)});
            return true;
        }
        if ((HWND)wp == b->tree)
            ListView_SetItemState(c->list, -1, 0, LVIS_SELECTED);
    }
    if (msg == WM_XBUTTONUP) {
        catalog_go(b, GET_XBUTTON_WPARAM(wp) == XBUTTON1 ? -1 : 1);
        *reply = TRUE;
        return true;
    }
    if (msg == WM_COMMAND && HIWORD(wp) == BN_CLICKED) {
        switch (LOWORD(wp)) {
        case B_PREVIOUS:
            catalog_go(b, -1);
            return true;
        case B_FORWARD:
            catalog_go(b, 1);
            return true;
        case B_STARRED:
            b->favorites = !b->favorites;
            catalog_navigate(b);
            return true;
        case B_MODE:
            catalog_mode(b, !c->tiles);
            return true;
        case B_SUBFOLDERS:
            c->forced = false;
            b->deep = !b->deep;
            catalog_save_view(b);
            catalog_results(b);
            return true;
        case B_PLANTS:
            dispatch_browser(PLANT_CHOOSE);
            return true;
        case B_PARAMETER:
            catalog_pop(b, count(c->terms_list) - 1);
            return true;
        case B_TERMS:
            catalog_filters(b);
            return true;
        }
    }
    if (msg != WM_NOTIFY)
        return false;
    NMHDR *n = (NMHDR *)lp;
    if (n->hwndFrom == b->tree) {
        if (n->code == TVN_SELCHANGEDW) {
            Json *folder = row_of(b, TreeView_GetSelection(b->tree));
            c->forced = false;
            if (folder && !SAME(id(folder), b->filter_path)) {
                snprintf(b->filter_path, sizeof b->filter_path, "%s", id(folder));
                b->selected[0] = 0;
                catalog_navigate(b);
            }
            return true;
        }
        if (n->code == TVN_ITEMEXPANDEDW) {
            catalog_save_expansion(b);
            return true;
        }
        return false;
    }
    if (n->hwndFrom != c->list)
        return false;
    if (n->code == LVN_GETDISPINFOW) {
        LVITEMW *item = &((NMLVDISPINFOW *)lp)->item;
        if (item->mask & LVIF_IMAGE)
            item->iImage = catalog_image(b, item->iItem, false);
        return true;
    }
    if (n->code == LVN_GETINFOTIPW) {
        NMLVGETINFOTIPW *tip = (NMLVGETINFOTIPW *)lp;
        Json *r = catalog_row(c, tip->iItem);
        if (r) {
            char details[2048];
            catalog_result_details(details, r, asset_of(r), (int)num(r, "source"), 0);
            wide(tip->pszText, tip->cchTextMax, details);
        }
        return true;
    }
    if (n->code == LVN_ITEMCHANGED) {
        NMLISTVIEW *lv = (NMLISTVIEW *)lp;
        if ((lv->uChanged & LVIF_STATE) && ((lv->uNewState ^ lv->uOldState) & LVIS_SELECTED)) {
            if (!ListView_GetSelectedCount(c->list))
                b->selected[0] = 0;
            preview_selection(b);
        }
        return true;
    }
    if (n->code == NM_CLICK || n->code == NM_RETURN) {
        int i = n->code == NM_RETURN ? ListView_GetNextItem(c->list, -1, LVNI_SELECTED)
                                     : ((NMITEMACTIVATE *)lp)->iItem;
        if (i >= 0) {
            ListView_SetItemState(c->list, i, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
            PostMessageW(b->host, B_USE_RESULT, b->generation, i);
        }
        return true;
    }
    return false;
}
static void tree_menu(Browser *b, POINT point0) {
    if (point0.x == -1 && point0.y == -1) {
        RECT r;
        HTREEITEM h = TreeView_GetSelection(b->tree);
        if (h && TreeView_GetItemRect(b->tree, h, &r, TRUE)) {
            point0 = (POINT){r.left, r.bottom};
            ClientToScreen(b->tree, &point0);
        } else
            GetCursorPos(&point0);
    } else {
        TVHITTESTINFO hit = {.pt = point0};
        ScreenToClient(b->tree, &hit.pt);
        HTREEITEM item = TreeView_HitTest(b->tree, &hit);
        if (!item || !(hit.flags & (TVHT_ONITEM | TVHT_ONITEMRIGHT))) {
            menu(b, point0, false);
            return;
        }
        TreeView_SelectItem(b->tree, item);
    }
    menu(b, point0, true);
}
static LRESULT CALLBACK browser_proc(HWND h, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR sid, DWORD_PTR data) {
    (void)sid;
    Browser *b = (Browser *)data;
    if (msg == LAYER_MODE && b->layer_grid) {
        setbool(app.prefs, "layersTree", wp != 0);
        preferences_save();
        KillTimer(h, 1);
        size_browser(b);
        browser_refresh(P_LAYERS, true);
        SetFocus(wp ? b->tree : GetDlgItem(b->layer_grid, 10));
        return 0;
    }
    if (msg == WM_SIZE) {
        size_browser(b);
        return 0;
    }
    if (msg == WM_DRAWITEM && b->strip && wp >= B_RECENT && wp < B_RECENT + RECENT_SWATCHES) {
        draw_swatch(b, (DRAWITEMSTRUCT *)lp, (int)wp - B_RECENT);
        return TRUE;
    }
    if (msg == WM_DRAWITEM && wp == B_PREVIEW) {
        DRAWITEMSTRUCT *di = (DRAWITEMSTRUCT *)lp;
        draw_browser_preview(b, di->hDC, di->rcItem);
        return TRUE;
    }
    if (msg == WM_TIMER && wp == 3) {
        catalog_load_visible(b);
        return 0;
    }
    if (msg == WM_TIMER && wp == 2 && b->playing && b->walk) {
        double t = b->offset + (double)(GetTickCount64() - b->start) / 1000;
        if (t >= b->route.duration)
            stop_route(b);
        show_frame(b, t);
        return 0;
    }
    if (msg == WM_HSCROLL && b->slider && b->walk && (HWND)lp == b->slider) {
        stop_route(b);
        double t = (double)SendMessageW(b->slider, TBM_GETPOS, 0, 0) / b->ticks;
        show_frame(b, t * b->route.duration);
        return 0;
    }
    if (b->filling)
        return DefSubclassProc(h, msg, wp, lp);
    if (b->child_list && msg == WM_CONTEXTMENU && (HWND)wp == b->child_list) {
        POINT pt = {GET_X_LPARAM(lp), GET_Y_LPARAM(lp)};
        if (pt.x == -1 && pt.y == -1) {
            pt = (POINT){12, 12};
            ClientToScreen(b->child_list, &pt);
        }
        menu(b, pt, false);
        return 0;
    }
    if (b->child_list && msg == WM_NOTIFY && ((NMHDR *)lp)->hwndFrom == b->child_list) {
        palette_notify(b, (NMHDR *)lp);
        return 0;
    }
    if (b->catalog) {
        LRESULT reply = 0;
        if (catalog_message(b, msg, wp, lp, &reply))
            return reply;
    }
    if (msg == B_ACTIVATE) {
        if (wp == b->generation) {
            Json *row = current_row(b);
            if (!lp || lp == (LPARAM)handle_of(b, row))
                activate(b, row);
        }
        return 0;
    }
    if (msg == WM_COMMAND) {
        if (b->index == P_WALK && LOWORD(wp) >= B_PREV_KEY && LOWORD(wp) <= B_KEY_LIST) {
            if (HIWORD(wp) == (LOWORD(wp) == B_KEY_LIST ? CBN_SELCHANGE : BN_CLICKED))
                route_button(b, LOWORD(wp));
            return 0;
        }
        if (b->strip && strip_command(b, wp))
            return 0;
        switch (LOWORD(wp)) {
        case B_SEARCH:
            if (HIWORD(wp) == EN_CHANGE)
                SetTimer(h, 1, 135, NULL);
            return 0;
        case B_PLAN_TOTAL:
        case B_FLOOR_TOTAL:
            if (b->index == P_ESTIMATE && HIWORD(wp) == BN_CLICKED) {
                setstr(ensure(app.prefs, "estimatingList", OBJECT), "panelScope",
                       LOWORD(wp) == B_PLAN_TOTAL ? "all" : "level");
                populate(b);
                SetTimer(app.main, 8, 300, NULL);
            }
            return 0;
        case B_VALUE:
        case B_OPTION:
            if ((LOWORD(wp) == B_VALUE && HIWORD(wp) == EN_CHANGE) ||
                (LOWORD(wp) == B_OPTION && HIWORD(wp) == CBN_SELCHANGE))
                EnableWindow(b->use, TRUE);
            return 0;
        case B_USE:
            if (b->value && property_item(b, current_row(b)))
                property_apply(b);
            else
                activate(b, current_row(b));
            return 0;
        case B_FAV:
            if (b->index == P_HISTORY)
                dispatch_browser(REDO);
            else
                favorite(b, current_row(b));
            return 0;
        case B_HOME:
            if (b->index == P_HISTORY)
                dispatch_browser(UNDO);
            else
                browser_reveal(b->index, "");
            return 0;
        case B_MORE: {
            RECT r;
            GetWindowRect(b->more, &r);
            menu(b, (POINT){r.left, r.bottom}, false);
            return 0;
        }
        }
    }
    if (msg == WM_TIMER && wp == 1) {
        KillTimer(h, 1);
        populate(b);
        return 0;
    }
    if (msg == WM_CONTEXTMENU && (HWND)wp == b->tree) {
        tree_menu(b, (POINT){GET_X_LPARAM(lp), GET_Y_LPARAM(lp)});
        return 0;
    }
    if (msg == WM_NOTIFY) {
        NMHDR *n = (NMHDR *)lp;
        if (n->hwndFrom != b->tree)
            return DefSubclassProc(h, msg, wp, lp);
        if (b->index == P_ESTIMATE && n->code == NM_CUSTOMDRAW)
            return draw_cost(b, (NMTVCUSTOMDRAW *)lp);
        if (n->code == TVN_GETINFOTIPW) {
            NMTVGETINFOTIPW *tip = (NMTVGETINFOTIPW *)lp;
            Json *row = row_of(b, tip->hItem);
            if (*text(row, "hint"))
                wide(tip->pszText, tip->cchTextMax, text(row, "hint"));
            return 0;
        }
        if ((b->strip || (!b->catalog && b->pictures.images[0])) && n->code == TVN_GETDISPINFOW) {
            TVITEMW *item = &((NMTVDISPINFOW *)lp)->item;
            Json *row = at(b->rows, (int)item->lParam - 1);
            int i = b->strip ? swatch_index(b->strip, asset_of(row))
                             : catalog_image(b, (int)item->lParam - 1, false);
            if (item->mask & TVIF_IMAGE)
                item->iImage = i;
            if (item->mask & TVIF_SELECTEDIMAGE)
                item->iSelectedImage = i;
            return 0;
        }
        if (n->code == TVN_SELCHANGEDW) {
            preview_selection(b);
            return 0;
        }
        if (n->code == NM_RETURN) {
            PostMessageW(h, B_ACTIVATE, b->generation, 0);
            return 0;
        }
        if (n->code == NM_CLICK || n->code == NM_DBLCLK) {
            TVHITTESTINFO hit = {0};
            GetCursorPos(&hit.pt);
            ScreenToClient(b->tree, &hit.pt);
            HTREEITEM item = TreeView_HitTest(b->tree, &hit);
            if (!item || !(hit.flags & TVHT_ONITEM))
                return FALSE;
            TreeView_SelectItem(b->tree, item);
            Json *r = row_of(b, item);
            int type = (int)num(r, "type");
            bool single = type == NODE_COST || type == NODE_ASSET || type == NODE_LAYER || type == NODE_STEP ||
                          type == NODE_COMMAND;
            if (type != NODE_FOLDER && single == (n->code == NM_CLICK)) {
                PostMessageW(h, B_ACTIVATE, b->generation, (LPARAM)item);
                return TRUE;
            }
        }
    }
    return DefSubclassProc(h, msg, wp, lp);
}

static HWND part(Browser *b, LPCWSTR cls, LPCWSTR label, DWORD style, int control) {
    HWND h = CreateWindowExW(0, cls, label, WS_CHILD | WS_CLIPSIBLINGS | style, 0, 0, 1, 1, b->host,
                             (HMENU)(INT_PTR)control, app.instance, NULL);
    SendMessageW(h, WM_SETFONT, (WPARAM)app.font, 0);
    return h;
}
void browser_init(int index, HWND parent) {
    if (index < 0 || index >= PANEL_COUNT || browsers[index].host)
        return;
    Browser *b = browsers + index;
    b->index = index;
    b->filling = true;
    Json *prefs = get(get(app.prefs, "panelDisplay"), panel_id(index));
    b->show_preview = has_preview(index) && option(prefs, "preview", true);
    b->show_details = option(prefs, "details", true);
    b->deep = option(prefs, "subfolders", true);
    b->host = CreateWindowExW(WS_EX_CONTROLPARENT, L"STATIC", L"",
                              WS_CHILD | WS_CLIPSIBLINGS | WS_CLIPCHILDREN | SS_NOTIFY, 0, 0, 1, 1, parent,
                              NULL, app.instance, NULL);
    if (!b->host)
        return;
    SetWindowSubclass(b->host, browser_proc, 1, (DWORD_PTR)b);
    b->search = part(b, L"EDIT", L"", ES_AUTOHSCROLL | WS_BORDER | WS_TABSTOP, B_SEARCH);
    SendMessageW(b->search, EM_SETLIMITTEXT, MAX_QUERY - 1, 0);
    SendMessageW(b->search, EM_SETCUEBANNER, TRUE,
                 (LPARAM)(asset_panel(index) ? L"Search items or path:" : L"Search"));
    b->more = part(b, L"BUTTON", L"...", BS_PUSHBUTTON | WS_TABSTOP, B_MORE);
    if (index == P_HISTORY) {
        b->home = part(b, L"BUTTON", L"Undo", BS_PUSHBUTTON | WS_TABSTOP, B_HOME);
        b->favorite = part(b, L"BUTTON", L"Redo", BS_PUSHBUTTON | WS_TABSTOP, B_FAV);
    }
    if (asset_panel(index)) {
        b->home = part(b, L"BUTTON", L"\x2191", BS_PUSHBUTTON | WS_TABSTOP, B_HOME);
        b->favorite = part(b, L"BUTTON", L"\x2606", BS_PUSHBUTTON | WS_TABSTOP, B_FAV);
    }
    b->tree = part(b, WC_TREEVIEWW, L"",
                   TVS_HASBUTTONS | TVS_LINESATROOT | TVS_HASLINES | TVS_SHOWSELALWAYS | TVS_INFOTIP |
                       WS_BORDER | WS_TABSTOP,
                   B_TREE);

    if (has_preview(index)) {
        b->preview = part(b, L"STATIC", L"", SS_OWNERDRAW | SS_NOTIFY | WS_BORDER, B_PREVIEW);
        SetWindowSubclass(b->preview, preview_proc, 1, (DWORD_PTR)b);
    }
    if (doc_panel(index)) {
        b->slider = part(b, TRACKBAR_CLASSW, L"",
                         TBS_HORZ | (index == P_WALK ? TBS_BOTTOM : TBS_NOTICKS) | WS_TABSTOP, B_SLIDER);
        SendMessageW(b->slider, TBM_SETRANGE, TRUE, MAKELPARAM(0, 1000));
    }
    if (index == P_WALK) {
        static const wchar_t *const labels[] = {L"|<",   L"<",         L">",      L">|",        L"|\x25B6",
                                                L"Play", L"Define...", L"Camera", L"Record...", L"Edit key..."};
        static const wchar_t *const hints[] = {L"Previous key frame",
                                               L"Previous frame",
                                               L"Next frame",
                                               L"Next key frame",
                                               L"Play from the beginning",
                                               L"Play or pause the preview",
                                               L"Walkthrough Path Specification",
                                               L"Create Camera View from this frame",
                                               L"Record a walkthrough along this path",
                                               L"Edit or clear this key frame"};
        HWND tips =
            CreateWindowExW(0, TOOLTIPS_CLASSW, NULL, WS_POPUP | TTS_ALWAYSTIP | TTS_NOPREFIX, CW_USEDEFAULT,
                            CW_USEDEFAULT, CW_USEDEFAULT, CW_USEDEFAULT, b->host, NULL, app.instance, NULL);
        for (int k = 0; k < COUNT(labels); k++) {
            HWND button = part(b, L"BUTTON", labels[k], BS_PUSHBUTTON | WS_TABSTOP, B_PREV_KEY + k);
            control_tip(tips, b->host, button, hints[k]);
        }
        b->key_list = part(b, L"COMBOBOX", L"", CBS_DROPDOWNLIST | WS_VSCROLL | WS_TABSTOP, B_KEY_LIST);
    }
    b->info = index == P_BROWSER || doc_panel(index)
                  ? part(b, L"EDIT", L"", ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL | WS_VSCROLL, B_INFO)
                  : part(b, L"STATIC", L"", SS_LEFT | SS_NOPREFIX | SS_ENDELLIPSIS, B_INFO);
    b->status =
        part(b, L"STATIC", L"", SS_LEFTNOWORDWRAP | SS_CENTERIMAGE | SS_NOPREFIX | SS_ENDELLIPSIS, B_STATUS);
    b->use = part(b, L"BUTTON", L"Open", BS_PUSHBUTTON | WS_TABSTOP, B_USE);
    if (index == P_ESTIMATE) {

        part(b, L"BUTTON", L"All floors", BS_RADIOBUTTON | BS_PUSHLIKE | WS_TABSTOP | WS_GROUP, B_PLAN_TOTAL);
        part(b, L"BUTTON", L"This floor", BS_RADIOBUTTON | BS_PUSHLIKE | WS_TABSTOP, B_FLOOR_TOTAL);
    }
    if (index == P_PROPERTIES) {
        b->value = part(b, L"EDIT", L"", WS_TABSTOP | WS_BORDER | ES_AUTOHSCROLL, B_VALUE);
        SendMessageW(b->value, EM_SETLIMITTEXT, 1023, 0);
        b->option = part(b, L"COMBOBOX", L"", CBS_DROPDOWNLIST | WS_VSCROLL | WS_TABSTOP, B_OPTION);
    }
    if (index == P_MATERIALS)
        init_strip(b);
    if (index == P_BROWSER)
        catalog_init(b);

    if (index == P_PALETTE)
        palette_init(b);
    if (index == P_LAYERS)
        b->layer_grid = create_layer_panel(b->host);
    browser_scale(b);
    theme_apply(b->host);
    b->filling = false;
}
HWND browser_control(int index, int id0) {
    if (index < 0 || index >= PANEL_COUNT)
        return NULL;
    Browser *b = browsers + index;
    return id0 ? GetDlgItem(b->host, id0) : b->host;
}
void browser_position(int index, RECT r, bool show) {
    if (index < 0 || index >= PANEL_COUNT)
        return;
    Browser *b = browsers + index;
    b->visible = show;
    bool rescale = show && b->dpi != ui_dpi();
    if (rescale)
        browser_scale(b);
    place_pixels(b->host, r.left, r.top, r.right - r.left, r.bottom - r.top, show);
    if (rescale)
        size_browser(b);
    if (!show)
        free_preview(b);
}
void browser_refresh(int index, bool model) {
    if (index < 0 || index >= PANEL_COUNT)
        return;
    Browser *b = browsers + index;
    if (!b->visible || !b->host || b->filling)
        return;
    uint64_t rev = app.doc.history[app.doc.current].revision;
    int view = view_active();
    bool changed0 = b->revision != rev || b->level != app.level || b->view != view;
    if (index == P_PROJECT || index == P_CAMERAS) {
        unsigned stamp = 0;
        for (const wchar_t *s = app.path; *s; s++)
            stamp = stamp * 31u + *s;
        int page = open_page(), n = view_count();
        changed0 |= b->open_views != n || b->open_page != page || b->file_stamp != stamp;
        b->open_views = n;
        b->open_page = page;
        b->file_stamp = stamp;
    }
    uint64_t selected_keys = 0;
    if (index == P_LAYERS || index == P_PROPERTIES || asset_panel(index))
        for (int j = 0; j < selection_count(); j++) {
            Json *o = selected_at(j);
            selected_keys = json_stamp(selected_keys, get(o, "id"));
            if (!*id(o))
                selected_keys ^= (uintptr_t)o;
        }
    bool selection = !SAME(b->active_item, id(app.sel)) || selected_keys != b->selection_stamp;
    b->selection_stamp = selected_keys;
    bool tools = app.tool != b->tool || app.variant != b->variant;
    if (index == P_PROPERTIES) {
        uint64_t stamp = json_stamp(0, app.tool_options);
        if (app.edit_mode == LAYER_PAINT) {
            stamp ^= LAYER_PAINT;
            for (const unsigned char *c = (const unsigned char *)app.picked_layer; *c; c++)
                stamp = stamp * 31u + *c;
        }
        if (app.tool == PLACE)
            stamp = json_stamp(stamp, get(app.item, "id"));
        if (opening_tool())
            stamp = json_stamp(stamp, get(app.style, "id"));
        if (app.tool == STAIR)
            stamp ^= (uint64_t)(app.stair_kind * 2 + app.stair_down);
        if (app.tool == WIRE)
            stamp ^= (uintptr_t)app.wire_first ^ (uint64_t)app.wire_star;
        if (app.tool == PAINT_TOOL)
            stamp = json_stamp(stamp, get(app.prefs, "materials"));
        tools |= stamp != b->tool_stamp;
        b->tool_stamp = stamp;
    }
    b->revision = rev;
    b->level = app.level;
    b->view = view;
    b->tool = app.tool;
    b->variant = app.variant;
    snprintf(b->active_item, sizeof b->active_item, "%s", id(app.sel));
    if (b->child_list && !*b->query && !model && b->rows && !changed0 && !tools &&
        palette_current() == b->child_family) {
        palette_update(b);
        return;
    }
    if (b->strip) {
        FinishStrip *f = b->strip;
        if (model) {
            clear_swatches(f);
            drop(f->uses);
            f->uses = NULL;
        }
        update_strip(b, model || changed0 || tools);
        if (f->used && (model || changed0)) {
            populate(b);
            return;
        }
        if (model)
            InvalidateRect(b->tree, NULL, FALSE);
    }
    if (!model && !changed0 &&
        !(selection && (index == P_PROPERTIES || index == P_LAYERS || asset_panel(index))) &&
        !(tools && (index == P_PALETTE || index == P_PROPERTIES || index == P_BROWSER)))
        return;
    if (b->layer_grid && !flag(app.prefs, "layersTree")) {
        refresh_layer_panel(b->layer_grid);
        return;
    }
    if (asset_panel(index) && b->rows && catalog_stamp(b) == b->catalog_stamp) {
        if (selection || changed0 || model)
            preview_selection(b);
        else if (b->catalog && tools)
            catalog_buttons(b, ListView_GetItemCount(b->catalog->list));
        return;
    }
    populate(b);
}
void browser_reveal(int index, const char *key) {
    if (index < 0 || index >= PANEL_COUNT)
        return;
    Browser *b = browsers + index;
    if (!b->host)
        return;
    char path[1024];
    snprintf(path, sizeof path, "%s", key ? key : "");
    b->filling = true;
    KillTimer(b->host, 1);
    SetWindowTextW(b->search, L"");
    b->favorites = false;
    if (index == P_WALK)
        b->show_preview = true;
    if (asset_panel(index))
        snprintf(b->filter_path, sizeof b->filter_path, "%s", path);
    if (b->catalog) {
        CatalogPane *c = b->catalog;
        drop(c->terms_list);
        c->terms_list = node(ARRAY);
        c->forced = *path != 0;
        c->results = true;
        b->selected[0] = 0;
        b->filling = false;
        if (!c->items)
            populate(b);
        else
            catalog_navigate(b);
        catalog_save_expansion(b);
        return;
    }
    snprintf(b->selected, sizeof b->selected, "%s", path);
    b->filling = false;
    populate(b);
    if (*path) {
        Json *r = find_id(b->rows, path);
        if (r) {
            HTREEITEM h = handle_of(b, r);
            TreeView_Expand(b->tree, h, TVE_EXPAND);
            TreeView_EnsureVisible(b->tree, h);
        }
    }
}
bool browser_input(MSG *m) {
    if (!m->hwnd || m->message != WM_KEYDOWN)
        return false;
    for (int i = 0; i < PANEL_COUNT; i++) {
        Browser *b = browsers + i;
        if (!b->host || !b->visible || !IsChild(b->host, m->hwnd))
            continue;
        bool ctrl = GetKeyState(VK_CONTROL) < 0, shift = GetKeyState(VK_SHIFT) < 0;
        if (view_shortcut((int)m->wParam, ctrl, shift, GetKeyState(VK_MENU) < 0))
            return true;
        if (b->value && (m->hwnd == b->value || m->hwnd == b->option)) {
            if (m->hwnd == b->option && ComboBox_GetDroppedState(b->option)) {
                TranslateMessage(m);
                DispatchMessageW(m);
                return true;
            }
            if (m->wParam == VK_ESCAPE) {
                property_load(b, property_item(b, current_row(b)));
                SetFocus(b->tree);
                return true;
            }
            if (m->wParam == VK_RETURN) {
                property_apply(b);
                return true;
            }
            if (m->hwnd == b->value && ctrl && m->wParam == 'A') {
                SendMessageW(m->hwnd, EM_SETSEL, 0, -1);
                return true;
            }
        }
        if (b->layer_grid && layer_panel_key(b->layer_grid, m))
            return true;
        if (i == P_HISTORY && m->hwnd == b->tree && (m->wParam == VK_UP || m->wParam == VK_DOWN)) {
            dispatch_browser(m->wParam == VK_UP ? UNDO : REDO);
            return true;
        }
        if (b->catalog && catalog_key(b, m, ctrl, shift))
            return true;
        if (b->child_list && m->hwnd == b->child_list && (m->wParam == VK_RETURN || m->wParam == VK_SPACE)) {
            if (!(m->lParam & (1L << 30)))
                palette_activate(b, ListView_GetNextItem(m->hwnd, -1, LVNI_FOCUSED), ctrl || shift);
            return true;
        }
        if (m->wParam == VK_ESCAPE) {
            if (m->hwnd == b->search && GetWindowTextLengthW(b->search))
                SetWindowTextW(b->search, L"");
            else
                SetFocus(workspace_active() ? workspace_active() : app.view == PLAN_VIEW ? app.canvas : app.gl);
            return true;
        }
        if (m->wParam == VK_RETURN && m->hwnd == b->search) {
            KillTimer(b->host, 1);
            if (asset_panel(i) && GetWindowTextLengthW(b->search) < MAX_QUERY - 3 && !shift) {
                SendMessageW(b->search, EM_SETSEL, (WPARAM)-1, -1);
                SendMessageW(b->search, EM_REPLACESEL, TRUE, (LPARAM)L"; ");
            } else
                SetFocus(b->child_list && !GetWindowTextLengthW(b->search) ? b->child_list : b->tree);
            populate(b);
            return true;
        }
        if (m->wParam == VK_TAB && !ctrl) {
            SetFocus(GetNextDlgTabItem(b->host, m->hwnd, shift));
            return true;
        }
        if (m->wParam == VK_F5) {
            populate(b);
            return true;
        }
        if (ctrl && m->wParam == 'F') {
            SetFocus(b->search);
            SendMessageW(b->search, EM_SETSEL, 0, -1);
            return true;
        }
        if (ctrl && m->wParam == 'S') {
            dispatch_browser(shift ? SAVE_AS : SAVE_PLAN);
            return true;
        }
        if (m->hwnd == b->tree && m->wParam == VK_RETURN) {
            activate(b, row_of(b, TreeView_GetSelection(b->tree)));
            return true;
        }
        if (m->hwnd == b->tree && !ctrl && !shift && (i == P_PROJECT || i == P_CAMERAS) &&
            (m->wParam == VK_F2 || m->wParam == VK_DELETE)) {
            project_action(b, current_row(b), m->wParam == VK_F2 ? PB_RENAME : PB_DELETE);
            return true;
        }
        if (m->hwnd == b->search && ctrl && m->wParam == 'A') {
            SendMessageW(b->search, EM_SETSEL, 0, -1);
            return true;
        }
        TranslateMessage(m);
        DispatchMessageW(m);
        return true;
    }
    return false;
}
void browser_dispose(void) {
    for (int i = 0; i < PANEL_COUNT; i++) {
        Browser *b = browsers + i;
        b->filling = true;
        free_preview(b);
        if (b->host) {
            KillTimer(b->host, 1);
            DestroyWindow(b->host);
        }
        drop(b->rows);
        drop(b->fields);
        if (b->catalog)
            catalog_dispose(b);
        for (int j = 0; j < 2; j++)
            if (b->pictures.images[j])
                ImageList_Destroy(b->pictures.images[j]);
        if (b->child_icons)
            ImageList_Destroy(b->child_icons);
        if (b->strip) {
            drop(b->strip->uses);
            ImageList_Destroy(b->strip->icons);
            free(b->strip);
        }
        free(b->handles);
        *b = (Browser){0};
    }
}
