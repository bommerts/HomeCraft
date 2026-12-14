#include "desktop.h"
#include <ctype.h>
#include <wctype.h>

static bool contains_text(const wchar_t *value, const wchar_t *query) {
    if (!*query)
        return true;
    return value && FindNLSStringEx(LOCALE_NAME_USER_DEFAULT, FIND_FROMSTART | NORM_IGNORECASE, value, -1,
                                    query, -1, NULL, NULL, NULL, 0) >= 0;
}
static int list_index(HWND h) {
    int sel = (int)SendDlgItemMessageW(h, 11, LB_GETCURSEL, 0, 0);
    return sel < 0 ? -1 : (int)SendDlgItemMessageW(h, 11, LB_GETITEMDATA, sel, 0);
}
static int list_add(HWND h, const wchar_t *name, int index) {
    int row = (int)SendDlgItemMessageW(h, 11, LB_ADDSTRING, 0, (LPARAM)name);
    if (row >= 0)
        SendDlgItemMessageW(h, 11, LB_SETITEMDATA, row, index);
    return row;
}
Json *list_row(Json *rows, const char *label0, const char *hint) {
    Json *row = push(rows, node(OBJECT));
    setstr(row, "label", label0);
    if (hint)
        setstr(row, "hint", hint);
    return row;
}
typedef struct {
    Json *rows;
    int selected;
    const wchar_t *title, *button;
    FilterRows filter;
    DialogLayout layout;
} Chooser;
static void describe(HWND h, Chooser *c) {
    Json *row = at(c->rows, list_index(h));
    wchar_t hint[1024];
    wide(hint, COUNT(hint), text(row, "hint"));
    SetDlgItemTextW(h, 12, row ? hint : L"No matches");
    EnableWindow(GetDlgItem(h, IDOK), row && !flag(row, "disabled"));
}
static void filter_list(HWND h, Chooser *c) {
    wchar_t query[256];
    GetDlgItemTextW(h, 10, query, COUNT(query));
    SendDlgItemMessageW(h, 11, WM_SETREDRAW, FALSE, 0);
    SendDlgItemMessageW(h, 11, LB_RESETCONTENT, 0, 0);
    int selected0 = 0;
    if (c->filter) {
        while (count(c->rows))
            remove_at(c->rows, count(c->rows) - 1);
        c->filter(c->rows, query);
    }
    EACH (c->rows, i) {
        Json *row = at(c->rows, i);
        wchar_t title[1024], hint[1024];
        wide(title, COUNT(title), text(row, "label"));
        if (!c->filter && !contains_text(title, query)) {
            wide(hint, COUNT(hint), text(row, "hint"));
            if (!contains_text(hint, query))
                continue;
        }
        int index = list_add(h, title, i);
        if (c->selected == i)
            selected0 = index;
    }
    SendDlgItemMessageW(h, 11, LB_SETCURSEL, selected0, 0);
    SendDlgItemMessageW(h, 11, WM_SETREDRAW, TRUE, 0);
    InvalidateRect(GetDlgItem(h, 11), NULL, TRUE);
    describe(h, c);
}
static LRESULT CALLBACK list_keys(HWND h, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR subclass, DWORD_PTR data) {
    (void)data;
    if (msg == WM_NCDESTROY)
        RemoveWindowSubclass(h, list_keys, subclass);
    if (msg == WM_KEYDOWN && (wp == VK_UP || wp == VK_DOWN || wp == VK_NEXT || wp == VK_PRIOR)) {
        HWND list = GetDlgItem(GetParent(h), 11);
        SendMessageW(list, msg, wp, lp);
        return 0;
    }
    return DefSubclassProc(h, msg, wp, lp);
}
static INT_PTR CALLBACK chooser_proc(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    Chooser *c = (Chooser *)GetWindowLongPtrW(h, DWLP_USER);
    if (msg == WM_INITDIALOG) {
        c = (Chooser *)lp;
        SetWindowLongPtrW(h, DWLP_USER, lp);
        SetWindowTextW(h, c->title);
        if (c->button)
            SetDlgItemTextW(h, IDOK, c->button);
        SendDlgItemMessageW(h, 10, EM_SETLIMITTEXT, 255, 0);
        SetWindowSubclass(GetDlgItem(h, 10), list_keys, 1, 0);
        static const DialogAnchor anchors[] = {{10, GROW_X},
                                               {11, GROW_X | GROW_Y},
                                               {12, GROW_X | MOVE_Y},
                                               {IDOK, MOVE_X | MOVE_Y},
                                               {IDCANCEL, MOVE_X | MOVE_Y}};
        init_dialog_layout(h, &c->layout, anchors, COUNT(anchors));
        filter_list(h, c);
        return TRUE;
    }
    if (c && size_dialog(h, &c->layout, msg, wp, lp))
        return TRUE;
    if (!c || msg != WM_COMMAND)
        return FALSE;
    int control = LOWORD(wp), event = HIWORD(wp);
    if (control == 10 && event == EN_CHANGE)
        filter_list(h, c);
    else if (control == 11 && event == LBN_SELCHANGE)
        describe(h, c);
    else if (control == IDCANCEL)
        EndDialog(h, 0);
    else if (control == IDOK || (control == 11 && event == LBN_DBLCLK)) {
        int index = list_index(h);
        if (index >= 0 && !flag(at(c->rows, index), "disabled"))
            EndDialog(h, index + 1);
    } else
        return FALSE;
    return TRUE;
}
int choose_item(HWND owner, const wchar_t *title, Json *rows, int initial, const wchar_t *button) {
    return choose_filtered(owner, title, rows, initial, button, NULL);
}
int choose_filtered(HWND owner, const wchar_t *title, Json *rows, int initial, const wchar_t *button,
                    FilterRows filter) {
    if (visiting_specs())
        return -1;
    Chooser c = {rows, initial, title, button, filter};
    INT_PTR r =
        native_dialog(app.instance, MAKEINTRESOURCEW(206), owner ? owner : app.main, chooser_proc, (LPARAM)&c);
    return r > 0 ? (int)r - 1 : -1;
}

static bool parse_scalar(const char *s, double *value, bool factor) {
    while (isspace((unsigned char)*s))
        s++;
    const char *digits = (*s == '+' || *s == '-') ? s + 1 : s;
    if (!isdigit((unsigned char)*digits) && *digits != '.')
        return false;
    if (strpbrk(s, factor ? "eExX" : "xX"))
        return false;
    char *end;
    double x = strtod(s, &end);
    if (s == end || !isfinite(x))
        return false;
    while (isspace((unsigned char)*end))
        end++;
    if (*end)
        return false;
    *value = x;
    return true;
}
static bool field_literal(const char *s, int type, Units u, double *out) {
    if (type == PAPER_LENGTH || type == PAPER_HEIGHT) {
        type = DISTANCE;
        u = u >= MM ? MM : INCHES;
    }
    if (type == DISTANCE || type == POSITIVE) {
        for (const char *p = s; *p; p++)
            if (*p == '/' && p != s && isspace((unsigned char)p[-1]))
                return false;
        return read_length(s, u, out);
    }
    if (type == DEGREES || type == ANGLE_VALUE || type == PITCH_ANGLE)
        return read_angle_degrees(s, out);
    return parse_scalar(s, out, false);
}
/* One operation per field. A slash without a preceding space belongs to
   a fraction. A hyphen following the feet mark separates feet and inches. */
bool read_field_number(const char *s, int type, Units u, double *out) {
    char buf[512];
    if (!s || !out || strlen(s) >= sizeof buf)
        return false;
    while (isspace((unsigned char)*s))
        s++;
    int n = (int)strlen(s);
    while (n && isspace((unsigned char)s[n - 1]))
        n--;
    if (!n)
        return false;
    memcpy(buf, s, n);
    buf[n] = 0;
    if (field_literal(buf, type, u, out))
        return true;
    for (int i = n - 1; i > 0; i--) {
        char op = buf[i];
        if (op != '+' && op != '-' && op != '*' && (op != '/' || !isspace((unsigned char)buf[i - 1])))
            continue;
        int last = i;
        while (last > 0 && isspace((unsigned char)buf[last - 1]))
            last--;
        if (!last || (op == '-' && buf[last - 1] == '\''))
            continue;
        char tail = buf[last];
        buf[last] = 0;
        double a = 0, b = 0;
        const char *right = buf + i + 1;
        bool ok = field_literal(buf, type, u, &a);
        if (op == '+' || op == '-')
            ok = ok && field_literal(right, type, u, &b);
        else if (op == '*')
            ok = (ok && parse_scalar(right, &b, true)) ||
                 (parse_scalar(buf, &a, true) && field_literal(right, type, u, &b));
        else
            ok = ok && parse_scalar(right, &b, true) && b != 0;
        buf[last] = tail;
        if (ok) {
            *out = op == '+' ? a + b : op == '-' ? a - b : op == '*' ? a * b : a / b;
            return isfinite(*out);
        }
    }
    return false;
}

