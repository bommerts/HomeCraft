#include "desktop.h"
#include <wctype.h>
#include <wchar.h>

#define MAX_SECTIONS 48
#define MAX_BUTTONS 160
#define TOOLBAR_BASE 8700
#define LABEL_LIMIT 512

static const char *search_name(Json *a) {
    return *text(a, "search") ? text(a, "search") : *text(a, "toolbar") ? text(a, "toolbar") : text(a, "label");
}
static bool substring(const wchar_t *line, const wchar_t *word) {
    return *line && FindStringOrdinal(FIND_FROMSTART, line, -1, word, -1, TRUE) >= 0;
}
static bool word_char(wchar_t c) {
    return (c >= L'0' && c <= L'9') || (c >= L'A' && c <= L'Z') || (c >= L'a' && c <= L'z') || c == L'\xb0';
}
static bool word_prefix(const wchar_t *line, const wchar_t *word) {
    size_t n = wcslen(word);
    for (const wchar_t *s = line; *s;) {
        while (*s && !word_char(*s))
            s++;
        const wchar_t *first = s;
        while (word_char(*s))
            s++;
        if ((size_t)(s - first) >= n && !_wcsnicmp(first, word, n))
            return true;
    }
    return false;
}
typedef struct {
    Json *action;
    int score, sequence;
    wchar_t name[LABEL_LIMIT];
} Match;
static int rank_tool(Json *a, wchar_t *name, const wchar_t *query, wchar_t **words, int n) {
    if (!*text(a, "search"))
        return 0;
    wide(name, LABEL_LIMIT, search_name(a));
    int score = 0;
    if (!_wcsicmp(name, query))
        score = 100;
    else if (!_wcsnicmp(name, query, wcslen(query)))
        score = 80;
    else {
        bool prefix = true;
        for (int j = 0; j < n; j++)
            if (!word_prefix(name, words[j])) {
                prefix = false;
                break;
            }
        if (prefix)
            score = 60;
        else if (substring(name, query))
            score = 40;
        else {
            wchar_t path[512], hint[1536];
            wide(path, COUNT(path), text(a, "path"));
            wide(hint, COUNT(hint), text(a, "hint"));
            for (int j = 0; j < n; j++)
                if (!substring(name, words[j]) && !substring(path, words[j]) && !substring(hint, words[j]))
                    return 0;
            score = 20;
        }
    }
    if (is(a, "category", "tool"))
        score += 2;
    if (flag(a, "family") && strstr(text(a, "path"), "\xe2\x80\xba"))
        score++;
    return score;
}
static int compare_matches(const void *a, const void *b) {
    const Match *x = a, *y = b;
    if (x->score != y->score)
        return y->score - x->score;
    int len = (int)wcslen(x->name) - (int)wcslen(y->name);
    int order = len ? len : _wcsicmp(x->name, y->name);
    return order ? order : x->sequence - y->sequence;
}
static bool search_space(wchar_t c) {
    return iswspace(c) || c == 0xa0 || c == 0x1680 || (c >= 0x2000 && c <= 0x200a) || c == 0x2028 ||
           c == 0x2029 || c == 0x202f || c == 0x205f || c == 0x3000 || c == 0xfeff;
}
int tool_matches(const wchar_t *query, Json **out, int limit) {
    if (!query || !out || limit <= 0)
        return 0;
    while (search_space(*query))
        query++;
    size_t len = wcslen(query);
    while (len && search_space(query[len - 1]))
        len--;
    if (!len || len >= 256)
        return 0;
    wchar_t line[256], tokens[256], *words[128], *context = NULL;
    wmemcpy(line, query, len);
    line[len] = 0;
    wcscpy(tokens, line);
    for (size_t i = 0; i < len; i++)
        if (search_space(tokens[i]))
            tokens[i] = L' ';
    int n = 0;
    for (wchar_t *w = wcstok_s(tokens, L" \r\n\t", &context); w && n < COUNT(words);
         w = wcstok_s(NULL, L" \r\n\t", &context))
        words[n++] = w;
    if (!n)
        return 0;
    Json *actions = get(app.lib.data, "actions");
    Match *ranked = resize(NULL, sizeof *ranked * (size_t)(count(actions) + 1));
    int matches = 0;
    EACH (actions, i) {
        Json *a = at(actions, i);
        Match *m = ranked + matches;
        m->action = a;
        m->sequence = i;
        m->score = rank_tool(a, m->name, line, words, n);
        if (m->score > 0 && command_id(id(a)))
            matches++;
    }
    qsort(ranked, (size_t)matches, sizeof *ranked, compare_matches);
    int used = 0;
    for (int i = 0; i < matches && used < limit; i++) {
        bool seen = false;
        for (int j = 0; j < used; j++)
            if (!_stricmp(search_name(out[j]), search_name(ranked[i].action))) {
                seen = true;
                break;
            }
        if (!seen)
            out[used++] = ranked[i].action;
    }
    free(ranked);
    return used;
}
static Json *toolbars(void) {
    return get(app.lib.data, "toolbars");
}
static Json *toolbar_base(const char *config, const char *view) {
    char key[64];
    snprintf(key, sizeof key, "%s-%s", config, view);
    return get(get(toolbars(), "layouts"), key);
}
static Json *section_of(Json *base, const char *key) {
    EACH (base, i) {
        Json *tb = find_id(at(base, i), key);
        if (tb)
            return tb;
    }
    return NULL;
}
static bool includes_name(Json *a, const char *key) {
    EACH (a, i)
        if (SAME(str(at(a, i)), key))
            return true;
    return false;
}
static Json *ordered_row(Json *rows, int index) {
    while (count(rows) <= index)
        push(rows, node(ARRAY));
    return at(rows, index);
}
static void append_bar(Json *rows, int i, Json *used, Json *entry) {
    const char *key = id(entry);
    if (!*key || get(used, key))
        return;
    setbool(used, key, true);
    push(ordered_row(rows, i), string_value(key));
}
Json *toolbar_order(const char *config, const char *view, Json *prefs) {
    char key[64];
    snprintf(key, sizeof key, "%s|%s", config, view);
    Json *base = toolbar_base(config, view), *saved = get(get(prefs, "toolbarArrangement"), key);
    Json *rows = node(ARRAY), *used = node(OBJECT);
    if (saved && saved->kind == ARRAY && count(saved) <= MAX_SECTIONS) {
        EACH (saved, i) {
            Json *row = at(saved, i);
            if (!row || row->kind != ARRAY)
                continue;
            EACH (row, j)
                append_bar(rows, i, used, section_of(base, str(at(row, j))));
        }
    }
    EACH (base, i) {
        Json *row = at(base, i);
        EACH (row, j)
            append_bar(rows, i, used, at(row, j));
    }
    Json *result = node(ARRAY);
    EACH (rows, i) {
        Json *row = at(rows, i);
        if (!count(row))
            continue;
        Json *out = push(result, node(ARRAY));
        for (int right = 0; right < 2; right++)
            EACH (row, j) {
                Json *entry = section_of(base, str(at(row, j)));
                if ((int)flag(entry, "right") == right)
                    push(out, string_value(id(entry)));
            }
    }
    drop(used);
    drop(rows);
    return result;
}

