#include "exchange.h"
#include <wctype.h>

App app;
static const wchar_t filter[] = L"Open Architect Plan (*.house)\0*.house\0JSON (*.json)\0*.json\0";
static const wchar_t *const views[] = {L"Floor Plan", L"3D Overview",     L"Walkthrough",
                                       L"Framing",    L"Front Elevation", L"Side Elevation",
                                       L"Isometric",  L"Floor Overview"};
static const wchar_t *const tool_names[] = {L"Select Objects",
                                            L"Straight Exterior Wall",
                                            L"Straight Interior Wall",
                                            L"Room Divider",
                                            L"Half Wall",
                                            L"Foundation Wall",
                                            L"Rectangular Room",
                                            L"Hinged Door",
                                            L"Window",
                                            L"Cased Opening",
                                            L"Stairs",
                                            L"Beam",
                                            L"Draw Line",
                                            L"Rectangle",
                                            L"Circle",
                                            L"Draw Arc",
                                            L"Text",
                                            L"Manual Dimension",
                                            L"Arrow",
                                            L"Place Library Object",
                                            L"Material Painter",
                                            L"Patio",
                                            L"Driveway",
                                            L"Sidewalk",
                                            L"Deck",
                                            L"Cold Water",
                                            L"Hot Water",
                                            L"Drain",
                                            L"Supply Duct",
                                            L"Connect Electrical",
                                            L"Break Wall",
                                            L"Terrain Perimeter",
                                            L"Elevation Point",
                                            L"Elevation Line",
                                            L"Hill",
                                            L"Valley",
                                            L"Walkthrough Path"};
typedef struct {
    int cmd;
    const wchar_t *name;
} Button;
static const Button render_buttons[] = {{SHADED, L"Standard"},
                                        {LINE_MODE, L"Vector"},
                                        {R_PBR, L"Physically Based"},
                                        {CLAY, L"Clay"},
                                        {R_GLASS, L"Glass"},
                                        {R_TECH, L"Technical"},
                                        {R_WATER, L"Watercolor"},
                                        {R_HAND, L"Hand Drawn"},
                                        {R_DUO, L"Duotone"},
                                        {0},
                                        {SUN_ON, L"Sun"},
                                        {R_AO, L"Occlusion"},
                                        {R_BLOOM, L"Bloom"},
                                        {R_OPTIONS, L"Options"},
                                        {SUN_DATE, L"Sun Time"},
                                        {SUN_STUDY, L"Sun Study"},
                                        {R_EXPORT, L"Picture"}};
static const Button camera_buttons[] = {{CAM_EDIT, L"Edit"},
                                        {CAM_SAVE, L"Save"},
                                        {CAM_RESET, L"Reset"},
                                        {FIT, L"Fit"},
                                        {CAM_ISO_PREV, L"Previous Corner"},
                                        {CAM_ISO_NEXT, L"Next Corner"},
                                        {CAM_LOWER, L"Lower Floors"},
                                        {0},
                                        {NAV_ORBIT, L"Orbit"},
                                        {NAV_PAN, L"Pan"},
                                        {NAV_DOLLY, L"Dolly"},
                                        {NAV_TILT, L"Tilt"},
                                        {NAV_CENTER, L"Center"},
                                        {NAV_FOCUS, L"Focus"},
                                        {0},
                                        {NAV_HIDE, L"Hide Walls"},
                                        {NAV_SPIN, L"Spin"}};
void notice(const wchar_t *message) {
    if (spec_result(false))
        return;
    native_prompt(app.main, message, L"Open Architect", MB_OK | MB_ICONINFORMATION);
}
static HWND child(const wchar_t *cls, DWORD style, int cmd) {
    HWND h = CreateWindowExW(0, cls, L"", WS_CHILD | WS_VISIBLE | style, 0, 0, 0, 0, app.main,
                             (HMENU)(INT_PTR)cmd, app.instance, NULL);
    SendMessageW(h, WM_SETFONT, (WPARAM)app.font, FALSE);
    return h;
}
static void *resource(int key, size_t *len) {
    HRSRC r = FindResourceW(NULL, MAKEINTRESOURCEW(key), RT_RCDATA);
    if (!r)
        return NULL;
    *len = SizeofResource(NULL, r);
    HGLOBAL data = LoadResource(NULL, r);
    return data ? LockResource(data) : NULL;
}
static HWND toolbar(int cmd, const Button *buttons, int n) {
    HWND h = child(TOOLBARCLASSNAMEW,
                   CCS_NODIVIDER | CCS_NORESIZE | CCS_NOPARENTALIGN | TBSTYLE_TOOLTIPS | TBSTYLE_FLAT, cmd);
    SendMessageW(h, TB_BUTTONSTRUCTSIZE, sizeof(TBBUTTON), 0);
    SendMessageW(h, TB_SETBUTTONSIZE, 0, MAKELPARAM(ui_px(30), ui_px(30)));
    for (int i = 0; i < n; i++) {
        const Button *entry = &buttons[i];
        TBBUTTON b = {0};
        if (!entry->cmd) {
            b.fsStyle = BTNS_SEP;
            b.iBitmap = ui_px(7);
        } else {
            b.idCommand = entry->cmd;
            b.fsState = TBSTATE_ENABLED;
            b.iBitmap = I_IMAGENONE;
            b.fsStyle = BTNS_AUTOSIZE | BTNS_SHOWTEXT;
            b.iString = (INT_PTR)entry->name;
        }
        SendMessageW(h, TB_ADDBUTTONSW, 1, (LPARAM)&b);
    }
    SendMessageW(h, TB_SETMAXTEXTROWS, (buttons == camera_buttons || buttons == render_buttons) ? 1 : 0, 0);
    return h;
}
void arrange_windows(void) {
    if (!app.status)
        return;
    RECT r;
    GetClientRect(app.main, &r);
    int w = r.right, h = r.bottom;
    bool status0 = option(app.prefs, "showStatusBar", true);
    const int tab_height = ui_px(27), bar_height = ui_px(32), status_height = ui_px(24);
    int y = tools_arrange(w), bottom = status0 ? status_height : 0;
    bottom += edit_arrange(w, h - bottom);
    RECT work = dock_arrange((RECT){0, y, w, h - bottom});
    int x = work.left, span = (int)fmax(1, work.right - x);
    int camera_height =
        (app.tiled || app.view != PLAN_VIEW) && option(app.prefs, "cameraBar", true) ? bar_height : 0;
    int render_height =
        (app.tiled || app.view != PLAN_VIEW) && flag(app.prefs, "renderingBar") ? bar_height : 0;
    ShowWindow(app.status, status0 ? SW_SHOW : SW_HIDE);
    view_tabs_arrange(x, y, span);
    bool iso = is(app.lens, "view", "isometric");
    SendMessageW(app.camera_bar, TB_HIDEBUTTON, CAM_ISO_PREV, !iso);
    SendMessageW(app.camera_bar, TB_HIDEBUTTON, CAM_ISO_NEXT, !iso);
    SendMessageW(app.camera_bar, TB_HIDEBUTTON, CAM_LOWER, !is(app.lens, "view", "floor-overview"));
    SIZE camera_size = {0};
    SendMessageW(app.camera_bar, TB_GETMAXSIZE, 0, (LPARAM)&camera_size);
    int label_w = (int)clamp(span - camera_size.cx - ui_px(8), 0, ui_px(240));
    MoveWindow(app.camera_title, x + ui_px(6), y + tab_height, (int)fmax(1, label_w - ui_px(8)), bar_height,
               TRUE);
    MoveWindow(app.camera_bar, x + label_w, y + tab_height, span - label_w, bar_height, TRUE);
    ShowWindow(app.camera_title, camera_height && label_w > ui_px(10) ? SW_SHOW : SW_HIDE);
    ShowWindow(app.camera_bar, camera_height ? SW_SHOW : SW_HIDE);
    MoveWindow(app.render_bar, x, y + tab_height + camera_height, span, bar_height, TRUE);
    ShowWindow(app.render_bar, render_height ? SW_SHOW : SW_HIDE);
    RECT viewport = {x, y + tab_height + camera_height + render_height, x + span, h - bottom};
    viewport.bottom -= solar_arrange(viewport);
    view_arrange(viewport);
    MoveWindow(app.status, 0, h - status_height, w, status_height, TRUE);
    status();
}
static const struct {
    const char *key;
    const wchar_t *label;
    int width;
    bool show;
} status_fields[] = {
    {"floor", L"Floor Level / Layout Page", 102, true}, {"layer", L"Object Layer", 205, true},
    {"group", L"Object Drawing Group", 85, false},      {"coords", L"Coordinates", 247, true},
    {"size", L"View Window Size", 112, false},          {"render", L"Render Status", 157, true}};