static int dialog_units = -1, dialog_fraction = 0;
static bool dialog_dms;
static Units field_units(void) {
    return dialog_units < 0 ? units(plan()) : (Units)dialog_units;
}
static void number_style_changed(HWND h, Json *edits, void *context) {
    Json *choice = get(edits, "units") ? edits : context;
    const char *value = text(choice, "units");
    bool use_plan = !*value || SAME(value, "auto");
    enable_inspector_field(h, "fraction",
                           use_plan ? units(plan()) < MM : SAME(value, "in") || SAME(value, "ft-in"));
}
static void number_style(HWND h) {
    Json *draft = node(OBJECT);
    if (dialog_units >= 0)
        setstr(draft, "units", unit_names[dialog_units]);
    if (dialog_fraction) {
        char buf[16];
        snprintf(buf, sizeof buf, "%d", dialog_fraction);
        setstr(draft, "fraction", buf);
    }
    setstr(draft, "angle", dialog_dms ? "dms" : "decimal");
    const Setting options[] = {
        {L"Format", "units", L"Distances", CHOICE, 0, 0, 0,
         "auto=Use plan units|ft-in=Feet and inches|in=Inches|mm=Millimeters|cm=Centimeters|m=Meters"},
        {L"Format", "fraction", L"Inch precision", CHOICE, 0, 0, 0,
         "0=Use plan precision|2=1/2|4=1/4|8=1/8|16=1/16|32=1/32|64=1/64"},
        {L"Format", "angle", L"Angles", CHOICE, 0, 0, 0,
         "decimal=Decimal degrees|dms=Degrees, minutes, seconds"},
        {L"Format", "duration", L"Applies to", READ_FIELD, 0, 0, 0, "Dialogs during this session"}};
    Inspector ui = {L"Dialog Number and Angle Style", draft, options, COUNT(options), h};
    ui.on_edit = number_style_changed;
    ui.context = draft;
    if (inspect_settings(&ui)) {
        dialog_units = -1;
        for (int k = FEET; k <= METERS; k++)
            if (is(draft, "units", unit_names[k]))
                dialog_units = k;
        dialog_fraction = atoi(text(draft, "fraction"));
        dialog_dms = is(draft, "angle", "dms");
    }
    drop(draft);
}
bool parse_setting(const Setting *f, const char *s, Units units0, Json **out) {
    *out = NULL;
    if (f->type == LABEL || f->type == CHOICE || f->type == HEX_COLOR) {
        if (f->type == HEX_COLOR && *s && !valid_color(s))
            return false;
        *out = string_value(s);
        return true;
    }
    if (f->type == CHECK_BOX) {
        if (!SAME(s, "0") && !SAME(s, "1"))
            return false;
        *out = node(J_BOOL);
        (*out)->number = SAME(s, "1");
        return true;
    }
    double x;
    if (f->type == PAPER_HEIGHT) {
        char *end;
        x = strtod(s, &end);
        bool numeric = end != s;
        while (isspace((unsigned char)*end))
            end++;
        if (!numeric || _strnicmp(end, "pt", 2) || end[2 + strspn(end + 2, " \t\r\n")]) {
            if (!read_field_number(s, PAPER_LENGTH, units0, &x))
                return false;
            x *= 72. / .718;
        }
    } else if (!read_field_number(s, f->type, units0, &x) || (f->type == POSITIVE && x <= 0) ||
               (f->type == INTEGER && floor(x) != x))
        return false;
    if (f->type == PITCH_ANGLE) {
        if (x < 0 || x >= 90)
            return false;
        x = 12 * tan(x * PI / 180);
        if (fabs(x - f->min) < 1e-8)
            x = f->min;
        if (fabs(x - f->max) < 1e-8)
            x = f->max;
    }
    if (!isfinite(x) || fabs(x) > 1e7 || (f->min < f->max && (x < f->min || x > f->max)))
        return false;
    *out = node(NUMBER);
    (*out)->number = f->type == DEGREES ? x * PI / 180 : x;
    return true;
}

enum { ROWS = 9, FIELD_ID = 300, LABEL_ID = 400, SWATCH_ID = 500, LIST_SASH = 40, PREVIEW_SASH = 41 };
typedef struct {
    DialogLayout frame;
    bool compact;
    int list_width, preview_width;
    int left, extra;
    int origin, start, dragging;
} InspectorColumns;
typedef struct {
    Inspector *options;
    Json *changes;
    int page, shown[ROWS], original[ROWS], n;
    bool updating, quiet, pitch_degrees;
    SpecPreview preview;
    MaterialMap samples[2];
    Setting *material_fields;
    int fixed_count;
    HWND pane;
    Json *schema;
    V last;
    InspectorColumns columns;
    wchar_t active_page[256];
} InspectorState;
static void focus_field(HWND h, InspectorState *s) {
    for (int i = 0; i < s->n; i++) {
        HWND field = GetDlgItem(h, FIELD_ID + i);
        int type = s->options->fields[s->shown[i]].type;
        if (!field || !IsWindowEnabled(field) || type == CHECK_BOX || type == ACTION_FIELD ||
            type == READ_FIELD)
            continue;
        SendMessageW(h, WM_NEXTDLGCTL, (WPARAM)field, TRUE);
        if (type != CHOICE)
            SendMessageW(field, EM_SETSEL, 0, -1);
        return;
    }
    SendMessageW(h, WM_NEXTDLGCTL, (WPARAM)GetDlgItem(h, 11), TRUE);
}
static LRESULT CALLBACK page_keys(HWND child, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR sid, DWORD_PTR data) {
    (void)data;
    if (msg == WM_NCDESTROY)
        RemoveWindowSubclass(child, page_keys, sid);
    if ((msg == WM_GETDLGCODE || msg == WM_KEYDOWN) && (wp == VK_TAB || wp == VK_F6) &&
        GetKeyState(VK_CONTROL) < 0 && GetKeyState(VK_MENU) >= 0) {
        if (msg == WM_GETDLGCODE)
            return DefSubclassProc(child, msg, wp, lp) | DLGC_WANTMESSAGE;
        HWND h = GetParent(child), list = GetDlgItem(h, 11);
        InspectorState *s = (InspectorState *)GetWindowLongPtrW(h, DWLP_USER);
        int n = (int)SendMessageW(list, LB_GETCOUNT, 0, 0);
        int row = (int)SendMessageW(list, LB_GETCURSEL, 0, 0);
        if (s && n > 1 && row >= 0) {
            int next = (row + (GetKeyState(VK_SHIFT) < 0 ? n - 1 : 1)) % n;
            int first = (int)SendMessageW(list, LB_GETITEMDATA, next, 0);
            SendMessageW(list, LB_SETCURSEL, next, 0);
            SendMessageW(h, WM_COMMAND, MAKEWPARAM(11, LBN_SELCHANGE), (LPARAM)list);
            if (s->page == first)
                focus_field(h, s);
        }
        return 0;
    }
    return DefSubclassProc(child, msg, wp, lp);
}
static Json *current_value(InspectorState *s, const Setting *f) {
    Json *val = get(s->changes, f->path);
    if (!val)
        val = property(s->options->target, f->path);
    return val ? val : property(s->options->defaults, f->path);
}
// Choices use a stable stored value. Labels may change independently.
bool field_choice(const Setting *f, int index, char *value, size_t capacity, wchar_t title[256]) {
    if (index < 0)
        return false;
    if (f->items) {
        Json *item = at(f->items, index);
        if (!item)
            return false;
        const char *key = item->kind == STRING ? str(item) : id(item);
        const char *name = *text(item, "label") ? text(item, "label") : text(item, "name");
        if (strlen(key) >= capacity)
            return false;
        strcpy(value, key);
        wide(title, 256, *name ? name : key);
        return true;
    }
    const char *p = f->options;
    if (!p)
        return false;
    for (int i = 0; i < index; i++) {
        p = strchr(p, '|');
        if (!p)
            return false;
        p++;
    }
    size_t n = strcspn(p, "|");
    const char *eq = memchr(p, '=', n);
    size_t m = eq ? (size_t)(eq - p) : n;
    if (m >= capacity || n >= 512)
        return false;
    memcpy(value, p, m);
    value[m] = 0;
    char label0[512];
    if (eq) {
        size_t size = n - m - 1;
        memcpy(label0, eq + 1, size);
        label0[size] = 0;
    } else
        strcpy(label0, value);
    wide(title, 256, label0);
    return true;
}
static void field_length(wchar_t *data, int cap, double number0) {
    char buf[64];
    int fraction = dialog_fraction ? dialog_fraction : plan_fraction(plan());
    int decimals = plan_decimals(plan());
    format_measurement(buf, number0, field_units(), fraction, decimals);
    wide(data, cap, buf);
}
static void fill_control(HWND input, InspectorState *state, int slot, const Setting *f) {
    if (f->type == ACTION_FIELD) {
        wchar_t label[256];
        wide(label, COUNT(label), f->options ? f->options : "Apply");
        SetWindowTextW(input, label);
        return;
    }
    Json *value = current_value(state, f);
    bool batch = state->options->mixed != NULL;
    bool mixed = batch && flag(state->options->mixed, f->path) && !get(state->changes, f->path);
    bool check = f->type == CHECK_BOX, select = f->type == CHOICE;
    double number0 = value && (value->kind == NUMBER || value->kind == J_BOOL) ? value->number : f->initial;
    wchar_t data[1024];
    if (check)
        SendMessageW(input, BM_SETCHECK, mixed ? BST_INDETERMINATE : number0 ? BST_CHECKED : BST_UNCHECKED, 0);
    else if (select) {
        SendMessageW(input, CB_RESETCONTENT, 0, 0);
        int current = -1;
        for (int i = 0; i < 4096; i++) {
            char key[512];
            if (!field_choice(f, i, key, sizeof key, data))
                break;
            int pos = (int)SendMessageW(input, CB_ADDSTRING, 0, (LPARAM)data);
            if (pos < 0)
                break;
            if (value                    ? SAME(key, str(value))
                : f->items && f->options ? SAME(key, f->options)
                                         : i == (int)f->initial)
                current = pos;
        }
        if (!mixed && current < 0 && value && *str(value)) {
            wide(data, COUNT(data), str(value));
            current = (int)SendMessageW(input, CB_ADDSTRING, 0, (LPARAM)data);
        }
        if (batch) {
            int unchanged = (int)SendMessageW(input, CB_ADDSTRING, 0, (LPARAM)L"No Change");
            if (unchanged >= 0) {
                SendMessageW(input, CB_SETITEMDATA, unchanged, -2);
                if (mixed)
                    current = unchanged;
            }
        }
        SendMessageW(input, CB_SETCURSEL, current, 0);
    } else {
        if (mixed)
            wcscpy(data, L"No Change");
        else if (f->type == READ_FIELD) {
            if (!f->options && value && value->kind == NUMBER)
                swprintf(data, COUNT(data), L"%.10g", number0);
            else
                wide(data, COUNT(data), f->options ? f->options : str(value));
            SendMessageW(input, EM_SETREADONLY, TRUE, 0);
        } else if (f->type == LABEL || f->type == HEX_COLOR)
            wide(data, COUNT(data), value ? str(value) : f->options ? f->options : "");
        else if (f->type == PAPER_LENGTH || f->type == PAPER_HEIGHT) {
            char length0[64];
            double paper0 = f->type == PAPER_HEIGHT ? number0 * .718 / 72. : number0;
            format_measurement(length0, paper0, units(plan()) >= MM ? MM : INCHES, 64, 1);
            wide(data, COUNT(data), length0);
        } else if (f->type == DISTANCE || f->type == POSITIVE) {
            field_length(data, COUNT(data), number0);
        } else if (f->type == ROOF_PITCH && state->pitch_degrees) {
            double degrees = atan(number0 / 12) * 180 / PI;
            if (dialog_dms) {
                char buf[64];
                format_dms(buf, degrees);
                wide(data, COUNT(data), buf);
            } else
                swprintf(data, COUNT(data), L"%.10g", degrees);
        } else if (dialog_dms && (f->type == DEGREES || f->type == ANGLE_VALUE)) {
            char buf[64];
            format_dms(buf, f->type == DEGREES ? number0 * 180 / PI : number0);
            wide(data, COUNT(data), buf);
        } else
            swprintf(data, COUNT(data), L"%.10g", f->type == DEGREES ? number0 * 180 / PI : number0);
        SetWindowTextW(input, data);
        SendMessageW(input, EM_SETLIMITTEXT, 1023, 0);
        SendMessageW(input, EM_SETMODIFY, FALSE, 0);
    }
    state->original[slot] = (int)SendMessageW(input,
                                              select  ? CB_GETCURSEL
                                              : check ? BM_GETCHECK
                                                      : EM_GETMODIFY,
                                              0, 0);
}
/* For dependent values set by on_edit. Refresh only the field that was
   computed, so partially typed values in the other controls are retained. */
