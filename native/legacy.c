#include "desktop.h"

/* One-way import of Open Architect's earlier Windows profile. No database
   engine, JavaScript, background scan, write access or temporary copies.
   Only file-origin keys belonging to this application are eligible. */
enum {
    PROFILE_MB = 1024 * 1024,
    MAX_RECORD = 34 * PROFILE_MB,
    MAX_SCAN = 256 * PROFILE_MB,
    MAX_FILES = 2048,
    LOG_BLOCK = 32768,
    KEY_LIMIT = 1024
};
typedef struct {
    const BYTE *p;
    size_t n;
} Span;
typedef struct {
    uint64_t sequence;
    BYTE *p;
    size_t n;
} Value;
static const char *const local_keys[] = {"prefs",         "user-materials", "my-defaults",
                                         "idb:templates", "templates",      "toolbar-last-used"};
typedef struct {
    uint64_t number;
    Value name, store, templates, blob;
} TemplateDB;
typedef struct {
    uint32_t crc[256];
    size_t io, expanded, retained;
    unsigned entries;
    bool indexed;
    Value local[COUNT(local_keys)], database_id;
    TemplateDB db[16];
    int databases;
    uint64_t log, previous;
    uint64_t tables[MAX_FILES];
    int count;
} Reader;

static uint64_t little(const BYTE *p, int n) {
    uint64_t value = 0;
    for (int i = n; i > 0; --i)
        value = (value << 8) | p[i - 1];
    return value;
}
static bool take(Span *s, size_t n, Span *out) {
    if (n > s->n)
        return false;
    if (out)
        *out = (Span){s->p, n};
    if (n)
        s->p += n;
    s->n -= n;
    return true;
}
static bool varint(Span *s, uint64_t *out) {
    uint64_t n = 0;
    for (int shift = 0; shift <= 63 && s->n; shift += 7) {
        unsigned b = *s->p++;
        s->n--;
        if (shift == 63 && b > 1)
            return false;
        n |= ((uint64_t)(b & 127)) << shift;
        if (!(b & 128)) {
            *out = n;
            return true;
        }
    }
    return false;
}
static bool read_span(Span *s, Span *part) {
    uint64_t n;
    return varint(s, &n) && n <= s->n && take(s, (size_t)n, part);
}
static bool same_key(Span s, const char *name, bool wide_be) {
    size_t n = strlen(name);
    if (!wide_be)
        return s.n == n && !memcmp(s.p, name, n);
    if (s.n != n * 2)
        return false;
    for (size_t i = 0; i < n; i++)
        if (s.p[2 * i] || s.p[2 * i + 1] != (BYTE)name[i])
            return false;
    return true;
}
static void discard_value(Value *v0) {
    free(v0->p);
    *v0 = (Value){0};
}
static bool keep_value(Reader *r, Value *v0, uint64_t seq, Span value) {
    if (seq <= v0->sequence)
        return true;
    r->retained -= v0->n;
    discard_value(v0);
    if (value.n > MAX_RECORD || value.n + r->retained > 64 * PROFILE_MB)
        return false;
    v0->sequence = seq;
    v0->n = value.n;
    if (value.n) {
        v0->p = malloc(value.n);
        if (!v0->p)
            return false;
        memcpy(v0->p, value.p, value.n);
        r->retained += value.n;
    }
    return true;
}
// Chromium stores the database, object store and index IDs in the key prefix.
// Require the named database and store before decoding a template string.
static Value *template_slot(Reader *r, Span k) {
    if (!k.n)
        return NULL;
    unsigned sizes = *k.p;
    int a = 1 + (sizes >> 5), b = 1 + ((sizes >> 2) & 7), c = 1 + (sizes & 3);
    if (k.n <= (size_t)(1 + a + b + c))
        return NULL;
    uint64_t db = little(k.p + 1, a), store = little(k.p + 1 + a, b), index = little(k.p + 1 + a + b, c);
    if (db > INT64_MAX)
        return NULL;
    take(&k, (size_t)(1 + a + b + c), NULL);
    if (!db) {
        // DatabaseNameKey maps this file origin and the app's database name
        // to a little-endian database ID. Each string starts with its length
        // in UTF-16 code units, followed by big-endian code units.
        uint64_t units;
        Span origin;
        if (store || index || *k.p != 201 || !take(&k, 1, NULL) || !varint(&k, &units) || units != 9 ||
            !take(&k, 18, &origin) || !same_key(origin, "file__0@1", true) || !varint(&k, &units) ||
            units != 14 || !same_key(k, "house-designer", true))
            return NULL;
        return &r->database_id;
    }
    bool name = !store && !index && k.n == 1 && k.p[0] == 1;
    bool kv = !store && !index && k.n == 3 && k.p[0] == 50 && k.p[1] == 1 && !k.p[2];
    // The app creates a single object store, "kv", with ID 1.
    if (!name && !kv) {
        if (store != 1 || (index != 1 && index != 3) || k.n != 20 || k.p[0] != 1 || k.p[1] != 9)
            return NULL;
        take(&k, 2, NULL);
        if (!same_key(k, "templates", true))
            return NULL;
    }
    int i = 0;
    while (i < r->databases && r->db[i].number != db)
        i++;
    if (i == COUNT(r->db))
        return NULL;
    TemplateDB *d = &r->db[i];
    if (i == r->databases) {
        d->number = db;
        r->databases++;
    }
    return name ? &d->name : kv ? &d->store : index == 1 ? &d->templates : &d->blob;
}
static Value *local_slot(Reader *r, Span k) {
    static const char origin[] = "_file://";
    static const char prefix[] = "house-designer:";
    if (k.n <= sizeof origin || memcmp(k.p, origin, sizeof origin))
        return NULL;
    take(&k, sizeof origin, NULL);
    int encoding = *k.p;
    take(&k, 1, NULL);
    BYTE ascii[128];
    if (!encoding) {
        if (k.n % 2 || k.n / 2 > sizeof ascii)
            return NULL;
        for (size_t i = 0; i < k.n / 2; i++) {
            if (k.p[2 * i + 1])
                return NULL;
            ascii[i] = k.p[2 * i];
        }
        k = (Span){ascii, k.n / 2};
    } else if (encoding != 1)
        return NULL;
    if (k.n < sizeof prefix || memcmp(k.p, prefix, sizeof prefix - 1))
        return NULL;
    take(&k, sizeof prefix - 1, NULL);
    for (int i = 0; i < COUNT(local_keys); i++)
        if (same_key(k, local_keys[i], false))
            return &r->local[i];
    return NULL;
}
static bool entry(Reader *r, uint64_t seq, bool put0, Span key, Span val) {
    if (++r->entries > 2000000 || seq > (UINT64_MAX >> 8))
        return false;
    Value *slot = r->indexed ? template_slot(r, key) : local_slot(r, key);
    if (slot == &r->database_id && put0 && (!val.n || val.n > 8))
        return false;
    return !slot || keep_value(r, slot, seq, put0 ? val : (Span){0});
}

