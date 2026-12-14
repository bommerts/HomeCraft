#include "layout.h"

void sheet_editor(void) {
    open_sheets(SHEETS);
}
bool layout_command(int cmd) {
    if (cmd < LY_SEND || cmd > LY_NEXT)
        return false;
    if (cmd == LY_OUTLINE) {
        setbool(app.prefs, "layoutDrawingSheet", !flag(app.prefs, "layoutDrawingSheet"));
        (void)preferences_save();
        show_view(PLAN_VIEW);
        update_ui();
        redraw();
    } else if (cmd == LY_SETUP)
        setup_drawing_sheet(app.main);
    else if (cmd == LY_PREVIEW || cmd == LY_PLAN_PDF)
        quick_output(app.main, cmd);
    else
        open_sheets(cmd);
    return true;
}

static void warning(HWND h, const wchar_t *s) {
    native_prompt(h, s, L"Layout Sheets", MB_OK | MB_ICONWARNING);
}
static int choose_page(HWND h, Json *layout, int current, bool include_master) {
    Json *a = get(layout, "sheets"), *rows = node(ARRAY);
    if (include_master)
        list_row(rows, "0   Page Template", "Items repeated on each page");
    EACH (a, i) {
        Json *s = at(a, i);
        char title[1280];
        snprintf(title, sizeof title, "%s   %s", text(s, "number"), text(s, "name"));
        list_row(rows, title, text(s, "description"));
    }
    int index = choose_item(h, include_master ? L"Go To Layout Page" : L"Choose Layout Page", rows,
                            (int)clamp(current + include_master, 0, count(rows) - 1), L"Choose");
    drop(rows);
    // The page template is -1. Keep cancellation distinct from that choice.
    return index - include_master;
}
static SheetStyle output_style;
static const char *const print_colors[] = {"color", "gray", "bw"};
void pdf_name(wchar_t path[32768], Json *layout, Json *page, bool quick) {
    const char *project = text(get(layout, "titleBlock"), "project");
    char suffix[1400] = "";
    if (quick) {
        project += strspn(project, " \t\r\n");
        if (!*project)
            snprintf(suffix, sizeof suffix, "%s", page ? text(page, "name") : "Floor Plans");
    } else if (page) {
        project = NULL;
        format_utf8(suffix, sizeof suffix, "%.128s %.1240s", text(page, "number"), text(page, "name"));
    }
    export_filename(path, project, suffix, L".pdf");
}
static void save_pages(HWND h, Json *layout, int order[], int n, bool quick) {
    wchar_t *path = file_buffer();
    pdf_name(path, layout, n == 1 ? at(get(layout, "sheets"), order[0]) : NULL, quick);
    if (!select_file(path, true, L"pdf", L"PDF documents (*.pdf)\0*.pdf\0")) {
        free(path);
        return;
    }
    FileOutput out;
    FILE *f = begin_output(&out, path);
    HCURSOR old = SetCursor(LoadCursor(NULL, IDC_WAIT));
    bool ok = f && end_output(&out, write_styled_pdf(f, layout, order, n, output_style));
    SetCursor(old);
    free(path);
    if (!ok)
        warning(h, L"Could not save the complete PDF. Check each page for unavailable views or items.");
}
typedef struct {
    Json *layout;
    int page;
} OutputPreview;
static RECT fit_rect(RECT r, PaperFrame b, double zoom, V offset);
static SheetStyle selection_style(Json *d) {
    PrintColor color0 = is(d, "color", "gray") ? PRINT_GRAY : is(d, "color", "bw") ? PRINT_BW : PRINT_COLOR;
    return (SheetStyle){color0, !flag(d, "weights")};
}
static void output_preview(HDC dc, RECT r, Json *draft, void *ctx) {
    OutputPreview *opts = ctx;
    Json *layout = opts->layout ? opts->layout : quick_sheets(plan(), draft);
    int order[MAX_SHEETS];
    Json *a = get(layout, "sheets");
    int n = output_pages(a, opts->page, draft, order);
    Json *s = n ? at(a, order[0]) : NULL;
    wchar_t caption[768] = L"No pages in this range";
    FillRect(dc, &r, GetSysColorBrush(COLOR_APPWORKSPACE));
    RECT status0 = r;
    TEXTMETRICW tm;
    GetTextMetricsW(dc, &tm);
    status0.top = r.bottom -= tm.tmHeight * 2 + 8;
    if (s) {
        wchar_t number0[128], title[512];
        wide(number0, COUNT(number0), text(s, "number"));
        wide(title, COUNT(title), text(s, "name"));
        PaperFrame frame = sheet_frame(layout, s);
        RECT area = fit_rect(r, frame, 1, v(0, 0));
        bool ok = draw_output(dc, layout, s, area, selection_style(draft));
        swprintf(caption, COUNT(caption), L"%d page%ls   %ls   %ls\n%.2f x %.2f in%ls", n, n > 1 ? L"s" : L"",
                 number0, title, frame.w, frame.h, ok ? L"" : L"   Unavailable view");
    }
    FillRect(dc, &status0, GetSysColorBrush(COLOR_BTNFACE));
    SetTextColor(dc, GetSysColor(COLOR_BTNTEXT));
    SetBkMode(dc, TRANSPARENT);
    status0.top += 4;
    DrawTextW(dc, caption, -1, &status0, DT_CENTER | DT_NOPREFIX | DT_END_ELLIPSIS);
    if (!opts->layout)
        drop(layout);
}
static int output_fields(Setting *f, Json *d, bool pdf) {
    setstr(d, "color", print_colors[output_style.color]);
    setbool(d, "weights", !output_style.fine);
    f[0] = (Setting){
        L"Output", "color", L"Print colors", CHOICE, 0, 0, 0, "color=Color|gray=Grayscale|bw=Black and white"};
    f[1] = (Setting){L"Output", "weights", L"Use line weights", CHECK_BOX, 1};
    f[2] = (Setting){
        L"Output", "actual", L"Printer scaling", CHOICE, 0, 0, 0, "scale=Actual size|fit=Fit to paper"};
    return pdf ? 2 : 3;
}
static void deliver_pages(HWND h, Json *layout, int order[], int n, bool pdf, bool quick, Json *d) {
    output_style = selection_style(d);
    if (pdf)
        save_pages(h, layout, order, n, quick);
    else if (!print_pages(h, layout, order, n, !is(d, "actual", "fit"), output_style))
        warning(h, L"The printer could not complete this sheet set.");
}
void sheet_output(HWND h, Json *layout, int page, bool pdf, bool current) {
    Json *a = get(layout, "sheets");
    if (!count(a)) {
        if (!pdf)
            quick_output(h, PRINT_PLAN);
        return;
    }
    if (count(a) > MAX_SHEETS) {
        warning(h, L"Choose a layout with up to 128 pages.");
        return;
    }
    if (current && page < 0)
        page = choose_page(h, layout, 0, false);
    if (current && !at(a, page))
        return;
    int order[MAX_SHEETS];
    Json *d = node(OBJECT);
    if (current)
        setstr(d, "mode", "page");
    Setting f[5] = {{L"Output", "mode", L"Pages", CHOICE, 0, 0, 0,
                     "all=All nonempty pages|page=Current page|range=Page range"},
                    {L"Output", "range", L"Page range (1-3, 5, 7)", LABEL}};
    int nfields = 2 + output_fields(f + 2, d, pdf);
    OutputPreview context = {layout, page};
    Inspector ui = {pdf ? L"Export Layout as PDF" : L"Print Layout", d, f, nfields, h};
    ui.diagram = output_preview;
    ui.context = &context;
    while (inspect_settings(&ui)) {
        int n = output_pages(a, page, d, order);
        if (n) {
            deliver_pages(h, layout, order, n, pdf, false, d);
            break;
        }
        if (is(d, "mode", "page"))
            warning(h, L"Select a numbered page first.");
        else if (is(d, "mode", "range") || (!get(d, "mode") && *text(d, "range")))
            warning(h, L"Enter page numbers or ranges within this set, for example 1-3, 5.");
        else
            warning(h, L"There are no pages with anything on them. Choose a specific page or range to print "
                       L"blank pages.");
    }
    drop(d);
}
bool setup_drawing_sheet(HWND owner) {
    Json *setup = drawing_setup(plan());
    const Setting f[] = {
        {L"Drawing sheet", "paper", L"Paper size", CHOICE, 0, 0, 0, PAPER_CHOICES},
        {L"Drawing sheet", "orientation", L"Orientation", CHOICE, 0, 0, 0, ORIENTATION_CHOICES},
        {L"Drawing sheet", "scale", L"Drawing scale", CHOICE, 4, 0, 0, SCALE_CHOICES},
        {L"Drawing sheet", "titleBlock", L"Include title block", CHECK_BOX, 1},
        {L"Drawing sheet", "mono", L"Black and white", CHECK_BOX}};
    Inspector ui = {L"Drawing Sheet Setup", setup, f, COUNT(f), owner};
    bool ok = inspect_settings(&ui);
    if (ok) {
        put(plan(), "drawingSheet", setup);
        changed(true);
    } else
        drop(setup);
    return ok;
}
typedef struct {
    Json *layout;
    int page;
    bool quick, fit;
    DialogLayout controls;
} Preview;
static void preview_update(HWND h, Preview *e) {
    if (e->quick) {
        Json *setup = drawing_setup(plan());
        drop(e->layout);
        e->layout = quick_page(plan(), setup, e->fit);
        drop(setup);
    }
    Json *a = get(e->layout, "sheets");
    EnableWindow(GetDlgItem(h, 12), e->page > 0);
    EnableWindow(GetDlgItem(h, 13), e->page + 1 < count(a));
    EnableWindow(GetDlgItem(h, 14), e->quick);
    ShowWindow(GetDlgItem(h, 15), e->quick ? SW_SHOW : SW_HIDE);
    ComboBox_SetCurSel(GetDlgItem(h, 18), output_style.color);
    CheckDlgButton(h, 19, output_style.fine ? BST_UNCHECKED : BST_CHECKED);
    InvalidateRect(GetDlgItem(h, 10), NULL, TRUE);
}
static double fit_density(RECT r, PaperFrame b) {
    return fmax(1., fmin((r.right - r.left - ui_px(16)) / b.w, (r.bottom - r.top - ui_px(16)) / b.h));
}
static RECT fit_rect(RECT r, PaperFrame b, double zoom, V offset) {
    double w = r.right - r.left, h = r.bottom - r.top, k = fit_density(r, b) * zoom;
    int x = (int)round(r.left + (w - b.w * k) * .5 + offset.x),
        y = (int)round(r.top + (h - b.h * k) * .5 + offset.y);
    return (RECT){x, y, x + (int)round(k * b.w), y + (int)round(k * b.h)};
}
static INT_PTR CALLBACK preview_dialog(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    Preview *e = (Preview *)GetWindowLongPtrW(h, DWLP_USER);
    if (msg == WM_INITDIALOG) {
        e = (Preview *)lp;
        SetWindowLongPtrW(h, DWLP_USER, lp);
        static const DialogAnchor anchors[] = {
            {10, GROW_X | GROW_Y}, {11, GROW_X | MOVE_Y}, {12, MOVE_Y},          {13, MOVE_Y},
            {14, MOVE_Y},          {15, MOVE_Y},          {16, MOVE_X | MOVE_Y}, {17, MOVE_X | MOVE_Y},
            {18, MOVE_X | MOVE_Y}, {19, MOVE_X | MOVE_Y}, {20, MOVE_X | MOVE_Y}, {IDOK, MOVE_X | MOVE_Y}};
        init_dialog_layout(h, &e->controls, anchors, COUNT(anchors));
        HWND colors = GetDlgItem(h, 18);
        ComboBox_AddString(colors, L"Color");
        ComboBox_AddString(colors, L"Grayscale");
        ComboBox_AddString(colors, L"Black and white");
        preview_update(h, e);
        return TRUE;
    }
    if (!e)
        return FALSE;
    if (size_dialog(h, &e->controls, msg, wp, lp))
        return TRUE;
    Json *layout = e->layout, *a = get(layout, "sheets"), *s = at(a, e->page);
    if (msg == WM_DRAWITEM && wp == 10) {
        DRAWITEMSTRUCT *di = (DRAWITEMSTRUCT *)lp;
        FillRect(di->hDC, &di->rcItem, GetSysColorBrush(COLOR_APPWORKSPACE));
        if (!s)
            return TRUE;
        PaperFrame b = sheet_frame(layout, s);
        bool ok = draw_output(di->hDC, layout, s, fit_rect(di->rcItem, b, 1, v(0, 0)), output_style);
        char info[1024];
        wchar_t buf[1024];
        snprintf(info, sizeof info, "%d / %d    %s    %s    %.2f x %.2f in    %s", e->page + 1, count(a),
                 text(s, "number"), text(s, "name"), b.w, b.h,
                 ok ? (e->quick ? text(at(get(s, "items"), 0), "scale") : "") : "Unavailable view or item");
        wide(buf, COUNT(buf), info);
        SetDlgItemTextW(h, 11, buf);
        return TRUE;
    }
    if (msg != WM_COMMAND)
        return FALSE;
    switch (LOWORD(wp)) {
    case IDOK:
    case IDCANCEL:
        EndDialog(h, IDOK);
        return TRUE;
    case 12:
        if (e->page > 0)
            e->page--;
        break;
    case 13:
        if (e->page + 1 < count(a))
            e->page++;
        break;
    case 14:
        setup_drawing_sheet(h);
        break;
    case 15:
        e->fit = IsDlgButtonChecked(h, 15) == BST_CHECKED;
        break;
    case 16:
    case 17:
        sheet_output(h, layout, e->page, LOWORD(wp) == 16, false);
        break;
    case 18: {
        if (HIWORD(wp) != CBN_SELCHANGE)
            return FALSE;
        int mode = ComboBox_GetCurSel(GetDlgItem(h, 18));
        if (mode >= 0 && mode < COUNT(print_colors))
            output_style.color = (PrintColor)mode;
        break;
    }
    case 19:
        output_style.fine = IsDlgButtonChecked(h, 19) != BST_CHECKED;
        break;
    default:
        return FALSE;
    }
    preview_update(h, e);
    return TRUE;
}
void quick_output(HWND owner, int cmd) {
    if (cmd == LY_PREVIEW) {
        Preview e = {.quick = true};
        native_dialog(app.instance, MAKEINTRESOURCEW(211), owner, preview_dialog, (LPARAM)&e);
        drop(e.layout);
        return;
    }
    Json *setup = drawing_setup(plan()), *levels = node(ARRAY);
    Json *source = get(plan(), "levels");
    EACH (source, i) {
        Json *entry = push(levels, node(OBJECT));
        setstr(entry, "id", id(at(source, i)));
        setstr(entry, "name", text(at(source, i), "name"));
    }
    Json *all = push(levels, node(OBJECT));
    setstr(all, "id", "*");
    setstr(all, "name", "All floors (one page each)");
    setstr(setup, "levelId", level_id());
    setstr(setup, "layerSetId", text(plan(), "activeLayerSet"));
    if (!scale_fits(plan(), setup))
        setstr(setup, "scale", "auto");
    bool pdf = cmd == LY_PLAN_PDF;
    Setting f[9] = {
        {L"Plan", "levelId", L"Floor", CHOICE, 0, 0, 0, NULL, levels},
        {L"Plan", "layerSetId", L"Layer set", CHOICE, 0, 0, 0, NULL, get(plan(), "layerSets")},
        {L"Plan", "scale", L"Drawing scale", CHOICE, 0, 0, 0, "auto=Fit at standard scale|" SCALE_CHOICES},
        {L"Plan", "paper", L"Paper", CHOICE, 0, 0, 0, PAPER_CHOICES},
        {L"Plan", "orientation", L"Orientation", CHOICE, 0, 0, 0, ORIENTATION_CHOICES},
        {L"Plan", "titleBlock", L"Border and title block", CHECK_BOX, 1}};
    int nfields = 6 + output_fields(f + 6, setup, pdf);
    if (flag(setup, "mono"))
        setstr(setup, "color", "bw");
    OutputPreview context = {0};
    Inspector ui = {pdf ? L"Export Floor Plan as PDF" : L"Print Floor Plan", setup, f, nfields, owner};
    ui.diagram = output_preview;
    ui.context = &context;
    if (inspect_settings(&ui)) {
        Json *layout = quick_sheets(plan(), setup);
        int order[MAX_SHEETS];
        int n = output_pages(get(layout, "sheets"), 0, NULL, order);
        if (n)
            deliver_pages(owner, layout, order, n, pdf, true, setup);
        else
            warning(owner, L"Choose a floor or a set of 1 to 128 floors.");
        drop(layout);
    }
    drop(levels);
    drop(setup);
}

