#include "desktop.h"
#include <dwmapi.h>
#include <uxtheme.h>

bool copy_text(HWND owner, const char *s) {
    int n = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, s, -1, NULL, 0);
    if (n <= 0 || n > 16 * 1024 * 1024)
        return false;
    HGLOBAL mem = GlobalAlloc(GMEM_MOVEABLE, sizeof(wchar_t) * (size_t)n);
    if (!mem)
        return false;
    wchar_t *ptr = GlobalLock(mem);
    if (!ptr) {
        GlobalFree(mem);
        return false;
    }
    wide(ptr, n, s);
    GlobalUnlock(mem);
    return native_clipboard(owner, CF_UNICODETEXT, mem);
}

#define HEX(c) RGB(((c) >> 16) & 255, ((c) >> 8) & 255, (c) & 255)
static const InterfacePalette light_ui = {
    HEX(0xf0f0f0), HEX(0xffffff), HEX(0xc8c8c8), HEX(0x1a1a1a), HEX(0x6b6b6b), HEX(0xe5f1fb), HEX(0xcce4f7),
    HEX(0x0a64ff), HEX(0xffffff), HEX(0xe1e1e1), HEX(0xffffff), HEX(0xf9f9f9), false};
static const InterfacePalette dark_ui = {
    HEX(0x2b2b2b), HEX(0x333333), HEX(0x3f3f3f), HEX(0xe6e6e6), HEX(0xa0a0a0), HEX(0x3a4a5a), HEX(0x2f4f6f),
    HEX(0x4c9bff), HEX(0x1e1e1e), HEX(0x2b2b2b), HEX(0x262626), HEX(0x2b2b2b), true};
