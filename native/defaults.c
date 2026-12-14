#include "desktop.h"
#include <shlwapi.h>

/* Sections sharing one inspector point to its initial page. A category edit
   collects only the relevant pages from each provider. */
typedef enum {
    PLAN_DEFAULTS,
    CAMERA_PAGE,
    TRIM_PAGE,
    NOTE_PAGE,
    CABINET_PAGE,
    OPENING_PAGE,
    MEP_PAGE,
    OTHER_PAGE,
    MANAGER
} Provider;
typedef struct {
    const char *id;
    const wchar_t *page;
    Provider provider;
} Section;
static const Section sections[] = {{"walls", L"Walls"},
                                   {"pony-walls", L"Pony walls"},
                                   {"floors", L"Plan"},
                                   {"room-labels", L"Room labels"},
                                   {"electrical", L"Electrical"},
                                   {"electrical-connection", L"Wiring"},
                                   {"site", L"Terrain"},
                                   {"site-driveways", L"Driveways"},
                                   {"site-sidewalks", L"Sidewalks"},
                                   {"site-fencing", L"Fencing"},
                                   {"site-plants", L"Plants"},
                                   {"location", L"Site"},
                                   {"cad-general", L"CAD"},
                                   {"cad-line-styles", L"CAD"},
                                   {"cad-arrows", L"CAD arrows"},
                                   {"schedules.door", L"Schedule labels"},
                                   {"schedules.window", L"Schedule labels"},
                                   {"templates.primaryFormat", L"Plan"},
                                   {"templates.resetSettings", L"Reset Settings"},
                                   {"roofs", L"Roof"},
                                   {"dormers", L"Dormer"},
                                   {"cameras", L"Camera", CAMERA_PAGE},
                                   {"cameras.fullCamera", L"Camera", CAMERA_PAGE},
                                   {"cameras.perspectiveFloorOverview", L"Overviews", CAMERA_PAGE},
                                   {"cameras.orthoFullOverview", L"Overviews", CAMERA_PAGE},
                                   {"cameras.orthoFloorOverview", L"Overviews", CAMERA_PAGE},
                                   {"cameras.section", L"Sections", CAMERA_PAGE},
                                   {"cameras.backClipped", L"Sections", CAMERA_PAGE},
                                   {"cameras.wallElevation", L"Wall elevations", CAMERA_PAGE},
                                   {"cameras.walkPath", L"Walkthrough", CAMERA_PAGE},
                                   {"corner-boards", L"Corner boards", TRIM_PAGE},
                                   {"quoins", L"Quoins", TRIM_PAGE},
                                   {"moldings", L"Moldings", TRIM_PAGE},
                                   {"text", L"Text", NOTE_PAGE},
                                   {"rich-text", L"Text", NOTE_PAGE},
                                   {"callouts", L"Symbols", NOTE_PAGE},
                                   {"markers", L"Symbols", NOTE_PAGE},
                                   {"layers", NULL, MANAGER},
                                   {"room-types", NULL, MANAGER},
                                   {"text-styles", NULL, MANAGER},
                                   {"notes", NULL, MANAGER}};