static bool status_shown(int i) {
    return option(get(app.prefs, "statusFields"), status_fields[i].key, status_fields[i].show);
}
static LRESULT CALLBACK status_proc(HWND h, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR id0, DWORD_PTR data) {
    (void)data;
    if (msg == WM_NCDESTROY)
        RemoveWindowSubclass(h, status_proc, id0);
    if (msg == WM_CONTEXTMENU) {
        POINT pt = {GET_X_LPARAM(lp), GET_Y_LPARAM(lp)};
        if (pt.x == -1 && pt.y == -1) {
            pt = (POINT){5, 0};
            ClientToScreen(h, &pt);
        }
        HMENU m = CreatePopupMenu();
        if (!m)
            return 0;
        for (int i = 0; i < COUNT(status_fields); i++)
            AppendMenuW(m, MF_STRING | (status_shown(i) ? MF_CHECKED : 0), i + 1, status_fields[i].label);
        int i = native_popup(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, pt.x, pt.y, app.main) - 1;
        DestroyMenu(m);
        if (i >= 0 && i < COUNT(status_fields)) {
            setbool(ensure(app.prefs, "statusFields", OBJECT), status_fields[i].key, !status_shown(i));
            SetTimer(app.main, 8, 300, NULL);
        }
        status();
        return 0;
    }
    return DefSubclassProc(h, msg, wp, lp);
}
static wchar_t selection_layer[192];
static void status_selection(void) {
    const char *layer = NULL;
    selection_layer[0] = 0;
    for (int i = 0; i < selection_count(); i++) {
        Json *o = selected_at(i);
        const char *key = object_layer(plan(), o, default_layer(o));
        if (!*key)
            continue;
        if (layer && !SAME(key, layer)) {
            wcscpy(selection_layer, L"Layer: Multiple Values");
            return;
        }
        layer = key;
    }
    if (layer) {
        wcscpy(selection_layer, L"Layer: ");
        wide(selection_layer + 7, COUNT(selection_layer) - 7, layer_display_name(layer));
    }
}
static void status_parts(const wchar_t *hint, const wchar_t *floor_name, const wchar_t *x, const wchar_t *y) {
    HWND editor = workspace_active();
    bool sheet = editor && editor == workspace_find(SHEETS);
    bool drawing = !editor && app.view == PLAN_VIEW;
    HWND view = editor ? editor : drawing ? app.canvas : app.gl;
    wchar_t floor0[80], location[160] = {0}, size[64] = {0}, render[80] = {0};
    if (sheet) {
        int page = ListBox_GetCurSel(GetDlgItem(editor, 10));
        if (page < 0)
            wcscpy(floor0, L"Page");
        else
            swprintf(floor0, COUNT(floor0), L"Page %d", page);
    } else {
        Json *levels = get(plan(), "levels");
        int first = 0;
        while (first < count(levels) && !is(at(levels, first), "kind", "floor"))
            first++;
        swprintf(floor0, COUNT(floor0), L"Floor %d", app.level - (first < count(levels) ? first : 0) + 1);
    }
    if (drawing)
        swprintf(location, COUNT(location), L"X  %ls    Y  %ls", x, y);
    RECT pane;
    if (view && GetClientRect(view, &pane) && pane.right > 0)
        swprintf(size, COUNT(size), L"%ld \xd7 %ld", pane.right, pane.bottom);
    if (!drawing && !editor) {
        int samples = trace_progress();
        if (samples)
            swprintf(render, COUNT(render), L"%d rendering sample%ls", samples, samples == 1 ? L"" : L"s");
        else
            wcscpy(render, walker_view() ? L"Walkthrough" : L"Finished Rendering");
    }
    const wchar_t *fields[] = {
        floor0, app.sel ? selection_layer : L"", app.sel ? L"Group: 0" : L"", location, size, render};
    _Static_assert(COUNT(fields) == COUNT(status_fields), "Status field mismatch");
    int indexes[COUNT(fields) + 1] = {0}, positions[COUNT(fields) + 1], n = 1, total = 0;
    RECT bounds = {0};
    GetClientRect(app.status, &bounds);
    for (int i = 0; i < COUNT(fields); i++)
        if (status_shown(i) && *fields[i]) {
            indexes[n++] = i;
            total += status_fields[i].width;
        }
    // Reserve space for the active tool hint even in a narrow window.
    int width = (int)fmin(ui_px(total), fmax(0, bounds.right - ui_px(160)));
    positions[0] = bounds.right - width;
    int offset = 0;
    for (int i = 1; i < n; i++) {
        offset += status_fields[indexes[i]].width;
        positions[i] = positions[0] + MulDiv(width, offset, total);
    }
    positions[n - 1] = -1;
    int old[COUNT(positions)] = {0};
    if (SendMessageW(app.status, SB_GETPARTS, COUNT(old), (LPARAM)old) != n ||
        memcmp(old, positions, n * sizeof old[0]))
        SendMessageW(app.status, SB_SETPARTS, n, (LPARAM)positions);
    for (int i = 0; i < n; i++) {
        const wchar_t *label = i ? fields[indexes[i]] : hint;
        const wchar_t *tip = i ? (!indexes[i] && !sheet ? floor_name : status_fields[indexes[i]].label) : hint;
        wchar_t previous[1100] = {0};
        LRESULT length0 = SendMessageW(app.status, SB_GETTEXTLENGTHW, i, 0);
        if (LOWORD(length0) >= COUNT(previous) || HIWORD(length0) & SBT_OWNERDRAW)
            previous[0] = 0;
        else
            SendMessageW(app.status, SB_GETTEXTW, i, (LPARAM)previous);
        if (wcscmp(previous, label))
            SendMessageW(app.status, SB_SETTEXTW, i, (LPARAM)label);
        SendMessageW(app.status, SB_SETTIPTEXTW, i, (LPARAM)tip);
    }
}

