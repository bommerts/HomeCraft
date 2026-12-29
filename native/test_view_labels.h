static void view_label_row(HWND h, const wchar_t *name) {
    int row = ListBox_FindStringExact(GetDlgItem(h, 11), -1, name);
    if (row < 0)
        fwprintf(stderr, L"FAILED no row '%ls'\n", name);
    CHECK(row >= 0);
    dialog_pick(h, 11, row);
}
/* Type over a template the way a person does, so the preview follows. */
static void view_label_type(HWND h, int control, const wchar_t *text) {
    SendDlgItemMessageW(h, control, EM_SETSEL, 0, -1);
    SendDlgItemMessageW(h, control, EM_REPLACESEL, TRUE, (LPARAM)text);
}
static void view_label_starts(HWND h, int control, const wchar_t *expected) {
    wchar_t text[512];
    GetDlgItemTextW(h, control, text, COUNT(text));
    if (wcsncmp(text, expected, wcslen(expected)))
        fwprintf(stderr, L"Expected '%ls' but saw '%ls'\n", expected, text);
    CHECK(!wcsncmp(text, expected, wcslen(expected)));
}
static void view_label_toggle(HWND h, int control) {
    CHECK(CheckDlgButton(h, control, !IsDlgButtonChecked(h, control)));
    dialog_press(h, control);
}
static bool view_label_enabled(HWND h, int control) {
    return IsWindowEnabled(GetDlgItem(h, control));
}

static int choose_view_labels(HWND h) {
    expect_prompt(L"Help for Object Labels by View", L"Smart Macro", IDOK);
    dialog_press(h, IDHELP);

    /* The dialog opens on the kind of the selected door. */
    CHECK(ListBox_GetCount(GetDlgItem(h, 11)) == 12);
    CHECK(ListBox_GetCurSel(GetDlgItem(h, 11)) == ListBox_FindStringExact(GetDlgItem(h, 11), -1, L"Doors"));
    for (int control = 20; control <= 40; control += 10)
        CHECK(IsDlgButtonChecked(h, control) == BST_UNCHECKED);
    view_label_starts(h, 24, L"RO 3' 2\"");
    view_label_starts(h, 34, L"3068");
    view_label_starts(h, 44, L"Head 6' 8\"");
    view_label_toggle(h, 20);
    CHECK(ListBox_FindStringExact(GetDlgItem(h, 11), -1, L"Doors (on)") >= 0);
    expect_choice(L"Label Templates", L"Size only");
    dialog_press(h, 32);
    check_control_text(h, 31, L"size");
    view_label_toggle(h, 30);

    /* A template can come from the list of values. */
    view_label_type(h, 41, L"");
    expect_choice(L"Insert Value", L"Object property");
    expect_choice(L"Object Property", L"Width");
    dialog_press(h, 43);
    check_control_text(h, 41, L"width");
    check_control_text(h, 44, L"3' 0\"");
    view_label_type(h, 41, L"\"#{view}: #{height}\"");
    check_control_text(h, 44, L"section: 6' 8\"");

    /* Plans show floors as a drawing, so they have no floor label. */
    view_label_row(h, L"Floors");
    CHECK(!view_label_enabled(h, 20) && !view_label_enabled(h, 21) && view_label_enabled(h, 30));
    check_control_text(h, 24, L"Not labeled in plans.");
    view_label_row(h, L"Beams");
    wchar_t text[256];
    CHECK(GetDlgItemTextW(h, 24, text, COUNT(text)) && wcsstr(text, L"This plan has no beams yet."));

    /* A mistake keeps the dialog open on the kind of object that has it. */
    view_label_row(h, L"Rooms");
    view_label_starts(h, 24, L"Ceiling ");
    view_label_toggle(h, 20);
    view_label_type(h, 21, L"join(name,");
    view_label_row(h, L"Walls");
    dialog_press(h, IDOK);
    CHECK(GetDlgItemTextW(h, 17, text, COUNT(text)) && wcsstr(text, L"Rooms in plans"));
    CHECK(ListBox_GetCurSel(GetDlgItem(h, 11)) == ListBox_FindStringExact(GetDlgItem(h, 11), -1, L"Rooms (on)"));
    view_label_type(h, 21, L"\"AREA #{name.upper}\"");
    CHECK(!GetDlgItemTextW(h, 17, text, COUNT(text)));
    CHECK(SetDlgItemTextW(h, 50, L"nine"));
    SendDlgItemMessageW(h, 50, EM_SETMODIFY, TRUE, 0);
    dialog_press(h, IDOK);
    CHECK(GetDlgItemTextW(h, 17, text, COUNT(text)) && wcsstr(text, L"text height"));
    CHECK(SetDlgItemTextW(h, 50, L"8\""));
    SendDlgItemMessageW(h, 50, EM_SETMODIFY, TRUE, 0);
    dialog_press(h, IDOK);
    return IDOK;
}
static int cancel_view_labels(HWND h) {
    CHECK(IsDlgButtonChecked(h, 20) == BST_CHECKED);
    view_label_toggle(h, 20);
    view_label_type(h, 21, L"\"changed\"");
    return IDCANCEL;
}
static int keep_view_labels(HWND h) {
    view_label_row(h, L"Doors (on)");
    CHECK(IsDlgButtonChecked(h, 20) == BST_CHECKED && IsDlgButtonChecked(h, 30) == BST_CHECKED);
    CHECK(IsDlgButtonChecked(h, 40) == BST_UNCHECKED);
    check_control_text(h, 31, L"size");
    check_control_text(h, 41, L"\"#{view}: #{height}\"");
    check_control_text(h, 50, L"8\"");
    dialog_press(h, IDOK);
    return IDOK;
}
static int stop_view_labels(HWND h) {
    view_label_toggle(h, 20);
    view_label_toggle(h, 30);
    expect_choice(L"Label Templates", L"Usual label");
    dialog_press(h, 32);
    expect_choice(L"Label Templates", L"Usual label");
    dialog_press(h, 42);
    view_label_row(h, L"Rooms (on)");
    view_label_toggle(h, 20);
    expect_choice(L"Label Templates", L"Usual label");
    dialog_press(h, 22);
    CHECK(SetDlgItemTextW(h, 50, L"5\""));
    SendDlgItemMessageW(h, 50, EM_SETMODIFY, TRUE, 0);
    dialog_press(h, IDOK);
    return IDOK;
}

