use crate::*;
unsafe fn search_name(a: *mut Json) -> *mut i8 {
    return if (*text(a, c"search".as_ptr().cast_mut()) as i32) != 0 {
        text(a, c"search".as_ptr().cast_mut())
    } else {
        (if (*text(a, c"toolbar".as_ptr().cast_mut()) as i32) != 0 {
            text(a, c"toolbar".as_ptr().cast_mut())
        } else {
            text(a, c"label".as_ptr().cast_mut())
        })
    };
}

unsafe fn substring(line: *mut u16, word: *mut u16) -> bool {
    return (*line as i32) != 0 && FindStringOrdinal(4194304u32, line, -1i32, word, -1i32, 1) >= 0;
}

unsafe fn word_char(c: u16) -> bool {
    return (((c as i32) >= (48u16 as i32) && (c as i32) <= (57u16 as i32))
        || ((c as i32) >= (65u16 as i32) && (c as i32) <= (90u16 as i32))
        || ((c as i32) >= (97u16 as i32) && (c as i32) <= (122u16 as i32))
        || (c as i32) == (176u16 as i32));
}

unsafe fn word_prefix(line: *mut u16, word: *mut u16) -> bool {
    let n: usize = wcslen(word);
    {
        let mut s: *mut u16 = line;
        while (*s) != 0 {
            while (*s as i32) != 0 && !word_char(*s) {
                s = s.add(1);
            }
            let first: *mut u16 = s;
            while word_char(*s) {
                s = s.add(1);
            }
            if (s.offset_from(first) as usize) >= n && _wcsnicmp(first, word, n) == 0 {
                return true;
            }
        }
    }
    return false;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Match {
    pub action: *mut Json,
    pub score: i32,
    pub sequence: i32,
    pub name: [u16; 512],
}
unsafe fn rank_tool(
    a: *mut Json,
    name: *mut u16,
    query: *mut u16,
    words: *mut *mut u16,
    n: i32,
) -> i32 {
    if (*text(a, c"search".as_ptr().cast_mut())) == 0 {
        return 0;
    }
    wide(name, 512, search_name(a));
    let mut score: i32 = 0;
    if _wcsicmp(name, query) == 0 {
        score = 100;
    } else if _wcsnicmp(name, query, wcslen(query)) == 0 {
        score = 80;
    } else {
        let mut prefix: bool = true;
        {
            let mut j: i32 = 0;
            'cycle1: while j < n {
                if !word_prefix(name, *words.offset(j as isize)) {
                    prefix = false;
                    break 'cycle1;
                }
                j += 1;
            }
        }
        if prefix {
            score = 60;
        } else if substring(name, query) {
            score = 40;
        } else {
            let mut path: [u16; 512] = [0; 512];
            let mut hint: [u16; 1536] = [0; 1536];
            wide(
                &raw mut path as *mut u16,
                ((size_of::<[u16; 512]>() / size_of::<u16>()) as i32),
                text(a, c"path".as_ptr().cast_mut()),
            );
            wide(
                &raw mut hint as *mut u16,
                ((size_of::<[u16; 1536]>() / size_of::<u16>()) as i32),
                text(a, c"hint".as_ptr().cast_mut()),
            );
            {
                let mut j: i32 = 0;
                while j < n {
                    if !substring(name, *words.offset(j as isize))
                        && !substring(&raw mut path as *mut u16, *words.offset(j as isize))
                        && !substring(&raw mut hint as *mut u16, *words.offset(j as isize))
                    {
                        return 0;
                    }
                    j += 1;
                }
            }
            score = 20;
        }
    }
    if is(
        a,
        c"category".as_ptr().cast_mut(),
        c"tool".as_ptr().cast_mut(),
    ) {
        score += 2;
    }
    if (flag(a, c"family".as_ptr().cast_mut()) as i32) != 0
        && !strstr(
            text(a, c"path".as_ptr().cast_mut()),
            c"\xe2\x80\xba".as_ptr().cast_mut(),
        )
        .is_null()
    {
        score += 1;
    }
    return score;
}

unsafe extern "C" fn compare_matches(a: *mut c_void, b: *mut c_void) -> i32 {
    let x: *mut Match = a as *mut Match;
    let y: *mut Match = b as *mut Match;
    if (*x).score != (*y).score {
        return (*y).score - (*x).score;
    }
    let len: i32 = (wcslen(&raw mut (*x).name as *mut u16) as i32)
        - (wcslen(&raw mut (*y).name as *mut u16) as i32);
    let order: i32 = if len != 0 {
        len
    } else {
        _wcsicmp(
            &raw mut (*x).name as *mut u16,
            &raw mut (*y).name as *mut u16,
        )
    };
    return if order != 0 {
        order
    } else {
        ((*x).sequence - (*y).sequence)
    };
}

unsafe fn search_space(c: u16) -> bool {
    return (iswctype(c, 8u16) != 0
        || (c as i32) == 160
        || (c as i32) == 5760
        || ((c as i32) >= 8192 && (c as i32) <= 8202)
        || (c as i32) == 8232
        || (c as i32) == 8233
        || (c as i32) == 8239
        || (c as i32) == 8287
        || (c as i32) == 12288
        || (c as i32) == 65279);
}