InterfacePalette ui_palette;
static Json *session;
static bool high_contrast;
bool dark_theme(const char *mode, bool system_dark) {
    return SAME(mode, "dark") || (!SAME(mode, "light") && system_dark);
}
static double linear_byte(BYTE value) {
    double c = value / 255.;
    return c <= .03928 ? c / 12.92 : pow((c + .055) / 1.055, 2.4);
}
static COLORREF color_field(Json *o, const char *key, uint32_t fallback) {
    uint32_t value = color(text(o, key), fallback);
    return HEX(value);
}
COLORREF blend_color(COLORREF a, COLORREF b, double opacity) {
    double u = clamp(opacity, 0, 1);
    return RGB(round(GetRValue(a) * (1 - u) + GetRValue(b) * u),
               round(GetGValue(a) * (1 - u) + GetGValue(b) * u),
               round(GetBValue(a) * (1 - u) + GetBValue(b) * u));
}
COLORREF grayscale(COLORREF c) {
    if (c == CLR_INVALID)
        return c;
    int y = (int)round(.299 * GetRValue(c) + .587 * GetGValue(c) + .114 * GetBValue(c));
    return RGB(y, y, y);
}
COLORREF plan_ink(COLORREF base, const PlanPalette *p) {
    if (!p->dark || base == CLR_INVALID)
        return base;
    double r = GetRValue(base) / 255., g = GetGValue(base) / 255., b = GetBValue(base) / 255.;
    double hi = fmax(r, fmax(g, b)), lo = fmin(r, fmin(g, b)), l = (hi + lo) / 2;
    double s = hi == lo ? 0 : (hi - lo) / (1 - fabs(2 * l - 1));
    if (s < .22 && l > .97)
        return p->background;
    double target = s < .22 ? 1 - .92 * l : l < .5 ? fmin(.78, 1 - .85 * l) : fmax(.55, l);
    double scale = hi == lo ? 0 : s * (1 - fabs(2 * target - 1)) / (hi - lo);
    return RGB(round(255 * (target + (r - l) * scale)), round(255 * (target + (g - l) * scale)),
               round(255 * (target + (b - l) * scale)));
}
PlanPalette drawing_colors(Json *prefs) {
    Json *o = get(prefs, "viewColors");
    COLORREF bg = color_field(o, "planBackground", 0xffffff);
    double luminance = .2126 * linear_byte(GetRValue(bg)) + .7152 * linear_byte(GetGValue(bg)) +
                       .0722 * linear_byte(GetBValue(bg));
    PlanPalette p = {bg,
                     blend_color(bg, color_field(o, "selectionLine", 0x0a64ff),
                                 number(o, "selectionLineOpacity", 100) / 100),
                     color_field(o, "selectionFill", 0x0a64ff),
                     color_field(o, "handleFill", 0xffffff),
                     color_field(o, "secondaryHandleFill", 0x00b050),
                     color_field(o, "selectedEdgeHandleFill", 0xff8c00),
                     color_field(o, "referenceGrid", 0xe6e6e6),
                     color_field(o, "referenceGridMajor", 0xd0d0d0),
                     color_field(o, "snap", 0xff00ff),
                     color_field(o, "extension", 0x1e78ff),
                     color_field(o, "crosshair", 0x3c78ff),
                     color_field(o, "reference", 0xe05050),
                     luminance < .18,
                     (int)clamp(round(number(prefs, "handleSize", 4)), 1, 12),
                     clamp(number(o, "selectionFillOpacity", 12) / 100, 0, 1)};
    return p;
}
void drawing_preset(Json *prefs, bool dark) {
    unset(prefs, "viewColors");
    if (dark) {
        Json *o = put(prefs, "viewColors", node(OBJECT));
        setstr(o, "planBackground", "#1e1e1e");
        setstr(o, "referenceGrid", "#2c2c2c");
        setstr(o, "referenceGridMajor", "#3a3a3a");
        setstr(o, "handleFill", "#1e1e1e");
        setstr(o, "selectionLine", "#4c9bff");
        setstr(o, "selectionFill", "#4c9bff");
        setstr(o, "crosshair", "#5a8cff");
        setnum(o, "selectionFillOpacity", 18);
    }
}
bool marquee_match(Bounds r, Bounds b, const char *mode) {
    if (!r.valid || !b.valid)
        return false;
    if (SAME(mode, "intersected"))
        return b.hi.x >= r.lo.x && b.lo.x <= r.hi.x && b.hi.y >= r.lo.y && b.lo.y <= r.hi.y;
    if (SAME(mode, "center"))
        b.lo = b.hi = mul(add(b.lo, b.hi), .5);
    return b.lo.x >= r.lo.x && b.lo.y >= r.lo.y && b.hi.x <= r.hi.x && b.hi.y <= r.hi.y;
}
int handle_radius(void) {
    return (int)clamp(round(number(app.prefs, "handleSize", 4)), 1, 12);
}

void theme_fill(HDC dc, const RECT *r, COLORREF color0) {
    COLORREF old = SetDCBrushColor(dc, color0);
    FillRect(dc, r, (HBRUSH)GetStockObject(DC_BRUSH));
    SetDCBrushColor(dc, old);
}
static bool same_control(HWND h, const wchar_t *name) {
    wchar_t cls[64];
    return GetClassNameW(h, cls, COUNT(cls)) && !_wcsicmp(cls, name);
}

static LRESULT CALLBACK bar_background(HWND h, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR id0, DWORD_PTR user) {
    (void)id0;
    (void)user;
    if (msg == WM_ERASEBKGND && ui_palette.dark) {
        RECT r;
        GetClientRect(h, &r);
        theme_fill((HDC)wp, &r, ui_palette.chrome);
        return TRUE;
    }
    return DefSubclassProc(h, msg, wp, lp);
}
/* Read-only labels may be clipped. Names used for paths, keys or editing
   must keep the all-or-nothing behavior of wide(). */