static int export_view_labels(HWND h) {
    (void)h;
    return IDOK;
}
/* Whether the drawing exported to a CAD file has some text. */
static bool view_label_drawn(const wchar_t *file, const char *text) {
    expect_inspector(L"Export Drawing", export_view_labels);
    expect_file(true, L"dxf", file);
    CHECK(export_drawing(DXF_FILE));
    FILE *in = _wfopen(file, L"rb");
    CHECK(in);
    static char data[1 << 20];
    size_t n = fread(data, 1, sizeof data - 1, in);
    fclose(in);
    CHECK(n && n < sizeof data - 1 && DeleteFileW(file));
    data[n] = 0;
    return strstr(data, text) != NULL;
}

/* A picture of the open view, as a stamp of its file. */
static uint64_t view_label_picture(const wchar_t *file) {
    CHECK(write_export(file, PNG_FILE));
    FILE *in = _wfopen(file, L"rb");
    CHECK(in);
    uint64_t stamp = 1469598103934665603u;
    for (int c; (c = fgetc(in)) != EOF;)
        stamp = (stamp ^ (unsigned)c) * 1099511628211u;
    fclose(in);
    CHECK(DeleteFileW(file));
    return stamp;
}

static void view_labels_commands(const wchar_t *dir) {
    int cmd = command_id("annotate.viewLabels");
    CHECK(cmd);
    command(NEW_PLAN);
    command(SELECT_TOOL);
    room_box(0, 0, 240, 180);
    Json *door = create(plan(), "openings", NULL);
    setstr(door, "wallId", id(at(get(plan(), "walls"), 0)));
    setstr(door, "kind", "door");
    setnum(door, "width", 36);
    setnum(door, "height", 80);
    setnum(door, "offset", 90);
    changed(true);
    char door_id[80];
    snprintf(door_id, sizeof door_id, "%s", id(door));
    wchar_t dxf[1024], file[1024];
    swprintf(dxf, COUNT(dxf), L"%ls\\Labels.dxf", dir);
    swprintf(file, COUNT(file), L"%ls\\Labels.house", dir);

    /* Nothing is labeled until it is turned on, and OK alone is no edit. */
    CHECK(!get(settings(plan()), "viewLabels") && !view_label_drawn(dxf, "RO 3' 2"));
    int step = app.doc.current;
    select_one(door);
    expect_step((DialogStep){305, L"Object Labels by View", NULL, export_view_labels});
    command(cmd);
    CHECK(app.doc.current == step && !get(settings(plan()), "viewLabels"));

    expect_step((DialogStep){305, L"Object Labels by View", NULL, choose_view_labels});
    command(cmd);
    CHECK(app.doc.current == step + 1 && get(settings(plan()), "viewLabels"));
    CHECK(view_label_drawn(dxf, "RO 3' 2") && view_label_drawn(dxf, "AREA "));

    /* An elevation without a section line shows its labels too. */
    Json *camera = create(plan(), "cameras", level_id());
    setstr(camera, "kind", "orthographic");
    setstr(camera, "view", "elevation");
    setstr(camera, "name", "Street side");
    camera_point(camera, "position", v(120, -300), 48);
    camera_point(camera, "target", v(120, 90), 48);
    setnum(camera, "fov", 240);
    changed(true);
    CHECK(open_camera(camera));
    wchar_t png[1024];
    swprintf(png, COUNT(png), L"%ls\\Labels.png", dir);
    uint64_t labeled = view_label_picture(png);
    CHECK(labeled == view_label_picture(png));
    unset(settings(plan()), "viewLabels");
    changed(true);
    CHECK(labeled != view_label_picture(png));
    command(UNDO);
    CHECK(labeled == view_label_picture(png));
    command(PLAN_VIEW);
    command(UNDO);
    CHECK(app.doc.current == step + 1 && !count(get(plan(), "cameras")));

    /* Labels follow the door, and no text is stored. */
    setnum(find_id(get(plan(), "openings"), door_id), "width", 32);
    changed(true);
    CHECK(view_label_drawn(dxf, "RO 2' 10") && !view_label_drawn(dxf, "RO 3' 2"));
    CHECK(!count(get(plan(), "annotations")));
    command(UNDO);
    CHECK(view_label_drawn(dxf, "RO 3' 2"));
    command(UNDO);
    CHECK(app.doc.current == step && !get(settings(plan()), "viewLabels"));
    CHECK(!view_label_drawn(dxf, "RO 3' 2"));
    command(REDO);
    CHECK(view_label_drawn(dxf, "RO 3' 2"));

    /* Cancel changes nothing. */
    select_one(find_id(get(plan(), "openings"), door_id));
    uint64_t stamp = json_stamp(0, plan());
    step = app.doc.current;
    expect_step((DialogStep){305, L"Object Labels by View", NULL, cancel_view_labels});
    command(cmd);
    CHECK(app.doc.current == step && stamp == json_stamp(0, plan()));

    /* The choices are part of the saved plan. */
    expect_file(true, L"house", file);
    command(SAVE_PLAN);
    CHECK(!dirty(&app.doc));
    command(NEW_PLAN);
    CHECK(!get(settings(plan()), "viewLabels"));
    expect_file(false, L"house", file);
    command(OPEN_PLAN);
    CHECK(view_label_drawn(dxf, "RO 3' 2") && view_label_drawn(dxf, "AREA "));
    expect_step((DialogStep){305, L"Object Labels by View", NULL, keep_view_labels});
    command(cmd);
    CHECK(!dirty(&app.doc));

    /* The usual choices take no room in the plan. */
    select_one(find_id(get(plan(), "openings"), door_id));
    expect_step((DialogStep){305, L"Object Labels by View", NULL, stop_view_labels});
    command(cmd);
    CHECK(dirty(&app.doc) && !get(settings(plan()), "viewLabels"));
    CHECK(!view_label_drawn(dxf, "RO 3' 2"));
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    CHECK(DeleteFileW(file));
    check_ui_idle();
}
