#include "desktop.h"
#include <wctype.h>

static const char shapes[] = "circle=Circle|box=Box|bubble=Bubble|hexagon=Hexagon";
static const char arrows[] = "arrow=Filled arrow|open=Open arrow|tick=Tick|dot=Dot|none=None";
static const char alignments[] = "left=Left|center=Center|right=Right";
static const char marker_styles[] = "point=Point|boring=Boring|level=Level|target=Target";
static const char north_styles[] = "classic=Classic|compass=Compass rose|simple=Simple";
static const char *const style_keys[] = {"bold", "italic", "underline"};
static const char *const align_keys[] = {"left", "center", "right"};
typedef struct {
    Json *o, *styles;
    bool overlay;
    HFONT font;
    const char *field;
    bool dirty_style;
} InlineEditor;
static LRESULT CALLBACK note_keys(HWND h, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR subclass, DWORD_PTR data) {
    (void)data;
    if (msg == WM_NCDESTROY)
        RemoveWindowSubclass(h, note_keys, subclass);
    if (msg == WM_KEYDOWN && keydown(VK_CONTROL)) {
        if (wp == VK_RETURN) {
            SendMessageW(GetParent(h), WM_COMMAND, IDOK, 0);
            return 0;
        }
        int code = wp == 'B' ? 11 : wp == 'I' ? 12 : wp == 'U' ? 13 : 0;
        if (code && IsWindowEnabled(GetDlgItem(GetParent(h), code))) {
            SendDlgItemMessageW(GetParent(h), code, BM_CLICK, 0, 0);
            return 0;
        }
    }
    return DefSubclassProc(h, msg, wp, lp);
}
static void editor_font(HWND h, InlineEditor *ed) {
    HFONT old = ed->font;
    ed->font = CreateFontW(-MulDiv(11, (int)GetDpiForWindow(h), 72), 0, 0, 0,
                           IsDlgButtonChecked(h, 11) ? FW_BOLD : FW_NORMAL, IsDlgButtonChecked(h, 12),
                           IsDlgButtonChecked(h, 13), FALSE, DEFAULT_CHARSET, 0, 0, CLEARTYPE_QUALITY,
                           DEFAULT_PITCH, L"Segoe UI");
    SendDlgItemMessageW(h, 16, WM_SETFONT, (WPARAM)ed->font, TRUE);
    if (old)
        DeleteObject(old);
}
static const struct {
    const char *name, *description;
} global_macros[] = {{"date", "Date"},
                     {"date.short", "Short date"},
                     {"date.long", "Long date"},
                     {"time", "Time"},
                     {"file", "Plan file name"},
                     {"floor_name", "Floor name"},
                     {"degree", "Degree symbol"},
                     {"plus_minus", "Plus or minus symbol"},
                     {"diameter", "Diameter symbol"},
                     {"centerline", "Centerline symbol"},
                     {"squared", "Squared symbol"}};
static void insert_macro(HWND h, Json *o, Json *custom, const char *skip) {
    Json *rows = node(ARRAY);
    bool on_sheet = is(o, "kind", "text") && get(o, "fontSize") && !get(o, "levelId");
    if (on_sheet) {
        const char *vars[] = {"page",    "numpages", "sheet_name", "sheet_number", "scale",
                              "project", "address",  "client",     "designer",     "company",
                              "phone",   "date",     "revision",   "notes",        "today"};
        for (int i = 0; i < COUNT(vars); i++) {
            char name[64];
            snprintf(name, sizeof name, "%%%s%%", vars[i]);
            list_row(rows, name, "Filled in on each printed page");
        }
    }
    for (int i = 0; !on_sheet && i < COUNT(global_macros) + count(custom); i++) {
        const char *key = i < COUNT(global_macros) ? global_macros[i].name
                                                   : text(at(custom, i - COUNT(global_macros)), "name");
        if (skip && SAME(key, skip))
            continue;
        if (!valid_macro(key))
            continue;
        char token[260];
        snprintf(token, sizeof token, "%%%s%%", key);
        char *value = expand_with_macros(plan(), o ? text(o, "levelId") : level_id(), token, custom);
        list_row(rows, token, value);
        free(value);
    }
    int k = choose_item(h, L"Insert Text Macro", rows, 0, L"Insert");
    if (k >= 0) {
        wchar_t token[260];
        wide(token, COUNT(token), text(at(rows, k), "label"));
        SendDlgItemMessageW(h, 16, EM_REPLACESEL, TRUE, (LPARAM)token);
    }
    drop(rows);
    SetFocus(GetDlgItem(h, 16));
}
static void overlay_position(HWND h, Json *o) {
    V p = screen(pt(o, "at"));
    POINT origin = {(LONG)clamp(p.x, -1e6, 1e6), (LONG)clamp(p.y, -1e6, 1e6)};
    ClientToScreen(app.canvas, &origin);
    RECT rect, edit;
    GetWindowRect(h, &rect);
    GetWindowRect(GetDlgItem(h, 16), &edit);
    MONITORINFO m = {.cbSize = sizeof(MONITORINFO)};
    if (GetMonitorInfoW(MonitorFromPoint(origin, MONITOR_DEFAULTTONEAREST), &m)) {
        int x = (int)clamp(origin.x - edit.left + rect.left, m.rcWork.left,
                           m.rcWork.right - (rect.right - rect.left));
        int y = (int)clamp(origin.y - edit.top + rect.top, m.rcWork.top,
                           m.rcWork.bottom - (rect.bottom - rect.top));
        SetWindowPos(h, NULL, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER);
    }
}
static bool write_multiline(HWND input, const char *src, int limit) {
    int n = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, src, -1, NULL, 0);
    if (!n || n > limit + 1)
        return false;
    wchar_t *w = resize(NULL, (size_t)n * sizeof *w), *crlf = resize(NULL, (size_t)n * 2 * sizeof *w);
    wide(w, n, src);
    int j = 0;
    for (int i = 0; w[i]; i++) {
        if (w[i] == L'\n' && (!i || w[i - 1] != L'\r'))
            crlf[j++] = L'\r';
        crlf[j++] = w[i];
    }
    crlf[j] = 0;
    bool ok = SetWindowTextW(input, crlf) != 0;
    free(w);
    free(crlf);
    return ok;
}
static bool read_text(HWND h, InlineEditor *ed) {
    int n = GetWindowTextLengthW(GetDlgItem(h, 16));
    wchar_t *w = resize(NULL, ((size_t)n + 1) * sizeof *w);
    GetDlgItemTextW(h, 16, w, n + 1);
    int j = 0;
    bool any = false;
    for (int i = 0; i < n && w[i]; i++) {
        if (w[i] == L'\r' && w[i + 1] == L'\n')
            continue;
        w[j++] = w[i];
        if (!iswspace(w[i]))
            any = true;
    }
    w[j] = 0;
    bool section = is(ed->o, "kind", "section-text");
    if (!any && (is(ed->o, "kind", "text") || is(ed->o, "kind", "note") || section)) {
        free(w);
        SetDlgItemTextW(h, 17, L"Enter some text or choose Cancel.");
        return false;
    }
    int need = WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, w, -1, NULL, 0, NULL, NULL);
    if (section && need > 4097) {
        free(w);
        SetDlgItemTextW(h, 17, L"Section text is limited to 4,096 UTF-8 bytes.");
        return false;
    }
    if (!need || j > NOTE_MAX_TEXT) {
        free(w);
        SetDlgItemTextW(h, 17, L"Text is too long or contains an invalid character.");
        return false;
    }
    char *buf = resize(NULL, (size_t)need);
    WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, w, -1, buf, need, NULL, NULL);
    free(w);
    setstr(ed->o, ed->field, buf);
    free(buf);
    if (is(ed->o, "kind", "text")) {
        int index = (int)SendDlgItemMessageW(h, 10, CB_GETCURSEL, 0, 0);
        Json *style = at(ed->styles, index);
        if (style && ed->dirty_style) {
            setstr(ed->o, "style", id(style));
            setnum(ed->o, "size", number(style, "size", 6));
            unset(ed->o, "color");
            unset(ed->o, "fill");
        }
        int align = (int)SendDlgItemMessageW(h, 14, CB_GETCURSEL, 0, 0);
        if (align >= 0 && align < 3)
            setstr(ed->o, "align", align_keys[align]);
        for (int k = 0; k < 3; k++) {
            bool state = IsDlgButtonChecked(h, 11 + k) != 0;
            if (state == flag(style, style_keys[k]))
                unset(ed->o, style_keys[k]);
            else
                setbool(ed->o, style_keys[k], state);
        }
    }
    return true;
}
static INT_PTR CALLBACK inline_dialog(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    InlineEditor *ed = (InlineEditor *)GetWindowLongPtrW(h, DWLP_USER);
    if (msg == WM_INITDIALOG) {
        ed = (InlineEditor *)lp;
        SetWindowLongPtrW(h, DWLP_USER, lp);
        Json *o = ed->o, *st = note_style(plan(), o);
        bool text0 = is(o, "kind", "text");
        if (!ed->styles)
            st = NULL;
        if (!text0)
            SetWindowTextW(h, L"Edit Annotation");
        if (is(o, "kind", "section-text")) {
            SetWindowTextW(h, L"Text in Section");
            EnableWindow(GetDlgItem(h, 15), FALSE);
        }
        for (int i = 10; i <= 14; i++)
            EnableWindow(GetDlgItem(h, i), text0 && (i != 10 || ed->styles));
        EACH (ed->styles, i) {
            Json *style = at(ed->styles, i);
            wchar_t title[256];
            wide(title, COUNT(title), text(style, "name"));
            SendDlgItemMessageW(h, 10, CB_ADDSTRING, 0, (LPARAM)title);
            if (style == st)
                SendDlgItemMessageW(h, 10, CB_SETCURSEL, i, 0);
        }
        const wchar_t *labels[] = {L"Left", L"Center", L"Right"};
        for (int i = 0; i < 3; i++) {
            SendDlgItemMessageW(h, 14, CB_ADDSTRING, 0, (LPARAM)labels[i]);
            if (i == 0 || is(o, "align", align_keys[i]))
                SendDlgItemMessageW(h, 14, CB_SETCURSEL, i, 0);
            CheckDlgButton(h, 11 + i,
                           option(o, style_keys[i], flag(st, style_keys[i])) ? BST_CHECKED : BST_UNCHECKED);
        }
        HWND input = GetDlgItem(h, 16);
        if (!write_multiline(input, text(o, ed->field), NOTE_MAX_TEXT)) {
            EndDialog(h, -2);
            return TRUE;
        }
        SendMessageW(input, EM_SETLIMITTEXT, NOTE_MAX_TEXT * 2, 0);
        SetWindowSubclass(input, note_keys, 1, 0);
        editor_font(h, ed);
        if (ed->overlay && app.canvas)
            overlay_position(h, o);
        SetFocus(input);
        SendMessageW(input, EM_SETSEL, 0, -1);
        return FALSE;
    }
    if (!ed)
        return FALSE;
    if (msg == WM_COMMAND) {
        int cmd = LOWORD(wp);
        if (cmd == IDCANCEL) {
            EndDialog(h, 0);
            return TRUE;
        }
        if (cmd == IDOK) {
            if (read_text(h, ed))
                EndDialog(h, 1);
            return TRUE;
        }
        if (cmd == 15) {
            insert_macro(h, ed->o, get(settings(plan()), "textMacros"), NULL);
            return TRUE;
        }
        if (cmd == 10 && HIWORD(wp) == CBN_SELCHANGE) {
            Json *style = at(ed->styles, (int)SendDlgItemMessageW(h, 10, CB_GETCURSEL, 0, 0));
            for (int i = 0; i < 3; i++)
                CheckDlgButton(h, 11 + i, flag(style, style_keys[i]) ? BST_CHECKED : BST_UNCHECKED);
            ed->dirty_style = true;
            editor_font(h, ed);
            return TRUE;
        }
        if (cmd >= 11 && cmd <= 13) {
            editor_font(h, ed);
            SetFocus(GetDlgItem(h, 16));
            return TRUE;
        }
    }
    return FALSE;
}
bool edit_note_text(HWND owner, Json *o, bool in_place) {
    InlineEditor ed = {.o = o,
                       .styles = get(o, "fontSize") && !get(o, "levelId") ? NULL : note_styles(plan()),
                       .overlay = in_place,
                       .field = is(o, "kind", "note-schedule") ? "title"
                                : is(o, "kind", "cloud")       ? "tag"
                                                               : "text"};
    INT_PTR result = native_dialog(app.instance, MAKEINTRESOURCEW(208), owner ? owner : app.main, inline_dialog,
                                   (LPARAM)&ed);
    if (ed.font)
        DeleteObject(ed.font);
    if (result == -2)
        notice(L"This text exceeds the editor limit of 32,767 characters.");
    return result == 1;
}
bool note_inline(Json *o) {
    if (!o || !SAME(entity_group(plan(), o), "annotations") || is(o, "kind", "north") || is(o, "kind", "arrow"))
        return false;
    if (edit_note_text(NULL, o, true))
        changed(true);
    return true;
}