void wide_label(wchar_t *out, int size, const char *s) {
    if (size < 1 || MultiByteToWideChar(CP_UTF8, 0, s, -1, out, size))
        return;
    int bytes = 0, left = size - 2;
    while (left > 0 && s[bytes]) {
        unsigned char lead = (unsigned char)s[bytes];
        int n = lead < 0xc0 ? 1 : lead < 0xe0 ? 2 : lead < 0xf0 ? 3 : 4;
        int used = n == 4 ? 2 : 1;
        if (left < used)
            break;
        for (int j = 1; j < n; j++)
            if ((s[bytes + j] & 0xc0) != 0x80)
                n = j;
        bytes += n;
        left -= used;
    }
    int k = bytes ? MultiByteToWideChar(CP_UTF8, 0, s, bytes, out, size - 2) : 0;
    if (size > 1)
        out[k++] = 0x2026;
    out[k] = 0;
}
void control_tip(HWND tips, HWND parent, HWND h, const wchar_t *label) {
    if (!tips || !h)
        return;
    TTTOOLINFOW t = {.cbSize = sizeof t,
                     .uFlags = TTF_IDISHWND | TTF_SUBCLASS,
                     .hwnd = parent,
                     .uId = (UINT_PTR)h,
                     .lpszText = (LPWSTR)label};
    SendMessageW(tips, TTM_ADDTOOLW, 0, (LPARAM)&t);
}
void theme_control(HWND h) {
    if (!h)
        return;
    LPCWSTR key = ui_palette.dark ? L"DarkMode_Explorer" : NULL;
    if (same_control(h, WC_TREEVIEWW)) {
        SetWindowTheme(h, key ? key : L"Explorer", NULL);
        TreeView_SetBkColor(h, ui_palette.field);
        TreeView_SetTextColor(h, ui_palette.text);
        TreeView_SetLineColor(h, ui_palette.muted);
    } else if (same_control(h, WC_LISTVIEWW)) {
        SetWindowTheme(h, key ? key : L"Explorer", NULL);
        ListView_SetBkColor(h, ui_palette.field);
        ListView_SetTextBkColor(h, ui_palette.field);
        ListView_SetTextColor(h, ui_palette.text);
        HWND header = ListView_GetHeader(h);
        if (header)
            SetWindowTheme(header, key, NULL);
    } else if (same_control(h, TOOLBARCLASSNAMEW)) {
        SetWindowTheme(h, key, NULL);
        SetWindowSubclass(h, bar_background, 30, 0);
        HWND tip = (HWND)SendMessageW(h, TB_GETTOOLTIPS, 0, 0);
        if (tip)
            SetWindowTheme(tip, key, NULL);
    } else if (same_control(h, STATUSCLASSNAMEW)) {
        SetWindowTheme(h, key, NULL);
    } else if (same_control(h, WC_TABCONTROLW)) {
        LONG_PTR style = GetWindowLongPtrW(h, GWL_STYLE);
        if (ui_palette.dark || h == app.tab)
            style |= TCS_OWNERDRAWFIXED;
        else
            style &= ~(LONG_PTR)TCS_OWNERDRAWFIXED;
        SetWindowLongPtrW(h, GWL_STYLE, style);
        SetWindowTheme(h, key, NULL);
    } else if (same_control(h, L"Edit") || same_control(h, L"ListBox") || same_control(h, L"Button") ||
               same_control(h, L"ComboBox"))
        SetWindowTheme(h, key, NULL);
}
static BOOL CALLBACK include_control(HWND h, LPARAM arg) {
    (void)arg;
    theme_control(h);
    return TRUE;
}

