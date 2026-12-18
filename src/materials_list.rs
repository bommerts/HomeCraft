use crate::*;
const MAX_LISTS: i32 = 128;
const MAX_COST_ROWS: i32 = 4096;
const MAX_PRICE_FIELD: i32 = 4096;
static mut number_keys: [*mut i8; 5] = unsafe {
    [
        c"unitCost".as_ptr().cast_mut(),
        c"labor".as_ptr().cast_mut(),
        c"equipment".as_ptr().cast_mut(),
        c"markup".as_ptr().cast_mut(),
        c"waste".as_ptr().cast_mut(),
    ]
};
static mut info_keys: [*mut i8; 5] = unsafe {
    [
        c"supplier".as_ptr().cast_mut(),
        c"manufacturer".as_ptr().cast_mut(),
        c"size".as_ptr().cast_mut(),
        c"sku".as_ptr().cast_mut(),
        c"notes".as_ptr().cast_mut(),
    ]
};
static mut cost_units: [*mut i8; 10] = unsafe {
    [
        c"ea".as_ptr().cast_mut(),
        c"lf".as_ptr().cast_mut(),
        c"sf".as_ptr().cast_mut(),
        c"sy".as_ptr().cast_mut(),
        c"cy".as_ptr().cast_mut(),
        c"bf".as_ptr().cast_mut(),
        c"sq".as_ptr().cast_mut(),
        c"gal".as_ptr().cast_mut(),
        c"lb".as_ptr().cast_mut(),
        c"hr".as_ptr().cast_mut(),
    ]
};
unsafe fn selected_cost_room() -> *mut Json {
    let tags: *mut Json = get(plan(), c"roomTags".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < selection_count() {
            {
                let o: *mut Json = selected_at(i);
                if !o.is_null()
                    && !get(o, c"at".as_ptr().cast_mut()).is_null()
                    && ((automatic_room(o) as i32) != 0 || find_id(tags, id(o)) == o)
                {
                    return o;
                }
            }
            i += 1;
        }
    }
    return null_mut::<Json>();
}

#[no_mangle]
pub unsafe extern "C" fn list_source(cmd: i32) -> *mut Json {
    let src: *mut Json = node(OBJECT);
    let scope: *mut Json = put(src, c"scope".as_ptr().cast_mut(), node(OBJECT));
    setstr(
        src,
        c"kind".as_ptr().cast_mut(),
        c"live".as_ptr().cast_mut(),
    );
    setstr(
        scope,
        c"kind".as_ptr().cast_mut(),
        c"all".as_ptr().cast_mut(),
    );
    let mut label: *mut i8 = c"All floors".as_ptr().cast_mut();
    if cmd == COST_FLOOR {
        setstr(
            scope,
            c"kind".as_ptr().cast_mut(),
            c"level".as_ptr().cast_mut(),
        );
        setstr(scope, c"levelId".as_ptr().cast_mut(), level_id());
        label = text(floor_data(), c"name".as_ptr().cast_mut());
    } else if cmd == COST_ROOM {
        let tag: *mut Json = selected_cost_room();
        if tag.is_null() {
            drop(src);
            return null_mut::<Json>();
        }
        setstr(
            scope,
            c"kind".as_ptr().cast_mut(),
            c"room".as_ptr().cast_mut(),
        );
        setstr(scope, c"roomId".as_ptr().cast_mut(), id(tag));
        if automatic_room(tag) {
            setstr(
                scope,
                c"levelId".as_ptr().cast_mut(),
                text(tag, c"levelId".as_ptr().cast_mut()),
            );
            setpt(
                scope,
                c"at".as_ptr().cast_mut(),
                pt(tag, c"at".as_ptr().cast_mut()),
            );
        }
        label = room_name(app.lib, plan(), tag);
    } else if cmd == COST_SELECTED {
        setstr(
            scope,
            c"kind".as_ptr().cast_mut(),
            c"selection".as_ptr().cast_mut(),
        );
        let refs: *mut Json = put(scope, c"refs".as_ptr().cast_mut(), node(ARRAY));
        {
            let mut i: i32 = 0;
            'cycle1: while i < selection_count() {
                {
                    let o: *mut Json = selected_at(i);
                    if (*id(o)) == 0 && o != get(plan(), c"terrain".as_ptr().cast_mut()) {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    let ref_: *mut Json = push(refs, node(OBJECT));
                    let type_: *mut i8 = if o == get(plan(), c"terrain".as_ptr().cast_mut()) {
                        c"terrain".as_ptr().cast_mut()
                    } else {
                        entity_type(entity_group(plan(), o))
                    };
                    setstr(ref_, c"type".as_ptr().cast_mut(), type_);
                    setstr(
                        ref_,
                        c"id".as_ptr().cast_mut(),
                        if (*id(o) as i32) != 0 {
                            id(o)
                        } else {
                            c"terrain".as_ptr().cast_mut()
                        },
                    );
                    if automatic_room(o) {
                        setstr(
                            ref_,
                            c"levelId".as_ptr().cast_mut(),
                            text(o, c"levelId".as_ptr().cast_mut()),
                        );
                        setpt(
                            ref_,
                            c"at".as_ptr().cast_mut(),
                            pt(o, c"at".as_ptr().cast_mut()),
                        );
                    }
                }
                i += 1;
            }
        }
        if count(refs) == 0 {
            drop(src);
            return null_mut::<Json>();
        }
        label = c"Selected items".as_ptr().cast_mut();
    }
    setstr(src, c"scopeLabel".as_ptr().cast_mut(), label);
    setstr(src, c"name".as_ptr().cast_mut(), label);
    return src;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct CostColumn {
    pub id: *mut i8,
    pub key: *mut i8,
    pub label: *mut i8,
    pub width: i32,
    pub numeric: bool,
    pub hidden: bool,
}
static mut columns: [CostColumn; 19] = unsafe {
    [
        CostColumn {
            id: c"category".as_ptr().cast_mut(),
            key: c"category".as_ptr().cast_mut(),
            label: c"Category".as_ptr().cast_mut(),
            width: 120,
            ..zeroed()
        },
        CostColumn {
            id: c"subcategory".as_ptr().cast_mut(),
            key: c"subcategory".as_ptr().cast_mut(),
            label: c"Subcategory".as_ptr().cast_mut(),
            width: 120,
            numeric: false,
            hidden: true,
        },
        CostColumn {
            id: c"floor".as_ptr().cast_mut(),
            key: c"floor".as_ptr().cast_mut(),
            label: c"Floor".as_ptr().cast_mut(),
            width: 92,
            ..zeroed()
        },
        CostColumn {
            id: c"label".as_ptr().cast_mut(),
            key: c"label".as_ptr().cast_mut(),
            label: c"Label".as_ptr().cast_mut(),
            width: 104,
            numeric: false,
            hidden: true,
        },
        CostColumn {
            id: c"supplier".as_ptr().cast_mut(),
            key: c"supplier".as_ptr().cast_mut(),
            label: c"Supplier".as_ptr().cast_mut(),
            width: 120,
            numeric: false,
            hidden: true,
        },
        CostColumn {
            id: c"manufacturer".as_ptr().cast_mut(),
            key: c"manufacturer".as_ptr().cast_mut(),
            label: c"Manufacturer".as_ptr().cast_mut(),
            width: 125,
            numeric: false,
            hidden: true,
        },
        CostColumn {
            id: c"code".as_ptr().cast_mut(),
            key: c"code".as_ptr().cast_mut(),
            label: c"Code".as_ptr().cast_mut(),
            width: 154,
            ..zeroed()
        },
        CostColumn {
            id: c"size".as_ptr().cast_mut(),
            key: c"size".as_ptr().cast_mut(),
            label: c"Size".as_ptr().cast_mut(),
            width: 100,
            numeric: false,
            hidden: true,
        },
        CostColumn {
            id: c"item".as_ptr().cast_mut(),
            key: c"description".as_ptr().cast_mut(),
            label: c"Description".as_ptr().cast_mut(),
            width: 222,
            ..zeroed()
        },
        CostColumn {
            id: c"qty".as_ptr().cast_mut(),
            key: c"qty".as_ptr().cast_mut(),
            label: c"Count".as_ptr().cast_mut(),
            width: 78,
            numeric: true,
            ..zeroed()
        },
        CostColumn {
            id: c"extra".as_ptr().cast_mut(),
            key: c"extra".as_ptr().cast_mut(),
            label: c"Extra".as_ptr().cast_mut(),
            width: 74,
            numeric: true,
            ..zeroed()
        },
        CostColumn {
            id: c"unit".as_ptr().cast_mut(),
            key: c"unit".as_ptr().cast_mut(),
            label: c"Units".as_ptr().cast_mut(),
            width: 48,
            ..zeroed()
        },
        CostColumn {
            id: c"unitCost".as_ptr().cast_mut(),
            key: c"unitCost".as_ptr().cast_mut(),
            label: c"Price".as_ptr().cast_mut(),
            width: 88,
            numeric: true,
            ..zeroed()
        },
        CostColumn {
            id: c"markup".as_ptr().cast_mut(),
            key: c"markup".as_ptr().cast_mut(),
            label: c"Markup %".as_ptr().cast_mut(),
            width: 78,
            numeric: true,
            ..zeroed()
        },
        CostColumn {
            id: c"labor".as_ptr().cast_mut(),
            key: c"labor".as_ptr().cast_mut(),
            label: c"Labor".as_ptr().cast_mut(),
            width: 82,
            numeric: true,
            ..zeroed()
        },
        CostColumn {
            id: c"equipment".as_ptr().cast_mut(),
            key: c"equipment".as_ptr().cast_mut(),
            label: c"Equipment".as_ptr().cast_mut(),
            width: 86,
            numeric: true,
            hidden: true,
        },
        CostColumn {
            id: c"total".as_ptr().cast_mut(),
            key: c"subtotal".as_ptr().cast_mut(),
            label: c"Total".as_ptr().cast_mut(),
            width: 98,
            numeric: true,
            ..zeroed()
        },
        CostColumn {
            id: c"notes".as_ptr().cast_mut(),
            key: c"notes".as_ptr().cast_mut(),
            label: c"Comment".as_ptr().cast_mut(),
            width: 204,
            ..zeroed()
        },
        CostColumn {
            id: c"waste".as_ptr().cast_mut(),
            key: c"waste".as_ptr().cast_mut(),
            label: c"Waste %".as_ptr().cast_mut(),
            width: 78,
            numeric: true,
            hidden: true,
        },
    ]
};
unsafe fn column_index(key: *mut i8) -> i32 {
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[CostColumn; 19]>() / size_of::<CostColumn>()) as i32)) {
            if strcmp(
                (*(&raw mut columns as *mut CostColumn).offset(i as isize)).id,
                key,
            ) == 0
            {
                return i;
            }
            i += 1;
        }
    }
    return -1i32;
}

unsafe fn show_column(spec: *mut Json, k: i32) -> bool {
    let cols: *mut Json = get(spec, c"columns".as_ptr().cast_mut());
    let field: *mut Json = find_id(
        cols,
        (*(&raw mut columns as *mut CostColumn).offset(k as isize)).id,
    );
    return (if !field.is_null() {
        (option(field, c"visible".as_ptr().cast_mut(), true) as i32)
    } else {
        ((count(cols) == 0 && !(*(&raw mut columns as *mut CostColumn).offset(k as isize)).hidden)
            as i32)
    }) != 0;
}

unsafe fn shown_columns(spec: *mut Json, order: *mut i32, exporting: bool) -> i32 {
    let cols: *mut Json = get(spec, c"columns".as_ptr().cast_mut());
    let mut seen: [bool; 19] = [false; 19];
    let mut n: i32 = 0;
    if exporting {
        (*order.offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = 0;
        (*(&raw mut seen as *mut bool).offset(0isize)) = true;
    }
    {
        let mut i: i32 = 0;
        while i < count(cols) {
            {
                let k: i32 = column_index(id(at(cols, i)));
                if k >= 0
                    && !(*(&raw mut seen as *mut bool).offset(k as isize))
                    && (option(at(cols, i), c"visible".as_ptr().cast_mut(), true) as i32) != 0
                {
                    (*order.offset({
                        let place = &raw mut n;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = k;
                    (*(&raw mut seen as *mut bool).offset(k as isize)) = true;
                }
            }
            i += 1;
        }
    }
    if count(cols) == 0 {
        {
            let mut k: i32 = 0;
            while (k < ((size_of::<[CostColumn; 19]>() / size_of::<CostColumn>()) as i32)) {
                if !(*(&raw mut seen as *mut bool).offset(k as isize))
                    && !(*(&raw mut columns as *mut CostColumn).offset(k as isize)).hidden
                {
                    (*order.offset({
                        let place = &raw mut n;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = k;
                }
                k += 1;
            }
        }
    }
    if n == 0 {
        (*order.offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = column_index(c"item".as_ptr().cast_mut());
    }
    return n;
}

unsafe fn item_text(r: *mut Json, key: *mut i8) -> *mut i8 {
    if strcmp(key, c"code".as_ptr().cast_mut()) == 0
        && !flag(r, c"_master".as_ptr().cast_mut())
        && (*text(r, c"sku".as_ptr().cast_mut()) as i32) != 0
    {
        return text(r, c"sku".as_ptr().cast_mut());
    }
    return text(r, key);
}

unsafe fn has_word(mut s: *mut i8, word: *mut i8, n: usize) -> bool {
    while (*s) != 0 {
        if _strnicmp(s, word, n) == 0 {
            return true;
        }
        s = s.add(1);
    }
    return false;
}

unsafe fn matches(r: *mut Json, mut query: *mut i8) -> bool {
    'cycle1: while !query.is_null() && (*query as i32) != 0 {
        {
            let place = &raw mut query;
            *place = (*place).offset(strspn(query, c" \t\r\n".as_ptr().cast_mut()) as isize);
            *place
        };
        let n: usize = strcspn(query, c" \t\r\n".as_ptr().cast_mut());
        if n == 0 {
            break 'cycle1;
        }
        let mut hit: bool = false;
        {
            let mut k: i32 = 0;
            'cycle2: while k < count(r) {
                {
                    let v: *mut Json = at(r, k);
                    if (*v).kind == STRING && (has_word(str(v), query, n) as i32) != 0 {
                        hit = true;
                        break 'cycle2;
                    }
                }
                k += 1;
            }
        }
        if !hit {
            return false;
        }
        {
            let place = &raw mut query;
            *place = (*place).offset(n as isize);
            *place
        };
    }
    return true;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct SortCost {
    pub k: i32,
    pub reverse: bool,
}
unsafe fn cost_floor(row: *mut Json) -> i32 {
    let levels: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
    let mut key: *mut i8 = text(row, c"levelId".as_ptr().cast_mut());
    if (*key) == 0 {
        key = text(row, c"_firstLevel".as_ptr().cast_mut());
    }
    {
        let mut i: i32 = 0;
        while i < count(levels) {
            if (if (*key as i32) != 0 {
                (is(at(levels, i), c"id".as_ptr().cast_mut(), key) as i32)
            } else {
                (is(
                    at(levels, i),
                    c"name".as_ptr().cast_mut(),
                    text(row, c"floor".as_ptr().cast_mut()),
                ) as i32)
            }) != 0
            {
                return i;
            }
            i += 1;
        }
    }
    return count(levels);
}

unsafe fn cost_category_order(a: *mut i8, b: *mut i8) -> i32 {
    if _stricmp(a, b) == 0 {
        return 0;
    }
    {
        let mut i: i32 = 0;
        while !cost_category(i).is_null() {
            {
                if _stricmp(cost_category(i), a) == 0 {
                    return -1i32;
                }
                if _stricmp(cost_category(i), b) == 0 {
                    return 1;
                }
            }
            i += 1;
        }
    }
    return _stricmp(a, b);
}

unsafe extern "C" fn compare_group(x: *mut c_void, y: *mut c_void) -> i32 {
    return cost_category_order(id(*(x as *mut *mut Json)), id(*(y as *mut *mut Json)));
}

unsafe extern "C" fn compare_cost(context: *mut c_void, x: *mut c_void, y: *mut c_void) -> i32 {
    let sort: *mut SortCost = context as *mut SortCost;
    let a: *mut Json = *(x as *mut *mut Json);
    let b: *mut Json = *(y as *mut *mut Json);
    if (*sort).k >= 0 {
        let c: CostColumn = *(&raw mut columns as *mut CostColumn).offset((*sort).k as isize);
        let mut diff: f64 = 0.0f64;
        if strcmp(c.key, c"floor".as_ptr().cast_mut()) == 0 {
            diff = (cost_floor(a) - cost_floor(b)) as f64;
        } else if strcmp(c.key, c"category".as_ptr().cast_mut()) == 0 {
            diff = cost_category_order(text(a, c.key), text(b, c.key)) as f64;
        }
        if diff == 0.0 {
            diff = if (c.numeric as i32) != 0 {
                (num(a, c.key) - num(b, c.key))
            } else {
                (_stricmp(item_text(a, c.key), item_text(b, c.key)) as f64)
            };
        }
        if diff != 0.0 {
            return ((if ((*sort).reverse as i32) != 0 {
                (-1i32)
            } else {
                1
            }) * (if diff < 0.0f64 { (-1i32) } else { 1 }));
        }
    }
    if !flag(a, c"_master".as_ptr().cast_mut()) {
        let mut diff: i32 = cost_category_order(
            text(a, c"category".as_ptr().cast_mut()),
            text(b, c"category".as_ptr().cast_mut()),
        );
        if diff == 0 {
            diff = (((get(a, c"manualIndex".as_ptr().cast_mut())
                != (null_mut::<c_void>() as *mut Json)) as i32)
                - ((get(b, c"manualIndex".as_ptr().cast_mut())
                    != (null_mut::<c_void>() as *mut Json)) as i32));
        }
        if diff == 0 {
            diff = _stricmp(
                text(a, c"description".as_ptr().cast_mut()),
                text(b, c"description".as_ptr().cast_mut()),
            );
        }
        if diff == 0 {
            diff = cost_floor(a) - cost_floor(b);
        }
        if diff == 0 {
            diff = _stricmp(
                text(a, c"notes".as_ptr().cast_mut()),
                text(b, c"notes".as_ptr().cast_mut()),
            );
        }
        if diff != 0 {
            return diff;
        }
    }
    return (num(a, c"rowIndex".as_ptr().cast_mut()) as i32)
        - (num(b, c"rowIndex".as_ptr().cast_mut()) as i32);
}

unsafe fn hidden_category(spec: *mut Json, category: *mut i8) -> bool {
    let hidden: *mut Json = get(spec, c"hiddenCategories".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(hidden) {
            if strcmp(str(at(hidden, i)), category) == 0 {
                return true;
            }
            i += 1;
        }
    }
    return false;
}

unsafe fn filtered_materials(
    raw: *mut Json,
    spec: *mut Json,
    query: *mut i8,
    sort: *mut i8,
    reverse: bool,
    exporting: bool,
    snapshot: bool,
) -> *mut Json {
    let out: *mut Json = node(OBJECT);
    let shown: *mut Json = put(out, c"rows".as_ptr().cast_mut(), node(ARRAY));
    let rows: *mut Json = get(raw, c"rows".as_ptr().cast_mut());
    if flag(raw, c"limited".as_ptr().cast_mut()) {
        setbool(out, c"limited".as_ptr().cast_mut(), true);
    }
    let filter: *mut i8 = text(spec, c"supplier".as_ptr().cast_mut());
    let mut keys: [*mut i8; 4] = [
        c"extra".as_ptr().cast_mut(),
        c"markup".as_ptr().cast_mut(),
        c"labor".as_ptr().cast_mut(),
        c"equipment".as_ptr().cast_mut(),
    ];
    let mut disabled: [bool; 4] = [false; 4];
    {
        let mut k: i32 = 0;
        while (k < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
            (*(&raw mut disabled as *mut bool).offset(k as isize)) = !snapshot
                && !show_column(
                    spec,
                    column_index(*(&raw mut keys as *mut *mut i8).offset(k as isize)),
                );
            k += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(rows) {
            {
                let r: *mut Json = at(rows, i);
                if (!exporting
                    && (hidden_category(spec, text(r, c"category".as_ptr().cast_mut())) as i32)
                        != 0)
                    || !matches(r, query)
                {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                if (*filter as i32) != 0
                    && (if strcmp(filter, c"#none".as_ptr().cast_mut()) == 0 {
                        (((*text(r, c"supplier".as_ptr().cast_mut()) as i32) != 0) as i32)
                    } else {
                        ((_stricmp(text(r, c"supplier".as_ptr().cast_mut()), filter) != 0) as i32)
                    }) != 0
                {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let item: *mut Json = push(shown, copy(r));
                setnum(item, c"rowIndex".as_ptr().cast_mut(), i as f64);
                if flag(r, c"_master".as_ptr().cast_mut()) {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                {
                    let mut k: i32 = 0;
                    while (k < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
                        if *(&raw mut disabled as *mut bool).offset(k as isize) {
                            setnum(
                                item,
                                *(&raw mut keys as *mut *mut i8).offset(k as isize),
                                0.0f64,
                            );
                        }
                        k += 1;
                    }
                }
                line_amounts(item);
            }
            i += 1;
        }
    }
    let mut order: SortCost = SortCost {
        k: column_index(if !sort.is_null() {
            sort
        } else {
            c"".as_ptr().cast_mut()
        }),
        reverse: reverse,
    };
    if count(shown) > 1 && (order.k >= 0 || !flag(at(shown, 0), c"_master".as_ptr().cast_mut())) {
        qsort_s(
            (*shown).child as *mut c_void,
            count(shown) as usize,
            size_of::<*mut Json>(),
            compare_cost as *mut c_void,
            &raw mut order as *mut c_void,
        );
    }
    setnum(
        out,
        c"hidden".as_ptr().cast_mut(),
        (count(rows) - count(shown)) as f64,
    );
    list_summary(out, num(raw, c"taxRate".as_ptr().cast_mut()));
    return out;
}

#[no_mangle]
pub unsafe extern "C" fn materials_view(
    raw: *mut Json,
    spec: *mut Json,
    query: *mut i8,
    sort: *mut i8,
    reverse: bool,
) -> *mut Json {
    return filtered_materials(raw, spec, query, sort, reverse, false, false);
}

unsafe fn move_fields(dest: *mut Json, src: *mut Json, fields: *mut *mut i8, n: i32) {
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let v: *mut Json = get(src, *fields.offset(i as isize));
                if !v.is_null() && ((*v).kind == NUMBER || (*str(v) as i32) != 0) {
                    put(dest, *fields.offset(i as isize), copy(v));
                }
            }
            i += 1;
        }
    }
}

unsafe fn save_line(dest: *mut Json, r: *mut Json) {
    let mut keys: [*mut i8; 15] = [
        c"category".as_ptr().cast_mut(),
        c"subcategory".as_ptr().cast_mut(),
        c"floor".as_ptr().cast_mut(),
        c"label".as_ptr().cast_mut(),
        c"supplier".as_ptr().cast_mut(),
        c"manufacturer".as_ptr().cast_mut(),
        c"size".as_ptr().cast_mut(),
        c"qty".as_ptr().cast_mut(),
        c"extra".as_ptr().cast_mut(),
        c"unit".as_ptr().cast_mut(),
        c"unitCost".as_ptr().cast_mut(),
        c"markup".as_ptr().cast_mut(),
        c"labor".as_ptr().cast_mut(),
        c"equipment".as_ptr().cast_mut(),
        c"notes".as_ptr().cast_mut(),
    ];
    move_fields(
        dest,
        r,
        &raw mut keys as *mut *mut i8,
        ((size_of::<[*mut i8; 15]>() / size_of::<*mut i8>()) as i32),
    );
    setstr(
        dest,
        c"item".as_ptr().cast_mut(),
        text(r, c"description".as_ptr().cast_mut()),
    );
    setstr(
        dest,
        c"code".as_ptr().cast_mut(),
        item_text(r, c"code".as_ptr().cast_mut()),
    );
}

#[no_mangle]
pub unsafe extern "C" fn store_list(
    p: *mut Json,
    src: *mut Json,
    report: *mut Json,
    name: *mut i8,
) -> *mut Json {
    let lists: *mut Json = get(p, c"materialsLists".as_ptr().cast_mut());
    if name.is_null()
        || (*name) == 0
        || get(src, c"scope".as_ptr().cast_mut()).is_null()
        || count(lists) >= MAX_LISTS
        || (!lists.is_null() && (*lists).kind != ARRAY)
        || (flag(report, c"limited".as_ptr().cast_mut()) as i32) != 0
        || count(get(report, c"rows".as_ptr().cast_mut())) > MAX_COST_ROWS
    {
        return null_mut::<Json>();
    }
    {
        let mut i: i32 = 0;
        while i < count(lists) {
            if _stricmp(text(at(lists, i), c"name".as_ptr().cast_mut()), name) == 0 {
                return null_mut::<Json>();
            }
            i += 1;
        }
    }
    let dest: *mut Json = create(p, c"materialsLists".as_ptr().cast_mut(), null_mut::<i8>());
    setstr(dest, c"name".as_ptr().cast_mut(), name);
    setstr(
        dest,
        c"kind".as_ptr().cast_mut(),
        if !report.is_null() {
            c"report".as_ptr().cast_mut()
        } else {
            c"live".as_ptr().cast_mut()
        },
    );
    setstr(
        dest,
        c"scopeLabel".as_ptr().cast_mut(),
        text(src, c"scopeLabel".as_ptr().cast_mut()),
    );
    put(
        dest,
        c"scope".as_ptr().cast_mut(),
        copy(get(src, c"scope".as_ptr().cast_mut())),
    );
    if !get(src, c"spec".as_ptr().cast_mut()).is_null() {
        put(
            dest,
            c"spec".as_ptr().cast_mut(),
            copy(get(src, c"spec".as_ptr().cast_mut())),
        );
    }
    let mut now: _SYSTEMTIME = zeroed::<_SYSTEMTIME>();
    let mut timestamp: [i8; 48] = [0; 48];
    GetSystemTime(&raw mut now);
    snprintf(
        &raw mut timestamp as *mut i8,
        size_of::<[i8; 48]>(),
        c"%04u-%02u-%02uT%02u:%02u:%02u.%03uZ".as_ptr().cast_mut(),
        now.wYear as i32,
        now.wMonth as i32,
        now.wDay as i32,
        now.wHour as i32,
        now.wMinute as i32,
        now.wSecond as i32,
        now.wMilliseconds as i32,
    );
    setstr(
        dest,
        c"created".as_ptr().cast_mut(),
        &raw mut timestamp as *mut i8,
    );
    if !report.is_null() {
        let rows: *mut Json = get(report, c"rows".as_ptr().cast_mut());
        put(dest, c"rows".as_ptr().cast_mut(), node(ARRAY));
        {
            let mut i: i32 = 0;
            while i < count(rows) {
                save_line(
                    create(dest, c"rows".as_ptr().cast_mut(), null_mut::<i8>()),
                    at(rows, i),
                );
                i += 1;
            }
        }
    }
    return dest;
}

unsafe fn safe_code(code: *mut i8) -> bool {
    return ((*code as i32) != 0
        && strlen(code) < (MAX_PRICE_FIELD as usize)
        && !(strcmp(code, c"__proto__".as_ptr().cast_mut()) == 0)
        && !(strcmp(code, c"prototype".as_ptr().cast_mut()) == 0)
        && !(strcmp(code, c"constructor".as_ptr().cast_mut()) == 0));
}

unsafe fn master_key(r: *mut Json, buf: *mut i8) -> *mut i8 {
    if (*text(r, c"code".as_ptr().cast_mut())) != 0 {
        return text(r, c"code".as_ptr().cast_mut());
    }
    let mut s: *mut i8 = text(r, c"description".as_ptr().cast_mut());
    while isspace((*s as u8) as i32) != 0 {
        s = s.add(1);
    }
    let mut n: usize = strlen(s);
    while n != 0 && isspace((*s.offset((n - 1usize) as isize) as u8) as i32) != 0 {
        n -= 1;
    }
    if n == 0 || n >= ((MAX_PRICE_FIELD - 5) as usize) {
        return c"".as_ptr().cast_mut();
    }
    memcpy(
        buf as *mut c_void,
        c"desc:".as_ptr().cast_mut() as *mut c_void,
        5usize,
    );
    {
        let mut i: usize = 0usize;
        while i < n {
            (*buf.offset((i + 5usize) as isize)) =
                tolower((*s.offset(i as isize) as u8) as i32) as i8;
            i += 1;
        }
    }
    (*buf.offset((n + 5usize) as isize)) = 0 as i8;
    return buf;
}

#[no_mangle]
pub unsafe extern "C" fn transfer_costs(
    p: *mut Json,
    master: *mut Json,
    rows: *mut Json,
    to_master: bool,
) -> i32 {
    if master.is_null() || (*master).kind != OBJECT {
        return 0;
    }
    let mut applied: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(rows) {
            {
                let r: *mut Json = at(rows, i);
                let mut buf: [i8; 4096] = [0; 4096];
                let key: *mut i8 = master_key(r, &raw mut buf as *mut i8);
                if !safe_code(key) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut entry: *mut Json = get(master, key);
                if to_master {
                    if entry.is_null() && count(master) >= MAX_COST_ROWS {
                        return -1i32;
                    }
                    if entry.is_null() {
                        entry = ensure(master, key, OBJECT);
                    }
                    let mut keys: [*mut i8; 4] = [
                        c"description".as_ptr().cast_mut(),
                        c"unit".as_ptr().cast_mut(),
                        c"unitCost".as_ptr().cast_mut(),
                        c"labor".as_ptr().cast_mut(),
                    ];
                    move_fields(
                        entry,
                        r,
                        &raw mut keys as *mut *mut i8,
                        ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32),
                    );
                    move_fields(
                        entry,
                        r,
                        &raw mut info_keys as *mut *mut i8,
                        ((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32),
                    );
                    if num(r, c"equipment".as_ptr().cast_mut()) != 0.0 {
                        setnum(
                            entry,
                            c"equipment".as_ptr().cast_mut(),
                            num(r, c"equipment".as_ptr().cast_mut()),
                        );
                    }
                    if !get(r, c"reportIndex".as_ptr().cast_mut()).is_null()
                        || !get(r, c"manualIndex".as_ptr().cast_mut()).is_null()
                        || !get(
                            get(
                                get(p, c"costs".as_ptr().cast_mut()),
                                text(r, c"overrideKey".as_ptr().cast_mut()),
                            ),
                            c"markup".as_ptr().cast_mut(),
                        )
                        .is_null()
                    {
                        setnum(
                            entry,
                            c"markup".as_ptr().cast_mut(),
                            num(r, c"markup".as_ptr().cast_mut()),
                        );
                    }
                } else {
                    if !get(r, c"reportIndex".as_ptr().cast_mut()).is_null() {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    if entry.is_null() {
                        entry = get(master, text(r, c"masterKey".as_ptr().cast_mut()));
                    }
                    if entry.is_null() {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    let manual: bool = (get(r, c"manualIndex".as_ptr().cast_mut())
                        != (null_mut::<c_void>() as *mut Json));
                    let dest: *mut Json = if (manual as i32) != 0 {
                        at(
                            get(p, c"materialsListRows".as_ptr().cast_mut()),
                            clamp(
                                num(r, c"manualIndex".as_ptr().cast_mut()),
                                0.0f64,
                                MAX_COST_ROWS as f64,
                            ) as i32,
                        )
                    } else {
                        ensure(ensure(p, c"costs".as_ptr().cast_mut(), OBJECT), key, OBJECT)
                    };
                    if dest.is_null() {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    move_fields(
                        dest,
                        entry,
                        &raw mut number_keys as *mut *mut i8,
                        (if (manual as i32) != 0 {
                            (((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32) - 1)
                        } else {
                            ((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32)
                        }),
                    );
                    move_fields(
                        dest,
                        entry,
                        &raw mut info_keys as *mut *mut i8,
                        ((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32),
                    );
                    if (manual as i32) != 0 && !get(dest, c"sku".as_ptr().cast_mut()).is_null() {
                        if (*text(dest, c"code".as_ptr().cast_mut())) == 0 {
                            setstr(
                                dest,
                                c"code".as_ptr().cast_mut(),
                                text(dest, c"sku".as_ptr().cast_mut()),
                            );
                        }
                        unset(dest, c"sku".as_ptr().cast_mut());
                    }
                }
                applied += 1;
            }
            i += 1;
        }
    }
    return applied;
}

static mut price_columns: [*mut i8; 13] = unsafe {
    [
        c"code".as_ptr().cast_mut(),
        c"description".as_ptr().cast_mut(),
        c"unit".as_ptr().cast_mut(),
        c"unitCost".as_ptr().cast_mut(),
        c"labor".as_ptr().cast_mut(),
        c"equipment".as_ptr().cast_mut(),
        c"markup".as_ptr().cast_mut(),
        c"waste".as_ptr().cast_mut(),
        c"supplier".as_ptr().cast_mut(),
        c"manufacturer".as_ptr().cast_mut(),
        c"notes".as_ptr().cast_mut(),
        c"size".as_ptr().cast_mut(),
        c"sku".as_ptr().cast_mut(),
    ]
};
#[no_mangle]
pub unsafe extern "C" fn write_price_list(f: *mut c_void, prices: *mut Json) -> bool {
    if count(prices) > MAX_COST_ROWS {
        return false;
    }
    fputs(c"\xef\xbb\xbf".as_ptr().cast_mut(), f);
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 13]>() / size_of::<*mut i8>()) as i32)) {
            fprintf(
                f,
                c"%s%s".as_ptr().cast_mut(),
                if i != 0 {
                    c",".as_ptr().cast_mut()
                } else {
                    c"".as_ptr().cast_mut()
                },
                *(&raw mut price_columns as *mut *mut i8).offset(i as isize),
            );
            i += 1;
        }
    }
    fputs(c"\r\n".as_ptr().cast_mut(), f);
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(prices) {
            {
                let item: *mut Json = at(prices, i);
                if (*item).key.is_null() || !safe_code((*item).key) {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                csv_cell(f, (*item).key);
                {
                    let mut k: i32 = 1;
                    while (k < ((size_of::<[*mut i8; 13]>() / size_of::<*mut i8>()) as i32)) {
                        {
                            fputc(44, f);
                            let v: *mut Json = get(
                                item,
                                *(&raw mut price_columns as *mut *mut i8).offset(k as isize),
                            );
                            if !v.is_null() && (*v).kind == NUMBER {
                                fprintf(f, c"%.15g".as_ptr().cast_mut(), (*v).number);
                            } else {
                                csv_cell(f, str(v));
                            }
                        }
                        k += 1;
                    }
                }
                fputs(c"\r\n".as_ptr().cast_mut(), f);
            }
            i += 1;
        }
    }
    return ferror(f) == 0;
}

unsafe fn unit_name(value: *mut i8) -> *mut i8 {
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 10]>() / size_of::<*mut i8>()) as i32)) {
            if _stricmp(
                *(&raw mut cost_units as *mut *mut i8).offset(i as isize),
                value,
            ) == 0
            {
                return *(&raw mut cost_units as *mut *mut i8).offset(i as isize);
            }
            i += 1;
        }
    }
    static mut aliases: [[*mut i8; 2]; 17] = unsafe {
        [
            [c"each".as_ptr().cast_mut(), c"ea".as_ptr().cast_mut()],
            [c"pc".as_ptr().cast_mut(), c"ea".as_ptr().cast_mut()],
            [c"pcs".as_ptr().cast_mut(), c"ea".as_ptr().cast_mut()],
            [c"piece".as_ptr().cast_mut(), c"ea".as_ptr().cast_mut()],
            [c"sq ft".as_ptr().cast_mut(), c"sf".as_ptr().cast_mut()],
            [c"sqft".as_ptr().cast_mut(), c"sf".as_ptr().cast_mut()],
            [c"ft2".as_ptr().cast_mut(), c"sf".as_ptr().cast_mut()],
            [c"lin ft".as_ptr().cast_mut(), c"lf".as_ptr().cast_mut()],
            [c"ft".as_ptr().cast_mut(), c"lf".as_ptr().cast_mut()],
            [c"sq yd".as_ptr().cast_mut(), c"sy".as_ptr().cast_mut()],
            [c"cu yd".as_ptr().cast_mut(), c"cy".as_ptr().cast_mut()],
            [c"gallon".as_ptr().cast_mut(), c"gal".as_ptr().cast_mut()],
            [c"gallons".as_ptr().cast_mut(), c"gal".as_ptr().cast_mut()],
            [c"hour".as_ptr().cast_mut(), c"hr".as_ptr().cast_mut()],
            [c"hours".as_ptr().cast_mut(), c"hr".as_ptr().cast_mut()],
            [c"square".as_ptr().cast_mut(), c"sq".as_ptr().cast_mut()],
            [c"squares".as_ptr().cast_mut(), c"sq".as_ptr().cast_mut()],
        ]
    };
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[[*mut i8; 2]; 17]>() / size_of::<[*mut i8; 2]>()) as i32)) {
            if _stricmp(
                value,
                *((&raw mut aliases as *mut [*mut i8; 2]).offset(i as isize) as *mut *mut i8)
                    .offset(0isize),
            ) == 0
            {
                return *((&raw mut aliases as *mut [*mut i8; 2]).offset(i as isize)
                    as *mut *mut i8)
                    .offset(1isize);
            }
            i += 1;
        }
    }
    return null_mut::<i8>();
}

