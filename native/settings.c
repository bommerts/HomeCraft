#include "desktop.h"

/* Preferences and templates belong to this Windows account. The saved plan
   never contains recent paths, custom hotkeys or machine preferences. */
static Json *read_local(const wchar_t *path, DWORD limit) {
    WIN32_FILE_ATTRIBUTE_DATA info;
    if (*path && GetFileAttributesExW(path, GetFileExInfoStandard, &info) && !info.nFileSizeHigh &&
        info.nFileSizeLow <= limit) {
        Json *j = read_plan(path);
        if (j && j->kind == OBJECT)
            return j;
        drop(j);
    }
    return node(OBJECT);
}
bool save_bounded_json(const wchar_t *path, Json *data, size_t limit) {
    char *bytes = encode(data);
    bool ok = bytes && strlen(bytes) <= limit && (!*path || save_bytes(path, bytes));
    free(bytes);
    return ok;
}
bool catalog_save(void) {
    return save_bounded_json(app.catalog_path, app.catalog, 16u * 1024u * 1024u);
}
static bool in_preferences;
bool preferences_save(void) {
    if (in_preferences)
        return true;
    return save_bounded_json(app.preferences_path, app.prefs, 1024 * 1024);
}
void preferences_init(const wchar_t *dir) {
    app.preferences_path[0] = app.templates_path[0] = app.catalog_path[0] = 0;
    if (dir && *dir && wcslen(dir) < COUNT(app.preferences_path) - 45) {
        swprintf(app.preferences_path, COUNT(app.preferences_path), L"%ls\\OpenArchitect-settings.json", dir);
        swprintf(app.catalog_path, COUNT(app.catalog_path), L"%ls\\OpenArchitect-materials.json", dir);
        swprintf(app.templates_path, COUNT(app.templates_path), L"%ls\\OpenArchitect-templates.json", dir);
    }
    drop(app.prefs);
    drop(app.templates);
    drop(app.catalog);
    app.catalog = read_local(app.catalog_path, 16u * 1024u * 1024u);
    normalize_materials(app.catalog);
    app.prefs = read_local(app.preferences_path, 1024 * 1024);
    app.templates = read_local(app.templates_path, LIMIT);
    Json *recent = get(app.prefs, "recentFiles");
    if (!recent || recent->kind != ARRAY)
        put(app.prefs, "recentFiles", node(ARRAY));
    else
        for (int i = count(recent) - 1; i >= 0; i--)
            if (i >= 10 || !*str(at(recent, i)))
                remove_at(recent, i);
    if (!ensure(app.templates, "items", ARRAY))
        put(app.templates, "items", node(ARRAY));
    migrate_templates();
}
static void display_preferences(void) {
    app.grid = option(app.prefs, "showGrid", true);
    app.side = option(app.prefs, "showSidebar", true);
    app.crosshairs = option(app.prefs, "crosshairs", true);
    app.thin_lines = !option(app.prefs, "showLineWeights", true);
    app.monochrome = flag(app.prefs, "monochrome");
    app.ghost = flag(app.prefs, "showBelow");
    app.above = flag(app.prefs, "showAbove");
}
void preferences_apply(void) {
    display_preferences();
    history_limit(&app.doc, option(app.prefs, "undoEnabled", true)
                                ? (int)clamp(number(app.prefs, "maxUndos", 50), 1, STEPS)
                                : 0);
}
void preferences_recent(const wchar_t *path) {
    if (!path || !*path || !app.prefs || wcslen(path) >= 32768)
        return;
    int n = WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, path, -1, NULL, 0, NULL, NULL);
    if (!n)
        return;
    char *file = resize(NULL, (size_t)n);
    WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, path, -1, file, n, NULL, NULL);
    Json *old = get(app.prefs, "recentFiles"), *recent = node(ARRAY);
    push(recent, string_value(file));
    free(file);
    wchar_t *other = file_buffer();
    EACH (old, i) {
        wide(other, PATH_CHARS, str(at(old, i)));
        if (*other && CompareStringOrdinal(path, -1, other, -1, TRUE) != CSTR_EQUAL)
            push(recent, copy(at(old, i)));
        if (count(recent) >= 10)
            break;
    }
    free(other);
    put(app.prefs, "recentFiles", recent);
    preferences_save();
}
static bool standard_wall(Json *w) {
    return (!*text(w, "kind") || is(w, "kind", "wall")) && !flag(w, "foundationAuto");
}
static Json *ceiling(Faces *f, int room) {
    return room >= 0 && room < f->n ? get(f->room[room].tag, "ceiling") : NULL;
}
static double ceiling_height(Json *c) {
    return option(c, "adjustWalls", true) && !is(c, "type", "none") ? num(c, "height") : 0;
}
int reset_defaults(Json *p, const char *level, bool heights, bool directives, bool wall_heights,
                   bool dimension_text) {
    int n = 0;
    Json *walls = get(p, "walls"), *levels = get(p, "levels");
    EACH (levels, i) {
        Json *l = at(levels, i);
        if (level && !is(l, "id", level))
            continue;
        Faces faces = {0};
        if (heights || wall_heights)
            faces = detect(p, id(l));
        EACH (walls, j) {
            Json *w = at(walls, j);
            if (!is(w, "levelId", id(l)))
                continue;
            if (directives && get(w, "roof")) {
                unset(w, "roof");
                n++;
            }
            if ((!heights && !wall_heights) || !standard_wall(w))
                continue;
            double target = num(l, "height"), h = num(w, "height");
            bool reset = wall_heights;
            for (int k = 0; k < faces.edges; k++) {
                Stretch *e = &faces.edge[k];
                if (e->wall != w)
                    continue;
                Json *left = ceiling(&faces, e->left), *right = ceiling(&faces, e->right);
                if (heights) {
                    if ((option(left, "adjustWalls", true) && get(left, "height") &&
                         fabs(num(left, "height") - h) <= .001) ||
                        (option(right, "adjustWalls", true) && get(right, "height") &&
                         fabs(num(right, "height") - h) <= .001))
                        reset = true;
                } else
                    target = fmax(target, fmax(ceiling_height(left), ceiling_height(right)));
            }
            if (reset && (fabs(target - h) > 1e-6 || (wall_heights && get(w, "heightB")))) {
                setnum(w, "height", target);
                if (wall_heights)
                    unset(w, "heightB");
                n++;
            }
        }
        if (heights)
            for (int k = 0; k < faces.n; k++) {
                Json *c = ceiling(&faces, k);
                if (!get(c, "height") || get(c, "height")->kind != NUMBER)
                    continue;
                unset(c, "height");
                if (!count(c) || (count(c) == 1 && is(c, "type", "flat")))
                    unset(faces.room[k].tag, "ceiling");
                n++;
            }
        free_faces(&faces);
    }
    if (dimension_text) {
        Json *a = get(p, "dimensions");
        EACH (a, i)
            if (get(at(a, i), "textOverride") && get(at(a, i), "textOverride")->kind == STRING) {
                unset(at(a, i), "textOverride");
                n++;
            }
    }
    return n;
}
static void reset_objects(void) {
    const Setting options[] = {
        {L"Reset", "all", L"All floors", CHECK_BOX},
        {L"Reset", "heights", L"Room ceiling heights", CHECK_BOX},
        {L"Reset", "roof", L"Roof directives in walls", CHECK_BOX},
        {L"Reset", "walls", L"Wall heights at both ends", CHECK_BOX},
        {L"Reset", "dims", L"Dimension text (all floors)", CHECK_BOX},
        {L"Reset", "_level", L"Current floor", READ_FIELD, 0, 0, 0, text(floor_data(), "name")}};
    static bool previous[5];
    Json *values = node(OBJECT);
    for (int i = 0; i < COUNT(previous); i++)
        setbool(values, options[i].path, previous[i]);
    Inspector ui = {L"Reset to Defaults", values, options, COUNT(options)};
    if (inspect_settings(&ui)) {
        bool any = false;
        for (int i = 0; i < COUNT(previous); i++) {
            previous[i] = flag(values, options[i].path);
            if (i && previous[i])
                any = true;
        }
        if (any) {
            int n = reset_defaults(plan(), flag(values, "all") ? NULL : level_id(), flag(values, "heights"),
                                   flag(values, "roof"), flag(values, "walls"), flag(values, "dims"));
            if (n) {
                snprintf(app.action, sizeof app.action, "Reset to Defaults (%d setting%s)", n,
                         n == 1 ? "" : "s");
                changed(true);
            } else
                notice(L"The selected items already use their defaults.");
        }
    }
    drop(values);
}
static void history(void) {
    Json *rows = node(ARRAY);
    for (int i = 0; i <= app.doc.last; i++) {
        Snapshot *snap = &app.doc.history[i];
        char label[256];
        snprintf(label, sizeof label, "%s%d. %s  %s%s", i == app.doc.current ? "Current: " : "", i,
                 snap->time_label, snap->label, snap->revision == app.doc.saved ? " (saved)" : "");
        list_row(rows, label,
                 i <= app.doc.current
                     ? "Return to this step. You can still redo later steps until you edit the plan."
                     : "Redo through this step.");
    }
    int pos = choose_item(NULL, L"Undo History", rows, app.doc.current, L"Go to Step");
    drop(rows);
    if (pos >= 0 && pos != app.doc.current) {
        cancel_drag();
        if (travel(&app.doc, pos - app.doc.current)) {
            select_one(NULL);
            refresh();
        }
    }
}
typedef struct {
    Json *templates[2];
    uint64_t footprint;
} PreferenceDraft;

