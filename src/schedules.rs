use crate::*;
const MAX_COLUMNS: i32 = 72;
const MAX_SCHEDULE_ROWS: i32 = 8192;
const MAX_CELLS: i32 = 131072;
unsafe fn contains(list: *mut Json, s: *mut i8) -> bool {
    {
        let mut i: i32 = 0;
        while i < count(list) {
            if strcmp(str(at(list, i)), s) == 0 {
                return true;
            }
            i += 1;
        }
    }
    return false;
}

unsafe fn mark_key(key: *mut i8) -> bool {
    static mut names: [*mut i8; 8] = unsafe {
        [
            c"no".as_ptr().cast_mut(),
            c"num".as_ptr().cast_mut(),
            c"number".as_ptr().cast_mut(),
            c"mark".as_ptr().cast_mut(),
            c"#".as_ptr().cast_mut(),
            c"tag".as_ptr().cast_mut(),
            c"id".as_ptr().cast_mut(),
            c"ref".as_ptr().cast_mut(),
        ]
    };
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 8]>() / size_of::<*mut i8>()) as i32)) {
            if _stricmp(key, *(&raw mut names as *mut *mut i8).offset(i as isize)) == 0 {
                return true;
            }
            i += 1;
        }
    }
    return false;
}

unsafe fn quantity_key(key: *mut i8) -> bool {
    return _stricmp(key, c"qty".as_ptr().cast_mut()) == 0
        || _stricmp(key, c"quantity".as_ptr().cast_mut()) == 0
        || _stricmp(key, c"count".as_ptr().cast_mut()) == 0;
}

unsafe fn column_for(columns: *mut Json, key: *mut i8) -> *mut Json {
    {
        let mut i: i32 = 0;
        while i < count(columns) {
            if is(at(columns, i), c"key".as_ptr().cast_mut(), key) {
                return at(columns, i);
            }
            i += 1;
        }
    }
    return null_mut::<Json>();
}

unsafe fn available_columns(
    p: *mut Json,
    def: *mut Json,
    rows: *mut Json,
    extra: bool,
) -> *mut Json {
    let cols: *mut Json = node(ARRAY);
    let base: *mut Json = get(def, c"columns".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(base) {
            {
                let c: *mut Json = at(base, i);
                if (is(
                    def,
                    c"id".as_ptr().cast_mut(),
                    c"electrical-schedule".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                    && (is(c, c"key".as_ptr().cast_mut(), c"total".as_ptr().cast_mut()) as i32) != 0
                {
                    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
                    {
                        let mut j: i32 = 0;
                        'cycle2: while j < count(levels) {
                            {
                                let l: *mut Json = at(levels, j);
                                let mut path: [i8; 320] = [0; 320];
                                snprintf(
                                    &raw mut path as *mut i8,
                                    size_of::<[i8; 320]>(),
                                    c"level:%s".as_ptr().cast_mut(),
                                    id(l),
                                );
                                let mut used: bool = false;
                                {
                                    let mut k: i32 = 0;
                                    'cycle3: while k < count(rows) {
                                        if num(at(rows, k), &raw mut path as *mut i8) > 0.0f64 {
                                            used = true;
                                            break 'cycle3;
                                        }
                                        k += 1;
                                    }
                                }
                                if !used || count(cols) >= MAX_COLUMNS - 2 {
                                    {
                                        j += 1;
                                        continue 'cycle2;
                                    }
                                }
                                let col: *mut Json = push(cols, node(OBJECT));
                                setstr(col, c"key".as_ptr().cast_mut(), &raw mut path as *mut i8);
                                setstr(
                                    col,
                                    c"label".as_ptr().cast_mut(),
                                    text(l, c"name".as_ptr().cast_mut()),
                                );
                                setstr(
                                    col,
                                    c"align".as_ptr().cast_mut(),
                                    c"right".as_ptr().cast_mut(),
                                );
                            }
                            j += 1;
                        }
                    }
                }
                if count(cols) < MAX_COLUMNS - 1 {
                    push(cols, copy(c));
                }
            }
            i += 1;
        }
    }
    if extra {
        let extras: *mut Json = get(def, c"extraColumns".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            while i < count(extras) {
                {
                    let col: *mut Json = at(extras, i);
                    if count(cols) < MAX_COLUMNS - 1
                        && column_for(cols, text(col, c"key".as_ptr().cast_mut())).is_null()
                    {
                        push(cols, copy(col));
                    }
                }
                i += 1;
            }
        }
    }
    return cols;
}

unsafe fn set_heading(o: *mut Json, key: *mut i8, mut value: *mut i8, fallback: *mut i8) {
    while isspace((*value as u8) as i32) != 0 {
        value = value.add(1);
    }
    let label: *mut Json = string_value(value);
    let mut n: usize = strlen(value);
    while n != 0 && isspace((*value.offset((n - 1usize) as isize) as u8) as i32) != 0 {
        (*(*label).value.offset({
            let place = &raw mut n;
            *place -= 1;
            *place
        } as isize)) = 0 as i8;
    }
    if n != 0 {
        put(o, key, label);
    } else {
        drop(label);
        if !fallback.is_null() {
            setstr(o, key, fallback);
        }
    }
}

unsafe fn chosen_columns(
    p: *mut Json,
    def: *mut Json,
    rows: *mut Json,
    all: *mut Json,
    spec: *mut Json,
    sum: bool,
) -> *mut Json {
    let mut cols: *mut Json = node(ARRAY);
    let keys: *mut Json = get(spec, c"columns".as_ptr().cast_mut());
    let totals: *mut Json = get(spec, c"totals".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(keys) {
            {
                let key: *mut i8 = str(at(keys, i));
                let c: *mut Json = column_for(all, key);
                if !c.is_null() && column_for(cols, key).is_null() {
                    push(cols, copy(c));
                }
            }
            i += 1;
        }
    }
    if count(cols) == 0 {
        drop(cols);
        cols = available_columns(p, def, rows, false);
    }
    let mut qty: bool = false;
    {
        let mut i: i32 = 0;
        while i < count(cols) {
            {
                let c: *mut Json = at(cols, i);
                let key: *mut i8 = text(c, c"key".as_ptr().cast_mut());
                let label: *mut i8 = text(get(spec, c"labels".as_ptr().cast_mut()), key);
                if (*label) != 0 {
                    set_heading(c, c"label".as_ptr().cast_mut(), label, null_mut::<i8>());
                }
                if !totals.is_null() && (*totals).kind == ARRAY {
                    setbool(c, c"total".as_ptr().cast_mut(), contains(totals, key));
                }
                if (*text(c, c"align".as_ptr().cast_mut())) == 0 {
                    setstr(
                        c,
                        c"align".as_ptr().cast_mut(),
                        if !get(c, c"format".as_ptr().cast_mut()).is_null()
                            && !is(
                                c,
                                c"format".as_ptr().cast_mut(),
                                c"length".as_ptr().cast_mut(),
                            )
                        {
                            c"right".as_ptr().cast_mut()
                        } else {
                            c"left".as_ptr().cast_mut()
                        },
                    );
                }
                if quantity_key(key) {
                    qty = true;
                    if (sum as i32) != 0 && get(c, c"format".as_ptr().cast_mut()).is_null() {
                        setstr(
                            c,
                            c"format".as_ptr().cast_mut(),
                            c"count".as_ptr().cast_mut(),
                        );
                    }
                }
            }
            i += 1;
        }
    }
    if (sum as i32) != 0 && !qty {
        let c: *mut Json = push(cols, node(OBJECT));
        setstr(c, c"key".as_ptr().cast_mut(), c"qty".as_ptr().cast_mut());
        setstr(c, c"label".as_ptr().cast_mut(), c"Qty".as_ptr().cast_mut());
        setstr(
            c,
            c"align".as_ptr().cast_mut(),
            c"right".as_ptr().cast_mut(),
        );
        setstr(
            c,
            c"format".as_ptr().cast_mut(),
            c"count".as_ptr().cast_mut(),
        );
        setbool(c, c"total".as_ptr().cast_mut(), true);
        let n: i32 = count(cols) - 1;
        let mut k: i32 = 0;
        while (k < n && (mark_key(text(at(cols, k), c"key".as_ptr().cast_mut())) as i32) != 0) {
            k += 1;
        }
        memmove(
            (*cols).child.offset(k as isize).offset(1isize) as *mut c_void,
            (*cols).child.offset(k as isize) as *mut c_void,
            (((n - k) as usize) * size_of::<*mut Json>()),
        );
        (*(*cols).child.offset(k as isize)) = c;
    }
    return cols;
}

/* Compare complete UTF-8 fields. Windows' natural sort keeps D2 before D10
and treats accents as equivalent for sorting, but not for room filters. */

unsafe fn compare_names(a: *mut i8, na: usize, b: *mut i8, nb: usize, sort: bool) -> i32 {
    if na == 0 || nb == 0 {
        return ((nb != 0usize) as i32) - ((na != 0usize) as i32);
    }
    if na <= 65536usize && nb <= 65536usize {
        let mut local: [u16; 512] = [0; 512];
        let w: *mut u16 =
            ((if (na + nb <= (((size_of::<[u16; 512]>() / size_of::<u16>()) as i32) as usize)) {
                ((&raw mut local as *mut u16) as *mut c_void)
            } else {
                resize(null_mut::<c_void>(), (na + nb) * size_of::<u16>())
            }) as *mut u16);
        let x: i32 = MultiByteToWideChar(65001u32, 8u32, a, na as i32, w, na as i32);
        let y: i32 = MultiByteToWideChar(
            65001u32,
            8u32,
            b,
            nb as i32,
            w.offset(na as isize),
            nb as i32,
        );
        let mut order: i32 = 0;
        if x != 0 && y != 0 {
            order = (if (sort as i32) != 0 {
                CompareStringEx(
                    null_mut::<u16>(),
                    ((1 | 2) | 8) as u32,
                    w,
                    x,
                    w.offset(na as isize),
                    y,
                    null_mut::<_nlsversioninfo>(),
                    null_mut::<c_void>(),
                    0i64,
                )
            } else {
                CompareStringOrdinal(w, x, w.offset(na as isize), y, 1)
            });
        }
        if w != (&raw mut local as *mut u16) {
            free(w as *mut c_void);
        }
        if order != 0 {
            return order - 2;
        }
    }
    let diff: i32 = memcmp(
        a as *mut c_void,
        b as *mut c_void,
        if na < nb { na } else { nb },
    );
    return (if diff != 0 {
        diff
    } else {
        (((na > nb) as i32) - ((na < nb) as i32))
    });
}

unsafe fn part_end(s: *mut i8, next: *mut *mut i8) -> *mut i8 {
    let mut e: *mut i8 = s.offset(strcspn(s, c",/".as_ptr().cast_mut()) as isize);
    (*next) = if (*e as i32) != 0 {
        e.offset(1isize)
    } else {
        e
    };
    while e > s && isspace((*e.offset(-1i32 as isize) as u8) as i32) != 0 {
        e = e.sub(1);
    }
    return e;
}

unsafe fn match_name(mut s: *mut i8, mut name: *mut i8) -> bool {
    while (*s as i32) != 0 && (*name as i32) != 0 {
        while isspace((*s as u8) as i32) != 0 {
            s = s.add(1);
        }
        while isspace((*name as u8) as i32) != 0 {
            name = name.add(1);
        }
        let mut a: *mut i8 = null_mut::<i8>();
        let mut b: *mut i8 = null_mut::<i8>();
        let end: *mut i8 = part_end(s, &raw mut a);
        let last: *mut i8 = part_end(name, &raw mut b);
        if s == end
            || compare_names(
                s,
                end.offset_from(s) as usize,
                name,
                last.offset_from(name) as usize,
                false,
            ) != 0
        {
            return false;
        }
        if (*b) == 0 {
            return true;
        }
        s = a;
        name = b;
    }
    return false;
}

unsafe fn match_names(mut s: *mut i8, wanted: *mut Json) -> bool {
    if wanted.is_null() || (*wanted).kind != ARRAY {
        return true;
    }
    while (*s) != 0 {
        {
            let mut i: i32 = 0;
            while i < count(wanted) {
                if match_name(s, str(at(wanted, i))) {
                    return true;
                }
                i += 1;
            }
        }
        {
            let place = &raw mut s;
            *place = (*place).offset(strcspn(s, c",/".as_ptr().cast_mut()) as isize);
            *place
        };
        if (*s) != 0 {
            s = s.add(1);
        }
    }
    return false;
}

