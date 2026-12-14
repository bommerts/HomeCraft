#include "layout.h"
#include "exchange.h"
#include <io.h>

static const void *resource(int key, size_t *len) {
    HRSRC r = FindResourceW(NULL, MAKEINTRESOURCEW(key), RT_RCDATA);
    if (!r)
        return NULL;
    *len = SizeofResource(NULL, r);
    HGLOBAL data = LoadResource(NULL, r);
    return data ? LockResource(data) : NULL;
}
static Json *catalog_resource(int key) {
    size_t size = 0;
    const char *raw = resource(key, &size);
    return raw ? parse(raw, size) : NULL;
}
Library embedded_library(void) {
    Library lib = {.data = catalog_resource(101)};
    lib.models = resource(102, &lib.bytes);
    lib.stock = resource(105, &lib.stock_bytes);
    Json *base = get(lib.data, "items"), *stock = catalog_resource(104);
    Json *items = get(stock, "items"), *sources = get(stock, "collections");
    bool ok = lib.models && lib.stock && base && base->kind == OBJECT && count(items) &&
              items->kind == OBJECT && count(sources);
    // Keep the original IDs and mesh offsets intact. Both mesh banks stay
    // mapped from resources, and each definition has just one owner.
    for (int i = 0; ok && i < count(items); i++) {
        Json *item = at(items, i);
        ok = item->key && is(item, "id", item->key) && !get(base, item->key) &&
             get(sources, text(item, "collection")) && get(get(item, "mesh"), "stockOffset");
        if (ok) {
            items->child[i] = NULL;
            push(base, item);
        }
    }
    if (ok)
        put(lib.data, "collections", copy(sources));
    drop(stock);
    if (!ok) {
        drop(lib.data);
        return (Library){0};
    }
    return lib;
}

// Windows allows long paths. Keep these buffers out of nested message handlers.
wchar_t *file_buffer(void) {
    wchar_t *path = resize(NULL, PATH_CHARS * sizeof *path);
    *path = 0;
    return path;
}
static bool reserved_name(const wchar_t *name) {
    size_t n = wcscspn(name, L".");
    while (n && name[n - 1] == L' ')
        n--;
    if (n == 3)
        return !_wcsnicmp(name, L"CON", 3) || !_wcsnicmp(name, L"NUL", 3) || !_wcsnicmp(name, L"AUX", 3) ||
               !_wcsnicmp(name, L"PRN", 3);
    if (n == 4)
        return (!_wcsnicmp(name, L"COM", 3) || !_wcsnicmp(name, L"LPT", 3)) &&
               wcschr(L"0123456789\xb9\xb2\xb3", name[3]);
    return (n == 6 && !_wcsnicmp(name, L"CONIN$", 6)) || (n == 7 && !_wcsnicmp(name, L"CONOUT$", 7));
}
static const wchar_t *leaf_name(const wchar_t *path) {
    const wchar_t *leaf = path;
    for (; *path; path++)
        if (*path == L'\\' || *path == L'/')
            leaf = path + 1;
    return leaf;
}
/* The Windows picker supplies a default extension only for names without
   one. Never turn an existing plan or import into another file format. */
bool select_file(wchar_t *path, bool save, const wchar_t *ext, const wchar_t *filter) {
    if (!native_file(path, save, ext, filter))
        return false;
    if (!save)
        return true;
    const wchar_t *name = leaf_name(path), *dot = wcsrchr(name, L'.');
    if (ext && *ext && dot && dot != name && !wcschr(name, L':') && !reserved_name(name) &&
        (!_wcsicmp(dot + 1, ext) || (!_wcsicmp(ext, L"jpg") && !_wcsicmp(dot, L".jpeg")) ||
         (!_wcsicmp(ext, L"html") && !_wcsicmp(dot, L".htm"))))
        return true;
    if (ext && !_wcsicmp(ext, L"house") && !plan_target(path))
        notice(L"Chief Architect .plan files are import-only. Choose a .house file to save your work.");
    else {
        wchar_t msg[224];
        swprintf(msg, COUNT(msg),
                 L"Use a filename matching the selected format (.%ls). The file was left unchanged.",
                 ext ? ext : L"");
        notice(msg);
    }
    return false;
}
wchar_t *select_path(bool save, const wchar_t *ext, const wchar_t *filter) {
    wchar_t *path = file_buffer();
    if (select_file(path, save, ext, filter))
        return path;
    free(path);
    return NULL;
}
void media_filename(wchar_t name[32768], const char *title, const wchar_t *extension) {
    wide(name, 32768, title ? title : "");
    size_t n = wcslen(name);
    if (n > 220) {
        n = 220;
        if (name[n - 1] >= 0xd800 && name[n - 1] <= 0xdbff)
            n--;
        name[n] = 0;
    }
    wchar_t *dot = wcsrchr(name, L'.');
    if (dot && (!_wcsicmp(dot, extension) || !_wcsicmp(dot, L".webm") || !_wcsicmp(dot, L".mp4"))) {
        *dot = 0;
        n = (size_t)(dot - name);
    }
    for (size_t i = 0; i < n; ++i)
        if (name[i] < L' ' || wcschr(L"\\/:*?\"<>|", name[i]))
            name[i] = L'-';
    while (n && (name[n - 1] == L'.' || name[n - 1] == L' '))
        name[--n] = 0;
    if (!n)
        wcscpy(name, L"House walkthrough");
    else if (reserved_name(name)) {
        memmove(name + 1, name, (n + 1) * sizeof *name);
        name[0] = L'_';
    }
    wcscat(name, extension);
}