void refresh_inspector_field(HWND h, const char *path) {
    InspectorState *s = (InspectorState *)GetWindowLongPtrW(h, DWLP_USER);
    if (!s)
        return;
    for (int i = 0; i < s->n; i++) {
        const Setting *field0 = s->options->fields + s->shown[i];
        if (SAME(field0->path, path)) {
            bool before = s->updating;
            s->updating = true;
            fill_control(GetDlgItem(h, FIELD_ID + i), s, i, field0);
            s->updating = before;
            return;
        }
    }
}
Json *inspector_draft(Json *initial, Json *changes) {
    Json *draft = copy(initial);
    EACH (changes, i) {
        Json *v0 = at(changes, i);
        assign_property(draft, v0->key, copy(v0));
    }
    return draft;
}
void sync_inspector_field(HWND h, Json *initial, Json *changes, Json *next, const char *key) {
    Json *current = get(changes, key);
    if (!current)
        current = property(initial, key);
    Json *value = property(next, key);
    if (value && (!current || value->kind != current->kind || fabs(value->number - current->number) > 1e-7 ||
                  !SAME(str(current), str(value)))) {
        put(changes, key, copy(value));
        refresh_inspector_field(h, key);
    }
}
void enable_inspector_field(HWND h, const char *path, bool enabled) {
    InspectorState *s = (InspectorState *)GetWindowLongPtrW(h, DWLP_USER);
    if (!s)
        return;
    for (int i = 0; i < s->n; i++)
        if (SAME(s->options->fields[s->shown[i]].path, path)) {
            EnableWindow(GetDlgItem(h, FIELD_ID + i), enabled);
            EnableWindow(GetDlgItem(h, LABEL_ID + i), enabled);
            HWND swatch = GetDlgItem(h, SWATCH_ID + i);
            if (swatch)
                EnableWindow(swatch, enabled);
            return;
        }
}
static RECT dialog_rect(HWND h, int x, int y, int w, int height) {
    RECT r = {x, y, x + w, y + height};
    MapDialogRect(h, &r);
    return r;
}
static void position_control(HWND h, int id0, RECT r) {
    HWND child = GetDlgItem(h, id0);
    if (child)
        MoveWindow(child, r.left, r.top, r.right - r.left, r.bottom - r.top, TRUE);
}
// The field rows are created again whenever the page changes. Always calculate
// their bounds from the current columns so an edit survives a window resize.
static void field_bounds(HWND h, InspectorState *s, int slot, int type, RECT *l, RECT *r, RECT *button) {
    int y = 28 + 21 * slot;
    *l = dialog_rect(h, 154, y + 2, 121, 16);
    *r = dialog_rect(h, 278, y, type == HEX_COLOR ? 116 : 151, type == CHOICE ? 160 : 16);
    *button = dialog_rect(h, 397, y, 32, 16);
    int left = s->columns.left, extra = s->columns.extra;
    l->left += left;
    l->right += left + extra / 3;
    r->left += left + extra / 3;
    r->right += left + extra;
    OffsetRect(button, left + extra, 0);
}
static void field_control(HWND h, InspectorState *state, int slot, const Setting *f) {
    wchar_t pitch_label[128];
    const wchar_t *caption = f->label;
    if (f->type == ROOF_PITCH) {
        swprintf(pitch_label, COUNT(pitch_label), L"%ls (%ls)", f->label,
                 state->pitch_degrees ? L"degrees" : L"rise in 12");
        caption = pitch_label;
    }
    bool batch = state->options->mixed != NULL;
    RECT l, r, button;
    field_bounds(h, state, slot, f->type, &l, &r, &button);
    HFONT font = (HFONT)SendMessageW(h, WM_GETFONT, 0, 0);
    HWND title =
        CreateWindowW(L"STATIC", caption, WS_CHILD | WS_VISIBLE | SS_NOPREFIX, l.left, l.top, l.right - l.left,
                      l.bottom - l.top, h, (HMENU)(INT_PTR)(LABEL_ID + slot), app.instance, NULL);
    bool check = f->type == CHECK_BOX, select = f->type == CHOICE;
    bool action = f->type == ACTION_FIELD;
    DWORD style = WS_CHILD | WS_VISIBLE | WS_TABSTOP |
                  (action   ? BS_PUSHBUTTON
                   : check  ? (batch ? BS_AUTO3STATE : BS_AUTOCHECKBOX)
                   : select ? CBS_DROPDOWNLIST | WS_VSCROLL
                            : ES_AUTOHSCROLL);
    HWND input = CreateWindowExW(check || select || action ? 0 : WS_EX_CLIENTEDGE,
                                 check || action ? L"BUTTON"
                                 : select        ? L"COMBOBOX"
                                                 : L"EDIT",
                                 L"", style, r.left, r.top, r.right - r.left, r.bottom - r.top, h,
                                 (HMENU)(INT_PTR)(FIELD_ID + slot), app.instance, NULL);
    SendMessageW(title, WM_SETFONT, (WPARAM)font, TRUE);
    SendMessageW(input, WM_SETFONT, (WPARAM)font, TRUE);
    theme_control(input);
    SetWindowSubclass(input, page_keys, 2, 0);
    if (f->type == HEX_COLOR) {
        HWND picker =
            CreateWindowW(L"BUTTON", L"Pick...", WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON,
                          button.left, button.top, button.right - button.left, button.bottom - button.top, h,
                          (HMENU)(INT_PTR)(SWATCH_ID + slot), app.instance, NULL);
        SendMessageW(picker, WM_SETFONT, (WPARAM)font, TRUE);
        theme_control(picker);
        SetWindowSubclass(picker, page_keys, 2, 0);
    }
    fill_control(input, state, slot, f);
}
static void refresh_finish(HWND h, InspectorState *s) {
    s->updating = true;
    Json *work = s->options->target;
    bool texture = *text(work, "texture") != 0;
    for (int i = 0; i < s->n; i++) {
        const Setting *f = s->options->fields + s->shown[i];
        const char *key = f->path;
        HWND input = GetDlgItem(h, FIELD_ID + i);
        bool enabled = true;
        if (SAME(key, "_edit.useImage"))
            enabled = !strncmp(text(work, "texture"), "asset:", 6) && *text(work, "imageColor");
        else if (SAME(key, "_edit.pattern.rowOffset"))
            enabled = is(property(work, "_edit.pattern"), "type", "grid-offset") ||
                      is(property(work, "_edit.pattern"), "type", "grid-step");
        else if (SAME(key, "patternSync") || SAME(key, "_edit.width") || SAME(key, "_edit.height") ||
                 SAME(key, "_edit.retain") || SAME(key, "_edit.x") || SAME(key, "_edit.y") ||
                 SAME(key, "angle") || SAME(key, "bump") || SAME(key, "_edit.blend") || SAME(key, "tint"))
            enabled = texture;
        EnableWindow(input, enabled);
        HWND picker = GetDlgItem(h, SWATCH_ID + i);
        if (picker)
            EnableWindow(picker, enabled);
        if (GetFocus() != input || f->type == CHECK_BOX)
            fill_control(input, s, i, f);
    }
    s->updating = false;
}
// Different controls describe the same ceiling or floor datum. Keep the
// latest edit so a later adjustment on another page cannot be overwritten.
static void record_room_change(InspectorState *s, const char *path) {
    Json *e = s->changes;
    const char *groups[][5] = {{"ceiling.height", "_rough", "_finished", "_ceilingElevation", "followHeight"},
                               {"structure.floorOffset", "_floorElevation"},
                               {"_flat", "ceiling.type"},
                               {"structure.floorFinish", "_resetFinish"},
                               {"ceiling.finish", "_resetCeilingFinish"}};
    for (int i = 0; i < COUNT(groups); i++)
        for (int j = 0; j < COUNT(groups[i]) && groups[i][j]; j++)
            if (SAME(path, groups[i][j])) {
                for (int k = 0; k < COUNT(groups[i]) && groups[i][k]; k++)
                    if (k != j)
                        unset(e, groups[i][k]);
                return;
            }
}
static void page_list(HWND h, InspectorState *s);
static void update_texture_fields(InspectorState *s) {
    s->options->count =
        s->fixed_count + texture_fields(s->options->target, s->material_fields + s->fixed_count);
}
bool no_change_text(const wchar_t *value) {
    while (iswspace(*value))
        value++;
    size_t n = wcslen(value);
    while (n && iswspace(value[n - 1]))
        n--;
    return (n == 1 && towlower(*value) == L'n') || (n == 9 && !_wcsnicmp(value, L"No Change", 9));
}
static bool collect_fields(HWND h, InspectorState *state) {
    for (int i = 0; i < state->n; i++) {
        const Setting *f = state->options->fields + state->shown[i];
        if (f->type == READ_FIELD || f->type == ACTION_FIELD)
            continue;
        HWND input = GetDlgItem(h, FIELD_ID + i);
        wchar_t data[1024];
        char buf[4096];
        if (f->type == CHOICE || f->type == CHECK_BOX) {
            int previous = state->original[i];
            int value = (int)SendMessageW(input, f->type == CHOICE ? CB_GETCURSEL : BM_GETCHECK, 0, 0);
            if (value == previous)
                continue;
            if (state->options->mixed &&
                (f->type == CHECK_BOX ? value == BST_INDETERMINATE
                                      : SendMessageW(input, CB_GETITEMDATA, value, 0) == -2)) {
                unset(state->changes, f->path);
                state->original[i] = value;
                continue;
            }
            if (f->type == CHECK_BOX)
                strcpy(buf, value ? "1" : "0");
            else if (!field_choice(f, value, buf, sizeof buf, data))
                continue;
            state->original[i] = value;
        } else {
            if (!SendMessageW(input, EM_GETMODIFY, 0, 0))
                continue;
            GetWindowTextW(input, data, COUNT(data));
            if (state->options->mixed && (f->type != LABEL || flag(state->options->mixed, f->path)) &&
                no_change_text(data)) {
                unset(state->changes, f->path);
                continue;
            }
            if (!WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, data, -1, buf, sizeof buf, NULL, NULL))
                return false;
        }
        Json *value;
        Setting input_field = *f;
        if (f->type == ROOF_PITCH && state->pitch_degrees)
            input_field.type = PITCH_ANGLE;
        bool paper0 = f->type == PAPER_LENGTH || f->type == PAPER_HEIGHT;
        if (!parse_setting(&input_field, buf, paper0 ? units(plan()) : field_units(), &value)) {
            if (state->quiet)
                return false;
            wchar_t info[256];
            if (f->type == HEX_COLOR)
                wcscpy(info, L"Enter a color such as #347ABC.");
            else if (paper0)
                wcscpy(info,
                       f->type == PAPER_HEIGHT
                           ? L"Enter a character height such as 1/8 in, 3 mm or 10 pt."
                           : L"Enter a paper measurement such as 1/8 in or 3 mm within the allowed range.");
            else if (input_field.type == PITCH_ANGLE)
                swprintf(info, COUNT(info), L"Enter a pitch from %.5g to %.5g degrees.",
                         atan(f->min / 12) * 180 / PI, atan(f->max / 12) * 180 / PI);
            else if (f->min < f->max && f->type != DISTANCE && f->type != POSITIVE)
                swprintf(info, COUNT(info), L"Enter %ls from %g to %g.",
                         f->type == INTEGER ? L"a whole number" : L"a number", f->min, f->max);
            else
                wcscpy(info, L"Check the measurement or number and its allowed range.");
            SetDlgItemTextW(h, 13, info);
            SetFocus(input);
            SendMessageW(input, EM_SETSEL, 0, -1);
            return false;
        }
        if (get(state->schema, "_rough")) {
            record_room_change(state, f->path);
            if (f->type == DISTANCE || f->type == POSITIVE)
                SendMessageW(input, EM_SETMODIFY, FALSE, 0);
        }
        if (state->options->material) {
            change_finish(state->options->target, f->path, value);
            if (SAME(f->path, "texture") && state->material_fields) {
                update_texture_fields(state);
                page_list(h, state);
            }
            for (int j = 0; j < COUNT(state->samples); j++)
                free_material_map(state->samples + j);
            if (f->type != CHOICE && f->type != CHECK_BOX)
                SendMessageW(input, EM_SETMODIFY, FALSE, 0);
        } else
            put(state->changes, f->path, value);
    }
    SetDlgItemTextW(h, 13, L"");
    if (state->options->on_edit && !state->updating) {
        state->updating = true;
        state->options->on_edit(h, state->changes, state->options->context);
        state->updating = false;
        if (state->options->validation_error) {
            SetDlgItemTextW(h, 13, state->options->validation_error);
            return false;
        }
    }
    return true;
}
static void page_preview(HWND h, InspectorState *s);
static void show_page(HWND h, InspectorState *s, int start) {
    s->updating = true;
    for (int i = 0; i < s->n; i++) {
        HWND field0 = GetDlgItem(h, FIELD_ID + i);
        DestroyWindow(field0);
        DestroyWindow(GetDlgItem(h, LABEL_ID + i));
        HWND picker = GetDlgItem(h, SWATCH_ID + i);
        if (picker)
            DestroyWindow(picker);
    }
    s->page = start;
    s->n = 0;
    if (start < 0)
        SetDlgItemTextW(h, 12, L"No matching settings");
    else {
        const Setting *fields = s->options->fields;
        int row = (int)SendDlgItemMessageW(h, 11, LB_GETCURSEL, 0, 0);
        if (row >= 0 && SendDlgItemMessageW(h, 11, LB_GETTEXTLEN, row, 0) < COUNT(s->active_page))
            SendDlgItemMessageW(h, 11, LB_GETTEXT, row, (LPARAM)s->active_page);
        SetDlgItemTextW(h, 12, fields[start].page);
        for (int i = start; i < s->options->count && s->n < ROWS && !wcscmp(fields[i].page, fields[start].page);
             i++) {
            s->shown[s->n] = i;
            field_control(h, s, s->n++, fields + i);
        }
    }
    s->updating = false;
    if (s->options->material)
        refresh_finish(h, s);
    if (s->pane)
        page_preview(h, s);
    if (s->options->on_edit && start >= 0) {
        s->updating = true;
        s->options->on_edit(h, s->changes, s->options->context);
        s->updating = false;
    }
}
static void page_list(HWND h, InspectorState *s) {
    wchar_t query[256];
    GetDlgItemTextW(h, 10, query, COUNT(query));
    const Setting *fields = s->options->fields;
    SendDlgItemMessageW(h, 11, LB_RESETCONTENT, 0, 0);
    int best = 0;
    for (int i = 0; i < s->options->count;) {
        const wchar_t *name = fields[i].page;
        int part = 0;
        while (i < s->options->count && !wcscmp(fields[i].page, name)) {
            int first = i;
            bool match = contains_text(name, query);
            while (i < s->options->count && i - first < ROWS && !wcscmp(fields[i].page, name)) {
                if (contains_text(fields[i].label, query))
                    match = true;
                i++;
            }
            part++;
            if (!match)
                continue;
            wchar_t title[256];
            if (part > 1)
                swprintf(title, COUNT(title), L"%ls (%d)", name, part);
            else
                swprintf(title, COUNT(title), L"%ls", name);
            int row = list_add(h, title, first);
            if (first == s->page ||
                (s->page < 0 && s->options->initial_page && !wcscmp(title, s->options->initial_page)))
                best = row;
        }
    }
    SendDlgItemMessageW(h, 11, LB_SETCURSEL, best, 0);
}
static void filter_pages(HWND h, InspectorState *s) {
    if (!collect_fields(h, s))
        return;
    page_list(h, s);
    show_page(h, s, list_index(h));
}
enum {
    PREVIEW_PANE = 30,
    PREVIEW_MODE,
    PREVIEW_FIT,
    PREVIEW_ORBIT,
    PREVIEW_COLOR,
    PREVIEW_WEIGHT,
    PREVIEW_TIMER
};
static int last_technique;
static bool flat_preview(InspectorState *s) {
    if (s->options->material)
        return s->preview.technique >= 4;
    return !s->preview.ground.valid || s->preview.technique >= 3;
}
static void page_preview(HWND h, InspectorState *s) {
    if (s->options->material) {
        InvalidateRect(s->pane, NULL, FALSE);
        return;
    }
    if (!s->preview.room.valid || s->page < 0)
        return;
    const wchar_t *page = s->options->fields[s->page].page;
    bool section =
        !wcscmp(page, L"Structure") || !wcscmp(page, L"Ceiling") || !wcscmp(page, L"Tray and coffers");
    if (section != (s->preview.technique == 4)) {
        s->preview.technique = section ? 4 : last_technique;
        preview_reset(&s->preview);
        SendDlgItemMessageW(h, PREVIEW_MODE, CB_SETCURSEL, s->preview.technique, 0);
    }
    SetTimer(h, PREVIEW_TIMER, 1, NULL);
}
static void refresh_room_fields(HWND h, InspectorState *s) {
    RoomSection d = s->preview.room;
    if (!d.valid || s->options->mixed || !get(s->schema, "_rough"))
        return;
    Json *edits = s->changes, *t = find_id(get(s->preview.plan, "roomTags"), id(app.sel));
    Json *c = get(t, "ceiling");
    if (get(edits, "_rough") || get(edits, "_finished") || get(edits, "_ceilingElevation")) {
        setnum(edits, "ceiling.height", number(c, "height", d.ceiling));
        unset(edits, "_rough");
        unset(edits, "_finished");
        unset(edits, "_ceilingElevation");
    }
    if (get(edits, "_floorElevation")) {
        setnum(edits, "structure.floorOffset", d.floor);
        unset(edits, "_floorElevation");
    }
    s->updating = true;
    for (int i = 0; i < s->n; i++) {
        const Setting *f = s->options->fields + s->shown[i];
        const char *key = f->path;
        HWND field0 = GetDlgItem(h, FIELD_ID + i);
        if (f->type == CHECK_BOX) {
            bool state;
            if (SAME(key, "_resetCeilingFinish"))
                state = !get(c, "finish");
            else if (SAME(key, "_resetFinish"))
                state = !property(t, "structure.floorFinish");
            else if (SAME(key, "followHeight"))
                state = !get(c, "height");
            else if (SAME(key, "_flat"))
                state = !is(c, "type", "vaulted") && !is(c, "type", "cathedral") && !is(c, "type", "none");
            else if (SAME(key, "ceiling.followRoof"))
                state = option(c, "followRoof", true);
            else
                continue;
            s->original[i] = state ? BST_CHECKED : BST_UNCHECKED;
            SendMessageW(field0, BM_SETCHECK, s->original[i], 0);
        } else if (SAME(key, "ceiling.type")) {
            char option0[32];
            wchar_t title[256];
            for (int j = 0; field_choice(f, j, option0, sizeof option0, title); j++)
                if (SAME(option0, *text(c, "type") ? text(c, "type") : "flat")) {
                    s->original[i] = j;
                    SendMessageW(field0, CB_SETCURSEL, j, 0);
                    break;
                }
        } else if ((f->type == DISTANCE || f->type == POSITIVE) && GetFocus() != field0) {
            double v0;
            if (SAME(key, "_rough"))
                v0 = d.ceiling - d.floor + d.floor_finish;
            else if (SAME(key, "_finished"))
                v0 = d.ceiling - d.floor - d.finish;
            else if (SAME(key, "_ceilingElevation"))
                v0 = d.base + d.ceiling;
            else if (SAME(key, "_floorElevation"))
                v0 = d.base + d.floor;
            else if (SAME(key, "structure.floorOffset"))
                v0 = d.floor;
            else if (SAME(key, "structure.floorFinish"))
                v0 = d.floor_finish;
            else if (SAME(key, "ceiling.height"))
                v0 = d.ceiling;
            else if (SAME(key, "ceiling.finish"))
                v0 = d.finish;
            else
                continue;
            wchar_t buf[64];
            field_length(buf, COUNT(buf), v0);
            SetWindowTextW(field0, buf);
            SendMessageW(field0, EM_SETMODIFY, FALSE, 0);
        }
    }
    s->updating = false;
}
static void update_preview(HWND h, InspectorState *s) {
    if (!s->pane)
        return;
    if (s->options->diagram) {
        InvalidateRect(s->pane, NULL, FALSE);
        return;
    }
    if (s->options->material) {
        refresh_finish(h, s);
        InvalidateRect(s->pane, NULL, FALSE);
        return;
    }
    Json *draft = spec_model(s->schema, s->changes);
    if (!draft)
        return;
    preview_model(&s->preview, draft);
    refresh_room_fields(h, s);
    EnableWindow(GetDlgItem(h, PREVIEW_ORBIT), !flat_preview(s));
    EnableWindow(GetDlgItem(h, PREVIEW_WEIGHT), flat_preview(s) && s->preview.technique != 4);
    InvalidateRect(s->pane, NULL, FALSE);
}
static LRESULT CALLBACK pane_proc(HWND h, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR subclass, DWORD_PTR data) {
    (void)subclass;
    InspectorState *s = (InspectorState *)data;
    SpecPreview *p = &s->preview;
    if (msg == WM_ERASEBKGND)
        return TRUE;
    if (msg == WM_PAINT || (msg == WM_PRINTCLIENT && wp && s->options->diagram)) {
        PAINTSTRUCT ps;
        HDC dc = msg == WM_PRINTCLIENT ? (HDC)wp : BeginPaint(h, &ps);
        RECT r;
        GetClientRect(h, &r);
        HDC back = CreateCompatibleDC(dc);
        HBITMAP bmp = CreateCompatibleBitmap(dc, r.right, r.bottom);
        HGDIOBJ old = SelectObject(back, bmp);
        bool drawn;
        if (s->options->diagram) {
            Json *draft = inspector_draft(s->options->target, s->changes);
            HGDIOBJ font = SelectObject(back, (HFONT)SendMessageW(h, WM_GETFONT, 0, 0));
            s->options->diagram(back, r, draft, s->options->context);
            SelectObject(back, font);
            drop(draft);
            drawn = true;
        } else if (s->options->material) {
            MaterialMap *map = s->samples + (p->technique == 5 || (p->technique < 4 && p->weights));
            if (!map->def)
                material_properties(map, plan(), s->options->target);
            Json *image0 = property(s->options->target, "_edit.photo");
            const char *key = text(s->options->target, "texture");
            if (strncmp(key, "asset:", 6) || !is(image0, "id", key + 6))
                image0 = s->options->image;
            drawn = sample_preview(p, back, r, map, image0);
        } else
            drawn = preview_paint(p, back, r);
        if (!drawn) {
            FillRect(back, &r, GetSysColorBrush(COLOR_WINDOW));
            SetBkMode(back, TRANSPARENT);
            SetTextColor(back, GetSysColor(COLOR_WINDOWTEXT));
            DrawTextW(back, L"No preview available", -1, &r, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        }
        if (GetFocus() == h)
            DrawFocusRect(back, &r);
        BitBlt(dc, 0, 0, r.right, r.bottom, back, 0, 0, SRCCOPY);
        SelectObject(back, old);
        DeleteObject(bmp);
        DeleteDC(back);
        if (msg == WM_PAINT)
            EndPaint(h, &ps);
        return 0;
    }
    if (s->options->diagram)
        return DefSubclassProc(h, msg, wp, lp);
    if (msg == WM_SETFOCUS || msg == WM_KILLFOCUS)
        InvalidateRect(h, NULL, FALSE);
    if (msg == WM_GETDLGCODE)
        return DLGC_WANTARROWS;
    if (msg == WM_LBUTTONDOWN) {
        SetFocus(h);
        SetCapture(h);
        s->last = v(GET_X_LPARAM(lp), GET_Y_LPARAM(lp));
        return 0;
    }
    if (msg == WM_LBUTTONUP && GetCapture() == h) {
        ReleaseCapture();
        return 0;
    }
    if (msg == WM_LBUTTONDBLCLK) {
        preview_reset(p);
        InvalidateRect(h, NULL, FALSE);
        return 0;
    }
    if (msg == WM_MOUSEWHEEL) {
        p->scale = clamp(p->scale * pow(1.15, GET_WHEEL_DELTA_WPARAM(wp) / 120.), .1, 30);
        InvalidateRect(h, NULL, FALSE);
        return 0;
    }
    if ((msg == WM_MOUSEMOVE && GetCapture() == h) || msg == WM_KEYDOWN) {
        V delta;
        if (msg == WM_MOUSEMOVE) {
            V at0 = v(GET_X_LPARAM(lp), GET_Y_LPARAM(lp));
            delta = sub(at0, s->last);
            s->last = at0;
        } else {
            if (wp == VK_HOME)
                preview_reset(p);
            else if (wp == VK_ADD || wp == VK_OEM_PLUS)
                p->scale = fmin(30, p->scale * 1.15);
            else if (wp == VK_SUBTRACT || wp == VK_OEM_MINUS)
                p->scale = fmax(.1, p->scale / 1.15);
            else if (wp < VK_LEFT || wp > VK_DOWN)
                return DefSubclassProc(h, msg, wp, lp);
            delta = v(15 * ((wp == VK_RIGHT) - (wp == VK_LEFT)), 15 * ((wp == VK_DOWN) - (wp == VK_UP)));
        }
        if (flat_preview(s) || (s->options->material && !IsDlgButtonChecked(GetParent(h), PREVIEW_ORBIT)))
            p->pan = add(p->pan, delta);
        else if (IsDlgButtonChecked(GetParent(h), PREVIEW_ORBIT)) {
            p->yaw -= delta.x * .012;
            p->pitch = clamp(p->pitch + delta.y * .012, -1.55, 1.55);
        }
        InvalidateRect(h, NULL, FALSE);
        return 0;
    }
    return DefSubclassProc(h, msg, wp, lp);
}
static HWND preview_control(HWND h, int cmd, const wchar_t *type, const wchar_t *label, DWORD flags, int x,
                            int y, int w, int height) {
    RECT r = {x, y, x + w, y + height};
    MapDialogRect(h, &r);
    HWND control = CreateWindowExW(cmd == PREVIEW_PANE ? WS_EX_CLIENTEDGE : 0, type, label,
                                   WS_CHILD | WS_VISIBLE | WS_TABSTOP | flags, r.left, r.top, r.right - r.left,
                                   r.bottom - r.top, h, (HMENU)(INT_PTR)cmd, app.instance, NULL);
    SendMessageW(control, WM_SETFONT, SendMessageW(h, WM_GETFONT, 0, 0), TRUE);
    return control;
}
static void preview_controls(HWND h, InspectorState *s, int x, int y, int width, int height) {
    if (s->options->diagram) {
        s->pane = preview_control(h, PREVIEW_PANE, L"STATIC", L"Preview", SS_NOTIFY, x, y, width, height + 36);
        SetWindowSubclass(s->pane, pane_proc, 1, (DWORD_PTR)s);
        return;
    }
    HWND combo = preview_control(h, PREVIEW_MODE, L"COMBOBOX", L"", CBS_DROPDOWNLIST | WS_VSCROLL, x, y,
                                 width - 41, 100);
    const wchar_t *modes[] = {L"Standard", L"Vector View", L"Glass House", L"Plan View"};
    if (s->options->material) {
        const wchar_t *shapes[] = {L"Teapot", L"Sphere", L"Cube", L"Plane", L"Texture", L"Pattern"};
        for (int i = 0; i < COUNT(shapes); i++)
            SendMessageW(combo, CB_ADDSTRING, 0, (LPARAM)shapes[i]);
        s->preview.technique =
            (int)clamp(num(get(app.prefs, "materials"), "previewShape"), 0, COUNT(shapes) - 1);
        s->preview.weights = flag(get(app.prefs, "materials"), "previewVector");
        preview_reset(&s->preview);
    } else {
        for (int i = 0; i < COUNT(modes); i++)
            SendMessageW(combo, CB_ADDSTRING, 0, (LPARAM)modes[i]);
        s->preview.technique = is(app.prefs, "dialogPreview", "vector") ? 1 : last_technique;
    }
    SendMessageW(combo, CB_SETCURSEL, s->preview.technique, 0);
    preview_control(h, PREVIEW_FIT, L"BUTTON", L"Fit", BS_PUSHBUTTON, x + width - 38, y, 38, 15);
    s->pane =
        preview_control(h, PREVIEW_PANE, L"STATIC", L"Object preview", SS_NOTIFY, x, y + 20, width, height);
    SetWindowSubclass(s->pane, pane_proc, 1, (DWORD_PTR)s);
    int bottom = y + height + 23, button = width / 3;
    preview_control(h, PREVIEW_ORBIT, L"BUTTON", L"Orbit", BS_AUTOCHECKBOX, x, bottom, button, 14);
    preview_control(h, PREVIEW_COLOR, L"BUTTON", L"Color", BS_AUTOCHECKBOX, x + button, bottom, button, 14);
    preview_control(h, PREVIEW_WEIGHT, L"BUTTON", s->options->material ? L"Vector" : L"Weights",
                    BS_AUTOCHECKBOX, x + 2 * button, bottom, width - 2 * button, 14);
    CheckDlgButton(h, PREVIEW_ORBIT, BST_CHECKED);
    CheckDlgButton(h, PREVIEW_COLOR, BST_CHECKED);
    if (s->options->material) {
        CheckDlgButton(h, PREVIEW_WEIGHT, s->preview.weights ? BST_CHECKED : BST_UNCHECKED);
        EnableWindow(GetDlgItem(h, PREVIEW_ORBIT), !flat_preview(s));
        EnableWindow(GetDlgItem(h, PREVIEW_WEIGHT), !flat_preview(s));
    }
    update_preview(h, s);
    if (s->preview.room.valid) {
        SendMessageW(combo, CB_ADDSTRING, 0, (LPARAM)L"Room Section");
        page_preview(h, s);
    }
}
static void setup_preview(HWND h, InspectorState *s) {
    RECT rect, extra = {0, 0, 206, 0};
    GetWindowRect(h, &rect);
    MapDialogRect(h, &extra);
    MONITORINFO info = {.cbSize = sizeof info};
    GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &info);
    int w = rect.right - rect.left + extra.right;
    bool compact = s->columns.compact = w > info.rcWork.right - info.rcWork.left;
    int x = compact ? 8 : 439, y = compact ? 103 : 8, width = compact ? 136 : 197, height = compact ? 72 : 173;
    if (compact) {
        RECT list = {8, 28, 144, 98};
        MapDialogRect(h, &list);
        MoveWindow(GetDlgItem(h, 11), list.left, list.top, list.right - list.left, list.bottom - list.top,
                   TRUE);
    } else {
        int left = (int)clamp(rect.left - extra.right / 2, info.rcWork.left, info.rcWork.right - w);
        SetWindowPos(h, NULL, left, rect.top, w, rect.bottom - rect.top, SWP_NOACTIVATE | SWP_NOZORDER);
    }
    preview_controls(h, s, x, y, width, height);
}
static void place_preview(HWND h, InspectorState *s, int dx, int dy) {
    InspectorColumns *c = &s->columns;
    bool small = c->compact;
    int x = small ? 8 : 439, y = small ? 103 : 8, width = small ? 136 : 197, height = small ? 72 : 173;
    int grow = small ? c->left : dx - c->left - c->extra;
    int push = small ? 0 : dx - grow;
    int top = small ? dy / 2 : 0;
    RECT pane =
        dialog_rect(h, x, s->options->diagram ? y : y + 20, width, s->options->diagram ? height + 36 : height);
    pane.left += push;
    pane.right += push + grow;
    pane.top += top;
    pane.bottom += dy;
    position_control(h, PREVIEW_PANE, pane);
    if (!s->options->diagram) {
        RECT combo = dialog_rect(h, x, y, width - 41, 100);
        OffsetRect(&combo, push, top);
        combo.right += grow;
        position_control(h, PREVIEW_MODE, combo);
        RECT fit = dialog_rect(h, x + width - 38, y, 38, 15);
        OffsetRect(&fit, push + grow, top);
        position_control(h, PREVIEW_FIT, fit);
        RECT check = dialog_rect(h, x, y + height + 23, width, 14);
        OffsetRect(&check, push, dy);
        int start = check.left, span = check.right + grow - start;
        for (int i = 0; i < 3; i++) {
            check.left = start + i * span / 3;
            check.right = start + (i + 1) * span / 3;
            position_control(h, PREVIEW_ORBIT + i, check);
        }
    }
    if (!small) {
        RECT bar = dialog_rect(h, 432, 8, 4, 210);
        OffsetRect(&bar, push, 0);
        bar.bottom += dy;
        position_control(h, PREVIEW_SASH, bar);
    }
    InvalidateRect(s->pane, NULL, FALSE);
}
static int dialog_width(HWND h, int units0) {
    return dialog_rect(h, 0, 0, units0, 0).right;
}
static void arrange_columns(HWND h, InspectorState *s) {
    InspectorColumns *c = &s->columns;
    RECT client;
    GetClientRect(h, &client);
    int dpi = window_dpi(h);
    int dx = client.right - MulDiv(c->frame.size.cx, dpi, c->frame.dpi);
    int dy = client.bottom - MulDiv(c->frame.size.cy, dpi, c->frame.dpi);
    bool side = s->pane && !c->compact;
    int list = dialog_width(h, 136), preview = side ? dialog_width(h, 197) : 0;
    int min_list = dialog_width(h, c->compact ? 126 : 76), min_preview = side ? dialog_width(h, 136) : 0;
    // Let either divider use extra space while keeping the middle fields usable.
    int space = (int)fmax(list + preview + dx + dialog_width(h, 56), min_list + min_preview);
    int w = (int)clamp(MulDiv(c->list_width, dpi, 96), min_list, space - min_preview);
    int p = side ? (int)clamp(MulDiv(c->preview_width, dpi, 96), min_preview, space - min_list) : 0;
    if (c->dragging == LIST_SASH)
        w = (int)fmin(w, space - p);
    else
        p = (int)fmin(p, space - w);
    c->left = w - list;
    c->extra = dx - c->left - (p - preview);
    RECT search = dialog_rect(h, 8, 8, 136, 15);
    search.right += c->left;
    position_control(h, 10, search);
    RECT pages = dialog_rect(h, 8, 28, 136, c->compact ? 70 : 190);
    pages.right += c->left;
    pages.bottom += c->compact ? dy / 2 : dy;
    position_control(h, 11, pages);
    RECT bar = dialog_rect(h, 147, 8, 4, 210);
    OffsetRect(&bar, c->left, 0);
    bar.bottom += dy;
    position_control(h, LIST_SASH, bar);
    RECT header = dialog_rect(h, 153, 10, 276, 14);
    OffsetRect(&header, c->left, 0);
    header.right += c->extra;
    position_control(h, 12, header);
    for (int i = 0; i < s->n; i++) {
        RECT l, r, b;
        int type = s->options->fields[s->shown[i]].type;
        field_bounds(h, s, i, type, &l, &r, &b);
        position_control(h, LABEL_ID + i, l);
        position_control(h, FIELD_ID + i, r);
        if (type == HEX_COLOR)
            position_control(h, SWATCH_ID + i, b);
    }
    if (s->pane)
        place_preview(h, s, dx, dy);
}
static LRESULT CALLBACK column_sash(HWND child, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR sid, DWORD_PTR data) {
    InspectorState *s = (InspectorState *)data;
    InspectorColumns *c = &s->columns;
    HWND h = GetParent(child);
    bool list = sid == LIST_SASH;
    int *target = list ? &c->list_width : &c->preview_width;
    if (msg == WM_NCDESTROY)
        RemoveWindowSubclass(child, column_sash, sid);
    if (msg == WM_LBUTTONDOWN || (msg == WM_MOUSEMOVE && c->dragging == (int)sid && GetCapture() == child)) {
        POINT pt = {GET_X_LPARAM(lp), GET_Y_LPARAM(lp)};
        MapWindowPoints(child, h, &pt, 1);
        if (msg == WM_LBUTTONDOWN) {
            RECT r;
            GetWindowRect(GetDlgItem(h, list ? 11 : PREVIEW_PANE), &r);
            c->origin = pt.x;
            c->start = MulDiv(r.right - r.left, 96, window_dpi(h));
            c->dragging = (int)sid;
            SetCapture(child);
        } else {
            *target = c->start + MulDiv(pt.x - c->origin, 96, window_dpi(h)) * (list ? 1 : -1);
            arrange_columns(h, s);
        }
        return 0;
    }
    if (c->dragging == (int)sid && (msg == WM_LBUTTONUP || msg == WM_CAPTURECHANGED || msg == WM_CANCELMODE)) {
        c->dragging = 0;
        if (msg == WM_LBUTTONUP) {
            RECT r;
            GetWindowRect(GetDlgItem(h, list ? 11 : PREVIEW_PANE), &r);
            *target = MulDiv(r.right - r.left, 96, window_dpi(h));
            setnum(dialog_details(s->options->title, true), list ? "listWidth" : "previewWidth", *target);
        } else {
            *target = c->start;
            arrange_columns(h, s);
        }
        if (GetCapture() == child)
            ReleaseCapture();
        return 0;
    }
    return sash_default(child, msg, wp, lp, true);
}
static void setup_columns(HWND h, InspectorState *s) {
    static const DialogAnchor anchors[] = {{14, MOVE_Y},
                                           {13, GROW_X | MOVE_Y},
                                           {IDOK, MOVE_X | MOVE_Y},
                                           {IDCANCEL, MOVE_X | MOVE_Y},
                                           {IDHELP, MOVE_X | MOVE_Y}};
    InspectorColumns *c = &s->columns;
    init_dialog_layout(h, &c->frame, anchors, COUNT(anchors));
    Json *entry = dialog_details(s->options->title, false);
    c->list_width =
        (int)clamp(number(entry, "listWidth", MulDiv(dialog_width(h, 136), 96, window_dpi(h))), 0, 32768);
    c->preview_width =
        (int)clamp(number(entry, "previewWidth", MulDiv(dialog_width(h, 197), 96, window_dpi(h))), 0, 32768);
    for (int id0 = LIST_SASH; id0 <= (s->pane && !c->compact ? PREVIEW_SASH : LIST_SASH); id0++) {
        HWND child = CreateWindowW(L"STATIC", L"", WS_CHILD | WS_VISIBLE | SS_NOTIFY, 0, 0, 0, 0, h,
                                   (HMENU)(INT_PTR)id0, app.instance, NULL);
        SetWindowSubclass(child, column_sash, (UINT_PTR)id0, (DWORD_PTR)s);
    }
    for (HWND child = GetWindow(h, GW_CHILD); child; child = GetWindow(child, GW_HWNDNEXT))
        if (GetWindowLongPtrW(child, GWL_STYLE) & WS_TABSTOP)
            SetWindowSubclass(child, page_keys, 2, 0);
    arrange_columns(h, s);
}
static bool preview_command(HWND h, InspectorState *s, int ctrl, int event) {
    if (s->pane && ctrl >= PREVIEW_MODE && ctrl <= PREVIEW_WEIGHT) {
        if (ctrl == PREVIEW_MODE && event == CBN_SELCHANGE) {
            int old = s->preview.technique;
            s->preview.technique = (int)SendDlgItemMessageW(h, ctrl, CB_GETCURSEL, 0, 0);
            if (s->options->material || (old == 4) != (s->preview.technique == 4))
                preview_reset(&s->preview);
            if (!s->options->material && s->preview.technique < 3)
                last_technique = s->preview.technique;
            EnableWindow(GetDlgItem(h, PREVIEW_ORBIT), !flat_preview(s));
            EnableWindow(GetDlgItem(h, PREVIEW_WEIGHT), s->options->material
                                                            ? !flat_preview(s)
                                                            : flat_preview(s) && s->preview.technique != 4);
        }
        if (ctrl == PREVIEW_FIT)
            preview_reset(&s->preview);
        s->preview.monochrome = !IsDlgButtonChecked(h, PREVIEW_COLOR);
        s->preview.weights = IsDlgButtonChecked(h, PREVIEW_WEIGHT) != 0;
        if (s->options->material && app.prefs) {
            Json *prefs = ensure(app.prefs, "materials", OBJECT);
            setnum(prefs, "previewShape", s->preview.technique);
            setbool(prefs, "previewVector", s->preview.weights);
        }
        InvalidateRect(s->pane, NULL, FALSE);
        return TRUE;
    }
    return false;
}
struct MaterialPane {
    InspectorState state;
    Inspector inspector;
};
MaterialPane *attach_sample(HWND h, int x, int y, int width, int height) {
    MaterialPane *m = resize(NULL, sizeof *m);
    *m = (MaterialPane){0};
    m->inspector.material = true;
    m->state.options = &m->inspector;
    preview_controls(h, &m->state, x, y, width, height);
    return m;
}
bool sample_command(HWND h, MaterialPane *pane, WPARAM wp) {
    return pane && preview_command(h, &pane->state, LOWORD(wp), HIWORD(wp));
}
void show_sample(MaterialPane *pane, Json *material, Json *image0) {
    if (!pane)
        return;
    pane->inspector.target = material;
    pane->inspector.image = image0;
    for (int i = 0; i < COUNT(pane->state.samples); i++)
        free_material_map(pane->state.samples + i);
    InvalidateRect(pane->state.pane, NULL, FALSE);
}
void dispose_sample(MaterialPane *pane) {
    if (!pane)
        return;
    for (int i = 0; i < COUNT(pane->state.samples); i++)
        free_material_map(pane->state.samples + i);
    free(pane);
}
static void settings_help(HWND h, InspectorState *s) {
    const Inspector *ui = s->options;
    wchar_t title[320], message[2048];
    const wchar_t *topic = ui->help;
    if (!topic && wcsstr(ui->title, L"Defaults"))
        topic = L"These settings are saved with the plan and apply to new objects.";
    swprintf(title, COUNT(title), L"Help for %.280ls", ui->title);
    swprintf(
        message, COUNT(message),
        L"%ls%lsSearch by field or panel name. Use Ctrl+Tab or Ctrl+F6 to change panels. Hold Shift to go "
        L"back. "
        L"Drag the dividers to adjust the column widths.%ls%ls%ls\n\n"
        L"Choose OK to keep your edits or Cancel to discard them.",
        topic ? topic : L"", topic ? L"\n\n" : L"",
        (GetWindowLongPtrW(GetDlgItem(h, 14), GWL_STYLE) & WS_VISIBLE)
            ? L"\n\nNumber style changes the display of distances and angles for this session. A length can "
              L"include a calculation, such as 36 in + 6 in. Use spaces around a division sign."
            : L"",
        ui->mixed ? L"\n\nNo Change leaves each selected item as it was. Type N in a value field to restore No "
                    L"Change. A filled checkbox indicates that the selections differ."
                  : L"",
        s->pane && !ui->diagram
            ? L"\n\nDrag in the 3D preview to orbit. Use the mouse wheel to zoom and Fit to reset the view."
            : L"");
    native_prompt(h, message, title, MB_OK | MB_ICONINFORMATION);
}
static INT_PTR CALLBACK settings_proc(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    InspectorState *s = (InspectorState *)GetWindowLongPtrW(h, DWLP_USER);
    if (msg == WM_INITDIALOG) {
        s = (InspectorState *)lp;
        SetWindowLongPtrW(h, DWLP_USER, lp);
        SetWindowTextW(h, s->options->title);
        SendDlgItemMessageW(h, 10, EM_SETCUEBANNER, TRUE, (LPARAM)L"Search settings");
        SendDlgItemMessageW(h, 10, EM_SETLIMITTEXT, 255, 0);
        SetWindowSubclass(GetDlgItem(h, 10), list_keys, 1, 0);
        s->pitch_degrees = flag(settings(plan()), "roofPitchDegrees");
        bool style = false;
        for (int i = 0; i < s->options->count; i++) {
            int t = s->options->fields[i].type;
            if (t == DISTANCE || t == POSITIVE || t == DEGREES || t == ANGLE_VALUE || t == ROOF_PITCH)
                style = true;
        }
        ShowWindow(GetDlgItem(h, 14), style ? SW_SHOW : SW_HIDE);
        filter_pages(h, s);
        if (s->schema || s->options->material || s->options->diagram)
            setup_preview(h, s);
        setup_columns(h, s);
        focus_field(h, s);
        return FALSE;
    }
    if (s && size_dialog(h, &s->columns.frame, msg, wp, lp)) {
        if (msg == WM_SIZE)
            arrange_columns(h, s);
        return TRUE;
    }
    if (msg == WM_TIMER && wp == PREVIEW_TIMER && s && (s->pane || s->options->on_edit)) {
        KillTimer(h, PREVIEW_TIMER);
        s->quiet = true;
        if (collect_fields(h, s))
            update_preview(h, s);
        s->quiet = false;
        return TRUE;
    }
    if (msg != WM_COMMAND || !s || s->updating)
        return FALSE;
    if (LOWORD(wp) == IDHELP) {
        settings_help(h, s);
        return TRUE;
    }
    int ctrl = LOWORD(wp), event = HIWORD(wp);
    if (ctrl >= FIELD_ID && ctrl < FIELD_ID + s->n && event == BN_CLICKED) {
        const Setting *f = s->options->fields + s->shown[ctrl - FIELD_ID];
        if (f->type == ACTION_FIELD) {
            setbool(s->changes, f->path, true);
            bool ok = collect_fields(h, s);
            unset(s->changes, f->path);
            if (ok && s->options->material) {
                for (int i = 0; i < COUNT(s->samples); i++)
                    free_material_map(s->samples + i);
                update_texture_fields(s);
                page_list(h, s);
            }
            if (ok)
                update_preview(h, s);
            return TRUE;
        }
    }
    if (ctrl >= FIELD_ID && ctrl < FIELD_ID + s->n && event == BN_CLICKED &&
        SAME(s->options->fields[s->shown[ctrl - FIELD_ID]].path, "roofPitchDegrees")) {
        bool degrees = IsDlgButtonChecked(h, ctrl) == BST_CHECKED;
        if (collect_fields(h, s)) {
            s->pitch_degrees = degrees;
            show_page(h, s, s->page);
            SetFocus(GetDlgItem(h, ctrl));
        } else {
            CheckDlgButton(h, ctrl, s->pitch_degrees ? BST_CHECKED : BST_UNCHECKED);
            s->original[ctrl - FIELD_ID] = s->pitch_degrees;
            setbool(s->changes, "roofPitchDegrees", s->pitch_degrees);
        }
        return TRUE;
    }
    if (ctrl >= SWATCH_ID && ctrl < SWATCH_ID + s->n && event == BN_CLICKED) {
        static COLORREF custom[16];
        int index = FIELD_ID + ctrl - SWATCH_ID;
        wchar_t old[32];
        GetDlgItemTextW(h, index, old, COUNT(old));
        unsigned long rgb = (old[0] == L'#' && wcslen(old) == 7) ? wcstoul(old + 1, NULL, 16) : 0;
        CHOOSECOLORW picker = {.lStructSize = sizeof picker,
                               .hwndOwner = h,
                               .rgbResult = RGB(rgb >> 16, rgb >> 8, rgb),
                               .lpCustColors = custom,
                               .Flags = CC_FULLOPEN | CC_RGBINIT};
        if (ChooseColorW(&picker)) {
            COLORREF c = picker.rgbResult;
            swprintf(old, COUNT(old), L"#%02X%02X%02X", GetRValue(c), GetGValue(c), GetBValue(c));
            SetDlgItemTextW(h, index, old);
            SendDlgItemMessageW(h, index, EM_SETMODIFY, TRUE, 0);
        }
        return TRUE;
    }
    if (ctrl == IDCANCEL) {
        EndDialog(h, 0);
        return TRUE;
    }
    if (ctrl == IDOK) {
        if (collect_fields(h, s))
            EndDialog(h, 1);
        return TRUE;
    }
    if ((s->options->material || s->options->on_edit) && ctrl >= FIELD_ID && ctrl < FIELD_ID + s->n &&
        (event == BN_CLICKED || event == CBN_SELCHANGE || (s->options->material && event == EN_KILLFOCUS))) {
        // Apply a toggle before the next edit, even when the user moves
        // between fields faster than the preview timer.
        s->quiet = true;
        if (collect_fields(h, s))
            update_preview(h, s);
        s->quiet = false;
        return TRUE;
    }
    if ((s->pane || s->options->on_edit) && ctrl >= FIELD_ID && ctrl < FIELD_ID + s->n &&
        (event == EN_CHANGE || event == CBN_SELCHANGE || event == BN_CLICKED ||
         (event == EN_KILLFOCUS && (s->preview.room.valid || s->options->material))))
        SetTimer(h, PREVIEW_TIMER, 170, NULL);
    if (preview_command(h, s, ctrl, event))
        return TRUE;
    if (s->options->mixed && ctrl >= FIELD_ID && ctrl < FIELD_ID + s->n && event == EN_SETFOCUS) {
        const Setting *f = s->options->fields + s->shown[ctrl - FIELD_ID];
        if (flag(s->options->mixed, f->path) && !SendDlgItemMessageW(h, ctrl, EM_GETMODIFY, 0, 0))
            SendDlgItemMessageW(h, ctrl, EM_SETSEL, 0, -1);
    }
    if (ctrl == 14 && event == BN_CLICKED) {
        if (collect_fields(h, s)) {
            number_style(h);
            show_page(h, s, s->page);
        }
        return TRUE;
    }
    if (ctrl == 10 && event == EN_CHANGE) {
        filter_pages(h, s);
        return TRUE;
    }
    if (ctrl == 11 && event == LBN_SELCHANGE) {
        if (collect_fields(h, s))
            show_page(h, s, list_index(h));
        else {
            int n = (int)SendDlgItemMessageW(h, 11, LB_GETCOUNT, 0, 0);
            for (int i = 0; i < n; i++)
                if (SendDlgItemMessageW(h, 11, LB_GETITEMDATA, i, 0) == s->page)
                    SendDlgItemMessageW(h, 11, LB_SETCURSEL, i, 0);
        }
        return TRUE;
    }
    return FALSE;
}
bool inspect_settings(Inspector *options) {
    if (!options->target || !options->count)
        return false;
    if (visiting_specs())
        return visit_fields(options);
    InspectorState s = {.options = options, .changes = node(OBJECT), .page = -1};
    Inspector expanded;
    if (options->material) {
        expanded = *options;
        options = s.options = &expanded;
        s.fixed_count = options->count;
        s.material_fields = resize(NULL, (s.fixed_count + MAX_TEXTURE_FIELDS) * sizeof(Setting));
        memcpy(s.material_fields, options->fields, s.fixed_count * sizeof(Setting));
        options->fields = s.material_fields;
        update_texture_fields(&s);
    }
    wchar_t last[256];
    const wchar_t *initial = options->initial_page;
    if (!initial && flag(app.prefs, "dialogLastPanel")) {
        wide(last, COUNT(last), text(dialog_details(options->title, false), "panel"));
        if (*last)
            options->initial_page = last;
    }
    bool preview = app.spec_edit;
    app.spec_edit = false;
    if (!options->material && !options->diagram && preview && selection_count())
        s.schema = options->preview_fields ? copy(options->preview_fields) : selection_fields();
    bool ok = native_dialog(app.instance, MAKEINTRESOURCEW(207), options->owner ? options->owner : app.main,
                            settings_proc, (LPARAM)&s) == 1;
    if (ok)
        EACH (s.changes, i) {
            Json *v0 = at(s.changes, i);
            if (options->mixed)
                put(options->target, v0->key, copy(v0));
            else
                assign_property(options->target, v0->key, copy(v0));
        }
    app.spec_edit = preview;
    options->initial_page = initial;
    if (flag(app.prefs, "dialogLastPanel") && *s.active_page) {
        char page[1024];
        if (WideCharToMultiByte(CP_UTF8, 0, s.active_page, -1, page, sizeof page, NULL, NULL))
            setstr(dialog_details(options->title, true), "panel", page);
    }
    for (int i = 0; i < COUNT(s.samples); i++)
        free_material_map(s.samples + i);
    preview_dispose(&s.preview);
    drop(s.schema);
    drop(s.changes);
    free(s.material_fields);
    return ok;
}
