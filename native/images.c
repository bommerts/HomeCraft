#include "layout.h"

static SIZE view_size(bool three) {
    RECT r;
    HWND window = three ? app.gl : app.canvas;
    if (window && GetClientRect(window, &r) && r.right > 0 && r.bottom > 0)
        return (SIZE){r.right, r.bottom};
    if (app.width > 0 && app.height > 0)
        return (SIZE){app.width, app.height};
    return three ? (SIZE){1600, 1000} : (SIZE){1200, 800};
}
bool image_layout(Json *o, bool three, ImageLayout *out) {
    *out = (ImageLayout){.level = app.level};
    SIZE size = view_size(three);
    if (three) {
        double factor = is(o, "size", "view4") ? 4 : is(o, "size", "view1") ? 1 : 2;
        if (is(o, "size", "hd"))
            size = (SIZE){1920, 1080};
        else if (is(o, "size", "4k"))
            size = (SIZE){3840, 2160};
        else if (is(o, "size", "square"))
            size = (SIZE){2048, 2048};
        else {
            size.cx = (LONG)clamp(size.cx * factor, 16, 8192);
            size.cy = (LONG)clamp(size.cy * factor, 16, 8192);
        }
        out->width = size.cx;
        out->height = size.cy;
        return true;
    }
    Json *levels = get(plan(), "levels");
    if (*text(o, "levelId")) {
        out->level = -1;
        EACH (levels, i)
            if (is(o, "levelId", id(at(levels, i)))) {
                out->level = i;
                break;
            }
    }
    if (!at(levels, out->level))
        return false;
    if (is(o, "area", "view")) {
        out->center = app.center;
        out->zoom = app.zoom;
        out->logical_width = size.cx;
        out->logical_height = size.cy;
    } else {
        PlanWindow state = begin_plan_output(out->level, o, v(0, 0), 2, 4000, 4000);
        Bounds b = measure_output();
        end_plan_output(state);
        if (!b.valid)
            return false;
        V span = add(sub(b.hi, b.lo), v(72, 72));
        if (!isfinite(span.x + span.y) || span.x <= 0 || span.y <= 0)
            return false;
        out->zoom = fmin(2, 4000 / fmax(span.x, span.y));
        out->center = mul(add(b.lo, b.hi), .5);
        out->logical_width = (int)clamp(ceil(span.x * out->zoom), 1, 4000);
        out->logical_height = (int)clamp(ceil(span.y * out->zoom), 1, 4000);
    }
    double factor = is(o, "scale", "1") ? 1 : is(o, "scale", "4") ? 4 : clamp(number(o, "scale", 2), 1, 4);
    factor = fmin(factor, 16000. / fmax(out->logical_width, out->logical_height));
    out->width = (int)fmax(1, round(out->logical_width * factor));
    out->height = (int)fmax(1, round(out->logical_height * factor));
    return isfinite(out->zoom) && out->zoom > 0;
}