typedef struct {
    HWND bar, field;
    int code, cmd, index;
    Json *family;
    const char *key, *control;
    wchar_t label[LABEL_LIMIT];
} ToolButton;
typedef struct {
    HWND h;
    Json *spec;
    int first, count;
} ToolGroup;
typedef struct {
    ToolGroup groups[MAX_SECTIONS];
    ToolButton buttons[MAX_BUTTONS];
    int n, ng, width, height, px, holding;
    HWND parent, rebar, search;
    Json *results[TOOL_MATCH_LIMIT];
    int nr, highlight;
    uint64_t stamp;
    bool busy, editing, pressed, dark, dropdown;
    HIMAGELIST icons;
    wchar_t query[256];
} Toolbars;
static Toolbars bars;
static const char *config_id(void) {
    const char *value = text(app.prefs, "toolbarConfig");
    return SAME(value, "terrain") || SAME(value, "extended") ? value : "default";
}
static const char *view_id(void) {
    if (workspace_active())
        return workspace_active() == workspace_find(SHEETS) ? "layout" : "materials-list";
    return app.view == PLAN_VIEW ? "plan" : "3d";
}
static void arrangement_key(char key[64]) {
    snprintf(key, 64, "%s|%s", config_id(), view_id());
}
static int pixel_size(void) {
    return (int)clamp(round(number(app.prefs, "toolbarButtonSize", 20)), 16, 40);
}
static uint64_t toolbar_stamp(void) {
    char key[64];
    arrangement_key(key);
    uint64_t stamp = json_stamp(0, get(app.prefs, "toolbarsHidden"));
    stamp = json_stamp(stamp, get(get(app.prefs, "toolbarArrangement"), key));
    stamp = json_stamp(stamp, get(app.prefs, "toolbarMode"));
    stamp = json_stamp(stamp, get(app.prefs, "toolbarButtonSize"));
    for (const char *s = key; *s; s++)
        stamp = stamp * 31 + (unsigned char)*s;
    return (stamp * 2 + ui_palette.dark) * 1024 + ui_dpi();
}
static Json *find_family(const char *name) {
    Json *families = get(toolbars(), "families");
    EACH (families, i)
        if (is(at(families, i), "family", name))
            return at(families, i);
    return NULL;
}
static int ui_command(const char *key) {
    if (SAME(key, "interior.library"))
        return DOCK_FIRST + P_BROWSER;
    if (SAME(key, "cameras.panel"))
        return DOCK_FIRST + P_PROJECT;
    return command_id(key);
}
static const char *face(Json *f) {
    Json *a = get(f, "children");
    int active = app.variant ? app.variant : app.tool;
    EACH (a, i) {
        const char *key = str(at(a, i));
        if (active != SELECT_TOOL && active == command_id(key) && active != 0)
            return key;
    }
    const char *last = text(get(app.prefs, "lastChildTools"), text(f, "family"));
    EACH (a, i)
        if (SAME(str(at(a, i)), last))
            return str(at(a, i));
    return str(at(a, 0));
}
static int icon_number(const char *key) {
    return (int)number(get(app.lib.data, "icons"), key, I_IMAGENONE);
}

/* Menus, the child palette and the toolbars can use different sizes.
   Keep their most recent rasterizations on the UI thread only. */
typedef struct {
    BYTE *pixels;
    int px, count;
    bool dark;
    size_t bytes;
} IconSet;
static IconSet icon_sets[4];
static void forget_icons(int first) {
    for (int i = first; i < COUNT(icon_sets); i++) {
        free(icon_sets[i].pixels);
        icon_sets[i] = (IconSet){0};
    }
}
static const BYTE *icon_data(int px, bool dark) {
    int n = (int)num(app.lib.data, "iconCount");
    if (n <= 0 || n > 1024 || px < 8 || px > 96)
        return NULL;
    size_t bytes = (size_t)n * px * px * 4, limit = 24 * 1024 * 1024;
    if (bytes > limit)
        return NULL;
    for (int i = 0; i < COUNT(icon_sets); i++) {
        IconSet s = icon_sets[i];
        if (s.px == px && s.dark == dark && s.count == n) {
            memmove(icon_sets + 1, icon_sets, (size_t)i * sizeof s);
            icon_sets[0] = s;
            return s.pixels;
        }
    }
    size_t available = limit - bytes;
    int keep = 0;
    while (keep < COUNT(icon_sets) - 1 && icon_sets[keep].pixels && icon_sets[keep].bytes <= available) {
        available -= icon_sets[keep].bytes;
        keep++;
    }
    forget_icons(keep);
    BYTE *pixels = malloc(bytes);
    if (!pixels || !paint_icon_sheet(n, px, dark, pixels)) {
        free(pixels);
        return NULL;
    }
    memmove(icon_sets + 1, icon_sets, (size_t)keep * sizeof *icon_sets);
    icon_sets[0] = (IconSet){pixels, px, n, dark, bytes};
    return pixels;
}
static HBITMAP image_surface(int px, void **memory) {
    BITMAPINFO info = {0};
    info.bmiHeader.biSize = sizeof info.bmiHeader;
    info.bmiHeader.biWidth = px;
    info.bmiHeader.biHeight = -px;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;

    return CreateDIBSection(NULL, &info, DIB_RGB_COLORS, memory, NULL, 0);
}
HBITMAP action_bitmap(const char *key, int px, bool dark) {
    int idx = icon_number(key);
    if (idx < 0 || idx >= (int)num(app.lib.data, "iconCount"))
        return NULL;
    const BYTE *all = icon_data(px, dark);
    if (!all)
        return NULL;
    void *bits = NULL;
    HBITMAP img = image_surface(px, &bits);
    size_t stride = (size_t)px * px * 4;
    if (img)
        memcpy(bits, all + (size_t)idx * stride, stride);
    return img;
}
void draw_action_icon(HDC dc, int x, int y, const char *key) {
    int px = (int)fmin(96, ui_px(16));
    HBITMAP bitmap = action_bitmap(key, px, ui_palette.dark);
    HDC src = bitmap ? CreateCompatibleDC(dc) : NULL;
    if (src) {
        HGDIOBJ prev = SelectObject(src, bitmap);
        AlphaBlend(dc, x, y, px, px, src, 0, 0, px, px, (BLENDFUNCTION){AC_SRC_OVER, 0, 255, AC_SRC_ALPHA});
        SelectObject(src, prev);
        DeleteDC(src);
    }
    if (bitmap)
        DeleteObject(bitmap);
}
static HIMAGELIST make_icons(int px, bool dark) {
    const unsigned char *pixels = icon_data(px, dark);
    if (!pixels)
        return NULL;
    int n = (int)num(app.lib.data, "iconCount");
    const size_t stride = (size_t)px * px * 4;
    HIMAGELIST list = ImageList_Create(px, px, ILC_COLOR32, n, 8);
    if (!list)
        return NULL;
    void *bits = NULL;
    HBITMAP image = image_surface(px, &bits);
    if (!image || !bits) {
        if (image)
            DeleteObject(image);
        ImageList_Destroy(list);
        return NULL;
    }
    for (int i = 0; i < n; i++) {
        memcpy(bits, pixels, stride);
        if (ImageList_Add(list, image, NULL) != i) {
            ImageList_Destroy(list);
            list = NULL;
            break;
        }
        pixels += stride;
    }
    DeleteObject(image);
    return list;
}