void status(void) {
    if (!app.status || !plan() || app.tool < SELECT_TOOL || app.tool >= END_TOOLS)
        return;
    wchar_t out[1024], x[64], y[64], name[128], typed[96];
    char tmp[64];
    plan_length(tmp, app.mouse.x, plan());
    wide(x, 64, tmp);
    plan_length(tmp, app.mouse.y, plan());
    wide(y, 64, tmp);
    wide(name, 128, text(floor_data(), "name"));
    wide(typed, 96, app.typed);
    const wchar_t *hint =
        walker_locked() ? L"W A S D or arrows to walk, Shift to run, Esc to release the mouse"
        : walker_view() ? L"W A S D or arrows to walk, Shift to run. Click to capture the mouse or drag to look"
        : app.view != PLAN_VIEW ? L"Drag to orbit, middle-drag to pan, wheel to zoom"
        : app.tool == WALK_PATH ? L"Click path points. Enter to finish, Backspace to undo, Esc to cancel"
                                : tool_names[app.tool - SELECT_TOOL];
    wchar_t variant_name[256];
    if (app.tool == BEAM && app.view == PLAN_VIEW)
        hint = app.chain ? L"Click the other end or type a length and press Enter. Esc cancels"
                         : L"Drag a beam or click both ends. Change its size in Properties";
    if (app.variant) {
        wide(variant_name, COUNT(variant_name), action_name(app.variant));
        hint = variant_name;
        if (app.variant >= CURVE_EXT && app.variant <= CURVE_PONY)
            hint = app.bending ? L"Click a point on the curved wall"
                               : L"Drag from the start to the end, then click to bend the wall";
        else if (app.variant == EL_AUTO_OUTLET)
            hint = layer_locked("electrical")
                       ? L"Unlock the Electrical layer to place outlets"
                       : L"Click a room to place outlets along its walls and lights above sinks. Esc ends";
        else if (app.tool == PLACE && get(app.item, "electrical") && layer_locked(text(app.item, "layer")))
            hint = L"Unlock the device layer before placing electrical items";
        else if (corner_tool())
            hint = layer_locked("corner-trim")
                       ? L"Unlock the Corner Trim layer to place trim"
                       : L"Click where two wall faces meet. Choose the inside or outside corner. Esc ends";
        else if (app.variant == MOLD_REPLACE)
            hint = app.view == PLAN_VIEW ? L"Click a room or molding path to replace matching profiles. "
                                           L"Shift-click to choose one. Esc ends"
                                         : L"Click a molding to replace its profile. Esc ends";
        else if (app.variant == FRAME_REF)
            hint = L"Click to set the framing reference point";
        else if (app.variant == CAM_PLACE)
            hint = L"Drag from the camera to the focal point. Shift allows any angle";
        else if (app.variant == CAM_SECTION)
            hint = L"Drag along the cut line. Shift allows any angle";
        else if (app.variant == CAM_BACK_CLIP)
            hint = L"Drag from the cut to the back limit of the view";
        else if (app.variant == CAM_WALL)
            hint = L"Click inside a room near a wall, or drag toward the wall to show";
        else if (frame_tool())
            hint = app.chain || app.drag == 1
                       ? L"Click the end or type a length and press Enter. Ctrl allows any angle. Esc cancels"
                       : L"Click both ends or drag to draw a framing member or line";
        else if (app.variant == GABLE_LINE)
            hint = plane_pending() ? L"Click the end of the gable line. Ctrl allows any angle. Esc cancels"
                                   : L"Click both ends or drag a line outside an exterior wall";
        else if (app.variant == ROOF_PLANE || app.variant == CEILING_PLANE)
            hint = get(app.tool_options, "a") ? L"Click on the uphill side to set the depth of the plane"
                   : get(app.tool_options, "firstPt")
                       ? L"Click the end of the baseline"
                       : L"Click or drag the baseline, then click on the uphill side";
        else if (app.variant == ROOF_JOIN_TOOL || app.variant == JOIN_ROOFS)
            hint = flag(app.tool_options, "selected")
                       ? L"Click inside the other roof plane near the edge to join. Esc cancels"
                   : get(app.tool_options, "first") ? L"Click the edge of the second plane to join"
                                                    : L"Click an edge on the first roof plane";
        else if (run_drawing())
            hint = app.sketch
                       ? L"Click or type a length. Shift for 45 degrees, Ctrl for any angle. Esc finishes"
                       : L"Click or drag to start a run. Click a matching end to continue it";
        else if (site_sketch())
            hint = !app.sketch ? L"Click points or drag a section. Hold Ctrl for any angle"
                   : site_closes()
                       ? L"Click or type a length. Click the first point to close. Enter or Esc finishes"
                       : L"Click or type a length. Backspace removes a point. Enter or Esc finishes";
        else if (site_shape_tool(app.variant))
            hint = L"Click for a default size or drag between opposite corners";
        else if (app.sketch)
            hint = app.sketch_closed
                       ? L"Click corners or drag a rectangle. Enter to close, Backspace to undo, Esc to cancel"
                       : L"Click points. Enter to finish, Backspace to undo, Esc to cancel";
        else if (app.variant == WALL_REGION)
            hint = L"Click a wall face to cover it or drag along the wall to add a band";
    }
    if (app.view == PLAN_VIEW && cad_hint())
        hint = cad_hint();
    if (app.view == PLAN_VIEW && app.tool == STAIR)
        hint = app.stair_kind == 7 ? L"Click for a square landing or drag opposite corners. R rotates"
               : app.variant == STAIR_KIND
                   ? L"Click near a landing to climb to it. R rotates, Ctrl skips alignment"
               : app.stair_kind == 0 || app.stair_kind == 6
                   ? L"Click or drag a run. R rotates, Alt draws down, Ctrl skips alignment"
                   : L"Click to place or drag to orient. R rotates, Ctrl skips alignment";
    if (app.view == PLAN_VIEW && dim_tool(app.variant)) {
        const wchar_t *detail = dim_hint();
        if (detail)
            hint = detail;
    }
    if (app.view == PLAN_VIEW && app.tool == SELECT_TOOL && selection_count() == 1 && get(app.sel, "a") &&
        SAME(entity_group(plan(), app.sel), "dimensions") && !is(app.sel, "kind", "angular"))
        hint = app.dim_extensions ? L"Drag the ends of extension lines. Double-click the dimension for exact "
                                    L"lengths. Edit Extensions exits this mode"
                                  : L"Drag a circle to rotate a label, a diamond at either end to extend, or "
                                    L"the + to add a point";
    if (app.variant == WALK_KEY_ADD)
        hint = L"Click the path to add a key frame. Ctrl+E edits the selected frame";
    if (app.variant == WALK_KEY_DELETE)
        hint = L"Click a key frame on the selected path to remove it";
    if (walk_playing())
        hint = L"Playing walkthrough. Press Esc to stop";
    if (app.variant == CAM_WALL)
        hint = L"Click in a room near a wall or drag toward it";
    if (app.variant == CAM_PLACE)
        hint = L"Drag from the camera to its target";
    if (app.variant == SUN_ANGLE)
        hint = L"Click to place a Sun Angle arrow";
    if (app.variant == CAM_SECTION)
        hint = L"Drag along the cut line";
    if (app.variant == CAM_BACK_CLIP)
        hint = L"Drag from the cut line to the back of the section";
    if (app.view != PLAN_VIEW) {
        if (app.mouse_nav == R_ROTATE)
            hint = L"Drag left or right to rotate the backdrop. Esc returns to the camera.";
        else if (solar_drag(app.mouse_nav))
            hint = app.mouse_nav == MOON_MOVE
                       ? L"Drag or Ctrl+click to place the moon. Esc returns to the camera."
                       : L"Drag or Ctrl+click to place the sun. Esc returns to the camera.";
        else if (app.click_nav == NAV_CENTER)
            hint = L"Click a surface to center the camera";
        else if (app.click_nav == NAV_FOCUS)
            hint = L"Click an object to fill the view";
        else if (app.spin)
            hint = L"Press Esc to stop spinning";
        else if (app.mouse_nav == NAV_PAN)
            hint = L"Drag to pan, wheel to zoom";
        else if (app.mouse_nav == NAV_DOLLY)
            hint = L"Drag to move and turn, right-drag to tilt";
        else if (app.mouse_nav == NAV_TILT)
            hint = L"Drag to look, right-drag to orbit";
    }
    if (section_tool())
        hint = section_tool() == TEXT_TOOL
                   ? L"Click to add text to the section. Esc to finish"
                   : L"Drag or click two points in the section. Shift for any angle. Esc to finish";
    if (app.copy_mode)
        hint = app.copy_mode == MULTIPLE_COPY ? L"Drag to place each copy. Esc finishes"
                                              : L"Drag the selection to place a copy. Esc cancels";
    if (app.edit_mode)
        hint = edit_hint();
    wchar_t wall_hint[256];
    if (app.variant == DRAW_RAILING && app.view == PLAN_VIEW)
        hint = L"Click to start a railing. Click each corner or type a length. Esc finishes";
    if (app.view == PLAN_VIEW && app.tool >= EXTERIOR && app.tool <= FOUNDATION &&
        (app.drag == 1 || app.chain) && app.variant != WALL_REGION) {
        V a = app.start, b = app.end;
        if (dist(a, b) > .001) {
            char len[64];
            plan_length(len, dist(a, b), plan());
            wchar_t wide_length[64];
            wide(wide_length, COUNT(wide_length), len);
            swprintf(wall_hint, COUNT(wall_hint), L"Length %ls, Angle %.2f°   Tab for coordinates", wide_length,
                     screen_angle(a, b));
            hint = wall_hint;
        } else if (app.chain)
            hint = L"Click the next corner or enter a length. Double-click or Esc finishes";
    }
    wchar_t selection[256] = {0};
    if (app.tool == STAIR && app.stair_kind)
        swprintf(selection, COUNT(selection), L"(%hs)", stair_types[app.stair_kind]);
    else if (selection_count() > 1)
        swprintf(selection, COUNT(selection), L"%d selected", selection_count());
    else if (app.tool == PAINT_TOOL) {
        Json *m = paint_current(), *state = get(app.prefs, "materials");
        const char *scope = text(state, app.variant == PAINT_EDIT ? "adjustScope" : "scope");
        wchar_t label[190];
        wide(label, COUNT(label), m ? text(m, "name") : "Default finish");
        swprintf(selection, COUNT(selection), L"%ls (%hs)", label,
                 *scope                      ? scope
                 : app.variant == PAINT_EDIT ? "plan"
                                             : "component");
        hint = app.variant == PAINT_PICK   ? L"Click a surface to sample its material"
               : app.variant == PAINT_EDIT ? L"Click to edit a material"
                                           : L"Click to paint. Alt+click to sample";
        if (*paint_readout_text()) {
            wide(variant_name, COUNT(variant_name), paint_readout_text());
            hint = variant_name;
        }
    } else if (app.tool == PLACE)
        wide(selection, 256, text(app.item, "name"));
    else if (app.style)
        wide(selection, 256, text(app.style, "label"));
    else if (app.faces.limited)
        wcscpy(selection, L"Room detection limit reached");
    HWND workspace = workspace_active();
    if (workspace) {
        hint = workspace == workspace_find(SHEETS)
                   ? L"Send views to the layout. Page Up and Page Down change pages."
                   : L"Edit unit costs, markup and notes in the table. Use Export to save a spreadsheet.";
        swprintf(out, COUNT(out), L" %ls", hint);
    } else if (app.view == PLAN_VIEW)
        swprintf(out, COUNT(out), L" %ls  %ls  %ls    %d room%ls", hint, selection, typed, app.faces.n,
                 app.faces.n == 1 ? L"" : L"s");
    else
        swprintf(out, COUNT(out), L" %ls  %ls", hint, selection);
    status_parts(out, name, x, y);
}
static void plan_command_checks(HMENU menu) {
    Json *p = plan(), *t = get(p, "terrain"), *f = get(p, "foundation");
    bool terrain = t && !item_locked(t), clear = terrain && !flag(t, "cleared");
    bool drawing = !workspace_active(), flat = drawing && app.view == PLAN_VIEW;
    bool rooms = drawing && can_trim_rooms(), trim = !layer_locked("corner-trim");
    bool flip = false;
    for (int i = 0; i < selection_count(); i++) {
        Json *o = selected_at(i);
        if (has_wall_layers(p, o) && !item_locked(o)) {
            flip = true;
            break;
        }
    }
    bool can_delete = can_delete_level(p, floor_data()) && (!is(f, "levelId", level_id()) || !item_locked(f));
    const struct {
        int cmd;
        bool available;
    } items[] = {{REMOVE_LEVEL, can_delete},
                 {SWAP_UP, can_exchange_levels(p, app.level, app.level + 1)},
                 {SWAP_DOWN, can_exchange_levels(p, app.level, app.level - 1)},
                 {REVERSE_WALL, drawing && flip},
                 {DELETE_OBJECTS, flat},
                 {CAD_INPUT_LINE, flat},
                 {CAD_WALLS, cad_walls_available()},
                 {ZOOM_SELECTION, flat && app.sel},
                 {ZOOM_BACK, app.zoom_count > 0},
                 {SPEC, drawing && (app.sel || section_selected())},
                 {EL_AUTO_LIGHT, !layer_locked("electrical")},
                 {EL_FLOOR_OUTLETS, !layer_locked("electrical")},
                 {EL_AUTO_OUTLET, !layer_locked("electrical")},
                 {TRIM_BOARDS, trim},
                 {TRIM_QUOINS, trim},
                 {TRIM_BOARD, trim},
                 {TRIM_QUOIN, trim},
                 {MOLD_ROOMS, rooms},
                 {MOLD_RESET, rooms},
                 {DIM_DELETE_AUTO, can_remove_dimensions(true)},
                 {DIM_DELETE_SHOWN, can_remove_dimensions(false)},
                 {SITE_SETUP, terrain},
                 {SITE_CONTOURS, terrain},
                 {SITE_CLEAR, clear},
                 {SITE_DELETE, clear},
                 {MEP_REMOVE, can_remove_runs()}};
    for (int i = 0; i < COUNT(items); i++)
        EnableMenuItem(menu, (UINT)items[i].cmd, MF_BYCOMMAND | (items[i].available ? MF_ENABLED : MF_GRAYED));
    cost_checks(menu);
    layout_checks(menu);
}
void update_ui(void) {
    if (visiting_specs())
        return;
    status_selection();
    bool before = app.sync;
    app.sync = true;
    wchar_t title[1024];
    view_sync();
    view_title(title);
    SetWindowTextW(app.main, title);
    Json *levels = get(plan(), "levels");
    int commands[] = {UNDO, REDO, CUT, COPY_ITEM, DELETE_ITEM, PASTE, UP_FLOOR, DOWN_FLOOR, ROTATE_ITEM};
    bool enabled[] = {app.doc.current > 0,
                      app.doc.current < app.doc.last,
                      can_copy_items(CUT),
                      can_copy_items(COPY_ITEM),
                      app.sel != NULL || section_selected(),
                      app.clipboard != NULL,
                      app.level + 1 < count(levels),
                      app.level > 0,
                      can_rotate_items()};
    HMENU m = GetMenu(app.main);

    plan_command_checks(m);
    EnableMenuItem(m, VIEW_CLOSE, MF_BYCOMMAND | (view_active() ? MF_ENABLED : MF_GRAYED));
    EnableMenuItem(m, VIEW_CLOSE_ALL, MF_BYCOMMAND | (view_count() > 1 ? MF_ENABLED : MF_GRAYED));
    EnableMenuItem(m, VIEW_CLOSE_3D, MF_BYCOMMAND | (view_has_3d() ? MF_ENABLED : MF_GRAYED));
    if (workspace_active()) {
        bool layout = workspace_active() == workspace_find(SHEETS);
        enabled[2] = enabled[3] = enabled[5] = layout;
        enabled[4] = true;
        enabled[8] = false;
    }
    EnableMenuItem(m, COPY_IN_PLACE,
                   MF_BYCOMMAND |
                       (!workspace_active() && can_copy_items(COPY_IN_PLACE) ? MF_ENABLED : MF_GRAYED));
    EnableMenuItem(m, DUPLICATE_ITEM, MF_BYCOMMAND | (enabled[3] ? MF_ENABLED : MF_GRAYED));
    EnableMenuItem(m, PASTE_HOLD, MF_BYCOMMAND | (enabled[5] ? MF_ENABLED : MF_GRAYED));
    for (int i = 0; i < COUNT(commands); i++) {
        EnableMenuItem(m, (UINT)commands[i], MF_BYCOMMAND | (enabled[i] ? MF_ENABLED : MF_GRAYED));
    }
    const struct {
        int cmd;
        bool checked;
    } checks[] = {{TOGGLE_TOOLBARS, option(app.prefs, "showToolbars", true)},
                  {TOGGLE_STATUS, option(app.prefs, "showStatusBar", true)},
                  {SHOW_LINE_WEIGHTS, !app.thin_lines},
                  {GRID_SNAPS, option(app.prefs, "gridSnaps", true)},
                  {OBJECT_SNAPS, option(app.prefs, "objectSnaps", true)},
                  {EL_AUTO_OUTLET, app.variant == EL_AUTO_OUTLET},
                  {CAM_VR, vr_active()},
                  {SHOW_FRAME, app.view == FRAME_VIEW || visible(plan(), "framing", true)},
                  {FRAME_PLAN, is(plan(), "activeLayerSet", "framing-plan")},
                  {FRAME_VIEW, app.view == FRAME_VIEW && !orthographic_view()},
                  {FRAME_ORTHO, app.view == FRAME_VIEW && orthographic_view()},
                  {ANGLE_SNAPS, option(app.prefs, "angleSnaps", true)},
                  {SPLIT_VIEW, app.tiled},
                  {CAM_BAR, option(app.prefs, "cameraBar", true)},
                  {AXES_FLOAT, option(app.prefs, "axesFloating", true)},
                  {AXES_FIXED, flag(app.prefs, "axesFixed")},
                  {AXES_ORIGIN, flag(app.prefs, "axesOrigin")},
                  {NAV_SPIN, app.spin != 0},
                  {SHOW_ABOVE, !app.hide_above},
                  {CROSSHAIRS, app.crosshairs},
                  {COLOR_MODE, app.monochrome}};
    for (int i = 0; i < COUNT(checks); i++)
        CheckMenuItem(m, (UINT)checks[i].cmd, checks[i].checked ? MF_CHECKED : MF_UNCHECKED);
    for (int cmd = CAD_ARC_FREE; cmd <= CAD_ARC_ABOUT; cmd++)
        CheckMenuItem(m, (UINT)cmd, cmd == cad_arc_mode() ? MF_CHECKED : MF_UNCHECKED);
    int ceiling = workspace_active() ? 0 : selected_ceiling();
    for (int cmd = FLAT_CEILING; cmd <= NO_CEILING; cmd++) {
        EnableMenuItem(m, (UINT)cmd, MF_BYCOMMAND | (ceiling ? MF_ENABLED : MF_GRAYED));
        CheckMenuItem(m, (UINT)cmd, cmd == ceiling ? MF_CHECKED : MF_UNCHECKED);
    }
    EnableMenuItem(m, DELETE_CEILINGS, MF_BYCOMMAND | (can_delete_ceilings() ? MF_ENABLED : MF_GRAYED));
    EnableMenuItem(m, CAD_CLEAR_POINTS, MF_BYCOMMAND | (count(app.cad_points) ? MF_ENABLED : MF_GRAYED));
    EnableMenuItem(m, EL_DELETE, MF_BYCOMMAND | (wiring_available() ? MF_ENABLED : MF_GRAYED));
    bool active_recording = recording_active();
    EnableMenuItem(m, WALK_RECORD, MF_BYCOMMAND | (active_recording ? MF_GRAYED : MF_ENABLED));
    EnableMenuItem(m, WALK_PAUSE, MF_BYCOMMAND | (active_recording ? MF_ENABLED : MF_GRAYED));
    CheckMenuItem(m, WALK_PAUSE, recording_paused() ? MF_CHECKED : MF_UNCHECKED);
    EnableMenuItem(m, WALK_FRAME, MF_BYCOMMAND | (recording_paused() ? MF_ENABLED : MF_GRAYED));
    EnableMenuItem(m, WALK_STOP_RECORD, MF_BYCOMMAND | (active_recording ? MF_ENABLED : MF_GRAYED));
    EnableMenuItem(m, WALK_STOP, MF_BYCOMMAND | (walk_playing() ? MF_ENABLED : MF_GRAYED));
    wchar_t camera_name[256];
    int active = app.view == PLAN_VIEW ? app.tiled_view : app.view;
    if (active == WALK_VIEW && app.view == WALK_VIEW && !walker_view() && !*text(app.lens, "name"))
        wcscpy(camera_name, L"Full Camera");
    else if (*text(app.lens, "name"))
        wide(camera_name, COUNT(camera_name), text(app.lens, "name"));
    else if (app.lens && (active == FRAME_VIEW || active == FLOOR_VIEW || active == ISO_VIEW))
        wide(camera_name, COUNT(camera_name), camera_type_name(app.lens));
    else
        wcscpy(camera_name, views[active >= PLAN_VIEW && active <= FLOOR_VIEW ? active - PLAN_VIEW : 0]);
    SetWindowTextW(app.camera_title, camera_name);
    camera_checks(m);
    render_checks(m);
    bool arrow = solar_selection(false);
    EnableMenuItem(m, SUN_SHAPE, MF_BYCOMMAND | (arrow ? MF_ENABLED : MF_GRAYED));
    EnableMenuItem(m, SUN_CLEAR, MF_BYCOMMAND | (arrow && solar_selection(true) ? MF_ENABLED : MF_GRAYED));
    SendMessageW(app.camera_bar, TB_CHECKBUTTON, NAV_SPIN, app.spin != 0);
    Json *paintState = get(app.prefs, "materials");
    CheckMenuItem(m, MAT_MATCH, option(paintState, "match", true) ? MF_CHECKED : MF_UNCHECKED);
    CheckMenuItem(m, MAT_BLEND, flag(paintState, "blend") ? MF_CHECKED : MF_UNCHECKED);
    const char *scopes[] = {"component", "object", "room", "floor", "plan"};
    const char *scope = text(paintState, app.variant == PAINT_EDIT ? "adjustScope" : "scope");
    if (!*scope)
        scope = app.variant == PAINT_EDIT ? "plan" : "component";
    for (int k = 0; k < COUNT(scopes); k++)
        CheckMenuItem(m, (UINT)(MAT_COMPONENT + k), SAME(scopes[k], scope) ? MF_CHECKED : MF_UNCHECKED);
    CheckMenuItem(m, SITE_CONTOURS, flag(get(plan(), "terrain"), "showContours") ? MF_CHECKED : MF_UNCHECKED);
    CheckMenuItem(m, PIPE_SHOW, visible(plan(), "plumbing", true) ? MF_CHECKED : MF_UNCHECKED);
    CheckMenuItem(m, DUCT_SHOW, visible(plan(), "hvac", true) ? MF_CHECKED : MF_UNCHECKED);
    CheckMenuItem(m, MEP_XRAY, app.mep_xray ? MF_CHECKED : MF_UNCHECKED);
    CheckMenuItem(m, EL_MASTER, interior_lights(plan(), app.view) ? MF_CHECKED : MF_UNCHECKED);
    CheckMenuItem(m, STAIR_DOWN, app.stair_down ? MF_CHECKED : MF_UNCHECKED);
    Json *foundation = get(plan(), "foundation");
    bool built = flag(foundation, "built") && !item_locked(foundation);
    const int commands0[] = {FOUNDATION_AUTO, FOUNDATION_SELECT, FOUNDATION_REMOVE};
    for (int i = 0; i < COUNT(commands0); i++)
        EnableMenuItem(m, (UINT)commands0[i], MF_BYCOMMAND | (built ? MF_ENABLED : MF_GRAYED));
    CheckMenuItem(m, FOUNDATION_AUTO,
                  flag(foundation, "built") && flag(foundation, "auto") ? MF_CHECKED : MF_UNCHECKED);
    EnableMenuItem(m, EDIT_ROOFS, MF_BYCOMMAND | (editable_roof(false) ? MF_ENABLED : MF_GRAYED));
    EnableMenuItem(m, DELETE_ROOF, MF_BYCOMMAND | (editable_roof(true) ? MF_ENABLED : MF_GRAYED));
    CheckMenuItem(m, AUTO_ROOF, flag(settings(plan()), "autoRoof") ? MF_CHECKED : MF_UNCHECKED);
    CheckMenuItem(m, GRID, app.grid ? MF_CHECKED : MF_UNCHECKED);
    CheckMenuItem(m, LY_OUTLINE, flag(app.prefs, "layoutDrawingSheet") ? MF_CHECKED : MF_UNCHECKED);
    CheckMenuItem(m, SHOW_GHOST, app.ghost ? MF_CHECKED : MF_UNCHECKED);
    CheckMenuItem(m, DIM_TEMP, option(app.prefs, "temporaryDimensions", true) ? MF_CHECKED : MF_UNCHECKED);
    CheckMenuItem(m, TOGGLE_SIDE, app.side ? MF_CHECKED : MF_UNCHECKED);
    for (int i = 0; i < 5; i++)
        CheckMenuItem(m, (UINT)(UNITS_MENU + i), i == (int)units(plan()) ? MF_CHECKED : MF_UNCHECKED);
    dock_check(m);
    tools_refresh();
    app.sync = before;
    if (!before)
        dock_refresh(false);
    status();
}
void refresh(void) {
    clear_walk_world();
    invalidate_walk_map();
    sync_plan_display();
    clear_paint_hover();
    clear_room_references();
    if (!selected(app.picked_owner))
        app.picked_owner = NULL;
    app.level = (int)clamp(app.level, 0, count(get(plan(), "levels")) - 1);
    if (*app.reference_level && !find_id(get(plan(), "levels"), app.reference_level))
        app.reference_level[0] = 0;
    free_faces(&app.faces);
    app.faces = detect(plan(), level_id());
    app.rebuild = true;
    reset_wiring();
    sync_device_placement();
    view_refresh();
    dock_refresh(true);
    update_ui();
    redraw();
}
static bool confirm_floor_height(void) {
    int hits = 0;
    double top = 0;
    int index = raised_floor(&app.doc, &top, &hits);
    if (index < 0)
        return true;
    Json *levels = get(plan(), "levels");
    char height[64];
    plan_length(height, top, plan());
    wchar_t note[1024], name[256], level[256], value[64];
    wide(name, COUNT(name), text(at(levels, index + 1), "name"));
    wide(level, COUNT(level), text(at(levels, index), "name"));
    wide(value, COUNT(value), height);
    swprintf(note, COUNT(note),
             L"%d %ls on %ls now %ls into the floor above. Raise %ls so the ceiling below it reaches "
             L"%ls?\n\nChoose No to keep the floor where it is. Cancel undoes this edit.",
             hits, hits == 1 ? L"wall" : L"walls", level, hits == 1 ? L"extends" : L"extend", name, value);
    int answer = native_prompt(app.main, note, L"Floor Height", MB_YESNOCANCEL | MB_ICONQUESTION);
    if (answer == IDNO)
        return true;
    if (answer != IDYES)
        return false;
    Json *options = node(OBJECT);
    setnum(options, "height", top);
    bool ok = floor_settings(plan(), index, options);
    drop(options);
    if (!ok)
        notice(L"The floor cannot be raised to this height. The edit has been canceled.");
    return ok;
}
void changed(bool ok) {
    if (spec_result(ok))
        return;
    if (ok && !confirm_floor_height()) {
        travel(&app.doc, 0);
        select_one(NULL);
        refresh();
        return;
    }
    Json *active = floor_data();
    if (!ok || !commit_action(&app.doc, app.action)) {
        if (!ok)
            travel(&app.doc, 0);
        select_one(NULL);
        refresh();
        notice(ok && app.doc.edit_error
                   ? app.doc.edit_error
                   : L"The edit does not fit this plan. Check the dimensions, walls and openings.");
        return;
    }
    Json *levels = get(plan(), "levels");
    EACH (levels, i)
        if (at(levels, i) == active) {
            app.level = i;
            break;
        }
    if (app.sel && !*entity_group(plan(), app.sel))
        select_one(NULL);
    else
        for (int j = app.others_count - 1; j >= 0; j--)
            if (!*entity_group(plan(), app.others[j]))
                app.others[j] = app.others[--app.others_count];
    clear_locked_selection();
    refresh();
}
void show_view(int view) {
    view_open(view, NULL, view != PLAN_VIEW && view != ORBIT_VIEW);
}
void set_tool(int command) {
    activate_tool(command);
    if (workspace_active())
        show_view(PLAN_VIEW);
    if (app.view != PLAN_VIEW && command != PAINT_TOOL && command != SELECT_TOOL &&
        !camera_placement(command) && !(command == PLACE && get(app.item, "electrical")))
        show_view(PLAN_VIEW);
    update_ui();
    SetFocus(app.view == PLAN_VIEW ? app.canvas : app.gl);
    redraw();
}
void change_floor(int index) {
    if (workspace_active())
        show_view(PLAN_VIEW);
    if (!at(get(plan(), "levels"), index))
        return;
    cancel_drag();
    double old = num(floor_data(), "elevation");
    app.level = index;
    if (app.view == WALK_VIEW && !walk_playing()) {
        double delta = walker_view() ? walk_base_at(plan(), floor_data(), app.target) - app.walk_base
                                     : num(floor_data(), "elevation") - old;
        app.eye += delta;
        app.walk_base += delta;
        setstr(app.lens, "levelId", level_id());
        app.camera_moved = true;
    }
    select_one(NULL);
    refresh();
    if (app.view == FLOOR_VIEW && !current_camera()) {
        setstr(app.lens, "levelId", level_id());
        fit_overview();
        nav_reset();
    }
    SetFocus(app.view == PLAN_VIEW ? app.canvas : app.gl);
}
static void restore_cam(Json *o) {
    if (o && !open_camera(o))
        notice(L"Cannot open this camera. Check its position and direction.");
}
static bool save(bool save_as) {
    if (!finish_measure(true, true))
        return false;
    wchar_t *path = file_buffer();
    wcscpy(path, *app.path ? app.path : L"My House.house");
    if ((save_as || !*app.path) && !select_file(path, true, L"house", filter)) {
        free(path);
        return false;
    }
    if (!plan_target(path)) {
        free(path);
        notice(L"Chief Architect .plan files are import-only. Choose a .house file to save your work.");
        return false;
    }
    PlanSave result = save_with_archive(path, app.doc.history[app.doc.current].json, NULL);
    if (result == SAVE_ERROR) {
        free(path);
        notice(L"Unable to save the plan. The existing file was left in place.");
        return false;
    }
    wcscpy(app.path, path);
    preferences_recent(path);
    free(path);
    mark_saved(&app.doc);
    recovery_close(true);
    update_ui();
    if (result == SAVE_NO_ARCHIVE)
        notice(L"The plan was saved, but Windows could not finish updating its backup. Check the archive "
               L"folder and available disk space.");
    else if (result == SAVE_ARCHIVE_FULL && option(app.prefs, "autoArchiveWarning", true))
        notice(L"The plan was saved. Its archive is at the backup limit. New dated copies replace the oldest "
               L"ones.");
    return true;
}
static bool proceed(void) {
    finish_cost_edit();
    walker_stop();
    if (!finish_measure(true, true))
        return false;
    preview_stop();
    solar_stop();
    vr_stop();
    walk_stop();
    views_finish();
    if (!dirty(&app.doc))
        return true;
    int answer = native_prompt(app.main, L"Save changes to the current plan?", L"Open Architect",
                               MB_YESNOCANCEL | MB_ICONQUESTION);
    return answer == IDNO || (answer == IDYES && save(false));
}
static bool replace_plan(Json *p, const wchar_t *path, bool recovered) {
    if (!p) {
        notice(L"Could not read this plan. Check the file format and the 32 MB size limit.");
        return false;
    }
    bool converted = *path && num(p, "version") == 1;
    recording_finish();
    cancel_drag();
    if (!load_doc(&app.doc, p)) {
        notice(L"This file is not a supported Open Architect plan.");
        return false;
    }
    views_init();
    app.reference_level[0] = 0;
    reset_sheet_selection();
    clear_plan_pictures();
    clear_camera();
    render_reset();
    dispose_plots();
    wcscpy(app.path, path);
    app.zoom_count = 0;
    app.wheel_tick = 0;
    drop(app.cad_points);
    app.cad_points = NULL;
    recovery_close(true);
    preferences_apply();
    if (!recovered && *path)
        preferences_recent(path);
    if (converted || recovered)
        app.doc.saved = UINT64_MAX;
    select_one(NULL);
    app.level = 0;
    Json *levels = get(plan(), "levels");
    EACH (levels, i)
        if (is(at(levels, i), "kind", "floor")) {
            app.level = i;
            break;
        }
    refresh();
    show_view(PLAN_VIEW);
    set_tool(SELECT_TOOL);
    reset_tool_history();
    fit_plan();
    redraw();
    if (converted)
        SetWindowTextW(app.status, L"Converted an older plan. Save to keep it in the current format.");
    return true;
}
bool install_plan(Json *p, const wchar_t *path, bool recovered) {
    if (p && !proceed()) {
        drop(p);
        return false;
    }
    return replace_plan(p, path, recovered);
}
static bool open_path(const wchar_t *path) {
    if (!*path || wcslen(path) >= COUNT(app.path))
        return false;
    const wchar_t *ext = wcsrchr(path, L'.');
    if (ext && !_wcsicmp(ext, L".plan")) {
        ChiefReport report = {0};
        Json *p = read_chief(path, &report);
        wchar_t summary[2048];
        chief_summary(&report, p, summary);
        if (!p)
            notice(summary);
        else {
            if (native_prompt(app.main, summary, L"Import Chief Architect Plan",
                              MB_OKCANCEL | MB_ICONINFORMATION) == IDOK)
                return install_plan(p, L"", true);
            else
                drop(p);
        }
    } else if (ext && !_wcsicmp(ext, L".ifc")) {
        int skipped = 0;
        wchar_t summary[2048];
        HCURSOR previous = SetCursor(LoadCursorW(NULL, IDC_WAIT));
        Json *p = read_ifc_details(path, &skipped, summary);
        SetCursor(previous);
        if (!p)
            notice(L"No supported building geometry found. Use an uncompressed IFC file up to 32 MB.");
        else {
            if (native_prompt(app.main, summary, L"Import IFC Building", MB_OKCANCEL | MB_ICONINFORMATION) ==
                IDOK)
                return install_plan(p, L"", true);
            else
                drop(p);
        }
    } else if (ext && (!_wcsicmp(ext, L".dxf") || !_wcsicmp(ext, L".dwg"))) {
        bool dwg = !_wcsicmp(ext, L".dwg");
        wchar_t exe[MAX_PATH];
        if (dwg && !find_converter(exe)) {
            notice(L"DWG requires ODA File Converter. Install it in Program Files or import an ASCII DXF "
                   L"drawing.");
            return false;
        }
        int result = import_drawing(path, dwg ? exe : NULL);
        if (result <= 0) {
            if (result == -1)
                notice(L"Could not read the drawing. Check the file format and the 32 MiB size limit. "
                       L"DXF files must be text files with supported model-space geometry.");
            else if (result == -2)
                notice(L"Nothing was imported. Check the selected layers, terrain perimeter, units and "
                       L"object count. For large surveys, try a grouped drawing or fewer layers.");
            return false;
        }
        changed(true);
        show_view(PLAN_VIEW);
        fit_plan();
        return true;
    } else {
        /* Saving the active drawing can write this very path, including
           when Save As was needed. Read only after the save completes. */
        return proceed() && replace_plan(read_plan(path), path, false);
    }
    return false;
}
static INT_PTR CALLBACK help_proc(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    (void)lp;
    if (msg == WM_INITDIALOG)
        return TRUE;
    if (msg == WM_COMMAND && (LOWORD(wp) == IDOK || LOWORD(wp) == IDCANCEL || LOWORD(wp) == 10)) {
        EndDialog(h, LOWORD(wp));
        return TRUE;
    }
    return FALSE;
}
void dispatch(int cmd) {
    finish_cost_edit();
    snprintf(app.action, sizeof app.action, "%s", action_name(cmd));
    if (view_command(cmd) || tools_command(cmd) || dock_command(cmd) || workspace_command(cmd))
        return;
    panel_toolbar(cmd);
    if (section_command(cmd))
        return;
    if (cmd >= PASTE_HOLD && cmd <= PAN_TOOL && app.view != PLAN_VIEW)
        show_view(PLAN_VIEW);
    if (settings_action(cmd) || selection_command(cmd) || extra_command(cmd)) {
        if ((cmd >= NEW_WALL_OPTIONS && cmd <= RESET_SITE_OPTIONS) || cmd == MAT_OPTIONS)
            browser_refresh(P_PROPERTIES, true);
        return;
    }
    if (cmd >= RECENT_PLAN && cmd < CLEAR_RECENT) {
        wchar_t *path = file_buffer();
        wide(path, PATH_CHARS, str(at(get(app.prefs, "recentFiles"), cmd - RECENT_PLAN)));
        if (*path)
            open_path(path);
        free(path);
        return;
    }
    if (cmd >= LIBRARY_ITEM && cmd < LIBRARY_ITEM + 1000) {
        Json *item = at(get(app.lib.data, "items"), cmd - LIBRARY_ITEM);
        if (item) {
            app.item = item;
            set_tool(PLACE);
        }
        return;
    }
    if (cmd >= SELECT_TOOL && cmd < END_TOOLS) {
        if (cmd >= SITE_BOUNDARY && cmd <= SITE_VALLEY) {
            Json *levels = get(plan(), "levels"), *site = site_floor(plan());
            EACH (levels, i)
                if (at(levels, i) == site && i != app.level)
                    change_floor(i);
        }
        set_tool(cmd);
        if (cmd == PAINT_TOOL)
            panel_reveal(P_BROWSER, "core/Materials");
        return;
    }
    if (cmd >= PLAN_VIEW && cmd <= FLOOR_VIEW) {
        show_view(cmd);
        return;
    }
    if (cmd >= TEMPLATES && cmd < STYLES) {
        install_plan(plan_from_template(at(get(app.lib.data, "templates"), cmd - TEMPLATES),
                                        option(get(app.prefs, "templates"), "useMyDefaults", true)),
                     L"", false);
        return;
    }
    if (cmd >= STYLES && cmd < UNITS_MENU) {
        Json *style = at(get(app.lib.data, "styles"), cmd - STYLES);
        set_tool(is(style, "kind", "door") ? DOOR : is(style, "kind", "window") ? WINDOW_TOOL : OPENING);
        app.style = style;
        update_ui();
        status();
        return;
    }
    switch (cmd) {
    case SAMPLE_HOUSE:
        install_plan(sample_plan(), L"", false);
        break;
    case NEW_PLAN:
        install_plan(default_plan(), L"", false);
        return;
    case OPEN_PLAN:
    case CHIEF_OPEN:
    case IFC_OPEN:
    case DXF_OPEN: {
        wchar_t *path = file_buffer();
        const wchar_t *ext = L"house",
                      *types =
                          L"House plans (*.house, *.plan, *.json)\0*.house;*.plan;*.json\0Open Architect Plan "
                          L"(*.house)\0*.house\0Chief Architect plan (*.plan)\0*.plan\0JSON (*.json)\0*.json\0";
        if (cmd == CHIEF_OPEN) {
            ext = L"plan";
            types = L"Chief Architect plan (*.plan)\0*.plan\0";
        } else if (cmd == IFC_OPEN) {
            ext = L"ifc";
            types = L"IFC building (*.ifc)\0*.ifc\0";
        } else if (cmd == DXF_OPEN) {
            ext = L"dxf";
            types = L"AutoCAD drawings (*.dxf, *.dwg)\0*.dxf;*.dwg\0";
        }
        if (select_file(path, false, ext, types))
            open_path(path);
        free(path);
        return;
    }
    case SAVE_PLAN:
    case SAVE_AS:
        save(cmd == SAVE_AS);
        return;
    case RECOVER:
        recovery_dialog(false);
        return;
    case AUTO_ARCHIVES:
        manage_archives();
        return;
    case SHEETS:
        sheet_editor();
        return;
    case PDF_FILE:
        open_sheets(cmd);
        return;
    case PNG_FILE:
    case IMAGE_PLAN:
    case IMAGE_3D:
    case MODEL_EXPORT:
    case IFC_FILE:
    case GLB_FILE:
    case GLTF_FILE:
    case USDZ_FILE:
    case DAE_FILE:
    case STUDIO_FILE:
    case DXF3D_FILE:
    case OBJ_FILE:
    case CSV_FILE:
    case DXF_FILE:
    case DXF_ALL_FILE:
    case DWG_FILE:
    case DWG_ALL_FILE:
    case STL_FILE:
        if (!export_file(cmd))
            notice(L"The export could not be saved.");
        return;
    case PRINT_PLAN:
        printing();
        return;
    case EXIT_APP:
        SendMessageW(app.main, WM_CLOSE, 0, 0);
        return;
    case UNDO:
    case REDO:
        cancel_drag();
        if (travel(&app.doc, cmd == UNDO ? -1 : 1)) {
            select_one(NULL);
            refresh();
        }
        return;
    case TOOL_SEARCH:
    case EDIT_SEARCH: {
        if (cmd == TOOL_SEARCH && tools_focus_search())
            return;
        int action = search_action(cmd == EDIT_SEARCH);
        if (action)
            dispatch(action);
        return;
    }
    case WALL_DEFAULTS:
        plan_defaults(L"Walls");
        return;
    case ELECTRICAL_DEFAULTS:
        plan_defaults(L"Electrical");
        return;
    case REBUILD:
        refresh();
        return;
    case STYLE_LIBRARY:
        panel_reveal(P_BROWSER, "core/Architectural/Doors");
        return;
    case ZOOM_BACK:
        if (app.zoom_count > 0) {
            show_view(PLAN_VIEW);
            previous_zoom();
        }
        break;
    case ZOOM_SELECTION:
        if (app.sel) {
            show_view(PLAN_VIEW);
            zoom_to_selection();
        }
        break;
    case REPLACE_LIBRARY:
        panel_reveal(P_BROWSER, "");
        return;
    case PROJECT_PANEL:
        panel_reveal(P_PROJECT, "doc/cameras");
        return;
    case MATERIAL_PANEL:
        panel_reveal(P_BROWSER, "core/Materials");
        return;
    case EXIT_CAMERA:
        if (walk_playing())
            walk_stop();
        else if (view_active())
            view_command(VIEW_CLOSE);
        return;
    case FIT_MODEL:
        if (app.view == PLAN_VIEW)
            show_view(ORBIT_VIEW);
        if (app.view != PLAN_VIEW)
            fit_active();
        break;
    case FIT:
    case FIT_BUILDING:
        if (app.view == PLAN_VIEW) {
            remember_zoom();
            if (cmd == FIT_BUILDING)
                fit_building();
            else
                fit_plan();
        } else
            fit_active();
        break;
    case ZOOM_IN:
    case ZOOM_OUT:
        if (app.view == PLAN_VIEW)
            remember_zoom();
        if (app.view == PLAN_VIEW)
            app.zoom = clamp(app.zoom * (cmd == ZOOM_IN ? 1.2 : 1 / 1.2), .002, 80);
        else
            move_camera(cmd == ZOOM_IN ? 'I' : 'O');
        break;
    case UP_FLOOR:
    case DOWN_FLOOR:
        change_floor(app.level + (cmd == UP_FLOOR ? 1 : -1));
        return;
    case LIBRARY_PANEL:
    case LAYERS_PANEL:
        panel(cmd == LIBRARY_PANEL ? P_BROWSER : P_LAYERS);
        break;
    case LOAD_CAMERA: {
        Json *cams = get(plan(), "cameras");
        restore_cam(at(cams, count(cams) - 1));
        break;
    }
    case TRACE_FILE:
    case PANORAMA_FILE:
    case WALK_FILE:
    case WALK_SELECTED_FILE:
    case WALK_PLAY:
    case ORBIT_FILE:
    case PATH_FROM_CAD:
        media_command(cmd);
        return;
    case AREA_LIST:
        show_area_summary();
        return;
    case KEY_EDITOR:
        shortcut_editor();
        return;
    case HELP_KEYS:
        if (native_dialog(app.instance, MAKEINTRESOURCEW(236), app.main, help_proc, 0) == 10)
            shortcut_editor();
        return;
    case ABOUT:
        notice(L"Open Architect 0.1.0\nWindows C17 edition\nCopyright (C) 2026 the Open Architect authors\nGNU "
               L"General Public License v3 or later");
        return;
    default:
        edit_command(cmd);
        break;
    }
    update_ui();
    redraw();
}

