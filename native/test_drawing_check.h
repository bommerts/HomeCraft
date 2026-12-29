static HWND issue_list(HWND h) {
    return GetDlgItem(h, 14);
}
static int issue_row(HWND h, const wchar_t *title) {
    wchar_t cell[256];
    HWND list = issue_list(h);
    for (int i = 0; i < ListView_GetItemCount(list); i++) {
        ListView_GetItemText(list, i, 2, cell, COUNT(cell));
        if (wcsstr(cell, title))
            return i;
    }
    return -1;
}
static void pick_issue(HWND h, const wchar_t *title) {
    int row = issue_row(h, title);
    CHECK(row >= 0);
    ListView_SetItemState(issue_list(h), row, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
}
static void issue_filter(HWND h, int combo, const wchar_t *name) {
    HWND box = GetDlgItem(h, combo);
    int n = ComboBox_FindStringExact(box, -1, name);
    CHECK(n >= 0 && ComboBox_SetCurSel(box, n) == n);
    SendMessageW(h, WM_COMMAND, MAKEWPARAM(combo, CBN_SELCHANGE), (LPARAM)box);
}
static bool issue_text(HWND h, int control, const wchar_t *want) {
    wchar_t words[1024];
    GetDlgItemTextW(h, control, words, COUNT(words));
    return wcsstr(words, want) != NULL;
}
static bool copied_issues(const char *text) {
    return strstr(text, "Severity\tCategory") && strstr(text, "%nobody%");
}
static int look_and_close(HWND h) {
    CHECK(issue_row(h, L"%nobody%") >= 0 && issue_row(h, L"%nothing%") >= 0);
    CHECK(issue_text(h, 17, L"problem"));
    return IDCANCEL;
}
static int list_issues(HWND h) {
    int all = ListView_GetItemCount(issue_list(h));
    issue_filter(h, 10, L"Problems");
    int problems = ListView_GetItemCount(issue_list(h));
    issue_filter(h, 10, L"To review");
    CHECK(problems > 0 && problems + ListView_GetItemCount(issue_list(h)) == all);
    issue_filter(h, 10, L"All issues");
    issue_filter(h, 11, L"Redlines");
    CHECK(!ListView_GetItemCount(issue_list(h)) && !IsWindowEnabled(GetDlgItem(h, IDOK)));
    CHECK(!IsWindowEnabled(GetDlgItem(h, 21)) && !IsWindowEnabled(GetDlgItem(h, 25)));
    issue_filter(h, 11, L"Macros");
    CHECK(ListView_GetItemCount(issue_list(h)) == 2);
    pick_issue(h, L"%nobody%");
    CHECK(issue_text(h, 16, L"no macro with this name"));
    verify_copy = copied_issues;
    dialog_press(h, 22);
    CHECK(issue_text(h, 18, L"Copied."));
    dialog_press(h, 25);
    CHECK(issue_text(h, 18, L"Exported 2 listed issues."));
    dialog_press(h, 26);

    // Each choice is its own undo step.
    dialog_press(h, 21);
    CHECK(issue_row(h, L"%nobody%") < 0 && issue_text(h, 17, L"1 ignored"));
    dialog_press(h, 20);
    CHECK(issue_row(h, L"%nobody%") < 0 && issue_text(h, 18, L"Checked again."));
    CheckDlgButton(h, 12, BST_CHECKED);
    dialog_press(h, 12);
    pick_issue(h, L"%nobody%");
    dialog_press(h, 21);
    CHECK(!get(plan(), "ignoredChecks") && issue_text(h, 18, L"Restored."));
    dialog_press(h, 21);
    CheckDlgButton(h, 12, BST_UNCHECKED);
    dialog_press(h, 12);
    CHECK(ListView_GetItemCount(issue_list(h)) == 1);
    issue_filter(h, 11, L"All categories");
    return IDCANCEL;
}
static int ignored_issue_stays(HWND h) {
    CHECK(issue_row(h, L"%nobody%") < 0 && issue_row(h, L"%nothing%") >= 0 && issue_text(h, 17, L"1 ignored"));
    return IDCANCEL;
}
static int go_to_note(HWND h) {
    pick_issue(h, L"%nobody%");
    dialog_press(h, IDOK);
    return IDOK;
}
static int go_to_sheet_text(HWND h) {
    pick_issue(h, L"%nothing%");
    dialog_press(h, IDOK);
    return IDOK;
}
static int go_to_walls(HWND h) {
    pick_issue(h, L"exterior walls without dimensions");
    dialog_press(h, IDOK);
    return IDOK;
}
static int check_before_pdf(HWND h) {
    inspector_page(h, L"Output");
    inspector_check(h, 4, true);
    return IDOK;
}
static int skip_check_before_pdf(HWND h) {
    inspector_page(h, L"Output");
    CHECK(IsDlgButtonChecked(h, 304) == BST_CHECKED);
    inspector_check(h, 4, false);
    return IDOK;
}
static bool file_exists_now(const wchar_t *path) {
    return GetFileAttributesW(path) != INVALID_FILE_ATTRIBUTES;
}
/* Go To for issues that do not lead to a floor plan object. */
static const wchar_t *wanted_issue, *wanted_place;
static int go_to_wanted(HWND h) {
    HWND list = issue_list(h);
    wchar_t title[256], place[256];
    for (int i = 0; i < ListView_GetItemCount(list); i++) {
        ListView_GetItemText(list, i, 2, title, COUNT(title));
        ListView_GetItemText(list, i, 3, place, COUNT(place));
        if (!wcsstr(title, wanted_issue) || !wcsstr(place, wanted_place))
            continue;
        ListView_SetItemState(list, i, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
        dialog_press(h, IDOK);
        return IDOK;
    }
    fwprintf(stderr, L"FAILED no issue '%ls' at '%ls'\n", wanted_issue, wanted_place);
    exit(1);
}
static void go_to_issue(const wchar_t *title, const wchar_t *place) {
    wanted_issue = title;
    wanted_place = place;
    expect_step((DialogStep){300, L"Drawing Inspector", NULL, go_to_wanted});
}
static int close_opened(HWND h) {
    CHECK(IsWindow(h));
    return IDCANCEL;
}
static void drawing_check_places(void) {
    const int inspector = command_id("tools.drawingInspector");
    command(NEW_PLAN);
    command(SELECT_TOOL);
    room_box(0, 0, 240, 180);
    static const char details[] = "[{\"id\":\"placed\",\"name\":\"Eave\",\"shapes\":[],\"texts\":[{\"id\":\"t1\","
        "\"kind\":\"text\",\"text\":\"%lostone%\",\"at\":{\"x\":0,\"y\":0},\"size\":6}]},"
        "{\"id\":\"sheeted\",\"name\":\"Footing\",\"shapes\":[],\"texts\":[{\"id\":\"t2\","
        "\"kind\":\"text\",\"text\":\"%losttwo%\",\"at\":{\"x\":0,\"y\":0},\"size\":6}]}]";
    static const char marks[] = "{\"files\":[{\"id\":\"f1\",\"name\":\"Linked.pdf\",\"pages\":[{\"w\":792,\"h\":612}],\"marks\":["
        "{\"id\":\"m1\",\"no\":1,\"page\":0,\"kind\":\"ink\",\"area\":[80,80,120,90]}]},"
        "{\"id\":\"f2\",\"name\":\"Loose.pdf\",\"pages\":[{\"w\":792,\"h\":612}],\"marks\":["
        "{\"id\":\"m2\",\"no\":1,\"page\":0,\"kind\":\"ink\",\"area\":[80,80,120,90]}]}]}";
    static const char lost[] = "[{\"id\":\"as1\",\"kind\":\"wall\",\"mark\":\"W1\",\"typeId\":\"deleted\"}]";
    static const char rows[] = "[{\"id\":\"r1\",\"importFile\":\"bid\",\"description\":\"Zzyzx part\",\"unit\":\"ea\",\"qty\":2}]";
    put(plan(), "cadBlockDefs", parse(details, strlen(details)));
    put(plan(), "redlines", parse(marks, strlen(marks)));
    put(plan(), "assemblies", parse(lost, strlen(lost)));
    put(plan(), "materialsListRows", parse(rows, strlen(rows)));
    Json *block = create(plan(), "cadBlocks", level_id());
    setstr(block, "def", "placed");
    setpt(block, "at", v(60, 60));
    setnum(block, "x", 60);
    setnum(block, "y", 60);
    char block_id[128], camera_id[128], item_id[128];
    snprintf(block_id, sizeof block_id, "%s", id(block));
    Json *link = put(at(get(at(get(get(plan(), "redlines"), "files"), 0), "pages"), 0), "link", node(OBJECT));
    setstr(link, "floor", level_id());
    setnum(link, "scale", 1);
    link = put(at(get(at(get(get(plan(), "redlines"), "files"), 1), "pages"), 0), "link", node(OBJECT));
    setstr(link, "sheet", "deleted");
    Json *types = get(plan(), "wallTypes"), *twin = copy(at(types, 0));
    CHECK(twin && count(get(twin, "layers")));
    setstr(twin, "id", "twin-type");
    setnum(at(get(twin, "layers"), 0), "thickness", 3.375);
    push(types, twin);
    Json *camera = new_camera(plan(), floor_data(), CAM_SECTION, v(0, 70), v(240, 70), NULL, 1.5);
    CHECK(camera);
    snprintf(camera_id, sizeof camera_id, "%s", id(camera));
    CHECK(section_note(camera, TEXT_TOOL, v(10, 20), v(10, 20), "%lostthree%"));
    Json *layout = layout_draft(plan()), *sheet = insert_sheet(layout, 0, NULL, false);
    Json *frame = sheet_view(layout, sheet, LY_PLAN, floor_data(), NULL);
    CHECK(frame);
    setstr(frame, "detailId", "sheeted");
    snprintf(item_id, sizeof item_id, "%s", id(frame));
    put(plan(), "layout", layout);
    changed(true);
    const int step = app.doc.current;

    go_to_issue(L"%lostone%", L"Eave");
    command(inspector);
    CHECK(app.view == PLAN_VIEW && app.sel && is(app.sel, "id", block_id));
    go_to_issue(L"%losttwo%", L"Footing");
    command(inspector);
    HWND sheets = workspace_find(SHEETS);
    CHECK(sheets && workspace_active() == sheets);
    CHECK(SendDlgItemMessageW(sheets, 11, LB_GETSELCOUNT, 0, 0) == 1);
    command(VIEW_CLOSE);
    go_to_issue(L"%lostthree%", L"section note");
    command(inspector);
    CHECK(app.view != PLAN_VIEW && current_camera() && is(current_camera(), "id", camera_id));
    go_to_issue(L"redline not finished", L"Linked.pdf");
    command(inspector);
    CHECK(app.view == PLAN_VIEW && fabs(app.center.x - 100) < 1);
    // The sheet this page was linked to is gone, so the list opens instead.
    go_to_issue(L"redline not finished", L"Loose.pdf");
    expect_step((DialogStep){247, L"Redline Manager", NULL, close_opened});
    command(inspector);
    go_to_issue(L"Two wall types share a name", L"Wall type");
    expect_step((DialogStep){223, L"Wall Types", NULL, close_opened});
    command(inspector);
    go_to_issue(L"lost its wall type", L"W1");
    expect_step((DialogStep){310, L"Construction Assemblies", NULL, close_opened});
    command(inspector);
    go_to_issue(L"without a price", L"Cost estimate");
    command(inspector);
    CHECK(workspace_find(ESTIMATE) && workspace_active() == workspace_find(ESTIMATE));
    command(VIEW_CLOSE);
    CHECK(app.doc.current == step);
    check_ui_idle();
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
}
static void drawing_check_commands(const wchar_t *dir) {
    const int inspector = command_id("tools.drawingInspector");
    command(NEW_PLAN);
    command(SELECT_TOOL);
    V pts[] = {{0, 0}, {240, 0}, {240, 180}, {0, 180}};
    for (int i = 0; i < 4; i++)
        CHECK(wall_add(plan(), level_id(), pts[i], pts[(i + 1) % 4], 6, "wall"));
    Json *note = create(plan(), "annotations", level_id());
    setstr(note, "kind", "text");
    setstr(note, "text", "Built by %nobody%");
    setpt(note, "at", v(60, 60));
    setnum(note, "size", 6);
    Json *dim = create(plan(), "dimensions", level_id());
    setstr(dim, "kind", "aligned");
    setpt(dim, "a", v(10, 40));
    setpt(dim, "b", v(60, 40));
    char note_id[128];
    snprintf(note_id, sizeof note_id, "%s", id(note));
    Json *layout = layout_draft(plan()), *sheet = insert_sheet(layout, 0, NULL, false);
    Json *frame = sheet_view(layout, sheet, LY_PLAN, floor_data(), NULL);
    CHECK(frame);
    Json *words = sheet_view(layout, sheet, LY_TEXT, NULL, NULL);
    CHECK(words);
    setstr(words, "text", "See %nothing%");
    put(plan(), "layout", layout);
    changed(true);
    int start = app.doc.current;
    wchar_t csv[1024], pdf[1024], house[1024];
    swprintf(csv, COUNT(csv), L"%ls\\Issues.csv", dir);
    swprintf(pdf, COUNT(pdf), L"%ls\\Checked.pdf", dir);
    swprintf(house, COUNT(house), L"%ls\\Checked.house", dir);

    // Looking changes nothing.
    expect_step((DialogStep){300, L"Drawing Inspector", NULL, look_and_close});
    command(inspector);
    CHECK(app.doc.current == start && !get(plan(), "ignoredChecks"));

    expect_file(true, L"csv", csv);
    print_test = (PrintTest){L"Drawing Check", letter_area};
    expect_step((DialogStep){300, NULL, NULL, list_issues});
    command(inspector);
    CHECK(print_test.pages >= 1 && file_exists_now(csv) && DeleteFileW(csv));
    CHECK(count(get(plan(), "ignoredChecks")) == 1 && app.doc.current == start + 3);
    command(UNDO);
    CHECK(!get(plan(), "ignoredChecks"));
    command(UNDO);
    CHECK(count(get(plan(), "ignoredChecks")) == 1);
    command(UNDO);
    CHECK(!get(plan(), "ignoredChecks") && app.doc.current == start);
    command(REDO);
    CHECK(count(get(plan(), "ignoredChecks")) == 1);

    // The choice is saved with the plan and follows the note.
    expect_file(true, L"house", house);
    command(SAVE_AS);
    command(NEW_PLAN);
    CHECK(!get(plan(), "ignoredChecks"));
    expect_file(false, L"house", house);
    command(OPEN_PLAN);
    CHECK(count(get(plan(), "ignoredChecks")) == 1);
    setpt(find_id(get(plan(), "annotations"), note_id), "at", v(90, 70));
    changed(true);
    expect_step((DialogStep){300, NULL, NULL, ignored_issue_stays});
    command(inspector);
    unset(plan(), "ignoredChecks");
    changed(true);

    expect_step((DialogStep){300, NULL, NULL, go_to_note});
    command(inspector);
    CHECK(app.view == PLAN_VIEW && app.sel && is(app.sel, "id", note_id));
    expect_step((DialogStep){300, NULL, NULL, go_to_walls});
    command(inspector);
    CHECK(app.view == PLAN_VIEW && selected(at(get(plan(), "walls"), 0)));
    expect_step((DialogStep){300, NULL, NULL, go_to_sheet_text});
    command(inspector);
    HWND sheets = workspace_find(SHEETS);
    CHECK(sheets && workspace_active() == sheets);
    CHECK(SendDlgItemMessageW(sheets, 11, LB_GETSELCOUNT, 0, 0) == 1);
    command(VIEW_CLOSE);

    // The check before output is off until it is asked for.
    const int export = command_id("layout.exportSheetPdf");
    MSG open;
    expect_inspector(L"Export Layout as PDF", check_before_pdf);
    expect_prompt(L"Drawing Inspector", L"Continue anyway?", IDNO);
    command(export);
    CHECK(!file_exists_now(pdf));
    CHECK(PeekMessageW(&open, app.main, WM_COMMAND, WM_COMMAND, PM_REMOVE) && LOWORD(open.wParam) == inspector);
    expect_inspector(L"Export Layout as PDF", check_before_pdf);
    expect_prompt(L"Drawing Inspector", L"Continue anyway?", IDYES);
    expect_file(true, L"pdf", pdf);
    command(export);
    CHECK(file_exists_now(pdf) && DeleteFileW(pdf));
    expect_inspector(L"Export Layout as PDF", skip_check_before_pdf);
    expect_file(true, L"pdf", pdf);
    command(export);
    CHECK(file_exists_now(pdf) && DeleteFileW(pdf) && DeleteFileW(house));
    if (dirty(&app.doc))
        expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    drawing_check_places();
    check_ui_idle();
}
