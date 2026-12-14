#include "desktop.h"

void dim_detach_auto(Json *d) {
    unset(d, "auto");
    unset(d, "autoRoom");
    unset(d, "autoAt");
    unset(d, "autoKind");
}
static const Setting appearance[] = {
    {L"Line and text", "textSize", L"Text height", POSITIVE, 6, .1, 120},
    {L"Line and text", "textPos", L"Text position", CHOICE, 0, 0, 0,
     "above=Above|centered=Centered|below=Below"},
    {L"Line and text", "arrow", L"End mark", CHOICE, 0, 0, 0,
     "tick=Tick|arrow=Filled arrow|open=Open arrow|dot=Dot|none=None"},
    {L"Line and text", "arrowSize", L"Mark size (0 for auto)", DISTANCE, 0, 0, 120},
    {L"Line and text", "color", L"Line color (#RRGGBB)", HEX_COLOR, 0, 0, 0, "#22211e"},
    {L"Line and text", "weight", L"Line weight", REAL_VALUE, .75, .01, 24},
    {L"Line and text", "layer", L"Layer", LABEL, 0, 0, 0, "dimensions"},
    {L"Line and text", "textColor", L"Text color (#RRGGBB)", HEX_COLOR},
    {L"Text", "textBold", L"Bold text", CHECK_BOX},
    {L"Text", "textItalic", L"Italic text", CHECK_BOX},
    {L"Text", "textFill", L"White background", CHECK_BOX, 1},
    {L"Text", "leader", L"Leaders", CHOICE, 1, 0, 0, "none=None|straight=Straight|square=Square"},
    {L"Text", "leaderArrow", L"Arrow on leaders", CHECK_BOX},
    {L"Text", "rounding", L"Round by", CHOICE, 0, 0, 0, "grid=Common grid|distance=Each distance"},
    {L"Text", "roundPlus", L"Show rounding sign", CHECK_BOX},
    {L"Text", "roundTilde", L"Show ~ when rounded", CHECK_BOX},
    {L"Extensions", "extGap", L"Gap at object", DISTANCE, 3, 0, 1200},
    {L"Extensions", "extOver", L"Beyond line", DISTANCE, 3, 0, 1200},
    {L"Extensions", "extMode", L"Length measured from", CHOICE, 0, 0, 0,
     "gap=Measured object|toward=Dimension line"},
    {L"Extensions", "extToward", L"Toward object", DISTANCE, 12, 0, 1200},
    {L"Extensions", "centerSameAngle", L"Rotate center marks", CHECK_BOX},
    {L"Extensions", "centerOffset", L"Center mark offset", DISTANCE, 2, -120, 120}};
static const Setting defaults_only[] = {
    {L"Placement", "reach", L"Find objects within", DISTANCE, 24, 0, 1e6},
    {L"Placement", "baselineSep", L"Baseline separation", POSITIVE, 16, .1, 1200},
    {L"Placement", "p2pOrientation", L"Point to point", CHOICE, 0, 0, 0,
     "auto=Automatic|aligned=Aligned|horizontal=Horizontal|vertical=Vertical"},
    {L"Placement", "autoCenter", L"Mark centerlines", CHECK_BOX, 1},
    {L"Placement", "offsetFrom", L"Measure offsets from", CHOICE, 0, 0, 0, "surface=Surface|center=Center"},
    {L"Temporary", "tempReach", L"Maximum distance", DISTANCE, 600, 0, 1e6},
    {L"Temporary", "tempWalls", L"Wall measurement", CHOICE, 0, 0, 0, "surfaces=Surfaces|centers=Centers"},
    {L"Temporary", "tempRowLimit", L"Rows per wall side", INTEGER, 1, 1, 4},
    {L"Auto exterior", "firstOffset", L"First line offset", DISTANCE, 40, 0, 1200},
    {L"Auto exterior", "separation", L"Line separation", POSITIVE, 20, .1, 1200},
    {L"Auto exterior", "extReach", L"Group setbacks within", DISTANCE, 120, 0, 1e6},
    {L"Auto exterior", "minArea", L"Min. area (sq in)", REAL_VALUE, 144, 0, 1e7},
    {L"Auto exterior", "overall", L"Overall size", CHECK_BOX, 1},
    {L"Auto exterior", "inner", L"Detail lines", CHECK_BOX, 1},
    {L"Auto exterior", "autoRefresh", L"Update after edits", CHECK_BOX, 1},
    {L"Auto room", "roomMinArea", L"Min. area (sq in)", REAL_VALUE, 2880, 0, 1e7},
    {L"Auto room", "roomOffset", L"Offset from wall", POSITIVE, 18, .1, 1200},
    {L"Auto room", "roomLinePos", L"Line placement", CHOICE, 0, 0, 0, "inside=Inside|outside=Outside"},
    {L"Auto room", "roomAutoRefresh", L"Update after edits", CHECK_BOX, 1}};
