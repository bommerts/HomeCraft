/* Compare Drawing Revisions: the real dialog over a saved plan and its edits. */
static const wchar_t *const revisions_title = L"Compare Drawing Revisions";
typedef struct {
    int red, green, orange;
} RevisionInk;

// Paint the comparison picture and count the pixels of each mark.
static RevisionInk revision_picture(HWND h) {
    HWND view = GetDlgItem(h, 15);
    DRAWITEMSTRUCT item = {.CtlType = ODT_STATIC, .CtlID = 15, .hwndItem = view};
    GetClientRect(view, &item.rcItem);
    HDC screen = GetDC(NULL);
    item.hDC = CreateCompatibleDC(screen);
    HBITMAP picture = CreateCompatibleBitmap(screen, item.rcItem.right, item.rcItem.bottom);
    HGDIOBJ old = SelectObject(item.hDC, picture);
    SendMessageW(h, WM_DRAWITEM, 15, (LPARAM)&item);
    RevisionInk ink = {0};
    for (int y = 0; y < item.rcItem.bottom; y++)
        for (int x = 0; x < item.rcItem.right; x++) {
            COLORREF c = GetPixel(item.hDC, x, y);
            int r = GetRValue(c), g = GetGValue(c), b = GetBValue(c);
            ink.red += r > 200 && g < 90 && b < 90;
            ink.green += r < 40 && g > 120 && b < 110;
            ink.orange += r > 200 && g > 100 && g < 150 && b < 40;
        }
    SelectObject(item.hDC, old);
    DeleteObject(picture);
    DeleteDC(item.hDC);
    ReleaseDC(NULL, screen);
    return ink;
}
static int revision_count(HWND h) {
    return ListView_GetItemCount(GetDlgItem(h, 14));
}
static void revision_combo(HWND h, int id0, int index) {
    CHECK(ComboBox_SetCurSel(GetDlgItem(h, id0), index) == index);
    SendMessageW(h, WM_COMMAND, MAKEWPARAM(id0, CBN_SELCHANGE), (LPARAM)GetDlgItem(h, id0));
}
// Find the only row with these words in one column, and select it.
static int revision_row(HWND h, int column, const wchar_t *words) {
    HWND list = GetDlgItem(h, 14);
    int found = -1;
    for (int i = 0; i < revision_count(h); i++) {
        wchar_t cell[300] = L"";
        ListView_GetItemText(list, i, column, cell, COUNT(cell));
        if (wcsstr(cell, words)) {
            CHECK(found < 0);
            found = i;
        }
    }
    if (found < 0) {
        fwprintf(stderr, L"FAILED no change with '%ls'\n", words);
        exit(1);
    }
    ListView_SetItemState(list, found, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
    return found;
}
static bool revision_text(HWND h, int id0, const wchar_t *words) {
    wchar_t text[1200] = L"";
    GetDlgItemTextW(h, id0, text, COUNT(text));
    return wcsstr(text, words) != NULL;
}

static bool verify_revision_copy(const char *text) {
    return !strncmp(text, "No.\tChange\tType", 15) && strstr(text, "width 3' 0\" to 4' 0\"");
}

static int same_revisions(HWND h) {
    CHECK(!revision_count(h) && revision_text(h, 19, L"No differences found"));
    CHECK(!IsWindowEnabled(GetDlgItem(h, IDOK)) && !IsWindowEnabled(GetDlgItem(h, 27)));
    CHECK(!IsWindowEnabled(GetDlgItem(h, 23)));
    RevisionInk ink = revision_picture(h);
    CHECK(!ink.red && !ink.green && !ink.orange);
    return IDCANCEL;
}
static void show_revisions(HWND h) {
    for (int i = 0; i < revision_count(h); i++) {
        wchar_t cell[300];
        for (int k = 0; k < 6; k++) {
            ListView_GetItemText(GetDlgItem(h, 14), i, k, cell, COUNT(cell));
            fwprintf(stderr, L"%ls | ", cell);
        }
        fwprintf(stderr, L"\n");
    }
}
static int review_revisions(HWND h) {
    if (revision_count(h) != 5)
        show_revisions(h);
    CHECK(revision_count(h) == 5);
    CHECK(revision_text(h, 19, L"5 differences: 1 added, 3 changed, 1 removed"));
    CHECK(revision_text(h, 20, L"Last saved copy"));
    revision_row(h, 5, L"width 3' 0\" to 4' 0\"");
    CHECK(revision_text(h, 18, L"~ Changed: Window") && revision_text(h, 18, L"Doors and windows"));
    RevisionInk ink = revision_picture(h);
    CHECK(ink.orange > 20);
    // The picture shows both versions, then each alone.
    CheckDlgButton(h, 28, BST_UNCHECKED);
    dialog_press(h, 28);
    dialog_press(h, 29);
    ink = revision_picture(h);
    CHECK(ink.red > 20 && ink.green > 20 && ink.orange > 20);
    revision_combo(h, 16, 1);
    ink = revision_picture(h);
    CHECK(ink.red > 20 && !ink.green);
    revision_combo(h, 16, 2);
    ink = revision_picture(h);
    CHECK(!ink.red && ink.green > 20);
    revision_combo(h, 16, 3);
    ink = revision_picture(h);
    CHECK(ink.red > 20 && ink.green > 20);
    revision_combo(h, 16, 0);
    CheckDlgButton(h, 28, BST_CHECKED);
    dialog_press(h, 28);
    // A change on a page switches the picture to that page.
    revision_row(h, 5, L"moved 1\"");
    CHECK(revision_text(h, 18, L"Page items"));
    ink = revision_picture(h);
    CHECK(ink.orange > 20);
    // Filters by change, type and place, then a search.
    revision_combo(h, 10, 1);
    CHECK(revision_count(h) == 1);
    revision_combo(h, 10, 0);
    revision_combo(h, 11, 1);
    CHECK(revision_count(h) == 1);
    revision_combo(h, 11, 0);
    revision_combo(h, 12, 1);
    CHECK(revision_count(h) == 3);
    revision_combo(h, 12, 0);
    CHECK(SetDlgItemTextW(h, 13, L"window width"));
    CHECK(revision_count(h) == 1);
    CHECK(SetDlgItemTextW(h, 13, L"nothing like this"));
    CHECK(!revision_count(h) && !IsWindowEnabled(GetDlgItem(h, IDOK)));
    CHECK(SetDlgItemTextW(h, 13, L""));
    CHECK(revision_count(h) == 5);
    dialog_press(h, 23);
    CHECK(revision_text(h, 20, L"Exported 5 listed changes"));
    verify_copy = verify_revision_copy;
    dialog_press(h, 24);
    CHECK(revision_text(h, 20, L"Copied 5 listed changes"));
    dialog_press(h, 25);
    // Swapping the roles turns the addition into a removal.
    revision_row(h, 1, L"+ Added");
    CheckDlgButton(h, 26, BST_CHECKED);
    dialog_press(h, 26);
    CHECK(revision_count(h) == 5);
    revision_row(h, 5, L"width 4' 0\" to 3' 0\"");
    CheckDlgButton(h, 26, BST_UNCHECKED);
    dialog_press(h, 26);
    revision_row(h, 5, L"width 3' 0\" to 4' 0\"");
    MoveWindow(h, 0, 0, 1300, 900, FALSE);
    CHECK(revision_picture(h).orange > 20);
    return IDCANCEL;
}
static int cancel_revision_form(HWND h) {
    (void)h;
    return IDCANCEL;
}
static int fill_revision_form(HWND h) {
    inspector_change(h, 0, L"7");
    inspector_change(h, 3, L"Client changes");
    return IDOK;
}
static int add_revision_clouds(HWND h) {
    dialog_press(h, 22);
    CHECK(revision_text(h, 20, L"5 changes checked"));
    dialog_press(h, 27);
    CHECK(!count(get(plan(), "annotations")));
    dialog_press(h, 27);
    CHECK(revision_text(h, 20, L"Added") && revision_text(h, 20, L"revision clouds"));
    return IDCANCEL;
}
static int compare_with_another(HWND h) {
    dialog_press(h, 21);
    return 3;
}
static int go_to_wall(HWND h) {
    revision_row(h, 2, L"Walls");
    dialog_press(h, IDOK);
    return IDOK;
}
static int go_to_page_item(HWND h) {
    revision_row(h, 5, L"moved 1\"");
    dialog_press(h, IDOK);
    return IDOK;
}
static void verify_revision_print(HENHMETAFILE sheet, int page) {
    CHECK(!page && printed_text(sheet, L"Doors and windows"));
}

static void revisions_commands(const wchar_t *dir) {
    const int compare = command_id("tools.compareRevisions");
    wchar_t saved[1024], broken[1024], list[1024], later[1024];
    swprintf(saved, COUNT(saved), L"%ls\\Revisions.house", dir);
    swprintf(broken, COUNT(broken), L"%ls\\Broken.house", dir);
    swprintf(list, COUNT(list), L"%ls\\Changes.csv", dir);
    swprintf(later, COUNT(later), L"%ls\\Revisions2.house", dir);
    command(NEW_PLAN);
    command(SELECT_TOOL);
    V corner[] = {{0, 0}, {240, 0}, {240, 180}, {0, 180}};
    for (int i = 0; i < 4; i++) {
        Json *wall = create(plan(), "walls", level_id());
        setpt(wall, "a", corner[i]);
        setpt(wall, "b", corner[(i + 1) % 4]);
        setnum(wall, "thickness", 6);
        setnum(wall, "height", 96);
        if (!i) {
            char host[128];
            snprintf(host, sizeof host, "%s", text(wall, "id"));
            Json *window = create(plan(), "openings", NULL);
            setstr(window, "wallId", host);
            setstr(window, "kind", "window");
            setnum(window, "offset", 120);
            setnum(window, "width", 36);
            setnum(window, "height", 48);
            setnum(window, "sill", 36);
        }
    }
    Json *shape = create(plan(), "cadShapes", level_id());
    setstr(shape, "kind", "polyline");
    Json *pts = put(shape, "pts", node(ARRAY));
    push(pts, point(v(60, 60)));
    push(pts, point(v(140, 60)));
    Json *layout = layout_draft(plan()), *sheet = insert_sheet(layout, 0, NULL, false);
    setstr(sheet, "paper", "letter");
    Json *item = create(sheet, "items", NULL);
    setstr(item, "kind", "text");
    setstr(item, "text", "Verify all sizes");
    setnum(item, "x", 2);
    setnum(item, "y", 2);
    setnum(item, "w", 3);
    setnum(item, "h", 0.5);
    char item_id[128];
    snprintf(item_id, sizeof item_id, "%s", text(item, "id"));
    put(plan(), "layout", layout);
    changed(true);
    expect_file(true, L"house", saved);
    command(SAVE_AS);
    CHECK(!dirty(&app.doc));

    // Nothing differs from the file that was just saved.
    expect_choice(revisions_title, L"Last saved copy");
    expect_step((DialogStep){315, revisions_title, NULL, same_revisions});
    int step = app.doc.current;
    command(compare);
    CHECK(app.doc.current == step && !dirty(&app.doc));
    // Cancel in the chooser, then a file that is not a drawing.
    expect_step((DialogStep){206, revisions_title, NULL, NULL});
    command(compare);
    CHECK(save_bytes(broken, "{\"levels\":"));
    expect_choice(revisions_title, L"Choose a drawing file...");
    expect_file(false, L"house", broken);
    expect_prompt(L"HomeCraft", L"could not be read", IDOK);
    expect_step((DialogStep){206, revisions_title, NULL, NULL});
    command(compare);
    CHECK(app.doc.current == step && !step_count);

    setnum(at(get(plan(), "openings"), 0), "width", 48);
    Json *wall = create(plan(), "walls", level_id());
    setpt(wall, "a", v(150, 0));
    setpt(wall, "b", v(150, 180));
    setnum(wall, "thickness", 6);
    setnum(wall, "height", 96);
    char wall_id[128];
    snprintf(wall_id, sizeof wall_id, "%s", text(wall, "id"));
    remove_at(get(plan(), "cadShapes"), 0);
    layout = get(plan(), "layout");
    setnum(find_id(get(at(get(layout, "sheets"), 0), "items"), item_id), "x", 3);
    setstr(get(layout, "titleBlock"), "client", "Second Client");
    changed(true);
    step = app.doc.current;

    expect_choice(revisions_title, L"Last saved copy");
    expect_step((DialogStep){315, revisions_title, NULL, review_revisions});
    expect_file(true, L"csv", list);
    print_test = (PrintTest){L"Drawing Changes", letter_area, 0, verify_revision_print};
    command(compare);
    CHECK(app.doc.current == step && print_test.pages >= 1);
    CHECK(DeleteFileW(list));

    // Two forms: the first is canceled. The clouds and the row are one step.
    expect_choice(revisions_title, L"Last saved copy");
    expect_step((DialogStep){315, revisions_title, NULL, add_revision_clouds});
    expect_inspector(L"Add Revision Clouds", cancel_revision_form);
    expect_inspector(L"Add Revision Clouds", fill_revision_form);
    command(compare);
    CHECK(app.doc.current == step + 1);
    int clouds = count(get(plan(), "annotations"));
    CHECK(clouds >= 1 && is(at(get(plan(), "annotations"), 0), "kind", "cloud"));
    CHECK(is(at(get(plan(), "annotations"), 0), "tag", "7"));
    layout = get(plan(), "layout");
    Json *row = at(get(layout, "revisions"), 0);
    CHECK(count(get(layout, "revisions")) == 1 && is(row, "number", "7"));
    CHECK(is(row, "description", "Client changes") && strlen(text(row, "date")) == 10);
    CHECK(count(get(at(get(layout, "sheets"), 0), "items")) == 2);
    CHECK(is(get(layout, "titleBlock"), "revision", "7"));
    command(UNDO);
    CHECK(!count(get(plan(), "annotations")) && !count(get(get(plan(), "layout"), "revisions")));
    CHECK(count(get(at(get(get(plan(), "layout"), "sheets"), 0), "items")) == 1);
    command(REDO);
    CHECK(count(get(plan(), "annotations")) == clouds);

    // Comparing never writes to the other file.
    Json *file = read_plan(saved);
    CHECK(num(at(get(file, "openings"), 0), "width") == 36 && count(get(file, "walls")) == 4);
    drop(file);
    expect_file(true, L"house", later);
    command(SAVE_AS);
    command(NEW_PLAN);
    expect_file(false, L"house", later);
    command(OPEN_PLAN);
    CHECK(count(get(plan(), "annotations")) == clouds);
    CHECK(is(at(get(get(plan(), "layout"), "revisions"), 0), "number", "7"));

    // Compare again from the dialog, then follow a change to its floor.
    expect_choice(revisions_title, L"Last saved copy");
    expect_step((DialogStep){315, revisions_title, NULL, compare_with_another});
    expect_choice(revisions_title, L"Choose a drawing file...");
    expect_file(false, L"house", saved);
    expect_step((DialogStep){315, revisions_title, NULL, go_to_page_item});
    command(compare);
    HWND sheets = workspace_find(SHEETS);
    CHECK(sheets && workspace_active() == sheets);
    command(VIEW_CLOSE);
    CHECK(DeleteFileW(broken));
    for (int i = count(get(plan(), "annotations")) - 1; i >= 0; i--)
        remove_at(get(plan(), "annotations"), i);
    changed(true);
    expect_choice(revisions_title, L"Choose a drawing file...");
    expect_file(false, L"house", saved);
    expect_step((DialogStep){315, revisions_title, NULL, go_to_wall});
    command(compare);
    CHECK(app.view == PLAN_VIEW && fabs(app.center.x - 150) < 1 && fabs(app.center.y - 90) < 1);
    CHECK(selection_count() == 1 && is(app.sel, "id", wall_id));
    CHECK(DeleteFileW(saved) && DeleteFileW(later));
    if (dirty(&app.doc))
        expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