static const int sizes[] = {16, 20, 24, 28, 32, 40};
Json *toolbar_sizes(void) {
    Json *items = node(ARRAY);
    for (int i = 0; i < COUNT(sizes); i++) {
        char value[16], label[32];
        snprintf(value, sizeof value, "%d", sizes[i]);
        snprintf(label, sizeof label, "%d px", sizes[i]);
        setstr(list_row(items, label, NULL), "id", value);
    }
    return items;
}
static void append_setting(HMENU m, int code, const wchar_t *label, bool active) {
    AppendMenuW(m, MF_STRING | (active ? MF_CHECKED : 0), code, label);
}
static Json *section_at(int index) {
    Json *base = toolbar_base(config_id(), view_id());
    EACH (base, i) {
        Json *row = at(base, i);
        if (index < count(row))
            return at(row, index);
        index -= count(row);
    }
    return NULL;
}
void tools_menu(HMENU m) {
    while (GetMenuItemCount(m) > 0)
        DeleteMenu(m, 0, MF_BYPOSITION);
    Json *configs = get(toolbars(), "configs"), *hidden = get(app.prefs, "toolbarsHidden");
    wchar_t label[256];
    EACH (configs, i) {
        Json *c = at(configs, i);
        wide(label, COUNT(label), text(c, "label"));
        append_setting(m, BAR_CONFIG + i, label, SAME(id(c), config_id()));
    }
    AppendMenuW(m, MF_SEPARATOR, 0, NULL);
    bool dropdown = is(app.prefs, "toolbarMode", "dropdown");
    append_setting(m, BAR_PALETTE, L"Child Tool Palette", !dropdown);
    append_setting(m, BAR_DROPDOWN, L"Drop Down", dropdown);
    HMENU size = CreatePopupMenu();
    for (int i = 0; i < COUNT(sizes); i++) {
        swprintf(label, COUNT(label), L"%d px", sizes[i]);
        append_setting(size, BAR_SIZE + i, label, sizes[i] == pixel_size());
    }
    AppendMenuW(m, MF_POPUP, (UINT_PTR)size, L"Button Size");
    AppendMenuW(m, MF_SEPARATOR, 0, NULL);
    for (int i = 0; i < MAX_SECTIONS; i++) {
        Json *tb = section_at(i);
        if (!tb)
            break;
        wide(label, COUNT(label), text(tb, "label"));
        append_setting(m, BAR_TOGGLE + i, label, !includes_name(hidden, id(tb)));
    }
    AppendMenuW(m, MF_SEPARATOR, 0, NULL);
    char key[64];
    arrangement_key(key);
    bool arranged = count(get(get(app.prefs, "toolbarArrangement"), key)) > 0;
    AppendMenuW(m, MF_STRING | (arranged ? 0 : MF_GRAYED), BAR_RESET, L"Reset Toolbar Positions");
}
static void changed_bars(void) {
    SetTimer(app.main, 8, 300, NULL);
    PostMessageW(app.main, BAR_REARRANGE, 0, 0);
}
static void save_positions(void) {
    if (!bars.rebar || bars.busy)
        return;
    Json *rows = node(ARRAY), *row = NULL;
    int top = -1;
    for (int i = 0; i < bars.ng; i++) {
        REBARBANDINFOW band = {.cbSize = sizeof band, .fMask = RBBIM_ID};
        if (!SendMessageW(bars.rebar, RB_GETBANDINFOW, i, (LPARAM)&band) || band.wID >= MAX_SECTIONS)
            continue;
        RECT r = {0};
        if (!SendMessageW(bars.rebar, RB_GETRECT, i, (LPARAM)&r))
            continue;
        if (!row || r.top != top) {
            row = push(rows, node(ARRAY));
            top = r.top;
        }
        push(row, string_value(id(bars.groups[band.wID].spec)));
    }
    if (count(rows)) {
        // Hidden sections have no rebar band. Keep their place in the saved layout.
        Json *old = toolbar_order(config_id(), view_id(), app.prefs);
        Json *hidden = get(app.prefs, "toolbarsHidden");
        EACH (old, i) {
            Json *previous = at(old, i);
            EACH (previous, j) {
                Json *key0 = at(previous, j);
                if (!includes_name(hidden, str(key0)))
                    continue;
                Json *line = ordered_row(rows, i);
                int k = min(j, count(line));
                Json *name = push(line, copy(key0));
                memmove(line->child + k + 1, line->child + k,
                        (size_t)(count(line) - k - 1) * sizeof *line->child);
                line->child[k] = name;
            }
        }
        drop(old);
        char key[64];
        arrangement_key(key);
        put(ensure(app.prefs, "toolbarArrangement", OBJECT), key, rows);
        changed_bars();
    } else
        drop(rows);
}
static void toggle_bar(Json *spec) {
    if (!spec)
        return;
    Json *a = ensure(app.prefs, "toolbarsHidden", ARRAY);
    if (!a)
        return;
    if (includes_name(a, id(spec))) {
        for (int i = count(a) - 1; i >= 0; i--)
            if (SAME(str(at(a, i)), id(spec)))
                remove_at(a, i);
    } else {
        if (count(a) >= 128)
            remove_at(a, 0);
        push(a, string_value(id(spec)));
    }
}
static void run_toolbar(int cmd) {
    if (cmd)
        PostMessageW(app.main, WM_COMMAND, cmd, 0);
}
static bool enabled(int cmd) {
    if (!cmd)
        return false;
    UINT state = GetMenuState(GetMenu(app.main), cmd, MF_BYCOMMAND);
    if (state != (UINT)-1 && (state & (MF_GRAYED | MF_DISABLED)))
        return false;
    return true;
}
static bool checked(int cmd) {
    if (cmd == LAYER_PAINT || cmd == LAYER_PICK || cmd == ZOOM_REGION || cmd == PAN_TOOL)
        return app.edit_mode == cmd;
    if (cmd == SELECT_TOOL && app.edit_mode)
        return false;
    if (cmd == DIM_EXTENSIONS)
        return app.dim_extensions;
    if (cmd >= DOCK_FIRST && cmd < DOCK_FIRST + PANEL_COUNT)
        return panel_visible(cmd - DOCK_FIRST);
    if (cmd == app.variant && app.variant)
        return true;
    if (cmd >= SELECT_TOOL && cmd < END_TOOLS)
        return !app.variant && cmd == app.tool;
    UINT state = GetMenuState(GetMenu(app.main), cmd, MF_BYCOMMAND);
    return state != (UINT)-1 && (state & MF_CHECKED);
}
void toolbar_defaults(Json *f, const char *child) {
    if (!child)
        child = face(f);
    if (is(f, "family", "family.stairs") && app.tool == STAIR && (app.stair_kind == 1 || app.stair_kind == 2)) {
        run_toolbar(NEW_SHAPED_STAIR);
        return;
    }
    const char *key = text(f, "defaults");
    int cmd = command_id(key);
    if (SAME(key, "walls"))
        cmd = WALL_DEFAULTS;
    else if (SAME(key, "stairs"))
        cmd = STAIR_DEFAULTS;
    else if (SAME(key, "doors") || SAME(key, "windows")) {
        opening_defaults_for(command_id(child));
        return;
    } else if (SAME(key, "site") || SAME(key, "site-driveways") || SAME(key, "site-sidewalks")) {
        plan_defaults(SAME(key, "site-driveways")                 ? L"Driveways"
                      : SAME(key, "site-sidewalks")               ? L"Sidewalks"
                      : is(f, "family", "family.terrainModifier") ? L"Terrain modifiers"
                                                                  : L"Terrain");
        return;
    } else if (SAME(key, "foundation"))
        cmd = FOUNDATION_DEFAULTS;
    else if (SAME(key, "moldings"))
        cmd = MOLD_DEFAULTS;
    else if (SAME(key, "text"))
        cmd = NOTE_DEFAULTS;
    else if (SAME(key, "cad-general"))
        cmd = CAD_DEFAULTS;
    else if (is(f, "family", "family.plant"))
        cmd = PLANT_DEFAULTS;
    else if (SAME(key, "Camera Tools") || !strncmp(key, "cameras.", 8))
        cmd = CAM_DEFAULTS;
    else if (SAME(key, "framing"))
        cmd = FRAMING_DEFAULTS;
    else if (SAME(key, "electrical.defaults"))
        cmd = ELECTRICAL_DEFAULTS;
    else if (SAME(key, "annotate.dimDefaults"))
        cmd = DIM_DEFAULTS;
    if (!cmd)
        cmd = DEFAULTS;
    run_toolbar(cmd);
}
static void full_label(const char *key, wchar_t *title, int capacity, bool hotkey) {
    Json *a = find_id(get(app.lib.data, "actions"), key);
    const char *name = *text(a, "toolbar") ? text(a, "toolbar") : search_name(a);
    if (!*name)
        name = SAME(key, "panel.layers") ? "Active Layer Display Options" : action_name(ui_command(key));
    char line[1024];
    const char *binding = hotkey ? hotkey_text(a) : "";
    snprintf(line, sizeof line, "%s%s%s", name, *binding ? "    " : "", binding);
    wide(title, capacity, line);
}
int toolbar_child_info(const char *key, wchar_t label[512], bool hotkey, bool *active) {
    int cmd = ui_command(key);
    if (label)
        full_label(key, label, 512, hotkey);
    if (active)
        *active = checked(cmd);
    return enabled(cmd) ? cmd : 0;
}
static void activate_button(ToolButton *btn, const char *key) {
    int cmd = ui_command(key);
    if (!enabled(cmd))
        return;
    if (btn && btn->family) {
        const char *family = text(btn->family, "family");
        setstr(ensure(app.prefs, "lastChildTools", OBJECT), family, key);
        if (!bars.dropdown)
            panel(P_PALETTE);
        palette_family(btn->family);
        SetTimer(app.main, 8, 300, NULL);
    }
    run_toolbar(cmd);
}
static void setup_bar(HWND h, int px, HIMAGELIST icons) {
    SendMessageW(h, TB_BUTTONSTRUCTSIZE, sizeof(TBBUTTON), 0);
    SendMessageW(h, TB_SETIMAGELIST, 0, (LPARAM)icons);
    SendMessageW(h, TB_SETEXTENDEDSTYLE, 0,
                 TBSTYLE_EX_DRAWDDARROWS | TBSTYLE_EX_MIXEDBUTTONS | TBSTYLE_EX_DOUBLEBUFFER);
    SendMessageW(h, TB_SETBITMAPSIZE, 0, MAKELPARAM(px, px));
    int size = px + ui_px(8);
    SendMessageW(h, TB_SETBUTTONSIZE, 0, MAKELPARAM(size, size));
    SendMessageW(h, TB_SETMAXTEXTROWS, 0, 0);
}

