static void assembly_status(HWND h, int id0, const wchar_t *want) {
    wchar_t text[1024];
    GetDlgItemTextW(h, id0, text, COUNT(text));
    if (!wcsstr(text, want)) {
        fwprintf(stderr, L"FAILED assembly control %d '%ls', wanted '%ls'\n", id0, text, want);
        exit(1);
    }
}
static void assembly_row(HWND h, int list, int row) {
    ListView_SetItemState(GetDlgItem(h, list), row, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
}
static int assembly_foam(HWND h) {
    inspector_change(h, 0, L"Rigid foam");
    inspector_change(h, 1, L"2\"");
    inspector_change(h, 7, L"10");
    inspector_page(h, L"Note and price");
    inspector_change(h, 0, L"Tape all joints");
    inspector_change(h, 1, L"S01");
    inspector_change(h, 2, L"1.5");
    return IDOK;
}
static int assembly_new_wall(HWND h) {
    assembly_status(h, 11, L"New wall");
    check_control_text(h, 10, L"W1");
    CHECK(SetDlgItemTextW(h, 10, L""));
    dialog_press(h, IDOK);
    assembly_status(h, 22, L"Enter a mark");
    CHECK(SetDlgItemTextW(h, 10, L"W1"));
    CHECK(SetDlgItemTextW(h, 11, L"Foam wall"));
    CHECK(SetDlgItemTextW(h, 12, L"Typical"));
    dialog_press(h, 16);
    CHECK(ListView_GetItemCount(GetDlgItem(h, 15)) == 4);
    dialog_press(h, 19);
    CHECK(!IsWindowEnabled(GetDlgItem(h, 19)));
    assembly_status(h, 21, L"R-1");
    dialog_press(h, IDOK);
    return IDOK;
}
static int assembly_new_floor(HWND h) {
    check_control_text(h, 10, L"F1");
    CHECK(ListView_GetItemCount(GetDlgItem(h, 15)) == 3);
    CHECK(SetDlgItemTextW(h, 10, L"w1"));
    dialog_press(h, IDOK);
    assembly_status(h, 22, L"already used");
    CHECK(SetDlgItemTextW(h, 10, L"F1"));
    dialog_press(h, IDOK);
    return IDOK;
}
static int assembly_cancel(HWND h) {
    HWND list = GetDlgItem(h, 10);
    CHECK(!ListView_GetItemCount(list) && !IsWindowEnabled(GetDlgItem(h, 12)));
    dialog_press(h, 11);
    CHECK(ListView_GetItemCount(list) == 1);
    return IDCANCEL;
}
static int assembly_create(HWND h) {
    HWND list = GetDlgItem(h, 10);
    dialog_press(h, 11);
    dialog_press(h, 11);
    CHECK(ListView_GetItemCount(list) == 2 && ListView_GetNextItem(list, -1, LVNI_SELECTED) == 1);
    assembly_status(h, 18, L"Not used yet.");
    assembly_row(h, 10, 0);
    dialog_press(h, 21);
    assembly_status(h, 19, L"selected text");
    dialog_press(h, IDOK);
    return IDOK;
}
static int assembly_prefix(HWND h) {
    inspector_change(h, 0, L"EW");
    inspector_change(h, 1, L"5");
    return IDOK;
}
static int assembly_renumber(HWND h) {
    HWND list = GetDlgItem(h, 10);
    dialog_press(h, 13);
    CHECK(ListView_GetItemCount(list) == 3 && ListView_GetNextItem(list, -1, LVNI_SELECTED) == 1);
    dialog_press(h, 15);
    CHECK(!IsWindowEnabled(GetDlgItem(h, 15)) && IsWindowEnabled(GetDlgItem(h, 16)));
    dialog_press(h, 17);
    assembly_status(h, 19, L"Every link");
    dialog_press(h, IDOK);
    return IDOK;
}
static int assembly_delete(HWND h) {
    HWND list = GetDlgItem(h, 10);
    assembly_row(h, 10, 1);
    assembly_status(h, 18, L"wall on");
    assembly_status(h, 18, L"text with its fields");
    dialog_press(h, 14);
    CHECK(ListView_GetItemCount(list) == 3);
    dialog_press(h, 14);
    CHECK(ListView_GetItemCount(list) == 2);
    dialog_press(h, IDOK);
    return IDOK;
}
static int assembly_stale(HWND h) {
    setstr(settings(plan()), "note", "changed elsewhere");
    dialog_press(h, 14);
    dialog_press(h, IDOK);
    assembly_status(h, 19, L"The plan changed");
    return IDCANCEL;
}
static int assembly_open_schedule(HWND h) {
    dialog_press(h, 22);
    return 3;
}
static int assembly_schedule(HWND h) {
    CHECK(ListView_GetItemCount(GetDlgItem(h, 16)) == 9);
    return IDOK;
}
static int assembly_flat_layer(HWND h) {
    inspector_page(h, L"Note and price");
    inspector_choose(h, 5, L"Flat ceiling");
    return IDOK;
}
static int assembly_slope_layer(HWND h) {
    inspector_page(h, L"Note and price");
    inspector_choose(h, 5, L"Roof slope");
    return IDOK;
}
static int assembly_edit_layer(HWND h) {
    dialog_press(h, 17);
    dialog_press(h, IDOK);
    return IDOK;
}
static int assembly_new_roof(HWND h) {
    dialog_press(h, 11);
    dialog_press(h, IDOK);
    return IDOK;
}
static int assembly_edit_roof(HWND h) {
    assembly_row(h, 10, 2);
    dialog_press(h, 12);
    dialog_press(h, IDOK);
    return IDOK;
}
static Json *assembly_wall_price(Json *result) {
    Json *rows = get(result, "rows");
    EACH (rows, i)
        if (strstr(text(at(rows, i), "description"), "Rigid foam"))
            return at(rows, i);
    return NULL;
}
static void construction_commands(const wchar_t *dir) {
    int cmd = command_id("build.assemblies");
    CHECK(cmd);
    command(NEW_PLAN);
    command(SELECT_TOOL);
    room_box(0, 0, 240, 180);
    Json *note = create(plan(), "annotations", level_id());
    setstr(note, "kind", "text");
    setpt(note, "at", v(10, 120));
    setstr(note, "text", "Wall");
    changed(true);
    /* Undo writes the view settings last, so start from that field order. */
    command(UNDO);
    command(REDO);
    note = at(get(plan(), "annotations"), 0);
    char note_id[80], type_id[80];
    snprintf(note_id, sizeof note_id, "%s", id(note));
    int step = app.doc.current, types = count(get(plan(), "wallTypes"));

    /* Cancel leaves no trace, even after a finished editor. */
    uint64_t stamp = json_stamp(0, plan());
    expect_step((DialogStep){310, L"Construction Assemblies", NULL, assembly_cancel});
    expect_choice(L"New Assembly", L"New wall");
    expect_step((DialogStep){311, L"Wall Assembly", NULL, assembly_new_wall});
    expect_inspector(L"Assembly Layer", assembly_foam);
    command(cmd);
    CHECK(app.doc.current == step && stamp == json_stamp(0, plan()));
    check_ui_idle();

    /* One undo step holds both assemblies, the wall type and the text. */
    select_one(note);
    expect_step((DialogStep){310, NULL, NULL, assembly_create});
    expect_choice(L"New Assembly", L"New wall");
    expect_step((DialogStep){311, L"Wall Assembly", NULL, assembly_new_wall});
    expect_inspector(L"Assembly Layer", assembly_foam);
    expect_choice(L"New Assembly", L"New floor");
    expect_step((DialogStep){311, L"Floor Assembly", NULL, assembly_new_floor});
    expect_choice(L"Text Field", L"Mark");
    command(cmd);
    check_ui_idle();
    CHECK(app.doc.current == step + 1 && count(get(plan(), "assemblies")) == 2);
    CHECK(count(get(plan(), "wallTypes")) == types + 1);
    Json *row = at(get(plan(), "assemblies"), 0), *type = find_id(get(plan(), "wallTypes"), text(row, "typeId"));
    CHECK(is(row, "mark", "W1") && !get(row, "layers") && is(type, "name", "Foam wall"));
    CHECK(num(type, "main") == 2 && num(at(get(type, "layers"), 0), "r") == 10);
    snprintf(type_id, sizeof type_id, "%s", id(type));
    expect_note(note_id, "Wall W1", __LINE__);
    command(UNDO);
    CHECK(app.doc.current == step && !get(plan(), "assemblies"));
    CHECK(count(get(plan(), "wallTypes")) == types && stamp == json_stamp(0, plan()));
    command(REDO);
    expect_note(note_id, "Wall W1", __LINE__);

    /* The priced layer is counted once, by its own row. */
    Json *wall = at(get(plan(), "walls"), 0);
    setstr(wall, "typeId", type_id);
    unset(wall, "typeAuto");
    setnum(wall, "thickness", type_width(find_id(get(plan(), "wallTypes"), type_id)));
    changed(true);
    Json *result = estimate(plan(), NULL), *priced = assembly_wall_price(result);
    CHECK(priced && num(priced, "unitCost") == 1.5 && num(priced, "qty") > 100 && is(priced, "unit", "sf"));
    drop(result);

    /* Reordered and renumbered marks keep the text on the same assembly. */
    step = app.doc.current;
    expect_step((DialogStep){310, NULL, NULL, assembly_renumber});
    expect_inspector(L"Renumber Wall Assemblies", assembly_prefix);
    command(cmd);
    check_ui_idle();
    CHECK(app.doc.current == step + 1 && is(at(get(plan(), "assemblies"), 0), "mark", "EW5"));
    expect_note(note_id, "Wall EW6", __LINE__);
    wchar_t file[1024];
    swprintf(file, COUNT(file), L"%ls\\Assemblies.house", dir);
    expect_file(true, L"house", file);
    command(SAVE_PLAN);
    stamp = json_stamp(0, get(plan(), "assemblies"));
    command(NEW_PLAN);
    CHECK(!get(plan(), "assemblies"));
    expect_file(false, L"house", file);
    command(OPEN_PLAN);
    CHECK(stamp == json_stamp(0, get(plan(), "assemblies")));
    expect_note(note_id, "Wall EW6", __LINE__);

    /* Deleting one in use asks first and says so in the text. */
    step = app.doc.current;
    expect_step((DialogStep){310, NULL, NULL, assembly_delete});
    expect_prompt(L"Construction Assemblies", L"EW6 is in use", IDNO);
    expect_prompt(L"Construction Assemblies", L"Walls keep", IDYES);
    command(cmd);
    check_ui_idle();
    CHECK(app.doc.current == step + 1 && find_id(get(plan(), "wallTypes"), type_id));
    expect_note(note_id, "Wall [missing assembly]", __LINE__);
    expect_step((DialogStep){310, NULL, NULL, assembly_open_schedule});
    expect_step((DialogStep){210, L"Schedules", NULL, assembly_schedule});
    command(cmd);
    check_ui_idle();
    CHECK(app.doc.current == step + 1);
    expect_step((DialogStep){310, NULL, NULL, assembly_stale});
    command(cmd);
    CHECK(app.doc.current == step + 1 && count(get(plan(), "assemblies")) == 2);

    /* A roof layer can be measured flat, and only then says so. */
    expect_step((DialogStep){310, NULL, NULL, assembly_new_roof});
    expect_choice(L"New Assembly", L"New roof");
    expect_step((DialogStep){311, L"Roof Assembly", NULL, assembly_edit_layer});
    expect_inspector(L"Assembly Layer", assembly_flat_layer);
    command(cmd);
    check_ui_idle();
    row = at(get(plan(), "assemblies"), 2);
    CHECK(is(row, "kind", "roof") && is(at(get(row, "layers"), 0), "area", "flat"));
    expect_step((DialogStep){310, NULL, NULL, assembly_edit_roof});
    expect_step((DialogStep){311, L"Roof Assembly", NULL, assembly_edit_layer});
    expect_inspector(L"Assembly Layer", assembly_slope_layer);
    command(cmd);
    check_ui_idle();
    row = at(get(plan(), "assemblies"), 2);
    CHECK(!get(at(get(row, "layers"), 0), "area"));
    command(UNDO);
    row = at(get(plan(), "assemblies"), 2);
    CHECK(is(at(get(row, "layers"), 0), "area", "flat"));
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    CHECK(DeleteFileW(file));
    check_ui_idle();
}