static bool path_part(wchar_t out[1024], const wchar_t *base, const wchar_t *name) {
    return base && *base && name && *name && wcslen(base) + wcslen(name) + 2 <= 1024 &&
           swprintf(out, 1024, L"%ls\\%ls", base, name) > 0;
}
static bool profile_folder(wchar_t out[1024], const wchar_t *base, const wchar_t *name) {
    if (!path_part(out, base, name))
        return false;
    DWORD flags = GetFileAttributesW(out);
    return (flags & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT)) == FILE_ATTRIBUTE_DIRECTORY;
}
typedef struct {
    HANDLE h;
    size_t size;
} Source;
static bool close_source(Source *s, bool ok) {
    if (s->h && s->h != INVALID_HANDLE_VALUE)
        CloseHandle(s->h);
    *s = (Source){0};
    return ok;
}
static bool open_source(Source *s, const wchar_t *base, const wchar_t *name, DWORD share, size_t limit) {
    wchar_t path[1024];
    *s = (Source){0};
    if (!path_part(path, base, name))
        return false;
    s->h = CreateFileW(path, GENERIC_READ, share, NULL, OPEN_EXISTING, FILE_FLAG_OPEN_REPARSE_POINT, NULL);
    if (s->h == INVALID_HANDLE_VALUE)
        return false;
    BY_HANDLE_FILE_INFORMATION info;
    if (!GetFileInformationByHandle(s->h, &info) ||
        (info.dwFileAttributes & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT)) ||
        info.nFileSizeHigh || info.nFileSizeLow > limit)
        return close_source(s, false);
    s->size = info.nFileSizeLow;
    return true;
}
static bool read_at(Reader *r, Source *s, size_t offset, BYTE *p, size_t n) {
    if (offset > s->size || n > s->size - offset || n > MAX_SCAN - r->io)
        return false;
    r->io += n;
    LARGE_INTEGER pos;
    pos.QuadPart = (LONGLONG)offset;
    DWORD got = 0;
    return SetFilePointerEx(s->h, pos, NULL, FILE_BEGIN) && ReadFile(s->h, p, (DWORD)n, &got, NULL) && got == n;
}
static uint32_t crc_step(Reader *r, uint32_t crc, BYTE b) {
    return (crc >> 8) ^ r->crc[(crc ^ b) & 255];
}
static bool checksum(Reader *r, uint32_t stored, Span s, int leading_byte) {
    uint32_t crc = UINT32_MAX;
    if (leading_byte >= 0)
        crc = crc_step(r, crc, (BYTE)leading_byte);
    for (size_t i = 0; i < s.n; i++)
        crc = crc_step(r, crc, s.p[i]);
    crc = ~crc;
    return stored == ((crc >> 15) | (crc << 17)) + 0xa282ead8u;
}

