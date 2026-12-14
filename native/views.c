#include "desktop.h"

// The plan owns slot zero. Visual order is independent of activation order.
static int index_in(const int *order, int n, int slot) {
    for (int i = 0; i < n; i++)
        if (order[i] == slot)
            return i;
    return -1;
}
static void remove_slot(int *order, int n, int pos) {
    memmove(order + pos, order + pos + 1, (size_t)(n - pos - 1) * sizeof *order);
}
bool tab_touch(TabOrder *tabs, int slot) {
    if (slot < 0 || slot >= MAX_OPEN_VIEWS)
        return false;
    int i = index_in(tabs->recent, tabs->n, slot);
    if (i < 0) {
        if (tabs->n == MAX_OPEN_VIEWS)
            return false;
        i = tabs->n;
        tabs->order[tabs->n++] = slot;
    }
    memmove(tabs->recent + 1, tabs->recent, (size_t)i * sizeof(int));
    tabs->recent[0] = slot;
    return true;
}
bool tab_forget(TabOrder *tabs, int slot) {
    if (slot == 0)
        return false;
    int i = index_in(tabs->order, tabs->n, slot), j = index_in(tabs->recent, tabs->n, slot);
    if (i < 0 || j < 0)
        return false;
    remove_slot(tabs->order, tabs->n, i);
    remove_slot(tabs->recent, tabs->n, j);
    tabs->n--;
    return true;
}
int tab_cycle(const TabOrder *tabs, int step) {
    if (!tabs->n)
        return -1;
    int pos = index_in(tabs->order, tabs->n, tabs->recent[0]);
    return tabs->order[pos < 0 ? 0 : (pos + tabs->n + step % tabs->n) % tabs->n];
}
bool tab_reorder(TabOrder *tabs, int slot, int before) {
    int from = index_in(tabs->order, tabs->n, slot);
    if (from < 0 || slot == before)
        return false;
    remove_slot(tabs->order, tabs->n, from);
    int to = index_in(tabs->order, tabs->n - 1, before);
    if (to < 0)
        to = tabs->n - 1;
    memmove(tabs->order + to + 1, tabs->order + to, (size_t)(tabs->n - 1 - to) * sizeof(int));
    tabs->order[to] = slot;
    return true;
}
RECT tile_cell(RECT r, int n, int i, bool horizontal) {
    if (n <= 1 || n > MAX_OPEN_VIEWS || i < 0 || i >= n)
        return r;
    int major = n <= 3 ? n : (n + 1) / 2, minor = (n + major - 1) / major;
    int cols = horizontal ? minor : major, rows = horizontal ? major : minor;
    int col = horizontal ? i % cols : i / rows, row = horizontal ? i / cols : i % rows;
    int x = col + 1, y = row + 1;
    if (i == n - 1) {
        if (horizontal)
            x = cols;
        else
            y = rows;
    }
    int w = r.right - r.left, h = r.bottom - r.top;
    return (RECT){r.left + w * col / cols, r.top + h * row / rows, r.left + w * x / cols, r.top + h * y / rows};
}

typedef struct {
    int kind;
    Json *pose;
    uint64_t saved_stamp;
    wchar_t label[180];
    HWND still, child, editor, head;
    void *data;
    void (*dispose)(void *);
    SIZE minimum;
    int minimum_dpi;
    int wheel[2];
    bool resizing;
    bool moved, walker;
} View;
typedef struct {
    View entries[MAX_OPEN_VIEWS];
    TabOrder tabs;
    int tile, live, drag, width, height, hot, closing, drop;
    bool hot_close, after;
    int placement[MAX_OPEN_VIEWS];
    bool updating, dragging;
    POINT start;
} Windows;
static Windows book;
static const wchar_t *const type_names[] = {L"Floor Plan",      L"Perspective Full Overview",
                                            L"Full Camera",     L"Framing",
                                            L"Front Elevation", L"Side Elevation",
                                            L"Isometric",       L"Floor Overview"};
static bool camera_kind(int kind) {
    return kind > PLAN_VIEW && kind <= FLOOR_VIEW;
}
int view_count(void) {
    return book.tabs.n;
}
int view_active(void) {
    return book.tabs.n ? book.tabs.recent[0] : 0;
}
static int current_index(void) {
    return index_in(book.tabs.order, book.tabs.n, view_active());
}
static int recent_3d(void) {
    for (int i = 0; i < book.tabs.n; i++) {
        int slot = book.tabs.recent[i];
        if (camera_kind(book.entries[slot].kind))
            return slot;
    }
    return -1;
}
bool view_has_3d(void) {
    return recent_3d() > 0;
}
Json *recent_camera_pose(void) {
    int index = recent_3d();
    return index > 0 ? book.entries[index].pose : NULL;
}
int view_live(void) {
    return book.live;
}
/* A full camera and the walk-through both store an eye position. Only
   the walk-through owns movement keys, mouse capture and the floor map. */