static bool edit_fields(Json *o) {
    Json *draft = copy(o), *style = note_style(plan(), o);
    bool text0 = is(o, "kind", "text"), north = is(o, "kind", "north"), mark = is(o, "kind", "marker"),
         flag0 = is(o, "kind", "note"), schedule = is(o, "kind", "note-schedule"),
         callout = is(o, "kind", "callout"), cloud = is(o, "kind", "cloud"), arrow = is(o, "kind", "arrow"),
         label = is(o, "kind", "label");
    if (!text0 && !north && !mark && !flag0 && !schedule && !callout && !cloud && !arrow && !label) {
        drop(draft);
        return false;
    }
    Json *types = node(ARRAY), *pages = node(ARRAY);
    if (schedule)
        list_row(types, "All note types", NULL);
    Json *t = note_types(plan());
    EACH (t, i)
        push(types, copy(at(t, i)));
    list_row(pages, "No linked sheet", NULL);
    Json *sheets = property(plan(), "layout.sheets");
    EACH (sheets, i) {
        char name[200];
        snprintf(name, sizeof name, "%d  %s", i + 1, text(at(sheets, i), "name"));
        setstr(list_row(pages, name, NULL), "id", id(at(sheets, i)));
    }
    Setting f[40];
    int n = 0;
    if (!north && !arrow) {
        const char *key = cloud ? "tag" : schedule ? "title" : "text";
        const char *body = text(o, key);
        if (strlen(body) < 1024 && !strchr(body, '\n') && !strchr(body, '\r'))
            f[n++] = (Setting){L"General", key,
                               cloud             ? L"Revision tag"
                               : schedule        ? L"Title"
                               : callout || mark ? L"Upper text"
                                                 : L"Text",
                               LABEL};
        f[n++] = (Setting){L"General", "_editBody", L"Open text editor after OK", CHECK_BOX};
    }
    if (!cloud)
        f[n++] = (Setting){
            L"General", "size", arrow ? L"Arrow size" : north || mark ? L"Symbol size" : L"Text height",
            POSITIVE,   6,      .1,
            1200};
    if (get(o, "at")) {
        f[n++] = (Setting){L"General", "at.x", L"Position X", DISTANCE};
        f[n++] = (Setting){L"General", "at.y", L"Position Y", DISTANCE};
    }
    f[n++] = (Setting){
        L"General", "color", L"Color", HEX_COLOR,
        0,          0,       0,        text0 && *text(style, "color") ? text(style, "color") : "#22211e"};
    f[n++] = (Setting){L"General", "layer", L"Layer", LABEL, 0, 0, 0, note_layer(o)};
    if (text0) {
        f[n++] = (Setting){L"General", "angle", L"Angle (degrees)", DEGREES};
        f[n++] = (Setting){L"Formatting", "style", L"Text style", CHOICE, 0, 0, 0, NULL, note_styles(plan())};
        f[n++] = (Setting){L"Formatting", "align", L"Alignment", CHOICE, 0, 0, 0, alignments};
        f[n++] = (Setting){L"Formatting", "bold", L"Bold", CHECK_BOX, flag(style, "bold")};
        f[n++] = (Setting){L"Formatting", "italic", L"Italic", CHECK_BOX, flag(style, "italic")};
        f[n++] = (Setting){L"Formatting", "underline", L"Underline", CHECK_BOX, flag(style, "underline")};
        f[n++] = (Setting){L"Formatting", "fill", L"Background color", HEX_COLOR, 0, 0, 0, text(style, "fill")};
        f[n++] = (Setting){L"Formatting", "border", L"Border", CHECK_BOX};
        f[n++] = (Setting){L"Formatting", "rich", L"Wrap in a box", CHECK_BOX};
        f[n++] = (Setting){L"Formatting", "width", L"Box width", POSITIVE, 96, 1, 12000};
        Json *leaders = get(o, "leaders");
        if (count(leaders)) {
            setstr(draft, "_head", text(at(leaders, 0), "head"));
            setbool(draft, "_curved", flag(at(leaders, 0), "curved"));
            f[n++] = (Setting){L"Leaders", "_head", L"Arrowhead", CHOICE, 0, 0, 0, arrows};
            f[n++] = (Setting){L"Leaders", "_curved", L"Curved leaders", CHECK_BOX};
        }
    }
    if (north) {
        setnum(draft, "_north", num(settings(plan()), "northAngle"));
        f[n++] = (Setting){L"North", "_north", L"Clockwise from up (degrees)", REAL_VALUE, 0, -360, 360};
        f[n++] = (Setting){L"North", "style", L"Style", CHOICE, 0, 0, 0, north_styles};
    }
    if (callout || mark)
        f[n++] = (Setting){L"Symbol", "lower", L"Lower text", LABEL};
    if (mark) {
        f[n++] = (Setting){L"Symbol", "style", L"Symbol", CHOICE, 0, 0, 0, marker_styles};
        f[n++] = (Setting){L"Symbol", "length", L"Level line length", POSITIVE, 48, .1, 12000};
    }
    if (callout) {
        f[n++] = (Setting){L"Symbol", "shape", L"Shape", CHOICE, 0, 0, 0, shapes};
        f[n++] = (Setting){L"Symbol", "bold", L"Bold", CHECK_BOX};
        f[n++] = (Setting){L"Symbol", "_showHat", L"Show direction pointer", CHECK_BOX, get(o, "hat") != NULL};
        f[n++] = (Setting){L"Symbol", "hat", L"Pointer angle (degrees)", DEGREES};
        f[n++] = (Setting){L"Symbol", "linkPage", L"Link lower text to sheet", CHOICE, 0, 0, 0, NULL, pages};
    }
    if (callout || label || flag0) {
        f[n++] = (Setting){L"Leader", "tip.x", L"Tip X", DISTANCE};
        f[n++] = (Setting){L"Leader", "tip.y", L"Tip Y", DISTANCE};
        if (!flag0)
            f[n++] = (Setting){L"Leader", "arrow", L"Arrowhead", CHOICE, 0, 0, 0, arrows};
    }
    if (flag0 || schedule)
        f[n++] = (Setting){L"Notes", "type", L"Note type", CHOICE, 0, 0, 0, NULL, types};
    if (flag0)
        f[n++] = (Setting){L"Notes", "num", L"Number (0 for automatic)", INTEGER, 0, 0, 999999};
    if (schedule)
        f[n++] = (Setting){L"Notes", "allFloors", L"Include all floors", CHECK_BOX};
    if (cloud || arrow)
        f[n++] = (Setting){L"General", "weight", L"Line weight", REAL_VALUE, 1, .1, 24};
    if (cloud)
        f[n++] = (Setting){L"General", "arc", L"Scallop length", POSITIVE, 15, .1, 1200};
    if (arrow) {
        f[n++] = (Setting){L"General", "head", L"Head", CHOICE, 0, 0, 0, arrows};
        f[n++] = (Setting){L"General", "tail", L"Tail", CHOICE, 4, 0, 0, arrows};
        f[n++] = (Setting){L"General", "curved", L"Curved path", CHECK_BOX};
    }
    Inspector ui = {L"Annotation Specification", draft, f, n};
    bool ok = inspect_settings(&ui);
    if (ok && (flag(draft, "_editBody") || ((flag0 || text0 || callout) && !*text(draft, "text"))))
        ok = edit_note_text(NULL, draft, true);
    if (ok) {
        if (north)
            setnum(settings(plan()), "northAngle", fmod(360 + num(draft, "_north"), 360));
        if (callout) {
            if (!option(draft, "_showHat", get(o, "hat") != NULL)) {
                unset(o, "hat");
                unset(draft, "hat");
            } else if (!get(draft, "hat"))
                setnum(draft, "hat", 0);
        }
        if (text0) {
            if (flag(draft, "rich") && !get(draft, "width"))
                setnum(draft, "width", 96);
            if (!is(o, "style", text(draft, "style")) && num(o, "size") == num(draft, "size"))
                setnum(draft, "size", number(note_style(plan(), draft), "size", 6));
            Json *leaders = get(draft, "leaders");
            EACH (leaders, i) {
                setstr(at(leaders, i), "head", text(draft, "_head"));
                setbool(at(leaders, i), "curved", flag(draft, "_curved"));
            }
        }
        const char *temp[] = {"_editBody", "_showHat", "_north", "_head", "_curved"};
        for (int i = 0; i < COUNT(temp); i++)
            unset(draft, temp[i]);
        merge_fields(o, draft);
    }
    drop(types);
    drop(pages);
    drop(draft);
    return ok;
}
bool note_spec(Json *o) {
    if (!o || !SAME(entity_group(plan(), o), "annotations"))
        return false;
    if (edit_fields(o))
        changed(true);
    return true;
}