enum {
    LY_SELECT = 8001,
    LY_EDIT,
    LY_REMOVE,
    LY_PROPERTIES,
    LY_REFIT,
    LY_FRAME,
    LY_PAGE_SETUP,
    LY_PDF,
    LY_UNDO,
    LY_REDO,
    LY_COPY_ITEMS,
    LY_PASTE,
    LY_CUT,
    LY_DUP_ITEMS,
    LY_ALL,
    LY_FRONT,
    LY_BACK,
    LY_REVISIONS_EDIT,
    LY_PRINT,
    LY_SHEET_SETUP,
    LY_LEFT_ALIGN,
    LY_RIGHT_ALIGN,
    LY_TOP_ALIGN,
    LY_BOTTOM_ALIGN,
    LY_CENTER_H,
    LY_CENTER_V,
    LY_SPREAD_H,
    LY_SPREAD_V,
    LY_RELINK,
    LY_REFRESH_ONE,
    LY_CENTER_VIEW,
    LY_REPLACE,
    LY_TABLE_CONTENT,
    LY_TABLE_FIT
};
typedef enum { IDLE, PAN_PAGE, MOVE_ITEMS, RESIZE_ITEM, PAN_VIEWPORT, DRAW_SHAPE, SELECT_WINDOW } SheetGesture;
typedef struct {
    HWND owner, canvas;
    Json *layout, *master, *clipboard, *clip_images, *original;
    int page, item, tool, initial, handle;
    bool selected[MAX_SHEET_ITEMS], snap, arming, space, updating;
    SheetGesture gesture;
    RECT sheet;
    V start, end, offset, drag_start;
    bool guide_x, guide_y;
    V guide;
    double zoom;
    bool placing;
    uint64_t draft_stamp, document_stamp;
    bool applying;
    DialogLayout frame;
} SheetEditor;
static char active_sheet[512];
void reset_sheet_selection(void) {
    active_sheet[0] = 0;
}
static int current_sheet(Json *sheets) {
    if (!count(sheets) || SAME(active_sheet, MASTER_ID))
        return -1;
    EACH (sheets, i)
        if (is(at(sheets, i), "id", active_sheet))
            return i;
    return 0;
}
static bool page_available(int cmd, int page, int n) {
    switch (cmd) {
    case LY_BEFORE:
    case LY_AFTER:
        return n < MAX_SHEETS;
    case LY_COPY:
        return page >= 0 && n < MAX_SHEETS;
    case LY_DELETE:
    case LY_SHEET_SETUP:
        return page >= 0;
    case LY_UP:
        return page > 0;
    case LY_DOWN:
        return page >= 0 && page + 1 < n;
    case LY_RENUMBER:
    case LY_UPDATE:
    case LY_LIVE:
    case LY_PLOTS:
    case LY_REVISION:
    case LY_PREV:
    case LY_NEXT:
    case PDF_FILE:
    case LY_SHEET_PDF:
        return n > 0;
    default:
        return true;
    }
}
void layout_checks(HMENU menu) {
    Json *sheets = property(plan(), "layout.sheets");
    int page = current_sheet(sheets), n = count(sheets);
    const int commands[] = {LY_BEFORE,   LY_AFTER,    LY_COPY,   LY_DELETE, LY_UP,
                            LY_DOWN,     LY_RENUMBER, LY_UPDATE, LY_LIVE,   LY_PLOTS,
                            LY_REVISION, LY_PREV,     LY_NEXT,   PDF_FILE,  LY_SHEET_PDF};
    for (int i = 0; i < COUNT(commands); i++) {
        int cmd = commands[i];
        EnableMenuItem(menu, (UINT)cmd, MF_BYCOMMAND | (page_available(cmd, page, n) ? MF_ENABLED : MF_GRAYED));
    }
}
static void action(SheetEditor *e, int cmd);
static void reload_sheet(SheetEditor *e);
static Json *page_of(SheetEditor *e) {
    return e->page < 0 ? e->master : at(get(e->layout, "sheets"), e->page);
}
static Json *items_of(SheetEditor *e) {
    return sheet_items(e->layout, page_of(e));
}
static Json *primary(SheetEditor *e) {
    return at(items_of(e), e->item);
}
static int selected_count0(SheetEditor *e) {
    int n = 0, items = count(items_of(e));
    for (int i = 0; i < items && i < COUNT(e->selected); i++)
        if (e->selected[i])
            n++;
    return n;
}
static void choose_one(SheetEditor *e, int i) {
    e->placing = false;
    memset(e->selected, 0, sizeof e->selected);
    e->item = i >= 0 && i < MAX_SHEET_ITEMS && at(items_of(e), i) ? i : -1;
    if (e->item >= 0)
        e->selected[e->item] = true;
}
static void home_sheet(SheetEditor *e) {
    e->zoom = 1;
    e->offset = v(0, 0);
}
static void switch_sheet(SheetEditor *e, int page) {
    int n = count(get(e->layout, "sheets"));
    e->page = (int)clamp(page, -1, n - 1);
    snprintf(active_sheet, sizeof active_sheet, "%s", n ? id(page_of(e)) : "");
    choose_one(e, -1);
    home_sheet(e);
    e->arming = false;
    e->tool = LY_SELECT;
}
static void rebuild_master(SheetEditor *e) {
    drop(e->master);
    e->master = layout_page_zero(e->layout);
}
// Layout edits share the document's bounded history, including pictures. A
// change is committed on release, never midway through a drag.
static void sync_sheet(SheetEditor *e, bool force) {
    uint64_t stamp = json_stamp(0, get(plan(), "layout"));
    if (e->applying || e->gesture != IDLE || (!force && stamp == e->document_stamp))
        return;
    Json *l = layout_draft(plan());
    if (!l)
        return;
    drop(e->layout);
    e->layout = l;
    rebuild_master(e);
    switch_sheet(e, e->page);
    e->draft_stamp = json_stamp(0, l);
    e->document_stamp = stamp;
}
static void remember_sheet(SheetEditor *e) {
    if (e->page >= 0)
        snprintf(active_sheet, sizeof active_sheet, "%s", id(page_of(e)));
    if (e->draft_stamp == json_stamp(0, e->layout))
        return;
    e->applying = true;
    Json *draft = copy(e->layout);
    bool ok = apply_layout(plan(), draft);
    if (!ok)
        drop(draft);
    else
        ok = commit_action(&app.doc, "Edit layout");
    if (ok) {
        unset(e->layout, "_pictures");
        unset(e->layout, "_printLayers");
        e->draft_stamp = json_stamp(0, e->layout);
        e->document_stamp = json_stamp(0, get(plan(), "layout"));
    } else
        select_one(NULL);
    e->applying = false;
    if (!ok)
        sync_sheet(e, true);
    refresh();
    if (!ok)
        warning(e->owner, L"This edit could not be saved. The previous layout was restored.");
}
static void sheet_status(SheetEditor *e, bool ok) {
    Json *s = page_of(e);
    PaperFrame b = sheet_frame(e->layout, s);
    char hint[1200];
    wchar_t wide0[1200];
    const char *tip = "Drag to move or resize. Alt+drag pans inside a plan. Use the wheel to zoom.";
    if (!ok)
        tip = "A view or picture is unavailable. Relink or remove it before export.";
    else if (e->placing)
        tip = "Click to position the view. Esc keeps the suggested position.";
    else if (plot_stale(primary(e)))
        tip = "The model has changed. Update the selected view to see the latest drawing.";
    else if (e->tool != LY_SELECT) {
        Json *actions = get(app.lib.data, "actions");
        EACH (actions, i)
            if (command_id(id(at(actions, i))) == e->tool) {
                tip = text(at(actions, i), "hint");
                break;
            }
    }
    snprintf(hint, sizeof hint, "%s   %s    %.2f x %.2f in    %.0f%%    %d selected\n%s", text(s, "number"),
             text(s, "name"), b.w, b.h, 100 * e->zoom, selected_count0(e), tip);
    wide(wide0, COUNT(wide0), hint);
    SetDlgItemTextW(e->owner, 26, wide0);
}
static void reload_sheet(SheetEditor *e) {
    HWND h = e->owner;
    Json *a = get(e->layout, "sheets"), *items = items_of(e), *o = primary(e);
    e->updating = true;
    for (int k = 0; k < 2; k++) {
        HWND list = GetDlgItem(h, 10 + k);
        int top = ListBox_GetTopIndex(list);
        SendMessageW(list, WM_SETREDRAW, FALSE, 0);
        ListBox_ResetContent(list);
        if (!k)
            ListBox_AddString(list, L"0   Page Template");
        Json *rows = k ? items : a;
        EACH (rows, i) {
            Json *r = at(rows, i);
            char buf[1024];
            wchar_t w[1024];
            if (k)
                snprintf(buf, sizeof buf, "%s%s   %s", sheet_hidden(e->layout, r) ? "(Hidden) " : "",
                         sheet_item_name(r), get(r, "text") ? text(r, "text") : text(r, "title"));
            else
                snprintf(buf, sizeof buf, "%s   %s", text(r, "number"), text(r, "name"));
            wide(w, COUNT(w), buf);
            ListBox_AddString(list, w);
        }
        if (top > 0)
            ListBox_SetTopIndex(list, top);
        if (k) {
            EACH (items, i)
                if (i < MAX_SHEET_ITEMS && e->selected[i])
                    ListBox_SetSel(list, TRUE, i);
            if (e->item >= 0)
                ListBox_SetCaretIndex(list, e->item);
        } else
            ListBox_SetCurSel(list, e->page + 1);
        SendMessageW(list, WM_SETREDRAW, TRUE, 0);
        InvalidateRect(list, NULL, TRUE);
    }
    bool scaled = is(o, "kind", "plan") || is(o, "kind", "elevation");
    EnableWindow(GetDlgItem(h, 24), scaled);
    ComboBox_SetCurSel(GetDlgItem(h, 24), scaled ? scale_index(o) : -1);
    EnableWindow(GetDlgItem(h, 19), o != NULL);
    EnableWindow(GetDlgItem(h, 20), scaled);
    EnableWindow(GetDlgItem(h, 21), selected_count0(e) > 0);
    const int page_actions[] = {LY_AFTER, LY_COPY, LY_DELETE, LY_UP, LY_DOWN, LY_SHEET_SETUP};
    for (int i = 0; i < COUNT(page_actions); i++)
        EnableWindow(GetDlgItem(h, 13 + i), page_available(page_actions[i], e->page, count(a)));
    for (int i = 39; i <= 41; i++)
        EnableWindow(GetDlgItem(h, i), count(a) > 0);
    EnableWindow(GetDlgItem(h, 36), app.doc.current > 0);
    EnableWindow(GetDlgItem(h, 37), app.doc.current < app.doc.last);
    CheckDlgButton(h, 38, e->snap ? BST_CHECKED : BST_UNCHECKED);
    ComboBox_SetCurSel(GetDlgItem(h, 35), e->tool == LY_SELECT ? 0 : e->tool - LY_TEXT + 1);
    e->updating = false;
    InvalidateRect(e->canvas, NULL, FALSE);
    if (workspace_active() == h) {
        layout_checks(GetMenu(app.main));
        tools_refresh();
        browser_refresh(P_LAYERS, true);
        browser_refresh(P_PROJECT, false);
        status();
    }
}

/* The Layers panel reads the active draft, including page zero, and
   writes through the same undoable path as the layout editor. */
