/* Both test programs host real controls only below HWND_MESSAGE. A prompt
   must match the next scripted answer. Abort before creating any other UI. */
#ifndef TEST_UI_H
#define TEST_UI_H
static LRESULT CALLBACK no_dialog(int code, WPARAM wp, LPARAM lp) {
    if (code == HCBT_CREATEWND) {
        CREATESTRUCTW *info = ((CBT_CREATEWNDW *)lp)->lpcs;
        wchar_t name[128] = {0};
        GetClassNameW((HWND)wp, name, COUNT(name));
        if (!(info->style & WS_CHILD) && (!wcscmp(name, L"#32770") || (info->style & WS_VISIBLE))) {
            fwprintf(stderr, L"FAILED unexpected top-level window %ls\n", name);
            exit(1);
        }
    }
    if (code == HCBT_ACTIVATE)
        return TRUE;
    return CallNextHookEx(NULL, code, wp, lp);
}

typedef struct {
    const wchar_t *title, *contains;
    int answer;
} TestAnswer;
static TestAnswer answers[16];
static int answer_count;
static bool (*verify_copy)(const char *text);
static bool (*verify_dib)(const BITMAPINFOHEADER *info, size_t size);
static const wchar_t *folder_expected;
static bool folder_result;
bool native_folder(HWND owner, const wchar_t *path) {
    CHECK(owner == app.main && !IsWindowVisible(owner) && folder_expected && path &&
          !wcscmp(path, folder_expected));
    folder_expected = NULL;
    return folder_result;
}
bool native_clipboard(HWND owner, UINT format, HGLOBAL mem) {
    CHECK(owner && !IsWindowVisible(owner) && mem);
    const void *data = GlobalLock(mem);
    CHECK(data);
    bool result = false;
    if (format == CF_UNICODETEXT) {
        CHECK(verify_copy);
        int n = WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, data, -1, NULL, 0, NULL, NULL);
        CHECK(n > 0);
        char *s = resize(NULL, (size_t)n);
        CHECK(WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, data, -1, s, n, NULL, NULL) == n);
        result = verify_copy(s);
        verify_copy = NULL;
        free(s);
    } else {
        CHECK(format == CF_DIB && verify_dib);
        result = verify_dib(data, GlobalSize(mem));
        verify_dib = NULL;
    }
    GlobalUnlock(mem);
    CHECK(!GlobalFree(mem));
    return result;
}
typedef struct {
    bool save;
    const wchar_t *extension, *result;
} TestFile;
static TestFile pending_files[16];
static int file_answers;
static void (*before_file_answer)(void);
static inline void expect_prompt(const wchar_t *title, const wchar_t *contains, int answer) {
    CHECK(title && answer_count < COUNT(answers));
    answers[answer_count++] = (TestAnswer){title, contains, answer};
}
// Exercise commands whose source can change while a modal prompt is open.
static void (*before_prompt_answer)(void);
int native_prompt(HWND owner, const wchar_t *message, const wchar_t *title, UINT flags) {
    (void)owner;
    (void)flags;
    if (!answer_count || wcscmp(answers[0].title, title) ||
        (answers[0].contains && !wcsstr(message, answers[0].contains))) {
        fwprintf(stderr, L"Unexpected prompt %ls: %ls\n", title, message);
        exit(1);
    }
    int choice = answers[0].answer;
    memmove(answers, answers + 1, (size_t)--answer_count * sizeof *answers);
    if (before_prompt_answer) {
        void (*run)(void) = before_prompt_answer;
        before_prompt_answer = NULL;
        run();
    }
    return choice;
}
static inline void expect_file(bool save, const wchar_t *ext, const wchar_t *result) {
    CHECK(file_answers < COUNT(pending_files));
    pending_files[file_answers++] = (TestFile){save, ext, result};
}
bool native_file(wchar_t *path, bool save, const wchar_t *ext, const wchar_t *filter) {
    CHECK(file_answers > 0 && save == pending_files[0].save && filter);
    TestFile test_file = pending_files[0];
    memmove(pending_files, pending_files + 1, (size_t)--file_answers * sizeof *pending_files);
    if (test_file.extension)
        CHECK(ext && !wcscmp(test_file.extension, ext));
    if (before_file_answer) {
        void (*run)(void) = before_file_answer;
        before_file_answer = NULL;
        run();
    }
    if (!test_file.result)
        return false;
    CHECK(wcslen(test_file.result) < 32768);
    wcscpy(path, test_file.result);
    return true;
}
static const wchar_t *popup_action;
static void (*before_popup_answer)(void);
static inline void expect_popup(const wchar_t *prefix) {
    CHECK(prefix && !popup_action);
    popup_action = prefix;
}
static int menu_match(HMENU menu, const wchar_t *prefix) {
    int n = GetMenuItemCount(menu);
    for (int i = 0; i < n; i++) {
        if (GetMenuState(menu, i, MF_BYPOSITION) & (MF_DISABLED | MF_GRAYED))
            continue;
        HMENU sub0 = GetSubMenu(menu, i);
        if (sub0) {
            int match = menu_match(sub0, prefix);
            if (match)
                return match;
        } else {
            wchar_t buf[512];
            if (GetMenuStringW(menu, i, buf, COUNT(buf), MF_BYPOSITION) &&
                !wcsncmp(buf, prefix, wcslen(prefix)))
                return (int)GetMenuItemID(menu, i);
        }
    }
    return 0;
}
int native_popup(HMENU menu, UINT flags, int x, int y, HWND owner) {
    (void)x;
    (void)y;
    CHECK(menu && popup_action && owner && !IsWindowVisible(owner));
    int cmd = menu_match(menu, popup_action);
    if (!cmd && *popup_action) {
        fwprintf(stderr, L"FAILED menu item %ls unavailable\n", popup_action);
        exit(1);
    }
    popup_action = NULL;
    if (before_popup_answer) {
        void (*run)(void) = before_popup_answer;
        before_popup_answer = NULL;
        run();
    }
    if (cmd && !(flags & TPM_RETURNCMD)) {
        PostMessageW(owner, WM_COMMAND, cmd, 0);
        return TRUE;
    }
    return cmd;
}
static HWND test_child_dialog(HINSTANCE instance, LPCWSTR resource, HWND parent, DLGPROC proc, LPARAM arg) {
    if (!instance)
        instance = GetModuleHandleW(NULL);
    HRSRC res = FindResourceW(instance, resource, RT_DIALOG);
    CHECK(res);
    DWORD bytes = SizeofResource(instance, res);
    CHECK(bytes > 26);
    DWORD *buffer = resize(NULL, bytes);
    memcpy(buffer, LockResource(LoadResource(instance, res)), bytes);
    CHECK(HIWORD(buffer[0]) == 0xffff && LOWORD(buffer[0]) == 1);
    buffer[2] = 0;
    buffer[3] = WS_CHILD | DS_CONTROL | (buffer[3] & DS_SETFONT);
    HWND h = CreateDialogIndirectParamW(instance, (DLGTEMPLATE *)buffer, parent, proc, arg);
    free(buffer);
    CHECK(h && GetParent(h) == parent && !IsWindowVisible(h));
    return h;
}
static HWND test_drop_target;
HWND native_drop_target(POINT point) {
    (void)point;
    return test_drop_target;
}
HWND native_modeless(HINSTANCE instance, LPCWSTR resource, HWND owner, DLGPROC proc, LPARAM arg) {
    if (IS_INTRESOURCE(resource) && LOWORD(resource) == 240)
        return test_child_dialog(instance, resource, owner, proc, arg);
    return CreateDialogParamW(instance, resource, owner, proc, arg);
}
static int expected_dialog;
static int (*dialog_test)(HWND);
INT_PTR native_modal(HINSTANCE instance, LPCWSTR resource, HWND owner, DLGPROC proc, LPARAM arg) {
    (void)owner;
    if (!dialog_test || !IS_INTRESOURCE(resource) || expected_dialog != LOWORD(resource)) {
        fprintf(stderr, "Unexpected modal dialog %u\n", LOWORD(resource));
        exit(1);
    }
    if (!instance)
        instance = GetModuleHandleW(NULL);
    // Keep the client origin at (0, 0) so saved window coordinates survive a test round trip.
    HWND parent = CreateWindowExW(0, L"STATIC", L"", WS_CHILD, 0, 0, 0, 0, HWND_MESSAGE, NULL, instance, NULL);
    CHECK(parent);
    HWND h = test_child_dialog(instance, resource, parent, proc, arg);
    int (*run)(HWND) = dialog_test;
    dialog_test = NULL;
    int result = run(h);
    if (LOWORD(resource) == 207 && result == IDOK)
        SendMessageW(h, WM_COMMAND, IDOK, (LPARAM)GetDlgItem(h, IDOK));
    CHECK(!IsWindowVisible(h) && DestroyWindow(parent));
    return result;
}

