#include "desktop.h"

/* Notes are stored in inches on the section plane, with y pointing up.
   Their origin is the start of the cut, independent of the window size. */
typedef struct {
    int tool;
    bool began, pressed, moving;
    V a, b, down, shift;
    Json *selection;
    V vertices[16384];
    int count;
} SectionEdit;
static SectionEdit edit;
void section_mark_reset(void) {
    edit.count = 0;
}
static double scale_y(void) {
    return fmax(.00001, app.height / (1.04 * fmax(.001, app.distance)));
}
static V on_cut(V p, double z) {
    V axis = v(cos(app.yaw), -sin(app.yaw)), origin = pt(get(app.lens, "section"), "a");
    return v(dot(sub(p, origin), axis), z);
}
void section_vertex(V3 p) {
    if (!app.printing && edit.count < COUNT(edit.vertices) && get(app.lens, "section"))
        edit.vertices[edit.count++] = on_cut(v(p.x, p.z), p.y);
}
V section_local(V pixel) {
    V center = on_cut(app.target, app.eye);
    return add(center, mul(v(pixel.x - app.width * .5, app.height * .5 - pixel.y), 1 / scale_y()));
}
V section_pixel(V q) {
    V delta = mul(sub(q, on_cut(app.target, app.eye)), scale_y());
    return v(app.width * .5 + delta.x, app.height * .5 - delta.y);
}
static Json *notes_for(Json *cam) {
    return get(cam, "notes");
}
static Json *active(void) {
    if (app.view == PLAN_VIEW || !get(app.lens, "section") || app.printing)
        return NULL;
    Json *c = current_camera();
    return get(c, "section") ? c : NULL;
}
// Undo can replace every note, so retain the selection by sorted ID.
static void clear_notes(void) {
    drop(edit.selection);
    edit.selection = NULL;
}
static int note_index(const char *key) {
    int lo = 0, hi = count(edit.selection);
    while (lo < hi) {
        int k = (lo + hi) / 2;
        if (strcmp(str(at(edit.selection, k)), key) < 0)
            lo = k + 1;
        else
            hi = k;
    }
    return lo;
}
static bool marked(Json *o) {
    return count(edit.selection) && *id(o) && SAME(str(at(edit.selection, note_index(id(o)))), id(o));
}
static void toggle_note(Json *o) {
    const char *key = id(o);
    if (!*key)
        return;
    int i = note_index(key), n = count(edit.selection);
    if (i < n && SAME(str(at(edit.selection, i)), key)) {
        remove_at(edit.selection, i);
        if (n == 1)
            clear_notes();
        return;
    }
    if (n >= 4096)
        return;
    if (!edit.selection)
        edit.selection = node(ARRAY);
    Json *entry = push(edit.selection, string_value(key));
    Json **items = edit.selection->child;
    if (i < n)
        memmove(items + i + 1, items + i, (size_t)(n - i) * sizeof *items);
    items[i] = entry;
}
static Json *picked(void) {
    if (!count(edit.selection))
        return NULL;
    Json *notes = notes_for(active());
    EACH (notes, i)
        if (marked(at(notes, i)))
            return at(notes, i);
    return NULL;
}
bool section_selected(void) {
    return picked() != NULL;
}
int section_tool(void) {
    return active() ? edit.tool : 0;
}
void section_reset(void) {
    edit.tool = 0;
    edit.began = edit.pressed = edit.moving = false;
    clear_notes();
    edit.shift = v(0, 0);
    edit.count = 0;
}
bool section_escape(void) {
    if (!edit.tool && !edit.began && !edit.pressed && !edit.moving && !count(edit.selection))
        return false;
    if (edit.began || edit.moving || edit.pressed) {
        edit.began = edit.moving = edit.pressed = false;
        edit.shift = v(0, 0);
    } else {
        edit.tool = 0;
        clear_notes();
    }
    if (app.gl && GetCapture() == app.gl)
        ReleaseCapture();
    update_ui();
    redraw();
    return true;
}
Json *section_note(Json *cam, int tool, V a, V b, const char *label) {
    if (!get(cam, "section") || count(notes_for(cam)) >= 4096 || !isfinite(a.x + a.y + b.x + b.y))
        return NULL;
    if (tool == TEXT_TOOL ? (!label || !*label || strlen(label) > 4096) : dist(a, b) < .25)
        return NULL;
    if (!ensure(cam, "notes", ARRAY))
        return NULL;
    Json *note = create(cam, "notes", NULL);
    setstr(note, "kind", tool == TEXT_TOOL ? "text" : tool == DIMENSION ? "dim" : "line");
    setpt(note, "a", a);
    if (tool == TEXT_TOOL)
        setstr(note, "text", label);
    else
        setpt(note, "b", b);
    return note;
}
Json *section_hit(Json *cam, V q, double tolerance) {
    Json *notes = notes_for(cam), *best = NULL;
    EACH (notes, i) {
        Json *o = at(notes, i);
        V a = pt(o, "a"), b = pt(o, "b");
        double d = dist(q, closest(q, a, b));
        if (is(o, "kind", "text")) {
            const char *s = text(o, "text");
            double width = 1, height = 8;
            while (*s) {
                size_t span = strcspn(s, "\n");
                if (span)
                    width = fmax(width, MultiByteToWideChar(CP_UTF8, 0, s, (int)span, NULL, 0));
                s += span;
                if (!*s)
                    break;
                s++;
                height += 9.6;
            }
            d = hypot(fmax(0, fabs(q.x - a.x) - width * 2.24),
                      fmax(0, fabs(q.y - a.y - height * .5) - height * .5));
        } else if (is(o, "kind", "dim"))
            d = fmin(d, fmax(0, dist(mul(add(a, b), .5), q) - 6));
        if (d <= tolerance) {
            tolerance = d;
            best = o;
        }
    }
    return best;
}
static V nearest_point(Json *cam, V q, bool free_angle) {
    double minimum = 10 / scale_y();
    V best = v(round(q.x), round(q.y));
    Json *notes = notes_for(cam);
    for (int i = -edit.count; i < count(notes); i++) {
        Json *o = at(notes, i);
        for (int k = 0; k < (get(o, "b") ? 2 : 1); k++) {
            V p = i < 0 ? edit.vertices[-1 - i] : pt(o, k ? "b" : "a");
            if (dist(q, p) < minimum) {
                best = p;
                minimum = dist(q, p);
            }
        }
    }
    if (edit.began && !free_angle) {
        double dx = fabs(best.x - edit.a.x), dy = fabs(best.y - edit.a.y);
        if (dy <= dx * .2)
            best.y = edit.a.y;
        else if (dx <= dy * .2)
            best.x = edit.a.x;
    }
    return best;
}
static void highlight(Json *o) {
    clear_notes();
    if (o)
        toggle_note(o);
    select_one(NULL);
    edit.shift = v(0, 0);
}
static void modified(void) {
    changed(true);
    if (!active())
        section_reset();
    update_ui();
    redraw();
}
static bool input_section_text(Json *note) {
    Json *draft = node(OBJECT);
    setstr(draft, "kind", "section-text");
    setstr(draft, "text", text(note, "text"));
    bool ok = edit_note_text(app.main, draft, false);
    if (ok)
        setstr(note, "text", trim_field(draft, "text"));
    drop(draft);
    return ok;
}
static void section_text(Json *cam, Json *original, V pos) {
    Json *draft = original ? copy(original) : node(OBJECT);
    if (input_section_text(draft) && !SAME(text(draft, "text"), text(original, "text"))) {
        Json *note = original;
        if (!original)
            note = section_note(cam, TEXT_TOOL, pos, pos, text(draft, "text"));
        else
            setstr(note, "text", text(draft, "text"));
        if (note) {
            highlight(note);
            modified();
        }
    }
    drop(draft);
}
typedef struct {
    Inspector ui;
    char length[64];
} NoteEditor;
static void section_measure(HWND h, Json *changes, void *context) {
    NoteEditor *editor = context;
    Inspector *ui = &editor->ui;
    Json *draft = inspector_draft(ui->target, changes);
    double n = length(vec(draft));
    ui->validation_error = n < .25 ? L"Move the endpoints at least a quarter inch apart." : NULL;
    plan_length(editor->length, n, plan());
    refresh_inspector_field(h, "_length");
    drop(draft);
}
static void note_properties(Json *o) {
    if (!o)
        return;
    const Setting f[] = {{L"Position", "a.x", L"Start X", DISTANCE, 0, -1e7, 1e7},
                         {L"Position", "a.y", L"Start elevation", DISTANCE, 0, -1e7, 1e7},
                         {L"Position", "b.x", L"End X", DISTANCE, 0, -1e7, 1e7},
                         {L"Position", "b.y", L"End elevation", DISTANCE, 0, -1e7, 1e7}};
    Setting fields[5];
    memcpy(fields, f, sizeof f);
    NoteEditor editor = {0};
    fields[4] = (Setting){L"Position", "_length", L"Length", READ_FIELD, 0, 0, 0, editor.length};
    bool label = is(o, "kind", "text");
    if (label)
        fields[2] = (Setting){L"Position", "_edit", L"Edit text after OK", CHECK_BOX};
    Json *draft = copy(o);
    editor.ui = (Inspector){L"Section Annotation", draft, fields, label ? 3 : 5};
    editor.ui.context = &editor;
    if (!label)
        editor.ui.on_edit = section_measure;
    if (inspect_settings(&editor.ui)) {
        if (label && flag(draft, "_edit") && !input_section_text(draft)) {
            drop(draft);
            return;
        }
        unset(draft, "_edit");
        if (json_stamp(0, draft) != json_stamp(0, o)) {
            merge_fields(o, draft);
            modified();
        }
    }
    drop(draft);
}
bool section_command(int cmd) {
    Json *cam = active();
    if (!cam)
        return false;
    Json *o = picked();
    if (cmd == DELETE_ITEM && o) {
        Json *a = notes_for(cam);
        for (int i = count(a) - 1; i >= 0; i--)
            if (marked(at(a, i)))
                remove_at(a, i);
        clear_notes();
        if (!count(a))
            unset(cam, "notes");
        modified();
        return true;
    }
    if (cmd == SPEC && o) {
        if (count(edit.selection) == 1)
            note_properties(o);
        else
            notice(L"Select one annotation to edit its position.");
        return true;
    }
    if (cmd == SELECT_TOOL) {
        edit.tool = 0;
        edit.began = false;
        return false;
    }
    int tool = cmd == DIMENSION || cmd == DIM_END                             ? DIMENSION
               : cmd == TEXT_TOOL || cmd == NOTE_CALLOUT || cmd == NOTE_LABEL ? TEXT_TOOL
               : cmd == LINE_TOOL || cmd == CAD_POLY                          ? LINE_TOOL
                                                                              : 0;
    if (!tool)
        return false;
    set_tool(SELECT_TOOL);
    edit.tool = tool;
    edit.began = false;
    highlight(NULL);
    update_ui();
    redraw();
    return true;
}
static void finish_note(Json *cam) {
    edit.began = edit.pressed = false;
    if (dist(edit.a, edit.b) < .25)
        return;
    Json *o = section_note(cam, edit.tool, edit.a, edit.b, NULL);
    if (o) {
        highlight(o);
        modified();
    }
}
bool section_pointer(UINT msg, WPARAM keys, V pixel) {
    Json *cam = active();
    if (!cam || app.tool != SELECT_TOOL || app.click_nav || solar_drag(app.mouse_nav))
        return false;
    V q = section_local(pixel);
    if (msg == WM_RBUTTONDOWN && edit.tool)
        return section_escape();
    if (msg == WM_MOUSEMOVE) {
        if (edit.moving) {
            V delta = sub(q, edit.down);
            edit.shift = length(delta) * scale_y() >= 3 ? v(round(delta.x), round(delta.y)) : v(0, 0);
        } else if (edit.began)
            edit.b = nearest_point(cam, q, (keys & MK_SHIFT) != 0);
        else
            return false;
        redraw();
        return true;
    }
    if (msg == WM_LBUTTONUP && (edit.pressed || edit.moving)) {
        bool moving = edit.moving;
        edit.pressed = edit.moving = false;
        if (app.gl && GetCapture() == app.gl)
            ReleaseCapture();
        if (moving) {
            Json *o = picked();
            if (o && length(edit.shift) > .01) {
                setpt(o, "a", add(pt(o, "a"), edit.shift));
                if (get(o, "b"))
                    setpt(o, "b", add(pt(o, "b"), edit.shift));
                edit.shift = v(0, 0);
                modified();
            }
        } else if (edit.tool == TEXT_TOOL) {
            section_text(cam, NULL, nearest_point(cam, q, true));
        } else if (edit.began && dist(edit.down, q) * scale_y() >= 4) {
            edit.b = nearest_point(cam, q, (keys & MK_SHIFT) != 0);
            finish_note(cam);
        }
        return true;
    }
    if (msg != WM_LBUTTONDOWN && msg != WM_LBUTTONDBLCLK)
        return false;
    if (msg == WM_LBUTTONDBLCLK && edit.tool)
        return true;
    edit.down = q;
    if (edit.tool == TEXT_TOOL) {
        edit.pressed = true;
        if (app.gl)
            SetCapture(app.gl);
        return true;
    }
    if (edit.tool) {
        edit.b = nearest_point(cam, q, (keys & MK_SHIFT) != 0);
        if (edit.began)
            finish_note(cam);
        else {
            edit.a = edit.b;
            edit.began = edit.pressed = true;
            if (app.gl)
                SetCapture(app.gl);
        }
        return true;
    }
    Json *hit = section_hit(cam, q, 6 / scale_y());
    if (hit && (keys & (MK_SHIFT | MK_CONTROL))) {
        toggle_note(hit);
        select_one(NULL);
        update_ui();
        redraw();
        return true;
    }
    if (hit || count(edit.selection)) {
        highlight(hit);
        update_ui();
        redraw();
    }
    if (!hit)
        return false;
    if (msg == WM_LBUTTONDBLCLK) {
        if (is(hit, "kind", "text"))
            section_text(cam, hit, pt(hit, "a"));
        else
            note_properties(hit);
    } else {
        edit.moving = true;
        if (app.gl)
            SetCapture(app.gl);
    }
    return true;
}