#[no_mangle]
pub unsafe extern "C" fn tool_matches(mut query: *mut u16, out: *mut *mut Json, limit: i32) -> i32 {
    if query.is_null() || out.is_null() || limit <= 0 {
        return 0;
    }
    while search_space(*query) {
        query = query.add(1);
    }
    let mut len: usize = wcslen(query);
    while len != 0 && (search_space(*query.offset((len - 1usize) as isize)) as i32) != 0 {
        len -= 1;
    }
    if len == 0 || len >= 256usize {
        return 0;
    }
    let mut line: [u16; 256] = [0; 256];
    let mut tokens: [u16; 256] = [0; 256];
    let mut words: [*mut u16; 128] = [null_mut::<u16>(); 128];
    let mut context: *mut u16 = null_mut::<u16>();
    wmemcpy(&raw mut line as *mut u16, query, len);
    (*(&raw mut line as *mut u16).offset(len as isize)) = 0u16;
    wcscpy(&raw mut tokens as *mut u16, &raw mut line as *mut u16);
    {
        let mut i: usize = 0usize;
        while i < len {
            if search_space(*(&raw mut tokens as *mut u16).offset(i as isize)) {
                (*(&raw mut tokens as *mut u16).offset(i as isize)) = 32u16;
            }
            i += 1;
        }
    }
    let mut n: i32 = 0;
    {
        let mut w: *mut u16 = wcstok_s(
            &raw mut tokens as *mut u16,
            wide_ptr!(" \r\n\t"),
            &raw mut context,
        );
        while (!w.is_null() && n < ((size_of::<[*mut u16; 128]>() / size_of::<*mut u16>()) as i32))
        {
            (*(&raw mut words as *mut *mut u16).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = w;
            w = wcstok_s(null_mut::<u16>(), wide_ptr!(" \r\n\t"), &raw mut context);
        }
    }
    if n == 0 {
        return 0;
    }
    let actions: *mut Json = get(app.lib.data, c"actions".as_ptr().cast_mut());
    let ranked: *mut Match = (resize(
        null_mut::<c_void>(),
        (size_of::<Match>() * ((count(actions) + 1) as usize)),
    ) as *mut Match);
    let mut matches: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < count(actions) {
            {
                let a: *mut Json = at(actions, i);
                let m: *mut Match = ranked.offset(matches as isize);
                (*m).action = a;
                (*m).sequence = i;
                (*m).score = rank_tool(
                    a,
                    &raw mut (*m).name as *mut u16,
                    &raw mut line as *mut u16,
                    &raw mut words as *mut *mut u16,
                    n,
                );
                if (*m).score > 0 && command_id(id(a)) != 0 {
                    matches += 1;
                }
            }
            i += 1;
        }
    }
    qsort(
        ranked as *mut c_void,
        matches as usize,
        size_of::<Match>(),
        compare_matches as *mut c_void,
    );
    let mut used: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < matches && used < limit {
            {
                let mut seen: bool = false;
                {
                    let mut j: i32 = 0;
                    'cycle7: while j < used {
                        if _stricmp(
                            search_name(*out.offset(j as isize)),
                            search_name((*ranked.offset(i as isize)).action),
                        ) == 0
                        {
                            seen = true;
                            break 'cycle7;
                        }
                        j += 1;
                    }
                }
                if !seen {
                    (*out.offset({
                        let place = &raw mut used;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = (*ranked.offset(i as isize)).action;
                }
            }
            i += 1;
        }
    }
    free(ranked as *mut c_void);
    return used;
}

unsafe fn toolbars() -> *mut Json {
    return get(app.lib.data, c"toolbars".as_ptr().cast_mut());
}

unsafe fn toolbar_base(config: *mut i8, view: *mut i8) -> *mut Json {
    let mut key: [i8; 64] = [0; 64];
    snprintf(
        &raw mut key as *mut i8,
        size_of::<[i8; 64]>(),
        c"%s-%s".as_ptr().cast_mut(),
        config,
        view,
    );
    return get(
        get(toolbars(), c"layouts".as_ptr().cast_mut()),
        &raw mut key as *mut i8,
    );
}

unsafe fn section_of(base: *mut Json, key: *mut i8) -> *mut Json {
    {
        let mut i: i32 = 0;
        while i < count(base) {
            {
                let tb: *mut Json = find_id(at(base, i), key);
                if !tb.is_null() {
                    return tb;
                }
            }
            i += 1;
        }
    }
    return null_mut::<Json>();
}

unsafe fn includes_name(a: *mut Json, key: *mut i8) -> bool {
    {
        let mut i: i32 = 0;
        while i < count(a) {
            if strcmp(str(at(a, i)), key) == 0 {
                return true;
            }
            i += 1;
        }
    }
    return false;
}

unsafe fn ordered_row(rows: *mut Json, index: i32) -> *mut Json {
    while count(rows) <= index {
        push(rows, node(ARRAY));
    }
    return at(rows, index);
}

unsafe fn append_bar(rows: *mut Json, i: i32, used: *mut Json, entry: *mut Json) {
    let key: *mut i8 = id(entry);
    if (*key) == 0 || !get(used, key).is_null() {
        return;
    }
    setbool(used, key, true);
    push(ordered_row(rows, i), string_value(key));
}

#[no_mangle]
pub unsafe extern "C" fn toolbar_order(
    config: *mut i8,
    view: *mut i8,
    prefs: *mut Json,
) -> *mut Json {
    let mut key: [i8; 64] = [0; 64];
    snprintf(
        &raw mut key as *mut i8,
        size_of::<[i8; 64]>(),
        c"%s|%s".as_ptr().cast_mut(),
        config,
        view,
    );
    let base: *mut Json = toolbar_base(config, view);
    let saved: *mut Json = get(
        get(prefs, c"toolbarArrangement".as_ptr().cast_mut()),
        &raw mut key as *mut i8,
    );
    let rows: *mut Json = node(ARRAY);
    let used: *mut Json = node(OBJECT);
    if !saved.is_null() && (*saved).kind == ARRAY && count(saved) <= 48 {
        {
            let mut i: i32 = 0;
            'cycle1: while i < count(saved) {
                {
                    let row: *mut Json = at(saved, i);
                    if row.is_null() || (*row).kind != ARRAY {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    {
                        let mut j: i32 = 0;
                        while j < count(row) {
                            append_bar(rows, i, used, section_of(base, str(at(row, j))));
                            j += 1;
                        }
                    }
                }
                i += 1;
            }
        }
    }
    {
        let mut i: i32 = 0;
        while i < count(base) {
            {
                let row: *mut Json = at(base, i);
                {
                    let mut j: i32 = 0;
                    while j < count(row) {
                        append_bar(rows, i, used, at(row, j));
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    let result: *mut Json = node(ARRAY);
    {
        let mut i: i32 = 0;
        'cycle5: while i < count(rows) {
            {
                let row: *mut Json = at(rows, i);
                if count(row) == 0 {
                    {
                        i += 1;
                        continue 'cycle5;
                    }
                }
                let out: *mut Json = push(result, node(ARRAY));
                {
                    let mut right: i32 = 0;
                    while right < 2 {
                        {
                            let mut j: i32 = 0;
                            while j < count(row) {
                                {
                                    let entry: *mut Json = section_of(base, str(at(row, j)));
                                    if (flag(entry, c"right".as_ptr().cast_mut()) as i32) == right {
                                        push(out, string_value(id(entry)));
                                    }
                                }
                                j += 1;
                            }
                        }
                        right += 1;
                    }
                }
            }
            i += 1;
        }
    }
    drop(used);
    drop(rows);
    return result;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct ToolButton {
    pub bar: *mut c_void,
    pub field: *mut c_void,
    pub code: i32,
    pub cmd: i32,
    pub index: i32,
    pub family: *mut Json,
    pub key: *mut i8,
    pub control: *mut i8,
    pub label: [u16; 512],
}
#[repr(C)]
#[derive(Copy, Clone)]
struct ToolGroup {
    pub h: *mut c_void,
    pub spec: *mut Json,
    pub first: i32,
    pub count: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Toolbars {
    pub groups: [ToolGroup; 48],
    pub buttons: [ToolButton; 160],
    pub n: i32,
    pub ng: i32,
    pub width: i32,
    pub height: i32,
    pub px: i32,
    pub holding: i32,
    pub parent: *mut c_void,
    pub rebar: *mut c_void,
    pub search: *mut c_void,
    pub results: [*mut Json; 14],
    pub nr: i32,
    pub highlight: i32,
    pub stamp: u64,
    pub busy: bool,
    pub editing: bool,
    pub pressed: bool,
    pub dark: bool,
    pub dropdown: bool,
    pub icons: *mut c_void,
    pub query: [u16; 256],
}
static mut bars: Toolbars = unsafe { zeroed::<Toolbars>() };
unsafe fn config_id() -> *mut i8 {
    let value: *mut i8 = text(app.prefs, c"toolbarConfig".as_ptr().cast_mut());
    return if strcmp(value, c"terrain".as_ptr().cast_mut()) == 0
        || strcmp(value, c"extended".as_ptr().cast_mut()) == 0
    {
        value
    } else {
        c"default".as_ptr().cast_mut()
    };
}

unsafe fn view_id() -> *mut i8 {
    if !workspace_active().is_null() {
        return if workspace_active() == workspace_find(SHEETS) {
            c"layout".as_ptr().cast_mut()
        } else {
            c"materials-list".as_ptr().cast_mut()
        };
    }
    return if app.view == PLAN_VIEW {
        c"plan".as_ptr().cast_mut()
    } else {
        c"3d".as_ptr().cast_mut()
    };
}

unsafe fn arrangement_key(key: *mut i8) {
    snprintf(
        key,
        64usize,
        c"%s|%s".as_ptr().cast_mut(),
        config_id(),
        view_id(),
    );
}

unsafe fn pixel_size() -> i32 {
    return clamp(
        round(number(
            app.prefs,
            c"toolbarButtonSize".as_ptr().cast_mut(),
            20.0f64,
        )),
        16.0f64,
        40.0f64,
    ) as i32;
}

unsafe fn toolbar_stamp() -> u64 {
    let mut key: [i8; 64] = [0; 64];
    arrangement_key(&raw mut key as *mut i8);
    let mut stamp: u64 = json_stamp(0u64, get(app.prefs, c"toolbarsHidden".as_ptr().cast_mut()));
    stamp = json_stamp(
        stamp,
        get(
            get(app.prefs, c"toolbarArrangement".as_ptr().cast_mut()),
            &raw mut key as *mut i8,
        ),
    );
    stamp = json_stamp(stamp, get(app.prefs, c"toolbarMode".as_ptr().cast_mut()));
    stamp = json_stamp(
        stamp,
        get(app.prefs, c"toolbarButtonSize".as_ptr().cast_mut()),
    );
    {
        let mut s: *mut i8 = &raw mut key as *mut i8;
        while (*s) != 0 {
            stamp = stamp * 31u64 + ((*s as u8) as u64);
            s = s.add(1);
        }
    }
    return (stamp * 2u64 + (ui_palette.dark as u64)) * 1024u64 + (ui_dpi() as u64);
}

unsafe fn find_family(name: *mut i8) -> *mut Json {
    let families: *mut Json = get(toolbars(), c"families".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(families) {
            if is(at(families, i), c"family".as_ptr().cast_mut(), name) {
                return at(families, i);
            }
            i += 1;
        }
    }
    return null_mut::<Json>();
}

unsafe fn ui_command(key: *mut i8) -> i32 {
    if strcmp(key, c"interior.library".as_ptr().cast_mut()) == 0 {
        return DOCK_FIRST + P_BROWSER;
    }
    if strcmp(key, c"cameras.panel".as_ptr().cast_mut()) == 0 {
        return DOCK_FIRST + P_PROJECT;
    }
    return command_id(key);
}

unsafe fn face(f: *mut Json) -> *mut i8 {
    let a: *mut Json = get(f, c"children".as_ptr().cast_mut());
    let active: i32 = if app.variant != 0 {
        app.variant
    } else {
        app.tool
    };
    {
        let mut i: i32 = 0;
        while i < count(a) {
            {
                let key: *mut i8 = str(at(a, i));
                if active != SELECT_TOOL && active == command_id(key) && active != 0 {
                    return key;
                }
            }
            i += 1;
        }
    }
    let last: *mut i8 = text(
        get(app.prefs, c"lastChildTools".as_ptr().cast_mut()),
        text(f, c"family".as_ptr().cast_mut()),
    );
    {
        let mut i: i32 = 0;
        while i < count(a) {
            if strcmp(str(at(a, i)), last) == 0 {
                return str(at(a, i));
            }
            i += 1;
        }
    }
    return str(at(a, 0));
}

unsafe fn icon_number(key: *mut i8) -> i32 {
    return number(
        get(app.lib.data, c"icons".as_ptr().cast_mut()),
        key,
        -2i32 as f64,
    ) as i32;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct IconSet {
    pub pixels: *mut u8,
    pub px: i32,
    pub count: i32,
    pub dark: bool,
    pub bytes: usize,
}
static mut icon_sets: [IconSet; 4] = unsafe { [zeroed::<IconSet>(); 4] };
unsafe fn forget_icons(first: i32) {
    {
        let mut i: i32 = first;
        while (i < ((size_of::<[IconSet; 4]>() / size_of::<IconSet>()) as i32)) {
            {
                free(
                    (*(&raw mut icon_sets as *mut IconSet).offset(i as isize)).pixels
                        as *mut c_void,
                );
                (*(&raw mut icon_sets as *mut IconSet).offset(i as isize)) = zeroed::<IconSet>();
            }
            i += 1;
        }
    }
}

unsafe fn icon_data(px: i32, dark: bool) -> *mut u8 {
    let n: i32 = num(app.lib.data, c"iconCount".as_ptr().cast_mut()) as i32;
    if n <= 0 || n > 1024 || px < 8 || px > 96 {
        return null_mut::<u8>();
    }
    let bytes: usize = (n as usize) * (px as usize) * (px as usize) * 4usize;
    let limit: usize = (24 * 1024 * 1024) as usize;
    if bytes > limit {
        return null_mut::<u8>();
    }
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[IconSet; 4]>() / size_of::<IconSet>()) as i32)) {
            {
                let s: IconSet = *(&raw mut icon_sets as *mut IconSet).offset(i as isize);
                if s.px == px && (s.dark as i32) == (dark as i32) && s.count == n {
                    memmove(
                        (&raw mut icon_sets as *mut IconSet).offset(1isize) as *mut c_void,
                        (&raw mut icon_sets as *mut IconSet) as *mut c_void,
                        ((i as usize) * size_of::<IconSet>()),
                    );
                    (*(&raw mut icon_sets as *mut IconSet).offset(0isize)) = s;
                    return s.pixels;
                }
            }
            i += 1;
        }
    }
    let mut available: usize = limit - bytes;
    let mut keep: i32 = 0;
    while (keep < ((size_of::<[IconSet; 4]>() / size_of::<IconSet>()) as i32) - 1
        && !(*(&raw mut icon_sets as *mut IconSet).offset(keep as isize))
            .pixels
            .is_null()
        && (*(&raw mut icon_sets as *mut IconSet).offset(keep as isize)).bytes <= available)
    {
        available -= (*(&raw mut icon_sets as *mut IconSet).offset(keep as isize)).bytes;
        keep += 1;
    }
    forget_icons(keep);
    let pixels: *mut u8 = malloc(bytes) as *mut u8;
    if pixels.is_null() || !paint_icon_sheet(n, px, dark, pixels) {
        free(pixels as *mut c_void);
        return null_mut::<u8>();
    }
    memmove(
        (&raw mut icon_sets as *mut IconSet).offset(1isize) as *mut c_void,
        (&raw mut icon_sets as *mut IconSet) as *mut c_void,
        ((keep as usize) * size_of::<IconSet>()),
    );
    (*(&raw mut icon_sets as *mut IconSet).offset(0isize)) = IconSet {
        pixels: pixels,
        px: px,
        count: n,
        dark: dark,
        bytes: bytes,
    };
    return pixels;
}

unsafe fn image_surface(px: i32, memory: *mut *mut c_void) -> *mut c_void {
    let mut info: tagBITMAPINFO = zeroed::<tagBITMAPINFO>();
    info.bmiHeader.biSize = (size_of::<tagBITMAPINFOHEADER>() as u32);
    info.bmiHeader.biWidth = px;
    info.bmiHeader.biHeight = -px;
    info.bmiHeader.biPlanes = 1u16;
    info.bmiHeader.biBitCount = 32u16;
    return CreateDIBSection(
        null_mut::<c_void>(),
        &raw mut info,
        0u32,
        memory,
        null_mut::<c_void>(),
        0u32,
    );
}

#[no_mangle]
pub unsafe extern "C" fn action_bitmap(key: *mut i8, px: i32, dark: bool) -> *mut c_void {
    let idx: i32 = icon_number(key);
    if (idx < 0 || idx >= (num(app.lib.data, c"iconCount".as_ptr().cast_mut()) as i32)) {
        return null_mut::<c_void>();
    }
    let all: *mut u8 = icon_data(px, dark);
    if all.is_null() {
        return null_mut::<c_void>();
    }
    let mut bits: *mut c_void = null_mut::<c_void>();
    let img: *mut c_void = image_surface(px, &raw mut bits);
    let stride: usize = (px as usize) * (px as usize) * 4usize;
    if !img.is_null() {
        memcpy(
            bits,
            all.offset(((idx as usize) * stride) as isize) as *mut c_void,
            stride,
        );
    }
    return img;
}

#[no_mangle]
pub unsafe extern "C" fn draw_action_icon(dc: *mut c_void, x: i32, y: i32, key: *mut i8) {
    let px: i32 = fmin(96.0f64, ui_px(16) as f64) as i32;
    let bitmap: *mut c_void = action_bitmap(key, px, ui_palette.dark);
    let src: *mut c_void = if !bitmap.is_null() {
        CreateCompatibleDC(dc)
    } else {
        null_mut::<c_void>()
    };
    if !src.is_null() {
        let prev: *mut c_void = SelectObject(src, bitmap);
        AlphaBlend(
            dc,
            x,
            y,
            px,
            px,
            src,
            0,
            0,
            px,
            px,
            _BLENDFUNCTION {
                BlendOp: 0u8,
                BlendFlags: 0u8,
                SourceConstantAlpha: 255u8,
                AlphaFormat: 1u8,
            },
        );
        SelectObject(src, prev);
        DeleteDC(src);
    }
    if !bitmap.is_null() {
        DeleteObject(bitmap);
    }
}

unsafe fn make_icons(px: i32, dark: bool) -> *mut c_void {
    let mut pixels: *mut u8 = icon_data(px, dark);
    if pixels.is_null() {
        return null_mut::<c_void>();
    }
    let n: i32 = num(app.lib.data, c"iconCount".as_ptr().cast_mut()) as i32;
    let stride: usize = (px as usize) * (px as usize) * 4usize;
    let mut list: *mut c_void = ImageList_Create(px, px, 32u32, n, 8);
    if list.is_null() {
        return null_mut::<c_void>();
    }
    let mut bits: *mut c_void = null_mut::<c_void>();
    let image: *mut c_void = image_surface(px, &raw mut bits);
    if image.is_null() || bits.is_null() {
        if !image.is_null() {
            DeleteObject(image);
        }
        ImageList_Destroy(list);
        return null_mut::<c_void>();
    }
    {
        let mut i: i32 = 0;
        'cycle1: while i < n {
            {
                memcpy(bits, pixels as *mut c_void, stride);
                if ImageList_Add(list, image, null_mut::<c_void>()) != i {
                    ImageList_Destroy(list);
                    list = null_mut::<c_void>();
                    break 'cycle1;
                }
                {
                    let place = &raw mut pixels;
                    *place = (*place).offset(stride as isize);
                    *place
                };
            }
            i += 1;
        }
    }
    DeleteObject(image);
    return list;
}

static mut sizes: [i32; 6] = unsafe { [16, 20, 24, 28, 32, 40] };
#[no_mangle]
pub unsafe extern "C" fn toolbar_sizes() -> *mut Json {
    let items: *mut Json = node(ARRAY);
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[i32; 6]>() / size_of::<i32>()) as i32)) {
            {
                let mut value: [i8; 16] = [0; 16];
                let mut label: [i8; 32] = [0; 32];
                snprintf(
                    &raw mut value as *mut i8,
                    size_of::<[i8; 16]>(),
                    c"%d".as_ptr().cast_mut(),
                    *(&raw mut sizes as *mut i32).offset(i as isize),
                );
                snprintf(
                    &raw mut label as *mut i8,
                    size_of::<[i8; 32]>(),
                    c"%d px".as_ptr().cast_mut(),
                    *(&raw mut sizes as *mut i32).offset(i as isize),
                );
                setstr(
                    list_row(items, &raw mut label as *mut i8, null_mut::<i8>()),
                    c"id".as_ptr().cast_mut(),
                    &raw mut value as *mut i8,
                );
            }
            i += 1;
        }
    }
    return items;
}

