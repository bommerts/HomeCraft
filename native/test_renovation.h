static Json *renovation_wall(const char *id) {
    return find_id(get(plan(), "walls"), id);
}
static void renovation_pick(HWND h, int id0, int n) {
    HWND box = GetDlgItem(h, id0);
    CHECK(ComboBox_SetCurSel(box, n) == n);
    SendMessageW(h, WM_COMMAND, MAKEWPARAM(id0, CBN_SELCHANGE), (LPARAM)box);
}
static int renovation_rows(HWND h) {
    return ListView_GetItemCount(GetDlgItem(h, 14));
}
static bool renovation_cell(HWND h, int row, int column, const wchar_t *part) {
    wchar_t words[200] = L"";
    ListView_GetItemText(GetDlgItem(h, 14), row, column, words, COUNT(words));
    return wcsstr(words, part) != NULL;
}
static bool renovation_says(HWND h, int id0, const wchar_t *part) {
    wchar_t words[400] = L"";
    GetDlgItemTextW(h, id0, words, COUNT(words));
    return wcsstr(words, part) != NULL;
}
static int leave_renovation(HWND h) {
    CHECK(renovation_says(h, 16, L"Choose what is there now"));
    CHECK(!renovation_rows(h) && !IsWindowEnabled(GetDlgItem(h, IDOK)));
    CHECK(!IsWindowEnabled(GetDlgItem(h, 10)) && !IsWindowEnabled(GetDlgItem(h, 22)));
    CHECK(!IsWindowEnabled(GetDlgItem(h, 23)) && !IsWindowEnabled(GetDlgItem(h, 24)));
    return IDCANCEL;
}
static int start_renovation(HWND h) {
    dialog_press(h, 20);
    CHECK(renovation_says(h, 16, L"this drawing as of"));
    CHECK(ComboBox_GetCurSel(GetDlgItem(h, 10)) == 4 && !renovation_rows(h));
    renovation_pick(h, 11, 4);
    CHECK(renovation_rows(h) == 2);
    renovation_pick(h, 11, 0);
    // Keep it when the question is canceled.
    dialog_press(h, 20);
    return IDCANCEL;
}
static int renovation_quantities(HWND h) {
    int all = renovation_rows(h);
    CHECK(all > 0 && renovation_says(h, 17, L"Moved items"));
    renovation_pick(h, 11, 1);
    int out = renovation_rows(h);
    renovation_pick(h, 11, 2);
    int in = renovation_rows(h);
    CHECK(out > 0 && in > 0 && out <= all && in <= all);
    renovation_pick(h, 11, 0);
    dialog_press(h, 25);
    CHECK(renovation_says(h, 17, L"Exported"));
    return IDCANCEL;
}
static int review_renovation(HWND h) {
    CHECK(renovation_rows(h) == 2);
    CHECK(renovation_cell(h, 0, 0, L"Demolish") && renovation_cell(h, 0, 3, L"Part of"));
    CHECK(renovation_cell(h, 1, 0, L"New"));
    renovation_pick(h, 11, 1);
    CHECK(renovation_rows(h) == 1);
    renovation_pick(h, 11, 0);
    dialog_press(h, 24);
    dialog_press(h, 25);
    CHECK(renovation_says(h, 17, L"Exported 2 rows"));
    renovation_pick(h, 10, 2);
    CheckDlgButton(h, 28, BST_CHECKED);
    dialog_press(h, 28);
    CheckDlgButton(h, 27, BST_CHECKED);
    dialog_press(h, 27);
    return IDCANCEL;
}
static int mark_renovation(HWND h) {
    redline_row(h, 1);
    dialog_press(h, 23);
    CHECK(renovation_rows(h) == 1);
    renovation_pick(h, 11, 5);
    CHECK(renovation_rows(h) == 1 && renovation_cell(h, 0, 4, L"By hand"));
    renovation_pick(h, 11, 0);
    return IDCANCEL;
}
static int go_to_renovation(HWND h) {
    redline_row(h, 1);
    dialog_press(h, IDOK);
    return IDOK;
}
static int import_renovation(HWND h) {
    dialog_press(h, 21);
    CHECK(renovation_says(h, 16, L"AsBuilt.house, imported"));
    CHECK(!renovation_rows(h));
    return IDCANCEL;
}
static int refuse_renovation_file(HWND h) {
    dialog_press(h, 21);
    CHECK(renovation_says(h, 16, L"this drawing as of"));
    return IDCANCEL;
}
static int clear_renovation(HWND h) {
    dialog_press(h, 22);
    CHECK(renovation_says(h, 16, L"Choose what is there now"));
    return IDCANCEL;
}
// Colors of the overlay on a picture of the floor plan.
static void renovation_colors(int *red, int *green) {
    RECT r = {0, 0, app.width, app.height};
    HDC screen = GetDC(NULL), dc = CreateCompatibleDC(screen);
    HBITMAP picture = CreateCompatibleBitmap(screen, r.right, r.bottom);
    HGDIOBJ old = SelectObject(dc, picture);
    render_plan(dc);
    *red = *green = 0;
    for (int y = 0; y < r.bottom; y++)
        for (int x = 0; x < r.right; x++) {
            COLORREF c = GetPixel(dc, x, y);
            *red += c == 0x2040ef;
            *green += c == 0x529702;
        }
    SelectObject(dc, old);
    DeleteObject(picture);
    DeleteDC(dc);
    ReleaseDC(NULL, screen);
}
static bool renovation_printed;
static void verify_renovation_print(HENHMETAFILE sheet, int page) {
    CHECK(!page && printed_text(sheet, L"To be demolished") == renovation_printed);
}
static void print_renovation_sheet(bool expected) {
    Json *layout = layout_draft(plan()), *sheet = insert_sheet(layout, 0, NULL, false);
    setstr(sheet, "paper", "letter");
    CHECK(sheet_view(layout, sheet, LY_PLAN, floor_data(), NULL));
    int first = 0;
    renovation_printed = expected;
    print_test = (PrintTest){L"Drawings", letter_area, 0, verify_renovation_print};
    CHECK(print_pages(app.main, layout, &first, 1, false, (SheetStyle){0}));
    drop(layout);
}
static void renovation_commands(const wchar_t *dir) {
    const int renovation = command_id("tools.renovation");
    wchar_t as_built[1024], saved[1024], list[1024], bad[1024];
    swprintf(as_built, COUNT(as_built), L"%ls\\AsBuilt.house", dir);
    swprintf(saved, COUNT(saved), L"%ls\\Remodel.house", dir);
    swprintf(list, COUNT(list), L"%ls\\Work.csv", dir);
    swprintf(bad, COUNT(bad), L"%ls\\Broken.house", dir);
    command(NEW_PLAN);
    command(SELECT_TOOL);
    int red, green;
    char ids[2][128];
    for (int i = 0; i < 2; i++) {
        Json *wall = create(plan(), "walls", level_id());
        setpt(wall, "a", v(0, i * 120));
        setpt(wall, "b", v(240, i * 120));
        setnum(wall, "thickness", 6);
        setnum(wall, "height", 96);
        snprintf(ids[i], sizeof ids[i], "%s", text(wall, "id"));
    }
    changed(true);
    expect_file(true, L"house", as_built);
    command(SAVE_AS);

    // Opening and closing the window changes nothing.
    int step = app.doc.current;
    expect_step((DialogStep){340, L"Renovation Overlay", NULL, leave_renovation});
    command(renovation);
    CHECK(app.doc.current == step && !dirty(&app.doc) && !get(plan(), "renovation"));

    expect_step((DialogStep){340, NULL, NULL, start_renovation});
    expect_prompt(L"Renovation Overlay", L"Replace the existing condition", IDCANCEL);
    command(renovation);
    CHECK(app.doc.current == step + 1);
    CHECK(is(get(plan(), "renovation"), "view", "combined") && get(plan(), "renovationBase"));
    command(UNDO);
    CHECK(!get(plan(), "renovation") && !get(plan(), "renovationBase"));
    command(REDO);
    CHECK(get(plan(), "renovationBase"));

    // Shorten one wall and add another.
    setpt(renovation_wall(ids[0]), "b", v(150, 0));
    Json *added = create(plan(), "walls", level_id());
    setpt(added, "a", v(60, 0));
    setpt(added, "b", v(60, 120));
    setnum(added, "thickness", 6);
    setnum(added, "height", 96);
    changed(true);
    app.center = v(120, 60);
    renovation_colors(&red, &green);
    CHECK(red > 20 && green > 20);

    expect_step((DialogStep){340, NULL, NULL, review_renovation});
    expect_step((DialogStep){341, L"Renovation Quantities", NULL, renovation_quantities});
    expect_file(true, L"csv", list);
    expect_file(true, L"csv", list);
    command(renovation);
    CHECK(is(get(plan(), "renovation"), "view", "demolition"));
    CHECK(flag(get(plan(), "renovation"), "print") && flag(get(plan(), "renovation"), "sheets"));
    CHECK(DeleteFileW(list));
    renovation_colors(&red, &green);
    CHECK(red > 20 && !green);
    // The proposed drawing itself is untouched by the other view.
    CHECK(count(get(plan(), "walls")) == 3);
    print_renovation_sheet(true);
    command(UNDO);
    CHECK(!flag(get(plan(), "renovation"), "sheets"));
    print_renovation_sheet(false);
    command(REDO);

    expect_step((DialogStep){340, NULL, NULL, mark_renovation});
    expect_choice(L"Mark As", L"Existing to remain");
    command(renovation);
    CHECK(count(get(get(plan(), "renovation"), "items")) == 1);
    command(UNDO);
    CHECK(!get(get(plan(), "renovation"), "items"));

    expect_file(true, L"house", saved);
    command(SAVE_AS);
    CHECK(!dirty(&app.doc));
    command(NEW_PLAN);
    CHECK(!get(plan(), "renovation") && !get(plan(), "renovationBase"));
    expect_file(false, L"house", saved);
    command(OPEN_PLAN);
    CHECK(is(get(plan(), "renovation"), "view", "demolition"));
    app.center = v(120, 60);
    renovation_colors(&red, &green);
    CHECK(red > 20 && !green);

    app.center = v(9000, 9000);
    expect_step((DialogStep){340, NULL, NULL, go_to_renovation});
    command(renovation);
    CHECK(app.view == PLAN_VIEW && fabs(app.center.x - 60) < 1 && fabs(app.center.y - 60) < 1);
    CHECK(count(get(plan(), "walls")) == 3 && !dirty(&app.doc));

    // A file that cannot be read keeps what is there.
    CHECK(save_bytes(bad, "not a plan"));
    step = app.doc.current;
    expect_step((DialogStep){340, NULL, NULL, refuse_renovation_file});
    expect_file(false, L"house", bad);
    expect_prompt(L"HomeCraft", L"Could not read this plan", IDOK);
    command(renovation);
    CHECK(app.doc.current == step);

    // Undo the drawing back to the as-built file, then compare with that.
    Json *walls = get(plan(), "walls");
    setpt(renovation_wall(ids[0]), "b", v(240, 0));
    CHECK(count(walls) == 3);
    remove_at(walls, 2);
    changed(true);
    expect_step((DialogStep){340, NULL, NULL, import_renovation});
    expect_file(false, L"house", as_built);
    expect_prompt(L"Renovation Overlay", L"2 walls of the open drawing are in the same place", IDYES);
    command(renovation);
    CHECK(is(get(plan(), "renovation"), "source", "AsBuilt.house"));

    expect_step((DialogStep){340, NULL, NULL, clear_renovation});
    expect_prompt(L"Renovation Overlay", L"Clear the existing condition", IDYES);
    command(renovation);
    CHECK(!get(plan(), "renovation") && !get(plan(), "renovationBase"));
    command(UNDO);
    CHECK(get(plan(), "renovation") && get(plan(), "renovationBase"));
    CHECK(DeleteFileW(as_built) && DeleteFileW(saved) && DeleteFileW(bad));
    if (dirty(&app.doc))
        expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