static int coord(double n) {
    return (int)clamp(round(n), -8000000, 8000000);
}
static void stroke(HDC dc, V a, V b) {
    MoveToEx(dc, coord(a.x), coord(a.y), NULL);
    LineTo(dc, coord(b.x), coord(b.y));
}
static void print_text(HDC dc, V q, const char *s, double height, double angle, COLORREF ink) {
    wchar_t buf[4097];
    wide(buf, COUNT(buf), s);
    if (!*buf)
        return;
    if (angle > PI / 2)
        angle -= PI;
    if (angle < -PI / 2)
        angle += PI;
    int rotation = coord(-angle * 1800 / PI), size = coord(clamp(height, 6, 1024));
    HFONT font =
        CreateFontW(-size, 0, rotation, rotation, FW_NORMAL, FALSE, FALSE, FALSE, DEFAULT_CHARSET,
                    OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY, DEFAULT_PITCH, L"Segoe UI");
    HGDIOBJ old = SelectObject(dc, font);
    SetTextColor(dc, ink);
    SetTextAlign(dc, TA_CENTER | TA_BASELINE);
    wchar_t *end = buf + wcslen(buf);
    for (;;) {
        wchar_t *line = end;
        while (line > buf && line[-1] != L'\n')
            line--;
        int n = (int)(end - line);
        if (n && line[n - 1] == L'\r')
            n--;
        if (n)
            TextOutW(dc, coord(q.x), coord(q.y), line, n);
        if (line == buf)
            break;
        end = line - 1;
        q.y -= height * 1.2;
    }
    SelectObject(dc, old);
    DeleteObject(font);
}
static void draw_mark(HDC dc, int tool, V a, V b, const char *s, COLORREF ink) {
    V start = section_pixel(a), end = section_pixel(b);
    // The overlay uses zero pixels for transparency.
    if (!ink)
        ink = RGB(1, 1, 1);
    double scale = scale_y();
    if (tool == TEXT_TOOL) {
        print_text(dc, start, s, 8 * scale, 0, ink);
        return;
    }
    HPEN pen = CreatePen(PS_SOLID, coord(clamp(.65 * scale, 1, 10)), ink);
    HGDIOBJ old = SelectObject(dc, pen);
    stroke(dc, start, end);
    if (tool == DIMENSION) {
        V d = unit(sub(end, start)), tick = mul(rotate(d, -PI / 4), fmax(3, scale * 4));
        stroke(dc, sub(start, tick), add(start, tick));
        stroke(dc, sub(end, tick), add(end, tick));
        char text0[64];
        plan_length(text0, dist(a, b), plan());
        V mid = mul(add(start, end), .5);
        V at0 = add(mid, mul(perp(d), (d.x >= 0 ? -1 : 1) * fmax(3, scale * 1.5)));
        print_text(dc, at0, text0, 6 * scale, atan2(d.y, d.x), ink);
    }
    SelectObject(dc, old);
    DeleteObject(pen);
}
void section_overlay(void) {
    if (!get(app.lens, "section") || app.width < 1 || app.height < 1)
        return;
    Json *cam = current_camera();
    if (!cam)
        cam = app.lens;
    Json *notes = notes_for(cam);
    bool preview = !app.printing && edit.began;
    if ((!count(notes) && !preview) ||
        (size_t)app.width * app.height > (app.image_output ? 8192u * 8192u : 16777216u))
        return;
    HDC dc = CreateCompatibleDC(NULL);
    if (!dc)
        return;
    BITMAPINFO bi = {0};
    bi.bmiHeader.biSize = sizeof(BITMAPINFOHEADER);
    bi.bmiHeader.biWidth = app.width;
    bi.bmiHeader.biHeight = app.height;
    bi.bmiHeader.biBitCount = 32;
    bi.bmiHeader.biPlanes = 1;
    uint32_t *pixels = NULL;
    HBITMAP bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, (void **)&pixels, NULL, 0);
    if (bmp) {
        HGDIOBJ old = SelectObject(dc, bmp);
        int total = app.width * app.height;
        memset(pixels, 0, (size_t)total * 4);
        SetBkMode(dc, TRANSPARENT);
        PlanPalette palette = drawing_colors(app.printing ? NULL : app.prefs);
        COLORREF ink = palette.dark ? RGB(242, 242, 242) : RGB(17, 17, 17);
        EACH (notes, i) {
            Json *o = at(notes, i);
            bool selected0 = !app.printing && marked(o);
            V shift = selected0 ? edit.shift : v(0, 0);
            draw_mark(dc,
                      is(o, "kind", "text")  ? TEXT_TOOL
                      : is(o, "kind", "dim") ? DIMENSION
                                             : LINE_TOOL,
                      add(pt(o, "a"), shift), add(pt(o, "b"), shift), text(o, "text"),
                      selected0 ? palette.line : ink);
        }
        if (preview)
            draw_mark(dc, edit.tool, edit.a, edit.b, "", palette.line);
        overlay_pixels(pixels, app.width, app.height, 0, 0);
        SelectObject(dc, old);
        DeleteObject(bmp);
    }
    DeleteDC(dc);
}