// Follow CURRENT and its version edits. File numbers come from parsed integers,
// never from paths contained in a record. Obsolete tables must stay obsolete.
static bool version_edit(Reader *r, Span s) {
    while (s.n) {
        uint64_t tag, number0, unused;
        if (!varint(&s, &tag))
            return false;
        switch (tag) {
        case 1:
            if (!read_span(&s, NULL))
                return false;
            break;
        case 2:
        case 3:
        case 4:
        case 9:
            if (!varint(&s, &number0))
                return false;
            if (tag == 2)
                r->log = number0;
            if (tag == 9)
                r->previous = number0;
            break;
        case 5:
            if (!varint(&s, &unused) || !read_span(&s, NULL))
                return false;
            break;
        case 6:
        case 7: {
            if (!varint(&s, &unused) || !varint(&s, &number0) || !number0)
                return false;
            int i = 0;
            while (i < r->count && r->tables[i] != number0)
                i++;
            if (tag == 6) {
                if (i < r->count)
                    r->tables[i] = r->tables[--r->count];
            } else {
                if (i == MAX_FILES || !varint(&s, &unused) || !read_span(&s, NULL) || !read_span(&s, NULL))
                    return false;
                if (i == r->count)
                    r->tables[r->count++] = number0;
            }
            break;
        }
        default:
            return false;
        }
    }
    return true;
}
static bool batch(Reader *r, Span s) {
    if (s.n < 12)
        return false;
    uint64_t seq = little(s.p, 8);
    uint32_t n = (uint32_t)little(s.p + 8, 4);
    take(&s, 12, NULL);
    for (uint32_t i = 0; i < n; i++) {
        Span key, val = {0};
        if (!s.n)
            return false;
        unsigned tag = *s.p;
        take(&s, 1, NULL);
        if (tag > 1 || !read_span(&s, &key) || (tag && !read_span(&s, &val)) ||
            !entry(r, seq++, tag == 1, key, val))
            return false;
    }
    return s.n == 0;
}
static bool scan_log(Reader *r, const wchar_t *dir, const wchar_t *name, bool manifest) {
    Source f;
    if (!open_source(&f, dir, name, FILE_SHARE_READ, manifest ? 8 * PROFILE_MB : MAX_SCAN))
        return false;
    BYTE *block = malloc(LOG_BLOCK), *parts = NULL;
    bool ok = block && (!manifest || f.size), pending = false;
    size_t size = 0, cap = 0;
    for (size_t pos = 0; ok && pos < f.size; pos += LOG_BLOCK) {
        size_t len = f.size - pos;
        if (len > LOG_BLOCK)
            len = LOG_BLOCK;
        ok = read_at(r, &f, pos, block, len);
        Span s = {block, len};
        while (ok && s.n >= 7) {
            uint32_t check = (uint32_t)little(s.p, 4);
            size_t length = (size_t)little(s.p + 4, 2);
            int kind = s.p[6];
            if (!check && !kind && !length)
                break;
            take(&s, 7, NULL);
            Span piece;
            if (!take(&s, length, &piece) || kind < 1 || kind > 4 || pending != (kind == 3 || kind == 4) ||
                !checksum(r, check, piece, kind) || length > MAX_RECORD - size) {
                ok = false;
                break;
            }
            if (kind != 1) {
                size_t need = size + length;
                if (length && (!parts || need > cap)) {
                    cap = need > MAX_RECORD / 2 ? MAX_RECORD : 2 * need;
                    BYTE *next = realloc(parts, cap);
                    if (!next) {
                        ok = false;
                        break;
                    }
                    parts = next;
                }
                if (length)
                    memcpy(parts + size, piece.p, length);
                size = need;
                pending = kind != 4;
                if (pending)
                    continue;
                piece = (Span){parts, size};
                size = 0;
            }
            ok = manifest ? version_edit(r, piece) : batch(r, piece);
        }
        if (ok && pos + len == f.size && s.n && s.n < 7 && len < LOG_BLOCK)
            ok = false;
    }
    free(block);
    free(parts);
    return close_source(&f, ok && !pending);
}

// Raw Snappy blocks occur in both tables and serialized template values.
static bool uncompress(Reader *r, Span input, BYTE **decoded, size_t *length) {
    uint64_t requested;
    if (!varint(&input, &requested) || !requested || requested > MAX_RECORD ||
        requested > MAX_SCAN - r->expanded)
        return false;
    size_t n = (size_t)requested, pos = 0;
    r->expanded += n;
    BYTE *out = malloc(n);
    if (!out)
        return false;
    while (input.n && pos < n) {
        int tag = *input.p;
        take(&input, 1, NULL);
        int op = tag & 3;
        size_t len = (size_t)(tag >> 2) + 1;
        if (op == 0) {
            if (len > 60) {
                int extra = (int)len - 60;
                if (input.n < (size_t)extra)
                    break;
                uint64_t literal = little(input.p, extra) + 1;
                if (literal > n - pos)
                    break;
                len = (size_t)literal;
                take(&input, (size_t)extra, NULL);
            }
            Span literal;
            if (len > n - pos || !take(&input, len, &literal))
                break;
            memcpy(out + pos, literal.p, len);
        } else {
            int extra = 1 << (op - 1);
            if (input.n < (size_t)extra)
                break;
            size_t back = (size_t)little(input.p, extra);
            take(&input, (size_t)extra, NULL);
            if (op == 1) {
                len = 4 + ((tag >> 2) & 7);
                back |= (size_t)(tag & 0xe0) << 3;
            }
            size_t end = pos + len;
            if (!back || back > pos || end > n)
                break;
            // Copies can overlap when a short pattern is repeated.
            for (; pos < end; pos++)
                out[pos] = out[pos - back];
            continue;
        }
        pos += len;
    }
    if (pos != n || input.n) {
        free(out);
        return false;
    }
    *decoded = out;
    *length = n;
    return true;
}
typedef struct {
    size_t offset, size;
} Block;
static bool handle(Span *s, size_t limit, Block *b) {
    uint64_t start, size;
    if (!varint(s, &start) || !varint(s, &size) || start > limit || size > MAX_RECORD ||
        size + 5 > limit - start)
        return false;
    *b = (Block){(size_t)start, (size_t)size};
    return true;
}
static BYTE *load_block(Reader *r, Source *file, Block b, size_t *len) {
    BYTE *p = malloc(b.size + 5);
    if (!p)
        return NULL;
    if (read_at(r, file, b.offset, p, b.size + 5) &&
        checksum(r, (uint32_t)little(p + b.size + 1, 4), (Span){p, b.size + 1}, -1)) {
        if (p[b.size] == 0) {
            *len = b.size;
            return p;
        }
        BYTE *result = NULL;
        if (p[b.size] == 1 && uncompress(r, (Span){p, b.size}, &result, len)) {
            free(p);
            return result;
        }
    }
    free(p);
    return NULL;
}