unsafe fn append_setting(m: *mut c_void, code: i32, label: *mut u16, active: bool) {
    AppendMenuW(
        m,
        (0 | (if (active as i32) != 0 { 8 } else { 0 })) as u32,
        code as u64,
        label,
    );
}

unsafe fn section_at(mut index: i32) -> *mut Json {
    let base: *mut Json = toolbar_base(config_id(), view_id());
    {
        let mut i: i32 = 0;
        while i < count(base) {
            {
                let row: *mut Json = at(base, i);
                if index < count(row) {
                    return at(row, index);
                }
                index -= count(row);
            }
            i += 1;
        }
    }
    return null_mut::<Json>();
}

#[no_mangle]
pub unsafe extern "C" fn tools_menu(m: *mut c_void) {
    while GetMenuItemCount(m) > 0 {
        DeleteMenu(m, 0u32, 1024u32);
    }
    let configs: *mut Json = get(toolbars(), c"configs".as_ptr().cast_mut());
    let hidden: *mut Json = get(app.prefs, c"toolbarsHidden".as_ptr().cast_mut());
    let mut label: [u16; 256] = [0; 256];
    {
        let mut i: i32 = 0;
        while i < count(configs) {
            {
                let c: *mut Json = at(configs, i);
                wide(
                    &raw mut label as *mut u16,
                    ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
                    text(c, c"label".as_ptr().cast_mut()),
                );
                append_setting(
                    m,
                    BAR_CONFIG + i,
                    &raw mut label as *mut u16,
                    strcmp(id(c), config_id()) == 0,
                );
            }
            i += 1;
        }
    }
    AppendMenuW(m, 2048u32, 0u64, null_mut::<u16>());
    let dropdown: bool = is(
        app.prefs,
        c"toolbarMode".as_ptr().cast_mut(),
        c"dropdown".as_ptr().cast_mut(),
    );
    append_setting(m, BAR_PALETTE, wide_ptr!("Child Tool Palette"), !dropdown);
    append_setting(m, BAR_DROPDOWN, wide_ptr!("Drop Down"), dropdown);
    let size: *mut c_void = CreatePopupMenu();
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[i32; 6]>() / size_of::<i32>()) as i32)) {
            {
                swprintf(
                    &raw mut label as *mut u16,
                    (((size_of::<[u16; 256]>() / size_of::<u16>()) as i32) as usize),
                    wide_ptr!("%d px"),
                    *(&raw mut sizes as *mut i32).offset(i as isize),
                );
                append_setting(
                    size,
                    BAR_SIZE + i,
                    &raw mut label as *mut u16,
                    (*(&raw mut sizes as *mut i32).offset(i as isize)) == pixel_size(),
                );
            }
            i += 1;
        }
    }
    AppendMenuW(m, 16u32, size as u64, wide_ptr!("Button Size"));
    AppendMenuW(m, 2048u32, 0u64, null_mut::<u16>());
    {
        let mut i: i32 = 0;
        'cycle4: while i < 48 {
            {
                let tb: *mut Json = section_at(i);
                if tb.is_null() {
                    break 'cycle4;
                }
                wide(
                    &raw mut label as *mut u16,
                    ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
                    text(tb, c"label".as_ptr().cast_mut()),
                );
                append_setting(
                    m,
                    BAR_TOGGLE + i,
                    &raw mut label as *mut u16,
                    !includes_name(hidden, id(tb)),
                );
            }
            i += 1;
        }
    }
    AppendMenuW(m, 2048u32, 0u64, null_mut::<u16>());
    let mut key: [i8; 64] = [0; 64];
    arrangement_key(&raw mut key as *mut i8);
    let arranged: bool = count(get(
        get(app.prefs, c"toolbarArrangement".as_ptr().cast_mut()),
        &raw mut key as *mut i8,
    )) > 0;
    AppendMenuW(
        m,
        (0 | (if (arranged as i32) != 0 { 0 } else { 1 })) as u32,
        BAR_RESET as u64,
        wide_ptr!("Reset Toolbar Positions"),
    );
}

unsafe fn changed_bars() {
    SetTimer(app.main, 8u64, 300u32, null_mut::<c_void>());
    PostMessageW(app.main, (32768 + 80) as u32, 0u64, 0i64);
}

unsafe fn save_positions() {
    if bars.rebar.is_null() || (bars.busy as i32) != 0 {
        return;
    }
    let rows: *mut Json = node(ARRAY);
    let mut row: *mut Json = null_mut::<Json>();
    let mut top: i32 = -1i32;
    {
        let mut i: i32 = 0;
        'cycle1: while i < bars.ng {
            {
                let mut band: tagREBARBANDINFOW = tagREBARBANDINFOW {
                    cbSize: (size_of::<tagREBARBANDINFOW>() as u32),
                    fMask: 256u32,
                    ..zeroed()
                };
                if SendMessageW(
                    bars.rebar,
                    (1024 + 28) as u32,
                    i as u64,
                    &raw mut band as i64,
                ) == 0
                    || band.wID >= 48u32
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut r: tagRECT = zeroed::<tagRECT>();
                if SendMessageW(bars.rebar, (1024 + 9) as u32, i as u64, &raw mut r as i64) == 0 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if row.is_null() || r.top != top {
                    row = push(rows, node(ARRAY));
                    top = r.top;
                }
                push(
                    row,
                    string_value(id((*(&raw mut bars.groups as *mut ToolGroup)
                        .offset(band.wID as isize))
                    .spec)),
                );
            }
            i += 1;
        }
    }
    if count(rows) != 0 {
        let old: *mut Json = toolbar_order(config_id(), view_id(), app.prefs);
        let hidden: *mut Json = get(app.prefs, c"toolbarsHidden".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            while i < count(old) {
                {
                    let previous: *mut Json = at(old, i);
                    {
                        let mut j: i32 = 0;
                        'cycle3: while j < count(previous) {
                            {
                                let key0: *mut Json = at(previous, j);
                                if !includes_name(hidden, str(key0)) {
                                    {
                                        j += 1;
                                        continue 'cycle3;
                                    }
                                }
                                let line: *mut Json = ordered_row(rows, i);
                                let k: i32 = if j < count(line) { j } else { count(line) };
                                let name: *mut Json = push(line, copy(key0));
                                memmove(
                                    (*line).child.offset(k as isize).offset(1isize) as *mut c_void,
                                    (*line).child.offset(k as isize) as *mut c_void,
                                    (((count(line) - k - 1) as usize) * size_of::<*mut Json>()),
                                );
                                (*(*line).child.offset(k as isize)) = name;
                            }
                            j += 1;
                        }
                    }
                }
                i += 1;
            }
        }
        drop(old);
        let mut key: [i8; 64] = [0; 64];
        arrangement_key(&raw mut key as *mut i8);
        put(
            ensure(app.prefs, c"toolbarArrangement".as_ptr().cast_mut(), OBJECT),
            &raw mut key as *mut i8,
            rows,
        );
        changed_bars();
    } else {
        drop(rows);
    }
}

unsafe fn toggle_bar(spec: *mut Json) {
    if spec.is_null() {
        return;
    }
    let a: *mut Json = ensure(app.prefs, c"toolbarsHidden".as_ptr().cast_mut(), ARRAY);
    if a.is_null() {
        return;
    }
    if includes_name(a, id(spec)) {
        {
            let mut i: i32 = count(a) - 1;
            while i >= 0 {
                if strcmp(str(at(a, i)), id(spec)) == 0 {
                    remove_at(a, i);
                }
                i -= 1;
            }
        }
    } else {
        if count(a) >= 128 {
            remove_at(a, 0);
        }
        push(a, string_value(id(spec)));
    }
}

unsafe fn run_toolbar(cmd: i32) {
    if cmd != 0 {
        PostMessageW(app.main, 273u32, cmd as u64, 0i64);
    }
}

unsafe fn enabled(cmd: i32) -> bool {
    if cmd == 0 {
        return false;
    }
    let state: u32 = GetMenuState(GetMenu(app.main), cmd as u32, 0u32);
    if state != (-1i32 as u32) && (state & ((1 | 2) as u32)) != 0 {
        return false;
    }
    return true;
}

unsafe fn checked(cmd: i32) -> bool {
    if cmd == LAYER_PAINT || cmd == LAYER_PICK || cmd == ZOOM_REGION || cmd == PAN_TOOL {
        return app.edit_mode == cmd;
    }
    if cmd == SELECT_TOOL && app.edit_mode != 0 {
        return false;
    }
    if cmd == DIM_EXTENSIONS {
        return app.dim_extensions;
    }
    if cmd >= DOCK_FIRST && cmd < DOCK_FIRST + PANEL_COUNT {
        return panel_visible(cmd - DOCK_FIRST);
    }
    if cmd == app.variant && app.variant != 0 {
        return true;
    }
    if cmd >= SELECT_TOOL && cmd < END_TOOLS {
        return app.variant == 0 && cmd == app.tool;
    }
    let state: u32 = GetMenuState(GetMenu(app.main), cmd as u32, 0u32);
    return state != (-1i32 as u32) && (state & 8u32) != 0;
}