static void preview_preferences(HWND h, Json *changes, void *data) {
    PreferenceDraft *draft = data;
    template_preferences_edit(h, changes, draft->templates);
    bool preset = flag(changes, "_darkDrawing") || flag(changes, "_resetDrawing");
    if (preset) {
        drawing_preset(app.prefs, flag(changes, "_darkDrawing"));
        for (int i = count(changes) - 1; i >= 0; i--)
            if (!strncmp(at(changes, i)->key, "viewColors.", 11))
                remove_at(changes, i);
        const char *fields[] = {"planBackground",
                                "selectionLine",
                                "selectionLineOpacity",
                                "selectionFill",
                                "selectionFillOpacity",
                                "handleFill",
                                "secondaryHandleFill",
                                "selectedEdgeHandleFill",
                                "referenceGrid",
                                "referenceGridMajor",
                                "reference",
                                "snap",
                                "extension",
                                "crosshair"};
        for (int i = 0; i < COUNT(fields); i++) {
            char path[80];
            snprintf(path, sizeof path, "viewColors.%s", fields[i]);
            refresh_inspector_field(h, path);
        }
    }
    uint64_t stamp = json_stamp(0, changes);
    if (!draft->footprint) {
        draft->footprint = stamp;
        return;
    }
    if (!preset && stamp == draft->footprint)
        return;
    draft->footprint = stamp;
    bool mode = is(app.prefs, "toolbarMode", "dropdown");
    bool theme =
        get(changes, "interfaceTheme") && !is(app.prefs, "interfaceTheme", text(changes, "interfaceTheme"));
    EACH (changes, i) {
        Json *item = at(changes, i);
        if (item->key[0] != '_')
            assign_property(app.prefs, item->key, copy(item));
    }
    if (get(changes, "_buttonSize"))
        setnum(app.prefs, "toolbarButtonSize", atoi(text(changes, "_buttonSize")));
    if (mode != is(app.prefs, "toolbarMode", "dropdown")) {
        Json *layout = dock_layout(get(app.prefs, "sideWindows"));
        dock_show(layout, P_PALETTE, mode);
        put(app.prefs, "sideWindows", layout);
    }
    if (theme) {
        theme_update();
        theme_apply(h);
    }
    display_preferences();
    app.rebuild = true;
    arrange_windows();
    update_ui();
    redraw();
}
static void reset_preferences(void) {
    reset_dialog_memory();
    Json *favorites = copy(property(app.prefs, "libraryBrowser.favorites"));
    for (int i = count(app.prefs) - 1; i >= 0; i--) {
        const char *key = at(app.prefs, i)->key;
        if (!SAME(key, "recentFiles") && !SAME(key, "mainWindow") && !SAME(key, "estimatingMasterList"))
            remove_at(app.prefs, i);
    }
    if (favorites)
        assign_property(app.prefs, "libraryBrowser.favorites", favorites);
    setstr(app.prefs, "newPlanUnits", "imperial");
    sync_plan_display();
    dock_init();
}
static void preferences(void) {
    if (in_preferences)
        return;
    Json *sizes = toolbar_sizes();
    Json *imperial = node(ARRAY), *metric = node(ARRAY);
    Json *templates[] = {get(app.lib.data, "templates"), get(app.templates, "items")};
    for (int i = 0; i < COUNT(templates); i++)
        EACH (templates[i], j) {
            Json *entry = at(templates[i], j), *p = get(entry, "plan");
            if (!p || flag(entry, "defaultsOnly"))
                continue;
            Json *list = metric_plan(p) ? metric : imperial;
            setstr(list_row(list, text(entry, "name"), NULL), "id", id(entry));
        }
    const Setting f[] = {
        {L"Appearance", "contextMenus", L"Contextual menus", CHOICE, 0, 0, 0,
         "show=Show Contextual Menus|twice=Click Twice to Display|off=Do Not Show"},
        {L"Appearance", "wallFill", L"Wall fill in plan", CHOICE, 0, 0, 0,
         "none=Layer lines only|solid=Solid fill"},
        {L"Appearance", "monochrome", L"Grayscale plan", CHECK_BOX},
        {L"Appearance", "showLineWeights", L"Show line weights", CHECK_BOX, 1},
        {L"Appearance", "showToolbars", L"Show toolbars", CHECK_BOX, 1},
        {L"Appearance", "menuShowIcons", L"Show icons in menus", CHECK_BOX, 1},
        {L"Appearance", "showStatusBar", L"Show status bar", CHECK_BOX, 1},
        {L"Appearance", "showSidebar", L"Show side windows", CHECK_BOX, 1},
        {L"Toolbars", "toolbarMode", L"Child tools", CHOICE, 0, 0, 0,
         "palette=Child Tool Palette|dropdown=Drop Down"},
        {L"Toolbars", "_buttonSize", L"Toolbar button size", CHOICE, 1, 0, 0, NULL, sizes},
        {L"Dimensions", "temporaryDimensions", L"Show temporary dimensions", CHECK_BOX, 1},
        {L"Dimensions", "dimSeparationSnaps", L"Dimension line separation snaps", CHECK_BOX, 1},
        {L"Colors", "interfaceTheme", L"Interface theme", CHOICE, 0, 0, 0,
         "system=Use System|light=Force Light|dark=Force Dark"},
        {L"Colors", "_darkDrawing", L"Plan background", ACTION_FIELD, 0, 0, 0, "Use dark plan colors"},
        {L"Colors", "_resetDrawing", L"Drawing colors", ACTION_FIELD, 0, 0, 0, "Reset view colors"},
        {L"Colors", "viewColors.planBackground", L"Plan background", HEX_COLOR, 0, 0, 0, "#ffffff"},
        {L"Colors", "viewColors.selectionLine", L"Selection line", HEX_COLOR, 0, 0, 0, "#0a64ff"},
        {L"Colors", "viewColors.selectionLineOpacity", L"Selection line opacity (%)", INTEGER, 100, 0, 100},
        {L"Colors", "viewColors.selectionFill", L"Selection fill", HEX_COLOR, 0, 0, 0, "#0a64ff"},
        {L"Colors", "viewColors.selectionFillOpacity", L"Selection fill opacity (%)", INTEGER, 12, 0, 100},
        {L"Colors", "viewColors.handleFill", L"Handle fill", HEX_COLOR, 0, 0, 0, "#ffffff"},
        {L"Colors", "viewColors.secondaryHandleFill", L"Secondary handle", HEX_COLOR, 0, 0, 0, "#00b050"},
        {L"Colors", "viewColors.selectedEdgeHandleFill", L"Selected edge handle", HEX_COLOR, 0, 0, 0,
         "#ff8c00"},
        {L"Colors", "viewColors.referenceGrid", L"Reference grid", HEX_COLOR, 0, 0, 0, "#e6e6e6"},
        {L"Colors", "viewColors.referenceGridMajor", L"Major grid", HEX_COLOR, 0, 0, 0, "#d0d0d0"},
        {L"Colors", "viewColors.reference", L"Reference display", HEX_COLOR, 0, 0, 0, "#e05050"},
        {L"Colors", "viewColors.snap", L"Snap indicators", HEX_COLOR, 0, 0, 0, "#ff00ff"},
        {L"Colors", "viewColors.extension", L"Extension lines", HEX_COLOR, 0, 0, 0, "#1e78ff"},
        {L"Colors", "viewColors.crosshair", L"Crosshairs", HEX_COLOR, 0, 0, 0, "#3c78ff"},
        {L"Dialogs/Side Windows", "dialogMemory", L"Remember size and position", CHOICE, 0, 0, 0,
         "always=Always|session=Per Session|never=Never"},
        {L"Dialogs/Side Windows", "dialogLastPanel", L"Reopen last panel visited", CHECK_BOX},
        {L"Dialogs/Side Windows", "dialogPreview", L"Dialog previews", CHOICE, 0, 0, 0,
         "standard=Standard|vector=Vector View"},
        {L"Library Browser", "doorWindowLibrary.sumSimilar", L"Group matching doors and windows", CHECK_BOX, 1},
        {L"New Plans", "newPlanUnits", L"New plan units", CHOICE, 0, 0, 0, "imperial=U.S. units|metric=Metric"},
        {L"New Plans", "defaultTemplate", L"U.S. template", CHOICE, 0, 0, 0, NULL, imperial},
        {L"New Plans", "defaultMetricTemplate", L"Metric template", CHOICE, 0, 0, 0, NULL, metric},
        {L"New Plans", "templates.useMyDefaults", L"Apply My Defaults", CHECK_BOX, 1},
        {L"New Plans", "_browseUS", L"U.S. template file", ACTION_FIELD, 0, 0, 0, "Browse..."},
        {L"New Plans", "_browseMetric", L"Metric template file", ACTION_FIELD, 0, 0, 0, "Browse..."},
        {L"My Defaults", "_savedDefaults", L"Saved defaults", READ_FIELD},
        {L"My Defaults", "_importMine", L"Import My Defaults", ACTION_FIELD, 0, 0, 0, "Import..."},
        {L"My Defaults", "_exportMine", L"Export My Defaults", ACTION_FIELD, 0, 0, 0, "Export..."},
        {L"My Defaults", "_forgetMine", L"Forget My Defaults", ACTION_FIELD, 0, 0, 0, "Forget..."},
        {L"General", "startup", L"When the program starts", CHOICE, 0, 0, 0,
         "new=Open New Plan|last=Open Last Plan"},
        {L"General", "undoEnabled", L"Enable Undo", CHECK_BOX, 1},
        {L"General", "maxUndos", L"Maximum Undos", INTEGER, 50, 1, STEPS},
        {L"General", "_historyNote", L"Undo history", READ_FIELD, 0, 0, 0,
         "Turning Undo off clears all saved steps."},
        {L"File Management", "autosave", L"Save recovery copy", CHECK_BOX, 1},
        {L"File Management", "recoveryMinutes", L"Auto Save every (minutes)", INTEGER, 10, 1, 120},
        {L"File Management", "autoArchive", L"Auto Archive Files", CHOICE, 0, 0, 0,
         "previous=Previous Save|daily=Daily|hourly=Hourly|off=Off"},
        {L"File Management", "autoArchiveWarning", L"Auto Archive Warning", CHECK_BOX, 1},
        {L"File Management", "autoArchiveMax", L"Dated backups per plan", INTEGER, 30, 1, 999},
        {L"File Management", "_saveLimit", L"Shared archive limit", READ_FIELD, 0, 0, 0, "512 files or 512 MB"},
        {L"File Management", "_recoveryLimit", L"Recovery limit", READ_FIELD, 0, 0, 0, "30 plans or 256 MB"},
        {L"Coordinate System", "showGrid", L"Show grid", CHECK_BOX, 1},
        {L"Coordinate System", "displayGrid", L"Drawing grid size", POSITIVE,
         units(plan()) >= MM ? 1000. / 25.4 : 48, .01, 12000},
        {L"Coordinate System", "axesFixed", L"Fixed axes", CHECK_BOX},
        {L"Coordinate System", "axesFloating", L"Floating axes", CHECK_BOX, 1},
        {L"Coordinate System", "axesOrigin", L"Origin", CHECK_BOX},
        {L"Coordinate System", "showBelow", L"Show reference floor", CHECK_BOX},
        {L"Coordinate System", "showAbove", L"Also show floor above in plan", CHECK_BOX},
        {L"Edit", "crosshairs", L"Crosshairs", CHECK_BOX, 1},
        {L"Edit", "hotkeyPreset", L"Keyboard shortcuts", CHOICE, 0, 0, 0,
         "default=Default|classic=Classic Open Architect keys"},
        {L"Edit", "crosshairSize", L"Crosshair size (%)", INTEGER, 100, 1, 100},
        {L"Edit", "handleSize", L"Edit handle size", INTEGER, 4, 1, 12},
        {L"Edit", "startEndIndicators", L"Start and end indicators", CHECK_BOX, 1},
        {L"Edit", "marquee", L"Marquee select", CHOICE, 0, 0, 0,
         "contained=Select Contained|intersected=Select Intersected|center=Select Center"},
        {L"Snap Properties", "gridSnaps", L"Grid snaps", CHECK_BOX, 1},
        {L"Snap Properties", "grid", L"Snap grid size", POSITIVE, units(plan()) >= MM ? 10. / 25.4 : 1, .001,
         12000},
        {L"Snap Properties", "angleSnaps", L"Angle snaps", CHECK_BOX, 1},
        {L"Snap Properties", "angleStep", L"Angle increment (degrees)", ANGLE_VALUE, 15, .01, 180},
        {L"Snap Properties", "objectSnaps", L"Object snaps", CHECK_BOX, 1},
        {L"Snap Properties", "stopWhenConnected", L"Stop when connected", CHECK_BOX, 1},
        {L"Snap Properties", "snapRadius", L"Snap distance (pixels)", INTEGER, 12, 1, 80},
        {L"Snap Properties", "scrollDistance", L"Arrow-key pan distance", POSITIVE,
         units(plan()) >= MM ? 300. / 25.4 : 12, .001, 12000},
        {L"Object snaps", "ends", L"Endpoints", CHECK_BOX, 1},
        {L"Object snaps", "midpoints", L"Midpoints", CHECK_BOX, 1},
        {L"Object snaps", "nearest", L"Nearest on line", CHECK_BOX, 1},
        {L"Object snaps", "intersections", L"Intersections", CHECK_BOX, 1},
        {L"Object snaps", "centers", L"Centers", CHECK_BOX, 1},
        {L"Object snaps", "perpendicular", L"Perpendicular", CHECK_BOX, 1},
        {L"Object snaps", "quadrants", L"Circle quadrants", CHECK_BOX, 1},
        {L"Object snaps", "showSnap", L"Show snap marker", CHECK_BOX, 1},
        {L"Render", "lighting.autoOn", L"Interior lights in walk and night views", CHECK_BOX, 1},
        {L"Render", "lighting.brightness", L"Brightness multiplier", REAL_VALUE, 1, 0, 10},
        {L"Render", "lighting.maxLights", L"Automatic light limit", INTEGER, 12, 0, 64},
        {L"Reset Options", "_resetDialogs", L"Reset dialog positions", CHECK_BOX},
        {L"Reset Options", "_resetPrefs", L"Reset preferences", CHECK_BOX},
        {L"Reset Options", "_resetHint", L"Kept after reset", READ_FIELD, 0, 0, 0,
         "Recent files, favorites, master prices, templates and catalogs"}};
    bool autosave = option(app.prefs, "autosave", true);
    Json *before = app.prefs;
    app.prefs = copy(before);
    char pixels[24];
    snprintf(pixels, sizeof pixels, "%.0f", clamp(number(before, "toolbarButtonSize", 20), 16, 40));
    setstr(app.prefs, "_buttonSize", pixels);
    PreferenceDraft draft = {.templates = {imperial, metric}};
    Inspector ui = {L"Preferences", app.prefs, f, COUNT(f),
                    .help = L"Preferences apply to the program across plans. You can preview changes such as "
                            L"the interface colors and toolbar layout while this dialog is open."};
    ui.on_edit = preview_preferences;
    ui.context = &draft;
    template_preferences_begin();
    in_preferences = true;
    bool accepted = inspect_settings(&ui);
    if (!template_preferences_end(accepted)) {
        accepted = false;
        notice(L"The template library could not be saved. Preferences were left unchanged.");
    }
    if (!accepted) {
        drop(app.prefs);
        app.prefs = before;
    } else {
        drop(before);
        if (flag(app.prefs, "_resetDialogs"))
            reset_dialog_memory();
        if (flag(app.prefs, "_resetPrefs") &&
            native_prompt(app.main,
                          L"Reset the application preferences? Recent plans, favorites, templates, catalogs "
                          L"and master prices will be kept.",
                          L"Preferences", MB_ICONQUESTION | MB_YESNO | MB_DEFBUTTON2) == IDYES)
            reset_preferences();
        unset(app.prefs, "_savedDefaults");
        unset(app.prefs, "_buttonSize");
        unset(app.prefs, "_colorPreset");
        unset(app.prefs, "_resetDialogs");
        unset(app.prefs, "_resetPrefs");
        if (autosave && !option(app.prefs, "autosave", true))
            recovery_close(true);
    }
    in_preferences = false;
    preferences_apply();
    theme_update();
    browser_refresh(P_HISTORY, true);
    view_refresh();
    app.rebuild = true;
    if (accepted && !preferences_save())
        notice(L"Preferences are in use for this session. Windows could not save them.");
    arrange_windows();
    update_ui();
    redraw();
    drop(sizes);
    drop(imperial);
    drop(metric);
}
static const char units_options[] = "ft-in=Feet and inches|in=Inches|mm=Millimeters|cm=Centimeters|m=Meters";
enum { ELECTRICAL_SLOTS = 16 };
typedef struct {
    char paths[ELECTRICAL_SLOTS][96];
    wchar_t labels[ELECTRICAL_SLOTS][128];
    Json *lists[ELECTRICAL_SLOTS], *working;
} DeviceChoices;
static int device_fields(Setting *out, DeviceChoices *choices, Json *cfg) {
    Json *slots = property(app.lib.data, "electrical.slots"), *items = get(app.lib.data, "items");
    int n = 0;
    choices->working = cfg ? copy(cfg) : copy(property(app.lib.data, "electrical.defaults"));
    EACH (slots, i) {
        if (i >= ELECTRICAL_SLOTS)
            break;
        const char *slot = str(at(at(slots, i), 0)), *name = str(at(at(slots, i), 1));
        Json *list = choices->lists[i] = node(ARRAY);
        EACH (items, j) {
            Json *it = at(items, j);
            if (device_fits_slot(it, slot))
                setstr(list_row(list, text(it, "name"), text(it, "category")), "id", id(it));
        }
        snprintf(choices->paths[i], sizeof choices->paths[i], "electrical.library.%s", slot);
        wide(choices->labels[i], COUNT(choices->labels[i]), name);
        out[n++] = (Setting){!strncmp(slot, "light", 5) ? L"Light fixtures" : L"Outlets and switches",
                             choices->paths[i],
                             choices->labels[i],
                             CHOICE,
                             0,
                             0,
                             0,
                             NULL,
                             list};
    }
    out[n++] = (Setting){L"Light fixtures", "_resetElectrical", L"Reset all device defaults", CHECK_BOX};
    return n;
}
static void free_device_choices(DeviceChoices *choices) {
    drop(choices->working);
    for (int i = 0; i < ELECTRICAL_SLOTS; i++)
        drop(choices->lists[i]);
}
static bool editable_device(Json *it) {
    return is(get(it, "electrical"), "kind", "switch") || count(get(it, "lights")) > 0;
}
static void edit_device_default(HWND owner, Json *cfg, const char *slot) {
    Json *it = get(get(app.lib.data, "items"), text(get(cfg, "library"), slot));
    if (!device_fits_slot(it, slot) || !editable_device(it))
        return;
    Json *draft = node(OBJECT);
    setstr(draft, "catalogId", id(it));
    const char *dims[] = {"width", "depth", "height", "elevation"};
    for (int i = 0; i < COUNT(dims); i++)
        setnum(draft, dims[i], num(it, dims[i]));
    Json *props = ensure(draft, "props", OBJECT);
    merge_fields(props, get(it, "defaultProps"));
    merge_fields(props, get(get(cfg, "libraryProps"), slot));
    const Setting f[] = {{L"Default device", "_item", L"Library object", READ_FIELD, 0, 0, 0, text(it, "name")},
                         {L"Default device", "autoType", L"Automatic switch type", CHECK_BOX, 1}};
    Inspector ui = {L"Electrical Device Defaults", props, f, COUNT(f), owner};
    bool sw = is(get(it, "electrical"), "kind", "switch");
    if (sw ? inspect_settings(&ui) : light_device_defaults(owner, draft))
        select_device_default(cfg, slot, it, props);
    drop(draft);
}

