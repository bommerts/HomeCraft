#include "desktop.h"

/* The menu definitions and toolbar buttons use the same action IDs. Resolve the five
   view-dependent actions and current shortcuts when a popup actually opens. */
typedef struct {
    HMENU handle;
    Json *definition;
} MenuPane;
static struct {
    HMENU root;
    MenuPane *panes;
    int n;
    HBITMAP *icons;
    int count, px;
} menus;

void escape_menu(wchar_t *out, int size, const wchar_t *name) {
    int j = 0;
    if (size <= 0)
        return;
    for (int i = 0; name[i] && j + 1 < size; i++) {
        if (name[i] == '&') {
            if (j + 2 >= size)
                break;
            out[j++] = '&';
        }
        out[j++] = name[i] == '\t' || name[i] == '\n' || name[i] == '\r' ? L' ' : name[i];
    }
    out[j] = 0;
}
void dispose_menu_icons(void) {
    for (int i = 0; i < menus.count; i++)
        if (menus.icons[i])
            DeleteObject(menus.icons[i]);
    free(menus.icons);
    free(menus.panes);
    memset(&menus, 0, sizeof menus);
}
/* Windows uses its own menu background, independent of the canvas theme. */
static HBITMAP menu_glyph(const char *key) {
    if (!option(app.prefs, "menuShowIcons", true))
        return NULL;
    int index = (int)number(get(app.lib.data, "icons"), key, -1);
    if (index < 0 || index >= menus.count)
        return NULL;
    if (!menus.icons[index]) {
        COLORREF c = GetSysColor(COLOR_MENU);
        menus.icons[index] = action_bitmap(key, menus.px, GetRValue(c) + 2 * GetGValue(c) + GetBValue(c) < 512);
    }
    return menus.icons[index];
}
static void build_menu(HMENU parent, Json *list) {
    EACH (list, i) {
        Json *entry = at(list, i), *items = get(entry, "items");
        if (!entry || entry->kind == NIL) {
            AppendMenuW(parent, MF_SEPARATOR, 0, NULL);
            continue;
        }
        wchar_t label[256];
        wide(label, COUNT(label), text(entry, "label"));
        if (items || get(entry, "source")) {
            HMENU sub = CreatePopupMenu();
            if (!sub || !AppendMenuW(parent, MF_POPUP, (UINT_PTR)sub, label)) {
                if (sub)
                    DestroyMenu(sub);
                continue;
            }
            menus.panes = resize(menus.panes, (size_t)(menus.n + 1) * sizeof(MenuPane));
            menus.panes[menus.n++] = (MenuPane){sub, entry};
            build_menu(sub, items);
        } else {
            int cmd = command_id(id(entry));
            AppendMenuW(parent, MF_STRING | (cmd ? 0 : MF_GRAYED), cmd, label);
        }
    }
}
HMENU main_menu(void) {
    dispose_menu_icons();
    menus.root = CreateMenu();
    menus.px = (int)clamp(ui_metric(SM_CXSMICON), 16, 96);
    int count0 = (int)num(app.lib.data, "iconCount");
    if (count0 > 0 && count0 <= 2048) {
        menus.icons = calloc((size_t)count0, sizeof(HBITMAP));
        if (menus.icons)
            menus.count = count0;
    }
    if (menus.root)
        build_menu(menus.root, get(app.lib.data, "menus"));
    return menus.root;
}
static void recent_plans(HMENU m) {
    Json *files = get(app.prefs, "recentFiles");
    int n = count(files);
    wchar_t *path = n ? file_buffer() : NULL;
    for (int i = 0; i < n && i < CLEAR_RECENT - RECENT_PLAN; i++) {
        wchar_t label[640];
        wide(path, PATH_CHARS, str(at(files, i)));
        size_t len = wcslen(path), skip = len > 300 ? len - 300 : 0;
        int start = swprintf(label, COUNT(label), L"&%d  %ls", (i + 1) % 10, skip ? L"..." : L"");
        escape_menu(label + start, COUNT(label) - start, path + skip);
        AppendMenuW(m, MF_STRING, RECENT_PLAN + i, label);
    }
    free(path);
    if (n) {
        AppendMenuW(m, MF_SEPARATOR, 0, NULL);
        AppendMenuW(m, MF_STRING, CLEAR_RECENT, L"Clear Recent Files");
    } else
        AppendMenuW(m, MF_GRAYED, 0, L"No recent files");
}
static void definition_menu(HMENU m, const char *source) {
    bool wall = SAME(source, "wall-types"), templates = SAME(source, "templates");
    Json *options = templates ? get(app.lib.data, "templates") : get(plan(), wall ? "wallTypes" : "layerSets");
    const char *selected0 = wall ? text(app.sel, "typeId") : text(plan(), "activeLayerSet");
    int base = wall ? WALL_TYPES : templates ? TEMPLATES : LAYER_SETS;
    int end = wall ? LAYER_SETS : templates ? STYLES : RECENT_PLAN;
    for (int i = 0; i < count(options) && base + i < end; i++) {
        Json *item = at(options, i);
        wchar_t name[256], label[512];
        wide(name, COUNT(name), text(item, "name"));
        escape_menu(label, COUNT(label), name);
        UINT mode = !templates && SAME(id(item), selected0) ? MF_CHECKED : MF_STRING;
        if (wall && (!get(app.sel, "thickness") || item_locked(app.sel)))
            mode |= MF_GRAYED;
        AppendMenuW(m, mode, base + i, label);
    }
    if (!count(options))
        AppendMenuW(m, MF_GRAYED, 0, L"No definitions in this plan");
}
static void populate(HMENU m, const char *source) {
    while (GetMenuItemCount(m) > 0)
        if (!DeleteMenu(m, 0, MF_BYPOSITION))
            break;
    if (SAME(source, "toolbars"))
        tools_menu(m);
    else if (SAME(source, "recent"))
        recent_plans(m);
    else if (SAME(source, "units")) {
        const wchar_t *const labels[] = {L"Feet and inches", L"Inches", L"Millimeters", L"Centimeters",
                                         L"Meters"};
        for (int i = 0; i < COUNT(labels); i++) {
            UINT state = i == (int)units(plan()) ? MF_CHECKED : MF_STRING;
            AppendMenuW(m, state, UNITS_MENU + i, labels[i]);
        }
    } else
        definition_menu(m, source);
}
static bool tool_checked(int cmd, Json *action) {
    if (cmd == LAYER_PAINT || cmd == LAYER_PICK || cmd == ZOOM_REGION || cmd == PAN_TOOL)
        return app.edit_mode == cmd;
    if (cmd == SELECT_TOOL && app.edit_mode)
        return false;
    if (cmd == DIM_EXTENSIONS)
        return app.dim_extensions;
    if (cmd >= STYLES && cmd < UNITS_MENU)
        return app.style && app.style == at(get(app.lib.data, "styles"), cmd - STYLES);
    if (cmd >= LIBRARY_ITEM && cmd < LIBRARY_ITEM + 1000)
        return app.tool == PLACE && app.item == at(get(app.lib.data, "items"), cmd - LIBRARY_ITEM);
    if (cmd >= DOCK_FIRST && cmd < DOCK_FIRST + PANEL_COUNT)
        return panel_visible(cmd - DOCK_FIRST);
    if (cmd == TOOLS_PANEL)
        return panel_visible(P_PALETTE);
    return (cmd == app.variant && app.variant) ||
           (is(action, "category", "tool") && !app.variant && cmd == app.tool);
}
static const char *menu_action(Json *entry, int view) {
    const char *name = id(entry);
    if (view == SHEETS && get(entry, "layout"))
        name = text(entry, "layout");
    else if (view == ORBIT_VIEW && get(entry, "camera"))
        name = text(entry, "camera");
    return name;
}
bool menu_help(HMENU menu, int cmd, int view) {
    for (int i = 0; i < menus.n; i++) {
        if (menus.panes[i].handle != menu)
            continue;
        Json *items = get(menus.panes[i].definition, "items");
        EACH (items, j) {
            const char *name = menu_action(at(items, j), view);
            if (!*name || command_id(name) != cmd)
                continue;
            Json *a = find_id(get(app.lib.data, "actions"), name);
            const char *message = *text(a, "hint") ? text(a, "hint") : text(a, "label");
            if (!*message)
                return false;
            wchar_t line[1200];
            wide(line, COUNT(line), message);
            SetWindowTextW(app.status, line);
            return true;
        }
        break;
    }
    return false;
}
static void menu_entry(HMENU m, int position, Json *entry, int view) {
    const char *name = menu_action(entry, view);
    int cmd = command_id(name);
    if (!cmd)
        return;
    Json *action = find_id(get(app.lib.data, "actions"), name);
    const char *key = cmd == EXIT_APP ? "Alt+F4" : hotkey_text(action);
    char caption[512];
    snprintf(caption, sizeof caption, "%s%s%s", text(entry, "label"), *key ? "\t" : "", key);
    wchar_t title[512];
    wide(title, COUNT(title), caption);
    UINT state = GetMenuState(menus.root, cmd, MF_BYCOMMAND);
    if (state == (UINT)-1)
        state = 0;
    state &= MFS_DISABLED | MFS_CHECKED;
    if (cmd == DIM_EXTENSIONS || is(action, "category", "tool") || (cmd >= STYLES && cmd < UNITS_MENU) ||
        (cmd >= LIBRARY_ITEM && cmd < LIBRARY_ITEM + 1000))
        state &= ~MFS_CHECKED;
    if (tool_checked(cmd, action))
        state |= MFS_CHECKED;
    MENUITEMINFOW mi = {sizeof mi};
    mi.fMask = MIIM_ID | MIIM_STRING | MIIM_STATE | MIIM_BITMAP;
    mi.wID = (UINT)cmd;
    mi.fState = state;
    mi.dwTypeData = title;
    mi.hbmpItem = (state & MFS_CHECKED) ? NULL : menu_glyph(name);
    SetMenuItemInfoW(m, position, TRUE, &mi);
}
bool main_menu_popup(HMENU m, int view) {
    Json *pane = NULL;
    for (int i = 0; i < menus.n; i++)
        if (menus.panes[i].handle == m) {
            pane = menus.panes[i].definition;
            break;
        }
    if (!pane)
        return false;
    int px = (int)clamp(ui_metric(SM_CXSMICON), 16, 96);
    if (menus.px != px) {
        // Detach every cached bitmap before releasing it. Other submenus may
        // be holding the same handle until the next time they are opened.
        MENUITEMINFOW clear = {.cbSize = sizeof clear, .fMask = MIIM_BITMAP};
        for (int k = 0; k < menus.n; k++) {
            HMENU popup = menus.panes[k].handle;
            int n = GetMenuItemCount(popup);
            for (int j = 0; j < n; j++)
                SetMenuItemInfoW(popup, j, TRUE, &clear);
        }
        for (int i = 0; i < menus.count; i++) {
            if (menus.icons[i])
                DeleteObject(menus.icons[i]);
            menus.icons[i] = NULL;
        }
        menus.px = px;
    }
    Json *items = get(pane, "items");
    if (get(pane, "source"))
        populate(m, text(pane, "source"));
    else {
        EACH (items, i) {
            Json *entry = at(items, i);
            if (*id(entry))
                menu_entry(m, i, entry, view);
        }
        if (flag(pane, "windows"))
            view_menu(m, count(items));
    }
    return true;
}