Json *sheet_layer_items(int *selected0) {
    HWND h = workspace_find(SHEETS);
    SheetEditor *e = h && workspace_active() == h ? (SheetEditor *)GetWindowLongPtrW(h, DWLP_USER) : NULL;
    if (!e || !e->layout)
        return NULL;
    sync_sheet(e, false);
    if (selected0)
        *selected0 = e->item;
    return items_of(e);
}
bool choose_sheet_layer(int index, const char *set_id) {
    HWND h = workspace_find(SHEETS);
    Json *o = at(sheet_layer_items(NULL), index);
    SheetEditor *e = h ? (SheetEditor *)GetWindowLongPtrW(h, DWLP_USER) : NULL;
    if (!o || !e || e->gesture != IDLE || e->applying ||
        (set_id && (!is(o, "kind", "plan") || (*set_id && !find_id(get(plan(), "layerSets"), set_id)))))
        return false;
    choose_one(e, index);
    if (set_id) {
        setstr(o, "layerSetId", set_id);
        remember_sheet(e);
    }
    reload_sheet(e);
    return true;
}
bool title_block_dialog(HWND owner, Json *block) {
    const Setting title[] = {{L"Project", "project", L"Project", LABEL},
                             {L"Project", "address", L"Address", LABEL},
                             {L"Project", "client", L"Client", LABEL},
                             {L"Project", "designer", L"Designer", LABEL},
                             {L"Project", "company", L"Company", LABEL},
                             {L"Project", "phone", L"Phone", LABEL},
                             {L"Project", "date", L"Date (blank for today)", LABEL},
                             {L"Project", "revision", L"Revision", LABEL},
                             {L"Project", "notes", L"Notes", LABEL}};
    Inspector ui = {L"Title Block", block, title, COUNT(title), owner};
    return inspect_settings(&ui);
}
static bool page_properties(SheetEditor *e, int cmd) {
    Json *s = page_of(e), *layout = e->layout, *d = get(layout, "defaults");
    Json *a = get(layout, "sheets");
    if (cmd == LY_TITLE || (cmd == LY_PAGE_INFO && e->page < 0))
        return title_block_dialog(e->owner, get(layout, "titleBlock"));
    if (cmd == LY_SETUP) {
        const Setting fields[] = {
            {L"Layout Pages", "paper", L"Paper size", CHOICE, 4, 0, 0, PAPER_CHOICES},
            {L"Layout Pages", "orientation", L"Orientation", CHOICE, 0, 0, 0, ORIENTATION_CHOICES},
            {L"Layout Pages", "strip", L"Title strip", CHOICE, 0, 0, 0,
             "auto=Automatic|right=Right|bottom=Bottom|none=None"},
            {L"Layout Pages", "margin", L"Border margin", PAPER_LENGTH, .5, .1, 2},
            {L"Layout Pages", "_note", L"Apply changes to", READ_FIELD, 0, 0, 0, "Every layout page"}};
        Json *draft = copy(d);
        setstr(draft, "paper", text(s, "paper"));
        setstr(draft, "orientation", text(s, "orientation"));
        Inspector ui = {L"Drawing Sheet Setup", draft, fields, COUNT(fields), e->owner};
        bool ok = inspect_settings(&ui);
        if (ok) {
            bool resize0 = false;
            // Preserve intentional differences between pages for options left alone.
            for (int j = 0; j < 4; j++) {
                const char *key = fields[j].path;
                Json *value = get(draft, key);
                if (!value || json_stamp(0, value) == json_stamp(0, get(j < 2 ? s : d, key)))
                    continue;
                put(d, key, copy(value));
                resize0 = true;
                if (j < 2)
                    EACH (a, i)
                        put(at(a, i), key, copy(value));
            }
            if (resize0) {
                EACH (a, i)
                    adjust_paper(layout, at(a, i));
                rebuild_master(e);
                adjust_paper(layout, e->master);
                home_sheet(e);
            }
        }
        drop(draft);
        return ok;
    }
    const Setting setup[] = {{L"Paper", "paper", L"Default paper", CHOICE, 4, 0, 0, PAPER_CHOICES},
                             {L"Paper", "orientation", L"Orientation", CHOICE, 0, 0, 0, ORIENTATION_CHOICES},
                             {L"Paper", "apply", L"Apply paper to existing pages", CHECK_BOX},
                             {L"Paper", "strip", L"Title strip", CHOICE, 0, 0, 0,
                              "auto=Automatic|right=Right|bottom=Bottom|none=None"},
                             {L"Paper", "margin", L"Margin", PAPER_LENGTH, .5, .1, 2},
                             {L"Paper", "border", L"Draw border", CHECK_BOX, 1}};
    const Setting props[] = {{L"Page", "name", L"Page title", LABEL},
                             {L"Page", "description", L"Description", LABEL},
                             {L"Page", "number", L"Page number", LABEL},
                             {L"Page", "customNumber", L"Keep custom number", CHECK_BOX},
                             {L"Page", "inTable", L"Include in page table", CHECK_BOX, 1},
                             {L"Page", "noMaster", L"Hide page template", CHECK_BOX},
                             {L"Page", "paper", L"Paper", CHOICE, 4, 0, 0, PAPER_CHOICES},
                             {L"Page", "orientation", L"Orientation", CHOICE, 0, 0, 0, ORIENTATION_CHOICES}};
    bool defaults = cmd == LY_PAGE_SETUP;
    if (!defaults && e->page < 0)
        return false;
    Json *o = defaults ? d : s;
    bool horizontal = is(o, "orientation", "landscape");
    char paper0[64];
    snprintf(paper0, sizeof paper0, "%s", text(o, "paper"));
    char number0[1024];
    snprintf(number0, sizeof number0, "%s", text(o, "number"));
    Inspector ui = {defaults ? L"Layout Page Setup" : L"Layout Page Information", o, defaults ? setup : props,
                    defaults ? COUNT(setup) : COUNT(props), e->owner};
    if (!inspect_settings(&ui))
        return false;
    if (defaults) {
        if (flag(o, "apply"))
            EACH (a, i) {
                setstr(at(a, i), "paper", text(d, "paper"));
                setstr(at(a, i), "orientation", text(d, "orientation"));
                adjust_paper(layout, at(a, i));
            }
        unset(o, "apply");
        rebuild_master(e);
        adjust_paper(layout, e->master);
        home_sheet(e);
    } else {
        if (*text(o, "number") && !is(o, "number", number0))
            setbool(o, "customNumber", true);
        if (!*text(o, "number"))
            unset(o, "customNumber");
        if (!*text(o, "name"))
            setstr(o, "name", "Sheet");
        if (!is(o, "paper", paper0) || horizontal != is(o, "orientation", "landscape"))
            adjust_paper(layout, s);
        renumber(a);
        home_sheet(e);
    }
    return true;
}
static void layer_display(SheetEditor *e) {
    static const Setting fields[] = {{L"Layers", "views", L"Layout boxes (views)", CHECK_BOX, 1},
                                     {L"Layers", "schedules", L"Schedules and tables", CHECK_BOX, 1},
                                     {L"Layers", "text", L"Text and callouts", CHECK_BOX, 1},
                                     {L"Layers", "dims", L"Dimensions", CHECK_BOX, 1},
                                     {L"Layers", "cad", L"CAD lines and shapes", CHECK_BOX, 1},
                                     {L"Layers", "pictures", L"Pictures", CHECK_BOX, 1}};
    Json *draft = node(OBJECT), *hidden = get(e->layout, "hidden");
    EACH (hidden, i)
        setbool(draft, str(at(hidden, i)), false);
    Inspector ui = {L"Layout Page Display Options", draft, fields, COUNT(fields), e->owner};
    if (inspect_settings(&ui)) {
        Json *next = node(ARRAY);
        EACH (hidden, i) {
            const char *key = str(at(hidden, i));
            bool known = false;
            for (int j = 0; j < COUNT(fields); j++)
                known |= SAME(key, fields[j].path);
            if (*key && !known)
                push(next, string_value(key));
        }
        for (int i = 0; i < COUNT(fields); i++)
            if (!option(draft, fields[i].path, true))
                push(next, string_value(fields[i].path));
        if (count(next))
            put(e->layout, "hidden", next);
        else {
            unset(e->layout, "hidden");
            drop(next);
        }
    }
    drop(draft);
}
static void edit_revision(SheetEditor *e, bool choose) {
    Json *a = get(e->layout, "revisions"), *sheets = get(e->layout, "sheets");
    int index = -1;
    if (choose) {
        Json *rows = node(ARRAY);
        list_row(rows, "Add revision", NULL);
        EACH (a, i) {
            Json *r = at(a, i);
            char label[1024];
            snprintf(label, sizeof label, "%s   %s   %s", text(r, "number"), text(r, "date"),
                     text(r, "description"));
            Json *s = find_id(sheets, text(r, "sheetId"));
            list_row(rows, label, s ? text(s, "name") : "All pages");
        }
        index = choose_item(e->owner, L"Layout Revisions", rows, 0, L"Edit") - 1;
        drop(rows);
        if (index < -1)
            return;
    }
    Json *r = at(a, index), *draft = r ? copy(r) : node(OBJECT);
    if (!r) {
        if (count(a) >= MAX_REVISIONS) {
            warning(e->owner, L"This layout already has 2,048 revisions.");
            drop(draft);
            return;
        }
        SYSTEMTIME time0;
        GetLocalTime(&time0);
        char buf[32];
        snprintf(buf, sizeof buf, "%04u-%02u-%02u", time0.wYear, time0.wMonth, time0.wDay);
        setstr(draft, "date", buf);
        snprintf(buf, sizeof buf, "%d", count(a) + 1);
        setstr(draft, "number", buf);
        if (e->page >= 0)
            setstr(draft, "sheetId", id(page_of(e)));
    }
    Json *pages = node(ARRAY), *all = push(pages, node(OBJECT));
    setstr(all, "id", "");
    setstr(all, "label", "All pages");
    EACH (sheets, i) {
        Json *item = push(pages, node(OBJECT));
        setstr(item, "id", id(at(sheets, i)));
        setstr(item, "name", text(at(sheets, i), "name"));
    }
    Setting fields[] = {{L"Revision", "number", L"Revision number", LABEL},
                        {L"Revision", "date", L"Date", LABEL},
                        {L"Revision", "description", L"Description", LABEL},
                        {L"Revision", "by", L"By", LABEL},
                        {L"Revision", "sheetId", L"Applies to", CHOICE, 0, 0, 0, NULL, pages},
                        {L"Revision", "remove", L"Delete revision", CHECK_BOX}};
    Inspector ui = {L"Layout Revision", draft, fields, COUNT(fields) - (r == NULL), e->owner};
    if (inspect_settings(&ui)) {
        if (r && flag(draft, "remove"))
            remove_at(a, index);
        else {
            if (!r)
                r = create(e->layout, "revisions", NULL);
            merge_fields(r, draft);
            if (!*text(r, "sheetId"))
                unset(r, "sheetId");
            setstr(get(e->layout, "titleBlock"), "revision", text(r, "number"));
        }
    }
    drop(pages);
    drop(draft);
}
/* Layer sets are shared across undo steps. Keep the drawing's original
   reference when one disappears, and show how the view is being drawn. */
static Json *drawing_layer_options(Json *o) {
    Json *sets = get(plan(), "layerSets"), *options = node(ARRAY);
    const char *key = text(o, "layerSetId");
    setstr(list_row(options, "Active layer set", NULL), "id", "");
    EACH (sets, i) {
        Json *set = at(sets, i);
        setstr(list_row(options, text(set, "name"), NULL), "id", id(set));
    }
    if (*key && !find_id(sets, key))
        setstr(list_row(options, "Deleted layer set (using active set)", NULL), "id", key);
    return options;
}
static int drawing_sources(Json *o, Json *rows);
static void change_drawing_view(Json *o, const char *key, bool fit);
static void edit_item(SheetEditor *e, int cmd) {
    Json *o = primary(e);
    if (!o)
        return;
    bool two = two_point_item(o), view = is(o, "kind", "view3d"), plan0 = is(o, "kind", "plan"),
         elev = is(o, "kind", "elevation");
    if (is(o, "kind", "schedule") && cmd != LY_FRAME) {
        bool sum = flag(o, "sumSimilar");
        schedule_options(e->owner, o, text(o, "scheduleId"), &sum);
        return;
    }
    if (is(o, "kind", "text") && cmd == LY_EDIT) {
        edit_note_text(e->owner, o, false);
        return;
    }
    Setting f[32];
    int n = 0;
    const wchar_t *tab = L"Item";
    Json *layers = plan0 ? drawing_layer_options(o) : NULL;
    Json *sources = (view || elev) ? node(ARRAY) : NULL;
    int initial = sources ? drawing_sources(o, sources) : -1;
    if (view || plan0 || elev) {
        f[n++] = (Setting){tab, "title", L"View title", LABEL};
        f[n++] = (Setting){tab, "showTitle", L"Show title", CHECK_BOX, 1};
        f[n++] = (Setting){tab, "border", L"Draw border", CHECK_BOX};
        if (sources)
            f[n++] = (Setting){tab, "_sourceView", L"Source view", CHOICE, initial, 0, 0, NULL, sources};
        if (plan0) {
            f[n++] = (Setting){tab, "levelId", L"Floor", CHOICE, 0, 0, 0, NULL, get(plan(), "levels")};
            f[n++] = (Setting){tab, "layerSetId", L"Layer set", CHOICE, 0, 0, 0, NULL, layers};
            f[n++] = (Setting){tab, "mono", L"Black and white", CHECK_BOX};
        }
        if (plan0 || elev) {
            f[n++] = (Setting){tab, "scale", L"Scale", CHOICE, 4, 0, 0, SCALE_CHOICES};
            f[n++] = (Setting){tab, "cx", L"View center X", DISTANCE};
            f[n++] = (Setting){tab, "cy", L"View center Y", DISTANCE};
        }
        if (view) {
            f[n++] =
                (Setting){tab, "style", L"Drawing style", CHOICE, 0, 0, 0, "image=Live image|lines=Plot lines"};
            f[n++] = (Setting){tab, "always", L"Always update", CHECK_BOX};
        }
    } else if (is(o, "kind", "text")) {
        f[n++] = (Setting){tab, "bold", L"Bold", CHECK_BOX};
        f[n++] = (Setting){tab, "italic", L"Italic", CHECK_BOX};
        f[n++] = (Setting){tab, "underline", L"Underline", CHECK_BOX};
        f[n++] = (Setting){tab, "align", L"Alignment", CHOICE, 0, 0, 0, "left=Left|center=Center|right=Right"};
        f[n++] = (Setting){tab, "border", L"Draw border", CHECK_BOX};
        f[n++] = (Setting){tab, "color", L"Text color", HEX_COLOR};
        f[n++] = (Setting){tab,
                           "help",
                           L"Double-click to edit text",
                           READ_FIELD,
                           0,
                           0,
                           0,
                           "%project%   %page%   %sheet_name%   %scale%"};
    } else if (is(o, "kind", "callout")) {
        f[n++] = (Setting){tab, "shape", L"Shape", CHOICE,
                           0,   0,       0,        "circle=Circle|split=Split circle|box=Box|hexagon=Hexagon"};
        f[n++] = (Setting){tab, "text", L"Main text", LABEL};
        f[n++] = (Setting){tab, "sub", L"Lower text", LABEL};
        f[n++] = (Setting){tab, "weight", L"Line weight (mm)", REAL_VALUE, .35, .05, 4};
    } else if (is(o, "kind", "dim")) {
        f[n++] = (Setting){tab,
                           "measure",
                           L"Measure at scale",
                           CHOICE,
                           0,
                           0,
                           0,
                           "auto=Automatic|page=Paper inches|" SCALE_CHOICES};
        f[n++] = (Setting){tab, "offset", L"Dimension offset", PAPER_LENGTH, .375, -100, 100};
    } else if (is(o, "kind", "table")) {
        f[n++] = (Setting){tab, "table", L"Contents", CHOICE, 0, 0, 0, "pages=Page index|revisions=Revisions"};
        f[n++] = (Setting){tab, "showTitle", L"Show title", CHECK_BOX, 1};
    } else if (is(o, "kind", "image"))
        f[n++] = (Setting){tab, "border", L"Draw border", CHECK_BOX};
    else if (!is(o, "kind", "schedule")) {
        f[n++] = (Setting){tab, "color", L"Line color", HEX_COLOR};
        f[n++] = (Setting){tab, "weight", L"Line weight (mm)", REAL_VALUE, .35, .05, 4};
        if (is(o, "kind", "line")) {
            f[n++] = (Setting){tab, "dash", L"Dashed line", CHECK_BOX};
            f[n++] = (Setting){tab, "arrowStart", L"Start arrow", CHECK_BOX};
            f[n++] = (Setting){tab, "arrowEnd", L"End arrow", CHECK_BOX};
        } else if (!is(o, "kind", "cloud"))
            f[n++] = (Setting){tab, "fill", L"Fill (blank for none)", HEX_COLOR};
    }
    if (get(o, "fontSize") || is(o, "kind", "text") || is(o, "kind", "dim") || is(o, "kind", "callout") ||
        is(o, "kind", "table"))
        f[n++] = (Setting){tab, "fontSize", L"Character height", PAPER_HEIGHT, 10, 3, 144};
    tab = L"Frame";
    f[n++] = (Setting){tab, "x", L"Left", PAPER_LENGTH, 0, -5000, 5000};
    f[n++] = (Setting){tab, "y", L"Top", PAPER_LENGTH, 0, -5000, 5000};
    f[n++] = (Setting){tab, "w", two ? L"Horizontal span" : L"Width", PAPER_LENGTH, 4, two ? -5000 : .05, 5000};
    if (!is(o, "kind", "table") && !is(o, "kind", "schedule") && !is(o, "kind", "text"))
        f[n++] =
            (Setting){tab, "h", two ? L"Vertical span" : L"Height", PAPER_LENGTH, 3, two ? -5000 : .05, 5000};
    Inspector ui = {L"Layout Item", o, f, n, e->owner, cmd == LY_FRAME ? tab : NULL};
    Json *old = is(o, "kind", "plan") ? find_id(get(plan(), "levels"), text(o, "levelId")) : NULL;
    if (inspect_settings(&ui)) {
        if (!*text(o, "fill"))
            unset(o, "fill");
        if (sources && get(o, "_sourceView")) {
            const char *key = text(o, "_sourceView");
            if (!SAME(key, id(at(sources, initial))) && find_id(sources, key))
                change_drawing_view(o, key, false);
            unset(o, "_sourceView");
        }
        if (is(o, "kind", "plan") && (!old || !is(o, "levelId", id(old)))) {
            char title[256];
            plan_title(old, title);
            if (!*text(o, "title") || !old || !_stricmp(text(o, "title"), title)) {
                plan_title(find_id(get(plan(), "levels"), text(o, "levelId")), title);
                setstr(o, "title", title);
            }
        }
    }
    drop(layers);
    drop(sources);
}