unsafe fn map_field(s: *mut i8) -> i32 {
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 13]>() / size_of::<*mut i8>()) as i32)) {
            if _stricmp(
                *(&raw mut price_columns as *mut *mut i8).offset(i as isize),
                s,
            ) == 0
            {
                return i;
            }
            i += 1;
        }
    }
    #[repr(C)]
    #[derive(Copy, Clone)]
    struct MaterialsListRecord420 {
        pub text: *mut i8,
        pub index: i32,
    }
    static mut alias: [MaterialsListRecord420; 23] = unsafe {
        [
            MaterialsListRecord420 {
                text: c"item code".as_ptr().cast_mut(),
                index: 0,
            },
            MaterialsListRecord420 {
                text: c"desc".as_ptr().cast_mut(),
                index: 1,
            },
            MaterialsListRecord420 {
                text: c"item".as_ptr().cast_mut(),
                index: 1,
            },
            MaterialsListRecord420 {
                text: c"name".as_ptr().cast_mut(),
                index: 1,
            },
            MaterialsListRecord420 {
                text: c"uom".as_ptr().cast_mut(),
                index: 2,
            },
            MaterialsListRecord420 {
                text: c"units".as_ptr().cast_mut(),
                index: 2,
            },
            MaterialsListRecord420 {
                text: c"unit cost".as_ptr().cast_mut(),
                index: 3,
            },
            MaterialsListRecord420 {
                text: c"price".as_ptr().cast_mut(),
                index: 3,
            },
            MaterialsListRecord420 {
                text: c"price/unit".as_ptr().cast_mut(),
                index: 3,
            },
            MaterialsListRecord420 {
                text: c"cost".as_ptr().cast_mut(),
                index: 3,
            },
            MaterialsListRecord420 {
                text: c"material".as_ptr().cast_mut(),
                index: 3,
            },
            MaterialsListRecord420 {
                text: c"labour".as_ptr().cast_mut(),
                index: 4,
            },
            MaterialsListRecord420 {
                text: c"labor/unit".as_ptr().cast_mut(),
                index: 4,
            },
            MaterialsListRecord420 {
                text: c"labor cost".as_ptr().cast_mut(),
                index: 4,
            },
            MaterialsListRecord420 {
                text: c"equipment cost".as_ptr().cast_mut(),
                index: 5,
            },
            MaterialsListRecord420 {
                text: c"markup %".as_ptr().cast_mut(),
                index: 6,
            },
            MaterialsListRecord420 {
                text: c"% markup".as_ptr().cast_mut(),
                index: 6,
            },
            MaterialsListRecord420 {
                text: c"waste %".as_ptr().cast_mut(),
                index: 7,
            },
            MaterialsListRecord420 {
                text: c"extra %".as_ptr().cast_mut(),
                index: 7,
            },
            MaterialsListRecord420 {
                text: c"vendor".as_ptr().cast_mut(),
                index: 8,
            },
            MaterialsListRecord420 {
                text: c"brand".as_ptr().cast_mut(),
                index: 9,
            },
            MaterialsListRecord420 {
                text: c"note".as_ptr().cast_mut(),
                index: 10,
            },
            MaterialsListRecord420 {
                text: c"comment".as_ptr().cast_mut(),
                index: 10,
            },
        ]
    };
    {
        let mut i: i32 = 0;
        while (i
            < ((size_of::<[MaterialsListRecord420; 23]>() / size_of::<MaterialsListRecord420>())
                as i32))
        {
            if _stricmp(
                (*(&raw mut alias as *mut MaterialsListRecord420).offset(i as isize)).text,
                s,
            ) == 0
            {
                return (*(&raw mut alias as *mut MaterialsListRecord420).offset(i as isize)).index;
            }
            i += 1;
        }
    }
    return -1i32;
}

unsafe fn clean_cell(mut s: *mut i8) -> *mut i8 {
    while isspace((*s as u8) as i32) != 0 {
        s = s.add(1);
    }
    let mut n: usize = strlen(s);
    while n != 0 && isspace((*s.offset((n - 1usize) as isize) as u8) as i32) != 0 {
        (*s.offset({
            let place = &raw mut n;
            *place -= 1;
            *place
        } as isize)) = 0 as i8;
    }
    return if (*s as i32) == 39
        && (*s.offset(1isize) as i32) != 0
        && !strchr(c"=+-@'\t\r".as_ptr().cast_mut(), *s.offset(1isize) as i32).is_null()
    {
        s.offset(1isize)
    } else {
        s
    };
}

/* Parse one record at a time. A newline within a quoted supplier or comment
is text. Unterminated records invalidate the entire import. */

#[no_mangle]
pub unsafe extern "C" fn read_price_list(f: *mut c_void, skipped: *mut i32) -> *mut Json {
    (*skipped) = 0;
    if fseek(f, 0, 2) != 0 {
        return null_mut::<Json>();
    }
    let n: i32 = ftell(f);
    if n <= 0 || n > 4 * 1024 * 1024 || fseek(f, 0, 0) != 0 {
        return null_mut::<Json>();
    }
    let data: *mut i8 = (resize(null_mut::<c_void>(), (n as usize) + 2usize) as *mut i8);
    if (fread(data as *mut c_void, 1usize, n as usize, f) != (n as usize)
        || !memchr(data as *mut c_void, 0, n as usize).is_null()
        || MultiByteToWideChar(65001u32, 8u32, data, n, null_mut::<u16>(), 0) == 0)
    {
        free(data as *mut c_void);
        return null_mut::<Json>();
    }
    (*data.offset(n as isize)) = 10 as i8;
    (*data.offset((n + 1) as isize)) = 0 as i8;
    let mut input: *mut i8 = data.offset(
        (if strncmp(data, c"\xef\xbb\xbf".as_ptr().cast_mut(), 3usize) == 0 {
            3
        } else {
            0
        }) as isize,
    );
    let mut delimiter: i8 = 44 as i8;
    let mut quoted: bool = false;
    {
        let mut s: *mut i8 = input;
        'cycle1: while (*s as i32) != 0 && (*s as i32) != 10 && (*s as i32) != 13 {
            {
                if (*s as i32) == 34 {
                    quoted = !quoted;
                }
                if !quoted && ((*s as i32) == 44 || (*s as i32) == 9 || (*s as i32) == 59) {
                    delimiter = *s;
                    break 'cycle1;
                }
            }
            s = s.add(1);
        }
    }
    let master: *mut Json = node(OBJECT);
    let mut first: bool = true;
    let mut map: [i32; 64] = [0; 64];
    {
        let mut k: i32 = 0;
        while (k < ((size_of::<[i32; 64]>() / size_of::<i32>()) as i32)) {
            (*(&raw mut map as *mut i32).offset(k as isize)) = if k < 5 {
                k
            } else {
                (if k == 5 {
                    6
                } else {
                    (if k == 6 {
                        7
                    } else {
                        (if k == 7 { 10 } else { (-1i32) })
                    })
                })
            };
            k += 1;
        }
    }
    let row: *mut i8 = data;
    'to_fail: {
        'cycle3: while (*input) != 0 {
            let mut cells: [*mut i8; 64] = [null_mut::<i8>(); 64];
            let mut write: *mut i8 = row;
            let mut cols: i32 = 0;
            let mut any: bool = false;
            'cycle4: loop {
                if (cols >= ((size_of::<[*mut i8; 64]>() / size_of::<*mut i8>()) as i32)) {
                    break 'to_fail;
                }
                let begin: *mut i8 = write;
                quoted = (*input as i32) == 34;
                if quoted {
                    input = input.add(1);
                }
                'cycle5: while (*input) != 0 {
                    if (quoted as i32) != 0 && (*input as i32) == 34 {
                        input = input.add(1);
                        if (*input as i32) != 34 {
                            quoted = false;
                            break 'cycle5;
                        }
                    } else if !quoted
                        && ((*input as i32) == 13
                            || (*input as i32) == 10
                            || (*input as i32) == (delimiter as i32))
                    {
                        break 'cycle5;
                    }
                    if write.offset_from(begin) >= ((MAX_PRICE_FIELD - 1) as isize) {
                        break 'to_fail;
                    }
                    (*{
                        let place = &raw mut write;
                        let old = *place;
                        *place = (*place).add(1);
                        old
                    }) = *{
                        let place = &raw mut input;
                        let old = *place;
                        *place = (*place).add(1);
                        old
                    };
                }
                if quoted {
                    break 'to_fail;
                }
                while (*input as i32) == 32 || ((*input as i32) == 9 && (delimiter as i32) != 9) {
                    input = input.add(1);
                }
                let end: i8 = *input;
                if end != 0 {
                    input = input.add(1);
                }
                (*{
                    let place = &raw mut write;
                    let old = *place;
                    *place = (*place).add(1);
                    old
                }) = 0 as i8;
                (*(&raw mut cells as *mut *mut i8).offset(cols as isize)) = clean_cell(begin);
                {
                    let place = &raw mut any;
                    *place = ((*place as i32)
                        | (((*(*(&raw mut cells as *mut *mut i8).offset({
                            let place = &raw mut cols;
                            let old = *place;
                            *place += 1;
                            old
                        }
                            as isize))
                        .offset(0isize) as i32)
                            != 0) as i32))
                        != 0;
                    *place
                };
                if (end as i32) == (delimiter as i32) {
                    {
                        continue 'cycle4;
                    }
                }
                if (end as i32) == 13 && (*input as i32) == 10 {
                    input = input.add(1);
                }
                if (end as i32) != 0 && (end as i32) != 10 && (end as i32) != 13 {
                    break 'to_fail;
                }
                break 'cycle4;
            }
            if !any {
                {
                    continue 'cycle3;
                }
            }
            if first {
                let mut header: bool = false;
                let mut sku: bool = false;
                {
                    let mut i: i32 = 0;
                    while i < cols {
                        {
                            let k: i32 =
                                map_field(*(&raw mut cells as *mut *mut i8).offset(i as isize));
                            {
                                let place = &raw mut header;
                                *place = ((*place as i32) | ((k == 0) as i32)) != 0;
                                *place
                            };
                            {
                                let place = &raw mut sku;
                                *place = ((*place as i32) | ((k == 12) as i32)) != 0;
                                *place
                            };
                        }
                        i += 1;
                    }
                }
                first = false;
                if (header as i32) != 0 || (sku as i32) != 0 {
                    {
                        let mut i: i32 = 0;
                        while (i < ((size_of::<[i32; 64]>() / size_of::<i32>()) as i32)) {
                            {
                                (*(&raw mut map as *mut i32).offset(i as isize)) = (if i < cols {
                                    map_field(*(&raw mut cells as *mut *mut i8).offset(i as isize))
                                } else {
                                    (-1i32)
                                });
                                if !header && (*(&raw mut map as *mut i32).offset(i as isize)) == 12
                                {
                                    (*(&raw mut map as *mut i32).offset(i as isize)) = 0;
                                }
                            }
                            i += 1;
                        }
                    }
                    {
                        continue 'cycle3;
                    }
                }
            }
            let mut code: *mut i8 = c"".as_ptr().cast_mut();
            let entry: *mut Json = node(OBJECT);
            let mut value: bool = false;
            {
                let mut i: i32 = 0;
                'cycle9: while i < cols {
                    {
                        let s: *mut i8 = *(&raw mut cells as *mut *mut i8).offset(i as isize);
                        let k: i32 = *(&raw mut map as *mut i32).offset(i as isize);
                        if (*s) == 0 || k < 0 {
                            {
                                i += 1;
                                continue 'cycle9;
                            }
                        }
                        let key: *mut i8 =
                            *(&raw mut price_columns as *mut *mut i8).offset(k as isize);
                        if k == 0 {
                            code = s;
                        } else if k == 2 {
                            let unit: *mut i8 = unit_name(s);
                            if !unit.is_null() {
                                setstr(entry, c"unit".as_ptr().cast_mut(), unit);
                            }
                        } else if k >= 3 && k <= 7 {
                            let mut out: *mut i8 = s;
                            {
                                let mut p: *mut i8 = s;
                                while (*p) != 0 {
                                    if strchr(c"$,% \t\r\n".as_ptr().cast_mut(), *p as i32)
                                        .is_null()
                                    {
                                        (*{
                                            let place = &raw mut out;
                                            let old = *place;
                                            *place = (*place).add(1);
                                            old
                                        }) = *p;
                                    }
                                    p = p.add(1);
                                }
                            }
                            (*out) = 0 as i8;
                            let number0: f64 = strtod(s, &raw mut out);
                            if (out != s
                                && (*out) == 0
                                && fpclassify(2, 1, -1i32, -2i32, 0, number0 as f64) <= 0)
                            {
                                setnum(entry, key, number0);
                                value = true;
                            }
                        } else {
                            setstr(entry, key, s);
                            {
                                let place = &raw mut value;
                                *place = ((*place as i32) | ((k != 1) as i32)) != 0;
                                *place
                            };
                        }
                    }
                    i += 1;
                }
            }
            if !safe_code(code) || !value {
                drop(entry);
                *skipped += 1;
                {
                    continue 'cycle3;
                }
            }
            if count(master) >= MAX_COST_ROWS && get(master, code).is_null() {
                drop(entry);
                break 'to_fail;
            }
            put(master, code, entry);
        }
        free(data as *mut c_void);
        return master;
    }
    free(data as *mut c_void);
    drop(master);
    return null_mut::<Json>();
}

unsafe fn display_unit(row: *mut Json, metric: bool, factor: *mut f64) -> *mut i8 {
    let s: *mut i8 = text(row, c"unit".as_ptr().cast_mut());
    #[repr(C)]
    #[derive(Copy, Clone)]
    struct MaterialsListRecord589 {
        pub unit: *mut i8,
        pub metric: *mut i8,
        pub scale: f64,
    }
    static mut map: [MaterialsListRecord589; 6] = unsafe {
        [
            MaterialsListRecord589 {
                unit: c"lf".as_ptr().cast_mut(),
                metric: c"m".as_ptr().cast_mut(),
                scale: 0.3048f64,
            },
            MaterialsListRecord589 {
                unit: c"sf".as_ptr().cast_mut(),
                metric: c"m\xc2\xb2".as_ptr().cast_mut(),
                scale: 0.09290304f64,
            },
            MaterialsListRecord589 {
                unit: c"sy".as_ptr().cast_mut(),
                metric: c"m\xc2\xb2".as_ptr().cast_mut(),
                scale: 0.83612736f64,
            },
            MaterialsListRecord589 {
                unit: c"cy".as_ptr().cast_mut(),
                metric: c"m\xc2\xb3".as_ptr().cast_mut(),
                scale: 0.764554858f64,
            },
            MaterialsListRecord589 {
                unit: c"gal".as_ptr().cast_mut(),
                metric: c"L".as_ptr().cast_mut(),
                scale: 3.785411784f64,
            },
            MaterialsListRecord589 {
                unit: c"lb".as_ptr().cast_mut(),
                metric: c"kg".as_ptr().cast_mut(),
                scale: 0.45359237f64,
            },
        ]
    };
    if metric {
        {
            let mut k: i32 = 0;
            while (k
                < ((size_of::<[MaterialsListRecord589; 6]>() / size_of::<MaterialsListRecord589>())
                    as i32))
            {
                if strcmp(
                    s,
                    (*(&raw mut map as *mut MaterialsListRecord589).offset(k as isize)).unit,
                ) == 0
                {
                    (*factor) =
                        (*(&raw mut map as *mut MaterialsListRecord589).offset(k as isize)).scale;
                    return (*(&raw mut map as *mut MaterialsListRecord589).offset(k as isize))
                        .metric;
                }
                k += 1;
            }
        }
    }
    (*factor) = 1.0f64;
    return s;
}