/* The contextual toolbar uses the current image list owned by the main bars. */
static struct {
    HWND bar;
    EditAction entries[EDIT_CAP];
    int count, px, rows, width;
    bool updating;
} editing;
HWND edit_toolbar(void) {
    return editing.bar;
}
static void edit_text(Json *definition0, wchar_t *out, int capacity, bool menu) {
    Json *a = find_id(get(app.lib.data, "actions"), id(definition0));
    const char *key = hotkey_text(a);
    char label[768];
    snprintf(label, sizeof label, "%s%s%s", text(definition0, "label"), *key ? (menu ? "\t" : "    ") : "",
             key);
    wide(out, capacity, label);
}
static HMENU edit_children(EditAction action) {
    HMENU m = CreatePopupMenu();
    Json *kids = get(action.definition, "children");
    EACH (kids, i) {
        wchar_t title[512];
        Json *kid = at(kids, i);
        int cmd = action.cmd == ALIGN_ITEMS ? EDIT_ALIGN + i : command_id(id(kid));
        edit_text(kid, title, COUNT(title), true);
        AppendMenuW(m, MF_STRING, cmd, title);
    }
    return m;
}
void edit_context(HMENU m) {
    EditAction list[EDIT_CAP];
    int n = edit_actions(list, COUNT(list));
    for (int i = 0; i < n; i++) {
        EditAction action = list[i];
        if (i && list[i - 1].band != action.band)
            AppendMenuW(m, MF_SEPARATOR, 0, NULL);
        wchar_t title[512];
        edit_text(action.definition, title, COUNT(title), true);
        UINT flags = MF_STRING | (action.enabled ? 0 : MF_GRAYED) | (action.checked ? MF_CHECKED : 0);
        if (get(action.definition, "children"))
            AppendMenuW(m, flags | MF_POPUP, (UINT_PTR)edit_children(action), title);
        else
            AppendMenuW(m, flags, action.cmd, title);
    }
}
static EditAction *context_button(int code) {
    if (code < EDIT_BASE || code >= EDIT_BASE + editing.count || code >= EDIT_BASE + COUNT(editing.entries))
        return NULL;
    return &editing.entries[code - EDIT_BASE];
}
static bool edit_toolbar_command(int cmd) {
    if (cmd >= EDIT_ALIGN && cmd < EDIT_ALIGN + 8) {
        if (selection_count() > 1) {
            int k = cmd - EDIT_ALIGN;
            snprintf(
                app.action, sizeof app.action, "%s",
                text(at(get(find_id(get(app.lib.data, "editBar"), "edit.align"), "children"), k), "label"));
            changed(align_items(k));
        }
        return true;
    }
    EditAction *entry = context_button(cmd);
    if (!entry)
        return false;
    if (editing.updating || !entry->enabled)
        return true;
    int action = entry->cmd;
    if (get(entry->definition, "children")) {
        RECT rc;
        if (!SendMessageW(editing.bar, TB_GETRECT, cmd, (LPARAM)&rc))
            return true;
        MapWindowPoints(editing.bar, HWND_DESKTOP, (POINT *)&rc, 2);
        HMENU m = edit_children(*entry);
        action = native_popup(m, TPM_BOTTOMALIGN | TPM_RETURNCMD, rc.left, rc.top, app.main);
        DestroyMenu(m);
    }
    if (action) {
        if (app.drag)
            cancel_drag();
        SetFocus(app.view == PLAN_VIEW ? app.canvas : app.gl);
        run_toolbar(action);
    }
    return true;
}
static bool edit_notify(NMHDR *n) {
    if (!editing.bar || editing.updating || n->hwndFrom != editing.bar)
        return false;
    if (n->code == TBN_DROPDOWN)
        return edit_toolbar_command(((NMTOOLBARW *)n)->iItem);
    if (n->code == TBN_GETINFOTIPW) {
        NMTBGETINFOTIPW *tip = (NMTBGETINFOTIPW *)n;
        EditAction *entry = context_button(tip->iItem);
        if (entry && tip->cchTextMax > 0) {
            edit_text(entry->definition, tip->pszText, tip->cchTextMax, false);
            return true;
        }
    }
    if (n->code == TBN_HOTITEMCHANGE) {
        NMTBHOTITEM *hot = (NMTBHOTITEM *)n;
        EditAction *entry = context_button(hot->idNew);
        if (!entry || (hot->dwFlags & HICF_LEAVING))
            status();
        else if (app.status) {
            Json *a = find_id(get(app.lib.data, "actions"), id(entry->definition));
            wchar_t title[512], hint[768], msg[1290];
            edit_text(entry->definition, title, COUNT(title), false);
            wide(hint, COUNT(hint), text(a, "hint"));
            swprintf(msg, COUNT(msg), L"%ls    %ls", title, hint);
            SetWindowTextW(app.status, msg);
        }
        return true;
    }
    return false;
}
static void init_edit_bar(void) {
    editing.bar = CreateWindowExW(0, TOOLBARCLASSNAMEW, L"Edit Toolbar",
                                  WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS | CCS_NODIVIDER | CCS_NORESIZE |
                                      CCS_NOPARENTALIGN | TBSTYLE_TOOLTIPS | TBSTYLE_FLAT | TBSTYLE_LIST,
                                  0, 0, 1, 1, app.main, NULL, app.instance, NULL);
    if (editing.bar)
        setup_bar(editing.bar, ui_px(24), NULL);
}
static void edit_toolbar_reset(void) {
    if (editing.bar)
        DestroyWindow(editing.bar);
    memset(&editing, 0, sizeof editing);
}
static int edit_rows(int width) {
    if (!editing.bar || !editing.px || !option(app.prefs, "showToolbars", true))
        return 0;
    int w = ui_px(4);
    for (int i = 0; i < editing.count; i++) {
        if (i && editing.entries[i - 1].band != editing.entries[i].band)
            w += ui_px(10);
        w += editing.px + ui_px(8) + (get(editing.entries[i].definition, "children") ? ui_px(18) : 0);
    }
    return (int)clamp(ceil((double)w / fmax(1, width)), 1, 4);
}
int edit_arrange(int width, int bottom) {
    if (!editing.bar)
        return 0;
    editing.width = width;
    editing.rows = edit_rows(width);
    int height = 0;
    if (editing.rows > 0) {
        // With no row change TB_SETROWS can report the previous window
        // bounds, including our padding. Size to the actual buttons.
        height = editing.px + ui_px(10);
        int n = (int)SendMessageW(editing.bar, TB_BUTTONCOUNT, 0, 0);
        if (n > 0) {
            RECT bounds = {0}, last = {0};
            SendMessageW(editing.bar, TB_SETROWS, MAKEWPARAM(editing.rows, TRUE), (LPARAM)&bounds);
            if (SendMessageW(editing.bar, TB_GETITEMRECT, n - 1, (LPARAM)&last))
                height = (int)fmax(height, last.bottom + ui_px(2));
        }
        MoveWindow(editing.bar, 0, bottom - height, width, height, TRUE);
    }
    ShowWindow(editing.bar, height ? SW_SHOWNA : SW_HIDE);
    return height;
}
static void edit_refresh(HIMAGELIST icons, int px) {
    if (!editing.bar || editing.updating)
        return;
    editing.updating = true;
    EditAction next[EDIT_CAP];
    int n = edit_actions(next, COUNT(next));
    bool rebuild = n != editing.count || editing.px != px ||
                   icons != (HIMAGELIST)SendMessageW(editing.bar, TB_GETIMAGELIST, 0, 0);
    for (int i = 0; !rebuild && i < n; i++)
        rebuild = editing.entries[i].definition != next[i].definition;
    editing.count = n;
    editing.px = px;
    memcpy(editing.entries, next, sizeof next[0] * (size_t)n);
    HWND bar = editing.bar;
    if (rebuild) {
        int total = (int)SendMessageW(bar, TB_BUTTONCOUNT, 0, 0);
        while (total > 0)
            SendMessageW(bar, TB_DELETEBUTTON, --total, 0);
        setup_bar(bar, px, icons);
    }
    for (int i = 0; i < n; i++) {
        EditAction a = next[i];
        int code = EDIT_BASE + i;
        if (rebuild) {
            if (i && next[i - 1].band != a.band) {
                TBBUTTON sep = {.fsStyle = BTNS_SEP, .iBitmap = ui_px(8)};
                SendMessageW(bar, TB_ADDBUTTONSW, 1, (LPARAM)&sep);
            }
            Json *def = a.definition;
            const char *name = get(def, "icon") ? text(def, "icon") : id(def);
            TBBUTTON b = {.iBitmap = icon_number(name),
                          .idCommand = code,
                          .iString = -1,
                          .fsStyle = (BYTE)(get(def, "children") ? BTNS_WHOLEDROPDOWN : BTNS_BUTTON)};
            SendMessageW(bar, TB_ADDBUTTONSW, 1, (LPARAM)&b);
        }
        SendMessageW(bar, TB_ENABLEBUTTON, code, a.enabled);
        SendMessageW(bar, TB_CHECKBUTTON, code, a.checked);
    }
    editing.updating = false;
    if (editing.width && edit_rows(editing.width) != editing.rows)
        PostMessageW(app.main, BAR_REARRANGE, 0, 0);
}
static ToolButton *from_id(int code) {
    if (code < TOOLBAR_BASE || code >= TOOLBAR_BASE + COUNT(bars.buttons))
        return NULL;
    int i = code - TOOLBAR_BASE;
    return i < bars.n ? bars.buttons + i : NULL;
}
bool tools_command(int cmd) {
    if (edit_toolbar_command(cmd))
        return true;
    ToolButton *b = from_id(cmd);
    if (b) {
        if (b->key && !bars.pressed)
            activate_button(b, b->key);
        return true;
    }
    if (cmd == BAR_RESET) {
        char key[64];
        arrangement_key(key);
        unset(get(app.prefs, "toolbarArrangement"), key);
    } else if (cmd == BAR_PALETTE || cmd == BAR_DROPDOWN) {
        setstr(app.prefs, "toolbarMode", cmd == BAR_PALETTE ? "palette" : "dropdown");
        if (cmd == BAR_PALETTE)
            panel(P_PALETTE);
        else
            panel_close(P_PALETTE);
    } else if (cmd >= BAR_CONFIG && cmd < BAR_CONFIG + count(get(toolbars(), "configs"))) {
        setstr(app.prefs, "toolbarConfig", id(at(get(toolbars(), "configs"), cmd - BAR_CONFIG)));
    } else if (cmd >= BAR_SIZE && cmd < BAR_SIZE + COUNT(sizes)) {
        setnum(app.prefs, "toolbarButtonSize", sizes[cmd - BAR_SIZE]);
    } else if (cmd >= BAR_TOGGLE && cmd < BAR_TOGGLE + MAX_SECTIONS)
        toggle_bar(section_at(cmd - BAR_TOGGLE));
    else
        return false;
    changed_bars();
    return true;
}
static void bar_context(HWND h, POINT pt) {
    if (pt.x == -1 && pt.y == -1)
        GetCursorPos(&pt);
    HMENU m = CreatePopupMenu();
    tools_menu(m);
    int cmd = native_popup(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, pt.x, pt.y, h);
    DestroyMenu(m);
    if (cmd)
        run_toolbar(cmd);
}
static void family_popup(ToolButton *button) {
    if (!button || !button->family)
        return;
    Json *a = get(button->family, "children");
    HMENU m = CreatePopupMenu();
    EACH (a, i) {
        const char *key = str(at(a, i));
        int cmd = ui_command(key);
        wchar_t title[512];
        full_label(key, title, COUNT(title), true);
        AppendMenuW(m, MF_STRING | (enabled(cmd) ? 0 : MF_GRAYED) | (checked(cmd) ? MF_CHECKED : 0), i + 1,
                    title);
    }
    AppendMenuW(m, MF_SEPARATOR, 0, NULL);
    AppendMenuW(m, MF_STRING, 1000, L"Default Settings...");
    RECT r = {0};
    SendMessageW(button->bar, TB_GETRECT, button->code, (LPARAM)&r);
    MapWindowPoints(button->bar, HWND_DESKTOP, (POINT *)&r, 2);
    int pos = native_popup(m, TPM_RETURNCMD | TPM_LEFTALIGN | TPM_TOPALIGN, r.left, r.bottom, app.main);
    DestroyMenu(m);
    if (pos == 1000)
        toolbar_defaults(button->family, button->key);
    else if (pos > 0 && pos <= count(a))
        activate_button(button, str(at(a, pos - 1)));
}
static ToolButton *hit_button(HWND h, POINT pt) {
    int index = (int)SendMessageW(h, TB_HITTEST, 0, (LPARAM)&pt);
    TBBUTTON tb = {0};
    return index >= 0 && SendMessageW(h, TB_GETBUTTON, index, (LPARAM)&tb) ? from_id(tb.idCommand) : NULL;
}
static void show_chevron(NMREBARCHEVRON *rb) {
    if (rb->wID >= (UINT)bars.ng)
        return;
    ToolGroup *g = bars.groups + rb->wID;
    HMENU m = CreatePopupMenu();
    for (int i = 0; i < g->count; i++) {
        ToolButton *btn = bars.buttons + g->first + i;
        if (btn->key)
            AppendMenuW(m, MF_STRING | (enabled(btn->cmd) ? 0 : MF_GRAYED), btn->code, btn->label);
    }
    RECT r = rb->rc;
    MapWindowPoints(bars.rebar, HWND_DESKTOP, (POINT *)&r, 2);
    int cmd = native_popup(m, TPM_RETURNCMD, r.left, r.bottom, app.main);
    DestroyMenu(m);
    ToolButton *btn = from_id(cmd);
    if (btn) {
        if (btn->family)
            family_popup(btn);
        else
            activate_button(btn, btn->key);
    }
}
bool tools_notify(NMHDR *n) {
    if (!bars.rebar || bars.busy || !n)
        return false;
    if (edit_notify(n))
        return true;
    if (n->hwndFrom == bars.rebar) {
        if (n->code == RBN_ENDDRAG) {
            save_positions();
            return true;
        }
        if (n->code == RBN_CHEVRONPUSHED) {
            show_chevron((NMREBARCHEVRON *)n);
            return true;
        }
        if (n->code == RBN_HEIGHTCHANGE) {
            PostMessageW(app.main, BAR_REARRANGE, 0, 0);
            return true;
        }
    }
    if (n->code == TBN_DROPDOWN) {
        ToolButton *btn = from_id(((NMTOOLBARW *)n)->iItem);
        if (btn && btn->family) {
            family_popup(btn);
            return true;
        }
    }
    if (n->code == TBN_GETINFOTIPW) {
        NMTBGETINFOTIPW *tip = (NMTBGETINFOTIPW *)n;
        ToolButton *btn = from_id(tip->iItem);
        if (btn && tip->pszText && tip->cchTextMax > 0) {
            wcsncpy_s(tip->pszText, (size_t)tip->cchTextMax, btn->label, _TRUNCATE);
            return true;
        }
    }
    if (n->code == TBN_HOTITEMCHANGE) {
        NMTBHOTITEM *hot = (NMTBHOTITEM *)n;
        ToolButton *btn = from_id(hot->idNew);
        if ((hot->dwFlags & HICF_LEAVING) || !btn)
            status();
        else if (btn->key) {
            Json *a = find_id(get(app.lib.data, "actions"), btn->key);
            wchar_t hint[1024];
            wide(hint, COUNT(hint), text(a, "hint"));
            if (app.status)
                SetWindowTextW(app.status, *hint ? hint : btn->label);
        }
    }
    return false;
}