#[no_mangle]
pub unsafe extern "C" fn toolbar_defaults(f: *mut Json, mut child: *mut i8) {
    if child.is_null() {
        child = face(f);
    }
    if (is(
        f,
        c"family".as_ptr().cast_mut(),
        c"family.stairs".as_ptr().cast_mut(),
    ) as i32)
        != 0
        && app.tool == STAIR
        && (app.stair_kind == 1 || app.stair_kind == 2)
    {
        run_toolbar(NEW_SHAPED_STAIR);
        return;
    }
    let key: *mut i8 = text(f, c"defaults".as_ptr().cast_mut());
    let mut cmd: i32 = command_id(key);
    if strcmp(key, c"walls".as_ptr().cast_mut()) == 0 {
        cmd = WALL_DEFAULTS;
    } else if strcmp(key, c"stairs".as_ptr().cast_mut()) == 0 {
        cmd = STAIR_DEFAULTS;
    } else if strcmp(key, c"doors".as_ptr().cast_mut()) == 0
        || strcmp(key, c"windows".as_ptr().cast_mut()) == 0
    {
        opening_defaults_for(command_id(child));
        return;
    } else if strcmp(key, c"site".as_ptr().cast_mut()) == 0
        || strcmp(key, c"site-driveways".as_ptr().cast_mut()) == 0
        || strcmp(key, c"site-sidewalks".as_ptr().cast_mut()) == 0
    {
        plan_defaults(if strcmp(key, c"site-driveways".as_ptr().cast_mut()) == 0 {
            wide_ptr!("Driveways")
        } else {
            (if strcmp(key, c"site-sidewalks".as_ptr().cast_mut()) == 0 {
                wide_ptr!("Sidewalks")
            } else {
                (if (is(
                    f,
                    c"family".as_ptr().cast_mut(),
                    c"family.terrainModifier".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                {
                    wide_ptr!("Terrain modifiers")
                } else {
                    wide_ptr!("Terrain")
                })
            })
        });
        return;
    } else if strcmp(key, c"foundation".as_ptr().cast_mut()) == 0 {
        cmd = FOUNDATION_DEFAULTS;
    } else if strcmp(key, c"moldings".as_ptr().cast_mut()) == 0 {
        cmd = MOLD_DEFAULTS;
    } else if strcmp(key, c"text".as_ptr().cast_mut()) == 0 {
        cmd = NOTE_DEFAULTS;
    } else if strcmp(key, c"cad-general".as_ptr().cast_mut()) == 0 {
        cmd = CAD_DEFAULTS;
    } else if is(
        f,
        c"family".as_ptr().cast_mut(),
        c"family.plant".as_ptr().cast_mut(),
    ) {
        cmd = PLANT_DEFAULTS;
    } else if strcmp(key, c"Camera Tools".as_ptr().cast_mut()) == 0
        || strncmp(key, c"cameras.".as_ptr().cast_mut(), 8usize) == 0
    {
        cmd = CAM_DEFAULTS;
    } else if strcmp(key, c"framing".as_ptr().cast_mut()) == 0 {
        cmd = FRAMING_DEFAULTS;
    } else if strcmp(key, c"electrical.defaults".as_ptr().cast_mut()) == 0 {
        cmd = ELECTRICAL_DEFAULTS;
    } else if strcmp(key, c"annotate.dimDefaults".as_ptr().cast_mut()) == 0 {
        cmd = DIM_DEFAULTS;
    }
    if cmd == 0 {
        cmd = DEFAULTS;
    }
    run_toolbar(cmd);
}

unsafe fn full_label(key: *mut i8, title: *mut u16, capacity: i32, hotkey: bool) {
    let a: *mut Json = find_id(get(app.lib.data, c"actions".as_ptr().cast_mut()), key);
    let mut name: *mut i8 = if (*text(a, c"toolbar".as_ptr().cast_mut()) as i32) != 0 {
        text(a, c"toolbar".as_ptr().cast_mut())
    } else {
        search_name(a)
    };
    if (*name) == 0 {
        name = if strcmp(key, c"panel.layers".as_ptr().cast_mut()) == 0 {
            c"Active Layer Display Options".as_ptr().cast_mut()
        } else {
            action_name(ui_command(key))
        };
    }
    let mut line: [i8; 1024] = [0; 1024];
    let binding: *mut i8 = if (hotkey as i32) != 0 {
        hotkey_text(a)
    } else {
        c"".as_ptr().cast_mut()
    };
    snprintf(
        &raw mut line as *mut i8,
        size_of::<[i8; 1024]>(),
        c"%s%s%s".as_ptr().cast_mut(),
        name,
        if (*binding as i32) != 0 {
            c"    ".as_ptr().cast_mut()
        } else {
            c"".as_ptr().cast_mut()
        },
        binding,
    );
    wide(title, capacity, &raw mut line as *mut i8);
}

#[no_mangle]
pub unsafe extern "C" fn toolbar_child_info(
    key: *mut i8,
    label: *mut u16,
    hotkey: bool,
    active: *mut bool,
) -> i32 {
    let cmd: i32 = ui_command(key);
    if !label.is_null() {
        full_label(key, label, 512, hotkey);
    }
    if !active.is_null() {
        (*active) = checked(cmd);
    }
    return if (enabled(cmd) as i32) != 0 { cmd } else { 0 };
}

unsafe fn activate_button(btn: *mut ToolButton, key: *mut i8) {
    let cmd: i32 = ui_command(key);
    if !enabled(cmd) {
        return;
    }
    if !btn.is_null() && !(*btn).family.is_null() {
        let family: *mut i8 = text((*btn).family, c"family".as_ptr().cast_mut());
        setstr(
            ensure(app.prefs, c"lastChildTools".as_ptr().cast_mut(), OBJECT),
            family,
            key,
        );
        if !bars.dropdown {
            panel(P_PALETTE);
        }
        palette_family((*btn).family);
        SetTimer(app.main, 8u64, 300u32, null_mut::<c_void>());
    }
    run_toolbar(cmd);
}

unsafe fn setup_bar(h: *mut c_void, px: i32, icons: *mut c_void) {
    SendMessageW(h, (1024 + 30) as u32, (size_of::<_TBBUTTON>() as u64), 0i64);
    SendMessageW(h, (1024 + 48) as u32, 0u64, icons as i64);
    SendMessageW(h, (1024 + 84) as u32, 0u64, ((1 | 8) | 128) as i64);
    SendMessageW(
        h,
        (1024 + 32) as u32,
        0u64,
        ((((((((px as u64) & 65535u64) as u16) as u32)
            | (((((px as u64) & 65535u64) as u16) as u32) << 16)) as i32) as u32) as i64),
    );
    let size: i32 = px + ui_px(8);
    SendMessageW(
        h,
        (1024 + 31) as u32,
        0u64,
        ((((((((size as u64) & 65535u64) as u16) as u32)
            | (((((size as u64) & 65535u64) as u16) as u32) << 16)) as i32) as u32)
            as i64),
    );
    SendMessageW(h, (1024 + 60) as u32, 0u64, 0i64);
}

#[repr(C)]
#[derive(Copy, Clone)]
struct ToolbarsRecord640 {
    pub bar: *mut c_void,
    pub entries: [EditAction; 128],
    pub count: i32,
    pub px: i32,
    pub rows: i32,
    pub width: i32,
    pub updating: bool,
}
static mut editing: ToolbarsRecord640 = unsafe { zeroed::<ToolbarsRecord640>() };
#[no_mangle]
pub unsafe extern "C" fn edit_toolbar() -> *mut c_void {
    return editing.bar;
}

unsafe fn edit_text(definition0: *mut Json, out: *mut u16, capacity: i32, menu: bool) {
    let a: *mut Json = find_id(
        get(app.lib.data, c"actions".as_ptr().cast_mut()),
        id(definition0),
    );
    let key: *mut i8 = hotkey_text(a);
    let mut label: [i8; 768] = [0; 768];
    snprintf(
        &raw mut label as *mut i8,
        size_of::<[i8; 768]>(),
        c"%s%s%s".as_ptr().cast_mut(),
        text(definition0, c"label".as_ptr().cast_mut()),
        if (*key as i32) != 0 {
            (if (menu as i32) != 0 {
                c"\t".as_ptr().cast_mut()
            } else {
                c"    ".as_ptr().cast_mut()
            })
        } else {
            c"".as_ptr().cast_mut()
        },
        key,
    );
    wide(out, capacity, &raw mut label as *mut i8);
}

unsafe fn edit_children(action: EditAction) -> *mut c_void {
    let m: *mut c_void = CreatePopupMenu();
    let kids: *mut Json = get(action.definition, c"children".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(kids) {
            {
                let mut title: [u16; 512] = [0; 512];
                let kid: *mut Json = at(kids, i);
                let cmd: i32 = if action.cmd == ALIGN_ITEMS {
                    (EDIT_ALIGN + i)
                } else {
                    command_id(id(kid))
                };
                edit_text(
                    kid,
                    &raw mut title as *mut u16,
                    ((size_of::<[u16; 512]>() / size_of::<u16>()) as i32),
                    true,
                );
                AppendMenuW(m, 0u32, cmd as u64, &raw mut title as *mut u16);
            }
            i += 1;
        }
    }
    return m;
}

#[no_mangle]
pub unsafe extern "C" fn edit_context(m: *mut c_void) {
    let mut list: [EditAction; 128] = [zeroed::<EditAction>(); 128];
    let n: i32 = edit_actions(
        &raw mut list as *mut EditAction,
        ((size_of::<[EditAction; 128]>() / size_of::<EditAction>()) as i32),
    );
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let action: EditAction = *(&raw mut list as *mut EditAction).offset(i as isize);
                if i != 0
                    && (*(&raw mut list as *mut EditAction).offset((i - 1) as isize)).band
                        != action.band
                {
                    AppendMenuW(m, 2048u32, 0u64, null_mut::<u16>());
                }
                let mut title: [u16; 512] = [0; 512];
                edit_text(
                    action.definition,
                    &raw mut title as *mut u16,
                    ((size_of::<[u16; 512]>() / size_of::<u16>()) as i32),
                    true,
                );
                let flags: u32 = ((0 | (if (action.enabled as i32) != 0 { 0 } else { 1 }))
                    | (if (action.checked as i32) != 0 { 8 } else { 0 }))
                    as u32;
                if !get(action.definition, c"children".as_ptr().cast_mut()).is_null() {
                    AppendMenuW(
                        m,
                        flags | 16u32,
                        edit_children(action) as u64,
                        &raw mut title as *mut u16,
                    );
                } else {
                    AppendMenuW(m, flags, action.cmd as u64, &raw mut title as *mut u16);
                }
            }
            i += 1;
        }
    }
}

unsafe fn context_button(code: i32) -> *mut EditAction {
    if (code < EDIT_BASE
        || code >= EDIT_BASE + editing.count
        || code >= EDIT_BASE + ((size_of::<[EditAction; 128]>() / size_of::<EditAction>()) as i32))
    {
        return null_mut::<EditAction>();
    }
    return (&raw mut editing.entries as *mut EditAction).offset((code - EDIT_BASE) as isize);
}

unsafe fn edit_toolbar_command(cmd: i32) -> bool {
    if cmd >= EDIT_ALIGN && cmd < EDIT_ALIGN + 8 {
        if selection_count() > 1 {
            let k: i32 = cmd - EDIT_ALIGN;
            snprintf(
                &raw mut app.action as *mut i8,
                size_of::<[i8; 128]>(),
                c"%s".as_ptr().cast_mut(),
                text(
                    at(
                        get(
                            find_id(
                                get(app.lib.data, c"editBar".as_ptr().cast_mut()),
                                c"edit.align".as_ptr().cast_mut(),
                            ),
                            c"children".as_ptr().cast_mut(),
                        ),
                        k,
                    ),
                    c"label".as_ptr().cast_mut(),
                ),
            );
            changed(align_items(k));
        }
        return true;
    }
    let entry: *mut EditAction = context_button(cmd);
    if entry.is_null() {
        return false;
    }
    if (editing.updating as i32) != 0 || !(*entry).enabled {
        return true;
    }
    let mut action: i32 = (*entry).cmd;
    if !get((*entry).definition, c"children".as_ptr().cast_mut()).is_null() {
        let mut rc: tagRECT = zeroed::<tagRECT>();
        if SendMessageW(
            editing.bar,
            (1024 + 51) as u32,
            cmd as u64,
            &raw mut rc as i64,
        ) == 0
        {
            return true;
        }
        MapWindowPoints(
            editing.bar,
            null_mut::<c_void>(),
            &raw mut rc as *mut tagPOINT,
            2u32,
        );
        let m: *mut c_void = edit_children(*entry);
        action = native_popup(m, (32 | 256) as u32, rc.left, rc.top, app.main);
        DestroyMenu(m);
    }
    if action != 0 {
        if app.drag != 0 {
            cancel_drag();
        }
        SetFocus(if app.view == PLAN_VIEW {
            app.canvas
        } else {
            app.gl
        });
        run_toolbar(action);
    }
    return true;
}

unsafe fn edit_notify(n: *mut tagNMHDR) -> bool {
    if editing.bar.is_null() || (editing.updating as i32) != 0 || (*n).hwndFrom != editing.bar {
        return false;
    }
    if (*n).code == (-710i32 as u32) {
        return edit_toolbar_command((*(n as *mut tagNMTOOLBARW)).iItem);
    }
    if (*n).code == (-719i32 as u32) {
        let tip: *mut tagNMTBGETINFOTIPW = n as *mut tagNMTBGETINFOTIPW;
        let entry: *mut EditAction = context_button((*tip).iItem);
        if !entry.is_null() && (*tip).cchTextMax > 0 {
            edit_text(
                (*entry).definition,
                (*tip).pszText,
                (*tip).cchTextMax,
                false,
            );
            return true;
        }
    }
    if (*n).code == (-713i32 as u32) {
        let hot: *mut tagNMTBHOTITEM = n as *mut tagNMTBHOTITEM;
        let entry: *mut EditAction = context_button((*hot).idNew);
        if entry.is_null() || ((*hot).dwFlags & 32u32) != 0 {
            status();
        } else if !app.status.is_null() {
            let a: *mut Json = find_id(
                get(app.lib.data, c"actions".as_ptr().cast_mut()),
                id((*entry).definition),
            );
            let mut title: [u16; 512] = [0; 512];
            let mut hint: [u16; 768] = [0; 768];
            let mut msg: [u16; 1290] = [0; 1290];
            edit_text(
                (*entry).definition,
                &raw mut title as *mut u16,
                ((size_of::<[u16; 512]>() / size_of::<u16>()) as i32),
                false,
            );
            wide(
                &raw mut hint as *mut u16,
                ((size_of::<[u16; 768]>() / size_of::<u16>()) as i32),
                text(a, c"hint".as_ptr().cast_mut()),
            );
            swprintf(
                &raw mut msg as *mut u16,
                (((size_of::<[u16; 1290]>() / size_of::<u16>()) as i32) as usize),
                wide_ptr!("%ls    %ls"),
                &raw mut title as *mut u16,
                &raw mut hint as *mut u16,
            );
            SetWindowTextW(app.status, &raw mut msg as *mut u16);
        }
        return true;
    }
    return false;
}

unsafe fn init_edit_bar() {
    editing.bar = CreateWindowExW(
        0u32,
        wide_ptr!("ToolbarWindow32"),
        wide_ptr!("Edit Toolbar"),
        ((((((((1073741824 | 33554432) | 67108864) | 64) | 4) | 8) | 256) | 2048) | 4096) as u32,
        0,
        0,
        1,
        1,
        app.main,
        null_mut::<c_void>(),
        app.instance,
        null_mut::<c_void>(),
    );
    if !editing.bar.is_null() {
        setup_bar(editing.bar, ui_px(24), null_mut::<c_void>());
    }
}

unsafe fn edit_toolbar_reset() {
    if !editing.bar.is_null() {
        DestroyWindow(editing.bar);
    }
    memset(
        &raw mut editing as *mut c_void,
        0,
        size_of::<ToolbarsRecord640>(),
    );
}

unsafe fn edit_rows(width: i32) -> i32 {
    if editing.bar.is_null()
        || editing.px == 0
        || !option(app.prefs, c"showToolbars".as_ptr().cast_mut(), true)
    {
        return 0;
    }
    let mut w: i32 = ui_px(4);
    {
        let mut i: i32 = 0;
        while i < editing.count {
            {
                if i != 0
                    && (*(&raw mut editing.entries as *mut EditAction).offset((i - 1) as isize))
                        .band
                        != (*(&raw mut editing.entries as *mut EditAction).offset(i as isize)).band
                {
                    w += ui_px(10);
                }
                w += editing.px
                    + ui_px(8)
                    + (if !get(
                        (*(&raw mut editing.entries as *mut EditAction).offset(i as isize))
                            .definition,
                        c"children".as_ptr().cast_mut(),
                    )
                    .is_null()
                    {
                        ui_px(18)
                    } else {
                        0
                    });
            }
            i += 1;
        }
    }
    return clamp(
        ceil((w as f64) / fmax(1.0f64, width as f64)),
        1.0f64,
        4.0f64,
    ) as i32;
}