static Section section_for(const char *key) {
    for (int i = 0; i < COUNT(sections); i++)
        if (SAME(sections[i].id, key))
            return sections[i];
    Provider provider = !strncmp(key, "cabinets-", 9)                              ? CABINET_PAGE
                        : !strncmp(key, "doors", 5) || !strncmp(key, "windows", 7) ? OPENING_PAGE
                        : !strncmp(key, "mep-defaults-", 13)                       ? MEP_PAGE
                                                                                   : OTHER_PAGE;
    return (Section){key, NULL, provider};
}
static void technique_defaults(void) {
    Json *choices = property(app.lib.data, "render.modes");
    Json *values = copy(property(app.lib.data, "render.techniques"));
    merge_fields(values, property(plan(), "rendering.techniques"));
    const Setting f[] = {
        {L"Default Techniques", "camera", L"Full cameras", CHOICE, 0, 0, 0, NULL, choices},
        {L"Default Techniques", "cameraAlt", L"Alternate camera", CHOICE, 0, 0, 0, NULL, choices},
        {L"Default Techniques", "overview", L"Overviews", CHOICE, 0, 0, 0, NULL, choices},
        {L"Default Techniques", "overviewAlt", L"Alternate overview", CHOICE, 0, 0, 0, NULL, choices},
        {L"Default Techniques", "elevation", L"Cross sections and elevations", CHOICE, 0, 0, 0, NULL, choices},
        {L"Default Techniques", "elevationAlt", L"Alternate elevation", CHOICE, 0, 0, 0, NULL, choices},
        {L"Default Techniques", "_alternate", L"Alternate", READ_FIELD, 0, 0, 0,
         "Right-drag with a camera tool to use the alternate technique."}};
    Inspector ui = {L"Rendering Techniques", values, f, COUNT(f)};
    if (inspect_settings(&ui)) {
        put(ensure(plan(), "rendering", OBJECT), "techniques", values);
        changed(true);
    } else
        drop(values);
}
void default_editor(const char *key) {
    Section s = section_for(key);
    switch (s.provider) {
    case PLAN_DEFAULTS:
        plan_defaults(s.page);
        break;
    case CAMERA_PAGE:
        camera_default_page(s.page);
        break;
    case TRIM_PAGE:
        molding_default_page(s.page);
        break;
    case NOTE_PAGE:
        annotation_default_page(s.page);
        break;
    case CABINET_PAGE:
        cabinet_defaults_for(SAME(key, "cabinets-general") ? 0
                             : SAME(key, "cabinets-base")  ? 1
                             : SAME(key, "cabinets-wall")  ? 2
                                                           : 3);
        break;
    case OPENING_PAGE: {
        const char *part = strchr(key, '.');
        opening_defaults_named(part ? part + 1 : SAME(key, "doors") ? "door-interior" : "window");
    } break;
    case MEP_PAGE:
        mep_defaults_for(key + 13);
        break;
    case MANAGER:
        if (visiting_specs())
            return;
        if (SAME(key, "layers"))
            panel(P_LAYERS);
        else if (SAME(key, "room-types"))
            room_command(ROOM_DEFINITIONS);
        else
            note_command(SAME(key, "notes") ? NOTE_TYPES : NOTE_STYLES);
        break;
    case OTHER_PAGE:
        if (SAME(key, "dimensions"))
            dim_edit_command(DIM_DEFAULTS);
        else if (SAME(key, "foundation"))
            foundation_command(FOUNDATION_DEFAULTS);
        else if (SAME(key, "framing"))
            frame_command(FRAMING_DEFAULTS);
        else if (SAME(key, "stairs"))
            stair_command(STAIR_DEFAULTS);
        else if (SAME(key, "estimating"))
            estimate_defaults();
        else if (SAME(key, "rendering-techniques"))
            technique_defaults();
        else if (SAME(key, "sun"))
            solar_command(SUN_DATE);
        break;
    }
}
static bool page_member(Section s, Json *field0) {
    const char *page = text(field0, "page"), *path = field0->key;
    if ((int)num(field0, "type") == ACTION_FIELD)
        return false;
    if (!s.page)
        return true;
    if (SAME(s.id, "electrical") && (SAME(page, "Outlets and switches") || SAME(page, "Light fixtures")))
        return true;
    if (SAME(s.id, "site") && SAME(page, "Terrain modifiers"))
        return true;
    if (SAME(s.id, "cad-general") && SAME(page, "CAD editing"))
        return true;
    if (SAME(s.id, "moldings") && SAME(page, "Finish"))
        return true;
    wchar_t wide_page[160];
    wide(wide_page, COUNT(wide_page), page);
    if (wcscmp(wide_page, s.page))
        return false;
    if (SAME(s.id, "schedules.door"))
        return !strncmp(path, "scheduleLabels.door.", 20);
    if (SAME(s.id, "schedules.window"))
        return !strncmp(path, "scheduleLabels.window.", 22);
    if (SAME(s.id, "floors") || SAME(s.id, "templates.primaryFormat")) {
        bool floor0 = SAME(path, "ceilingHeight") || SAME(path, "floorThickness");
        return floor0 == SAME(s.id, "floors");
    }
    if (SAME(s.id, "cameras") || SAME(s.id, "cameras.fullCamera")) {
        bool general = SAME(path, "bumpWalls") || SAME(path, "alwaysShowActive");
        return general == SAME(s.id, "cameras");
    }
    if (SAME(s.id, "cameras.section") || SAME(s.id, "cameras.backClipped"))
        return SAME(path, "backClippedPoche") == SAME(s.id, "cameras.backClipped");
    if (SAME(s.id, "cameras.perspectiveFloorOverview"))
        return !strncmp(path, "floor", 5);
    if (SAME(s.id, "cameras.orthoFullOverview"))
        return SAME(path, "orthoShadows");
    if (SAME(s.id, "cameras.orthoFloorOverview"))
        return !strncmp(path, "orthoFloor", 10);
    if (SAME(s.id, "cad-line-styles"))
        return SAME(path, "cadDefaults.dash");
    if (SAME(s.id, "rich-text"))
        return SAME(path, "richWidth");
    if (SAME(s.id, "text"))
        return !SAME(path, "richWidth");
    if (SAME(s.id, "callouts"))
        return SAME(path, "calloutShape");
    if (SAME(s.id, "markers"))
        return !SAME(path, "calloutShape");
    return true;
}