static const Setting formats[] = {{NULL, "units", L"Units", CHOICE, 0, 0, 0,
                                   "default=Use plan units|ft-in=Feet and inches|in=Inches|ft=Decimal "
                                   "feet|mm=Millimeters|cm=Centimeters|m=Meters"},
                                  {NULL, "fraction", L"Fraction divisor (0 auto)", INTEGER, 0, 0, 256},
                                  {NULL, "decimals", L"Decimal places", INTEGER, 0, 0, 8},
                                  {NULL, "indicators", L"Include unit symbols", CHECK_BOX, 1},
                                  {NULL, "leadingZeros", L"Show zero feet", CHECK_BOX},
                                  {NULL, "trailingZeros", L"Keep trailing zeros", CHECK_BOX, 1},
                                  {NULL, "asInches", L"Inches for short distances", CHECK_BOX},
                                  {NULL, "asInchesBelow", L"Up to", DISTANCE, 12, 0, 12000},
                                  {NULL, "angleDecimals", L"Angle decimal places", INTEGER, 1, 0, 8}};
static const Setting locations[] = {{NULL, "walls", L"Walls", CHOICE, 0, 0, 0, "surfaces=Surfaces|none=None"},
                                    {NULL, "extPrimary", L"Exterior outside", CHECK_BOX},
                                    {NULL, "extSecondary", L"Exterior inside", CHECK_BOX},
                                    {NULL, "intPrimary", L"Interior primary face", CHECK_BOX},
                                    {NULL, "intSecondary", L"Interior other face", CHECK_BOX},
                                    {NULL, "intCenters", L"Interior centers", CHECK_BOX},
                                    {NULL, "wallWidths", L"Show wall widths", CHECK_BOX},
                                    {NULL, "openings", L"Doors and windows", CHECK_BOX},
                                    {NULL, "openSides", L"Opening sides", CHECK_BOX},
                                    {NULL, "openCenters", L"Opening centers", CHECK_BOX},
                                    {NULL, "openRough", L"Rough openings", CHECK_BOX},
                                    {NULL, "objects", L"Objects", CHECK_BOX},
                                    {NULL, "objSides", L"Object sides", CHECK_BOX},
                                    {NULL, "objCenters", L"Object centers", CHECK_BOX},
                                    {NULL, "cad", L"CAD shapes", CHECK_BOX},
                                    {NULL, "cadLines", L"Straight CAD edges", CHECK_BOX},
                                    {NULL, "cadEnds", L"CAD endpoints", CHECK_BOX}};
