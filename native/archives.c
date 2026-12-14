#include "desktop.h"
#include <objbase.h>
#include <wincrypt.h>
#include <wctype.h>

// Profile-local backups. Recovery files from earlier versions remain read-only.
static wchar_t root[1024], autos[1024], legacy[3][1024];
static HANDLE live;
enum { ARCHIVE_FILES = 512, ARCHIVE_MB = 512, RECOVERY_FILES = 30, RECOVERY_MB = 256 };
#define MB_SIZE (1024ULL * 1024ULL)
static bool join(wchar_t out[1024], const wchar_t *dir, const wchar_t *leaf) {
    if (!*dir || !*leaf || wcslen(dir) + wcslen(leaf) + 2 > 1024)
        return false;
    return swprintf(out, 1024, L"%ls\\%ls", dir, leaf) > 0;
}
static bool folder(const wchar_t *path, bool create) {
    if (!*path)
        return false;
    if (create)
        CreateDirectoryW(path, NULL);
    DWORD flags = GetFileAttributesW(path);
    return flags != INVALID_FILE_ATTRIBUTES && (flags & FILE_ATTRIBUTE_DIRECTORY) &&
           !(flags & FILE_ATTRIBUTE_REPARSE_POINT);
}
static bool plain(DWORD attr) {
    return attr != INVALID_FILE_ATTRIBUTES &&
           !(attr & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT));
}
static const wchar_t *leaf_of(const wchar_t *path) {
    const wchar_t *a = wcsrchr(path, L'\\'), *b = wcsrchr(path, L'/');
    if (b && (!a || b > a))
        a = b;
    return a ? a + 1 : path;
}
static bool suffix(const wchar_t *s, const wchar_t *end) {
    size_t n = wcslen(s), m = wcslen(end);
    return n >= m && !_wcsicmp(s + n - m, end);
}
static bool utf(char *dst, int cap, const wchar_t *s) {
    return WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, s, -1, dst, cap, NULL, NULL) > 0;
}
static uint64_t timestamp(FILETIME t) {
    return ((uint64_t)t.dwHighDateTime << 32) | t.dwLowDateTime;
}
static HANDLE exclusive(const wchar_t *path) {
    return CreateFileW(path, GENERIC_READ | GENERIC_WRITE, 0, NULL, CREATE_NEW,
                       FILE_ATTRIBUTE_TEMPORARY | FILE_FLAG_DELETE_ON_CLOSE, NULL);
}
bool plan_target(const wchar_t *path) {
    if (!path || !*path || wcslen(path) > 32730)
        return false;
    const wchar_t *name = leaf_of(path);
    size_t n = wcslen(name);
    while (n && (name[n - 1] == L' ' || name[n - 1] == L'.'))
        n--;
    return n > 0 && !wcschr(name, L':') && (n < 5 || _wcsnicmp(name + n - 5, L".plan", 5));
}
static bool drawing_path(const wchar_t *path) {
    return path && *path &&
           (suffix(path, L".house") || suffix(path, L".plan") || suffix(path, L".json") ||
            suffix(path, L".ifc") || suffix(path, L".dxf") || suffix(path, L".dwg"));
}
bool dropped_drawing(HDROP files, wchar_t path[32768]) {
    UINT n = files ? DragQueryFileW(files, UINT_MAX, NULL, 0) : 0;
    for (UINT i = 0; i < n; i++) {
        UINT len = DragQueryFileW(files, i, NULL, 0);
        if (len && len < 32768 && DragQueryFileW(files, i, path, 32768) == len && drawing_path(path))
            return true;
    }
    path[0] = 0;
    return false;
}
bool plan_argument(int argc, wchar_t **argv, wchar_t path[32768]) {
    for (int i = 1; argv && i < argc; i++) {
        const wchar_t *arg = argv[i];
        if (!drawing_path(arg) || *arg == L'-')
            continue;
        DWORD n = GetFullPathNameW(arg, 32768, path, NULL);
        if (n > 0 && n < 32768)
            return true;
    }
    path[0] = 0;
    return false;
}