unsafe fn money_field(key: *mut i8) -> bool {
    return strcmp(key, c"subtotal".as_ptr().cast_mut()) == 0
        || strcmp(key, c"unitCost".as_ptr().cast_mut()) == 0
        || strcmp(key, c"equipment".as_ptr().cast_mut()) == 0
        || strcmp(key, c"labor".as_ptr().cast_mut()) == 0;
}

unsafe fn field_number(r: *mut Json, key: *mut i8, factor: f64) -> f64 {
    let n: f64 = num(r, key);
    if strcmp(key, c"extra".as_ptr().cast_mut()) == 0
        || strcmp(key, c"qty".as_ptr().cast_mut()) == 0
    {
        return n * factor;
    }
    return if (money_field(key) as i32) != 0 && !(strcmp(key, c"subtotal".as_ptr().cast_mut()) == 0)
    {
        (n / factor)
    } else {
        n
    };
}

unsafe fn cell_string(r: *mut Json, col: CostColumn, metric: bool, buf: *mut i8) -> *mut i8 {
    let mut factor: f64 = 0.0;
    let unit: *mut i8 = display_unit(r, metric, &raw mut factor);
    if strcmp(col.key, c"unit".as_ptr().cast_mut()) == 0 {
        return unit;
    }
    if !col.numeric {
        return item_text(r, col.key);
    }
    if (flag(r, c"_master".as_ptr().cast_mut()) as i32) != 0 && get(r, col.key).is_null() {
        return c"".as_ptr().cast_mut();
    }
    if strcmp(col.key, c"unitCost".as_ptr().cast_mut()) == 0
        && (flag(r, c"missing".as_ptr().cast_mut()) as i32) != 0
    {
        return c"Missing".as_ptr().cast_mut();
    }
    let x: f64 = field_number(r, col.key, factor);
    snprintf(
        buf,
        96usize,
        if (money_field(col.key) as i32) != 0 {
            c"$%.2f".as_ptr().cast_mut()
        } else {
            c"%.8g".as_ptr().cast_mut()
        },
        x,
    );
    return buf;
}

unsafe fn index_of(order: *mut i32, n: i32, key: *mut i8) -> i32 {
    {
        let mut i: i32 = 0;
        while i < n {
            if strcmp(
                (*(&raw mut columns as *mut CostColumn).offset(*order.offset(i as isize) as isize))
                    .id,
                key,
            ) == 0
            {
                return i + 1;
            }
            i += 1;
        }
    }
    return 0;
}

unsafe fn row_formula(order: *mut i32, n: i32, out: *mut i8) {
    let qty: i32 = index_of(order, n, c"qty".as_ptr().cast_mut());
    let price: i32 = index_of(order, n, c"unitCost".as_ptr().cast_mut());
    if qty == 0 || price == 0 {
        return;
    }
    let mut keys: [*mut i8; 4] = [
        c"extra".as_ptr().cast_mut(),
        c"markup".as_ptr().cast_mut(),
        c"labor".as_ptr().cast_mut(),
        c"equipment".as_ptr().cast_mut(),
    ];
    let mut ref_: [[i8; 32]; 4] = [[0; 32]; 4];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
            {
                let k: i32 = index_of(
                    order,
                    n,
                    *(&raw mut keys as *mut *mut i8).offset(i as isize),
                );
                if k != 0 {
                    snprintf(
                        (&raw mut ref_ as *mut [i8; 32]).offset(i as isize) as *mut i8,
                        32usize,
                        c"RC%d".as_ptr().cast_mut(),
                        k,
                    );
                } else {
                    strcpy(
                        (&raw mut ref_ as *mut [i8; 32]).offset(i as isize) as *mut i8,
                        c"0".as_ptr().cast_mut(),
                    );
                }
            }
            i += 1;
        }
    }
    snprintf(
        out,
        256usize,
        c"=(RC%d+%s)*(RC%d*(1+%s/100)+%s+%s)".as_ptr().cast_mut(),
        qty,
        (&raw mut ref_ as *mut [i8; 32]).offset(0isize) as *mut i8,
        price,
        (&raw mut ref_ as *mut [i8; 32]).offset(1isize) as *mut i8,
        (&raw mut ref_ as *mut [i8; 32]).offset(2isize) as *mut i8,
        (&raw mut ref_ as *mut [i8; 32]).offset(3isize) as *mut i8,
    );
}

unsafe fn summary_formula(
    order: *mut i32,
    n: i32,
    last: i32,
    k: i32,
    lines: i32,
    tax: f64,
    out: *mut i8,
) {
    if k == 5 {
        snprintf(
            out,
            512usize,
            c"=SUM(R[-%d]C:R[-1]C)".as_ptr().cast_mut(),
            lines,
        );
        return;
    }
    if k == 4 {
        snprintf(
            out,
            512usize,
            c"=R[-%d]C*%.10g/100".as_ptr().cast_mut(),
            lines,
            tax,
        );
        return;
    }
    let mut rates: [*mut i8; 4] = [
        c"unitCost".as_ptr().cast_mut(),
        c"markup".as_ptr().cast_mut(),
        c"labor".as_ptr().cast_mut(),
        c"equipment".as_ptr().cast_mut(),
    ];
    let qty: i32 = index_of(order, n, c"qty".as_ptr().cast_mut());
    let extra: i32 = index_of(order, n, c"extra".as_ptr().cast_mut());
    let rate: i32 = index_of(
        order,
        n,
        *(&raw mut rates as *mut *mut i8).offset(k as isize),
    );
    let price: i32 = index_of(order, n, c"unitCost".as_ptr().cast_mut());
    if qty == 0 || (price == 0 && k < 2) {
        return;
    }
    if rate == 0 || last < 2 {
        strcpy(out, c"=0".as_ptr().cast_mut());
        return;
    }
    let mut product: [i8; 96] = [0; 96];
    let mut rest: [i8; 192] = [0; 192];
    if k == 1 {
        snprintf(
            &raw mut product as *mut i8,
            size_of::<[i8; 96]>(),
            c"R2C%d:R%dC%d,".as_ptr().cast_mut(),
            price,
            last,
            price,
        );
    }
    if extra != 0 {
        snprintf(
            &raw mut rest as *mut i8,
            size_of::<[i8; 192]>(),
            c"+SUMPRODUCT(R2C%d:R%dC%d,%sR2C%d:R%dC%d)"
                .as_ptr()
                .cast_mut(),
            extra,
            last,
            extra,
            &raw mut product as *mut i8,
            rate,
            last,
            rate,
        );
    }
    snprintf(
        out,
        512usize,
        c"=(SUMPRODUCT(R2C%d:R%dC%d,%sR2C%d:R%dC%d)%s)%s"
            .as_ptr()
            .cast_mut(),
        qty,
        last,
        qty,
        &raw mut product as *mut i8,
        rate,
        last,
        rate,
        &raw mut rest as *mut i8,
        if k == 1 {
            c"/100".as_ptr().cast_mut()
        } else {
            c"".as_ptr().cast_mut()
        },
    );
}

static mut summary_keys: [*mut i8; 6] = unsafe {
    [
        c"material".as_ptr().cast_mut(),
        c"markupAmount".as_ptr().cast_mut(),
        c"laborAmount".as_ptr().cast_mut(),
        c"equipmentAmount".as_ptr().cast_mut(),
        c"tax".as_ptr().cast_mut(),
        c"total".as_ptr().cast_mut(),
    ]
};
static mut summary_labels: [*mut i8; 6] = unsafe {
    [
        c"Materials".as_ptr().cast_mut(),
        c"Markup".as_ptr().cast_mut(),
        c"Labor".as_ptr().cast_mut(),
        c"Equipment".as_ptr().cast_mut(),
        c"Tax on materials".as_ptr().cast_mut(),
        c"Grand total (USD)".as_ptr().cast_mut(),
    ]
};
#[repr(C)]
#[derive(Copy, Clone)]
struct ExportItem {
    pub row: *mut Json,
    pub group: i32,
    pub index: i32,
}
unsafe extern "C" fn compare_export(a0: *mut c_void, b0: *mut c_void) -> i32 {
    let a: *mut ExportItem = a0 as *mut ExportItem;
    let b: *mut ExportItem = b0 as *mut ExportItem;
    return if (*a).group == (*b).group {
        ((*a).index - (*b).index)
    } else {
        ((*a).group - (*b).group)
    };
}

unsafe fn export_items(rows: *mut Json, groups: bool) -> *mut ExportItem {
    if count(rows) == 0 {
        return null_mut::<ExportItem>();
    }
    let out: *mut ExportItem = (resize(
        null_mut::<c_void>(),
        ((count(rows) as usize) * size_of::<ExportItem>()),
    ) as *mut ExportItem);
    let seen: *mut Json = node(OBJECT);
    {
        let mut i: i32 = 0;
        while i < count(rows) {
            {
                let r: *mut Json = at(rows, i);
                let name: *mut i8 = text(r, c"category".as_ptr().cast_mut());
                if (groups as i32) != 0 && get(seen, name).is_null() {
                    setnum(seen, name, count(seen) as f64);
                }
                (*out.offset(i as isize)) = ExportItem {
                    row: r,
                    group: num(seen, name) as i32,
                    index: i,
                };
            }
            i += 1;
        }
    }
    if count(seen) > 1 {
        qsort(
            out as *mut c_void,
            count(rows) as usize,
            size_of::<ExportItem>(),
            compare_export as *mut c_void,
        );
    }
    drop(seen);
    return out;
}

unsafe fn cost_total(
    t: *mut TableWriter,
    label: i32,
    amount: i32,
    name: *mut i8,
    value: f64,
    formula: *mut i8,
) {
    {
        let mut i: i32 = 0;
        while i < (*t).count {
            {
                if i == amount {
                    table_number(t, value, true, formula);
                } else {
                    table_text(
                        t,
                        if i == label {
                            name
                        } else {
                            c"".as_ptr().cast_mut()
                        },
                    );
                }
            }
            i += 1;
        }
    }
    table_end_row(t);
}

unsafe fn include_summary(k: i32, order: *mut i32, n: i32, report: *mut Json) -> bool {
    if k == 3 {
        return index_of(order, n, c"equipment".as_ptr().cast_mut()) > 0;
    }
    if k == 4 {
        return num(report, c"taxRate".as_ptr().cast_mut()) > 0.0f64;
    }
    return true;
}

unsafe fn cost_summary_label(report: *mut Json, k: i32, rate: *mut i8) -> *mut i8 {
    if k != 4 {
        return *(&raw mut summary_labels as *mut *mut i8).offset(k as isize);
    }
    snprintf(
        rate,
        80usize,
        c"Sales tax (%g%% of materials)".as_ptr().cast_mut(),
        num(report, c"taxRate".as_ptr().cast_mut()),
    );
    return rate;
}

#[no_mangle]
pub unsafe extern "C" fn write_materials(
    f: *mut c_void,
    report: *mut Json,
    spec: *mut Json,
    title: *mut i8,
    format: *mut i8,
) -> bool {
    if f.is_null() || report.is_null() || (flag(report, c"limited".as_ptr().cast_mut()) as i32) != 0
    {
        return false;
    }
    let mut order: [i32; 19] = [0; 19];
    let mut widths: [i32; 19] = [0; 19];
    let n: i32 = shown_columns(spec, &raw mut order as *mut i32, true);
    let mut labels: [*mut i8; 19] = [null_mut::<i8>(); 19];
    {
        let mut i: i32 = 0;
        while i < n {
            {
                (*(&raw mut labels as *mut *mut i8).offset(i as isize)) = (*(&raw mut columns
                    as *mut CostColumn)
                    .offset(*(&raw mut order as *mut i32).offset(i as isize) as isize))
                .label;
                (*(&raw mut widths as *mut i32).offset(i as isize)) = (*(&raw mut columns
                    as *mut CostColumn)
                    .offset(*(&raw mut order as *mut i32).offset(i as isize) as isize))
                .width;
            }
            i += 1;
        }
    }
    let mut t: TableWriter = zeroed::<TableWriter>();
    start_table(
        &raw mut t,
        f,
        format,
        title,
        n,
        &raw mut labels as *mut *mut i8,
        &raw mut widths as *mut i32,
    );
    let rows: *mut Json = get(report, c"rows".as_ptr().cast_mut());
    let metric: bool = units(plan()) >= MM;
    let styled: bool = (t.excel as i32) != 0 || (t.html as i32) != 0;
    let groups: bool =
        (styled as i32) != 0 && (option(report, c"group".as_ptr().cast_mut(), true) as i32) != 0;
    let mut amount: i32 = index_of(&raw mut order as *mut i32, n, c"total".as_ptr().cast_mut()) - 1;
    let mut label: i32 = index_of(&raw mut order as *mut i32, n, c"item".as_ptr().cast_mut()) - 1;
    if amount < 0 {
        amount = n - 1;
    }
    if label < 0 || label == amount {
        label = 0;
    }
    let items: *mut ExportItem = export_items(rows, groups);
    let mut line: [i8; 256] = [0; 256];
    row_formula(&raw mut order as *mut i32, n, &raw mut line as *mut i8);
    let mut first: i32 = 0;
    let mut subtotal: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        while i < count(rows) {
            {
                let r: *mut Json = (*items.offset(i as isize)).row;
                let mut factor: f64 = 0.0;
                let unit: *mut i8 = display_unit(r, metric, &raw mut factor);
                let cat: *mut i8 = if (groups as i32) != 0 {
                    text(r, c"category".as_ptr().cast_mut())
                } else {
                    c"All items".as_ptr().cast_mut()
                };
                if (styled as i32) != 0 && i == first {
                    table_heading(&raw mut t, cat);
                }
                {
                    let mut j: i32 = 0;
                    while j < n {
                        {
                            let c: CostColumn = *(&raw mut columns as *mut CostColumn)
                                .offset(*(&raw mut order as *mut i32).offset(j as isize) as isize);
                            if c.numeric {
                                table_number(
                                    &raw mut t,
                                    field_number(r, c.key, factor),
                                    money_field(c.key),
                                    (if strcmp(c.id, c"total".as_ptr().cast_mut()) == 0 {
                                        (&raw mut line as *mut i8)
                                    } else {
                                        null_mut::<i8>()
                                    }),
                                );
                            } else {
                                table_text(
                                    &raw mut t,
                                    if strcmp(c.id, c"unit".as_ptr().cast_mut()) == 0 {
                                        unit
                                    } else {
                                        item_text(r, c.key)
                                    },
                                );
                            }
                        }
                        j += 1;
                    }
                }
                table_end_row(&raw mut t);
                subtotal += num(r, c"subtotal".as_ptr().cast_mut());
                if i + 1 == count(rows)
                    || (*items.offset(i as isize)).group != (*items.offset((i + 1) as isize)).group
                {
                    if (styled as i32) != 0
                        && index_of(&raw mut order as *mut i32, n, c"total".as_ptr().cast_mut())
                            != 0
                    {
                        let mut formula: [i8; 80] = [0; 80];
                        let mut caption: [i8; 512] = [0; 512];
                        snprintf(
                            &raw mut formula as *mut i8,
                            size_of::<[i8; 80]>(),
                            c"=SUM(R[-%d]C:R[-1]C)".as_ptr().cast_mut(),
                            (i + 1) - first,
                        );
                        snprintf(
                            &raw mut caption as *mut i8,
                            size_of::<[i8; 512]>(),
                            c"%s subtotal".as_ptr().cast_mut(),
                            cat,
                        );
                        cost_total(
                            &raw mut t,
                            label,
                            amount,
                            &raw mut caption as *mut i8,
                            subtotal,
                            &raw mut formula as *mut i8,
                        );
                    }
                    first = i + 1;
                    subtotal = 0.0f64;
                }
            }
            i += 1;
        }
    }
    free(items as *mut c_void);
    let last: i32 = t.row;
    let mut lines: i32 = 0;
    if n > 1 {
        {
            let mut i: i32 = 0;
            'cycle4: while (i < ((size_of::<[*mut i8; 6]>() / size_of::<*mut i8>()) as i32)) {
                {
                    if !include_summary(i, &raw mut order as *mut i32, n, report) {
                        {
                            i += 1;
                            continue 'cycle4;
                        }
                    }
                    let mut formula: [i8; 512] = [0; 512];
                    let mut rate: [i8; 80] = [0; 80];
                    summary_formula(
                        &raw mut order as *mut i32,
                        n,
                        last,
                        i,
                        {
                            let place = &raw mut lines;
                            let old = *place;
                            *place += 1;
                            old
                        },
                        num(report, c"taxRate".as_ptr().cast_mut()),
                        &raw mut formula as *mut i8,
                    );
                    cost_total(
                        &raw mut t,
                        label,
                        amount,
                        cost_summary_label(report, i, &raw mut rate as *mut i8),
                        num(
                            report,
                            *(&raw mut summary_keys as *mut *mut i8).offset(i as isize),
                        ),
                        &raw mut formula as *mut i8,
                    );
                }
                i += 1;
            }
        }
    }
    return end_table(
        &raw mut t,
        c"Quantities and prices are estimates. Review them before ordering."
            .as_ptr()
            .cast_mut(),
    );
}

unsafe fn printed_amount(lines: *mut Json, column: i32, label: *mut i8, total: f64) {
    let line: *mut Json = push(lines, node(ARRAY));
    let mut buf: [i8; 80] = [0; 80];
    snprintf(
        &raw mut buf as *mut i8,
        size_of::<[i8; 80]>(),
        c"$%.2f".as_ptr().cast_mut(),
        total,
    );
    push(line, string_value(label));
    while count(line) < column {
        push(line, string_value(c"".as_ptr().cast_mut()));
    }
    push(line, string_value(&raw mut buf as *mut i8));
}

unsafe fn print_materials(
    h: *mut c_void,
    report: *mut Json,
    spec: *mut Json,
    title: *mut u16,
) -> bool {
    if report.is_null() || (flag(report, c"limited".as_ptr().cast_mut()) as i32) != 0 {
        return false;
    }
    let headers: *mut Json = node(ARRAY);
    let lines: *mut Json = node(ARRAY);
    let rows: *mut Json = get(report, c"rows".as_ptr().cast_mut());
    let mut order: [i32; 19] = [0; 19];
    let n: i32 = shown_columns(spec, &raw mut order as *mut i32, true);
    {
        let mut i: i32 = 0;
        while i < n {
            push(
                headers,
                string_value(
                    (*(&raw mut columns as *mut CostColumn)
                        .offset(*(&raw mut order as *mut i32).offset(i as isize) as isize))
                    .label,
                ),
            );
            i += 1;
        }
    }
    let metric: bool = units(plan()) >= MM;
    let groups: bool = option(report, c"group".as_ptr().cast_mut(), true);
    let items: *mut ExportItem = export_items(rows, groups);
    let column: i32 = index_of(&raw mut order as *mut i32, n, c"total".as_ptr().cast_mut()) - 1;
    let mut subtotal: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        while i < count(rows) {
            {
                let line: *mut Json = push(lines, node(ARRAY));
                let row: *mut Json = (*items.offset(i as isize)).row;
                {
                    let mut j: i32 = 0;
                    while j < n {
                        {
                            let mut buf: [i8; 96] = [0; 96];
                            push(
                                line,
                                string_value(cell_string(
                                    row,
                                    *(&raw mut columns as *mut CostColumn)
                                        .offset(*(&raw mut order as *mut i32).offset(j as isize)
                                            as isize),
                                    metric,
                                    &raw mut buf as *mut i8,
                                )),
                            );
                        }
                        j += 1;
                    }
                }
                subtotal += num(row, c"subtotal".as_ptr().cast_mut());
                if column > 0
                    && (i + 1 == count(rows)
                        || (*items.offset(i as isize)).group
                            != (*items.offset((i + 1) as isize)).group)
                {
                    let mut label: [i8; 512] = [0; 512];
                    snprintf(
                        &raw mut label as *mut i8,
                        size_of::<[i8; 512]>(),
                        c"%s subtotal".as_ptr().cast_mut(),
                        if (groups as i32) != 0 {
                            text(row, c"category".as_ptr().cast_mut())
                        } else {
                            c"All items".as_ptr().cast_mut()
                        },
                    );
                    printed_amount(lines, column, &raw mut label as *mut i8, subtotal);
                    subtotal = 0.0f64;
                }
            }
            i += 1;
        }
    }
    free(items as *mut c_void);
    if n > 1 {
        {
            let mut i: i32 = 0;
            'cycle4: while (i < ((size_of::<[*mut i8; 6]>() / size_of::<*mut i8>()) as i32)) {
                {
                    if !include_summary(i, &raw mut order as *mut i32, n, report) {
                        {
                            i += 1;
                            continue 'cycle4;
                        }
                    }
                    let mut rate: [i8; 80] = [0; 80];
                    printed_amount(
                        lines,
                        if column < 1 { (n - 1) } else { column },
                        cost_summary_label(report, i, &raw mut rate as *mut i8),
                        num(
                            report,
                            *(&raw mut summary_keys as *mut *mut i8).offset(i as isize),
                        ),
                    );
                }
                i += 1;
            }
        }
    }
    let ok: bool = print_table(h, title, headers, lines);
    drop(headers);
    drop(lines);
    return ok;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct ListEditor {
    pub src: *mut Json,
    pub raw: *mut Json,
    pub shown: *mut Json,
    pub master_spec: *mut Json,
    pub order: [i32; 19],
    pub n: i32,
    pub initial: i32,
    pub master: bool,
    pub reverse: bool,
    pub sum: bool,
    pub group: bool,
    pub updating: bool,
    pub sort: *mut i8,
    pub query: [i8; 1024],
    pub font: *mut c_void,
    pub frame: DialogLayout,
    pub edit: *mut c_void,
    pub row: i32,
    pub column: i32,
    pub original_choice: i32,
    pub show: i32,
    pub combo: bool,
    pub original: [u16; 4096],
    pub plan: *mut Json,
    pub revision: u64,
    pub prices: u64,
}
unsafe fn saved_list(e: *mut ListEditor) -> *mut Json {
    return (if (*id((*e).src) as i32) != 0 {
        find_id(
            get(plan(), c"materialsLists".as_ptr().cast_mut()),
            id((*e).src),
        )
    } else {
        null_mut::<Json>()
    });
}

unsafe fn commit_list(e: *mut ListEditor) {
    changed(true);
    let saved: *mut Json = saved_list(e);
    if !saved.is_null() {
        drop((*e).src);
        (*e).src = copy(saved);
    } else if (*id((*e).src)) != 0 {
        drop((*e).src);
        (*e).src = list_source(ESTIMATE);
    }
}

unsafe fn active_spec(e: *mut ListEditor) -> *mut Json {
    let spec: *mut Json = if ((*e).master as i32) != 0 {
        (*e).master_spec
    } else {
        get((*e).src, c"spec".as_ptr().cast_mut())
    };
    return if !spec.is_null() && (*spec).kind == OBJECT {
        spec
    } else {
        null_mut::<Json>()
    };
}

unsafe fn save_prices(h: *mut c_void, prices: *mut Json) -> bool {
    let prefs: *mut Json = app.prefs;
    let old: *mut Json = get(prefs, c"estimatingMasterList".as_ptr().cast_mut());
    let bytes: *mut i8 = encode(prices);
    let fits: bool = (!bytes.is_null()
        && strlen(bytes) <= ((768 * 1024) as usize)
        && count(prices) <= MAX_COST_ROWS);
    free(bytes as *mut c_void);
    if (fits as i32) != 0 && !prefs.is_null() {
        let before: *mut Json = copy(old);
        put(prefs, c"estimatingMasterList".as_ptr().cast_mut(), prices);
        if preferences_save() {
            drop(before);
            browser_refresh(P_ESTIMATE, true);
            let mut kinds: [i32; 2] = [ESTIMATE, COST_MASTER];
            {
                let mut i: i32 = 0;
                while (i < ((size_of::<[i32; 2]>() / size_of::<i32>()) as i32)) {
                    {
                        let other: *mut c_void =
                            workspace_find(*(&raw mut kinds as *mut i32).offset(i as isize));
                        if !other.is_null() && other != h {
                            PostMessageW(other, (32768 + 50) as u32, 0u64, 0i64);
                        }
                    }
                    i += 1;
                }
            }
            return true;
        }
        if !before.is_null() {
            put(prefs, c"estimatingMasterList".as_ptr().cast_mut(), before);
        } else {
            unset(prefs, c"estimatingMasterList".as_ptr().cast_mut());
        }
    } else {
        drop(prices);
    }
    native_prompt(h, wide_ptr!("The master list could not be saved. Check the settings folder and the limits of 4,096 prices and 768 KB."), wide_ptr!("Master List"),  48u32 );
    return false;
}

unsafe fn draft_prices() -> *mut Json {
    let prices: *mut Json = get(app.prefs, c"estimatingMasterList".as_ptr().cast_mut());
    return if !prices.is_null() && (*prices).kind == OBJECT {
        copy(prices)
    } else {
        node(OBJECT)
    };
}

unsafe extern "C" fn master_order(left: *mut c_void, right: *mut c_void) -> i32 {
    let a: *mut Json = *(left as *mut *mut Json);
    let b: *mut Json = *(right as *mut *mut Json);
    let use_: i32 = (flag(b, c"_used".as_ptr().cast_mut()) as i32)
        - (flag(a, c"_used".as_ptr().cast_mut()) as i32);
    return if use_ != 0 {
        use_
    } else {
        _stricmp(
            text(a, c"code".as_ptr().cast_mut()),
            text(b, c"code".as_ptr().cast_mut()),
        )
    };
}