void annotation_default_page(const wchar_t *page) {
    Json *cfg = get(settings(plan()), "textDefaults"), *draft = cfg ? copy(cfg) : node(OBJECT);
    const Setting f[] = {{L"Text", "style", L"Style", CHOICE, 0, 0, 0, NULL, note_styles(plan())},
                         {L"Text", "align", L"Alignment", CHOICE, 0, 0, 0, alignments},
                         {L"Text", "richWidth", L"Rich text width", POSITIVE, 96, 6, 2400},
                         {L"Symbols", "arrow", L"Arrowhead", CHOICE, 0, 0, 0, arrows},
                         {L"Symbols", "calloutShape", L"Callout shape", CHOICE, 0, 0, 0, shapes},
                         {L"Symbols", "markerStyle", L"Marker style", CHOICE, 0, 0, 0, marker_styles},
                         {L"Symbols", "northStyle", L"North pointer", CHOICE, 0, 0, 0, north_styles},
                         {L"Symbols", "northSize", L"North pointer size", POSITIVE, 48, 6, 600},
                         {L"Symbols", "cloudArc", L"Revision cloud scallop length", POSITIVE, 15, .1, 1200}};
    Inspector ui = {L"Text and Annotation Defaults", draft, f, COUNT(f), NULL, page};
    if (inspect_settings(&ui)) {
        setnum(draft, "size", number(find_id(note_styles(plan()), text(draft, "style")), "size", 6));
        put(settings(plan()), "textDefaults", copy(draft));
        changed(true);
    }
    drop(draft);
}
typedef struct {
    Json *macros, *annotations;
    bool dirty, global, loading;
} MacroManager;

typedef struct {
    MacroManager *manager;
    Json *draft;
    int index;
    bool duplicate;
} MacroEdit;

