#include "desktop.h"
#include <wctype.h>

static double age(double years) {
    return isfinite(years) ? clamp(round(years), 0, 20) : 5;
}
static V plant_size(Json *sp, double years) {
    double life = num(sp, "years");
    double f = years <= 0 ? 0 : life <= 0 ? 1 : (1 - exp(-2.5 * fmin(years / life, 1))) / (1 - exp(-2.5));
    Json *start = get(sp, "start");
    V a = v(num(start, "spread"), num(start, "height")), b = v(num(sp, "spread"), num(sp, "height"));
    return add(a, mul(sub(b, a), f));
}
void plant_grow(Json *o, Json *sp, double years) {
    if (!sp || !o)
        return;
    years = age(years);
    Json *props = ensure(o, "props", OBJECT), *current = get(props, "age");
    bool scaled = current && current->kind == NUMBER;
    V before = plant_size(sp, scaled ? current->number : years), after = plant_size(sp, years);
    const char *keys[] = {"width", "depth", "height"};
    for (int k = 0; k < 3; k++) {
        double ratio =
            scaled ? number(o, keys[k], k == 2 ? before.y : before.x) / fmax(1e-6, k == 2 ? before.y : before.x)
                   : 1;
        setnum(o, keys[k], fmax(1, round((k == 2 ? after.y : after.x) * clamp(ratio, .2, 5))));
    }
    setnum(props, "age", years);
}
void plant_initial(Json *p, Json *o, Json *sp) {
    if (!sp)
        return;
    Json *props = ensure(o, "props", OBJECT), *a = get(props, "age");
    if (!a || a->kind != NUMBER) {
        plant_grow(o, sp, number(p, "plantGrowthYears", 5));
        setnum(o, "elevation", 0);
        if (is(p, "plantRender", "image") && !get(props, "render"))
            setstr(props, "render", "image");
    } else if (a->number != age(a->number))
        setnum(props, "age", age(a->number));
}
void normalize_plants(Json *p) {
    Json *items = get(app.lib.data, "items"), *objects = get(p, "objects");
    EACH (objects, i) {
        Json *o = at(objects, i);
        if (!strncmp(text(o, "catalogId"), "plant-", 6))
            plant_initial(p, o, get(get(items, text(o, "catalogId")), "plant"));
    }
}
double plant_price(Json *sp) {
    return is(sp, "type", "deciduous-tree")   ? 250
           : is(sp, "type", "evergreen-tree") ? 220
           : is(sp, "type", "palm")           ? 400
           : is(sp, "type", "shrub")          ? 45
           : is(sp, "type", "perennial")      ? 15
           : is(sp, "type", "grass")          ? 20
                                              : 8;
}
static bool match_any(Json *sp, const char *key, Json *filter, const char *group, bool all) {
    Json *values = get(sp, key), *options = get(filter, group);
    bool requested = false;
    EACH (options, i) {
        const char *name = at(options, i)->key;
        if (!name || !flag(options, name))
            continue;
        requested = true;
        bool found = SAME(name, str(values));
        EACH (values, j)
            if (SAME(name, str(at(values, j))))
                found = true;
        if (all && !found)
            return false;
        if (!all && found)
            return true;
    }
    return all || !requested;
}
static double zone(Json *sp, int j) {
    Json *n = at(get(sp, "zones"), j);
    return n ? n->number : 0;
}
bool plant_matches(Json *sp, Json *filter) {
    if (!sp)
        return false;
    double lo = num(filter, "zoneFrom"), hi = num(filter, "zoneTo"), h = num(sp, "height");
    if ((lo && zone(sp, 0) > lo) || (hi && zone(sp, 1) < hi) || h < num(filter, "heightFrom") ||
        (num(filter, "heightTo") > 0 && h > num(filter, "heightTo")) ||
        (flag(filter, "evergreen") && !flag(sp, "evergreen")) ||
        (*text(filter, "water") && !is(filter, "water", "any") && !is(sp, "water", text(filter, "water"))))
        return false;
    const char *query = text(filter, "query");
    if (*query) {
        char search[1536];
        snprintf(search, sizeof search, "%s %s %s", text(sp, "name"), text(sp, "botanical"),
                 text(sp, "description"));
        wchar_t src[1536], q[1024];
        wide(src, COUNT(src), search);
        wide(q, COUNT(q), query);
        wchar_t *term = q;
        while (iswspace(*term))
            term++;
        size_t n = wcslen(term);
        while (n && iswspace(term[n - 1]))
            term[--n] = 0;
        if (*term && FindNLSStringEx(LOCALE_NAME_INVARIANT, FIND_FROMSTART | NORM_IGNORECASE, src, -1, term, -1,
                                     NULL, NULL, NULL, 0) < 0)
            return false;
    }
    return match_any(sp, "type", filter, "types", false) && match_any(sp, "sun", filter, "sun", false) &&
           match_any(sp, "flowerColors", filter, "flower", false) &&
           match_any(sp, "leafColor", filter, "leaves", false) &&
           match_any(sp, "blooms", filter, "bloom", false) && match_any(sp, "traits", filter, "traits", true);
}
static Json *plant_search;
void reset_plant_search(void) {
    drop(plant_search);
    plant_search = NULL;
}
static Json *criteria(void) {
    if (!plant_search)
        plant_search = node(OBJECT);
    return plant_search;
}
void format_plant_size(char out[64], double inches, Units u) {
    if (u >= MM)
        snprintf(out, 64, "%.1f m", round(inches * .254) / 10);
    else {
        format_length(out, round(inches / 6) * 6, FEET, 8);
        char *z = strstr(out, " 0\"");
        if (z && z[3] == 0)
            *z = 0;
    }
}
static void plant_size_text(char out[64], double inches) {
    format_plant_size(out, inches, units(plan()));
}
static const char *light_name(const char *s) {
    return SAME(s, "full") ? "Full sun" : SAME(s, "part") ? "Part shade" : "Shade";
}
static void sun_names(Json *sp, char out[96]) {
    Json *a = get(sp, "sun");
    out[0] = 0;
    EACH (a, i) {
        size_t n = strlen(out);
        snprintf(out + n, 96 - n, "%s%s", n ? ", " : "", light_name(str(at(a, i))));
    }
}
static void plant_hint(Json *sp, char out[1536]) {
    char h[64], w[64], sun[96], extra[192] = "";
    plant_size_text(h, num(sp, "height"));
    plant_size_text(w, num(sp, "spread"));
    sun_names(sp, sun);
    Json *bloom = get(sp, "bloom");
    if (bloom)
        snprintf(extra, sizeof extra, "   %s, %s", text(bloom, "season"), text(bloom, "color"));
    snprintf(out, 1536,
             "%s (%s)\r\n%s%s, zones %.0f to %.0f. %s. %s water.\r\n%s tall, %s wide in %.0f years.%s\r\n%s",
             text(sp, "name"), text(sp, "botanical"), text(get(app.lib.data, "plantTypes"), text(sp, "type")),
             flag(sp, "evergreen") ? ", evergreen" : "", zone(sp, 0), zone(sp, 1), sun, text(sp, "water"), h, w,
             num(sp, "years"), extra, text(sp, "description"));
}
static bool plant_info(HWND owner, Json *o, Json *sp, bool editable);
static void add_column(HWND h, HWND list, int index, wchar_t *title, int width) {
    RECT r = {0, 0, width, 0};
    MapDialogRect(h, &r);
    LVCOLUMNW col = {.mask = LVCF_TEXT | LVCF_WIDTH, .pszText = title, .cx = r.right};
    ListView_InsertColumn(list, index, &col);
}
static void add_option(HWND h, int ctrl, const wchar_t *label) {
    SendDlgItemMessageW(h, ctrl, CB_ADDSTRING, 0, (LPARAM)label);
}
static int combo_selection(HWND h, int ctrl) {
    return (int)SendDlgItemMessageW(h, ctrl, CB_GETCURSEL, 0, 0);
}
static void set_option(HWND h, int ctrl, int n) {
    SendDlgItemMessageW(h, ctrl, CB_SETCURSEL, n, 0);
}
typedef struct {
    const char *group, *value;
} Criterion;
typedef struct {
    Json *item;
    int image;
    wchar_t sort[128];
} PlantRow;
typedef struct {
    DialogLayout layout;
    Criterion check[64];
    int n, count0, matches;
    PlantRow *all, *rows;
    Json *selected;
    bool busy, image;
    SpecPreview preview;
} PlantChooser;
static const char *const water_choices[] = {"any", "low", "medium", "high"};
static void add_filter(HWND h, PlantChooser *d, const char *group, const char *key, const char *label) {
    if (d->n >= COUNT(d->check))
        return;
    char buf[256];
    wchar_t title[256];
    const char *name = SAME(group, "types")    ? "Type"
                       : SAME(group, "sun")    ? "Sun"
                       : SAME(group, "bloom")  ? "Bloom"
                       : SAME(group, "leaves") ? "Leaves"
                       : SAME(group, "traits") ? "Trait"
                       : SAME(group, "flower") ? "Flower"
                                               : "";
    snprintf(buf, sizeof buf, "%s%s%s", name, *name ? "  /  " : "", label ? label : key);
    wide(title, COUNT(title), buf);
    LVITEMW entry = {.mask = LVIF_TEXT, .iItem = d->n, .pszText = title};
    if (ListView_InsertItem(GetDlgItem(h, 16), &entry) >= 0)
        d->check[d->n++] = (Criterion){group, key};
}
static void make_filters(HWND h, PlantChooser *d) {
    HWND list = GetDlgItem(h, 16);
    ListView_SetExtendedListViewStyle(list, LVS_EX_CHECKBOXES | LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER |
                                                LVS_EX_LABELTIP);
    add_column(h, list, 0, L"Search criteria", 155);
    Json *types = get(app.lib.data, "plantTypes"), *traits = get(app.lib.data, "plantTraits");
    EACH (types, i)
        add_filter(h, d, "types", at(types, i)->key, str(at(types, i)));
    add_filter(h, d, "", "evergreen", "Evergreen only");
    const char *suns[] = {"full", "part", "shade"}, *times0[] = {"Winter", "Spring", "Summer", "Fall"};
    const char *colors[] = {"White", "Pink", "Red", "Purple", "Blue", "Yellow", "Orange"};
    const char *leaves[] = {"Green", "Dark green", "Light green", "Blue-green", "Red/purple"};
    for (int i = 0; i < COUNT(suns); i++)
        add_filter(h, d, "sun", suns[i], light_name(suns[i]));
    for (int i = 0; i < COUNT(times0); i++)
        add_filter(h, d, "bloom", times0[i], NULL);
    for (int i = 0; i < COUNT(colors); i++)
        add_filter(h, d, "flower", colors[i], NULL);
    for (int i = 0; i < COUNT(leaves); i++)
        add_filter(h, d, "leaves", leaves[i], NULL);
    EACH (traits, i)
        add_filter(h, d, "traits", str(at(traits, i)), NULL);
    for (int i = 0; i < COUNT(water_choices); i++) {
        wchar_t title[32];
        wide(title, COUNT(title), water_choices[i]);
        title[0] = towupper(title[0]);
        add_option(h, 11, title);
    }
    for (int i = 0; i <= 13; i++) {
        wchar_t label[24];
        swprintf(label, COUNT(label), L"%d", i);
        for (int j = 12; j <= 13; j++)
            add_option(h, j, i ? label : L"Any");
    }
    const int ft[] = {0, 1, 2, 4, 6, 10, 15, 20, 30, 50, 80};
    const double m[] = {0, .3, .6, 1, 2, 3, 5, 8, 10, 15, 25};
    bool metric = units(plan()) >= MM;
    for (int i = 0; i < COUNT(ft); i++) {
        wchar_t label[32];
        if (metric)
            swprintf(label, COUNT(label), L"%g m", m[i]);
        else
            swprintf(label, COUNT(label), L"%d'", ft[i]);
        for (int j = 14; j <= 15; j++)
            add_option(h, j, i ? label : L"Any");
    }
    add_option(h, 25, L"3D plant");
    add_option(h, 25, L"Plant image");
    SendDlgItemMessageW(h, 10, EM_SETLIMITTEXT, 255, 0);
    SendDlgItemMessageW(h, 10, EM_SETCUEBANNER, FALSE, (LPARAM)L"Name or description");
}
static void load_filters(HWND h, PlantChooser *d) {
    d->busy = true;
    Json *f = criteria();
    wchar_t value[256];
    wide(value, COUNT(value), text(f, "query"));
    SetDlgItemTextW(h, 10, value);
    for (int i = 0; i < COUNT(water_choices); i++)
        if (is(f, "water", water_choices[i]) || !i)
            set_option(h, 11, i);
    set_option(h, 12, (int)clamp(num(f, "zoneFrom"), 0, 13));
    set_option(h, 13, (int)clamp(num(f, "zoneTo"), 0, 13));
    set_option(h, 14, (int)num(f, "heightLow"));
    set_option(h, 15, (int)num(f, "heightHigh"));
    set_option(h, 25, d->image ? 1 : 0);
    CheckDlgButton(h, 18, flag(f, "scientific") ? BST_CHECKED : BST_UNCHECKED);
    for (int i = 0; i < d->n; i++) {
        Criterion c = d->check[i];
        ListView_SetCheckState(GetDlgItem(h, 16), i, flag(*c.group ? get(f, c.group) : f, c.value));
    }
    d->busy = false;
}
static void read_filters(HWND h, PlantChooser *d) {
    Json *f = criteria();
    wchar_t query[256];
    char buf[1024];
    GetDlgItemTextW(h, 10, query, COUNT(query));
    WideCharToMultiByte(CP_UTF8, 0, query, -1, buf, sizeof buf, NULL, NULL);
    setstr(f, "query", buf);
    int w = combo_selection(h, 11);
    setstr(f, "water", water_choices[w > 0 && w < COUNT(water_choices) ? w : 0]);
    setnum(f, "zoneFrom", combo_selection(h, 12));
    setnum(f, "zoneTo", combo_selection(h, 13));
    setbool(f, "scientific", IsDlgButtonChecked(h, 18) == BST_CHECKED);
    for (int i = 0; i < d->n; i++) {
        Criterion c = d->check[i];
        Json *group = *c.group ? ensure(f, c.group, OBJECT) : f;
        if (ListView_GetCheckState(GetDlgItem(h, 16), i))
            setbool(group, c.value, true);
        else
            unset(group, c.value);
    }
    for (int j = 14; j <= 15; j++) {
        int k = combo_selection(h, j);
        wchar_t title[32] = {0};
        if (k > 0)
            SendDlgItemMessageW(h, j, CB_GETLBTEXT, k, (LPARAM)title);
        double value = _wtof(title);
        setnum(f, j == 14 ? "heightLow" : "heightHigh", k > 0 ? k : 0);
        setnum(f, j == 14 ? "heightFrom" : "heightTo", units(plan()) >= MM ? value / .0254 : value * 12);
    }
    d->image = combo_selection(h, 25) == 1;
}
static void load_plant_icons(HWND h, PlantChooser *d) {
    HWND list = GetDlgItem(h, 20);
    ListView_SetExtendedListViewStyle(list, LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER | LVS_EX_LABELTIP);
    add_column(h, list, 0, L"Common name", 180);
    add_column(h, list, 1, L"Scientific name", 174);
    add_column(h, list, 2, L"Zones", 46);
    Json *items = get(app.lib.data, "items");
    d->all = resize(NULL, (size_t)count(items) * sizeof(*d->all));
    d->rows = resize(NULL, (size_t)count(items) * sizeof(*d->rows));
    int sz = (int)clamp(MulDiv(40, (int)GetDpiForWindow(h), 96), 28, 96);
    HIMAGELIST images = ImageList_Create(sz, sz, ILC_COLOR24 | ILC_MASK, 98, 4);
    if (images)
        ListView_SetImageList(list, images, LVSIL_SMALL);
    HDC dc = GetDC(h), mem = dc ? CreateCompatibleDC(dc) : NULL;
    HBITMAP bmp = mem ? CreateCompatibleBitmap(dc, sz, sz) : NULL;
    HGDIOBJ old = bmp ? SelectObject(mem, bmp) : NULL;
    RECT rect = {0, 0, sz, sz};
    EACH (items, i) {
        Json *item = at(items, i), *sp = get(item, "plant");
        if (!sp)
            continue;
        int image = -1;
        if (images && old) {
            FillRect(mem, &rect, (HBRUSH)GetStockObject(WHITE_BRUSH));
            plant_icon(mem, rect, item, sp);
            SelectObject(mem, old);
            image = ImageList_AddMasked(images, bmp, RGB(255, 255, 255));
            SelectObject(mem, bmp);
        }
        d->all[d->count0++] = (PlantRow){.item = item, .image = image};
    }
    if (old)
        SelectObject(mem, old);
    if (bmp)
        DeleteObject(bmp);
    if (mem)
        DeleteDC(mem);
    if (dc)
        ReleaseDC(h, dc);
}
static int compare_plants(const void *a, const void *b) {
    const PlantRow *p = a, *q = b;
    int order = CompareStringOrdinal(p->sort, -1, q->sort, -1, TRUE);
    return order == CSTR_EQUAL ? strcmp(id(p->item), id(q->item)) : order - CSTR_EQUAL;
}
static void select_plant(HWND h, PlantChooser *d) {
    int i = ListView_GetNextItem(GetDlgItem(h, 20), -1, LVNI_SELECTED);
    d->selected = i >= 0 && i < d->matches ? d->rows[i].item : NULL;
    EnableWindow(GetDlgItem(h, IDOK), d->selected != NULL);
    EnableWindow(GetDlgItem(h, 23), d->selected != NULL);
    preview_dispose(&d->preview);
    if (d->selected) {
        char hint[1536];
        wchar_t title[1536];
        plant_hint(get(d->selected, "plant"), hint);
        wide(title, COUNT(title), hint);
        SetDlgItemTextW(h, 22, title);
        preview_asset(&d->preview, d->selected, LIB_OBJECT);
    } else
        SetDlgItemTextW(h, 22,
                        d->matches ? L"Choose a plant." : L"No plants match. Try clearing a search criterion.");
    InvalidateRect(GetDlgItem(h, 21), NULL, FALSE);
}
static void fill_plants(HWND h, PlantChooser *d) {
    d->busy = true;
    read_filters(h, d);
    Json *f = criteria();
    HWND list = GetDlgItem(h, 20);
    SendMessageW(list, WM_SETREDRAW, FALSE, 0);
    ListView_DeleteAllItems(list);
    bool scientific = flag(f, "scientific");
    d->matches = 0;
    for (int i = 0; i < d->count0; i++) {
        Json *sp = get(d->all[i].item, "plant");
        if (!plant_matches(sp, f))
            continue;
        PlantRow *p = &d->rows[d->matches++];
        *p = d->all[i];
        wide(p->sort, COUNT(p->sort), text(sp, scientific ? "botanical" : "name"));
    }
    qsort(d->rows, (size_t)d->matches, sizeof(PlantRow), compare_plants);
    LVCOLUMNW col = {.mask = LVCF_TEXT, .pszText = scientific ? L"Scientific name" : L"Common name"};
    ListView_SetColumn(list, 0, &col);
    col.pszText = scientific ? L"Common name" : L"Scientific name";
    ListView_SetColumn(list, 1, &col);
    int start = 0;
    for (int i = 0; i < d->matches; i++) {
        PlantRow *row = &d->rows[i];
        Json *sp = get(row->item, "plant");
        if (d->selected == row->item)
            start = i;
        LVITEMW item = {.mask = LVIF_TEXT | LVIF_IMAGE, .iItem = i, .pszText = row->sort, .iImage = row->image};
        ListView_InsertItem(list, &item);
        wchar_t title[180];
        wide(title, COUNT(title), text(sp, scientific ? "name" : "botanical"));
        ListView_SetItemText(list, i, 1, title);
        swprintf(title, COUNT(title), L"%.0f - %.0f", zone(sp, 0), zone(sp, 1));
        ListView_SetItemText(list, i, 2, title);
    }
    if (d->matches) {
        ListView_SetItemState(list, start, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
        ListView_EnsureVisible(list, start, FALSE);
    }
    wchar_t label[80];
    swprintf(label, COUNT(label), L"%d of %d plants match", d->matches, d->count0);
    SetDlgItemTextW(h, 19, label);
    SendMessageW(list, WM_SETREDRAW, TRUE, 0);
    InvalidateRect(list, NULL, TRUE);
    select_plant(h, d);
    d->busy = false;
}
static INT_PTR CALLBACK plant_chooser(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    PlantChooser *d = (PlantChooser *)GetWindowLongPtrW(h, DWLP_USER);
    if (msg == WM_INITDIALOG) {
        d = (PlantChooser *)lp;
        SetWindowLongPtrW(h, DWLP_USER, lp);
        d->busy = true;
        if (d->image)
            SetWindowTextW(h, L"Create Plant Image");
        static const DialogAnchor anchors[] = {{16, GROW_Y},
                                               {17, MOVE_Y},
                                               {19, GROW_X},
                                               {20, GROW_X | GROW_Y},
                                               {21, MOVE_Y},
                                               {22, GROW_X | MOVE_Y},
                                               {23, MOVE_Y},
                                               {24, MOVE_Y},
                                               {25, MOVE_Y},
                                               {IDOK, MOVE_X | MOVE_Y},
                                               {IDCANCEL, MOVE_X | MOVE_Y}};
        init_dialog_layout(h, &d->layout, anchors, COUNT(anchors));
        make_filters(h, d);
        load_plant_icons(h, d);
        load_filters(h, d);
        fill_plants(h, d);
        return TRUE;
    }
    if (!d)
        return FALSE;
    if (size_dialog(h, &d->layout, msg, wp, lp))
        return TRUE;
    if (msg == WM_DRAWITEM && wp == 21) {
        DRAWITEMSTRUCT *di = (DRAWITEMSTRUCT *)lp;
        if (!d->preview.plan || !preview_paint(&d->preview, di->hDC, di->rcItem))
            FillRect(di->hDC, &di->rcItem, GetSysColorBrush(COLOR_WINDOW));
        return TRUE;
    }
    if (d->busy)
        return FALSE;
    if (msg == WM_NOTIFY) {
        NMHDR *n = (NMHDR *)lp;
        if (n->code == LVN_ITEMCHANGED) {
            NMLISTVIEW *lv = (NMLISTVIEW *)lp;
            UINT delta = lv->uNewState ^ lv->uOldState;
            if (n->idFrom == 16 && (delta & LVIS_STATEIMAGEMASK))
                fill_plants(h, d);
            if (n->idFrom == 20 && (delta & LVIS_SELECTED))
                select_plant(h, d);
        }
        if (n->idFrom == 20 && n->code == NM_DBLCLK && ((NMITEMACTIVATE *)lp)->iItem >= 0 && d->selected) {
            EndDialog(h, IDOK);
            return TRUE;
        }
        return FALSE;
    }
    if (msg != WM_COMMAND)
        return FALSE;
    int cmd = LOWORD(wp), event = HIWORD(wp);
    if (cmd == IDCANCEL || (cmd == IDOK && d->selected))
        EndDialog(h, cmd);
    else if (cmd == 25 && event == CBN_SELCHANGE)
        d->image = combo_selection(h, 25) == 1;
    else if (cmd == 23 && d->selected)
        plant_info(h, d->selected, get(d->selected, "plant"), false);
    else if (cmd == 17) {
        bool scientific = flag(criteria(), "scientific");
        reset_plant_search();
        setbool(criteria(), "scientific", scientific);
        load_filters(h, d);
        fill_plants(h, d);
        SetFocus(GetDlgItem(h, 10));
    } else if ((cmd == 10 && event == EN_CHANGE) || (cmd >= 11 && cmd <= 15 && event == CBN_SELCHANGE) ||
               cmd == 18)
        fill_plants(h, d);
    else
        return FALSE;
    return TRUE;
}
static void choose_plant(int cmd) {
    Json *p = plan(), *f = criteria();
    double hardiness = num(p, "plantZone");
    if (!num(f, "zoneFrom") && hardiness) {
        setnum(f, "zoneFrom", hardiness);
        setnum(f, "zoneTo", hardiness);
    }
    PlantChooser d = {.selected = app.item, .image = cmd == PLANT_IMAGE || is(p, "plantRender", "image")};
    INT_PTR result = native_dialog(app.instance, MAKEINTRESOURCEW(216), app.main, plant_chooser, (LPARAM)&d);
    preview_dispose(&d.preview);
    free(d.all);
    free(d.rows);
    if (result != IDOK || !d.selected)
        return;
    Json *site = site_floor(p), *levels = get(p, "levels");
    EACH (levels, i)
        if (at(levels, i) == site && i != app.level) {
            change_floor(i);
            break;
        }
    app.item = d.selected;
    Json *opts = node(OBJECT);
    setstr(opts, "render", d.image ? "image" : "3d");
    start_variant(PLACE, cmd, opts);
}
static void hardiness_dialog(void) {
    Json *zones = get(app.lib.data, "plantZones"), *items = get(app.lib.data, "items"), *rows = node(ARRAY);
    int current = (int)clamp(num(plan(), "plantZone"), 0, 13);
    list_row(rows, "Not set",
             "Clear the site's hardiness zone. The Plant Chooser uses this zone as its starting filter.");
    EACH (zones, i) {
        Json *z = at(zones, i);
        double lo = num(z, "minF"), hi = num(z, "maxF");
        int compatible = 0;
        EACH (items, j) {
            Json *sp = get(at(items, j), "plant");
            if (sp && zone(sp, 0) <= i + 1 && zone(sp, 1) >= i + 1)
                compatible++;
        }
        char label[192];
        snprintf(label, sizeof label, "Zone %d     %.0f to %.0f F    (%.1f to %.1f C)     %d plants", i + 1, lo,
                 hi, (lo - 32) / 1.8, (hi - 32) / 1.8, compatible);
        list_row(rows, label,
                 "Average annual extreme minimum temperature. Set this site's zone to filter plants that "
                 "tolerate its winter lows.");
    }
    int k = choose_item(NULL, L"Plant Hardiness Zones", rows, current, L"Set site zone");
    drop(rows);
    if (k < 0 || k > 13)
        return;
    setnum(criteria(), "zoneFrom", k);
    setnum(criteria(), "zoneTo", k);
    if (k == current)
        return;
    if (k)
        setnum(plan(), "plantZone", k);
    else
        unset(plan(), "plantZone");
    changed(true);
}

static const char render_choices[] = "3d=3D plant|image=Plant image";
typedef struct {
    Json *sample[6];
    int n, plants, years, season;
    bool busy;
} GrowDialog;
static const char *const seasons[] = {"growing", "spring", "summer", "fall", "winter"};
static void grow_sample(GrowDialog *g, Json *sp) {
    if (!sp || g->n >= COUNT(g->sample))
        return;
    for (int j = 0; j < g->n; j++)
        if (g->sample[j] == sp)
            return;
    g->sample[g->n++] = sp;
}
static void grow_examples(HWND h, GrowDialog *g, int years, bool input) {
    g->busy = true;
    g->years = (int)age(years);
    SendDlgItemMessageW(h, 10, TBM_SETPOS, TRUE, g->years);
    if (!input)
        SetDlgItemInt(h, 11, g->years, FALSE);
    HWND list = GetDlgItem(h, 13);
    for (int i = 0; i < g->n; i++) {
        Json *sp = g->sample[i];
        wchar_t buf[160];
        if (ListView_GetItemCount(list) <= i) {
            wide(buf, COUNT(buf), text(sp, "name"));
            LVITEMW entry = {.mask = LVIF_TEXT, .iItem = i, .pszText = buf};
            ListView_InsertItem(list, &entry);
        }
        V s = plant_size(sp, g->years);
        char size[64];
        plant_size_text(size, s.y);
        wide(buf, COUNT(buf), size);
        ListView_SetItemText(list, i, 1, buf);
        plant_size_text(size, s.x);
        wide(buf, COUNT(buf), size);
        ListView_SetItemText(list, i, 2, buf);
    }
    g->busy = false;
}
static INT_PTR CALLBACK grow_proc(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    GrowDialog *g = (GrowDialog *)GetWindowLongPtrW(h, DWLP_USER);
    if (msg == WM_INITDIALOG) {
        g = (GrowDialog *)lp;
        SetWindowLongPtrW(h, DWLP_USER, lp);
        HWND list = GetDlgItem(h, 13);
        ListView_SetExtendedListViewStyle(list, LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER | LVS_EX_LABELTIP |
                                                    LVS_EX_GRIDLINES);
        add_column(h, list, 0, L"Species", 178);
        add_column(h, list, 1, L"Height", 73);
        add_column(h, list, 2, L"Spread", 73);
        SendDlgItemMessageW(h, 10, TBM_SETRANGE, TRUE, MAKELPARAM(0, 20));
        SendDlgItemMessageW(h, 10, TBM_SETTICFREQ, 5, 0);
        SendDlgItemMessageW(h, 11, EM_SETLIMITTEXT, 2, 0);
        const wchar_t *labels[] = {L"Growing season, all in leaf and flower", L"Spring", L"Summer", L"Fall",
                                   L"Winter"};
        for (int i = 0; i < COUNT(labels); i++)
            add_option(h, 12, labels[i]);
        set_option(h, 12, g->season);
        wchar_t label[64] = L"OK";
        if (g->plants)
            swprintf(label, COUNT(label), L"Grow %d plant%s", g->plants, g->plants == 1 ? L"" : L"s");
        SetDlgItemTextW(h, IDOK, label);
        grow_examples(h, g, g->years, false);
        return TRUE;
    }
    if (!g || g->busy)
        return FALSE;
    if (msg == WM_HSCROLL && (HWND)lp == GetDlgItem(h, 10)) {
        grow_examples(h, g, (int)SendDlgItemMessageW(h, 10, TBM_GETPOS, 0, 0), false);
        return TRUE;
    }
    if (msg != WM_COMMAND)
        return FALSE;
    int cmd = LOWORD(wp);
    if (cmd == 11 && (HIWORD(wp) == EN_CHANGE || HIWORD(wp) == EN_KILLFOCUS)) {
        BOOL ok;
        int n = (int)GetDlgItemInt(h, 11, &ok, FALSE);
        if (ok || HIWORD(wp) == EN_KILLFOCUS)
            grow_examples(h, g, ok ? n : g->years, HIWORD(wp) == EN_CHANGE && n <= 20);
    } else if (cmd == 12 && HIWORD(wp) == CBN_SELCHANGE) {
        int n = combo_selection(h, 12);
        if (n >= 0 && n < COUNT(seasons))
            g->season = n;
    } else if (cmd == IDOK || cmd == IDCANCEL)
        EndDialog(h, cmd);
    else
        return FALSE;
    return TRUE;
}
static void grow_dialog(void) {
    Json *p = plan();
    GrowDialog g = {.years = (int)age(number(p, "plantGrowthYears", 5))};
    for (int i = 0; i < COUNT(seasons); i++)
        if (is(p, "plantSeason", seasons[i]))
            g.season = i;
    Json *objects = get(p, "objects"), *items = get(app.lib.data, "items");
    EACH (objects, i) {
        Json *sp = get(get(items, text(at(objects, i), "catalogId")), "plant");
        if (sp) {
            g.plants++;
            grow_sample(&g, sp);
        }
    }
    if (!g.n) {
        grow_sample(&g, get(get(items, "plant-red-oak"), "plant"));
        grow_sample(&g, get(get(items, "plant-boxwood"), "plant"));
    }
    if (native_dialog(app.instance, MAKEINTRESOURCEW(217), app.main, grow_proc, (LPARAM)&g) != IDOK)
        return;
    setnum(p, "plantGrowthYears", g.years);
    if (g.season)
        setstr(p, "plantSeason", seasons[g.season]);
    else
        unset(p, "plantSeason");
    EACH (objects, i) {
        Json *o = at(objects, i);
        plant_grow(o, get(get(items, text(o, "catalogId")), "plant"), g.years);
    }
    changed(true);
}
static void plant_card(HDC dc, RECT r, Json *draft, void *ctx) {
    (void)draft;
    Json *item = ctx, *sp = get(item, "plant");
    FillRect(dc, &r, (HBRUSH)GetStockObject(WHITE_BRUSH));
    RECT top = r;
    top.bottom = top.top + (r.bottom - r.top) / 2;
    plant_icon(dc, top, item, sp);
    r.top = top.bottom + 6;
    InflateRect(&r, -8, -4);
    wchar_t body[1024];
    wide(body, COUNT(body), text(sp, "description"));
    SetTextColor(dc, RGB(43, 42, 38));
    SetBkMode(dc, TRANSPARENT);
    DrawTextW(dc, body, -1, &r, DT_WORDBREAK | DT_NOPREFIX | DT_EDITCONTROL);
}
static bool plant_info(HWND owner, Json *o, Json *sp, bool editable) {
    if (!sp)
        return false;
    Json *draft = editable ? copy(o) : node(OBJECT), *props = ensure(draft, "props", OBJECT);
    const char *fill = text(props, "fill");
    setstr(draft, "fillMode", is(props, "fill", "none") ? "none" : *fill == '#' ? "color" : "default");
    setstr(draft, "fillColor", *fill == '#' ? fill : "#7aa35c");
    char h[64], w[64], mature[240], zones[128], traits[384] = "", sun[96] = "";
    plant_size_text(h, num(sp, "height"));
    plant_size_text(w, num(sp, "spread"));
    snprintf(mature, sizeof mature, "%s x %s in %.0f years", h, w, num(sp, "years"));
    snprintf(zones, sizeof zones, "%.0f to %.0f", zone(sp, 0), zone(sp, 1));
    Json *t = get(sp, "traits"), *s = get(sp, "sun");
    EACH (t, i) {
        size_t k = strlen(traits);
        snprintf(traits + k, sizeof traits - k, "%s%s", k ? ", " : "", str(at(t, i)));
    }
    sun_names(sp, sun);
    char lighting[256], hardy[192], bloom[192], type[128];
    double low = num(at(get(app.lib.data, "plantZones"), (int)zone(sp, 0) - 1), "minF");
    snprintf(hardy, sizeof hardy, "USDA zones %s, winter lows to %.0f %s.", zones,
             units(plan()) >= MM ? round((low - 32) / 1.8) : low, units(plan()) >= MM ? "C" : "F");
    snprintf(lighting, sizeof lighting, "%s",
             count(s) > 1                  ? sun
             : SAME(str(at(s, 0)), "full") ? "At least 6 hours of direct sun daily."
             : SAME(str(at(s, 0)), "part") ? "Morning sun and afternoon shade."
                                           : "Grows in full shade.");
    snprintf(type, sizeof type, "%s%s", text(get(app.lib.data, "plantTypes"), text(sp, "type")),
             flag(sp, "evergreen") ? ", evergreen" : "");
    Json *b = get(sp, "bloom");
    snprintf(bloom, sizeof bloom, "%s%s%s", text(b, "season"), b ? ", " : "", text(b, "color"));
    const Setting fields[] = {
        {L"Plant", "props.age", L"Years after planting", INTEGER, 5, 0, 20},
        {L"Plant", "width", L"Width", POSITIVE, 1, 1, 12000},
        {L"Plant", "depth", L"Depth", POSITIVE, 1, 1, 12000},
        {L"Plant", "height", L"Height", POSITIVE, 1, 1, 12000},
        {L"Plant", "rotation", L"Rotation (degrees)", DEGREES},
        {L"Plant", "props.followTerrain", L"Sits on terrain", CHECK_BOX, 1},
        {L"Plant", "elevation", L"Height above ground", DISTANCE},
        {L"Plant", "x", L"X position", DISTANCE},
        {L"Plant", "y", L"Y position", DISTANCE},
        {L"Plant information", "_common", L"Common name", READ_FIELD, 0, 0, 0, text(sp, "name")},
        {L"Plant information", "_botanical", L"Botanical name", READ_FIELD, 0, 0, 0, text(sp, "botanical")},
        {L"Plant information", "_type", L"Type", READ_FIELD, 0, 0, 0, type},
        {L"Plant information", "_size", L"Mature height x spread", READ_FIELD, 0, 0, 0, mature},
        {L"Plant information", "_zones", L"Hardiness zones", READ_FIELD, 0, 0, 0, zones},
        {L"Plant information", "_sun", L"Sun", READ_FIELD, 0, 0, 0, sun},
        {L"Plant information", "_water", L"Water", READ_FIELD, 0, 0, 0, text(sp, "water")},
        {L"Plant information", "_traits", L"Traits", READ_FIELD, 0, 0, 0, traits},
        {L"Plant information", "_growth", L"Growth rate", READ_FIELD, 0, 0, 0, text(sp, "growth")},
        {L"Plant description", "_description", L"Description", READ_FIELD, 0, 0, 0, text(sp, "description")},
        {L"Plant description", "_lighting", L"Lighting", READ_FIELD, 0, 0, 0, lighting},
        {L"Plant description", "_hardiness", L"Hardiness", READ_FIELD, 0, 0, 0, hardy},
        {L"Plant description", "_leaf", L"Leaf color", READ_FIELD, 0, 0, 0, text(sp, "leafColor")},
        {L"Plant description", "_fall", L"Fall color", READ_FIELD, 0, 0, 0, text(sp, "fall")},
        {L"Plant description", "_bloom", L"Bloom", READ_FIELD, 0, 0, 0, bloom},
        {L"Image and symbol", "props.render", L"Object type", CHOICE, 0, 0, 0, render_choices},
        {L"Image and symbol", "props.facesCamera", L"Image faces camera", CHECK_BOX, 1},
        {L"Image and symbol", "props.reverse", L"Reverse image", CHECK_BOX},
        {L"Image and symbol", "props.symbol", L"Plan symbol", CHOICE, 0, 0, 0,
         "auto=By plant type|deciduous=Deciduous "
         "tree|conifer=Conifer|palm=Palm|shrub=Shrub|perennial=Perennial|grass=Ornamental "
         "grass|groundcover=Groundcover|circle=Circle"},
        {L"Image and symbol", "fillMode", L"Symbol fill", CHOICE, 0, 0, 0,
         "default=Default|none=Transparent|color=Custom color"},
        {L"Image and symbol", "fillColor", L"Custom fill color", HEX_COLOR},
        {L"Image and symbol", "props.label", L"Show label", CHECK_BOX},
        {L"Image and symbol", "props.labelText", L"Custom label", LABEL},
        {L"Components", "props.schedule", L"Include in schedule", CHECK_BOX, 1},
        {L"Components", "props.inList", L"Include in materials list", CHECK_BOX, 1},
        {L"Components", "props.price", L"Price each", REAL_VALUE, plant_price(sp), 0, 100000},
        {L"Components", "props.supplier", L"Supplier", LABEL},
        {L"Components", "props.code", L"Code", LABEL},
        {L"Components", "props.comments", L"Comments", LABEL}};
    Inspector ui = {L"Plant Specification", draft, fields, COUNT(fields), owner};
    if (!editable) {
        int start = 0;
        while (start < COUNT(fields) && fields[start].type != READ_FIELD)
            start++;
        int n = start;
        while (n < COUNT(fields) && fields[n].type == READ_FIELD)
            n++;
        ui.title = L"Plant Information";
        ui.fields = fields + start;
        ui.count = n - start;
        ui.diagram = plant_card;
        ui.context = o;
    }
    if (inspect_settings(&ui) && editable) {
        double years = num(props, "age"), before = num(get(o, "props"), "age");
        if (years != before) {
            Json *projection = copy(o);
            plant_grow(projection, sp, years);
            const char *dims[] = {"width", "depth", "height"};
            for (int k = 0; k < 3; k++)
                if (num(o, dims[k]) == num(draft, dims[k]))
                    setnum(draft, dims[k], num(projection, dims[k]));
            drop(projection);
        }
        setstr(props, "fill",
               is(draft, "fillMode", "color") ? text(draft, "fillColor") : text(draft, "fillMode"));
        unset(draft, "fillMode");
        unset(draft, "fillColor");
        merge_fields(o, draft);
        changed(true);
    }
    drop(draft);
    return true;
}
bool plant_specification(Json *o) {
    return plant_info(NULL, o, get(definition(app.lib, o), "plant"), true);
}
Json *plant_schedule(Json *p, const char *level, bool estimate0) {
    Json *objects = get(p, "objects"), *items = get(app.lib.data, "items"), *rows = node(OBJECT);
    EACH (objects, i) {
        Json *o = at(objects, i), *props = get(o, "props");
        if ((level && !is(o, "levelId", level)) || !option(props, estimate0 ? "inList" : "schedule", true))
            continue;
        Json *item = get(items, text(o, "catalogId")), *sp = get(item, "plant");
        if (!sp)
            continue;
        double price = number(props, "price", plant_price(sp));
        char key[160];
        snprintf(key, sizeof key, "%s", id(item));
        Json *r = get(rows, key);
        if (r && price != num(r, "price")) {
            snprintf(key, sizeof key, "%s/%.17g", id(item), price);
            r = get(rows, key);
        }
        if (!r) {
            if (count(rows) >= 10000)
                continue;
            r = put(rows, key, node(OBJECT));
            setstr(r, "id", id(item));
            setnum(r, "price", price);
        }
        setnum(r, "qty", num(r, "qty") + 1);
        setnum(r, "height", fmax(num(r, "height"), num(o, "height")));
        setnum(r, "spread", fmax(num(r, "spread"), fmax(num(o, "width"), num(o, "depth"))));
    }
    return rows;
}
bool plant_command(int cmd) {
    if (cmd == PLANT_GROW)
        grow_dialog();
    else if (cmd == PLANT_DEFAULTS)
        plan_defaults(L"Plants");
    else if (cmd == PLANT_CHOOSE || cmd == PLANT_IMAGE)
        choose_plant(cmd);
    else if (cmd == PLANT_LIBRARY)
        panel_reveal(P_BROWSER, "core/Exteriors/Plants");
    else if (cmd == PLANT_SCHEDULE)
        open_schedule_key("plants");
    else if (cmd == PLANT_ZONES)
        hardiness_dialog();
    else
        return false;
    return true;
}