static void refresh_primary(SheetEditor *e) {
    if (e->item >= 0 && e->item < MAX_SHEET_ITEMS && e->selected[e->item] && primary(e))
        return;
    e->item = -1;
    EACH (items_of(e), i)
        if (i < MAX_SHEET_ITEMS && e->selected[i]) {
            e->item = i;
            break;
        }
}
static bool copy_items(SheetEditor *e) {
    if (!selected_count0(e))
        return false;
    Json *a = items_of(e), *items = node(ARRAY);
    EACH (a, i)
        if (i < MAX_SHEET_ITEMS && e->selected[i])
            push(items, copy(at(a, i)));
    Json *pictures = copy_sheet_pictures(e->layout, items);
    if (!pictures) {
        drop(items);
        warning(e->owner,
                L"Could not copy the selection. Check for missing pictures or more than 12 MB of pictures.");
        return false;
    }
    drop(e->clipboard);
    drop(e->clip_images);
    e->clipboard = items;
    e->clip_images = pictures;
    return true;
}
static void paste_items(SheetEditor *e, bool hold) {
    Json *a = items_of(e);
    if (!a || a->kind != ARRAY || !count(e->clipboard))
        return;
    if (count(a) + count(e->clipboard) > MAX_SHEET_ITEMS) {
        warning(e->owner, L"A page can hold up to 2,048 items.");
        return;
    }
    Json *items = copy(e->clipboard);
    if (!paste_sheet_pictures(e->layout, items, e->clip_images)) {
        drop(items);
        warning(e->owner, L"These pictures would exceed the layout limit of 256 pictures or 12 MB.");
        return;
    }
    /* Keep the original coordinates on other pages and after Cut. */
    V delta = v(0, 0);
    if (!hold && find_id(a, id(at(items, 0))))
        delta = v(.25, .25);
    choose_one(e, -1);
    int next = count(a);
    EACH (items, i) {
        Json *o = create(e->page < 0 ? e->layout : page_of(e), e->page < 0 ? "master" : "items", NULL);
        if (!o || next >= MAX_SHEET_ITEMS)
            break;
        unset(at(items, i), "id");
        merge_fields(o, at(items, i));
        setxy(o, add(xy(o), delta));
        e->item = next++;
        e->selected[e->item] = true;
    }
    drop(items);
}
static void arrange_items(SheetEditor *e, int cmd) {
    Json *a = items_of(e);
    int n = count(a), total = selected_count0(e);
    if (!a || a->kind != ARRAY || !total || total > n || n > MAX_SHEET_ITEMS)
        return;
    if (cmd == LY_FRONT || cmd == LY_BACK) {
        Json **reorder = calloc((size_t)n, sizeof *reorder);
        if (!reorder)
            return;
        int pos = 0;
        for (int pass = 0; pass < 2; pass++) {
            bool sel = (cmd == LY_FRONT) == (pass != 0);
            EACH (a, i)
                if (e->selected[i] == sel) {
                    reorder[pos] = at(a, i);
                    pos++;
                }
        }
        memcpy(a->child, reorder, (size_t)n * sizeof *reorder);
        free(reorder);
        int index = cmd == LY_BACK ? 0 : n - total;
        choose_one(e, index);
        for (int i = 1; i < total; i++)
            e->selected[index + i] = true;
        return;
    }
    if (total < 2)
        return;
    Bounds all = {0};
    Bounds *rects = calloc((size_t)n, sizeof *rects);
    if (!rects)
        return;
    bool vertical = cmd == LY_SPREAD_V;
    int order[MAX_SHEET_ITEMS], k = 0;
    double size = 0;
    EACH (a, i)
        if (e->selected[i]) {
            Bounds b = sheet_bounds(e->layout, page_of(e), at(a, i));
            rects[i] = b;
            include(&all, b.lo);
            include(&all, b.hi);
            size += vertical ? b.hi.y - b.lo.y : b.hi.x - b.lo.x;
            int j = k++;
            while (j > 0 &&
                   (vertical ? rects[order[j - 1]].lo.y > b.lo.y : rects[order[j - 1]].lo.x > b.lo.x)) {
                order[j] = order[j - 1];
                j--;
            }
            order[j] = i;
        }
    double pos = vertical ? all.lo.y : all.lo.x;
    double gap = ((vertical ? all.hi.y : all.hi.x) - pos - size) / (total - 1);
    for (int j = 0; j < k; j++) {
        int i = order[j];
        Json *o = at(a, i);
        Bounds b = rects[i];
        V d = v(0, 0);
        switch (cmd) {
        case LY_LEFT_ALIGN:
            d.x = all.lo.x - b.lo.x;
            break;
        case LY_RIGHT_ALIGN:
            d.x = all.hi.x - b.hi.x;
            break;
        case LY_TOP_ALIGN:
            d.y = all.lo.y - b.lo.y;
            break;
        case LY_BOTTOM_ALIGN:
            d.y = all.hi.y - b.hi.y;
            break;
        case LY_CENTER_H:
            d.x = (all.lo.x + all.hi.x - b.lo.x - b.hi.x) * .5;
            break;
        case LY_CENTER_V:
            d.y = (all.lo.y + all.hi.y - b.lo.y - b.hi.y) * .5;
            break;
        case LY_SPREAD_H:
            d.x = pos - b.lo.x;
            pos += gap + b.hi.x - b.lo.x;
            break;
        case LY_SPREAD_V:
            d.y = pos - b.lo.y;
            pos += gap + b.hi.y - b.lo.y;
            break;
        }
        setxy(o, add(xy(o), d));
    }
    free(rects);
}
static struct {
    char scale[16], style[16], ortho[16];
    bool show;
} last_send = {"", "image", "lines", true};
static void view_choices(Json *rows, bool elevation, bool insert) {
    if (elevation) {
        if (insert)
            setstr(list_row(rows, "All four exterior elevations", NULL), "id", "all");
        const char *sides[] = {"front", "back", "left", "right"};
        const char *names[] = {"Front elevation", "Rear elevation", "Left elevation", "Right elevation"};
        for (int i = 0; i < 4; i++)
            setstr(list_row(rows, names[i], NULL), "id", sides[i]);
    } else {
        if (insert) {
            setstr(list_row(rows, "Front perspective (whole house)", NULL), "id", "front");
            setstr(list_row(rows, "Rear perspective (whole house)", NULL), "id", "rear");
        }
        setstr(list_row(rows, "Current 3D view", NULL), "id", "current");
    }
    Json *cams = get(plan(), "cameras");
    EACH (cams, i) {
        Json *c = at(cams, i);
        if (elevation && !is(c, "kind", "orthographic"))
            continue;
        char key[64], label[512];
        snprintf(key, sizeof key, "cam:%d", i);
        format_utf8(label, sizeof label, "Saved view: %.460s", text(c, "name"));
        setstr(list_row(rows, label, NULL), "id", key);
    }
}
static Json *view_source(int cmd, Json *options, Json *current) {
    if (cmd == LY_PLAN)
        return find_id(get(plan(), "levels"), text(options, "levelId"));
    const char *view = text(options, "view");
    if (!strncmp(view, "cam:", 4))
        return at(get(plan(), "cameras"), atoi(view + 4));
    if (SAME(view, "current"))
        return current ? current : recent_camera_pose();
    return NULL;
}
static const char live_styles[] =
    "image=Live view, update on demand|always=Live view, always update|lines=Plot lines";