static LRESULT CALLBACK palette_proc(HWND h, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR sid, DWORD_PTR arg) {
    (void)sid;
    (void)arg;
    if (msg == WM_SETTINGCHANGE || msg == WM_SYSCOLORCHANGE) {
        if (h == app.main)
            theme_update();
    }
    if (high_contrast || !ui_palette.dark)
        return DefSubclassProc(h, msg, wp, lp);
    if (msg == WM_CTLCOLORSTATIC || msg == WM_CTLCOLORDLG || msg == WM_CTLCOLORBTN || msg == WM_CTLCOLOREDIT ||
        msg == WM_CTLCOLORLISTBOX) {
        HDC dc = (HDC)wp;
        bool field = msg == WM_CTLCOLOREDIT || msg == WM_CTLCOLORLISTBOX ||
                     (msg == WM_CTLCOLORSTATIC && same_control((HWND)lp, L"Edit"));
        COLORREF bg = field ? ui_palette.field : ui_palette.chrome;
        SetTextColor(dc, lp && !IsWindowEnabled((HWND)lp) ? ui_palette.muted : ui_palette.text);
        SetBkColor(dc, bg);
        SetDCBrushColor(dc, bg);
        return (LRESULT)GetStockObject(DC_BRUSH);
    }
    if (msg == WM_ERASEBKGND) {
        RECT r;
        GetClientRect(h, &r);
        theme_fill((HDC)wp, &r, ui_palette.chrome);
        return TRUE;
    }
    if (msg == WM_NOTIFY) {
        NMHDR *n = (NMHDR *)lp;
        if (n && n->code == NM_CUSTOMDRAW && same_control(n->hwndFrom, TOOLBARCLASSNAMEW)) {
            NMTBCUSTOMDRAW *tb = (NMTBCUSTOMDRAW *)lp;
            if (tb->nmcd.dwDrawStage == CDDS_PREPAINT)
                return CDRF_NOTIFYITEMDRAW;
            if (tb->nmcd.dwDrawStage == CDDS_ITEMPREPAINT) {
                tb->clrText = ui_palette.text;
                tb->clrTextHighlight = ui_palette.text;
                tb->clrBtnHighlight = ui_palette.hover;
                tb->clrBtnFace = ui_palette.chrome;
                tb->clrHighlightHotTrack = ui_palette.hover;
                return TBCDRF_USECDCOLORS | TBCDRF_HILITEHOTTRACK;
            }
        }
    }
    if (msg == WM_DRAWITEM && lp) {
        DRAWITEMSTRUCT *d = (DRAWITEMSTRUCT *)lp;
        if (d->CtlType == ODT_TAB && d->hwndItem != app.tab) {
            bool on = d->itemState & ODS_SELECTED;
            wchar_t title[256] = L"";
            TCITEMW item = {.mask = TCIF_TEXT, .pszText = title, .cchTextMax = COUNT(title)};
            SendMessageW(d->hwndItem, TCM_GETITEMW, d->itemID, (LPARAM)&item);
            RECT r = d->rcItem;
            theme_fill(d->hDC, &r, on ? ui_palette.active : ui_palette.inactive);
            int depth = SaveDC(d->hDC);
            SetBkMode(d->hDC, TRANSPARENT);
            SetTextColor(d->hDC, ui_palette.text);
            DrawTextW(d->hDC, title, -1, &r,
                      DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX);
            if (on) {
                r.bottom = r.top + 2;
                theme_fill(d->hDC, &r, ui_palette.accent);
            }
            RestoreDC(d->hDC, depth);
            return TRUE;
        }
    }
    return DefSubclassProc(h, msg, wp, lp);
}
void theme_apply(HWND h) {
    if (!h)
        return;
    BOOL dark = ui_palette.dark;
    DwmSetWindowAttribute(h, 20, &dark, sizeof dark);
    SetWindowSubclass(h, palette_proc, 30, 0);
    EnumChildWindows(h, include_control, 0);
    RedrawWindow(h, NULL, NULL, RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_FRAME);
}
void theme_update(void) {
    DWORD light = 1, n = sizeof light;
    RegGetValueW(HKEY_CURRENT_USER, L"Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize",
                 L"AppsUseLightTheme", RRF_RT_REG_DWORD, NULL, &light, &n);
    HIGHCONTRASTW contrast = {.cbSize = sizeof contrast};
    high_contrast = SystemParametersInfoW(SPI_GETHIGHCONTRAST, sizeof contrast, &contrast, 0) &&
                    (contrast.dwFlags & HCF_HIGHCONTRASTON);
    ui_palette =
        !high_contrast && dark_theme(text(app.prefs, "interfaceTheme"), light == 0) ? dark_ui : light_ui;
    if (high_contrast) {
        ui_palette.field = GetSysColor(COLOR_WINDOW);
        ui_palette.text = GetSysColor(COLOR_WINDOWTEXT);
        ui_palette.chrome = GetSysColor(COLOR_BTNFACE);
        ui_palette.muted = GetSysColor(COLOR_GRAYTEXT);
    }
    theme_apply(app.main);
}