/* A second Explorer launch uses the running editor. Queue requests until the
   top-level message loop regains control after any open modal dialog. */
enum { OPEN_DRAWING = 0x4f413031 };
static wchar_t *pending[16];
static int queued;
wchar_t *next_drawing(void) {
    if (!queued)
        return NULL;
    wchar_t *path = pending[0];
    memmove(pending, pending + 1, (size_t)--queued * sizeof *pending);
    pending[queued] = NULL;
    return path;
}
static bool editor_window(HWND h) {
    DWORD pid = 0;
    if (!h || !GetWindowThreadProcessId(h, &pid) || !pid)
        return false;
    if (pid == GetCurrentProcessId())
        return true;
    HANDLE process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid);
    if (!process)
        return false;
    DWORD len = 32768;
    wchar_t *mine = resize(NULL, 32768 * sizeof *mine), *other = resize(NULL, 32768 * sizeof *other);
    DWORD n = GetModuleFileNameW(NULL, mine, 32768);
    bool ok = n && n < 32768 && QueryFullProcessImageNameW(process, 0, other, &len) &&
              CompareStringOrdinal(mine, (int)n, other, (int)len, TRUE) == CSTR_EQUAL;
    CloseHandle(process);
    free(mine);
    free(other);
    return ok;
}
bool request_drawing(HWND sender, const COPYDATASTRUCT *request) {
    if (!request || request->dwData != OPEN_DRAWING || !request->lpData || request->cbData < sizeof(wchar_t) ||
        request->cbData > 32768 * sizeof(wchar_t) || request->cbData % sizeof(wchar_t) ||
        !editor_window(sender))
        return false;
    size_t n = request->cbData / sizeof(wchar_t);
    const wchar_t *file = request->lpData;
    if (file[n - 1] || wcslen(file) != n - 1)
        return false;
    if (!*file)
        return true;
    if (!drawing_path(file) || n < 4 ||
        !((file[1] == L':' && file[2] == L'\\') || (file[0] == L'\\' && file[1] == L'\\')))
        return false;
    for (int i = 0; i < queued; i++)
        if (!_wcsicmp(file, pending[i]))
            return true;
    if (queued == COUNT(pending))
        return false;
    pending[queued] = resize(NULL, request->cbData);
    memcpy(pending[queued++], file, request->cbData);
    return true;
}
bool forward_drawing(HWND peer, const wchar_t *path) {
    if (!editor_window(peer) || !path || wcslen(path) >= 32768)
        return false;
    HWND sender =
        CreateWindowExW(0, L"STATIC", L"", 0, 0, 0, 0, 0, HWND_MESSAGE, NULL, GetModuleHandleW(NULL), NULL);
    if (!sender)
        return false;
    COPYDATASTRUCT request = {OPEN_DRAWING, (DWORD)((wcslen(path) + 1) * sizeof(wchar_t)), (void *)path};
    DWORD_PTR accepted = 0;
    bool ok = SendMessageTimeoutW(peer, WM_COPYDATA, (WPARAM)sender, (LPARAM)&request,
                                  SMTO_ABORTIFHUNG | SMTO_BLOCK, 10000, &accepted) &&
              accepted;
    DestroyWindow(sender);
    if (ok)
        PostMessageW(peer, WM_NULL, 0, 0);
    return ok;
}
static BOOL CALLBACK find_editor(HWND h, LPARAM out) {
    wchar_t name[80];
    if (GetClassNameW(h, name, COUNT(name)) && !wcscmp(name, L"OpenArchitect") && editor_window(h)) {
        *(HWND *)out = h;
        return FALSE;
    }
    return TRUE;
}
HWND running_editor(void) {
    HWND peer = NULL;
    EnumWindows(find_editor, (LPARAM)&peer);
    return peer;
}
bool window_placement(Json *entry, const RECT *monitors, int n, RECT *out) {
    double x = number(entry, "x", NAN), y = number(entry, "y", NAN);
    double w = num(entry, "width"), h = num(entry, "height");
    if (!isfinite(x + y + w + h) || fabs(x) > 1e6 || fabs(y) > 1e6 || w < MIN_DESKTOP_WIDTH ||
        h < MIN_DESKTOP_HEIGHT || w > 65536 || h > 65536)
        return false;
    for (int i = 0; i < n; i++) {
        RECT r = monitors[i];
        if (fmin(x + w, r.right) - fmax(x, r.left) >= 120 && fmin(y + 60, r.bottom) - fmax(y, r.top) >= 30) {
            *out = (RECT){(LONG)round(x), (LONG)round(y), (LONG)round(x + w), (LONG)round(y + h)};
            return true;
        }
    }
    return false;
}
// Preserve the requested size across scale changes, while fitting the window
// on the available work area when the original display is no longer present.
RECT desktop_bounds(RECT saved, int old_dpi, int dpi, RECT work) {
    int width = work.right - work.left, height = work.bottom - work.top;
    int w = MulDiv(saved.right - saved.left, dpi, old_dpi);
    int h = MulDiv(saved.bottom - saved.top, dpi, old_dpi);
    w = (int)fmin(width, fmax(MulDiv(MIN_DESKTOP_WIDTH, dpi, 96), w));
    h = (int)fmin(height, fmax(MulDiv(MIN_DESKTOP_HEIGHT, dpi, 96), h));
    LONG x = (LONG)clamp(saved.left, work.left, work.right - w);
    LONG y = (LONG)clamp(saved.top, work.top, work.bottom - h);
    return (RECT){x, y, x + w, y + h};
}
void recovery_init(const wchar_t *local, const wchar_t *roaming) {
    recovery_close(false);
    *root = *autos = 0;
    memset(legacy, 0, sizeof legacy);
    if (local && *local && wcslen(local) < 630) {
        swprintf(root, COUNT(root), L"%ls\\OpenArchitect-Archives", local);
        join(autos, root, L"AutoSave");
        join(legacy[0], local, L"OpenArchitect-recovery.house");
    }
    if (roaming && *roaming && wcslen(roaming) < 630) {
        join(legacy[1], roaming, L"Open Architect\\Archives\\AutoSave");
        join(legacy[2], roaming, L"Open 3D House Designer\\Archives\\AutoSave");
    }
}
const wchar_t *archive_root(void) {
    return root;
}