Json *default_fields_for(const char *key) {
    Section s = section_for(key);
    Json *fields = node(OBJECT);
    if (!visit_defaults(key, fields, NULL)) {
        drop(fields);
        return NULL;
    }
    for (int i = count(fields) - 1; i >= 0; i--)
        if (!page_member(s, at(fields, i)))
            remove_at(fields, i);
    return fields;
}

#define SECTION_LIMIT 128
typedef struct {
    Json *entry;
    Section section;
    Json *fields, *changes;
} Batch;
typedef struct {
    wchar_t page[256], label[256];
    char name[32];
    Json *original;
    Batch *provider;
} Entry;
static void batch_defaults(HWND h, Json **wanted, int count0) {
    Batch groups[SECTION_LIMIT] = {0};
    int n = 0, total = 0;
    for (int i = 0; i < count0; i++) {
        Section s = section_for(id(wanted[i]));
        if (s.provider == MANAGER)
            continue;
        int k = 0;
        while (k < n && (s.provider >= CABINET_PAGE || groups[k].section.provider != s.provider))
            k++;
        if (k == n) {
            Batch *g = groups + n++;
            *g = (Batch){wanted[i], s, node(OBJECT), node(OBJECT)};
            if (!visit_defaults(s.id, g->fields, NULL)) {
                native_prompt(h, L"Open this section by itself to edit its defaults.", L"Default Settings",
                              MB_OK | MB_ICONINFORMATION);
                goto done;
            }
        }
        Json *fields = groups[k].fields;
        EACH (fields, j) {
            Json *m = at(fields, j);
            if (!flag(m, "include") && page_member(s, m)) {
                setbool(m, "include", true);
                total++;
            }
        }
    }
    if (total > 0) {
        Entry *info = resize(NULL, sizeof *info * (size_t)total);
        Setting *fields = resize(NULL, sizeof *fields * (size_t)total);
        Json *defaults = node(OBJECT), *changes = node(OBJECT);
        int used = 0;
        for (int i = 0; i < n; i++) {
            Batch *g = groups + i;
            EACH (g->fields, j) {
                Json *m = at(g->fields, j);
                if (!flag(m, "include"))
                    continue;
                Entry *e = info + used;
                e->provider = g;
                e->original = m;
                wchar_t page[160], name[80];
                wide(name, COUNT(name), text(g->entry, "label"));
                wide(page, COUNT(page), text(m, "page"));
                if (g->section.provider >= CABINET_PAGE && g->section.provider <= MEP_PAGE)
                    swprintf(e->page, COUNT(e->page), L"%ls - %ls", name, page);
                else
                    wcscpy(e->page, page);
                wide(e->label, COUNT(e->label), text(m, "label"));
                snprintf(e->name, sizeof e->name, "setting%d", used);
                fields[used++] =
                    (Setting){e->page,       e->name,       e->label, (int)num(m, "type"), num(m, "initial"),
                              num(m, "min"), num(m, "max"), NULL,     get(m, "items")};
                put(defaults, e->name, copy(get(m, "value")));
            }
        }
        Inspector ui = {L"Edit Default Settings", changes, fields, used, h, NULL, defaults};
        if (inspect_settings(&ui) && count(changes)) {
            bool ok = true;
            for (int i = 0; i < used; i++) {
                Entry *e = info + i;
                Json *value = get(changes, e->name);
                if (value)
                    put(e->provider->changes, e->original->key, copy(value));
            }
            for (int i = 0; i < n && ok; i++) {
                Batch *g = groups + i;
                if (count(g->changes))
                    ok = visit_defaults(g->section.id, g->fields, g->changes);
            }
            changed(ok);
        }
        drop(defaults);
        drop(changes);
        free(info);
        free(fields);
    } else
        for (int i = 0; i < count0; i++)
            default_editor(id(wanted[i]));
done:
    for (int i = 0; i < n; i++) {
        drop(groups[i].fields);
        drop(groups[i].changes);
    }
}