static bool send_options(HWND owner, Json *options, Json *layout, int cmd, Json *current) {
    const bool from_camera = cmd == LY_SEND && current;
    const bool ortho = from_camera && is(current, "kind", "orthographic");
    const bool floor0 = cmd == LY_PLAN || (cmd == LY_SEND && !from_camera);
    const bool elevation = cmd == LY_ELEVATION;
    const wchar_t *title = cmd == LY_3D ? L"Add 3D View"
                           : elevation  ? L"Add Elevation View"
                                        : L"Send to Layout";
    Json *sheets = get(layout, "sheets"), *pages = node(ARRAY), *views = node(ARRAY);
    Json *page0 = find_id(sheets, active_sheet);
    if (!page0)
        page0 = at(sheets, 0);
    EACH (sheets, i) {
        Json *s = at(sheets, i);
        char key[32], label[640];
        snprintf(key, sizeof key, "%d", i);
        format_utf8(label, sizeof label, "%.80s   %.512s", text(s, "number"), text(s, "name"));
        setstr(list_row(pages, label, NULL), "id", key);
        if (s == page0 && (cmd == LY_3D || !count(get(s, "items"))))
            setstr(options, "page", key);
    }
    setstr(list_row(pages, "New page", NULL), "id", "new");
    if (!get(options, "page"))
        setstr(options, "page", "new");
    setbool(options, "show", last_send.show);
    Setting fields[8];
    int n = 0;
    const wchar_t *group = L"Source View";
    if (floor0) {
        setstr(options, "levelId", level_id());
        setstr(options, "layerSetId", text(plan(), "activeLayerSet"));
        fields[n++] = (Setting){group, "levelId", L"Floor", CHOICE, 0, 0, 0, NULL, get(plan(), "levels")};
        fields[n++] =
            (Setting){group, "layerSetId", L"Layer set", CHOICE, 0, 0, 0, NULL, get(plan(), "layerSets")};
    } else if (from_camera) {
        fields[n++] = (Setting){group,
                                "camera",
                                ortho ? L"Orthographic view" : L"Camera view",
                                READ_FIELD,
                                0,
                                0,
                                0,
                                text(current, "name")};
        setstr(options, "view", "current");
    } else {
        view_choices(views, elevation, true);
        setstr(options, "view", id(at(views, 0)));
        fields[n++] =
            (Setting){group, "view", elevation ? L"Elevation" : L"3D view", CHOICE, 0, 0, 0, NULL, views};
    }
    if (!floor0 && !elevation) {
        const char *styles =
            ortho         ? "lines=Plot lines to scale|image=Live view, update on demand|picture=Static picture"
            : from_camera ? "image=Live view, update on demand|always=Live view, always update|lines=Plot "
                            "lines|picture=Static picture"
                          : live_styles;
        setstr(options, "style", ortho ? last_send.ortho : last_send.style);
        if (!from_camera && is(options, "style", "picture"))
            setstr(options, "style", "image");
        fields[n++] = (Setting){group, "style", L"Send as", CHOICE, 0, 0, 0, styles};
    }
    if (floor0 || elevation || ortho) {
        Json *setup = drawing_setup(plan());
        const char *scale = last_send.scale;
        if (!*scale || (ortho && SAME(scale, "auto")))
            scale = text(setup, "scale");
        setstr(options, "scale", elevation ? "auto" : scale);
        drop(setup);
        fields[n++] = (Setting){group,
                                "scale",
                                L"Drawing scale",
                                CHOICE,
                                0,
                                0,
                                0,
                                ortho ? SCALE_CHOICES : "auto=Fit to sheet|" SCALE_CHOICES};
    }
    fields[n++] = (Setting){group, "page", L"Send to layout page", CHOICE, 0, 0, 0, NULL, pages};
    fields[n++] = (Setting){group, "show", L"Show page after sending", CHECK_BOX, 1};
    if (cmd != LY_3D)
        fields[n++] = (Setting){
            group,       "tip",
            L"Position", READ_FIELD,
            0,           0,
            0,           "Click to place a single view on the page. Esc keeps the suggested position."};
    Inspector ui = {title, options, fields, n, owner};
    bool ok = inspect_settings(&ui);
    if (ok) {
        if (floor0 || ortho)
            snprintf(last_send.scale, sizeof last_send.scale, "%s", text(options, "scale"));
        if (from_camera)
            snprintf(ortho ? last_send.ortho : last_send.style, sizeof last_send.style, "%s",
                     text(options, "style"));
        last_send.show = flag(options, "show");
    }
    drop(views);
    drop(pages);
    return ok;
}
static void send_layout_view(HWND owner, int cmd) {
    Json *layout = layout_draft(plan());
    if (!layout) {
        warning(owner, L"This project's layout data is incomplete.");
        return;
    }
    Json *current = NULL, *options = node(OBJECT);
    if ((cmd == LY_SEND || cmd == LY_3D) && app.view != PLAN_VIEW) {
        current = node(OBJECT);
        capture_camera(current);
        Json *saved = current_camera();
        if (saved)
            setstr(current, "id", id(saved));
        setstr(current, "name", saved ? text(saved, "name") : camera_type_name(current));
    }
    if (!send_options(owner, options, layout, cmd, current))
        goto done;
    bool show = flag(options, "show");
    int kind = cmd == LY_SEND ? (current ? LY_3D : LY_PLAN) : cmd;
    if (current && cmd == LY_SEND && is(current, "kind", "orthographic") && is(options, "style", "lines"))
        kind = LY_ELEVATION;
    Json *sheets = get(layout, "sheets"), *source = view_source(kind, options, current);
    bool add = is(options, "page", "new"), all = kind == LY_ELEVATION && is(options, "view", "all");
    int index = add ? count(sheets) : atoi(text(options, "page"));
    Json *s = add ? insert_sheet(layout, index, at(sheets, index - 1), false) : at(sheets, index);
    if (!s) {
        warning(owner, L"This layout already has 128 pages.");
        goto done;
    }
    if (add) {
        char title[256];
        plan_title(kind == LY_PLAN ? source : NULL, title);
        setstr(s, "name", kind == LY_PLAN ? title : kind == LY_ELEVATION ? "Elevations" : "3D Views");
    }
    Json *items = get(s, "items");
    if (count(items) > MAX_SHEET_ITEMS - (all ? 4 : 1)) {
        warning(owner, L"A page can hold up to 2,048 items.");
        goto done;
    }
    HCURSOR cursor = SetCursor(LoadCursor(NULL, IDC_WAIT));
    bool ok;
    if (all)
        ok = sheet_elevations(layout, s, is(options, "scale", "auto") ? -1 : scale_index(options));
    else {
        Json *o = send_sheet_view(layout, s, kind, source, options);
        ok = o != NULL;
        if (o)
            free_position(layout, s, o);
    }
    SetCursor(cursor);
    if (!ok) {
        warning(owner, is(options, "style", "picture")
                           ? L"Could not capture the view. Check the layout picture limit of 12 MB."
                           : L"Could not place the view. Check the source drawing and page size.");
        goto done;
    }
    if (!apply_layout(plan(), layout)) {
        warning(owner, L"The view could not be added to this layout.");
        goto done;
    }
    layout = NULL;
    if (!commit_action(&app.doc, "Send to Layout")) {
        select_one(NULL);
        refresh();
        warning(owner, app.doc.edit_error ? app.doc.edit_error : L"The view could not be sent to the layout.");
        goto done;
    }
    refresh();
    Json *dest = at(property(plan(), "layout.sheets"), index);
    if (show) {
        if (!show_layout_page(id(dest))) {
            warning(owner, L"The view was saved. Close an unused tab to open the layout.");
            goto done;
        }
        HWND h = workspace_find(SHEETS);
        SheetEditor *e = (SheetEditor *)GetWindowLongPtrW(h, DWLP_USER);
        choose_one(e, count(items_of(e)) - 1);
        if (all)
            for (int i = 1; i < 4 && e->item >= i; i++)
                e->selected[e->item - i] = true;
        e->placing = !all && cmd != LY_3D && primary(e);
        e->end = xy(primary(e));
        reload_sheet(e);
        SetFocus(e->canvas);
    } else
        SetWindowTextW(app.status, L"View sent to layout.");
done:
    drop(layout);
    drop(options);
    drop(current);
}
static int drawing_sources(Json *o, Json *rows) {
    bool elevation = is(o, "kind", "elevation");
    if (is(o, "kind", "plan")) {
        Json *levels = get(plan(), "levels");
        EACH (levels, i)
            setstr(list_row(rows, text(at(levels, i), "name"), NULL), "id", id(at(levels, i)));
        EACH (rows, i)
            if (is(o, "levelId", id(at(rows, i))))
                return i;
        return -1;
    }
    if (!elevation && (get(o, "pose") || *text(o, "imageId")))
        setstr(list_row(rows, "Captured view", NULL), "id", "captured");
    view_choices(rows, elevation, false);
    bool linked = *text(o, "cameraId") != 0;
    EACH (rows, i) {
        const char *key = id(at(rows, i));
        if (!linked && (elevation ? is(o, "side", key) : SAME(key, "captured")))
            return i;
        if (linked && !strncmp(key, "cam:", 4) &&
            is(o, "cameraId", id(at(get(plan(), "cameras"), atoi(key + 4)))))
            return i;
    }
    if (linked) {
        setstr(list_row(rows, "Deleted saved view", NULL), "id", "missing");
        return count(rows) - 1;
    }
    return -1;
}
static void change_drawing_view(Json *o, const char *key, bool fit) {
    if (!*key || SAME(key, "missing"))
        return;
    const bool elevation = is(o, "kind", "elevation"), current = SAME(key, "current"),
               captured = SAME(key, "captured");
    Json *cameras = get(plan(), "cameras");
    Json *old = find_id(cameras, text(o, "cameraId"));
    Json *source = current                    ? recent_camera_pose()
                   : !strncmp(key, "cam:", 4) ? at(cameras, atoi(key + 4))
                                              : NULL;
    const char *title = text(o, "title");
    bool automatic = !*title || (old && !_stricmp(title, text(old, "name"))) ||
                     (elevation && *text(o, "side") && !_stricmp(title, elevation_title(text(o, "side")))) ||
                     (!elevation && (!_stricmp(title, "3D View") || !_stricmp(title, "Rear Perspective") ||
                                     !_stricmp(title, "Front Perspective") ||
                                     !_stricmp(title, text(get(o, "pose"), "name"))));
    unset(o, "cameraId");
    unset(o, "side");
    if (!captured) {
        unset(o, "imageId");
        unset(o, "pose");
        if (current) {
            Json *pose = put(o, "pose", source ? copy(source) : node(OBJECT));
            if (!source)
                capture_camera(pose);
            unset(pose, "id");
        } else if (source)
            link_sheet_camera(o, source);
        else if (elevation)
            setstr(o, "side", key);
    }
    if (automatic) {
        const char *name = source && !current ? text(source, "name")
                           : elevation        ? elevation_title(key)
                                              : "3D View";
        setstr(o, "title", name);
    }
    if (fit)
        refit_box(o);
}
static void relink_view(SheetEditor *e) {
    Json *o = primary(e);
    bool floor0 = is(o, "kind", "plan");
    if (!floor0 && !is(o, "kind", "elevation") && !is(o, "kind", "view3d"))
        return;
    Json *rows = node(ARRAY);
    int start = drawing_sources(o, rows);
    int index = choose_item(e->owner, L"Choose a View", rows, start < 0 ? 0 : start, L"Choose");
    if (index >= 0 && index != start) {
        const char *key = id(at(rows, index));
        if (floor0) {
            Json *levels = get(plan(), "levels");
            char title[256];
            plan_title(find_id(levels, text(o, "levelId")), title);
            if (!*text(o, "title") || !_stricmp(text(o, "title"), title)) {
                plan_title(find_id(levels, key), title);
                setstr(o, "title", title);
            }
            setstr(o, "levelId", key);
            refit_box(o);
        } else
            change_drawing_view(o, key, true);
    }
    drop(rows);
}
static void add_table(SheetEditor *e) {
    bool sum = false;
    const char *key = choose_schedule(e->owner, &sum);
    if (!key)
        return;
    Json *a = items_of(e), *sheets = get(e->layout, "sheets");
    int start = count(sheets), n = count(a);
    if (n >= MAX_SHEET_ITEMS) {
        warning(e->owner, L"A page can hold up to 2,048 items.");
        return;
    }
    if (e->page < 0) {
        Json *o = create(e->layout, "master", NULL);
        setstr(o, "kind", "schedule");
        setstr(o, "scheduleId", key);
        setbool(o, "sumSimilar", sum);
        setnum(o, "fontSize", 9);
        setbool(o, "showTitle", true);
        setxy(o, v(1, 1));
        Json *t = schedule_content(plan(), o);
        if (!t || flag(t, "limited")) {
            remove_at(a, n);
            warning(e->owner, L"This schedule is unavailable or too large.");
            return;
        }
        setstr(o, "title", text(t, "title"));
        V size = schedule_dimensions(t, o, true);
        setnum(o, "w", size.x);
        setnum(o, "h", size.y);
        free_position(e->layout, page_of(e), o);
    } else if (!schedule_on_sheets(e->layout, e->page, key, sum)) {
        warning(e->owner, L"The schedule does not fit on these pages. Check the paper size and page count.");
        return;
    } else if (count(a) == n && count(sheets) > start)
        switch_sheet(e, e->page + 1);
    choose_one(e, count(items_of(e)) - 1);
}
static void add_picture(SheetEditor *e) {
    wchar_t *path = select_path(false, NULL, picture_filter());
    if (!path)
        return;
    bool added = layout_picture(e->layout, page_of(e), path, v(1, 1));
    free(path);
    if (!added) {
        warning(e->owner, L"Could not load the picture. Check the format and the 12 MB layout picture limit.");
        return;
    }
    choose_one(e, count(items_of(e)) - 1);
    free_position(e->layout, page_of(e), primary(e));
}
static void zoom_at(SheetEditor *e, double factor, V pos) {
    RECT r;
    GetClientRect(e->canvas, &r);
    double fit = fit_density(r, sheet_frame(e->layout, page_of(e)));
    double z = clamp(e->zoom * fit * factor, 4, 600) / fit;
    V center = v(r.right * .5, r.bottom * .5), shift = sub(pos, center);
    e->offset = sub(shift, mul(sub(shift, e->offset), z / e->zoom));
    e->zoom = z;
    InvalidateRect(e->canvas, NULL, FALSE);
}
static void zoom_center(SheetEditor *e, double factor) {
    RECT r;
    GetClientRect(e->canvas, &r);
    zoom_at(e, factor, v(r.right * .5, r.bottom * .5));
}

static void action(SheetEditor *e, int cmd) {
    if (!cmd || e->gesture != IDLE)
        return;
    Json *layout = e->layout, *a = get(layout, "sheets"), *items = items_of(e), *o = primary(e);
    int index = e->page;
    HWND h = e->owner;
    if (cmd != LY_ZOOM_IN && cmd != LY_ZOOM_OUT && cmd != LY_FIT) {
        e->arming = false;
        e->placing = false;
    }
    if ((cmd >= LY_TEXT && cmd <= LY_REVISIONS) || cmd == LY_SELECT) {
        e->tool = cmd;
        choose_one(e, -1);
        reload_sheet(e);
        SetFocus(e->canvas);
        return;
    }
    if (cmd >= LY_LEFT_ALIGN && cmd <= LY_SPREAD_V)
        arrange_items(e, cmd);
    else
        switch (cmd) {
        case LY_ZOOM_IN:
        case LY_ZOOM_OUT:
            zoom_center(e, cmd == LY_ZOOM_IN ? 1.25 : .8);
            return;
        case LY_FIT:
            home_sheet(e);
            InvalidateRect(e->canvas, NULL, FALSE);
            return;
        case LY_UNDO:
        case LY_REDO:
            if (travel(&app.doc, cmd == LY_UNDO ? -1 : 1)) {
                select_one(NULL);
                sync_sheet(e, true);
                refresh();
            }
            reload_sheet(e);
            return;
        case LY_NEW:
            if (count(a) || count(get(layout, "master"))) {
                int choice = native_prompt(
                    h, L"Replace this layout with a blank page? Choose No to keep the current pages.",
                    L"New Layout", MB_YESNOCANCEL | MB_ICONQUESTION | MB_DEFBUTTON2);
                if (choice != IDYES)
                    return;
                put(layout, "sheets", node(ARRAY));
                put(layout, "revisions", node(ARRAY));
                put(layout, "master", node(ARRAY));
            }
            new_sheet(layout, false);
            switch_sheet(e, 0);
            break;
        case LY_AFTER:
        case LY_BEFORE:
        case LY_COPY: {
            if (index < 0 && cmd == LY_COPY)
                return;
            int dest = index < 0 ? (cmd == LY_BEFORE ? 0 : count(a)) : index + (cmd != LY_BEFORE);
            Json *reference = at(a, cmd == LY_BEFORE ? dest : index);
            if (!insert_sheet(layout, dest, reference, cmd == LY_COPY)) {
                warning(h, L"This layout already has 128 pages.");
                return;
            }
            switch_sheet(e, dest);
            break;
        }
        case LY_DELETE:
            if (index >= 0 &&
                native_prompt(h, L"Remove this page, its items and its page-specific revisions?",
                              L"Remove Page", MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION) == IDYES &&
                delete_sheet(layout, index))
                switch_sheet(e, index);
            break;
        case LY_UP:
        case LY_DOWN: {
            int to = index + (cmd == LY_UP ? -1 : 1);
            if (exchange_sheet(layout, index, to))
                switch_sheet(e, to);
            break;
        }
        case LY_CHANGE: {
            int next = choose_page(h, layout, e->page, true);
            if (next >= -1)
                switch_sheet(e, next);
            break;
        }
        case LY_MASTER:
            switch_sheet(e, index >= 0 ? -1 : 0);
            break;
        case LY_PREV:
        case LY_NEXT:
            switch_sheet(e, index + (cmd == LY_PREV ? -1 : 1));
            break;
        case LY_RENUMBER:
            if (native_prompt(
                    h,
                    L"Renumber all pages in order using the first page prefix? This also resets custom "
                    L"page numbers.",
                    L"Renumber Pages", MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2) == IDYES)
                number_all(a);
            break;
        case LY_DEFAULTS: {
            int choice = count(a) ? native_prompt(h,
                                                  L"Replace existing pages and revisions with the default set? "
                                                  L"Choose No to append the set.",
                                                  L"Create Default Pages",
                                                  MB_YESNOCANCEL | MB_DEFBUTTON2 | MB_ICONQUESTION)
                                  : IDYES;
            if (choice == IDCANCEL)
                return;
            int first = choice == IDYES ? 0 : count(a);
            HCURSOR cursor = SetCursor(LoadCursor(NULL, IDC_WAIT));
            bool ok = default_pages(layout, choice == IDYES);
            SetCursor(cursor);
            if (!ok) {
                warning(h, L"Could not create all pages. Check that the plan has drawable objects and room for "
                           L"the new pages.");
                return;
            }
            switch_sheet(e, first);
            break;
        }
        case LY_TITLE:
        case LY_PAGE_INFO:
        case LY_SETUP:
        case LY_PAGE_SETUP:
        case LY_SHEET_SETUP:
            page_properties(e, cmd);
            break;
        case LY_DISPLAY:
            layer_display(e);
            EACH (items, i)
                if (i < MAX_SHEET_ITEMS && sheet_hidden(layout, at(items, i)))
                    e->selected[i] = false;
            refresh_primary(e);
            break;
        case LY_SEND:
        case LY_PLAN:
        case LY_3D:
        case LY_ELEVATION:
            send_layout_view(e->owner, cmd);
            return;
        case LY_RELINK:
            relink_view(e);
            break;
        case LY_IMAGE:
            add_picture(e);
            break;
        case LY_REPLACE: {
            wchar_t *path = is(o, "kind", "image") ? select_path(false, NULL, picture_filter()) : NULL;
            if (path && !replace_layout_picture(layout, o, path))
                warning(h,
                        L"Could not replace the picture. Check the format and the 12 MB layout picture limit.");
            free(path);
            break;
        }
        case LY_TABLE_CONTENT:
        case LY_TABLE_FIT: {
            if (!is(o, "kind", "schedule"))
                return;
            Json *draft = copy(o);
            if (cmd == LY_TABLE_CONTENT) {
                bool sum = flag(o, "sumSimilar");
                const char *key = choose_schedule(h, &sum);
                if (!key) {
                    drop(draft);
                    return;
                }
                if (!is(o, "scheduleId", key)) {
                    unset(draft, "spec");
                    unset(draft, "rowFrom");
                    unset(draft, "rowTo");
                }
                setstr(draft, "scheduleId", key);
                setbool(draft, "sumSimilar", sum);
            } else
                unset(draft, "w");
            Json *table = schedule_content(plan(), draft);
            if (!table || flag(table, "limited")) {
                warning(h, L"This schedule is unavailable or too large.");
                drop(draft);
                return;
            }
            setstr(draft, "title", text(table, "title"));
            if (cmd == LY_TABLE_FIT) {
                V dim = schedule_dimensions(table, draft, true);
                int columns = schedule_columns(table, draft);
                setnum(draft, "w", clamp((dim.x - .25 * (columns - 1)) / columns, .1, 240));
            }
            setnum(draft, "h", schedule_dimensions(table, draft, true).y);
            items->child[e->item] = draft;
            drop(o);
            break;
        }
        case LY_SCHEDULE:
            add_table(e);
            break;
        case LY_UPDATE:
        case LY_LIVE:
        case LY_PLOTS:
        case LY_REFRESH_ONE: {
            HCURSOR cursor = SetCursor(LoadCursor(NULL, IDC_WAIT));
            if (cmd == LY_REFRESH_ONE ? !refresh_plot(o) : !update_plots(layout, cmd))
                warning(h, L"One or more views could not be updated. Check their camera links.");
            SetCursor(cursor);
            break;
        }
        case LY_REVISION:
        case LY_REVISIONS_EDIT:
            edit_revision(e, cmd == LY_REVISIONS_EDIT);
            break;
        case LY_PREVIEW: {
            Preview preview = {layout, index < 0 ? 0 : index};
            if (count(a))
                native_dialog(app.instance, MAKEINTRESOURCEW(211), h, preview_dialog, (LPARAM)&preview);
            else
                quick_output(h, LY_PREVIEW);
            return;
        }
        case LY_PRINT:
        case PRINT_PLAN:
        case LY_PDF:
        case LY_SHEET_PDF:
        case PDF_FILE:
            sheet_output(h, layout, index, cmd != LY_PRINT && cmd != PRINT_PLAN, cmd == LY_SHEET_PDF);
            return;
        case LY_EDIT:
        case LY_PROPERTIES:
        case LY_FRAME:
            edit_item(e, cmd);
            break;
        case LY_REFIT:
            refit_box(o);
            break;
        case LY_CENTER_VIEW: {
            Bounds b = is(o, "kind", "plan") ? sheet_plan_extent(o) : plot_extent(o);
            if (b.valid) {
                setnum(o, "cx", (b.lo.x + b.hi.x) * .5);
                setnum(o, "cy", (b.lo.y + b.hi.y) * .5);
            }
            break;
        }
        case LY_COPY_ITEMS:
            copy_items(e);
            return;
        case LY_DUP_ITEMS:
        case PASTE_HOLD:
        case LY_PASTE:
            if (cmd == LY_DUP_ITEMS && !copy_items(e))
                return;
            paste_items(e, cmd == PASTE_HOLD);
            break;
        case LY_CUT:
        case LY_REMOVE:
            if (cmd == LY_CUT && !copy_items(e))
                return;
            for (int i = count(items) - 1; i >= 0; i--)
                if (i < MAX_SHEET_ITEMS && e->selected[i])
                    remove_at(items, i);
            choose_one(e, -1);
            break;
        case LY_ALL:
            choose_one(e, -1);
            EACH (items, i)
                if (i < MAX_SHEET_ITEMS && !sheet_hidden(layout, at(items, i)))
                    e->selected[i] = true;
            refresh_primary(e);
            break;
        case LY_FRONT:
        case LY_BACK:
            arrange_items(e, cmd);
            break;
        default:
            return;
        }
    remember_sheet(e);
    reload_sheet(e);
}