// An index block contains handles for data blocks, never another index.
static bool visit_block(Reader *r, Source *f, Block block, bool index) {
    size_t length = 0;
    BYTE *data = load_block(r, f, block, &length);
    if (!data)
        return false;
    size_t restarts = length < 4 ? 0 : (size_t)little(data + length - 4, 4);
    if (!restarts || restarts > (length - 4) / 4) {
        free(data);
        return false;
    }
    Span s = {data, length - 4 * (restarts + 1)};
    BYTE key[KEY_LIMIT];
    size_t prefix = 0;
    bool ok = true;
    while (s.n && ok) {
        uint64_t common, tail, n;
        Span suffix, value;
        if (!varint(&s, &common) || common > prefix || !varint(&s, &tail) || tail > MAX_RECORD ||
            !varint(&s, &n) || n > MAX_RECORD || !take(&s, (size_t)tail, &suffix) ||
            !take(&s, (size_t)n, &value)) {
            ok = false;
            break;
        }
        prefix = (size_t)common + suffix.n;
        if (index) {
            Block b;
            ok = handle(&value, block.offset, &b) && !value.n && visit_block(r, f, b, false);
        } else {
            if (common < sizeof key && tail) {
                size_t room = sizeof key - (size_t)common;
                memcpy(key + (size_t)common, suffix.p, suffix.n < room ? suffix.n : room);
            }
            if (prefix > sizeof key)
                continue;
            if (prefix < 8) {
                ok = false;
                break;
            }
            uint64_t tag = little(key + prefix - 8, 8);
            ok = (tag & 255) <= 1 && entry(r, tag >> 8, (tag & 1) != 0, (Span){key, prefix - 8}, value);
        }
    }
    free(data);
    return ok;
}
static bool table(Reader *r, const wchar_t *dir, uint64_t number0) {
    wchar_t name[64];
    swprintf(name, COUNT(name), L"%06llu.ldb", (unsigned long long)number0);
    Source f;
    if (!open_source(&f, dir, name, FILE_SHARE_READ, MAX_SCAN)) {
        swprintf(name, COUNT(name), L"%06llu.sst", (unsigned long long)number0);
        if (!open_source(&f, dir, name, FILE_SHARE_READ, MAX_SCAN))
            return false;
    }
    BYTE footer[48];
    Block meta, index;
    Span s = {footer, 40};
    bool ok = f.size >= sizeof footer && read_at(r, &f, f.size - sizeof footer, footer, sizeof footer) &&
              little(footer + 40, 8) == UINT64_C(0xdb4775248b80fb57) &&
              handle(&s, f.size - sizeof footer, &meta) && handle(&s, f.size - sizeof footer, &index) &&
              visit_block(r, &f, index, true);
    return close_source(&f, ok);
}
static bool current_version(Reader *r, const wchar_t *dir) {
    Source current;
    if (!open_source(&current, dir, L"CURRENT", FILE_SHARE_READ, 48))
        return false;
    BYTE data[48];
    wchar_t manifest[48];
    size_t n = current.size;
    bool ok = n >= 11 && read_at(r, &current, 0, data, n);
    close_source(&current, ok);
    if (!ok || memcmp(data, "MANIFEST-", 9) || data[n - 1] != '\n')
        return false;
    for (size_t i = 0; i < n - 1; i++) {
        if (i >= 9 && (data[i] < '0' || data[i] > '9'))
            return false;
        manifest[i] = data[i];
    }
    manifest[n - 1] = 0;
    if (!scan_log(r, dir, manifest, true))
        return false;
    for (int i = 0; i < r->count; i++)
        if (!table(r, dir, r->tables[i]))
            return false;
    wchar_t pattern[1024];
    if (!path_part(pattern, dir, L"*.log"))
        return false;
    WIN32_FIND_DATAW fd;
    HANDLE scan = FindFirstFileW(pattern, &fd);
    if (scan == INVALID_HANDLE_VALUE)
        return GetLastError() == ERROR_FILE_NOT_FOUND;
    int files = 0;
    do {
        const wchar_t *name = fd.cFileName;
        size_t digits = wcsspn(name, L"0123456789");
        if (!digits || digits > 19 || _wcsicmp(name + digits, L".log"))
            continue;
        uint64_t number0 = _wcstoui64(name, NULL, 10);
        if (number0 >= r->log || (number0 && number0 == r->previous))
            ok = ++files <= MAX_FILES && scan_log(r, dir, name, false);
        if (!ok)
            break;
    } while (FindNextFileW(scan, &fd));
    if (ok)
        ok = GetLastError() == ERROR_NO_MORE_FILES;
    FindClose(scan);
    return ok;
}