static bool known_name(Json *list, int skip, const char *name) {
    for (int k = 0; k < COUNT(global_macros); k++)
        if (SAME(name, global_macros[k].name))
            return true;
    EACH (list, j)
        if (j != skip && is(at(list, j), "name", name))
            return true;
    return false;
}
static INT_PTR CALLBACK macro_edit(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    MacroEdit *e = (MacroEdit *)GetWindowLongPtrW(h, DWLP_USER);
    if (msg == WM_INITDIALOG) {
        e = (MacroEdit *)lp;
        SetWindowLongPtrW(h, DWLP_USER, lp);
        SetWindowTextW(h, e->index >= 0  ? L"Edit Text Macro"
                          : e->duplicate ? L"Copy Text Macro"
                                         : L"New Text Macro");
        wchar_t name[256];
        wide(name, COUNT(name), text(e->draft, "name"));
        SendDlgItemMessageW(h, 10, EM_SETLIMITTEXT, 256, 0);
        SetDlgItemTextW(h, 10, name);
        SendDlgItemMessageW(h, 16, EM_SETLIMITTEXT, NOTE_MAX_TEXT * 2, 0);
        if (!write_multiline(GetDlgItem(h, 16), text(e->draft, "value"), NOTE_MAX_TEXT)) {
            EndDialog(h, -2);
            return TRUE;
        }
        SetDlgItemTextW(h, 17,
                        L"Use %name% in plan text and other macros. Renaming a macro updates its uses "
                        L"throughout the plan.");
        return TRUE;
    }
    if (!e || msg != WM_COMMAND)
        return FALSE;
    Json *list = e->manager->macros;
    switch (LOWORD(wp)) {
    case IDCANCEL:
        EndDialog(h, IDCANCEL);
        return TRUE;
    case 15:
        insert_macro(h, NULL, list, e->index >= 0 ? text(at(list, e->index), "name") : NULL);
        return TRUE;
    case IDOK: {
        wchar_t name[257];
        GetDlgItemTextW(h, 10, name, COUNT(name));
        wchar_t *from = name;
        while (iswspace(*from))
            from++;
        size_t n = wcslen(from);
        while (n && iswspace(from[n - 1]))
            from[--n] = 0;
        char key[256];
        const wchar_t *error = NULL;
        if (!WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, from, -1, key, sizeof key, NULL, NULL) ||
            !valid_macro(key))
            error = L"Start with a letter or underscore. Use letters, numbers, dots and underscores, up to 255 "
                    L"characters.";
        else if (known_name(list, e->index, key))
            error = L"A macro already uses that name.";
        if (error) {
            SetDlgItemTextW(h, 17, error);
            SetFocus(GetDlgItem(h, 10));
            SendDlgItemMessageW(h, 10, EM_SETSEL, 0, -1);
            return TRUE;
        }
        InlineEditor editor = {.o = e->draft, .field = "value"};
        if (!read_text(h, &editor))
            return TRUE;
        setstr(e->draft, "name", key);
        if (e->index >= 0) {
            Json *old = at(list, e->index);
            const char *prev = text(old, "name");
            list->child[e->index] = e->draft;
            if (valid_macro(prev) && !SAME(prev, key)) {
                if (!e->manager->annotations)
                    e->manager->annotations = copy(get(plan(), "annotations"));
                if (!rename_macro(e->manager->annotations, list, prev, key)) {
                    list->child[e->index] = old;
                    SetDlgItemTextW(h, 17, L"This name makes a reference too long. Try a shorter name.");
                    return TRUE;
                }
            }
            drop(old);
        } else
            push(list, e->draft);
        e->draft = NULL;
        e->manager->dirty = true;
        EndDialog(h, IDOK);
        return TRUE;
    }
    }
    return FALSE;
}
static int macro_index(HWND h) {
    int k = (int)SendDlgItemMessageW(h, 11, LB_GETCURSEL, 0, 0);
    return k < 0 ? -1 : (int)SendDlgItemMessageW(h, 11, LB_GETITEMDATA, k, 0);
}
static void macro_preview(HWND h, MacroManager *m) {
    int i = macro_index(h);
    bool global = m->global;
    Json *entry = global ? NULL : at(m->macros, i);
    bool valid = global ? i >= 0 && i < COUNT(global_macros) : entry != NULL;
    bool room = count(m->macros) < 1024;
    EnableWindow(GetDlgItem(h, 15), !global && room);
    EnableWindow(GetDlgItem(h, 16), !global && valid);
    EnableWindow(GetDlgItem(h, 17), !global && valid && room);
    EnableWindow(GetDlgItem(h, 18), !global && valid);
    SetDlgItemTextW(h, 12, global ? L"Description" : L"Macro value");
    if (!valid) {
        SetDlgItemTextW(h, 13, L"Choose New to create a text macro.");
        SetDlgItemTextW(h, 14, L"");
        return;
    }
    const char *name = global ? global_macros[i].name : text(entry, "name");
    const char *value = global ? global_macros[i].description : text(entry, "value");
    char key[260];
    snprintf(key, sizeof key, "%%%s%%", name);
    char *expanded = expand_with_macros(plan(), level_id(), key, global ? NULL : m->macros);
    if (!write_multiline(GetDlgItem(h, 13), value, NOTE_MAX_TEXT))
        SetDlgItemTextW(h, 13, L"Value exceeds the text editor limit.");
    if (!write_multiline(GetDlgItem(h, 14), expanded, 4 * NOTE_MAX_TEXT))
        SetDlgItemTextW(h, 14, L"Value exceeds the preview limit.");
    free(expanded);
}
static void macro_list(HWND h, MacroManager *m, int selected0) {
    HWND list = GetDlgItem(h, 11);
    m->loading = true;
    SendMessageW(list, WM_SETREDRAW, FALSE, 0);
    SendMessageW(list, LB_RESETCONTENT, 0, 0);
    int n = m->global ? COUNT(global_macros) : count(m->macros);
    for (int i = 0; i < n; i++) {
        const char *key = m->global ? global_macros[i].name : text(at(m->macros, i), "name");
        wchar_t name[256];
        wide(name, COUNT(name), key);
        int k = (int)SendMessageW(list, LB_ADDSTRING, 0, (LPARAM)(*name ? name : L"(Unnamed)"));
        if (k >= 0)
            SendMessageW(list, LB_SETITEMDATA, k, i);
    }
    int select = 0;
    if (selected0 >= 0)
        for (int i = 0; i < n; i++)
            if (SendMessageW(list, LB_GETITEMDATA, i, 0) == selected0) {
                select = i;
                break;
            }
    SendMessageW(list, LB_SETCURSEL, select, 0);
    SendMessageW(list, WM_SETREDRAW, TRUE, 0);
    InvalidateRect(list, NULL, TRUE);
    m->loading = false;
    macro_preview(h, m);
}
static void edit_macro(HWND h, MacroManager *m, int cmd) {
    int index = cmd == 15 ? -1 : macro_index(h);
    Json *list = m->macros, *source = at(list, index);
    if ((cmd != 15 && !source) || (cmd != 16 && count(list) >= 1024))
        return;
    MacroEdit e = {.manager = m,
                   .draft = source ? copy(source) : node(OBJECT),
                   .index = cmd == 16 ? index : -1,
                   .duplicate = cmd == 17};
    if (cmd != 16) {
        char name[256];
        for (int suffix = source ? 2 : 1;; suffix++) {
            format_utf8(name, sizeof name, "%.240s_%d",
                        source && valid_macro(text(source, "name")) ? text(source, "name") : "macro", suffix);
            if (!known_name(list, -1, name))
                break;
        }
        setstr(e.draft, "name", name);
    }
    INT_PTR result = native_dialog(app.instance, MAKEINTRESOURCEW(232), h, macro_edit, (LPARAM)&e);
    drop(e.draft);
    if (result == -2)
        notice(L"This macro is too long to edit.");
    if (result == IDOK)
        macro_list(h, m, cmd == 16 ? index : count(list) - 1);
}