// Match the earlier desktop app's path suffix, used to distinguish plans
// with the same file name in different folders.
static bool path_tag(const wchar_t *path, wchar_t tag[9]) {
    wchar_t *full = resize(NULL, 32768 * sizeof *full);
    DWORD n = GetFullPathNameW(path, 32768, full, NULL);
    bool ok = false;
    if (n && n < 32768) {
        CharLowerBuffW(full, n);
        char *key = resize(NULL, 4 * (size_t)n + 1);
        HCRYPTPROV provider = 0;
        HCRYPTHASH hash = 0;
        BYTE digest[20];
        DWORD len = sizeof digest;
        if (utf(key, (int)n * 4 + 1, full) &&
            CryptAcquireContextW(&provider, NULL, NULL, PROV_RSA_AES, CRYPT_VERIFYCONTEXT) &&
            CryptCreateHash(provider, CALG_SHA1, 0, 0, &hash) &&
            CryptHashData(hash, (BYTE *)key, (DWORD)strlen(key), 0) &&
            CryptGetHashParam(hash, HP_HASHVAL, digest, &len, 0)) {
            swprintf(tag, 9, L"%02x%02x%02x%02x", digest[0], digest[1], digest[2], digest[3]);
            ok = true;
        }
        if (hash)
            CryptDestroyHash(hash);
        if (provider)
            CryptReleaseContext(provider, 0);
        free(key);
    }
    free(full);
    return ok;
}
static void safe_name(wchar_t out[61], const wchar_t *name, size_t n) {
    int j = 0;
    bool bad = false;
    for (size_t i = 0; i < n && j < 60; i++) {
        wchar_t c = name[i];
        if ((c >= L'a' && c <= L'z') || (c >= L'A' && c <= L'Z') || (c >= L'0' && c <= L'9') ||
            wcschr(L"_ .()-", c)) {
            out[j++] = c;
            bad = false;
        } else if (!bad) {
            bad = true;
            out[j++] = L'_';
        }
    }
    out[j] = 0;
    if (!j)
        wcscpy(out, L"Plan");
}
bool archive_paths(const wchar_t *path, const SYSTEMTIME *stamp, wchar_t dir[1024], wchar_t file[1024]) {
    if (!*root || !plan_target(path))
        return false;
    const wchar_t *name = leaf_of(path), *ext = wcsrchr(name, L'.');
    size_t len = ext && ext != name ? (size_t)(ext - name) : wcslen(name);
    if (!ext || ext == name)
        ext = L".house";
    if (wcslen(name) > 255)
        return false;
    wchar_t safe[61], tag[9], folder_name[80];
    safe_name(safe, name, len);
    if (!path_tag(path, tag))
        return false;
    swprintf(folder_name, COUNT(folder_name), L"%ls_%ls", safe, tag);
    if (!join(dir, root, folder_name))
        return false;
    wchar_t tail[40] = L"", leaf[320];
    SYSTEMTIME now;
    if (!stamp) {
        GetLocalTime(&now);
        stamp = &now;
    }
    if (is(app.prefs, "autoArchive", "hourly"))
        swprintf(tail, COUNT(tail), L"_%u_%u_%u_%u", stamp->wYear, stamp->wMonth, stamp->wDay, stamp->wHour);
    else if (is(app.prefs, "autoArchive", "daily"))
        swprintf(tail, COUNT(tail), L"_%u_%u_%u", stamp->wYear, stamp->wMonth, stamp->wDay);
    int wrote = swprintf(leaf, COUNT(leaf), L"%.*ls%ls%ls", (int)len, name, tail, ext);
    return wrote > 0 && wrote <= 255 && join(file, dir, leaf);
}