// Decode only JSON strings written by Open Architect. A structured clone
// containing an object, script, file handle or arbitrary blob is ineligible.
static Json *text_json(Span s, int encoding) {
    if (!s.n || s.n > LIMIT)
        return NULL;
    if (encoding == 'S')
        return parse((const char *)s.p, s.n);
    bool wide0 = encoding == 'c' || !encoding;
    if (wide0 && (s.n & 1))
        return NULL;
    int n = (int)(wide0 ? s.n / 2 : s.n);
    wchar_t *w = malloc((size_t)n * sizeof *w);
    if (!w)
        return NULL;
    if (wide0)
        memcpy(w, s.p, s.n);
    else
        for (int i = 0; i < n; i++)
            w[i] = s.p[i];
    int len = WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, w, n, NULL, 0, NULL, NULL);
    char *u = len > 0 && (unsigned)len <= LIMIT ? malloc((size_t)len) : NULL;
    Json *result = NULL;
    if (u && WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, w, n, u, len, NULL, NULL) == len)
        result = parse(u, (size_t)len);
    free(w);
    free(u);
    return result;
}
static bool tag_is(Span *s, BYTE tag) {
    return s->n && *s->p == tag && take(s, 1, NULL);
}
static Json *clone_string(Span s) {
    uint64_t version;
    if (!tag_is(&s, 0xff) || !varint(&s, &version))
        return NULL;
    if (tag_is(&s, 0xfe)) {
        Span trailer;
        if (!take(&s, 12, &trailer) || little(trailer.p, 8) || little(trailer.p + 8, 4))
            return NULL;
    }
    if (tag_is(&s, 0xff) && !varint(&s, &version))
        return NULL;
    while (tag_is(&s, 0)) {
    }
    if (!s.n)
        return NULL;
    int encoding = *s.p;
    take(&s, 1, NULL);
    Span content;
    if ((encoding != '"' && encoding != 'c' && encoding != 'S') || !read_span(&s, &content) ||
        (s.n && !tag_is(&s, 0)) || s.n)
        return NULL;
    return text_json(content, encoding);
}
static BYTE *template_blob(Reader *r, const wchar_t *base, TemplateDB *d, Span ref, size_t *size) {
    uint64_t len, index, number0, type_len, bytes;
    Span meta = {d->blob.p, d->blob.n};
    if (!varint(&ref, &len) || !len || len > MAX_RECORD || !varint(&ref, &index) || index || ref.n ||
        !tag_is(&meta, 0) || !varint(&meta, &number0) || !number0 || number0 > INT64_MAX ||
        !varint(&meta, &type_len) || type_len > 128 || !take(&meta, 2 * (size_t)type_len, NULL) ||
        !varint(&meta, &bytes) || bytes != len || meta.n)
        return NULL;
    wchar_t blobs[1024], folder0[1024], group[1024], dir[32], subdir[8], name[32];
    swprintf(dir, COUNT(dir), L"%llx", (unsigned long long)d->number);
    swprintf(subdir, COUNT(subdir), L"%02x", (unsigned)((number0 >> 8) & 255));
    swprintf(name, COUNT(name), L"%llx", (unsigned long long)number0);
    Source f;
    if (!profile_folder(blobs, base, L"file__0.indexeddb.blob") || !profile_folder(folder0, blobs, dir) ||
        !profile_folder(group, folder0, subdir) || !open_source(&f, group, name, FILE_SHARE_READ, (size_t)len))
        return NULL;
    BYTE *p = f.size == len ? malloc(f.size) : NULL;
    if (p && read_at(r, &f, 0, p, f.size))
        *size = f.size;
    else {
        free(p);
        p = NULL;
    }
    close_source(&f, true);
    return p;
}
static Json *template_list(Reader *r, const wchar_t *base, TemplateDB *d) {
    Span s = {d->templates.p, d->templates.n};
    uint64_t version;
    if (!varint(&s, &version))
        return NULL;
    BYTE *blob = NULL, *decoded = NULL;
    if (s.n >= 3 && !memcmp(s.p, "\xff\x11\x01", 3)) {
        take(&s, 3, NULL);
        blob = template_blob(r, base, d, s, &s.n);
        s.p = blob;
        if (!blob)
            return NULL;
    }
    if (s.n >= 3 && !memcmp(s.p, "\xff\x11\x02", 3)) {
        take(&s, 3, NULL);
        size_t length = 0;
        if (!uncompress(r, s, &decoded, &length)) {
            free(blob);
            return NULL;
        }
        s = (Span){decoded, length};
    }
    Json *result = clone_string(s);
    free(decoded);
    free(blob);
    return result;
}
static void release_reader(Reader *r) {
    discard_value(&r->database_id);
    for (int i = 0; i < COUNT(local_keys); i++)
        discard_value(&r->local[i]);
    for (int i = 0; i < r->databases; i++) {
        TemplateDB *d = &r->db[i];
        discard_value(&d->name);
        discard_value(&d->store);
        discard_value(&d->templates);
        discard_value(&d->blob);
    }
    free(r);
}
static bool decode_profile(Reader *r, const wchar_t *base, Json *result) {
    bool complete = true;
    if (r->indexed) {
        TemplateDB *current = NULL;
        // A newer mapping or deletion takes precedence over any old name
        // metadata still present in a superseded database.
        Value mapping = r->database_id;
        if (mapping.sequence && !mapping.n)
            return true;
        uint64_t selected = little(mapping.p, (int)mapping.n);
        if (mapping.sequence && (!selected || selected > INT64_MAX))
            return false;
        for (int i = 0; i < r->databases; i++) {
            TemplateDB *d = &r->db[i];
            if (!same_key((Span){d->store.p, d->store.n}, "kv", true))
                continue;
            bool named = same_key((Span){d->name.p, d->name.n}, "house-designer", true);
            if (selected) {
                if (d->number != selected)
                    continue;
                if (d->name.n && !named)
                    return false;
                current = d;
                break;
            }
            if (named && (!current || d->name.sequence > current->name.sequence))
                current = d;
        }
        if (current && current->templates.n) {
            Json *list = template_list(r, base, current);
            if (!list || list->kind != ARRAY) {
                drop(list);
                return false;
            }
            put(result, "idb:templates", list);
        }
    } else {
        for (int i = 0; i < COUNT(local_keys); i++) {
            Value *v0 = &r->local[i];
            if (!v0->n)
                continue;
            BYTE encoding = *v0->p;
            Json *j = encoding < 2 ? text_json((Span){v0->p + 1, v0->n - 1}, encoding) : NULL;
            const char *name = local_keys[i];
            Kind expected = SAME(name, "user-materials") || strstr(name, "templates") ? ARRAY : OBJECT;
            if (!j || j->kind != expected) {
                drop(j);
                complete = false;
            } else
                put(result, name, j);
        }
    }
    return complete;
}
static bool database(const wchar_t *source, Json *result, bool indexed) {
    wchar_t base[1024], dir[1024];
    if (!profile_folder(base, source, indexed ? L"IndexedDB" : L"Local Storage") ||
        !profile_folder(dir, base, indexed ? L"file__0.indexeddb.leveldb" : L"leveldb"))
        return true;
    // Opening an existing lock exclusively is read-only and prevents importing
    // a profile while its owner is adding records or compacting tables.
    Source lock;
    if (!open_source(&lock, dir, L"LOCK", 0, 4096) && GetLastError() != ERROR_FILE_NOT_FOUND)
        return false;
    Reader *r = calloc(1, sizeof *r);
    if (!r)
        return close_source(&lock, false);
    for (unsigned i = 0; i < 256; i++) {
        uint32_t c = i;
        for (int j = 0; j < 8; j++)
            c = (c >> 1) ^ (c & 1 ? 0x82f63b78u : 0);
        r->crc[i] = c;
    }
    r->indexed = indexed;
    bool ok = current_version(r, dir) && decode_profile(r, base, result);
    release_reader(r);
    return close_source(&lock, ok);
}
Json *read_earlier_profile(const wchar_t *source, bool *partial) {
    Json *result = node(OBJECT);
    bool local = database(source, result, false);
    bool indexed = database(source, result, true);
    *partial = !local || !indexed;
    return result;
}

