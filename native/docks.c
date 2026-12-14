#include "desktop.h"

// Keep the saved window identifiers and group format of existing preferences.
static const struct {
    const char *id;
    const wchar_t *title, *label;
} panels[PANEL_COUNT] = {{"library-browser", L"Library Browser", L"Library"},
                         {"materials", L"Materials", L"Materials"},
                         {"layers", L"Active Layer Display Options", L"Layers"},
                         {"project-browser", L"Project Browser", L"Project"},
                         {"tool-palette", L"Child Tool Palette", L"Tool Palette"},
                         {"properties", L"Object Properties", L"Properties"},
                         {"action-history", L"Action History", L"History"},
                         {"walkthrough-preview", L"Walkthrough Preview", L"Walkthrough"},
                         {"cameras", L"Cameras", L"Cameras"},
                         {"estimate", L"Estimate", L"Estimate"},
                         {"library", L"Library", L"Catalog"},
                         {"openings-library", L"Doors & Windows", L"Doors && Windows"}};
const char *panel_id(int index) {
    return index >= 0 && index < PANEL_COUNT ? panels[index].id : "";
}
const wchar_t *panel_title(int index) {
    return index >= 0 && index < PANEL_COUNT ? panels[index].title : L"";
}
static int panel_number(const char *key) {
    for (int i = 0; i < PANEL_COUNT; i++)
        if (SAME(key, panels[i].id))
            return i;
    return -1;
}
static const char *side_name(int side) {
    return side ? "right" : "left";
}
static Json *dock_at(Json *layout, int side) {
    return get(get(layout, "docks"), side_name(side));
}
static Json *groups_at(Json *layout, int side) {
    return get(dock_at(layout, side), "groups");
}
static int locate(Json *a, const char *key) {
    EACH (a, i)
        if (SAME(str(at(a, i)), key))
            return i;
    return -1;
}
static int active_panel(Json *group) {
    Json *ids = get(group, "ids");
    int active = panel_number(text(group, "active"));
    if (active >= 0 && locate(ids, panel_id(active)) >= 0)
        return active;
    EACH (ids, i) {
        int p = panel_number(str(at(ids, i)));
        if (p >= 0)
            return p;
    }
    return -1;
}
static Json *new_group(Json *groups, int index) {
    Json *group = push(groups, node(OBJECT));
    put(group, "ids", node(ARRAY));
    setnum(group, "size", 1);
    if (index >= 0 && index < count(groups) - 1) {
        memmove(groups->child + index + 1, groups->child + index,
                (size_t)(count(groups) - index - 1) * sizeof(Json *));
        groups->child[index] = group;
    }
    return group;
}
DockPos dock_find(Json *layout, const char *key) {
    for (int s = 0; s < 2; s++) {
        Json *groups = groups_at(layout, s);
        EACH (groups, i) {
            int j = locate(get(at(groups, i), "ids"), key);
            if (j >= 0)
                return (DockPos){s, i, j};
        }
    }
    return (DockPos){-1, -1, -1};
}
bool dock_visible(Json *layout, int index) {
    DockPos at0 = dock_find(layout, panel_id(index));
    return at0.side >= 0 && !flag(dock_at(layout, at0.side), "collapsed") &&
           active_panel(at(groups_at(layout, at0.side), at0.group)) == index;
}
void dock_width(Json *layout, int side, int width) {
    setnum(dock_at(layout, side), "width", clamp(width, 170, 640));
}
static void remember_key(Json *layout, const char *key) {
    Json *known = get(layout, "known");
    if (locate(known, key) < 0)
        push(known, string_value(key));
}
static void add_panel(Json *layout, int side, int group, const char *key, int target, bool activate) {
    Json *groups = groups_at(layout, side);
    Json *g = at(groups, group);
    if (target == DOCK_END || !g)
        g = new_group(groups, -1);
    else if (target != DOCK_TAB)
        g = new_group(groups, group + (target == DOCK_BELOW));
    push(get(g, "ids"), string_value(key));
    if (activate || !*text(g, "active"))
        setstr(g, "active", key);
    if (activate)
        setbool(dock_at(layout, side), "collapsed", false);
    unset(get(layout, "last"), key);
    remember_key(layout, key);
}
static void remove_panel(Json *layout, DockPos pos, bool closest) {
    Json *groups = groups_at(layout, pos.side), *g = at(groups, pos.group), *ids = get(g, "ids");
    bool active = is(g, "active", str(at(ids, pos.index)));
    remove_at(ids, pos.index);
    if (!count(ids))
        remove_at(groups, pos.group);
    else if (active)
        setstr(g, "active", str(at(ids, closest ? (int)fmin(pos.index, count(ids) - 1) : 0)));
}
bool dock_show(Json *layout, int index, bool show) {
    const char *key = panel_id(index);
    if (!*key || !get(layout, "docks"))
        return false;
    DockPos pos = dock_find(layout, key);
    if (!show) {
        if (pos.side < 0)
            return false;
        remove_panel(layout, pos, true);
        Json *last = put(get(layout, "last"), key, node(OBJECT));
        setstr(last, "dock", side_name(pos.side));
        setnum(last, "group", pos.group);
    } else if (pos.side < 0) {
        Json *last = get(get(layout, "last"), key);
        int side = last ? is(last, "dock", "right") : index != P_PALETTE;
        int g = (int)fmin(num(last, "group"), count(groups_at(layout, side)) - 1);
        add_panel(layout, side, g, key, DOCK_TAB, true);
    } else {
        Json *g = at(groups_at(layout, pos.side), pos.group);
        setstr(g, "active", key);
        setbool(dock_at(layout, pos.side), "collapsed", false);
    }
    return true;
}
bool dock_move(Json *layout, int index, int side, int group, int target) {
    const char *key = panel_id(index);
    if (!*key || side < 0 || side > 1 || target < DOCK_TAB || target > DOCK_END || !groups_at(layout, side))
        return false;
    DockPos pos = dock_find(layout, key);
    if (pos.side >= 0) {
        bool only = count(get(at(groups_at(layout, pos.side), pos.group), "ids")) == 1;
        if (pos.side == side && pos.group == group && target != DOCK_END && (target == DOCK_TAB || only))
            return false;
        remove_panel(layout, pos, false);
        if (only && pos.side == side && pos.group < group)
            group--;
    }
    add_panel(layout, side, group, key, target, true);
    return true;
}
static bool valid_key(const char *key) {
    return *key && strlen(key) <= 80;
}
Json *dock_layout(Json *raw) {
    if (num(raw, "v") != 1 || !get(raw, "docks") || get(raw, "docks")->kind != OBJECT)
        raw = NULL;
    Json *out = node(OBJECT), *docks = put(out, "docks", node(OBJECT)), *known = put(out, "known", node(ARRAY)),
         *last = put(out, "last", node(OBJECT));
    setnum(out, "v", 1);
    Json *prior = get(raw, "known");
    if (prior && prior->kind == ARRAY)
        EACH (prior, i) {
            const char *key = str(at(prior, i));
            if (valid_key(key) && count(known) < 64)
                remember_key(out, key);
        }
    for (int s = 0; s < 2; s++) {
        Json *d = dock_at(raw, s), *copy0 = put(docks, side_name(s), node(OBJECT));
        dock_width(out, s, (int)round(clamp(number(d, "width", s ? 300 : 220), 170, 640)));
        setbool(copy0, "collapsed", flag(d, "collapsed"));
        Json *groups = put(copy0, "groups", node(ARRAY)), *source = get(d, "groups");
        if (!source || source->kind != ARRAY)
            continue;
        int total = 0;
        EACH (source, i) {
            Json *g = at(source, i), *ids = get(g, "ids"), *dst = NULL;
            if (!ids || ids->kind != ARRAY)
                continue;
            EACH (ids, j) {
                const char *key = str(at(ids, j));
                if (!valid_key(key) || total >= 48 || dock_find(out, key).side >= 0)
                    continue;
                if (!dst)
                    dst = new_group(groups, -1);
                push(get(dst, "ids"), string_value(key));
                total++;
            }
            if (dst) {
                double size = num(g, "size");
                if (size > .05 && size < 20)
                    setnum(dst, "size", size);
                Json *a = get(dst, "ids");
                const char *choice = text(g, "active");
                setstr(dst, "active", locate(a, choice) >= 0 ? choice : str(at(a, 0)));
            }
        }
    }
    Json *previous = get(raw, "last");
    if (previous && previous->kind == OBJECT)
        EACH (previous, i) {
            Json *v0 = at(previous, i);
            if (!valid_key(v0->key) || count(last) >= 64 ||
                (!is(v0, "dock", "left") && !is(v0, "dock", "right")) || !get(v0, "group") ||
                get(v0, "group")->kind != NUMBER)
                continue;
            Json *dest = put(last, v0->key, node(OBJECT));
            setstr(dest, "dock", text(v0, "dock"));
            setnum(dest, "group", floor(clamp(num(v0, "group"), 0, 64)));
        }
    int defaults[] = {P_PALETTE, P_BROWSER, P_PROJECT};
    for (int i = 0; i < COUNT(defaults); i++) {
        int p = defaults[i];
        const char *key = panel_id(p);
        if (locate(known, key) < 0 && dock_find(out, key).side < 0)
            add_panel(out, p != P_PALETTE, 0, key, DOCK_TAB, false);
    }
    for (int p = 0; p < PANEL_COUNT; p++)
        remember_key(out, panel_id(p));
    return out;
}