static inline void inspector_page(HWND h, const wchar_t *page) {
    int index = (int)SendDlgItemMessageW(h, 11, LB_FINDSTRINGEXACT, (WPARAM)-1, (LPARAM)page);
    CHECK(index >= 0);
    SendDlgItemMessageW(h, 11, LB_SETCURSEL, index, 0);
    SendMessageW(h, WM_COMMAND, MAKEWPARAM(11, LBN_SELCHANGE), (LPARAM)GetDlgItem(h, 11));
    wchar_t title[128];
    GetDlgItemTextW(h, 12, title, COUNT(title));
    CHECK(!wcscmp(title, page));
}
static inline void inspector_change(HWND h, int index, const wchar_t *value) {
    CHECK(SetDlgItemTextW(h, 300 + index, value));
    SendDlgItemMessageW(h, 300 + index, EM_SETMODIFY, TRUE, 0);
    SendMessageW(h, WM_TIMER, 36, 0);
}
static inline void inspector_choose(HWND h, int index, const wchar_t *value) {
    int n = (int)SendDlgItemMessageW(h, 300 + index, CB_FINDSTRINGEXACT, (WPARAM)-1, (LPARAM)value);
    CHECK(n >= 0);
    SendDlgItemMessageW(h, 300 + index, CB_SETCURSEL, n, 0);
    SendMessageW(h, WM_TIMER, 36, 0);
}
static inline void inspector_check(HWND h, int slot, bool yes) {
    CHECK(CheckDlgButton(h, 300 + slot, yes ? BST_CHECKED : BST_UNCHECKED));
    SendMessageW(h, WM_COMMAND, MAKEWPARAM(300 + slot, BN_CLICKED), (LPARAM)GetDlgItem(h, 300 + slot));
    SendMessageW(h, WM_TIMER, 36, 0);
}
typedef struct {
    const wchar_t *name;
    PrintArea area;
    int pages;
    void (*verify)(HENHMETAFILE page, int i);
} PrintTest;
static PrintTest print_test;
bool native_print(HWND owner, const wchar_t *name, PreparePrint prepare, PrintPage draw, void *state) {
    (void)owner;
    CHECK(print_test.name && name && wcsstr(name, print_test.name));
    print_test.name = NULL;
    int n = prepare(&print_test.area, state);
    print_test.pages = n;
    CHECK(n <= 256);
    for (int i = 0; i < n; i++) {
        HDC dc = CreateEnhMetaFileW(NULL, NULL, NULL, NULL);
        CHECK(dc);
        bool ok = draw(dc, i, state);
        HENHMETAFILE emf = CloseEnhMetaFile(dc);
        CHECK(emf);
        ENHMETAHEADER header = {0};
        CHECK(GetEnhMetaFileHeader(emf, sizeof header, &header));
        if (ok) {
            CHECK(header.nRecords > 4);
            if (print_test.verify)
                print_test.verify(emf, i);
        }
        CHECK(DeleteEnhMetaFile(emf));
        if (!ok)
            return false;
    }
    return n >= 0;
}
static void check_ui_idle(void) {
    CHECK(!print_test.name && !verify_copy && !verify_dib && !folder_expected);
    CHECK(!dialog_test && !answer_count && !file_answers && !before_file_answer && !popup_action && !before_popup_answer);
}
#endif