static size_t filename_part(wchar_t *out, const wchar_t *s, size_t limit) {
    size_t n = 0;
    bool space = false;
    for (; *s && n < limit; s++) {
        if (*s <= L' ' || wcschr(L"\\/:*?\"<>|", *s)) {
            space = n != 0;
            continue;
        }
        if (space && n + 1 < limit)
            out[n++] = L' ';
        space = false;
        out[n++] = *s;
    }
    if (n && out[n - 1] >= 0xd800 && out[n - 1] <= 0xdbff)
        n--;
    while (n && (out[n - 1] == L'.' || out[n - 1] == L' '))
        n--;
    out[n] = 0;
    return n;
}
void export_filename(wchar_t name[32768], const char *title, const char *suffix, const wchar_t *extension) {
    wchar_t part[2048];
    wide(part, COUNT(part), title ? title : "");
    size_t n = filename_part(name, part, 220);
    if (!n) {
        const wchar_t *base = leaf_name(app.path);
        wcsncpy(part, base, COUNT(part) - 1);
        part[COUNT(part) - 1] = 0;
        wchar_t *dot = wcsrchr(part, L'.');
        if (dot && dot[1])
            *dot = 0;
        n = filename_part(name, part, 220);
    }
    if (!n) {
        wcscpy(name, L"My House");
        n = wcslen(name);
    }
    if (suffix && *suffix) {
        wide(part, COUNT(part), suffix);
        size_t length = filename_part(part, part, 154);
        if (length) {
            if (n + 3 + length > 220)
                filename_part(name, name, 217 - length);
            wcscat(name, L" - ");
            wcscat(name, part);
        }
    }
    if (reserved_name(name)) {
        memmove(name + 1, name, (wcslen(name) + 1) * sizeof *name);
        name[0] = L'_';
    }
    wcscat(name, extension);
}
Json *read_plan(const wchar_t *path) {
    FILE *f = _wfopen(path, L"rb");
    if (!f)
        return NULL;
    int64_t size = _filelengthi64(_fileno(f));
    Json *p = NULL;
    if (size > 0 && size <= LIMIT) {
        char *raw = resize(NULL, (size_t)size);
        if (fread(raw, 1, (size_t)size, f) == (size_t)size)
            p = parse(raw, (size_t)size);
        free(raw);
    }
    fclose(f);
    return p;
}
bool saving_name(const wchar_t *path, wchar_t temp[32768]) {
    if (!path || !*path || wcslen(path) > 32730)
        return false;
    const wchar_t *name = leaf_name(path);
    if (!*name || wcschr(name, L':') || reserved_name(name))
        return false;
    // Don't lengthen a valid filename beyond the filesystem's component limit.
    // Keep the staging file next to its target for a same-volume rename.
    if (wcslen(path) + 20 >= MAX_PATH || wcslen(name) > 235) {
        unsigned hash = 2166136261u;
        for (const wchar_t *c = name; *c; c++)
            hash = (hash ^ *c) * 16777619u;
        int prefix = (int)(name - path);
        if (wcslen(name) > 29)
            return swprintf(temp, 32768, L"%.*ls.oa-%08lx-%08x.tmp", prefix, path, GetCurrentProcessId(),
                            hash) > 0;
    }
    return swprintf(temp, 32768, L"%ls.%lu.tmp", path, GetCurrentProcessId()) > 0;
}
FILE *saving(const wchar_t *path, wchar_t temp[32768]) {
    return saving_name(path, temp) ? _wfopen(temp, L"wbx") : NULL;
}
FILE *begin_output(FileOutput *out, const wchar_t *target) {
    *out = (FileOutput){.target = target, .temp = file_buffer()};
    out->stream = saving(target, out->temp);
    if (!out->stream) {
        free(out->temp);
        *out = (FileOutput){0};
    }
    return out->stream;
}
bool close_output(FILE *stream, bool written) {
    bool ok = written && !ferror(stream) && !fflush(stream) && !_commit(_fileno(stream));
    return fclose(stream) == 0 && ok;
}
bool end_output(FileOutput *out, bool written) {
    if (!out->stream)
        return false;
    bool ok = close_output(out->stream, written) &&
              MoveFileExW(out->temp, out->target, MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH);
    if (!ok)
        DeleteFileW(out->temp);
    free(out->temp);
    *out = (FileOutput){0};
    return ok;
}
bool save_bytes(const wchar_t *path, const char *s) {
    FileOutput out;
    FILE *f = begin_output(&out, path);
    return f && end_output(&out, fputs(s, f) >= 0);
}
void csv_cell(FILE *f, const char *s) {
    fputc('"', f);
    if (*s && strchr("=+-@\t\r", *s))
        fputc('\'', f);
    while (*s) {
        if (*s == '"')
            fputc('"', f);
        fputc(*s++, f);
    }
    fputc('"', f);
}
static void schedule(FILE *f) {
    fputs("\xef\xbb\xbf"
          "Floor,Category,Item,Width (in),Depth (in),Height (in),Length (ft),Area (sq ft)\r\n",
          f);
    Json *levels = get(plan(), "levels");
    EACH (levels, i) {
        Json *l = at(levels, i);
        Faces faces = detect(plan(), id(l));
        for (int j = 0; j < faces.n; j++) {
            csv_cell(f, text(l, "name"));
            fputs(",Room,", f);
            csv_cell(f, text(faces.room[j].tag, "name"));
            fprintf(f, ",,,,,%.3f\r\n", faces.room[j].area / 144);
        }
        free_faces(&faces);
        const char *sets[] = {"walls", "openings", "objects", "stairs", "beams", "mepRuns"};
        for (int k = 0; k < COUNT(sets); k++) {
            Json *a = get(plan(), sets[k]);
            EACH (a, j) {
                Json *o = at(a, j), *parent = k == 1 ? host(plan(), o) : o;
                if (!is(parent, "levelId", id(l)))
                    continue;
                csv_cell(f, text(l, "name"));
                fprintf(f, ",%s,", sets[k]);
                const char *label = k == 2   ? text(definition(app.lib, o), "name")
                                    : k == 1 ? text(definition(app.lib, o), "label")
                                             : text(o, "kind");
                csv_cell(f, *label ? label : sets[k]);
                double len = length(vec(o));
                Json *pts = get(o, "pts");
                for (int t = 1; t < count(pts); t++)
                    len += dist(xy(at(pts, t - 1)), xy(at(pts, t)));
                fprintf(f, ",%.4g,%.4g,%.4g,%.4f,%.4f\r\n", number(o, "width", num(o, "thickness")),
                        num(o, "depth"), num(o, "height"), len / 12, len * num(o, "height") / 144);
            }
        }
    }
}
static bool dxf(FILE *f, bool all) {
    Json *opts = node(OBJECT);
    setbool(opts, "all", all);
    setbool(opts, "centerlines", true);
    setbool(opts, "aci", false);
    setbool(opts, "fills", false);
    setbool(opts, "patterns", false);
    bool ok = dxf_write(f, opts);
    drop(opts);
    return ok;
}