typedef struct {
    HWND host, title, tabs, hide, close, split, tips, buttons[PANEL_COUNT];
    RECT area;
    int side, group, active, ids[PANEL_COUNT], n;
    bool rail;
} Frame;
typedef struct {
    Json *layout;
    uint64_t stamp;
    Frame frames[PANEL_COUNT];
    HWND edges[2], hot;
    RECT bounds;
    bool arranging, ready, shown[PANEL_COUNT];
    int count;
    int dragging, mode, subject;
    POINT start;
    double weights[2];
    int initial;
    RECT drop;
    int dst_side, dst_group, dst_kind;
} DockUI;
static DockUI dock;
enum { DRAG_TITLE = 1, DRAG_WIDTH, DRAG_HEIGHT };
static HWND control(HWND parent, LPCWSTR cls, LPCWSTR label, DWORD style, int id0) {
    HWND h = CreateWindowExW(0, cls, label, WS_CHILD | WS_CLIPSIBLINGS | style, 0, 0, 1, 1, parent,
                             (HMENU)(INT_PTR)id0, app.instance, NULL);
    if (h)
        SendMessageW(h, WM_SETFONT, (WPARAM)app.font, 0);
    return h;
}
static void position(HWND h, int x, int y, int w, int height, bool visible0) {
    if (!h)
        return;
    if (visible0)
        MoveWindow(h, x, y, (int)fmax(w, 1), (int)fmax(height, 1), TRUE);
    ShowWindow(h, visible0 ? SW_SHOWNA : SW_HIDE);
}
static void apply_change(bool remember) {
    if (!dock.ready)
        return;
    app.side = true;
    setbool(app.prefs, "showSidebar", true);
    if (remember) {
        Json *saved = put(app.prefs, "sideWindows", copy(dock.layout));
        dock.stamp = json_stamp(0, saved);
        SetTimer(app.main, 8, 300, NULL);
    }
    arrange_windows();
    if (remember)
        update_ui();
}
bool panel_visible(int index) {
    return dock.ready && app.side && dock_visible(dock.layout, index);
}
void panel(int index) {
    if (!dock.ready || !dock_show(dock.layout, index, true))
        return;
    apply_change(true);
    browser_refresh(index, true);
}
void panel_reveal(int index, const char *folder) {
    panel(index);
    if (panel_visible(index))
        browser_reveal(index, folder);
}
void panel_close(int index) {
    if (dock.ready && dock_show(dock.layout, index, false))
        apply_change(true);
}
void panel_width(int index, int width) {
    if (!panel_visible(index))
        return;
    DockPos pos = dock_find(dock.layout, panel_id(index));
    if (pos.side >= 0 && width != num(dock_at(dock.layout, pos.side), "width")) {
        dock_width(dock.layout, pos.side, width);
        apply_change(true);
    }
}
static void restore_panels(void) {
    drop(dock.layout);
    dock.layout = dock_layout(NULL);
    if (is(app.prefs, "toolbarMode", "dropdown"))
        dock_show(dock.layout, P_PALETTE, false);
    apply_change(true);
}
bool dock_command(int cmd) {
    int index = cmd - DOCK_FIRST;
    if (cmd == TOOLS_PANEL)
        index = P_PALETTE;
    if (cmd == DOCK_RESTORE) {
        restore_panels();
        return true;
    }
    if (index < 0 || index >= PANEL_COUNT)
        return false;
    if (panel_visible(index))
        panel_close(index);
    else
        panel(index);
    return true;
}
void dock_check(HMENU menu) {
    if (!dock.ready || !menu)
        return;
    for (int p = 0; p < PANEL_COUNT; p++)
        CheckMenuItem(menu, DOCK_FIRST + p, MF_BYCOMMAND | (panel_visible(p) ? MF_CHECKED : MF_UNCHECKED));
    CheckMenuItem(menu, TOOLS_PANEL, MF_BYCOMMAND | (panel_visible(P_PALETTE) ? MF_CHECKED : MF_UNCHECKED));
}
void dock_refresh(bool model) {
    if (!dock.ready || dock.arranging || visiting_specs())
        return;
    for (int i = 0; i < PANEL_COUNT; i++)
        if (dock.shown[i])
            browser_refresh(i, model);
}
static void stop_drag(bool commit0);
bool dock_input(MSG *m) {
    if (dock.mode && m->message == WM_KEYDOWN && m->wParam == VK_ESCAPE) {
        stop_drag(false);
        return true;
    }
    return dock.ready && browser_input(m);
}
static void window_menu(Frame *f, int p, POINT screen) {
    HMENU menu = CreatePopupMenu();
    AppendMenuW(menu, MF_STRING | (f->side ? 0 : MF_CHECKED | MF_GRAYED), 1, L"Dock Left");
    AppendMenuW(menu, MF_STRING | (f->side ? MF_CHECKED | MF_GRAYED : 0), 2, L"Dock Right");
    AppendMenuW(menu, MF_STRING | (f->rail ? MF_CHECKED : 0), 3, L"Auto Hide");
    AppendMenuW(menu, MF_SEPARATOR, 0, NULL);
    if (f->n > 1) {
        AppendMenuW(menu, MF_STRING, 6, L"Split Above");
        AppendMenuW(menu, MF_STRING, 7, L"Split Below");
    }
    if (count(groups_at(dock.layout, f->side)) > 1)
        AppendMenuW(menu, MF_STRING, 8, L"Group with Other Tabs");
    AppendMenuW(menu, MF_STRING, 4, L"Close");
    AppendMenuW(menu, MF_SEPARATOR, 0, NULL);
    AppendMenuW(menu, MF_STRING, 5, L"Restore Side Windows");
    int cmd = native_popup(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, screen.x, screen.y, app.main);
    DestroyMenu(menu);
    if (!cmd)
        return;
    if (cmd < 3)
        dock_move(dock.layout, p, cmd - 1, -1, DOCK_END);
    else if (cmd == 3)
        setbool(dock_at(dock.layout, f->side), "collapsed", !f->rail);
    else if (cmd == 4)
        dock_show(dock.layout, p, false);
    else if (cmd == 5) {
        restore_panels();
        return;
    } else if (cmd == 8)
        dock_move(dock.layout, p, f->side, f->group == 0 ? 1 : 0, DOCK_TAB);
    else
        dock_move(dock.layout, p, f->side, f->group, cmd == 6 ? DOCK_ABOVE : DOCK_BELOW);
    apply_change(true);
}
static void drop_border(void) {
    if (!IsRectEmpty(&dock.drop) && IsWindowVisible(app.main)) {
        HDC dc = GetDCEx(app.main, NULL, DCX_CACHE | DCX_PARENTCLIP);
        if (dc) {
            DrawFocusRect(dc, &dock.drop);
            ReleaseDC(app.main, dc);
        }
    }
}
static void drag_target(POINT pt) {
    drop_border();
    SetRectEmpty(&dock.drop);
    dock.dst_side = -1;
    if (!PtInRect(&dock.bounds, pt))
        return;
    for (int i = 0; i < dock.count; i++) {
        Frame *f = dock.frames + i;
        if (!PtInRect(&f->area, pt))
            continue;
        dock.dst_side = f->side;
        dock.dst_group = f->group;
        dock.drop = f->area;
        int height = f->area.bottom - f->area.top;
        if (pt.y < f->area.top + height / 4) {
            dock.dst_kind = DOCK_ABOVE;
            dock.drop.bottom -= height / 2;
        } else if (pt.y > f->area.bottom - height / 4) {
            dock.dst_kind = DOCK_BELOW;
            dock.drop.top += height / 2;
        } else
            dock.dst_kind = DOCK_TAB;
        break;
    }
    if (dock.dst_side < 0 && (pt.x <= dock.bounds.left + ui_px(48) || pt.x >= dock.bounds.right - ui_px(48))) {
        dock.dst_side = pt.x <= (dock.bounds.left + dock.bounds.right) / 2 ? 0 : 1;
        dock.dst_group = -1;
        dock.dst_kind = DOCK_END;
        dock.drop = dock.bounds;
        if (!dock.dst_side)
            dock.drop.right = dock.drop.left + ui_px(170);
        else
            dock.drop.left = dock.drop.right - ui_px(170);
    }
    drop_border();
}
static void start_drag(HWND h, int mode, int index, POINT pt) {
    if (dock.mode || index < 0)
        return;
    dock.mode = mode;
    dock.dragging = 0;
    dock.start = pt;
    dock.subject = index;
    dock.dst_side = -1;
    if (mode == DRAG_WIDTH)
        dock.initial = (int)num(dock_at(dock.layout, index), "width");
    if (mode == DRAG_HEIGHT) {
        Frame *a = dock.frames + index, *b = a + 1;
        Json *groups = groups_at(dock.layout, a->side);
        dock.initial = a->area.bottom - a->area.top;
        dock.weights[0] = num(at(groups, a->group), "size");
        dock.weights[1] = num(at(groups, b->group), "size");
    }
    SetCapture(h);
}
static void move_drag(POINT pt) {
    int dx = pt.x - dock.start.x, dy = pt.y - dock.start.y;
    if (dock.mode == DRAG_TITLE) {
        if (!dock.dragging && abs(dx) + abs(dy) < ui_px(6))
            return;
        dock.dragging = 1;
        drag_target(pt);
        SetCursor(LoadCursorW(NULL, dock.dst_side < 0 ? IDC_NO : IDC_SIZEALL));
    } else if (dock.mode == DRAG_WIDTH) {
        dock_width(dock.layout, dock.subject, dock.initial + ui_units(dock.subject ? -dx : dx));
        apply_change(false);
    } else if (dock.mode == DRAG_HEIGHT) {
        Frame *a = dock.frames + dock.subject, *b = a + 1;
        int h = b->area.bottom - a->area.top - ui_px(5);
        if (h < ui_px(80))
            return;
        double share = clamp(dock.initial + dy, fmin(ui_px(80), h * .3), h - fmin(ui_px(80), h * .3)) / h;
        double total = dock.weights[0] + dock.weights[1];
        Json *groups = groups_at(dock.layout, a->side);
        setnum(at(groups, a->group), "size", clamp(total * share, .051, 19.99));
        setnum(at(groups, b->group), "size", clamp(total * (1 - share), .051, 19.99));
        apply_change(false);
    }
}
static void stop_drag(bool commit0) {
    int mode = dock.mode;
    if (!mode)
        return;
    if (mode == DRAG_TITLE) {
        drop_border();
        SetRectEmpty(&dock.drop);
        if (commit0 && dock.dragging && dock.dst_side >= 0)
            dock_move(dock.layout, dock.subject, dock.dst_side, dock.dst_group, dock.dst_kind);
        else if (commit0 && !dock.dragging)
            dock_show(dock.layout, dock.subject, true);
        else
            commit0 = false;
    } else if (!commit0) {
        if (mode == DRAG_WIDTH)
            dock_width(dock.layout, dock.subject, dock.initial);
        else {
            Frame *a = dock.frames + dock.subject, *b = a + 1;
            Json *groups = groups_at(dock.layout, a->side);
            setnum(at(groups, a->group), "size", dock.weights[0]);
            setnum(at(groups, b->group), "size", dock.weights[1]);
        }
        apply_change(false);
    }
    dock.mode = 0;
    dock.dragging = 0;
    if (GetCapture())
        ReleaseCapture();
    if (commit0)
        apply_change(true);
}
static bool handle_drag(HWND h, UINT msg, POINT pt) {
    if (!dock.mode)
        return false;
    if (msg == WM_CAPTURECHANGED || msg == WM_CANCELMODE) {
        stop_drag(false);
        return true;
    }
    if (h != GetCapture())
        return false;
    if (msg == WM_MOUSEMOVE) {
        move_drag(pt);
        return true;
    }
    if (msg == WM_LBUTTONUP) {
        stop_drag(true);
        return true;
    }
    return false;
}
static LRESULT CALLBACK sash_proc(HWND h, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR sid, DWORD_PTR ref) {
    bool width = sid == 1;
    POINT pt = {GET_X_LPARAM(lp), GET_Y_LPARAM(lp)};
    if (msg == WM_LBUTTONDOWN || msg == WM_MOUSEMOVE) {
        MapWindowPoints(h, app.main, &pt, 1);
        if (msg == WM_LBUTTONDOWN) {
            start_drag(h, width ? DRAG_WIDTH : DRAG_HEIGHT, (int)ref, pt);
            return 0;
        }
    }
    if (handle_drag(h, msg, pt))
        return 0;
    return sash_default(h, msg, wp, lp, width);
}
static int tab_hit(Frame *f, HWND h, POINT pt) {
    if (h != f->tabs)
        return f->active;
    TCHITTESTINFO hit = {.pt = pt};
    int i = TabCtrl_HitTest(h, &hit);
    return i >= 0 && i < f->n ? f->ids[i] : -1;
}
static LRESULT CALLBACK dock_drag(HWND h, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR sid, DWORD_PTR ref) {
    (void)sid;
    Frame *f = (Frame *)ref;
    POINT pt = {GET_X_LPARAM(lp), GET_Y_LPARAM(lp)};
    int p = f->active;
    if (msg == WM_CONTEXTMENU) {
        if (pt.x == -1 && pt.y == -1)
            GetCursorPos(&pt);
        else {
            POINT local = pt;
            ScreenToClient(h, &local);
            p = tab_hit(f, h, local);
        }
        if (p >= 0)
            window_menu(f, p, pt);
        return 0;
    }
    if (msg == WM_LBUTTONDOWN || msg == WM_MBUTTONDOWN || msg == WM_MOUSEMOVE) {
        p = tab_hit(f, h, pt);
        MapWindowPoints(h, app.main, &pt, 1);
        if (msg == WM_MBUTTONDOWN && p >= 0) {
            panel_close(p);
            return 0;
        }
        if (msg == WM_LBUTTONDOWN && p >= 0) {
            start_drag(h, DRAG_TITLE, p, pt);
            return 0;
        }
    }
    if (handle_drag(h, msg, pt))
        return 0;
    return DefSubclassProc(h, msg, wp, lp);
}

