// Markups in the Redline Manager are grouped into tasks.
static bool task_pdf(const wchar_t *path, bool newer) {
    static const struct { const char *name, *author; int x, y; } inks[] = {
        {"a", "Ann", 80, 500}, {"b", "Ann", 90, 495}, {"c", "Ann", 95, 505},
        {"d", "Ann", 600, 100}, {"e", "Bob", 400, 300}, {"f", "Bob", 700, 500},
    };
    char pdf[4096];
    int count = newer ? 6 : 5, n = snprintf(pdf, sizeof pdf, "%%PDF-1.4\n"
        "1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n"
        "2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1/MediaBox[0 0 792 612]>>endobj\n"
        "3 0 obj<</Type/Page/Parent 2 0 R/Annots[4 0 R 5 0 R 6 0 R 7 0 R 8 0 R%s]>>endobj\n",
        newer ? " 9 0 R" : "");
    for (int i = 0; i < count; i++)
        n += snprintf(pdf + n, sizeof pdf - (size_t)n,
            "%d 0 obj<</Subtype/Ink/NM(%s)/T(%s)/C[1 0 0]/BS<</W 3>>/InkList[[%d %d %d %d]]"
            "/Rect[0 0 9 9]>>endobj\n", i + 4, inks[i].name, inks[i].author,
            inks[i].x, inks[i].y, inks[i].x + 30, inks[i].y + 10);
    snprintf(pdf + n, sizeof pdf - (size_t)n, "trailer<</Root 1 0 R>>\n%%%%EOF\n");
    return save_bytes(path, pdf);
}
static int task_count(HWND h) {
    return ListView_GetItemCount(GetDlgItem(h, 14));
}
static void task_cell(HWND h, int row, int column, const wchar_t *expected) {
    wchar_t words[300] = L"";
    ListView_GetItemText(GetDlgItem(h, 14), row, column, words, COUNT(words));
    if (!wcsstr(words, expected))
        fwprintf(stderr, L"Row %d column %d is '%ls', not '%ls'\n", row, column, words, expected);
    CHECK(wcsstr(words, expected));
}
static void task_filter(HWND h, int id0, int index) {
    CHECK(ComboBox_SetCurSel(GetDlgItem(h, id0), index) == index);
    SendMessageW(h, WM_COMMAND, MAKEWPARAM(id0, CBN_SELCHANGE), (LPARAM)GetDlgItem(h, id0));
}
static double task_number(int mark) {
    return num(at(get(redline_file(), "marks"), mark), "task");
}
static int browse_tasks(HWND h) {
    wchar_t words[1000];
    CHECK(task_count(h) == 3);
    task_cell(h, 0, 0, L"1");
    task_cell(h, 0, 3, L"3 markups");
    task_cell(h, 0, 5, L"3 ink strokes near the upper left");
    CHECK(redline_picture(h, 15) > 10);
    // Step through the list. The buttons stop at its ends.
    redline_row(h, 0);
    CHECK(!IsWindowEnabled(GetDlgItem(h, 37)) && IsWindowEnabled(GetDlgItem(h, 36)));
    dialog_press(h, 38);
    CHECK(!IsWindowEnabled(GetDlgItem(h, 36)));
    dialog_press(h, 38);
    CHECK(!IsWindowEnabled(GetDlgItem(h, 38)));
    GetDlgItemTextW(h, 39, words, COUNT(words));
    CHECK(!wcscmp(words, L"3 of 3"));
    dialog_press(h, 37);
    dialog_press(h, 37);
    GetDlgItemTextW(h, 16, words, COUNT(words));
    CHECK(wcsstr(words, L"Task 1: 3 ink strokes") && wcsstr(words, L"Ink 2 by Ann"));
    task_filter(h, 33, 2);
    CHECK(task_count(h) == 1);
    task_cell(h, 0, 4, L"Bob");
    task_filter(h, 33, 0);
    task_filter(h, 34, 1);
    CHECK(task_count(h) == 5 && !IsWindowEnabled(GetDlgItem(h, 35)));
    task_filter(h, 34, 0);
    CHECK(task_count(h) == 3);
    return IDCANCEL;
}
static int import_tasks(HWND h) {
    dialog_press(h, 20);
    return IDCANCEL;
}
static int finish_task(HWND h) {
    wchar_t words[400];
    redline_row(h, 0);
    dialog_press(h, 30);
    task_cell(h, 0, 6, L"Done");
    GetDlgItemTextW(h, 17, words, COUNT(words));
    CHECK(wcsstr(words, L"1 finished of 3"));
    return IDCANCEL;
}
static int merge_task(HWND h) {
    redline_row(h, 1);
    dialog_press(h, 35);
    return IDCANCEL;
}
static int split_task(HWND h) {
    redline_row(h, 0);
    dialog_press(h, 36);
    return IDCANCEL;
}
static int cancel_split(HWND h) {
    CHECK(!IsWindowEnabled(GetDlgItem(h, IDOK)));
    ListView_SetCheckState(GetDlgItem(h, 11), 0, TRUE);
    CHECK(IsWindowEnabled(GetDlgItem(h, IDOK)));
    return IDCANCEL;
}
static int accept_split(HWND h) {
    HWND list = GetDlgItem(h, 11);
    CHECK(ListView_GetItemCount(list) == 3 && redline_picture(h, 10) > 10);
    for (int i = 0; i < 3; i++)
        ListView_SetCheckState(list, i, TRUE);
    CHECK(!IsWindowEnabled(GetDlgItem(h, IDOK)));
    ListView_SetCheckState(list, 0, FALSE);
    ListView_SetCheckState(list, 1, FALSE);
    dialog_press(h, IDOK);
    return IDOK;
}
static int edit_task(HWND h) {
    redline_row(h, 0);
    dialog_press(h, 21);
    task_cell(h, 0, 5, L"Porch post");
    task_cell(h, 0, 6, L"In progress");
    return IDCANCEL;
}
static int task_details(HWND h) {
    inspector_choose(h, 0, L"In progress");
    inspector_change(h, 2, L"Ask the owner");
    inspector_change(h, 5, L"Porch post");
    return IDOK;
}
static int check_updated_tasks(HWND h) {
    dialog_press(h, 20);
    CHECK(task_count(h) == 4);
    task_cell(h, 0, 5, L"Porch post");
    task_cell(h, 0, 6, L"In progress");
    return IDCANCEL;
}
static int go_to_task(HWND h) {
    redline_row(h, 0);
    dialog_press(h, IDOK);
    return IDOK;
}
static void redline_tasks_commands(const wchar_t *dir) {
    const int redlines = command_id("cad.redlines");
    wchar_t path[1024], saved[1024];
    swprintf(path, COUNT(path), L"%ls\\Tasks.pdf", dir);
    swprintf(saved, COUNT(saved), L"%ls\\Tasks.house", dir);
    command(NEW_PLAN);
    CHECK(task_pdf(path, false));
    expect_step((DialogStep){247, L"Redline Manager", NULL, import_tasks});
    expect_file(false, L"pdf", path);
    command(redlines);
    // Looking at suggested tasks stores nothing.
    int step = app.doc.current;
    expect_step((DialogStep){247, NULL, NULL, browse_tasks});
    command(redlines);
    CHECK(app.doc.current == step && !get(redline_file(), "tasks") && !task_number(0));

    expect_step((DialogStep){247, NULL, NULL, finish_task});
    command(redlines);
    for (int i = 0; i < 3; i++)
        CHECK(is(at(get(redline_file(), "marks"), i), "status", "done"));
    command(UNDO);
    CHECK(!get(at(get(redline_file(), "marks"), 2), "status") && !task_number(0));

    step = app.doc.current;
    expect_step((DialogStep){247, NULL, NULL, merge_task});
    expect_step((DialogStep){206, L"Merge Task With", NULL, NULL});
    command(redlines);
    CHECK(app.doc.current == step);
    expect_step((DialogStep){247, NULL, NULL, merge_task});
    expect_choice(L"Merge Task With", L"5  ");
    command(redlines);
    CHECK(task_number(3) == 4 && task_number(4) == 4);
    command(UNDO);
    CHECK(!task_number(3));
    command(REDO);
    CHECK(task_number(4) == 4);

    step = app.doc.current;
    expect_step((DialogStep){247, NULL, NULL, split_task});
    expect_step((DialogStep){320, L"Split Task", NULL, cancel_split});
    command(redlines);
    CHECK(app.doc.current == step);
    expect_step((DialogStep){247, NULL, NULL, split_task});
    expect_step((DialogStep){320, L"Split Task", NULL, accept_split});
    command(redlines);
    CHECK(task_number(0) == 1 && task_number(1) == 1 && task_number(2) == 3);

    expect_step((DialogStep){247, NULL, NULL, edit_task});
    expect_inspector(L"Update Task", task_details);
    command(redlines);
    Json *task = at(get(redline_file(), "tasks"), 0);
    CHECK(is(task, "title", "Porch post") && is(task, "note", "Ask the owner"));
    CHECK(is(at(get(redline_file(), "marks"), 1), "status", "progress"));
    CHECK(!get(at(get(redline_file(), "marks"), 1), "note"));
    command(UNDO);
    CHECK(!get(redline_file(), "tasks"));
    command(REDO);
    CHECK(count(get(redline_file(), "tasks")) == 1);

    expect_file(true, L"house", saved);
    command(SAVE_AS);
    command(NEW_PLAN);
    expect_file(false, L"house", saved);
    command(OPEN_PLAN);
    CHECK(!dirty(&app.doc) && is(at(get(redline_file(), "tasks"), 0), "title", "Porch post"));
    // A newer PDF adds one markup and leaves the groups alone.
    CHECK(task_pdf(path, true));
    expect_step((DialogStep){247, NULL, NULL, check_updated_tasks});
    expect_file(false, L"pdf", path);
    command(redlines);
    CHECK(count(get(get(plan(), "redlines"), "files")) == 1);
    CHECK(count(get(redline_file(), "marks")) == 6 && !task_number(5));
    CHECK(task_number(4) == 4 && task_number(2) == 3);

    expect_step((DialogStep){247, NULL, NULL, merge_task});
    expect_choice(L"Merge Task With", L"Use the suggested groups");
    command(redlines);
    CHECK(!task_number(0) && !get(redline_file(), "tasks"));

    // Go To centers the whole task: here from 80 to 125 across.
    Json *link = put(at(get(redline_file(), "pages"), 0), "link", node(OBJECT));
    setstr(link, "floor", level_id());
    setnum(link, "scale", 1);
    changed(true);
    expect_step((DialogStep){247, NULL, NULL, go_to_task});
    command(redlines);
    CHECK(app.view == PLAN_VIEW && fabs(app.center.x - 102.5) < 1);
    CHECK(DeleteFileW(path) && DeleteFileW(saved));
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