static void pop_command(HMENU m, int cmd, const wchar_t *caption, bool enabled) {
    wchar_t w[256];
    if (!cmd) {
        AppendMenuW(m, MF_SEPARATOR, 0, NULL);
        return;
    }
    if (!caption)
        wide(w, COUNT(w), action_name(cmd));
    AppendMenuW(m, MF_STRING | (enabled ? MF_ENABLED : MF_GRAYED), (UINT_PTR)cmd, caption ? caption : w);
}
static void page_popup(HMENU m, SheetEditor *e) {
    int n = count(get(e->layout, "sheets"));
    pop_command(m, LY_MASTER, e->page < 0 ? L"Return to pages" : NULL, n > 0 || e->page >= 0);
    pop_command(m, LY_CHANGE, NULL, n > 0);
    pop_command(m, LY_SHEET_SETUP, L"Page information...", e->page >= 0);
    pop_command(m, 0, NULL, false);
    int cmds[] = {LY_AFTER, LY_BEFORE,   LY_COPY, LY_DELETE,   LY_UP,
                  LY_DOWN,  LY_RENUMBER, 0,       LY_REVISION, LY_REVISIONS_EDIT};
    for (int i = 0; i < COUNT(cmds); i++) {
        int cmd = cmds[i];
        bool enabled = page_available(cmd, e->page, n);
        pop_command(m, cmd, cmd == LY_REVISIONS_EDIT ? L"Manage revisions..." : NULL, enabled);
    }
    pop_command(m, 0, NULL, false);
    pop_command(m, LY_SHEET_PDF, NULL, e->page >= 0);
}
static void view_popup(HMENU m, SheetEditor *e) {
    int cmds[] = {LY_PLAN, LY_3D, LY_ELEVATION, LY_SEND, 0, LY_UPDATE, LY_LIVE, LY_PLOTS};
    int n = count(get(e->layout, "sheets"));
    for (int i = 0; i < COUNT(cmds); i++)
        pop_command(m, cmds[i], NULL, page_available(cmds[i], e->page, n));
}
static void popup(SheetEditor *e, int button, POINT point0) {
    HMENU menu = CreatePopupMenu();
    if (!menu)
        return;
    Json *o = primary(e);
    int n = selected_count0(e);
    bool linked = is(o, "kind", "plan") || is(o, "kind", "view3d") || is(o, "kind", "elevation");
    if (button == 12)
        page_popup(menu, e);
    else if (button == 32)
        view_popup(menu, e);
    else {
        if (o) {
            pop_command(menu, LY_EDIT, L"Edit...\tEnter", true);
            pop_command(menu, LY_PROPERTIES, L"Properties...\tCtrl+E", true);
            pop_command(menu, LY_FRAME, L"Position and size...", true);
            if (is(o, "kind", "image"))
                pop_command(menu, LY_REPLACE, L"Replace picture...", true);
            if (is(o, "kind", "schedule")) {
                pop_command(menu, LY_TABLE_CONTENT, L"Choose schedule...", true);
                pop_command(menu, LY_TABLE_FIT, L"Fit width to contents", true);
            }
            if (linked) {
                pop_command(menu, LY_RELINK, L"Link to a different view...", true);
                if (!is(o, "kind", "view3d")) {
                    pop_command(menu, LY_REFIT, L"Fit drawing in box", true);
                    pop_command(menu, LY_CENTER_VIEW, L"Center drawing in box", true);
                }
                if (!is(o, "kind", "plan"))
                    pop_command(menu, LY_REFRESH_ONE, L"Refresh view", true);
            }
            pop_command(menu, 0, NULL, false);
        }
        pop_command(menu, LY_CUT, L"Cut\tCtrl+X", n > 0);
        pop_command(menu, LY_COPY_ITEMS, L"Copy\tCtrl+C", n > 0);
        pop_command(menu, LY_PASTE, L"Paste\tCtrl+V", count(e->clipboard) > 0);
        pop_command(menu, LY_DUP_ITEMS, L"Duplicate", n > 0);
        pop_command(menu, LY_REMOVE, L"Remove\tDel", n > 0);
        pop_command(menu, LY_ALL, L"Select all\tCtrl+A", count(items_of(e)) > 0);
        if (n) {
            pop_command(menu, 0, NULL, false);
            pop_command(menu, LY_FRONT, L"Bring to front", true);
            pop_command(menu, LY_BACK, L"Send to back", true);
            if (n > 1) {
                HMENU align = CreatePopupMenu();
                const wchar_t *names[] = {L"Left edges",         L"Right edges",        L"Top edges",
                                          L"Bottom edges",       L"Horizontal centers", L"Vertical centers",
                                          L"Space horizontally", L"Space vertically"};
                for (int k = 0; k < COUNT(names); k++)
                    pop_command(align, LY_LEFT_ALIGN + k, names[k], k < 6 || n > 2);
                AppendMenuW(menu, MF_POPUP, (UINT_PTR)align, L"Align and space");
            }
        }
        pop_command(menu, 0, NULL, false);
        HMENU views = CreatePopupMenu(), pages = CreatePopupMenu(), drawing = CreatePopupMenu();
        page_popup(pages, e);
        view_popup(views, e);
        for (int k = LY_TEXT; k <= LY_REVISIONS; k++)
            pop_command(drawing, k, NULL, true);
        AppendMenuW(menu, MF_POPUP, (UINT_PTR)pages, L"Page");
        AppendMenuW(menu, MF_POPUP, (UINT_PTR)views, L"View");
        AppendMenuW(menu, MF_POPUP, (UINT_PTR)drawing, L"Draw");
        pop_command(menu, LY_SCHEDULE, NULL, true);
        pop_command(menu, LY_IMAGE, NULL, true);
    }
    if (button) {
        RECT r;
        GetWindowRect(GetDlgItem(e->owner, button), &r);
        point0 = (POINT){r.left, r.bottom};
    }
    int cmd = native_popup(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, point0.x, point0.y, e->owner);
    DestroyMenu(menu);
    action(e, cmd);
}
/* GDI maps each axis to the rounded paper rectangle. Keep grips and
   pointer coordinates on that same rectangle even between paint messages. */
static V paper_scale(SheetEditor *e) {
    PaperFrame b = sheet_frame(e->layout, page_of(e));
    return v(fmax(1., e->sheet.right - e->sheet.left) / b.w, fmax(1., e->sheet.bottom - e->sheet.top) / b.h);
}
static double paper_zoom(SheetEditor *e) {
    return paper_scale(e).x;
}
static V to_paper(SheetEditor *e, V p) {
    V k = paper_scale(e);
    return v((p.x - e->sheet.left) / k.x, (p.y - e->sheet.top) / k.y);
}
static POINT sheet_px(SheetEditor *e, V p) {
    V k = paper_scale(e);
    return (POINT){(LONG)clamp(round(e->sheet.left + p.x * k.x), -8000000, 8000000),
                   (LONG)clamp(round(e->sheet.top + p.y * k.y), -8000000, 8000000)};
}
static int grip_at(SheetEditor *e, V p) {
    V grips[8];
    int n = sheet_grips(e->layout, page_of(e), primary(e), grips);
    for (int i = 0; i < n; i++)
        if (dist(p, grips[i]) * paper_zoom(e) <= ui_px(6))
            return i;
    return -1;
}
static void overlay(SheetEditor *e, HDC dc) {
    int saved = SaveDC(dc);
    if (!saved)
        return;
    SetBkMode(dc, TRANSPARENT);
    COLORREF c = GetSysColor(COLOR_HIGHLIGHT);
    HPEN pen = CreatePen(PS_DOT, 1, c);
    SelectObject(dc, pen);
    SelectObject(dc, GetStockObject(HOLLOW_BRUSH));
    Json *s = page_of(e), *items = items_of(e);
    EACH (items, i)
        if (i < MAX_SHEET_ITEMS && e->selected[i] && !sheet_hidden(e->layout, at(items, i))) {
            Bounds b = sheet_bounds(e->layout, s, at(items, i));
            POINT lo = sheet_px(e, b.lo), hi = sheet_px(e, b.hi);
            Rectangle(dc, lo.x - ui_px(2), lo.y - ui_px(2), hi.x + ui_px(3), hi.y + ui_px(3));
        }
    if (e->placing && primary(e)) {
        Json *o = primary(e);
        POINT a = sheet_px(e, e->end), b = sheet_px(e, add(e->end, v(num(o, "w"), num(o, "h"))));
        Rectangle(dc, a.x, a.y, b.x, b.y);
    }
    if (e->gesture == SELECT_WINDOW || e->gesture == DRAW_SHAPE || e->arming) {
        POINT a = sheet_px(e, e->start), b = sheet_px(e, e->end);
        if ((e->gesture == DRAW_SHAPE || e->arming) && e->tool >= LY_DIM && e->tool <= LY_ARROW) {
            MoveToEx(dc, a.x, a.y, NULL);
            LineTo(dc, b.x, b.y);
        } else if (e->gesture == DRAW_SHAPE && e->tool == LY_CIRCLE)
            Ellipse(dc, a.x, a.y, b.x, b.y);
        else
            Rectangle(dc, a.x, a.y, b.x, b.y);
    }
    POINT guide = sheet_px(e, e->guide);
    if (e->guide_x) {
        MoveToEx(dc, guide.x, e->sheet.top, NULL);
        LineTo(dc, guide.x, e->sheet.bottom);
    }
    if (e->guide_y) {
        MoveToEx(dc, e->sheet.left, guide.y, NULL);
        LineTo(dc, e->sheet.right, guide.y);
    }
    V grips[8];
    int n = sheet_grips(e->layout, s, primary(e), grips);
    SelectObject(dc, GetStockObject(WHITE_PEN));
    SelectObject(dc, GetSysColorBrush(COLOR_HIGHLIGHT));
    for (int i = 0; i < n; i++) {
        POINT p = sheet_px(e, grips[i]);
        if (i == 6 && is(primary(e), "kind", "schedule")) {
            POINT diamond[] = {
                {p.x - ui_px(6), p.y}, {p.x, p.y - ui_px(6)}, {p.x + ui_px(6), p.y}, {p.x, p.y + ui_px(6)}};
            Polygon(dc, diamond, 4);
        } else
            Rectangle(dc, p.x - ui_px(4), p.y - ui_px(4), p.x + ui_px(5), p.y + ui_px(5));
    }
    RestoreDC(dc, saved);
    DeleteObject(pen);
}
static void paint_sheet(SheetEditor *e, HDC target, RECT r) {
    HDC buffer = CreateCompatibleDC(target);
    HBITMAP bitmap = buffer ? CreateCompatibleBitmap(target, r.right, r.bottom) : NULL;
    HGDIOBJ old = bitmap ? SelectObject(buffer, bitmap) : NULL;
    HDC dc = old ? buffer : target;
    FillRect(dc, &r, GetSysColorBrush(COLOR_APPWORKSPACE));
    Json *s = page_of(e);
    e->sheet = fit_rect(r, sheet_frame(e->layout, s), e->zoom, e->offset);
    bool ok = draw_layout_page(dc, e->layout, s, e->sheet);
    overlay(e, dc);
    if (old) {
        BitBlt(target, 0, 0, r.right, r.bottom, buffer, 0, 0, SRCCOPY);
        SelectObject(buffer, old);
    }
    if (bitmap)
        DeleteObject(bitmap);
    if (buffer)
        DeleteDC(buffer);
    sheet_status(e, ok);
}