typedef struct {
    ImageLayout size;
    PlanWindow saved;
    HDC dc;
    HBITMAP bitmap;
    HGDIOBJ prev;
    BYTE *pixels;
    int first, lines;
    bool plan_output;
} Picture;
static void close_picture(Picture *im) {
    if (im->plan_output)
        end_plan_output(im->saved);
    if (im->prev)
        SelectObject(im->dc, im->prev);
    if (im->bitmap)
        DeleteObject(im->bitmap);
    if (im->dc)
        DeleteDC(im->dc);
}
static void top_down(BYTE *pixels, int w, int h) {
    // OpenGL rows start at the bottom. Reverse once in the DIB itself.
    size_t stride = (size_t)w * 4;
    BYTE *row = resize(NULL, stride);
    for (int y = 0; y < h / 2; y++) {
        BYTE *a = pixels + y * stride, *b = pixels + (h - y - 1) * stride;
        memcpy(row, a, stride);
        memcpy(a, b, stride);
        memcpy(b, row, stride);
    }
    free(row);
}
bool camera_picture(Json *picture, Json *camera, int width, int height) {
    BYTE *pixels = NULL;
    HBITMAP bitmap = camera_bitmap(width, height, camera, &pixels, true);
    if (!bitmap)
        return false;
    top_down(pixels, width, height);
    bool ok = picture_jpeg(picture, pixels, width, height);
    DeleteObject(bitmap);
    return ok;
}
static bool open_picture(Picture *im, ImageLayout size, Json *o, bool three, bool full) {
    *im = (Picture){.size = size, .first = -1};
    int w = size.width, h = size.height;
    if (three) {
        int old = app.view;
        Json *automatic = NULL, *pose = NULL;
        if (app.view == PLAN_VIEW) {
            if (app.tiled && app.tiled_view > PLAN_VIEW && app.lens)
                app.view = app.tiled_view;
            else if (!(pose = recent_camera_pose())) {
                automatic = pose = node(OBJECT);
                capture_camera(pose);
                camera_look(plan(), pose);
            }
        }
        im->bitmap = camera_bitmap(w, h, pose, &im->pixels, true);
        app.view = old;
        drop(automatic);
        if (!im->bitmap)
            return false;
        top_down(im->pixels, w, h);
        return true;
    }
    im->dc = CreateCompatibleDC(NULL);
    if (!im->dc)
        return false;
    int lines = full ? h : image_strip(w, h);
    BITMAPINFO bi = {.bmiHeader = {.biSize = sizeof(BITMAPINFOHEADER),
                                   .biWidth = w,
                                   .biHeight = -lines,
                                   .biPlanes = 1,
                                   .biBitCount = 32}};
    im->bitmap = CreateDIBSection(im->dc, &bi, DIB_RGB_COLORS, (void **)&im->pixels, NULL, 0);
    if (!im->bitmap || !(im->prev = SelectObject(im->dc, im->bitmap)) || !SetMapMode(im->dc, MM_ANISOTROPIC) ||
        !SetWindowExtEx(im->dc, size.logical_width, size.logical_height, NULL) ||
        !SetViewportExtEx(im->dc, w, h, NULL)) {
        close_picture(im);
        return false;
    }
    im->saved =
        begin_plan_output(size.level, o, size.center, size.zoom, size.logical_width, size.logical_height);
    im->plan_output = true;
    return true;
}
static const BYTE *picture_rows(void *source, int y, int lines) {
    Picture *im = source;
    if (!im->plan_output)
        return im->pixels + (size_t)y * im->size.width * 4;
    if (im->first != y || im->lines != lines) {
        if (!SetViewportOrgEx(im->dc, 0, -y, NULL))
            return NULL;
        render_plan(im->dc);
        if (!GdiFlush())
            return NULL;
        im->first = y;
        im->lines = lines;
    }
    return im->pixels;
}
static bool save_layout(const wchar_t *path, Json *o, ImageLayout size, bool three) {
    Picture im;
    if (!open_picture(&im, size, o, three, false))
        return false;
    bool ok = save_image_rows(path, size.width, size.height, o, picture_rows, &im, NULL);
    close_picture(&im);
    return ok;
}
bool save_view_image(const wchar_t *path, Json *o, bool three) {
    ImageLayout size;
    return image_layout(o, three, &size) && save_layout(path, o, size, three);
}
bool capture_picture(const wchar_t *path, int w, int h, Json *options) {
    if (w < 1 || h < 1 || w > 8192 || h > 8192 || (size_t)w * h > 16777216)
        return false;
    return save_layout(path, options, (ImageLayout){.width = w, .height = h, .level = app.level}, true);
}
/* Keep the fixed-size quick PNG entry point for direct file exports. */
bool write_current_png(FILE *f) {
    bool three = app.view != PLAN_VIEW;
    ImageLayout size = {.width = 3200,
                        .height = 2400,
                        .level = app.level,
                        .logical_width = 1600,
                        .logical_height = 1200,
                        .zoom = 1};
    if (three) {
        SIZE current = view_size(true);
        double ratio = 2048. / fmax(current.cx, current.cy);
        size.width = (int)fmax(1, round(current.cx * ratio));
        size.height = (int)fmax(1, round(current.cy * ratio));
    }
    Picture im;
    if (!open_picture(&im, size, NULL, three, true))
        return false;
    if (!three)
        fit_plan();
    bool ok = picture_rows(&im, 0, size.height) != NULL && write_pixels(f, im.pixels, size.width, size.height);
    close_picture(&im);
    return ok;
}