// Keep the current undo, recovery, file history and archive policies. Never
// transfer startup requests, window handles or paths into the live session.
static bool portable_key(const char *key) {
    static const char *const keys[] = {"angleSnaps",
                                       "angleStep",
                                       "arcCreationMode",
                                       "axesFixed",
                                       "axesFloating",
                                       "axesOrigin",
                                       "cameraBar",
                                       "contextMenus",
                                       "crosshairSize",
                                       "crosshairs",
                                       "defaultMetricTemplate",
                                       "defaultTemplate",
                                       "dialogLastPanel",
                                       "dialogMemory",
                                       "dialogPreview",
                                       "dimSeparationSnaps",
                                       "displayGrid",
                                       "doorWindowLibrary",
                                       "editDisplay",
                                       "estimatingList",
                                       "estimatingListSpec",
                                       "estimatingMasterList",
                                       "grid",
                                       "gridSnaps",
                                       "hotkeyPreset",
                                       "hotkeys",
                                       "ifc",
                                       "interfaceTheme",
                                       "layerColumns",
                                       "layersSelectedOnly",
                                       "layersTree",
                                       "layersUsedOnly",
                                       "layoutDrawingSheet",
                                       "libraryBrowser",
                                       "lighting",
                                       "materials",
                                       "menuShowIcons",
                                       "monochrome",
                                       "newPlanUnits",
                                       "objectSnaps",
                                       "paletteFamily",
                                       "panelDisplay",
                                       "panoSize",
                                       "perpendicular",
                                       "polygonRoom",
                                       "recordPath",
                                       "renderingBar",
                                       "scrollDistance",
                                       "showAbove",
                                       "showBelow",
                                       "showGrid",
                                       "showLineWeights",
                                       "showSidebar",
                                       "showSnap",
                                       "showStatusBar",
                                       "showToolbars",
                                       "sideWindows",
                                       "stairs",
                                       "startEndIndicators",
                                       "statusFields",
                                       "stopWhenConnected",
                                       "templates",
                                       "temporaryDimensions",
                                       "toolPalette",
                                       "toolbarArrangement",
                                       "toolbarButtonSize",
                                       "toolbarConfig",
                                       "toolbarMode",
                                       "toolbarsHidden",
                                       "video",
                                       "viewColors",
                                       "wallFill",
                                       "walls"};
    for (int i = 0; i < COUNT(keys); i++)
        if (SAME(key, keys[i]))
            return true;
    return false;
}
static Json *profile_preferences(Json *data) {
    Json *prefs = get(data, "prefs"), *values = node(OBJECT);
    EACH (prefs, i) {
        Json *item = at(prefs, i);
        if (item->kind != NIL && portable_key(item->key))
            put(values, item->key, copy(item));
    }
    if (!get(values, "newPlanUnits") && *text(prefs, "units")) {
        bool metric = is(prefs, "units", "mm") || is(prefs, "units", "cm") || is(prefs, "units", "m");
        setstr(values, "newPlanUnits", metric ? "metric" : "imperial");
    }
    const char *old[] = {"chiefShowToolbars", "chiefShowStatusBar"};
    const char *current[] = {"showToolbars", "showStatusBar"};
    for (int i = 0; i < COUNT(old); i++)
        if (!get(values, current[i]) && get(prefs, old[i]))
            setbool(values, current[i], option(prefs, old[i], true));
    if (get(data, "toolbar-last-used"))
        put(values, "lastChildTools", copy(get(data, "toolbar-last-used")));
    return values;
}
static int preference_changes(Json *dest, Json *incoming, bool replace) {
    int changes = 0;
    EACH (incoming, i) {
        Json *item = at(incoming, i), *old = get(dest, item->key);
        if (old && (!replace || json_stamp(0, old) == json_stamp(0, item)))
            continue;
        if (SAME(item->key, "defaultTemplate") || SAME(item->key, "defaultMetricTemplate")) {
            Json *t = find_id(get(app.lib.data, "templates"), str(item));
            if (!t)
                t = find_id(get(app.templates, "items"), str(item));
            if (!t || !get(t, "plan") ||
                metric_plan(get(t, "plan")) != SAME(item->key, "defaultMetricTemplate"))
                continue;
        }
        put(dest, item->key, copy(item));
        changes++;
    }
    return changes;
}
static bool add_template(Json *items, Json *source) {
    Json *p = get(source, "plan");
    if (!p || p->kind != OBJECT || !*id(source) || strlen(id(source)) > 240 || !*text(source, "name") ||
        strlen(text(source, "name")) > 1023 || count(items) >= 32 ||
        find_id(get(app.lib.data, "templates"), id(source)) || find_id(items, id(source)))
        return false;
    EACH (items, i)
        if (!_stricmp(text(at(items, i), "name"), text(source, "name")))
            return false;
    Document *d = calloc(1, sizeof *d);
    if (!d)
        return false;
    Json *candidate = copy(p);
    if (is(source, "units", "metric") || is(source, "units", "imperial"))
        setstr(candidate, "units", text(source, "units"));
    bool ok = load_doc(d, candidate);
    if (ok) {
        Json *t = push(items, node(OBJECT));
        setstr(t, "id", id(source));
        setstr(t, "name", text(source, "name"));
        setstr(t, "units", metric_plan(d->plan) ? "metric" : "imperial");
        setstr(t, "description", text(source, "description"));
        setstr(t, "created", text(source, "created"));
        put(t, "plan", copy(d->plan));
    }
    release_doc(d);
    free(d);
    return ok;
}
static int add_defaults(Json *library, Json *defaults) {
    int added = 0;
    for (int i = 0; i < 2; i++) {
        const char *key = i ? "metric" : "imperial";
        Json *source = get(defaults, key);
        if (!source && get(defaults, "settings") && metric_plan(defaults) == (i != 0))
            source = defaults;
        Json *s = get(source, "settings");
        if (!s || s->kind != OBJECT || get(library, key))
            continue;
        Json *t = put(library, key, node(OBJECT));
        put(t, "settings", copy(s));
        setstr(t, "units", key);
        setstr(t, "saved", text(source, "saved"));
        Json *walls = get(source, "wallTypes");
        if (walls && walls->kind == ARRAY && count(walls) <= MAX_WALL_TYPES)
            put(t, "wallTypes", copy(walls));
        added++;
    }
    return added;
}
static bool add_material(Json *catalog, Json *item) {
    Json *m = get(item, "material"), *image0 = get(item, "image");
    if (strncmp(id(m), "user:", 5) || !id(m)[5] || strlen(id(m)) > 240 ||
        count(get(catalog, "customMaterials")) >= 2048 || find_id(get(catalog, "customMaterials"), id(m)))
        return false;
    const char *texture = text(m, "texture");
    if (!strncmp(texture, "asset:", 6)) {
        if (!*id(image0) || strlen(id(image0)) > 240 || !SAME(id(image0), texture + 6))
            return false;
        int w, h;
        uint32_t *pixels = NULL;
        if (!decode_picture(image0, 32, &pixels, &w, &h))
            return false;
        free(pixels);
        Json *added = transfer_texture(catalog, image0, true);
        if (!added)
            return false;
        char ref[256];
        snprintf(ref, sizeof ref, "asset:%s", id(added));
        setstr(m, "texture", ref);
    }
    return save_material(catalog, m) != NULL;
}
typedef struct {
    Json *settings, *templates, *catalog;
    int plans, defaults, finishes, skipped;
} ImportData;
static ImportData prepare_import(Json *data) {
    ImportData result = {profile_preferences(data), copy(app.templates), copy(app.catalog)};
    Json *items = ensure(result.templates, "items", ARRAY);
    for (int j = 0; j < 2; j++) {
        Json *list = get(data, j ? "templates" : "idb:templates");
        EACH (list, i) {
            if (items && add_template(items, at(list, i)))
                result.plans++;
            else
                result.skipped++;
        }
    }
    result.defaults = add_defaults(result.templates, get(data, "my-defaults"));
    Json *materials = get(data, "user-materials");
    EACH (materials, i) {
        if (i < 2048 && add_material(result.catalog, at(materials, i)))
            result.finishes++;
        else
            result.skipped++;
    }
    return result;
}