bool export_file(int command) {
    const wchar_t *ext, *filter;
    switch (command) {
    case IMAGE_PLAN:
        return export_plan_image();
    case IMAGE_3D:
        return render_command(R_EXPORT);
    case DXF_FILE:
    case DXF_ALL_FILE:
    case DWG_FILE:
    case DWG_ALL_FILE:
        return export_drawing(command);
    case IFC_FILE:
        return export_ifc();
    case ESTIMATE_FILE:
        ext = L"csv";
        filter = L"Materials list (*.csv)\0*.csv\0";
        break;
    case PDF_FILE:
        ext = L"pdf";
        filter = L"Construction sheets (*.pdf)\0*.pdf\0";
        break;
    case PNG_FILE:
        ext = L"png";
        filter = L"Current view (*.png)\0*.png\0";
        break;
    case CSV_FILE:
        ext = L"csv";
        filter = L"Schedule (*.csv)\0*.csv\0";
        break;
    case MODEL_EXPORT:
    case OBJ_FILE:
    case GLB_FILE:
    case GLTF_FILE:
    case USDZ_FILE:
    case DAE_FILE:
    case STUDIO_FILE:
    case STL_FILE:
    case DXF3D_FILE:
        return export_model(command);
    default:
        return false;
    }
    wchar_t *path = select_path(true, ext, filter);
    bool ok = !path || write_export(path, command);
    free(path);
    return ok;
}
bool write_export(const wchar_t *path, int command) {
    Json *model = model_options(command);
    if (model) {
        setbool(model, "zip", false);
        bool result = save_model(path, model);
        drop(model);
        return result;
    }
    FileOutput out;
    FILE *f = begin_output(&out, path);
    if (!f)
        return false;
    bool ok = true;
    if (command == PDF_FILE || command == PNG_FILE)
        ok = write_drawing(f, command == PDF_FILE);
    else if (command == IFC_FILE)
        ok = write_ifc(f);
    else if (command == ESTIMATE_FILE)
        ok = estimate_csv(f);
    else if (command == CSV_FILE)
        schedule(f);
    else if (command == DXF_FILE || command == DXF_ALL_FILE)
        ok = dxf(f, command == DXF_ALL_FILE);
    else
        ok = false;
    return end_output(&out, ok);
}
void printing(void) {
    quick_output(app.main, PRINT_PLAN);
}