bool walker_view(void) {
    return app.view == WALK_VIEW && (book.live < 1 || book.entries[book.live].walker);
}
int view_slot(Json *camera) {
    if (camera)
        for (int slot = 1; slot < MAX_OPEN_VIEWS; slot++)
            if (book.entries[slot].pose == camera)
                return slot;
    return -1;
}
int saved_camera_slot(const char *key) {
    if (key && *key)
        for (int i = 0; i < book.tabs.n; i++) {
            int slot = book.tabs.order[i];
            View *entry = book.entries + slot;
            if (camera_kind(entry->kind) && is(slot == book.live ? app.lens : entry->pose, "id", key))
                return slot;
        }
    return -1;
}
static const wchar_t *document_name(void) {
    const wchar_t *name = wcsrchr(app.path, L'\\');
    return *app.path ? (name ? name + 1 : app.path) : L"Untitled";
}
static const wchar_t *view_label(int slot, wchar_t buf[384]) {
    View *v0 = book.entries + slot;
    int kind = v0->kind;
    Json *cam = slot == book.live && app.lens ? app.lens : v0->pose;
    const wchar_t *type = kind == SHEETS                            ? L"Layout"
                          : kind == ESTIMATE                        ? L"Materials List"
                          : kind == COST_MASTER                     ? L"Master List"
                          : kind >= PLAN_VIEW && kind <= FLOOR_VIEW ? type_names[kind - PLAN_VIEW]
                                                                    : L"View";
    wchar_t camera_kind_name[80];
    if (v0->walker)
        type = L"Walkthrough";
    else if (cam && *text(cam, "view")) {
        wide(camera_kind_name, COUNT(camera_kind_name), camera_type_name(cam));
        type = camera_kind_name;
    }
    wchar_t name[180] = {0};
    if (*v0->label)
        wcscpy(name, v0->label);
    else if (cam) {
        Json *saved = find_id(get(plan(), "cameras"), id(cam));
        wide(name, COUNT(name), text(saved ? saved : cam, "name"));
    }
    if (*name)
        swprintf(buf, 384, L"%ls: %ls", type, name);
    else
        wcscpy(buf, type);
    return buf;
}
void view_title(wchar_t title[1024]) {
    wchar_t label[384];
    swprintf(title, 1024, L"%.500ls%ls - [%ls] - Open Architect", document_name(),
             dirty(&app.doc) ? L" *" : L"", view_label(view_active(), label));
}
static void remember_camera(void) {
    int slot = book.live;
    if (slot < 1 || !camera_kind(book.entries[slot].kind) || !app.lens)
        return;
    View *v0 = book.entries + slot;
    int old = app.view;
    if (old == PLAN_VIEW)
        app.view = app.tiled_view;
    Json *cam = copy(app.lens);
    capture_camera(cam);
    v0->moved = app.camera_moved;
    drop(v0->pose);
    v0->pose = cam;
    v0->kind = app.view;
    app.view = old;
}
static void place_tiles(void) {
    memcpy(book.placement, book.tabs.recent, (size_t)book.tabs.n * sizeof(int));
}
static void change_view(int slot);
static void close_view(int slot);
static void release_view(int slot) {
    View *v0 = book.entries + slot;
    if (v0->still)
        DestroyWindow(v0->still);
    if (v0->head)
        DestroyWindow(v0->head);
    if (v0->child)
        DestroyWindow(v0->child);
    if (v0->dispose)
        v0->dispose(v0->data);
    if (slot > 0) {
        char key[20];
        snprintf(key, sizeof key, "tab%d", slot);
        unset(app.render_tabs, key);
    }
    drop(v0->pose);
    *v0 = (View){0};
}
static void view_popup(int slot, POINT screen);
static void tile_views(int mode);
static void window_caption(int slot, wchar_t name[576]) {
    wchar_t label[384];
    swprintf(name, 576, L"%.150ls [%ls]", document_name(), view_label(slot, label));
}
static const char *tab_icon(int slot) {
    View *entry = &book.entries[slot];
    if (!slot)
        return "view.plan";
    if (entry->kind == SHEETS)
        return "view.layout";
    if (entry->editor)
        return "window.side.estimate";
    if (entry->walker)
        return "view.walk";
    if (entry->pose && *id(entry->pose))
        return "camera.openView";
    return "view.3d";
}
static void draw_caption(HDC dc, RECT r, int slot, bool head) {
    int saved = SaveDC(dc);
    IntersectClipRect(dc, r.left, r.top, r.right, r.bottom);
    SelectObject(dc, app.font);
    SetBkMode(dc, TRANSPARENT);
    bool active = view_active() == slot;
    bool hot = !head && slot == book.hot;
    theme_fill(dc, &r, active ? ui_palette.active : hot ? ui_palette.hover : ui_palette.inactive);
    if (active) {
        RECT line = r;
        line.bottom = line.top + ui_px(2);
        theme_fill(dc, &line, ui_palette.accent);
    }
    if (!head && slot == book.drop) {
        RECT line = r;
        if (book.after)
            line.left = line.right - ui_px(3);
        else
            line.right = line.left + ui_px(3);
        theme_fill(dc, &line, ui_palette.accent);
    }
    draw_action_icon(dc, r.left + ui_px(5), (r.top + r.bottom - ui_px(16)) / 2, tab_icon(slot));
    r.left += ui_px(26);
    if (head)
        r.right -= ui_px(slot ? 49 : 26);
    else if (slot) {
        RECT close = {r.right - ui_px(21), r.top + ui_px(2), r.right - ui_px(3), r.bottom - ui_px(2)};
        if (hot && book.hot_close)
            theme_fill(dc, &close, ui_palette.pressed);
        SetTextColor(dc, hot && book.hot_close ? ui_palette.text : ui_palette.muted);
        DrawTextW(dc, L"\xd7", 1, &close, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        r.right = close.left;
    }
    r.right -= ui_px(3);
    SetTextColor(dc, ui_palette.text);
    wchar_t name[576];
    window_caption(slot, name);
    DrawTextW(dc, name, -1, &r, DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX | DT_VCENTER);
    RestoreDC(dc, saved);
}
void draw_view_tab(DRAWITEMSTRUCT *d) {
    if (d && d->itemID < (UINT)book.tabs.n)
        draw_caption(d->hDC, d->rcItem, book.tabs.order[d->itemID], false);
}
bool view_tip(NMHDR *n) {
    if (!app.tab || !n || n->code != TTN_GETDISPINFOW || n->hwndFrom != TabCtrl_GetToolTips(app.tab) ||
        n->idFrom >= (UINT_PTR)book.tabs.n)
        return false;
    int slot = book.tabs.order[n->idFrom];
    NMTTDISPINFOW *tip = (NMTTDISPINFOW *)n;
    if (book.hot_close && book.hot == slot)
        tip->lpszText = L"Close View (Ctrl+W)";
    else {
        static wchar_t caption[34000];
        wchar_t label[576];
        window_caption(slot, label);
        swprintf(caption, COUNT(caption), L"%ls\n%ls", label,
                 *app.path ? app.path : L"Untitled (not saved to a file)");
        tip->lpszText = caption;
    }
    return true;
}
void view_tabs_arrange(int x, int y, int width) {
    int w = (int)fmax(1, width - ui_px(26));
    int item = (int)clamp((w - ui_px(6)) / fmax(1, book.tabs.n), ui_px(150), ui_px(280));
    if (book.width != item || book.height != ui_px(23)) {
        book.width = item;
        book.height = ui_px(23);
        TabCtrl_SetItemSize(app.tab, item, book.height);
    }
    MoveWindow(app.tab, x, y, w, ui_px(27), TRUE);
    MoveWindow(app.view_list, x + w + ui_px(1), y + ui_px(1), ui_px(24), ui_px(24), TRUE);
}
static LRESULT CALLBACK header_proc(HWND h, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR sid, DWORD_PTR data) {
    int slot = (int)data;
    (void)sid;
    if (msg == WM_ERASEBKGND)
        return TRUE;
    if (msg == WM_PAINT || msg == WM_PRINTCLIENT) {
        RECT r;
        GetClientRect(h, &r);
        PAINTSTRUCT ps;
        HDC dc = msg == WM_PAINT ? BeginPaint(h, &ps) : (HDC)wp;
        draw_caption(dc, r, slot, true);
        if (msg == WM_PAINT)
            EndPaint(h, &ps);
        return 0;
    }
    if (msg == WM_LBUTTONDOWN || msg == WM_LBUTTONDBLCLK) {
        change_view(slot);
        if (msg == WM_LBUTTONDBLCLK)
            tile_views(VIEW_TABS);
        return 0;
    }
    if (msg == WM_MBUTTONDOWN) {
        close_view(slot);
        return 0;
    }
    if (msg == WM_COMMAND && HIWORD(wp) == BN_CLICKED) {
        if (LOWORD(wp) == 1) {
            change_view(slot);
            tile_views(VIEW_TABS);
        } else if (LOWORD(wp) == 2)
            close_view(slot);
        return 0;
    }
    if (msg == WM_CONTEXTMENU) {
        POINT screen = {GET_X_LPARAM(lp), GET_Y_LPARAM(lp)};
        if (screen.x == -1 && screen.y == -1)
            GetCursorPos(&screen);
        view_popup(slot, screen);
        return 0;
    }
    return DefSubclassProc(h, msg, wp, lp);
}
static void tile_heading(int slot, RECT *box, bool tiled) {
    View *entry = book.entries + slot;
    if (!tiled || !app.main || box->bottom - box->top < ui_px(50)) {
        if (entry->head)
            ShowWindow(entry->head, SW_HIDE);
        return;
    }
    HWND h = entry->head;
    if (!h) {
        entry->head = h =
            CreateWindowExW(0, L"STATIC", L"", WS_CHILD | WS_CLIPSIBLINGS | WS_CLIPCHILDREN | SS_NOTIFY, 0, 0,
                            1, 1, app.main, NULL, app.instance, NULL);
        if (!h)
            return;
        SetWindowSubclass(h, header_proc, 1, (DWORD_PTR)slot);
        HWND tips = CreateWindowExW(0, TOOLTIPS_CLASSW, NULL, WS_POPUP | TTS_ALWAYSTIP, CW_USEDEFAULT,
                                    CW_USEDEFAULT, CW_USEDEFAULT, CW_USEDEFAULT, h, NULL, app.instance, NULL);
        for (int k = 1; k <= (slot ? 2 : 1); k++) {
            HWND b = CreateWindowExW(0, L"BUTTON", k == 1 ? L"\x25a1" : L"\xd7",
                                     WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON, 0, 0, 21, 21, h, (HMENU)(INT_PTR)k,
                                     app.instance, NULL);
            SendMessageW(b, WM_SETFONT, (WPARAM)app.font, 0);
            control_tip(tips, h, b, k == 1 ? L"Tab Windows (show only this view)" : L"Close View");
        }
        theme_apply(h);
    }
    int width = (int)fmax(1, box->right - box->left);
    MoveWindow(h, box->left, box->top, width, ui_px(24), FALSE);
    MoveWindow(GetDlgItem(h, 1), width - ui_px(slot ? 45 : 23), ui_px(1), ui_px(21), ui_px(21), FALSE);
    if (slot)
        MoveWindow(GetDlgItem(h, 2), width - ui_px(23), ui_px(1), ui_px(21), ui_px(21), FALSE);
    ShowWindow(h, SW_SHOWNA);
    InvalidateRect(h, NULL, FALSE);
    box->top += ui_px(24);
}
static LRESULT CALLBACK tile_proc(HWND h, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR sid, DWORD_PTR context) {
    int slot = (int)context;
    (void)sid;
    View *v0 = book.entries + slot;
    if (msg == WM_ERASEBKGND)
        return TRUE;
    if (msg == WM_PAINT || msg == WM_PRINTCLIENT) {
        PAINTSTRUCT ps;
        HDC dc = msg == WM_PAINT ? BeginPaint(h, &ps) : (HDC)wp;
        RECT r;
        GetClientRect(h, &r);
        if (!v0->pose || !draw_camera(dc, r, v0->pose))
            FillRect(dc, &r, GetSysColorBrush(COLOR_WINDOW));
        if (msg == WM_PAINT)
            EndPaint(h, &ps);
        return 0;
    }
    if (msg == WM_LBUTTONDOWN || msg == WM_LBUTTONDBLCLK || msg == WM_MBUTTONDOWN || msg == WM_RBUTTONDOWN ||
        msg == WM_MOUSEWHEEL) {
        // The live viewport replaces this image. Start the gesture on the
        // viewport so its mouse capture receives the rest of the drag.
        POINT pt = {GET_X_LPARAM(lp), GET_Y_LPARAM(lp)};
        if (msg != WM_MOUSEWHEEL)
            ClientToScreen(h, &pt);
        change_view(slot);
        if (book.live == slot && view_active() == slot && app.gl) {
            if (msg != WM_MOUSEWHEEL) {
                ScreenToClient(app.gl, &pt);
                lp = MAKELPARAM(pt.x, pt.y);
            }
            SendMessageW(app.gl, msg, wp, lp);
        }
        return 0;
    }
    return DefSubclassProc(h, msg, wp, lp);
}

static void place(HWND h, RECT r, bool shown) {
    if (!h)
        return;
    if (shown)
        MoveWindow(h, r.left, r.top, (int)fmax(1, r.right - r.left), (int)fmax(1, r.bottom - r.top), FALSE);
    ShowWindow(h, shown ? SW_SHOWNA : SW_HIDE);
    if (shown)
        InvalidateRect(h, NULL, FALSE);
}
void view_arrange(RECT r) {
    if (!book.tabs.n)
        return;
    bool tiled = book.tile != VIEW_TABS && book.tabs.n > 1;
    int n = tiled ? book.tabs.n : 1;
    int active = view_active();
    for (int i = 0; i < book.tabs.n; i++) {
        int slot = tiled ? book.placement[i] : book.tabs.recent[i];
        View *v0 = book.entries + slot;
        bool visible0 = i < n;
        RECT box = tile_cell(r, n, i, book.tile == VIEW_HORIZONTAL);
        if (tiled) {
            if (box.right != r.right)
                box.right -= ui_px(2);
            if (box.bottom != r.bottom)
                box.bottom -= ui_px(2);
        }
        tile_heading(slot, &box, tiled);
        if (slot == active) {
            app.width = (int)fmax(1, box.right - box.left);
            app.height = (int)fmax(1, box.bottom - box.top);
            if (slot == book.live && camera_kind(v0->kind))
                resize_overview();
        }
        if (slot == 0)
            place(app.canvas, box, visible0);
        else if (v0->child)
            place(v0->child, box, visible0);
        else if (slot == book.live) {
            place(v0->still, box, false);
            place(app.gl, box, visible0);
        } else {
            if (visible0 && !v0->still && app.main) {
                v0->still = CreateWindowExW(0, L"STATIC", L"", WS_CHILD | WS_CLIPSIBLINGS | SS_NOTIFY, 0, 0, 1,
                                            1, app.main, NULL, app.instance, NULL);
                SetWindowSubclass(v0->still, tile_proc, 1, (DWORD_PTR)slot);
            }
            place(v0->still, box, visible0);
        }
    }
    if (book.live < 1 && app.gl)
        ShowWindow(app.gl, SW_HIDE);
}
static void refresh_camera_tab(int slot, View *entry) {
    bool live = slot == book.live && app.lens;
    Json *pose = live ? app.lens : entry->pose;
    if (!camera_kind(entry->kind) || !*id(pose) || app.printing)
        return;
    Json *saved = find_id(get(plan(), "cameras"), id(pose));
    if (!saved || !camera_usable(saved))
        return;
    uint64_t stamp = json_stamp(0, saved);
    if (stamp == entry->saved_stamp)
        return;
    if (live ? app.camera_moved : entry->moved)
        return;
    entry->saved_stamp = stamp;
    if (live) {
        int view = app.view, level = app.level;
        if (apply_camera(saved))
            entry->kind = app.tiled_view = app.view;
        if (view == PLAN_VIEW)
            app.view = view;
        app.level = level;
    }
    drop(entry->pose);
    entry->pose = copy(saved);
    entry->moved = false;
}
void view_refresh(void) {
    for (int i = 0; i < book.tabs.n; i++) {
        View *v0 = book.entries + book.tabs.order[i];
        if (!book.updating)
            refresh_camera_tab(book.tabs.order[i], v0);
        if (v0->editor)
            PostMessageW(v0->editor, WORKSPACE_REFRESH, 0, 0);
        if (v0->still && IsWindowVisible(v0->still))
            InvalidateRect(v0->still, NULL, FALSE);
    }
}
void view_sync(void) {
    if (!app.tab || !book.tabs.n || book.updating)
        return;
    book.updating = true;
    int old = TabCtrl_GetItemCount(app.tab);
    while (old > book.tabs.n)
        TabCtrl_DeleteItem(app.tab, --old);
    for (int i = 0; i < book.tabs.n; i++) {
        wchar_t name[576], prev[576] = {0};
        int slot = book.tabs.order[i];
        window_caption(slot, name);
        if (book.entries[slot].head)
            InvalidateRect(book.entries[slot].head, NULL, FALSE);
        TCITEMW item = {.mask = TCIF_TEXT | TCIF_PARAM, .pszText = prev, .cchTextMax = COUNT(prev)};
        if (i < old && SendMessageW(app.tab, TCM_GETITEMW, i, (LPARAM)&item) && item.lParam == slot &&
            !wcscmp(name, prev))
            continue;
        item.pszText = name;
        item.lParam = slot;
        SendMessageW(app.tab, i < old ? TCM_SETITEMW : TCM_INSERTITEMW, i, (LPARAM)&item);
    }
    TabCtrl_SetCurSel(app.tab, current_index());
    book.updating = false;
}

static void finish_interaction(void) {
    preview_stop();
    solar_stop();
    vr_stop();
    walk_stop();
    section_reset();
    cancel_drag();
    nav_reset();
}
static void change_view(int slot) {
    if (slot < 0 || slot >= MAX_OPEN_VIEWS || !book.entries[slot].kind || book.updating)
        return;
    if (slot != view_active())
        finish_cost_edit();
    book.updating = true;
    View *v0 = book.entries + slot;
    int old_level = app.level;
    finish_interaction();
    if (book.live > 0 && slot != book.live)
        remember_camera();
    tab_touch(&book.tabs, slot);
    if (camera_kind(v0->kind)) {
        bool needs_restore = book.live != slot || !app.lens;
        book.live = slot;
        app.tiled_view = app.view = v0->kind;
        if (needs_restore) {
            if (!v0->pose || !apply_camera(v0->pose))
                frame_view();
            app.camera_moved = v0->moved;
            app.view = app.tiled_view = v0->kind;
        }
        nav_reset();
    } else {
        app.view = PLAN_VIEW;
        if (!app.tiled) {
            recording_finish();
            book.live = -1;
            clear_camera();
        }
    }
    app.rebuild = true;
    book.updating = false;
    if (old_level != app.level)
        select_one(NULL);
    if (old_level != app.level || panel_visible(P_LAYERS))
        refresh();
    arrange_windows();
    view_sync();
    update_ui();
    if (app.main)
        SetFocus(v0->editor ? GetDlgItem(v0->editor, v0->kind == SHEETS ? 25 : 10)
                 : slot     ? app.gl
                            : app.canvas);
    redraw();
}
void view_select(int index) {
    if (index >= 0 && index < book.tabs.n && !book.updating)
        change_view(book.tabs.order[index]);
}
void view_canvas(HWND h) {
    if (h == app.canvas && view_active() != 0)
        change_view(0);
    else if (h == app.gl && book.live > 0 && view_active() != book.live)
        change_view(book.live);
}
bool view_open(int kind, Json *cam, bool separate) {
    if (book.updating || book.tabs.n <= 0 || book.tabs.n > MAX_OPEN_VIEWS)
        return false;
    if (kind == PLAN_VIEW) {
        change_view(0);
        return true;
    }
    if (!camera_kind(kind))
        return false;
    if (cam && !camera_usable(cam))
        return false;
    for (int i = 0; i < book.tabs.n; i++) {
        int slot = book.tabs.recent[i];
        View *v0 = book.entries + slot;
        if (!camera_kind(v0->kind))
            continue;
        Json *current = slot == book.live ? app.lens : v0->pose;
        if ((cam && *id(cam) && is(current, "id", id(cam))) ||
            (!cam && !separate && kind == v0->kind && (kind == WALK_VIEW ? v0->walker : !*id(current)))) {
            change_view(slot);
            return true;
        }
    }
    int slot = 1;
    while (slot < MAX_OPEN_VIEWS && book.entries[slot].kind)
        slot++;
    if (slot >= MAX_OPEN_VIEWS || book.tabs.n >= COUNT(book.placement)) {
        if (app.main)
            notice(L"Close a view before opening another. Up to 32 can be open at once.");
        return false;
    }
    View *v0 = book.entries + slot;
    v0->kind = kind;
    v0->walker = kind == WALK_VIEW && !cam;
    v0->pose = copy(cam);
    if (cam && *id(cam))
        v0->saved_stamp = json_stamp(0, cam);
    book.placement[book.tabs.n] = slot;
    change_view(slot);
    return true;
}

void view_isometric(int step) {
    bool rotating = app.view == ISO_VIEW && is(app.lens, "view", "isometric");
    int corner = rotating ? (isometric_corner(app.lens) + step + 4) % 4 : 0;
    // A saved camera is independent of the four temporary overview tabs.
    for (int i = 0; i < book.tabs.n; i++) {
        int slot = book.tabs.recent[i];
        View *v0 = book.entries + slot;
        Json *pose = slot == book.live ? app.lens : v0->pose;
        if (v0->kind == ISO_VIEW && is(pose, "view", "isometric") && !*id(pose) &&
            isometric_corner(pose) == corner) {
            change_view(slot);
            return;
        }
    }
    if (!open_overview(ISO_VIEW, false) || corner == 0)
        return;
    setnum(app.lens, "iso", corner);
    fit_overview();
    nav_reset();
    update_ui();
    redraw();
}
static void close_camera(int slot) {
    View *v0 = book.entries + slot;
    if (!app.main || !v0->moved || !*id(v0->pose))
        return;
    Json *saved = find_id(get(plan(), "cameras"), id(v0->pose));
    if (!saved)
        return;
    wchar_t title[384];
    if (native_prompt(app.main, L"Save this camera's new position? Choose No to keep its original position.",
                      view_label(slot, title), MB_ICONQUESTION | MB_YESNO) == IDYES) {
        const char *keys[] = {"position", "target", "fov", "fit", "levelId", "eyeHeight", "kind", "view"};
        for (int i = 0; i < COUNT(keys); i++)
            if (get(v0->pose, keys[i]))
                put(saved, keys[i], copy(get(v0->pose, keys[i])));
        changed(true);
    }
    v0->moved = false;
    if (book.live == slot)
        app.camera_moved = false;
}
void views_finish(void) {
    remember_camera();
    for (int i = 0; i < book.tabs.n; i++)
        close_camera(book.tabs.order[i]);
}
static void close_view(int slot) {
    if (slot <= 0 || slot >= MAX_OPEN_VIEWS || !book.entries[slot].kind || book.updating)
        return;
    bool active = slot == view_active(), live = slot == book.live;
    if (active)
        finish_cost_edit();
    if (live)
        remember_camera();
    close_camera(slot);
    if (live) {
        finish_interaction();
        clear_camera();
        book.live = -1;
    }
    release_view(slot);
    tab_forget(&book.tabs, slot);
    if (book.tabs.n == 1)
        book.tile = VIEW_TABS;
    place_tiles();
    app.tiled = book.tile != VIEW_TABS;
    int next = view_active();
    if (live && app.tiled && !camera_kind(book.entries[next].kind)) {
        int other = recent_3d();
        if (other > 0)
            change_view(other);
    }
    if (active || live)
        change_view(next);
    else {
        arrange_windows();
        view_sync();
        update_ui();
        redraw();
    }
}
void close_saved_camera(const char *key) {
    close_view(saved_camera_slot(key));
}
static void tile_views(int mode) {
    int active = view_active();
    if (mode != VIEW_TABS && book.tabs.n < 2)
        view_open(ORBIT_VIEW, NULL, true);
    book.tile = book.tabs.n < 2 ? VIEW_TABS : mode;
    app.tiled = book.tile != VIEW_TABS;
    if (app.tiled && book.live < 1) {
        int slot = recent_3d();
        if (slot > 0)
            change_view(slot);
    }
    if (active != view_active() || !app.tiled)
        change_view(active);
    place_tiles();
    arrange_windows();
    if (app.main)
        fit_plan();
    update_ui();
    redraw();
}
static void rename_view(int slot) {
    if (slot < 0 || slot >= MAX_OPEN_VIEWS || !book.entries[slot].kind)
        return;
    View *v0 = book.entries + slot;
    char buf[1024];
    if (!WideCharToMultiByte(CP_UTF8, 0, v0->label, -1, buf, sizeof buf, NULL, NULL))
        return;
    Json *data = node(OBJECT);
    setstr(data, "name", buf);
    const Setting f[] = {{L"General", "name", L"View name", LABEL},
                         {L"General", "_hint", L"Blank name", READ_FIELD, 0, 0, 0, "Use the default title"}};
    Inspector ui = {L"Rename View", data, f, COUNT(f)};
    if (inspect_settings(&ui)) {
        wide(v0->label, COUNT(v0->label), text(data, "name"));
        view_sync();
        update_ui();
    }
    drop(data);
}
static void show_all(void) {
    Json *rows = node(ARRAY);
    for (int i = 0; i < book.tabs.n; i++) {
        wchar_t label[384];
        char buf[1536];
        if (!WideCharToMultiByte(CP_UTF8, 0, view_label(book.tabs.order[i], label), -1, buf, sizeof buf, NULL,
                                 NULL))
            buf[0] = 0;
        list_row(rows, buf, i == current_index() ? "Active view." : "Switch to this view.");
    }
    int n = choose_item(NULL, L"Windows", rows, current_index(), L"Activate");
    drop(rows);
    if (n >= 0)
        view_select(n);
}
bool view_command(int cmd) {
    if (!book.tabs.n)
        return false;
    if (cmd >= VIEW_FIRST && cmd < VIEW_LIMIT) {
        view_select(cmd - VIEW_FIRST);
        return true;
    }
    switch (cmd) {
    case ORBIT_VIEW:
        view_open(ORBIT_VIEW, NULL, true);
        break;
    case WALK_VIEW:
        if (walker_view())
            close_view(view_active());
        else {
            set_tool(SELECT_TOOL);
            view_open(WALK_VIEW, NULL, false);
        }
        break;
    case VIEW_SWAP:
        if (book.tabs.n > 1)
            change_view(book.tabs.recent[1]);
        break;
    case VIEW_NEXT:
    case VIEW_PREVIOUS:
        if (book.tabs.n > 1)
            change_view(tab_cycle(&book.tabs, cmd == VIEW_NEXT ? 1 : -1));
        break;
    case SPLIT_VIEW:
        if (!app.tiled && recent_3d() < 1) {
            int old = view_active();
            view_open(ORBIT_VIEW, NULL, true);
            change_view(old);
        }
        tile_views(app.tiled ? VIEW_TABS : VIEW_VERTICAL);
        break;
    case VIEW_TABS:
    case VIEW_HORIZONTAL:
    case VIEW_VERTICAL:
        tile_views(cmd);
        break;
    case VIEW_TAB_PICKER: {
        HMENU menu = CreatePopupMenu();
        for (int i = 0; i < book.tabs.n; i++) {
            wchar_t name[576], escaped[1152];
            window_caption(book.tabs.order[i], name);
            escape_menu(escaped, COUNT(escaped), name);
            AppendMenuW(menu, MF_STRING | (i == current_index() ? MF_CHECKED : 0), VIEW_FIRST + i, escaped);
        }
        RECT area = {0};
        GetWindowRect(app.view_list, &area);
        int selected = native_popup(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_RIGHTALIGN, area.right,
                                    area.bottom, app.main);
        DestroyMenu(menu);
        if (selected >= VIEW_FIRST && selected < VIEW_LIMIT)
            view_select(selected - VIEW_FIRST);
        break;
    }
    case VIEW_MORE:
        show_all();
        break;
    case VIEW_RENAME:
        rename_view(view_active());
        break;
    case VIEW_CLOSE:
        close_view(view_active());
        break;
    case VIEW_CLOSE_3D:
    case VIEW_CLOSE_OTHERS:
    case VIEW_CLOSE_ALL: {
        int active = view_active();
        for (int i = MAX_OPEN_VIEWS - 1; i > 0; i--) {
            if (cmd == VIEW_CLOSE_3D && !camera_kind(book.entries[i].kind))
                continue;
            if (cmd == VIEW_CLOSE_OTHERS && active == i)
                continue;
            close_view(i);
        }
        break;
    }
    case VIEW_PROJECT: {
        char key[1024];
        HWND h = workspace_active();
        if (h && h == workspace_find(SHEETS)) {
            int index = ListBox_GetCurSel(GetDlgItem(h, 10)) - 1;
            Json *page = at(property(plan(), "layout.sheets"), index);
            snprintf(key, sizeof key, "layout/pages%s%s", page ? "/" : "", id(page));
        } else if (h)
            snprintf(key, sizeof key, "cmd:%d", ESTIMATE);
        else if (app.view == PLAN_VIEW)
            snprintf(key, sizeof key, "doc/planviews/%s", text(plan(), "activeLayerSet"));
        else {
            Json *saved = find_id(get(plan(), "cameras"), id(app.lens));
            snprintf(key, sizeof key, "doc/%s%s%s", get(app.lens, "section") ? "sections" : "cameras",
                     saved ? "/" : "", id(saved));
        }
        panel_reveal(P_PROJECT, key);
        break;
    }
    default:
        return false;
    }
    return true;
}
bool view_shortcut(int key, bool ctrl, bool shift, bool alt) {
    if (alt_graph())
        return false;
    int cmd = shortcut_command(key, ctrl, shift, alt);
    return cmd >= VIEW_SWAP && cmd <= VIEW_CLOSE_ALL && view_command(cmd);
}
static void menu_line(HMENU m, int cmd, const wchar_t *text0, bool enabled, bool checked) {
    AppendMenuW(m, MF_STRING | (enabled ? 0 : MF_GRAYED) | (checked ? MF_CHECKED : 0), cmd, text0);
}
static void tile_menu(HMENU m) {
    menu_line(m, VIEW_TABS, L"Tab Windows", true, !app.tiled);
    menu_line(m, VIEW_HORIZONTAL, L"Tile Horizontally", true, book.tile == VIEW_HORIZONTAL);
    menu_line(m, VIEW_VERTICAL, L"Tile Vertically\tShift+F6", true, book.tile == VIEW_VERTICAL);
}
void view_menu(HMENU m, int first) {
    while (GetMenuItemCount(m) > first)
        DeleteMenu(m, first, MF_BYPOSITION);
    bool many = book.tabs.n > 1;
    for (int i = VIEW_SWAP; i <= VIEW_PREVIOUS; i++)
        EnableMenuItem(m, i, MF_BYCOMMAND | (many ? MF_ENABLED : MF_GRAYED));
    CheckMenuItem(m, VIEW_TABS, !app.tiled ? MF_CHECKED : MF_UNCHECKED);
    CheckMenuItem(m, VIEW_HORIZONTAL, book.tile == VIEW_HORIZONTAL ? MF_CHECKED : MF_UNCHECKED);
    CheckMenuItem(m, VIEW_VERTICAL, book.tile == VIEW_VERTICAL ? MF_CHECKED : MF_UNCHECKED);
    AppendMenuW(m, MF_SEPARATOR, 0, NULL);
    for (int i = 0; i < book.tabs.n && i < 8; i++) {
        wchar_t label[384], title[784];
        int n = swprintf(title, COUNT(title), L"&%d   ", i + 1);
        escape_menu(title + n, COUNT(title) - n, view_label(book.tabs.order[i], label));
        menu_line(m, VIEW_FIRST + i, title, true, i == current_index());
    }
    menu_line(m, VIEW_MORE, L"More Windows...", true, false);
}

static int hit_tab(HWND h, POINT pt) {
    TCHITTESTINFO hit = {.pt = pt};
    int i = TabCtrl_HitTest(h, &hit);
    return i >= 0 && i < book.tabs.n ? i : -1;
}
static void view_popup(int slot, POINT screen) {
    HMENU m = CreatePopupMenu();
    menu_line(m, VIEW_RENAME, L"Rename View...", true, false);
    menu_line(m, VIEW_CLOSE, L"Close View\tCtrl+W", slot != 0, false);
    menu_line(m, VIEW_CLOSE_OTHERS, L"Close All But This", book.tabs.n > (slot ? 2 : 1), false);
    menu_line(m, VIEW_CLOSE_3D, L"Close All 3D Views", view_has_3d(), false);
    menu_line(m, VIEW_CLOSE_ALL, L"Close All Views", book.tabs.n > 1, false);
    AppendMenuW(m, MF_SEPARATOR, 0, NULL);
    tile_menu(m);
    AppendMenuW(m, MF_SEPARATOR, 0, NULL);
    menu_line(m, VIEW_PROJECT, L"Show in Project Browser", true, false);
    int cmd = native_popup(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, screen.x, screen.y, app.main);
    DestroyMenu(m);
    if (cmd == VIEW_CLOSE)
        close_view(slot);
    else if (cmd == VIEW_RENAME)
        rename_view(slot);
    else if (cmd) {
        if (cmd == VIEW_PROJECT || cmd == VIEW_CLOSE_OTHERS)
            change_view(slot);
        view_command(cmd);
    }
}
static bool close_hit(HWND h, int i, POINT pt) {
    RECT r;
    return i >= 0 && book.tabs.order[i] && TabCtrl_GetItemRect(h, i, &r) && pt.x >= r.right - ui_px(22);
}
static void tab_hover(HWND h, int i, POINT pt) {
    int hot = i < 0 ? -1 : book.tabs.order[i];
    bool close = close_hit(h, i, pt), after = false;
    int drop0 = -1;
    if (i >= 0 && book.dragging && hot != book.drag) {
        RECT r;
        if (TabCtrl_GetItemRect(h, i, &r)) {
            drop0 = hot;
            after = pt.x > (r.left + r.right) / 2;
        }
    }
    if (hot == book.hot && book.hot_close == close && book.drop == drop0 && book.after == after)
        return;
    if (hot >= 0 && book.hot < 0) {
        TRACKMOUSEEVENT track = {sizeof track, TME_LEAVE, h, 0};
        TrackMouseEvent(&track);
    }
    if (book.hot_close != close) {
        HWND tips = TabCtrl_GetToolTips(h);
        if (tips)
            SendMessageW(tips, TTM_POP, 0, 0);
    }
    book.hot = hot;
    book.hot_close = close;
    book.after = after;
    book.drop = drop0;
    InvalidateRect(h, NULL, FALSE);
}
static LRESULT CALLBACK tab_proc(HWND h, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR sid, DWORD_PTR data) {
    (void)sid;
    (void)data;
    POINT pt = {GET_X_LPARAM(lp), GET_Y_LPARAM(lp)};
    if (msg == WM_NOTIFY && view_tip((NMHDR *)lp))
        return 0;
    if (msg == WM_MOUSEMOVE)
        tab_hover(h, hit_tab(h, pt), pt);
    if (msg == WM_MOUSELEAVE)
        tab_hover(h, -1, pt);
    if (msg == WM_LBUTTONDOWN) {
        int i = hit_tab(h, pt);
        if (close_hit(h, i, pt)) {
            book.closing = book.tabs.order[i];
            SetCapture(h);
            return 0;
        }
        LRESULT result = DefSubclassProc(h, msg, wp, lp);
        if (i >= 0) {
            book.drag = book.tabs.order[i];
            book.start = pt;
            book.dragging = false;
            SetCapture(h);
        }
        return result;
    }
    if (msg == WM_MOUSEMOVE && book.drag >= 0 && GetCapture() == h && (wp & MK_LBUTTON)) {
        if (abs(pt.x - book.start.x) > ui_metric(SM_CXDRAG))
            book.dragging = true;
        if (book.dragging) {
            tab_hover(h, hit_tab(h, pt), pt);
            SetCursor(LoadCursorW(NULL, IDC_SIZEWE));
            return 0;
        }
    }
    if (msg == WM_LBUTTONUP && book.closing) {
        int slot = book.closing, i = hit_tab(h, pt);
        book.closing = 0;
        if (GetCapture() == h)
            ReleaseCapture();
        if (close_hit(h, i, pt) && book.tabs.order[i] == slot)
            close_view(slot);
        return 0;
    }
    if (msg == WM_LBUTTONUP && book.drag >= 0) {
        int slot = book.drag, i = hit_tab(h, pt);
        bool moved = book.dragging;
        book.drag = -1;
        if (GetCapture() == h)
            ReleaseCapture();
        if (moved) {
            if (i >= 0) {
                RECT r;
                TabCtrl_GetItemRect(h, i, &r);
                if (pt.x > (r.left + r.right) / 2)
                    i++;
            }
            tab_reorder(&book.tabs, slot,
                        i < 0             ? (pt.x < 0 ? book.tabs.order[0] : -1)
                        : i < book.tabs.n ? book.tabs.order[i]
                                          : -1);
            view_sync();
            update_ui();
            return 0;
        }
    }
    if (msg == WM_CAPTURECHANGED || msg == WM_CANCELMODE) {
        book.drag = -1;
        book.dragging = false;
        book.closing = 0;
        tab_hover(h, -1, pt);
        if (msg == WM_CANCELMODE && GetCapture() == h)
            ReleaseCapture();
    }
    if (msg == WM_MBUTTONDOWN || msg == WM_LBUTTONDBLCLK) {
        int i = hit_tab(h, pt);
        if (i >= 0) {
            if (msg == WM_MBUTTONDOWN)
                close_view(book.tabs.order[i]);
            else
                tile_views(app.tiled ? VIEW_TABS : VIEW_VERTICAL);
        }
        return 0;
    }
    if (msg == WM_CONTEXTMENU) {
        POINT client = pt;
        int i = current_index();
        if (pt.x == -1 && pt.y == -1)
            GetCursorPos(&pt);
        else {
            ScreenToClient(h, &client);
            i = hit_tab(h, client);
        }
        if (i < 0)
            return 0;
        view_popup(book.tabs.order[i], pt);
        return 0;
    }
    return DefSubclassProc(h, msg, wp, lp);
}
void views_dispose(void) {
    section_reset();
    book.updating = true;
    for (int i = 0; i < MAX_OPEN_VIEWS; i++)
        release_view(i);
    memset(&book, 0, sizeof book);
    book.live = book.drag = book.hot = book.drop = -1;
    app.tiled = false;
    app.tiled_view = 0;
}
void views_init(void) {
    views_dispose();
    book.entries[0].kind = PLAN_VIEW;
    book.tile = VIEW_TABS;
    tab_touch(&book.tabs, 0);
    app.view = PLAN_VIEW;
    if (app.tab) {
        SetWindowSubclass(app.tab, tab_proc, 2, 0);
        HWND tip = TabCtrl_GetToolTips(app.tab);
        if (tip)
            SendMessageW(tip, TTM_SETMAXTIPWIDTH, 0, ui_px(720));
    }
    view_sync();
}

// A scrollable host keeps every control reachable in a small tile. The dialog
// itself expands with the host when there is more than the minimum space.
static void size_workspace(View *entry) {
    if (!entry->editor || entry->resizing || !entry->minimum.cx)
        return;
    entry->resizing = true;
    HWND h = entry->child;
    RECT r;
    GetClientRect(h, &r);
    LONG_PTR style = GetWindowLongPtrW(h, GWL_STYLE);
    int mx = MulDiv(entry->minimum.cx, ui_dpi(), entry->minimum_dpi);
    int my = MulDiv(entry->minimum.cy, ui_dpi(), entry->minimum_dpi);
    int w = r.right + ((style & WS_VSCROLL) ? ui_metric(SM_CXVSCROLL) : 0);
    int height = r.bottom + ((style & WS_HSCROLL) ? ui_metric(SM_CYHSCROLL) : 0);
    bool horizontal = w < mx, vertical = height < my;
    if (vertical && w - ui_metric(SM_CXVSCROLL) < mx)
        horizontal = true;
    if (horizontal && height - ui_metric(SM_CYHSCROLL) < my)
        vertical = true;
    if (horizontal != !!(style & WS_HSCROLL))
        ShowScrollBar(h, SB_HORZ, horizontal);
    if (vertical != !!(style & WS_VSCROLL))
        ShowScrollBar(h, SB_VERT, vertical);
    GetClientRect(h, &r);
    int width = (int)fmax(mx, r.right), cy = (int)fmax(my, r.bottom);
    SCROLLINFO si = {sizeof si, SIF_RANGE | SIF_PAGE, 0, width - 1, (UINT)fmax(1, r.right)};
    SetScrollInfo(h, SB_HORZ, &si, TRUE);
    si.nMax = cy - 1;
    si.nPage = (UINT)fmax(1, r.bottom);
    SetScrollInfo(h, SB_VERT, &si, TRUE);
    MoveWindow(entry->editor, -GetScrollPos(h, SB_HORZ), -GetScrollPos(h, SB_VERT), width, cy, TRUE);
    entry->resizing = false;
}
// Keyboard navigation can land on a control outside a small tile.
void workspace_focus(HWND field) {
    View *entry = book.entries + view_active();
    HWND h = entry->child;
    if (!field || !h || !IsChild(entry->editor, field))
        return;
    RECT r, box;
    if (!GetClientRect(h, &r) || !GetWindowRect(field, &box))
        return;
    MapWindowPoints(NULL, h, (POINT *)&box, 2);
    int dx = box.right - box.left > r.right ? 0 : box.left < 0 ? box.left : (int)fmax(0, box.right - r.right);
    int dy = box.bottom - box.top > r.bottom ? 0 : box.top < 0 ? box.top : (int)fmax(0, box.bottom - r.bottom);
    if (dx)
        SetScrollPos(h, SB_HORZ, GetScrollPos(h, SB_HORZ) + dx, TRUE);
    if (dy)
        SetScrollPos(h, SB_VERT, GetScrollPos(h, SB_VERT) + dy, TRUE);
    if (dx || dy)
        size_workspace(entry);
}
static void scroll_workspace(View *entry, int bar, int cmd, int lines) {
    SCROLLINFO si = {sizeof si, SIF_ALL};
    if (!GetScrollInfo(entry->child, bar, &si))
        return;
    switch (cmd) {
    case SB_LINEUP:
        si.nPos -= lines * 24;
        break;
    case SB_LINEDOWN:
        si.nPos += lines * 24;
        break;
    case SB_PAGEUP:
        si.nPos -= (int)si.nPage;
        break;
    case SB_PAGEDOWN:
        si.nPos += (int)si.nPage;
        break;
    case SB_THUMBPOSITION:
    case SB_THUMBTRACK:
        si.nPos = si.nTrackPos;
        break;
    case SB_TOP:
        si.nPos = 0;
        break;
    case SB_BOTTOM:
        si.nPos = si.nMax;
        break;
    default:
        return;
    }
    si.fMask = SIF_POS;
    SetScrollInfo(entry->child, bar, &si, TRUE);
    size_workspace(entry);
}
static LRESULT CALLBACK workspace_proc(HWND h, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR sid, DWORD_PTR data) {
    (void)sid;
    View *entry = (View *)data;
    switch (msg) {
    case WM_SIZE:
        size_workspace(entry);
        return 0;
    case WM_HSCROLL:
    case WM_VSCROLL:
        scroll_workspace(entry, msg == WM_HSCROLL ? SB_HORZ : SB_VERT, LOWORD(wp), 1);
        return 0;
    case WM_MOUSEWHEEL:
    case WM_MOUSEHWHEEL: {
        bool horizontal = msg == WM_MOUSEHWHEEL || (LOWORD(wp) & MK_SHIFT);
        int *total = entry->wheel + horizontal;
        *total += GET_WHEEL_DELTA_WPARAM(wp) * (msg == WM_MOUSEHWHEEL ? -1 : 1);
        int amount = *total / WHEEL_DELTA;
        *total %= WHEEL_DELTA;
        if (amount)
            scroll_workspace(entry, horizontal ? SB_HORZ : SB_VERT, amount > 0 ? SB_LINEUP : SB_LINEDOWN,
                             3 * abs(amount));
        return 0;
    }
    case WM_ERASEBKGND:
        return 1;
    }
    return DefSubclassProc(h, msg, wp, lp);
}
static int find_workspace(int kind, HWND editor) {
    for (int i = 0; i < book.tabs.n; i++) {
        int slot = book.tabs.order[i];
        View *entry = book.entries + slot;
        if (entry->editor && (editor ? entry->editor == editor : entry->kind == kind))
            return slot;
    }
    return -1;
}
HWND workspace_find(int kind) {
    int slot = find_workspace(kind, NULL);
    return slot >= 0 ? book.entries[slot].editor : NULL;
}
HWND workspace_active(void) {
    return book.entries[view_active()].editor;
}
void workspace_label(HWND editor, const char *name) {
    int slot = find_workspace(0, editor);
    if (slot < 0)
        return;
    wide(book.entries[slot].label, COUNT(book.entries[slot].label), name);
    view_sync();
    update_ui();
}
bool workspace_show(int kind) {
    int slot = find_workspace(kind, NULL);
    if (slot < 0)
        return false;
    if (view_active() != slot)
        change_view(slot);
    SendMessageW(book.entries[slot].editor, WORKSPACE_REFRESH, 0, 0);
    return true;
}
bool workspace_open(int kind, int resource, DLGPROC dlg, void *data, void (*dispose)(void *)) {
    int slot = 1;
    while (slot < MAX_OPEN_VIEWS && book.entries[slot].kind)
        slot++;
    if (book.updating || book.tabs.n <= 0 || book.tabs.n >= COUNT(book.placement) || !app.main ||
        slot >= MAX_OPEN_VIEWS || workspace_find(kind))
        return false;
    View *entry = book.entries + slot;
    entry->child = CreateWindowExW(WS_EX_CONTROLPARENT, L"STATIC", L"",
                                   WS_CHILD | WS_CLIPSIBLINGS | WS_CLIPCHILDREN | SS_NOTIFY, 0, 0, 1, 1,
                                   app.main, NULL, app.instance, NULL);
    if (!entry->child)
        return false;
    if (SetWindowSubclass(entry->child, workspace_proc, 1, (DWORD_PTR)entry))
        entry->editor =
            CreateDialogParamW(app.instance, MAKEINTRESOURCEW(resource), entry->child, dlg, (LPARAM)data);
    if (!entry->editor) {
        release_view(slot);
        return false;
    }
    entry->kind = kind;
    entry->data = data;
    entry->dispose = dispose;
    RECT r;
    GetClientRect(entry->editor, &r);
    entry->minimum = (SIZE){r.right, r.bottom};
    entry->minimum_dpi = ui_dpi();
    theme_apply(entry->editor);
    ShowWindow(entry->editor, SW_SHOWNA);
    book.placement[book.tabs.n] = slot;
    change_view(slot);
    return true;
}
void workspace_close(HWND editor) {
    if (editor)
        close_view(find_workspace(0, editor));
}
bool workspace_command(int cmd) {
    HWND editor = workspace_active();
    return editor && SendMessageW(editor, WORKSPACE_ACTION, cmd, 0) != 0;
}
bool workspace_input(MSG *msg) {
    if (!msg->hwnd || !book.tabs.n)
        return false;
    bool key = msg->message == WM_KEYDOWN || msg->message == WM_SYSKEYDOWN;
    if (!key && msg->message != WM_LBUTTONDOWN && msg->message != WM_RBUTTONDOWN &&
        msg->message != WM_MBUTTONDOWN && msg->message != WM_MOUSEWHEEL && msg->message != WM_MOUSEHWHEEL &&
        msg->message != WM_KEYUP)
        return false;
    for (int i = 0; i < book.tabs.n; i++) {
        int slot = book.tabs.order[i];
        HWND editor = book.entries[slot].editor;
        if (!editor || (msg->hwnd != editor && !IsChild(editor, msg->hwnd)))
            continue;
        if (view_active() != slot)
            change_view(slot);
        if (key && !alt_graph()) {
            bool ctrl = GetKeyState(VK_CONTROL) < 0, shift = GetKeyState(VK_SHIFT) < 0,
                 alt = GetKeyState(VK_MENU) < 0;
            bool repeat = (msg->lParam & (1L << 30)) != 0;
            int k = (int)msg->wParam;
            wchar_t name[64] = L"";
            GetClassNameW(msg->hwnd, name, COUNT(name));
            bool field = !_wcsicmp(name, L"Edit") || !_wcsicmp(name, L"ComboBox");
            bool layout = editor == workspace_find(SHEETS);
            if (!layout && ctrl && !alt && !shift && k == 'F') {
                HWND search = GetDlgItem(editor, 22);
                if (search) {
                    workspace_focus(search);
                    SetFocus(search);
                    SendMessageW(search, EM_SETSEL, 0, -1);
                    return true;
                }
            }
            if (!layout && !field && k == VK_BACK && !ctrl && !shift && !alt) {
                if (!repeat)
                    workspace_command(DELETE_ITEM);
                return true;
            }
            if (!field && layout && SendMessageW(editor, WORKSPACE_KEY, k, msg->lParam))
                return true;
            if (!layout && k == VK_ESCAPE && !ctrl && !alt) {
                if (!repeat)
                    SendMessageW(editor, WM_COMMAND, IDCANCEL, 0);
                return true;
            }
            if (!field || ctrl) {
                int cmd = shortcut_for_view(layout ? SHEETS : ESTIMATE, k, ctrl, shift, alt);
                bool window = cmd >= VIEW_SWAP && cmd <= VIEW_CLOSE_ALL;
                if (cmd && (!field || window)) {
                    if (repeat && !hotkey_repeat(cmd))
                        return true;
                    if (window)
                        return view_command(cmd);
                    if (!workspace_command(cmd))
                        SendMessageW(app.main, WM_COMMAND, cmd, 0);
                    return true;
                }
            }
            if (!layout && !field && k == VK_RETURN && msg->hwnd == GetDlgItem(editor, 10)) {
                if (!repeat)
                    workspace_command(SPEC);
                return true;
            }
        }
        if (IsDialogMessageW(editor, msg))
            return true;
        TranslateMessage(msg);
        DispatchMessageW(msg);
        return true;
    }
    return false;
}