static INT_PTR CALLBACK macro_dialog(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    MacroManager *m = (MacroManager *)GetWindowLongPtrW(h, DWLP_USER);
    if (msg == WM_INITDIALOG) {
        m = (MacroManager *)lp;
        SetWindowLongPtrW(h, DWLP_USER, lp);
        SendDlgItemMessageW(h, 10, CB_ADDSTRING, 0, (LPARAM)L"User Defined");
        SendDlgItemMessageW(h, 10, CB_ADDSTRING, 0, (LPARAM)L"Global");
        SendDlgItemMessageW(h, 10, CB_SETCURSEL, 0, 0);
        macro_list(h, m, -1);
        return TRUE;
    }
    if (!m || m->loading || msg != WM_COMMAND)
        return FALSE;
    int cmd = LOWORD(wp), code = HIWORD(wp);
    if (cmd == IDOK || cmd == IDCANCEL) {
        EndDialog(h, cmd);
        return TRUE;
    }
    if (cmd == IDHELP) {
        native_prompt(h,
                      L"Type %name% in text, a callout, a marker or a note to display a macro's current value. "
                      L"User Defined macros are saved with the plan. Global macros include dates, file names, "
                      L"floor names and symbols. Select a macro to see its expansion before inserting it.",
                      L"Help for Text Macro Management", MB_OK | MB_ICONINFORMATION);
        return TRUE;
    }
    if (cmd == 10 && code == CBN_SELCHANGE) {
        m->global = SendDlgItemMessageW(h, 10, CB_GETCURSEL, 0, 0) == 1;
        macro_list(h, m, -1);
        return TRUE;
    }
    if (cmd == 11 && code == LBN_SELCHANGE) {
        macro_preview(h, m);
        return TRUE;
    }
    if (m->global)
        return FALSE;
    if (cmd == 11 && code == LBN_DBLCLK)
        cmd = 16;
    if (cmd >= 15 && cmd <= 17) {
        edit_macro(h, m, cmd);
        return TRUE;
    }
    if (cmd == 18) {
        int k = macro_index(h);
        if (k >= 0) {
            remove_at(m->macros, k);
            m->dirty = true;
            macro_list(h, m, k);
        }
        return TRUE;
    }
    return FALSE;
}
static void manage_macros(void) {
    Json *s = settings(plan()), *macros = get(s, "textMacros");
    if (count(macros) > 1024) {
        notice(L"This plan exceeds the 1,024 macro editor limit.");
        return;
    }
    MacroManager m = {.macros = macros && macros->kind == ARRAY ? copy(macros) : node(ARRAY)};
    if (native_dialog(app.instance, MAKEINTRESOURCEW(231), app.main, macro_dialog, (LPARAM)&m) == IDOK &&
        m.dirty) {
        if (count(m.macros)) {
            put(s, "textMacros", m.macros);
            m.macros = NULL;
        } else
            unset(s, "textMacros");
        Json *notes = get(plan(), "annotations");
        const char *keys[] = {"text", "lower", "tag", "title"};
        EACH (m.annotations, i) {
            Json *src = at(m.annotations, i), *dest = at(notes, i);
            for (int k = 0; k < COUNT(keys); k++) {
                const char *field = keys[k];
                if (get(src, field) && !SAME(text(src, field), text(dest, field)))
                    setstr(dest, field, text(src, field));
            }
        }
        changed(true);
    }
    drop(m.annotations);
    drop(m.macros);
}
typedef struct {
    Inspector *ui;
    Json *list;
    bool used;
} TextStyleEdit;
static void style_changed(HWND h, Json *edits, void *context) {
    TextStyleEdit *e = context;
    Json *draft = e->ui->target;
    bool removing = flag(edits, "_remove");
    if (get(draft, "_fill"))
        enable_inspector_field(h, "fill", !removing && option(edits, "_fill", flag(draft, "_fill")));
    e->ui->validation_error = NULL;
    if (removing) {
        if (e->used)
            e->ui->validation_error = L"Notes use this type. Change their type first.";
        return;
    }
    Json *source = get(edits, "name") ? edits : draft;
    const char *name = trim_field(source, "name");
    if (!*name)
        e->ui->validation_error = L"Enter a name.";
    EACH (e->list, i) {
        Json *entry = at(e->list, i);
        if (entry != draft && is(entry, "name", name)) {
            e->ui->validation_error = L"Enter a unique name.";
            break;
        }
    }
}
static bool name_taken(Json *list, const char *name) {
    EACH (list, i)
        if (is(at(list, i), "name", name))
            return true;
    return false;
}
static void style_name(Json *list, Json *entry, const char *base, bool duplicate) {
    char code[4096];
    size_t n = strnlen(base, 4050);
    while (n && ((unsigned char)base[n] & 0xc0) == 0x80)
        n--;
    for (int k = 1;; k++) {
        if (k == 1)
            format_utf8(code, sizeof code, "%.*s%s", (int)n, base, duplicate ? " copy" : "");
        else
            format_utf8(code, sizeof code, "%.*s%s %d", (int)n, base, duplicate ? " copy" : "", k);
        if (!name_taken(list, code))
            break;
    }
    setstr(entry, "name", code);
}
static void remember_note_entry(const char *key, const char *value) {
    if (*value && strlen(value) <= 256)
        setstr(app.prefs, key, value);
    else
        unset(app.prefs, key);
}
static void note_manager(int cmd) {
    bool style = cmd == NOTE_STYLES;
    const wchar_t *title = style ? L"Text Styles" : L"Note Types";
    const char *key = style ? "textStyles" : "noteTypes";
    const char *pref = style ? "annoEditTextStyle" : "annoEditNoteType";
    Json *s = settings(plan()), *src = style ? note_styles(plan()) : note_types(plan());
    Json *list = src ? copy(src) : node(ARRAY), *rows = node(ARRAY);
    int initial = count(list) ? 1 : 0;
    list_row(rows, style ? "Add a style" : "Add a note type", NULL);
    EACH (list, i) {
        Json *entry = at(list, i);
        list_row(rows, text(entry, "name"), text(entry, style ? "color" : "shape"));
        if (is(app.prefs, pref, id(entry)))
            initial = i + 1;
    }
    int copy_index = count(rows);
    if (style) {
        list_row(rows, "Copy a text style...", "Choose an existing style as a starting point.");
        list_row(rows, "Restore Standard Styles", "Restore the supplied text styles and keep custom styles.");
    }
    int choice = choose_item(NULL, title, rows, initial, L"Edit");
    if (style && choice == copy_index + 1) {
        Json *standard = property(app.lib.data, "annotation.styles");
        Json *result = copy(standard);
        EACH (list, j)
            if (!find_id(standard, id(at(list, j))))
                push(result, copy(at(list, j)));
        if (count(result) > 1024) {
            drop(result);
            notice(L"Remove a custom style before restoring the standard styles.");
        } else {
            put(s, key, result);
            changed(true);
        }
        drop(rows);
        drop(list);
        return;
    }
    Json *source = NULL;
    if (style && choice == copy_index) {
        remove_at(rows, copy_index + 1);
        remove_at(rows, copy_index);
        remove_at(rows, 0);
        int k = choose_item(NULL, L"Copy Text Style", rows, initial - 1, L"Copy");
        source = at(list, k);
        choice = source ? 0 : -1;
    }
    drop(rows);
    if (choice < 0 || (!choice && count(list) >= 1024)) {
        if (choice == 0)
            notice(L"This list already contains 1,024 entries.");
        drop(list);
        return;
    }
    Json *draft = choice ? at(list, choice - 1) : (source ? copy(source) : node(OBJECT));
    if (!choice) {
        char code[64];
        for (int k = 1;; k++) {
            snprintf(code, sizeof code, "%s-%d", style ? "text" : "note", k);
            if (!find_id(list, code))
                break;
        }
        setstr(draft, "id", code);
        style_name(list, draft,
                   source  ? text(source, "name")
                   : style ? "New Style"
                           : "New Type",
                   source != NULL);
        if (!source) {
            if (style)
                setnum(draft, "size", 6);
            else
                setstr(draft, "shape", "hexagon");
        }
        push(list, draft);
    }
    Setting f[10] = {{L"General", "name", L"Name", LABEL}};
    int n = 1;
    if (style) {
        setbool(draft, "_fill", *text(draft, "fill") != 0);
        f[n++] = (Setting){L"General", "size", L"Character height", POSITIVE, 6, .5, 240};
        f[n++] = (Setting){L"General", "bold", L"Bold", CHECK_BOX};
        f[n++] = (Setting){L"General", "italic", L"Italic", CHECK_BOX};
        f[n++] = (Setting){L"General", "underline", L"Underline", CHECK_BOX};
        f[n++] = (Setting){L"General", "color", L"Text color", HEX_COLOR, 0, 0, 0, "#22211e"};
        f[n++] = (Setting){L"General", "_fill", L"Fill background", CHECK_BOX};
        f[n++] = (Setting){L"General", "fill", L"Fill color", HEX_COLOR, 0, 0, 0, "#ffffff"};
    } else
        f[n++] = (Setting){L"General", "shape", L"Shape", CHOICE, 0, 0, 0, shapes};
    bool removable = choice && count(list) > 1 && !(style && is(draft, "id", "default"));
    if (removable)
        f[n++] = (Setting){L"General", "_remove", L"Remove this entry", CHECK_BOX};
    Json *objects = get(plan(), "annotations");
    TextStyleEdit state = {.list = list};
    if (!style && choice)
        EACH (objects, i)
            if (is(at(objects, i), "kind", "note") && is(at(objects, i), "type", id(draft)))
                state.used = true;
    if (choice)
        remember_note_entry(pref, id(draft));
    Inspector ui = {title, draft, f, n, .on_edit = style_changed, .context = &state};
    state.ui = &ui;
    if (inspect_settings(&ui)) {
        if (flag(draft, "_remove") && removable && !state.used) {
            const char *next =
                style && find_id(list, "default") ? "default" : id(at(list, choice == 1 ? 1 : 0));
            const char *field0 = style ? "style" : "type";
            EACH (objects, i) {
                Json *o = at(objects, i);
                if ((style ? is(o, "kind", "text") : is(o, "kind", "note-schedule")) &&
                    is(o, field0, id(draft)))
                    setstr(o, field0, next);
            }
            Json *defaults = get(s, "textDefaults");
            if (style && is(defaults, "style", id(draft)))
                setstr(defaults, "style", next);
            remember_note_entry(pref, next);
            remove_at(list, choice - 1);
        } else {
            if (style) {
                if (!flag(draft, "_fill"))
                    unset(draft, "fill");
                else if (!*text(draft, "fill"))
                    setstr(draft, "fill", "#ffffff");
                unset(draft, "_fill");
            }
            unset(draft, "_remove");
            if (!choice)
                remember_note_entry(pref, id(draft));
        }
        put(s, key, list);
        changed(true);
    } else
        drop(list);
}
typedef struct {
    PlanTextResults results;
    Json *options, *pick;
    int matches, command;
    bool pending, loading;
} FindPlanText;
static bool search_input(HWND h, Json *opts, int control, const char *key) {
    wchar_t value[1025];
    char data[4097];
    int n = GetDlgItemTextW(h, control, value, COUNT(value));
    if (n != GetWindowTextLengthW(GetDlgItem(h, control)) ||
        !WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, value, -1, data, sizeof data, NULL, NULL))
        return false;
    setstr(opts, key, data);
    return true;
}
static void search_snippet(wchar_t out[512], const char *value) {
    wide_label(out, 512, value);
    for (int j = 0; out[j]; j++)
        if (iswspace(out[j]))
            out[j] = L' ';
}
static void search_enabled(HWND h, FindPlanText *s) {
    int row = ListView_GetNextItem(GetDlgItem(h, 10), -1, LVNI_SELECTED);
    EnableWindow(GetDlgItem(h, 18), !s->pending && row >= 0 && row < s->results.fields);
    EnableWindow(GetDlgItem(h, IDOK), s->pending || s->matches > 0);
    EnableWindow(GetDlgItem(h, 19), s->pending || s->matches > 0);
}
static void text_search(HWND h, FindPlanText *s) {
    s->loading = true;
    s->pending = false;
    KillTimer(h, 1);
    HWND grid = GetDlgItem(h, 10);
    SendMessageW(grid, WM_SETREDRAW, FALSE, 0);
    ListView_DeleteAllItems(grid);
    Json *opts = s->options, *levels = get(plan(), "levels");
    setbool(opts, "matchCase", IsDlgButtonChecked(h, 13) == BST_CHECKED);
    setbool(opts, "whole", IsDlgButtonChecked(h, 14) == BST_CHECKED);
    setbool(opts, "all", IsDlgButtonChecked(h, 15) == BST_CHECKED);
    setbool(opts, "names", IsDlgButtonChecked(h, 16) == BST_CHECKED);
    bool valid = search_input(h, opts, 11, "find");
    s->results.fields = 0;
    s->matches = valid ? find_plan_text(plan(), opts, flag(opts, "all") ? NULL : level_id(), &s->results) : 0;
    int n = s->results.fields;
    for (int k = 0; k < n && k < COUNT(s->results.entries); k++) {
        PlanTextMatch *m = s->results.entries + k;
        wchar_t value[512], floor0[512], field[128], group[128], hits[32];
        Json *level = find_id(levels, text(m->item, "levelId"));
        search_snippet(value, m->value);
        search_snippet(floor0, level ? text(level, "name") : "All");
        wide(field, COUNT(field), m->field);
        wide(group, COUNT(group), entity_kind(m->group, m->item));
        swprintf(hits, COUNT(hits), L"%d", m->occurrences);
        const wchar_t *cells[] = {value, group, field, floor0, hits};
        report_row(grid, cells, COUNT(cells));
    }
    SendMessageW(grid, WM_SETREDRAW, TRUE, 0);
    InvalidateRect(grid, NULL, TRUE);
    wchar_t msg[256];
    if (!valid)
        wcscpy(msg, L"Enter a valid search phrase.");
    else if (!*text(opts, "find"))
        wcscpy(msg, L"Type the text to find.");
    else if (!n)
        wcscpy(msg, L"No matches found.");
    else if (n > COUNT(s->results.entries))
        swprintf(msg, COUNT(msg), L"%d matches. Showing the first %d fields. Replace All includes all matches.",
                 s->matches, COUNT(s->results.entries));
    else
        swprintf(msg, COUNT(msg), L"%d match%ls. Double-click a result to find it in the plan.", s->matches,
                 s->matches == 1 ? L"" : L"es");
    SetDlgItemTextW(h, 17, msg);
    s->loading = false;
    search_enabled(h, s);
}

