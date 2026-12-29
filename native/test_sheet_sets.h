static int set_pages(void) {
    return count(get(get(plan(), "layout"), "sheets"));
}

/* Open tabs are saved in the plan as well, but are not part of its history. */
static unsigned long long set_stamp(void) {
    unsigned long long stamp = json_stamp(1, get(plan(), "layerSets"));
    stamp = json_stamp(stamp, get(plan(), "walls"));
    Json *layout = get(plan(), "layout");
    return layout ? json_stamp(stamp, layout) : stamp;
}

/* The first generated page of this kind, or null. */
static Json *set_page(const char *role) {
    Json *sheets = get(get(plan(), "layout"), "sheets");
    for (int i = 0; i < count(sheets); i++) {
        Json *mark = get(at(sheets, i), "set");
        if (mark && !strcmp(text(mark, "role"), role))
            return at(sheets, i);
    }
    return NULL;
}

static int set_row(HWND h, const wchar_t *title) {
    HWND list = GetDlgItem(h, 19);
    for (int i = 0; i < ListView_GetItemCount(list); i++) {
        wchar_t label[200];
        ListView_GetItemText(list, i, 2, label, COUNT(label));
        if (wcsstr(label, title))
            return i;
    }
    return -1;
}

static void set_select(HWND h, int row) {
    HWND list = GetDlgItem(h, 19);
    CHECK(row >= 0);
    ListView_SetItemState(list, row, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
}

static int set_cancel(HWND h) {
    HWND list = GetDlgItem(h, 19);
    CHECK(ListView_GetItemCount(list) > 3 && IsWindowEnabled(GetDlgItem(h, IDOK)));
    ListView_SetCheckState(list, set_row(h, L"Exterior Elevations"), FALSE);
    return 0;
}

static int set_name_fields(HWND h) {
    inspector_change(h, 0, L"Main Plan");
    return IDOK;
}

static int set_template_name(HWND h) {
    inspector_change(h, 0, L"Half size");
    return IDOK;
}

static int set_include(HWND h) {
    (void)h;
    return 0;
}

static int set_apply(HWND h) {
    HWND list = GetDlgItem(h, 19);
    combo_select(h, 13, 3);
    int rows = ListView_GetItemCount(list);
    CHECK(rows > 3);
    int floor = set_row(h, L"Floor Plan");
    set_select(h, floor);
    expect_inspector(L"Rename Page", set_name_fields);
    dialog_press(h, 22);
    CHECK(set_row(h, L"Main Plan") == floor);
    dialog_press(h, 21);
    CHECK(set_row(h, L"Main Plan") == floor + 1);
    dialog_press(h, 20);
    CHECK(set_row(h, L"Main Plan") == floor && ListView_GetItemCount(list) == rows);
    ListView_SetCheckState(list, set_row(h, L"Building Sections"), FALSE);
    expect_inspector(L"Include in Sheet Set", set_include);
    dialog_press(h, 18);
    expect_inspector(L"Save Sheet Set Template", set_template_name);
    dialog_press(h, 11);
    CHECK(IsWindowEnabled(GetDlgItem(h, 12)));
    return IDOK;
}

static int set_unchanged(HWND h) {
    HWND list = GetDlgItem(h, 19);
    CHECK(!IsWindowEnabled(GetDlgItem(h, IDOK)));
    int section = set_row(h, L"Building Sections");
    CHECK(section >= 0 && !ListView_GetCheckState(list, section));
    /* A page that is up to date cannot be checked. */
    int floor = set_row(h, L"Main Plan");
    ListView_SetCheckState(list, floor, TRUE);
    CHECK(!ListView_GetCheckState(list, floor));
    return 0;
}

static int set_regenerate(HWND h) {
    HWND list = GetDlgItem(h, 19);
    wchar_t label[200];
    ListView_GetItemText(list, set_row(h, L"Main Plan"), 0, label, COUNT(label));
    CHECK(!wcsncmp(label, L"Update", 6));
    CHECK(IsWindowEnabled(GetDlgItem(h, IDOK)));
    combo_select(h, 10, 2);
    expect_prompt(L"Generate Sheet Set", L"Delete the template", IDYES);
    dialog_press(h, 12);
    CHECK(!IsWindowEnabled(GetDlgItem(h, 12)));
    return IDOK;
}

static int set_details(HWND h) {
    CHECK(set_row(h, L"Details") > 0);
    return IDOK;
}

static int set_empty(HWND h) {
    CHECK(!IsWindowEnabled(GetDlgItem(h, IDOK)));
    return 0;
}

static void sheet_sets_commands(const wchar_t *dir) {
    int generate = command_id("layout.generateSet");
    wchar_t saved[1100], templates[1100];
    swprintf(saved, COUNT(saved), L"%ls\\Sheet set.house", dir);
    swprintf(templates, COUNT(templates), L"%ls\\HomeCraft-sheet-sets.json", dir);
    command(NEW_PLAN);
    command(SELECT_TOOL);
    expect_step((DialogStep){330, L"Generate Sheet Set", NULL, set_empty});
    command(generate);
    check_ui_idle();

    room_box(0, 0, 480, 360);
    CHECK(commit(&app.doc));
    unsigned long long before = set_stamp();
    int step = app.doc.current;
    expect_step((DialogStep){330, L"Generate Sheet Set", NULL, set_cancel});
    command(generate);
    CHECK(!step_count && app.doc.current == step && set_stamp() == before);

    expect_step((DialogStep){330, L"Generate Sheet Set", NULL, set_apply});
    command(generate);
    CHECK(!step_count && app.doc.current == step + 1);
    CHECK(GetFileAttributesW(templates) != INVALID_FILE_ATTRIBUTES);
    int pages = set_pages();
    CHECK(pages >= 3 && set_page("cover") && set_page("elevation") && !set_page("section"));
    CHECK(!strcmp(text(at(get(get(plan(), "layout"), "sheets"), 0), "paper"), "arch-c"));
    unsigned long long made = set_stamp();
    command(UNDO);
    CHECK(app.doc.current == step && set_stamp() == before);
    command(REDO);
    CHECK(set_stamp() == made && set_pages() == pages);

    /* Nothing changes when the plan has not changed, also after a reload. */
    expect_step((DialogStep){330, L"Generate Sheet Set", NULL, set_unchanged});
    command(generate);
    CHECK(!step_count && set_stamp() == made);
    expect_file(true, L"house", saved);
    command(SAVE_AS);
    expect_file(false, L"house", saved);
    command(OPEN_PLAN);
    CHECK(set_pages() == pages && set_page("cover"));
    expect_step((DialogStep){330, L"Generate Sheet Set", NULL, set_unchanged});
    command(generate);
    CHECK(!step_count);

    /* An edited page is kept when the plan grows. */
    Json *sheet = set_page("elevation");
    setstr(sheet, "name", "My elevations");
    Json *item = at(get(sheet, "items"), 0);
    setnum(item, "x", num(item, "x") + 0.25);
    double x = num(item, "x");
    char floor[80];
    CHECK(set_page("cover"));
    snprintf(floor, sizeof floor, "%s", text(at(get(sheet, "items"), 0), "id"));
    room_box(600, 0, 400, 300);
    CHECK(commit(&app.doc));
    step = app.doc.current;
    expect_step((DialogStep){330, L"Generate Sheet Set", NULL, set_regenerate});
    /* The floor plan was only renamed, so its drawing follows the plan. */
    command(generate);
    CHECK(!step_count && app.doc.current == step + 1 && set_pages() == pages);
    sheet = set_page("elevation");
    CHECK(sheet && !strcmp(text(sheet, "name"), "My elevations"));
    item = at(get(sheet, "items"), 0);
    CHECK(!strcmp(text(item, "id"), floor) && num(item, "x") == x);
    command(UNDO);
    CHECK(app.doc.current == step);
    check_ui_idle();
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    CHECK(DeleteFileW(saved) && DeleteFileW(templates));

    /* Many details are split over pages, each with its own number. */
    room_box(0, 0, 480, 360);
    CHECK(commit(&app.doc));
    expect_choice(L"CAD Detail Management", L"Load construction");
    expect_choice(L"Construction Detail Examples", L"All example");
    expect_choice(L"CAD Detail Management", NULL);
    command(command_id("cad.detailManagement"));
    int defs = count(get(plan(), "cadBlockDefs"));
    expect_step((DialogStep){330, L"Generate Sheet Set", NULL, set_details});
    command(generate);
    CHECK(!step_count);
    Json *sheets = get(get(plan(), "layout"), "sheets");
    int details = 0;
    for (int i = 0; i < count(sheets); i++) {
        Json *items = get(at(sheets, i), "items");
        for (int k = 0; k < count(items); k++) {
            if (!*text(at(items, k), "detailId"))
                continue;
            CHECK(atoi(text(at(items, k), "detailNumber")) == ++details);
            CHECK(sheet_plan_extent(at(items, k)).valid);
        }
    }
    CHECK(details == defs && defs > 50);
    command(UNDO);
    CHECK(count(get(plan(), "cadBlockDefs")) == defs);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