unsafe fn master_table(show: i32) -> *mut Json {
    let raw: *mut Json = catalog_estimate(plan());
    let rows: *mut Json = get(raw, c"rows".as_ptr().cast_mut());
    let book: *mut Json = get(app.prefs, c"estimatingMasterList".as_ptr().cast_mut());
    let built: *mut Json = get(app.lib.data, c"prices".as_ptr().cast_mut());
    {
        let mut i: i32 = count(rows) - 1;
        'cycle1: while i >= 0 {
            {
                let r: *mut Json = at(rows, i);
                if show == 1 && get(book, (*r).key).is_null() {
                    remove_at(rows, i);
                    {
                        i -= 1;
                        continue 'cycle1;
                    }
                }
                setbool(r, c"_used".as_ptr().cast_mut(), true);
                unset(r, c"qty".as_ptr().cast_mut());
                unset(r, c"extra".as_ptr().cast_mut());
                unset(r, c"floor".as_ptr().cast_mut());
                unset(r, c"equipment".as_ptr().cast_mut());
                unset(r, c"markup".as_ptr().cast_mut());
                unset(r, c"supplier".as_ptr().cast_mut());
                unset(r, c"manufacturer".as_ptr().cast_mut());
                unset(r, c"notes".as_ptr().cast_mut());
                unset(r, c"size".as_ptr().cast_mut());
                unset(r, c"sku".as_ptr().cast_mut());
            }
            i -= 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(built) {
            {
                let item: *mut Json = at(built, i);
                let code: *mut i8 = text(item, c"code".as_ptr().cast_mut());
                if !safe_code(code)
                    || !get(rows, code).is_null()
                    || (show != 2 && get(book, code).is_null())
                {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let r: *mut Json = ensure(rows, code, OBJECT);
                setstr(
                    r,
                    c"description".as_ptr().cast_mut(),
                    text(item, c"description".as_ptr().cast_mut()),
                );
                setstr(
                    r,
                    c"unit".as_ptr().cast_mut(),
                    text(item, c"unit".as_ptr().cast_mut()),
                );
                move_fields(
                    r,
                    item,
                    &raw mut number_keys as *mut *mut i8,
                    ((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32),
                );
                setstr(
                    r,
                    c"source".as_ptr().cast_mut(),
                    c"Built-in".as_ptr().cast_mut(),
                );
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle3: while i < count(book) {
            {
                let item: *mut Json = at(book, i);
                if (*item).key.is_null() || !safe_code((*item).key) || (*item).kind != OBJECT {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                let r: *mut Json = ensure(rows, (*item).key, OBJECT);
                if !flag(r, c"_used".as_ptr().cast_mut())
                    && (*text(item, c"unit".as_ptr().cast_mut()) as i32) != 0
                {
                    setstr(
                        r,
                        c"unit".as_ptr().cast_mut(),
                        text(item, c"unit".as_ptr().cast_mut()),
                    );
                }
                if (*text(item, c"description".as_ptr().cast_mut())) != 0 {
                    setstr(
                        r,
                        c"description".as_ptr().cast_mut(),
                        text(item, c"description".as_ptr().cast_mut()),
                    );
                }
                move_fields(
                    r,
                    item,
                    &raw mut number_keys as *mut *mut i8,
                    ((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32),
                );
                move_fields(
                    r,
                    item,
                    &raw mut info_keys as *mut *mut i8,
                    ((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32),
                );
                if !get(item, c"unitCost".as_ptr().cast_mut()).is_null() {
                    setstr(
                        r,
                        c"source".as_ptr().cast_mut(),
                        c"Master".as_ptr().cast_mut(),
                    );
                    unset(r, c"missing".as_ptr().cast_mut());
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < count(rows) {
            {
                let r: *mut Json = at(rows, i);
                let local: *mut Json = get(get(plan(), c"costs".as_ptr().cast_mut()), (*r).key);
                setbool(r, c"_master".as_ptr().cast_mut(), true);
                setstr(r, c"code".as_ptr().cast_mut(), (*r).key);
                if (*text(r, c"description".as_ptr().cast_mut())) == 0 {
                    setstr(r, c"description".as_ptr().cast_mut(), (*r).key);
                }
                if (*text(r, c"unit".as_ptr().cast_mut())) == 0 {
                    setstr(r, c"unit".as_ptr().cast_mut(), c"ea".as_ptr().cast_mut());
                }
                if (*text(r, c"source".as_ptr().cast_mut())) == 0 {
                    setstr(
                        r,
                        c"source".as_ptr().cast_mut(),
                        c"Missing".as_ptr().cast_mut(),
                    );
                    setbool(r, c"missing".as_ptr().cast_mut(), true);
                }
                let mut source: [i8; 128] = [0; 128];
                let own: bool = (get(local, c"unitCost".as_ptr().cast_mut())
                    != (null_mut::<c_void>() as *mut Json));
                snprintf(
                    &raw mut source as *mut i8,
                    size_of::<[i8; 128]>(),
                    c"%s%s".as_ptr().cast_mut(),
                    text(r, c"source".as_ptr().cast_mut()),
                    if (own as i32) != 0 {
                        c" + plan".as_ptr().cast_mut()
                    } else {
                        c"".as_ptr().cast_mut()
                    },
                );
                setstr(
                    r,
                    c"category".as_ptr().cast_mut(),
                    &raw mut source as *mut i8,
                );
                if own {
                    setnum(
                        r,
                        c"_planPrice".as_ptr().cast_mut(),
                        num(local, c"unitCost".as_ptr().cast_mut()),
                    );
                }
            }
            i += 1;
        }
    }
    if count(rows) > 1 {
        qsort(
            (*rows).child as *mut c_void,
            count(rows) as usize,
            size_of::<*mut Json>(),
            master_order as *mut c_void,
        );
    }
    return raw;
}

unsafe fn edit_defaults(h: *mut c_void, e: *mut ListEditor) {
    let s: *mut Json = get(plan(), c"estimateSettings".as_ptr().cast_mut());
    let draft: *mut Json = if !s.is_null() && (*s).kind == OBJECT {
        copy(s)
    } else {
        node(OBJECT)
    };
    let mut fields: [Setting; 6] = [
        Setting {
            page: wide_ptr!("Estimating"),
            path: c"markup".as_ptr().cast_mut(),
            label: wide_ptr!("Markup (%)"),
            type_: REAL_VALUE,
            initial: 0.0f64,
            min: -100i32 as f64,
            max: 1000.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Estimating"),
            path: c"taxRate".as_ptr().cast_mut(),
            label: wide_ptr!("Material tax (%)"),
            type_: REAL_VALUE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 100.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Estimating"),
            path: c"flooringWaste".as_ptr().cast_mut(),
            label: wide_ptr!("Floor waste (%)"),
            type_: REAL_VALUE,
            initial: 10.0f64,
            min: 0.0f64,
            max: 100.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Estimating"),
            path: c"paintCoverage".as_ptr().cast_mut(),
            label: wide_ptr!("Paint coverage (sq ft/gal)"),
            type_: REAL_VALUE,
            initial: 350.0f64,
            min: 50.0f64,
            max: 2000.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Estimating"),
            path: c"paintCoats".as_ptr().cast_mut(),
            label: wide_ptr!("Paint coats"),
            type_: INTEGER,
            initial: 2.0f64,
            min: 1.0f64,
            max: 6.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Estimating"),
            path: c"primer".as_ptr().cast_mut(),
            label: wide_ptr!("Include drywall primer"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..zeroed()
        },
    ];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Estimating Defaults"),
        target: draft,
        fields: &raw mut fields as *mut Setting,
        count: ((size_of::<[Setting; 6]>() / size_of::<Setting>()) as i32),
        owner: h,
        ..zeroed()
    };
    if inspect_settings(&raw mut ui) {
        put(plan(), c"estimateSettings".as_ptr().cast_mut(), draft);
        if !e.is_null() {
            commit_list(e);
        } else {
            changed(true);
        }
    } else {
        drop(draft);
    }
}

#[no_mangle]
pub unsafe extern "C" fn estimate_defaults() {
    edit_defaults(app.main, null_mut::<ListEditor>());
}

unsafe fn raw_row(h: *mut c_void, e: *mut ListEditor, mut i: i32) -> *mut Json {
    if i < 0 {
        i = (SendMessageW(
            GetDlgItem(h, 10),
            (4096 + 12) as u32,
            -1i32 as u64,
            (((((((2u64 & 65535u64) as u16) as u32) | ((((0u64 & 65535u64) as u16) as u32) << 16))
                as i32) as u32) as i64),
        ) as i32);
    }
    let r: *mut Json = at(get((*e).shown, c"rows".as_ptr().cast_mut()), i);
    return (if !r.is_null() {
        at(
            get((*e).raw, c"rows".as_ptr().cast_mut()),
            num(r, c"rowIndex".as_ptr().cast_mut()) as i32,
        )
    } else {
        null_mut::<Json>()
    });
}

unsafe fn edit_cost(h: *mut c_void, e: *mut ListEditor, add: bool) {
    let r: *mut Json = (if (add as i32) != 0 {
        null_mut::<Json>()
    } else {
        raw_row(h, e, -1i32)
    });
    if r.is_null() && !add {
        return;
    }
    let report: bool = !(*e).master
        && (is(
            (*e).src,
            c"kind".as_ptr().cast_mut(),
            c"report".as_ptr().cast_mut(),
        ) as i32)
            != 0;
    let manual: bool = !(*e).master
        && !report
        && ((add as i32) != 0 || !get(r, c"manualIndex".as_ptr().cast_mut()).is_null());
    if (add as i32) != 0
        && (manual as i32) != 0
        && ((is(
            get((*e).src, c"scope".as_ptr().cast_mut()),
            c"kind".as_ptr().cast_mut(),
            c"room".as_ptr().cast_mut(),
        ) as i32)
            != 0
            || (is(
                get((*e).src, c"scope".as_ptr().cast_mut()),
                c"kind".as_ptr().cast_mut(),
                c"selection".as_ptr().cast_mut(),
            ) as i32)
                != 0)
    {
        native_prompt(h, wide_ptr!("Manual items belong to a floor, the whole plan, or a saved report. Generate a report to add a row to this selection."), wide_ptr!("Materials"),  64u32 );
        return;
    }
    let pricebook: *mut Json = get(app.prefs, c"estimatingMasterList".as_ptr().cast_mut());
    let owner: *mut Json = if (report as i32) != 0 {
        saved_list(e)
    } else {
        plan()
    };
    let collection: *mut i8 = if (report as i32) != 0 {
        c"rows".as_ptr().cast_mut()
    } else {
        c"materialsListRows".as_ptr().cast_mut()
    };
    let typed: *mut Json = get(owner, collection);
    let index: i32 = clamp(
        num(
            r,
            if (report as i32) != 0 {
                c"reportIndex".as_ptr().cast_mut()
            } else {
                c"manualIndex".as_ptr().cast_mut()
            },
        ),
        0.0f64,
        MAX_COST_ROWS as f64,
    ) as i32;
    let old: *mut Json = (if (add as i32) != 0 {
        null_mut::<Json>()
    } else {
        (if (report as i32) != 0 || (manual as i32) != 0 {
            at(typed, index)
        } else {
            get(
                if ((*e).master as i32) != 0 {
                    pricebook
                } else {
                    get(plan(), c"costs".as_ptr().cast_mut())
                },
                text(r, c"code".as_ptr().cast_mut()),
            )
        })
    });
    if ((report as i32) != 0 || (manual as i32) != 0)
        && (owner.is_null() || ((add as i32) != 0 && count(typed) >= MAX_COST_ROWS))
    {
        return;
    }
    let draft: *mut Json = if !old.is_null() && (*old).kind == OBJECT {
        copy(old)
    } else {
        node(OBJECT)
    };
    let defaults: *mut Json = if !r.is_null() { copy(r) } else { node(OBJECT) };
    if add {
        setstr(
            draft,
            c"unit".as_ptr().cast_mut(),
            c"ea".as_ptr().cast_mut(),
        );
        if !(*e).master {
            setstr(
                draft,
                c"category".as_ptr().cast_mut(),
                c"General".as_ptr().cast_mut(),
            );
            setnum(draft, c"qty".as_ptr().cast_mut(), 1.0f64);
            setnum(
                draft,
                c"markup".as_ptr().cast_mut(),
                num(
                    get(plan(), c"estimateSettings".as_ptr().cast_mut()),
                    c"markup".as_ptr().cast_mut(),
                ),
            );
            if (manual as i32) != 0
                && (is(
                    get((*e).src, c"scope".as_ptr().cast_mut()),
                    c"kind".as_ptr().cast_mut(),
                    c"level".as_ptr().cast_mut(),
                ) as i32)
                    != 0
            {
                setstr(
                    draft,
                    c"levelId".as_ptr().cast_mut(),
                    text(
                        get((*e).src, c"scope".as_ptr().cast_mut()),
                        c"levelId".as_ptr().cast_mut(),
                    ),
                );
            }
        }
    }
    let live: bool = !(*e).master && !report && !manual;
    if live {
        setstr(
            defaults,
            c"descriptionEdit".as_ptr().cast_mut(),
            text(r, c"description".as_ptr().cast_mut()),
        );
        setstr(
            defaults,
            c"sku".as_ptr().cast_mut(),
            item_text(r, c"code".as_ptr().cast_mut()),
        );
    }
    let name: *mut i8 = if (report as i32) != 0 {
        c"item".as_ptr().cast_mut()
    } else {
        (if (live as i32) != 0 {
            c"descriptionEdit".as_ptr().cast_mut()
        } else {
            c"description".as_ptr().cast_mut()
        })
    };
    let levels: *mut Json = node(ARRAY);
    let floors: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
    setstr(
        list_row(levels, c"All floors".as_ptr().cast_mut(), null_mut::<i8>()),
        c"id".as_ptr().cast_mut(),
        c"".as_ptr().cast_mut(),
    );
    {
        let mut j: i32 = 0;
        while j < count(floors) {
            push(levels, copy(at(floors, j)));
            j += 1;
        }
    }
    let mut fields: [Setting; 24] = [zeroed::<Setting>(); 24];
    let mut n: i32 = 0;
    (*(&raw mut fields as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Item"),
        path: name,
        label: wide_ptr!("Description"),
        type_: LABEL,
        ..zeroed()
    };
    (*(&raw mut fields as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Item"),
        path: if (live as i32) != 0 {
            c"sku".as_ptr().cast_mut()
        } else {
            c"code".as_ptr().cast_mut()
        },
        label: wide_ptr!("Code"),
        type_: if ((*e).master as i32) != 0 && !add {
            READ_FIELD
        } else {
            LABEL
        },
        ..zeroed()
    };
    if !(*e).master {
        (*(&raw mut fields as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Item"),
            path: c"category".as_ptr().cast_mut(),
            label: wide_ptr!("Category"),
            type_: LABEL,
            ..zeroed()
        };
        (*(&raw mut fields as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Item"),
            path: c"subcategory".as_ptr().cast_mut(),
            label: wide_ptr!("Subcategory"),
            type_: LABEL,
            ..zeroed()
        };
        (*(&raw mut fields as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Item"),
            path: c"label".as_ptr().cast_mut(),
            label: wide_ptr!("Plan label"),
            type_: LABEL,
            ..zeroed()
        };
        if manual {
            (*(&raw mut fields as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("Item"),
                path: c"levelId".as_ptr().cast_mut(),
                label: wide_ptr!("Floor"),
                type_: CHOICE,
                initial: 0.0f64,
                min: 0.0f64,
                max: 0.0f64,
                options: null_mut::<i8>(),
                items: levels,
            };
        }
        if report {
            (*(&raw mut fields as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("Item"),
                path: c"floor".as_ptr().cast_mut(),
                label: wide_ptr!("Floor"),
                type_: LABEL,
                ..zeroed()
            };
        }
        (*(&raw mut fields as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Item"),
            path: c"qty".as_ptr().cast_mut(),
            label: wide_ptr!("Count"),
            type_: if (live as i32) != 0 {
                READ_FIELD
            } else {
                REAL_VALUE
            },
            initial: 0.0f64,
            min: 0.0f64,
            max: 10000000.0f64,
            ..zeroed()
        };
        (*(&raw mut fields as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Item"),
            path: c"extra".as_ptr().cast_mut(),
            label: wide_ptr!("Extra"),
            type_: REAL_VALUE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 10000000.0f64,
            ..zeroed()
        };
    }
    (*(&raw mut fields as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Item"),
        path: c"unit".as_ptr().cast_mut(),
        label: wide_ptr!("Pricing unit"),
        type_: if (live as i32) != 0 {
            READ_FIELD
        } else {
            CHOICE
        },
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: (if (live as i32) != 0 {
            null_mut::<i8>()
        } else {
            c"ea|lf|sf|sy|cy|bf|sq|gal|lb|hr".as_ptr().cast_mut()
        }),
        ..zeroed()
    };
    (*(&raw mut fields as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Costs"),
        path: c"unitCost".as_ptr().cast_mut(),
        label: wide_ptr!("Price per pricing unit"),
        type_: REAL_VALUE,
        initial: 0.0f64,
        min: 0.0f64,
        max: 10000000.0f64,
        ..zeroed()
    };
    (*(&raw mut fields as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Costs"),
        path: c"markup".as_ptr().cast_mut(),
        label: wide_ptr!("Markup (%)"),
        type_: REAL_VALUE,
        initial: 0.0f64,
        min: -100i32 as f64,
        max: 1000.0f64,
        ..zeroed()
    };
    (*(&raw mut fields as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Costs"),
        path: c"labor".as_ptr().cast_mut(),
        label: wide_ptr!("Labor per pricing unit"),
        type_: REAL_VALUE,
        initial: 0.0f64,
        min: 0.0f64,
        max: 10000000.0f64,
        ..zeroed()
    };
    (*(&raw mut fields as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Costs"),
        path: c"equipment".as_ptr().cast_mut(),
        label: wide_ptr!("Equipment per pricing unit"),
        type_: REAL_VALUE,
        initial: 0.0f64,
        min: 0.0f64,
        max: 10000000.0f64,
        ..zeroed()
    };
    if (live as i32) != 0 || ((*e).master as i32) != 0 {
        (*(&raw mut fields as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Costs"),
            path: c"waste".as_ptr().cast_mut(),
            label: wide_ptr!("Waste (%)"),
            type_: REAL_VALUE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 1000.0f64,
            ..zeroed()
        };
    }
    if live {
        (*(&raw mut fields as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Costs"),
            path: c"source".as_ptr().cast_mut(),
            label: wide_ptr!("Price source"),
            type_: READ_FIELD,
            ..zeroed()
        };
    }
    (*(&raw mut fields as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Supplier"),
        path: c"supplier".as_ptr().cast_mut(),
        label: wide_ptr!("Supplier"),
        type_: LABEL,
        ..zeroed()
    };
    (*(&raw mut fields as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Supplier"),
        path: c"manufacturer".as_ptr().cast_mut(),
        label: wide_ptr!("Manufacturer"),
        type_: LABEL,
        ..zeroed()
    };
    (*(&raw mut fields as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Supplier"),
        path: c"size".as_ptr().cast_mut(),
        label: wide_ptr!("Size"),
        type_: LABEL,
        ..zeroed()
    };
    (*(&raw mut fields as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Supplier"),
        path: c"notes".as_ptr().cast_mut(),
        label: wide_ptr!("Comment"),
        type_: LABEL,
        ..zeroed()
    };
    if (*e).master {
        (*(&raw mut fields as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Supplier"),
            path: c"sku".as_ptr().cast_mut(),
            label: wide_ptr!("Supplier SKU"),
            type_: LABEL,
            ..zeroed()
        };
    }
    let mut ui: Inspector = Inspector {
        title: if ((*e).master as i32) != 0 {
            wide_ptr!("Master Price")
        } else {
            (if (report as i32) != 0 {
                wide_ptr!("Report Item")
            } else {
                (if (manual as i32) != 0 {
                    wide_ptr!("Manual Item")
                } else {
                    wide_ptr!("Plan Item Costs")
                })
            })
        },
        target: draft,
        fields: &raw mut fields as *mut Setting,
        count: n,
        owner: h,
        defaults: defaults,
        ..zeroed()
    };
    'cycle2: while inspect_settings(&raw mut ui) {
        if (((manual as i32) != 0 || (report as i32) != 0)
            && ((*text(draft, name)) == 0 || num(draft, c"qty".as_ptr().cast_mut()) < 0.0f64))
        {
            native_prompt(
                h,
                wide_ptr!("Enter an item description and a valid count."),
                ui.title,
                48u32,
            );
            {
                continue 'cycle2;
            }
        }
        if (*e).master {
            let code: *mut i8 = if (add as i32) != 0 {
                text(draft, c"code".as_ptr().cast_mut())
            } else {
                text(r, c"code".as_ptr().cast_mut())
            };
            if !safe_code(code) || ((add as i32) != 0 && !get(pricebook, code).is_null()) {
                native_prompt(h, wide_ptr!("Enter a unique item code."), ui.title, 48u32);
                {
                    continue 'cycle2;
                }
            }
            let prices: *mut Json = draft_prices();
            let dest: *mut Json = put(prices, code, copy(draft));
            unset(dest, c"code".as_ptr().cast_mut());
            if (*text(dest, c"description".as_ptr().cast_mut())) == 0 {
                setstr(
                    dest,
                    c"description".as_ptr().cast_mut(),
                    text(defaults, c"description".as_ptr().cast_mut()),
                );
            }
            if (*text(dest, c"unit".as_ptr().cast_mut())) == 0 {
                setstr(
                    dest,
                    c"unit".as_ptr().cast_mut(),
                    text(defaults, c"unit".as_ptr().cast_mut()),
                );
            }
            save_prices(h, prices);
        } else if (manual as i32) != 0 || (report as i32) != 0 {
            let dest: *mut Json = (if (add as i32) != 0 {
                create(owner, collection, null_mut::<i8>())
            } else {
                old
            });
            merge_fields(dest, draft);
            if (manual as i32) != 0 && (*text(dest, c"levelId".as_ptr().cast_mut())) == 0 {
                unset(dest, c"levelId".as_ptr().cast_mut());
            }
            commit_list(e);
        } else {
            let costs: *mut Json = ensure(plan(), c"costs".as_ptr().cast_mut(), OBJECT);
            if count(draft) != 0 {
                put(costs, text(r, c"code".as_ptr().cast_mut()), copy(draft));
            }
            commit_list(e);
        }
        break 'cycle2;
    }
    drop(levels);
    drop(draft);
    drop(defaults);
}

unsafe fn update_spec(h: *mut c_void, e: *mut ListEditor) {
    let spec: *mut Json = active_spec(e);
    let draft: *mut Json = if !spec.is_null() {
        copy(spec)
    } else {
        node(OBJECT)
    };
    let rows: *mut Json = get((*e).raw, c"rows".as_ptr().cast_mut());
    let cats: *mut Json = node(ARRAY);
    let suppliers: *mut Json = node(ARRAY);
    const MAX_CATEGORIES: i32 = 96;
    const CHOICES: i32 = 115;
    put(draft, c"_included".as_ptr().cast_mut(), node(OBJECT));
    let grid: *mut Json = get(draft, c"grid".as_ptr().cast_mut());
    if !grid.is_null() && (*grid).kind != OBJECT {
        unset(draft, c"grid".as_ptr().cast_mut());
    }
    setstr(
        list_row(
            suppliers,
            c"All suppliers".as_ptr().cast_mut(),
            null_mut::<i8>(),
        ),
        c"id".as_ptr().cast_mut(),
        c"".as_ptr().cast_mut(),
    );
    setstr(
        list_row(
            suppliers,
            c"No supplier".as_ptr().cast_mut(),
            null_mut::<i8>(),
        ),
        c"id".as_ptr().cast_mut(),
        c"#none".as_ptr().cast_mut(),
    );
    {
        let mut i: i32 = 0;
        while i < count(rows) {
            {
                let s: *mut i8 = text(at(rows, i), c"category".as_ptr().cast_mut());
                let vendor: *mut i8 = text(at(rows, i), c"supplier".as_ptr().cast_mut());
                if ((*s as i32) != 0 && find_id(cats, s).is_null() && count(cats) < MAX_CATEGORIES)
                {
                    setstr(
                        list_row(cats, s, null_mut::<i8>()),
                        c"id".as_ptr().cast_mut(),
                        s,
                    );
                }
                if ((*vendor as i32) != 0
                    && find_id(suppliers, vendor).is_null()
                    && count(suppliers) < 1000)
                {
                    setstr(
                        list_row(suppliers, vendor, null_mut::<i8>()),
                        c"id".as_ptr().cast_mut(),
                        vendor,
                    );
                }
            }
            i += 1;
        }
    }
    let mut fields: [Setting; 121] = [zeroed::<Setting>(); 121];
    let labels: *mut [u16; 128] = (resize(
        null_mut::<c_void>(),
        (size_of::<[u16; 128]>()
            * ((((size_of::<[CostColumn; 19]>() / size_of::<CostColumn>()) as i32) + count(cats))
                as usize)),
    ) as *mut [u16; 128]);
    let mut keys: [[i8; 40]; 115] = [[0; 40]; 115];
    let mut n: i32 = 0;
    (*(&raw mut fields as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Display"),
        path: c"supplier".as_ptr().cast_mut(),
        label: wide_ptr!("Supplier"),
        type_: CHOICE,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: null_mut::<i8>(),
        items: suppliers,
    };
    (*(&raw mut fields as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Display"),
        path: c"fontSize".as_ptr().cast_mut(),
        label: wide_ptr!("Text size"),
        type_: CHOICE,
        initial: 1.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: c"small=Small|normal=Normal|large=Large".as_ptr().cast_mut(),
        ..zeroed()
    };
    (*(&raw mut fields as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Display"),
        path: c"grid.horizontal".as_ptr().cast_mut(),
        label: wide_ptr!("Horizontal grid"),
        type_: CHECK_BOX,
        initial: 1.0f64,
        ..zeroed()
    };
    (*(&raw mut fields as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Display"),
        path: c"grid.vertical".as_ptr().cast_mut(),
        label: wide_ptr!("Vertical grid"),
        type_: CHECK_BOX,
        initial: 0.0f64,
        ..zeroed()
    };
    (*(&raw mut fields as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Display"),
        path: c"grid.solid".as_ptr().cast_mut(),
        label: wide_ptr!("Solid lines"),
        type_: CHECK_BOX,
        initial: 1.0f64,
        ..zeroed()
    };
    (*(&raw mut fields as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Display"),
        path: c"_note".as_ptr().cast_mut(),
        label: wide_ptr!("Excluded from totals"),
        type_: READ_FIELD,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: c"Hidden extra, labor, markup and equipment"
            .as_ptr()
            .cast_mut(),
        ..zeroed()
    };
    {
        let mut i: i32 = 0;
        'cycle2: while (i
            < ((size_of::<[CostColumn; 19]>() / size_of::<CostColumn>()) as i32) + count(cats))
        {
            {
                let column: bool =
                    (i < ((size_of::<[CostColumn; 19]>() / size_of::<CostColumn>()) as i32));
                if (column as i32) != 0
                    && ((!(*e).master
                        && strcmp(
                            (*(&raw mut columns as *mut CostColumn).offset(i as isize)).id,
                            c"waste".as_ptr().cast_mut(),
                        ) == 0)
                        || (((*e).master as i32) != 0
                            && !show_column((*e).master_spec, i)
                            && find_id(
                                get((*e).master_spec, c"columns".as_ptr().cast_mut()),
                                (*(&raw mut columns as *mut CostColumn).offset(i as isize)).id,
                            )
                            .is_null()))
                {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let label: *mut i8 = (if (column as i32) != 0 {
                    (*(&raw mut columns as *mut CostColumn).offset(i as isize)).label
                } else {
                    id(at(
                        cats,
                        (i - ((size_of::<[CostColumn; 19]>() / size_of::<CostColumn>()) as i32)),
                    ))
                });
                wide(
                    labels.offset(i as isize) as *mut u16,
                    ((size_of::<[u16; 128]>() / size_of::<u16>()) as i32),
                    label,
                );
                snprintf(
                    (&raw mut keys as *mut [i8; 40]).offset(i as isize) as *mut i8,
                    size_of::<[i8; 40]>(),
                    c"_included.%d".as_ptr().cast_mut(),
                    i,
                );
                let value: *mut Json = node(J_BOOL);
                (*value).number = (if (column as i32) != 0 {
                    (show_column(spec, i) as i32)
                } else {
                    (!hidden_category(spec, label) as i32)
                }) as f64;
                assign_property(
                    draft,
                    (&raw mut keys as *mut [i8; 40]).offset(i as isize) as *mut i8,
                    value,
                );
                (*(&raw mut fields as *mut Setting).offset({
                    let place = &raw mut n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = Setting {
                    page: if (column as i32) != 0 {
                        wide_ptr!("Columns")
                    } else {
                        wide_ptr!("Categories")
                    },
                    path: (&raw mut keys as *mut [i8; 40]).offset(i as isize) as *mut i8,
                    label: labels.offset(i as isize) as *mut u16,
                    type_: CHECK_BOX,
                    ..zeroed()
                };
            }
            i += 1;
        }
    }
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Materials List Settings"),
        target: draft,
        fields: &raw mut fields as *mut Setting,
        count: n,
        owner: h,
        ..zeroed()
    };
    if inspect_settings(&raw mut ui) {
        let ordered: *mut Json = put(draft, c"columns".as_ptr().cast_mut(), node(ARRAY));
        let old: *mut Json = get(spec, c"columns".as_ptr().cast_mut());
        let mut visible0: bool = false;
        {
            let mut i: i32 = 0;
            'cycle3: while (i < count(old)
                + ((size_of::<[CostColumn; 19]>() / size_of::<CostColumn>()) as i32))
            {
                {
                    let k: i32 = if i < count(old) {
                        column_index(id(at(old, i)))
                    } else {
                        (i - count(old))
                    };
                    if (k < 0
                        || (*((&raw mut keys as *mut [i8; 40]).offset(k as isize) as *mut i8)) == 0
                        || !find_id(
                            ordered,
                            (*(&raw mut columns as *mut CostColumn).offset(k as isize)).id,
                        )
                        .is_null())
                    {
                        {
                            i += 1;
                            continue 'cycle3;
                        }
                    }
                    let value: *mut Json = property(
                        draft,
                        (&raw mut keys as *mut [i8; 40]).offset(k as isize) as *mut i8,
                    );
                    let shown: bool = !value.is_null() && (*value).number != 0.0f64;
                    let a: *mut Json = push(ordered, node(OBJECT));
                    setstr(
                        a,
                        c"id".as_ptr().cast_mut(),
                        (*(&raw mut columns as *mut CostColumn).offset(k as isize)).id,
                    );
                    setbool(a, c"visible".as_ptr().cast_mut(), shown);
                    {
                        let place = &raw mut visible0;
                        *place = ((*place as i32) | (shown as i32)) != 0;
                        *place
                    };
                }
                i += 1;
            }
        }
        if !visible0 {
            setbool(
                find_id(ordered, c"item".as_ptr().cast_mut()),
                c"visible".as_ptr().cast_mut(),
                true,
            );
        }
        let hidden: *mut Json = put(draft, c"hiddenCategories".as_ptr().cast_mut(), node(ARRAY));
        let prev: *mut Json = get(spec, c"hiddenCategories".as_ptr().cast_mut());
        {
            let mut j: i32 = 0;
            while j < count(prev) {
                if find_id(cats, str(at(prev, j))).is_null() {
                    push(hidden, copy(at(prev, j)));
                }
                j += 1;
            }
        }
        {
            let mut i: i32 = 0;
            while i < count(cats) {
                {
                    let value: *mut Json = property(
                        draft,
                        ((&raw mut keys as *mut [i8; 40]).offset(
                            (((size_of::<[CostColumn; 19]>() / size_of::<CostColumn>()) as i32) + i)
                                as isize,
                        ) as *mut i8),
                    );
                    if !value.is_null() && (*value).number == 0.0 {
                        push(hidden, string_value(id(at(cats, i))));
                    }
                }
                i += 1;
            }
        }
        if !get(spec, c"_included".as_ptr().cast_mut()).is_null() {
            put(
                draft,
                c"_included".as_ptr().cast_mut(),
                copy(get(spec, c"_included".as_ptr().cast_mut())),
            );
        } else {
            unset(draft, c"_included".as_ptr().cast_mut());
        }
        if (*e).master {
            drop((*e).master_spec);
            (*e).master_spec = draft;
        } else {
            put((*e).src, c"spec".as_ptr().cast_mut(), draft);
            let saved: *mut Json = saved_list(e);
            if !saved.is_null() {
                put(saved, c"spec".as_ptr().cast_mut(), copy(draft));
                commit_list(e);
            } else if native_prompt(
                h,
                wide_ptr!("Use these settings for new materials lists too?"),
                ui.title,
                (4 | 256) as u32,
            ) == 6
            {
                put(
                    app.prefs,
                    c"estimatingListSpec".as_ptr().cast_mut(),
                    copy(draft),
                );
                if !preferences_save() {
                    native_prompt(
                        h,
                        wide_ptr!("Could not save the default list settings."),
                        ui.title,
                        48u32,
                    );
                }
            }
        }
    } else {
        drop(draft);
    }
    free(labels as *mut c_void);
    drop(cats);
    drop(suppliers);
}

unsafe fn name_list(h: *mut c_void, data: *mut Json, title: *mut u16) -> bool {
    let mut f: [Setting; 1] = [Setting {
        page: wide_ptr!("Materials list"),
        path: c"name".as_ptr().cast_mut(),
        label: wide_ptr!("Name"),
        type_: LABEL,
        ..zeroed()
    }];
    let mut ui: Inspector = Inspector {
        title: title,
        target: data,
        fields: &raw mut f as *mut Setting,
        count: ((size_of::<[Setting; 1]>() / size_of::<Setting>()) as i32),
        owner: h,
        ..zeroed()
    };
    while inspect_settings(&raw mut ui) {
        let name: *mut i8 = text(data, c"name".as_ptr().cast_mut());
        let mut ok: bool =
            (*name.offset(strspn(name, c" \t\r\n".as_ptr().cast_mut()) as isize) as i32) != 0;
        let lists: *mut Json = get(plan(), c"materialsLists".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            while i < count(lists) {
                if !is(at(lists, i), c"id".as_ptr().cast_mut(), id(data))
                    && _stricmp(text(at(lists, i), c"name".as_ptr().cast_mut()), name) == 0
                {
                    ok = false;
                }
                i += 1;
            }
        }
        if ok {
            return true;
        }
        native_prompt(h, wide_ptr!("Enter a unique list name."), title, 48u32);
    }
    return false;
}

unsafe fn export_costs(e: *mut ListEditor, report: bool) -> *mut Json {
    let data: *mut Json = filtered_materials(
        (*e).raw,
        active_spec(e),
        if (report as i32) != 0 {
            c"".as_ptr().cast_mut()
        } else {
            (&raw mut (*e).query as *mut i8)
        },
        (*e).sort,
        (*e).reverse,
        true,
        report,
    );
    setbool(data, c"group".as_ptr().cast_mut(), (*e).group);
    return data;
}

unsafe fn save_as(h: *mut c_void, e: *mut ListEditor, report: bool) {
    let name: *mut Json = node(OBJECT);
    let copying: bool = !report
        && (is(
            (*e).src,
            c"kind".as_ptr().cast_mut(),
            c"report".as_ptr().cast_mut(),
        ) as i32)
            != 0;
    let mut temp: [i8; 640] = [0; 640];
    if !report && (*id((*e).src) as i32) != 0 {
        format_utf8!(
            ((&raw mut temp) as *mut i8),
            size_of::<[i8; 640]>(),
            c"%.520s copy".as_ptr().cast_mut(),
            text((*e).src, c"name".as_ptr().cast_mut())
        );
    } else {
        format_utf8!(
            ((&raw mut temp) as *mut i8),
            size_of::<[i8; 640]>(),
            c"%s - %.520s".as_ptr().cast_mut(),
            (if ((report as i32) != 0) {
                c"Report".as_ptr().cast_mut()
            } else {
                c"Materials List".as_ptr().cast_mut()
            }),
            text((*e).src, c"scopeLabel".as_ptr().cast_mut())
        );
    }
    setstr(name, c"name".as_ptr().cast_mut(), &raw mut temp as *mut i8);
    if name_list(
        h,
        name,
        if (report as i32) != 0 {
            wide_ptr!("Generate Report")
        } else {
            wide_ptr!("Save Materials List")
        },
    ) {
        let data: *mut Json = (if (report as i32) != 0 {
            export_costs(e, true)
        } else {
            null_mut::<Json>()
        });
        let saved: *mut Json = store_list(
            plan(),
            (*e).src,
            if (copying as i32) != 0 {
                (*e).raw
            } else {
                data
            },
            text(name, c"name".as_ptr().cast_mut()),
        );
        drop(data);
        if !saved.is_null() {
            drop((*e).src);
            (*e).src = copy(saved);
            commit_list(e);
            SetDlgItemTextW(h, 22, wide_ptr!(""));
        } else {
            native_prompt(
                h,
                wide_ptr!("Cannot save an incomplete list or more than 128 lists in one plan."),
                wide_ptr!("Materials"),
                48u32,
            );
        }
    }
    drop(name);
}

unsafe fn manage_lists(h: *mut c_void) -> *mut Json {
    'cycle1: loop {
        let lists: *mut Json = get(plan(), c"materialsLists".as_ptr().cast_mut());
        let mut rows: *mut Json = node(ARRAY);
        {
            let mut i: i32 = 0;
            while i < count(lists) {
                {
                    let a: *mut Json = at(lists, i);
                    let mut hint: [i8; 512] = [0; 512];
                    format_utf8!(
                        ((&raw mut hint) as *mut i8),
                        size_of::<[i8; 512]>(),
                        c"%s   %s   %.10s".as_ptr().cast_mut(),
                        (if ((is(
                            a,
                            c"kind".as_ptr().cast_mut(),
                            c"report".as_ptr().cast_mut()
                        ) as i32)
                            != 0)
                        {
                            c"Report".as_ptr().cast_mut()
                        } else {
                            c"Live list".as_ptr().cast_mut()
                        }),
                        text(a, c"scopeLabel".as_ptr().cast_mut()),
                        text(a, c"created".as_ptr().cast_mut())
                    );
                    list_row(
                        rows,
                        text(a, c"name".as_ptr().cast_mut()),
                        &raw mut hint as *mut i8,
                    );
                }
                i += 1;
            }
        }
        if count(rows) == 0 {
            drop(rows);
            native_prompt(
                h,
                wide_ptr!("No saved lists. Use Save as or Report in the materials list."),
                wide_ptr!("Materials List Management"),
                64u32,
            );
            return null_mut::<Json>();
        }
        let i: i32 = choose_item(
            h,
            wide_ptr!("Materials List Management"),
            rows,
            0,
            wide_ptr!("Choose"),
        );
        drop(rows);
        let src: *mut Json = at(lists, i);
        if src.is_null() {
            return null_mut::<Json>();
        }
        rows = node(ARRAY);
        list_row(
            rows,
            c"Open".as_ptr().cast_mut(),
            text(src, c"name".as_ptr().cast_mut()),
        );
        list_row(rows, c"Rename".as_ptr().cast_mut(), null_mut::<i8>());
        list_row(rows, c"Duplicate".as_ptr().cast_mut(), null_mut::<i8>());
        list_row(rows, c"Delete".as_ptr().cast_mut(), null_mut::<i8>());
        let op: i32 = choose_item(h, wide_ptr!("Saved List"), rows, 0, wide_ptr!("OK"));
        drop(rows);
        if op == 0 {
            return copy(src);
        }
        if op == 3
            && native_prompt(
                h,
                wide_ptr!("Delete this saved list from the plan?"),
                wide_ptr!("Materials"),
                (4 | 256) as u32,
            ) == 6
        {
            remove_at(lists, i);
            changed(true);
        } else if op == 1 || op == 2 {
            let name: *mut Json = node(OBJECT);
            if op == 1 {
                setstr(name, c"id".as_ptr().cast_mut(), id(src));
            }
            setstr(
                name,
                c"name".as_ptr().cast_mut(),
                text(src, c"name".as_ptr().cast_mut()),
            );
            if name_list(
                h,
                name,
                if op == 1 {
                    wide_ptr!("Rename List")
                } else {
                    wide_ptr!("Duplicate List")
                },
            ) {
                let mut dest: *mut Json = src;
                if op == 2 {
                    if count(lists) >= MAX_LISTS {
                        native_prompt(
                            h,
                            wide_ptr!("This plan already has 128 saved lists."),
                            wide_ptr!("Materials"),
                            48u32,
                        );
                        drop(name);
                        {
                            continue 'cycle1;
                        }
                    }
                    dest = create(
                        plan(),
                        c"materialsLists".as_ptr().cast_mut(),
                        null_mut::<i8>(),
                    );
                    {
                        let mut j: i32 = 0;
                        while j < count(src) {
                            if !(strcmp((*at(src, j)).key, c"id".as_ptr().cast_mut()) == 0) {
                                put(dest, (*at(src, j)).key, copy(at(src, j)));
                            }
                            j += 1;
                        }
                    }
                }
                setstr(
                    dest,
                    c"name".as_ptr().cast_mut(),
                    text(name, c"name".as_ptr().cast_mut()),
                );
                changed(true);
            }
            drop(name);
        }
    }
}

unsafe fn change_source(h: *mut c_void, e: *mut ListEditor, src: *mut Json) {
    if src.is_null() {
        return;
    }
    if get(src, c"spec".as_ptr().cast_mut()).is_null()
        && !is(
            src,
            c"kind".as_ptr().cast_mut(),
            c"report".as_ptr().cast_mut(),
        )
    {
        put(
            src,
            c"spec".as_ptr().cast_mut(),
            copy(get(app.prefs, c"estimatingListSpec".as_ptr().cast_mut())),
        );
    }
    drop((*e).src);
    (*e).src = src;
    (*e).plan = null_mut::<Json>();
    (*e).master = false;
    SetDlgItemTextW(h, 22, wide_ptr!(""));
}

unsafe fn choose_scope(h: *mut c_void) -> *mut Json {
    let rows: *mut Json = node(ARRAY);
    let floors: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
    list_row(rows, c"All floors".as_ptr().cast_mut(), null_mut::<i8>());
    list_row(
        rows,
        c"Current selection".as_ptr().cast_mut(),
        null_mut::<i8>(),
    );
    list_row(rows, c"Selected room".as_ptr().cast_mut(), null_mut::<i8>());
    {
        let mut i: i32 = 0;
        while i < count(floors) {
            list_row(
                rows,
                text(at(floors, i), c"name".as_ptr().cast_mut()),
                c"Floor".as_ptr().cast_mut(),
            );
            i += 1;
        }
    }
    let first_room: i32 = count(rows);
    let summary: *mut Json = room_summary();
    let levels: *mut Json = get(summary, c"floors".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(levels) {
            {
                let l: *mut Json = at(levels, i);
                let rooms: *mut Json = get(l, c"rooms".as_ptr().cast_mut());
                {
                    let mut j: i32 = 0;
                    while j < count(rooms) {
                        {
                            let room: *mut Json = at(rooms, j);
                            let mut area: [i8; 64] = [0; 64];
                            let mut hint: [i8; 512] = [0; 512];
                            format_area(
                                &raw mut area as *mut i8,
                                num(room, c"interior".as_ptr().cast_mut()),
                                units(plan()),
                            );
                            snprintf(
                                &raw mut hint as *mut i8,
                                size_of::<[i8; 512]>(),
                                c"Room   %s   %s".as_ptr().cast_mut(),
                                text(l, c"name".as_ptr().cast_mut()),
                                &raw mut area as *mut i8,
                            );
                            let a: *mut Json = list_row(
                                rows,
                                text(room, c"name".as_ptr().cast_mut()),
                                &raw mut hint as *mut i8,
                            );
                            let scope: *mut Json =
                                put(a, c"scope".as_ptr().cast_mut(), node(OBJECT));
                            setstr(
                                scope,
                                c"kind".as_ptr().cast_mut(),
                                c"room".as_ptr().cast_mut(),
                            );
                            if (*id(room)) != 0 {
                                setstr(scope, c"roomId".as_ptr().cast_mut(), id(room));
                            } else {
                                let mut key: [i8; 64] = [0; 64];
                                snprintf(
                                    &raw mut key as *mut i8,
                                    size_of::<[i8; 64]>(),
                                    c"auto-estimate-%d-%d".as_ptr().cast_mut(),
                                    i,
                                    j,
                                );
                                setstr(
                                    scope,
                                    c"roomId".as_ptr().cast_mut(),
                                    &raw mut key as *mut i8,
                                );
                                setstr(scope, c"levelId".as_ptr().cast_mut(), id(l));
                                setpt(
                                    scope,
                                    c"at".as_ptr().cast_mut(),
                                    pt(room, c"at".as_ptr().cast_mut()),
                                );
                            }
                            setstr(
                                a,
                                c"room".as_ptr().cast_mut(),
                                text(room, c"name".as_ptr().cast_mut()),
                            );
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    drop(summary);
    let choice: i32 = choose_item(
        h,
        wide_ptr!("Calculate Materials"),
        rows,
        0,
        wide_ptr!("Calculate"),
    );
    if choice >= first_room && choice < count(rows) {
        let src: *mut Json = list_source(ESTIMATE);
        let room: *mut Json = at(rows, choice);
        put(
            src,
            c"scope".as_ptr().cast_mut(),
            copy(get(room, c"scope".as_ptr().cast_mut())),
        );
        setstr(
            src,
            c"name".as_ptr().cast_mut(),
            text(room, c"room".as_ptr().cast_mut()),
        );
        setstr(
            src,
            c"scopeLabel".as_ptr().cast_mut(),
            text(room, c"room".as_ptr().cast_mut()),
        );
        drop(rows);
        return src;
    }
    drop(rows);
    if choice < 0 {
        return null_mut::<Json>();
    }
    let src: *mut Json = list_source(if choice == 0 {
        ESTIMATE
    } else {
        (if choice == 1 {
            COST_SELECTED
        } else {
            (if choice == 2 { COST_ROOM } else { COST_FLOOR })
        })
    });
    if src.is_null() {
        native_prompt(
            h,
            if choice == 2 {
                wide_ptr!("Select a room in the plan first.")
            } else {
                wide_ptr!("Select items in the plan first.")
            },
            wide_ptr!("Materials"),
            64u32,
        );
        return null_mut::<Json>();
    }
    if choice >= 3 {
        let l: *mut Json = at(floors, choice - 3);
        setstr(
            get(src, c"scope".as_ptr().cast_mut()),
            c"levelId".as_ptr().cast_mut(),
            id(l),
        );
        setstr(
            src,
            c"name".as_ptr().cast_mut(),
            text(l, c"name".as_ptr().cast_mut()),
        );
        setstr(
            src,
            c"scopeLabel".as_ptr().cast_mut(),
            text(l, c"name".as_ptr().cast_mut()),
        );
    }
    return src;
}

unsafe fn update_prices(h: *mut c_void, e: *mut ListEditor, out: bool) {
    if !out
        && (is(
            (*e).src,
            c"kind".as_ptr().cast_mut(),
            c"report".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        return;
    }
    let list: *mut c_void = GetDlgItem(h, 10);
    let n: i32 = (SendMessageW(list, (4096 + 50) as u32, 0u64, 0i64) as u32) as i32;
    let mut msg: [u16; 384] = [0; 384];
    swprintf(
        &raw mut msg as *mut u16,
        (((size_of::<[u16; 384]>() / size_of::<u16>()) as i32) as usize),
        wide_ptr!("Update %ls %ls? %ls"),
        if n != 0 {
            wide_ptr!("selected prices")
        } else {
            wide_ptr!("all visible prices")
        },
        if (out as i32) != 0 {
            wide_ptr!("in the master list")
        } else {
            wide_ptr!("from the master list")
        },
        if (out as i32) != 0 {
            wide_ptr!("The shared prices apply to other plans.")
        } else {
            wide_ptr!("Matching prices in this plan will be replaced.")
        },
    );
    if native_prompt(
        h,
        &raw mut msg as *mut u16,
        wide_ptr!("Materials List"),
        (4 | 256) as u32,
    ) != 6
    {
        return;
    }
    let rows: *mut Json = node(ARRAY);
    let selected0: *mut Json = get((*e).shown, c"rows".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(selected0) {
            if n == 0 || (SendMessageW(list, (4096 + 44) as u32, i as u64, 2i64) as u32) != 0 {
                push(rows, copy(raw_row(h, e, i)));
            }
            i += 1;
        }
    }
    let master: *mut Json = draft_prices();
    let applied: i32 = transfer_costs(plan(), master, rows, out);
    drop(rows);
    if (out as i32) != 0 && applied > 0 {
        save_prices(h, master);
    } else {
        drop(master);
        if applied > 0 {
            commit_list(e);
        } else {
            native_prompt(
                h,
                if applied < 0 {
                    wide_ptr!("The master list has a limit of 4,096 prices.")
                } else {
                    wide_ptr!("No matching prices were found.")
                },
                wide_ptr!("Materials List"),
                64u32,
            );
        }
    }
}

unsafe fn reset_prices(h: *mut c_void, e: *mut ListEditor) {
    if ((*e).master as i32) != 0
        || (is(
            (*e).src,
            c"kind".as_ptr().cast_mut(),
            c"report".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        return;
    }
    let list: *mut c_void = GetDlgItem(h, 10);
    let selected0: bool = (SendMessageW(list, (4096 + 50) as u32, 0u64, 0i64) as u32) > 0u32;
    let costs: *mut Json = get(plan(), c"costs".as_ptr().cast_mut());
    let keys: *mut Json = node(OBJECT);
    let prefixes: *mut Json = node(OBJECT);
    let rows: *mut Json = get((*e).shown, c"rows".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(rows) {
            {
                let r: *mut Json = at(rows, i);
                if !get(r, c"manualIndex".as_ptr().cast_mut()).is_null()
                    || ((selected0 as i32) != 0
                        && (SendMessageW(list, (4096 + 44) as u32, i as u64, 2i64) as u32) == 0)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let key: *mut i8 = text(r, c"code".as_ptr().cast_mut());
                let fallback: *mut i8 = text(r, c"overrideKey".as_ptr().cast_mut());
                if !get(costs, key).is_null() {
                    setbool(keys, key, true);
                }
                if (*fallback as i32) != 0
                    && !(strcmp(key, fallback) == 0)
                    && !get(costs, fallback).is_null()
                {
                    setbool(prefixes, fallback, true);
                }
            }
            i += 1;
        }
    }
    if count(keys) == 0 && count(prefixes) == 0 {
        SetDlgItemTextW(h, 30, wide_ptr!("No project prices to reset."));
    } else {
        let question: *mut u16 = if (selected0 as i32) != 0 {
            wide_ptr!("Clear this plan's overrides for the selected calculated items?")
        } else {
            wide_ptr!("Clear this plan's overrides for all visible calculated items?")
        };
        if native_prompt(h, question, wide_ptr!("Materials"), (4 | 256) as u32) == 6 {
            if   count(prefixes) != 0  &&  native_prompt(h, wide_ptr!("Also remove matching price rules? This can affect other rows in this plan."), wide_ptr!("Materials"),  (4 | 256) as u32 ) == 6   {
merge_fields(keys, prefixes);
}
            {
                let mut i: i32 = 0;
                while i < count(keys) {
                    unset(costs, (*at(keys, i)).key);
                    i += 1;
                }
            }
            if count(keys) != 0 {
                commit_list(e);
            }
        }
    }
    drop(keys);
    drop(prefixes);
}

unsafe fn remove_rows(h: *mut c_void, e: *mut ListEditor) {
    let list: *mut c_void = GetDlgItem(h, 10);
    if (SendMessageW(list, (4096 + 50) as u32, 0u64, 0i64) as u32) == 0 {
        return;
    }
    let report: bool = is(
        (*e).src,
        c"kind".as_ptr().cast_mut(),
        c"report".as_ptr().cast_mut(),
    );
    let msg: *mut u16 = if ((*e).master as i32) != 0 {
        wide_ptr!("Remove the selected master prices?")
    } else {
        (if (report as i32) != 0 {
            wide_ptr!("Remove the selected items from this report?")
        } else {
            wide_ptr!("Remove the selected manual items? Calculated items will be kept.")
        })
    };
    let mut master: *mut Json = (if ((*e).master as i32) != 0 {
        draft_prices()
    } else {
        null_mut::<Json>()
    });
    let collection: *mut Json = if (report as i32) != 0 {
        get(saved_list(e), c"rows".as_ptr().cast_mut())
    } else {
        get(plan(), c"materialsListRows".as_ptr().cast_mut())
    };
    let rows: *mut Json = get((*e).shown, c"rows".as_ptr().cast_mut());
    let remove: *mut bool =
        (calloc((count(collection) as usize) + 1usize, size_of::<bool>()) as *mut bool);
    if remove.is_null() {
        drop(master);
        return;
    }
    let mut any: bool = false;
    {
        let mut i: i32 = 0;
        while i < count(rows) {
            if (SendMessageW(list, (4096 + 44) as u32, i as u64, 2i64) as u32) != 0 {
                let r: *mut Json = at(rows, i);
                if (*e).master {
                    if !get(master, text(r, c"code".as_ptr().cast_mut())).is_null() {
                        unset(master, text(r, c"code".as_ptr().cast_mut()));
                        any = true;
                    }
                } else if !get(r, c"manualIndex".as_ptr().cast_mut()).is_null()
                    || !get(r, c"reportIndex".as_ptr().cast_mut()).is_null()
                {
                    let index: i32 = clamp(
                        number(
                            r,
                            c"manualIndex".as_ptr().cast_mut(),
                            num(r, c"reportIndex".as_ptr().cast_mut()),
                        ),
                        0.0f64,
                        count(collection) as f64,
                    ) as i32;
                    (*remove.offset(index as isize)) = true;
                    any = true;
                }
            }
            i += 1;
        }
    }
    if !any {
        native_prompt(
            h,
            if ((*e).master as i32) != 0 {
                wide_ptr!("These items have no saved shared price.")
            } else {
                wide_ptr!(
                    "Calculated lines follow the plan. Use Reset prices to clear their overrides."
                )
            },
            wide_ptr!("Materials"),
            64u32,
        );
    } else if native_prompt(h, msg, wide_ptr!("Materials"), (4 | 256) as u32) == 6 {
        if (*e).master {
            save_prices(h, master);
            master = null_mut::<Json>();
        } else {
            {
                let mut i: i32 = count(collection) - 1;
                while i >= 0 {
                    if *remove.offset(i as isize) {
                        remove_at(collection, i);
                    }
                    i -= 1;
                }
            }
            commit_list(e);
        }
    }
    drop(master);
    free(remove as *mut c_void);
}

unsafe fn import_prices(h: *mut c_void) {
    let path: *mut u16 = select_path(
        false,
        wide_ptr!("csv"),
        wide_ptr!("Price lists (*.csv, *.txt)\0*.csv;*.txt\0"),
    );
    if path.is_null() {
        return;
    }
    let f: *mut c_void = _wfopen(path, wide_ptr!("rb"));
    free(path as *mut c_void);
    let mut skipped: i32 = 0;
    let entries: *mut Json = if !f.is_null() {
        read_price_list(f, &raw mut skipped)
    } else {
        null_mut::<Json>()
    };
    if !f.is_null() {
        fclose(f);
    }
    if count(entries) == 0 {
        native_prompt(h, wide_ptr!("Could not read any prices. Use a UTF-8 CSV file up to 4 MB with a code and price column."), wide_ptr!("Master List"),  48u32 );
    } else {
        let mut msg: [u16; 256] = [0; 256];
        swprintf(  &raw mut msg  as *mut u16 , (((size_of::<[u16; 256]>() / size_of::<u16>()) as i32) as usize), wide_ptr!("Merge %d prices into the master list? Matching fields will be replaced. %d rows skipped."), count(entries), skipped);
        if native_prompt(
            h,
            &raw mut msg as *mut u16,
            wide_ptr!("Master List"),
            (4 | 256) as u32,
        ) == 6
        {
            let book: *mut Json = draft_prices();
            merge_fields(book, entries);
            save_prices(h, book);
        }
    }
    drop(entries);
}

unsafe fn export_materials(h: *mut c_void, e: *mut ListEditor) {
    if !(*e).master && (flag((*e).shown, c"limited".as_ptr().cast_mut()) as i32) != 0 {
        native_prompt(
            h,
            wide_ptr!("An incomplete list cannot be exported. Reduce the scope first."),
            wide_ptr!("Materials"),
            48u32,
        );
        return;
    }
    static mut ext: [*mut u16; 4] = unsafe {
        [
            wide_ptr!("xls"),
            wide_ptr!("csv"),
            wide_ptr!("html"),
            wide_ptr!("txt"),
        ]
    };
    static mut filters: [*mut u16; 4] = unsafe {
        [
            wide_ptr!("Excel XML spreadsheet (*.xls)\0*.xls\0"),
            wide_ptr!("CSV files (*.csv)\0*.csv\0"),
            wide_ptr!("Web page (*.html)\0*.html\0"),
            wide_ptr!("Tab-delimited text (*.txt)\0*.txt\0"),
        ]
    };
    static mut formats: [*mut i8; 4] = unsafe {
        [
            c"xls".as_ptr().cast_mut(),
            c"csv".as_ptr().cast_mut(),
            c"html".as_ptr().cast_mut(),
            c"txt".as_ptr().cast_mut(),
        ]
    };
    let mut format: i32 = 1;
    if !(*e).master {
        let rows: *mut Json = node(ARRAY);
        list_row(
            rows,
            c"Excel spreadsheet (.xls)".as_ptr().cast_mut(),
            c"Spreadsheet XML with formulas for counts and costs"
                .as_ptr()
                .cast_mut(),
        );
        list_row(
            rows,
            c"CSV (.csv)".as_ptr().cast_mut(),
            c"Comma-separated values".as_ptr().cast_mut(),
        );
        list_row(
            rows,
            c"Web page (.html)".as_ptr().cast_mut(),
            c"Printable table".as_ptr().cast_mut(),
        );
        list_row(
            rows,
            c"Text (.txt)".as_ptr().cast_mut(),
            c"Tab-delimited values".as_ptr().cast_mut(),
        );
        format = choose_item(
            h,
            wide_ptr!("Export Materials List"),
            rows,
            0,
            wide_ptr!("Export"),
        );
        drop(rows);
        if format < 0 {
            return;
        }
    }
    let path: *mut u16 = select_path(
        true,
        *(&raw mut ext as *mut *mut u16).offset(format as isize),
        *(&raw mut filters as *mut *mut u16).offset(format as isize),
    );
    if path.is_null() {
        return;
    }
    let mut output: FileOutput = zeroed::<FileOutput>();
    let f: *mut c_void = begin_output(&raw mut output, path);
    let data: *mut Json = (if ((*e).master as i32) != 0 {
        null_mut::<Json>()
    } else {
        export_costs(e, false)
    });
    let mut ok: bool = !f.is_null()
        && (if ((*e).master as i32) != 0 {
            (write_price_list(f, get((*e).shown, c"rows".as_ptr().cast_mut())) as i32)
        } else {
            (write_materials(
                f,
                data,
                active_spec(e),
                text((*e).src, c"name".as_ptr().cast_mut()),
                *(&raw mut formats as *mut *mut i8).offset(format as isize),
            ) as i32)
        }) != 0;
    drop(data);
    ok = end_output(&raw mut output, ok);
    free(path as *mut c_void);
    if !ok {
        native_prompt(
            h,
            wide_ptr!("Could not write the complete list."),
            wide_ptr!("Materials"),
            48u32,
        );
    }
}

unsafe fn list_status(h: *mut c_void, e: *mut ListEditor) {
    let r: *mut Json = raw_row(h, e, -1i32);
    EnableWindow(
        GetDlgItem(h, 13),
        ((r != (null_mut::<c_void>() as *mut Json)) as i32),
    );
    EnableWindow(
        GetDlgItem(h, 15),
        ((r != (null_mut::<c_void>() as *mut Json)) as i32),
    );
    let grid: *mut c_void = GetDlgItem(h, 10);
    let mut find: bool = false;
    if !(*e).master {
        {
            let mut i: i32 = (SendMessageW(
                grid,
                (4096 + 12) as u32,
                -1i32 as u64,
                (((((((2u64 & 65535u64) as u16) as u32)
                    | ((((0u64 & 65535u64) as u16) as u32) << 16)) as i32) as u32)
                    as i64),
            ) as i32);
            while i >= 0 && !find {
                find = count(get(raw_row(h, e, i), c"refs".as_ptr().cast_mut())) > 0;
                i = (SendMessageW(
                    grid,
                    (4096 + 12) as u32,
                    i as u64,
                    (((((((2u64 & 65535u64) as u16) as u32)
                        | ((((0u64 & 65535u64) as u16) as u32) << 16))
                        as i32) as u32) as i64),
                ) as i32);
            }
        }
    }
    EnableWindow(GetDlgItem(h, 29), find as i32);
    let mut value: [u16; 256] = [0; 256];
    wide(
        &raw mut value as *mut u16,
        ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
        text(r, c"source".as_ptr().cast_mut()),
    );
    if ((*e).master as i32) != 0 && !get(r, c"_planPrice".as_ptr().cast_mut()).is_null() {
        let mut factor: f64 = 0.0;
        let mut unit: [u16; 32] = [0; 32];
        wide(
            &raw mut unit as *mut u16,
            ((size_of::<[u16; 32]>() / size_of::<u16>()) as i32),
            display_unit(r, units(plan()) >= MM, &raw mut factor),
        );
        swprintf(
            &raw mut value as *mut u16,
            (((size_of::<[u16; 256]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("This plan uses $%.2f per %ls"),
            num(r, c"_planPrice".as_ptr().cast_mut()) / factor,
            &raw mut unit as *mut u16,
        );
    }
    SetDlgItemTextW(
        h,
        30,
        if !r.is_null() {
            (&raw mut value as *mut u16)
        } else {
            wide_ptr!("Select rows to act on those items only")
        },
    );
}

unsafe fn style_list(h: *mut c_void, e: *mut ListEditor) {
    let list: *mut c_void = GetDlgItem(h, 10);
    let spec: *mut Json = active_spec(e);
    let font: *mut c_void = SendMessageW(h, 49u32, 0u64, 0i64) as *mut c_void;
    SendMessageW(list, 48u32, font as u64, 0i64);
    if !(*e).font.is_null() {
        DeleteObject((*e).font);
        (*e).font = null_mut::<c_void>();
    }
    let mut lf: tagLOGFONTW = zeroed::<tagLOGFONTW>();
    if (GetObjectW(
        font,
        (size_of::<tagLOGFONTW>() as i32),
        &raw mut lf as *mut c_void,
    ) != 0
        && !is(
            spec,
            c"fontSize".as_ptr().cast_mut(),
            c"normal".as_ptr().cast_mut(),
        )
        && (*text(spec, c"fontSize".as_ptr().cast_mut()) as i32) != 0)
    {
        lf.lfHeight = MulDiv(
            lf.lfHeight,
            if (is(
                spec,
                c"fontSize".as_ptr().cast_mut(),
                c"large".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                125
            } else {
                85
            },
            100,
        );
        (*e).font = CreateFontIndirectW(&raw mut lf);
        if !(*e).font.is_null() {
            SendMessageW(list, 48u32, (*e).font as u64, 0i64);
        }
    }
    (SendMessageW(
        list,
        (4096 + 54) as u32,
        0u64,
        (((32 | 65536) | 16) | 16384) as i64,
    ) as u32);
}

unsafe fn fill_list(h: *mut c_void, e: *mut ListEditor, recalculate: bool) {
    let list: *mut c_void = GetDlgItem(h, 10);
    (*e).updating = true;
    SendMessageW(list, 11u32, 0u64, 0i64);
    (SendMessageW(list, (4096 + 9) as u32, 0u64, 0i64) as i32);
    SendMessageW(list, (4096 + 160) as u32, 0u64, 0i64);
    let groups: bool = ((*e).group as i32) != 0 && !(*e).master;
    SendMessageW(list, (4096 + 157) as u32, groups as u64, 0i64);
    let spec: *mut Json = active_spec(e);
    let metric: bool = units(plan()) >= MM;
    if recalculate {
        drop((*e).raw);
        (*e).raw = if ((*e).master as i32) != 0 {
            master_table((*e).show)
        } else {
            materials_list(plan(), (*e).src, (*e).sum)
        };
        (*e).plan = plan();
        (*e).revision = (*(&raw mut app.doc.history as *mut Snapshot)
            .offset(app.doc.current as isize))
        .revision;
        (*e).prices = json_stamp(
            0u64,
            get(app.prefs, c"estimatingMasterList".as_ptr().cast_mut()),
        );
        style_list(h, e);
        let mut next: [i32; 19] = [0; 19];
        let n: i32 = shown_columns(spec, &raw mut next as *mut i32, false);
        if (n != (*e).n
            || memcmp(
                (&raw mut next as *mut i32) as *mut c_void,
                (&raw mut (*e).order as *mut i32) as *mut c_void,
                ((n as usize) * size_of::<i32>()),
            ) != 0)
        {
            'cycle1: while (SendMessageW(
                SendMessageW(list, (4096 + 31) as u32, 0u64, 0i64) as *mut c_void,
                (4608 + 0) as u32,
                0u64,
                0i64,
            ) as i32)
                > 0
            {
                if (SendMessageW(list, (4096 + 28) as u32, 0u64, 0i64) as i32) == 0 {
                    break 'cycle1;
                }
            }
            (*e).n = shown_columns(spec, &raw mut (*e).order as *mut i32, false);
            {
                let mut i: i32 = 0;
                while i < (*e).n {
                    {
                        let c: CostColumn = *(&raw mut columns as *mut CostColumn)
                            .offset(*(&raw mut (*e).order as *mut i32).offset(i as isize) as isize);
                        let mut name: [u16; 120] = [0; 120];
                        wide(
                            &raw mut name as *mut u16,
                            ((size_of::<[u16; 120]>() / size_of::<u16>()) as i32),
                            if ((*e).master as i32) != 0
                                && strcmp(c.id, c"category".as_ptr().cast_mut()) == 0
                            {
                                c"Source".as_ptr().cast_mut()
                            } else {
                                c.label
                            },
                        );
                        let mut col: tagLVCOLUMNW = tagLVCOLUMNW {
                            mask: ((4 | 2) | 1) as u32,
                            fmt: if (c.numeric as i32) != 0 { 1 } else { 0 },
                            cx: MulDiv(c.width, GetDpiForWindow(h) as i32, 96),
                            pszText: &raw mut name as *mut u16,
                            ..zeroed()
                        };
                        (SendMessageW(list, (4096 + 97) as u32, i as u64, &raw mut col as i64)
                            as i32);
                    }
                    i += 1;
                }
            }
        }
    }
    let header: *mut c_void = SendMessageW(list, (4096 + 31) as u32, 0u64, 0i64) as *mut c_void;
    {
        let mut k: i32 = 0;
        while k < (*e).n {
            {
                let mut item: _HD_ITEMW = _HD_ITEMW {
                    mask: 4u32,
                    ..zeroed()
                };
                if (SendMessageW(header, (4608 + 11) as u32, k as u64, &raw mut item as i64) as i32)
                    != 0
                {
                    item.fmt &= !(1024 | 512);
                    if !(*e).sort.is_null()
                        && strcmp(
                            (*(&raw mut columns as *mut CostColumn).offset(
                                *(&raw mut (*e).order as *mut i32).offset(k as isize) as isize,
                            ))
                            .id,
                            (*e).sort,
                        ) == 0
                    {
                        item.fmt |= if ((*e).reverse as i32) != 0 {
                            512
                        } else {
                            1024
                        };
                    }
                    (SendMessageW(header, (4608 + 12) as u32, k as u64, &raw mut item as i64)
                        as i32);
                }
            }
            k += 1;
        }
    }
    drop((*e).shown);
    (*e).shown = materials_view(
        (*e).raw,
        spec,
        &raw mut (*e).query as *mut i8,
        (*e).sort,
        (*e).reverse,
    );
    setbool((*e).shown, c"group".as_ptr().cast_mut(), groups);
    let rows: *mut Json = get((*e).shown, c"rows".as_ptr().cast_mut());
    let by_cat: *mut Json = node(ARRAY);
    if groups {
        {
            let mut i: i32 = 0;
            while i < count(rows) {
                {
                    let r: *mut Json = at(rows, i);
                    let cat: *mut i8 = text(r, c"category".as_ptr().cast_mut());
                    let mut g: *mut Json = find_id(by_cat, cat);
                    if g.is_null() {
                        g = push(by_cat, node(OBJECT));
                        setstr(g, c"id".as_ptr().cast_mut(), cat);
                        setnum(g, c"index".as_ptr().cast_mut(), count(by_cat) as f64);
                    }
                    setnum(
                        g,
                        c"cost".as_ptr().cast_mut(),
                        num(g, c"cost".as_ptr().cast_mut())
                            + num(r, c"subtotal".as_ptr().cast_mut()),
                    );
                }
                i += 1;
            }
        }
        if count(by_cat) > 1 {
            qsort(
                (*by_cat).child as *mut c_void,
                count(by_cat) as usize,
                size_of::<*mut Json>(),
                compare_group as *mut c_void,
            );
        }
        let reverse: bool = ((*e).reverse as i32) != 0
            && !(*e).sort.is_null()
            && strcmp((*e).sort, c"category".as_ptr().cast_mut()) == 0;
        {
            let mut i: i32 = 0;
            while i < count(by_cat) {
                {
                    let g: *mut Json = at(
                        by_cat,
                        if (reverse as i32) != 0 {
                            (count(by_cat) - i - 1)
                        } else {
                            i
                        },
                    );
                    setnum(g, c"index".as_ptr().cast_mut(), (i + 1) as f64);
                    let mut label: [u16; 256] = [0; 256];
                    let mut title: [u16; 384] = [0; 384];
                    wide(
                        &raw mut label as *mut u16,
                        ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
                        id(g),
                    );
                    swprintf(
                        &raw mut title as *mut u16,
                        (((size_of::<[u16; 384]>() / size_of::<u16>()) as i32) as usize),
                        wide_ptr!("%ls     $%.2f"),
                        &raw mut label as *mut u16,
                        num(g, c"cost".as_ptr().cast_mut()),
                    );
                    let mut lg: tagLVGROUP = tagLVGROUP {
                        cbSize: (size_of::<tagLVGROUP>() as u32),
                        mask: ((1 | 16) | 4) as u32,
                        pszHeader: &raw mut title as *mut u16,
                        iGroupId: i + 1,
                        stateMask: 8u32,
                        state: 8u32,
                        ..zeroed()
                    };
                    SendMessageW(list, (4096 + 145) as u32, -1i32 as u64, &raw mut lg as i64);
                }
                i += 1;
            }
        }
    }
    {
        let mut i: i32 = 0;
        while i < count(rows) {
            {
                let r: *mut Json = at(rows, i);
                let mut pos: i32 = -1i32;
                {
                    let mut j: i32 = 0;
                    while j < (*e).n {
                        {
                            let mut buf: [i8; 96] = [0; 96];
                            let mut value: [u16; 4096] = [0; 4096];
                            wide_label(
                                &raw mut value as *mut u16,
                                ((size_of::<[u16; 4096]>() / size_of::<u16>()) as i32),
                                cell_string(
                                    r,
                                    *(&raw mut columns as *mut CostColumn).offset(
                                        *(&raw mut (*e).order as *mut i32).offset(j as isize)
                                            as isize,
                                    ),
                                    metric,
                                    &raw mut buf as *mut i8,
                                ),
                            );
                            if j == 0 {
                                let mut li: tagLVITEMW = tagLVITEMW {
                                    mask: 1u32,
                                    iItem: i,
                                    pszText: &raw mut value as *mut u16,
                                    ..zeroed()
                                };
                                if groups {
                                    li.mask |= 256u32;
                                    li.iGroupId = num(
                                        find_id(by_cat, text(r, c"category".as_ptr().cast_mut())),
                                        c"index".as_ptr().cast_mut(),
                                    ) as i32;
                                }
                                pos = SendMessageW(
                                    list,
                                    (4096 + 77) as u32,
                                    0u64,
                                    &raw mut li as i64,
                                ) as i32;
                            } else if pos >= 0 {
                                let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
                                _macro_lvi.iSubItem = j;
                                _macro_lvi.pszText = &raw mut value as *mut u16;
                                SendMessageW(
                                    list,
                                    (4096 + 116) as u32,
                                    pos as u64,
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
    drop(by_cat);
    SendMessageW(list, 11u32, 1u64, 0i64);
    InvalidateRect(list, null_mut::<tagRECT>(), 1);
    let mut title: [u16; 512] = [0; 512];
    let mut summary: [u16; 640] = [0; 640];
    let mut name: [u16; 320] = [0; 320];
    let report: bool = is(
        (*e).src,
        c"kind".as_ptr().cast_mut(),
        c"report".as_ptr().cast_mut(),
    );
    wide(
        &raw mut name as *mut u16,
        ((size_of::<[u16; 320]>() / size_of::<u16>()) as i32),
        text((*e).src, c"name".as_ptr().cast_mut()),
    );
    swprintf(
        &raw mut title as *mut u16,
        (((size_of::<[u16; 512]>() / size_of::<u16>()) as i32) as usize),
        wide_ptr!("%ls%ls"),
        if ((*e).master as i32) != 0 {
            wide_ptr!("Master List")
        } else {
            (if (report as i32) != 0 {
                wide_ptr!("Materials Report - ")
            } else {
                wide_ptr!("Materials List - ")
            })
        },
        if ((*e).master as i32) != 0 {
            wide_ptr!("")
        } else {
            (&raw mut name as *mut u16)
        },
    );
    SetWindowTextW(h, &raw mut title as *mut u16);
    workspace_label(
        h,
        if ((*e).master as i32) != 0 {
            c"".as_ptr().cast_mut()
        } else {
            text((*e).src, c"name".as_ptr().cast_mut())
        },
    );
    let s: *mut Json = (*e).shown;
    if (*e).master {
        swprintf(  &raw mut summary  as *mut u16 , (((size_of::<[u16; 640]>() / size_of::<u16>()) as i32) as usize), wide_ptr!("%d saved prices. Showing %d entries from the master list, this plan, and built-in prices.\nPrice edits apply to all plans. Explicit prices in a plan take precedence."), count(get( app .prefs, c"estimatingMasterList".as_ptr().cast_mut())), count(rows));
    } else {
        swprintf(  &raw mut summary  as *mut u16 , (((size_of::<[u16; 640]>() / size_of::<u16>()) as i32) as usize), wide_ptr!("Materials $%.2f     Markup $%.2f     Labor $%.2f     Equipment $%.2f     Tax $%.2f     Total $%.2f\n%ls%d rows. %.0f hidden. %.0f missing prices. Check quantities before ordering."), num(s, c"material".as_ptr().cast_mut()), num(s, c"markupAmount".as_ptr().cast_mut()), num(s, c"laborAmount".as_ptr().cast_mut()), num(s, c"equipmentAmount".as_ptr().cast_mut()), num(s, c"tax".as_ptr().cast_mut()), num(s, c"total".as_ptr().cast_mut()),  if  (flag(s, c"limited".as_ptr().cast_mut()) as i32) != 0  { wide_ptr!("Plan limit reached. List incomplete.  ") } else { wide_ptr!("") } , count(rows), num(s, c"hidden".as_ptr().cast_mut()), num(s, c"missing".as_ptr().cast_mut()));
    }
    SetDlgItemTextW(h, 12, &raw mut summary as *mut u16);
    EnableWindow(GetDlgItem(h, 11), !(*e).master as i32);
    if (*e).master {
        {
            let mut i: i32 = 18;
            while i <= 20 {
                ShowWindow(GetDlgItem(h, i), 0);
                i += 1;
            }
        }
        ShowWindow(GetDlgItem(h, 11), 0);
        ShowWindow(GetDlgItem(h, 33), 8);
    }
    EnableWindow(GetDlgItem(h, 18), !(*e).master as i32);
    SetDlgItemTextW(
        h,
        21,
        if ((*e).master as i32) != 0 {
            wide_ptr!("Back to list")
        } else {
            wide_ptr!("Master list...")
        },
    );
    SetDlgItemTextW(
        h,
        24,
        if ((*e).master as i32) != 0 {
            wide_ptr!("Import prices...")
        } else {
            wide_ptr!("Update from master")
        },
    );
    SetDlgItemTextW(
        h,
        25,
        if ((*e).master as i32) != 0 {
            wide_ptr!("Reset master...")
        } else {
            wide_ptr!("Update to master")
        },
    );
    SetDlgItemTextW(
        h,
        17,
        if ((*e).master as i32) != 0 {
            wide_ptr!("Export CSV...")
        } else {
            wide_ptr!("Export...")
        },
    );
    EnableWindow(GetDlgItem(h, 19), !(*e).master as i32);
    EnableWindow(GetDlgItem(h, 20), (!(*e).master && !report) as i32);
    EnableWindow(GetDlgItem(h, 34), (!(*e).master && !report) as i32);
    EnableWindow(
        GetDlgItem(h, 24),
        (((*e).master as i32) != 0 || !report) as i32,
    );
    EnableWindow(
        GetDlgItem(h, 26),
        (!(*e).master && !flag(s, c"limited".as_ptr().cast_mut())) as i32,
    );
    EnableWindow(GetDlgItem(h, 27), (!(*e).master && !report) as i32);
    EnableWindow(GetDlgItem(h, 28), !(*e).master as i32);
    CheckDlgButton(h, 27, (if ((*e).sum as i32) != 0 { 1 } else { 0 }) as u32);
    CheckDlgButton(h, 28, (if ((*e).group as i32) != 0 { 1 } else { 0 }) as u32);
    (*e).updating = false;
    list_status(h, e);
}

static mut editing_list: *mut c_void = unsafe { null_mut::<c_void>() };
unsafe fn cost_editable(e: *mut ListEditor, r: *mut Json, field: *mut i8) -> bool {
    if r.is_null() || strcmp(field, c"total".as_ptr().cast_mut()) == 0 {
        return false;
    }
    if (*e).master {
        return !(strcmp(field, c"category".as_ptr().cast_mut()) == 0)
            && !(strcmp(field, c"code".as_ptr().cast_mut()) == 0)
            && !(strcmp(field, c"floor".as_ptr().cast_mut()) == 0)
            && !(strcmp(field, c"qty".as_ptr().cast_mut()) == 0)
            && !(strcmp(field, c"extra".as_ptr().cast_mut()) == 0)
            && !(strcmp(field, c"unit".as_ptr().cast_mut()) == 0)
            && !(strcmp(field, c"label".as_ptr().cast_mut()) == 0)
            && !(strcmp(field, c"subcategory".as_ptr().cast_mut()) == 0);
    }
    return !(strcmp(field, c"waste".as_ptr().cast_mut()) == 0)
        && (!get(r, c"reportIndex".as_ptr().cast_mut()).is_null()
            || !get(r, c"manualIndex".as_ptr().cast_mut()).is_null()
            || (!(strcmp(field, c"qty".as_ptr().cast_mut()) == 0)
                && !(strcmp(field, c"floor".as_ptr().cast_mut()) == 0)
                && !(strcmp(field, c"unit".as_ptr().cast_mut()) == 0)));
}

unsafe fn cost_current(e: *mut ListEditor) -> bool {
    return plan() == (*e).plan
        && (*e).revision
            == (*(&raw mut app.doc.history as *mut Snapshot).offset(app.doc.current as isize))
                .revision
        && (*e).prices
            == json_stamp(
                0u64,
                get(app.prefs, c"estimatingMasterList".as_ptr().cast_mut()),
            );
}

unsafe fn select_cost(list: *mut c_void, row: i32) {
    if (row < 0 || row >= (SendMessageW(list, (4096 + 4) as u32, 0u64, 0i64) as i32)) {
        return;
    }
    {
        let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
        _macro_lvi.stateMask = (1 | 2) as u32;
        _macro_lvi.state = 0u32;
        SendMessageW(
            list,
            (4096 + 43) as u32,
            -1i32 as u64,
            &raw mut _macro_lvi as i64,
        );
    }
    {
        let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
        _macro_lvi.stateMask = (1 | 2) as u32;
        _macro_lvi.state = (1 | 2) as u32;
        SendMessageW(
            list,
            (4096 + 43) as u32,
            row as u64,
            &raw mut _macro_lvi as i64,
        );
    }
    (SendMessageW(list, (4096 + 67) as u32, 0u64, row as i64) as i32);
    (SendMessageW(
        list,
        (4096 + 19) as u32,
        row as u64,
        (((((((0u64 & 65535u64) as u16) as u32) | ((((0u64 & 65535u64) as u16) as u32) << 16))
            as i32) as u32) as i64),
    ) as i32);
}

unsafe fn cost_choices(edit: *mut c_void, r: *mut Json, field: *mut i8, initial: *mut i32) -> bool {
    let unit: bool = strcmp(field, c"unit".as_ptr().cast_mut()) == 0;
    let floor: bool = strcmp(field, c"floor".as_ptr().cast_mut()) == 0;
    let levels: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
    let value: *mut i8 = text(
        r,
        if (floor as i32) != 0 {
            c"levelId".as_ptr().cast_mut()
        } else {
            field
        },
    );
    (*initial) = -1i32;
    {
        let mut i: i32 = 0;
        'cycle1: loop {
            {
                let mut key: *mut i8 = null_mut::<i8>();
                let mut name: *mut i8 = null_mut::<i8>();
                if floor {
                    if i > count(levels) {
                        break 'cycle1;
                    }
                    key = if i != 0 {
                        id(at(levels, i - 1))
                    } else {
                        c"".as_ptr().cast_mut()
                    };
                    name = if i != 0 {
                        text(at(levels, i - 1), c"name".as_ptr().cast_mut())
                    } else {
                        c"All floors".as_ptr().cast_mut()
                    };
                } else if unit {
                    if (i == ((size_of::<[*mut i8; 10]>() / size_of::<*mut i8>()) as i32)) {
                        break 'cycle1;
                    }
                    key = *(&raw mut cost_units as *mut *mut i8).offset(i as isize);
                } else {
                    key = cost_category(i);
                    if key.is_null() {
                        if (*initial) >= 0 || (*value) == 0 {
                            break 'cycle1;
                        }
                        key = value;
                    }
                }
                let mut label: [u16; 512] = [0; 512];
                wide(
                    &raw mut label as *mut u16,
                    ((size_of::<[u16; 512]>() / size_of::<u16>()) as i32),
                    if !name.is_null() { name } else { key },
                );
                if SendMessageW(edit, 323u32, 0u64, (&raw mut label as *mut u16) as i64)
                    != (i as i64)
                {
                    return false;
                }
                if strcmp(key, value) == 0 {
                    (*initial) = i;
                }
            }
            i += 1;
        }
    }
    SendMessageW(edit, 334u32, *initial as u64, 0i64);
    return true;
}

unsafe fn start_cost_edit(h: *mut c_void, e: *mut ListEditor, row: i32, col: i32) -> bool {
    if !editing_list.is_null() || col < 0 || col >= (*e).n || row < 0 || !cost_current(e) {
        return false;
    }
    let list: *mut c_void = GetDlgItem(h, 10);
    let r: *mut Json = raw_row(h, e, row);
    let c: CostColumn = *(&raw mut columns as *mut CostColumn)
        .offset(*(&raw mut (*e).order as *mut i32).offset(col as isize) as isize);
    if !cost_editable(e, r, c.id) {
        return false;
    }
    let combo: bool = strcmp(c.id, c"category".as_ptr().cast_mut()) == 0
        || strcmp(c.id, c"unit".as_ptr().cast_mut()) == 0
        || (strcmp(c.id, c"floor".as_ptr().cast_mut()) == 0
            && !get(r, c"manualIndex".as_ptr().cast_mut()).is_null());
    select_cost(list, row);
    let edit: *mut c_void = report_editor(list, row, col, combo);
    if edit.is_null() {
        return false;
    }
    if combo {
        if !cost_choices(edit, r, c.id, &raw mut (*e).original_choice) {
            DestroyWindow(edit);
            return false;
        }
    } else {
        let mut buf: [i8; 96] = [0; 96];
        let mut initial: *mut i8 = cell_string(r, c, units(plan()) >= MM, &raw mut buf as *mut i8);
        if c.numeric {
            let mut factor: f64 = 0.0;
            display_unit(r, units(plan()) >= MM, &raw mut factor);
            snprintf(
                &raw mut buf as *mut i8,
                size_of::<[i8; 96]>(),
                c"%.12g".as_ptr().cast_mut(),
                field_number(r, c.key, factor),
            );
            initial = if !get(r, c.key).is_null()
                && !(strcmp(c.key, c"unitCost".as_ptr().cast_mut()) == 0
                    && (flag(r, c"missing".as_ptr().cast_mut()) as i32) != 0)
            {
                (&raw mut buf as *mut i8)
            } else {
                c"".as_ptr().cast_mut()
            };
        }
        if (strlen(initial) >= (MAX_PRICE_FIELD as usize)
            || MultiByteToWideChar(
                65001u32,
                8u32,
                initial,
                -1i32,
                &raw mut (*e).original as *mut u16,
                ((size_of::<[u16; 4096]>() / size_of::<u16>()) as i32),
            ) == 0)
        {
            DestroyWindow(edit);
            return false;
        }
        SendMessageW(edit, 197u32, (MAX_PRICE_FIELD - 1) as u64, 0i64);
        SetWindowTextW(edit, &raw mut (*e).original as *mut u16);
        SendMessageW(edit, 177u32, 0u64, -1i32 as i64);
    }
    (*e).combo = combo;
    (*e).row = row;
    (*e).column = col;
    editing_list = h;
    (*e).edit = edit;
    SetWindowPos(
        edit,
        null_mut::<c_void>(),
        0,
        0,
        0,
        0,
        (((2 | 1) | 64) | 16) as u32,
    );
    SetFocus(edit);
    return true;
}

unsafe fn parse_cost_number(s: *mut i8, amount: *mut f64) -> bool {
    let mut tail: *mut i8 = s;
    {
        let mut p: *mut i8 = s;
        while (*p) != 0 {
            if strchr(c"$,% \t\r\n".as_ptr().cast_mut(), *p as i32).is_null() {
                (*{
                    let place = &raw mut tail;
                    let old = *place;
                    *place = (*place).add(1);
                    old
                }) = *p;
            }
            p = p.add(1);
        }
    }
    (*tail) = 0 as i8;
    if (*s) == 0 || strspn(s, c"0123456789+-eE.".as_ptr().cast_mut()) != strlen(s) {
        return false;
    }
    (*amount) = strtod(s, &raw mut tail);
    return (tail != s && (*tail) == 0 && fpclassify(2, 1, -1i32, -2i32, 0, *amount as f64) <= 0);
}

unsafe fn apply_cost_edit(
    h: *mut c_void,
    e: *mut ListEditor,
    r: *mut Json,
    c: CostColumn,
    mut value: *mut i8,
    mut amount: f64,
) -> bool {
    let manual: bool =
        (get(r, c"manualIndex".as_ptr().cast_mut()) != (null_mut::<c_void>() as *mut Json));
    let report: bool =
        (get(r, c"reportIndex".as_ptr().cast_mut()) != (null_mut::<c_void>() as *mut Json));
    let code: *mut i8 = text(r, c"code".as_ptr().cast_mut());
    let mut key: *mut i8 = c.key;
    let mut prices: *mut Json = null_mut::<Json>();
    let mut dest: *mut Json = null_mut::<Json>();
    if (*e).master {
        if !safe_code(code) {
            return false;
        }
        prices = draft_prices();
        dest = get(prices, code);
        if dest.is_null() {
            dest = ensure(prices, code, OBJECT);
            setstr(
                dest,
                c"description".as_ptr().cast_mut(),
                text(r, c"description".as_ptr().cast_mut()),
            );
            setstr(
                dest,
                c"unit".as_ptr().cast_mut(),
                text(r, c"unit".as_ptr().cast_mut()),
            );
        }
    } else if manual {
        dest = at(
            get(plan(), c"materialsListRows".as_ptr().cast_mut()),
            num(r, c"manualIndex".as_ptr().cast_mut()) as i32,
        );
        if strcmp(c.id, c"floor".as_ptr().cast_mut()) == 0 {
            key = c"levelId".as_ptr().cast_mut();
        }
    } else if report {
        dest = at(
            get(saved_list(e), c"rows".as_ptr().cast_mut()),
            num(r, c"reportIndex".as_ptr().cast_mut()) as i32,
        );
        if strcmp(c.id, c"item".as_ptr().cast_mut()) == 0 {
            key = c"item".as_ptr().cast_mut();
        }
    } else {
        if !safe_code(code) {
            return false;
        }
        dest = ensure(
            ensure(plan(), c"costs".as_ptr().cast_mut(), OBJECT),
            code,
            OBJECT,
        );
        if strcmp(c.id, c"code".as_ptr().cast_mut()) == 0 {
            key = c"sku".as_ptr().cast_mut();
            if strcmp(value, code) == 0 {
                value = c"".as_ptr().cast_mut();
            }
        } else if strcmp(c.id, c"item".as_ptr().cast_mut()) == 0 {
            key = c"descriptionEdit".as_ptr().cast_mut();
        } else if strcmp(c.id, c"extra".as_ptr().cast_mut()) == 0
            && (*value as i32) != 0
            && !(*e).sum
            && num(r, c"qty".as_ptr().cast_mut()) > 0.0f64
        {
            let mut total: f64 = 0.0f64;
            let rows: *mut Json = get((*e).raw, c"rows".as_ptr().cast_mut());
            {
                let mut i: i32 = 0;
                while i < count(rows) {
                    {
                        let part: *mut Json = at(rows, i);
                        if get(part, c"manualIndex".as_ptr().cast_mut()).is_null()
                            && (is(part, c"code".as_ptr().cast_mut(), code) as i32) != 0
                        {
                            total += num(part, c"qty".as_ptr().cast_mut());
                        }
                    }
                    i += 1;
                }
            }
            if total > num(r, c"qty".as_ptr().cast_mut()) {
                amount *= total / num(r, c"qty".as_ptr().cast_mut());
            }
        }
    }
    if (dest.is_null()
        || (*dest).kind != OBJECT
        || !(fpclassify(2, 1, -1i32, -2i32, 0, amount as f64) <= 0))
    {
        drop(prices);
        return false;
    }
    if (c.numeric as i32) != 0
        && ((*value as i32) != 0
            || (report as i32) != 0
            || ((manual as i32) != 0 && strcmp(key, c"qty".as_ptr().cast_mut()) == 0))
    {
        setnum(dest, key, amount);
    } else if (*value as i32) != 0
        || (((manual as i32) != 0 || (report as i32) != 0)
            && strcmp(c.id, c"item".as_ptr().cast_mut()) == 0)
        || ((report as i32) != 0
            && (strcmp(key, c"code".as_ptr().cast_mut()) == 0
                || strcmp(key, c"floor".as_ptr().cast_mut()) == 0))
    {
        setstr(dest, key, value);
    } else {
        unset(dest, key);
    }
    if (*e).master {
        let mut used: bool = false;
        {
            let mut k: i32 = 0;
            while k < count(dest) {
                {
                    let item: *mut Json = at(dest, k);
                    if !(*item).key.is_null()
                        && !(strcmp((*item).key, c"unit".as_ptr().cast_mut()) == 0)
                        && !(strcmp((*item).key, c"description".as_ptr().cast_mut()) == 0)
                    {
                        used = true;
                    }
                }
                k += 1;
            }
        }
        if !used && (*value) == 0 {
            unset(prices, code);
        }
        return save_prices(h, prices);
    }
    if !manual && !report && count(dest) == 0 {
        unset(get(plan(), c"costs".as_ptr().cast_mut()), code);
    }
    snprintf(
        &raw mut app.action as *mut i8,
        size_of::<[i8; 128]>(),
        c"Edit materials list %s".as_ptr().cast_mut(),
        c.label,
    );
    commit_list(e);
    return true;
}

unsafe fn same_cost_row(r: *mut Json, prev: *mut Json) -> bool {
    if !get(prev, c"manualIndex".as_ptr().cast_mut()).is_null()
        || !get(prev, c"reportIndex".as_ptr().cast_mut()).is_null()
    {
        return (if (*id(prev) as i32) != 0 {
            (is(r, c"id".as_ptr().cast_mut(), id(prev)) as i32)
        } else {
            ((number(r, c"manualIndex".as_ptr().cast_mut(), -1i32 as f64)
                == number(prev, c"manualIndex".as_ptr().cast_mut(), -1i32 as f64)
                && number(r, c"reportIndex".as_ptr().cast_mut(), -1i32 as f64)
                    == number(prev, c"reportIndex".as_ptr().cast_mut(), -1i32 as f64))
                as i32)
        }) != 0;
    }
    return get(r, c"manualIndex".as_ptr().cast_mut()).is_null()
        && get(r, c"reportIndex".as_ptr().cast_mut()).is_null()
        && (is(
            r,
            c"code".as_ptr().cast_mut(),
            text(prev, c"code".as_ptr().cast_mut()),
        ) as i32)
            != 0
        && strcmp(
            text(r, c"levelId".as_ptr().cast_mut()),
            text(prev, c"levelId".as_ptr().cast_mut()),
        ) == 0
        && json_stamp(0u64, get(r, c"refs".as_ptr().cast_mut()))
            == json_stamp(0u64, get(prev, c"refs".as_ptr().cast_mut()));
}

unsafe fn end_cost_edit(h: *mut c_void, e: *mut ListEditor, move_: i32, back: bool, apply: bool) {
    if e.is_null() || (*e).edit.is_null() {
        return;
    }
    let edit: *mut c_void = (*e).edit;
    let list: *mut c_void = GetDlgItem(h, 10);
    let mut row: i32 = (*e).row;
    let mut col: i32 = (*e).column;
    let r: *mut Json = raw_row(h, e, row);
    let c: CostColumn = *(&raw mut columns as *mut CostColumn)
        .offset(*(&raw mut (*e).order as *mut i32).offset(col as isize) as isize);
    let mut valid: bool = true;
    let mut edited: bool = false;
    let current: bool = cost_current(e);
    let mut data: [i8; 4096] = [
        0i8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];
    let mut value: *mut i8 = &raw mut data as *mut i8;
    let mut amount: f64 = 0.0f64;
    if (apply as i32) != 0 && (current as i32) != 0 && !r.is_null() && IsWindow(edit) != 0 {
        if (*e).combo {
            let pos: i32 = SendMessageW(edit, 327u32, 0u64, 0i64) as i32;
            edited = pos >= 0 && pos != (*e).original_choice;
            if edited {
                if strcmp(c.id, c"unit".as_ptr().cast_mut()) == 0 {
                    value = (if (pos < ((size_of::<[*mut i8; 10]>() / size_of::<*mut i8>()) as i32))
                    {
                        (*(&raw mut cost_units as *mut *mut i8).offset(pos as isize))
                    } else {
                        null_mut::<i8>()
                    });
                } else if strcmp(c.id, c"floor".as_ptr().cast_mut()) == 0 {
                    value = if pos != 0 {
                        id(at(get(plan(), c"levels".as_ptr().cast_mut()), pos - 1))
                    } else {
                        c"".as_ptr().cast_mut()
                    };
                } else {
                    value = cost_category(pos);
                }
                valid = (value != (null_mut::<c_void>() as *mut i8));
            }
        } else {
            let mut input: [u16; 4096] = [0; 4096];
            GetWindowTextW(
                edit,
                &raw mut input as *mut u16,
                ((size_of::<[u16; 4096]>() / size_of::<u16>()) as i32),
            );
            edited = wcscmp(
                &raw mut (*e).original as *mut u16,
                &raw mut input as *mut u16,
            ) != 0;
            if edited {
                valid = (WideCharToMultiByte(
                    65001u32,
                    128u32,
                    &raw mut input as *mut u16,
                    -1i32,
                    &raw mut data as *mut i8,
                    (size_of::<[i8; 4096]>() as i32),
                    null_mut::<i8>(),
                    null_mut::<i32>(),
                ) != 0);
                let trimmed: *mut i8 = (&raw mut data as *mut i8).offset(strspn(
                    &raw mut data as *mut i8,
                    c" \t\r\n".as_ptr().cast_mut(),
                )
                    as isize);
                let mut n: usize = strlen(trimmed);
                while n != 0 && isspace((*trimmed.offset((n - 1usize) as isize) as u8) as i32) != 0
                {
                    (*trimmed.offset({
                        let place = &raw mut n;
                        *place -= 1;
                        *place
                    } as isize)) = 0 as i8;
                }
                value = trimmed;
                if (c.numeric as i32) != 0 && (*value as i32) != 0 {
                    let mut factor: f64 = 0.0;
                    display_unit(r, units(plan()) >= MM, &raw mut factor);
                    valid = (valid as i32) != 0
                        && (parse_cost_number(trimmed, &raw mut amount) as i32) != 0
                        && (strcmp(c.id, c"markup".as_ptr().cast_mut()) == 0 || amount >= 0.0f64);
                    if strcmp(c.id, c"qty".as_ptr().cast_mut()) == 0
                        || strcmp(c.id, c"extra".as_ptr().cast_mut()) == 0
                    {
                        amount /= factor;
                    } else if money_field(c.key) {
                        amount *= factor;
                    }
                    valid = ((valid as i32) != 0
                        && fpclassify(2, 1, -1i32, -2i32, 0, amount as f64) <= 0);
                }
            }
        }
    }
    if !valid && move_ != 0 {
        SendMessageW(edit, 177u32, 0u64, -1i32 as i64);
        SetDlgItemTextW(
            h,
            30,
            wide_ptr!("Enter a valid value or press Esc to cancel."),
        );
        return;
    }
    (*e).edit = null_mut::<c_void>();
    editing_list = null_mut::<c_void>();
    DestroyWindow(edit);
    if (edited as i32) != 0 && (valid as i32) != 0 {
        let before: *mut Json = copy(r);
        if apply_cost_edit(h, e, r, c, value, amount) {
            fill_list(h, e, true);
            let mut new_row: i32 = -1i32;
            let rows: *mut Json = get((*e).shown, c"rows".as_ptr().cast_mut());
            {
                let mut i: i32 = 0;
                while i < count(rows) {
                    {
                        if same_cost_row(raw_row(h, e, i), before) {
                            if new_row < 0 || abs(i - row) < abs(new_row - row) {
                                new_row = i;
                            }
                        }
                    }
                    i += 1;
                }
            }
            row = new_row;
            select_cost(list, row);
        }
        drop(before);
    } else if !valid {
        SetDlgItemTextW(h, 30, wide_ptr!("Invalid value. The original was kept."));
    }
    if move_ != 0 && (current as i32) != 0 && row >= 0 {
        let step: i32 = if (back as i32) != 0 { (-1i32) } else { 1 };
        let n: i32 = SendMessageW(list, (4096 + 4) as u32, 0u64, 0i64) as i32;
        'cycle3: loop {
            if move_ == 13 {
                row += step;
            } else {
                col += step;
                if col < 0 || col >= (*e).n {
                    col = if (back as i32) != 0 { ((*e).n - 1) } else { 0 };
                    row += step;
                }
            }
            if row < 0 || row >= n {
                break 'cycle3;
            }
            if cost_editable(
                e,
                raw_row(h, e, row),
                (*(&raw mut columns as *mut CostColumn)
                    .offset(*(&raw mut (*e).order as *mut i32).offset(col as isize) as isize))
                .id,
            ) {
                if start_cost_edit(h, e, row, col) {
                    return;
                }
                break 'cycle3;
            }
        }
    }
    if move_ != 0 || !apply {
        SetFocus(list);
    }
}

#[no_mangle]
pub unsafe extern "C" fn finish_cost_edit() {
    if !editing_list.is_null() {
        end_cost_edit(
            editing_list,
            (GetWindowLongPtrW(
                editing_list,
                ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
            ) as *mut ListEditor),
            0,
            false,
            true,
        );
    }
}

#[no_mangle]
pub unsafe extern "C" fn materials_input(msg: *mut tagMSG) -> bool {
    if editing_list.is_null() {
        return false;
    }
    let h: *mut c_void = editing_list;
    let e: *mut ListEditor = (GetWindowLongPtrW(
        h,
        ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
    ) as *mut ListEditor);
    if e.is_null() || (*e).edit.is_null() {
        return false;
    }
    let edit: *mut c_void = (*e).edit;
    if (*msg).hwnd == edit {
        if (*msg).message == 256u32 {
            let k: i32 = (*msg).wParam as i32;
            if k == 27 || k == 13 || k == 9 {
                end_cost_edit(
                    h,
                    e,
                    if k == 27 { 0 } else { k },
                    ((GetKeyState(16) as i32) < 0),
                    k != 27,
                );
                return true;
            }
            if ((GetKeyState(17) as i32) < 0 && !alt_graph()) {
                if k == 65 && !(*e).combo {
                    SendMessageW(edit, 177u32, 0u64, -1i32 as i64);
                    return true;
                }
                if k == 70 {
                    finish_cost_edit();
                    SetFocus(GetDlgItem(h, 22));
                    SendDlgItemMessageW(h, 22, 177u32, 0u64, -1i32 as i64);
                    return true;
                }
                if k == 83 || k == 87 {
                    finish_cost_edit();
                    let cmd: i32 =
                        shortcut_for_view(ESTIMATE, k, true, ((GetKeyState(16) as i32) < 0), false);
                    if cmd != 0 {
                        SendMessageW(app.main, 273u32, cmd as u64, 0i64);
                    }
                    return true;
                }
            }
        }
        if (*msg).message == 256u32 || (*msg).message == 258u32 || (*msg).message == 257u32 {
            TranslateMessage(msg);
            DispatchMessageW(msg);
            return true;
        }
    } else if (*msg).message == 513u32
        || (*msg).message == 516u32
        || (*msg).message == 519u32
        || (*msg).message == 161u32
        || (*msg).message == 522u32
        || (*msg).message == 526u32
    {
        let mut info: tagCOMBOBOXINFO = tagCOMBOBOXINFO {
            cbSize: (size_of::<tagCOMBOBOXINFO>() as u32),
            ..zeroed()
        };
        if ((*e).combo as i32) != 0
            && GetComboBoxInfo(edit, &raw mut info) != 0
            && info.hwndList == (*msg).hwnd
        {
            return false;
        }
        finish_cost_edit();
    }
    return false;
}

unsafe fn draw_grid(h: *mut c_void, e: *mut ListEditor, draw: *mut tagNMLVCUSTOMDRAW) -> i64 {
    let mut result: i64 = 0i64;
    if (*draw).nmcd.dwDrawStage == 1u32 {
        result = 32i64;
    } else if (*draw).nmcd.dwDrawStage == ((65536 | 1) as u32) {
        result = 16i64;
    } else if (*draw).nmcd.dwDrawStage == ((65536 | 2) as u32) {
        let grid: *mut Json = get(active_spec(e), c"grid".as_ptr().cast_mut());
        let dc: *mut c_void = (*draw).nmcd.hdc;
        let pen: *mut c_void = CreatePen(
            if (option(grid, c"solid".as_ptr().cast_mut(), true) as i32) != 0 {
                0
            } else {
                2
            },
            1,
            GetSysColor(22),
        );
        let old: *mut c_void = SelectObject(dc, pen);
        let r: tagRECT = (*draw).nmcd.rc;
        if option(grid, c"horizontal".as_ptr().cast_mut(), true) {
            MoveToEx(dc, r.left, r.bottom - 1, null_mut::<tagPOINT>());
            LineTo(dc, r.right, r.bottom - 1);
        }
        if flag(grid, c"vertical".as_ptr().cast_mut()) {
            let header: *mut c_void =
                SendMessageW((*draw).nmcd.hdr.hwndFrom, (4096 + 31) as u32, 0u64, 0i64)
                    as *mut c_void;
            {
                let mut i: i32 = 0;
                'cycle1: while i < (*e).n {
                    {
                        let mut cell: tagRECT = zeroed::<tagRECT>();
                        if (SendMessageW(header, (4608 + 7) as u32, i as u64, &raw mut cell as i64)
                            as i32)
                            == 0
                        {
                            {
                                i += 1;
                                continue 'cycle1;
                            }
                        }
                        MapWindowPoints(
                            header,
                            (*draw).nmcd.hdr.hwndFrom,
                            &raw mut cell as *mut tagPOINT,
                            2u32,
                        );
                        MoveToEx(dc, cell.right - 1, r.top, null_mut::<tagPOINT>());
                        LineTo(dc, cell.right - 1, r.bottom);
                    }
                    i += 1;
                }
            }
        }
        SelectObject(dc, old);
        DeleteObject(pen);
    }
    SetWindowLongPtrW(h, 0, result);
    return 1i64;
}

unsafe fn reorder_columns(h: *mut c_void, e: *mut ListEditor) {
    let mut order: [i32; 19] = [0; 19];
    let list: *mut c_void = GetDlgItem(h, 10);
    if (SendMessageW(
        list,
        (4096 + 59) as u32,
        (*e).n as u64,
        (&raw mut order as *mut i32) as i64,
    ) as i32)
        == 0
    {
        return;
    }
    let mut spec: *mut Json = active_spec(e);
    let cols: *mut Json = node(ARRAY);
    if spec.is_null() {
        spec = put((*e).src, c"spec".as_ptr().cast_mut(), node(OBJECT));
    }
    {
        let mut i: i32 = 0;
        while i < (*e).n {
            {
                let c: *mut Json = push(cols, node(OBJECT));
                setstr(
                    c,
                    c"id".as_ptr().cast_mut(),
                    (*(&raw mut columns as *mut CostColumn).offset(
                        *(&raw mut (*e).order as *mut i32)
                            .offset(*(&raw mut order as *mut i32).offset(i as isize) as isize)
                            as isize,
                    ))
                    .id,
                );
                setbool(c, c"visible".as_ptr().cast_mut(), true);
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[CostColumn; 19]>() / size_of::<CostColumn>()) as i32)) {
            if (find_id(
                cols,
                (*(&raw mut columns as *mut CostColumn).offset(i as isize)).id,
            )
            .is_null()
                && (if ((*e).master as i32) != 0 {
                    ((find_id(
                        get(spec, c"columns".as_ptr().cast_mut()),
                        (*(&raw mut columns as *mut CostColumn).offset(i as isize)).id,
                    ) != (null_mut::<c_void>() as *mut Json)) as i32)
                } else {
                    (!(strcmp(
                        (*(&raw mut columns as *mut CostColumn).offset(i as isize)).id,
                        c"waste".as_ptr().cast_mut(),
                    ) == 0) as i32)
                }) != 0)
            {
                let c: *mut Json = push(cols, node(OBJECT));
                setstr(
                    c,
                    c"id".as_ptr().cast_mut(),
                    (*(&raw mut columns as *mut CostColumn).offset(i as isize)).id,
                );
                setbool(c, c"visible".as_ptr().cast_mut(), false);
            }
            i += 1;
        }
    }
    put(spec, c"columns".as_ptr().cast_mut(), cols);
    if !(*e).master && !saved_list(e).is_null() {
        put(saved_list(e), c"spec".as_ptr().cast_mut(), copy(spec));
        commit_list(e);
    } else if !(*e).master {
        put(
            app.prefs,
            c"estimatingListSpec".as_ptr().cast_mut(),
            copy(spec),
        );
        preferences_save();
    }
}

unsafe fn list_controls(h: *mut c_void, e: *mut ListEditor) {
    static mut anchors: [DialogAnchor; 18] = unsafe {
        [
            DialogAnchor {
                id: 10,
                flags: GROW_X | GROW_Y,
            },
            DialogAnchor {
                id: 12,
                flags: GROW_X | MOVE_Y,
            },
            DialogAnchor {
                id: 30,
                flags: GROW_X | MOVE_Y,
            },
            DialogAnchor {
                id: 22,
                flags: GROW_X,
            },
            DialogAnchor {
                id: 23,
                flags: MOVE_X,
            },
            DialogAnchor {
                id: 13,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 14,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 15,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 16,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 17,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 24,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 25,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 26,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 27,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 28,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 29,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 34,
                flags: MOVE_Y,
            },
            DialogAnchor {
                id: 1,
                flags: MOVE_X | MOVE_Y,
            },
        ]
    };
    init_dialog_layout(
        h,
        &raw mut (*e).frame,
        &raw mut anchors as *mut DialogAnchor,
        ((size_of::<[DialogAnchor; 18]>() / size_of::<DialogAnchor>()) as i32),
    );
}

unsafe fn list_action(cmd: i32) -> i32 {
    'cases1: {
        match cmd {
            COST_REPORT => {
                return 20;
            }
            COST_MANAGE => {
                return 18;
            }
            COST_PUSH => {
                return 25;
            }
            COST_PULL => {
                return 24;
            }
            SPEC => {
                return 13;
            }
            DELETE_ITEM => {
                return 15;
            }
            ESTIMATE_FILE => {
                return 17;
            }
            PRINT_PLAN => {
                return 26;
            }
            _ => {
                return 0;
            }
        }
    }
}

unsafe extern "C" fn list_dialog(h: *mut c_void, msg: u32, wp: u64, lp: i64) -> i64 {
    let mut e: *mut ListEditor = (GetWindowLongPtrW(
        h,
        ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
    ) as *mut ListEditor);
    if msg == 272u32 {
        e = lp as *mut ListEditor;
        SetWindowLongPtrW(
            h,
            ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
            lp,
        );
        SendDlgItemMessageW(h, 22, 197u32, 255u64, 0i64);
        if (*e).master {
            SendDlgItemMessageW(
                h,
                33,
                323u32,
                0u64,
                wide_ptr!("Items in this plan and the master list") as i64,
            );
            SendDlgItemMessageW(
                h,
                33,
                323u32,
                0u64,
                wide_ptr!("Master list entries only") as i64,
            );
            SendDlgItemMessageW(
                h,
                33,
                323u32,
                0u64,
                wide_ptr!("Everything including built-in prices") as i64,
            );
            SendDlgItemMessageW(h, 33, 334u32, (*e).show as u64, 0i64);
        }
        fill_list(h, e, true);
        list_controls(h, e);
        let command: i32 = list_action((*e).initial);
        if command != 0 {
            PostMessageW(h, 273u32, command as u64, 0i64);
        }
        return 1i64;
    }
    if e.is_null() || ((*e).updating as i32) != 0 {
        return 0i64;
    }
    if msg == 273u32 && (((wp & 65535u64) as u16) as i32) == 32 {
        if !(*e).edit.is_null()
            && (*e).edit == (lp as *mut c_void)
            && (((((wp >> 16) & 65535u64) as u16) as i32) == 512
                || ((((wp >> 16) & 65535u64) as u16) as i32) == 4
                || ((((wp >> 16) & 65535u64) as u16) as i32) == 9)
        {
            PostMessageW(h, (32768 + 54) as u32, 0u64, lp);
        }
        return 1i64;
    }
    if msg == ((32768 + 54) as u32) {
        if !(*e).edit.is_null() && (*e).edit == (lp as *mut c_void) {
            finish_cost_edit();
        }
        return 1i64;
    }
    if msg == 5u32 && wp != 1u64 && !(*e).edit.is_null() {
        finish_cost_edit();
    }
    if size_dialog(h, &raw mut (*e).frame, msg, wp, lp) {
        return 1i64;
    }
    if msg == ((32768 + 50) as u32) {
        if cost_current(e) {
            return 1i64;
        }
        if !(*e).edit.is_null() {
            end_cost_edit(h, e, 0, false, false);
        }
        if (*id((*e).src)) != 0 {
            let saved: *mut Json = saved_list(e);
            let newsrc: *mut Json = if !saved.is_null() {
                copy(saved)
            } else {
                list_source(ESTIMATE)
            };
            drop((*e).src);
            (*e).src = newsrc;
        }
        fill_list(h, e, true);
        return 1i64;
    }
    if msg == ((32768 + 51) as u32) {
        if wp == (SELECT_TOOL as u64)
            || wp == (CUT as u64)
            || wp == (COPY_ITEM as u64)
            || wp == (PASTE as u64)
            || wp == (PASTE_HOLD as u64)
            || wp == (DUPLICATE_ITEM as u64)
            || wp == (ZOOM_IN as u64)
            || wp == (ZOOM_OUT as u64)
            || wp == (FIT as u64)
            || wp == (ROTATE_ITEM as u64)
        {
            SetWindowLongPtrW(h, 0, 1i64);
            return 1i64;
        }
        if ((*e).master as i32) != 0
            && (wp == (COST_PULL as u64) || wp == (COST_PUSH as u64) || wp == (COST_MANAGE as u64))
        {
            return 0i64;
        }
        let command: i32 = list_action(wp as i32);
        if wp == (SELECT_ALL as u64) {
            (*e).updating = true;
            {
                let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
                _macro_lvi.stateMask = 2u32;
                _macro_lvi.state = 2u32;
                SendMessageW(
                    GetDlgItem(h, 10),
                    (4096 + 43) as u32,
                    -1i32 as u64,
                    &raw mut _macro_lvi as i64,
                );
            }
            (*e).updating = false;
            list_status(h, e);
        } else if command != 0 {
            if IsWindowEnabled(GetDlgItem(h, command)) != 0 {
                SendMessageW(h, 273u32, command as u64, 0i64);
            }
        } else {
            return 0i64;
        }
        SetWindowLongPtrW(h, 0, 1i64);
        return 1i64;
    }
    if msg == 16u32 {
        PostMessageW(app.main, (32768 + 52) as u32, h as u64, 0i64);
        return 1i64;
    }
    if msg == 2u32 {
        if editing_list == h {
            editing_list = null_mut::<c_void>();
        }
        (*e).edit = null_mut::<c_void>();
        SetWindowLongPtrW(
            h,
            ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
            0i64,
        );
        return 1i64;
    }
    let mut cmd: i32 = 0;
    if msg == 78u32 {
        let n: *mut tagNMHDR = lp as *mut tagNMHDR;
        if (*n).hwndFrom
            == (SendMessageW(GetDlgItem(h, 10), (4096 + 31) as u32, 0u64, 0i64) as *mut c_void)
            && (*n).code == (-311i32 as u32)
        {
            PostMessageW(h, 273u32, 31u64, 0i64);
        }
        if (*n).idFrom != 10u64 {
            return 0i64;
        }
        if (*n).code == (-12i32 as u32) {
            return draw_grid(h, e, lp as *mut tagNMLVCUSTOMDRAW);
        }
        if (*n).code == (-101i32 as u32) {
            list_status(h, e);
            return 0i64;
        }
        if (*n).code == (-2i32 as u32) {
            let click: *mut tagNMITEMACTIVATE = lp as *mut tagNMITEMACTIVATE;
            if ((*click).uKeyFlags & (((2 | 4) | 1) as u32)) == 0 {
                start_cost_edit(h, e, (*click).iItem, (*click).iSubItem);
            }
            return 1i64;
        }
        if (*n).code == (-3i32 as u32) {
            cmd = if !(*e).master
                && count(get(raw_row(h, e, -1i32), c"refs".as_ptr().cast_mut())) != 0
            {
                29
            } else {
                13
            };
        }
        if (*n).code == (-108i32 as u32) {
            let k: i32 = (*(lp as *mut tagNMLISTVIEW)).iSubItem;
            if k >= 0 && k < (*e).n {
                if !(*e).edit.is_null() {
                    finish_cost_edit();
                }
                let key: *mut i8 = (*(&raw mut columns as *mut CostColumn)
                    .offset(*(&raw mut (*e).order as *mut i32).offset(k as isize) as isize))
                .id;
                let same: bool = !(*e).sort.is_null() && strcmp(key, (*e).sort) == 0;
                (*e).sort = (if (same as i32) != 0 && ((*e).reverse as i32) != 0 {
                    null_mut::<i8>()
                } else {
                    key
                });
                (*e).reverse = (same as i32) != 0 && !(*e).reverse;
                if !(*e).master {
                    let prefs: *mut Json =
                        ensure(app.prefs, c"estimatingList".as_ptr().cast_mut(), OBJECT);
                    if !(*e).sort.is_null() {
                        let sort: *mut Json = put(prefs, c"sort".as_ptr().cast_mut(), node(OBJECT));
                        setstr(sort, c"key".as_ptr().cast_mut(), (*e).sort);
                        setnum(
                            sort,
                            c"dir".as_ptr().cast_mut(),
                            (if ((*e).reverse as i32) != 0 {
                                (-1i32)
                            } else {
                                1
                            }) as f64,
                        );
                    } else {
                        unset(prefs, c"sort".as_ptr().cast_mut());
                    }
                    preferences_save();
                }
                fill_list(h, e, false);
            }
            return 1i64;
        }
        if (*n).code == (-155i32 as u32) {
            let key: i32 = (*(lp as *mut tagLVKEYDOWN)).wVKey as i32;
            if key == 46 || key == 8 {
                cmd = 15;
            }
            if key == 45 {
                cmd = 14;
            }
            if key == 13 || key == 113 {
                cmd = 13;
            }
            if (key == 65 && (GetKeyState(17) as i32) < 0) {
                (*e).updating = true;
                {
                    let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
                    _macro_lvi.stateMask = 2u32;
                    _macro_lvi.state = 2u32;
                    SendMessageW(
                        (*n).hwndFrom,
                        (4096 + 43) as u32,
                        -1i32 as u64,
                        &raw mut _macro_lvi as i64,
                    );
                }
                (*e).updating = false;
                list_status(h, e);
                return 1i64;
            }
        }
    } else if msg == 273u32 {
        cmd = ((wp & 65535u64) as u16) as i32;
    } else {
        return 0i64;
    }
    if !(*e).edit.is_null() {
        end_cost_edit(h, e, 0, false, cmd != 2);
        if cmd == 2 {
            return 1i64;
        }
    }
    if cmd == 2 {
        (*e).updating = true;
        {
            let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
            _macro_lvi.stateMask = 2u32;
            _macro_lvi.state = 0u32;
            SendMessageW(
                GetDlgItem(h, 10),
                (4096 + 43) as u32,
                -1i32 as u64,
                &raw mut _macro_lvi as i64,
            );
        }
        (*e).updating = false;
        list_status(h, e);
        SetFocus(GetDlgItem(h, 10));
        return 1i64;
    }
    if cmd == 1 {
        PostMessageW(app.main, (32768 + 52) as u32, h as u64, 0i64);
        return 1i64;
    }
    if cmd == 22 {
        if ((((wp >> 16) & 65535u64) as u16) as i32) == 768 {
            let mut query: [u16; 256] = [0; 256];
            GetDlgItemTextW(
                h,
                22,
                &raw mut query as *mut u16,
                ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
            );
            WideCharToMultiByte(
                65001u32,
                0u32,
                &raw mut query as *mut u16,
                -1i32,
                &raw mut (*e).query as *mut i8,
                ((size_of::<[i8; 1024]>() / size_of::<i8>()) as i32),
                null_mut::<i8>(),
                null_mut::<i32>(),
            );
            fill_list(h, e, false);
        }
        return 1i64;
    }
    'cases1: {
        match cmd {
            11 => {
                change_source(h, e, choose_scope(h));
            }
            13 | 14 => {
                edit_cost(h, e, cmd == 14);
            }
            15 => {
                remove_rows(h, e);
            }
            16 => {
                edit_defaults(h, e);
            }
            17 => {
                export_materials(h, e);
                return 1i64;
            }
            18 => {
                let mut s: *mut Json = manage_lists(h);
                if s.is_null() && (*id((*e).src) as i32) != 0 {
                    let old: *mut Json = saved_list(e);
                    s = if !old.is_null() {
                        copy(old)
                    } else {
                        list_source(ESTIMATE)
                    };
                }
                change_source(h, e, s);
                break 'cases1;
            }
            19 | 20 => {
                save_as(h, e, cmd == 20);
            }
            21 => {
                if !workspace_show(if ((*e).master as i32) != 0 {
                    ESTIMATE
                } else {
                    COST_MASTER
                }) {
                    costs_command(if ((*e).master as i32) != 0 {
                        ESTIMATE
                    } else {
                        COST_MASTER
                    });
                }
                return 1i64;
            }
            23 => {
                update_spec(h, e);
            }
            24 => {
                if (*e).master {
                    import_prices(h);
                } else {
                    update_prices(h, e, false);
                }
            }
            25 => {
                if !(*e).master {
                    update_prices(h, e, true);
                } else if native_prompt(
                    h,
                    wide_ptr!("Remove all saved master prices? This applies to every plan."),
                    wide_ptr!("Master List"),
                    ((4 | 256) | 48) as u32,
                ) == 6
                {
                    save_prices(h, node(OBJECT));
                }
            }
            26 => {
                if ((*e).master as i32) != 0
                    || (flag((*e).shown, c"limited".as_ptr().cast_mut()) as i32) != 0
                {
                    return 1i64;
                }
                let mut name: [u16; 512] = [0; 512];
                GetWindowTextW(
                    h,
                    &raw mut name as *mut u16,
                    ((size_of::<[u16; 512]>() / size_of::<u16>()) as i32),
                );
                let report: *mut Json = export_costs(e, false);
                if !print_materials(h, report, active_spec(e), &raw mut name as *mut u16) {
                    native_prompt(
                        h,
                        wide_ptr!("Could not print this materials list."),
                        wide_ptr!("Print"),
                        48u32,
                    );
                }
                drop(report);
                return 1i64;
            }
            27 | 28 => {
                (*e).sum = IsDlgButtonChecked(h, 27) == 1u32;
                (*e).group = IsDlgButtonChecked(h, 28) == 1u32;
                let prefs: *mut Json =
                    ensure(app.prefs, c"estimatingList".as_ptr().cast_mut(), OBJECT);
                setbool(prefs, c"sumSimilar".as_ptr().cast_mut(), (*e).sum);
                setbool(prefs, c"group".as_ptr().cast_mut(), (*e).group);
                preferences_save();
                break 'cases1;
            }
            29 => {
                let refs: *mut Json = node(ARRAY);
                let seen: *mut Json = node(OBJECT);
                let grid: *mut c_void = GetDlgItem(h, 10);
                {
                    let mut i: i32 = (SendMessageW(
                        grid,
                        (4096 + 12) as u32,
                        -1i32 as u64,
                        (((((((2u64 & 65535u64) as u16) as u32)
                            | ((((0u64 & 65535u64) as u16) as u32) << 16))
                            as i32) as u32) as i64),
                    ) as i32);
                    while (i >= 0
                        && count(refs)
                            <= ((size_of::<[*mut Json; 4095]>() / size_of::<*mut Json>()) as i32))
                    {
                        {
                            let items: *mut Json =
                                get(raw_row(h, e, i), c"refs".as_ptr().cast_mut());
                            {
                                let mut k: i32 = 0;
                                'cycle3: while k < count(items) {
                                    {
                                        let key: *mut i8 = str(at(items, k));
                                        if (*key as i32) != 0 && get(seen, key).is_null() {
                                            setbool(seen, key, true);
                                            push(refs, string_value(key));
                                            if (count(refs)
                                                > ((size_of::<[*mut Json; 4095]>()
                                                    / size_of::<*mut Json>())
                                                    as i32))
                                            {
                                                break 'cycle3;
                                            }
                                        }
                                    }
                                    k += 1;
                                }
                            }
                        }
                        i = (SendMessageW(
                            grid,
                            (4096 + 12) as u32,
                            i as u64,
                            (((((((2u64 & 65535u64) as u16) as u32)
                                | ((((0u64 & 65535u64) as u16) as u32) << 16))
                                as i32) as u32) as i64),
                        ) as i32);
                    }
                }
                drop(seen);
                if count(refs) != 0 {
                    locate_cost(refs);
                }
                drop(refs);
                return 1i64;
            }
            34 => {
                reset_prices(h, e);
            }
            31 => {
                reorder_columns(h, e);
            }
            33 => {
                if !(*e).master || ((((wp >> 16) & 65535u64) as u16) as i32) != 1 {
                    return 0i64;
                }
                (*e).show = SendDlgItemMessageW(h, 33, 327u32, 0u64, 0i64) as i32;
            }
            _ => {
                return 0i64;
            }
        }
    }
    fill_list(h, e, true);
    return 1i64;
}

unsafe fn locate_cost(refs: *mut Json) {
    let p: *mut Json = plan();
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let mut floor: i32 = -1i32;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(refs) {
            {
                let ref_: *mut i8 = str(at(refs, i));
                let o: *mut Json = drawing_entity(p, ref_);
                if o.is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let base: *mut Json = if !get(o, c"wallId".as_ptr().cast_mut()).is_null() {
                    host(p, o)
                } else {
                    o
                };
                let mut target: *mut i8 = text(base, c"levelId".as_ptr().cast_mut());
                if (*target) == 0 {
                    target = id(site_floor(p));
                }
                {
                    let mut j: i32 = 0;
                    while j < count(levels) {
                        if strcmp(target, id(at(levels, j))) == 0 {
                            if floor < 0 {
                                set_tool(SELECT_TOOL);
                                show_view(PLAN_VIEW);
                                if j != app.level {
                                    change_floor(j);
                                }
                                select_one(null_mut::<Json>());
                                floor = j;
                            }
                            if j == floor && !selected(o) {
                                toggle_selection(o);
                            }
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    if floor >= 0 {
        zoom_to_selection();
        update_ui();
        refresh();
    }
}

unsafe extern "C" fn destroy_list_editor(data: *mut c_void) {
    let e: *mut ListEditor = data as *mut ListEditor;
    if !(*e).font.is_null() {
        DeleteObject((*e).font);
    }
    drop((*e).src);
    drop((*e).master_spec);
    drop((*e).raw);
    drop((*e).shown);
    free(e as *mut c_void);
}

#[no_mangle]
pub unsafe extern "C" fn cost_checks(menu: *mut c_void) {
    let active: *mut c_void = workspace_active();
    let e: *mut ListEditor = (if !active.is_null() && active == workspace_find(ESTIMATE) {
        (GetWindowLongPtrW(
            active,
            ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
        ) as *mut ListEditor)
    } else {
        null_mut::<ListEditor>()
    });
    let live: bool = !e.is_null()
        && !is(
            (*e).src,
            c"kind".as_ptr().cast_mut(),
            c"report".as_ptr().cast_mut(),
        );
    EnableMenuItem(
        menu,
        COST_SELECTED as u32,
        (0 | (if active.is_null() && selection_count() != 0 {
            0
        } else {
            1
        })) as u32,
    );
    EnableMenuItem(
        menu,
        COST_ROOM as u32,
        (0 | (if active.is_null() && !selected_cost_room().is_null() {
            0
        } else {
            1
        })) as u32,
    );
    EnableMenuItem(
        menu,
        COST_REPORT as u32,
        (0 | (if (live as i32) != 0 { 0 } else { 1 })) as u32,
    );
    EnableMenuItem(
        menu,
        COST_PULL as u32,
        (0 | (if (live as i32) != 0 { 0 } else { 1 })) as u32,
    );
    EnableMenuItem(
        menu,
        COST_PUSH as u32,
        (0 | (if !e.is_null() { 0 } else { 1 })) as u32,
    );
}

#[no_mangle]
pub unsafe extern "C" fn costs_command(cmd: i32) -> bool {
    if cmd != ESTIMATE && cmd != ESTIMATE_FILE && (cmd < COST_FLOOR || cmd > COST_PUSH) {
        return false;
    }
    let kind: i32 = if cmd == COST_MASTER {
        COST_MASTER
    } else {
        ESTIMATE
    };
    let open: *mut c_void = workspace_find(kind);
    if !open.is_null()
        && (cmd == COST_MASTER || cmd == COST_REPORT || cmd == COST_PUSH || cmd == COST_PULL)
    {
        workspace_show(kind);
        if cmd != COST_MASTER {
            workspace_command(cmd);
        }
        return true;
    }
    let src: *mut Json = if cmd == COST_MANAGE {
        manage_lists(app.main)
    } else {
        (if cmd == ESTIMATE_FILE {
            choose_scope(app.main)
        } else {
            list_source(cmd)
        })
    };
    if src.is_null() {
        if cmd == COST_MANAGE && !open.is_null() {
            SendMessageW(open, (32768 + 50) as u32, 0u64, 0i64);
        }
        if cmd == COST_SELECTED || cmd == COST_ROOM {
            notice(if cmd == COST_ROOM {
                wide_ptr!("Select a room in the floor plan first.")
            } else {
                wide_ptr!("Select one or more items in the plan first.")
            });
        }
        return true;
    }
    if get(src, c"spec".as_ptr().cast_mut()).is_null()
        && !is(
            src,
            c"kind".as_ptr().cast_mut(),
            c"report".as_ptr().cast_mut(),
        )
    {
        put(
            src,
            c"spec".as_ptr().cast_mut(),
            copy(get(app.prefs, c"estimatingListSpec".as_ptr().cast_mut())),
        );
    }
    let prefs: *mut Json = get(app.prefs, c"estimatingList".as_ptr().cast_mut());
    if !open.is_null() && cmd != ESTIMATE_FILE {
        let e: *mut ListEditor = (GetWindowLongPtrW(
            open,
            ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
        ) as *mut ListEditor);
        change_source(open, e, src);
        workspace_show(kind);
        return true;
    }
    let e: *mut ListEditor = (calloc(1usize, size_of::<ListEditor>()) as *mut ListEditor);
    if e.is_null() {
        drop(src);
        return true;
    }
    (*e) = ListEditor {
        src: src,
        master_spec: node(OBJECT),
        initial: if cmd == COST_MANAGE { 0 } else { cmd },
        master: cmd == COST_MASTER,
        sum: option(prefs, c"sumSimilar".as_ptr().cast_mut(), true),
        group: option(prefs, c"group".as_ptr().cast_mut(), true),
        ..zeroed()
    };
    let sort: *mut Json = get(prefs, c"sort".as_ptr().cast_mut());
    let sorted: i32 = column_index(text(sort, c"key".as_ptr().cast_mut()));
    if !(*e).master && sorted >= 0 {
        (*e).sort = (*(&raw mut columns as *mut CostColumn).offset(sorted as isize)).id;
        (*e).reverse = num(sort, c"dir".as_ptr().cast_mut()) < 0.0f64;
    }
    let cols: *mut Json = put(
        (*e).master_spec,
        c"columns".as_ptr().cast_mut(),
        node(ARRAY),
    );
    let mut keys: [*mut i8; 13] = [
        c"code".as_ptr().cast_mut(),
        c"item".as_ptr().cast_mut(),
        c"unit".as_ptr().cast_mut(),
        c"unitCost".as_ptr().cast_mut(),
        c"labor".as_ptr().cast_mut(),
        c"equipment".as_ptr().cast_mut(),
        c"markup".as_ptr().cast_mut(),
        c"waste".as_ptr().cast_mut(),
        c"supplier".as_ptr().cast_mut(),
        c"manufacturer".as_ptr().cast_mut(),
        c"size".as_ptr().cast_mut(),
        c"notes".as_ptr().cast_mut(),
        c"category".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 13]>() / size_of::<*mut i8>()) as i32)) {
            setstr(
                push(cols, node(OBJECT)),
                c"id".as_ptr().cast_mut(),
                *(&raw mut keys as *mut *mut i8).offset(i as isize),
            );
            i += 1;
        }
    }
    if cmd == ESTIMATE_FILE {
        (*e).raw = materials_list(plan(), (*e).src, (*e).sum);
        (*e).shown = materials_view(
            (*e).raw,
            active_spec(e),
            c"".as_ptr().cast_mut(),
            null_mut::<i8>(),
            false,
        );
        export_materials(app.main, e);
        destroy_list_editor(e as *mut c_void);
    } else if !workspace_open(
        kind,
        203,
        list_dialog as *mut c_void,
        e as *mut c_void,
        destroy_list_editor as *mut c_void,
    ) {
        destroy_list_editor(e as *mut c_void);
        notice(wide_ptr!(
            "Could not open the materials tab. Close an unused view and try again."
        ));
    } else if kind == ESTIMATE {
        workspace_label(workspace_find(kind), text(src, c"name".as_ptr().cast_mut()));
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn show_materials_list(list_id: *mut i8) -> bool {
    let src: *mut Json = copy(find_id(
        get(plan(), c"materialsLists".as_ptr().cast_mut()),
        list_id,
    ));
    if src.is_null() {
        return false;
    }
    if workspace_find(ESTIMATE).is_null() {
        costs_command(ESTIMATE);
    }
    let h: *mut c_void = workspace_find(ESTIMATE);
    if h.is_null() {
        drop(src);
        return false;
    }
    change_source(
        h,
        (GetWindowLongPtrW(
            h,
            ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
        ) as *mut ListEditor),
        src,
    );
    return workspace_show(ESTIMATE);
}