#[no_mangle]
pub unsafe extern "C" fn edit_arrange(width: i32, bottom: i32) -> i32 {
    if editing.bar.is_null() {
        return 0;
    }
    editing.width = width;
    editing.rows = edit_rows(width);
    let mut height: i32 = 0;
    if editing.rows > 0 {
        height = editing.px + ui_px(10);
        let n: i32 = SendMessageW(editing.bar, (1024 + 24) as u32, 0u64, 0i64) as i32;
        if n > 0 {
            let mut bounds: tagRECT = zeroed::<tagRECT>();
            let mut last: tagRECT = zeroed::<tagRECT>();
            SendMessageW(
                editing.bar,
                (1024 + 39) as u32,
                ((((((((editing.rows as u64) & 65535u64) as u16) as u32)
                    | ((((1u64 & 65535u64) as u16) as u32) << 16)) as i32) as u32)
                    as u64),
                &raw mut bounds as i64,
            );
            if SendMessageW(
                editing.bar,
                (1024 + 29) as u32,
                (n - 1) as u64,
                &raw mut last as i64,
            ) != 0
            {
                height = fmax(height as f64, (last.bottom + ui_px(2)) as f64) as i32;
            }
        }
        MoveWindow(editing.bar, 0, bottom - height, width, height, 1);
    }
    ShowWindow(editing.bar, if height != 0 { 8 } else { 0 });
    return height;
}

unsafe fn edit_refresh(icons: *mut c_void, px: i32) {
    if editing.bar.is_null() || (editing.updating as i32) != 0 {
        return;
    }
    editing.updating = true;
    let mut next: [EditAction; 128] = [zeroed::<EditAction>(); 128];
    let n: i32 = edit_actions(
        &raw mut next as *mut EditAction,
        ((size_of::<[EditAction; 128]>() / size_of::<EditAction>()) as i32),
    );
    let mut rebuild: bool = n != editing.count
        || editing.px != px
        || icons != (SendMessageW(editing.bar, (1024 + 49) as u32, 0u64, 0i64) as *mut c_void);
    {
        let mut i: i32 = 0;
        while !rebuild && i < n {
            rebuild = (*(&raw mut editing.entries as *mut EditAction).offset(i as isize))
                .definition
                != (*(&raw mut next as *mut EditAction).offset(i as isize)).definition;
            i += 1;
        }
    }
    editing.count = n;
    editing.px = px;
    memcpy(
        (&raw mut editing.entries as *mut EditAction) as *mut c_void,
        (&raw mut next as *mut EditAction) as *mut c_void,
        (size_of::<EditAction>() * (n as usize)),
    );
    let bar: *mut c_void = editing.bar;
    if rebuild {
        let mut total: i32 = SendMessageW(bar, (1024 + 24) as u32, 0u64, 0i64) as i32;
        while total > 0 {
            SendMessageW(
                bar,
                (1024 + 22) as u32,
                {
                    let place = &raw mut total;
                    *place -= 1;
                    *place
                } as u64,
                0i64,
            );
        }
        setup_bar(bar, px, icons);
    }
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let a: EditAction = *(&raw mut next as *mut EditAction).offset(i as isize);
                let code: i32 = EDIT_BASE + i;
                if rebuild {
                    if i != 0
                        && (*(&raw mut next as *mut EditAction).offset((i - 1) as isize)).band
                            != a.band
                    {
                        let mut sep: _TBBUTTON = _TBBUTTON {
                            iBitmap: ui_px(8),
                            fsStyle: 1u8,
                            ..zeroed()
                        };
                        SendMessageW(bar, (1024 + 68) as u32, 1u64, &raw mut sep as i64);
                    }
                    let def: *mut Json = a.definition;
                    let name: *mut i8 = if !get(def, c"icon".as_ptr().cast_mut()).is_null() {
                        text(def, c"icon".as_ptr().cast_mut())
                    } else {
                        id(def)
                    };
                    let mut b: _TBBUTTON = _TBBUTTON {
                        iBitmap: icon_number(name),
                        idCommand: code,
                        fsStyle: (if !get(def, c"children".as_ptr().cast_mut()).is_null() {
                            128
                        } else {
                            0
                        }) as u8,
                        iString: -1i32 as i64,
                        ..zeroed()
                    };
                    SendMessageW(bar, (1024 + 68) as u32, 1u64, &raw mut b as i64);
                }
                SendMessageW(bar, (1024 + 1) as u32, code as u64, a.enabled as i64);
                SendMessageW(bar, (1024 + 2) as u32, code as u64, a.checked as i64);
            }
            i += 1;
        }
    }
    editing.updating = false;
    if editing.width != 0 && edit_rows(editing.width) != editing.rows {
        PostMessageW(app.main, (32768 + 80) as u32, 0u64, 0i64);
    }
}

unsafe fn from_id(code: i32) -> *mut ToolButton {
    if (code < 8700
        || code >= 8700 + ((size_of::<[ToolButton; 160]>() / size_of::<ToolButton>()) as i32))
    {
        return null_mut::<ToolButton>();
    }
    let i: i32 = code - 8700;
    return (if i < bars.n {
        (&raw mut bars.buttons as *mut ToolButton).offset(i as isize)
    } else {
        null_mut::<ToolButton>()
    });
}

#[no_mangle]
pub unsafe extern "C" fn tools_command(cmd: i32) -> bool {
    if edit_toolbar_command(cmd) {
        return true;
    }
    let b: *mut ToolButton = from_id(cmd);
    if !b.is_null() {
        if !(*b).key.is_null() && !bars.pressed {
            activate_button(b, (*b).key);
        }
        return true;
    }
    if cmd == BAR_RESET {
        let mut key: [i8; 64] = [0; 64];
        arrangement_key(&raw mut key as *mut i8);
        unset(
            get(app.prefs, c"toolbarArrangement".as_ptr().cast_mut()),
            &raw mut key as *mut i8,
        );
    } else if cmd == BAR_PALETTE || cmd == BAR_DROPDOWN {
        setstr(
            app.prefs,
            c"toolbarMode".as_ptr().cast_mut(),
            if cmd == BAR_PALETTE {
                c"palette".as_ptr().cast_mut()
            } else {
                c"dropdown".as_ptr().cast_mut()
            },
        );
        if cmd == BAR_PALETTE {
            panel(P_PALETTE);
        } else {
            panel_close(P_PALETTE);
        }
    } else if cmd >= BAR_CONFIG
        && cmd < BAR_CONFIG + count(get(toolbars(), c"configs".as_ptr().cast_mut()))
    {
        setstr(
            app.prefs,
            c"toolbarConfig".as_ptr().cast_mut(),
            id(at(
                get(toolbars(), c"configs".as_ptr().cast_mut()),
                cmd - BAR_CONFIG,
            )),
        );
    } else if (cmd >= BAR_SIZE
        && cmd < BAR_SIZE + ((size_of::<[i32; 6]>() / size_of::<i32>()) as i32))
    {
        setnum(
            app.prefs,
            c"toolbarButtonSize".as_ptr().cast_mut(),
            *(&raw mut sizes as *mut i32).offset((cmd - BAR_SIZE) as isize) as f64,
        );
    } else if cmd >= BAR_TOGGLE && cmd < BAR_TOGGLE + 48 {
        toggle_bar(section_at(cmd - BAR_TOGGLE));
    } else {
        return false;
    }
    changed_bars();
    return true;
}

unsafe fn bar_context(h: *mut c_void, mut pt: tagPOINT) {
    if pt.x == (-1i32) && pt.y == (-1i32) {
        GetCursorPos(&raw mut pt);
    }
    let m: *mut c_void = CreatePopupMenu();
    tools_menu(m);
    let cmd: i32 = native_popup(m, (256 | 2) as u32, pt.x, pt.y, h);
    DestroyMenu(m);
    if cmd != 0 {
        run_toolbar(cmd);
    }
}

unsafe fn family_popup(button: *mut ToolButton) {
    if button.is_null() || (*button).family.is_null() {
        return;
    }
    let a: *mut Json = get((*button).family, c"children".as_ptr().cast_mut());
    let m: *mut c_void = CreatePopupMenu();
    {
        let mut i: i32 = 0;
        while i < count(a) {
            {
                let key: *mut i8 = str(at(a, i));
                let cmd: i32 = ui_command(key);
                let mut title: [u16; 512] = [0; 512];
                full_label(
                    key,
                    &raw mut title as *mut u16,
                    ((size_of::<[u16; 512]>() / size_of::<u16>()) as i32),
                    true,
                );
                AppendMenuW(
                    m,
                    ((0 | (if (enabled(cmd) as i32) != 0 { 0 } else { 1 }))
                        | (if (checked(cmd) as i32) != 0 { 8 } else { 0 }))
                        as u32,
                    (i + 1) as u64,
                    &raw mut title as *mut u16,
                );
            }
            i += 1;
        }
    }
    AppendMenuW(m, 2048u32, 0u64, null_mut::<u16>());
    AppendMenuW(m, 0u32, 1000u64, wide_ptr!("Default Settings..."));
    let mut r: tagRECT = zeroed::<tagRECT>();
    SendMessageW(
        (*button).bar,
        (1024 + 51) as u32,
        (*button).code as u64,
        &raw mut r as i64,
    );
    MapWindowPoints(
        (*button).bar,
        null_mut::<c_void>(),
        &raw mut r as *mut tagPOINT,
        2u32,
    );
    let pos: i32 = native_popup(m, ((256 | 0) | 0) as u32, r.left, r.bottom, app.main);
    DestroyMenu(m);
    if pos == 1000 {
        toolbar_defaults((*button).family, (*button).key);
    } else if pos > 0 && pos <= count(a) {
        activate_button(button, str(at(a, pos - 1)));
    }
}

unsafe fn hit_button(h: *mut c_void, mut pt: tagPOINT) -> *mut ToolButton {
    let index: i32 = SendMessageW(h, (1024 + 69) as u32, 0u64, &raw mut pt as i64) as i32;
    let mut tb: _TBBUTTON = zeroed::<_TBBUTTON>();
    return (if index >= 0
        && SendMessageW(h, (1024 + 23) as u32, index as u64, &raw mut tb as i64) != 0
    {
        from_id(tb.idCommand)
    } else {
        null_mut::<ToolButton>()
    });
}