static void current_view_focus(void) {
    HWND h = workspace_active();
    SetFocus(h ? h : app.view == PLAN_VIEW ? app.canvas : app.gl);
}
HWND toolbar_control(const char *name) {
    for (int i = 0; i < bars.n; i++) {
        ToolButton *btn = bars.buttons + i;
        if (btn->field && btn->control && SAME(btn->control, name))
            return btn->field;
    }
    return NULL;
}
static bool search_draw(DRAWITEMSTRUCT *item) {
    if (!item || item->CtlType != ODT_COMBOBOX || item->hwndItem != bars.search ||
        (item->itemState & ODS_COMBOBOXEDIT))
        return false;
    HDC dc = item->hDC;
    int depth = SaveDC(dc);
    RECT r = item->rcItem;
    bool active = (item->itemState & ODS_SELECTED) != 0 && bars.nr;
    SetDCBrushColor(dc, active ? ui_palette.pressed : ui_palette.field);
    FillRect(dc, &r, GetStockObject(DC_BRUSH));
    SetBkMode(dc, TRANSPARENT);
    SelectObject(dc, app.font);
    SetTextColor(dc, ui_palette.muted);
    UINT flags = DT_NOPREFIX | DT_END_ELLIPSIS | DT_VCENTER | DT_SINGLELINE;
    r.left += ui_px(6);
    r.right -= ui_px(6);
    if (item->itemID < (UINT)bars.nr) {
        Json *a = bars.results[item->itemID];
        bool available = enabled(ui_command(id(a)));
        int icon = icon_number(id(a));
        if (bars.icons && icon >= 0)
            ImageList_Draw(bars.icons, icon, dc, r.left, (r.top + r.bottom - bars.px) / 2,
                           available ? ILD_TRANSPARENT : ILD_BLEND50);
        r.left += bars.px + ui_px(8);
        wchar_t name[LABEL_LIMIT], path[512], key[96];
        wide(name, COUNT(name), search_name(a));
        wide(path, COUNT(path), text(a, "path"));
        wide(key, COUNT(key), hotkey_text(a));
        if (*key) {
            DrawTextW(dc, key, -1, &r, flags | DT_RIGHT);
            SIZE size;
            if (GetTextExtentPoint32W(dc, key, (int)wcslen(key), &size))
                r.right -= size.cx + ui_px(10);
        }
        if (*path) {
            RECT p = r;
            p.top = r.bottom = (r.top + r.bottom) / 2;
            DrawTextW(dc, path, -1, &p, flags);
        }
        SetTextColor(dc, available ? ui_palette.text : ui_palette.muted);
        DrawTextW(dc, name, -1, &r, flags);
    } else if (!bars.nr && item->itemID == 0)
        DrawTextW(dc, L"No tools found", -1, &r, flags);
    RestoreDC(dc, depth);
    return true;
}
static void restore_search(DWORD range) {
    SetWindowTextW(bars.search, bars.query);
    SendMessageW(bars.search, CB_SETEDITSEL, 0, range);
}
static void highlight_result(int index) {
    if (index < 0 || index >= bars.nr)
        return;
    bars.highlight = index;
    // Select only in the list. Selecting in the combo replaces the typed query.
    COMBOBOXINFO info = {sizeof info};
    if (GetComboBoxInfo(bars.search, &info) && info.hwndList)
        SendMessageW(info.hwndList, LB_SETCURSEL, index, 0);
    Json *a = bars.results[index];
    wchar_t hint[1024];
    wide(hint, COUNT(hint), *text(a, "hint") ? text(a, "hint") : search_name(a));
    if (app.status)
        SetWindowTextW(app.status, hint);
}
static void list_matches(void) {
    if (bars.editing || !bars.search)
        return;
    bars.editing = true;
    HWND h = bars.search;
    GetWindowTextW(h, bars.query, COUNT(bars.query));
    DWORD range = (DWORD)SendMessageW(h, CB_GETEDITSEL, 0, 0);
    bars.nr = tool_matches(bars.query, bars.results, COUNT(bars.results));
    bars.highlight = 0;
    SendMessageW(h, CB_RESETCONTENT, 0, 0);
    for (int i = 0; i < bars.nr; i++) {
        Json *a = bars.results[i];
        char line[1024];
        wchar_t label[1024];
        snprintf(line, sizeof line, "%s      %s     %s", search_name(a), text(a, "path"), hotkey_text(a));
        wide(label, COUNT(label), line);
        SendMessageW(h, CB_ADDSTRING, 0, (LPARAM)label);
    }
    const wchar_t *q = bars.query;
    while (search_space(*q))
        q++;
    if (!bars.nr && *q)
        ComboBox_AddString(h, L"No tools found");
    if (IsWindowVisible(h))
        SendMessageW(h, CB_SHOWDROPDOWN, *q != 0, 0);
    restore_search(range);
    if (bars.nr)
        highlight_result(0);
    else
        status();
    bars.editing = false;
}
static void clear_search(void) {
    bars.editing = true;
    bars.query[0] = 0;
    bars.nr = bars.highlight = 0;
    ComboBox_ShowDropdown(bars.search, FALSE);
    ComboBox_ResetContent(bars.search);
    SetWindowTextW(bars.search, L"");
    bars.editing = false;
    current_view_focus();
    status();
}
static void choose_result(int index) {
    if (index < 0 || index >= bars.nr)
        return;
    Json *a = bars.results[index];
    if (!enabled(ui_command(id(a)))) {
        wchar_t label[512], message[600];
        wide(label, COUNT(label), search_name(a));
        swprintf(message, COUNT(message), L"%ls is not available right now.", label);
        if (app.status)
            SetWindowTextW(app.status, message);
        return;
    }
    clear_search();
    activate_button(NULL, id(a));
}
bool tools_focus_search(void) {
    if (!bars.search || !IsWindowVisible(bars.search))
        return false;
    SetFocus(bars.search);
    ComboBox_SetEditSel(bars.search, 0, -1);
    return true;
}
bool tools_input(MSG *m) {
    if (!bars.rebar || m->message != WM_KEYDOWN || !m->hwnd)
        return false;
    bool ctrl = GetKeyState(VK_CONTROL) < 0, shift = GetKeyState(VK_SHIFT) < 0;
    if (!IsChild(bars.rebar, m->hwnd))
        return false;
    if (view_shortcut((int)m->wParam, ctrl, shift, GetKeyState(VK_MENU) < 0))
        return true;
    bool search = bars.search && (m->hwnd == bars.search || IsChild(bars.search, m->hwnd));
    if (search) {
        if (m->wParam == VK_DOWN || m->wParam == VK_UP) {
            if (bars.nr) {
                if (IsWindowVisible(bars.search) && !ComboBox_GetDroppedState(bars.search))
                    ComboBox_ShowDropdown(bars.search, TRUE);
                int d = m->wParam == VK_DOWN ? 1 : -1;
                highlight_result((bars.highlight + d + bars.nr) % bars.nr);
            }
            return true;
        }
        if (m->wParam == VK_RETURN) {
            choose_result(bars.highlight);
            return true;
        }
        if (m->wParam == VK_ESCAPE) {
            clear_search();
            return true;
        }
        if (ctrl && m->wParam == 'A') {
            ComboBox_SetEditSel(bars.search, 0, -1);
            return true;
        }
    }
    if (m->wParam == VK_TAB) {
        current_view_focus();
        return true;
    }
    TranslateMessage(m);
    DispatchMessageW(m);
    return true;
}
static bool field_action(ToolButton *btn, int notify) {
    if (bars.busy || bars.editing)
        return false;
    if (btn->field == bars.search) {
        if (notify == CBN_EDITCHANGE || (notify == CBN_SETFOCUS && *bars.query))
            list_matches();
        if (notify == CBN_SELENDOK)
            choose_result(ComboBox_GetCurSel(bars.search));
        if (notify == CBN_CLOSEUP && *bars.query) {
            bars.editing = true;
            restore_search(MAKELONG((WORD)wcslen(bars.query), (WORD)wcslen(bars.query)));
            bars.editing = false;
        }
        if (notify == CBN_KILLFOCUS)
            status();
    } else if (notify == CBN_SELENDOK || notify == CBN_SELCHANGE) {
        int index = ComboBox_GetCurSel(btn->field);
        if (index < 0)
            return true;
        if (SAME(btn->control, "floor")) {
            if (index != app.level)
                change_floor(index);
        } else if (SAME(btn->control, "viewTab")) {
            int active = app.tab ? TabCtrl_GetCurSel(app.tab) : -1;
            if (index != active)
                view_select(index);
        } else if (SAME(btn->control, "planView")) {
            Json *view = at(get(plan(), "layerSets"), index);
            if (view && !is(plan(), "activeLayerSet", id(view)))
                run_toolbar(LAYER_SETS + index);
        }
    }
    return true;
}
static void cancel_hold(HWND h) {
    KillTimer(h, 9447);
    bars.holding = 0;
}
static LRESULT CALLBACK toolbar_proc(HWND h, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR sid, DWORD_PTR data) {
    (void)data;
    if (msg == WM_DRAWITEM && search_draw((DRAWITEMSTRUCT *)lp))
        return TRUE;
    if (msg == WM_CONTEXTMENU) {
        bar_context(h, (POINT){GET_X_LPARAM(lp), GET_Y_LPARAM(lp)});
        return 0;
    }
    if (msg == WM_COMMAND) {
        ToolButton *btn = from_id(LOWORD(wp));
        if (btn) {
            if (btn->field)
                field_action(btn, HIWORD(wp));
            else if (!bars.busy)
                tools_command(btn->code);
            return 0;
        }
    }
    if (msg == WM_NOTIFY && tools_notify((NMHDR *)lp))
        return 0;
    if (sid == 2) {
        if (msg == WM_LBUTTONDOWN || msg == WM_LBUTTONDBLCLK) {
            POINT pt = {GET_X_LPARAM(lp), GET_Y_LPARAM(lp)};
            ToolButton *btn = hit_button(h, pt);
            bars.pressed = false;
            cancel_hold(h);
            if (btn && btn->family) {
                if (msg == WM_LBUTTONDBLCLK) {
                    toolbar_defaults(btn->family, btn->key);
                    return 0;
                }
                if (bars.dropdown) {
                    bars.holding = btn->code;
                    SetTimer(h, 9447, 350, NULL);
                    TRACKMOUSEEVENT ev = {sizeof ev, TME_LEAVE, h, 0};
                    TrackMouseEvent(&ev);
                }
            }
        }
        // WM_CANCELMODE releases capture but can leave the old button
        // armed. End the press outside its bounds so mouse-up cannot undo
        // a menu choice or activate a tool after a canceled click.
        if (msg == WM_CANCELMODE && GetCapture() == h && !bars.pressed) {
            bars.pressed = true;
            SendMessageW(h, WM_LBUTTONUP, 0, MAKELPARAM(-1, -1));
            bars.pressed = false;
        }
        if (msg == WM_TIMER && wp == 9447 && bars.holding) {
            ToolButton *btn = from_id(bars.holding);
            cancel_hold(h);
            if (btn && btn->bar == h && GetCapture() == h) {
                SendMessageW(h, WM_CANCELMODE, 0, 0);
                family_popup(btn);
            }
            return 0;
        }
        if ((msg == WM_LBUTTONUP || msg == WM_CAPTURECHANGED || msg == WM_MOUSELEAVE || msg == WM_CANCELMODE) &&
            bars.holding)
            cancel_hold(h);
    }
    return DefSubclassProc(h, msg, wp, lp);
}
static HWND create_combo(ToolButton *btn, int width) {
    bool search = SAME(btn->control, "search");
    DWORD kind =
        search ? CBS_DROPDOWN | CBS_AUTOHSCROLL | CBS_HASSTRINGS | CBS_OWNERDRAWFIXED : CBS_DROPDOWNLIST;
    HWND h = CreateWindowExW(0, L"COMBOBOX", L"",
                             WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_VSCROLL | CBS_NOINTEGRALHEIGHT | kind, 0,
                             0, width, ui_px(310), btn->bar, (HMENU)(INT_PTR)btn->code, app.instance, NULL);
    if (!h)
        return NULL;
    SendMessageW(h, WM_SETFONT, (WPARAM)app.font, TRUE);
    if (search) {
        bars.search = h;
        SendMessageW(h, CB_SETITEMHEIGHT, 0, (int)fmax(ui_px(40), bars.px + ui_px(4)));
        ComboBox_LimitText(h, COUNT(bars.query) - 1);
        SendMessageW(h, CB_SETCUEBANNER, 0, (LPARAM)L"Tool Search");
    }
    SendMessageW(h, CB_SETDROPPEDWIDTH, ui_px(search ? 480 : 300), 0);
    return h;
}
static void update_button(ToolButton *btn) {
    if (btn->field || !btn->key)
        return;
    const char *key = btn->family ? face(btn->family) : btn->key;
    int cmd = ui_command(key);
    bool fresh = cmd != btn->cmd || !SAME(key, btn->key);
    btn->key = key;
    btn->cmd = cmd;
    full_label(key, btn->label, COUNT(btn->label), true);
    BYTE state = (enabled(cmd) ? TBSTATE_ENABLED : 0) | (checked(cmd) ? TBSTATE_CHECKED : 0);
    int old = (int)SendMessageW(btn->bar, TB_GETSTATE, btn->code, 0);
    if ((old & (TBSTATE_CHECKED | TBSTATE_ENABLED)) != state)
        SendMessageW(btn->bar, TB_SETSTATE, btn->code, MAKELPARAM(state, 0));
    if (fresh)
        SendMessageW(btn->bar, TB_CHANGEBITMAP, btn->code, icon_number(key));
}
static void make_button(HWND h, Json *item) {
    if (bars.n >= MAX_BUTTONS)
        return;
    ToolButton *btn = bars.buttons + bars.n;
    bool field = get(item, "control") != NULL;
    Json *family = find_family(text(item, "family"));
    const char *key = field ? NULL : family ? face(family) : str(item);
    if (!field && (!key || !ui_command(key)))
        return;
    *btn = (ToolButton){.bar = h,
                        .code = TOOLBAR_BASE + bars.n,
                        .index = (int)SendMessageW(h, TB_BUTTONCOUNT, 0, 0),
                        .family = family,
                        .key = key,
                        .control = text(item, "control")};
    TBBUTTON button = {0};
    button.idCommand = btn->code;
    button.fsState = TBSTATE_ENABLED;
    if (field) {
        int width = ui_px(SAME(btn->control, "floor") ? 116 : SAME(btn->control, "search") ? 168 : 142);
        button.fsStyle = BTNS_SEP;
        button.iBitmap = width + ui_px(4);
        btn->field = create_combo(btn, width);
    } else {
        btn->cmd = ui_command(key);
        button.iBitmap = icon_number(key);
        full_label(key, btn->label, COUNT(btn->label), true);
        button.fsStyle = family && bars.dropdown ? BTNS_DROPDOWN : BTNS_BUTTON;
        button.iString = (INT_PTR)btn->label;
    }
    bars.n++;
    SendMessageW(h, TB_ADDBUTTONSW, 1, (LPARAM)&button);
}
static void align_fields(ToolGroup *group) {
    for (int i = 0; i < group->count; i++) {
        ToolButton *btn = bars.buttons + group->first + i;
        if (!btn->field)
            continue;
        RECT r;
        if (SendMessageW(btn->bar, TB_GETITEMRECT, btn->index, (LPARAM)&r)) {
            int width = (int)fmax(ui_px(8), r.right - r.left - ui_px(4));
            int offset = (int)fmax(0, (r.bottom - r.top - ui_px(24)) / 2);
            SetWindowPos(btn->field, HWND_TOP, r.left + ui_px(2), r.top + offset, width, ui_px(310),
                         SWP_NOACTIVATE);
        }
    }
}
static void add_section(Json *spec, bool first) {
    if (!spec || bars.ng >= MAX_SECTIONS)
        return;
    HWND h = CreateWindowExW(
        0, TOOLBARCLASSNAMEW, L"",
        WS_CHILD | WS_VISIBLE | WS_CLIPCHILDREN | WS_CLIPSIBLINGS | CCS_NODIVIDER | CCS_NORESIZE |
            CCS_NOPARENTALIGN | TBSTYLE_TOOLTIPS | TBSTYLE_FLAT | TBSTYLE_LIST,
        0, 0, 1, 1, bars.rebar, (HMENU)(INT_PTR)(TOOLBAR_BASE + MAX_BUTTONS + bars.ng), app.instance, NULL);
    if (!h)
        return;
    ToolGroup *g = bars.groups + bars.ng;
    *g = (ToolGroup){.h = h, .spec = spec, .first = bars.n};
    SetWindowSubclass(h, toolbar_proc, 2, 0);
    setup_bar(h, bars.px, bars.icons);
    Json *items = get(spec, "items");
    EACH (items, i)
        make_button(h, at(items, i));
    g->count = bars.n - g->first;
    if (!g->count) {
        DestroyWindow(h);
        return;
    }
    SIZE measured = {0};
    SendMessageW(h, TB_GETMAXSIZE, 0, (LPARAM)&measured);
    int width = (int)fmax(ui_px(24), measured.cx), height = (int)fmax(ui_px(26), measured.cy);
    bool field = false;
    for (int i = 0; i < g->count; i++)
        if (bars.buttons[g->first + i].field)
            field = true;
    REBARBANDINFOW band = {.cbSize = sizeof band,
                           .fMask = RBBIM_CHILD | RBBIM_STYLE | RBBIM_CHILDSIZE | RBBIM_SIZE | RBBIM_IDEALSIZE |
                                    RBBIM_ID | RBBIM_COLORS,
                           .fStyle = RBBS_GRIPPERALWAYS | RBBS_USECHEVRON | (first ? RBBS_BREAK : 0),
                           .hwndChild = h,
                           .cxMinChild = (UINT)(field ? width : fmin(width, 2 * (bars.px + ui_px(8)))),
                           .cyMinChild = height,
                           .cx = width + ui_px(13),
                           .cxIdeal = width,
                           .wID = bars.ng,
                           .clrFore = ui_palette.text,
                           .clrBack = ui_palette.chrome};
    if (!SendMessageW(bars.rebar, RB_INSERTBANDW, (WPARAM)-1, (LPARAM)&band)) {
        for (int i = 0; i < g->count; i++)
            if (bars.buttons[g->first + i].field == bars.search)
                bars.search = NULL;
        bars.n = g->first;
        DestroyWindow(h);
        return;
    }
    bars.ng++;
    align_fields(g);
    theme_control(h);
}