static bool save_import(const wchar_t *path, Json **dest, Json **next, size_t limit) {
    if (!*path || !save_bounded_json(path, *next, limit))
        return false;
    drop(*dest);
    *dest = *next;
    *next = NULL;
    return true;
}
static void accept_import(ImportData *data, Json *options) {
    unsigned failed = 0;
    int settings0 = 0, plans = 0, defaults = 0, materials = 0;
    if (flag(options, "library") && (data->plans || data->defaults)) {
        if (save_import(app.templates_path, &app.templates, &data->templates, LIMIT)) {
            plans = data->plans;
            defaults = data->defaults;
        } else
            failed |= 1;
    }
    if (flag(options, "materials") && data->finishes) {
        if (save_import(app.catalog_path, &app.catalog, &data->catalog, 16 * PROFILE_MB))
            materials = data->finishes;
        else
            failed |= 2;
    }
    if (flag(options, "preferences")) {
        Json *next = copy(app.prefs);
        int n = preference_changes(next, data->settings, flag(options, "replace"));
        if (n && save_import(app.preferences_path, &app.prefs, &next, PROFILE_MB))
            settings0 = n;
        else if (n)
            failed |= 4;
        drop(next);
    }
    if (materials || settings0 || plans || defaults) {
        migrate_templates();
        preferences_apply();
        theme_update();
        app.rebuild = true;
        preview_stop();
        arrange_windows();
        for (int i = 0; i < PANEL_COUNT; i++)
            browser_refresh(i, true);
        view_refresh();
        update_ui();
        redraw();
    }
    wchar_t summary[512];
    swprintf(summary, COUNT(summary),
             L"Templates added    %d\nDefault sets added    %d\nMaterials added    %d\nPreferences updated    "
             L"%d%ls%ls%ls%ls",
             plans, defaults, materials, settings0,
             failed ? L"\n\nCheck the file location and size limit for each list that could not be saved."
                    : L"",
             failed & 1 ? L"\nTemplates and defaults were left unchanged (32 MB limit)." : L"",
             failed & 2 ? L"\nThe material catalog was left unchanged (16 MB limit)." : L"",
             failed & 4 ? L"\nPreferences were left unchanged (1 MB limit)." : L"");
    native_prompt(app.main, summary, L"Import Earlier Data",
                  MB_OK | (failed ? MB_ICONWARNING : MB_ICONINFORMATION));
}
static void review_import(ImportData *data, const char *name, bool partial) {
    Json *options = node(OBJECT);
    setbool(options, "preferences", count(data->settings) > 0);
    setbool(options, "library", data->plans + data->defaults > 0);
    setbool(options, "materials", data->finishes > 0);
    char summary[180], skipped[120];
    snprintf(summary, sizeof summary, "Templates %d   Defaults %d   Materials %d   Preferences %d", data->plans,
             data->defaults, data->finishes, count(data->settings));
    snprintf(skipped, sizeof skipped, "Duplicates or unsupported items skipped    %d", data->skipped);
    const Setting choices[] = {{L"Import", "_profile", L"Earlier profile", READ_FIELD, 0, 0, 0, name},
                               {L"Import", "_count", L"Available", READ_FIELD, 0, 0, 0, summary},
                               {L"Import", "library", L"Add templates and defaults",
                                data->plans || data->defaults ? CHECK_BOX : READ_FIELD, 0, 0, 0, "None to add"},
                               {L"Import", "materials", L"Add user materials",
                                data->finishes ? CHECK_BOX : READ_FIELD, 0, 0, 0, "None to add"},
                               {L"Import", "preferences", L"Import preferences",
                                count(data->settings) ? CHECK_BOX : READ_FIELD, 0, 0, 0, "None to add"},
                               {L"Import", "replace", L"Replace existing preferences",
                                count(data->settings) ? CHECK_BOX : READ_FIELD, 0, 0, 0, "No"},
                               {L"Import", "_info", L"Review", READ_FIELD, 0, 0, 0, skipped},
                               {L"Import", "_warning", L"Partial import", READ_FIELD, 0, 0, 0,
                                "Some data could not be read. Close the old editor before retrying."}};
    Inspector ui = {L"Import Earlier Data", options, choices, COUNT(choices) - (partial ? 0 : 1), app.main};
    ui.help = L"Bring in data from an earlier version of Open Architect. Import adds missing entries. "
              L"Replace existing preferences lets earlier values take precedence. File history, recovery and "
              L"undo settings stay unchanged. The earlier profile is read only.";
    if (inspect_settings(&ui) &&
        (flag(options, "preferences") || flag(options, "materials") || flag(options, "library")))
        accept_import(data, options);
    drop(options);
}
void import_profile(void) {
    static const wchar_t *const names[] = {L"Open 3D House Designer", L"Open Architect"};
    static const char *const labels[] = {"Open 3D House Designer", "Open Architect"};
    wchar_t profile[1024], check[1024];
    int found[COUNT(names)], n = 0;
    for (int i = 0; i < COUNT(names); i++)
        if (profile_folder(profile, app.roaming, names[i]) &&
            (profile_folder(check, profile, L"Local Storage") || profile_folder(check, profile, L"IndexedDB")))
            found[n++] = i;
    if (!n) {
        notice(L"No earlier Open Architect profile was found for this Windows account.");
        return;
    }
    int pick = 0;
    if (n > 1) {
        Json *rows = node(ARRAY);
        for (int i = 0; i < n; i++)
            list_row(rows, labels[found[i]], NULL);
        pick = choose_item(app.main, L"Earlier Open Architect Profiles", rows, 0, L"Review");
        drop(rows);
    }
    if (pick < 0 || pick >= n || !profile_folder(profile, app.roaming, names[found[pick]]))
        return;
    HCURSOR before = SetCursor(LoadCursorW(NULL, IDC_WAIT));
    bool partial;
    Json *raw = read_earlier_profile(profile, &partial);
    ImportData data = prepare_import(raw);
    drop(raw);
    SetCursor(before);
    if (!count(data.settings) && !data.plans && !data.finishes && !data.defaults) {
        if (partial)
            notice(L"The earlier profile could not be read. Close the old editor and try again.");
        else
            notice(L"No new templates, materials, defaults or preferences were found.");
    } else
        review_import(&data, labels[found[pick]], partial);
    drop(data.settings);
    drop(data.templates);
    drop(data.catalog);
}