static void dimension_changed(HWND h, Json *edits, void *context) {
    Json *d = context;
    enable_inspector_field(h, "dir", is(get(edits, "kind") ? edits : d, "kind", "linear"));
    bool toward = is(get(edits, "extMode") ? edits : get(settings(plan()), "dimStyle"), "extMode", "toward");
    if (d && get(d, "extMode") && !get(edits, "extMode"))
        toward = is(d, "extMode", "toward");
    enable_inspector_field(h, "extToward", toward);
}
static bool dim_inspect(Json *d) {
    const char *prefix[] = {"fmt",
                            "fmt2",
                            "locate.manual",
                            "locate.end",
                            "locate.centerline",
                            "locate.interior",
                            "locate.autoExterior",
                            "locate.autoRoom"};
    const wchar_t *titles[] = {L"Primary format",    L"Secondary format",    L"Locate - manual",
                               L"Locate - ends",     L"Locate - centerline", L"Locate - interior",
                               L"Locate - exterior", L"Locate - room"};
    Setting fields[192];
    char keys[192][64];
    int n = 0;
    Json *p = plan(), *s = dim_defaults(p), *draft = d ? copy(d) : copy(get(settings(p), "dimStyle"));
    if (!draft)
        draft = node(OBJECT);
    if (d) {
        DimLayout l = dim_layout(p, d);
        char measurement[64];
        if (l.angular)
            snprintf(measurement, sizeof measurement, "%.3f°", l.total);
        else
            dim_number(p, get(l.style, "fmt"), l.total, measurement);
        free_dim_layout(&l);
        setstr(draft, "_measure", measurement);
        fields[n++] =
            (Setting){L"General", "_measure", L"Measured total", READ_FIELD, 0, 0, 0, text(draft, "_measure")};
        fields[n++] = (Setting){L"General", "offset", is(d, "kind", "angular") ? L"Arc radius" : L"Line offset",
                                DISTANCE,   0,        -1e6,
                                1e6};
        fields[n++] = (Setting){L"General", "textOverride", L"Label (<> for value)", LABEL};
        if (!is(d, "kind", "angular")) {
            fields[n++] =
                (Setting){L"General",
                          "kind",
                          L"Orientation",
                          CHOICE,
                          0,
                          0,
                          0,
                          "aligned=Aligned|horizontal=Horizontal|vertical=Vertical|linear=Specified angle"};
            fields[n++] = (Setting){L"General", "dir", L"Angle in degrees", DEGREES, atan2(vec(d).y, vec(d).x)};
            fields[n++] = (Setting){L"General", "wallWidths", L"Show wall widths", CHECK_BOX, 1};
            fields[n++] = (Setting){L"General", "running", L"Running dimensions", CHECK_BOX};
            fields[n++] = (Setting){L"General", "_reset", L"Reset label positions", CHECK_BOX};
        }
        fields[n++] = (Setting){L"General", "_unlink", L"Detach from objects", CHECK_BOX};
        if (flag(d, "auto"))
            setstr(s, "layer", "dimensions-auto");
    } else
        for (int j = 0; j < COUNT(defaults_only); j++)
            fields[n++] = defaults_only[j];
    for (int j = 0; j < COUNT(appearance); j++)
        fields[n++] = appearance[j];
    if (d && !is(d, "kind", "angular"))
        fields[n++] = (Setting){L"Extensions", "_defaultLengths", L"Reset all extension lengths", CHECK_BOX};
    for (int k = 0; k < (d ? 2 : COUNT(prefix)); k++) {
        if (k == 1)
            fields[n++] = (Setting){titles[k], "fmt2.on", L"Show secondary units", CHECK_BOX};
        for (int i = 0; i < (k < 2 ? COUNT(formats) : COUNT(locations)); i++) {
            Setting f = k < 2 ? formats[i] : locations[i];
            if (k == 1 && SAME(f.path, "angleDecimals"))
                continue;
            snprintf(keys[n], sizeof keys[n], "%s.%s", prefix[k], f.path);
            f.page = titles[k];
            f.path = keys[n];
            fields[n++] = f;
        }
    }
    Inspector ui = {.title = d ? L"Dimension Specification" : L"Dimension Defaults",
                    .target = draft,
                    .fields = fields,
                    .count = n,
                    .defaults = s,
                    .on_edit = dimension_changed,
                    .context = d};
    bool ok = inspect_settings(&ui);
    if (ok && d) {
        if (is(draft, "kind", "linear") && !get(draft, "dir"))
            setnum(draft, "dir", atan2(vec(d).y, vec(d).x));
        bool unlink = flag(draft, "_unlink"), reset = flag(draft, "_reset");
        bool lengths = flag(draft, "_defaultLengths");
        unset(draft, "_defaultLengths");
        unset(draft, "_measure");
        unset(draft, "_unlink");
        unset(draft, "_reset");
        merge_fields(d, draft);
        dim_detach_auto(d);
        if (unlink)
            unset(d, "anchors");
        if (lengths) {
            Json *exts = get(d, "exts");
            EACH (exts, i) {
                unset(at(exts, i), "gap");
                unset(at(exts, i), "over");
            }
        }
        if (reset) {
            Json *a = get(d, "exts");
            EACH (a, i) {
                Json *seg = get(at(a, i), "seg");
                unset(seg, "dx");
                unset(seg, "dy");
                unset(seg, "angle");
            }
        }
    } else if (ok)
        put(settings(p), "dimStyle", copy(draft));
    drop(draft);
    drop(s);
    if (ok)
        changed(true);
    return true;
}
static int choose_extension(DimLayout *l, bool segment) {
    Json *rows = node(ARRAY);
    int best = 0;
    double nearest = 1e20;
    for (int k = 0; k < (segment ? l->n - 1 : l->n); k++) {
        DimFoot *f = l->feet + k;
        V pos = segment ? mul(add(f->foot, f[1].foot), .5) : f->foot;
        double distance = dist(app.mouse, pos);
        if (distance < nearest) {
            nearest = distance;
            best = k;
        }
        char x[64], y[64], label[180], detail[160];
        dim_number(plan(), get(l->style, "fmt"), f->p.x, x);
        dim_number(plan(), get(l->style, "fmt"), f->p.y, y);
        if (segment) {
            char length0[64];
            dim_number(plan(), get(l->style, "fmt"), dist(l->running ? l->feet[0].foot : f->foot, f[1].foot),
                       length0);
            snprintf(label, sizeof label, "Segment %d   %s", k + 1, length0);
        } else
            snprintf(label, sizeof label, "Extension %d%s", k + 1, f->center ? "   Centerline" : "");
        snprintf(detail, sizeof detail, "X %s   Y %s", x, y);
        list_row(rows, label, detail);
    }
    int i = count(rows) > 1
                ? choose_item(NULL, segment ? L"Select Segment" : L"Select Extension", rows, best, L"Edit")
            : count(rows) ? 0
                          : -1;
    drop(rows);
    return i < 0 ? -1 : l->feet[i + (segment && l->running ? 1 : 0)].index;
}
typedef struct {
    Inspector *ui;
    Json *dimension;
    int index;
} ExtensionEdit;
static void extension_changed(HWND h, Json *edits, void *context) {
    ExtensionEdit *state = context;
    Json *d = state->dimension;
    int n = dim_count(d);
    bool remove = is(edits, "action", "remove"), add0 = is(edits, "action", "add");
    bool lengths = !remove && !flag(edits, "defaults");
    enable_inspector_field(h, "x", !remove);
    enable_inspector_field(h, "y", !remove);
    enable_inspector_field(h, "center", !remove);
    enable_inspector_field(h, "defaults", !remove);
    enable_inspector_field(h, "gap", lengths);
    enable_inspector_field(h, "over", lengths);
    state->ui->validation_error = NULL;
    if (remove) {
        if (n <= 2)
            state->ui->validation_error = L"A dimension needs at least two extensions.";
        return;
    }
    if (add0 && n >= DIM_MAX_POINTS) {
        state->ui->validation_error = L"The dimension has reached its extension limit.";
        return;
    }
    V p = dim_point(d, state->index), q = v(number(edits, "x", p.x), number(edits, "y", p.y)), u = dim_axis(d);
    if (add0 || fabs(dot(sub(p, q), u)) >= .001)
        for (int k = 0; k < n; k++)
            if ((add0 || k != state->index) && fabs(dot(sub(q, dim_point(d, k)), u)) < .001) {
                state->ui->validation_error =
                    L"An extension already measures that position. Choose another point.";
                break;
            }
}
static bool extension_dialog(Json *d, int i, Json *s) {
    Json *x = at(get(d, "exts"), i), *anchor = at(get(d, "anchors"), i);
    Json *params = x && x->kind == OBJECT ? copy(x) : node(OBJECT);
    setxy(params, dim_point(d, i));
    setstr(params, "action", "edit");
    const char *description = !anchor || anchor->kind == NIL ? "Free point"
                              : is(anchor, "k", "wend")      ? "Wall end"
                              : is(anchor, "k", "wpt")       ? "Wall surface"
                              : is(anchor, "k", "open")      ? "Door or window"
                              : is(anchor, "k", "obj")       ? "Object"
                                                             : "CAD";
    const Setting f[] = {{L"Extension", "info", L"Attached to", READ_FIELD, 0, 0, 0, description},
                         {L"Extension", "action", L"Action", CHOICE, 0, 0, 0,
                          "edit=Change this extension|add=Add at coordinates|remove=Remove this "
                          "extension|detach=Detach from object"},
                         {L"Extension", "x", L"X position", DISTANCE},
                         {L"Extension", "y", L"Y position", DISTANCE},
                         {L"Extension", "center", L"Centerline", CHECK_BOX},
                         {L"Extension", "gap", L"Gap at object", DISTANCE, number(s, "extGap", 3), 0, 1200},
                         {L"Extension", "over", L"Beyond line", DISTANCE, number(s, "extOver", 3), 0, 1200},
                         {L"Extension", "defaults", L"Use default lengths", CHECK_BOX}};
    ExtensionEdit state = {NULL, d, i};
    Inspector ui = {L"Edit Extension Lines",      params,           f, COUNT(f),
                    .on_edit = extension_changed, .context = &state};
    state.ui = &ui;
    bool ok = inspect_settings(&ui);
    if (ok) {
        V q = xy(params);
        bool remove = is(params, "action", "remove"), add0 = is(params, "action", "add"),
             detach = is(params, "action", "detach");
        if (flag(params, "defaults")) {
            unset(params, "gap");
            unset(params, "over");
        }
        if (!flag(params, "center"))
            unset(params, "center");
        unset(params, "defaults");
        unset(params, "action");
        unset(params, "x");
        unset(params, "y");
        if (remove) {
            ok = dim_remove(d, i);
            if (!ok)
                notice(L"A dimension needs at least two extensions.");
        } else if (add0) {
            unset(params, "seg");
            int index = dim_insert(d, q, NULL);
            if (index < 0) {
                notice(L"The dimension has reached its extension limit.");
                ok = false;
            } else
                dim_set_option(d, "exts", index, count(params) ? copy(params) : NULL);
        } else {
            if (detach || dist(q, dim_point(d, i)) > .001) {
                dim_fix_axis(d);
                double offset = dot(sub(pt(d, "a"), q), perp(dim_axis(d)));
                if (!i)
                    setnum(d, "offset", num(d, "offset") + offset);
                dim_set_point(d, i, q);
                dim_set_option(d, "anchors", i, NULL);
            }
            dim_set_option(d, "exts", i, count(params) ? copy(params) : NULL);
        }
    }
    drop(params);
    return ok;
}
static void segment_changed(HWND h, Json *edits, void *context) {
    (void)context;
    bool reset = flag(edits, "reset");
    enable_inspector_field(h, "dx", !reset);
    enable_inspector_field(h, "dy", !reset);
    enable_inspector_field(h, "angle", !reset);
}
static bool segment_dialog(Json *d, int i, DimLayout *l) {
    Json *x = get(at(get(d, "exts"), i), "seg"), *params = x && x->kind == OBJECT ? copy(x) : node(OBJECT);
    const Setting f[] = {{L"Text", "lead", L"Before measurement", LABEL},
                         {L"Text", "trail", L"After measurement", LABEL},
                         {L"Text", "suppress", L"Hide measured number", CHECK_BOX},
                         {L"Text", "blank", L"Hide entire label", CHECK_BOX},
                         {L"Text", "dx", L"Horizontal offset", DISTANCE},
                         {L"Text", "dy", L"Vertical offset", DISTANCE},
                         {L"Text", "angle", L"Angle in degrees", DEGREES, l->angle},
                         {L"Text", "reset", L"Reset label position", CHECK_BOX}};
    Inspector ui = {L"Additional Dimension Text", params, f, COUNT(f), .on_edit = segment_changed};
    bool ok = inspect_settings(&ui);
    if (ok) {
        if (flag(params, "reset")) {
            unset(params, "dx");
            unset(params, "dy");
            unset(params, "angle");
        }
        unset(params, "reset");
        const char *strings[] = {"lead", "trail"};
        for (int k = 0; k < COUNT(strings); k++)
            if (!*trim_field(params, strings[k]))
                unset(params, strings[k]);
        if (!flag(params, "suppress"))
            unset(params, "suppress");
        if (!flag(params, "blank"))
            unset(params, "blank");
        if (count(params))
            put(dim_extension(d, i), "seg", copy(params));
        else
            unset(at(get(d, "exts"), i), "seg");
    }
    drop(params);
    return ok;
}
bool dim_specification(Json *d) {
    if (!d || !SAME(entity_group(plan(), d), "dimensions"))
        return false;
    if (app.dim_extensions && d == app.sel && !is(d, "kind", "angular")) {
        DimLayout l = dim_layout(plan(), d);
        int index = choose_extension(&l, false);
        bool ok = index >= 0 && extension_dialog(d, index, l.style);
        free_dim_layout(&l);
        if (ok) {
            dim_detach_auto(d);
            changed(true);
        }
        return true;
    }
    return dim_inspect(d);
}

