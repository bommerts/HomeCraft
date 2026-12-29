/* Property Inspector, driven through the real dialog. */
static int property_row(HWND h, const wchar_t *name) {
    HWND list = GetDlgItem(h, 14);
    int n = ListView_GetItemCount(list);
    for (int i = 0; i < n; i++) {
        wchar_t label[128];
        ListView_GetItemText(list, i, 0, label, COUNT(label));
        if (!wcscmp(label, name))
            return i;
    }
    return -1;
}
static void property_shows(HWND h, const wchar_t *name, const wchar_t *expected) {
    wchar_t value[512] = L"";
    int row = property_row(h, name);
    if (row >= 0)
        ListView_GetItemText(GetDlgItem(h, 14), row, 1, value, COUNT(value));
    if (wcscmp(value, expected))
        fwprintf(stderr, L"Expected %ls to be '%ls' but saw '%ls'\n", name, expected, value);
    CHECK(row >= 0 && !wcscmp(value, expected));
}
static void property_select(HWND h, const wchar_t *name) {
    HWND list = GetDlgItem(h, 14);
    int row = property_row(h, name);
    if (row < 0)
        fwprintf(stderr, L"No property %ls\n", name);
    CHECK(row >= 0);
    ListView_SetItemState(list, row, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
}
/* Insert with a double click or with the Insert key. */
static void property_insert(HWND h, const wchar_t *name, bool key) {
    HWND list = GetDlgItem(h, 14);
    property_select(h, name);
    if (key) {
        NMLVKEYDOWN press = {.hdr = {list, 14, LVN_KEYDOWN}, .wVKey = VK_INSERT};
        SendMessageW(h, WM_NOTIFY, 14, (LPARAM)&press);
    } else {
        NMITEMACTIVATE click = {.hdr = {list, 14, NM_DBLCLK}, .iItem = property_row(h, name)};
        SendMessageW(h, WM_NOTIFY, 14, (LPARAM)&click);
    }
}
static void property_type(HWND h, const wchar_t *text) {
    HWND edit = GetDlgItem(h, 15);
    int end = GetWindowTextLengthW(edit);
    SendMessageW(edit, EM_SETSEL, end, end);
    SendMessageW(edit, EM_REPLACESEL, FALSE, (LPARAM)text);
}
static void property_choice(HWND h, int control, const wchar_t *label) {
    int i = ComboBox_FindString(GetDlgItem(h, control), -1, label);
    if (i < 0)
        fwprintf(stderr, L"No choice %ls in control %d\n", label, control);
    CHECK(i >= 0);
    combo_select(h, control, i);
}
static bool property_copied(const char *text) {
    return !strcmp(text, "3' 0\"");
}
static int property_door(HWND h) {
    wchar_t text[256];
    CHECK(GetDlgItemTextW(h, 10, text, COUNT(text)) && !wcscmp(text, L"Door: 3068"));
    /* Nothing is inserted yet, so there is no macro to make. */
    dialog_press(h, IDOK);
    CHECK(GetDlgItemTextW(h, 16, text, COUNT(text)) && wcsstr(text, L"Insert at least one"));
    property_shows(h, L"Width", L"3' 0\"");
    property_shows(h, L"Rough opening width", L"3' 2\"");
    CHECK(property_row(h, L"U-factor") < 0);
    SendDlgItemMessageW(h, 12, BM_CLICK, 0, 0);
    property_shows(h, L"U-factor", L"Not available for this object");
    property_select(h, L"U-factor");
    CHECK(!IsWindowEnabled(GetDlgItem(h, 17)) && !IsWindowEnabled(GetDlgItem(h, 18)));
    SendDlgItemMessageW(h, 12, BM_CLICK, 0, 0);
    CHECK(SetDlgItemTextW(h, 11, L"rough wid"));
    CHECK(ListView_GetItemCount(GetDlgItem(h, 14)) == 1);
    CHECK(SetDlgItemTextW(h, 11, L"zzz"));
    CHECK(!ListView_GetItemCount(GetDlgItem(h, 14)) && !IsWindowEnabled(GetDlgItem(h, 17)));
    CHECK(SetDlgItemTextW(h, 11, L""));
    property_select(h, L"Width");
    verify_copy = property_copied;
    dialog_press(h, 18);
    CHECK(!verify_copy);

    property_type(h, L"DOOR \"100%\" ");
    property_insert(h, L"Width", false);
    check_control_text(h, 29, L"door_width");
    property_type(h, L" x ");
    property_insert(h, L"Height", true);
    check_control_text(h, 15, L"DOOR \"100%\" [Width] x [Height]");
    check_control_text(h, 28, L"DOOR \"100%\" 3' 0\" x 6' 8\"");
    check_control_text(h, 29, L"door_label");
    CHECK(ListBox_GetCount(GetDlgItem(h, 19)) == 2 && ListBox_GetCurSel(GetDlgItem(h, 19)) == 1);
    CHECK(!IsWindowEnabled(GetDlgItem(h, 21)) && !IsWindowEnabled(GetDlgItem(h, 23)));
    property_choice(h, 20, L"Decimal inches");
    CHECK(IsWindowEnabled(GetDlgItem(h, 21)));
    SendDlgItemMessageW(h, 26, BM_CLICK, 0, 0);
    dialog_pick(h, 19, 0);
    property_choice(h, 20, L"Inches");
    CHECK(SetDlgItemTextW(h, 25, L" wide"));
    check_control_text(h, 28, L"DOOR \"100%\" 36\" wide x 80");
    /* The wall of the door is one choice away. */
    property_choice(h, 10, L"    Wall:");
    property_type(h, L"\r\n");
    property_insert(h, L"Framing size", false);
    check_control_text(h, 15, L"DOOR \"100%\" [Width] x [Height]\r\n[Wall Framing size]");
    /* Names are checked before anything is kept. */
    CHECK(SetDlgItemTextW(h, 29, L"bad name"));
    dialog_press(h, IDOK);
    CHECK(GetDlgItemTextW(h, 16, text, COUNT(text)) && wcsstr(text, L"Start the name"));
    CHECK(SetDlgItemTextW(h, 29, L"date"));
    dialog_press(h, IDOK);
    CHECK(GetDlgItemTextW(h, 16, text, COUNT(text)) && wcsstr(text, L"already uses"));
    CHECK(SetDlgItemTextW(h, 29, L"door_text"));
    CHECK(GetDlgItemTextW(h, 30, text, COUNT(text)) && !wcscmp(text, L"Always Door: 3068"));
    property_choice(h, 31, L"Add it to the selected text");
    expect_prompt(L"Help for Property Inspector", L"Double-click", IDOK);
    dialog_press(h, IDHELP);
    CHECK(!count(get(settings(plan()), "textMacros")));
    dialog_press(h, IDOK);
    return IDOK;
}
static int property_cancel(HWND h) {
    property_insert(h, L"Width", false);
    check_control_text(h, 29, L"door_width");
    property_choice(h, 31, L"Place a new label on Door");
    return IDCANCEL;
}
static int property_cabinet(HWND h) {
    wchar_t text[256];
    CHECK(GetDlgItemTextW(h, 10, text, COUNT(text)) && !wcscmp(text, L"Project"));
    CHECK(ComboBox_GetCount(GetDlgItem(h, 10)) == 1);
    dialog_press(h, 13);
    CHECK(GetDlgItemTextW(h, 10, text, COUNT(text)) && !wcsncmp(text, L"Cabinet: ", 9));
    CHECK(ComboBox_FindString(GetDlgItem(h, 10), -1, L"    Schedule row:") > 0);
    property_insert(h, L"Width", false);
    property_choice(h, 30, L"Whatever object the text points to");
    property_choice(h, 31, L"Place a new label on Cabinet");
    CHECK(GetDlgItemTextW(h, 28, text, COUNT(text)) && !wcscmp(text, L"3' 0\""));
    dialog_press(h, IDOK);
    return IDOK;
}
static int property_room(HWND h) {
    wchar_t text[256];
    CHECK(GetDlgItemTextW(h, 10, text, COUNT(text)) && !wcsncmp(text, L"Room", 4));
    CHECK(property_row(h, L"Area") >= 0 && property_row(h, L"Perimeter") >= 0);
    property_insert(h, L"Perimeter", false);
    CHECK(GetDlgItemTextW(h, 28, text, COUNT(text)) && !wcschr(text, L'['));
    property_choice(h, 31, L"Place a new label on Room");
    dialog_press(h, IDOK);
    return IDOK;
}
static int property_schedule(HWND h) {
    dialog_press(h, 13);
    property_shows(h, L"Width", L"3' 0\"");
    property_choice(h, 10, L"Project");
    CHECK(property_row(h, L"Client") >= 0);
    return IDCANCEL;
}
#define PROPERTY_TEXT(note, expected) (expect_note(note, expected, __LINE__))
static void property_browser_commands(const wchar_t *dir) {
    int cmd = command_id("annotate.objectProperties");
    CHECK(cmd);
    command(NEW_PLAN);
    command(SELECT_TOOL);
    room_box(0, 0, 240, 180);
    Json *p = plan(), *wall = at(get(p, "walls"), 0);
    Json *door = create(p, "openings", NULL);
    setstr(door, "wallId", id(wall));
    setstr(door, "kind", "door");
    setnum(door, "width", 36);
    setnum(door, "height", 80);
    setnum(door, "offset", 90);
    Json *cabinet = new_item(p, floor_data(), get(get(app.lib.data, "items"), "cab-base"), v(60, 100), 0);
    CHECK(cabinet);
    setnum(cabinet, "width", 36);
    Json *note = create(p, "annotations", level_id());
    setstr(note, "kind", "text");
    setpt(note, "at", v(10, 120));
    setstr(note, "text", "Note:");
    changed(true);
    char note_id[80], door_id[80], framing[200], expected[300];
    snprintf(note_id, sizeof note_id, "%s", id(note));
    snprintf(door_id, sizeof door_id, "%s", id(door));
    int step = app.doc.current;

    /* Door values, typed words and the wall of the door, in one step. */
    select_one(door);
    CHECK(toggle_selection(note) && selection_count() == 2);
    expect_step((DialogStep){345, L"Property Inspector", NULL, property_door});
    command(cmd);
    CHECK(app.doc.current == step + 1 && count(get(settings(plan()), "textMacros")) == 1);
    Json *row = at(get(settings(plan()), "textMacros"), 0);
    CHECK(is(row, "name", "door_text") && flag(row, "live") && is(get(row, "object"), "id", door_id));
    char *shown = note_text(plan(), find_id(get(plan(), "annotations"), note_id));
    CHECK(strrchr(shown, '\n'));
    snprintf(framing, sizeof framing, "%s", strrchr(shown, '\n') + 1);
    free(shown);
    CHECK(*framing && *framing != '[');
    snprintf(expected, sizeof expected, "Note: DOOR \"100%%\" 36\" wide x 80\n%s", framing);
    PROPERTY_TEXT(note_id, expected);
    command(UNDO);
    CHECK(app.doc.current == step && !count(get(settings(plan()), "textMacros")));
    PROPERTY_TEXT(note_id, "Note:");
    command(REDO);
    PROPERTY_TEXT(note_id, expected);
    setnum(find_id(get(plan(), "openings"), door_id), "width", 32);
    changed(true);
    snprintf(expected, sizeof expected, "Note: DOOR \"100%%\" 32\" wide x 80\n%s", framing);
    PROPERTY_TEXT(note_id, expected);

    /* Saved with the plan. */
    wchar_t file[1024];
    swprintf(file, COUNT(file), L"%ls\\Properties.house", dir);
    expect_file(true, L"house", file);
    command(SAVE_PLAN);
    command(NEW_PLAN);
    expect_file(false, L"house", file);
    command(OPEN_PLAN);
    PROPERTY_TEXT(note_id, expected);

    /* Cancel leaves no trace. */
    step = app.doc.current;
    uint64_t stamp = json_stamp(0, plan());
    select_one(find_id(get(plan(), "openings"), door_id));
    expect_step((DialogStep){345, L"Property Inspector", NULL, property_cancel});
    command(cmd);
    CHECK(app.doc.current == step && stamp == json_stamp(0, plan()) && !dirty(&app.doc));

    /* Any object can be chosen, and a new label points to it. */
    select_one(NULL);
    expect_step((DialogStep){345, L"Property Inspector", NULL, property_cabinet});
    expect_choice(L"Choose Object", L"Cabinets");
    expect_choice(L"Choose Object", L"Cabinet: ");
    command(cmd);
    CHECK(app.doc.current == step + 1 && count(get(plan(), "annotations")) == 2);
    Json *label = at(get(plan(), "annotations"), 1);
    CHECK(is(label, "kind", "label") && is(label, "text", "%cabinet_width%") && app.sel == label);
    CHECK(is(get(label, "target"), "id", id(at(get(plan(), "objects"), 0))));
    CHECK(!get(at(get(settings(plan()), "textMacros"), 1), "object"));
    PROPERTY_TEXT(id(label), "3' 0\"");
    command(UNDO);
    CHECK(count(get(plan(), "annotations")) == 1 && count(get(settings(plan()), "textMacros")) == 1);

    /* A room without a saved tag gets one together with its label. */
    CHECK(!count(get(plan(), "roomTags")) && app.faces.n == 1);
    step = app.doc.current;
    select_one(room_reference(0));
    expect_step((DialogStep){345, L"Property Inspector", NULL, property_room});
    command(cmd);
    CHECK(app.doc.current == step + 1 && count(get(plan(), "roomTags")) == 1);
    label = at(get(plan(), "annotations"), 1);
    CHECK(is(get(label, "target"), "id", id(at(get(plan(), "roomTags"), 0))));
    shown = note_text(plan(), label);
    CHECK(*shown && !strchr(shown, '['));
    free(shown);
    command(UNDO);
    CHECK(!count(get(plan(), "roomTags")) && count(get(plan(), "annotations")) == 1);

    /* Schedule rows by mark. */
    setnum(find_id(get(plan(), "openings"), door_id), "width", 36);
    changed(true);
    step = app.doc.current;
    select_one(NULL);
    expect_step((DialogStep){345, L"Property Inspector", NULL, property_schedule});
    expect_choice(L"Choose Object", L"Schedule row");
    expect_choice(L"Schedule", L"Doors");
    expect_choice(L"Schedule Row", L"D1");
    command(cmd);
    CHECK(app.doc.current == step);

    /* The menu of a selected object offers the same command. */
    app.zoom = 1;
    app.center = v(app.width * .5, app.height * .5);
    select_one(find_id(get(plan(), "openings"), door_id));
    MSG msg;
    expect_popup(L"Property Inspector");
    SendMessageW(app.canvas, WM_MOUSEMOVE, 0, MAKELPARAM(90, 0));
    SendMessageW(app.canvas, WM_RBUTTONDOWN, MK_RBUTTON, MAKELPARAM(90, 0));
    SendMessageW(app.canvas, WM_RBUTTONUP, 0, MAKELPARAM(90, 0));
    CHECK(!popup_action && PeekMessageW(&msg, app.main, WM_COMMAND, WM_COMMAND, PM_REMOVE));
    CHECK((int)msg.wParam == cmd);

    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    CHECK(DeleteFileW(file));
    check_ui_idle();
}
#undef PROPERTY_TEXT