unsafe fn show_chevron(rb: *mut tagNMREBARCHEVRON) {
    if (*rb).wID >= (bars.ng as u32) {
        return;
    }
    let g: *mut ToolGroup = (&raw mut bars.groups as *mut ToolGroup).offset((*rb).wID as isize);
    let m: *mut c_void = CreatePopupMenu();
    {
        let mut i: i32 = 0;
        while i < (*g).count {
            {
                let btn: *mut ToolButton = (&raw mut bars.buttons as *mut ToolButton)
                    .offset((*g).first as isize)
                    .offset(i as isize);
                if !(*btn).key.is_null() {
                    AppendMenuW(
                        m,
                        (0 | (if (enabled((*btn).cmd) as i32) != 0 {
                            0
                        } else {
                            1
                        })) as u32,
                        (*btn).code as u64,
                        &raw mut (*btn).label as *mut u16,
                    );
                }
            }
            i += 1;
        }
    }
    let mut r: tagRECT = (*rb).rc;
    MapWindowPoints(
        bars.rebar,
        null_mut::<c_void>(),
        &raw mut r as *mut tagPOINT,
        2u32,
    );
    let cmd: i32 = native_popup(m, 256u32, r.left, r.bottom, app.main);
    DestroyMenu(m);
    let btn: *mut ToolButton = from_id(cmd);
    if !btn.is_null() {
        if !(*btn).family.is_null() {
            family_popup(btn);
        } else {
            activate_button(btn, (*btn).key);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn tools_notify(n: *mut tagNMHDR) -> bool {
    if bars.rebar.is_null() || (bars.busy as i32) != 0 || n.is_null() {
        return false;
    }
    if edit_notify(n) {
        return true;
    }
    if (*n).hwndFrom == bars.rebar {
        if (*n).code == (-836i32 as u32) {
            save_positions();
            return true;
        }
        if (*n).code == (-841i32 as u32) {
            show_chevron(n as *mut tagNMREBARCHEVRON);
            return true;
        }
        if (*n).code == (-831i32 as u32) {
            PostMessageW(app.main, (32768 + 80) as u32, 0u64, 0i64);
            return true;
        }
    }
    if (*n).code == (-710i32 as u32) {
        let btn: *mut ToolButton = from_id((*(n as *mut tagNMTOOLBARW)).iItem);
        if !btn.is_null() && !(*btn).family.is_null() {
            family_popup(btn);
            return true;
        }
    }
    if (*n).code == (-719i32 as u32) {
        let tip: *mut tagNMTBGETINFOTIPW = n as *mut tagNMTBGETINFOTIPW;
        let btn: *mut ToolButton = from_id((*tip).iItem);
        if !btn.is_null() && !(*tip).pszText.is_null() && (*tip).cchTextMax > 0 {
            wcsncpy_s(
                (*tip).pszText,
                (*tip).cchTextMax as usize,
                &raw mut (*btn).label as *mut u16,
                -1i32 as usize,
            );
            return true;
        }
    }
    if (*n).code == (-713i32 as u32) {
        let hot: *mut tagNMTBHOTITEM = n as *mut tagNMTBHOTITEM;
        let btn: *mut ToolButton = from_id((*hot).idNew);
        if ((*hot).dwFlags & 32u32) != 0 || btn.is_null() {
            status();
        } else if !(*btn).key.is_null() {
            let a: *mut Json = find_id(
                get(app.lib.data, c"actions".as_ptr().cast_mut()),
                (*btn).key,
            );
            let mut hint: [u16; 1024] = [0; 1024];
            wide(
                &raw mut hint as *mut u16,
                ((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32),
                text(a, c"hint".as_ptr().cast_mut()),
            );
            if !app.status.is_null() {
                SetWindowTextW(
                    app.status,
                    if (*(&raw mut hint as *mut u16) as i32) != 0 {
                        (&raw mut hint as *mut u16)
                    } else {
                        (&raw mut (*btn).label as *mut u16)
                    },
                );
            }
        }
    }
    return false;
}

unsafe fn current_view_focus() {
    let h: *mut c_void = workspace_active();
    SetFocus(if !h.is_null() {
        h
    } else {
        (if app.view == PLAN_VIEW {
            app.canvas
        } else {
            app.gl
        })
    });
}

#[no_mangle]
pub unsafe extern "C" fn toolbar_control(name: *mut i8) -> *mut c_void {
    {
        let mut i: i32 = 0;
        while i < bars.n {
            {
                let btn: *mut ToolButton =
                    (&raw mut bars.buttons as *mut ToolButton).offset(i as isize);
                if !(*btn).field.is_null()
                    && !(*btn).control.is_null()
                    && strcmp((*btn).control, name) == 0
                {
                    return (*btn).field;
                }
            }
            i += 1;
        }
    }
    return null_mut::<c_void>();
}

unsafe fn search_draw(item: *mut tagDRAWITEMSTRUCT) -> bool {
    if item.is_null()
        || (*item).CtlType != 3u32
        || (*item).hwndItem != bars.search
        || ((*item).itemState & 4096u32) != 0
    {
        return false;
    }
    let dc: *mut c_void = (*item).hDC;
    let depth: i32 = SaveDC(dc);
    let mut r: tagRECT = (*item).rcItem;
    let active: bool = ((*item).itemState & 1u32) != 0u32 && bars.nr != 0;
    SetDCBrushColor(
        dc,
        if (active as i32) != 0 {
            ui_palette.pressed
        } else {
            ui_palette.field
        },
    );
    FillRect(dc, &raw mut r, GetStockObject(18));
    SetBkMode(dc, 1);
    SelectObject(dc, app.font);
    SetTextColor(dc, ui_palette.muted);
    let flags: u32 = (((2048 | 32768) | 4) | 32) as u32;
    r.left += ui_px(6);
    r.right -= ui_px(6);
    if ((*item).itemID < (bars.nr as u32)) {
        let a: *mut Json =
            *(&raw mut bars.results as *mut *mut Json).offset((*item).itemID as isize);
        let available: bool = enabled(ui_command(id(a)));
        let icon: i32 = icon_number(id(a));
        if !bars.icons.is_null() && icon >= 0 {
            ImageList_Draw(
                bars.icons,
                icon,
                dc,
                r.left,
                ((r.top + r.bottom) - bars.px) / 2,
                (if (available as i32) != 0 { 1 } else { 4 }) as u32,
            );
        }
        r.left += bars.px + ui_px(8);
        let mut name: [u16; 512] = [0; 512];
        let mut path: [u16; 512] = [0; 512];
        let mut key: [u16; 96] = [0; 96];
        wide(
            &raw mut name as *mut u16,
            ((size_of::<[u16; 512]>() / size_of::<u16>()) as i32),
            search_name(a),
        );
        wide(
            &raw mut path as *mut u16,
            ((size_of::<[u16; 512]>() / size_of::<u16>()) as i32),
            text(a, c"path".as_ptr().cast_mut()),
        );
        wide(
            &raw mut key as *mut u16,
            ((size_of::<[u16; 96]>() / size_of::<u16>()) as i32),
            hotkey_text(a),
        );
        if (*(&raw mut key as *mut u16)) != 0 {
            DrawTextW(
                dc,
                &raw mut key as *mut u16,
                -1i32,
                &raw mut r,
                flags | 2u32,
            );
            let mut size: tagSIZE = zeroed::<tagSIZE>();
            if GetTextExtentPoint32W(
                dc,
                &raw mut key as *mut u16,
                wcslen(&raw mut key as *mut u16) as i32,
                &raw mut size,
            ) != 0
            {
                r.right -= size.cx + ui_px(10);
            }
        }
        if (*(&raw mut path as *mut u16)) != 0 {
            let mut p: tagRECT = r;
            p.top = {
                let value = (r.top + r.bottom) / 2;
                r.bottom = value;
                value
            };
            DrawTextW(dc, &raw mut path as *mut u16, -1i32, &raw mut p, flags);
        }
        SetTextColor(
            dc,
            if (available as i32) != 0 {
                ui_palette.text
            } else {
                ui_palette.muted
            },
        );
        DrawTextW(dc, &raw mut name as *mut u16, -1i32, &raw mut r, flags);
    } else if bars.nr == 0 && (*item).itemID == 0u32 {
        DrawTextW(dc, wide_ptr!("No tools found"), -1i32, &raw mut r, flags);
    }
    RestoreDC(dc, depth);
    return true;
}

unsafe fn restore_search(range: u32) {
    SetWindowTextW(bars.search, &raw mut bars.query as *mut u16);
    SendMessageW(bars.search, 322u32, 0u64, range as i64);
}

unsafe fn highlight_result(index: i32) {
    if index < 0 || index >= bars.nr {
        return;
    }
    bars.highlight = index;
    let mut info: tagCOMBOBOXINFO = tagCOMBOBOXINFO {
        cbSize: (size_of::<tagCOMBOBOXINFO>() as u32),
        ..zeroed()
    };
    if GetComboBoxInfo(bars.search, &raw mut info) != 0 && !info.hwndList.is_null() {
        SendMessageW(info.hwndList, 390u32, index as u64, 0i64);
    }
    let a: *mut Json = *(&raw mut bars.results as *mut *mut Json).offset(index as isize);
    let mut hint: [u16; 1024] = [0; 1024];
    wide(
        &raw mut hint as *mut u16,
        ((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32),
        if (*text(a, c"hint".as_ptr().cast_mut()) as i32) != 0 {
            text(a, c"hint".as_ptr().cast_mut())
        } else {
            search_name(a)
        },
    );
    if !app.status.is_null() {
        SetWindowTextW(app.status, &raw mut hint as *mut u16);
    }
}

unsafe fn list_matches() {
    if (bars.editing as i32) != 0 || bars.search.is_null() {
        return;
    }
    bars.editing = true;
    let h: *mut c_void = bars.search;
    GetWindowTextW(
        h,
        &raw mut bars.query as *mut u16,
        ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
    );
    let range: u32 = SendMessageW(h, 320u32, 0u64, 0i64) as u32;
    bars.nr = tool_matches(
        &raw mut bars.query as *mut u16,
        &raw mut bars.results as *mut *mut Json,
        ((size_of::<[*mut Json; 14]>() / size_of::<*mut Json>()) as i32),
    );
    bars.highlight = 0;
    SendMessageW(h, 331u32, 0u64, 0i64);
    {
        let mut i: i32 = 0;
        while i < bars.nr {
            {
                let a: *mut Json = *(&raw mut bars.results as *mut *mut Json).offset(i as isize);
                let mut line: [i8; 1024] = [0; 1024];
                let mut label: [u16; 1024] = [0; 1024];
                snprintf(
                    &raw mut line as *mut i8,
                    size_of::<[i8; 1024]>(),
                    c"%s      %s     %s".as_ptr().cast_mut(),
                    search_name(a),
                    text(a, c"path".as_ptr().cast_mut()),
                    hotkey_text(a),
                );
                wide(
                    &raw mut label as *mut u16,
                    ((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32),
                    &raw mut line as *mut i8,
                );
                SendMessageW(h, 323u32, 0u64, (&raw mut label as *mut u16) as i64);
            }
            i += 1;
        }
    }
    let mut q: *mut u16 = &raw mut bars.query as *mut u16;
    while search_space(*q) {
        q = q.add(1);
    }
    if bars.nr == 0 && (*q as i32) != 0 {
        ((SendMessageW(h, 323u32, 0u64, wide_ptr!("No tools found") as i64) as u32) as i32);
    }
    if IsWindowVisible(h) != 0 {
        SendMessageW(h, 335u32, (((*q as i32) != 0) as i32) as u64, 0i64);
    }
    restore_search(range);
    if bars.nr != 0 {
        highlight_result(0);
    } else {
        status();
    }
    bars.editing = false;
}

unsafe fn clear_search() {
    bars.editing = true;
    (*(&raw mut bars.query as *mut u16).offset(0isize)) = 0u16;
    bars.nr = {
        let value = 0;
        bars.highlight = value;
        value
    };
    ((SendMessageW(bars.search, 335u32, 0u64, 0i64) as u32) as i32);
    ((SendMessageW(bars.search, 331u32, 0u64, 0i64) as u32) as i32);
    SetWindowTextW(bars.search, wide_ptr!(""));
    bars.editing = false;
    current_view_focus();
    status();
}

unsafe fn choose_result(index: i32) {
    if index < 0 || index >= bars.nr {
        return;
    }
    let a: *mut Json = *(&raw mut bars.results as *mut *mut Json).offset(index as isize);
    if !enabled(ui_command(id(a))) {
        let mut label: [u16; 512] = [0; 512];
        let mut message: [u16; 600] = [0; 600];
        wide(
            &raw mut label as *mut u16,
            ((size_of::<[u16; 512]>() / size_of::<u16>()) as i32),
            search_name(a),
        );
        swprintf(
            &raw mut message as *mut u16,
            (((size_of::<[u16; 600]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("%ls is not available right now."),
            &raw mut label as *mut u16,
        );
        if !app.status.is_null() {
            SetWindowTextW(app.status, &raw mut message as *mut u16);
        }
        return;
    }
    clear_search();
    activate_button(null_mut::<ToolButton>(), id(a));
}

#[no_mangle]
pub unsafe extern "C" fn tools_focus_search() -> bool {
    if bars.search.is_null() || IsWindowVisible(bars.search) == 0 {
        return false;
    }
    SetFocus(bars.search);
    ((SendMessageW(
        bars.search,
        322u32,
        0u64,
        (((((((0u64 & 65535u64) as u16) as u32)
            | (((((-1i32 as u64) & 65535u64) as u16) as u32) << 16)) as i32) as u32)
            as i64),
    ) as u32) as i32);
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn tools_input(m: *mut tagMSG) -> bool {
    if bars.rebar.is_null() || (*m).message != 256u32 || (*m).hwnd.is_null() {
        return false;
    }
    let ctrl: bool = ((GetKeyState(17) as i32) < 0);
    let shift: bool = ((GetKeyState(16) as i32) < 0);
    if IsChild(bars.rebar, (*m).hwnd) == 0 {
        return false;
    }
    if view_shortcut(
        (*m).wParam as i32,
        ctrl,
        shift,
        ((GetKeyState(18) as i32) < 0),
    ) {
        return true;
    }
    let search: bool = !bars.search.is_null()
        && ((*m).hwnd == bars.search || IsChild(bars.search, (*m).hwnd) != 0);
    if search {
        if (*m).wParam == 40u64 || (*m).wParam == 38u64 {
            if bars.nr != 0 {
                if IsWindowVisible(bars.search) != 0
                    && ((SendMessageW(bars.search, 343u32, 0u64, 0i64) as u32) as i32) == 0
                {
                    ((SendMessageW(bars.search, 335u32, 1u64, 0i64) as u32) as i32);
                }
                let d: i32 = if (*m).wParam == 40u64 { 1 } else { (-1i32) };
                highlight_result((bars.highlight + d + bars.nr) % bars.nr);
            }
            return true;
        }
        if (*m).wParam == 13u64 {
            choose_result(bars.highlight);
            return true;
        }
        if (*m).wParam == 27u64 {
            clear_search();
            return true;
        }
        if (ctrl as i32) != 0 && (*m).wParam == 65u64 {
            ((SendMessageW(
                bars.search,
                322u32,
                0u64,
                (((((((0u64 & 65535u64) as u16) as u32)
                    | (((((-1i32 as u64) & 65535u64) as u16) as u32) << 16))
                    as i32) as u32) as i64),
            ) as u32) as i32);
            return true;
        }
    }
    if (*m).wParam == 9u64 {
        current_view_focus();
        return true;
    }
    TranslateMessage(m);
    DispatchMessageW(m);
    return true;
}

unsafe fn field_action(btn: *mut ToolButton, notify: i32) -> bool {
    if (bars.busy as i32) != 0 || (bars.editing as i32) != 0 {
        return false;
    }
    if (*btn).field == bars.search {
        if notify == 5 || (notify == 3 && (*(&raw mut bars.query as *mut u16) as i32) != 0) {
            list_matches();
        }
        if notify == 9 {
            choose_result((SendMessageW(bars.search, 327u32, 0u64, 0i64) as u32) as i32);
        }
        if notify == 8 && (*(&raw mut bars.query as *mut u16) as i32) != 0 {
            bars.editing = true;
            restore_search(
                ((((((((wcslen(&raw mut bars.query as *mut u16) as u16) as u64) & 65535u64) as u16)
                    as u32)
                    | ((((((wcslen(&raw mut bars.query as *mut u16) as u16) as u64) & 65535u64)
                        as u16) as u32)
                        << 16)) as i32) as u32),
            );
            bars.editing = false;
        }
        if notify == 4 {
            status();
        }
    } else if notify == 9 || notify == 1 {
        let index: i32 = (SendMessageW((*btn).field, 327u32, 0u64, 0i64) as u32) as i32;
        if index < 0 {
            return true;
        }
        if strcmp((*btn).control, c"floor".as_ptr().cast_mut()) == 0 {
            if index != app.level {
                change_floor(index);
            }
        } else if strcmp((*btn).control, c"viewTab".as_ptr().cast_mut()) == 0 {
            let active: i32 = if !app.tab.is_null() {
                (SendMessageW(app.tab, (4864 + 11) as u32, 0u64, 0i64) as i32)
            } else {
                (-1i32)
            };
            if index != active {
                view_select(index);
            }
        } else if strcmp((*btn).control, c"planView".as_ptr().cast_mut()) == 0 {
            let view: *mut Json = at(get(plan(), c"layerSets".as_ptr().cast_mut()), index);
            if !view.is_null() && !is(plan(), c"activeLayerSet".as_ptr().cast_mut(), id(view)) {
                run_toolbar(LAYER_SETS + index);
            }
        }
    }
    return true;
}

unsafe fn cancel_hold(h: *mut c_void) {
    KillTimer(h, 9447u64);
    bars.holding = 0;
}

unsafe extern "C" fn toolbar_proc(
    h: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    sid: u64,
    data: u64,
) -> i64 {
    data;
    if msg == 43u32 && (search_draw(lp as *mut tagDRAWITEMSTRUCT) as i32) != 0 {
        return 1i64;
    }
    if msg == 123u32 {
        bar_context(
            h,
            tagPOINT {
                x: ((((lp as u64) & 65535u64) as u16) as i16) as i32,
                y: (((((lp as u64) >> 16) & 65535u64) as u16) as i16) as i32,
            },
        );
        return 0i64;
    }
    if msg == 273u32 {
        let btn: *mut ToolButton = from_id(((wp & 65535u64) as u16) as i32);
        if !btn.is_null() {
            if !(*btn).field.is_null() {
                field_action(btn, (((wp >> 16) & 65535u64) as u16) as i32);
            } else if !bars.busy {
                tools_command((*btn).code);
            }
            return 0i64;
        }
    }
    if msg == 78u32 && (tools_notify(lp as *mut tagNMHDR) as i32) != 0 {
        return 0i64;
    }
    if sid == 2u64 {
        if msg == 513u32 || msg == 515u32 {
            let pt: tagPOINT = tagPOINT {
                x: ((((lp as u64) & 65535u64) as u16) as i16) as i32,
                y: (((((lp as u64) >> 16) & 65535u64) as u16) as i16) as i32,
            };
            let btn: *mut ToolButton = hit_button(h, pt);
            bars.pressed = false;
            cancel_hold(h);
            if !btn.is_null() && !(*btn).family.is_null() {
                if msg == 515u32 {
                    toolbar_defaults((*btn).family, (*btn).key);
                    return 0i64;
                }
                if bars.dropdown {
                    bars.holding = (*btn).code;
                    SetTimer(h, 9447u64, 350u32, null_mut::<c_void>());
                    let mut ev: tagTRACKMOUSEEVENT = tagTRACKMOUSEEVENT {
                        cbSize: (size_of::<tagTRACKMOUSEEVENT>() as u32),
                        dwFlags: 2u32,
                        hwndTrack: h,
                        dwHoverTime: 0u32,
                    };
                    TrackMouseEvent(&raw mut ev);
                }
            }
        }
        if msg == 31u32 && GetCapture() == h && !bars.pressed {
            bars.pressed = true;
            SendMessageW(
                h,
                514u32,
                0u64,
                ((((((((-1i32 as u64) & 65535u64) as u16) as u32)
                    | (((((-1i32 as u64) & 65535u64) as u16) as u32) << 16))
                    as i32) as u32) as i64),
            );
            bars.pressed = false;
        }
        if msg == 275u32 && wp == 9447u64 && bars.holding != 0 {
            let btn: *mut ToolButton = from_id(bars.holding);
            cancel_hold(h);
            if !btn.is_null() && (*btn).bar == h && GetCapture() == h {
                SendMessageW(h, 31u32, 0u64, 0i64);
                family_popup(btn);
            }
            return 0i64;
        }
        if (msg == 514u32 || msg == 533u32 || msg == 675u32 || msg == 31u32) && bars.holding != 0 {
            cancel_hold(h);
        }
    }
    return DefSubclassProc(h, msg, wp, lp);
}

unsafe fn create_combo(btn: *mut ToolButton, width: i32) -> *mut c_void {
    let search: bool = strcmp((*btn).control, c"search".as_ptr().cast_mut()) == 0;
    let kind: u32 = (if (search as i32) != 0 {
        (((2 | 64) | 512) | 16)
    } else {
        3
    }) as u32;
    let h: *mut c_void = CreateWindowExW(
        0u32,
        wide_ptr!("COMBOBOX"),
        wide_ptr!(""),
        (((((1073741824 | 268435456) | 65536) | 2097152) | 1024) as u32) | kind,
        0,
        0,
        width,
        ui_px(310),
        (*btn).bar,
        ((*btn).code as i64) as *mut c_void,
        app.instance,
        null_mut::<c_void>(),
    );
    if h.is_null() {
        return null_mut::<c_void>();
    }
    SendMessageW(h, 48u32, app.font as u64, 1i64);
    if search {
        bars.search = h;
        SendMessageW(
            h,
            339u32,
            0u64,
            (fmax(ui_px(40) as f64, (bars.px + ui_px(4)) as f64) as i32) as i64,
        );
        ((SendMessageW(
            h,
            321u32,
            ((((size_of::<[u16; 256]>() / size_of::<u16>()) as i32) - 1) as u64),
            0i64,
        ) as u32) as i32);
        SendMessageW(h, (5888 + 3) as u32, 0u64, wide_ptr!("Tool Search") as i64);
    }
    SendMessageW(
        h,
        352u32,
        ui_px(if (search as i32) != 0 { 480 } else { 300 }) as u64,
        0i64,
    );
    return h;
}

unsafe fn update_button(btn: *mut ToolButton) {
    if !(*btn).field.is_null() || (*btn).key.is_null() {
        return;
    }
    let key: *mut i8 = if !(*btn).family.is_null() {
        face((*btn).family)
    } else {
        (*btn).key
    };
    let cmd: i32 = ui_command(key);
    let fresh: bool = cmd != (*btn).cmd || !(strcmp(key, (*btn).key) == 0);
    (*btn).key = key;
    (*btn).cmd = cmd;
    full_label(
        key,
        &raw mut (*btn).label as *mut u16,
        ((size_of::<[u16; 512]>() / size_of::<u16>()) as i32),
        true,
    );
    let state: u8 = ((if (enabled(cmd) as i32) != 0 { 4 } else { 0 })
        | (if (checked(cmd) as i32) != 0 { 1 } else { 0 })) as u8;
    let old: i32 = SendMessageW((*btn).bar, (1024 + 18) as u32, (*btn).code as u64, 0i64) as i32;
    if (old & (1 | 4)) != (state as i32) {
        SendMessageW(
            (*btn).bar,
            (1024 + 17) as u32,
            (*btn).code as u64,
            ((((((((state as u64) & 65535u64) as u16) as u32)
                | ((((0u64 & 65535u64) as u16) as u32) << 16)) as i32) as u32) as i64),
        );
    }
    if fresh {
        SendMessageW(
            (*btn).bar,
            (1024 + 43) as u32,
            (*btn).code as u64,
            icon_number(key) as i64,
        );
    }
}

unsafe fn make_button(h: *mut c_void, item: *mut Json) {
    if bars.n >= 160 {
        return;
    }
    let btn: *mut ToolButton = (&raw mut bars.buttons as *mut ToolButton).offset(bars.n as isize);
    let field: bool =
        (get(item, c"control".as_ptr().cast_mut()) != (null_mut::<c_void>() as *mut Json));
    let family: *mut Json = find_family(text(item, c"family".as_ptr().cast_mut()));
    let key: *mut i8 = (if (field as i32) != 0 {
        null_mut::<i8>()
    } else {
        (if !family.is_null() {
            face(family)
        } else {
            str(item)
        })
    });
    if !field && (key.is_null() || ui_command(key) == 0) {
        return;
    }
    (*btn) = ToolButton {
        bar: h,
        code: 8700 + bars.n,
        index: SendMessageW(h, (1024 + 24) as u32, 0u64, 0i64) as i32,
        family: family,
        key: key,
        control: text(item, c"control".as_ptr().cast_mut()),
        ..zeroed()
    };
    let mut button: _TBBUTTON = zeroed::<_TBBUTTON>();
    button.idCommand = (*btn).code;
    button.fsState = 4u8;
    if field {
        let width: i32 = ui_px(
            if strcmp((*btn).control, c"floor".as_ptr().cast_mut()) == 0 {
                116
            } else {
                (if strcmp((*btn).control, c"search".as_ptr().cast_mut()) == 0 {
                    168
                } else {
                    142
                })
            },
        );
        button.fsStyle = 1u8;
        button.iBitmap = width + ui_px(4);
        (*btn).field = create_combo(btn, width);
    } else {
        (*btn).cmd = ui_command(key);
        button.iBitmap = icon_number(key);
        full_label(
            key,
            &raw mut (*btn).label as *mut u16,
            ((size_of::<[u16; 512]>() / size_of::<u16>()) as i32),
            true,
        );
        button.fsStyle = (if !family.is_null() && (bars.dropdown as i32) != 0 {
            8
        } else {
            0
        }) as u8;
        button.iString = (&raw mut (*btn).label as *mut u16) as i64;
    }
    bars.n += 1;
    SendMessageW(h, (1024 + 68) as u32, 1u64, &raw mut button as i64);
}

unsafe fn align_fields(group: *mut ToolGroup) {
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*group).count {
            {
                let btn: *mut ToolButton = (&raw mut bars.buttons as *mut ToolButton)
                    .offset((*group).first as isize)
                    .offset(i as isize);
                if (*btn).field.is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut r: tagRECT = zeroed::<tagRECT>();
                if SendMessageW(
                    (*btn).bar,
                    (1024 + 29) as u32,
                    (*btn).index as u64,
                    &raw mut r as i64,
                ) != 0
                {
                    let width: i32 =
                        fmax(ui_px(8) as f64, (r.right - r.left - ui_px(4)) as f64) as i32;
                    let offset: i32 =
                        fmax(0.0f64, ((r.bottom - r.top - ui_px(24)) / 2) as f64) as i32;
                    SetWindowPos(
                        (*btn).field,
                        null_mut::<c_void>(),
                        r.left + ui_px(2),
                        r.top + offset,
                        width,
                        ui_px(310),
                        16u32,
                    );
                }
            }
            i += 1;
        }
    }
}

unsafe fn add_section(spec: *mut Json, first: bool) {
    if spec.is_null() || bars.ng >= 48 {
        return;
    }
    let h: *mut c_void = CreateWindowExW(
        0u32,
        wide_ptr!("ToolbarWindow32"),
        wide_ptr!(""),
        (((((((((1073741824 | 268435456) | 33554432) | 67108864) | 64) | 4) | 8) | 256) | 2048)
            | 4096) as u32,
        0,
        0,
        1,
        1,
        bars.rebar,
        ((8700 + 160 + bars.ng) as i64) as *mut c_void,
        app.instance,
        null_mut::<c_void>(),
    );
    if h.is_null() {
        return;
    }
    let g: *mut ToolGroup = (&raw mut bars.groups as *mut ToolGroup).offset(bars.ng as isize);
    (*g) = ToolGroup {
        h: h,
        spec: spec,
        first: bars.n,
        ..zeroed()
    };
    SetWindowSubclass(h, toolbar_proc as *mut c_void, 2u64, 0u64);
    setup_bar(h, bars.px, bars.icons);
    let items: *mut Json = get(spec, c"items".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(items) {
            make_button(h, at(items, i));
            i += 1;
        }
    }
    (*g).count = bars.n - (*g).first;
    if (*g).count == 0 {
        DestroyWindow(h);
        return;
    }
    let mut measured: tagSIZE = zeroed::<tagSIZE>();
    SendMessageW(h, (1024 + 83) as u32, 0u64, &raw mut measured as i64);
    let width: i32 = fmax(ui_px(24) as f64, measured.cx as f64) as i32;
    let height: i32 = fmax(ui_px(26) as f64, measured.cy as f64) as i32;
    let mut field: bool = false;
    {
        let mut i: i32 = 0;
        while i < (*g).count {
            if !(*(&raw mut bars.buttons as *mut ToolButton).offset(((*g).first + i) as isize))
                .field
                .is_null()
            {
                field = true;
            }
            i += 1;
        }
    }
    let mut band: tagREBARBANDINFOW = tagREBARBANDINFOW {
        cbSize: (size_of::<tagREBARBANDINFOW>() as u32),
        fMask: ((((((16 | 1) | 32) | 64) | 512) | 256) | 2) as u32,
        fStyle: ((128 | 512) | (if (first as i32) != 0 { 1 } else { 0 })) as u32,
        clrFore: ui_palette.text,
        clrBack: ui_palette.chrome,
        hwndChild: h,
        cxMinChild: (if (field as i32) != 0 {
            (width as f64)
        } else {
            fmin(width as f64, (2 * (bars.px + ui_px(8))) as f64)
        }) as u32,
        cyMinChild: height as u32,
        cx: (width + ui_px(13)) as u32,
        wID: bars.ng as u32,
        cxIdeal: width as u32,
        ..zeroed()
    };
    if SendMessageW(
        bars.rebar,
        (1024 + 10) as u32,
        -1i32 as u64,
        &raw mut band as i64,
    ) == 0
    {
        {
            let mut i: i32 = 0;
            while i < (*g).count {
                if (*(&raw mut bars.buttons as *mut ToolButton).offset(((*g).first + i) as isize))
                    .field
                    == bars.search
                {
                    bars.search = null_mut::<c_void>();
                }
                i += 1;
            }
        }
        bars.n = (*g).first;
        DestroyWindow(h);
        return;
    }
    bars.ng += 1;
    align_fields(g);
    theme_control(h);
}

unsafe fn update_selector(btn: *mut ToolButton) {
    let h: *mut c_void = (*btn).field;
    if h.is_null() || h == bars.search || ((SendMessageW(h, 343u32, 0u64, 0i64) as u32) as i32) != 0
    {
        return;
    }
    let floor0: bool = strcmp((*btn).control, c"floor".as_ptr().cast_mut()) == 0;
    let views0: bool = strcmp((*btn).control, c"viewTab".as_ptr().cast_mut()) == 0;
    let items: *mut Json = get(
        plan(),
        if (floor0 as i32) != 0 {
            c"levels".as_ptr().cast_mut()
        } else {
            c"layerSets".as_ptr().cast_mut()
        },
    );
    let mut n: i32 = if (views0 as i32) != 0 && !app.tab.is_null() {
        (SendMessageW(app.tab, (4864 + 4) as u32, 0u64, 0i64) as i32)
    } else {
        (if (views0 as i32) != 0 {
            0
        } else {
            count(items)
        })
    };
    let mut selected0: i32 = if (views0 as i32) != 0 && !app.tab.is_null() {
        (SendMessageW(app.tab, (4864 + 11) as u32, 0u64, 0i64) as i32)
    } else {
        (if (floor0 as i32) != 0 {
            app.level
        } else {
            (-1i32)
        })
    };
    if n > 1000 {
        n = 1000;
    }
    let mut old: i32 = (SendMessageW(h, 326u32, 0u64, 0i64) as u32) as i32;
    while old > n {
        ((SendMessageW(
            h,
            324u32,
            {
                let place = &raw mut old;
                *place -= 1;
                *place
            } as u64,
            0i64,
        ) as u32) as i32);
    }
    {
        let mut i: i32 = 0;
        'cycle2: while i < n {
            {
                let mut title: [u16; 640] = [0; 640];
                let mut prior: [u16; 640] = [0; 640];
                if views0 {
                    let mut item: tagTCITEMW = tagTCITEMW {
                        mask: 1u32,
                        pszText: &raw mut title as *mut u16,
                        cchTextMax: ((size_of::<[u16; 640]>() / size_of::<u16>()) as i32),
                        ..zeroed()
                    };
                    SendMessageW(app.tab, (4864 + 60) as u32, i as u64, &raw mut item as i64);
                } else {
                    let o: *mut Json = at(items, i);
                    wide(
                        &raw mut title as *mut u16,
                        (((size_of::<[u16; 640]>() / size_of::<u16>()) as i32) - 8),
                        text(o, c"name".as_ptr().cast_mut()),
                    );
                    if !floor0 {
                        if is(plan(), c"activeLayerSet".as_ptr().cast_mut(), id(o)) {
                            selected0 = i;
                        }
                        let len: usize = wcslen(&raw mut title as *mut u16);
                        if (len < 4usize
                            || _wcsicmp(
                                (&raw mut title as *mut u16)
                                    .offset(len as isize)
                                    .offset(-4isize),
                                wide_ptr!("view"),
                            ) != 0)
                        {
                            wcscat(&raw mut title as *mut u16, wide_ptr!(" View"));
                        }
                    }
                }
                if i < old {
                    let length0: i32 = (SendMessageW(h, 329u32, i as u64, 0i64) as u32) as i32;
                    if (length0 >= 0
                        && length0 < ((size_of::<[u16; 640]>() / size_of::<u16>()) as i32))
                    {
                        ((SendMessageW(h, 328u32, i as u64, (&raw mut prior as *mut u16) as i64)
                            as u32) as i32);
                    }
                    if wcscmp(&raw mut title as *mut u16, &raw mut prior as *mut u16) == 0 {
                        {
                            i += 1;
                            continue 'cycle2;
                        }
                    }
                    ((SendMessageW(h, 324u32, i as u64, 0i64) as u32) as i32);
                }
                ((SendMessageW(h, 330u32, i as u64, (&raw mut title as *mut u16) as i64) as u32)
                    as i32);
            }
            i += 1;
        }
    }
    if selected0 != ((SendMessageW(h, 327u32, 0u64, 0i64) as u32) as i32) {
        ((SendMessageW(h, 334u32, selected0 as u64, 0i64) as u32) as i32);
    }
    EnableWindow(h, (n > 0) as i32);
}

unsafe fn clear_bands() {
    if !bars.rebar.is_null() {
        let mut count0: i32 = SendMessageW(bars.rebar, (1024 + 12) as u32, 0u64, 0i64) as i32;
        while count0 > 0 {
            SendMessageW(
                bars.rebar,
                (1024 + 2) as u32,
                {
                    let place = &raw mut count0;
                    *place -= 1;
                    *place
                } as u64,
                0i64,
            );
        }
        {
            let mut i: i32 = 0;
            while i < bars.ng {
                DestroyWindow((*(&raw mut bars.groups as *mut ToolGroup).offset(i as isize)).h);
                i += 1;
            }
        }
    }
    if !editing.bar.is_null() {
        SendMessageW(editing.bar, (1024 + 48) as u32, 0u64, 0i64);
    }
    if !bars.icons.is_null() {
        ImageList_Destroy(bars.icons);
    }
    bars.icons = null_mut::<c_void>();
    bars.ng = {
        let value = {
            let value = {
                let value = 0;
                bars.holding = value;
                value
            };
            bars.nr = value;
            value
        };
        bars.n = value;
        value
    };
    bars.search = null_mut::<c_void>();
    (*(&raw mut bars.query as *mut u16).offset(0isize)) = 0u16;
}

unsafe fn build_bands() {
    clear_bands();
    bars.px = fmin(96.0f64, ui_px(pixel_size()) as f64) as i32;
    bars.dark = ui_palette.dark;
    bars.dropdown = is(
        app.prefs,
        c"toolbarMode".as_ptr().cast_mut(),
        c"dropdown".as_ptr().cast_mut(),
    );
    bars.icons = make_icons(bars.px, bars.dark);
    SendMessageW(
        bars.rebar,
        (1024 + 19) as u32,
        0u64,
        ui_palette.chrome as i64,
    );
    SendMessageW(bars.rebar, (1024 + 21) as u32, 0u64, ui_palette.text as i64);
    let base: *mut Json = toolbar_base(config_id(), view_id());
    let order: *mut Json = toolbar_order(config_id(), view_id(), app.prefs);
    let hidden: *mut Json = get(app.prefs, c"toolbarsHidden".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(order) {
            {
                let row: *mut Json = at(order, i);
                let n: i32 = bars.ng;
                {
                    let mut j: i32 = 0;
                    while j < count(row) {
                        {
                            let key: *mut i8 = str(at(row, j));
                            if !includes_name(hidden, key) {
                                add_section(section_of(base, key), bars.ng == n && bars.ng > 0);
                            }
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    drop(order);
    bars.stamp = toolbar_stamp();
    theme_apply(bars.parent);
}

#[no_mangle]
pub unsafe extern "C" fn tools_init() {
    tools_dispose();
    bars.parent = CreateWindowExW(
        65536u32,
        wide_ptr!("STATIC"),
        wide_ptr!(""),
        ((1073741824 | 67108864) | 33554432) as u32,
        0,
        0,
        1,
        1,
        app.main,
        null_mut::<c_void>(),
        app.instance,
        null_mut::<c_void>(),
    );
    if bars.parent.is_null() {
        return;
    }
    SetWindowSubclass(bars.parent, toolbar_proc as *mut c_void, 1u64, 0u64);
    bars.rebar = CreateWindowExW(
        0u32,
        wide_ptr!("ReBarWindow32"),
        wide_ptr!(""),
        ((((((((1073741824 | 268435456) | 67108864) | 33554432) | 512) | 1024) | 8) | 4) | 64)
            as u32,
        0,
        0,
        1,
        1,
        bars.parent,
        null_mut::<c_void>(),
        app.instance,
        null_mut::<c_void>(),
    );
    if bars.rebar.is_null() {
        return;
    }
    SetWindowSubclass(bars.rebar, toolbar_proc as *mut c_void, 1u64, 0u64);
    init_edit_bar();
}

#[no_mangle]
pub unsafe extern "C" fn tools_dispose() {
    bars.busy = true;
    edit_toolbar_reset();
    clear_bands();
    forget_icons(0);
    if !bars.parent.is_null() {
        DestroyWindow(bars.parent);
    }
    memset(&raw mut bars as *mut c_void, 0, size_of::<Toolbars>());
}

#[no_mangle]
pub unsafe extern "C" fn tools_refresh() {
    if bars.rebar.is_null() || (bars.busy as i32) != 0 {
        return;
    }
    if toolbar_stamp() != bars.stamp {
        PostMessageW(app.main, (32768 + 80) as u32, 0u64, 0i64);
        return;
    }
    bars.busy = true;
    {
        let mut i: i32 = 0;
        while i < bars.n {
            {
                let btn: *mut ToolButton =
                    (&raw mut bars.buttons as *mut ToolButton).offset(i as isize);
                if !(*btn).field.is_null() {
                    update_selector(btn);
                } else {
                    update_button(btn);
                }
            }
            i += 1;
        }
    }
    edit_refresh(bars.icons, bars.px);
    bars.busy = false;
}

#[no_mangle]
pub unsafe extern "C" fn tools_arrange(mut width: i32) -> i32 {
    if bars.rebar.is_null() || (bars.busy as i32) != 0 {
        return bars.height;
    }
    bars.busy = true;
    bars.width = {
        let value = fmax(1.0f64, width as f64) as i32;
        width = value;
        value
    };
    MoveWindow(
        bars.parent,
        0,
        0,
        width,
        fmax(1.0f64, bars.height as f64) as i32,
        0,
    );
    MoveWindow(
        bars.rebar,
        0,
        0,
        width,
        fmax(1.0f64, bars.height as f64) as i32,
        0,
    );
    if bars.stamp != toolbar_stamp() {
        build_bands();
    }
    let h: i32 = SendMessageW(bars.rebar, (1024 + 27) as u32, 0u64, 0i64) as i32;
    bars.height = if bars.ng != 0
        && (option(app.prefs, c"showToolbars".as_ptr().cast_mut(), true) as i32) != 0
    {
        ((fmax(ui_px(26) as f64, h as f64) as i32) + ui_px(2))
    } else {
        0
    };
    MoveWindow(bars.parent, 0, 0, width, bars.height, 1);
    MoveWindow(bars.rebar, 0, 0, width, bars.height, 1);
    ShowWindow(bars.parent, if bars.height != 0 { 8 } else { 0 });
    {
        let mut i: i32 = 0;
        while i < bars.ng {
            align_fields((&raw mut bars.groups as *mut ToolGroup).offset(i as isize));
            i += 1;
        }
    }
    bars.busy = false;
    tools_refresh();
    return bars.height;
}