// Only files in the program's own index whose size and last-write time
// still match are eligible for automatic deletion.
static bool indexed_path(Json *row, wchar_t dir[1024], wchar_t file[1024]) {
    wchar_t group[80], leaf[256];
    wide(group, COUNT(group), text(row, "group"));
    wide(leaf, COUNT(leaf), text(row, "name"));
    size_t n = wcslen(group);
    if (n < 10 || group[n - 9] != L'_' || wcsspn(group + n - 8, L"0123456789abcdef") != 8 ||
        wcspbrk(group, L"\\/:") || wcspbrk(leaf, L"\\/:") || !wcscmp(leaf, L"..") || !wcscmp(leaf, L".") ||
        !join(dir, root, group) || !folder(dir, false) || !join(file, dir, leaf))
        return false;
    WIN32_FILE_ATTRIBUTE_DATA info;
    return GetFileAttributesExW(file, GetFileExInfoStandard, &info) && plain(info.dwFileAttributes) &&
           !info.nFileSizeHigh && info.nFileSizeLow == num(row, "bytes") &&
           timestamp(info.ftLastWriteTime) / 10000 == (uint64_t)clamp(num(row, "time"), 0, 1e16);
}
static bool write_index(const wchar_t *path, Json *index) {
    char *raw = encode(index);
    bool ok = raw && strlen(raw) <= 1024u * 1024u && save_bytes(path, raw);
    free(raw);
    return ok;
}
static Json *read_index(const wchar_t *path) {
    WIN32_FILE_ATTRIBUTE_DATA info;
    if (!GetFileAttributesExW(path, GetFileExInfoStandard, &info))
        return GetLastError() == ERROR_FILE_NOT_FOUND ? node(ARRAY) : NULL;
    if (!plain(info.dwFileAttributes) || info.nFileSizeHigh || info.nFileSizeLow > 1024u * 1024u)
        return NULL;
    Json *index = read_plan(path);
    if (!index || index->kind != ARRAY || count(index) > ARCHIVE_FILES + 1) {
        drop(index);
        return NULL;
    }
    return index;
}
static bool prune_archives(Json *index, Json *latest, bool *full) {
    uint64_t bytes = 0;
    int dated = 0, limit = (int)clamp(number(app.prefs, "autoArchiveMax", 30), 1, 999);
    wchar_t dir[1024], file[1024];
    for (int i = count(index) - 1; i >= 0; i--) {
        Json *row = at(index, i);
        if (row != latest && (!indexed_path(row, dir, file) || (is(row, "group", text(latest, "group")) &&
                                                                is(row, "name", text(latest, "name"))))) {
            remove_at(index, i);
            continue;
        }
        bytes += (uint64_t)num(row, "bytes");
        if (flag(row, "dated") && is(row, "group", text(latest, "group")))
            dated++;
    }
    *full = dated >= limit && flag(latest, "dated");
    for (int i = 0; i < count(index) - 1;) {
        Json *row = at(index, i);
        bool same = flag(row, "dated") && is(row, "group", text(latest, "group"));
        if ((same && dated > limit) || count(index) > ARCHIVE_FILES || bytes > ARCHIVE_MB * MB_SIZE) {
            if (indexed_path(row, dir, file) && DeleteFileW(file)) {
                bytes -= (uint64_t)num(row, "bytes");
                if (same)
                    dated--;
                remove_at(index, i);
                RemoveDirectoryW(dir);
                continue;
            }
        }
        i++;
    }
    return count(index) <= ARCHIVE_FILES && bytes <= ARCHIVE_MB * MB_SIZE && dated <= limit;
}
static PlanSave backup(const wchar_t *path, const char *data, const SYSTEMTIME *stamp, DWORD size) {
    wchar_t dir[1024], file[1024], index_path[1024], staging[1024];
    if (!archive_paths(path, stamp, dir, file) || !folder(dir, true) ||
        !join(index_path, root, L"archives.json") || !join(staging, root, L".open-architect-archive.tmp") ||
        !_wcsicmp(file, path))
        return save_bytes(path, data) ? SAVE_NO_ARCHIVE : SAVE_ERROR;
    Json *index = read_index(index_path);
    bool dated = is(app.prefs, "autoArchive", "daily") || is(app.prefs, "autoArchive", "hourly");
    if (plain(GetFileAttributesW(staging)))
        DeleteFileW(staging);
    char name[1024], group[320];
    // A save may have been interrupted after staging its index. Check the
    // files before trusting that record, retaining the previous version.
    bool mine = GetFileAttributesW(file) == INVALID_FILE_ATTRIBUTES;
    wchar_t known_dir[1024], known_file[1024];
    for (int j = count(index) - 1; j >= 0; j--) {
        if (!indexed_path(at(index, j), known_dir, known_file))
            remove_at(index, j);
        else if (!_wcsicmp(known_file, file))
            mine = true;
    }
    if (!index || !mine || !utf(name, sizeof name, leaf_of(file)) || !utf(group, sizeof group, leaf_of(dir)) ||
        !CopyFileW(path, staging, TRUE)) {
        drop(index);
        RemoveDirectoryW(dir);
        return save_bytes(path, data) ? SAVE_NO_ARCHIVE : SAVE_ERROR;
    }
    PlanSave result = SAVE_ERROR;
    if (save_bytes(path, data)) {
        result = SAVE_NO_ARCHIVE;
        WIN32_FILE_ATTRIBUTE_DATA info;
        if (GetFileAttributesExW(staging, GetFileExInfoStandard, &info) && info.nFileSizeHigh == 0 &&
            info.nFileSizeLow == size) {
            bool full = false;
            if (count(index) > ARCHIVE_FILES)
                prune_archives(index, at(index, count(index) - 1), &full);
            Json *row = push(index, node(OBJECT));
            setstr(row, "group", group);
            setstr(row, "name", name);
            setnum(row, "bytes", size);
            setnum(row, "time", (double)(timestamp(info.ftLastWriteTime) / 10000));
            setbool(row, "dated", dated);
            if (count(index) <= ARCHIVE_FILES + 1 && write_index(index_path, index) &&
                MoveFileExW(staging, file, MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH)) {
                bool ok = prune_archives(index, row, &full);
                if (write_index(index_path, index) && ok)
                    result = full ? SAVE_ARCHIVE_FULL : SAVE_COMPLETE;
            } else {
                remove_at(index, count(index) - 1);
                write_index(index_path, index);
            }
        }
    }
    DeleteFileW(staging);
    RemoveDirectoryW(dir);
    drop(index);
    return result;
}
PlanSave save_with_archive(const wchar_t *path, const char *data, const SYSTEMTIME *stamp) {
    if (!plan_target(path) || !data || strlen(data) > LIMIT)
        return SAVE_ERROR;
    WIN32_FILE_ATTRIBUTE_DATA info;
    if (is(app.prefs, "autoArchive", "off") || !GetFileAttributesExW(path, GetFileExInfoStandard, &info))
        return save_bytes(path, data) ? SAVE_COMPLETE : SAVE_ERROR;
    wchar_t lock[1024];
    if (!plain(info.dwFileAttributes) || info.nFileSizeHigh || info.nFileSizeLow > LIMIT ||
        !folder(root, true) || !join(lock, root, L".archives.lock"))
        return save_bytes(path, data) ? SAVE_NO_ARCHIVE : SAVE_ERROR;
    HANDLE guard = exclusive(lock);
    if (guard == INVALID_HANDLE_VALUE)
        return save_bytes(path, data) ? SAVE_NO_ARCHIVE : SAVE_ERROR;
    PlanSave result = backup(path, data, stamp, info.nFileSizeLow);
    CloseHandle(guard);
    return result;
}