bool dim_edit_command(int cmd) {
    if (cmd == DIM_DEFAULTS)
        return dim_inspect(NULL);
    if (cmd != DIM_EXTENSIONS && cmd != DIM_MARK && cmd != DIM_TEXT)
        return false;
    Json *d = app.sel;
    if (!d || !SAME(entity_group(plan(), d), "dimensions") || is(d, "kind", "angular")) {
        notice(L"Select a linear dimension first.");
        return true;
    }
    if (cmd == DIM_EXTENSIONS) {
        app.dim_extensions = !app.dim_extensions;
        update_ui();
        redraw();
        return true;
    }
    DimLayout l = dim_layout(plan(), d);
    int i = choose_extension(&l, cmd == DIM_TEXT);
    bool ok = false;
    if (i >= 0) {
        if (cmd == DIM_MARK) {
            Json *e = dim_extension(d, i);
            if (flag(e, "center"))
                unset(e, "center");
            else
                setbool(e, "center", true);
            ok = true;
        } else
            ok = segment_dialog(d, i, &l);
    }
    free_dim_layout(&l);
    if (ok) {
        dim_detach_auto(d);
        changed(true);
    }
    return true;
}
void dim_handles(Json *d, void (*visit)(void *, int, V), void *data) {
    if (!d || !get(d, "a") || dim_count(d) > DIM_MAX_POINTS)
        return;
    DimLayout l = dim_layout(plan(), d);
    if (app.dim_extensions && app.sel == d && !l.angular) {
        for (int i = 0; i < l.n; i++) {
            DimFoot f = l.feet[i];
            if (!f.extension)
                continue;
            visit(data, DIM_GAP_GRIP + f.index, f.start);
            visit(data, DIM_OVER_GRIP + f.index, f.end);
        }
    } else {
        for (int j = 0; j < dim_count(d); j++)
            visit(data, DIM_GRIP + j, dim_point(d, j));
        if (!l.angular && l.n >= 2) {
            for (int j = 0; j < l.labels; j++) {
                DimText *t = l.texts + j;
                if (t->secondary)
                    continue;
                visit(data, DIM_LABEL_GRIP + t->seg, t->center);
                visit(data, DIM_ROTATE_GRIP + t->seg,
                      add(t->center, mul(v(sin(t->angle), -cos(t->angle)), 1.1 * l.size)));
            }
            V lo = l.feet[0].foot, hi = l.feet[l.n - 1].foot, up = v(sin(l.angle), -cos(l.angle));
            visit(data, DIM_EXTEND_LOW, sub(lo, mul(l.u, l.size * 1.6)));
            visit(data, DIM_EXTEND_HIGH, add(hi, mul(l.u, l.size * 1.6)));
            visit(data, DIM_ADD_GRIP,
                  sub(add(mul(add(lo, hi), .5), mul(l.u, 2.2 * l.size)), mul(up, .2 * l.size)));
        }
    }
    free_dim_layout(&l);
}
typedef struct {
    V q;
    double best;
    int hit;
} GripQuery;
static void closest_dim_grip(void *data, int code, V p) {
    GripQuery *query = data;
    double delta = dist(query->q, p);
    if (delta < query->best) {
        query->best = delta;
        query->hit = code;
    }
}
int dim_grip(Json *d, V q) {
    if (!get(d, "a") || !SAME(entity_group(plan(), d), "dimensions"))
        return 0;
    GripQuery query = {q, (handle_radius() + 4) / fmax(.02, tool_zoom()), 0};
    dim_handles(d, closest_dim_grip, &query);
    return query.hit;
}
static double snapped_offset(Json *d, V delta) {
    V normal = perp(dim_axis(d));
    double offset = round(num(d, "offset") + dot(delta, normal));
    if (!option(app.prefs, "dimSeparationSnaps", true))
        return offset;
    Json *style = get(settings(plan()), "dimStyle");
    double start = dot(dim_point(d, 0), normal), line = start + offset;
    double tolerance = 6 / fmax(.05, tool_zoom());
    int n = dim_count(d);
    for (int i = 0; i < n && i < DIM_MAX_POINTS; i++) {
        double base = dot(dim_point(d, i), normal);
        double sign = line < base ? -1 : 1;
        for (int k = 0; k < 4; k++) {
            double target =
                base + sign * (number(style, "firstOffset", 40) + k * number(style, "separation", 20));
            if (fabs(target - line) < tolerance) {
                offset = round((target - start) * 1000) / 1000;
                tolerance = fabs(target - line);
            }
        }
    }
    return offset;
}
static bool extend_dimension(Json *d, bool low, V dest) {
    DimLayout l = dim_layout(plan(), d);
    if (l.n < 2 || l.angular) {
        free_dim_layout(&l);
        return false;
    }
    V from = l.feet[low ? 0 : l.n - 1].foot, u = l.u;
    double along = dot(sub(dest, from), u);
    free_dim_layout(&l);
    if (low ? along > -1 : along < 1)
        return false;
    const char *key = is(d, "tool", "end") || is(d, "tool", "p2p") ? "end"
                      : is(d, "tool", "auto-exterior")             ? "autoExterior"
                      : is(d, "tool", "auto-room")                 ? "autoRoom"
                      : is(d, "tool", "centerline")                ? "centerline"
                      : is(d, "tool", "interior")                  ? "interior"
                                                                   : "manual";
    Json *s = dim_defaults(plan());
    DimHits hits = locate_dims(plan(), text(d, "levelId"), &app.faces, add(from, mul(u, low ? -.5 : .5)),
                               add(from, mul(u, along)), get(get(s, "locate"), key), number(s, "reach", 24));
    drop(s);
    int count0 = dim_count(d);
    for (int i = 0; !hits.limited && i < hits.n; i++) {
        DimHit h = hits.hits[i];
        // Locating a wall may return both faces, including one already measured.
        double position = dot(sub(h.p, from), u);
        if (low ? position > -.001 : position < .001)
            continue;
        bool duplicate = false;
        for (int k = 0; k < dim_count(d); k++) {
            if (fabs(dot(sub(h.p, dim_point(d, k)), u)) < .001) {
                duplicate = true;
                break;
            }
        }
        if (duplicate)
            continue;
        int index = dim_insert(d, h.p, h.anchor);
        if (index < 0)
            break;
        if (h.center && is(d, "tool", "centerline"))
            setbool(dim_extension(d, index), "center", true);
    }
    free_dim_hits(&hits);
    return dim_count(d) > count0;
}
static bool adjust_extension(Json *d, int handle, V dest) {
    bool over = handle >= DIM_OVER_GRIP;
    int i = handle - (over ? DIM_OVER_GRIP : DIM_GAP_GRIP);
    if (i < 0 || i >= dim_count(d) || is(d, "kind", "angular"))
        return false;
    V p = dim_point(d, i), normal = perp(dim_axis(d));
    double offset = dot(sub(pt(d, "a"), p), normal) + num(d, "offset");
    V dir = mul(normal, offset < 0 ? -1 : 1);
    double distance = dot(sub(dest, p), dir) - (over ? fabs(offset) : 0);
    setnum(dim_extension(d, i), over ? "over" : "gap", fmax(0, round(distance * 100) / 100));
    return true;
}
static bool adjust_label(Json *d, int handle, V delta, V dest) {
    bool turn = handle >= DIM_ROTATE_GRIP;
    int i = handle - (turn ? DIM_ROTATE_GRIP : DIM_LABEL_GRIP);
    if (i < 0 || i >= dim_count(d) || is(d, "kind", "angular"))
        return false;
    DimLayout l = dim_layout(plan(), d);
    bool ok = false;
    for (int j = 0; j < l.labels; j++) {
        DimText t = l.texts[j];
        if (t.secondary || t.seg != i)
            continue;
        Json *ext = dim_extension(d, i), *seg = ensure(ext, "seg", OBJECT);
        if (!seg)
            break;
        if (turn) {
            V to = sub(dest, t.center);
            double step = (app.drag_shift || keydown(VK_SHIFT)) ? PI / 180 : PI / 12;
            double a = floor((atan2(to.y, to.x) + PI / 2) / step + .5) * step;
            a = atan2(sin(a), cos(a));
            if (fabs(atan2(sin(a - l.angle), cos(a - l.angle))) < 1e-6)
                unset(seg, "angle");
            else
                setnum(seg, "angle", round(a * 1e6) / 1e6);
        } else {
            V shift = sub(add(t.center, delta), t.home);
            if (length(shift) * fmax(.05, tool_zoom()) < 8) {
                unset(seg, "dx");
                unset(seg, "dy");
            } else {
                setnum(seg, "dx", round(shift.x * 100) / 100);
                setnum(seg, "dy", round(shift.y * 100) / 100);
            }
        }
        if (!count(seg))
            unset(ext, "seg");
        if (!count(ext))
            dim_set_option(d, "exts", i, NULL);
        ok = true;
        break;
    }
    free_dim_layout(&l);
    return ok;
}
bool dim_drag(Json *d, int handle, V delta, V dest, bool preview) {
    bool ctrl = app.drag_ctrl || keydown(VK_CONTROL);
    bool angular = is(d, "kind", "angular");
    int n = dim_count(d);
    if (n > DIM_MAX_POINTS || handle > DIM_ADD_GRIP)
        return false;
    if (handle == DIM_EXTEND_LOW || handle == DIM_EXTEND_HIGH) {
        if (!extend_dimension(d, handle == DIM_EXTEND_LOW, dest))
            return false;
    } else if (handle >= DIM_GAP_GRIP && handle < DIM_EXTEND_LOW) {
        if (!adjust_extension(d, handle, dest))
            return false;
    } else if (handle >= DIM_LABEL_GRIP && handle < DIM_GAP_GRIP) {
        if (!adjust_label(d, handle, delta, dest))
            return false;
    } else if (handle >= DIM_GRIP || handle == 1 || handle == 2) {
        bool insert = handle == DIM_ADD_GRIP;
        int i = handle >= DIM_GRIP ? handle - DIM_GRIP : handle == 1 ? 0 : angular ? 1 : n - 1;
        if (!insert && i >= n)
            return false;
        V q = dest;
        Json *a = NULL;
        if (!ctrl && !keydown('S') && option(app.prefs, "objectSnaps", true))
            a = dim_snap(plan(), text(d, "levelId"), dest,
                         clamp(number(app.prefs, "snapRadius", 12), 1, 80) / fmax(tool_zoom(), .02), &q);
        if (insert) {
            int index = dim_insert(d, q, a);
            drop(a);
            if (index < 0)
                return false;
        } else {
            V prev = dim_point(d, i);
            if (!angular && (i == 0 || i == n - 1))
                dim_fix_axis(d);
            V u = dim_axis(d), mv = sub(q, prev);
            double away = fabs(dot(mv, perp(u)));
            if (!preview && !angular && !a && n > 2 && away > 6 && fabs(dot(mv, u)) < away * .5) {
                if (!dim_remove(d, i))
                    return false;
            } else {
                dim_set_point(d, i, q);
                if (i == 0 && !angular)
                    setnum(d, "offset", num(d, "offset") - dot(mv, perp(u)));
                dim_set_option(d, "anchors", i, a);
            }
        }
    } else if (angular) {
        setnum(d, "offset", fmax(1, dist(dest, pt(d, "c"))));
    } else if (ctrl) {
        translate_body(d, delta);
        unset(d, "anchors");
    } else
        setnum(d, "offset", snapped_offset(d, delta));
    dim_detach_auto(d);
    return true;
}