static INT_PTR CALLBACK search_dialog(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    FindPlanText *s = (FindPlanText *)GetWindowLongPtrW(h, DWLP_USER);
    if (msg == WM_INITDIALOG) {
        s = (FindPlanText *)lp;
        SetWindowLongPtrW(h, DWLP_USER, lp);
        HWND grid = GetDlgItem(h, 10);
        ListView_SetExtendedListViewStyle(grid, LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER | LVS_EX_LABELTIP);
        const wchar_t *titles[] = {L"Text", L"Object", L"Field", L"Floor", L"Hits"};
        const int weights[] = {46, 16, 14, 17, 7};
        fit_report_columns(grid, titles, weights, COUNT(titles));
        CheckDlgButton(h, 16, BST_CHECKED);
        SendDlgItemMessageW(h, 11, EM_SETLIMITTEXT, 1024, 0);
        SendDlgItemMessageW(h, 12, EM_SETLIMITTEXT, 1024, 0);
        text_search(h, s);
        return TRUE;
    }
    if (!s || s->loading)
        return FALSE;
    if (msg == WM_TIMER && wp == 1) {
        text_search(h, s);
        return TRUE;
    }
    if (msg == WM_NOTIFY) {
        NMHDR *n = (NMHDR *)lp;
        if (n->idFrom == 10 && n->code == LVN_ITEMCHANGED)
            search_enabled(h, s);
        if (n->idFrom == 10 && n->code == NM_DBLCLK && !s->pending && ((NMITEMACTIVATE *)lp)->iItem >= 0)
            SendMessageW(h, WM_COMMAND, 18, 0);
        return FALSE;
    }
    if (msg != WM_COMMAND)
        return FALSE;
    int cmd = LOWORD(wp);
    if (cmd == IDCANCEL) {
        EndDialog(h, IDCANCEL);
        return TRUE;
    }
    if (cmd == 11 && HIWORD(wp) == EN_CHANGE) {
        s->pending = true;
        if (!SetTimer(h, 1, 150, NULL))
            text_search(h, s);
        else
            search_enabled(h, s);
        return TRUE;
    }
    if (cmd >= 13 && cmd <= 16) {
        text_search(h, s);
        return TRUE;
    }
    if (cmd != IDOK && cmd != 18 && cmd != 19)
        return FALSE;
    if (s->pending)
        text_search(h, s);
    if (!s->matches)
        return TRUE;
    if (cmd == 18) {
        int row = ListView_GetNextItem(GetDlgItem(h, 10), -1, LVNI_SELECTED);
        if (row < 0 || row >= s->results.fields || row >= COUNT(s->results.entries))
            return TRUE;
        PlanTextMatch *m = s->results.entries + row;
        if (!entity_collection(m->group) || SAME(m->group, "cadBlockDefs")) {
            SetDlgItemTextW(h, 17, L"That text is not drawn in the plan.");
            return TRUE;
        }
        if (item_locked(m->item)) {
            SetDlgItemTextW(h, 17, L"Unlock this layer to select the object.");
            return TRUE;
        }
        s->pick = m->item;
    }
    if (cmd == 19 && !search_input(h, s->options, 12, "repl")) {
        SetDlgItemTextW(h, 17, L"Enter valid replacement text.");
        return TRUE;
    }
    s->command = cmd;
    EndDialog(h, IDOK);
    return TRUE;
}
static void find_dialog(void) {
    FindPlanText s = {.options = node(OBJECT)};
    if (native_dialog(app.instance, MAKEINTRESOURCEW(233), app.main, search_dialog, (LPARAM)&s) == IDOK &&
        s.command) {
        bool replace = s.command == 19;
        if (!replace) {
            cancel_drag();
            show_view(PLAN_VIEW);
        }
        if (s.pick) {
            Json *levels = get(plan(), "levels");
            EACH (levels, i)
                if (is(s.pick, "levelId", id(at(levels, i))) && i != app.level) {
                    change_floor(i);
                    break;
                }
            select_one(s.pick);
            zoom_to_selection();
        } else {
            int n =
                replace_text(plan(), s.options, flag(s.options, "all") ? NULL : level_id(), replace, !replace);
            if (n < 0)
                notice(L"The replacement would exceed the text limit. No text was changed.");
            else if (n == 0)
                notice(L"No matches found.");
            else {
                wchar_t msg[192];
                if (replace) {
                    changed(true);
                    swprintf(msg, COUNT(msg), L"Replaced %d occurrence%ls.", n, n == 1 ? L"" : L"s");
                } else {
                    swprintf(msg, COUNT(msg), L"Found %d occurrence%ls. Selected %d items on this floor.", n,
                             n == 1 ? L"" : L"s", selection_count());
                    if (selection_count())
                        zoom_to_selection();
                }
                notice(msg);
            }
        }
        redraw();
        update_ui();
    }
    drop(s.options);
}
bool movable_note(Json *o) {
    return o && get(o, "at") && SAME(entity_group(plan(), o), "annotations");
}
bool move_note(Json *o, int grip, V start, V end, bool shift, bool preview) {
    if (!get(o, "at"))
        return false;
    if (grip == GRIP_ROTATE && is(o, "kind", "north")) {
        V d = sub(end, pt(o, "at"));
        if (length(d) < .01)
            return false;
        double step = shift ? 15 : 1, angle = atan2(d.x, -d.y) * 180 / PI;
        double degrees = fmod(360 + floor(angle / step + .5) * step, 360);
        if (preview)
            setnum(o, "_north", degrees);
        else
            setnum(settings(plan()), "northAngle", degrees);
    } else if (grip == GRIP_NOTE_WIDTH) {
        double delta = dot(sub(end, start), rotate(v(1, 0), num(o, "angle")));
        double width = num(o, "width") + delta * (is(o, "align", "center") ? 2 : 1);
        setnum(o, "width", clamp(floor(width + .5), fmax(1, num(o, "size") * 2), 12000));
    } else if (grip == GRIP_NOTE_TIP) {
        setpt(o, "tip", end);
    } else if (grip >= LEADER_GRIP) {
        int k = grip - LEADER_GRIP;
        Json *leaders = get(o, "leaders");
        EACH (leaders, i) {
            Json *pts = get(at(leaders, i), "pts");
            if (k < count(pts)) {
                setxy(at(pts, k), end);
                return true;
            }
            k -= count(pts);
        }
        return false;
    } else if (!grip || grip == GRIP_MOVE) {
        V d = sub(end, start);
        /* Moving text leaves the end of its leader on the object. */
        if (get(o, "tip") || count(get(o, "leaders")))
            d = v(round(d.x), round(d.y));
        setpt(o, "at", add(pt(o, "at"), d));
    } else
        return false;
    return true;
}
static void finish_note(Json *o, bool dialog, bool inline0) {
    if (!o)
        return;
    bool ok = !dialog || (inline0 ? edit_note_text(NULL, o, true) : edit_fields(o));
    if (!ok) {
        erase(plan(), o);
        redraw();
        return;
    }
    select_one(o);
    changed(true);
}
static void finish_note_sketch(Json *pts) {
    int cmd = app.variant;
    V a = xy(at(pts, 0)), b = xy(at(pts, count(pts) - 1));
    bool attach = cmd == ARROW && *text(app.tool_options, "attach");
    if (cmd == NOTE_ADD_LEADER || attach) {
        Json *o = find_id(get(plan(), "annotations"), text(app.tool_options, attach ? "attach" : "id"));
        unset(app.tool_options, "attach");
        if (!o || !is(o, "kind", "text") || item_locked(o))
            return;
        Json *leaders = ensure(o, "leaders", ARRAY);
        if (!leaders || count(leaders) >= 256) {
            notice(L"This note cannot accept another leader.");
            return;
        }
        Json *l = push(leaders, node(OBJECT)), *points = put(l, "pts", node(ARRAY));
        if (attach) {
            for (int i = 1; i < count(pts); i++)
                push(points, copy(at(pts, i)));
        } else {
            for (int i = count(pts) - 1; i >= 0; i--)
                push(points, copy(at(pts, i)));
        }
        const char *head = text(get(settings(plan()), "textDefaults"), "arrow");
        setstr(l, "head", *head ? head : "arrow");
        if (!attach)
            set_tool(SELECT_TOOL);
        select_one(o);
        changed(true);
    } else
        finish_note(new_annotation(cmd, a, b, pts, NULL), cmd == NOTE_LEADER, true);
}
bool note_sketch(void) {
    return app.sketch_done == finish_note_sketch;
}
static V note_grid(V raw, WPARAM keys) {
    if ((keys & MK_CONTROL) || keydown(VK_CONTROL) || !option(app.prefs, "gridSnaps", true))
        return raw;
    double grid = clamp(number(app.prefs, "grid", units(plan()) >= MM ? 10 / 25.4 : 1), .001, 12000);
    return mul(v(floor(raw.x / grid + .5), floor(raw.y / grid + .5)), grid);
}
void note_motion(V raw, WPARAM keys) {
    int cmd = app.variant;
    app.snap_active = false;
    if (cmd == NOTE_CLOUD || cmd == NOTE_RICH || cmd == NOTE_LIST || cmd == TEXT_TOOL ||
        ((cmd == NOTE_CALLOUT || cmd == NOTE_FLAG) && app.drag == 1) || cmd == NOTE_LABEL) {
        app.end = note_grid(raw, keys);
    } else if (cmd == NOTE_NORTH) {
        app.drag_shift = (keys & MK_SHIFT) != 0 || keydown(VK_SHIFT);
        app.end = (get(app.tool_options, "a") || app.drag == 1) ? raw : note_grid(raw, keys);
    } else
        app.end =
            snap_position(raw, note_sketch() && app.sketch != NULL, (keys & MK_CONTROL) || keydown(VK_CONTROL),
                          keydown('S'), (keys & MK_SHIFT) || keydown(VK_SHIFT));
}
void note_press(V raw, WPARAM keys) {
    int n = count(app.sketch);
    note_motion(raw, keys);
    if (app.variant == NOTE_LEADER && n) {
        V last = xy(at(app.sketch, n - 1));
        if (dist(last, app.end) * fmax(.05, tool_zoom()) >= 6)
            sketch_point(app.end);
        else if (n == 1)
            push(app.sketch, point(last));
        sketch_key(VK_RETURN);
        return;
    }
    if (!n && app.variant == ARROW) {
        unset(app.tool_options, "attach");
        Json *o = pick(raw);
        if (is(o, "kind", "text") && movable_note(o) && !item_locked(o)) {
            NoteBox box = note_box(plan(), o);
            app.end = note_leader(&box, raw);
            free_note_box(&box);
            setstr(app.tool_options, "attach", id(o));
        }
    }
    if (!n || dist(xy(at(app.sketch, n - 1)), app.end) > .5)
        sketch_point(app.end);
    if (!n && app.sketch) {
        app.drag = DRAG_NOTE;
        SetCapture(app.canvas);
    }
    status();
    redraw();
}
void note_release(V raw, WPARAM keys, bool moved) {
    if (!moved || !app.sketch)
        return;
    note_motion(raw, keys);
    V start = xy(at(app.sketch, 0)), end = app.end;
    if (app.variant == NOTE_CLOUD) {
        if (fabs(end.x - start.x) <= 6 || fabs(end.y - start.y) <= 6)
            return;
        // These are the four corners of a completed drag, even at a low zoom.
        push(app.sketch, point(v(end.x, start.y)));
        push(app.sketch, point(end));
        push(app.sketch, point(v(start.x, end.y)));
    } else {
        if (dist(start, end) < .5)
            return;
        sketch_point(end);
    }
    if (app.variant != NOTE_LEADER)
        sketch_key(VK_RETURN);
    status();
    redraw();
}