static void shortcut(int key, bool repeat) {
    bool ctrl = keydown(VK_CONTROL), shift = keydown(VK_SHIFT), alt = keydown(VK_MENU);
    if (key == VK_ESCAPE && walker_locked()) {
        walker_stop();
        return;
    }
    if (alt_graph() || key == VK_PROCESSKEY || (repeat && key == VK_ESCAPE))
        return;
    if (app.view == PLAN_VIEW && (key == VK_CONTROL || key == VK_SHIFT || (key == 'S' && !ctrl && !alt))) {
        if (!repeat)
            pointer_modifiers();
        if (key != 'S' || app.tool != SELECT_TOOL || app.drag || repeat)
            return;
    }
    if (app.chorded)
        return;
    if (key == 'R' && !ctrl && !alt && rotate_stair_tool(shift))
        return;
    if (key == VK_ESCAPE && solar_stop())
        return;
    if (key == VK_ESCAPE && vr_stop())
        return;
    if (app.view == PLAN_VIEW && (dim_key(key) || cad_key(key) || sketch_key(key)))
        return;
    if (walk_draft_key(key))
        return;
    if (!ctrl && !alt && !section_tool() && (key == VK_BACK || key == VK_DELETE) && section_selected() &&
        section_command(DELETE_ITEM))
        return;
    if (key == VK_ESCAPE) {
        if (section_escape())
            return;
        if (walk_playing()) {
            walk_stop();
            return;
        }
        if (app.variant == WALK_KEY_ADD || app.variant == WALK_KEY_DELETE) {
            set_tool(SELECT_TOOL);
            return;
        }
        if (nav_escape()) {
            update_ui();
            return;
        }
        if (tool_escape(shift))
            return;
        if (walker_view())
            view_command(VIEW_CLOSE);
        return;
    }
    if ((app.drag == 1 && app.tool != SELECT_TOOL) || app.chain ||
        (cad_length_entry() && !ctrl && !alt &&
         (key == VK_BACK || key == VK_DELETE || key == VK_SPACE || (key >= '0' && key <= '9') ||
          (key >= VK_NUMPAD0 && key <= VK_DIVIDE) || key == VK_OEM_2 || key == VK_OEM_7 ||
          key == VK_OEM_PERIOD || key == VK_OEM_MINUS || (*app.typed && (key == 'M' || key == 'C')))) ||
        ((run_drawing() || site_sketch()) && app.sketch && !ctrl && !alt)) {
        if ((key == VK_TAB || (key == VK_RETURN && !*app.typed)) && !ctrl && !alt && wall_coordinates())
            return;
        if (key == VK_RETURN && *app.typed)
            typed_length();
        if ((key == VK_BACK || key == VK_DELETE) && *app.typed)
            app.typed[strlen(app.typed) - 1] = 0;
        if (key == VK_SPACE && !*app.typed && !app.drag)
            set_tool(SELECT_TOOL);
        status();
        return;
    }
    if (app.drag && (gesture_key(key, ctrl, alt) || (key >= VK_LEFT && key <= VK_DOWN)))
        return;
    int mapped = shortcut_command(key, ctrl, shift, alt);
    if (walker_view()) {
        if ((ctrl || (key >= VK_F1 && key <= VK_F24)) && mapped >= VIEW_SWAP && mapped <= VIEW_CLOSE_ALL) {
            if (!repeat)
                dispatch(mapped);
        } else if (!ctrl && !alt && !walk_playing() && !walker_key(key, true, GetTickCount64()))
            move_camera(key);
        return;
    }
    if (mapped) {
        if (!repeat || hotkey_repeat(mapped)) {
            if (mapped != ADD_BREAK || app.sel)
                dispatch(mapped);
        }
        return;
    }
    if (ctrl || alt)
        return;
    if (app.view != PLAN_VIEW) {
        if (key >= VK_LEFT && key <= VK_DOWN && app.sel)
            edit_command(key);
        else if ((key >= VK_LEFT && key <= VK_DOWN) || key == 'W' || key == 'S' || key == 'A')
            move_camera(key);
        return;
    }
    if (key == VK_BACK && !repeat && app.sel) {
        dispatch(DELETE_ITEM);
        return;
    }
    if (key == 'R' && is(app.prefs, "hotkeyPreset", "classic")) {
        if (!repeat && !rotate_placement(shift) && app.sel)
            changed(apply_transform(v(0, 0), shift ? -PI / 2 : PI / 2, 0));
        return;
    }
    if (key >= VK_LEFT && key <= VK_DOWN)
        edit_command(key);
    if (key == VK_RETURN && !repeat)
        dispatch(SPEC);
}
/* DefWindowProc turns an unhandled Alt tap into menu focus. A drag or
   a shortcut using Alt consumes the release along with the press. */