static bool held(int key) {
    return (GetKeyState(key) & 0x8000) != 0;
}
static V constrain(V a, V b, bool square) {
    V d = sub(b, a);
    if (square) {
        double s = fmax(fabs(d.x), fabs(d.y));
        return add(a, v(copysign(s, d.x), copysign(s, d.y)));
    }
    double theta = round(atan2(d.y, d.x) * 4 / PI) * PI / 4;
    return add(a, mul(v(cos(theta), sin(theta)), dist(a, b)));
}
static V guide_point(SheetEditor *e, V p, Bounds *move) {
    e->guide_x = false;
    e->guide_y = false;
    if (!e->snap || held(VK_MENU))
        return p;
    V out = sheet_point(p, true);
    V near0 = v(ui_px(5) / paper_zoom(e), ui_px(5) / paper_zoom(e));
    V from[3] = {p};
    if (move) {
        from[0] = move->lo;
        from[1] = mul(add(move->lo, move->hi), .5);
        from[2] = move->hi;
    }
    Json *s = page_of(e), *items = items_of(e);
    PaperFrame b = sheet_frame(e->layout, s);
    for (int i = -1; i < count(items); i++) {
        Bounds bounds0;
        if (i < 0)
            bounds0 = (Bounds){v(b.m + b.pad, b.m + b.pad),
                               v(b.w - b.right - b.m - b.pad, b.h - b.bottom - b.m - b.pad), true};
        else {
            if (i >= MAX_SHEET_ITEMS || e->selected[i] || sheet_hidden(e->layout, at(items, i)))
                continue;
            bounds0 = sheet_bounds(e->layout, s, at(items, i));
        }
        V to[] = {bounds0.lo, mul(add(bounds0.lo, bounds0.hi), .5), bounds0.hi};
        for (int k = 0; k < (move ? 3 : 1); k++)
            for (int j = 0; j < 3; j++) {
                V d = sub(to[j], from[k]);
                if (fabs(d.x) < near0.x) {
                    near0.x = fabs(d.x);
                    out.x = p.x + d.x;
                    e->guide.x = to[j].x;
                    e->guide_x = true;
                }
                if (fabs(d.y) < near0.y) {
                    near0.y = fabs(d.y);
                    out.y = p.y + d.y;
                    e->guide.y = to[j].y;
                    e->guide_y = true;
                }
            }
    }
    return out;
}
static void move_items(SheetEditor *e, Json *orig, V delta) {
    Json *items = items_of(e);
    EACH (items, i)
        if (i < MAX_SHEET_ITEMS && e->selected[i])
            setxy(at(items, i), add(xy(at(orig, i)), delta));
}
static void drag_update(SheetEditor *e, V px) {
    bool shift = held(VK_SHIFT);
    V p = to_paper(e, px);
    if (e->gesture == PAN_PAGE)
        e->offset = add(e->start, sub(px, e->drag_start));
    else if (e->placing && primary(e))
        e->end = sheet_placement(e->layout, page_of(e), primary(e), p, e->snap && !held(VK_MENU));
    else if (e->gesture == DRAW_SHAPE || e->arming) {
        e->end = guide_point(e, p, NULL);
        if (shift && ((e->tool >= LY_DIM && e->tool <= LY_ARROW) || e->tool == LY_CIRCLE))
            e->end = constrain(e->start, e->end, e->tool == LY_CIRCLE);
    } else if (e->gesture == SELECT_WINDOW)
        e->end = p;
    else if (e->gesture != IDLE) {
        Json *o = primary(e), *orig = at(e->original, e->item);
        if (!o || !orig || dist(px, e->drag_start) < ui_px(2))
            return;
        V d = sub(p, e->start);
        if (e->gesture == PAN_VIEWPORT) {
            d = mul(d, scales[scale_index(orig)].divisor);
            setnum(o, "cx", num(orig, "cx") - d.x);
            setnum(o, "cy", num(orig, "cy") + (is(orig, "kind", "elevation") ? d.y : -d.y));
        } else if (e->gesture == MOVE_ITEMS) {
            bool lock_x = shift && fabs(d.x) < fabs(d.y), lock_y = shift && !lock_x;
            if (lock_x)
                d.x = 0;
            if (lock_y)
                d.y = 0;
            Bounds b = sheet_bounds(e->layout, page_of(e), orig);
            b.lo = add(b.lo, d);
            b.hi = add(b.hi, d);
            d = sub(guide_point(e, add(xy(orig), d), &b), xy(orig));
            if (lock_x) {
                d.x = 0;
                e->guide_x = false;
            }
            if (lock_y) {
                d.y = 0;
                e->guide_y = false;
            }
            move_items(e, e->original, d);
        } else if (e->gesture == RESIZE_ITEM) {
            V to = guide_point(e, p, NULL);
            if (two_point_item(orig) && e->handle < 2 && shift) {
                V origin = xy(orig);
                if (!e->handle)
                    origin = add(origin, v(num(orig, "w"), num(orig, "h")));
                to = constrain(origin, to, false);
            }
            resize_sheet_item(o, orig, e->handle, to,
                              (shift && (is(o, "kind", "circle") || is(o, "kind", "view3d"))) ||
                                  is(o, "kind", "image") || is(o, "kind", "callout"));
        }
    } else
        return;
    InvalidateRect(e->canvas, NULL, FALSE);
}
static void clear_drag(SheetEditor *e, bool revert) {
    if (revert && e->gesture == PAN_PAGE)
        e->offset = e->start;
    if (revert && e->original) {
        if (e->page < 0)
            put(e->layout, "master", e->original);
        else
            put(page_of(e), "items", e->original);
    } else
        drop(e->original);
    e->original = NULL;
    e->guide_x = false;
    e->guide_y = false;
    e->gesture = IDLE;
    if (revert)
        e->arming = false;
    if (GetCapture() == e->canvas)
        ReleaseCapture();
    InvalidateRect(e->canvas, NULL, FALSE);
}
static void drag_start(SheetEditor *e, V px, bool middle) {
    if (e->gesture != IDLE)
        return;
    SetFocus(e->canvas);
    e->drag_start = px;
    Json *s = page_of(e), *items = items_of(e);
    V p = to_paper(e, px);
    if (middle || e->space) {
        e->arming = false;
        e->gesture = PAN_PAGE;
        e->start = e->offset;
    } else if (e->placing && primary(e)) {
        setxy(primary(e), sheet_placement(e->layout, s, primary(e), p, e->snap && !held(VK_MENU)));
        e->placing = false;
        remember_sheet(e);
        reload_sheet(e);
        return;
    } else if (e->tool != LY_SELECT) {
        if (!e->arming)
            e->start = guide_point(e, p, NULL);
        e->end = guide_point(e, p, NULL);
        e->gesture = DRAW_SHAPE;
    } else {
        e->start = e->end = p;
        int hit = sheet_hit(e->layout, s, p, ui_px(5) / paper_zoom(e));
        if (hit >= MAX_SHEET_ITEMS)
            return;
        e->handle = grip_at(e, p);
        if (e->handle >= 0)
            e->gesture = RESIZE_ITEM;
        else if (hit >= 0) {
            if (held(VK_CONTROL)) {
                e->selected[hit] = !e->selected[hit];
                if (e->selected[hit])
                    e->item = hit;
                refresh_primary(e);
                reload_sheet(e);
                return;
            }
            if (!e->selected[hit])
                choose_one(e, hit);
            e->item = hit;
            bool pan = held(VK_MENU) && (is(primary(e), "kind", "plan") || is(primary(e), "kind", "elevation"));
            e->gesture = pan ? PAN_VIEWPORT : MOVE_ITEMS;
        } else {
            if (!held(VK_CONTROL))
                choose_one(e, -1);
            e->gesture = SELECT_WINDOW;
        }
        if (e->gesture != SELECT_WINDOW)
            e->original = copy(items);
        reload_sheet(e);
    }
    SetCapture(e->canvas);
}
static void finish_drag(SheetEditor *e, V px) {
    if (e->gesture == IDLE)
        return;
    SheetGesture gesture = e->gesture;
    drag_update(e, px);
    clear_drag(e, e->original && dist(px, e->drag_start) < ui_px(2));
    if (gesture == PAN_PAGE)
        return;
    Json *s = page_of(e), *items = items_of(e);
    if (gesture == DRAW_SHAPE) {
        if (!e->arming && e->tool >= LY_DIM && e->tool <= LY_CLOUD && dist(px, e->drag_start) < ui_px(3)) {
            e->arming = true;
            return;
        }
        e->arming = false;
        Json *o = draw_sheet_item(e->layout, s, e->tool, e->start, e->end);
        if (!o) {
            warning(e->owner, L"A page can hold up to 2,048 items.");
            return;
        }
        choose_one(e, count(items) - 1);
        if (e->tool == LY_TEXT && !edit_note_text(e->owner, o, false)) {
            remove_at(items, e->item);
            choose_one(e, -1);
        } else if (e->tool == LY_CALLOUT)
            edit_item(e, LY_EDIT);
        e->tool = LY_SELECT;
    } else if (gesture == SELECT_WINDOW && dist(px, e->drag_start) > ui_px(2)) {
        Bounds window = {0};
        include(&window, e->start);
        include(&window, e->end);
        EACH (items, i) {
            Json *o = at(items, i);
            if (i >= MAX_SHEET_ITEMS || sheet_hidden(e->layout, o))
                continue;
            Bounds b = sheet_bounds(e->layout, s, o);
            bool crossing = e->start.x > e->end.x;
            if (crossing ? (b.hi.x >= window.lo.x && b.lo.x <= window.hi.x && b.hi.y >= window.lo.y &&
                            b.lo.y <= window.hi.y)
                         : (b.lo.x >= window.lo.x && b.hi.x <= window.hi.x && b.lo.y >= window.lo.y &&
                            b.hi.y <= window.hi.y))
                e->selected[i] = true;
        }
        refresh_primary(e);
    }
    remember_sheet(e);
    reload_sheet(e);
}

