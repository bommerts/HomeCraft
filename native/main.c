#include "desktop.h"

bool native_folder(HWND owner, const wchar_t *path) {
    return (INT_PTR)ShellExecuteW(owner, L"open", path, NULL, NULL, SW_SHOWNORMAL) > 32;
}
// Takes ownership of the block, whether or not Windows accepts it.
bool native_clipboard(HWND owner, UINT format, HGLOBAL mem) {
    if (!mem)
        return false;
    if (OpenClipboard(owner)) {
        bool accepted = EmptyClipboard() && SetClipboardData(format, mem);
        CloseClipboard();
        if (accepted)
            return true;
    }
    GlobalFree(mem);
    return false;
}
static HWND modal_owner(HWND owner) {
    HWND active = GetActiveWindow();
    if (owner == app.main && active && active != owner && !IsWindowEnabled(owner) &&
        GetAncestor(active, GA_ROOTOWNER) == owner)
        return active;
    return owner;
}
int native_prompt(HWND owner, const wchar_t *message, const wchar_t *title, UINT flags) {
    return MessageBoxW(modal_owner(owner), message, title, flags);
}
int native_popup(HMENU menu, UINT flags, int x, int y, HWND owner) {
    return TrackPopupMenu(menu, flags, x, y, 0, owner, NULL);
}
bool native_print(HWND owner, const wchar_t *name, PreparePrint prepare, PrintPage draw, void *state) {
    PRINTDLGW dlg = {.lStructSize = sizeof dlg,
                     .hwndOwner = modal_owner(owner),
                     .Flags = PD_RETURNDC | PD_NOPAGENUMS | PD_NOSELECTION | PD_USEDEVMODECOPIESANDCOLLATE};
    bool ok = PrintDlgW(&dlg) != 0;
    HDC dc = dlg.hDC;
    if (!ok)
        ok = CommDlgExtendedError() == 0;
    else if (!dc)
        ok = false;
    else {
        PrintArea area = {GetDeviceCaps(dc, HORZRES),         GetDeviceCaps(dc, VERTRES),
                          GetDeviceCaps(dc, LOGPIXELSX),      GetDeviceCaps(dc, LOGPIXELSY),
                          GetDeviceCaps(dc, PHYSICALWIDTH),   GetDeviceCaps(dc, PHYSICALHEIGHT),
                          GetDeviceCaps(dc, PHYSICALOFFSETX), GetDeviceCaps(dc, PHYSICALOFFSETY)};
        if (area.paper_width <= 0)
            area.paper_width = area.width;
        if (area.paper_height <= 0)
            area.paper_height = area.height;
        int pages = prepare(&area, state);
        ok = pages >= 0;
        if (pages > 0) {
            DOCINFOW info = {.cbSize = sizeof info, .lpszDocName = name};
            ok = StartDocW(dc, &info) > 0;
            if (ok) {
                for (int page = 0; page < pages && ok; page++) {
                    ok = StartPage(dc) > 0 && draw(dc, page, state) && EndPage(dc) > 0;
                }
                if (ok)
                    ok = EndDoc(dc) > 0;
                else
                    AbortDoc(dc);
            }
        }
    }
    if (dc)
        DeleteDC(dc);
    if (dlg.hDevMode)
        GlobalFree(dlg.hDevMode);
    if (dlg.hDevNames)
        GlobalFree(dlg.hDevNames);
    return ok;
}
bool native_file(wchar_t *path, bool save, const wchar_t *ext, const wchar_t *filter) {
    OPENFILENAMEW dlg = {0};
    dlg.lStructSize = sizeof dlg;
    dlg.hwndOwner = GetActiveWindow();
    if (!dlg.hwndOwner)
        dlg.hwndOwner = app.main;
    dlg.lpstrFilter = filter;
    dlg.lpstrDefExt = ext;
    dlg.lpstrFile = path;
    dlg.nMaxFile = PATH_CHARS;
    dlg.Flags =
        OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST | OFN_EXPLORER | (save ? OFN_OVERWRITEPROMPT : OFN_FILEMUSTEXIST);
    return (save ? GetSaveFileNameW(&dlg) : GetOpenFileNameW(&dlg)) != 0;
}