static bool system_key(const MSG *m) {
    static bool used_alt;
    bool down = m->message == WM_SYSKEYDOWN || m->message == WM_KEYDOWN;
    int key = (int)m->wParam;
    if ((m->message == WM_SYSKEYUP || m->message == WM_KEYUP) && key == VK_MENU) {
        bool stop = used_alt || app.drag != 0;
        if (app.drag)
            pointer_modifiers();
        used_alt = false;
        return stop;
    }
    if (!down)
        return false;
    bool repeat = (m->lParam & (1L << 30)) != 0;
    if (key == VK_MENU) {
        if (!repeat) {
            used_alt = app.drag != 0;
            if (used_alt)
                pointer_modifiers();
        }
        return used_alt;
    }
    if (!keydown(VK_MENU) || alt_graph())
        return false;
    used_alt = true;
    if (app.drag && gesture_key(key, keydown(VK_CONTROL), true))
        return true;
    if (m->hwnd != app.gl && m->hwnd != app.canvas && m->hwnd != app.main)
        return false;
    int cmd = shortcut_command(key, keydown(VK_CONTROL), keydown(VK_SHIFT), true);
    if (!cmd || walker_view())
        return false;
    if (!repeat || hotkey_repeat(cmd))
        dispatch(cmd);
    return true;
}
static LRESULT CALLBACK canvas_proc(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    switch (msg) {
    case WM_INPUT:
        if (h == app.gl && walker_locked()) {
            if (!walker_view() || GetCapture() != h || GetFocus() != h)
                walker_stop();
            else {
                RAWINPUT data;
                UINT size = sizeof data;
                UINT bytes = GetRawInputData((HRAWINPUT)lp, RID_INPUT, &data, &size, sizeof(RAWINPUTHEADER));
                if (bytes != (UINT)-1)
                    walker_mouse(&data, bytes);
            }
        }
        break;
    case WM_CTLCOLOREDIT:
        SetTextColor((HDC)wp, ui_palette.text);
        SetBkColor((HDC)wp, ui_palette.field);
        SetDCBrushColor((HDC)wp, ui_palette.field);
        return (LRESULT)GetStockObject(DC_BRUSH);
    case WM_ERASEBKGND:
        return 1;
    case WM_PAINT: {
        PAINTSTRUCT paint;
        HDC dest = BeginPaint(h, &paint);
        int width = app.width, height = app.height;
        RECT viewport;
        GetClientRect(h, &viewport);
        app.width = viewport.right;
        app.height = viewport.bottom;
        if (h == app.gl) {
            int active = app.view;
            if (app.tiled && active == PLAN_VIEW)
                app.view = app.tiled_view;
            paint_gl();
            app.view = active;
        } else if (app.width > 0 && app.height > 0) {
            HDC dc = CreateCompatibleDC(dest);
            HBITMAP bmp = CreateCompatibleBitmap(dest, app.width, app.height);
            HGDIOBJ old = SelectObject(dc, bmp);
            render_plan(dc);
            position_measure();
            BitBlt(dest, 0, 0, app.width, app.height, dc, 0, 0, SRCCOPY);
            SelectObject(dc, old);
            DeleteObject(bmp);
            DeleteDC(dc);
        }
        app.width = width;
        app.height = height;
        EndPaint(h, &paint);
        return 0;
    }
    case WM_SETCURSOR:
        if (LOWORD(lp) == HTCLIENT) {
            if (h == app.gl && walker_locked()) {
                SetCursor(NULL);
                return TRUE;
            }
            if (h == app.canvas && app.tool == SELECT_TOOL && app.sel && !app.edit_mode) {
                POINT at0;
                if (GetCursorPos(&at0) && ScreenToClient(h, &at0)) {
                    PlanGrips grips = plan_grips();
                    int code = app.drag ? app.handle : grip_hit(&grips, world(v(at0.x, at0.y)));
                    if (!code && !app.drag && selection_count() == 1)
                        code = dim_grip(app.sel, world(v(at0.x, at0.y)));
                    if ((code >= 1 && code < GRIP_END) || code >= LEADER_GRIP ||
                        (code >= DIM_GRIP && code <= DIM_ADD_GRIP)) {
                        SetCursor(LoadCursorW(NULL, grip_cursor(&grips, code)));
                        return TRUE;
                    }
                }
            }
            if (h == app.gl && solar_drag(app.mouse_nav)) {
                SetCursor(LoadCursorW(NULL, app.mouse_nav == R_ROTATE ? IDC_SIZEWE : IDC_CROSS));
                return TRUE;
            }
            if (h == app.gl && (section_tool() || app.click_nav || camera_placement(app.tool) ||
                                app.variant == WALL_REGION || app.variant == MOLD_REPLACE)) {
                SetCursor(LoadCursorW(NULL, section_tool() == TEXT_TOOL ? IDC_IBEAM : IDC_CROSS));
                return TRUE;
            }
            SetCursor(LoadCursorW(NULL, app.tool == SELECT_TOOL ||
                                                (h == app.gl && app.tool != PAINT_TOOL &&
                                                 !(app.variant >= EL_OUTLET && app.variant <= EL_ADD_LIGHT))
                                            ? IDC_ARROW
                                            : IDC_CROSS));
            return TRUE;
        }
        break;
    case WM_LBUTTONDOWN:
    case WM_LBUTTONUP:
    case WM_MOUSEMOVE:
    case WM_MBUTTONDOWN:
    case WM_MBUTTONUP:
    case WM_RBUTTONDOWN:
    case WM_RBUTTONUP:
    case WM_LBUTTONDBLCLK:
    case WM_MOUSEWHEEL:
        if (h == app.gl && walker_locked() && msg != WM_MOUSEWHEEL) {
            if (msg == WM_RBUTTONDOWN)
                walker_stop();
            else if (msg == WM_LBUTTONDOWN)
                device_3d(app.width / 2, app.height / 2, true);
            return 0;
        }
        if (app.tiled && (h == app.gl ? app.view == PLAN_VIEW : view_active() != 0)) {
            if (msg == WM_MOUSEMOVE || app.drag)
                return 0;
            view_canvas(h);
        }
        if (msg == WM_MOUSEMOVE &&
            (app.edit_mode == POSITION_PASTE || app.tool == PAINT_TOOL || corner_tool() ||
             (h == app.gl && !app.model_hover && camera_placement(app.tool)))) {
            TRACKMOUSEEVENT track = {sizeof track, TME_LEAVE, h, 0};
            TrackMouseEvent(&track);
        }
        if (!app.edit_mode && (msg == WM_LBUTTONDOWN || msg == WM_LBUTTONDBLCLK))
            snprintf(app.action, sizeof app.action, "%s",
                     app.tool == SELECT_TOOL
                         ? msg == WM_LBUTTONDBLCLK ? "Object specification" : "Move or resize"
                         : action_name(app.variant ? app.variant : app.tool));
        process_pointer(msg, wp, lp);
        return 0;
    case WM_MOUSELEAVE:
        if (app.corner_hover && h == app.canvas) {
            app.corner_hover = false;
            redraw();
        }
        if (app.edit_mode == POSITION_PASTE && app.paste.placed) {
            app.paste.placed = app.snap_active = false;
            redraw();
        }
        if (app.tool == PAINT_TOOL) {
            clear_paint_hover();
            redraw();
            status();
        }
        if (h == app.gl && app.model_hover) {
            app.model_hover = false;
            redraw();
        }
        return 0;
    case WM_CAPTURECHANGED:
    case WM_CANCELMODE:
    case WM_KILLFOCUS:
        if (h == app.gl && (msg != WM_CAPTURECHANGED || walker_locked()))
            walker_stop();
        if (app.drag)
            abort_pointer();
        if (msg != WM_CAPTURECHANGED)
            app.chorded = false;
        return 0;
    case WM_KEYUP:
        if (h == app.gl && walker_key((int)wp, false, GetTickCount64()))
            return 0;
        if (wp == VK_SHIFT || wp == VK_CONTROL || wp == 'S')
            pointer_modifiers();
        return 0;
    case WM_KEYDOWN:
        shortcut((int)wp, (lp & (1L << 30)) != 0);
        return 0;
    case WM_CHAR:
        if (((app.drag == 1 && app.tool != SELECT_TOOL) || app.chain || cad_length_entry() ||
             ((run_drawing() || site_sketch()) && app.sketch)) &&
            !keydown(VK_CONTROL) && !keydown(VK_MENU) && wp >= 32 && wp < 127 &&
            strchr("0123456789.'\"/ -mcMC", (int)wp) && (*app.typed || !strchr(" mMcC", (int)wp)) &&
            strlen(app.typed) < sizeof(app.typed) - 1) {
            size_t n = strlen(app.typed);
            app.typed[n] = (char)wp;
            app.typed[n + 1] = 0;
            status();
        }
        return 0;
    }
    return DefWindowProcW(h, msg, wp, lp);
}
static HFONT desktop_font(void) {
    return CreateFontW(-ui_px(14), 0, 0, 0, FW_NORMAL, FALSE, FALSE, FALSE, DEFAULT_CHARSET, 0, 0,
                       CLEARTYPE_QUALITY, 0, L"Segoe UI");
}
static BOOL CALLBACK replace_font(HWND h, LPARAM old) {
    if ((HFONT)SendMessageW(h, WM_GETFONT, 0, 0) == (HFONT)old)
        SendMessageW(h, WM_SETFONT, (WPARAM)app.font, FALSE);
    return TRUE;
}
static void resize_desktop(HWND h, int dpi, const RECT *suggested) {
    int old_dpi = ui_dpi();
    if (dpi < 96 || dpi > 768)
        return;
    bool sync = app.sync;
    app.sync = true;
    app.dpi = dpi;
    if (dpi != old_dpi && app.status) {
        HFONT font = desktop_font();
        if (font) {
            HFONT previous = app.font;
            app.font = font;
            if (previous) {
                EnumChildWindows(h, replace_font, (LPARAM)previous);
                DeleteObject(previous);
            }
        }
        int side = ui_px(30);
        SendMessageW(app.camera_bar, TB_SETBUTTONSIZE, 0, MAKELPARAM(side, side));
        SendMessageW(app.render_bar, TB_SETBUTTONSIZE, 0, MAKELPARAM(side, side));
        double ratio = (double)dpi / old_dpi;
        app.zoom = clamp(app.zoom * ratio, .002, 80);
        for (int i = 0; i < app.zoom_count; i++)
            app.zoom_history[i].scale = clamp(app.zoom_history[i].scale * ratio, .002, 80);
    }
    if (suggested)
        SetWindowPos(h, NULL, suggested->left, suggested->top, suggested->right - suggested->left,
                     suggested->bottom - suggested->top, SWP_NOACTIVATE | SWP_NOZORDER);
    app.sync = sync;
    if (app.status) {
        arrange_windows();
        position_measure();
        update_ui();
        RedrawWindow(h, NULL, NULL, RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN);
    }
}
static void controls(void) {
    app.dpi = window_dpi(app.main);
    app.font = desktop_font();
    HMENU menu = main_menu();
    if (!SetMenu(app.main, menu))
        DestroyMenu(menu);
    tools_init();
    app.render_bar = toolbar(0, render_buttons, COUNT(render_buttons));
    app.camera_bar = toolbar(0, camera_buttons, COUNT(camera_buttons));
    app.camera_title = child(L"STATIC", SS_CENTERIMAGE | SS_LEFTNOWORDWRAP | SS_NOPREFIX | SS_ENDELLIPSIS, 0);
    app.tab = child(WC_TABCONTROLW,
                    TCS_SINGLELINE | TCS_FOCUSNEVER | TCS_OWNERDRAWFIXED | TCS_FIXEDWIDTH | TCS_TOOLTIPS, TABS);
    app.view_list = child(L"BUTTON", BS_PUSHBUTTON, VIEW_TAB_PICKER);
    SetWindowTextW(app.view_list, L"\x25be");
    HWND tips =
        CreateWindowExW(0, TOOLTIPS_CLASSW, NULL, WS_POPUP | TTS_ALWAYSTIP, CW_USEDEFAULT, CW_USEDEFAULT,
                        CW_USEDEFAULT, CW_USEDEFAULT, app.main, NULL, app.instance, NULL);
    control_tip(tips, app.main, app.view_list, L"Open views");
    views_init();
    dock_init();
    app.canvas = child(L"ArchitectCanvas", WS_CLIPCHILDREN, 0);
    app.gl = child(L"ArchitectCanvas", WS_CLIPSIBLINGS, 0);
    ShowWindow(app.gl, SW_HIDE);
    app.status = child(STATUSCLASSNAMEW, CCS_NORESIZE | CCS_NOPARENTALIGN | CCS_NODIVIDER | SBARS_TOOLTIPS, 0);
    SetWindowSubclass(app.status, status_proc, 1, 0);
    theme_update();
    arrange_windows();
    refresh();
    fit_plan();
    DragAcceptFiles(app.main, TRUE);
    SetTimer(app.main, 1, 60000, NULL);
}
static void save_position(HWND h) {
    WINDOWPLACEMENT wp = {.length = sizeof wp};
    if (!GetWindowPlacement(h, &wp))
        return;
    RECT r = wp.rcNormalPosition;
    Json *place = put(app.prefs, "mainWindow", node(OBJECT));
    setnum(place, "x", r.left);
    setnum(place, "y", r.top);
    setnum(place, "width", r.right - r.left);
    setnum(place, "height", r.bottom - r.top);
    setnum(place, "dpi", ui_dpi());
    setbool(place, "maximized", wp.showCmd == SW_SHOWMAXIMIZED || (wp.flags & WPF_RESTORETOMAXIMIZED));
    preferences_save();
}
static LRESULT CALLBACK main_proc(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    switch (msg) {
    case WM_CREATE:
        app.main = h;
        controls();
        return 0;
    case WM_COPYDATA:
        return request_drawing((HWND)wp, (const COPYDATASTRUCT *)lp);
    case BAR_REARRANGE:
        arrange_windows();
        update_ui();
        return 0;
    case WORKSPACE_CLOSE:
        workspace_close((HWND)wp);
        return 0;
    case WM_INITMENUPOPUP:
        if (!HIWORD(lp) && main_menu_popup((HMENU)wp, shortcut_context()))
            return 0;
        break;
    case WM_SIZE:
        if (wp != SIZE_MINIMIZED)
            arrange_windows();
        return 0;
    case WM_DPICHANGED:
        resize_desktop(h, HIWORD(wp), (const RECT *)lp);
        return 0;
    case WM_GETMINMAXINFO: {
        int dpi = app.main ? ui_dpi() : window_dpi(h);
        POINT minimum = {MulDiv(MIN_DESKTOP_WIDTH, dpi, 96), MulDiv(MIN_DESKTOP_HEIGHT, dpi, 96)};
        MONITORINFO info = {.cbSize = sizeof info};
        if (GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &info)) {
            minimum.x = (LONG)fmin(minimum.x, info.rcWork.right - info.rcWork.left);
            minimum.y = (LONG)fmin(minimum.y, info.rcWork.bottom - info.rcWork.top);
        }
        ((MINMAXINFO *)lp)->ptMinTrackSize = minimum;
        return 0;
    }
    case WM_SETFOCUS:
        if (app.canvas)
            SetFocus(app.view == PLAN_VIEW ? app.canvas : app.gl);
        return 0;
    case WM_COMMAND: {
        int cmd = LOWORD(wp);
        if (app.sync)
            return 0;
        if (cmd >= SELECT_TOOL) {
            dispatch(cmd);
            return 0;
        }
        break;
    }
    case WM_DRAWITEM:
        if (lp && ((DRAWITEMSTRUCT *)lp)->hwndItem == app.tab) {
            draw_view_tab((DRAWITEMSTRUCT *)lp);
            return TRUE;
        }
        break;
    case WM_NOTIFY: {
        NMHDR *n = (NMHDR *)lp;
        if (view_tip(n) || tools_notify(n))
            return 0;
        if (app.sync)
            return 0;
        if (n->code == TCN_SELCHANGE) {
            if (n->hwndFrom == app.tab)
                view_select(TabCtrl_GetCurSel(app.tab));
            return 0;
        }
        break;
    }
    case WM_ENTERMENULOOP:
        walker_stop();
        break;
    case WM_MENUSELECT:
        if (!lp || (HIWORD(wp) & (MF_POPUP | MF_SEPARATOR | MF_SYSMENU)) ||
            !menu_help((HMENU)lp, LOWORD(wp), shortcut_context()))
            status();
        return 0;
    case WM_EXITMENULOOP:
        status();
        break;
    case WM_TIMER:
        if (wp == 10) {
            walker_tick(GetTickCount64());
            return 0;
        }
        if (wp == 8) {
            KillTimer(h, 8);
            preferences_save();
            return 0;
        }
        if (wp == 7) {
            preview_timer();
            return 0;
        }
        if (wp == 6) {
            solar_tick(GetTickCount64());
            return 0;
        }
        if (wp == 5) {
            vr_tick();
            return 0;
        }
        if (wp == 3) {
            walk_tick(GetTickCount64());
            return 0;
        }
        if (wp == 4) {
            recording_clock(GetTickCount64());
            return 0;
        }
        if (wp == 2) {
            nav_tick(GetTickCount64());
            return 0;
        }
        if (wp == 1 && !recovery_update(GetTickCount64(), false))
            SetWindowTextW(app.status, L"Auto Save could not finish. Save a copy of the plan.");
        return 0;
    case WM_ACTIVATEAPP:
        if (!wp)
            walker_stop();
        if (!wp)
            abort_pointer();
        if (!wp && !recovery_update(GetTickCount64(), true))
            SetWindowTextW(app.status, L"Auto Save could not finish. Save a copy of the plan.");
        break;
    case WM_DROPFILES: {
        wchar_t *path = file_buffer();
        HDROP drop0 = (HDROP)wp;
        bool valid = dropped_drawing(drop0, path);
        DragFinish(drop0);
        if (valid)
            open_path(path);
        else
            SetWindowTextW(app.status, L"Drop a .house, .plan, .json, .dxf, .dwg or .ifc drawing to open it.");
        free(path);
        return 0;
    }
    case WM_CLOSE:
        if (proceed()) {
            save_position(h);
            recovery_close(true);
            KillTimer(h, 1);
            recording_finish();
            tools_dispose();
            dock_dispose();
            views_dispose();
            release_gl();
            DestroyWindow(h);
        }
        return 0;
    case WM_DESTROY:
        clear_paint_hover();
        dispose_menu_icons();
        PostQuitMessage(0);
        return 0;
    }
    return DefWindowProcW(h, msg, wp, lp);
}