bool note_body(int cmd) {
    return cmd == NOTE_RICH || cmd == NOTE_CALLOUT || cmd == NOTE_FLAG || cmd == NOTE_LABEL ||
           cmd == NOTE_NORTH;
}
static Json *label_item(bool save) {
    Json *opts = app.tool_options;
    if (get(opts, "room")) {
        int index = (int)clamp(num(opts, "room"), -1, 8192);
        if (index < 0 || index >= app.faces.n)
            return NULL;
        return save ? stored_room(index) : room_at_point(app.faces.room[index].label);
    }
    return find_id(get(plan(), text(opts, "group")), text(opts, "target"));
}
static Json *existing_note(int cmd, V p) {
    Json *o = pick(p);
    if (!movable_note(o) || item_locked(o))
        return NULL;
    if ((cmd == TEXT_TOOL && is(o, "kind", "text")) ||
        (cmd == NOTE_RICH && is(o, "kind", "text") && flag(o, "rich")) ||
        (cmd == NOTE_MARK && is(o, "kind", "marker")) || (cmd == NOTE_LIST && is(o, "kind", "note-schedule")) ||
        (cmd == NOTE_FLAG && is(o, "kind", "note")) || (cmd == NOTE_CALLOUT && is(o, "kind", "callout")))
        return o;
    return NULL;
}
bool note_click(V p) {
    int cmd = app.variant;
    if (cmd != TEXT_TOOL && cmd != NOTE_POINT && cmd != NOTE_MARK && cmd != NOTE_LIST && !note_body(cmd))
        return false;
    Json *opts = app.tool_options;
    WPARAM keys = app.press_button == MK_LBUTTON ? app.press_keys : 0;
    note_motion(p, keys);
    V q = app.end;
    if (get(opts, "a")) {
        V a = pt(opts, "a");
        unset(opts, "a");
        note_draw(a, q);
        return true;
    }
    Json *existing = existing_note(cmd, p);
    if (existing) {
        select_one(existing);
        if (cmd == NOTE_RICH)
            note_inline(existing);
        else
            note_spec(existing);
        update_ui();
        redraw();
        return true;
    }
    if (cmd == TEXT_TOOL || cmd == NOTE_MARK || cmd == NOTE_POINT || cmd == NOTE_LIST) {
        finish_note(new_annotation(cmd, q, q, NULL, NULL), cmd == TEXT_TOOL || cmd == NOTE_MARK,
                    cmd == TEXT_TOOL);
        return true;
    }
    if (cmd == NOTE_LABEL) {
        Json *target = pick(p);
        if (!target)
            target = room_at_point(p);
        if (!target || SAME(entity_group(plan(), target), "annotations") ||
            SAME(entity_group(plan(), target), "dimensions")) {
            notice(L"Click a wall, door, window, room or other plan object first.");
            return true;
        }
        unset(opts, "room");
        if (automatic_room(target))
            setnum(opts, "room", room_index(target));
        setstr(opts, "target", id(target));
        setstr(opts, "group", entity_group(plan(), target));
    }
    setpt(opts, "press", p);
    setpt(opts, "from", q);
    return false;
}
bool note_draw(V a, V b) {
    int cmd = app.variant;
    if (!note_body(cmd))
        return false;
    Json *opts = app.tool_options;
    bool second = flag(opts, "second");
    V press = get(opts, "press") ? pt(opts, "press") : a;
    bool click = !second && dist(press, get(opts, "press") ? app.mouse : b) * tool_zoom() <= 6;
    unset(opts, "press");
    unset(opts, "from");
    if ((cmd == NOTE_NORTH || cmd == NOTE_LABEL) && click) {
        setpt(opts, "a", a);
        setbool(opts, "second", true);
        redraw();
        return true;
    }
    unset(opts, "second");
    if (click && (cmd == NOTE_CALLOUT || cmd == NOTE_FLAG || cmd == NOTE_RICH))
        a = b = note_grid(press, app.press_keys);
    Json *target = cmd == NOTE_LABEL ? label_item(true) : NULL;
    if (cmd == NOTE_LABEL) {
        unset(opts, "room");
        unset(opts, "target");
        unset(opts, "group");
    }
    Json *o = new_annotation(cmd, a, b, NULL, target);
    if (!o)
        return true;
    if (cmd == NOTE_CALLOUT || cmd == NOTE_FLAG) {
        if (!edit_fields(o)) {
            erase(plan(), o);
            redraw();
            return true;
        }
    }
    finish_note(o, cmd == NOTE_RICH, true);
    return true;
}
Json *note_preview(void) {
    int cmd = app.variant;
    Json *opts = app.tool_options;
    V a = app.end, b = app.end;
    Json *target = NULL, *pts = NULL;
    if (note_sketch() && app.sketch) {
        a = xy(at(app.sketch, 0));
        pts = copy(app.sketch);
        if (cmd == NOTE_CLOUD && app.drag == DRAG_NOTE && fabs(b.x - a.x) > 6 && fabs(b.y - a.y) > 6) {
            push(pts, point(v(b.x, a.y)));
            push(pts, point(b));
            push(pts, point(v(a.x, b.y)));
        } else if (dist(xy(at(pts, count(pts) - 1)), b) > .5)
            push(pts, point(b));
        if (cmd != NOTE_CLOUD)
            cmd = ARROW;
    } else if (note_body(cmd)) {
        if (cmd == NOTE_RICH)
            return NULL;
        if (get(opts, "a"))
            a = pt(opts, "a");
        else if (app.drag == 1)
            a = app.start;
        if (cmd == NOTE_LABEL)
            target = label_item(false);
    } else if (cmd != NOTE_MARK && cmd != NOTE_POINT && cmd != NOTE_LIST)
        return NULL;
    Json *o = note_example(cmd, a, b, pts, target);
    if (o && is(o, "kind", "callout")) {
        setstr(o, "text", "1");
        setstr(o, "lower", "A-1");
    }
    if (o && cmd == ARROW && (*text(opts, "attach") || app.variant == NOTE_ADD_LEADER)) {
        setstr(o, "tail", text(o, "head"));
        setstr(o, "head", "none");
    }
    drop(pts);
    return o;
}
bool note_command(int cmd) {
    if (cmd == NOTE_DEFAULTS)
        annotation_default_page(NULL);
    else if (cmd == NOTE_FIND)
        find_dialog();
    else if (cmd == NOTE_MACROS)
        manage_macros();
    else if (cmd == NOTE_STYLES || cmd == NOTE_TYPES)
        note_manager(cmd);
    else if (cmd == NOTE_INLINE) {
        if (!note_inline(app.sel))
            notice(L"Select a text note or an annotation with a label first.");
    } else if (cmd == NOTE_ADD_LEADER || cmd == NOTE_CLEAR_LEADERS) {
        if (!is(app.sel, "kind", "text"))
            notice(L"Select the text to attach a leader to.");
        else if (cmd == NOTE_CLEAR_LEADERS) {
            unset(app.sel, "leaders");
            changed(true);
        } else {
            Json *opts = node(OBJECT);
            setstr(opts, "id", id(app.sel));
            start_sketch(LINE_TOOL, cmd, false, finish_note_sketch, opts);
        }
    } else if (cmd == NOTE_CLOUD || cmd == NOTE_LEADER || cmd == ARROW)
        start_sketch(cmd == NOTE_CLOUD ? RECT_TOOL : ARROW, cmd, cmd == NOTE_CLOUD, finish_note_sketch,
                     node(OBJECT));
    else if (cmd == TEXT_TOOL || cmd == NOTE_MARK || cmd == NOTE_POINT || cmd == NOTE_LIST)
        start_variant(TEXT_TOOL, cmd, node(OBJECT));
    else if (note_body(cmd))
        start_variant(cmd == NOTE_RICH ? RECT_TOOL : LINE_TOOL, cmd, node(OBJECT));
    else
        return false;
    return true;
}