LRESULT sash_default(HWND h, UINT msg, WPARAM wp, LPARAM lp, bool width) {
    if (msg == WM_SETCURSOR) {
        SetCursor(LoadCursorW(NULL, width ? IDC_SIZEWE : IDC_SIZENS));
        return TRUE;
    }
    if (msg == WM_PAINT) {
        PAINTSTRUCT ps;
        HDC dc = BeginPaint(h, &ps);
        theme_fill(dc, &ps.rcPaint, ui_palette.border);
        EndPaint(h, &ps);
        return 0;
    }
    return DefSubclassProc(h, msg, wp, lp);
}

// Keep the last position and page of each distinct dialog. Limit retained
// entries, including dialogs whose title comes from a plan or a catalog.
Json *dialog_details(const wchar_t *title, bool create) {
    if (!title || !*title)
        return NULL;
    Json *root;
    if (is(app.prefs, "dialogMemory", "session") || is(app.prefs, "dialogMemory", "never")) {
        if (!session && create)
            session = node(OBJECT);
        root = session;
    } else
        root = create ? ensure(app.prefs, "dialogPositions", OBJECT) : get(app.prefs, "dialogPositions");
    if (!root || root->kind != OBJECT)
        return NULL;
    uint64_t hash = 14695981039346656037ULL;
    for (int i = 0; title[i]; i++)
        hash = (hash ^ title[i]) * 1099511628211ULL;
    char key[32];
    snprintf(key, sizeof key, "%016llx", (unsigned long long)hash);
    if (create) {
        if (!get(root, key))
            while (count(root) >= 128)
                remove_at(root, 0);
        return ensure(root, key, OBJECT);
    }
    return get(root, key);
}
Json *dialog_entry(const wchar_t *title, bool create) {
    return is(app.prefs, "dialogMemory", "never") ? NULL : dialog_details(title, create);
}
void theme_dispose(void) {
    drop(session);
    session = NULL;
}
void reset_dialog_memory(void) {
    theme_dispose();
    unset(app.prefs, "dialogPositions");
}
static void dialog_position(HWND h, bool store, bool chooser) {
    if (!h || IsIconic(h) || IsZoomed(h))
        return;
    wchar_t title[256];
    if (!GetWindowTextW(h, title, COUNT(title)))
        return;
    // A chooser and its editor can have the same caption but different layouts.
    wchar_t key[272];
    if (chooser)
        swprintf(key, COUNT(key), L"List/%ls", title);
    Json *entry = dialog_entry(chooser ? key : title, store);
    if (!entry)
        return;
    RECT r;
    GetWindowRect(h, &r);
    if (store) {
        setnum(entry, "x", r.left);
        setnum(entry, "y", r.top);
        setnum(entry, "width", r.right - r.left);
        setnum(entry, "height", r.bottom - r.top);
        setnum(entry, "dpi", window_dpi(h));
        return;
    }
    if (!get(entry, "x") || !get(entry, "y"))
        return;
    bool sizeable = (GetWindowLongPtrW(h, GWL_STYLE) & WS_THICKFRAME) != 0;
    int w = r.right - r.left, h0 = r.bottom - r.top;
    if (sizeable) {
        double ratio = window_dpi(h) / clamp(number(entry, "dpi", 96), 96, 768);
        w = (int)clamp(round(num(entry, "width") * ratio), w, 32768);
        h0 = (int)clamp(round(num(entry, "height") * ratio), h0, 32768);
    }
    int x = (int)clamp(num(entry, "x"), -1e6, 1e6), y = (int)clamp(num(entry, "y"), -1e6, 1e6);
    RECT saved = {x, y, x + w, y + h0};
    MONITORINFO info = {.cbSize = sizeof info};
    if (!GetMonitorInfoW(MonitorFromRect(&saved, MONITOR_DEFAULTTONULL), &info))
        return;
    RECT work = info.rcWork;
    if (sizeable) {
        w = (int)fmin(w, work.right - work.left);
        h0 = (int)fmin(h0, work.bottom - work.top);
    }
    x = (int)fmax(work.left, fmin(x, work.right - w));
    y = (int)fmax(work.top, fmin(y, work.bottom - h0));
    SetWindowPos(h, NULL, x, y, w, h0, SWP_NOZORDER | SWP_NOACTIVATE);
}
typedef struct {
    DLGPROC proc;
    LPARAM arg;
    int resource;
} NativeDialog;
static INT_PTR CALLBACK route_dialog(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    const wchar_t *property_name = L"OpenArchitect.NativeDialog";
    NativeDialog *d = (NativeDialog *)GetPropW(h, property_name);
    if (msg == WM_INITDIALOG) {
        d = (NativeDialog *)lp;
        if (!SetPropW(h, property_name, d)) {
            EndDialog(h, -1);
            return TRUE;
        }
        INT_PTR handled = d->proc(h, msg, wp, d->arg);
        if (IsWindow(h)) {
            theme_apply(h);
            if (d->resource != 204)
                dialog_position(h, false, d->resource == 206);
        }
        return handled;
    }
    if (!d)
        return FALSE;
    if (msg == WM_HELP) {
        int button = d->resource == 222 ? 13 : IDHELP;
        HWND help = GetDlgItem(h, button);
        if (help) {
            SendMessageW(h, WM_COMMAND, MAKEWPARAM(button, BN_CLICKED), (LPARAM)help);
            return TRUE;
        }
    }
    if (msg == WM_DESTROY && d->resource != 204)
        dialog_position(h, true, d->resource == 206);
    if (msg == WM_NCDESTROY)
        RemovePropW(h, property_name);
    return d->proc(h, msg, wp, lp);
}
INT_PTR native_dialog(HINSTANCE instance, LPCWSTR resource, HWND owner, DLGPROC proc, LPARAM arg) {
    NativeDialog d = {proc, arg, IS_INTRESOURCE(resource) ? LOWORD(resource) : 0};
    return native_modal(instance, resource, owner, route_dialog, (LPARAM)&d);
}