bool desktop_init(HINSTANCE instance, const wchar_t *window_class, const wchar_t *local,
                  const wchar_t *roaming) {
    app.instance = instance;
    app.side = app.grid = app.ghost = true;
    app.view = PLAN_VIEW;
    app.tool = SELECT_TOOL;
    app.zoom = 1;
    INITCOMMONCONTROLSEX init = {sizeof init, ICC_WIN95_CLASSES | ICC_DATE_CLASSES};
    InitCommonControlsEx(&init);
    size_t size = 0;
    const char *raw = resource(101, &size);
    app.lib.data = parse(raw, size);
    app.lib.models = resource(102, &app.lib.bytes);
    app.roaming[0] = 0;
    if (roaming && wcslen(roaming) < COUNT(app.roaming))
        wcscpy(app.roaming, roaming);
    recovery_init(local, roaming);
    preferences_init(local);
    if (!app.lib.data || !app.lib.models ||
        (!load_doc(&app.doc, default_plan()) &&
         !load_doc(&app.doc, copy(get(at(get(app.lib.data, "templates"), 0), "plan"))))) {
        return false;
    }
    preferences_apply();
    app.recovery_revision = UINT64_MAX;
    Json *levels = get(plan(), "levels");
    EACH (levels, i)
        if (is(at(levels, i), "kind", "floor")) {
            app.level = i;
            break;
        }
    WNDCLASSW cls = {0};
    cls.hInstance = instance;
    cls.hCursor = LoadCursorW(NULL, IDC_ARROW);
    cls.lpszClassName = L"ArchitectCanvas";
    cls.style = CS_DBLCLKS | CS_OWNDC;
    cls.lpfnWndProc = canvas_proc;
    if (!RegisterClassW(&cls))
        return false;
    cls.lpszClassName = window_class;
    cls.lpfnWndProc = main_proc;
    cls.style = 0;
    cls.hbrBackground = GetSysColorBrush(COLOR_BTNFACE);
    cls.hIcon = LoadIconW(NULL, IDI_APPLICATION);
    if (!RegisterClassW(&cls))
        return false;
    return true;
}
void desktop_start(const wchar_t *path) {
    bool opened = *path && open_path(path);
    if (!opened && is(app.prefs, "startup", "last")) {
        wchar_t *last = file_buffer();
        wide(last, PATH_CHARS, str(at(get(app.prefs, "recentFiles"), 0)));
        if (*last && _wcsicmp(last, path) && GetFileAttributesW(last) != INVALID_FILE_ATTRIBUTES)
            open_path(last);
        free(last);
    }
    recovery_dialog(true);
}
void desktop_requests(void) {
    wchar_t *path;
    while (IsWindowEnabled(app.main) && !GetCapture() && (path = next_drawing()) != NULL) {
        if (_wcsicmp(path, app.path))
            open_path(path);
        free(path);
    }
}
bool desktop_input(MSG *m) {
    HWND sun = study_running() ? GetDlgItem(app.main, SUN_STUDY) : NULL;
    if (sun && (m->hwnd == sun || IsChild(sun, m->hwnd))) {
        if (m->message == WM_KEYDOWN && m->wParam == VK_ESCAPE) {
            SendMessageW(sun, WM_CLOSE, 0, 0);
            return true;
        }
        return IsDialogMessageW(sun, m) != FALSE;
    }
    if (app.tab && m->message == WM_KEYDOWN && m->wParam == VK_ESCAPE && GetCapture() == app.tab) {
        SendMessageW(app.tab, WM_CANCELMODE, 0, 0);
        return true;
    }
    HWND prior = m->message == WM_KEYDOWN ? GetFocus() : NULL;
    if (materials_input(m) || measure_input(m) || system_key(m) || tools_input(m) || workspace_input(m) ||
        dock_input(m)) {
        if (m->message == WM_KEYDOWN && prior != GetFocus())
            workspace_focus(GetFocus());
        return true;
    }
    if (m->message == WM_KEYDOWN && m->hwnd != app.canvas && m->hwnd != app.gl) {
        if (m->wParam == VK_ESCAPE) {
            SetFocus(app.view == PLAN_VIEW ? app.canvas : app.gl);
            return true;
        }
        if (m->wParam != VK_RETURN) {
            shortcut((int)m->wParam, (m->lParam & (1L << 30)) != 0);
            return true;
        }
    }
    return false;
}
void desktop_dispose(void) {
    clear_walk_world();
    wchar_t *path;
    while ((path = next_drawing()) != NULL)
        free(path);
    free_faces(&app.faces);
    render_reset();
    dispose_plots();
    clear_plant_models();
    reset_plant_search();
    clear_room_references();
    clear_plan_pictures();
    release_doc(&app.doc);
    reset_variant();
    reset_tool_history();
    clear_camera();
    drop(app.prefs);
    theme_dispose();
    drop(app.templates);
    drop(app.catalog);
    drop(app.lib.data);
    drop(app.preview_member);
    clear_clipboard();
    drop(app.draft_path);
    drop(app.cad_points);
    DeleteObject(app.font);
}