INT_PTR native_modal(HINSTANCE instance, LPCWSTR resource, HWND owner, DLGPROC proc, LPARAM arg) {
    return DialogBoxParamW(instance, resource, modal_owner(owner), proc, arg);
}
typedef struct {
    RECT bounds[64];
    int count;
} Screens;
static BOOL CALLBACK collect_screen(HMONITOR monitor, HDC dc, LPRECT rect, LPARAM arg) {
    (void)monitor;
    (void)dc;
    Screens *screens = (Screens *)arg;
    if (screens->count < COUNT(screens->bounds))
        screens->bounds[screens->count++] = *rect;
    return TRUE;
}
int WINAPI wWinMain(_In_ HINSTANCE instance, _In_opt_ HINSTANCE previous, _In_ PWSTR command, _In_ int show) {
    (void)previous;
    (void)command;
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    app.instance = instance;
    int argc = 0;
    LPWSTR *argv = CommandLineToArgvW(GetCommandLineW(), &argc);
    wchar_t *path = file_buffer();
    plan_argument(argc, argv, path);
    LocalFree(argv);
    // Serialize the interval before the first editor has a message window.
    HANDLE gate = CreateMutexW(NULL, FALSE, L"Local\\OpenArchitect.Startup");
    DWORD wait = gate ? WaitForSingleObject(gate, 30000) : WAIT_FAILED;
    if (wait != WAIT_OBJECT_0 && wait != WAIT_ABANDONED) {
        if (gate)
            CloseHandle(gate);
        free(path);
        notice(L"Open Architect could not finish starting. Try opening the drawing again.");
        return 1;
    }
    HWND peer = running_editor();
    if (peer) {
        ReleaseMutex(gate);
        CloseHandle(gate);
        if (IsIconic(peer))
            ShowWindowAsync(peer, SW_RESTORE);
        SetForegroundWindow(GetLastActivePopup(peer));
        bool accepted = forward_drawing(peer, path);
        free(path);
        if (accepted)
            return 0;
        notice(L"The open editor could not accept the request. Finish the current edit and try again.");
        return 1;
    }
    wchar_t local[900];
    DWORD n = GetEnvironmentVariableW(L"LOCALAPPDATA", local, COUNT(local));
    wchar_t roaming[900];
    DWORD mdir = GetEnvironmentVariableW(L"APPDATA", roaming, COUNT(roaming));
    if (!desktop_init(instance, L"OpenArchitect", n && n < COUNT(local) ? local : NULL,
                      mdir && mdir < COUNT(roaming) ? roaming : NULL)) {
        ReleaseMutex(gate);
        CloseHandle(gate);
        free(path);
        notice(L"Windows could not initialize the desktop or load the built-in library.");
        return 1;
    }
    Screens screens = {0};
    EnumDisplayMonitors(NULL, NULL, collect_screen, (LPARAM)&screens);
    RECT start = {0};
    Json *place = get(app.prefs, "mainWindow");
    bool restore = window_placement(place, screens.bounds, screens.count, &start);
    HWND h = CreateWindowW(L"OpenArchitect", L"Open Architect", WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
                           restore ? start.left : CW_USEDEFAULT, restore ? start.top : CW_USEDEFAULT,
                           restore ? start.right - start.left : 1320, restore ? start.bottom - start.top : 860,
                           NULL, NULL, instance, NULL);
    ReleaseMutex(gate);
    CloseHandle(gate);
    if (!h) {
        free(path);
        desktop_dispose();
        return 1;
    }
    MONITORINFO info = {.cbSize = sizeof info};
    if (GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &info)) {
        if (!restore && GetWindowRect(h, &start)) {
            start.right = start.left + 1320;
            start.bottom = start.top + 860;
        }
        int saved_dpi = restore ? (int)clamp(number(place, "dpi", 96), 96, 768) : 96;
        RECT r = desktop_bounds(start, saved_dpi, ui_dpi(), info.rcWork);
        SetWindowPos(h, NULL, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOACTIVATE | SWP_NOZORDER);
        fit_plan();
    }
    ShowWindow(h, restore && flag(place, "maximized") && (show == SW_SHOWNORMAL || show == SW_SHOWDEFAULT)
                      ? SW_SHOWMAXIMIZED
                      : show);
    UpdateWindow(h);
    SetFocus(app.canvas);
    desktop_start(path);
    free(path);
    MSG m;
    for (;;) {
        desktop_requests();
        if (GetMessageW(&m, NULL, 0, 0) <= 0)
            break;
        if (!desktop_input(&m)) {
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
    desktop_dispose();
    return 0;
}