unsafe fn cell_text(field: *mut Json, col: *mut Json, p: *mut Json, buf: *mut i8) -> *mut i8 {
    if field.is_null() || (*field).kind != NUMBER {
        return str(field);
    }
    let n: f64 = (*field).number;
    if !(fpclassify(2, 1, -1i32, -2i32, 0, n as f64) <= 0) {
        return c"".as_ptr().cast_mut();
    }
    if is(
        col,
        c"format".as_ptr().cast_mut(),
        c"length".as_ptr().cast_mut(),
    ) {
        plan_length(buf, n, p);
    } else if is(
        col,
        c"format".as_ptr().cast_mut(),
        c"area".as_ptr().cast_mut(),
    ) {
        format_area(buf, n, units(p));
    } else {
        snprintf(
            buf,
            64usize,
            c"%.14g".as_ptr().cast_mut(),
            (if (is(
                col,
                c"format".as_ptr().cast_mut(),
                c"count".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                round(n)
            } else {
                (if fabs(n) < 10000000000000.0f64 {
                    (round(n * 100.0f64) / 100.0f64)
                } else {
                    n
                })
            }),
        );
    }
    return buf;
}

unsafe fn natural_order(a: *mut i8, b: *mut i8) -> i32 {
    return compare_names(a, strlen(a), b, strlen(b), true);
}

#[repr(C)]
#[derive(Copy, Clone)]
struct TableRow {
    pub row: *mut Json,
    pub sort: *mut Json,
    pub index: i32,
    pub desc: bool,
}
unsafe extern "C" fn order_rows(x: *mut c_void, y: *mut c_void) -> i32 {
    let a: *mut TableRow = x as *mut TableRow;
    let b: *mut TableRow = y as *mut TableRow;
    let mut diff: i32 = 0;
    if !(*a).sort.is_null()
        && !(*b).sort.is_null()
        && (*(*a).sort).kind == NUMBER
        && (*(*b).sort).kind == NUMBER
    {
        let d: f64 = (*(*a).sort).number - (*(*b).sort).number;
        diff = (((d > 0.0f64) as i32) - ((d < 0.0f64) as i32));
    } else {
        let mut a0: [i8; 64] = [0; 64];
        let mut b0: [i8; 64] = [0; 64];
        diff = natural_order(
            cell_text(
                (*a).sort,
                null_mut::<Json>(),
                null_mut::<Json>(),
                &raw mut a0 as *mut i8,
            ),
            cell_text(
                (*b).sort,
                null_mut::<Json>(),
                null_mut::<Json>(),
                &raw mut b0 as *mut i8,
            ),
        );
    }
    return if diff != 0 {
        (if ((*a).desc as i32) != 0 {
            (-diff)
        } else {
            diff
        })
    } else {
        ((*a).index - (*b).index)
    };
}

unsafe fn grouped_column(c: *mut Json) -> bool {
    let key: *mut i8 = text(c, c"key".as_ptr().cast_mut());
    return !flag(c, c"total".as_ptr().cast_mut()) && !quantity_key(key) && !mark_key(key);
}

unsafe fn same_group(cols: *mut Json, a: *mut Json, b: *mut Json) -> bool {
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(cols) {
            {
                let c: *mut Json = at(cols, i);
                if !grouped_column(c) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let key: *mut i8 = text(c, c"key".as_ptr().cast_mut());
                let x: *mut Json = get(a, key);
                let y: *mut Json = get(b, key);
                if (!x.is_null() && (*x).kind == NUMBER) || (!y.is_null() && (*y).kind == NUMBER) {
                    if x.is_null()
                        || y.is_null()
                        || (*x).kind != (*y).kind
                        || (*x).number != (*y).number
                    {
                        return false;
                    }
                } else if !(strcmp(str(x), str(y)) == 0) {
                    return false;
                }
            }
            i += 1;
        }
    }
    return true;
}