enum { RAIL_TAB = 20 };
static HFONT label_font(int side) {
    LOGFONTW font = {0};
    GetObjectW(app.font, sizeof font, &font);
    font.lfEscapement = font.lfOrientation = side ? -900 : 900;
    font.lfHeight = -ui_px(12);
    return CreateFontIndirectW(&font);
}
static void draw_rail(Frame *f, int p, const DRAWITEMSTRUCT *d) {
    RECT r = d->rcItem;
    HDC dc = d->hDC;
    int saved = SaveDC(dc);
    SetDCBrushColor(dc, ui_palette.border);
    FillRect(dc, &r, (HBRUSH)GetStockObject(DC_BRUSH));
    InflateRect(&r, -ui_px(1), -ui_px(1));
    SetDCBrushColor(dc, d->itemState & ODS_SELECTED ? ui_palette.pressed
                        : d->hwndItem == dock.hot   ? ui_palette.hover
                                                    : ui_palette.inactive);
    FillRect(dc, &r, (HBRUSH)GetStockObject(DC_BRUSH));
    if (d->itemState & ODS_FOCUS)
        DrawFocusRect(dc, &r);
    int height = r.bottom - r.top;
    if (height >= ui_px(16)) {
        char key[80];
        snprintf(key, sizeof key, "window.side.%s", panel_id(p));
        int y = height < ui_px(32) ? (r.top + r.bottom - ui_px(16)) / 2
                : f->side          ? r.top + ui_px(5)
                                   : r.bottom - ui_px(21);
        draw_action_icon(dc, (r.left + r.right - ui_px(16)) / 2, y, key);
    }
    if (height >= ui_px(40)) {
        HFONT font = label_font(f->side);
        if (font) {
            SelectObject(dc, font);
            SetBkMode(dc, TRANSPARENT);
            SetTextColor(dc, ui_palette.text);
            SetTextAlign(dc, TA_LEFT | TA_TOP);
            const wchar_t *label = panel_title(p);
            SIZE extent;
            int n = lstrlenW(label);
            GetTextExtentPoint32W(dc, label, n, &extent);
            int x = (r.left + r.right + (f->side ? extent.cy : -extent.cy)) / 2;
            int y = f->side ? r.top + ui_px(25) : r.bottom - ui_px(25);
            ExtTextOutW(dc, x, y, ETO_CLIPPED, &r, label, n, NULL);
            RestoreDC(dc, saved);
            DeleteObject(font);
            return;
        }
    }
    RestoreDC(dc, saved);
}
static LRESULT CALLBACK rail_proc(HWND h, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR sid, DWORD_PTR ref) {
    Frame *f = (Frame *)ref;
    int p = (int)sid;
    if (msg == WM_MOUSEMOVE && dock.hot != h) {
        if (dock.hot)
            InvalidateRect(dock.hot, NULL, FALSE);
        dock.hot = h;
        TRACKMOUSEEVENT track = {sizeof track, TME_LEAVE, h, 0};
        TrackMouseEvent(&track);
        InvalidateRect(h, NULL, FALSE);
    }
    if ((msg == WM_MOUSELEAVE || msg == WM_SHOWWINDOW && !wp || msg == WM_NCDESTROY) && dock.hot == h) {
        dock.hot = NULL;
        InvalidateRect(h, NULL, FALSE);
    }
    if (msg == WM_CONTEXTMENU) {
        POINT pt = {GET_X_LPARAM(lp), GET_Y_LPARAM(lp)};
        if (pt.x == -1 && pt.y == -1) {
            pt = (POINT){0, 0};
            ClientToScreen(h, &pt);
        }
        window_menu(f, p, pt);
        return 0;
    }
    if (msg == WM_MBUTTONDOWN) {
        panel_close(p);
        return 0;
    }
    return DefSubclassProc(h, msg, wp, lp);
}
static void display_rail(Frame *f, int w, int h) {
    bool show[PANEL_COUNT] = {0};
    int top = ui_px(2);
    if (f->rail) {
        for (int i = 0; i < f->n; i++) {
            int p = f->ids[i];
            show[p] = true;
            HWND button = f->buttons[p];
            if (!button) {
                button = f->buttons[p] =
                    control(f->host, L"BUTTON", panel_title(p), BS_OWNERDRAW | WS_TABSTOP, RAIL_TAB + p);
                if (!button)
                    continue;
                SetWindowSubclass(button, rail_proc, p, (DWORD_PTR)f);
                theme_control(button);
                control_tip(f->tips, f->host, button, panel_title(p));
            }
            int span = (int)fmin(ui_px(36 + 7 * lstrlenW(panel_title(p))), (h - top) / (f->n - i));
            position(button, ui_px(1), top, w - ui_px(2), span - ui_px(2), span > ui_px(2));
            top += span;
        }
    }
    for (int i = 0; i < PANEL_COUNT; i++)
        if (f->buttons[i] && !show[i])
            ShowWindow(f->buttons[i], SW_HIDE);
}
static LRESULT CALLBACK dock_host(HWND h, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR sid, DWORD_PTR ref) {
    (void)sid;
    Frame *f = (Frame *)ref;
    if (msg == WM_DRAWITEM && wp >= RAIL_TAB && wp < RAIL_TAB + PANEL_COUNT && lp) {
        draw_rail(f, (int)wp - RAIL_TAB, (DRAWITEMSTRUCT *)lp);
        return TRUE;
    }
    if (msg == WM_COMMAND && !dock.arranging) {
        int p = LOWORD(wp) - RAIL_TAB;
        if (f->rail && p >= 0 && p < PANEL_COUNT && (HWND)lp == f->buttons[p] && HIWORD(wp) == BN_CLICKED) {
            panel(p);
            return 0;
        }
        if ((HWND)lp == f->close) {
            panel_close(f->active);
            return 0;
        }
        if ((HWND)lp == f->hide) {
            setbool(dock_at(dock.layout, f->side), "collapsed", !f->rail);
            apply_change(true);
            return 0;
        }
    }
    if (msg == WM_NOTIFY && !dock.arranging) {
        NMHDR *n = (NMHDR *)lp;
        if (n->hwndFrom == f->tabs && n->code == TCN_SELCHANGE) {
            int index = TabCtrl_GetCurSel(f->tabs);
            if (index >= 0 && index < f->n)
                panel(f->ids[index]);
            return 0;
        }
    }
    return DefSubclassProc(h, msg, wp, lp);
}
static void make_frame(int index) {
    Frame *f = dock.frames + index;
    if (f->host)
        return;
    f->host = control(app.main, L"STATIC", L"", WS_CLIPCHILDREN | SS_NOTIFY, 0);
    SetWindowSubclass(f->host, dock_host, 1, (DWORD_PTR)f);
    f->title = control(f->host, L"STATIC", L"",
                       SS_CENTERIMAGE | SS_NOTIFY | SS_ENDELLIPSIS | SS_LEFTNOWORDWRAP | SS_NOPREFIX, 1);
    f->tabs = control(f->host, WC_TABCONTROLW, L"", TCS_SINGLELINE | TCS_FOCUSNEVER, 2);
    SendMessageW(f->tabs, TCM_SETPADDING, 0, MAKELPARAM(5, 3));
    SetWindowSubclass(f->title, dock_drag, 1, (DWORD_PTR)f);
    SetWindowSubclass(f->tabs, dock_drag, 1, (DWORD_PTR)f);
    f->close = control(f->host, L"BUTTON", L"\x00d7", BS_PUSHBUTTON, 3);
    f->hide = control(f->host, L"BUTTON", L"", BS_PUSHBUTTON, 4);
    f->tips = CreateWindowExW(0, TOOLTIPS_CLASSW, NULL, WS_POPUP | TTS_ALWAYSTIP, CW_USEDEFAULT, CW_USEDEFAULT,
                              CW_USEDEFAULT, CW_USEDEFAULT, f->host, NULL, app.instance, NULL);
    control_tip(f->tips, f->host, f->close, L"Close");
    control_tip(f->tips, f->host, f->hide, L"Auto Hide (collapse to the edge)");
    f->split = control(app.main, L"STATIC", L"", SS_NOTIFY, 0);
    SetWindowSubclass(f->split, sash_proc, 2, (DWORD_PTR)index);
    theme_apply(f->host);
}

