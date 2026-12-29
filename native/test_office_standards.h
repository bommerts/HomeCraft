/* Drives the real Office Standards windows with a library in the test folder. */
static wchar_t office_file[1024];

static int office_row(HWND list, const wchar_t *name) {
    for (int i = 0; i < ListView_GetItemCount(list); i++) {
        wchar_t cell0[256] = L"";
        ListView_GetItemText(list, i, 0, cell0, COUNT(cell0));
        if (!wcscmp(cell0, name))
            return i;
    }
    fwprintf(stderr, L"FAILED no office item '%ls'\n", name);
    exit(1);
}
static bool office_cell(HWND h, int list0, const wchar_t *name, int column, const wchar_t *expected) {
    HWND list = GetDlgItem(h, list0);
    wchar_t cell0[256] = L"";
    ListView_GetItemText(list, office_row(list, name), column, cell0, COUNT(cell0));
    return !wcscmp(cell0, expected);
}
static bool office_status(HWND h, const wchar_t *name, const wchar_t *expected) {
    return office_cell(h, 14, name, 2, expected);
}
static bool office_says(HWND h, int id0, const wchar_t *expected) {
    wchar_t buf[1024] = L"";
    GetDlgItemTextW(h, id0, buf, COUNT(buf));
    return wcsstr(buf, expected) != NULL;
}
static void office_pick(HWND h, int list0, const wchar_t *name) {
    HWND list = GetDlgItem(h, list0);
    int row = office_row(list, name);
    ListView_SetItemState(list, -1, 0, LVIS_SELECTED);
    ListView_SetItemState(list, row, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
    SendMessageW(h, WM_TIMER, 1, 0);
}
static const char *office_macro(const char *name) {
    Json *list = get(get(plan(), "settings"), "textMacros");
    for (int i = 0; i < count(list); i++)
        if (is(at(list, i), "name", name))
            return text(at(list, i), "value");
    return "";
}
static bool office_detail(void) {
    Json *list = get(plan(), "cadBlockDefs");
    for (int i = 0; i < count(list); i++)
        if (is(at(list, i), "name", "Office Sill"))
            return true;
    return false;
}
static void office_open(const wchar_t *path) {
    if (dirty(&app.doc))
        expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    expect_file(false, L"house", path);
    command(OPEN_PLAN);
}
static void office_run(int (*run)(HWND)) {
    expect_step((DialogStep){325, L"Office Standards", NULL, run});
    command(command_id("tools.officeStandards"));
}

static int office_cancel(HWND h) {
    (void)h;
    return IDCANCEL;
}
static int office_publish_first(HWND h) {
    CHECK(office_cell(h, 10, L"house_note", 3, L"Names this project"));
    dialog_press(h, 19);
    CHECK(!IsWindowEnabled(GetDlgItem(h, IDOK)) && !IsWindowEnabled(GetDlgItem(h, 14)));
    dialog_press(h, 18);
    HWND list = GetDlgItem(h, 10);
    CHECK(!ListView_GetCheckState(list, office_row(list, L"house_note")));
    CHECK(ListView_GetCheckState(list, office_row(list, L"Office Sill")));
    CHECK(SetDlgItemTextW(h, 12, L"First set"));
    dialog_press(h, IDOK);
    return IDOK;
}
static int office_new_library(HWND h) {
    CHECK(office_says(h, 13, L"No library chosen") && !IsWindowEnabled(GetDlgItem(h, 20)));
    expect_file(true, L"hcoffice", NULL);
    dialog_press(h, 31);
    CHECK(!IsWindowEnabled(GetDlgItem(h, 20)));
    expect_file(true, L"hcoffice", office_file);
    dialog_press(h, 31);
    CHECK(office_says(h, 13, L"Office.hcoffice"));
    CHECK(office_status(h, L"Office Sill", L"Not in library"));
    expect_step((DialogStep){327, L"Publish to Office Library", NULL, office_cancel});
    dialog_press(h, 20);
    CHECK(office_status(h, L"Office Sill", L"Not in library") && !get(plan(), "officeStandards"));
    expect_step((DialogStep){327, NULL, NULL, office_publish_first});
    dialog_press(h, 20);
    CHECK(office_says(h, 18, L"Published"));
    CHECK(office_status(h, L"Office Sill", L"Up to date") && office_status(h, L"sill_note", L"Up to date"));
    CHECK(office_status(h, L"house_note", L"Not in library"));
    CHECK(office_cell(h, 14, L"sill_note", 6, L"First set"));
    CHECK(SetDlgItemTextW(h, 12, L"SILL_NOTE"));
    CHECK(ListView_GetItemCount(GetDlgItem(h, 14)) == 1);
    CHECK(SetDlgItemTextW(h, 12, L""));
    return IDCANCEL;
}

static int office_apply_detail(HWND h) {
    CHECK(office_says(h, 14, L"will be added") && IsWindowEnabled(GetDlgItem(h, IDOK)));
    CHECK(!IsWindowEnabled(GetDlgItem(h, 16)) && !IsWindowEnabled(GetDlgItem(h, 17)));
    // The new detail is drawn, and there are only words where it is missing.
    CHECK(GetWindowLongW(GetDlgItem(h, 11), GWL_STYLE) & WS_VISIBLE);
    CHECK(!(GetWindowLongW(GetDlgItem(h, 23), GWL_STYLE) & WS_VISIBLE));
    CHECK(GetWindowLongW(GetDlgItem(h, 22), GWL_STYLE) & WS_VISIBLE);
    redline_picture(h, 11);
    return IDOK;
}
static int office_resolve_both(HWND h) {
    CHECK(!IsWindowEnabled(GetDlgItem(h, IDOK)) && office_says(h, 19, L"needs a choice"));
    CHECK(office_says(h, 22, L"Project words") && office_says(h, 23, L"Office words"));
    dialog_press(h, 16);
    CHECK(office_cell(h, 12, L"sill_note", 3, L"Keep project"));
    dialog_press(h, 17);
    CHECK(office_cell(h, 12, L"sill_note", 3, L"Keep both"));
    dialog_press(h, IDOK);
    return IDOK;
}
static int office_resolve_office(HWND h) {
    dialog_press(h, 15);
    dialog_press(h, IDOK);
    return IDOK;
}
static int office_resolve_project(HWND h) {
    dialog_press(h, 16);
    dialog_press(h, IDOK);
    return IDOK;
}
static int office_add_detail(HWND h) {
    CHECK(office_status(h, L"Office Sill", L"Not in project"));
    office_pick(h, 14, L"Office Sill");
    int step = app.doc.current;
    expect_step((DialogStep){326, L"Review Office Standards", NULL, office_cancel});
    dialog_press(h, IDOK);
    CHECK(app.doc.current == step && !office_detail());
    expect_step((DialogStep){326, NULL, NULL, office_apply_detail});
    dialog_press(h, IDOK);
    CHECK(app.doc.current == step + 1 && office_detail());
    CHECK(office_status(h, L"Office Sill", L"Up to date"));
    return IDCANCEL;
}
static int office_publish_template(HWND h) {
    // Check All leaves out an item that would replace unseen office work.
    dialog_press(h, 18);
    HWND list = GetDlgItem(h, 10);
    CHECK(!ListView_GetCheckState(list, office_row(list, L"sill_note")));
    dialog_press(h, 19);
    CheckDlgButton(h, 13, BST_CHECKED);
    SendMessageW(h, WM_COMMAND, 13, 0);
    CHECK(SetDlgItemTextW(h, 14, L"Office Start"));
    dialog_press(h, IDOK);
    return IDOK;
}
static int office_keep_both(HWND h) {
    CHECK(office_status(h, L"sill_note", L"Both changed"));
    expect_step((DialogStep){327, NULL, NULL, office_publish_template});
    dialog_press(h, 20);
    CHECK(office_cell(h, 14, L"Office Start", 4, L"1"));
    // The same name again is a new version, but only after asking.
    for (int answer = IDNO; answer >= IDYES; answer--) {
        expect_step((DialogStep){327, NULL, NULL, office_publish_template});
        expect_prompt(L"Office Standards", L"already has a template named Office Start", answer);
        dialog_press(h, 20);
        CHECK(office_cell(h, 14, L"Office Start", 4, L"1"));
    }
    office_pick(h, 14, L"sill_note");
    expect_step((DialogStep){326, NULL, NULL, office_resolve_both});
    dialog_press(h, IDOK);
    return IDCANCEL;
}
static int office_keep_project(HWND h) {
    office_pick(h, 14, L"sill_note");
    expect_step((DialogStep){326, NULL, NULL, office_resolve_project});
    dialog_press(h, IDOK);
    CHECK(office_status(h, L"sill_note", L"Changed in project"));
    return IDCANCEL;
}
static int office_use_office(HWND h) {
    office_pick(h, 14, L"sill_note");
    expect_step((DialogStep){326, NULL, NULL, office_resolve_office});
    dialog_press(h, IDOK);
    CHECK(office_status(h, L"sill_note", L"Up to date"));
    return IDCANCEL;
}
static int office_still_current(HWND h) {
    CHECK(office_status(h, L"sill_note", L"Up to date") && office_status(h, L"Office Sill", L"Up to date"));
    return IDCANCEL;
}
static int office_publish_second(HWND h) {
    HWND list = GetDlgItem(h, 10);
    CHECK(office_cell(h, 10, L"sill_note", 2, L"Version 2"));
    CHECK(ListView_GetCheckState(list, office_row(list, L"sill_note")));
    ListView_SetCheckState(list, office_row(list, L"head_note"), TRUE);
    CHECK(SetDlgItemTextW(h, 12, L"New wording"));
    dialog_press(h, IDOK);
    return IDOK;
}
static int office_publish_change(HWND h) {
    CHECK(office_status(h, L"sill_note", L"Changed in project"));
    office_pick(h, 14, L"sill_note");
    expect_step((DialogStep){327, NULL, NULL, office_publish_second});
    dialog_press(h, 20);
    CHECK(office_cell(h, 14, L"sill_note", 4, L"2") && office_status(h, L"sill_note", L"Up to date"));
    return IDCANCEL;
}
static int office_apply_update(HWND h) {
    CHECK(ListView_GetItemCount(GetDlgItem(h, 12)) == 1 && IsWindowEnabled(GetDlgItem(h, IDOK)));
    CHECK(office_says(h, 22, L"Office words") && office_says(h, 23, L"Better words"));
    return IDOK;
}
static int office_update_all(HWND h) {
    CHECK(office_status(h, L"sill_note", L"Update available"));
    int step = app.doc.current;
    expect_step((DialogStep){326, NULL, NULL, office_apply_update});
    dialog_press(h, 19);
    CHECK(app.doc.current == step + 1 && !IsWindowEnabled(GetDlgItem(h, 19)));
    return IDCANCEL;
}
static void office_old_version(HWND h) {
    HWND list = GetDlgItem(h, 10);
    CHECK(ListView_GetItemCount(list) == 2 && !IsWindowEnabled(GetDlgItem(h, 15)));
    CHECK(office_says(h, 23, L"Better words"));
    ListView_SetItemState(list, 1, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
    CHECK(office_says(h, 23, L"Office words") && IsWindowEnabled(GetDlgItem(h, 15)));
}
static int office_use_old(HWND h) {
    office_old_version(h);
    dialog_press(h, IDOK);
    return IDOK;
}
static int office_restore_old(HWND h) {
    office_old_version(h);
    dialog_press(h, 15);
    return 3;
}
static int office_history(HWND h) {
    office_pick(h, 14, L"sill_note");
    expect_step((DialogStep){328, L"Version History", NULL, office_use_old});
    dialog_press(h, 21);
    CHECK(!strcmp(office_macro("sill_note"), "Office words"));
    CHECK(office_status(h, L"sill_note", L"Update available"));
    office_pick(h, 14, L"sill_note");
    expect_step((DialogStep){328, NULL, NULL, office_restore_old});
    dialog_press(h, 21);
    CHECK(office_cell(h, 14, L"sill_note", 4, L"3"));
    CHECK(office_cell(h, 14, L"sill_note", 6, L"Restored version 1"));
    return IDCANCEL;
}
static int office_import_review(HWND h) {
    CHECK(ListView_GetItemCount(GetDlgItem(h, 12)) == 1 && !IsWindowEnabled(GetDlgItem(h, IDOK)));
    dialog_press(h, 15);
    dialog_press(h, IDOK);
    return IDOK;
}
static wchar_t office_export[1024];
static int office_import(HWND h) {
    expect_file(false, L"json", office_export);
    expect_step((DialogStep){326, L"Review Imported Macros", NULL, office_import_review});
    dialog_press(h, 23);
    CHECK(office_says(h, 18, L"Read 3 macros: 1 new, 1 already there, 1 different."));
    CHECK(office_status(h, L"jamb_note", L"Not in project"));
    CHECK(office_cell(h, 14, L"sill_note", 4, L"4"));
    // Remove asks first.
    office_pick(h, 14, L"jamb_note");
    expect_prompt(L"Office Standards", L"Remove 1 item", IDNO);
    dialog_press(h, 22);
    CHECK(office_status(h, L"jamb_note", L"Not in project"));
    expect_prompt(L"Office Standards", L"Remove 1 item", IDYES);
    dialog_press(h, 22);
    CHECK(SetDlgItemTextW(h, 12, L"jamb_note"));
    CHECK(!ListView_GetItemCount(GetDlgItem(h, 14)) && !IsWindowEnabled(GetDlgItem(h, 21)));
    return IDCANCEL;
}
static int office_recovered(HWND h) {
    CHECK(office_status(h, L"Office Sill", L"Up to date"));
    CHECK(DeleteFileW(office_file));
    dialog_press(h, 24);
    CHECK(!ListView_GetItemCount(GetDlgItem(h, 14)) && !IsWindowEnabled(GetDlgItem(h, 20)));
    wchar_t line[256];
    CHECK(GetDlgItemTextW(h, 18, line, COUNT(line)) > 0);
    return IDCANCEL;
}

static void office_standards_commands(const wchar_t *dir) {
    wchar_t a[1024], b[1024], saved[1024], extra[1100];
    swprintf(office_file, COUNT(office_file), L"%ls\\Office.hcoffice", dir);
    swprintf(office_export, COUNT(office_export), L"%ls\\Macros.json", dir);
    swprintf(a, COUNT(a), L"%ls\\Office A.house", dir);
    swprintf(b, COUNT(b), L"%ls\\Office B.house", dir);
    swprintf(saved, COUNT(saved), L"%ls\\Office Saved.house", dir);
    CHECK(save_bytes(a, "{\"version\":2,\"units\":\"imperial\",\"walls\":[],"
                        "\"levels\":[{\"id\":\"L1\",\"name\":\"Floor 1\",\"height\":109,\"kind\":\"floor\"}],"
                        "\"settings\":{\"textMacros\":[{\"name\":\"sill_note\",\"value\":\"Office words\"},"
                        "{\"name\":\"house_note\",\"value\":\"Only for Sample House\"}]},"
                        "\"cadBlockDefs\":[{\"id\":\"d1\",\"name\":\"Office Sill\",\"detail\":true,\"shapes\":["
                        "{\"kind\":\"line\",\"pts\":[{\"x\":0,\"y\":0},{\"x\":12,\"y\":3}]}]}],"
                        "\"layout\":{\"sheets\":[],\"titleBlock\":{\"project\":\"Sample House\"}}}"));
    CHECK(save_bytes(b, "{\"version\":2,\"units\":\"imperial\",\"walls\":[],"
                        "\"levels\":[{\"id\":\"L9\",\"name\":\"Main\",\"height\":109,\"kind\":\"floor\"}],"
                        "\"settings\":{\"textMacros\":[{\"name\":\"sill_note\",\"value\":\"Project words\"}]}}"));
    CHECK(save_bytes(office_export, "{\"Macros\":["
                                    "{\"Name\":\"sill_note\",\"Value\":\"Imported words\",\"ShouldEval\":false},"
                                    "{\"Name\":\"head_note\",\"Value\":\"Head words\",\"ShouldEval\":false},"
                                    "{\"Name\":\"jamb_note\",\"Value\":\"Jamb words\",\"ShouldEval\":false}]}"));
    // Publish from one project, and keep its links in the saved file.
    office_open(a);
    office_run(office_new_library);
    CHECK(get(plan(), "officeStandards"));
    expect_file(true, L"house", saved);
    command(SAVE_AS);

    // Bring items into a second project.
    office_open(b);
    office_run(office_add_detail);
    command(UNDO);
    CHECK(!office_detail() && !get(plan(), "officeStandards"));
    command(REDO);
    CHECK(office_detail());
    office_run(office_keep_both);
    CHECK(!strcmp(office_macro("sill_note"), "Project words") && !strcmp(office_macro("sill_note_2"), "Office words"));
    command(UNDO);
    CHECK(!*office_macro("sill_note_2"));
    office_run(office_keep_project);
    CHECK(!strcmp(office_macro("sill_note"), "Project words"));
    command(UNDO);
    office_run(office_use_office);
    CHECK(!strcmp(office_macro("sill_note"), "Office words"));
    expect_file(true, L"house", b);
    command(SAVE_AS);
    office_open(b);
    office_run(office_still_current);
    CHECK(!dirty(&app.doc));

    // A newer version from the second project reaches the first one.
    Json *macros = get(get(plan(), "settings"), "textMacros");
    setstr(at(macros, 0), "value", "Better words");
    Json *head = push(macros, node(OBJECT));
    setstr(head, "name", "head_note");
    setstr(head, "value", "Head words");
    changed(true);
    office_run(office_publish_change);
    office_open(saved);
    office_run(office_update_all);
    CHECK(!strcmp(office_macro("sill_note"), "Better words"));
    command(UNDO);
    CHECK(!strcmp(office_macro("sill_note"), "Office words"));
    command(REDO);
    office_run(office_history);
    office_open(b);
    office_run(office_import);

    // A damaged library comes back from its copy, and a missing one is safe.
    CHECK(save_bytes(office_file, "{\"format\":"));
    expect_prompt(L"Office Standards", L"library is damaged", IDYES);
    office_run(office_recovered);

    const wchar_t *endings[] = {L".bak", L".damaged1"};
    for (int i = 0; i < COUNT(endings); i++) {
        swprintf(extra, COUNT(extra), L"%ls%ls", office_file, endings[i]);
        DeleteFileW(extra);
    }
    // Earlier tests may leave a template to publish, or turn on backups.
    // The end of the run checks that the test folder is empty.
    wchar_t folder[1024], copy[1024];
    DeleteFileW(app.templates_path);
    CHECK(archive_paths(b, NULL, folder, copy));
    swprintf(extra, COUNT(extra), L"%ls\\Office B.house", folder);
    DeleteFileW(extra);
    swprintf(extra, COUNT(extra), L"%ls\\archives.json", archive_root());
    DeleteFileW(extra);
    RemoveDirectoryW(folder);
    RemoveDirectoryW(archive_root());
    CHECK(DeleteFileW(a) && DeleteFileW(b) && DeleteFileW(saved) && DeleteFileW(office_export));
    if (dirty(&app.doc))
        expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