static int recent_first(const void *left, const void *right) {
    Json *a = *(Json *const *)left, *b = *(Json *const *)right;
    double diff = num(b, "time") - num(a, "time");
    return diff > 0 ? 1 : diff < 0 ? -1 : strcmp(text(a, "file"), text(b, "file"));
}
static HANDLE claim(const wchar_t *path) {
    wchar_t lock[1030];
    if (wcslen(path) > 1023)
        return INVALID_HANDLE_VALUE;
    swprintf(lock, COUNT(lock), L"%ls.live", path);
    return exclusive(lock);
}
static bool live_copy(const wchar_t *path) {
    if (*app.recovery && !_wcsicmp(path, app.recovery))
        return true;
    wchar_t lock[1030];
    swprintf(lock, COUNT(lock), L"%ls.live", path);
    DWORD file = GetFileAttributesW(lock);
    return file != INVALID_FILE_ATTRIBUTES || GetLastError() != ERROR_FILE_NOT_FOUND;
}
static bool recovery_name(const wchar_t *name) {
    // Only the exact names created with a fresh GUID are owned by this build.
    return !wcsncmp(name, L"doc-", 4) && wcsspn(name + 4, L"0123456789abcdefABCDEF") == 32 &&
           name[36] == L'_' && wcslen(name) > 37 + wcslen(L"_auto_save.house") &&
           suffix(name, L"_auto_save.house");
}
static void entry_info(Json *rows, const wchar_t *path, bool owned, bool busy,
                       const WIN32_FILE_ATTRIBUTE_DATA *info) {
    if (!plain(info->dwFileAttributes) || info->nFileSizeHigh || !info->nFileSizeLow ||
        info->nFileSizeLow > LIMIT || count(rows) >= 4096)
        return;
    FILETIME local;
    SYSTEMTIME date;
    if (!FileTimeToLocalFileTime(&info->ftLastWriteTime, &local) || !FileTimeToSystemTime(&local, &date))
        return;
    wchar_t name[256];
    const wchar_t *leaf = leaf_of(path);
    if (wcslen(leaf) >= COUNT(name))
        return;
    wcscpy(name, owned ? leaf + 37 : leaf);
    if (suffix(name, L"_auto_save.house"))
        name[wcslen(name) - wcslen(L"_auto_save.house")] = 0;
    char file[4096], title[1024], label[1200], hint[4500];
    if (!utf(file, sizeof file, path) || !utf(title, sizeof title, name))
        return;
    snprintf(label, sizeof label, "%04u-%02u-%02u  %02u:%02u    %s", date.wYear, date.wMonth, date.wDay,
             date.wHour, date.wMinute, title);
    snprintf(hint, sizeof hint, "%s    (%.1f KB)", file, info->nFileSizeLow / 1024.);
    Json *o = list_row(rows, label, hint);
    setstr(o, "file", file);
    setnum(o, "bytes", info->nFileSizeLow);
    setnum(o, "time", (double)(timestamp(info->ftLastWriteTime) / 10000));
    setbool(o, "owned", owned);
    setbool(o, "live", busy);
}
static void scan_recoveries(Json *rows, const wchar_t *dir, bool owned, bool include_live) {
    wchar_t mask[1024], file[1024];
    if (!folder(dir, false) || !join(mask, dir, L"*_auto_save.house"))
        return;
    WIN32_FIND_DATAW d;
    HANDLE f = FindFirstFileW(mask, &d);
    if (f == INVALID_HANDLE_VALUE)
        return;
    do {
        if (!plain(d.dwFileAttributes) || !join(file, dir, d.cFileName))
            continue;
        bool managed = owned && recovery_name(d.cFileName);
        if (owned && !managed)
            continue;
        bool busy = managed && live_copy(file);
        if (busy && !include_live)
            continue;
        WIN32_FILE_ATTRIBUTE_DATA info;
        if (GetFileAttributesExW(file, GetFileExInfoStandard, &info))
            entry_info(rows, file, managed, busy, &info);
    } while (FindNextFileW(f, &d));
    FindClose(f);
}
Json *recovery_list(void) {
    Json *rows = node(ARRAY);
    scan_recoveries(rows, autos, true, false);
    WIN32_FILE_ATTRIBUTE_DATA info;
    if (*legacy[0] && GetFileAttributesExW(legacy[0], GetFileExInfoStandard, &info))
        entry_info(rows, legacy[0], false, false, &info);
    for (int i = 1; i < COUNT(legacy); i++)
        scan_recoveries(rows, legacy[i], false, false);
    if (count(rows) > 1)
        qsort(rows->child, (size_t)count(rows), sizeof(Json *), recent_first);
    return rows;
}
static bool trim_recoveries(void) {
    Json *rows = node(ARRAY);
    scan_recoveries(rows, autos, true, true);
    if (count(rows) > 1)
        qsort(rows->child, (size_t)count(rows), sizeof(Json *), recent_first);
    int n = count(rows);
    uint64_t bytes = 0;
    EACH (rows, i)
        bytes += (uint64_t)num(at(rows, i), "bytes");
    for (int i = count(rows) - 1; i >= 0 && (n > RECOVERY_FILES || bytes > RECOVERY_MB * MB_SIZE); i--) {
        Json *row = at(rows, i);
        if (flag(row, "live") || !flag(row, "owned"))
            continue;
        wchar_t file[1024];
        wide(file, COUNT(file), text(row, "file"));
        if (!*file)
            continue;
        HANDLE guard = claim(file);
        if (guard == INVALID_HANDLE_VALUE)
            continue;
        if (DeleteFileW(file)) {
            n--;
            bytes -= (uint64_t)num(row, "bytes");
        }
        CloseHandle(guard);
    }
    drop(rows);
    return n <= RECOVERY_FILES && bytes <= RECOVERY_MB * MB_SIZE;
}
void recovery_close(bool discard) {
    if (live) {
        if (discard && *app.recovery)
            DeleteFileW(app.recovery);
        CloseHandle(live);
        live = NULL;
    }
    app.recovery[0] = 0;
    app.recovery_revision = UINT64_MAX;
    app.recovery_time = GetTickCount64();
}
static bool new_recovery(void) {
    GUID guid;
    wchar_t key[40], name[61], file[160];
    if (FAILED(CoCreateGuid(&guid)) || !StringFromGUID2(&guid, key, COUNT(key)))
        return false;
    int j = 0;
    for (int i = 0; key[i]; i++)
        if (iswxdigit(key[i]))
            key[j++] = key[i];
    if (j != 32)
        return false;
    key[j] = 0;
    const wchar_t *base = *app.path ? leaf_of(app.path) : L"Untitled";
    safe_name(name, base, wcslen(base));
    swprintf(file, COUNT(file), L"doc-%ls_%ls_auto_save.house", key, name);
    if (!join(app.recovery, autos, file))
        return false;
    HANDLE guard = claim(app.recovery);
    if (guard == INVALID_HANDLE_VALUE) {
        app.recovery[0] = 0;
        return false;
    }
    live = guard;
    return true;
}
bool recovery_due(uint64_t now, bool blur) {
    if (!option(app.prefs, "autosave", true) || !dirty(&app.doc) || app.spec_edit || visiting_specs() ||
        app.drag || !plan() || app.doc.history[app.doc.current].revision == app.recovery_revision)
        return false;
    int interval = (int)clamp(number(app.prefs, "recoveryMinutes", 10), 1, 120);
    return now >= app.recovery_time && now - app.recovery_time >= (blur ? 15000ULL : interval * 60000ULL);
}
bool recovery_update(uint64_t now, bool blur) {
    if (!recovery_due(now, blur))
        return true;
    if (!folder(root, true) || !folder(autos, true) || (!live && !new_recovery()))
        return false;
    Snapshot *s = app.doc.history + app.doc.current;
    if (!s->json || !save_bytes(app.recovery, s->json))
        return false;
    app.recovery_time = now;
    app.recovery_revision = s->revision;
    return trim_recoveries();
}
bool recovery_dialog(bool startup) {
    bool restored = false;
    for (;;) {
        Json *rows = recovery_list();
        if (!count(rows)) {
            drop(rows);
            if (!startup)
                notice(L"There are no recovery copies from closed sessions.");
            break;
        }
        int n = choose_item(NULL, L"Recover Auto Save", rows, 0, L"Review");
        if (n < 0) {
            drop(rows);
            break;
        }
        Json *row = at(rows, n);
        wchar_t file[1024];
        wide(file, COUNT(file), text(row, "file"));
        bool owned = flag(row, "owned");
        drop(rows);
        HANDLE guard = owned ? claim(file) : NULL;
        if (guard == INVALID_HANDLE_VALUE || !plain(GetFileAttributesW(file))) {
            if (guard && guard != INVALID_HANDLE_VALUE)
                CloseHandle(guard);
            notice(L"This recovery copy is in use or no longer available.");
            break;
        }
        int answer = owned
                         ? native_prompt(app.main,
                                         L"Open this copy as an unsaved plan?\n\nYes opens it. No discards the "
                                         L"recovery copy. Cancel keeps it for later.",
                                         L"Recover Auto Save", MB_ICONQUESTION | MB_YESNOCANCEL)
                         : IDYES;
        if (answer == IDYES) {
            restored = install_plan(read_plan(file), L"", true);
            if (restored && owned) {
                live = guard;
                guard = NULL;
                wcscpy(app.recovery, file);
                app.recovery_revision = app.doc.history[app.doc.current].revision;
            }
        } else if (answer == IDNO &&
                   native_prompt(app.main, L"Permanently discard this recovery copy?", L"Recover Auto Save",
                                 MB_ICONWARNING | MB_YESNO | MB_DEFBUTTON2) == IDYES &&
                   !DeleteFileW(file))
            notice(L"Windows could not remove the recovery copy.");
        if (guard)
            CloseHandle(guard);
        if (answer != IDNO)
            break;
        startup = true;
    }
    return restored;
}
void manage_archives(void) {
    wchar_t file[1024], dir[1024];
    const wchar_t *where = root;
    if (*app.path && archive_paths(app.path, NULL, dir, file) && folder(dir, false))
        where = dir;
    if (!folder(root, true) || !native_folder(app.main, where))
        notice(L"Windows could not open the archive folder.");
}