bool choose_picture_path(wchar_t path[32768], Json *o, const char *title, const char *suffix) {
    bool jpg = is(o, "format", "jpg"), webp = is(o, "format", "webp");
    const wchar_t *extension = jpg ? L".jpg" : webp ? L".webp" : L".png";
    const wchar_t *filter = jpg    ? L"JPEG image (*.jpg;*.jpeg)\0*.jpg;*.jpeg\0\0"
                            : webp ? L"WebP image (*.webp)\0*.webp\0\0"
                                   : L"PNG image (*.png)\0*.png\0\0";
    if (title)
        media_filename(path, title, extension);
    else
        export_filename(path, NULL, suffix, extension);
    return select_file(path, true, extension + 1, filter);
}
static void image_edit(HWND h, Json *edits, void *context) {
    Json *o = copy(context);
    merge_fields(o, edits);
    ImageLayout size;
    wchar_t summary[160];
    bool ok = image_layout(o, false, &size);
    if (ok)
        swprintf(summary, COUNT(summary), L"Output size   %d x %d pixels", size.width, size.height);
    else
        wcscpy(summary, L"No visible items on this floor. Choose another floor or layer set.");
    SetDlgItemTextW(h, 13, summary);
    EnableWindow(GetDlgItem(h, IDOK), ok);
    drop(o);
}
bool export_plan_image(void) {
    static char image_format[8] = "png", area[8] = "floor", zoom_choice[8] = "2";
    Json *o = node(OBJECT);
    setstr(o, "format", image_format);
    setstr(o, "area", area);
    setstr(o, "levelId", level_id());
    setstr(o, "layerSetId", text(plan(), "activeLayerSet"));
    setstr(o, "scale", zoom_choice);
    const Setting format = {
        L"Image", "format", L"File format", CHOICE, 0, 0, 0, "png=PNG (lossless)|jpg=JPEG (smaller)|webp=WebP"};
    const Setting floor_fields[] = {
        {L"Image", "levelId", L"Floor", CHOICE, 0, 0, 0, NULL, get(plan(), "levels")},
        {L"Image", "area", L"Area", CHOICE, 0, 0, 0, "floor=Entire floor|view=Current plan view"},
        {L"Image", "layerSetId", L"Layer set", CHOICE, 0, 0, 0, NULL, get(plan(), "layerSets")},
        {L"Image", "scale", L"Resolution", CHOICE, 0, 0, 0, "1=1x|2=2x|4=4x"},
        format};
    Inspector ui = {L"Export Plan Image", o, floor_fields, COUNT(floor_fields), app.main};
    ui.context = o;
    ui.on_edit = image_edit;
    bool ok = true;
    if (inspect_settings(&ui)) {
        snprintf(image_format, sizeof image_format, "%s", text(o, "format"));
        snprintf(area, sizeof area, "%s", text(o, "area"));
        snprintf(zoom_choice, sizeof zoom_choice, "%s", text(o, "scale"));
        wchar_t *path = file_buffer();
        Json *level = find_id(get(plan(), "levels"), text(o, "levelId"));
        if (choose_picture_path(path, o, NULL, text(level, "name"))) {
            HCURSOR old = SetCursor(LoadCursorW(NULL, IDC_WAIT));
            ok = save_view_image(path, o, false);
            SetCursor(old);
        }
        free(path);
    }
    drop(o);
    return ok;
}