typedef struct {
    HWND h, grid;
    Json *cfg, *selected;
    const char *slot;
    Json **rows;
    int n;
    bool busy;
    SpecPreview preview;
    DialogLayout layout;
} DeviceTable;

static void device_columns(DeviceTable *d) {
    const wchar_t *names[] = {d->slot ? L"Category" : L"Tool", L"Library object"};
    const int weights[] = {4, 6};
    fit_report_columns(d->grid, names, weights, COUNT(weights));
}
static Json *slot_item(DeviceTable *d, int i) {
    if (i < 0 || i >= d->n)
        return NULL;
    return d->slot ? d->rows[i]
                   : get(get(app.lib.data, "items"), text(get(d->cfg, "library"), str(at(d->rows[i], 0))));
}
static void device_selection(DeviceTable *d) {
    int i = ListView_GetNextItem(d->grid, -1, LVNI_SELECTED);
    Json *it = d->selected = slot_item(d, i);
    EnableWindow(GetDlgItem(d->h, 12), i >= 0);
    EnableWindow(GetDlgItem(d->h, 13), editable_device(it));
    EnableWindow(GetDlgItem(d->h, 14), i >= 0);
    EnableWindow(GetDlgItem(d->h, IDOK), !d->slot || it != NULL);
    preview_dispose(&d->preview);
    wchar_t name[256] = L"", info[512] = L"";
    if (it) {
        wide(name, COUNT(name), text(it, "name"));
        wide(info, COUNT(info), text(get(it, "electrical"), "description"));
        preview_asset(&d->preview, it, LIB_OBJECT);
    } else if (!d->n)
        wcscpy(info, L"No compatible objects match. Try another search.");
    SetDlgItemTextW(d->h, 16, name);
    SetDlgItemTextW(d->h, 17, info);
    InvalidateRect(GetDlgItem(d->h, 15), NULL, FALSE);
}
static int order_devices(const void *a, const void *b) {
    Json *x = *(Json *const *)a, *y = *(Json *const *)b;
    int c = _stricmp(text(x, "category"), text(y, "category"));
    return c ? c : _stricmp(text(x, "name"), text(y, "name"));
}
static void device_fill(DeviceTable *d, int focus) {
    HWND grid = d->grid;
    d->busy = true;
    d->n = 0;
    SendMessageW(grid, WM_SETREDRAW, FALSE, 0);
    ListView_DeleteAllItems(grid);
    if (d->slot) {
        Json *items = get(app.lib.data, "items");
        wchar_t query[256];
        GetDlgItemTextW(d->h, 11, query, COUNT(query));
        EACH (items, i) {
            Json *it = at(items, i);
            if (!device_fits_slot(it, d->slot))
                continue;
            char path[1024];
            if (!*query || (library_path(it, LIB_OBJECT, path) && library_match(it, LIB_OBJECT, path, query)))
                d->rows[d->n++] = it;
        }
        if (d->n > 1)
            qsort(d->rows, d->n, sizeof *d->rows, order_devices);
    } else {
        Json *slots = property(app.lib.data, "electrical.slots");
        EACH (slots, i)
            d->rows[d->n++] = at(slots, i);
    }
    for (int i = 0; i < d->n; i++) {
        Json *it = slot_item(d, i);
        wchar_t group[256], name[256];
        wide(group, COUNT(group), d->slot ? text(it, "category") : str(at(d->rows[i], 1)));
        wide(name, COUNT(name), it ? text(it, "name") : "Unavailable");
        const wchar_t *cells[] = {group, name};
        report_row(grid, cells, COUNT(cells));
        if (d->slot && d->selected == it)
            focus = i;
    }
    if (d->n) {
        if (focus < 0 || focus >= d->n)
            focus = 0;
        ListView_SetItemState(grid, focus, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
        ListView_SetSelectionMark(grid, focus);
        ListView_EnsureVisible(grid, focus, FALSE);
    }
    SendMessageW(grid, WM_SETREDRAW, TRUE, 0);
    InvalidateRect(grid, NULL, TRUE);
    d->busy = false;
    device_selection(d);
}

static bool choose_device(HWND owner, Json *cfg, const char *slot);
static void device_action(DeviceTable *d, int cmd, int i) {
    if (i < 0 || i >= d->n)
        return;
    if (d->slot) {
        if (cmd == 12 && d->selected)
            EndDialog(d->h, 1);
        return;
    }
    const char *key = str(at(d->rows[i], 0));
    if (cmd == 12)
        choose_device(d->h, d->cfg, key);
    else if (cmd == 13)
        edit_device_default(d->h, d->cfg, key);
    else if (cmd == 14) {
        Json *defaults = property(app.lib.data, "electrical.defaults.library");
        setstr(ensure(d->cfg, "library", OBJECT), key, text(defaults, key));
        unset(get(d->cfg, "libraryProps"), key);
    } else
        return;
    device_fill(d, i);
    SetFocus(d->grid);
}
static INT_PTR CALLBACK device_dialog(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    DeviceTable *d = (DeviceTable *)GetWindowLongPtrW(h, DWLP_USER);
    if (msg == WM_INITDIALOG) {
        static const DialogAnchor anchors[] = {{10, GROW_X | GROW_Y},
                                               {11, GROW_X},
                                               {12, MOVE_X},
                                               {13, MOVE_X},
                                               {14, MOVE_X},
                                               {15, MOVE_X},
                                               {16, MOVE_X},
                                               {17, GROW_X | MOVE_Y},
                                               {18, GROW_X},
                                               {IDOK, MOVE_X | MOVE_Y},
                                               {IDCANCEL, MOVE_X | MOVE_Y}};
        d = (DeviceTable *)lp;
        SetWindowLongPtrW(h, DWLP_USER, lp);
        d->h = h;
        d->grid = GetDlgItem(h, 10);
        init_dialog_layout(h, &d->layout, anchors, COUNT(anchors));
        if (d->slot) {
            SetWindowTextW(h, L"Choose a Library Object");
            for (int i = 12; i <= 14; i++)
                ShowWindow(GetDlgItem(h, i), SW_HIDE);
            ShowWindow(GetDlgItem(h, 18), SW_HIDE);
            SendDlgItemMessageW(h, 11, EM_SETLIMITTEXT, 255, 0);
            SendDlgItemMessageW(h, 11, EM_SETCUEBANNER, TRUE, (LPARAM)L"Search compatible library objects");
        } else
            ShowWindow(GetDlgItem(h, 11), SW_HIDE);
        ListView_SetExtendedListViewStyle(d->grid, LVS_EX_GRIDLINES | LVS_EX_FULLROWSELECT |
                                                       LVS_EX_DOUBLEBUFFER | LVS_EX_LABELTIP);
        device_columns(d);
        device_fill(d, 0);
        SetFocus(d->slot ? GetDlgItem(h, 11) : d->grid);
        return FALSE;
    }
    if (!d)
        return FALSE;
    if (size_dialog(h, &d->layout, msg, wp, lp)) {
        if (msg == WM_SIZE)
            device_columns(d);
        return TRUE;
    }
    if (msg == WM_DRAWITEM && wp == 15) {
        DRAWITEMSTRUCT *di = (DRAWITEMSTRUCT *)lp;
        if (!d->preview.plan || !preview_paint(&d->preview, di->hDC, di->rcItem))
            FillRect(di->hDC, &di->rcItem, GetSysColorBrush(COLOR_WINDOW));
        return TRUE;
    }
    if (d->busy)
        return FALSE;
    if (msg == WM_NOTIFY && wp == 10) {
        NMHDR *note = (NMHDR *)lp;
        if (note->code == LVN_ITEMCHANGED) {
            NMLISTVIEW *lv = (NMLISTVIEW *)lp;
            if ((lv->uNewState ^ lv->uOldState) & LVIS_SELECTED)
                device_selection(d);
        }
        if (note->code == NM_DBLCLK)
            device_action(d, 12, ((NMITEMACTIVATE *)lp)->iItem);
        if (note->code == LVN_KEYDOWN) {
            WORD key = ((NMLVKEYDOWN *)lp)->wVKey;
            if (key == VK_F2)
                device_action(d, 13, ListView_GetNextItem(d->grid, -1, LVNI_SELECTED));
        }
        return FALSE;
    }
    if (msg != WM_COMMAND)
        return FALSE;
    int cmd = LOWORD(wp);
    if (cmd == IDCANCEL)
        EndDialog(h, 0);
    else if (cmd == IDOK) {
        if (!d->slot || d->selected)
            EndDialog(h, 1);
    } else if (cmd == 11 && HIWORD(wp) == EN_CHANGE && d->slot)
        device_fill(d, 0);
    else if (cmd >= 12 && cmd <= 14)
        device_action(d, cmd, ListView_GetNextItem(d->grid, -1, LVNI_SELECTED));
    else
        return FALSE;
    return TRUE;
}
static bool choose_device(HWND owner, Json *cfg, const char *slot) {
    Json *items = get(app.lib.data, "items");
    DeviceTable d = {.cfg = cfg, .slot = slot};
    if (slot)
        d.selected = get(items, text(get(cfg, "library"), slot));
    int n = count(slot ? items : property(app.lib.data, "electrical.slots"));
    d.rows = resize(NULL, (n + 1) * sizeof *d.rows);
    bool ok = native_dialog(app.instance, MAKEINTRESOURCEW(230), owner, device_dialog, (LPARAM)&d) == 1;
    if (ok && slot && d.selected)
        select_device_default(cfg, slot, d.selected, NULL);
    preview_dispose(&d.preview);
    free(d.rows);
    return ok;
}

static void device_table_edit(HWND h, Json *changes, DeviceChoices *d) {
    if (!flag(changes, "_devices"))
        return;
    Json *trial = copy(d->working), *items = get(app.lib.data, "items"),
         *slots = property(app.lib.data, "electrical.slots");
    EACH (slots, i) {
        if (i >= ELECTRICAL_SLOTS)
            break;
        Json *value = get(changes, d->paths[i]);
        if (value)
            select_device_default(trial, str(at(at(slots, i), 0)), get(items, str(value)), NULL);
    }
    if (!choose_device(h, trial, NULL)) {
        drop(trial);
        return;
    }
    drop(d->working);
    d->working = trial;
    EACH (slots, i) {
        if (i >= ELECTRICAL_SLOTS)
            break;
        const char *key = str(at(at(slots, i), 0));
        const char *choice = text(get(trial, "library"), key);
        if (*choice)
            setstr(changes, d->paths[i], choice);
    }
    setbool(changes, "_resetElectrical", false);
}
static void save_device_choices(Json *s, DeviceChoices *choices) {
    Json *cfg = get(s, "electrical");
    if (flag(s, "_resetElectrical")) {
        Json *defaults = property(app.lib.data, "electrical.defaults");
        const char *names[] = {"useDefaultHeights", "outletHeight", "switchHeight",
                               "aboveCabinet",      "cabinetSide",  "garageHeight",
                               "autoSwitches",      "library",      "libraryProps"};
        for (int i = 0; i < COUNT(names); i++)
            put(cfg, names[i], copy(get(defaults, names[i])));
    } else {
        Json *lib = get(cfg, "library"), *props = get(choices->working, "libraryProps");
        EACH (lib, i) {
            const char *slot = at(lib, i)->key;
            if (!is(get(choices->working, "library"), slot, text(lib, slot)))
                unset(props, slot);
        }
        if (props)
            put(cfg, "libraryProps", copy(props));
    }
    unset(s, "_resetElectrical");
}
typedef struct {
    Json *fence;
    Setting *height;
    double last_height;
    DeviceChoices *devices;
} PlanDefaultsEdit;
static void site_defaults_edit(HWND h, Json *changes, PlanDefaultsEdit *state) {
    Json *base = property(app.lib.data, "site.defaults");
    if (flag(changes, "_resetSite")) {
        EACH (base, i) {
            Json *item = at(base, i);
            char path[80];
            snprintf(path, sizeof path, "site.%s", item->key);
            put(changes, path, copy(item));
            refresh_inspector_field(h, path);
        }
    }
    const char *style = text(changes, "site.fenceStyle");
    Json *next = get(property(app.lib.data, "site.styles"), style);
    Json *height = get(changes, "site.fenceHeight");
    if (next && next != state->fence) {
        state->fence = next;
        state->height->initial = num(next, "height");
        // A style change restores its height unless a new height was typed in the same edit.
        if (!height || height->kind != NUMBER || height->number == state->last_height) {
            height = put(changes, "site.fenceHeight", node(NIL));
            refresh_inspector_field(h, "site.fenceHeight");
        }
    }
    if (height)
        state->last_height = height->kind == NUMBER ? height->number : state->height->initial;
}
static void plan_format_edit(HWND h, Json *changes, void *ctx) {
    site_defaults_edit(h, changes, ctx);
    device_table_edit(h, changes, ((PlanDefaultsEdit *)ctx)->devices);
    if (flag(changes, "_defaultDisplay")) {
        setstr(changes, "unitDisplay.units", metric_plan(plan()) ? "mm" : "ft-in");
        setstr(changes, "_fraction", "8");
        setstr(changes, "_decimalPlaces", "auto");
        refresh_inspector_field(h, "unitDisplay.units");
        refresh_inspector_field(h, "_fraction");
        refresh_inspector_field(h, "_decimalPlaces");
    }
    Units u = units(plan());
    for (int i = FEET; i <= METERS; i++)
        if (is(changes, "unitDisplay.units", unit_names[i]))
            u = (Units)i;
    enable_inspector_field(h, "_fraction", u < MM);
    enable_inspector_field(h, "_decimalPlaces", u >= MM);
    int fraction = get(changes, "_fraction") ? atoi(text(changes, "_fraction")) : plan_fraction(plan());
    int places = !get(changes, "_decimalPlaces")         ? plan_decimals(plan())
                 : is(changes, "_decimalPlaces", "auto") ? -1
                                                         : atoi(text(changes, "_decimalPlaces"));
    char long0[64], short0[64], example[160];
    format_measurement(long0, 150.5, u, fraction, places);
    format_measurement(short0, 4.5, u, fraction, places);
    snprintf(example, sizeof example, "%s, %s", long0, short0);
    setstr(changes, "_example", example);
    refresh_inspector_field(h, "_example");
}
static void accept_format(Json *s) {
    Json *display = ensure(s, "unitDisplay", OBJECT);
    if (get(s, "_fraction"))
        setnum(display, "fraction", atoi(text(s, "_fraction")));
    if (is(s, "_decimalPlaces", "auto"))
        put(display, "decimals", node(NIL));
    else if (get(s, "_decimalPlaces"))
        setnum(display, "decimals", atoi(text(s, "_decimalPlaces")));
    unset(s, "_example");
    unset(s, "_fraction");
    unset(s, "_decimalPlaces");
    normalize_plan_units(plan());
}
void plan_defaults(const wchar_t *page) {
    Json *types = get(plan(), "wallTypes");
    Json *s = settings(plan());
    Json *dm = get(s, "roofDormerDefaults");
    double dp = dormer_pitch(dm), old_pitch = number(dm, "pitch", dp);
    const char *thicknesses[] = {"exteriorWallThickness", "interiorWallThickness"};
    const char *defaults[] = {"exteriorWallType", "interiorWallType"};
    double before[] = {num(s, thicknesses[0]), num(s, thicknesses[1])};
    Json *terrain_materials = material_list(), *paving = property(app.lib.data, "site.materials");
    Json *site = site_prefs(plan()),
         *fence = get(property(app.lib.data, "site.styles"), text(site, "fenceStyle"));
    const Setting f[] = {
        {L"Plan", "_system", L"Plan units", READ_FIELD, 0, 0, 0, metric_plan(plan()) ? "Metric" : "U.S. units"},
        {L"Plan", "unitDisplay.units", L"Display units", CHOICE, 0, 0, 0, units_options},
        {L"Plan", "_fraction", L"Smallest fraction", CHOICE, 0, 0, 0,
         "2=1/2 inch|4=1/4 inch|8=1/8 inch|16=1/16 inch|32=1/32 inch"},
        {L"Plan", "_decimalPlaces", L"Decimal places", CHOICE, 0, 0, 0, "auto=Automatic|0=0|1=1|2=2|3=3|4=4"},
        {L"Plan", "_example", L"Example", READ_FIELD},
        {L"Plan", "_defaultDisplay", L"Display format", ACTION_FIELD, 0, 0, 0, "Use plan units"},
        {L"Plan", "ceilingHeight", L"Ceiling height", POSITIVE, 109.125, 1, 12000},
        {L"Plan", "floorThickness", L"Floor structure", POSITIVE, 12.625, .01, 1200},
        {L"Walls", "exteriorWallType", L"Exterior wall type", CHOICE, 0, 0, 0, NULL, types},
        {L"Walls", "interiorWallType", L"Interior wall type", CHOICE, 0, 0, 0, NULL, types},
        {L"Walls", "exteriorWallThickness", L"Exterior wall thickness", POSITIVE, 7.1875, .01, 1200},
        {L"Walls", "interiorWallThickness", L"Interior wall thickness", POSITIVE, 4.5, .01, 1200},
        {L"Walls", "autoMergeCollinearWalls", L"Merge straight walls", CHECK_BOX, 1},
        {L"Pony walls", "ponyDefaults.lowerTypeId", L"Lower wall type", CHOICE, 0, 0, 0, "stone-8", types},
        {L"Pony walls", "ponyDefaults.height", L"Split above floor", POSITIVE, 36, 1, 10000},
        {L"Pony walls", "ponyDefaults.align", L"Alignment", CHOICE, 0, 0, 0,
         "main-inside=Main layer inside|main-outside=Main layer "
         "outside|interior=Interior|exterior=Exterior|center=Center"},
        {L"Pony walls", "ponyDefaults.cap", L"Cap lower section", CHECK_BOX, 1},
        {L"Doors and windows", "openingDefaults.door-interior.width", L"Interior door width", POSITIVE, 32, .1,
         1200},
        {L"Doors and windows", "openingDefaults.door-interior.height", L"Interior door height", POSITIVE, 80,
         .1, 1200},
        {L"Doors and windows", "openingDefaults.door-exterior.width", L"Exterior door width", POSITIVE, 36, .1,
         1200},
        {L"Doors and windows", "openingDefaults.door-exterior.height", L"Exterior door height", POSITIVE, 80,
         .1, 1200},
        {L"Doors and windows", "openingDefaults.window.width", L"Window width", POSITIVE, 36, .1, 1200},
        {L"Doors and windows", "openingDefaults.window.height", L"Window height", POSITIVE, 48, .1, 1200},
        {L"Doors and windows", "openingDefaults.window.sill", L"Window sill", DISTANCE, 32, 0, 1200},
        {L"Schedule labels", "scheduleLabels.door.format", L"Door labels", CHOICE, 0, 0, 0,
         "both=Callout and label|label=Label only|callout=Callout only"},
        {L"Schedule labels", "scheduleLabels.door.prefix", L"Door prefix", LABEL, 0, 0, 0, "D"},
        {L"Schedule labels", "scheduleLabels.door.start", L"First door number", INTEGER, 1, 0, 999999},
        {L"Schedule labels", "scheduleLabels.window.format", L"Window labels", CHOICE, 0, 0, 0,
         "both=Callout and label|label=Label only|callout=Callout only"},
        {L"Schedule labels", "scheduleLabels.window.prefix", L"Window prefix", LABEL, 0, 0, 0, "W"},
        {L"Schedule labels", "scheduleLabels.window.start", L"First window number", INTEGER, 1, 0, 999999},
        {L"Room labels", "roomLabels.name", L"Name", CHECK_BOX, 1},
        {L"Room labels", "roomLabels.dims", L"Dimensions", CHECK_BOX, 1},
        {L"Room labels", "roomLabels.area", L"Area", CHECK_BOX, 1},
        {L"Room labels", "roomLabels.areaKind", L"Measure to", CHOICE, 0, 0, 0,
         "interior=Interior|standard=Standard"},
        {L"Room labels", "roomLabels.size", L"Text height", POSITIVE, 9, .1, 120},
        {L"Room labels", "roomLabels.uppercase", L"Uppercase names", CHECK_BOX},
        {L"Room labels", "roomLabels.unspecified", L"Unnamed rooms", CHOICE, 0, 0, 0,
         "none=Hide|size=Show size only"},
        {L"Roof", "roofPitch", L"Pitch", ROOF_PITCH, 6, 0, 120},
        {L"Roof", "roofPitchDegrees", L"Pitch in degrees", CHECK_BOX},
        {L"Roof", "autoRoof", L"Auto rebuild roofs", CHECK_BOX},
        {L"Roof", "eaveOverhang", L"Eave overhang", DISTANCE, 18, 0, 1200},
        {L"Roof", "gableOverhang", L"Gable overhang", DISTANCE, 12, 0, 1200},
        {L"Roof", "roofThickness", L"Thickness", POSITIVE, 8.75, .01, 1200},
        {L"Roof", "rafterDepth", L"Rafter depth", POSITIVE, 7.25, .01, 1200},
        {L"Roof", "roofFraming", L"Framing", CHOICE, 0, 0, 0, "rafters=Rafters|trusses=Trusses"},
        {L"Roof", "fasciaHeight", L"Fascia height", DISTANCE, 7.25, 0, 120},
        {L"Roof", "soffit", L"Soffit", CHOICE, 0, 0, 0, "boxed=Boxed|sloped=Sloped|open=Open"},
        {L"Roof", "gutters", L"Gutters", CHECK_BOX, 1},
        {L"Dormer", "roofDormerDefaults.type", L"Roof style", CHOICE, 0, 0, 0, DORMER_CHOICES},
        {L"Dormer", "roofDormerDefaults.width", L"Width", POSITIVE, 66, 24, 360},
        {L"Dormer", "roofDormerDefaults.wallHeight", L"Wall height", POSITIVE, 48, 18, 144},
        {L"Dormer", "roofDormerDefaults.pitch", L"Pitch", ROOF_PITCH, dp, .5, 24},
        {L"Dormer", "roofDormerDefaults.upperPitch", L"Upper pitch", ROOF_PITCH,
         is(dm, "type", "mansard") ? 4 : 5, .5, 24},
        {L"Dormer", "roofDormerDefaults.inFromEave", L"In from eave", POSITIVE,
         is(dm, "type", "mansard") ? 14 : 18, 2, 120},
        {L"Dormer", "roofDormerDefaults.overhang", L"Overhang", DISTANCE, 6, 0, 36},
        {L"Dormer", "roofDormerDefaults.windowWidth", L"Window width", DISTANCE, 36, 0, 240},
        {L"Dormer", "roofDormerDefaults.windowHeight", L"Window height", DISTANCE, 30, 0, 120},
        {L"Dimensions", "dimStyle.textSize", L"Text height", POSITIVE, 6, .1, 120},
        {L"Dimensions", "dimStyle.arrow", L"End marks", CHOICE, 0, 0, 0,
         "tick=Tick|arrow=Arrow|dot=Dot|none=None"},
        {L"Dimensions", "dimStyle.arrowSize", L"End mark size (0 = auto)", DISTANCE, 0, 0, 120},
        {L"Dimensions", "dimStyle.extGap", L"Extension gap", DISTANCE, 3, 0, 1200},
        {L"Dimensions", "dimStyle.extOver", L"Extension beyond line", DISTANCE, 3, 0, 1200},
        {L"Dimensions", "dimStyle.firstOffset", L"First line offset", POSITIVE, 40, 1, 1200},
        {L"Dimensions", "dimStyle.separation", L"Line separation", POSITIVE, 20, 1, 1200},
        {L"Dimensions", "dimStyle.color", L"Line color (#RRGGBB)", HEX_COLOR, 0, 0, 0, "#22211e"},
        {L"Dimensions", "dimStyle.weight", L"Weight", REAL_VALUE, .75, .01, 20},
        {L"Electrical", "electrical.useDefaultHeights", L"Use default heights", CHECK_BOX, 1},
        {L"Electrical", "electrical.outletHeight", L"Outlet height", DISTANCE, 14, 2, 120},
        {L"Electrical", "electrical.switchHeight", L"Switch height", DISTANCE, 48, 2, 120},
        {L"Electrical", "electrical.aboveCabinet", L"Above cabinet", DISTANCE, 6, 0, 60},
        {L"Electrical", "electrical.cabinetSide", L"Cabinet side", DISTANCE, 32, 2, 96},
        {L"Electrical", "electrical.garageHeight", L"Garage outlet", DISTANCE, 48, 2, 120},
        {L"Electrical", "electrical.autoSwitches", L"Automatic switches", CHECK_BOX, 1},
        {L"Electrical", "electrical.showLabels", L"Show labels", CHECK_BOX, 1},
        {L"Electrical", "_devices", L"Default library objects", ACTION_FIELD, 0, 0, 0, "Choose and Edit..."},
        {L"Wiring", "electrical.curvature", L"Curvature", REAL_VALUE, .2, 0, 1},
        {L"Wiring", "electrical.lineStyle", L"Line style", CHOICE, 0, 0, 0,
         "dashed=Dashed|dotted=Dotted|solid=Solid"},
        {L"Wiring", "electrical.lineColor", L"Wire color (#RRGGBB)", HEX_COLOR, 0, 0, 0, "#3a3732"},
        {L"Framing", "studSpacing", L"Stud spacing", POSITIVE, 16, 8, 48},
        {L"Framing", "joistSpacing", L"Joist spacing", POSITIVE, 16, 8, 48},
        {L"Framing", "rafterSpacing", L"Rafter spacing", POSITIVE, 24, 8, 48},
        {L"Framing", "topPlates", L"Top plates", INTEGER, 2, 1, 3},
        {L"Framing", "bottomPlates", L"Bottom plates", INTEGER, 1, 1, 2},
        {L"Framing", "headerPlies", L"Header plies", INTEGER, 2, 1, 4},
        {L"Framing", "rimJoists", L"Rim joists", CHECK_BOX, 1},
        {L"Framing", "midspanBlocking", L"Midspan blocking", CHECK_BOX, 1},
        {L"Framing", "collarTies", L"Collar ties", CHECK_BOX, 1},
        {L"Site", "latitude", L"Latitude", REAL_VALUE, 39.1, -90, 90},
        {L"Site", "longitude", L"Longitude", REAL_VALUE, -94.6, -180, 180},
        {L"Site", "northAngle", L"North angle (degrees)", REAL_VALUE, 0, -360, 360},
        {L"Terrain", "site.terrainMaterial", L"Surface material", CHOICE, 0, 0, 0, NULL, terrain_materials},
        {L"Terrain", "site.skirtMaterial", L"Skirt material", CHOICE, 0, 0, 0, NULL, terrain_materials},
        {L"Terrain", "site.skirt", L"Skirt thickness", POSITIVE, 24, 1, 360},
        {L"Terrain", "site.pad", L"Flatten building pad", CHECK_BOX, 1},
        {L"Terrain", "site.padMargin", L"Pad margin", DISTANCE, 60, 0, 600},
        {L"Terrain", "site.terrainWallHeight", L"Terrain wall height", POSITIVE, 60, 1, 12000},
        {L"Terrain", "site.curbHeight", L"Terrain curb height", POSITIVE, 6, 1, 12000},
        {L"Terrain", "_resetSite", L"Terrain and site defaults", ACTION_FIELD, 0, 0, 0, "Reset all"},
        {L"Terrain modifiers", "site.hillHeight", L"Hill height", POSITIVE, 48, 1, 12000},
        {L"Terrain modifiers", "site.valleyDepth", L"Valley depth", POSITIVE, 48, 1, 12000},
        {L"Terrain modifiers", "site.raisedHeight", L"Raised region height", POSITIVE, 24, 1, 12000},
        {L"Terrain modifiers", "site.loweredDepth", L"Lowered region depth", POSITIVE, 24, 1, 12000},
        {L"Driveways", "site.drivewayWidth", L"Width", POSITIVE, 144, 24, 600},
        {L"Driveways", "site.drivewayMaterial", L"Material", CHOICE, 0, 0, 0, NULL, paving},
        {L"Driveways", "site.drivewayThickness", L"Thickness", POSITIVE, 4, 1, 24},
        {L"Driveways", "site.drivewayCurb", L"Curbs", CHECK_BOX},
        {L"Sidewalks", "site.sidewalkWidth", L"Width", POSITIVE, 48, 12, 240},
        {L"Sidewalks", "site.sidewalkMaterial", L"Material", CHOICE, 0, 0, 0, NULL, paving},
        {L"Sidewalks", "site.sidewalkThickness", L"Thickness", POSITIVE, 4, 1, 12},
        {L"Sidewalks", "site.pathWidth", L"Garden path width", POSITIVE, 36, 12, 240},
        {L"Sidewalks", "site.pavingThickness", L"Garden path thickness", POSITIVE, 4, 1, 12},
        {L"Fencing", "site.fenceStyle", L"Style", CHOICE, 0, 0, 0, fence_styles},
        {L"Fencing", "site.fenceHeight", L"Height", POSITIVE, number(fence, "height", 72), 12, 144},
        {L"Fencing", "site.postSpacing", L"Maximum post spacing", POSITIVE, 96, 24, 192},
        {L"Plants", "plantGrowthYears", L"Age of new plants", INTEGER, 5, 0, 20},
        {L"Plants", "plantSeason", L"Season shown", CHOICE, 0, 0, 0,
         "growing=Growing season|spring=Spring|summer=Summer|fall=Fall|winter=Winter"},
        {L"Plants", "plantRender", L"Place new plants as", CHOICE, 0, 0, 0, "3d=3D plant|image=Plant image"},
        {L"Plants", "plantZone", L"Hardiness zone (0 for none)", INTEGER, 0, 0, 13},
        {L"Reset Settings", "_restore", L"Apply when I click OK", CHOICE, 0, 0, 0,
         get(app.templates, metric_plan(plan()) ? "metric" : "imperial")
             ? "keep=Keep my edits|mine=Reset to My Defaults|factory=Reset to factory defaults"
             : "keep=Keep my edits|factory=Reset to factory defaults"},
        {L"Reset Settings", "_scope", L"Reset applies to", READ_FIELD, 0, 0, 0,
         "This plan's default settings."}};
    DeviceChoices devices0 = {0};
    Setting combined[COUNT(f) + ELECTRICAL_SLOTS + 2 + CAD_DEFAULT_FIELDS];
    int prefix = 0;
    while (prefix < COUNT(f) && wcscmp(f[prefix].page, L"Wiring"))
        prefix++;
    memcpy(combined, f, (size_t)prefix * sizeof(Setting));
    int extra = device_fields(combined + prefix, &devices0, get(s, "electrical"));
    memcpy(combined + prefix + extra, f + prefix, (size_t)(COUNT(f) - prefix) * sizeof(Setting));
    Json *layers = cad_layer_choices(text(get(s, "cadDefaults"), "layer"));
    extra += cad_default_fields(combined + COUNT(f) + extra, layers);
    const char *plant_keys[] = {"plantGrowthYears", "plantSeason", "plantRender", "plantZone"};
    Json *plant_values = node(OBJECT);
    put(plant_values, "site", site);
    for (int i = 0; i < COUNT(plant_keys); i++) {
        Json *v0 = get(plan(), plant_keys[i]);
        if (v0)
            put(plant_values, plant_keys[i], copy(v0));
    }
    char precision[32];
    snprintf(precision, sizeof precision, "%d", plan_fraction(plan()));
    setstr(plant_values, "_fraction", precision);
    snprintf(precision, sizeof precision, "%d", plan_decimals(plan()));
    setstr(plant_values, "_decimalPlaces", plan_decimals(plan()) < 0 ? "auto" : precision);
    Inspector ui = {L"Default Settings", s, combined, COUNT(f) + extra, NULL, page, plant_values};
    PlanDefaultsEdit state = {fence, NULL, number(site, "fenceHeight", number(fence, "height", 72)), &devices0};
    for (int i = 0; i < ui.count; i++)
        if (SAME(combined[i].path, "site.fenceHeight"))
            state.height = combined + i;
    ui.context = &state;
    ui.on_edit = plan_format_edit;
    if (inspect_settings(&ui)) {
        for (int i = 0; i < COUNT(plant_keys); i++) {
            const char *key = plant_keys[i];
            Json *value = get(s, key);
            if (!value)
                continue;
            if (SAME(key, "plantZone"))
                reset_plant_search();
            if ((SAME(key, "plantSeason") && SAME(str(value), "growing")) ||
                (SAME(key, "plantRender") && SAME(str(value), "3d")) ||
                (SAME(key, "plantZone") && !num(s, key)))
                unset(plan(), key);
            else
                put(plan(), key, copy(value));
            unset(s, key);
        }
        accept_format(s);
        save_device_choices(s, &devices0);
        update_dormer_pitch(get(s, "roofDormerDefaults"), dp, old_pitch);
        for (int i = 0; i < 2; i++) {
            double width = num(s, thicknesses[i]);
            if (fabs(width - before[i]) <= .001)
                continue;
            Json *type = sized_wall_type(plan(), find_id(types, text(s, defaults[i])), width);
            if (type)
                setstr(s, defaults[i], id(type));
            else {
                notice(L"Choose an existing wall type. The plan has reached the limit for automatically sized "
                       L"types.");
                setnum(s, thicknesses[i], before[i]);
            }
        }
        if (is(s, "_restore", "mine") || is(s, "_restore", "factory"))
            reset_plan_settings(plan(), is(s, "_restore", "mine"));
        unset(s, "_restore");
        Json *labels = get(settings(plan()), "roomLabels");
        if (labels)
            setnum(labels, "rev", 2);
        changed(true);
    }
    drop(plant_values);
    drop(terrain_materials);
    drop(layers);
    free_device_choices(&devices0);
}
static void information_row(Json *rows, const char *label, const char *value) {
    Json *row = push(rows, node(ARRAY));
    push(row, string_value(label));
    push(row, string_value(value));
}
static void file_information(void) {
    static const char *const fields[] = {"Property", "Value"};
    Json *table = report_table("File Information", fields, COUNT(fields), 2), *rows = get(table, "rows");
    // Report the same UTF-8 byte count that Save writes, including pending edits.
    const char *bytes = app.doc.history[app.doc.current].json;
    size_t size = bytes ? strlen(bytes) : 0;
    char value[96];
    const wchar_t *path = *app.path ? app.path : L"Untitled";
    int n = WideCharToMultiByte(CP_UTF8, 0, path, -1, NULL, 0, NULL, NULL);
    char *name = resize(NULL, (size_t)n + 1);
    if (!WideCharToMultiByte(CP_UTF8, 0, path, -1, name, n, NULL, NULL))
        name[0] = 0;
    information_row(rows, "File", name);
    free(name);
    if (size > 1024u * 1024u)
        snprintf(value, sizeof value, "%.1f MB", size / 1048576.);
    else
        snprintf(value, sizeof value, "%zu KB", size < 1024 ? 1 : (size + 512) / 1024);
    information_row(rows, "Size", value);
    information_row(rows, "Unsaved changes", dirty(&app.doc) ? "Yes" : "No");
    Json *p = plan();
    EACH (p, i) {
        Json *items = at(p, i);
        if (items->kind != ARRAY || !count(items))
            continue;
        char label[256];
        size_t at0 = 0;
        for (const char *s = items->key; *s && at0 + 2 < sizeof label; s++) {
            char c = *s;
            if (at0 && c >= 'A' && c <= 'Z')
                label[at0++] = ' ';
            if (!at0 && c >= 'a' && c <= 'z')
                c -= ('a' - 'A');
            label[at0++] = c;
        }
        label[at0] = 0;
        snprintf(value, sizeof value, "%d", count(items));
        information_row(rows, label, value);
    }
    show_report(table);
    drop(table);
}
static void plan_info(void) {
    Json *old = property(plan(), "layout.titleBlock");
    Json *block = old && old->kind == OBJECT ? copy(old) : node(OBJECT);
    if (title_block_dialog(app.main, block) && json_stamp(0, block) != json_stamp(0, old) &&
        (old || count(block)))
        changed(assign_property(plan(), "layout.titleBlock", block));
    else
        drop(block);
}
bool settings_action(int cmd) {
    const struct {
        int cmd;
        const char *key;
        bool initial;
    } toggles[] = {{GRID, "showGrid", true},
                   {SHOW_GHOST, "showBelow"},
                   {TOGGLE_SIDE, "showSidebar", true},
                   {TOGGLE_TOOLBARS, "showToolbars", true},
                   {TOGGLE_STATUS, "showStatusBar", true},
                   {SHOW_LINE_WEIGHTS, "showLineWeights", true},
                   {OBJECT_SNAPS, "objectSnaps", true},
                   {ANGLE_SNAPS, "angleSnaps", true},
                   {GRID_SNAPS, "gridSnaps", true},
                   {CROSSHAIRS, "crosshairs", true},
                   {COLOR_MODE, "monochrome"}};
    for (int i = 0; i < COUNT(toggles); i++)
        if (toggles[i].cmd == cmd) {
            const char *key = toggles[i].key;
            setbool(app.prefs, key, !option(app.prefs, key, toggles[i].initial));
            preferences_apply();
            preferences_save();
            arrange_windows();
            update_ui();
            redraw();
            return true;
        }
    switch (cmd) {
    case SHOW_ABOVE:
        app.hide_above = !app.hide_above;
        app.rebuild = true;
        preview_stop();
        update_ui();
        redraw();
        break;
    case IMPORT_PROFILE:
        import_profile();
        break;
    case PREFERENCES:
        preferences();
        break;
    case USER_TEMPLATES:
    case SAVE_TEMPLATE:
    case SAVE_DEFAULTS:
    case IMPORT_DEFAULTS:
        template_command(cmd);
        break;
    case RESET_DEFAULTS:
        reset_objects();
        break;
    case FILE_DETAILS:
        file_information();
        break;
    case PLAN_INFO:
        plan_info();
        break;
    case ACTION_HISTORY:
        history();
        break;
    case DEFAULTS:
        default_settings(NULL);
        break;
    case CLEAR_RECENT:
        put(app.prefs, "recentFiles", node(ARRAY));
        preferences_save();
        break;
    default:
        return false;
    }
    return true;
}
