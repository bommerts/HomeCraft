/* The test process has no application entry point. Host the Windows message
   handlers under HWND_MESSAGE with disposable files and no visible UI. */
#include "layout.h"
#include "exchange.h"
#include <shlobj.h>
#include <wincrypt.h>

static int checks;
#define CHECK(test)                                                                                            \
    do {                                                                                                       \
        checks++;                                                                                              \
        if (!(test)) {                                                                                         \
            fprintf(stderr, "FAILED shell:%d %s (Windows error %lu)\n", __LINE__, #test, GetLastError());      \
            exit(1);                                                                                           \
        }                                                                                                      \
    } while (0)

#include "test_ui.h"
#include "test_binary_plan.h"

/* Queue nested dialogs so the tests exercise the real command handlers
   without letting any top-level window or file picker appear. */
typedef struct {
    int resource;
    const wchar_t *title, *choice;
    int (*run)(HWND);
} DialogStep;
static DialogStep pending_steps[32];
static int step_count;
static int run_step(HWND h) {
    CHECK(step_count > 0);
    DialogStep step = pending_steps[0];
    memmove(pending_steps, pending_steps + 1, (size_t)--step_count * sizeof *pending_steps);
    if (step_count) {
        expected_dialog = pending_steps[0].resource;
        dialog_test = run_step;
    }
    wchar_t title[512];
    GetWindowTextW(h, title, COUNT(title));
    if (step.title && !wcsstr(title, step.title)) {
        fwprintf(stderr, L"FAILED expected dialog '%ls', got '%ls'\n", step.title, title);
        exit(1);
    }
    if (step.run)
        return step.run(h);
    if (!step.choice)
        return step.resource == 206 ? 0 : IDCANCEL;
    int pos = (int)SendDlgItemMessageW(h, 11, LB_FINDSTRINGEXACT, (WPARAM)-1, (LPARAM)step.choice);
    if (pos < 0)
        pos = (int)SendDlgItemMessageW(h, 11, LB_FINDSTRING, (WPARAM)-1, (LPARAM)step.choice);
    if (pos < 0) {
        fwprintf(stderr, L"FAILED no choice '%ls' in '%ls'\n", step.choice, title);
        exit(1);
    }
    SendDlgItemMessageW(h, 11, LB_SETCURSEL, pos, 0);
    SendMessageW(h, WM_COMMAND, MAKEWPARAM(11, LBN_SELCHANGE), (LPARAM)GetDlgItem(h, 11));
    CHECK(IsWindowEnabled(GetDlgItem(h, IDOK)));
    return 1 + (int)SendDlgItemMessageW(h, 11, LB_GETITEMDATA, pos, 0);
}
static void expect_step(DialogStep step) {
    CHECK(step_count < COUNT(pending_steps) && (!dialog_test || dialog_test == run_step));
    if (!step_count) {
        expected_dialog = step.resource;
        dialog_test = run_step;
    }
    pending_steps[step_count++] = step;
}
static void expect_choice(const wchar_t *title, const wchar_t *name) {
    expect_step((DialogStep){206, title, name, NULL});
}
static void expect_inspector(const wchar_t *title, int (*run)(HWND)) {
    expect_step((DialogStep){207, title, NULL, run});
}

static int cancel_recovery(HWND h) {
    wchar_t title[120];
    CHECK(GetWindowTextW(h, title, COUNT(title)) && wcsstr(title, L"Recover Auto Save"));
    return 0;
}
static void command(int cmd) {
    SendMessageW(app.main, WM_COMMAND, (WPARAM)cmd, 0);
    CHECK(!IsWindowVisible(app.main));
}
static HDROP make_drop(const wchar_t *first, const wchar_t *second) {
    size_t a = wcslen(first) + 1, b = wcslen(second) + 1;
    HGLOBAL data = GlobalAlloc(GHND, sizeof(DROPFILES) + (a + b + 1) * sizeof(wchar_t));
    CHECK(data);
    DROPFILES *d = GlobalLock(data);
    CHECK(d);
    d->pFiles = sizeof *d;
    d->fWide = TRUE;
    wchar_t *list = (wchar_t *)(d + 1);
    wcscpy(list, first);
    wcscpy(list + a, second);
    GlobalUnlock(data);
    return (HDROP)data;
}
static void file_commands(const wchar_t *dir) {
    wchar_t a[1024], b[1024], recover[1024], txt[1024];
    swprintf(a, COUNT(a), L"%ls\\First.house", dir);
    swprintf(b, COUNT(b), L"%ls\\Second.house", dir);
    swprintf(recover, COUNT(recover), L"%ls\\OpenArchitect-recovery.house", dir);
    CHECK(save_bytes(a, app.doc.history[0].json));
    CHECK(save_bytes(b, "{\"version\":1,\"walls\":[],\"marker\":\"v1\"}"));
    CHECK(save_bytes(recover, app.doc.history[0].json));
    expected_dialog = 206;
    dialog_test = cancel_recovery;
    desktop_start(a);
    CHECK(!dialog_test && !wcscmp(app.path, a) && !dirty(&app.doc));
    CHECK(DeleteFileW(recover));
    command(NEW_PLAN);
    CHECK(!*app.path && !dirty(&app.doc));
    setstr(app.prefs, "startup", "last");
    desktop_start(L"");
    CHECK(!wcscmp(app.path, a));
    SendMessageW(app.main, WM_DROPFILES, (WPARAM)make_drop(L"bad.txt", L"bad.bmp"), 0);
    CHECK(!wcscmp(app.path, a) && !dirty(&app.doc));
    SendMessageW(app.main, WM_DROPFILES, (WPARAM)make_drop(L"ignore.dat", b), 0);
    CHECK(!wcscmp(app.path, b) && dirty(&app.doc) && num(plan(), "version") == 2);
    CHECK(GetWindowTextW(app.main, txt, COUNT(txt)) && wcsstr(txt, L"Second") && wcsstr(txt, L"*"));
    CHECK(GetWindowTextW(app.status, txt, COUNT(txt)) && wcsstr(txt, L"Converted"));
    command(SAVE_PLAN);
    CHECK(!dirty(&app.doc));
    Json *stored = read_plan(b);
    CHECK(num(stored, "version") == 2 && is(stored, "marker", "v1"));
    drop(stored);
    CHECK(forward_drawing(app.main, a));
    EnableWindow(app.main, FALSE);
    desktop_requests();
    CHECK(!wcscmp(app.path, b));
    EnableWindow(app.main, TRUE);
    desktop_requests();
    CHECK(!wcscmp(app.path, a) && !get(plan(), "marker"));
    command(RECENT_PLAN + 1);
    CHECK(!wcscmp(app.path, b) && is(plan(), "marker", "v1") && !dirty(&app.doc));
    command(NEW_PLAN);
    CHECK(DeleteFileW(a) && DeleteFileW(b));
}
static void camera_commands(void) {
    command(ORBIT_VIEW);
    int first = view_active();
    CHECK(first && app.view == ORBIT_VIEW && view_count() == 2);
    command(ORBIT_VIEW);
    CHECK(view_active() != first && app.view == ORBIT_VIEW && view_count() == 3);
    command(WALK_VIEW);
    int walk = view_active();
    CHECK(walker_view() && app.view == WALK_VIEW && view_count() == 4 && !camera_placement(PLACE));
    CHECK(!walker_locked() && !walker_lock());
    V start = app.target;
    RAWINPUT motion = {0};
    motion.header.dwSize = sizeof motion;
    motion.header.dwType = RIM_TYPEMOUSE;
    motion.data.mouse.lLastX = 48;
    motion.data.mouse.lLastY = -23;
    double yaw = app.yaw, tilt = app.pitch, eye = app.eye;
    walker_mouse(&motion, sizeof(RAWINPUTHEADER));
    walker_mouse(NULL, sizeof motion);
    motion.header.dwSize = sizeof(RAWINPUTHEADER);
    walker_mouse(&motion, sizeof motion);
    motion.header.dwSize = sizeof motion + 1;
    walker_mouse(&motion, sizeof motion);
    CHECK(yaw == app.yaw && tilt == app.pitch);
    motion.header.dwSize = sizeof motion;
    motion.header.dwType = RIM_TYPEKEYBOARD;
    walker_mouse(&motion, sizeof motion);
    motion.header.dwType = RIM_TYPEMOUSE;
    motion.data.mouse.usFlags = MOUSE_MOVE_ABSOLUTE;
    walker_mouse(&motion, sizeof motion);
    CHECK(yaw == app.yaw && tilt == app.pitch);
    motion.data.mouse.usFlags = 0;
    walker_mouse(&motion, sizeof motion);
    CHECK(fabs(app.yaw - yaw + .096) < 1e-6 && fabs(app.pitch - tilt + .046) < 1e-6);
    CHECK(dist(start, app.target) < 1e-6 && app.eye == eye);
    motion.data.mouse.lLastX = LONG_MIN;
    motion.data.mouse.lLastY = LONG_MAX;
    walker_mouse(&motion, sizeof motion);
    CHECK(isfinite(app.yaw) && fabs(app.yaw) <= PI && app.pitch > 1.5 && app.pitch < PI * .5);
    app.yaw = yaw;
    app.pitch = tilt;
    CHECK(walker_key('W', true, 1000) && walker_key(VK_UP, true, 1000));
    walker_tick(980);
    CHECK(dist(start, app.target) < .001);
    CHECK(walker_key('W', true, 1020) && walker_key(VK_UP, false, 1050));
    walker_tick(1100);
    CHECK(fabs(dist(start, app.target) - 6.6) < .001);
    start = app.target;
    CHECK(walker_key('D', true, 1100) && walker_key(VK_SHIFT, true, 1100));
    walker_tick(1200);
    CHECK(fabs(dist(start, app.target) - 15) < .001 && app.target.x > start.x && app.target.y < start.y);
    start = app.target;
    CHECK(walker_key(VK_DOWN, true, 1200) && walker_key(VK_LEFT, true, 1200));
    walker_tick(1300);
    CHECK(dist(start, app.target) < .001);
    CHECK(walker_key('W', false, 1300) && walker_key(VK_SHIFT, false, 1300));
    walker_tick(1400);
    CHECK(fabs(dist(start, app.target) - 6.6) < .001 && app.target.y > start.y);
    start = app.target;
    SendMessageW(app.gl, WM_KILLFOCUS, 0, 0);
    walker_tick(1500);
    CHECK(dist(start, app.target) < .001);
    CHECK(walker_key(VK_RIGHT, true, 1600));
    walker_tick(1700);
    CHECK(fabs(app.target.x - start.x - 6.6) < .001);
    start = app.target;
    command(PLAN_VIEW);
    CHECK(!walker_view() && view_active() == 0);
    command(WALK_VIEW);
    CHECK(view_active() == walk && view_count() == 4);
    walker_tick(1800);
    CHECK(dist(start, app.target) < .001);
    Json *lens = node(OBJECT);
    capture_camera(lens);
    setstr(lens, "name", "Full test camera");
    CHECK(open_camera(lens) && !walker_view() && app.view == WALK_VIEW);
    CHECK(!walker_key('A', true, 1900));
    yaw = app.yaw;
    tilt = app.pitch;
    walker_mouse(&motion, sizeof motion);
    CHECK(app.yaw == yaw && app.pitch == tilt);
    int full = view_active();
    CHECK(full != walk && view_count() == 5 && camera_placement(DOOR));
    command(PLACE);
    CHECK(app.view == WALK_VIEW && app.tool == PLACE);
    command(SELECT_TOOL);
    command(WALK_VIEW);
    CHECK(view_active() == walk && walker_view());
    command(WALK_VIEW);
    CHECK(!walker_view() && view_count() == 4);
    command(VIEW_CLOSE_ALL);
    CHECK(app.view == PLAN_VIEW && view_count() == 1);
    drop(lens);
}
/* SetKeyboardState is private to this test thread. Feed only the test
   controls, never the desktop's input queue. */
static void key_event(HWND h, int key, bool ctrl, bool shift, bool alt) {
    BYTE saved[256], state[256] = {0};
    CHECK(GetKeyboardState(saved));
    state[VK_CONTROL] = ctrl ? 128 : 0;
    state[VK_SHIFT] = shift ? 128 : 0;
    state[VK_MENU] = alt ? 128 : 0;
    state[key] = 128;
    CHECK(SetKeyboardState(state));
    MSG m = {.hwnd = h, .message = alt ? WM_SYSKEYDOWN : WM_KEYDOWN, .wParam = (WPARAM)key};
    if (!desktop_input(&m))
        DispatchMessageW(&m);
    state[key] = 0;
    CHECK(SetKeyboardState(state));
    m.message = alt ? WM_SYSKEYUP : WM_KEYUP;
    if (!desktop_input(&m))
        DispatchMessageW(&m);
    CHECK(SetKeyboardState(saved));
    CHECK(!IsWindowVisible(app.main));
}
static void edit_commands(void) {
    command(NEW_PLAN);
    CHECK(!dirty(&app.doc) && !count(get(plan(), "walls")));
    app.center = v(app.width * .5, app.height * .5);
    app.zoom = 1;
    command(EXTERIOR);
    CHECK(app.tool == EXTERIOR && command_id("edit.undo") == UNDO);
    SendMessageW(app.canvas, WM_LBUTTONDOWN, MK_LBUTTON, MAKELPARAM(48, 90));
    SendMessageW(app.canvas, WM_MOUSEMOVE, MK_LBUTTON, MAKELPARAM(228, 90));
    SendMessageW(app.canvas, WM_LBUTTONUP, 0, MAKELPARAM(228, 90));
    CHECK(count(get(plan(), "walls")) == 1 && dirty(&app.doc) && !app.drag);
    Json *w = at(get(plan(), "walls"), 0);
    CHECK(fabs(length(vec(w)) - 180) < .01);
    wchar_t name[512];
    CHECK(GetWindowTextW(app.main, name, COUNT(name)) && wcsstr(name, L"*"));
    key_event(app.canvas, 'Z', true, false, false);
    CHECK(!dirty(&app.doc) && !count(get(plan(), "walls")));
    key_event(app.canvas, 'Y', true, false, false);
    CHECK(dirty(&app.doc) && count(get(plan(), "walls")) == 1);
    command(SELECT_TOOL);
    key_event(app.canvas, 'A', true, false, false);
    CHECK(selection_count() == 1 && app.sel == at(get(plan(), "walls"), 0));
    key_event(app.canvas, VK_DELETE, false, false, false);
    CHECK(!app.sel && !count(get(plan(), "walls")));
    command(UNDO);
    CHECK(count(get(plan(), "walls")) == 1);
    command(UNDO);
    CHECK(!dirty(&app.doc) && !count(get(plan(), "walls")));
    double zoom = app.zoom;
    command(ZOOM_IN);
    CHECK(app.zoom > zoom);
    command(ZOOM_BACK);
    CHECK(fabs(app.zoom - zoom) < .0001);
    command(INTERIOR);
    SendMessageW(app.canvas, WM_LBUTTONDOWN, MK_LBUTTON, MAKELPARAM(48, 90));
    SendMessageW(app.canvas, WM_MOUSEMOVE, MK_LBUTTON, MAKELPARAM(228, 90));
    CHECK(app.drag);
    SendMessageW(app.main, WM_ACTIVATEAPP, FALSE, 0);
    CHECK(!app.drag && !dirty(&app.doc));
    command(SELECT_TOOL);
    command(ORBIT_VIEW);
    key_event(app.gl, VK_F7, false, false, false);
    CHECK(!view_active() && app.view == PLAN_VIEW);
    key_event(app.canvas, VK_F7, false, false, false);
    CHECK(view_active() && app.view == ORBIT_VIEW);
    key_event(app.gl, 'W', true, false, false);
    CHECK(app.view == PLAN_VIEW && view_count() == 1);
    command(WALK_VIEW);
    key_event(app.gl, VK_ESCAPE, false, false, false);
    CHECK(view_count() == 1 && app.view == PLAN_VIEW);
}
static void edit_during_save_prompt(void) {
    Json *drawing = plan();
    CHECK(!install_plan(copy(drawing), L"", false));
    SendMessageW(app.main, WM_CLOSE, 0, 0);
    dispatch(NEW_PLAN);
    CHECK(plan() == drawing && IsWindow(app.main));
    setstr(drawing, "promptDraft", "pending");
}

static void edit_during_file_selection(void) {
    setstr(plan(), "fileEdit", "new history step");
    CHECK(commit(&app.doc));
}

static void save_commands(const wchar_t *dir) {
    wchar_t file[1024], bad[1024], binary_plan[1024];
    swprintf(file, COUNT(file), L"%ls\\Saved.house", dir);
    swprintf(bad, COUNT(bad), L"%ls\\Damaged.house", dir);
    swprintf(binary_plan, COUNT(binary_plan), L"%ls\\Import.plan", dir);
    CHECK(save_bytes(bad, "{\"version\":17,\"walls\":[]}"));
    CHECK(save_bytes(binary_plan, "do not replace"));
    command(NEW_PLAN);
    setstr(plan(), "edits", "first");
    changed(true);
    CHECK(dirty(&app.doc));
    // A response only belongs to the drawing shown when the dialog opened.
    unsigned original = app.doc.instance;
    before_prompt_answer = edit_during_save_prompt;
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    CHECK(!before_prompt_answer && app.doc.instance == original && dirty(&app.doc));
    CHECK(is(plan(), "promptDraft", "pending"));
    unset(plan(), "promptDraft");
    before_file_answer = edit_during_file_selection;
    expect_file(true, L"house", bad);
    command(SAVE_AS);
    CHECK(!before_file_answer && !*app.path && dirty(&app.doc));
    CHECK(is(plan(), "fileEdit", "new history step"));
    Json *unchanged = read_plan(bad);
    CHECK(num(unchanged, "version") == 17);
    drop(unchanged);
    before_file_answer = edit_during_save_prompt;
    expect_file(false, L"house", bad);
    command(OPEN_PLAN);
    CHECK(!before_file_answer && !*app.path && app.doc.instance == original);
    CHECK(is(plan(), "promptDraft", "pending"));
    unset(plan(), "promptDraft");
    CHECK(!install_plan(plan(), L"", false) && app.doc.instance == original);
    expect_prompt(L"HomeCraft", L"Save changes", IDCANCEL);
    command(NEW_PLAN);
    CHECK(dirty(&app.doc) && is(plan(), "edits", "first"));
    expect_prompt(L"HomeCraft", L"Save changes", IDYES);
    expect_file(true, L"house", NULL);
    SendMessageW(app.main, WM_CLOSE, 0, 0);
    CHECK(IsWindow(app.main) && dirty(&app.doc));
    expect_file(true, L"house", binary_plan);
    expect_prompt(L"HomeCraft", L"import-only", IDOK);
    command(SAVE_AS);
    CHECK(!*app.path && dirty(&app.doc));
    WIN32_FILE_ATTRIBUTE_DATA data;
    CHECK(GetFileAttributesExW(binary_plan, GetFileExInfoStandard, &data) && data.nFileSizeLow == 14);
    expect_file(true, L"house", file);
    command(SAVE_AS);
    CHECK(!dirty(&app.doc) && !wcscmp(app.path, file));
    expect_file(true, L"csv", file);
    expect_prompt(L"HomeCraft", L"Use a filename matching", IDOK);
    command(CSV_FILE);
    Json *intact = read_plan(file);
    CHECK(is(intact, "edits", "first"));
    drop(intact);
    wchar_t chosen[32768];
    const wchar_t *exports[] = {L"pdf", L"csv",  L"dxf", L"dwg", L"xls",  L"html", L"txt",
                                L"jpg", L"webp", L"png", L"mp4", L"webm", L"ifc",  L"zip"};
    for (int i = 0; i < COUNT(exports); i++) {
        expect_file(true, exports[i], file);
        expect_prompt(L"HomeCraft", L"Use a filename matching", IDOK);
        CHECK(!select_file(chosen, true, exports[i], L"Test\0*.*\0"));
    }
    const wchar_t *invalid[] = {L"Home.plan:part.pdf", L"Home.house.", L"NUL.pdf", L".pdf",
                                L"Folder.pdf\\House"};
    for (int i = 0; i < COUNT(invalid); i++) {
        expect_file(true, L"pdf", invalid[i]);
        expect_prompt(L"HomeCraft", L"Use a filename matching", IDOK);
        CHECK(!select_file(chosen, true, L"pdf", L"PDF\0*.pdf\0"));
    }
    expect_file(true, L"jpg", L"Exterior.JPEG");
    expect_file(true, L"html", L"Report.HTM");
    expect_file(true, L"pdf", L"Project.v1.Pdf");
    CHECK(select_file(chosen, true, L"jpg", L"Image\0*.jpg\0"));
    CHECK(select_file(chosen, true, L"html", L"Table\0*.html\0"));
    CHECK(select_file(chosen, true, L"pdf", L"Sheets\0*.pdf\0"));
    setstr(plan(), "edits", "newer");
    changed(true);
    expect_file(false, L"house", file);
    expect_prompt(L"HomeCraft", L"Save changes", IDYES);
    command(OPEN_PLAN);
    Json *disk = read_plan(file);
    CHECK(is(disk, "edits", "newer"));
    drop(disk);
    CHECK(is(plan(), "edits", "newer") && !dirty(&app.doc));
    setstr(plan(), "edits", "discard");
    changed(true);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(RECENT_PLAN);
    CHECK(is(plan(), "edits", "newer") && !dirty(&app.doc));
    expect_prompt(L"HomeCraft", L"not a supported", IDOK);
    expect_file(false, L"house", bad);
    command(OPEN_PLAN);
    CHECK(is(plan(), "edits", "newer") && !wcscmp(app.path, file));
    check_ui_idle();
    command(NEW_PLAN);
    CHECK(DeleteFileW(file) && DeleteFileW(binary_plan) && DeleteFileW(bad));
}
static int select_recovery(HWND h) {
    cancel_recovery(h);
    return 1;
}
static int recovery_button(HWND h, int id) {
    wchar_t text[32];
    CHECK(GetDlgItemTextW(h, id, text, COUNT(text)));
    CHECK(!wcscmp(text, id == 13 ? L"Ignore" : L"Delete"));
    CHECK(GetWindowLongW(GetDlgItem(h, id), GWL_STYLE) & WS_VISIBLE);
    SetDlgItemTextW(h, 10, L"not-a-recovery-match");
    CHECK(!IsWindowEnabled(GetDlgItem(h, 13)) && !IsWindowEnabled(GetDlgItem(h, 14)));
    SetDlgItemTextW(h, 10, L"");
    CHECK(IsWindowEnabled(GetDlgItem(h, id)) && SendDlgItemMessageW(h, 11, LB_GETCOUNT, 0, 0) == 1);
    SendMessageW(h, WM_COMMAND, MAKEWPARAM(id, BN_CLICKED), (LPARAM)GetDlgItem(h, id));
    return 1;
}
static int ignore_recovery(HWND h) {
    return recovery_button(h, 13);
}
static int delete_recovery(HWND h) {
    return recovery_button(h, 14);
}
static void legacy_recovery_commands(const wchar_t *dir) {
    wchar_t old[1024], archives[1024], autos[1024], file[1024];
    swprintf(old, COUNT(old), L"%ls\\Open 3D House Designer", dir);
    swprintf(archives, COUNT(archives), L"%ls\\Archives", old);
    swprintf(autos, COUNT(autos), L"%ls\\AutoSave", archives);
    swprintf(file, COUNT(file), L"%ls\\doc-test_auto_save.house", autos);
    CHECK(CreateDirectoryW(old, NULL) && CreateDirectoryW(archives, NULL) && CreateDirectoryW(autos, NULL));
    CHECK(save_bytes(file, app.doc.history[0].json));
    recovery_init(dir, dir);
    expect_step((DialogStep){206, L"Recover Auto Save", NULL, ignore_recovery});
    CHECK(!recovery_dialog(true) && !step_count && GetFileAttributesW(file) != INVALID_FILE_ATTRIBUTES);
    Json *saved = read_plan(app.preferences_path);
    CHECK(saved && count(get(saved, "ignoredRecoveries")) == 1);
    drop(saved);
    preferences_init(dir);
    CHECK(!recovery_dialog(true));
    expect_step((DialogStep){206, L"Recover Auto Save", NULL, cancel_recovery});
    command(RECOVER);
    CHECK(!step_count && save_bytes(file, "{\"version\":2,\"walls\":[]}"));
    expect_step((DialogStep){206, L"Recover Auto Save", NULL, cancel_recovery});
    CHECK(!recovery_dialog(true) && !step_count);
    expect_step((DialogStep){206, L"Recover Auto Save", NULL, delete_recovery});
    expect_prompt(L"Recover Auto Save", L"doc-test_auto_save.house", IDNO);
    expect_step((DialogStep){206, L"Recover Auto Save", NULL, cancel_recovery});
    CHECK(!recovery_dialog(true) && !step_count && GetFileAttributesW(file) != INVALID_FILE_ATTRIBUTES);
    expect_step((DialogStep){206, L"Recover Auto Save", NULL, delete_recovery});
    expect_prompt(L"Recover Auto Save", L"Permanently delete", IDYES);
    CHECK(!recovery_dialog(true) && !step_count && GetFileAttributesW(file) == INVALID_FILE_ATTRIBUTES);
    recovery_init(dir, NULL);
    CHECK(RemoveDirectoryW(autos) && RemoveDirectoryW(archives) && RemoveDirectoryW(old));
}
static void recovery_commands(const wchar_t *dir) {
    wchar_t before[1024], after[1024], scratch[1024], automatic[1024];
    swprintf(before, COUNT(before), L"%ls\\Before.house", dir);
    swprintf(after, COUNT(after), L"%ls\\Recovered.house", dir);
    swprintf(automatic, COUNT(automatic), L"%ls\\AutoSave", archive_root());
    folder_result = true;
    folder_expected = archive_root();
    command(AUTO_ARCHIVES);
    check_ui_idle();
    setstr(plan(), "trial", "original");
    changed(true);
    expect_file(true, L"house", before);
    command(SAVE_PLAN);
    wchar_t folder[1024], archive[1024];
    CHECK(archive_paths(before, NULL, folder, archive) && CreateDirectoryW(folder, NULL));
    folder_expected = folder;
    command(AUTO_ARCHIVES);
    check_ui_idle();
    CHECK(RemoveDirectoryW(folder));
    folder_result = false;
    folder_expected = archive_root();
    expect_prompt(L"HomeCraft", L"archive folder", IDOK);
    command(AUTO_ARCHIVES);
    check_ui_idle();
    setstr(plan(), "trial", "changed");
    changed(true);
    CHECK(recovery_update(app.recovery_time + 610000, false) && *app.recovery);
    wcscpy(scratch, app.recovery);
    recovery_close(false);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    expected_dialog = 206;
    dialog_test = select_recovery;
    expect_prompt(L"Recover Auto Save", L"unsaved", IDNO);
    desktop_start(before);
    CHECK(!dirty(&app.doc) && is(plan(), "trial", "original") &&
          GetFileAttributesW(scratch) != INVALID_FILE_ATTRIBUTES);
    dialog_test = select_recovery;
    expect_prompt(L"Recover Auto Save", L"unsaved", IDYES);
    command(RECOVER);
    CHECK(dirty(&app.doc) && is(plan(), "trial", "changed") && !*app.path && !wcscmp(scratch, app.recovery));
    expect_file(true, L"house", NULL);
    command(SAVE_PLAN);
    CHECK(dirty(&app.doc) && GetFileAttributesW(scratch) != INVALID_FILE_ATTRIBUTES);
    expect_file(true, L"house", after);
    command(SAVE_PLAN);
    CHECK(!dirty(&app.doc) && !*app.recovery && GetFileAttributesW(scratch) == INVALID_FILE_ATTRIBUTES);
    Json *first = read_plan(before), *second = read_plan(after);
    CHECK(is(first, "trial", "original") && is(second, "trial", "changed"));
    drop(first);
    drop(second);
    setstr(plan(), "trial", "extra");
    changed(true);
    CHECK(recovery_update(app.recovery_time + 610000, false));
    wcscpy(scratch, app.recovery);
    recovery_close(false);
    command(UNDO);
    CHECK(!dirty(&app.doc));
    dialog_test = delete_recovery;
    expect_prompt(L"Recover Auto Save", L"Permanently", IDYES);
    command(RECOVER);
    CHECK(is(plan(), "trial", "changed") && GetFileAttributesW(scratch) == INVALID_FILE_ATTRIBUTES);
    check_ui_idle();
    command(NEW_PLAN);
    CHECK(DeleteFileW(before) && DeleteFileW(after));
    CHECK(RemoveDirectoryW(automatic) && RemoveDirectoryW(archive_root()));
}
static RECT paint_control(HWND host, int number) {
    HWND h = GetDlgItem(host, number);
    RECT r;
    CHECK(h && GetClientRect(h, &r) && r.right > 0 && r.bottom > 0);
    HDC dc = CreateCompatibleDC(NULL);
    BITMAPINFO bi = {0};
    bi.bmiHeader = (BITMAPINFOHEADER){sizeof(BITMAPINFOHEADER), r.right, -r.bottom, 1, 32, BI_RGB};
    DWORD *pixels = NULL;
    HBITMAP bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, (void **)&pixels, NULL, 0);
    CHECK(dc && bmp && pixels);
    HGDIOBJ old = SelectObject(dc, bmp);
    CHECK(old);
    wchar_t type[64];
    CHECK(GetClassNameW(h, type, COUNT(type)));
    DRAWITEMSTRUCT di = {.CtlType = !_wcsicmp(type, L"ComboBox") ? ODT_COMBOBOX : ODT_STATIC,
                         .CtlID = (UINT)number,
                         .itemAction = ODA_DRAWENTIRE,
                         .hwndItem = h,
                         .hDC = dc,
                         .rcItem = r};
    SendMessageW(host, WM_DRAWITEM, number, (LPARAM)&di);
    GdiFlush();
    bool varied = false;
    for (int i = 1; i < r.right * r.bottom; ++i)
        if (pixels[i] != pixels[0]) {
            varied = true;
            break;
        }
    CHECK(varied);
    SelectObject(dc, old);
    CHECK(DeleteObject(bmp) && DeleteDC(dc));
    return r;
}
static void drag(HWND h, int x, int y, int to_x, int to_y) {
    SendMessageW(h, WM_LBUTTONDOWN, MK_LBUTTON, MAKELPARAM(x, y));
    SendMessageW(h, WM_MOUSEMOVE, MK_LBUTTON, MAKELPARAM(to_x, to_y));
    SendMessageW(h, WM_LBUTTONUP, 0, MAKELPARAM(to_x, to_y));
}
static void combo_select(HWND h, int control, int index) {
    CHECK(SendDlgItemMessageW(h, control, CB_SETCURSEL, index, 0) == index);
    SendMessageW(h, WM_COMMAND, MAKEWPARAM(control, CBN_SELCHANGE), (LPARAM)GetDlgItem(h, control));
}
static Json *page(int i) {
    return at(property(plan(), "layout.sheets"), i);
}
static Json *page_items(int i) {
    return get(page(i), "items");
}
static Json *drawing(int i) {
    return at(page_items(0), i);
}
static void choose_popup(HWND canvas, const wchar_t *name) {
    expect_popup(name);
    SendMessageW(canvas, WM_CONTEXTMENU, (WPARAM)canvas, (LPARAM)-1);
    CHECK(!popup_action);
}
static int place_image(HWND h) {
    inspector_page(h, L"Frame");
    inspector_change(h, 0, L"2 1/4 in");
    inspector_change(h, 1, L"25.4 mm");
    inspector_change(h, 2, L"3 1/2");
    inspector_change(h, 3, L"44.45 mm");
    return IDOK;
}
static int page_setup(HWND h) {
    inspector_page(h, L"Paper");
    inspector_change(h, 4, L"5/8 in");
    return IDOK;
}
static int new_revision(HWND h) {
    inspector_page(h, L"Revision");
    inspector_change(h, 0, L"B2");
    inspector_change(h, 2, L"Site entrance");
    inspector_change(h, 3, L"Architect");
    return IDOK;
}
static LRESULT CALLBACK reenter_page_change(HWND button, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR key, DWORD_PTR data) {
    if (msg != WM_ENABLE || wp) return DefSubclassProc(button, msg, wp, lp);
    CHECK(RemoveWindowSubclass(button, reenter_page_change, key));
    *(bool *)data = true;
    SendMessageW(GetParent(button), WM_COMMAND, 12, 0);
    return DefSubclassProc(button, msg, wp, lp);
}

static int print_preview(HWND h) {
    CHECK(!GetWindowLongPtrW(h, DWLP_USER));
    DRAWITEMSTRUCT missing = {.CtlID = 10, .hwndItem = GetDlgItem(h, 10)};
    SendMessageW(h, WM_DRAWITEM, 10, (LPARAM)&missing);
    SendMessageW(h, WM_DRAWITEM, 10, 0);
    bool nested = false;
    CHECK(SetWindowSubclass(GetDlgItem(h, 13), reenter_page_change, 1, (DWORD_PTR)&nested));
    wchar_t label[1024];
    CHECK(!IsWindowEnabled(GetDlgItem(h, 12)) && IsWindowEnabled(GetDlgItem(h, 13)));
    paint_control(h, 10);
    CHECK(GetDlgItemTextW(h, 11, label, COUNT(label)) && wcsstr(label, L"1 / 2") &&
          !wcsstr(label, L"Unavailable"));
    SendMessageW(h, WM_COMMAND, 13, 0);
    CHECK(nested);
    CHECK(IsWindowEnabled(GetDlgItem(h, 12)) && !IsWindowEnabled(GetDlgItem(h, 13)));
    combo_select(h, 18, 2);
    paint_control(h, 10);
    CHECK(GetDlgItemTextW(h, 11, label, COUNT(label)) && wcsstr(label, L"2 / 2") &&
          !wcsstr(label, L"Unavailable"));
    SendMessageW(h, WM_COMMAND, 12, 0);
    combo_select(h, 18, 0);
    return IDOK;
}
static int page_info(HWND h) {
    inspector_page(h, L"Page");
    inspector_change(h, 0, L"Site drawing");
    inspector_change(h, 1, L"Field dimensions");
    inspector_change(h, 2, L"S-3");
    return IDOK;
}
static int pick_line(HWND h) {
    inspector_page(h, L"Item");
    inspector_change(h, 0, L"#008833");
    inspector_change(h, 1, L"1.25");
    CheckDlgButton(h, 302, BST_CHECKED);
    return IDOK;
}
static int output_selection(HWND h) {
    inspector_page(h, L"Output");
    inspector_choose(h, 0, L"Page range");
    inspector_change(h, 1, L"1-2");
    return IDOK;
}
static int send_floor(HWND h) {
    inspector_page(h, L"Source View");
    inspector_choose(h, 1, L"Electrical Plan");
    inspector_choose(h, 2, L"1/8 in per foot");
    inspector_choose(h, 3, L"S-3   Site drawing");
    CHECK(IsDlgButtonChecked(h, 304) == BST_CHECKED);
    return IDOK;
}
static void layout_commands(const wchar_t *dir) {
    command(SHEETS);
    HWND sheets = workspace_find(SHEETS);
    CHECK(sheets && workspace_active() == sheets && page(0) && !page(1));
    HWND canvas = GetDlgItem(sheets, 25);
    RECT r = paint_control(sheets, 25);
    int x = r.right / 2, y = r.bottom / 2;
    CHECK(x >= 160 && y >= 120);
    CHECK(!count(page_items(0)) && dirty(&app.doc));
    key_event(canvas, 'W', false, false, false);
    CHECK(ComboBox_GetCurSel(GetDlgItem(sheets, 35)) == LY_LINE - LY_TEXT + 1);
    drag(canvas, x - 100, y - 60, x + 60, y - 60);
    CHECK(count(page_items(0)) == 1 && is(drawing(0), "kind", "line") && fabs(num(drawing(0), "h")) < .001);
    double w = num(drawing(0), "w");
    V origin = xy(drawing(0));
    CHECK(w > 1 && origin.x > 0 && origin.y > 0 && ListBox_GetSelCount(GetDlgItem(sheets, 11)) == 1);
    drag(canvas, x + 60, y - 60, x + 104, y - 60);
    CHECK(num(drawing(0), "w") > w && dist(xy(drawing(0)), origin) < .001);
    drag(canvas, x, y - 60, x, y - 20);
    CHECK(xy(drawing(0)).y > origin.y && fabs(xy(drawing(0)).x - origin.x) < .001);
    double moved = xy(drawing(0)).y;
    key_event(canvas, VK_DOWN, false, true, false);
    CHECK(fabs(xy(drawing(0)).y - moved - .5) < .001);
    key_event(canvas, VK_UP, false, true, false);
    CHECK(fabs(xy(drawing(0)).y - moved) < .001);
    SendMessageW(canvas, WM_LBUTTONDOWN, MK_LBUTTON, MAKELPARAM(x, y - 20));
    SendMessageW(canvas, WM_MOUSEMOVE, MK_LBUTTON, MAKELPARAM(x + 20, y + 45));
    SendMessageW(canvas, WM_CANCELMODE, 0, 0);
    CHECK(fabs(xy(drawing(0)).y - moved) < .001);
    expected_dialog = 207;
    dialog_test = pick_line;
    key_event(canvas, VK_RETURN, false, false, false);
    CHECK(!dialog_test && !_stricmp(text(drawing(0), "color"), "#008833") && flag(drawing(0), "dash") &&
          fabs(num(drawing(0), "weight") - 1.25) < .001);
    key_event(canvas, 'C', true, false, false);
    key_event(canvas, 'V', true, false, false);
    CHECK(count(page_items(0)) == 2 && strcmp(id(drawing(0)), id(drawing(1))) != 0 &&
          fabs(xy(drawing(1)).y - moved - .25) < .001);
    key_event(canvas, 'X', true, false, false);
    CHECK(count(page_items(0)) == 1 && fabs(xy(drawing(0)).y - moved) < .001);
    key_event(canvas, 'Z', true, false, false);
    CHECK(count(page_items(0)) == 2);
    key_event(canvas, 'Y', true, false, false);
    CHECK(count(page_items(0)) == 1);
    combo_select(sheets, 35, LY_RECT - LY_TEXT + 1);
    drag(canvas, x - 100, y + 18, x - 100, y + 18);
    CHECK(count(page_items(0)) == 1);
    drag(canvas, x + 80, y + 60, x + 80, y + 60);
    CHECK(count(page_items(0)) == 2 && is(drawing(1), "kind", "rect"));
    drag(canvas, x - 130, y - 88, x + 130, y + 90);
    CHECK(ListBox_GetSelCount(GetDlgItem(sheets, 11)) == 2);
    key_event(canvas, VK_DELETE, false, false, false);
    CHECK(!count(page_items(0)));
    command(UNDO);
    CHECK(count(page_items(0)) == 2);
    dialog_test = page_info;
    command(LY_PAGE_INFO);
    CHECK(!dialog_test && is(page(0), "name", "Site drawing") && is(page(0), "number", "S-3") &&
          flag(page(0), "customNumber"));
    command(LY_COPY);
    CHECK(page(1) && count(page_items(1)) == 2 && strcmp(id(page(0)), id(page(1))));
    command(LY_AFTER);
    CHECK(page(2) && !count(page_items(2)));
    command(LY_UP);
    CHECK(page(1) && !count(page_items(1)) && count(page_items(2)) == 2);
    expect_prompt(L"Remove Page", NULL, IDNO);
    command(LY_DELETE);
    CHECK(page(2));
    expect_prompt(L"Remove Page", NULL, IDYES);
    command(LY_DELETE);
    CHECK(!page(2) && count(page_items(1)) == 2);
    key_event(canvas, VK_PRIOR, false, false, false);
    CHECK(ListBox_GetCurSel(GetDlgItem(sheets, 10)) == 1);
    command(LY_MASTER);
    CHECK(ListBox_GetCurSel(GetDlgItem(sheets, 10)) == 0);
    command(LY_PAGES);
    drag(canvas, x + 32, y + 45, x + 32, y + 45);
    CHECK(is(at(property(plan(), "layout.master"), 0), "table", "pages"));
    command(LY_MASTER);
    dialog_test = send_floor;
    command(LY_PLAN);
    CHECK(!dialog_test && is(drawing(2), "layerSetId", "electrical-plan") && is(drawing(2), "scale", "1/8"));
    paint_control(sheets, 25);
    V placed = xy(drawing(2));
    SendMessageW(canvas, WM_MOUSEMOVE, 0, MAKELPARAM(x / 2, y / 2));
    CHECK(dist(placed, xy(drawing(2))) < .001);
    drag(canvas, x / 2, y / 2, x / 2, y / 2);
    CHECK(dist(placed, xy(drawing(2))) > .1);
    CHECK(count(page_items(0)) == 3 && is(drawing(2), "kind", "plan") &&
          IsWindowEnabled(GetDlgItem(sheets, 24)));
    combo_select(sheets, 24, 3);
    CHECK(is(drawing(2), "scale", scales[3].name));
    paint_control(sheets, 25);
    wchar_t png[1024];
    swprintf(png, COUNT(png), L"%ls\\Picture.png", dir);
    FILE *bitmap = _wfopen(png, L"wb");
    uint32_t pixels[4] = {0x80ffffff, 0xff000000, 0xfffefefe, 0xff00ff00};
    CHECK(bitmap && write_pixels(bitmap, (BYTE *)pixels, 2, 2) && !fclose(bitmap));
    expect_file(false, NULL, png);
    command(LY_IMAGE);
    CHECK(DeleteFileW(png) && count(page_items(0)) == 4 && is(drawing(3), "kind", "image"));
    Json *images = get(plan(), "layoutImages");
    uint64_t pic = json_stamp(0, get(images, text(drawing(3), "imageId")));
    CHECK(count(images) == 1 && pic);
    command(CUT);
    CHECK(count(page_items(0)) == 3 && !count(get(plan(), "layoutImages")));
    command(PASTE);
    CHECK(count(page_items(0)) == 4 && is(drawing(3), "kind", "image"));
    images = get(plan(), "layoutImages");
    CHECK(count(images) == 1 && pic == json_stamp(0, get(images, text(drawing(3), "imageId"))));
    command(PASTE);
    CHECK(count(page_items(0)) == 5 && count(get(plan(), "layoutImages")) == 1 &&
          is(drawing(4), "imageId", text(drawing(3), "imageId")));
    V here = xy(drawing(4));
    double width = num(drawing(4), "w");
    CHECK(dist(here, xy(drawing(3))) < .001);
    bitmap = _wfopen(png, L"wb");
    CHECK(bitmap && write_pixels(bitmap, (BYTE *)pixels, 2, 1) && !fclose(bitmap));
    expect_file(false, NULL, png);
    choose_popup(canvas, L"Replace picture");
    CHECK(DeleteFileW(png) && count(get(plan(), "layoutImages")) == 2 && dist(here, xy(drawing(4))) < .001);
    CHECK(fabs(width - num(drawing(4), "w")) < .001 && fabs(width * .5 - num(drawing(4), "h")) < .001);
    CHECK(pic == json_stamp(0, get(get(plan(), "layoutImages"), text(drawing(3), "imageId"))));
    dialog_test = place_image;
    choose_popup(canvas, L"Position and size");
    CHECK(!dialog_test && dist(xy(drawing(4)), v(2.25, 1)) < .001 && fabs(num(drawing(4), "w") - 3.5) < .001 &&
          fabs(num(drawing(4), "h") - 1.75) < .001);
    choose_popup(canvas, L"Send to back");
    CHECK(is(drawing(0), "kind", "image") && dist(xy(drawing(0)), v(2.25, 1)) < .001);
    choose_popup(canvas, L"Bring to front");
    CHECK(is(drawing(0), "kind", "line") && dist(xy(drawing(4)), v(2.25, 1)) < .001);
    choose_popup(canvas, L"Duplicate");
    CHECK(count(page_items(0)) == 6 && dist(xy(drawing(5)), v(2.5, 1.25)) < .001);
    command(PASTE_HOLD);
    CHECK(count(page_items(0)) == 7 && dist(xy(drawing(6)), v(2.25, 1)) < .001);
    choose_popup(canvas, L"Select all");
    CHECK(ListBox_GetSelCount(GetDlgItem(sheets, 11)) == 7);
    choose_popup(canvas, L"Left edges");
    CHECK(fabs(xy(drawing(0)).x - xy(drawing(1)).x) < .001);
    choose_popup(canvas, L"Space vertically");
    CHECK(ListBox_GetSelCount(GetDlgItem(sheets, 11)) == 7);
    command(UNDO);
    command(UNDO);
    CHECK(dist(xy(drawing(4)), v(2.25, 1)) < .001);
    choose_popup(canvas, L"Select all");
    uint64_t kept = json_stamp(0, page_items(0));
    before_popup_answer = edit_during_file_selection;
    choose_popup(canvas, L"Remove");
    CHECK(!before_popup_answer && is(plan(), "fileEdit", "new history step"));
    CHECK(kept == json_stamp(0, page_items(0)));
    command(UNDO);
    CHECK(!get(plan(), "fileEdit") && kept == json_stamp(0, page_items(0)));
    dialog_test = page_setup;
    SendMessageW(sheets, WM_COMMAND, 28, 0);
    CHECK(!dialog_test && fabs(num(property(plan(), "layout.defaults"), "margin") - .625) < .0001);
    dialog_test = new_revision;
    command(LY_REVISION);
    Json *rev = at(property(plan(), "layout.revisions"), 0);
    CHECK(!dialog_test && is(rev, "number", "B2") && is(rev, "sheetId", id(page(0))) &&
          is(rev, "description", "Site entrance"));
    CHECK(is(property(plan(), "layout.titleBlock"), "revision", "B2"));
    expected_dialog = 211;
    dialog_test = print_preview;
    command(LY_PREVIEW);
    CHECK(!dialog_test);
    expected_dialog = 207;
    wchar_t pdf[1024];
    swprintf(pdf, COUNT(pdf), L"%ls\\Test sheets.pdf", dir);
    expect_file(true, L"pdf", pdf);
    dialog_test = output_selection;
    command(PDF_FILE);
    check_ui_idle();
    FILE *file = _wfopen(pdf, L"rb");
    char header[8] = {0};
    CHECK(file && fread(header, 1, 5, file) == 5 && !strcmp(header, "%PDF-"));
    CHECK(fseek(file, 0, SEEK_END) == 0 && ftell(file) > 1000 && !fclose(file));
    CHECK(DeleteFileW(pdf));
    file = _wfopen(pdf, L"wb");
    CHECK(file && fwrite("saved", 1, 5, file) == 5 && !fclose(file));
    expect_file(true, L"pdf", pdf);
    dialog_test = output_selection;
    before_file_answer = edit_during_file_selection;
    command(PDF_FILE);
    check_ui_idle();
    CHECK(is(plan(), "fileEdit", "new history step"));
    file = _wfopen(pdf, L"rb");
    CHECK(file && fread(header, 1, 5, file) == 5 && !memcmp(header, "saved", 5));
    CHECK(fgetc(file) == EOF && !fclose(file) && DeleteFileW(pdf));
    key_event(canvas, 'W', true, false, false);
    CHECK(!workspace_find(SHEETS) && app.view == PLAN_VIEW);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    CHECK(!dirty(&app.doc) && !page(0));
}
static int cancel_view(HWND h) {
    inspector_page(h, L"Source View");
    return IDCANCEL;
}
static int modify_source_while_sending(HWND h) {
    inspector_page(h, L"Source View");
    /* A new history step invalidates the source even if the owner lives. */
    put(plan(), "levels", copy(get(plan(), "levels")));
    setstr(plan(), "sheetEdit", "newer");
    CHECK(commit(&app.doc));
    return IDOK;
}
static int send_picture(HWND h) {
    inspector_page(h, L"Source View");
    inspector_choose(h, 1, L"Static picture");
    inspector_choose(h, 2, L"New page");
    CHECK(IsDlgButtonChecked(h, 303) == BST_CHECKED);
    CheckDlgButton(h, 303, BST_UNCHECKED);
    return IDOK;
}
static int send_live(HWND h) {
    inspector_page(h, L"Source View");
    inspector_choose(h, 1, L"Live view, always update");
    inspector_choose(h, 2, L"New page");
    CheckDlgButton(h, 303, BST_CHECKED);
    return IDOK;
}
static int send_elevations(HWND h) {
    inspector_page(h, L"Source View");
    inspector_choose(h, 0, L"All four exterior elevations");
    inspector_choose(h, 1, L"1/8 in per foot");
    inspector_choose(h, 2, L"New page");
    return IDOK;
}
static int send_single(HWND h) {
    inspector_page(h, L"Source View");
    inspector_choose(h, 0, L"Left elevation");
    inspector_choose(h, 1, L"Fit to sheet");
    inspector_choose(h, 2, L"New page");
    return IDOK;
}
static int send_schedule(HWND h) {
    inspector_page(h, L"Schedule");
    inspector_choose(h, 0, L"Wall Schedule");
    CheckDlgButton(h, 301, BST_CHECKED);
    return IDOK;
}
static int send_section(HWND h) {
    inspector_page(h, L"Source View");
    inspector_choose(h, 1, L"Plot lines to scale");
    inspector_choose(h, 2, L"1/4 in per foot");
    inspector_choose(h, 3, L"New page");
    return IDOK;
}
static int send_three(HWND h) {
    inspector_page(h, L"Source View");
    inspector_choose(h, 0, L"Rear perspective (whole house)");
    inspector_choose(h, 1, L"Plot lines");
    inspector_choose(h, 2, L"New page");
    return IDOK;
}
static void layout_view_commands(void) {
    command(NEW_PLAN);
    expected_dialog = 207;
    dialog_test = cancel_view;
    command(LY_SEND);
    CHECK(!dialog_test && !dirty(&app.doc) && !workspace_find(SHEETS) && !page(0));
    dialog_test = modify_source_while_sending;
    command(LY_SEND);
    CHECK(!dialog_test && is(plan(), "sheetEdit", "newer") && !workspace_find(SHEETS) && !page(0));
    command(UNDO);
    CHECK(!get(plan(), "sheetEdit") && !page(0));
    V corners[] = {{0, 0}, {168, 0}, {168, 132}, {0, 132}};
    for (int i = 0; i < 4; i++)
        CHECK(wall_add(plan(), level_id(), corners[i], corners[(i + 1) % 4], 6, "wall"));
    changed(true);
    command(ORBIT_VIEW);
    CHECK(app.view == ORBIT_VIEW);
    Json *camera = create(plan(), "cameras", level_id());
    capture_camera(camera);
    setstr(camera, "name", "Entry camera");
    changed(true);
    CHECK(open_camera(camera) && current_camera() == camera);
    uint64_t before = json_stamp(0, plan());
    dialog_test = cancel_view;
    command(LY_SEND);
    CHECK(!dialog_test && before == json_stamp(0, plan()) && app.view == ORBIT_VIEW && !workspace_find(SHEETS));
    dialog_test = send_picture;
    command(LY_SEND);
    CHECK(!dialog_test && !workspace_find(SHEETS) && current_camera() == camera &&
          is(drawing(0), "kind", "image"));
    Json *db = get(plan(), "layoutImages");
    CHECK(count(db) == 1 && !strncmp(text(db, text(drawing(0), "imageId")), "data:image/jpeg;base64,", 23));
    uint64_t picture = json_stamp(0, db);
    command(UNDO);
    CHECK(!page(0) && !count(get(plan(), "layoutImages")));
    command(REDO);
    CHECK(page(0) && json_stamp(0, get(plan(), "layoutImages")) == picture);
    CHECK(current_camera());
    dialog_test = send_live;
    command(LY_SEND);
    HWND sheets = workspace_find(SHEETS);
    HWND canvas = GetDlgItem(sheets, 25);
    Json *live = at(page_items(1), 0);
    CHECK(!dialog_test && sheets && workspace_active() == sheets && is(live, "kind", "view3d"));
    CHECK(flag(live, "always") && is(live, "style", "image") && get(live, "pose") &&
          is(live, "cameraId", id(at(get(plan(), "cameras"), 0))));
    paint_control(sheets, 25);
    key_event(canvas, VK_ESCAPE, false, false, false);
    CHECK(ListBox_GetSelCount(GetDlgItem(sheets, 11)) == 1);
    CHECK(!plot_stale(live));
    CHECK(wall_add(plan(), level_id(), v(168, 0), v(228, 0), 6, "wall"));
    changed(true);
    CHECK(plot_stale(live));
    paint_control(sheets, 25);
    CHECK(!plot_stale(live) && json_stamp(0, get(plan(), "layoutImages")) == picture);
    dialog_test = send_elevations;
    command(LY_ELEVATION);
    CHECK(!dialog_test && count(page_items(2)) == 4 && ListBox_GetSelCount(GetDlgItem(sheets, 11)) == 4);
    const char *sides[] = {"front", "back", "left", "right"};
    for (int i = 0; i < 4; i++) {
        Json *o = at(page_items(2), i);
        CHECK(is(o, "kind", "elevation") && is(o, "side", sides[i]) && is(o, "scale", "1/8") &&
              plot_segments(o, -1) > 0);
    }
    dialog_test = send_single;
    command(LY_ELEVATION);
    CHECK(!dialog_test && count(page_items(3)) == 1 && is(at(page_items(3), 0), "side", "left"));
    key_event(canvas, VK_ESCAPE, false, false, false);
    dialog_test = send_three;
    command(LY_3D);
    Json *rear = at(page_items(4), 0);
    CHECK(!dialog_test && is(rear, "kind", "view3d") && is(rear, "style", "lines") &&
          is(rear, "title", "Rear Perspective"));
    CHECK(get(rear, "pose") && plot_segments(rear, -1) > 0);
    command(LY_AFTER);
    dialog_test = send_schedule;
    command(LY_SCHEDULE);
    Json *table = at(page_items(5), 0);
    CHECK(!dialog_test && is(table, "kind", "schedule") && is(table, "scheduleId", "wall-schedule") &&
          flag(table, "sumSimilar"));
    CHECK(show_layout_page(id(page(1))) && ListBox_GetCurSel(GetDlgItem(sheets, 10)) == 2);
    CHECK(!show_layout_page("missing"));
    Json *ortho = create(plan(), "cameras", level_id());
    setstr(ortho, "kind", "orthographic");
    setstr(ortho, "view", "elevation");
    setstr(ortho, "name", "Elevation A");
    camera_point(ortho, "position", v(84, 352), 48);
    camera_point(ortho, "target", v(84, 66), 48);
    setnum(ortho, "fov", 240);
    changed(true);
    CHECK(open_camera(ortho));
    dialog_test = send_section;
    command(LY_SEND);
    Json *cut = at(page_items(6), 0);
    CHECK(!dialog_test && is(cut, "kind", "elevation") && is(cut, "cameraId", id(ortho)));
    CHECK(is(cut, "scale", "1/4") && fabs(num(cut, "cx") - 84) < .001 && fabs(num(cut, "cy") - 48) < .001);
    CHECK(fabs(num(cut, "w") - 8) < .001 && fabs(num(cut, "h") - 5) < .001);
    CHECK(plot_segments(cut, -1) > 0);
    CHECK(json_stamp(0, get(plan(), "layoutImages")) == picture);
    check_ui_idle();
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    CHECK(!workspace_find(SHEETS) && !page(0) && !dirty(&app.doc));
}
static void svg_commands(const wchar_t *dir) {
    wchar_t path[1024];
    swprintf(path, COUNT(path), L"%ls\\Logo.SVG", dir);
    const char *sample =
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><svg xmlns=\"http://www.w3.org/2000/svg\" "
        "width=\"640\" height=\"320\" viewBox=\"0 0 200 100\">"
        "<g transform=\"translate(10,10)\"><path fill=\"#f04020\" d=\"M0 0H80V80H0Z\"/>"
        "<rect x=\"100\" width=\"80\" height=\"80\" fill=\"#20f040\" opacity=\"0.5\"/></g></svg>";
    CHECK(save_bytes(path, sample));
    Json *o = node(OBJECT);
    uint32_t average = 0, *pixels = NULL;
    CHECK(import_picture(path, o, 128, &average));
    CHECK(num(o, "width") == 128 && num(o, "height") == 64 && is(o, "name", "Logo.SVG"));
    CHECK(!strncmp(text(o, "dataUrl"), "data:image/png;base64,", 22));
    int w, h;
    CHECK(decode_picture(o, 128, &pixels, &w, &h) && w == 128 && h == 64);
    CHECK(!pixels[0] && pixels[32 * w + 32] == 0xfff04020);
    uint32_t c = pixels[32 * w + 96];
    CHECK(abs((int)(c >> 24) - 128) <= 1 && abs((int)((c >> 16) & 255) - 32) <= 2 &&
          abs((int)((c >> 8) & 255) - 240) <= 2 && abs((int)(c & 255) - 64) <= 2);
    CHECK(((average >> 16) & 255) > 145 && ((average >> 8) & 255) > 95);
    free(pixels);
    command(SHEETS);
    expect_file(false, NULL, path);
    command(LY_IMAGE);
    CHECK(is(drawing(0), "kind", "image") && num(drawing(0), "w") == 4 && num(drawing(0), "h") == 2);
    CHECK(count(get(plan(), "layoutImages")) == 1);
    CHECK(save_bytes(path, "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"1, 2, 18, 36\">"
                           "<rect x=\"1\" y=\"2\" width=\"18\" height=\"36\" fill=\"blue\"/></svg>"));
    CHECK(import_picture(path, o, 128, NULL) && num(o, "width") == 18 && num(o, "height") == 36);
    CHECK(decode_picture(o, 128, &pixels, &w, &h) && pixels[18 * w + 9] == 0xff0000ff);
    free(pixels);
    expect_file(false, NULL, path);
    choose_popup(GetDlgItem(workspace_find(SHEETS), 25), L"Replace picture");
    CHECK(count(get(plan(), "layoutImages")) == 1 && num(drawing(0), "w") == 4 && num(drawing(0), "h") == 8);
    uint64_t before_image = json_stamp(0, get(plan(), "layout"));
    expect_file(false, NULL, path);
    before_file_answer = edit_during_file_selection;
    command(LY_IMAGE);
    CHECK(!before_file_answer && is(plan(), "fileEdit", "new history step"));
    CHECK(json_stamp(0, get(plan(), "layout")) == before_image && count(page_items(0)) == 1);
    CHECK(save_bytes(path,
                     "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"2in\" height=\"25.4mm\" "
                     "viewBox=\"0 0 2048 1024\"><rect width=\"2048\" height=\"1024\" fill=\"blue\"/></svg>"));
    CHECK(import_picture(path, o, 512, NULL) && num(o, "width") == 192 && num(o, "height") == 96);
    CHECK(decode_picture(o, 512, &pixels, &w, &h) && pixels[48 * w + 96] == 0xff0000ff);
    free(pixels);
    const char *invalid[] = {"<svg>",
                             "<html></html>",
                             "<svg><script/></svg>",
                             "<svg><image href=\"file:external.png\"/></svg>",
                             "<!DOCTYPE svg><svg/>",
                             "<svg height=\"3\" width=\"10000001\"/>"};
    uint64_t stamp = json_stamp(0, o);
    average = 0x123456;
    CHECK(!import_picture(NULL, o, 128, &average));
    CHECK(!import_picture(path, NULL, 128, &average));
    CHECK(!import_picture(path, o, 0, &average));
    CHECK(!import_picture(path, o, 4097, &average));
    CHECK(average == 0x123456 && stamp == json_stamp(0, o));
    for (int i = 0; i < COUNT(invalid); i++) {
        CHECK(save_bytes(path, invalid[i]));
        CHECK(!import_picture(path, o, 128, &average) && stamp == json_stamp(0, o));
        CHECK(average == 0x123456);
    }
    CHECK(DeleteFileW(path));
    drop(o);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
}
static int grid_column(HWND h, const wchar_t *name) {
    HWND list = GetDlgItem(h, 10);
    wchar_t text0[128];
    int n = Header_GetItemCount(ListView_GetHeader(list));
    for (int i = 0; i < n; i++) {
        LVCOLUMNW col = {.mask = LVCF_TEXT, .pszText = text0, .cchTextMax = COUNT(text0)};
        CHECK(ListView_GetColumn(list, i, &col));
        if (!wcscmp(name, text0))
            return i;
    }
    fwprintf(stderr, L"FAILED missing column %ls\n", name);
    exit(1);
}
static int grid_row(HWND h, const wchar_t *name, const wchar_t *value) {
    HWND list = GetDlgItem(h, 10);
    int n = ListView_GetItemCount(list), col = grid_column(h, name);
    for (int i = 0; i < n; i++) {
        wchar_t label[512];
        ListView_GetItemText(list, i, col, label, COUNT(label));
        if (!wcscmp(label, value))
            return i;
    }
    fwprintf(stderr, L"FAILED missing value %ls from %ls in %d rows\n", value, name, n);
    exit(1);
}
static HWND edit_cell(HWND h, int row, const wchar_t *name, bool allowed) {
    HWND list = GetDlgItem(h, 10);
    CHECK(!GetDlgItem(h, 32));
    NMITEMACTIVATE click = {.hdr = {list, 10, NM_CLICK}, .iItem = row, .iSubItem = grid_column(h, name)};
    SendMessageW(h, WM_NOTIFY, 10, (LPARAM)&click);
    HWND box = GetDlgItem(h, 32);
    if ((box == NULL) == allowed) {
        fwprintf(stderr, L"FAILED %ls cell row %d, expected editable %d\n", name, row, allowed);
        exit(1);
    }
    CHECK(!box || !IsWindowVisible(box));
    return box;
}
static void set_cell(HWND h, int row, const wchar_t *name, const wchar_t *value) {
    HWND edit = edit_cell(h, row, name, true);
    CHECK(SetWindowTextW(edit, value));
    finish_cost_edit();
    CHECK(!GetDlgItem(h, 32));
}
static int new_work_item(HWND h) {
    inspector_page(h, L"Item");
    inspector_change(h, 0, L"Custom edging");
    inspector_change(h, 1, L"EDGE");
    inspector_change(h, 6, L"5");
    inspector_choose(h, 8, L"lf");
    inspector_page(h, L"Costs");
    inspector_change(h, 0, L"10");
    return IDOK;
}
static int name_report(HWND h) {
    inspector_page(h, L"Materials list");
    inspector_change(h, 0, L"Bid");
    return IDOK;
}
static LRESULT CALLBACK change_price_during_close(HWND h, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR id,
                                                  DWORD_PTR param) {
    if (msg == WM_DESTROY) {
        RemoveWindowSubclass(h, change_price_during_close, id);
        setnum((Json *)param, "unitCost", 577);
        finish_cost_edit();
    }
    return DefSubclassProc(h, msg, wp, lp);
}
static void materials_commands(const wchar_t *dir) {
    command(NEW_PLAN);
    V corners[] = {{0, 0}, {168, 0}, {168, 132}, {0, 132}};
    for (int i = 0; i < 4; i++)
        CHECK(wall_add(plan(), level_id(), corners[i], corners[(i + 1) % 4], 6, "wall"));
    setnum(ensure(plan(), "estimateSettings", OBJECT), "markup", 22);
    changed(true);
    Json *base = catalog_estimate(plan()), *rows = get(base, "rows");
    CHECK(count(rows) > 3);
    Json *first = at(rows, 0);
    const char *code = text(first, "code");
    wchar_t key[512];
    wide(key, COUNT(key), code);
    Json *cost = ensure(ensure(plan(), "costs", OBJECT), code, OBJECT);
    setnum(cost, "unitCost", 141);
    setstr(cost, "descriptionEdit", "Project-specific line");
    changed(true);
    command(ESTIMATE);
    HWND h = workspace_find(ESTIMATE), list = GetDlgItem(h, 10);
    CHECK(h && workspace_active() == h);
    CHECK(ListView_GetItemCount(list) == count(rows));
    int row = grid_row(h, L"Code", key);
    CHECK(grid_row(h, L"Description", L"Project-specific line") == row);
    edit_cell(h, row, L"Count", false);
    edit_cell(h, row, L"Units", false);
    edit_cell(h, row, L"Floor", false);
    edit_cell(h, row, L"Total", false);
    HWND box = edit_cell(h, row, L"Price", true);
    CHECK(SetWindowTextW(box, L"429"));
    CHECK(SetWindowSubclass(box, change_price_during_close, 557, (DWORD_PTR)cost));
    finish_cost_edit();
    CHECK(!GetDlgItem(h, 32) && num(cost, "unitCost") == 577);
    setnum(cost, "unitCost", 141);
    box = edit_cell(h, row, L"Comment", true);
    wchar_t long_note[4200];
    for (int i = 0; i < COUNT(long_note); ++i) long_note[i] = L'X';
    long_note[COUNT(long_note) - 1] = 0;
    CHECK(SetWindowTextW(box, long_note) && GetWindowTextLengthW(box) == COUNT(long_note) - 1);
    finish_cost_edit();
    CHECK(!GetDlgItem(h, 32) && !get(cost, "notes"));
    box = edit_cell(h, row, L"Price", true);
    SendMessageW(h, WM_COMMAND, MAKEWPARAM(32, EN_KILLFOCUS), (LPARAM)box);
    MSG old;
    CHECK(PeekMessageW(&old, h, WM_APP + 429, WM_APP + 429, PM_REMOVE) && old.lParam);
    finish_cost_edit();
    box = edit_cell(h, row, L"Price", true);
    CHECK(SetWindowTextW(box, L"111"));
    DispatchMessageW(&old);
    CHECK(GetDlgItem(h, 32) == box && num(cost, "unitCost") == 141);
    CHECK(SetWindowTextW(box, L" -2 "));
    key_event(box, VK_RETURN, false, false, false);
    CHECK(GetDlgItem(h, 32) == box && num(cost, "unitCost") == 141);
    CHECK(SetWindowTextW(box, L"$1,003.25 "));
    key_event(box, VK_TAB, false, false, false);
    CHECK(num(cost, "unitCost") == 1003.25 && GetDlgItem(h, 32));
    CHECK(SetDlgItemTextW(h, 32, L"-7.25%"));
    key_event(GetDlgItem(h, 32), VK_RETURN, false, false, false);
    CHECK(num(cost, "markup") == -7.25 && GetDlgItem(h, 32));
    SendMessageW(h, WORKSPACE_REFRESH, 0, 0);
    CHECK(SetDlgItemTextW(h, 32, L"1.75"));
    uint64_t stamp = json_stamp(0, plan());
    key_event(GetDlgItem(h, 32), VK_ESCAPE, false, false, false);
    CHECK(!GetDlgItem(h, 32) && json_stamp(0, plan()) == stamp);
    set_cell(h, row, L"Comment", L"  Check before order  ");
    CHECK(is(cost, "notes", "Check before order"));
    set_cell(h, row, L"Code", L"My SKU");
    CHECK(is(cost, "sku", "My SKU") && grid_row(h, L"Code", L"My SKU") == row);
    set_cell(h, row, L"Code", key);
    CHECK(!get(cost, "sku"));
    set_cell(h, row, L"Description", L"");
    CHECK(!get(cost, "descriptionEdit"));
    command(COST_MASTER);
    HWND m = workspace_find(COST_MASTER);
    CHECK(m && workspace_active() == m && GetDlgItem(m, 33));
    CHECK(!GetWindowLongPtrW(m, DWLP_USER) && !GetWindowLongPtrW(h, DWLP_USER));
    CHECK(ListView_GetItemCount(GetDlgItem(m, 10)) == count(rows));
    int k = grid_row(m, L"Code", key);
    edit_cell(m, k, L"Code", false);
    box = edit_cell(m, k, L"Price", true);
    wchar_t buf[512];
    GetWindowTextW(box, buf, COUNT(buf));
    CHECK(fabs(wcstod(buf, NULL) - num(first, "unitCost")) < 1e-5);
    CHECK(SetWindowTextW(box, L"11.75"));
    finish_cost_edit();
    CHECK(num(cost, "unitCost") == 1003.25);
    CHECK(num(get(get(app.prefs, "estimatingMasterList"), code), "unitCost") == 11.75);
    set_cell(m, k, L"Waste %", L"5%");
    CHECK(num(get(get(app.prefs, "estimatingMasterList"), code), "waste") == 5);
    set_cell(m, k, L"Supplier", L"ABC Trim");
    combo_select(m, 33, 2);
    CHECK(ListView_GetItemCount(GetDlgItem(m, 10)) >= 197);
    combo_select(m, 33, 1);
    CHECK(ListView_GetItemCount(GetDlgItem(m, 10)) == 1);
    wchar_t file[1100];
    swprintf(file, COUNT(file), L"%ls\\materials.csv", dir);
    expect_file(true, L"csv", file);
    SendMessageW(m, WM_COMMAND, 17, 0);
    FILE *f = _wfopen(file, L"rb");
    int skipped = 0;
    Json *data = f ? read_price_list(f, &skipped) : NULL;
    CHECK(data && !skipped && count(data) == 1 && is(get(data, code), "supplier", "ABC Trim") &&
          num(get(data, code), "unitCost") == 11.75 && !get(get(data, code), "markup"));
    drop(data);
    fclose(f);
    CHECK(DeleteFileW(file));
    SendMessageW(m, WM_COMMAND, 21, 0);
    CHECK(workspace_active() == h);
    row = grid_row(h, L"Code", key);
    set_cell(h, row, L"Price", L"");
    CHECK(!get(cost, "unitCost") && grid_row(h, L"Price", L"$11.75") == row);
    expected_dialog = 207;
    dialog_test = new_work_item;
    SendMessageW(h, WM_COMMAND, 14, 0);
    Json *manual = at(get(plan(), "materialsListRows"), 0);
    CHECK(manual && is(manual, "unit", "lf") && num(manual, "qty") == 5 && num(manual, "unitCost") == 10);
    setstr(ensure(settings(plan()), "unitDisplay", OBJECT), "units", "mm");
    changed(true);
    SendMessageW(h, WORKSPACE_REFRESH, 0, 0);
    row = grid_row(h, L"Code", L"EDGE");
    set_cell(h, row, L"Count", L"3.048");
    set_cell(h, row, L"Price", L"100");
    CHECK(fabs(num(manual, "qty") - 10) < 1e-7 && fabs(num(manual, "unitCost") - 30.48) < 1e-7);
    edit_cell(h, row, L"Floor", true);
    combo_select(h, 32, 1);
    finish_cost_edit();
    CHECK(is(manual, "levelId", level_id()));
    edit_cell(h, row, L"Units", true);
    combo_select(h, 32, 0);
    finish_cost_edit();
    CHECK(is(manual, "unit", "ea"));
    edit_cell(h, row, L"Category", true);
    combo_select(h, 32, 1);
    finish_cost_edit();
    CHECK(is(manual, "category", "Framing"));
    setnum(manual, "equipment", 19.25);
    changed(true);
    SendMessageW(h, WORKSPACE_REFRESH, 0, 0);
    SetDlgItemTextW(h, 22, L"custom EDGE");
    CHECK(ListView_GetItemCount(list) == 1);
    dialog_test = name_report;
    command(COST_REPORT);
    CHECK(!GetWindowTextLengthW(GetDlgItem(h, 22)) && ListView_GetItemCount(list) > 1);
    Json *report = at(get(plan(), "materialsLists"), 0);
    CHECK(report && is(report, "name", "Bid") && is(report, "kind", "report") &&
          count(get(report, "rows")) == count(rows) + 1);
    row = grid_row(h, L"Code", L"EDGE");
    Json *line = NULL, *savedRows = get(report, "rows");
    EACH (savedRows, i)
        if (is(at(savedRows, i), "code", "EDGE"))
            line = at(savedRows, i);
    CHECK(is(line, "item", "Custom edging") && num(line, "equipment") == 19.25);
    set_cell(h, row, L"Description", L"Replacement");
    row = grid_row(h, L"Code", L"EDGE");
    set_cell(h, row, L"Floor", L"Top");
    set_cell(h, row, L"Count", L"4");
    set_cell(h, row, L"Price", L"");
    CHECK(is(line, "item", "Replacement") && is(line, "floor", "Top") && num(line, "qty") == 4 &&
          get(line, "unitCost") && !num(line, "unitCost"));
    CHECK(is(manual, "description", "Custom edging") && num(manual, "unitCost") > 0);
    command(UNDO);
    SendMessageW(h, WORKSPACE_REFRESH, 0, 0);
    CHECK(grid_row(h, L"Price", L"$30.48") == row);
    drop(base);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static int copy_bid(HWND h) {
    inspector_page(h, L"Materials list");
    inspector_change(h, 0, L"Room estimate copy");
    return IDOK;
}
static int first_room_in_list(HWND h) {
    int n = (int)SendDlgItemMessageW(h, 11, LB_GETCOUNT, 0, 0);
    CHECK(n > 3 + count(get(plan(), "levels")));
    return 4 + count(get(plan(), "levels"));
}
static int change_scope_floor(HWND h) {
    setstr(floor_data(), "name", "Updated floor");
    return first_room_in_list(h);
}
static int settings_list(HWND h) {
    inspector_page(h, L"Display");
    inspector_choose(h, 1, L"Large");
    CheckDlgButton(h, 303, BST_CHECKED);
    return IDOK;
}
static int settings_markup(HWND h) {
    inspector_page(h, L"Estimating");
    inspector_change(h, 0, L"5");
    inspector_change(h, 1, L"4.5");
    return IDOK;
}
static void change_saved_list_in_prompt(void) {
    Json *row = at(get(plan(), "materialsLists"), 1);
    CHECK(row);
    setstr(row, "note", "Edited while confirming");
}

static void replace_master_price_in_prompt(void) {
    Json *prices = ensure(app.prefs, "estimatingMasterList", OBJECT);
    setnum(ensure(prices, "DURING", OBJECT), "unitCost", 19.25);
}

static void close_master_list_in_prompt(void) {
    HWND owner = workspace_find(COST_MASTER);
    CHECK(owner);
    workspace_close(owner);
    CHECK(!workspace_find(COST_MASTER));
}

static void saved_list_commands(const wchar_t *dir) {
    command(NEW_PLAN);
    V corners[] = {{0, 0}, {168, 0}, {168, 132}, {0, 132}};
    for (int i = 0; i < 4; i++)
        CHECK(wall_add(plan(), level_id(), corners[i], corners[(i + 1) % 4], 6, "wall"));
    changed(true);
    int tags = count(get(plan(), "roomTags"));
    command(ESTIMATE);
    HWND h = workspace_find(ESTIMATE), list = GetDlgItem(h, 10);
    int full = ListView_GetItemCount(list);
    CHECK(h && full > 1);
    NMLISTVIEW sort = {.hdr = {list, 10, LVN_COLUMNCLICK}, .iSubItem = grid_column(h, L"Price")};
    for (int i = 0; i < 3; i++) {
        SendMessageW(h, WM_NOTIFY, 10, (LPARAM)&sort);
        Json *order = property(app.prefs, "estimatingList.sort");
        CHECK(i == 2 ? !order : is(order, "key", "unitCost") && num(order, "dir") == (i ? -1 : 1));
        HDITEMW item = {.mask = HDI_FORMAT};
        CHECK(Header_GetItem(ListView_GetHeader(list), sort.iSubItem, &item));
        CHECK((item.fmt & (HDF_SORTUP | HDF_SORTDOWN)) == (i == 2 ? 0 : i ? HDF_SORTDOWN : HDF_SORTUP));
    }
    wchar_t title[512], after[512];
    GetWindowTextW(h, title, COUNT(title));
    Json *previous_name = copy(get(floor_data(), "name"));
    expect_step((DialogStep){206, L"Calculate Materials", NULL, change_scope_floor});
    SendMessageW(h, WM_COMMAND, 11, 0);
    GetWindowTextW(h, after, COUNT(after));
    CHECK(!wcscmp(title, after) && ListView_GetItemCount(list) == full && is(floor_data(), "name", "Updated floor"));
    put(floor_data(), "name", previous_name);
    expect_step((DialogStep){206, L"Calculate Materials", NULL, first_room_in_list});
    SendMessageW(h, WM_COMMAND, 11, 0);
    CHECK(count(get(plan(), "roomTags")) == tags && ListView_GetItemCount(list) > 0);
    expect_inspector(L"Save Materials List", name_report);
    SendMessageW(h, WM_COMMAND, 19, 0);
    Json *lists = get(plan(), "materialsLists"), *saved = at(lists, 0);
    CHECK(count(lists) == 1 && is(saved, "name", "Bid") && is(get(saved, "scope"), "kind", "room"));
    expect_inspector(L"Materials List Settings", settings_list);
    SendMessageW(h, WM_COMMAND, 23, 0);
    CHECK(is(get(saved, "spec"), "fontSize", "large") && flag(property(saved, "spec.grid"), "vertical"));
    expect_inspector(L"Estimating Defaults", settings_markup);
    SendMessageW(h, WM_COMMAND, 16, 0);
    CHECK(num(get(plan(), "estimateSettings"), "taxRate") == 4.5);
    expect_choice(L"Materials List Management", L"Bid");
    expect_choice(L"Saved List", L"Duplicate");
    expect_inspector(L"Duplicate List", copy_bid);
    expect_choice(L"Materials List Management", L"Room estimate copy");
    expect_choice(L"Saved List", L"Open");
    SendMessageW(h, WM_COMMAND, 18, 0);
    CHECK(count(lists) == 2 && is(at(lists, 1), "name", "Room estimate copy") &&
          !is(at(lists, 1), "id", id(saved)));
    expect_choice(L"Materials List Management", L"Room estimate copy");
    expect_choice(L"Saved List", L"Delete");
    before_prompt_answer = change_saved_list_in_prompt;
    expect_prompt(L"Materials", L"Delete this saved list", IDYES);
    SendMessageW(h, WM_COMMAND, 18, 0);
    CHECK(!before_prompt_answer && count(lists) == 2 && is(at(lists, 1), "note", "Edited while confirming"));
    expect_choice(L"Materials List Management", L"Room estimate copy");
    expect_choice(L"Saved List", L"Delete");
    expect_prompt(L"Materials", L"Delete this saved list", IDYES);
    expect_choice(L"Materials List Management", NULL);
    SendMessageW(h, WM_COMMAND, 18, 0);
    CHECK(count(lists) == 1 && ListView_GetItemCount(list) == full);
    CHECK(show_materials_list(id(saved)));
    expect_choice(L"Calculate Materials", L"All floors");
    SendMessageW(h, WM_COMMAND, 11, 0);
    CHECK(ListView_GetItemCount(list) == full);
    Json *computed = estimate(plan(), NULL), *data = get(computed, "rows"), *r = NULL;
    EACH (data, i)
        if (count(get(at(data, i), "refs"))) {
            r = at(data, i);
            break;
        }
    CHECK(r);
    const char *code = text(r, "code");
    wchar_t key[512], path[1100];
    wide(key, COUNT(key), code);
    int row = grid_row(h, L"Code", key);
    set_cell(h, row, L"Price", L"77.5");
    Json *costs = get(plan(), "costs");
    CHECK(num(get(costs, code), "unitCost") == 77.5);
    ListView_SetItemState(list, row, LVIS_SELECTED, LVIS_SELECTED);
    expect_prompt(L"Materials List", L"selected prices", IDYES);
    command(COST_PUSH);
    CHECK(num(get(get(app.prefs, "estimatingMasterList"), code), "unitCost") == 77.5);
    set_cell(h, row, L"Price", L"70");
    ListView_SetItemState(list, row, LVIS_SELECTED, LVIS_SELECTED);
    expect_prompt(L"Materials List", L"selected prices", IDYES);
    command(COST_PULL);
    CHECK(num(get(costs, code), "unitCost") == 77.5);
    ListView_SetItemState(list, row, LVIS_SELECTED, LVIS_SELECTED);
    expect_prompt(L"Materials", L"Calculated lines", IDOK);
    command(DELETE_ITEM);
    CHECK(num(get(costs, code), "unitCost") == 77.5);
    ListView_SetItemState(list, row, LVIS_SELECTED, LVIS_SELECTED);
    expect_prompt(L"Materials", L"selected calculated items", IDYES);
    SendMessageW(h, WM_COMMAND, 34, 0);
    CHECK(!get(costs, code) && num(get(get(app.prefs, "estimatingMasterList"), code), "unitCost") == 77.5);
    swprintf(path, COUNT(path), L"%ls\\bid.csv", dir);
    expect_choice(L"Export Materials List", L"CSV");
    expect_file(true, L"csv", path);
    command(ESTIMATE_FILE);
    CHECK(GetFileAttributesW(path) != INVALID_FILE_ATTRIBUTES && DeleteFileW(path));
    ListView_SetItemState(list, row, LVIS_SELECTED, LVIS_SELECTED);
    CHECK(IsWindowEnabled(GetDlgItem(h, 29)));
    SendMessageW(h, WM_COMMAND, 29, 0);
    CHECK(!workspace_active() && app.view == PLAN_VIEW && selection_count() >= 1);
    drop(computed);
    command(COST_SELECTED);
    CHECK(workspace_active() == h && ListView_GetItemCount(list) > 0);
    command(COST_MASTER);
    HWND m = workspace_find(COST_MASTER);
    CHECK(m);
    swprintf(path, COUNT(path), L"%ls\\shared.csv", dir);
    CHECK(save_bytes(
        path, "code,description,unit,unitCost,labor,supplier\r\nEDGE,Custom edging,lf,1.25,3.5,Trim shop\r\n"));
    before_prompt_answer = replace_master_price_in_prompt;
    expect_file(false, L"csv", path);
    expect_prompt(L"Master List", L"Merge 1 prices", IDYES);
    SendMessageW(m, WM_COMMAND, 24, 0);
    CHECK(!before_prompt_answer && !property(app.prefs, "estimatingMasterList.EDGE"));
    CHECK(num(property(app.prefs, "estimatingMasterList.DURING"), "unitCost") == 19.25);
    before_prompt_answer = close_master_list_in_prompt;
    expect_file(false, L"csv", path);
    expect_prompt(L"Master List", L"Merge 1 prices", IDYES);
    SendMessageW(m, WM_COMMAND, 24, 0);
    CHECK(!before_prompt_answer && !property(app.prefs, "estimatingMasterList.EDGE"));
    command(COST_MASTER);
    m = workspace_find(COST_MASTER);
    CHECK(m && !GetWindowLongPtrW(m, DWLP_USER));
    expect_file(false, L"csv", path);
    expect_prompt(L"Master List", L"Merge 1 prices", IDYES);
    SendMessageW(m, WM_COMMAND, 24, 0);
    CHECK(num(property(app.prefs, "estimatingMasterList.EDGE"), "labor") == 3.5 && DeleteFileW(path));
    row = grid_row(m, L"Code", L"EDGE");
    ListView_SetItemState(GetDlgItem(m, 10), row, LVIS_SELECTED, LVIS_SELECTED);
    expect_prompt(L"Materials", L"Remove the selected master", IDYES);
    SendMessageW(m, WM_COMMAND, 15, 0);
    CHECK(!property(app.prefs, "estimatingMasterList.EDGE"));
    setnum(property(app.prefs, "estimatingMasterList.DURING"), "unitCost", 8);
    before_prompt_answer = replace_master_price_in_prompt;
    expect_prompt(L"Master List", L"Remove all saved", IDYES);
    SendMessageW(m, WM_COMMAND, 25, 0);
    CHECK(!before_prompt_answer && num(property(app.prefs, "estimatingMasterList.DURING"), "unitCost") == 19.25);
    expect_prompt(L"Master List", L"Remove all saved", IDYES);
    SendMessageW(m, WM_COMMAND, 25, 0);
    CHECK(!count(get(app.prefs, "estimatingMasterList")));
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static int name_layer(HWND h) {
    inspector_page(h, L"Layer");
    inspector_change(h, 0, L"Custom lines");
    CheckDlgButton(h, 303, BST_CHECKED);
    return IDOK;
}
static int name_set(HWND h) {
    inspector_page(h, L"View");
    inspector_change(h, 0, L"Permit set");
    return IDOK;
}
static int replace_view_during_rename(HWND h) {
    inspector_page(h, L"View");
    inspector_change(h, 0, L"Stale view");
    Json *views = get(plan(), "layerSets");
    Json *replacement = copy(views);
    CHECK(replacement && at(replacement, 0) != at(views, 0));
    put(plan(), "layerSets", replacement);
    return IDOK;
}
static int name_renamed_set(HWND h) {
    inspector_page(h, L"View");
    inspector_change(h, 0, L"Shop plans");
    return IDOK;
}
static int send_layer_plan(HWND h) {
    inspector_page(h, L"Source View");
    inspector_choose(h, 1, L"Electrical Plan");
    return IDOK;
}
static void grid_click(HWND h, int row, const wchar_t *name) {
    HWND list = GetDlgItem(h, 10);
    CHECK(row >= 0 && row < ListView_GetItemCount(list));
    ListView_SetItemState(list, -1, 0, LVIS_SELECTED | LVIS_FOCUSED);
    ListView_SetItemState(list, row, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
    NMITEMACTIVATE click = {.hdr = {list, 10, NM_CLICK}, .iItem = row, .iSubItem = grid_column(h, name)};
    SendMessageW(h, WM_NOTIFY, 10, (LPARAM)&click);
}
static void draw_test_layer(HWND h) {
    HWND list = GetDlgItem(h, 10);
    HDC dc = CreateCompatibleDC(NULL);
    BITMAPINFO bi = {0};
    bi.bmiHeader = (BITMAPINFOHEADER){sizeof(BITMAPINFOHEADER), 2048, -256, 1, 32, BI_RGB};
    DWORD *pixels = NULL;
    HBITMAP bitmap = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, (void **)&pixels, NULL, 0);
    CHECK(dc && bitmap && pixels);
    HGDIOBJ old = SelectObject(dc, bitmap);
    NMLVCUSTOMDRAW draw = {.nmcd = {.hdr = {list, 10, NM_CUSTOMDRAW}, .hdc = dc, .dwDrawStage = CDDS_PREPAINT}};
    CHECK(SendMessageW(h, WM_NOTIFY, 10, (LPARAM)&draw) == CDRF_NOTIFYITEMDRAW);
    draw.nmcd.dwDrawStage = CDDS_ITEMPREPAINT;
    CHECK(SendMessageW(h, WM_NOTIFY, 10, (LPARAM)&draw) == CDRF_NOTIFYPOSTPAINT);
    draw.nmcd.dwDrawStage = CDDS_ITEMPOSTPAINT;
    SendMessageW(h, WM_NOTIFY, 10, (LPARAM)&draw);
    GdiFlush();
    int stroke = 0, fill = 0;
    for (int i = 0; i < 2048 * 256; i++) {
        stroke += (pixels[i] & 0xffffff) == 0xe1330e;
        fill += (pixels[i] & 0xffffff) == 0x22dde9;
    }
    CHECK(stroke > 9 && fill > 9);
    SelectObject(dc, old);
    CHECK(DeleteObject(bitmap) && DeleteDC(dc));
}
static HWND retiring_grid;
static void close_layer_popup(void) {
    CHECK(retiring_grid && DestroyWindow(retiring_grid));
    retiring_grid = NULL;
}
static LRESULT CALLBACK close_layer_list(HWND h, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR id, DWORD_PTR data) {
    if (msg == LVM_DELETEALLITEMS) {
        RemoveWindowSubclass(h, close_layer_list, id);
        *(bool *)data = true;
        CHECK(DestroyWindow(GetParent(h)));
        return TRUE;
    }
    return DefSubclassProc(h, msg, wp, lp);
}
static void layer_lifetime_commands(void) {
    command(NEW_PLAN);
    uint64_t before = json_stamp(0, plan());
    HWND h = create_layer_panel(app.main);
    CHECK(h);
    refresh_layer_panel(h);
    HWND list = GetDlgItem(h, 10);
    int walls = grid_row(h, L"Name", L"Walls");
    CHECK(walls >= 0);
    ListView_SetItemState(list, walls, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
    retiring_grid = h;
    before_popup_answer = close_layer_popup;
    choose_popup(list, L"Hide in Plan");
    CHECK(!retiring_grid && !IsWindow(h) && json_stamp(0, plan()) == before);
    refresh_layer_panel(h);
    CHECK(!layer_panel_key(h, NULL));

    h = create_layer_panel(app.main);
    CHECK(h);
    list = GetDlgItem(h, 10);
    bool closed = false;
    CHECK(SetWindowSubclass(list, close_layer_list, 119, (DWORD_PTR)&closed));
    refresh_layer_panel(h);
    CHECK(closed && !IsWindow(h));
    h = create_layer_panel(app.main);
    CHECK(h);
    refresh_layer_panel(h);
    CHECK(grid_row(h, L"Name", L"Walls") >= 0 && json_stamp(0, plan()) == before);
    CHECK(DestroyWindow(h));
    check_ui_idle();
}
static void layer_commands(void) {
    command(NEW_PLAN);
    Json *p = plan(), *sets = get(p, "layerSets");
    int initial = count(sets);
    CHECK(initial >= 2 && wall_add(p, level_id(), v(0, 0), v(120, 0), 6, "wall"));
    Json *wall0 = at(get(p, "walls"), 0);
    Json *o = create(p, "cadShapes", level_id());
    setstr(o, "kind", "circle");
    setstr(o, "color", "#e1330e");
    setstr(o, "fill", "#22dde9");
    setstr(o, "dash", "center");
    setnum(o, "weight", 2);
    setnum(o, "r", 7.5);
    push(put(o, "pts", node(ARRAY)), point(v(12, 30)));
    changed(true);
    select_one(o);
    expect_inspector(L"New Layer", name_layer);
    command(NEW_LAYER);
    Json *custom = at(get(p, "userLayers"), 0);
    CHECK(is(custom, "name", "Custom lines"));
    char key[256];
    snprintf(key, sizeof key, "user:%s", id(custom));
    CHECK(SAME(object_layer(plan(), o, "cad"), key));
    uint64_t stamp = json_stamp(0, plan());
    panel(P_LAYERS);
    HWND h = browser_control(P_LAYERS, 220), list = GetDlgItem(h, 10);
    CHECK(h && list && panel_visible(P_LAYERS));
    CHECK(ListView_GetItemCount(list) == 1);
    CHECK(grid_row(h, L"Name", L"Custom lines") == 0);
    CHECK(grid_row(h, L"Line Style", L"Center") == 0 && grid_row(h, L"Color", L"#e1330e") == 0);
    CHECK(grid_row(h, L"Line Wt", L"20") == 0 && grid_row(h, L"Fill", L"Solid") == 0);
    draw_test_layer(h);
    CHECK(stamp == json_stamp(0, plan()));
    grid_click(h, 0, L"Plan");
    CHECK(!visible(p, key, false));
    CHECK(grid_row(h, L"Color", L"#e1330e") == 0);
    grid_click(h, 0, L"3D");
    CHECK(!visible(p, key, true));
    grid_click(h, 0, L"Lock");
    CHECK(!app.sel && layer_locked(key) && ListView_GetItemCount(list) > 60);
    int row = grid_row(h, L"Name", L"Custom lines");
    grid_click(h, row, L"Lock");
    CHECK(!layer_locked(key));
    grid_click(h, row, L"Plan");
    grid_click(h, row, L"3D");
    CHECK(visible(p, key, true) && visible(p, key, false));
    int total = ListView_GetItemCount(list);
    CHECK(SetDlgItemTextW(h, 13, L"custom lines") && ListView_GetItemCount(list) == 1);
    key_event(GetDlgItem(h, 13), VK_ESCAPE, false, false, false);
    CHECK(ListView_GetItemCount(list) == total);
    int n = Header_GetItemCount(ListView_GetHeader(list));
    choose_popup(list, L"Line Style");
    CHECK(Header_GetItemCount(ListView_GetHeader(list)) == n - 1);
    choose_popup(list, L"Line Style");
    CHECK(Header_GetItemCount(ListView_GetHeader(list)) == n);
    NMLISTVIEW sort = {.hdr = {list, 10, LVN_COLUMNCLICK}, .iSubItem = grid_column(h, L"Used")};
    SendMessageW(h, WM_NOTIFY, 10, (LPARAM)&sort);
    int walls = grid_row(h, L"Name", L"Walls");
    row = grid_row(h, L"Name", L"Custom lines");
    CHECK(walls < total - 1 && row < total - 1);
    ListView_SetItemState(list, -1, 0, LVIS_SELECTED);
    ListView_SetItemState(list, walls, LVIS_SELECTED, LVIS_SELECTED);
    ListView_SetItemState(list, row, LVIS_SELECTED, LVIS_SELECTED);
    CHECK(ListView_GetSelectedCount(list) == 2);
    choose_popup(list, L"Hide in Plan");
    CHECK(!visible(p, key, false) && !visible(p, "walls", false));
    key_event(list, VK_SPACE, false, false, false);
    CHECK(visible(p, key, false) && visible(p, "walls", false));
    SendMessageW(h, WM_COMMAND, 20, 0);
    CHECK(selection_count() == 2 && selected(o) && selected(wall0));
    CHECK(ListView_GetItemCount(list) == 2);
    CheckDlgButton(h, 14, BST_CHECKED);
    SendMessageW(h, WM_COMMAND, 14, 0);
    CHECK(ListView_GetItemCount(list) == total);
    key_event(list, 'A', true, false, false);
    CHECK((int)ListView_GetSelectedCount(list) == total);
    choose_popup(list, L"Group Layers in a Tree");
    CHECK(flag(app.prefs, "layersTree") && TreeView_GetCount(browser_control(P_LAYERS, 2)) > 60);
    choose_popup(browser_control(P_LAYERS, 2), L"Show Layer Table");
    CHECK(!flag(app.prefs, "layersTree"));
    expect_inspector(L"Saved Plan View", name_set);
    SendMessageW(h, WM_COMMAND, 17, 0);
    CHECK(count(sets) == initial + 1 && is(at(sets, initial), "name", "Permit set"));
    CHECK(is(plan(), "activeLayerSet", id(at(sets, initial))));
    expect_inspector(L"Saved Plan View", replace_view_during_rename);
    SendMessageW(h, WM_COMMAND, 18, 0);
    sets = get(p, "layerSets");
    CHECK(is(at(sets, initial), "name", "Permit set"));
    expect_inspector(L"Saved Plan View", name_renamed_set);
    SendMessageW(h, WM_COMMAND, 18, 0);
    CHECK(is(at(sets, initial), "name", "Shop plans"));
    expect_prompt(L"Delete View", NULL, IDYES);
    SendMessageW(h, WM_COMMAND, 19, 0);
    CHECK(count(sets) == initial && is(plan(), "activeLayerSet", id(at(sets, 0))));
    combo_select(h, 11, 1);
    CHECK(is(plan(), "activeLayerSet", id(at(sets, 1))));
    command(SHEETS);
    expect_inspector(NULL, send_layer_plan);
    command(LY_PLAN);
    CHECK(workspace_active() == workspace_find(SHEETS) && is(drawing(0), "kind", "plan"));
    CHECK(ListView_GetItemCount(list) == 1 && Header_GetItemCount(ListView_GetHeader(list)) == 3);
    grid_click(h, 0, L"Layout View");
    CHECK(grid_row(h, L"Layer Set", L"Electrical Plan") == 0);
    combo_select(h, 11, 0);
    CHECK(!*text(drawing(0), "layerSetId") && grid_row(h, L"Layer Set", L"Active layer set") == 0);
    combo_select(h, 11, 1);
    CHECK(is(drawing(0), "layerSetId", id(at(sets, 0))));
    command(UNDO);
    SendMessageW(workspace_find(SHEETS), WORKSPACE_REFRESH, 0, 0);
    CHECK(!*text(drawing(0), "layerSetId"));
    command(UNDO);
    SendMessageW(workspace_find(SHEETS), WORKSPACE_REFRESH, 0, 0);
    CHECK(is(drawing(0), "layerSetId", "electrical-plan"));
    command(VIEW_CLOSE);
    CHECK(ListView_GetItemCount(list) > 60);
    panel_close(P_LAYERS);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static LRESULT CALLBACK reenter_delete_categories(HWND list, UINT msg, WPARAM wp, LPARAM lp,
                                                  UINT_PTR token, DWORD_PTR data) {
    if (msg == LVM_DELETEALLITEMS) {
        CHECK(RemoveWindowSubclass(list, reenter_delete_categories, token));
        *(bool *)data = true;
        SendMessageW(GetParent(list), WM_COMMAND, 13, 0);
        SendMessageW(GetParent(list), WM_COMMAND, 11, 0);
    }
    return DefSubclassProc(list, msg, wp, lp);
}
static int stale_delete_categories(HWND h) {
    bool nested = false;
    HWND list = GetDlgItem(h, 15);
    CHECK(SetWindowSubclass(list, reenter_delete_categories, 379, (DWORD_PTR)&nested));
    SendMessageW(h, WM_COMMAND, 12, 0);
    CHECK(nested && !IsWindowEnabled(GetDlgItem(h, IDOK)) && ListView_GetItemCount(list) == 2);
    SendMessageW(h, WM_COMMAND, 13, 0);
    CHECK(IsWindowEnabled(GetDlgItem(h, IDOK)));
    setnum(at(get(plan(), "walls"), 1), "changedDuringDelete", 1);
    return IDOK;
}
static int delete_subset(HWND h) {
    CHECK(IsDlgButtonChecked(h, 11) == BST_CHECKED && !IsWindowEnabled(GetDlgItem(h, 10)));
    SendMessageW(h, WM_COMMAND, 12, 0);
    HWND list = GetDlgItem(h, 15);
    CHECK(ListView_GetItemCount(list) == 2 && !IsWindowEnabled(GetDlgItem(h, IDOK)));
    SendMessageW(h, WM_COMMAND, 13, 0);
    CHECK(IsWindowEnabled(GetDlgItem(h, IDOK)) && ListView_GetCheckState(list, 1));
    ListView_SetCheckState(list, 0, FALSE);
    CHECK(!IsWindowEnabled(GetDlgItem(h, IDOK)) && !ListView_GetCheckState(list, 1));
    ListView_SetCheckState(list, 1, TRUE);
    CHECK(IsWindowEnabled(GetDlgItem(h, IDOK)) && ListView_GetCheckState(list, 0));
    SendMessageW(h, WM_COMMAND, 14, 0);
    CHECK(!IsWindowEnabled(GetDlgItem(h, IDOK)));
    SendMessageW(h, WM_COMMAND, 13, 0);
    return IDOK;
}
static void delete_commands(void) {
    command(NEW_PLAN);
    Json *p = plan();
    CHECK(wall_add(p, level_id(), v(0, 0), v(168, 0), 6, "wall"));
    Json *w = at(get(p, "walls"), 0);
    Json *win = add_opening(w, 80, WINDOW_TOOL, 0, NULL);
    CHECK(win);
    CHECK(wall_add(p, level_id(), v(0, 180), v(168, 180), 6, "wall"));
    set_layer_locked("windows", true);
    changed(true);
    expect_step((DialogStep){212, L"Delete Objects", NULL, stale_delete_categories});
    command(DELETE_OBJECTS);
    CHECK(count(get(plan(), "walls")) == 2 && host(plan(), win) == w);
    CHECK(num(at(get(plan(), "walls"), 1), "changedDuringDelete") == 1);
    unset(at(get(plan(), "walls"), 1), "changedDuringDelete");
    expect_step((DialogStep){212, L"Delete Objects", NULL, delete_subset});
    command(DELETE_OBJECTS);
    CHECK(count(get(plan(), "walls")) == 1 && host(plan(), win) == w);
    command(UNDO);
    CHECK(count(get(plan(), "walls")) == 2 && layer_locked("windows"));
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
/* Count the entries under a folder that match a search. The shipped entries
   come first in each list and keep fixed totals. The build adds the others. */
static int catalog_total(const char *folder, const wchar_t *q, bool shipped) {
    const struct {
        const char *key;
        int source, shipped;
    } lists[] = {{"items", LIB_OBJECT, 1875}, {"styles", LIB_STYLE, 46}, {"materials", LIB_MATERIAL, 376}};
    size_t length0 = strlen(folder);
    int total = 0;
    for (int i = 0; i < COUNT(lists); i++) {
        Json *list = get(app.lib.data, lists[i].key);
        int n = shipped ? lists[i].shipped : count(list);
        CHECK(n <= count(list));
        for (int j = 0; j < n; j++) {
            char path[1024];
            CHECK(library_path(at(list, j), lists[i].source, path));
            bool inside = !length0 || (!strncmp(path, folder, length0) &&
                                       (!path[length0] || path[length0] == '/'));
            total += inside && library_match(at(list, j), lists[i].source, path, q);
        }
    }
    return total;
}
static int catalog_search(HWND h, const wchar_t *q) {
    CHECK(SetDlgItemTextW(h, 1, q));
    SendMessageW(h, WM_TIMER, 1, 0);
    return ListView_GetItemCount(GetDlgItem(h, 60));
}
static void show_first(HWND h) {
    HWND list = GetDlgItem(h, 60);
    CHECK(ListView_GetItemCount(list) > 0);
    ListView_SetItemState(list, 0, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
    CHECK(IsWindowEnabled(GetDlgItem(h, 9)));
}
static int row_thumbnail(HWND h, int row) {
    HWND list = GetDlgItem(h, 60);
    CHECK(ListView_EnsureVisible(list, row, FALSE));
    NMLVDISPINFOW request = {.hdr = {list, 60, LVN_GETDISPINFOW}, .item = {.mask = LVIF_IMAGE, .iItem = row}};
    SendMessageW(h, WM_NOTIFY, 60, (LPARAM)&request);
    // Each tick renders at most one visible row, in request order.
    for (int tick = 0; request.item.iImage < 0 && tick < 256; tick++) {
        SendMessageW(h, WM_TIMER, 3, 0);
        SendMessageW(h, WM_NOTIFY, 60, (LPARAM)&request);
    }
    int i = request.item.iImage;
    CHECK(i >= 0 && i < 256);
    for (int k = 0; k < 2; k++) {
        HIMAGELIST images = ListView_GetImageList(list, k ? LVSIL_SMALL : LVSIL_NORMAL);
        int x, y;
        CHECK(images && ImageList_GetIconSize(images, &x, &y) && x == y && x == (k ? 18 : 56));
        HDC dc = CreateCompatibleDC(NULL);
        BITMAPINFO bi = {.bmiHeader = {.biSize = sizeof(BITMAPINFOHEADER),
                                       .biWidth = x,
                                       .biHeight = -y,
                                       .biPlanes = 1,
                                       .biBitCount = 32,
                                       .biCompression = BI_RGB}};
        void *bits = NULL;
        HBITMAP bmp = CreateDIBSection(NULL, &bi, DIB_RGB_COLORS, &bits, NULL, 0);
        CHECK(bmp && bits && dc);
        HGDIOBJ old = SelectObject(dc, bmp);
        CHECK(ImageList_Draw(images, i, dc, 0, 0, ILD_NORMAL));
        GdiFlush();
        uint32_t *pixels = bits;
        int diff = 0;
        for (int j = 1; j < x * y; j++)
            diff += pixels[j] != pixels[0];
        CHECK(diff > 2);
        SelectObject(dc, old);
        DeleteObject(bmp);
        DeleteDC(dc);
    }
    return i;
}
static int catalog_thumbnail(HWND h) {
    return row_thumbnail(h, 0);
}
static LRESULT CALLBACK change_catalog_preview(HWND button, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR key, DWORD_PTR data) {
    if (msg != WM_SETTEXT || !lp || wcscmp((const wchar_t *)lp, L"Place"))
        return DefSubclassProc(button, msg, wp, lp);
    CHECK(RemoveWindowSubclass(button, change_catalog_preview, key));
    LRESULT result = DefSubclassProc(button, msg, wp, lp);
    HWND h = GetParent(button);
    *(bool *)data = true;
    CHECK(catalog_search(h, L"\"door door-shaker\"") == 1);
    show_first(h);
    return result;
}
static int edit_sample_catalog(HWND h) {
    inspector_page(h, L"General");
    inspector_change(h, 0, L"Porch Brick Sample");
    return IDOK;
}
static void catalog_commands(void) {
    const int total = catalog_total("", L"", false);
    CHECK(catalog_total("", L"", true) == 1875 + 46 + 376); // Objects, opening styles and materials.
    command(NEW_PLAN);
    panel_reveal(P_BROWSER, "");
    HWND h = browser_control(P_BROWSER, 0), list = GetDlgItem(h, 60), search = GetDlgItem(h, 1),
         tree = GetDlgItem(h, 2);
    CHECK(h && list && panel_visible(P_BROWSER) && ListView_GetItemCount(list) == total);
    CHECK((GetWindowLongW(list, GWL_STYLE) & LVS_TYPEMASK) == LVS_ICON);
    int folders = (int)TreeView_GetCount(tree);
    HTREEITEM core = TreeView_GetRoot(tree);
    CHECK(core && TreeView_SelectItem(tree, core) && ListView_GetItemCount(list) == total);
    SendMessageW(h, WM_COMMAND, 65, 0);
    CHECK(!flag(get(app.prefs, "libraryBrowser"), "subfolders") && !ListView_GetItemCount(list));
    CHECK(catalog_search(h, L"shape-box") == 1);
    key_event(search, VK_RETURN, false, false, false);
    CHECK(ListView_GetItemCount(list) == 1);
    expect_popup(L"Remove folder filter");
    SendMessageW(h, WM_COMMAND, 68, 0);
    CHECK(ListView_GetItemCount(list) == 1 && !*text(get(app.prefs, "libraryBrowser"), "folder"));
    expect_popup(L"Clear All Filters");
    SendMessageW(h, WM_COMMAND, 68, 0);
    CHECK(ListView_GetItemCount(list) == total);
    // New species and finishes may share these names. Quoting the kind and
    // ID together finds exactly one entry.
    CHECK(catalog_total("", L"quaking aspen", true) == 1);
    CHECK(catalog_search(h, L"quaking aspen") == catalog_total("", L"quaking aspen", false));
    CHECK(catalog_search(h, L"\"object stock-tr-002\"") == 1);
    show_first(h);
    CHECK(catalog_thumbnail(h) >= 0);
    expect_prompt(L"Object Credits", L"Wolfram Diestel", IDOK);
    choose_popup(list, L"Object Credits");
    CHECK(catalog_search(h, L"Scopia chandelier") == 1);
    show_first(h);
    key_event(list, VK_RETURN, false, false, false);
    CHECK(app.tool == PLACE && is(app.item, "id", "stock-sc-101"));
    command(SELECT_TOOL);
    CHECK(catalog_search(h, L"") == total);
    SendMessageW(h, WM_COMMAND, 65, 0);
    HWND sash = GetDlgItem(h, 69);
    CHECK((GetWindowLongW(sash, GWL_STYLE) & WS_VISIBLE));
    RECT before, after;
    GetClientRect(tree, &before);
    SendMessageW(sash, WM_LBUTTONDOWN, MK_LBUTTON, MAKELPARAM(4, 2));
    SendMessageW(sash, WM_MOUSEMOVE, MK_LBUTTON, MAKELPARAM(4, 26));
    SendMessageW(sash, WM_LBUTTONUP, 0, MAKELPARAM(4, 2));
    GetClientRect(tree, &after);
    CHECK(after.bottom > before.bottom + 15 && count(property(app.prefs, "libraryBrowser.sizes")) == 3);
    SendMessageW(sash, WM_LBUTTONDOWN, MK_LBUTTON, MAKELPARAM(4, 2));
    SendMessageW(sash, WM_MOUSEMOVE, MK_LBUTTON, MAKELPARAM(4, 26));
    SendMessageW(sash, WM_CANCELMODE, 0, 0);
    GetClientRect(tree, &before);
    CHECK(before.bottom == after.bottom);
    choose_popup(list, L"Show Filter Results");
    CHECK(!(GetWindowLongW(list, GWL_STYLE) & WS_VISIBLE));
    expect_popup(L"Show Filter Results");
    SendMessageW(h, WM_COMMAND, 8, 0);
    CHECK(GetWindowLongW(list, GWL_STYLE) & WS_VISIBLE);
    CHECK(folders > 40 && catalog_search(h, L"\"shape-box\" object") == 1);
    show_first(h);
    int box = catalog_thumbnail(h);
    wchar_t details[1024];
    CHECK(GetDlgItemTextW(h, 4, details, COUNT(details)) > 0 && wcsstr(details, L"Library Object"));
    key_event(list, 'D', true, false, false);
    CHECK(count(property(app.prefs, "libraryBrowser.favorites")) == 1);
    CHECK(catalog_thumbnail(h) == box);
    SendMessageW(h, WM_COMMAND, 63, 0);
    CHECK(IsDlgButtonChecked(h, 63) == BST_CHECKED && ListView_GetItemCount(list) == 1);
    CHECK(catalog_search(h, L"") == 1);
    SendMessageW(h, WM_COMMAND, 61, 0);
    CHECK(ListView_GetItemCount(list) == total && !IsDlgButtonChecked(h, 63));
    SendMessageW(h, WM_COMMAND, 62, 0);
    CHECK(ListView_GetItemCount(list) == 1 && IsDlgButtonChecked(h, 63));
    show_first(h);
    choose_popup(list, L"Show in Folder");
    CHECK(is(get(app.prefs, "libraryBrowser"), "folder", "core/Shapes") &&
          catalog_total("core/Shapes", L"", true) == 2 &&
          ListView_GetItemCount(list) == catalog_total("core/Shapes", L"", false));
    // Added door styles may join these folders. The shipped ones stay fixed.
    const wchar_t *door_path = L"path: Core Catalogs / Architectural / Doors";
    const int doors = catalog_total("core/Architectural/Doors", L"", false);
    CHECK(catalog_total("", door_path, true) == 21 &&
          catalog_total("core/Architectural/Doors", L"", true) == 21 && doors >= 21);
    CHECK(catalog_search(h, door_path) == catalog_total("", door_path, false));
    key_event(search, VK_RETURN, false, false, false);
    CHECK(!GetWindowTextLengthW(search) && ListView_GetItemCount(list) == doors);
    CHECK(catalog_search(h, L"\"door door-shaker\"") == 1);
    key_event(search, VK_RETURN, false, false, false);
    CHECK(ListView_GetItemCount(list) == 1);
    key_event(search, VK_BACK, false, false, false);
    CHECK(ListView_GetItemCount(list) == doors);
    SendMessageW(h, WM_COMMAND, 67, 0);
    CHECK(ListView_GetItemCount(list) == total);
    CHECK(catalog_search(h, L"\"door door-shaker\"") == 1);
    show_first(h);
    CHECK(catalog_thumbnail(h) != box);
    key_event(list, VK_RETURN, false, false, false);
    CHECK(is(app.style, "id", "door-shaker") && opening_tool() && num(app.tool_options, "library") == 1);
    command(SELECT_TOOL);
    CHECK(catalog_search(h, L"shape-box") == 1);
    show_first(h);
    LVITEMW old_item = {.mask = LVIF_PARAM, .iItem = 0};
    CHECK(ListView_GetItem(list, &old_item));
    NMITEMACTIVATE click = {.hdr = {list, 60, NM_CLICK}, .iItem = 0};
    SendMessageW(h, WM_NOTIFY, 60, (LPARAM)&click);
    CHECK(catalog_search(h, L"shape-cylinder") == 1);
    LVITEMW live_item = {.mask = LVIF_PARAM, .iItem = 0};
    CHECK(ListView_GetItem(list, &live_item) && live_item.lParam != old_item.lParam);
    // A notification still carrying an old row tag must not read a new item.
    wchar_t caption[512] = L"";
    NMLVGETINFOTIPW tip = {.hdr = {list, 60, LVN_GETINFOTIPW},
                           .pszText = caption, .cchTextMax = COUNT(caption), .iItem = 0};
    CHECK(ListView_SetItem(list, &old_item));
    SendMessageW(h, WM_NOTIFY, 60, (LPARAM)&tip);
    CHECK(!caption[0]);
    CHECK(ListView_SetItem(list, &live_item));
    SendMessageW(h, WM_NOTIFY, 60, (LPARAM)&tip);
    CHECK(wcsstr(caption, L"Library Object"));
    MSG event;
    CHECK(PeekMessageW(&event, h, WM_APP + 68, WM_APP + 68, PM_REMOVE));
    DispatchMessageW(&event);
    CHECK(app.tool == SELECT_TOOL);
    CHECK(catalog_search(h, L"shape-box") == 1);
    show_first(h);
    bool swapped = false;
    CHECK(SetWindowSubclass(GetDlgItem(h, 7), change_catalog_preview, 1, (DWORD_PTR)&swapped));
    NMLISTVIEW select = {.hdr = {list, 60, LVN_ITEMCHANGED}, .iItem = 0, .uChanged = LVIF_STATE, .uNewState = LVIS_SELECTED};
    SendMessageW(h, WM_NOTIFY, 60, (LPARAM)&select);
    CHECK(swapped && GetDlgItemTextW(h, 4, details, COUNT(details)) > 0 && wcsstr(details, L"Door"));
    CHECK(catalog_search(h, L"shape-box") == 1);
    show_first(h);
    SendMessageW(h, WM_NOTIFY, 60, (LPARAM)&click);
    CHECK(PeekMessageW(&event, h, WM_APP + 68, WM_APP + 68, PM_REMOVE));
    DispatchMessageW(&event);
    CHECK(app.tool == PLACE && is(app.item, "id", "shape-box"));
    place_at(v(24, 42));
    command(SELECT_TOOL);
    Json *placed = at(get(plan(), "objects"), 0);
    CHECK(is(placed, "catalogId", "shape-box"));
    select_one(placed);
    update_ui();
    CHECK(catalog_search(h, L"shape-cylinder") == 1);
    show_first(h);
    SendMessageW(h, WM_NOTIFY, 60, (LPARAM)&click);
    CHECK(!PeekMessageW(&event, h, WM_APP + 68, WM_APP + 68, PM_REMOVE));
    click.hdr.code = NM_DBLCLK;
    SendMessageW(h, WM_NOTIFY, 60, (LPARAM)&click);
    CHECK(PeekMessageW(&event, h, WM_APP + 92, WM_APP + 92, PM_REMOVE));
    expect_inspector(L"Object Properties", NULL);
    DispatchMessageW(&event);
    CHECK(is(placed, "catalogId", "shape-box"));
    click.hdr.code = NM_CLICK;
    choose_popup(list, L"Replace Selected With This");
    CHECK(is(placed, "catalogId", "shape-cylinder") && count(get(plan(), "objects")) == 1);
    command(UNDO);
    CHECK(is(at(get(plan(), "objects"), 0), "catalogId", "shape-box"));
    choose_popup(list, L"List Mode");
    CHECK((GetWindowLongW(list, GWL_STYLE) & LVS_TYPEMASK) == LVS_REPORT);
    CHECK(is(get(app.prefs, "libraryBrowser"), "mode", "list"));
    CHECK(catalog_total("", L"\"red brick\" material", true) == 1);
    CHECK(catalog_search(h, L"\"red brick\" material") == catalog_total("", L"\"red brick\" material", false));
    CHECK(catalog_search(h, L"\"material brick-red\"") == 1);
    show_first(h);
    CHECK(catalog_thumbnail(h) != box);
    expect_inspector(L"Define Material", NULL);
    choose_popup(list, L"Edit Material in Plan");
    choose_popup(list, L"Paint With This Material");
    CHECK(app.tool == PAINT_TOOL && is(paint_current(), "id", "brick-red"));
    command(SELECT_TOOL);
    SendMessageW(list, WM_MOUSEWHEEL, MAKEWPARAM(MK_CONTROL, 120), 0);
    CHECK((GetWindowLongW(list, GWL_STYLE) & LVS_TYPEMASK) == LVS_ICON);
    choose_popup(list, L"Show Folders");
    CHECK(!(GetWindowLongW(tree, GWL_STYLE) & WS_VISIBLE));
    choose_popup(list, L"Show Folders");
    CHECK((GetWindowLongW(tree, GWL_STYLE) & WS_VISIBLE) && (int)TreeView_GetCount(tree) == folders);
    CHECK(catalog_take(plan(), catalog_material(plan(), "brick-red"), "Porch"));
    refresh();
    browser_reveal(P_BROWSER, "user/Materials/Porch");
    CHECK(ListView_GetItemCount(list) == 1);
    show_first(h);
    expect_inspector(L"Define Material", edit_sample_catalog);
    choose_popup(list, L"Edit Material in User Catalog");
    CHECK(is(at(get(app.catalog, "customMaterials"), 0), "name", "Porch Brick Sample"));
    show_first(h);
    expect_prompt(L"Delete Material", L"User Catalog", IDNO);
    choose_popup(list, L"Delete from User Catalog");
    CHECK(count(get(app.catalog, "customMaterials")) == 1);
    expect_prompt(L"Delete Material", L"User Catalog", IDYES);
    choose_popup(list, L"Delete from User Catalog");
    CHECK(count(get(app.catalog, "customMaterials")) == 0 && ListView_GetItemCount(list) == total);
    CHECK(DeleteFileW(app.catalog_path));
    panel_close(P_BROWSER);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
/* Rows past the 4096 that other panels may show must still open and draw. */
static void design_catalog_commands(void) {
    command(NEW_PLAN);
    panel_reveal(P_BROWSER, "");
    HWND h = browser_control(P_BROWSER, 0), list = GetDlgItem(h, 60);
    int total = catalog_total("", L"", false), last = total - 1;
    CHECK(total > 4096 && catalog_search(h, L"") == total);
    wchar_t title[512] = L"", details[1024];
    ListView_GetItemText(list, last, 0, title, COUNT(title));
    LVITEMW first_row = {.mask = LVIF_PARAM}, last_row = {.mask = LVIF_PARAM, .iItem = last};
    CHECK(*title && ListView_GetItem(list, &first_row) && ListView_GetItem(list, &last_row) &&
          first_row.lParam != last_row.lParam);
    ListView_SetItemState(list, last, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
    CHECK(IsWindowEnabled(GetDlgItem(h, 9)) && GetDlgItemTextW(h, 4, details, COUNT(details)) > 0);
    CHECK(wcsstr(details, title));
    CHECK(row_thumbnail(h, last) >= 0);

    const char *sets[] = {"hc-case-", "hc-garden-", "hc-assembly-", "hc-part-", "x18-"};
    Json *items = get(app.lib.data, "items");
    for (int i = 0; i < COUNT(sets); i++) {
        // Enter replaces an existing selection. Each pass tests a new placement.
        select_one(NULL);
        Json *item = NULL;
        EACH (items, k)
            if (!strncmp(id(at(items, k)), sets[i], strlen(sets[i])))
                item = at(items, k);
        CHECK(item);
        // The space after the ID keeps longer IDs out of the results.
        char term[300];
        wchar_t query[300];
        snprintf(term, sizeof term, "\"object %s \"", id(item));
        wide(query, COUNT(query), term);
        CHECK(catalog_search(h, query) == 1);
        show_first(h);
        CHECK(catalog_thumbnail(h) >= 0);
        key_event(list, VK_RETURN, false, false, false);
        if (app.tool != PLACE || app.item != item)
            fprintf(stderr, "Placement of %s selected tool %d and item %s\n", id(item), app.tool, id(app.item));
        CHECK(app.tool == PLACE && app.item == item);
        int before = count(get(plan(), "objects"));
        place_at(v(60 + i * 400, 60));
        command(SELECT_TOOL);
        Json *objects = get(plan(), "objects"), *placed = at(objects, before);
        CHECK(count(objects) == before + 1 && is(placed, "catalogId", id(item)));
        CHECK(num(placed, "width") > 0 && num(placed, "height") > 0);
    }
    CHECK(catalog_search(h, L"") == total);
    panel_close(P_BROWSER);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
/* Thousands of row messages at each refill or close can stall a busy PC. */
static LRESULT CALLBACK count_row_deletions(HWND h, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR id, DWORD_PTR data) {
    if (msg == WM_NOTIFY && ((NMHDR *)lp)->code == LVN_DELETEITEM)
        ++*(int *)data;
    if (msg == WM_NCDESTROY)
        RemoveWindowSubclass(h, count_row_deletions, id);
    return DefSubclassProc(h, msg, wp, lp);
}
static void library_clear_commands(void) {
    command(NEW_PLAN);
    panel_reveal(P_BROWSER, "");
    HWND h = browser_control(P_BROWSER, 0), list = GetDlgItem(h, 60);
    int total = catalog_search(h, L""), deleted = 0;
    CHECK(total > 4096 && SetWindowSubclass(h, count_row_deletions, 613, (DWORD_PTR)&deleted));
    CHECK(catalog_search(h, L"zzzz no such item") == 0 && !deleted);
    CHECK(catalog_search(h, L"") == total && !deleted);
    /* Closing the program retires the panel before its window is destroyed. */
    dock_dispose();
    CHECK(!IsWindow(list) && !IsWindow(h));
    if (deleted)
        fprintf(stderr, "%d of %d library rows sent a message at close\n", deleted, total);
    CHECK(!deleted);
    dock_init();
    command(DOCK_RESTORE);
    command(NEW_PLAN);
    check_ui_idle();
}
#include "inventory_tests.h"
static int x18_target;
/* Rows stay in file order, and their data is the zero-based row number. */
static int x18_full_list(HWND h) {
    X18Row *rows = x18_rows();
    HWND list = GetDlgItem(h, 11);
    wchar_t label[1024], name[512];
    CHECK(GetDlgItemTextW(h, IDOK, label, COUNT(label)) && !wcscmp(label, L"Use"));
    CHECK(ListBox_GetCount(list) == X18_ENTRIES && ListBox_GetCurSel(list) == 0);
    for (int i = 0; i < X18_ENTRIES; i++) {
        CHECK(ListBox_GetTextLen(list, i) < COUNT(label) && ListBox_GetText(list, i, label) > 0);
        wide(name, COUNT(name), rows[i].field[X18_NAME]);
        if (!wcsstr(label, name) || ListBox_GetItemData(list, i) != i)
            fwprintf(stderr, L"X18 picker row %d shows '%ls', expected '%ls'\n", i, label, name);
        CHECK(wcsstr(label, name) && ListBox_GetItemData(list, i) == i);
    }
    CHECK(SetDlgItemTextW(h, 10, L"missing.x123456"));
    CHECK(!ListBox_GetCount(list) && !IsWindowEnabled(GetDlgItem(h, IDOK)));
    CHECK(SetDlgItemTextW(h, 10, L""));
    CHECK(ListBox_GetCount(list) == X18_ENTRIES && IsWindowEnabled(GetDlgItem(h, IDOK)));
    return 0;
}
static int x18_pick(HWND h) {
    char *const *row = x18_rows()[x18_target].field;
    HWND list = GetDlgItem(h, 11);
    wchar_t term[512], hint[1024];
    wide(term, COUNT(term), row[X18_NAME]);
    CHECK(SetDlgItemTextW(h, 10, term));
    int found = -1, n = ListBox_GetCount(list);
    CHECK(n > 0 && n < X18_ENTRIES);
    // Filtering must keep the original row numbers, even for equal names.
    for (int i = 0; i < n; i++)
        if (ListBox_GetItemData(list, i) == x18_target)
            found = i;
    CHECK(found >= 0 && ListBox_SetCurSel(list, found) == found);
    SendMessageW(h, WM_COMMAND, MAKEWPARAM(11, LBN_SELCHANGE), (LPARAM)list);
    CHECK(IsWindowEnabled(GetDlgItem(h, IDOK)) && GetDlgItemTextW(h, 12, hint, COUNT(hint)));
    wide(term, COUNT(term), row[X18_KIND]);
    CHECK(wcsstr(hint, term));
    wide(term, COUNT(term), row[X18_FOLDER]);
    CHECK(wcsstr(hint, term));
    return x18_target + 1;
}
static int x18_find(const char *kind, const char *name, bool last) {
    X18Row *rows = x18_rows();
    int found = -1;
    for (int i = 0; i < X18_ENTRIES && (last || found < 0); i++)
        if (SAME(rows[i].field[X18_KIND], kind) && (!name || SAME(rows[i].field[X18_NAME], name)))
            found = i;
    CHECK(found >= 0);
    return found;
}
static void x18_library_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    int cmd = command_id("tools.x18Library"), step = app.doc.current;
    CHECK(cmd > 0);
    CHECK(!(GetMenuState(GetMenu(app.main), cmd, MF_BYCOMMAND) & (MF_GRAYED | MF_DISABLED)));
    uint64_t stamp = json_stamp(0, plan());
    expect_step((DialogStep){206, L"X18 Library", NULL, x18_full_list});
    command(cmd);
    CHECK(!step_count && app.tool == SELECT_TOOL && app.doc.current == step && json_stamp(0, plan()) == stamp);

    const struct {
        const char *kind, *name;
        int source;
    } picks[] = {{"Furniture / Interior Object", NULL, LIB_OBJECT},
                 {"Cabinet Door / Drawer", NULL, LIB_OBJECT},
                 {"Fixture", NULL, LIB_OBJECT},
                 {"Electrical", NULL, LIB_OBJECT},
                 {"Millwork", NULL, LIB_OBJECT},
                 {"Hardware", NULL, LIB_OBJECT},
                 {"3D Object", NULL, LIB_OBJECT},
                 {"Object Assembly", NULL, LIB_OBJECT},
                 {"Solid", NULL, LIB_OBJECT},
                 {"Stair", NULL, LIB_OBJECT},
                 {"3D Detail Object", NULL, LIB_OBJECT},
                 {"Terrain Feature", NULL, LIB_OBJECT},
                 {"Plant", NULL, LIB_OBJECT},
                 {"Distribution Path", NULL, LIB_OBJECT},
                 {"Cabinet", NULL, LIB_OBJECT},
                 // Twelve rows share this name, so the first and last must differ.
                 {"Architectural Block", "Pot-004", LIB_OBJECT},
                 {"Door Style", NULL, LIB_STYLE},
                 {"Door / Opening", NULL, LIB_STYLE},
                 {"Window", NULL, LIB_STYLE},
                 {"Material", NULL, LIB_MATERIAL},
                 {"3D Cladding", NULL, LIB_MATERIAL},
                 {"Material Region", NULL, LIB_MATERIAL},
                 {"Backdrop", NULL, LIB_MATERIAL}};
    CHECK(x18_find("Architectural Block", "Pot-004", false) != x18_find("Architectural Block", "Pot-004", true));
    int placed = 0;
    for (int i = 0; i < COUNT(picks) * 2; i++) {
        int k = i / 2;
        x18_target = x18_find(picks[k].kind, picks[k].name, i % 2);
        char key[64];
        snprintf(key, sizeof key, "x18-%s", x18_rows()[x18_target].field[X18_UUID]);
        expect_step((DialogStep){206, L"X18 Library", NULL, x18_pick});
        command(cmd);
        CHECK(!step_count);
        bool chosen = picks[k].source == LIB_OBJECT  ? app.tool == PLACE && is(app.item, "id", key)
                      : picks[k].source == LIB_STYLE ? opening_tool() && is(app.style, "id", key)
                                                     : app.tool == PAINT_TOOL && is(paint_current(), "id", key);
        if (!chosen)
            fprintf(stderr, "X18 row %d (%s) did not select %s\n", x18_target + 1, picks[k].kind, key);
        CHECK(chosen && count(get(plan(), "objects")) == placed);
        // Wall and ceiling items may need a host, so only select those here.
        if (picks[k].source == LIB_OBJECT && is(app.item, "mount", "floor")) {
            place_at(v(60 + placed * 500, 60));
            command(SELECT_TOOL);
            Json *objects = get(plan(), "objects"), *o = at(objects, placed);
            CHECK(count(objects) == ++placed && is(o, "catalogId", key));
            CHECK(num(o, "width") > 0 && num(o, "depth") > 0 && num(o, "height") > 0);
            select_one(NULL);
        }
        command(SELECT_TOOL);
    }
    CHECK(placed > 0);
    command(UNDO);
    CHECK(count(get(plan(), "objects")) == placed - 1);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}

static void x18_detail_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    int cmd = command_id("tools.x18Library");
    CHECK(cmd > 0);
    x18_target = x18_find("Molding", NULL, true);
    char profile[64];
    snprintf(profile, sizeof profile, "x18-%s", x18_rows()[x18_target].field[X18_UUID]);
    expect_step((DialogStep){206, L"X18 Library", NULL, x18_pick});
    expect_choice(L"Use Molding", L"Draw a closed molding");
    command(cmd);
    CHECK(!step_count && app.tool == RECT_TOOL && app.variant == MOLD_PATH &&
          is(app.tool_options, "profile", profile));
    CHECK(molding_draw(v(20, 20), v(120, 120)));
    Json *path = at(get(plan(), "moldingPolylines"), 0);
    CHECK(path && flag(path, "closed") && is(at(get(path, "items"), 0), "profile", profile));
    command(SELECT_TOOL);
    command(UNDO);
    CHECK(!count(get(plan(), "moldingPolylines")));
    // Two instances share one editable definition. Undo each placement
    // separately, then undo the original addition to the detail manager.
    x18_target = x18_find("CAD Block", "WALL INT. TYP.", false);
    for (int i = 0; i < 2; i++) {
        expect_step((DialogStep){206, L"X18 Library", NULL, x18_pick});
        command(cmd);
        CHECK(!step_count && app.variant == CAD_INSERT_BLOCK && cad_block_click(v(40 + i * 200, 80)));
        Json *defs = get(plan(), "cadBlockDefs"), *blocks = get(plan(), "cadBlocks");
        CHECK(count(defs) == 1 && count(get(at(defs, 0), "shapes")) > 0);
        CHECK(count(blocks) == i + 1 && is(at(blocks, i), "def", id(at(defs, 0))));
    }
    command(UNDO);
    CHECK(count(get(plan(), "cadBlocks")) == 1);
    command(UNDO);
    CHECK(!count(get(plan(), "cadBlocks")) && count(get(plan(), "cadBlockDefs")) == 1);
    command(UNDO);
    CHECK(!count(get(plan(), "cadBlockDefs")));
    x18_target = x18_find("Macro", "Nails 1", false);
    int fields = count(get(settings(plan()), "textMacros"));
    for (int i = 0; i < 2; i++) {
        expect_step((DialogStep){206, L"X18 Library", NULL, x18_pick});
        command(cmd);
        CHECK(!step_count && count(get(plan(), "annotations")) == i + 1);
        CHECK(count(get(settings(plan()), "textMacros")) == fields + 1);
        CHECK(strstr(text(app.sel, "text"), "%x18.") != NULL);
    }
    command(UNDO);
    CHECK(count(get(plan(), "annotations")) == 1);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static void project_select(const char *path, const char *key, const wchar_t *description, bool open) {
    char full[1024];
    snprintf(full, sizeof full, "%s%s%s", path, *key ? "/" : "", key);
    browser_reveal(P_PROJECT, full);
    HWND h = browser_control(P_PROJECT, 0), tree = GetDlgItem(h, 2);
    HTREEITEM row = TreeView_GetSelection(tree);
    CHECK(row);
    if (!!(TreeView_GetItemState(tree, row, TVIS_BOLD) & TVIS_BOLD) != open) {
        fprintf(stderr, "FAILED wrong open state for %s expected %d, active %s, workspace %d\n", full, open,
                text(plan(), "activeLayerSet"), workspace_active() != NULL);
        exit(1);
    }
    wchar_t detail[2048];
    CHECK(GetDlgItemTextW(h, 4, detail, COUNT(detail)) && wcsstr(detail, description));
}
static int missing_layout_set(HWND h) {
    inspector_page(h, L"Item");
    wchar_t value[128];
    CHECK(GetDlgItemTextW(h, 304, value, COUNT(value)) && wcsstr(value, L"Deleted layer set"));
    inspector_choose(h, 4, L"Active layer set");
    return IDOK;
}
/* Replace the inactive saved view without changing the drawing revision.
   Neither a matching ID nor identical contents authorize the old dialog. */
static void replace_browser_camera(void) {
    Json *cameras = get(plan(), "cameras"), *old = at(cameras, 0);
    CHECK(old && !selected(old) && current_camera() != old);
    cameras->child[0] = copy(old);
    drop(old);
}
static int replace_while_renaming_camera(HWND h) {
    replace_browser_camera();
    return name_set(h);
}
static LRESULT CALLBACK redirect_project_search(HWND h, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR tag,
                                                DWORD_PTR data) {
    (void)data;
    if (msg != WM_SETTEXT)
        return DefSubclassProc(h, msg, wp, lp);
    CHECK(RemoveWindowSubclass(h, redirect_project_search, tag));
    LRESULT result = DefSubclassProc(h, msg, wp, lp);
    browser_reveal(P_PROJECT, "doc");
    return result;
}
static LRESULT CALLBACK intercept_browser_key(HWND h, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR tag,
                                             DWORD_PTR data) {
    if (msg != WM_GETTEXTLENGTH)
        return DefSubclassProc(h, msg, wp, lp);
    CHECK(RemoveWindowSubclass(h, intercept_browser_key, tag));
    LRESULT length = DefSubclassProc(h, msg, wp, lp);
    ((MSG *)data)->hwnd = NULL;
    if (tag == 612)
        panel_close(P_PROJECT);
    return length;
}
static void browser_key_reentry(void) {
    HWND search = browser_control(P_PROJECT, 1);
    CHECK(!browser_input(NULL) && !dock_input(NULL));
    MSG key = {.hwnd = search, .message = WM_KEYDOWN, .wParam = VK_ESCAPE};
    CHECK(SetWindowTextW(search, L"Kitchen"));
    CHECK(SetWindowSubclass(search, intercept_browser_key, 611, (DWORD_PTR)&key));
    CHECK(browser_input(&key) && !key.hwnd);
    CHECK(GetWindowTextLengthW(search) == 0);
    key.hwnd = search;
    CHECK(SetWindowTextW(search, L"Room"));
    CHECK(SetWindowSubclass(search, intercept_browser_key, 612, (DWORD_PTR)&key));
    CHECK(dock_input(&key) && !key.hwnd);
    CHECK(!panel_visible(P_PROJECT) && GetWindowTextLengthW(search) == 4);
    panel(P_PROJECT);
    CHECK(panel_visible(P_PROJECT) && SetWindowTextW(search, L""));
}
static void project_commands(void) {
    command(NEW_PLAN);
    Json *p = plan(), *lower = floor_data(), *upper = add_level(p, NULL, false);
    CHECK(upper && count(get(p, "levels")) == 2);
    Json *first = new_camera(p, lower, CAM_PLACE, v(32, 8), v(100, 40), &app.faces, 1);
    Json *second = new_camera(p, upper, CAM_PLACE, v(64, 20), v(10, 120), &app.faces, 1);
    CHECK(first && second && *id(first) && *id(second));
    setstr(first, "name", "Back porch");
    setstr(second, "name", "Bedroom");
    char first_id[512], upper_id[512], current_set[512];
    snprintf(first_id, sizeof first_id, "%s", id(first));
    snprintf(upper_id, sizeof upper_id, "%s", id(upper));
    snprintf(current_set, sizeof current_set, "%s", text(p, "activeLayerSet"));
    changed(true);
    panel(P_PROJECT);
    HWND tree = browser_control(P_PROJECT, 2);
    CHECK(tree && panel_visible(P_PROJECT));
    browser_key_reentry();
    CHECK(SetWindowSubclass(browser_control(P_PROJECT, 1), redirect_project_search, 482, 0));
    browser_reveal(P_PROJECT, "doc/schedules/door-schedule");
    wchar_t redirected[2048];
    CHECK(GetWindowTextW(browser_control(P_PROJECT, 4), redirected, COUNT(redirected)) &&
          wcsstr(redirected, L"Floors  2"));
    project_select("doc", "", L"Floors  2", true);
    project_select("doc/floors", id(lower), L"Rooms  0", true);
    project_select("doc/schedules", "door-schedule", L"Qty", false);
    project_select("doc/cameras", first_id, L"Perspective", false);
    choose_popup(tree, L"Open View");
    CHECK(view_count() == 2 && current_camera() == first);
    project_select("doc/cameras", id(second), L"field of view", false);
    key_event(tree, VK_RETURN, false, false, false);
    int slot = view_active();
    CHECK(current_camera() == second && slot == saved_camera_slot(id(second)) && app.level == 1);
    project_select("doc/cameras", first_id, L"Back porch", true);
    expect_inspector(L"Specification", NULL);
    choose_popup(tree, L"Edit View");
    int before = app.doc.current;
    before_popup_answer = replace_browser_camera;
    choose_popup(tree, L"Delete");
    CHECK(!before_popup_answer && app.doc.current == before && current_camera() == second);
    CHECK(view_count() == 3 && find_id(get(p, "cameras"), first_id));
    expect_inspector(L"Rename View", replace_while_renaming_camera);
    key_event(tree, VK_F2, false, false, false);
    first = find_id(get(p, "cameras"), first_id);
    CHECK(!step_count && is(first, "name", "Back porch") && app.doc.current == before);
    before_prompt_answer = replace_browser_camera;
    expect_prompt(L"Delete View", L"Back porch", IDYES);
    key_event(tree, VK_DELETE, false, false, false);
    first = find_id(get(p, "cameras"), first_id);
    CHECK(!before_prompt_answer && is(first, "name", "Back porch") && app.doc.current == before);
    CHECK(view_count() == 3 && saved_camera_slot(first_id) > 0 && current_camera() == second);
    expect_inspector(L"Rename View", name_set);
    choose_popup(tree, L"Rename");
    CHECK(!step_count && is(first, "name", "Permit set") && current_camera() == second);
    choose_popup(tree, L"Close View");
    CHECK(view_count() == 2 && view_active() == slot && saved_camera_slot(first_id) < 0);
    project_select("doc/cameras", first_id, L"Permit set", false);
    choose_popup(tree, L"Find in Plan");
    CHECK(app.level == 0 && app.sel == first && view_active() == 0 && app.tool == SELECT_TOOL);
    project_select("doc/cameras", first_id, L"Permit set", false);
    choose_popup(tree, L"Open View");
    CHECK(view_count() == 3 && current_camera() == first);
    project_select("doc/cameras", first_id, L"Permit set", true);
    expect_prompt(L"Delete View", L"Permit set", IDNO);
    key_event(tree, VK_DELETE, false, false, false);
    CHECK(current_camera() == first && view_count() == 3);
    expect_prompt(L"Delete View", L"Permit set", IDYES);
    choose_popup(tree, L"Delete");
    CHECK(view_count() == 2 && !find_id(get(p, "cameras"), first_id) && !app.sel);
    command(UNDO);
    CHECK(find_id(get(plan(), "cameras"), first_id));
    command(VIEW_CLOSE_ALL);
    project_select("doc/floors", upper_id, L"Floor 2", false);
    expect_inspector(NULL, NULL);
    choose_popup(tree, L"Floor Defaults");
    CHECK(!step_count && SAME(level_id(), upper_id));
    expect_prompt(L"Delete Current Floor", NULL, IDYES);
    choose_popup(tree, L"Delete Floor");
    CHECK(app.level == 0 && count(get(plan(), "levels")) == 1 && count(get(plan(), "cameras")) == 1);
    project_select("doc/floors", level_id(), L"Floor 1", true);
    key_event(tree, VK_DELETE, false, false, false);
    CHECK(count(get(plan(), "levels")) == 1);
    command(SHEETS);
    expect_inspector(NULL, send_layer_plan);
    command(LY_PLAN);
    CHECK(is(drawing(0), "layerSetId", "electrical-plan"));
    command(LY_AFTER);
    CHECK(page(1));
    char pid[512], second_page[512];
    snprintf(pid, sizeof pid, "%s", id(page(0)));
    snprintf(second_page, sizeof second_page, "%s", id(page(1)));
    project_select("doc/planviews", "electrical-plan", L"Electrical Plan", false);
    expect_inspector(L"Saved Plan View", name_renamed_set);
    key_event(tree, VK_F2, false, false, false);
    CHECK(is(find_id(get(plan(), "layerSets"), "electrical-plan"), "name", "Shop plans"));
    CHECK(is(plan(), "activeLayerSet", current_set));
    int pos = app.doc.current;
    expect_prompt(L"Delete View", L"Shop plans", IDYES);
    choose_popup(tree, L"Delete");
    CHECK(!find_id(get(plan(), "layerSets"), "electrical-plan") && is(plan(), "activeLayerSet", current_set));
    CHECK(app.doc.current == pos && is(drawing(0), "layerSetId", "electrical-plan"));
    command(UNDO);
    CHECK(!page(1) && is(drawing(0), "layerSetId", "electrical-plan"));
    command(REDO);
    CHECK(page(1) && !find_id(get(plan(), "layerSets"), "electrical-plan"));
    CHECK(ListBox_GetCurSel(GetDlgItem(workspace_find(SHEETS), 10)) == 1);
    project_select("layout/pages", pid, L"Used page", true);
    command(LY_NEXT);
    project_select("layout/pages", pid, L"Used page", false);
    choose_popup(tree, L"Show Page");
    HWND sheets = workspace_find(SHEETS);
    CHECK(sheets && ListBox_GetCurSel(GetDlgItem(sheets, 10)) == 1);
    project_select("layout/pages", pid, L"Items  1", true);
    HWND items = GetDlgItem(sheets, 11);
    ListBox_SetSel(items, TRUE, 0);
    SendMessageW(sheets, WM_COMMAND, MAKEWPARAM(11, LBN_SELCHANGE), (LPARAM)items);
    expect_inspector(L"Layout Item", missing_layout_set);
    SendMessageW(sheets, WM_COMMAND, MAKEWPARAM(11, LBN_DBLCLK), (LPARAM)items);
    CHECK(!step_count && !*text(drawing(0), "layerSetId"));
    project_select("layout/pages", second_page, L"Blank page", false);
    expect_prompt(L"Remove Page", NULL, IDYES);
    choose_popup(tree, L"Delete");
    CHECK(!page(1));
    CHECK(SAME(id(page(0)), pid));
    CHECK(is(drawing(0), "layerSetId", ""));
    project_select("layout/pages", pid, L"Items  1", true);
    choose_popup(tree, L"Close View");
    CHECK(!workspace_find(SHEETS));
    char list[64];
    snprintf(list, sizeof list, "cmd:%d", ESTIMATE);
    project_select(list, "", L"Materials List", false);
    choose_popup(tree, L"Open View");
    CHECK(workspace_find(ESTIMATE));
    project_select(list, "", L"Materials List", true);
    choose_popup(tree, L"Close View");
    CHECK(!workspace_find(ESTIMATE));
    project_select("doc/planviews", "roof-plan", L"Roof Plan", false);
    choose_popup(tree, L"Open View");
    CHECK(is(plan(), "activeLayerSet", "roof-plan") && !view_active());
    panel_close(P_PROJECT);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static void posted_command(int expected) {
    MSG event;
    CHECK(PeekMessageW(&event, app.main, WM_COMMAND, WM_COMMAND, PM_REMOVE));
    if (event.hwnd != app.main || LOWORD(event.wParam) != expected)
        fprintf(stderr, "Expected command %d. Received %u for %s window\n", expected,
                (unsigned)LOWORD(event.wParam), event.hwnd == app.main ? "main" : "child");
    CHECK(event.hwnd == app.main && LOWORD(event.wParam) == expected);
    DispatchMessageW(&event);
    CHECK(!IsWindowVisible(app.main));
}
static void child_click(HWND list, int i, bool twice) {
    NMITEMACTIVATE click = {.hdr = {list, (UINT_PTR)GetDlgCtrlID(list), twice ? NM_DBLCLK : NM_CLICK},
                            .iItem = i};
    SendMessageW(GetParent(list), WM_NOTIFY, click.hdr.idFrom, (LPARAM)&click);
}
static int cancel_wall_defaults(HWND h) {
    inspector_page(h, L"Walls");
    return IDCANCEL;
}
static LRESULT CALLBACK change_palette_on_rebuild(HWND list, UINT msg, WPARAM wp, LPARAM lp,
                                                 UINT_PTR token, DWORD_PTR data) {
    if (msg == LVM_DELETEALLITEMS) {
        CHECK(RemoveWindowSubclass(list, change_palette_on_rebuild, token));
        *(bool *)data = true;
        child_click(list, 0, false);
        setstr(app.prefs, "paletteFamily", "family.cad");
        browser_refresh(P_PALETTE, true);
    }
    return DefSubclassProc(list, msg, wp, lp);
}
static void palette_commands(void) {
    command(NEW_PLAN);
    command(BAR_PALETTE);
    HWND h = browser_control(P_PALETTE, 0), list = GetDlgItem(h, 74), tree = GetDlgItem(h, 2);
    CHECK(list && tree && panel_visible(P_PALETTE));
    choose_popup(list, L"Wall");
    CHECK(ListView_GetItemCount(list) == 21 && (GetWindowLongW(list, GWL_STYLE) & LVS_TYPEMASK) == LVS_ICON);
    CHECK(!(GetWindowLongW(tree, GWL_STYLE) & WS_VISIBLE));
    HIMAGELIST icons = ListView_GetImageList(list, LVSIL_NORMAL);
    int w = 0, h0 = 0;
    CHECK(icons && ImageList_GetImageCount(icons) == 21 && ImageList_GetIconSize(icons, &w, &h0) && w == 24 &&
          h0 == 24);
    RECT a, b;
    CHECK(ListView_GetItemRect(list, 0, &a, LVIR_ICON) && ListView_GetItemRect(list, 1, &b, LVIR_ICON));
    CHECK(b.left > a.left && a.top == b.top && b.left >= a.right);
    wchar_t buf[512] = L"";
    NMLVGETINFOTIPW tip = {
        .hdr = {list, 74, LVN_GETINFOTIPW}, .pszText = buf, .cchTextMax = COUNT(buf), .iItem = 0};
    SendMessageW(h, WM_NOTIFY, 74, (LPARAM)&tip);
    CHECK(wcsstr(buf, L"Straight Exterior Wall"));
    wchar_t limited[5] = L"xxxx";
    tip.cchTextMax = 3;
    tip.pszText = limited;
    SendMessageW(h, WM_NOTIFY, 74, (LPARAM)&tip);
    CHECK(!wcscmp(limited, L"St") && limited[3] == L'x');
    tip.iItem = -1;
    SendMessageW(h, WM_NOTIFY, 74, (LPARAM)&tip);
    CHECK(!limited[0] && limited[3] == L'x');
    bool nested = false;
    CHECK(SetWindowSubclass(list, change_palette_on_rebuild, 612, (DWORD_PTR)&nested));
    choose_popup(list, L"Door");
    CHECK(nested && is(app.prefs, "paletteFamily", "family.cad") && ListView_GetItemCount(list) == 14);
    icons = ListView_GetImageList(list, LVSIL_NORMAL);
    CHECK(icons && ImageList_GetImageCount(icons) == 14);
    MSG stray;
    CHECK(!PeekMessageW(&stray, app.main, WM_COMMAND, WM_COMMAND, PM_NOREMOVE));
    choose_popup(list, L"Wall");
    CHECK(ListView_GetItemCount(list) == 21);
    child_click(list, 1, false);
    posted_command(INTERIOR);
    CHECK(app.tool == INTERIOR && ListView_GetNextItem(list, -1, LVNI_SELECTED) == 1);
    CHECK(is(get(app.prefs, "lastChildTools"), "family.wall", "interior-wall"));
    expect_inspector(NULL, cancel_wall_defaults);
    child_click(list, 1, true);
    posted_command(WALL_DEFAULTS);
    CHECK(!step_count);
    choose_popup(list, L"List View");
    CHECK(is(get(app.prefs, "toolPalette"), "view", "list") &&
          (GetWindowLongW(list, GWL_STYLE) & LVS_TYPEMASK) == LVS_REPORT);
    CHECK(ListView_GetItemRect(list, 0, &a, LVIR_ICON) && ListView_GetItemRect(list, 1, &b, LVIR_ICON) &&
          b.top > a.top);
    CHECK(ListView_GetImageList(list, LVSIL_SMALL));
    ListView_GetItemText(list, 0, 0, buf, COUNT(buf));
    CHECK(!wcscmp(buf, L"Straight Exterior Wall"));
    choose_popup(list, L"Maintain Width");
    CHECK(!flag(get(app.prefs, "toolPalette"), "keepWidth"));
    choose_popup(list, L"CAD");
    CHECK(is(app.prefs, "paletteFamily", "family.cad") && ListView_GetItemCount(list) == 14);
    GetClientRect(h, &a);
    CHECK(a.right >= 220 && a.right <= 230);
    ListView_SetItemState(list, 0, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
    key_event(list, VK_RETURN, false, false, false);
    posted_command(LINE_TOOL);
    CHECK(app.tool == LINE_TOOL);
    choose_popup(list, L"Grid View");
    GetClientRect(h, &b);
    CHECK(b.right < a.right && b.right >= 160);
    choose_popup(list, L"Maintain Width");
    choose_popup(list, L"Door");
    GetClientRect(h, &a);
    CHECK(a.right == b.right && ListView_GetItemCount(list) == 9);
    command(INTERIOR);
    CHECK(ListView_GetItemCount(list) == 21);
    GetClientRect(h, &b);
    CHECK(a.right == b.right);
    choose_popup(list, L"Fit Palette");
    GetClientRect(h, &b);
    CHECK(b.right > a.right && b.right <= 182);
    SetDlgItemTextW(h, 1, L"Straight Exterior Wall");
    SendMessageW(h, WM_TIMER, 1, 0);
    CHECK((GetWindowLongW(tree, GWL_STYLE) & WS_VISIBLE) && TreeView_GetCount(tree) >= 2);
    CHECK(!(GetWindowLongW(list, GWL_STYLE) & WS_VISIBLE));
    SetDlgItemTextW(h, 1, L"");
    SendMessageW(h, WM_TIMER, 1, 0);
    CHECK((GetWindowLongW(list, GWL_STYLE) & WS_VISIBLE));
    command(SHEETS);
    CHECK(ListView_GetItemCount(list) == 8 && GetDlgItemTextW(h, 10, buf, COUNT(buf)) &&
          wcsstr(buf, L"Layout"));
    child_click(list, 1, false);
    posted_command(LY_LINE);
    CHECK(ComboBox_GetCurSel(GetDlgItem(workspace_find(SHEETS), 35)) == LY_LINE - LY_TEXT + 1);
    command(ESTIMATE);
    CHECK(workspace_find(ESTIMATE) && !ListView_GetItemCount(list) &&
          !(GetWindowLongW(list, GWL_STYLE) & WS_VISIBLE));
    CHECK(GetDlgItemTextW(h, 4, buf, COUNT(buf)) && wcsstr(buf, L"Materials List"));
    command(VIEW_CLOSE_ALL);
    CHECK(ListView_GetItemCount(list) == 21);
    command(BAR_DROPDOWN);
    CHECK(!panel_visible(P_PALETTE));
    command(BAR_PALETTE);
    CHECK(panel_visible(P_PALETTE));
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static int turn_off_undo(HWND h) {
    inspector_page(h, L"General");
    wchar_t label[64];
    CHECK(GetDlgItemTextW(h, 306, label, COUNT(label)) && !wcscmp(label, L"Check for Updates"));
    CHECK(IsDlgButtonChecked(h, 305) == BST_CHECKED);
    CHECK(CheckDlgButton(h, 305, BST_UNCHECKED));
    CHECK(IsDlgButtonChecked(h, 304) == BST_CHECKED);
    CHECK(CheckDlgButton(h, 304, BST_UNCHECKED));
    CHECK(IsDlgButtonChecked(h, 301) == BST_CHECKED);
    CHECK(CheckDlgButton(h, 301, BST_UNCHECKED));
    return IDOK;
}
static int turn_on_undo(HWND h) {
    inspector_page(h, L"General");
    CHECK(IsDlgButtonChecked(h, 305) == BST_UNCHECKED);
    CHECK(IsWindowEnabled(GetDlgItem(h, 306)));
    wchar_t status_text[128];
    SetWindowTextW(app.status, L"");
    SendDlgItemMessageW(h, 306, BM_CLICK, 0, 0);
    CHECK(GetWindowTextW(app.status, status_text, COUNT(status_text)) &&
          wcsstr(status_text, L"Checking for HomeCraft updates"));
    CHECK(IsDlgButtonChecked(h, 304) == BST_UNCHECKED);
    CHECK(CheckDlgButton(h, 304, BST_CHECKED));
    CHECK(IsDlgButtonChecked(h, 301) == BST_UNCHECKED);
    CHECK(CheckDlgButton(h, 301, BST_CHECKED));
    inspector_change(h, 2, L"2");
    return IDOK;
}
static int branch_during_history(HWND h) {
    CHECK(!app.doc.current && SendDlgItemMessageW(h, 11, LB_GETCOUNT, 0, 0) == 3);
    setnum(plan(), "step", 42);
    CHECK(commit_action(&app.doc, "Edit while history is open"));
    CHECK(app.doc.current == 1 && app.doc.last == 1);
    return 1; // Step zero is still valid, but the old dialog is stale.
}
static int trim_during_history(HWND h) {
    CHECK(app.doc.current == 2 && SendDlgItemMessageW(h, 11, LB_GETCOUNT, 0, 0) == 3);
    history_limit(&app.doc, 1);
    CHECK(app.doc.current == 1 && app.doc.last == 1);
    return 1; // Trimming moved the entries without changing the revision.
}
static HWND interrupted_history;
static LRESULT CALLBACK reject_history_tree(int code, WPARAM wp, LPARAM lp) {
    if (code == HCBT_CREATEWND) {
        CREATESTRUCTW *create = ((CBT_CREATEWNDW *)lp)->lpcs;
        HWND host = browser_control(P_HISTORY, 0);
        if (host && create->hwndParent == host && (INT_PTR)create->hMenu == 2) {
            interrupted_history = host;
            return 1;
        }
    }
    return CallNextHookEx(NULL, code, wp, lp);
}
static LRESULT CALLBACK nested_panel_resize(HWND h, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR tag,
                                             DWORD_PTR data) {
    if (msg == WM_WINDOWPOSCHANGED) {
        CHECK(RemoveWindowSubclass(h, nested_panel_resize, tag));
        *(bool *)data = true;
        CHECK(MoveWindow(GetParent(h), 17, 21, ui_px(223), ui_px(232), FALSE));
    }
    return DefSubclassProc(h, msg, wp, lp);
}
static void resize_history(HWND h) {
    RECT before;
    CHECK(GetWindowRect(h, &before));
    MapWindowPoints(NULL, GetParent(h), (POINT *)&before, 2);
    bool fired = false;
    CHECK(SetWindowSubclass(GetDlgItem(h, 1), nested_panel_resize, 803, (DWORD_PTR)&fired));
    CHECK(MoveWindow(h, 9, 15, ui_px(675), ui_px(620), FALSE));
    RECT more, host;
    CHECK(fired && GetClientRect(h, &host) && GetWindowRect(GetDlgItem(h, 8), &more));
    MapWindowPoints(NULL, h, (POINT *)&more, 2);
    CHECK(host.right == ui_px(223) && more.left == ui_px(ui_units(host.right) - 29));
    browser_position(P_HISTORY, before, true);
}
static void history_commands(void) {
    command(NEW_PLAN);
    HWND previous = browser_control(P_HISTORY, 0);
    if (previous)
        CHECK(DestroyWindow(previous));
    CHECK(!browser_control(P_HISTORY, 0));
    interrupted_history = NULL;
    HHOOK previous_hook = SetWindowsHookExW(WH_CBT, reject_history_tree, NULL, GetCurrentThreadId());
    CHECK(previous_hook);
    browser_init(P_HISTORY, app.main);
    CHECK(UnhookWindowsHookEx(previous_hook));
    CHECK(interrupted_history && !IsWindow(interrupted_history) && !browser_control(P_HISTORY, 0));
    browser_init(P_HISTORY, app.main);
    HWND retry = browser_control(P_HISTORY, 0);
    CHECK(retry && GetDlgItem(retry, 2));
    CHECK(DestroyWindow(retry) && !browser_control(P_HISTORY, 0));
    panel(P_HISTORY);
    HWND h = browser_control(P_HISTORY, 0), tree = GetDlgItem(h, 2);
    resize_history(h);
    CHECK(tree && !IsWindowEnabled(GetDlgItem(h, 5)) && !IsWindowEnabled(GetDlgItem(h, 9)));
    CHECK(wall_add(plan(), level_id(), v(0, 0), v(144, 0), 6, "wall"));
    changed(true);
    CHECK(IsWindowEnabled(GetDlgItem(h, 5)) && !IsWindowEnabled(GetDlgItem(h, 9)));
    CHECK(strlen(app.doc.history[app.doc.current].time_label) == 8);
    mark_saved(&app.doc);
    key_event(app.canvas, 'A', true, false, false);
    CHECK(app.sel);
    key_event(app.canvas, VK_BACK, false, false, false);
    CHECK(!app.sel && !count(get(plan(), "walls")) && dirty(&app.doc));
    SendMessageW(h, WM_COMMAND, 5, 0);
    CHECK(count(get(plan(), "walls")) == 1 && !dirty(&app.doc) && IsWindowEnabled(GetDlgItem(h, 9)));
    SendMessageW(h, WM_COMMAND, 9, 0);
    CHECK(!count(get(plan(), "walls")) && dirty(&app.doc));
    key_event(tree, VK_UP, false, false, false);
    CHECK(count(get(plan(), "walls")) == 1 && !dirty(&app.doc));
    key_event(tree, VK_DOWN, false, false, false);
    CHECK(!count(get(plan(), "walls")) && dirty(&app.doc));
    command(UNDO);
    uint64_t stamp = json_stamp(0, plan());
    expect_inspector(L"Preferences", turn_off_undo);
    command(PREFERENCES);
    CHECK(!step_count && !app.doc.current && !app.doc.last && !app.doc.max_undos);
    CHECK(!dirty(&app.doc) && stamp == json_stamp(0, plan()) && count(get(plan(), "walls")) == 1);
    CHECK(!IsWindowEnabled(GetDlgItem(h, 5)) && !IsWindowEnabled(GetDlgItem(h, 9)));
    command(UNITS_MENU + MM);
    CHECK(units(plan()) == MM && !app.doc.current && !app.doc.last && dirty(&app.doc));
    command(UNDO);
    CHECK(units(plan()) == MM && strstr(app.doc.history[0].json, "\"mm\""));
    Json *saved = read_plan(app.preferences_path);
    CHECK(saved && !option(saved, "undoEnabled", true) && !option(saved, "checkForUpdates", true));
    CHECK(!option(saved, "checkUpdatesOnStartup", true));
    drop(saved);
    CHECK(command_id("help.checkUpdates") == CHECK_UPDATES);
    CHECK(!(GetMenuState(GetMenu(app.main), CHECK_UPDATES, MF_BYCOMMAND) & (MF_GRAYED | MF_DISABLED)));
    command(CHECK_UPDATES);
    wchar_t status_text[128];
    CHECK(GetWindowTextW(app.status, status_text, COUNT(status_text)) &&
          wcsstr(status_text, L"Checking for HomeCraft updates"));
    V center = app.center;
    key_event(app.canvas, VK_RIGHT, false, false, false);
    CHECK(fabs(app.center.x - center.x - 300. / 25.4) < 1e-5 && fabs(app.center.y - center.y) < 1e-5);
    stamp = json_stamp(0, plan());
    expect_inspector(L"Preferences", turn_on_undo);
    command(PREFERENCES);
    CHECK(!step_count && app.doc.max_undos == 2 && !app.doc.last && dirty(&app.doc));
    CHECK(flag(app.prefs, "checkForUpdates"));
    CHECK(!option(app.prefs, "checkUpdatesOnStartup", true));
    CHECK(!get(app.prefs, "_checkUpdates"));
    CHECK(stamp == json_stamp(0, plan()));
    for (int n = 0; n < 4; n++) {
        setnum(plan(), "step", n);
        changed(true);
    }
    CHECK(app.doc.current == 2 && app.doc.last == 2 && TreeView_GetCount(tree) == 3);
    command(UNDO);
    command(UNDO);
    command(UNDO);
    CHECK(!app.doc.current && num(plan(), "step") == 1);
    expect_step((DialogStep){206, L"Undo History", NULL, branch_during_history});
    command(ACTION_HISTORY);
    CHECK(!step_count && app.doc.current == 1 && num(plan(), "step") == 42);
    setnum(plan(), "step", 43);
    changed(true);
    expect_step((DialogStep){206, L"Undo History", NULL, trim_during_history});
    command(ACTION_HISTORY);
    CHECK(!step_count && app.doc.current == 1 && num(plan(), "step") == 43);
    unset(app.prefs, "maxUndos");
    preferences_apply();
    panel_close(P_HISTORY);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static void key_select(HWND h, const wchar_t *name) {
    HWND list = GetDlgItem(h, 10);
    int pos = grid_row(h, L"Command", name);
    ListView_SetItemState(list, -1, 0, LVIS_SELECTED | LVIS_FOCUSED);
    ListView_SetItemState(list, pos, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
    CHECK(IsWindowEnabled(GetDlgItem(h, 14)));
}
static HWND shortcuts_under_test;
static int keys_invalid(HWND h) {
    HWND parent = shortcuts_under_test;
    CHECK(parent && GetDlgItem(parent, 14));
    // The modal edit pins the selection and ignores reentrant edit and reset requests.
    CHECK(!SendMessageW(parent, WM_COMMAND, 14, 0));
    CHECK(!SendMessageW(parent, WM_COMMAND, 16, 0));
    inspector_page(h, L"Shortcut");
    inspector_change(h, 0, L"Alt+F4");
    return IDOK;
}
static int keys_shared(HWND h) {
    inspector_page(h, L"Shortcut");
    inspector_change(h, 0, L"Shift+Ctrl+M | F11 | ctrl+shift+m");
    return IDOK;
}
static int keys_override(HWND h) {
    inspector_page(h, L"Shortcut");
    inspector_change(h, 0, L"Shift+E");
    return IDOK;
}
static int keys_clear(HWND h) {
    inspector_page(h, L"Shortcut");
    inspector_change(h, 0, L"");
    return IDOK;
}
static int custom_keys(HWND h) {
    HWND list = GetDlgItem(h, 10);
    int initial = ListView_GetItemCount(list);
    CHECK(initial > 105 && initial < 200);
    SetDlgItemTextW(h, 11, L"Walkthrough");
    CHECK(grid_row(h, L"Shortcut", L"W A S D / Arrows") >= 0);
    int movement = grid_row(h, L"Shortcut", L"W A S D / Arrows");
    ListView_SetItemState(list, -1, 0, LVIS_SELECTED | LVIS_FOCUSED);
    ListView_SetItemState(list, movement, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
    CHECK(!IsWindowEnabled(GetDlgItem(h, 14)));
    SetDlgItemTextW(h, 11, L"");
    CHECK(ListView_GetItemCount(list) == initial);
    CHECK(grid_row(h, L"Shortcut", L"Shift+N / PageUp") >= 0);
    combo_select(h, 12, 1);
    CHECK(ListView_GetItemCount(list) < initial);
    key_select(h, L"Wall");
    NMLISTVIEW sort = {.hdr = {list, 10, LVN_COLUMNCLICK}, .iSubItem = 1};
    SendMessageW(h, WM_NOTIFY, 10, (LPARAM)&sort);
    CHECK(ListView_GetNextItem(list, -1, LVNI_SELECTED) == grid_row(h, L"Command", L"Wall"));
    SendMessageW(h, WM_NOTIFY, 10, (LPARAM)&sort);
    CHECK(ListView_GetNextItem(list, -1, LVNI_SELECTED) == grid_row(h, L"Command", L"Wall"));
    sort.iSubItem = 4;
    CHECK(!SendMessageW(h, WM_NOTIFY, 10, (LPARAM)&sort));
    CHECK(!SendMessageW(h, WM_NOTIFY, 10, 0));
    CHECK(ListView_GetNextItem(list, -1, LVNI_SELECTED) == grid_row(h, L"Command", L"Wall"));
    expect_inspector(L"Wall", keys_invalid);
    expect_inspector(L"Wall", keys_shared);
    expect_prompt(L"Keyboard Shortcuts", L"four keys", IDOK);
    shortcuts_under_test = h;
    SendMessageW(h, WM_COMMAND, 14, 0);
    shortcuts_under_test = NULL;
    CHECK(!step_count && shortcut_token(PLAN_VIEW, "Ctrl+Shift+M") == EXTERIOR &&
          shortcut_token(PLAN_VIEW, "F11") == EXTERIOR);
    CHECK(count(property(app.prefs, "hotkeys.wall")) == 2 &&
          grid_row(h, L"Shortcut", L"Ctrl+Shift+M / F11") >= 0);
    key_select(h, L"Hinged Door");
    expect_inspector(L"Hinged Door", keys_shared);
    expect_inspector(L"Hinged Door", NULL);
    expect_prompt(L"Keyboard Shortcuts", L"same view", IDOK);
    SendMessageW(h, WM_COMMAND, 14, 0);
    CHECK(!step_count && shortcut_token(PLAN_VIEW, "Shift+E") == DOOR);
    combo_select(h, 12, 3);
    key_select(h, L"Draw Line");
    expect_inspector(L"Draw Line", keys_shared);
    SendMessageW(h, WM_COMMAND, 14, 0);
    CHECK(!step_count && shortcut_token(SHEETS, "Ctrl+Shift+M") == LY_LINE &&
          shortcut_token(PLAN_VIEW, "Ctrl+Shift+M") == EXTERIOR);
    CHECK(!shortcut_token(ORBIT_VIEW, "Ctrl+Shift+M") && !shortcut_token(ESTIMATE, "Ctrl+Shift+M"));
    combo_select(h, 12, 2);
    SetDlgItemTextW(h, 11, L"Ctrl+Shift+M");
    CHECK(!ListView_GetItemCount(list));
    CHECK(!IsWindowEnabled(GetDlgItem(h, 14)));
    SetDlgItemTextW(h, 11, L"");
    combo_select(h, 12, 0);
    CheckDlgButton(h, 13, BST_CHECKED);
    SendMessageW(h, WM_COMMAND, 13, 0);
    CHECK(ListView_GetItemCount(list) > count(get(app.lib.data, "actions")));
    CHECK(grid_row(h, L"Command", L"Interior Wall") >= 0);
    SetDlgItemTextW(h, 11, L"my details");
    CHECK(grid_row(h, L"Command", L"Detail Browser…") >= 0);
    return IDOK;
}
static int update_keys(HWND h) {
    combo_select(h, 12, 1);
    key_select(h, L"Wall");
    expect_inspector(L"Wall", keys_override);
    expect_inspector(L"Wall", NULL);
    expect_prompt(L"Keyboard Shortcuts", L"Assign it", IDNO);
    SendMessageW(h, WM_COMMAND, 14, 0);
    CHECK(!step_count && shortcut_token(PLAN_VIEW, "F11") == EXTERIOR &&
          shortcut_token(PLAN_VIEW, "Shift+E") == DOOR);
    expect_inspector(L"Wall", keys_override);
    expect_prompt(L"Keyboard Shortcuts", L"Assign it", IDYES);
    SendMessageW(h, WM_COMMAND, 14, 0);
    CHECK(!step_count && shortcut_token(PLAN_VIEW, "Shift+E") == EXTERIOR &&
          shortcut_token(ORBIT_VIEW, "Shift+E") == DOOR);
    key_select(h, L"Wall");
    CHECK(IsWindowEnabled(GetDlgItem(h, 15)));
    wchar_t tooltip[512];
    CHECK(toolbar_child_info("door", tooltip, true, NULL) == DOOR && !wcsstr(tooltip, L"Shift+E"));
    CHECK(toolbar_child_info("wall", tooltip, true, NULL) == EXTERIOR && wcsstr(tooltip, L"Shift+E"));
    SendMessageW(h, WM_COMMAND, 15, 0);
    CHECK(toolbar_child_info("door", tooltip, true, NULL) == DOOR && wcsstr(tooltip, L"Shift+E"));
    CHECK(shortcut_token(PLAN_VIEW, "Shift+E") == DOOR && shortcut_token(PLAN_VIEW, "Shift+Q") == EXTERIOR);
    key_select(h, L"Wall");
    expect_inspector(L"Wall", keys_clear);
    SendMessageW(h, WM_COMMAND, 14, 0);
    CHECK(!step_count && !shortcut_token(PLAN_VIEW, "Shift+Q") && get(get(app.prefs, "hotkeys"), "wall"));
    expect_prompt(L"Keyboard Shortcuts", L"Restore all", IDNO);
    SendMessageW(h, WM_COMMAND, 16, 0);
    CHECK(get(app.prefs, "hotkeys"));
    wchar_t path[COUNT(app.preferences_path)];
    wcscpy(path, app.preferences_path);
    wcscat(app.preferences_path, L"\\not-a-folder.json");
    expect_prompt(L"Keyboard Shortcuts", L"Restore all", IDYES);
    expect_prompt(L"Keyboard Shortcuts", L"previous shortcuts", IDOK);
    SendMessageW(h, WM_COMMAND, 16, 0);
    wcscpy(app.preferences_path, path);
    CHECK(get(app.prefs, "hotkeys") && !shortcut_token(PLAN_VIEW, "Shift+Q"));
    expect_prompt(L"Keyboard Shortcuts", L"Restore all", IDYES);
    SendMessageW(h, WM_COMMAND, 16, 0);
    CHECK(!get(app.prefs, "hotkeys") && shortcut_token(PLAN_VIEW, "Shift+Q") == EXTERIOR &&
          shortcut_token(SHEETS, "W") == LY_LINE);
    return IDOK;
}
static void keyboard_commands(void) {
    command(NEW_PLAN);
    expect_step((DialogStep){221, L"Keyboard Shortcuts", NULL, custom_keys});
    command(KEY_EDITOR);
    CHECK(!step_count);
    key_event(app.canvas, 'M', true, true, false);
    CHECK(app.tool == EXTERIOR);
    command(SELECT_TOOL);
    key_event(app.canvas, VK_F11, false, false, false);
    CHECK(app.tool == EXTERIOR);
    command(SHEETS);
    HWND sheets = workspace_find(SHEETS);
    key_event(GetDlgItem(sheets, 25), 'M', true, true, false);
    CHECK(ComboBox_GetCurSel(GetDlgItem(sheets, 35)) == LY_LINE - LY_TEXT + 1);
    command(VIEW_CLOSE_ALL);
    Json *saved = read_plan(app.preferences_path);
    CHECK(count(get(get(saved, "hotkeys"), "layout.draw.line")) == 2);
    drop(saved);
    expect_step((DialogStep){221, L"Keyboard Shortcuts", NULL, update_keys});
    command(KEY_EDITOR);
    saved = read_plan(app.preferences_path);
    CHECK(!step_count && saved && !get(saved, "hotkeys"));
    drop(saved);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static void search_query(HWND h, const wchar_t *query) {
    CHECK(SetWindowTextW(h, query));
    SendMessageW(GetParent(h), WM_COMMAND, MAKEWPARAM(GetDlgCtrlID(h), CBN_EDITCHANGE), (LPARAM)h);
    wchar_t text0[256];
    GetWindowTextW(h, text0, COUNT(text0));
    CHECK(!wcscmp(query, text0));
}
static int dialog_search(HWND h) {
    wchar_t label[1024];
    HWND list = GetDlgItem(h, 11);
    CHECK(ListBox_GetCount(list) > 500);
    CHECK(SetDlgItemTextW(h, 10, L"missing.x123456"));
    CHECK(ListBox_GetCount(list) == 0 && !IsWindowEnabled(GetDlgItem(h, IDOK)));
    CHECK(SetDlgItemTextW(h, 10, L"undo"));
    CHECK(ListBox_GetCount(list) > 0 && !IsWindowEnabled(GetDlgItem(h, IDOK)));
    CHECK(GetDlgItemTextW(h, 12, label, COUNT(label)) > 0 && wcsstr(label, L"not available"));
    SendMessageW(h, WM_COMMAND, MAKEWPARAM(11, LBN_DBLCLK), (LPARAM)list);
    CHECK(SetDlgItemTextW(h, 10, L"straight"));
    CHECK(ListBox_GetCount(list) == TOOL_MATCH_LIMIT);
    CHECK(SetDlgItemTextW(h, 10, L"ext str wal"));
    CHECK(ListBox_GetCurSel(list) == 0 && IsWindowEnabled(GetDlgItem(h, IDOK)));
    CHECK(ListBox_GetText(list, 0, label) > 0 && wcsstr(label, L"Straight Exterior Wall"));
    return 1 + (int)ListBox_GetItemData(list, 0);
}
static LRESULT CALLBACK change_search_key(HWND h, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR tag,
                                          DWORD_PTR data) {
    if (msg == LB_SETCURSEL) {
        CHECK(RemoveWindowSubclass(h, change_search_key, tag));
        ((MSG *)data)->wParam = VK_DOWN;
    }
    return DefSubclassProc(h, msg, wp, lp);
}

static LRESULT CALLBACK replace_search_rows(HWND h, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR tag,
                                             DWORD_PTR data) {
    (void)data;
    if (msg == CB_GETCURSEL) {
        CHECK(RemoveWindowSubclass(h, replace_search_rows, tag));
        LRESULT selected = DefSubclassProc(h, msg, wp, lp);
        CHECK(selected == 0);
        search_query(h, L"ext str wal");
        return selected;
    }
    return DefSubclassProc(h, msg, wp, lp);
}

static void search_commands(void) {
    command(NEW_PLAN);
    SendMessageW(app.main, BAR_REARRANGE, 0, 0);
    HWND h = toolbar_control("search");
    COMBOBOXINFO ci = {sizeof ci};
    CHECK(h && GetComboBoxInfo(h, &ci) && ci.hwndList && ci.hwndItem);
    search_query(h, L"straight");
    CHECK(ComboBox_SetCurSel(h, 0) == 0);
    CHECK(SetWindowSubclass(h, replace_search_rows, 935, 0));
    SendMessageW(GetParent(h), WM_COMMAND, MAKEWPARAM(GetDlgCtrlID(h), CBN_SELENDOK), (LPARAM)h);
    wchar_t replacement[64];
    CHECK(GetWindowTextW(h, replacement, COUNT(replacement)) && !wcscmp(replacement, L"ext str wal"));
    CHECK(ComboBox_GetCount(h) > 0);
    search_query(h, L"    ");
    CHECK(ComboBox_GetCount(h) == 0);
    search_query(h, L"missing.q1345678");
    wchar_t label[1024];
    CHECK(ComboBox_GetCount(h) == 1 && ComboBox_GetLBText(h, 0, label) > 0 &&
          !wcscmp(label, L"No tools found"));
    paint_control(GetParent(h), GetDlgCtrlID(h));
    key_event(ci.hwndItem, VK_RETURN, false, false, false);
    CHECK(GetWindowTextLengthW(h) > 0);
    key_event(ci.hwndItem, VK_ESCAPE, false, false, false);
    CHECK(!GetWindowTextLengthW(h) && !ComboBox_GetCount(h));
    search_query(h, L"straight");
    CHECK(ComboBox_GetCount(h) == 14 && SendMessageW(ci.hwndList, LB_GETCURSEL, 0, 0) == 0);
    paint_control(GetParent(h), GetDlgCtrlID(h));
    MSG original = {.hwnd = ci.hwndItem, .message = WM_KEYDOWN, .wParam = VK_UP};
    CHECK(SetWindowSubclass(ci.hwndList, change_search_key, 934, (DWORD_PTR)&original));
    CHECK(desktop_input(&original));
    CHECK(original.wParam == VK_DOWN);
    CHECK(SendMessageW(ci.hwndList, LB_GETCURSEL, 0, 0) == 13);
    key_event(ci.hwndItem, VK_DOWN, false, false, false);
    CHECK(SendMessageW(ci.hwndList, LB_GETCURSEL, 0, 0) == 0);
    key_event(ci.hwndItem, VK_UP, false, false, false);
    key_event(ci.hwndItem, VK_UP, false, false, false);
    CHECK(SendMessageW(ci.hwndList, LB_GETCURSEL, 0, 0) == 12);
    CHECK(GetWindowTextW(h, label, COUNT(label)) && !wcscmp(label, L"straight"));
    CHECK(GetWindowTextW(app.status, label, COUNT(label)) && wcsstr(label, L"partitions"));
    key_event(ci.hwndItem, VK_RETURN, false, false, false);
    CHECK(!ComboBox_GetCount(h) && !GetWindowTextLengthW(h));
    posted_command(INTERIOR);
    CHECK(app.tool == INTERIOR);
    search_query(h, L"window");
    CHECK(ComboBox_SetCurSel(h, 0) == 0);
    SendMessageW(GetParent(h), WM_COMMAND, MAKEWPARAM(GetDlgCtrlID(h), CBN_SELENDOK), (LPARAM)h);
    posted_command(WINDOW_TOOL);
    CHECK(!GetWindowTextLengthW(h) && app.tool == WINDOW_TOOL);
    command(SELECT_TOOL);
    search_query(h, L"undo");
    key_event(ci.hwndItem, VK_RETURN, false, false, false);
    CHECK(GetWindowTextW(app.status, label, COUNT(label)) && wcsstr(label, L"not available"));
    CHECK(GetWindowTextW(h, label, COUNT(label)) && !wcscmp(label, L"undo"));
    key_event(ci.hwndItem, VK_ESCAPE, false, false, false);
    expect_step((DialogStep){206, L"Tool Search", NULL, dialog_search});
    command(TOOL_SEARCH);
    CHECK(app.tool == EXTERIOR);
    expect_choice(L"Tool Search", NULL);
    command(TOOL_SEARCH);
    CHECK(app.tool == EXTERIOR);
    command(SELECT_TOOL);
    Json *wall0 = wall_add(plan(), level_id(), v(50, 50), v(140, 50), 6, "wall");
    CHECK(wall0);
    changed(true);
    select_one(wall0);
    expect_choice(L"Edit Selection", L"Edit   /   Delete");
    command(EDIT_SEARCH);
    CHECK(!count(get(plan(), "walls")));
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static void initial_page(HWND h, const wchar_t *page) {
    wchar_t label[128];
    CHECK(GetDlgItemTextW(h, 12, label, COUNT(label)) && !wcscmp(label, page));
}
static int driveway_defaults(HWND h) {
    initial_page(h, L"Driveways");
    inspector_change(h, 0, L"13' 2\"");
    inspector_choose(h, 1, L"Asphalt");
    inspector_change(h, 2, L"5 in");
    CHECK(CheckDlgButton(h, 303, BST_CHECKED));
    inspector_page(h, L"Sidewalks");
    inspector_change(h, 0, L"50 in");
    inspector_change(h, 3, L"32 in");
    inspector_change(h, 4, L"2 in");
    inspector_page(h, L"Fencing");
    inspector_choose(h, 0, L"Picket");
    inspector_change(h, 2, L"84 in");
    inspector_page(h, L"Terrain modifiers");
    inspector_change(h, 0, L"61 in");
    inspector_page(h, L"Terrain");
    inspector_change(h, 2, L"12 in");
    inspector_change(h, 4, L"0 in");
    inspector_change(h, 5, L"9 ft");
    inspector_change(h, 6, L"5 in");
    return IDOK;
}
static int reset_site(HWND h) {
    initial_page(h, L"Terrain");
    SendMessageW(h, WM_COMMAND, MAKEWPARAM(307, BN_CLICKED), (LPARAM)GetDlgItem(h, 307));
    return IDOK;
}
static int fence_defaults(HWND h) {
    initial_page(h, L"Sidewalks");
    inspector_page(h, L"Fencing");
    inspector_choose(h, 0, L"Chain link");
    inspector_change(h, 1, L"54 in");
    return IDOK;
}
static int opening_width(HWND h) {
    inspector_page(h, L"General");
    inspector_change(h, 1, L"42 in");
    return IDOK;
}
static Json *test_family(const char *name) {
    Json *families = property(app.lib.data, "toolbars.families");
    EACH (families, i)
        if (is(at(families, i), "family", name))
            return at(families, i);
    CHECK(false);
    return NULL;
}
static void family_defaults_commands(void) {
    command(NEW_PLAN);
    command(BAR_PALETTE);
    HWND list = browser_control(P_PALETTE, 74);
    CHECK(list);
    choose_popup(list, L"Door");
    CHECK(ListView_GetItemCount(list) == 9);
    expect_inspector(L"Pocket Door Defaults", opening_width);
    child_click(list, 3, true);
    CHECK(!step_count && num(property(settings(plan()), "openingDefaults.pocket"), "width") == 42);
    child_click(list, 3, false);
    posted_command(command_id("dwl.place.door-pocket"));
    Json *draft = opening_preset();
    CHECK(is(draft, "style", "door-pocket") && num(draft, "width") == 42);
    drop(draft);
    expect_choice(L"Door Defaults", L"Exterior Door");
    expect_inspector(L"Exterior Door Defaults", opening_width);
    child_click(list, 0, true);
    CHECK(!step_count && num(property(settings(plan()), "openingDefaults.door-exterior"), "width") == 42);
    int previous = app.doc.current;
    expect_choice(L"Door Defaults", L"Interior Sliding Door");
    expect_inspector(L"Interior Sliding Door Defaults", NULL);
    child_click(list, 2, true);
    CHECK(app.doc.current == previous);
    choose_popup(list, L"Window");
    expect_inspector(L"Pass-Through Defaults", opening_width);
    child_click(list, 4, true);
    CHECK(!step_count && num(property(settings(plan()), "openingDefaults.pass-through"), "width") == 42);
    expect_inspector(L"Bay Window Defaults", NULL);
    child_click(list, 1, true);
    command(SELECT_TOOL);
    expect_inspector(L"Default Settings", driveway_defaults);
    toolbar_defaults(test_family("family.driveway"), NULL);
    Json *cfg = site_prefs(plan());
    CHECK(num(cfg, "drivewayWidth") == 158 && is(cfg, "drivewayMaterial", "asphalt") &&
          flag(cfg, "drivewayCurb"));
    CHECK(is(cfg, "fenceStyle", "picket") && get(cfg, "fenceHeight")->kind == NIL &&
          num(cfg, "postSpacing") == 84);
    CHECK(num(cfg, "hillHeight") == 61 && num(cfg, "skirt") == 12 && num(cfg, "padMargin") == 0 &&
          num(cfg, "terrainWallHeight") == 108);
    drop(cfg);
    Json *line = node(ARRAY);
    push(line, point(v(0, 0)));
    push(line, point(v(144, 0)));
    Json *fence = site_create(plan(), SITE_FENCE, line), *drive = site_create(plan(), DRIVE, line),
         *path = site_create(plan(), SITE_PATH, line), *walk = site_create(plan(), SIDEWALK, line);
    CHECK(num(fence, "height") == 42 && num(fence, "postSpacing") == 84);
    CHECK(num(drive, "width") == 158 && num(drive, "thickness") == 5 && is(drive, "material", "asphalt") &&
          num(drive, "curbHeight") == 5 && flag(drive, "curb"));
    CHECK(num(path, "width") == 32 && num(path, "thickness") == 2 && num(walk, "width") == 50);
    changed(true);
    drop(line);
    expect_inspector(L"Default Settings", fence_defaults);
    toolbar_defaults(test_family("family.sidewalk"), NULL);
    CHECK(num(get(settings(plan()), "site"), "fenceHeight") == 54 &&
          is(get(settings(plan()), "site"), "fenceStyle", "chain-link"));
    expect_inspector(L"Default Settings", reset_site);
    toolbar_defaults(test_family("family.elevation"), NULL);
    Json *defaults = property(app.lib.data, "site.defaults");
    cfg = site_prefs(plan());
    EACH (defaults, i) {
        const char *field0 = at(defaults, i)->key;
        CHECK(json_stamp(0, get(cfg, field0)) == json_stamp(0, get(defaults, field0)));
    }
    drop(cfg);
    CHECK(num(at(get(plan(), "paved"), 0), "width") == 158 &&
          num(at(get(plan(), "fences"), 0), "height") == 42);
    command(UNDO);
    CHECK(num(get(settings(plan()), "site"), "fenceHeight") == 54);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static int multiple_cabinet_defaults(HWND h) {
    inspector_page(h, L"Base Cabinet Defaults - Size");
    inspector_change(h, 0, L"30 in");
    inspector_page(h, L"Wall Cabinet Defaults - Size");
    inspector_change(h, 0, L"27 in");
    return IDOK;
}
static int changed_cabinet_defaults(HWND h) {
    int result = multiple_cabinet_defaults(h);
    setnum(plan(), "otherEdit", 99);
    return result;
}
static int multiple_opening_defaults(HWND h) {
    inspector_page(h, L"Interior Door - General");
    inspector_change(h, 1, L"33 in");
    inspector_page(h, L"Exterior Door - General");
    inspector_change(h, 1, L"38 in");
    inspector_page(h, L"Doorway - General");
    inspector_change(h, 1, L"40 in");
    return IDOK;
}
static int cancel_default_format(HWND h) {
    initial_page(h, L"Plan");
    inspector_change(h, 6, L"10 ft");
    return IDCANCEL;
}
static int alter_render_defaults(HWND h) {
    inspector_page(h, L"Default Techniques");
    inspector_choose(h, 0, L"Glass House");
    return IDOK;
}
static void default_query(HWND h, const wchar_t *search, const wchar_t *label) {
    CHECK(SetDlgItemTextW(h, 11, search));
    HWND tree = GetDlgItem(h, 10);
    wchar_t text0[256];
    TVITEMW item = {
        .mask = TVIF_TEXT, .hItem = TreeView_GetSelection(tree), .pszText = text0, .cchTextMax = COUNT(text0)};
    CHECK(item.hItem && TreeView_GetItem(tree, &item));
    if (wcscmp(label, text0))
        fwprintf(stderr, L"FAILED expected tree entry %ls, got %ls\n", label, text0);
    CHECK(!wcscmp(label, text0) && IsWindowEnabled(GetDlgItem(h, IDOK)));
}
static void tree_click_row(HWND tree, HTREEITEM item, WPARAM keys) {
    RECT r;
    CHECK(item);
    TreeView_EnsureVisible(tree, item);
    CHECK(TreeView_GetItemRect(tree, item, &r, TRUE));
    SendMessageW(tree, WM_LBUTTONDOWN, keys | MK_LBUTTON, MAKELPARAM(r.left + 2, (r.bottom + r.top) / 2));
    SendMessageW(tree, WM_LBUTTONUP, keys, MAKELPARAM(r.left + 2, (r.bottom + r.top) / 2));
}
static LRESULT CALLBACK defaults_nested_search(HWND tree, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR id0,
                                               DWORD_PTR data) {
    if (id0 == 86 && msg == TVM_INSERTITEMW && !*(bool *)data) {
        *(bool *)data = true;
        CHECK(SetDlgItemTextW(GetParent(tree), 11, L"pocket"));
    }
    return DefSubclassProc(tree, msg, wp, lp);
}

static int browse_defaults(HWND h) {
    HWND tree = GetDlgItem(h, 10);
    CHECK(tree && TreeView_GetCount(tree) > 77);
    bool nested_search = false;
    CHECK(SetWindowSubclass(tree, defaults_nested_search, 86, (DWORD_PTR)&nested_search));
    CHECK(SetDlgItemTextW(h, 11, L"cabinets"));
    CHECK(nested_search && RemoveWindowSubclass(tree, defaults_nested_search, 86));
    wchar_t nested_result[128] = {0};
    TVITEMW nested_row = {.mask = TVIF_TEXT, .hItem = TreeView_GetSelection(tree),
                          .pszText = nested_result, .cchTextMax = COUNT(nested_result)};
    CHECK(nested_row.hItem && TreeView_GetItem(tree, &nested_row) && !wcscmp(nested_result, L"Pocket Door"));
    CHECK(SetDlgItemTextW(h, 11, L"nonexistent-name-834"));
    CHECK(!TreeView_GetCount(tree) && !IsWindowEnabled(GetDlgItem(h, IDOK)));
    default_query(h, L"ceiLing HEIGHT", L"Floor Defaults");
    expect_inspector(L"Default Settings", cancel_default_format);
    SendMessageW(h, WM_COMMAND, IDOK, 0);
    CHECK(!step_count && !dirty(&app.doc));
    default_query(h, L"pocket", L"Pocket Door");
    expect_inspector(L"Pocket Door Defaults", opening_width);
    NMHDR dbl = {tree, 10, NM_DBLCLK};
    SendMessageW(h, WM_NOTIFY, 10, (LPARAM)&dbl);
    CHECK(!step_count && num(property(settings(plan()), "openingDefaults.pocket"), "width") == 42);
    int before = app.doc.current;
    default_query(h, L"cabinets", L"Base Cabinet Defaults");
    HTREEITEM base = TreeView_GetSelection(tree);
    tree_click_row(tree, TreeView_GetNextSibling(tree, base), MK_CONTROL);
    uint64_t before_defaults = json_stamp(0, plan());
    expect_inspector(L"Edit Default Settings", changed_cabinet_defaults);
    SendMessageW(h, WM_COMMAND, IDOK, 0);
    CHECK(!step_count && app.doc.current == before && num(plan(), "otherEdit") == 99);
    unset(plan(), "otherEdit");
    CHECK(json_stamp(0, plan()) == before_defaults);
    expect_inspector(L"Edit Default Settings", multiple_cabinet_defaults);
    SendMessageW(h, WM_COMMAND, IDOK, 0);
    CHECK(!step_count && app.doc.current == before + 1);
    CHECK(num(property(settings(plan()), "cabinets.base"), "width") == 30 &&
          num(property(settings(plan()), "cabinets.wall"), "width") == 27);
    default_query(h, L"doors", L"Interior Door");
    HTREEITEM first = TreeView_GetSelection(tree);
    tree_click_row(tree, TreeView_GetNextSibling(tree, TreeView_GetNextSibling(tree, first)), MK_SHIFT);
    expect_inspector(L"Edit Default Settings", multiple_opening_defaults);
    SendMessageW(h, WM_COMMAND, IDOK, 0);
    Json *openings = get(settings(plan()), "openingDefaults");
    CHECK(!step_count && app.doc.current == before + 2 && num(get(openings, "door-interior"), "width") == 33);
    CHECK(num(get(openings, "door-exterior"), "width") == 38 && num(get(openings, "doorway"), "width") == 40);
    default_query(h, L"rendering techniques", L"Rendering Techniques");
    expect_inspector(L"Rendering Techniques", alter_render_defaults);
    SendMessageW(h, WM_COMMAND, IDOK, 0);
    CHECK(!step_count && is(property(plan(), "rendering.techniques"), "camera", "glass"));
    default_query(h, L"text styles", L"Text Styles");
    expect_choice(L"Text Styles", NULL);
    SendMessageW(h, WM_COMMAND, IDOK, 0);
    default_query(h, L"note types", L"Notes");
    expect_choice(L"Note Types", NULL);
    SendMessageW(h, WM_COMMAND, IDOK, 0);
    default_query(h, L"room types", L"Room Types");
    expect_step((DialogStep){213, NULL, NULL, NULL});
    SendMessageW(h, WM_COMMAND, IDOK, 0);
    expect_prompt(L"Default Settings", L"select", IDOK);
    SendMessageW(h, WM_COMMAND, 13, 0);
    expect_prompt(L"Default Settings", L"select", IDOK);
    SendMessageW(h, WM_HELP, 0, 0);
    default_query(h, L"layer sets", L"Layer Sets");
    SendMessageW(h, WM_COMMAND, IDOK, 0);
    return IDCANCEL;
}
static void defaults_commands(void) {
    command(NEW_PLAN);
    expect_step((DialogStep){222, L"Default Settings", NULL, browse_defaults});
    command(DEFAULTS);
    CHECK(!step_count && panel_visible(P_LAYERS));
    // Rendering preferences stay with the plan when drawing edits are undone.
    CHECK(app.doc.current == 3);
    command(UNDO);
    CHECK(is(property(plan(), "rendering.techniques"), "camera", "glass"));
    Json *openings = get(settings(plan()), "openingDefaults");
    CHECK(num(get(openings, "pocket"), "width") == 42 && num(get(openings, "door-interior"), "width") != 33);
    command(UNDO);
    CHECK(num(property(settings(plan()), "cabinets.base"), "width") != 30);
    command(UNDO);
    CHECK(!app.doc.current && dirty(&app.doc));
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static bool status_has(const wchar_t *part) {
    int n = (int)SendMessageW(app.status, SB_GETPARTS, 0, 0);
    CHECK(n >= 1 && n <= 7);
    for (int i = 0; i < n; i++) {
        wchar_t value[2048] = {0};
        CHECK(LOWORD(SendMessageW(app.status, SB_GETTEXTLENGTHW, i, 0)) < COUNT(value));
        SendMessageW(app.status, SB_GETTEXTW, i, (LPARAM)value);
        if (wcsstr(value, part))
            return true;
    }
    return false;
}
static unsigned status_writes, status_reads;
static LRESULT CALLBACK nested_status(HWND h, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR id, DWORD_PTR data) {
    (void)id;
    (void)data;
    if (msg == SB_GETTEXTW || msg == SB_GETTEXTLENGTHW)
        status_reads++;
    if (msg == SB_SETTEXTW && wp == 0 && ++status_writes == 1) {
        strcpy_s(app.typed, COUNT(app.typed), "nested update");
        status();
    }
    return DefSubclassProc(h, msg, wp, lp);
}
static int ui_nested, ui_title_writes;

static LRESULT CALLBACK nested_ui(HWND h, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR id, DWORD_PTR data) {
    (void)id;
    (void)data;
    if (msg == WM_SETTEXT) {
        CHECK(ui_nested == 0);
        ui_nested++;
        if (++ui_title_writes == 1)
            app.grid = !app.grid;
        update_ui();
        ui_nested--;
    }
    return DefSubclassProc(h, msg, wp, lp);
}
static void status_commands(void) {
    command(NEW_PLAN);
    update_ui();
    bool old_grid = app.grid, old_sync = app.sync;
    ui_nested = ui_title_writes = 0;
    CHECK(SetWindowSubclass(app.camera_title, nested_ui, 1401, 0));
    update_ui();
    CHECK(RemoveWindowSubclass(app.camera_title, nested_ui, 1401));
    CHECK(ui_title_writes == 2 && !ui_nested && app.sync == old_sync && app.grid != old_grid);
    CHECK(!!(GetMenuState(GetMenu(app.main), GRID, MF_BYCOMMAND) & MF_CHECKED) == app.grid);
    app.grid = old_grid;
    update_ui();
    CHECK(status_has(L"Floor 1") && status_has(L"X  ") && !status_has(L"Layer: "));
    HMENU menu = GetSubMenu(GetMenu(app.main), 0);
    CHECK(menu && main_menu_popup(menu, PLAN_VIEW));
    SendMessageW(app.main, WM_MENUSELECT, NEW_PLAN, (LPARAM)menu);
    CHECK(status_has(L"New Plan") && status_has(L"Floor 1"));
    SendMessageW(app.main, WM_EXITMENULOOP, 0, 0);
    CHECK(!status_has(L"New Plan"));
    wchar_t external[3000];
    for (size_t i = 0; i + 1 < COUNT(external); i++)
        external[i] = L'X';
    external[COUNT(external) - 1] = 0;
    CHECK(SendMessageW(app.status, SB_SETTEXTW, 0, (LPARAM)external));
    status_writes = status_reads = 0;
    CHECK(SetWindowSubclass(app.status, nested_status, 112, 0));
    status();
    CHECK(RemoveWindowSubclass(app.status, nested_status, 112));
    CHECK(status_writes == 2 && status_reads == 0 && status_has(L"nested update"));
    app.typed[0] = 0;
    status();
    CHECK(!status_has(L"nested update"));
    int prior_variant = app.variant;
    app.variant = DRAW_RAILING;
    status();
    CHECK(status_has(L"Click to start a railing. Click each corner or type a length. Esc finishes"));
    app.variant = prior_variant;
    status();
    choose_popup(app.status, L"Coordinates");
    CHECK(!status_has(L"X  "));
    choose_popup(app.status, L"View Window Size");
    CHECK(status_has(L"\xd7"));
    choose_popup(app.status, L"Floor Level");
    CHECK(!status_has(L"Floor 1"));
    choose_popup(app.status, L"Floor Level");
    choose_popup(app.status, L"Coordinates");
    choose_popup(app.status, L"Object Drawing Group");
    CHECK(wall_add(plan(), level_id(), v(0, 0), v(180, 0), 6, "wall"));
    changed(true);
    Json *w = at(get(plan(), "walls"), 0);
    select_one(w);
    update_ui();
    CHECK(status_has(L"Layer: ") && status_has(L"Group: 0"));
    Json *opening = add_opening(w, 72, WINDOW_TOOL, 0, NULL);
    CHECK(opening);
    toggle_selection(opening);
    changed(true);
    CHECK(status_has(L"Multiple Values"));
    choose_popup(app.status, L"Object Layer");
    CHECK(!status_has(L"Layer: ") && status_has(L"2 selected"));
    choose_popup(app.status, L"Object Layer");
    choose_popup(app.status, L"Object Drawing Group");
    choose_popup(app.status, L"View Window Size");
    select_one(NULL);
    command(ORBIT_VIEW);
    CHECK(status_has(L"Finished Rendering") && !status_has(L"X  "));
    choose_popup(app.status, L"Render Status");
    CHECK(!status_has(L"Finished Rendering"));
    choose_popup(app.status, L"Render Status");
    command(SHEETS);
    CHECK(status_has(L"Page 1") && !status_has(L"Floor 1"));
    expect_prompt(L"New Layout", L"Replace this layout", IDNO);
    command(LY_NEW);
    CHECK(status_has(L"Page 1"));
    command(LY_AFTER);
    CHECK(status_has(L"Page 2"));
    command(LY_PREV);
    CHECK(status_has(L"Page 1"));
    command(ESTIMATE);
    CHECK(status_has(L"unit costs") && !status_has(L"Page 1"));
    command(VIEW_CLOSE_ALL);
    CHECK(status_has(L"X  ") && status_has(L"Floor 1"));
    SendMessageW(app.main, WM_TIMER, 8, 0);
    Json *saved = read_plan(app.preferences_path);
    CHECK(count(get(saved, "statusFields")) == 6 && !flag(get(saved, "statusFields"), "group"));
    drop(saved);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static HWND bars_host(void) {
    SendMessageW(app.main, BAR_REARRANGE, 0, 0);
    HWND search = toolbar_control("search");
    CHECK(search);
    return GetParent(GetParent(search));
}
static HWND band_control(HWND host, int i) {
    REBARBANDINFOW b = {.cbSize = sizeof b, .fMask = RBBIM_CHILD | RBBIM_ID};
    CHECK(SendMessageW(host, RB_GETBANDINFOW, i, (LPARAM)&b) && b.hwndChild);
    return b.hwndChild;
}
/* Replace the source while the combo is being refreshed. The first refresh
   must finish from its own snapshot and the next one must see the edit. */
static LRESULT CALLBACK change_layer_during_refresh(HWND h, UINT msg, WPARAM wp, LPARAM lp,
                                                     UINT_PTR token, DWORD_PTR data) {
    (void)data;
    if (msg == CB_GETCOUNT) {
        CHECK(RemoveWindowSubclass(h, change_layer_during_refresh, token));
        Json *sets = put(plan(), "layerSets", copy(get(plan(), "layerSets")));
        setstr(at(sets, 0), "name", "Changed");
        tools_refresh();
    }
    return DefSubclassProc(h, msg, wp, lp);
}
static void selector_refresh(HWND box) {
    Json *saved = copy(get(plan(), "layerSets"));
    char name[640];
    memset(name, 'x', sizeof name - 1);
    name[sizeof name - 1] = 0;
    setstr(at(get(plan(), "layerSets"), 0), "name", name);
    CHECK(SetWindowSubclass(box, change_layer_during_refresh, 302, 0));
    tools_refresh();
    CHECK(is(at(get(plan(), "layerSets"), 0), "name", "Changed"));
    wchar_t row[640];
    CHECK(ComboBox_GetLBTextLen(box, 0) == COUNT(row) - 1);
    CHECK(ComboBox_GetLBText(box, 0, row) == COUNT(row) - 1 && !wcscmp(row + 634, L" View"));
    tools_refresh();
    CHECK(ComboBox_GetLBTextLen(box, 0) == 12);
    CHECK(ComboBox_GetLBText(box, 0, row) == 12 && !wcscmp(row, L"Changed View"));
    put(plan(), "layerSets", saved);
    tools_refresh();
}
static LRESULT CALLBACK change_config_during_drag(HWND h, UINT msg, WPARAM wp, LPARAM lp,
                                                   UINT_PTR token, DWORD_PTR data) {
    if (msg == RB_GETBANDINFOW) {
        CHECK(RemoveWindowSubclass(h, change_config_during_drag, token));
        *(bool *)data = true;
        setstr(app.prefs, "toolbarConfig", "extended");
        NMHDR nested = {h, 0, RBN_ENDDRAG};
        CHECK(!tools_notify(&nested));
    }
    return DefSubclassProc(h, msg, wp, lp);
}

static LRESULT CALLBACK rejected_band_destroyed(HWND h, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR tag,
                                                 DWORD_PTR data) {
    if (msg == WM_NCDESTROY) {
        *(bool *)data = true;
        RemoveWindowSubclass(h, rejected_band_destroyed, tag);
    }
    return DefSubclassProc(h, msg, wp, lp);
}
static LRESULT CALLBACK reject_toolbar_band(HWND h, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR tag,
                                             DWORD_PTR data) {
    if (msg == RB_INSERTBANDW) {
        const REBARBANDINFOW *band = (const REBARBANDINFOW *)lp;
        CHECK(RemoveWindowSubclass(h, reject_toolbar_band, tag));
        CHECK(band && IsWindow(band->hwndChild));
        HIMAGELIST images = (HIMAGELIST)SendMessageW(band->hwndChild, TB_GETIMAGELIST, 0, 0);
        CHECK(images && ImageList_GetImageCount(images) > 0);
        CHECK(SetWindowSubclass(band->hwndChild, rejected_band_destroyed, tag, data));
        return FALSE;
    }
    return DefSubclassProc(h, msg, wp, lp);
}
static void toolbar_commands(void) {
    command(NEW_PLAN);
    command(BAR_CONFIG);
    command(BAR_RESET);
    command(BAR_DROPDOWN);
    HWND host = bars_host();
    CHECK(SendMessageW(host, RB_GETBANDCOUNT, 0, 0) == 14);
    bool released = false;
    CHECK(SetWindowSubclass(host, reject_toolbar_band, 941, (DWORD_PTR)&released));
    setstr(app.prefs, "toolbarMode", "palette");
    SendMessageW(app.main, BAR_REARRANGE, 0, 0);
    CHECK(released && SendMessageW(host, RB_GETBANDCOUNT, 0, 0) == 13);
    setstr(app.prefs, "toolbarMode", "dropdown");
    CHECK(bars_host() == host && SendMessageW(host, RB_GETBANDCOUNT, 0, 0) == 14);
    HWND arch = band_control(host, 10);
    TBBUTTON btn = {0};
    CHECK(SendMessageW(arch, TB_GETBUTTON, 1, (LPARAM)&btn) && (btn.fsStyle & BTNS_DROPDOWN));
    NMTOOLBARW dropdown = {.hdr = {arch, 0, TBN_DROPDOWN}, .iItem = btn.idCommand};
    expect_popup(L"Straight Interior Wall");
    CHECK(tools_notify(&dropdown.hdr) && !popup_action);
    posted_command(INTERIOR);
    CHECK(app.tool == INTERIOR && is(get(app.prefs, "lastChildTools"), "family.wall", "interior-wall"));
    CHECK(SendMessageW(arch, TB_ISBUTTONCHECKED, btn.idCommand, 0));
    wchar_t label[256] = {0};
    NMTBGETINFOTIPW tip = {.hdr = {arch, 0, TBN_GETINFOTIPW},
                           .pszText = label,
                           .cchTextMax = COUNT(label),
                           .iItem = btn.idCommand};
    CHECK(tools_notify(&tip.hdr) && wcsstr(label, L"Straight Interior Wall"));
    // A stale control cannot use a command number belonging to another toolbar.
    tip.hdr.hwndFrom = band_control(host, 0);
    CHECK(tip.hdr.hwndFrom && tip.hdr.hwndFrom != arch);
    label[0] = L'?';
    CHECK(!tools_notify(&tip.hdr) && label[0] == L'?');
    tip.hdr.hwndFrom = arch;
    tip.cchTextMax = 1;
    label[1] = L'!';
    CHECK(tools_notify(&tip.hdr) && !label[0] && label[1] == L'!');
    tip.cchTextMax = 2;
    label[2] = L'!';
    CHECK(tools_notify(&tip.hdr) && label[0] == L'S' && !label[1] && label[2] == L'!');
    tip.cchTextMax = 0;
    CHECK(!tools_notify(&tip.hdr) && label[0] == L'S');
    NMTBHOTITEM hot = {.hdr = {arch, 0, TBN_HOTITEMCHANGE}, .idNew = btn.idCommand};
    tools_notify(&hot.hdr);
    CHECK(status_has(L"partitions"));
    hot.dwFlags = HICF_LEAVING;
    tools_notify(&hot.hdr);
    CHECK(!status_has(L"partitions"));
    expect_inspector(L"Default Settings", cancel_wall_defaults);
    expect_popup(L"Default Settings");
    CHECK(tools_notify(&dropdown.hdr) && !popup_action);
    posted_command(WALL_DEFAULTS);
    CHECK(!step_count);
    RECT r;
    CHECK(SendMessageW(arch, TB_GETITEMRECT, 1, (LPARAM)&r));
    LPARAM pos = MAKELPARAM(r.left + 5, (r.top + r.bottom) / 2);
    expect_inspector(L"Default Settings", cancel_wall_defaults);
    SendMessageW(arch, WM_LBUTTONDBLCLK, MK_LBUTTON, pos);
    SendMessageW(arch, WM_LBUTTONUP, 0, pos);
    posted_command(WALL_DEFAULTS);
    CHECK(!step_count && !GetCapture());
    SendMessageW(arch, WM_LBUTTONDOWN, MK_LBUTTON, pos);
    CHECK(GetCapture() == arch);
    SendMessageW(arch, WM_MOUSELEAVE, 0, 0);
    SendMessageW(arch, WM_TIMER, 9447, 0);
    CHECK(GetCapture() == arch);
    SendMessageW(arch, WM_CANCELMODE, 0, 0);
    SendMessageW(arch, WM_LBUTTONUP, 0, pos);
    CHECK(!GetCapture());
    expect_popup(L"Straight Exterior Wall");
    SendMessageW(arch, WM_LBUTTONDOWN, MK_LBUTTON, pos);
    SendMessageW(arch, WM_TIMER, 9447, 0);
    SendMessageW(arch, WM_LBUTTONUP, 0, pos);
    CHECK(!popup_action && !GetCapture());
    posted_command(EXTERIOR);
    CHECK(app.tool == EXTERIOR && is(get(app.prefs, "lastChildTools"), "family.wall", "wall"));
    command(SELECT_TOOL);
    SendMessageW(arch, WM_LBUTTONDOWN, MK_LBUTTON, pos);
    SendMessageW(arch, WM_LBUTTONUP, 0, pos);
    posted_command(EXTERIOR);
    CHECK(app.tool == EXTERIOR && !GetCapture());
    command(SELECT_TOOL);
    NMREBARCHEVRON chevron = {.hdr = {host, 0, RBN_CHEVRONPUSHED}, .wID = 10};
    expect_popup(L"Select Objects");
    CHECK(tools_notify(&chevron.hdr));
    posted_command(SELECT_TOOL);
    CHECK(add_level(plan(), NULL, false));
    changed(true);
    HWND box = toolbar_control("floor");
    CHECK(box && ComboBox_GetCount(box) == 2);
    combo_select(GetParent(box), GetDlgCtrlID(box), 1);
    CHECK(app.level == 1 && status_has(L"Floor 2"));
    combo_select(GetParent(box), GetDlgCtrlID(box), 0);
    box = toolbar_control("planView");
    CHECK(box && ComboBox_GetCount(box) > 1);
    selector_refresh(box);
    int set0 = ComboBox_GetCurSel(box) == 0 ? 1 : 0;
    combo_select(GetParent(box), GetDlgCtrlID(box), set0);
    posted_command(LAYER_SETS + set0);
    CHECK(is(plan(), "activeLayerSet", id(at(get(plan(), "layerSets"), set0))));
    command(ORBIT_VIEW);
    host = bars_host();
    box = toolbar_control("viewTab");
    CHECK(box && ComboBox_GetCount(box) == 2);
    combo_select(GetParent(box), GetDlgCtrlID(box), 0);
    CHECK(app.view == PLAN_VIEW);
    command(VIEW_CLOSE_ALL);
    host = bars_host();
    choose_popup(host, L"Extended Configuration");
    posted_command(BAR_CONFIG + 2);
    host = bars_host();
    CHECK(is(app.prefs, "toolbarConfig", "extended"));
    choose_popup(host, L"40 px");
    posted_command(BAR_SIZE + 5);
    host = bars_host();
    CHECK(num(app.prefs, "toolbarButtonSize") == 40);
    command(BAR_SIZE + 1);
    command(BAR_CONFIG);
    host = bars_host();
    CHECK(SendMessageW(host, RB_MOVEBAND, 0, 1));
    NMHDR end = {host, 0, RBN_ENDDRAG};
    uint64_t before_drag = json_stamp(0, get(app.prefs, "toolbarArrangement"));
    bool switched = false;
    CHECK(SetWindowSubclass(host, change_config_during_drag, 367, (DWORD_PTR)&switched));
    CHECK(tools_notify(&end) && switched);
    CHECK(before_drag == json_stamp(0, get(app.prefs, "toolbarArrangement")));
    setstr(app.prefs, "toolbarConfig", "default");
    CHECK(tools_notify(&end));
    Json *saved = get(get(app.prefs, "toolbarArrangement"), "default|plan");
    CHECK(count(saved) && SAME(str(at(at(saved, 0), 0)), "edit"));
    host = bars_host();
    command(BAR_TOGGLE + 1);
    host = bars_host();
    CHECK(SendMessageW(host, RB_GETBANDCOUNT, 0, 0) == 13);
    end.hwndFrom = host;
    CHECK(tools_notify(&end));
    saved = get(get(app.prefs, "toolbarArrangement"), "default|plan");
    CHECK(count(saved) && SAME(str(at(at(saved, 0), 0)), "edit"));
    host = bars_host();
    choose_popup(host, L"Reset Toolbar Positions");
    posted_command(BAR_RESET);
    host = bars_host();
    CHECK(!get(get(app.prefs, "toolbarArrangement"), "default|plan") &&
          SendMessageW(host, RB_GETBANDCOUNT, 0, 0) == 13);
    command(BAR_TOGGLE + 1);
    command(BAR_PALETTE);
    host = bars_host();
    CHECK(SendMessageW(host, RB_GETBANDCOUNT, 0, 0) == 14 && panel_visible(P_PALETTE));
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static bool child_shown(HWND h) {
    return h && (GetWindowLongPtrW(h, GWL_STYLE) & WS_VISIBLE);
}
static HWND panel_host(int p) {
    for (HWND h = GetWindow(app.main, GW_CHILD); h; h = GetWindow(h, GW_HWNDNEXT)) {
        wchar_t title[100] = {0}, cls[50] = {0};
        GetClassNameW(h, cls, COUNT(cls));
        if (child_shown(h) && !_wcsicmp(cls, L"Static") && GetDlgItem(h, 4) &&
            GetDlgItemTextW(h, 1, title, COUNT(title)) && !wcscmp(title, panel_title(p)))
            return h;
    }
    CHECK(false);
    return NULL;
}
static HWND split_handle(bool width) {
    for (HWND h = GetWindow(app.main, GW_CHILD); h; h = GetWindow(h, GW_HWNDNEXT)) {
        wchar_t cls[50] = {0};
        RECT r;
        GetClassNameW(h, cls, COUNT(cls));
        if (child_shown(h) && !_wcsicmp(cls, L"Static") && GetClientRect(h, &r) &&
            (width ? r.right : r.bottom) == ui_px(5) && (width ? r.bottom : r.right) > ui_px(100))
            return h;
    }
    CHECK(false);
    return NULL;
}
static Json *right_dock(void) {
    return property(app.prefs, "sideWindows.docks.right");
}
static void docking_commands(void) {
    command(NEW_PLAN);
    command(DOCK_RESTORE);
    CHECK(panel_visible(P_BROWSER) && panel_visible(P_PALETTE) && !panel_visible(P_PROJECT));
    HWND browser = panel_host(P_BROWSER);
    HWND tabs = GetDlgItem(browser, 2);
    CHECK(TabCtrl_GetItemCount(tabs) == 2);
    RECT r;
    CHECK(TabCtrl_GetItemRect(tabs, 1, &r));
    drag(tabs, r.left + 3, r.top + 4, r.left + 3, r.top + 4);
    CHECK(!panel_visible(P_BROWSER) && panel_visible(P_PROJECT));
    CHECK(TabCtrl_GetCurSel(tabs) == 1);
    choose_popup(GetDlgItem(browser, 1), L"Auto Hide");
    CHECK(!panel_visible(P_PROJECT) && flag(right_dock(), "collapsed"));
    CHECK(!child_shown(tabs) && child_shown(GetDlgItem(browser, 20 + P_BROWSER)) &&
          child_shown(GetDlgItem(browser, 20 + P_PROJECT)));
    HWND thumb = GetDlgItem(browser, 20 + P_BROWSER);
    SendMessageW(thumb, WM_MOUSEMOVE, 0, MAKELPARAM(5, 5));
    RECT a = paint_control(browser, 20 + P_BROWSER);
    CHECK(a.right < 30 && a.bottom > 60);
    paint_control(browser, 20 + P_PROJECT);
    SendMessageW(thumb, WM_MOUSELEAVE, 0, 0);
    SendMessageW(thumb, BM_CLICK, 0, 0);
    CHECK(panel_visible(P_BROWSER) && !flag(right_dock(), "collapsed") && !child_shown(thumb));
    SendDlgItemMessageW(browser, 4, BM_CLICK, 0, 0);
    CHECK(child_shown(thumb) && flag(right_dock(), "collapsed"));
    choose_popup(thumb, L"Auto Hide");
    CHECK(panel_visible(P_BROWSER) && !child_shown(thumb));
    choose_popup(GetDlgItem(browser, 1), L"Split Below");
    CHECK(panel_visible(P_BROWSER) && panel_visible(P_PROJECT) && count(get(right_dock(), "groups")) == 2);
    browser = panel_host(P_BROWSER);
    HWND split = split_handle(false);
    drag(split, 10, 2, 10, 70);
    Json *g = get(right_dock(), "groups");
    double initial = num(at(g, 0), "size");
    CHECK(initial > 1 && initial < 2);
    SendMessageW(split, WM_LBUTTONDOWN, MK_LBUTTON, MAKELPARAM(4, 3));
    SendMessageW(split, WM_MOUSEMOVE, MK_LBUTTON, MAKELPARAM(4, -37));
    CHECK(GetCapture() == split);
    key_event(split, VK_ESCAPE, false, false, false);
    CHECK(!GetCapture());
    panel(P_BROWSER);
    CHECK(num(at(get(right_dock(), "groups"), 0), "size") == initial);
    HWND sash = split_handle(true);
    RECT left, edge;
    GetWindowRect(panel_host(P_PALETTE), &left);
    GetWindowRect(sash, &edge);
    bool left_side = edge.left <= left.right + 5;
    int width0 = left_side ? 220 : 300;
    drag(sash, 2, 2, left_side ? 42 : -38, 2);
    Json *d = property(app.prefs, left_side ? "sideWindows.docks.left" : "sideWindows.docks.right");
    CHECK(num(d, "width") == width0 + 40);
    SendMessageW(sash, WM_LBUTTONDOWN, MK_LBUTTON, MAKELPARAM(2, 2));
    SendMessageW(sash, WM_MOUSEMOVE, MK_LBUTTON, MAKELPARAM(52, 2));
    SendMessageW(sash, WM_CANCELMODE, 0, 0);
    CHECK(!GetCapture());
    panel(P_PROJECT);
    d = property(app.prefs, left_side ? "sideWindows.docks.left" : "sideWindows.docks.right");
    CHECK(num(d, "width") == width0 + 40);
    choose_popup(GetDlgItem(browser, 1), L"Group with Other Tabs");
    CHECK(panel_visible(P_BROWSER) && !panel_visible(P_PROJECT) && count(get(right_dock(), "groups")) == 1);
    browser = panel_host(P_BROWSER);
    choose_popup(GetDlgItem(browser, 1), L"Dock Left");
    CHECK(dock_find(get(app.prefs, "sideWindows"), panel_id(P_BROWSER)).side == 0);
    browser = panel_host(P_BROWSER);
    HWND title = GetDlgItem(browser, 1), project = panel_host(P_PROJECT);
    POINT target = {30, 9};
    MapWindowPoints(project, title, &target, 1);
    drag(title, 4, 5, target.x, target.y);
    CHECK(dock_find(get(app.prefs, "sideWindows"), panel_id(P_BROWSER)).side == 1);
    CHECK(panel_visible(P_BROWSER) && panel_visible(P_PROJECT));
    choose_popup(GetDlgItem(panel_host(P_BROWSER), 1), L"Group with Other Tabs");
    browser = panel_host(P_BROWSER);
    SendDlgItemMessageW(browser, 1, WM_MBUTTONDOWN, 0, 0);
    CHECK(!panel_visible(P_BROWSER) && panel_visible(P_PROJECT));
    command(DOCK_FIRST + P_BROWSER);
    CHECK(panel_visible(P_BROWSER) && !panel_visible(P_PROJECT));
    choose_popup(GetDlgItem(panel_host(P_BROWSER), 1), L"Restore Side Windows");
    CHECK(dock_visible(get(app.prefs, "sideWindows"), P_BROWSER) &&
          dock_visible(get(app.prefs, "sideWindows"), P_PALETTE));
    HWND palette = panel_host(P_PALETTE);
    SendDlgItemMessageW(palette, 4, BM_CLICK, 0, 0);
    CHECK(!panel_visible(P_PALETTE));
    paint_control(palette, 20 + P_PALETTE);
    SendDlgItemMessageW(palette, 20 + P_PALETTE, WM_MBUTTONDOWN, 0, 0);
    CHECK(dock_find(get(app.prefs, "sideWindows"), panel_id(P_PALETTE)).side < 0);
    command(DOCK_RESTORE);
    check_ui_idle();
}
static HWND tile_title(bool plan0) {
    for (HWND h = GetWindow(app.main, GW_CHILD); h; h = GetWindow(h, GW_HWNDNEXT)) {
        wchar_t label[64] = {0};
        if (child_shown(h) && GetDlgItemTextW(h, 1, label, COUNT(label)) && !wcscmp(label, L"\x25a1") &&
            plan0 == !GetDlgItem(h, 2))
            return h;
    }
    CHECK(false);
    return NULL;
}
static int set_tab_name(HWND h) {
    inspector_change(h, 0, L"North & South");
    return IDOK;
}
static RECT tab_rect(int index) {
    RECT r;
    CHECK(TabCtrl_GetItemRect(app.tab, index, &r) && r.right > r.left && r.bottom > r.top);
    return r;
}
static void reuse_view_slot(void) {
    int slot = view_active();
    CHECK(slot && view_count() == 2);
    CHECK(view_command(VIEW_CLOSE) && view_count() == 1);
    CHECK(view_open(ISO_VIEW, NULL, true) && view_active() == slot);
}
static LRESULT CALLBACK replace_tab_on_message(HWND h, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR id0,
                                                DWORD_PTR data) {
    if (msg != (UINT)data)
        return DefSubclassProc(h, msg, wp, lp);
    CHECK(RemoveWindowSubclass(h, replace_tab_on_message, id0));
    LRESULT result = DefSubclassProc(h, msg, wp, lp);
    reuse_view_slot();
    return result;
}
static LRESULT CALLBACK replace_opening_view(HWND h, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR id0,
                                             DWORD_PTR data) {
    if (msg != (UINT)data || wp != (data == TCM_DELETEITEM ? 2u : 1u))
        return DefSubclassProc(h, msg, wp, lp);
    CHECK(RemoveWindowSubclass(h, replace_opening_view, id0));
    LRESULT result = DefSubclassProc(h, msg, wp, lp);
    int slot = view_active();
    views_init();
    CHECK(view_open(ISO_VIEW, NULL, true) && view_active() == slot);
    return result;
}
static void exercise_tab_reentry(void) {
    CHECK(view_count() == 1);
    CHECK(SetWindowSubclass(app.tab, replace_opening_view, 403, TCM_INSERTITEMW));
    CHECK(!open_overview(ORBIT_VIEW, true));
    CHECK(view_count() == 2 && app.view == ISO_VIEW && is(app.lens, "view", "isometric"));
    CHECK(view_command(VIEW_CLOSE) && view_count() == 1);
    CHECK(view_open(ORBIT_VIEW, NULL, true));
    CHECK(view_open(ORBIT_VIEW, NULL, true));
    CHECK(SetWindowSubclass(app.tab, replace_opening_view, 404, TCM_DELETEITEM));
    CHECK(view_command(VIEW_CLOSE_ALL));
    CHECK(view_count() == 2 && app.view == ISO_VIEW && is(app.lens, "view", "isometric"));
    CHECK(view_command(VIEW_CLOSE) && view_count() == 1);
    CHECK(view_open(ORBIT_VIEW, NULL, true));
    RECT r = tab_rect(1);
    LPARAM close = MAKELPARAM(r.right - 11, r.top + 10);
    SendMessageW(app.tab, WM_LBUTTONDOWN, MK_LBUTTON, close);
    CHECK(GetCapture() == app.tab);
    CHECK(SetWindowSubclass(app.tab, replace_tab_on_message, 401, WM_CAPTURECHANGED));
    SendMessageW(app.tab, WM_LBUTTONUP, 0, close);
    CHECK(!GetCapture() && view_count() == 2 && app.view == ISO_VIEW);
    CHECK(SetWindowSubclass(app.tab, replace_tab_on_message, 402, TCM_HITTEST));
    r = tab_rect(1);
    SendMessageW(app.tab, WM_MBUTTONDOWN, 0, MAKELPARAM(r.left + 12, r.top + 8));
    CHECK(view_count() == 2 && app.view == ISO_VIEW);
    before_popup_answer = reuse_view_slot;
    choose_popup(app.tab, L"Close View");
    CHECK(!before_popup_answer && view_count() == 2 && app.view == ISO_VIEW);
    r = tab_rect(1);
    close = MAKELPARAM(r.right - 11, r.top + 10);
    SendMessageW(app.tab, WM_LBUTTONDOWN, MK_LBUTTON, close);
    CHECK(GetCapture() == app.tab);
    views_init();
    CHECK(!GetCapture() && view_count() == 1);
    CHECK(view_open(ISO_VIEW, NULL, true));
    SendMessageW(app.tab, WM_LBUTTONUP, 0, close);
    CHECK(view_count() == 2 && app.view == ISO_VIEW);
    CHECK(view_command(VIEW_CLOSE) && view_count() == 1);
}
static bool nested_tile_moved;
static RECT nested_tile_caption;
static int nested_view_width, nested_view_height;
static LRESULT CALLBACK resize_during_layout(HWND h, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR id0,
                                             DWORD_PTR data) {
    (void)data;
    if (msg != WM_WINDOWPOSCHANGED)
        return DefSubclassProc(h, msg, wp, lp);
    CHECK(RemoveWindowSubclass(h, resize_during_layout, id0));
    LRESULT result = DefSubclassProc(h, msg, wp, lp);
    view_arrange((RECT){8, 12, 1090, 640});
    CHECK(GetWindowRect(tile_title(false), &nested_tile_caption));
    nested_view_width = app.width;
    nested_view_height = app.height;
    nested_tile_moved = true;
    return result;
}

static void view_commands(void) {
    command(NEW_PLAN);
    CHECK(view_count() == 1 && child_shown(app.view_list));
    CHECK(GetWindowLongPtrW(app.tab, GWL_STYLE) & TCS_OWNERDRAWFIXED);
    command(ORBIT_VIEW);
    int orbit = view_active();
    expect_inspector(L"Rename View", set_tab_name);
    choose_popup(app.tab, L"Rename View");
    wchar_t title[1024];
    view_title(title);
    CHECK(wcsstr(title, L"North & South"));
    CHECK(view_open(ISO_VIEW, NULL, true));
    int iso = view_active();
    CHECK(iso != orbit && TabCtrl_GetCurSel(app.tab) == 2);
    expect_popup(L"Untitled [Floor Plan]");
    SendMessageW(app.view_list, BM_CLICK, 0, 0);
    CHECK(!popup_action && !view_active());
    expect_choice(L"Windows", L"Isometric");
    command(VIEW_MORE);
    CHECK(view_active() == iso);
    RECT source = tab_rect(2), dest = tab_rect(0);
    drag(app.tab, source.left + 10, source.top + 8, dest.left + 8, dest.top + 8);
    CHECK(TabCtrl_GetCurSel(app.tab) == 0 && view_active() == iso);
    command(VIEW_FIRST + 1);
    CHECK(!view_active());
    RECT r = tab_rect(0);
    LPARAM close = MAKELPARAM(r.right - 11, r.top + 10);
    NMTTDISPINFOW tip = {.hdr = {TabCtrl_GetToolTips(app.tab), 0, TTN_GETDISPINFOW}};
    CHECK(tip.hdr.hwndFrom && view_tip(&tip.hdr) && wcsstr(tip.lpszText, L"Isometric") &&
          wcsstr(tip.lpszText, L"not saved"));
    SendMessageW(app.tab, WM_MOUSEMOVE, 0, close);
    SendMessageW(app.main, WM_NOTIFY, 0, (LPARAM)&tip);
    CHECK(wcsstr(tip.lpszText, L"Close View"));
    paint_control(app.main, TABS);
    SendMessageW(app.tab, WM_LBUTTONDOWN, MK_LBUTTON, close);
    CHECK(GetCapture() == app.tab);
    key_event(app.canvas, VK_ESCAPE, false, false, false);
    SendMessageW(app.tab, WM_LBUTTONUP, 0, close);
    CHECK(!GetCapture() && view_count() == 3 && !view_active());
    SendMessageW(app.tab, WM_LBUTTONDOWN, MK_LBUTTON, close);
    SendMessageW(app.tab, WM_LBUTTONUP, 0, close);
    CHECK(view_count() == 2 && !view_active());
    choose_popup(app.tab, L"Tile Vertically");
    CHECK(app.tiled && view_count() == 2 && view_live() == orbit);
    HWND head = tile_title(true), other = tile_title(false);
    RECT bounds;
    CHECK(GetClientRect(other, &bounds) && bounds.bottom == 24);
    HDC dc = CreateCompatibleDC(NULL);
    HBITMAP bmp = CreateBitmap(bounds.right, bounds.bottom, 1, 32, NULL);
    CHECK(dc && bmp);
    HGDIOBJ old = SelectObject(dc, bmp);
    SendMessageW(other, WM_PRINTCLIENT, (WPARAM)dc, PRF_CLIENT);
    CHECK(GetPixel(dc, 5, 5) != CLR_INVALID);
    SelectObject(dc, old);
    CHECK(DeleteObject(bmp) && DeleteDC(dc));
    CHECK(DestroyWindow(other));
    view_arrange((RECT){2, 10, 802, 610});
    other = tile_title(false);
    CHECK(IsWindow(other) && GetDlgItem(other, 2) && view_live() == orbit);
    nested_tile_moved = false;
    CHECK(SetWindowSubclass(head, resize_during_layout, 401, 0));
    view_arrange((RECT){0, 0, 710, 510});
    CHECK(nested_tile_moved && GetWindowRect(other, &bounds) && EqualRect(&bounds, &nested_tile_caption));
    CHECK(app.width == nested_view_width && app.height == nested_view_height);
    SendMessageW(other, WM_LBUTTONDOWN, MK_LBUTTON, MAKELPARAM(5, 6));
    CHECK(view_active() == orbit && app.tiled);
    choose_popup(head, L"Tile Horizontally");
    RECT a, b;
    CHECK(GetWindowRect(other, &a) && GetWindowRect(head, &b) && a.left == b.left && a.top != b.top);
    SendDlgItemMessageW(head, 1, BM_CLICK, 0, 0);
    CHECK(!app.tiled && !view_active() && !child_shown(other));
    command(VIEW_VERTICAL);
    SendDlgItemMessageW(other, 2, BM_CLICK, 0, 0);
    CHECK(!app.tiled && view_count() == 1 && !IsWindow(other));
    command(ORBIT_VIEW);
    command(ESTIMATE);
    CHECK(workspace_active() && view_count() == 3);
    choose_popup(app.tab, L"Close All 3D Views");
    CHECK(workspace_active() && view_count() == 2 && !view_has_3d());
    command(ORBIT_VIEW);
    choose_popup(app.tab, L"Close All But This");
    CHECK(!workspace_find(ESTIMATE) && app.view == ORBIT_VIEW && view_count() == 2);
    source = tab_rect(1);
    SendMessageW(app.tab, WM_MBUTTONDOWN, 0, MAKELPARAM(source.left + 10, source.top + 8));
    CHECK(view_count() == 1 && !view_active());
    choose_popup(app.tab, L"Show in Project Browser");
    CHECK(panel_visible(P_PROJECT));
    command(ORBIT_VIEW);
    command(ORBIT_VIEW);
    choose_popup(app.tab, L"Close All Views");
    CHECK(!view_active() && view_count() == 1);
    exercise_tab_reentry();
    command(DOCK_RESTORE);
    check_ui_idle();
}
static wchar_t local_template[1100], local_defaults[1100];
static void prefs_click(HWND h, int index) {
    CHECK(GetDlgItem(h, 300 + index) && IsWindowEnabled(GetDlgItem(h, 300 + index)));
    SendDlgItemMessageW(h, 300 + index, BM_CLICK, 0, 0);
}
static int preview_settings(HWND h) {
    int steps = app.doc.last;
    inspector_page(h, L"General");
    CHECK(CheckDlgButton(h, 301, BST_UNCHECKED));
    inspector_page(h, L"Toolbars");
    CHECK(app.doc.last == steps);
    inspector_choose(h, 0, L"Drop Down");
    inspector_choose(h, 1, L"32 px");
    CHECK(is(app.prefs, "toolbarMode", "dropdown") && !panel_visible(P_PALETTE) &&
          num(app.prefs, "toolbarButtonSize") == 32);
    inspector_page(h, L"Colors");
    inspector_choose(h, 0, L"Force Dark");
    CHECK(is(app.prefs, "interfaceTheme", "dark"));
    prefs_click(h, 1);
    CHECK(drawing_colors(app.prefs).dark);
    wchar_t bg[100];
    GetDlgItemTextW(h, 303, bg, COUNT(bg));
    CHECK(!_wcsicmp(bg, L"#1e1e1e"));
    prefs_click(h, 2);
    CHECK(!drawing_colors(app.prefs).dark);
    prefs_click(h, 1);
    inspector_page(h, L"New Plans");
    expect_file(false, L"house", local_template);
    expect_prompt(L"Plan Templates", L"Choose a U.S. template", IDOK);
    prefs_click(h, 4);
    CHECK(!count(get(app.templates, "items")));
    inspector_choose(h, 0, L"Metric");
    expect_file(false, L"house", local_template);
    prefs_click(h, 5);
    CHECK(count(get(app.templates, "items")) == 1 && is(app.prefs, "defaultMetricTemplate", "user:1"));
    inspector_page(h, L"My Defaults");
    CHECK(!IsWindowEnabled(GetDlgItem(h, 302)) && !IsWindowEnabled(GetDlgItem(h, 303)));
    expect_file(false, L"house", local_template);
    expect_prompt(L"Import My Defaults", L"metric", IDOK);
    prefs_click(h, 1);
    CHECK(IsWindowEnabled(GetDlgItem(h, 302)) && IsWindowEnabled(GetDlgItem(h, 303)));
    CHECK(get(app.templates, "metric") && GetFileAttributesW(app.templates_path) == INVALID_FILE_ATTRIBUTES);
    CHECK(preferences_save());
    Json *old = read_plan(app.preferences_path);
    CHECK(old && !is(old, "defaultMetricTemplate", "user:1") && num(old, "toolbarButtonSize") != 32);
    drop(old);
    return IDCANCEL;
}
static int failed_preference_save(HWND h) {
    inspector_page(h, L"Toolbars");
    inspector_choose(h, 1, L"40 px");
    CHECK(num(app.prefs, "toolbarButtonSize") == 40);
    CHECK(template_insert(plan(), "Trial only", "", true));
    Json *settings = app.prefs, *library = app.templates;
    CHECK(settings_action(PREFERENCES));
    preferences_init(NULL);
    import_profile();
    CHECK(settings == app.prefs && library == app.templates);
    CHECK(num(app.prefs, "toolbarButtonSize") == 40 && count(get(app.templates, "items")) == 1);
    return IDOK;
}
static int accept_settings(HWND h) {
    inspector_page(h, L"Toolbars");
    inspector_choose(h, 0, L"Drop Down");
    inspector_choose(h, 1, L"24 px");
    inspector_page(h, L"New Plans");
    inspector_choose(h, 0, L"Metric");
    expect_file(false, L"house", local_template);
    prefs_click(h, 5);
    expect_prompt(L"Plan Templates", L"Replace the existing", IDYES);
    expect_file(false, L"house", local_template);
    prefs_click(h, 5);
    CHECK(count(get(app.templates, "items")) == 1);
    inspector_page(h, L"My Defaults");
    expect_file(false, L"house", local_template);
    expect_prompt(L"Import My Defaults", L"metric", IDOK);
    prefs_click(h, 1);
    expect_file(true, L"house", local_defaults);
    prefs_click(h, 2);
    return IDOK;
}
static int forget_settings(HWND h) {
    inspector_page(h, L"My Defaults");
    expect_prompt(L"My Defaults", L"Forget saved", IDYES);
    prefs_click(h, 3);
    CHECK(!get(app.templates, "metric") && !IsWindowEnabled(GetDlgItem(h, 302)));
    return IDCANCEL;
}
static int reset_settings(HWND h) {
    inspector_page(h, L"Reset Options");
    CHECK(CheckDlgButton(h, 300, BST_CHECKED) && CheckDlgButton(h, 301, BST_CHECKED));
    return IDOK;
}
static void preferences_commands(const wchar_t *dir) {
    command(NEW_PLAN);
    command(DOCK_RESTORE);
    command(BAR_PALETTE);
    command(BAR_SIZE + 1);
    CHECK(panel_visible(P_PALETTE));
    swprintf(local_template, COUNT(local_template), L"%ls\\sample.house", dir);
    swprintf(local_defaults, COUNT(local_defaults), L"%ls\\defaults.house", dir);
    Json *t = copy(find_id(get(app.lib.data, "templates"), "blank-metric"));
    CHECK(t);
    setstr(t, "name", "Test Metric");
    setnum(settings(get(t, "plan")), "ceilingHeight", 141.5);
    Json *file = template_file(t, false);
    CHECK(save_bounded_json(local_template, file, LIMIT));
    drop(file);
    drop(t);
    CHECK(wall_add(plan(), level_id(), v(0, 0), v(100, 0), 6, "wall"));
    changed(true);
    CHECK(app.doc.last == 1);
    uint64_t catalog = json_stamp(0, app.templates);
    CHECK(preferences_save());
    expect_inspector(L"Preferences", preview_settings);
    command(PREFERENCES);
    CHECK(app.doc.last == 1 && option(app.prefs, "undoEnabled", true) && panel_visible(P_PALETTE));
    CHECK(!drawing_colors(app.prefs).dark && !is(app.prefs, "interfaceTheme", "dark"));
    CHECK(!is(app.prefs, "defaultMetricTemplate", "user:1") && num(app.prefs, "toolbarButtonSize") == 20);
    CHECK(json_stamp(0, app.templates) == catalog &&
          GetFileAttributesW(app.templates_path) == INVALID_FILE_ATTRIBUTES);
    Json *old_settings = app.prefs, *old_templates = app.templates;
    wchar_t folder[COUNT(app.templates_path)];
    wcscpy(folder, app.templates_path);
    wcscat(app.templates_path, L"\\unavailable.json");
    expect_inspector(L"Preferences", failed_preference_save);
    expect_prompt(L"HomeCraft", L"template library could not be saved", IDOK);
    command(PREFERENCES);
    wcscpy(app.templates_path, folder);
    CHECK(app.prefs == old_settings && app.templates == old_templates);
    CHECK(num(app.prefs, "toolbarButtonSize") == 20 && json_stamp(0, app.templates) == catalog);
    CHECK(GetFileAttributesW(app.templates_path) == INVALID_FILE_ATTRIBUTES);
    check_ui_idle();
    expect_inspector(L"Preferences", accept_settings);
    command(PREFERENCES);
    CHECK(!panel_visible(P_PALETTE) && num(app.prefs, "toolbarButtonSize") == 24);
    CHECK(is(app.prefs, "defaultMetricTemplate", "user:1") && is(app.prefs, "newPlanUnits", "metric"));
    Json *saved = read_plan(app.templates_path), *out = read_plan(local_defaults);
    CHECK(count(get(saved, "items")) == 1 && get(saved, "metric") &&
          is(get(out, "templateInfo"), "kind", "defaults"));
    CHECK(num(settings(out), "ceilingHeight") == 141.5);
    drop(saved);
    drop(out);
    expect_inspector(L"Preferences", forget_settings);
    command(PREFERENCES);
    CHECK(get(app.templates, "metric"));
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    CHECK(metric_plan(plan()) && num(settings(plan()), "ceilingHeight") == 141.5);
    setnum(ensure(ensure(app.prefs, "estimatingMasterList", OBJECT), "custom", OBJECT), "unitCost", 31.99);
    Json *stars = put(ensure(app.prefs, "libraryBrowser", OBJECT), "favorites", node(ARRAY));
    push(stars, string_value("test.favorite"));
    catalog = json_stamp(0, app.templates);
    uint64_t recent = json_stamp(0, get(app.prefs, "recentFiles"));
    expect_prompt(L"Preferences", L"Reset the application", IDYES);
    expect_inspector(L"Preferences", reset_settings);
    command(PREFERENCES);
    saved = read_plan(app.preferences_path);
    CHECK(saved && num(property(saved, "estimatingMasterList.custom"), "unitCost") == 31.99);
    CHECK(SAME(str(at(property(saved, "libraryBrowser.favorites"), 0)), "test.favorite"));
    CHECK(json_stamp(0, get(saved, "recentFiles")) == recent && json_stamp(0, app.templates) == catalog);
    CHECK(!get(saved, "_buttonSize") && !get(saved, "_savedDefaults") && !get(saved, "dialogPositions"));
    CHECK(is(saved, "newPlanUnits", "imperial") && !get(saved, "toolbarMode") &&
          !get(saved, "toolbarButtonSize"));
    CHECK(panel_visible(P_PALETTE) && panel_visible(P_BROWSER));
    drop(saved);
    command(NEW_PLAN);
    CHECK(!metric_plan(plan()));
    CHECK(DeleteFileW(local_template) && DeleteFileW(local_defaults) && DeleteFileW(app.templates_path));
    check_ui_idle();
}
static HWND edit_property(const char *key, bool choice) {
    browser_reveal(P_PROPERTIES, key);
    HWND host = browser_control(P_PROPERTIES, 0), input = GetDlgItem(host, choice ? 77 : 76);
    CHECK(host && TreeView_GetSelection(GetDlgItem(host, 2)));
    if (!child_shown(input)) {
        RECT area;
        GetClientRect(host, &area);
        wchar_t name[1024], use[128];
        HWND tree = GetDlgItem(host, 2);
        TVITEMW current = {.mask = TVIF_TEXT,
                           .hItem = TreeView_GetSelection(tree),
                           .pszText = name,
                           .cchTextMax = COUNT(name)};
        TreeView_GetItem(tree, &current);
        GetDlgItemTextW(host, 7, use, COUNT(use));
        fprintf(stderr, "FAILED panel %d size %ld x %ld selected %ls action %ls\n", panel_visible(P_PROPERTIES),
                area.right, area.bottom, name, use);
        RECT root, where, canvas;
        GetClientRect(app.main, &root);
        GetWindowRect(host, &where);
        GetWindowRect(app.canvas, &canvas);
        fprintf(stderr, "Host %ld x %ld, panel %ld:%ld, canvas %ld:%ld, right stacks %d\n", root.right,
                root.bottom, where.top, where.bottom, canvas.top, canvas.bottom,
                count(get(right_dock(), "groups")));
        fprintf(stderr, "FAILED property %s missing for %s, rows %u, tool %d variant %d\n", key,
                action_name(app.variant ? app.variant : app.tool),
                (unsigned)TreeView_GetCount(GetDlgItem(host, 2)), app.tool, app.variant);
    }
    CHECK(child_shown(input) && !child_shown(GetDlgItem(host, choice ? 76 : 77)));
    wchar_t label[64];
    GetDlgItemTextW(host, 7, label, COUNT(label));
    CHECK(!wcscmp(label, L"Apply") && !IsWindowEnabled(GetDlgItem(host, 7)));
    key_event(GetDlgItem(host, 2), VK_RETURN, false, false, false);
    return input;
}
static LRESULT CALLBACK interrupt_property(HWND control, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR key, DWORD_PTR data) {
    if (msg != key || (msg == CB_ADDSTRING && (!lp || wcscmp((const wchar_t *)lp, L"Crosshatch"))))
        return DefSubclassProc(control, msg, wp, lp);
    CHECK(RemoveWindowSubclass(control, interrupt_property, key));
    LRESULT result = DefSubclassProc(control, msg, wp, lp);
    *(bool *)data = true;
    browser_reveal(P_PROPERTIES, msg == CB_ADDSTRING ? "prop:bearing" : "prop:floorThickness");
    return result;
}
static void property_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    panel(P_PROPERTIES);
    HWND host = browser_control(P_PROPERTIES, 0);
    HWND tree = GetDlgItem(host, 2);
    CHECK(TreeView_GetCount(tree) >= 12);
    HWND field0 = edit_property("prop:name", false);
    CHECK(SetWindowTextW(field0, L"  Entry level  "));
    key_event(field0, VK_RETURN, false, false, false);
    CHECK(is(floor_data(), "name", "Entry level") && dirty(&app.doc));
    field0 = edit_property("prop:height", false);
    int old = app.doc.current;
    double height = num(floor_data(), "height");
    CHECK(SetWindowTextW(field0, L"1 in"));
    key_event(field0, VK_RETURN, false, false, false);
    CHECK(app.doc.current == old && num(floor_data(), "height") == height);
    key_event(field0, VK_ESCAPE, false, false, false);
    CHECK(!IsWindowEnabled(GetDlgItem(host, 7)));
    bool switched = false;
    CHECK(SetWindowTextW(field0, L"109 in"));
    CHECK(SetWindowSubclass(field0, interrupt_property, WM_GETTEXT, (DWORD_PTR)&switched));
    key_event(field0, VK_RETURN, false, false, false);
    CHECK(switched && app.doc.current == old && num(floor_data(), "height") == height);
    field0 = edit_property("prop:height", false);
    CHECK(SetWindowTextW(field0, L"9' 3 1/2\""));
    SendDlgItemMessageW(host, 7, BM_CLICK, 0, 0);
    CHECK(num(floor_data(), "height") == 111.5);
    field0 = edit_property("prop:floorThickness", false);
    CHECK(SetWindowTextW(field0, L"254 mm"));
    key_event(field0, VK_RETURN, false, false, false);
    CHECK(fabs(num(floor_data(), "floorThickness") - 10) < 1e-6);
    Json *a = wall_add(plan(), level_id(), v(0, 0), v(180, 0), 6, "wall");
    Json *b = wall_add(plan(), level_id(), v(0, 10), v(180, 10), 4, "wall");
    CHECK(a && b);
    setbool(a, "bearing", true);
    setbool(b, "bearing", false);
    select_one(a);
    changed(true);
    CHECK(TreeView_GetCount(tree) > 18);
    field0 = edit_property("prop:hatch", true);
    switched = false;
    CHECK(SetWindowSubclass(field0, interrupt_property, CB_ADDSTRING, (DWORD_PTR)&switched));
    key_event(field0, VK_ESCAPE, false, false, false);
    CHECK(switched && ComboBox_GetCount(field0) == 2 && ComboBox_GetCurSel(field0) == 1);
    field0 = edit_property("prop:hatch", true);
    int pos = ComboBox_FindStringExact(field0, -1, L"Crosshatch");
    CHECK(pos >= 0);
    old = app.doc.current;
    LRESULT slot = SendMessageW(field0, CB_GETITEMDATA, pos, 0);
    CHECK(slot >= 0 && SendMessageW(field0, CB_SETITEMDATA, pos, slot | ((LPARAM)1 << 32)) != CB_ERR);
    combo_select(host, 77, pos);
    key_event(field0, VK_RETURN, false, false, false);
    CHECK(app.doc.current == old && !is(app.sel, "hatch", "cross"));
    CHECK(SendMessageW(field0, CB_SETITEMDATA, pos, slot) != CB_ERR);
    combo_select(host, 77, pos);
    key_event(field0, VK_RETURN, false, false, false);
    CHECK(is(app.sel, "hatch", "cross"));
    CHECK(selection_count() == 1 && toggle_selection(at(get(plan(), "walls"), 1)));
    update_ui();
    field0 = edit_property("prop:bearing", true);
    CHECK(ComboBox_GetCurSel(field0) == -1);
    combo_select(host, 77, 1);
    old = app.doc.current;
    SendDlgItemMessageW(host, 7, BM_CLICK, 0, 0);
    CHECK(selection_count() == 2 && flag(selected_at(0), "bearing") && flag(selected_at(1), "bearing"));
    CHECK(app.doc.current == old + 1);
    field0 = edit_property("prop:height", false);
    CHECK(SetWindowTextW(field0, L"96 in"));
    key_event(field0, VK_RETURN, false, false, false);
    CHECK(num(selected_at(0), "height") == 96 && num(selected_at(1), "height") == 96);
    field0 = edit_property("prop:$layer", true);
    CHECK(ComboBox_GetCount(field0) > 5);
    combo_select(host, 77, 1);
    SendDlgItemMessageW(host, 7, BM_CLICK, 0, 0);
    CHECK(selection_count() == 2 && SAME(object_layer(plan(), selected_at(0), "walls"), "dimensions") &&
          SAME(object_layer(plan(), selected_at(1), "walls"), "dimensions"));
    command(UNDO);
    command(UNDO);
    command(UNDO);
    CHECK(flag(at(get(plan(), "walls"), 0), "bearing") && !flag(at(get(plan(), "walls"), 1), "bearing"));
    CHECK(num(at(get(plan(), "walls"), 0), "height") == 111.5);
    command(DOCK_RESTORE);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static void tree_text(HWND tree, HTREEITEM item, wchar_t text0[1024]) {
    TVITEMW t = {.hItem = item, .mask = TVIF_TEXT, .pszText = text0, .cchTextMax = 1024};
    CHECK(item && TreeView_GetItem(tree, &t));
}
static double scope_total(HWND tree, int cmd, char category[256]) {
    wchar_t title[1024], cost[96];
    Json *source = list_source(cmd), *report = materials_list(plan(), source, true),
         *rows = get(report, "rows");
    double total = num(report, "total");
    swprintf(cost, COUNT(cost), L"$%.2f", total);
    tree_text(tree, TreeView_GetRoot(tree), title);
    CHECK(total > 0 && wcsstr(title, cost) && count(rows));
    snprintf(category, 256, "%s", text(at(rows, 0), "category"));
    drop(report);
    drop(source);
    return total;
}
static int update_taxes(HWND h) {
    inspector_page(h, L"Estimating");
    inspector_change(h, 1, L"7");
    return IDOK;
}
static void estimate_panel_commands(void) {
    command(NEW_PLAN);
    CHECK(add_level(plan(), NULL, false));
    Json *levels = get(plan(), "levels");
    for (int i = 0; i < 2; i++) {
        V corners[] = {{0, 0}, {144, 0}, {144, 120}, {0, 120}};
        for (int j = 0; j < 4; j++)
            CHECK(wall_add(plan(), id(at(levels, i)), corners[j], corners[(j + 1) % 4], 6, "wall"));
    }
    changed(true);
    panel(P_ESTIMATE);
    HWND h = browser_control(P_ESTIMATE, 0), tree = GetDlgItem(h, 2);
    CHECK(child_shown(GetDlgItem(h, 78)) && child_shown(GetDlgItem(h, 79)));
    CHECK(IsDlgButtonChecked(h, 78) == BST_CHECKED);
    char category[256], key[320];
    double total = scope_total(tree, ESTIMATE, category);
    SendDlgItemMessageW(h, 79, BM_CLICK, 0, 0);
    CHECK(is(get(app.prefs, "estimatingList"), "panelScope", "level"));
    double here0 = scope_total(tree, COST_FLOOR, category);
    CHECK(here0 < total);
    browser_reveal(P_ESTIMATE, "rate");
    wchar_t label[1024], hint[1024] = {0};
    tree_text(tree, TreeView_GetSelection(tree), label);
    CHECK(wcsstr(label, L"per sq ft"));
    snprintf(key, sizeof key, "category:%s", category);
    browser_reveal(P_ESTIMATE, key);
    HTREEITEM item = TreeView_GetSelection(tree);
    tree_text(tree, item, label);
    CHECK(wcsstr(label, L"$"));
    NMTVGETINFOTIPW tip = {
        .hdr = {tree, 2, TVN_GETINFOTIPW}, .hItem = item, .pszText = hint, .cchTextMax = COUNT(hint)};
    SendMessageW(h, WM_NOTIFY, 2, (LPARAM)&tip);
    CHECK(wcsstr(hint, L"% of subtotal") && wcsstr(hint, L"labor $"));
    TVITEMW row = {.mask = TVIF_PARAM, .hItem = item};
    CHECK(TreeView_GetItem(tree, &row));
    NMTVCUSTOMDRAW draw = {.nmcd = {.hdr = {tree, 2, NM_CUSTOMDRAW},
                                    .dwDrawStage = CDDS_PREPAINT,
                                    .dwItemSpec = (DWORD_PTR)item,
                                    .lItemlParam = row.lParam}};
    CHECK(SendMessageW(h, WM_NOTIFY, 2, (LPARAM)&draw) == CDRF_NOTIFYITEMDRAW);
    draw.nmcd.dwDrawStage = CDDS_ITEMPREPAINT;
    CHECK(SendMessageW(h, WM_NOTIFY, 2, (LPARAM)&draw) == CDRF_NOTIFYPOSTPAINT);
    HDC dc = CreateCompatibleDC(NULL);
    HBITMAP image0 = CreateBitmap(900, 900, 1, 32, NULL);
    HGDIOBJ old = SelectObject(dc, image0);
    CHECK(dc && image0 && old);
    draw.nmcd.hdc = dc;
    draw.nmcd.dwDrawStage = CDDS_ITEMPOSTPAINT;
    SendMessageW(h, WM_NOTIFY, 2, (LPARAM)&draw);
    SelectObject(dc, old);
    CHECK(DeleteObject(image0) && DeleteDC(dc));
    key_event(tree, VK_RETURN, false, false, false);
    HWND list = workspace_find(ESTIMATE);
    CHECK(list && workspace_active() == list);
    GetDlgItemTextW(list, 22, label, COUNT(label));
    wide(hint, COUNT(hint), category);
    CHECK(!wcscmp(label, hint) && ListView_GetItemCount(GetDlgItem(list, 10)) > 0);
    command(VIEW_CLOSE);
    SendDlgItemMessageW(h, 78, BM_CLICK, 0, 0);
    CHECK(scope_total(tree, ESTIMATE, category) == total);
    browser_reveal(P_ESTIMATE, "estimateSettings");
    expect_inspector(L"Estimating Defaults", update_taxes);
    SendDlgItemMessageW(h, 7, BM_CLICK, 0, 0);
    CHECK(num(get(plan(), "estimateSettings"), "taxRate") == 7);
    CHECK(scope_total(tree, ESTIMATE, category) > total);
    command(UNDO);
    CHECK(scope_total(tree, ESTIMATE, category) == total);
    command(DOCK_RESTORE);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static void library_routes(void) {
    const struct {
        int cmd;
        const char *folder;
        int n;
    } routes[] = {{STYLE_LIBRARY, "core/Architectural/Doors", 21},
                  {CAB_LIBRARY, "core/Architectural/Cabinets", 81},
                  {FX_APPLIANCES, "core/Interiors/Appliances", 86},
                  {FX_PLUMBING, "core/Interiors/Bath and Kitchen Fixtures", 68},
                  {FX_FIREPLACES, "core/Architectural/Fireplaces", 9},
                  {PLANT_LIBRARY, "core/Exteriors/Plants", 134},
                  {MATERIAL_PANEL, "core/Materials", 376},
                  {PAINT_TOOL, "core/Materials", 376}};
    command(NEW_PLAN);
    command(LIBRARY_PANEL);
    HWND h = browser_control(P_BROWSER, 0), list = GetDlgItem(h, 60);
    CHECK(list && panel_visible(P_BROWSER));
    if (IsDlgButtonChecked(h, 65) == BST_CHECKED)
        SendMessageW(h, WM_COMMAND, 65, 0);
    for (int i = 0; i < COUNT(routes); i++) {
        CHECK(catalog_search(h, L"not inside the catalog") == 0);
        command(routes[i].cmd);
        CHECK(panel_visible(P_BROWSER) && !GetWindowTextLengthW(GetDlgItem(h, 1)));
        CHECK(is(get(app.prefs, "libraryBrowser"), "folder", routes[i].folder));
        CHECK(catalog_total(routes[i].folder, L"", true) == routes[i].n);
        CHECK(ListView_GetItemCount(list) == catalog_total(routes[i].folder, L"", false));
        if (routes[i].cmd == PAINT_TOOL)
            CHECK(app.tool == PAINT_TOOL);
        show_first(h);
        key_event(list, VK_RETURN, false, false, false);
        if (i == 0)
            CHECK(opening_tool() && num(app.tool_options, "library") == 1);
        else if (i < 6)
            CHECK(app.tool == PLACE && app.item);
        else
            CHECK(app.tool == PAINT_TOOL && paint_current());
        command(SELECT_TOOL);
    }
    CHECK(!flag(get(app.prefs, "libraryBrowser"), "subfolders"));
    SendMessageW(h, WM_COMMAND, 65, 0);
    panel_close(P_BROWSER);
    command(PROJECT_PANEL);
    HWND tree = browser_control(P_PROJECT, 2);
    wchar_t title[1024];
    tree_text(tree, TreeView_GetSelection(tree), title);
    CHECK(panel_visible(P_PROJECT) && !wcscmp(title, L"Cameras"));
    panel_close(P_PROJECT);
    check_ui_idle();
}
static int compact_picture(HWND h, HWND tree, HTREEITEM node0) {
    TVITEMW t = {.mask = TVIF_IMAGE | TVIF_SELECTEDIMAGE, .hItem = node0};
    for (int i = 0; i < 4; i++) {
        CHECK(TreeView_GetItem(tree, &t));
        if (t.iImage >= 0)
            break;
        SendMessageW(h, WM_TIMER, 3, 0);
    }
    CHECK(t.iImage >= 0 && t.iImage < 256 && t.iSelectedImage == t.iImage);
    HIMAGELIST icons = TreeView_GetImageList(tree, TVSIL_NORMAL);
    int width, height;
    CHECK(icons && ImageList_GetIconSize(icons, &width, &height) && width == 36 && height == width);
    return t.iImage;
}
static void compact_commands(void) {
    const wchar_t *queries[] = {L"3068 hinged", L"shape-box"};
    const int panels[] = {P_OPENINGS, P_LIBRARY};
    for (int i = 0; i < COUNT(panels); i++) {
        panel(panels[i]);
        HWND h = browser_control(panels[i], 0), tree = GetDlgItem(h, 2);
        CHECK(tree && panel_visible(panels[i]));
        if (!i) {
            wchar_t root[1024];
            tree_text(tree, TreeView_GetRoot(tree), root);
            CHECK(!wcscmp(root, L"Doors"));
            CHECK(!wcscmp(panel_title(P_OPENINGS), L"Doors & Windows"));
        }
        CHECK(SetDlgItemTextW(h, 1, queries[i]));
        SendMessageW(h, WM_TIMER, 1, 0);
        HTREEITEM selected = TreeView_GetRoot(tree);
        CHECK(selected && TreeView_GetCount(tree) > 0);
        CHECK(TreeView_SelectItem(tree, selected));
        int index = compact_picture(h, tree, selected);
        CHECK(index == compact_picture(h, tree, selected));
        key_event(tree, VK_RETURN, false, false, false);
        if (!i)
            CHECK(opening_tool() && num(app.tool_options, "library") == 1 && is(app.style, "kind", "door"));
        else
            CHECK(app.tool == PLACE && is(app.item, "id", "shape-box"));
        command(SELECT_TOOL);
        CHECK(SetDlgItemTextW(h, 1, i ? L"shape-cylinder" : L"door-shaker"));
        SendMessageW(h, WM_TIMER, 1, 0);
        CHECK(TreeView_GetCount(tree) == 1);
        CHECK(index != compact_picture(h, tree, TreeView_GetRoot(tree)));
        panel_close(panels[i]);
    }
    check_ui_idle();
}
static void type_property(const char *name, const wchar_t *value) {
    HWND input = edit_property(name, false);
    CHECK(SetWindowTextW(input, value));
    CHECK(IsWindowEnabled(GetDlgItem(GetParent(input), 7)));
    key_event(input, VK_RETURN, false, false, false);
}
static void choose_property(const char *name, const wchar_t *value) {
    HWND input = edit_property(name, true);
    int pos = ComboBox_FindStringExact(input, -1, value);
    CHECK(pos >= 0);
    combo_select(GetParent(input), 77, pos);
    key_event(input, VK_RETURN, false, false, false);
}
static int new_wall_thickness(HWND h) {
    inspector_page(h, L"New wall");
    inspector_change(h, 0, L"12 in");
    return IDOK;
}
static int concurrent_wall_settings(HWND h) {
    new_wall_thickness(h);
    wall_preset(ROOM, 0)->width = 9;
    return IDOK;
}
static int new_railing_height(HWND h) {
    inspector_page(h, L"New railing");
    inspector_change(h, 1, L"44 in");
    return IDOK;
}
static int concurrent_railing_settings(HWND h) {
    new_railing_height(h);
    wall_preset(HALF_WALL, DRAW_RAILING)->height = 40;
    return IDOK;
}
static int new_deck_height(HWND h) {
    inspector_page(h, L"Platform");
    inspector_change(h, 6, L"43 in");
    return IDOK;
}
static int concurrent_deck_settings(HWND h) {
    new_deck_height(h);
    app.deck_preset[0].rail = 39;
    return IDOK;
}
static void drawing_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    panel(P_PROPERTIES);
    int rev = app.doc.current;
    command(EXTERIOR);
    expect_inspector(L"New Walls", concurrent_wall_settings);
    command(NEW_WALL_OPTIONS);
    CHECK(drawing_width(EXTERIOR, 0) == 9);
    expect_inspector(L"New Walls", new_wall_thickness);
    command(NEW_WALL_OPTIONS);
    CHECK(drawing_width(EXTERIOR, 0) == 12);
    command(RESET_WALL_OPTIONS);
    type_property("prop:width", L"8 1/2 in");
    CHECK(drawing_width(EXTERIOR, 0) == 8.5);
    type_property("prop:height", L"102 in");
    CHECK(drawing_height(EXTERIOR, 0) == 102);
    command(RESET_WALL_OPTIONS);
    CHECK(!wall_preset(EXTERIOR, 0)->width);
    command(DRAW_RAILING);
    expect_inspector(L"New Railings", concurrent_railing_settings);
    command(NEW_WALL_OPTIONS);
    CHECK(drawing_height(HALF_WALL, DRAW_RAILING) == 40);
    expect_inspector(L"New Railings", new_railing_height);
    command(NEW_WALL_OPTIONS);
    CHECK(drawing_height(HALF_WALL, DRAW_RAILING) == 44);
    command(RESET_WALL_OPTIONS);
    type_property("prop:height", L"3' 6\"");
    CHECK(drawing_height(HALF_WALL, DRAW_RAILING) == 42);
    command(RESET_WALL_OPTIONS);
    command(STAIR);
    type_property("prop:width", L"50 in");
    CHECK(app.stair_preset.width[0] == 50);
    command(RESET_STAIR_OPTIONS);
    command(BEAM);
    type_property("prop:plies", L"3");
    CHECK(app.beam_preset.plies == 3);
    command(RESET_BEAM_OPTIONS);
    command(DECK);
    choose_property("prop:edges", L"No railing");
    Json *deck = deck_preset(DECK);
    CHECK(is(deck, "edges", "open"));
    drop(deck);
    expect_inspector(L"New Deck Settings", concurrent_deck_settings);
    command(NEW_DECK_OPTIONS);
    CHECK(app.deck_preset[0].rail == 39);
    expect_inspector(L"New Deck Settings", new_deck_height);
    command(NEW_DECK_OPTIONS);
    CHECK(app.deck_preset[0].rail == 43);
    command(RESET_DECK_OPTIONS);
    command(ROOF_PLANE);
    type_property("prop:overhang", L"18 in");
    CHECK(app.roof_preset.overhang_set && plane_overhang() == 18);
    command(RESET_ROOF_OPTIONS);
    command(WINDOW_TOOL);
    type_property("prop:sill", L"1' 10\"");
    Json *window = opening_preset();
    CHECK(num(window, "sill") == 22);
    drop(window);
    command(RESET_OPENING_OPTIONS);
    command(STYLES);
    type_property("prop:width", L"38 in");
    CHECK(num(app.tool_options, "width") == 38);
    command(PAINT_TOOL);
    panel(P_PROPERTIES);
    choose_property("prop:scope", L"Room");
    CHECK(is(get(app.prefs, "materials"), "scope", "room"));
    CHECK(app.doc.current == rev && !dirty(&app.doc));
    command(CAM_PLACE);
    type_property("prop:eyeHeight", L"66 in");
    CHECK(num(camera_defaults(plan()), "eyeHeight") == 66 && app.doc.current == rev + 1);
    command(UNDO);
    CHECK(num(camera_defaults(plan()), "eyeHeight") != 66);
    command(COLD);
    type_property("prop:size", L"1 1/4 in");
    CHECK(num(property(settings(plan()), "mepDefaults.cold"), "size") == 1.25);
    command(UNDO);
    command(SITE_FENCE);
    type_property("prop:height", L"84 in");
    CHECK(app.site_preset.height == 84 && !dirty(&app.doc));
    command(RESET_SITE_OPTIONS);
    command(SELECT_TOOL);
    CHECK(!dirty(&app.doc));
    panel_close(P_PROPERTIES);
    check_ui_idle();
}
static void placement_choice_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    panel(P_PROPERTIES);
    command(CAB_BASE);
    choose_property("prop:$item", L"Sink Base");
    CHECK(is(app.item, "id", "cab-sink-base"));
    char size[64];
    wchar_t width[64];
    plan_length(size, 42, plan());
    wide(width, COUNT(width), size);
    choose_property("prop:$width", width);
    CHECK(num(app.tool_options, "width") == 42);
    command(BEAM);
    CHECK(tool_escape(false) && app.tool == PLACE && is(app.item, "id", "cab-sink-base"));
    CHECK(num(app.tool_options, "width") == 42 && app.variant == CAB_BASE);
    CHECK(!dirty(&app.doc));
    place_at(v(96, 48));
    Json *cab = at(get(plan(), "objects"), 0);
    CHECK(is(cab, "catalogId", "cab-sink-base") && num(cab, "width") == 42);
    command(UNDO);
    command(COLD);
    sketch_point(v(32, 32));
    CHECK(count(app.sketch) == 1);
    choose_property("prop:$system", L"Hot Water Pipe");
    CHECK(app.variant == HOT && app.tool == HOT && count(app.sketch) == 1);
    sketch_point(v(128, 32));
    CHECK(sketch_key(VK_RETURN));
    Json *run = at(get(plan(), "mepRuns"), 0);
    CHECK(is(run, "kind", "hot") && count(get(run, "pts")) == 2);
    command(UNDO);
    command(SELECT_TOOL);
    Json *p = plan(), *l = floor_data(), *catalog = get(app.lib.data, "items");
    Json *sw = new_item(p, l, get(catalog, "el-switch"), v(32, 32), 0);
    Json *a = new_item(p, l, get(catalog, "el-light-flush"), v(132, 32), 0);
    Json *c = new_item(p, l, get(catalog, "el-light-track"), v(232, 32), 0);
    CHECK(sw && a && c);
    changed(true);
    command(WIRE);
    choose_property("prop:$from", L"First device (home run)");
    CHECK(app.wire_star);
    wire_click(xy(sw), false);
    CHECK(app.wire_first == sw);
    wire_click(xy(a), false);
    wire_click(xy(c), false);
    Json *wires = get(plan(), "wires");
    CHECK(count(wires) == 2 && is(at(wires, 0), "from", id(sw)) && is(at(wires, 1), "from", id(sw)));
    CHECK(is(at(wires, 0), "to", id(a)) && is(at(wires, 1), "to", id(c)));
    choose_property("prop:$from", L"Previous device (daisy chain)");
    CHECK(!app.wire_star);
    command(SELECT_TOOL);
    panel_close(P_PROPERTIES);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static void placement_default_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    panel(P_PROPERTIES);
    command(EL_OUTLET);
    Json *before = app.item;
    CHECK(app.tool == PLACE && before == electrical_slot(plan(), "outlet110"));
    HWND properties = browser_control(P_PROPERTIES, 0);
    RECT original;
    CHECK(GetClientRect(properties, &original));
    CHECK(SetWindowPos(properties, NULL, 0, 0, 300, 80, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE));
    choose_property("prop:electrical.library.outlet110", L"USB Outlet");
    CHECK(SetWindowPos(properties, NULL, 0, 0, original.right, original.bottom,
                       SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE));
    CHECK(is(app.item, "id", "el-outlet-usb") && app.item == electrical_slot(plan(), "outlet110"));
    command(UNDO);
    CHECK(app.item == before);
    command(REDO);
    CHECK(is(app.item, "id", "el-outlet-usb"));
    command(UNDO);
    command(EL_LIGHT);
    choose_property("prop:electrical.library.lightCeiling", L"Track Light (3 heads)");
    CHECK(is(app.item, "id", "el-light-track"));
    command(UNDO);
    command(DIM_POINTS);
    choose_property("prop:p2pOrientation", L"Horizontal");
    CHECK(is(get(settings(plan()), "dimStyle"), "p2pOrientation", "horizontal"));
    CHECK(dim_draw(v(20, 20), v(124, 78)));
    Json *dims = dim_preview(v(150, 49));
    CHECK(is(at(dims, 0), "kind", "horizontal"));
    drop(dims);
    CHECK(dim_click(v(150, 49)));
    CHECK(is(at(get(plan(), "dimensions"), 0), "kind", "horizontal"));
    command(UNDO);
    command(UNDO);
    command(SELECT_TOOL);
    CHECK(!dirty(&app.doc));
    panel_close(P_PROPERTIES);
    check_ui_idle();
}
static void dialog_press(HWND h, int id0) {
    CHECK(IsWindowEnabled(GetDlgItem(h, id0)));
    SendMessageW(h, WM_COMMAND, MAKEWPARAM(id0, BN_CLICKED), (LPARAM)GetDlgItem(h, id0));
}
static void dialog_pick(HWND h, int id0, int n) {
    CHECK(ListBox_SetCurSel(GetDlgItem(h, id0), n) == n);
    SendMessageW(h, WM_COMMAND, MAKEWPARAM(id0, LBN_SELCHANGE), (LPARAM)GetDlgItem(h, id0));
}
static int edit_toolbar_buttons(HWND h) {
    HWND commands = GetDlgItem(h, 11), buttons = GetDlgItem(h, 13);
    CHECK(ComboBox_GetCount(GetDlgItem(h, 12)) > 1);
    CHECK(SetDlgItemTextW(h, 10, L"detail browser"));
    int pos = ListBox_FindString(commands, -1, L"Detail Browser");
    CHECK(pos >= 0);
    dialog_pick(h, 11, pos);
    int n = ListBox_GetCount(buttons);
    CHECK(n > 0);
    dialog_press(h, 14);
    CHECK(ListBox_GetCount(buttons) == n + 1 && ListBox_GetCurSel(buttons) == n);
    CHECK(!IsWindowEnabled(GetDlgItem(h, 14)));
    dialog_press(h, 16);
    CHECK(ListBox_GetCurSel(buttons) == n - 1);
    dialog_press(h, 17);
    dialog_press(h, 15);
    CHECK(ListBox_GetCount(buttons) == n && IsWindowEnabled(GetDlgItem(h, 14)));
    dialog_press(h, 14);
    return IDOK;
}
static int restore_toolbar_buttons(HWND h) {
    HWND list = GetDlgItem(h, 13);
    CHECK(ListBox_FindString(list, -1, L"Detail Browser") >= 0);
    dialog_press(h, 19);
    CHECK(ListBox_FindString(list, -1, L"Detail Browser") == LB_ERR);
    return IDOK;
}
static int cancel_toolbar_buttons(HWND h) {
    restore_toolbar_buttons(h);
    return IDCANCEL;
}
static int save_workspace(HWND h) {
    CHECK(SetDlgItemTextW(h, 10, L"  Details  "));
    dialog_press(h, 11);
    CHECK(ListBox_GetCount(GetDlgItem(h, 12)) == 1);
    return IDCANCEL;
}
static int select_workspace(HWND h) {
    dialog_pick(h, 12, 0);
    wchar_t name[100];
    CHECK(GetDlgItemTextW(h, 10, name, COUNT(name)) && !wcscmp(name, L"Details"));
    dialog_press(h, IDOK);
    return IDOK;
}
static int delete_workspace(HWND h) {
    expect_prompt(L"Workspaces", L"Delete", IDYES);
    dialog_press(h, 13);
    CHECK(!ListBox_GetCount(GetDlgItem(h, 12)));
    return IDCANCEL;
}
static int title_options(HWND h) {
    wchar_t keywords[160];
    CHECK(GetDlgItemTextW(h, 302, keywords, COUNT(keywords)) &&
          !wcscmp(keywords, L"schedule, legend, site, plot, render"));
    inspector_check(h, 0, true);
    inspector_choose(h, 1, L"Existing");
    inspector_change(h, 2, L"");
    inspector_check(h, 6, true);
    inspector_change(h, 8, L"20");
    return IDOK;
}
static int inspect_tool_guide(HWND h) {
    CHECK(ListBox_GetCount(GetDlgItem(h, 12)) > 50);
    CHECK(SetDlgItemTextW(h, 10, L"detail browser"));
    CHECK(ListBox_GetCount(GetDlgItem(h, 12)) > 0);
    CHECK(GetWindowTextLengthW(GetDlgItem(h, 15)) > 20);
    CHECK(SetDlgItemTextW(h, 10, L"missing-tool-93241"));
    CHECK(!ListBox_GetCount(GetDlgItem(h, 12)) && !IsWindowEnabled(GetDlgItem(h, IDOK)));
    return IDCANCEL;
}
static int inspect_proposal(HWND h) {
    CHECK(ListBox_GetCount(GetDlgItem(h, 16)) == 4);
    CHECK(IsWindowEnabled(GetDlgItem(h, IDOK)));
    dialog_press(h, 17);
    dialog_press(h, 18);
    return IDOK;
}
static void import_commands(const wchar_t *dir) {
    command(NEW_PLAN);
    wchar_t path[1024], folder[1024], latest[1200];
    swprintf(path, COUNT(path), L"%ls\\proposal.hcplan", dir);
    CHECK(save_bytes(path, "{\"walls\":[{\"x1\":0,\"y1\":0,\"x2\":120,\"y2\":0,"
        "\"openings\":[{\"kind\":\"window\",\"width\":24,\"offset\":60}]},"
        "{\"x1\":120,\"y1\":0,\"x2\":120,\"y2\":96},"
        "{\"x1\":120,\"y1\":96,\"x2\":0,\"y2\":96},"
        "{\"x1\":0,\"y1\":96,\"x2\":0,\"y2\":0}],"
        "\"rooms\":[{\"name\":\"Office\",\"x\":58,\"y\":42}]}"));
    DWORD n = GetEnvironmentVariableW(L"LOCALAPPDATA", folder, COUNT(folder));
    if (n && n < COUNT(folder)) {
        swprintf(latest, COUNT(latest), L"%ls\\HomeCraft\\Latest.hcplan", folder);
        if (GetFileAttributesW(latest) != INVALID_FILE_ATTRIBUTES)
            expect_choice(L"Create Floor Plan", L"Choose a PDF");
    }
    expect_file(false, L"png", path);
    expect_step((DialogStep){242, L"Create Floor Plan", NULL, inspect_proposal});
    expect_prompt(L"Create Floor Plan", L"Detected 1", IDYES);
    command(command_id("file.trace"));
    CHECK(count(get(plan(), "walls")) == 4 && count(get(plan(), "openings")) == 1);
    CHECK(is(at(get(plan(), "roomTags"), 0), "name", "Office"));
    command(UNDO);
    CHECK(!count(get(plan(), "walls")) && !dirty(&app.doc));
    CHECK(DeleteFileW(path));
    swprintf(path, COUNT(path), L"%ls\\workspace.csv", dir);
    CHECK(save_bytes(path, "Type,Name,Value\nmacro,office_note,For review\n"
        "hotkey,cad.detailBrowser,Ctrl+Shift+F9\ntoolbar,Standard,file.open\n"
        "toolbar,Standard,cad.detailBrowser\nhotkey,no.such.tool,F6\n"));
    expect_file(false, L"zip", path);
    expect_choice(L"Review Workspace Import", L"office_note");
    expect_prompt(L"Import Workspace", L"Save 3", IDYES);
    command(command_id("customize.import"));
    Json *imported = get(at(get(app.prefs, "workspaces"), 0), "settings");
    CHECK(count(get(get(imported, "hotkeys"), "cad.detailBrowser")) == 1);
    CHECK(count(get(get(get(imported, "toolbarButtons"), "default|plan"), "standard")) == 2);
    CHECK(!get(app.prefs, "toolbarButtons"));
    expect_step((DialogStep){239, NULL, NULL, delete_workspace});
    command(command_id("customize.workspaces"));
    CHECK(is(at(get(settings(plan()), "textMacros"), 0), "name", "office_note"));
    command(UNDO);
    CHECK(!dirty(&app.doc));
    CHECK(DeleteFileW(path));
    swprintf(path, COUNT(path), L"%ls\\keys.xml", dir);
    CHECK(save_bytes(path, "<UserHotkeys><command><id>360</id><keyCodes>W, A</keyCodes></command>"
        "<command><id>99999</id><keyCodes>G</keyCodes></command></UserHotkeys>"));
    expect_file(false, L"zip", path);
    expect_choice(L"Review Workspace Import", L"wall");
    expect_prompt(L"Import Workspace", L"Save 1", IDYES);
    command(command_id("customize.import"));
    imported = get(at(get(app.prefs, "workspaces"), 0), "settings");
    CHECK(count(get(get(imported, "hotkeys"), "wall")) == 1);
    CHECK(!get(get(imported, "hotkeys"), "Chief #99999"));
    Json *old_keys = get(app.prefs, "hotkeys") ? copy(get(app.prefs, "hotkeys")) : NULL;
    put(app.prefs, "hotkeys", copy(get(imported, "hotkeys")));
    command(SELECT_TOOL);
    key_event(app.canvas, 'W', false, false, false);
    CHECK(app.tool == SELECT_TOOL);
    key_event(app.canvas, 'A', false, false, false);
    CHECK(app.tool == EXTERIOR);
    command(SELECT_TOOL);
    if (old_keys)
        put(app.prefs, "hotkeys", old_keys);
    else
        unset(app.prefs, "hotkeys");
    expect_step((DialogStep){239, NULL, NULL, delete_workspace});
    command(command_id("customize.workspaces"));
    CHECK(DeleteFileW(path));
    check_ui_idle();
}
static int review_shortcuts(HWND h) {
    HWND list = GetDlgItem(h, 11);
    CHECK(ListBox_FindString(list, -1, L"New Project   Ctrl+Alt+N   (skipped)") >= 0);
    CHECK(ListBox_FindString(list, -1, L"Released: Ctrl+F   Build Foundation") >= 0);
    CHECK(ListBox_FindString(list, -1, L"Window   Ctrl+J   (conflict)") >= 0);
    CHECK(ListBox_FindString(list, -1, L"Find/Replace Text   Ctrl+F") >= 0);
    return 1;
}
static int settle_shortcuts(HWND h) {
    wchar_t option[120];
    CHECK(ListBox_GetCount(GetDlgItem(h, 10)) == 2);
    CHECK(IsDlgButtonChecked(h, 11) && !IsDlgButtonChecked(h, 12));
    dialog_press(h, 12);
    CHECK(!IsDlgButtonChecked(h, 11) && IsDlgButtonChecked(h, 12));
    /* Your own shortcut stays unless you pick the imported one. */
    dialog_pick(h, 10, 1);
    CHECK(!IsDlgButtonChecked(h, 11) && IsDlgButtonChecked(h, 12));
    CHECK(GetDlgItemTextW(h, 12, option, COUNT(option)) && !wcscmp(option, L"Keep mine: Hinged Door"));
    dialog_press(h, 13);
    CHECK(IsDlgButtonChecked(h, 11));
    dialog_pick(h, 10, 0);
    CHECK(IsDlgButtonChecked(h, 12));
    dialog_press(h, IDOK);
    return IDOK;
}
static int settled_shortcuts(HWND h) {
    HWND list = GetDlgItem(h, 11);
    CHECK(ListBox_FindString(list, -1, L"Window   Ctrl+J   (conflict)") < 0);
    CHECK(ListBox_FindString(list, -1, L"Released: Ctrl+J   Hinged Door") >= 0);
    CHECK(ListBox_FindString(list, -1, L"Transform/Replicate Object   F11   (skipped)") >= 0);
    return 1;
}
static int use_workspace(HWND h) {
    dialog_pick(h, 12, 0);
    dialog_press(h, IDOK);
    return IDOK;
}
static void import_shortcuts(const wchar_t *dir) {
    command(NEW_PLAN);
    CHECK(!get(app.prefs, "hotkeys") && !get(app.prefs, "workspaces"));
    Json *mine = node(ARRAY);
    push(mine, string_value("Ctrl+J"));
    put(app.prefs, "hotkeys", node(OBJECT));
    put(get(app.prefs, "hotkeys"), "door", mine);
    const uint64_t before = json_stamp(0, get(app.prefs, "hotkeys"));
    wchar_t path[1024];
    swprintf(path, COUNT(path), L"%ls\\shortcuts.xml", dir);
    static const struct {
        int id;
        const char *keys;
    } keys[] = {{21000, "Ctrl+F"}, {683, "Ctrl+0"}, {394, "Shift+G"}, {757, "D, M"}, {360, "W, A"},
                {791, "K, W"}, {240, "Shift+M"}, {20056, "Shift+M"}, {202, "L"}, {492, "L"},
                {341, "Ctrl+J"}, {762, "F11"}, {4001, "F11"}, {23958, "Ctrl+Alt+N"}};
    char xml[2048] = "<UserHotkeys>";
    for (int i = 0; i < COUNT(keys); i++) {
        size_t n = strlen(xml);
        snprintf(xml + n, sizeof xml - n, "<command><id>%d</id><keyCodes>%s</keyCodes></command>",
                 keys[i].id, keys[i].keys);
    }
    CHECK(strlen(xml) + 15 < sizeof xml);
    strcat(xml, "</UserHotkeys>");
    CHECK(save_bytes(path, xml));
    const int find = command_id("edit.findReplace"), foundation = command_id("foundation.build");
    CHECK(find && foundation && shortcut_token(PLAN_VIEW, "Ctrl+F") == foundation);
    expect_file(false, L"zip", path);
    expect_step((DialogStep){206, L"Review Workspace Import", NULL, review_shortcuts});
    expect_step((DialogStep){257, L"Shortcut Conflicts", NULL, settle_shortcuts});
    expect_step((DialogStep){206, L"Review Workspace Import", NULL, settled_shortcuts});
    expect_prompt(L"Import Workspace", L"Save 12", IDYES);
    command(command_id("customize.import"));
    CHECK(!step_count && count(get(app.prefs, "workspaces")) == 1);
    /* Nothing changes until the workspace is used. */
    CHECK(before == json_stamp(0, get(app.prefs, "hotkeys")));
    CHECK(shortcut_token(PLAN_VIEW, "Ctrl+F") == foundation && shortcut_token(PLAN_VIEW, "Ctrl+J") == DOOR);
    expect_step((DialogStep){239, L"Workspaces", NULL, use_workspace});
    command(command_id("customize.workspaces"));
    CHECK(shortcut_command('F', true, false, false) == find);
    CHECK(shortcut_command('0', true, false, false) == foundation);
    CHECK(shortcut_command('G', false, true, false) == FLOOR_VIEW);
    CHECK(shortcut_command('J', true, false, false) == WINDOW_TOOL);
    CHECK(shortcut_command(VK_F11, false, false, false) == command_id("window.tileH"));
    CHECK(shortcut_token(PLAN_VIEW, "Shift+M") == DOWN_FLOOR && shortcut_token(SHEETS, "Shift+M") == LY_NEXT);
    CHECK(shortcut_token(PLAN_VIEW, "L") == LINE_TOOL && shortcut_token(SHEETS, "L") == LY_LINE);
    CHECK(shortcut_token(ORBIT_VIEW, "L") == command_id("view3d.moveLeft"));
    command(SELECT_TOOL);
    key_event(app.canvas, 'D', false, false, false);
    CHECK(app.tool == SELECT_TOOL);
    key_event(app.canvas, 'M', false, false, false);
    CHECK(app.tool == DIMENSION && app.variant == DIM_POINTS);
    command(SELECT_TOOL);
    key_event(app.canvas, 'W', false, false, false);
    key_event(app.canvas, 'A', false, false, false);
    CHECK(app.tool == EXTERIOR);
    command(SELECT_TOOL);
    /* K waits for K, W. Another key first finishes K on its own. */
    key_event(app.canvas, 'K', false, false, false);
    CHECK(app.tool == SELECT_TOOL);
    key_event(app.canvas, 'Z', false, false, false);
    CHECK(app.tool == CIRCLE_TOOL);
    command(SELECT_TOOL);
    key_event(app.canvas, 'K', false, false, false);
    key_event(app.canvas, 'W', false, false, false);
    CHECK(app.tool == INTERIOR);
    command(SELECT_TOOL);
    key_event(app.canvas, 'K', false, false, false);
    key_event(app.canvas, 'L', false, false, false);
    CHECK(app.tool == LINE_TOOL);
    command(SELECT_TOOL);
    /* Shift makes a different shortcut, not the first key of a sequence. */
    CHECK(!shortcut_command('W', false, true, false));
    key_event(app.canvas, 'W', false, true, false);
    key_event(app.canvas, 'A', false, false, false);
    CHECK(app.tool != EXTERIOR);
    command(SELECT_TOOL);
    expect_step((DialogStep){239, NULL, NULL, delete_workspace});
    command(command_id("customize.workspaces"));
    unset(app.prefs, "hotkeys");
    CHECK(!dirty(&app.doc) && !get(app.prefs, "workspaces"));
    CHECK(DeleteFileW(path));
    check_ui_idle();
}
/* Synthetic project archives for whole project imports. */
typedef struct {
    BYTE data[40000], list[2000];
    size_t n, listed;
    int count;
} TestZip;
static void zip_add(TestZip *zip, const char *name, const void *bytes, size_t n) {
    uint32_t crc = ~0u;
    for (size_t i = 0; i < n; i++) {
        crc ^= ((const BYTE *)bytes)[i];
        for (int k = 0; k < 8; k++)
            crc = crc >> 1 ^ (crc & 1 ? 0xedb88320u : 0);
    }
    size_t len = strlen(name), at = zip->n;
    CHECK(at + n + len + 200 < sizeof zip->data && zip->listed + len + 46 < sizeof zip->list);
    BYTE info[26] = {20};
    put32(info + 10, ~crc);
    put32(info + 14, (uint32_t)n);
    put32(info + 18, (uint32_t)n);
    info[22] = (BYTE)len;
    memcpy(zip->data + at, "PK\3\4", 4);
    memcpy(zip->data + at + 4, info, 26);
    memcpy(zip->data + at + 30, name, len);
    memcpy(zip->data + at + 30 + len, bytes, n);
    zip->n += 30 + len + n;
    BYTE *row = zip->list + zip->listed;
    memcpy(row, "PK\1\2\24\0", 6);
    memcpy(row + 6, info, 26);
    put32(row + 42, (uint32_t)at);
    memcpy(row + 46, name, len);
    zip->listed += 46 + len;
    zip->count++;
}
static void zip_save(TestZip *zip, const wchar_t *path) {
    BYTE end[22] = {'P', 'K', 5, 6};
    end[8] = end[10] = (BYTE)zip->count;
    put32(end + 12, (uint32_t)zip->listed);
    put32(end + 16, (uint32_t)zip->n);
    FILE *f = _wfopen(path, L"wb");
    CHECK(f && fwrite(zip->data, 1, zip->n, f) == zip->n);
    CHECK(fwrite(zip->list, 1, zip->listed, f) == zip->listed && fwrite(end, 1, 22, f) == 22 && !fclose(f));
}
static size_t project_plan_bytes(BYTE out[8300]) {
    static const BYTE first_floor[16] = {0x39, 0xbb, 0xcf, 0x49, 0x05, 0x67, 0xf0, 0x4c,
                                         0x91, 0x67, 0x97, 0xa5, 0xff, 0x26, 0xca, 0x52};
    BYTE room[8192];
    int n = binary_plan_room_bytes(room), at = 14;
    while (memcmp(room + at, "\xcd\xab\x1e\0", 4))
        CHECK(++at < n);
    memcpy(out, room, (size_t)at + 24);
    memset(out + at + 24, 0, 16);
    memcpy(out + at + 12, first_floor, 16);
    memcpy(out + at + 40, room + at + 24, (size_t)(n - at - 24));
    binary_plan_record(out + at, 30, (unsigned)(n - at + 16));
    return (size_t)n + 16;
}
/* One page with a quarter inch floor plan in a 10 x 8 inch box. */
static size_t project_layout_bytes(BYTE out[2000]) {
    memset(out, 0, 2000);
    out[1] = 0xca;
    out[0] = 1;
    put32(out + 2, 4122);
    put64f(out + 40, 24);
    put64f(out + 48, 36);
    int n = 57;
    n += binary_plan_text(out + n, "SHEET");
    out[n] = out[n + 2] = 1;
    n += 19;
    n += binary_plan_text(out + n, "in") + 30;
    int floor = n, box = n + 60;
    BYTE *view = out + box + 60, *link = view + 220;
    out[box + 46] = 1;
    double scale = 1. / 48;
    put64f(view + 66, scale);
    put64f(view + 82, 5 - 100 * scale);
    put64f(view + 98, -scale);
    put64f(view + 106, 4 - 70 * scale);
    binary_plan_record(view, 84, 140);
    link[-23] = 1;
    memset(link, 9, 16);
    const V p[] = {v(-16, -4), v(-6, -4), v(-6, 4), v(-16, 4)};
    for (int i = 0; i < 4; i++) {
        BYTE *run = link + 56 + 90 * i;
        V a = p[i], b = p[(i + 1) % 4], u = unit(sub(b, a));
        run[0] = 31;
        put64f(run + 44, a.x);
        put64f(run + 52, a.y);
        put64f(run + 60, u.x);
        put64f(run + 68, u.y);
        put64f(run + 76, dist(a, b));
    }
    n = (int)(link - out) + 56 + 360 + 20;
    binary_plan_record(out + box, 39, (unsigned)(n - box));
    binary_plan_record(out + floor, 30, (unsigned)(n - floor));
    n += 12;
    put32(out + n, 2);
    n += 4 + 2 + 12 + 29;
    out[n] = 1;
    n += 2;
    n += binary_plan_text(out + n, "A-1");
    n += binary_plan_text(out + n, "FLOOR PLAN");
    n += 4 + 29;
    memset(out + n, 9, 16);
    n += 41;
    n += binary_plan_text(out + n, "C:\\work\\House.plan");
    return (size_t)n + 16;
}
static int skip_project_notes(HWND h) {
    int row = (int)SendDlgItemMessageW(h, 11, LB_FINDSTRING, (WPARAM)-1, (LPARAM)L"Document: Notes");
    CHECK(row >= 0);
    SendDlgItemMessageW(h, 11, LB_SETCURSEL, (WPARAM)row, 0);
    int code = 1 + (int)SendDlgItemMessageW(h, 11, LB_GETITEMDATA, (WPARAM)row, 0);
    dialog_press(h, 13);
    return code;
}
static bool exists_in(const wchar_t *dir, const wchar_t *name) {
    wchar_t path[1300];
    swprintf(path, COUNT(path), L"%ls\\%ls", dir, name);
    return GetFileAttributesW(path) != INVALID_FILE_ATTRIBUTES;
}
static void project_import_commands(const wchar_t *dir) {
    command(NEW_PLAN);
    wchar_t path[1100], out[1100], file[1300];
    swprintf(path, COUNT(path), L"%ls\\Lake Home.caproj", dir);
    swprintf(out, COUNT(out), L"%ls\\Lake Home", dir);
    TestZip *zip = calloc(1, sizeof *zip);
    CHECK(zip);
    BYTE bytes[8300];
    size_t n = project_plan_bytes(bytes);
    zip_add(zip, "House.plan", bytes, n);
    n = project_layout_bytes(bytes);
    zip_add(zip, "House.layout", bytes, n);
    zip_add(zip, "Notes.pdf", "%PDF-1.4", 8);
    zip_add(zip, "Extra.csv", "a,b", 3);
    zip_add(zip, "../Escape.pdf", "%PDF-1.4", 8);
    zip_save(zip, path);
    free(zip);

    // Cancel first. Nothing is created.
    expect_file(false, L"caproj", path);
    expect_step((DialogStep){206, L"Review Project Import", NULL, NULL});
    command(command_id("file.importProject"));
    CHECK(!exists_in(dir, L"Lake Home") && !dirty(&app.doc));

    // Skip one file, import the others, and open the new plan.
    expect_file(false, L"caproj", path);
    expect_step((DialogStep){206, L"Review Project Import", NULL, skip_project_notes});
    expect_choice(L"Review Project Import", L"Save to");
    expect_choice(L"Project Import Summary", L"Plan: House.plan");
    command(command_id("file.importProject"));
    swprintf(file, COUNT(file), L"%ls\\House.house", out);
    CHECK(!wcscmp(app.path, file) && !dirty(&app.doc));
    CHECK(count(get(plan(), "walls")) == 5 && app.faces.n == 2);
    Json *sheets = get(get(plan(), "layout"), "sheets");
    CHECK(count(sheets) == 1 && is(at(sheets, 0), "number", "A-1") && is(at(sheets, 0), "name", "FLOOR PLAN"));
    Json *view = at(get(at(sheets, 0), "items"), 0);
    CHECK(is(view, "kind", "plan") && num(view, "x") == 2 && num(view, "y") == 8 && num(view, "w") == 10);
    CHECK(is(view, "levelId", str(get(at(get(plan(), "levels"), 0), "id"))));
    CHECK(exists_in(out, L"Lake Home Import Summary.txt") && exists_in(out, L"Project Files\\Extra.csv"));
    CHECK(!exists_in(out, L"Project Files\\Notes.pdf") && !exists_in(dir, L"Escape.pdf"));
    command(SHEETS);
    check_ui_idle();

    // File > Open offers the same import. Existing files are kept.
    command(NEW_PLAN);
    expect_file(false, L"house", path);
    expect_choice(L"Open Project", L"Whole project");
    expect_choice(L"Review Project Import", L"Save to");
    expect_prompt(L"Import Project", L"House.house", IDNO);
    expect_choice(L"Project Import Summary", L"Plan: House.plan");
    command(OPEN_PLAN);
    CHECK(wcsstr(app.path, L"House (2).house") && count(get(plan(), "walls")) == 5);
    CHECK(exists_in(out, L"House.house") && exists_in(out, L"Project Files\\Notes.pdf"));

    // One plan can still be opened by itself.
    command(NEW_PLAN);
    expect_file(false, L"house", path);
    expect_choice(L"Open Project", L"One plan");
    expect_choice(L"Choose Project Plan", L"House.plan");
    expect_prompt(L"Import Binary Plan", L"2 cabinets, 1 fixtures", IDOK);
    command(OPEN_PLAN);
    CHECK(!*app.path && dirty(&app.doc) && count(get(plan(), "walls")) == 5);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    const wchar_t *made[] = {L"House.house", L"House (2).house", L"Lake Home Import Summary.txt",
                             L"Lake Home Import Summary (2).txt", L"Project Files\\Extra.csv",
                             L"Project Files\\Extra (2).csv", L"Project Files\\Notes.pdf"};
    for (int i = 0; i < COUNT(made); i++) {
        swprintf(file, COUNT(file), L"%ls\\%ls", out, made[i]);
        CHECK(DeleteFileW(file));
    }
    swprintf(file, COUNT(file), L"%ls\\Project Files", out);
    CHECK(RemoveDirectoryW(file) && RemoveDirectoryW(out) && DeleteFileW(path));
    check_ui_idle();
}
static const wchar_t *estimate_relation;
static int estimate_lines;
static int review_estimate(HWND h) {
    HWND list = GetDlgItem(h, 14);
    wchar_t text[512];
    CHECK(ListView_GetItemCount(list) == estimate_lines);
    ListView_GetItemText(list, 0, 0, text, COUNT(text));
    CHECK(!wcscmp(text, estimate_relation ? L"In drawing" : L"Ready"));
    CHECK(SetDlgItemTextW(h, 12, L"gravel"));
    SendMessageW(h, WM_COMMAND, MAKEWPARAM(12, EN_CHANGE), (LPARAM)GetDlgItem(h, 12));
    CHECK(ListView_GetItemCount(list) == 1);
    ListView_GetItemText(list, 0, 13, text, COUNT(text));
    CHECK(!wcscmp(text, L"$148.50"));
    dialog_press(h, 18);
    ListView_GetItemText(list, 0, 0, text, COUNT(text));
    CHECK(!wcscmp(text, L"Skipped"));
    dialog_press(h, 18);
    CHECK(SetDlgItemTextW(h, 12, L""));
    SendMessageW(h, WM_COMMAND, MAKEWPARAM(12, EN_CHANGE), (LPARAM)GetDlgItem(h, 12));
    CHECK(ListView_GetItemCount(list) == estimate_lines);
    if (estimate_relation)
        expect_choice(L"Lines Already in the Drawing", estimate_relation);
    dialog_press(h, IDOK);
    return IDOK;
}
static int press_ok(HWND h) {
    dialog_press(h, IDOK);
    return IDOK;
}
static int review_master_prices(HWND h) {
    combo_select(h, 20, 1);
    dialog_press(h, IDOK);
    return IDOK;
}
static int estimate_subtotals(HWND h) {
    HWND list = GetDlgItem(h, 11);
    wchar_t text[512];
    combo_select(h, 10, 3);
    bool found = false;
    for (int i = 0; i < ListView_GetItemCount(list); i++) {
        ListView_GetItemText(list, i, 0, text, COUNT(text));
        if (!wcscmp(text, L"310 - Site")) {
            ListView_GetItemText(list, i, 6, text, COUNT(text));
            CHECK(!wcscmp(text, L"$148.50"));
            found = true;
        }
    }
    CHECK(found);
    dialog_press(h, 13);
    return IDCANCEL;
}
static int framing_rows(HWND h, bool imported) {
    HWND list = GetDlgItem(h, 10);
    int n = 0, category = grid_column(h, L"Category"), name = grid_column(h, L"Description");
    for (int i = 0; i < ListView_GetItemCount(list); i++) {
        wchar_t text[512];
        ListView_GetItemText(list, i, category, text, COUNT(text));
        if (wcscmp(text, L"Framing"))
            continue;
        ListView_GetItemText(list, i, name, text, COUNT(text));
        n += (wcsstr(text, L"Bid stud") != NULL) == imported;
    }
    return n;
}
static void estimate_import_commands(const wchar_t *dir) {
    const int import = command_id("estimating.importPriced");
    CHECK(import > 0);
    command(NEW_PLAN);
    V corners[] = {{0, 0}, {168, 0}, {168, 132}, {0, 132}};
    for (int i = 0; i < 4; i++)
        CHECK(wall_add(plan(), level_id(), corners[i], corners[(i + 1) % 4], 6, "wall"));
    changed(true);
    command(ESTIMATE);
    HWND h = workspace_find(ESTIMATE);
    int drawn = framing_rows(h, false), all = ListView_GetItemCount(GetDlgItem(h, 10));
    CHECK(drawn > 0);
    wchar_t path[1024], full[1024], totals[1024];
    swprintf(path, COUNT(path), L"%ls\\bid.csv", dir);
    swprintf(full, COUNT(full), L"%ls\\full.csv", dir);
    swprintf(totals, COUNT(totals), L"%ls\\totals.csv", dir);
    // 11 x (10.00 + 10% + 2.50) = 110.00 + 11.00 + 27.50 = 148.50
    const char *head = "ID,Floor,Supplier,Code,Size,Description,Count,Extra,Unit,Price,% Markup,Labor,Equipment,"
                       "Total Cost,Comment,Accounting Code\n";
    char bid[2048];
    snprintf(bid, sizeof bid, "%sFraming,,,,,,,,,,,,,,,\n"
        "F1,1,Yard,,2x4,Bid stud,40,,ea,$4.25,,,,$170.00,=note,100 - Wood\n"
        ",,,,,,,,,,,,,$170.00,,\nSite Work,,,,,,,,,,,,,,,\n"
        "S1,1,,GR-1,,Gravel,10,1,ea,$10.00,10%%,2.50,,$148.50,,310 - Site\n"
        ",,,,,,,,,,,,,$148.50,,\n,,,,,,,,,,Total:,,,$318.50,,\n", head);
    CHECK(save_bytes(path, bid));
    estimate_lines = 2;
    // Closing the review changes nothing.
    uint64_t stamp = json_stamp(0, plan());
    expect_file(false, L"csv", path);
    expect_step((DialogStep){249, L"Review Priced Materials", NULL, NULL});
    command(import);
    CHECK(json_stamp(0, plan()) == stamp);
    estimate_relation = L"Use the imported lines";
    expect_file(false, L"csv", path);
    expect_step((DialogStep){249, L"Review Priced Materials", NULL, review_estimate});
    expect_prompt(L"Import Priced Materials List", L"Section 'bid': add 2 lines, update 0, remove 0", IDYES);
    command(import);
    Json *rows = get(plan(), "materialsListRows");
    CHECK(count(rows) == 2 && is(at(rows, 0), "importFile", "bid") && flag(at(rows, 0), "replacesCategory"));
    CHECK(is(at(rows, 0), "levelId", level_id()) && is(at(rows, 1), "accounting", "310 - Site"));
    CHECK(framing_rows(h, true) == 1 && !framing_rows(h, false));
    CHECK(ListView_GetItemCount(GetDlgItem(h, 10)) == all - drawn + 2);
    command(UNDO);
    CHECK(!count(get(plan(), "materialsListRows")) && !count(get(plan(), "estimateImports")));
    CHECK(count(get(plan(), "walls")) == 4);
    SendMessageW(h, WORKSPACE_REFRESH, 0, 0);
    CHECK(framing_rows(h, false) == drawn && !framing_rows(h, true));
    command(REDO);
    SendMessageW(h, WORKSPACE_REFRESH, 0, 0);
    CHECK(count(get(plan(), "materialsListRows")) == 2 && !framing_rows(h, false));
    // The same file again is an update and keeps the earlier choice.
    stamp = json_stamp(0, plan());
    estimate_relation = NULL;
    expect_choice(L"Import Priced Materials List", L"Choose a CSV file");
    expect_file(false, L"csv", path);
    expect_step((DialogStep){249, L"Review Priced Materials", NULL, review_estimate});
    expect_prompt(L"Import Priced Materials List", L"add 0 lines, update 0, remove 0", IDYES);
    command(import);
    CHECK(json_stamp(0, plan()) == stamp);
    SendMessageW(h, WORKSPACE_REFRESH, 0, 0);
    expect_step((DialogStep){250, L"Estimate Subtotals", NULL, estimate_subtotals});
    expect_file(true, L"csv", totals);
    SendMessageW(h, WM_COMMAND, 35, 0);
    CHECK(DeleteFileW(totals));
    expect_choice(L"Export Materials List", L"Full estimate CSV (.csv)");
    expect_file(true, L"csv", full);
    SendMessageW(h, WM_COMMAND, 17, 0);
    // HomeCraft's own file changes nothing when it comes back unchanged.
    estimate_lines = ListView_GetItemCount(GetDlgItem(h, 10));
    expect_choice(L"Import Priced Materials List", L"Choose a CSV file");
    expect_file(false, L"csv", full);
    expect_step((DialogStep){249, L"Review Priced Materials", NULL, press_ok});
    expect_prompt(L"Import Priced Materials List", L"add 0 lines", IDYES);
    command(import);
    CHECK(count(get(plan(), "materialsListRows")) == 2 && !framing_rows(h, false));
    // Master List prices leave the plan alone.
    stamp = json_stamp(0, plan());
    expect_choice(L"Import Priced Materials List", L"Choose a CSV file");
    expect_file(false, L"csv", path);
    expect_step((DialogStep){249, L"Review Priced Materials", NULL, review_master_prices});
    expect_prompt(L"Import Priced Materials List", L"Update 2 prices in the Master List", IDYES);
    command(import);
    CHECK(num(get(get(app.prefs, "estimatingMasterList"), "GR-1"), "unitCost") == 10);
    CHECK(json_stamp(0, plan()) == stamp);
    // The section survives a save and can be taken out again.
    wchar_t house[1024];
    swprintf(house, COUNT(house), L"%ls\\bid.house", dir);
    expect_file(true, L"house", house);
    command(SAVE_AS);
    CHECK(!dirty(&app.doc));
    Json *stored = read_plan(house);
    CHECK(count(get(stored, "materialsListRows")) == 2 &&
          is(at(get(stored, "materialsListRows"), 0), "importFile", "bid"));
    drop(stored);
    expect_choice(L"Import Priced Materials List", L"Remove 'bid'");
    command(import);
    SendMessageW(h, WORKSPACE_REFRESH, 0, 0);
    CHECK(!count(get(plan(), "materialsListRows")) && framing_rows(h, false) == drawn);
    CHECK(DeleteFileW(path) && DeleteFileW(full) && DeleteFileW(house));
    unset(app.prefs, "estimatingMasterList");
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static void customization_commands(void) {
    command(NEW_PLAN);
    command(BAR_CONFIG);
    expect_step((DialogStep){241, L"Toolbar Guide", NULL, inspect_tool_guide});
    command(command_id("help.guide"));
    CHECK(command_id("customize.import") > 0 && command_id("file.trace") > 0 && command_id("library.personal") > 0);
    const int bars = command_id("customize.toolbars"), saved = command_id("customize.workspaces");
    CHECK(bars > 0 && saved > 0 && command_id("file.projectInformation") == PLAN_INFO);
    CHECK(!get(app.prefs, "toolbarButtons") && !get(app.prefs, "workspaces"));
    int original = (int)SendMessageW(band_control(bars_host(), 0), TB_BUTTONCOUNT, 0, 0);
    expect_step((DialogStep){238, L"Customize Toolbars", NULL, edit_toolbar_buttons});
    command(bars);
    Json *spec = get(get(app.prefs, "toolbarButtons"), "default|plan");
    CHECK(count(spec) == 1);
    uint64_t stamp = json_stamp(0, spec);
    HWND bar = band_control(bars_host(), 0);
    TBBUTTON button = {0};
    CHECK(SendMessageW(bar, TB_BUTTONCOUNT, 0, 0) == original + 1);
    CHECK(SendMessageW(bar, TB_GETBUTTON, original, (LPARAM)&button));
    CHECK(button.fsState & TBSTATE_ENABLED);
    command(button.idCommand);
    posted_command(command_id("cad.detailBrowser"));
    HWND browser = FindWindowExW(app.main, NULL, L"#32770", L"Detail Browser");
    CHECK(browser && !IsWindowVisible(browser));
    SendMessageW(browser, WM_CLOSE, 0, 0);
    CHECK(!IsWindow(browser));
    expect_step((DialogStep){238, NULL, NULL, cancel_toolbar_buttons});
    command(bars);
    CHECK(stamp == json_stamp(0, get(get(app.prefs, "toolbarButtons"), "default|plan")));
    expect_step((DialogStep){239, L"Workspaces", NULL, save_workspace});
    command(saved);
    CHECK(is(at(get(app.prefs, "workspaces"), 0), "name", "Details"));
    expect_step((DialogStep){238, NULL, NULL, restore_toolbar_buttons});
    command(bars);
    CHECK(!get(app.prefs, "toolbarButtons"));
    CHECK(SendMessageW(band_control(bars_host(), 0), TB_BUTTONCOUNT, 0, 0) == original);
    expect_step((DialogStep){239, NULL, NULL, select_workspace});
    command(saved);
    CHECK(stamp == json_stamp(0, get(get(app.prefs, "toolbarButtons"), "default|plan")));
    CHECK(SendMessageW(band_control(bars_host(), 0), TB_BUTTONCOUNT, 0, 0) == original + 1);
    expect_step((DialogStep){239, NULL, NULL, delete_workspace});
    command(saved);
    CHECK(!get(app.prefs, "workspaces"));
    expect_step((DialogStep){238, NULL, NULL, restore_toolbar_buttons});
    command(bars);
    CHECK(!get(app.prefs, "toolbarButtons") && !dirty(&app.doc));
    int options = command_id("layout.titleOptions");
    CHECK(options > 0);
    expect_inspector(L"Layout Options", title_options);
    command(options);
    Json *block = property(plan(), "layout.titleBlock");
    CHECK(flag(block, "autoTitles") && is(block, "projectCondition", "existing"));
    CHECK(get(block, "removeCondition") && is(block, "removeCondition", ""));
    CHECK(flag(block, "useScaleBar") && num(block, "scaleBarLength") == 20);
    CHECK(dirty(&app.doc) && !workspace_find(SHEETS));
    command(UNDO);
    CHECK(!dirty(&app.doc));
    check_ui_idle();
}
static HWND active_type_editor;
static int stud_layer(HWND h) {
    CHECK(IsWindow(active_type_editor) && !GetWindowLongPtrW(active_type_editor, DWLP_USER));
    HWND list = GetDlgItem(active_type_editor, 11);
    int rows = ListBox_GetCount(list), old = ListBox_GetCurSel(list);
    dialog_press(active_type_editor, 12);
    CHECK(ListBox_GetCount(list) == rows && ListBox_GetCurSel(list) == old);
    CHECK(IsWindowEnabled(GetDlgItem(h, 304)));
    inspector_choose(h, 4, L"2x6");
    wchar_t name[80];
    CHECK(GetDlgItemTextW(h, 300, name, COUNT(name)) && !wcscmp(name, L"2x6 Studs"));
    inspector_change(h, 5, L"24 in");
    CHECK(CheckDlgButton(h, 306, BST_CHECKED));
    return IDOK;
}
static int air_layer(HWND h) {
    CHECK(!IsWindowEnabled(GetDlgItem(h, 304)));
    inspector_change(h, 0, L"Ventilation");
    inspector_choose(h, 2, L"Air gap");
    CHECK(!IsWindowEnabled(GetDlgItem(h, 303)) && !IsWindowEnabled(GetDlgItem(h, 306)));
    inspector_change(h, 1, L"1/4 in");
    return IDOK;
}
static int change_types(HWND h) {
    HWND grid = GetDlgItem(h, 10), list = GetDlgItem(h, 11);
    int n = ListBox_GetCount(list);
    CHECK(n >= 10 && !IsWindowEnabled(GetDlgItem(h, 14)) && !IsWindowEnabled(GetDlgItem(h, 21)));
    CHECK(ListView_GetItemCount(grid) == 4 && grid_row(h, L"Main", L"Yes") == 2);
    paint_control(h, 30);
    SetDlgItemTextW(h, 18, L"1/2 in");
    dialog_pick(h, 11, 1);
    CHECK(ListBox_GetCurSel(list) == 0);
    wchar_t msg[512];
    CHECK(GetDlgItemTextW(h, 31, msg, COUNT(msg)) && wcsstr(msg, L"1/16"));
    SetDlgItemTextW(h, 18, L"8 1/2 in");
    dialog_press(h, 19);
    for (int i = 1; i <= 2; i++) {
        dialog_pick(h, 11, i);
        CHECK(!IsWindowEnabled(GetDlgItem(h, 14)));
        CHECK(GetDlgItemTextW(h, 20, msg, COUNT(msg)) && wcsstr(msg, L"1 wall"));
        paint_control(h, 30);
    }
    dialog_pick(h, 11, 1);
    SetDlgItemTextW(h, 18, L"9.25 in");
    dialog_press(h, 12);
    CHECK(ListBox_GetCount(list) == n + 1 && ListView_GetItemCount(grid) == 3);
    SetDlgItemTextW(h, 16, L"  Studio partition  ");
    combo_select(h, 17, 1);
    dialog_press(h, 22);
    CHECK(!IsWindowEnabled(GetDlgItem(h, 22)) && !IsWindowEnabled(GetDlgItem(h, 14)));
    active_type_editor = h;
    child_click(grid, 1, true);
    active_type_editor = NULL;
    CHECK(grid_row(h, L"Layer", L"2x6 Studs") == 1 && grid_row(h, L"Insulated", L"Yes") == 1);
    RECT r = paint_control(h, 30);
    ListView_SetItemState(grid, 0, LVIS_SELECTED, LVIS_SELECTED);
    CHECK(!IsWindowEnabled(GetDlgItem(h, 25)));
    dialog_press(h, 27);
    CHECK(ListView_GetItemCount(grid) == 4 && grid_row(h, L"Main", L"Yes") == 2);
    dialog_press(h, 26);
    CHECK(grid_row(h, L"Main", L"Yes") == 1);
    dialog_press(h, 24);
    CHECK(grid_row(h, L"Main", L"Yes") == 2);
    dialog_press(h, 25);
    CHECK(grid_row(h, L"Main", L"Yes") == 1);
    dialog_press(h, 28);
    CHECK(ListView_GetItemCount(grid) == 3 && grid_row(h, L"Main", L"Yes") == 1);
    dialog_press(h, 29);
    CHECK(grid_row(h, L"Layer", L"Ventilation") == 3 && grid_row(h, L"Role", L"Air gap") == 3);
    SendDlgItemMessageW(h, 30, WM_LBUTTONDOWN, MK_LBUTTON, MAKELPARAM(r.right / 3, r.bottom / 3));
    CHECK(ListView_GetNextItem(grid, -1, LVNI_SELECTED) == 1);
    dialog_press(h, 13);
    CHECK(GetDlgItemTextW(h, 16, msg, COUNT(msg)) && !wcscmp(msg, L"Studio partition Copy"));
    dialog_press(h, 14);
    CHECK(ListBox_GetCount(list) == n + 1);
    dialog_press(h, 15);
    CHECK(ListBox_GetCount(list) == 4 && !IsWindowEnabled(GetDlgItem(h, 15)));
    return IDOK;
}
static int cancel_types(HWND h) {
    dialog_press(h, 12);
    dialog_press(h, 21);
    dialog_press(h, 22);
    return IDCANCEL;
}
static int replace_live_types(HWND h) {
    dialog_press(h, 13);
    Json *replacement = copy(get(plan(), "wallTypes"));
    setstr(at(replacement, 0), "name", "Replaced while editing");
    put(plan(), "wallTypes", replacement);
    return IDOK;
}
static int copy_long_type(HWND h) {
    dialog_press(h, 13);
    wchar_t title[512];
    CHECK(GetDlgItemTextW(h, 16, title, COUNT(title)) == 404);
    CHECK(title[398] == L'a' && !wcscmp(title + 399, L" Copy"));
    return IDCANCEL;
}
static void wall_type_commands(void) {
    command(NEW_PLAN);
    Json *types = get(plan(), "wallTypes");
    double old = type_width(find_id(types, "brick-10"));
    Json *w = wall_add(plan(), level_id(), v(12, 8), v(160, 8), old, "wall");
    CHECK(w);
    setstr(w, "typeId", "brick-10");
    unset(w, "typeAuto");
    Json *pony = put(w, "pony", node(OBJECT));
    setstr(pony, "lowerTypeId", "stone-8");
    setnum(pony, "height", 36);
    changed(true);
    int initial = app.doc.current;
    uint64_t stamp = json_stamp(0, plan());
    Json *saved = copy(types);
    int rows = count(types);
    expect_step((DialogStep){223, L"Wall Types", NULL, replace_live_types});
    command(WALL_TYPES_EDIT);
    types = get(plan(), "wallTypes");
    CHECK(app.doc.current == initial && count(types) == rows);
    CHECK(is(at(types, 0), "name", "Replaced while editing"));
    char long_name[400];
    memset(long_name, 'a', sizeof long_name - 1);
    long_name[sizeof long_name - 1] = 0;
    setstr(find_id(types, text(settings(plan()), "exteriorWallType")), "name", long_name);
    expect_step((DialogStep){223, L"Wall Types", NULL, copy_long_type});
    command(WALL_TYPES_EDIT);
    CHECK(app.doc.current == initial && count(get(plan(), "wallTypes")) == rows);
    put(plan(), "wallTypes", saved);
    CHECK(json_stamp(0, plan()) == stamp);
    expect_step((DialogStep){223, L"Wall Types", NULL, cancel_types});
    command(WALL_TYPES_EDIT);
    CHECK(initial == app.doc.current && json_stamp(0, plan()) == stamp);
    expect_step((DialogStep){223, L"Wall Types", NULL, change_types});
    expect_inspector(L"Wall Layer", stud_layer);
    expect_inspector(L"Wall Layer", air_layer);
    expect_prompt(L"Delete", L"Studio partition Copy", IDYES);
    expect_prompt(L"Delete", L"unused wall type", IDYES);
    command(WALL_TYPES_EDIT);
    check_ui_idle();
    CHECK(initial + 1 == app.doc.current);
    types = get(plan(), "wallTypes");
    Json *s = settings(plan()), *t = find_id(types, text(s, "interiorWallType")), *l = at(get(t, "layers"), 1);
    CHECK(is(t, "name", "Studio partition") && num(t, "main") == 1 && count(get(t, "layers")) == 4);
    CHECK(is(l, "stud", "2x6") && num(l, "spacing") == 24 && flag(l, "insulation") &&
          num(l, "thickness") == 5.5);
    CHECK(num(s, "interiorWallThickness") == 6.75 && num(s, "exteriorWallThickness") == 8.5);
    CHECK(find_id(types, "stone-8") && type_width(find_id(types, "brick-10")) == 9.25);
    CHECK(num(at(get(plan(), "walls"), 0), "thickness") == 9.25);
    command(UNDO);
    CHECK(initial == app.doc.current && num(at(get(plan(), "walls"), 0), "thickness") == old);
    CHECK(is(settings(plan()), "interiorWallType", "interior-4"));
    command(REDO);
    CHECK(num(at(get(plan(), "walls"), 0), "thickness") == 9.25 &&
          num(settings(plan()), "interiorWallThickness") == 6.75);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static int edit_walking_key(HWND h) {
    inspector_change(h, 0, L"5' 9\"");
    inspector_change(h, 4, L"0.2");
    return IDOK;
}
static int edit_walking_path(HWND h) {
    inspector_change(h, 0, L"Kitchen walk");
    inspector_change(h, 3, L"60");
    return IDOK;
}
static int walking_session(HWND h) {
    HWND list = GetDlgItem(h, 10), slider = GetDlgItem(h, 15);
    CHECK(ListBox_GetCount(list) == 2 && ListBox_GetCurSel(list) == 0);
    CHECK(IsWindowEnabled(GetDlgItem(h, 18)));
    CHECK(SendMessageW(slider, TBM_GETNUMTICS, 0, 0) == 3);
    paint_control(h, 14);
    dialog_press(h, 17);
    SendMessageW(h, WM_TIMER, 1, 0);
    dialog_press(h, 17);
    SendMessageW(slider, TBM_SETPOS, TRUE, 0);
    SendMessageW(h, WM_HSCROLL, TB_THUMBTRACK, (LPARAM)slider);
    dialog_press(h, 22);
    CHECK(SendMessageW(slider, TBM_GETPOS, 0, 0) == 500);
    dialog_press(h, 21);
    CHECK(SendMessageW(slider, TBM_GETPOS, 0, 0) == 0);
    dialog_press(h, 22);
    dialog_press(h, 19);
    CHECK(SendMessageW(slider, TBM_GETPOS, 0, 0) > 0);
    dialog_press(h, 12);
    dialog_pick(h, 10, 1);
    CHECK(!IsWindowEnabled(GetDlgItem(h, 18)) && IsWindowEnabled(GetDlgItem(h, 20)));
    dialog_press(h, 13);
    CHECK(ListBox_GetCount(list) == 1 && ListBox_GetCurSel(list) == 0);
    return IDOK;
}
static int selected_walking_path(HWND h) {
    CHECK(ListBox_GetCurSel(GetDlgItem(h, 10)) == 1);
    dialog_press(h, 13);
    return IDCANCEL;
}
static int play_walking_path(HWND h) {
    CHECK(ListBox_GetCurSel(GetDlgItem(h, 10)) == 0 && IsWindowEnabled(GetDlgItem(h, 20)));
    return 20;
}
static int playback_options(HWND h) {
    inspector_change(h, 1, L"1.5");
    return IDOK;
}
static int record_walking_path(HWND h) {
    CHECK(ListBox_GetCurSel(GetDlgItem(h, 10)) == 0 && IsWindowEnabled(GetDlgItem(h, 18)));
    return 18;
}
static int short_video(HWND h) {
    inspector_page(h, L"Video");
    inspector_choose(h, 0, L"Custom size");
    inspector_change(h, 1, L"5");
    inspector_choose(h, 2, L"Medium");
    inspector_page(h, L"Custom size");
    inspector_change(h, 1, L"160");
    inspector_change(h, 2, L"96");
    return IDOK;
}
static int saved_video(HWND h) {
    inspector_page(h, L"Video");
    wchar_t s[100];
    CHECK(GetDlgItemTextW(h, 300, s, COUNT(s)) && !wcscmp(s, L"Custom size"));
    CHECK(GetDlgItemTextW(h, 301, s, COUNT(s)) && !wcscmp(s, L"5"));
    CHECK(GetDlgItemTextW(h, 302, s, COUNT(s)) && !wcscmp(s, L"Medium"));
    inspector_page(h, L"Custom size");
    CHECK(GetDlgItemTextW(h, 301, s, COUNT(s)) && !wcscmp(s, L"160"));
    CHECK(GetDlgItemTextW(h, 302, s, COUNT(s)) && !wcscmp(s, L"96"));
    inspector_change(h, 2, L"128");
    return IDCANCEL;
}
static int progress_worker(HWND h) {
    CHECK(IsWindowEnabled(GetDlgItem(h, IDCANCEL)));
    SendMessageW(h, WM_TIMER, 1, 0);
    return IDOK;
}
static int cancel_worker(HWND h) {
    SendMessageW(h, WM_COMMAND, IDCANCEL, 0);
    CHECK(!IsWindowEnabled(GetDlgItem(h, IDCANCEL)));
    wchar_t msg[120];
    CHECK(GetDlgItemTextW(h, 10, msg, COUNT(msg)) && !wcscmp(msg, L"Stopping..."));
    return IDCANCEL;
}
static void walkthrough_commands(const wchar_t *dir) {
    command(NEW_PLAN);
    expect_prompt(L"Walkthrough Paths", L"Draw a path", IDYES);
    command(WALK_PLAY);
    CHECK(app.tool == WALK_PATH);
    command(SELECT_TOOL);
    Json *p = plan();
    CHECK(wall_add(p, level_id(), v(0, 0), v(200, 0), 4.5, "wall"));
    for (int i = 0; i < 2; i++) {
        Json *walk = create(p, "walkPaths", level_id());
        setstr(walk, "name", i ? "Long route" : "Quick route");
        setnum(walk, "speed", i ? 1 : 200);
        setnum(walk, "fov", 52);
        Json *pts = put(walk, "points", node(ARRAY));
        for (int j = 0; j < 3; j++)
            push(pts, point(v(20 + (i ? 400 : 60) * j, 48)));
        setnum(put(at(pts, 1), "key", node(OBJECT)), "eyeHeight", 58);
    }
    changed(true);
    Json *paths = get(plan(), "walkPaths");
    int step = app.doc.current;
    select_one(at(paths, 0));
    command(WALK_PREVIEW);
    CHECK(walk_panel_path() == at(paths, 0));
    select_one(at(paths, 1));
    expect_step((DialogStep){205, L"Walkthrough Paths", NULL, selected_walking_path});
    command(command_id("cameras.recordAlongPath"));
    CHECK(count(paths) == 2 && app.doc.current == step);
    expect_step((DialogStep){205, L"Walkthrough Paths", NULL, walking_session});
    expect_inspector(L"Point 2", edit_walking_key);
    expect_inspector(L"Walkthrough Path", edit_walking_path);
    command(WALK_FILE);
    CHECK(app.doc.current == step + 1);
    paths = get(plan(), "walkPaths");
    CHECK(count(paths) == 1);
    Json *walk = at(paths, 0);
    CHECK(is(walk, "name", "Kitchen walk") && num(walk, "fov") == 60);
    Json *key = get(at(get(walk, "points"), 1), "key");
    CHECK(num(key, "eyeHeight") == 69 && num(key, "pause") == .2);
    panel_close(P_WALK);
    expect_step((DialogStep){205, NULL, NULL, play_walking_path});
    expect_inspector(L"Play Walkthrough", playback_options);
    command(WALK_PLAY);
    CHECK(walk_playing() && app.view == WALK_VIEW && app.fov == 60);
    command(WALK_STOP);
    CHECK(!walk_playing());
    command(VIEW_CLOSE_ALL);
    wchar_t path[1024];
    swprintf(path, COUNT(path), L"%ls\\Kitchen.mp4", dir);
    expect_step((DialogStep){205, NULL, NULL, record_walking_path});
    expect_inspector(L"Record Walkthrough", short_video);
    expect_file(true, L"mp4", path);
    expect_step((DialogStep){204, L"Rendering", NULL, progress_worker});
    command(WALK_PLAY);
    check_ui_idle();
    WIN32_FILE_ATTRIBUTE_DATA data;
    CHECK(GetFileAttributesExW(path, GetFileExInfoStandard, &data) && data.nFileSizeLow > 256);
    CHECK(flag(app.prefs, "recordPath"));
    expect_inspector(L"Orbit Video", saved_video);
    command(ORBIT_FILE);
    CHECK(num(get(app.prefs, "video"), "height") == 96);
    Json *opt = node(OBJECT);
    setnum(opt, "width", 960);
    setnum(opt, "height", 540);
    setnum(opt, "fps", 30);
    setnum(opt, "duration", 200);
    expect_step((DialogStep){204, NULL, NULL, cancel_worker});
    CHECK(render_media(path, ORBIT_FILE, opt, NULL));
    drop(opt);
    WIN32_FILE_ATTRIBUTE_DATA after;
    CHECK(GetFileAttributesExW(path, GetFileExInfoStandard, &after) && after.nFileSizeLow == data.nFileSizeLow);
    CHECK(DeleteFileW(path));
    command(UNDO);
    CHECK(count(get(plan(), "walkPaths")) == 2);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static int select_custom_panorama(HWND h) {
    wchar_t label[120];
    CHECK(GetDlgItemTextW(h, 300, label, COUNT(label)) && wcsstr(label, L"4096 x 2048"));
    CHECK(!IsWindowEnabled(GetDlgItem(h, 301)));
    inspector_choose(h, 0, L"8192 x 4096 (maximum)");
    CHECK(!IsWindowEnabled(GetDlgItem(h, 301)));
    inspector_choose(h, 0, L"Custom size");
    CHECK(IsWindowEnabled(GetDlgItem(h, 301)));
    inspector_change(h, 1, L"255");
    return IDOK;
}
static int valid_panorama(HWND h) {
    CHECK(IsWindowEnabled(GetDlgItem(h, 301)));
    inspector_change(h, 1, L"256");
    inspector_change(h, 3, L"2");
    inspector_change(h, 4, L"1");
    return IDOK;
}
static int large_panorama(HWND h) {
    wchar_t label[120];
    CHECK(GetDlgItemTextW(h, 301, label, COUNT(label)) && !wcscmp(label, L"256"));
    inspector_choose(h, 0, L"8192 x 4096 (maximum)");
    return IDOK;
}
static int short_trace(HWND h) {
    inspector_change(h, 0, L"320");
    inspector_change(h, 1, L"192");
    inspector_change(h, 2, L"1");
    inspector_change(h, 3, L"0");
    return IDOK;
}
static void png_size(const wchar_t *path, int w, int height) {
    BYTE header[24];
    FILE *f = _wfopen(path, L"rb");
    CHECK(f && fread(header, 1, sizeof header, f) == sizeof header && !memcmp(header, "\x89PNG", 4));
    CHECK(header[18] * 256 + header[19] == w && header[22] * 256 + header[23] == height);
    CHECK(fclose(f) == 0 && DeleteFileW(path));
}
static void panorama_commands(const wchar_t *dir) {
    command(NEW_PLAN);
    CHECK(wall_add(plan(), level_id(), v(12, 40), v(172, 40), 4.5, "wall"));
    changed(true);
    command(ISO_VIEW);
    expect_prompt(L"HomeCraft", L"perspective", IDOK);
    command(PANORAMA_FILE);
    command(VIEW_CLOSE_ALL);
    command(ORBIT_VIEW);
    command(PLAN_VIEW);
    CHECK(recent_camera_pose() != NULL);
    wchar_t path[1024];
    swprintf(path, COUNT(path), L"%ls\\Render.png", dir);
    expect_inspector(L"360 Panorama", select_custom_panorama);
    expect_prompt(L"HomeCraft", L"even panorama width", IDOK);
    expect_inspector(L"360 Panorama", valid_panorama);
    expect_file(true, L"png", path);
    expect_step((DialogStep){204, L"Rendering", NULL, progress_worker});
    command(PANORAMA_FILE);
    check_ui_idle();
    png_size(path, 256, 128);
    CHECK(num(app.prefs, "panoSize") == 256);
    expect_inspector(L"360 Panorama", large_panorama);
    bool large = getenv("OA_TEST_LARGE") != NULL;
    expect_file(true, L"png", large ? path : NULL);
    if (large)
        expect_step((DialogStep){204, L"Rendering", NULL, progress_worker});
    command(PANORAMA_FILE);
    if (large)
        png_size(path, 8192, 4096);
    CHECK(num(app.prefs, "panoSize") == 8192);
    expect_inspector(L"Path Traced Image", short_trace);
    expect_file(true, L"png", path);
    expect_step((DialogStep){204, L"Rendering", NULL, progress_worker});
    command(TRACE_FILE);
    png_size(path, 320, 192);
    CHECK(app.view == PLAN_VIEW);
    command(VIEW_CLOSE_ALL);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static HWND face_editor_under_test;
static int set_face_item(HWND h) {
    // A command sent back to the parent during a child edit must not
    // remove the item under inspection or change its row number.
    HWND parent = face_editor_under_test;
    HWND list = GetDlgItem(parent, 10);
    CHECK(list && ListBox_GetCount(list) == 3 && ListBox_GetCurSel(list) == 1);
    SendMessageW(list, WM_KEYDOWN, VK_DELETE, 0);
    SendMessageW(parent, WM_COMMAND, MAKEWPARAM(17, BN_CLICKED), (LPARAM)GetDlgItem(parent, 17));
    CHECK(ListBox_GetCount(list) == 3 && ListBox_GetCurSel(list) == 1);
    inspector_choose(h, 0, L"Door (automatic)");
    inspector_change(h, 1, L"8 in");
    inspector_change(h, 2, L"1");
    CHECK(IsWindowEnabled(GetDlgItem(h, 303)));
    inspector_choose(h, 3, L"Left");
    inspector_choose(h, 4, L"Glass");
    return IDOK;
}
static int set_face_items(HWND h) {
    HWND list = GetDlgItem(h, 10);
    CHECK(ListBox_GetCount(list) == 2 && ListBox_GetCurSel(list) == 0);
    CHECK(!IsWindowEnabled(GetDlgItem(h, 23)));
    RECT preview = paint_control(h, 14);
    SendDlgItemMessageW(h, 14, WM_LBUTTONDOWN, MK_LBUTTON, MAKELPARAM(preview.right / 2, preview.bottom / 2));
    CHECK(ListBox_GetCurSel(list) == 1);
    SendMessageW(list, WM_KEYDOWN, VK_DELETE, 0);
    CHECK(ListBox_GetCount(list) == 2 && ListBox_FindString(list, -1, L"2.   Opening") == 1);
    dialog_press(h, 16);
    CHECK(ListBox_GetCount(list) == 1 && !IsWindowEnabled(GetDlgItem(h, 16)));
    dialog_press(h, 15);
    CHECK(ListBox_GetCount(list) == 2);
    dialog_press(h, 19);
    CHECK(ListBox_FindString(list, -1, L"2.   Double drawer") == 1);
    dialog_press(h, 20);
    CHECK(ListBox_GetCount(list) == 3);
    dialog_press(h, 21);
    dialog_press(h, 17);
    CHECK(ListBox_GetCurSel(list) == 0);
    dialog_press(h, 18);
    CHECK(ListBox_GetCurSel(list) == 1);
    face_editor_under_test = h;
    SendMessageW(h, WM_COMMAND, MAKEWPARAM(10, LBN_DBLCLK), (LPARAM)list);
    face_editor_under_test = NULL;
    CHECK(ListBox_FindString(list, -1, L"2.   Auto left door") == 1);
    paint_control(h, 14);
    combo_select(h, 11, 1);
    CHECK(!IsWindowEnabled(GetDlgItem(h, 15)) && IsWindowEnabled(GetDlgItem(h, 12)));
    combo_select(h, 12, 4);
    paint_control(h, 14);
    combo_select(h, 11, 3);
    combo_select(h, 12, 3);
    paint_control(h, 14);
    combo_select(h, 11, 0);
    CHECK(IsWindowEnabled(GetDlgItem(h, 23)) && !IsWindowEnabled(GetDlgItem(h, 12)));
    return IDOK;
}
static int apply_face_dialog(HWND h) {
    inspector_page(h, L"Face Items");
    dialog_press(h, 300);
    inspector_page(h, L"Front");
    CHECK(ComboBox_GetCurSel(GetDlgItem(h, 307)) == 3 && ComboBox_GetCurSel(GetDlgItem(h, 308)) == 4);
    return IDOK;
}
static int automatic_front(HWND h) {
    dialog_press(h, 23);
    CHECK(!IsWindowEnabled(GetDlgItem(h, 23)) && ListBox_GetCount(GetDlgItem(h, 10)) == 2);
    combo_select(h, 11, 1);
    combo_select(h, 12, 0);
    combo_select(h, 11, 3);
    combo_select(h, 12, 0);
    return IDOK;
}
static int cancel_face_spec(HWND h) {
    inspector_page(h, L"Face Items");
    dialog_press(h, 300);
    return IDCANCEL;
}
static int special_face(HWND h) {
    CHECK(!IsWindowEnabled(GetDlgItem(h, 22)) && !IsWindowEnabled(GetDlgItem(h, 15)));
    combo_select(h, 11, 3);
    CHECK(!IsWindowEnabled(GetDlgItem(h, 12)));
    return IDCANCEL;
}
static void face_commands(void) {
    command(NEW_PLAN);
    Json *catalog = get(app.lib.data, "items");
    Json *o = new_item(plan(), floor_data(), get(catalog, "cab-base"), v(80, 75), 0);
    CHECK(o && cabinet_type(o));
    cabinet_size(plan(), o);
    select_one(o);
    changed(true);
    int step = app.doc.current;
    expect_inspector(L"Cabinet Specification", apply_face_dialog);
    expect_step((DialogStep){224, L"Cabinet Face Items", NULL, set_face_items});
    expect_inspector(L"Cabinet Face Item", set_face_item);
    command(SPEC);
    check_ui_idle();
    CHECK(app.doc.current == step + 1);
    Json *rows = property(o, "props.face"), *door = at(rows, 1), *props = get(o, "props");
    CHECK(count(rows) == 3 && is(door, "type", "door") && is(door, "style", "glass") &&
          is(door, "hinge", "left"));
    CHECK(num(door, "h") == 8 && num(at(rows, 2), "n") == 2 && !get(at(rows, 2), "h"));
    CHECK(is(get(props, "sides"), "back", "match-front") && is(get(props, "sides"), "right", "paneled"));
    int n;
    CabinetFace *faces = all_cabinet_faces(plan(), cabinet(plan(), o), &n);
    CHECK(n == 9 && faces[1].left && SAME(faces[1].style, "glass") && faces[4].outside &&
          SAME(faces[8].kind, "panel"));
    free(faces);
    uint64_t stamp = json_stamp(0, o);
    expect_inspector(L"Cabinet Specification", cancel_face_spec);
    expect_step((DialogStep){224, NULL, NULL, automatic_front});
    command(SPEC);
    CHECK(app.doc.current == step + 1 && json_stamp(0, o) == stamp);
    expect_step((DialogStep){224, NULL, NULL, automatic_front});
    command(CAB_FRONTS);
    CHECK(app.doc.current == step + 2 && !property(o, "props.face") && !property(o, "props.sides"));
    command(UNDO);
    CHECK(count(property(at(get(plan(), "objects"), 0), "props.face")) == 3);
    Json *corner = new_item(plan(), floor_data(), get(catalog, "cab-corner-base"), v(200, 200), 0);
    CHECK(corner);
    select_one(corner);
    changed(true);
    expect_step((DialogStep){224, NULL, NULL, special_face});
    command(CAB_FRONTS);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}

static void room_box(double x, double y, double w, double h) {
    V pt0[4] = {v(x, y), v(x + w, y), v(x + w, y + h), v(x, y + h)};
    for (int i = 0; i < 4; i++)
        CHECK(wall_add(plan(), level_id(), pt0[i], pt0[(i + 1) % 4], 6, "wall"));
}
static void check_dimension(HWND h, int slot, double expected) {
    wchar_t buf[128];
    char input[512];
    double x = 0;
    CHECK(GetDlgItemTextW(h, 300 + slot, buf, COUNT(buf)) &&
          WideCharToMultiByte(CP_UTF8, 0, buf, -1, input, sizeof input, NULL, NULL));
    if (!read_length(input, units(plan()), &x) || fabs(x - expected) > .01) {
        fprintf(stderr, "FAILED dimension slot %d: expected %.5g got [%s] = %.5g\n", slot, expected, input, x);
        exit(1);
    }
}

static int edit_room_section(HWND h) {
    CHECK(GetDlgItem(h, 30));
    inspector_page(h, L"Structure");
    inspector_change(h, 2, L"-2 in");
    check_dimension(h, 6, -2);
    inspector_change(h, 4, L"100 in");
    check_dimension(h, 1, 97.25);
    check_dimension(h, 5, 98.75);
    inspector_change(h, 7, L"1.5 in");
    CHECK(IsDlgButtonChecked(h, 308) == BST_UNCHECKED);
    check_dimension(h, 4, 100.75);
    inspector_check(h, 8, true);
    check_dimension(h, 7, .75);
    check_dimension(h, 4, 100);
    inspector_change(h, 5, L"99.5 in");
    check_dimension(h, 1, 98);
    inspector_page(h, L"Ceiling");
    SendMessageW(h, WM_TIMER, 36, 0);
    check_dimension(h, 1, 98);
    inspector_change(h, 2, L"3/4 in");
    CHECK(IsDlgButtonChecked(h, 303) == BST_UNCHECKED);
    inspector_choose(h, 0, L"Cathedral");
    inspector_choose(h, 0, L"Tray");
    inspector_page(h, L"Structure");
    SendMessageW(h, WM_TIMER, 36, 0);
    check_dimension(h, 5, 99.25);
    inspector_page(h, L"Room");
    inspector_change(h, 1, L"Studio");
    return IDOK;
}
static int reset_room_section(HWND h) {
    inspector_page(h, L"Ceiling");
    inspector_check(h, 3, true);
    check_dimension(h, 2, .5);
    inspector_change(h, 1, L"109 in");
    inspector_page(h, L"Structure");
    inspector_change(h, 1, L"115 in");
    check_dimension(h, 5, 116.5);
    inspector_change(h, 6, L"1 in");
    check_dimension(h, 2, 1);
    check_dimension(h, 5, 113.5);
    return IDOK;
}
static int change_saved_room_during_edit(HWND h) {
    inspector_page(h, L"Room");
    inspector_change(h, 1, L"Earlier name");
    setstr(at(get(plan(), "roomTags"), 0), "name", "Newer name");
    return IDOK;
}
static void room_commands(void) {
    command(NEW_PLAN);
    room_box(0, 0, 210, 178);
    changed(true);
    CHECK(app.faces.n == 1);
    select_one(room_reference(0));
    CHECK(app.sel && count(get(plan(), "roomTags")) == 0);
    int step = app.doc.current;
    expect_inspector(L"Room Specification", edit_room_section);
    command(SPEC);
    check_ui_idle();
    Json *room = at(get(plan(), "roomTags"), 0);
    CHECK(room && app.doc.current == step + 1 && is(room, "name", "Studio"));
    CHECK(num(get(room, "structure"), "floorOffset") == -2 && !property(room, "structure.floorFinish"));
    CHECK(num(get(room, "ceiling"), "height") == 98 && num(get(room, "ceiling"), "finish") == .75 &&
          is(get(room, "ceiling"), "type", "tray"));
    select_one(room);
    expect_inspector(L"Room Specification", change_saved_room_during_edit);
    command(SPEC);
    check_ui_idle();
    CHECK(app.doc.current == step + 1 && is(room, "name", "Newer name"));
    setstr(room, "name", "Studio");
    expect_inspector(L"Room Specification", reset_room_section);
    command(SPEC);
    CHECK(num(get(room, "structure"), "floorOffset") == 1 && !property(room, "ceiling.finish") &&
          num(get(room, "ceiling"), "height") == 115);
    check_ui_idle();
    command(UNDO);
    room = at(get(plan(), "roomTags"), 0);
    CHECK(num(get(room, "ceiling"), "height") == 98);
    Json *item =
        new_item(plan(), floor_data(), get(get(app.lib.data, "items"), "fx-range-gas-30"), v(80, 80), 0);
    CHECK(item);
    changed(true);
    expect_choice(L"Auto-Name Rooms", L"Apply all suggestions");
    command(AUTO_ROOM_NAMES);
    CHECK(is(room, "name", "Studio") && is(room, "type", "kitchen"));
    command(UNDO);
    room = at(get(plan(), "roomTags"), 0);
    CHECK(is(room, "name", "Studio") && !is(room, "type", "kitchen"));
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}

static int room_type_pick(HWND h, const wchar_t *name, bool add) {
    HWND list = GetDlgItem(h, 10);
    int row = grid_row(h, L"Name", name);
    if (!add)
        ListView_SetItemState(list, -1, 0, LVIS_SELECTED);
    ListView_SetItemState(list, row, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
    return row;
}
static void room_type_read(HWND h, int row, const wchar_t *heading, const wchar_t *want) {
    wchar_t value[256];
    ListView_GetItemText(GetDlgItem(h, 10), row, grid_column(h, heading), value, COUNT(value));
    CHECK(!wcscmp(value, want));
}
static int make_room_type(HWND h) {
    inspector_change(h, 0, L"Recording Booth");
    inspector_choose(h, 1, L"Garage");
    inspector_page(h, L"Finishes");
    inspector_choose(h, 3, L"Solid color");
    inspector_change(h, 4, L"#a9dfca");
    inspector_page(h, L"Label");
    inspector_check(h, 1, false);
    return IDOK;
}
static int copy_room_type(HWND h) {
    inspector_change(h, 0, L"Screening");
    inspector_choose(h, 1, L"Interior");
    return IDOK;
}
static int rename_room_type(HWND h) {
    inspector_change(h, 0, L"Screening Room");
    return IDOK;
}
static int shared_room_types(HWND h) {
    inspector_page(h, L"Type");
    inspector_check(h, 2, false);
    inspector_page(h, L"Label");
    inspector_check(h, 0, false);
    return IDOK;
}
static int room_types_list(HWND h) {
    CHECK(IsWindowEnabled(GetDlgItem(h, IDHELP)));
    expect_prompt(L"Help for Room Type Defaults", L"area calculations", IDOK);
    SendMessageW(h, WM_HELP, 0, 0);
    expect_prompt(L"Help for Room Type Defaults", L"area calculations", IDOK);
    dialog_press(h, IDHELP);
    HWND list = GetDlgItem(h, 10);
    int base = ListView_GetItemCount(list);
    CHECK(base >= 42 && !child_shown(GetDlgItem(h, 20)));
    CHECK(!IsWindowEnabled(GetDlgItem(h, 14)) && !IsWindowEnabled(GetDlgItem(h, 18)));
    dialog_press(h, 16);
    CHECK((int)ListView_GetSelectedCount(list) == base && !IsWindowEnabled(GetDlgItem(h, 13)));
    dialog_press(h, 19);
    CHECK(!ListView_GetSelectedCount(list) && !IsWindowEnabled(GetDlgItem(h, IDOK)));
    dialog_press(h, 12);
    CHECK(ListView_GetItemCount(list) == base + 1);
    int booth = grid_row(h, L"Name", L"Recording Booth");
    CHECK(ListView_GetNextItem(list, -1, LVNI_SELECTED) == booth);
    room_type_read(h, booth, L"Function", L"Garage");
    room_type_read(h, booth, L"Living", L"No");
    room_type_read(h, booth, L"Conditioned", L"No");
    room_type_read(h, booth, L"Source", L"Plan");
    dialog_press(h, 13);
    int room = grid_row(h, L"Name", L"Screening");
    room_type_read(h, room, L"Living", L"Yes");
    room_type_read(h, room, L"Conditioned", L"Yes");
    CHECK(ListView_GetNextItem(list, -1, LVNI_SELECTED) == room);
    NMLVKEYDOWN f2 = {.hdr = {list, 10, LVN_KEYDOWN}, .wVKey = VK_F2};
    SendMessageW(h, WM_NOTIFY, 10, (LPARAM)&f2);
    room_type_pick(h, L"Screening Room", false);
    room_type_pick(h, L"Recording Booth", true);
    dialog_press(h, IDOK);
    room = grid_row(h, L"Name", L"Screening Room");
    room_type_read(h, room, L"Conditioned", L"No");
    room_type_pick(h, L"Living Room", false);
    expect_prompt(L"Room Types", L"Remove", IDYES);
    f2.wVKey = VK_DELETE;
    SendMessageW(h, WM_NOTIFY, 10, (LPARAM)&f2);
    CHECK(ListView_GetItemCount(list) == base + 1 && IsWindowEnabled(GetDlgItem(h, 15)));
    dialog_press(h, 15);
    CHECK(ListView_GetItemCount(list) == base + 2);
    room_type_pick(h, L"Recording Booth", false);
    expect_prompt(L"Room Types", L"Remove", IDYES);
    dialog_press(h, 14);
    CHECK(ListView_GetItemCount(list) == base + 1);
    return IDCANCEL;
}
static int from_room_types(HWND h) {
    CHECK(child_shown(GetDlgItem(h, 20)));
    dialog_press(h, 12);
    CHECK(!property(plan(), "roomTypeEdits.room-type-1"));
    room_type_pick(h, L"Recording Booth", false);
    dialog_press(h, 20);
    return 1;
}
static int choose_new_room_type(HWND h) {
    inspector_page(h, L"Room");
    dialog_press(h, 308);
    HWND combo = GetDlgItem(h, 300);
    CHECK(ComboBox_GetCurSel(combo) == ComboBox_FindStringExact(combo, -1, L"Recording Booth"));
    CHECK(ComboBox_FindStringExact(GetDlgItem(h, 302), -1, L"Room type default (excluded)") >= 0);
    inspector_choose(h, 2, L"Include in living area");
    inspector_choose(h, 3, L"Conditioned");
    return IDOK;
}
static int cancel_new_room_type(HWND h) {
    choose_new_room_type(h);
    return IDCANCEL;
}
static int use_area_defaults(HWND h) {
    inspector_page(h, L"Room");
    inspector_choose(h, 2, L"Room type default (excluded)");
    inspector_choose(h, 3, L"Room type default (unconditioned)");
    return IDOK;
}
static int concurrent_type_change(HWND h) {
    inspector_change(h, 0, L"Discarded draft");
    setstr(ensure(settings(plan()), "roomLabels", OBJECT), "testChange", "keep");
    return IDOK;
}
static int interrupted_type_list(HWND h) {
    dialog_press(h, 12);
    return IDCANCEL;
}
static void room_types_commands(void) {
    command(NEW_PLAN);
    int start = app.doc.current;
    expect_step((DialogStep){213, L"Room Type Defaults", NULL, interrupted_type_list});
    expect_inspector(L"Room Type", concurrent_type_change);
    command(ROOM_DEFINITIONS);
    check_ui_idle();
    CHECK(app.doc.current == start && !property(plan(), "roomTypeEdits.room-type-1"));
    CHECK(is(get(settings(plan()), "roomLabels"), "testChange", "keep"));
    unset(get(settings(plan()), "roomLabels"), "testChange");
    expect_step((DialogStep){213, L"Room Type Defaults", NULL, room_types_list});
    expect_inspector(L"Room Type", make_room_type);
    expect_inspector(L"Room Type", copy_room_type);
    expect_inspector(L"Rename Room Type", rename_room_type);
    expect_inspector(L"Multiple Room Type Defaults", shared_room_types);
    command(ROOM_DEFINITIONS);
    check_ui_idle();
    CHECK(!property(plan(), "roomTypeEdits.room-type-1"));
    Json *t = property(plan(), "roomTypeEdits.room-type-2");
    CHECK(is(t, "label", "Screening Room") && !option(t, "conditioned", true) &&
          !option(get(t, "labelParts"), "name", true));
    command(UNDO);
    CHECK(property(plan(), "roomTypeEdits.room-type-1"));
    command(REDO);
    room_box(0, 0, 180, 190);
    changed(true);
    select_one(room_reference(0));
    uint64_t stamp = json_stamp(0, plan());
    int step = app.doc.current;
    for (int k = 0; k < 2; k++) {
        expect_inspector(L"Room Specification", k ? choose_new_room_type : cancel_new_room_type);
        expect_step((DialogStep){213, L"Room Type", NULL, from_room_types});
        expect_inspector(L"Room Type", make_room_type);
        command(SPEC);
        check_ui_idle();
        if (!k)
            CHECK(json_stamp(0, plan()) == stamp && app.doc.current == step &&
                  count(get(plan(), "roomTags")) == 0);
    }
    Json *tag = at(get(plan(), "roomTags"), 0);
    CHECK(app.doc.current == step + 1 && is(tag, "type", "room-type-1") && flag(tag, "conditioned") &&
          flag(tag, "livingArea"));
    CHECK(room_counts(app.lib, plan(), tag, true) && living_room_area(&app.faces, 0, floor_data()));
    select_one(tag);
    expect_inspector(L"Room Specification", use_area_defaults);
    command(SPEC);
    check_ui_idle();
    CHECK(!get(tag, "conditioned") && !get(tag, "livingArea") && !room_counts(app.lib, plan(), tag, true) &&
          !living_room_area(&app.faces, 0, floor_data()));
    command(UNDO);
    command(UNDO);
    CHECK(!property(plan(), "roomTypeEdits.room-type-1") && count(get(plan(), "roomTags")) == 0);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}

static int profile_tile(HWND h, const wchar_t *group, const wchar_t *profile) {
    HWND list = GetDlgItem(h, 10), folders = GetDlgItem(h, 11);
    Json *profiles = property(app.lib.data, "trim.profiles");
    int groups = 0;
    EACH (profiles, i) {
        const char *name = text(at(profiles, i), "folder");
        int j = 0;
        while (j < i && !is(at(profiles, j), "folder", name))
            j++;
        groups += j == i;
    }
    CHECK(groups >= 10 && ListBox_GetCount(folders) == groups + 1 && ListView_GetItemCount(list) > 0);
    HIMAGELIST images = ListView_GetImageList(list, LVSIL_NORMAL);
    CHECK(images && ImageList_GetImageCount(images) == count(profiles));
    int size = 0, height = 0;
    CHECK(ImageList_GetIconSize(images, &size, &height) && size >= 56 && height == size);
    int pos = ListBox_FindStringExact(folders, -1, group);
    CHECK(pos > 0);
    dialog_pick(h, 11, pos);
    LVFINDINFOW info = {.flags = LVFI_STRING, .psz = profile};
    int row = ListView_FindItem(list, -1, &info);
    CHECK(row >= 0);
    ListView_SetItemState(list, row, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
    wchar_t tip[512];
    CHECK(GetDlgItemTextW(h, 12, tip, COUNT(tip)) && wcsstr(tip, profile) && wcsstr(tip, L"deep"));
    CHECK(IsWindowEnabled(GetDlgItem(h, IDOK)));
    child_click(list, row, true);
    return IDOK;
}
static int stale_profile_tile(HWND h) {
    setnum(settings(plan()), "profileRevision", 1);
    changed(true);
    return profile_tile(h, L"Boards", L"1x4 Board 3 1/2\"");
}
static int invalid_profile_tile(HWND h) {
    HWND list = GetDlgItem(h, 10);
    int row = ListView_GetNextItem(list, -1, LVNI_SELECTED);
    CHECK(row >= 0);
    LVITEMW item = {.mask = LVIF_PARAM, .iItem = row, .lParam = (LPARAM)1 << 34};
    CHECK(ListView_SetItem(list, &item));
    ListView_SetItemState(list, row, 0, LVIS_SELECTED);
    ListView_SetItemState(list, row, LVIS_SELECTED, LVIS_SELECTED);
    CHECK(!IsWindowEnabled(GetDlgItem(h, IDOK)));
    return IDCANCEL;
}
static int chair_tile(HWND h) {
    return profile_tile(h, L"Chair Rails", L"Chair Rail 3\"");
}
static int shoe_tile(HWND h) {
    return profile_tile(h, L"Base Moldings", L"Base Shoe 3/4\"");
}
static int board_tile(HWND h) {
    return profile_tile(h, L"Boards", L"1x4 Board 3 1/2\"");
}
static int individual_trim(HWND h) {
    inspector_choose(h, 0, L"None");
    inspector_choose(h, 1, L"None");
    inspector_choose(h, 2, L"None");
    inspector_check(h, 3, true);
    return IDOK;
}
static int many_trim(HWND h) {
    inspector_choose(h, 0, L"Ranch 3 1/4\"");
    inspector_choose(h, 1, L"None");
    inspector_choose(h, 2, L"Cove 3 1/2\"");
    return IDOK;
}
static void render_diagram(HWND h);
static int change_trim_piece(HWND h) {
    CHECK(GetDlgItem(h, 30));
    inspector_choose(h, 1, L"Base molding");
    check_dimension(h, 4, 0);
    inspector_change(h, 2, L"6 in");
    inspector_change(h, 3, L"1 in");
    inspector_change(h, 4, L"4 in");
    inspector_change(h, 5, L"1/2 in");
    render_diagram(h);
    return IDOK;
}
static int custom_trim(HWND h) {
    HWND list = GetDlgItem(h, 10);
    CHECK(ListView_GetItemCount(list) == 0 && !IsWindowEnabled(GetDlgItem(h, 13)));
    dialog_press(h, 12);
    int row = grid_row(h, L"Profile", L"Chair Rail 3\"");
    CHECK(row == 0 && !IsWindowEnabled(GetDlgItem(h, 17)) && !IsWindowEnabled(GetDlgItem(h, 18)));
    paint_control(h, 19);
    child_click(list, row, true);
    CHECK(grid_row(h, L"Type", L"Base Molding") == 0);
    dialog_press(h, 14);
    dialog_press(h, 15);
    CHECK(grid_row(h, L"Profile", L"Base Shoe 3/4\"") == 1);
    dialog_press(h, 17);
    CHECK(grid_row(h, L"Profile", L"Base Shoe 3/4\"") == 0);
    dialog_press(h, 18);
    dialog_press(h, 14);
    dialog_press(h, 16);
    CHECK(ListView_GetItemCount(list) == 2);
    paint_control(h, 19);
    return IDOK;
}
static int change_cover(HWND h) {
    CHECK(GetDlgItem(h, 30));
    inspector_change(h, 0, L"Stone band");
    inspector_change(h, 2, L"42 in");
    inspector_change(h, 3, L"0 in");
    CHECK(IsWindowEnabled(GetDlgItem(h, 304)));
    inspector_change(h, 4, L"6 in");
    inspector_change(h, 5, L"1 1/4 in");
    render_diagram(h);
    return IDOK;
}
static int custom_cover(HWND h) {
    dialog_press(h, 12);
    CHECK(grid_row(h, L"Covering", L"Wainscot") == 0);
    dialog_press(h, 14);
    dialog_press(h, 13);
    CHECK(grid_row(h, L"Covering", L"Stone band") == 1);
    wchar_t detail[1024], count_text[96];
    CHECK(GetDlgItemTextW(h, 20, detail, COUNT(detail)) && wcsstr(detail, L"Stone band\r\nBottom above floor    ") == detail &&
          wcsstr(detail, L"\r\nGap below ceiling    ") && wcsstr(detail, L"\r\nThickness    "));
    CHECK(GetDlgItemTextW(h, 21, count_text, COUNT(count_text)) && !wcscmp(count_text, L"2 wall coverings"));
    paint_control(h, 19);
    return IDOK;
}
static int cancel_cover(HWND h) {
    dialog_press(h, 16);
    CHECK(ListView_GetItemCount(GetDlgItem(h, 10)) == 1);
    return IDCANCEL;
}
static int choose_molding_edges(HWND h) {
    HWND grid = GetDlgItem(h, 10);
    CHECK(ListView_GetItemCount(grid) == 4 && ListView_GetCheckState(grid, 1));
    dialog_press(h, 13);
    for (int k = 0; k < 4; k++)
        CHECK(!ListView_GetCheckState(grid, k));
    dialog_press(h, 12);
    ListView_SetCheckState(grid, 2, FALSE);
    ListView_SetCheckState(grid, 0, FALSE);
    ListView_SetItemState(grid, 1, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
    wchar_t msg[200];
    CHECK(GetDlgItemTextW(h, 14, msg, COUNT(msg)) && wcsstr(msg, L"2 of 4 edges"));
    paint_control(h, 11);
    return IDOK;
}
static int remove_edited_path(HWND h) {
    select_one(NULL);
    remove_at(get(plan(), "moldingPolylines"), 0);
    dialog_press(h, 12);
    return choose_molding_edges(h);
}
static int edit_removed_path(HWND h) {
    inspector_change(h, 0, L"45 in");
    dialog_press(h, 304);
    wchar_t msg[256];
    CHECK(GetDlgItemTextW(h, 303, msg, COUNT(msg)) && wcsstr(msg, L"2 of 4 edges"));
    return IDOK;
}
static int add_path_trim(HWND h) {
    dialog_press(h, 12);
    CHECK(ListView_GetItemCount(GetDlgItem(h, 10)) == 2);
    paint_control(h, 19);
    return IDOK;
}
static int path_profiles(HWND h) {
    inspector_change(h, 0, L"27 in");
    inspector_check(h, 2, true);
    dialog_press(h, 304);
    wchar_t msg[256];
    CHECK(GetDlgItemTextW(h, 303, msg, COUNT(msg)) && wcsstr(msg, L"2 of 4 edges"));
    CHECK(IsWindowEnabled(GetDlgItem(h, 305)));
    dialog_press(h, 307);
    CHECK(GetDlgItemTextW(h, 306, msg, COUNT(msg)) && wcsstr(msg, L"2 moldings"));
    return IDOK;
}
static int show_all_edges(HWND h) {
    dialog_press(h, 305);
    wchar_t msg[256];
    CHECK(GetDlgItemTextW(h, 303, msg, COUNT(msg)) && wcsstr(msg, L"4 of 4 edges"));
    CHECK(!IsWindowEnabled(GetDlgItem(h, 305)));
    inspector_check(h, 8, false);
    CHECK(GetDlgItemTextW(h, 303, msg, COUNT(msg)) && wcsstr(msg, L"3 of 3 edges"));
    return IDOK;
}
static int change_trim_selection(HWND h) {
    many_trim(h);
    select_one(room_reference(1));
    return IDOK;
}
static int remove_cover_selection(HWND h) {
    dialog_press(h, 16);
    CHECK(ListView_GetItemCount(GetDlgItem(h, 10)) == 1);
    select_one(NULL);
    return IDOK;
}
static void trim_commands(void) {
    command(NEW_PLAN);
    room_box(0, 0, 144, 144);
    room_box(250, 20, 174, 120);
    changed(true);
    CHECK(app.faces.n == 2);
    select_one(room_reference(0));
    CHECK(toggle_selection(room_reference(1)));
    int original_step = app.doc.current;
    uint64_t original_plan = json_stamp(0, plan());
    expect_inspector(L"Moldings of 2 Rooms", change_trim_selection);
    command(MOLD_ROOMS);
    CHECK(app.doc.current == original_step && json_stamp(0, plan()) == original_plan);
    CHECK(selection_count() == 1 && room_index(app.sel) == 1);
    select_one(room_reference(0));
    CHECK(toggle_selection(room_reference(1)));
    expect_inspector(L"Moldings of 2 Rooms", many_trim);
    command(MOLD_ROOMS);
    for (int i = 0; i < 2; i++) {
        Json *rows = get(app.faces.room[i].tag, "moldingList");
        CHECK(count(rows) == 2 && is(at(rows, 0), "profile", "base-ranch") &&
              is(at(rows, 1), "profile", "crown-cove"));
    }
    select_one(room_reference(0));
    CHECK(toggle_selection(room_reference(1)));
    expect_step((DialogStep){226, L"Wall Coverings", NULL, custom_cover});
    expect_choice(L"Wall Coverings", L"Wainscot Paneling");
    expect_inspector(L"Wall Covering", change_cover);
    command(MOLD_COVERINGS);
    check_ui_idle();
    for (int i = 0; i < 2; i++) {
        Json *items = get(app.faces.room[i].tag, "wallCoverings"), *course = at(items, 1);
        CHECK(count(items) == 2 && is(course, "name", "Stone band") && !get(course, "height"));
        CHECK(num(course, "bottom") == 42 && num(course, "thickness") == 1.25 && num(course, "toCeiling") == 6);
    }
    int step = app.doc.current;
    uint64_t stamp = json_stamp(0, plan());
    select_one(room_reference(0));
    expect_step((DialogStep){226, L"Wall Coverings", NULL, remove_cover_selection});
    command(MOLD_COVERINGS);
    CHECK(!selection_count() && app.doc.current == step && json_stamp(0, plan()) == stamp);
    select_one(room_reference(0));
    expect_step((DialogStep){226, L"Wall Coverings", NULL, cancel_cover});
    command(MOLD_COVERINGS);
    CHECK(app.doc.current == step && json_stamp(0, plan()) == stamp);
    expect_inspector(L"Room Moldings", individual_trim);
    expect_step((DialogStep){226, L"Moldings", NULL, custom_trim});
    expect_step((DialogStep){225, L"Molding Profiles", NULL, chair_tile});
    expect_inspector(L"Molding", change_trim_piece);
    expect_step((DialogStep){225, L"Molding Profiles", NULL, shoe_tile});
    command(MOLD_ROOMS);
    check_ui_idle();
    Json *rows = get(app.faces.room[0].tag, "moldingList"), *first = at(rows, 0), *second = at(rows, 1);
    CHECK(count(rows) == 2 && is(first, "profile", "chair-colonial") && is(first, "type", "base"));
    CHECK(num(first, "height") == 6 && num(first, "width") == 1 && num(first, "vOffset") == 4 &&
          num(first, "hOffset") == .5);
    CHECK(is(second, "profile", "base-shoe") && num(second, "height") == .75 && !get(second, "width"));
    CHECK(is(at(get(app.faces.room[1].tag, "moldingList"), 0), "profile", "base-ranch"));
    select_one(room_reference(0));
    command(MOLD_RESET);
    CHECK(!get(app.faces.room[0].tag, "moldingList"));
    command(UNDO);
    CHECK(count(get(app.faces.room[0].tag, "moldingList")) == 2);
    expect_step((DialogStep){225, L"Molding Profiles", NULL, invalid_profile_tile});
    command(MOLD_PATH);
    CHECK(app.variant != MOLD_PATH);
    expect_step((DialogStep){225, L"Molding Profiles", NULL, stale_profile_tile});
    command(MOLD_PATH);
    CHECK(app.variant != MOLD_PATH && num(settings(plan()), "profileRevision") == 1);
    command(UNDO);
    expect_step((DialogStep){225, L"Molding Profiles", NULL, board_tile});
    command(MOLD_PATH);
    CHECK(app.tool == RECT_TOOL && app.variant == MOLD_PATH && is(app.tool_options, "profile", "board-1x4"));
    CHECK(molding_draw(v(20, 20), v(120, 120)));
    Json *path = at(get(plan(), "moldingPolylines"), 0);
    CHECK(path && flag(path, "closed") && count(get(path, "pts")) == 4 &&
          is(at(get(path, "items"), 0), "profile", "board-1x4"));
    set_tool(SELECT_TOOL);
    select_one(path);
    expect_inspector(L"Molding Polyline", path_profiles);
    expect_step((DialogStep){227, L"Molding Edges", NULL, choose_molding_edges});
    expect_step((DialogStep){226, L"Moldings", NULL, add_path_trim});
    expect_step((DialogStep){225, L"Molding Profiles", NULL, chair_tile});
    command(SPEC);
    check_ui_idle();
    CHECK(flag(path, "flip") && num(path, "height") == 27 && count(get(path, "items")) == 2);
    Json *chair = at(get(path, "items"), 1);
    CHECK(is(chair, "profile", "chair-colonial") && num(chair, "vOffset") == 0);
    CHECK(count(get(path, "skip")) == 2 && at(get(path, "skip"), 0)->number == 0 &&
          at(get(path, "skip"), 1)->number == 2);
    select_one(path);
    expect_inspector(L"Molding Polyline", show_all_edges);
    command(SPEC);
    check_ui_idle();
    CHECK(!get(path, "skip") && !flag(path, "closed"));
    command(UNDO);
    CHECK(count(get(at(get(plan(), "moldingPolylines"), 0), "skip")) == 2);
    step = app.doc.current;
    path = at(get(plan(), "moldingPolylines"), 0);
    expect_inspector(L"Molding Polyline", edit_removed_path);
    expect_step((DialogStep){227, L"Molding Edges", NULL, remove_edited_path});
    CHECK(trim_specification(path));
    CHECK(!count(get(plan(), "moldingPolylines")) && app.doc.current == step);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static void check_combo_value(HWND h, int slot, const wchar_t *expected) {
    wchar_t value[384];
    CHECK(GetDlgItemTextW(h, 300 + slot, value, COUNT(value)) > 0);
    if (wcscmp(expected, value)) {
        fwprintf(stderr, L"FAILED expected choice %ls in field %d, got %ls\n", expected, slot, value);
        exit(1);
    }
}
static void render_diagram(HWND h) {
    HWND pane = GetDlgItem(h, 30);
    RECT rect;
    CHECK(pane && GetClientRect(pane, &rect) && rect.right > 0 && rect.bottom > 0);
    HDC dc = CreateCompatibleDC(NULL);
    HBITMAP bmp = CreateBitmap(rect.right, rect.bottom, 1, 32, NULL);
    HGDIOBJ old = SelectObject(dc, bmp);
    CHECK(old);
    SendMessageW(pane, WM_PRINTCLIENT, (WPARAM)dc, PRF_CLIENT);
    COLORREF bg = GetPixel(dc, 2, 2);
    int ink = 0;
    for (int y = 0; y < rect.bottom; y += 3)
        for (int x = 0; x < rect.right; x += 3)
            ink += GetPixel(dc, x, y) != bg;
    CHECK(ink > 20);
    SelectObject(dc, old);
    CHECK(DeleteObject(bmp) && DeleteDC(dc));
}
static int interrupted_survey(HWND h) {
    check_combo_value(h, 0, L"3. Easting");
    setbool(settings(plan()), "duringSurvey", true);
    return IDOK;
}
static int original_survey(HWND h) {
    check_combo_value(h, 0, L"3. Easting");
    check_combo_value(h, 1, L"2. Northing");
    check_combo_value(h, 2, L"4. Elevation");
    check_combo_value(h, 4, L"Keep coordinates");
    CHECK(IsDlgButtonChecked(h, 305) && IsDlgButtonChecked(h, 306) && !IsDlgButtonChecked(h, 307) &&
          !IsDlgButtonChecked(h, 308));
    render_diagram(h);
    return IDOK;
}

static int overlap_columns(HWND h) {
    inspector_choose(h, 0, L"2. Northing");
    render_diagram(h);
    return IDOK;
}
static int center_survey(HWND h) {
    check_combo_value(h, 4, L"Center on house");
    CHECK(!IsDlgButtonChecked(h, 306) && IsDlgButtonChecked(h, 308));
    inspector_choose(h, 0, L"3. Easting");
    inspector_choose(h, 3, L"Meters");
    inspector_check(h, 6, true);
    inspector_check(h, 7, true);
    render_diagram(h);
    return IDOK;
}
static int distant_survey(HWND h) {
    check_combo_value(h, 4, L"Center on plan origin");
    render_diagram(h);
    inspector_choose(h, 4, L"Center on current view");
    render_diagram(h);
    return IDCANCEL;
}
static void survey_commands(const wchar_t *dir) {
    command(NEW_PLAN);
    wchar_t path[1024];
    swprintf(path, COUNT(path), L"%ls\\Elevation.csv", dir);
    CHECK(save_bytes(
        path,
        "\xef\xbb\xbf# A field survey\r\nID,Northing,Easting,Elevation,Description\r\n1,30,15,1.5,\"grade, "
        "existing\"\r\n2,20,60,2,pad\r\n3,20,15,2.5,A\r\n4,30,60,3,B\r\nbad row\r\n"));
    int before_import = app.doc.current, previous_points = count(property(plan(), "terrain.points"));
    expect_file(false, L"csv", path);
    expect_inspector(L"Import Terrain Data", interrupted_survey);
    command(SITE_IMPORT);
    CHECK(flag(settings(plan()), "duringSurvey") && before_import == app.doc.current);
    CHECK(count(property(plan(), "terrain.points")) == previous_points);
    unset(settings(plan()), "duringSurvey");
    expect_file(false, L"csv", path);
    expect_inspector(L"Import Terrain Data", original_survey);
    expect_prompt(L"HomeCraft", L"Imported 4 elevation points. Skipped 1 row.", IDOK);
    command(SITE_IMPORT);
    check_ui_idle();
    Json *terrain = get(plan(), "terrain"), *points = get(terrain, "points");
    CHECK(count(points) == 4 && count(get(terrain, "perimeter")) == 4 && app.sel == terrain);
    CHECK(dist(pt(at(points, 0), "p"), v(180, -360)) < .01 && num(at(points, 0), "z") == 18);
    Bounds b = site_bounds(plan());
    CHECK(b.valid && dist(b.lo, v(180, -360)) < .01 && dist(b.hi, v(720, -240)) < .01);
    FILE *file0 = _wfopen(path, L"wb");
    CHECK(file0);
    fputs("ID;Northing;Easting;Elevation\n", file0);
    for (int i = 0; i < 400; i++)
        fprintf(file0, "%d;%d;%d;%.5f\n", i + 1, 4500000 + i / 20, 2500000 + i % 20, (i % 20) * .0254);
    CHECK(fclose(file0) == 0);
    uint64_t stamp = json_stamp(0, plan());
    expect_file(false, L"csv", path);
    expect_inspector(L"Import Terrain Data", distant_survey);
    command(SITE_IMPORT);
    check_ui_idle();
    CHECK(json_stamp(0, plan()) == stamp);
    room_box(20, 10, 240, 180);
    select_one(NULL);
    changed(true);
    app.center = v(551, 386);
    int step = app.doc.current;
    expect_file(false, L"csv", path);
    expect_inspector(L"Import Terrain Data", overlap_columns);
    expect_prompt(L"HomeCraft", L"Choose separate columns", IDOK);
    expect_inspector(L"Import Terrain Data", center_survey);
    expect_prompt(L"HomeCraft", L"Imported 400 elevation points", IDOK);
    command(SITE_IMPORT);
    check_ui_idle();
    terrain = get(plan(), "terrain");
    points = get(terrain, "points");
    b = site_bounds(plan());
    CHECK(app.doc.current == step + 1 && count(points) == 400 && is(terrain, "smoothing", "linear"));
    CHECK(dist(mul(add(b.lo, b.hi), .5), v(140, 100)) < .02 && fabs(b.hi.y - b.lo.y - 19 / .0254) < .02);
    CHECK(fabs(num(at(points, 399), "z") - 19) < .01);
    CHECK(pt(at(points, 399), "p").y < pt(at(points, 0), "p").y);
    command(UNDO);
    CHECK(count(property(plan(), "terrain.points")) == 4);
    command(REDO);
    CHECK(count(property(plan(), "terrain.points")) == 400);
    CHECK(DeleteFileW(path));
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}

static int gate_changes(HWND h) {
    inspector_page(h, L"Fence");
    check_dimension(h, 4, 384);
    check_combo_value(h, 5, L"6");
    check_combo_value(h, 6, L"0");
    inspector_choose(h, 0, L"Picket");
    check_dimension(h, 1, 42);
    inspector_change(h, 1, L"57 in");
    inspector_choose(h, 0, L"Chain link");
    check_dimension(h, 1, 57);
    inspector_change(h, 2, L"48 in");
    check_combo_value(h, 5, L"9");
    dialog_press(h, 307);
    check_combo_value(h, 6, L"1");
    inspector_page(h, L"Gates");
    check_combo_value(h, 0, L"Gate 1");
    check_dimension(h, 1, 120);
    check_dimension(h, 2, 42);
    inspector_change(h, 2, L"36 in");
    dialog_press(h, 303);
    check_combo_value(h, 5, L"2");
    check_combo_value(h, 0, L"Gate 2");
    check_dimension(h, 1, 312);
    check_dimension(h, 2, 42);
    inspector_change(h, 1, L"305 in");
    dialog_press(h, 303);
    check_combo_value(h, 0, L"Gate 3");
    check_dimension(h, 1, 51);
    inspector_choose(h, 0, L"Gate 1");
    check_dimension(h, 2, 36);
    inspector_choose(h, 0, L"Gate 2");
    check_dimension(h, 1, 305);
    inspector_choose(h, 0, L"Gate 3");
    dialog_press(h, 304);
    check_combo_value(h, 0, L"Gate 2");
    check_dimension(h, 1, 305);
    inspector_page(h, L"Fence");
    check_combo_value(h, 6, L"2");
    inspector_check(h, 3, true);
    inspector_page(h, L"Gates");
    dialog_press(h, 303);
    check_dimension(h, 1, round(384 + hypot(240, 144) * .5));
    dialog_press(h, 304);
    inspector_page(h, L"Fence");
    inspector_check(h, 3, false);
    return IDOK;
}
static int gate_cancel(HWND h) {
    inspector_page(h, L"Gates");
    dialog_press(h, 304);
    dialog_press(h, 304);
    check_combo_value(h, 0, L"No gates");
    CHECK(!IsWindowEnabled(GetDlgItem(h, 301)) && !IsWindowEnabled(GetDlgItem(h, 304)));
    dialog_press(h, 303);
    check_dimension(h, 1, 120);
    return IDCANCEL;
}
static int gate_concurrent_change(HWND h) {
    inspector_page(h, L"Gates");
    inspector_change(h, 1, L"132 in");
    Json *fence = at(get(plan(), "fences"), 0);
    setnum(fence, "height", 66);
    return IDOK;
}
static int gate_overlap(HWND h) {
    inspector_page(h, L"Gates");
    inspector_change(h, 1, L"300 in");
    check_combo_value(h, 5, L"Check gate positions");
    return IDOK;
}
static int gate_retry(HWND h) {
    check_dimension(h, 1, 300);
    inspector_change(h, 1, L"132 in");
    check_combo_value(h, 5, L"2");
    return IDOK;
}
static int gate_no_space(HWND h) {
    inspector_page(h, L"Gates");
    CHECK(!IsWindowEnabled(GetDlgItem(h, 300)) && IsWindowEnabled(GetDlgItem(h, 303)));
    dialog_press(h, 303);
    check_dimension(h, 1, 6);
    check_dimension(h, 2, 12);
    CHECK(!IsWindowEnabled(GetDlgItem(h, 303)));
    return IDOK;
}
static void fence_commands(void) {
    command(NEW_PLAN);
    Json *pts = node(ARRAY);
    push(pts, point(v(0, 0)));
    push(pts, point(v(240, 0)));
    push(pts, point(v(240, 144)));
    Json *fence = site_create(plan(), SITE_FENCE, pts);
    setstr(fence, "style", "privacy");
    setnum(fence, "height", 72);
    setnum(fence, "postSpacing", 96);
    drop(pts);
    changed(true);
    select_one(fence);
    expect_inspector(L"Fence Specification", gate_changes);
    command(SPEC);
    check_ui_idle();
    Json *gates = get(fence, "gates");
    CHECK(count(gates) == 2 && num(at(gates, 0), "width") == 36 && num(at(gates, 0), "s") == 120);
    CHECK(num(at(gates, 1), "s") == 305 && num(fence, "height") == 57 && is(fence, "style", "chain-link"));
    CHECK(!flag(fence, "closed") && !get(fence, "_center") && !get(fence, "_gate"));
    uint64_t stamp = json_stamp(0, fence);
    int step = app.doc.current;
    expect_inspector(L"Fence Specification", gate_cancel);
    command(SPEC);
    CHECK(app.doc.current == step && stamp == json_stamp(0, fence));
    expect_inspector(L"Fence Specification", gate_concurrent_change);
    command(SPEC);
    CHECK(app.doc.current == step && num(fence, "height") == 66);
    CHECK(num(at(get(fence, "gates"), 0), "s") == 120);
    setnum(fence, "height", 57);
    CHECK(stamp == json_stamp(0, fence));
    expect_inspector(L"Fence Specification", gate_overlap);
    expect_prompt(L"HomeCraft", L"Keep each gate", IDOK);
    expect_inspector(L"Fence Specification", gate_retry);
    command(SPEC);
    CHECK(num(at(get(fence, "gates"), 0), "s") == 132);
    command(UNDO);
    fence = at(get(plan(), "fences"), 0);
    CHECK(stamp == json_stamp(0, fence));
    select_one(fence);
    Json *edit = node(OBJECT);
    setstr(edit, "style", "privacy");
    setnum(edit, "gate0_2", 32);
    setbool(edit, "gate2_0", true);
    CHECK(apply_selection_fields(edit));
    fence = at(get(plan(), "fences"), 0);
    gates = get(fence, "gates");
    CHECK(count(gates) == 3 && num(at(gates, 0), "width") == 32 && num(at(gates, 2), "s") == 51 &&
          num(fence, "height") == 57);
    drop(edit);
    edit = node(OBJECT);
    setnum(edit, "gate0_1", 300);
    CHECK(!apply_selection_fields(edit));
    drop(edit);
    pts = node(ARRAY);
    push(pts, point(v(5, 5)));
    push(pts, point(v(17, 5)));
    fence = site_create(plan(), SITE_FENCE, pts);
    drop(pts);
    changed(true);
    select_one(fence);
    expect_inspector(L"Fence Specification", gate_no_space);
    command(SPEC);
    CHECK(count(get(fence, "gates")) == 1);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
}
static int stair_cancel(HWND h) {
    inspector_page(h, L"Shape");
    inspector_choose(h, 0, L"Counterclockwise");
    inspector_check(h, 1, true);
    render_diagram(h);
    return IDCANCEL;
}
static int stair_l_shape(HWND h) {
    inspector_page(h, L"Shape");
    check_combo_value(h, 0, L"Clockwise");
    CHECK(IsDlgButtonChecked(h, 301) == BST_UNCHECKED);
    inspector_choose(h, 0, L"Counterclockwise");
    inspector_check(h, 1, true);
    inspector_check(h, 2, true);
    render_diagram(h);
    return IDOK;
}
static int stair_u_shape(HWND h) {
    inspector_page(h, L"Shape");
    check_combo_value(h, 0, L"Counterclockwise");
    inspector_change(h, 1, L"12 in");
    inspector_check(h, 2, true);
    render_diagram(h);
    return IDOK;
}
static int stair_u_settings(HWND h) {
    inspector_page(h, L"Shape");
    check_dimension(h, 1, 12);
    CHECK(IsDlgButtonChecked(h, 302) == BST_CHECKED);
    inspector_page(h, L"Size");
    inspector_choose(h, 2, L"Left");
    inspector_choose(h, 3, L"Glass");
    render_diagram(h);
    return IDOK;
}
static int stair_custom_defaults(HWND h) {
    inspector_page(h, L"Stairs");
    inspector_change(h, 0, L"44 in");
    inspector_change(h, 1, L"11 in");
    inspector_choose(h, 3, L"Center");
    inspector_choose(h, 5, L"Cable");
    inspector_page(h, L"Fit");
    inspector_change(h, 0, L"7 in");
    inspector_change(h, 2, L"9.5 in");
    return IDOK;
}
static int stair_defaults_shape(HWND h) {
    inspector_page(h, L"Shape");
    check_dimension(h, 1, 12);
    inspector_choose(h, 0, L"Clockwise");
    inspector_change(h, 1, L"6 in");
    inspector_check(h, 2, false);
    return IDOK;
}
static int stair_reset_defaults(HWND h) {
    inspector_page(h, L"Stairs");
    check_dimension(h, 0, 44);
    dialog_press(h, 306);
    dialog_press(h, 307);
    check_dimension(h, 0, 36);
    check_dimension(h, 1, 10.5);
    check_combo_value(h, 3, L"Closed");
    check_combo_value(h, 5, L"Balusters");
    inspector_page(h, L"Fit");
    check_dimension(h, 0, 6.75);
    check_dimension(h, 2, 10);
    return IDOK;
}
static int stair_cancel_defaults(HWND h) {
    stair_reset_defaults(h);
    return IDCANCEL;
}
static int stair_all_settings(HWND h) {
    inspector_page(h, L"Size");
    if (app.stair_kind == 7)
        inspector_change(h, 0, L"60 in");
    if (app.stair_kind == 6)
        inspector_choose(h, 1, L"Right");
    if (app.stair_kind == 4)
        inspector_choose(h, 0, L"Middle rail");
    render_diagram(h);
    return IDOK;
}
static void stair_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    panel(P_PROPERTIES);
    unset(app.prefs, "stairs.newShaped");
    int step = app.doc.current;
    expect_inspector(L"New Shaped Staircase", stair_cancel);
    command(STAIR_KIND + 1);
    CHECK(app.tool == SELECT_TOOL && !get(app.prefs, "stairs.newShaped"));
    V pos = v(40, 96), center = app.center;
    int w = app.width, h = app.height;
    double scale = app.zoom;
    expect_inspector(L"New Shaped Staircase", stair_l_shape);
    command(STAIR_KIND + 1);
    CHECK(app.tool == STAIR && app.stair_kind == 1);
    CHECK(app.width == w && app.height == h && dist(center, app.center) < .01 && app.zoom == scale);
    Json *o = stair_draft(pos, pos, true, false);
    CHECK(is(o, "type", "winder") && is(o, "turn", "left"));
    drop(o);
    command(STAIR_KIND + 2);
    expect_inspector(L"New Shaped Staircase", stair_u_shape);
    toolbar_defaults(test_family("family.stairs"), "stair-u");
    posted_command(NEW_SHAPED_STAIR);
    expect_inspector(L"New Staircase", stair_u_settings);
    command(NEW_STAIR_OPTIONS);
    CHECK(!app.stair_preset.width[2] && !app.stair_preset.tread);
    CHECK(app.doc.current == step);
    expect_inspector(L"Stair and Ramp Defaults", stair_custom_defaults);
    command(STAIR_DEFAULTS);
    CHECK(num(property(plan(), "settings.stairs"), "width") == 44);
    o = stair_draft(pos, pos, true, false);
    CHECK(is(o, "type", "u") && is(o, "turn", "left") && num(o, "gap") == 12 && flag(o, "splitLanding"));
    CHECK(num(o, "width") == 44 && num(o, "tread") == 11 && is(o, "stringers", "center"));
    CHECK(flag(o, "railLeft") && !flag(o, "railRight") && is(o, "railStyle", "glass"));
    drop(o);
    CHECK(rotate_stair_tool(false));
    command(RESET_STAIR_OPTIONS);
    o = stair_draft(pos, pos, true, false);
    CHECK(is(o, "railStyle", "cable") && flag(o, "railRight") && fabs(num(o, "rotation") - PI * .5) < 1e-6);
    drop(o);
    expect_inspector(L"Stair and Ramp Defaults", stair_cancel_defaults);
    expect_inspector(L"New Shaped Staircase", stair_defaults_shape);
    command(STAIR_DEFAULTS);
    CHECK(num(get(app.prefs, "stairs.newShaped"), "gap") == 12 &&
          num(property(plan(), "settings.stairs"), "width") == 44);
    expect_inspector(L"Stair and Ramp Defaults", stair_reset_defaults);
    expect_inspector(L"New Shaped Staircase", stair_defaults_shape);
    command(STAIR_DEFAULTS);
    CHECK(num(get(app.prefs, "stairs.newShaped"), "gap") == 6 && !get(settings(plan()), "stairs"));
    command(UNDO);
    CHECK(num(property(plan(), "settings.stairs"), "width") == 44);
    command(REDO);
    CHECK(!get(settings(plan()), "stairs"));
    for (int k = 0; k < 8; k++) {
        command(STAIR_KIND + k);
        expect_inspector(k == 6 ? L"New Ramp" : k == 7 ? L"New Landing" : L"New Staircase", stair_all_settings);
        command(NEW_STAIR_OPTIONS);
        o = stair_draft(pos, pos, true, false);
        if (k == 7)
            CHECK(num(o, "length") == 60 && num(o, "width") == 60);
        if (k == 6)
            CHECK(!flag(o, "railLeft") && flag(o, "railRight"));
        if (k == 4)
            CHECK(is(o, "railStyle", "middle"));
        drop(o);
    }
    command(RESET_STAIR_OPTIONS);
    app.stair_preset = (StairPreset){0};
    unset(app.prefs, "stairs.newShaped");
    command(SELECT_TOOL);
    panel_close(P_PROPERTIES);
    if (dirty(&app.doc))
        expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
}

static int add_header_size(HWND h) {
    inspector_change(h, 0, L"32 in");
    inspector_choose(h, 1, L"2x10");
    return IDOK;
}
static int duplicate_header_size(HWND h) {
    inspector_change(h, 0, L"36 in");
    return IDOK;
}
static HWND active_header_table;
static int wider_header_size(HWND h) {
    CHECK(IsWindow(active_header_table) && !GetWindowLongPtrW(active_header_table, DWLP_USER));
    HWND grid = GetDlgItem(active_header_table, 10);
    CHECK(ListView_GetItemCount(grid) == 5);
    /* Reenter the parent while the last row's inspector owns a draft. */
    SendMessageW(active_header_table, WM_COMMAND, 15, 0);
    CHECK(ListView_GetItemCount(grid) == 5 && IsWindow(h));
    CHECK(!GetDlgItem(h, 301));
    inspector_choose(h, 0, L"2x8");
    return IDOK;
}
static int header_rules(HWND h) {
    HWND list = GetDlgItem(h, 10);
    CHECK(ListView_GetItemCount(list) == 4 && grid_row(h, L"Header", L"2x6") == 0);
    CHECK(grid_row(h, L"Openings", L"1") == 0);
    LVITEMW previous = {.mask = LVIF_PARAM, .iItem = 0}, current = previous;
    CHECK(ListView_GetItem(list, &previous) && previous.lParam);
    dialog_press(h, 12);
    CHECK(ListView_GetItem(list, &current) && current.lParam != previous.lParam);
    CHECK(ListView_SetItem(list, &previous));
    SendMessageW(h, WM_COMMAND, 14, 0);
    CHECK(ListView_GetItemCount(list) == 5);
    CHECK(ListView_SetItem(list, &current));
    NMITEMACTIVATE stale = {.hdr = {list, 10, NM_DBLCLK}, .iItem = 0, .lParam = previous.lParam};
    SendMessageW(h, WM_NOTIFY, 10, (LPARAM)&stale);
    CHECK(IsWindow(h) && ListView_GetItemCount(list) == 5);
    CHECK(ListView_GetItemCount(list) == 5 && grid_row(h, L"Header", L"2x10") == 0);
    CHECK(grid_row(h, L"Openings", L"1") == 0);
    ListView_SetItemState(list, 4, LVIS_FOCUSED | LVIS_SELECTED, LVIS_FOCUSED | LVIS_SELECTED);
    CHECK(!IsWindowEnabled(GetDlgItem(h, 14)));
    active_header_table = h;
    child_click(list, 4, true);
    active_header_table = NULL;
    CHECK(grid_row(h, L"Opening width", L"Wider openings") == 4);
    return IDOK;
}
static int restore_headers(HWND h) {
    HWND list = GetDlgItem(h, 10);
    CHECK(ListView_GetItemCount(list) == 5);
    dialog_press(h, 14);
    CHECK(ListView_GetItemCount(list) == 4);
    dialog_press(h, 15);
    CHECK(grid_row(h, L"Header", L"2x12") == 3);
    return IDOK;
}
static int frame_at_level(HWND h) {
    inspector_page(h, L"Floor");
    check_combo_value(h, 0, L"2x10");
    check_dimension(h, 1, 20);
    inspector_change(h, 1, L"22 in");
    inspector_page(h, L"Ceiling");
    inspector_choose(h, 0, L"2x8");
    return IDOK;
}
static int build_framing_options(HWND h) {
    inspector_page(h, L"Build framing once");
    CHECK(!IsWindowEnabled(GetDlgItem(h, 301)) && !IsWindowEnabled(GetDlgItem(h, 303)));
    inspector_page(h, L"Floors and ceilings");
    inspector_choose(h, 1, L"2x10");
    inspector_change(h, 3, L"20 in");
    inspector_page(h, L"Automatic rebuild");
    dialog_press(h, 307);
    inspector_check(h, 0, false);
    inspector_page(h, L"Walls");
    dialog_press(h, 306);
    inspector_page(h, L"Build framing once");
    CHECK(IsWindowEnabled(GetDlgItem(h, 301)) && !IsWindowEnabled(GetDlgItem(h, 302)));
    return IDOK;
}
static int cancel_framing_options(HWND h) {
    build_framing_options(h);
    return IDCANCEL;
}
static int frame_once(HWND h) {
    inspector_page(h, L"Build framing once");
    inspector_check(h, 1, true);
    return IDOK;
}
static int back_to_auto(HWND h) {
    inspector_page(h, L"Automatic rebuild");
    inspector_check(h, 0, true);
    return IDOK;
}
static int update_framing_during_dialog(HWND h) {
    inspector_page(h, L"Floors and ceilings");
    inspector_change(h, 3, L"19 in");
    setnum(settings(plan()), "joistSpacing", 27);
    return IDOK;
}
static int update_floor_during_dialog(HWND h) {
    inspector_page(h, L"Floor");
    inspector_change(h, 1, L"21 in");
    setnum(ensure(floor_data(), "framing", OBJECT), "floorSpacing", 25);
    return IDOK;
}
static int reset_level_framing(HWND h) {
    inspector_page(h, L"Floor");
    check_dimension(h, 1, 22);
    inspector_page(h, L"Reset");
    inspector_check(h, 0, true);
    return IDOK;
}
static void frame_options_steps(bool apply) {
    expect_inspector(L"Build Framing", apply ? build_framing_options : cancel_framing_options);
    expect_inspector(L"Framing on This Floor", frame_at_level);
    expect_step((DialogStep){228, L"Header Sizes", NULL, header_rules});
    expect_inspector(L"Header Specification", duplicate_header_size);
    expect_prompt(L"Header Sizes", L"already", IDOK);
    expect_inspector(L"Header Specification", add_header_size);
    expect_inspector(L"Header Specification", wider_header_size);
    command(FRAMING_DEFAULTS);
    check_ui_idle();
}
static void framing_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    room_box(12, 12, 240, 180);
    Json *p = plan(), *walls = get(p, "walls"), *w = at(walls, 0), *o = create(p, "openings", NULL);
    setstr(o, "kind", "window");
    setstr(o, "wallId", id(w));
    setnum(o, "offset", 72);
    setnum(o, "width", 30);
    setnum(o, "height", 48);
    setnum(o, "sill", 32);
    changed(true);
    uint64_t stamp = json_stamp(0, p);
    int step = app.doc.current;
    frame_options_steps(false);
    CHECK(stamp == json_stamp(0, p) && step == app.doc.current);
    frame_options_steps(true);
    CHECK(app.doc.current == step + 1 && !frame_auto(p, FRAME_WALL));
    Json *cfg = get(floor_data(), "framing"), *s = settings(p);
    CHECK(num(cfg, "floorSpacing") == 22 && !get(cfg, "floorSize") && is(cfg, "ceilingSize", "2x8"));
    CHECK(is(s, "joistSize", "2x10") && !get(s, "_floor") && !get(s, "_once"));
    CHECK(count(get(s, "headerTable")) == 5 && SAME(header_stock(p, 30)->size, "2x10") &&
          SAME(header_stock(p, 36)->size, "2x6") && SAME(header_stock(p, 144)->size, "2x8"));
    Json *members = get(p, "framingMembers");
    int n = count(members), headers = 0;
    EACH (members, i)
        if (is(at(members, i), "role", "header")) {
            CHECK(is(at(members, i), "size", "2x10"));
            headers++;
        }
    CHECK(headers == 2 && n > 20);
    command(UNDO);
    CHECK(frame_auto(plan(), FRAME_WALL) && !count(get(plan(), "framingMembers")));
    command(REDO);
    p = plan();
    walls = get(p, "walls");
    w = at(walls, 0);
    expect_step((DialogStep){228, L"Header Sizes", NULL, restore_headers});
    command(FRAME_HEADERS);
    CHECK(SAME(header_stock(p, 30)->size, "2x6") && SAME(header_stock(p, 144)->size, "2x12"));
    select_one(w);
    CHECK(toggle_selection(at(walls, 1)));
    command(FRAME_SELECTED);
    members = get(p, "framingMembers");
    headers = 0;
    EACH (members, i)
        if (is(at(members, i), "role", "header")) {
            CHECK(is(at(members, i), "size", "2x6"));
            headers++;
        }
    CHECK(headers == 2);
    select_one(at(members, 0));
    command(FRAME_PARENT);
    CHECK(count(get(p, "framingMembers")) > 20);
    select_one(w);
    command(FRAME_KEEP);
    CHECK(frame_retained(p, FRAME_WALL, w));
    expect_inspector(L"Build Framing", frame_once);
    if (!visible(p, "framing", false))
        expect_prompt(L"Build Framing", L"framing layers", IDYES);
    command(FRAMING_DEFAULTS);
    CHECK(visible(p, "framing", false));
    expect_inspector(L"Build Framing", back_to_auto);
    command(FRAMING_DEFAULTS);
    CHECK(frame_auto(p, FRAME_WALL) && count(get(p, "framingMembers")) > 0 &&
          count(get(p, "framingMembers")) < n);
    select_one(w);
    command(FRAME_KEEP);
    CHECK(!frame_retained(p, FRAME_WALL, w) && !count(get(p, "framingMembers")));
    select_one(room_reference(0));
    command(FRAME_KEEP);
    CHECK(frame_retained(p, FRAME_FLOOR, floor_data()) && frame_retained(p, FRAME_CEILING, floor_data()));
    select_one(room_reference(0));
    command(FRAME_KEEP);
    CHECK(!frame_retained(p, FRAME_FLOOR, floor_data()) && !frame_retained(p, FRAME_CEILING, floor_data()));
    expect_inspector(L"Framing on This Floor", reset_level_framing);
    command(FRAME_LEVEL);
    CHECK(!get(floor_data(), "framing"));
    step = app.doc.current;
    expect_inspector(L"Build Framing", update_framing_during_dialog);
    command(FRAMING_DEFAULTS);
    check_ui_idle();
    CHECK(app.doc.current == step && num(settings(plan()), "joistSpacing") == 27);
    expect_inspector(L"Framing on This Floor", update_floor_during_dialog);
    command(FRAME_LEVEL);
    check_ui_idle();
    CHECK(app.doc.current == step && num(get(floor_data(), "framing"), "floorSpacing") == 25);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
}

static int pipe_setup(HWND h) {
    check_combo_value(h, 0, L"4 supply, 4 drain, 1 gas");
    CHECK(IsWindowEnabled(GetDlgItem(h, 302)) && !IsWindowEnabled(GetDlgItem(h, 308)));
    CHECK(ComboBox_GetCount(GetDlgItem(h, 305)) == 5);
    render_diagram(h);
    inspector_check(h, 3, false);
    CHECK(!IsWindowEnabled(GetDlgItem(h, 304)) && !IsWindowEnabled(GetDlgItem(h, 305)));
    inspector_check(h, 3, true);
    inspector_check(h, 4, false);
    combo_select(h, 305, 3);
    inspector_choose(h, 7, L"Ceiling");
    render_diagram(h);
    return IDOK;
}
static int cancel_pipes(HWND h) {
    pipe_setup(h);
    return IDCANCEL;
}
static int add_pipes(HWND h) {
    CHECK(ComboBox_GetCurSel(GetDlgItem(h, 305)) == 3 && !IsDlgButtonChecked(h, 304));
    check_combo_value(h, 7, L"Ceiling");
    CHECK(IsWindowEnabled(GetDlgItem(h, 308)));
    inspector_check(h, 2, false);
    inspector_check(h, 6, false);
    CHECK(!IsWindowEnabled(GetDlgItem(h, 307)));
    inspector_check(h, 8, false);
    render_diagram(h);
    return IDOK;
}
static int replace_pipes(HWND h) {
    CHECK(!IsDlgButtonChecked(h, 308));
    inspector_check(h, 8, true);
    inspector_check(h, 4, true);
    render_diagram(h);
    return IDOK;
}
static int ducts_setup(HWND h) {
    check_combo_value(h, 0, L"2 supply, 1 return");
    check_combo_value(h, 4, L"Automatic");
    render_diagram(h);
    inspector_check(h, 3, false);
    inspector_choose(h, 4, L"Floor joists");
    render_diagram(h);
    return IDOK;
}
static int cancel_nested_ducts(HWND h) {
    ducts_setup(h);
    return IDCANCEL;
}
static int stale_pipe_preview(HWND h) {
    render_diagram(h);
    connect_dialog(true);
    render_diagram(h);
    // Simulate replacing the document while the inspector is still open.
    // Its pending OK must not install runs in the next document.
    app.doc.instance++;
    return IDOK;
}
static void routing_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    expect_prompt(L"Connect Fixtures", L"No fixtures", IDOK);
    command(PIPE_CONNECT);
    expect_prompt(L"Connect Registers", L"No registers", IDOK);
    command(DUCT_CONNECT);
    CHECK(!dirty(&app.doc));
    Json *p = plan(), *l = floor_data(), *items = get(app.lib.data, "items");
    room_box(0, 0, 300, 240);
    new_item(p, l, get(items, "mep-floor-register"), v(205, 30), 0);
    new_item(p, l, get(items, "mep-ceiling-register"), v(240, 210), 0);
    new_item(p, l, get(items, "mep-return-grille-wall"), v(165, 5), 0);
    changed(true);
    int step = app.doc.current;
    expect_inspector(L"Connect Registers", ducts_setup);
    expect_prompt(L"HomeCraft", L"a furnace or air handler", IDOK);
    command(DUCT_CONNECT);
    CHECK(app.doc.current == step);
    new_item(p, l, get(items, "mep-air-handler"), v(60, 110), 0);
    new_item(p, l, get(items, "mep-water-heater-40"), v(34, 30), 0);
    new_item(p, l, get(items, "cab-sink-base"), v(180, 20), 0);
    Json *vanity = new_item(p, l, get(items, "cab-vanity-double"), v(230, 195), PI);
    new_item(p, l, get(items, "fx-toilet-elongated"), v(280, 125), -PI / 2);
    Json *pts = node(ARRAY);
    push(pts, point(v(60, 64)));
    push(pts, point(v(123, 64)));
    Json *manual = new_run(p, id(l), "hot", pts, false);
    drop(pts);
    changed(true);
    Json *runs = get(p, "mepRuns");
    CHECK(count(runs) == 1 && manual == at(runs, 0));
    uint64_t stamp = json_stamp(0, p);
    step = app.doc.current;
    unsigned previous_instance = app.doc.instance;
    expect_inspector(L"Connect Fixtures", stale_pipe_preview);
    expect_inspector(L"Connect Registers", cancel_nested_ducts);
    command(PIPE_CONNECT);
    CHECK(app.doc.instance == previous_instance + 1);
    app.doc.instance = previous_instance;
    CHECK(stamp == json_stamp(0, p) && step == app.doc.current);
    CHECK(count(runs) == 1 && at(runs, 0) == manual);
    expect_inspector(L"Connect Fixtures", cancel_pipes);
    command(PIPE_CONNECT);
    CHECK(stamp == json_stamp(0, p) && step == app.doc.current);
    expect_inspector(L"Connect Fixtures", pipe_setup);
    command(PIPE_CONNECT);
    Json *state = get(get(p, "mepAuto"), id(l)), *opts = property(state, "plumbing.opts");
    char stack[256];
    snprintf(stack, sizeof stack, "%s#2", id(vanity));
    CHECK(is(opts, "stack", stack) && is(opts, "route", "ceiling") && !flag(opts, "vents"));
    CHECK(!get(opts, "_devices") && !get(opts, "_equipment"));
    int pipes = count(runs);
    CHECK(pipes > 10);
    EACH (runs, i)
        CHECK(!is(at(runs, i), "kind", "vent"));
    expect_inspector(L"Connect Registers", ducts_setup);
    command(DUCT_CONNECT);
    CHECK(count(runs) > pipes);
    Json *duct = at(runs, pipes);
    CHECK(is(duct, "kind", "supply-duct") && is(duct, "elevation", "joists"));
    int ducts = count(runs) - pipes;
    Json *first = at(runs, 1);
    char material[256], old_id[128];
    snprintf(old_id, sizeof old_id, "%s", id(first));
    snprintf(material, sizeof material, "%s:test", old_id);
    setstr(ensure(p, "materials", OBJECT), material, "wood-cedar");
    set_object_layer(p, first, "walls");
    expect_inspector(L"Connect Fixtures", add_pipes);
    command(PIPE_CONNECT);
    CHECK(count(runs) > pipes + ducts && find_id(runs, old_id) == first && get(get(p, "materials"), material));
    expect_inspector(L"Connect Fixtures", replace_pipes);
    command(PIPE_CONNECT);
    CHECK(!find_id(runs, old_id) && !get(get(p, "materials"), material));
    CHECK(at(runs, 0) == manual && at(runs, 1) == duct && count(runs) > ducts + 5);
    bool vent = false;
    for (int i = ducts + 1; i < count(runs); i++) {
        Json *run = at(runs, i);
        CHECK(is(run, "kind", "vent") || is(run, "kind", "drain"));
        if (is(run, "kind", "vent"))
            vent = true;
    }
    CHECK(vent);
    set_object_layer(p, duct, "walls");
    int before = count(runs);
    command(MEP_REMOVE);
    CHECK(count(runs) == 1 && at(runs, 0) == manual && !get(p, "mepAuto"));
    CHECK(!count(get(p, "objectLayers")));
    command(UNDO);
    CHECK(count(get(plan(), "mepRuns")) == before);
    command(REDO);
    CHECK(count(get(plan(), "mepRuns")) == 1);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
}
static int edit_track_source(HWND h) {
    inspector_page(h, L"Source");
    check_combo_value(h, 2, L"Point Light");
    check_combo_value(h, 3, L"800 lm (60 W eq.)");
    CHECK(!IsWindowEnabled(GetDlgItem(h, 307)) && !IsWindowEnabled(GetDlgItem(h, 507)));
    inspector_page(h, L"Position and aim");
    CHECK(!IsWindowEnabled(GetDlgItem(h, 303)) && !IsWindowEnabled(GetDlgItem(h, 306)));
    inspector_page(h, L"Source");
    inspector_change(h, 0, L"Artwork");
    inspector_choose(h, 2, L"Spot Light");
    inspector_choose(h, 3, L"1100 lm (75 W eq.)");
    check_combo_value(h, 4, L"1100");
    inspector_change(h, 4, L"933");
    check_combo_value(h, 3, L"Other");
    inspector_choose(h, 5, L"4000 K (cool white)");
    check_combo_value(h, 6, L"4000");
    inspector_change(h, 6, L"3000");
    check_combo_value(h, 5, L"3000 K (soft white)");
    inspector_choose(h, 5, L"Custom Color");
    CHECK(IsWindowEnabled(GetDlgItem(h, 307)) && IsWindowEnabled(GetDlgItem(h, 507)) &&
          !IsWindowEnabled(GetDlgItem(h, 306)));
    inspector_change(h, 7, L"#338877");
    inspector_check(h, 8, true);
    inspector_page(h, L"Position and aim");
    CHECK(IsWindowEnabled(GetDlgItem(h, 303)) && IsWindowEnabled(GetDlgItem(h, 306)));
    check_dimension(h, 0, 2);
    inspector_change(h, 1, L"5 in");
    inspector_change(h, 2, L"-3 in");
    inspector_change(h, 3, L"-45");
    inspector_change(h, 4, L"-30");
    inspector_change(h, 5, L"52");
    inspector_change(h, 6, L"40");
    inspector_check(h, 7, true);
    return IDOK;
}
static int lamp_sources(HWND h) {
    HWND list = GetDlgItem(h, 10);
    CHECK(ListView_GetItemCount(list) == 1 && !IsWindowEnabled(GetDlgItem(h, 15)));
    dialog_press(h, 14);
    CHECK(ListView_GetItemCount(list) == 2 && IsWindowEnabled(GetDlgItem(h, 15)));
    grid_click(h, 1, L"On");
    return IDOK;
}
static int track_sources(HWND h) {
    HWND list = GetDlgItem(h, 10);
    CHECK(ListView_GetItemCount(list) == 3);
    LVITEMW first = {.mask = LVIF_PARAM, .iItem = 0};
    CHECK(ListView_GetItem(list, &first) && first.lParam);
    LPARAM initial = first.lParam;
    dialog_press(h, 12);
    CHECK(ListView_GetItemCount(list) == 4);
    CHECK(ListView_GetItem(list, &first) && first.lParam != initial);
    LPARAM current = first.lParam;
    first.lParam = initial;
    CHECK(ListView_SetItem(list, &first));
    grid_click(h, 0, L"On");
    first.lParam = current;
    CHECK(ListView_SetItem(list, &first));
    NMITEMACTIVATE stale = {.hdr = {GetDlgItem(h, 12), 10, NM_CLICK}, .iItem = 0, .iSubItem = 4};
    SendMessageW(h, WM_NOTIFY, 10, (LPARAM)&stale);
    CHECK(grid_row(h, L"On", L"Yes") == 0);
    child_click(list, 3, true);
    CHECK(grid_row(h, L"Name", L"Artwork") == 3);
    dialog_press(h, 14);
    CHECK(grid_row(h, L"Name", L"Artwork copy") == 4);
    grid_click(h, 4, L"On");
    grid_click(h, 4, L"Shadows");
    grid_click(h, 4, L"Position");
    grid_click(h, 2, L"Name");
    dialog_press(h, 15);
    CHECK(ListView_GetItemCount(list) == 4);
    return IDOK;
}
static int restore_sources(HWND h) {
    dialog_press(h, 16);
    CHECK(ListView_GetItemCount(GetDlgItem(h, 10)) == 3 && !IsWindowEnabled(GetDlgItem(h, 16)));
    return IDOK;
}
static int cancel_sources(HWND h) {
    dialog_press(h, 12);
    dialog_press(h, 14);
    return IDCANCEL;
}
static int edit_track_data(HWND h) {
    inspector_page(h, L"Light Data");
    check_combo_value(h, 2, L"1500");
    check_combo_value(h, 6, L"Evening");
    inspector_change(h, 1, L"55");
    dialog_press(h, 304);
    check_combo_value(h, 2, L"2866");
    check_combo_value(h, 5, L"1063 lm (3 of 4 sources enabled)");
    return IDOK;
}
static int cancel_track_data(HWND h) {
    edit_track_data(h);
    return IDCANCEL;
}
static int light_children(HWND h) {
    inspector_page(h, L"Light Data");
    dialog_press(h, 304);
    return IDOK;
}
static int cancel_lamp(HWND h) {
    inspector_page(h, L"Light Data");
    dialog_press(h, 304);
    inspector_check(h, 0, false);
    return IDCANCEL;
}
static void light_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    Json *p = plan(), *items = get(app.lib.data, "items");
    Json *o = new_item(p, floor_data(), get(items, "el-light-track"), v(100, 95), 0);
    Json *lamp = new_item(p, floor_data(), get(items, "furn-floor-lamp"), v(150, 90), 0);
    CHECK(o && lamp && create_light_set(p, "Evening", NULL, false));
    changed(true);
    select_one(o);
    int before = app.doc.current;
    uint64_t stamp = json_stamp(0, p);
    for (int j = 0; j < 2; j++) {
        expect_inspector(L"Electrical Specification", j ? edit_track_data : cancel_track_data);
        expect_step((DialogStep){229, L"Light Sources", NULL, track_sources});
        expect_inspector(L"Light Source", edit_track_source);
        command(SPEC);
        check_ui_idle();
        if (!j)
            CHECK(app.doc.current == before && stamp == json_stamp(0, p));
    }
    Json *sources = property(o, "props.lightSources"), *a = at(sources, 2), *b = at(sources, 3);
    double power = 0;
    CHECK(count(sources) == 4 && light_state(p, o, &power) && fabs(power - .55) < 1e-6);
    CHECK(!get(get(o, "props"), "brightness") && !get(o, "_fixtureSources") && !get(o, "_fixturePercent"));
    CHECK(num(a, "lumens") == 933 && is(a, "name", "Artwork") && is(a, "type", "spot") &&
          is(a, "color", "#338877"));
    CHECK(get(a, "kelvin")->kind == NIL && num(a, "x") == 5 && num(a, "y") == -3);
    CHECK(num(a, "direction") == 330 && num(a, "tilt") == -45 && num(a, "cutoff") == 52 &&
          fabs(num(a, "dropoff") - .4) < 1e-6);
    CHECK(!get(a, "_bulb") && !get(a, "_temperature") && !get(a, "_drop"));
    CHECK(flag(a, "on") && flag(a, "showPosition") && flag(a, "shadows"));
    CHECK(!flag(b, "on") && !flag(b, "showPosition") && !flag(b, "shadows"));
    CHECK(num(b, "lumens") == 933 && is(b, "name", "Artwork copy") && num(at(sources, 0), "lumens") == 500);
    CHECK(app.doc.current == before + 1);
    command(UNDO);
    o = at(get(plan(), "objects"), 0);
    CHECK(fixture_lumens(o) == 1500 && light_state(plan(), o, &power) && power == 1);
    command(REDO);
    p = plan();
    o = at(get(p, "objects"), 0);
    lamp = at(get(p, "objects"), 1);
    select_one(o);
    CHECK(fixture_lumens(o) == 2866);
    expect_inspector(L"Electrical Specification", light_children);
    expect_step((DialogStep){229, L"Light Sources", NULL, restore_sources});
    command(SPEC);
    CHECK(!property(o, "props.lightSources") && fixture_lumens(o) == 1500);
    select_one(lamp);
    stamp = json_stamp(0, p);
    expect_inspector(NULL, cancel_lamp);
    expect_step((DialogStep){229, L"Light Sources", NULL, cancel_sources});
    command(SPEC);
    CHECK(stamp == json_stamp(0, p));
    expect_inspector(NULL, light_children);
    expect_step((DialogStep){229, L"Light Sources", NULL, lamp_sources});
    command(SPEC);
    CHECK(count(property(lamp, "props.lightSources")) == 2 && !get(lamp, "_fixtureSources"));
    CHECK(!flag(at(property(lamp, "props.lightSources"), 1), "on"));
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static HWND active_device_table;
static int choose_track(HWND h) {
    CHECK(!child_shown(GetDlgItem(h, 12)));
    HWND parent = active_device_table, parent_grid = GetDlgItem(parent, 10);
    int row = ListView_GetNextItem(parent_grid, -1, LVNI_SELECTED);
    LVITEMW before = {.mask = LVIF_PARAM, .iItem = row}, after = before;
    CHECK(row >= 0 && ListView_GetItem(parent_grid, &before));
    // A second command must not reset the parent while the picker is open.
    SendMessageW(parent, WM_COMMAND, 14, (LPARAM)GetDlgItem(parent, 14));
    CHECK(ListView_GetItem(parent_grid, &after) && after.lParam == before.lParam);
    HWND grid = GetDlgItem(h, 10);
    LVITEMW old = {.mask = LVIF_PARAM, .iItem = 0}, current = old;
    CHECK(ListView_GetItem(grid, &old));
    CHECK(SetDlgItemTextW(h, 11, L"not a lighting device qqq"));
    CHECK(!IsWindowEnabled(GetDlgItem(h, IDOK)) && !ListView_GetItemCount(GetDlgItem(h, 10)));
    CHECK(SetDlgItemTextW(h, 11, L"Track Light (3 heads)"));
    CHECK(IsWindowEnabled(GetDlgItem(h, IDOK)) &&
          grid_row(h, L"Library object", L"Track Light (3 heads)") == 0);
    CHECK(ListView_GetItem(grid, &current) && current.lParam != old.lParam);
    CHECK(ListView_SetItem(grid, &old));
    NMLISTVIEW changed = {.hdr = {grid, 10, LVN_ITEMCHANGED}, .iItem = 0, .uNewState = LVIS_SELECTED};
    SendMessageW(h, WM_NOTIFY, 10, (LPARAM)&changed);
    CHECK(!IsWindowEnabled(GetDlgItem(h, IDOK)));
    CHECK(ListView_SetItem(grid, &current));
    SendMessageW(h, WM_NOTIFY, 10, (LPARAM)&changed);
    CHECK(IsWindowEnabled(GetDlgItem(h, IDOK)));
    paint_control(h, 15);
    return IDOK;
}
static int track_defaults(HWND h) {
    inspector_page(h, L"Default device");
    check_combo_value(h, 2, L"1500");
    inspector_choose(h, 1, L"1600 lm (100 W eq.)");
    check_combo_value(h, 2, L"1600");
    inspector_change(h, 2, L"1240");
    check_combo_value(h, 1, L"Other");
    inspector_choose(h, 3, L"5000 K (daylight)");
    check_combo_value(h, 4, L"5000");
    inspector_change(h, 5, L"75");
    return IDOK;
}
static int switch_defaults(HWND h) {
    inspector_page(h, L"Default device");
    inspector_check(h, 1, false);
    return IDOK;
}
static int device_table(HWND h) {
    HWND grid = GetDlgItem(h, 10);
    CHECK(ListView_GetItemCount(grid) == 12 && !IsWindowEnabled(GetDlgItem(h, 13)));
    int row = grid_row(h, L"Tool", L"Ceiling Light");
    grid_click(h, row, L"Tool");
    dialog_press(h, 14);
    CHECK(grid_row(h, L"Library object", L"Flush Mount Light") == row);
    active_device_table = h;
    child_click(grid, row, true);
    active_device_table = NULL;
    CHECK(grid_row(h, L"Library object", L"Track Light (3 heads)") == row);
    paint_control(h, 15);
    dialog_press(h, 13);
    grid_click(h, grid_row(h, L"Tool", L"Switch"), L"Tool");
    dialog_press(h, 13);
    return IDOK;
}
static int edit_devices(HWND h) {
    inspector_page(h, L"Electrical");
    dialog_press(h, 308);
    inspector_page(h, L"Light fixtures");
    check_combo_value(h, 0, L"Track Light (3 heads)");
    return IDOK;
}
static int cancel_devices(HWND h) {
    edit_devices(h);
    return IDCANCEL;
}
static int make_track_default(HWND h) {
    inspector_page(h, L"Light Data");
    inspector_change(h, 1, L"63");
    inspector_change(h, 2, L"1025");
    inspector_change(h, 3, L"3400");
    inspector_page(h, L"Connection");
    inspector_check(h, 4, true);
    return IDOK;
}
static int reset_all_devices(HWND h) {
    inspector_page(h, L"Light fixtures");
    inspector_check(h, 5, true);
    return IDOK;
}
static HWND active_plan_defaults;
static int close_plan_defaults(HWND h) {
    CHECK(h != active_plan_defaults && DestroyWindow(active_plan_defaults));
    return IDOK;
}
static int interrupted_plan_defaults(HWND h) {
    inspector_page(h, L"Electrical");
    active_plan_defaults = h;
    dialog_press(h, 308);
    CHECK(!IsWindow(h));
    active_plan_defaults = NULL;
    return IDCANCEL;
}
static int supersede_plan_defaults(HWND h) {
    inspector_page(h, L"Plan");
    inspector_change(h, 6, L"10 ft");
    setnum(settings(plan()), "ceilingHeight", 117.25);
    return IDOK;
}
static void device_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    room_box(0, 0, 260, 200);
    changed(true);
    Json *p = plan(), *cfg = property(p, "settings.electrical");
    uint64_t stamp = json_stamp(0, p);
    int step = app.doc.current;
    Json *prior_height = copy(get(settings(p), "ceilingHeight"));
    expect_inspector(L"Default Settings", supersede_plan_defaults);
    command(ELECTRICAL_DEFAULTS);
    CHECK(num(settings(p), "ceilingHeight") == 117.25 && app.doc.current == step);
    if (prior_height)
        put(settings(p), "ceilingHeight", prior_height);
    else
        unset(settings(p), "ceilingHeight");
    CHECK(json_stamp(0, p) == stamp);
    expect_inspector(L"Default Settings", interrupted_plan_defaults);
    expect_step((DialogStep){230, L"Default Library Objects", NULL, close_plan_defaults});
    command(ELECTRICAL_DEFAULTS);
    check_ui_idle();
    CHECK(app.doc.current == step && json_stamp(0, p) == stamp);
    for (int j = 0; j < 2; j++) {
        expect_inspector(L"Default Settings", j ? edit_devices : cancel_devices);
        expect_step((DialogStep){230, L"Default Library Objects", NULL, device_table});
        expect_step((DialogStep){230, L"Choose a Library Object", NULL, choose_track});
        expect_inspector(L"Electrical Device Defaults", track_defaults);
        expect_inspector(L"Electrical Device Defaults", switch_defaults);
        command(ELECTRICAL_DEFAULTS);
        check_ui_idle();
        if (!j)
            CHECK(step == app.doc.current && stamp == json_stamp(0, p));
    }
    CHECK(step + 1 == app.doc.current && is(get(cfg, "library"), "lightCeiling", "el-light-track"));
    CHECK(!option(property(cfg, "libraryProps.switch"), "autoType", true));
    Json *o = device_at(p, floor_data(), &app.faces, v(90, 90), EL_LIGHT, NULL, false);
    CHECK(o && is(o, "catalogId", "el-light-track") && fixture_lumens(o) == 1240);
    Json *props = get(o, "props");
    CHECK(num(props, "kelvin") == 5000 && num(props, "brightness") == 75);
    changed(true);
    select_one(o);
    expect_inspector(L"Electrical Specification", make_track_default);
    command(SPEC);
    Json *next = device_at(p, floor_data(), &app.faces, v(155, 140), EL_LIGHT, NULL, true);
    CHECK(next && is(next, "catalogId", "el-light-track") && fixture_lumens(next) == 1025);
    CHECK(num(get(next, "props"), "kelvin") == 3400 && num(get(next, "props"), "brightness") == 63);
    drop(next);
    expect_inspector(L"Default Settings", reset_all_devices);
    command(ELECTRICAL_DEFAULTS);
    CHECK(is(get(cfg, "library"), "lightCeiling", "el-light-flush") && !count(get(cfg, "libraryProps")));
    CHECK(fixture_lumens(o) == 1025 && !get(settings(p), "_devices") && !get(settings(p), "_resetElectrical"));
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static int preset_fence(HWND h) {
    inspector_page(h, L"New fences");
    check_combo_value(h, 0, L"Picket");
    check_dimension(h, 1, 77);
    inspector_choose(h, 0, L"Privacy board");
    check_dimension(h, 1, 72);
    inspector_choose(h, 0, L"Picket");
    check_dimension(h, 1, 42);
    inspector_change(h, 1, L"40 in");
    return IDOK;
}
static int newer_fence_height(HWND h) {
    inspector_page(h, L"New fences");
    inspector_change(h, 1, L"65 in");
    app.site_preset.height = 77;
    return IDOK;
}
static int preset_path(HWND h) {
    inspector_page(h, L"New paving");
    check_dimension(h, 0, 36);
    check_combo_value(h, 1, L"Gravel");
    inspector_change(h, 0, L"60 in");
    inspector_choose(h, 1, L"Brick pavers");
    return IDOK;
}
static int cancel_new_path(HWND h) {
    preset_path(h);
    return IDCANCEL;
}
static void site_tool_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    panel(P_PROPERTIES);
    int step = app.doc.current;
    Json *p = plan(), *cfg = property(p, "settings.site");
    uint64_t stamp = json_stamp(0, cfg);
    command(SITE_FENCE);
    choose_property("prop:style", L"Picket");
    type_property("prop:height", L"70 in");
    expect_inspector(L"New Fence Settings", newer_fence_height);
    command(NEW_SITE_OPTIONS);
    CHECK(app.site_preset.height == 77 && SAME(app.site_preset.style, "picket"));
    expect_inspector(L"New Fence Settings", preset_fence);
    command(NEW_SITE_OPTIONS);
    CHECK(app.site_preset.height == 40 && SAME(app.site_preset.style, "picket"));
    command(SITE_BED);
    choose_property("prop:material", L"Soil");
    command(SITE_BED_KIDNEY);
    CHECK(ComboBox_FindStringExact(edit_property("prop:material", true), -1, L"Soil") >= 0);
    command(SITE_PATH);
    choose_property("prop:material", L"Gravel");
    expect_inspector(L"New Paving Settings", cancel_new_path);
    command(NEW_SITE_OPTIONS);
    CHECK(stamp == json_stamp(0, cfg) && step == app.doc.current && !dirty(&app.doc));
    expect_inspector(L"New Paving Settings", preset_path);
    command(NEW_SITE_OPTIONS);
    CHECK(num(property(p, "settings.site"), "pathWidth") == 60 && step + 1 == app.doc.current);
    command(UNDO);
    CHECK(!dirty(&app.doc));
    command(SITE_PATH);
    type_property("prop:width", L"44 in");
    command(DRIVE);
    choose_property("prop:material", L"Asphalt");
    command(SITE_WALK_CURVE);
    type_property("prop:width", L"53 in");
    p = plan();
    cfg = property(p, "settings.site");
    CHECK(num(cfg, "pathWidth") == 44 && is(cfg, "drivewayMaterial", "asphalt") &&
          num(cfg, "sidewalkWidth") == 53);
    CHECK(!get(cfg, "pathMaterial") && !get(cfg, "garden-bed"));
    Json *line = node(ARRAY);
    push(line, point(v(18, 13)));
    push(line, point(v(135, 12)));
    Json *shape = site_shape(SITE_BED_KIDNEY, v(5, 8), v(88, 120));
    Json *bed = site_create(p, SITE_BED_KIDNEY, shape), *fence = site_create(p, SITE_FENCE, line);
    Json *path = site_create(p, SITE_PATH, line), *drive = site_create(p, DRIVE, line),
         *walk = site_create(p, SITE_WALK_CURVE, line);
    CHECK(is(bed, "material", "dirt") && is(fence, "style", "picket") && num(fence, "height") == 40);
    CHECK(is(path, "material", "pavers-brick") && num(path, "width") == 44);
    CHECK(is(drive, "material", "asphalt") && num(walk, "width") == 53 && flag(walk, "spline"));
    changed(true);
    int done = app.doc.current;
    const int tools[] = {SITE_FENCE, SITE_BED_ROUND, SITE_PATH};
    for (int j = 0; j < COUNT(tools); j++) {
        command(tools[j]);
        command(RESET_SITE_OPTIONS);
    }
    CHECK(!*app.site_preset.style && !app.site_preset.height && done == app.doc.current);
    CHECK(is(site_create(p, SITE_FENCE, line), "style", "privacy"));
    CHECK(is(site_create(p, SITE_BED_ROUND, shape), "material", "mulch"));
    CHECK(is(site_create(p, SITE_PATH, line), "material", "flagstone"));
    drop(shape);
    drop(line);
    changed(true);
    panel_close(P_PROPERTIES);
    command(SELECT_TOOL);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static int repainted_drive(HWND h) {
    inspector_page(h, L"General");
    inspector_choose(h, 4, L"Brick pavers");
    Json *drive = at(get(plan(), "paved"), 0);
    char key[256];
    snprintf(key, sizeof key, "%s:surface", id(drive));
    setstr(get(plan(), "materials"), key, "concrete");
    inspector_page(h, L"Measurements");
    check_dimension(h, 1, 120);
    return IDOK;
}
static int featured_path(HWND h) {
    inspector_page(h, L"General");
    check_combo_value(h, 0, L"Driveway");
    check_combo_value(h, 4, L"Asphalt");
    CHECK(!IsWindowEnabled(GetDlgItem(h, 308)));
    inspector_choose(h, 0, L"Garden Path");
    CHECK(!IsWindowEnabled(GetDlgItem(h, 307)));
    inspector_choose(h, 0, L"Sidewalk");
    inspector_check(h, 7, true);
    CHECK(IsWindowEnabled(GetDlgItem(h, 308)));
    inspector_change(h, 2, L"60 in");
    inspector_change(h, 8, L"4 in");
    inspector_choose(h, 4, L"Brick pavers");
    inspector_change(h, 6, L"Front walk");
    inspector_page(h, L"Measurements");
    check_combo_value(h, 0, L"50 sq ft");
    check_dimension(h, 1, 120);
    check_combo_value(h, 2, L"Level across its width");
    return IDOK;
}
static int convert_bed(HWND h) {
    inspector_page(h, L"General");
    check_combo_value(h, 0, L"Garden Bed");
    check_dimension(h, 1, 3);
    inspector_choose(h, 0, L"Pond");
    check_dimension(h, 1, 12);
    inspector_change(h, 1, L"36 in");
    inspector_choose(h, 3, L"Water");
    inspector_page(h, L"Measurements");
    check_combo_value(h, 0, L"100 sq ft");
    check_combo_value(h, 1, L"Depth below water");
    return IDOK;
}
static int convert_wall(HWND h) {
    inspector_page(h, L"General");
    inspector_choose(h, 0, L"Curb");
    check_dimension(h, 1, 6);
    inspector_change(h, 1, L"8 in");
    inspector_check(h, 4, true);
    inspector_page(h, L"Measurements");
    check_combo_value(h, 1, L"Height above terrain");
    return IDOK;
}
static void paving_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    Json *p = plan(), *line = node(ARRAY);
    push(line, point(v(24, 24)));
    push(line, point(v(144, 24)));
    Json *drive = site_create(p, DRIVE, line);
    char key[256];
    snprintf(key, sizeof key, "%s:surface", id(drive));
    setstr(ensure(p, "materials", OBJECT), key, "asphalt");
    CHECK(SAME(site_surface(p, drive), "asphalt"));
    Json *next = node(ARRAY);
    push(next, point(v(144, 24)));
    push(next, point(v(244, 24)));
    CHECK(site_create(p, DRIVE, next) != drive && count(get(p, "paved")) == 2);
    drop(next);
    Json *shape = node(ARRAY);
    push(shape, point(v(0, 0)));
    push(shape, point(v(120, 0)));
    push(shape, point(v(120, 120)));
    push(shape, point(v(0, 120)));
    Json *bed = site_create(p, SITE_BED, shape);
    push(line, point(v(240, 110)));
    Json *wall = site_create(p, SITE_WALL, line);
    drop(line);
    drop(shape);
    changed(true);
    select_one(drive);
    int step_before_repaint = app.doc.current;
    expect_inspector(L"Terrain Feature Specification", repainted_drive);
    command(SPEC);
    CHECK(app.doc.current == step_before_repaint && is(get(p, "materials"), key, "concrete"));
    CHECK(is(drive, "kind", "driveway") && !is(drive, "material", "pavers-brick"));
    setstr(get(p, "materials"), key, "asphalt");
    expect_inspector(L"Terrain Feature Specification", featured_path);
    command(SPEC);
    CHECK(is(drive, "kind", "sidewalk") && is(drive, "label", "Front walk") && num(drive, "width") == 60);
    CHECK(SAME(site_surface(p, drive), "pavers-brick") && !get(get(p, "materials"), key));
    CHECK(num(drive, "curbHeight") == 4 && flag(drive, "curb"));
    select_one(bed);
    expect_inspector(L"Terrain Feature Specification", convert_bed);
    command(SPEC);
    CHECK(is(bed, "kind", "pond") && num(bed, "raise") == -36 && is(bed, "material", "water") &&
          !get(bed, "_height"));
    select_one(wall);
    expect_inspector(L"Terrain Wall Specification", convert_wall);
    command(SPEC);
    CHECK(is(wall, "kind", "curb") && num(wall, "height") == 8 && flag(wall, "spline"));
    Json *result = estimate(p, NULL), *rows = get(result, "rows");
    CHECK(fabs(num(get(rows, "curb-landscape"), "qty") - site_run_length(wall) / 12) < .01);
    CHECK(num(get(rows, "paving-pavers-brick"), "qty") == 50);
    drop(result);
    command(UNDO);
    command(UNDO);
    command(UNDO);
    drive = at(get(plan(), "paved"), 0);
    CHECK(is(drive, "kind", "driveway") && SAME(site_surface(plan(), drive), "asphalt"));
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static int edit_ceiling_slope(HWND h) {
    inspector_page(h, L"Plane");
    check_dimension(h, 2, 96);
    check_dimension(h, 3, 156);
    check_combo_value(h, 7, L"1 room with a flat ceiling");
    inspector_change(h, 0, L"12");
    check_combo_value(h, 1, L"45.0 degrees");
    check_dimension(h, 3, 216);
    inspector_change(h, 2, L"108 in");
    inspector_change(h, 4, L"100 in");
    check_dimension(h, 3, 208);
    inspector_check(h, 6, true);
    CHECK(!IsWindowEnabled(GetDlgItem(h, 308)));
    inspector_check(h, 6, false);
    CHECK(IsWindowEnabled(GetDlgItem(h, 308)));
    inspector_check(h, 8, true);
    return IDOK;
}
static int concurrent_slope(HWND h) {
    inspector_page(h, L"Plane");
    inspector_change(h, 0, L"11");
    setnum(app.sel, "pitch", 4);
    inspector_change(h, 4, L"110 in");
    return IDOK;
}

static int edit_plane_preset(HWND h) {
    inspector_page(h, L"Plane");
    inspector_change(h, 0, L"7");
    inspector_change(h, 1, L"23 in");
    return IDOK;
}
static int supersede_plane_preset(HWND h) {
    inspector_page(h, L"Plane");
    inspector_change(h, 0, L"8");
    inspector_change(h, 1, L"26 in");
    app.roof_preset.pitch = 10;
    app.roof_preset.pitch_set = true;
    return IDOK;
}
static int supersede_roof_tool(HWND h) {
    inspector_page(h, L"Plane");
    inspector_change(h, 0, L"11");
    // A new activation of the same tool still invalidates the old dialog.
    start_variant(LINE_TOOL, ROOF_PLANE, node(OBJECT));
    return IDOK;
}
static int edit_sky_preset(HWND h) {
    inspector_page(h, L"Opening");
    inspector_choose(h, 0, L"Oval");
    inspector_check(h, 1, true);
    return IDOK;
}
static void ceiling_slope_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    panel(P_PROPERTIES);
    Json *p = plan(), *s = settings(p);
    setnum(s, "roofPitch", 6);
    setbool(s, "roofPitchDegrees", false);
    room_box(0, 0, 240, 144);
    changed(true);
    int step = app.doc.current;
    command(ROOF_PLANE);
    expect_inspector(L"New Roof Planes", edit_plane_preset);
    command(NEW_ROOF_OPTIONS);
    CHECK(plane_pitch() == 7 && plane_overhang() == 23);
    expect_inspector(L"New Roof Planes", supersede_plane_preset);
    command(NEW_ROOF_OPTIONS);
    CHECK(plane_pitch() == 10 && plane_overhang() == 23);
    expect_inspector(L"New Roof Planes", supersede_roof_tool);
    command(NEW_ROOF_OPTIONS);
    CHECK(app.variant == ROOF_PLANE && plane_pitch() == 10 && plane_overhang() == 23);
    CHECK(app.doc.current == step);
    type_property("prop:pitch", L"9");
    type_property("prop:overhang", L"21 in");
    command(CEILING_PLANE);
    CHECK(plane_pitch() == 6);
    type_property("prop:pitch", L"5");
    CHECK(plane_pitch() == 5);
    command(ROOF_PLANE);
    CHECK(plane_pitch() == 9 && plane_overhang() == 21);
    command(CEILING_PLANE);
    command(RESET_ROOF_OPTIONS);
    CHECK(plane_pitch() == 6 && plane_overhang() == 21 && app.doc.current == step);
    setbool(s, "roofPitchDegrees", true);
    command(ROOF_PLANE);
    type_property("prop:pitch", L"45");
    CHECK(fabs(plane_pitch() - 12) < 1e-6);
    command(RESET_ROOF_OPTIONS);
    setbool(s, "roofPitchDegrees", false);
    command(SELECT_TOOL);
    Json *plane = create(p, "ceilingPlanes", level_id());
    setpt(plane, "a", v(0, 0));
    setpt(plane, "b", v(240, 0));
    setpt(plane, "up", v(0, 1));
    setnum(plane, "depth", 120);
    setnum(plane, "pitch", 6);
    setnum(plane, "height", 96);
    changed(true);
    select_one(plane);
    step = app.doc.current;
    expect_inspector(L"Ceiling Plane Specification", concurrent_slope);
    command(SPEC);
    check_ui_idle();
    CHECK(app.doc.current == step && num(plane, "pitch") == 4 && num(plane, "depth") == 120);
    setnum(plane, "pitch", 6);
    expect_inspector(L"Ceiling Plane Specification", edit_ceiling_slope);
    command(SPEC);
    CHECK(num(plane, "height") == 108 && num(plane, "depth") == 100 && num(plane, "pitch") == 12);
    CHECK(!get(plane, "_inside") && !get(plane, "reverse") && !get(plane, "_switch"));
    CHECK(is(get(app.faces.room[0].tag, "ceiling"), "type", "cathedral"));
    command(UNDO);
    plane = at(get(plan(), "ceilingPlanes"), 0);
    CHECK(num(plane, "height") == 96 && !is(get(app.faces.room[0].tag, "ceiling"), "type", "cathedral"));
    panel_close(P_PROPERTIES);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static void edit_bar_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    HWND bar = edit_toolbar();
    CHECK(bar);
    panel(P_PROPERTIES);
    HWND host = browser_control(P_PROPERTIES, 0);
    RECT original;
    CHECK(GetClientRect(host, &original) && original.bottom > 150);
    int initial = edit_arrange(1304, 777);
    CHECK(initial >= 24 && initial < 70);
    for (int i = 0; i < 80; i++)
        CHECK(edit_arrange(1304, 777) == initial);
    room_box(0, 0, 260, 160);
    changed(true);
    select_one(at(get(plan(), "walls"), 0));
    tools_refresh();
    int n = (int)SendMessageW(bar, TB_BUTTONCOUNT, 0, 0);
    CHECK(n > 10);
    int wide_height = edit_arrange(1500, 777);
    int narrow_height = edit_arrange(350, 777);
    CHECK(narrow_height > wide_height && wide_height < 70);
    for (int i = 0; i < 80; i++) {
        int height = edit_arrange(i % 2 ? 350 : 1500, 777);
        CHECK(height == (i % 2 ? narrow_height : wide_height));
        RECT item;
        CHECK(SendMessageW(bar, TB_GETITEMRECT, n - 1, (LPARAM)&item) && item.bottom <= height);
    }
    select_one(NULL);
    for (int i = 0; i < 12; i++)
        arrange_windows();
    RECT r;
    CHECK(GetClientRect(host, &r) && r.bottom == original.bottom);
    panel_close(P_PROPERTIES);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static int edit_roof_slope(HWND h) {
    inspector_page(h, L"General");
    check_combo_value(h, 0, L"Baseline");
    check_dimension(h, 2, 108);
    check_dimension(h, 3, 168);
    check_dimension(h, 4, 99);
    inspector_choose(h, 0, L"Ridge");
    inspector_change(h, 1, L"12");
    check_dimension(h, 2, 48);
    check_dimension(h, 3, 168);
    check_dimension(h, 4, 30);
    inspector_change(h, 5, L"24 in");
    check_dimension(h, 4, 24);
    inspector_change(h, 6, L"1 in");
    inspector_change(h, 6, L"12 in");
    check_dimension(h, 2, 60);
    check_dimension(h, 3, 180);
    check_dimension(h, 4, 36);
    inspector_check(h, 7, true);
    check_combo_value(h, 1, L"45");
    check_combo_value(h, 8, L"45.00 degrees");
    inspector_page(h, L"Structure");
    check_dimension(h, 5, 8.75);
    check_dimension(h, 6, 96);
    check_combo_value(h, 7, L"Manual roof plane");
    inspector_change(h, 5, L"10 in");
    inspector_page(h, L"Details");
    inspector_choose(h, 0, L"Sloped");
    CHECK(!IsWindowEnabled(GetDlgItem(h, 302)));
    inspector_check(h, 3, false);
    inspector_page(h, L"Measurements");
    check_combo_value(h, 1, L"240 sq ft");
    check_combo_value(h, 2, L"339 sq ft");
    check_combo_value(h, 3, L"40 sq ft");
    check_combo_value(h, 4, L"57 sq ft");
    return IDOK;
}
static int supersede_plane_selection(HWND h) {
    inspector_page(h, L"General");
    inspector_choose(h, 0, L"Ridge");
    inspector_change(h, 1, L"9");
    select_one(at(get(plan(), "roofPlanes"), 1));
    return IDOK;
}
static int supersede_all_slopes(HWND h) {
    inspector_page(h, L"General");
    inspector_change(h, 1, L"8");
    setnum(at(get(plan(), "roofPlanes"), 1), "pitch", 7);
    return IDOK;
}
static int cancel_roof_slope(HWND h) {
    inspector_page(h, L"General");
    check_combo_value(h, 0, L"Ridge");
    inspector_change(h, 2, L"200 in");
    wchar_t warning[256];
    CHECK(GetDlgItemTextW(h, 13, warning, COUNT(warning)) > 0 && wcsstr(warning, L"turn the roof"));
    inspector_change(h, 2, L"120 in");
    CHECK(!GetDlgItemTextW(h, 13, warning, COUNT(warning)));
    check_dimension(h, 3, 180);
    check_dimension(h, 4, 108);
    inspector_choose(h, 0, L"Pitch");
    inspector_check(h, 7, false);
    return IDCANCEL;
}
static int edit_all_slopes(HWND h) {
    inspector_page(h, L"General");
    check_combo_value(h, 0, L"Ridge");
    inspector_change(h, 1, L"9");
    inspector_change(h, 6, L"5 in");
    check_dimension(h, 3, 173);
    inspector_page(h, L"Structure");
    inspector_change(h, 5, L"8 in");
    return IDOK;
}
static Json *slope_sample(double x, double span, double base) {
    Json *o = create(plan(), "roofPlanes", level_id());
    setpt(o, "baseA", v(x, -3));
    setpt(o, "baseB", v(x + 240, -3));
    setpt(o, "up", v(0, 1));
    setnum(o, "baseHeight", base);
    setnum(o, "pitch", 6);
    setnum(o, "thickness", 8.75 * hypot(1, .5));
    setstr(o, "material", "roof-shingle-charcoal");
    Json *ring = put(o, "outline", node(ARRAY));
    push(ring, point(v(x, -21)));
    push(ring, point(v(x + 240, -21)));
    push(ring, point(v(x + 240, span - 3)));
    push(ring, point(v(x, span - 3)));
    return o;
}
static void roof_slope_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    Json *p = plan(), *s = settings(p);
    setbool(s, "autoRoof", false);
    setbool(s, "roofPitchDegrees", false);
    setbool(s, "gutters", true);
    setstr(s, "soffit", "boxed");
    app.roof_preset.lock[0] = 0;
    room_box(0, 0, 240, 144);
    setnum(at(get(p, "walls"), 0), "height", 96);
    Json *r = slope_sample(0, 120, 108), *other = slope_sample(360, 72, 120);
    changed(true);
    int step = app.doc.current;
    select_one(r);
    expect_inspector(L"Roof Plane Specification", supersede_plane_selection);
    command(SPEC);
    CHECK(app.sel == other && app.doc.current == step && num(r, "pitch") == 6);
    CHECK(!app.roof_preset.lock[0]);
    expect_inspector(L"Edit All Roof Planes", supersede_all_slopes);
    command(EDIT_ROOFS);
    CHECK(num(other, "pitch") == 7 && num(r, "pitch") == 6 && app.doc.current == step);
    setnum(other, "pitch", 6);
    select_one(r);
    expect_inspector(L"Roof Plane Specification", edit_roof_slope);
    command(SPEC);
    CHECK(app.doc.current == step + 1 && flag(s, "roofPitchDegrees"));
    CHECK(num(r, "baseHeight") == 60 && num(r, "pitch") == 12 &&
          fabs(num(r, "thickness") - 10 * sqrt(2)) < 1e-6);
    CHECK(is(get(r, "options"), "soffit", "sloped") && !option(get(r, "options"), "gutters", true));
    CHECK(!get(r, "_roofGeometry") && !get(r, "raise") && !get(r, "roofPitchDegrees"));
    CHECK(num(other, "baseHeight") == 120 && num(other, "pitch") == 6);
    uint64_t stamp = json_stamp(0, plan());
    expect_inspector(L"Roof Plane Specification", cancel_roof_slope);
    command(SPEC);
    CHECK(json_stamp(0, plan()) == stamp && SAME(app.roof_preset.lock, "ridge"));
    command(UNDO);
    r = at(get(plan(), "roofPlanes"), 0);
    CHECK(num(r, "baseHeight") == 108 && !flag(settings(plan()), "roofPitchDegrees"));
    expect_inspector(L"Edit All Roof Planes", edit_all_slopes);
    command(EDIT_ROOFS);
    other = at(get(plan(), "roofPlanes"), 1);
    CHECK(num(r, "baseHeight") == 83 && num(r, "pitch") == 9 && fabs(num(r, "thickness") - 10) < 1e-6);
    CHECK(num(other, "baseHeight") == 107 && num(other, "pitch") == 9 &&
          fabs(num(other, "thickness") - 10) < 1e-6);
    select_one(other);
    panel(P_PROPERTIES);
    update_ui();
    step = app.doc.current;
    choose_property("prop:lock", L"Fascia");
    CHECK(SAME(app.roof_preset.lock, "fascia") && app.doc.current == step);
    type_property("prop:pitch", L"6");
    CHECK(num(app.sel, "pitch") == 6 && fabs(num(app.sel, "baseHeight") - 102.5) < 1e-6);
    type_property("prop:baseHeight", L"107 in");
    CHECK(num(app.sel, "pitch") == 9 && fabs(num(app.sel, "baseHeight") - 107) < 1e-6);
    panel_close(P_PROPERTIES);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static int supersede_skylight(HWND h) {
    inspector_page(h, L"Skylight");
    inspector_choose(h, 0, L"Circular");
    inspector_change(h, 1, L"45 in");
    select_one(at(get(plan(), "roofPlanes"), 0));
    return IDOK;
}
static int supersede_dormer_host(HWND h) {
    inspector_page(h, L"Dormer");
    check_combo_value(h, 6, L"6 in 12");
    setnum(at(get(plan(), "roofPlanes"), 0), "pitch", 11);
    inspector_choose(h, 0, L"Shed");
    check_combo_value(h, 6, L"6 in 12");
    return IDOK;
}
static int edit_round_window(HWND h) {
    inspector_page(h, L"Skylight");
    check_combo_value(h, 6, L"6 in 12");
    inspector_choose(h, 0, L"Circular");
    CHECK(!IsWindowEnabled(GetDlgItem(h, 302)));
    inspector_change(h, 1, L"36 in");
    check_dimension(h, 2, 36);
    inspector_check(h, 5, true);
    CHECK(!IsWindowEnabled(GetDlgItem(h, 303)));
    inspector_page(h, L"Materials");
    CHECK(!IsWindowEnabled(GetDlgItem(h, 300)) && !IsWindowEnabled(GetDlgItem(h, 301)));
    inspector_page(h, L"Skylight");
    inspector_check(h, 5, false);
    inspector_check(h, 4, true);
    inspector_change(h, 3, L"8 in");
    inspector_page(h, L"Materials");
    CHECK(IsWindowEnabled(GetDlgItem(h, 300)) && IsWindowEnabled(GetDlgItem(h, 301)));
    check_combo_value(h, 0, L"Window Frame Bronze");
    check_combo_value(h, 1, L"Tinted Glass");
    inspector_choose(h, 0, L"Blue");
    inspector_choose(h, 1, L"Clear Glass");
    return IDOK;
}
static int edit_dormer_type(HWND h) {
    inspector_page(h, L"Dormer");
    check_combo_value(h, 0, L"Gable");
    check_combo_value(h, 3, L"8");
    check_combo_value(h, 6, L"6 in 12");
    check_combo_value(h, 8, L"Match exterior walls");
    inspector_choose(h, 0, L"Shed");
    check_combo_value(h, 3, L"3");
    inspector_change(h, 3, L"6");
    check_combo_value(h, 7, L"A shed dormer needs a lower pitch than its roof.");
    inspector_change(h, 3, L"3");
    inspector_page(h, L"Upper pitch");
    CHECK(!IsWindowEnabled(GetDlgItem(h, 300)));
    inspector_page(h, L"Dormer");
    inspector_choose(h, 0, L"Mansard");
    check_combo_value(h, 3, L"20");
    inspector_choose(h, 8, L"Blue");
    inspector_page(h, L"Upper pitch");
    CHECK(IsWindowEnabled(GetDlgItem(h, 300)));
    check_combo_value(h, 0, L"4");
    check_dimension(h, 1, 14);
    inspector_change(h, 0, L"5");
    inspector_change(h, 1, L"16 in");
    inspector_page(h, L"Window");
    inspector_change(h, 0, L"38 in");
    return IDOK;
}
static void roof_opening_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    Json *p = plan(), *s = settings(p);
    setbool(s, "autoRoof", false);
    setbool(s, "roofPitchDegrees", false);
    unset(s, "roofDormerDefaults");
    room_box(0, 0, 240, 300);
    Json *r = slope_sample(0, 300, 108);
    Json *wall0 = at(get(p, "walls"), 0);
    CHECK(assign_surface(p, wall0, "left", "paint-blue") && assign_surface(p, wall0, "right", "paint-blue"));
    changed(true);
    CHECK(SAME(exterior_finish(app.lib, p, &app.faces), "paint-blue"));
    command(SKY_LIGHT);
    command(RESET_ROOF_OPTIONS);
    expect_inspector(L"New Skylights", edit_sky_preset);
    command(NEW_ROOF_OPTIONS);
    CHECK(SAME(app.roof_preset.shape, "oval") && app.roof_preset.shaft);
    command(RESET_ROOF_OPTIONS);
    CHECK(!app.roof_preset.shape[0] && !app.roof_preset.shaft);
    CHECK(roof_draw(v(170, 110), v(194, 170)));
    Json *sky = app.sel;
    CHECK(is(sky, "planeId", id(r)) && count(get(r, "holes")) == 1);
    command(SELECT_TOOL);
    select_one(sky);
    uint64_t stamp = json_stamp(0, p);
    Json *fields = selection_fields(), *edits = node(OBJECT);
    setstr(edits, "shape", "circle");
    setnum(edits, "width", 32);
    setstr(edits, "_frame", "paint-blue");
    SpecPreview pv = {0};
    CHECK(preview_model(&pv, spec_model(fields, edits)));
    Json *roof = at(get(pv.plan, "roofPlanes"), 0);
    CHECK(count(at(get(roof, "holes"), 0)) == 24);
    CHECK(SAME(surface_override(pv.plan, at(get(pv.plan, "skylights"), 0), "frame"), "paint-blue"));
    preview_dispose(&pv);
    drop(fields);
    drop(edits);
    CHECK(json_stamp(0, p) == stamp);
    int before = app.doc.current;
    expect_inspector(L"Skylight Specification", supersede_skylight);
    command(SPEC);
    CHECK(app.sel == r && app.doc.current == before && json_stamp(0, p) == stamp);
    select_one(sky);
    expect_inspector(L"Skylight Specification", edit_round_window);
    command(SPEC);
    CHECK(num(sky, "length") == 36 && num(sky, "width") == 36 && num(sky, "curb") == 8 && flag(sky, "shaft"));
    CHECK(!get(sky, "_frame") && !get(sky, "_glass") && count(at(get(r, "holes"), 0)) == 24);
    CHECK(SAME(surface_override(p, sky, "frame"), "paint-blue") &&
          SAME(surface_override(p, sky, "glass"), "glass-clear"));
    command(DORMER);
    Json *draft = roof_draft(v(72, 38), v(72, 38), NULL);
    CHECK(draft);
    Json *d = create(p, "dormers", level_id());
    merge_fields(d, draft);
    drop(draft);
    changed(true);
    CHECK(count(get(p, "roofPlanes")) == 3);
    command(SELECT_TOOL);
    select_one(d);
    fields = selection_fields();
    edits = node(OBJECT);
    setstr(edits, "type", "shed");
    CHECK(preview_model(&pv, spec_model(fields, edits)));
    CHECK(count(get(pv.plan, "roofPlanes")) == 2 && num(at(get(pv.plan, "dormers"), 0), "pitch") == 3);
    CHECK(!count(get(pv.plan, "skylights")) && count(get(at(get(pv.plan, "roofPlanes"), 0), "holes")) == 1);
    CHECK(SAME(surface_override(pv.plan, at(get(pv.plan, "dormers"), 0), "walls"), "paint-blue"));
    CHECK(!*surface_override(p, d, "walls"));
    preview_dispose(&pv);
    drop(fields);
    drop(edits);
    before = app.doc.current;
    expect_inspector(L"Dormer Specification", supersede_dormer_host);
    command(SPEC);
    CHECK(num(r, "pitch") == 11 && is(d, "type", "gable") && app.doc.current == before);
    setnum(r, "pitch", 6);
    expect_inspector(L"Dormer Specification", edit_dormer_type);
    command(SPEC);
    CHECK(is(d, "type", "mansard") && num(d, "pitch") == 20 && num(d, "upperPitch") == 5 &&
          num(d, "inFromEave") == 16);
    CHECK(num(d, "windowWidth") == 38 && SAME(surface_override(p, d, "walls"), "paint-blue") &&
          !get(d, "_walls"));
    CHECK(count(get(p, "roofPlanes")) == 7 && count(get(r, "holes")) == 2);
    select_one(r);
    CHECK(preview_model(&pv, copy(p)));
    CHECK(count(get(pv.plan, "skylights")) == 1 && count(get(pv.plan, "dormers")) == 1 &&
          count(get(pv.plan, "roofPlanes")) == 7);
    preview_dispose(&pv);
    command(UNDO);
    CHECK(count(get(plan(), "roofPlanes")) == 3 &&
          !*surface_override(plan(), at(get(plan(), "dormers"), 0), "walls"));
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static int style_roof(HWND h) {
    inspector_page(h, L"Roof");
    check_combo_value(h, 2, L"Use wall settings");
    CHECK(!IsWindowEnabled(GetDlgItem(h, 303)) && !IsDlgButtonChecked(h, 303));
    uint64_t before = json_stamp(0, plan());
    inspector_check(h, 0, true);
    const wchar_t *styles[] = {L"Hip",     L"Flat",    L"Dutch gable", L"Shed",
                               L"Gambrel", L"Mansard", L"Saltbox",     L"Gable"};
    for (int i = 0; i < COUNT(styles); i++) {
        inspector_choose(h, 2, styles[i]);
        CHECK(IsWindowEnabled(GetDlgItem(h, 303)) && !IsDlgButtonChecked(h, 303));
        render_diagram(h);
        CHECK(json_stamp(0, plan()) == before);
    }
    inspector_change(h, 4, L"9");
    inspector_page(h, L"Roof options");
    inspector_choose(h, 2, L"Eaves");
    inspector_page(h, L"Structure");
    inspector_choose(h, 1, L"Rafters");
    CHECK(IsWindowEnabled(GetDlgItem(h, 303)) && !IsWindowEnabled(GetDlgItem(h, 304)));
    inspector_choose(h, 1, L"Trusses");
    CHECK(!IsWindowEnabled(GetDlgItem(h, 303)) && IsWindowEnabled(GetDlgItem(h, 304)));
    inspector_change(h, 4, L"8 in");
    inspector_change(h, 0, L"10 in");
    check_dimension(h, 6, 12.5);
    inspector_page(h, L"Fascia");
    inspector_choose(h, 1, L"Sloped");
    CHECK(!IsWindowEnabled(GetDlgItem(h, 303)));
    inspector_check(h, 4, false);
    CHECK(!IsWindowEnabled(GetDlgItem(h, 305)));
    inspector_check(h, 4, true);
    inspector_choose(h, 5, L"Half round");
    inspector_page(h, L"Details");
    for (int i = 1; i < 6; i += 2) {
        inspector_check(h, i, true);
        CHECK(IsWindowEnabled(GetDlgItem(h, 301 + i)));
    }
    inspector_page(h, L"Supply");
    inspector_check(h, 1, true);
    render_diagram(h);
    CHECK(json_stamp(0, plan()) == before);
    return IDOK;
}
static int decline_roof_change(HWND h) {
    inspector_page(h, L"Roof");
    inspector_check(h, 0, true);
    check_combo_value(h, 2, L"Gable");
    inspector_choose(h, 2, L"Flat");
    inspector_page(h, L"Roof options");
    inspector_check(h, 4, false);
    render_diagram(h);
    return IDOK;
}
static int cancel_roof_build(HWND h) {
    CHECK(IsWindowEnabled(GetDlgItem(h, IDHELP)));
    expect_prompt(L"Help for Build Roof", L"exterior wall", IDOK);
    SendMessageW(h, WM_HELP, 0, 0);
    expect_prompt(L"Help for Build Roof", L"exterior wall", IDOK);
    dialog_press(h, IDHELP);
    inspector_page(h, L"Roof");
    inspector_check(h, 0, true);
    inspector_change(h, 4, L"12");
    render_diagram(h);
    return IDCANCEL;
}

static int replace_build_settings(HWND h) {
    inspector_page(h, L"Roof");
    inspector_check(h, 0, true);
    inspector_change(h, 4, L"10");
    Json *p = plan(), *replacement = copy(settings(p));
    setnum(replacement, "roofPitch", 7);
    put(p, "settings", replacement);
    render_diagram(h);
    return IDOK;
}

static void supersede_roof_discard(void) {
    setnum(settings(plan()), "roofPitch", 11);
}

static int update_roof_walls(HWND h) {
    uint64_t before = json_stamp(0, plan());
    inspector_page(h, L"Roof");
    inspector_check(h, 0, true);
    inspector_choose(h, 2, L"Gable");
    CHECK(!IsDlgButtonChecked(h, 303));
    inspector_check(h, 3, true);
    render_diagram(h);
    CHECK(json_stamp(0, plan()) == before);
    return IDOK;
}

static int review_roof_walls(HWND h) {
    wchar_t line[1024], button[64];
    CHECK(GetDlgItemTextW(h, IDOK, button, COUNT(button)) && !wcscmp(button, L"Apply All"));
    CHECK(SendDlgItemMessageW(h, 11, LB_GETCOUNT, 0, 0) == 3);
    for (int i = 0; i < 3; i++) {
        CHECK(SendDlgItemMessageW(h, 11, LB_GETTEXTLEN, i, 0) < COUNT(line));
        CHECK(SendDlgItemMessageW(h, 11, LB_GETTEXT, i, (LPARAM)line) > 0);
        CHECK(wcsstr(line, i ? L"Full gable wall" : L"Pitch") && wcsstr(line, i ? L"-> On" : L"-> Default"));
    }
    CHECK(!count(get(plan(), "roofPlanes")) && num(get(at(get(plan(), "walls"), 0), "roof"), "pitch") == 5);
    return 1;
}

static void build_roof_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    int index = app.doc.current;
    expect_inspector(L"Build Roof", cancel_roof_build);
    command(ROOF);
    CHECK(app.doc.current == index);
    Json *s = settings(plan());
    setbool(s, "autoRoof", false);
    setbool(s, "roofPitchDegrees", false);
    room_box(0, 0, 300, 192);
    changed(true);
    index = app.doc.current;
    expect_inspector(L"Build Roof", replace_build_settings);
    command(ROOF);
    s = settings(plan());
    CHECK(num(s, "roofPitch") == 7 && app.doc.current == index && !count(get(plan(), "roofPlanes")));
    uint64_t wall_stamp = json_stamp(0, get(plan(), "walls"));
    expect_inspector(L"Build Roof", style_roof);
    command(ROOF);
    Json *r = get(plan(), "roofPlanes");
    CHECK(app.doc.current == index + 1 && count(r) == 2);
    CHECK(json_stamp(0, get(plan(), "walls")) == wall_stamp && is(s, "roofBuildStyle", "gable"));
    CHECK(!get(s, "_writeWalls"));
    CHECK(is(s, "roofFraming", "trusses") && num(s, "roofHeelHeight") == 8 && flag(s, "roofSameEaves") &&
          !flag(s, "roofSameHeight"));
    CHECK(flag(get(s, "roofSupply"), "ridgeVent") && is(s, "roofGutterStyle", "half-round"));
    CHECK(!get(s, "_eaveRule") && !get(s, "_verticalDepth") && !get(s, "_build") && !get(s, "style"));
    EACH (r, i) {
        Json *plane = at(r, i);
        CHECK(num(plane, "pitch") == 9 && num(plane, "thickness") == 12.5 && flag(plane, "auto"));
        CHECK(fabs(num(plane, "baseHeight") - num(floor_data(), "height") - 20.5) < .001);
    }
    mark_plane(plan(), at(r, 0));
    changed(true);
    uint64_t stamp = json_stamp(0, plan());
    expect_inspector(L"Build Roof", decline_roof_change);
    expect_prompt(L"Build Roof", L"discard", IDNO);
    command(ROOF);
    CHECK(json_stamp(0, plan()) == stamp);
    index = app.doc.current;
    expect_inspector(L"Build Roof", decline_roof_change);
    expect_prompt(L"Build Roof", L"discard", IDYES);
    before_prompt_answer = supersede_roof_discard;
    command(ROOF);
    CHECK(!before_prompt_answer && num(s, "roofPitch") == 11 && app.doc.current == index);
    CHECK(flag(at(r, 0), "edited") && num(at(r, 0), "pitch") == 9);
    setnum(s, "roofPitch", 9);
    expect_inspector(L"Build Roof", decline_roof_change);
    expect_prompt(L"Build Roof", L"discard", IDYES);
    command(ROOF);
    CHECK(count(r) > 0 && num(s, "roofPitch") == 9);
    EACH (r, i)
        CHECK(num(at(r, i), "pitch") == 0 && flag(at(r, i), "auto"));
    command(UNDO);
    CHECK(flag(at(get(plan(), "roofPlanes"), 0), "edited"));
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    setbool(settings(plan()), "autoRoof", false);
    room_box(0, 0, 300, 192);
    Json *walls = get(plan(), "walls");
    setnum(ensure(at(walls, 0), "roof", OBJECT), "pitch", 5);
    changed(true);
    stamp = json_stamp(0, plan());
    index = app.doc.current;
    expect_inspector(L"Build Roof", update_roof_walls);
    expect_choice(L"Review Wall Changes", NULL);
    command(ROOF);
    CHECK(json_stamp(0, plan()) == stamp && app.doc.current == index);
    expect_inspector(L"Build Roof", update_roof_walls);
    expect_step((DialogStep){206, L"Review Wall Changes", NULL, review_roof_walls});
    command(ROOF);
    CHECK(app.doc.current == index + 1 && count(get(plan(), "roofPlanes")) == 2);
    CHECK(!get(at(walls, 0), "roof") && flag(get(at(walls, 1), "roof"), "gable") &&
          flag(get(at(walls, 3), "roof"), "gable"));
    CHECK(is(settings(plan()), "roofBuildStyle", "keep"));
    command(UNDO);
    CHECK(!count(get(plan(), "roofPlanes")) && num(get(at(get(plan(), "walls"), 0), "roof"), "pitch") == 5);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static int edit_mixed_skylights(HWND h) {
    inspector_page(h, L"Skylight");
    check_combo_value(h, 0, L"No Change");
    check_combo_value(h, 1, L"No Change");
    CHECK(IsDlgButtonChecked(h, 304) == BST_INDETERMINATE);
    inspector_choose(h, 0, L"Circular");
    inspector_choose(h, 0, L"No Change");
    inspector_change(h, 1, L"64 in");
    inspector_change(h, 1, L" n  ");
    inspector_check(h, 4, true);
    inspector_change(h, 3, L"8 in");
    inspector_page(h, L"Materials");
    check_combo_value(h, 0, L"No Change");
    inspector_choose(h, 1, L"Clear Glass");
    inspector_page(h, L"Skylight");
    check_combo_value(h, 0, L"No Change");
    check_combo_value(h, 1, L"No Change");
    CHECK(IsDlgButtonChecked(h, 304) == BST_CHECKED);
    check_dimension(h, 3, 8);
    return IDOK;
}
static int reject_mixed_slopes(HWND h) {
    inspector_page(h, L"General");
    inspector_choose(h, 0, L"Baseline");
    inspector_change(h, 3, L"116 in");
    return IDOK;
}
static int change_shared_skylight_target(HWND h) {
    inspector_page(h, L"Skylight");
    inspector_change(h, 3, L"10 in");
    CHECK(selection_count() == 64);
    select_one(selected_at(4));
    return IDOK;
}
static void shared_property_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    Json *p = plan();
    setbool(settings(p), "autoRoof", false);
    slope_sample(0, 400, 108);
    slope_sample(360, 400, 128);
    for (int i = 0; i < 64; i++) {
        Json *item = create(p, "skylights", level_id());
        setpt(item, "center", v(18 + 29 * (i % 8), 30 + 44 * (i / 8)));
        setstr(item, "shape", i % 2 ? "rect" : "oval");
        setnum(item, "width", 16 + i % 3);
        setnum(item, "length", 24);
        setnum(item, "curb", 4);
        setbool(item, "shaft", i % 2 != 0);
        if (i % 2 == 0)
            CHECK(assign_surface(p, item, "frame", "paint-blue"));
        CHECK(toggle_selection(item));
    }
    changed(true);
    CHECK(selection_count() == 64);
    int index = app.doc.current;
    panel(P_PROPERTIES);
    type_property("prop:width", L"   No Change  ");
    CHECK(app.doc.current == index);
    type_property("prop:length", L"32 in");
    CHECK(app.doc.current == index + 1 && selection_count() == 64);
    Json *skylights = get(plan(), "skylights");
    uint64_t original = json_stamp(0, plan());
    expect_inspector(L"Object Specification (64 selected)", change_shared_skylight_target);
    expect_prompt(L"HomeCraft", L"selection changed", IDOK);
    command(SPEC);
    CHECK(app.doc.current == index + 1 && json_stamp(0, plan()) == original);
    CHECK(selection_count() == 1 && app.sel == at(skylights, 4));
    select_one(NULL);
    EACH (skylights, i)
        CHECK(toggle_selection(at(skylights, i)));
    expect_inspector(L"Object Specification (64 selected)", edit_mixed_skylights);
    command(SPEC);
    CHECK(app.doc.current == index + 2 && selection_count() == 64);
    for (int i = 0; i < selection_count(); i++) {
        Json *o = selected_at(i);
        CHECK(is(o, "shape", i % 2 ? "rect" : "oval") && num(o, "width") == 16 + i % 3 &&
              num(o, "length") == 32);
        CHECK(flag(o, "shaft") && num(o, "curb") == 8);
        CHECK(SAME(surface_override(plan(), o, "glass"), "glass-clear"));
        CHECK(SAME(surface_override(plan(), o, "frame"), i % 2 ? "" : "paint-blue"));
    }
    command(UNDO);
    CHECK(num(at(get(plan(), "skylights"), 6), "curb") == 4);
    panel_close(P_PROPERTIES);
    select_one(at(get(plan(), "roofPlanes"), 0));
    CHECK(toggle_selection(at(get(plan(), "roofPlanes"), 1)));
    uint64_t stamp = json_stamp(0, plan());
    expect_inspector(L"Object Specification (2 selected)", reject_mixed_slopes);
    expect_prompt(L"HomeCraft", L"selection is unchanged", IDOK);
    command(SPEC);
    CHECK(stamp == json_stamp(0, plan()) && selection_count() == 2);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static int shared_block_name(HWND h) {
    inspector_page(h, L"General");
    check_combo_value(h, 0, L"Block 1");
    inspector_change(h, 0, L"  Section mark   ");
    return IDOK;
}
static int replace_definition_while_renaming(HWND h) {
    shared_block_name(h);
    Json *defs = get(plan(), "cadBlockDefs");
    Json *replacement = copy(at(defs, 0));
    remove_at(defs, 0);
    push(defs, replacement);
    return IDOK;
}
static int size_block(HWND h) {
    inspector_page(h, L"Block");
    check_combo_value(h, 0, L"Section mark");
    inspector_change(h, 4, L"30");
    inspector_page(h, L"Size");
    check_dimension(h, 0, 120);
    check_dimension(h, 1, 80);
    inspector_change(h, 0, L"180 in");
    check_combo_value(h, 2, L"1.5");
    inspector_change(h, 2, L"-2");
    check_dimension(h, 0, 240);
    inspector_change(h, 1, L"40 in");
    check_combo_value(h, 3, L"0.5");
    inspector_change(h, 3, L"0");
    wchar_t msg[256];
    CHECK(GetDlgItemTextW(h, 13, msg, COUNT(msg)) > 0 && wcsstr(msg, L"scale"));
    inspector_change(h, 3, L"1");
    check_dimension(h, 1, 80);
    return IDOK;
}
static int change_sibling_during_size(HWND h) {
    size_block(h);
    setstr(at(get(plan(), "cadBlockDefs"), 0), "name", "Newer block name");
    return IDOK;
}
static int reset_block_size(HWND h) {
    inspector_page(h, L"Size");
    check_combo_value(h, 2, L"-2");
    dialog_press(h, 304);
    check_combo_value(h, 2, L"-1");
    check_dimension(h, 0, 120);
    check_dimension(h, 1, 80);
    return IDOK;
}
static int send_saved_position(HWND h) {
    inspector_page(h, L"Source View");
    inspector_choose(h, 0, L"Linked view: Electrical Plan");
    return IDOK;
}
static void linked_plan_commands(void) {
    command(NEW_PLAN);
    expect_choice(L"Saved Plan Views", L"Electrical Plan");
    command(LAYER_PRESETS);
    app.center = v(150, 177);
    expect_choice(L"Saved Plan Views", L"Save floor, pan and zoom");
    command(LAYER_PRESETS);
    command(SHEETS);
    expect_inspector(NULL, send_saved_position);
    command(LY_PLAN);
    CHECK(workspace_active() == workspace_find(SHEETS));
    CHECK(is(drawing(0), "kind", "plan") && is(drawing(0), "layerSetId", "electrical-plan"));
    CHECK(flag(drawing(0), "followView"));
    CHECK(num(drawing(0), "cx") == 150 && num(drawing(0), "cy") == 177);
    command(VIEW_CLOSE);
    expect_choice(L"Saved Plan Views", L"Detach floor, pan and zoom");
    expect_prompt(L"HomeCraft", L"Linked layout frames", IDOK);
    command(LAYER_PRESETS);
    CHECK(get(find_id(get(plan(), "layerSets"), "electrical-plan"), "planPosition"));
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static int use_section_defaults(HWND h) {
    CHECK(IsWindow(h));
    return IDOK;
}
static void drag_browser_detail(HWND h, HWND target) {
    HWND list = GetDlgItem(h, 12);
    NMLISTVIEW event = {.hdr = {list, 12, LVN_BEGINDRAG}, .iItem = 0};
    SendMessageW(h, WM_NOTIFY, 12, (LPARAM)&event);
    CHECK(GetCapture() == h);
    RECT r;
    CHECK(GetClientRect(app.canvas, &r) && r.right > 2 && r.bottom > 2);
    POINT p = {r.right / 2, r.bottom / 2};
    CHECK(ClientToScreen(app.canvas, &p) && ScreenToClient(h, &p));
    test_drop_target = target;
    SendMessageW(h, WM_LBUTTONUP, 0, MAKELPARAM(p.x, p.y));
    test_drop_target = NULL;
    CHECK(GetCapture() != h);
}
static void detail_browser_commands(const wchar_t *dir) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    wchar_t pack[1100], dxf[1100], personal[1100];
    swprintf(pack, COUNT(pack), L"%ls\\Detail.hcdetail", dir);
    swprintf(dxf, COUNT(dxf), L"%ls\\Detail.dxf", dir);
    swprintf(personal, COUNT(personal), L"%ls\\HomeCraft-details.json", dir);
    expect_choice(L"CAD Detail Management", L"Load construction");
    expect_choice(L"Construction Detail Examples", L"All example");
    expect_choice(L"CAD Detail Management", NULL);
    command(command_id("cad.detailManagement"));
    command(command_id("cad.detailBrowser"));
    HWND h = FindWindowExW(app.main, NULL, L"#32770", L"Detail Browser");
    CHECK(h && !IsWindowVisible(h));
    HWND list = GetDlgItem(h, 12);
    CHECK(ListView_GetItemCount(list) == 70);
    SetDlgItemTextW(h, 10, L"no detail with this name");
    CHECK(!ListView_GetItemCount(list) && !IsWindowEnabled(GetDlgItem(h, 1)));
    SetDlgItemTextW(h, 10, L"");
    CHECK(ListView_GetItemCount(list) == 70 && IsWindowEnabled(GetDlgItem(h, 1)));
    paint_control(h, 13);
    int before = app.doc.current;
    dialog_press(h, 15);
    CHECK(app.doc.current == before && GetFileAttributesW(personal) != INVALID_FILE_ATTRIBUTES);
    combo_select(h, 11, 2);
    CHECK(ListView_GetItemCount(list) == 1);
    expect_choice(L"Export Detail", L"HomeCraft detail");
    expect_file(true, L"hcdetail", pack);
    dialog_press(h, 17);
    CHECK(GetFileAttributesW(pack) != INVALID_FILE_ATTRIBUTES);
    expect_choice(L"Export Detail", L"CAD drawing");
    expect_file(true, L"dxf", dxf);
    dialog_press(h, 17);
    CHECK(GetFileAttributesW(dxf) != INVALID_FILE_ATTRIBUTES);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    SendMessageW(h, WM_TIMER, 1, 0);
    CHECK(!count(get(plan(), "cadBlockDefs")) && ListView_GetItemCount(list) == 1);
    drag_browser_detail(h, list);
    CHECK(!dirty(&app.doc));
    drag_browser_detail(h, app.canvas);
    CHECK(count(get(plan(), "cadBlockDefs")) == 1 && count(get(plan(), "cadBlocks")) == 1);
    command(UNDO);
    CHECK(!dirty(&app.doc) && !count(get(plan(), "cadBlockDefs")) && !count(get(plan(), "cadBlocks")));
    expect_file(false, L"hcdetail", pack);
    expect_prompt(L"Detail Browser", L"Add 1 CAD detail", IDYES);
    dialog_press(h, 16);
    CHECK(count(get(plan(), "cadBlockDefs")) == 1 && !count(get(plan(), "cadBlocks")));
    dialog_press(h, IDOK);
    CHECK(app.variant == CAD_INSERT_BLOCK && cad_block_click(v(160, 240)));
    CHECK(count(get(plan(), "cadBlockDefs")) == 1 && count(get(plan(), "cadBlocks")) == 1);
    command(SELECT_TOOL);
    dialog_press(h, 19);
    expect_prompt(L"Detail Browser", L"Remove", IDYES);
    dialog_press(h, 15);
    CHECK(ListView_GetItemCount(list) == 0 && count(get(plan(), "cadBlockDefs")) == 1);
    dialog_press(h, IDCANCEL);
    CHECK(!IsWindow(h));
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    expect_file(false, L"hcdetail", dxf);
    expect_choice(L"DXF Detail Units", L"Inches");
    expect_prompt(L"Detail Browser", L"Add 1 CAD detail", IDYES);
    command(command_id("cad.importDetail"));
    CHECK(count(get(plan(), "cadBlockDefs")) == 1);
    command(UNDO);
    CHECK(!dirty(&app.doc));
    CHECK(DeleteFileW(pack) && DeleteFileW(dxf) && DeleteFileW(personal));

    // A drawing-only plan with two floors, including a CAD line on floor 2.
    BYTE data[430] = {1, 0xca}, original[430];
    put32(data + 2, 3810);
    binary_plan_record(data + 14, 30, 24);
    binary_plan_record(data + 38, 30, 392);
    BYTE *line = data + 70;
    binary_plan_record(line, 31, 360);
    put64f(line + 320, 12);
    put64f(line + 328, 6);
    put64f(line + 336, 1);
    put64f(line + 352, 48);
    wchar_t sample[1100];
    swprintf(sample, COUNT(sample), L"%ls\\CAD.plan", dir);
    FILE *f = _wfopen(sample, L"wbx");
    CHECK(f && fwrite(data, 1, sizeof data, f) == sizeof data && !fclose(f));
    expect_file(false, L"hcdetail", sample);
    expect_choice(L"Import Floor CAD and Text", L"Floor 2");
    expect_prompt(L"Detail Browser", L"Only supported CAD shapes", IDYES);
    command(command_id("cad.importDetail"));
    Json *def = at(get(plan(), "cadBlockDefs"), 0);
    CHECK(def && is(def, "name", "CAD - Floor 2") && count(get(def, "shapes")) == 1);
    CHECK(!count(get(plan(), "walls")) && !*app.path);
    f = _wfopen(sample, L"rb");
    CHECK(f && fread(original, 1, sizeof original, f) == sizeof original && fgetc(f) == EOF && !fclose(f));
    CHECK(!memcmp(data, original, sizeof data) && DeleteFileW(sample));
    command(UNDO);
    CHECK(!dirty(&app.doc));
    check_ui_idle();
}
static void detail_sheet_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    expect_choice(L"Project Standards and Analysis", NULL);
    command(command_id("tools.projectStandards"));
    expect_choice(L"Style and Rendering Presets", NULL);
    command(command_id("tools.stylePalettes"));
    expect_choice(L"CAD Detail Management", L"Load construction");
    expect_choice(L"Construction Detail Examples", L"All example");
    expect_choice(L"CAD Detail Management", NULL);
    command(command_id("cad.detailManagement"));
    CHECK(count(get(plan(), "cadBlockDefs")) == 70 && !count(get(plan(), "cadBlocks")));
    expect_choice(L"Detail Designations", NULL);
    command(command_id("cad.detailDesignations"));
    int pages = count(get(get(plan(), "layout"), "sheets"));
    expect_choice(L"Create Detail Sheet", L"Stacked wall section");
    expect_inspector(L"Stacked Wall Section", use_section_defaults);
    command(command_id("cad.detailSheet"));
    Json *sheets = get(get(plan(), "layout"), "sheets");
    CHECK(count(sheets) > pages);
    Json *section = at(sheets, count(sheets) - 1);
    CHECK(is(section, "name", "Wall Section"));
    Json *items = get(section, "items");
    int frames = 0;
    for (int i = 0; i < count(items); i++) {
        Json *item = at(items, i);
        if (!is(item, "kind", "plan"))
            continue;
        CHECK(find_id(get(plan(), "cadBlockDefs"), text(item, "detailId")));
        CHECK(*text(item, "detailNumber") && sheet_plan_extent(item).valid);
        frames++;
    }
    CHECK(frames == 4);
    CHECK(workspace_find(SHEETS));
    command(VIEW_CLOSE);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static void block_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    expect_prompt(L"HomeCraft", L"two CAD", IDOK);
    command(CAD_BLOCKS);
    Json *p = plan();
    for (int i = 0; i < 2; i++) {
        Json *o = create(p, "cadShapes", level_id());
        setstr(o, "kind", "line");
        Json *pts = put(o, "pts", node(ARRAY));
        push(pts, point(v(30, 40 + i * 80)));
        push(pts, point(v(150, 40 + i * 80)));
        CHECK(toggle_selection(o));
    }
    changed(true);
    command(CAD_MAKE_BLOCK);
    Json *defs = get(p, "cadBlockDefs"), *blocks = get(p, "cadBlocks"), *b = app.sel;
    CHECK(count(defs) == 1 && count(blocks) == 1 && is(at(defs, 0), "name", "Block 1"));
    expect_choice(L"CAD Block Management", L"Block 1");
    expect_choice(L"Manage CAD Block", L"Rename");
    expect_inspector(L"Rename CAD Block", replace_definition_while_renaming);
    command(CAD_BLOCKS);
    CHECK(count(defs) == 1 && is(at(defs, 0), "name", "Block 1"));
    expect_choice(L"CAD Block Management", L"Block 1");
    expect_choice(L"Manage CAD Block", L"Rename");
    expect_inspector(L"Rename CAD Block", shared_block_name);
    command(CAD_BLOCKS);
    CHECK(is(at(defs, 0), "name", "Section mark"));
    select_one(b);
    expect_inspector(L"CAD Block Specification", change_sibling_during_size);
    command(SPEC);
    CHECK(is(at(defs, 0), "name", "Newer block name") && !get(b, "sx") && !get(b, "sy"));
    setstr(at(defs, 0), "name", "Section mark");
    expect_inspector(L"CAD Block Specification", size_block);
    command(SPEC);
    CHECK(num(b, "sx") == -2 && !get(b, "sy") && fabs(num(b, "angle") + PI / 6) < 1e-6);
    expect_prompt(L"HomeCraft", L"original size", IDOK);
    command(CAD_EXPLODE);
    CHECK(count(blocks) == 1 && !count(get(p, "cadShapes")));
    expect_inspector(L"CAD Block Specification", reset_block_size);
    command(SPEC);
    CHECK(num(b, "sx") == -1 && !get(b, "sy"));
    expect_choice(L"Insert CAD Block", L"Section mark");
    command(CAD_INSERT_BLOCK);
    CHECK(app.variant == CAD_INSERT_BLOCK && cad_block_click(v(400, 380)));
    CHECK(count(blocks) == 2 && app.sel != b && selection_count() == 1);
    expect_choice(L"CAD Block Management", L"Section mark");
    expect_choice(L"Manage CAD Block", L"Select all on this floor");
    command(CAD_BLOCKS);
    CHECK(selection_count() == 2 && selected(b));
    command(CAD_EXPLODE);
    CHECK(!count(defs) && !count(blocks) && selection_count() == 4 && count(get(p, "cadShapes")) == 4);
    command(UNDO);
    CHECK(count(get(plan(), "cadBlocks")) == 2);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static int locate_temp_point(HWND h) {
    check_combo_value(h, 0, L"Absolute position");
    CHECK(IsWindowEnabled(GetDlgItem(h, 303)) && !IsWindowEnabled(GetDlgItem(h, 301)));
    check_dimension(h, 7, 60);
    check_dimension(h, 8, 48);
    inspector_choose(h, 0, L"From start");
    check_dimension(h, 5, 0);
    check_dimension(h, 6, 0);
    inspector_change(h, 5, L"36 in");
    inspector_change(h, 6, L"-48 in");
    check_dimension(h, 1, 60);
    check_dimension(h, 3, 96);
    check_dimension(h, 4, 0);
    inspector_choose(h, 0, L"Distance and angle");
    check_combo_value(h, 2, L"53.13");
    inspector_change(h, 2, L"90");
    check_dimension(h, 3, 60);
    check_dimension(h, 4, -12);
    inspector_choose(h, 0, L"Absolute position");
    check_dimension(h, 3, 60);
    check_dimension(h, 4, -12);
    return IDOK;
}
static int locate_line(HWND h) {
    check_dimension(h, 7, 60);
    check_dimension(h, 8, -12);
    inspector_change(h, 7, L"50 in");
    inspector_change(h, 8, L"36 in");
    inspector_change(h, 1, L"100 in");
    inspector_change(h, 2, L"180");
    check_dimension(h, 3, -50);
    check_dimension(h, 4, 36);
    inspector_choose(h, 0, L"From start");
    check_dimension(h, 5, -100);
    check_dimension(h, 6, 0);
    inspector_change(h, 5, L"0 in");
    wchar_t msg[256];
    CHECK(GetDlgItemTextW(h, 13, msg, COUNT(msg)) && wcsstr(msg, L"0.1 inch"));
    inspector_change(h, 6, L"84 in");
    CHECK(!GetDlgItemTextW(h, 13, msg, COUNT(msg)));
    check_dimension(h, 1, 84);
    check_combo_value(h, 2, L"270");
    return IDOK;
}
static int locate_arc(HWND h) {
    check_dimension(h, 0, 50);
    check_dimension(h, 1, 120);
    inspector_change(h, 2, L"10 in");
    inspector_change(h, 3, L"270");
    inspector_change(h, 4, L"-90");
    check_combo_value(h, 5, L"No arc");
    inspector_change(h, 4, L"0");
    check_combo_value(h, 5, L"90 degrees");
    return IDOK;
}
static int locate_wall(HWND h) {
    check_combo_value(h, 0, L"Distance and angle");
    check_dimension(h, 1, 120);
    check_dimension(h, 3, 150);
    inspector_change(h, 2, L"90");
    inspector_choose(h, 0, L"From start");
    check_dimension(h, 6, -120);
    inspector_change(h, 6, L"-72 in");
    check_dimension(h, 4, 68);
    return IDOK;
}
static int cancel_location(HWND h) {
    check_combo_value(h, 0, L"From start");
    inspector_change(h, 5, L"13 ft");
    inspector_choose(h, 0, L"Absolute position");
    return IDCANCEL;
}
static int change_cad_origin(HWND h) {
    Json *last = at(app.cad_points, count(app.cad_points) - 1);
    CHECK(last && GetDlgItem(h, 300));
    setnum(last, "x", num(last, "x") + 1);
    return IDOK;
}
static int change_wall_source(HWND h) {
    CHECK(GetDlgItem(h, 300));
    setnum(settings(plan()), "northAngle", 97);
    CHECK(commit(&app.doc));
    return IDOK;
}
static void coordinate_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    command(CAD_CLEAR_POINTS);
    cad_add_point(v(60, 48));
    int step = app.doc.current;
    expect_inspector(L"New CAD Point", locate_temp_point);
    command(CAD_INPUT_POINT);
    CHECK(app.doc.current == step && count(app.cad_points) == 2);
    CHECK(dist(xy(at(app.cad_points, 1)), v(60, -12)) < .001);
    expect_inspector(L"New CAD Line", locate_line);
    command(CAD_INPUT_LINE);
    Json *shapes = get(plan(), "cadShapes"), *line = at(shapes, 0);
    CHECK(count(shapes) == 1 && is(line, "kind", "line") && app.doc.current == step + 1);
    CHECK(dist(xy(at(get(line, "pts"), 0)), v(50, 36)) < .001 &&
          dist(xy(at(app.cad_points, 2)), v(50, 120)) < .001);
    expect_inspector(L"New CAD Arc", locate_arc);
    command(CAD_INPUT_ARC);
    CHECK(count(shapes) == 2 && is(at(shapes, 1), "kind", "arc") && app.doc.current == step + 2);
    CHECK(dist(xy(at(app.cad_points, 3)), v(60, 120)) < .001);
    expect_inspector(L"New CAD Line", change_cad_origin);
    command(CAD_INPUT_LINE);
    CHECK(app.doc.current == step + 2 && count(shapes) == 2 && count(app.cad_points) == 4);
    expect_inspector(L"New CAD Arc", change_cad_origin);
    command(CAD_INPUT_ARC);
    CHECK(app.doc.current == step + 2 && count(shapes) == 2 && count(app.cad_points) == 4);
    CHECK(dist(xy(at(app.cad_points, 3)), v(62, 120)) < .001);
    command(CAD_CLEAR_POINTS);
    CHECK(!app.cad_points);
    command(EXTERIOR);
    setstr(app.prefs, "walls.enterCoordinates", "polar");
    app.start = v(30, 140);
    app.end = v(150, 140);
    app.drag = 1;
    expect_inspector(L"Enter Coordinates", locate_wall);
    key_event(app.canvas, VK_TAB, false, false, false);
    Json *walls = get(plan(), "walls");
    CHECK(count(walls) == 1 && !app.drag && !app.chain && is(app.prefs, "walls.enterCoordinates", "relative"));
    CHECK(dist(pt(at(walls, 0), "b"), v(30, 68)) < .001);
    app.start = v(230, 140);
    app.end = v(350, 140);
    app.drag = 1;
    expect_inspector(L"Enter Coordinates", cancel_location);
    key_event(app.canvas, VK_RETURN, false, false, false);
    CHECK(count(walls) == 1 && !app.drag && !app.chain && is(app.prefs, "walls.enterCoordinates", "absolute"));
    app.start = v(230, 140);
    app.end = v(350, 140);
    app.drag = 1;
    expect_inspector(L"Enter Coordinates", change_wall_source);
    key_event(app.canvas, VK_TAB, false, false, false);
    CHECK(count(walls) == 1 && num(settings(plan()), "northAngle") == 97);
    command(SELECT_TOOL);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static int both_offsets(HWND h) {
    inspector_choose(h, 1, L"Both sides");
    inspector_change(h, 0, L"28 in");
    wchar_t msg[256];
    CHECK(GetDlgItemTextW(h, 13, msg, COUNT(msg)) > 0 && wcsstr(msg, L"every selected shape"));
    check_combo_value(h, 2, L"No copies");
    inspector_change(h, 0, L"5 in");
    CHECK(!GetDlgItemTextW(h, 13, msg, COUNT(msg)));
    check_combo_value(h, 2, L"2 selected, 4 copies");
    return IDOK;
}
static int offset_cancel(HWND h) {
    check_dimension(h, 0, 5);
    inspector_change(h, 0, L"3 in");
    inspector_choose(h, 1, L"Inside or right");
    check_combo_value(h, 2, L"1 selected, 1 copy");
    return IDCANCEL;
}
static int sides_three(HWND h) {
    inspector_choose(h, 0, L"Polyline");
    inspector_change(h, 1, L"3");
    return IDOK;
}
static int arc_twelve(HWND h) {
    inspector_choose(h, 0, L"Polyline");
    inspector_change(h, 1, L"12");
    return IDOK;
}
static int convert_spline(HWND h) {
    inspector_choose(h, 0, L"Spline");
    return IDOK;
}
static int convert_cloud(HWND h) {
    inspector_choose(h, 0, L"Revision cloud");
    inspector_change(h, 1, L"20");
    return IDOK;
}
static void conversion_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    Json *p = plan(), *disk = cad_box(CIRCLE_TOOL, v(0, 20), v(40, 20)), *shape = get(p, "cadShapes");
    Json *pts = cad_arc_points(CAD_ARC_CENTER, v(180, 120), v(228, 120), v(0, 0), -PI / 2);
    Json *arc = cad_create(p, level_id(), "arc", pts, false);
    drop(pts);
    changed(true);
    select_one(disk);
    CHECK(toggle_selection(arc));
    int step = app.doc.current;
    expect_inspector(L"Offset", both_offsets);
    command(CAD_OFFSET);
    CHECK(count(shape) == 6 && selection_count() == 4 && app.doc.current == step + 1);
    CHECK(num(selected_at(0), "r") == 25 && num(selected_at(1), "r") == 15);
    CHECK(is(selected_at(2), "kind", "arc") && is(selected_at(3), "kind", "arc"));
    CHECK(fabs(cad_length(selected_at(2)) - 53 * PI * .5) < .001);
    CHECK(fabs(cad_length(selected_at(3)) - 43 * PI * .5) < .001);
    select_one(disk);
    uint64_t stamp = json_stamp(0, p);
    expect_inspector(L"Offset", offset_cancel);
    command(CAD_OFFSET);
    CHECK(json_stamp(0, p) == stamp);
    expect_inspector(L"Convert Polyline", sides_three);
    command(CAD_CONVERT);
    CHECK(is(disk, "kind", "polyline") && flag(disk, "closed") && count(get(disk, "pts")) == 3);
    expect_inspector(L"Convert Polyline", convert_spline);
    command(CAD_CONVERT);
    CHECK(is(disk, "kind", "spline") && flag(disk, "closed"));
    select_one(arc);
    expect_inspector(L"Convert Polyline", arc_twelve);
    command(CAD_CONVERT);
    CHECK(is(arc, "kind", "polyline") && !flag(arc, "closed") && count(get(arc, "pts")) == 13);
    for (int i = 0; i < 13; i++) {
        V q = xy(at(get(arc, "pts"), i));
        CHECK(dist(q, add(v(180, 120), rotate(v(48, 0), -PI * i / 24.))) < 1e-6);
    }
    command(CAD_SPLIT_LINES);
    CHECK(selection_count() == 12 && count(shape) == 17);
    select_one(at(shape, 1));
    CHECK(is(app.sel, "kind", "circle"));
    expect_inspector(L"Convert Polyline", convert_cloud);
    command(CAD_CONVERT);
    CHECK(is(app.sel, "kind", "cloud") && count(get(app.sel, "pts")) == 20 && count(shape) == 16);
    command(UNDO);
    CHECK(!count(get(plan(), "annotations")) && count(get(plan(), "cadShapes")) == 17);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}

static int dimension_add(HWND h) {
    inspector_choose(h, 1, L"Remove this extension");
    CHECK(!IsWindowEnabled(GetDlgItem(h, 302)) && !IsWindowEnabled(GetDlgItem(h, 305)));
    wchar_t msg[240];
    CHECK(GetDlgItemTextW(h, 13, msg, COUNT(msg)) && wcsstr(msg, L"at least two"));
    inspector_choose(h, 1, L"Add at coordinates");
    CHECK(IsWindowEnabled(GetDlgItem(h, 302)) && IsWindowEnabled(GetDlgItem(h, 305)));
    CHECK(GetDlgItemTextW(h, 13, msg, COUNT(msg)) && wcsstr(msg, L"already measures"));
    inspector_change(h, 2, L"240 in");
    CHECK(!GetDlgItemTextW(h, 13, msg, COUNT(msg)));
    inspector_change(h, 3, L"220 in");
    inspector_check(h, 4, true);
    inspector_change(h, 5, L"7 in");
    inspector_change(h, 6, L"9 in");
    return IDOK;
}
static int dimension_shift(HWND h) {
    inspector_change(h, 3, L"250 in");
    inspector_change(h, 5, L"12 in");
    inspector_change(h, 6, L"18 in");
    return IDOK;
}
static int dimension_default_one(HWND h) {
    check_dimension(h, 5, 7);
    check_dimension(h, 6, 9);
    inspector_check(h, 7, true);
    CHECK(!IsWindowEnabled(GetDlgItem(h, 305)) && !IsWindowEnabled(GetDlgItem(h, 306)));
    return IDOK;
}
static int dimension_all(HWND h) {
    CHECK(!IsWindowEnabled(GetDlgItem(h, 304)));
    inspector_choose(h, 3, L"Specified angle");
    CHECK(IsWindowEnabled(GetDlgItem(h, 304)));
    inspector_choose(h, 3, L"Horizontal");
    inspector_page(h, L"Extensions");
    inspector_choose(h, 2, L"Dimension line");
    CHECK(IsWindowEnabled(GetDlgItem(h, 303)));
    inspector_change(h, 3, L"18 in");
    inspector_check(h, 6, true);
    return IDOK;
}
static int dimension_text(HWND h) {
    inspector_change(h, 0, L"   Rough ");
    inspector_change(h, 1, L"   opening  ");
    inspector_change(h, 4, L"4 in");
    inspector_change(h, 5, L"-12 in");
    inspector_change(h, 6, L"30");
    return IDOK;
}
static int dimension_clear_text(HWND h) {
    check_dimension(h, 4, 4);
    inspector_check(h, 7, true);
    CHECK(!IsWindowEnabled(GetDlgItem(h, 304)) && !IsWindowEnabled(GetDlgItem(h, 306)));
    inspector_change(h, 0, L" ");
    inspector_change(h, 1, L"");
    return IDOK;
}
static int dimension_remove(HWND h) {
    inspector_choose(h, 1, L"Remove this extension");
    return IDOK;
}
static int changed_extension_target(HWND h) {
    inspector_choose(h, 1, L"Remove this extension");
    CHECK(!IsWindowEnabled(GetDlgItem(h, 302)));
    inspector_choose(h, 1, L"Change this extension");
    CHECK(IsWindowEnabled(GetDlgItem(h, 302)));
    inspector_change(h, 2, L"40 in");
    setnum(app.sel, "offset", -75);
    return IDOK;
}
static int changed_segment_target(HWND h) {
    inspector_change(h, 0, L"Stale prefix");
    setnum(app.sel, "offset", -90);
    return IDOK;
}
static int changed_dimension_target(HWND h) {
    inspector_change(h, 1, L"36 in");
    setnum(app.sel, "offset", -105);
    inspector_choose(h, 3, L"Specified angle");
    CHECK(IsWindowEnabled(GetDlgItem(h, 304)));
    return IDOK;
}
static int changed_dimension_defaults(HWND h) {
    inspector_page(h, L"Placement");
    inspector_change(h, 0, L"36 in");
    Json *style = put(settings(plan()), "dimStyle", node(OBJECT));
    setnum(style, "reach", 87);
    inspector_page(h, L"Extensions");
    inspector_choose(h, 2, L"Dimension line");
    CHECK(IsWindowEnabled(GetDlgItem(h, 303)));
    return IDOK;
}
static void dimension_state_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    Json *d = create(plan(), "dimensions", level_id());
    setpt(d, "a", v(120, 240));
    setpt(d, "b", v(360, 240));
    setstr(d, "kind", "horizontal");
    setnum(d, "offset", -60);
    setbool(d, "auto", true);
    changed(true);
    select_one(d);
    int step = app.doc.current;
    command(DIM_EXTENSIONS);
    expect_choice(L"Select Extension", L"Extension 1");
    expect_inspector(L"Edit Extension Lines", changed_extension_target);
    command(SPEC);
    CHECK(app.doc.current == step && app.sel == d && num(d, "offset") == -75);
    CHECK(dim_point(d, 0).x == 120 && !get(d, "exts") && flag(d, "auto"));
    command(DIM_EXTENSIONS);
    expect_inspector(L"Additional Dimension Text", changed_segment_target);
    command(DIM_TEXT);
    CHECK(app.doc.current == step && app.sel == d && num(d, "offset") == -90);
    CHECK(!get(d, "exts") && flag(d, "auto"));
    expect_inspector(L"Dimension Specification", changed_dimension_target);
    command(SPEC);
    CHECK(app.doc.current == step && app.sel == d && num(d, "offset") == -105);
    CHECK(is(d, "kind", "horizontal") && flag(d, "auto"));
    expect_inspector(L"Dimension Defaults", changed_dimension_defaults);
    command(DIM_DEFAULTS);
    CHECK(app.doc.current == step && num(get(settings(plan()), "dimStyle"), "reach") == 87);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static void dimension_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    Json *d = create(plan(), "dimensions", level_id());
    setpt(d, "a", v(120, 240));
    setpt(d, "b", v(360, 240));
    setstr(d, "kind", "horizontal");
    setnum(d, "offset", -60);
    changed(true);
    select_one(d);
    command(DIM_EXTENSIONS);
    CHECK(app.dim_extensions);
    int step = app.doc.current;
    expect_choice(L"Select Extension", L"Extension 1");
    expect_inspector(L"Edit Extension Lines", dimension_add);
    command(SPEC);
    CHECK(app.doc.current == step + 1 && dim_count(d) == 3 && dist(dim_point(d, 1), v(240, 220)) < .001);
    Json *mid = at(get(d, "exts"), 1);
    CHECK(flag(mid, "center") && num(mid, "gap") == 7 && num(mid, "over") == 9);
    expect_choice(L"Select Extension", L"Extension 1");
    expect_inspector(L"Edit Extension Lines", dimension_shift);
    command(SPEC);
    CHECK(dim_point(d, 0).y == 250 && num(d, "offset") == -70);
    CHECK(num(at(get(d, "exts"), 0), "gap") == 12);
    expect_choice(L"Select Extension", L"Extension 2");
    expect_inspector(L"Edit Extension Lines", dimension_default_one);
    command(SPEC);
    mid = at(get(d, "exts"), 1);
    CHECK(flag(mid, "center") && !get(mid, "gap") && !get(mid, "over"));
    command(DIM_EXTENSIONS);
    CHECK(!app.dim_extensions);
    expect_choice(L"Select Segment", L"Segment 2");
    expect_inspector(L"Additional Dimension Text", dimension_text);
    command(DIM_TEXT);
    Json *seg = get(at(get(d, "exts"), 1), "seg");
    CHECK(is(seg, "lead", "Rough") && is(seg, "trail", "opening") && fabs(num(seg, "angle") - PI / 6) < .001);
    CHECK(num(seg, "dx") == 4 && num(seg, "dy") == -12);
    expect_inspector(L"Dimension Specification", dimension_all);
    command(SPEC);
    CHECK(is(d, "extMode", "toward") && num(d, "extToward") == 18 && !get(d, "_defaultLengths"));
    CHECK(!get(at(get(d, "exts"), 0), "gap") && !get(at(get(d, "exts"), 0), "over"));
    CHECK(flag(at(get(d, "exts"), 1), "center"));
    expect_choice(L"Select Segment", L"Segment 2");
    expect_inspector(L"Additional Dimension Text", dimension_clear_text);
    command(DIM_TEXT);
    CHECK(!get(at(get(d, "exts"), 1), "seg"));
    expect_choice(L"Select Extension", L"Extension 2");
    command(DIM_MARK);
    CHECK(!flag(at(get(d, "exts"), 1), "center"));
    command(DIM_EXTENSIONS);
    expect_choice(L"Select Extension", L"Extension 1");
    expect_inspector(L"Edit Extension Lines", dimension_remove);
    command(SPEC);
    CHECK(dim_count(d) == 2 && dim_point(d, 0).x == 240 && num(d, "offset") == -40);
    command(UNDO);
    CHECK(dim_count(at(get(plan(), "dimensions"), 0)) == 3);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static int name_paint_layer(HWND h) {
    CHECK(!GetDlgItem(h, 303));
    inspector_change(h, 0, L"  Rough-in  ");
    return IDOK;
}
static int replace_layer_during_properties(HWND h) {
    check_combo_value(h, 3, L"Rough-in");
    inspector_change(h, 3, L"Retired layer");
    Json *layers = get(plan(), "userLayers");
    Json *replacement = copy(layers);
    CHECK(replacement && at(replacement, 0) != at(layers, 0));
    put(plan(), "userLayers", replacement);
    return IDOK;
}
static int delete_paint_layer(HWND h) {
    check_combo_value(h, 3, L"Rough-in");
    inspector_check(h, 4, true);
    return IDOK;
}
static void layer_paint_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    panel_close(P_PROPERTIES);
    Json *p = plan(), *walls = get(p, "walls");
    CHECK(wall_add(p, level_id(), v(0, 0), v(120, 0), 6, "wall"));
    CHECK(wall_add(p, level_id(), v(0, 120), v(120, 120), 6, "wall"));
    changed(true);
    app.zoom = 2;
    Json *w = at(walls, 0), *w2 = at(walls, 1);
    select_one(w);
    int step = app.doc.current;
    expect_choice(L"Paint Layer", L"New Layer...");
    expect_inspector(L"New Layer", name_paint_layer);
    command(LAYER_PAINT);
    CHECK(app.doc.current == step + 1 && app.edit_mode == LAYER_PAINT);
    CHECK(!get(p, "objectLayers") || !count(get(p, "objectLayers")));
    CHECK(wcsstr(edit_hint(), L"Rough-in"));
    char key[512];
    strcpy(key, app.picked_layer);
    CHECK(!strncmp(key, "user:", 5) && SAME(layer_display_name(key), "Rough-in"));
    CHECK(edit_click(v(70, 0)) && SAME(object_layer(p, w, "walls"), key));
    CHECK(app.doc.current == step + 2);
    CHECK(edit_click(v(70, 0)) && app.doc.current == step + 2);
    panel(P_PROPERTIES);
    choose_property("prop:$paintLayer", L"Use default layer");
    CHECK(app.doc.current == step + 2 && !*app.picked_layer);
    CHECK(edit_click(v(70, 0)) && SAME(object_layer(p, w, "walls"), "walls"));
    choose_property("prop:$paintLayer", L"Rough-in");
    CHECK(edit_click(v(70, 0)) && SAME(object_layer(p, w, "walls"), key));
    command(LAYER_PICK);
    CHECK(app.edit_mode == LAYER_PICK && edit_click(v(50, 0)) && app.edit_mode == LAYER_PAINT &&
          SAME(key, app.picked_layer));
    CHECK(edit_click(v(70, 120)) && SAME(object_layer(p, w2, "walls"), key));
    key_event(app.canvas, VK_ESCAPE, false, false, false);
    CHECK(!app.edit_mode);
    command(LAYER_PAINT);
    CHECK(app.edit_mode == LAYER_PAINT && SAME(app.picked_layer, key));
    set_layer_locked(key, true);
    changed(true);
    step = app.doc.current;
    choose_property("prop:$paintLayer", L"Walls");
    CHECK(edit_click(v(70, 0)) && SAME(object_layer(p, w, "walls"), key) && app.doc.current == step);
    set_layer_locked(key, false);
    changed(true);
    command(SELECT_TOOL);
    select_one(w2);
    expect_choice(L"Layer Display Options", L"Use default layer");
    command(ENTITY_LAYER);
    CHECK(SAME(object_layer(p, w2, "walls"), "walls"));
    expect_choice(L"Layer Display Options", L"User Defined  /  Rough-in");
    step = app.doc.current;
    expect_inspector(L"Layer Properties", replace_layer_during_properties);
    command(MANAGE_LAYERS);
    CHECK(app.doc.current == step && SAME(layer_display_name(key), "Rough-in"));
    expect_choice(L"Layer Display Options", L"User Defined  /  Rough-in");
    expect_inspector(L"Layer Properties", delete_paint_layer);
    expect_prompt(L"Delete Layer", NULL, IDYES);
    command(MANAGE_LAYERS);
    CHECK(!count(get(p, "userLayers")) && !count(get(p, "objectLayers")));
    command(UNDO);
    CHECK(count(get(plan(), "userLayers")) == 1);
    panel_close(P_PROPERTIES);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}

static void terrain_tool_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    panel(P_PROPERTIES);
    const int tools[] = {SITE_HILL, SITE_VALLEY, SITE_RAISED, SITE_LOWERED, SITE_RETAIN_CURVE, SITE_CURB};
    const char *fields[] = {"hillHeight",   "valleyDepth",       "raisedHeight",
                            "loweredDepth", "terrainWallHeight", "curbHeight"};
    const char *kinds[] = {"hill", "valley", "raised", "lowered", "retaining", "curb"};
    app.zoom = 2;
    for (int i = 0; i < COUNT(tools); i++) {
        command(tools[i]);
        CHECK(!app.sel && app.variant == tools[i]);
        char name[120];
        snprintf(name, sizeof name, "prop:site.%s", fields[i]);
        int step = app.doc.current;
        wchar_t number0[64];
        swprintf(number0, COUNT(number0), L"%d in", 63 + i);
        type_property(name, number0);
        CHECK(app.doc.current == step + 1 && num(property(plan(), "settings.site"), fields[i]) == 63 + i);
        V a = v(i * 144., 60), b = add(a, v(96, 102));
        if (i < 4) {
            CHECK(site_draw(a, b));
            CHECK(count(get(app.sel, "pts")) == 4 && flag(app.sel, "spline") == (i < 2));
            CHECK(dist(xy(at(get(app.sel, "pts"), 0)), a) < .001);
            CHECK(dist(xy(at(get(app.sel, "pts"), 2)), b) < .001);
        } else {
            Json *pts = node(ARRAY);
            push(pts, point(a));
            push(pts, point(b));
            CHECK(app.sketch_done);
            app.sketch_done(pts);
            drop(pts);
        }
        CHECK(app.doc.current == step + 2 && is(app.sel, "kind", kinds[i]) && num(app.sel, "height") == 63 + i);
        command(UNDO);
        CHECK(num(property(plan(), "settings.site"), fields[i]) == 63 + i);
        command(UNDO);
        CHECK(num(property(plan(), "settings.site"), fields[i]) != 63 + i);
    }
    Json *ring = site_shape(SITE_BED_ROUND, v(-10, -10), v(.1, .1));
    CHECK(count(ring) == 8 && fabs(xy(at(ring, 0)).x - .61) < .001);
    drop(ring);
    command(SITE_PROPERTY);
    CHECK(app.variant == SITE_PROPERTY && app.sketch_done);
    Json *pts = node(ARRAY);
    push(pts, point(v(120, 120)));
    push(pts, point(v(240, 120)));
    push(pts, point(v(240, 240)));
    app.sketch_done(pts);
    CHECK(!flag(app.sel, "closed") && flag(app.sel, "showBearings") && count(get(app.sel, "pts")) == 3);
    push(pts, point(v(120, 120)));
    app.sketch_done(pts);
    CHECK(flag(app.sel, "closed") && count(get(app.sel, "pts")) == 3);
    drop(pts);
    panel_close(P_PROPERTIES);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}

static void check_control_text(HWND h, int control, const wchar_t *expected) {
    wchar_t value[512];
    GetDlgItemTextW(h, control, value, COUNT(value));
    if (wcscmp(value, expected))
        fwprintf(stderr, L"Expected control %d to contain '%ls' but saw '%ls'\n", control, expected, value);
    CHECK(!wcscmp(value, expected));
}
static void pick_macro(HWND h, const wchar_t *name) {
    int pos = ListBox_FindStringExact(GetDlgItem(h, 11), -1, name);
    CHECK(pos >= 0);
    dialog_pick(h, 11, pos);
}
static int create_macro_test(HWND h) {
    check_control_text(h, 10, L"macro_1");
    CHECK(SetDlgItemTextW(h, 10, L"bad name"));
    dialog_press(h, IDOK);
    wchar_t msg[256];
    CHECK(GetDlgItemTextW(h, 17, msg, COUNT(msg)) && wcsstr(msg, L"underscore"));
    CHECK(SetDlgItemTextW(h, 10, L"date"));
    dialog_press(h, IDOK);
    CHECK(GetDlgItemTextW(h, 17, msg, COUNT(msg)) && wcsstr(msg, L"already uses"));
    CHECK(SetDlgItemTextW(h, 10, L"  address  "));
    CHECK(SetDlgItemTextW(h, 16, L"Oak Lane\r\nUnit 1"));
    dialog_press(h, IDOK);
    return IDOK;
}
static int copy_macro_test(HWND h) {
    check_control_text(h, 10, L"address_2");
    check_control_text(h, 16, L"Oak Lane\r\nUnit 1");
    CHECK(SetDlgItemTextW(h, 10, L"site.label"));
    CHECK(SetDlgItemTextW(h, 16, L"Lot 14, "));
    SendDlgItemMessageW(h, 16, EM_SETSEL, 8, 8);
    dialog_press(h, 15);
    check_control_text(h, 16, L"Lot 14, %address%");
    dialog_press(h, IDOK);
    return IDOK;
}
static int rename_macro_test(HWND h) {
    check_control_text(h, 10, L"address");
    CHECK(SetDlgItemTextW(h, 10, L"street"));
    dialog_press(h, IDOK);
    return IDOK;
}
static int manage_macro_test(HWND h) {
    CHECK(IsWindowEnabled(GetDlgItem(h, IDHELP)));
    expect_prompt(L"Help for Text Macro Management", L"%name%", IDOK);
    SendMessageW(h, WM_HELP, 0, 0);
    expect_prompt(L"Help for Text Macro Management", L"%name%", IDOK);
    dialog_press(h, IDHELP);
    CHECK(!IsWindowEnabled(GetDlgItem(h, 16)));
    combo_select(h, 10, 1);
    CHECK(ListBox_GetCount(GetDlgItem(h, 11)) == 11);
    pick_macro(h, L"degree");
    check_control_text(h, 14, L"°");
    CHECK(!IsWindowEnabled(GetDlgItem(h, 15)) && !IsWindowEnabled(GetDlgItem(h, 18)));
    combo_select(h, 10, 0);
    dialog_press(h, 15);
    check_control_text(h, 13, L"Oak Lane\r\nUnit 1");
    dialog_press(h, 17);
    CHECK(ListBox_GetCount(GetDlgItem(h, 11)) == 2);
    check_control_text(h, 13, L"Lot 14, %address%");
    check_control_text(h, 14, L"Lot 14, Oak Lane\r\nUnit 1");
    pick_macro(h, L"address");
    dialog_press(h, 16);
    pick_macro(h, L"site.label");
    check_control_text(h, 13, L"Lot 14, %street%");
    check_control_text(h, 14, L"Lot 14, Oak Lane\r\nUnit 1");
    CHECK(!count(get(settings(plan()), "textMacros")));
    return IDOK;
}
static int cancel_macro_test(HWND h) {
    pick_macro(h, L"street");
    dialog_press(h, 18);
    CHECK(ListBox_GetCount(GetDlgItem(h, 11)) == 1);
    check_control_text(h, 14, L"Lot 14, %street%");
    return IDCANCEL;
}
static int insert_text_token(HWND h) {
    dialog_press(h, 15);
    check_control_text(h, 16, L"%site.label%");
    dialog_press(h, IDOK);
    return 1;
}
static int insert_page_token(HWND h) {
    dialog_press(h, 15);
    check_control_text(h, 16, L"%sheet_number%");
    dialog_press(h, IDOK);
    return 1;
}

static int find_text_test(HWND h) {
    CHECK(!IsWindowEnabled(GetDlgItem(h, IDOK)) && !IsWindowEnabled(GetDlgItem(h, 19)));
    CHECK(SetDlgItemTextW(h, 11, L"Oak"));
    SendMessageW(h, WM_TIMER, 1, 0);
    CHECK(ListView_GetItemCount(GetDlgItem(h, 10)) == 1 && grid_row(h, L"Hits", L"3") == 0);
    SendDlgItemMessageW(h, 14, BM_CLICK, 0, 0);
    CHECK(grid_row(h, L"Hits", L"2") == 0);
    SendDlgItemMessageW(h, 13, BM_CLICK, 0, 0);
    CHECK(grid_row(h, L"Hits", L"1") == 0);
    SendDlgItemMessageW(h, 13, BM_CLICK, 0, 0);
    dialog_press(h, IDOK);
    return IDOK;
}
static int replace_text_test(HWND h) {
    CHECK(SetDlgItemTextW(h, 11, L"Oak") && SetDlgItemTextW(h, 12, L"Maple"));
    SendDlgItemMessageW(h, 14, BM_CLICK, 0, 0);
    CHECK(grid_row(h, L"Text", L"Oak, OAK and Oakland") == 0);
    dialog_press(h, 19);
    return IDOK;
}
static void macro_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    Json *p = plan(), *note = create(p, "annotations", level_id()),
         *callout = create(p, "annotations", level_id());
    setstr(note, "kind", "text");
    setpt(note, "at", v(10, 120));
    setstr(note, "text", "%address%, %Address%, %address% and %address2%");
    setstr(callout, "kind", "callout");
    setpt(callout, "at", v(120, 240));
    setstr(callout, "text", "Oak, OAK and Oakland");
    setstr(callout, "lower", "%address%");
    changed(true);
    int step = app.doc.current;
    expect_step((DialogStep){231, L"Text Macro Management", NULL, manage_macro_test});
    expect_step((DialogStep){232, L"New Text Macro", NULL, create_macro_test});
    expect_step((DialogStep){232, L"Copy Text Macro", NULL, copy_macro_test});
    expect_choice(L"Insert Text Macro", L"%address%");
    expect_step((DialogStep){232, L"Edit Text Macro", NULL, rename_macro_test});
    command(NOTE_MACROS);
    CHECK(app.doc.current == step + 1 && count(get(settings(p), "textMacros")) == 2);
    CHECK(is(note, "text", "%street%, %Address%, %street% and %address2%"));
    CHECK(is(callout, "lower", "%street%"));
    uint64_t stamp = json_stamp(0, p);
    expect_step((DialogStep){231, NULL, NULL, cancel_macro_test});
    command(NOTE_MACROS);
    CHECK(app.doc.current == step + 1 && stamp == json_stamp(0, p));
    select_one(note);
    expect_step((DialogStep){208, L"Edit Text", NULL, insert_text_token});
    expect_choice(L"Insert Text Macro", L"%site.label%");
    command(NOTE_INLINE);
    CHECK(is(note, "text", "%site.label%"));
    char *expanded = note_text(p, note);
    CHECK(SAME(expanded, "Lot 14, Oak Lane\nUnit 1"));
    free(expanded);
    Json *sheet = node(OBJECT);
    setstr(sheet, "kind", "text");
    setnum(sheet, "fontSize", 11);
    expect_step((DialogStep){208, NULL, NULL, insert_page_token});
    expect_choice(L"Insert Text Macro", L"%sheet_number%");
    CHECK(edit_note_text(NULL, sheet, false) && is(sheet, "text", "%sheet_number%"));
    drop(sheet);
    expect_step((DialogStep){233, L"Find and Replace Text", NULL, find_text_test});
    expect_prompt(L"HomeCraft", L"Found 2 occurrences", IDOK);
    command(NOTE_FIND);
    CHECK(selection_count() == 1 && app.sel == callout && app.doc.current == step + 2);
    expect_step((DialogStep){233, L"Find and Replace Text", NULL, replace_text_test});
    expect_prompt(L"HomeCraft", L"Replaced 2 occurrences", IDOK);
    command(NOTE_FIND);
    CHECK(is(callout, "text", "Maple, Maple and Oakland"));
    command(UNDO);
    command(UNDO);
    command(UNDO);
    CHECK(!count(get(settings(plan()), "textMacros")));
    CHECK(is(at(get(plan(), "annotations"), 1), "lower", "%address%"));
    command(REDO);
    CHECK(is(at(get(plan(), "annotations"), 1), "lower", "%street%"));
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}

static void expect_note(const char *note, const char *expected, int line) {
    char *shown = note_text(plan(), find_id(get(plan(), "annotations"), note));
    if (!SAME(shown, expected))
        fprintf(stderr, "Line %d expected '%s' but saw '%s'\n", line, expected, shown);
    CHECK(SAME(shown, expected));
    free(shown);
}
static int create_smart_macro(HWND h) {
    wchar_t text[512];
    CHECK(SetDlgItemTextW(h, 10, L"door_size"));
    CHECK(SetDlgItemTextW(h, 16, L"system(\"calc\")"));
    dialog_press(h, IDOK);
    CHECK(GetDlgItemTextW(h, 17, text, COUNT(text)) && wcsstr(text, L"system"));
    CHECK(SetDlgItemTextW(h, 16, L""));
    dialog_press(h, 15);
    check_control_text(h, 16, L"width");
    check_control_text(h, 14, L"3' 0\"");
    CHECK(SetDlgItemTextW(h, 16, L"\"DOOR #{width}\r\nRO #{rough_width}\""));
    SendMessageW(h, WM_COMMAND, MAKEWPARAM(16, EN_CHANGE), (LPARAM)GetDlgItem(h, 16));
    check_control_text(h, 14, L"DOOR 3' 0\"\r\nRO 3' 2\"");
    dialog_press(h, IDOK);
    return IDOK;
}
static int create_schedule_macro(HWND h) {
    CHECK(SetDlgItemTextW(h, 10, L"d1_width"));
    dialog_press(h, 15);
    check_control_text(h, 16, L"schedule(\"door\", \"D1\").width");
    check_control_text(h, 14, L"3' 0\"");
    dialog_press(h, IDOK);
    return IDOK;
}
static int create_door_macro(HWND h) {
    CHECK(SetDlgItemTextW(h, 10, L"door_wall"));
    CHECK(SetDlgItemTextW(h, 16, L"join(wall.layers, \"\\n\", \"- \")"));
    dialog_press(h, 18);
    wchar_t text[512];
    CHECK(GetDlgItemTextW(h, 12, text, COUNT(text)) && !wcsncmp(text, L"Door", 4));
    dialog_press(h, IDOK);
    return IDOK;
}
static int manage_smart_macros(HWND h) {
    expect_prompt(L"Help for Smart Macros", L"%name%", IDOK);
    dialog_press(h, IDHELP);
    CHECK(!IsWindowEnabled(GetDlgItem(h, 16)) && !IsWindowEnabled(GetDlgItem(h, 19)));
    dialog_press(h, 15);
    dialog_press(h, 15);
    dialog_press(h, 15);
    CHECK(ListBox_GetCount(GetDlgItem(h, 11)) == 3);
    pick_macro(h, L"door_size");
    check_control_text(h, 14, L"DOOR 3' 0\"\r\nRO 3' 2\"");
    CHECK(!count(get(settings(plan()), "textMacros")));
    dialog_press(h, 19);
    return IDOK;
}
static int preview_smart_cycle(HWND h) {
    CHECK(SetDlgItemTextW(h, 10, L"cycle"));
    CHECK(SetDlgItemTextW(h, 16, L"%cycle_2%"));
    dialog_press(h, IDOK);
    return IDOK;
}
static int close_smart_cycle(HWND h) {
    check_control_text(h, 10, L"cycle_2");
    CHECK(SetDlgItemTextW(h, 16, L"%cycle% + 1"));
    dialog_press(h, IDOK);
    return IDOK;
}
static int manage_smart_cycle(HWND h) {
    dialog_press(h, 15);
    pick_macro(h, L"cycle");
    dialog_press(h, 17);
    wchar_t text[512];
    CHECK(GetDlgItemTextW(h, 14, text, COUNT(text)) && wcsstr(text, L"[circular macro]"));
    pick_macro(h, L"cycle");
    dialog_press(h, 18);
    CHECK(ListBox_GetCount(GetDlgItem(h, 11)) == 4);
    return IDCANCEL;
}
static int delete_smart_macro(HWND h) {
    pick_macro(h, L"d1_width");
    dialog_press(h, 18);
    CHECK(ListBox_GetCount(GetDlgItem(h, 11)) == 2);
    return IDOK;
}
/* Report the line that failed rather than the helper. */
#define SHOWS(note, expected) (expect_note(note, expected, __LINE__))
static void smart_macro_commands(const wchar_t *dir) {
    int cmd = command_id("annotate.smartMacros");
    CHECK(cmd);
    command(NEW_PLAN);
    command(SELECT_TOOL);
    room_box(0, 0, 240, 180);
    Json *p = plan(), *wall = at(get(p, "walls"), 0), *types = get(p, "wallTypes");
    Json *type = copy(at(types, 0)), *layers = node(ARRAY);
    const char *names[] = {"Brick", "Studs", "Drywall"};
    for (int i = 0; i < 3; i++) {
        Json *layer = node(OBJECT);
        setstr(layer, "name", names[i]);
        setnum(layer, "thickness", i == 1 ? 3.5 : 1);
        push(layers, layer);
    }
    setstr(type, "id", "smart-wall");
    setstr(type, "name", "Smart Wall");
    put(type, "layers", layers);
    push(types, type);
    setstr(wall, "typeId", "smart-wall");
    setnum(wall, "thickness", 5.5);
    unset(wall, "typeAuto");
    Json *door = create(p, "openings", NULL);
    setstr(door, "wallId", id(wall));
    setstr(door, "kind", "door");
    setnum(door, "width", 36);
    setnum(door, "height", 80);
    setnum(door, "offset", 90);
    Json *note = create(p, "annotations", level_id()), *other = create(p, "annotations", level_id());
    setstr(note, "kind", "text");
    setpt(note, "at", v(10, 120));
    setstr(note, "text", "Note:");
    setstr(other, "kind", "text");
    setpt(other, "at", v(10, 60));
    setstr(other, "text", "%d1_width%\n%door_wall%");
    changed(true);
    char note_id[80], other_id[80], door_id[80];
    snprintf(note_id, sizeof note_id, "%s", id(note));
    snprintf(other_id, sizeof other_id, "%s", id(other));
    snprintf(door_id, sizeof door_id, "%s", id(door));
    int step = app.doc.current;
    select_one(note);
    CHECK(toggle_selection(door) && selection_count() == 2);
    expect_step((DialogStep){243, L"Smart Macros", NULL, manage_smart_macros});
    expect_step((DialogStep){244, L"New Smart Macro", NULL, create_smart_macro});
    expect_choice(L"Insert Value", L"Object property");
    expect_choice(L"Object Property", L"Width");
    expect_step((DialogStep){244, L"New Smart Macro", NULL, create_schedule_macro});
    expect_choice(L"Insert Value", L"Schedule value");
    expect_choice(L"Schedule", L"Doors");
    expect_choice(L"Schedule Row", L"D1");
    expect_choice(L"Schedule Value", L"width");
    expect_step((DialogStep){244, L"New Smart Macro", NULL, create_door_macro});
    expect_choice(L"Choose Object", L"Door");
    command(cmd);
    CHECK(app.doc.current == step + 1 && count(get(settings(plan()), "textMacros")) == 3);
    SHOWS(note_id, "Note: DOOR 3' 0\"\nRO 3' 2\"");
    SHOWS(other_id, "3' 0\"\n- Brick\n- Studs\n- Drywall");

    /* Ordinary edits to the door, its wall type and the schedule. */
    setnum(find_id(get(plan(), "openings"), door_id), "width", 32);
    changed(true);
    SHOWS(note_id, "Note: DOOR 2' 8\"\nRO 2' 10\"");
    SHOWS(other_id, "2' 8\"\n- Brick\n- Studs\n- Drywall");
    layers = get(find_id(get(plan(), "wallTypes"), "smart-wall"), "layers");
    setnum(at(layers, 0), "thickness", 2);
    remove_at(layers, 2);
    changed(true);
    SHOWS(other_id, "2' 8\"\n- Brick\n- Studs");
    Json *specs = put(plan(), "scheduleSpecs", node(OBJECT));
    setstr(put(specs, "door-schedule", node(OBJECT)), "prefix", "X");
    changed(true);
    SHOWS(other_id, "[missing D1]\n- Brick\n- Studs");
    command(UNDO);
    SHOWS(other_id, "2' 8\"\n- Brick\n- Studs");
    command(UNDO);
    SHOWS(other_id, "2' 8\"\n- Brick\n- Studs\n- Drywall");
    command(UNDO);
    SHOWS(note_id, "Note: DOOR 3' 0\"\nRO 3' 2\"");
    SHOWS(other_id, "3' 0\"\n- Brick\n- Studs\n- Drywall");
    command(UNDO);
    CHECK(app.doc.current == step && !count(get(settings(plan()), "textMacros")));
    SHOWS(note_id, "Note:");
    command(REDO);
    command(REDO);
    SHOWS(note_id, "Note: DOOR 2' 8\"\nRO 2' 10\"");

    /* The macros and the links are part of the saved plan. */
    wchar_t file[1024];
    swprintf(file, COUNT(file), L"%ls\\Smart.house", dir);
    expect_file(true, L"house", file);
    command(SAVE_PLAN);
    CHECK(!dirty(&app.doc));
    command(NEW_PLAN);
    expect_file(false, L"house", file);
    command(OPEN_PLAN);
    CHECK(count(get(settings(plan()), "textMacros")) == 3);
    SHOWS(note_id, "Note: DOOR 2' 8\"\nRO 2' 10\"");
    SHOWS(other_id, "2' 8\"\n- Brick\n- Studs\n- Drywall");

    /* A macro that needs itself is stopped, and Cancel changes nothing. */
    step = app.doc.current;
    uint64_t stamp = json_stamp(0, plan());
    expect_step((DialogStep){243, L"Smart Macros", NULL, manage_smart_cycle});
    expect_step((DialogStep){244, L"New Smart Macro", NULL, preview_smart_cycle});
    expect_step((DialogStep){244, L"Copy Smart Macro", NULL, close_smart_cycle});
    command(cmd);
    CHECK(app.doc.current == step && stamp == json_stamp(0, plan()));

    /* A deleted door leaves a marker, never its old size. */
    select_one(find_id(get(plan(), "openings"), door_id));
    command(command_id("edit.delete"));
    CHECK(!count(get(plan(), "openings")));
    SHOWS(other_id, "[missing D1]\n[missing object]");
    command(UNDO);
    SHOWS(other_id, "2' 8\"\n- Brick\n- Studs\n- Drywall");
    expect_step((DialogStep){243, L"Smart Macros", NULL, delete_smart_macro});
    command(cmd);
    SHOWS(other_id, "%d1_width%\n- Brick\n- Studs\n- Drywall");
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    CHECK(DeleteFileW(file));
    check_ui_idle();
}
#undef SHOWS

static HWND pending_macro_parent;
static int nested_macro_edit(HWND h) {
    CHECK(!GetWindowLongPtrW(h, DWLP_USER));
    CHECK(IsWindow(pending_macro_parent));
    SendMessageW(pending_macro_parent, WM_COMMAND, MAKEWPARAM(18, BN_CLICKED), 0);
    CHECK(ListBox_GetCount(GetDlgItem(pending_macro_parent, 11)) == 1);
    CHECK(SetDlgItemTextW(h, 10, L"new_name"));
    dialog_press(h, IDOK);
    return IDOK;
}
static int nested_macro_manager(HWND h) {
    CHECK(!GetWindowLongPtrW(h, DWLP_USER));
    HWND list = GetDlgItem(h, 11);
    pick_macro(h, L"old_name");
    LRESULT old = SendMessageW(list, LB_GETITEMDATA, 0, 0);
    CHECK(old > 0);
    combo_select(h, 10, 1);
    combo_select(h, 10, 0);
    LRESULT fresh = SendMessageW(list, LB_GETITEMDATA, 0, 0);
    CHECK(old != fresh && fresh > 0);
    CHECK(SendMessageW(list, LB_SETITEMDATA, 0, old) != LB_ERR);
    CHECK(SendMessageW(list, LB_GETITEMDATA, 0, 0) == old);
    dialog_pick(h, 11, 0);
    CHECK(!IsWindowEnabled(GetDlgItem(h, 16)) && !IsWindowEnabled(GetDlgItem(h, 18)));
    CHECK(SendMessageW(list, LB_SETITEMDATA, 0, fresh) != LB_ERR);
    CHECK(SendMessageW(list, LB_GETITEMDATA, 0, 0) == fresh);
    dialog_pick(h, 11, 0);
    pending_macro_parent = h;
    dialog_press(h, 16);
    pending_macro_parent = NULL;
    pick_macro(h, L"new_name");
    setstr(at(get(plan(), "annotations"), 0), "text", "Edited during rename");
    return IDOK;
}
static void macro_state_commands(void) {
    command(NEW_PLAN);
    Json *p = plan(), *note = create(p, "annotations", level_id());
    setstr(note, "kind", "text");
    setstr(note, "text", "%old_name%");
    setpt(note, "at", v(45, 20));
    Json *macros = put(settings(p), "textMacros", node(ARRAY));
    Json *entry = push(macros, node(OBJECT));
    setstr(entry, "name", "old_name");
    setstr(entry, "value", "A");
    changed(true);
    int step = app.doc.current;
    expect_step((DialogStep){231, NULL, NULL, nested_macro_manager});
    expect_step((DialogStep){232, NULL, NULL, nested_macro_edit});
    command(NOTE_MACROS);
    CHECK(app.doc.current == step);
    CHECK(is(at(get(settings(p), "textMacros"), 0), "name", "old_name"));
    CHECK(is(at(get(p, "annotations"), 0), "text", "Edited during rename"));
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}

static int stale_style_edit(HWND h) {
    inspector_change(h, 1, L"18 in");
    Json *styles = copy(note_styles(plan()));
    setnum(find_id(styles, "default"), "size", 11);
    put(settings(plan()), "textStyles", styles);
    return IDOK;
}
static int stale_note_type_removal(HWND h) {
    inspector_check(h, 2, true);
    Json *note = create(plan(), "annotations", level_id());
    setstr(note, "kind", "note");
    setstr(note, "type", "permit");
    setpt(note, "at", v(72, 72));
    return IDOK;
}
static void style_state_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    Json *p = plan();
    int step = app.doc.current;
    expect_choice(L"Text Styles", L"Default");
    expect_inspector(L"Text Styles", stale_style_edit);
    command(NOTE_STYLES);
    CHECK(app.doc.current == step && num(find_id(note_styles(p), "default"), "size") == 11);
    Json *types = put(settings(p), "noteTypes", copy(note_types(p)));
    Json *type = push(types, node(OBJECT));
    setstr(type, "id", "permit");
    setstr(type, "name", "Permit");
    setstr(type, "shape", "box");
    expect_choice(L"Note Types", L"Permit");
    expect_inspector(L"Note Types", stale_note_type_removal);
    command(NOTE_TYPES);
    CHECK(app.doc.current == step && find_id(note_types(p), "permit") == type);
    CHECK(is(at(get(p, "annotations"), 0), "type", "permit"));
    command(NEW_PLAN);
    check_ui_idle();
}

static int stale_note_fields(HWND h) {
    inspector_change(h, 0, L"Older draft");
    setstr(app.sel, "text", "Updated during specification");
    return IDOK;
}
static int stale_note_inline(HWND h) {
    CHECK(SetDlgItemTextW(h, 16, L"Older draft"));
    setstr(app.sel, "text", "Updated during inline edit");
    return IDOK;
}
static int removed_note_inline(HWND h) {
    CHECK(SetDlgItemTextW(h, 16, L"Older draft"));
    select_one(NULL);
    remove_at(get(plan(), "annotations"), 0);
    return IDOK;
}
static int stale_note_defaults(HWND h) {
    inspector_change(h, 2, L"40 in");
    setnum(ensure(settings(plan()), "textDefaults", OBJECT), "richWidth", 217);
    return IDOK;
}
static int newer_created_note(HWND h) {
    CHECK(IsWindow(GetDlgItem(h, 16)));
    Json *notes = get(plan(), "annotations");
    CHECK(count(notes) == 1);
    setstr(at(notes, 0), "text", "Updated during creation");
    return IDCANCEL;
}
static void annotation_state_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    Json *p = plan(), *note = create(p, "annotations", level_id());
    setstr(note, "kind", "text");
    setstr(note, "text", "Before");
    setpt(note, "at", v(45, 20));
    select_one(note);
    changed(true);
    int step = app.doc.current;
    expect_inspector(L"Annotation Specification", stale_note_fields);
    CHECK(note_spec(note));
    CHECK(is(note, "text", "Updated during specification") && app.doc.current == step);
    expect_step((DialogStep){208, L"Edit Text", NULL, stale_note_inline});
    command(NOTE_INLINE);
    CHECK(is(note, "text", "Updated during inline edit") && app.doc.current == step);
    expect_inspector(L"Text and Annotation Defaults", stale_note_defaults);
    command(NOTE_DEFAULTS);
    CHECK(num(get(settings(p), "textDefaults"), "richWidth") == 217 && app.doc.current == step);
    expect_step((DialogStep){208, L"Edit Text", NULL, removed_note_inline});
    command(NOTE_INLINE);
    CHECK(!count(get(p, "annotations")) && !selection_count() && app.doc.current == step);
    command(NOTE_RICH);
    expect_step((DialogStep){208, L"Edit Text", NULL, newer_created_note});
    CHECK(note_draw(v(0, 0), v(144, 96)));
    CHECK(count(get(p, "annotations")) == 1 && is(at(get(p, "annotations"), 0), "text", "Updated during creation"));
    CHECK(app.doc.current == step);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}

static int stale_search_item(HWND h) {
    HWND grid = GetDlgItem(h, 10);
    CHECK(!GetWindowLongPtrW(h, DWLP_USER));
    CHECK(SetDlgItemTextW(h, 11, L"Before"));
    SendMessageW(h, WM_TIMER, 1, 0);
    CHECK(ListView_GetItemCount(grid) == 1);
    LVITEMW tag = {.mask = LVIF_PARAM, .iItem = 0};
    CHECK(ListView_GetItem(grid, &tag) && tag.lParam != 0);
    LPARAM saved = tag.lParam;
    tag.lParam = 1;
    CHECK(ListView_SetItem(grid, &tag));
    ListView_SetItemState(grid, 0, LVIS_SELECTED, LVIS_SELECTED);
    CHECK(!IsWindowEnabled(GetDlgItem(h, 18)));
    ListView_SetItemState(grid, 0, 0, LVIS_SELECTED);
    tag.lParam = saved;
    CHECK(ListView_SetItem(grid, &tag));
    ListView_SetItemState(grid, 0, LVIS_SELECTED, LVIS_SELECTED);
    Json *notes = get(plan(), "annotations");
    setstr(at(notes, 0), "text", "After");
    dialog_press(h, 18);
    CHECK(ListView_GetItemCount(grid) == 0 && !IsWindowEnabled(GetDlgItem(h, 18)));
    CHECK(SetDlgItemTextW(h, 11, L"After"));
    SendMessageW(h, WM_TIMER, 1, 0);
    CHECK(ListView_GetItemCount(grid) == 1);
    ListView_SetItemState(grid, 0, LVIS_SELECTED, LVIS_SELECTED);
    remove_at(notes, 0);
    dialog_press(h, 18);
    CHECK(ListView_GetItemCount(grid) == 0 && !IsWindowEnabled(GetDlgItem(h, 18)));
    dialog_press(h, IDCANCEL);
    return IDCANCEL;
}

static int stale_search_plan(HWND h) {
    HWND grid = GetDlgItem(h, 10);
    CHECK(SetDlgItemTextW(h, 11, L"Before") && SetDlgItemTextW(h, 12, L"Replaced"));
    SendMessageW(h, WM_TIMER, 1, 0);
    CHECK(ListView_GetItemCount(grid) == 1);
    CHECK(!IsWindowEnabled(GetDlgItem(h, 18)));
    NMITEMACTIVATE click = {0};
    click.hdr.hwndFrom = GetDlgItem(h, 11);
    click.hdr.idFrom = 10;
    click.hdr.code = NM_DBLCLK;
    SendMessageW(h, WM_NOTIFY, 10, (LPARAM)&click);
    CHECK(ListView_GetItemCount(grid) == 1);
    app.doc.instance++;
    dialog_press(h, 19);
    return IDOK;
}

static void search_state_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    Json *p = plan(), *item = create(p, "annotations", level_id());
    setstr(item, "kind", "text");
    setstr(item, "text", "Before");
    setpt(item, "at", v(45, 20));
    int step = app.doc.current;
    unsigned instance = app.doc.instance;
    expect_step((DialogStep){233, L"Find and Replace Text", NULL, stale_search_plan});
    command(NOTE_FIND);
    CHECK(app.doc.instance == instance + 1 && is(item, "text", "Before"));
    app.doc.instance = instance;
    expect_step((DialogStep){233, L"Find and Replace Text", NULL, stale_search_item});
    command(NOTE_FIND);
    CHECK(app.doc.current == step && !selection_count() && count(get(p, "annotations")) == 0);
    command(NEW_PLAN);
    check_ui_idle();
}

static int find_upstairs_test(HWND h) {
    HWND grid = GetDlgItem(h, 10);
    CHECK(SetDlgItemTextW(h, 11, L"pantry"));
    SendMessageW(h, WM_TIMER, 1, 0);
    CHECK(ListView_GetItemCount(grid) == 1 && grid_row(h, L"Field", L"label") == 0);
    SendDlgItemMessageW(h, 16, BM_CLICK, 0, 0);
    CHECK(!ListView_GetItemCount(grid));
    SendDlgItemMessageW(h, 15, BM_CLICK, 0, 0);
    CHECK(ListView_GetItemCount(grid) == 1 && grid_row(h, L"Field", L"text") == 0);
    CHECK(!IsWindowEnabled(GetDlgItem(h, 18)));
    ListView_SetItemState(grid, 0, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
    dialog_press(h, 18);
    return IDOK;
}
static int replace_many_test(HWND h) {
    CHECK(SetDlgItemTextW(h, 11, L"A.B") && SetDlgItemTextW(h, 12, L"$1"));
    SendDlgItemMessageW(h, 15, BM_CLICK, 0, 0);
    CHECK(ListView_GetItemCount(GetDlgItem(h, 10)) == 200);
    wchar_t msg[256];
    CHECK(GetDlgItemTextW(h, 17, msg, COUNT(msg)) && wcsstr(msg, L"412 matches") &&
          wcsstr(msg, L"first 200 fields"));
    dialog_press(h, 19);
    return IDOK;
}
static void plan_text_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    Json *p = plan(), *next = new_floor(p, 1, NULL, NULL);
    CHECK(next && app.level == 0);
    CHECK(wall_add(p, id(floor_data()), v(0, 0), v(180, 0), 6, "wall"));
    Json *w = at(get(p, "walls"), 0);
    setstr(w, "label", "Walk-in pantry");
    setstr(w, "description", "A.B, A.B");
    setstr(next, "name", "A.B upper");
    Json *tag = create(p, "annotations", id(next));
    setstr(tag, "kind", "text");
    setstr(tag, "text", "Pantry shelf");
    setpt(tag, "at", v(300, 220));
    for (int i = 0; i < 205; i++) {
        Json *o = create(p, "annotations", i % 2 ? level_id() : id(next));
        setstr(o, "kind", "text");
        setstr(o, "text", "A.B a.b axb");
        setpt(o, "at", v(i * 36., 360));
    }
    changed(true);
    int step = app.doc.current;
    expect_step((DialogStep){233, NULL, NULL, find_upstairs_test});
    command(NOTE_FIND);
    CHECK(app.level == 1 && app.sel == tag && selection_count() == 1 && app.doc.current == step);
    expect_step((DialogStep){233, NULL, NULL, replace_many_test});
    expect_prompt(L"HomeCraft", L"Replaced 412 occurrences", IDOK);
    command(NOTE_FIND);
    CHECK(app.doc.current == step + 1 && is(w, "description", "$1, $1") && is(next, "name", "A.B upper"));
    Json *notes = get(p, "annotations");
    for (int i = 1; i < count(notes); i++)
        CHECK(is(at(notes, i), "text", "$1 $1 axb"));
    command(UNDO);
    CHECK(is(at(get(plan(), "walls"), 0), "description", "A.B, A.B"));
    CHECK(is(at(get(plan(), "annotations"), 205), "text", "A.B a.b axb"));
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}

static int edit_default_style(HWND h) {
    CHECK(!GetDlgItem(h, 308));
    check_dimension(h, 1, 6);
    inspector_change(h, 1, L"7 1/2 in");
    CHECK(!IsWindowEnabled(GetDlgItem(h, 307)));
    inspector_check(h, 6, true);
    CHECK(IsWindowEnabled(GetDlgItem(h, 307)));
    inspector_change(h, 7, L"#c1d2e3");
    return IDOK;
}
static int copy_title_style(HWND h) {
    check_control_text(h, 300, L"Title copy");
    CHECK(IsDlgButtonChecked(h, 302) == BST_CHECKED);
    inspector_change(h, 0, L"Default");
    wchar_t msg[256];
    CHECK(GetDlgItemTextW(h, 13, msg, COUNT(msg)) && wcsstr(msg, L"unique name"));
    inspector_change(h, 0, L"   Heading   ");
    CHECK(!GetDlgItemTextW(h, 13, msg, COUNT(msg)));
    inspector_check(h, 6, true);
    return IDOK;
}
static int remove_heading(HWND h) {
    check_control_text(h, 300, L"Heading");
    inspector_check(h, 8, true);
    return IDOK;
}
static int add_note_type(HWND h) {
    check_combo_value(h, 1, L"Hexagon");
    inspector_change(h, 0, L"  Permit  ");
    inspector_choose(h, 1, L"Box");
    return IDOK;
}
static int used_note_type(HWND h) {
    inspector_check(h, 2, true);
    wchar_t msg[256];
    CHECK(GetDlgItemTextW(h, 13, msg, COUNT(msg)) && wcsstr(msg, L"Change their type first"));
    inspector_check(h, 2, false);
    CHECK(!GetDlgItemTextW(h, 13, msg, COUNT(msg)));
    return IDCANCEL;
}
static int remove_note_type(HWND h) {
    inspector_check(h, 2, true);
    return IDOK;
}
static int remembered_heading(HWND h) {
    CHECK(SendDlgItemMessageW(h, 11, LB_GETCURSEL, 0, 0) == 5);
    return 6;
}
static int remembered_type(HWND h) {
    CHECK(SendDlgItemMessageW(h, 11, LB_GETCURSEL, 0, 0) == 4);
    return 5;
}
static int first_note_entry(HWND h) {
    CHECK(SendDlgItemMessageW(h, 11, LB_GETCURSEL, 0, 0) == 1);
    return 0;
}
static void note_style_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    Json *p = plan();
    setstr(app.prefs, "annoEditTextStyle", "another-plan");
    expect_step((DialogStep){206, L"Text Styles", NULL, first_note_entry});
    command(NOTE_STYLES);
    expect_choice(L"Text Styles", L"Default");
    expect_inspector(L"Text Styles", edit_default_style);
    command(NOTE_STYLES);
    Json *entry = find_id(note_styles(p), "default");
    CHECK(num(entry, "size") == 7.5 && is(entry, "fill", "#c1d2e3"));
    expect_choice(L"Text Styles", L"Copy a text style...");
    expect_choice(L"Copy Text Style", L"Title");
    expect_inspector(L"Text Styles", copy_title_style);
    command(NOTE_STYLES);
    Json *heading = at(note_styles(p), 4);
    CHECK(is(heading, "name", "Heading") && flag(heading, "bold") && is(heading, "fill", "#ffffff") &&
          num(heading, "size") == 12);
    CHECK(!SAME(id(heading), "title") && !get(heading, "_fill"));
    expect_choice(L"Text Styles", L"Restore Standard Styles");
    command(NOTE_STYLES);
    entry = find_id(note_styles(p), "default");
    heading = at(note_styles(p), 4);
    CHECK(num(entry, "size") == 6 && !get(entry, "fill") && is(heading, "name", "Heading"));
    Json *note = create(p, "annotations", level_id());
    setstr(note, "kind", "text");
    setstr(note, "text", "Main title");
    setstr(note, "style", id(heading));
    setpt(note, "at", v(40, 40));
    Json *defaults = ensure(settings(p), "textDefaults", OBJECT);
    setstr(defaults, "style", id(heading));
    changed(true);
    CHECK(is(app.prefs, "annoEditTextStyle", id(heading)));
    expect_step((DialogStep){206, L"Text Styles", NULL, remembered_heading});
    expect_inspector(L"Text Styles", remove_heading);
    command(NOTE_STYLES);
    CHECK(count(note_styles(p)) == 4 && is(note, "style", "default") && is(defaults, "style", "default"));
    CHECK(is(app.prefs, "annoEditTextStyle", "default"));
    expect_choice(L"Note Types", L"Add a note type");
    expect_inspector(L"Note Types", add_note_type);
    command(NOTE_TYPES);
    Json *permit = at(note_types(p), 3);
    CHECK(is(permit, "name", "Permit") && is(permit, "shape", "box"));
    Json *flag0 = create(p, "annotations", level_id());
    setstr(flag0, "kind", "note");
    setstr(flag0, "type", id(permit));
    setstr(flag0, "text", "Permit required");
    setpt(flag0, "at", v(160, 60));
    changed(true);
    int step = app.doc.current;
    CHECK(is(app.prefs, "annoEditNoteType", id(permit)));
    expect_step((DialogStep){206, L"Note Types", NULL, remembered_type});
    expect_inspector(L"Note Types", used_note_type);
    command(NOTE_TYPES);
    CHECK(app.doc.current == step && is(flag0, "type", id(permit)));
    setstr(flag0, "type", "general");
    changed(true);
    expect_choice(L"Note Types", L"Permit");
    expect_inspector(L"Note Types", remove_note_type);
    command(NOTE_TYPES);
    CHECK(count(note_types(p)) == 3);
    CHECK(is(app.prefs, "annoEditNoteType", id(at(note_types(p), 0))));
    expect_step((DialogStep){206, L"Note Types", NULL, first_note_entry});
    command(NOTE_TYPES);
    command(UNDO);
    CHECK(count(note_types(plan())) == 4);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static bool printed_text(HENHMETAFILE file, const wchar_t *want) {
    UINT bytes = GetEnhMetaFileBits(file, 0, NULL);
    CHECK(bytes > 0 && bytes < 64u * 1024u * 1024u);
    BYTE *bits = resize(NULL, bytes);
    CHECK(GetEnhMetaFileBits(file, bytes, bits) == bytes);
    bool found = false;
    for (UINT pos = 0; pos + sizeof(EMR) <= bytes;) {
        EMR *record = (EMR *)(bits + pos);
        CHECK(record->nSize >= sizeof(EMR) && record->nSize <= bytes - pos);
        if (record->iType == EMR_EXTTEXTOUTW) {
            EMRTEXT *text0 = &((EMREXTTEXTOUTW *)record)->emrtext;
            CHECK(text0->offString <= record->nSize &&
                  text0->nChars <= (record->nSize - text0->offString) / sizeof(wchar_t));
            if (text0->nChars == wcslen(want) &&
                !memcmp(bits + pos + text0->offString, want, text0->nChars * sizeof *want)) {
                found = true;
                break;
            }
        }
        pos += record->nSize;
    }
    free(bits);
    return found;
}
static void verify_table_page(HENHMETAFILE page0, int i) {
    CHECK(i >= 0 && i < 4);
    CHECK(printed_text(page0, L"Name") && printed_text(page0, i < 2 ? L"One" : L"Three"));
    CHECK(!printed_text(page0, i < 2 ? L"Three" : L"One"));
    CHECK(printed_text(page0, i % 2 ? L"Row 4" : L"Row 1"));
    CHECK(!printed_text(page0, i % 2 ? L"Row 1" : L"Row 4"));
    CHECK(printed_text(page0, i < 2 ? L"B2" : L"D4"));
}
static const PrintArea letter_area = {1020, 1320, 120, 120, 1020, 1320, 0, 0};
static void insulation_status(HWND h, const wchar_t *want) {
    wchar_t msg[300];
    GetDlgItemTextW(h, 30, msg, COUNT(msg));
    if (!wcsstr(msg, want)) {
        fwprintf(stderr, L"FAILED insulation status '%ls', wanted '%ls'\n", msg, want);
        exit(1);
    }
}
static void insulation_result(HWND h, int id0, const wchar_t *want) {
    wchar_t msg[300];
    GetDlgItemTextW(h, id0, msg, COUNT(msg));
    if (!wcsstr(msg, want)) {
        fwprintf(stderr, L"FAILED insulation field %d '%ls', wanted '%ls'\n", id0, msg, want);
        exit(1);
    }
}
static int insulation_wall_choice(HWND h) {
    // The selected wall comes first, whatever order the plan uses.
    dialog_pick(h, 11, 0);
    wchar_t row[300];
    CHECK(SendDlgItemMessageW(h, 11, LB_GETTEXT, 0, (LPARAM)row) > 0 && wcsstr(row, L"Siding-6"));
    return 1;
}
static int insulation_siding(HWND h) {
    insulation_result(h, 10, L"Lap Siding");
    CHECK(!IsWindowEnabled(GetDlgItem(h, 15)) && !IsWindowEnabled(GetDlgItem(h, 18)));
    combo_select(h, 14, 1);
    CHECK(SetDlgItemTextW(h, 15, L"many"));
    dialog_press(h, IDOK);
    insulation_result(h, 20, L"Enter an insulating value.");
    CHECK(SetDlgItemTextW(h, 15, L"0.62"));
    dialog_press(h, IDOK);
    return IDOK;
}
static int insulation_batt(HWND h) {
    insulation_result(h, 10, L"2x6 Studs");
    insulation_result(h, 13, L"5 1/2\"");
    CHECK(IsWindowEnabled(GetDlgItem(h, 18)) && IsDlgButtonChecked(h, 16));
    combo_select(h, 14, 1);
    CHECK(SetDlgItemTextW(h, 15, L"R-22"));
    dialog_press(h, IDOK);
    return IDOK;
}
static bool insulation_copy(const char *s) {
    CHECK(strstr(s, "WALL INSULATION: Test wall") && strstr(s, "Effective\t2.99\t17.0"));
    CHECK(strstr(s, "not a code compliance finding") && strstr(s, "R-3 below your target."));
    return true;
}
static void insulation_page(HENHMETAFILE sheet, int page_number) {
    CHECK(!page_number && printed_text(sheet, L"Lap Siding") && printed_text(sheet, L"17.0"));
}
static int insulation_session(HWND h) {
    HWND grid = GetDlgItem(h, 10);
    CHECK(SendDlgItemMessageW(h, 12, CB_GETCOUNT, 0, 0) > 18);
    combo_select(h, 12, 1);
    insulation_result(h, 11, L"2x4 wall, R-12, 16 in");
    insulation_result(h, 24, L"Isothermal planes");
    // Every control recalculates, and a wrong framing type is explained.
    combo_select(h, 13, 1);
    insulation_result(h, 15, L"19");
    dialog_press(h, 22);
    dialog_press(h, 21);
    int n = ListView_GetItemCount(grid);
    dialog_press(h, 20);
    CHECK(ListView_GetItemCount(grid) == n - 1);
    dialog_press(h, 23);
    CHECK(ListView_GetItemCount(grid) == 6 && !IsWindowEnabled(GetDlgItem(h, 33)));
    CHECK(!IsWindowEnabled(GetDlgItem(h, 34)) && !IsWindowEnabled(GetDlgItem(h, 37)));
    insulation_status(h, L"Needs a value: Lap Siding; 2x6 Studs");
    CHECK(ListView_GetNextItem(grid, -1, LVNI_SELECTED) == 1);
    dialog_press(h, 19);
    insulation_status(h, L"Needs a value: 2x6 Studs");
    ListView_SetItemState(grid, 1, 0, LVIS_SELECTED);
    ListView_SetItemState(grid, 3, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
    dialog_press(h, 19);
    insulation_result(h, 25, L"2.99");
    insulation_result(h, 26, L"17.0");
    CHECK(SetDlgItemTextW(h, 28, L"20"));
    insulation_result(h, 29, L"R-3 below your target.");
    combo_select(h, 17, 1);
    insulation_result(h, 28, L"3.522");
    insulation_result(h, 29, L"RSI 0.53 below your target.");
    insulation_result(h, 27, L"0.334");
    combo_select(h, 17, 0);
    insulation_result(h, 27, L"0.059");
    // A half-typed percentage hides the old result.
    SendDlgItemMessageW(h, 16, BM_SETCHECK, BST_CHECKED, 0);
    dialog_press(h, 16);
    CHECK(SetDlgItemTextW(h, 15, L"230"));
    insulation_status(h, L"from 0 to 100");
    CHECK(!IsWindowEnabled(GetDlgItem(h, 33)) && !GetWindowTextLengthW(GetDlgItem(h, 25)));
    CHECK(SetDlgItemTextW(h, 15, L"100"));
    CHECK(IsWindowEnabled(GetDlgItem(h, 33)));
    SendDlgItemMessageW(h, 16, BM_SETCHECK, BST_UNCHECKED, 0);
    dialog_press(h, 16);
    insulation_result(h, 15, L"23");
    insulation_result(h, 25, L"2.99");
    CHECK(SetDlgItemTextW(h, 11, L"Test wall"));
    int start = app.doc.current;
    verify_copy = insulation_copy;
    dialog_press(h, 34);
    insulation_status(h, L"Copied.");
    print_test = (PrintTest){L"Drawings", letter_area, 0, insulation_page};
    dialog_press(h, 35);
    CHECK(print_test.pages == 1);
    dialog_press(h, 36);
    insulation_status(h, L"PDF saved.");
    CHECK(app.doc.current == start);
    dialog_press(h, 31);
    insulation_status(h, L"Saved in this plan.");
    CHECK(app.doc.current == start + 1);
    dialog_press(h, 33);
    insulation_status(h, L"Attached.");
    CHECK(app.doc.current == start + 2);
    dialog_press(h, 37);
    insulation_status(h, L"Note added");
    CHECK(app.doc.current == start + 3);
    SendMessageW(h, WM_COMMAND, IDCANCEL, 0);
    return IDCANCEL;
}
static int insulation_delete_choice(HWND h) {
    dialog_pick(h, 11, 0);
    dialog_press(h, 13);
    return 1;
}
static int insulation_saved_session(HWND h) {
    dialog_press(h, 32);
    insulation_result(h, 11, L"Test wall");
    insulation_result(h, 28, L"20");
    insulation_result(h, 26, L"17.0");
    dialog_press(h, 32);
    insulation_status(h, L"Deleted from this plan.");
    dialog_press(h, 33);
    insulation_status(h, L"Result removed");
    // Edits outside this window stop every later change to the plan.
    setstr(settings(plan()), "note", "changed elsewhere");
    changed(true);
    int step = app.doc.current;
    dialog_press(h, 31);
    insulation_status(h, L"The plan changed");
    CHECK(app.doc.current == step);
    CHECK(SetDlgItemTextW(h, 11, L"Renamed"));
    SendMessageW(h, WM_COMMAND, IDCANCEL, 0);
    return IDCANCEL;
}
static int insulation_wall_line(HWND h) {
    inspector_page(h, L"Wall type");
    HWND box = NULL;
    bool found = false;
    while ((box = FindWindowExW(h, box, NULL, NULL)) != NULL) {
        wchar_t s[300];
        GetWindowTextW(box, s, COUNT(s));
        found |= wcsstr(s, L"Effective R-17.0 (RSI 2.99)") != NULL;
    }
    CHECK(found);
    return IDCANCEL;
}
static void insulation_commands(const wchar_t *dir) {
    command(NEW_PLAN);
    Json *w = wall_add(plan(), level_id(), v(0, 0), v(200, 0), 7.1875, "wall");
    CHECK(w);
    setstr(w, "typeId", "siding-6");
    unset(w, "typeAuto");
    changed(true);
    select_one(w);
    int start = app.doc.current, tool = command_id("tools.wallInsulation");
    wchar_t pdf[1024], house[1024];
    swprintf(pdf, COUNT(pdf), L"%ls\\Insulation.pdf", dir);
    swprintf(house, COUNT(house), L"%ls\\Insulation.house", dir);
    expect_step((DialogStep){251, L"Wall Insulation Calculator", NULL, insulation_session});
    expect_prompt(L"Wall Insulation Calculator", L"Replace the layers", IDYES);
    expect_step((DialogStep){206, L"Use Wall Layers", NULL, insulation_wall_choice});
    expect_step((DialogStep){252, L"Wall Insulation Layer", NULL, insulation_siding});
    expect_step((DialogStep){252, L"Wall Insulation Layer", NULL, insulation_batt});
    expect_file(true, L"pdf", pdf);
    expect_choice(L"Attach Result to Wall Type", L"Siding-6");
    command(tool);
    check_ui_idle();
    CHECK(DeleteFileW(pdf) && app.doc.current == start + 3);
    Json *saved = get(settings(plan()), "insulationAssemblies");
    Json *kind = find_id(get(plan(), "wallTypes"), "siding-6"), *result = get(kind, "insulation");
    CHECK(count(saved) == 1 && is(at(saved, 0), "name", "Test wall"));
    CHECK(fabs(num(result, "effective") - 2.99429) < 1e-4 && count(get(result, "layers")) == 6);
    Json *notes = get(plan(), "annotations");
    CHECK(count(notes) == 1 && is(at(notes, 0), "kind", "text"));
    CHECK(strstr(text(at(notes, 0), "text"), "Effective R-17.0 (RSI 2.99)"));
    command(UNDO);
    CHECK(!count(get(plan(), "annotations")));
    command(UNDO);
    CHECK(!get(find_id(get(plan(), "wallTypes"), "siding-6"), "insulation"));
    command(UNDO);
    CHECK(!get(settings(plan()), "insulationAssemblies") && app.doc.current == start);
    for (int i = 0; i < 3; i++)
        command(REDO);
    wcscpy(app.path, house);
    command(SAVE_PLAN);
    Json *file = read_plan(house);
    CHECK(count(get(settings(file), "insulationAssemblies")) == 1);
    CHECK(num(get(find_id(get(file, "wallTypes"), "siding-6"), "insulation"), "effective") > 2.9);
    drop(file);
    CHECK(DeleteFileW(house));
    select_one(at(get(plan(), "walls"), 0));
    expect_inspector(L"Wall", insulation_wall_line);
    command(SPEC);
    expect_step((DialogStep){251, L"Wall Insulation Calculator", NULL, insulation_saved_session});
    expect_choice(L"Saved Assemblies", L"Test wall");
    expect_step((DialogStep){206, L"Saved Assemblies", NULL, insulation_delete_choice});
    expect_prompt(L"Wall Insulation Calculator", L"Delete this saved assembly", IDYES);
    expect_step((DialogStep){206, L"Attach Result to Wall Type", NULL, insulation_delete_choice});
    expect_prompt(L"Wall Insulation Calculator", L"Close without saving", IDYES);
    command(tool);
    check_ui_idle();
    CHECK(!get(settings(plan()), "insulationAssemblies"));
    CHECK(!get(find_id(get(plan(), "wallTypes"), "siding-6"), "insulation"));
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static const wchar_t *expected_view_title;
static void verify_view_title(HENHMETAFILE sheet, int page_number) {
    CHECK(!page_number && printed_text(sheet, expected_view_title));
}
static void print_view_title(Json *layout, const wchar_t *expected) {
    int first = 0;
    expected_view_title = expected;
    print_test = (PrintTest){L"Drawings", letter_area, 0, verify_view_title};
    CHECK(print_pages(app.main, layout, &first, 1, false, (SheetStyle){0}) && print_test.pages == 1);
    expected_view_title = NULL;
}
static bool redline_pdf(const wchar_t *path, const char *words) {
    char pdf[2048];
    snprintf(pdf, sizeof pdf, "%%PDF-1.4\n"
        "1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n"
        "2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1/MediaBox[0 0 792 612]>>endobj\n"
        "3 0 obj<</Type/Page/Parent 2 0 R/Annots[4 0 R 5 0 R]>>endobj\n"
        "4 0 obj<</Subtype/Line/NM(one)/T(Reviewer)/C[1 0 0]/L[72 72 300 72]/Rect[72 60 300 80]>>endobj\n"
        "5 0 obj<</Subtype/FreeText/NM(two)/T(Reviewer)/DA(1 0 0 rg /Helv 14 Tf)/Contents(%s)"
        "/Rect[300 300 460 340]>>endobj\n"
        "trailer<</Root 1 0 R>>\n%%%%EOF\n", words);
    return save_bytes(path, pdf);
}
static void redline_row(HWND h, int row) {
    HWND list = GetDlgItem(h, 14);
    ListView_SetItemState(list, row, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
    CHECK(ListView_GetNextItem(list, -1, LVNI_SELECTED) == row);
}
static Json *redline_file(void) {
    return at(get(get(plan(), "redlines"), "files"), 0);
}
static int import_redlines(HWND h) {
    CHECK(!IsWindowEnabled(GetDlgItem(h, IDOK)) && !IsWindowEnabled(GetDlgItem(h, 25)));
    dialog_press(h, 20);
    CHECK(ListView_GetItemCount(GetDlgItem(h, 14)) == 2);
    CHECK(IsWindowEnabled(GetDlgItem(h, IDOK)));
    return IDCANCEL;
}
static int cancel_redline_import(HWND h) {
    dialog_press(h, 20);
    CHECK(ListView_GetItemCount(GetDlgItem(h, 14)) == 0);
    return IDCANCEL;
}
static int redline_details(HWND h) {
    inspector_choose(h, 0, L"In progress");
    inspector_change(h, 1, L"Drafting");
    inspector_change(h, 2, L"Check the header");
    return IDOK;
}
static int track_redlines(HWND h) {
    wchar_t words[400];
    redline_row(h, 0);
    dialog_press(h, 30);
    redline_row(h, 1);
    dialog_press(h, 21);
    GetDlgItemTextW(h, 17, words, COUNT(words));
    CHECK(wcsstr(words, L"1 finished of 2 (50%)") && wcsstr(words, L"in progress 1"));
    GetDlgItemTextW(h, 16, words, COUNT(words));
    CHECK(wcsstr(words, L"Check the header") && wcsstr(words, L"Linked to sheet"));
    CHECK(ComboBox_SetCurSel(GetDlgItem(h, 12), 4) == 4);
    SendMessageW(h, WM_COMMAND, MAKEWPARAM(12, CBN_SELCHANGE), (LPARAM)GetDlgItem(h, 12));
    CHECK(ListView_GetItemCount(GetDlgItem(h, 14)) == 1);
    CHECK(ComboBox_SetCurSel(GetDlgItem(h, 12), 0) == 0);
    SendMessageW(h, WM_COMMAND, MAKEWPARAM(12, CBN_SELCHANGE), (LPARAM)GetDlgItem(h, 12));
    CHECK(SetDlgItemTextW(h, 13, L"move"));
    CHECK(ListView_GetItemCount(GetDlgItem(h, 14)) == 1);
    CHECK(SetDlgItemTextW(h, 13, L""));
    CHECK(ListView_GetItemCount(GetDlgItem(h, 14)) == 2);
    return IDCANCEL;
}
static int update_redlines(HWND h) {
    dialog_press(h, 20);
    CHECK(ListView_GetItemCount(GetDlgItem(h, 14)) == 2);
    dialog_press(h, 25);
    dialog_press(h, 26);
    return IDCANCEL;
}
static int hide_redlines(HWND h) {
    CHECK(IsDlgButtonChecked(h, 27) && !IsDlgButtonChecked(h, 28));
    CheckDlgButton(h, 27, BST_UNCHECKED);
    dialog_press(h, 27);
    CheckDlgButton(h, 28, BST_CHECKED);
    dialog_press(h, 28);
    return IDCANCEL;
}
static int go_to_redline(HWND h) {
    redline_row(h, 1);
    dialog_press(h, IDOK);
    return IDOK;
}
// Paint an owner-drawn picture and count the colors that are not gray.
static int redline_picture(HWND h, int id0) {
    HWND view = GetDlgItem(h, id0);
    DRAWITEMSTRUCT item = {.CtlType = ODT_STATIC, .CtlID = (UINT)id0, .hwndItem = view};
    GetClientRect(view, &item.rcItem);
    HDC screen = GetDC(NULL);
    item.hDC = CreateCompatibleDC(screen);
    HBITMAP picture = CreateCompatibleBitmap(screen, item.rcItem.right, item.rcItem.bottom);
    HGDIOBJ old = SelectObject(item.hDC, picture);
    SendMessageW(h, WM_DRAWITEM, (WPARAM)id0, (LPARAM)&item);
    int red = 0;
    for (int y = 0; y < item.rcItem.bottom; y++)
        for (int x = 0; x < item.rcItem.right; x++) {
            COLORREF c = GetPixel(item.hDC, x, y);
            red += GetRValue(c) > 200 && GetGValue(c) < 90 && GetBValue(c) < 90;
        }
    SelectObject(item.hDC, old);
    DeleteObject(picture);
    DeleteDC(item.hDC);
    ReleaseDC(NULL, screen);
    return red;
}
static int cancel_floor_link(HWND h) {
    CHECK(!IsWindowEnabled(GetDlgItem(h, IDOK)));
    CHECK(redline_picture(h, 10) > 10 && !redline_picture(h, 11));
    dialog_press(h, 15);
    dialog_press(h, 16);
    dialog_press(h, 14);
    return IDCANCEL;
}
static int try_floor_link(HWND h) {
    CHECK(redline_picture(h, 15) > 10);
    dialog_press(h, 23);
    return IDCANCEL;
}
static bool redlines_printed;
static void verify_redline_print(HENHMETAFILE sheet, int page) {
    CHECK(!page && printed_text(sheet, L"Move the wall back") == redlines_printed);
}
static void print_redline_sheet(bool expected) {
    int first = 0;
    redlines_printed = expected;
    print_test = (PrintTest){L"Drawings", letter_area, 0, verify_redline_print};
    CHECK(print_pages(app.main, get(plan(), "layout"), &first, 1, false, (SheetStyle){0}));
}
static void redline_commands(const wchar_t *dir) {
    const int redlines = command_id("cad.redlines");
    command(NEW_PLAN);
    command(SELECT_TOOL);
    Json *walls = plan();
    for (int i = 0; i < 2; i++) {
        Json *wall = create(walls, "walls", level_id());
        setpt(wall, "a", v(0, i * 120));
        setpt(wall, "b", v(240, i * 120));
        setnum(wall, "thickness", 6);
    }
    Json *layout = layout_draft(plan()), *sheet = insert_sheet(layout, 0, NULL, false);
    setstr(sheet, "paper", "letter");
    put(plan(), "layout", layout);
    changed(true);
    char sheet_id[128];
    snprintf(sheet_id, sizeof sheet_id, "%s", text(sheet, "id"));
    wchar_t path[1024], list[1024], saved[1024];
    swprintf(path, COUNT(path), L"%ls\\Review.pdf", dir);
    swprintf(list, COUNT(list), L"%ls\\Corrections.csv", dir);
    swprintf(saved, COUNT(saved), L"%ls\\Redlines.house", dir);

    CHECK(save_bytes(path, "Not a PDF"));
    expect_step((DialogStep){247, L"Redline Manager", NULL, cancel_redline_import});
    expect_file(false, L"pdf", path);
    expect_prompt(L"HomeCraft", L"Review.pdf", IDOK);
    command(redlines);
    CHECK(!get(plan(), "redlines"));

    CHECK(redline_pdf(path, "Move this wall"));
    expect_step((DialogStep){247, L"Redline Manager", NULL, import_redlines});
    expect_file(false, L"pdf", path);
    expect_prompt(L"Redline Manager", L"1 page seems to match", IDYES);
    command(redlines);
    Json *file = redline_file();
    CHECK(is(file, "name", "Review.pdf") && count(get(file, "marks")) == 2);
    CHECK(is(get(at(get(file, "pages"), 0), "link"), "sheet", sheet_id));
    command(UNDO);
    CHECK(!get(plan(), "redlines"));
    command(REDO);
    CHECK(count(get(redline_file(), "marks")) == 2);

    expect_step((DialogStep){247, NULL, NULL, track_redlines});
    expect_inspector(L"Update Task", redline_details);
    command(redlines);
    Json *mark = at(get(redline_file(), "marks"), 1);
    CHECK(is(mark, "status", "progress") && is(mark, "assignee", "Drafting"));
    mark = at(get(redline_file(), "marks"), 0);
    CHECK(is(mark, "status", "done") && strlen(text(mark, "done")) == 10);
    command(UNDO);
    CHECK(!get(at(get(redline_file(), "marks"), 1), "status"));
    CHECK(is(at(get(redline_file(), "marks"), 0), "status", "done"));
    command(REDO);

    // A newer file with other wording keeps the tracking.
    CHECK(redline_pdf(path, "Move the wall back"));
    expect_step((DialogStep){247, NULL, NULL, update_redlines});
    expect_file(false, L"pdf", path);
    expect_file(true, L"csv", list);
    print_test = (PrintTest){L"Correction List", letter_area};
    command(redlines);
    CHECK(count(get(get(plan(), "redlines"), "files")) == 1);
    mark = at(get(redline_file(), "marks"), 1);
    CHECK(is(mark, "text", "Move the wall back") && is(mark, "status", "progress"));
    CHECK(print_test.pages >= 1);
    CHECK(DeleteFileW(list));

    print_redline_sheet(false);
    expect_step((DialogStep){247, NULL, NULL, hide_redlines});
    command(redlines);
    CHECK(flag(get(plan(), "redlines"), "hide") && flag(get(plan(), "redlines"), "print"));
    print_redline_sheet(true);

    expect_file(true, L"house", saved);
    command(SAVE_AS);
    CHECK(!dirty(&app.doc));
    command(NEW_PLAN);
    CHECK(!get(plan(), "redlines"));
    expect_file(false, L"house", saved);
    command(OPEN_PLAN);
    mark = at(get(redline_file(), "marks"), 1);
    CHECK(is(mark, "assignee", "Drafting") && flag(get(plan(), "redlines"), "print"));

    expect_step((DialogStep){247, NULL, NULL, go_to_redline});
    command(redlines);
    HWND sheets = workspace_find(SHEETS);
    CHECK(sheets && workspace_active() == sheets);
    command(VIEW_CLOSE);

    // Cancel the two-point window, then follow a floor link.
    wchar_t floor_name[128] = L"";
    MultiByteToWideChar(CP_UTF8, 0, text(at(get(plan(), "levels"), app.level), "name"), -1, floor_name, 100);
    expect_step((DialogStep){247, NULL, NULL, try_floor_link});
    expect_choice(L"Link PDF Page", floor_name);
    expect_step((DialogStep){248, L"Place PDF Page", NULL, cancel_floor_link});
    int step = app.doc.current;
    command(redlines);
    CHECK(app.doc.current == step);
    Json *link = put(at(get(redline_file(), "pages"), 0), "link", node(OBJECT));
    setstr(link, "floor", level_id());
    setnum(link, "scale", 0.5);
    setnum(link, "x", 1000);
    setnum(link, "y", 2000);
    changed(true);
    expect_step((DialogStep){247, NULL, NULL, go_to_redline});
    command(redlines);
    CHECK(app.view == PLAN_VIEW && fabs(app.center.x - 1190) < 1 && fabs(app.center.y - 2146) < 1);
    CHECK(DeleteFileW(path) && DeleteFileW(saved));
    if (dirty(&app.doc))
        expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static void automatic_title_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    Json *layout = layout_draft(plan()), *sheet = insert_sheet(layout, 0, NULL, false);
    Json *block = get(layout, "titleBlock");
    CHECK(sheet && flag(block, "autoTitles"));
    Json *frame = sheet_view(layout, sheet, LY_PLAN, floor_data(), NULL);
    CHECK(frame && is(frame, "title", "First Floor Plan"));
    setstr(frame, "scale", "1:50");
    setstr(frame, "layerSetId", "electrical-plan");
    setstr(block, "projectCondition", "proposed");
    print_view_title(layout, L"Proposed First Floor Electrical Plan    1:50");
    setstr(block, "removeCondition", "electrical");
    setstr(block, "removeScale", "electrical");
    print_view_title(layout, L"First Floor Electrical Plan");
    setstr(block, "removeCondition", "");
    setstr(frame, "layerSetId", "roof-plan");
    setbool(block, "useScaleBar", true);
    setstr(block, "scaleBarChar", "=");
    setnum(block, "scaleBarLength", 4);
    print_view_title(layout, L"Proposed Roof Plan ==== 1:50");
    CHECK(is(frame, "title", "First Floor Plan") && is(frame, "scale", "1:50"));
    setstr(frame, "title", "East canopy");
    setstr(frame, "titleMode", "manual");
    setstr(frame, "scaleMode", "hide");
    print_view_title(layout, L"East canopy");
    CHECK(!dirty(&app.doc));
    drop(layout);
    check_ui_idle();
}
static void printer_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    Json *columns = node(ARRAY), *rows = node(ARRAY);
    const char *titles[] = {"Name", "One", "Two", "Three", "Four"};
    for (int j = 0; j < 5; j++) {
        push(columns, string_value(titles[j]));
        Json *line = push(rows, node(ARRAY));
        char name[32];
        snprintf(name, sizeof name, "Row %d", j + 1);
        push(line, string_value(name));
        for (int k = 0; k < 4; k++) {
            char cell0[16];
            snprintf(cell0, sizeof cell0, "%c%d", 'A' + k, k + 1);
            push(line, string_value(cell0));
        }
    }
    print_test = (PrintTest){L"Wide", {300, 136, 72, 72, 300, 136}, 0, verify_table_page};
    CHECK(print_table(app.main, L"Wide", columns, rows) && print_test.pages == 4);
    drop(columns);
    drop(rows);
    columns = node(ARRAY);
    CHECK(!print_table(app.main, L"Empty", columns, NULL));
    push(columns, string_value("ID"));
    print_test = (PrintTest){L"Single", letter_area};
    CHECK(print_table(app.main, L"Single", columns, NULL) && print_test.pages == 1);
    print_test = (PrintTest){L"Tiny", {20, 20, 600, 600, 20, 20}};
    CHECK(!print_table(app.main, L"Tiny", columns, NULL) && print_test.pages < 0);
    drop(columns);
    Json *layout = node(OBJECT), *s1 = insert_sheet(layout, 0, NULL, false),
         *s2 = insert_sheet(layout, 1, s1, false);
    CHECK(s1 && s2 && count(get(layout, "sheets")) == 2);
    setstr(s1, "paper", "letter");
    setstr(s1, "orientation", "portrait");
    setstr(s2, "paper", "arch-d");
    setstr(s2, "orientation", "landscape");
    int pages[] = {0, 1}, invalid[] = {0, 2};
    CHECK(!print_pages(app.main, layout, invalid, 2, false, (SheetStyle){0}));
    print_test = (PrintTest){L"Drawings", letter_area};
    expect_prompt(L"Print", L"larger than the printer paper", IDOK);
    CHECK(print_pages(app.main, layout, pages, 2, true, (SheetStyle){0}) && print_test.pages == 0);
    print_test = (PrintTest){L"Drawings", {2360, 1560, 288, 144, 2448, 1584, 44, 12}};
    CHECK(print_pages(app.main, layout, pages, 1, true, (SheetStyle){0}) && print_test.pages == 1);
    print_test = (PrintTest){L"Drawings", letter_area};
    CHECK(print_pages(app.main, layout, pages, 2, false, (SheetStyle){PRINT_GRAY, true}) &&
          print_test.pages == 2);
    CHECK(!dirty(&app.doc));
    drop(layout);
    check_ui_idle();
}
static LRESULT CALLBACK reset_during_schedule_fill(HWND list, UINT msg, WPARAM wp, LPARAM lp,
                                                  UINT_PTR token, DWORD_PTR data) {
    if (msg == LVM_DELETEALLITEMS) {
        CHECK(RemoveWindowSubclass(list, reset_during_schedule_fill, token));
        *(bool *)data = true;
        HWND owner = GetParent(list);
        SendMessageW(owner, WM_COMMAND, MAKEWPARAM(15, BN_CLICKED), (LPARAM)GetDlgItem(owner, 15));
    }
    return DefSubclassProc(list, msg, wp, lp);
}
static int nested_schedule_refresh(HWND h) {
    bool nested = false;
    HWND list = GetDlgItem(h, 16);
    int count = ListView_GetItemCount(list);
    CHECK(count > 0 && SetWindowSubclass(list, reset_during_schedule_fill, 352, (DWORD_PTR)&nested));
    dialog_press(h, 11);
    CHECK(nested && ListView_GetItemCount(list) == count);
    CHECK(is(get(get(plan(), "scheduleSpecs"), "wall-schedule"), "title", "Wall test"));
    dialog_press(h, IDOK);
    return IDOK;
}
static int schedule_output_test(HWND h) {
    HWND list = GetDlgItem(h, 16);
    CHECK(ListView_GetItemCount(list) >= 1 && Header_GetItemCount(ListView_GetHeader(list)) >= 3);
    dialog_press(h, 13);
    print_test = (PrintTest){L"", letter_area};
    dialog_press(h, 14);
    CHECK(print_test.pages > 0 && !print_test.name);
    dialog_press(h, 19);
    return 19;
}
static int print_fit_test(HWND h) {
    inspector_page(h, L"Output");
    inspector_choose(h, 0, L"Current page");
    inspector_choose(h, 4, L"Fit to paper");
    render_diagram(h);
    return IDOK;
}
static int place_schedule_test(HWND h) {
    CHECK(ListView_GetItemCount(GetDlgItem(h, 16)) > 0);
    dialog_press(h, 18);
    return 18;
}
static void report_commands(const wchar_t *dir) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    V pts[] = {{0, 0}, {144, 0}, {144, 144}, {0, 144}};
    for (int i = 0; i < 4; i++)
        CHECK(wall_add(plan(), level_id(), pts[i], pts[(i + 1) % 4], 6, "wall"));
    changed(true);
    command(ESTIMATE);
    HWND materials = workspace_find(ESTIMATE);
    CHECK(materials && workspace_active() == materials);
    print_test = (PrintTest){L"", letter_area};
    command(PRINT_PLAN);
    CHECK(print_test.pages > 0 && !print_test.name);
    workspace_close(materials);
    Json *specs = ensure(plan(), "scheduleSpecs", OBJECT);
    CHECK(!get(specs, "wall-schedule"));
    setstr(put(specs, "wall-schedule", node(OBJECT)), "title", "Wall test");
    expect_step((DialogStep){210, L"Schedules", NULL, nested_schedule_refresh});
    command(SCHED_WALL);
    unset(specs, "wall-schedule");
    wchar_t csv[2048];
    swprintf(csv, COUNT(csv), L"%ls\\walls.csv", dir);
    expect_file(true, L"csv", csv);
    expect_step((DialogStep){210, L"Schedules", NULL, schedule_output_test});
    command(SCHED_WALL);
    FILE *file = _wfopen(csv, L"rb");
    CHECK(file && fseek(file, 0, SEEK_END) == 0 && ftell(file) > 128 && fclose(file) == 0 && DeleteFileW(csv));
    HWND sheets = workspace_find(SHEETS);
    CHECK(sheets && workspace_active() == sheets);
    CHECK(count(page_items(0)) >= 1 && is(at(page_items(0), 0), "scheduleId", "wall-schedule"));
    CHECK(show_layout_page(id(page(0))));
    print_test = (PrintTest){L"Drawings", letter_area};
    expect_inspector(L"Print Layout", print_fit_test);
    command(PRINT_PLAN);
    CHECK(print_test.pages == 1 && !print_test.name);
    workspace_close(sheets);
    expect_step((DialogStep){210, L"Schedules", NULL, place_schedule_test});
    command(SCHED_WALL);
    CHECK(app.view == PLAN_VIEW && app.sel == at(get(plan(), "planSchedules"), 0));
    CHECK(is(app.sel, "scheduleId", "wall-schedule"));
    command(UNDO);
    CHECK(!count(get(plan(), "planSchedules")) && page(0));
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}

static void verify_materials_page(HENHMETAFILE page0, int i) {
    CHECK(i == 0);
    CHECK(printed_text(page0, L"General subtotal") && printed_text(page0, L"Framing subtotal"));
    CHECK(printed_text(page0, L"Plaster") && printed_text(page0, L"Blocking"));
    CHECK(printed_text(page0, L"$12.00") && printed_text(page0, L"$15.00"));
    CHECK(printed_text(page0, L"Grand total (USD)") && printed_text(page0, L"$27.00"));
}
static void cost_grid_test(HWND h) {
    HWND list = GetDlgItem(h, 10), header = ListView_GetHeader(list);
    CHECK(Header_GetItemCount(header) == 3);
    HDC dc = CreateEnhMetaFileW(NULL, NULL, NULL, NULL);
    CHECK(dc);
    NMLVCUSTOMDRAW event = {
        .nmcd = {
            .hdr = {list, 10, NM_CUSTOMDRAW}, .dwDrawStage = CDDS_PREPAINT, .hdc = dc, .rc = {0, 30, 720, 56}}};
    CHECK(SendMessageW(h, WM_NOTIFY, 10, (LPARAM)&event) == CDRF_NOTIFYITEMDRAW);
    event.nmcd.dwDrawStage = CDDS_ITEMPREPAINT;
    CHECK(SendMessageW(h, WM_NOTIFY, 10, (LPARAM)&event) == CDRF_NOTIFYPOSTPAINT);
    event.nmcd.dwDrawStage = CDDS_ITEMPOSTPAINT;
    SendMessageW(h, WM_NOTIFY, 10, (LPARAM)&event);
    HENHMETAFILE emf = CloseEnhMetaFile(dc);
    ENHMETAHEADER meta = {0};
    CHECK(emf && GetEnhMetaFileHeader(emf, sizeof meta, &meta) && meta.nRecords >= 10);
    CHECK(DeleteEnhMetaFile(emf));
    int order[] = {1, 0, 2};
    CHECK(ListView_SetColumnOrderArray(list, 3, order));
    NMHEADERW drag = {.hdr = {header, 0, HDN_ENDDRAG}, .iItem = 1};
    SendMessageW(h, WM_NOTIFY, 0, (LPARAM)&drag);
    MSG m;
    CHECK(PeekMessageW(&m, h, WM_COMMAND, WM_COMMAND, PM_REMOVE) && m.wParam == 31);
    DispatchMessageW(&m);
    CHECK(grid_column(h, L"Description") == 0 && grid_column(h, L"Category") == 1);
    CHECK(is(at(property(app.prefs, "estimatingListSpec.columns"), 0), "id", "item"));
}
static void price_print_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    Json *saved = copy(get(app.prefs, "estimatingListSpec")), *prefs = copy(get(app.prefs, "estimatingList"));
    Json *spec = put(app.prefs, "estimatingListSpec", node(OBJECT));
    setbool(put(app.prefs, "estimatingList", node(OBJECT)), "group", true);
    Json *cols = put(spec, "columns", node(ARRAY));
    const char *ids[] = {"category", "item", "total"};
    for (int i = 0; i < 3; i++)
        setstr(push(cols, node(OBJECT)), "id", ids[i]);
    push(put(spec, "hiddenCategories", node(ARRAY)), string_value("Framing"));
    setbool(put(spec, "grid", node(OBJECT)), "vertical", true);
    for (int i = 0; i < 2; i++) {
        Json *line = create(plan(), "materialsListRows", level_id());
        setstr(line, "category", i ? "Framing" : "General");
        setstr(line, "description", i ? "Blocking" : "Plaster");
        setnum(line, "qty", 3);
        setstr(line, "unit", "ea");
        setnum(line, "unitCost", 4 + i);
    }
    setnum(ensure(plan(), "estimateSettings", OBJECT), "taxRate", 0);
    changed(true);
    command(ESTIMATE);
    HWND h = workspace_find(ESTIMATE);
    CHECK(h && ListView_GetItemCount(GetDlgItem(h, 10)) == 1 && grid_row(h, L"Description", L"Plaster") == 0);
    cost_grid_test(h);
    print_test = (PrintTest){L"Materials List", letter_area, 0, verify_materials_page};
    command(PRINT_PLAN);
    CHECK(print_test.pages == 1 && !print_test.name);
    workspace_close(h);
    if (saved)
        put(app.prefs, "estimatingListSpec", saved);
    else
        unset(app.prefs, "estimatingListSpec");
    if (prefs)
        put(app.prefs, "estimatingList", prefs);
    else
        unset(app.prefs, "estimatingList");
    CHECK(preferences_save());
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static int check_rear_link(HWND h) {
    int current = ListBox_GetCurSel(GetDlgItem(h, 11));
    CHECK(current == 1);
    return 0;
}
static int move_layout_floors(HWND h) {
    inspector_page(h, L"Item");
    check_combo_value(h, 3, L"Floor 2");
    /* Same content and history step, different addresses. Both the
       choices and the old title must survive replacing the floor list. */
    Json *levels = get(plan(), "levels");
    uint64_t stamp = json_stamp(0, plan());
    Json *replacement = copy(levels);
    CHECK(replacement && replacement != levels);
    put(plan(), "levels", replacement);
    CHECK(json_stamp(0, plan()) == stamp);
    inspector_choose(h, 3, L"Floor 1");
    return IDOK;
}
static int pick_saved_elevation(HWND h) {
    inspector_page(h, L"Item");
    check_combo_value(h, 3, L"Rear elevation");
    inspector_change(h, 0, L"Main street");
    inspector_choose(h, 3, L"Saved view: Front section");
    return IDOK;
}
static int detach_saved_view(HWND h) {
    inspector_page(h, L"Item");
    check_combo_value(h, 3, L"Saved view: Lawn");
    inspector_choose(h, 3, L"Captured view");
    return IDOK;
}
static void select_drawing(HWND sheets, int index) {
    HWND list = GetDlgItem(sheets, 11);
    CHECK(ListBox_SetSel(list, FALSE, -1) != LB_ERR);
    CHECK(ListBox_SetSel(list, TRUE, index) != LB_ERR);
    SendMessageW(sheets, WM_COMMAND, MAKEWPARAM(11, LBN_SELCHANGE), (LPARAM)list);
}
static void relink_commands(void) {
    command(NEW_PLAN);
    Json *l = add_level(plan(), NULL, false);
    CHECK(l && wall_add(plan(), id(l), v(200, 60), v(300, 60), 5, "wall"));
    CHECK(wall_add(plan(), level_id(), v(0, 0), v(120, 0), 5, "wall"));
    Json *cam = create(plan(), "cameras", level_id());
    capture_camera(cam);
    setstr(cam, "name", "Lawn");
    Json *cut = create(plan(), "cameras", level_id());
    setstr(cut, "name", "Front section");
    setstr(cut, "kind", "orthographic");
    setstr(cut, "view", "elevation");
    camera_point(cut, "position", v(55, 352), 48);
    camera_point(cut, "target", v(55, 0), 48);
    setnum(cut, "fov", 300);
    Json *layout = layout_draft(plan()), *s = insert_sheet(layout, 0, NULL, false);
    CHECK(sheet_view(layout, s, LY_PLAN, floor_data(), NULL));
    CHECK(sheet_view(layout, s, LY_ELEVATION, NULL, "left"));
    Json *live = sheet_view(layout, s, LY_3D, cam, NULL);
    CHECK(live);
    setstr(live, "imageId", "old");
    setstr(ensure(plan(), "layoutImages", OBJECT), "old", "encoded");
    CHECK(apply_layout(plan(), layout));
    changed(true);
    command(SHEETS);
    HWND sheets = workspace_find(SHEETS), canvas = GetDlgItem(sheets, 25);
    CHECK(canvas);
    select_drawing(sheets, 0);
    expect_choice(L"Choose a View", L"Floor 2");
    choose_popup(canvas, L"Link to a different view");
    CHECK(is(drawing(0), "title", "Second Floor Plan") && is(drawing(0), "levelId", id(l)) &&
          num(drawing(0), "cx") > 200);
    expect_inspector(L"Layout Item", move_layout_floors);
    choose_popup(canvas, L"Properties");
    CHECK(is(drawing(0), "title", "First Floor Plan") && is(drawing(0), "levelId", level_id()));
    select_drawing(sheets, 1);
    expect_choice(NULL, L"Rear elevation");
    choose_popup(canvas, L"Link to a different view");
    CHECK(is(drawing(1), "title", "Rear Elevation") && is(drawing(1), "side", "back"));
    uint64_t before = json_stamp(0, plan());
    expect_step((DialogStep){206, L"Choose a View", NULL, check_rear_link});
    choose_popup(canvas, L"Link to a different view");
    CHECK(json_stamp(0, plan()) == before);
    expect_choice(NULL, L"Rear elevation");
    choose_popup(canvas, L"Link to a different view");
    CHECK(json_stamp(0, plan()) == before);
    expect_inspector(L"Layout Item", pick_saved_elevation);
    choose_popup(canvas, L"Properties");
    CHECK(is(drawing(1), "cameraId", id(cut)) && !get(drawing(1), "side") && get(drawing(1), "pose"));
    CHECK(is(drawing(1), "title", "Main street") && !get(drawing(1), "_sourceView"));
    expect_choice(NULL, L"Right elevation");
    choose_popup(canvas, L"Link to a different view");
    CHECK(is(drawing(1), "title", "Main street") && !get(drawing(1), "pose") && !get(drawing(1), "cameraId") &&
          is(drawing(1), "side", "right"));
    select_drawing(sheets, 2);
    expect_inspector(L"Layout Item", detach_saved_view);
    choose_popup(canvas, L"Properties");
    CHECK(!get(drawing(2), "cameraId") && get(drawing(2), "pose") && get(drawing(2), "imageId"));
    expect_choice(NULL, L"Current 3D view");
    choose_popup(canvas, L"Link to a different view");
    CHECK(!get(drawing(2), "cameraId") && get(drawing(2), "pose") && !get(drawing(2), "imageId"));
    CHECK(!count(get(plan(), "layoutImages")));
    command(UNDO);
    CHECK(is(drawing(2), "imageId", "old") && is(get(plan(), "layoutImages"), "old", "encoded"));
    command(UNDO);
    CHECK(is(drawing(2), "title", "Lawn") && get(drawing(2), "cameraId"));
    command(REDO);
    command(REDO);
    CHECK(!count(get(plan(), "layoutImages")) && !get(drawing(2), "cameraId"));
    select_drawing(sheets, 2);
    expect_choice(NULL, L"Saved view: Lawn");
    choose_popup(canvas, L"Link to a different view");
    CHECK(is(drawing(2), "title", "Lawn") && get(drawing(2), "cameraId"));
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static int inspect_new_photo(HWND h) {
    inspector_page(h, L"General");
    check_control_text(h, 300, L"Cedar board");
    check_control_text(h, 301, L"Imported");
    check_control_text(h, 302, L"#204060");
    inspector_page(h, L"Texture");
    check_combo_value(h, 0, L"Cedar board");
    check_dimension(h, 1, 48);
    check_dimension(h, 2, 96);
    inspector_change(h, 2, L"72 in");
    check_dimension(h, 1, 36);
    inspector_page(h, L"Image");
    CHECK(IsWindowEnabled(GetDlgItem(h, 301)));
    return IDOK;
}
static void change_during_texture_pick(void) {
    setstr(plan(), "duringTexturePick", "keep");
}
static int browse_stale_test(HWND h) {
    inspector_page(h, L"Image");
    before_file_answer = change_during_texture_pick;
    dialog_press(h, 300);
    CHECK(!before_file_answer && !IsWindowEnabled(GetDlgItem(h, 301)));
    return IDOK;
}
static int browse_cancel_test(HWND h) {
    inspector_page(h, L"Texture");
    inspector_choose(h, 0, L"Brick (running bond)");
    inspector_page(h, L"Image");
    CHECK(!IsWindowEnabled(GetDlgItem(h, 301)));
    dialog_press(h, 300);
    CHECK(IsWindowEnabled(GetDlgItem(h, 301)));
    CHECK(SendDlgItemMessageW(h, 11, LB_FINDSTRINGEXACT, (WPARAM)-1, (LPARAM)L"Texture details") == LB_ERR);
    inspector_page(h, L"Texture");
    check_combo_value(h, 0, L"Cedar board");
    inspector_page(h, L"General");
    check_control_text(h, 300, L"Cedar board");
    return IDCANCEL;
}
static int browse_catalog_test(HWND h) {
    inspector_page(h, L"General");
    inspector_change(h, 0, L"Garden finish");
    inspector_page(h, L"Image");
    dialog_press(h, 300);
    dialog_press(h, 302);
    CHECK(count(get(app.catalog, "customMaterials")) == 1 && count(get(app.catalog, "textures")) == 1);
    dialog_press(h, 302);
    CHECK(count(get(app.catalog, "customMaterials")) == 1 && count(get(app.catalog, "textures")) == 1);
    return IDCANCEL;
}
static int import_solid_test(HWND h) {
    inspector_page(h, L"Texture");
    inspector_choose(h, 0, L"Solid color");
    inspector_page(h, L"Image");
    CHECK(!IsWindowEnabled(GetDlgItem(h, 301)));
    return IDOK;
}
static void change_during_catalog_removal(void) {
    setstr(at(get(app.catalog, "customMaterials"), 0), "duringPrompt", "keep");
}
static int change_during_catalog_folder(HWND h) {
    inspector_page(h, L"Materials");
    inspector_change(h, 0, L"Old folder");
    setstr(app.catalog, "duringFolder", "independent catalog change");
    return IDOK;
}
static int choose_catalog_folder(HWND h) {
    inspector_page(h, L"Materials");
    inspector_change(h, 0, L"Garage");
    return IDOK;
}
static void texture_commands(const wchar_t *dir) {
    command(NEW_PLAN);
    wchar_t path[1024];
    swprintf(path, COUNT(path), L"%ls\\cedar__board.svg", dir);
    CHECK(save_bytes(path, "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"32\" height=\"64\"><path "
                           "fill=\"#204060\" d=\"M0 0H32V64H0Z\"/></svg>"));
    Json *prior = copy(app.catalog);
    CHECK(!count(get(app.catalog, "customMaterials")) && !count(get(app.catalog, "textures")));
    uint64_t stamp = json_stamp(0, plan());
    expect_file(false, L"png", NULL);
    command(MAT_IMPORT);
    CHECK(json_stamp(0, plan()) == stamp);
    expect_file(false, L"png", path);
    expect_inspector(L"Define Material", browse_stale_test);
    command(MAT_NEW);
    CHECK(is(plan(), "duringTexturePick", "keep"));
    unset(plan(), "duringTexturePick");
    CHECK(!dirty(&app.doc) && json_stamp(0, plan()) == stamp);
    expect_file(false, L"png", path);
    expect_inspector(L"Define Material", browse_cancel_test);
    command(MAT_NEW);
    CHECK(!dirty(&app.doc) && json_stamp(0, plan()) == stamp);
    expect_file(false, L"png", path);
    expect_inspector(L"Define Material", browse_catalog_test);
    command(MAT_NEW);
    CHECK(!dirty(&app.doc) && json_stamp(0, plan()) == stamp);
    Json *disk = read_plan(app.catalog_path);
    CHECK(disk && is(at(get(disk, "customMaterials"), 0), "name", "Garden finish") &&
          count(get(disk, "textures")) == 1);
    drop(disk);
    expect_file(false, L"png", path);
    expect_inspector(L"Define Material", inspect_new_photo);
    command(MAT_IMPORT);
    Json *m = at(get(plan(), "customMaterials"), 0), *asset = at(get(plan(), "textures"), 0);
    CHECK(m && paint_current() == m && is(m, "name", "Cedar board") && is(m, "imageColor", "#204060") &&
          !get(m, "_edit"));
    CHECK(asset && is(asset, "name", "Cedar board") && num(asset, "width") == 36 && num(asset, "height") == 72);
    CHECK(!strncmp(text(m, "texture"), "asset:", 6) && is(asset, "id", text(m, "texture") + 6));
    CHECK(!discard_textures(plan(), false));
    command(UNDO);
    CHECK(!count(get(plan(), "textures")) && !count(get(plan(), "customMaterials")));
    command(REDO);
    CHECK(count(get(plan(), "textures")) == 1 && count(get(plan(), "customMaterials")) == 1);
    m = at(get(plan(), "customMaterials"), 0);
    paint_activate(m);
    uint64_t painted = json_stamp(0, plan());
    Json *first_finish = at(get(app.catalog, "customMaterials"), 0);
    before_prompt_answer = change_during_catalog_removal;
    expect_prompt(L"Delete Material", L"Delete this material", IDYES);
    catalog_item_action(id(first_finish), true);
    CHECK(!before_prompt_answer && count(get(app.catalog, "customMaterials")) == 1);
    CHECK(first_finish == at(get(app.catalog, "customMaterials"), 0) && is(first_finish, "duringPrompt", "keep"));
    unset(first_finish, "duringPrompt");
    expect_inspector(L"Add to User Catalog", change_during_catalog_folder);
    command(MAT_KEEP);
    CHECK(is(app.catalog, "duringFolder", "independent catalog change"));
    CHECK(count(get(app.catalog, "customMaterials")) == 1 && json_stamp(0, plan()) == painted);
    unset(app.catalog, "duringFolder");
    expect_inspector(L"Add to User Catalog", choose_catalog_folder);
    command(MAT_KEEP);
    check_ui_idle();
    CHECK(!app.variant && paint_current() == m && json_stamp(0, plan()) == painted);
    CHECK(count(get(app.catalog, "customMaterials")) == 2);
    CHECK(is(at(get(app.catalog, "customMaterials"), 1), "category", "Garage"));
    CHECK(count(get(app.catalog, "textures")) == 1 &&
          is(at(get(app.catalog, "customMaterials"), 1), "texture",
             text(at(get(app.catalog, "customMaterials"), 0), "texture")));
    expect_inspector(L"Add to User Catalog", choose_catalog_folder);
    command(MAT_KEEP);
    CHECK(count(get(app.catalog, "customMaterials")) == 2);
    setstr(ensure(plan(), "materials", OBJECT), "ground", id(m));
    changed(true);
    expect_inspector(L"Add to User Catalog", choose_catalog_folder);
    command(MAT_LIBRARY);
    CHECK(count(get(app.catalog, "customMaterials")) == 2);
    expect_file(false, L"png", path);
    expect_inspector(NULL, import_solid_test);
    command(MAT_IMPORT);
    CHECK(count(get(plan(), "textures")) == 1 && count(get(plan(), "customMaterials")) == 2);
    CHECK(!get(paint_current(), "texture") && !get(paint_current(), "imageColor"));
    drop(app.catalog);
    app.catalog = prior;
    CHECK(DeleteFileW(app.catalog_path) && DeleteFileW(path));
    paint_activate(catalog_material(plan(), "paint-white"));
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}

static int new_evening_set(HWND h) {
    inspector_page(h, L"Selection");
    CHECK(IsWindowEnabled(GetDlgItem(h, 301)) && !IsWindowEnabled(GetDlgItem(h, 302)));
    check_control_text(h, 301, L"Light Set 1");
    inspector_change(h, 1, L"   Reading    ");
    return IDOK;
}
static int adjust_evening_set(HWND h) {
    inspector_page(h, L"Selection");
    check_control_text(h, 301, L"Light Set 2");
    inspector_choose(h, 0, L"Reading");
    CHECK(!IsWindowEnabled(GetDlgItem(h, 301)) && IsWindowEnabled(GetDlgItem(h, 302)));
    inspector_choose(h, 0, L"New light set");
    CHECK(IsWindowEnabled(GetDlgItem(h, 301)) && !IsWindowEnabled(GetDlgItem(h, 302)));
    inspector_choose(h, 0, L"Reading");
    inspector_check(h, 2, true);
    return IDOK;
}
static void light_set_commands(void) {
    command(NEW_PLAN);
    Json *p = plan(), *items = get(app.lib.data, "items");
    Json *a = new_item(p, floor_data(), get(items, "el-light-track"), v(20, 20), 0);
    Json *b = new_item(p, floor_data(), get(items, "furn-floor-lamp"), v(90, 20), 0);
    Json *c = new_item(p, floor_data(), get(items, "el-light-flush"), v(45, 20), 0);
    Json *d = new_item(p, floor_data(), get(items, "shape-box"), v(160, 20), 0);
    CHECK(a && b && c && d && has_lights(b) && !has_lights(d));
    changed(true);
    select_one(d);
    expect_prompt(L"HomeCraft", L"unlocked lights", IDOK);
    command(EL_LIGHT_SET);
    CHECK(toggle_selection(a) && toggle_selection(b));
    int step = app.doc.current;
    uint64_t initial_set = json_stamp(0, get(get(settings(plan()), "electrical"), "lightSet"));
    expect_inspector(L"Light Set", NULL);
    command(EL_LIGHT_SET);
    CHECK(step == app.doc.current && !count(get(p, "lightSets")));
    expect_inspector(L"Light Set", new_evening_set);
    command(EL_LIGHT_SET);
    Json *set = at(get(p, "lightSets"), 0);
    CHECK(set && is(set, "name", "Reading") && is(get(settings(p), "electrical"), "lightSet", id(set)));
    CHECK(light_state(p, a, NULL) && light_state(p, b, NULL) && !light_state(p, c, NULL));
    CHECK(!get(get(set, "on"), id(d)) && app.doc.current == step + 1);
    select_one(a);
    expect_inspector(L"Light Set", adjust_evening_set);
    command(EL_LIGHT_SET);
    CHECK(count(get(p, "lightSets")) == 1 && !light_state(p, a, NULL) && light_state(p, b, NULL));
    command(UNDO);
    CHECK(light_state(plan(), at(get(plan(), "objects"), 0), NULL));
    command(UNDO);
    CHECK(!count(get(plan(), "lightSets")) &&
          initial_set == json_stamp(0, get(get(settings(plan()), "electrical"), "lightSet")));
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static void study_seek(HWND h, int time) {
    SendDlgItemMessageW(h, 16, TBM_SETPOS, TRUE, time);
    SendMessageW(h, WM_HSCROLL, TB_THUMBTRACK, (LPARAM)GetDlgItem(h, 16));
    check_control_text(h, 17, L"Play");
}
static void study_pick(HWND h, int control, int month, int day, int minutes) {
    NMDATETIMECHANGE e = {.nmhdr = {GetDlgItem(h, control), control, DTN_DATETIMECHANGE}, .dwFlags = GDT_VALID};
    e.st = (SYSTEMTIME){.wYear = 2024,
                        .wMonth = (WORD)month,
                        .wDay = (WORD)day,
                        .wHour = (WORD)(minutes / 60),
                        .wMinute = (WORD)(minutes % 60)};
    CHECK(SendDlgItemMessageW(h, control, DTM_SETSYSTEMTIME, GDT_VALID, (LPARAM)&e.st));
    SendMessageW(h, WM_NOTIFY, control, (LPARAM)&e);
}
static int study_image_settings(HWND h) {
    inspector_page(h, L"Study");
    check_control_text(h, 300, L"2024-02-29");
    inspector_change(h, 2, L"160");
    inspector_change(h, 3, L"80");
    return IDOK;
}
static int study_render(HWND h) {
    CHECK(study_running());
    int times[24], n = solar_hours(settings(plan()), study_time(), times);
    CHECK(n > 7);
    for (int i = 0; i < n; i++) {
        SendMessageW(h, WM_TIMER, 1, 0);
        CHECK(num(study_time(), "minutes") == times[i]);
    }
    return IDOK;
}
/* A synchronous label update can dispatch a second timer tick and a close.
   The nested tick must not borrow the sheet or publish another frame. */
static LRESULT CALLBACK cancel_during_study_tick(HWND h, UINT msg, WPARAM wp, LPARAM lp,
                                                UINT_PTR token, DWORD_PTR unused) {
    (void)unused;
    if (msg != WM_SETTEXT)
        return DefSubclassProc(h, msg, wp, lp);
    CHECK(RemoveWindowSubclass(h, cancel_during_study_tick, token));
    HWND dialog = GetParent(h);
    LRESULT result = DefSubclassProc(h, msg, wp, lp);
    uint64_t before = json_stamp(0, study_time());
    SendMessageW(dialog, WM_TIMER, 1, 0);
    CHECK(study_running() && before == json_stamp(0, study_time()));
    SendMessageW(dialog, WM_COMMAND, IDCANCEL, 0);
    return result;
}
static int study_cancel_nested(HWND h) {
    CHECK(SetWindowSubclass(GetDlgItem(h, 10), cancel_during_study_tick, 503, 0));
    uint64_t before = json_stamp(0, study_time());
    SendMessageW(h, WM_TIMER, 1, 0);
    CHECK(before == json_stamp(0, study_time()));
    return IDCANCEL;
}
static LRESULT CALLBACK replace_during_study_label(HWND h, UINT msg, WPARAM wp, LPARAM lp,
                                                  UINT_PTR token, DWORD_PTR unused) {
    (void)unused;
    if (msg != WM_SETTEXT)
        return DefSubclassProc(h, msg, wp, lp);
    CHECK(RemoveWindowSubclass(h, replace_during_study_label, token));
    LRESULT result = DefSubclassProc(h, msg, wp, lp);
    CHECK(solar_stop());
    CHECK(solar_begin(get(settings(plan()), "sun"), true, 1, false, 1000));
    return result;
}
static int study_cancel(HWND h) {
    SendMessageW(h, WM_TIMER, 1, 0);
    SendMessageW(h, WM_COMMAND, IDCANCEL, 0);
    return IDCANCEL;
}
static int study_sequence(HWND h) {
    study_image_settings(h);
    inspector_choose(h, 1, L"Separate PNG images");
    return IDOK;
}

static void sun_study_commands(const wchar_t *dir) {
    command(NEW_PLAN);
    Json *p = plan(), *s = settings(p), *sun = get(s, "sun");
    setnum(s, "latitude", 0);
    setnum(s, "longitude", 0);
    setstr(sun, "date", "2024-01-04");
    setnum(sun, "minutes", 533);
    setnum(sun, "utcOffset", 0);
    setbool(sun, "dst", false);
    CHECK(wall_add(p, level_id(), v(8, 0), v(172, 0), 5, "wall"));
    changed(true);
    int step = app.doc.current;
    uint64_t stamp = json_stamp(0, p);
    expect_inspector(L"Save Shadow Study", NULL);
    command(SUN_IMAGES);
    CHECK(app.view == PLAN_VIEW && !study_running() && json_stamp(0, p) == stamp);
    command(SUN_STUDY);
    HWND h = GetDlgItem(app.main, SUN_STUDY);
    CHECK(h && child_shown(h) && !IsWindowVisible(h) && study_running() && app.view == ORBIT_VIEW);
    CHECK(child_shown(GetDlgItem(h, 11)) && !child_shown(GetDlgItem(h, 12)));
    CHECK(ComboBox_GetCount(GetDlgItem(h, 13)) == 5 && ComboBox_GetCurSel(GetDlgItem(h, 13)) == 2);
    CHECK(IsDlgButtonChecked(h, 14) == BST_CHECKED);
    dialog_press(h, 17);
    check_control_text(h, 17, L"Play");
    study_pick(h, 11, 2, 29, 600);
    CHECK(is(study_time(), "date", "2024-02-29"));
    study_seek(h, 711);
    CHECK(num(study_time(), "minutes") == 711);
    solar_tick(GetTickCount64() + 3000);
    CHECK(num(study_time(), "minutes") == 711);
    combo_select(h, 10, 1);
    CHECK(!child_shown(GetDlgItem(h, 11)) && child_shown(GetDlgItem(h, 12)));
    CHECK(SendDlgItemMessageW(h, 16, TBM_GETRANGEMAX, 0, 0) == 365 &&
          SendDlgItemMessageW(h, 16, TBM_GETPOS, 0, 0) == 59);
    CHECK(ComboBox_GetCount(GetDlgItem(h, 13)) == 4 && num(study_time(), "minutes") == 533);
    study_pick(h, 12, 2, 29, 801);
    CHECK(is(study_time(), "date", "2024-02-29") && num(study_time(), "minutes") == 801);
    combo_select(h, 13, 0);
    CheckDlgButton(h, 14, BST_UNCHECKED);
    dialog_press(h, 14);
    dialog_press(h, 17);
    check_control_text(h, 17, L"Pause");
    solar_tick(GetTickCount64() + 100000);
    CHECK(study_running() && is(study_time(), "date", "2024-12-31"));
    check_control_text(h, 17, L"Play");
    dialog_press(h, 17);
    CHECK(is(study_time(), "date", "2024-01-01"));
    study_seek(h, 59);
    CHECK(is(study_time(), "date", "2024-02-29") && num(study_time(), "minutes") == 801);
    int normal = solar_arrange((RECT){0, 0, 1100, 740});
    CHECK(normal > 20 && solar_arrange((RECT){0, 0, 420, 600}) > normal);
    arrange_windows();
    wchar_t file[1024], hourly[1024];
    swprintf(file, COUNT(file), L"%ls\\Light.png", dir);
    uint64_t preview = json_stamp(0, study_time());
    for (int i = 0; i < 2; i++) {
        expect_inspector(L"Save Shadow Study", study_image_settings);
        expect_file(true, L"png", file);
        expect_step((DialogStep){204, L"Rendering Shadow Study", NULL, i ? study_render : study_cancel});
        dialog_press(h, 19);
        CHECK(study_running() && json_stamp(0, study_time()) == preview && IsWindow(h));
        if (!i)
            CHECK(GetFileAttributesW(file) == INVALID_FILE_ATTRIBUTES);
        else {
            int times[24], n = solar_hours(s, study_time(), times), cols = (int)fmin(4, ceil(sqrt(n)));
            png_size(file, 12 + cols * 172, 56 + ((n + cols - 1) / cols) * 92);
        }
    }
    CHECK(app.doc.current == step && stamp == json_stamp(0, p));
    dialog_press(h, 18);
    CHECK(app.doc.current == step + 1 && is(sun, "date", "2024-02-29") && num(sun, "minutes") == 801 &&
          flag(sun, "auto"));
    CHECK(study_running());
    key_event(GetDlgItem(h, 17), VK_ESCAPE, false, false, false);
    CHECK(!study_running() && !GetDlgItem(app.main, SUN_STUDY));
    int times[24], n = solar_hours(s, sun, times);
    for (int i = 0; i < 2; i++) {
        if (i) {
            swprintf(hourly, COUNT(hourly), L"%ls\\Light-2024-02-29-%02d00.png", dir, times[n - 1] / 60);
            CHECK(save_bytes(hourly, "keep"));
            expect_prompt(L"HomeCraft", L"use a new filename", IDOK);
        }
        expect_inspector(L"Save Shadow Study", study_sequence);
        if (!i)
            expect_step((DialogStep){204, L"Rendering Shadow Study", NULL, study_cancel_nested});
        expect_file(true, L"png", file);
        command(SUN_IMAGES);
        for (int k = 0; k < n; k++) {
            swprintf(hourly, COUNT(hourly), L"%ls\\Light-2024-02-29-%02d00.png", dir, times[k] / 60);
            if (i && k == n - 1) {
                FILE *check0 = _wfopen(hourly, L"rb");
                char bytes[5] = {0};
                CHECK(check0 && fread(bytes, 1, 4, check0) == 4 && SAME(bytes, "keep") && !fclose(check0) &&
                      DeleteFileW(hourly));
            } else
                CHECK(GetFileAttributesW(hourly) == INVALID_FILE_ATTRIBUTES);
        }
    }
    expect_inspector(L"Save Shadow Study", study_sequence);
    expect_step((DialogStep){204, L"Rendering Shadow Study", NULL, study_render});
    expect_file(true, L"png", file);
    command(SUN_IMAGES);
    CHECK(n > 7 && !study_running());
    expect_inspector(L"Save Shadow Study", study_sequence);
    expect_file(true, L"png", file);
    expect_prompt(L"HomeCraft", L"use a new filename", IDOK);
    command(SUN_IMAGES);
    for (int i = 0; i < n; i++) {
        swprintf(hourly, COUNT(hourly), L"%ls\\Light-2024-02-29-%02d00.png", dir, times[i] / 60);
        png_size(hourly, 160, 80);
    }
    command(UNDO);
    CHECK(is(get(settings(plan()), "sun"), "date", "2024-01-04") &&
          num(get(settings(plan()), "sun"), "minutes") == 533);
    command(SUN_STUDY);
    CHECK(study_running());
    h = GetDlgItem(app.main, SUN_STUDY);
    CHECK(h && SetWindowSubclass(GetDlgItem(h, 15), replace_during_study_label, 504, 0));
    solar_tick(GetTickCount64() + 1000);
    CHECK(study_running() && !IsWindow(h) && is(study_time(), "date", "2024-01-01"));
    solar_tick(60000);
    CHECK(is(study_time(), "date", "2024-02-29") && solar_stop());
    command(SUN_STUDY);
    CHECK(study_running());
    command(PLAN_VIEW);
    CHECK(!study_running() && !GetDlgItem(app.main, SUN_STUDY));
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}

static bool check_area_text(const char *value) {
    CHECK(strstr(
        value,
        "Floor\tLiving Area\tGarage\tPorches\tDecks & Patios\tOther\tConditioned\tInterior (all rooms)\r\n"));
    CHECK(strstr(value,
                 "Total\t200 sq ft\t100 sq ft\t100 sq ft\t100 sq ft\t100 sq ft\t300 sq ft\t495 sq ft\r\n"));
    CHECK(strstr(
        value,
        "\r\n\r\nFloor 2\r\nRoom\tType\tInterior Size\tInterior Area\tStandard Area\tLiving\tConditioned\r\n"));
    CHECK(strstr(value, "\r\n'=Field entry\tGarage\t") && strstr(value, "\tOpen Below\t") &&
          strstr(value, "\t81 sq ft\t100 sq ft\tNo\tYes\r\n"));
    return true;
}
static int inspect_area_summary(HWND h) {
    HWND grid = GetDlgItem(h, 10), rooms = GetDlgItem(h, 11);
    CHECK(ListView_GetItemCount(grid) == 3 && ListView_GetItemCount(rooms) == 4);
    room_type_read(h, 0, L"Garage", L"100 sq ft");
    room_type_read(h, 1, L"Living Area", L"200 sq ft");
    room_type_read(h, 2, L"Conditioned", L"300 sq ft");
    room_type_read(h, 2, L"Interior (all rooms)", L"495 sq ft");
    ListView_SetItemState(grid, 2, LVIS_FOCUSED | LVIS_SELECTED, LVIS_FOCUSED | LVIS_SELECTED);
    CHECK(!IsWindowEnabled(GetDlgItem(h, IDOK)) && !ListView_GetItemCount(rooms));
    ListView_SetItemState(grid, 1, LVIS_FOCUSED | LVIS_SELECTED, LVIS_FOCUSED | LVIS_SELECTED);
    CHECK(IsWindowEnabled(GetDlgItem(h, IDOK)) && ListView_GetItemCount(rooms) == 2);
    wchar_t cell[128];
    ListView_GetItemText(rooms, 0, 0, cell, COUNT(cell));
    CHECK(!wcscmp(cell, L"Room"));
    ListView_GetItemText(rooms, 1, 4, cell, COUNT(cell));
    CHECK(!*cell);
    ListView_GetItemText(rooms, 1, 6, cell, COUNT(cell));
    CHECK(!wcscmp(cell, L"Yes"));
    verify_copy = check_area_text;
    dialog_press(h, 12);
    check_control_text(h, 16, L"Copied the area summary for all floors.");
    child_click(rooms, 0, true);
    return IDOK;
}
static int change_area_type(HWND h) {
    Json *edits = ensure(plan(), "roomTypeEdits", OBJECT);
    setstr(ensure(edits, "garage", OBJECT), "label", "Changed since opening");
    return inspect_area_summary(h);
}
static void area_commands(void) {
    command(NEW_PLAN);
    Json *p = plan();
    const char *types[] = {"garage", "porch", "deck", "attic"};
    for (int i = 0; i < 4; i++) {
        room_box(180 * i, 0, 114, 114);
        Json *tag = create(p, "roomTags", level_id());
        setpt(tag, "at", v(180 * i + 40, 40));
        setstr(tag, "type", types[i]);
        if (!i)
            setstr(tag, "name", "=Field\tentry");
    }
    CHECK(add_level(p, NULL, false));
    app.level = 1;
    room_box(0, 0, 114, 114);
    room_box(250, 50, 234, 114);
    Json *opening = create(p, "roomTags", level_id());
    setpt(opening, "at", v(40, 40));
    setstr(opening, "type", "open-below");
    app.level = 0;
    changed(true);
    Json *summary = room_summary();
    CHECK(num(summary, "standard") == 600 * 144 && num(summary, "conditioned") == 300 * 144);
    CHECK(num(summary, "interior") == 495 * 144 && num(summary, "living") == 200 * 144);
    CHECK(num(summary, "garage") == 14400 && num(summary, "porch") == 14400 && num(summary, "other") == 14400 &&
          num(summary, "exterior") == 14400);
    drop(summary);
    int step = app.doc.current;
    uint64_t stamp = json_stamp(0, p);
    expect_step((DialogStep){235, L"Area Summary", NULL, NULL});
    command(AREA_LIST);
    CHECK(!app.level && json_stamp(0, p) == stamp && app.doc.current == step);
    expect_step((DialogStep){235, L"Area Summary", NULL, change_area_type});
    command(AREA_LIST);
    CHECK(!app.level && app.doc.current == step && is(property(p, "roomTypeEdits.garage"), "label", "Changed since opening"));
    unset(p, "roomTypeEdits");
    CHECK(json_stamp(0, p) == stamp);
    expect_step((DialogStep){235, L"Area Summary", NULL, inspect_area_summary});
    command(AREA_LIST);
    CHECK(app.level == 1 && app.view == PLAN_VIEW && app.tool == SELECT_TOOL);
    CHECK(automatic_room(app.sel) && room_index(app.sel) == room_at(&app.faces, v(360, 106)));
    CHECK(dist(app.center, v(367, 107)) < .01 && app.doc.current == step && json_stamp(0, p) == stamp);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}

static int convert_chair_rail(HWND h) {
    inspector_page(h, L"Convert Molding");
    CHECK(ComboBox_GetCount(GetDlgItem(h, 300)) == 3);
    check_combo_value(h, 0, L"Base Molding - Ranch 3 1/4\"");
    check_dimension(h, 1, 1);
    inspector_choose(h, 0, L"Chair Rail - Chair Rail 2 1/2\"");
    check_dimension(h, 1, 32);
    inspector_change(h, 1, L"35 in");
    return IDOK;
}
static int add_door_during_conversion(HWND h) {
    inspector_page(h, L"Convert Molding");
    inspector_change(h, 1, L"12 in");
    Json *door = create(plan(), "openings", NULL);
    setstr(door, "wallId", id(at(get(plan(), "walls"), 0)));
    setstr(door, "kind", "door");
    setnum(door, "offset", 72);
    setnum(door, "width", 32);
    setnum(door, "height", 80);
    return IDOK;
}
static int convert_blank(HWND h) {
    inspector_page(h, L"Convert Molding");
    inspector_choose(h, 0, L"Blank molding");
    inspector_change(h, 1, L"53 in");
    return IDOK;
}
static void convert_trim_commands(void) {
    command(NEW_PLAN);
    room_box(0, 0, 280, 180);
    Json *tag = create(plan(), "roomTags", level_id());
    setpt(tag, "at", v(96, 90));
    setnum(tag, "floorOffset", -2);
    Json *q = put(tag, "moldingList", node(ARRAY));
    const char *keys[] = {"chair-rail", "base-ranch", "chair-rail"};
    double offsets[] = {1200, 1, 32};
    for (int i = 0; i < 3; i++) {
        Json *r = push(q, node(OBJECT));
        setstr(r, "type", i == 1 ? "base" : "chair");
        setstr(r, "profile", keys[i]);
        setnum(r, "vOffset", offsets[i]);
        setnum(r, "hOffset", i);
    }
    changed(true);
    select_one(tag);
    int step = app.doc.current;
    uint64_t before = json_stamp(0, plan());
    expect_inspector(L"Make Room Molding", NULL);
    command(MOLD_ROOM_PATH);
    CHECK(before == json_stamp(0, plan()) && app.doc.current == step);
    int openings = count(get(plan(), "openings"));
    bool had_openings = get(plan(), "openings") != NULL;
    expect_inspector(L"Make Room Molding", add_door_during_conversion);
    command(MOLD_ROOM_PATH);
    CHECK(count(get(plan(), "openings")) == openings + 1 && !count(get(plan(), "moldingPolylines")));
    CHECK(app.doc.current == step && count(get(tag, "moldingList")) == 3);
    remove_at(get(plan(), "openings"), openings);
    if (!had_openings)
        unset(plan(), "openings");
    CHECK(before == json_stamp(0, plan()));
    expect_inspector(L"Make Room Molding", convert_chair_rail);
    command(MOLD_ROOM_PATH);
    Json *line = at(get(plan(), "moldingPolylines"), 0), *item = at(get(line, "items"), 0);
    CHECK(line && selected(line) && flag(line, "closed") && num(line, "height") == 33);
    CHECK(count(get(line, "items")) == 1 && is(item, "profile", "chair-rail") && num(item, "hOffset") == 2 &&
          !num(item, "vOffset"));
    CHECK(app.doc.current == step + 1 && count(get(tag, "moldingList")) == 2 &&
          num(at(get(tag, "moldingList"), 0), "vOffset") == 1200);
    command(UNDO);
    CHECK(count(get(app.faces.room[0].tag, "moldingList")) == 3 && !count(get(plan(), "moldingPolylines")));
    select_one(app.faces.room[0].tag);
    expect_inspector(NULL, convert_blank);
    command(MOLD_ROOM_PATH);
    line = at(get(plan(), "moldingPolylines"), 0);
    CHECK(selected(line) && flag(line, "closed") && num(line, "height") == 51 && !count(get(line, "items")));
    CHECK(count(get(app.faces.room[0].tag, "moldingList")) == 3);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static int import_template_only(HWND h) {
    CHECK(IsDlgButtonChecked(h, 304) == BST_CHECKED);
    return IDOK;
}
static int manage_template_us(HWND h) {
    combo_select(h, 10, 1);
    dialog_pick(h, 11, 1);
    wchar_t source[512], saved[512], now[512];
    CHECK(GetDlgItemTextW(h, 13, source, COUNT(source)));
    CHECK(!IsWindowEnabled(GetDlgItem(h, 20)));
    CHECK(CheckDlgButton(h, 21, BST_CHECKED));
    dialog_press(h, 21);
    dialog_press(h, 22);
    CHECK(IsWindowEnabled(GetDlgItem(h, 20)) && IsDlgButtonChecked(h, 20) == BST_CHECKED);
    CHECK(GetDlgItemTextW(h, 13, saved, COUNT(saved)) && wcscmp(source, saved));
    CHECK(IsDlgButtonChecked(h, 21) == BST_CHECKED);
    CHECK(CheckDlgButton(h, 20, BST_UNCHECKED));
    dialog_press(h, 20);
    CHECK(GetDlgItemTextW(h, 13, now, COUNT(now)) && !wcscmp(source, now));
    CHECK(CheckDlgButton(h, 20, BST_CHECKED));
    dialog_press(h, 20);
    CHECK(GetDlgItemTextW(h, 13, now, COUNT(now)) && !wcscmp(saved, now));
    // Export the saved settings, then read the underlying template into the existing plan.
    dialog_press(h, 22);
    dialog_press(h, 23);
    CHECK(num(settings(plan()), "ceilingHeight") == 97.125);
    dialog_press(h, 22);
    dialog_press(h, 22);
    CHECK(num(settings(plan()), "ceilingHeight") == 151);
    dialog_press(h, 22);
    CHECK(num(settings(plan()), "ceilingHeight") == 109.125);
    CHECK(count(get(plan(), "walls")) == 1);
    dialog_press(h, 22);
    CHECK(!IsWindowEnabled(GetDlgItem(h, 20)) && !get(app.templates, "imperial"));
    CHECK(GetDlgItemTextW(h, 13, now, COUNT(now)) && !wcscmp(source, now));
    dialog_press(h, 22);
    CHECK(IsDlgButtonChecked(h, 20) == BST_CHECKED && IsDlgButtonChecked(h, 21) == BST_CHECKED);
    CHECK(GetDlgItemTextW(h, 13, now, COUNT(now)) && !wcscmp(saved, now));
    dialog_press(h, IDOK);
    return IDOK;
}
static void template_commands(const wchar_t *dir) {
    command(NEW_PLAN);
    Json *previous = app.templates;
    app.templates = node(OBJECT);
    wchar_t mine[MAX_PATH], current[MAX_PATH];
    swprintf(mine, COUNT(mine), L"%ls\\my.house", dir);
    swprintf(current, COUNT(current), L"%ls\\current.house", dir);
    Json *saved_key = copy(get(app.prefs, "defaultTemplate"));
    setstr(app.prefs, "defaultTemplate", "blank");
    CHECK(!metric_plan(plan()) && wall_add(plan(), level_id(), v(0, 0), v(200, 0), 6, "wall"));
    setnum(settings(plan()), "ceilingHeight", 151);
    changed(true);
    expect_step((DialogStep){219, L"New Plan From Template", NULL, manage_template_us});
    expect_choice(L"My Defaults (U.S.)", L"Save current settings");
    expect_prompt(L"Save My Defaults", L"U.S.", IDOK);
    expect_choice(NULL, L"Export My Defaults");
    expect_file(true, L"house", mine);
    expect_inspector(L"Import Settings", import_template_only);
    expect_choice(NULL, L"Export current");
    expect_file(true, L"house", current);
    expect_choice(NULL, L"Apply My Defaults");
    expect_choice(NULL, L"Reset plan");
    expect_prompt(L"Default Settings", L"factory defaults", IDYES);
    expect_choice(NULL, L"Forget My Defaults");
    expect_prompt(L"My Defaults", L"Forget", IDYES);
    expect_choice(NULL, L"Import My Defaults");
    expect_file(false, L"house", mine);
    expect_prompt(L"Import My Defaults", L"U.S.", IDOK);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(USER_TEMPLATES);
    check_ui_idle();
    CHECK(num(settings(plan()), "ceilingHeight") == 151 && num(floor_data(), "height") == 151);
    CHECK(!dirty(&app.doc) && !count(get(plan(), "walls")) && is(app.prefs, "defaultTemplate", "blank-8ft"));
    Json *a = read_plan(mine), *b = read_plan(current);
    CHECK(num(settings(a), "ceilingHeight") == 151 && num(settings(b), "ceilingHeight") == 97.125);
    CHECK(!count(get(b, "walls")) && is(get(a, "templateInfo"), "kind", "defaults"));
    drop(a);
    drop(b);
    CHECK(DeleteFileW(mine) && DeleteFileW(current) && DeleteFileW(app.templates_path));
    drop(app.templates);
    app.templates = previous;
    if (saved_key)
        put(app.prefs, "defaultTemplate", saved_key);
    else
        unset(app.prefs, "defaultTemplate");
    CHECK(preferences_save());
    command(NEW_PLAN);
    CHECK(num(settings(plan()), "ceilingHeight") != 151);
}
static int derived_level(HWND h) {
    check_combo_value(h, 0, L"Floor 1");
    inspector_change(h, 1, L"  Loft   ");
    inspector_change(h, 2, L"8 ft");
    inspector_change(h, 3, L"12 in");
    render_diagram(h);
    return IDOK;
}
static int configure_level(HWND h) {
    wchar_t warning[240];
    check_dimension(h, 3, 96);
    inspector_change(h, 1, L"73 in");
    CHECK(GetDlgItemTextW(h, 13, warning, COUNT(warning)) && wcsstr(warning, L"door or window"));
    inspector_change(h, 1, L"132 in");
    CHECK(!GetDlgItemTextW(h, 13, warning, COUNT(warning)));
    check_dimension(h, 4, 120);
    check_dimension(h, 2, 228);
    inspector_change(h, 2, L"252 in");
    check_dimension(h, 3, 120);
    inspector_change(h, 4, L"111 in");
    check_dimension(h, 1, 123);
    check_dimension(h, 2, 243);
    inspector_change(h, 5, L"14 in");
    check_dimension(h, 1, 125);
    check_dimension(h, 2, 245);
    inspector_change(h, 3, L"104 in");
    check_dimension(h, 2, 229);
    render_diagram(h);
    return IDOK;
}
static int blank_level(HWND h) {
    check_combo_value(h, 0, L"Loft");
    inspector_choose(h, 0, L"Blank floor");
    inspector_change(h, 1, L"   ");
    inspector_change(h, 2, L"100 in");
    inspector_change(h, 3, L"10 in");
    render_diagram(h);
    return IDOK;
}
static int reference_levels(HWND h) {
    inspector_choose(h, 0, L"Floor 1");
    inspector_check(h, 1, true);
    inspector_check(h, 2, true);
    return IDOK;
}
static int cancel_build_floor(HWND h) {
    check_combo_value(h, 0, L"Blank floor");
    inspector_choose(h, 0, L"Floor 1");
    return IDCANCEL;
}
static int configure_first_floor(HWND h) {
    inspector_change(h, 2, L"118 in");
    check_dimension(h, 3, 118);
    wchar_t label[240];
    CHECK(GetDlgItemTextW(h, 304, label, COUNT(label)) && wcsstr(label, L"Floor 2") && wcsstr(label, L"10"));
    render_diagram(h);
    return IDCANCEL;
}
static void switch_floor_in_delete_prompt(void) {
    CHECK(app.level == 1);
    app.level = 2;
}

static void edit_during_height_prompt(void) {
    edit_during_file_selection();
    setstr(plan(), "newDraft", "still pending");
}

static void change_action_during_height_prompt(void) {
    strcpy(app.action, "Nested action");
    changed(false);
    changed(true);
}

static int stale_floor_form(HWND h) {
    inspector_change(h, 2, L"132 in");
    setstr(plan(), "nestedEdit", "keep");
    render_diagram(h);
    return IDOK;
}

static int stale_reference_form(HWND h) {
    inspector_choose(h, 0, L"Floor 2");
    setstr(plan(), "referenceDraft", "new");
    return IDOK;
}

static void floor_prompt_commands(void) {
    command(NEW_PLAN);
    room_box(0, 0, 216, 168);
    CHECK(new_floor(plan(), 1, NULL, NULL));
    app.level = 1;
    room_box(-12, -12, 240, 192);
    app.level = 0;
    changed(true);
    int first = app.doc.current;
    double original = num(floor_data(), "height");
    const char *saved = app.doc.history[first].json;
    Json *expected = parse(saved, strlen(saved));
    CHECK(expected);
    uint64_t stamp = json_stamp(0, expected);
    drop(expected);
    setnum(at(get(plan(), "walls"), 0), "height", original + 24);
    expect_prompt(L"Floor Height", L"now extends", IDCANCEL);
    changed(true);
    CHECK(app.doc.current == first);
    CHECK(num(at(get(plan(), "walls"), 0), "height") == original);
    CHECK(json_stamp(0, plan()) == stamp);

    setnum(at(get(plan(), "walls"), 0), "height", original + 24);
    strcpy(app.action, "Raise ceiling");
    before_prompt_answer = change_action_during_height_prompt;
    expect_prompt(L"Floor Height", L"1 wall on ", IDYES);
    changed(true);
    CHECK(!before_prompt_answer && app.doc.current == first + 1);
    CHECK(SAME(app.doc.history[app.doc.current].label, "Raise ceiling"));
    CHECK(num(floor_data(), "height") == original + 24);

    setnum(at(get(plan(), "walls"), 0), "height", original + 36);
    setnum(at(get(plan(), "walls"), 1), "height", original + 36);
    expect_prompt(L"Floor Height", L"now extend into", IDNO);
    changed(true);
    CHECK(app.doc.current == first + 2 && num(floor_data(), "height") == original + 24);

    setnum(at(get(plan(), "walls"), 0), "height", original + 40);
    before_prompt_answer = edit_during_save_prompt;
    expect_prompt(L"Floor Height", L"now extends", IDYES);
    changed(true);
    CHECK(!before_prompt_answer && app.doc.current == first + 2);
    CHECK(is(plan(), "promptDraft", "pending") && num(floor_data(), "height") == original + 24);
    before_prompt_answer = edit_during_height_prompt;
    expect_prompt(L"Floor Height", L"now extends", IDCANCEL);
    changed(true);
    CHECK(!before_prompt_answer && app.doc.current == first + 3);
    CHECK(is(plan(), "fileEdit", "new history step") && is(plan(), "newDraft", "still pending"));
    expect_inspector(L"Floor 1 Defaults", stale_floor_form);
    command(FLOOR_SPEC);
    CHECK(app.doc.current == first + 3 && is(plan(), "nestedEdit", "keep"));
    expect_inspector(L"Change Floor", stale_reference_form);
    command(GO_TO_LEVEL);
    CHECK(!app.level && app.doc.current == first + 3 && is(plan(), "referenceDraft", "new"));
    CHECK(num(floor_data(), "height") == original + 24);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}

static void level_commands(void) {
    command(NEW_PLAN);
    bool previous_ghost = app.ghost, previous_above = app.above;
    const char *method = "levels.newFloorMethod";
    unset(app.prefs, method);
    room_box(0, 0, 216, 168);
    Json *door = create(plan(), "openings", NULL);
    setstr(door, "wallId", id(at(get(plan(), "walls"), 0)));
    setstr(door, "kind", "door");
    setnum(door, "width", 30);
    setnum(door, "height", 80);
    setnum(door, "offset", 90);
    changed(true);
    CHECK(app.faces.n == 1 && app.level == 0);
    int before = app.doc.current;
    expect_inspector(L"Build New Floor", derived_level);
    command(NEW_FLOOR);
    CHECK(app.level == 1 && app.doc.current == before + 1 && is(floor_data(), "name", "Loft"));
    CHECK(count(get(plan(), "walls")) == 8 && count(get(plan(), "openings")) == 1 && app.faces.n == 1);
    CHECK(is(app.prefs, method, "derive"));
    expect_inspector(L"Loft Defaults", configure_level);
    command(FLOOR_SPEC);
    CHECK(app.doc.current == before + 2 && num(floor_data(), "elevation") == 125 &&
          num(floor_data(), "height") == 104);
    Json *walls = get(plan(), "walls");
    EACH (walls, i)
        CHECK(num(at(walls, i), "height") == (is(at(walls, i), "levelId", level_id()) ? 104 : 111));
    CHECK(num(floor_data(), "floorThickness") == 14);
    command(UNDO);
    CHECK(num(at(get(plan(), "levels"), 1), "height") == 96);
    command(REDO);
    CHECK(num(at(get(plan(), "levels"), 1), "height") == 104);
    change_floor(1);
    expect_inspector(L"Insert New Floor", blank_level);
    command(INSERT_LEVEL);
    CHECK(app.level == 1 && is(floor_data(), "name", "Floor 2") && !app.faces.n &&
          num(floor_data(), "elevation") == 121);
    CHECK(num(at(get(plan(), "levels"), 2), "elevation") == 235 && is(app.prefs, method, "blank"));
    uint64_t stamp = json_stamp(0, plan());
    expect_inspector(L"Build New Floor", cancel_build_floor);
    command(NEW_FLOOR);
    CHECK(stamp == json_stamp(0, plan()) && is(app.prefs, method, "blank"));
    expect_inspector(L"Change Floor", reference_levels);
    command(GO_TO_LEVEL);
    CHECK(app.level == 0 && app.ghost && app.above);
    expect_inspector(L"Floor 1 Defaults", configure_first_floor);
    command(FLOOR_SPEC);
    CHECK(json_stamp(0, plan()) == stamp);
    command(UP_FLOOR);
    CHECK(app.level == 1);
    command(SWAP_UP);
    CHECK(app.level == 2 && is(floor_data(), "name", "Floor 3"));
    command(SWAP_DOWN);
    CHECK(app.level == 1 && is(floor_data(), "name", "Floor 2"));
    stamp = json_stamp(0, plan());
    before_prompt_answer = switch_floor_in_delete_prompt;
    expect_prompt(L"Delete Current Floor", NULL, IDYES);
    command(REMOVE_LEVEL);
    CHECK(!before_prompt_answer && app.level == 2 && json_stamp(0, plan()) == stamp);
    app.level = 1;
    expect_prompt(L"Delete Current Floor", NULL, IDYES);
    command(REMOVE_LEVEL);
    CHECK(app.level == 1 && is(floor_data(), "name", "Loft") && num(floor_data(), "elevation") == 125);
    unset(app.prefs, method);
    if (previous_ghost != app.ghost)
        command(SHOW_GHOST);
    if (previous_above != app.above) {
        setbool(app.prefs, "showAbove", previous_above);
        preferences_apply();
        preferences_save();
    }
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static int beam_stock_choices(HWND h) {
    check_combo_value(h, 0, L"2x10");
    CHECK(!IsWindowEnabled(GetDlgItem(h, 305)));
    inspector_choose(h, 0, L"2x12");
    check_dimension(h, 3, 11.25);
    inspector_change(h, 1, L"4");
    check_dimension(h, 2, 6);
    check_control_text(h, 308, L"4-2x12 BEAM");
    inspector_check(h, 4, false);
    CHECK(IsWindowEnabled(GetDlgItem(h, 305)));
    inspector_change(h, 5, L"106 in");
    check_dimension(h, 7, 94.75);
    inspector_choose(h, 6, L"Drywall wrap");
    return IDOK;
}
static int solid_beam(HWND h) {
    check_combo_value(h, 0, L"2x12");
    check_dimension(h, 5, 106);
    inspector_choose(h, 0, L"Solid or custom size");
    check_control_text(h, 301, L"1");
    inspector_change(h, 2, L"5.5 in");
    inspector_change(h, 3, L"11.875 in");
    check_control_text(h, 308, L"5 1/2x11 7/8 BEAM");
    inspector_choose(h, 0, L"2x6");
    check_dimension(h, 2, 6);
    check_dimension(h, 3, 5.5);
    check_control_text(h, 301, L"4");
    inspector_change(h, 2, L"5.5 in");
    check_combo_value(h, 0, L"Solid or custom size");
    inspector_change(h, 3, L"11.875 in");
    inspector_check(h, 4, true);
    check_dimension(h, 5, 120);
    check_dimension(h, 7, 108.125);
    inspector_page(h, L"Position");
    inspector_change(h, 2, L"9 ft");
    inspector_change(h, 3, L"30");
    inspector_page(h, L"Finish and label");
    inspector_change(h, 2, L"  Ridge  ");
    inspector_check(h, 1, true);
    CHECK(!IsWindowEnabled(GetDlgItem(h, 300)));
    return IDOK;
}
static int inspect_solid(HWND h) {
    check_combo_value(h, 0, L"Solid or custom size");
    check_dimension(h, 2, 5.5);
    check_dimension(h, 3, 11.875);
    check_dimension(h, 5, 120);
    inspector_page(h, L"Position");
    check_dimension(h, 2, 108);
    return IDOK;
}
// Simulate a nested editor changing the same item without advancing
// undo history. The outer draft no longer describes this beam.
static int nested_beam_change(HWND h) {
    inspector_change(h, 2, L"7 in");
    setstr(app.sel, "label", "Nested change");
    return IDOK;
}
static int nested_preset_change(HWND h) {
    inspector_change(h, 1, L"5");
    app.beam_preset = (BeamPreset){.plies = 1, .width = 1.5, .depth = 3.5};
    return IDOK;
}
static int custom_column(HWND h) {
    CHECK(IsDlgButtonChecked(h, 304) == BST_CHECKED);
    check_dimension(h, 8, 126);
    check_dimension(h, 2, 126);
    inspector_change(h, 2, L"8 ft");
    CHECK(IsDlgButtonChecked(h, 304) == BST_UNCHECKED);
    inspector_change(h, 3, L"1 ft");
    check_dimension(h, 2, 96);
    return IDOK;
}
static int refit_column(HWND h) {
    CHECK(IsDlgButtonChecked(h, 304) == BST_UNCHECKED);
    inspector_check(h, 4, true);
    check_dimension(h, 2, 126);
    check_dimension(h, 3, 0);
    inspector_change(h, 6, L"30 ft");
    check_dimension(h, 8, num(floor_data(), "height"));
    check_dimension(h, 2, num(floor_data(), "height"));
    inspector_change(h, 6, L"50 in");
    check_dimension(h, 2, 126);
    return IDOK;
}
static int soffit_fit(HWND h) {
    check_dimension(h, 2, 42);
    check_dimension(h, 3, 84);
    inspector_change(h, 3, L"92 in");
    CHECK(IsDlgButtonChecked(h, 304) == BST_UNCHECKED);
    inspector_check(h, 4, true);
    check_dimension(h, 2, 34);
    return IDOK;
}
static void structure_commands(void) {
    command(NEW_PLAN);
    command(RESET_BEAM_OPTIONS);
    room_box(0, 0, 250, 180);
    Json *p = plan(), *l = floor_data(), *tag = create(p, "roomTags", level_id());
    setpt(tag, "at", v(100, 60));
    setnum(tag, "floorOffset", -6);
    Json *c = ensure(tag, "ceiling", OBJECT);
    setstr(c, "type", "flat");
    setnum(c, "height", 120);
    Json *items = get(app.lib.data, "items"), *col = new_item(p, l, get(items, "col-tuscan"), v(40, 30), 0);
    Json *box = new_item(p, l, get(items, "soffit-box"), v(80, 90), 0);
    changed(true);
    CHECK(app.faces.n == 1 && num(col, "height") == 126);
    expect_inspector(L"New Beam Settings", beam_stock_choices);
    command(NEW_BEAM_OPTIONS);
    CHECK(app.beam_preset.plies == 4 && app.beam_preset.fixed && app.beam_preset.drywall);
    Json *beam = create(p, "beams", level_id());
    beam_settings(beam, v(36, 60), v(220, 60));
    changed(true);
    select_one(beam);
    expect_inspector(L"Beam Specification", solid_beam);
    command(SPEC);
    CHECK(is(beam, "label", "Ridge") && fabs(length(vec(beam)) - 108) < 1e-5 && !get(beam, "top"));
    CHECK(!beam_size(beam) && num(beam, "width") == 5.5 && num(beam, "depth") == 11.875);
    int step = app.doc.current;
    expect_inspector(L"Beam Specification", inspect_solid);
    command(SPEC);
    CHECK(app.doc.current == step);
    expect_inspector(L"Beam Specification", nested_beam_change);
    command(SPEC);
    CHECK(app.doc.current == step && is(beam, "label", "Nested change") && num(beam, "width") == 5.5);
    setstr(beam, "label", "Ridge");
    expect_inspector(L"New Beam Settings", nested_preset_change);
    command(NEW_BEAM_OPTIONS);
    CHECK(app.beam_preset.plies == 1 && app.beam_preset.depth == 3.5);
    select_one(col);
    expect_inspector(L"Column Specification", custom_column);
    command(SPEC);
    CHECK(!flag(get(col, "props"), "fitCeiling") && num(col, "height") == 96 && num(col, "elevation") == 12);
    expect_inspector(L"Column Specification", refit_column);
    command(SPEC);
    CHECK(flag(get(col, "props"), "fitCeiling") && num(col, "height") == 126 && num(col, "x") == 50);
    select_one(box);
    expect_inspector(L"Soffit Specification", soffit_fit);
    command(SPEC);
    CHECK(flag(get(box, "props"), "fitCeiling") && num(box, "height") == 34 && num(box, "elevation") == 92);
    setnum(c, "height", 116);
    changed(true);
    CHECK(num(col, "height") == 122 && num(box, "height") == 30);
    command(RESET_BEAM_OPTIONS);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static int edit_direction_line(HWND h) {
    wchar_t msg[240];
    inspector_page(h, L"Line");
    inspector_change(h, 2, L"12 in");
    CHECK(GetDlgItemTextW(h, 13, msg, COUNT(msg)) && wcsstr(msg, L"endpoints"));
    inspector_change(h, 2, L"120 in");
    CHECK(!GetDlgItemTextW(h, 13, msg, COUNT(msg)));
    check_dimension(h, 4, 108);
    inspector_change(h, 4, L"5 ft");
    check_dimension(h, 2, 72);
    inspector_change(h, 5, L"90");
    check_dimension(h, 2, 12);
    check_dimension(h, 3, 12);
    inspector_change(h, 5, L"0");
    check_dimension(h, 2, 72);
    check_dimension(h, 3, 72);
    inspector_page(h, L"Framing");
    CHECK(!IsWindowEnabled(GetDlgItem(h, 302)));
    inspector_check(h, 1, true);
    CHECK(IsWindowEnabled(GetDlgItem(h, 302)));
    inspector_choose(h, 0, L"2x10");
    inspector_change(h, 2, L"19.5 in");
    check_control_text(h, 303, L"2x10 @ 19.5\" O.C.");
    render_diagram(h);
    return IDOK;
}
static int default_direction_line(HWND h) {
    inspector_page(h, L"Framing");
    check_control_text(h, 303, L"2x10 @ 19.5\" O.C.");
    inspector_check(h, 1, false);
    check_dimension(h, 2, 18);
    check_control_text(h, 303, L"2x10 @ 18\" O.C.");
    inspector_choose(h, 0, L"Use defaults");
    return IDOK;
}
static int stale_direction_line(HWND h) {
    inspector_page(h, L"Line");
    setstr(app.sel, "label", "Updated while open");
    inspector_change(h, 4, L"88 in");
    check_dimension(h, 4, 88);
    render_diagram(h);
    return IDOK;
}
static int move_reference_line(HWND h) {
    inspector_change(h, 0, L"4 ft");
    inspector_change(h, 1, L"6 ft");
    render_diagram(h);
    return IDOK;
}
static int set_blocking_line(HWND h) {
    inspector_page(h, L"Framing");
    inspector_choose(h, 1, L"In line");
    wchar_t count0[64];
    CHECK(GetDlgItemTextW(h, 302, count0, COUNT(count0)) && _wtoi(count0) > 0);
    render_diagram(h);
    return IDOK;
}
static int set_truss_line(HWND h) {
    inspector_page(h, L"Framing");
    inspector_choose(h, 0, L"2x6");
    wchar_t caption[128];
    CHECK(GetDlgItemTextW(h, 301, caption, COUNT(caption)) && wcsstr(caption, L"Floor truss"));
    render_diagram(h);
    return IDOK;
}
static int set_girder_line(HWND h) {
    inspector_page(h, L"Framing");
    inspector_choose(h, 0, L"2x4");
    inspector_change(h, 1, L"3");
    check_control_text(h, 302, L"Draw across roof planes.");
    render_diagram(h);
    return IDOK;
}
static void frame_line_commands(void) {
    command(NEW_PLAN);
    Json *p = plan();
    command(FRAME_GENERAL);
    CHECK(frame_draw(v(805, 610), v(935, 640)));
    command(FRAME_BEARING);
    CHECK(frame_draw(v(-122, 70), v(-122, 270)));
    Bounds bb = drawing_bounds(p, level_id());
    CHECK(bb.valid && bb.lo.x <= -122 && bb.hi.x >= 935 && bb.hi.y >= 640);
    fit_plan();
    CHECK(app.center.x > 340 && app.center.x < 430);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    p = plan();
    room_box(0, 0, 240, 180);
    setnum(ensure(floor_data(), "framing", OBJECT), "ceilingSpacing", 18);
    changed(true);
    command(FRAME_DIRECTION);
    CHECK(frame_draw(v(12, 72), v(210, 72)));
    command(SELECT_TOOL);
    Json *line = at(get(p, "framingLines"), 0);
    select_one(line);
    expect_inspector(L"Framing Line Specification", edit_direction_line);
    command(SPEC);
    CHECK(is(line, "size", "2x10") && num(line, "spacing") == 19.5 && length(vec(line)) == 60);
    CHECK(!get(line, "_custom") && !get(line, "_angle") && !get(line, "_length"));
    expect_inspector(NULL, default_direction_line);
    command(SPEC);
    CHECK(!get(line, "size") && !get(line, "spacing"));
    int step = app.doc.current;
    expect_inspector(NULL, stale_direction_line);
    command(SPEC);
    CHECK(is(line, "label", "Updated while open") && length(vec(line)) == 60 && step == app.doc.current);
    const int kinds[] = {FRAME_REF, FRAME_BLOCK, FRAME_FLOOR_TRUSS, FRAME_GIRDER};
    int (*edit[])(HWND) = {move_reference_line, set_blocking_line, set_truss_line, set_girder_line};
    for (int i = 0; i < COUNT(kinds); i++) {
        command(kinds[i]);
        if (!i)
            CHECK(frame_click(v(24, 40)));
        else if (i == 1)
            CHECK(frame_draw(v(96, 2), v(96, 178)));
        else
            CHECK(frame_draw(v(12, 92), v(218, 92)));
        command(SELECT_TOOL);
        line = at(get(p, "framingLines"), i + 1);
        CHECK(is(line, "kind", frame_line_kind(kinds[i])));
        select_one(line);
        expect_inspector(L"Framing Line Specification", edit[i]);
        command(SPEC);
        if (!i)
            CHECK(length(vec(line)) < 1e-7 && dist(pt(line, "a"), v(48, 72)) < 1e-7);
        else if (i == 1)
            CHECK(is(line, "style", "inline"));
        else if (i == 2)
            CHECK(is(line, "size", "2x6"));
        else
            CHECK(num(line, "plies") == 3 && is(line, "size", "2x4"));
    }
    command(UNDO);
    CHECK(num(at(get(plan(), "framingLines"), 4), "plies") == 2);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static void fit_commands(void) {
    command(NEW_PLAN);
    bool above = app.above;
    app.above = true;
    room_box(0, 0, 240, 180);
    Json *p = plan(), *a = floor_data(), *upper = new_floor(p, 1, NULL, NULL);
    CHECK(wall_add(p, id(upper), v(6000, 5900), v(6400, 5900), 6, "wall"));
    Json *line = create(p, "cadShapes", id(a));
    setstr(line, "kind", "line");
    Json *pts = put(line, "pts", node(ARRAY));
    push(pts, point(v(8000, 2000)));
    push(pts, point(v(8500, 2000)));
    setbool(visibility(p, false), default_layer(line), false);
    changed(true);
    app.zoom = 1;
    app.center = v(150, 160);
    command(FIT);
    CHECK(fabs(app.center.x - 120) < 5 && fabs(app.center.y - 90) < 5);
    V closeup = app.center;
    double scale = app.zoom;
    setbool(visibility(p, false), default_layer(line), true);
    changed(true);
    command(FIT);
    CHECK(app.center.x > 4200 && app.center.x < 4300 && app.center.y < 1100 && app.zoom < scale * .1);
    V everything = app.center;
    CHECK(command_id("window.fillBuilding") == FIT_BUILDING);
    command(FIT_BUILDING);
    CHECK(!dist(app.center, v(120, 90)) && app.zoom >= scale);
    select_one(line);
    command(ZOOM_SELECTION);
    CHECK(!dist(app.center, v(8250, 2000)));
    command(ZOOM_BACK);
    CHECK(!dist(app.center, v(120, 90)));
    command(ZOOM_BACK);
    CHECK(!dist(app.center, everything));
    command(ZOOM_BACK);
    CHECK(!dist(app.center, closeup) && app.zoom == scale);
    command(ZOOM_BACK);
    CHECK(!dist(app.center, v(150, 160)) && app.zoom == 1 && !app.zoom_count);
    command(UP_FLOOR);
    command(FIT);
    CHECK(fabs(app.center.x - 6200) < 4 && fabs(app.center.y - 5900) < 4);
    command(DOWN_FLOOR);
    command(FIT_BUILDING);
    int n = app.zoom_count;
    double z = app.zoom;
    POINT at0 = {33, 52};
    ClientToScreen(app.canvas, &at0);
    for (int i = 0; i < 5; i++)
        SendMessageW(app.canvas, WM_MOUSEWHEEL, MAKEWPARAM(0, WHEEL_DELTA), MAKELPARAM(at0.x, at0.y));
    CHECK(app.zoom_count == n + 1 && app.zoom > z * 2);
    command(ZOOM_BACK);
    CHECK(app.zoom == z && !dist(app.center, v(120, 90)));
    for (int i = 0; i < 70; i++) {
        app.center = v(i, 100);
        remember_zoom();
        remember_zoom();
    }
    CHECK(app.zoom_count == 50);
    app.center = v(90, 100);
    for (int i = 69; i >= 20; i--) {
        CHECK(previous_zoom());
        CHECK(!dist(app.center, v(i, 100)));
    }
    CHECK(!previous_zoom());
    remember_zoom();
    app.above = above;
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    CHECK(!app.zoom_count);
    check_ui_idle();
}

static bool menu_enabled(int cmd);
static bool menu_checked(int cmd);
static void check_fit_corners(void) {
    CHECK(app.fit_box.valid);
    V3 back = {sin(app.yaw) * cos(app.pitch), sin(app.pitch), cos(app.yaw) * cos(app.pitch)};
    V3 right = {cos(app.yaw), 0, -sin(app.yaw)}, up = normal3(back, right);
    double aspect = (double)app.width / app.height;
    for (int i = 0; i < 8; i++) {
        V3 lo = app.fit_box.lo, hi = app.fit_box.hi;
        V3 v0 = {(i & 1 ? hi.x : lo.x) - app.target.x, (i & 2 ? hi.y : lo.y) - app.eye,
                 (i & 4 ? hi.z : lo.z) - app.target.y};
        double depth = app.distance - dot3(v0, back);
        double size = orthographic_view() ? app.distance * .52 : depth * tan(app.fov * PI / 360);
        CHECK(size > 0 && fabs(dot3(v0, right)) <= size * aspect + .001 && fabs(dot3(v0, up)) <= size + .001);
    }
}
static void overview_commands(void) {
    command(NEW_PLAN);
    room_box(0, 0, 540, 192);
    Json *p = plan(), *upper = new_floor(p, 1, NULL, NULL);
    CHECK(wall_add(p, id(upper), v(900, 40), v(1100, 40), 6, "wall"));
    Json *line = create(p, "cadShapes", level_id());
    setstr(line, "kind", "line");
    Json *pts = put(line, "pts", node(ARRAY));
    push(pts, point(v(21000, 3000)));
    push(pts, point(v(21100, 3000)));
    changed(true);
    CHECK(command_id("view.frame3d") == FIT_MODEL);
    CHECK(command_id("framing.overview") == FRAME_VIEW);
    CHECK(command_id("cameras.exitView") == EXIT_CAMERA);
    command(FIT_MODEL);
    CHECK(view_count() == 2 && app.view == ORBIT_VIEW && !app.camera_moved);
    CHECK(app.fit_box.hi.x > 1099 && app.fit_box.hi.x < 1200);
    check_fit_corners();
    int home = command_id("view3d.resetHouse"), ground = command_id("view3d.aboveGround");
    CHECK(home && ground && menu_enabled(home) && menu_enabled(ground));
    CHECK(SendMessageW(app.camera_bar, TB_ISBUTTONENABLED, home, 0));
    if (!menu_checked(ground))
        command(ground);
    command(NAV_PAN);
    nav_press(WM_LBUTTONDOWN);
    nav_drag(3, v(9000, 2000));
    nav_release();
    CHECK(fabs(app.target.x) > 1500);
    command(NAV_SPIN);
    command(home);
    CHECK(!app.spin && !app.camera_moved && menu_checked(NAV_ORBIT));
    V3 lo = app.fit_box.lo, hi = app.fit_box.hi;
    V middle = v((lo.x + hi.x) * .5, (lo.z + hi.z) * .5);
    double center_height = (lo.y + hi.y) * .5, radius = app.distance;
    CHECK(dist(app.target, middle) < .001 && fabs(app.eye - center_height) < .001);
    check_fit_corners();
    nav_press(WM_LBUTTONDOWN);
    for (int i = 0; i < 128; i++) {
        nav_drag(3, v(16, -12));
        CHECK(dist(app.target, middle) < .001 && fabs(app.eye - center_height) < .001);
        CHECK(fabs(app.distance - radius) < .001);
        CHECK(app.eye + app.distance * sin(app.pitch) >= grade_height(plan()));
    }
    nav_release();
    CHECK(!app.spin);
    command(ground);
    CHECK(!menu_checked(ground));
    nav_orbit(0, -2., false);
    CHECK(app.eye + app.distance * sin(app.pitch) < grade_height(plan()));
    command(ground);
    CHECK(menu_checked(ground) && app.eye + app.distance * sin(app.pitch) >= grade_height(plan()));
    command(home);
    check_fit_corners();
    view_arrange((RECT){0, 0, 1250, 490});
    check_fit_corners();
    double wide_distance = app.distance;
    view_arrange((RECT){0, 0, 350, 940});
    CHECK(app.distance > wide_distance * 1.5);
    check_fit_corners();
    move_camera('I');
    CHECK(app.camera_moved);
    double manual = app.distance;
    view_arrange((RECT){0, 0, 1250, 490});
    CHECK(app.distance == manual);
    command(FIT_MODEL);
    CHECK(!app.camera_moved && app.view == ORBIT_VIEW && view_count() == 2);
    check_fit_corners();
    command(CAM_ORTHO);
    CHECK(app.view == ISO_VIEW && orthographic_view() && is(app.lens, "view", "ortho-overview"));
    check_fit_corners();
    command(FIT_MODEL);
    CHECK(app.view == ISO_VIEW && orthographic_view() && is(app.lens, "view", "ortho-overview"));
    check_fit_corners();
    command(EXIT_CAMERA);
    CHECK(view_count() == 2 && app.view == ORBIT_VIEW);
    command(CAM_ORTHO_FLOOR);
    CHECK(app.view == FLOOR_VIEW && orthographic_view() && is(app.lens, "view", "floor-overview"));
    CHECK(app.fit_box.hi.x < 600);
    check_fit_corners();
    command(UP_FLOOR);
    CHECK(app.level == 1 && orthographic_view() && is(app.lens, "levelId", level_id()) &&
          app.fit_box.lo.x > 850);
    check_fit_corners();
    command(DOWN_FLOOR);
    CHECK(!app.level && orthographic_view() && app.fit_box.hi.x < 600);
    command(VIEW_CLOSE_ALL);
    CHECK(!view_active());
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static int save_overview_test(HWND h) {
    check_control_text(h, 300, L"Overview 1");
    return IDOK;
}
static int save_section_test(HWND h) {
    check_control_text(h, 300, L"Section 1");
    inspector_change(h, 0, L"   West detail   ");
    return IDOK;
}
static int edit_section_test(HWND h) {
    check_control_text(h, 300, L"West detail");
    inspector_change(h, 0, L" ");
    check_control_text(h, 13, L"Enter a view name.");
    inspector_change(h, 0, L" Side detail ");
    check_control_text(h, 13, L"");
    CHECK(!IsWindowEnabled(GetDlgItem(h, 308)));
    inspector_choose(h, 7, L"Custom color");
    CHECK(IsWindowEnabled(GetDlgItem(h, 308)));
    inspector_change(h, 8, L"#ddeeff");
    inspector_page(h, L"Clipping");
    CHECK(!IsWindowEnabled(GetDlgItem(h, 305)));
    inspector_check(h, 4, true);
    CHECK(IsWindowEnabled(GetDlgItem(h, 305)));
    inspector_change(h, 5, L"125 in");
    check_control_text(h, 13, L"Enter a top elevation above the bottom.");
    inspector_change(h, 5, L"16 in");
    inspector_change(h, 6, L"105 in");
    inspector_change(h, 3, L"208 in");
    inspector_check(h, 0, true);
    inspector_page(h, L"Position");
    inspector_change(h, 1, L"100 in");
    inspector_change(h, 2, L"85 in");
    inspector_change(h, 3, L"260 in");
    inspector_page(h, L"Clipping");
    CHECK(!IsDlgButtonChecked(h, 300));
    return IDOK;
}
static int edit_section_line(HWND h) {
    check_dimension(h, 4, 60);
    inspector_change(h, 3, L"20 in");
    check_control_text(h, 13, L"Move the endpoints at least a quarter inch apart.");
    inspector_change(h, 3, L"66 in");
    check_dimension(h, 4, 46);
    return IDOK;
}
static int edit_section_point(HWND h) {
    inspector_change(h, 1, L"31 in");
    inspector_check(h, 2, true);
    return IDOK;
}
static int edit_section_title(HWND h) {
    check_control_text(h, 16, L"Window");
    CHECK(SetDlgItemTextW(h, 16, L"  Window\r\nHeader  "));
    dialog_press(h, IDOK);
    return IDOK;
}
static void saved_camera_commands(void) {
    command(NEW_PLAN);
    room_box(0, 0, 240, 180);
    Json *p = plan(), *original = new_camera(p, floor_data(), CAM_SECTION, v(0, 70), v(240, 70), NULL, 1.5);
    CHECK(original && is(original, "label", "A"));
    changed(true);
    command(ORBIT_VIEW);
    expect_inspector(L"Save Camera", save_overview_test);
    command(CAM_SAVE);
    CHECK(current_camera() && is(current_camera(), "name", "Overview 1"));
    Json *overview = current_camera();
    double dist0 = app.distance;
    move_camera('I');
    CHECK(app.camera_moved && app.distance < dist0);
    command(CAM_RESET);
    CHECK(!app.camera_moved && fabs(app.distance - dist0) < .001);
    move_camera('I');
    double updated = app.distance;
    command(CAM_SAVE);
    CHECK(current_camera() == overview && !app.camera_moved && fabs(app.distance - updated) < .001);
    CHECK(count(get(plan(), "cameras")) == 2);
    command(EXIT_CAMERA);
    command(LOAD_CAMERA);
    CHECK(current_camera() == overview && fabs(app.distance - updated) < .001);
    command(EXIT_CAMERA);
    CHECK(open_camera(original));
    expect_inspector(L"Save Camera", save_section_test);
    command(SAVE_CAMERA);
    Json *c = current_camera();
    CHECK(c && c != original && is(c, "name", "West detail") && is(c, "label", "B") && !flag(c, "fit"));
    CHECK(is(original, "label", "A") && count(get(plan(), "cameras")) == 3);
    expect_inspector(L"Specification", edit_section_test);
    command(CAM_EDIT);
    CHECK(is(c, "name", "Side detail") && is(c, "backdrop", "custom") && is(c, "backdropColor", "#ddeeff"));
    Json *s = get(c, "section"), *clip = get(s, "clipY");
    CHECK(count(clip) == 2 && at(clip, 0)->number == 16 && at(clip, 1)->number == 105);
    CHECK(fabs(length(vec(s)) - 208) < 1e-6);
    CHECK(dist(mul(add(pt(s, "a"), pt(s, "b")), .5), v(100, 85)) < .001);
    CHECK(!flag(c, "fit") && num(c, "fov") == 260);
    CHECK(!get(c, "_maxY") && !get(c, "_angle"));
    V a = v(-42, 20), b = v(-42, 80), t = v(-128, 32), q = v(-160, 60), e = v(-168, 96);
    CHECK(section_note(c, DIMENSION, a, b, NULL));
    CHECK(section_note(c, TEXT_TOOL, t, t, "Window"));
    CHECK(section_note(c, LINE_TOOL, q, e, NULL));
    changed(true);
    CHECK(section_pointer(WM_LBUTTONDOWN, 0, section_pixel(a)));
    CHECK(section_pointer(WM_LBUTTONUP, 0, section_pixel(a)));
    expect_inspector(L"Section Annotation", edit_section_line);
    command(SPEC);
    CHECK(num(get(at(get(c, "notes"), 0), "b"), "y") == 66);
    CHECK(section_pointer(WM_LBUTTONDOWN, 0, section_pixel(t)));
    CHECK(section_pointer(WM_LBUTTONUP, 0, section_pixel(t)));
    expect_inspector(L"Section Annotation", edit_section_point);
    expect_step((DialogStep){208, L"Text in Section", NULL, edit_section_title});
    command(SPEC);
    Json *note = at(get(c, "notes"), 1);
    CHECK(is(note, "text", "Window\nHeader") && pt(note, "a").y == 31);
    CHECK(section_pointer(WM_LBUTTONDOWN, MK_SHIFT, section_pixel(a)));
    CHECK(section_pointer(WM_LBUTTONDOWN, MK_CONTROL, section_pixel(q)));
    CHECK(section_pointer(WM_LBUTTONDOWN, MK_SHIFT, section_pixel(a)));
    key_event(app.gl, VK_DELETE, false, false, false);
    CHECK(!section_selected() && count(get(c, "notes")) == 1 && is(at(get(c, "notes"), 0), "kind", "dim"));
    command(UNDO);
    c = current_camera();
    CHECK(c && count(get(c, "notes")) == 3);
    command(REDO);
    c = current_camera();
    CHECK(c && count(get(c, "notes")) == 1);
    CHECK(section_pointer(WM_LBUTTONDOWN, MK_CONTROL, section_pixel(a)));
    key_event(app.gl, VK_BACK, false, false, false);
    CHECK(!get(c, "notes"));
    command(VIEW_CLOSE_ALL);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}

static void check_signature(const wchar_t *path, const char *start) {
    FILE *f = _wfopen(path, L"rb");
    char line[256];
    size_t n = strlen(start);
    CHECK(f && n < sizeof line && fread(line, 1, n, f) == n && !fclose(f));
    line[n] = 0;
    if (memcmp(line, start, n))
        fprintf(stderr, "Expected [%s], got [%s]\n", start, line);
    CHECK(!memcmp(line, start, n));
}
static int change_drawing_during_export(HWND h);
static void change_export_floor(void);
static int empty_model_dialog(HWND h) {
    CHECK(!IsWindowEnabled(GetDlgItem(h, IDOK)));
    check_control_text(h, 13, L"No 3D geometry to export with these settings.");
    return IDCANCEL;
}
static int export_pair(HWND h) {
    wchar_t msg[512];
    check_combo_value(h, 0, L"Binary glTF (.glb)");
    CHECK(!IsWindowEnabled(GetDlgItem(h, 301)) && !IsWindowEnabled(GetDlgItem(h, 302)) &&
          !IsWindowEnabled(GetDlgItem(h, 303)) && !IsWindowEnabled(GetDlgItem(h, 304)));
    CHECK(GetDlgItemTextW(h, 13, msg, COUNT(msg)) && wcsstr(msg, L"triangles"));
    inspector_choose(h, 0, L"Wavefront OBJ + MTL");
    CHECK(IsWindowEnabled(GetDlgItem(h, 301)) && IsWindowEnabled(GetDlgItem(h, 303)));
    CHECK(IsDlgButtonChecked(h, 303) == BST_CHECKED);
    inspector_choose(h, 1, L"Feet");
    inspector_check(h, 3, false);
    inspector_page(h, L"Include");
    for (int i = 0; i < 5; i++) {
        CHECK(IsDlgButtonChecked(h, 300 + i) == (i == 4 ? BST_UNCHECKED : (UINT)BST_CHECKED));
        inspector_check(h, i, i == 4);
    }
    CHECK(GetDlgItemTextW(h, 13, msg, COUNT(msg)) && wcsstr(msg, L"triangles"));
    CHECK(IsWindowEnabled(GetDlgItem(h, IDOK)));
    return IDOK;
}
static int export_pair_again(HWND h) {
    check_combo_value(h, 0, L"Wavefront OBJ + MTL");
    check_combo_value(h, 1, L"Feet");
    CHECK(!IsDlgButtonChecked(h, 303));
    inspector_page(h, L"Include");
    for (int i = 0; i < 5; i++)
        CHECK(IsDlgButtonChecked(h, 300 + i) == (i == 4 ? (UINT)BST_CHECKED : BST_UNCHECKED));
    return IDOK;
}
static int export_option;
static int export_other_model(HWND h) {
    wchar_t info[512];
    int cmd = export_option;
    CHECK(IsWindowEnabled(GetDlgItem(h, IDOK)));
    CHECK(!!IsWindowEnabled(GetDlgItem(h, 301)) ==
          (cmd == OBJ_FILE || cmd == STUDIO_FILE || cmd == DXF3D_FILE));
    CHECK(!!IsWindowEnabled(GetDlgItem(h, 302)) == (cmd == STL_FILE));
    CHECK(!!IsWindowEnabled(GetDlgItem(h, 303)) == (cmd == OBJ_FILE || cmd == DAE_FILE));
    CHECK(!!IsWindowEnabled(GetDlgItem(h, 304)) == (cmd == DXF3D_FILE));
    CHECK(!IsWindowEnabled(GetDlgItem(h, 305)));
    if (cmd == STL_FILE) {
        inspector_choose(h, 2, L"1:48");
        CHECK(GetDlgItemTextW(h, 13, info, COUNT(info)) && wcsstr(info, L"Print size") &&
              wcsstr(info, L"mm high"));
    }
    if (cmd == DXF3D_FILE) {
        inspector_check(h, 4, true);
        CHECK(IsWindowEnabled(GetDlgItem(h, 305)));
        inspector_choose(h, 5, L"AutoCAD 2013");
        inspector_check(h, 4, false);
    }
    if (cmd == OBJ_FILE || cmd == DAE_FILE)
        inspector_check(h, 3, true);
    return IDOK;
}
static void model_export_commands(const wchar_t *dir) {
    command(NEW_PLAN);
    expect_inspector(L"Export 3D Model", empty_model_dialog);
    command(MODEL_EXPORT);
    room_box(0, 0, 240, 180);
    changed(true);
    expect_inspector(L"Export 3D Model", change_drawing_during_export);
    command(MODEL_EXPORT);
    check_ui_idle();
    wchar_t obj[1024], mtl[1024], file[1024];
    swprintf(obj, COUNT(obj), L"%ls\\Oak plan.obj", dir);
    swprintf(mtl, COUNT(mtl), L"%ls\\Oak plan.mtl", dir);
    CHECK(save_bytes(obj, "previous object") && save_bytes(mtl, "prior material"));
    for (int i = 0; i < 4; i++) {
        expect_inspector(L"Export 3D Model", i ? export_pair_again : export_pair);
        expect_file(true, L"obj", !i ? NULL : i == 1 ? mtl : obj);
        if (i == 1)
            expect_prompt(L"HomeCraft", L"Use a filename matching", IDOK);
        else if (i >= 2)
            expect_prompt(L"Export 3D Model", L"Replace the existing material file Oak plan.mtl",
                          i == 2 ? IDNO : IDYES);
        command(MODEL_EXPORT);
        check_ui_idle();
        check_signature(obj, i == 3 ? "# HomeCraft, ft, Y up\nmtllib Oak plan.mtl\n" : "previous object");
        check_signature(mtl, i == 3 ? "newmtl mat0" : "prior material");
    }
    // A floor change in either modal prompt cancels both output files.
    for (int i = 0; i < 2; i++) {
        CHECK(save_bytes(obj, "previous object") && save_bytes(mtl, "prior material"));
        expect_inspector(L"Export 3D Model", export_pair_again);
        expect_file(true, L"obj", obj);
        if (!i)
            before_file_answer = change_export_floor;
        else {
            expect_prompt(L"Export 3D Model", L"Replace the existing material file", IDYES);
            before_prompt_answer = change_export_floor;
        }
        command(MODEL_EXPORT);
        CHECK(app.level == 1 && !before_file_answer && !before_prompt_answer);
        app.level = 0;
        check_ui_idle();
        check_signature(obj, "previous object");
        check_signature(mtl, "prior material");
    }
    CHECK(DeleteFileW(obj) && DeleteFileW(mtl));
    // A maximum-length leaf must leave room for safe temporary writes of both files.
    wchar_t name[252];
    for (int i = 0; i < 251; i++)
        name[i] = L'X';
    name[251] = 0;
    const wchar_t *prefix = wcsncmp(dir, L"\\\\", 2) ? L"\\\\?\\" : L"\\\\?\\UNC\\";
    const wchar_t *base = wcsncmp(dir, L"\\\\", 2) ? dir : dir + 2;
    swprintf(obj, COUNT(obj), L"%ls%ls\\%ls.obj", prefix, base, name);
    swprintf(mtl, COUNT(mtl), L"%ls%ls\\%ls.mtl", prefix, base, name);
    CHECK(save_bytes(obj, "before") && save_bytes(mtl, "materials"));
    expect_inspector(L"Export 3D Model", export_pair_again);
    expect_file(true, L"obj", obj);
    expect_prompt(L"Export 3D Model", L"Replace the existing material file", IDYES);
    command(MODEL_EXPORT);
    check_ui_idle();
    check_signature(obj, "# HomeCraft, ft, Y up\nmtllib XXXXX");
    check_signature(mtl, "newmtl mat0");
    CHECK(DeleteFileW(obj) && DeleteFileW(mtl));
    const struct {
        int command;
        const wchar_t *extension;
        const char *prefix;
    } formats[] = {{GLB_FILE, L"glb", "glTF"},
                   {GLTF_FILE, L"gltf", "{"},
                   {OBJ_FILE, L"zip", "PK\3\4"},
                   {DAE_FILE, L"zip", "PK\3\4"},
                   {USDZ_FILE, L"usdz", "PK\3\4"},
                   {STUDIO_FILE, L"3ds", "MM"},
                   {STL_FILE, L"stl", "HomeCraft, binary STL"},
                   {DXF3D_FILE, L"dxf", "0\nSECTION"}};
    for (int i = 0; i < COUNT(formats); i++) {
        swprintf(file, COUNT(file), L"%ls\\My House.%ls", dir, formats[i].extension);
        export_option = formats[i].command;
        expect_inspector(L"Export 3D Model", export_other_model);
        expect_file(true, formats[i].extension, file);
        command(export_option);
        check_ui_idle();
        check_signature(file, formats[i].prefix);
        CHECK(DeleteFileW(file));
    }
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}

static void held_key(int key, bool held) {
    BYTE state[256];
    CHECK(GetKeyboardState(state));
    state[key] = held ? 128 : 0;
    CHECK(SetKeyboardState(state));
    MSG m = {.hwnd = app.canvas,
             .message = key == VK_MENU ? (held ? WM_SYSKEYDOWN : WM_SYSKEYUP) : (held ? WM_KEYDOWN : WM_KEYUP),
             .wParam = (WPARAM)key};
    if (!desktop_input(&m))
        DispatchMessageW(&m);
    CHECK(!IsWindowVisible(app.main));
}
static void modifier_commands(void) {
    command(NEW_PLAN);
    BYTE saved[256], off[256] = {0};
    CHECK(GetKeyboardState(saved) && SetKeyboardState(off));
    Json *prefs = app.prefs;
    app.prefs = copy(prefs);
    setnum(app.prefs, "grid", 12);
    setnum(app.prefs, "angleStep", 15);
    setbool(app.prefs, "angleSnaps", true);
    setbool(app.prefs, "gridSnaps", true);
    setbool(app.prefs, "objectSnaps", false);
    app.center = v(app.width * .5, app.height * .5);
    app.zoom = 1;
    HWND canvas = app.canvas;
    int tools[] = {LINE_TOOL, SITE_FENCE, NOTE_LEADER, DIM_POINTS, COLD};
    for (int i = 0; i < COUNT(tools); i++) {
        command(tools[i]);
        SendMessageW(canvas, WM_LBUTTONDOWN, MK_LBUTTON, MAKELPARAM(24, 24));
        SendMessageW(canvas, WM_LBUTTONUP, 0, MAKELPARAM(24, 24));
        SendMessageW(canvas, WM_MOUSEMOVE, 0, MAKELPARAM(74, 34));
        V expected = app.end;
        if (dist(expected, v(74, 34)) < .01)
            fprintf(stderr, "Tool %d unsnapped\n", tools[i]);
        CHECK(!app.drag && dist(expected, v(74, 34)) > .01);
        held_key(VK_CONTROL, true);
        if (dist(app.end, v(74, 34)) > .01)
            fprintf(stderr, "Tool %d lost ctrl at %.3f %.3f\n", tools[i], app.end.x, app.end.y);
        CHECK(dist(app.end, v(74, 34)) < .01);
        held_key(VK_CONTROL, false);
        CHECK(dist(expected, app.end) < .01);
        held_key(VK_SHIFT, true);
        if (i < 4)
            CHECK(fabs(app.end.y - 24) < .01);
        held_key(VK_SHIFT, false);
        CHECK(dist(app.end, expected) < .01);
        command(SELECT_TOOL);
        CHECK(!app.drag && !dirty(&app.doc));
    }
    command(STAIR);
    app.stair_down = false;
    for (int i = 0; i < 2; i++) {
        if (i)
            held_key(VK_MENU, true);
        SendMessageW(canvas, WM_LBUTTONDOWN, MK_LBUTTON, MAKELPARAM(240, 300));
        SendMessageW(canvas, WM_MOUSEMOVE, MK_LBUTTON, MAKELPARAM(240, 156));
        CHECK(app.drag == 1 && app.press_alt == (i != 0));
        held_key(VK_MENU, !i);
        SendMessageW(canvas, WM_LBUTTONUP, 0, MAKELPARAM(240, 156));
        if (!i)
            held_key(VK_MENU, false);
        Json *stairs = get(plan(), "stairs");
        CHECK(count(stairs) == 1 && flag(at(stairs, 0), "down") == !!i);
        command(UNDO);
        CHECK(!dirty(&app.doc));
    }
    command(SELECT_TOOL);
    room_box(96, 96, 240, 180);
    changed(true);
    Json *w = at(get(plan(), "walls"), 0);
    select_one(w);
    SendMessageW(canvas, WM_LBUTTONDOWN, MK_LBUTTON, MAKELPARAM(216, 96));
    SendMessageW(canvas, WM_MOUSEMOVE, MK_LBUTTON, MAKELPARAM(264, 120));
    CHECK(app.drag == 1 && app.sel == w && fabs(app.end.x - 216) < .01);
    held_key(VK_MENU, true);
    CHECK(app.end.x > 250);
    held_key(VK_MENU, false);
    CHECK(fabs(app.end.x - 216) < .01);
    abort_pointer();
    select_one(NULL);
    setbool(app.prefs, "objectSnaps", true);
    setbool(app.prefs, "showSnap", true);
    command(LINE_TOOL);
    SendMessageW(canvas, WM_MOUSEMOVE, 0, MAKELPARAM(101, 100));
    CHECK(app.snap_active);
    held_key('S', true);
    CHECK(!app.snap_active);
    held_key('S', false);
    CHECK(app.snap_active);
    command(SELECT_TOOL);
    CHECK(SetKeyboardState(saved));
    drop(app.prefs);
    app.prefs = prefs;
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}

static int dialog_metric(HWND h) {
    CHECK(!child_shown(GetDlgItem(h, 14)));
    check_combo_value(h, 0, L"Use plan units");
    CHECK(IsWindowEnabled(GetDlgItem(h, 301)));
    inspector_choose(h, 0, L"Inches");
    inspector_choose(h, 1, L"1/64");
    for (const wchar_t *const *s = (const wchar_t *[]){L"Meters", L"Centimeters", L"Millimeters", NULL}; *s;
         s++) {
        inspector_choose(h, 0, *s);
        CHECK(!IsWindowEnabled(GetDlgItem(h, 301)));
    }
    inspector_choose(h, 2, L"Degrees, minutes, seconds");
    return IDOK;
}
static int dialog_imperial(HWND h) {
    check_combo_value(h, 0, L"Millimeters");
    check_combo_value(h, 1, L"1/64");
    check_combo_value(h, 2, L"Degrees, minutes, seconds");
    CHECK(!IsWindowEnabled(GetDlgItem(h, 301)));
    inspector_choose(h, 0, L"Inches");
    CHECK(IsWindowEnabled(GetDlgItem(h, 301)));
    return IDOK;
}
static int dialog_cancel_format(HWND h) {
    inspector_choose(h, 0, L"Meters");
    inspector_choose(h, 2, L"Decimal degrees");
    return IDCANCEL;
}
static int dialog_plan_format(HWND h) {
    check_combo_value(h, 0, L"Inches");
    check_combo_value(h, 2, L"Degrees, minutes, seconds");
    inspector_choose(h, 0, L"Use plan units");
    inspector_choose(h, 1, L"Use plan precision");
    inspector_choose(h, 2, L"Decimal degrees");
    return IDOK;
}
static int dialog_measurements(HWND h) {
    CHECK(child_shown(GetDlgItem(h, 14)));
    check_control_text(h, 300, L"2' 1\"");
    inspector_change(h, 0, L"30 in - 5 in");
    inspector_change(h, 1, L"24 + 1.5");
    dialog_press(h, 14);
    check_control_text(h, 300, L"635 mm");
    check_control_text(h, 301, L"25°30'");
    check_control_text(h, 302, L"-15°15'");
    inspector_change(h, 0, L"254 / 2");
    inspector_change(h, 1, L"10°30' + 2°15'");
    inspector_change(h, 2, L"-10d20m30s");
    dialog_press(h, 14);
    check_control_text(h, 300, L"5\"");
    check_control_text(h, 301, L"12°45'");
    check_control_text(h, 302, L"-10°20'30\"");
    inspector_change(h, 0, L"5 1/64");
    dialog_press(h, 14);
    check_control_text(h, 300, L"5 1/64\"");
    check_control_text(h, 302, L"-10°20'30\"");
    return IDOK;
}
static int dialog_style_reset(HWND h) {
    check_control_text(h, 300, L"5 1/64\"");
    dialog_press(h, 14);
    check_control_text(h, 300, L"5\"");
    check_control_text(h, 301, L"12.75");
    return IDOK;
}
static void number_style_commands(void) {
    command(NEW_PLAN);
    Json *values = node(OBJECT);
    setnum(values, "width", 25);
    setnum(values, "angle", 0);
    setnum(values, "slope", -15.25);
    const Setting fields[] = {{L"Measurements", "width", L"Width", POSITIVE},
                              {L"Measurements", "angle", L"Rotation", DEGREES},
                              {L"Measurements", "slope", L"Slope", ANGLE_VALUE}};
    Inspector ui = {L"Measurements", values, fields, COUNT(fields), app.main};
    const wchar_t *style = L"Dialog Number and Angle Style";
    expect_inspector(ui.title, dialog_measurements);
    expect_inspector(style, dialog_metric);
    expect_inspector(style, dialog_imperial);
    expect_inspector(style, dialog_cancel_format);
    CHECK(inspect_settings(&ui));
    CHECK(fabs(num(values, "width") - 5.015625) < 1e-8 && fabs(num(values, "angle") - 12.75 * PI / 180) < 1e-8);
    CHECK(fabs(num(values, "slope") + 10 + 20. / 60 + 30. / 3600) < 1e-8);
    uint64_t hash = json_stamp(0, values);
    expect_inspector(ui.title, dialog_style_reset);
    expect_inspector(style, dialog_plan_format);
    CHECK(inspect_settings(&ui) && hash == json_stamp(0, values));
    CHECK(units(plan()) == FEET && !dirty(&app.doc));
    drop(values);
    check_ui_idle();
}

static int ifc_export_project(HWND h) {
    check_control_text(h, 300, L"Converted house");
    inspector_change(h, 0, L"Oak Lane 日本");
    inspector_change(h, 1, L"Test Designer");
    inspector_change(h, 2, L"Design Office");
    inspector_page(h, L"Include");
    for (int i = 0; i < 7; i++)
        CHECK(IsDlgButtonChecked(h, 300 + i));
    inspector_check(h, 6, false);
    return IDOK;
}
static void exchange_commands(const wchar_t *dir) {
    command(NEW_PLAN);
    wchar_t input[1024], house[1024], ifc[1024], bad[1024];
    swprintf(input, COUNT(input), L"%ls\\Example.plan", dir);
    swprintf(bad, COUNT(bad), L"%ls\\Incomplete.plan", dir);
    swprintf(house, COUNT(house), L"%ls\\Converted house.house", dir);
    swprintf(ifc, COUNT(ifc), L"%ls\\Exported.ifc", dir);
    BYTE data[8192], readback[8192];
    size_t n = (size_t)binary_plan_room_bytes(data);
    FILE *f = _wfopen(input, L"wbx");
    CHECK(f && fwrite(data, 1, n, f) == n && !fclose(f));
    CHECK(save_bytes(bad, "damaged"));
    setstr(plan(), "test", "unsaved");
    changed(true);
    expect_file(false, L"plan", bad);
    expect_prompt(L"HomeCraft", L"valid binary .plan", IDOK);
    command(BINARY_PLAN_OPEN);
    CHECK(is(plan(), "test", "unsaved") && dirty(&app.doc));
    unsigned prior_instance = app.doc.instance;
    before_prompt_answer = edit_during_save_prompt;
    expect_file(false, L"plan", input);
    expect_prompt(L"Import Binary Plan", L"2 cabinets, 1 fixtures", IDOK);
    command(BINARY_PLAN_OPEN);
    CHECK(!before_prompt_answer && app.doc.instance == prior_instance);
    CHECK(is(plan(), "promptDraft", "pending") && is(plan(), "test", "unsaved"));
    unset(plan(), "promptDraft");
    for (int i = 0; i < 3; i++) {
        expect_file(false, L"plan", input);
        expect_prompt(L"Import Binary Plan", L"2 cabinets, 1 fixtures", i ? IDOK : IDCANCEL);
        if (i)
            expect_prompt(L"HomeCraft", L"Save changes", i == 1 ? IDCANCEL : IDNO);
        command(BINARY_PLAN_OPEN);
        check_ui_idle();
        if (i < 2)
            CHECK(is(plan(), "test", "unsaved") && dirty(&app.doc));
    }
    CHECK(!get(plan(), "test") && dirty(&app.doc) && !*app.path && app.faces.n == 2);
    CHECK(count(get(plan(), "objects")) == 3 && count(get(plan(), "openings")) == 2);
    expect_file(true, L"house", house);
    command(SAVE_PLAN);
    CHECK(!dirty(&app.doc) && !wcscmp(app.path, house));
    command(NEW_PLAN);
    expect_file(false, L"house", house);
    command(OPEN_PLAN);
    CHECK(!dirty(&app.doc) && app.faces.n == 2 && count(get(plan(), "objects")) == 3);
    CHECK(is(at(get(plan(), "objects"), 2), "catalogId", "fx-fridge-french-36"));
    CHECK(count(get(plan(), "openings")) == 2 && num(at(get(plan(), "levels"), 0), "height") == 109.125);
    f = _wfopen(input, L"rb");
    CHECK(f && fread(readback, 1, sizeof readback, f) == n && feof(f) && !fclose(f) &&
          !memcmp(data, readback, n));
    Json *prior = copy(get(app.prefs, "ifc"));
    unset(app.prefs, "ifc");
    expect_inspector(L"Export IFC", ifc_export_project);
    expect_file(true, L"ifc", ifc);
    expect_prompt(L"HomeCraft", L"IFC model saved", IDOK);
    command(IFC_FILE);
    CHECK(!dirty(&app.doc) && !option(get(app.prefs, "ifc"), "site", true));
    check_signature(ifc, "ISO-10303-21;");
    prior_instance = app.doc.instance;
    before_prompt_answer = edit_during_save_prompt;
    expect_file(false, L"ifc", ifc);
    expect_prompt(L"Import IFC Building", L"Oak Lane 日本", IDOK);
    command(IFC_OPEN);
    CHECK(!before_prompt_answer && app.doc.instance == prior_instance);
    CHECK(is(plan(), "promptDraft", "pending") && !wcscmp(app.path, house));
    unset(plan(), "promptDraft");
    for (int i = 0; i < 2; i++) {
        expect_file(false, L"ifc", ifc);
        expect_prompt(L"Import IFC Building", L"Oak Lane 日本", i ? IDOK : IDCANCEL);
        command(IFC_OPEN);
        check_ui_idle();
        if (!i)
            CHECK(!dirty(&app.doc) && !wcscmp(app.path, house));
    }
    CHECK(dirty(&app.doc) && !*app.path && app.faces.n == 2);
    CHECK(count(get(plan(), "openings")) == 2 && count(get(plan(), "objects")) == 3);
    if (prior)
        put(app.prefs, "ifc", prior);
    else
        unset(app.prefs, "ifc");
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    CHECK(DeleteFileW(house) && DeleteFileW(input) && DeleteFileW(ifc) && DeleteFileW(bad));
    check_ui_idle();
}

static int change_drawing_during_export(HWND h) {
    CHECK(GetDlgItem(h, 300));
    app.doc.revision++;
    return IDOK;
}
static int accept_current_drawing(HWND h) {
    check_combo_value(h, 0, L"Current floor");
    return IDOK;
}
static void change_export_floor(void) {
    CHECK(app.level == 0);
    app.level = 1;
}
static int all_floor_drawing(HWND h) {
    check_combo_value(h, 0, L"All floors (prefix layers with floor name)");
    inspector_choose(h, 2, L"Millimeters");
    inspector_choose(h, 3, L"1:100");
    inspector_page(h, L"File");
    check_combo_value(h, 0, L"DXF (ASCII)");
    check_combo_value(h, 1, L"AutoCAD 2000");
    CHECK(IsWindowEnabled(GetDlgItem(h, 301)) && !IsWindowEnabled(GetDlgItem(h, 302)));
    combo_select(h, 300, 1);
    CHECK(!IsWindowEnabled(GetDlgItem(h, 301)) && IsWindowEnabled(GetDlgItem(h, 302)));
    inspector_choose(h, 2, L"AutoCAD 2010");
    combo_select(h, 300, 0);
    for (int i = 0; i < 3; i++) {
        inspector_page(h, L"Drawing");
        inspector_check(h, 6, i == 1);
        inspector_page(h, L"File");
        check_combo_value(h, 1, i == 1 ? L"AutoCAD 2000" : L"AutoCAD 2004");
        CHECK(!IsWindowEnabled(GetDlgItem(h, 302)) && !!IsWindowEnabled(GetDlgItem(h, 301)) == (i == 1));
    }
    return IDOK;
}
static int current_floor_drawing(HWND h) {
    check_combo_value(h, 0, L"Current floor");
    check_combo_value(h, 2, L"Millimeters");
    CHECK(IsDlgButtonChecked(h, 306) == BST_UNCHECKED);
    inspector_check(h, 6, true);
    inspector_page(h, L"File");
    check_combo_value(h, 1, L"AutoCAD 2000");
    check_combo_value(h, 2, L"AutoCAD 2010");
    return IDOK;
}
static int ground_floor_layers(HWND h) {
    HWND list = GetDlgItem(h, 13);
    int n = ListView_GetItemCount(list);
    CHECK(n >= 2);
    dialog_press(h, 12);
    CHECK(!IsWindowEnabled(GetDlgItem(h, IDOK)));
    int checked = 0;
    for (int i = 0; i < n; i++) {
        wchar_t name[512];
        ListView_GetItemText(list, i, 0, name, COUNT(name));
        if (!wcsncmp(name, L"Floor 1 - ", 10)) {
            ListView_SetCheckState(list, i, TRUE);
            checked++;
        }
    }
    CHECK(checked > 0 && checked < n);
    dialog_press(h, IDOK);
    return IDOK;
}
static int import_floors(HWND h) {
    check_combo_value(h, 2, L"Millimeters (file units)");
    check_combo_value(h, 4, L"Top left at plan origin");
    inspector_choose(h, 4, L"Keep source coordinates");
    render_diagram(h);
    dialog_press(h, 306);
    render_diagram(h);
    inspector_page(h, L"Objects");
    CHECK(IsWindowEnabled(GetDlgItem(h, 303)));
    return IDOK;
}
static int import_editable(HWND h) {
    check_combo_value(h, 4, L"Beside existing plan");
    inspector_choose(h, 5, L"Editable CAD objects");
    inspector_page(h, L"Objects");
    CHECK(!IsWindowEnabled(GetDlgItem(h, 303)));
    inspector_check(h, 0, false);
    inspector_check(h, 1, false);
    return IDOK;
}
static void drawing_exchange_commands(const wchar_t *dir) {
    command(NEW_PLAN);
    room_box(48, 60, 240, 180);
    CHECK(add_level(plan(), NULL, false));
    change_floor(1);
    room_box(408, 300, 180, 144);
    change_floor(0);
    changed(true);
    wchar_t path[1024], ground[1024];
    swprintf(path, COUNT(path), L"%ls\\Both levels.dxf", dir);
    swprintf(ground, COUNT(ground), L"%ls\\One level.dxf", dir);
    uint64_t revision = app.doc.revision;
    expect_inspector(L"Export Drawing", change_drawing_during_export);
    CHECK(export_drawing(DXF_FILE));
    CHECK(app.doc.revision == revision + 1 && !file_answers);
    app.doc.revision = revision;
    expect_inspector(L"Export Drawing", accept_current_drawing);
    expect_file(true, L"dxf", path);
    before_file_answer = change_export_floor;
    CHECK(export_drawing(DXF_FILE));
    CHECK(!before_file_answer && app.level == 1 && GetFileAttributesW(path) == INVALID_FILE_ATTRIBUTES);
    app.level = 0;
    expect_inspector(L"Export Drawing", all_floor_drawing);
    expect_file(true, L"dxf", path);
    command(DXF_ALL_FILE);
    check_ui_idle();
    DxfFile *file = read_dxf(path);
    CHECK(file && file->units == 4 && SAME(file->version, "AC1018") && file->count >= 8);
    CHECK(file->extent.valid && file->extent.hi.x / 25.4 >= 588);
    int n = file->count;
    free_dxf(file);
    expect_inspector(L"Export Drawing", current_floor_drawing);
    expect_file(true, L"dxf", ground);
    command(DXF_FILE);
    file = read_dxf(ground);
    CHECK(file && file->units == 4 && SAME(file->version, "AC1015") && file->count >= 4 && file->count < n);
    Bounds bounds = file->extent;
    free_dxf(file);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    expect_file(false, L"dxf", path);
    expect_inspector(L"Import Drawing", NULL);
    command(DXF_OPEN);
    CHECK(!dirty(&app.doc));
    expect_file(false, L"dxf", path);
    expect_inspector(L"Import Drawing", import_floors);
    expect_step((DialogStep){218, L"Import CAD Layers", NULL, ground_floor_layers});
    command(DXF_OPEN);
    CHECK(app.sel && dirty(&app.doc) && count(get(plan(), "cadImports")) == 1);
    Json *data = cad_source_data(plan(), app.sel);
    CHECK(is(data, "units", "mm") && is(app.sel, "name", "Both levels"));
    CHECK(dist(xy(app.sel), v(bounds.lo.x / 25.4, -bounds.hi.y / 25.4)) < .01);
    CHECK(fabs(num(data, "w") - (bounds.hi.x - bounds.lo.x) / 25.4) < .01);
    expect_file(false, L"dxf", ground);
    expect_inspector(L"Import Drawing", import_editable);
    command(DXF_OPEN);
    CHECK(count(get(plan(), "cadImports")) == 1 && count(get(plan(), "cadShapes")) >= 4);
    CHECK(!count(get(plan(), "annotations")));
    command(UNDO);
    CHECK(count(get(plan(), "cadImports")) == 1 && !count(get(plan(), "cadShapes")));
    command(UNDO);
    CHECK(!count(get(plan(), "cadImports")) && !count(get(plan(), "cadData")));
    CHECK(DeleteFileW(path) && DeleteFileW(ground));
    command(NEW_PLAN);
    check_ui_idle();
}

static int replace_painter_preferences(HWND h) {
    inspector_choose(h, 0, L"Object");
    Json *replacement = copy(get(app.prefs, "materials"));
    setstr(replacement, "scope", "floor");
    put(app.prefs, "materials", replacement);
    return IDOK;
}

static int room_paint_options(HWND h) {
    inspector_choose(h, 0, L"Room");
    inspector_check(h, 1, false);
    inspector_choose(h, 2, L"Floor");
    inspector_check(h, 3, false);
    inspector_choose(h, 4, L"Component");
    return IDOK;
}
static int change_during_finish_replacement(HWND h) {
    int row = (int)SendDlgItemMessageW(h, 11, LB_FINDSTRINGEXACT, (WPARAM)-1, (LPARAM)L"Blue");
    if (row < 0)
        row = (int)SendDlgItemMessageW(h, 11, LB_FINDSTRING, (WPARAM)-1, (LPARAM)L"Blue");
    CHECK(row >= 0);
    setstr(plan(), "duringReplace", "independent edit");
    return 1 + (int)SendDlgItemMessageW(h, 11, LB_GETITEMDATA, row, 0);
}
static int change_during_finish_copy(HWND h) {
    inspector_change(h, 3, L"Do not apply");
    setstr(plan(), "duringCopy", "keep");
    return IDOK;
}
static int change_during_finish_definition(HWND h) {
    inspector_page(h, L"General");
    inspector_change(h, 0, L"Do not apply");
    setstr(plan(), "duringDefinition", "keep");
    return IDOK;
}
static int specify_finish_copy(HWND h) {
    check_control_text(h, 300, L"Red");
    check_control_text(h, 303, L"Red 3");
    CHECK(IsWindowEnabled(GetDlgItem(h, 303)));
    inspector_choose(h, 2, L"Original throughout plan");
    CHECK(!IsWindowEnabled(GetDlgItem(h, 303)));
    inspector_choose(h, 2, L"Copy for these surfaces");
    CHECK(IsWindowEnabled(GetDlgItem(h, 303)));
    inspector_change(h, 3, L"   ");
    return IDOK;
}
static int specify_finish_original(HWND h) {
    inspector_choose(h, 2, L"Original throughout plan");
    return IDOK;
}
static int make_sunset_finish(HWND h) {
    inspector_page(h, L"General");
    check_control_text(h, 300, L"Red 3");
    inspector_change(h, 0, L"  Sunset mural ");
    inspector_change(h, 2, L"#D0502C");
    return IDOK;
}
static int make_ruby_finish(HWND h) {
    inspector_page(h, L"General");
    check_control_text(h, 300, L"Red");
    inspector_change(h, 0, L"Ruby Wall");
    inspector_change(h, 2, L"#AA0011");
    return IDOK;
}
static int rename_mural(HWND h) {
    inspector_page(h, L"General");
    check_control_text(h, 300, L"Sunset mural");
    inspector_change(h, 0, L"Afternoon mural");
    return IDOK;
}
static void one_finish(HWND h, const wchar_t *name) {
    HWND list = GetDlgItem(h, 12);
    CHECK(SetDlgItemTextW(h, 10, name));
    CHECK(ListView_GetItemCount(list) == 1 && ListView_GetSelectedCount(list) == 1);
    wchar_t label[256];
    ListView_GetItemText(list, 0, 0, label, COUNT(label));
    CHECK(!wcscmp(label, name));
}
static int plan_finish_replacement(HWND h, int result) {
    one_finish(h, L"Sunset mural");
    dialog_press(h, 14);
    one_finish(h, L"Ruby Wall");
    dialog_press(h, 20);
    one_finish(h, L"Afternoon mural");
    wchar_t uses[32];
    ListView_GetItemText(GetDlgItem(h, 12), 0, 1, uses, COUNT(uses));
    CHECK(!wcscmp(uses, L"4"));
    dialog_press(h, result);
    return result;
}
static int discard_plan_replacement(HWND h) {
    return plan_finish_replacement(h, IDCANCEL);
}
static int apply_plan_replacement(HWND h) {
    return plan_finish_replacement(h, IDOK);
}
static Json *wall_finish(V point) {
    PaintHit hit;
    CHECK(paint_at(point, &hit) && hit.owner);
    return shown_material(plan(), hit);
}
static void painter_commands(void) {
    command(NEW_PLAN);
    Json *prior = copy(get(app.prefs, "materials"));
    unset(app.prefs, "materials");
    room_box(0, 0, 240, 180);
    Json *red = catalog_material(plan(), "paint-red"), *duplicate = material_draft(red, false);
    setstr(duplicate, "name", "RED 2");
    CHECK(save_material(plan(), duplicate));
    drop(duplicate);
    changed(true);
    V points[] = {{40, 2}, {238, 56}, {80, 178}, {2, 40}};
    paint_activate(red);
    expect_inspector(L"Material Painter", replace_painter_preferences);
    command(MAT_OPTIONS);
    CHECK(is(get(app.prefs, "materials"), "scope", "floor") && paint_current() == red);
    expect_inspector(L"Material Painter", room_paint_options);
    command(MAT_OPTIONS);
    paint_motion(points[0], v(0, 0));
    CHECK(paint_preview() && paint_preview()->n == 4);
    CHECK(paint_click(points[0]));
    for (int i = 0; i < 4; i++)
        CHECK(wall_finish(points[i]) == red);
    command(PAINT_EDIT);
    CHECK(app.tool == PAINT_TOOL && app.variant == PAINT_EDIT);
    uint64_t before = json_stamp(0, plan());
    expect_inspector(L"Create Copy of Material", NULL);
    CHECK(paint_click(points[0]) && before == json_stamp(0, plan()));
    expect_inspector(L"Create Copy of Material", change_during_finish_copy);
    CHECK(paint_click(points[0]) && is(plan(), "duringCopy", "keep"));
    unset(plan(), "duringCopy");
    CHECK(json_stamp(0, plan()) == before && wall_finish(points[0]) == red);
    expect_inspector(L"Create Copy of Material", specify_finish_copy);
    expect_inspector(L"Define Material", change_during_finish_definition);
    CHECK(paint_click(points[0]) && is(plan(), "duringDefinition", "keep"));
    unset(plan(), "duringDefinition");
    CHECK(json_stamp(0, plan()) == before && wall_finish(points[0]) == red);
    expect_inspector(L"Create Copy of Material", specify_finish_copy);
    expect_inspector(L"Define Material", make_sunset_finish);
    CHECK(paint_click(points[0]));
    CHECK(is(wall_finish(points[0]), "name", "Sunset mural"));
    for (int i = 1; i < 4; i++)
        CHECK(wall_finish(points[i]) == red);
    command(UNDO);
    CHECK(count(get(plan(), "customMaterials")) == 1 && wall_finish(points[0]) == red);
    command(REDO);
    CHECK(is(wall_finish(points[0]), "name", "Sunset mural"));
    command(PAINT_EDIT);
    expect_inspector(L"Create Copy of Material", specify_finish_original);
    expect_inspector(L"Define Material", make_ruby_finish);
    CHECK(paint_click(points[1]));
    for (int i = 1; i < 4; i++)
        CHECK(is(wall_finish(points[i]), "name", "Ruby Wall"));
    CHECK(is(wall_finish(points[0]), "name", "Sunset mural"));
    command(PAINT_PICK);
    CHECK(paint_click(points[0]) && paint_current() == wall_finish(points[0]) && app.variant != PAINT_PICK);
    before = json_stamp(0, plan());
    for (int i = 0; i < 2; i++) {
        expect_step(
            (DialogStep){215, L"Plan Materials", NULL, i ? apply_plan_replacement : discard_plan_replacement});
        expect_inspector(L"Define Material", rename_mural);
        expect_choice(L"Replace Material Throughout Plan", L"Afternoon mural");
        command(MAT_PLAN);
        check_ui_idle();
        if (!i)
            CHECK(json_stamp(0, plan()) == before);
    }
    for (int i = 0; i < 4; i++)
        CHECK(is(wall_finish(points[i]), "name", "Afternoon mural"));
    before = json_stamp(0, plan());
    expect_step((DialogStep){206, L"Replace Material Throughout Plan", NULL, change_during_finish_replacement});
    command(MAT_REPLACE);
    CHECK(is(plan(), "duringReplace", "independent edit"));
    unset(plan(), "duringReplace");
    CHECK(json_stamp(0, plan()) == before);
    expect_choice(L"Replace Material Throughout Plan", L"Blue");
    command(MAT_REPLACE);
    for (int i = 0; i < 4; i++)
        CHECK(is(wall_finish(points[i]), "id", "paint-blue"));
    command(UNDO);
    CHECK(is(wall_finish(points[2]), "name", "Afternoon mural"));
    command(UNDO);
    CHECK(is(wall_finish(points[2]), "name", "Ruby Wall"));
    CHECK(is(wall_finish(points[0]), "name", "Sunset mural"));
    command(SELECT_TOOL);
    if (prior)
        put(app.prefs, "materials", prior);
    else
        unset(app.prefs, "materials");
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}

static int supersede_region_finish(HWND h) {
    inspector_page(h, L"Region");
    inspector_change(h, 2, L"16 in");
    char key[768];
    snprintf(key, sizeof key, "%s:face", id(app.sel));
    setstr(get(plan(), "materials"), key, "paint-white");
    return IDOK;
}
static int inspect_partial_region(HWND h) {
    inspector_page(h, L"Region");
    check_dimension(h, 7, 82);
    check_control_text(h, 308, L"19.5 sq ft");
    inspector_change(h, 2, L"16 in");
    check_dimension(h, 3, 98);
    inspector_change(h, 7, L"84 in");
    check_dimension(h, 3, 100);
    inspector_change(h, 4, L"40 in");
    check_dimension(h, 5, 41);
    inspector_change(h, 5, L"30 in");
    check_dimension(h, 4, 29);
    inspector_check(h, 0, true);
    check_control_text(h, 308, L"66.0 sq ft");
    CHECK(!IsWindowEnabled(GetDlgItem(h, 302)) && !IsWindowEnabled(GetDlgItem(h, 307)));
    inspector_choose(h, 1, L"Right");
    check_control_text(h, 308, L"148.0 sq ft");
    inspector_choose(h, 1, L"Left");
    check_dimension(h, 3, 120);
    inspector_choose(h, 6, L"Blue");
    inspector_page(h, L"Wall");
    check_dimension(h, 0, 240);
    check_control_text(h, 301, L"Facing outside");
    return IDOK;
}
static int inspect_full_region(HWND h) {
    inspector_page(h, L"Region");
    CHECK(IsDlgButtonChecked(h, 300) == BST_CHECKED);
    check_combo_value(h, 6, L"Blue");
    inspector_check(h, 0, false);
    CHECK(IsWindowEnabled(GetDlgItem(h, 302)) && IsWindowEnabled(GetDlgItem(h, 307)));
    check_dimension(h, 2, 0);
    check_dimension(h, 3, 117);
    check_dimension(h, 7, 117);
    check_dimension(h, 4, 0);
    check_dimension(h, 5, 96);
    inspector_change(h, 3, L"100 in");
    check_dimension(h, 7, 100);
    return IDOK;
}
static void wall_region_commands(void) {
    command(NEW_PLAN);
    Json *p = plan(), *w = wall_add(p, level_id(), v(0, 0), v(240, 0), 6, "wall"),
         *stem = wall_add(p, level_id(), v(120, 0), v(120, 144), 6, "wall");
    CHECK(w && stem);
    setnum(w, "height", 96);
    Json *window = add_opening(w, 60, WINDOW_TOOL, 0, NULL);
    CHECK(window);
    setnum(window, "width", 36);
    setnum(window, "height", 48);
    setnum(window, "sill", 32);
    Json *r = wall_region(w, v(8, 1), v(90, 1), false, "brick-red");
    CHECK(r);
    changed(true);
    select_one(r);
    int before_region = app.doc.current;
    expect_inspector(L"Wall Material Region", supersede_region_finish);
    command(SPEC);
    char key[768];
    snprintf(key, sizeof key, "%s:face", id(r));
    CHECK(app.doc.current == before_region && num(r, "s0") == 8);
    CHECK(is(get(p, "materials"), key, "paint-white"));
    setstr(get(p, "materials"), key, "brick-red");
    expect_inspector(L"Wall Material Region", inspect_partial_region);
    command(SPEC);
    CHECK(flag(r, "full") && is(get(r, "to"), "stem", id(stem)));
    CHECK(!get(r, "from") && !get(r, "_width") && !get(r, "material"));
    expect_inspector(L"Wall Material Region", inspect_full_region);
    command(SPEC);
    CHECK(!flag(r, "full") && !get(r, "to") && !get(r, "from") && num(r, "s1") == 100);
    panel(P_PROPERTIES);
    type_property("prop:s0", L"16 in");
    CHECK(num(app.sel, "s0") == 16 && num(app.sel, "s1") == 116);
    type_property("prop:_width", L"90 in");
    CHECK(num(app.sel, "s1") == 106);
    choose_property("prop:side", L"Right");
    CHECK(is(app.sel, "side", "right"));
    panel_close(P_PROPERTIES);
    command(UNDO);
    CHECK(is(at(get(plan(), "wallRegions"), 0), "side", "left"));
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static HWND inactive_tile(void) {
    RECT active;
    CHECK(GetWindowRect(app.gl, &active));
    for (HWND h = GetWindow(app.main, GW_CHILD); h; h = GetWindow(h, GW_HWNDNEXT)) {
        RECT r;
        wchar_t type[32];
        if (h != app.gl && h != app.canvas && child_shown(h) && GetWindowRect(h, &r) && r.top == active.top &&
            r.bottom == active.bottom && GetClassNameW(h, type, COUNT(type)) && !_wcsicmp(type, L"Static"))
            return h;
    }
    CHECK(false);
    return NULL;
}
static void tiled_commands(void) {
    command(NEW_PLAN);
    command(ORBIT_VIEW);
    int orbit = view_active();
    double original = app.yaw;
    CHECK(view_open(ISO_VIEW, NULL, true));
    int iso = view_active();
    command(VIEW_VERTICAL);
    CHECK(app.tiled && view_count() == 3 && view_live() == iso);
    SendMessageW(app.canvas, WM_MOUSEMOVE, 0, MAKELPARAM(50, 60));
    CHECK(view_active() == iso);
    SendMessageW(app.canvas, WM_MBUTTONDOWN, MK_MBUTTON, MAKELPARAM(50, 60));
    CHECK(view_active() == 0 && app.view == PLAN_VIEW && GetCapture() == app.canvas);
    SendMessageW(app.canvas, WM_MBUTTONUP, 0, MAKELPARAM(50, 60));
    SendMessageW(app.gl, WM_MOUSEMOVE, 0, MAKELPARAM(50, 60));
    CHECK(view_active() == 0 && !app.drag && !GetCapture());
    SendMessageW(app.gl, WM_MBUTTONDOWN, MK_MBUTTON, MAKELPARAM(50, 60));
    CHECK(view_active() == iso && app.view == ISO_VIEW && GetCapture() == app.gl);
    SendMessageW(app.gl, WM_MBUTTONUP, 0, MAKELPARAM(50, 60));
    CHECK(!app.drag && !GetCapture());
    HWND still = inactive_tile();
    HDC dc = CreateCompatibleDC(NULL);
    HBITMAP bmp = CreateBitmap(30, 30, 1, 32, NULL);
    HGDIOBJ old = SelectObject(dc, bmp);
    CHECK(dc && bmp && old);
    SendMessageW(still, WM_PRINTCLIENT, (WPARAM)dc, PRF_CLIENT);
    CHECK(GetPixel(dc, 16, 16) != 0 && GetPixel(dc, 16, 16) != CLR_INVALID && app.view == ISO_VIEW &&
          view_active() == iso);
    SelectObject(dc, old);
    CHECK(DeleteObject(bmp) && DeleteDC(dc));
    SendMessageW(still, WM_LBUTTONDOWN, MK_LBUTTON, MAKELPARAM(75, 76));
    CHECK(view_live() == orbit && GetCapture() == app.gl && app.drag == 3);
    SendMessageW(app.gl, WM_MOUSEMOVE, MK_LBUTTON, MAKELPARAM(125, 100));
    SendMessageW(app.gl, WM_LBUTTONUP, 0, MAKELPARAM(125, 100));
    CHECK(app.yaw != original && !GetCapture() && !app.drag);
    double moved = app.yaw, distance = app.distance;
    SendMessageW(inactive_tile(), WM_MBUTTONDOWN, MK_MBUTTON, MAKELPARAM(65, 56));
    CHECK(view_live() == iso && view_count() == 3 && app.drag == 2 && GetCapture() == app.gl);
    SendMessageW(app.gl, WM_MOUSEMOVE, MK_MBUTTON, MAKELPARAM(105, 140));
    SendMessageW(app.gl, WM_MBUTTONUP, 0, MAKELPARAM(105, 140));
    CHECK(!app.drag && !GetCapture());
    SendMessageW(inactive_tile(), WM_MOUSEWHEEL, MAKEWPARAM(0, WHEEL_DELTA), 0);
    CHECK(view_live() == orbit && fabs(app.yaw - moved) < 1e-6 && app.distance < distance);
    SendMessageW(inactive_tile(), WM_RBUTTONDOWN, MK_RBUTTON, MAKELPARAM(133, 80));
    CHECK(view_live() == iso && GetCapture() == app.gl && app.drag == 3);
    SendMessageW(app.gl, WM_MOUSEMOVE, MK_RBUTTON, MAKELPARAM(110, 120));
    SendMessageW(app.gl, WM_RBUTTONUP, 0, MAKELPARAM(110, 120));
    CHECK(!app.drag && !GetCapture());
    command(VIEW_CLOSE_ALL);
    CHECK(!app.tiled && view_count() == 1);
    check_ui_idle();
}
static void check_area_position(HWND editor, int x, int y) {
    HWND parent = GetParent(editor);
    RECT r;
    CHECK(GetWindowRect(editor, &r));
    MapWindowPoints(NULL, parent, (POINT *)&r, 2);
    CHECK(GetScrollPos(parent, SB_HORZ) == x && GetScrollPos(parent, SB_VERT) == y && r.left == -x &&
          r.top == -y);
}
static void check_field_visible(HWND field, HWND host) {
    RECT r, b;
    CHECK(GetWindowRect(field, &r) && GetClientRect(host, &b));
    MapWindowPoints(NULL, host, (POINT *)&r, 2);
    CHECK(r.left >= 0 && r.top >= 0 && r.right <= b.right && r.bottom <= b.bottom);
}
static void workspace_commands(void) {
    command(NEW_PLAN);
    for (int i = 0; i < 2; i++) {
        command(i ? ESTIMATE : SHEETS);
        HWND editor = workspace_active(), host = GetParent(editor);
        CHECK(editor && host && MoveWindow(host, 0, 0, 360, 238, FALSE));
        RECT size, body;
        CHECK(GetClientRect(host, &size) && GetClientRect(editor, &body));
        CHECK(size.right < 360 && size.bottom < 238 && body.right > size.right && body.bottom > size.bottom);
        check_area_position(editor, 0, 0);
        SendMessageW(host, WM_MOUSEWHEEL, MAKEWPARAM(0, -60), 0);
        check_area_position(editor, 0, 0);
        SendMessageW(host, WM_MOUSEHWHEEL, MAKEWPARAM(0, 240), 0);
        check_area_position(editor, 144, 0);
        SendMessageW(host, WM_MOUSEWHEEL, MAKEWPARAM(0, -60), 0);
        check_area_position(editor, 144, 72);
        SendMessageW(host, WM_MOUSEWHEEL, MAKEWPARAM(MK_SHIFT, 120), 0);
        SendMessageW(host, WM_VSCROLL, SB_LINEUP, 0);
        check_area_position(editor, 72, 48);
        SendMessageW(host, WM_HSCROLL, SB_BOTTOM, 0);
        SendMessageW(host, WM_VSCROLL, SB_BOTTOM, 0);
        int right = body.right - size.right, bottom = body.bottom - size.bottom;
        check_area_position(editor, right, bottom);
        SendMessageW(host, WM_HSCROLL, SB_PAGEUP, 0);
        SendMessageW(host, WM_VSCROLL, SB_TOP, 0);
        check_area_position(editor, (int)fmax(0, right - size.right), 0);
        SendMessageW(host, WM_HSCROLL, SB_PAGEDOWN, 0);
        SendMessageW(host, WM_VSCROLL, SB_PAGEDOWN, 0);
        check_area_position(editor, right, (int)fmin(bottom, size.bottom));
        SendMessageW(host, WM_HSCROLL, SB_TOP, 0);
        if (i) {
            HWND list = GetDlgItem(editor, 10);
            HWND search = GetDlgItem(editor, 22);
            CHECK(SetWindowTextW(search, L"boards"));
            SendMessageW(search, EM_SETSEL, 1, 1);
            key_event(list, 'F', true, false, false);
            CHECK(SendMessageW(search, EM_GETSEL, 0, 0) == MAKELONG(0, 6));
            check_field_visible(search, host);
        } else {
            HWND close = GetDlgItem(editor, IDOK);
            workspace_focus(close);
            check_field_visible(close, host);
            workspace_focus(GetDlgItem(editor, 12));
            check_field_visible(GetDlgItem(editor, 12), host);
        }
        CHECK(MoveWindow(host, 0, 0, body.right + 100, body.bottom + 50, FALSE));
        check_area_position(editor, 0, 0);
        CHECK(!(GetWindowLongPtrW(host, GWL_STYLE) & (WS_HSCROLL | WS_VSCROLL)));
        workspace_close(editor);
        CHECK(!workspace_active() && view_count() == 1);
    }
    if (dirty(&app.doc))
        command(UNDO);
    CHECK(!dirty(&app.doc));
    check_ui_idle();
}
static int report_property(HWND list, const wchar_t *name, const wchar_t *expected) {
    wchar_t text0[4096];
    for (int i = 0; i < ListView_GetItemCount(list); i++) {
        ListView_GetItemText(list, i, 0, text0, COUNT(text0));
        if (!wcscmp(text0, name)) {
            ListView_GetItemText(list, i, 1, text0, COUNT(text0));
            CHECK(!wcscmp(text0, expected));
            return i;
        }
    }
    CHECK(false);
    return -1;
}
static int check_file_details(HWND h) {
    HWND list = GetDlgItem(h, 16);
    CHECK(list && Header_GetItemCount(ListView_GetHeader(list)) == 2 && !child_shown(GetDlgItem(h, 10)));
    CHECK(report_property(list, L"File", *app.path ? app.path : L"Untitled") == 0);
    wchar_t size[96];
    swprintf(size, COUNT(size), L"%.0f KB",
             fmax(1, floor(strlen(app.doc.history[app.doc.current].json) / 1024. + .5)));
    CHECK(report_property(list, L"Size", size) == 1);
    CHECK(report_property(list, L"Unsaved changes", dirty(&app.doc) ? L"Yes" : L"No") == 2);
    CHECK(report_property(list, L"Walls", L"8") >= 3);
    CHECK(report_property(list, L"Levels", L"2") >= 3);
    CHECK(report_property(list, L"Room Tags", L"2") >= 3);
    CHECK(report_property(list, L"Dimensions", L"1") >= 3);
    dialog_press(h, IDOK);
    return IDOK;
}
static int project_title(HWND h) {
    inspector_change(h, 0, L"Boardwalk");
    inspector_change(h, 1, L"19 South");
    inspector_change(h, 4, L"J&H");
    inspector_change(h, 7, L"3");
    return IDOK;
}
static int change_title_during_edit(HWND h) {
    inspector_change(h, 4, L"Stale company");
    Json *layout = ensure(plan(), "layout", OBJECT);
    Json *newer = put(layout, "titleBlock", node(OBJECT));
    setstr(newer, "company", "Newer company");
    return IDOK;
}
static int reset_none(HWND h) {
    for (int i = 0; i < 5; i++)
        CHECK(IsDlgButtonChecked(h, 300 + i) == BST_UNCHECKED);
    return IDOK;
}
static int reset_ceilings(HWND h) {
    reset_none(h);
    inspector_check(h, 1, true);
    return IDOK;
}
static int reset_every_floor(HWND h) {
    CHECK(IsDlgButtonChecked(h, 301) == BST_CHECKED);
    for (int i = 0; i < 5; i++)
        inspector_check(h, i, true);
    return IDOK;
}
static void settings_commands(const wchar_t *dir) {
    command(NEW_PLAN);
    Json *p = plan();
    CHECK(add_level(p, NULL, false));
    for (int i = 0; i < 2; i++) {
        app.level = i;
        room_box(50, 60, 240, 192);
        Json *tag = create(p, "roomTags", level_id());
        setpt(tag, "at", v(90, 90));
        setstr(tag, "name", "Office");
        Json *ceiling = put(tag, "ceiling", node(OBJECT));
        setnum(ceiling, "height", 140);
        setstr(ceiling, "type", i ? "vaulted" : "flat");
        Json *w = at(get(p, "walls"), i * 4);
        setnum(w, "height", 140);
        setnum(w, "heightB", 165);
        setstr(put(w, "roof", node(OBJECT)), "type", "gable");
    }
    Json *d = create(p, "dimensions", level_id());
    setpt(d, "a", v(50, 300));
    setpt(d, "b", v(290, 300));
    setstr(d, "kind", "horizontal");
    setnum(d, "offset", 24);
    setstr(d, "textOverride", "About 20 feet");
    app.level = 0;
    changed(true);
    int before = app.doc.current;
    CHECK(before == 1 && app.faces.n == 1);
    uint64_t stamp = json_stamp(0, p);
    CHECK(command_id("file.info") == FILE_DETAILS);
    expect_step((DialogStep){210, L"File Information", NULL, check_file_details});
    command(command_id("file.info"));
    CHECK(before == app.doc.current && stamp == json_stamp(0, p));
    expect_inspector(L"Title Block", change_title_during_edit);
    command(PLAN_INFO);
    CHECK(is(property(p, "layout.titleBlock"), "company", "Newer company") && app.doc.current == before);
    expect_inspector(L"Title Block", project_title);
    command(PLAN_INFO);
    CHECK(is(property(p, "layout.titleBlock"), "company", "J&H") && app.doc.current == 2);
    wchar_t path[1100];
    swprintf(path, COUNT(path), L"%ls\\Draft 17.house", dir);
    expect_file(true, L"house", path);
    command(SAVE_AS);
    CHECK(!dirty(&app.doc) && !wcscmp(app.path, path));
    expect_step((DialogStep){210, L"File Information", NULL, check_file_details});
    command(FILE_DETAILS);
    expect_inspector(L"Reset to Defaults", reset_none);
    command(RESET_DEFAULTS);
    CHECK(!dirty(&app.doc));
    expect_inspector(L"Reset to Defaults", reset_ceilings);
    command(RESET_DEFAULTS);
    CHECK(app.doc.current == 3);
    Json *walls = get(p, "walls"), *tags = get(p, "roomTags");
    CHECK(!get(at(tags, 0), "ceiling") && num(get(at(tags, 1), "ceiling"), "height") == 140);
    CHECK(num(at(walls, 0), "height") == num(floor_data(), "height") && num(at(walls, 4), "height") == 140);
    CHECK(num(at(walls, 0), "heightB") == 165 && get(at(walls, 4), "roof") && get(d, "textOverride"));
    expect_inspector(L"Reset to Defaults", reset_every_floor);
    command(RESET_DEFAULTS);
    CHECK(app.doc.current == 4 && !get(d, "textOverride"));
    for (int i = 0; i < 2; i++) {
        Json *w = at(walls, i * 4);
        CHECK(!get(w, "roof") && !get(w, "heightB") &&
              num(w, "height") == num(at(get(p, "levels"), i), "height"));
    }
    CHECK(is(get(at(tags, 1), "ceiling"), "type", "vaulted") && !property(at(tags, 1), "ceiling.height"));
    select_one(at(walls, 0));
    expect_choice(L"Undo History", L"2. ");
    command(ACTION_HISTORY);
    CHECK(app.doc.current == 2 && !dirty(&app.doc) && !app.sel);
    CHECK(get(at(get(plan(), "walls"), 4), "heightB"));
    expect_choice(L"Undo History", L"4. ");
    command(ACTION_HISTORY);
    CHECK(app.doc.current == 4 && !get(at(get(plan(), "walls"), 4), "heightB"));
    expect_choice(L"Undo History", L"2. ");
    command(ACTION_HISTORY);
    CHECK(!dirty(&app.doc));
    command(NEW_PLAN);
    CHECK(DeleteFileW(path));
    check_ui_idle();
}
static bool accept_image;
static uint64_t capture_signature;
static bool check_capture(const BITMAPINFOHEADER *info, size_t size) {
    CHECK(info->biSize == sizeof *info && info->biBitCount == 32 && info->biPlanes == 1 &&
          !info->biCompression);
    CHECK(info->biWidth == app.width && info->biHeight == app.height &&
          info->biSizeImage == app.width * app.height * 4u);
    CHECK(size >= info->biSize + info->biSizeImage);
    const DWORD *pixels = (const DWORD *)(info + 1);
    unsigned n = 0;
    uint64_t stamp = 0;
    for (int i = 0; i < app.width * app.height; i++) {
        unsigned rgb = pixels[i] & 0xffffff;
        if (rgb != (pixels[0] & 0xffffff))
            n++;
        stamp = stamp * 131 + rgb;
    }
    CHECK(n > 100 && stamp);
    capture_signature = stamp;
    return accept_image;
}
static void capture_commands(void) {
    command(NEW_PLAN);
    room_box(0, 0, 180, 144);
    changed(true);
    command(FIT);
    uint64_t stamp = json_stamp(0, plan());
    accept_image = true;
    verify_dib = check_capture;
    command(command_id("tools.captureView"));
    CHECK(!verify_dib && capture_signature && stamp == json_stamp(0, plan()));
    uint64_t initial = capture_signature;
    command(ORBIT_VIEW);
    verify_dib = check_capture;
    command(NAV_CAPTURE);
    CHECK(!verify_dib && capture_signature != initial && stamp == json_stamp(0, plan()));
    command(PLAN_VIEW);
    accept_image = false;
    expect_prompt(L"HomeCraft", L"clipboard", IDOK);
    verify_dib = check_capture;
    command(NAV_CAPTURE);
    CHECK(!verify_dib && stamp == json_stamp(0, plan()));
    command(VIEW_CLOSE_ALL);
    command(UNDO);
    CHECK(!dirty(&app.doc));
    check_ui_idle();
}
static int name_framing_overview(HWND h) {
    check_control_text(h, 300, L"Framing Overview 1");
    inspector_change(h, 0, L"Frame from SW");
    return IDOK;
}
static int replace_saved_cameras(HWND h) {
    CHECK(SendDlgItemMessageW(h, 11, LB_GETCOUNT, 0, 0) > 0);
    Json *cameras = get(plan(), "cameras");
    CHECK(count(cameras) > 0);
    /* A new list with identical contents is still a different owner. */
    put(plan(), "cameras", copy(cameras));
    return 1;
}
static void framing_view_commands(void) {
    command(NEW_PLAN);
    expect_prompt(L"Build Framing", L"No framing", IDYES);
    expect_inspector(L"Build Framing", NULL);
    command(FRAME_VIEW);
    CHECK(app.view == FRAME_VIEW && !app.fit_box.has_frame);
    command(FRAME_VIEW);
    CHECK(app.view == PLAN_VIEW && view_count() == 1);
    room_box(0, 0, 216, 156);
    changed(true);
    uint64_t stamp = json_stamp(0, plan());
    CHECK(command_id("framing.overview2") == FRAME_ORTHO);
    command(FRAME_VIEW);
    int first = view_active();
    CHECK(app.view == FRAME_VIEW && !orthographic_view() && app.fit_box.has_frame);
    CHECK(SAME(camera_type_name(app.lens), "Perspective Framing Overview"));
    check_fit_corners();
    command(FRAME_ORTHO);
    CHECK(view_count() == 3 && view_active() != first && app.view == FRAME_VIEW && orthographic_view());
    CHECK(SAME(camera_type_name(app.lens), "Orthographic Framing Overview"));
    check_fit_corners();
    command(VIEW_SWAP);
    CHECK(app.view == FRAME_VIEW && !orthographic_view());
    command(VIEW_SWAP);
    CHECK(app.view == FRAME_VIEW && orthographic_view());
    CHECK(stamp == json_stamp(0, plan()));
    command(FIT_MODEL);
    CHECK(orthographic_view() && app.fit_box.has_frame);
    check_fit_corners();
    double distance = app.distance;
    expect_inspector(L"Save Camera", name_framing_overview);
    command(CAM_SAVE);
    CHECK(current_camera() && is(current_camera(), "view", "framing") &&
          is(current_camera(), "kind", "orthographic"));
    command(VIEW_CLOSE_ALL);
    select_one(NULL);
    expect_step((DialogStep){206, L"Saved Cameras", NULL, replace_saved_cameras});
    command(CAM_OPEN);
    CHECK(view_count() == 1 && app.view == PLAN_VIEW);
    expect_choice(L"Saved Cameras", L"Frame from SW");
    command(CAM_OPEN);
    CHECK(view_count() == 2 && app.view == FRAME_VIEW && orthographic_view() &&
          fabs(distance - app.distance) < .001);
    command(VIEW_CLOSE_ALL);
    Json *layers = visibility(plan(), true), *stash = put(plan(), "framingOverview", node(OBJECT));
    Json *prior = put(stash, "layers", node(OBJECT));
    put(prior, "walls", node(NIL));
    setbool(prior, "roof", true);
    setbool(prior, "objects", false);
    setbool(prior, "plumbing", false);
    setbool(stash, "framing", false);
    setbool(layers, "walls", false);
    setbool(layers, "roof", false);
    setbool(layers, "objects", false);
    setbool(layers, "framing", true);
    setbool(layers, "plumbing", true);
    changed(true);
    int step = app.doc.current;
    command(FRAME_VIEW);
    CHECK(app.view == ORBIT_VIEW && !get(plan(), "framingOverview") && !get(layers, "walls") &&
          flag(layers, "roof"));
    CHECK(!flag(layers, "framing") && !flag(layers, "objects") && flag(layers, "plumbing"));
    CHECK(app.doc.current == step);
    command(SHOW_FRAME);
    CHECK(flag(layers, "framing") && app.doc.current == step);
    stash = put(plan(), "framingOverview", node(OBJECT));
    setbool(put(stash, "layers", node(OBJECT)), "walls", true);
    setbool(layers, "walls", false);
    changed(true);
    command(SHOW_FRAME);
    CHECK(flag(layers, "walls") && !flag(layers, "framing") && !get(plan(), "framingOverview"));
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static uint64_t paste_snapshot(void) {
    HGLOBAL dib = capture_dib(app.width, app.height);
    CHECK(dib);
    const BITMAPINFOHEADER *img = GlobalLock(dib);
    CHECK(img);
    check_capture(img, GlobalSize(dib));
    GlobalUnlock(dib);
    CHECK(!GlobalFree(dib));
    return capture_signature;
}
static void canvas_click(int x, int y, int keys) {
    SendMessageW(app.canvas, WM_MOUSEMOVE, keys, MAKELPARAM(x, y));
    SendMessageW(app.canvas, WM_LBUTTONDOWN, keys | MK_LBUTTON, MAKELPARAM(x, y));
    SendMessageW(app.canvas, WM_LBUTTONUP, keys, MAKELPARAM(x, y));
    CHECK(!app.drag && !GetCapture());
}
static void paste_commands(void) {
    command(NEW_PLAN);
    Json *prefs = app.prefs;
    app.prefs = copy(prefs);
    setbool(app.prefs, "gridSnaps", true);
    setnum(app.prefs, "grid", 6);
    setbool(app.prefs, "objectSnaps", false);
    bool cross0 = app.crosshairs;
    app.crosshairs = false;
    app.zoom = 1;
    app.center = v(app.width * .5, app.height * .5);
    Json *p = plan(), *w = wall_add(p, level_id(), v(60, 102), v(252, 102), 6, "wall");
    CHECK(w && add_opening(w, 60, DOOR, 0, NULL));
    char key[160];
    snprintf(key, sizeof key, "%s:left", id(w));
    setstr(ensure(p, "materials", OBJECT), key, "paint-red");
    changed(true);
    select_one(w);
    int step = app.doc.current;
    uint64_t original = json_stamp(0, p);
    Json *before_copy = copy(p);
    key_event(app.canvas, 'C', true, false, false);
    CHECK(app.clipboard && count(get(app.clipboard, "openings")) == 1 && app.paste.n > 8);
    key_event(app.canvas, 'V', true, false, false);
    CHECK(app.edit_mode == POSITION_PASTE && step == app.doc.current && original == json_stamp(0, p));
    uint64_t plain = paste_snapshot();
    SendMessageW(app.canvas, WM_MOUSEMOVE, 0, MAKELPARAM(362, 221));
    CHECK(app.paste.placed && app.paste.delta.x == 204 && app.paste.delta.y == 120);
    CHECK(plain != paste_snapshot());
    CHECK(app.doc.current == step && original == json_stamp(0, p));
    SendMessageW(app.canvas, WM_MOUSELEAVE, 0, 0);
    CHECK(!app.paste.placed && paste_snapshot() == plain);
    key_event(app.canvas, VK_ESCAPE, false, false, false);
    CHECK(!app.edit_mode && app.sel == w && original == json_stamp(0, p));
    command(PASTE);
    canvas_click(362, 221, 0);
    CHECK(!app.edit_mode && selection_count() == 2 && app.doc.current == step + 1);
    Json *clone = at(get(p, "walls"), 1);
    CHECK(clone && selected(clone) && dist(pt(clone, "a"), v(264, 222)) < .001);
    CHECK(host(p, at(get(p, "openings"), 1)) == clone);
    CHECK(SAME(surface_override(p, clone, "left"), "paint-red"));
    command(UNDO);
    CHECK(app.doc.current == step && count(plan()) == count(before_copy));
    EACH (before_copy, i) {
        Json *x = at(before_copy, i);

        CHECK(json_stamp(0, get(plan(), x->key)) == json_stamp(0, x));
    }
    drop(before_copy);
    command(EXTERIOR);
    command(PASTE);
    CHECK(app.tool == SELECT_TOOL && app.edit_mode == POSITION_PASTE);
    key_event(app.canvas, VK_ESCAPE, false, false, false);
    CHECK(app.tool == EXTERIOR && !app.edit_mode && !app.drag && app.doc.current == step);
    command(PASTE);
    canvas_click(307, 191, MK_CONTROL);
    clone = at(get(plan(), "walls"), 1);
    CHECK(app.tool == EXTERIOR && !app.edit_mode && clone && dist(pt(clone, "a"), v(211, 191)) < .001);
    CHECK(selection_count() == 2);
    command(SELECT_TOOL);
    command(UNDO);
    select_one(at(get(plan(), "walls"), 0));
    command(CUT);
    CHECK(!count(get(plan(), "walls")) && !count(get(plan(), "openings")));
    command(PASTE);
    SendMessageW(app.canvas, WM_MOUSEMOVE, 0, MAKELPARAM(362, 221));
    CHECK(app.paste.n > 8 && app.paste.placed && paste_snapshot());
    canvas_click(362, 221, 0);
    CHECK(count(get(plan(), "walls")) == 1 && count(get(plan(), "openings")) == 1);
    CHECK(add_level(plan(), NULL, false));
    changed(true);
    command(UP_FLOOR);
    CHECK(app.level == 1);
    key_event(app.canvas, 'V', true, false, true);
    CHECK(!app.edit_mode && selection_count() == 2 && count(get(plan(), "walls")) == 2);
    CHECK(here(at(get(plan(), "walls"), 1)) && dist(pt(at(get(plan(), "walls"), 1), "a"), v(60, 102)) < .001);
    clear_clipboard();
    drop(app.prefs);
    app.prefs = prefs;
    app.crosshairs = cross0;
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static void clipboard_links(void) {
    command(NEW_PLAN);
    clear_clipboard();
    Json *p = plan(), *l = floor_data(), *catalog = get(app.lib.data, "items");
    Json *a = new_item(p, l, get(catalog, "el-switch"), v(32, 32), 0);
    Json *b = new_item(p, l, get(catalog, "el-light-flush"), v(132, 32), 0);
    changed(true);
    command(WIRE);
    wire_click(xy(a), false);
    wire_click(xy(b), false);
    command(SELECT_TOOL);
    Json *wire = at(get(p, "wires"), 0);
    CHECK(wire && is(wire, "from", id(a)) && is(wire, "to", id(b)));
    select_one(wire);
    int step = app.doc.current;
    command(CUT);
    CHECK(!app.clipboard && app.doc.current == step && !can_copy_items(COPY_ITEM));
    CHECK(toggle_selection(a));
    command(CUT);
    CHECK(!app.clipboard && app.doc.current == step && can_copy_items(COPY_ITEM));
    CHECK(toggle_selection(b));
    CHECK(can_copy_items(CUT));
    command(CUT);
    CHECK(!count(get(p, "objects")) && !count(get(p, "wires")));
    CHECK(count(get(app.clipboard, "wires")) == 1);
    command(PASTE_HOLD);
    Json *items = get(p, "objects");
    wire = at(get(p, "wires"), 0);
    CHECK(count(items) == 2 && count(get(p, "wires")) == 1 && selection_count() == 3);
    CHECK(is(wire, "from", id(at(items, 0))) && is(wire, "to", id(at(items, 1))));
    select_one(at(items, 0));
    CHECK(toggle_selection(at(items, 1)));
    command(DUPLICATE_ITEM);
    CHECK(count(items) == 4 && count(get(p, "wires")) == 2 && selection_count() == 3);
    CHECK(dist(xy(at(items, 2)), v(56, 56)) < .001);
    wire = at(get(p, "wires"), 1);
    CHECK(is(wire, "from", id(at(items, 2))) && is(wire, "to", id(at(items, 3))));
    clear_clipboard();
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    p = plan();
    Json *w = wall_add(p, level_id(), v(0, 0), v(240, 0), 6, "wall");
    a = wall_add(p, level_id(), v(72, 0), v(72, 80), 6, "wall");
    b = wall_add(p, level_id(), v(164, 0), v(164, 80), 6, "wall");
    Json *r = wall_region(w, v(90, 1), v(120, 1), true, "brick-red");
    CHECK(r && is(get(r, "from"), "stem", id(a)) && is(get(r, "to"), "stem", id(b)));
    changed(true);
    select_one(r);
    CHECK(can_copy_items(COPY_ITEM) && !can_copy_items(CUT) && !can_copy_items(COPY_IN_PLACE));
    command(COPY_ITEM);
    CHECK(flag(app.clipboard, "wallBand") && is(app.clipboard, "material", "brick-red"));
    CHECK(num(app.clipboard, "y0") == 0 && num(app.clipboard, "y1") == num(w, "height"));
    CHECK(!get(app.clipboard, "walls") && !get(app.clipboard, "wallRegions"));
    clear_clipboard();
    Bounds bounds = selection_bounds();
    CHECK(bounds.valid && bounds.lo.x >= 72 && bounds.hi.x <= 164 && fabs(bounds.lo.y - 3) < .001);
    CHECK(toggle_selection(w) && toggle_selection(a) && toggle_selection(b));
    CHECK(!can_copy_items(COPY_IN_PLACE));
    command(COPY_IN_PLACE);
    CHECK(!app.clipboard && count(get(p, "walls")) == 3);
    CHECK(apply_transform(v(300, 0), 0, 1));
    changed(true);
    Json *walls = get(p, "walls");
    r = at(get(p, "wallRegions"), 1);
    CHECK(count(walls) == 6 && host(p, r) == at(walls, 3));
    CHECK(is(get(r, "from"), "stem", id(at(walls, 4))) && is(get(r, "to"), "stem", id(at(walls, 5))));
    CHECK(SAME(surface_override(p, r, "face"), "brick-red"));
    select_one(w);
    CHECK(apply_transform(v(0, 160), 0, 1));
    changed(true);
    r = at(get(p, "wallRegions"), 2);
    CHECK(host(p, r) == at(walls, 6) && flag(r, "full"));
    CHECK(!*text(get(r, "from"), "stem") && !*text(get(r, "to"), "stem"));
    CHECK(num(r, "s0") == 72 && num(r, "s1") == 164);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    p = plan();
    setbool(settings(p), "autoRoof", false);
    unset(settings(p), "roofDormerDefaults");
    r = slope_sample(0, 300, 108);
    changed(true);
    command(SKY_LIGHT);
    command(RESET_ROOF_OPTIONS);
    expect_inspector(L"New Skylights", edit_sky_preset);
    command(NEW_ROOF_OPTIONS);
    CHECK(SAME(app.roof_preset.shape, "oval") && app.roof_preset.shaft);
    command(RESET_ROOF_OPTIONS);
    CHECK(!app.roof_preset.shape[0] && !app.roof_preset.shaft);
    CHECK(roof_draw(v(170, 110), v(194, 170)));
    Json *sky = app.sel;
    V old_center = pt(sky, "center");
    CHECK(assign_surface(p, sky, "frame", "paint-blue"));
    command(DORMER);
    Json *draft = roof_draft(v(72, 38), v(72, 38), NULL);
    CHECK(draft);
    Json *dm = create(p, "dormers", level_id());
    merge_fields(dm, draft);
    drop(draft);
    V old_at = pt(dm, "at");
    changed(true);
    CHECK(count(get(p, "roofPlanes")) == 3 && count(get(r, "holes")) == 2);
    command(SELECT_TOOL);
    select_one(r);
    step = app.doc.current;
    command(CUT);
    CHECK(app.doc.current == step + 1 && count(get(app.clipboard, "roofPlanes")) == 1);
    CHECK(!count(get(p, "roofPlanes")) && !count(get(p, "dormers")) && !count(get(p, "skylights")));
    CHECK(count(get(app.clipboard, "dormers")) == 1 && count(get(app.clipboard, "skylights")) == 1);
    V delta = v(330, 60);
    changed(paste_selection(delta));
    CHECK(count(get(p, "roofPlanes")) == 3 && count(get(p, "dormers")) == 1 && count(get(p, "skylights")) == 1);
    r = at(get(p, "roofPlanes"), 0);
    dm = at(get(p, "dormers"), 0);
    sky = at(get(p, "skylights"), 0);
    CHECK(is(dm, "planeId", id(r)) && is(sky, "planeId", id(r)) && count(get(r, "holes")) == 2);
    CHECK(dist(pt(dm, "at"), add(old_at, delta)) < .001 &&
          dist(pt(sky, "center"), add(old_center, delta)) < .001);
    CHECK(SAME(surface_override(p, sky, "frame"), "paint-blue"));
    CHECK(selection_count() == 3 && selected(dm) && selected(sky) && selected(r));
    command(UNDO);
    CHECK(!count(get(plan(), "roofPlanes")));
    command(UNDO);
    CHECK(app.doc.current == step && count(get(plan(), "roofPlanes")) == 3);
    CHECK(dist(pt(at(get(plan(), "dormers"), 0), "at"), old_at) < .001);
    command(REDO);
    command(REDO);
    CHECK(count(get(plan(), "roofPlanes")) == 3 && count(get(at(get(plan(), "roofPlanes"), 0), "holes")) == 2);
    clear_clipboard();
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static int transform_repeat(HWND h) {
    CHECK(IsWindowEnabled(GetDlgItem(h, 302)) && IsWindowEnabled(GetDlgItem(h, 303)));
    inspector_change(h, 0, L"4 ft");
    inspector_change(h, 1, L"-4 in");
    inspector_change(h, 2, L"40");
    inspector_change(h, 3, L"3");
    prefs_click(h, 5);
    check_control_text(h, 302, L"180");
    prefs_click(h, 6);
    check_control_text(h, 302, L"270");
    prefs_click(h, 4);
    check_control_text(h, 302, L"90");
    check_dimension(h, 0, 48);
    check_dimension(h, 1, -4);
    check_control_text(h, 303, L"3");
    return IDOK;
}
static int transform_opening(HWND h) {
    CHECK(!IsWindowEnabled(GetDlgItem(h, 302)) && IsWindowEnabled(GetDlgItem(h, 303)));
    for (int i = 304; i <= 306; i++)
        CHECK(!IsWindowEnabled(GetDlgItem(h, i)));
    inspector_change(h, 0, L"24 in");
    return IDOK;
}
static int change_transform_target(HWND h) {
    inspector_change(h, 0, L"48 in");
    select_one(at(get(plan(), "walls"), 0));
    return IDOK;
}
static int transform_noop(HWND h) {
    CHECK(IsWindowEnabled(GetDlgItem(h, 302)));
    return IDOK;
}
static void transform_commands(void) {
    command(NEW_PLAN);
    Json *p = plan(), *w = wall_add(p, level_id(), v(0, 30), v(192, 30), 6, "wall");
    Json *op = add_opening(w, 60, DOOR, 0, NULL);
    CHECK(w && op);
    Json *o = create(p, "cadShapes", level_id());
    setstr(o, "kind", "line");
    Json *pts = put(o, "pts", node(ARRAY));
    push(pts, point(v(60, 100)));
    push(pts, point(v(80, 100)));
    assign_layer(o, "walls");
    changed(true);
    select_one(op);
    CHECK(!can_rotate_items());
    expect_inspector(L"Transform and Replicate", transform_opening);
    command(TRANSFORM);
    CHECK(fabs(num(op, "offset") - 84) < .001);
    select_one(w);
    command(COPY_ITEM);
    CHECK(count(get(app.clipboard, "openings")) == 1);
    Json *saved = app.clipboard;
    void *trace = app.paste.points;
    CHECK(trace && app.paste.n);
    select_one(o);
    int step = app.doc.current;
    expect_inspector(L"Transform and Replicate", change_transform_target);
    command(TRANSFORM);
    CHECK(app.doc.current == step && app.sel == w && num(get(w, "a"), "x") == 0);
    select_one(o);
    expect_inspector(L"Transform and Replicate", transform_noop);
    command(TRANSFORM);
    CHECK(app.doc.current == step);
    expect_inspector(L"Transform and Replicate", transform_repeat);
    command(TRANSFORM);
    CHECK(step + 1 == app.doc.current && selection_count() == 3 && count(get(p, "cadShapes")) == 4);
    CHECK(app.clipboard == saved && trace == app.paste.points);
    for (int i = 1; i <= 3; i++) {
        Json *c = at(get(p, "cadShapes"), i);
        CHECK(selected(c) && SAME(object_layer(p, c, "cad"), "walls"));
        V center = v(70 + 48 * i, 100 - 4 * i), arm = rotate(v(10, 0), i * PI / 2);
        CHECK(dist(xy(at(get(c, "pts"), 0)), sub(center, arm)) < .001);
        CHECK(dist(xy(at(get(c, "pts"), 1)), add(center, arm)) < .001);
    }
    command(UNDO);
    CHECK(step == app.doc.current && count(get(plan(), "cadShapes")) == 1);
    o = at(get(plan(), "cadShapes"), 0);
    select_one(o);
    command(COPY_IN_PLACE);
    CHECK(o != app.sel && count(get(plan(), "cadShapes")) == 2 && count(get(app.clipboard, "cadShapes")) == 1);
    CHECK(dist(xy(at(get(app.sel, "pts"), 1)), v(80, 100)) < .001);
    command(ROTATE_ITEM);
    CHECK(dist(xy(at(get(app.sel, "pts"), 1)), v(70, 110)) < .001);
    CHECK(dist(xy(at(get(o, "pts"), 1)), v(80, 100)) < .001);
    command(PASTE_HOLD);
    CHECK(dist(xy(at(get(app.sel, "pts"), 1)), v(80, 100)) < .001);
    clear_clipboard();
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static int help_shortcuts(HWND h) {
    check_control_text(h, 10, L"Keyboard Shortcuts");
    for (int i = 11; i <= 15; i++) {
        HWND label = GetDlgItem(h, i);
        wchar_t text0[512];
        RECT rect;
        CHECK(GetWindowTextW(label, text0, COUNT(text0)) > 0 && GetClientRect(label, &rect));
        HDC dc = GetDC(label);
        HGDIOBJ previous = SelectObject(dc, (HFONT)SendMessageW(label, WM_GETFONT, 0, 0));
        LONG height = rect.bottom;
        CHECK(DrawTextW(dc, text0, -1, &rect, DT_WORDBREAK | DT_CALCRECT | DT_NOPREFIX) > 0);
        CHECK(rect.bottom <= height);
        SelectObject(dc, previous);
        ReleaseDC(label, dc);
    }
    dialog_press(h, 10);
    return 10;
}
static int check_key_list(HWND h) {
    CHECK(ListView_GetItemCount(GetDlgItem(h, 10)) > 70);
    CHECK(grid_row(h, L"Shortcut", L"F1") >= 0);
    dialog_press(h, IDOK);
    return IDOK;
}
static void help_commands(void) {
    command(NEW_PLAN);
    int current = app.doc.current;
    expect_step((DialogStep){236, L"HomeCraft Help", NULL, help_shortcuts});
    expect_step((DialogStep){221, L"Keyboard Shortcuts", NULL, check_key_list});
    key_event(app.canvas, VK_F1, false, false, false);
    check_ui_idle();
    expect_step((DialogStep){236, L"HomeCraft Help"});
    command(HELP_KEYS);
    check_ui_idle();
    CHECK(current == app.doc.current);
}
static void report_cell(HWND list, int row, int col, const wchar_t *value) {
    wchar_t actual[256];
    ListView_GetItemText(list, row, col, actual, COUNT(actual));
    CHECK(!wcscmp(actual, value));
}
static int cabinet_report_check(HWND h) {
    HWND list = GetDlgItem(h, 16);
    CHECK(child_shown(GetDlgItem(h, 18)) && IsWindowEnabled(GetDlgItem(h, 18)));
    check_control_text(h, 18, L"Find in Plan");
    CHECK(ListView_GetItemCount(list) == 3 && Header_GetItemCount(ListView_GetHeader(list)) == 6);
    report_cell(list, 0, 0, L"C2");
    report_cell(list, 0, 5, L"2");
    report_cell(list, 1, 0, L"C10");
    report_cell(list, 1, 5, L"1");
    report_cell(list, 2, 0, L"TOTAL");
    report_cell(list, 2, 5, L"3");
    ListView_SetItemState(list, 2, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
    CHECK(!IsWindowEnabled(GetDlgItem(h, 18)));
    ListView_SetItemState(list, 1, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
    dialog_press(h, 18);
    return 18;
}
static int replace_report_fixture(HWND h) {
    Json *objects = get(plan(), "objects"), *old = at(objects, 0);
    CHECK(old && !selected(old) && is(old, "label", "Bath"));
    uint64_t before = json_stamp(0, plan());
    objects->child[0] = copy(old);
    drop(old);
    CHECK(before == json_stamp(0, plan()));
    dialog_press(h, 18);
    CHECK(!IsWindowEnabled(GetDlgItem(h, 18)));
    dialog_press(h, IDOK);
    return IDOK;
}
static int fixture_report_check(HWND h) {
    HWND list = GetDlgItem(h, 16);
    CHECK(ListView_GetItemCount(list) == 1 && Header_GetItemCount(ListView_GetHeader(list)) == 7);
    report_cell(list, 0, 0, L"1");
    report_cell(list, 0, 2, L"Bath");
    child_click(list, 0, true);
    return 18;
}
static int empty_report_check(HWND h) {
    CHECK(!ListView_GetItemCount(GetDlgItem(h, 16)));
    CHECK(!IsWindowEnabled(GetDlgItem(h, 18)));
    dialog_press(h, IDOK);
    return IDOK;
}
static void object_report_commands(void) {
    command(NEW_PLAN);
    expect_step((DialogStep){210, L"Fixture Schedule", NULL, empty_report_check});
    command(FX_REPORT);
    Json *p = plan(), *l = floor_data(), *catalog = get(app.lib.data, "items");
    Json *upper = new_floor(p, 1, NULL, NULL);
    restack(p);
    Json *tub = new_item(p, l, get(catalog, "fx-tub-alcove-60x30"), v(200, 180), 0);
    CHECK(tub);
    setstr(tub, "label", "Bath");
    Json *last = NULL;
    for (int i = 0; i < 3; i++) {
        Json *o = new_item(p, i ? l : upper, get(catalog, "cab-base"), v(36 + i * 65, 30), 0);
        CHECK(o && cabinet_type(o));
        cabinet_size(p, o);
        setstr(o, "label", i ? "C2" : "C10");
        if (!i)
            last = o;
    }
    changed(true);
    int current = app.doc.current;
    CHECK(!app.level);
    expect_step((DialogStep){210, L"Cabinet Schedule", NULL, cabinet_report_check});
    command(CAB_SCHEDULE);
    CHECK(app.level == 1 && app.sel == last && dist(app.center, xy(last)) < .001);
    expect_step((DialogStep){210, L"Fixture Schedule", NULL, replace_report_fixture});
    command(FX_REPORT);
    CHECK(app.level == 1 && app.sel == last);
    tub = at(get(p, "objects"), 0);
    expect_step((DialogStep){210, L"Fixture Schedule", NULL, fixture_report_check});
    command(FX_REPORT);
    CHECK(app.level == 0 && app.sel == tub && dist(app.center, xy(tub)) < .001);
    CHECK(current == app.doc.current);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static int cabinet_sections(HWND h) {
    initial_page(h, L"Wall Cabinet Defaults - Size");
    inspector_page(h, L"Full Height Cabinet Defaults - Size");
    return multiple_cabinet_defaults(h);
}
static int edit_return_duct(HWND h) {
    inspector_choose(h, 1, L"Rectangular");
    inspector_change(h, 2, L"22 in");
    inspector_change(h, 3, L"9 in");
    return IDOK;
}
static int duct_defaults_browser(HWND h) {
    HWND tree = GetDlgItem(h, 10);
    HTREEITEM item = TreeView_GetSelection(tree);
    wchar_t name[1024];
    tree_text(tree, item, name);
    CHECK(!wcscmp(name, L"Return Duct"));
    CHECK(TreeView_GetItemState(tree, TreeView_GetParent(tree, item), TVIS_EXPANDED));
    expect_inspector(L"Return Duct", edit_return_duct);
    dialog_press(h, IDOK);
    CHECK(!step_count);
    return IDCANCEL;
}
static int duct_measures(HWND h) {
    inspector_page(h, L"Measurements");
    check_dimension(h, 0, 180);
    check_dimension(h, 1, 180);
    check_combo_value(h, 3, L"1 elbow, 0 tees");
    return IDCANCEL;
}
static int stale_return_duct(HWND h) {
    inspector_change(h, 3, L"36 in");
    app.doc.instance++;
    return IDOK;
}
static int changed_return_duct(HWND h) {
    inspector_change(h, 3, L"37 in");
    setnum(at(get(plan(), "mepRuns"), 0), "ductWidth", 23);
    return IDOK;
}
static void placement_tools(void) {
    command(NEW_PLAN);
    panel(P_PROPERTIES);
    command(STRUCT_COLUMN);
    CHECK(app.tool == PLACE && app.variant == STRUCT_COLUMN && is(app.item, "id", "col-square-post"));
    choose_property("prop:$item", L"Round Column 10\"");
    CHECK(is(app.item, "id", "col-round"));
    CHECK(rotate_placement(false));
    place_at(v(42, 42));
    Json *o = at(get(plan(), "objects"), 0);
    CHECK(is(o, "catalogId", "col-round") && fabs(num(o, "rotation") - PI / 2) < .001);
    CHECK(flag(get(o, "props"), "fitCeiling") && num(o, "height") > 80);
    command(STRUCT_SOFFIT);
    CHECK(app.tool == PLACE && app.variant == STRUCT_SOFFIT && is(app.item, "id", "soffit-box"));
    CHECK(!app.placement_angle);
    choose_property("prop:$item", L"Bulkhead Soffit (ducts)");
    CHECK(rotate_placement(true));
    command(BEAM);
    CHECK(tool_escape(false));
    CHECK(app.variant == STRUCT_SOFFIT && is(app.item, "id", "soffit-bulkhead") &&
          fabs(app.placement_angle + PI / 2) < .001);
    place_at(v(144, 160));
    o = at(get(plan(), "objects"), 1);
    CHECK(is(o, "catalogId", "soffit-bulkhead") && fabs(num(o, "rotation") + PI / 2) < .001);
    CHECK(flag(get(o, "props"), "fitCeiling"));
    command(STRUCT_COLUMN);
    CHECK(is(app.item, "id", "col-round") && fabs(app.placement_angle - PI / 2) < .001);
    command(STRUCT_SOFFIT);
    CHECK(is(app.item, "id", "soffit-bulkhead") && fabs(app.placement_angle + PI / 2) < .001);
    panel_close(P_PROPERTIES);
    command(CAB_WALL);
    int step = app.doc.current;
    expect_inspector(L"Edit Default Settings", cabinet_sections);
    command(CAB_DEFAULTS);
    CHECK(num(property(settings(plan()), "cabinets.base"), "width") == 30);
    CHECK(num(property(settings(plan()), "cabinets.wall"), "width") == 27 && app.doc.current == step + 1);
    command(DUCT_RETURN);
    expect_step((DialogStep){222, L"Default Settings", NULL, duct_defaults_browser});
    command(MEP_DEFAULTS);
    Json *defaults = property(settings(plan()), "mepDefaults.return-duct");
    CHECK(is(defaults, "shape", "rect") && num(defaults, "ductWidth") == 22 &&
          num(defaults, "ductHeight") == 9);
    sketch_point(v(12, 220));
    sketch_point(v(120, 220));
    sketch_point(v(120, 292));
    CHECK(sketch_key(VK_RETURN));
    o = at(get(plan(), "mepRuns"), 0);
    CHECK(is(o, "kind", "return-duct") && num(o, "ductWidth") == 22 && num(o, "ductHeight") == 9);
    command(SELECT_TOOL);
    select_one(o);
    step = app.doc.current;
    expect_inspector(L"Return Duct", duct_measures);
    command(SPEC);
    CHECK(step == app.doc.current);
    unsigned instance = app.doc.instance;
    expect_inspector(L"Return Duct", stale_return_duct);
    CHECK(mep_specification(o));
    CHECK(app.doc.instance == instance + 1);
    app.doc.instance = instance;
    CHECK(num(o, "ductWidth") == 22 && step == app.doc.current);
    expect_inspector(L"Return Duct", changed_return_duct);
    CHECK(mep_specification(o));
    CHECK(num(o, "ductWidth") == 23 && step == app.doc.current);
    setnum(o, "ductWidth", 22);
    CHECK(!mep_specification(get(o, "pts")));
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static HWND light_cell(HWND h, int row, int col) {
    HWND list = GetDlgItem(h, 20);
    NMITEMACTIVATE action = {.hdr = {list, 20, NM_CLICK}, .iItem = row, .iSubItem = col};
    SendMessageW(h, WM_NOTIFY, 20, (LPARAM)&action);
    HWND edit = GetDlgItem(h, 32);
    CHECK((edit != NULL) == (col >= 5 && col <= 7));
    CHECK(!edit || !IsWindowVisible(edit));
    return edit;
}
static int adjust_light_view(HWND h) {
    inspector_choose(h, 0, L"On");
    inspector_check(h, 1, false);
    inspector_change(h, 2, L"1.25");
    inspector_change(h, 3, L"18");
    return IDOK;
}
static int adjust_light_data(HWND h) {
    initial_page(h, L"Light Data");
    inspector_change(h, 2, L"1260");
    inspector_change(h, 3, L"3000");
    return IDOK;
}
static int adjust_intensity(HWND h) {
    HWND slider = GetDlgItem(h, 10);
    CHECK(slider && SendMessageW(slider, TBM_GETRANGEMAX, 0, 0) == 40);
    CHECK(IsDlgButtonChecked(h, 12) == BST_CHECKED);
    bool multiple = GetDlgItemInt(h, 11, NULL, FALSE) == 56;
    check_control_text(h, 12, multiple ? L"&On (2 fixtures)" : L"&On (1 fixture)");
    SendMessageW(slider, TBM_SETPOS, TRUE, 21);
    SendMessageW(h, WM_HSCROLL, TB_THUMBTRACK, (LPARAM)slider);
    check_control_text(h, 11, L"105");
    CHECK(SetDlgItemTextW(h, 11, L""));
    CHECK(!IsWindowEnabled(GetDlgItem(h, IDOK)));
    CHECK(SetDlgItemTextW(h, 11, L"1001"));
    CHECK(!IsWindowEnabled(GetDlgItem(h, IDOK)));
    CHECK(SetDlgItemTextW(h, 11, L"1000") && IsWindowEnabled(GetDlgItem(h, IDOK)));
    CHECK(SendMessageW(slider, TBM_GETPOS, 0, 0) == 40);
    CHECK(SetDlgItemTextW(h, 11, L"67"));
    CHECK(SendMessageW(slider, TBM_GETPOS, 0, 0) == 13);
    dialog_press(h, IDOK);
    return IDOK;
}
static int change_light_grid(HWND h, bool save) {
    CHECK(IsWindowEnabled(GetDlgItem(h, IDHELP)));
    expect_prompt(L"Help for Adjust Lights", L"intensity", IDOK);
    SendMessageW(h, WM_HELP, 0, 0);
    expect_prompt(L"Help for Adjust Lights", L"intensity", IDOK);
    dialog_press(h, IDHELP);
    HWND list = GetDlgItem(h, 20);
    CHECK(ListView_GetItemCount(list) == 2 && ListView_GetSelectedCount(list) == 1);
    report_cell(list, 0, 0, L"Desk");
    report_cell(list, 1, 0, L"Entry");
    Json *a = at(get(plan(), "objects"), 0);
    double before = fixture_lumens(a);
    HWND edit = light_cell(h, 0, 5);
    CHECK(SetWindowTextW(edit, L"410"));
    SendMessageW(edit, WM_KEYDOWN, VK_ESCAPE, 0);
    CHECK(!GetDlgItem(h, 32) && before == fixture_lumens(a));
    edit = light_cell(h, 0, 5);
    CHECK(SetWindowTextW(edit, L"junk"));
    SendMessageW(edit, WM_KEYDOWN, VK_RETURN, 0);
    CHECK(!GetDlgItem(h, 32) && before == fixture_lumens(a));
    edit = light_cell(h, 0, 5);
    CHECK(SetWindowTextW(edit, L"770"));
    SendMessageW(edit, WM_KEYDOWN, VK_TAB, 0);
    CHECK(fixture_lumens(a) == 770);
    report_cell(list, 0, 5, L"770 lm");
    edit = GetDlgItem(h, 32);
    CHECK(edit && ComboBox_GetCount(edit) >= 7);
    int option0 = ComboBox_FindStringExact(edit, -1, L"4000 K");
    CHECK(option0 >= 0 && ComboBox_SetCurSel(edit, option0) == option0);
    SendMessageW(edit, WM_KEYDOWN, VK_TAB, 0);
    report_cell(list, 0, 6, L"4000 K");
    edit = GetDlgItem(h, 32);
    CHECK(edit && SetWindowTextW(edit, L"56"));
    SendMessageW(edit, WM_KEYDOWN, VK_RETURN, 0);
    report_cell(list, 0, 7, L"56%");
    edit = GetDlgItem(h, 32);
    CHECK(edit && SetWindowTextW(edit, L"87"));
    SendMessageW(h, WM_APP + 54, 0, (LPARAM)edit);
    CHECK(!GetDlgItem(h, 32));
    report_cell(list, 1, 7, L"87%");
    light_cell(h, 0, 8);
    report_cell(list, 0, 8, L"On");
    light_cell(h, 0, 8);
    report_cell(list, 0, 8, L"Off");
    ListView_SetItemState(list, -1, LVIS_SELECTED, LVIS_SELECTED);
    expect_step((DialogStep){237, L"Adjust Brightness", NULL, adjust_intensity});
    dialog_press(h, 24);
    report_cell(list, 0, 7, L"67%");
    report_cell(list, 1, 7, L"67%");
    dialog_press(h, 12);
    CHECK(!IsWindowEnabled(GetDlgItem(h, 16)) && count(get(plan(), "lightSets")) == 1);
    expect_inspector(L"Light Data", adjust_light_data);
    child_click(list, 0, true);
    report_cell(list, 0, 5, L"1260 lm");
    report_cell(list, 0, 6, L"3000 K");
    expect_inspector(L"Interior Lighting", adjust_light_view);
    dialog_press(h, 15);
    CHECK(app.lights_mode == 1 && num(get(app.prefs, "lighting"), "brightness") == 1.25);
    edit = light_cell(h, 1, 7);
    CHECK(SetWindowTextW(edit, L"51"));
    if (!save) {
        dialog_press(h, IDCANCEL);
        return IDCANCEL;
    }
    dialog_press(h, IDOK);
    report_cell(list, 1, 7, L"51%");
    return IDOK;
}
static int cancel_light_grid(HWND h) {
    return change_light_grid(h, false);
}
static int adjust_light_grid(HWND h) {
    return change_light_grid(h, true);
}
static int stale_light_grid(HWND h) {
    HWND list = GetDlgItem(h, 20);
    HWND old = light_cell(h, 0, 5);
    CHECK(SetWindowTextW(old, L"111"));
    SendMessageW(h, WM_COMMAND, MAKEWPARAM(32, EN_KILLFOCUS), (LPARAM)old);
    MSG late = {0};
    CHECK(PeekMessageW(&late, h, WM_APP + 429, WM_APP + 429, PM_REMOVE));
    SendMessageW(old, WM_KEYDOWN, VK_ESCAPE, 0);
    HWND edit = light_cell(h, 1, 5);
    CHECK(SetWindowTextW(edit, L"222"));
    DispatchMessageW(&late);
    CHECK(GetDlgItem(h, 32) == edit);
    check_control_text(h, 32, L"222");
    CHECK(DestroyWindow(edit));
    edit = light_cell(h, 0, 5);
    CHECK(SetWindowTextW(edit, L"333"));
    app.doc.instance++;
    dialog_press(h, IDOK);
    CHECK(!GetDlgItem(h, 32));
    CHECK(ListView_GetItemCount(list) == 2);
    return IDOK;
}
static int stale_brightness(HWND h) {
    CHECK(SetDlgItemTextW(h, 11, L"55"));
    app.doc.instance++;
    dialog_press(h, IDOK);
    return IDOK;
}

static void light_table_commands(void) {
    command(NEW_PLAN);
    Json *prefs = app.prefs;
    app.prefs = copy(prefs);
    // Keep window placement separate so Cancel must restore the entire preferences object.
    setstr(app.prefs, "dialogMemory", "session");
    int mode = app.lights_mode;
    app.lights_mode = 0;
    Json *items = get(app.lib.data, "items"), *p = plan();
    Json *a = new_item(p, floor_data(), get(items, "el-light-track"), v(60, 100), 0);
    Json *b = new_item(p, floor_data(), get(items, "el-light-flush"), v(180, 90), 0);
    CHECK(a && b && has_lights(a) && has_lights(b));
    setstr(a, "label", "Desk");
    setstr(b, "label", "Entry");
    changed(true);
    select_one(a);
    uint64_t original = json_stamp(0, p), initial = json_stamp(0, app.prefs);
    int step = app.doc.current;
    unsigned instance = app.doc.instance;
    expect_step((DialogStep){214, L"Adjust Lights", NULL, stale_light_grid});
    command(EL_ADJUST);
    CHECK(app.doc.instance == instance + 1 && app.doc.current == step);
    app.doc.instance = instance;
    CHECK(json_stamp(0, p) == original && json_stamp(0, app.prefs) == initial);
    expect_step((DialogStep){237, L"Adjust Brightness", NULL, stale_brightness});
    command(EL_BRIGHTNESS);
    CHECK(app.doc.instance == instance + 1 && app.doc.current == step);
    app.doc.instance = instance;
    CHECK(json_stamp(0, p) == original);
    expect_step((DialogStep){214, L"Adjust Lights", NULL, cancel_light_grid});
    command(EL_ADJUST);
    CHECK(json_stamp(0, p) == original && json_stamp(0, app.prefs) == initial && !app.lights_mode &&
          app.doc.current == step);
    expect_step((DialogStep){214, L"Adjust Lights", NULL, adjust_light_grid});
    command(EL_ADJUST);
    CHECK(app.doc.current == step + 1 && fixture_lumens(a) == 1260 && app.lights_mode == 1);
    double pct = 0;
    CHECK(light_state(p, b, &pct) && fabs(pct - .51) < .0001 && num(get(b, "props"), "brightness") == 67);
    select_one(b);
    expect_step((DialogStep){237, L"Adjust Brightness", NULL, adjust_intensity});
    command(EL_BRIGHTNESS);
    CHECK(light_state(p, b, &pct) && fabs(pct - .67) < .0001);
    command(UNDO);
    command(UNDO);
    CHECK(app.doc.current == step && !count(get(plan(), "lightSets")));
    drop(app.prefs);
    app.prefs = prefs;
    app.lights_mode = mode;
    preferences_save();
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static void clipboard_electrical(void) {
    command(NEW_PLAN);
    clear_clipboard();
    Json *p = plan(), *catalog = get(app.lib.data, "items");
    Json *w = wall_add(p, level_id(), v(0, 0), v(240, 0), 6, "wall");
    Json *a = new_item(p, floor_data(), get(catalog, "el-switch"), v(80, 3), 0);
    Json *b = new_item(p, floor_data(), get(catalog, "el-light-flush"), v(140, 94), 0);
    CHECK(a && b && w);
    attach_device(a, w, 1, 80);
    Json *wire = connect_wire(p, a, b);
    CHECK(wire);
    setstr(wire, "color", "#997711");
    Json *set0 = create_light_set(p, "Reading", NULL, false);
    set_light_state(p, b, 0, 42);
    Json *set1 = create_light_set(p, "Evening", set0, false);
    set_light_state(p, b, 1, 76);
    CHECK(set0 && set1);
    changed(true);
    select_one(w);
    Json *locks = ensure(p, "layerLocks", OBJECT);
    setbool(locks, "electrical-wiring", true);
    int step = app.doc.current;
    command(CUT);
    CHECK(!app.clipboard && count(get(p, "walls")) == 1 && app.doc.current == step);
    unset(locks, "electrical-wiring");
    command(COPY_ITEM);
    CHECK(count(get(app.clipboard, "objects")) == 0 && count(get(app.clipboard, "walls")) == 1);
    command(CUT);
    CHECK(count(get(p, "objects")) == 1 && !count(get(p, "wires")) && !count(get(p, "walls")));
    CHECK(count(get(app.clipboard, "objects")) == 1 && count(get(app.clipboard, "wires")) == 1);
    changed(paste_selection(v(0, 240)));
    CHECK(count(get(p, "wires")) == 1 && count(get(p, "objects")) == 2);
    w = at(get(p, "walls"), 0);
    a = at(get(p, "objects"), 1);
    wire = at(get(p, "wires"), 0);
    CHECK(is(get(a, "elecWall"), "wall", id(w)) && is(wire, "from", id(a)) && is(wire, "to", id(b)));
    CHECK(is(wire, "color", "#997711") && fabs(num(a, "x") - 80) < .001 && num(a, "y") > 243);
    command(UNDO);
    command(UNDO);
    command(REDO);
    command(REDO);
    p = plan();
    a = at(get(p, "objects"), 1);
    b = at(get(p, "objects"), 0);
    CHECK(is(at(get(p, "wires"), 0), "from", id(a)));
    select_one(b);
    command(CUT);
    CHECK(!count(get(p, "wires")) && count(get(p, "objects")) == 1);
    command(PASTE_HOLD);
    CHECK(count(get(p, "wires")) == 1 && count(get(p, "objects")) == 2);
    b = at(get(p, "objects"), 1);
    double pct;
    CHECK(light_state(p, b, &pct) && fabs(pct - .76) < .0001);
    set0 = at(get(p, "lightSets"), 0);
    CHECK(!flag(get(set0, "on"), id(b)) && num(get(set0, "brightness"), id(b)) == 42);
    CHECK(is(at(get(p, "wires"), 0), "to", id(b)) && is(at(get(p, "wires"), 0), "from", id(a)));
    CHECK(add_level(p, NULL, false));
    changed(true);
    command(UP_FLOOR);
    command(PASTE_HOLD);
    CHECK(count(get(p, "wires")) == 1 && count(get(p, "objects")) == 3);
    CHECK(here(app.sel) && light_state(p, app.sel, &pct) && fabs(pct - .76) < .0001);
    Json *other = copy(p);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    CHECK(install_plan(other, L"", false));
    p = plan();
    CHECK(p == other && !app.level && app.clipboard);
    command(PASTE_HOLD);
    b = at(get(p, "objects"), 3);
    CHECK(here(b) && count(get(p, "wires")) == 1 && count(get(p, "objects")) == 4);
    CHECK(!light_state(p, b, &pct) && fabs(pct - 1) < .0001);
    clear_clipboard();
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static void clipboard_identifiers(void) {
    command(NEW_PLAN);
    clear_clipboard();
    Json *p = plan();
    Json *w = wall_add(p, level_id(), v(20, 40), v(220, 40), 6, "wall");
    Json *o = new_item(p, floor_data(), get(get(app.lib.data, "items"), "shape-box"), v(140, 118), 0);
    CHECK(w && o);
    setstr(w, "id", "sample:1");
    setstr(o, "id", "sample:1");
    Json *op = add_opening(w, 60, WINDOW_TOOL, 0, NULL);
    CHECK(op);
    setstr(op, "id", "sample:1");
    setstr(ensure(p, "materials", OBJECT), "sample:1:left", "brick-red");
    setstr(get(p, "materials"), "sample:1:frame", "wood-oak");
    Json *a = new_annotation(NOTE_LABEL, v(60, 40), v(60, 20), NULL, w);
    Json *b = new_annotation(NOTE_LABEL, xy(o), v(180, 190), NULL, o);
    Json *c = new_annotation(NOTE_LABEL, v(80, 40), v(80, 20), NULL, op);
    Json *d = create(p, "dimensions", level_id());
    setstr(d, "kind", "aligned");
    setpt(d, "a", pt(w, "a"));
    setpt(d, "b", xy(o));
    setnum(d, "offset", 10);
    dim_set_option(d, "anchors", 0, dim_wall_end(w, 0, 0));
    dim_set_option(d, "anchors", 1, dim_object(o, 0, 0));
    Json *e = copy(d);
    setstr(e, "id", "dim:2");
    dim_set_option(e, "anchors", 0, dim_open(op, 0, 0, 0));
    push(get(p, "dimensions"), e);
    changed(true);
    CHECK(label_target(p, a) == w && label_target(p, b) == o && label_target(p, c) == op);
    select_one(w);
    CHECK(toggle_selection(o) && toggle_selection(a) && toggle_selection(b) && toggle_selection(c));
    CHECK(toggle_selection(d) && toggle_selection(e));
    command(COPY_ITEM);
    CHECK(app.clipboard && paste_selection(v(300, 0)));
    changed(true);
    Json *cw = at(get(p, "walls"), 1), *co = at(get(p, "objects"), 1), *cop = at(get(p, "openings"), 1);
    CHECK(cw && co && cop && host(p, cop) == cw);
    CHECK(!SAME(id(cw), id(co)) && !SAME(id(cop), id(co)));
    Json *notes = get(p, "annotations"), *dims = get(p, "dimensions");
    CHECK(label_target(p, at(notes, 3)) == cw && label_target(p, at(notes, 4)) == co &&
          label_target(p, at(notes, 5)) == cop);
    CHECK(is(at(get(at(dims, 2), "anchors"), 0), "w", id(cw)));
    CHECK(is(at(get(at(dims, 2), "anchors"), 1), "o", id(co)));
    CHECK(is(at(get(at(dims, 3), "anchors"), 0), "o", id(cop)));
    CHECK(SAME(surface_override(p, cw, "left"), "brick-red") &&
          SAME(surface_override(p, cop, "frame"), "wood-oak"));
    clear_clipboard();
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static void clipboard_resources(void) {
    command(NEW_PLAN);
    clear_clipboard();
    Json *p = plan(), *picture = create(p, "textures", NULL);
    const char *url = "data:image/"
                      "png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+"
                      "A8AAQUBAScY42YAAAAASUVORK5CYII=";
    setstr(picture, "id", "img:plan");
    setstr(picture, "dataUrl", url);
    setstr(picture, "name", "Fabric");
    Json *other = create(p, "textures", NULL);
    setstr(other, "dataUrl", "unreferenced picture");
    Json *draft = material_draft(NULL, false);
    setstr(draft, "id", "custom:sample");
    setstr(draft, "texture", "asset:img:plan");
    setstr(draft, "name", "Linen");
    CHECK(save_material(p, draft));
    setstr(draft, "id", "custom:unused");
    CHECK(save_material(p, draft));
    drop(draft);
    Json *layer = create(p, "userLayers", NULL);
    setstr(layer, "id", "detail");
    setstr(layer, "name", "My detail");
    Json *type = copy(at(get(p, "wallTypes"), 0));
    CHECK(type && count(get(type, "layers")));
    setstr(type, "id", "panels");
    setstr(type, "name", "Panels");
    setstr(at(get(type, "layers"), 0), "material", "custom:sample");
    push(get(p, "wallTypes"), type);
    Json *w = wall_add(p, level_id(), v(0, 0), v(104, 0), 6, "wall");
    CHECK(apply_wall_type(p, w, type));
    assign_layer(w, "user:detail");
    char slot[256];
    snprintf(slot, sizeof slot, "%s:left", id(w));
    setstr(get(p, "materials"), slot, "custom:sample");
    Json *cab = new_item(p, floor_data(), get(get(app.lib.data, "items"), "shape-box"), v(30, 120), 0);
    setstr(ensure(cab, "mat", OBJECT), "door", "custom:sample");
    setstr(cab, "name", "custom:sample");
    Json *styles = put(settings(p), "textStyles", copy(note_styles(p)));
    Json *st = push(styles, copy(at(styles, 0)));
    setstr(st, "id", "custom-label");
    setstr(st, "name", "Project text");
    setnum(st, "size", 13);
    Json *note = new_annotation(TEXT_TOOL, v(0, 50), v(0, 50), NULL, NULL);
    CHECK(note);
    setstr(note, "text", "custom:sample");
    setstr(note, "style", id(st));
    Json *def = create(p, "cadBlockDefs", NULL);
    setstr(def, "id", "mark");
    setstr(def, "name", "Panel detail");
    Json *shape = create(def, "shapes", NULL);
    setstr(shape, "kind", "polyline");
    setstr(shape, "imageId", id(picture));
    setstr(shape, "layer", "user:detail");
    setbool(shape, "box", true);
    setbool(shape, "closed", true);
    Json *pts = put(shape, "pts", node(ARRAY));
    for (int j = 0; j < 4; j++)
        setxy(push(pts, node(OBJECT)), v(j == 1 || j == 2 ? 40 : 0, j >= 2 ? 20 : 0));
    Json *block = create(p, "cadBlocks", level_id());
    setstr(block, "def", id(def));
    setpt(block, "at", v(20, 88));
    const char *raw =
        "{\"id\":\"file\",\"name\":\"Detail.dxf\",\"v\":2,\"w\":20,\"h\":10,"
        "\"layers\":[{\"name\":\"Profiles\"}],\"shapes\":[{\"l\":0,\"t\":\"pl\",\"p\":[0,0,20,10]}]}";
    Json *file = parse(raw, strlen(raw)), *imp = place_import(p, file, level_id(), v(0, 180), NULL);
    CHECK(imp);
    drop(file);
    setstr(ensure(imp, "layerMap", OBJECT), "Profiles", "user:detail");
    changed(true);
    select_one(w);
    CHECK(toggle_selection(cab) && toggle_selection(note) && toggle_selection(block) && toggle_selection(imp));
    command(COPY_ITEM);
    Json *clip = app.clipboard;
    CHECK(clip && count(get(clip, "textures")) == 1 && count(get(clip, "customMaterials")) == 1);
    CHECK(count(get(clip, "cadBlockDefs")) == 1 && count(get(clip, "cadData")) == 1);
    CHECK(count(get(clip, "wallTypes")) == 1 && count(get(clip, "userLayers")) == 1);
    CHECK(count(get(settings(clip), "textStyles")) == 1);
    uint64_t stamp = json_stamp(0, clip);
    Json *target = copy(p);
    setstr(at(get(target, "textures"), 0), "dataUrl", "another picture");
    setstr(at(get(target, "customMaterials"), 0), "name", "Stone");
    setstr(find_id(get(target, "wallTypes"), "panels"), "name", "Brick");
    setstr(at(get(target, "userLayers"), 0), "name", "Unrelated");
    setnum(find_id(get(settings(target), "textStyles"), "custom-label"), "size", 7);
    setstr(at(get(target, "cadBlockDefs"), 0), "name", "Chain");
    setstr(get(get(target, "cadData"), "file"), "name", "Other.dxf");
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    CHECK(install_plan(target, L"", false));
    p = plan();
    CHECK(p == target && get(p, "cadData"));
    int num_types = count(get(p, "wallTypes")), num_styles = count(get(settings(p), "textStyles"));
    for (int i = 1; i <= 2; i++) {
        CHECK(paste_selection(v(200 * i, 0)));
        changed(true);
        CHECK(json_stamp(0, clip) == stamp && selection_count() == 5);
        CHECK(count(get(p, "textures")) == 3 && count(get(p, "customMaterials")) == 3);
        CHECK(count(get(p, "userLayers")) == 2 && count(get(p, "wallTypes")) == num_types + 1);
        CHECK(count(get(settings(p), "textStyles")) == num_styles + 1);
        CHECK(count(get(p, "cadBlockDefs")) == 2 && count(get(p, "cadData")) == 2);
        w = at(get(p, "walls"), i);
        cab = at(get(p, "objects"), i);
        note = at(get(p, "annotations"), i);
        block = at(get(p, "cadBlocks"), i);
        imp = at(get(p, "cadImports"), i);
        Json *mat = material_def(app.lib, p, surface_override(p, w, "left"));
        CHECK(is(mat, "name", "Linen") && !is(mat, "id", "custom:sample"));
        CHECK(is(cab, "name", "custom:sample") && is(get(cab, "mat"), "door", id(mat)));
        CHECK(!strncmp(text(mat, "texture"), "asset:", 6));
        picture = find_id(get(p, "textures"), text(mat, "texture") + 6);
        CHECK(is(picture, "dataUrl", url) && !is(picture, "id", "img:plan"));
        type = find_id(get(p, "wallTypes"), text(w, "typeId"));
        CHECK(is(type, "name", "Panels") && is(at(get(type, "layers"), 0), "material", id(mat)));
        const char *l = object_layer(p, w, "");
        CHECK(!strncmp(l, "user:", 5) && is(find_id(get(p, "userLayers"), l + 5), "name", "My detail"));
        CHECK(is(note, "text", "custom:sample") && num(note_style(p, note), "size") == 13);
        def = find_id(get(p, "cadBlockDefs"), text(block, "def"));
        shape = at(get(def, "shapes"), 0);
        CHECK(is(def, "name", "Panel detail") && is(shape, "imageId", id(picture)) && is(shape, "layer", l));
        CHECK(is(cad_source_data(p, imp), "name", "Detail.dxf") && is(get(imp, "layerMap"), "Profiles", l));
        CHECK(is(at(get(p, "textures"), 0), "dataUrl", "another picture") &&
              is(at(get(p, "customMaterials"), 0), "name", "Stone"));
        CHECK(is(find_id(get(p, "wallTypes"), "panels"), "name", "Brick") &&
              is(get(get(p, "cadData"), "file"), "name", "Other.dxf"));
    }
    command(UNDO);
    command(UNDO);
    CHECK(count(get(plan(), "textures")) == 2 && count(get(plan(), "cadData")) == 1);
    command(REDO);
    CHECK(count(get(plan(), "textures")) == 3 && count(get(plan(), "cadData")) == 2);
    clear_clipboard();
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static int plan_paper_options(HWND h) {
    inspector_page(h, L"Drawing sheet");
    inspector_choose(h, 0, L"A3");
    inspector_choose(h, 1, L"Portrait");
    inspector_choose(h, 2, L"1:100");
    inspector_check(h, 3, false);
    inspector_check(h, 4, true);
    return IDOK;
}
static int layout_paper_options(HWND h) {
    inspector_page(h, L"Layout Pages");
    inspector_choose(h, 0, L"Letter");
    inspector_choose(h, 1, L"Portrait");
    inspector_choose(h, 2, L"Bottom");
    inspector_change(h, 3, L"0.25");
    return IDOK;
}
static int layout_margin_only(HWND h) {
    inspector_page(h, L"Layout Pages");
    check_combo_value(h, 0, L"Letter");
    check_combo_value(h, 1, L"Portrait");
    inspector_change(h, 3, L"0.375");
    return IDOK;
}
static int hide_layout_layers(HWND h) {
    inspector_page(h, L"Layers");
    inspector_check(h, 4, false);
    inspector_check(h, 5, false);
    return IDOK;
}
static int restore_layout_layers(HWND h) {
    inspector_page(h, L"Layers");
    CHECK(IsDlgButtonChecked(h, 304) == BST_UNCHECKED && IsDlgButtonChecked(h, 305) == BST_UNCHECKED);
    inspector_check(h, 4, true);
    inspector_check(h, 5, true);
    return IDOK;
}
static int stale_sheet_setup(HWND h) {
    inspector_page(h, L"Drawing sheet");
    inspector_choose(h, 0, L"Letter");
    setstr(plan(), "otherSheetEdit", "kept");
    CHECK(commit(&app.doc));
    return IDOK;
}

static int preview_one_drawing(HWND h) {
    wchar_t label[1024];
    CHECK(!GetWindowLongPtrW(h, DWLP_USER) && IsWindowEnabled(GetDlgItem(h, 14)));
    CHECK(!IsWindowEnabled(GetDlgItem(h, 12)) && !IsWindowEnabled(GetDlgItem(h, 13)));
    paint_control(h, 10);
    CHECK(GetDlgItemTextW(h, 11, label, COUNT(label)) && wcsstr(label, L"1 / 1") && wcsstr(label, L"1:100"));
    CheckDlgButton(h, 15, BST_CHECKED);
    SendMessageW(h, WM_COMMAND, 15, 0);
    paint_control(h, 10);
    CHECK(GetDlgItemTextW(h, 11, label, COUNT(label)) && !wcsstr(label, L"Unavailable"));
    return IDOK;
}

static void sheet_setup_commands(void) {
    command(NEW_PLAN);
    expect_inspector(L"Drawing Sheet Setup", plan_paper_options);
    command(LY_SETUP);
    Json *p = plan(), *setup = get(p, "drawingSheet");
    CHECK(is(setup, "paper", "a3") && is(setup, "orientation", "portrait") && is(setup, "scale", "1:100"));
    CHECK(!flag(setup, "titleBlock") && flag(setup, "mono"));
    uint64_t stamp = json_stamp(0, setup);
    expected_dialog = 211;
    dialog_test = preview_one_drawing;
    command(LY_PREVIEW);
    CHECK(!dialog_test && json_stamp(0, get(plan(), "drawingSheet")) == stamp);
    expected_dialog = 207;
    expect_inspector(L"Drawing Sheet Setup", stale_sheet_setup);
    command(LY_SETUP);
    CHECK(is(plan(), "otherSheetEdit", "kept") && json_stamp(0, get(plan(), "drawingSheet")) == stamp);
    bool on = flag(app.prefs, "layoutDrawingSheet");
    command(LY_OUTLINE);
    CHECK(flag(app.prefs, "layoutDrawingSheet") == !on);
    command(LY_OUTLINE);
    CHECK(flag(app.prefs, "layoutDrawingSheet") == on);
    command(SHEETS);
    HWND h = workspace_find(SHEETS);
    CHECK(h && workspace_active() == h && page(0));
    expect_inspector(L"Layout Page Information", page_info);
    command(LY_PAGE_INFO);
    command(LY_AFTER);
    CHECK(page(1));
    HWND list = GetDlgItem(h, 10), canvas = GetDlgItem(h, 25);
    expect_choice(L"Go To Layout Page", L"0   Page Template");
    command(LY_CHANGE);
    CHECK(ListBox_GetCurSel(list) == 0);
    expect_choice(L"Go To Layout Page", L"S-3   Site drawing");
    command(LY_CHANGE);
    CHECK(ListBox_GetCurSel(list) == 1);
    expect_choice(L"Go To Layout Page", NULL);
    command(LY_CHANGE);
    CHECK(ListBox_GetCurSel(list) == 1);
    expect_inspector(L"Drawing Sheet Setup", layout_paper_options);
    command(LY_SETUP);
    Json *defaults = property(plan(), "layout.defaults");
    CHECK(is(defaults, "paper", "letter") && is(defaults, "orientation", "portrait") &&
          is(defaults, "strip", "bottom"));
    CHECK(fabs(num(defaults, "margin") - .25) < .001);
    CHECK(is(page(0), "paper", "letter") && is(page(1), "paper", "letter") &&
          is(page(1), "orientation", "portrait"));
    CHECK(json_stamp(0, get(plan(), "drawingSheet")) == stamp);
    command(UNDO);
    CHECK(!is(page(0), "paper", "letter") && !is(page(1), "paper", "letter"));
    command(REDO);
    CHECK(is(page(0), "paper", "letter") && is(page(1), "paper", "letter"));
    setstr(page(1), "paper", "a2");
    changed(true);
    expect_inspector(L"Drawing Sheet Setup", layout_margin_only);
    command(LY_SETUP);
    CHECK(is(page(1), "paper", "a2") &&
          fabs(num(property(plan(), "layout.defaults"), "margin") - .375) < .0001);
    RECT r = paint_control(h, 25);
    int x = r.right / 2, y = r.bottom / 2;
    key_event(canvas, 'W', false, false, false);
    drag(canvas, x - 42, y, x + 42, y);
    CHECK(drawing(0) && !sheet_hidden(get(plan(), "layout"), drawing(0)));
    expect_inspector(L"Layout Page Display Options", hide_layout_layers);
    command(LY_DISPLAY);
    CHECK(sheet_hidden(get(plan(), "layout"), drawing(0)) && count(property(plan(), "layout.hidden")) == 2);
    CHECK(!ListBox_GetSelCount(GetDlgItem(h, 11)));
    expect_inspector(L"Layout Page Display Options", restore_layout_layers);
    command(LY_DISPLAY);
    CHECK(!get(get(plan(), "layout"), "hidden") && !sheet_hidden(get(plan(), "layout"), drawing(0)));
    command(LY_MASTER);
    expect_choice(L"Choose Layout Page", NULL);
    command(LY_SHEET_PDF);
    check_ui_idle();
    key_event(canvas, 'W', true, false, false);
    CHECK(!workspace_find(SHEETS));
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static void roof_join_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    app.zoom = 1;
    app.center = v(app.width * .5, app.height * .5);
    Json *p = plan(), *s = settings(p), *vis = visibility(p, false);
    setbool(vis, "roof", true);
    setbool(s, "autoRoof", false);
    Json *r = slope_sample(20, 48, 108), *other = slope_sample(20, 48, 108);
    setpt(other, "baseA", v(20, 141));
    setpt(other, "baseB", v(260, 141));
    setpt(other, "up", v(0, -1));
    Json *ring = get(other, "outline");
    EACH (ring, i) {
        V a = xy(at(ring, i));
        setxy(at(ring, i), v(a.x, 138 - a.y));
    }
    Json *lower = slope_sample(20, 160, 101);
    Json *parallel = slope_sample(300, 130, 108);
    setbool(r, "auto", true);
    changed(true);
    CHECK(here(r) && object_visible(p, r, "roof", false));
    uint64_t stamp = json_stamp(0, p), target = json_stamp(0, other), under = json_stamp(0, lower);
    int step = app.doc.current;
    select_one(r);
    command(JOIN_ROOFS);
    CHECK(app.variant == JOIN_ROOFS && app.sel == r && is(app.tool_options, "first", id(r)));
    canvas_click(260, 270, 0);
    CHECK(app.sel == r && app.doc.current == step);
    expect_prompt(L"HomeCraft", L"Parallel planes", IDOK);
    canvas_click(380, 80, 0);
    CHECK(app.sel == r && json_stamp(0, p) == stamp && app.doc.current == step);
    canvas_click(140, 125, 0);
    CHECK(app.tool == SELECT_TOOL && app.sel == r && selection_count() == 1 && app.doc.current == step + 1);
    CHECK(flag(r, "edited") && !flag(r, "auto") && !flag(s, "autoRoof"));
    CHECK(json_stamp(0, other) != target && json_stamp(0, lower) == under);
    CHECK(in_outline(get(r, "outline"), v(140, 69)) && !in_outline(get(r, "outline"), v(140, 70)));
    CHECK(in_outline(get(other, "outline"), v(140, 69)) && !in_outline(get(other, "outline"), v(140, 68)));
    CHECK(fabs(roof_z(r, v(140, 69)) - roof_z(other, v(140, 69))) < .001);
    CHECK(num(parallel, "pitch") == 6);
    command(UNDO);
    p = plan();
    r = at(get(p, "roofPlanes"), 0);
    other = at(get(p, "roofPlanes"), 1);
    CHECK(!in_outline(get(r, "outline"), v(140, 69)) && flag(r, "auto") && json_stamp(0, other) == target);
    command(REDO);
    CHECK(in_outline(get(at(get(plan(), "roofPlanes"), 0), "outline"), v(140, 69)));
    CHECK(in_outline(get(at(get(plan(), "roofPlanes"), 1), "outline"), v(140, 69)));
    command(UNDO);
    p = plan();
    r = at(get(p, "roofPlanes"), 0);
    other = at(get(p, "roofPlanes"), 1);
    select_one(r);
    setbool(ensure(p, "layerLocks", OBJECT), "roof", true);
    command(JOIN_ROOFS);
    CHECK(!app.variant && app.doc.current == step);
    unset(p, "layerLocks");
    select_one(r);
    command(ROOF_JOIN_TOOL);
    CHECK(app.sel == r && flag(app.tool_options, "selected"));
    key_event(app.canvas, VK_ESCAPE, false, false, false);
    CHECK(!app.variant && app.sel == r && app.doc.current == step);
    select_one(NULL);
    command(ROOF_JOIN_TOOL);
    CHECK(app.variant == ROOF_JOIN_TOOL && !app.sel);
    canvas_click(140, 45, 0);
    CHECK(app.sel == r && is(app.tool_options, "first", id(r)));
    canvas_click(140, 93, 0);
    CHECK(app.tool == SELECT_TOOL && app.sel == other && app.doc.current == step + 1);
    CHECK(in_outline(get(r, "outline"), v(140, 69)) && in_outline(get(other, "outline"), v(140, 69)));
    CHECK(!in_outline(get(r, "outline"), v(140, 70)) && !in_outline(get(other, "outline"), v(140, 68)));
    command(UNDO);
    p = plan();
    r = at(get(p, "roofPlanes"), 0);
    other = at(get(p, "roofPlanes"), 1);
    ring = get(other, "outline");
    for (int i = 0; i < 2; i++) {
        double x = i ? 60 : 320;
        setpt(other, "baseA", v(x, 141));
        setpt(other, "baseB", v(x + 240, 141));
        EACH (ring, j)
            setxy(at(ring, j), v(x + ((j == 1 || j == 2) ? 240 : 0), xy(at(ring, j)).y));
        changed(true);
        stamp = json_stamp(0, p);
        step = app.doc.current;
        select_one(r);
        command(JOIN_ROOFS);
        expect_prompt(L"HomeCraft", i ? L"One edge extends" : L"miss each other by", IDOK);
        canvas_click((int)x + 60, 140, 0);
        if (!i) {
            CHECK(app.doc.current == step && json_stamp(0, p) == stamp && app.variant == JOIN_ROOFS);
            key_event(app.canvas, VK_ESCAPE, false, false, false);
        } else {
            CHECK(app.doc.current == step + 1 && app.tool == SELECT_TOOL);
            CHECK(count(get(r, "outline")) == 5 && count(get(other, "outline")) == 5);
        }
    }
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}

static int size_export_view(HWND h) {
    inspector_page(h, L"Picture");
    inspector_choose(h, 2, L"Custom pixels");
    inspector_check(h, 8, false);
    inspector_change(h, 3, L"307");
    inspector_change(h, 4, L"195");
    wchar_t desc[128];
    CHECK(GetDlgItemTextW(h, 13, desc, COUNT(desc)) && wcsstr(desc, L"307 x 195"));
    return IDOK;
}
static int size_export_traced(HWND h) {
    size_export_view(h);
    inspector_page(h, L"Physically Based");
    CHECK(!IsWindowEnabled(GetDlgItem(h, 300)) && IsWindowEnabled(GetDlgItem(h, 301)) &&
          IsWindowEnabled(GetDlgItem(h, 302)));
    inspector_change(h, 1, L"1");
    inspector_change(h, 2, L"1");
    return IDOK;
}
static void picture_commands(const wchar_t *dir) {
    command(NEW_PLAN);
    room_box(0, 0, 324, 216);
    changed(true);
    uint64_t stamp = json_stamp(0, plan());
    int step = app.doc.current;
    wchar_t path[1024];
    swprintf(path, COUNT(path), L"%ls\\Camera.png", dir);
    expect_inspector(L"Export Picture", size_export_view);
    expect_file(true, L"png", path);
    before_file_answer = change_export_floor;
    command(IMAGE_3D);
    CHECK(!before_file_answer && app.level == 1 && GetFileAttributesW(path) == INVALID_FILE_ATTRIBUTES);
    app.level = 0;
    expect_inspector(L"Export Picture", size_export_view);
    expect_file(true, L"png", path);
    command(IMAGE_3D);
    CHECK(app.view == ORBIT_VIEW && !app.printing);
    Json *pic = node(OBJECT);
    uint32_t *pixels = NULL;
    int w = 0, height = 0;
    CHECK(import_picture(path, pic, 512, NULL) && decode_picture(pic, 512, &pixels, &w, &height));
    CHECK(w == 307 && height == 195);
    HGLOBAL clip = capture_dib(w, height);
    BITMAPINFOHEADER *head = clip ? GlobalLock(clip) : NULL;
    CHECK(head && head->biWidth == w && head->biHeight == height);
    uint32_t *copied = (uint32_t *)(head + 1);
    int different = 0, colors = 0;
    for (int y = 0; y < height; y++)
        for (int x = 0; x < w; x++) {
            uint32_t a = pixels[y * w + x], b = copied[(height - 1 - y) * w + x];
            different += ((a ^ b) & 0xffffff) != 0;
            colors += ((a ^ pixels[0]) & 0xffffff) != 0;
        }
    CHECK(!different && colors > w * height / 20);
    GlobalUnlock(clip);
    GlobalFree(clip);
    free(pixels);
    drop(pic);
    png_size(path, 307, 195);
    command(R_PBR);
    expect_inspector(L"Export Picture", size_export_traced);
    expect_file(true, L"png", path);
    expect_step((DialogStep){204, L"Rendering", NULL, progress_worker});
    command(R_EXPORT);
    png_size(path, 307, 195);
    expect_inspector(L"Export Picture", size_export_traced);
    expect_file(true, L"png", NULL);
    command(IMAGE_3D);
    CHECK(GetFileAttributesW(path) == INVALID_FILE_ATTRIBUTES);
    CHECK(json_stamp(0, plan()) == stamp && step == app.doc.current);
    command(SHADED);
    command(VIEW_CLOSE_ALL);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static int frame_porch(HWND h) {
    inspector_page(h, L"Deck");
    check_dimension(h, 0, -1);
    CHECK(IsDlgButtonChecked(h, 301) == BST_CHECKED);
    check_dimension(h, 2, 47);
    check_combo_value(h, 3, L"Concrete slab");
    inspector_choose(h, 3, L"Framed with deck planking");
    inspector_change(h, 0, L"-6 in");
    CHECK(IsDlgButtonChecked(h, 301) == BST_UNCHECKED);
    check_dimension(h, 2, 42);
    inspector_page(h, L"Materials");
    check_combo_value(h, 0, L"Composite Decking Gray");
    inspector_choose(h, 0, L"Cedar Decking");
    inspector_page(h, L"Deck Planking");
    check_dimension(h, 0, 5.5);
    CHECK(IsDlgButtonChecked(h, 304) == BST_CHECKED);
    inspector_change(h, 0, L"6 in");
    inspector_change(h, 1, L"1/8 in");
    inspector_change(h, 3, L"-45");
    CHECK(IsDlgButtonChecked(h, 304) == BST_UNCHECKED);
    inspector_change(h, 5, L"2");
    inspector_change(h, 7, L"6 ft");
    inspector_page(h, L"Deck Support");
    inspector_choose(h, 0, L"2x10");
    inspector_change(h, 1, L"12 in");
    inspector_choose(h, 3, L"Flush with joists");
    inspector_change(h, 5, L"3");
    inspector_page(h, L"Posts");
    inspector_choose(h, 1, L"4x4");
    inspector_change(h, 2, L"5 ft");
    return IDOK;
}
static int reset_porch(HWND h) {
    inspector_page(h, L"Deck");
    check_dimension(h, 0, -6);
    check_combo_value(h, 3, L"Framed with deck planking");
    wchar_t buf[200];
    CHECK(GetDlgItemTextW(h, 304, buf, COUNT(buf)) && wcsstr(buf, L"total"));
    CHECK(GetDlgItemTextW(h, 306, buf, COUNT(buf)) && wcsstr(buf, L"joists"));
    inspector_check(h, 1, true);
    check_dimension(h, 0, -1);
    check_dimension(h, 2, 47);
    inspector_page(h, L"Deck Planking");
    check_control_text(h, 303, L"135");
    inspector_check(h, 4, true);
    inspector_change(h, 7, L"0");
    inspector_page(h, L"Materials");
    inspector_choose(h, 0, L"Brick Pavers (Herringbone)");
    inspector_page(h, L"Deck");
    check_combo_value(h, 3, L"Concrete slab");
    return IDOK;
}
static int paint_patio(HWND h) {
    inspector_page(h, L"General");
    check_combo_value(h, 0, L"Patio");
    check_combo_value(h, 1, L"Brick Pavers (Herringbone)");
    inspector_choose(h, 1, L"Broom-Finish Concrete");
    inspector_change(h, 2, L"5 in");
    inspector_page(h, L"Deck");
    check_dimension(h, 0, -48);
    check_dimension(h, 2, 0);
    inspector_check(h, 1, false);
    return IDOK;
}
static int make_polygon_porch(HWND h) {
    inspector_page(h, L"General");
    inspector_choose(h, 0, L"Porch");
    check_combo_value(h, 1, L"Composite Decking Gray");
    inspector_page(h, L"Deck");
    check_dimension(h, 0, -1);
    CHECK(IsDlgButtonChecked(h, 301) == BST_CHECKED);
    return IDOK;
}
static int porch_steps(HWND h) {
    inspector_page(h, L"Steps");
    check_dimension(h, 2, 60);
    inspector_check(h, 0, true);
    inspector_change(h, 1, L"3");
    inspector_change(h, 2, L"54 in");
    inspector_change(h, 3, L"0.4");
    inspector_page(h, L"Railing");
    inspector_choose(h, 1, L"Horizontal boards");
    inspector_change(h, 2, L"42 in");
    return IDOK;
}
static int pave_porch(HWND h) {
    inspector_page(h, L"General");
    inspector_choose(h, 0, L"Patio");
    check_combo_value(h, 1, L"Broom-Finish Concrete");
    inspector_page(h, L"Deck");
    check_dimension(h, 0, -48);
    return IDOK;
}
static int concurrent_platform(HWND h) {
    inspector_page(h, L"General");
    inspector_change(h, 2, L"7 in");
    setnum(app.sel, "thickness", 9);
    return IDOK;
}
static void platform_commands(void) {
    command(NEW_PLAN);
    Json *p = plan(), *l = floor_data(), *pts = node(ARRAY);
    const V box[] = {{0, 0}, {210, 0}, {210, 144}, {0, 144}};
    for (int i = 0; i < 4; i++)
        setxy(push(pts, node(OBJECT)), box[i]);
    setnum(settings(p), "grade", -48);
    Json *tag = add_deck_room(p, l, "porch", pts, NULL);
    drop(pts);
    CHECK(tag);
    changed(true);
    select_one(tag);
    int step = app.doc.current;
    expect_inspector(L"Room Specification", frame_porch);
    command(SPEC);
    check_ui_idle();
    Json *cfg = get(tag, "deck");
    CHECK(app.doc.current == step + 1 && SAME(surface_override(p, tag, "floor"), "decking-cedar"));
    CHECK(num(cfg, "height") == -6 && num(cfg, "boardWidth") == 6 && num(cfg, "boardGap") == .125);
    CHECK(num(cfg, "boardAngle") == 135 && num(cfg, "maxPlankLength") == 72 && num(cfg, "borderPlanks") == 2);
    CHECK(is(cfg, "joistSize", "2x10") && num(cfg, "joistSpacing") == 12 && num(cfg, "beamPlies") == 3);
    CHECK(is(cfg, "beamPosition", "with") && is(cfg, "postSize", "4x4") && num(cfg, "postSpacing") == 60);
    CHECK(!get(tag, "_porchFloor") && !get(cfg, "resetHeight") && !get(cfg, "autoAngle"));
    expect_inspector(L"Room Specification", reset_porch);
    command(DECK_DETAILS);
    check_ui_idle();
    CHECK(!get(cfg, "height") && !get(cfg, "boardAngle") && !get(cfg, "maxPlankLength"));
    CHECK(SAME(surface_override(p, tag, "floor"), "pavers-brick"));
    Deck d = deck_layout(p, tag, &app.faces, 0);
    CHECK(d.slab && d.top == -1);
    free_deck(&d);
    Json *o = create(p, "decks", id(l)), *r = put(o, "pts", node(ARRAY));
    setstr(o, "kind", "patio");
    for (int i = 0; i < 4; i++)
        setxy(push(r, node(OBJECT)), add(box[i], v(350, 0)));
    CHECK(assign_surface(p, o, "surface", "pavers-brick"));
    changed(true);
    select_one(o);
    step = app.doc.current;
    expect_inspector(L"Deck, Porch", concurrent_platform);
    command(SPEC);
    CHECK(app.doc.current == step && num(o, "thickness") == 9);
    unset(o, "thickness");
    expect_inspector(L"Deck, Porch", paint_patio);
    command(SPEC);
    CHECK(num(o, "thickness") == 5 && num(o, "height") == -48 && !*surface_override(p, o, "surface"));
    expect_inspector(L"Deck, Porch", make_polygon_porch);
    command(SPEC);
    CHECK(is(o, "kind", "porch") && !get(o, "height") && !get(o, "material"));
    expect_inspector(L"Deck, Porch", porch_steps);
    command(SPEC);
    Json *st = get(o, "steps");
    CHECK(num(st, "width") == 54 && num(st, "edge") == 2 && num(st, "at") == .4);
    CHECK(is(o, "railingStyle", "horizontal") && num(o, "railingHeight") == 42);
    expect_inspector(L"Deck, Porch", pave_porch);
    command(SPEC);
    CHECK(is(o, "kind", "patio") && !get(o, "steps") && !get(o, "material"));
    command(UNDO);
    o = at(get(plan(), "decks"), 0);
    CHECK(is(o, "kind", "porch") && num(get(o, "steps"), "width") == 54);
    command(REDO);
    CHECK(is(at(get(plan(), "decks"), 0), "kind", "patio"));
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}

static Json *porch_stair_wall(void) {
    Json *walls = get(plan(), "walls");
    for (int i = 0; i < count(walls); i++) {
        Json *wall = at(walls, i);
        if (is(wall, "kind", "deck-railing") && is(get(wall, "deckRail"), "edge", "steps"))
            return wall;
    }
    return NULL;
}
static int cancel_new_porch(HWND h) {
    inspector_page(h, L"Edge 1");
    CHECK(IsDlgButtonChecked(h, 300) && IsDlgButtonChecked(h, 304));
    render_diagram(h);
    inspector_check(h, 0, false);
    render_diagram(h);
    CHECK(!IsWindowEnabled(GetDlgItem(h, 301)));
    return IDCANCEL;
}
static int porch_two_posts(HWND h) {
    inspector_page(h, L"Edge 1");
    CHECK(IsDlgButtonChecked(h, 300) && IsDlgButtonChecked(h, 304));
    inspector_page(h, L"Posts 1");
    inspector_change(h, 1, L"2");
    inspector_choose(h, 0, L"Equal spaces between ends");
    render_diagram(h);
    inspector_page(h, L"Edge 1");
    CHECK(IsDlgButtonChecked(h, 304));
    inspector_change(h, 3, L"900 in");
    CHECK(!IsWindowEnabled(GetDlgItem(h, IDOK)));
    inspector_change(h, 3, L"8 in");
    render_diagram(h);
    CHECK(IsWindowEnabled(GetDlgItem(h, IDOK)));
    return IDOK;
}
static int porch_single_post(HWND h) {
    inspector_page(h, L"Posts 1");
    check_control_text(h, 301, L"2");
    SendDlgItemMessageW(h, 304, BM_CLICK, 0, 0);
    check_control_text(h, 301, L"3");
    check_control_text(h, 302, L"3");
    inspector_change(h, 3, L"24 in");
    CHECK(!IsWindowEnabled(GetDlgItem(h, IDOK)));
    inspector_change(h, 3, L"268 in");
    CHECK(IsWindowEnabled(GetDlgItem(h, IDOK)));
    render_diagram(h);
    SendDlgItemMessageW(h, 305, BM_CLICK, 0, 0);
    check_control_text(h, 301, L"2");
    inspector_page(h, L"Edge 1");
    CHECK(IsDlgButtonChecked(h, 304));
    return IDOK;
}
static int porch_beam_only(HWND h) {
    inspector_page(h, L"Edge");
    CHECK(IsDlgButtonChecked(h, 305) && IsDlgButtonChecked(h, 308));
    inspector_check(h, 5, false);
    CHECK(IsDlgButtonChecked(h, 308));
    return IDOK;
}
static int porch_other_end(HWND h) {
    inspector_page(h, L"Edge 1");
    inspector_choose(h, 2, L"End B");
    inspector_change(h, 3, L"12 in");
    inspector_page(h, L"Posts 1");
    inspector_change(h, 2, L"1");
    inspector_change(h, 3, L"68 in");
    check_combo_value(h, 0, L"Individual positions");
    render_diagram(h);
    return IDOK;
}
static int porch_remove_stairs(HWND h) {
    inspector_page(h, L"Edge 1");
    inspector_check(h, 0, false);
    inspector_page(h, L"Posts 1");
    inspector_change(h, 1, L"0");
    render_diagram(h);
    CHECK(IsWindowEnabled(GetDlgItem(h, IDOK)));
    return IDOK;
}
static int porch_restore_stairs(HWND h) {
    inspector_page(h, L"Edge 1");
    inspector_check(h, 0, true);
    inspector_change(h, 1, L"42 in");
    inspector_change(h, 3, L"30 in");
    inspector_page(h, L"Posts 1");
    inspector_change(h, 1, L"2");
    inspector_choose(h, 0, L"Equal, including both ends");
    render_diagram(h);
    return IDOK;
}
static void porch_components(Json *tag, double from, double width, int posts, double x0, double x1) {
    Json *p = plan(), *walls = get(p, "walls"), *stair = porch_stair_wall();
    int beams = 0, columns = 0;
    bool first = false, last = false;
    for (int j = 0; j < count(walls); j++) {
        Json *wall = at(walls, j);
        if (fabs(pt(wall, "a").y) > .01 || fabs(pt(wall, "b").y) > .01)
            continue;
        Deck bay = deck_railing(p, wall, &app.faces);
        beams += bay.counts[DK_LINTEL];
        columns += bay.counts[DK_COLUMN];
        for (int k = 0; k < bay.used; k++) {
            DeckPart *part = &bay.parts[k];
            if (part->type == DK_COLUMN) {
                double x = (part->q[0].x + part->q[2].x) * .5;
                first |= fabs(x - x0) < .01;
                last |= fabs(x - x1) < .01;
            }
        }
        free_deck(&bay);
    }
    CHECK(beams == 3 && columns == posts && (!posts || (first && last)));
    Deck deck = deck_layout(p, tag, &app.faces, 0);
    CHECK(deck.counts[DK_PAD] == (width > 0) && (width > 0) == (stair != NULL));
    if (width > 0) {
        CHECK(fabs(length(vec(stair)) - width - 4.5) < .01 && fabs(pt(stair, "a").x - from) < .01);
        CHECK(deck.counts[DK_STEP_BLOCK] + deck.counts[DK_STEP] > 0);
        for (int i = 0; i < deck.used; i++) {
            DeckPart *part = &deck.parts[i];
            if (part->type == DK_PAD || part->type == DK_STEP || part->type == DK_STEP_BLOCK)
                CHECK(fabs((part->q[0].x + part->q[2].x) * .5 - from - (width + 4.5) * .5) < .01);
        }
    }
    free_deck(&deck);
}
static void porch_edge_commands(void) {
    command(NEW_PLAN);
    setnum(settings(plan()), "grade", -28);
    changed(true);
    int step = app.doc.current;
    for (int accept = 0; accept <= 1; accept++) {
        command(DRAW_PORCH);
        sketch_point(v(0, 0));
        sketch_point(v(300, 0));
        sketch_point(v(300, 144));
        sketch_point(v(0, 144));
        expect_inspector(L"Porch Edges and Stairs", accept ? porch_two_posts : cancel_new_porch);
        CHECK(sketch_key(VK_RETURN));
        CHECK(!dialog_test && app.doc.current == step + accept);
        if (!accept)
            CHECK(!count(get(plan(), "walls")) && !count(get(plan(), "roomTags")));
    }
    command(SELECT_TOOL);
    Json *tag = at(get(plan(), "roomTags"), 0);
    CHECK(tag && is(tag, "type", "porch"));
    porch_components(tag, 8, 60, 2, 100, 200);
    select_one(porch_stair_wall());
    int cmd = command_id("decks.edges");
    CHECK(cmd && menu_enabled(cmd));
    expect_inspector(L"Porch Edges and Stairs", porch_single_post);
    command(cmd);
    porch_components(tag, 8, 60, 2, 100, 200);
    Json *rail = NULL;
    for (int i = 0; i < count(get(plan(), "walls")); i++) {
        Json *w = at(get(plan(), "walls"), i);
        if (count(get(get(w, "deckRail"), "postOffsets")) == 2)
            rail = w;
    }
    CHECK(rail);
    select_one(rail);
    expect_inspector(L"Deck Railing Specification", porch_beam_only);
    command(SPEC);
    CHECK(!dialog_test && !flag(get(rail, "deckRail"), "postToBeam"));
    Deck bare = deck_railing(plan(), rail, &app.faces);
    CHECK(bare.counts[DK_COLUMN] == 0 && bare.counts[DK_LINTEL] == 1);
    free_deck(&bare);
    command(UNDO);
    tag = at(get(plan(), "roomTags"), 0);
    select_one(porch_stair_wall());
    expect_inspector(L"Porch Edges and Stairs", porch_other_end);
    command(cmd);
    porch_components(tag, 223.5, 60, 2, 68, 200);
    expect_inspector(L"Porch Edges and Stairs", porch_remove_stairs);
    command(cmd);
    porch_components(tag, 0, 0, 0, 0, 0);
    expect_inspector(L"Porch Edges and Stairs", porch_restore_stairs);
    command(cmd);
    porch_components(tag, 30, 42, 2, 0, 300);
    CHECK(count(get(plan(), "walls")) == 6);
    command(UNDO);
    porch_components(at(get(plan(), "roomTags"), 0), 0, 0, 0, 0, 0);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static int specify_porch_shed(HWND h) {
    inspector_page(h, L"Ceiling");
    inspector_choose(h, 0, L"Vaulted (shed)");
    inspector_check(h, 4, false);
    inspector_change(h, 5, L"2");
    inspector_choose(h, 6, L"Horizontal");
    inspector_check(h, 8, false);
    return IDOK;
}
static int inspect_existing_shed(HWND h) {
    inspector_page(h, L"Shed preview");
    inspector_check(h, 0, true);
    return IDOK;
}
static int cancel_shed(HWND h) {
    inspector_page(h, L"Shed ceiling");
    CHECK(!IsWindowEnabled(GetDlgItem(h, IDOK)));
    CHECK(!IsDlgButtonChecked(h, 306) && !IsDlgButtonChecked(h, 307));
    check_combo_value(h, 0, L"Choose before applying");
    render_diagram(h);
    inspector_page(h, L"Preview");
    inspector_choose(h, 0, L"Section only");
    inspector_choose(h, 2, L"Center");
    render_diagram(h);
    inspector_choose(h, 0, L"3D only");
    inspector_choose(h, 1, L"Left");
    render_diagram(h);
    inspector_page(h, L"Roof planes");
    check_control_text(h, 300, L"Keep existing roof");
    wchar_t value[128];
    CHECK(GetDlgItemTextW(h, 301, value, COUNT(value)) && wcsstr(value, L"overlap"));
    return IDCANCEL;
}
static int leave_porch_roof(HWND h) {
    inspector_page(h, L"Shed ceiling");
    inspector_choose(h, 0, L"Leave roof unchanged");
    CHECK(!IsWindowEnabled(GetDlgItem(h, IDOK)));
    inspector_check(h, 8, true);
    CHECK(IsWindowEnabled(GetDlgItem(h, IDOK)));
    inspector_choose(h, 1, L"Top of plan");
    CHECK(!IsDlgButtonChecked(h, 308) && !IsWindowEnabled(GetDlgItem(h, IDOK)));
    inspector_change(h, 3, L"98 in");
    inspector_change(h, 4, L"2");
    inspector_check(h, 8, true);
    render_diagram(h);
    CHECK(IsWindowEnabled(GetDlgItem(h, IDOK)));
    return IDOK;
}
static int follow_porch_roof(HWND h) {
    inspector_page(h, L"Shed ceiling");
    inspector_choose(h, 0, L"Leave roof unchanged");
    inspector_check(h, 6, true);
    inspector_check(h, 8, true);
    CHECK(IsWindowEnabled(GetDlgItem(h, IDOK)));
    return IDOK;
}
static int fit_porch_roof(HWND h) {
    inspector_page(h, L"Shed ceiling");
    inspector_choose(h, 0, L"Update roof to fit");
    inspector_choose(h, 1, L"Right of plan");
    inspector_choose(h, 2, L"High edge height");
    CHECK(!IsWindowEnabled(GetDlgItem(h, 304)) && IsWindowEnabled(GetDlgItem(h, 305)));
    inspector_change(h, 3, L"100 in");
    inspector_change(h, 5, L"90 in");
    CHECK(!IsWindowEnabled(GetDlgItem(h, IDOK)));
    inspector_change(h, 5, L"124 in");
    render_diagram(h);
    inspector_page(h, L"Roof planes");
    check_control_text(h, 300, L"Add one shed plane");
    wchar_t value[128];
    CHECK(GetDlgItemTextW(h, 301, value, COUNT(value)) && wcsstr(value, L"Trim"));
    CHECK(IsWindowEnabled(GetDlgItem(h, IDOK)));
    return IDOK;
}
static int refit_porch_roof(HWND h) {
    inspector_page(h, L"Shed ceiling");
    check_combo_value(h, 1, L"Right of plan");
    inspector_choose(h, 0, L"Update roof to fit");
    inspector_choose(h, 1, L"Bottom of plan");
    inspector_change(h, 4, L"3");
    inspector_page(h, L"Roof planes");
    check_control_text(h, 300, L"Refit existing shed plane");
    CHECK(IsWindowEnabled(GetDlgItem(h, IDOK)));
    return IDOK;
}
static int locked_porch_roof(HWND h) {
    inspector_page(h, L"Shed ceiling");
    inspector_choose(h, 0, L"Update roof to fit");
    CHECK(!IsWindowEnabled(GetDlgItem(h, IDOK)));
    wchar_t reason[256];
    CHECK(GetDlgItemTextW(h, 13, reason, COUNT(reason)) && wcsstr(reason, L"locked"));
    return IDCANCEL;
}
static void porch_shed_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    Json *p = plan(), *pts = node(ARRAY);
    const V box[] = {{0, 0}, {300, 0}, {300, 144}, {0, 144}};
    for (int i = 0; i < 4; i++)
        push(pts, point(box[i]));
    setnum(settings(p), "grade", -28);
    setbool(settings(p), "autoRoof", false);
    setbool(settings(p), "roofPitchDegrees", false);
    Json *tag = add_deck_room(p, floor_data(), "porch", pts, NULL);
    drop(pts);
    CHECK(tag);
    Json *old = slope_sample(-60, 90, 95);
    changed(true);
    select_one(tag);
    uint64_t start = json_stamp(0, p), roof = json_stamp(0, get(p, "roofPlanes")),
             walls = json_stamp(0, get(p, "walls"));
    int before = app.doc.current;
    expect_inspector(L"Room Specification", specify_porch_shed);
    expect_inspector(L"Porch Ceiling and Roof Fit", cancel_shed);
    command(SPEC);
    CHECK(!dialog_test && app.doc.current == before && json_stamp(0, p) == start);
    set_layer_locked("roof", true);
    expect_inspector(L"Room Specification", specify_porch_shed);
    expect_inspector(L"Porch Ceiling and Roof Fit", locked_porch_roof);
    command(SPEC);
    CHECK(!dialog_test && json_stamp(0, get(p, "roofPlanes")) == roof);
    set_layer_locked("roof", false);
    before = app.doc.current;
    expect_inspector(L"Room Specification", specify_porch_shed);
    expect_inspector(L"Porch Ceiling and Roof Fit", leave_porch_roof);
    command(SPEC);
    CHECK(!dialog_test && app.doc.current == before + 1 && json_stamp(0, get(p, "roofPlanes")) == roof);
    CHECK(json_stamp(0, get(p, "walls")) == walls);
    Json *spec = get(tag, "ceiling");
    CHECK(is(spec, "type", "vaulted") && is(spec, "lowEdge", "top") && num(spec, "height") == 98);
    CHECK(!flag(spec, "adjustWalls") && !flag(spec, "followRoof") && num(spec, "pitch") == 2);
    const V test = {100, 12}, open = {250, 114};
    double fixed = ceiling_at(app.lib, p, floor_data(), &app.faces, test, NULL);
    double elsewhere = ceiling_at(app.lib, p, floor_data(), &app.faces, open, NULL);
    CHECK(fabs(elsewhere - fixed - 17) < .001 && fixed > 98);
    expect_inspector(L"Room Specification", inspect_existing_shed);
    expect_inspector(L"Porch Ceiling and Roof Fit", follow_porch_roof);
    command(SPEC);
    CHECK(!dialog_test && app.doc.current == before + 2 && json_stamp(0, get(p, "roofPlanes")) == roof);
    CHECK(flag(get(tag, "ceiling"), "followRoof"));
    double followed = ceiling_at(app.lib, p, floor_data(), &app.faces, test, NULL);
    CHECK(fabs(followed - (roof_z(old, test) - num(old, "thickness") - .625)) < .001 && followed < fixed);
    CHECK(fabs(ceiling_at(app.lib, p, floor_data(), &app.faces, open, NULL) - elsewhere) < .001);
    command(UNDO);
    tag = at(get(plan(), "roomTags"), 0);
    select_one(tag);
    expect_inspector(L"Room Specification", inspect_existing_shed);
    expect_inspector(L"Porch Ceiling and Roof Fit", fit_porch_roof);
    command(SPEC);
    p = plan();
    CHECK(!dialog_test && app.doc.current == before + 2 && count(get(p, "roofPlanes")) == 2);
    CHECK(json_stamp(0, get(p, "walls")) == walls && !flag(settings(p), "autoRoof"));
    spec = get(tag, "ceiling");
    CHECK(is(spec, "lowEdge", "right") && num(spec, "height") == 100 && !flag(spec, "followRoof"));
    Json *shed = at(get(p, "roofPlanes"), 1);
    CHECK(is(shed, "porchRoom", id(tag)) && !flag(shed, "auto") && !get(tag, "_reviewShed"));
    CHECK(fabs(num(spec, "pitch") * 296.5 / 12 - 24) < .01);
    CHECK(pt(shed, "up").x == -1 && !in_outline(get(at(get(p, "roofPlanes"), 0), "outline"), test));
    for (int i = 0; i < 2; i++) {
        V q = i ? test : open;
        double z = ceiling_at(app.lib, p, floor_data(), &app.faces, q, NULL);
        CHECK(in_outline(get(shed, "outline"), q) && fabs(roof_z(shed, q) - num(shed, "thickness") - z - .625) < .001);
    }
    expect_inspector(L"Room Specification", inspect_existing_shed);
    expect_inspector(L"Porch Ceiling and Roof Fit", refit_porch_roof);
    command(SPEC);
    CHECK(!dialog_test && app.doc.current == before + 3 && count(get(p, "roofPlanes")) == 2);
    CHECK(shed == at(get(p, "roofPlanes"), 1) && pt(shed, "up").y == -1 && num(shed, "pitch") == 3);
    command(UNDO);
    command(UNDO);
    CHECK(json_stamp(0, get(plan(), "roofPlanes")) == roof);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static int add_shed_roof(HWND h) {
    inspector_page(h, L"Shed ceiling");
    inspector_choose(h, 0, L"Update roof to fit");
    inspector_page(h, L"Preview");
    check_control_text(h, 306, L"Turns off for manual roof");
    CHECK(IsWindowEnabled(GetDlgItem(h, IDOK)));
    render_diagram(h);
    return IDOK;
}
static int protect_manual_porch_plane(HWND h) {
    inspector_page(h, L"Shed ceiling");
    inspector_choose(h, 0, L"Update roof to fit");
    CHECK(!IsWindowEnabled(GetDlgItem(h, IDOK)));
    wchar_t reason[256];
    CHECK(GetDlgItemTextW(h, 13, reason, COUNT(reason)) && wcsstr(reason, L"manual plane"));
    return IDCANCEL;
}
static void porch_separate_roof_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    room_box(500, 0, 850, 250);
    Json *p = plan(), *pts = node(ARRAY);
    V box[] = {{0, 0}, {300, 0}, {300, 144}, {0, 144}};
    for (int i = 0; i < 4; i++)
        push(pts, point(box[i]));
    setnum(settings(p), "grade", -28);
    setbool(settings(p), "autoRoof", true);
    setbool(settings(p), "roofPitchDegrees", false);
    Json *tag = add_deck_room(p, floor_data(), "porch", pts, NULL);
    drop(pts);
    CHECK(tag);
    changed(true);
    select_one(tag);
    int step = app.doc.current, n = count(get(p, "roofPlanes"));
    CHECK(n == 8);
    uint64_t house[4];
    for (int i = 0; i < 4; i++)
        house[i] = json_stamp(0, at(get(p, "roofPlanes"), i));
    uint64_t roofs = json_stamp(0, get(p, "roofPlanes"));
    char *original = encode(get(p, "roofPlanes"));
    expect_inspector(L"Room Specification", specify_porch_shed);
    expect_inspector(L"Porch Ceiling and Roof Fit", leave_porch_roof);
    command(SPEC);
    CHECK(!dialog_test && app.doc.current == step + 1 && flag(settings(p), "autoRoof"));
    CHECK(json_stamp(0, get(p, "roofPlanes")) == roofs);
    expect_inspector(L"Room Specification", inspect_existing_shed);
    expect_inspector(L"Porch Ceiling and Roof Fit", add_shed_roof);
    command(SPEC);
    CHECK(!dialog_test && app.doc.current == step + 2 && !flag(settings(p), "autoRoof"));
    CHECK(count(get(p, "roofPlanes")) == n - 4 + 1);
    for (int i = 0; i < 4; i++)
        CHECK(house[i] == json_stamp(0, at(get(p, "roofPlanes"), i)));
    command(UNDO);
    p = plan();
    char *restored = encode(get(p, "roofPlanes"));
    CHECK(flag(settings(p), "autoRoof") && count(get(p, "roofPlanes")) == n);
    CHECK(original && restored && !strcmp(original, restored));
    free(original);
    free(restored);
    // An equally sized manual plane must not silently disappear.
    setbool(settings(p), "autoRoof", false);
    setbool(at(get(p, "roofPlanes"), 4), "auto", false);
    changed(true);
    select_one(at(get(p, "roomTags"), 0));
    step = app.doc.current;
    roofs = json_stamp(0, get(p, "roofPlanes"));
    expect_inspector(L"Room Specification", inspect_existing_shed);
    expect_inspector(L"Porch Ceiling and Roof Fit", protect_manual_porch_plane);
    command(SPEC);
    CHECK(!dialog_test && app.doc.current == step && json_stamp(0, get(p, "roofPlanes")) == roofs);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static int accept_porch_move(HWND h) {
    inspector_page(h, L"Edge 1");
    CHECK(IsDlgButtonChecked(h, 300) && IsWindowEnabled(GetDlgItem(h, IDOK)));
    render_diagram(h);
    return IDOK;
}
static int cancel_porch_move(HWND h) {
    accept_porch_move(h);
    return IDCANCEL;
}
static void porch_drag_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    Json *p = plan(), *pts = node(ARRAY);
    const V box[] = {{0, 0}, {300, 0}, {300, 144}, {0, 144}};
    for (int i = 0; i < 4; i++)
        setxy(push(pts, node(OBJECT)), box[i]);
    setnum(settings(p), "grade", -28);
    setbool(settings(p), "autoRoof", false);
    Json *tag = add_deck_room(p, floor_data(), "porch", pts, NULL);
    drop(pts);
    CHECK(tag);
    changed(true);
    Json *stairs = porch_stair_wall();
    CHECK(stairs);
    app.zoom = 2;
    app.center = v(150, -20);
    V pad = v(150, -52.75), t = screen(v(150, -17)), grip = screen(pad);
    CHECK(pick(pad) == stairs && pick(v(150, -17)) == stairs);
    // The study has a long dimension crossing the landing. Keep both
    // objects selectable when they have the same hit score.
    Json *dim = create(p, "dimensions", level_id());
    setpt(dim, "a", v(0, 0));
    setpt(dim, "b", v(300, 0));
    setstr(dim, "kind", "horizontal");
    setnum(dim, "offset", -52.75);
    changed(true);
    CHECK(pick(pad) == stairs && pick_next(pad, stairs) == dim);
    canvas_click((int)t.x, (int)t.y, 0);
    CHECK(app.sel == stairs);
    PlanGrips g = plan_grips();
    CHECK(g.n == 1 && g.code[0] == GRIP_MOVE && dist(g.center, pad) < .01);
    int before = app.doc.current;
    int x = (int)grip.x, y = (int)grip.y;
    expect_inspector(L"Porch Edges and Stairs", cancel_porch_move);
    drag(app.canvas, x, y, x + 40, y + 25);
    CHECK(app.doc.current == before && fabs(pt(stairs, "a").x - 117.75) < .01);
    expect_inspector(L"Porch Edges and Stairs", accept_porch_move);
    drag(app.canvas, x, y, x + 40, y + 25);
    CHECK(app.doc.current == before + 1 && fabs(pt(stairs, "a").x - 137.75) < .01);
    CHECK(pick(v(170, -52.75)) == stairs && pick(v(170, -17)) == stairs);
    command(FIT_MODEL);
    CHECK(app.view == ORBIT_VIEW);
    command(SELECT_TOOL);
    app.yaw = PI;
    app.pitch = .72;
    app.distance = 225;
    app.camera_moved = true;
    app.target = v(170, -17);
    app.eye = -14.5;
    x = app.width / 2;
    y = app.height / 2;
    CHECK(model_selection(x, y, false) && app.sel == stairs);
    select_one(NULL);
    app.target = v(170, -52.75);
    app.eye = -27.5;
    CHECK(model_selection(x, y, false) && app.sel == stairs);
    RedrawWindow(app.gl, NULL, NULL, RDW_INVALIDATE | RDW_UPDATENOW);
    expect_inspector(L"Porch Edges and Stairs", accept_porch_move);
    drag(app.gl, x, y, x + 45, y + 10);
    CHECK(!dialog_test && app.doc.current == before + 2 && fabs(app.yaw - PI) < .001);
    double start = pt(stairs, "a").x;
    CHECK(fabs(start - 137.75) > 1 && fabs(length(vec(stairs)) - 64.5) < .01);
    Deck d = deck_layout(p, tag, &app.faces, 0);
    CHECK(d.counts[DK_PAD] == 1);
    for (int i = 0; i < d.used; i++) {
        DeckPart *part = &d.parts[i];
        if (part->type == DK_PAD || part->type == DK_STEP || part->type == DK_STEP_BLOCK)
            CHECK(fabs((part->q[0].x + part->q[2].x) * .5 - start - 32.25) < .01);
    }
    free_deck(&d);
    command(EXIT_CAMERA);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static int change_railing(HWND h) {
    inspector_page(h, L"General");
    inspector_change(h, 0, L"42 in");
    inspector_change(h, 1, L"5 in");
    inspector_choose(h, 2, L"Cable");
    inspector_change(h, 3, L"60 in");
    inspector_change(h, 6, L"Landing guard");
    inspector_page(h, L"Posts and Rails");
    inspector_change(h, 3, L"3 in");
    inspector_page(h, L"Materials");
    check_combo_value(h, 0, L"Use default material");
    inspector_choose(h, 0, L"Red Oak");
    inspector_choose(h, 1, L"Matte Black");
    inspector_choose(h, 2, L"Blue");
    return IDOK;
}
static int clear_railing_paint(HWND h) {
    inspector_page(h, L"Materials");
    check_combo_value(h, 1, L"Matte Black");
    inspector_check(h, 4, true);
    return IDOK;
}
static int change_stair_paint(HWND h) {
    inspector_page(h, L"Materials");
    inspector_choose(h, 0, L"Red Oak Plank");
    inspector_choose(h, 1, L"Blue");
    inspector_choose(h, 2, L"Red");
    inspector_choose(h, 3, L"Gray Carpet");
    inspector_choose(h, 4, L"Matte Black");
    inspector_choose(h, 6, L"Cedar Decking");
    return IDOK;
}
static int change_deck_guard(HWND h) {
    inspector_page(h, L"Edge");
    inspector_choose(h, 1, L"Metal balusters");
    inspector_check(h, 5, true);
    inspector_page(h, L"Materials");
    inspector_choose(h, 0, L"Red");
    inspector_choose(h, 1, L"Blue");
    inspector_choose(h, 2, L"Cedar Decking");
    return IDOK;
}
static void rail_finish_commands(void) {
    command(NEW_PLAN);
    Json *p = plan(), *l = floor_data();
    Json *r = draw_railing(p, l, v(0, 0), v(196, 0), false);
    Json *s = new_stair(p, l, 0, v(0, 220), v(0, 60), false);
    Json *d = draw_railing(p, l, v(240, 120), v(440, 120), true);
    CHECK(r && s && d);
    changed(true);
    select_one(r);
    int before = app.doc.current;
    expect_inspector(L"Railing Specification", change_railing);
    command(SPEC);
    CHECK(app.doc.current == before + 1 && is(r, "railStyle", "cable") && num(r, "height") == 42);
    CHECK(num(r, "newelSpacing") == 60 && rail_post_width(r) == 5 && num(r, "handrailWidth") == 3);
    CHECK(is(r, "label", "Landing guard") && !get(r, "_finish") && !get(r, "_clear"));
    CHECK(SAME(surface_override(p, r, "rail"), "wood-oak") &&
          SAME(surface_override(p, r, "baluster"), "metal-black"));
    CHECK(SAME(surface_override(p, r, "newel"), "paint-blue"));
    RailList rails = {0};
    railing_runs(p, r, &rails);
    CHECK(rails.n == 1 && rails.runs[0].posts == 3 && !rails.runs[0].pickets);
    free(rails.runs);
    panel(P_PROPERTIES);
    choose_property("prop:_finish.rail", L"Red");
    panel_close(P_PROPERTIES);
    p = plan();
    l = floor_data();
    r = app.sel;
    d = at(get(p, "walls"), 1);
    s = at(get(p, "stairs"), 0);
    CHECK(is(r, "kind", "railing") && is(d, "kind", "deck-railing") && s);
    CHECK(SAME(surface_override(p, r, "rail"), "paint-red"));
    expect_inspector(L"Railing Specification", clear_railing_paint);
    command(SPEC);
    CHECK(!*surface_override(p, r, "rail") && !*surface_override(p, r, "baluster") &&
          !*surface_override(p, r, "newel"));
    CHECK(!get(r, "_finish") && !get(r, "_clear"));
    select_one(s);
    expect_inspector(L"Stair Specification", change_stair_paint);
    command(SPEC);
    CHECK(!get(s, "_finish") && SAME(surface_override(p, s, "tread"), "floor-oak") &&
          SAME(surface_override(p, s, "riser"), "paint-blue") &&
          SAME(surface_override(p, s, "stringer"), "paint-red"));
    CHECK(SAME(surface_override(p, s, "rail"), "metal-black") &&
          SAME(surface_override(p, s, "runner"), "carpet-gray") &&
          SAME(surface_override(p, s, "newel"), "decking-cedar"));
    select_one(d);
    expect_inspector(L"Deck Railing", change_deck_guard);
    command(SPEC);
    CHECK(is(get(d, "deckRail"), "style", "metal") && flag(get(d, "deckRail"), "postToBeam") &&
          SAME(surface_override(p, d, "posts"), "decking-cedar"));
    PaintHit hit;
    CHECK(paint_target(p, l, &app.faces, v(310, 120), d, &hit) && SAME(hit.slot, "railing") &&
          SAME(id(shown_material(p, hit)), "paint-red"));
    CHECK(!get(d, "_finish") && !get(d, "_clear"));
    command(UNDO);
    d = at(get(plan(), "walls"), 1);
    CHECK(d && !*surface_override(plan(), d, "railing"));
    command(REDO);
    d = at(get(plan(), "walls"), 1);
    CHECK(d && SAME(surface_override(plan(), d, "railing"), "paint-red"));
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static int change_fillet(HWND h) {
    inspector_page(h, L"Corner");
    check_dimension(h, 0, 12);
    check_dimension(h, 1, 6);
    inspector_change(h, 0, L"15 1/2 in");
    inspector_change(h, 1, L"4 in");
    return IDOK;
}
static int change_opening_type(HWND h) {
    inspector_page(h, L"General");
    inspector_change(h, 1, L"92 in");
    inspector_change(h, 2, L"60 in");
    inspector_change(h, 3, L"21 in");
    return IDOK;
}
static Json *test_cad_segment(V a, V b) {
    Json *pts = node(ARRAY);
    setxy(push(pts, node(OBJECT)), a);
    setxy(push(pts, node(OBJECT)), b);
    Json *shape = cad_create(plan(), level_id(), "line", pts, false);
    drop(pts);
    return shape;
}
static void editing_options_commands(void) {
    command(NEW_PLAN);
    Json *p = plan(), *sets = get(p, "layerSets");
    int start = count(sets);
    expect_choice(L"Saved Plan Views", L"Electrical Plan");
    command(LAYER_PRESETS);
    CHECK(is(p, "activeLayerSet", "electrical-plan"));
    Json *active = find_id(sets, "electrical-plan");
    CHECK(active && count(get(active, "overrides")));
    expect_choice(L"Saved Plan Views", L"Copy the active");
    expect_inspector(L"Saved Plan View", name_set);
    command(LAYER_PRESETS);
    Json *added = at(sets, start);
    CHECK(added && is(p, "activeLayerSet", id(added)) && is(added, "name", "Permit set"));
    CHECK(count(get(added, "overrides")) == count(get(active, "overrides")));
    app.center = v(174, 213);
    expect_choice(L"Saved Plan Views", L"Save floor, pan and zoom");
    command(LAYER_PRESETS);
    CHECK(is(get(added, "planPosition"), "levelId", level_id()));
    expect_choice(L"Saved Plan Views", L"Electrical Plan");
    command(LAYER_PRESETS);
    app.center = v(63, 89);
    expect_choice(L"Saved Plan Views", L"Permit set");
    command(LAYER_PRESETS);
    CHECK(dist(app.center, v(174, 213)) < .001);
    expect_choice(L"Saved Plan Views", L"Detach floor, pan and zoom");
    command(LAYER_PRESETS);
    CHECK(!get(added, "planPosition"));
    expect_choice(L"Saved Plan Views", L"Reset visibility");
    command(LAYER_PRESETS);
    CHECK(!count(get(added, "overrides")) && count(get(active, "overrides")));
    expect_choice(L"Saved Plan Views", L"Delete the active");
    expect_prompt(L"Delete View", L"Permit set", IDYES);
    command(LAYER_PRESETS);
    CHECK(count(sets) == start && is(p, "activeLayerSet", id(at(sets, 0))));

    int before = app.doc.current;
    expect_choice(L"Door and Window Defaults", NULL);
    command(OPENING_DEFAULTS);
    CHECK(app.doc.current == before);
    expect_choice(L"Door and Window Defaults", L"Bow Window");
    expect_inspector(L"Bow Window Defaults", change_opening_type);
    command(OPENING_DEFAULTS);
    Json *bow = property(settings(p), "openingDefaults.bow");
    CHECK(bow && is(bow, "style", "window-bow") && num(bow, "width") == 92 && num(bow, "height") == 60 &&
          num(bow, "sill") == 21);
    CHECK(!get(bow, "kind") && !get(bow, "location"));
    Json *first = test_cad_segment(v(0, 0), v(80, 0));
    CHECK(first && test_cad_segment(v(100, 20), v(100, 120)));
    changed(true);
    select_one(first);
    app.have_click = false;
    expect_inspector(L"Fillet and Chamfer", change_fillet);
    command(CAD_SET_RADIUS);
    Json *cfg = get(settings(p), "cadDefaults");
    CHECK(num(cfg, "filletRadius") == 15.5 && num(cfg, "chamfer") == 4);
    command(CAD_FILLET);
    CHECK(app.variant == CAD_FILLET && cad_edit_click(v(100, 90)));
    CHECK(selection_count() == 3 && is(selected_at(1), "kind", "arc"));
    CHECK(fabs(cad_length(selected_at(1)) - 15.5 * PI / 2) < .001);
    command(UNDO);
    Json *shapes = get(plan(), "cadShapes");
    CHECK(count(shapes) == 2);
    select_one(at(shapes, 0));
    command(CAD_CHAMFER);
    CHECK(app.variant == CAD_CHAMFER && cad_edit_click(v(100, 90)));
    CHECK(selection_count() == 1 && count(shapes) == 1);
    CHECK(num(at(get(app.sel, "pts"), 1), "x") == 96 && num(at(get(app.sel, "pts"), 2), "y") == 4);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static int release_wiring(HWND h) {
    inspector_page(h, L"Connection");
    check_control_text(h, 304, L"2");
    inspector_check(h, 5, true);
    inspector_check(h, 6, true);
    return IDOK;
}
static void wiring_delete_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    CHECK(!wiring_available());
    command(EL_DELETE);
    Json *p = plan(), *l = floor_data(), *upper = new_floor(p, 1, NULL, NULL),
         *catalog = get(app.lib.data, "items");
    Json *items = get(p, "objects"), *wires = get(p, "wires");
    Json *sw = get(catalog, "el-switch"), *light = get(catalog, "el-light-flush");
    Json *a = new_item(p, l, sw, v(30, 35), 0), *b = new_item(p, l, light, v(100, 90), 0),
         *c = new_item(p, l, light, v(180, 90), 0), *d = new_item(p, l, sw, v(290, 40), 0);
    Json *e = new_item(p, upper, sw, v(10, 30), 0), *f = new_item(p, upper, light, v(100, 100), 0);
    CHECK(upper && a && b && c && d && e && f);
    Json *locked = connect_wire(p, a, b), *high = connect_wire(p, e, f), *first = connect_wire(p, a, c),
         *last = connect_wire(p, d, c);
    CHECK(locked && high && first && last);
    set_object_layer(p, locked, "walls");
    setbool(ensure(p, "layerLocks", OBJECT), "walls", true);
    changed(true);
    CHECK(count(wires) == 4 && item_locked(locked) && wiring_available());
    int step = app.doc.current;
    select_one(a);
    expect_inspector(L"Electrical Specification", release_wiring);
    command(SPEC);
    CHECK(app.doc.current == step + 1 && app.tool == WIRE && app.wire == a && app.wire_first == a);
    CHECK(count(wires) == 3 && at(wires, 0) == locked && at(wires, 1) == high && at(wires, 2) == last);
    command(SELECT_TOOL);
    select_one(last);
    expect_prompt(L"Delete Wiring", L"Delete 1 electrical connection on", IDNO);
    command(EL_DELETE);
    CHECK(count(wires) == 3 && app.sel == last);
    expect_prompt(L"Delete Wiring", L"Connections on locked layers", IDYES);
    command(EL_DELETE);

    CHECK(app.doc.current == step + 2 && !app.sel && count(wires) == 2 && count(items) == 6);
    CHECK(!wiring_available() && at(wires, 0) == locked && at(wires, 1) == high);
    command(EL_DELETE);
    CHECK(app.doc.current == step + 2 && count(wires) == 2);
    unset(get(p, "layerLocks"), "walls");
    changed(true);
    CHECK(wiring_available());
    expect_prompt(L"Delete Wiring", L"Delete 1 electrical connection on", IDYES);
    command(EL_DELETE);
    CHECK(!count(get(p, "objectLayers")) && count(wires) == 1 && at(wires, 0) == high);
    change_floor(1);
    CHECK(wiring_available());
    select_one(high);
    expect_prompt(L"Delete Wiring", L"Delete 1 electrical connection on", IDYES);
    command(EL_DELETE);
    CHECK(!selection_count() && !count(wires) && count(items) == 6 && !wiring_available());
    command(UNDO);
    CHECK(count(get(plan(), "wires")) == 1 && count(get(plan(), "objects")) == 6);
    command(REDO);
    CHECK(!count(get(plan(), "wires")));
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static void sheet_zoom_status(HWND sheets, const wchar_t *value) {
    wchar_t t[1200];
    paint_control(sheets, 25);
    CHECK(GetDlgItemTextW(sheets, 26, t, COUNT(t)) > 0 && wcsstr(t, value));
}
static void sheet_zoom_commands(void) {
    command(NEW_PLAN);
    command(SHEETS);
    HWND h = workspace_find(SHEETS);
    CHECK(h && workspace_active() == h);
    HWND canvas = GetDlgItem(h, 25);
    RECT r = paint_control(h, 25);
    int x = r.right / 2, y = r.bottom / 2;
    CHECK(x > 160 && y > 100);
    CHECK(IsDlgButtonChecked(h, 38) == BST_CHECKED);
    SendDlgItemMessageW(h, 38, BM_CLICK, 0, 0);
    CHECK(IsDlgButtonChecked(h, 38) == BST_UNCHECKED);
    sheet_zoom_status(h, L"100%");
    key_event(canvas, 'W', false, false, false);
    drag(canvas, x - 80, y - 28, x + 40, y - 28);
    CHECK(count(page_items(0)) == 1);
    V anchor = xy(drawing(0));
    double width = num(drawing(0), "w");
    POINT q = {x - 80, y - 28};
    CHECK(ClientToScreen(canvas, &q));
    SendMessageW(canvas, WM_MOUSEWHEEL, MAKEWPARAM(0, WHEEL_DELTA), MAKELPARAM(q.x, q.y));
    key_event(canvas, 'W', false, false, false);
    drag(canvas, x - 80, y - 28, x + 64, y - 28);
    CHECK(count(page_items(0)) == 2 && dist(anchor, xy(drawing(1))) * 120 / width < 1.5);
    CHECK(fabs(num(drawing(1), "w") / width - 1) < .01);
    sheet_zoom_status(h, L"120%");
    command(LY_ZOOM_OUT);
    sheet_zoom_status(h, L"96%");
    command(LY_ZOOM_IN);
    sheet_zoom_status(h, L"120%");
    key_event(canvas, VK_OEM_PLUS, false, false, false);
    sheet_zoom_status(h, L"150%");
    key_event(canvas, VK_OEM_MINUS, false, false, false);
    sheet_zoom_status(h, L"120%");
    key_event(canvas, VK_HOME, false, false, false);
    sheet_zoom_status(h, L"100%");
    SendMessageW(canvas, WM_MBUTTONDOWN, MK_MBUTTON, MAKELPARAM(x, y));
    SendMessageW(canvas, WM_MOUSEMOVE, MK_MBUTTON, MAKELPARAM(x + 30, y + 20));
    SendMessageW(canvas, WM_MBUTTONUP, 0, MAKELPARAM(x + 30, y + 20));
    key_event(canvas, 'W', false, false, false);
    drag(canvas, x - 50, y - 8, x + 70, y - 8);
    CHECK(count(page_items(0)) == 3 && dist(anchor, xy(drawing(2))) < .01);
    dialog_press(h, 44);
    sheet_zoom_status(h, L"100%");
    combo_select(h, 35, LY_LINE - LY_TEXT + 1);
    held_key(VK_SHIFT, true);
    drag(canvas, x - 90, y, x - 32, y + 43);
    held_key(VK_SHIFT, false);
    CHECK(count(page_items(0)) == 4 && fabs(num(drawing(3), "w") - num(drawing(3), "h")) < .001);
    combo_select(h, 35, LY_CIRCLE - LY_TEXT + 1);
    held_key(VK_SHIFT, true);
    drag(canvas, x - 20, y, x + 49, y + 38);
    held_key(VK_SHIFT, false);
    CHECK(count(page_items(0)) == 5 && fabs(num(drawing(4), "w") - num(drawing(4), "h")) < .001);
    combo_select(h, 35, LY_RECT - LY_TEXT + 1);
    held_key(VK_SHIFT, true);
    drag(canvas, x - 80, y, x - 11, y + 38);
    held_key(VK_SHIFT, false);
    CHECK(count(page_items(0)) == 6 && num(drawing(5), "w") > 1.5 * num(drawing(5), "h"));
    key_event(canvas, 'W', true, false, false);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static int joist_positions(HWND h) {
    inspector_page(h, L"Member");
    check_combo_value(h, 0, L"Ceiling joist");
    inspector_choose(h, 1, L"2x10");
    check_dimension(h, 2, 1.5);
    check_dimension(h, 3, 9.25);
    inspector_change(h, 6, L"Garage opening");
    inspector_page(h, L"Position");
    check_combo_value(h, 7, L"Floor or ceiling");
    check_dimension(h, 6, 120);
    inspector_change(h, 6, L"168 in");
    check_dimension(h, 3, 192);
    inspector_change(h, 2, L"108 in");
    check_combo_value(h, 7, L"Fixed");
    inspector_change(h, 5, L"150 in");
    check_dimension(h, 2, 108);
    check_dimension(h, 5, 150);
    return IDOK;
}
static int leave_live_member(HWND h) {
    inspector_page(h, L"Member");
    CHECK(IsWindowEnabled(GetDlgItem(h, 300)));
    inspector_choose(h, 1, L"2x12");
    inspector_page(h, L"Position");
    inspector_change(h, 2, L"14 in");
    return IDCANCEL;
}
static int restore_automatic_member(HWND h) {
    inspector_page(h, L"Member");
    CHECK(IsDlgButtonChecked(h, 308) == BST_CHECKED);
    inspector_check(h, 8, false);
    return IDOK;
}
static int keep_automatic_member(HWND h) {
    inspector_page(h, L"Member");
    CHECK(IsDlgButtonChecked(h, 308) == BST_UNCHECKED);
    inspector_check(h, 8, true);
    return IDOK;
}
static int vertical_member(HWND h) {
    inspector_page(h, L"Position");
    check_dimension(h, 2, 6);
    inspector_change(h, 0, L"56 in");
    inspector_change(h, 1, L"38 in");
    inspector_change(h, 3, L"82 in");
    return IDOK;
}
static int stale_member_label(HWND h) {
    inspector_page(h, L"Member");
    setstr(app.sel, "label", "Changed during inspection");
    inspector_change(h, 6, L"Stale value");
    return IDOK;
}
static int replace_member_preview(HWND h) {
    inspector_page(h, L"Member");
    Json *other = pick_frame_member(v(32, 0), NULL);
    CHECK(other && other == app.preview_member && !app.sel);
    select_one(other);
    inspector_change(h, 6, L"Stale preview");
    return IDOK;
}
static int secondary_member_label(HWND h) {
    inspector_page(h, L"Member");
    inspector_change(h, 6, L"Second member");
    return IDOK;
}
static void member_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    room_box(0, 0, 240, 180);
    frame_overlay(true);
    Json *o = draw_member(plan(), floor_data(), FRAME_JOIST, v(24, 30), v(144, 30));
    CHECK(o && is(o, "follow", "platform"));
    select_one(o);
    changed(true);
    expect_inspector(L"Framing Member", joist_positions);
    command(SPEC);
    Timber m;
    CHECK(app.sel == o && read_timber(plan(), o, &m) && !get(o, "follow"));
    CHECK(SAME(m.label, "Garage opening") && SAME(m.size, "2x10"));
    CHECK(fabs(m.b.x - 192) < .01 && fabs(m.b.y - m.a.y - 42) < .01 && fabs(m.depth - 9.25) < .01);
    CHECK(fabs(m.axis.x + .24254) < .001 && fabs(m.axis.y - .97014) < .001);
    CHECK(fabs(m.a.y + m.depth * .5 / m.axis.y - 108) < .01);
    command(UNDO);
    CHECK(is(at(get(plan(), "framingMembers"), 0), "follow", "platform"));
    command(REDO);
    select_one(at(get(plan(), "framingMembers"), 0));
    panel(P_PROPERTIES);
    type_property("prop:_length", L"126 in");
    CHECK(read_timber(plan(), app.sel, &m) && fabs(m.b.x - 150) < .001);
    CHECK(fabs(m.axis.x + .31623) < .001 && fabs(m.axis.y - .94868) < .001);
    choose_property("prop:role", L"Roof beam");
    type_property("prop:plies", L"3");
    CHECK(read_timber(plan(), app.sel, &m) && SAME(m.role, "roof-beam") && m.plies == 3 && m.width == 4.5 &&
          m.axis.y == 1);
    choose_property("prop:size", L"2x12");
    CHECK(read_timber(plan(), app.sel, &m) && m.depth == 11.25 && m.width == 4.5);
    panel_close(P_PROPERTIES);
    Json *wall0 = at(get(plan(), "walls"), 0);
    o = pick_frame_member(v(16, 0), NULL);
    CHECK(o && o == app.preview_member);
    select_one(o);
    refresh();
    uint64_t stamp = json_stamp(0, plan());
    Json *fields = selection_fields();
    CHECK(get(fields, "role") && get(fields, "bottom") && get(fields, "_height") && !get(fields, "_length"));
    drop(fields);
    expect_inspector(L"Framing Member", leave_live_member);
    command(SPEC);
    CHECK(!flag(wall0, "retainFraming") && o == app.sel && stamp == json_stamp(0, plan()));
    panel(P_PROPERTIES);
    CHECK(!flag(wall0, "retainFraming") && count(get(plan(), "framingMembers")) == 1);
    type_property("prop:bottom", L"6 in");
    panel_close(P_PROPERTIES);
    CHECK(app.sel && app.sel != o && read_timber(plan(), app.sel, &m) && m.parent &&
          flag(m.parent, "retainFraming"));
    CHECK(fabs(fmin(m.a.y, m.b.y) - 6) < .001);
    expect_inspector(L"Framing Member", vertical_member);
    command(SPEC);
    CHECK(read_timber(plan(), app.sel, &m) && fabs(m.a.x - 56) < .001 && fabs(m.b.x - 56) < .001);
    CHECK(fabs(m.a.z - 38) < .001 && fabs(m.b.z - 38) < .001 && fabs(timber_length(&m) - 82) < .001 &&
          m.precut == 0);
    command(UNDO);
    command(UNDO);
    CHECK(count(get(plan(), "framingMembers")) == 1 && !flag(at(get(plan(), "walls"), 0), "retainFraming"));
    command(REDO);
    CHECK(count(get(plan(), "framingMembers")) > 10 && flag(at(get(plan(), "walls"), 0), "retainFraming"));
    o = at(get(plan(), "framingMembers"), 1);
    CHECK(get(o, "owner"));
    select_one(o);
    expect_inspector(L"Framing Member", restore_automatic_member);
    command(SPEC);
    CHECK(!app.sel && count(get(plan(), "framingMembers")) == 1 &&
          !flag(at(get(plan(), "walls"), 0), "retainFraming"));
    o = pick_frame_member(v(16, 0), NULL);
    CHECK(o && o == app.preview_member);
    select_one(o);
    expect_inspector(L"Framing Member", keep_automatic_member);
    command(SPEC);
    CHECK(app.sel && app.sel != o && flag(at(get(plan(), "walls"), 0), "retainFraming"));
    Json *release = node(OBJECT);
    setbool(release, "_retainAssembly", false);
    CHECK(apply_selection_fields(release));
    drop(release);
    CHECK(!app.sel && count(get(plan(), "framingMembers")) == 1 &&
          !flag(at(get(plan(), "walls"), 0), "retainFraming"));

    Json *manual = at(get(plan(), "framingMembers"), 0);
    select_one(manual);
    int step = app.doc.current;
    expect_inspector(L"Framing Member", stale_member_label);
    command(SPEC);
    CHECK(app.sel == manual && is(manual, "label", "Changed during inspection") && step == app.doc.current);
    changed(true);

    o = pick_frame_member(v(16, 0), NULL);
    CHECK(o && o == app.preview_member);
    select_one(o);
    stamp = json_stamp(0, plan());
    expect_inspector(L"Framing Member", replace_member_preview);
    command(SPEC);
    CHECK(stamp == json_stamp(0, plan()) && app.sel == app.preview_member);

    o = app.preview_member;
    manual = at(get(plan(), "framingMembers"), 0);
    stamp = json_stamp(0, manual);
    select_one(manual);
    CHECK(toggle_selection(o) && selection_count() == 2);
    expect_inspector(L"Framing Member", secondary_member_label);
    CHECK(frame_specification(o));
    CHECK(selection_count() == 2 && selected_at(0) == manual && json_stamp(0, manual) == stamp);
    CHECK(selected_at(1) != o && is(selected_at(1), "label", "Second member"));
    CHECK(read_timber(plan(), selected_at(1), &m) && m.parent && flag(m.parent, "retainFraming"));
    command(UNDO);
    CHECK(count(get(plan(), "framingMembers")) == 1 &&
          !flag(at(get(plan(), "walls"), 0), "retainFraming"));
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static int import_duplicate_template(HWND h) {
    dialog_press(h, 15);
    combo_select(h, 10, 3);
    CHECK(ListBox_GetCount(GetDlgItem(h, 11)) == 3);
    return IDCANCEL;
}
static int template_replacement(HWND h) {
    inspector_change(h, 0, L" été   HOUSE ");
    inspector_change(h, 1, L"Updated entry");
    inspector_check(h, 2, true);
    return IDOK;
}
static int extra_template(HWND h) {
    inspector_change(h, 0, L"Too many templates");
    return IDOK;
}
static int replace_library_during_template_save(HWND h) {
    inspector_change(h, 0, L"Outdated save");
    CHECK(template_insert(plan(), "Newer template", "Saved during the dialog", true));
    return IDOK;
}
static int change_drawing_during_template_save(HWND h) {
    inspector_change(h, 0, L"Previous drawing");
    app.doc.revision++;
    return IDOK;
}
static int stale_default_action(HWND h) {
    CHECK(ListBox_GetCount(GetDlgItem(h, 11)) >= 4);
    app.doc.revision++;
    return 4; // Reset plan to factory settings
}
static int open_default_actions(HWND h) {
    combo_select(h, 10, 1);
    dialog_pick(h, 11, 0);
    dialog_press(h, 22);
    CHECK(IsWindow(h));
    return IDCANCEL;
}
static HWND template_picker;
static int replace_open_template(HWND h) {
    CHECK(IsWindow(template_picker) && !GetWindowLongPtrW(template_picker, DWLP_USER));
    inspector_change(h, 0, L"Old edit");
    CHECK(template_insert(plan(), "Another entry", "", true));
    setstr(at(get(app.templates, "items"), 0), "description", "Changed in another dialog");
    paint_control(template_picker, 12);
    SendMessageW(template_picker, WM_COMMAND, IDOK, (LPARAM)GetDlgItem(template_picker, IDOK));
    CHECK(IsWindow(template_picker));
    return IDOK;
}
static int stale_template_selection(HWND h) {
    CHECK(!GetWindowLongPtrW(h, DWLP_USER));
    HWND list = GetDlgItem(h, 11);
    combo_select(h, 10, 3);
    CHECK(ListBox_GetCount(list) == 2);
    LRESULT old = SendMessageW(list, LB_GETITEMDATA, 0, 0);
    combo_select(h, 10, 0);
    combo_select(h, 10, 3);
    LRESULT fresh = SendMessageW(list, LB_GETITEMDATA, 0, 0);
    CHECK(old > 0 && fresh > 0 && old != fresh);
    CHECK(SendMessageW(list, LB_SETITEMDATA, 0, old) != LB_ERR);
    dialog_pick(h, 11, 0);
    CHECK(!IsWindowEnabled(GetDlgItem(h, IDOK)) && !IsWindowEnabled(GetDlgItem(h, 19)));
    CHECK(SendMessageW(list, LB_SETITEMDATA, 0, fresh) != LB_ERR);
    dialog_pick(h, 11, 0);
    CHECK(IsWindowEnabled(GetDlgItem(h, IDOK)) && IsWindowEnabled(GetDlgItem(h, 19)));
    template_picker = h;
    dialog_press(h, 17);
    template_picker = NULL;
    CHECK(IsWindow(h) && count(get(app.templates, "items")) == 3);
    CHECK(is(at(get(app.templates, "items"), 0), "name", "ÉTÉ House"));
    dialog_press(h, IDOK);
    CHECK(IsWindow(h) && ListBox_GetCount(list) == 3);
    wchar_t description[120];
    CHECK(GetDlgItemTextW(h, 14, description, COUNT(description)) &&
          !wcscmp(description, L"Changed in another dialog"));
    paint_control(h, 12);
    return IDCANCEL;
}
static void template_library_commands(const wchar_t *dir) {
    command(NEW_PLAN);
    Json *original = app.templates;
    app.templates = node(OBJECT);
    CHECK(template_insert(plan(), "ÉTÉ House", "Original", false));
    Json *item = at(get(app.templates, "items"), 0);
    CHECK(item && is(item, "id", "user:1"));
    expect_inspector(L"Save as Plan Template", template_replacement);
    expect_prompt(L"Save as Plan Template", L"Replace the existing template", IDNO);
    command(SAVE_TEMPLATE);
    CHECK(count(get(app.templates, "items")) == 1 && is(item, "description", "Original"));
    template_preferences_begin();
    CHECK(template_insert(plan(), "Before reentry", "", true));
    Json *drawing = plan();
    expect_step((DialogStep){219, L"New Plan From Template", NULL, stale_template_selection});
    expect_inspector(L"Edit Template", replace_open_template);
    command(USER_TEMPLATES);
    CHECK(plan() == drawing && count(get(app.templates, "items")) == 3);
    CHECK(template_preferences_end(false));
    CHECK(at(get(app.templates, "items"), 0) == item && is(item, "description", "Original"));
    template_preferences_begin();
    CHECK(template_insert(plan(), "Before reentry", "", true));
    expect_inspector(L"Save as Plan Template", replace_library_during_template_save);
    command(SAVE_TEMPLATE);
    CHECK(count(get(app.templates, "items")) == 3);
    CHECK(is(at(get(app.templates, "items"), 2), "name", "Newer template"));
    CHECK(template_preferences_end(false));
    CHECK(at(get(app.templates, "items"), 0) == item && count(get(app.templates, "items")) == 1);
    uint64_t revision = app.doc.revision;
    uint64_t settings_stamp = json_stamp(0, settings(plan()));
    expect_step((DialogStep){219, L"New Plan From Template", NULL, open_default_actions});
    expect_step((DialogStep){206, L"My Defaults (U.S.)", NULL, stale_default_action});
    command(USER_TEMPLATES);
    CHECK(app.doc.revision == revision + 1 && json_stamp(0, settings(plan())) == settings_stamp);
    app.doc.revision = revision;
    expect_inspector(L"Save as Plan Template", change_drawing_during_template_save);
    command(SAVE_TEMPLATE);
    CHECK(app.doc.revision == revision + 1 && count(get(app.templates, "items")) == 1);
    app.doc.revision = revision;
    check_ui_idle();
    char name[1024];
    for (int j = 0; j < 340; j++)
        memcpy(name + j * 3, "屋", 3);
    strcpy(name + 1020, "ú");
    CHECK(strlen(name) == 1022 && template_insert(plan(), name, "Long name", false));
    Json *file = template_file(at(get(app.templates, "items"), 1), false);
    wchar_t path[MAX_PATH];
    swprintf(path, COUNT(path), L"%ls\\long-template.house", dir);
    CHECK(save_bounded_json(path, file, LIMIT));
    drop(file);
    expect_step((DialogStep){219, L"New Plan From Template", NULL, import_duplicate_template});
    expect_file(false, L"house", path);
    command(USER_TEMPLATES);
    check_ui_idle();
    CHECK(DeleteFileW(path));
    const char *next = text(at(get(app.templates, "items"), 2), "name");
    CHECK(strlen(next) == 1021 && !strncmp(name, next, 1017) && SAME(next + 1017, " (2)"));
    CHECK(MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, next, -1, NULL, 0) > 0);
    template_preferences_begin();
    for (int i = 3; i < 32; i++) {
        char label[36];
        snprintf(label, sizeof label, "Template %d", i + 1);
        CHECK(template_insert(plan(), label, "", true));
    }
    CHECK(template_preferences_end(true));
    CHECK(count(get(app.templates, "items")) == 32);
    uint64_t stamp = json_stamp(0, app.templates);
    expect_inspector(L"Save as Plan Template", extra_template);
    expect_prompt(L"HomeCraft", L"32 custom templates", IDOK);
    command(SAVE_TEMPLATE);
    CHECK(json_stamp(0, app.templates) == stamp);
    Json *stored = read_plan(app.templates_path);
    CHECK(stored && count(get(stored, "items")) == 32 &&
          is(at(get(stored, "items"), 0), "description", "Original"));
    drop(stored);
    expect_inspector(L"Save as Plan Template", template_replacement);
    expect_prompt(L"Save as Plan Template", L"Replace the existing template", IDYES);
    command(SAVE_TEMPLATE);
    stored = read_plan(app.templates_path);
    item = at(get(stored, "items"), 0);
    CHECK(count(get(stored, "items")) == 32 && is(item, "name", "été HOUSE") && is(item, "id", "user:1") &&
          is(item, "description", "Updated entry"));
    drop(stored);
    CHECK(DeleteFileW(app.templates_path));
    drop(app.templates);
    app.templates = original;
    CHECK(!dirty(&app.doc));
    check_ui_idle();
}
static int adjust_course_while_choosing(HWND h) {
    CHECK(SendDlgItemMessageW(h, 11, LB_GETCOUNT, 0, 0) == 5);
    Json *courses = get(app.faces.room[0].tag, "moldingList");
    setnum(at(courses, 3), "vOffset", 41);
    return 5;
}
static int erase_path_while_choosing(HWND h) {
    CHECK(SendDlgItemMessageW(h, 11, LB_GETCOUNT, 0, 0) == 2);
    select_one(NULL);
    remove_at(get(plan(), "moldingPolylines"), 0);
    return 2;
}
static void replace_trim_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    app.zoom = 1;
    app.center = v(app.width * .5, app.height * .5);
    room_box(0, 0, 240, 180);
    Json *p = plan(), *tag = create(p, "roomTags", level_id());
    setpt(tag, "at", v(120, 90));
    Json *rows = put(tag, "moldingList", node(ARRAY));
    const char *profiles[] = {"base-ranch", "base-colonial", "crown-classic", "chair-rail"};
    for (int i = 0; i < 4; i++) {
        Json *r = node(OBJECT);
        setstr(r, "type", i < 2 ? "base" : i == 2 ? "crown" : "chair");
        setstr(r, "profile", profiles[i]);
        setnum(r, "height", 4 + i);
        setnum(r, "width", 1 + i);
        setnum(r, "vOffset", 12 * i);
        setnum(r, "hOffset", .5 + i);
        push(rows, r);
    }
    changed(true);
    CHECK(app.faces.n == 1 && app.faces.room[0].tag == tag);
    expect_step((DialogStep){225, L"Molding Profiles", NULL, shoe_tile});
    command(MOLD_REPLACE);
    CHECK(app.tool == SELECT_TOOL && app.variant == MOLD_REPLACE);
    int step = app.doc.current;
    set_layer_locked("rooms", true);
    canvas_click(72, 90, 0);
    CHECK(app.doc.current == step);
    set_layer_locked("rooms", false);
    canvas_click(72, 90, 0);
    rows = get(app.faces.room[0].tag, "moldingList");
    CHECK(app.doc.current == step + 1 && count(rows) == 4);
    for (int i = 0; i < 4; i++) {
        Json *row = at(rows, i);
        CHECK(is(row, "profile", i < 2 ? "base-shoe" : profiles[i]));
        CHECK(num(row, "height") == (i < 2 ? .75 : 4 + i) && num(row, "width") == (i < 2 ? 0 : 1 + i));
        CHECK(num(row, "vOffset") == 12 * i && num(row, "hOffset") == .5 + i);
    }
    canvas_click(72, 90, 0);
    CHECK(app.doc.current == step + 1);
    held_key(VK_SHIFT, true);
    expect_step((DialogStep){206, L"Replace Moldings", NULL, adjust_course_while_choosing});
    canvas_click(72, 90, MK_SHIFT);
    check_ui_idle();
    rows = get(app.faces.room[0].tag, "moldingList");
    CHECK(is(at(rows, 3), "profile", "chair-rail") && num(at(rows, 3), "vOffset") == 41);
    CHECK(app.doc.current == step + 1);
    setnum(at(rows, 3), "vOffset", 36);
    expect_choice(L"Replace Moldings", L"Chair Rail");
    canvas_click(72, 90, MK_SHIFT);
    held_key(VK_SHIFT, false);
    check_ui_idle();
    rows = get(app.faces.room[0].tag, "moldingList");
    Json *chair = at(rows, 3);
    CHECK(is(chair, "type", "chair") && is(chair, "profile", "base-shoe") && num(chair, "vOffset") == 36);
    CHECK(app.doc.current == step + 2);
    command(UNDO);
    CHECK(is(at(get(app.faces.room[0].tag, "moldingList"), 3), "profile", "chair-rail"));
    command(UNDO);
    CHECK(is(at(get(app.faces.room[0].tag, "moldingList"), 1), "profile", "base-colonial"));
    command(REDO);
    CHECK(is(at(get(app.faces.room[0].tag, "moldingList"), 1), "profile", "base-shoe"));
    command(SELECT_TOOL);
    expect_step((DialogStep){225, L"Molding Profiles", NULL, board_tile});
    command(MOLD_PATH);
    CHECK(molding_draw(v(20, 20), v(130, 140)));
    Json *path = at(get(plan(), "moldingPolylines"), 0);
    CHECK(path && pick_molding(v(68, 20)) == path);
    command(SELECT_TOOL);
    expect_step((DialogStep){225, L"Molding Profiles", NULL, chair_tile});
    command(MOLD_REPLACE);
    step = app.doc.current;
    set_layer_locked("moldings", true);
    canvas_click(68, 20, 0);
    CHECK(app.doc.current == step && is(at(get(path, "items"), 0), "profile", "board-1x4"));
    set_layer_locked("moldings", false);
    set_object_layer(plan(), path, "walls");
    set_layer_locked("walls", true);
    CHECK(item_locked(path));
    canvas_click(68, 20, 0);
    CHECK(app.doc.current == step);
    set_layer_locked("walls", false);
    canvas_click(68, 20, 0);
    CHECK(app.doc.current == step + 1 && is(at(get(path, "items"), 0), "profile", "chair-colonial"));
    CHECK(is(at(get(app.faces.room[0].tag, "moldingList"), 3), "profile", "chair-rail"));
    CHECK(!molding_hit((PaintHit){.owner = path, .level = floor_data(), .molding = 1}));
    CHECK(molding_hit((PaintHit){.room = 0, .level = floor_data(), .molding = 4}));
    CHECK(is(at(get(app.faces.room[0].tag, "moldingList"), 3), "profile", "chair-colonial"));
    CHECK(!molding_hit((PaintHit){.room = -1, .level = floor_data(), .molding = 1}));
    CHECK(!molding_hit((PaintHit){.owner = path, .molding = 0}));
    CHECK(!molding_hit((PaintHit){.owner = floor_data(), .level = floor_data(), .molding = 1}));
    CHECK(!molding_hit((PaintHit){.owner = path, .level = path, .molding = 1}));
    step = app.doc.current;
    held_key(VK_SHIFT, true);
    expect_step((DialogStep){206, L"Replace Moldings", NULL, erase_path_while_choosing});
    canvas_click(68, 20, MK_SHIFT);
    held_key(VK_SHIFT, false);
    check_ui_idle();
    CHECK(!count(get(plan(), "moldingPolylines")) && app.doc.current == step);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static void display_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    const struct {
        int command;
        const char *key;
        bool initial;
        bool *field;
    } toggles[] = {{GRID, "showGrid", true, &app.grid},
                   {CROSSHAIRS, "crosshairs", true, &app.crosshairs},
                   {OBJECT_SNAPS, "objectSnaps", true, NULL},
                   {GRID_SNAPS, "gridSnaps", true, NULL},
                   {ANGLE_SNAPS, "angleSnaps", true, NULL},
                   {COLOR_MODE, "monochrome", false, &app.monochrome},
                   {SHOW_LINE_WEIGHTS, "showLineWeights", true, &app.thin_lines},
                   {TOGGLE_TOOLBARS, "showToolbars", true, NULL},
                   {TOGGLE_STATUS, "showStatusBar", true, NULL},
                   {SHOW_GHOST, "showBelow", false, &app.ghost}};
    for (int i = 0; i < COUNT(toggles); i++) {
        int cmd = toggles[i].command;
        bool old = option(app.prefs, toggles[i].key, toggles[i].initial);
        for (int j = 0; j < 2; j++) {
            command(cmd);
            bool expected = j ? old : !old;
            CHECK(flag(app.prefs, toggles[i].key) == expected);
            if (toggles[i].field)
                CHECK(*toggles[i].field == (cmd == SHOW_LINE_WEIGHTS ? !expected : expected));
            if (cmd == TOGGLE_STATUS)
                CHECK(child_shown(app.status) == expected);
            if (cmd == TOGGLE_TOOLBARS)
                CHECK(child_shown(GetParent(bars_host())) == expected);
        }
    }
    bool before = panel_visible(P_PALETTE);
    command(TOOLS_PANEL);
    CHECK(panel_visible(P_PALETTE) != before);
    command(TOOLS_PANEL);
    CHECK(panel_visible(P_PALETTE) == before);
    command(REBUILD);
    CHECK(!dirty(&app.doc));
    command(ORBIT_VIEW);
    command(VIEW_VERTICAL);
    CHECK(app.tiled);
    command(VIEW_PREVIOUS);
    CHECK(!view_active() && app.view == PLAN_VIEW);
    command(VIEW_PROJECT);
    CHECK(panel_visible(P_PROJECT));
    command(VIEW_TABS);
    CHECK(!app.tiled);
    command(VIEW_CLOSE_ALL);
    CHECK(view_count() == 1 && app.view == PLAN_VIEW);
    command(SELECT_TOOL);
    reset_tool_history();
    app.zoom = 1;
    app.zoom_count = 0;
    V old = app.center = v(app.width * .5, app.height * .5);
    command(EXTERIOR);
    command(WINDOW_TOOL);
    app.style = at(get(app.lib.data, "styles"), 3);
    command(ZOOM_REGION);
    CHECK(app.edit_mode == ZOOM_REGION);
    drag(app.canvas, 310, 222, 110, 92);
    CHECK(!app.edit_mode && app.tool == WINDOW_TOOL && app.style == at(get(app.lib.data, "styles"), 3));
    CHECK(dist(app.center, v(210, 157)) < 1e-6);
    CHECK(fabs(app.zoom - fmin(app.width / 200., app.height / 130.)) < 1e-6 && app.zoom_count == 1);
    command(ZOOM_BACK);
    CHECK(dist(app.center, old) < 1e-6 && app.zoom == 1 && !app.zoom_count);
    command(ZOOM_REGION);
    canvas_click(221, 158, 0);
    CHECK(!app.edit_mode && app.zoom == 2 && dist(world(v(221, 158)), v(221, 158)) < 1e-6);
    command(ZOOM_BACK);
    CHECK(app.zoom == 1 && dist(app.center, old) < 1e-6);
    command(ZOOM_OUT);
    CHECK(fabs(app.zoom - 1 / 1.2) < 1e-6);
    command(ZOOM_BACK);
    command(PAN_TOOL);
    drag(app.canvas, 240, 93, 175, 254);
    CHECK(app.edit_mode == PAN_TOOL && dist(app.center, add(old, v(65, -161))) < 1e-6);
    command(ZOOM_REGION);
    key_event(app.canvas, VK_ESCAPE, false, false, false);
    CHECK(!app.edit_mode && app.tool == WINDOW_TOOL);
    command(ZOOM_BACK);
    CHECK(dist(app.center, old) < 1e-6);
    command(PAN_TOOL);
    key_event(app.canvas, VK_ESCAPE, false, false, false);
    CHECK(app.tool == WINDOW_TOOL);
    CHECK(tool_escape(false) && app.tool == EXTERIOR);
    CHECK(tool_escape(true) && app.tool == WINDOW_TOOL);
    command(ZOOM_REGION);
    command(INTERIOR);
    CHECK(tool_escape(false) && app.tool == WINDOW_TOOL);
    command(SELECT_TOOL);
    CHECK(!dirty(&app.doc));
    // Commands must reach the expanded library, including its last item.
    Json *catalog = get(app.lib.data, "items");
    int last_slot = count(catalog) - 1;
    Json *last_item = at(catalog, last_slot);
    CHECK(last_slot >= 1000 && last_item && last_item->key);
    char placement[256];
    snprintf(placement, sizeof placement, "fixtures.place.%s", last_item->key);
    int placement_id = command_id(placement);
    CHECK(placement_id == LIBRARY_ITEM + last_slot);
    CHECK(SAME(action_name(placement_id), text(last_item, "name")));
    command(placement_id);
    CHECK(app.item == last_item && app.tool == PLACE);
    // These slots used to overlap layout, main toolbar and edit buttons.
    CHECK(LIBRARY_ITEM > EDIT_ALIGN + 7 && LIBRARY_ITEM + 16384 < 32768);
    const int slots[] = {2001, 2700, 2716, 4000, 4001, 4200, 4207};
    for (int i = 0; i < COUNT(slots); i++)
        if (slots[i] < last_slot) {
            command(LIBRARY_ITEM + slots[i]);
            CHECK(app.item == at(catalog, slots[i]) && app.tool == PLACE);
        }
    // Style commands past 1200 used to change the drawing units instead.
    Json *styles = get(app.lib.data, "styles");
    int drawing_units = units(plan());
    CHECK(count(styles) > 100 && STYLES + count(styles) <= UNITS_MENU);
    EACH (styles, i) {
        command(STYLES + i);
        CHECK(app.style == at(styles, i) && opening_tool() && (int)units(plan()) == drawing_units);
    }
    CHECK(!dirty(&app.doc));
    command(SELECT_TOOL);
    expect_prompt(L"HomeCraft", L"Windows Rust edition", IDOK);
    command(ABOUT);
    command(NEW_PLAN);
    check_ui_idle();
}
static void ceiling_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    room_box(0, 0, 180, 168);
    room_box(240, 0, 210, 168);
    changed(true);
    CHECK(app.faces.n == 2);
    app.mouse = v(70, 60);
    HMENU menu = GetMenu(app.main);
    int step = app.doc.current;
    CHECK(GetMenuState(menu, TRAY_CEILING, MF_BYCOMMAND) & MF_GRAYED);
    command(TRAY_CEILING);
    CHECK(!count(get(plan(), "roomTags")) && app.doc.current == step);
    Json *a = room_reference(0), *b = room_reference(1);
    select_one(a);
    CHECK(toggle_selection(b));
    CHECK(toggle_selection(at(get(plan(), "walls"), 0)));
    update_ui();
    CHECK(selected_ceiling() == FLAT_CEILING);
    CHECK((GetMenuState(menu, FLAT_CEILING, MF_BYCOMMAND) & (MF_CHECKED | MF_GRAYED)) == MF_CHECKED);
    const int commands[] = {TRAY_CEILING, VAULT_CEILING, CATHEDRAL, COFFER_CEILING, NO_CEILING, FLAT_CEILING};
    const char *types[] = {"tray", "vaulted", "cathedral", "coffered", "none", "flat"};
    for (int i = 0; i < COUNT(commands); i++) {
        command(commands[i]);
        step++;
        CHECK(app.doc.current == step && selection_count() == 2);
        CHECK(room_selected(0) && room_selected(1) && selected_ceiling() == commands[i]);
        for (int k = 0; k < 2; k++)
            CHECK(is(get(app.faces.room[k].tag, "ceiling"), "type", types[i]));
        for (int j = 0; j < COUNT(commands); j++)
            CHECK((GetMenuState(menu, commands[j], MF_BYCOMMAND) & (MF_GRAYED | MF_CHECKED)) ==
                  (i == j ? MF_CHECKED : 0u));
    }
    select_one(app.faces.room[0].tag);
    expect_choice(L"Ceiling Type", L"Coffered Ceiling");
    command(CEILING_MENU);
    CHECK(selected_ceiling() == COFFER_CEILING);
    CHECK(toggle_selection(app.faces.room[1].tag));
    update_ui();
    CHECK(selected_ceiling() == -1);
    for (int j = 0; j < COUNT(commands); j++)
        CHECK(!(GetMenuState(menu, commands[j], MF_BYCOMMAND) & (MF_GRAYED | MF_CHECKED)));
    command(UNDO);
    for (int k = 0; k < 2; k++)
        CHECK(is(get(app.faces.room[k].tag, "ceiling"), "type", "flat"));
    a = app.faces.room[0].tag;
    b = app.faces.room[1].tag;
    set_object_layer(plan(), b, "text");
    set_layer_locked("text", true);
    select_one(a);
    CHECK(toggle_selection(b));
    command(VAULT_CEILING);
    CHECK(selection_count() == 1 && selected(a) && !selected(b));
    CHECK(is(get(a, "ceiling"), "type", "vaulted") && is(get(b, "ceiling"), "type", "flat"));
    command(CEILING_PLANE);
    step = app.doc.current;
    set_layer_locked("ceiling-planes", true);
    setpt(app.tool_options, "a", v(0, 0));
    setpt(app.tool_options, "b", v(480, 0));
    CHECK(place_ceiling_plane(v(180, 192)) && app.doc.current == step && !count(get(plan(), "ceilingPlanes")));
    set_layer_locked("ceiling-planes", false);
    CHECK(place_ceiling_plane(v(180, 192)) && app.doc.current == step + 1);
    CHECK(is(get(a, "ceiling"), "type", "cathedral") && is(get(b, "ceiling"), "type", "flat"));
    Json *planes = get(plan(), "ceilingPlanes"), *saved = at(planes, 0);
    CHECK(saved && can_delete_ceilings());
    set_object_layer(plan(), saved, "text");
    CHECK(!can_delete_ceilings());
    command(DELETE_CEILINGS);
    CHECK(count(planes) == 1);
    setpt(app.tool_options, "a", v(0, 300));
    setpt(app.tool_options, "b", v(488, 300));
    CHECK(place_ceiling_plane(v(88, 340)) && count(planes) == 2 && can_delete_ceilings());
    expect_prompt(L"Ceiling Planes", L"Delete ceiling planes", IDNO);
    command(DELETE_CEILINGS);
    CHECK(count(planes) == 2);
    expect_prompt(L"Ceiling Planes", L"Delete ceiling planes", IDYES);
    command(DELETE_CEILINGS);
    CHECK(count(planes) == 1 && at(planes, 0) == saved && !can_delete_ceilings());
    command(UNDO);
    CHECK(count(get(plan(), "ceilingPlanes")) == 2);
    command(SELECT_TOOL);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static void opening_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    app.zoom = 1;
    app.center = v(app.width * .5, app.height * .5);
    Json *p = plan(), *wall = draw_wall(v(0, 80), v(580, 80), EXTERIOR, 0);
    Json *a = add_opening(wall, 80, DOOR, 0, NULL), *b = add_opening(wall, 126, WINDOW_TOOL, 0, NULL);
    CHECK(a && b);
    setnum(a, "openAngle", 0);
    const char *guid = "0O2Fr$t4X7Zf8NOew3FLOH";
    setstr(b, "ifcGuid", guid);
    setbool(a, "swingRight", false);
    setbool(a, "hingeAtB", false);
    CHECK(assign_surface(p, b, "frame", "trim-white"));
    changed(true);
    command(BOW_WINDOW);
    CHECK(app.variant == BOW_WINDOW && app.tool == WINDOW_TOOL);
    canvas_click(374, 80, 0);
    Json *ops = get(p, "openings");
    CHECK(count(ops) == 3 && is(definition(app.lib, at(ops, 2)), "family", "bow"));
    command(SELECT_TOOL);
    select_one(a);
    CHECK(toggle_selection(b));
    CHECK(can_mull());
    command(MAKE_UNIT);
    Json *unit0 = app.sel;
    CHECK(unit0 && count(ops) == 2 && count(property(unit0, "mulled.components")) == 2);
    command(HINGE);
    command(SWING);
    command(OPEN_3D);
    Json *parts = opening_parts(unit0);
    Json *door = at(parts, 0), *win = at(parts, 1);
    CHECK(is(door, "kind", "door") && is(win, "kind", "window"));
    CHECK(flag(door, "hingeAtB") && flag(door, "swingRight") && !flag(win, "hingeAtB") &&
          !flag(win, "swingRight"));
    CHECK(flag(door, "showOpen3d") && num(door, "openAngle") > 0);
    CHECK(is(win, "ifcGuid", guid) && SAME(surface_override(p, win, "frame"), "trim-white"));
    drop(parts);
    command(CLOSE_3D);
    CHECK(!flag(unit0, "showOpen3d"));
    command(COPY_ITEM);
    Json *clip = at(get(app.clipboard, "openings"), 0);
    CHECK(clip && !get(at(property(clip, "mulled.components"), 1), "ifcGuid"));
    command(EXPLODE_UNIT);
    CHECK(count(ops) == 3 && selection_count() == 2);
    door = app.sel;
    win = selected_at(1);
    CHECK(flag(door, "swingRight") && flag(door, "hingeAtB") && !flag(door, "showOpen3d"));
    CHECK(is(win, "ifcGuid", guid) && SAME(surface_override(p, win, "frame"), "trim-white"));
    command(UNDO);
    unit0 = at(get(plan(), "openings"), 0);
    CHECK(count(property(unit0, "mulled.components")) == 2);
    select_one(unit0);
    command(SWING);
    CHECK(!flag(at(property(unit0, "mulled.components"), 0), "swingRight"));
    clear_clipboard();
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static int polygon_shape(HWND h) {
    inspector_choose(h, 0, L"Radius to corner");
    inspector_change(h, 1, L"8");
    inspector_change(h, 2, L"96 in");
    return IDOK;
}
static int change_polygon_options(HWND h) {
    polygon_shape(h);
    setbool(ensure(app.prefs, "polygonRoom", OBJECT), "nestedEdit", true);
    return IDOK;
}
static int set_wall_height(HWND h) {
    inspector_page(h, L"General");
    inspector_change(h, 0, L"108 in");
    return IDOK;
}
static int supersede_wall_height(HWND h) {
    set_wall_height(h);
    setnum(app.sel, "height", 107);
    return IDOK;
}
static void wall_tool_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    app.zoom = 1;
    app.center = v(app.width * .5, app.height * .5);
    Json *p = plan(), *walls = get(p, "walls");
    expect_inspector(L"Polygon Shaped Room", change_polygon_options);
    command(POLYGON_ROOM);
    CHECK(app.tool == SELECT_TOOL && flag(get(app.prefs, "polygonRoom"), "nestedEdit"));
    unset(get(app.prefs, "polygonRoom"), "nestedEdit");
    expect_inspector(L"Polygon Shaped Room", polygon_shape);
    command(POLYGON_ROOM);
    CHECK(app.tool == ROOM && app.variant == POLYGON_ROOM && num(app.tool_options, "sides") == 8);
    canvas_click(145, 140, 0);
    CHECK(count(walls) == 8 && app.faces.n == 1);
    for (int i = 0; i < 8; i++)
        CHECK(fabs(dist(pt(at(walls, i), "a"), v(145, 140)) - 96) < .05);
    command(DIVIDER);
    CHECK(app.tool == DIVIDER);
    drag(app.canvas, 380, 140, 530, 140);
    CHECK(is(at(walls, 8), "kind", "divider"));
    const int curves[] = {CURVE_INT, CURVE_FOUND, CURVE_HALF};
    const int tools[] = {INTERIOR, FOUNDATION, HALF_WALL};
    for (int i = 0; i < COUNT(curves); i++) {
        command(curves[i]);
        CHECK(app.variant == curves[i] && app.tool == tools[i]);
        int start = count(walls), y = 248 + 100 * i;
        drag(app.canvas, 355, y, 530, y);
        CHECK(app.bending);
        canvas_click(436, y + 37, 0);
        CHECK(!app.bending && count(walls) > start + 3 && selection_count() == count(walls) - start);
        for (int j = start; j < count(walls); j++) {
            Json *w = at(walls, j);
            CHECK(selected(w) && num(get(w, "curve"), "r") > 0);
            if (i == 1)
                CHECK(is(w, "kind", "foundation"));
            else if (i == 2)
                CHECK(is(w, "kind", "railing") && is(get(w, "railing"), "style", "solid"));
            else
                CHECK(num(w, "thickness") == drawing_width(INTERIOR, CURVE_INT));
        }
    }
    command(SELECT_TOOL);
    Json *base = draw_wall(v(650, 0), v(870, 0), INTERIOR, 0),
         *tee = draw_wall(v(790, 4), v(790, 140), INTERIOR, 0);
    CHECK(base && tee);
    set_object_layer(p, tee, "text");
    set_layer_locked("text", true);
    changed(true);
    int step = app.doc.current;
    expect_prompt(L"HomeCraft", L"No loose wall ends", IDOK);
    command(FIX_WALLS);
    CHECK(app.doc.current == step && pt(tee, "a").y == 4);
    set_layer_locked("text", false);
    set_layer_locked("walls", true);
    command(FIX_WALLS);
    CHECK(app.doc.current == step + 1 && pt(tee, "a").y == 0 && pt(base, "b").x == 870);
    set_layer_locked("walls", false);
    select_one(base);
    step = app.doc.current;
    expect_inspector(L"Wall Specification", supersede_wall_height);
    CHECK(wall_specification(base));
    CHECK(num(base, "height") == 107 && step == app.doc.current);
    expect_inspector(L"Wall Specification", set_wall_height);
    CHECK(wall_specification(base));
    CHECK(num(base, "height") == 108 && step + 1 == app.doc.current);
    CHECK(!wall_specification(NULL) && !wall_specification(at(get(p, "levels"), 0)));
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static int choose_basement(HWND h) {
    inspector_choose(h, 0, L"Basement");
    inspector_check(h, 1, true);
    inspector_change(h, 3, L"108 in");
    return IDOK;
}
static int footing_defaults(HWND h) {
    inspector_page(h, L"Footings and slab");
    inspector_change(h, 0, L"18 in");
    inspector_change(h, 2, L"5 in");
    return IDOK;
}
static int change_foundation_while_open(HWND h) {
    inspector_choose(h, 0, L"Monolithic slab");
    setnum(get(plan(), "foundation"), "footingWidth", 19);
    return IDOK;
}
static int change_to_slab(HWND h) {
    inspector_choose(h, 0, L"Monolithic slab");
    return IDOK;
}
static void leave_foundation_selection(void) {
    CHECK(app.sel == get(plan(), "foundation"));
    select_one(NULL);
}
static void foundation_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    room_box(0, 0, 360, 240);
    changed(true);
    expect_inspector(L"Foundation Defaults", footing_defaults);
    command(FOUNDATION_DEFAULTS);
    expect_inspector(L"Build Foundation", choose_basement);
    command(BASEMENT);
    Json *p = plan(), *f = get(p, "foundation");
    CHECK(app.level == 0 && flag(f, "built") && is(f, "type", "basement") &&
          num(floor_data(), "height") == 108);
    CHECK(num(f, "footingWidth") == 18 && num(f, "slabThickness") == 5);
    HMENU menu = GetMenu(app.main);
    CHECK((GetMenuState(menu, FOUNDATION_AUTO, MF_BYCOMMAND) & (MF_CHECKED | MF_GRAYED)) == MF_CHECKED);
    command(UP_FLOOR);
    CHECK(app.level == 1);
    command(FOUNDATION_SELECT);
    CHECK(app.level == 0 && app.sel == f && panel_visible(P_PROPERTIES) && !can_copy_items(CUT) &&
          !can_copy_items(COPY_ITEM) && !can_rotate_items());
    type_property("prop:basementHeight", L"110 in");
    p = plan();
    f = get(p, "foundation");
    CHECK(app.sel == f && num(floor_data(), "height") == 110 && num(f, "basementHeight") == 110);
    int step = app.doc.current;
    // A callback can change the target without recording an undo action.
    expect_inspector(L"Foundation Defaults", change_foundation_while_open);
    command(FOUNDATION_DEFAULTS);
    CHECK(plan() == p && app.sel == f && app.doc.current == step);
    CHECK(num(f, "footingWidth") == 19 && is(f, "type", "basement"));
    setnum(f, "footingWidth", 18);
    // The confirmation is another modal boundary. Keep the newer selection.
    expect_inspector(L"Build Foundation", change_to_slab);
    expect_prompt(L"Build Foundation", L"Switching to a slab", IDYES);
    before_prompt_answer = leave_foundation_selection;
    command(SPEC);
    CHECK(!before_prompt_answer && !app.sel && plan() == p && app.doc.current == step);
    CHECK(count(get(p, "levels")) == 2 && is(f, "type", "basement"));
    select_one(f);
    Json *edit = node(OBJECT);
    setstr(edit, "type", "slab");
    expect_prompt(L"Build Foundation", L"Switching to a slab", IDNO);
    CHECK(!apply_selection_fields(edit));
    before_prompt_answer = leave_foundation_selection;
    expect_prompt(L"Build Foundation", L"Switching to a slab", IDYES);
    CHECK(!apply_selection_fields(edit));
    CHECK(!before_prompt_answer && !app.sel && plan() == p && is(f, "type", "basement"));
    select_one(f);
    drop(edit);
    CHECK(app.sel == f && app.doc.current == step && count(get(p, "levels")) == 2);
    expect_prompt(L"Build Foundation", L"Switching to a slab", IDYES);
    choose_property("prop:type", L"Monolithic slab");
    p = plan();
    f = get(p, "foundation");
    CHECK(app.sel == f && is(f, "type", "slab") && count(get(p, "levels")) == 1 &&
          num(settings(p), "grade") == -8);
    app.zoom = 2;
    app.center = v(app.width * .25, app.height * .25);
    select_one(NULL);
    CHECK(pick(v(130, 15)) == f);
    canvas_click(260, 30, 0);
    CHECK(app.sel == f && selection_count() == 1 && !app.drag);
    edit = node(OBJECT);
    setbool(edit, "gradeAuto", false);
    CHECK(apply_selection_fields(edit));
    drop(edit);
    p = plan();
    f = get(p, "foundation");
    CHECK(app.sel == f && !flag(f, "gradeAuto") && num(f, "grade") == -8 && num(settings(p), "grade") == -8);
    choose_property("prop:type", L"Piers and beams");
    p = plan();
    f = get(p, "foundation");
    CHECK(app.sel == f && app.level == 0 && count(get(p, "levels")) == 2 && is(f, "type", "piers"));
    Json *layout = foundation_layout(p);
    CHECK(count(get(layout, "piers")) >= 4);
    V point = xy(at(get(layout, "piers"), 0));
    drop(layout);
    CHECK(pick(point) == f);
    command(FOUNDATION_AUTO);
    f = get(p, "foundation");
    CHECK(!flag(f, "auto") && app.sel == f &&
          !(GetMenuState(menu, FOUNDATION_AUTO, MF_BYCOMMAND) & MF_CHECKED));
    command(FOUNDATION_AUTO);
    f = get(p, "foundation");
    CHECK(flag(f, "auto") && app.sel == f);
    set_layer_locked("foundation", true);
    clear_locked_selection();
    update_ui();
    CHECK(!app.sel && pick(point) != f && (GetMenuState(menu, FOUNDATION_REMOVE, MF_BYCOMMAND) & MF_GRAYED));
    command(FOUNDATION_SELECT);
    command(FOUNDATION_REMOVE);
    CHECK(!app.sel && flag(f, "built"));
    set_layer_locked("foundation", false);
    command(FOUNDATION_SELECT);
    CHECK(app.sel == f);
    expect_prompt(L"Delete Foundation", L"all items on its floor", IDNO);
    command(DELETE_ITEM);
    CHECK(app.sel == f && count(get(p, "levels")) == 2);
    expect_prompt(L"Delete Foundation", L"all items on its floor", IDYES);
    command(DELETE_ITEM);
    CHECK(!app.sel && !flag(get(p, "foundation"), "built") && count(get(p, "levels")) == 1 && app.level == 0);
    CHECK(GetMenuState(menu, FOUNDATION_SELECT, MF_BYCOMMAND) & MF_GRAYED);
    command(UNDO);
    p = plan();
    f = get(p, "foundation");
    CHECK(flag(f, "built") && is(f, "type", "piers") && count(get(p, "levels")) == 2);
    command(FOUNDATION_SELECT);
    expect_prompt(L"Delete Foundation", L"all items on its floor", IDYES);
    command(FOUNDATION_REMOVE);
    CHECK(!flag(get(p, "foundation"), "built") && count(get(p, "levels")) == 1);
    command(SLAB_DRAW);
    CHECK(app.variant == SLAB_DRAW && app.sketch_done);
    Json *pts = node(ARRAY);
    const V corners[] = {{20, 24}, {120, 24}, {120, 130}, {20, 130}};
    for (int i = 0; i < 4; i++)
        setxy(push(pts, node(OBJECT)), corners[i]);
    app.sketch_done(pts);
    drop(pts);
    CHECK(app.sel == at(get(p, "slabs"), 0) && num(app.sel, "thickness") == 5);
    command(SELECT_TOOL);
    panel_close(P_PROPERTIES);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static bool enabled_edit(int cmd) {
    EditAction out[160];
    int n = edit_actions(out, COUNT(out));
    for (int k = 0; k < n; k++)
        if (out[k].cmd == cmd)
            return out[k].enabled;
    return false;
}
static void lock_during_roof_prompt(void) {
    set_layer_locked("text", true);
}
static int roof_gutter_settings(HWND h) {
    inspector_page(h, L"Eave 1");
    render_diagram(h);
    inspector_choose(h, 0, L"Attach to fascia");
    inspector_change(h, 1, L"6 in");
    inspector_change(h, 2, L"9 in");
    inspector_choose(h, 3, L"Attach to nearest wall");
    inspector_change(h, 4, L"12 in");
    inspector_choose(h, 5, L"Omit");
    render_diagram(h);
    CHECK(IsWindowEnabled(GetDlgItem(h, IDOK)));
    return IDOK;
}
static int invalid_downspout(HWND h) {
    inspector_page(h, L"Eave 1");
    inspector_choose(h, 3, L"Attach to nearest wall");
    inspector_change(h, 4, L"500 in");
    render_diagram(h);
    CHECK(!IsWindowEnabled(GetDlgItem(h, IDOK)));
    return IDCANCEL;
}
static int reset_drainage(HWND h) {
    inspector_page(h, L"Eave 1");
    SendDlgItemMessageW(h, 307, BM_CLICK, 0, 0);
    check_combo_value(h, 0, L"Use roof settings");
    check_combo_value(h, 3, L"Automatic if supported");
    check_combo_value(h, 5, L"Automatic if supported");
    CHECK(IsWindowEnabled(GetDlgItem(h, IDOK)));
    render_diagram(h);
    return IDOK;
}
static void manual_drainage_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    room_box(0, 0, 240, 180);
    setbool(settings(plan()), "autoRoof", false);
    changed(true);
    command(ROOF_PLANE);
    finish_line(v(0, -3), v(240, -3));
    int step = app.doc.current;
    expect_inspector(L"Gutters and Downspouts", invalid_downspout);
    CHECK(roof_click(v(100, 90)));
    CHECK(app.doc.current == step);
    finish_line(v(0, -3), v(240, -3));
    expect_inspector(L"Gutters and Downspouts", roof_gutter_settings);
    CHECK(roof_click(v(100, 90)));
    Json *plane = app.sel;
    CHECK(plane && app.doc.current == step + 1);
    Json *opts = at(get(plane, "drainage"), 0);
    CHECK(num(opts, "start") == 6 && num(opts, "end") == 9 && is(opts, "b", "omit") && num(opts, "insetA") == 12);
    RoofLine *lines = NULL;
    int n = roof_lines(plan(), floor_data(), &lines), found = 0;
    for (int i = 0; i < n; i++)
        if (lines[i].plane == plane && lines[i].gutter) {
            CHECK(lines[i].down_a && !lines[i].down_b);
            found++;
        }
    free(lines);
    CHECK(found == 1);
    command(SELECT_TOOL);
    select_one(plane);
    update_ui();
    int cmd = command_id("roofs.drainage");
    CHECK(cmd && menu_enabled(cmd));
    expect_inspector(L"Gutters and Downspouts", invalid_downspout);
    command(cmd);
    CHECK(app.doc.current == step + 1 && num(opts, "insetA") == 12);
    command(UNDO);
    CHECK(app.doc.current == step);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
}
static int entry_eave_auto(HWND h) {
    inspector_page(h, L"Eave 1");
    inspector_choose(h, 0, L"Attach to fascia");
    check_combo_value(h, 3, L"Automatic if supported");
    check_combo_value(h, 5, L"Automatic if supported");
    CHECK(IsWindowEnabled(GetDlgItem(h, IDOK)));
    render_diagram(h);
    return IDOK;
}
static int entry_no_gutter(HWND h) {
    inspector_page(h, L"Eave 1");
    inspector_choose(h, 0, L"Omit");
    CHECK(!IsWindowEnabled(GetDlgItem(h, 303)) && !IsWindowEnabled(GetDlgItem(h, 305)));
    render_diagram(h);
    return IDOK;
}
static int entry_attach_wall(HWND h) {
    inspector_page(h, L"Eave 1");
    inspector_choose(h, 0, L"Attach to fascia");
    wchar_t wall[192];
    swprintf_s(wall, COUNT(wall), L"Wall 1 (%hs)", id(at(get(plan(), "walls"), 0)));
    inspector_choose(h, 3, wall);
    inspector_choose(h, 5, wall);
    inspector_change(h, 4, L"10 in");
    inspector_change(h, 6, L"10 in");
    CHECK(!IsWindowEnabled(GetDlgItem(h, IDOK)));
    render_diagram(h);
    inspector_choose(h, 5, L"Omit");
    if (!IsWindowEnabled(GetDlgItem(h, IDOK))) {
        inspector_choose(h, 3, L"Omit");
        inspector_choose(h, 5, wall);
    }
    CHECK(IsWindowEnabled(GetDlgItem(h, IDOK)));
    render_diagram(h);
    return IDOK;
}
static void entry_drainage_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    room_box(0, 0, 300, 240);
    Json *p = plan(), *door = add_opening(at(get(p, "walls"), 0), 150, DOOR, 0, NULL);
    CHECK(door);
    setnum(door, "width", 64);
    setstr(door, "style", "door-double");
    setbool(settings(p), "autoRoof", false);
    setbool(settings(p), "gutters", true);
    changed(true);
    command(ROOF_PLANE);
    for (int i = 0; i < 2; i++) {
        double x = i ? 198 : 102;
        finish_line(v(x, -90), v(x, -3));
        expect_inspector(L"Gutters and Downspouts", entry_eave_auto);
        CHECK(roof_click(v(150, -45)) && !dialog_test);
    }
    command(SELECT_TOOL);
    Json *planes = get(p, "roofPlanes");
    CHECK(count(planes) == 2);
    int cmd = command_id("roofs.drainage");
    for (int pass = 0; pass <= 2; pass++) {
        if (pass) {
            select_one(at(planes, 0));
            expect_inspector(L"Gutters and Downspouts", pass == 1 ? entry_no_gutter : entry_attach_wall);
            command(cmd);
            CHECK(!dialog_test);
        }
        RoofLine *lines = NULL;
        int n = roof_lines(p, floor_data(), &lines), gutters = 0, pipes = 0;
        for (int i = 0; i < n; i++) {
            gutters += lines[i].gutter;
            pipes += lines[i].down_a + lines[i].down_b;
        }
        free(lines);
        CHECK(gutters == (pass == 1 ? 1 : 2) && pipes == (pass == 2));
    }
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static int review_entry_gable(HWND h) {
    inspector_page(h, L"Gable");
    render_diagram(h);
    check_control_text(h, 303, L"None");
    inspector_choose(h, 1, L"Plan looking down");
    render_diagram(h);
    inspector_choose(h, 1, L"Angled view");
    inspector_page(h, L"Roof changes");
    render_diagram(h);
    return IDOK;
}
static int hidden_entry_gable(HWND h) {
    inspector_page(h, L"Gable");
    render_diagram(h);
    check_control_text(h, 305, L"Hidden. Turn on Roof in 3D Display Options");
    return IDCANCEL;
}
static int local_entry_gable(HWND h) {
    inspector_page(h, L"Gable");
    check_control_text(h, 302, L"Join to existing eave");
    check_control_text(h, 303, L"None");
    check_control_text(h, 304, L"Stays off");
    render_diagram(h);
    inspector_page(h, L"Roof changes");
    wchar_t text[128];
    CHECK(GetDlgItemTextW(h, 300, text, COUNT(text)) && GetDlgItemTextW(h, 302, text, COUNT(text)));
    return IDOK;
}
static void entry_gable_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    room_box(0, 0, 480, 360);
    Json *p = plan(), *wall = at(get(p, "walls"), 0);
    Json *entry = add_opening(wall, 120, DOOR, 0, NULL);
    CHECK(entry);
    setstr(entry, "style", "door-double");
    setnum(entry, "width", 64);
    setbool(settings(p), "autoRoof", false);
    Json *host = slope_sample(0, 160, 110);
    changed(true);
    double area = roof_footprint_area(host);
    uint64_t walls = json_stamp(0, get(p, "walls"));
    select_one(entry);
    set_layer_locked("roof", true);
    int step = app.doc.current;
    expect_prompt(L"HomeCraft", L"locked roof plane", IDOK);
    command(GABLE_WINDOW);
    CHECK(app.doc.current == step && count(get(p, "gableLines")) == 0 && count(get(p, "roofPlanes")) == 1);
    CHECK(fabs(roof_footprint_area(host) - area) < .01);
    set_layer_locked("roof", false);
    select_one(host);
    expect_inspector(L"Gutters and Downspouts", roof_gutter_settings);
    command(command_id("roofs.drainage"));
    CHECK(!dialog_test && get(host, "drainage"));
    select_one(entry);
    step = app.doc.current;
    expect_prompt(L"HomeCraft", L"would move custom drainage", IDOK);
    command(GABLE_WINDOW);
    CHECK(app.doc.current == step && count(get(p, "gableLines")) == 0 && count(get(p, "roofPlanes")) == 1);
    CHECK(get(host, "drainage") && fabs(roof_footprint_area(host) - area) < .01);
    select_one(host);
    expect_inspector(L"Gutters and Downspouts", reset_drainage);
    command(command_id("roofs.drainage"));
    CHECK(!dialog_test && !get(host, "drainage"));
    select_one(entry);
    step = app.doc.current;
    for (int pass = 0; pass < 2; pass++) {
        expect_inspector(L"Gable Over Door or Window", local_entry_gable);
        command(GABLE_WINDOW);
        CHECK(!dialog_test && app.doc.current == step + pass + 1);
        CHECK(count(get(p, "gableLines")) == 1 && count(get(p, "roofPlanes")) == 3);
        Json *line = at(get(p, "gableLines"), 0);
        CHECK(is(line, "entryHost", id(host)) && is(line, "openingId", id(entry)));
        CHECK(json_stamp(0, get(p, "walls")) == walls && roof_footprint_area(host) < area);
        for (int i = 1; i <= 2; i++) {
            Json *slope = at(get(p, "roofPlanes"), i);
            CHECK(is(slope, "entryGable", id(line)) && roof_footprint_area(slope) > 10);
            V tip = xy(at(get(line, "entryValley"), 1));
            CHECK(fabs(roof_z(host, tip) - roof_z(slope, tip)) < .001);
        }
        CHECK(!flag(settings(p), "autoRoof") && enabled_edit(REMOVE_GABLE));
    }
    set_layer_locked("roof", true);
    CHECK(!enabled_edit(REMOVE_GABLE) && !gable_openings(true));
    CHECK(count(get(p, "roofPlanes")) == 3);
    set_layer_locked("roof", false);
    command(REMOVE_GABLE);
    CHECK(count(get(p, "gableLines")) == 0 && count(get(p, "roofPlanes")) == 1);
    CHECK(fabs(roof_footprint_area(host) - area) < .01);
    command(UNDO);
    CHECK(count(get(plan(), "roofPlanes")) == 3 && count(get(plan(), "gableLines")) == 1);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static void gable_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    HMENU menu = GetMenu(app.main);
    CHECK(GetMenuState(menu, EDIT_ROOFS, MF_BYCOMMAND) & MF_GRAYED);
    CHECK(GetMenuState(menu, DELETE_ROOF, MF_BYCOMMAND) & MF_GRAYED);
    room_box(0, 0, 480, 360);
    Json *p = plan(), *w = at(get(p, "walls"), 0), *lines = get(p, "gableLines"), *s = settings(p);
    Json *a = add_opening(w, 60, WINDOW_TOOL, 0, NULL), *b = add_opening(w, 116, WINDOW_TOOL, 0, NULL),
         *c = add_opening(w, 255, DOOR, 0, NULL);
    CHECK(a && b && c);
    setbool(s, "autoRoof", true);
    changed(true);
    CHECK(count(get(p, "roofPlanes")) >= 2);
    CHECK(!(GetMenuState(menu, EDIT_ROOFS, MF_BYCOMMAND) & MF_GRAYED));
    CHECK(!(GetMenuState(menu, DELETE_ROOF, MF_BYCOMMAND) & MF_GRAYED));
    select_one(b);
    CHECK(toggle_selection(c) && toggle_selection(a));
    CHECK(enabled_edit(GABLE_WINDOW) && !enabled_edit(REMOVE_GABLE));
    int undo = app.doc.current;
    setbool(visibility(p, true), "roof", false);
    expect_inspector(L"Gable Over Door or Window", hidden_entry_gable);
    command(GABLE_WINDOW);
    CHECK(!count(lines) && app.doc.current == undo);
    setbool(visibility(p, true), "roof", true);
    expect_inspector(L"Gable Over Door or Window", review_entry_gable);
    command(GABLE_WINDOW);
    CHECK(count(lines) == 2);
    Json *line = at(lines, 0);
    CHECK(gable_covers(line, id(a)) && gable_covers(line, id(b)) && !gable_covers(line, id(c)));
    CHECK(gable_covers(at(lines, 1), id(c)) && enabled_edit(REMOVE_GABLE));
    Json *dup = copy(line), *mapping = node(OBJECT);
    setstr(mapping, id(b), "copy-window");
    CHECK(relink_gable(dup, mapping) && is(dup, "openingId", "copy-window") && !get(dup, "otherOpeningIds"));
    CHECK(!relink_gable(dup, mapping) && !get(dup, "openingId"));
    drop(mapping);
    drop(dup);
    select_one(b);
    CHECK(enabled_edit(REMOVE_GABLE));
    set_layer_locked("roof-gable-lines", true);
    CHECK(!enabled_edit(REMOVE_GABLE) && !enabled_edit(GABLE_WINDOW) && !gable_openings(true));
    CHECK(count(lines) == 2);
    set_layer_locked("roof-gable-lines", false);
    command(REMOVE_GABLE);
    CHECK(count(lines) == 1 && gable_covers(at(lines, 0), id(c)) && !enabled_edit(REMOVE_GABLE));
    CHECK(toggle_selection(a));
    expect_inspector(L"Gable Over Door or Window", review_entry_gable);
    command(GABLE_WINDOW);
    select_one(a);
    command(DELETE_ITEM);
    CHECK(count(lines) == 2 && is(at(lines, 1), "openingId", id(b)) && !get(at(lines, 1), "otherOpeningIds"));
    select_one(b);
    command(DELETE_ITEM);
    CHECK(count(lines) == 1 && gable_covers(at(lines, 0), id(c)));
    Json *planes = get(p, "roofPlanes");
    int n = count(planes);
    CHECK(n >= 2);
    set_object_layer(p, at(planes, 0), "text");
    set_layer_locked("text", true);
    update_ui();
    CHECK(editable_roof(false) == at(planes, 1) && !editable_roof(true));
    CHECK(GetMenuState(menu, DELETE_ROOF, MF_BYCOMMAND) & MF_GRAYED);
    command(DELETE_ROOF);
    CHECK(count(planes) == n);
    set_layer_locked("text", false);
    update_ui();
    before_prompt_answer = lock_during_roof_prompt;
    expect_prompt(L"Delete Roof Planes", L"Delete automatic", IDYES);
    command(DELETE_ROOF);
    CHECK(!before_prompt_answer && count(planes) == n && flag(s, "autoRoof") && !editable_roof(true));
    set_layer_locked("text", false);
    before_prompt_answer = lock_during_roof_prompt;
    expect_prompt(L"Roof Plane", L"Turn off automatic", IDYES);
    command(ROOF_PLANE);
    CHECK(!before_prompt_answer && flag(s, "autoRoof") && app.variant != ROOF_PLANE);
    set_layer_locked("text", false);
    update_ui();
    expect_prompt(L"Delete Roof Planes", L"Delete automatic", IDNO);
    command(DELETE_ROOF);
    CHECK(count(planes) == n && flag(s, "autoRoof"));
    expect_prompt(L"Delete Roof Planes", L"Delete automatic", IDYES);
    command(DELETE_ROOF);
    CHECK(!count(planes) && !flag(s, "autoRoof") && count(lines) == 1 && !editable_roof(false));
    command(UNDO);
    CHECK(count(get(plan(), "roofPlanes")) == n && flag(settings(plan()), "autoRoof"));
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static void stairwell_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    Json *p = plan(), *l = floor_data();
    setnum(l, "height", 96);
    room_box(0, 0, 480, 360);
    Json *o = new_stair(p, l, 0, v(160, 340), v(160, 182.5), false);
    CHECK(o);
    changed(true);
    select_one(o);
    CHECK(!enabled_edit(MAKE_WELL));
    int index = app.doc.current;
    expect_prompt(L"HomeCraft", L"rise toward", IDOK);
    command(MAKE_WELL);
    CHECK(app.doc.current == index);
    Json *upper = new_floor(p, app.level + 1, NULL, NULL);
    setnum(upper, "floorThickness", 12);
    restack(p);
    change_floor(app.level + 1);
    room_box(0, 0, 480, 360);
    changed(true);
    command(DOWN_FLOOR);
    select_one(o);
    setnum(o, "rise", 4);
    CHECK(!enabled_edit(MAKE_WELL));
    expect_prompt(L"HomeCraft", L"does not need an opening", IDOK);
    command(MAKE_WELL);
    unset(o, "rise");
    CHECK(enabled_edit(MAKE_WELL));
    index = app.doc.current;
    command(MAKE_WELL);
    CHECK(app.doc.current == index + 1 && !flag(o, "autoStairwell") && !enabled_edit(MAKE_WELL));
    Faces rooms = detect(p, id(upper));
    int which = room_at(&rooms, v(160, 240));
    CHECK(rooms.n == 2 && which >= 0 && is(rooms.room[which].tag, "type", "open-below") &&
          is(rooms.room[which].tag, "name", "Stairwell"));
    free_faces(&rooms);
    command(UNDO);
    p = plan();
    o = at(get(p, "stairs"), 0);
    CHECK(option(o, "autoStairwell", true));
    select_one(o);
    CHECK(enabled_edit(MAKE_WELL));
    command(FRAME_TRUSS);
    CHECK(frame_draw(v(24, 90), v(452, 90)) && is(at(get(p, "framingLines"), 0), "kind", "roof-truss"));
    command(SELECT_TOOL);
    Json *auto_groups = ensure(settings(p), "framingAuto", OBJECT);
    setbool(auto_groups, frame_group(FRAME_WALL), false);
    command(FRAME_ALL);
    CHECK(count(get(p, "framingMembers")) > 60 && !app.sel);
    command(UNDO);
    CHECK(!count(get(plan(), "framingMembers")));
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static int set_terrain_grade(HWND h) {
    inspector_change(h, 0, L"-26 in");
    inspector_check(h, 4, false);
    return IDOK;
}
static int edit_point_elevation(HWND h) {
    inspector_change(h, 0, L"22 in");
    return IDOK;
}
static int remove_point_during_edit(HWND h) {
    check_dimension(h, 0, 22);
    inspector_change(h, 0, L"71 in");
    remove_at(get(get(plan(), "terrain"), "points"), 0);
    return IDOK;
}
static int verify_point_elevation(HWND h) {
    check_dimension(h, 0, 22);
    inspector_change(h, 0, L"47 in");
    return IDOK;
}
static int replace_elevation_target(HWND h) {
    inspector_change(h, 0, L"85 in");
    setstr(get(plan(), "terrain"), "nestedEdit", "newer");
    return IDOK;
}
static void landscape_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    Json *p = plan();
    if (get(p, "terrain")) {
        select_one(get(p, "terrain"));
        command(DELETE_ITEM);
    }
    HMENU menu = GetMenu(app.main);
    CHECK(!get(p, "terrain"));
    CHECK(GetMenuState(menu, SITE_SETUP, MF_BYCOMMAND) & MF_GRAYED);
    CHECK(GetMenuState(menu, SITE_CONTOURS, MF_BYCOMMAND) & MF_GRAYED);
    int step = app.doc.current;
    command(SITE_SETUP);
    command(SITE_CONTOURS);
    CHECK(!get(p, "terrain") && app.doc.current == step);
    room_box(0, 0, 192, 120);
    changed(true);
    command(SITE_BUILD);
    Json *t = get(p, "terrain");
    CHECK(t && t == app.sel && visible(p, "terrain", false));
    CHECK(!(GetMenuState(menu, SITE_SETUP, MF_BYCOMMAND) & MF_GRAYED));
    bool contours = flag(t, "showContours");
    command(SITE_CONTOURS);
    CHECK(flag(t, "showContours") != contours);
    CHECK(!!(GetMenuState(menu, SITE_CONTOURS, MF_BYCOMMAND) & MF_CHECKED) == !contours);
    command(SITE_DELETE);
    CHECK(flag(t, "cleared") && get(p, "terrain") == t);
    CHECK(GetMenuState(menu, SITE_DELETE, MF_BYCOMMAND) & MF_GRAYED);
    command(SITE_BUILD);
    CHECK(!flag(t, "cleared"));
    Json *upper = new_floor(p, app.level + 1, NULL, NULL);
    CHECK(upper);
    changed(true);
    command(UP_FLOOR);
    CHECK(floor_data() == upper);
    expect_inspector(L"Terrain Specification", set_terrain_grade);
    command(SITE_SETUP);
    CHECK(app.sel == t && floor_data() == site_floor(p) && !flag(t, "pad"));
    Json *f = get(p, "foundation");
    CHECK(!flag(f, "gradeAuto") && num(f, "grade") == -26 && num(settings(p), "grade") == -26);
    app.zoom = 2;
    command(SITE_POINT);
    CHECK(app.tool == SITE_POINT);
    expect_inspector(L"Elevation Point", edit_point_elevation);
    place_at(v(384, 288));
    Json *points = get(t, "points");
    CHECK(count(points) == 1 && num(at(points, 0), "z") == 22);
    int before_elevation = app.doc.current;
    Json *saved_point = copy(at(points, 0));
    expect_inspector(L"Elevation Point", remove_point_during_edit);
    place_at(v(385, 289));
    CHECK(!count(points) && app.doc.current == before_elevation);
    CHECK(site_default_elevation(v(385, 289)) == 22);
    push(points, saved_point);
    expect_inspector(L"Elevation Point", verify_point_elevation);
    place_at(v(385, 289));
    CHECK(count(points) == 1 && num(at(points, 0), "z") == 47 && pt(at(points, 0), "p").x == 384);
    command(SITE_ELEVATION);
    int before_area = app.doc.current, lines = count(get(t, "lines"));
    expect_inspector(L"Elevation", replace_elevation_target);
    CHECK(site_draw(v(80, 40), v(130, 110)));
    CHECK(is(t, "nestedEdit", "newer") && count(get(t, "lines")) == lines && app.doc.current == before_area);
    unset(t, "nestedEdit");
    expect_inspector(L"Elevation", edit_point_elevation);
    CHECK(site_draw(v(80, 40), v(130, 110)));
    CHECK(app.sel == at(get(t, "lines"), lines) && num(app.sel, "z") == 22 && flag(app.sel, "closed"));
    const int shapes[] = {SITE_WALK_LINE, SITE_ROUND,      SITE_KIDNEY, SITE_GRASS,     SITE_GRASS_ROUND,
                          SITE_POND,      SITE_POND_ROUND, SITE_STEP,   SITE_STEP_ROUND};
    const char *kinds[] = {"sidewalk", "patio", "patio",    "grass",   "grass",
                           "pond",     "pond",  "stepping", "stepping"};
    for (int i = 0; i < COUNT(shapes); i++) {
        command(shapes[i]);
        CHECK(app.variant == shapes[i] && site_shape_tool(app.variant));
        CHECK(site_draw(v(96 * i, 310), v(96 * i + 71, 388)));
        Json *item = app.sel;
        CHECK(item && item == at(get(p, "paved"), i) && is(item, "kind", kinds[i]) &&
              is(item, "shape", "area"));
        CHECK(flag(item, "spline") == site_spline(shapes[i]) && count(get(item, "pts")) >= 4);
        CHECK(*text(item, "material") && num(settings(p), "grade") == -26);
    }
    const int curved[] = {SITE_WALL_CURVE, SITE_CURB_CURVE};
    Json *pts = node(ARRAY);
    push(pts, point(v(-30, 110)));
    push(pts, point(v(-40, 175)));
    push(pts, point(v(0, 199)));
    for (int i = 0; i < COUNT(curved); i++) {
        command(curved[i]);
        CHECK(app.variant == curved[i] && app.sketch_done);
        app.sketch_done(pts);
        CHECK(app.sel == at(get(p, "terrainWalls"), i) && is(app.sel, "kind", i ? "curb" : "wall"));
        CHECK(flag(app.sel, "spline") && num(app.sel, "thickness") > 0 && count(get(app.sel, "pts")) == 3);
    }
    drop(pts);
    command(SELECT_TOOL);
    set_layer_locked("terrain", true);
    step = app.doc.current;
    command(SITE_CLEAR);
    command(SITE_SETUP);
    CHECK(!flag(t, "cleared") && app.doc.current == step);
    set_layer_locked("terrain", false);
    command(SITE_CLEAR);
    CHECK(flag(t, "cleared") && count(get(t, "points")) == 1 && count(get(p, "paved")) == COUNT(shapes));
    command(UNDO);
    CHECK(!flag(get(plan(), "terrain"), "cleared") && num(settings(plan()), "grade") == -26);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static bool menu_enabled(int cmd) {
    UINT state = GetMenuState(GetMenu(app.main), cmd, MF_BYCOMMAND);
    if (state == (UINT)-1)
        fprintf(stderr, "No menu item %d\n", cmd);
    CHECK(state != (UINT)-1);
    return !(state & (MF_GRAYED | MF_DISABLED));
}
static void switch_context_selection(void) {
    select_one(at(get(plan(), "walls"), 1));
}
static void context_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    app.zoom = 1;
    app.center = v(app.width * .5, app.height * .5);
    Json *wall = wall_add(plan(), level_id(), v(40, 80), v(300, 80), 6, "wall");
    Json *other = wall_add(plan(), level_id(), v(40, 180), v(300, 180), 6, "wall");
    CHECK(wall && other);
    changed(true);
    select_one(wall);
    for (int pass = 0; pass < 2; pass++) {
        MSG msg;
        CHECK(!PeekMessageW(&msg, app.main, WM_COMMAND, WM_COMMAND, PM_NOREMOVE));
        if (pass)
            before_popup_answer = switch_context_selection;
        expect_popup(L"Rotate 90");
        SendMessageW(app.canvas, WM_MOUSEMOVE, 0, MAKELPARAM(150, 80));
        SendMessageW(app.canvas, WM_RBUTTONDOWN, MK_RBUTTON, MAKELPARAM(150, 80));
        SendMessageW(app.canvas, WM_RBUTTONUP, 0, MAKELPARAM(150, 80));
        CHECK(!popup_action && !before_popup_answer && !GetCapture());
        if (pass) {
            CHECK(app.sel == other && !PeekMessageW(&msg, app.main, WM_COMMAND, WM_COMMAND, PM_REMOVE));
        } else {
            CHECK(app.sel == wall && PeekMessageW(&msg, app.main, WM_COMMAND, WM_COMMAND, PM_REMOVE));
            CHECK(msg.wParam == ROTATE_ITEM);
        }
    }
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static LRESULT CALLBACK change_floor_during_release(HWND h, UINT msg, WPARAM wp, LPARAM lp,
                                                    UINT_PTR id, DWORD_PTR data) {
    (void)id;
    (void)data;
    if (msg == WM_CAPTURECHANGED)
        setbool(at(get(plan(), "levels"), app.level + 1), "changedDuringCapture", true);
    return DefSubclassProc(h, msg, wp, lp);
}
static void plan_menu_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    CHECK(!menu_enabled(REMOVE_LEVEL) && !menu_enabled(SWAP_UP) && !menu_enabled(SWAP_DOWN));
    CHECK(!menu_enabled(COST_SELECTED) && !menu_enabled(COST_ROOM) && !menu_enabled(REVERSE_WALL));
    CHECK(!menu_enabled(DIM_DELETE_SHOWN) && !menu_enabled(DIM_DELETE_AUTO));
    CHECK(!menu_enabled(MEP_REMOVE) && !menu_enabled(CAD_WALLS));
    int step = app.doc.current;
    command(REMOVE_LEVEL);
    command(SWAP_DOWN);
    command(DIM_DELETE_SHOWN);
    command(MEP_REMOVE);
    CHECK(app.doc.current == step);
    room_box(0, 0, 300, 168);
    Json *p = plan(), *l = floor_data(), *walls = get(p, "walls");
    Json *upper = new_floor(p, app.level + 1, NULL, NULL);
    CHECK(upper);
    changed(true);
    CHECK(menu_enabled(REMOVE_LEVEL) && menu_enabled(SWAP_UP) && !menu_enabled(SWAP_DOWN));
    CHECK(SetWindowSubclass(app.canvas, change_floor_during_release, 1402, 0));
    SetCapture(app.canvas);
    CHECK(GetCapture() == app.canvas);
    change_floor(app.level + 1);
    CHECK(RemoveWindowSubclass(app.canvas, change_floor_during_release, 1402));
    CHECK(!GetCapture() && flag(upper, "changedDuringCapture") && floor_data() == l);
    unset(upper, "changedDuringCapture");
    command(UP_FLOOR);
    CHECK(floor_data() == upper && menu_enabled(SWAP_DOWN) && !menu_enabled(SWAP_UP));
    command(DOWN_FLOOR);
    CHECK(floor_data() == l);
    Json *w = at(walls, 0);
    select_one(w);
    update_ui();
    CHECK(menu_enabled(REVERSE_WALL) && menu_enabled(COST_SELECTED) && !menu_enabled(COST_ROOM));
    select_one(room_reference(0));
    update_ui();
    CHECK(menu_enabled(COST_SELECTED) && menu_enabled(COST_ROOM) && !menu_enabled(REVERSE_WALL));
    select_one(NULL);
    Json *dims = get(p, "dimensions"), *runs = get(p, "mepRuns");
    Json *d[5];
    for (int i = 0; i < 5; i++) {
        d[i] = create(p, "dimensions", i == 4 ? id(upper) : id(l));
        setstr(d[i], "kind", "horizontal");
        setpt(d[i], "a", v(12, 230 + 25 * i));
        setpt(d[i], "b", v(289, 230 + 25 * i));
        setnum(d[i], "offset", 18);
        if (i == 1 || i == 3)
            setstr(d[i], "layer", "text");
        if (i == 1 || i == 2 || i == 4)
            setbool(d[i], "auto", true);
    }
    set_object_layer(p, d[3], "cad");
    setbool(visibility(p, false), "cad", false);
    set_layer_locked("text", true);
    changed(true);
    CHECK(count(dims) == 5 && can_remove_dimensions(true) && item_locked(d[1]));
    CHECK(menu_enabled(DIM_DELETE_AUTO) && menu_enabled(DIM_DELETE_SHOWN));
    expect_prompt(L"Delete Dimensions", L"visible dimensions", IDCANCEL);
    command(DIM_DELETE_SHOWN);
    CHECK(count(dims) == 5);
    expect_prompt(L"Delete Dimensions", L"visible dimensions", IDOK);
    command(DIM_DELETE_SHOWN);
    CHECK(count(dims) == 3 && at(dims, 0) == d[1] && at(dims, 1) == d[3] && at(dims, 2) == d[4]);
    CHECK(!menu_enabled(DIM_DELETE_AUTO) && !menu_enabled(DIM_DELETE_SHOWN));
    set_layer_locked("text", false);
    update_ui();
    CHECK(menu_enabled(DIM_DELETE_AUTO));
    command(DIM_DELETE_AUTO);
    CHECK(count(dims) == 2 && at(dims, 1) == d[4]);
    bool temp = option(app.prefs, "temporaryDimensions", true);
    command(DIM_TEMP);
    CHECK(flag(app.prefs, "temporaryDimensions") != temp);
    command(DIM_TEMP);
    CHECK(flag(app.prefs, "temporaryDimensions") == temp);
    Json *pts = node(ARRAY);
    push(pts, point(v(40, 50)));
    push(pts, point(v(180, 50)));
    Json *manual = new_run(p, id(l), "hot", pts, false), *duct = new_run(p, id(l), "supply-duct", pts, true),
         *pipe = new_run(p, id(l), "cold", pts, true), *other = new_run(p, id(upper), "hot", pts, true);
    CHECK(manual && pipe && duct && other);
    drop(pts);
    set_layer_locked("hvac", true);
    changed(true);
    CHECK(count(runs) == 4 && menu_enabled(MEP_REMOVE));
    command(MEP_REMOVE);
    CHECK(count(runs) == 3 && at(runs, 0) == manual && at(runs, 1) == duct && at(runs, 2) == other);
    CHECK(!menu_enabled(MEP_REMOVE));
    set_layer_locked("hvac", false);
    update_ui();
    CHECK(menu_enabled(MEP_REMOVE));
    command(MEP_REMOVE);
    CHECK(count(runs) == 2 && at(runs, 0) == manual && at(runs, 1) == other && !menu_enabled(MEP_REMOVE));
    bool hvac = visible(p, "hvac", true);
    command(DUCT_SHOW);
    CHECK(visible(p, "hvac", true) != hvac);
    command(DUCT_SHOW);
    CHECK(visible(p, "hvac", true) == hvac);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static void cabinet_placement_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    Json *p = plan();
    const int tools[] = {CAB_BASE,   CAB_WALL,        CAB_TALL,        CAB_ISLAND, CAB_VANITY,
                         CAB_FILLER, CAB_WALL_FILLER, CAB_TALL_FILLER, CAB_SHELF,  CAB_PARTITION};
    const char *ids[] = {"cab-base",   "cab-wall",        "cab-pantry",      "cab-island",
                         "cab-vanity", "cab-filler-base", "cab-filler-wall", "cab-filler-tall",
                         "cab-shelf",  "cab-partition"};
    Json *objects = get(p, "objects");
    for (int i = 0; i < COUNT(tools); i++) {
        command(tools[i]);
        CHECK(app.tool == PLACE && app.variant == tools[i] && is(app.item, "id", ids[i]));
        place_at(v(120 * i, 240));
        Json *o = at(objects, i);
        CHECK(count(objects) == i + 1 && app.sel == o && is(o, "catalogId", ids[i]));
        CHECK(cabinet_has_fronts(o) == (i < 5) && enabled_edit(CAB_OPEN_DOORS) == (i < 5));
        CHECK(!enabled_edit(CAB_CLOSE_DRAWERS) && enabled_edit(CAB_OPEN_DRAWERS) == (i < 5));
        CHECK(enabled_edit(CAB_SET_DEFAULT) == (i < 3));
    }
    command(SELECT_TOOL);
    Json *a = at(objects, 0), *b = at(objects, 3), *shelf = at(objects, 8);
    select_one(a);
    CHECK(toggle_selection(b));
    CHECK(!enabled_edit(CAB_SET_DEFAULT) && enabled_edit(CAB_OPEN_DRAWERS));
    command(CAB_OPEN_DRAWERS);
    CHECK(flag(get(a, "props"), "openDrawers") && flag(get(b, "props"), "openDrawers"));
    CHECK(enabled_edit(CAB_CLOSE_DRAWERS) && !enabled_edit(CAB_OPEN_DRAWERS));
    int step = app.doc.current;
    command(CAB_OPEN_DRAWERS);
    CHECK(app.doc.current == step);
    command(CAB_CLOSE_DRAWERS);
    CHECK(!get(get(a, "props"), "openDrawers") && !get(get(b, "props"), "openDrawers"));
    CHECK(toggle_selection(shelf));
    CHECK(!enabled_edit(CAB_OPEN_DRAWERS) && !enabled_edit(CAB_GENERATE));
    step = app.doc.current;
    command(CAB_OPEN_DRAWERS);
    CHECK(!get(get(shelf, "props"), "openDrawers") && app.doc.current == step);
    select_one(a);
    set_layer_locked(default_layer(a), true);
    select_one(a);
    CHECK(item_locked(a) && !enabled_edit(CAB_OPEN_DRAWERS) && !enabled_edit(CAB_GENERATE));
    command(CAB_OPEN_DOORS);
    CHECK(!get(get(a, "props"), "openDoors"));
    set_layer_locked(default_layer(a), false);
    select_one(a);
    CHECK(assign_surface(p, a, "door", "paint-blue"));
    setstr(ensure(a, "props", OBJECT), "hardware", "knob");
    command(CAB_SET_DEFAULT);
    Json *d = property(settings(p), "cabinets.base");
    CHECK(is(d, "hardware", "knob") && is(get(d, "mat"), "door", "paint-blue"));
    CHECK(num(d, "width") == num(a, "width"));
    Json *upper = new_floor(p, app.level + 1, NULL, NULL);
    CHECK(upper);
    setstr(b, "levelId", id(upper));
    select_one(a);
    CHECK(toggle_selection(b) && toggle_selection(at(objects, 4)));
    CHECK(enabled_edit(CAB_GENERATE));
    command(CAB_GENERATE);
    Json *tops = get(p, "countertops");
    CHECK(count(tops) == 3 && selection_count() == 3);
    CHECK(is(at(tops, 2), "levelId", id(upper)));
    EACH (tops, i)
        CHECK(selected(at(tops, i)) && count(get(at(tops, i), "pts")) >= 4);
    Json *w = wall_add(p, level_id(), v(0, 0), v(300, 0), 6, "wall");
    command(SPLASH_DRAW);
    CHECK(app.tool == LINE_TOOL && app.variant == SPLASH_DRAW);
    CHECK(cabinet_draw(v(40, 4), v(144, 4)));
    Json *splash = at(get(p, "backsplashes"), 0);
    CHECK(app.sel == splash && is(splash, "wallId", id(w)) && num(splash, "top") > num(splash, "bottom"));
    CHECK(dist(pt(splash, "a"), v(40, 3)) < .001 && dist(pt(splash, "b"), v(144, 3)) < .001);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static int trim_default_test(HWND h) {
    inspector_change(h, 1, L"6 in");
    inspector_choose(h, 5, L"All finished rooms");
    inspector_page(h, L"Corner boards");
    inspector_change(h, 0, L"5 1/2 in");
    inspector_change(h, 1, L"1 in");
    inspector_page(h, L"Quoins");
    inspector_change(h, 0, L"14 in");
    inspector_change(h, 2, L"10 in");
    inspector_choose(h, 4, L"Mirrored");
    inspector_check(h, 5, true);
    return IDOK;
}
static int nested_trim_defaults(HWND h) {
    trim_default_test(h);
    setnum(ensure(settings(plan()), "cornerBoards", OBJECT), "width", 7.25);
    return IDOK;
}
static int molding_report_check(HWND h) {
    HWND list = GetDlgItem(h, 16);
    CHECK(ListView_GetItemCount(list) >= 1 && Header_GetItemCount(ListView_GetHeader(list)) == 7);
    report_cell(list, 0, 0, L"Base Molding");
    report_cell(list, 0, 2, L"1");
    CHECK(!child_shown(GetDlgItem(h, 18)));
    dialog_press(h, IDOK);
    return IDOK;
}
static int resize_corner_board(HWND h) {
    inspector_page(h, L"Size and position");
    inspector_change(h, 0, L"7 in");
    return IDOK;
}
static int concurrent_corner_board(HWND h) {
    resize_corner_board(h);
    setnum(at(get(plan(), "cornerTrims"), 0), "width", 8.25);
    return IDOK;
}
static int reset_corner_board(HWND h) {
    inspector_page(h, L"Size and position");
    inspector_check(h, 7, true);
    return IDOK;
}
static void corner_trim_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    app.zoom = 1;
    app.center = v(app.width * .5, app.height * .5);
    room_box(40, 40, 240, 168);
    Json *p = plan(), *tag = create(p, "roomTags", level_id());
    setpt(tag, "at", v(130, 100));
    setstr(tag, "type", "living");
    changed(true);
    CHECK(!menu_enabled(MOLD_ROOMS) && !menu_enabled(MOLD_RESET));
    select_one(room_reference(0));
    update_ui();
    CHECK(menu_enabled(MOLD_ROOMS) && menu_enabled(MOLD_RESET));
    select_one(NULL);
    int before_defaults = app.doc.current;
    expect_inspector(L"Molding Defaults", nested_trim_defaults);
    command(MOLD_DEFAULTS);
    CHECK(app.doc.current == before_defaults && num(get(settings(p), "cornerBoards"), "width") == 7.25);
    expect_inspector(L"Molding Defaults", trim_default_test);
    command(MOLD_DEFAULTS);
    Json *def = settings(p), *qdef = get(def, "quoins");
    CHECK(num(get(def, "moldings"), "baseHeight") == 6 && num(get(def, "cornerBoards"), "width") == 5.5);
    CHECK(num(qdef, "blockHeight") == 10 && is(qdef, "style", "mirrored") && flag(qdef, "swap"));
    V preview[6], saved[6];
    command(TRIM_BOARD);
    CHECK(corner_tool() && app.variant == TRIM_BOARD);
    app.zoom = 2;
    CHECK(!corner_preview(v(13, 37), preview));
    app.zoom = .5;
    CHECK(corner_preview(v(13, 37), preview));
    app.zoom = 1;
    CHECK(dist(preview[1], v(37, 37)) < .001 && fabs(dist(preview[0], preview[1]) - 5.5) < .001);
    CHECK(!corner_preview(v(130, 100), preview));
    canvas_click(36, 36, 0);
    Json *rows = get(p, "cornerTrims"), *a = at(rows, 0);
    CHECK(count(rows) == 1 && app.sel == a && flag(a, "exterior") && is(a, "kind", "board"));
    CHECK(app.corner_hover && corner_outline(p, a, &app.faces, saved));
    for (int i = 0; i < 6; i++)
        CHECK(dist(preview[i], saved[i]) < .001);
    SendMessageW(app.canvas, WM_MOUSELEAVE, 0, 0);
    CHECK(!app.corner_hover);
    int step = app.doc.current;
    canvas_click(37, 37, 0);
    CHECK(step == app.doc.current && app.sel == a && count(rows) == 1);
    command(TRIM_BOARDS);
    CHECK(count(rows) == 4);
    a = at(rows, 0);
    step = app.doc.current;
    expect_inspector(L"Corner Board Specification", concurrent_corner_board);
    CHECK(corner_specification(a));
    CHECK(app.doc.current == step && num(a, "width") == 8.25);
    expect_inspector(L"Corner Board Specification", resize_corner_board);
    CHECK(corner_specification(a));
    CHECK(app.doc.current == step + 1 && num(a, "width") == 7);
    CHECK(!get(a, "top") && !get(a, "bottom") && !get(a, "autoTop") && !get(a, "autoBottom"));
    expect_inspector(L"Corner Board Specification", reset_corner_board);
    CHECK(corner_specification(a));
    CHECK(app.doc.current == step + 2 && !get(a, "width") && !get(a, "reset"));
    command(TRIM_QUOIN);
    CHECK(corner_tool() && corner_preview(v(42, 42), preview));
    CHECK(fabs(dist(preview[0], preview[1]) - 14) < .001);
    canvas_click(43, 43, 0);
    Json *b = at(rows, 4);
    CHECK(count(rows) == 5 && app.sel == b && !flag(b, "exterior") && is(b, "kind", "quoin"));
    set_layer_locked("corner-trim", true);
    update_ui();
    CHECK(!menu_enabled(TRIM_BOARDS) && !menu_enabled(TRIM_QUOINS) && !corner_preview(v(37, 37), preview));
    canvas_click(37, 37, 0);
    command(TRIM_QUOINS);
    CHECK(count(rows) == 5);
    set_layer_locked("corner-trim", false);
    command(TRIM_QUOINS);
    CHECK(count(rows) == 9);
    for (int i = 5; i < 9; i++)
        CHECK(flag(at(rows, i), "exterior") && is(at(rows, i), "kind", "quoin"));
    expect_step((DialogStep){210, L"Molding Report", NULL, molding_report_check});
    command(MOLD_REPORT);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static int selected_schedule;
static int check_schedule_choice(HWND h) {
    HWND combo = GetDlgItem(h, 10), list = GetDlgItem(h, 16);
    Json *defs = get(app.lib.data, "schedules");
    CHECK(ComboBox_GetCount(combo) == count(defs));
    CHECK(ComboBox_GetCurSel(combo) == selected_schedule);
    CHECK(Header_GetItemCount(ListView_GetHeader(list)) >= 2);
    if (is(at(defs, selected_schedule), "id", "electrical-schedule"))
        CHECK(ListView_GetItemCount(list) >= 3);
    dialog_press(h, IDOK);
    return IDOK;
}
static void electrical_placement_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    app.zoom = 1;
    app.center = v(app.width * .5, app.height * .5);
    int old_mode = app.lights_mode;
    Json *p = plan();
    room_box(0, 0, 240, 168);
    room_box(300, 0, 240, 168);
    Json *walls = get(p, "walls"), *objects = get(p, "objects"), *wires = get(p, "wires");
    for (int i = 0; i < 2; i++) {
        Json *tag = create(p, "roomTags", level_id());
        setpt(tag, "at", v(120 + 300 * i, 84));
        setstr(tag, "type", "bedroom");
        Json *op = create(p, "openings", NULL);
        setstr(op, "wallId", id(at(walls, i * 4)));
        setstr(op, "kind", "door");
        setnum(op, "width", 36);
        setnum(op, "height", 80);
        setnum(op, "offset", 54);
    }
    changed(true);
    CHECK(app.faces.n == 2 && menu_enabled(EL_AUTO_OUTLET));
    command(EL_AUTO_OUTLET);
    CHECK(app.tool == SELECT_TOOL && app.variant == EL_AUTO_OUTLET);
    CHECK((GetMenuState(GetMenu(app.main), EL_AUTO_OUTLET, MF_BYCOMMAND) & MF_CHECKED) != 0);
    canvas_click(120, 96, 0);
    int n = count(objects);
    CHECK(n == 6);
    EACH (objects, i)
        CHECK(is(at(objects, i), "catalogId", "el-outlet-duplex") && num(at(objects, i), "x") < 241);
    set_layer_locked("electrical", true);
    update_ui();
    CHECK(!menu_enabled(EL_AUTO_LIGHT) && !menu_enabled(EL_FLOOR_OUTLETS) && !menu_enabled(EL_AUTO_OUTLET));
    canvas_click(420, 90, 0);
    command(EL_FLOOR_OUTLETS);
    CHECK(count(objects) == n && !device_at(p, floor_data(), &app.faces, v(454, 6), EL_220, NULL, true));
    set_layer_locked("electrical", false);
    command(EL_GFCI);
    CHECK(app.variant == EL_GFCI && app.item == electrical_slot(p, "outletGfci"));
    canvas_click(410, 5, 0);
    CHECK(count(objects) == n + 1 && is(app.sel, "catalogId", "el-outlet-gfci"));
    CHECK(enabled_edit(EL_TO_110) && !enabled_edit(EL_TO_GFCI));
    command(EL_TO_110);
    CHECK(is(app.sel, "catalogId", "el-outlet-duplex"));
    command(EL_TO_GFCI);
    CHECK(is(app.sel, "catalogId", "el-outlet-gfci"));
    command(EL_220);
    CHECK(app.variant == EL_220 && app.item == electrical_slot(p, "outlet220"));
    canvas_click(470, 5, 0);
    CHECK(count(objects) == n + 2 && is(app.sel, "catalogId", "el-outlet-range"));
    command(SELECT_TOOL);
    select_one(room_reference(room_at(&app.faces, v(120, 96))));
    set_layer_locked("electrical-wiring", true);
    command(EL_AUTO_LIGHT);
    CHECK(count(objects) == n + 3 && count(wires) == 0);
    Json *a = at(objects, n + 2);
    CHECK(has_lights(a) && num(a, "x") < 241);
    set_layer_locked("electrical-wiring", false);
    select_one(room_reference(room_at(&app.faces, v(420, 96))));
    command(EL_AUTO_LIGHT);
    CHECK(count(objects) == n + 5 && count(wires) == 1 && wiring_available());
    Json *b = at(objects, n + 3);
    CHECK(has_lights(b) && num(b, "x") > 300);
    select_one(NULL);
    command(EL_ON);
    CHECK(light_state(p, a, NULL) && light_state(p, b, NULL) && interior_lights(p, app.view));
    set_object_layer(p, b, "text");
    set_layer_locked("text", true);
    command(EL_OFF);
    CHECK(!light_state(p, a, NULL) && light_state(p, b, NULL));
    set_layer_locked("text", false);
    int before = app.doc.current;
    command(EL_MASTER);
    CHECK(!interior_lights(p, app.view) && app.doc.current == before);
    command(EL_MASTER);
    CHECK(interior_lights(p, app.view) && app.doc.current == before);
    app.lights_mode = old_mode;
    const int cmds[] = {SCHEDULES, SCHED_DOOR, SCHED_WINDOW, SCHED_FINISH, SCHED_WALL, SCHED_NOTE, EL_SCHEDULE};
    const char *keys[] = {"door-schedule", "door-schedule", "window-schedule",    "room-finish-schedule",
                          "wall-schedule", "note-schedule", "electrical-schedule"};
    for (int i = 0; i < COUNT(cmds); i++) {
        Json *defs = get(app.lib.data, "schedules");
        selected_schedule = -1;
        EACH (defs, j)
            if (is(at(defs, j), "id", keys[i]))
                selected_schedule = j;
        CHECK(selected_schedule >= 0);
        expect_step((DialogStep){210, L"Schedules", NULL, check_schedule_choice});
        command(cmds[i]);
        check_ui_idle();
    }
    CHECK(app.doc.current == before);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static int centerline_options(HWND h) {
    inspector_page(h, L"Placement");
    inspector_change(h, 0, L"36 in");
    inspector_check(h, 3, true);
    inspector_page(h, L"Locate - centerline");
    check_combo_value(h, 0, L"None");
    inspector_choose(h, 0, L"Surfaces");
    inspector_check(h, 5, true);
    inspector_check(h, 7, true);
    return IDOK;
}
static int survey_marker_test(HWND h) {
    inspector_change(h, 0, L"EL");
    inspector_page(h, L"Symbol");
    inspector_change(h, 0, L"12.25");
    inspector_choose(h, 1, L"Level");
    inspector_change(h, 2, L"42 in");
    return IDOK;
}
static void cad_chain_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    app.zoom = 1;
    app.center = v(app.width * .5, app.height * .5);
    Json *p = plan(), *shapes = get(p, "cadShapes");
    Json *a = test_cad_segment(v(120, 60), v(240, 60)), *b = test_cad_segment(v(60, 60), v(120, 60)),
         *c = test_cad_segment(v(240, 168), v(240, 60)), *d = test_cad_segment(v(60, 168), v(240, 168)),
         *e = test_cad_segment(v(60, 168), v(60, 60)), *f = test_cad_segment(v(400, 60), v(480, 60));
    changed(true);
    command(CAD_PICK);
    CHECK(app.variant == CAD_PICK);
    canvas_click(186, 60, 0);
    CHECK(app.sel == a && app.tool == SELECT_TOOL && !app.variant);
    CHECK(toggle_selection(c) && enabled_edit(CAD_LINE_ARC));
    command(CAD_LINE_ARC);
    CHECK(is(a, "kind", "arc") && is(c, "kind", "arc") && count(get(a, "pts")) == 3);
    CHECK(dist(xy(at(get(a, "pts"), 1)), v(180, 36)) < .001);
    command(CAD_LINE_ARC);
    CHECK(is(a, "kind", "line") && is(c, "kind", "line"));
    CHECK(toggle_selection(f) && toggle_selection(b) && toggle_selection(e) && toggle_selection(d));
    CHECK(enabled_edit(CAD_JOIN_CHAINS));
    command(CAD_JOIN_CHAINS);
    Json *line = app.sel, *pts = get(line, "pts");
    CHECK(count(shapes) == 2 && at(shapes, 0) == f && selection_count() == 1);
    CHECK(is(line, "kind", "polyline") && flag(line, "closed") && count(pts) == 4);
    CHECK(fabs(cad_length(line) - 576) < .001);
    setstr(line, "fill", "solid");
    command(CAD_CLOSE);
    CHECK(!flag(line, "closed") && !get(line, "fill"));
    command(CAD_CLOSE);
    CHECK(flag(line, "closed"));
    V u = xy(at(pts, 3)), w = xy(at(pts, 0));
    push(pts, point(u));
    push(pts, point(mul(add(u, w), .5)));
    CHECK(enabled_edit(CAD_SIMPLIFY));
    command(CAD_SIMPLIFY);
    CHECK(count(get(line, "pts")) == 4 && fabs(cad_length(line) - 576) < .001);
    command(CAD_ARC_FREE);
    CHECK(app.tool == ARC_TOOL && cad_arc_mode() == CAD_ARC_FREE);
    SendMessageW(app.canvas, WM_LBUTTONDOWN, MK_LBUTTON, MAKELPARAM(150, 350));
    for (int i = 1; i <= 20; i++) {
        double angle = PI * i / 20;
        SendMessageW(app.canvas, WM_MOUSEMOVE, MK_LBUTTON,
                     MAKELPARAM((int)round(250 - 100 * cos(angle)), (int)round(350 - 100 * sin(angle))));
    }
    SendMessageW(app.canvas, WM_LBUTTONUP, 0, MAKELPARAM(350, 350));
    Json *arc = at(shapes, 2);
    CHECK(count(shapes) == 3 && is(arc, "kind", "arc") && fabs(cad_length(arc) - 100 * PI) < 10);
    expect_inspector(L"Annotation Specification", survey_marker_test);
    command(NOTE_MARK);
    canvas_click(320, 180, 0);
    Json *mark = at(get(p, "annotations"), 0);
    CHECK(is(mark, "kind", "marker") && is(mark, "style", "level") && is(mark, "text", "EL") &&
          is(mark, "lower", "12.25") && num(mark, "length") == 42);
    expect_inspector(L"Dimension Defaults", centerline_options);
    command(DIM_DEFAULTS);
    Json *style = get(settings(p), "dimStyle");
    CHECK(num(style, "reach") == 36);
    room_box(20, 420, 480, 200);
    CHECK(wall_add(p, level_id(), v(120, 420), v(120, 620), 6, "wall"));
    CHECK(wall_add(p, level_id(), v(240, 420), v(240, 620), 6, "wall"));
    changed(true);
    command(DIM_CENTERLINE);
    CHECK(app.tool == DIMENSION && app.variant == DIM_CENTERLINE);
    CHECK(dim_draw(v(70, 520), v(300, 520)));
    Json *dim = at(get(p, "dimensions"), 0);
    CHECK(is(dim, "tool", "centerline") && is(dim, "kind", "horizontal"));
    int centers = 0;
    Json *exts = get(dim, "exts");
    EACH (exts, i)
        if (flag(at(exts, i), "center"))
            centers++;
    CHECK(centers == 2);
    CHECK(fabs(num(get(dim, "a"), "x") - 120) < .001);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static int copy_paint_definition(HWND h) {
    inspector_page(h, L"General");
    check_control_text(h, 300, L"Red (copy)");
    inspector_change(h, 0, L"Trim wash");
    inspector_change(h, 2, L"#FF8866");
    return IDOK;
}
static int edit_paint_definition(HWND h) {
    inspector_page(h, L"General");
    check_control_text(h, 300, L"Trim wash");
    inspector_change(h, 0, L"Porch wash");
    return IDOK;
}
static LRESULT CALLBACK change_active_paint(HWND h, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR id0,
                                            DWORD_PTR data) {
    if (msg != WM_SETTEXT)
        return DefSubclassProc(h, msg, wp, lp);
    CHECK(RemoveWindowSubclass(h, change_active_paint, id0));
    LRESULT result = DefSubclassProc(h, msg, wp, lp);
    setstr((Json *)data, "material", "paint-red");
    browser_refresh(P_MATERIALS, false);
    return result;
}
static int cancel_generator(HWND h) {
    inspector_page(h, L"General");
    inspector_choose(h, 0, L"Buff brick");
    inspector_change(h, 1, L"Never kept");
    return IDCANCEL;
}
static int make_garden_brick(HWND h) {
    inspector_page(h, L"General");
    inspector_choose(h, 0, L"Flemish bond brick");
    check_control_text(h, 301, L"Flemish bond brick");
    inspector_change(h, 1, L"Garden brick");
    inspector_change(h, 7, L"42");
    inspector_page(h, L"Size");
    inspector_change(h, 0, L"8 in");
    inspector_change(h, 1, L"2 1/2 in");
    inspector_change(h, 3, L"1/2 in");
    inspector_page(h, L"Output");
    inspector_choose(h, 0, L"256 pixels");
    inspector_choose(h, 1, L"Selected walls, both sides");
    inspector_check(h, 2, true);
    return IDOK;
}
static int make_garden_ledge(HWND h) {
    inspector_page(h, L"General");
    check_control_text(h, 301, L"Garden brick");
    inspector_choose(h, 2, L"Ledge stone");
    inspector_page(h, L"Output");
    inspector_choose(h, 1, L"Keep it in the plan only");
    return IDOK;
}
static int make_plank_floor(HWND h) {
    inspector_page(h, L"General");
    inspector_choose(h, 0, L"Oak herringbone");
    inspector_page(h, L"Output");
    inspector_choose(h, 0, L"256 pixels");
    inspector_choose(h, 1, L"Paint with this material");
    return IDOK;
}
static void check_wall_sides(Json *wall, const char *key) {
    const char *sides[] = {"left", "right"};
    for (int i = 0; i < 2; i++) {
        char slot[256];
        snprintf(slot, sizeof slot, "%s:%s", id(wall), sides[i]);
        CHECK(is(get(plan(), "materials"), slot, key));
    }
}
/* Undo and reopening may reorder the plan's own fields. */
static uint64_t finish_stamp(void) {
    const char *parts[] = {"walls", "customMaterials", "textures", "materials"};
    uint64_t stamp = (uint64_t)plan()->n;
    for (int i = 0; i < COUNT(parts); i++)
        stamp = json_stamp(stamp, get(plan(), parts[i]));
    return stamp;
}
static void material_generator_commands(const wchar_t *dir) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    Json *prior = copy(get(app.prefs, "materials")), *library = copy(app.catalog);
    wall_add(plan(), level_id(), v(0, 0), v(144, 0), 6, "wall");
    changed(true);
    int catalog = count(get(app.catalog, "customMaterials"));
    int step = app.doc.current;
    uint64_t before = finish_stamp();
    select_one(at(get(plan(), "walls"), 0));
    /* Closing either dialog leaves the plan alone. */
    expect_step((DialogStep){206, L"Material Generator", NULL, NULL});
    command(command_id("materials.generator"));
    expect_choice(L"Material Generator", L"Masonry and Stone");
    expect_inspector(L"Material Generator: Masonry and Stone", cancel_generator);
    command(command_id("materials.generator"));
    check_ui_idle();
    CHECK(finish_stamp() == before && !step_count);
    expect_choice(L"Material Generator", L"Masonry and Stone");
    expect_inspector(L"Material Generator: Masonry and Stone", make_garden_brick);
    command(command_id("materials.generator"));
    Json *made = at(get(plan(), "customMaterials"), 0), *set = get(made, "generator");
    CHECK(count(get(plan(), "customMaterials")) == 1 && count(get(plan(), "textures")) == 1);
    CHECK(is(made, "name", "Garden brick") && is(set, "layout", "flemish") && num(set, "seed") == 42);
    CHECK(num(set, "length") == 8 && num(set, "width") == 2.5 && num(set, "joint") == 0.5);
    char key[128];
    snprintf(key, sizeof key, "%s", id(made));
    check_wall_sides(at(get(plan(), "walls"), 0), key);
    CHECK(count(get(app.catalog, "customMaterials")) == catalog + 1 && app.doc.current == step + 1);
    Json *picture = at(get(plan(), "textures"), 0);
    CHECK(!strncmp(text(picture, "dataUrl"), "data:image/", 11) &&
          !strncmp(text(picture, "reliefUrl"), "data:image/", 11));
    size_t bytes = strlen(text(picture, "dataUrl")) + strlen(text(picture, "reliefUrl"));
    CHECK(bytes > 4096 && bytes < 1 << 20);
    uint64_t after = finish_stamp();
    /* The material, its picture and both wall sides are one step. */
    command(UNDO);
    CHECK(finish_stamp() == before);
    command(REDO);
    CHECK(finish_stamp() == after);
    wchar_t file[MAX_PATH];
    swprintf(file, COUNT(file), L"%ls\\Generated finish.house", dir);
    expect_file(true, L"house", file);
    command(SAVE_AS);
    CHECK(!dirty(&app.doc));
    command(NEW_PLAN);
    CHECK(!count(get(plan(), "customMaterials")));
    expect_file(false, L"house", file);
    command(OPEN_PLAN);
    CHECK(!dirty(&app.doc) && finish_stamp() == after);
    /* Reopened settings can be edited, and the new picture takes the place
       of the old one. */
    expect_choice(L"Material Generator", L"Edit: Garden brick");
    expect_inspector(L"Material Generator: Masonry and Stone", make_garden_ledge);
    command(command_id("materials.generator"));
    made = at(get(plan(), "customMaterials"), 0);
    CHECK(count(get(plan(), "customMaterials")) == 1 && count(get(plan(), "textures")) == 1);
    CHECK(!strcmp(id(made), key) && is(get(made, "generator"), "layout", "ledge"));
    check_wall_sides(at(get(plan(), "walls"), 0), key);
    CHECK(finish_stamp() != after);
    command(UNDO);
    CHECK(finish_stamp() == after);
    /* A copied wall brings the picture, relief and settings along. */
    clear_clipboard();
    select_one(at(get(plan(), "walls"), 0));
    command(COPY_ITEM);
    command(NEW_PLAN);
    CHECK(paste_selection(v(0, 0)));
    changed(true);
    CHECK(count(get(plan(), "walls")) == 1 && count(get(plan(), "textures")) == 1);
    made = at(get(plan(), "customMaterials"), 0);
    CHECK(count(get(plan(), "customMaterials")) == 1 && is(get(made, "generator"), "layout", "flemish"));
    CHECK(*text(at(get(plan(), "textures"), 0), "reliefUrl"));
    check_wall_sides(at(get(plan(), "walls"), 0), id(made));
    /* With nothing selected, the new material can go to the painter. */
    select_one(NULL);
    expect_choice(L"Material Generator", L"Wood");
    expect_inspector(L"Material Generator: Wood", make_plank_floor);
    command(command_id("materials.generator"));
    CHECK(paint_current() && is(get(paint_current(), "generator"), "layout", "herringbone"));
    CHECK(count(get(plan(), "customMaterials")) == 2 && count(get(plan(), "textures")) == 2);
    command(SELECT_TOOL);
    clear_clipboard();
    if (prior)
        put(app.prefs, "materials", prior);
    else
        unset(app.prefs, "materials");
    preferences_save();
    drop(app.catalog);
    app.catalog = library;
    refresh();
    CHECK(DeleteFileW(app.catalog_path) && DeleteFileW(file));
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static void painter_scope_commands(const wchar_t *dir) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    Json *prior = copy(get(app.prefs, "materials"));
    unset(app.prefs, "materials");
    Json *p = plan();
    room_box(0, 0, 240, 168);
    room_box(300, 0, 240, 168);
    changed(true);
    Json *red = catalog_material(p, "paint-red");
    paint_activate(red);
    Json *opts = get(app.prefs, "materials");
    CHECK(enabled_edit(MAT_DUPLICATE) && paint_current() == red);
    command(MAT_RESTORE);
    CHECK(!enabled_edit(MAT_DUPLICATE) && !paint_current());
    command(MAT_RESTORE);
    CHECK(paint_current() == red && count(get(opts, "recent")) == 1);
    /* Alt switches to picking one surface. Exercise both states explicitly
       on this thread so a physical key cannot select a different paint scope. */
    BYTE saved[256], keys[256] = {0};
    CHECK(GetKeyboardState(saved) && SetKeyboardState(keys));
    V wall = v(70, 2);
    paint_motion(wall, v(70, 2));
    CHECK(paint_preview() && paint_preview()->n == 1);
    command(MAT_OBJECT);
    CHECK(is(opts, "scope", "object") && paint_preview() && paint_preview()->n >= 1);
    command(MAT_MATCH);
    CHECK(!flag(opts, "match") && paint_preview() && paint_preview()->n >= 2);
    command(MAT_ROOM);
    CHECK(is(opts, "scope", "room") && paint_preview() && paint_preview()->n == 4);
    command(MAT_FLOOR);
    CHECK(is(opts, "scope", "floor") && paint_preview() && paint_preview()->n >= 8);
    keys[VK_MENU] = 128;
    CHECK(SetKeyboardState(keys));
    paint_motion(wall, wall);
    CHECK(paint_preview() && paint_preview()->n == 1);
    keys[VK_MENU] = 0;
    CHECK(SetKeyboardState(keys));
    paint_motion(wall, wall);
    CHECK(paint_preview() && paint_preview()->n >= 8);
    CHECK(SetKeyboardState(saved));
    command(MAT_EDIT);
    CHECK(app.variant == PAINT_EDIT && app.tool == PAINT_TOOL);
    command(MAT_ROOM);
    CHECK(is(opts, "adjustScope", "room") && is(opts, "scope", "floor") && app.variant == PAINT_EDIT);
    CHECK(!enabled_edit(MAT_DUPLICATE));
    paint_activate(red);
    command(MAT_COMPONENT);
    expect_inspector(L"Define Material", copy_paint_definition);
    command(MAT_DUPLICATE);
    CHECK(is(paint_current(), "name", "Trim wash") && is(paint_current(), "basedOn", "paint-red"));
    CHECK(count(get(p, "customMaterials")) == 1);
    panel(P_MATERIALS);
    HWND h = browser_control(P_MATERIALS, 0);
    CHECK(h && GetDlgItem(h, 15));
    check_control_text(h, 15, L"Edit...");
    CHECK(SetWindowSubclass(GetDlgItem(h, 12), change_active_paint, 458, (DWORD_PTR)opts));
    browser_refresh(P_MATERIALS, true);
    CHECK(paint_current() == red);
    check_control_text(h, 15, L"Copy...");
    setstr(opts, "material", id(at(get(p, "customMaterials"), 0)));
    browser_refresh(P_MATERIALS, false);
    check_control_text(h, 15, L"Edit...");
    expect_inspector(L"Define Material", edit_paint_definition);
    dialog_press(h, 15);
    CHECK(count(get(p, "customMaterials")) == 1 && is(paint_current(), "name", "Porch wash"));
    dialog_press(h, 23);
    CHECK(!paint_current() && !IsWindowEnabled(GetDlgItem(h, 15)));
    dialog_press(h, 23);
    CHECK(is(paint_current(), "name", "Porch wash"));
    panel_close(P_MATERIALS);
    command(MAT_BLEND);
    CHECK(flag(opts, "blend"));
    V floors[] = {v(60, 86), v(370, 86)};
    for (int i = 0; i < 2; i++) {
        PaintHit hit;
        CHECK(paint_at(floors[i], &hit) && SAME(hit.slot, "floor"));
        CHECK(paint_click(floors[i]));
        CHECK(paint_at(floors[i], &hit));
        Json *mat = shown_material(p, hit);
        CHECK(is(mat, "category", "Blended") && is(mat, "basedOn", "floor-oak"));
        CHECK(!_stricmp(text(mat, "tint"), "#ff8866"));
        CHECK(count(get(p, "customMaterials")) == 2);
    }
    command(MAT_BLEND);
    CHECK(!flag(opts, "blend"));
    wchar_t path[1024];
    swprintf(path, COUNT(path), L"%ls\\unused-finish.svg", dir);
    CHECK(save_bytes(path, "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"16\" height=\"16\"><rect "
                           "width=\"16\" height=\"16\" fill=\"red\"/></svg>"));
    Json *tex = create(p, "textures", NULL);
    uint32_t average;
    CHECK(import_picture(path, tex, 1024, &average) && DeleteFileW(path));
    changed(true);
    int step = app.doc.current;
    expect_prompt(L"Plan Materials", L"Remove 1 unused texture", IDCANCEL);
    command(MAT_PURGE);
    CHECK(app.doc.current == step && count(get(p, "textures")) == 1);
    expect_prompt(L"Plan Materials", L"Remove 1 unused texture", IDOK);
    command(MAT_PURGE);
    CHECK(app.doc.current == step + 1 && !count(get(p, "textures")));
    command(UNDO);
    CHECK(count(get(plan(), "textures")) == 1);
    command(REDO);
    CHECK(!count(get(plan(), "textures")) && count(get(plan(), "customMaterials")) == 2);
    command(SELECT_TOOL);
    if (prior)
        put(app.prefs, "materials", prior);
    else
        unset(app.prefs, "materials");
    preferences_save();
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static int import_only_defaults(HWND h) {
    wchar_t label[160];
    CHECK(GetDlgItemTextW(h, 300, label, COUNT(label)) && wcsstr(label, L"Metric") &&
          wcsstr(label, L"keeps its units"));
    inspector_check(h, 4, true);
    inspector_check(h, 5, false);
    inspector_check(h, 6, false);
    return IDOK;
}
static int import_all_defaults(HWND h) {
    inspector_check(h, 4, true);
    inspector_check(h, 5, true);
    inspector_check(h, 6, true);
    return IDOK;
}
static void import_defaults_commands(const wchar_t *dir) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    Json *p = plan(), *s = settings(p);
    CHECK(is(p, "units", "imperial"));
    Json *original = app.templates;
    app.templates = node(OBJECT);
    setnum(s, "ceilingHeight", 124);
    room_box(15, 15, 144, 192);
    Json *wall = at(get(p, "walls"), 0);
    Json *local_type = find_id(get(p, "wallTypes"), "interior-4");
    CHECK(apply_wall_type(p, wall, local_type));
    setstr(s, "interiorWallType", "interior-4");
    setstr(s, "exteriorWallType", "stone-8");
    changed(true);
    uint64_t before = json_stamp(0, p), display = json_stamp(0, get(s, "unitDisplay")),
             house = json_stamp(0, get(p, "walls"));
    int step = app.doc.current;
    expect_prompt(L"Save My Defaults", L"Save My Defaults for U.S.", IDCANCEL);
    command(SAVE_DEFAULTS);
    CHECK(!get(app.templates, "imperial"));
    expect_prompt(L"Save My Defaults", L"Save My Defaults for U.S.", IDOK);
    command(SAVE_DEFAULTS);
    CHECK(num(property(app.templates, "imperial.settings"), "ceilingHeight") == 124);
    Json *saved = read_plan(app.templates_path);
    CHECK(num(property(saved, "imperial.settings"), "ceilingHeight") == 124 &&
          !get(get(saved, "imperial"), "walls"));
    drop(saved);
    expect_prompt(L"Save My Defaults", L"Replace My Defaults", IDCANCEL);
    command(SAVE_DEFAULTS);
    CHECK(app.doc.current == step && json_stamp(0, p) == before);
    wchar_t path[1024];
    swprintf(path, COUNT(path), L"%ls\\import-defaults.house", dir);
    Json *src = copy(get(find_id(get(app.lib.data, "templates"), "blank-metric"), "plan"));
    Json *types = get(src, "wallTypes");
    Json *outer = find_id(types, "m-weatherboard-200"), *inner = find_id(types, "m-interior-100");
    CHECK(outer && inner);
    setstr(outer, "id", "siding-6");
    setstr(outer, "name", "Other siding");
    setstr(inner, "name", text(local_type, "name"));
    put(inner, "layers", copy(get(local_type, "layers")));
    setnum(inner, "main", num(local_type, "main"));
    setstr(inner, "description", "Shared interior wall");
    setstr(settings(src), "exteriorWallType", "siding-6");
    setnum(settings(src), "ceilingHeight", 132);
    Json *layer = at(get(src, "layerSets"), 0);
    setstr(layer, "name", "Shared view");
    int sets = count(get(p, "layerSets"));
    CHECK(save_bounded_json(path, src, LIMIT));
    drop(src);
    expect_file(false, L"house", NULL);
    command(IMPORT_DEFAULTS);
    expect_file(false, L"house", path);
    expect_inspector(L"Import Settings", NULL);
    command(IMPORT_DEFAULTS);
    CHECK(app.doc.current == step && json_stamp(0, p) == before);
    expect_file(false, L"house", path);
    expect_inspector(L"Import Settings", import_only_defaults);
    command(IMPORT_DEFAULTS);
    CHECK(app.doc.current == step + 1 && num(s, "ceilingHeight") == 132);
    CHECK(is(s, "exteriorWallType", "stone-8") && is(s, "interiorWallType", "interior-4"));
    CHECK(json_stamp(0, get(s, "unitDisplay")) == display && is(p, "units", "imperial"));
    CHECK(count(get(p, "layerSets")) == sets && json_stamp(0, get(p, "walls")) == house);
    command(UNDO);
    CHECK(num(settings(plan()), "ceilingHeight") == 124);
    expect_file(false, L"house", path);
    expect_inspector(L"Import Settings", import_all_defaults);
    command(IMPORT_DEFAULTS);
    p = plan();
    s = settings(p);
    CHECK(is(s, "interiorWallType", "interior-4") && !is(s, "exteriorWallType", "siding-6"));
    CHECK(is(find_id(get(p, "wallTypes"), text(s, "exteriorWallType")), "name", "Other siding"));
    CHECK(count(get(p, "layerSets")) == sets + 1 && is(at(get(p, "layerSets"), sets), "name", "Shared view"));
    CHECK(json_stamp(0, get(s, "unitDisplay")) == display && is(p, "units", "imperial"));
    CHECK(is(at(get(p, "walls"), 0), "typeId", "interior-4"));
    CHECK(is(find_id(get(p, "wallTypes"), "interior-4"), "description", "Shared interior wall"));
    command(UNDO);
    CHECK(num(settings(plan()), "ceilingHeight") == 124 && count(get(plan(), "layerSets")) == sets + 1);
    command(REDO);
    CHECK(num(settings(plan()), "ceilingHeight") == 132);
    CHECK(DeleteFileW(path) && DeleteFileW(app.templates_path));
    drop(app.templates);
    app.templates = original;
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static void manage_estimate_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    expect_prompt(L"Materials List Management", L"No saved lists", IDOK);
    command(COST_MANAGE);
    CHECK(!workspace_find(ESTIMATE));
    room_box(0, 0, 216, 132);
    changed(true);
    command(ESTIMATE);
    HWND list = workspace_find(ESTIMATE);
    CHECK(list && workspace_active() == list);
    CHECK(menu_enabled(COST_REPORT) && menu_enabled(COST_PULL) && menu_enabled(COST_PUSH));
    expect_inspector(L"Generate Report", name_report);
    command(COST_REPORT);
    Json *lists = get(plan(), "materialsLists");
    CHECK(count(lists) == 1 && is(at(lists, 0), "kind", "report"));
    CHECK(!menu_enabled(COST_REPORT) && !menu_enabled(COST_PULL) && menu_enabled(COST_PUSH));
    workspace_close(list);
    expect_choice(L"Materials List Management", L"Bid");
    expect_choice(L"Saved List", L"Rename");
    expect_inspector(L"Rename List", copy_bid);
    expect_choice(L"Materials List Management", L"Room estimate copy");
    expect_choice(L"Saved List", L"Open");
    command(COST_MANAGE);
    list = workspace_find(ESTIMATE);
    CHECK(list && workspace_active() == list && is(at(lists, 0), "name", "Room estimate copy"));
    CHECK(!menu_enabled(COST_REPORT) && !menu_enabled(COST_PULL) && menu_enabled(COST_PUSH));
    expect_choice(L"Calculate Materials", L"All floors");
    dialog_press(list, 11);
    CHECK(menu_enabled(COST_REPORT) && menu_enabled(COST_PULL) && menu_enabled(COST_PUSH));
    expect_choice(L"Materials List Management", L"Room estimate copy");
    expect_choice(L"Saved List", L"Open");
    command(COST_MANAGE);
    CHECK(!menu_enabled(COST_REPORT) && !menu_enabled(COST_PULL));
    expect_choice(L"Materials List Management", L"Room estimate copy");
    expect_choice(L"Saved List", L"Delete");
    expect_prompt(L"Materials", L"Delete this saved list", IDYES);
    expect_prompt(L"Materials List Management", L"No saved lists", IDOK);
    command(COST_MANAGE);
    CHECK(!count(lists) && menu_enabled(COST_REPORT) && menu_enabled(COST_PULL));
    workspace_close(list);
    command(UNDO);
    CHECK(is(at(get(plan(), "materialsLists"), 0), "name", "Room estimate copy"));
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static int small_sheet(HWND h) {
    int ok = page_info(h);
    inspector_choose(h, 6, L"A3");
    inspector_choose(h, 7, L"Portrait");
    return ok;
}
static int check_current_page_pdf(HWND h) {
    inspector_page(h, L"Output");
    check_combo_value(h, 0, L"Current page");
    render_diagram(h);
    return IDCANCEL;
}
static int title_info(HWND h) {
    inspector_page(h, L"Project");
    inspector_change(h, 0, L"Page template test");
    return IDOK;
}
static LRESULT CALLBACK close_sheet_during_redraw(HWND h, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR id, DWORD_PTR data) {
    if (msg == LB_RESETCONTENT) {
        RemoveWindowSubclass(h, close_sheet_during_redraw, id);
        *(bool *)data = true;
        workspace_close(GetParent(h));
        return 0;
    }
    return DefSubclassProc(h, msg, wp, lp);
}

static void close_sheet_in_prompt(void) {
    HWND owner = workspace_find(SHEETS);
    CHECK(owner && !GetWindowLongPtrW(owner, DWLP_USER));
    CHECK(!choose_sheet_layer(0, NULL));
    workspace_close(owner);
    CHECK(!workspace_find(SHEETS));
}

static void edit_sheet_in_prompt(void) {
    setstr(page(0), "name", "More recent change");
}

static void layout_page_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    const int needs_sheets[] = {LY_COPY,     LY_DELETE, LY_RENUMBER, LY_UPDATE, LY_LIVE,     LY_PLOTS,
                                LY_REVISION, LY_PREV,   LY_NEXT,     PDF_FILE,  LY_SHEET_PDF};
    for (int i = 0; i < COUNT(needs_sheets); i++)
        CHECK(!menu_enabled(needs_sheets[i]));
    CHECK(!menu_enabled(LY_UP) && !menu_enabled(LY_DOWN) && menu_enabled(LY_BEFORE));
    command(PDF_FILE);
    command(LY_SHEET_PDF);
    CHECK(!workspace_find(SHEETS) && !dirty(&app.doc));
    command(LY_MASTER);
    HWND h = workspace_find(SHEETS);
    CHECK(h && workspace_active() == h && !page(0));
    MSG start;
    CHECK(PeekMessageW(&start, h, WM_APP + 42, WM_APP + 42, PM_REMOVE));
    DispatchMessageW(&start);
    HWND list = GetDlgItem(h, 10);
    CHECK(ListBox_GetCurSel(list) == 0 && !IsWindowEnabled(GetDlgItem(h, 14)));
    expect_inspector(L"Title Block", title_info);
    command(LY_PAGE_INFO);
    CHECK(!page(0) && is(property(plan(), "layout.titleBlock"), "project", "Page template test"));
    command(LY_BEFORE);
    CHECK(page(0) && !page(1) && ListBox_GetCurSel(list) == 1);
    for (int i = 0; i < COUNT(needs_sheets); i++)
        CHECK(menu_enabled(needs_sheets[i]));
    CHECK(!menu_enabled(LY_UP) && !menu_enabled(LY_DOWN));
    command(LY_AFTER);
    CHECK(menu_enabled(LY_UP) && !menu_enabled(LY_DOWN));
    expect_inspector(L"Layout Page Information", small_sheet);
    command(LY_PAGE_INFO);
    CHECK(is(page(1), "paper", "a3") && !is(page(0), "paper", "a3"));
    command(LY_BEFORE);
    CHECK(menu_enabled(LY_UP) && menu_enabled(LY_DOWN));
    CHECK(is(page(1), "paper", "a3") && is(page(1), "orientation", "portrait") && is(page(1), "number", "S-2"));
    CHECK(is(page(2), "name", "Site drawing") && is(page(2), "number", "S-3"));
    command(LY_NEXT);
    CHECK(menu_enabled(LY_UP) && !menu_enabled(LY_DOWN));
    command(LY_MASTER);
    CHECK(!menu_enabled(LY_UP) && !menu_enabled(LY_DOWN) && !menu_enabled(LY_DELETE) && !menu_enabled(LY_COPY));
    CHECK(menu_enabled(LY_AFTER) && menu_enabled(LY_BEFORE));
    char first[512];
    snprintf(first, sizeof first, "%s", id(page(0)));
    command(LY_BEFORE);
    CHECK(!is(page(0), "id", first) && is(page(1), "id", first) && !is(page(0), "paper", "a3"));
    CHECK(ListBox_GetCurSel(list) == 1 && !menu_enabled(LY_UP) && menu_enabled(LY_DOWN));
    command(LY_DOWN);
    CHECK(ListBox_GetCurSel(list) == 2 && is(page(0), "id", first));
    command(UNDO);
    CHECK(is(page(1), "id", first));
    command(REDO);
    CHECK(is(page(0), "id", first));
    expect_prompt(L"Renumber Pages", NULL, IDYES);
    command(LY_RENUMBER);
    CHECK(is(page(3), "number", "A-4") && !flag(page(3), "customNumber"));
    command(LY_UPDATE);
    command(LY_LIVE);
    command(LY_PLOTS);
    workspace_close(h);
    CHECK(!workspace_find(SHEETS) && menu_enabled(LY_UP) && menu_enabled(LY_DOWN));
    expect_inspector(L"Export Layout as PDF", check_current_page_pdf);
    command(LY_SHEET_PDF);
    CHECK(!workspace_find(SHEETS));
    command(SHEETS);
    h = workspace_find(SHEETS);
    CHECK(h && ListBox_GetCurSel(GetDlgItem(h, 10)) == 2);
    expect_prompt(L"New Layout", NULL, IDYES);
    command(LY_NEW);
    CHECK(page(0) && !page(1) && !menu_enabled(LY_UP) && !menu_enabled(LY_DOWN));
    expect_prompt(L"Remove Page", NULL, IDYES);
    before_prompt_answer = edit_during_file_selection;
    command(LY_DELETE);
    CHECK(!before_prompt_answer && page(0) && is(plan(), "fileEdit", "new history step"));
    command(UNDO);
    CHECK(page(0) && !get(plan(), "fileEdit"));
    expect_prompt(L"Remove Page", NULL, IDYES);
    command(LY_DELETE);
    CHECK(!page(0) && !menu_enabled(PDF_FILE) && !menu_enabled(LY_COPY));
    command(UNDO);
    CHECK(page(0) && menu_enabled(PDF_FILE));
    command(REDO);
    CHECK(!page(0) && !menu_enabled(PDF_FILE));
    workspace_close(h);
    room_box(0, 0, 240, 144);
    changed(true);
    command(LY_DEFAULTS);
    h = workspace_find(SHEETS);
    CHECK(h && PeekMessageW(&start, h, WM_APP + 42, WM_APP + 42, PM_REMOVE));
    DispatchMessageW(&start);
    CHECK(is(drawing(0), "kind", "plan") && is(page(1), "name", "Exterior Elevations"));
    int total = count(property(plan(), "layout.sheets"));
    CHECK(total >= 3 && count(page_items(1)) == 4);
    expect_prompt(L"Create Default Pages", NULL, IDCANCEL);
    command(LY_DEFAULTS);
    CHECK(count(property(plan(), "layout.sheets")) == total);
    expect_prompt(L"Create Default Pages", NULL, IDNO);
    command(LY_DEFAULTS);
    CHECK(count(property(plan(), "layout.sheets")) == 2 * total);
    CHECK(ListBox_GetCurSel(GetDlgItem(h, 10)) == total + 1 && menu_enabled(LY_UP));
    command(UNDO);
    CHECK(count(property(plan(), "layout.sheets")) == total);
    expect_prompt(L"New Layout", NULL, IDYES);
    before_prompt_answer = edit_sheet_in_prompt;
    command(LY_NEW);
    CHECK(!before_prompt_answer && is(page(0), "name", "More recent change"));
    CHECK(count(property(plan(), "layout.sheets")) == total);
    uint64_t layout_stamp = json_stamp(0, get(plan(), "layout"));
    expect_prompt(L"New Layout", NULL, IDYES);
    before_prompt_answer = close_sheet_in_prompt;
    command(LY_NEW);
    CHECK(!before_prompt_answer && !workspace_find(SHEETS));
    CHECK(layout_stamp == json_stamp(0, get(plan(), "layout")));
    command(SHEETS);
    h = workspace_find(SHEETS);
    bool closed = false;
    CHECK(h && SetWindowSubclass(GetDlgItem(h, 11), close_sheet_during_redraw, 561, (DWORD_PTR)&closed));
    SendMessageW(h, WM_APP + 50, 0, 0);
    CHECK(closed && !workspace_find(SHEETS));
    CHECK(layout_stamp == json_stamp(0, get(plan(), "layout")));
    if (!closed) {
        RemoveWindowSubclass(GetDlgItem(h, 11), close_sheet_during_redraw, 561);
        workspace_close(h);
    }
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static bool menu_checked(int cmd) {
    UINT state = GetMenuState(GetMenu(app.main), cmd, MF_BYCOMMAND);
    CHECK(state != (UINT)-1);
    return (state & MF_CHECKED) != 0;
}
static int camera_path_defaults(HWND h) {
    inspector_page(h, L"Walkthrough");
    inspector_change(h, 1, L"140.50");
    return IDOK;
}
static void navigation_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    room_box(0, 0, 180, 144);
    changed(true);
    CHECK(command_id("cameras.turntable") == CAM_PATH && command_id("cameras.orbitalFromCamera") == CAM_PATH);
    CHECK(command_id("@ORBIT_FILE") == ORBIT_FILE && menu_enabled(ORBIT_FILE));
    CHECK(!menu_enabled(CAM_PATH) && !menu_enabled(WALK_FILE) && !menu_enabled(NAV_ORBIT));
    CHECK(!menu_enabled(CAM_SAVE) && !menu_enabled(CAM_EDIT) && !menu_enabled(CAM_RESET));
    expect_inspector(L"Camera and View Defaults", camera_path_defaults);
    command(CAM_DEFAULTS);
    CHECK(num(camera_defaults(plan()), "pathSpeed") == 140.5);
    command(ORBIT_VIEW);
    CHECK(!current_camera() && menu_enabled(CAM_PATH) && menu_enabled(CAM_SAVE) && !menu_enabled(CAM_RESET));
    CHECK(menu_enabled(NAV_ORBIT) && menu_checked(NAV_ORBIT) && menu_checked(KEY_ORBIT));
    CHECK(menu_enabled(NAV_UP) && menu_enabled(NAV_SPIN) && menu_enabled(NAV_ORBIT_DOWN));
    const int toggles[] = {CAM_BAR, AXES_FLOAT, AXES_FIXED, AXES_ORIGIN};
    for (int i = 0; i < COUNT(toggles); i++) {
        bool original = menu_checked(toggles[i]);
        command(toggles[i]);
        CHECK(menu_checked(toggles[i]) != original);
        command(toggles[i]);
        CHECK(menu_checked(toggles[i]) == original);
    }
    command(NAV_DOLLY);
    CHECK(menu_checked(NAV_DOLLY) && !menu_checked(NAV_ORBIT));
    command(NAV_FOCUS);
    CHECK(menu_checked(NAV_FOCUS) && !menu_checked(NAV_DOLLY));
    command(KEY_TILT);
    CHECK(menu_checked(NAV_FOCUS) && menu_checked(KEY_TILT));
    command(NAV_FOCUS);
    CHECK(!app.click_nav && !menu_checked(NAV_FOCUS) && menu_checked(NAV_DOLLY));
    command(NAV_CENTER);
    CHECK(app.click_nav == NAV_CENTER && menu_checked(NAV_CENTER));
    command(NAV_ORBIT);
    CHECK(!app.click_nav && menu_checked(NAV_ORBIT));
    command(KEY_PAN);
    CHECK(menu_checked(KEY_PAN) && !menu_checked(KEY_TILT));
    command(KEY_ORBIT);
    double pitch = app.pitch, yaw = app.yaw, eye = app.eye;
    command(NAV_UP);
    CHECK(app.eye > eye);
    command(NAV_ORBIT_DOWN);
    CHECK(app.pitch < pitch);
    command(NAV_ORBIT_RIGHT);
    CHECK(fabs(app.yaw - yaw) > .001);
    V target = app.target;
    command(NAV_TILT_DOWN);
    CHECK(dist(app.target, target) > .001);
    target = app.target;
    command(NAV_TURN_LEFT);
    CHECK(dist(app.target, target) > .001);
    Json *pose = node(OBJECT);
    capture_camera(pose);
    command(command_id("cameras.turntable"));
    Json *path = app.sel;
    CHECK(app.view == PLAN_VIEW && path && path == at(get(plan(), "walkPaths"), 0));
    CHECK(flag(path, "closed") && is(path, "name", "Orbital Path 1") && count(get(path, "points")) == 24);
    CHECK(dist(pt(path, "focus"), camera_xz(pose, "target")) < .001 && num(path, "speed") >= 140.5);
    CHECK(dist(xy(at(get(path, "points"), 0)), camera_xz(pose, "position")) < .01);
    CHECK(fabs(num(path, "eyeHeight") - num(get(pose, "position"), "y")) < .006);
    CHECK(fabs(num(path, "focusHeight") - num(get(pose, "target"), "y")) < .006);
    CHECK(!menu_enabled(CAM_PATH) && menu_enabled(WALK_FILE));
    drop(pose);
    command(UNDO);
    CHECK(!count(get(plan(), "walkPaths")) && !menu_enabled(WALK_FILE));
    command(REDO);
    CHECK(count(get(plan(), "walkPaths")) == 1 && menu_enabled(WALK_FILE));
    Json *cam = new_camera(plan(), floor_data(), CAM_PLACE, v(80, 60), v(80, 100), NULL, 1.5);
    CHECK(cam);
    select_one(cam);
    changed(true);
    CHECK(menu_enabled(CAM_PATH));
    command(CAM_PATH);
    CHECK(app.sel && is(app.sel, "name", "Orbital Path 2") && dist(pt(app.sel, "focus"), v(80, 100)) < .001);
    command(CAM_ORTHO);
    CHECK(orthographic_view() && !menu_enabled(CAM_PATH) && menu_enabled(NAV_ORBIT));
    CHECK(!menu_enabled(NAV_DOLLY) && !menu_enabled(KEY_TILT) && !menu_enabled(NAV_TURN_LEFT));
    CHECK(!menu_enabled(NAV_UP) && menu_enabled(NAV_ORBIT_RIGHT) && menu_enabled(KEY_PAN));
    command(CAM_ALL);
    CHECK(is(current_camera(), "auto", "front") && count(get(plan(), "cameras")) == 5);
    CHECK(!menu_enabled(NAV_ORBIT) && !menu_enabled(NAV_SPIN) && menu_enabled(NAV_PAN));
    CHECK(menu_enabled(CAM_RESET) && menu_enabled(CAM_POSITION) && menu_enabled(CAM_EDIT));
    command(CAM_BACK);
    CHECK(is(current_camera(), "auto", "back") && app.view == FRONT_VIEW);
    command(CAM_LEFT);
    CHECK(is(current_camera(), "auto", "left") && app.view == SIDE_VIEW);
    command(SIDE_VIEW);
    CHECK(is(current_camera(), "auto", "right") && app.view == SIDE_VIEW);
    CHECK(count(get(plan(), "cameras")) == 5);
    command(VIEW_CLOSE_ALL);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static int locked_walking_path(HWND h) {
    CHECK(ListBox_GetCount(GetDlgItem(h, 10)) == 1);
    CHECK(!IsWindowEnabled(GetDlgItem(h, 12)) && !IsWindowEnabled(GetDlgItem(h, 13)) &&
          !IsWindowEnabled(GetDlgItem(h, 19)));
    CHECK(IsWindowEnabled(GetDlgItem(h, 17)) && IsWindowEnabled(GetDlgItem(h, 18)) &&
          IsWindowEnabled(GetDlgItem(h, 20)));
    SendMessageW(h, WM_COMMAND, MAKEWPARAM(10, LBN_DBLCLK), (LPARAM)GetDlgItem(h, 10));
    SendMessageW(h, WM_COMMAND, 13, 0);
    SendMessageW(h, WM_COMMAND, 19, 0);
    CHECK(ListBox_GetCount(GetDlgItem(h, 10)) == 1);
    return IDOK;
}
static void walk_key_commands(void) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    CHECK(!menu_enabled(WALK_KEY_ADD) && !menu_enabled(WALK_KEY_DELETE));
    Json *walk = create(plan(), "walkPaths", level_id());
    setstr(walk, "name", "Through living room");
    setnum(walk, "speed", 24);
    Json *pts = put(walk, "points", node(ARRAY));
    push(pts, point(v(40, 100)));
    push(pts, point(v(240, 100)));
    setnum(put(at(pts, 0), "key", node(OBJECT)), "eyeHeight", 52);
    setnum(put(at(pts, 1), "key", node(OBJECT)), "eyeHeight", 68);
    select_one(walk);
    changed(true);
    CHECK(menu_enabled(WALK_KEY_ADD) && enabled_edit(WALK_KEY_ADD) && !enabled_edit(WALK_KEY_DELETE));
    app.zoom = 2;
    app.center = v(app.width * .25, app.height * .25);
    command(WALK_KEY_ADD);
    CHECK(app.variant == WALK_KEY_ADD);
    command(WALK_KEY_ADD);
    CHECK(!app.variant && app.sel == walk);
    command(WALK_KEY_ADD);
    Route r = {0};
    CHECK(path_curve(walk, &r));
    V hit;
    SendMessageW(app.canvas, WM_MOUSEMOVE, 0, MAKELPARAM(280, 213));
    CHECK(!walk_key_preview(&r, &hit));
    SendMessageW(app.canvas, WM_MOUSEMOVE, 0, MAKELPARAM(280, 211));
    CHECK(walk_key_preview(&r, &hit) && dist(hit, v(140, 100)) < .001);
    release_route(&r);
    drag(app.canvas, 280, 211, 280, 211);
    CHECK(app.variant == 0 && app.sel == walk && app.picked_frame == 1);
    CHECK(count(pts) == 3 && dist(xy(at(pts, 1)), v(140, 100)) < .001);
    Json *key = get(at(pts, 1), "key");
    CHECK(num(key, "eyeHeight") == 60 && num(key, "speed") == 24);
    CHECK(enabled_edit(WALK_KEY_DELETE) && menu_enabled(WALK_KEY_DELETE));
    command(WALK_KEY_DELETE);
    CHECK(!get(at(pts, 1), "key") && get(at(pts, 0), "key") && get(at(pts, 2), "key"));
    CHECK(!app.variant && !enabled_edit(WALK_KEY_DELETE) && !menu_enabled(WALK_KEY_DELETE));
    command(UNDO);
    walk = at(get(plan(), "walkPaths"), 0);
    CHECK(num(get(at(get(walk, "points"), 1), "key"), "eyeHeight") == 60);
    command(REDO);
    walk = at(get(plan(), "walkPaths"), 0);
    pts = get(walk, "points");
    CHECK(!get(at(pts, 1), "key"));
    select_one(walk);
    command(WALK_KEY_DELETE);
    CHECK(app.variant == WALK_KEY_DELETE);
    CHECK(walk_key_click(v(40, 100)) && !get(at(pts, 0), "key"));
    CHECK(!app.variant && app.picked_frame == 0 && app.sel == walk);
    command(WALK_KEY_ADD);
    CHECK(!walk_key_click(v(80, 120)) && !app.variant && count(pts) == 3);
    app.zoom = 10;
    command(WALK_KEY_ADD);
    CHECK(!walk_key_click(v(80, 101.3)) && !app.variant && count(pts) == 3);
    command(WALK_KEY_ADD);
    CHECK(walk_key_click(v(80, 101.1)) && count(pts) == 4 && get(at(pts, 1), "key"));
    setbool(ensure(plan(), "layerLocks", OBJECT), "walk-paths", true);
    changed(true);
    CHECK(!app.sel && item_locked(walk));
    uint64_t stamp = json_stamp(0, walk);
    command(WALK_PREVIEW);
    CHECK(walk_panel_path() == walk);
    HWND panel0 = browser_control(P_WALK, 0);
    CHECK(!IsWindowEnabled(GetDlgItem(panel0, 46)) && !IsWindowEnabled(GetDlgItem(panel0, 49)));
    SendMessageW(panel0, WM_COMMAND, 46, 0);
    SendMessageW(panel0, WM_COMMAND, 49, 0);
    command(WALK_KEY_ADD);
    CHECK(!app.variant);
    expect_step((DialogStep){205, L"Walkthrough Paths", NULL, locked_walking_path});
    command(WALK_SELECTED_FILE);
    CHECK(at(get(plan(), "walkPaths"), 0) == walk && stamp == json_stamp(0, walk));
    panel_close(P_WALK);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static int depth_options(HWND h) {
    initial_page(h, L"Depth Cue");
    inspector_check(h, 0, true);
    inspector_change(h, 1, L"60 in");
    inspector_change(h, 2, L"600 in");
    inspector_change(h, 3, L"0.45");
    return IDOK;
}
static int choose_background(HWND h) {
    initial_page(h, L"Backdrop");
    inspector_choose(h, 0, L"Imported picture");
    inspector_check(h, 3, true);
    inspector_change(h, 4, L"30");
    return IDOK;
}
static int remove_background(HWND h) {
    initial_page(h, L"Backdrop");
    check_combo_value(h, 0, L"Imported picture");
    inspector_check(h, 7, true);
    return IDOK;
}
static void replace_backdrop_view(void) {
    int slot = view_active();
    CHECK(slot && app.view == ORBIT_VIEW && view_command(VIEW_CLOSE));
    CHECK(view_open(ORBIT_VIEW, NULL, true) && view_active() == slot && app.view == ORBIT_VIEW);
}
static int change_depth_tab(HWND h) {
    depth_options(h);
    CHECK(flag(app.render_preview, "depthCue"));
    replace_backdrop_view();
    inspector_change(h, 3, L"0.71");
    CHECK(!app.render_preview);
    return IDOK;
}
static int change_depth_floor(HWND h) {
    depth_options(h);
    CHECK(flag(app.render_preview, "depthCue"));
    change_export_floor();
    return IDOK;
}
static void sky_commands(const wchar_t *dir) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    room_box(0, 0, 240, 144);
    setnum(settings(plan()), "northAngle", 35);
    changed(true);
    command(ORBIT_VIEW);
    bool bar = menu_checked(R_BAR);
    command(R_BAR);
    CHECK(menu_checked(R_BAR) != bar);
    command(R_BAR);
    CHECK(menu_checked(R_BAR) == bar);
    command(R_PBR);
    CHECK(menu_enabled(R_DENOISE));
    bool denoise = menu_checked(R_DENOISE);
    command(R_DENOISE);
    CHECK(menu_checked(R_DENOISE) != denoise);
    command(SHADED);
    CHECK(!menu_enabled(R_DENOISE));
    expect_inspector(L"Rendering Technique Options", change_depth_tab);
    command(R_DEPTH);
    CHECK(!app.render_preview && !menu_checked(R_DEPTH));
    expect_inspector(L"Rendering Technique Options", change_depth_floor);
    command(R_DEPTH);
    CHECK(!app.render_preview && !menu_checked(R_DEPTH) && app.level == 1);
    app.level = 0;
    expect_inspector(L"Rendering Technique Options", depth_options);
    command(R_DEPTH);
    Json *o = render_options(plan(), app.lens);
    CHECK(menu_checked(R_DEPTH) && flag(o, "depthCue") && num(o, "depthStart") == 60 &&
          num(o, "depthEnd") == 600);
    CHECK(fabs(num(o, "depthOpacity") - .45) < 1e-6);
    drop(o);
    expect_prompt(L"HomeCraft", L"spherical backdrop", IDOK);
    command(R_ROTATE);
    CHECK(app.mouse_nav == NAV_ORBIT);
    wchar_t png[1024];
    swprintf(png, COUNT(png), L"%ls\\Ridge.png", dir);
    FILE *bmp = _wfopen(png, L"wb");
    uint32_t pixels[8] = {0xff000000, 0xffaaaaaa, 0xff5d4321, 0xff654321,
                          0xff009900, 0xff112233, 0xffaabbcc, 0xff334466};
    CHECK(bmp && write_pixels(bmp, (BYTE *)pixels, 4, 2) && !fclose(bmp));
    expect_file(false, NULL, png);
    before_file_answer = replace_backdrop_view;
    command(R_IMPORT);
    CHECK(!before_file_answer && !count(get(plan(), "renderBackdrops")));
    expect_file(false, NULL, png);
    before_file_answer = change_export_floor;
    command(R_IMPORT);
    CHECK(!before_file_answer && app.level == 1 && !count(get(plan(), "renderBackdrops")));
    app.level = 0;
    expect_file(false, NULL, png);
    command(R_IMPORT);
    Json *assets = get(plan(), "renderBackdrops");
    CHECK(count(assets) == 1 && is(at(assets, 0), "name", "Ridge") && flag(at(assets, 0), "spherical"));
    expect_file(false, NULL, png);
    command(R_IMPORT);
    CHECK(count(assets) == 1 && DeleteFileW(png));
    o = render_options(plan(), app.lens);
    CHECK(is(o, "backdrop", "image") && is(o, "backdropImage", id(at(assets, 0))) && !flag(o, "sky"));
    drop(o);
    command(R_SKY);
    o = render_options(plan(), app.lens);
    CHECK(is(o, "backdrop", "sky") && flag(o, "sky") && menu_checked(R_SKY));
    drop(o);
    command(R_SKY);
    o = render_options(plan(), app.lens);
    CHECK(is(o, "backdrop", "color") && !flag(o, "sky") && !menu_checked(R_SKY));
    drop(o);
    expect_inspector(L"Rendering Technique Options", choose_background);
    command(R_BACKDROP);
    command(R_ROTATE);
    CHECK(app.mouse_nav == R_ROTATE && menu_checked(R_ROTATE));
    drag(app.gl, 24, 40, 224, 40);
    o = render_options(plan(), app.lens);
    CHECK(!app.render_preview && is(o, "backdrop", "image") && fabs(num(o, "backdropRotation") - 340) < 1e-6);
    drop(o);
    command(R_ROTATE);
    CHECK(app.mouse_nav == NAV_ORBIT && !menu_checked(R_ROTATE));
    command(MOON_MOVE);
    CHECK(menu_checked(MOON_MOVE) && !menu_checked(NAV_ORBIT));
    int x = app.width / 2 + 50, y = 10;
    V3 origin, dir3;
    CHECK(view_ray(v(x, y), &origin, &dir3));
    double az = degrees360(atan2(dir3.x, -dir3.z) * 180 / PI);
    SendMessageW(app.gl, WM_LBUTTONDOWN, MK_LBUTTON | MK_CONTROL, MAKELPARAM(x, y));
    SendMessageW(app.gl, WM_LBUTTONUP, MK_CONTROL, MAKELPARAM(x, y));
    o = render_options(plan(), app.lens);
    V moon = sky_angles(o, MOON_MOVE);
    CHECK(!app.drag && fabs(remainder(moon.x - az, 360)) < .051 &&
          fabs(num(o, "moonAzimuth") - degrees360(az - 35)) < .051);
    drop(o);
    drag(app.gl, 184, 120, 136, 85);
    o = render_options(plan(), app.lens);
    V moved = sky_angles(o, MOON_MOVE);
    CHECK(fabs(remainder(moved.x - moon.x, 360) + 48 * .006 * 180 / PI) < .051 && moved.y > moon.y);
    drop(o);
    command(SUN_MOVE);
    CHECK(menu_checked(SUN_MOVE) && !menu_checked(MOON_MOVE));
    SendMessageW(app.gl, WM_LBUTTONDOWN, MK_LBUTTON | MK_CONTROL, MAKELPARAM(x, y));
    SendMessageW(app.gl, WM_LBUTTONUP, MK_CONTROL, MAKELPARAM(x, y));
    o = render_options(plan(), app.lens);
    V sun = sky_angles(o, SUN_MOVE);
    CHECK(fabs(remainder(sun.x - az, 360)) < .051 && is(o, "sunMode", "fixed") &&
          is(o, "sunSource", "generic"));
    drop(o);
    drag(app.gl, 80, 120, 120, 92);
    o = render_options(plan(), app.lens);
    CHECK(fabs(remainder(sky_angles(o, SUN_MOVE).x - sun.x, 360) - 40 * .006 * 180 / PI) < .051);
    drop(o);
    key_event(app.gl, VK_ESCAPE, false, false, false);
    CHECK(!menu_checked(SUN_MOVE) && menu_checked(NAV_ORBIT));
    command(SUN_NOW);
    o = render_options(plan(), app.lens);
    CHECK(is(o, "sunSource", "generic") && is(o, "sunMode", "time") && !flag(o, "sunFollowsCamera"));
    drop(o);
    Json *clock = get(settings(plan()), "sun");
    CHECK(flag(clock, "auto") && solar_date_valid(text(clock, "date")) && num(clock, "minutes") >= 0 &&
          num(clock, "minutes") < 1440);
    // Backdrops are display settings. Undo still targets the previous drawing edit.
    setnum(settings(plan()), "northAngle", 40);
    changed(true);
    int step = app.doc.current;
    expect_inspector(L"Rendering Technique Options", remove_background);
    command(R_BACKDROP);
    CHECK(!count(get(plan(), "renderBackdrops")));
    o = render_options(plan(), app.lens);
    CHECK(is(o, "backdrop", "sky") && !*text(o, "backdropImage"));
    drop(o);
    CHECK(app.doc.current == step);
    command(UNDO);
    CHECK(!count(get(plan(), "renderBackdrops")) && num(settings(plan()), "northAngle") == 35);
    command(REDO);
    CHECK(!count(get(plan(), "renderBackdrops")) && num(settings(plan()), "northAngle") == 40);
    command(VIEW_CLOSE_ALL);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
static void live_record_commands(const wchar_t *dir) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    command(ORBIT_VIEW);
    CHECK(menu_enabled(WALK_RECORD) && !menu_enabled(WALK_FRAME) && !menu_enabled(WALK_PAUSE));
    wchar_t movie[1024];
    swprintf(movie, COUNT(movie), L"%ls\\Record.mp4", dir);
    expect_inspector(L"Record Walkthrough", short_video);
    expect_file(true, L"mp4", NULL);
    command(WALK_RECORD);
    CHECK(!recording_active() && menu_enabled(WALK_RECORD));
    expect_inspector(L"Record Walkthrough", short_video);
    expect_file(true, L"mp4", movie);
    command(WALK_RECORD);
    CHECK(recording_active() && !menu_enabled(WALK_RECORD) && menu_enabled(WALK_STOP_RECORD));
    CHECK(menu_enabled(WALK_PAUSE) && !menu_enabled(WALK_FRAME));
    uint32_t pixels[64 * 48] = {0};
    CHECK(recording_frame(pixels, 64, 48, false, GetTickCount64()));
    int n = recording_count();
    CHECK(n >= 1);
    command(WALK_PAUSE);
    CHECK(recording_paused() && menu_enabled(WALK_FRAME) && menu_checked(WALK_PAUSE));
    CHECK(recording_frame(pixels, 64, 48, false, GetTickCount64()) && recording_count() == n);
    command(WALK_FRAME);
    CHECK(recording_frame(pixels, 64, 48, false, GetTickCount64()) && recording_count() == n + 1);
    command(WALK_PAUSE);
    CHECK(!recording_paused() && !menu_enabled(WALK_FRAME));
    command(WALK_STOP_RECORD);
    CHECK(!recording_active() && menu_enabled(WALK_RECORD) && !menu_enabled(WALK_STOP_RECORD));
    FILE *f = _wfopen(movie, L"rb");
    char header[12];
    CHECK(f && fread(header, 1, 12, f) == 12 && !memcmp(header + 4, "ftyp", 4) && !fclose(f));
    CHECK(DeleteFileW(movie));
    command(VIEW_CLOSE_ALL);
    CHECK(!dirty(&app.doc));
    command(NEW_PLAN);
    check_ui_idle();
}

static void check_isometric(int corner) {
    const int dx[] = {-1, 1, 1, -1}, dz[] = {1, 1, -1, -1};
    CHECK(app.view == ISO_VIEW && is(app.lens, "view", "isometric") && orthographic_view());
    CHECK(number(app.lens, "iso", -1) == corner && isometric_corner(app.lens) == corner);
    CHECK(fabs(sin(app.yaw) * sqrt(2.) - dx[corner]) < 1e-6);
    CHECK(fabs(cos(app.yaw) * sqrt(2.) - dz[corner]) < 1e-6);
    CHECK(fabs(sin(app.pitch) * sqrt(3.) - 1.) < 1e-6);
    CHECK(!SendMessageW(app.camera_bar, TB_ISBUTTONHIDDEN, CAM_ISO_PREV, 0));
    CHECK(SendMessageW(app.camera_bar, TB_ISBUTTONENABLED, CAM_ISO_NEXT, 0));
    CHECK(SendMessageW(app.camera_bar, TB_ISBUTTONHIDDEN, CAM_LOWER, 0));
}
static int save_corner_test(HWND h) {
    check_control_text(h, 300, app.view == FLOOR_VIEW ? L"Floor Overview 1" : L"Isometric 1");
    return IDOK;
}
static void corner_view_commands(const wchar_t *dir) {
    command(NEW_PLAN);
    room_box(12, -42, 360, 150);
    changed(true);
    CHECK(command_id("cameras.isometric") == ISO_VIEW);
    command(CAM_ORTHO);
    CHECK(SendMessageW(app.camera_bar, TB_ISBUTTONHIDDEN, CAM_ISO_PREV, 0));
    CHECK(!get(app.lens, "iso"));
    int slots[4];
    for (int i = 0; i < 4; i++) {
        command(ISO_VIEW);
        check_isometric(i);
        check_fit_corners();
        slots[i] = view_active();
    }
    CHECK(view_count() == 6);
    for (int i = 0; i < 8; i++) {
        command(i == 0 ? ISO_VIEW : CAM_ISO_NEXT);
        check_isometric(i % 4);
        CHECK(view_count() == 6 && view_active() == slots[i % 4]);
    }
    command(CAM_ISO_PREV);
    check_isometric(2);
    expect_inspector(L"Save Camera", save_corner_test);
    command(CAM_SAVE);
    CHECK(current_camera() && num(current_camera(), "iso") == 2);
    wchar_t file[1024];
    swprintf(file, COUNT(file), L"%ls\\Corners.house", dir);
    expect_file(true, L"house", file);
    command(SAVE_AS);
    command(NEW_PLAN);
    expect_file(false, L"house", file);
    command(OPEN_PLAN);
    Json *c = at(get(plan(), "cameras"), 0);
    CHECK(c && number(c, "iso", -1) == 2 && open_camera(c));
    check_isometric(2);
    command(ISO_VIEW);
    check_isometric(3);
    CHECK(!current_camera() && number(c, "iso", -1) == 2 && !dirty(&app.doc));
    command(CAM_ORTHO_FLOOR);
    CHECK(app.view == FLOOR_VIEW && SendMessageW(app.camera_bar, TB_ISBUTTONHIDDEN, CAM_ISO_NEXT, 0));
    CHECK(!SendMessageW(app.camera_bar, TB_ISBUTTONHIDDEN, CAM_LOWER, 0));
    CHECK(SendMessageW(app.camera_bar, TB_ISBUTTONCHECKED, CAM_LOWER, 0));
    command(CAM_LOWER);
    CHECK(!option(app.lens, "showLowerFloors", true) && !dirty(&app.doc));
    expect_inspector(L"Save Camera", save_corner_test);
    command(CAM_SAVE);
    CHECK(current_camera() && !option(current_camera(), "showLowerFloors", true));
    command(CAM_LOWER);
    CHECK(!get(current_camera(), "showLowerFloors") && option(app.lens, "showLowerFloors", true));
    command(UNDO);
    CHECK(!option(app.lens, "showLowerFloors", true) && !option(current_camera(), "showLowerFloors", true));
    CHECK(!SendMessageW(app.camera_bar, TB_ISBUTTONCHECKED, CAM_LOWER, 0));
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    CHECK(DeleteFileW(file));
    check_ui_idle();
}

static int choose_reference_test(HWND h) {
    inspector_check(h, 1, false);
    CHECK(!IsWindowEnabled(GetDlgItem(h, 303)));
    inspector_check(h, 1, true);
    CHECK(IsWindowEnabled(GetDlgItem(h, 303)));
    inspector_check(h, 2, false);
    inspector_choose(h, 3, L"Floor 3");
    return IDOK;
}
static int cancel_reference_test(HWND h) {
    check_combo_value(h, 3, L"Floor 3");
    inspector_choose(h, 3, L"Floor 2");
    inspector_choose(h, 0, L"Floor 2");
    return IDCANCEL;
}
static void level_triangle(void *data, V3 a, V3 b, V3 c, uint32_t rgb) {
    (void)rgb;
    double x = fmax(a.x, fmax(b.x, c.x));
    if (x > 1600)
        *(unsigned *)data |= 4;
    else if (x > 700)
        *(unsigned *)data |= 2;
    else
        *(unsigned *)data |= 1;
}
static unsigned visible_storeys(bool frame) {
    Json *camera = node(OBJECT);
    capture_camera(camera);
    display_slices(NULL, camera);
    unsigned seen = 0;
    Scene s = {.lib = app.lib,
               .plan = plan(),
               .triangle = level_triangle,
               .user = &seen,
               .skip_terrain = true,
               .framing = frame};
    build_view(&s, camera);
    drop(camera);
    return seen;
}
static void reference_pixels(bool second, bool third) {
    int w = app.width, h = app.height;
    V center = app.center;
    double zoom = app.zoom;
    app.width = 360;
    app.height = 260;
    app.center = v(180, 130);
    app.zoom = 1;
    HDC dc = CreateCompatibleDC(NULL);
    HBITMAP bmp = CreateBitmap(360, 260, 1, 32, NULL);
    HGDIOBJ prev = SelectObject(dc, bmp);
    CHECK(dc && bmp && prev);
    render_plan(dc);
    COLORREF ink = drawing_colors(app.prefs).reference;
    CHECK((GetPixel(dc, 97, 81) == ink) == second && (GetPixel(dc, 103, 81) == ink) == second);
    CHECK((GetPixel(dc, 147, 81) == ink) == third && (GetPixel(dc, 153, 81) == ink) == third);
    CHECK(GetPixel(dc, 100, 81) != ink && GetPixel(dc, 150, 81) != ink);
    SelectObject(dc, prev);
    DeleteObject(bmp);
    DeleteDC(dc);
    app.width = w;
    app.height = h;
    app.center = center;
    app.zoom = zoom;
}
static void reference_commands(void) {
    command(NEW_PLAN);
    bool old = app.ghost, also = app.above;
    Json *p = plan(), *base = floor_data();
    room_box(0, 0, 320, 240);
    Json *second = new_floor(p, 1, NULL, NULL), *third = new_floor(p, 2, NULL, NULL);
    CHECK(second && third);
    CHECK(wall_add(p, id(second), v(100, 60), v(100, 180), 6, "wall"));
    CHECK(wall_add(p, id(third), v(150, 60), v(150, 180), 6, "wall"));
    CHECK(wall_add(p, id(second), v(1000, 60), v(1000, 180), 6, "wall"));
    CHECK(wall_add(p, id(third), v(2000, 60), v(2000, 180), 6, "wall"));
    changed(true);
    uint64_t hash = json_stamp(0, p);
    CHECK(!app.level && !*app.reference_level && menu_checked(SHOW_ABOVE));
    if (!app.ghost)
        command(SHOW_GHOST);
    CHECK(reference_floor() == second);
    if (!also)
        reference_pixels(true, false);
    expect_inspector(L"Change Floor", choose_reference_test);
    command(GO_TO_LEVEL);
    CHECK(app.ghost && !app.above && reference_floor() == third && !app.level);
    reference_pixels(false, true);
    expect_inspector(L"Change Floor", cancel_reference_test);
    command(GO_TO_LEVEL);
    CHECK(!app.level && reference_floor() == third);
    key_event(app.canvas, VK_F9, false, false, false);
    CHECK(!app.ghost && !reference_floor());
    reference_pixels(false, false);
    key_event(app.canvas, VK_F9, false, false, false);
    CHECK(reference_floor() == third);
    app.printing = true;
    reference_pixels(false, false);
    app.printing = false;
    change_floor(2);
    CHECK(reference_floor() == second);
    change_floor(0);
    command(ORBIT_VIEW);
    CHECK(visible_storeys(false) == 7 && visible_storeys(true) == 7);
    command(SHOW_ABOVE);
    CHECK(app.hide_above && !menu_checked(SHOW_ABOVE) && !app.above && app.ghost);
    CHECK(visible_storeys(false) == 1 && visible_storeys(true) == 1);
    command(UP_FLOOR);
    CHECK(floor_data() == second && visible_storeys(false) == 3 && visible_storeys(true) == 3);
    Json *pose = node(OBJECT);
    capture_camera(pose);
    CHECK(!get(pose, "_topLevel"));
    display_slices(NULL, pose);
    CHECK(is(pose, "_topLevel", id(second)));
    render_slices(NULL, pose);
    CHECK(!get(pose, "_topLevel"));
    put(pose, "section", node(OBJECT));
    display_slices(NULL, pose);
    CHECK(!get(pose, "_topLevel"));
    drop(pose);
    command(WALK_VIEW);
    CHECK(walker_view() && visible_storeys(false) == 7);
    command(PLAN_VIEW);
    CHECK(reference_floor() == third && json_stamp(0, p) == hash);
    command(SHOW_ABOVE);
    CHECK(!app.hide_above && menu_checked(SHOW_ABOVE) && reference_floor() == third);
    change_floor(2);
    expect_prompt(L"Delete Current Floor", NULL, IDYES);
    command(REMOVE_LEVEL);
    CHECK(!*app.reference_level && app.level == 1 && reference_floor() == base);
    if (app.ghost != old)
        command(SHOW_GHOST);
    setbool(app.prefs, "showAbove", also);
    preferences_apply();
    preferences_save();
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    CHECK(!*app.reference_level && !reference_floor());
    check_ui_idle();
}

static RECT control_bounds(HWND h, int ctrl) {
    RECT r;
    CHECK(GetWindowRect(GetDlgItem(h, ctrl), &r));
    MapWindowPoints(HWND_DESKTOP, h, (POINT *)&r, 2);
    return r;
}
static void size_up(HWND h, int dx, int dy) {
    RECT r;
    CHECK(GetWindowRect(h, &r));
    MINMAXINFO info = {0};
    SendMessageW(h, WM_GETMINMAXINFO, 0, (LPARAM)&info);
    CHECK(info.ptMinTrackSize.x > 0 && info.ptMinTrackSize.y > 0);
    CHECK(SetWindowPos(h, NULL, 0, 0, r.right - r.left + dx, r.bottom - r.top + dy,
                       SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE));
}
static void pane_shortcut(HWND h, int ctrl, int key, bool back) {
    BYTE saved[256], state[256] = {0};
    state[VK_CONTROL] = 128;
    state[VK_SHIFT] = back ? 128 : 0;
    CHECK(GetKeyboardState(saved) && SetKeyboardState(state));
    HWND field = GetDlgItem(h, ctrl);
    MSG m = {.hwnd = field, .message = WM_KEYDOWN, .wParam = key};
    CHECK(SendMessageW(field, WM_GETDLGCODE, key, (LPARAM)&m) & DLGC_WANTMESSAGE);
    SendMessageW(field, WM_KEYDOWN, key, 0);
    CHECK(SetKeyboardState(saved));
}
static void resize_column(HWND h, int id0, int dx, bool commit0) {
    HWND bar = GetDlgItem(h, id0);
    CHECK(bar);
    SendMessageW(bar, WM_LBUTTONDOWN, MK_LBUTTON, MAKELPARAM(2, 6));
    CHECK(GetCapture() == bar);
    SendMessageW(bar, WM_MOUSEMOVE, MK_LBUTTON, MAKELPARAM(2 + dx, 6));
    SendMessageW(bar, commit0 ? WM_LBUTTONUP : WM_CANCELMODE, 0, MAKELPARAM(2, 6));
    CHECK(GetCapture() != bar);
}
static int enlarged_chooser(HWND h) {
    RECT list = control_bounds(h, 11), ok = control_bounds(h, IDOK);
    size_up(h, 128, 96);
    RECT larger = control_bounds(h, 11);
    CHECK(larger.right == list.right + 128 && larger.bottom == list.bottom + 96);
    CHECK(control_bounds(h, IDOK).left == ok.left + 128 && control_bounds(h, IDOK).top == ok.top + 96);
    return 0;
}
static int last_list_width, last_preview_width;
static int resize_settings(HWND h) {
    CHECK(IsWindowEnabled(GetDlgItem(h, IDHELP)));
    expect_prompt(L"Help for Building settings", L"Ctrl+Tab", IDOK);
    SendMessageW(h, WM_HELP, 0, 0);
    expect_prompt(L"Help for Building settings", L"Ctrl+Tab", IDOK);
    dialog_press(h, IDHELP);
    initial_page(h, L"Details");
    RECT list = control_bounds(h, 11), field = control_bounds(h, 300), preview = control_bounds(h, 30),
         ok = control_bounds(h, IDOK);
    HWND edit = GetDlgItem(h, 300);
    inspector_change(h, 0, L"Edited name");
    size_up(h, 236, 112);
    CHECK(control_bounds(h, 300).right == field.right + 236 && control_bounds(h, IDOK).top == ok.top + 112);
    CHECK(control_bounds(h, 30).bottom == preview.bottom + 112);
    resize_column(h, 40, 30, false);
    CHECK(control_bounds(h, 11).right == list.right);
    resize_column(h, 40, 25, true);
    last_list_width = list.right - list.left + 25;
    CHECK(control_bounds(h, 11).right == list.right + 25 && control_bounds(h, 10).right == list.right + 25);
    if (GetDlgItem(h, 41)) {
        resize_column(h, 41, -28, true);
        last_preview_width = preview.right - preview.left + 28;
        RECT larger = control_bounds(h, 30);
        CHECK(larger.right - larger.left == last_preview_width && larger.left > control_bounds(h, 300).right);
    }
    CHECK(edit == GetDlgItem(h, 300));
    check_control_text(h, 300, L"Edited name");
    pane_shortcut(h, 300, VK_TAB, false);
    CHECK(SendDlgItemMessageW(h, 11, LB_GETCURSEL, 0, 0) == 1);
    check_control_text(h, 400, L"Page two");
    inspector_change(h, 0, L"Second");
    pane_shortcut(h, 11, VK_F6, false);
    initial_page(h, L"Colors");
    CHECK(control_bounds(h, 500).left > control_bounds(h, 300).right);
    pane_shortcut(h, 500, VK_TAB, false);
    check_control_text(h, 300, L"Edited name");
    pane_shortcut(h, 10, VK_F6, true);
    initial_page(h, L"Colors");
    pane_shortcut(h, 30, VK_TAB, true);
    check_control_text(h, 300, L"Second");
    return IDOK;
}
static int reopened_settings(HWND h) {
    CHECK(SendDlgItemMessageW(h, 11, LB_GETCURSEL, 0, 0) == 1);
    check_control_text(h, 300, L"Second");
    RECT list = control_bounds(h, 11);
    CHECK(list.right - list.left == last_list_width);
    if (GetDlgItem(h, 41)) {
        RECT preview = control_bounds(h, 30);
        CHECK(preview.right - preview.left == last_preview_width);
    }
    resize_column(h, 40, 10000, true);
    CHECK(control_bounds(h, 11).right < control_bounds(h, 400).left &&
          control_bounds(h, 400).right < control_bounds(h, 300).left &&
          control_bounds(h, 300).right > control_bounds(h, 300).left + 60);
    return IDCANCEL;
}
static void empty_sample(HDC dc, RECT rect, Json *draft, void *ctx) {
    (void)dc;
    (void)rect;
    (void)draft;
    (void)ctx;
}
/* An edit may refresh a dependent control and open another dialog. A
   second timer or OK during that work must not collect the page again. */
typedef struct {
    Inspector *ui;
    bool inside, nested;
} InspectorTrial;
static int check_inner_settings(HWND h) {
    check_control_text(h, 300, L"Inner");
    inspector_change(h, 0, L"Discard this");
    return IDCANCEL;
}
static void nested_setting_edit(HWND h, Json *changes, void *ctx) {
    InspectorTrial *trial = ctx;
    CHECK(!trial->inside);
    trial->inside = true;
    bool invalid = is(changes, "name", "Invalid");
    if (invalid && !trial->nested) {
        trial->nested = true;
        SendMessageW(h, WM_TIMER, 36, 0);
        SendMessageW(h, WM_COMMAND, IDOK, (LPARAM)GetDlgItem(h, IDOK));
        Json *inner = node(OBJECT);
        setstr(inner, "name", "Inner");
        Form form = {.title = L"Inner properties", .owner = h};
        field(&form, inner, "name", L"Name", LABEL);
        CHECK(!ask(&form) && !form.fields[0].edited && is(inner, "name", "Inner"));
        drop(inner);
    }
    setstr(changes, "dependent", invalid ? "Needs correction" : "Ready");
    refresh_inspector_field(h, "dependent");
    enable_inspector_field(h, "dependent", !invalid);
    trial->ui->validation_error = invalid ? L"Please correct the name" : NULL;
    trial->inside = false;
}

static LRESULT CALLBACK change_nested_choice(HWND field, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR sid,
                                             DWORD_PTR data) {
    if (msg == CB_ADDSTRING) {
        CHECK(RemoveWindowSubclass(field, change_nested_choice, sid));
        Json *changes = (Json *)data;
        setstr(changes, "key", "second");
        refresh_inspector_field(GetParent(field), "key");
    }
    return DefSubclassProc(field, msg, wp, lp);
}
static void interrupt_dropdown(HWND h, Json *changes, void *ctx) {
    bool *done = ctx;
    if (*done || !is(changes, "name", "Start"))
        return;
    *done = true;
    setstr(changes, "key", "first");
    CHECK(SetWindowSubclass(GetDlgItem(h, 301), change_nested_choice, 1, (DWORD_PTR)changes));
    refresh_inspector_field(h, "key");
}
static int check_nested_choice(HWND h) {
    check_combo_value(h, 1, L"First");
    inspector_change(h, 0, L"Start");
    check_combo_value(h, 1, L"Second");
    CHECK(SendDlgItemMessageW(h, 301, CB_GETCOUNT, 0, 0) == 2);
    return IDOK;
}
static int check_outer_settings(HWND h) {
    check_control_text(h, 300, L"Outer");
    inspector_change(h, 0, L"Invalid");
    check_control_text(h, 13, L"Please correct the name");
    check_control_text(h, 301, L"Needs correction");
    CHECK(!IsWindowEnabled(GetDlgItem(h, 301)));
    inspector_change(h, 0, L"Accepted");
    check_control_text(h, 13, L"");
    check_control_text(h, 301, L"Ready");
    CHECK(IsWindowEnabled(GetDlgItem(h, 301)));
    return IDOK;
}
static void nested_inspector_commands(void) {
    Json *draft = node(OBJECT);
    setstr(draft, "name", "Outer");
    Setting fields[] = {{L"Page", "name", L"Name", LABEL},
                        {L"Page", "dependent", L"Status", LABEL}};
    Inspector ui = {L"Outer properties", draft, fields, COUNT(fields), .on_edit = nested_setting_edit};
    InspectorTrial trial = {&ui};
    ui.context = &trial;
    CHECK(!inspect_settings(NULL));
    Inspector invalid = ui;
    invalid.count = -1;
    CHECK(!inspect_settings(&invalid));
    invalid.count = 0x7fffffff;
    CHECK(!inspect_settings(&invalid));
    invalid.count = 1;
    invalid.fields = NULL;
    CHECK(!inspect_settings(&invalid));
    Form bad = {.n = -1};
    field(&bad, draft, "name", L"Name", LABEL);
    CHECK(bad.n == -1 && !ask(&bad));
    bad.n = COUNT(bad.fields) + 1;
    CHECK(!ask(&bad));
    expect_inspector(ui.title, check_outer_settings);
    expect_inspector(L"Inner properties", check_inner_settings);
    CHECK(inspect_settings(&ui) && trial.nested && !trial.inside && !ui.validation_error);
    CHECK(is(draft, "name", "Accepted") && is(draft, "dependent", "Ready"));
    bool done = false;
    fields[1] = (Setting){L"Page", "key", L"Key", CHOICE, .options = "first=First|second=Second"};
    ui.context = &done;
    ui.on_edit = interrupt_dropdown;
    expect_inspector(ui.title, check_nested_choice);
    CHECK(inspect_settings(&ui) && done && is(draft, "key", "second"));
    drop(draft);
}
static void inspector_commands(void) {
    nested_inspector_commands();
    Json *saved = app.prefs;
    app.prefs = node(OBJECT);
    setstr(app.prefs, "dialogMemory", "never");
    setbool(app.prefs, "dialogLastPanel", true);
    Json *rows = node(ARRAY);
    list_row(rows, "Entry", NULL);
    expect_step((DialogStep){206, L"Pick", NULL, enlarged_chooser});
    CHECK(choose_item(NULL, L"Pick", rows, 0, L"Select") == -1);
    drop(rows);
    Setting f[] = {{L"Details", "name", L"Name", LABEL},
                   {L"Details", "a", L"A", LABEL},
                   {L"Details", "b", L"B", LABEL},
                   {L"Details", "c", L"C", LABEL},
                   {L"Details", "d", L"D", LABEL},
                   {L"Details", "e", L"E", LABEL},
                   {L"Details", "f", L"F", LABEL},
                   {L"Details", "g", L"G", LABEL},
                   {L"Details", "h", L"H", LABEL},
                   {L"Details", "other", L"Page two", LABEL},
                   {L"Colors", "shade", L"Shade", HEX_COLOR, 0, 0, 0, "#333333"}};
    Json *draft = node(OBJECT);
    Inspector ui = {L"Building settings", draft, f, COUNT(f), .diagram = empty_sample};
    expect_inspector(ui.title, resize_settings);
    CHECK(inspect_settings(&ui) && is(draft, "name", "Edited name") && is(draft, "other", "Second"));
    CHECK(!get(app.prefs, "dialogPositions") && !dialog_entry(ui.title, false));
    Json *entry = dialog_details(ui.title, false);
    CHECK(num(entry, "listWidth") == last_list_width && is(entry, "panel", "Details (2)"));
    CHECK(!get(entry, "width") && !get(entry, "x"));
    expect_inspector(ui.title, reopened_settings);
    CHECK(!inspect_settings(&ui));
    drop(draft);
    drop(app.prefs);
    app.prefs = saved;
    check_ui_idle();
}
static void replace_list_defaults_in_prompt(void) {
    Json *spec = put(app.prefs, "estimatingListSpec", node(OBJECT));
    setstr(spec, "fontSize", "small");
    setstr(spec, "other", "newer");
}
static LRESULT CALLBACK close_list_during_refill(HWND h, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR id, DWORD_PTR data) {
    if (msg == LVM_DELETEALLITEMS) {
        RemoveWindowSubclass(h, close_list_during_refill, id);
        *(bool *)data = true;
        workspace_close(GetParent(h));
        return TRUE;
    }
    return DefSubclassProc(h, msg, wp, lp);
}

static void damaged_list_commands(void) {
    command(NEW_PLAN);
    Json *saved = copy(get(app.prefs, "estimatingListSpec"));
    Json *prefs = copy(get(app.prefs, "estimatingList"));
    for (int i = 0; i < 101; i++) {
        Json *row = create(plan(), "materialsListRows", level_id());
        char name[32];
        snprintf(name, sizeof name, "Group %03d", i);
        setstr(row, "category", name);
        setstr(row, "description", name);
        setnum(row, "qty", 2);
        setnum(row, "unitCost", i + 1);
    }
    changed(true);
    for (int i = 0; i < 2; i++) {
        Json *bad = node(i ? OBJECT : ARRAY);
        if (i) {
            setstr(bad, "_included", "preserve");
            setnum(bad, "grid", 22);
            setbool(bad, "extra", true);
        }
        put(app.prefs, "estimatingListSpec", bad);
        command(ESTIMATE);
        HWND h = workspace_find(ESTIMATE);
        CHECK(h && ListView_GetItemCount(GetDlgItem(h, 10)) >= 101);
        expect_inspector(L"Materials List Settings", settings_list);
        expect_prompt(L"Materials List Settings", L"Use these settings", IDYES);
        SendMessageW(h, WM_COMMAND, 23, 0);
        Json *spec = get(app.prefs, "estimatingListSpec");
        CHECK(is(spec, "fontSize", "large") && flag(get(spec, "grid"), "vertical"));
        CHECK(i ? is(spec, "_included", "preserve") && flag(spec, "extra") : !get(spec, "_included"));
        CHECK(count(get(spec, "columns")) > 10);
        if (i) {
            expect_inspector(L"Materials List Settings", settings_list);
            expect_prompt(L"Materials List Settings", L"Use these settings", IDYES);
            before_prompt_answer = replace_list_defaults_in_prompt;
            SendMessageW(h, WM_COMMAND, 23, 0);
            CHECK(!before_prompt_answer && is(get(app.prefs, "estimatingListSpec"), "other", "newer"));
            bool closed = false;
            CHECK(SetWindowSubclass(GetDlgItem(h, 10), close_list_during_refill, 560, (DWORD_PTR)&closed));
            SetDlgItemTextW(h, 22, L"Group 0");
            CHECK(closed && !workspace_find(ESTIMATE));
            if (!closed) {
                RemoveWindowSubclass(GetDlgItem(h, 10), close_list_during_refill, 560);
                workspace_close(h);
            }
        } else {
            workspace_close(h);
        }
    }
    if (saved)
        put(app.prefs, "estimatingListSpec", saved);
    else
        unset(app.prefs, "estimatingListSpec");
    if (prefs)
        put(app.prefs, "estimatingList", prefs);
    else
        unset(app.prefs, "estimatingList");
    CHECK(preferences_save());
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
/* A synthetic Open Architect profile written by an independent LevelDB.
   It has a local storage write batch with a deletion, an IndexedDB global
   database ID mapping, a compressed table and a compressed external template. */
static void profile_fixture(const wchar_t *root, bool create0) {
    static const struct {
        const wchar_t *name;
        const char *content;
    } files[] = {
        {L"IndexedDB", NULL},
        {L"Local Storage", NULL},
        {L"Local Storage\\leveldb", NULL},
        {L"Local Storage\\leveldb\\LOCK", ""},
        {L"Local Storage\\leveldb\\CURRENT", "TUFOSUZFU1QtMDAwMDAyCg=="},
        {L"IndexedDB\\file__0.indexeddb.blob", NULL},
        {L"Local Storage\\leveldb\\000003.log",
         "LCb+l74EAQEAAAAAAAAACAAAAAEeX2ZpbGU6Ly8AAWhvdXNlLWRlc2lnbmVyOnByZWZzEgF7InNob3dHcmlk"
         "Ijp0cnVlfQEiX2ZpbGU6Ly8AAWhvdXNlLWRlc2lnbmVyOnRlbXBsYXRlcxMBW3siaWQiOiJkZWxldGVkIn1d"
         "ACJfZmlsZTovLwABaG91c2UtZGVzaWduZXI6dGVtcGxhdGVzAStfaHR0cHM6Ly90ZXN0LmludmFsaWQAAWhv"
         "dXNlLWRlc2lnbmVyOnByZWZzIwF7InNob3dHcmlkIjp0cnVlLCJ1bnJlbGF0ZWQiOnRydWV9ASRfZmlsZTov"
         "LwABaG91c2UtZGVzaWduZXI6bXktZGVmYXVsdHNQAXsibWV0cmljIjp7InVuaXRzIjoibWV0cmljIiwic2V0"
         "dGluZ3MiOnsiY2VpbGluZ0hlaWdodCI6MTIzLjV9LCJzYXZlZCI6IjIwMjYifX0BJ19maWxlOi8vAAFob3Vz"
         "ZS1kZXNpZ25lcjp1c2VyLW1hdGVyaWFsc88CAVt7Im1hdGVyaWFsIjp7ImlkIjoidXNlcjozOTEiLCJuYW1l"
         "IjoiQ2Fm6SIsImNvbG9yIjoiI2ZlMDAxMiJ9fSx7Im1hdGVyaWFsIjp7ImlkIjoidXNlcjozOTIiLCJuYW1l"
         "IjoiRmxvb3IiLCJjb2xvciI6IiNmZmY5OTkiLCJ0ZXh0dXJlIjoiYXNzZXQ6MSJ9LCJpbWFnZSI6eyJpZCI6"
         "IjEiLCJuYW1lIjoiU21hbGwiLCJkYXRhVXJsIjoiZGF0YTppbWFnZS9wbmc7YmFzZTY0LGlWQk9SdzBLR2dv"
         "QUFBQU5TVWhFVWdBQUFBRUFBQUFCQ0FZQUFBQWZGY1NKQUFBQURVbEVRVlI0Mm1QOHo4QlFEd0FFaFFHQWhL"
         "bU1JUUFBQUFCSlJVNUVya0pnZ2c9PSIsIndpZHRoIjoxLCJoZWlnaHQiOjF9fV0BHl9maWxlOi8vAAFob3Vz"
         "ZS1kZXNpZ25lcjpwcmVmc/kCAHsAIgBzAGgAbwB3AEcAcgBpAGQAIgA6AGYAYQBsAHMAZQAsACIAYQBuAGcA"
         "bABlAFMAdABlAHAAIgA6ADMAMAAsACIAYQB1AHQAbwBzAGEAdgBlACIAOgBmAGEAbABzAGUALAAiAG4AZQB3"
         "AFAAbABhAG4AVQBuAGkAdABzACIAOgAiAG0AZQB0AHIAaQBjACIALAAiAGQAZQBmAGEAdQBsAHQATQBlAHQA"
         "cgBpAGMAVABlAG0AcABsAGEAdABlACIAOgAiAGwAZQBnAGEAYwB5ACIALAAiAHIAZQBjAGUAbgB0AEYAaQBs"
         "AGUAcwAiADoAWwAiAGYAYQBrAGUALgBoAG8AdQBzAGUAIgBdACwAIgB1AG4AZABvAEUAbgBhAGIAbABlAGQA"
         "IgA6AGYAYQBsAHMAZQAsACIAdgBpAGUAdwBDAG8AbABvAHIAcwAiADoAewAiAHMAbgBhAHAAIgA6ACIAIwAy"
         "ADMANAA1ADYANwAiAH0AfQABKl9maWxlOi8vAAFob3VzZS1kZXNpZ25lcjp0b29sYmFyLWxhc3QtdXNlZBkB"
         "eyJ3YWxscyI6IndhbGxFeHRlcmlvciJ9"},
        {L"IndexedDB\\file__0.indexeddb.blob\\3", NULL},
        {L"IndexedDB\\file__0.indexeddb.leveldb", NULL},
        {L"Local Storage\\leveldb\\MANIFEST-000002",
         "Vvm4+BwAAQEabGV2ZWxkYi5CeXRld2lzZUNvbXBhcmF0b3KknIu+CAABAgMJAAMEBAA="},
        {L"IndexedDB\\file__0.indexeddb.blob\\3\\ab", NULL},
        {L"IndexedDB\\file__0.indexeddb.leveldb\\LOCK", ""},
        {L"IndexedDB\\file__0.indexeddb.blob\\3\\ab\\ab37",
         "/xECiwMM/xX+AB0BuP8PAGP2AlsAewAiAGkAZAAiADoAIgBsAGUAZwBhAGMAeQAiACwAIgBuAGEAbQBlDSBI"
         "RAByAGEAdwBpAG4AZwAgAABOIgUmIHUAbgBpAHQAcw0oKG0AZQB0AHIAaQBjDUgYcABsAGEAbgUgAXQodgBl"
         "AHIAcwBpAG8NFgAymkoAGHcAYQBsAGwNbAhbAF0FOAhsAGUFVBkYAWYu2gAJqgxuAGEAAZ4J8GRGAGwAbwBv"
         "AHIAIAAxACIAfQBdAH0AfQAsADY+ABBiAGEAZFJCADBOAG8AdAAgAGEAIABkMh4BCXA2+AAUfQB9AF0A"},
        {L"IndexedDB\\file__0.indexeddb.leveldb\\CURRENT", "TUFOSUZFU1QtMDAwMDAyCg=="},
        {L"IndexedDB\\file__0.indexeddb.leveldb\\000004.log", ""},
        {L"IndexedDB\\file__0.indexeddb.leveldb\\000005.ldb",
         "+wHgAD0BAAAAAMkJAGYAaQBsAGUAXwBfADAAQAAxDgBoAG8AdQBzAGUALQBkAGUAcwBpAGcAbgBlAHIBBTc4"
         "AAADAQ4EAwAAMgEAAQIACQFUawB2Ah4HAQEBCQB0AGUAbQBwAGwAYQUMCHMBBAkkKAH/EQH5AQADHVUDUicA"
         "AAMJJyAAt9YCJwBhAHAFRAhpAGMFSMhpAG8AbgAvAHYAbgBkAC4AYgBsAGkAbgBrAC0AaQBkAGIALQB2AGEA"
         "bAB1AGUALQB3AHINRDBlAHL5AQAAAAABAAAAAULnzW4CxyQGHoIGHwYAAAAACQAAAAsAEarONgAiA2ZpbHRl"
         "ci5sZXZlbGRiLkJ1aWx0aW5CbG9vbUZpbHRlcjLdARIAAAAAAQAAAABwDGscAAkDAQH/////////ANgBAAAA"
         "AAEAAAAAhq6xn/QBMKkCFwAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAABX+4CLJHVH2w=="},
        {L"IndexedDB\\file__0.indexeddb.leveldb\\MANIFEST-000002",
         "Vvm4+BwAAQEabGV2ZWxkYi5CeXRld2lzZUNvbXBhcmF0b3KknIu+CAABAgMJAAMEBAD/Hg/0bAABAgQJAAMG"
         "BAQHAgX1Aj0AAAAAyQkAZgBpAGwAZQBfAF8AMABAADEOAGgAbwB1AHMAZQAtAGQAZQBzAGkAZwBuAGUAcgEB"
         "AAAAAAAAIAADAQMBCQB0AGUAbQBwAGwAYQB0AGUAcwEDAAAAAAAA"},
    };
    if (create0)
        CHECK(CreateDirectoryW(root, NULL));
    for (int j = 0; j < COUNT(files); j++) {
        int i = create0 ? j : COUNT(files) - j - 1;
        wchar_t file[1024];
        swprintf(file, COUNT(file), L"%ls\\%ls", root, files[i].name);
        if (!files[i].content) {
            CHECK(create0 ? CreateDirectoryW(file, NULL) : RemoveDirectoryW(file));
        } else if (!create0) {
            CHECK(DeleteFileW(file));
        } else {
            BYTE bytes[2048];
            DWORD n = sizeof bytes;
            const char *text0 = files[i].content;
            if (*text0)
                CHECK(CryptStringToBinaryA(text0, 0, CRYPT_STRING_BASE64, bytes, &n, NULL, NULL));
            else
                n = 0;
            FILE *f = _wfopen(file, L"wbx");
            CHECK(f && fwrite(bytes, 1, n, f) == n && fclose(f) == 0);
        }
    }
    if (!create0)
        CHECK(RemoveDirectoryW(root));
}
static int earlier_review(HWND h) {
    inspector_page(h, L"Import");
    CHECK(IsDlgButtonChecked(h, 302) && IsDlgButtonChecked(h, 303) && IsDlgButtonChecked(h, 304));
    CHECK(!IsDlgButtonChecked(h, 305));
    return IDOK;
}
static int earlier_cancel(HWND h) {
    CHECK(earlier_review(h) == IDOK);
    return IDCANCEL;
}
static int earlier_replace(HWND h) {
    inspector_page(h, L"Import");
    CHECK(IsDlgButtonChecked(h, 304) && !IsDlgButtonChecked(h, 305));
    inspector_check(h, 5, true);
    return IDOK;
}
static int earlier_changed(HWND h) {
    CHECK(earlier_review(h) == IDOK);
    import_profile();
    setstr(app.templates, "reviewEdit", "newer");
    return IDOK;
}
static int earlier_path_changed(HWND h) {
    CHECK(earlier_review(h) == IDOK);
    *app.catalog_path = 0;
    return IDOK;
}
static int earlier_prefs_changed(HWND h) {
    CHECK(earlier_review(h) == IDOK);
    setnum(app.prefs, "angleStep", 15);
    return IDOK;
}
static int earlier_catalog_test(HWND h) {
    setstr(app.prefs, "localDialog", "keep");
    CHECK(earlier_review(h) == IDOK);
    inspector_check(h, 2, false);
    return IDOK;
}
static void profile_commands(const wchar_t *dir) {
    command(NEW_PLAN);
    CHECK(!*app.roaming && wcslen(dir) < COUNT(app.roaming) && menu_enabled(IMPORT_PROFILE));
    CHECK(command_id("@IMPORT_PROFILE") == IMPORT_PROFILE);
    expect_prompt(L"HomeCraft", L"No earlier", IDOK);
    command(IMPORT_PROFILE);
    wcscpy(app.roaming, dir);
    wchar_t root[1024], name[1024], catalog[1024], templates[1024];
    wcscpy(catalog, app.catalog_path);
    wcscpy(templates, app.templates_path);
    swprintf(app.catalog_path, COUNT(app.catalog_path), L"%ls\\new-materials.json", dir);
    swprintf(app.templates_path, COUNT(app.templates_path), L"%ls\\new-templates.json", dir);
    swprintf(root, COUNT(root), L"%ls\\Open Architect", dir);
    profile_fixture(root, true);
    bool partial;
    Json *raw = read_earlier_profile(root, &partial);
    CHECK(!partial && !get(raw, "templates") && !flag(get(raw, "prefs"), "unrelated"));
    CHECK(!flag(get(raw, "prefs"), "showGrid") && count(get(raw, "user-materials")) == 2);
    CHECK(count(get(raw, "idb:templates")) == 2 &&
          is(at(get(raw, "idb:templates"), 0), "name", "Drawing \xe4\xb8\x80"));
    uint64_t source = json_stamp(0, raw);
    drop(raw);
    raw = read_earlier_profile(root, NULL);
    CHECK(json_stamp(0, raw) == source);
    drop(raw);
    swprintf(name, COUNT(name), L"%ls\\Local Storage\\leveldb\\LOCK", root);
    HANDLE busy = CreateFileW(name, GENERIC_READ, 0, NULL, OPEN_EXISTING, 0, NULL);
    CHECK(busy != INVALID_HANDLE_VALUE);
    raw = read_earlier_profile(root, &partial);
    CHECK(partial && !get(raw, "prefs") && get(raw, "idb:templates"));
    drop(raw);
    CHECK(CloseHandle(busy));
    Json *saved = copy(app.prefs), *library = app.templates, *materials = app.catalog;
    app.templates = node(OBJECT);
    put(app.templates, "items", node(ARRAY));
    app.catalog = node(OBJECT);
    setbool(app.prefs, "showGrid", true);
    setbool(app.prefs, "autosave", true);
    setbool(app.prefs, "undoEnabled", true);
    unset(app.prefs, "angleStep");
    unset(app.prefs, "defaultMetricTemplate");
    unset(app.prefs, "lastChildTools");
    uint64_t stamp = json_stamp(0, plan()), files = json_stamp(0, get(app.prefs, "recentFiles"));
    wchar_t alternate[1024];
    swprintf(alternate, COUNT(alternate), L"%ls\\Open 3D House Designer", dir);
    swprintf(name, COUNT(name), L"%ls\\Local Storage", alternate);
    CHECK(CreateDirectoryW(alternate, NULL) && CreateDirectoryW(name, NULL));
    expect_choice(L"Earlier Profiles", NULL);
    command(IMPORT_PROFILE);
    expect_choice(L"Earlier Profiles", L"Open 3D House Designer");
    expect_prompt(L"HomeCraft", L"No new templates", IDOK);
    command(IMPORT_PROFILE);
    expect_choice(L"Earlier Profiles", L"Open Architect");
    expect_inspector(L"Import Earlier Data", earlier_cancel);
    command(IMPORT_PROFILE);
    CHECK(RemoveDirectoryW(name) && RemoveDirectoryW(alternate));
    expect_inspector(L"Import Earlier Data", earlier_changed);
    expect_prompt(L"HomeCraft", L"profile changed during review", IDOK);
    command(IMPORT_PROFILE);
    CHECK(is(app.templates, "reviewEdit", "newer"));
    unset(app.templates, "reviewEdit");
    expect_inspector(L"Import Earlier Data", earlier_path_changed);
    expect_prompt(L"HomeCraft", L"profile changed during review", IDOK);
    command(IMPORT_PROFILE);
    CHECK(!*app.catalog_path);
    swprintf(app.catalog_path, COUNT(app.catalog_path), L"%ls\\new-materials.json", dir);
    expect_inspector(L"Import Earlier Data", earlier_prefs_changed);
    expect_prompt(L"HomeCraft", L"profile changed during review", IDOK);
    command(IMPORT_PROFILE);
    CHECK(num(app.prefs, "angleStep") == 15);
    unset(app.prefs, "angleStep");
    CHECK(!count(get(app.templates, "items")) && !count(app.catalog) && !get(app.prefs, "angleStep"));
    CHECK(GetFileAttributesW(app.catalog_path) == INVALID_FILE_ATTRIBUTES &&
          GetFileAttributesW(app.templates_path) == INVALID_FILE_ATTRIBUTES);
    // A locked catalog stays intact. Unchecked templates stay out of the
    // default selection even when preferences are accepted in the same import.
    FILE *old = _wfopen(app.catalog_path, L"wbx");
    CHECK(old && fputs("{\"sentinel\":7}", old) >= 0 && !fclose(old));
    busy = CreateFileW(app.catalog_path, GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0, NULL);
    CHECK(busy != INVALID_HANDLE_VALUE);
    expect_inspector(L"Import Earlier Data", earlier_catalog_test);
    expect_prompt(L"Import Earlier Data", L"material catalog was left unchanged", IDOK);
    command(IMPORT_PROFILE);
    CHECK(CloseHandle(busy) && !count(app.catalog) && !count(get(app.templates, "items")));
    Json *preserved = read_plan(app.catalog_path);
    CHECK(num(preserved, "sentinel") == 7 && !get(app.prefs, "defaultMetricTemplate"));
    CHECK(num(app.prefs, "angleStep") == 30 && DeleteFileW(app.catalog_path));
    CHECK(is(app.prefs, "localDialog", "keep"));
    unset(app.prefs, "localDialog");
    drop(preserved);
    expect_inspector(L"Import Earlier Data", earlier_review);
    expect_prompt(L"Import Earlier Data", L"Templates added    1", IDOK);
    command(IMPORT_PROFILE);
    CHECK(count(get(app.templates, "items")) == 1 && count(get(app.catalog, "customMaterials")) == 2);
    CHECK(count(get(app.catalog, "textures")) == 1 &&
          is(get(app.prefs, "lastChildTools"), "walls", "wallExterior"));
    CHECK(flag(app.prefs, "showGrid") && flag(app.prefs, "autosave") && flag(app.prefs, "undoEnabled"));
    CHECK(num(app.prefs, "angleStep") == 30 && is(app.prefs, "defaultMetricTemplate", "legacy"));
    CHECK(is(at(get(app.catalog, "customMaterials"), 0), "name", "Caf\xc3\xa9"));
    CHECK(num(property(app.templates, "metric.settings"), "ceilingHeight") == 123.5);
    Json *chosen = at(get(app.templates, "items"), 0);
    CHECK(is(chosen, "units", "metric") && is(chosen, "id", "legacy"));
    Json *new_plan = plan_from_template(chosen, true);
    CHECK(num(settings(new_plan), "ceilingHeight") == 123.5 && metric_plan(new_plan));
    drop(new_plan);
    expect_inspector(L"Import Earlier Data", earlier_replace);
    expect_prompt(L"Import Earlier Data", L"Templates added    0", IDOK);
    command(IMPORT_PROFILE);
    CHECK(!app.grid && !flag(app.prefs, "showGrid") && flag(app.prefs, "autosave") &&
          flag(app.prefs, "undoEnabled"));
    CHECK(json_stamp(0, plan()) == stamp && !dirty(&app.doc) &&
          json_stamp(0, get(app.prefs, "recentFiles")) == files);
    Json *loaded = read_plan(app.templates_path);
    CHECK(count(get(loaded, "items")) == 1 && get(loaded, "metric"));
    drop(loaded);
    loaded = read_plan(app.catalog_path);
    CHECK(count(get(loaded, "customMaterials")) == 2 && count(get(loaded, "textures")) == 1);
    drop(loaded);
    raw = read_earlier_profile(root, &partial);
    CHECK(!partial && json_stamp(0, raw) == source);
    drop(raw);
    // Reject a damaged table instead of using an older version of its data.
    swprintf(name, COUNT(name), L"%ls\\IndexedDB\\file__0.indexeddb.leveldb\\000005.ldb", root);
    FILE *broken = _wfopen(name, L"r+b");
    CHECK(broken && fputc(255, broken) == 255 && !fclose(broken));
    raw = read_earlier_profile(root, &partial);
    CHECK(partial && !get(raw, "idb:templates") && get(raw, "prefs"));
    drop(raw);
    profile_fixture(root, false);
    CHECK(DeleteFileW(app.catalog_path) && DeleteFileW(app.templates_path));
    wcscpy(app.catalog_path, catalog);
    wcscpy(app.templates_path, templates);
    *app.roaming = 0;
    drop(app.prefs);
    drop(app.catalog);
    drop(app.templates);
    app.prefs = saved;
    app.catalog = materials;
    app.templates = library;
    preferences_apply();
    theme_update();
    arrange_windows();
    update_ui();
    CHECK(preferences_save());
    check_ui_idle();
}

static int all_plan_pdf(HWND h) {
    inspector_page(h, L"Plan");
    inspector_choose(h, 0, L"All floors (one page each)");
    inspector_choose(h, 2, L"Fit at standard scale");
    render_diagram(h);
    return IDOK;
}
static int all_plan_print(HWND h) {
    all_plan_pdf(h);
    inspector_page(h, L"Output");
    inspector_choose(h, 2, L"Fit to paper");
    render_diagram(h);
    return IDOK;
}
static void plan_output_commands(const wchar_t *dir) {
    command(NEW_PLAN);
    command(SELECT_TOOL);
    room_box(0, 0, 240, 180);
    Json *upper = add_level(plan(), floor_data(), false);
    CHECK(upper && wall_add(plan(), id(upper), v(80, 40), v(140, 40), 6, "wall"));
    changed(true);
    uint64_t stamp = json_stamp(0, plan());
    print_test = (PrintTest){L"Drawings", letter_area};
    expect_inspector(L"Print Floor Plan", all_plan_print);
    command(PRINT_PLAN);
    CHECK(print_test.pages == 2 && !print_test.name && app.level == 0);
    wchar_t absent[MAX_PATH], path[MAX_PATH];
    CHECK(swprintf(absent, COUNT(absent), L"%ls\\no-folder\\print.pdf", dir) > 0);
    CHECK(swprintf(path, COUNT(path), L"%ls\\all floors.pdf", dir) > 0);
    expect_inspector(L"Export Floor Plan as PDF", all_plan_pdf);
    expect_file(true, L"pdf", absent);
    expect_prompt(L"Layout Sheets", L"Could not save the complete PDF", IDOK);
    command(LY_PLAN_PDF);
    CHECK(GetFileAttributesW(absent) == INVALID_FILE_ATTRIBUTES);
    expect_inspector(L"Export Floor Plan as PDF", all_plan_pdf);
    expect_file(true, L"pdf", path);
    command(LY_PLAN_PDF);
    FILE *pdf = _wfopen(path, L"rb");
    char header[80] = {0};
    CHECK(pdf && fread(header, 1, 5, pdf) == 5 && !strcmp(header, "%PDF-"));
    CHECK(!fseek(pdf, -24, SEEK_END) && fread(header, 1, 24, pdf) == 24 && strstr(header, "%%EOF") &&
          !fclose(pdf));
    CHECK(DeleteFileW(path) && stamp == json_stamp(0, plan()) && app.level == 0);
    expect_prompt(L"HomeCraft", L"Save changes", IDNO);
    command(NEW_PLAN);
    check_ui_idle();
}
// A native list may keep its old small icons even after replacing the
// large ones. Repositioning the same panel may also reenter this send.
static LRESULT CALLBACK resize_catalog_images(HWND h, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR tag,
                                              DWORD_PTR data) {
    if (msg == LVM_SETIMAGELIST && wp == LVSIL_SMALL) {
        CHECK(RemoveWindowSubclass(h, resize_catalog_images, tag));
        if (tag == 801)
            return 0;
        browser_position(P_BROWSER, *(RECT *)data, true);
    }
    return DefSubclassProc(h, msg, wp, lp);
}
static void interrupted_catalog_scale(HWND browser) {
    HWND list = GetDlgItem(browser, 60);
    HIMAGELIST previous = ListView_GetImageList(list, LVSIL_SMALL);
    RECT original;
    CHECK(list && previous && GetWindowRect(browser, &original));
    MapWindowPoints(NULL, GetParent(browser), (POINT *)&original, 2);
    int saved = app.dpi, width, height;
    CHECK(SetWindowSubclass(list, resize_catalog_images, 801, 0));
    app.dpi = ui_dpi() == 144 ? 120 : 144;
    browser_position(P_BROWSER, original, true);
    CHECK(ListView_GetImageList(list, LVSIL_SMALL) == previous);
    CHECK(ImageList_GetIconSize(previous, &width, &height) && width == height);
    RECT shifted = original;
    OffsetRect(&shifted, 3, 2);
    CHECK(SetWindowSubclass(list, resize_catalog_images, 802, (DWORD_PTR)&shifted));
    browser_position(P_BROWSER, original, true);
    HIMAGELIST current = ListView_GetImageList(list, LVSIL_SMALL);
    CHECK(current && current != previous && ImageList_GetIconSize(current, &width, &height));
    CHECK(width == ui_px(18) && width == height);
    RECT placed;
    CHECK(GetWindowRect(browser, &placed));
    MapWindowPoints(NULL, GetParent(browser), (POINT *)&placed, 2);
    CHECK(EqualRect(&placed, &shifted));
    app.dpi = saved;
    browser_position(P_BROWSER, original, true);
}

// The simulated monitor can be larger than the build runner's desktop.
// Let the hidden host accept the entire suggested rectangle at each DPI.
static LRESULT CALLBACK dpi_test_monitor(HWND h, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR tag,
                                         DWORD_PTR data) {
    (void)tag;
    (void)data;
    LRESULT result = DefSubclassProc(h, msg, wp, lp);
    if (msg == WM_GETMINMAXINFO) {
        MINMAXINFO *limits = (MINMAXINFO *)lp;
        if (limits->ptMaxTrackSize.x < 2640)
            limits->ptMaxTrackSize.x = 2640;
        if (limits->ptMaxTrackSize.y < 1720)
            limits->ptMaxTrackSize.y = 1720;
    }
    return result;
}
static void dpi_commands(void) {
    command(NEW_PLAN);
    command(BAR_CONFIG);
    command(BAR_RESET);
    command(BAR_SIZE + 1);
    command(DOCK_RESTORE);
    CHECK(panel_visible(P_BROWSER) && panel_visible(P_PALETTE));
    RECT saved = {-1890, 70, -690, 870}, work = {-1920, 30, 0, 1080};
    RECT restored = desktop_bounds(saved, 96, 144, work);
    CHECK(restored.left == -1890 && restored.right == -90 && restored.top == 30 && restored.bottom == 1080);
    saved = (RECT){350, 20, 2990, 1740};
    restored = desktop_bounds(saved, 192, 96, (RECT){0, 0, 1600, 900});
    CHECK(restored.left == 280 && restored.right == 1600 && restored.top == 20 && restored.bottom == 880);
    RECT original;
    CHECK(GetWindowRect(app.main, &original));
    int start = ui_dpi();
    app.zoom_count = 0;
    app.zoom = 1.5;
    V center = app.center = v(-127, 315);
    command(ZOOM_IN);
    CHECK(app.zoom_count == 1 && fabs(app.zoom - 1.8) < 1e-9);
    HWND browser = browser_control(P_BROWSER, 0);
    interrupted_catalog_scale(browser);
    HMENU menu = GetSubMenu(GetMenu(app.main), 0);
    int densities[] = {144, 192, 120, 96, start};
    CHECK(SetWindowSubclass(app.main, dpi_test_monitor, 803, 0));
    for (int i = 0; i < COUNT(densities); i++) {
        int dpi = densities[i];
        RECT box = {15, 21, 15 + MulDiv(1320, dpi, 96), 21 + MulDiv(860, dpi, 96)};
        if (i == COUNT(densities) - 1)
            box = original;
        SendMessageW(app.main, WM_DPICHANGED, MAKEWPARAM(dpi, dpi), (LPARAM)&box);
        CHECK(ui_dpi() == dpi && !IsWindowVisible(app.main));
        RECT surface;
        CHECK(GetWindowRect(app.main, &surface) && EqualRect(&surface, &box));
        CHECK(fabs(app.zoom - 1.8 * dpi / start) < 1e-7 && dist(app.center, center) < 1e-7);
        CHECK(fabs(app.zoom_history[0].scale - 1.5 * dpi / start) < 1e-7);
        LOGFONTW lf = {0};
        CHECK(GetObjectW(app.font, sizeof lf, &lf) && lf.lfHeight == -MulDiv(14, dpi, 96));
        CHECK((HFONT)SendMessageW(app.view_list, WM_GETFONT, 0, 0) == app.font);
        CHECK((HFONT)SendMessageW(GetDlgItem(browser, 1), WM_GETFONT, 0, 0) == app.font);
        CHECK(GetClientRect(app.status, &surface) && surface.bottom == ui_px(24));
        CHECK(GetClientRect(app.tab, &surface) && surface.bottom == ui_px(27));
        RECT tab = tab_rect(0);
        CHECK(tab.right - tab.left <= ui_px(280) + 4);
        CHECK(main_menu_popup(menu, PLAN_VIEW) && GetMenuState(menu, NEW_PLAN, MF_BYCOMMAND) != (UINT)-1);
        int width, height;
        HWND toolbar = band_control(bars_host(), 0);
        HIMAGELIST icons = (HIMAGELIST)SendMessageW(toolbar, TB_GETIMAGELIST, 0, 0);
        CHECK(ImageList_GetIconSize(icons, &width, &height) && width == ui_px(20) && height == width);
        CHECK(num(app.prefs, "toolbarButtonSize") == 20);
        CHECK(panel_visible(P_BROWSER) && num(right_dock(), "width") == 300);
        CHECK(GetClientRect(browser, &surface) && abs(surface.right - ui_px(300)) <= 1);
        RECT search = control_bounds(browser, 1);
        CHECK(abs(search.bottom - search.top - ui_px(25)) <= 1 && abs(search.top - ui_px(4)) <= 1);
        HWND list = GetDlgItem(browser, 60);
        icons = ListView_GetImageList(list, LVSIL_NORMAL);
        CHECK(ImageList_GetIconSize(icons, &width, &height) && width == ui_px(56) && width == height);
        icons = ListView_GetImageList(list, LVSIL_SMALL);
        CHECK(ImageList_GetIconSize(icons, &width, &height) && width == ui_px(18) && width == height);
        CHECK(ListView_GetItemCount(list) > 0);
        CHECK(GetClientRect(app.canvas, &surface) && surface.right > ui_px(400) && surface.bottom > ui_px(220));
        if (dpi == 192) {
            HWND sash = split_handle(true);
            RECT left, edge;
            CHECK(GetWindowRect(panel_host(P_PALETTE), &left));
            CHECK(GetWindowRect(sash, &edge));
            bool left_side = edge.left <= left.right + ui_px(5);
            drag(sash, 2, 2, left_side ? 82 : -78, 2);
            Json *d = property(app.prefs, left_side ? "sideWindows.docks.left" : "sideWindows.docks.right");
            CHECK(num(d, "width") == (left_side ? 260 : 340));
            command(DOCK_RESTORE);
        }
    }
    CHECK(RemoveWindowSubclass(app.main, dpi_test_monitor, 803));
    command(ZOOM_BACK);
    CHECK(!app.zoom_count && fabs(app.zoom - 1.5) < 1e-7 && dist(app.center, center) < 1e-7);
    CHECK(ui_dpi() == start && !dirty(&app.doc));
    command(NEW_PLAN);
}
/* This driver sends gestures synchronously with no normal message loop.
   Let Windows controls process their own deferred work between groups.
   Leave WM_COMMAND and app messages for the tests that check them. */
static void dispatch_control_work(void) {
    MSG msg;
    unsigned count = 0;
    while (PeekMessageW(&msg, NULL, WM_USER, WM_APP - 1, PM_REMOVE | PM_QS_POSTMESSAGE)) {
        if (!msg.hwnd || ++count > 65536)
            CHECK(msg.hwnd && count <= 65536);
        DispatchMessageW(&msg);
    }
}

/* The assistant only sees what is shared, and only the review applies it. */
static wchar_t assistant_dir[1024];
static char *assistant_file(const wchar_t *name) {
    wchar_t path[1200];
    swprintf(path, COUNT(path), L"%ls\\%ls", assistant_dir, name);
    HANDLE file = CreateFileW(path, GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0, NULL);
    if (file == INVALID_HANDLE_VALUE)
        return NULL;
    DWORD size = GetFileSize(file, NULL), got = 0;
    CHECK(size < 16 * 1024 * 1024);
    char *s = calloc(size + 1, 1);
    CHECK(s && ReadFile(file, s, size, &got, NULL) && got == size);
    CloseHandle(file);
    return s;
}
/* Run the server mode of the built program with files for its input and
   output. It ends when the input does. */
static char *assistant_session(const char *input) {
    wchar_t in[1200], out[1200], exe[1024], line[1100];
    swprintf(in, COUNT(in), L"%ls\\in.txt", assistant_dir);
    swprintf(out, COUNT(out), L"%ls\\out.txt", assistant_dir);
    CHECK(save_bytes(in, input));
    CHECK(GetModuleFileNameW(NULL, exe, COUNT(exe)));
    wchar_t *slash = wcsrchr(exe, L'\\');
    CHECK(slash && slash - exe < 900);
    wcscpy(slash + 1, L"homecraft.exe");
    swprintf(line, COUNT(line), L"\"%ls\" --mcp", exe);
    SECURITY_ATTRIBUTES shared = {sizeof shared, NULL, TRUE};
    STARTUPINFOW start = {.cb = sizeof start, .dwFlags = STARTF_USESTDHANDLES};
    start.hStdInput = CreateFileW(in, GENERIC_READ, FILE_SHARE_READ, &shared, OPEN_EXISTING, 0, NULL);
    start.hStdOutput = CreateFileW(out, GENERIC_WRITE, FILE_SHARE_READ, &shared, CREATE_ALWAYS, 0, NULL);
    start.hStdError = start.hStdOutput;
    CHECK(start.hStdInput != INVALID_HANDLE_VALUE && start.hStdOutput != INVALID_HANDLE_VALUE);
    PROCESS_INFORMATION child = {0};
    CHECK(CreateProcessW(exe, line, NULL, NULL, TRUE, CREATE_NO_WINDOW, NULL, NULL, &start, &child));
    CloseHandle(start.hStdInput);
    CloseHandle(start.hStdOutput);
    DWORD code = 1;
    if (WaitForSingleObject(child.hProcess, 60000) != WAIT_OBJECT_0)
        TerminateProcess(child.hProcess, 1);
    CHECK(GetExitCodeProcess(child.hProcess, &code) && !code);
    CloseHandle(child.hThread);
    CloseHandle(child.hProcess);
    char *reply = assistant_file(L"out.txt");
    CHECK(reply && DeleteFileW(in) && DeleteFileW(out));
    return reply;
}
static void assistant_propose(const char *changes) {
    char *file = assistant_file(L"Assistant\\shared.json");
    CHECK(file);
    Json *shared = parse(file, strlen(file));
    CHECK(shared && strlen(text(shared, "fingerprint")) == 16);
    static char input[8192];
    snprintf(input, sizeof input,
             "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"2025-06-18\"}}\n"
             "{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n"
             "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/call\",\"params\":{\"name\":\"propose_changes\","
             "\"arguments\":{\"fingerprint\":\"%s\",\"title\":\"Test\",\"changes\":%s}}}\n",
             text(shared, "fingerprint"), changes);
    char *reply = assistant_session(input);
    if (!strstr(reply, "\"isError\":false"))
        fprintf(stderr, "%s\n", reply);
    CHECK(strstr(reply, "\"protocolVersion\":\"2025-06-18\"") && strstr(reply, "\"isError\":false"));
    free(reply);
    free(file);
    drop(shared);
}
static bool assistant_row(HWND h, int row, const wchar_t *start) {
    wchar_t s[600];
    CHECK(ListBox_GetTextLen(GetDlgItem(h, 12), row) < COUNT(s));
    ListBox_GetText(GetDlgItem(h, 12), row, s);
    if (wcsncmp(s, start, wcslen(start)))
        fwprintf(stderr, L"Row %d: %ls\n", row, s);
    return !wcsncmp(s, start, wcslen(start));
}
static int review_new_room(HWND h) {
    CHECK(ListBox_GetCount(GetDlgItem(h, 12)) == 7);
    for (int i = 0; i < 7; i++)
        CHECK(assistant_row(h, i, L"Apply"));
    paint_control(h, 10);
    paint_control(h, 11);
    /* The door and its finish depend on the first wall. */
    CHECK(IsDlgButtonChecked(h, 13) == BST_CHECKED);
    dialog_press(h, 13);
    CHECK(IsDlgButtonChecked(h, 13) == BST_UNCHECKED);
    CHECK(assistant_row(h, 0, L"Skip") && assistant_row(h, 4, L"Cannot apply") && assistant_row(h, 5, L"Cannot apply"));
    dialog_pick(h, 12, 4);
    wchar_t s[2000];
    CHECK(GetDlgItemTextW(h, 14, s, COUNT(s)) && wcsstr(s, L"Needs change 1"));
    dialog_press(h, 16);
    CHECK(!IsWindowEnabled(GetDlgItem(h, IDOK)));
    dialog_press(h, 15);
    CHECK(assistant_row(h, 0, L"Apply") && IsWindowEnabled(GetDlgItem(h, IDOK)));
    dialog_pick(h, 12, 6);
    dialog_press(h, 13);
    CHECK(assistant_row(h, 6, L"Skip"));
    return IDOK;
}
static int review_conflict(HWND h) {
    CHECK(ListBox_GetCount(GetDlgItem(h, 12)) == 2);
    CHECK(assistant_row(h, 0, L"Conflict") && assistant_row(h, 1, L"Apply"));
    CHECK(IsDlgButtonChecked(h, 13) == BST_UNCHECKED);
    dialog_press(h, 15);
    CHECK(assistant_row(h, 0, L"Conflict"));
    return IDOK;
}
static int decline_changes(HWND h) {
    dialog_press(h, 18);
    return IDOK;
}
static int change_during_review(HWND h) {
    app.doc.revision++;
    (void)h;
    return IDOK;
}
static void assistant_commands(const wchar_t *dir) {
    const int cmd = command_id("tools.assistantReview");
    CHECK(cmd > 0);
    wchar_t old[1024], path[1200];
    DWORD n = GetEnvironmentVariableW(L"LOCALAPPDATA", old, COUNT(old));
    CHECK(n < COUNT(old));
    swprintf(path, COUNT(path), L"%ls\\local", dir);
    CHECK(CreateDirectoryW(path, NULL) && SetEnvironmentVariableW(L"LOCALAPPDATA", path));
    swprintf(assistant_dir, COUNT(assistant_dir), L"%ls\\HomeCraft", path);
    command(NEW_PLAN);
    /* Saying no shares nothing. */
    expect_choice(L"Design Assistant", L"Share this drawing");
    expect_prompt(L"Share Drawing", L"expires after 24 hours", IDNO);
    command(cmd);
    CHECK(!assistant_file(L"Assistant\\shared.json"));
    expect_choice(L"Design Assistant", L"Share only the current floor");
    expect_prompt(L"Share Drawing", L"private app data folder", IDYES);
    expect_prompt(L"HomeCraft", L"The drawing is shared", IDOK);
    command(cmd);
    CHECK(!dirty(&app.doc));

    char changes[4096];
    const char *floor = id(at(get(plan(), "levels"), app.level));
    snprintf(changes, sizeof changes,
             "[{\"action\":\"add\",\"ref\":\"a\",\"kind\":\"wall\",\"floor\":\"%s\",\"set\":{\"x1\":0,\"y1\":0,\"x2\":240,\"y2\":0}},"
             "{\"action\":\"add\",\"kind\":\"wall\",\"floor\":\"%s\",\"set\":{\"x1\":240,\"y1\":0,\"x2\":240,\"y2\":144}},"
             "{\"action\":\"add\",\"kind\":\"wall\",\"floor\":\"%s\",\"set\":{\"x1\":240,\"y1\":144,\"x2\":0,\"y2\":144}},"
             "{\"action\":\"add\",\"kind\":\"wall\",\"floor\":\"%s\",\"set\":{\"x1\":0,\"y1\":144,\"x2\":0,\"y2\":0}},"
             "{\"action\":\"add\",\"ref\":\"d\",\"kind\":\"door\",\"wall\":\"a\",\"set\":{\"offset\":60,\"width\":32}},"
             "{\"action\":\"set_material\",\"id\":\"d\",\"surface\":\"leaf\",\"material\":\"brick-red\"},"
             "{\"action\":\"add\",\"kind\":\"note\",\"floor\":\"%s\",\"set\":{\"x\":50,\"y\":50,\"text\":\"Skip me\"}}]",
             floor, floor, floor, floor, floor);
    assistant_propose(changes);
    CHECK(!count(get(plan(), "walls")) && !dirty(&app.doc));
    /* The first undo of a new plan settles the order of its fields. */
    setnum(plan(), "marker", 1);
    changed(true);
    command(UNDO);
    char *before = encode(plan());
    expect_choice(L"Design Assistant", L"Review proposed changes");
    expect_step((DialogStep){255, L"Review Assistant Changes", NULL, change_during_review});
    expect_prompt(L"HomeCraft", L"Nothing was applied", IDOK);
    command(cmd);
    CHECK(!count(get(plan(), "walls")));
    expect_choice(L"Design Assistant", L"Review proposed changes");
    expect_step((DialogStep){255, L"Review Assistant Changes", NULL, review_new_room});
    expect_prompt(L"Design Assistant", L"Share the updated drawing", IDYES);
    command(cmd);
    CHECK(count(get(plan(), "walls")) == 4 && count(get(plan(), "openings")) == 1);
    CHECK(!count(get(plan(), "annotations")) && dirty(&app.doc));
    CHECK(SAME(app.doc.history[app.doc.current].label, "Apply Assistant Changes"));
    command(UNDO);
    char *after = encode(plan());
    CHECK(before && after && !strcmp(before, after) && !dirty(&app.doc));
    free(before);
    free(after);
    command(REDO);
    CHECK(count(get(plan(), "walls")) == 4 && !assistant_file(L"Assistant\\changes.json"));

    /* An item edited after sharing is a conflict. The rest still applies. */
    char door[80], wall[80];
    snprintf(door, sizeof door, "%s", id(at(get(plan(), "openings"), 0)));
    snprintf(wall, sizeof wall, "%s", id(at(get(plan(), "walls"), 1)));
    snprintf(changes, sizeof changes,
             "[{\"action\":\"update\",\"id\":\"%s\",\"set\":{\"width\":36}},"
             "{\"action\":\"update\",\"id\":\"%s\",\"set\":{\"height\":120}}]", door, wall);
    assistant_propose(changes);
    setnum(at(get(plan(), "openings"), 0), "width", 30);
    changed(true);
    expect_choice(L"Design Assistant", L"Review proposed changes");
    expect_step((DialogStep){255, NULL, NULL, review_conflict});
    expect_prompt(L"Design Assistant", L"Share the updated drawing", IDYES);
    command(cmd);
    CHECK(num(find_id(get(plan(), "openings"), door), "width") == 30);
    CHECK(num(find_id(get(plan(), "walls"), wall), "height") == 120);
    assistant_propose(changes);
    expect_choice(L"Design Assistant", L"Review proposed changes");
    expect_step((DialogStep){255, NULL, NULL, decline_changes});
    command(cmd);
    CHECK(num(find_id(get(plan(), "openings"), door), "width") == 30);

    /* The assistant can read how its proposals ended. */
    char *reply = assistant_session("{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\","
                                    "\"params\":{\"name\":\"drawing_status\",\"arguments\":{}}}\n");
    CHECK(strstr(reply, "accepted") && strstr(reply, "conflict") && strstr(reply, "declined"));
    CHECK(!strstr(reply, "waitingForReview"));
    free(reply);
    expect_choice(L"Design Assistant", L"Stop sharing");
    expect_prompt(L"HomeCraft", L"Sharing has stopped", IDOK);
    command(cmd);
    CHECK(!assistant_file(L"Assistant\\shared.json"));

    command(UNDO);
    command(UNDO);
    command(UNDO);
    CHECK(!count(get(plan(), "walls")) && !dirty(&app.doc));
    swprintf(path, COUNT(path), L"%ls\\Assistant\\history.json", assistant_dir);
    CHECK(DeleteFileW(path));
    swprintf(path, COUNT(path), L"%ls\\Assistant", assistant_dir);
    CHECK(RemoveDirectoryW(path) && RemoveDirectoryW(assistant_dir));
    swprintf(path, COUNT(path), L"%ls\\local", dir);
    CHECK(RemoveDirectoryW(path) && SetEnvironmentVariableW(L"LOCALAPPDATA", n ? old : NULL));
    check_ui_idle();
}

#include "test_property_browser.h"
#include "test_view_labels.h"
#include "test_construction.h"
#include "test_drawing_check.h"
#include "test_office_standards.h"
#include "test_revisions.h"
#include "test_renovation.h"
#include "test_sheet_sets.h"
#include "test_estimate_review.h"
#include "test_redline_tasks.h"

int main(int argc, char **argv) {
    CHECK(argc <= 2);
    int runs = 0;
#define RUN_TEST(call)                                                                                         \
    do {                                                                                                       \
        if (argc == 1 ||                                                                                       \
            !strncmp(#call, argv[1], strcspn(#call, "(")) && strlen(argv[1]) == strcspn(#call, "(")) {         \
            runs++;                                                                                            \
            call;                                                                                              \
            dispatch_control_work();                                                                           \
            check_ui_idle();                                                                                   \
        }                                                                                                      \
    } while (0)
    HINSTANCE instance = GetModuleHandleW(NULL);
    HHOOK hook = SetWindowsHookExW(WH_CBT, no_dialog, NULL, GetCurrentThreadId());
    CHECK(hook);
    // Isolate simulated gestures from keys held when the test process starts.
    BYTE initial_keys[256] = {0};
    CHECK(SetKeyboardState(initial_keys));
    wchar_t dir[900], current[768];
    DWORD n = GetCurrentDirectoryW(COUNT(current), current);
    CHECK(n && n < COUNT(current));
    swprintf(dir, COUNT(dir), L"%ls\\shell-%lu-%llu", current, GetCurrentProcessId(), GetTickCount64());
    CHECK(CreateDirectoryW(dir, NULL));
    CHECK(desktop_init(instance, L"TestMessages", dir, NULL));
    // Archive creation and retention have their own filesystem suite.
    setstr(app.prefs, "autoArchive", "off");
    HWND host =
        CreateWindowExW(0, L"TestMessages", L"", 0, 0, 0, 1320, 860, HWND_MESSAGE, NULL, instance, NULL);
    CHECK(host && host == app.main && !IsWindowVisible(host));
    HICON logo = LoadIconW(instance, MAKEINTRESOURCEW(104));
    CHECK(logo && GetClassLongPtrW(host, GCLP_HICON) == (ULONG_PTR)logo);
    CHECK(app.status && app.canvas && app.gl && app.tab && GetParent(app.canvas) == host);
    CHECK(!IsWindowVisible(app.canvas) && !IsWindowVisible(app.gl));
    CHECK(view_count() == 1 && app.view == PLAN_VIEW && app.tool == SELECT_TOOL);
    RUN_TEST(file_commands(dir));
    RUN_TEST(camera_commands());
    RUN_TEST(edit_commands());
    RUN_TEST(modifier_commands());
    RUN_TEST(number_style_commands());
    RUN_TEST(save_commands(dir));
    RUN_TEST(recovery_commands(dir));
    RUN_TEST(legacy_recovery_commands(dir));
    RUN_TEST(layout_commands(dir));
    RUN_TEST(layout_view_commands());
    RUN_TEST(sheet_setup_commands());
    RUN_TEST(sheet_zoom_commands());
    RUN_TEST(relink_commands());
    RUN_TEST(svg_commands(dir));
    RUN_TEST(materials_commands(dir));
    RUN_TEST(saved_list_commands(dir));
    RUN_TEST(layer_lifetime_commands());
    RUN_TEST(layer_commands());
    RUN_TEST(delete_commands());
    RUN_TEST(catalog_commands());
    RUN_TEST(design_catalog_commands());
    RUN_TEST(library_clear_commands());
    RUN_TEST(x18_library_commands());
    RUN_TEST(x18_detail_commands());
    RUN_TEST(texture_commands(dir));
    RUN_TEST(project_commands());
    RUN_TEST(palette_commands());
    RUN_TEST(history_commands());
    RUN_TEST(keyboard_commands());
    RUN_TEST(help_commands());
    RUN_TEST(customization_commands());
    RUN_TEST(import_commands(dir));
    RUN_TEST(import_shortcuts(dir));
    RUN_TEST(project_import_commands(dir));
    RUN_TEST(estimate_import_commands(dir));
    RUN_TEST(redline_commands(dir));
    RUN_TEST(object_report_commands());
    RUN_TEST(search_commands());
    RUN_TEST(family_defaults_commands());
    RUN_TEST(defaults_commands());
    RUN_TEST(status_commands());
    RUN_TEST(toolbar_commands());
    RUN_TEST(dpi_commands());
    RUN_TEST(edit_bar_commands());
    RUN_TEST(docking_commands());
    RUN_TEST(view_commands());
    RUN_TEST(tiled_commands());
    RUN_TEST(workspace_commands());
    RUN_TEST(settings_commands(dir));
    RUN_TEST(preferences_commands(dir));
    RUN_TEST(template_commands(dir));
    RUN_TEST(template_library_commands(dir));
    RUN_TEST(level_commands());
    RUN_TEST(floor_prompt_commands());
    RUN_TEST(structure_commands());
    RUN_TEST(property_commands());
    RUN_TEST(estimate_panel_commands());
    RUN_TEST(library_routes());
    RUN_TEST(compact_commands());
    RUN_TEST(drawing_commands());
    RUN_TEST(placement_choice_commands());
    RUN_TEST(placement_tools());
    RUN_TEST(placement_default_commands());
    RUN_TEST(wall_type_commands());
    RUN_TEST(insulation_commands(dir));
    RUN_TEST(walkthrough_commands(dir));
    RUN_TEST(panorama_commands(dir));
    RUN_TEST(picture_commands(dir));
    RUN_TEST(face_commands());
    RUN_TEST(room_commands());
    RUN_TEST(platform_commands());
    RUN_TEST(porch_edge_commands());
    RUN_TEST(porch_shed_commands());
    RUN_TEST(porch_separate_roof_commands());
    RUN_TEST(porch_drag_commands());
    RUN_TEST(rail_finish_commands());
    RUN_TEST(editing_options_commands());
    RUN_TEST(area_commands());
    RUN_TEST(capture_commands());
    RUN_TEST(paste_commands());
    RUN_TEST(clipboard_links());
    RUN_TEST(clipboard_electrical());
    RUN_TEST(clipboard_identifiers());
    RUN_TEST(clipboard_resources());
    RUN_TEST(transform_commands());
    RUN_TEST(room_types_commands());
    RUN_TEST(trim_commands());
    RUN_TEST(replace_trim_commands());
    RUN_TEST(display_commands());
    RUN_TEST(ceiling_commands());
    RUN_TEST(opening_commands());
    RUN_TEST(wall_tool_commands());
    RUN_TEST(foundation_commands());
    RUN_TEST(gable_commands());
    RUN_TEST(entry_gable_commands());
    RUN_TEST(manual_drainage_commands());
    RUN_TEST(entry_drainage_commands());
    RUN_TEST(stairwell_commands());
    RUN_TEST(landscape_commands());
    RUN_TEST(context_commands());
    RUN_TEST(plan_menu_commands());
    RUN_TEST(cabinet_placement_commands());
    RUN_TEST(corner_trim_commands());
    RUN_TEST(manage_estimate_commands());
    RUN_TEST(layout_page_commands());
    RUN_TEST(navigation_commands());
    RUN_TEST(walk_key_commands());
    RUN_TEST(corner_view_commands(dir));
    RUN_TEST(reference_commands());
    RUN_TEST(sky_commands(dir));
    RUN_TEST(live_record_commands(dir));
    RUN_TEST(electrical_placement_commands());
    RUN_TEST(cad_chain_commands());
    RUN_TEST(painter_scope_commands(dir));
    RUN_TEST(material_generator_commands(dir));
    RUN_TEST(import_defaults_commands(dir));
    RUN_TEST(convert_trim_commands());
    RUN_TEST(fence_commands());
    RUN_TEST(stair_commands());
    RUN_TEST(framing_commands());
    RUN_TEST(member_commands());
    RUN_TEST(frame_line_commands());
    RUN_TEST(fit_commands());
    RUN_TEST(overview_commands());
    RUN_TEST(saved_camera_commands());
    RUN_TEST(framing_view_commands());
    RUN_TEST(model_export_commands(dir));
    RUN_TEST(exchange_commands(dir));
    RUN_TEST(drawing_exchange_commands(dir));
    RUN_TEST(painter_commands());
    RUN_TEST(wall_region_commands());
    RUN_TEST(routing_commands());
    RUN_TEST(light_commands());
    RUN_TEST(light_set_commands());
    RUN_TEST(light_table_commands());
    RUN_TEST(sun_study_commands(dir));
    RUN_TEST(device_commands());
    RUN_TEST(wiring_delete_commands());
    RUN_TEST(site_tool_commands());
    RUN_TEST(paving_commands());
    RUN_TEST(ceiling_slope_commands());
    RUN_TEST(roof_slope_commands());
    RUN_TEST(roof_join_commands());
    RUN_TEST(roof_opening_commands());
    RUN_TEST(build_roof_commands());
    RUN_TEST(shared_property_commands());
    RUN_TEST(linked_plan_commands());
    RUN_TEST(detail_browser_commands(dir));
    RUN_TEST(detail_sheet_commands());
    RUN_TEST(block_commands());
    RUN_TEST(coordinate_commands());
    RUN_TEST(conversion_commands());
    RUN_TEST(dimension_state_commands());
    RUN_TEST(dimension_commands());
    RUN_TEST(layer_paint_commands());
    RUN_TEST(terrain_tool_commands());
    RUN_TEST(macro_commands());
    RUN_TEST(macro_state_commands());
    RUN_TEST(annotation_state_commands());
    RUN_TEST(style_state_commands());
    RUN_TEST(plan_text_commands());
    RUN_TEST(search_state_commands());
    RUN_TEST(note_style_commands());
    RUN_TEST(inspector_commands());
    RUN_TEST(automatic_title_commands());
    RUN_TEST(printer_commands());
    RUN_TEST(plan_output_commands(dir));
    RUN_TEST(report_commands(dir));
    RUN_TEST(price_print_commands());
    RUN_TEST(damaged_list_commands());
    RUN_TEST(profile_commands(dir));
    RUN_TEST(survey_commands(dir));
    RUN_TEST(assistant_commands(dir));
    RUN_TEST(smart_macro_commands(dir));
    RUN_TEST(property_browser_commands(dir));
    RUN_TEST(view_labels_commands(dir));
    RUN_TEST(construction_commands(dir));
    RUN_TEST(drawing_check_commands(dir));
    RUN_TEST(office_standards_commands(dir));
    RUN_TEST(revisions_commands(dir));
    RUN_TEST(renovation_commands(dir));
    RUN_TEST(sheet_sets_commands(dir));
    RUN_TEST(estimate_review_commands(dir));
    RUN_TEST(redline_tasks_commands(dir));
#undef RUN_TEST
    CHECK(runs > 0);
    SendMessageW(host, WM_CLOSE, 0, 0);
    CHECK(!IsWindow(host));
    desktop_dispose();
    CHECK(!app.doc.plan && !app.lib.data && !app.prefs && !app.font && !app.rc && !app.dc);
    desktop_dispose();
    check_ui_idle();
    CHECK(DeleteFileW(app.preferences_path) || (argc == 2 && GetLastError() == ERROR_FILE_NOT_FOUND));
    CHECK(RemoveDirectoryW(dir));
    CHECK(UnhookWindowsHookEx(hook));
    printf("%d shell checks passed\n", checks);
    return 0;
}