unsafe fn group_rows(
    order: *mut TableRow,
    n: i32,
    cols: *mut Json,
    limited: *mut bool,
) -> *mut Json {
    let mut cap: u32 = 8u32;
    while (cap < (n as u32) * 2u32) {
        cap *= 2u32;
    }
    let slots: *mut *mut Json = (calloc(cap as usize, size_of::<*mut Json>()) as *mut *mut Json);
    let groups: *mut Json = node(ARRAY);
    if slots.is_null() {
        (*limited) = true;
        return groups;
    }
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let r: *mut Json = (*order.offset(i as isize)).row;
                let mut h: u64 = 0u64;
                {
                    let mut j: i32 = 0;
                    'cycle3: while j < count(cols) {
                        {
                            let c: *mut Json = at(cols, j);
                            if !grouped_column(c) {
                                {
                                    j += 1;
                                    continue 'cycle3;
                                }
                            }
                            let f: *mut Json = get(r, text(c, c"key".as_ptr().cast_mut()));
                            h = json_stamp(
                                h,
                                (if !f.is_null() && ((*f).kind == NUMBER || (*str(f) as i32) != 0) {
                                    f
                                } else {
                                    null_mut::<Json>()
                                }),
                            );
                        }
                        j += 1;
                    }
                }
                let mut pos: u32 = (h as u32) & (cap - 1u32);
                while !(*slots.offset(pos as isize)).is_null()
                    && !same_group(cols, *slots.offset(pos as isize), r)
                {
                    pos = (pos + 1u32) & (cap - 1u32);
                }
                let mut g: *mut Json = *slots.offset(pos as isize);
                let first: bool = g.is_null();
                if g.is_null() {
                    (*slots.offset(pos as isize)) = {
                        let value = push(groups, node(OBJECT));
                        g = value;
                        value
                    };
                }
                {
                    let mut j: i32 = 0;
                    'cycle5: while j < count(cols) {
                        {
                            let c: *mut Json = at(cols, j);
                            let key: *mut i8 = text(c, c"key".as_ptr().cast_mut());
                            let a: *mut Json = get(g, key);
                            let b: *mut Json = get(r, key);
                            if quantity_key(key) {
                                setnum(g, key, num(g, key) + number(r, key, 1.0f64));
                            } else if mark_key(key) {
                                let mut buf: [i8; 64] = [0; 64];
                                let s: *mut i8 = cell_text(
                                    b,
                                    null_mut::<Json>(),
                                    null_mut::<Json>(),
                                    &raw mut buf as *mut i8,
                                );
                                let old: *mut i8 = str(a);
                                let need: usize = strlen(s) + strlen(old) + 3usize;
                                if need > 65536usize {
                                    (*limited) = true;
                                    {
                                        j += 1;
                                        continue 'cycle5;
                                    }
                                }
                                if (*s) == 0 {
                                    {
                                        j += 1;
                                        continue 'cycle5;
                                    }
                                }
                                if (*old) == 0 {
                                    setstr(g, key, s);
                                } else {
                                    let out: *mut i8 =
                                        (resize(null_mut::<c_void>(), need) as *mut i8);
                                    snprintf(out, need, c"%s, %s".as_ptr().cast_mut(), old, s);
                                    setstr(g, key, out);
                                    free(out as *mut c_void);
                                }
                            } else if (first as i32) != 0 && !b.is_null() {
                                put(g, key, copy(b));
                            } else if (flag(c, c"total".as_ptr().cast_mut()) as i32) != 0
                                && !a.is_null()
                                && (*a).kind == NUMBER
                                && !b.is_null()
                                && (*b).kind == NUMBER
                            {
                                setnum(g, key, (*a).number + (*b).number);
                            }
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    free(slots as *mut c_void);
    return groups;
}

#[no_mangle]
pub unsafe extern "C" fn schedule_build(
    p: *mut Json,
    def: *mut Json,
    rows: *mut Json,
    spec: *mut Json,
    sum: bool,
) -> *mut Json {
    let t: *mut Json = node(OBJECT);
    let all: *mut Json = available_columns(p, def, rows, true);
    let cols: *mut Json = put(
        t,
        c"columns".as_ptr().cast_mut(),
        chosen_columns(p, def, rows, all, spec, sum),
    );
    let out: *mut Json = put(t, c"rows".as_ptr().cast_mut(), node(ARRAY));
    let floor: *mut i8 = if !column_for(all, c"floor".as_ptr().cast_mut()).is_null() {
        c"floor".as_ptr().cast_mut()
    } else {
        (if !column_for(all, c"level".as_ptr().cast_mut()).is_null() {
            c"level".as_ptr().cast_mut()
        } else {
            null_mut::<i8>()
        })
    };
    let room: *mut i8 = if !column_for(all, c"room".as_ptr().cast_mut()).is_null() {
        c"room".as_ptr().cast_mut()
    } else {
        (if !column_for(all, c"location".as_ptr().cast_mut()).is_null() {
            c"location".as_ptr().cast_mut()
        } else {
            null_mut::<i8>()
        })
    };
    let sort: *mut i8 = text(spec, c"sortBy".as_ptr().cast_mut());
    set_heading(
        t,
        c"title".as_ptr().cast_mut(),
        text(spec, c"title".as_ptr().cast_mut()),
        text(def, c"title".as_ptr().cast_mut()),
    );
    setbool(
        t,
        c"headings".as_ptr().cast_mut(),
        option(spec, c"headings".as_ptr().cast_mut(), true),
    );
    let order: *mut TableRow = (resize(
        null_mut::<c_void>(),
        ((((if count(rows) < MAX_SCHEDULE_ROWS {
            count(rows)
        } else {
            MAX_SCHEDULE_ROWS
        }) as usize)
            + 1usize)
            * size_of::<TableRow>()),
    ) as *mut TableRow);
    let mut limited: bool = false;
    let mut n: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(rows) {
            {
                let r: *mut Json = at(rows, i);
                if !floor.is_null()
                    && !match_names(text(r, floor), get(spec, c"floors".as_ptr().cast_mut()))
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if !room.is_null()
                    && !match_names(text(r, room), get(spec, c"rooms".as_ptr().cast_mut()))
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if n == MAX_SCHEDULE_ROWS {
                    limited = true;
                    break 'cycle1;
                }
                (*order.offset({
                    let place = &raw mut n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = TableRow {
                    row: r,
                    sort: get(r, sort),
                    index: i,
                    desc: flag(spec, c"sortDesc".as_ptr().cast_mut()),
                };
            }
            i += 1;
        }
    }
    if (*sort) != 0 {
        qsort(
            order as *mut c_void,
            n as usize,
            size_of::<TableRow>(),
            order_rows as *mut c_void,
        );
    }
    let groups: *mut Json = (if (sum as i32) != 0 {
        group_rows(order, n, cols, &raw mut limited)
    } else {
        null_mut::<Json>()
    });
    if !groups.is_null() {
        n = count(groups);
    }
    let mut total: bool = false;
    let renumber: bool = !get(spec, c"prefix".as_ptr().cast_mut()).is_null()
        || !get(spec, c"start".as_ptr().cast_mut()).is_null();
    let mut totals: [f64; 72] = [0.0; 72];
    let mut mark: i32 = -1i32;
    {
        let mut i: i32 = 0;
        while i < count(cols) {
            {
                if (mark < 0
                    && (mark_key(text(at(cols, i), c"key".as_ptr().cast_mut())) as i32) != 0)
                {
                    mark = i;
                }
                {
                    let place = &raw mut total;
                    *place = ((*place as i32)
                        | (flag(at(cols, i), c"total".as_ptr().cast_mut()) as i32))
                        != 0;
                    *place
                };
            }
            i += 1;
        }
    }
    let mut bytes: usize = 0usize;
    {
        let mut i: i32 = 0;
        'cycle3: while i < n {
            {
                if (i + 1) * count(cols) > MAX_CELLS || bytes >= ((8 * 1024 * 1024) as usize) {
                    limited = true;
                    break 'cycle3;
                }
                let r: *mut Json = if !groups.is_null() {
                    at(groups, i)
                } else {
                    (*order.offset(i as isize)).row
                };
                let line: *mut Json = push(out, node(ARRAY));
                {
                    let mut j: i32 = 0;
                    while j < count(cols) {
                        {
                            let c: *mut Json = at(cols, j);
                            let field: *mut Json = get(r, text(c, c"key".as_ptr().cast_mut()));
                            if !field.is_null() && (*field).kind == NUMBER {
                                *(&raw mut totals as *mut f64).offset(j as isize) +=
                                    (*field).number;
                            }
                            let mut buf: [i8; 64] = [0; 64];
                            let mut number0: [i8; 256] = [0; 256];
                            let mut s: *mut i8 = cell_text(field, c, p, &raw mut buf as *mut i8);
                            if j == mark && (renumber as i32) != 0 {
                                let value0: i32 = (clamp(
                                    round(number(spec, c"start".as_ptr().cast_mut(), 1.0f64)),
                                    -100000000.0f64,
                                    100000000.0f64,
                                ) as i32)
                                    + i;
                                format_utf8!(
                                    ((&raw mut number0) as *mut i8),
                                    size_of::<[i8; 256]>(),
                                    c"%.224s%s%d".as_ptr().cast_mut(),
                                    text(spec, c"prefix".as_ptr().cast_mut()),
                                    (if (((flag(spec, c"leadingZero".as_ptr().cast_mut()) as i32)
                                        != 0)
                                        && (value0 < 10))
                                    {
                                        c"0".as_ptr().cast_mut()
                                    } else {
                                        c"".as_ptr().cast_mut()
                                    }),
                                    value0
                                );
                                s = &raw mut number0 as *mut i8;
                            }
                            if strlen(s) > 65536usize {
                                limited = true;
                                s = c"(text too long)".as_ptr().cast_mut();
                            }
                            bytes += strlen(s);
                            push(line, string_value(s));
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    if total {
        let line: *mut Json = put(t, c"totals".as_ptr().cast_mut(), node(ARRAY));
        {
            let mut i: i32 = 0;
            while i < count(cols) {
                {
                    let mut buf: [i8; 64] = [0; 64];
                    let c: *mut Json = at(cols, i);
                    let mut f: Json = Json {
                        number: *(&raw mut totals as *mut f64).offset(i as isize),
                        kind: NUMBER,
                        ..zeroed()
                    };
                    push(
                        line,
                        string_value(if (flag(c, c"total".as_ptr().cast_mut()) as i32) != 0 {
                            cell_text(&raw mut f, c, p, &raw mut buf as *mut i8)
                        } else {
                            (if i != 0 {
                                c"".as_ptr().cast_mut()
                            } else {
                                c"TOTAL".as_ptr().cast_mut()
                            })
                        }),
                    );
                }
                i += 1;
            }
        }
    }
    let minimum: i32 = clamp(
        round(num(spec, c"minRows".as_ptr().cast_mut())),
        0.0f64,
        200.0f64,
    ) as i32;
    while count(out) < minimum {
        let r: *mut Json = push(out, node(ARRAY));
        {
            let mut i: i32 = 0;
            while i < count(cols) {
                push(r, string_value(c"".as_ptr().cast_mut()));
                i += 1;
            }
        }
    }
    if limited {
        setbool(t, c"limited".as_ptr().cast_mut(), true);
    }
    free(order as *mut c_void);
    drop(groups);
    drop(all);
    return t;
}

#[no_mangle]
pub unsafe extern "C" fn schedule_table(
    p: *mut Json,
    key: *mut i8,
    mut spec: *mut Json,
    sum: bool,
) -> *mut Json {
    let mut limited: bool = false;
    let def: *mut Json = schedule_definition(key);
    let rows: *mut Json = schedule_data(p, key, &raw mut limited);
    if spec.is_null() {
        spec = get(get(p, c"scheduleSpecs".as_ptr().cast_mut()), key);
    }
    let t: *mut Json = schedule_build(p, def, rows, spec, sum);
    if (limited as i32) != 0 || def.is_null() {
        setbool(t, c"limited".as_ptr().cast_mut(), true);
    }
    drop(rows);
    return t;
}

#[no_mangle]
pub unsafe extern "C" fn report_table(
    title: *mut i8,
    headers: *mut *mut i8,
    n: i32,
    numeric: i32,
) -> *mut Json {
    let t: *mut Json = node(OBJECT);
    let columns: *mut Json = ensure(t, c"columns".as_ptr().cast_mut(), ARRAY);
    setstr(t, c"title".as_ptr().cast_mut(), title);
    ensure(t, c"rows".as_ptr().cast_mut(), ARRAY);
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let c: *mut Json = list_row(columns, *headers.offset(i as isize), null_mut::<i8>());
                if i >= numeric {
                    setstr(
                        c,
                        c"align".as_ptr().cast_mut(),
                        c"right".as_ptr().cast_mut(),
                    );
                }
            }
            i += 1;
        }
    }
    return t;
}

// Build tab-separated rows for native reports. Keep pasted cells on one
// line and treat spreadsheet formula prefixes as literal text.

unsafe fn append_report_cell(out: *mut ReportText, mut s: *mut i8, last: bool) {
    if (*out).failed {
        return;
    }
    let max: usize = (16u32 * 1024u32 * 1024u32) as usize;
    let len: usize = strlen(s);
    if len > max || (*out).size + len + 4usize > max {
        free((*out).data as *mut c_void);
        (*out) = ReportText {
            failed: true,
            ..zeroed()
        };
        return;
    }
    if (*out).size + len + 4usize > (*out).capacity {
        (*out).capacity = ((*out).size + len + 4usize) * 2usize;
        if (*out).capacity > max {
            (*out).capacity = max;
        }
        (*out).data = resize((*out).data as *mut c_void, (*out).capacity) as *mut i8;
    }
    let a: *mut i8 = s.offset(strspn(s, c" \t\r\n".as_ptr().cast_mut()) as isize);
    let mut p: *mut i8 = (*out).data.offset((*out).size as isize);
    if (*a as i32) != 0 && !strchr(c"=+-@".as_ptr().cast_mut(), *a as i32).is_null() {
        (*{
            let place = &raw mut p;
            let old = *place;
            *place = (*place).add(1);
            old
        }) = 39 as i8;
    }
    while (*s) != 0 {
        (*{
            let place = &raw mut p;
            let old = *place;
            *place = (*place).add(1);
            old
        }) = (if !strchr(c"\t\r\n".as_ptr().cast_mut(), *s as i32).is_null() {
            32
        } else {
            (*s as i32)
        }) as i8;
        s = s.add(1);
    }
    if last {
        (*{
            let place = &raw mut p;
            let old = *place;
            *place = (*place).add(1);
            old
        }) = 13 as i8;
        (*{
            let place = &raw mut p;
            let old = *place;
            *place = (*place).add(1);
            old
        }) = 10 as i8;
    } else {
        (*{
            let place = &raw mut p;
            let old = *place;
            *place = (*place).add(1);
            old
        }) = 9 as i8;
    }
    (*p) = 0 as i8;
    (*out).size = p.offset_from((*out).data) as usize;
}

#[no_mangle]
pub unsafe extern "C" fn append_report_row(out: *mut ReportText, cells: *mut *mut i8, n: i32) {
    {
        let mut i: i32 = 0;
        while i < n {
            append_report_cell(out, *cells.offset(i as isize), i == n - 1);
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn report_tsv(t: *mut Json) -> *mut i8 {
    let columns: *mut Json = get(t, c"columns".as_ptr().cast_mut());
    let rows: *mut Json = get(t, c"rows".as_ptr().cast_mut());
    let totals: *mut Json = get(t, c"totals".as_ptr().cast_mut());
    if count(columns) == 0 || (flag(t, c"limited".as_ptr().cast_mut()) as i32) != 0 {
        return null_mut::<i8>();
    }
    let mut out: ReportText = zeroed::<ReportText>();
    {
        let mut i: i32 = -1i32;
        while (i < count(rows) + ((totals != (null_mut::<c_void>() as *mut Json)) as i32)
            && !out.failed)
        {
            {
                let row: *mut Json = if i < 0 {
                    columns
                } else {
                    (if i == count(rows) {
                        totals
                    } else {
                        at(rows, i)
                    })
                };
                {
                    let mut j: i32 = 0;
                    while j < count(columns) {
                        append_report_cell(
                            &raw mut out,
                            if i < 0 {
                                text(at(row, j), c"label".as_ptr().cast_mut())
                            } else {
                                str(at(row, j))
                            },
                            j + 1 == count(columns),
                        );
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    return out.data;
}

#[no_mangle]
pub unsafe extern "C" fn schedule_csv(f: *mut c_void, table: *mut Json) -> bool {
    let cols: *mut Json = get(table, c"columns".as_ptr().cast_mut());
    let rows: *mut Json = get(table, c"rows".as_ptr().cast_mut());
    let totals: *mut Json = get(table, c"totals".as_ptr().cast_mut());
    if f.is_null()
        || (flag(table, c"limited".as_ptr().cast_mut()) as i32) != 0
        || count(cols) == 0
        || count(cols) > MAX_COLUMNS
    {
        return false;
    }
    let mut names: [*mut i8; 72] = [null_mut::<i8>(); 72];
    {
        let mut i: i32 = 0;
        while i < count(cols) {
            (*(&raw mut names as *mut *mut i8).offset(i as isize)) =
                text(at(cols, i), c"label".as_ptr().cast_mut());
            i += 1;
        }
    }
    let mut t: TableWriter = zeroed::<TableWriter>();
    start_table(
        &raw mut t,
        f,
        c"csv".as_ptr().cast_mut(),
        text(table, c"title".as_ptr().cast_mut()),
        count(cols),
        &raw mut names as *mut *mut i8,
        null_mut::<i32>(),
    );
    {
        let mut i: i32 = 0;
        while (i < count(rows) + ((totals != (null_mut::<c_void>() as *mut Json)) as i32)) {
            {
                let r: *mut Json = if i == count(rows) {
                    totals
                } else {
                    at(rows, i)
                };
                {
                    let mut j: i32 = 0;
                    while j < count(cols) {
                        table_text(&raw mut t, str(at(r, j)));
                        j += 1;
                    }
                }
                table_end_row(&raw mut t);
            }
            i += 1;
        }
    }
    return end_table(&raw mut t, null_mut::<i8>());
}

/* Borrowed until the document changes or the next schedule is requested. */

#[no_mangle]
pub unsafe extern "C" fn schedule_content(p: *mut Json, o: *mut Json) -> *mut Json {
    if p != plan() {
        return null_mut::<Json>();
    }
    let key: *mut i8 = text(o, c"scheduleId".as_ptr().cast_mut());
    let mut spec: *mut Json = get(o, c"spec".as_ptr().cast_mut());
    if spec.is_null() {
        spec = get(get(p, c"scheduleSpecs".as_ptr().cast_mut()), key);
    }
    let stamp: u64 = json_stamp(
        json_stamp(0u64, spec),
        get(settings(p), c"unitDisplay".as_ptr().cast_mut()),
    );
    let mut code: [i8; 128] = [0; 128];
    snprintf(
        &raw mut code as *mut i8,
        size_of::<[i8; 128]>(),
        c"%llx/%d/%d/%d".as_ptr().cast_mut(),
        stamp,
        units(p),
        flag(o, c"sumSimilar".as_ptr().cast_mut()) as i32,
        option(
            get(app.prefs, c"doorWindowLibrary".as_ptr().cast_mut()),
            c"sumSimilar".as_ptr().cast_mut(),
            option(
                app.prefs,
                c"doorWindowLibrary.sumSimilar".as_ptr().cast_mut(),
                true,
            ),
        ) as i32,
    );
    if app.doc.schedule_cache.is_null() {
        app.doc.schedule_cache = node(OBJECT);
    }
    let cache: *mut Json = ensure(app.doc.schedule_cache, c"tables".as_ptr().cast_mut(), ARRAY);
    let mut cells: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < count(cache) {
            {
                let t: *mut Json = at(cache, i);
                if (is(t, c"id".as_ptr().cast_mut(), key) as i32) != 0
                    && (is(
                        t,
                        c"signature".as_ptr().cast_mut(),
                        &raw mut code as *mut i8,
                    ) as i32)
                        != 0
                {
                    return t;
                }
                cells += count(get(t, c"rows".as_ptr().cast_mut()))
                    * count(get(t, c"columns".as_ptr().cast_mut()));
            }
            i += 1;
        }
    }
    let t: *mut Json = schedule_table(p, key, spec, flag(o, c"sumSimilar".as_ptr().cast_mut()));
    cells +=
        count(get(t, c"rows".as_ptr().cast_mut())) * count(get(t, c"columns".as_ptr().cast_mut()));
    while count(cache) != 0 && (count(cache) >= 8 || cells > MAX_CELLS) {
        let first: *mut Json = at(cache, 0);
        cells -= count(get(first, c"rows".as_ptr().cast_mut()))
            * count(get(first, c"columns".as_ptr().cast_mut()));
        remove_at(cache, 0);
    }
    setstr(t, c"id".as_ptr().cast_mut(), key);
    setstr(
        t,
        c"signature".as_ptr().cast_mut(),
        &raw mut code as *mut i8,
    );
    return push(cache, t);
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Grid {
    pub first: i32,
    pub end: i32,
    pub per: i32,
    pub blocks: i32,
    pub w: f64,
    pub h: f64,
    pub size: f64,
    pub title: f64,
    pub header: f64,
    pub row: f64,
    pub gap: f64,
    pub x: [f64; 73],
    pub totals: bool,
}
unsafe fn grid(t: *mut Json, o: *mut Json, on_sheet: bool) -> Grid {
    let mut g: Grid = zeroed::<Grid>();
    let cols: *mut Json = get(t, c"columns".as_ptr().cast_mut());
    let rows: *mut Json = get(t, c"rows".as_ptr().cast_mut());
    let totals: *mut Json = get(t, c"totals".as_ptr().cast_mut());
    let requested: f64 = if (on_sheet as i32) != 0 {
        (clamp(
            number(o, c"fontSize".as_ptr().cast_mut(), 9.0f64),
            4.0f64,
            144.0f64,
        ) / 72.0f64)
    } else {
        (clamp(
            number(o, c"size".as_ptr().cast_mut(), 6.0f64),
            0.125f64,
            480.0f64,
        ) / 0.718f64)
    };
    g.size = requested;
    let headings: bool = option(t, c"headings".as_ptr().cast_mut(), true);
    {
        let mut j: i32 = 0;
        while j < count(cols) {
            {
                let c: *mut Json = at(cols, j);
                let mut w: f64 = num(c, c"_width".as_ptr().cast_mut());
                if w <= 0.0f64 {
                    w = if (headings as i32) != 0 {
                        (paper_text_width(text(c, c"label".as_ptr().cast_mut()), true, true)
                            * 0.92f64)
                    } else {
                        0.0f64
                    };
                    if !totals.is_null() {
                        w = fmax(w, paper_text_width(str(at(totals, j)), true, false));
                    }
                    {
                        let mut i: i32 = 0;
                        while i < count(rows) {
                            w = fmax(w, paper_text_width(str(at(at(rows, i), j)), false, false));
                            i += 1;
                        }
                    }
                    w = fmin(360.0f64, w) + 1.1f64;
                    setnum(c, c"_width".as_ptr().cast_mut(), w);
                }
                (*(&raw mut g.x as *mut f64).offset((j + 1) as isize)) =
                    (*(&raw mut g.x as *mut f64).offset(j as isize)) + w;
            }
            j += 1;
        }
    }
    let width: f64 = fmax(
        1.0f64,
        *(&raw mut g.x as *mut f64).offset(count(cols) as isize),
    );
    let mut w: f64 = if (on_sheet as i32) != 0 {
        number(o, c"w".as_ptr().cast_mut(), width * g.size)
    } else {
        num(o, c"width".as_ptr().cast_mut())
    };
    if w <= 0.0f64 {
        w = fmax(
            width * g.size,
            g.size
                * (if (on_sheet as i32) != 0 {
                    0.0f64
                } else {
                    13.5f64
                }),
        );
    }
    g.size = fmax(
        if (on_sheet as i32) != 0 {
            (4.0f64 / 72.0f64)
        } else {
            (requested * 0.5f64)
        },
        fmin(requested, w / width),
    );
    g.w = fmax(w, width * g.size);
    {
        let mut j: i32 = 1;
        while j <= count(cols) {
            *(&raw mut g.x as *mut f64).offset(j as isize) *= g.w / width;
            j += 1;
        }
    }
    g.row = 1.85f64 * g.size;
    g.header = if (headings as i32) != 0 {
        g.row
    } else {
        0.0f64
    };
    g.title = if (option(o, c"showTitle".as_ptr().cast_mut(), true) as i32) != 0 {
        (g.row * 1.3f64)
    } else {
        0.0f64
    };
    g.first = clamp(
        num(o, c"rowFrom".as_ptr().cast_mut()),
        0.0f64,
        count(rows) as f64,
    ) as i32;
    g.end = clamp(
        number(o, c"rowTo".as_ptr().cast_mut(), count(rows) as f64),
        g.first as f64,
        count(rows) as f64,
    ) as i32;
    g.totals = (g.end == count(rows) && totals != (null_mut::<c_void>() as *mut Json));
    let n: i32 = g.end - g.first;
    g.per = n + 1;
    if (on_sheet as i32) != 0 && num(o, c"wrap".as_ptr().cast_mut()) > 0.0f64 {
        g.per = clamp(
            floor(((num(o, c"wrap".as_ptr().cast_mut()) - g.header - g.title) + 1e-09f64) / g.row),
            1.0f64,
            (n + 1) as f64,
        ) as i32;
    }
    g.blocks = if n != 0 {
        (((n + g.per) - 1) / g.per)
    } else {
        1
    };
    if (g.totals as i32) != 0 && n > 1 && g.per > 1 && (n % g.per) == 0 {
        g.blocks += 1;
    }
    let mut lines: i32 = if g.blocks > 1 {
        g.per
    } else {
        ((if n != 0 { n } else { 1 }) + (g.totals as i32))
    };
    if (g.totals as i32) != 0 && n == g.per && g.blocks == 2 {
        lines = if n > 3 { (n - 1) } else { 2 };
    }
    if g.per == 1 && (g.totals as i32) != 0 {
        lines = 2;
    }
    g.h = g.header + g.title + g.row * (lines as f64);
    g.gap = 0.25f64;
    return g;
}

#[no_mangle]
pub unsafe extern "C" fn schedule_dimensions(t: *mut Json, o: *mut Json, on_sheet: bool) -> V {
    let g: Grid = grid(t, o, on_sheet);
    return v(
        g.w * (g.blocks as f64) + ((g.blocks - 1) as f64) * g.gap,
        g.h,
    );
}

/* Size a sheet placement in complete blocks. Include the last data row on
the same page as the total and reserve a title band on every column. */

#[no_mangle]
pub unsafe extern "C" fn schedule_split(table: *mut Json, o: *mut Json, space: V) -> i32 {
    unset(o, c"wrap".as_ptr().cast_mut());
    unset(o, c"rowTo".as_ptr().cast_mut());
    let g: Grid = grid(table, o, true);
    if g.w > space.x + 1e-06f64 {
        return -1i32;
    }
    if g.h <= space.y + 1e-06f64 {
        return g.end;
    }
    let per: i32 = clamp(
        floor(((space.y - g.header - g.title) + 1e-09f64) / g.row),
        0.0f64,
        MAX_SCHEDULE_ROWS as f64,
    ) as i32;
    let columns: i32 = clamp(
        floor((space.x + g.gap + 1e-06f64) / (g.w + g.gap)),
        0.0f64,
        MAX_SCHEDULE_ROWS as f64,
    ) as i32;
    if (per < 1 || columns < 1 || g.end == g.first || ((g.totals as i32) != 0 && per < 2)) {
        return -1i32;
    }
    let mut to: i32 = g.first + per * columns;
    if (g.totals as i32) != 0 && to == g.end {
        to -= 1;
    }
    if to >= g.end {
        to = g.end;
    }
    if to <= g.first {
        return -1i32;
    }
    if to < g.end {
        setnum(o, c"rowTo".as_ptr().cast_mut(), to as f64);
    }
    if columns > 1 {
        setnum(o, c"wrap".as_ptr().cast_mut(), space.y);
    }
    return to;
}

#[no_mangle]
pub unsafe extern "C" fn schedule_columns(table: *mut Json, o: *mut Json) -> i32 {
    return grid(table, o, true).blocks;
}

#[no_mangle]
pub unsafe extern "C" fn schedule_bounds(p: *mut Json, o: *mut Json) -> Bounds {
    let t: *mut Json = schedule_content(p, o);
    let mut b: Bounds = zeroed::<Bounds>();
    let pos: V = pt(o, c"at".as_ptr().cast_mut());
    include(&raw mut b, pos);
    include(&raw mut b, add(pos, schedule_dimensions(t, o, false)));
    return b;
}

#[no_mangle]
pub unsafe extern "C" fn drawing_bounds(p: *mut Json, level: *mut i8) -> Bounds {
    let mut b: Bounds = bounds(p, level);
    let a: *mut Json = get(p, c"planSchedules".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(a) {
            {
                let o: *mut Json = at(a, i);
                if !level.is_null() && !is(o, c"levelId".as_ptr().cast_mut(), level) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let bb: Bounds = schedule_bounds(p, o);
                include(&raw mut b, bb.lo);
                include(&raw mut b, bb.hi);
            }
            i += 1;
        }
    }
    return b;
}

#[no_mangle]
pub unsafe extern "C" fn plan_schedule(
    p: *mut Json,
    level: *mut i8,
    key: *mut i8,
    sum: bool,
) -> *mut Json {
    if schedule_definition(key).is_null()
        || find_id(get(p, c"levels".as_ptr().cast_mut()), level).is_null()
        || count(get(p, c"planSchedules".as_ptr().cast_mut())) >= 256
    {
        return null_mut::<Json>();
    }
    let b: Bounds = drawing_bounds(p, level);
    let o: *mut Json = create(p, c"planSchedules".as_ptr().cast_mut(), level);
    let spec: *mut Json = get(get(p, c"scheduleSpecs".as_ptr().cast_mut()), key);
    setpt(
        o,
        c"at".as_ptr().cast_mut(),
        if (b.valid as i32) != 0 {
            v(b.hi.x + 48.0f64, b.lo.y)
        } else {
            v(0.0f64, 0.0f64)
        },
    );
    setstr(o, c"scheduleId".as_ptr().cast_mut(), key);
    setnum(o, c"size".as_ptr().cast_mut(), 6.0f64);
    setbool(o, c"sumSimilar".as_ptr().cast_mut(), sum);
    if !spec.is_null() {
        put(o, c"spec".as_ptr().cast_mut(), copy(spec));
    }
    return o;
}

unsafe fn grid_pos(x: f64) -> i32 {
    return clamp(round(x), -16000000i32 as f64, 16000000.0f64) as i32;
}

unsafe fn grid_label(
    dc: *mut c_void,
    mut r: tagRECT,
    s: *mut i8,
    align: i32,
    pad: i32,
    upper: bool,
) {
    if (*s) == 0 {
        return;
    }
    let mut w: [u16; 4096] = [0; 4096];
    wide_label(
        &raw mut w as *mut u16,
        ((size_of::<[u16; 4096]>() / size_of::<u16>()) as i32),
        s,
    );
    if upper {
        CharUpperBuffW(
            &raw mut w as *mut u16,
            wcslen(&raw mut w as *mut u16) as u32,
        );
    }
    r.left += pad;
    r.right -= pad;
    paper_line(
        dc,
        r,
        &raw mut w as *mut u16,
        wcslen(&raw mut w as *mut u16) as i32,
        align,
    );
}

#[no_mangle]
pub unsafe extern "C" fn schedule_draw(
    dc: *mut c_void,
    mut r: tagRECT,
    t: *mut Json,
    o: *mut Json,
    ink: u32,
    on_sheet: bool,
) {
    if r.right <= r.left || r.bottom <= r.top || RectVisible(dc, &raw mut r) == 0 {
        return;
    }
    let mut g: Grid = grid(t, o, on_sheet);
    let scale: f64 =
        ((r.right - r.left) as f64) / (g.w * (g.blocks as f64) + ((g.blocks - 1) as f64) * g.gap);
    let sy: f64 = ((r.bottom - r.top) as f64) / g.h;
    let px: i32 = clamp(round(g.size * fmin(scale, sy)), 1.0f64, 2048.0f64) as i32;
    let save: i32 = SaveDC(dc);
    if save == 0 {
        return;
    }
    IntersectClipRect(dc, r.left, r.top, r.right, r.bottom);
    SetTextColor(dc, ink);
    SetTextAlign(dc, (0 | 0) as u32);
    SetBkMode(dc, 1);
    SelectObject(dc, GetStockObject(19));
    SetDCPenColor(dc, ink);
    SelectObject(dc, GetStockObject(18));
    let mut fonts: [*mut c_void; 4] = [null_mut::<c_void>(); 4];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut c_void; 4]>() / size_of::<*mut c_void>()) as i32)) {
            (*(&raw mut fonts as *mut *mut c_void).offset(i as isize)) = CreateFontW(
                if i == 2 {
                    (((-px) * 13) / 10)
                } else {
                    (if i == 3 {
                        (-(fmax(1.0f64, round((px as f64) * 0.92f64)) as i32))
                    } else {
                        (-px)
                    })
                },
                0,
                0,
                0,
                if i != 0 { 700 } else { 400 },
                0u32,
                0u32,
                0u32,
                1u32,
                0u32,
                0u32,
                4u32,
                0u32,
                wide_ptr!("Segoe UI"),
            );
            i += 1;
        }
    }
    let cols: *mut Json = get(t, c"columns".as_ptr().cast_mut());
    let rows: *mut Json = get(t, c"rows".as_ptr().cast_mut());
    let mut start: i32 = g.first;
    {
        let mut k: i32 = 0;
        while k < g.blocks {
            {
                let left: f64 = (r.left as f64) + (g.w + g.gap) * scale * (k as f64);
                let mut end: i32 = start + g.per;
                if end > g.end {
                    end = g.end;
                }
                if ((g.totals as i32) != 0 && k + 1 < g.blocks && end == g.end) {
                    end -= 1;
                }
                let n: i32 = end - start;
                let title: tagRECT = tagRECT {
                    left: grid_pos(left),
                    top: r.top,
                    right: grid_pos(left + g.w * scale),
                    bottom: grid_pos((r.top as f64) + g.title * sy),
                };
                if k == 0 && g.title > 0.0f64 && px >= 3 {
                    let mut buf: [i8; 2048] = [0; 2048];
                    snprintf(
                        &raw mut buf as *mut i8,
                        size_of::<[i8; 2048]>(),
                        c"%s%s%s".as_ptr().cast_mut(),
                        text(t, c"title".as_ptr().cast_mut()),
                        if start != 0 {
                            c" (continued)".as_ptr().cast_mut()
                        } else {
                            c"".as_ptr().cast_mut()
                        },
                        if (flag(t, c"limited".as_ptr().cast_mut()) as i32) != 0 {
                            c" (incomplete)".as_ptr().cast_mut()
                        } else {
                            c"".as_ptr().cast_mut()
                        },
                    );
                    SelectObject(dc, *(&raw mut fonts as *mut *mut c_void).offset(2isize));
                    grid_label(dc, title, &raw mut buf as *mut i8, 1, 0, true);
                }
                let totals: bool = (g.totals as i32) != 0 && k + 1 == g.blocks;
                let lines: i32 = (if n != 0 { n } else { 1 }) + (totals as i32);
                {
                    let mut i: i32 = if g.header > 0.0f64 { (-1i32) } else { 0 };
                    'cycle3: while i < lines {
                        {
                            let last: bool = (totals as i32) != 0 && i + 1 == lines;
                            let y: f64 =
                                (r.top as f64) + (g.title + g.header + g.row * (i as f64)) * sy;
                            let mut row: tagRECT = tagRECT {
                                left: title.left,
                                top: grid_pos(y),
                                right: title.right,
                                bottom: grid_pos(y + g.row * sy),
                            };
                            if RectVisible(dc, &raw mut row) == 0 {
                                {
                                    i += 1;
                                    continue 'cycle3;
                                }
                            }
                            SetDCBrushColor(
                                dc,
                                (if i < 0 {
                                    ((((232u8 as i32) | (((230u8 as u16) as i32) << 8)) as u32)
                                        | ((224u8 as u32) << 16))
                                } else {
                                    (if !last && (i % 2) != 0 {
                                        ((((247u8 as i32) | (((246u8 as u16) as i32) << 8)) as u32)
                                            | ((242u8 as u32) << 16))
                                    } else {
                                        ((((255u8 as i32) | (((255u8 as u16) as i32) << 8)) as u32)
                                            | ((255u8 as u32) << 16))
                                    })
                                }),
                            );
                            Rectangle(dc, row.left, row.top, row.right, row.bottom + 1);
                            SelectObject(
                                dc,
                                (*(&raw mut fonts as *mut *mut c_void).offset(
                                    (if i < 0 {
                                        3
                                    } else {
                                        (if (last as i32) != 0 { 1 } else { 0 })
                                    }) as isize,
                                )),
                            );
                            if n == 0 && i == 0 && !last {
                                grid_label(dc, row, c"No items".as_ptr().cast_mut(), 1, 0, false);
                                {
                                    i += 1;
                                    continue 'cycle3;
                                }
                            }
                            let a: *mut Json = if (last as i32) != 0 {
                                get(t, c"totals".as_ptr().cast_mut())
                            } else {
                                at(rows, start + i)
                            };
                            {
                                let mut j: i32 = 0;
                                'cycle4: while j < count(cols) {
                                    {
                                        let c: *mut Json = at(cols, j);
                                        let cell: tagRECT = tagRECT {
                                            left: grid_pos(
                                                left + scale
                                                    * (*(&raw mut g.x as *mut f64)
                                                        .offset(j as isize)),
                                            ),
                                            top: row.top,
                                            right: grid_pos(
                                                left + scale
                                                    * (*(&raw mut g.x as *mut f64)
                                                        .offset((j + 1) as isize)),
                                            ),
                                            bottom: row.bottom,
                                        };
                                        if j != 0 {
                                            MoveToEx(
                                                dc,
                                                cell.left,
                                                row.top,
                                                null_mut::<tagPOINT>(),
                                            );
                                            LineTo(dc, cell.left, row.bottom);
                                        }
                                        if px < 3 {
                                            {
                                                j += 1;
                                                continue 'cycle4;
                                            }
                                        }
                                        let align: i32 = if (is(
                                            c,
                                            c"align".as_ptr().cast_mut(),
                                            c"right".as_ptr().cast_mut(),
                                        )
                                            as i32)
                                            != 0
                                        {
                                            2
                                        } else {
                                            (if (is(
                                                c,
                                                c"align".as_ptr().cast_mut(),
                                                c"center".as_ptr().cast_mut(),
                                            )
                                                as i32)
                                                != 0
                                            {
                                                1
                                            } else {
                                                0
                                            })
                                        };
                                        grid_label(
                                            dc,
                                            cell,
                                            if i < 0 {
                                                text(c, c"label".as_ptr().cast_mut())
                                            } else {
                                                str(at(a, j))
                                            },
                                            align,
                                            px / 3,
                                            i < 0,
                                        );
                                    }
                                    j += 1;
                                }
                            }
                        }
                        i += 1;
                    }
                }
                start = end;
            }
            k += 1;
        }
    }
    RestoreDC(dc, save);
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut c_void; 4]>() / size_of::<*mut c_void>()) as i32)) {
            DeleteObject(*(&raw mut fonts as *mut *mut c_void).offset(i as isize));
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn schedule_dxf(w: *mut DxfWriter, t: *mut Json, o: *mut Json, ink: u32) {
    let mut g: Grid = grid(t, o, false);
    let origin: V = pt(o, c"at".as_ptr().cast_mut());
    let cols: *mut Json = get(t, c"columns".as_ptr().cast_mut());
    let rows: *mut Json = get(t, c"rows".as_ptr().cast_mut());
    if g.title > 0.0f64 {
        let mut title: [i8; 2048] = [0; 2048];
        snprintf(
            &raw mut title as *mut i8,
            size_of::<[i8; 2048]>(),
            c"%s%s%s".as_ptr().cast_mut(),
            text(t, c"title".as_ptr().cast_mut()),
            if g.first != 0 {
                c" (continued)".as_ptr().cast_mut()
            } else {
                c"".as_ptr().cast_mut()
            },
            if (flag(t, c"limited".as_ptr().cast_mut()) as i32) != 0 {
                c" (incomplete)".as_ptr().cast_mut()
            } else {
                c"".as_ptr().cast_mut()
            },
        );
        dxf_caption(
            w,
            add(origin, v(g.w * 0.5f64, g.title * 0.5f64)),
            &raw mut title as *mut i8,
            g.size * 0.935f64,
            0.0f64,
            ink,
            6u32,
            1,
        );
    }
    let n: i32 = g.end - g.first;
    let lines: i32 = (if n != 0 { n } else { 1 }) + (g.totals as i32);
    {
        let mut i: i32 = if g.header > 0.0f64 { (-1i32) } else { 0 };
        'cycle1: while (i < lines && (dxf_ready(w) as i32) != 0) {
            {
                let y: f64 = origin.y + g.title + g.header + g.row * (i as f64);
                let last: bool = (g.totals as i32) != 0 && i + 1 == lines;
                let mut r: [V; 4] = [
                    v(origin.x, y),
                    v(origin.x + g.w, y),
                    v(origin.x + g.w, y + g.row),
                    v(origin.x, y + g.row),
                ];
                dxf_path(
                    w,
                    &raw mut r as *mut V,
                    4,
                    true,
                    ink,
                    (if i < 0 {
                        ((((232u8 as i32) | (((230u8 as u16) as i32) << 8)) as u32)
                            | ((224u8 as u32) << 16))
                    } else {
                        (if !last && (i % 2) != 0 {
                            ((((247u8 as i32) | (((246u8 as u16) as i32) << 8)) as u32)
                                | ((242u8 as u32) << 16))
                        } else {
                            ((((255u8 as i32) | (((255u8 as u16) as i32) << 8)) as u32)
                                | ((255u8 as u32) << 16))
                        })
                    }),
                    1.0f64,
                    0,
                );
                if n == 0 && i == 0 && !last {
                    dxf_caption(
                        w,
                        v(origin.x + g.w * 0.5f64, y + g.row * 0.5f64),
                        c"No items".as_ptr().cast_mut(),
                        g.size * 0.72f64,
                        0.0f64,
                        ink,
                        6u32,
                        1,
                    );
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let a: *mut Json = if (last as i32) != 0 {
                    get(t, c"totals".as_ptr().cast_mut())
                } else {
                    at(rows, g.first + i)
                };
                {
                    let mut j: i32 = 0;
                    while j < count(cols) {
                        {
                            let c: *mut Json = at(cols, j);
                            let left: f64 =
                                origin.x + (*(&raw mut g.x as *mut f64).offset(j as isize));
                            let right: f64 =
                                origin.x + (*(&raw mut g.x as *mut f64).offset((j + 1) as isize));
                            if j != 0 {
                                let mut q: [V; 2] = [v(left, y), v(left, y + g.row)];
                                dxf_path(
                                    w,
                                    &raw mut q as *mut V,
                                    2,
                                    false,
                                    ink,
                                    4294967295u32,
                                    1.0f64,
                                    0,
                                );
                            }
                            let align: u32 = (if (is(
                                c,
                                c"align".as_ptr().cast_mut(),
                                c"right".as_ptr().cast_mut(),
                            ) as i32)
                                != 0
                            {
                                2
                            } else {
                                (if (is(
                                    c,
                                    c"align".as_ptr().cast_mut(),
                                    c"center".as_ptr().cast_mut(),
                                ) as i32)
                                    != 0
                                {
                                    6
                                } else {
                                    0
                                })
                            }) as u32;
                            let x: f64 = if align == 2u32 {
                                (right - g.size / 3.0f64)
                            } else {
                                (if align == 6u32 {
                                    ((left + right) * 0.5f64)
                                } else {
                                    (left + g.size / 3.0f64)
                                })
                            };
                            dxf_caption(
                                w,
                                v(x, y + g.row * 0.5f64),
                                if i < 0 {
                                    text(c, c"label".as_ptr().cast_mut())
                                } else {
                                    str(at(a, j))
                                },
                                g.size * (if i < 0 { 0.66f64 } else { 0.72f64 }),
                                0.0f64,
                                ink,
                                align,
                                1,
                            );
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
}

unsafe fn load_filter(draft: *mut Json, name: *mut i8, items: *mut Json) {
    let mut buf: [i8; 1024] = [0; 1024];
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(items) {
            {
                let used: usize = strlen(&raw mut buf as *mut i8);
                if (used + strlen(str(at(items, i))) + (3u64 as usize) >= size_of::<[i8; 1024]>()) {
                    break 'cycle1;
                }
                snprintf(
                    (&raw mut buf as *mut i8).offset(used as isize),
                    size_of::<[i8; 1024]>() - used,
                    c"%s%s".as_ptr().cast_mut(),
                    if used != 0 {
                        c", ".as_ptr().cast_mut()
                    } else {
                        c"".as_ptr().cast_mut()
                    },
                    str(at(items, i)),
                );
            }
            i += 1;
        }
    }
    setstr(draft, name, &raw mut buf as *mut i8);
}

unsafe fn store_filter(spec: *mut Json, name: *mut i8, mut s: *mut i8) {
    let a: *mut Json = node(ARRAY);
    while (*s) != 0 {
        while isspace((*s as u8) as i32) != 0 {
            s = s.add(1);
        }
        let mut end: *mut i8 = s.offset(strcspn(s, c",".as_ptr().cast_mut()) as isize);
        let next: *mut i8 = if (*end as i32) != 0 {
            end.offset(1isize)
        } else {
            end
        };
        while end > s && isspace((*end.offset(-1i32 as isize) as u8) as i32) != 0 {
            end = end.sub(1);
        }
        let n: usize = end.offset_from(s) as usize;
        if n != 0 && n < 1024usize {
            let mut buf: [i8; 1024] = [0; 1024];
            memcpy(
                (&raw mut buf as *mut i8) as *mut c_void,
                s as *mut c_void,
                n,
            );
            (*(&raw mut buf as *mut i8).offset(n as isize)) = 0 as i8;
            if !contains(a, &raw mut buf as *mut i8) {
                push(a, string_value(&raw mut buf as *mut i8));
            }
        }
        s = next;
    }
    if count(a) == 0 {
        drop(a);
        unset(spec, name);
    } else {
        put(spec, name, a);
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
struct ColumnField {
    pub title: [u16; 256],
    pub order: [i8; 24],
    pub label: [i8; 24],
    pub total: [i8; 24],
    pub position: i32,
}
#[no_mangle]
pub unsafe extern "C" fn schedule_options(
    h: *mut c_void,
    item: *mut Json,
    key: *mut i8,
    sum: *mut bool,
) -> bool {
    let p: *mut Json = plan();
    let def: *mut Json = schedule_definition(key);
    if def.is_null() {
        return false;
    }
    let mut base: *mut Json = get(item, c"spec".as_ptr().cast_mut());
    if base.is_null() {
        base = get(get(p, c"scheduleSpecs".as_ptr().cast_mut()), key);
    }
    let draft: *mut Json = node(OBJECT);
    let mut spec: *mut Json = put(
        draft,
        c"spec".as_ptr().cast_mut(),
        if !base.is_null() && (*base).kind == OBJECT {
            copy(base)
        } else {
            node(OBJECT)
        },
    );
    let rows: *mut Json = schedule_data(p, key, null_mut::<bool>());
    let all: *mut Json = available_columns(p, def, rows, true);
    let shown: *mut Json = chosen_columns(p, def, rows, all, spec, false);
    let sort: *mut Json = node(ARRAY);
    let none: *mut Json = push(sort, node(OBJECT));
    setstr(none, c"id".as_ptr().cast_mut(), c"".as_ptr().cast_mut());
    setstr(
        none,
        c"label".as_ptr().cast_mut(),
        c"Schedule order".as_ptr().cast_mut(),
    );
    let filters: *mut Json = node(OBJECT);
    load_filter(
        draft,
        c"floors".as_ptr().cast_mut(),
        get(base, c"floors".as_ptr().cast_mut()),
    );
    load_filter(
        draft,
        c"rooms".as_ptr().cast_mut(),
        get(base, c"rooms".as_ptr().cast_mut()),
    );
    setstr(
        filters,
        c"floors".as_ptr().cast_mut(),
        text(draft, c"floors".as_ptr().cast_mut()),
    );
    setstr(
        filters,
        c"rooms".as_ptr().cast_mut(),
        text(draft, c"rooms".as_ptr().cast_mut()),
    );
    setbool(draft, c"sum".as_ptr().cast_mut(), *sum);
    let on_sheet: bool = is(
        item,
        c"kind".as_ptr().cast_mut(),
        c"schedule".as_ptr().cast_mut(),
    );
    let mut marks: bool = false;
    let general: *mut u16 = wide_ptr!("General");
    let mut f: [Setting; 248] = [zeroed::<Setting>(); 248];
    let mut n: i32 = 0;
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: general,
        path: c"spec.title".as_ptr().cast_mut(),
        label: wide_ptr!("Title"),
        type_: LABEL,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: text(def, c"title".as_ptr().cast_mut()),
        ..zeroed()
    };
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: general,
        path: c"sum".as_ptr().cast_mut(),
        label: wide_ptr!("Sum similar rows"),
        type_: CHECK_BOX,
        ..zeroed()
    };
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: general,
        path: c"spec.headings".as_ptr().cast_mut(),
        label: wide_ptr!("Column headings"),
        type_: CHECK_BOX,
        initial: 1.0f64,
        ..zeroed()
    };
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: general,
        path: c"spec.minRows".as_ptr().cast_mut(),
        label: wide_ptr!("Minimum rows"),
        type_: INTEGER,
        initial: 0.0f64,
        min: 0.0f64,
        max: 200.0f64,
        ..zeroed()
    };
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: general,
        path: c"spec.sortBy".as_ptr().cast_mut(),
        label: wide_ptr!("Sort by"),
        type_: CHOICE,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: null_mut::<i8>(),
        items: sort,
    };
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: general,
        path: c"spec.sortDesc".as_ptr().cast_mut(),
        label: wide_ptr!("Descending"),
        type_: CHECK_BOX,
        ..zeroed()
    };
    if !column_for(all, c"floor".as_ptr().cast_mut()).is_null()
        || !column_for(all, c"level".as_ptr().cast_mut()).is_null()
    {
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: general,
            path: c"floors".as_ptr().cast_mut(),
            label: wide_ptr!("Floor names, comma separated"),
            type_: LABEL,
            ..zeroed()
        };
    }
    if !column_for(all, c"room".as_ptr().cast_mut()).is_null()
        || !column_for(all, c"location".as_ptr().cast_mut()).is_null()
    {
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: general,
            path: c"rooms".as_ptr().cast_mut(),
            label: wide_ptr!("Rooms or locations, comma separated"),
            type_: LABEL,
            ..zeroed()
        };
    }
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: general,
        path: c"reset".as_ptr().cast_mut(),
        label: if !item.is_null() {
            wide_ptr!("Use schedule defaults")
        } else {
            wide_ptr!("Reset to original defaults")
        },
        type_: CHECK_BOX,
        ..zeroed()
    };
    {
        let mut i: i32 = 0;
        while i < count(all) {
            {
                let c: *mut Json = at(all, i);
                let opt: *mut Json = push(sort, node(OBJECT));
                setstr(
                    opt,
                    c"id".as_ptr().cast_mut(),
                    text(c, c"key".as_ptr().cast_mut()),
                );
                setstr(
                    opt,
                    c"label".as_ptr().cast_mut(),
                    text(c, c"label".as_ptr().cast_mut()),
                );
                if mark_key(text(c, c"key".as_ptr().cast_mut())) {
                    marks = true;
                }
            }
            i += 1;
        }
    }
    if marks {
        setbool(
            draft,
            c"custom".as_ptr().cast_mut(),
            !get(spec, c"prefix".as_ptr().cast_mut()).is_null()
                || !get(spec, c"start".as_ptr().cast_mut()).is_null(),
        );
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Numbering"),
            path: c"custom".as_ptr().cast_mut(),
            label: wide_ptr!("Use custom numbers"),
            type_: CHECK_BOX,
            ..zeroed()
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Numbering"),
            path: c"spec.prefix".as_ptr().cast_mut(),
            label: wide_ptr!("Prefix"),
            type_: LABEL,
            ..zeroed()
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Numbering"),
            path: c"spec.start".as_ptr().cast_mut(),
            label: wide_ptr!("First number"),
            type_: INTEGER,
            initial: 1.0f64,
            min: 0.0f64,
            max: 1000000.0f64,
            ..zeroed()
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Numbering"),
            path: c"spec.leadingZero".as_ptr().cast_mut(),
            label: wide_ptr!("Leading zero"),
            type_: CHECK_BOX,
            ..zeroed()
        };
    }
    if !item.is_null() {
        let display: *mut Json = put(draft, c"display".as_ptr().cast_mut(), node(OBJECT));
        let mut props: [*mut i8; 8] = [
            c"w".as_ptr().cast_mut(),
            c"wrap".as_ptr().cast_mut(),
            c"fontSize".as_ptr().cast_mut(),
            c"showTitle".as_ptr().cast_mut(),
            c"width".as_ptr().cast_mut(),
            c"size".as_ptr().cast_mut(),
            c"rowFrom".as_ptr().cast_mut(),
            c"rowTo".as_ptr().cast_mut(),
        ];
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[*mut i8; 8]>() / size_of::<*mut i8>()) as i32)) {
                if !get(item, *(&raw mut props as *mut *mut i8).offset(i as isize)).is_null() {
                    put(
                        display,
                        *(&raw mut props as *mut *mut i8).offset(i as isize),
                        copy(get(
                            item,
                            *(&raw mut props as *mut *mut i8).offset(i as isize),
                        )),
                    );
                }
                i += 1;
            }
        }
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Placement"),
            path: c"display.showTitle".as_ptr().cast_mut(),
            label: wide_ptr!("Show title"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..zeroed()
        };
        if on_sheet {
            (*(&raw mut f as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("Placement"),
                path: c"display.fontSize".as_ptr().cast_mut(),
                label: wide_ptr!("Character height"),
                type_: PAPER_HEIGHT,
                initial: 9.0f64,
                min: 4.0f64,
                max: 144.0f64,
                ..zeroed()
            };
            (*(&raw mut f as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("Placement"),
                path: c"display.w".as_ptr().cast_mut(),
                label: wide_ptr!("Table width"),
                type_: PAPER_LENGTH,
                initial: 8.0f64,
                min: 0.1f64,
                max: 240.0f64,
                ..zeroed()
            };
            (*(&raw mut f as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("Placement"),
                path: c"display.wrap".as_ptr().cast_mut(),
                label: wide_ptr!("Wrap at height (0 off)"),
                type_: PAPER_LENGTH,
                initial: 0.0f64,
                min: 0.0f64,
                max: 240.0f64,
                ..zeroed()
            };
            (*(&raw mut f as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("Placement"),
                path: c"display.rowFrom".as_ptr().cast_mut(),
                label: wide_ptr!("Skip first rows"),
                type_: INTEGER,
                initial: 0.0f64,
                min: 0.0f64,
                max: MAX_SCHEDULE_ROWS as f64,
                ..zeroed()
            };
            (*(&raw mut f as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("Placement"),
                path: c"display.rowTo".as_ptr().cast_mut(),
                label: wide_ptr!("Last row (0 to end)"),
                type_: INTEGER,
                initial: 0.0f64,
                min: 0.0f64,
                max: MAX_SCHEDULE_ROWS as f64,
                ..zeroed()
            };
        } else {
            (*(&raw mut f as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("Placement"),
                path: c"display.size".as_ptr().cast_mut(),
                label: wide_ptr!("Text height"),
                type_: POSITIVE,
                initial: 6.0f64,
                min: 0.125f64,
                max: 480.0f64,
                ..zeroed()
            };
            (*(&raw mut f as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("Placement"),
                path: c"display.width".as_ptr().cast_mut(),
                label: wide_ptr!("Width (0 for automatic)"),
                type_: DISTANCE,
                initial: 0.0f64,
                min: 0.0f64,
                max: 1000000.0f64,
                ..zeroed()
            };
        }
    }
    let fields: *mut ColumnField = (resize(
        null_mut::<c_void>(),
        (size_of::<ColumnField>() * (MAX_COLUMNS as usize)),
    ) as *mut ColumnField);
    {
        let mut i: i32 = 0;
        while i < count(all) {
            {
                let a: *mut ColumnField = fields.offset(i as isize);
                let col: *mut Json = at(all, i);
                let name: *mut i8 = text(col, c"key".as_ptr().cast_mut());
                (*a).position = 0;
                {
                    let mut j: i32 = 0;
                    while j < count(shown) {
                        if is(at(shown, j), c"key".as_ptr().cast_mut(), name) {
                            (*a).position = j + 1;
                        }
                        j += 1;
                    }
                }
                wide(
                    &raw mut (*a).title as *mut u16,
                    ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
                    text(col, c"label".as_ptr().cast_mut()),
                );
                snprintf(
                    &raw mut (*a).order as *mut i8,
                    size_of::<[i8; 24]>(),
                    c"order%d".as_ptr().cast_mut(),
                    i,
                );
                snprintf(
                    &raw mut (*a).label as *mut i8,
                    size_of::<[i8; 24]>(),
                    c"label%d".as_ptr().cast_mut(),
                    i,
                );
                snprintf(
                    &raw mut (*a).total as *mut i8,
                    size_of::<[i8; 24]>(),
                    c"total%d".as_ptr().cast_mut(),
                    i,
                );
                setnum(draft, &raw mut (*a).order as *mut i8, (*a).position as f64);
                setstr(
                    draft,
                    &raw mut (*a).label as *mut i8,
                    if (*text(get(spec, c"labels".as_ptr().cast_mut()), name) as i32) != 0 {
                        text(get(spec, c"labels".as_ptr().cast_mut()), name)
                    } else {
                        text(col, c"label".as_ptr().cast_mut())
                    },
                );
                setbool(
                    draft,
                    &raw mut (*a).total as *mut i8,
                    (if !get(spec, c"totals".as_ptr().cast_mut()).is_null() {
                        (contains(get(spec, c"totals".as_ptr().cast_mut()), name) as i32)
                    } else {
                        (flag(col, c"total".as_ptr().cast_mut()) as i32)
                    }) != 0,
                );
                (*(&raw mut f as *mut Setting).offset({
                    let place = &raw mut n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = Setting {
                    page: wide_ptr!("Order (0 hides a column)"),
                    path: &raw mut (*a).order as *mut i8,
                    label: &raw mut (*a).title as *mut u16,
                    type_: INTEGER,
                    initial: 0.0f64,
                    min: 0.0f64,
                    max: count(all) as f64,
                    ..zeroed()
                };
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < count(all) {
            (*(&raw mut f as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("Column headings"),
                path: &raw mut (*fields.offset(i as isize)).label as *mut i8,
                label: &raw mut (*fields.offset(i as isize)).title as *mut u16,
                type_: LABEL,
                ..zeroed()
            };
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < count(all) {
            (*(&raw mut f as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("Calculate totals"),
                path: &raw mut (*fields.offset(i as isize)).total as *mut i8,
                label: &raw mut (*fields.offset(i as isize)).title as *mut u16,
                type_: CHECK_BOX,
                ..zeroed()
            };
            i += 1;
        }
    }
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Schedule Specification"),
        target: draft,
        fields: &raw mut f as *mut Setting,
        count: n,
        owner: h,
        ..zeroed()
    };
    let before: u64 = json_stamp(0u64, draft);
    let mut ok: bool =
        (inspect_settings(&raw mut ui) as i32) != 0 && before != json_stamp(0u64, draft);
    spec = get(draft, c"spec".as_ptr().cast_mut());
    if (ok as i32) != 0 && !flag(draft, c"reset".as_ptr().cast_mut()) {
        if !get(spec, c"title".as_ptr().cast_mut()).is_null() {
            set_heading(
                spec,
                c"title".as_ptr().cast_mut(),
                text(spec, c"title".as_ptr().cast_mut()),
                c"".as_ptr().cast_mut(),
            );
        }
        let cols: *mut Json = put(spec, c"columns".as_ptr().cast_mut(), node(ARRAY));
        let labels: *mut Json = put(spec, c"labels".as_ptr().cast_mut(), node(OBJECT));
        let totals: *mut Json = put(spec, c"totals".as_ptr().cast_mut(), node(ARRAY));
        {
            let mut pos: i32 = 1;
            while pos <= count(all) {
                {
                    let mut i: i32 = 0;
                    while i < count(all) {
                        {
                            if num(
                                draft,
                                &raw mut (*fields.offset(i as isize)).order as *mut i8,
                            ) == (pos as f64)
                            {
                                push(
                                    cols,
                                    string_value(text(at(all, i), c"key".as_ptr().cast_mut())),
                                );
                            }
                        }
                        i += 1;
                    }
                }
                pos += 1;
            }
        }
        {
            let mut i: i32 = 0;
            while i < count(all) {
                {
                    let c: *mut Json = at(all, i);
                    let name: *mut i8 = text(c, c"key".as_ptr().cast_mut());
                    let label: *mut i8 = text(
                        draft,
                        &raw mut (*fields.offset(i as isize)).label as *mut i8,
                    );
                    if (*label as i32) != 0 && !is(c, c"label".as_ptr().cast_mut(), label) {
                        set_heading(labels, name, label, null_mut::<i8>());
                    }
                    if flag(
                        draft,
                        &raw mut (*fields.offset(i as isize)).total as *mut i8,
                    ) {
                        push(totals, string_value(name));
                    }
                }
                i += 1;
            }
        }
        if count(cols) == 0 {
            if !spec_result(false) {
                native_prompt(
                    h,
                    wide_ptr!("Keep at least one column visible."),
                    wide_ptr!("Schedule Specification"),
                    48u32,
                );
            }
            ok = false;
        }
        if !is(
            filters,
            c"floors".as_ptr().cast_mut(),
            text(draft, c"floors".as_ptr().cast_mut()),
        ) {
            store_filter(
                spec,
                c"floors".as_ptr().cast_mut(),
                text(draft, c"floors".as_ptr().cast_mut()),
            );
        }
        if !is(
            filters,
            c"rooms".as_ptr().cast_mut(),
            text(draft, c"rooms".as_ptr().cast_mut()),
        ) {
            store_filter(
                spec,
                c"rooms".as_ptr().cast_mut(),
                text(draft, c"rooms".as_ptr().cast_mut()),
            );
        }
        if !flag(draft, c"custom".as_ptr().cast_mut()) {
            unset(spec, c"start".as_ptr().cast_mut());
            unset(spec, c"prefix".as_ptr().cast_mut());
            unset(spec, c"leadingZero".as_ptr().cast_mut());
        } else if get(spec, c"start".as_ptr().cast_mut()).is_null() {
            setnum(spec, c"start".as_ptr().cast_mut(), 1.0f64);
        }
    }
    if ok {
        (*sum) = flag(draft, c"sum".as_ptr().cast_mut());
        let dest: *mut Json = if !item.is_null() {
            item
        } else {
            ensure(p, c"scheduleSpecs".as_ptr().cast_mut(), OBJECT)
        };
        let field: *mut i8 = if !item.is_null() {
            c"spec".as_ptr().cast_mut()
        } else {
            key
        };
        if flag(draft, c"reset".as_ptr().cast_mut()) {
            unset(dest, field);
        } else {
            put(dest, field, copy(spec));
        }
        if !item.is_null() {
            merge_fields(item, get(draft, c"display".as_ptr().cast_mut()));
            if num(item, c"rowTo".as_ptr().cast_mut()) <= 0.0f64 {
                unset(item, c"rowTo".as_ptr().cast_mut());
            }
            if !on_sheet && num(item, c"width".as_ptr().cast_mut()) <= 0.0f64 {
                unset(item, c"width".as_ptr().cast_mut());
            }
            setbool(item, c"sumSimilar".as_ptr().cast_mut(), *sum);
            if on_sheet {
                let t: *mut Json = schedule_content(p, item);
                setstr(
                    item,
                    c"title".as_ptr().cast_mut(),
                    text(t, c"title".as_ptr().cast_mut()),
                );
                setnum(
                    item,
                    c"h".as_ptr().cast_mut(),
                    schedule_dimensions(t, item, true).y,
                );
            }
        } else {
            changed(true);
        }
    }
    free(fields as *mut c_void);
    drop(shown);
    drop(all);
    drop(rows);
    drop(sort);
    drop(filters);
    drop(draft);
    return ok;
}

#[no_mangle]
pub unsafe extern "C" fn schedule_specification(o: *mut Json) -> bool {
    if get(o, c"scheduleId".as_ptr().cast_mut()).is_null()
        || get(o, c"at".as_ptr().cast_mut()).is_null()
    {
        return false;
    }
    let mut sum: bool = flag(o, c"sumSimilar".as_ptr().cast_mut());
    if schedule_options(
        app.main,
        o,
        text(o, c"scheduleId".as_ptr().cast_mut()),
        &raw mut sum,
    ) {
        changed(true);
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn choose_schedule(h: *mut c_void, sum: *mut bool) -> *mut i8 {
    let s: *mut Json = get(app.lib.data, c"schedules".as_ptr().cast_mut());
    let rows: *mut Json = node(ARRAY);
    let draft: *mut Json = node(OBJECT);
    {
        let mut i: i32 = 0;
        while i < count(s) {
            setstr(
                list_row(
                    rows,
                    text(at(s, i), c"title".as_ptr().cast_mut()),
                    null_mut::<i8>(),
                ),
                c"id".as_ptr().cast_mut(),
                id(at(s, i)),
            );
            i += 1;
        }
    }
    setstr(draft, c"schedule".as_ptr().cast_mut(), id(at(s, 0)));
    setbool(draft, c"sum".as_ptr().cast_mut(), *sum);
    let mut fields: [Setting; 3] = [
        Setting {
            page: wide_ptr!("Schedule"),
            path: c"schedule".as_ptr().cast_mut(),
            label: wide_ptr!("Schedule"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: rows,
        },
        Setting {
            page: wide_ptr!("Schedule"),
            path: c"sum".as_ptr().cast_mut(),
            label: wide_ptr!("Sum similar rows"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Schedule"),
            path: c"note".as_ptr().cast_mut(),
            label: wide_ptr!("Page flow"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"Long schedules wrap into columns and continue on the next page."
                .as_ptr()
                .cast_mut(),
            ..zeroed()
        },
    ];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Add Schedule"),
        target: draft,
        fields: &raw mut fields as *mut Setting,
        count: ((size_of::<[Setting; 3]>() / size_of::<Setting>()) as i32),
        owner: h,
        ..zeroed()
    };
    let def: *mut Json = (if (inspect_settings(&raw mut ui) as i32) != 0 {
        find_id(s, text(draft, c"schedule".as_ptr().cast_mut()))
    } else {
        null_mut::<Json>()
    });
    if !def.is_null() {
        (*sum) = flag(draft, c"sum".as_ptr().cast_mut());
    }
    drop(draft);
    drop(rows);
    return if !def.is_null() {
        id(def)
    } else {
        null_mut::<i8>()
    };
}

#[repr(C)]
#[derive(Copy, Clone)]
struct ScheduleDialog {
    pub table: *mut Json,
    pub index: i32,
    pub layout: DialogLayout,
    pub sources: *mut Json,
    pub locate: *mut Json,
}
static mut summed: [bool; 64] = unsafe { [false; 64] };
unsafe fn dialog_key(e: *mut ScheduleDialog) -> *mut i8 {
    return id(at(
        get(app.lib.data, c"schedules".as_ptr().cast_mut()),
        (*e).index,
    ));
}

unsafe fn show_schedule(h: *mut c_void, e: *mut ScheduleDialog) {
    let view: *mut c_void = GetDlgItem(h, 16);
    SendMessageW(view, 11u32, 0u64, 0i64);
    (SendMessageW(view, (4096 + 9) as u32, 0u64, 0i64) as i32);
    'cycle1: while (SendMessageW(
        SendMessageW(view, (4096 + 31) as u32, 0u64, 0i64) as *mut c_void,
        (4608 + 0) as u32,
        0u64,
        0i64,
    ) as i32)
        > 0
    {
        if (SendMessageW(view, (4096 + 28) as u32, 0u64, 0i64) as i32) == 0 {
            break 'cycle1;
        }
    }
    if (*e).index >= 0 {
        drop((*e).table);
        (*e).table = schedule_table(
            plan(),
            dialog_key(e),
            null_mut::<Json>(),
            *(&raw mut summed as *mut bool).offset((*e).index as isize),
        );
        CheckDlgButton(
            h,
            11,
            (if (*(&raw mut summed as *mut bool).offset((*e).index as isize) as i32) != 0 {
                1
            } else {
                0
            }) as u32,
        );
    }
    let table: *mut Json = (*e).table;
    let cols: *mut Json = get(table, c"columns".as_ptr().cast_mut());
    let rows: *mut Json = get(table, c"rows".as_ptr().cast_mut());
    let totals: *mut Json = get(table, c"totals".as_ptr().cast_mut());
    let mut title: [u16; 512] = [0; 512];
    let mut value: [u16; 4096] = [0; 4096];
    wide_label(
        &raw mut title as *mut u16,
        ((size_of::<[u16; 512]>() / size_of::<u16>()) as i32),
        text(table, c"title".as_ptr().cast_mut()),
    );
    swprintf(
        &raw mut value as *mut u16,
        (((size_of::<[u16; 4096]>() / size_of::<u16>()) as i32) as usize),
        if (*e).index < 0 {
            wide_ptr!("%ls")
        } else {
            wide_ptr!("Schedules - %ls")
        },
        &raw mut title as *mut u16,
    );
    SetWindowTextW(h, &raw mut value as *mut u16);
    let headings: bool = option(table, c"headings".as_ptr().cast_mut(), true);
    let style: i64 = GetWindowLongPtrW(view, -16i32);
    SetWindowLongPtrW(
        view,
        -16i32,
        if (headings as i32) != 0 {
            (style & (!16384i64))
        } else {
            (style | 16384i64)
        },
    );
    SetWindowPos(
        view,
        null_mut::<c_void>(),
        0,
        0,
        0,
        0,
        ((((16 | 1) | 2) | 4) | 32) as u32,
    );
    {
        let mut j: i32 = 0;
        while j < count(cols) {
            {
                let c: *mut Json = at(cols, j);
                wide_label(
                    &raw mut value as *mut u16,
                    ((size_of::<[u16; 4096]>() / size_of::<u16>()) as i32),
                    text(c, c"label".as_ptr().cast_mut()),
                );
                let mut width: f64 =
                    paper_text_width(text(c, c"label".as_ptr().cast_mut()), true, false) * 14.0f64
                        + 26.0f64;
                {
                    let mut i: i32 = 0;
                    while i < count(rows) {
                        width = fmax(
                            width,
                            paper_text_width(str(at(at(rows, i), j)), false, false) * 13.0f64
                                + 22.0f64,
                        );
                        i += 1;
                    }
                }
                if !totals.is_null() {
                    width = fmax(
                        width,
                        paper_text_width(str(at(totals, j)), true, false) * 13.0f64 + 22.0f64,
                    );
                }
                let mut col: tagLVCOLUMNW = tagLVCOLUMNW {
                    mask: ((4 | 2) | 1) as u32,
                    fmt: if (is(
                        c,
                        c"align".as_ptr().cast_mut(),
                        c"right".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    {
                        1
                    } else {
                        (if (is(
                            c,
                            c"align".as_ptr().cast_mut(),
                            c"center".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                        {
                            2
                        } else {
                            0
                        })
                    },
                    cx: clamp(width, 60.0f64, 540.0f64) as i32,
                    pszText: &raw mut value as *mut u16,
                    ..zeroed()
                };
                (SendMessageW(view, (4096 + 97) as u32, j as u64, &raw mut col as i64) as i32);
            }
            j += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while (i < count(rows) + ((totals != (null_mut::<c_void>() as *mut Json)) as i32)) {
            {
                let r: *mut Json = if i < count(rows) { at(rows, i) } else { totals };
                {
                    let mut j: i32 = 0;
                    while j < count(cols) {
                        {
                            wide_label(
                                &raw mut value as *mut u16,
                                ((size_of::<[u16; 4096]>() / size_of::<u16>()) as i32),
                                str(at(r, j)),
                            );
                            if j == 0 {
                                let mut entry: tagLVITEMW = tagLVITEMW {
                                    mask: 1u32,
                                    iItem: i,
                                    pszText: &raw mut value as *mut u16,
                                    ..zeroed()
                                };
                                (SendMessageW(view, (4096 + 77) as u32, 0u64, &raw mut entry as i64)
                                    as i32);
                            } else {
                                let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
                                _macro_lvi.iSubItem = j;
                                _macro_lvi.pszText = &raw mut value as *mut u16;
                                SendMessageW(
                                    view,
                                    (4096 + 116) as u32,
                                    i as u64,
                                    &raw mut _macro_lvi as i64,
                                );
                            }
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    if flag(table, c"limited".as_ptr().cast_mut()) {
        wcscpy(
            &raw mut value as *mut u16,
            wide_ptr!("Incomplete schedule. Reduce the number of rows or columns."),
        );
    } else if count(rows) == 0 {
        wcscpy(
            &raw mut value as *mut u16,
            wide_ptr!("No items in this schedule."),
        );
    } else {
        swprintf(
            &raw mut value as *mut u16,
            (((size_of::<[u16; 4096]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("%d row%ls     %d columns"),
            count(rows),
            if count(rows) == 1 {
                wide_ptr!("")
            } else {
                wide_ptr!("s")
            },
            count(cols),
        );
    }
    SetDlgItemTextW(h, 17, &raw mut value as *mut u16);
    let services: bool = (*e).index >= 0
        && (strcmp(dialog_key(e), c"hvac-schedule".as_ptr().cast_mut()) == 0
            || strcmp(
                dialog_key(e),
                c"plumbing-fixture-schedule".as_ptr().cast_mut(),
            ) == 0);
    ShowWindow(
        GetDlgItem(h, 21),
        if (services as i32) != 0 { 5 } else { 0 },
    );
    {
        let mut i: i32 = 13;
        while i <= 19 {
            if i == 13 || i == 14 || i == 18 || i == 19 {
                EnableWindow(
                    GetDlgItem(h, i),
                    !flag(table, c"limited".as_ptr().cast_mut()) as i32,
                );
            }
            i += 1;
        }
    }
    if (*e).index >= 0 {
        EnableWindow(
            GetDlgItem(h, 15),
            ((get(
                get(plan(), c"scheduleSpecs".as_ptr().cast_mut()),
                dialog_key(e),
            ) != (null_mut::<c_void>() as *mut Json)) as i32),
        );
    }
    EnableWindow(
        GetDlgItem(h, 20),
        (!flag(table, c"limited".as_ptr().cast_mut()) && count(rows) > 0) as i32,
    );
    SendMessageW(view, 11u32, 1u64, 0i64);
    InvalidateRect(view, null_mut::<tagRECT>(), 1);
}

unsafe fn export_schedule(h: *mut c_void, table: *mut Json) {
    let path: *mut u16 = file_buffer();
    wide(path, 1024, text(table, c"title".as_ptr().cast_mut()));
    {
        let mut p: *mut u16 = path;
        while (*p) != 0 {
            if !wcschr(wide_ptr!("\\/:*?\"<>|"), *p).is_null() {
                (*p) = 32u16;
            }
            p = p.add(1);
        }
    }
    wcscat(path, wide_ptr!(".csv"));
    if !select_file(
        path,
        true,
        wide_ptr!("csv"),
        wide_ptr!("CSV files (*.csv)\0*.csv\0"),
    ) {
        free(path as *mut c_void);
        return;
    }
    let mut out: FileOutput = zeroed::<FileOutput>();
    let f: *mut c_void = begin_output(&raw mut out, path);
    let ok: bool = !f.is_null() && (end_output(&raw mut out, schedule_csv(f, table)) as i32) != 0;
    free(path as *mut c_void);
    if !ok {
        native_prompt(
            h,
            wide_ptr!("Could not write the complete schedule."),
            wide_ptr!("Schedules"),
            48u32,
        );
    }
}

unsafe fn print_schedule(h: *mut c_void, t: *mut Json) {
    let cols: *mut Json = get(t, c"columns".as_ptr().cast_mut());
    let headers: *mut Json = node(ARRAY);
    let lines: *mut Json = copy(get(t, c"rows".as_ptr().cast_mut()));
    {
        let mut j: i32 = 0;
        while j < count(cols) {
            push(
                headers,
                string_value(
                    if (option(t, c"headings".as_ptr().cast_mut(), true) as i32) != 0 {
                        text(at(cols, j), c"label".as_ptr().cast_mut())
                    } else {
                        c"".as_ptr().cast_mut()
                    },
                ),
            );
            j += 1;
        }
    }
    if !get(t, c"totals".as_ptr().cast_mut()).is_null() {
        push(lines, copy(get(t, c"totals".as_ptr().cast_mut())));
    }
    let mut title: [u16; 512] = [0; 512];
    wide(
        &raw mut title as *mut u16,
        ((size_of::<[u16; 512]>() / size_of::<u16>()) as i32),
        text(t, c"title".as_ptr().cast_mut()),
    );
    if !print_table(h, &raw mut title as *mut u16, headers, lines) {
        native_prompt(
            h,
            wide_ptr!("Could not print the schedule."),
            wide_ptr!("Schedules"),
            48u32,
        );
    }
    drop(headers);
    drop(lines);
}

unsafe fn send_schedule(h: *mut c_void, key: *mut i8, sum: bool) -> bool {
    let layout: *mut Json = if !get(plan(), c"layout".as_ptr().cast_mut()).is_null() {
        copy(get(plan(), c"layout".as_ptr().cast_mut()))
    } else {
        node(OBJECT)
    };
    let a: *mut Json = get(layout, c"sheets".as_ptr().cast_mut());
    let mut index: i32 = -1i32;
    if count(a) != 0 {
        let choices: *mut Json = node(ARRAY);
        list_row(
            choices,
            c"New sheet".as_ptr().cast_mut(),
            c"Add pages at the end of the set".as_ptr().cast_mut(),
        );
        {
            let mut i: i32 = 0;
            while i < count(a) {
                {
                    let s: *mut Json = at(a, i);
                    list_row(
                        choices,
                        text(s, c"name".as_ptr().cast_mut()),
                        text(s, c"number".as_ptr().cast_mut()),
                    );
                }
                i += 1;
            }
        }
        let which: i32 = choose_item(
            h,
            wide_ptr!("Send Schedule to Layout"),
            choices,
            0,
            wide_ptr!("Place"),
        );
        drop(choices);
        if which < 0 {
            drop(layout);
            return false;
        }
        index = which - 1;
    }
    if !schedule_on_sheets(layout, index, key, sum) {
        drop(layout);
        native_prompt(h, wide_ptr!("The schedule does not fit in this sheet set. Try a larger paper size or fewer columns."), wide_ptr!("Schedules"),  48u32 );
        return false;
    }
    put(plan(), c"layout".as_ptr().cast_mut(), layout);
    changed(true);
    return true;
}

unsafe fn report_selection(h: *mut c_void, e: *mut ScheduleDialog, index: i32, open: bool) {
    if (*e).sources.is_null() {
        return;
    }
    let row: *mut Json = at((*e).sources, index);
    (*e).locate = if !row.is_null() {
        find_id(get(plan(), c"objects".as_ptr().cast_mut()), id(row))
    } else {
        null_mut::<Json>()
    };
    EnableWindow(
        GetDlgItem(h, 18),
        (((*e).locate != (null_mut::<c_void>() as *mut Json)) as i32),
    );
    if (open as i32) != 0 && !(*e).locate.is_null() {
        EndDialog(h, 18i64);
    }
}

unsafe extern "C" fn schedule_dialog(h: *mut c_void, msg: u32, wp: u64, lp: i64) -> i64 {
    let mut e: *mut ScheduleDialog = (GetWindowLongPtrW(
        h,
        ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
    ) as *mut ScheduleDialog);
    if msg == 272u32 {
        e = lp as *mut ScheduleDialog;
        SetWindowLongPtrW(
            h,
            ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
            lp,
        );
        static mut controls: [DialogAnchor; 11] = unsafe {
            [
                DialogAnchor {
                    id: 12,
                    flags: MOVE_X,
                },
                DialogAnchor {
                    id: 13,
                    flags: MOVE_X,
                },
                DialogAnchor {
                    id: 14,
                    flags: MOVE_X,
                },
                DialogAnchor {
                    id: 15,
                    flags: MOVE_X,
                },
                DialogAnchor {
                    id: 16,
                    flags: GROW_X | GROW_Y,
                },
                DialogAnchor {
                    id: 17,
                    flags: GROW_X | MOVE_Y,
                },
                DialogAnchor {
                    id: 20,
                    flags: MOVE_X | MOVE_Y,
                },
                DialogAnchor {
                    id: 18,
                    flags: MOVE_X | MOVE_Y,
                },
                DialogAnchor {
                    id: 19,
                    flags: MOVE_X | MOVE_Y,
                },
                DialogAnchor {
                    id: 21,
                    flags: MOVE_X | MOVE_Y,
                },
                DialogAnchor {
                    id: 1,
                    flags: MOVE_X | MOVE_Y,
                },
            ]
        };
        init_dialog_layout(
            h,
            &raw mut (*e).layout,
            &raw mut controls as *mut DialogAnchor,
            ((size_of::<[DialogAnchor; 11]>() / size_of::<DialogAnchor>()) as i32),
        );
        let combo: *mut c_void = GetDlgItem(h, 10);
        let list: *mut c_void = GetDlgItem(h, 16);
        (SendMessageW(
            list,
            (4096 + 54) as u32,
            0u64,
            (((32 | 1) | 65536) | 16384) as i64,
        ) as u32);
        if (*e).index < 0 {
            let mut hidden: [i32; 6] = [10, 11, 12, 15, 18, 19];
            {
                let mut k: i32 = 0;
                while (k < ((size_of::<[i32; 6]>() / size_of::<i32>()) as i32)) {
                    ShowWindow(
                        GetDlgItem(h, *(&raw mut hidden as *mut i32).offset(k as isize)),
                        0,
                    );
                    k += 1;
                }
            }
            show_schedule(h, e);
            if !(*e).sources.is_null() {
                SetWindowLongPtrW(list, -16i32, GetWindowLongPtrW(list, -16i32) | 4i64);
                SetDlgItemTextW(h, 18, wide_ptr!("Find in Plan"));
                ShowWindow(GetDlgItem(h, 18), 5);
                if count((*e).sources) != 0 {
                    let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
                    _macro_lvi.stateMask = (2 | 1) as u32;
                    _macro_lvi.state = (2 | 1) as u32;
                    SendMessageW(list, (4096 + 43) as u32, 0u64, &raw mut _macro_lvi as i64);
                }
                report_selection(
                    h,
                    e,
                    (SendMessageW(
                        list,
                        (4096 + 12) as u32,
                        -1i32 as u64,
                        (((((((2u64 & 65535u64) as u16) as u32)
                            | ((((0u64 & 65535u64) as u16) as u32) << 16))
                            as i32) as u32) as i64),
                    ) as i32),
                    false,
                );
            }
            SetFocus(list);
            return 0i64;
        }
        let defs: *mut Json = get(app.lib.data, c"schedules".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            'cycle2: while i < count(defs) {
                {
                    if (i >= ((size_of::<[bool; 64]>() / size_of::<bool>()) as i32)) {
                        break 'cycle2;
                    }
                    let mut name: [u16; 512] = [0; 512];
                    wide_label(
                        &raw mut name as *mut u16,
                        ((size_of::<[u16; 512]>() / size_of::<u16>()) as i32),
                        text(at(defs, i), c"title".as_ptr().cast_mut()),
                    );
                    ((SendMessageW(combo, 323u32, 0u64, (&raw mut name as *mut u16) as i64) as u32)
                        as i32);
                }
                i += 1;
            }
        }
        ((SendMessageW(combo, 334u32, (*e).index as u64, 0i64) as u32) as i32);
        show_schedule(h, e);
        return 1i64;
    }
    if !e.is_null() && (size_dialog(h, &raw mut (*e).layout, msg, wp, lp) as i32) != 0 {
        return 1i64;
    }
    if !e.is_null() && !(*e).sources.is_null() && msg == 78u32 && wp == 16u64 {
        let note: *mut tagNMHDR = lp as *mut tagNMHDR;
        if (*note).code != (-101i32 as u32)
            && (*note).code != (-4i32 as u32)
            && (*note).code != (-3i32 as u32)
        {
            return 0i64;
        }
        let i: i32 = (if (*note).code == (-3i32 as u32) {
            (*(lp as *mut tagNMITEMACTIVATE)).iItem
        } else {
            (SendMessageW(
                (*note).hwndFrom,
                (4096 + 12) as u32,
                -1i32 as u64,
                (((((((2u64 & 65535u64) as u16) as u32)
                    | ((((0u64 & 65535u64) as u16) as u32) << 16)) as i32) as u32)
                    as i64),
            ) as i32)
        });
        if (*note).code != (-3i32 as u32) || i >= 0 {
            report_selection(h, e, i, (*note).code != (-101i32 as u32));
        }
        return 1i64;
    }
    if e.is_null() || msg != 273u32 {
        return 0i64;
    }
    let cmd: i32 = ((wp & 65535u64) as u16) as i32;
    if !(*e).sources.is_null() && cmd == 18 {
        report_selection(
            h,
            e,
            (SendMessageW(
                GetDlgItem(h, 16),
                (4096 + 12) as u32,
                -1i32 as u64,
                (((((((2u64 & 65535u64) as u16) as u32)
                    | ((((0u64 & 65535u64) as u16) as u32) << 16)) as i32) as u32)
                    as i64),
            ) as i32),
            true,
        );
        return 1i64;
    }
    if (*e).index < 0 && cmd != 1 && cmd != 2 && cmd != 13 && cmd != 14 && cmd != 20 {
        return 0i64;
    }
    let key: *mut i8 = if (*e).index < 0 {
        null_mut::<i8>()
    } else {
        dialog_key(e)
    };
    'cases3: {
        match cmd {
            21 => {
                let t: *mut Json = mep_schedule(
                    plan(),
                    null_mut::<i8>(),
                    strcmp(key, c"hvac-schedule".as_ptr().cast_mut()) == 0,
                );
                let mut detail: ScheduleDialog = ScheduleDialog {
                    table: t,
                    index: -1i32,
                    ..zeroed()
                };
                native_dialog(
                    app.instance,
                    (210u16 as u64) as *mut u16,
                    h,
                    schedule_dialog as *mut c_void,
                    &raw mut detail as i64,
                );
                drop(t);
                return 1i64;
            }
            20 => {
                let tsv: *mut i8 = report_tsv((*e).table);
                if tsv.is_null() || !copy_text(h, tsv) {
                    native_prompt(
                        h,
                        wide_ptr!("Could not copy the table."),
                        wide_ptr!("Copy"),
                        48u32,
                    );
                }
                free(tsv as *mut c_void);
                return 1i64;
            }
            2 | 1 => {
                EndDialog(h, 1i64);
                return 1i64;
            }
            10 => {
                if ((((wp >> 16) & 65535u64) as u16) as i32) != 1 {
                    return 0i64;
                }
                let index: i32 =
                    (SendMessageW(GetDlgItem(h, 10), 327u32, 0u64, 0i64) as u32) as i32;
                if (index < 0 || index >= ((size_of::<[bool; 64]>() / size_of::<bool>()) as i32)) {
                    return 0i64;
                }
                (*e).index = index;
                break 'cases3;
            }
            11 => {
                (*(&raw mut summed as *mut bool).offset((*e).index as isize)) =
                    IsDlgButtonChecked(h, 11) == 1u32;
            }
            12 => {
                if !schedule_options(
                    h,
                    null_mut::<Json>(),
                    key,
                    (&raw mut summed as *mut bool).offset((*e).index as isize),
                ) {
                    return 1i64;
                }
            }
            13 => {
                export_schedule(h, (*e).table);
                return 1i64;
            }
            14 => {
                print_schedule(h, (*e).table);
                return 1i64;
            }
            15 => {
                unset(get(plan(), c"scheduleSpecs".as_ptr().cast_mut()), key);
                changed(true);
            }
            18 => {
                EndDialog(h, 18i64);
                return 1i64;
            }
            19 => {
                if send_schedule(
                    h,
                    key,
                    *(&raw mut summed as *mut bool).offset((*e).index as isize),
                ) {
                    EndDialog(h, 19i64);
                }
                return 1i64;
            }
            _ => {
                return 0i64;
            }
        }
    }
    show_schedule(h, e);
    return 1i64;
}

#[no_mangle]
pub unsafe extern "C" fn show_report(t: *mut Json) {
    let mut e: ScheduleDialog = ScheduleDialog {
        table: t,
        index: -1i32,
        ..zeroed()
    };
    native_dialog(
        app.instance,
        (210u16 as u64) as *mut u16,
        app.main,
        schedule_dialog as *mut c_void,
        &raw mut e as i64,
    );
}

// Cabinet and fixture reports keep their original row order. Each row points
// to the first matching object, including when several cabinets share a row.

#[no_mangle]
pub unsafe extern "C" fn object_report(key: *mut i8) {
    let mut limited: bool = false;
    let rows: *mut Json = schedule_data(plan(), key, &raw mut limited);
    let spec: *mut Json = node(OBJECT);
    if strcmp(key, c"cabinet-schedule".as_ptr().cast_mut()) == 0 {
        push(
            ensure(spec, c"totals".as_ptr().cast_mut(), ARRAY),
            string_value(c"qty".as_ptr().cast_mut()),
        );
    }
    let table: *mut Json = schedule_build(plan(), schedule_definition(key), rows, spec, false);
    if limited {
        setbool(table, c"limited".as_ptr().cast_mut(), true);
    }
    drop(spec);
    let mut e: ScheduleDialog = ScheduleDialog {
        table: table,
        index: -1i32,
        sources: rows,
        ..zeroed()
    };
    let result: i64 = native_dialog(
        app.instance,
        (210u16 as u64) as *mut u16,
        app.main,
        schedule_dialog as *mut c_void,
        &raw mut e as i64,
    );
    if result == 18i64 && !e.locate.is_null() {
        let levels: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            'cycle1: while i < count(levels) {
                if is(e.locate, c"levelId".as_ptr().cast_mut(), id(at(levels, i))) {
                    show_view(PLAN_VIEW);
                    change_floor(i);
                    set_tool(SELECT_TOOL);
                    if !item_locked(e.locate) {
                        select_one(e.locate);
                    }
                    app.center = xy(e.locate);
                    update_ui();
                    redraw();
                    break 'cycle1;
                }
                i += 1;
            }
        }
    }
    drop(table);
    drop(rows);
}

#[no_mangle]
pub unsafe extern "C" fn schedule_command(cmd: i32) -> bool {
    if cmd < SCHEDULES || cmd > SCHED_NOTE {
        return false;
    }
    static mut keys: [*mut i8; 6] = unsafe {
        [
            c"".as_ptr().cast_mut(),
            c"door-schedule".as_ptr().cast_mut(),
            c"window-schedule".as_ptr().cast_mut(),
            c"room-finish-schedule".as_ptr().cast_mut(),
            c"wall-schedule".as_ptr().cast_mut(),
            c"note-schedule".as_ptr().cast_mut(),
        ]
    };
    return open_schedule_key(*(&raw mut keys as *mut *mut i8).offset((cmd - SCHEDULES) as isize));
}

#[no_mangle]
pub unsafe extern "C" fn open_schedule_key(key: *mut i8) -> bool {
    let defs: *mut Json = get(app.lib.data, c"schedules".as_ptr().cast_mut());
    let mut e: ScheduleDialog = zeroed::<ScheduleDialog>();
    {
        let mut i: i32 = 0;
        while i < count(defs) {
            if (i < ((size_of::<[bool; 64]>() / size_of::<bool>()) as i32)
                && (is(at(defs, i), c"id".as_ptr().cast_mut(), key) as i32) != 0)
            {
                e.index = i;
            }
            i += 1;
        }
    }
    let result: i64 = native_dialog(
        app.instance,
        (210u16 as u64) as *mut u16,
        app.main,
        schedule_dialog as *mut c_void,
        &raw mut e as i64,
    );
    drop(e.table);
    if result == 18i64 {
        show_view(PLAN_VIEW);
        set_tool(SELECT_TOOL);
        let o: *mut Json = plan_schedule(
            plan(),
            level_id(),
            dialog_key(&raw mut e),
            *(&raw mut summed as *mut bool).offset(e.index as isize),
        );
        if o.is_null() {
            notice(wide_ptr!("Cannot place another schedule in this plan."));
            return true;
        }
        select_one(o);
        changed(true);
        if !app.sel.is_null() {
            zoom_to_selection();
            redraw();
        }
    } else if result == 19i64 {
        sheet_editor();
    }
    return true;
}