static bool sheet_key(SheetEditor *e, int key, bool repeat) {
    bool ctrl = held(VK_CONTROL), shift = held(VK_SHIFT), alt = held(VK_MENU);
    if (key == VK_ESCAPE) {
        if (e->gesture != IDLE || e->arming)
            clear_drag(e, true);
        else if (e->placing) {
            e->placing = false;
            InvalidateRect(e->canvas, NULL, FALSE);
        } else if (e->tool != LY_SELECT || selected_count0(e))
            action(e, LY_SELECT);
        return true;
    }
    if (e->gesture != IDLE)
        return gesture_key(key, ctrl, alt) || (key >= VK_LEFT && key <= VK_DOWN);
    if (key == VK_SPACE && !ctrl && !alt) {
        if (e->tool != LY_SELECT)
            action(e, LY_SELECT);
        e->space = true;
        return true;
    }
    if (!ctrl && !alt && key >= VK_LEFT && key <= VK_DOWN) {
        double step = shift ? .5 : SHEET_GRID;
        move_items(e, items_of(e),
                   v(key == VK_LEFT    ? -step
                     : key == VK_RIGHT ? step
                                       : 0,
                     key == VK_UP     ? -step
                     : key == VK_DOWN ? step
                                      : 0));
        remember_sheet(e);
        reload_sheet(e);
        return true;
    }
    int cmd = 0;
    if (!ctrl && !alt)
        switch (key) {
        case VK_BACK:
            cmd = LY_REMOVE;
            break;
        case VK_RETURN:
            cmd = LY_EDIT;
            break;
        case VK_NEXT:
            cmd = LY_NEXT;
            break;
        case VK_PRIOR:
            cmd = LY_PREV;
            break;
        case VK_OEM_PLUS:
        case VK_ADD:
            cmd = LY_ZOOM_IN;
            break;
        case VK_OEM_MINUS:
        case VK_SUBTRACT:
            cmd = LY_ZOOM_OUT;
            break;
        case VK_HOME:
            cmd = LY_FIT;
            break;
        }
    if (cmd && (!repeat || hotkey_repeat(cmd)))
        action(e, cmd);
    return cmd != 0;
}
static LRESULT CALLBACK canvas_proc(HWND h, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR uid, DWORD_PTR arg) {
    SheetEditor *e = (SheetEditor *)arg;
    V px = v(GET_X_LPARAM(lp), GET_Y_LPARAM(lp));
    if ((msg >= WM_MOUSEFIRST && msg <= WM_MOUSELAST) || msg == WM_CONTEXTMENU || msg == WM_SETCURSOR) {
        RECT r;
        GetClientRect(h, &r);
        e->sheet = fit_rect(r, sheet_frame(e->layout, page_of(e)), e->zoom, e->offset);
    }
    switch (msg) {
    case WM_NCDESTROY:
        RemoveWindowSubclass(h, canvas_proc, uid);
        break;
    case WM_ERASEBKGND:
        return 1;
    case WM_GETDLGCODE:
        return wp == VK_TAB ? DLGC_STATIC : DLGC_WANTARROWS | DLGC_WANTCHARS | DLGC_WANTALLKEYS;
    case WM_KEYDOWN:
    case WM_SYSKEYDOWN:
        if (!alt_graph() && sheet_key(e, (int)wp, (lp & (1L << 30)) != 0))
            return 0;
        break;
    case WM_KILLFOCUS:
        e->space = false;
        break;
    case WM_KEYUP:
        if (wp == VK_SPACE)
            e->space = false;
        break;
    case WM_CHAR:
        return 0;
    case WM_LBUTTONDOWN:
    case WM_MBUTTONDOWN:
        drag_start(e, px, msg == WM_MBUTTONDOWN);
        return 0;
    case WM_MOUSEMOVE:
        drag_update(e, px);
        return 0;
    case WM_LBUTTONUP:
    case WM_MBUTTONUP:
        finish_drag(e, px);
        return 0;
    case WM_LBUTTONDBLCLK:
        if (e->arming) {
            drag_start(e, px, false);
            finish_drag(e, px);
        } else if (primary(e))
            action(e, LY_EDIT);
        return 0;
    case WM_CAPTURECHANGED:
    case WM_CANCELMODE:
        if (e->gesture != IDLE)
            clear_drag(e, true);
        return 0;
    case WM_MOUSEWHEEL: {
        POINT pt = {GET_X_LPARAM(lp), GET_Y_LPARAM(lp)};
        ScreenToClient(h, &pt);
        if (e->gesture == IDLE)
            zoom_at(e, pow(1.2, GET_WHEEL_DELTA_WPARAM(wp) / 120.), v(pt.x, pt.y));
        return 0;
    }
    case WM_CONTEXTMENU: {
        if (e->placing) {
            e->placing = false;
            InvalidateRect(e->canvas, NULL, FALSE);
            return 0;
        }
        if (e->gesture != IDLE || e->arming) {
            clear_drag(e, true);
            return 0;
        }
        POINT pt = {GET_X_LPARAM(lp), GET_Y_LPARAM(lp)};
        if (pt.x == -1 && pt.y == -1)
            GetCursorPos(&pt);
        else {
            POINT local = pt;
            ScreenToClient(h, &local);
            int hit =
                sheet_hit(e->layout, page_of(e), to_paper(e, v(local.x, local.y)), ui_px(5) / paper_zoom(e));
            if (hit < 0 || hit >= MAX_SHEET_ITEMS || !e->selected[hit])
                choose_one(e, hit);
            else
                e->item = hit;
            reload_sheet(e);
        }
        SetFocus(h);
        popup(e, 0, pt);
        return 0;
    }
    case WM_SETCURSOR:
        if (LOWORD(lp) == HTCLIENT) {
            LPCWSTR shape = IDC_ARROW;
            POINT pt;
            GetCursorPos(&pt);
            ScreenToClient(h, &pt);
            V pos = to_paper(e, v(pt.x, pt.y));
            if (e->space || e->gesture == PAN_PAGE || e->gesture == PAN_VIEWPORT)
                shape = IDC_HAND;
            else if (e->tool != LY_SELECT || e->placing)
                shape = IDC_CROSS;
            else {
                int handle = grip_at(e, pos);
                if (handle >= 0) {
                    static const LPCWSTR grips[] = {IDC_SIZENWSE, IDC_SIZENESW, IDC_SIZENWSE, IDC_SIZENESW,
                                                    IDC_SIZENS,   IDC_SIZEWE,   IDC_SIZENS,   IDC_SIZEWE};
                    shape = two_point_item(primary(e)) ? IDC_CROSS : grips[handle];
                } else if (sheet_hit(e->layout, page_of(e), pos, ui_px(5) / paper_zoom(e)) >= 0)
                    shape = held(VK_MENU) ? IDC_HAND : IDC_SIZEALL;
            }
            SetCursor(LoadCursor(NULL, shape));
            return TRUE;
        }
        break;
    }
    return DefSubclassProc(h, msg, wp, lp);
}
static void measure_controls(SheetEditor *e) {
    static const DialogAnchor anchors[] = {
        {25, GROW_X | GROW_Y}, {26, GROW_X | MOVE_Y}, {39, MOVE_Y}, {40, MOVE_Y},           {41, MOVE_Y},
        {42, MOVE_Y},          {43, MOVE_Y},          {44, MOVE_Y}, {IDOK, MOVE_X | MOVE_Y}};
    init_dialog_layout(e->owner, &e->frame, anchors, COUNT(anchors));
}

#define START_SHEET (WM_APP + 42)
static INT_PTR CALLBACK sheet_dialog(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    SheetEditor *e = (SheetEditor *)GetWindowLongPtrW(h, DWLP_USER);
    if (msg == WM_INITDIALOG) {
        e = (SheetEditor *)lp;
        e->owner = h;
        e->canvas = GetDlgItem(h, 25);
        SetWindowLongPtrW(h, DWLP_USER, lp);
        SetWindowSubclass(e->canvas, canvas_proc, 1, (DWORD_PTR)e);
        measure_controls(e);
        ComboBox_AddString(GetDlgItem(h, 35), L"Select");
        for (int cmd = LY_TEXT; cmd <= LY_REVISIONS; cmd++) {
            wchar_t name[256];
            wide(name, COUNT(name), action_name(cmd));
            ComboBox_AddString(GetDlgItem(h, 35), name);
        }
        for (int i = 0; i < COUNT(scales); i++) {
            char label[128];
            wchar_t name[128];
            snprintf(label, sizeof label, "%s%s", scales[i].name, i < 9 ? " in per ft" : "");
            wide(name, COUNT(name), label);
            ComboBox_AddString(GetDlgItem(h, 24), name);
        }
        e->document_stamp = json_stamp(0, get(plan(), "layout"));
        e->draft_stamp = json_stamp(0, e->layout);
        if (!count(get(e->layout, "sheets")) && e->initial != LY_DEFAULTS && e->initial != LY_MASTER &&
            e->initial != LY_AFTER && e->initial != LY_BEFORE && e->initial != LY_NEW &&
            e->initial != LY_SEND && e->initial != LY_TITLE && e->initial != LY_PAGE_INFO &&
            e->initial != LY_CHANGE && e->initial != LY_DISPLAY) {
            new_sheet(e->layout, false);
            switch_sheet(e, 0);
            remember_sheet(e);
        }
        reload_sheet(e);
        SetFocus(e->canvas);
        PostMessageW(h, START_SHEET, 0, 0);
        return FALSE;
    }
    if (!e)
        return FALSE;
    if (msg == WORKSPACE_REFRESH) {
        if (!e->applying && !e->updating && e->gesture == IDLE) {
            sync_sheet(e, false);
            reload_sheet(e);
        }
        return TRUE;
    }
    if (msg == WORKSPACE_KEY) {
        bool repeat = (lp & (1L << 30)) != 0;
        if ((wp == VK_ESCAPE && repeat) || sheet_key(e, (int)wp, repeat)) {
            SetWindowLongPtrW(h, DWLP_MSGRESULT, TRUE);
            return TRUE;
        }
        return FALSE;
    }
    if (msg == WORKSPACE_ACTION) {
        int cmd = (int)wp;
        if (cmd == SHEETS)
            cmd = 0;
        else if (cmd < LY_SEND || cmd > LY_NEXT || cmd == LY_OUTLINE || cmd == LY_PLAN_PDF) {
            switch (cmd) {
            case SELECT_TOOL:
                cmd = LY_SELECT;
                break;
            case PRINT_PLAN:
            case PDF_FILE:
                break;
            case UNDO:
                cmd = LY_UNDO;
                break;
            case REDO:
                cmd = LY_REDO;
                break;
            case CUT:
                cmd = LY_CUT;
                break;
            case COPY_ITEM:
                cmd = LY_COPY_ITEMS;
                break;
            case DUPLICATE_ITEM:
                cmd = LY_DUP_ITEMS;
                break;
            case PASTE_HOLD:
                break;
            case PASTE:
                cmd = LY_PASTE;
                break;
            case SPEC:
                cmd = LY_PROPERTIES;
                break;
            case DELETE_ITEM:
                cmd = LY_REMOVE;
                break;
            case SELECT_ALL:
                cmd = LY_ALL;
                break;
            case ZOOM_IN:
                cmd = LY_ZOOM_IN;
                break;
            case ZOOM_OUT:
                cmd = LY_ZOOM_OUT;
                break;
            case FIT:
                cmd = LY_FIT;
                break;
            default:
                return FALSE;
            }
        }
        sync_sheet(e, false);
        action(e, cmd);
        SetWindowLongPtrW(h, DWLP_MSGRESULT, TRUE);
        return TRUE;
    }
    if (msg == START_SHEET) {
        if (e->initial != SHEETS)
            action(e, e->initial);
        return TRUE;
    }
    if (size_dialog(h, &e->frame, msg, wp, lp)) {
        if (msg == WM_SIZE)
            InvalidateRect(e->canvas, NULL, FALSE);
        return TRUE;
    }
    if (msg == WM_DRAWITEM && wp == 25) {
        DRAWITEMSTRUCT *di = (DRAWITEMSTRUCT *)lp;
        paint_sheet(e, di->hDC, di->rcItem);
        return TRUE;
    }
    if (msg == WM_CLOSE) {
        PostMessageW(app.main, WORKSPACE_CLOSE, (WPARAM)h, 0);
        return TRUE;
    }
    if (msg != WM_COMMAND || e->updating)
        return FALSE;
    int control = LOWORD(wp), notify = HIWORD(wp), cmd = 0;
    if (control == IDCANCEL)
        return sheet_key(e, VK_ESCAPE, false);
    if (control == IDOK) {
        if (e->gesture != IDLE || e->arming) {
            clear_drag(e, true);
            return TRUE;
        }
        PostMessageW(app.main, WORKSPACE_CLOSE, (WPARAM)h, 0);
        return TRUE;
    }
    if (control == 10 || control == 11) {
        if (notify == LBN_DBLCLK) {
            action(e, control == 10 ? LY_SHEET_SETUP : LY_EDIT);
            return TRUE;
        }
        if (notify != LBN_SELCHANGE)
            return FALSE;
        if (control == 10)
            switch_sheet(e, ListBox_GetCurSel(GetDlgItem(h, 10)) - 1);
        else {
            HWND list = GetDlgItem(h, 11);
            choose_one(e, -1);
            EACH (items_of(e), i)
                if (i < MAX_SHEET_ITEMS)
                    e->selected[i] = ListBox_GetSel(list, i) > 0;
            e->item = ListBox_GetCaretIndex(list);
            refresh_primary(e);
            e->tool = LY_SELECT;
            e->arming = false;
        }
        reload_sheet(e);
        return TRUE;
    }
    if (control == 24 || control == 35) {
        if (notify != CBN_SELCHANGE)
            return FALSE;
        int i = ComboBox_GetCurSel(GetDlgItem(h, control));
        if (i < 0)
            return TRUE;
        if (control == 24 && i < COUNT(scales) && primary(e)) {
            setstr(primary(e), "scale", scales[i].name);
            remember_sheet(e);
            reload_sheet(e);
        } else if (control == 35)
            action(e, i ? LY_TEXT + i - 1 : LY_SELECT);
        SetFocus(e->canvas);
        return TRUE;
    }
    if (notify != BN_CLICKED)
        return FALSE;
    if (control == 12 || control == 32)
        popup(e, control, (POINT){0, 0});
    else if (control == 38)
        e->snap = IsDlgButtonChecked(h, 38) == BST_CHECKED;
    else {
        static const int left[] = {LY_AFTER,       LY_COPY, LY_DELETE, LY_UP,    LY_DOWN,
                                   LY_SHEET_SETUP, LY_EDIT, LY_REFIT,  LY_REMOVE};
        static const int bottom[] = {
            LY_TITLE,    LY_PAGE_SETUP, LY_DISPLAY, LY_REVISIONS_EDIT, LY_DEFAULTS, 0,
            LY_SCHEDULE, LY_IMAGE,      0,          LY_UNDO,           LY_REDO,     0,
            LY_PREVIEW,  LY_PRINT,      LY_PDF,     LY_ZOOM_IN,        LY_ZOOM_OUT, LY_FIT};
        if (control >= 13 && control <= 21)
            cmd = left[control - 13];
        if (control >= 27 && control <= 44)
            cmd = bottom[control - 27];
        if (!cmd)
            return FALSE;
        action(e, cmd);
    }
    SetFocus(e->canvas);
    return TRUE;
}
static void destroy_sheet_editor(void *data) {
    SheetEditor *e = data;
    drop(e->original);
    drop(e->clipboard);
    drop(e->clip_images);
    drop(e->master);
    drop(e->layout);
    free(e);
}
void open_sheets(int cmd) {
    if (cmd == LY_SEND || cmd == LY_PLAN || cmd == LY_3D || cmd == LY_ELEVATION) {
        send_layout_view(app.main, cmd);
        return;
    }
    HWND editor = workspace_find(SHEETS);
    if (editor && cmd != LY_SHEET_PDF && cmd != PDF_FILE) {
        workspace_show(SHEETS);
        workspace_command(cmd);
        return;
    }
    SheetEditor e = {.layout = layout_draft(plan()), .item = -1, .initial = cmd, .snap = true};
    if (!e.layout) {
        warning(app.main, L"This project's layout data is incomplete.");
        return;
    }
    Json *a = get(e.layout, "sheets");
    int current = current_sheet(a);
    if (!page_available(cmd, current, count(a))) {
        drop(e.layout);
        return;
    }
    if (cmd == LY_SHEET_PDF || cmd == PDF_FILE) {
        sheet_output(app.main, e.layout, current, true, cmd == LY_SHEET_PDF);
        drop(e.layout);
        return;
    }
    if (count(a) > MAX_SHEETS || count(get(e.layout, "master")) > MAX_SHEET_ITEMS) {
        warning(app.main, L"Layouts support up to 128 pages and 2,048 items per page.");
        drop(e.layout);
        return;
    }
    EACH (a, i)
        if (count(get(at(a, i), "items")) > MAX_SHEET_ITEMS) {
            warning(app.main, L"One of the pages exceeds the limit of 2,048 items.");
            drop(e.layout);
            return;
        }
    SheetEditor *session = calloc(1, sizeof *session);
    if (!session) {
        drop(e.layout);
        return;
    }
    *session = e;
    rebuild_master(session);
    switch_sheet(session, current);
    if (!workspace_open(SHEETS, 202, sheet_dialog, session, destroy_sheet_editor)) {
        destroy_sheet_editor(session);
        warning(app.main, L"Could not open the layout tab. Close an unused view and try again.");
    }
}
bool show_layout_page(const char *page_id) {
    Json *sheets = property(plan(), "layout.sheets");
    int page = -1;
    EACH (sheets, i)
        if (is(at(sheets, i), "id", page_id)) {
            page = i;
            break;
        }
    if (page < 0 && *page_id)
        return false;
    if (!workspace_show(SHEETS))
        sheet_editor();
    HWND h = workspace_find(SHEETS);
    if (!h)
        return false;
    SheetEditor *e = (SheetEditor *)GetWindowLongPtrW(h, DWLP_USER);
    sync_sheet(e, false);
    switch_sheet(e, page);
    reload_sheet(e);
    return true;
}