void fit_report_columns(HWND grid, const wchar_t *const *titles, const int *weights, int n) {
    RECT r;
    GetClientRect(grid, &r);
    int width = r.right - GetSystemMetricsForDpi(SM_CXVSCROLL, window_dpi(grid)) - 2;
    int total = 0, used = 0, last = 0, existing = Header_GetItemCount(ListView_GetHeader(grid));
    for (int i = 0; i < n; i++)
        total += weights[i];
    if (total <= 0 || width <= 0)
        return;
    for (int i = 0; i < n; i++) {
        used += weights[i];
        int right = MulDiv(width, used, total);
        LVCOLUMNW col = {.mask = LVCF_TEXT | LVCF_WIDTH, .pszText = (wchar_t *)titles[i], .cx = right - last};
        if (i >= existing)
            ListView_InsertColumn(grid, i, &col);
        else
            ListView_SetColumnWidth(grid, i, col.cx);
        last = right;
    }
}
int report_row(HWND grid, const wchar_t *const *cells, int n) {
    LVITEMW item = {.mask = LVIF_TEXT, .iItem = ListView_GetItemCount(grid), .pszText = (wchar_t *)cells[0]};
    int row = ListView_InsertItem(grid, &item);
    if (row >= 0)
        for (int i = 1; i < n; i++)
            ListView_SetItemText(grid, row, i, (wchar_t *)cells[i]);
    return row;
}
HWND report_editor(HWND list, int row, int col, bool combo) {
    HWND h = GetParent(list), header = ListView_GetHeader(list);
    ListView_EnsureVisible(list, row, FALSE);
    RECT bounds, sub, visible0;
    if (!GetClientRect(list, &visible0) || !Header_GetItemRect(header, col, &sub) ||
        !ListView_GetSubItemRect(list, row, col, LVIR_BOUNDS, &bounds))
        return NULL;
    MapWindowPoints(header, list, (POINT *)&sub, 2);
    int offset = sub.left < 0 ? sub.left : sub.right > visible0.right ? sub.right - visible0.right : 0;
    if (offset) {
        ListView_Scroll(list, offset, 0);
        Header_GetItemRect(header, col, &sub);
        MapWindowPoints(header, list, (POINT *)&sub, 2);
    }
    visible0.top = sub.bottom;
    bounds.left = sub.left;
    bounds.right = sub.right;
    if (!IntersectRect(&bounds, &bounds, &visible0))
        return NULL;
    MapWindowPoints(list, h, (POINT *)&bounds, 2);
    DWORD style = WS_CHILD | (combo ? CBS_DROPDOWNLIST | WS_VSCROLL : ES_AUTOHSCROLL);
    HWND edit =
        CreateWindowExW(combo ? 0 : WS_EX_CLIENTEDGE, combo ? L"COMBOBOX" : L"EDIT", L"", style, bounds.left,
                        bounds.top, bounds.right - bounds.left, combo ? 220 : bounds.bottom - bounds.top, h,
                        (HMENU)(INT_PTR)32, app.instance, NULL);
    if (!edit)
        return NULL;
    theme_control(edit);
    SendMessageW(edit, WM_SETFONT, SendMessageW(list, WM_GETFONT, 0, 0), FALSE);
    return edit;
}
void init_dialog_layout(HWND h, DialogLayout *layout, const DialogAnchor *anchors, int count0) {
    RECT r;
    GetClientRect(h, &r);
    layout->size = (SIZE){r.right, r.bottom};
    layout->dpi = window_dpi(h);
    layout->anchors = anchors;
    layout->count = count0 < COUNT(layout->base) ? count0 : COUNT(layout->base);
    for (int i = 0; i < layout->count; i++) {
        RECT *box = layout->base + i;
        GetWindowRect(GetDlgItem(h, anchors[i].id), box);
        MapWindowPoints(HWND_DESKTOP, h, (LPPOINT)box, 2);
    }
}
bool size_dialog(HWND h, DialogLayout *layout, UINT msg, WPARAM wp, LPARAM lp) {
    if (!layout->size.cx || (msg != WM_GETMINMAXINFO && msg != WM_SIZE))
        return false;
    int dpi = window_dpi(h);
    int width = MulDiv(layout->size.cx, dpi, layout->dpi);
    int height = MulDiv(layout->size.cy, dpi, layout->dpi);
    if (msg == WM_GETMINMAXINFO) {
        MINMAXINFO *info = (MINMAXINFO *)lp;
        RECT r = {0, 0, width, height};
        AdjustWindowRectExForDpi(&r, (DWORD)GetWindowLongPtrW(h, GWL_STYLE), FALSE,
                                 (DWORD)GetWindowLongPtrW(h, GWL_EXSTYLE), dpi);
        info->ptMinTrackSize = (POINT){r.right - r.left, r.bottom - r.top};
        return true;
    }
    if (wp == SIZE_MINIMIZED)
        return false;
    RECT r;
    GetClientRect(h, &r);
    int dx = r.right - width, dy = r.bottom - height;
    for (int i = 0; i < layout->count; i++) {
        HWND control = GetDlgItem(h, layout->anchors[i].id);
        RECT box = layout->base[i];
        if (layout->dpi != dpi) {
            box.left = MulDiv(box.left, dpi, layout->dpi);
            box.right = MulDiv(box.right, dpi, layout->dpi);
            box.top = MulDiv(box.top, dpi, layout->dpi);
            box.bottom = MulDiv(box.bottom, dpi, layout->dpi);
        }
        int flags = layout->anchors[i].flags;
        if (flags & GROW_X)
            box.right += dx;
        if (flags & GROW_Y)
            box.bottom += dy;
        OffsetRect(&box, flags & MOVE_X ? dx : 0, flags & MOVE_Y ? dy : 0);
        MoveWindow(control, box.left, box.top, box.right - box.left, box.bottom - box.top, TRUE);
    }
    return true;
}
