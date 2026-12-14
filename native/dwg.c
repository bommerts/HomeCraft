#include "exchange.h"
#include <shlobj.h>
#include <io.h>

// DWG support uses the same optional Windows installation as the original
// edition. Never search a drawing's folder or the process search path.
bool find_converter(wchar_t exe[MAX_PATH]) {
    const int folders[] = {CSIDL_PROGRAM_FILES, CSIDL_PROGRAM_FILESX86};
    exe[0] = 0;
    for (int i = 0; i < COUNT(folders); i++) {
        wchar_t root[MAX_PATH], pattern[MAX_PATH];
        if (FAILED(SHGetFolderPathW(NULL, folders[i], NULL, SHGFP_TYPE_CURRENT, root)) ||
            swprintf(pattern, MAX_PATH, L"%ls\\ODA\\ODAFileConverter*", root) < 0)
            continue;
        WIN32_FIND_DATAW entry;
        HANDLE dir = FindFirstFileW(pattern, &entry);
        if (dir == INVALID_HANDLE_VALUE)
            continue;
        do {
            if (!(entry.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY))
                continue;
            wchar_t name[MAX_PATH];
            if (swprintf(name, MAX_PATH, L"%ls\\ODA\\%ls\\ODAFileConverter.exe", root, entry.cFileName) < 0)
                continue;
            DWORD flags = GetFileAttributesW(name);
            if (flags != INVALID_FILE_ATTRIBUTES && !(flags & FILE_ATTRIBUTE_DIRECTORY) &&
                _wcsicmp(name, exe) > 0)
                wcscpy(exe, name);
        } while (FindNextFileW(dir, &entry));
        FindClose(dir);
        if (*exe)
            return true;
    }
    return false;
}
// Repaint during conversion without allowing a second command to edit the
// drawing while the first one is still working.
static bool conversion_finished(HANDLE process) {
    ULONGLONG start = GetTickCount64();
    for (;;) {
        ULONGLONG elapsed = GetTickCount64() - start;
        if (elapsed >= 180000)
            return false;
        DWORD result =
            MsgWaitForMultipleObjects(1, &process, FALSE, (DWORD)(180000 - elapsed), QS_PAINT | QS_KEY);
        if (result == WAIT_OBJECT_0)
            return true;
        if (result != WAIT_OBJECT_0 + 1)
            return false;
        MSG msg;
        while (PeekMessageW(&msg, NULL, WM_PAINT, WM_PAINT, PM_REMOVE)) {
            if (msg.message == WM_QUIT) {
                PostQuitMessage((int)msg.wParam);
                return false;
            }
            DispatchMessageW(&msg);
        }
        while (PeekMessageW(&msg, NULL, WM_KEYFIRST, WM_KEYLAST, PM_REMOVE)) {
            if (msg.message == WM_QUIT) {
                PostQuitMessage((int)msg.wParam);
                return false;
            }
            if (msg.message == WM_KEYDOWN && msg.wParam == VK_ESCAPE)
                return false;
        }
    }
}
static bool convert(const wchar_t *exe, const wchar_t *in, const wchar_t *out, bool importing, Json *options) {
    static const char *const versions[] = {"ACAD2018", "ACAD2013", "ACAD2010",
                                           "ACAD2007", "ACAD2004", "ACAD2000"};
    const char *version = versions[0];
    if (!importing)
        for (int i = 1; i < COUNT(versions); i++)
            if (is(options, "dwgVersion", versions[i]))
                version = versions[i];
    wchar_t command[4 * MAX_PATH];
    if (swprintf(command, COUNT(command), L"\"%ls\" \"%ls\" \"%ls\" %hs %ls 0 1 *.%ls", exe, in, out, version,
                 importing ? L"DXF" : L"DWG", importing ? L"DWG" : L"DXF") < 0)
        return false;
    STARTUPINFOW si = {.cb = sizeof si, .dwFlags = STARTF_USESHOWWINDOW, .wShowWindow = SW_HIDE};
    PROCESS_INFORMATION pi = {0};
    HANDLE job = CreateJobObjectW(NULL, NULL);
    if (!job)
        return false;
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION info = {0};
    info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    bool ok = SetInformationJobObject(job, JobObjectExtendedLimitInformation, &info, sizeof info) &&
              CreateProcessW(exe, command, NULL, NULL, FALSE, CREATE_NO_WINDOW | CREATE_SUSPENDED, NULL, out,
                             &si, &pi);
    if (ok) {
        ok = AssignProcessToJobObject(job, pi.hProcess) && ResumeThread(pi.hThread) != (DWORD)-1;
        if (ok) {
            // Converter versions differ in their exit codes. Check the drawing before use.
            ok = conversion_finished(pi.hProcess);
        }
        if (!ok) {
            TerminateProcess(pi.hProcess, 1);
            WaitForSingleObject(pi.hProcess, 5000);
        }
        CloseHandle(pi.hThread);
        CloseHandle(pi.hProcess);
    }
    CloseHandle(job);
    return ok;
}
static bool copy_dwg(const wchar_t *source, const wchar_t *dest) {
    FILE *in = _wfopen(source, L"rb");
    if (!in)
        return false;
    int64_t size = _filelengthi64(_fileno(in));
    BYTE buffer[16384];
    bool ok = size > 6 && size <= LIMIT && fread(buffer, 1, 6, in) == 6 && !memcmp(buffer, "AC10", 4) &&
              buffer[4] >= '0' && buffer[4] <= '9' && buffer[5] >= '0' && buffer[5] <= '9';
    FileOutput file;
    FILE *out = ok ? begin_output(&file, dest) : NULL;
    if (out) {
        ok = fwrite(buffer, 1, 6, out) == 6;
        for (int64_t left = size - 6; ok && left > 0;) {
            size_t n = left > (int64_t)sizeof buffer ? sizeof buffer : (size_t)left;
            ok = fread(buffer, 1, n, in) == n && fwrite(buffer, 1, n, out) == n;
            left -= (int64_t)n;
        }
    }
    fclose(in);
    return out && end_output(&file, ok);
}
// Only remove files in the two new directories. Do not follow junctions.
static void clear_folder(const wchar_t *path) {
    DWORD flags = GetFileAttributesW(path);
    if (flags == INVALID_FILE_ATTRIBUTES || (flags & FILE_ATTRIBUTE_REPARSE_POINT))
        return;
    wchar_t pattern[MAX_PATH];
    if (swprintf(pattern, MAX_PATH, L"%ls\\*", path) < 0)
        return;
    WIN32_FIND_DATAW entry;
    HANDLE dir = FindFirstFileW(pattern, &entry);
    if (dir != INVALID_HANDLE_VALUE) {
        do {
            wchar_t name[MAX_PATH];
            if (!(entry.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY) &&
                swprintf(name, MAX_PATH, L"%ls\\%ls", path, entry.cFileName) > 0)
                DeleteFileW(name);
        } while (FindNextFileW(dir, &entry));
        FindClose(dir);
    }
    RemoveDirectoryW(path);
}
static bool exchange(const wchar_t *exe, const wchar_t *path, DxfFile **parsed, Json *options) {
    bool importing = parsed != NULL;
    if (!exe || !*exe || !path || !*path)
        return false;
    GUID guid;
    wchar_t id0[40], base[MAX_PATH], folder[MAX_PATH], in[MAX_PATH], out[MAX_PATH], source[MAX_PATH],
        result[MAX_PATH];
    DWORD n = GetTempPathW(MAX_PATH, base);
    if (!n || n >= MAX_PATH || FAILED(CoCreateGuid(&guid)) || !StringFromGUID2(&guid, id0, COUNT(id0)) ||
        swprintf(folder, MAX_PATH, L"%lsOpenArchitect-%ls", base, id0) < 0 ||
        swprintf(in, MAX_PATH, L"%ls\\in", folder) < 0 || swprintf(out, MAX_PATH, L"%ls\\out", folder) < 0 ||
        swprintf(source, MAX_PATH, L"%ls\\drawing.%ls", in, importing ? L"dwg" : L"dxf") < 0 ||
        swprintf(result, MAX_PATH, L"%ls\\drawing.%ls", out, importing ? L"dxf" : L"dwg") < 0 ||
        !CreateDirectoryW(folder, NULL))
        return false;
    bool made_in = CreateDirectoryW(in, NULL) != 0, made_out = CreateDirectoryW(out, NULL) != 0;
    bool ok = made_in && made_out;
    if (ok)
        ok = importing                ? copy_dwg(path, source)
             : flag(options, "model") ? save_model(source, options)
                                      : save_dxf(source, options);
    if (ok)
        ok = convert(exe, in, out, importing, options);
    if (ok && parsed) {
        *parsed = read_dxf(result);
        ok = *parsed != NULL;
    } else if (ok)
        ok = copy_dwg(result, path);
    if (made_in)
        clear_folder(in);
    if (made_out)
        clear_folder(out);
    RemoveDirectoryW(folder);
    return ok;
}
DxfFile *read_dwg(const wchar_t *exe, const wchar_t *path) {
    DxfFile *drawing = NULL;
    exchange(exe, path, &drawing, NULL);
    return drawing;
}
bool save_dwg(const wchar_t *exe, const wchar_t *path, Json *options) {
    return exchange(exe, path, NULL, options);
}