static void layout_tabs(Frame *f, Json *g) {
    Json *ids = get(g, "ids");
    int n = 0, active = 0, prev = TabCtrl_GetItemCount(f->tabs);
    EACH (ids, i) {
        int p = panel_number(str(at(ids, i)));
        if (p < 0)
            continue;
        if (p == f->active)
            active = n;
        if (n >= prev || f->ids[n] != p) {
            TCITEMW item = {.mask = TCIF_TEXT, .pszText = (wchar_t *)panels[p].label};
            SendMessageW(f->tabs, n >= prev ? TCM_INSERTITEMW : TCM_SETITEMW, n, (LPARAM)&item);
        }
        f->ids[n++] = p;
    }
    while (prev > n)
        TabCtrl_DeleteItem(f->tabs, --prev);
    f->n = n;
    if (TabCtrl_GetCurSel(f->tabs) != active)
        TabCtrl_SetCurSel(f->tabs, active);
}
static void layout_frame(int index, Json *group, int side, int g, RECT r, bool rail, bool divider) {
    make_frame(index);
    Frame *f = dock.frames + index;
    f->area = r;
    f->active = active_panel(group);
    f->side = side;
    f->group = g;
    f->rail = rail;
    layout_tabs(f, group);
    int w = r.right - r.left, h = r.bottom - r.top;
    int top = rail ? ui_px(25) : (int)fmin(h, f->n > 1 ? ui_px(53) : ui_px(26));
    SetWindowTextW(f->title, panel_title(f->active));
    SetWindowTextW(f->hide, side ? L"\x203a" : L"\x2039");
    position(f->title, ui_px(5), 0, w - ui_px(59), ui_px(25), !rail);
    position(f->close, w - ui_px(25), ui_px(1), ui_px(23), ui_px(23), !rail);
    position(f->hide, w - ui_px(50), ui_px(1), ui_px(23), ui_px(23), !rail);
    display_rail(f, w, h);
    position(f->tabs, ui_px(1), ui_px(26), w - ui_px(2), ui_px(27), !rail && f->n > 1);
    position(f->host, r.left, r.top, w, rail ? h : top, true);
    position(f->split, r.left, r.bottom, w, ui_px(5), !rail && divider);
    if (!rail && w > 0 && h > top) {
        r.top += top;
        int p = f->active;
        browser_init(p, app.main);
        browser_position(p, r, true);
        if (!dock.shown[p])
            browser_refresh(p, true);
        dock.shown[p] = true;
    }
}
static int dock_sections(Json *groups, int indexes[PANEL_COUNT], double *weight) {
    int n = 0;
    *weight = 0;
    EACH (groups, i) {
        Json *g = at(groups, i);
        if (active_panel(g) < 0)
            continue;
        indexes[n++] = i;
        *weight += num(g, "size");
    }
    return n;
}
static void read_layout(void) {
    Json *saved = get(app.prefs, "sideWindows");
    uint64_t stamp = json_stamp(0, saved);
    if (dock.layout && stamp == dock.stamp)
        return;
    dock.stamp = stamp;
    drop(dock.layout);
    dock.layout = dock_layout(saved);
    if (is(app.prefs, "toolbarMode", "dropdown"))
        dock_show(dock.layout, P_PALETTE, false);
}
RECT dock_arrange(RECT area) {
    if (!dock.ready || dock.arranging)
        return area;
    dock.arranging = true;
    read_layout();
    dock.bounds = area;
    int n[2] = {0}, groups[2][PANEL_COUNT], widths[2] = {0}, height = (int)fmax(1, area.bottom - area.top);
    double weight[2] = {0};
    bool rail[2] = {false}, visible0[PANEL_COUNT] = {false};
    if (app.side) {
        for (int i = 0; i < 2; i++) {
            Json *d = dock_at(dock.layout, i);
            n[i] = dock_sections(get(d, "groups"), groups[i], &weight[i]);
            rail[i] = flag(d, "collapsed");
            widths[i] = n[i] ? ui_px(rail[i] ? 26 : 5 + (int)num(d, "width")) : 0;
        }
        // Keep the drawing area accessible even on small monitors. Temporary
        // narrowing leaves the requested widths intact for larger windows.
        int space = (int)fmax(0, area.right - area.left - ui_px(175));
        if (widths[0] + widths[1] > space) {
            for (int i = 0; i < 2; i++)
                if (widths[i] && !rail[i])
                    widths[i] = (int)fmin(widths[i], fmax(ui_px(175), space - widths[1 - i]));
            for (int i = 0; i < 2 && widths[0] + widths[1] > space; i++)
                if (widths[i]) {
                    rail[i] = true;
                    widths[i] = ui_px(26);
                }
            for (int i = 0; i < 2 && widths[0] + widths[1] > space; i++)
                widths[i] = 0;
        }
    }
    dock.count = 0;
    for (int i = 0; i < 2; i++) {
        int w = widths[i], x = i ? area.right - w : area.left;
        int edge = w && !rail[i] ? ui_px(5) : 0;
        position(dock.edges[i], i ? x : x + w - edge, area.top, edge, height, edge > 0);
        if (!w)
            continue;
        int left = x + (i ? edge : 0), right = left + w - edge, top = area.top;
        if (rail[i]) {
            weight[i] = 0;
            for (int j = 0; j < n[i]; j++)
                weight[i] += count(get(at(groups_at(dock.layout, i), groups[i][j]), "ids"));
        }
        int gap = rail[i] ? 0 : ui_px(5);
        int min_height = (int)fmin(ui_px(120), fmax(0, (height - (n[i] - 1) * gap) / n[i]));
        int available = (int)fmax(0, height - (n[i] - 1) * gap);
        double remaining = weight[i];
        for (int j = 0; j < n[i]; j++) {
            int k = groups[i][j];
            Json *group = at(groups_at(dock.layout, i), k);
            double share = rail[i] ? count(get(group, "ids")) : num(group, "size");
            int h = j + 1 == n[i] ? available
                                  : (int)clamp(round(available * share / remaining), min_height,
                                               available - min_height * (n[i] - j - 1));
            layout_frame(dock.count++, group, i, k, (RECT){left, top, right, top + h}, rail[i], j + 1 < n[i]);
            int p = active_panel(group);
            visible0[p] = !rail[i] && h > (dock.frames[dock.count - 1].n > 1 ? 53 : 26);
            available -= h;
            top += h + gap;
            remaining -= share;
        }
    }
    for (int i = dock.count; i < PANEL_COUNT; i++) {
        Frame *f = dock.frames + i;
        if (f->host)
            ShowWindow(f->host, SW_HIDE);
        if (f->split)
            ShowWindow(f->split, SW_HIDE);
    }
    for (int p = 0; p < PANEL_COUNT; p++) {
        if (!visible0[p] && dock.shown[p])
            browser_position(p, (RECT){0}, false);
        dock.shown[p] = visible0[p];
    }
    area.left += widths[0];
    area.right -= widths[1];
    dock.arranging = false;
    return area;
}
void dock_dispose(void) {
    if (!dock.ready)
        return;
    stop_drag(false);
    KillTimer(app.main, 8);
    dock.ready = false;
    browser_dispose();
    for (int i = 0; i < PANEL_COUNT; i++) {
        if (dock.frames[i].host)
            DestroyWindow(dock.frames[i].host);
        if (dock.frames[i].split)
            DestroyWindow(dock.frames[i].split);
    }
    for (int i = 0; i < 2; i++)
        if (dock.edges[i])
            DestroyWindow(dock.edges[i]);
    drop(dock.layout);
    memset(&dock, 0, sizeof dock);
}
void dock_init(void) {
    dock_dispose();
    read_layout();
    for (int i = 0; i < 2; i++) {
        dock.edges[i] = control(app.main, L"STATIC", L"", SS_NOTIFY, 0);
        SetWindowSubclass(dock.edges[i], sash_proc, 1, (DWORD_PTR)i);
    }
    dock.ready = true;
}