static void update_selector(ToolButton *btn) {
    HWND h = btn->field;
    if (!h || h == bars.search || ComboBox_GetDroppedState(h))
        return;
    bool floor0 = SAME(btn->control, "floor"), views0 = SAME(btn->control, "viewTab");
    Json *items = get(plan(), floor0 ? "levels" : "layerSets");
    int n = views0 && app.tab ? TabCtrl_GetItemCount(app.tab) : views0 ? 0 : count(items);
    int selected0 = views0 && app.tab ? TabCtrl_GetCurSel(app.tab) : floor0 ? app.level : -1;
    if (n > 1000)
        n = 1000;
    int old = ComboBox_GetCount(h);
    while (old > n)
        ComboBox_DeleteString(h, --old);
    for (int i = 0; i < n; i++) {
        wchar_t title[640] = {0}, prior[640] = {0};
        if (views0) {
            TCITEMW item = {.mask = TCIF_TEXT, .pszText = title, .cchTextMax = COUNT(title)};
            SendMessageW(app.tab, TCM_GETITEMW, i, (LPARAM)&item);
        } else {
            Json *o = at(items, i);
            wide(title, COUNT(title) - 8, text(o, "name"));
            if (!floor0) {
                if (is(plan(), "activeLayerSet", id(o)))
                    selected0 = i;
                size_t len = wcslen(title);
                if (len < 4 || _wcsicmp(title + len - 4, L"view"))
                    wcscat(title, L" View");
            }
        }
        if (i < old) {
            int length0 = ComboBox_GetLBTextLen(h, i);
            if (length0 >= 0 && length0 < COUNT(prior))
                ComboBox_GetLBText(h, i, prior);
            if (!wcscmp(title, prior))
                continue;
            ComboBox_DeleteString(h, i);
        }
        ComboBox_InsertString(h, i, title);
    }
    if (selected0 != ComboBox_GetCurSel(h))
        ComboBox_SetCurSel(h, selected0);
    EnableWindow(h, n > 0);
}
static void clear_bands(void) {
    if (bars.rebar) {
        int count0 = (int)SendMessageW(bars.rebar, RB_GETBANDCOUNT, 0, 0);
        while (count0 > 0)
            SendMessageW(bars.rebar, RB_DELETEBAND, --count0, 0);
        for (int i = 0; i < bars.ng; i++)
            DestroyWindow(bars.groups[i].h);
    }
    if (editing.bar)
        SendMessageW(editing.bar, TB_SETIMAGELIST, 0, 0);
    if (bars.icons)
        ImageList_Destroy(bars.icons);
    bars.icons = NULL;
    bars.ng = bars.n = bars.nr = bars.holding = 0;
    bars.search = NULL;
    bars.query[0] = 0;
}
static void build_bands(void) {
    clear_bands();
    bars.px = (int)fmin(96, ui_px(pixel_size()));
    bars.dark = ui_palette.dark;
    bars.dropdown = is(app.prefs, "toolbarMode", "dropdown");
    bars.icons = make_icons(bars.px, bars.dark);
    SendMessageW(bars.rebar, RB_SETBKCOLOR, 0, ui_palette.chrome);
    SendMessageW(bars.rebar, RB_SETTEXTCOLOR, 0, ui_palette.text);
    Json *base = toolbar_base(config_id(), view_id());
    Json *order = toolbar_order(config_id(), view_id(), app.prefs);
    Json *hidden = get(app.prefs, "toolbarsHidden");
    EACH (order, i) {
        Json *row = at(order, i);
        int n = bars.ng;
        EACH (row, j) {
            const char *key = str(at(row, j));
            if (!includes_name(hidden, key))
                add_section(section_of(base, key), bars.ng == n && bars.ng > 0);
        }
    }
    drop(order);
    bars.stamp = toolbar_stamp();
    theme_apply(bars.parent);
}
void tools_init(void) {
    tools_dispose();
    bars.parent =
        CreateWindowExW(WS_EX_CONTROLPARENT, L"STATIC", L"", WS_CHILD | WS_CLIPSIBLINGS | WS_CLIPCHILDREN, 0, 0,
                        1, 1, app.main, NULL, app.instance, NULL);
    if (!bars.parent)
        return;
    SetWindowSubclass(bars.parent, toolbar_proc, 1, 0);
    bars.rebar = CreateWindowExW(0, REBARCLASSNAMEW, L"",
                                 WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS | WS_CLIPCHILDREN | RBS_VARHEIGHT |
                                     RBS_BANDBORDERS | CCS_NOPARENTALIGN | CCS_NORESIZE | CCS_NODIVIDER,
                                 0, 0, 1, 1, bars.parent, NULL, app.instance, NULL);
    if (!bars.rebar)
        return;
    SetWindowSubclass(bars.rebar, toolbar_proc, 1, 0);
    init_edit_bar();
}
void tools_dispose(void) {
    bars.busy = true;
    edit_toolbar_reset();
    clear_bands();
    forget_icons(0);
    if (bars.parent)
        DestroyWindow(bars.parent);
    memset(&bars, 0, sizeof bars);
}
void tools_refresh(void) {
    if (!bars.rebar || bars.busy)
        return;
    if (toolbar_stamp() != bars.stamp) {
        PostMessageW(app.main, BAR_REARRANGE, 0, 0);
        return;
    }
    bars.busy = true;
    for (int i = 0; i < bars.n; i++) {
        ToolButton *btn = bars.buttons + i;
        if (btn->field)
            update_selector(btn);
        else
            update_button(btn);
    }
    edit_refresh(bars.icons, bars.px);
    bars.busy = false;
}
int tools_arrange(int width) {
    if (!bars.rebar || bars.busy)
        return bars.height;
    bars.busy = true;
    bars.width = width = (int)fmax(1, width);
    MoveWindow(bars.parent, 0, 0, width, (int)fmax(1, bars.height), FALSE);
    MoveWindow(bars.rebar, 0, 0, width, (int)fmax(1, bars.height), FALSE);
    if (bars.stamp != toolbar_stamp())
        build_bands();
    /* Asking the rebar to fit a target height can erase the user's row breaks. */
    int h = (int)SendMessageW(bars.rebar, RB_GETBARHEIGHT, 0, 0);
    bars.height = bars.ng && option(app.prefs, "showToolbars", true) ? (int)fmax(ui_px(26), h) + ui_px(2) : 0;
    MoveWindow(bars.parent, 0, 0, width, bars.height, TRUE);
    MoveWindow(bars.rebar, 0, 0, width, bars.height, TRUE);
    ShowWindow(bars.parent, bars.height ? SW_SHOWNA : SW_HIDE);
    for (int i = 0; i < bars.ng; i++)
        align_fields(bars.groups + i);
    bars.busy = false;
    tools_refresh();
    return bars.height;
}