void category_defaults(const char *first) {
    Json *list = get(app.lib.data, "defaultSections");
    EACH (list, i) {
        Json *children = get(at(list, i), "children"), *initial = find_id(children, first);
        if (!initial)
            continue;
        Json *wanted[SECTION_LIMIT] = {initial};
        int n = 1;
        EACH (children, k) {
            Json *entry = at(children, k);
            if (entry != initial && *id(entry) && n < COUNT(wanted))
                wanted[n++] = entry;
        }
        batch_defaults(app.main, wanted, n);
        return;
    }
    default_editor(first);
}

typedef struct {
    Json *item;
    HTREEITEM node;
    int parent;
    bool visible, chosen, expanded;
} TreeRow;
typedef struct {
    DialogLayout layout;
    HWND tree;
    TreeRow rows[SECTION_LIMIT];
    int n, anchor;
    bool updating, search;
    const char *first;
} DefaultTree;
static int row_index(DefaultTree *d, HTREEITEM node0) {
    if (!node0)
        return -1;
    for (int i = 0; i < d->n; i++)
        if (d->rows[i].node == node0)
            return i;
    return -1;
}
static int tree_cursor(DefaultTree *d) {
    return row_index(d, TreeView_GetSelection(d->tree));
}
static bool unfolded(DefaultTree *d, int i) {
    int parent = d->rows[i].parent;
    return d->rows[i].visible &&
           (parent < 0 ||
            (TreeView_GetItemState(d->tree, d->rows[parent].node, TVIS_EXPANDED) & TVIS_EXPANDED));
}
static int selected_entries(DefaultTree *d, Json **entries) {
    int n = 0;
    for (int i = 0; i < d->n; i++) {
        TreeRow *r = d->rows + i;
        if (r->visible && *id(r->item) &&
            ((r->chosen && unfolded(d, i)) || (r->parent >= 0 && d->rows[r->parent].chosen))) {
            if (entries)
                entries[n] = r->item;
            n++;
        }
    }
    return n;
}
static void tree_detail(HWND h, DefaultTree *d) {
    int n = selected_entries(d, NULL);
    EnableWindow(GetDlgItem(h, IDOK), n > 0);
    wchar_t label[256];
    if (!TreeView_GetCount(d->tree))
        wcscpy(label, L"No default settings match your search.");
    else if (n > 1)
        swprintf(label, COUNT(label), L"%d sections selected", n);
    else
        wcscpy(label, L"Use Ctrl or Shift to select multiple sections.");
    SetDlgItemTextW(h, 12, label);
    InvalidateRect(d->tree, NULL, FALSE);
}
static void tree_select(HWND h, DefaultTree *d, int i, bool ctrl, bool shift) {
    if (i < 0 || i >= d->n)
        return;
    if (!ctrl)
        for (int k = 0; k < d->n; k++)
            d->rows[k].chosen = false;
    if (shift && d->anchor >= 0 && unfolded(d, d->anchor)) {
        for (int k = min(d->anchor, i); k <= max(d->anchor, i); k++)
            if (unfolded(d, k))
                d->rows[k].chosen = true;
    } else {
        d->rows[i].chosen = !ctrl || !d->rows[i].chosen;
        d->anchor = i;
    }
    d->updating = true;
    TreeView_SelectItem(d->tree, d->rows[i].node);
    TreeView_EnsureVisible(d->tree, d->rows[i].node);
    d->updating = false;
    tree_detail(h, d);
}
static bool contains_words(Json *item, wchar_t **words, int n) {
    if (!n)
        return true;
    wchar_t name[256], terms[4096];
    wide(name, COUNT(name), text(item, "label"));
    wide(terms, COUNT(terms), text(item, "keywords"));
    for (int i = 0; i < n; i++)
        if (!StrStrIW(name, words[i]) && !StrStrIW(terms, words[i]))
            return false;
    return true;
}
static void tree_filter(HWND h, DefaultTree *d) {
    wchar_t query[256], *words[128], *ctx = NULL;
    GetDlgItemTextW(h, 11, query, COUNT(query));
    int n = 0;
    for (wchar_t *word = wcstok_s(query, L" \t\r\n", &ctx); word && n < COUNT(words);
         word = wcstok_s(NULL, L" \t\r\n", &ctx))
        words[n++] = word;
    d->search = n > 0;
    d->updating = true;
    SendMessageW(d->tree, WM_SETREDRAW, FALSE, 0);
    TreeView_DeleteAllItems(d->tree);
    bool show_group = false;
    for (int i = 0; i < d->n; i++) {
        TreeRow *r = d->rows + i;
        r->node = NULL;
        r->chosen = false;
        if (r->parent < 0)
            show_group = contains_words(r->item, words, n);
        r->visible = show_group || contains_words(r->item, words, n);
        if (r->parent >= 0 && r->visible)
            d->rows[r->parent].visible = true;
    }
    int first = -1, best = -1;
    for (int i = 0; i < d->n; i++) {
        TreeRow *r = d->rows + i;
        if (!r->visible)
            continue;
        wchar_t text0[256];
        wide(text0, COUNT(text0), text(r->item, "label"));
        HTREEITEM parent = r->parent >= 0 ? d->rows[r->parent].node : TVI_ROOT;
        TVINSERTSTRUCTW insert = {.hParent = parent, .hInsertAfter = TVI_LAST};
        insert.item = (TVITEMW){.mask = TVIF_TEXT | TVIF_PARAM, .pszText = text0, .lParam = i};
        r->node = TreeView_InsertItem(d->tree, &insert);
        if ((r->parent < 0 || d->search) && (!d->search || *id(r->item))) {
            int score = 0;
            if (d->search && r->parent >= 0 && contains_words(d->rows[r->parent].item, words, n))
                score = 1;
            if (d->search && n == 1 && !_wcsicmp(words[0], text0))
                score = 2;
            if (score > best) {
                first = i;
                best = score;
            }
        }
    }
    for (int i = 0; i < d->n; i++) {
        TreeRow *r = d->rows + i;
        if (r->node && r->parent < 0 && (r->expanded || d->search))
            TreeView_Expand(d->tree, r->node, TVE_EXPAND);
    }
    d->anchor = -1;
    d->updating = false;
    tree_select(h, d, first, false, false);
    SendMessageW(d->tree, WM_SETREDRAW, TRUE, 0);
    tree_detail(h, d);
}
static void edit_selected(HWND h, DefaultTree *d) {
    Json *wanted[SECTION_LIMIT];
    int n = selected_entries(d, wanted);
    if (!n)
        return;
    for (int i = 0; i < n; i++)
        if (SAME(id(wanted[i]), "layers")) {
            EndDialog(h, IDOK);
            panel(P_LAYERS);
            return;
        }
    if (n == 1)
        default_editor(id(wanted[0]));
    else
        batch_defaults(h, wanted, n);
    SetFocus(d->tree);
}
static LRESULT CALLBACK defaults_tree_input(HWND tree, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR sid,
                                            DWORD_PTR data) {
    DefaultTree *d = (DefaultTree *)data;
    if (msg == WM_NCDESTROY)
        RemoveWindowSubclass(tree, defaults_tree_input, sid);
    if (msg == WM_LBUTTONDOWN) {
        TVHITTESTINFO ht = {.pt = {GET_X_LPARAM(lp), GET_Y_LPARAM(lp)}};
        TreeView_HitTest(tree, &ht);
        if (ht.hItem && (ht.flags & (TVHT_ONITEMLABEL | TVHT_ONITEMICON | TVHT_ONITEMRIGHT))) {
            SetFocus(tree);
            tree_select(GetParent(tree), d, row_index(d, ht.hItem), (wp & MK_CONTROL) != 0,
                        (wp & MK_SHIFT) != 0);
            return 0;
        }
    }
    if (msg == WM_KEYDOWN) {
        if (wp == 'F' && GetKeyState(VK_CONTROL) < 0) {
            SetFocus(GetDlgItem(GetParent(tree), 11));
            SendDlgItemMessageW(GetParent(tree), 11, EM_SETSEL, 0, -1);
            return 0;
        }
        if (wp == VK_SPACE) {
            tree_select(GetParent(tree), d, tree_cursor(d), true, false);
            return 0;
        }
    }
    return DefSubclassProc(tree, msg, wp, lp);
}
static INT_PTR CALLBACK defaults_proc(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    DefaultTree *d = (DefaultTree *)GetWindowLongPtrW(h, DWLP_USER);
    if (msg == WM_INITDIALOG) {
        static const DialogAnchor anchors[] = {{10, GROW_X | GROW_Y},   {11, GROW_X},
                                               {12, GROW_X | MOVE_Y},   {13, MOVE_Y},
                                               {IDOK, MOVE_X | MOVE_Y}, {IDCANCEL, MOVE_X | MOVE_Y}};
        d = (DefaultTree *)lp;
        SetWindowLongPtrW(h, DWLP_USER, lp);
        init_dialog_layout(h, &d->layout, anchors, COUNT(anchors));
        SendDlgItemMessageW(h, 11, EM_SETLIMITTEXT, 255, 0);
        SendDlgItemMessageW(h, 11, EM_SETCUEBANNER, TRUE, (LPARAM)L"Search default settings");
        d->tree = GetDlgItem(h, 10);
        TreeView_SetExtendedStyle(d->tree, TVS_EX_DOUBLEBUFFER, TVS_EX_DOUBLEBUFFER);
        SetWindowSubclass(d->tree, defaults_tree_input, 1, (DWORD_PTR)d);
        Json *items = get(app.lib.data, "defaultSections");
        EACH (items, i) {
            int parent = d->n;
            if (parent == SECTION_LIMIT)
                break;
            Json *entry = at(items, i), *children = get(entry, "children");
            d->rows[d->n++] = (TreeRow){.item = entry, .parent = -1};
            EACH (children, j) {
                if (d->n == SECTION_LIMIT)
                    break;
                d->rows[d->n++] = (TreeRow){.item = at(children, j), .parent = parent};
            }
        }
        tree_filter(h, d);
        if (d->first) {
            for (int i = 0; i < d->n; i++) {
                TreeRow *row = d->rows + i;
                if (!is(row->item, "id", d->first))
                    continue;
                if (row->parent >= 0)
                    TreeView_Expand(d->tree, d->rows[row->parent].node, TVE_EXPAND);
                tree_select(h, d, i, false, false);
                TreeView_EnsureVisible(d->tree, row->node);
                break;
            }
        }
        SetFocus(GetDlgItem(h, 11));
        return FALSE;
    }
    if (!d)
        return FALSE;
    if (size_dialog(h, &d->layout, msg, wp, lp))
        return TRUE;
    if (msg == WM_NOTIFY && wp == 10 && !d->updating) {
        NMHDR *n = (NMHDR *)lp;
        if (n->code == TVN_SELCHANGEDW)
            tree_select(h, d, tree_cursor(d), GetKeyState(VK_CONTROL) < 0, GetKeyState(VK_SHIFT) < 0);
        else if (n->code == TVN_ITEMEXPANDEDW) {
            NMTREEVIEWW *ev = (NMTREEVIEWW *)n;
            int i = row_index(d, ev->itemNew.hItem);
            if (i >= 0 && !d->search)
                d->rows[i].expanded = ev->action == TVE_EXPAND;
            tree_detail(h, d);
        } else if (n->code == NM_CUSTOMDRAW) {
            NMTVCUSTOMDRAW *ev = (NMTVCUSTOMDRAW *)n;
            LRESULT result = CDRF_DODEFAULT;
            if (ev->nmcd.dwDrawStage == CDDS_PREPAINT)
                result = CDRF_NOTIFYITEMDRAW;
            else if (ev->nmcd.dwDrawStage == CDDS_ITEMPREPAINT) {
                int i = (int)ev->nmcd.lItemlParam;
                if (i >= 0 && i < d->n) {
                    ev->nmcd.uItemState &= ~CDIS_SELECTED;
                    ev->clrText = ui_palette.text;
                    ev->clrTextBk = d->rows[i].chosen ? ui_palette.pressed : ui_palette.field;
                    result = CDRF_NEWFONT;
                }
            }
            SetWindowLongPtrW(h, DWLP_MSGRESULT, result);
            return TRUE;
        } else if (n->code == NM_DBLCLK || n->code == NM_RETURN) {
            int i = tree_cursor(d);
            if (i < 0 || (n->code == NM_DBLCLK && !*id(d->rows[i].item)))
                return FALSE;
            if (n->code == NM_DBLCLK)
                tree_select(h, d, i, false, false);
            edit_selected(h, d);
            SetWindowLongPtrW(h, DWLP_MSGRESULT, TRUE);
        } else
            return FALSE;
        return TRUE;
    }
    if (msg != WM_COMMAND)
        return FALSE;
    int cmd = LOWORD(wp);
    if (cmd == 11 && HIWORD(wp) == EN_CHANGE)
        tree_filter(h, d);
    else if (cmd == IDOK)
        edit_selected(h, d);
    else if (cmd == IDCANCEL)
        EndDialog(h, IDCANCEL);
    else if (cmd == 13)
        native_prompt(h,
                      L"Search by category, setting or field name. Select a category to edit its sections "
                      L"together, or hold Ctrl or Shift to select several sections. Use OK in the editor to "
                      L"save changes in the plan. Manage room types, text styles and note types individually.",
                      L"Default Settings", MB_OK | MB_ICONINFORMATION);
    else
        return FALSE;
    return TRUE;
}
void default_settings(const char *first) {
    DefaultTree d = {.first = first};
    native_dialog(app.instance, MAKEINTRESOURCEW(222), app.main, defaults_proc, (LPARAM)&d);
}
